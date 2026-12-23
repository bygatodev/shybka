//! Зв'язок з Android та iOS (`ios.rs`): вибір і надсилання файлів, поворот екрана, відступи від вирізу камери й системних панелей.
//! На комп'ютері ті самі функції нічого не роблять, тож мобільний інтерфейс можна перевірити й тут.
use crate::*;
use std::sync::atomic::AtomicI32;

/// Що зробити з готовим файлом.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How { Share, Save, View }

/// Ліворуч, угорі, праворуч, унизу; у пікселях екрана.
static INSETS: [AtomicI32; 4] = [const { AtomicI32::new(0) }; 4];
pub fn insets(ctx: &egui::Context) -> [f32; 4] {
    let k = ctx.pixels_per_point();
    std::array::from_fn(|i| INSETS[i].load(Ordering::Relaxed) as f32 / k)
}
/// Файл, відкритий зараз, дала інша програма: «Назад» повертає до неї.
static OUTSIDE: AtomicBool = AtomicBool::new(false);
pub fn outside() -> bool { OUTSIDE.load(Ordering::Relaxed) }
pub fn inside() { OUTSIDE.store(false, Ordering::Relaxed); }
fn home() -> Option<PathBuf> { std::env::var_os("HOME").map(PathBuf::from) }
/// Тека для файлів, які віддаємо іншим програмам. Чиститься під час запуску.
pub fn out(name: &str) -> Option<PathBuf> {
    let d = home()?.join("out");
    std::fs::create_dir_all(&d).ok()?;
    Some(d.join(name))
}
/// Стирає копії моделей, яких уже немає серед останніх. Свіжі не чіпає: їх, можливо, саме відкривають.
pub fn tidy(now: &Path) {
    let Some(d) = home().map(|h| h.join("models")).filter(|_| cfg!(any(target_os = "android", feature = "ios"))) else { return };
    let keep = path_list("recent");
    for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
        let p = e.path();
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t.as_secs() > 600);
        if old && !now.starts_with(&p) && !keep.iter().any(|k| k.starts_with(&p)) { let _ = std::fs::remove_dir_all(p); }
    }
}

#[cfg(feature = "ios")]
#[path = "ios.rs"]
mod sys;

#[cfg(not(any(target_os = "android", feature = "ios")))]
mod sys {
    use super::*;
    pub fn pick() {}
    pub fn apps() {}
    pub fn send(p: &Path, how: How) { eprintln!("{how:?} {}", p.display()); }
    pub fn turn(_: u8, _: bool) {}
    pub fn bars(_: bool) {}
    pub fn hide() {}
    pub fn turns() -> bool { true }
}

#[cfg(target_os = "android")]
mod sys {
    use super::*;
    use winit::platform::android::activity::AndroidApp;
    use jni::objects::{JClass, JObject, JString, JValue};
    use jni::sys::{jboolean, jint};
    use jni::{JNIEnv, JavaVM};

    static APP: OnceLock<AndroidApp> = OnceLock::new();
    static TX: Mutex<Option<Sender<Msg>>> = Mutex::new(None);
    /// Файл, з яким програму відкрили: Java копіює його, ще поки вікна немає.
    static EARLY: Mutex<Vec<Msg>> = Mutex::new(vec![]);

    fn tell(m: Msg) {
        let tx = TX.lock().unwrap();
        match &*tx { Some(tx) => post(tx, m), None => EARLY.lock().unwrap().push(m) }
    }
    fn call<T>(f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<T>) -> Option<T> {
        let app = APP.get()?;
        // SAFETY: обидва вказівники живуть стільки ж, скільки програма.
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) }.ok()?;
        let act = unsafe { JObject::from_raw(app.activity_as_ptr().cast()) };
        let mut env = vm.attach_current_thread().ok()?;
        let r = f(&mut env, &act);
        if let Err(e) = &r { log::error!("{e}"); let _ = env.exception_describe(); let _ = env.exception_clear(); }
        r.ok()
    }
    fn simple(name: &str) { call(|e, a| e.call_method(a, name, "()V", &[]).map(|_| ())); }
    pub fn pick() { simple("pick"); }
    pub fn apps() { simple("apps"); }
    pub fn hide() { inside(); simple("hide"); }
    pub fn turns() -> bool { true }
    pub fn turn(n: u8, flip: bool) { call(|e, a| e.call_method(a, "turn", "(IZ)V", &[JValue::Int(n as i32), JValue::Bool(flip as jboolean)]).map(|_| ())); }
    pub fn bars(light: bool) { call(|e, a| e.call_method(a, "bars", "(Z)V", &[JValue::Bool(light as jboolean)]).map(|_| ())); }
    pub fn send(p: &Path, how: How) {
        call(|e, a| { let s = e.new_string(p.to_string_lossy())?; e.call_method(a, "send", "(Ljava/lang/String;I)V", &[JValue::Object(&s), JValue::Int(how as i32)]).map(|_| ()) });
    }

    #[no_mangle]
    fn android_main(app: AndroidApp) {
        android_logger::init_once(android_logger::Config::default().with_tag("shybka").with_max_level(log::LevelFilter::Warn));
        std::panic::set_hook(Box::new(|i| log::error!("{i}")));
        if let Some(d) = app.internal_data_path() { std::env::set_var("HOME", d); }
        let _ = APP.set(app.clone());
        // Мову системи знає лише Java, а `lang` читає її зі змінної, як на Linux.
        if let Some(l) = call(|e, a| { let s: JString = e.call_method(a, "lang", "()Ljava/lang/String;", &[])?.l()?.into(); let l: String = e.get_string(&s)?.into(); Ok(l) }) { std::env::set_var("LANG", l); }
        if let Some(d) = home() { let _ = std::fs::remove_dir_all(d.join("out")); }
        lang::set(&setting("lang"));
        INCH.store(setting("units") == "in", Ordering::Relaxed);
        let (tx, rx) = channel();
        *TX.lock().unwrap() = Some(tx.clone());
        for m in EARLY.lock().unwrap().drain(..) { let _ = tx.send(m); }
        let opt = eframe::NativeOptions { android_app: Some(app), renderer: eframe::Renderer::Glow, ..Default::default() };
        if let Err(e) = eframe::run_native("Shybka", opt, Box::new(|cc| Ok(Box::new(App::new(cc, tx, rx, None)?)))) { log::error!("{e}"); }
        // Другого вікна в тому самому процесі winit створити не вміє.
        std::process::exit(0);
    }

    fn text(e: &mut JNIEnv, s: &JString) -> String { e.get_string(s).map(Into::into).unwrap_or_default() }
    #[no_mangle]
    extern "system" fn Java_dev_bygato_shybka_MainActivity_opened(mut e: JNIEnv, _: JClass, path: JString) { let p = text(&mut e, &path); tell(Msg::Open(p.into())); }
    #[no_mangle]
    extern "system" fn Java_dev_bygato_shybka_MainActivity_coming(mut e: JNIEnv, _: JClass, name: JString, outside: jboolean) { OUTSIDE.store(outside != 0, Ordering::Relaxed); let n = text(&mut e, &name); tell(Msg::Coming((!n.is_empty()).then_some(n))); }
    #[no_mangle]
    extern "system" fn Java_dev_bygato_shybka_MainActivity_note(mut e: JNIEnv, _: JClass, s: JString, bad: jboolean) { let s = text(&mut e, &s); tell(Msg::Note(msg(&s), bad != 0)); }
    #[no_mangle]
    extern "system" fn Java_dev_bygato_shybka_MainActivity_insets(_: JNIEnv, _: JClass, l: jint, t: jint, r: jint, b: jint) {
        for (i, v) in [l, t, r, b].into_iter().enumerate() { INSETS[i].store(v, Ordering::Relaxed); }
        if let Some(c) = CTX.get() { c.request_repaint(); }
    }
}
pub use sys::*;

/// Перевірка мобільного вигляду на комп'ютері: `SHYBKA_INSETS="0 28 0 20"`.
pub fn pretend() {
    if let Ok(s) = std::env::var("SHYBKA_INSETS") { for (i, v) in s.split(' ').take(4).enumerate() { INSETS[i].store(v.parse().unwrap_or(0), Ordering::Relaxed); } }
}
