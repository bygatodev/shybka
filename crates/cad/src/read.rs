//! CAD-формати через cadmpeg: файл -> точна модель (тіла, грані, криві) -> трикутники.
use shybka_core::load::{Loaded, Part};
use cadmpeg_core::decode::{DecodeArena, DecodeContext, DecodeDepth, DecodePolicy, View};
use cadmpeg_ir::appearance::AppearanceTarget;
use cadmpeg_ir::codec::{Codec, DecodeOptions};
use cadmpeg_ir::ids::FaceId;
use cadmpeg_ir::products::{Occurrence, ProductDefinition};
use cadmpeg_ir::tessellation::{Meshed, Tessellation};
use cadmpeg_ir::geometry::analytic::{ConeSurface, CylinderSurface, PlaneSurface};
use cadmpeg_ir::geometry::procedural_surfaces::ProceduralSurfaceDefinition;
use cadmpeg_ir::geometry::{ProceduralSurface, SolvedSurfaceGeometry, SurfaceGeometry};
use cadmpeg_ir::math::{Point3, Vector3};
use cadmpeg_ir::topology::{Color, FaceLoops, Sense};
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
    // На 32-бітних телефонах програма має щонайбільше 2-4 ГБ адрес: краще відмова, ніж закриття.
    let policy = if cfg!(target_pointer_width = "32") { DecodePolicy::service() } else { DecodePolicy::desktop() };
    let cat = InputCatalog::with_builtins();
    let codec = codec(&cat, &policy, ext, data)?;
    let opt = DecodeOptions { demand: DecodeDepth::Geometry.into(), policy, strictness: Default::default() };
    let res = codec.decode(&mut Cursor::new(data), &opt).map_err(|e| format!("Не вдалося розібрати файл: {e}"))?;
    let (mut ir, ..) = res.into_parts();
    let kept = if matches!(ext, "igs" | "iges") { straighten(&mut ir) } else { vec![] };
    let meshes = mesh(&mut ir, kept);
    build(&ir, meshes, stem)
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

type Mesh = Result<cadmpeg_tessellate::FaceMesh, cadmpeg_tessellate::Refusal>;

type Splines = Vec<(String, SolvedSurfaceGeometry)>;

/// IGES описує циліндри й конуси як обертання відрізка, а читач тримає поруч ще й сплайн цієї поверхні. Відлік уздовж
/// відрізка в них різний (міліметри й частка від 0 до 1), тож контури граней збиваються: стінки зникали або рвалися.
/// Міняємо такі поверхні на звичайні циліндр, конус чи площину, а решту обертань лишаємо без сплайна.
/// Повертає відкладені сплайни: вони ще знадобляться граням, які без них не склалися.
fn straighten(ir: &mut CadIr) -> Splines {
    let mut kept: Splines = vec![];
    let v = |p: cadmpeg_ir::math::Point3| DVec3::new(p.x, p.y, p.z);
    let (pt, dir) = (|p: DVec3| Point3::new(p.x, p.y, p.z), |p: DVec3| Vector3::new(p.x, p.y, p.z));
    // Поверхня -> чи повернута її нормаль у протилежний бік.
    let mut done: HashMap<String, bool> = HashMap::new();
    let made: HashMap<&str, &ProceduralSurface> = ir.geometry.procedural_surfaces.iter().filter(|p| p.directrix_carrier_interval().is_some()).map(|p| (p.id.as_str(), p)).collect();
    for s in &mut ir.geometry.surfaces {
        let SurfaceGeometry::Procedural { construction, cache } = &mut s.geometry else { continue };
        let Some(ProceduralSurfaceDefinition::Revolution(r)) = made.get(construction.as_str()).map(|p| p.definition()) else { continue };
        let ends = match cache {
            Some(SolvedSurfaceGeometry::Nurbs(n)) if *r.transposed() && n.v_degree() == 1 && n.v_count() == 2 => n.pole(0, 0).zip(n.pole(0, 1)),
            Some(SolvedSurfaceGeometry::Nurbs(n)) if !*r.transposed() && n.u_degree() == 1 && n.u_count() == 2 => n.pole(0, 0).zip(n.pole(1, 0)),
            _ => None,
        };
        let solid = ends.and_then(|(a, b)| {
            let (a, b) = (v(a.get()), v(b.get()));
            let (o, w) = (v(r.axis_origin().get()), { let d = Vector3::from(r.axis_direction()); DVec3::new(d.x, d.y, d.z).normalize_or_zero() });
            let foot = |p: DVec3| o + w * (p - o).dot(w);
            let (ra, rb) = (a - foot(a), b - foot(b));
            let (la, lb, len) = (ra.length(), rb.length(), (b - a).length());
            let small = 1e-6 * len.max(la).max(lb);
            // Відрізок, що не лежить в одній площині з віссю, дає гіперболоїд: його не чіпаємо.
            if len <= small || la.max(lb) <= small || ra.cross(rb).length() > small * la.max(lb) || ra.dot(rb) < 0.0 { return None; }
            let out = if la > lb { ra / la } else { rb / lb };
            let h = (b - a).dot(w);
            let g = if h.abs() <= small { SolvedSurfaceGeometry::Plane(PlaneSurface::try_new(pt(foot(a)), dir(w), dir(out)).ok()?) }
                else if (la - lb).abs() <= small { SolvedSurfaceGeometry::Cylinder(CylinderSurface::try_new(pt(foot(a)), dir(w), dir(out), la).ok()?) }
                else {
                    let (from, less, up) = if la < lb { (a, la, h.signum()) } else { (b, lb, -h.signum()) };
                    SolvedSurfaceGeometry::Cone(ConeSurface::try_new(pt(foot(from)), dir(w * up), dir(out), if less <= small { 0.0 } else { less }, 1.0, ((la - lb).abs() / h.abs()).atan()).ok()?)
                };
            let turn = w.cross(out);
            let normal = if *r.transposed() { turn.cross(b - a) } else { (b - a).cross(turn) };
            Some((g, normal.dot(if h.abs() <= small { w } else { out }) < 0.0))
        });
        if let Some((g, back)) = solid { done.insert(s.id.as_str().to_string(), back); s.geometry = SurfaceGeometry::Solved(g); } else if let Some(c) = cache.take() { kept.push((s.id.as_str().to_string(), c)); }
    }
    // Криві на старій поверхні для нової не годяться: читач знайде їх сам за просторовими.
    let mut on: HashSet<String> = HashSet::new();
    for f in &mut ir.geometry.faces {
        let Some(back) = done.get(f.surface.as_str()) else { continue };
        if *back { f.sense = if f.sense == Sense::Reversed { Sense::Forward } else { Sense::Reversed }; }
        on.insert(f.id.as_str().to_string());
    }
    let loops: HashSet<&str> = ir.geometry.loops.iter().filter(|l| on.contains(l.face.as_str())).map(|l| l.id.as_str()).collect();
    for c in ir.geometry.coedges.iter_mut().filter(|c| loops.contains(c.owner_loop.as_str())) { c.pcurves.clear(); }
    kept
}

/// Скільки разів контур грані «стрибає» на поверхні там, де в просторі він неперервний. Так буває, коли крива на поверхні
/// записана в інших одиницях, ніж сама поверхня (IGES): грань тоді виходить покрученою. Стрибок на повний оберт законний.
fn jumps(m: &Mesh) -> usize {
    let Ok(m) = m else { return usize::MAX };
    if m.triangles.is_empty() { return usize::MAX; }
    let c = &m.coedges;
    let mut span = [0.0f64; 2];
    for k in 0..2 { let (lo, hi) = c.iter().flat_map(|c| &c.uv).fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p[k]), hi.max(p[k]))); span[k] = hi - lo; }
    (0..c.len()).filter(|&i| {
        let (a, b) = (&c[i], &c[(i + 1) % c.len()]);
        let (Some(p), Some(q), Some(u), Some(v)) = (a.points.last(), b.points.first(), a.uv.last(), b.uv.first()) else { return false };
        let near = (p.x - q.x).abs().max((p.y - q.y).abs()).max((p.z - q.z).abs()) < 1e-3;
        near && (0..2).any(|k| { let d = (u[k] - v[k]).abs(); let t = d / std::f64::consts::TAU; d > 0.01 * span[k] && (t - t.round()).abs() > 1e-3 })
    }).count()
}

/// Трикутники кожної грані, у порядку граней моделі.
fn mesh(ir: &mut CadIr, kept: Splines) -> Vec<Option<Mesh>> {
    // Точність відносно розміру моделі: і гвинт, і корпус виглядають гладко.
    let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for p in &ir.geometry.points { let p = p.position(); let v = DVec3::new(p.x, p.y, p.z); lo = lo.min(v); hi = hi.max(v); }
    let size = if lo.x <= hi.x { (hi - lo).length() } else { 100.0 };
    let opt = Options { chord: (size * 4e-4).clamp(1e-4, 5.0), angle: 0.30, max_vertices: 20_000, ..Options::default() };
    let mut tess = Tessellator::new(ir, opt);
    // Усі грані однією пачкою: так потоки завантажені рівномірно.
    let ids: Vec<&FaceId> = ir.geometry.faces.iter().map(|f| &f.id).collect();
    let mut meshes: Vec<Option<Mesh>> = tess.faces(&ids).into_iter().map(Some).collect();
    // Біля вершини конуса чи складки поверхні кут між сусідніми точками не меншає, хоч скільки їх додавай: одна така
    // грань забирала сотні тисяч трикутників. Її будуємо ще раз, зважаючи лише на відстань до поверхні.
    for (k, turn, limit) in [(1.0, 1.2, 60_000), (4.0, std::f64::consts::PI, 20_000)] {
        let over: Vec<usize> = (0..meshes.len()).filter(|&i| matches!(&meshes[i], Some(Ok(m)) if m.refinement_exhausted && m.positions.len() > 8_000)).collect();
        if over.is_empty() { break; }
        tess.set_options(Options { chord: opt.chord * k, angle: turn, max_vertices: limit, ..opt });
        let again: Vec<&FaceId> = over.iter().map(|&i| ids[i]).collect();
        for (i, m) in over.into_iter().zip(tess.faces(&again)) { if m.is_ok() { meshes[i] = Some(m); } }
    }
    if !kept.is_empty() {
        let mut lost: HashMap<&str, Vec<usize>> = HashMap::new();
        for (i, f) in ir.geometry.faces.iter().enumerate() { if meshes[i].as_ref().is_some_and(|m| jumps(m) > 0) { lost.entry(f.surface.as_str()).or_default().push(i); } }
        let mut kept: HashMap<String, SolvedSurfaceGeometry> = kept.into_iter().collect();
        let mut bad = vec![];
        for s in &mut ir.geometry.surfaces {
            let (Some(f), SurfaceGeometry::Procedural { cache, .. }) = (lost.get(s.id.as_str()), &mut s.geometry) else { continue };
            if let Some(c) = kept.remove(s.id.as_str()) { *cache = Some(c); bad.extend_from_slice(f); }
        }
        let ids: Vec<FaceId> = bad.iter().map(|&i| ir.geometry.faces[i].id.clone()).collect();
        let mut tess = Tessellator::new(ir, opt);
        for (i, m) in bad.into_iter().zip(tess.faces(&ids.iter().collect::<Vec<_>>())) { if meshes[i].as_ref().map_or(usize::MAX, jumps) > jumps(&m) { meshes[i] = Some(m); } }
    }
    // Криві на поверхні, записані у файлі, бувають хибні (часто в IGES), і контур грані не сходиться.
    // Для таких граней беремо лише просторові криві: їхнє місце на поверхні знаходить сам читач.
    // А якщо контур збігся в нуль (лише шов кулі чи тора), то межі немає: грань - уся поверхня.
    for whole in [false, true] {
        let mut bad: Vec<usize> = (0..meshes.len()).filter(|&i| match &meshes[i] { Some(Ok(m)) if whole => m.triangles.is_empty(), Some(m) => !whole && jumps(m) > 0, None => false }).collect();
        if bad.is_empty() { continue; }
        if whole {
            // Лише шов: кожне ребро проходиться двічі, полюс - це ребро без кривої. Інакше це просто вузька смужка, і вся поверхня тут зайва.
            let face_of: HashMap<&str, &str> = ir.geometry.loops.iter().map(|l| (l.id.as_str(), l.face.as_str())).collect();
            let mut uses: HashMap<&str, HashMap<&str, u32>> = HashMap::new();
            for c in &ir.geometry.coedges { if let Some(f) = face_of.get(c.owner_loop.as_str()) { *uses.entry(f).or_default().entry(c.edge.as_str()).or_default() += 1; } }
            let poles: HashSet<&str> = ir.geometry.edges.iter().filter(|e| e.curve().is_none()).map(|e| e.id.as_str()).collect();
            bad.retain(|&i| uses.get(ir.geometry.faces[i].id.as_str()).is_some_and(|u| u.iter().all(|(e, n)| *n == 2 || poles.contains(e))));
        }
        let ids: Vec<FaceId> = bad.iter().map(|&i| ir.geometry.faces[i].id.clone()).collect();
        let mut any = whole;
        if whole {
            for &i in &bad { ir.geometry.faces[i].loops = FaceLoops::Unspecified { loops: vec![] }; }
        } else {
            let loops: HashSet<String> = { let f: HashSet<&str> = ids.iter().map(|i| i.as_str()).collect(); ir.geometry.loops.iter().filter(|l| f.contains(l.face.as_str())).map(|l| l.id.as_str().to_string()).collect() };
            for c in ir.geometry.coedges.iter_mut().filter(|c| !c.pcurves.is_empty() && loops.contains(c.owner_loop.as_str())) { c.pcurves.clear(); any = true; }
        }
        if !any { continue; }
        let mut tess = Tessellator::new(ir, opt);
        for (i, m) in bad.into_iter().zip(tess.faces(&ids.iter().collect::<Vec<_>>())) { if meshes[i].as_ref().map_or(usize::MAX, jumps) > jumps(&m) { meshes[i] = Some(m); } }
    }
    meshes
}

fn build(ir: &CadIr, mut meshes: Vec<Option<Mesh>>, stem: &str) -> Result<Loaded, String> {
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

    let mut skipped = 0;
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
                // Грань без жодного трикутника - теж утрачена.
                Some(Ok(m)) if m.triangles.is_empty() => bad += 1,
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
    /// Rhino зберігає поруч із точними тілами ще й сітки для показу. Сітку беремо, лише коли її тіла немає або воно вийшло порожнім.
    fn alone(&self, t: &Tessellation) -> bool {
        let Some((_, id)) = t.id.as_str().strip_prefix("rhino:").and_then(|i| i.split_once('#')) else { return false };
        let id = id.rsplit_once('.').map_or(id, |x| x.0);
        !self.bodies.iter().any(|(k, b)| !b.idx.is_empty() && k.split_once('#').is_some_and(|(_, k)| k.trim_end_matches(".caps") == id))
    }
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
            } else if !d.bodies.is_empty() && !self.alone(t) { continue }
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
