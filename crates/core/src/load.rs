//! Читання файлів. Кожен формат зводиться до списку `Part`: координати + (необов'язково) індекси й кольори.
use crate::formats::Reader;
use glam::{Affine3A, Mat4, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const DEFAULT_COLOR: [u8; 3] = [184, 184, 182];
const MAX_TRIS: usize = 150_000_000;

/// Колір для показу. Чорне лишається чорним, лише найтемніше трохи підняте, щоб було куди лягти тіні.
/// Форму темних деталей показують полиск і світлі ребра. На файл це не впливає.
pub fn shown(c: [u8; 3]) -> [u8; 3] {
    const FLOOR: u8 = 22;
    let hi = c[0].max(c[1]).max(c[2]);
    c.map(|x| x + FLOOR.saturating_sub(hi))
}
/// Чи такий темний колір, що звичайних чорних ребер на ньому не видно.
pub fn is_dark(c: [u8; 3]) -> bool { c[0].max(c[1]).max(c[2]) < 80 }

#[derive(Default, Clone)]
pub struct Part {
    pub name: String,
    pub color: Option<[u8; 3]>,
    pub hidden: bool,
    pub pos: Vec<[f32; 3]>,
    /// Порожній, якщо кожні три вершини - окремий трикутник.
    pub idx: Vec<u32>,
    /// Колір кожної вершини або порожньо.
    pub vcol: Vec<[u8; 4]>,
    /// Координати текстури для кожної вершини (початок - лівий верхній кут) або порожньо.
    pub uv: Vec<[f32; 2]>,
    pub tex: Option<Arc<Texture>>,
    /// Сітка до розфарбування: фарба ділить трикутники, а розміри, ребра й лінійка рахуються за цією.
    pub base: Option<Arc<Part>>,
}
/// Розпакована картинка, RGBA.
pub struct Texture { pub w: u32, pub h: u32, pub px: Vec<u8> }
impl Texture {
    pub fn decode(b: &[u8]) -> Option<Arc<Texture>> {
        let mut rd = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
        let mut lim = image::Limits::default();
        lim.max_alloc = Some(1 << 30);
        rd.limits(lim);
        let mut i = rd.decode().ok()?;
        // Більше 4096 на екрані не видно, а пам'ять відеокарти з'їдає.
        if i.width().max(i.height()) > 4096 { i = i.thumbnail(4096, 4096); }
        let i = i.into_rgba8();
        Some(Arc::new(Texture { w: i.width(), h: i.height(), px: i.into_raw() }))
    }
    pub fn at(&self, u: f32, v: f32) -> [u8; 3] {
        let f = |c: f32, n: u32| (((c - c.floor()) * n as f32) as u32).min(n - 1);
        let i = (f(v, self.h) as usize * self.w as usize + f(u, self.w) as usize) * 4;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }
}

impl Part {
    /// Початкова форма тіла, без поділу фарбою.
    pub fn solid(&self) -> &Part { self.base.as_deref().unwrap_or(self) }
    pub fn tris(&self) -> usize {
        if self.idx.is_empty() { self.pos.len() / 3 } else { self.idx.len() / 3 }
    }
    #[inline]
    pub fn tri(&self, t: usize) -> [Vec3; 3] {
        let g = |k: usize| {
            let i = t * 3 + k;
            Vec3::from(self.pos[if self.idx.is_empty() { i } else { self.idx[i] as usize }])
        };
        [g(0), g(1), g(2)]
    }
    /// Відкидає биті трикутники, щоб пошкоджений файл не впустив програму.
    fn sanitize(&mut self) {
        let n = self.pos.len();
        if !self.vcol.is_empty() && self.vcol.len() != n {
            self.vcol.clear();
        }
        if self.uv.len() != n || self.tex.is_none() { self.uv.clear(); self.tex = None; }
        let finite = self.pos.par_iter().all(|p| p.iter().all(|c| c.is_finite()));
        if self.idx.is_empty() {
            let keep = n / 3 * 3;
            self.pos.truncate(keep);
            self.vcol.truncate(keep);
            self.uv.truncate(keep);
            if !finite {
                let ok: Vec<bool> = self.pos.chunks_exact(3).map(|t| t.iter().flatten().all(|c| c.is_finite())).collect();
                let mut i = 0;
                self.pos.retain(|_| { i += 1; ok[(i - 1) / 3] });
                i = 0;
                self.vcol.retain(|_| { i += 1; ok[(i - 1) / 3] });
                i = 0;
                self.uv.retain(|_| { i += 1; ok[(i - 1) / 3] });
            }
        } else {
            let keep = self.idx.len() / 3 * 3;
            self.idx.truncate(keep);
            let good = |i: &u32| (*i as usize) < n && (finite || self.pos[*i as usize].iter().all(|c| c.is_finite()));
            if !self.idx.par_iter().all(good) {
                self.idx = self.idx.chunks_exact(3).filter(|t| t.iter().all(good)).flatten().copied().collect();
            }
            if self.idx.is_empty() {
                self.pos.clear();
            }
            for p in &mut self.pos {
                if !p.iter().all(|c| c.is_finite()) { *p = [0.0; 3]; }
            }
        }
    }
}

type Res<T> = Result<T, String>;
fn err<T>(s: impl Into<String>) -> Res<T> { Err(s.into()) }

pub fn ext(p: &Path) -> String {
    p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Розібрана модель. `skipped` - скільки граней точної геометрії не вдалося побудувати.
#[derive(Clone, Default)]
pub struct Loaded { pub parts: Vec<Part>, pub skipped: usize }

pub fn load(path: &Path) -> Res<Loaded> {
    let data = std::fs::read(path).map_err(|e| format!("Не вдалося прочитати файл: {e}"))?;
    load_bytes(&data, path, true)
}

/// `on_disk` = false, коли є лише вміст без сусідніх файлів (так читає Провідник).
pub fn load_bytes(data: &[u8], path: &Path, on_disk: bool) -> Res<Loaded> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let e = ext(path);
    let mut skipped = 0;
    let via_assimp = || crate::assimp::load(data, on_disk.then_some(path), &e);
    let mut parts = match crate::formats::reader(&e) {
        Some(Reader::Own) => match e.as_str() {
            "stl" => stl(data, &stem)?,
            "obj" => obj(data, path, &stem)?,
            "ply" => ply(data, &stem)?,
            "off" => off(data, &stem)?,
            "3mf" => threemf(data)?,
            "amf" => amf(data)?,
            // Стиснений glTF (Draco) розпаковує Assimp.
            _ => gltf_file(data, path).or_else(|e| via_assimp().map_err(|_| e))?,
        },
        Some(Reader::Cad) => { let l = crate::cad::load(data, &e, &stem)?; skipped = l.skipped; l.parts }
        Some(Reader::Assimp) if e == "wrl" => crate::vrml::load(data)?,
        Some(Reader::Assimp) => via_assimp()?,
        None => return err(format!("Формат «.{e}» не підтримується")),
    };
    parts.par_iter_mut().for_each(Part::sanitize);
    parts.retain(|p| p.tris() > 0);
    if parts.is_empty() {
        return err("У файлі немає поверхонь, які можна показати");
    }
    for (i, p) in parts.iter_mut().enumerate() {
        if p.name.trim().is_empty() { p.name = if i == 0 { stem.clone() } else { format!("Тіло {}", i + 1) }; }
    }
    Ok(Loaded { parts, skipped })
}

// ---------- спільне ----------

#[inline]
fn rd32(b: &[u8], o: usize) -> f32 { f32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
#[inline]
fn ru32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

/// Числа й слова, розділені пробілами.
struct Tok<'a> { b: &'a [u8], i: usize }
impl<'a> Tok<'a> {
    fn new(b: &'a [u8]) -> Self { Tok { b, i: 0 } }
    #[inline]
    fn next(&mut self) -> Option<&'a [u8]> {
        let b = self.b;
        while self.i < b.len() && b[self.i] <= b' ' { self.i += 1; }
        let s = self.i;
        while self.i < b.len() && b[self.i] > b' ' { self.i += 1; }
        if s == self.i { None } else { Some(&b[s..self.i]) }
    }
    #[inline]
    fn f(&mut self) -> Option<f32> { num(self.next()?) }
    fn rest(&self) -> String { String::from_utf8_lossy(&self.b[self.i.min(self.b.len())..]).trim().to_string() }
}
#[inline]
fn num(b: &[u8]) -> Option<f32> { fast_float2::parse::<f32, _>(b).ok() }
fn int(b: &[u8]) -> Option<i64> {
    let b = b.trim_ascii();
    let (neg, d) = match b.first()? { b'-' => (true, &b[1..]), b'+' => (false, &b[1..]), _ => (false, b) };
    if d.is_empty() || d.len() > 18 { return None; }
    let mut v = 0i64;
    for c in d { if !c.is_ascii_digit() { return None; } v = v * 10 + (c - b'0') as i64; }
    Some(if neg { -v } else { v })
}
/// Ділить дані на шматки для різних потоків; межі припадають на байт `at`.
fn split(b: &[u8], at: u8) -> Vec<&[u8]> {
    let n = (b.len() / (1 << 20)).clamp(1, rayon::current_num_threads() * 4);
    let (mut out, mut s) = (Vec::with_capacity(n), 0);
    for i in 1..=n {
        let e = if i == n { b.len() } else { let m = (b.len() / n * i).max(s); m + memchr::memchr(at, &b[m..]).unwrap_or(b.len() - m) };
        out.push(&b[s..e]);
        s = e;
    }
    out
}

fn lines(b: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut i = 0;
    std::iter::from_fn(move || {
        if i >= b.len() { return None; }
        let e = memchr::memchr(b'\n', &b[i..]).map_or(b.len(), |n| i + n);
        let l = &b[i..e];
        i = e + 1;
        Some(l)
    })
}

/// Трикутники з кольорами по гранях. Один колір на всі - звичайне тіло, інакше кольори йдуть у вершини.
pub fn colorize(mut p: Part, tri_col: Vec<[u8; 3]>) -> Part {
    let Some(&first) = tri_col.first() else { return p };
    if tri_col.iter().all(|c| *c == first) {
        p.color = Some(first);
        return p;
    }
    p.pos = p.idx.iter().map(|i| p.pos.get(*i as usize).copied().unwrap_or([f32::NAN; 3])).collect();
    p.idx.clear();
    p.vcol = tri_col.iter().flat_map(|c| [[c[0], c[1], c[2], 255]; 3]).collect();
    p
}

// ---------- STL ----------

fn stl(b: &[u8], stem: &str) -> Res<Vec<Part>> {
    let count = if b.len() >= 84 { ru32(b, 80) as usize } else { 0 };
    let exact = b.len() >= 84 && count.checked_mul(50).is_some_and(|n| n + 84 == b.len());
    let head = &b[..b.len().min(2048)];
    let ascii = !exact && head.trim_ascii_start().starts_with(b"solid") && memchr::memmem::find(head, b"facet").is_some();
    if ascii {
        return Ok(stl_ascii(b, stem));
    }
    if b.len() < 134 { return err("Файл STL порожній або пошкоджений"); }
    // Якщо лічильник у заголовку хибний, беремо стільки, скільки справді є.
    let n = ((b.len() - 84) / 50).min(if count == 0 { usize::MAX } else { count });
    let mut pos = vec![[0f32; 3]; n * 3];
    pos.par_chunks_mut(3 * 8192).zip(b[84..84 + n * 50].par_chunks(50 * 8192)).for_each(|(out, src)| {
        for (o, t) in out.chunks_exact_mut(3).zip(src.chunks_exact(50)) {
            for (k, v) in o.iter_mut().enumerate() {
                let s = 12 + k * 12;
                *v = [rd32(t, s), rd32(t, s + 4), rd32(t, s + 8)];
            }
        }
    });
    Ok(vec![Part { name: stem.into(), pos, ..Default::default() }])
}

fn stl_ascii(b: &[u8], stem: &str) -> Vec<Part> {
    let mut out: Vec<Part> = vec![];
    let mut cur = Part::default();
    for l in lines(b) {
        let l = l.trim_ascii_start();
        if l.len() > 6 && l[..6].eq_ignore_ascii_case(b"vertex") {
            let mut t = Tok::new(&l[6..]);
            cur.pos.push([t.f().unwrap_or(f32::NAN), t.f().unwrap_or(f32::NAN), t.f().unwrap_or(f32::NAN)]);
        } else if l.len() >= 5 && l[..5].eq_ignore_ascii_case(b"solid") {
            if !cur.pos.is_empty() { out.push(std::mem::take(&mut cur)); }
            cur.name = String::from_utf8_lossy(&l[5..]).trim().to_string();
        }
    }
    out.push(cur);
    if out.len() == 1 { out[0].name = stem.into(); }
    out
}

// ---------- OBJ ----------

#[derive(Clone)]
struct Mat { color: Option<[u8; 3]>, tex: Option<Arc<Texture>> }

fn mtl(path: &Path, mats: &mut Vec<Mat>, names: &mut HashMap<String, usize>) {
    let Ok(b) = std::fs::read(path) else { return };
    let mut cur = None;
    let mut seen: HashMap<String, Option<Arc<Texture>>> = HashMap::new();
    for l in lines(&b) {
        let mut t = Tok::new(l);
        match (t.next(), cur) {
            (Some(b"newmtl"), _) => {
                names.insert(t.rest(), mats.len());
                cur = Some(mats.len());
                mats.push(Mat { color: None, tex: None });
            }
            (Some(b"Kd"), Some(i)) => if let (Some(r), Some(g), Some(b)) = (t.f(), t.f(), t.f()) {
                mats[i].color = Some([r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
            },
            (Some(b"map_Kd"), Some(i)) => {
                // Перед назвою бувають параметри на кшталт «-s 1 1 1».
                let full = t.rest();
                let name = if full.starts_with('-') { full.rsplit(' ').next().unwrap_or("").to_string() } else { full };
                mats[i].tex = seen.entry(name.clone()).or_insert_with(|| beside(path, &name).and_then(|b| Texture::decode(&b))).clone();
            }
            _ => {}
        }
    }
}
/// Файл текстури поруч із моделлю: за вказаним шляхом або просто за назвою.
pub(crate) fn beside(model: &Path, name: &str) -> Option<Vec<u8>> {
    let name = name.replace('\\', "/");
    let dir = model.parent()?;
    std::fs::read(dir.join(&name)).or_else(|_| std::fs::read(dir.join(name.rsplit('/').next().unwrap_or("")))).ok()
}

fn obj(b: &[u8], path: &Path, stem: &str) -> Res<Vec<Part>> {
    struct Grp { name: String, idx: Vec<u32>, uv: Vec<u32>, mat: Vec<u32> }
    let new = |name: String| Grp { name, idx: vec![], uv: vec![], mat: vec![] };
    // Шматки файлу читаються паралельно. Від'ємні номери рахуються від поточного місця,
    // тож їх виправляємо, коли відомо, скільки вершин було в попередніх шматках.
    enum Ev { Group(String), Use(String), Lib(String) }
    #[derive(Default)]
    struct Chunk { pos: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, vcol: Vec<[u8; 4]>, idx: Vec<u32>, uv: Vec<u32>, rel: Vec<u32>, rel_uv: Vec<u32>, ev: Vec<(usize, Ev)> }
    let chunks: Vec<Chunk> = split(b, b'\n').into_par_iter().map(|b| {
        let mut c = Chunk::default();
        // Номер і ознака відносного.
        let mut poly: Vec<(u32, u32, bool, bool)> = vec![];
        let fix = |w: &[u8], n: usize| {
            let i = int(w).unwrap_or(0);
            if i < 0 { ((n as i64 + i) as i32 as u32, true) } else { (u32::try_from(i - 1).unwrap_or(u32::MAX), false) }
        };
        for l in lines(b) {
            let mut t = Tok::new(l);
            match t.next() {
                Some(b"v") => {
                    c.pos.push([t.f().unwrap_or(f32::NAN), t.f().unwrap_or(f32::NAN), t.f().unwrap_or(f32::NAN)]);
                    // Нестандартне, але поширене розширення: v x y z r g b
                    if let (Some(r), Some(g), Some(b)) = (t.f(), t.f(), t.f()) {
                        c.vcol.resize(c.pos.len() - 1, [DEFAULT_COLOR[0], DEFAULT_COLOR[1], DEFAULT_COLOR[2], 255]);
                        let k = [r, g, b].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8);
                        c.vcol.push([k[0], k[1], k[2], 255]);
                    }
                }
                Some(b"vt") => c.uvs.push([t.f().unwrap_or(0.0), 1.0 - t.f().unwrap_or(0.0)]),
                Some(b"f") => {
                    poly.clear();
                    while let Some(w) = t.next() {
                        let e = memchr::memchr(b'/', w).unwrap_or(w.len());
                        let (v, rv) = fix(&w[..e], c.pos.len());
                        let u = w.get(e + 1..).map_or(&b""[..], |r| &r[..memchr::memchr(b'/', r).unwrap_or(r.len())]);
                        let (u, ru) = if u.is_empty() { (u32::MAX, false) } else { fix(u, c.uvs.len()) };
                        poly.push((v, u, rv, ru));
                    }
                    for k in 2..poly.len() { for p in [poly[0], poly[k - 1], poly[k]] {
                        if p.2 { c.rel.push(c.idx.len() as u32); }
                        c.idx.push(p.0);
                        // Координати текстур пишемо, лише коли вони є.
                        if p.1 != u32::MAX {
                            if p.3 { c.rel_uv.push(c.idx.len() as u32 - 1); }
                            c.uv.resize(c.idx.len() - 1, u32::MAX);
                            c.uv.push(p.1);
                        }
                    } }
                }
                Some(b"o") | Some(b"g") => c.ev.push((c.idx.len(), Ev::Group(t.rest()))),
                Some(b"usemtl") => c.ev.push((c.idx.len(), Ev::Use(t.rest()))),
                Some(b"mtllib") => c.ev.push((c.idx.len(), Ev::Lib(t.rest()))),
                _ => {}
            }
        }
        c
    }).collect();
    let total: usize = chunks.iter().map(|c| c.pos.len()).sum();
    let faces: usize = chunks.iter().map(|c| c.idx.len()).sum();
    let mut pos: Vec<[f32; 3]> = Vec::with_capacity(total);
    let mut uvs: Vec<[f32; 2]> = vec![];
    let mut vcol: Vec<[u8; 4]> = vec![];
    let mut mats = vec![Mat { color: None, tex: None }];
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut groups = vec![new(stem.into())];
    groups[0].idx.reserve(faces);
    let mut mat = 0u32;
    for mut c in chunks {
        for i in &c.rel { let v = &mut c.idx[*i as usize]; *v = u32::try_from(pos.len() as i64 + *v as i32 as i64).unwrap_or(u32::MAX); }
        for i in &c.rel_uv { let v = &mut c.uv[*i as usize]; *v = u32::try_from(uvs.len() as i64 + *v as i32 as i64).unwrap_or(u32::MAX); }
        let mut at = 0;
        let end = c.idx.len();
        for (to, ev) in std::mem::take(&mut c.ev).into_iter().map(|(n, e)| (n, Some(e))).chain([(end, None)]) {
            if to > at {
                let g = groups.last_mut().unwrap();
                if !c.uv.is_empty() {
                    g.uv.resize(g.idx.len(), u32::MAX);
                    g.uv.extend_from_slice(&c.uv[at.min(c.uv.len())..to.min(c.uv.len())]);
                }
                g.idx.extend_from_slice(&c.idx[at..to]);
                g.mat.resize(g.idx.len() / 3, mat);
                at = to;
            }
            match ev {
                Some(Ev::Group(n)) => {
                    let g = groups.last_mut().unwrap();
                    if g.idx.is_empty() { g.name = if n.is_empty() { stem.into() } else { n } } else { groups.push(new(n)) }
                }
                Some(Ev::Use(n)) => mat = names.get(&n).copied().unwrap_or(0) as u32,
                Some(Ev::Lib(n)) => mtl(&path.with_file_name(n), &mut mats, &mut names),
                None => {}
            }
        }
        if !c.vcol.is_empty() { vcol.resize(pos.len(), [DEFAULT_COLOR[0], DEFAULT_COLOR[1], DEFAULT_COLOR[2], 255]); vcol.append(&mut c.vcol); }
        pos.append(&mut c.pos);
        uvs.append(&mut c.uvs);
    }
    groups.retain(|g| !g.idx.is_empty());
    // Деякі експортери пишуть тисячі груп - тоді одне спільне тіло і зрозуміліше, і швидше.
    if groups.len() > 500 {
        let mut all = new(stem.into());
        for g in groups.drain(..) { all.uv.resize(all.idx.len(), u32::MAX); all.uv.extend(g.uv); all.idx.extend(g.idx); all.mat.extend(g.mat); }
        groups.push(all);
    }
    let vc = vcol.len() == pos.len() && !vcol.is_empty();
    let single = groups.len() == 1;
    if single && groups[0].mat.iter().all(|m| mats[*m as usize].tex.is_none() && (vc || mats[*m as usize].color.is_none())) {
        // Найчастіший випадок без кольорів: нічого не копіюємо.
        let g = groups.pop().unwrap();
        return Ok(vec![Part { name: g.name, pos, idx: g.idx, vcol: if vc { vcol } else { vec![] }, ..Default::default() }]);
    }
    let at = |i: u32| pos.get(i as usize).copied().unwrap_or([f32::NAN; 3]);
    Ok(groups.into_par_iter().flat_map_iter(|g| {
        let mut out: Vec<Part> = vec![];
        // Кожна текстура групи - окрема частина з власними координатами.
        let mut used: Vec<u32> = g.mat.iter().copied().filter(|m| mats[*m as usize].tex.is_some()).collect();
        used.sort_unstable();
        used.dedup();
        for m in used {
            let mut p = Part { name: g.name.clone(), tex: mats[m as usize].tex.clone(), ..Default::default() };
            for (t, _) in g.mat.iter().enumerate().filter(|x| *x.1 == m) { for k in t * 3..t * 3 + 3 {
                p.pos.push(at(g.idx[k]));
                p.uv.push(g.uv.get(k).and_then(|i| uvs.get(*i as usize)).copied().unwrap_or([0.0; 2]));
            } }
            out.push(p);
        }
        // Решта лишає тільки свої вершини.
        let mut map: HashMap<u32, u32> = HashMap::new();
        let mut p = Part { name: g.name.clone(), ..Default::default() };
        let mut col = vec![];
        let mut any = false;
        for (t, m) in g.mat.iter().enumerate().filter(|x| mats[*x.1 as usize].tex.is_none()) {
            for i in &g.idx[t * 3..t * 3 + 3] {
                let n = *map.entry(*i).or_insert_with(|| {
                    p.pos.push(at(*i));
                    if vc { p.vcol.push(vcol.get(*i as usize).copied().unwrap_or([255; 4])); }
                    p.pos.len() as u32 - 1
                });
                p.idx.push(n);
            }
            any |= mats[*m as usize].color.is_some();
            col.push(mats[*m as usize].color.unwrap_or(DEFAULT_COLOR));
        }
        if !p.idx.is_empty() { out.push(if any && !vc { colorize(p, col) } else { p }); }
        out
    }).collect())
}

// ---------- PLY ----------

fn ply(b: &[u8], stem: &str) -> Res<Vec<Part>> {
    #[derive(Clone)]
    struct Prop { name: String, ty: u8, list: Option<u8> }
    struct Elem { name: String, n: usize, props: Vec<Prop> }
    let ty = |s: &[u8]| match s {
        b"char" | b"int8" => 0u8, b"uchar" | b"uint8" => 1, b"short" | b"int16" => 2, b"ushort" | b"uint16" => 3,
        b"int" | b"int32" => 4, b"uint" | b"uint32" => 5, b"float" | b"float32" => 6, _ => 7,
    };
    let size = |t: u8| [1usize, 1, 2, 2, 4, 4, 4, 8][t as usize];
    if !b.starts_with(b"ply") { return err("Це не файл PLY"); }
    let end = memchr::memmem::find(b, b"end_header").ok_or("Пошкоджений заголовок PLY")?;
    let body = memchr::memchr(b'\n', &b[end..]).map_or(b.len(), |n| end + n + 1);
    let mut fmt = 0; // 0 ascii, 1 little, 2 big
    let mut el: Vec<Elem> = vec![];
    for l in lines(&b[..end]) {
        let mut t = Tok::new(l);
        match t.next() {
            Some(b"format") => fmt = match t.next() { Some(b"ascii") => 0, Some(b"binary_big_endian") => 2, _ => 1 },
            Some(b"element") => {
                let name = t.next().map(|s| String::from_utf8_lossy(s).into_owned()).unwrap_or_default();
                el.push(Elem { name, n: t.next().and_then(int).unwrap_or(0).max(0) as usize, props: vec![] });
            }
            Some(b"property") => if let (Some(e), Some(a)) = (el.last_mut(), t.next()) {
                let (list, kind) = if a == b"list" { (t.next().map(ty), t.next().map(ty).unwrap_or(5)) } else { (None, ty(a)) };
                e.props.push(Prop { name: t.rest(), ty: kind, list });
            },
            _ => {}
        }
    }
    let data = &b[body.min(b.len())..];
    let mut tok = Tok::new(data);
    let mut at = 0usize;
    let mut read = |t: u8| -> Option<f64> {
        if fmt == 0 { return fast_float2::parse::<f64, _>(tok.next()?).ok(); }
        let n = size(t);
        let s = data.get(at..at + n)?;
        at += n;
        let mut a = [0u8; 8];
        a[..n].copy_from_slice(s);
        if fmt == 2 { a[..n].reverse(); }
        Some(match t {
            0 => a[0] as i8 as f64, 1 => a[0] as f64,
            2 => i16::from_le_bytes([a[0], a[1]]) as f64, 3 => u16::from_le_bytes([a[0], a[1]]) as f64,
            4 => i32::from_le_bytes([a[0], a[1], a[2], a[3]]) as f64, 5 => ru32(&a, 0) as f64,
            6 => rd32(&a, 0) as f64, _ => f64::from_le_bytes(a),
        })
    };
    let mut p = Part { name: stem.into(), ..Default::default() };
    'all: for e in &el {
        if e.props.is_empty() { continue; }
        let vert = e.name == "vertex";
        let find = |names: &[&str]| e.props.iter().position(|q| names.contains(&q.name.as_str()));
        let xyz = [find(&["x"]), find(&["y"]), find(&["z"])];
        let rgb = [find(&["red", "r", "diffuse_red"]), find(&["green", "g", "diffuse_green"]), find(&["blue", "b", "diffuse_blue"])];
        let colored = vert && rgb.iter().all(Option::is_some);
        let mut vals = vec![0f64; e.props.len()];
        let mut poly = vec![];
        for _ in 0..e.n {
            for (k, q) in e.props.iter().enumerate() {
                if let Some(lt) = q.list {
                    let Some(n) = read(lt) else { break 'all };
                    poly.clear();
                    for _ in 0..n as usize {
                        let Some(v) = read(q.ty) else { break 'all };
                        poly.push(v as u32);
                    }
                    if e.name == "face" && q.name.starts_with("vert") {
                        for k in 2..poly.len() { p.idx.extend([poly[0], poly[k - 1], poly[k]]); }
                    }
                } else {
                    let Some(v) = read(q.ty) else { break 'all };
                    vals[k] = v;
                }
            }
            if vert {
                p.pos.push(xyz.map(|i| i.map_or(0.0, |i| vals[i] as f32)));
                if colored {
                    let c = rgb.map(|i| { let i = i.unwrap(); if e.props[i].ty >= 6 { (vals[i] * 255.0) as u8 } else { vals[i] as u8 } });
                    p.vcol.push([c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    if p.idx.is_empty() { return err("У цьому PLY лише хмара точок, без поверхні"); }
    Ok(vec![p])
}

// ---------- OFF ----------

fn off(b: &[u8], stem: &str) -> Res<Vec<Part>> {
    let clean: Vec<u8> = lines(b).flat_map(|l| {
        let e = memchr::memchr(b'#', l).unwrap_or(l.len());
        l[..e].iter().copied().chain([b'\n'])
    }).collect();
    let s = clean.trim_ascii_start();
    let s = s.strip_prefix(b"OFF").ok_or("Підтримується лише звичайний текстовий OFF")?;
    let mut t = Tok::new(s);
    let mut n = || t.next().and_then(int).filter(|n| *n >= 0).map(|n| n as usize);
    let (Some(nv), Some(nf), Some(_)) = (n(), n(), n()) else { return err("Пошкоджений заголовок OFF") };
    let mut p = Part { name: stem.into(), ..Default::default() };
    for _ in 0..nv {
        let (Some(x), Some(y), Some(z)) = (t.f(), t.f(), t.f()) else { return err("Файл OFF обірваний") };
        p.pos.push([x, y, z]);
    }
    // Грані читаємо по рядках: після індексів може стояти колір.
    let rest = &s[t.i.min(s.len())..];
    for l in lines(rest).filter(|l| !l.trim_ascii().is_empty()).take(nf) {
        let mut t = Tok::new(l);
        let k = t.next().and_then(int).unwrap_or(0).max(0) as usize;
        let poly: Vec<u32> = (0..k).map_while(|_| t.next().and_then(int).map(|i| i as u32)).collect();
        for k in 2..poly.len() { p.idx.extend([poly[0], poly[k - 1], poly[k]]); }
    }
    Ok(vec![p])
}

// ---------- XML (3MF, AMF) ----------

struct Tag<'a> { name: &'a [u8], attrs: &'a [u8], close: bool, empty: bool, end: usize }
impl<'a> Tag<'a> {
    fn attrs(&self) -> impl Iterator<Item = (&'a [u8], &'a [u8])> {
        let (b, mut i) = (self.attrs, 0);
        std::iter::from_fn(move || {
            while i < b.len() && b[i] <= b' ' { i += 1; }
            let s = i;
            while i < b.len() && b[i] != b'=' { i += 1; }
            let name = local(b.get(s..i)?.trim_ascii());
            i += 1;
            while i < b.len() && b[i] <= b' ' { i += 1; }
            let q = *b.get(i)?;
            let e = i + 1 + memchr::memchr(q, b.get(i + 1..)?)?;
            let v = &b[i + 1..e];
            i = e + 1;
            Some((name, v))
        })
    }
    fn get(&self, k: &str) -> Option<&'a [u8]> { self.attrs().find(|a| a.0 == k.as_bytes()).map(|a| a.1) }
    fn text(&self, k: &str) -> Option<String> { self.get(k).map(unescape) }
    fn id(&self, k: &str) -> Option<u32> { self.get(k).and_then(int).and_then(|v| u32::try_from(v).ok()) }
}
/// Відкидає префікс простору імен.
fn local(n: &[u8]) -> &[u8] { memchr::memrchr(b':', n).map_or(n, |i| &n[i + 1..]) }
fn unescape(b: &[u8]) -> String {
    let s = String::from_utf8_lossy(b);
    if !s.contains('&') { return s.into_owned(); }
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}
/// Мінімальний потоковий розбір: лише теги, без побудови дерева.
struct Tags<'a> { b: &'a [u8], i: usize }
fn tags(b: &[u8]) -> Tags<'_> { Tags { b, i: 0 } }
impl<'a> Iterator for Tags<'a> {
    type Item = Tag<'a>;
    #[inline]
    fn next(&mut self) -> Option<Tag<'a>> { loop {
        let b = self.b;
        self.i += memchr::memchr(b'<', b.get(self.i..)?)? + 1;
        if b[self.i..].starts_with(b"!--") {
            self.i += memchr::memmem::find(&b[self.i..], b"-->")? + 3;
            continue;
        }
        let e = self.i + memchr::memchr(b'>', &b[self.i..])?;
        let mut s = &b[self.i..e];
        self.i = e + 1;
        if s.starts_with(b"?") || s.starts_with(b"!") { continue; }
        let close = s.starts_with(b"/");
        if close { s = &s[1..]; }
        let empty = s.ends_with(b"/");
        if empty { s = &s[..s.len() - 1]; }
        let n = s.iter().position(|c| *c <= b' ').unwrap_or(s.len());
        return Some(Tag { name: local(&s[..n]), attrs: &s[n..], close, empty, end: self.i });
    } }
}
impl<'a> Tags<'a> {
    /// Вміст щойно відкритого елемента `name`; розбір продовжиться після нього.
    fn inner(&mut self, name: &[u8]) -> &'a [u8] {
        let (b, s) = (self.b, self.i);
        for k in memchr::memmem::find_iter(&b[s..], name).map(|k| k + s) {
            // Закривальний тег, можливо з префіксом: </vertices> або </m:vertices>.
            let o = memchr::memrchr(b'<', &b[s..k]).map_or(s, |o| o + s);
            if b.get(o + 1) == Some(&b'/') && !b[o..k].contains(&b'>') { self.i = o; return &b[s..o]; }
        }
        self.i = b.len();
        &b[s..]
    }
}
fn hex(b: &[u8]) -> Option<[u8; 3]> {
    let s = std::str::from_utf8(b).ok()?.trim().trim_start_matches('#');
    let v = u32::from_str_radix(s.get(..6)?, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}
fn xform(b: &[u8]) -> Affine3A {
    let mut t = Tok::new(b);
    let mut m = [0f32; 12];
    for v in &mut m { match t.f() { Some(f) => *v = f, None => return Affine3A::IDENTITY } }
    Affine3A::from_cols_array(&m)
}
fn unit(u: Option<&[u8]>) -> f32 {
    match u {
        Some(b"micron") => 0.001, Some(b"centimeter") => 10.0, Some(b"inch") => 25.4,
        Some(b"foot") | Some(b"feet") => 304.8, Some(b"meter") => 1000.0, _ => 1.0,
    }
}

// ---------- 3MF ----------

struct Use { path: String, id: u32, m: Affine3A }
#[derive(Default)]
struct Obj { name: String, other: bool, pos: Vec<[f32; 3]>, idx: Vec<u32>, col: Vec<[u8; 3]>, color: Option<[u8; 3]>, uses: Vec<Use>, paint: Vec<(u32, Box<[u8]>)> }
#[derive(Default)]
struct ModelXml { objs: HashMap<u32, Obj>, items: Vec<Use>, scale: f32 }

fn join<T: Copy>(mut v: Vec<Vec<T>>) -> Vec<T> {
    if v.len() == 1 { return v.pop().unwrap(); }
    let mut out = Vec::with_capacity(v.iter().map(Vec::len).sum());
    for p in v { out.extend_from_slice(&p); }
    out
}
fn model_xml(b: &[u8], me: &str) -> ModelXml {
    let mut out = ModelXml { scale: 1.0, ..Default::default() };
    let mut pal: HashMap<u32, Vec<[u8; 3]>> = HashMap::new();
    let (mut pal_id, mut id, mut pid) = (0u32, 0u32, None);
    let mut o = Obj::default();
    let mut any_tri_col = false;
    let usage = |t: &Tag| Some(Use {
        path: t.text("path").map(|p| p.trim_start_matches('/').to_string()).unwrap_or_else(|| me.into()),
        id: t.id("objectid")?,
        m: t.get("transform").map_or(Affine3A::IDENTITY, xform),
    });
    let mut it = tags(b);
    while let Some(t) = it.next() {
        match t.name {
            b"vertices" if !t.close && !t.empty => {
                let parts: Vec<Vec<[f32; 3]>> = split(it.inner(b"vertices"), b'<').into_par_iter().map(|b| {
                    tags(b).filter(|t| t.name == b"vertex" && !t.close).map(|t| {
                        let mut v = [f32::NAN; 3];
                        for (k, x) in t.attrs() {
                            let i = match k { b"x" => 0, b"y" => 1, b"z" => 2, _ => continue };
                            v[i] = num(x.trim_ascii()).unwrap_or(f32::NAN);
                        }
                        v
                    }).collect()
                }).collect();
                o.pos = join(parts);
            }
            b"triangles" if !t.close && !t.empty => {
                let mut parts: Vec<(Vec<u32>, Vec<[u8; 3]>, bool, Vec<(u32, Box<[u8]>)>)> = split(it.inner(b"triangles"), b'<').into_par_iter().map(|b| {
                    let (mut idx, mut col, mut any, mut paint) = (vec![], vec![], false, vec![]);
                    for t in tags(b).filter(|t| t.name == b"triangle" && !t.close) {
                        let mut v = [u32::MAX; 3];
                        let (mut p, mut p1) = (pid, None);
                        for (k, x) in t.attrs() {
                            let n = int(x).and_then(|n| u32::try_from(n).ok());
                            match k {
                                b"v1" => v[0] = n.unwrap_or(u32::MAX), b"v2" => v[1] = n.unwrap_or(u32::MAX), b"v3" => v[2] = n.unwrap_or(u32::MAX),
                                b"pid" => p = n, b"p1" => p1 = n,
                                b"paint_color" | b"mmu_segmentation" if !x.is_empty() => paint.push((idx.len() as u32 / 3, x.into())),
                                _ => {}
                            }
                        }
                        idx.extend(v);
                        if let Some(c) = p1.and_then(|i| pal.get(&p?)?.get(i as usize).copied()) {
                            // Кольори до першого пофарбованого трикутника заповнюємо основним.
                            if !any { col.resize(idx.len() / 3 - 1, o.color.unwrap_or(DEFAULT_COLOR)); any = true; }
                            col.push(c);
                        } else if any { col.push(o.color.unwrap_or(DEFAULT_COLOR)); }
                    }
                    (idx, col, any, paint)
                }).collect();
                any_tri_col = parts.iter().any(|p| p.2);
                if any_tri_col { for p in &parts {
                    if p.2 { o.col.extend(&p.1) } else { o.col.resize(o.col.len() + p.0.len() / 3, o.color.unwrap_or(DEFAULT_COLOR)) }
                } }
                let mut from = 0;
                for p in &mut parts {
                    o.paint.extend(p.3.drain(..).map(|(t, s)| (t + from, s)));
                    from += p.0.len() as u32 / 3;
                }
                o.idx = join(parts.into_iter().map(|p| p.0).collect());
            }
            b"model" if !t.close => out.scale = unit(t.get("unit")),
            b"basematerials" | b"colorgroup" if !t.close => { pal_id = t.id("id").unwrap_or(0); pal.insert(pal_id, vec![]); }
            b"base" | b"color" if !t.close => {
                let c = t.get("displaycolor").or(t.get("color")).and_then(hex).unwrap_or(DEFAULT_COLOR);
                pal.entry(pal_id).or_default().push(c);
            }
            b"object" if !t.close => {
                id = t.id("id").unwrap_or(0);
                pid = t.id("pid");
                any_tri_col = false;
                o = Obj {
                    name: t.text("name").unwrap_or_default(),
                    other: matches!(t.get("type"), Some(b"support" | b"other")),
                    color: pid.and_then(|p| pal.get(&p)?.get(t.id("pindex").unwrap_or(0) as usize).copied()),
                    ..Default::default()
                };
            }
            b"object" => {
                if !any_tri_col { o.col.clear(); }
                out.objs.insert(id, std::mem::take(&mut o));
            }
            b"component" if !t.close => o.uses.extend(usage(&t)),
            b"item" if !t.close => out.items.extend(usage(&t)),
            _ => {}
        }
    }
    out
}

/// Назви, кольори філаментів і службові тіла з проєктів Bambu Studio / OrcaSlicer.
#[derive(Default)]
struct Slicer { name: HashMap<u32, String>, color: HashMap<u32, [u8; 3]>, part_name: HashMap<(u32, u32), String>, part_color: HashMap<(u32, u32), [u8; 3]>, helper: HashMap<(u32, u32), bool>,
    /// Кольори філаментів по порядку; у PrusaSlicer ще й філамент об'єкта та його частин (перший і останній трикутник).
    fil: Vec<[u8; 3]>, extruder: HashMap<u32, u32>, ranges: HashMap<u32, Vec<(u32, u32, u32)>> }
impl Slicer {
    fn filament(&self, n: u32) -> [u8; 3] {
        let i = n.max(1) as usize - 1;
        self.fil.get(i).copied().unwrap_or(crate::paint::SPARE[i % crate::paint::SPARE.len()])
    }
    /// Проєкт PrusaSlicer: кольори в текстовому файлі, частини об'єкта - відрізки спільного списку трикутників.
    fn prusa(&mut self, settings: &[u8], project: &[u8]) {
        let list = |key: &[u8]| -> Vec<Option<[u8; 3]>> {
            lines(project).find_map(|l| l.trim_ascii().strip_prefix(b"; ")?.strip_prefix(key)?.strip_prefix(b" = ")).map_or(vec![], |v| v.split(|c| *c == b';').map(|c| hex(c.trim_ascii())).collect())
        };
        let (own, fil) = (list(b"extruder_colour"), list(b"filament_colour"));
        self.fil = (0..own.len().max(fil.len())).map_while(|i| own.get(i).copied().flatten().or(fil.get(i).copied().flatten())).collect();
        let mut ob = 0;
        for t in tags(settings).filter(|t| !t.close) {
            match t.name {
                b"object" => ob = t.id("id").unwrap_or(0),
                b"volume" => if let (Some(a), Some(b)) = (t.id("firstid"), t.id("lastid")) { self.ranges.entry(ob).or_default().push((a, b, 0)); }
                b"metadata" if t.get("key") == Some(b"extruder") => {
                    let n = t.id("value").unwrap_or(0);
                    match t.get("type") {
                        Some(b"object") => { self.extruder.insert(ob, n); }
                        Some(b"volume") => if let Some(r) = self.ranges.get_mut(&ob).and_then(|r| r.last_mut()) { r.2 = n; }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for r in self.ranges.values_mut() { r.sort_unstable(); }
    }
}
fn slicer(settings: &[u8], project: &[u8]) -> Slicer {
    let mut s = Slicer::default();
    let mut fil: Vec<[u8; 3]> = vec![];
    if let Some(i) = memchr::memmem::find(project, b"\"filament_colour\"") {
        let r = &project[i..];
        if let (Some(a), Some(z)) = (memchr::memchr(b'[', r), memchr::memchr(b']', r)) {
            if a < z { fil = r[a..z].split(|c| *c == b'"').filter(|w| w.starts_with(b"#")).filter_map(hex).collect(); }
        }
    }
    let (mut ob, mut part) = (0, None);
    for t in tags(settings) {
        match t.name {
            b"object" if !t.close => { ob = t.id("id").unwrap_or(0); part = None; }
            b"part" if !t.close => {
                part = t.id("id");
                if let Some(p) = part { s.helper.insert((ob, p), !matches!(t.get("subtype"), None | Some(b"normal_part"))); }
            }
            b"part" => part = None,
            b"metadata" if !t.close => {
                let (Some(k), Some(v)) = (t.get("key"), t.get("value")) else { continue };
                let c = || int(v).and_then(|e| fil.get((e - 1).max(0) as usize).copied());
                match (k, part) {
                    (b"name", None) => { s.name.insert(ob, unescape(v)); }
                    (b"name", Some(p)) => { s.part_name.insert((ob, p), unescape(v)); }
                    (b"extruder", None) => { if let Some(c) = c() { s.color.insert(ob, c); } }
                    (b"extruder", Some(p)) => { if let Some(c) = c() { s.part_color.insert((ob, p), c); } }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    s.fil = fil;
    s
}

fn threemf(b: &[u8]) -> Res<Vec<Part>> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "Архів 3MF пошкоджений")?;
    let names: Vec<String> = z.file_names().map(String::from).collect();
    let mut get = |n: &str| -> Option<Vec<u8>> {
        let real = names.iter().find(|r| r.trim_start_matches('/').eq_ignore_ascii_case(n))?;
        let mut v = vec![];
        z.by_name(real).ok()?.read_to_end(&mut v).ok()?;
        Some(v)
    };
    let root = get("_rels/.rels").and_then(|r| {
        let x = tags(&r).find(|t| t.name == b"Relationship" && t.get("Type").is_some_and(|y| y.ends_with(b"/3dmodel")))
            .and_then(|t| t.text("Target"));
        x
    }).map(|p| p.trim_start_matches('/').to_string()).unwrap_or_else(|| "3D/3dmodel.model".into());
    let files: Vec<(String, Vec<u8>)> = names.iter().map(|n| n.trim_start_matches('/').to_string())
        .filter(|n| n.to_lowercase().ends_with(".model")).filter_map(|n| { let d = get(&n)?; Some((n, d)) }).collect();
    let mut sl = slicer(&get("Metadata/model_settings.config").unwrap_or_default(), &get("Metadata/project_settings.config").unwrap_or_default());
    if sl.fil.is_empty() {
        if let Some(p) = get("Metadata/Slic3r_PE.config") { sl.prusa(&get("Metadata/Slic3r_PE_model.config").unwrap_or_default(), &p); }
    }
    let models: HashMap<String, ModelXml> = files.par_iter().map(|(n, d)| (n.to_lowercase(), model_xml(d, n))).collect();
    let main = models.get(&root.to_lowercase()).ok_or("У 3MF немає моделі")?;

    #[derive(Clone, Default)]
    struct Ctx { name: String, color: Option<[u8; 3]>, hidden: bool, top: u32 }
    fn walk(ms: &HashMap<String, ModelXml>, sl: &Slicer, u: &Use, m: Affine3A, cx: Ctx, depth: u32, total: &mut usize, out: &mut Vec<Part>) -> Res<()> {
        let Some(o) = ms.get(&u.path.to_lowercase()).and_then(|x| x.objs.get(&u.id)) else { return Ok(()) };
        if depth > 16 || out.len() > 20_000 { return err("Надто складна структура 3MF"); }
        let m = m * u.m;
        let mut cx = cx;
        if depth == 0 { cx.top = u.id; }
        if depth == 0 && sl.name.contains_key(&u.id) { cx.name = sl.name[&u.id].clone() }
        else if !o.name.is_empty() { cx.name = o.name.clone() }
        let key = (cx.top, u.id);
        if let Some(n) = sl.part_name.get(&key).filter(|n| !n.is_empty()) { cx.name = n.clone() }
        cx.color = sl.part_color.get(&key).copied().or(o.color).or(cx.color)
            .or(if depth == 0 { sl.color.get(&u.id).copied() } else { None });
        cx.hidden |= o.other || sl.helper.get(&key).copied().unwrap_or(false);
        if !o.idx.is_empty() {
            *total += o.idx.len() / 3;
            if *total > MAX_TRIS { return err("Модель надто велика"); }
            let pos = o.pos.par_iter().map(|p| m.transform_point3((*p).into()).to_array()).collect();
            let mut p = Part { name: cx.name.clone(), color: cx.color, hidden: cx.hidden, pos, idx: o.idx.clone(), ..Default::default() };
            // PrusaSlicer: філамент частини, а якщо не вказано - об'єкта.
            let ranges = sl.ranges.get(&u.id).map_or(&[][..], |r| r);
            let own = sl.extruder.get(&u.id).copied().unwrap_or(0);
            let part = |t: usize| {
                let r = ranges.get(ranges.partition_point(|r| r.0 as usize <= t).wrapping_sub(1)).filter(|r| t <= r.1 as usize);
                sl.filament(r.map(|r| r.2).filter(|n| *n > 0).unwrap_or(own))
            };
            if !o.paint.is_empty() {
                let plain = cx.color.unwrap_or_else(|| sl.filament(1));
                p.color = p.color.or(Some(plain));
                p = crate::paint::apply(p, &o.paint, |t| o.col.get(t).copied().unwrap_or_else(|| if ranges.is_empty() { plain } else { part(t) }), |n| sl.filament(n as u32));
            } else if !o.col.is_empty() { p = colorize(p, o.col.clone()); }
            // Нефарбовану модель з одного філамента лишаємо звичайного кольору.
            else if ranges.iter().any(|r| r.2.max(1) != ranges[0].2.max(1)) { p = colorize(p, (0..o.idx.len() / 3).map(part).collect()); }
            out.push(p);
        }
        for c in &o.uses { walk(ms, sl, c, m, cx.clone(), depth + 1, total, out)?; }
        Ok(())
    }
    let (mut out, mut total) = (vec![], 0);
    let s = Affine3A::from_scale(Vec3::splat(main.scale));
    for it in &main.items { walk(&models, &sl, it, s, Ctx::default(), 0, &mut total, &mut out)?; }
    if main.items.is_empty() {
        let mut ids: Vec<_> = main.objs.keys().copied().collect();
        ids.sort();
        for id in ids {
            walk(&models, &sl, &Use { path: root.clone(), id, m: Affine3A::IDENTITY }, s, Ctx::default(), 0, &mut total, &mut out)?;
        }
    }
    Ok(out)
}

// ---------- AMF ----------

fn amf(b: &[u8]) -> Res<Vec<Part>> {
    let mut un = vec![];
    let b = if b.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "Архів AMF пошкоджений")?;
        z.by_index(0).map_err(|e| e.to_string())?.read_to_end(&mut un).map_err(|e| e.to_string())?;
        &un[..]
    } else { b };
    let mut out: Vec<Part> = vec![];
    let mut cur = Part::default();
    let (mut sc, mut v, mut tri) = (1f32, [f32::NAN; 3], [u32::MAX; 3]);
    let (mut in_obj, mut in_mesh) = (false, false);
    for t in tags(b) {
        let val = || &b[t.end..t.end + memchr::memchr(b'<', &b[t.end..]).unwrap_or(0)];
        if t.close {
            match t.name {
                b"coordinates" => cur.pos.push(v.map(|c| c * sc)),
                b"triangle" => cur.idx.extend(tri),
                b"mesh" => in_mesh = false,
                b"object" => { out.push(std::mem::take(&mut cur)); in_obj = false; }
                _ => {}
            }
            continue;
        }
        if t.empty { continue; }
        match t.name {
            b"amf" => sc = unit(t.get("unit")),
            b"object" => in_obj = true,
            b"mesh" => in_mesh = true,
            b"metadata" if in_obj && !in_mesh && t.get("type") == Some(b"name") => cur.name = unescape(val()),
            b"coordinates" => v = [f32::NAN; 3],
            b"triangle" => tri = [u32::MAX; 3],
            n @ (b"x" | b"y" | b"z") if in_mesh => v[(n[0] - b'x') as usize] = num(val().trim_ascii()).unwrap_or(f32::NAN),
            n @ (b"v1" | b"v2" | b"v3") if in_mesh => tri[(n[1] - b'1') as usize] = int(val()).map_or(u32::MAX, |i| i as u32),
            _ => {}
        }
    }
    Ok(out)
}

// ---------- glTF ----------

fn gltf_file(b: &[u8], path: &Path) -> Res<Vec<Part>> {
    use base64::Engine;
    let g = gltf::Gltf::from_slice_without_validation(b).map_err(|e| format!("Помилка glTF: {e}"))?;
    if let Some(x) = g.document.extensions_required().find(|x| x.contains("draco") || x.contains("meshopt")) {
        return err(format!("Стиснений glTF ({x}) не підтримується"));
    }
    let mut bufs: Vec<Vec<u8>> = vec![];
    for q in g.buffers() {
        let mut d = match q.source() {
            gltf::buffer::Source::Bin => g.blob.clone().unwrap_or_default(),
            gltf::buffer::Source::Uri(u) if u.starts_with("data:") => base64::engine::general_purpose::STANDARD
                .decode(u.split_once(',').map_or("", |x| x.1)).map_err(|_| "Пошкоджені дані glTF")?,
            gltf::buffer::Source::Uri(u) => {
                let f: PathBuf = path.with_file_name(percent(u));
                std::fs::read(&f).map_err(|_| format!("Не знайдено файл «{u}», який належить до цієї моделі"))?
            }
        };
        if d.len() + 4 < q.length() { return err("Файл glTF обірваний"); }
        if d.len() < q.length() { d.resize(q.length(), 0); }
        bufs.push(d);
    }
    // glTF: метри, вісь Y вгору. Переводимо в міліметри і Z вгору.
    let base = Mat4::from_scale(Vec3::splat(1000.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    fn node(n: gltf::Node, m: Mat4, bufs: &[Vec<u8>], path: &Path, cache: &mut HashMap<usize, Option<Arc<Texture>>>, depth: u32, out: &mut Vec<Part>) {
        if depth > 64 { return; }
        let m = m * Mat4::from_cols_array_2d(&n.transform().matrix());
        if let Some(mesh) = n.mesh() {
            for pr in mesh.primitives() {
                use gltf::mesh::Mode;
                let r = pr.reader(|b| bufs.get(b.index()).map(|d| &d[..]));
                let Some(it) = r.read_positions() else { continue };
                let pos: Vec<[f32; 3]> = it.map(|p| m.transform_point3(p.into()).to_array()).collect();
                let raw: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
                let idx = match pr.mode() {
                    Mode::Triangles => raw,
                    Mode::TriangleStrip => (2..raw.len()).flat_map(|i| if i % 2 == 0 { [raw[i - 2], raw[i - 1], raw[i]] } else { [raw[i - 1], raw[i - 2], raw[i]] }).collect(),
                    Mode::TriangleFan => (2..raw.len()).flat_map(|i| [raw[0], raw[i - 1], raw[i]]).collect(),
                    _ => continue,
                };
                let c = pr.material().pbr_metallic_roughness().base_color_factor();
                let srgb = |c: f32| (c.clamp(0.0, 1.0).powf(1.0 / 2.2) * 255.0) as u8;
                let vcol = r.read_colors(0).map(|v| v.into_rgba_f32().map(|k| [srgb(k[0] * c[0]), srgb(k[1] * c[1]), srgb(k[2] * c[2]), 255]).collect()).unwrap_or_default();
                let color = pr.material().index().map(|_| [srgb(c[0]), srgb(c[1]), srgb(c[2])]);
                let name = n.name().or(mesh.name()).unwrap_or("").to_string();
                // Текстура базового кольору, вбудована або з файлу поруч.
                let info = pr.material().pbr_metallic_roughness().base_color_texture();
                let tex = info.as_ref().and_then(|t| {
                    let img = t.texture().source();
                    cache.entry(img.index()).or_insert_with(|| match img.source() {
                        gltf::image::Source::View { view, .. } => Texture::decode(bufs.get(view.buffer().index())?.get(view.offset()..view.offset() + view.length())?),
                        gltf::image::Source::Uri { uri, .. } => match uri.strip_prefix("data:").and_then(|u| u.split_once(',')) {
                            Some((_, d)) => { use base64::Engine; Texture::decode(&base64::engine::general_purpose::STANDARD.decode(d).ok()?) }
                            None => Texture::decode(&beside(path, &percent(uri))?),
                        },
                    }).clone()
                });
                let uv = info.filter(|_| tex.is_some()).and_then(|t| r.read_tex_coords(t.tex_coord())).map(|i| i.into_f32().collect()).unwrap_or_default();
                out.push(Part { name, color, hidden: false, pos, idx, vcol, uv, tex, base: None });
            }
        }
        for c in n.children() { node(c, m, bufs, path, cache, depth + 1, out); }
    }
    let (mut out, mut cache) = (vec![], HashMap::new());
    if let Some(s) = g.default_scene().or_else(|| g.scenes().next()) {
        for n in s.nodes() { node(n, base, &bufs, path, &mut cache, 0, &mut out); }
    }
    Ok(out)
}
fn percent(s: &str) -> String {
    let b = s.as_bytes();
    let (mut o, mut i) = (vec![], 0);
    while i < b.len() {
        let h = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        o.push(h.unwrap_or(b[i]));
        i += if h.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&o).into_owned()
}

#[cfg(test)]
mod tests {
    use super::{is_dark, shown};
    #[test]
    fn black_stays_black() {
        assert_eq!(shown([0, 0, 0]), [22, 22, 22]);
        assert_eq!(shown([22, 22, 22]), [22, 22, 22]);
        assert_eq!(shown([50, 4, 4]), [50, 4, 4]);
        for g in 0..=255u8 { let c = shown([g; 3]); assert!(c[0] == c[1] && c[1] == c[2] && c[0] >= g); }
        assert!(is_dark([30, 30, 30]) && !is_dark([184, 184, 182]));
    }
}
