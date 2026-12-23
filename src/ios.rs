//! Зв'язок з iOS. Вікно, дотики й системні меню тримає `ios/app/main.m`, він викликає функції `shybka_*`.
//! Усе, крім `wake`, відбувається в головному потоці.
use super::*;
use eframe::App as _;
use eframe::glow::{self, HasContext};
use std::ffi::{c_char, c_void, CStr, CString};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Calls {
    pick: extern "C" fn(),
    send: extern "C" fn(*const c_char, i32),
    turn: extern "C" fn(i32, bool),
    bars: extern "C" fn(bool),
    /// Намалювати кадр через стільки секунд. Викликають з будь-якого потоку.
    wake: extern "C" fn(f64),
}
static CALLS: OnceLock<Calls> = OnceLock::new();
static TX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
static TABLET: AtomicBool = AtomicBool::new(false);

pub fn pick() { if let Some(c) = CALLS.get() { (c.pick)() } }
pub fn send(p: &Path, how: How) { if let (Some(c), Ok(s)) = (CALLS.get(), CString::new(p.to_string_lossy().as_bytes())) { (c.send)(s.as_ptr(), how as i32) } }
pub fn turn(n: u8, flip: bool) { if let Some(c) = CALLS.get() { (c.turn)(n as i32, flip) } }
pub fn bars(light: bool) { if let Some(c) = CALLS.get() { (c.bars)(light) } }
/// Програми iOS самі не згортаються, а «до попередньої програми» система показує вгорі екрана.
pub fn hide() { inside(); }
pub fn apps() {}
/// На iPad положенням екрана й розміром вікна керує система.
pub fn turns() -> bool { !TABLET.load(Ordering::Relaxed) }

struct Engine { ctx: egui::Context, gl: Arc<glow::Context>, painter: egui_glow::Painter, app: App, frame: eframe::Frame, events: Vec<egui::Event>, start: Instant, finger: Option<u64>, size: (u32, u32, f32) }

extern "C" { fn dlsym(handle: *mut c_void, name: *const c_char) -> *const c_void; }
/// Шукати функцію в усіх завантажених бібліотеках.
const ANYWHERE: *mut c_void = if cfg!(target_vendor = "apple") { -2isize as *mut c_void } else { std::ptr::null_mut() };

unsafe fn text(s: *const c_char) -> String { if s.is_null() { String::new() } else { CStr::from_ptr(s).to_string_lossy().into_owned() } }
fn tell(m: Msg) { if let Some(tx) = &*TX.lock().unwrap() { post(tx, m) } }

/// Запуск: контекст OpenGL ES 3 уже поточний. `home` - власна тека програми. Повертає null, якщо графіка не запустилася.
#[no_mangle]
unsafe extern "C" fn shybka_start(home: *const c_char, lang: *const c_char, tablet: bool, calls: Calls) -> *mut c_void {
    std::env::set_var("HOME", text(home));
    std::env::set_var("LANG", text(lang));
    let _ = CALLS.set(calls);
    TABLET.store(tablet, Ordering::Relaxed);
    if let Some(d) = super::home() { let _ = std::fs::remove_dir_all(d.join("out")); }
    lang::set(&setting("lang"));
    INCH.store(setting("units") == "in", Ordering::Relaxed);
    let (tx, rx) = channel();
    *TX.lock().unwrap() = Some(tx.clone());
    let make = || -> Result<Engine, String> {
        let gl = Arc::new(glow::Context::from_loader_function_cstr(|n| dlsym(ANYWHERE, n.as_ptr())));
        let ctx = egui::Context::default();
        ctx.set_request_repaint_callback(move |i| (calls.wake)(i.delay.as_secs_f64()));
        let painter = egui_glow::Painter::new(gl.clone(), "", None, true).map_err(|e| e.to_string())?;
        let app = App::new(&eframe::CreationContext { egui_ctx: ctx.clone(), gl: Some(gl.clone()), only: Default::default() }, tx, rx, None)?;
        Ok(Engine { ctx, painter, app, frame: eframe::Frame { gl: Some(gl.clone()) }, gl, events: vec![], start: Instant::now(), finger: None, size: (0, 0, 1.0) })
    };
    match make() { Ok(e) => Box::into_raw(Box::new(e)).cast(), Err(e) => { eprintln!("{e}"); std::ptr::null_mut() } }
}
/// Малює кадр в екранний буфер, який зараз під'єднано. Повертає, через скільки секунд потрібен наступний.
#[no_mangle]
unsafe extern "C" fn shybka_frame(e: *mut c_void, w: u32, h: u32, scale: f32) -> f64 {
    let e = &mut *(e as *mut Engine);
    e.size = (w, h, scale);
    let size = vec2(w as f32, h as f32) / scale;
    let mut raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)), time: Some(e.start.elapsed().as_secs_f64()), focused: true,
        max_texture_side: Some(e.painter.max_texture_side()), events: std::mem::take(&mut e.events), ..Default::default()
    };
    raw.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(scale);
    let out = e.ctx.run(raw, |ctx| e.app.update(ctx, &mut e.frame));
    e.gl.disable(glow::SCISSOR_TEST);
    e.painter.clear([w, h], [0.0, 0.0, 0.0, 1.0]);
    let shapes = e.ctx.tessellate(out.shapes, out.pixels_per_point);
    e.painter.paint_and_update_textures([w, h], out.pixels_per_point, &shapes, &out.textures_delta);
    out.viewport_output.get(&egui::ViewportId::ROOT).map_or(f64::MAX, |v| v.repaint_delay.as_secs_f64())
}
/// Дотик: 0 - початок, 1 - рух, 2 - кінець, 3 - скасовано системою. Координати в точках.
#[no_mangle]
unsafe extern "C" fn shybka_touch(e: *mut c_void, id: u64, phase: i32, x: f32, y: f32) {
    let e = &mut *(e as *mut Engine);
    let pos = pos2(x, y);
    let phase = match phase { 0 => egui::TouchPhase::Start, 1 => egui::TouchPhase::Move, 2 => egui::TouchPhase::End, _ => egui::TouchPhase::Cancel };
    e.events.push(egui::Event::Touch { device_id: egui::TouchDeviceId(0), id: egui::TouchId(id), phase, pos, force: None });
    // Перший палець заразом діє як миша: так працюють усі кнопки.
    if e.finger.is_some_and(|f| f != id) { return; }
    let press = |pressed| egui::Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() };
    match phase {
        egui::TouchPhase::Start => { e.finger = Some(id); e.events.extend([egui::Event::PointerMoved(pos), press(true)]); }
        egui::TouchPhase::Move => if e.finger.is_some() { e.events.push(egui::Event::PointerMoved(pos)) },
        egui::TouchPhase::End => if e.finger.take().is_some() { e.events.extend([press(false), egui::Event::PointerGone]) },
        egui::TouchPhase::Cancel => if e.finger.take().is_some() { e.events.push(egui::Event::PointerGone) },
    }
}
/// Коліщатко миші або трекпад біля iPad.
#[no_mangle]
unsafe extern "C" fn shybka_wheel(e: *mut c_void, x: f32, y: f32, dx: f32, dy: f32) {
    let e = &mut *(e as *mut Engine);
    e.events.push(egui::Event::PointerMoved(pos2(x, y)));
    e.events.push(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(dx, dy), modifiers: Default::default() });
}
/// Відступи від вирізу камери й нижньої риски, у пікселях.
#[no_mangle]
extern "C" fn shybka_insets(l: i32, t: i32, r: i32, b: i32) {
    for (i, v) in [l, t, r, b].into_iter().enumerate() { INSETS[i].store(v, Ordering::Relaxed); }
    if let Some(c) = CTX.get() { c.request_repaint(); }
}
/// Файл уже копіюється; порожня назва - копіювання не вдалося.
#[no_mangle]
unsafe extern "C" fn shybka_coming(name: *const c_char, outside: bool) {
    OUTSIDE.store(outside, Ordering::Relaxed);
    let n = text(name);
    tell(Msg::Coming((!n.is_empty()).then_some(n)));
}
#[no_mangle]
unsafe extern "C" fn shybka_opened(path: *const c_char) { tell(Msg::Open(text(path).into())); }
#[no_mangle]
unsafe extern "C" fn shybka_note(s: *const c_char, bad: bool) { tell(Msg::Note(msg(&text(s)), bad)); }
/// Мова програми, для системних вікон.
#[no_mangle]
extern "C" fn shybka_english() -> bool { lang::english() }

/// Після оновлення програми iOS переносить її теку, тож збережені шляхи починаємо з нинішньої.
pub fn rebase(p: PathBuf) -> PathBuf {
    let s = p.to_string_lossy();
    match (s.rfind("/models/"), super::home()) { (Some(i), Some(h)) if !p.starts_with(&h) => h.join(&s[i + 1..]), _ => p }
}
