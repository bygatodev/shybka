#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// Телефону не потрібні вікна й меню комп'ютера, але код спільний.
#![cfg_attr(feature = "mobile", allow(dead_code, unused_imports, unused_variables, unreachable_code))]
mod camera;
#[cfg(feature = "mobile")]
mod droid;
mod gl;
mod help;
mod icons;
mod lang;
#[cfg(target_os = "macos")]
mod mac;
mod news;
#[cfg(any(target_os = "android", feature = "ios"))]
#[path = "nodialog.rs"]
mod rfd;
mod panels;
#[cfg(feature = "mobile")]
mod phone;
mod recent;
mod slicebar;
mod slicer;
mod sys;
mod update;

use camera::Camera;
use eframe::egui_glow;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontFamily, FontId, Key, Margin, PointerButton, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use gl::{Frame, Mode, Renderer};
use glam::{Mat4, Vec3};
use icons::Icon;
use lang::{msg, tf, tr};
use panels::{Menu, Previews, Shot};
use slicebar::{Show, SIDE};
use slicer::Slicer;
use shybka_core::load::{self, Part, Print, Role};
use shybka_core::mesh::{self, Stats};
use shybka_core::feature::{between, Feature, Kind, Topo, Unit};
use shybka_core::formats;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

// ---------- кольори ----------

struct Pal { bg: Color32, grid: Color32, major: Color32, panel: Color32, border: Color32, text: Color32, dim: Color32, accent: Color32, hover: Color32, icon: Color32, warn: Color32 }
const fn c(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }
use c as c3;
static DARK: Pal = Pal { bg: c(54, 54, 56), grid: c(68, 68, 70), major: c(86, 86, 88), panel: c(41, 41, 43), border: c(74, 74, 77), text: c(234, 234, 232), dim: c(168, 168, 166), accent: c(255, 204, 0), hover: c(62, 62, 65), icon: c(220, 220, 217), warn: c(255, 144, 104) };
static NIGHT: Pal = Pal { bg: c(46, 52, 64), grid: c(59, 65, 76), major: c(76, 83, 96), panel: c(36, 41, 51), border: c(66, 74, 90), text: c(228, 232, 240), dim: c(156, 165, 182), accent: c(255, 204, 0), hover: c(56, 64, 79), icon: c(212, 219, 232), warn: c(255, 144, 104) };
static LIGHT: Pal = Pal { bg: c(232, 232, 230), grid: c(212, 212, 210), major: c(188, 188, 185), panel: c(252, 252, 251), border: c(210, 210, 207), text: c(32, 32, 32), dim: c(98, 98, 96), accent: c(180, 126, 0), hover: c(236, 236, 233), icon: c(62, 62, 62), warn: c(184, 62, 20) };
/// Заливка увімкнених кнопок в обох темах і чорнило поверх неї.
const YELLOW: Color32 = c(255, 204, 0);
const ON_YELLOW: Color32 = c(26, 24, 16);

#[derive(Clone, Copy, PartialEq)]
enum Theme { Dark, Night, Light }
impl Theme {
    const SMALL: [&'static str; 3] = ["темна", "нічна", "світла"];
    const ALL: [(Theme, &'static str, Icon); 3] = [(Theme::Dark, "Темна", Icon::Dark), (Theme::Night, "Нічна", Icon::Night), (Theme::Light, "Світла", Icon::Light)];
    fn index(self) -> usize { Self::ALL.iter().position(|t| t.0 == self).unwrap_or(0) }
    fn load() -> Theme {
        let s = setting("theme");
        Self::ALL.iter().find(|t| t.1 == s.trim()).map_or(Theme::Dark, |t| t.0)
    }
    fn save(self) { save_setting("theme", Self::ALL[self.index()].1); }
}
fn setting_file(name: &str) -> Option<PathBuf> {
    let dir = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))?;
    Some(dir.join("Shybka").join(format!("{name}.txt")))
}
fn setting(name: &str) -> String { setting_file(name).and_then(|f| std::fs::read_to_string(f).ok()).unwrap_or_default().trim().to_string() }
fn path_list(name: &str) -> Vec<PathBuf> {
    let all = setting(name).lines().filter(|l| !l.is_empty()).map(PathBuf::from).collect::<Vec<_>>();
    #[cfg(feature = "ios")]
    let all = all.into_iter().map(droid::rebase).collect();
    all
}
fn save_paths(name: &str, v: &[PathBuf]) { save_setting(name, &v.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join("\n")); }
/// Шукає слайсери й додає програми, вказані вручну. `asked` - користувач сам попросив пошук.
fn find_apps(tx: &Sender<Msg>, asked: bool) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        let mut list = slicer::find();
        for p in path_list("apps") { if p.exists() && !list.iter().any(|s| s.exe == p) { list.push(Slicer::custom(p)); } }
        let exes: Vec<PathBuf> = list.iter().map(|s| s.exe.clone()).collect();
        post(&tx, Msg::Slicers(list, asked));
        for p in exes { if let Some(i) = slicer::icon(&p) { post(&tx, Msg::Icon(p, i)); } }
    });
}
/// Якщо записати не вдалося, вибір просто не запам'ятається.
fn save_setting(name: &str, v: &str) {
    let Some(f) = setting_file(name) else { return };
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, v);
}
/// Розмір і місце вікна між запусками. Розгорнуте пам'ятає і свій звичайний розмір.
/// Розмір у точках (не залежить від масштабу екрана), місце в пікселях: вони спільні для всіх моніторів.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Win { size: Vec2, max: bool, at: Option<[i32; 2]> }
impl Win {
    /// Саме стільки точок має половина екрана 1920 із масштабом 150%.
    const MIN: Vec2 = vec2(640.0, 420.0);
    fn load() -> Win { Self::parse(&setting("window")) }
    /// «1180 760», «1180 760 max», «1180 760 max -900 40», «1180 760 at 100 50».
    fn parse(s: &str) -> Win {
        let mut it = s.split_whitespace();
        let mut n = || it.next()?.parse::<f32>().ok().filter(|v| (1.0..20_000.0).contains(v));
        let size = n().zip(n()).map_or(vec2(1180.0, 760.0), |(w, h)| vec2(w, h).max(Self::MIN));
        let max = it.next() == Some("max");
        // Згорнуте вікно Windows тримає далеко за екраном: таке місце не беремо.
        let mut n = || it.next()?.parse::<i32>().ok().filter(|v| v.abs() < 30_000);
        Win { size, max, at: n().zip(n()).map(|(x, y)| [x, y]) }
    }
    fn text(self) -> String {
        let at = self.at.map_or(String::new(), |[x, y]| format!("{} {x} {y}", if self.max { "" } else { " at" }));
        format!("{:.0} {:.0}{}{at}", self.size.x, self.size.y, if self.max { " max" } else { "" })
    }
    /// Скільки влазить на екран разом із заголовком вікна й панеллю завдань.
    fn fit(size: Vec2, screen: Vec2) -> Vec2 { size.min(screen - vec2(16.0, 88.0)).max(Self::MIN) }
    /// Найбільший масштаб, за якого найменше вікно ще вміщується на екран.
    fn roof(screen: Vec2) -> f32 { ((screen.x - 16.0) / Self::MIN.x).min((screen.y - 88.0) / Self::MIN.y).max(ZOOMS[0] as f32 / 100.0) }
    /// Де поставити вікно: лише якщо там досі є монітор, і так, щоб заголовок було видно. `n` - скільки вікон уже відкрито.
    fn place(self, n: usize) -> Option<[i32; 3]> {
        let [x, y] = self.at?;
        let [l, t, r, b, main] = sys::area_at(x, y)?;
        // Розгорнуте на головному моніторі Windows ставить саме.
        if self.max { return (main == 0).then_some([l + 40, t + 40, 1]); }
        let shift = 32 * (n % 8) as i32;
        Some([(x + shift).clamp(l - 8, (r - 200).max(l)), (y + shift).clamp(t, (b - 120).max(t)), 0])
    }
}
/// Масштаб кнопок і літер у відсотках.
const ZOOMS: [u16; 9] = [70, 80, 90, 100, 110, 125, 150, 175, 200];
/// Наскільки зменшити кнопки в тісному вікні: не більш як на п'яту частину, кроками, щоб літери не мерехтіли. `wide` - ширина верхнього ряду.
fn snug(win: Vec2, wide: f32) -> f32 { ((win.x / wide).min(win.y / 525.0) * 20.0 + 0.001).floor().clamp(16.0, 20.0) / 20.0 }
/// Де стоять панелі, щоб вони не заходили одна на одну. Нижній ряд малюється останнім, тож беремо його з минулого кадру.
#[derive(Default)]
struct Places { low: Vec<Rect>, side: Option<Rect>, cube: Option<Rect>, menu: Option<Rect> }
impl Places {
    /// Верх нижніх панелей, які дістають до смуги `x`.
    fn floor(&self, x: std::ops::Range<f32>, bottom: f32) -> f32 { self.low.iter().filter(|r| r.left() < x.end + 8.0 && r.right() > x.start - 8.0).map(|r| r.top()).fold(bottom, f32::min) - 8.0 }
    /// Чи накриває це місце відкрите меню.
    fn under(&self, r: Option<Rect>) -> bool { self.menu.zip(r).is_some_and(|(m, r)| m.expand(4.0).intersects(r)) }
    /// Вільна смуга вгорі між панелями: ліворуч і праворуч.
    fn gap(&self, w: f32) -> (f32, f32) {
        let mut g = (10.0_f32, w - 10.0);
        for r in [self.side, self.cube, self.menu].into_iter().flatten().filter(|r| r.top() < 100.0) {
            if r.center().x < w * 0.5 { g.0 = g.0.max(r.right() + 8.0) } else { g.1 = g.1.min(r.left() - 8.0) }
        }
        g
    }
}
fn rgb(c: Color32) -> [f32; 3] { [c.r(), c.g(), c.b()].map(|v| v as f32 / 255.0) }

// ---------- фонове завантаження ----------

enum Msg {
    Loaded { gen: u64, path: PathBuf, res: Result<Model, String>, ms: u128 },
    Refined { gen: u64, i: usize, part: Option<Arc<Part>>, lines: Vec<[f32; 3]>, lod: [mesh::Lod; 2], chunks: Vec<mesh::Chunk>, outward: bool, stats: Stats, edges: bool },
    Folder { gen: u64, files: Vec<PathBuf> },
    Topo { gen: u64, i: usize, topo: Arc<Topo> },
    Open(PathBuf),
    Slicers(Vec<Slicer>, bool),
    Icon(PathBuf, Vec<u8>),
    Recent(Vec<(PathBuf, Option<recent::Shot>)>),
    Custom(PathBuf),
    /// Файл моделі змінила інша програма.
    Changed { gen: u64 },
    Note(String, bool),
    /// Android копіює вибраний файл; `None` - не вийшло.
    #[cfg(feature = "mobile")]
    Coming(Option<String>),
    /// Модель закрито: відеопам'ять можна звільнити.
    #[cfg(feature = "mobile")]
    Closed,
    Gpus((String, String)),
    Previews(i32, bool),
    /// Відповідь про нову версію; друге - чи питала сама людина.
    Update(Result<Option<update::Info>, &'static str>, bool),
    Fetching(f32),
    Fetched(Result<PathBuf, &'static str>),
}
static CTX: OnceLock<egui::Context> = OnceLock::new();
static GEN: AtomicU64 = AtomicU64::new(0);

/// Прочитана модель.
struct Model { parts: Vec<Arc<Part>>, skipped: usize, print: Print }
impl From<load::Loaded> for Model {
    fn from(l: load::Loaded) -> Self { Model { parts: l.parts.into_iter().map(Arc::new).collect(), skipped: l.skipped, print: l.print } }
}
/// Сусідні моделі теки, прочитані наперед: стрілки перемикають миттєво.
struct Ready { path: PathBuf, stamp: Stamp, model: Model }
type Stamp = (Option<std::time::SystemTime>, u64);
static READY: Mutex<Vec<Ready>> = Mutex::new(vec![]);
fn stamp(p: &Path) -> Stamp { std::fs::metadata(p).map(|m| (m.modified().ok(), m.len())).unwrap_or_default() }
fn take_ready(p: &Path) -> Option<Model> {
    let now = stamp(p);
    let mut r = READY.lock().ok()?;
    let i = r.iter().position(|x| x.path == p)?;
    let x = r.remove(i);
    (x.stamp == now).then_some(x.model)
}
/// Читаємо лише невеликі файли, щоб не займати пам'ять на слабких комп'ютерах.
fn prepare(files: &[PathBuf], cur: &Path, stale: impl Fn() -> bool) {
    const MAX_FILE: u64 = 25 << 20;
    const MAX_TRIS: usize = 1_500_000;
    let Some(at) = files.iter().position(|f| f == cur) else { return };
    let n = files.len();
    let near = [&files[(at + 1) % n], &files[(at + n - 1) % n]];
    if let Ok(mut r) = READY.lock() { r.retain(|x| near.contains(&&x.path)); }
    for p in near {
        if stale() || p == cur { return; }
        let now = stamp(p);
        if now.1 > MAX_FILE || READY.lock().is_ok_and(|r| r.iter().any(|x| x.path == *p && x.stamp == now)) { continue; }
        let Ok(Ok(l)) = std::panic::catch_unwind(|| mesh::background(|| load::load(p))) else { continue };
        if stale() || l.parts.iter().map(Part::tris).sum::<usize>() > MAX_TRIS { continue; }
        if let Ok(mut r) = READY.lock() { r.push(Ready { path: p.clone(), stamp: now, model: l.into() }); }
    }
}

fn post(tx: &Sender<Msg>, m: Msg) {
    let _ = tx.send(m);
    if let Some(c) = CTX.get() { c.request_repaint(); }
}

/// Скільки файлів читається одночасно. Гортання важких моделей інакше займало б усю пам'ять уже непотрібними.
static LOADS: AtomicUsize = AtomicUsize::new(0);
const MAX_LOADS: usize = 3;
struct Turn;
impl Turn {
    /// Чекає на чергу; `None`, якщо модель уже не потрібна.
    fn wait(stale: impl Fn() -> bool) -> Option<Turn> {
        loop {
            if stale() { return None; }
            if LOADS.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| (n < MAX_LOADS).then_some(n + 1)).is_ok() { return Some(Turn); }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
    }
}
impl Drop for Turn { fn drop(&mut self) { LOADS.fetch_sub(1, Ordering::SeqCst); } }

/// `note` - додати до останніх файлів: так, коли модель відкрила людина, а не стрілки.
fn start(tx: &Sender<Msg>, path: PathBuf, note: bool) {
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let tx = tx.clone();
    // Великий стек: деякі формати мають дуже глибоку вкладеність.
    let _ = std::thread::Builder::new().stack_size(128 << 20).spawn(move || {
        let stale = || GEN.load(Ordering::SeqCst) != gen;
        let Some(turn) = Turn::wait(stale) else { return };
        let t = Instant::now();
        let path = std::path::absolute(&path).unwrap_or(path);
        let seen = stamp(&path);
        let res = match take_ready(&path) {
            Some(r) => Ok(r),
            None => std::panic::catch_unwind(|| load::load(&path)).unwrap_or_else(|_| Err("Файл пошкоджений".into())).map(Model::from),
        };
        drop(turn);
        if stale() { return; }
        let parts = res.as_ref().map(|r| r.parts.clone()).unwrap_or_default();
        post(&tx, Msg::Loaded { gen, path: path.clone(), res, ms: t.elapsed().as_millis() });
        let mut files: Vec<PathBuf> = path.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten()
            .map(|e| e.path()).filter(|p| { let e = load::ext(p); formats::all().any(|a| a == e) && p.is_file() }).collect();
        files.sort_by_cached_key(|p| natural(&fname(p)));
        post(&tx, Msg::Folder { gen, files: files.clone() });
        let note = note && !parts.is_empty() && !stale() && recent::remember(&path);
        #[cfg(feature = "mobile")]
        droid::tidy(&path);
        // Сітка для прев'ю - та сама, що вже на екрані: зайвої пам'яті не треба.
        let mut done = vec![];
        // Багато дрібних тіл разом теж важкі, тож спрощуємо їх відносно всієї сцени.
        let scene = mesh::Scene::of(&parts);
        for (i, p) in parts.into_iter().enumerate() {
            if stale() { return; }
            let a = mesh::background(|| mesh::analyze_in(&p, scene));
            let part = a.welded.map(|(pos, idx, vcol)| Arc::new(Part { name: p.name.clone(), color: p.color, hidden: p.hidden, pos, idx, vcol, uv: vec![], tex: None, base: p.base.clone(), role: p.role, plate: p.plate, slot: p.slot, mapped: p.mapped }));
            if note { done.push(part.clone().unwrap_or_else(|| p.clone())); }
            drop(p);
            post(&tx, Msg::Refined { gen, i, part, lines: a.lines, lod: a.lod, chunks: a.chunks, outward: a.outward, stats: a.stats, edges: a.edges_known });
        }
        if note && !stale() { let _ = std::panic::catch_unwind(|| recent::picture(&path, &done)); }
        drop(done);
        prepare(&files, &path, stale);
        // Далі стежимо, чи не зберегла файл інша програма. Чекаємо, поки вона допише.
        let mut fresh = None;
        loop {
            std::thread::sleep(std::time::Duration::from_millis(700));
            if stale() { return; }
            let now = stamp(&path);
            if now == seen || now == Stamp::default() { fresh = None; continue; }
            if fresh == Some(now) { post(&tx, Msg::Changed { gen }); return; }
            fresh = Some(now);
        }
    });
}
fn fname(p: &Path) -> String { p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() }
/// «деталь2» іде перед «деталь10».
fn natural(s: &str) -> Vec<(u64, String)> {
    let mut out = vec![];
    let mut it = s.to_lowercase().chars().collect::<Vec<_>>().into_iter().peekable();
    while it.peek().is_some() {
        let (mut n, mut t) = (0u64, String::new());
        while let Some(d) = it.next_if(|c| !c.is_ascii_digit()) { t.push(d); }
        while let Some(d) = it.next_if(|c| c.is_ascii_digit()) { n = n.saturating_mul(10).saturating_add(d as u64 - 48); }
        out.push((n, t));
    }
    // Спершу текст, потім число.
    let mut k: Vec<(u64, String)> = vec![];
    for (n, t) in out { k.push((0, t)); k.push((n, String::new())); }
    k
}
fn pick_file(tx: &Sender<Msg>, dir: Option<PathBuf>) {
    let tx = tx.clone();
    std::thread::spawn(move || {
        let mut d = rfd::FileDialog::new().add_filter(tr("Усі 3D-моделі"), &formats::all().collect::<Vec<_>>()).set_title(tr("Відкрити модель"));
        for (name, _, ext) in formats::GROUPS { d = d.add_filter(tr(name), ext); }
        if let Some(p) = dir { d = d.set_directory(p); }
        if let Some(p) = d.pick_file() { post(&tx, Msg::Open(p)); }
    });
}

// ---------- програма ----------

struct Item { part: Arc<Part>, visible: bool, bounds: mesh::Bounds, tris: usize, slots: u32, stats: Option<Stats>, edges: bool }
struct Doc { path: PathBuf, items: Vec<Item>, ms: u128, skipped: usize, print: Print, /// Філаменти звичайних тіл, біт на номер.
    used: u32, /// У проєкті є столи, але частина тіл лежить поза ними.
    loose: bool, lo: Vec3, hi: Vec3, /// Низ усього, що намальовано, разом із прозорим: там лежить сітка.
    floor: f32 }
#[derive(Clone, Copy)]
struct Section { axis: usize, t: f32, flip: bool }

/// Елемент, вибраний лінійкою: номер тіла та елемент у його координатах.
#[derive(Clone)]
struct Pick { part: usize, f: Feature }

/// Що лишається на місці, коли та сама модель перечитується.
struct Keep { path: PathBuf, cam: Camera, section: Option<Section>, y_up: bool, visible: Vec<bool>, view: Show, size: f32, auto: bool }

struct App {
    rx: Receiver<Msg>, tx: Sender<Msg>,
    ren: Arc<Mutex<Renderer>>,
    doc: Option<Doc>, error: Option<(String, String)>, loading: Option<String>,
    files: Vec<PathBuf>, current: Option<PathBuf>,
    cam: Camera, anim: Option<(Camera, Camera, f64)>,
    mode: Mode, theme: Theme, gray: bool, grid: bool, y_up: bool, /// Відкривати лише модель: панелі з'являються, коли курсор біля краю.
    clean: bool, /// Ліва кнопка пересуває, права обертає.
    swap: bool, panel: bool,
    section: Option<Section>, measuring: bool, full: bool,
    topo: HashMap<usize, Arc<Topo>>, topo_asked: HashSet<usize>,
    hover: Option<Pick>, sel: Vec<Pick>, marks: Arc<gl::Marks>, slow_pick: bool, last_mouse: (Option<Pos2>, Option<Camera>),
    apps: Vec<Slicer>, hidden: Vec<PathBuf>, last_app: PathBuf, fav: PathBuf, app_icons: HashMap<PathBuf, egui::TextureHandle>, menu: Menu, show_hidden: bool, scanning: bool, toast: Option<(String, bool, Instant)>,
    fit_next: bool, aspect: f32,
    /// Довкола чого обертати: 0 - те, на що дивляться, 1 - середина моделі, 2 - точка під курсором чи пальцем.
    pivot: u8, /// Центр, поставлений вручну.
    pin: Option<Vec3>, /// Центр ставлять вручну просто зараз.
    placing: bool, /// Куди клацнули, ставлячи центр: чекаємо, поки знайдуться кути й отвори.
    aim: Option<(usize, usize, Vec3, f32)>, /// Куди став би центр, якби клацнули зараз.
    ghost: Option<Vec3>, /// Центр, довкола якого обертають просто зараз.
    spin: Option<Vec3>,
    keep: Option<Keep>, frame: Option<(Frame, (i32, i32))>, shot: Option<(Shot, bool)>,
    quality: u8, gpus: Option<(String, String)>, gpus_asked: bool, gpu: u8, gpu_start: u8,
    previews: Previews, previews_asked: bool, repaired: bool,
    upd: update::State, fresh: Option<update::Info>, auto: bool, others: (usize, Option<Instant>),
    win: Win, win_checked: bool, win_seen: (Win, f64), win_saved: Win, zoom: u16, regrow: bool, base: f32, at: Places, crash: Option<String>,
    view: Show, recent: Vec<(PathBuf, Option<egui::TextureHandle>)>, recent_view: recent::View,
    #[cfg(feature = "mobile")]
    phone: phone::State,
    #[cfg(feature = "mobile")]
    gl: Option<Arc<eframe::glow::Context>>,
}

/// Наскільки далеко від моделі можна клацнути, щоб центр усе одно став на її край; пікселі.
const NEAR: f32 = 10.0;
const SURFACE: &str = "Центр: точка на поверхні";
/// Кольори осей X, Y, Z, такі самі, як біля куба видів.
const AXES: [Color32; 3] = [c3(240, 98, 84), c3(134, 200, 92), c3(104, 168, 240)];

impl App {
    /// Запам'ятовує розмір і місце вікна; на весь екран (F11) і згорнуте не рахуються.
    fn watch_window(&mut self, ctx: &egui::Context) {
        // На iPhone кадри дає сама система (`ios/shim`).
        #[cfg(not(feature = "ios"))]
        {
            // Повна частота монітора потрібна, лише коли модель крутять, наближають або вона їде до нового вигляду.
            let busy = self.anim.is_some() || ctx.input(|i| i.pointer.any_down() || i.smooth_scroll_delta != Vec2::ZERO || i.zoom_delta() != 1.0);
            eframe::HOVER.store(!busy, std::sync::atomic::Ordering::Relaxed);
        }
        let v = ctx.input(|i| i.viewport().clone());
        let (Some(r), Some(screen)) = (v.inner_rect, v.monitor_size) else { return };
        if v.minimized == Some(true) || screen.x < 1.0 { return; }
        let z = ctx.zoom_factor();
        if self.full || v.fullscreen == Some(true) { return self.scale(ctx, screen * z, r.size(), true); }
        let max = v.maximized == Some(true);
        // У Linux сховане вікно не розгортається: просимо ще раз, коли його вже видно.
        if cfg!(target_os = "linux") && self.win.max && !max && !self.win_checked {
            self.win_checked = true;
            return ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
        self.scale(ctx, screen * z, r.size(), max);
        self.win.max = max;
        let at = v.outer_rect.map(|o| (o.min.to_vec2() * ctx.pixels_per_point()).round()).map(|p| [p.x as i32, p.y as i32]).filter(|p| p.iter().all(|v| v.abs() < 30_000));
        if max {
            // Розгорнули на іншому моніторі: наступного разу відкриємо там само.
            if let Some([x, y]) = at { if let Some(a) = sys::area_at(x + 60, y + 60).filter(|a| self.win.at.is_none_or(|w| sys::area_at(w[0], w[1]) != Some(*a))) { self.win.at = Some([a[0] + 60, a[1] + 60]); } }
        } else {
            if !self.win_checked {
                self.win_checked = true;
                // Минулого разу екран міг бути більший.
                let fit = Win::fit(r.size() * z, screen * z) / z;
                if fit.x + 1.0 < r.width() || fit.y + 1.0 < r.height() {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(fit));
                    if self.win.at.is_none() { ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(((screen - fit - vec2(16.0, 88.0)) * 0.5).max(Vec2::ZERO).to_pos2())); }
                    return;
                }
            }
            // Під час виходу з повного екрана вікно ще мить велике.
            if r.width() < screen.x || r.height() < screen.y { self.win.size = (r.size() * z).max(Win::MIN); self.win.at = at; }
        }
        // Пишемо, коли край відпустили, а не під час закриття: програму можуть закрити й без нас.
        let now = ctx.input(|i| i.time);
        if self.win_seen.0 != self.win { self.win_seen = (self.win, now); }
        if self.win_saved == self.win { return; }
        let left = 0.7 - (now - self.win_seen.1);
        if left > 0.0 { ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)); } else { self.win_saved = self.win; save_setting("window", &self.win.text()); }
    }
    /// Масштаб: вибраний людиною, але не більший, ніж уміщується на екрані. `screen` - у точках без масштабу.
    fn scale(&mut self, ctx: &egui::Context, screen: Vec2, now: Vec2, max: bool) {
        let base = (self.zoom as f32 / 100.0).min(Win::roof(screen));
        if (self.base - base).abs() > 0.001 { (self.base, self.regrow) = (base, true); }
        // У тісному вікні все трохи менше, щоб панелі не торкалися одна одної.
        let z = base * snug(ctx.content_rect().size() * ctx.zoom_factor() / base, self.span(ctx).1 + 124.0);
        if (ctx.zoom_factor() - z).abs() > 0.001 { ctx.set_zoom_factor(z); ctx.request_repaint(); return; }
        // Найменше вікно в точках те саме, а в пікселях уже інше.
        if max || !std::mem::take(&mut self.regrow) { return; }
        let least = Win::MIN * base / z;
        ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(least));
        if now.x < least.x || now.y < least.y { ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(now.max(least))); }
    }
    /// На крок більше чи менше; 0 - звичайний.
    pub fn zoom_by(&mut self, d: i32) {
        let at = ZOOMS.iter().position(|z| *z >= self.zoom).unwrap_or(3) as i32;
        self.zoom = if d == 0 { 100 } else { ZOOMS[(at + d).clamp(0, ZOOMS.len() as i32 - 1) as usize] };
        save_setting("zoom", &self.zoom.to_string());
    }
    fn new(cc: &eframe::CreationContext<'_>, tx: Sender<Msg>, rx: Receiver<Msg>, loading: Option<String>) -> Result<Self, String> {
        let _ = CTX.set(cc.egui_ctx.clone());
        let mut f = egui::FontDefinitions::empty();
        f.font_data.insert("r".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/ui-400.ttf"))));
        f.font_data.insert("b".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/ui-600.ttf"))));
        f.families.insert(FontFamily::Proportional, vec!["r".into()]);
        f.families.insert(FontFamily::Monospace, vec!["r".into()]);
        f.families.insert(FontFamily::Name("b".into()), vec!["b".into()]);
        cc.egui_ctx.set_fonts(f);
        let gl = cc.gl.as_ref().ok_or(tr("OpenGL недоступний"))?;
        let gpu = sys::gpu();
        let mut app = App {
            ren: Arc::new(Mutex::new(Renderer::new(gl)?)), rx, tx,
            doc: None, error: None, loading, files: vec![], current: None,
            cam: Camera { ortho: setting("proj") == "ortho", ..Camera::new() }, anim: None, mode: Mode::Edges, theme: Theme::load(), gray: false, grid: setting("grid") != "off", y_up: false, clean: setting("open") == "clean", swap: setting("mouse") == "swap", panel: true,
            section: None, measuring: false, full: false, topo: HashMap::new(), topo_asked: HashSet::new(),
            hover: None, sel: vec![], marks: Arc::new(gl::Marks { id: 0, hover: vec![], sel: vec![] }), slow_pick: false, last_mouse: (None, None), apps: vec![], hidden: path_list("apps-hidden"), last_app: PathBuf::from(setting("slicer")), fav: PathBuf::from(setting("favorite")), app_icons: HashMap::new(), menu: Menu::None, show_hidden: false, scanning: false, toast: None, fit_next: false, aspect: 1.5,
            keep: None, frame: None, shot: None,
            pivot: setting("pivot").parse().ok().filter(|p| *p < 3).unwrap_or(0), pin: None, placing: false, aim: None, ghost: None, spin: None,
            quality: setting("quality").parse().ok().filter(|q| *q < 3).unwrap_or(1), gpus: None, gpus_asked: false, gpu, gpu_start: gpu,
            previews: Previews::Unknown, previews_asked: false, repaired: sys::repaired(),
            upd: update::State::Idle, fresh: None, auto: setting("updates") != "off", others: (0, None),
            win: Win::load(), win_checked: false, win_seen: (Win::load(), 0.0), win_saved: Win::load(),
            zoom: setting("zoom").parse().ok().filter(|z| ZOOMS.contains(z)).unwrap_or(100), regrow: false, base: 1.0, at: Places::default(), crash: help::crashed(),
            view: Show::ALL, recent: vec![], recent_view: recent::View::load(),
            #[cfg(feature = "mobile")]
            phone: phone::State::new(),
            #[cfg(feature = "mobile")]
            gl: None,
        };
        // Стартовий екран буде, лише коли програму відкрито без файлу.
        if app.loading.is_none() && app.recent_view != recent::View::Off {
            let tx = app.tx.clone();
            std::thread::spawn(move || post(&tx, Msg::Recent(recent::read())));
        }
        app.style(&cc.egui_ctx);
        app.ren.lock().unwrap().set_quality(app.quality);
        // Слайсери, прев'ю у Провіднику та оновлення - лише для комп'ютера.
        if cfg!(feature = "mobile") { return Ok(app); }
        // Масштаб міняємо й запам'ятовуємо самі: від нього залежить найменше вікно.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // Одразу, до першого кадру: інакше все готується двічі. Точно за монітором його уточнить `scale`.
        if !app.win.max {
            let base = app.zoom as f32 / 100.0;
            let z = base * snug(app.win.size / base, app.span(&cc.egui_ctx).1 + 124.0);
            // Не `set_zoom_factor`: він діє лише з другого кадру.
            cc.egui_ctx.options_mut(|o| o.zoom_factor = z);
        }
        if news::pending() { app.menu = Menu::News; }
        if app.crash.is_some() { app.menu = Menu::Crash; }
        find_apps(&app.tx, false);
        app.previews_at_start();
        app.updates_at_start();
        Ok(app)
    }
    fn light(&self) -> bool { self.theme == Theme::Light }
    fn pal(&self) -> &'static Pal { match self.theme { Theme::Dark => &DARK, Theme::Night => &NIGHT, Theme::Light => &LIGHT } }
    fn style(&self, ctx: &egui::Context) {
        let p = self.pal();
        let mut v = if self.light() { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.override_text_color = Some(p.text);
        v.window_fill = p.panel;
        v.panel_fill = p.bg;
        v.window_stroke = Stroke::new(1.0_f32, p.border);
        v.popup_shadow = egui::Shadow::NONE;
        v.selection.bg_fill = p.accent;
        v.slider_trailing_fill = true;
        v.extreme_bg_color = p.hover;
        v.widgets.inactive.bg_fill = p.border;
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
        // Тема не залежить від налаштувань Windows.
        ctx.set_theme(if self.light() { egui::Theme::Light } else { egui::Theme::Dark });
        ctx.all_styles_mut(|s| {
            s.visuals = v.clone();
            s.interaction.selectable_labels = false;
            s.interaction.tooltip_delay = 0.35;
            s.animation_time = 0.0;
            for (_, f) in s.text_styles.iter_mut() { f.size = if cfg!(feature = "mobile") { 14.0 } else { 13.0 }; }
        });
        #[cfg(feature = "mobile")]
        droid::bars(self.light());
        ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if self.light() { egui::SystemTheme::Light } else { egui::SystemTheme::Dark }));
    }
    fn open(&mut self, ctx: &egui::Context, p: PathBuf, note: bool) {
        self.keep = None;
        #[cfg(feature = "mobile")]
        { self.phone.opening = note; }
        self.loading = Some(fname(&p));
        self.current = Some(p.clone());
        start(&self.tx, p, note);
        ctx.request_repaint();
    }
    /// Перечитує ту саму модель, не збиваючи вигляду. `auto` - файл змінила інша програма.
    fn reload(&mut self, ctx: &egui::Context, auto: bool) {
        let Some(p) = self.current.clone() else { return };
        let keep = self.doc.as_ref().filter(|d| d.path == p).map(|d| Keep { path: p.clone(), cam: self.cam, section: self.section, y_up: self.y_up, visible: d.items.iter().map(|i| i.visible).collect(), view: self.view, size: self.radius(), auto });
        self.open(ctx, p, false);
        if keep.is_some() && auto { self.loading = None; }
        self.keep = keep;
    }
    fn step(&mut self, ctx: &egui::Context, d: isize) {
        let n = self.files.len() as isize;
        if n < 2 { return; }
        let at = self.files.iter().position(|f| Some(f) == self.current.as_ref()).unwrap_or(0) as isize;
        let p = self.files[(at + d).rem_euclid(n) as usize].clone();
        self.open(ctx, p, false);
    }
    fn messages(&mut self, ctx: &egui::Context, gl: &eframe::glow::Context) {
        // Сотні готових тіл не мають зупиняти вікно: решту заберемо в наступному кадрі.
        let began = Instant::now();
        loop {
            if began.elapsed().as_millis() > 12 { ctx.request_repaint(); break; }
            let Ok(m) = self.rx.try_recv() else { break };
            let now = GEN.load(Ordering::SeqCst);
            match m {
                #[cfg(feature = "mobile")]
                Msg::Open(_) if std::mem::take(&mut self.phone.cancel) => {}
                Msg::Open(p) => {
                    #[cfg(feature = "mobile")]
                    { self.phone.copying = false; }
                    self.open(ctx, p, true)
                }
                Msg::Recent(v) => self.recent = v.into_iter().map(|(p, s)| (p, s.map(|s| ctx.load_texture("recent", egui::ColorImage::from_rgba_unmultiplied(s.size, &s.px), egui::TextureOptions::LINEAR)))).collect(),
                Msg::Slicers(list, asked) => {
                    self.scanning = false;
                    if asked {
                        let new = list.iter().filter(|a| !self.apps.iter().any(|b| b.exe == a.exe)).count();
                        let text = if new > 0 { tf("Знайдено нових програм: {}", &[&new]) } else { tr(if list.is_empty() { "Слайсерів не знайдено" } else { "Нових програм немає" }).into() };
                        self.toast = Some((text, false, Instant::now()));
                    }
                    self.apps = list;
                }
                Msg::Icon(p, px) => { self.app_icons.insert(p, ctx.load_texture("app", egui::ColorImage::from_rgba_unmultiplied([32, 32], &px), egui::TextureOptions::LINEAR)); }
                Msg::Custom(exe) => {
                    self.hidden.retain(|h| *h != exe);
                    save_paths("apps-hidden", &self.hidden);
                    if !self.apps.iter().any(|s| s.exe == exe) {
                        let mut own = path_list("apps");
                        own.push(exe.clone());
                        save_paths("apps", &own);
                        self.apps.push(Slicer::custom(exe.clone()));
                        if let Some(i) = slicer::icon(&exe) { post(&self.tx, Msg::Icon(exe, i)); }
                    }
                    self.menu = Menu::Apps;
                }
                Msg::Changed { gen } if gen == now => self.reload(ctx, true),
                Msg::Note(t, bad) => self.say(t, bad),
                #[cfg(feature = "mobile")]
                Msg::Coming(n) => { (self.phone.cancel, self.phone.copying) = (false, n.is_some()); self.error = None; self.loading = n; }
                #[cfg(feature = "mobile")]
                Msg::Closed => if self.doc.is_none() { let _ = self.ren.lock().unwrap().set(gl, &[]); },
                Msg::Gpus(g) => self.gpus = Some(g),
                Msg::Previews(c, asked) => self.previews_answer(c, asked),
                Msg::Update(r, asked) => self.update_answer(r, asked),
                Msg::Fetching(t) => self.upd = update::State::Loading(t),
                Msg::Fetched(r) => self.update_ready(ctx, r),
                Msg::Loaded { gen, path, res, ms } if gen == now => {
                    sys::trim();
                    self.loading = None;
                    let keep = self.keep.take().filter(|k| k.path == path);
                    if let (Some(Keep { auto: true, .. }), Err(e)) = (&keep, &res) {
                        // Файл ще не дописано або зіпсовано: показуємо попередню модель і чекаємо на нову зміну.
                        self.say(msg(e), true);
                        // Відповіді для попереднього читання вже не прийдуть: лінійка має попросити їх знову.
                        self.topo_asked.retain(|i| self.topo.contains_key(i));
                        continue;
                    }
                    self.clear_marks();
                    self.topo.clear();
                    self.topo_asked.clear();
                    self.section = None;
                    self.y_up = false;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Title(format!("{} - Shybka", fname(&path))));
                    self.current = Some(path.clone());
                    if matches!(self.menu, Menu::Fils | Menu::Plates) { self.menu = Menu::None; }
                    self.view = Show::ALL;
                    self.recent = vec![];
                    let res = res.and_then(|m| {
                        self.ren.lock().unwrap().set(gl, &m.parts).map_err(|e| tf("Відеокарта не прийняла модель: {}", &[&e]))?;
                        Ok(m)
                    });
                    match res {
                        Ok(Model { parts, skipped, print }) => {
                            self.error = None;
                            let mut items: Vec<Item> = parts.into_iter().map(|p| Item { visible: !p.hidden || p.role != Role::Normal, bounds: mesh::bounds(&p), tris: p.solid().tris(), slots: slicebar::slots(&p), part: p, stats: None, edges: true }).collect();
                            if items.iter().all(|i| !i.visible || i.part.role != Role::Normal) { items.iter_mut().for_each(|i| i.visible = true); }
                            if let Some(k) = keep.as_ref().filter(|k| k.visible.len() == items.len()) { for (i, v) in items.iter_mut().zip(&k.visible) { i.visible = *v; } }
                            let loose = !print.plates.is_empty() && items.iter().any(|i| i.part.role == Role::Normal && i.part.plate == 0);
                            if let Some(k) = &keep {
                                self.y_up = k.y_up;
                                self.view = k.view;
                                if !(print.plates.iter().any(|p| p.0 == self.view.plate) || self.view.plate == slicebar::OFF && loose) { self.view.plate = 0; }
                            }
                            let used = items.iter().filter(|i| i.part.role == Role::Normal).fold(0, |s, i| s | i.slots);
                            self.doc = Some(Doc { path, items, ms, skipped, print, used, loose, lo: Vec3::ZERO, hi: Vec3::ZERO, floor: 0.0 });
                            self.rebound();
                            (self.cam.yaw, self.cam.pitch) = camera::HOME;
                            self.anim = None;
                            self.fit_next = true;
                            if keep.is_none() { self.pin = None; }
                            (self.placing, self.aim, self.ghost, self.spin) = (false, None, None, None);
                            if let Some(k) = keep {
                                self.section = k.section;
                                // Модель стала зовсім іншою за розміром: старий ракурс її не покаже.
                                if (0.4..2.5).contains(&(self.radius() / k.size)) { (self.cam, self.fit_next) = (k.cam, false); }
                                if k.auto { self.say(tr("Модель оновлено").into(), false); }
                            }
                        }
                        Err(e) => {
                            self.doc = None;
                            self.ren.lock().unwrap().clear(gl);
                            self.error = Some((fname(&path), e));
                        }
                    }
                }
                Msg::Refined { gen, i, part, lines, lod, chunks, outward, stats, edges } if gen == now => {
                    self.ren.lock().unwrap().refine(gl, i, part.as_deref(), &lines, &lod, chunks, outward);
                    if let Some(it) = self.doc.as_mut().and_then(|d| d.items.get_mut(i)) {
                        it.stats = Some(stats);
                        it.edges = edges;
                        if let Some(p) = part { it.part = p; }
                    }
                }
                Msg::Topo { gen, i, topo } if gen == now => { self.topo.insert(i, topo); self.last_mouse = (None, None); }
                Msg::Folder { gen, files } if gen == now => self.files = files,
                _ => {}
            }
        }
    }
    fn model(&self) -> Mat4 { if self.y_up { Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2) } else { Mat4::IDENTITY } }
    /// Межі видимих тіл з урахуванням орієнтації.
    fn rebound(&mut self) {
        let m = self.model();
        let view = self.view;
        let Some(d) = &mut self.doc else { return };
        let any = d.items.iter().any(|i| view.body(i));
        let (mut lo, mut hi) = (Vec3::INFINITY, Vec3::NEG_INFINITY);
        for i in d.items.iter().filter(|i| view.body(i) || !any && i.part.role == Role::Normal) {
            let (a, b) = (m.transform_point3(i.bounds.0), m.transform_point3(i.bounds.1));
            lo = lo.min(a).min(b);
            hi = hi.max(a).max(b);
        }
        (d.lo, d.hi) = (lo, hi);
        d.floor = d.items.iter().filter(|i| view.faded(i)).map(|i| m.transform_point3(i.bounds.0).z.min(m.transform_point3(i.bounds.1).z)).fold(lo.z, f32::min);
        self.keep_pin();
    }
    fn radius(&self) -> f32 { self.doc.as_ref().map_or(100.0, |d| ((d.hi - d.lo).length() * 0.5).max(1e-3)) }
    fn go(&mut self, ctx: &egui::Context, to: Camera) {
        #[cfg(feature = "mobile")]
        { self.phone.fresh = true; }
        self.anim = Some((self.cam, to, ctx.input(|i| i.time)));
        ctx.request_repaint();
    }
    fn fitted(&self, yaw: f32, pitch: f32) -> Camera {
        let mut c = Camera { yaw, pitch, ..self.cam };
        if let Some(d) = &self.doc { c.fit(self.middle(), &self.outline(d), self.aspect, self.room()); }
        c
    }
    fn middle(&self) -> Vec3 { self.doc.as_ref().map_or(Vec3::ZERO, |d| (d.lo + d.hi) * 0.5) }
    /// Точки видимих тіл для рамки. З важкої моделі досить частини, а крайні за осями беремо завжди.
    fn outline(&self, d: &Doc) -> Vec<Vec3> {
        let m = self.model();
        let any = d.items.iter().any(|i| self.view.body(i));
        let parts = || d.items.iter().filter(|i| if any { self.view.body(i) } else { i.part.role == Role::Normal });
        let step = (parts().map(|i| i.part.pos.len()).sum::<usize>() / 20_000).max(1);
        let mut out = vec![];
        for i in parts() {
            let pos = &i.part.pos;
            out.extend(pos.iter().step_by(step).map(|p| m.transform_point3(Vec3::from(*p))));
            if step > 1 {
                let mut ends = [[f32::MAX; 4], [f32::MIN; 4]].map(|e| [e; 3]);
                for p in pos { for a in 0..3 {
                    if p[a] < ends[0][a][0] { ends[0][a] = [p[a], p[0], p[1], p[2]]; }
                    if p[a] > ends[1][a][0] { ends[1][a] = [p[a], p[0], p[1], p[2]]; }
                } }
                out.extend(ends.iter().flatten().filter(|e| e[0].abs() < f32::MAX).map(|e| m.transform_point3(Vec3::new(e[1], e[2], e[3]))));
            }
        }
        out
    }
    /// Яку частку половини екрана може зайняти модель: ліворуч, праворуч, унизу, вгорі.
    fn room(&self) -> [f32; 4] {
        #[cfg(feature = "mobile")]
        return self.phone_room();
        #[allow(unreachable_code)]
        [0.84, 0.84, 0.78, 0.78]
    }
    /// Показує всю модель.
    fn show_all(&mut self, ctx: &egui::Context) { let t = self.fitted(self.cam.yaw, self.cam.pitch); self.go(ctx, t); }
    /// Вибирає центр обертання, коли починають тягнути.
    fn start_spin(&mut self, x: f32, y: f32, rect: Rect) {
        let (mid, h) = (self.middle(), rect.height());
        let hit = |s: &Self, x, y| s.pick(x, y, h).map(|p| p.2);
        let p = match (self.pin, self.pivot) {
            (Some(p), _) => p,
            (_, 1) => mid,
            (_, 2) => hit(self, x, y).unwrap_or(mid),
            // Звичайно крутимо довкола того, на що дивляться: переносити ціль не треба.
            _ => { self.spin = Some(self.cam.heart()); return; }
        };
        self.cam.depth_to(p);
        self.spin = Some(p);
    }
    /// Подвійне клацання: наблизити це місце, а якщо вже наближено або клацнули повз модель - показати її всю.
    fn zoom_tap(&mut self, ctx: &egui::Context, x: f32, y: f32, h: f32) {
        let full = self.fitted(self.cam.yaw, self.cam.pitch).dist;
        let Some((_, _, q)) = self.pick(x, y, h).filter(|_| self.cam.dist > full * 0.6) else { return self.show_all(ctx) };
        let t = Camera { target: q, dist: full * 0.38, spot: [0.0; 2], ..self.cam };
        self.go(ctx, t);
        #[cfg(feature = "mobile")]
        { self.phone.fresh = false; }
    }
    /// Режим, у якому центр обертання ставлять вручну: видно сітки, діють повзунки та клацання по моделі.
    fn place(&mut self, on: bool) {
        if on == self.placing { return; }
        self.placing = on;
        (self.aim, self.ghost, self.last_mouse) = (None, None, (None, None));
        if on { self.measuring = false; self.clear_marks(); self.pin.get_or_insert(self.middle()); }
        else if self.pin.is_some_and(|p| p.distance(self.middle()) < self.radius() * 1e-4) { self.pin = None; }
    }
    fn reset_pivot(&mut self) { self.set_pivot(0); self.placing = false; (self.aim, self.ghost) = (None, None); }
    /// Куди вказали: тіло, трикутник, точка й чи це зріз. Якщо промінь пройшов зовсім поруч із моделлю, беремо найближчий край.
    fn spot(&self, x: f32, y: f32, h: f32, reach: f32) -> Option<(usize, usize, Vec3, bool)> {
        let t0 = Instant::now();
        if let Some(p) = self.pick(x, y, h) { return Some(self.on_cut(x, y, h, p)); }
        // На дуже важкій моделі шукаємо рідше, щоб не було паузи.
        let (rings, dirs) = if t0.elapsed().as_millis() > 25 { (1, 4) } else { (3, 12) };
        for r in 1..=rings { for k in 0..dirs {
            // Пошук не має зупиняти рух: краще трохи промахнутися, ніж завмерти.
            if t0.elapsed().as_millis() > 45 { return None; }
            let (s, c) = (std::f32::consts::TAU * k as f32 / dirs as f32).sin_cos();
            let q = reach * r as f32 / rings as f32;
            let (u, v) = (x + c * q, y + s * q);
            if let Some(p) = self.pick(u, v, h) { return Some(self.on_cut(u, v, h, p)); }
        } }
        None
    }
    /// Суцільний зріз намальовано заливкою, трикутників там немає. Якщо перше влучання - стінка зсередини, вказали саме на зріз.
    fn on_cut(&self, x: f32, y: f32, h: f32, (i, t, p): (usize, usize, Vec3)) -> (usize, usize, Vec3, bool) {
        let flat = || {
            let (cut, it) = (self.cut()?, self.doc.as_ref()?.items.get(i)?);
            let (o, dir) = self.cam.ray(x, y, h, self.radius());
            let n = cut.truncate();
            let k = (cut.w - n.dot(o)) / n.dot(dir);
            let [a, b, c] = it.part.solid().tri(t).map(|v| self.model().transform_point3(v));
            (n.dot(dir) < 0.0 && k > 0.0 && k < (p - o).dot(dir) && (b - a).cross(c - a).dot(dir) > 0.0).then(|| o + dir * k)
        };
        match flat() { Some(q) => (i, t, q, true), None => (i, t, p, false) }
    }
    /// До чого прилипне центр: кут, середина отвору чи кола. `None` - ще рахуємо сусідство граней.
    fn snap(&mut self, i: usize, t: usize, hit: Vec3, tol: f32) -> Option<(Vec3, &'static str)> {
        let topo = self.topo_of(i)?;
        let m = self.model();
        let f = topo.feature(t, m.inverse().transform_point3(hit).as_dvec3(), tol as f64, false);
        let name = match f.kind { Kind::Point(_) => "Центр: кут", Kind::Circle { .. } => "Центр: середина кола", Kind::Cylinder { .. } => if f.name == "Отвір" { "Центр: середина отвору" } else { "Центр: вісь циліндра" }, _ => SURFACE };
        Some(f.middle().map_or((hit, SURFACE), |q| (m.transform_point3(q.as_vec3()), name)))
    }
    /// Ставить центр туди, куди клацнули. Точка на поверхні з'являється одразу, а до кута чи отвору прилипає, щойно їх знайдено.
    fn aim_at(&mut self, x: f32, y: f32, h: f32, reach: f32, free: bool) {
        self.aim = None;
        let Some((i, t, hit, cut)) = self.spot(x, y, h, reach) else { return self.say(tr("Повз модель. Клацніть по ній").into(), false) };
        self.pin = Some(hit);
        self.keep_pin();
        if free || cut { return self.say(tr(SURFACE).into(), false); }
        self.aim = Some((i, t, hit, self.cam.mm_per_px(h) * reach * 0.8));
        self.aim_snap();
        if self.aim.is_some() { self.say(tr(SURFACE).into(), false); }
    }
    fn aim_snap(&mut self) {
        let Some((i, t, hit, tol)) = self.aim else { return };
        let Some((q, name)) = self.snap(i, t, hit, tol) else { return };
        self.aim = None;
        self.pin = Some(q);
        self.keep_pin();
        self.say(tr(name).into(), false);
    }
    /// Поки курсор водять по моделі, показуємо, куди стане центр.
    fn aim_hover(&mut self, p: Option<Pos2>, rect: Rect, busy: bool) {
        let Some(p) = p.filter(|_| !busy) else { self.ghost = None; return };
        if self.last_mouse == (Some(p), Some(self.cam)) { return; }
        self.last_mouse = (Some(p), Some(self.cam));
        self.ghost = None;
        if self.slow_pick { return; }
        let (t0, h) = (Instant::now(), rect.height());
        if let Some((i, t, hit, cut)) = self.spot(p.x - rect.center().x, rect.center().y - p.y, h, NEAR) {
            self.ghost = if cut { Some(hit) } else { self.snap(i, t, hit, self.cam.mm_per_px(h) * NEAR * 0.8).map(|s| s.0).or(Some(hit)) };
        }
        self.slow_pick = t0.elapsed().as_millis() > 60;
    }
    /// Поставлений центр не виходить за габарити видимої моделі.
    fn keep_pin(&mut self) {
        if let (Some(p), Some(d)) = (&mut self.pin, &self.doc) { if d.lo.cmple(d.hi).all() { *p = p.clamp(d.lo, d.hi); } }
    }
    /// Повзунки X, Y, Z з відстанню від краю моделі.
    fn place_rows(&mut self, ui: &mut egui::Ui, w: f32, h: f32) {
        let (Some(mut q), Some(d)) = (self.pin, &self.doc) else { return };
        let p = self.pal();
        for a in 0..3 {
            ui.horizontal(|ui| {
                ui.spacing_mut().interact_size.y = h;
                let (r, _) = ui.allocate_exact_size(vec2(16.0, h), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, ["X", "Y", "Z"][a], FontId::new(14.0, FontFamily::Name("b".into())), AXES[a]);
                ui.spacing_mut().slider_width = w - 16.0 - 88.0;
                let s = (d.hi[a] - d.lo[a]).max(1e-6);
                let mut t = (q[a] - d.lo[a]) / s;
                let step = if h > 30.0 { egui::style::HandleShape::Circle } else { ui.visuals().handle_shape };
                if ui.add(egui::Slider::new(&mut t, 0.0..=1.0).show_value(false).handle_shape(step)).changed() { q[a] = d.lo[a] + s * t; self.aim = None; }
                let (r, _) = ui.allocate_exact_size(vec2(72.0, h), Sense::hover());
                ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, len(q[a] - d.lo[a]), FontId::proportional(13.0), p.text);
            });
        }
        self.pin = Some(q);
    }
    /// Допоміжні сітки: три площини й осі через майбутній центр.
    fn place_grid(&self, ui: &egui::Ui, rect: Rect) {
        let (Some(q), Some(d)) = (self.pin.filter(|_| self.placing), &self.doc) else { return };
        let pa = ui.painter();
        let grow = Vec3::splat(self.radius() * 0.12);
        let (lo, hi) = (d.lo - grow, d.hi + grow);
        // Крок 1, 2 або 5, щоб на найдовшу сторону припадало близько десяти клітинок.
        let raw = (hi - lo).max_element() / 10.0;
        let ten = 10f32.powf(raw.log10().floor());
        let step = ten * [1.0, 2.0, 5.0, 10.0].into_iter().find(|k| k * ten >= raw).unwrap_or(10.0);
        let line = |a: Vec3, b: Vec3, s: Stroke| {
            // Шматками: якщо частина лінії позаду ока, решту все одно видно.
            let at = |t: f32| self.cam.at(a.lerp(b, t), rect.height()).map(|(x, y)| rect.center() + vec2(x, -y));
            for i in 0..6 { if let (Some(u), Some(v)) = (at(i as f32 / 6.0), at((i + 1) as f32 / 6.0)) { pa.line_segment([u, v], s); } }
        };
        for n in 0..3 {
            let (b, c) = ((n + 1) % 3, (n + 2) % 3);
            // Площина, на яку дивимося збоку, лише заважала б.
            let s = Stroke::new(1.0_f32, AXES[n].gamma_multiply(0.42 * self.cam.back()[n].abs()));
            for (u, v) in [(b, c), (c, b)] {
                let (from, to) = (((lo[u] - q[u]) / step).ceil() as i32, ((hi[u] - q[u]) / step).floor() as i32);
                for k in from..=to {
                    let (mut e, mut f) = (q, q);
                    (e[u], f[u], e[v], f[v]) = (q[u] + k as f32 * step, q[u] + k as f32 * step, lo[v], hi[v]);
                    line(e, f, s);
                }
            }
        }
        for a in 0..3 { let (mut e, mut f) = (q, q); (e[a], f[a]) = (lo[a], hi[a]); line(e, f, Stroke::new(2.0_f32, AXES[a])); }
        let spot = |q| self.cam.at(q, rect.height()).map(|(x, y)| rect.center() + vec2(x, -y));
        if let Some(c) = self.ghost.and_then(spot) { pa.circle_stroke(c, 7.0, Stroke::new(3.0_f32, ON_YELLOW)); pa.circle_stroke(c, 7.0, Stroke::new(1.5_f32, YELLOW)); }
        if let Some((x, y)) = self.cam.at(q, rect.height()) { pa.circle(rect.center() + vec2(x, -y), 6.0, YELLOW, Stroke::new(1.5_f32, ON_YELLOW)); }
    }
    fn look(&mut self, ctx: &egui::Context, dir: Vec3) {
        use std::f32::consts::FRAC_PI_2 as Q;
        let (yaw, pitch) = if dir.x == 0.0 && dir.y == 0.0 { (-Q, (Q - 0.0005) * dir.z) } else { (dir.y.atan2(dir.x), (dir.z / dir.length()).asin()) };
        let to = self.fitted(yaw, pitch);
        self.go(ctx, to);
    }
    fn cut(&self) -> Option<glam::Vec4> {
        let (s, d) = (self.section?, self.doc.as_ref()?);
        let mut n = Vec3::ZERO;
        n[s.axis] = if s.flip { -1.0 } else { 1.0 };
        let at = d.lo[s.axis] + (d.hi[s.axis] - d.lo[s.axis]) * s.t;
        Some(n.extend(at * n[s.axis]))
    }
    /// Найближче влучання: номер тіла, трикутник, точка у світі.
    fn pick(&self, x: f32, y: f32, h: f32) -> Option<(usize, usize, Vec3)> {
        let d = self.doc.as_ref()?;
        let (o, dir) = self.cam.ray(x, y, h, self.radius());
        let m = self.model();
        let inv = m.inverse();
        let (lo, ld) = (inv.transform_point3(o), inv.transform_vector3(dir));
        let cut = self.cut();
        let keep = |p: Vec3| cut.is_none_or(|c| m.transform_point3(p).dot(c.truncate()) <= c.w);
        let (i, (k, t)) = d.items.iter().enumerate().filter(|i| self.view.body(i.1) && mesh::hits_box(i.1.bounds.0, i.1.bounds.1, lo, ld))
            .filter_map(|(n, i)| mesh::pick(i.part.solid(), lo, ld, keep).map(|h| (n, h))).min_by(|a, b| a.1 .0.total_cmp(&b.1 .0))?;
        Some((i, t, o + dir * k))
    }
    fn clear_marks(&mut self) { self.hover = None; self.sel.clear(); self.remark(); }
    fn remark(&mut self) {
        let soup = |f: &Feature| f.tris.iter().map(|v| v.as_vec3().to_array()).collect::<Vec<_>>();
        self.marks = Arc::new(gl::Marks { id: self.marks.id + 1, hover: self.hover.as_ref().map_or(vec![], |p| soup(&p.f)), sel: self.sel.iter().flat_map(|p| soup(&p.f)).collect() });
    }
    /// Елемент під курсором. Сусідство граней рахується один раз на тіло, у фоні.
    /// Сусідство граней тіла. Перший раз рахується у фоні, тоді тут `None`.
    fn topo_of(&mut self, i: usize) -> Option<Arc<Topo>> {
        if let Some(t) = self.topo.get(&i) { return Some(t.clone()); }
        let part = self.doc.as_ref()?.items.get(i)?.part.clone();
        if self.topo_asked.insert(i) {
            let (tx, gen) = (self.tx.clone(), GEN.load(Ordering::SeqCst));
            std::thread::spawn(move || post(&tx, Msg::Topo { gen, i, topo: Arc::new(mesh::background(|| Topo::new(part.solid()))) }));
        }
        None
    }
    fn element(&mut self, x: f32, y: f32, h: f32, free: bool) -> Option<Pick> {
        let (i, t, hit) = self.pick(x, y, h)?;
        let topo = self.topo_of(i)?;
        let p = self.model().inverse().transform_point3(hit).as_dvec3();
        Some(Pick { part: i, f: topo.feature(t, p, (self.cam.mm_per_px(h) * 7.0) as f64, free) })
    }
    fn measure_input(&mut self, ctx: &egui::Context, r: &egui::Response, rect: Rect) {
        ctx.set_cursor_icon(CursorIcon::Crosshair);
        let Some(p) = r.hover_pos() else { if self.hover.take().is_some() { self.remark(); } return };
        let (x, y, h) = (p.x - rect.center().x, rect.center().y - p.y, rect.height());
        let free = ctx.input(|i| i.modifiers.shift);
        let moved = self.last_mouse != (Some(p), Some(self.cam));
        // На дуже важких моделях шукаємо лише під час клацання.
        if (moved && !self.slow_pick && !r.dragged()) || r.clicked() {
            let t = Instant::now();
            self.hover = self.element(x, y, h, free);
            self.slow_pick = t.elapsed().as_millis() > 60;
            self.last_mouse = (Some(p), Some(self.cam));
            if r.clicked() { if let Some(f) = self.hover.take() {
                if self.sel.len() >= 2 { self.sel.clear(); }
                self.sel.push(f);
            } }
            self.remark();
        }
    }

    fn keys(&mut self, ctx: &egui::Context) {
        let k = |key| ctx.input(|i| i.key_pressed(key) && !i.modifiers.alt && !i.modifiers.command);
        if self.menu != Menu::None && k(Key::Escape) { if self.menu == Menu::Crash { self.forget_crash(); } self.menu = Menu::None; return; }
        if k(Key::F1) { self.toggle(Menu::Help); }
        let by = |key| ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
        let step = if by(Key::Plus) || by(Key::Equals) { Some(1) } else if by(Key::Minus) { Some(-1) } else if by(Key::Num0) { Some(0) } else { None };
        if let Some(d) = step { self.zoom_by(d); self.say(tf("Масштаб {}%", &[&self.zoom]), false); }
        if self.doc.is_some() {
            if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::S)) { self.toggle(Menu::Save); }
            if ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy))) { self.shot = Some((Shot::Copy, false)); }
        }
        if self.full && k(Key::Escape) { self.toggle_full(ctx); return; }
        if k(Key::O) { self.dialog(); }
        // Повзунок розрізу сам реагує на стрілки, тому тоді файли не гортаємо.
        let typing = ctx.memory(|m| m.focused().is_some());
        if !typing && (k(Key::ArrowRight) || k(Key::ArrowDown)) || k(Key::PageDown) { self.step(ctx, 1); }
        if !typing && (k(Key::ArrowLeft) || k(Key::ArrowUp)) || k(Key::PageUp) { self.step(ctx, -1); }
        if k(Key::F5) { self.reload(ctx, false); }
        if k(Key::F11) { self.toggle_full(ctx); }
        if self.doc.is_none() { return; }
        if k(Key::F) { self.show_all(ctx); }
        if k(Key::H) { let t = self.fitted(camera::HOME.0, camera::HOME.1); self.go(ctx, t); }
        if k(Key::E) { self.mode = match self.mode { Mode::Edges => Mode::Faces, Mode::Faces => Mode::Wire, Mode::Wire => Mode::Xray, Mode::Xray => Mode::Edges }; }
        if k(Key::C) && self.painted() { self.gray ^= true; }
        if k(Key::X) { self.toggle_section(); }
        if k(Key::R) { self.place(!self.placing); }
        if k(Key::M) { self.place(false); self.measuring = !self.measuring; self.clear_marks(); }
        if k(Key::Escape) {
            if self.placing { self.place(false) } else if !self.sel.is_empty() { self.clear_marks() } else if self.measuring { self.measuring = false; self.clear_marks() } else { self.section = None }
        }
    }
    /// Чи має модель власні кольори або текстури.
    fn painted(&self) -> bool { self.doc.as_ref().is_some_and(|d| d.items.iter().any(|i| i.part.color.is_some() || !i.part.vcol.is_empty() || i.part.tex.is_some())) }
    fn toggle_full(&mut self, ctx: &egui::Context) {
        self.full ^= true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.full));
    }
    pub fn set_theme(&mut self, ctx: &egui::Context, n: usize) { self.theme = Theme::ALL[n].0; self.theme.save(); self.style(ctx); }
    pub fn set_ortho(&mut self, on: bool) { self.cam.ortho = on; self.anim = None; save_setting("proj", if on { "ortho" } else { "persp" }); }
    pub fn set_grid(&mut self, on: bool) { self.grid = on; save_setting("grid", if on { "on" } else { "off" }); }
    pub fn set_clean(&mut self, on: bool) { self.clean = on; save_setting("open", if on { "clean" } else { "full" }); }
    /// Яка вісь моделі дивиться вгору: Y чи Z.
    pub fn set_up(&mut self, y: bool) {
        if self.y_up == y { return; }
        self.y_up = y;
        self.pin = None;
        (self.placing, self.aim, self.ghost) = (false, None, None);
        self.rebound();
        self.fit_next = true;
    }
    fn toggle_section(&mut self) { self.section = if self.section.is_some() { None } else { Some(Section { axis: 1, t: 0.5, flip: true }) }; }
    fn dialog(&self) { pick_file(&self.tx, self.current.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf)); }

    fn scene(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let ctx = ui.ctx().clone();
        let aspect = rect.width() / rect.height().max(1.0);
        #[cfg(feature = "mobile")]
        self.reshape(aspect);
        self.aspect = aspect;
        if self.fit_next {
            self.fit_next = false;
            #[cfg(feature = "mobile")]
            { self.phone.fresh = true; }
            self.cam = self.fitted(self.cam.yaw, self.cam.pitch);
        }
        if let Some((a, b, t0)) = self.anim {
            let t = ((ctx.input(|i| i.time) - t0) / 0.2).clamp(0.0, 1.0) as f32;
            let e = 1.0 - (1.0 - t).powi(3);
            let mut dy = (b.yaw - a.yaw).rem_euclid(std::f32::consts::TAU);
            if dy > std::f32::consts::PI { dy -= std::f32::consts::TAU; }
            self.cam = Camera { yaw: a.yaw + dy * e, pitch: a.pitch + (b.pitch - a.pitch) * e, dist: a.dist + (b.dist - a.dist) * e, target: a.target.lerp(b.target, e), ortho: b.ortho, spot: b.spot };
            if t >= 1.0 { self.anim = None } else { ctx.request_repaint() }
        }
        let r = ui.allocate_rect(rect, Sense::click_and_drag());
        // Коли вказують точку, рука може трохи здригнутися або затриматися: це все одно клацання, а не обертання.
        let exact = self.placing || self.measuring;
        ctx.options_mut(|o| {
            o.input_options.max_click_dist = if cfg!(feature = "mobile") { 14.0 } else if exact { 10.0 } else { 6.0 };
            o.input_options.max_click_duration = if exact { 10.0 } else { 0.8 };
        });
        let was = self.cam.target;
        let rad = self.radius();
        let h = rect.height();
        #[cfg(feature = "mobile")]
        if self.doc.is_some() { self.touch(&ctx, &r, rect); if self.measuring { self.touch_measure(rect); } }
        if self.doc.is_some() && !cfg!(feature = "mobile") {
            let d = r.drag_delta();
            let shift = ctx.input(|i| i.modifiers.shift);
            if d != Vec2::ZERO {
                self.anim = None;
                if r.dragged_by(PointerButton::Middle) || (self.swap && r.dragged_by(PointerButton::Primary)) != shift { self.cam.pan(d.x, d.y, h) } else {
                    if self.spin.is_none() { let o = r.interact_pointer_pos().unwrap_or(rect.center()); self.start_spin(o.x - rect.center().x, rect.center().y - o.y, rect); }
                    self.cam.orbit_at(self.spin.unwrap_or(self.cam.heart()), d.x, d.y);
                }
            }
            if !r.dragged() { self.spin = None; }
            if self.placing { ctx.set_cursor_icon(CursorIcon::Crosshair); self.aim_hover(r.hover_pos(), rect, r.dragged()); }
            let mid = self.middle();
            if let Some(p) = r.hover_pos() {
                let (wheel, pinch) = ctx.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
                let f = (-wheel * 0.0035).exp() / if wheel == 0.0 { pinch } else { 1.0 };
                let (x, y) = (p.x - rect.center().x, rect.center().y - p.y);
                if f != 1.0 { self.anim = None; self.cam.zoom(f, x, y, h, rad); }
                if self.spin.is_none() && d != Vec2::ZERO || f != 1.0 { self.cam.keep_near(mid, rad, was); }
                if self.placing { if r.clicked() { self.aim_at(x, y, h, NEAR, ctx.input(|i| i.modifiers.shift)); } }
                else if !self.measuring && r.double_clicked() {
                    self.zoom_tap(&ctx, x, y, h);
                }
                if r.double_clicked_by(PointerButton::Middle) { self.show_all(&ctx); }
            }
        }
        self.aim_snap();
        if self.doc.is_some() && self.measuring && !cfg!(feature = "mobile") { self.measure_input(&ctx, &r, rect); }
        let p = self.pal();
        let (lo, hi) = self.doc.as_ref().map_or((Vec3::ZERO, Vec3::ZERO), |d| (d.lo, d.hi));
        let mid = (lo + hi) * 0.5;
        let floor = self.doc.as_ref().map_or(0.0, |d| d.floor) - rad * 0.002;
        let unit = 10f32.powf((self.cam.mm_per_px(h) * 24.0).log10().ceil());
        let any = self.doc.as_ref().is_some_and(|d| d.items.iter().any(|i| self.view.body(i)));
        // Знизу тінь лягала б поверх моделі й затемнювала її, а лінії сітки вдвічі прозоріші.
        let below = if self.cam.ortho { self.cam.back().z < 0.0 } else { self.cam.eye().z < floor };
        let each = |f: &dyn Fn(&Item) -> bool| self.doc.as_ref().map_or(vec![], |d| d.items.iter().map(f).collect::<Vec<_>>());
        let frame = Frame {
            clear: false, model: self.model(), view: self.cam.view(), proj: self.cam.proj(self.aspect, rad), ortho: self.cam.ortho, mode: self.mode, gray: self.gray, cut: self.cut(),
            bg: rgb(p.bg), edge: if self.light() { [0.12, 0.12, 0.12] } else { [0.03, 0.03, 0.03] }, minor: rgb(p.grid), major: rgb(p.major), cap: if self.light() { [0.60, 0.60, 0.59] } else { [0.46, 0.46, 0.455] },
            grid: self.grid.then_some((glam::vec4(self.cam.target.x, self.cam.target.y, floor, self.cam.floor_size(rad)), unit, if below { 0.5 } else { 1.0 })),
            shadow: (self.grid && any && !below && self.section.is_none() && self.mode != Mode::Wire).then(|| {
                let s = hi - lo;
                (glam::vec4(mid.x, mid.y, floor, s.x.max(s.y) * 0.62 + rad * 0.12), s.z)
            }),
            // Поки аналіз триває, вважаємо тіло замкненим; дрібні щілини заливці не заважають.
            solid: each(&|i| i.stats.is_none_or(|s| s.open_edges * 50 <= i.tris) && !self.view.partial(i)),
            ball: mid.extend(rad),
            marks: self.marks.clone(),
            visible: each(&|i| self.view.body(i)), ghost: each(&|i| self.view.ghost(i)), partial: each(&|i| self.view.partial(i)), faded: each(&|i| self.view.faded(i)), paint: self.view.paint, hide: self.view.hide,
        };
        let px = ctx.pixels_per_point();
        #[cfg(feature = "mobile")]
        if let Some(gl) = &self.gl {
            let s = ctx.viewport_rect().size() * px;
            let v = egui::epaint::ViewportInPixels::from_points(&rect, px, [s.x.round() as u32, s.y.round() as u32]);
            let mut ren = self.ren.lock().unwrap();
            ren.beat(ctx.input(|i| i.pointer.any_down() || i.any_touches()));
            ren.prepare(gl, &frame, (v.width_px, v.height_px));
            if ren.lively() { ctx.request_repaint(); }
        }
        self.frame = Some((frame.clone(), (((rect.width() * px) as i32).max(1), ((rect.height() * px) as i32).max(1))));
        let (ren, again) = (self.ren.clone(), ctx.clone());
        ui.painter().add(egui::PaintCallback { rect, callback: Arc::new(egui_glow::CallbackFn::new(move |info, painter| {
            let v = info.viewport_in_pixels();
            let again_in = ren.lock().unwrap().show(painter.gl(), &frame, [v.left_px, v.from_bottom_px, v.width_px, v.height_px]);
            if let Some(ms) = again_in { again.request_repaint_after(std::time::Duration::from_millis(ms)); }
        })) });
        self.overlay(ui, rect);
        self.place_grid(ui, rect);
    }

    fn overlay(&self, ui: &egui::Ui, rect: Rect) {
        if !self.measuring { return; }
        let p = self.pal();
        let world = self.model();
        let m = (self.cam.proj(self.aspect, self.radius()) * self.cam.view() * world).as_dmat4();
        // Точку позаду ока ставимо далеко за край екрана.
        let at = |q: glam::DVec3| { let v = m * q.extend(1.0); if v.w <= 1e-9 { return rect.min - vec2(1e4, 1e4); } let v = v / v.w; rect.center() + vec2(v.x as f32 * rect.width() * 0.5, -v.y as f32 * rect.height() * 0.5) };
        let seg = |a, b| camera::visible(&m, a, b, [rect.width(), rect.height()]).map(|l| l.map(|p| rect.center() + vec2(p[0], p[1])));
        let pa = ui.painter();
        let mark = |f: &Feature, s: Stroke| {
            // Довгі криві проріджуємо: на екрані різниці немає.
            let step = (f.lines.len() / 2 / 4000 + 1) * 2;
            for i in (0..f.lines.len()).step_by(step) { if let Some(l) = seg(f.lines[i], f.lines[(i + step - 1).min(f.lines.len() - 1)]) { pa.line_segment(l, s); } }
            match f.kind {
                Kind::Point(q) => { pa.circle(at(q), 5.0, YELLOW, Stroke::new(1.5_f32, ON_YELLOW)); }
                Kind::Circle { c, .. } => { pa.circle_filled(at(c), 3.0, YELLOW); }
                Kind::Cylinder { a, b, .. } => { if let Some(l) = seg(a, b) { pa.extend(egui::Shape::dashed_line(&l, Stroke::new(1.5_f32, s.color), 7.0, 4.0)); } }
                _ => {}
            }
        };
        if let Some(h) = &self.hover { mark(&h.f, Stroke::new(2.5_f32, YELLOW.gamma_multiply(0.75))); }
        for s in &self.sel { mark(&s.f, Stroke::new(3.5_f32, YELLOW)); }
        let fmt = |v: f64, u: Unit| match u { Unit::Mm => len(v as f32), Unit::Mm2 => if v >= 1000.0 || inch() { area(v as f32) } else { tf("{} мм²", &[&num(v as f32)]) }, Unit::Deg => format!("{}°", num(v as f32)) };
        let bubble = |anchor: Pos2, title: String, head: String, rest: Vec<String>, strong: bool| {
            let bold = FontFamily::Name("b".into());
            let mut g = vec![pa.layout_no_wrap(title, FontId::proportional(11.5), p.dim)];
            if !head.is_empty() { g.push(pa.layout_no_wrap(head, FontId::new(if strong { 18.0 } else { 14.0 }, bold), p.text)); }
            g.extend(rest.into_iter().map(|t| pa.layout_no_wrap(t, FontId::proportional(12.0), p.dim)));
            let size = vec2(g.iter().map(|g| g.size().x).fold(0.0, f32::max) + 20.0, g.iter().map(|g| g.size().y).sum::<f32>() + 12.0);
            // Місце виміру поза екраном: показуємо відповідь угорі посередині, а не в кутку під панелями.
            let anchor = if rect.contains(anchor) { anchor } else { pos2(rect.center().x - size.x * 0.5 - 16.0, rect.top() + (rect.height() * 0.16).max(60.0)) };
            let mut b = Rect::from_min_size(anchor + vec2(16.0, 14.0), size);
            let room = rect.shrink(8.0);
            b = b.translate(vec2((room.right() - b.right()).min(0.0) + (room.left() - b.left()).max(0.0), (room.bottom() - 70.0 - b.bottom()).min(0.0) + (room.top() - b.top()).max(0.0)));
            pa.rect(b, 6.0, p.panel, Stroke::new(1.0_f32, if strong { YELLOW } else { p.border }), StrokeKind::Inside);
            let mut y = b.top() + 6.0;
            for g in g { let h = g.size().y; pa.galley(pos2(b.left() + 10.0, y), g, p.text); y += h; }
        };
        let info = |f: &Feature| f.info.iter().map(|(n, v, u)| format!("{} {}", tr(n), fmt(*v, *u))).collect::<Vec<_>>();
        let single = |pk: &Pick, strong: bool| {
            let mut i = info(&pk.f);
            let head = if i.is_empty() { String::new() } else { i.remove(0) };
            if strong { if let Some(it) = self.doc.as_ref().and_then(|d| d.items.get(pk.part)) {
                let s = (world.transform_point3(it.bounds.1) - world.transform_point3(it.bounds.0)).abs();
                i.push(tf("Усе тіло {}", &[&format!("{} × {} × {}", bare(s.x), bare(s.y), len(s.z))]));
            } }
            bubble(at(pk.f.at), tr(pk.f.name).into(), head, i, strong);
        };
        if let [a, b] = &self.sel[..] {
            let r = between(&a.f, &b.f);
            let mut rest: Vec<String> = r.extra.iter().map(|(n, v, u)| format!("{} {}", tr(n), fmt(*v, *u))).collect();
            let mut anchor = at((a.f.at + b.f.at) * 0.5);
            if let Some((u, v)) = r.line {
                let (x, y) = (at(u), at(v));
                if let Some(l) = seg(u, v) { pa.line_segment(l, Stroke::new(4.5_f32, ON_YELLOW)); pa.line_segment(l, Stroke::new(2.0_f32, YELLOW)); }
                for q in [x, y] { pa.circle(q, 4.0, YELLOW, Stroke::new(1.5_f32, ON_YELLOW)); }
                anchor = seg(u, v).map_or(x.lerp(y, 0.5), |l| l[0].lerp(l[1], 0.5));
                if r.unit == Unit::Mm {
                    let d = world.transform_vector3((v - u).as_vec3()).abs();
                    if [d.x, d.y, d.z].iter().filter(|c| **c > r.value as f32 * 1e-3).count() > 1 { rest.push(format!("X {}  Y {}  Z {}", bare(d.x), bare(d.y), bare(d.z))); }
                }
            }
            bubble(anchor, tr(r.what).into(), fmt(r.value, r.unit), rest, true);
        } else if let [a] = &self.sel[..] { single(a, true); }
        if self.sel.len() != 1 { if let Some(h) = &self.hover { if !h.f.info.is_empty() { single(h, false); } } }
    }

    fn card(&self) -> egui::Frame {
        let p = self.pal();
        egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(CornerRadius::same(8)).inner_margin(Margin::same(5))
    }
    fn btn(&self, ui: &mut egui::Ui, icon: Icon, on: bool, tip: &str) -> bool { self.wide_btn(ui, 32.0, icon, on, tip) }
    fn wide_btn(&self, ui: &mut egui::Ui, w: f32, icon: Icon, on: bool, tip: &str) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
        if on || resp.hovered() { ui.painter().rect_filled(r, 5.0, if on { YELLOW } else { p.hover }); }
        let (ink, acc) = if on { (ON_YELLOW, ON_YELLOW) } else { (p.icon, p.accent) };
        icons::paint(ui.painter(), Rect::from_center_size(r.center(), vec2(20.0, 20.0)), icon, ink, acc);
        resp.on_hover_text(tip).clicked()
    }

    /// Кнопки однієї категорії з підписом під ними.
    fn group(&mut self, ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut Self, &mut egui::Ui)) {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let r = ui.horizontal(|ui| add(self, ui)).response.rect;
            let (c, _) = ui.allocate_exact_size(vec2(r.width(), 13.0), Sense::hover());
            ui.painter().text(c.center(), Align2::CENTER_CENTER, name, FontId::proportional(10.5), self.pal().dim);
        });
    }

    /// Назва моделі та перемикач між моделями теки: вгорі по центру, між крайніми картками.
    fn switcher(&mut self, ctx: &egui::Context) {
        let many = self.files.len() > 1;
        if !many && self.doc.is_none() { return; }
        let p = self.pal();
        // З моделлю верхній ряд рівно такої ширини, як нижній.
        let (x, w) = if self.doc.is_some() { let (x, w) = self.span(ctx); (x + SIDE + 8.0, w - 2.0 * (SIDE + 8.0)) } else { ((ctx.content_rect().width() * 0.5).round() - 122.0, 296.0) };
        egui::Area::new("switch".into()).fixed_pos(pos2(x, 10.0)).show(ctx, |ui| self.card().show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if many && self.btn(ui, Icon::Prev, false, tr("Попередня модель у теці (←)")) { self.step(ctx, -1); }
            let at = self.files.iter().position(|f| Some(f) == self.current.as_ref()).map_or(0, |i| i + 1);
            let name = self.current.as_deref().map(fname).unwrap_or_default();
            // Ширина стала, щоб стрілки не стрибали з-під курсора.
            let wide = w - 12.0 - if many { 72.0 } else { 0.0 };
            let (r, resp) = ui.allocate_exact_size(vec2(wide, 30.0), Sense::hover());
            let count = ui.painter().layout_no_wrap(if many { format!("{at} / {}", self.files.len()) } else { String::new() }, FontId::proportional(12.0), p.dim);
            let g = egui::WidgetText::from(RichText::new(&name).family(FontFamily::Name("b".into())).color(p.text))
                .into_galley(ui, Some(egui::TextWrapMode::Truncate), wide - 12.0 - count.size().x, egui::TextStyle::Body);
            let gap = if many { 10.0 } else { 0.0 };
            let x = r.center().x - (g.size().x + gap + count.size().x) * 0.5;
            let w = g.size().x;
            ui.painter().galley(pos2(x, r.center().y - g.size().y * 0.5), g, p.text);
            ui.painter().galley(pos2(x + w + gap, r.center().y - count.size().y * 0.5), count, p.dim);
            resp.on_hover_text(name);
            if many && self.btn(ui, Icon::Next, false, tr("Наступна модель у теці (→)")) { self.step(ctx, 1); }
        })));
    }

    fn browser(&mut self, ctx: &egui::Context) {
        let p = self.pal();
        let card = self.card().inner_margin(Margin::symmetric(10, 8));
        let (gray, light) = (self.gray, self.light());
        // Модель на час малювання виймаємо, щоб поруч користуватися рештою програми.
        let Some(mut d) = self.doc.take() else { return };
        let (mut toggled, mut only, mut open, mut units) = (None, None, self.panel, None);
        let view = self.view;
        let rows: Vec<usize> = (0..d.items.len()).filter(|i| view.listed(&d.items[*i])).collect();
        let avail = ctx.content_rect().height();
        let room = self.at.floor(10.0..INFO + 32.0, avail) - 60.0;
        let list = (avail - 484.0).max(80.0).min(room - 146.0).max(50.0);
        let seat = egui::Area::new("browser".into()).anchor(Align2::LEFT_TOP, vec2(10.0, 60.0)).show(ctx, |ui| card.show(ui, |ui| {
            ui.set_width(INFO);
            ui.spacing_mut().item_spacing.y = 1.0;
            // Згорнута панель рівно такої висоти, як кнопки поруч.
            let (r, resp) = ui.allocate_exact_size(vec2(INFO, 24.0), Sense::click());
            let name = egui::WidgetText::from(RichText::new(fname(&d.path)).family(FontFamily::Name("b".into())).size(13.0).color(p.text))
                .into_galley(ui, Some(egui::TextWrapMode::Truncate), INFO - 22.0, egui::TextStyle::Body);
            ui.painter().galley(pos2(r.left(), r.center().y - name.size().y * 0.5), name, p.text);
            let (cx, cy, s) = (r.right() - 8.0, r.center().y, if open { -1.0 } else { 1.0 });
            ui.painter().line(vec![pos2(cx - 4.0, cy - 2.0 * s), pos2(cx, cy + 2.0 * s), pos2(cx + 4.0, cy - 2.0 * s)], Stroke::new(1.5_f32, p.dim));
            if resp.on_hover_text(d.path.to_string_lossy()).clicked() { open = !open; }
            if !open { return; }
            ui.separator();
            if rows.len() > 1 {
                egui::ScrollArea::vertical().max_height(list).min_scrolled_height(list).auto_shrink([false, true]).show_rows(ui, 24.0, rows.len(), |ui, range| {
                    for i in rows[range].iter().copied() {
                        let it = &d.items[i];
                        // Тіло схованого філамента теж не видно.
                        let seen = view.body(it) || view.ghost(it);
                        let (r, row) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                        if row.hovered() { ui.painter().rect_filled(r, 4.0, p.hover); }
                        let ink = if seen { p.icon } else { p.dim.gamma_multiply(0.7) };
                        let col = match it.part.role { Role::Normal => it.part.color.filter(|_| !gray).map_or(p.icon, |c| { let c = load::shown(c); Color32::from_rgb(c[0], c[1], c[2]) }), r => { let c = r.color(); c3(c[0], c[1], c[2]) } };
                        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 12.0, r.center().y), vec2(16.0, 16.0)), if seen { Icon::Shown } else { Icon::Hidden }, ink, col);
                        if seen && !light && !gray && it.part.role == Role::Normal && it.part.color.is_some_and(load::is_dark) {
                            let r = Rect::from_center_size(pos2(r.left() + 12.0, r.center().y), vec2(11.5, 11.5));
                            ui.painter().rect_stroke(r, 3.0, egui::Stroke::new(1.0_f32, p.dim.gamma_multiply(0.8)), egui::StrokeKind::Inside);
                        }
                        let g = egui::WidgetText::from(RichText::new(msg(&it.part.name)).color(if seen { p.text } else { p.dim }))
                            .into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 32.0, egui::TextStyle::Body);
                        ui.painter().galley(pos2(r.left() + 27.0, r.center().y - g.size().y * 0.5), g, p.text);
                        let tip = tr("Клацніть, щоб сховати або показати.\nПодвійне клацання - лише це тіло.");
                        let row = row.on_hover_text(match Role::HELPERS.iter().find(|h| h.0 == it.part.role) { Some(h) => format!("{}\n{tip}", tr(h.1)), None => tip.into() });
                        if row.double_clicked() { only = Some(i) } else if row.clicked() { toggled = Some(i) }
                    }
                });
                ui.separator();
            }
            units = self.segments(ui, "units", vec2(INFO, 26.0), &[tr("мм"), tr("дюйми")], inch() as usize);
            ui.add_space(3.0);
            // У низькому вікні панель не має заходити під нижні кнопки: лишаємо найважливіше.
            let mut left = ((room - (ui.cursor().top() - 60.0) - 10.0) / 19.0) as i32;
            let mut row = |k: &'static str, v: String, col: Color32| { left -= 1; if left < 0 { return; } ui.horizontal(|ui| {
                ui.label(RichText::new(tr(k)).size(12.5).color(p.dim));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new(v).size(12.5).color(col)));
            }); };
            let s = d.hi - d.lo;
            let vis = || d.items.iter().filter(|i| view.body(i));
            row("Ширина X", len(s.x), p.text);
            row("Глибина Y", len(s.y), p.text);
            row("Висота Z", len(s.z), p.text);
            if vis().all(|i| i.stats.is_some()) {
                let open: usize = vis().map(|i| i.stats.unwrap().open_edges).sum();
                if open == 0 && vis().all(|i| i.edges) {
                    row("Об'єм", volume(vis().map(|i| i.stats.unwrap().volume).sum::<f64>() as f32), p.text);
                }
                if open > 0 { row("Відкриті ребра", group(open), p.warn); }
                if d.skipped > 0 { row("Пропущено граней", group(d.skipped), p.warn); }
                row("Площа", area(vis().map(|i| i.stats.unwrap().area).sum::<f64>() as f32), p.text);
            } else if d.skipped > 0 { row("Пропущено граней", group(d.skipped), p.warn); }
            row("Трикутники", group(vis().map(|i| i.tris).sum()), p.text);
            row("Відкрито за", if d.ms < 1000 { tf("{} мс", &[&d.ms]) } else { tf("{} с", &[&point(format!("{:.1}", d.ms as f32 / 1000.0))]) }, p.dim);
        })).response.rect;
        self.at.side = Some(seat);
        self.panel = open;
        if let Some(n) = units { INCH.store(n == 1, Ordering::Relaxed); save_setting("units", if n == 1 { "in" } else { "mm" }); }
        if let Some(i) = only {
            // Решта вже схована - повертаємо все.
            let was = rows.iter().all(|k| *k == i || !d.items[*k].visible);
            for k in rows { d.items[k].visible = was || k == i; }
        }
        if let Some(i) = toggled.filter(|_| only.is_none()) {
            let it = &mut d.items[i];
            // Клацання по тілу схованого філамента показує його знову.
            if it.visible && !view.body(it) && !view.ghost(it) { self.view.hide &= !(it.slots | slicebar::bit(it.part.slot)); } else { it.visible ^= true; }
        }
        self.doc = Some(d);
        if only.is_some() || toggled.is_some() { self.rebound(); }
    }

    fn bottom(&mut self, ctx: &egui::Context) {
        if self.doc.is_none() { return; }
        let p = self.pal();
        let mut low = vec![];
        if self.placing {
            let r = egui::Area::new("place".into()).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -78.0)).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(12, 9)).show(ui, |ui| {
                const W: f32 = 360.0;
                ui.set_width(W);
                ui.label(RichText::new(tr("Клацніть кут, отвір чи грань. З Shift - без прилипання")).size(12.0).color(p.dim));
                self.place_rows(ui, W, 24.0);
                ui.horizontal(|ui| {
                    let b = |t: &str, on: bool| egui::Button::new(RichText::new(t).color(if on { ON_YELLOW } else { p.text })).fill(if on { YELLOW } else { p.hover }).min_size(vec2((W - 16.0) / 3.0, 26.0));
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if ui.add(b(tr("Посередині"), false)).clicked() { self.pin = Some(self.middle()); }
                    if ui.add(b(tr("Скинути"), false)).clicked() { self.reset_pivot(); self.say(tr("Центр обертання стандартний").into(), false); }
                    if ui.add(b(tr("Готово"), true)).clicked() { self.place(false); }
                });
            }));
            low.push(r.response.rect);
        } else if self.section.is_some() {
            let r = egui::Area::new("section".into()).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -78.0)).show(ctx, |ui| self.card().show(ui, |ui| ui.horizontal(|ui| {
                let mut s = self.section.unwrap();
                ui.add_space(4.0);
                for (i, n) in ["X", "Y", "Z"].iter().enumerate() {
                    let b = egui::Button::new(RichText::new(*n).color(if s.axis == i { ON_YELLOW } else { p.text })).fill(if s.axis == i { YELLOW } else { Color32::TRANSPARENT }).min_size(vec2(26.0, 24.0));
                    if ui.add(b).clicked() { s.axis = i; }
                }
                ui.spacing_mut().slider_width = 220.0;
                ui.add(egui::Slider::new(&mut s.t, 0.0..=1.0).show_value(false));
                let d = self.doc.as_ref().unwrap();
                let at = (d.hi[s.axis] - d.lo[s.axis]) * s.t;
                ui.add_sized(vec2(72.0, 24.0), egui::Label::new(len(at)));
                if ui.add(egui::Button::new(RichText::new(tr("Інший бік")).color(p.text)).fill(p.hover)).clicked() { s.flip ^= true; }
                self.section = Some(s);
            })));
            low.push(r.response.rect);
        } else if self.measuring && self.sel.len() < 2 && !self.full {
            let r = egui::Area::new("hint".into()).interactable(false).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -78.0)).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(12, 7)).show(ui, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(tr(if self.doc.as_ref().is_some_and(|d| d.items.iter().enumerate().any(|(i, _)| self.topo_asked.contains(&i) && !self.topo.contains_key(&i))) { "Готую лінійку…" }
                    else if self.sel.is_empty() { "Клацніть грань, ребро, отвір або кут. З Shift - довільна точка" } else { "Тепер другий елемент. Esc - почати спочатку" }));
            }));
            low.push(r.response.rect);
        }
        let x = self.span(ctx).0;
        let r = egui::Area::new("bottom".into()).pivot(Align2::LEFT_BOTTOM).fixed_pos(pos2(x, ctx.content_rect().bottom() - 12.0)).show(ctx, |ui| self.card().show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.group(ui, tr("Інструменти"), |s, ui| {
                if s.btn(ui, Icon::Fit, false, tr("Показати все (F)")) { s.show_all(ctx); }
                if s.btn(ui, Icon::Full, s.full, tr("На весь екран (F11)")) { s.toggle_full(ctx); }
                if s.btn(ui, Icon::Section, s.section.is_some(), tr("Розріз (X)")) { s.toggle_section(); }
                if s.btn(ui, Icon::Measure, s.measuring, tr("Лінійка: грані, ребра, отвори (M)")) { s.place(false); s.measuring = !s.measuring; s.clear_marks(); }
                if s.btn(ui, Icon::Pivot, s.placing || s.pin.is_some(), tr("Поставити центр обертання вручну (R)")) { s.place(!s.placing); }
            });
            ui.separator();
            self.group(ui, tr("Вигляд"), |s, ui| {
                for (m, i, t) in [(Mode::Edges, Icon::Edges, "Грані й ребра"), (Mode::Faces, Icon::Faces, "Лише грані"), (Mode::Wire, Icon::Wire, "Сітка трикутників"), (Mode::Xray, Icon::Xray, "Напівпрозоро")] {
                    if s.btn(ui, i, s.mode == m, &tf("{} (E - наступний вигляд)", &[&tr(t)])) { s.mode = m; }
                }
            });
            ui.separator();
            self.group(ui, tr("Сцена"), |s, ui| {
                if s.btn(ui, if s.cam.ortho { Icon::Ortho } else { Icon::Persp }, false, if s.cam.ortho { tr("Паралельна проєкція. Увімкнути перспективу") } else { tr("Перспектива. Увімкнути паралельну проєкцію") }) { s.set_ortho(!s.cam.ortho); }
                if s.btn(ui, Icon::Up, s.y_up, tr("Поставити модель: вісь Y вгору")) {
                    s.set_up(!s.y_up);
                }
                if s.btn(ui, Icon::Grid, s.grid, tr("Сітка й тінь")) { s.set_grid(!s.grid); }
                if s.painted() {
                    let (i, t) = if s.gray { (Icon::Gray, tr("Усе сірим. Показати кольори моделі (C)")) } else { (Icon::Color, tr("Кольори моделі. Показати все сірим (C)")) };
                    if s.btn(ui, i, false, t) { s.gray ^= true; }
                } else { s.btn(ui, Icon::Gray, false, tr("У цій моделі немає кольорів і текстур")); }
                let now = s.theme.index();
                if s.btn(ui, Theme::ALL[now].2, false, &tf("Тема: {}. Клацніть, щоб увімкнути: {}", &[&tr(Theme::SMALL[now]), &tr(Theme::SMALL[(now + 1) % Theme::ALL.len()])])) {
                    s.set_theme(ctx, (now + 1) % Theme::ALL.len());
                }
            });
        })));
        low.push(r.response.rect);
        // Панель змінила висоту: решта має посунутися одразу.
        if self.at.low.len() != low.len() || self.at.low.iter().zip(&low).any(|(a, b)| a.min.distance(b.min) > 0.5) { ctx.request_repaint(); }
        self.at.low = low;
        self.slicer_bar(ctx);
    }

    /// Куб видів: грань, ребро або кут повертають камеру, перетягування обертає модель.
    fn compass(&mut self, ctx: &egui::Context) {
        if self.doc.is_none() { return; }
        let p = self.pal();
        let mut act: Option<Option<Vec3>> = None;
        // Під кнопкою скріншота. Біля куба є власний запас місця для осей, тож відступ менший.
        let cube = egui::Area::new("cube".into()).anchor(Align2::RIGHT_TOP, vec2(-4.0, 52.0));
        #[cfg(feature = "mobile")]
        let cube = egui::Area::new("cube".into()).fixed_pos(self.cube_at(ctx));
        let seat = cube.show(ctx, |ui| {
            let (area, resp) = ui.allocate_exact_size(vec2(132.0, 166.0), Sense::click_and_drag());
            let pa = ui.painter();
            let c = pos2(area.center().x, area.top() + 66.0);
            let (rt, up, bk) = (self.cam.right(), self.cam.up(), self.cam.back());
            const H: f32 = 30.0;
            let pr = |v: Vec3| c + vec2(v.dot(rt), -v.dot(up)) * H;
            // Осі вздовж нижніх ребер, трохи осторонь від куба.
            let o = Vec3::new(-1.2, -1.2, -1.2);
            let mut used: Vec<Pos2> = vec![];
            for (i, n, col) in [(0, "X", c3(240, 98, 84)), (2, "Z", c3(104, 168, 240)), (1, "Y", c3(134, 200, 92))] {
                let mut d = Vec3::ZERO;
                d[i] = 1.0;
                if d.dot(bk).abs() > 0.97 { continue; }
                let tag = pr(o + d * 2.75);
                // Вісь, що збіглася б з іншою, не малюється.
                if used.iter().any(|u| u.distance(tag) < 12.0) { continue; }
                used.push(tag);
                pa.line_segment([pr(o), pr(o + d * 2.35)], Stroke::new(1.6_f32, col));
                pa.text(tag, Align2::CENTER_CENTER, n, FontId::new(11.0, FontFamily::Name("b".into())), col);
            }
            let faces = [
                (Vec3::Z, Vec3::X, Vec3::Y, "ЗВЕРХУ"), (-Vec3::Z, Vec3::X, -Vec3::Y, "ЗНИЗУ"),
                (-Vec3::Y, Vec3::X, Vec3::Z, "СПЕРЕДУ"), (Vec3::Y, -Vec3::X, Vec3::Z, "ЗЗАДУ"),
                (Vec3::X, Vec3::Y, Vec3::Z, "СПРАВА"), (-Vec3::X, -Vec3::Y, Vec3::Z, "ЗЛІВА"),
            ];
            let font_px = ctx.fonts(|f| f.font_image_size());
            for (n, u, v, name) in faces {
                let facing = n.dot(bk);
                if facing < 0.02 { continue; }
                let at = |a: f32, b: f32| pr(n + u * a + v * b);
                // Верх світліший за боки, як освітлена деталь.
                let lit = if n.z > 0.0 { 1.0 } else if n.y != 0.0 { 0.55 } else { 0.2 };
                let lit = if self.light() { 1.0 - lit } else { lit };
                let fill = egui::lerp(egui::Rgba::from(p.panel)..=egui::Rgba::from(p.border), lit);
                let quad = |a0: f32, a1: f32, b0: f32, b1: f32| vec![at(a0, b0), at(a1, b0), at(a1, b1), at(a0, b1)];
                pa.add(egui::Shape::convex_polygon(quad(-1.0, 1.0, -1.0, 1.0), Color32::from(fill), Stroke::new(1.2_f32, p.dim)));
                // Позиція курсора в координатах грані.
                let mut lit_face = false;
                if let Some(m) = resp.hover_pos().or(resp.interact_pointer_pos()).filter(|_| !resp.dragged()) {
                    let (e, f, q) = (at(1.0, 0.0) - at(0.0, 0.0), at(0.0, 1.0) - at(0.0, 0.0), m - at(0.0, 0.0));
                    let det = e.x * f.y - e.y * f.x;
                    let (a, b) = ((q.x * f.y - q.y * f.x) / det, (e.x * q.y - e.y * q.x) / det);
                    if a.abs() <= 1.0 && b.abs() <= 1.0 {
                        let z = |t: f32| if t.abs() > 0.62 { t.signum() } else { 0.0 };
                        let (za, zb) = (z(a), z(b));
                        let span = |t: f32| if t == 0.0 { (-0.62, 0.62) } else if t > 0.0 { (0.62, 1.0) } else { (-1.0, -0.62) };
                        let (x, y) = if za == 0.0 && zb == 0.0 { ((-1.0, 1.0), (-1.0, 1.0)) } else { (span(za), span(zb)) };
                        pa.add(egui::Shape::convex_polygon(quad(x.0, x.1, y.0, y.1), YELLOW, Stroke::NONE));
                        lit_face = za == 0.0 && zb == 0.0;
                        if resp.clicked() { act = Some(Some(n + u * za + v * zb)); }
                    }
                }
                // Підпис лежить на грані: вершини літер проходять ту саму проєкцію.
                if facing > 0.25 {
                    let g = pa.layout_no_wrap(tr(name).into(), FontId::new(22.0, FontFamily::Name("b".into())), Color32::WHITE);
                    let (size, k) = (g.size(), 1.62 / g.size().x.max(96.0));
                    let ink = if lit_face { ON_YELLOW } else { p.text };
                    let mut mesh = egui::Mesh::default();
                    for row in &g.rows {
                        let base = mesh.vertices.len() as u32;
                        mesh.indices.extend(row.visuals.mesh.indices.iter().map(|i| i + base));
                        mesh.vertices.extend(row.visuals.mesh.vertices.iter().map(|w| {
                            let q = w.pos + row.pos.to_vec2();
                            egui::epaint::Vertex { pos: at((q.x - size.x * 0.5) * k, (size.y * 0.5 - q.y) * k), uv: pos2(w.uv.x / font_px[0] as f32, w.uv.y / font_px[1] as f32), color: ink }
                        }));
                    }
                    pa.add(egui::Shape::mesh(mesh));
                }
            }
            if resp.dragged() { let d = resp.drag_delta(); self.anim = None; self.cam.orbit(d.x * 1.6, d.y * 1.6); }
            // Скидання вигляду - підпис під кубом.
            let hr = Rect::from_center_size(pos2(c.x, area.bottom() - 12.0), vec2(72.0, 22.0));
            let hb = ui.interact(hr, ui.id().with("reset"), Sense::click());
            let on = hb.hovered();
            ui.painter().rect_filled(hr, 11.0, if on { YELLOW } else { p.panel });
            ui.painter().text(hr.center(), Align2::CENTER_CENTER, tr("Скинути"), FontId::proportional(12.0), if on { ON_YELLOW } else { p.dim });
            if hb.on_hover_text(tr("Початковий вигляд (H)")).clicked() { act = Some(None); }
        }).response.rect;
        self.at.cube = Some(seat);
        match act {
            Some(Some(a)) => self.look(ctx, a),
            Some(None) => { let t = self.fitted(camera::HOME.0, camera::HOME.1); self.go(ctx, t); }
            None => {}
        }
    }

    fn open_in(&mut self, i: usize) {
        self.menu = Menu::None;
        let (Some(s), Some(d)) = (self.apps.get(i), &self.doc) else { return };
        self.last_app = s.exe.clone();
        save_setting("slicer", &s.exe.to_string_lossy());
        self.toast = Some(match s.open(&d.path) { Ok(()) => (tf("Відкриваю в {}", &[&s.name]), false, Instant::now()), Err(e) => (e, true, Instant::now()) });
    }
    /// Значок праворуч від перемикача: список програм, у яких можна відкрити модель.
    fn apps_bar(&mut self, ctx: &egui::Context) {
        let Some(ext) = self.doc.as_ref().map(|d| load::ext(&d.path)) else { return };
        let p = self.pal();
        let (x, w) = self.span(ctx);
        let fav = self.favorite();
        let bar = egui::Area::new("apps".into()).fixed_pos(pos2(x + w - SIDE, 10.0)).show(ctx, |ui| self.card().show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            // Сама кнопка займає всю картку: краї ряду однакові.
            if self.wide_btn(ui, if fav.is_some() { 32.0 } else { 66.0 }, Icon::Slice, self.menu == Menu::Apps, tr("Відкрити у слайсері або іншій програмі")) { self.toggle(Menu::Apps); }
            if let Some(i) = fav { if self.fav_btn(ui, i, &ext) { self.open_in(i); } }
        }))).response.rect;
        let fit: Vec<usize> = (0..self.apps.len()).filter(|i| self.apps[*i].reads(&ext)).collect();
        let (shown, hidden): (Vec<usize>, Vec<usize>) = fit.into_iter().partition(|i| !self.hidden.contains(&self.apps[*i].exe));
        if ctx.input(|i| i.key_pressed(Key::P)) {
            match shown.iter().find(|i| self.apps[**i].exe == self.fav).or(shown.iter().find(|i| self.apps[**i].exe == self.last_app)) { Some(i) => self.open_in(*i), None => self.toggle(Menu::Apps) }
            return;
        }
        if self.menu != Menu::Apps { return; }
        const W: f32 = 264.0;
        enum Act { Open(usize), Toggle(usize), Star(usize), Add, Scan, More, Folder }
        let mut act = None;
        let area = egui::Area::new("apps_menu".into()).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(pos2(bar.center().x, bar.bottom() + 8.0)).show(ctx, |ui| self.card().inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let label = |ui: &egui::Ui, r: Rect, text: &str, col: Color32, w: f32| {
                let g = egui::WidgetText::from(RichText::new(text).color(col)).into_galley(ui, Some(egui::TextWrapMode::Truncate), w, egui::TextStyle::Body);
                ui.painter().galley(pos2(r.left() + 42.0, r.center().y - g.size().y * 0.5), g, col);
            };
            let app = |ui: &mut egui::Ui, i: usize, off: bool, act: &mut Option<Act>| {
                let a = &self.apps[i];
                let (r, resp) = ui.allocate_exact_size(vec2(W, 36.0), Sense::click());
                let eye = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), vec2(28.0, 28.0));
                let er = ui.interact(eye, ui.id().with((i, "eye")), Sense::click());
                let star = eye.translate(vec2(-30.0, 0.0));
                let sr = ui.interact(star, ui.id().with((i, "star")), Sense::click());
                let fav = a.exe == self.fav;
                let hot = resp.hovered() || er.hovered() || sr.hovered();
                if hot { ui.painter().rect_filled(r, 6.0, p.hover); }
                let tile = Rect::from_center_size(pos2(r.left() + 21.0, r.center().y), vec2(24.0, 24.0));
                match self.app_icons.get(&a.exe) {
                    Some(t) => { ui.painter().image(t.id(), tile, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(if off { 0.45 } else { 1.0 })); }
                    None => {
                        ui.painter().rect_filled(tile, 6.0, if off { p.hover } else { p.border });
                        ui.painter().text(tile.center(), Align2::CENTER_CENTER, a.name.chars().next().unwrap_or('?').to_uppercase().to_string(), FontId::new(13.0, FontFamily::Name("b".into())), if off { p.dim } else { p.accent });
                    }
                }
                label(ui, r, &a.name, if off { p.dim } else { p.text }, W - 42.0 - 68.0);
                if hot || off {
                    if er.hovered() { ui.painter().rect_filled(eye, 5.0, p.border); }
                    icons::paint(ui.painter(), Rect::from_center_size(eye.center(), vec2(17.0, 17.0)), if off { Icon::Eye } else { Icon::EyeOff }, p.dim, p.accent);
                } else if a.exe == self.last_app && self.favorite().is_none() { ui.painter().circle_filled(eye.center(), 3.5, YELLOW); }
                if !off && (hot || fav) {
                    if sr.hovered() { ui.painter().rect_filled(star, 5.0, p.border); }
                    // Без наведення зірка стоїть скраю, де зазвичай око.
                    let at = if hot { star } else { eye };
                    icons::paint(ui.painter(), Rect::from_center_size(at.center(), vec2(17.0, 17.0)), if fav { Icon::Star } else { Icon::StarOff }, p.dim, p.accent);
                }
                if !off && sr.on_hover_text(tr(if fav { "Прибрати кнопку програми" } else { "Винести на верхню панель" })).clicked() { *act = Some(Act::Star(i)); return; }
                if er.on_hover_text(if off { tr("Повернути у список") } else { tr("Приховати зі списку") }).clicked() { *act = Some(Act::Toggle(i)) } else if resp.clicked() { *act = Some(Act::Open(i)) }
            };
            let tool = |ui: &mut egui::Ui, icon: Icon, text: &str| {
                let (r, resp) = ui.allocate_exact_size(vec2(W, 32.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 21.0, r.center().y), vec2(17.0, 17.0)), icon, p.icon, p.accent);
                label(ui, r, text, p.text, W - 50.0);
                resp.clicked()
            };
            if shown.is_empty() {
                let (r, _) = ui.allocate_exact_size(vec2(W, 34.0), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, if self.scanning { tr("Шукаю…") } else { tr("Немає програм для цього формату") }, FontId::proportional(13.0), p.dim);
            }
            let more = self.show_hidden && !hidden.is_empty();
            let room = self.at.floor(bar.center().x - 140.0..bar.center().x + 140.0, ctx.content_rect().height()) - bar.bottom() - 8.0 - if hidden.is_empty() { 136.0 } else { 170.0 };
            let room = (room * if more { 0.5 } else { 1.0 }).max(70.0);
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| for &i in &shown { app(ui, i, false, &mut act); });
            ui.add_sized(vec2(W, 9.0), egui::Separator::default().horizontal());
            if tool(ui, Icon::Open, tr("Показати файл у теці")) { act = Some(Act::Folder); }
            if tool(ui, Icon::Plus, tr("Додати програму…")) { act = Some(Act::Add); }
            if tool(ui, Icon::Rescan, if self.scanning { tr("Шукаю…") } else { tr("Пошукати слайсери ще раз") }) { act = Some(Act::Scan); }
            if !hidden.is_empty() {
                if tool(ui, if self.show_hidden { Icon::EyeOff } else { Icon::Eye }, &tf("Приховані: {}", &[&hidden.len()])) { act = Some(Act::More); }
                if more { egui::ScrollArea::vertical().id_salt("off").max_height(room).min_scrolled_height(room).show(ui, |ui| for &i in &hidden { app(ui, i, true, &mut act); }); }
            }
        })).response.rect;
        match act {
            Some(Act::Open(i)) => self.open_in(i),
            Some(Act::Folder) => { self.menu = Menu::None; if !self.doc.as_ref().is_some_and(|d| sys::reveal(&d.path)) { self.say(tr("Не вдалося відкрити теку").into(), true); } }
            Some(Act::Star(i)) => {
                let exe = self.apps[i].exe.clone();
                self.fav = if self.fav == exe { PathBuf::new() } else { exe };
                save_setting("favorite", &self.fav.to_string_lossy());
            }
            Some(Act::Toggle(i)) => {
                let exe = self.apps[i].exe.clone();
                if self.fav == exe { self.fav = PathBuf::new(); save_setting("favorite", ""); }
                if self.hidden.contains(&exe) { self.hidden.retain(|h| *h != exe) } else { self.hidden.push(exe) }
                save_paths("apps-hidden", &self.hidden);
            }
            Some(Act::Add) => {
                let tx = self.tx.clone();
                std::thread::spawn(move || {
                    let d = rfd::FileDialog::new().set_title(tr("Вкажіть програму"));
                    let d = if cfg!(windows) { d.add_filter(tr("Програми"), &["exe"]) } else { d };
                    if let Some(p) = d.pick_file() { post(&tx, Msg::Custom(p)); }
                });
            }
            Some(Act::Scan) => if !self.scanning { self.scanning = true; find_apps(&self.tx, true); },
            Some(Act::More) => self.show_hidden ^= true,
            None => self.dismiss(ctx, area, bar),
        }
    }
    /// Програма, винесена окремою кнопкою.
    fn favorite(&self) -> Option<usize> { self.apps.iter().position(|a| a.exe == self.fav && a.exe != PathBuf::new()) }
    /// Кнопка улюбленої програми з її власним значком.
    fn fav_btn(&self, ui: &mut egui::Ui, i: usize, ext: &str) -> bool {
        let (p, a) = (self.pal(), &self.apps[i]);
        let ok = a.reads(ext);
        let (r, resp) = ui.allocate_exact_size(vec2(32.0, 30.0), if ok { Sense::click() } else { Sense::hover() });
        if ok && resp.hovered() { ui.painter().rect_filled(r, 5.0, p.hover); }
        let tile = Rect::from_center_size(r.center(), vec2(22.0, 22.0));
        match self.app_icons.get(&a.exe) {
            Some(t) => { ui.painter().image(t.id(), tile, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE.gamma_multiply(if ok { 1.0 } else { 0.35 })); }
            None => {
                ui.painter().rect_filled(tile, 6.0, p.border);
                ui.painter().text(tile.center(), Align2::CENTER_CENTER, a.name.chars().next().unwrap_or('?').to_uppercase().to_string(), FontId::new(13.0, FontFamily::Name("b".into())), if ok { p.accent } else { p.dim });
            }
        }
        resp.on_hover_text(if ok { tf("Відкрити в {} (P)", &[&a.name]) } else { tf("{} не відкриває такі файли", &[&a.name]) }).clicked()
    }
    fn toast(&mut self, ctx: &egui::Context) {
        let Some((text, bad, at)) = &self.toast else { return };
        let left = std::time::Duration::from_millis(if *bad { 6000 } else { 2500 }).saturating_sub(at.elapsed());
        if left.is_zero() { self.toast = None; return; }
        ctx.request_repaint_after(left);
        let p = self.pal();
        let room = self.note_room(ctx) - 30.0;
        let g = ctx.fonts_mut(|f| f.layout(text.clone(), FontId::proportional(13.0), if *bad { p.warn } else { p.text }, room));
        let size = g.size() + vec2(30.0, 20.0);
        let view = ctx.content_rect();
        // Без моделі посередині стоїть картка, тож повідомлення внизу; з моделлю - вгорі, під рядком «Відкриваю».
        let y = if self.doc.is_none() { view.bottom() - 12.0 - size.y } else if self.loading.is_some() { 104.0 } else { 62.0 };
        egui::Area::new("toast".into()).interactable(false).fixed_pos(pos2(self.note_x(ctx, size.x), y)).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(r.min, g, p.text);
        }));
    }

    /// Повідомлення стоїть між панелями, а не на них.
    fn note_room(&self, ctx: &egui::Context) -> f32 { let w = ctx.content_rect().width(); if self.doc.is_none() { w - 20.0 } else { let g = self.at.gap(w); (g.1 - g.0).max(180.0) } }
    fn note_x(&self, ctx: &egui::Context, size: f32) -> f32 {
        let w = ctx.content_rect().width();
        let g = if self.doc.is_none() { (10.0, w - 10.0) } else { self.at.gap(w) };
        ((w - size) * 0.5).min(g.1 - size).max(g.0).round()
    }

    fn center(&mut self, ctx: &egui::Context) {
        let p = self.pal();
        let card = self.card().inner_margin(Margin::symmetric(28, 22));
        let bold = |s: String, z: f32| RichText::new(s).family(FontFamily::Name("b".into())).size(z).color(p.text);
        if let Some(n) = &self.loading {
            let text = tf("Відкриваю {}", &[&short(n)]);
            let wide = ctx.fonts_mut(|f| f.layout_no_wrap(text.clone(), FontId::proportional(13.0), p.text).size().x) + 60.0;
            let a = egui::Area::new("load".into()).interactable(false);
            let a = if self.doc.is_some() { a.fixed_pos(pos2(self.note_x(ctx, wide), 62.0)) } else { a.anchor(Align2::CENTER_CENTER, Vec2::ZERO) };
            a.show(ctx, |ui| self.card().inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| ui.horizontal(|ui| {
                ui.add(egui::Spinner::new().size(16.0).color(p.accent));
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                ui.label(RichText::new(text).size(13.0));
            })));
            return;
        }
        let id = egui::Id::new("empty");
        if self.doc.is_some() || self.at.under(ctx.memory(|m| m.area_rect(id))) { return; }
        egui::Area::new(id).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| card.show(ui, |ui| {
            let start = self.error.is_none();
            ui.set_width(if start { TILE * 3.0 + 16.0 } else { 330.0 });
            ui.vertical_centered(|ui| {
                match &self.error {
                    Some((f, e)) => { ui.label(bold(tf("Не вдалося відкрити {}", &[&short(f)]), 15.0)); ui.add_space(4.0); ui.label(RichText::new(msg(e)).color(p.warn)); }
                    None => { ui.label(bold(tr("Перетягніть сюди 3D-модель").into(), 16.0)); ui.add_space(4.0); ui.label(RichText::new(tr("STL, 3MF, OBJ, STEP, IGES, FBX та десятки інших")).color(p.dim)); }
                }
                ui.add_space(14.0);
                let b = egui::Button::new(bold(tr("Відкрити файл").into(), 13.5).color(ON_YELLOW)).fill(YELLOW).corner_radius(6.0).min_size(vec2(150.0, 34.0));
                if ui.add(b).clicked() { self.dialog(); }
                if start { self.recents(ui); }
                ui.add_space(12.0);
                let hint = ui.add(egui::Label::new(RichText::new(tr("Клавіші й миша: F1")).size(12.0).color(p.dim)).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand);
                if hint.clicked() { self.menu = Menu::Help; }
                ui.add_space(4.0);
                ui.label(RichText::new(concat!("Shybka ", env!("CARGO_PKG_VERSION"), "  ·  by gato")).size(11.5).color(p.dim));
            });
        }));
    }
}

/// Ширина плитки останнього файлу.
const TILE: f32 = 148.0;
/// Ширина вмісту панелі інформації: стала, довгі назви вкорочуються.
const INFO: f32 = 190.0;
/// Довгу назву скорочуємо посередині: початок і розширення лишаються.
fn short(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= 36 { return s.into(); }
    c[..20].iter().chain(&['…']).chain(&c[c.len() - 14..]).collect()
}
static INCH: AtomicBool = AtomicBool::new(false);
/// Розміри в дюймах: лише показ, сама модель завжди в міліметрах.
fn inch() -> bool { INCH.load(Ordering::Relaxed) }
/// Довжина з міліметрів без назви одиниці.
fn bare(mm: f32) -> String { if inch() { fine(mm / 25.4) } else { num(mm) } }
fn len(mm: f32) -> String { if inch() { format!("{} in", bare(mm)) } else { tf("{} мм", &[&num(mm)]) } }
fn area(mm2: f32) -> String { if inch() { format!("{} in²", fine(mm2 / 645.16)) } else { tf("{} см²", &[&num(mm2 / 100.0)]) } }
fn volume(mm3: f32) -> String { if inch() { format!("{} in³", fine(mm3 / 16_387.064)) } else { tf("{} см³", &[&num(mm3 / 1000.0)]) } }
/// Дюйм великий, тож знаків після коми більше.
fn fine(v: f32) -> String {
    if v >= 1000.0 { return num(v); }
    point(if v >= 100.0 { format!("{v:.2}") } else if v >= 0.01 || v < 5e-6 { format!("{v:.3}") } else { format!("{v:.5}") })
}
fn num(v: f32) -> String {
    if v >= 10_000.0 { return group(v.round() as usize); }
    let s = if v >= 1000.0 { format!("{v:.1}") } else if v >= 0.1 || v == 0.0 { format!("{v:.2}") } else { format!("{v:.4}") };
    point(s)
}
/// Десятковий знак за мовою.
fn point(s: String) -> String { if lang::english() { s } else { s.replace('.', ",") } }
fn group(n: usize) -> String {
    let s = n.to_string();
    let mut o = String::new();
    for (i, ch) in s.chars().enumerate() { if i > 0 && (s.len() - i) % 3 == 0 { o.push(if lang::english() { ',' } else { '\u{a0}' }); } o.push(ch); }
    o
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        if let Some(gl) = frame.gl().cloned() { self.messages(ctx, &gl); self.take_shot(ctx, &gl); }
        #[cfg(feature = "mobile")]
        { self.gl = frame.gl().cloned(); self.phone(ctx); return; }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.iter().find_map(|f| f.path.clone())) { self.open(ctx, p, true); }
        self.keys(ctx);
        self.watch_window(ctx);
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| self.scene(ui));
        // На весь екран або в режимі «Лише модель» панелі сховано; вони повертаються, коли курсор біля них або відкрито їхнє меню.
        let (full, menu) = (self.full, self.menu);
        let bare = full || self.clean && self.doc.is_some();
        let near = |m: &[Menu], f: fn(Pos2, Rect) -> bool| !bare || m.contains(&menu) || ctx.input(|i| i.pointer.hover_pos().is_some_and(|p| f(p, i.content_rect())));
        let low = near(&[Menu::Fils, Menu::Plates], |p, r| p.y > r.bottom() - 130.0);
        let high = near(&[Menu::Shot], |p, r| p.y < r.top() + 240.0 && p.x > r.right() - 250.0);
        // Велике вікно посередині лишається саме: панелі під ним не потрібні.
        if matches!(menu, Menu::News | Menu::Help | Menu::Crash) {
            self.at = Places::default();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, "shade".into())).rect_filled(ctx.content_rect(), 0.0, Color32::from_black_alpha(110));
            self.news(ctx);
            self.help(ctx);
            self.crash(ctx);
            return;
        }
        // Панель, на яку лягло б відкрите меню, на цей час ховається.
        let (hide_side, hide_cube) = (self.at.under(self.at.side), self.at.under(self.at.cube));
        let was = self.at.menu.take();
        if !full && near(&[Menu::Settings], |p, r| p.x < r.left() + 250.0 && p.y < r.bottom() - 130.0) {
            if !hide_side { self.at.side = None; self.browser(ctx); }
            self.settings(ctx);
        } else { self.at.side = None; }
        if high { if !hide_cube { self.compass(ctx); } self.camera(ctx); } else { self.at.cube = None; }
        if near(&[Menu::Save, Menu::Apps], |p, r| p.y < r.top() + 90.0) { self.top(ctx); self.switcher(ctx); self.apps_bar(ctx); }
        if low || self.section.is_some() || self.placing { self.bottom(ctx); } else { self.at.low.clear(); }
        if self.at.menu != was { ctx.request_repaint(); }
        self.toast(ctx);
        self.center(ctx);
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) { if self.win != self.win_saved { save_setting("window", &self.win.text()); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inches() {
        assert_eq!((fine(1.0), fine(0.005), fine(0.0)), ("1,000".into(), "0,00500".into(), "0,000".into()));
        assert_eq!((fine(250.0), fine(1500.0)), ("250,00".into(), "1500,0".into()));
    }
    #[test]
    fn panels_keep_apart() {
        // Просторе вікно нічого не зменшує, найменше - на п'яту частину, верхній ряд уміщується завжди.
        assert_eq!((snug(vec2(1180.0, 760.0), 626.0), snug(vec2(640.0, 420.0), 626.0), snug(vec2(640.0, 900.0), 626.0)), (1.0, 0.8, 1.0));
        assert!(640.0 / snug(vec2(640.0, 900.0), 775.0) >= 775.0);
        let r = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(pos2(x, y), vec2(w, h));
        let p = Places { low: vec![r(300.0, 400.0, 200.0, 60.0), r(50.0, 470.0, 700.0, 50.0)], side: Some(r(10.0, 60.0, 212.0, 300.0)), cube: Some(r(672.0, 52.0, 132.0, 166.0)), menu: Some(r(560.0, 60.0, 230.0, 90.0)) };
        assert_eq!((p.floor(10.0..222.0, 540.0), p.floor(10.0..390.0, 540.0)), (462.0, 392.0));
        assert!(p.under(p.cube) && !p.under(p.side) && !p.under(None));
        assert_eq!(p.gap(800.0), (230.0, 552.0));
    }
    #[test]
    fn window_size_survives() {
        for max in [true, false] { for at in [None, Some([-1900, 40]), Some([0, 0])] {
            let w = Win { size: vec2(1400.0, 900.0), max, at };
            assert_eq!(Win::parse(&w.text()), w);
        } }
        // Запис попередніх версій.
        assert_eq!(Win::parse("1400 900 max"), Win { size: vec2(1400.0, 900.0), max: true, at: None });
        for s in ["", "abc", "NaN 5", "-3 900", "1400"] { assert_eq!(Win::parse(s), Win { size: vec2(1180.0, 760.0), max: false, at: None }, "{s}"); }
        for s in ["1400 900 at -32000 -32000", "1400 900 at 5", "1400 900 at x y"] { assert_eq!(Win::parse(s).at, None, "{s}"); }
        // Масштаб не більший, ніж уміщує екран: FullHD, старий ноутбук, FullHD із масштабом Windows 150%.
        assert!(Win::roof(vec2(1920.0, 1080.0)) > 2.0);
        assert!((1.5..1.7).contains(&Win::roof(vec2(1366.0, 768.0))) && (1.4..1.6).contains(&Win::roof(vec2(1280.0, 720.0))));
        assert_eq!(Win::parse("100 100").size, Win::MIN);
        assert_eq!(Win::fit(vec2(2400.0, 1300.0), vec2(1366.0, 768.0)), vec2(1350.0, 680.0));
        assert_eq!(Win::fit(vec2(1180.0, 600.0), vec2(1920.0, 1080.0)), vec2(1180.0, 600.0));
    }
}

/// Прев'ю для файлових менеджерів Linux: `shybka --thumb модель вихід.png розмір`.
#[cfg(all(target_os = "linux", not(feature = "ios")))]
fn thumb() -> Option<bool> {
    let a: Vec<std::ffi::OsString> = std::env::args_os().skip(2).collect();
    let size = a.get(2).and_then(|s| s.to_str()?.parse::<usize>().ok()).unwrap_or(256).clamp(16, 1024);
    let (file, out) = (PathBuf::from(a.first()?), PathBuf::from(a.get(1)?));
    let l = std::panic::catch_unwind(|| load::load(&file)).ok()?.ok()?;
    let b = shybka_core::export::png(size as u32, size as u32, &shybka_core::raster::render(&l.parts, size))?;
    Some(std::fs::write(out, b).is_ok())
}
#[cfg(not(any(target_os = "android", feature = "ios")))]
fn main() {
    #[cfg(windows)]
    if let Some(c) = shybka_preview::cli(&std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>()) { std::process::exit(c); }
    #[cfg(target_os = "linux")]
    if std::env::args_os().nth(1).is_some_and(|a| a == "--thumb") { std::process::exit(!thumb().unwrap_or(false) as i32); }
    sys::thrifty();
    lang::set(&setting("lang"));
    let (tx, rx) = channel();
    // Читаємо файл ще до появи вікна: обидва процеси йдуть паралельно.
    let arg = std::env::args_os().nth(1).map(PathBuf::from);
    let name = arg.as_deref().map(fname);
    INCH.store(setting("units") == "in", Ordering::Relaxed);
    if let Some(p) = arg { start(&tx, p, true); }
    let icon = egui::IconData { rgba: include_bytes!("../assets/icon.rgba").to_vec(), width: 64, height: 64 };
    help::arm();
    let win = Win::load();
    #[cfg(not(feature = "mobile"))]
    if let Ok(mut p) = eframe::PLACE.lock() { *p = win.place(sys::others()); }
    #[cfg(feature = "mobile")]
    droid::pretend();
    #[cfg(feature = "mobile")]
    let win = Win { size: setting_size(), ..win };
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size(win.size).with_maximized(win.max).with_min_inner_size(if cfg!(feature = "mobile") { vec2(300.0, 300.0) } else { Win::MIN }).with_icon(icon).with_app_id("shybka").with_drag_and_drop(true),
        centered: true,
        renderer: eframe::Renderer::Glow,
        // Частоту кадрів тримає сам eframe за монітором: драйвери NVIDIA чекають на vsync у циклі й займають ціле ядро.
        vsync: false,
        ..Default::default()
    };
    #[cfg(target_os = "macos")]
    let run = |opt, make| -> Result<(), String> {
        let events = winit::event_loop::EventLoop::<eframe::UserEvent>::with_user_event().build().map_err(|e| e.to_string())?;
        mac::listen(tx.clone());
        let mut app = eframe::create_native("Shybka", opt, make, &events);
        events.run_app(&mut app).map_err(|e| e.to_string())
    };
    #[cfg(not(target_os = "macos"))]
    let run = |opt, make| eframe::run_native("Shybka", opt, make);
    let to = tx.clone();
    if let Err(e) = run(opt, Box::new(move |cc: &eframe::CreationContext<'_>| Ok(Box::new(App::new(cc, to, rx, name)?) as Box<dyn eframe::App>))) {
        eprintln!("{e}");
        rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Shybka")
            .set_description(tf("Не вдалося запустити графіку. Потрібна підтримка OpenGL 3.0, спробуйте оновити драйвер відеокарти.\n\n{}", &[&e])).show();
    }
}
/// Розмір «телефона» для перевірки на комп'ютері: `SHYBKA_SIZE="412 892"`.
#[cfg(all(feature = "mobile", not(any(target_os = "android", feature = "ios"))))]
fn setting_size() -> Vec2 {
    let s = std::env::var("SHYBKA_SIZE").unwrap_or_default();
    let mut n = s.split(' ').filter_map(|v| v.parse::<f32>().ok());
    n.next().zip(n.next()).map_or(vec2(412.0, 892.0), |(w, h)| vec2(w, h))
}
