//! CAD-формати через cadmpeg: файл -> точна модель (тіла, грані, криві) -> трикутники.
use shybka_core::load::{Loaded, Part};
use cadmpeg_core::decode::{DecodeArena, DecodeContext, DecodeDepth, DecodePolicy, View};
use cadmpeg_ir::appearance::AppearanceTarget;
use cadmpeg_ir::codec::{Codec, DecodeOptions};
use cadmpeg_ir::ids::FaceId;
use cadmpeg_ir::products::{Occurrence, ProductDefinition};
use cadmpeg_ir::tessellation::{Meshed, Tessellation};
use cadmpeg_ir::topology::Color;
use cadmpeg_ir::up_axis::UpAxis;
use cadmpeg_ir::CadIr;
use cadmpeg_registry::{forced_input, InputCatalog, ResolvedSource, DETECTION_PREFIX_LEN};
use cadmpeg_tessellate::{Options, Tessellator};
use glam::{DMat4, DVec3, DVec4};
use std::collections::{HashMap, HashSet};
use std::io::Cursor;

const MAX_PARTS: usize = 20_000;

fn rgb(c: &Color) -> [u8; 3] { [c.r, c.g, c.b].map(|v| (v.get() * 255.0).round() as u8) }

fn codec<'a>(cat: &'a InputCatalog, policy: &DecodePolicy, ext: &str, data: &[u8]) -> Result<&'a dyn Codec, String> {
    let arena = DecodeArena::new();
    let (ctx, _) = DecodeContext::from_root_bytes(&[], &arena, policy).map_err(|e| e.to_string())?;
    let prefix = data.get(..DETECTION_PREFIX_LEN).unwrap_or(data);
    let found = cat.resolve_seekable_source(&ctx, View::over_retained(prefix), &mut Cursor::new(data), None);
    if let Ok(ResolvedSource::Native { codec, .. }) = found { return Ok(codec); }
    // Вміст не впізнано: довіряємо розширенню.
    let forced = forced_input(ext).ok().flatten().ok_or("Вміст файлу не схожий на жоден відомий формат CAD")?;
    match cat.resolve_source(&ctx, View::over_retained(prefix), Some(forced)) {
        Ok(ResolvedSource::Native { codec, .. }) => Ok(codec),
        _ => Err("Вміст файлу не відповідає його розширенню".into()),
    }
}

pub fn load(data: &[u8], ext: &str, stem: &str) -> Result<Loaded, String> {
    let policy = DecodePolicy::desktop();
    let cat = InputCatalog::with_builtins();
    let codec = codec(&cat, &policy, ext, data)?;
    let opt = DecodeOptions { demand: DecodeDepth::Geometry.into(), policy, strictness: Default::default() };
    let res = codec.decode(&mut Cursor::new(data), &opt).map_err(|e| format!("Не вдалося розібрати файл: {e}"))?;
    build(res.ir(), stem)
}

/// Готова сітка одного тіла у власних координатах.
#[derive(Default)]
struct Body { name: String, hidden: bool, color: Option<[u8; 3]>, pos: Vec<DVec3>, idx: Vec<u32>, tri_col: Vec<Option<[u8; 3]>> }

fn add_stored(b: &mut Body, t: &Tessellation) {
    let base = b.pos.len() as u32;
    b.pos.extend(t.vertices().iter().map(|p| { let p = p.get(); DVec3::new(p.x, p.y, p.z) }));
    for tri in t.triangles() {
        b.idx.extend(tri.map(|i| i + base));
        b.tri_col.push(None);
    }
}

fn build(ir: &CadIr, stem: &str) -> Result<Loaded, String> {
    let g = &ir.geometry;
    // Кольори: спершу призначені вигляди, потім власні кольори тіл і граней.
    let looks: HashMap<&str, [u8; 3]> = ir.model.appearances.iter().filter_map(|a| Some((a.id.as_str(), rgb(a.base_color.as_ref()?)))).collect();
    let (mut body_col, mut face_col, mut def_col, mut occ_col) = (HashMap::new(), HashMap::new(), HashMap::new(), HashMap::new());
    for b in &ir.model.appearance_bindings {
        let Some(c) = looks.get(b.appearance.as_str()) else { continue };
        match &b.target.entity {
            AppearanceTarget::Body(i) => { body_col.insert(i.as_str(), *c); }
            AppearanceTarget::Face(i) => { face_col.insert(i.as_str(), *c); }
            AppearanceTarget::Definition(i) => { def_col.insert(i.as_str(), *c); }
            AppearanceTarget::Occurrence(i) => { occ_col.insert(i.as_str(), *c); }
            _ => {}
        }
    }
    let region_body: HashMap<&str, &str> = g.regions.iter().map(|r| (r.id.as_str(), r.body.as_str())).collect();
    let shell_body: HashMap<&str, &str> = g.shells.iter().filter_map(|s| Some((s.id.as_str(), *region_body.get(s.region.as_str())?))).collect();
    let mut faces_of: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in g.faces.iter().enumerate() {
        if let Some(b) = shell_body.get(f.shell.as_str()) { faces_of.entry(b).or_default().push(i); }
    }
    let mut stored: HashMap<&str, Vec<&Tessellation>> = HashMap::new();
    let mut lost: Vec<&Tessellation> = vec![];
    let mut loose_mesh: HashMap<&str, Vec<&Tessellation>> = HashMap::new();
    for t in ir.model.tessellations.iter().filter(|t| t.state.is_none() && t.triangle_count() > 0) {
        match &t.of {
            Meshed::Body { body, .. } => stored.entry(body.as_str()).or_default().push(t),
            Meshed::Display { definition } | Meshed::Definition { definition, .. } => loose_mesh.entry(definition.as_str()).or_default().push(t),
            Meshed::Presentation { .. } => {}
            Meshed::Unresolved => lost.push(t),
        }
    }

    // Точність відносно розміру моделі: і гвинт, і корпус виглядають гладко.
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in &g.points { let p = p.position(); let v = DVec3::new(p.x, p.y, p.z); lo = lo.min(v); hi = hi.max(v); }
    let size = if lo.x <= hi.x { (hi - lo).length() } else { 100.0 };
    let opt = Options { chord: (size * 4e-4).clamp(1e-4, 5.0), angle: 0.30, ..Options::default() };
    let mut skipped = 0;
    let mut tess = Tessellator::new(ir, opt);
    // Усі грані однією пачкою: так потоки завантажені рівномірно.
    let ids: Vec<&FaceId> = g.faces.iter().map(|f| &f.id).collect();
    let mut meshes: Vec<_> = tess.faces(&ids).into_iter().map(Some).collect();
    let mut bodies: HashMap<&str, Body> = HashMap::new();
    for b in &g.bodies {
        let id = b.id.as_str();
        let mut out = Body {
            name: b.name.clone().unwrap_or_default(),
            hidden: b.visible == Some(false),
            color: body_col.get(id).copied().or(b.color.as_ref().map(rgb)),
            ..Default::default()
        };
        let mut bad = 0;
        for &i in faces_of.get(id).into_iter().flatten() {
            let f = &g.faces[i];
            match meshes[i].take() {
                Some(Ok(m)) => {
                    let base = out.pos.len() as u32;
                    let col = face_col.get(f.id.as_str()).copied().or(f.color.as_ref().map(rgb));
                    out.pos.extend(m.positions.iter().map(|p| DVec3::new(p.x, p.y, p.z)));
                    for t in &m.triangles {
                        out.idx.extend(t.map(|v| v as u32 + base));
                        out.tri_col.push(col);
                    }
                }
                Some(Err(e)) => { if std::env::var_os("SHYBKA_DEBUG").is_some() { eprintln!("face {}: {e}", f.id.as_str()); } bad += 1 }
                None => bad += 1,
            }
        }
        // Файл зберіг власну сітку цього тіла - беремо її, якщо точну форму побудували не всю.
        if bad > 0 || out.idx.is_empty() {
            if let Some(ts) = stored.get(id) {
                out.pos.clear();
                out.idx.clear();
                out.tri_col.clear();
                ts.iter().for_each(|t| add_stored(&mut out, t));
                bad = 0;
            }
        }
        skipped += bad;
        if let Some(t) = b.transform { let m = mat(t.rows()); out.pos.iter_mut().for_each(|p| *p = m.transform_point3(*p)); }
        bodies.insert(id, out);
    }

    let up = if ir.up_axis == Some(UpAxis::Y) { DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2) } else { DMat4::IDENTITY };
    let mut w = Walk {
        defs: ir.model.product_definitions.iter().map(|d| (d.id.as_str(), d)).collect(),
        occs: ir.model.occurrences.iter().map(|o| (o.id.as_str(), o)).collect(),
        bodies: &bodies, loose: &loose_mesh, def_col, occ_col, used: HashSet::new(), parts: vec![],
    };
    let placed: HashSet<&str> = ir.model.occurrences.iter().map(|o| o.prototype.as_str()).collect();
    for d in &ir.model.product_definitions {
        if !placed.contains(d.id.as_str()) { w.def(d, up, None, false, 0); }
    }
    // Тіла, яких немає в структурі виробу.
    for b in &g.bodies {
        if !w.used.contains(b.id.as_str()) { w.put(&bodies[b.id.as_str()], up, None, false, ""); }
    }
    // Сітки невідомого призначення показуємо, лише коли іншого немає.
    if w.parts.is_empty() && !lost.is_empty() {
        let mut b = Body::default();
        lost.iter().for_each(|t| add_stored(&mut b, t));
        w.put(&b, up, None, false, "");
    }
    let mut parts = w.parts;
    if parts.iter().all(|p| p.hidden) { parts.iter_mut().for_each(|p| p.hidden = false); }
    if parts.is_empty() {
        let outside = ir.model.occurrences.len() > 0 && g.bodies.is_empty();
        return Err(if outside { "Це збірка, деталі якої лежать в окремих файлах. Відкрийте самі деталі" }
            else if skipped > 0 { "Форму цього файлу не вдалося побудувати" }
            else { "У файлі не знайдено тіл, які можна показати" }.into());
    }
    for (i, p) in parts.iter_mut().enumerate() {
        if p.name.trim().is_empty() && i == 0 { p.name = stem.into(); }
    }
    Ok(Loaded { parts, skipped, ..Default::default() })
}

fn mat(r: [[f64; 4]; 4]) -> DMat4 { DMat4::from_cols(DVec4::from(r[0]), DVec4::from(r[1]), DVec4::from(r[2]), DVec4::from(r[3])).transpose() }

struct Walk<'a> {
    defs: HashMap<&'a str, &'a ProductDefinition>,
    occs: HashMap<&'a str, &'a Occurrence>,
    bodies: &'a HashMap<&'a str, Body>,
    loose: &'a HashMap<&'a str, Vec<&'a Tessellation>>,
    def_col: HashMap<&'a str, [u8; 3]>,
    occ_col: HashMap<&'a str, [u8; 3]>,
    used: HashSet<&'a str>,
    parts: Vec<Part>,
}
impl<'a> Walk<'a> {
    fn def(&mut self, d: &'a ProductDefinition, m: DMat4, col: Option<[u8; 3]>, hidden: bool, depth: u32) {
        if depth > 64 || self.parts.len() > MAX_PARTS { return; }
        let col = col.or(self.def_col.get(d.id.as_str()).copied());
        let name = d.label.as_deref().or(d.source_name.as_deref()).unwrap_or("").to_string();
        for b in &d.bodies {
            let Some(body) = self.bodies.get(b.as_str()) else { continue };
            self.used.insert(self.bodies.get_key_value(b.as_str()).unwrap().0);
            self.put(body, m, col, hidden, &name);
        }
        for t in self.loose.get(d.id.as_str()).into_iter().flatten() {
            let mut b = Body::default();
            if let Meshed::Definition { name, color, visible, .. } = &t.of {
                b.name = name.as_ref().map(|n| n.as_str().to_string()).unwrap_or_default();
                b.color = color.as_ref().map(rgb);
                b.hidden = *visible == Some(false);
            } else if !d.bodies.is_empty() { continue }
            add_stored(&mut b, t);
            self.put(&b, m, col, hidden, &name);
        }
        for o in &d.occurrences {
            let Some(o) = self.occs.get(o.as_str()).copied() else { continue };
            if o.suppressed == Some(true) { continue; }
            let Some(p) = self.defs.get(o.prototype.as_str()).copied() else { continue };
            let m = o.transform.map_or(m, |t| m * mat(t.rows()));
            let c = self.occ_col.get(o.id.as_str()).copied().or(col);
            self.def(p, m, c, hidden || o.visible == Some(false), depth + 1);
        }
    }
    fn put(&mut self, b: &Body, m: DMat4, outer: Option<[u8; 3]>, hidden: bool, owner: &str) {
        if b.idx.is_empty() || self.parts.len() > MAX_PARTS { return; }
        let pos = b.pos.iter().map(|p| m.transform_point3(*p).as_vec3().to_array()).collect();
        let color = b.color.or(outer);
        let name = if b.name.trim().is_empty() { owner.to_string() } else { b.name.clone() };
        let mut p = Part { name, color, hidden: hidden || b.hidden, pos, idx: b.idx.clone(), ..Default::default() };
        if m.determinant() < 0.0 { p.idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2)); }
        if b.tri_col.iter().any(Option::is_some) {
            let base = color.unwrap_or(shybka_core::load::DEFAULT_COLOR);
            p = shybka_core::load::colorize(p, b.tri_col.iter().map(|c| c.unwrap_or(base)).collect());
        }
        self.parts.push(p);
    }
}
