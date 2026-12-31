//! Читання файлів. Кожен формат зводиться до списку `Part`: координати + (необов'язково) індекси й кольори.
use crate::formats::Reader;
use glam::{Affine3A, Mat4, Vec2, Vec3};
use rayon::prelude::*;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

pub const DEFAULT_COLOR: [u8; 3] = [184, 184, 182];
pub(crate) const MAX_TRIS: usize = if cfg!(target_pointer_width = "32") { 20_000_000 } else { 150_000_000 };

/// Колір для показу. Чорне лишається чорним, лише найтемніше трохи підняте, щоб було куди лягти тіні.
/// Форму темних деталей показують полиск і світлі ребра. На файл це не впливає.
pub fn shown(c: [u8; 3]) -> [u8; 3] {
    const FLOOR: u8 = 22;
    let hi = c[0].max(c[1]).max(c[2]);
    c.map(|x| x + FLOOR.saturating_sub(hi))
}
/// Чи такий темний колір, що звичайних чорних ребер на ньому не видно.
pub fn is_dark(c: [u8; 3]) -> bool { c[0].max(c[1]).max(c[2]) < 80 }

/// Призначення тіла у проєкті слайсера. Усе, крім звичайного, не друкується саме по собі.
#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role { #[default] Normal, Negative, Modifier, Enforcer, Blocker }
impl Role {
    /// Службові види в порядку показу, з назвами.
    pub const HELPERS: [(Role, &'static str); 4] = [(Role::Negative, "Від'ємний об'єм"), (Role::Modifier, "Модифікатор"), (Role::Enforcer, "Примусова підтримка"), (Role::Blocker, "Без підтримки")];
    /// Колір службової частини: віднімання червоне, модифікатор зелений, підтримка жовта, її заборона синя.
    pub fn color(self) -> [u8; 3] { match self { Role::Normal => DEFAULT_COLOR, Role::Negative => [224, 76, 66], Role::Modifier => [72, 184, 98], Role::Enforcer => [240, 200, 50], Role::Blocker => [78, 140, 236] } }
}

/// Дані друку з проєкту слайсера: кольори й типи філаментів по порядку, столи з номерами й назвами.
#[derive(Default, Clone, PartialEq, Debug)]
pub struct Print { pub fils: Vec<([u8; 3], String)>, pub plates: Vec<(u16, String)> }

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
    pub role: Role,
    /// Номер столу, 0 - невідомо.
    pub plate: u16,
    /// Номер філамента від одиниці, 0 - невідомо.
    pub slot: u8,
    /// Четверте число кольору вершини - номер філамента (розфарбовані тіла).
    pub mapped: bool,
}
/// Розпакована картинка, RGBA.
pub struct Texture { pub w: u32, pub h: u32, pub px: Vec<u8> }
impl Texture {
    pub fn decode(b: &[u8]) -> Option<Arc<Texture>> {
        let mut rd = image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?;
        // TGA не має ознаки на початку файлу, тож сам не впізнається.
        if rd.format().is_none() { rd.set_format(image::ImageFormat::Tga); }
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
pub struct Loaded { pub parts: Vec<Part>, pub skipped: usize, pub print: Print }

pub fn load(path: &Path) -> Res<Loaded> {
    let fail = |e| format!("Не вдалося прочитати файл: {e}");
    // 32-бітний телефон: брак пам'яті закрив би програму без пояснень.
    if cfg!(target_pointer_width = "32") && std::fs::metadata(path).map_err(fail)?.len() > 256 << 20 { return err("Модель завелика для цього пристрою"); }
    let data = std::fs::read(path).map_err(fail)?;
    load_bytes(&data, path, true)
}

/// Відповіді бібліотек-читачів написані для програмістів: найчастіші замінюємо людськими.
fn human(e: String) -> String {
    let Some(m) = e.strip_prefix("Не вдалося розібрати файл:") else { return e };
    if std::env::var_os("SHYBKA_DEBUG").is_some() { eprintln!("{m}"); }
    let has = |w: &[&str]| w.iter().any(|w| m.contains(w));
    if has(&["old format version"]) { "Це FBX старого зразка (до 2011 року). Збережіть модель у новішому FBX або в OBJ" }
    else if has(&["file schema: IFC4"]) { "Це IFC4, а читається поки лише IFC2x3. Збережіть файл як IFC2x3" }
    else if has(&["contains no 3d data", "No meshes remaining", "No meshes loaded"]) { "У файлі лише лінії або плоске креслення, поверхонь немає" }
    else if has(&["from an MDL sequence file"]) { "У цьому MDL лише анімація, сама модель лежить в іншому файлі" }
    else if m.trim().is_empty() || has(&["not the expected format", "not a CFB file", "ZIP end record", "agic", "invalid 3DM header", "Chunk is too large", "Header mismatch", "FORM chunk", "TOK_KEY", "offset is out of range", "Bad chunk", "stream limit", "read limit", "unexpected end of input", "gzip", "malformed XML", "XML parse error", "behind the file", "too small", "FOOTER", "Invalid ", "ndex out of range", "Not enough data", "outside of the file"]) { "Файл пошкоджений, завантажений не повністю або насправді має інший формат" }
    else { return e }.into()
}

/// `on_disk` = false, коли є лише вміст без сусідніх файлів (так читає Провідник).
pub fn load_bytes(data: &[u8], path: &Path, on_disk: bool) -> Res<Loaded> {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let e = ext(path);
    let (mut skipped, mut print) = (0, Print::default());
    let via_assimp = || crate::assimp::load(data, on_disk.then_some(path), &e);
    // Без місця на диску сусідніх файлів немає: прев'ю в Провіднику не має нічого шукати.
    let near = if on_disk { path } else { Path::new("") };
    let mut parts = match crate::formats::reader(&e) {
        Some(Reader::Own) => match e.as_str() {
            "stl" => stl(&plain(data, b"solid"), &stem)?,
            "obj" => obj(&joined(&plain(data, b"")), near, &stem)?,
            "ply" => ply(data, &stem)?,
            "off" => off(&plain(data, b""), &stem)?,
            "3mf" => { let (v, p) = threemf(data)?; print = p; v }
            "amf" => amf(&plain(data, b"<"))?,
            // Стиснений glTF (Draco) розпаковує Assimp.
            // Пошкоджений файл туди не даємо: Assimp вірить заявленим розмірам і забирає всю пам'ять.
            _ if !glb_whole(data) => return err("Файл завантажено не повністю або він пошкоджений"),
            // Бібліотека glTF не перевіряє посилань усередині пошкодженого файлу й панікує.
            _ => std::panic::catch_unwind(|| gltf_file(data, near)).unwrap_or_else(|_| err("Пошкоджені дані glTF")).or_else(|e| via_assimp().map_err(|_| e))?,
        },
        Some(Reader::Cad) => { let l = crate::cad::load(data, &e, &stem).map_err(human)?; skipped = l.skipped; l.parts }
        Some(Reader::Assimp) if e == "wrl" => crate::vrml::load(&plain(&unzipped(data)?, b"#VRML"))?,
        // Blender від 3.0 стискає файли через zstd.
        Some(Reader::Assimp) if e == "blend" => {
            let d: Cow<[u8]> = if data.starts_with(ZSTD) { unpacked(data)?.into() } else { unzipped(data)? };
            // Розпаковане читаємо з пам'яті: на диску лежить стиснене.
            // Старий заголовок: «BLENDER-v300». З 5.0 інший: «BLENDER17-01v0502».
            let digits = |r: std::ops::Range<usize>| d.get(r).and_then(|v| std::str::from_utf8(v).ok()?.parse::<u32>().ok()).unwrap_or(0);
            let new = d.starts_with(b"BLENDER") && (digits(7..9) > 0 || digits(9..12) >= 305);
            let l = if digits(7..9) > 0 && new { err("") } else { crate::assimp::load(&d, (on_disk && matches!(d, Cow::Borrowed(_))).then_some(path), &e).map_err(human) };
            l.map_err(|e| if new { "Файли нових версій Blender (від 3.5) поки не читаються. Збережіть модель у GLB або OBJ".into() } else { e })?
        }
        Some(Reader::Assimp) => via_assimp().map_err(human)?,
        None => return err(format!("Формат «.{e}» не підтримується")),
    };
    parts.par_iter_mut().for_each(Part::sanitize);
    parts.retain(|p| p.tris() > 0);
    if parts.is_empty() {
        return err("У файлі немає поверхонь, які можна показати");
    }
    // Самі лише службові частини: тоді вони і є моделлю.
    if parts.iter().all(|p| p.role != Role::Normal) { for p in &mut parts { (p.role, p.hidden) = (Role::Normal, false); } }
    for (i, p) in parts.iter_mut().enumerate() {
        if p.name.trim().is_empty() { p.name = if i == 0 { stem.clone() } else { format!("Тіло {}", i + 1) }; }
    }
    Ok(Loaded { parts, skipped, print })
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

/// Текст, як його чекають читачі: UTF-8 без позначки на початку, рядки закінчуються `\n`.
/// `head` - з чого текст має починатися; інакше дані двійкові, і їх не чіпаємо.
fn plain<'a>(b: &'a [u8], head: &[u8]) -> Cow<'a, [u8]> {
    let wide = |word: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| word([c[0], c[1]])).collect::<Vec<_>>()).into_bytes();
    let t: Cow<[u8]> = if b.starts_with(b"\xff\xfe") { wide(u16::from_le_bytes).into() } else if b.starts_with(b"\xfe\xff") { wide(u16::from_be_bytes).into() } else { b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b).into() };
    if !t.trim_ascii_start().starts_with(head) { return b.into(); }
    // Старі програми для Mac закінчували рядок самим `\r`.
    if memchr::memchr(b'\n', &t).is_some() || memchr::memchr(b'\r', &t).is_none() || memchr::memchr(0, &t).is_some() { return t; }
    t.iter().map(|c| if *c == b'\r' { b'\n' } else { *c }).collect::<Vec<u8>>().into()
}
/// Рядки, перенесені знаком `\` у кінці, знову разом.
fn joined(b: &[u8]) -> Cow<'_, [u8]> {
    let tail = |i: usize| match b.get(i + 1..) { Some([b'\n', ..]) => 2, Some([b'\r', b'\n', ..]) => 3, _ => 0 };
    if !memchr::memchr_iter(b'\\', b).any(|i| tail(i) > 0) { return b.into(); }
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let n = if b[i] == b'\\' { tail(i) } else { 0 };
        out.push(if n > 0 { b' ' } else { b[i] });
        i += n.max(1);
    }
    out.into()
}
/// VRML часто зберігають стисненим, не міняючи розширення.
fn unzipped(b: &[u8]) -> Res<Cow<'_, [u8]>> {
    if !b.starts_with(b"\x1f\x8b") { return Ok(b.into()); }
    let mut v = vec![];
    flate2::read::GzDecoder::new(b).take(1 << 30).read_to_end(&mut v).map_err(|_| "Файл пошкоджений")?;
    Ok(v.into())
}

/// Межа розпакованого вмісту архіву.
const ROOM: u64 = if cfg!(target_pointer_width = "32") { 512 << 20 } else { 4 << 30 };
const ZSTD: &[u8] = b"\x28\xb5\x2f\xfd";
/// Zstd: кілька стиснених кадрів підряд, між ними й наприкінці можуть бути службові.
fn unpacked(mut b: &[u8]) -> Res<Vec<u8>> {
    const LIMIT: usize = if cfg!(target_pointer_width = "32") { 512 << 20 } else { 2 << 30 };
    let broken = || "Файл пошкоджений".to_string();
    let mut out: Vec<u8> = vec![];
    while b.len() >= 8 {
        if b[0] & 0xf0 == 0x50 && b[1..4] == [0x2a, 0x4d, 0x18] {
            let n = u32::from_le_bytes(b[4..8].try_into().unwrap()) as usize;
            b = b.get(8 + n..).unwrap_or(&[]);
            continue;
        }
        if !b.starts_with(ZSTD) { break; }
        let room = (LIMIT - out.len()) as u64;
        ruzstd::decoding::StreamingDecoder::new(&mut b).map_err(|_| broken())?.take(room).read_to_end(&mut out).map_err(|_| broken())?;
        if out.len() >= LIMIT { return err("Модель завелика для цього пристрою"); }
    }
    if out.is_empty() { return Err(broken()); }
    Ok(out)
}

/// Ділить багатокутник на трикутники; `out` отримує номери кутів. Увігнуті ділить так, щоб нічого не вийшло за край.
pub(crate) fn polygon(n: usize, at: impl Fn(usize) -> Vec3, mut out: impl FnMut([usize; 3])) {
    let fan = |out: &mut dyn FnMut([usize; 3])| for k in 2..n { out([0, k - 1, k]); };
    if !(4..=1024).contains(&n) { return fan(&mut out); }
    let p: Vec<Vec3> = (0..n).map(at).collect();
    let normal = (0..n).fold(Vec3::ZERO, |s, i| s + (p[i] - p[0]).cross(p[(i + 1) % n] - p[0])).normalize_or_zero();
    let side = |a: usize, b: usize, c: usize| (p[b] - p[a]).cross(p[c] - p[a]).dot(normal);
    // Дрібний недолік прямої лінії чи округлення - ще не увігнутість.
    let bent = |a: usize, b: usize, c: usize| side(a, b, c) < -1e-4 * (p[b] - p[a]).length() * (p[c] - p[b]).length();
    if normal == Vec3::ZERO || !normal.is_finite() || !(0..n).any(|i| bent(i, (i + 1) % n, (i + 2) % n)) { return fan(&mut out); }
    // Відрізаємо по одному «вуху»: опуклому куту, всередині якого немає інших вершин.
    let mut left: Vec<usize> = (0..n).collect();
    while left.len() > 3 {
        let m = left.len();
        let at = |i: usize| (left[(i + m - 1) % m], left[i], left[(i + 1) % m]);
        let ear = (0..m).find(|&i| {
            let (a, b, c) = at(i);
            side(a, b, c) > 0.0 && left.iter().all(|&q| p[q] == p[a] || p[q] == p[b] || p[q] == p[c] || side(a, b, q) < 0.0 || side(b, c, q) < 0.0 || side(c, a, q) < 0.0)
        });
        // Лишилися вироджені кути на прямій: прибираємо їх без шкоди для форми.
        let i = ear.or_else(|| (0..m).find(|&i| { let (a, b, c) = at(i); side(a, b, c) >= 0.0 })).unwrap_or(0);
        let (a, b, c) = at(i);
        out([a, b, c]);
        left.remove(i);
    }
    out([left[0], left[1], left[2]]);
}
/// Трикутники багатокутника, заданого номерами вершин.
fn fill(poly: &[u32], pos: &[[f32; 3]], idx: &mut Vec<u32>) {
    polygon(poly.len(), |k| pos.get(poly[k] as usize).copied().unwrap_or([f32::NAN; 3]).into(), |t| idx.extend(t.map(|k| poly[k])));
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

fn mtl(model: &Path, path: &Path, mats: &mut Vec<Mat>, names: &mut HashMap<String, usize>) {
    let Some(b) = path.to_str().and_then(|n| sibling(model, n)) else { return };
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
                mats[i].tex = seen.entry(name.clone()).or_insert_with(|| beside(model, &name).and_then(|b| Texture::decode(&b))).clone();
            }
            _ => {}
        }
    }
}
/// Файл текстури поруч із моделлю: за вказаним шляхом або просто за назвою.
pub(crate) fn beside(model: &Path, name: &str) -> Option<Vec<u8>> {
    let name = name.replace('\\', "/");
    sibling(model, &name).or_else(|| sibling(model, name.rsplit('/').next().unwrap_or("")))
}
/// Читає файл, на який посилається модель; шлях - відносно її теки.
fn sibling(model: &Path, name: &str) -> Option<Vec<u8>> {
    let p = model.parent()?.join(name);
    if !allowed(model, &p) { return None; }
    std::fs::read(p).ok()
}
/// Чи можна відкрити файл, указаний усередині моделі. Адресу іншого комп'ютера - ні: сама спроба з'єднатися
/// передала б йому ім'я та відбиток пароля Windows. Пристрої на зразок /dev/zero не мають кінця.
pub(crate) fn allowed(model: &Path, p: &Path) -> bool {
    host(p).is_none_or(|h| host(model) == Some(h)) && std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() < ROOM)
}
/// Комп'ютер у мережевому шляху: `\\nas\models`, `//nas/models`, `\\?\UNC\nas\models`. `None` - шлях місцевий.
fn host(p: &Path) -> Option<String> {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    let r = s.strip_prefix(r"\\").or_else(|| s.strip_prefix(r"\??\").map(|_| &s[2..]))?;
    let r = match r.strip_prefix(r"?\") {
        Some(v) => match v.strip_prefix(r"unc\") { Some(h) => h, None if v.as_bytes().get(1) == Some(&b':') => return None, None => v },
        None => r,
    };
    Some(r.split('\\').next().unwrap_or("").to_string())
}

fn obj(b: &[u8], path: &Path, stem: &str) -> Res<Vec<Part>> {
    struct Grp { name: String, idx: Vec<u32>, uv: Vec<u32>, mat: Vec<u32> }
    let new = |name: String| Grp { name, idx: vec![], uv: vec![], mat: vec![] };
    // Шматки файлу читаються паралельно. Від'ємні номери рахуються від поточного місця,
    // тож їх виправляємо, коли відомо, скільки вершин було в попередніх шматках.
    enum Ev { Group(String), Use(String), Lib(String) }
    #[derive(Default)]
    struct Chunk { pos: Vec<[f32; 3]>, uvs: Vec<[f32; 2]>, vcol: Vec<[u8; 4]>, idx: Vec<u32>, uv: Vec<u32>, rel: Vec<u32>, rel_uv: Vec<u32>, ev: Vec<(usize, Ev)>,
        /// Грані з чотирьох і більше кутів: початок у `idx` і кількість кутів.
        poly: Vec<(u32, u32)> }
    let mut chunks: Vec<Chunk> = split(b, b'\n').into_par_iter().map(|b| {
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
                    if poly.len() > 3 { c.poly.push((c.idx.len() as u32, poly.len() as u32)); }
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
    for c in &mut chunks {
        for i in &c.rel { let v = &mut c.idx[*i as usize]; *v = u32::try_from(pos.len() as i64 + *v as i32 as i64).unwrap_or(u32::MAX); }
        for i in &c.rel_uv { let v = &mut c.uv[*i as usize]; *v = u32::try_from(uvs.len() as i64 + *v as i32 as i64).unwrap_or(u32::MAX); }
        if !c.vcol.is_empty() { vcol.resize(pos.len(), [DEFAULT_COLOR[0], DEFAULT_COLOR[1], DEFAULT_COLOR[2], 255]); vcol.append(&mut c.vcol); }
        pos.append(&mut c.pos);
        uvs.append(&mut c.uvs);
    }
    // Усі вершини відомі: увігнуті грані ділимо наново, на тих самих місцях.
    chunks.par_iter_mut().for_each(|c| {
        if !c.uv.is_empty() { c.uv.resize(c.idx.len(), u32::MAX); }
        let (mut v, mut u, mut t): (Vec<u32>, Vec<u32>, Vec<usize>) = (vec![], vec![], vec![]);
        for (s, n) in std::mem::take(&mut c.poly) {
            let (s, n) = (s as usize, n as usize);
            let corner = |k: usize| s + if k < 2 { k } else { 3 * (k - 2) + 2 };
            v.clear(); u.clear(); t.clear();
            v.extend((0..n).map(|k| c.idx[corner(k)]));
            polygon(n, |k| pos.get(v[k] as usize).copied().unwrap_or([f32::NAN; 3]).into(), |x| t.extend(x));
            for (i, k) in t.iter().enumerate() { c.idx[s + i] = v[*k]; }
            if !c.uv.is_empty() {
                u.extend((0..n).map(|k| c.uv[corner(k)]));
                for (i, k) in t.iter().enumerate() { c.uv[s + i] = u[*k]; }
            }
        }
    });
    let mut mats = vec![Mat { color: None, tex: None }];
    let mut names: HashMap<String, usize> = HashMap::new();
    let mut groups = vec![new(stem.into())];
    groups[0].idx.reserve(faces);
    let mut mat = 0u32;
    for mut c in chunks {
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
                Some(Ev::Lib(n)) => mtl(path, Path::new(&n), &mut mats, &mut names),
                None => {}
            }
        }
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
                        fill(&poly, &p.pos, &mut p.idx);
                    }
                } else {
                    let Some(v) = read(q.ty) else { break 'all };
                    vals[k] = v;
                }
            }
            if vert {
                p.pos.push(xyz.map(|i| i.map_or(0.0, |i| vals[i] as f32)));
                if colored {
                    let c = rgb.map(|i| { let i = i.unwrap(); match e.props[i].ty { 6.. => (vals[i] * 255.0) as u8, 2..=5 if vals[i] > 255.0 || e.props[i].ty == 3 => (vals[i] / 257.0) as u8, _ => vals[i] as u8 } });
                    p.vcol.push([c[0], c[1], c[2], 255]);
                }
            }
        }
    }
    if p.idx.is_empty() { return err("У цьому PLY лише хмара точок, без поверхні"); }
    Ok(vec![p])
}

// ---------- OFF ----------

/// Колір у рядку після `skip` чисел: цілі до 255 або дроби до одиниці.
fn tint(l: &[u8], skip: usize) -> Option<[u8; 3]> {
    let mut t = Tok::new(l);
    for _ in 0..skip { t.next()?; }
    let v = [t.next()?, t.next()?, t.next()?];
    let k = if v.iter().any(|x| x.contains(&b'.')) { 255.0 } else { 1.0 };
    Some([num(v[0])? * k, num(v[1])? * k, num(v[2])? * k].map(|c| c.clamp(0.0, 255.0) as u8))
}

fn off(b: &[u8], stem: &str) -> Res<Vec<Part>> {
    let clean: Vec<u8> = lines(b).flat_map(|l| {
        let e = memchr::memchr(b'#', l).unwrap_or(l.len());
        l[..e].iter().copied().chain([b'\n'])
    }).collect();
    let s = clean.trim_ascii_start();
    // Перед OFF можуть стояти літери: ST - текстура, C - колір, N - нормаль. Старі файли зовсім без заголовка.
    let word = &s[..s.iter().position(|c| *c <= b' ').unwrap_or(s.len())];
    let kind = word.strip_suffix(b"OFF").or(int(word).map(|_| &b""[..]).filter(|_| b[0].is_ascii_digit()));
    let s = if word.ends_with(b"OFF") { &s[word.len()..] } else { s };
    let (Some(kind @ (b"" | b"C" | b"N" | b"CN" | b"ST" | b"STC" | b"STN" | b"STCN")), false) = (kind, s.trim_ascii_start().starts_with(b"BINARY")) else { return err("Підтримується лише звичайний текстовий OFF") };
    let mut t = Tok::new(s);
    let mut n = || t.next().and_then(int).filter(|n| *n >= 0).map(|n| n as usize);
    let (Some(nv), Some(nf), Some(_)) = (n(), n(), n()) else { return err("Пошкоджений заголовок OFF") };
    let mut p = Part { name: stem.into(), ..Default::default() };
    let skip = if kind.contains(&b'N') { 3 } else { 0 };
    for _ in 0..nv {
        let (Some(x), Some(y), Some(z)) = (t.f(), t.f(), t.f()) else { return err("Файл OFF обірваний") };
        p.pos.push([x, y, z]);
        if !kind.is_empty() {
            // Решта рядка: нормаль, колір, текстура.
            let rest = &s[t.i..];
            let l = &rest[..memchr::memchr(b'\n', rest).unwrap_or(rest.len())];
            t.i += l.len();
            if kind.contains(&b'C') { p.vcol.extend(tint(l, skip).map(|c| [c[0], c[1], c[2], 255])); }
        }
    }
    // Грані читаємо по рядках: після індексів може стояти колір.
    let rest = &s[t.i.min(s.len())..];
    for l in lines(rest).filter(|l| !l.trim_ascii().is_empty()).take(nf) {
        let mut t = Tok::new(l);
        let k = t.next().and_then(int).unwrap_or(0).max(0) as usize;
        let poly: Vec<u32> = (0..k).map_while(|_| t.next().and_then(int).map(|i| i as u32)).collect();
        fill(&poly, &p.pos, &mut p.idx);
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
    // Символи за номером: &#1064; або &#x428;
    let mut o = String::with_capacity(s.len());
    let mut r = &s[..];
    while let Some(i) = r.find("&#") {
        let (a, e) = (&r[i + 2..], r[i + 2..].bytes().take(9).position(|c| c == b';'));
        let c = e.and_then(|e| match a[..e].strip_prefix(['x', 'X']) { Some(h) => u32::from_str_radix(h, 16).ok(), None => a[..e].parse().ok() }).and_then(char::from_u32);
        o.push_str(&r[..i]);
        match (c, e) { (Some(c), Some(e)) => { o.push(c); r = &a[e + 1..]; } _ => { o.push_str("&#"); r = a; } }
    }
    o.push_str(r);
    o.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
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
        let mut e = self.i + memchr::memchr(b'>', &b[self.i..])?;
        // Знак > буває і всередині лапок: тоді тег ще не закінчився.
        while !matches!(b[e - 1], b'"' | b'\'' | b'/' | b'?') && b[self.i..e].iter().filter(|c| **c == b'"').count() % 2 == 1 {
            let Some(n) = memchr::memchr2(b'>', b'<', &b[e + 1..]).filter(|n| b[e + 1 + n] == b'>') else { break };
            e += n + 1;
        }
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

/// Частина об'єкта PrusaSlicer: відрізок спільного списку трикутників.
struct Vol { from: u32, to: u32, ext: u32, name: String, role: Role }
/// Назви, філаменти, столи й службові тіла з проєктів Bambu Studio / OrcaSlicer і PrusaSlicer.
/// Частини Bambu мають ключ (об'єкт, частина), столи - (об'єкт, номер його входження у сцену).
#[derive(Default)]
struct Slicer { name: HashMap<u32, String>, part_name: HashMap<(u32, u32), String>, role: HashMap<(u32, u32), Role>,
    ext: HashMap<u32, u32>, part_ext: HashMap<(u32, u32), u32>, vols: HashMap<u32, Vec<Vol>>, prusa: bool,
    place: HashMap<(u32, u32), u16>, print: Print,
    /// Межі області друку першого столу.
    bed: Option<(Vec2, Vec2)> }
impl Slicer {
    fn known(&self, n: u32) -> Option<[u8; 3]> { self.print.fils.get(n.max(1) as usize - 1).map(|f| f.0) }
    fn filament(&self, n: u32) -> [u8; 3] { self.known(n).unwrap_or(spare(n.max(1) as usize - 1)) }
    /// Колір філамента разом із номером: так його видно і в розфарбованій сітці.
    fn ink(&self, n: u32) -> [u8; 4] { let c = self.filament(n); [c[0], c[1], c[2], n.clamp(1, 255) as u8] }
    fn set_filaments(&mut self, col: Vec<Option<[u8; 3]>>, kind: Vec<String>) {
        if col.iter().all(Option::is_none) { return; }
        self.print.fils = col.into_iter().take(255).enumerate().map(|(i, c)| (c.unwrap_or(spare(i)), kind.get(i).cloned().unwrap_or_default())).collect();
    }
    /// Проєкт PrusaSlicer: кольори в текстовому файлі.
    fn prusa(&mut self, settings: &[u8], project: &[u8]) {
        self.prusa = true;
        let list = |key: &[u8]| -> Vec<&[u8]> {
            lines(project).find_map(|l| l.trim_ascii().strip_prefix(b"; ")?.strip_prefix(key)?.strip_prefix(b" = ")).map_or(vec![], |v| v.split(|c| *c == b';').map(|c| c.trim_ascii()).collect())
        };
        let (own, fil) = (list(b"extruder_colour"), list(b"filament_colour"));
        let col = |v: &[&[u8]], i: usize| v.get(i).and_then(|c| hex(c));
        self.set_filaments((0..own.len().max(fil.len())).map(|i| col(&own, i).or(col(&fil, i))).collect(), list(b"filament_type").into_iter().map(kind).collect());
        let mut ob = 0;
        for t in tags(settings).filter(|t| !t.close) {
            match t.name {
                b"object" => ob = t.id("id").unwrap_or(0),
                b"volume" => if let (Some(from), Some(to)) = (t.id("firstid"), t.id("lastid")) { self.vols.entry(ob).or_default().push(Vol { from, to, ext: 0, name: String::new(), role: Role::Normal }); }
                b"metadata" => {
                    let (Some(k), Some(v)) = (t.get("key"), t.get("value")) else { continue };
                    match (t.get("type"), k) {
                        (Some(b"object"), b"extruder") => { self.ext.insert(ob, t.id("value").unwrap_or(0)); }
                        (Some(b"object"), b"name") => { self.name.insert(ob, unescape(v)); }
                        (Some(b"volume"), _) => if let Some(r) = self.vols.get_mut(&ob).and_then(|r| r.last_mut()) { match k {
                            b"extruder" => r.ext = t.id("value").unwrap_or(0),
                            b"name" => r.name = unescape(v),
                            b"volume_type" => r.role = match v { b"NegativeVolume" => Role::Negative, b"ParameterModifier" => Role::Modifier, b"SupportEnforcer" => Role::Enforcer, b"SupportBlocker" => Role::Blocker, _ => Role::Normal },
                            // Так модифікатори записували старі версії.
                            b"modifier" if v == b"1" => r.role = Role::Modifier,
                            _ => {}
                        } },
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for r in self.vols.values_mut() { r.sort_by_key(|v| v.from); }
    }
}
fn spare(i: usize) -> [u8; 3] { crate::paint::SPARE[i % crate::paint::SPARE.len()] }
/// Тип пластику з файлу: короткий і без сміття.
fn kind(b: &[u8]) -> String { String::from_utf8_lossy(b).trim_matches(|c: char| c == '"' || c.is_whitespace()).chars().filter(|c| !c.is_control()).take(16).collect() }
/// Список рядків із JSON: `"key": ["a", "b"]`.
fn strings<'a>(json: &'a [u8], key: &str) -> Vec<&'a [u8]> {
    let find = || {
        let r = &json[memchr::memmem::find(json, format!("\"{key}\"").as_bytes())?..];
        let r = &r[memchr::memchr(b'[', r)?..];
        Some(&r[..memchr::memchr(b']', r)?])
    };
    find().map_or(vec![], |r| r.split(|c| *c == b'"').skip(1).step_by(2).collect())
}
fn slicer(settings: &[u8], project: &[u8]) -> Slicer {
    let mut s = Slicer::default();
    s.set_filaments(strings(project, "filament_colour").into_iter().map(hex).collect(), strings(project, "filament_type").into_iter().map(kind).collect());
    let area: Vec<Vec2> = strings(project, "printable_area").into_iter().filter_map(|p| {
        let i = memchr::memchr(b'x', p)?;
        Some(Vec2::new(num(&p[..i])?, num(&p[i + 1..])?)).filter(|v| v.is_finite())
    }).collect();
    s.bed = area.iter().copied().reduce(Vec2::min).zip(area.iter().copied().reduce(Vec2::max)).filter(|(a, b)| (*b - *a).min_element() > 0.0);
    // Стіл, який зараз читаємо: номер, назва, а в ньому об'єкт та його входження.
    let (mut ob, mut part, mut plate, mut inst) = (0, None, None::<(u16, String)>, (None, 0));
    for t in tags(settings) {
        match t.name {
            b"plate" if !t.close => { plate = Some((0, String::new())); }
            b"plate" => if let Some(p) = plate.take().filter(|p| p.0 > 0 && s.print.plates.len() < 1000) { s.print.plates.push(p); },
            b"model_instance" if !t.close => inst = (None, 0),
            b"model_instance" => if let (Some(p), Some(o)) = (&plate, inst.0) { s.place.insert((o, inst.1), p.0); },
            b"object" if !t.close => { ob = t.id("id").unwrap_or(0); part = None; }
            b"part" if !t.close => {
                part = t.id("id");
                if let Some(p) = part { s.role.insert((ob, p), match t.get("subtype") {
                    None | Some(b"normal_part") => Role::Normal, Some(b"negative_part") => Role::Negative,
                    Some(b"support_enforcer") => Role::Enforcer, Some(b"support_blocker") => Role::Blocker, _ => Role::Modifier,
                }); }
            }
            b"part" => part = None,
            b"metadata" if !t.close => {
                let (Some(k), Some(v)) = (t.get("key"), t.get("value")) else { continue };
                if let Some(p) = &mut plate {
                    match k {
                        b"plater_id" => p.0 = t.id("value").and_then(|n| u16::try_from(n).ok()).unwrap_or(0),
                        b"plater_name" => p.1 = unescape(v),
                        b"object_id" => inst.0 = t.id("value"),
                        b"instance_id" => inst.1 = t.id("value").unwrap_or(0),
                        _ => {}
                    }
                    continue;
                }
                match (k, part) {
                    (b"name", None) => { s.name.insert(ob, unescape(v)); }
                    (b"name", Some(p)) => { s.part_name.insert((ob, p), unescape(v)); }
                    (b"extruder", None) => { s.ext.insert(ob, t.id("value").unwrap_or(0)); }
                    (b"extruder", Some(p)) => { s.part_ext.insert((ob, p), t.id("value").unwrap_or(0)); }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    s
}

/// Стіл, на який тіла з такими межами хоч трохи заходять; якщо таких кілька - де найбільше перекриття. 0 - жоден.
/// Bambu Studio й OrcaSlicer ставлять столи квадратом, рядами донизу, з проміжком у п'яту частину столу.
fn plate_at(bed: (Vec2, Vec2), count: usize, lo: Vec2, hi: Vec2) -> u16 {
    let cols = (count as f32).sqrt().ceil() as usize;
    let step = (bed.1 - bed.0) * 1.2;
    (0..count).map(|i| {
        let at = Vec2::new((i % cols) as f32, -((i / cols) as f32)) * step;
        (i, (hi.min(bed.1 + at) - lo.max(bed.0 + at)).max(Vec2::ZERO).element_product())
    }).filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |x| x.0 as u16 + 1)
}
/// Трикутники кожної частини об'єкта; `None` - ті, що не належать жодній.
fn volumes(tris: usize, vols: &[Vol]) -> Vec<(Option<&Vol>, Vec<u32>)> {
    let mut out: Vec<Vec<u32>> = vec![vec![]; vols.len() + 1];
    for t in 0..tris as u32 {
        let k = vols.partition_point(|r| r.from <= t);
        out[if k > 0 && t <= vols[k - 1].to { k } else { 0 }].push(t);
    }
    out.into_iter().enumerate().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.checked_sub(1).map(|k| &vols[k]), v)).collect()
}
/// Окреме тіло з частини трикутників, лише зі своїми вершинами.
fn excerpt(o: &Obj, tris: &[u32], map: &mut Vec<u32>) -> Obj {
    map.resize(o.pos.len(), u32::MAX);
    let (mut p, mut used) = (Obj::default(), vec![]);
    for t in tris { for i in &o.idx[*t as usize * 3..*t as usize * 3 + 3] {
        // Хибний номер лишається хибним: такий трикутник відкинуть пізніше.
        let Some(m) = map.get_mut(*i as usize) else { p.idx.push(u32::MAX); continue };
        if *m == u32::MAX { *m = p.pos.len() as u32; p.pos.push(o.pos[*i as usize]); used.push(*i); }
        p.idx.push(*m);
    } }
    for i in used { map[i as usize] = u32::MAX; }
    if !o.col.is_empty() { p.col = tris.iter().map(|t| o.col.get(*t as usize).copied().unwrap_or(DEFAULT_COLOR)).collect(); }
    let mut k = 0;
    for (n, t) in tris.iter().enumerate() {
        while k < o.paint.len() && o.paint[k].0 < *t { k += 1; }
        if let Some(x) = o.paint.get(k).filter(|x| x.0 == *t) { p.paint.push((n as u32, x.1.clone())); }
    }
    p
}

fn threemf(b: &[u8]) -> Res<(Vec<Part>, Print)> {
    let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "Архів 3MF пошкоджений")?;
    let names: Vec<String> = z.file_names().map(String::from).collect();
    // Спільна на весь архів, інакше багато «бомб» разом забрали б усю пам'ять.
    let mut left = ROOM * 2;
    let mut get = |n: &str| -> Option<Vec<u8>> {
        let real = names.iter().find(|r| r.trim_start_matches('/').eq_ignore_ascii_case(n))?;
        let mut v = vec![];
        // Межа - від архівів, що розпаковуються в нескінченність.
        z.by_name(real).ok()?.take(ROOM.min(left)).read_to_end(&mut v).ok()?;
        left -= v.len() as u64;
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
    if sl.print.fils.is_empty() {
        if let Some(p) = get("Metadata/Slic3r_PE.config") { sl.prusa(&get("Metadata/Slic3r_PE_model.config").unwrap_or_default(), &p); }
    }
    let models: HashMap<String, ModelXml> = files.par_iter().map(|(n, d)| (n.to_lowercase(), model_xml(d, n))).collect();
    let main = models.get(&root.to_lowercase()).ok_or("У 3MF немає моделі")?;

    #[derive(Clone, Default)]
    struct Ctx { name: String, color: Option<[u8; 3]>, role: Role, slot: u32, plate: u16, top: u32 }
    struct Walk<'a> { ms: &'a HashMap<String, ModelXml>, sl: &'a Slicer, total: usize, steps: usize, out: Vec<Part> }
    impl Walk<'_> {
        fn go(&mut self, u: &Use, m: Affine3A, mut cx: Ctx, depth: u32) -> Res<()> {
            let (ms, sl) = (self.ms, self.sl);
            let Some(o) = ms.get(&u.path.to_lowercase()).and_then(|x| x.objs.get(&u.id)) else { return Ok(()) };
            // Порожні об'єкти, вкладені один в одного, множаться без кінця, хоч тіл і не додають.
            self.steps += 1;
            if depth > 16 || self.out.len() > 20_000 || self.steps > 200_000 { return err("Надто складна структура 3MF"); }
            let m = m * u.m;
            if depth == 0 { cx.top = u.id; }
            if let Some(n) = sl.name.get(&u.id).filter(|n| depth == 0 && !n.is_empty()) { cx.name = n.clone() }
            else if !o.name.is_empty() { cx.name = o.name.clone() }
            let key = (cx.top, u.id);
            if let Some(n) = sl.part_name.get(&key).filter(|n| !n.is_empty()) { cx.name = n.clone() }
            let own = sl.part_ext.get(&key).copied().filter(|n| *n > 0);
            let whole = if depth == 0 { sl.ext.get(&u.id).copied() } else { None };
            cx.color = own.and_then(|n| sl.known(n)).or(o.color).or(cx.color).or(whole.filter(|_| !sl.prusa).and_then(|n| sl.known(n)));
            if let Some(n) = own { cx.slot = n } else if depth == 0 { cx.slot = whole.unwrap_or(1).max(1) }
            match sl.role.get(&key) { Some(r) if *r != Role::Normal => cx.role = *r, _ => if o.other && cx.role == Role::Normal { cx.role = Role::Modifier } }
            if !o.idx.is_empty() {
                self.total += o.idx.len() / 3;
                if self.total > MAX_TRIS { return err("Модель надто велика"); }
                match sl.vols.get(&u.id).map_or(&[][..], |v| v) {
                    [] => self.add(o, m, &cx, None),
                    [v] => self.add(o, m, &cx, Some(v)),
                    vols => {
                        let mut map = vec![];
                        for (v, t) in volumes(o.idx.len() / 3, vols) { self.add(&excerpt(o, &t, &mut map), m, &cx, v); }
                    }
                }
            }
            for c in &o.uses { self.go(c, m, cx.clone(), depth + 1)?; }
            Ok(())
        }
        fn add(&mut self, o: &Obj, m: Affine3A, cx: &Ctx, v: Option<&Vol>) {
            let sl = self.sl;
            let role = v.map(|v| v.role).filter(|r| *r != Role::Normal).unwrap_or(cx.role);
            let slot = v.map(|v| v.ext).filter(|n| *n > 0).unwrap_or(cx.slot);
            let color = cx.color.or(if sl.prusa { sl.known(slot) } else { None });
            let name = v.map(|v| v.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| cx.name.clone());
            let pos = o.pos.par_iter().map(|p| m.transform_point3((*p).into()).to_array()).collect();
            let known = if sl.print.fils.is_empty() { 0 } else { slot.clamp(1, 255) as u8 };
            let mut p = Part { name, color, hidden: role != Role::Normal, role, plate: cx.plate, slot: known, pos, idx: o.idx.clone(), ..Default::default() };
            if !o.paint.is_empty() && role == Role::Normal {
                let plain = color.unwrap_or_else(|| sl.filament(slot));
                p.color = Some(plain);
                let at = |c: [u8; 3]| [c[0], c[1], c[2], slot.clamp(1, 255) as u8];
                p = crate::paint::apply(p, &o.paint, |t| at(o.col.get(t).copied().unwrap_or(plain)), |n| sl.ink(n as u32));
            } else if !o.col.is_empty() { p = colorize(p, o.col.clone()); }
            self.out.push(p);
        }
    }
    let mut w = Walk { ms: &models, sl: &sl, total: 0, steps: 0, out: vec![] };
    let s = Affine3A::from_scale(Vec3::splat(main.scale));
    let mut seen: HashMap<u32, u32> = HashMap::new();
    for it in &main.items {
        let n = seen.entry(it.id).or_default();
        let plate = sl.place.get(&(it.id, *n)).copied().unwrap_or(0);
        *n += 1;
        let from = w.out.len();
        w.go(it, s, Ctx { plate, ..Default::default() }, 0)?;
        // Об'єкт не приписано до столу, та він може на нього заходити: тоді належить йому.
        if let Some(bed) = sl.bed.filter(|_| plate == 0 && !sl.print.plates.is_empty()) {
            let parts = &mut w.out[from..];
            let (lo, hi) = parts.iter().filter(|p| p.role == Role::Normal).map(crate::mesh::bounds).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
            let n = plate_at(bed, sl.print.plates.len(), lo.truncate(), hi.truncate());
            parts.iter_mut().for_each(|p| p.plate = n);
        }
    }
    if main.items.is_empty() {
        let mut ids: Vec<_> = main.objs.keys().copied().collect();
        ids.sort();
        for id in ids { w.go(&Use { path: root.clone(), id, m: Affine3A::IDENTITY }, s, Ctx::default(), 0)?; }
    }
    let mut out = w.out;
    // Нефарбовану модель PrusaSlicer з одного філамента лишаємо звичайного кольору.
    if sl.prusa {
        let plain = || out.iter().filter(|p| p.role == Role::Normal);
        let first = plain().next().map(|p| p.slot);
        if plain().all(|p| Some(p.slot) == first && !p.mapped) { for p in &mut out { if p.color == sl.known(p.slot as u32) { p.color = None; } } }
    }
    let mut print = sl.print;
    print.plates.retain(|k| out.iter().any(|p| p.plate == k.0));
    print.plates.sort();
    print.plates.dedup_by_key(|p| p.0);
    Ok((out, print))
}

// ---------- AMF ----------

fn amf(b: &[u8]) -> Res<Vec<Part>> {
    let mut un = vec![];
    let b = if b.starts_with(b"PK") {
        let mut z = zip::ZipArchive::new(Cursor::new(b)).map_err(|_| "Архів AMF пошкоджений")?;
        z.by_index(0).map_err(|e| e.to_string())?.take(ROOM).read_to_end(&mut un).map_err(|e| e.to_string())?;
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

/// Числа з glTF у будь-якому записі: gltfpack та інші стискачі зберігають їх цілими (KHR_mesh_quantization).
fn packed<const N: usize>(a: &gltf::Accessor, bufs: &[Vec<u8>]) -> Vec<[f32; N]> {
    use gltf::accessor::DataType::*;
    let (Some(v), size) = (a.view(), a.data_type().size()) else { return vec![] };
    let Some(b) = bufs.get(v.buffer().index()).and_then(|b| b.get(v.offset()..v.offset().checked_add(v.length())?)) else { return vec![] };
    let step = v.stride().unwrap_or(a.size());
    if a.dimensions().multiplicity() < N || step == 0 { return vec![]; }
    let norm = |c: f32, max: f32| if a.normalized() { (c / max).max(-1.0) } else { c };
    (0..a.count()).map_while(|i| {
        let p = b.get(i.checked_mul(step)?.checked_add(a.offset())?..)?.get(..N * size)?;
        Some(std::array::from_fn(|k| { let c = &p[k * size..]; match a.data_type() {
            I8 => norm(c[0] as i8 as f32, 127.0), U8 => norm(c[0] as f32, 255.0),
            I16 => norm(i16::from_le_bytes([c[0], c[1]]) as f32, 32767.0), U16 => norm(u16::from_le_bytes([c[0], c[1]]) as f32, 65535.0),
            U32 => ru32(c, 0) as f32, F32 => rd32(c, 0),
        } }))
    }).collect()
}
/// Чи вміщуються в GLB усі шматки, які він обіцяє. Недокачаний файл інакше змушував би виділити до 4 ГБ пам'яті.
fn glb_whole(b: &[u8]) -> bool {
    if !b.starts_with(b"glTF") { return b.trim_ascii_start().starts_with(b"{") || b.starts_with(b"\xef\xbb\xbf"); }
    let n = |i: usize| b.get(i..i + 4).map(|v| u32::from_le_bytes(v.try_into().unwrap()) as usize);
    let Some(all) = n(8).filter(|a| *a <= b.len()) else { return false };
    let mut i = 12;
    // Обов'язковий перший шматок, далі - скільки є.
    while i == 12 || i < all { match n(i) { Some(k) if i + 8 + k <= all => i += 8 + k, _ => return false } }
    true
}
const MESHOPT: [&str; 2] = ["EXT_meshopt_compression", "KHR_meshopt_compression"];
extern "C" {
    fn meshopt_decodeVertexBuffer(out: *mut u8, count: usize, size: usize, data: *const u8, len: usize) -> i32;
    fn meshopt_decodeIndexBuffer(out: *mut u8, count: usize, size: usize, data: *const u8, len: usize) -> i32;
    fn meshopt_decodeIndexSequence(out: *mut u8, count: usize, size: usize, data: *const u8, len: usize) -> i32;
    fn meshopt_decodeFilterOct(data: *mut u8, count: usize, stride: usize);
    fn meshopt_decodeFilterQuat(data: *mut u8, count: usize, stride: usize);
    fn meshopt_decodeFilterExp(data: *mut u8, count: usize, stride: usize);
    fn meshopt_decodeFilterColor(data: *mut u8, count: usize, stride: usize);
}
/// Розпаковує одну ділянку даних glTF, стиснену meshopt. Опис ділянки - з файлу, тому перевіряємо все до виклику.
fn meshopt(x: &gltf::json::Value, bufs: &[Vec<u8>]) -> Res<Vec<u8>> {
    let broken = || "Пошкоджені дані glTF".to_string();
    let n = |k: &str| x.get(k).and_then(|v| v.as_u64()).map(|v| v as usize);
    let (count, stride) = (n("count").ok_or_else(broken)?, n("byteStride").ok_or_else(broken)?);
    let from = n("byteOffset").unwrap_or(0);
    let src = n("buffer").and_then(|b| bufs.get(b)).zip(n("byteLength")).and_then(|(b, l)| b.get(from..from.checked_add(l)?)).ok_or_else(broken)?;
    let size = count.checked_mul(stride).filter(|s| *s <= 1 << 30 && *s / 4096 <= src.len()).ok_or_else(broken)?;
    if size == 0 { return Ok(vec![]); }
    let mut out = vec![0u8; size];
    let (o, d, l) = (out.as_mut_ptr(), src.as_ptr(), src.len());
    // SAFETY: `out` має рівно count * stride байтів, а умови бібліотеки щодо count і stride перевірено.
    let code = unsafe {
        match x.get("mode").and_then(|v| v.as_str()).unwrap_or("") {
            "ATTRIBUTES" if stride % 4 == 0 && stride <= 256 => meshopt_decodeVertexBuffer(o, count, stride, d, l),
            "TRIANGLES" if count % 3 == 0 && (stride == 2 || stride == 4) => meshopt_decodeIndexBuffer(o, count, stride, d, l),
            "INDICES" if stride == 2 || stride == 4 => meshopt_decodeIndexSequence(o, count, stride, d, l),
            _ => return Err(broken()),
        }
    };
    if code != 0 { return Err(broken()); }
    unsafe {
        match x.get("filter").and_then(|v| v.as_str()).unwrap_or("NONE") {
            "NONE" => {}
            "OCTAHEDRAL" if stride == 4 || stride == 8 => meshopt_decodeFilterOct(o, count, stride),
            "QUATERNION" if stride == 8 => meshopt_decodeFilterQuat(o, count, stride),
            "EXPONENTIAL" if stride % 4 == 0 => meshopt_decodeFilterExp(o, count, stride),
            "COLOR" if stride == 4 || stride == 8 => meshopt_decodeFilterColor(o, count, stride),
            _ => return Err(broken()),
        }
    }
    Ok(out)
}

fn gltf_file(b: &[u8], path: &Path) -> Res<Vec<Part>> {
    use base64::Engine;
    let g = gltf::Gltf::from_slice_without_validation(b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(b)).map_err(|e| { if std::env::var_os("SHYBKA_DEBUG").is_some() { eprintln!("{e}"); } "Пошкоджені дані glTF" })?;
    if let Some(x) = g.document.extensions_required().find(|x| x.contains("draco")) {
        return err(format!("Стиснений glTF ({x}) не підтримується"));
    }
    let mut bufs: Vec<Vec<u8>> = vec![];
    for q in g.buffers() {
        // Порожнє місце, куди розпаковуються стиснені meshopt дані.
        if MESHOPT.iter().any(|x| q.extension_value(x).is_some()) && !matches!(q.source(), gltf::buffer::Source::Uri(_)) {
            bufs.push(vec![]);
            continue;
        }
        let mut d = match q.source() {
            gltf::buffer::Source::Bin => g.blob.clone().unwrap_or_default(),
            gltf::buffer::Source::Uri(u) if u.starts_with("data:") => base64::engine::general_purpose::STANDARD
                .decode(u.split_once(',').map_or("", |x| x.1)).map_err(|_| "Пошкоджені дані glTF")?,
            gltf::buffer::Source::Uri(u) => {
                sibling(path, &percent(u)).ok_or_else(|| format!("Не знайдено файл «{u}», який належить до цієї моделі"))?
            }
        };
        if d.len() + 4 < q.length() { return err("Файл glTF обірваний"); }
        if d.len() < q.length() { d.resize(q.length(), 0); }
        bufs.push(d);
    }
    for v in g.views() {
        let Some(x) = MESHOPT.iter().find_map(|x| v.extension_value(x)) else { continue };
        let (at, to) = (v.offset(), v.buffer().index());
        let d = meshopt(x, &bufs)?;
        let Some(end) = at.checked_add(d.len()).filter(|e| *e <= v.buffer().length()) else { return err("Пошкоджені дані glTF") };
        if bufs[to].len() < end { bufs[to].resize(end, 0); }
        bufs[to][at..end].copy_from_slice(&d);
    }
    // glTF: метри, вісь Y вгору. Переводимо в міліметри і Z вгору.
    let base = Mat4::from_scale(Vec3::splat(1000.0)) * Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2);
    fn node(n: gltf::Node, m: Mat4, bufs: &[Vec<u8>], path: &Path, cache: &mut HashMap<usize, Option<Arc<Texture>>>, depth: u32, steps: &mut (u32, usize), out: &mut Vec<Part>) {
        // Вузли, що посилаються один на одного, множилися б без кінця.
        steps.0 += 1;
        if depth > 64 || steps.0 > 200_000 || steps.1 > MAX_TRIS { return; }
        let m = m * Mat4::from_cols_array_2d(&n.transform().matrix());
        if let Some(mesh) = n.mesh() {
            for pr in mesh.primitives() {
                use gltf::mesh::Mode;
                let r = pr.reader(|b| bufs.get(b.index()).map(|d| &d[..]));
                let Some(a) = pr.get(&gltf::Semantic::Positions) else { continue };
                let raw: Vec<[f32; 3]> = if a.data_type() == gltf::accessor::DataType::F32 { r.read_positions().map(|i| i.collect()).unwrap_or_default() } else { packed(&a, bufs) };
                let pos: Vec<[f32; 3]> = raw.into_iter().map(|p| m.transform_point3(p.into()).to_array()).collect();
                let raw: Vec<u32> = r.read_indices().map(|i| i.into_u32().collect()).unwrap_or_else(|| (0..pos.len() as u32).collect());
                let idx = match pr.mode() {
                    Mode::Triangles => raw,
                    Mode::TriangleStrip => (2..raw.len()).flat_map(|i| if i % 2 == 0 { [raw[i - 2], raw[i - 1], raw[i]] } else { [raw[i - 1], raw[i - 2], raw[i]] }).collect(),
                    Mode::TriangleFan => (2..raw.len()).flat_map(|i| [raw[0], raw[i - 1], raw[i]]).collect(),
                    _ => continue,
                };
                // Та сама сітка може стояти в тисячах вузлів.
                steps.1 += idx.len() / 3;
                if steps.1 > MAX_TRIS { return; }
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
                let uv = info.filter(|_| tex.is_some()).and_then(|t| {
                    let x = t.texture_transform();
                    let a = pr.get(&gltf::Semantic::TexCoords(x.as_ref().and_then(|x| x.tex_coord()).unwrap_or(t.tex_coord())))?;
                    let mut uv: Vec<[f32; 2]> = packed(&a, bufs);
                    if let Some(x) = x {
                        let (o, (sin, cos), k) = (x.offset(), x.rotation().sin_cos(), x.scale());
                        for p in &mut uv { let (u, v) = (p[0] * k[0], p[1] * k[1]); *p = [o[0] + cos * u + sin * v, o[1] - sin * u + cos * v]; }
                    }
                    Some(uv)
                }).unwrap_or_default();
                out.push(Part { name, color, pos, idx, vcol, uv, tex, ..Default::default() });
            }
        }
        for c in n.children() { node(c, m, bufs, path, cache, depth + 1, steps, out); }
    }
    let (mut out, mut cache, mut steps) = (vec![], HashMap::new(), (0, 0));
    // Вказаної сцени може й не бути, а сам список - порожній: тоді показуємо всі вузли верхнього рівня.
    let scene = g.document.as_json().scene.map_or(0, |i| i.value());
    if let Some(s) = g.scenes().nth(scene).or_else(|| g.scenes().next()) {
        for n in s.nodes() { node(n, base, &bufs, path, &mut cache, 0, &mut steps, &mut out); }
    } else {
        let inner: std::collections::HashSet<usize> = g.nodes().flat_map(|n| n.children().map(|c| c.index()).collect::<Vec<_>>()).collect();
        for n in g.nodes().filter(|n| !inner.contains(&n.index())) { node(n, base, &bufs, path, &mut cache, 0, &mut steps, &mut out); }
    }
    if steps.1 > MAX_TRIS { return err("Модель надто велика"); }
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
    /// Куб після `gltfpack -cc`, і той самий файл із зіпсованими даними.
    #[test]
    fn meshopt_gltf() {
        use base64::Engine;
        let b = base64::engine::general_purpose::STANDARD.decode("Z2xURgIAAAD0BAAAbAQAAEpTT057ImFzc2V0Ijp7InZlcnNpb24iOiIyLjAiLCJnZW5lcmF0b3IiOiJnbHRmcGFjayAxLjMifSwiZXh0ZW5zaW9uc1VzZWQiOlsiS0hSX21lc2hfcXVhbnRpemF0aW9uIiwiRVhUX21lc2hvcHRfY29tcHJlc3Npb24iXSwiZXh0ZW5zaW9uc1JlcXVpcmVkIjpbIktIUl9tZXNoX3F1YW50aXphdGlvbiIsIkVYVF9tZXNob3B0X2NvbXByZXNzaW9uIl0sImJ1ZmZlcnMiOlt7ImJ5dGVMZW5ndGgiOjEwOH0seyJieXRlTGVuZ3RoIjoxMzYsImV4dGVuc2lvbnMiOnsiRVhUX21lc2hvcHRfY29tcHJlc3Npb24iOnsiZmFsbGJhY2siOnRydWV9fX1dLCJidWZmZXJWaWV3cyI6W3siYnVmZmVyIjoxLCJieXRlT2Zmc2V0IjowLCJieXRlTGVuZ3RoIjo2NCwiYnl0ZVN0cmlkZSI6OCwidGFyZ2V0IjozNDk2MiwiZXh0ZW5zaW9ucyI6eyJFWFRfbWVzaG9wdF9jb21wcmVzc2lvbiI6eyJidWZmZXIiOjAsImJ5dGVPZmZzZXQiOjAsImJ5dGVMZW5ndGgiOjc0LCJieXRlU3RyaWRlIjo4LCJtb2RlIjoiQVRUUklCVVRFUyIsImNvdW50Ijo4fX19LHsiYnVmZmVyIjoxLCJieXRlT2Zmc2V0Ijo2NCwiYnl0ZUxlbmd0aCI6NzIsInRhcmdldCI6MzQ5NjMsImV4dGVuc2lvbnMiOnsiRVhUX21lc2hvcHRfY29tcHJlc3Npb24iOnsiYnVmZmVyIjowLCJieXRlT2Zmc2V0Ijo3NiwiYnl0ZUxlbmd0aCI6MjksImJ5dGVTdHJpZGUiOjIsIm1vZGUiOiJUUklBTkdMRVMiLCJjb3VudCI6MzZ9fX1dLCJhY2Nlc3NvcnMiOlt7ImJ1ZmZlclZpZXciOjAsImJ5dGVPZmZzZXQiOjAsImNvbXBvbmVudFR5cGUiOjUxMjMsImNvdW50Ijo4LCJ0eXBlIjoiVkVDMyIsIm1pbiI6WzAsMCwwXSwibWF4IjpbMTYzODMsMTYzODMsMTYzODNdfSx7ImJ1ZmZlclZpZXciOjEsImJ5dGVPZmZzZXQiOjAsImNvbXBvbmVudFR5cGUiOjUxMjMsImNvdW50IjozNiwidHlwZSI6IlNDQUxBUiJ9XSwibWVzaGVzIjpbeyJwcmltaXRpdmVzIjpbeyJhdHRyaWJ1dGVzIjp7IlBPU0lUSU9OIjowfSwiaW5kaWNlcyI6MX1dfV0sIm5vZGVzIjpbeyJtZXNoIjowLCJ0cmFuc2xhdGlvbiI6WzAsMCwwXSwic2NhbGUiOls2LjEwMzg4ODE1ZS0wNSw2LjEwMzg4ODE1ZS0wNSw2LjEwMzg4ODE1ZS0wNV19XSwic2NlbmVzIjpbeyJub2RlcyI6WzBdfV0sInNjZW5lIjowfSAgbAAAAEJJTgCgAQECAAABAwMAAH59AQZkAAABD/wAAH59fn1+ARAgAAABMDAAAH59AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA4fAgMBEAFSAWAAM1AwB2h1ZneKmGZYlomAFpAAAAAAA=").unwrap();
        let l = super::load_bytes(&b, std::path::Path::new("a.glb"), false).unwrap();
        assert_eq!(l.parts.iter().map(|p| p.tris()).sum::<usize>(), 12);
        let (mut lo, mut hi) = (glam::Vec3::INFINITY, glam::Vec3::NEG_INFINITY);
        for p in l.parts.iter().flat_map(|p| &p.pos) { lo = lo.min((*p).into()); hi = hi.max((*p).into()); }
        assert!((hi - lo - glam::Vec3::splat(1000.0)).abs().max_element() < 1.0);
        for i in 20..b.len() { let mut c = b.clone(); c[i] ^= 0x35; let _ = super::load_bytes(&c, std::path::Path::new("a.glb"), false); }
    }

    #[test]
    fn zstd_frames() {
        let b: &[u8] = &[40, 181, 47, 253, 32, 8, 65, 0, 0, 66, 76, 69, 78, 68, 69, 82, 45, 40, 181, 47, 253, 32, 160, 93, 0, 0, 32, 118, 51, 48, 48, 1, 0, 153, 41, 71, 4, 94, 42, 77, 24, 3, 0, 0, 0, 120, 121, 122];
        let v = super::unpacked(b).unwrap();
        assert!(v.len() == 168 && v.starts_with(b"BLENDER-v300v300"));
        for i in 0..b.len() { let _ = super::unpacked(&b[..i]); let mut c = b.to_vec(); c[i] ^= 0xa5; let _ = super::unpacked(&c); }
    }

    use super::{is_dark, shown};
    #[test]
    fn black_stays_black() {
        assert_eq!(shown([0, 0, 0]), [22, 22, 22]);
        assert_eq!(shown([22, 22, 22]), [22, 22, 22]);
        assert_eq!(shown([50, 4, 4]), [50, 4, 4]);
        for g in 0..=255u8 { let c = shown([g; 3]); assert!(c[0] == c[1] && c[1] == c[2] && c[0] >= g); }
        assert!(is_dark([30, 30, 30]) && !is_dark([184, 184, 182]));
    }
    use super::{load_bytes, Role};
    use std::path::Path;
    use std::io::Write;
    fn area(name: &str, b: &[u8]) -> f32 { let l = load_bytes(b, std::path::Path::new(name), false).unwrap(); l.parts.iter().map(|p| (0..p.tris()).map(|t| { let t = p.tri(t); (t[1] - t[0]).cross(t[2] - t[0]).length() / 2.0 }).sum::<f32>()).sum() }
    /// Увігнута грань у вигляді літери «П» має площу 7; ділення віялом давало 13.
    #[test]
    fn concave_faces_stay_inside() {
        let p = ["0 0 0", "1 0 0", "1 2 0", "2 2 0", "2 0 0", "3 0 0", "3 3 0", "0 3 0"];
        let obj = p.map(|p| format!("v {p}\n")).concat();
        assert_eq!(area("a.obj", format!("{obj}f 1 2 3 4 5 6 7 8\n").as_bytes()), 7.0);
        assert_eq!(area("a.obj", format!("{obj}f -1 -2 -3 -4 -5 -6 -7 -8\n").as_bytes()), 7.0);
        assert_eq!(area("a.obj", format!("{obj}f 1 2 3 4 \\\n5 6 7 8\n").as_bytes()), 7.0);
        assert_eq!(area("a.off", format!("OFF\n8 1 0\n{}\n8 0 1 2 3 4 5 6 7\n", p.join("\n")).as_bytes()), 7.0);
        assert_eq!(area("a.ply", format!("ply\nformat ascii 1.0\nelement vertex 8\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n{}\n8 0 1 2 3 4 5 6 7\n", p.join("\n")).as_bytes()), 7.0);
        let wrl = format!("#VRML V2.0 utf8\nShape {{ geometry IndexedFaceSet {{ coord Coordinate {{ point [{}] }} coordIndex [0 1 2 3 4 5 6 7 -1] }} }}", p.join(","));
        assert_eq!(area("a.wrl", wrl.as_bytes()), 7.0);
        let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
        z.write_all(wrl.as_bytes()).unwrap();
        assert_eq!(area("a.wrl", &z.finish().unwrap()), 7.0);
    }
    #[test]
    fn text_in_any_encoding() {
        let obj = "v 0 0 0\nv 1 0 0\nv 1 1 0\nf 1 2 3\n";
        let stl = "solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n";
        for (n, t) in [("a.obj", obj), ("a.stl", stl)] {
            let wide = |f: fn(u16) -> [u8; 2]| std::iter::once(0xfeff).chain(t.encode_utf16()).flat_map(f).collect::<Vec<u8>>();
            for b in [t.into(), format!("\u{feff}{t}").into(), t.replace('\n', "\r").into(), t.replace('\n', "\r\n").into(), wide(u16::to_le_bytes), wide(u16::to_be_bytes)] { assert_eq!(area(n, &b), 0.5); }
        }
    }
    #[test]
    fn colored_off() {
        let l = load_bytes(b"COFF\n3 1 0\n0 0 0 255 0 0 255\n1 0 0 0 255 0 255\n0 1 0 0.0 0.0 1.0 1.0\n3 0 1 2\n", std::path::Path::new("a.off"), false).unwrap();
        assert_eq!(l.parts[0].vcol, [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]]);
        assert_eq!(area("a.off", b"3 1 0\n0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n"), 0.5);
        assert!(load_bytes(b"OFF BINARY\n1", std::path::Path::new("a.off"), false).is_err());
    }
    /// Квантовані координати (gltfpack), порожній список сцен і вузол, що містить сам себе (glTF 1.0).
    #[test]
    fn odd_gltf() {
        use base64::Engine;
        let b: Vec<u8> = [0u16, 0, 0, 0, 65535, 0, 0, 0, 0, 65535, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        let d = base64::engine::general_purpose::STANDARD.encode(&b);
        let g = format!(r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["KHR_mesh_quantization"],"extensionsRequired":["KHR_mesh_quantization"],"nodes":[{{"mesh":0}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}}}}]}}],"accessors":[{{"bufferView":0,"componentType":5123,"normalized":true,"count":3,"type":"VEC3"}}],"bufferViews":[{{"buffer":0,"byteLength":24,"byteStride":8,"target":34962}}],"buffers":[{{"byteLength":24,"uri":"data:application/octet-stream;base64,{d}"}}]}}"#);
        assert!((area("a.gltf", g.as_bytes()) - 500_000.0).abs() < 1.0);
        let old = br#"{"asset":{"version":"1.0"},"scene":"s","scenes":{"s":{"nodes":["n"]}},"nodes":{"n":{"children":["n"]}}}"#;
        assert!(load_bytes(old, std::path::Path::new("a.gltf"), false).is_err());
    }
    #[test]
    fn names_in_3mf() {
        assert_eq!(super::unescape("&#1064;&#x438;бка &amp;#38; &#; &# &#xFFFFFFFF;".as_bytes()), "Шибка &#38; &#; &# &#xFFFFFFFF;");
        let t: Vec<_> = super::tags(br#"<a name="1 > 2" id="3"><b/><c d="x>">"#).map(|t| (String::from_utf8_lossy(t.name).into_owned(), t.id("id"))).collect();
        assert_eq!(t, [("a".into(), Some(3)), ("b".into(), None), ("c".into(), None)]);
    }
    fn zip(files: &[(&str, String)]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(vec![]));
        for (n, t) in files { z.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); z.write_all(t.as_bytes()).unwrap(); }
        z.finish().unwrap().into_inner()
    }
    fn tetra(id: u32, n: u32, kind: &str) -> String {
        let v: String = (0..n).flat_map(|k| [[0, 0, 0], [8, 0, 0], [0, 8, 0], [0, 0, 8]].map(|p| format!(r#"<vertex x="{}" y="{}" z="{}"/>"#, p[0] + k * 20, p[1], p[2]))).collect();
        let t: String = (0..n).flat_map(|k| [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].map(|t| format!(r#"<triangle v1="{}" v2="{}" v3="{}"/>"#, t[0] + k * 4, t[1] + k * 4, t[2] + k * 4))).collect();
        format!(r#"<object id="{id}" type="{kind}"><mesh><vertices>{v}</vertices><triangles>{t}</triangles></mesh></object>"#)
    }
    fn model(objects: &str, items: &str) -> String { format!(r#"<model unit="millimeter"><resources>{objects}</resources><build>{items}</build></model>"#) }
    #[test]
    fn bambu_plates_and_roles() {
        let objects = [tetra(1, 1, "model"), tetra(2, 1, "other"), tetra(3, 1, "other"), tetra(4, 1, "model"), r#"<object id="5"><components><component objectid="1"/><component objectid="2"/><component objectid="3"/></components></object>"#.into()].concat();
        let part = |id: u32, kind: &str, e: u32| format!(r#"<part id="{id}" subtype="{kind}"><metadata key="name" value="ч{id}"/><metadata key="extruder" value="{e}"/></part>"#);
        let place = |o: u32, i: u32| format!(r#"<model_instance><metadata key="object_id" value="{o}"/><metadata key="instance_id" value="{i}"/></model_instance>"#);
        let cfg = format!(r#"<config><object id="5"><metadata key="name" value="Збірка"/><metadata key="extruder" value="2"/>{}{}{}</object><object id="4"><metadata key="name" value="Друга"/><metadata key="extruder" value="3"/></object>
            <plate><metadata key="plater_id" value="1"/><metadata key="plater_name" value="Корпуси"/>{}{}</plate><plate><metadata key="plater_id" value="2"/><metadata key="plater_name" value=""/>{}</plate><plate><metadata key="plater_id" value="3"/></plate></config>"#,
            part(1, "normal_part", 0), part(2, "negative_part", 1), part(3, "support_blocker", 0), place(5, 0), place(4, 1), place(4, 0));
        let b = zip(&[("3D/3dmodel.model", model(&objects, r#"<item objectid="5"/><item objectid="4"/><item objectid="4"/>"#)), ("Metadata/model_settings.config", cfg),
            ("Metadata/project_settings.config", r##"{"filament_colour": ["#FF0000", "", "#0000FF"], "filament_type": ["PLA", "PETG", "TPU"]}"##.into())]);
        let l = load_bytes(&b, "a.3mf".as_ref(), false).unwrap();
        let got: Vec<_> = l.parts.iter().map(|p| (p.name.as_str(), p.role, p.plate, p.slot, p.hidden)).collect();
        assert_eq!(got, [("ч1", Role::Normal, 1, 2, false), ("ч2", Role::Negative, 1, 1, true), ("ч3", Role::Blocker, 1, 2, true), ("Друга", Role::Normal, 2, 3, false), ("Друга", Role::Normal, 1, 3, false)]);
        // Порожній колір не зсуває решту, порожній стіл не показується.
        assert_eq!((l.print.fils[2].0, l.print.fils[1].1.as_str(), l.print.plates), ([0, 0, 255], "PETG", vec![(1, "Корпуси".into()), (2, String::new())]));
        assert_eq!(l.parts[3].color, Some([0, 0, 255]));
    }
    #[test]
    fn partly_on_a_plate() {
        use super::plate_at;
        use glam::Vec2;
        // Розміри й місця зі справжнього проєкту на чотири столи 350 x 320.
        let bed = (Vec2::ZERO, Vec2::new(350.0, 320.0));
        let at = |x: f32, y: f32, r: f32| plate_at(bed, 4, Vec2::new(x - r, y - r), Vec2::new(x + r, y + r));
        assert_eq!((at(175.0, 160.0, 20.0), at(603.0, 157.0, 20.0), at(97.0, -233.0, 20.0), at(576.0, -265.0, 20.0)), (1, 2, 3, 4));
        // Звисає з краю, більший за стіл, лежить між столами, далеко збоку.
        assert_eq!((at(-10.0, 160.0, 20.0), at(175.0, 160.0, 400.0), at(385.0, 160.0, 20.0), at(-200.0, 900.0, 20.0)), (1, 1, 0, 0));
        // На двох столах одразу: де більша частина.
        assert_eq!((at(380.0, 160.0, 60.0), at(400.0, 160.0, 60.0)), (1, 2));
        let file = |x: i32| {
            let item = format!(r#"<item objectid="1"/><item objectid="2" transform="1 0 0 0 1 0 0 0 1 {x} 5 0"/>"#);
            let cfg = r#"<config><plate><metadata key="plater_id" value="1"/><model_instance><metadata key="object_id" value="1"/><metadata key="instance_id" value="0"/></model_instance></plate></config>"#;
            let b = zip(&[("3D/3dmodel.model", model(&[tetra(1, 1, "model"), tetra(2, 1, "model")].concat(), &item)), ("Metadata/model_settings.config", cfg.into()),
                ("Metadata/project_settings.config", r#"{"printable_area": ["0x0", "100x0", "100x100", "0x100"]}"#.into())]);
            load_bytes(&b, "a.3mf".as_ref(), false).unwrap().parts[1].plate
        };
        assert_eq!((file(96), file(-4), file(120), file(-30)), (1, 1, 0, 0));
    }
    #[test]
    fn prusa_volumes() {
        let vol = |a: u32, b: u32, kind: &str, e: u32| format!(r#"<volume firstid="{a}" lastid="{b}"><metadata type="volume" key="name" value="v{a}"/><metadata type="volume" key="volume_type" value="{kind}"/><metadata type="volume" key="extruder" value="{e}"/></volume>"#);
        let make = |second: u32| zip(&[("3D/3dmodel.model", model(&tetra(1, 4, "model"), r#"<item objectid="1"/>"#)), ("Metadata/Slic3r_PE.config", "; filament_colour = #FF0000;#00FF00\n; filament_type = PLA;PETG\n".into()),
            ("Metadata/Slic3r_PE_model.config", format!(r#"<config><object id="1"><metadata type="object" key="extruder" value="1"/>{}{}{}</object></config>"#, vol(0, 3, "ModelPart", 0), vol(4, 7, "NegativeVolume", 2), vol(8, 11, "ModelPart", second)))]);
        let l = load_bytes(&make(2), "a.3mf".as_ref(), false).unwrap();
        // Останні трикутники не описані жодною частиною, та не зникають.
        let got: Vec<_> = l.parts.iter().map(|p| (p.name.as_str(), p.role, p.slot, p.tris(), p.pos.len())).collect();
        assert_eq!(got, [("a", Role::Normal, 1, 4, 4), ("v0", Role::Normal, 1, 4, 4), ("v4", Role::Negative, 2, 4, 4), ("v8", Role::Normal, 2, 4, 4)]);
        assert_eq!((l.parts[1].color, l.parts[3].color), (Some([255, 0, 0]), Some([0, 255, 0])));
        // Один філамент на все: модель лишається звичайного кольору.
        assert!(load_bytes(&make(1), "a.3mf".as_ref(), false).unwrap().parts.iter().all(|p| p.role != Role::Normal || p.color.is_none()));
    }
    #[test]
    fn nested_nothing_ends() {
        let mut o = String::from(r#"<object id="1"/>"#);
        for i in 2..16 { o += &format!(r#"<object id="{i}"><components>{}</components></object>"#, format!(r#"<component objectid="{}"/>"#, i - 1).repeat(10)); }
        assert!(load_bytes(&zip(&[("3D/3dmodel.model", model(&o, r#"<item objectid="15"/>"#))]), "a.3mf".as_ref(), false).is_err());
    }
    #[test]
    fn cut_glb_is_refused() {
        let mut b = b"glTF\x02\0\0\0\x20\0\0\0\x0c\0\0\0JSON{\"asset\":{}}".to_vec();
        b.truncate(32);
        assert!(super::glb_whole(&b));
        for n in 4..32 { assert!(!super::glb_whole(&b[..n]), "{n}"); }
        b[15] = 0xf0;
        assert!(!super::glb_whole(&b));
    }
    /// Модель не має права звертатися до чужого комп'ютера, а без диска - взагалі до жодного файлу.
    #[test]
    fn strangers_are_not_asked() {
        let h = |s: &str| super::host(Path::new(s));
        for (s, want) in [(r"\\Evil\s\a.mtl", Some("evil")), ("//evil/s/a.png", Some("evil")), (r"\/evil\s", Some("evil")), (r"\\?\UNC\evil\s", Some("evil")), (r"\??\UNC\evil\s", Some("evil")), (r"\\.\pipe\x", Some(".")),
            (r"\\?\C:\a.mtl", None), (r"C:\a.mtl", None), ("/tmp/a.mtl", None), ("a.mtl", None)] { assert_eq!(h(s).as_deref(), want, "{s}"); }
        let d = std::env::temp_dir().join(format!("shybka-сусіди-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.mtl"), "newmtl r\nKd 1 0 0\n").unwrap();
        let f = d.join("a.obj");
        let color = |lib: &str, disk| load_bytes(format!("mtllib {lib}\nv 0 0 0\nv 1 0 0\nv 0 1 0\nusemtl r\nf 1 2 3\n").as_bytes(), &f, disk).unwrap().parts[0].color;
        assert_eq!(color("a.mtl", true), Some([255, 0, 0]));
        assert_eq!(color(d.join("a.mtl").to_str().unwrap(), true), Some([255, 0, 0]));
        assert_eq!(color("a.mtl", false), None);
        // Нескінченний пристрій і тека.
        for lib in ["/dev/zero", ".", ""] { assert_eq!(color(lib, true), None); }
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn deep_colors_in_ply() {
        let t = "ply\nformat ascii 1.0\nelement vertex 3\nproperty float x\nproperty float y\nproperty float z\nproperty ushort red\nproperty ushort green\nproperty ushort blue\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n0 0 0 65535 32896 0\n1 0 0 0 0 0\n0 1 0 0 0 0\n3 0 1 2\n";
        assert_eq!(load_bytes(t.as_bytes(), "a.ply".as_ref(), false).unwrap().parts[0].vcol[0], [255, 128, 0, 255]);
    }
    /// Маленький файл, у якому одна сітка повторена десятки тисяч разів, не забирає всю пам'ять.
    #[test]
    fn repeated_mesh_has_a_limit() {
        let kids = |n: usize, to: usize| format!(r#"{{"children":[{}]}}"#, vec![to.to_string(); n].join(","));
        let mesh = r#""meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}]"#;
        let g = format!(r#"{{"asset":{{"version":"2.0"}},"scenes":[{{"nodes":[0]}}],"nodes":[{},{},{{"mesh":0}}],{mesh},"accessors":[{{"componentType":5126,"count":3,"type":"VEC3","bufferView":0}},{{"componentType":5121,"count":300000,"type":"SCALAR","bufferView":1}}],"bufferViews":[{{"buffer":0,"byteLength":36}},{{"buffer":0,"byteLength":300000}}],"buffers":[{{"byteLength":300000,"uri":"data:;base64,{}"}}]}}"#, kids(100, 1), kids(100, 2), "AAAA".repeat(100_000));
        // 10 000 копій по 100 000 трикутників: зупиняємося на межі.
        assert_eq!(super::gltf_file(g.as_bytes(), Path::new("")).err().as_deref(), Some("Модель надто велика"));
    }
    #[test]
    fn looped_gltf_ends() {
        let t = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],"nodes":[{"children":[1,1,1]},{"children":[0,0,0]}]}"#;
        assert!(super::gltf_file(t.as_bytes(), "a.gltf".as_ref()).is_ok_and(|p| p.is_empty()));
    }
}
