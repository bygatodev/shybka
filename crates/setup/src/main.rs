//! Вікно встановлення в стилі програми. Файли й реєстр обробляє вбудований пакет NSIS у тихому режимі.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[path = "../../../src/lang.rs"]
#[allow(dead_code)]
mod lang;
use lang::{tf, tr};
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

static PAYLOAD: &[u8] = include_bytes!(env!("SHYBKA_PAYLOAD_FILE"));
const SIZE: Vec2 = vec2(720.0, 448.0);
const SIDE: f32 = 264.0;
const fn c(r: u8, g: u8, b: u8) -> Color32 { Color32::from_rgb(r, g, b) }
const BG: Color32 = c(54, 54, 56);
const PANEL: Color32 = c(41, 41, 43);
const BORDER: Color32 = c(74, 74, 77);
const HOVER: Color32 = c(66, 66, 69);
const TEXT: Color32 = c(234, 234, 232);
const DIM: Color32 = c(168, 168, 166);
const YELLOW: Color32 = c(255, 204, 0);
const INK: Color32 = c(26, 24, 16);
const CREAM: Color32 = c(255, 241, 196);
const LOGO: Color32 = c(255, 200, 61);
const AMBER: Color32 = c(229, 165, 30);
const GLASS: Color32 = c(78, 81, 90);
const WARN: Color32 = c(255, 144, 104);

fn bold(s: f32) -> FontId { FontId::new(s, FontFamily::Name("b".into())) }
fn font(s: f32) -> FontId { FontId::proportional(s) }

enum Step { Choose, Work(Instant, Receiver<Result<(), String>>), Done, Failed(String) }
struct Setup { step: Step, dir: PathBuf, update: bool, open: bool, menu: bool, thumb: bool, desk: bool, lang: Option<bool>, picked: Option<Receiver<PathBuf>>, born: Instant, auto: Option<Auto> }
/// Запуск із самої програми: без запитань, а наприкінці відкрити ту саму модель.
struct Auto { pid: u32, model: Option<PathBuf>, begun: bool }

/// Попередня тека встановлення, якщо програма вже стоїть, і чи це ще стара Oko3D.
fn installed() -> Option<(PathBuf, bool)> {
    #[cfg(windows)]
    {
        let find = |name: &str| {
            let k = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(format!(r"Software\{name}")).ok()?;
            let d = PathBuf::from(k.get_value::<String, _>("Dir").ok()?);
            d.join(format!("{}.exe", name.to_lowercase())).is_file().then_some((d, name == "Oko3D"))
        };
        // До версії 0.6 програма звалася Oko3D. Її прибирає пакет, а налаштування переходять сюди.
        return find("Shybka").or_else(|| find("Oko3D"));
    }
    #[cfg(not(windows))]
    None
}

/// Що ввімкнено зараз: подвійне клацання, меню, прев'ю, ярлик.
fn current(name: &str) -> [bool; 4] {
    #[cfg(windows)]
    {
        let k = |p: &str| winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(format!(r"Software\Classes\{p}")).ok();
        let desk = std::env::var_os("USERPROFILE").map(PathBuf::from).is_some_and(|h| ["Desktop", r"OneDrive\Desktop", r"OneDrive\Робочий стіл"].iter().any(|d| h.join(d).join(format!("{name}.lnk")).is_file()));
        return [
            k(".stl").and_then(|k| k.get_value::<String, _>("").ok()).is_some_and(|v| v == format!("{name}.Model")),
            k(&format!(r"SystemFileAssociations\.stl\shell\{name}")).is_some(),
            k(r".stl\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}").is_some(),
            desk,
        ];
    }
    #[cfg(not(windows))]
    { let _ = name; [true, true, true, false] }
}

/// Відкриває адресу так само, як вікно «Виконати». `explorer.exe` для `ms-settings:` з параметрами показує «Документи».
#[cfg(windows)]
fn shell_open(what: &str) -> bool {
    #[link(name = "shell32")]
    extern "system" {
        fn ShellExecuteW(hwnd: isize, verb: *const u16, file: *const u16, args: *const u16, dir: *const u16, show: i32) -> isize;
    }
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (w("open"), w(what));
    unsafe { ShellExecuteW(0, verb.as_ptr(), file.as_ptr(), std::ptr::null(), std::ptr::null(), 1) > 32 }
}

/// Чекає, поки закриється програма, яка запустила оновлення.
fn wait_for(pid: u32) {
    #[cfg(windows)]
    if pid != 0 {
        #[link(name = "kernel32")]
        extern "system" {
            fn OpenProcess(access: u32, inherit: i32, pid: u32) -> isize;
            fn WaitForSingleObject(h: isize, ms: u32) -> u32;
            fn CloseHandle(h: isize) -> i32;
        }
        unsafe {
            let h = OpenProcess(0x0010_0000, 0, pid);
            if h != 0 { WaitForSingleObject(h, 20_000); CloseHandle(h); }
        }
    }
    let _ = pid;
}

/// Перше завантаження бібліотеки CAD довге: захист Windows перевіряє чверть гігабайта. Хай почне, поки людина дивиться на «Готово».
/// Бібліотека не завантажується в цю програму, тож вікно не чекає: лише просимо Windows відобразити файл як програмний.
fn warm(dir: &Path) {
    #[cfg(windows)]
    if let Ok(f) = std::fs::File::open(dir.join("shybka_cad.dll")) {
        #[link(name = "kernel32")]
        extern "system" {
            fn CreateFileMappingW(file: *mut std::ffi::c_void, sec: *const u8, protect: u32, hi: u32, lo: u32, name: *const u16) -> isize;
            fn CloseHandle(h: isize) -> i32;
        }
        // PAGE_READONLY | SEC_IMAGE
        unsafe { let h = CreateFileMappingW(std::os::windows::io::AsRawHandle::as_raw_handle(&f), std::ptr::null(), 0x0100_0002, 0, 0, std::ptr::null()); if h != 0 { CloseHandle(h); } }
    }
    let _ = dir;
}

fn install(dir: &Path, args: &[String]) -> Result<(), String> {
    let exe = dir.join("shybka.exe");
    // Запущену програму Windows не дає відкрити на запис.
    let busy = |f: &Path| f.is_file() && std::fs::OpenOptions::new().write(true).open(f).is_err();
    if busy(&exe) { return Err(tr("Програма зараз відкрита. Закрийте всі її вікна й спробуйте ще раз.").into()); }
    if let Some((old, true)) = installed() {
        if busy(&old.join("oko3d.exe")) { return Err(tr("Oko3D зараз відкрито. Закрийте всі його вікна й спробуйте ще раз.").into()); }
    }
    let tmp = std::env::temp_dir().join(format!("shybka-setup-{}", std::process::id()));
    let run = || -> Result<std::process::ExitStatus, std::io::Error> {
        std::fs::create_dir_all(&tmp)?;
        let file = tmp.join("payload.exe");
        std::fs::write(&file, PAYLOAD)?;
        let mut cmd = std::process::Command::new(&file);
        cmd.arg("/S").args(args);
        // NSIS вимагає, щоб тека була останньою і без лапок навіть із пробілами.
        #[cfg(windows)]
        std::os::windows::process::CommandExt::raw_arg(&mut cmd, format!("/D={}", dir.display()));
        #[cfg(not(windows))]
        { cmd = std::process::Command::new("sleep"); cmd.arg("3"); }
        cmd.status()
    };
    let res = run();
    let _ = std::fs::remove_dir_all(&tmp);
    match res {
        Ok(s) if s.success() && (exe.is_file() || !cfg!(windows)) => Ok(()),
        Ok(_) => Err(tr("Не вдалося записати файли. Перевірте вільне місце (потрібно 300 МБ) і доступ до теки.").into()),
        Err(e) => Err(tf("Не вдалося запустити встановлення: {}", &[&e])),
    }
}

/// Знак програми: вікно з чотирьох скелець, за яким стоїть куб. `t` від 0 до 1 розсуває скельця.
fn pane(p: &Painter, c: Pos2, a: f32, t: f32) {
    let gap = a * 0.072 * t;
    let (r, w, h) = (a, a * 0.866, a * 0.5);
    let faces = [
        ([vec2(0.0, -r), vec2(w, -h), vec2(0.0, 0.0), vec2(-w, -h)], CREAM),
        ([vec2(-w, -h), vec2(0.0, 0.0), vec2(0.0, r), vec2(-w, h)], LOGO),
        ([vec2(w, -h), vec2(0.0, 0.0), vec2(0.0, r), vec2(w, h)], AMBER),
    ];
    for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
        let q = Rect::from_two_pos(c + vec2(sx * gap, sy * gap), c + vec2(sx * a, sy * a));
        let p = p.with_clip_rect(q);
        p.rect_filled(q, 0.0, GLASS);
        for (f, col) in &faces { p.add(Shape::convex_polygon(f.iter().map(|v| c + *v * 0.98).collect(), *col, Stroke::NONE)); }
    }
}

impl Setup {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut f = egui::FontDefinitions::empty();
        f.font_data.insert("r".into(), std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../../../assets/ui-400.ttf"))));
        f.font_data.insert("b".into(), std::sync::Arc::new(egui::FontData::from_static(include_bytes!("../../../assets/ui-600.ttf"))));
        f.families.insert(FontFamily::Proportional, vec!["r".into()]);
        f.families.insert(FontFamily::Monospace, vec!["r".into()]);
        f.families.insert(FontFamily::Name("b".into()), vec!["b".into()]);
        cc.egui_ctx.set_fonts(f);
        cc.egui_ctx.set_theme(egui::Theme::Dark);
        let old = installed();
        let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let [open, menu, thumb, desk] = old.as_ref().map_or([true, true, true, false], |o| current(if o.1 { "Oko3D" } else { "Shybka" }));
        let dir = match &old {
            Some((d, false)) => d.clone(),
            Some((d, true)) => d.parent().unwrap_or(d).join("Shybka"),
            None => base.join("Programs").join("Shybka"),
        };
        let mut s = Setup { step: Step::Choose, update: old.is_some(), dir, open, menu, thumb, desk, lang: None, picked: None, born: Instant::now(), auto: None };
        let mut a = std::env::args_os().skip(1);
        if s.update && a.next().is_some_and(|x| x == "--update") {
            let pid = a.next().and_then(|p| p.to_str()?.parse().ok()).unwrap_or(0);
            s.auto = Some(Auto { pid, model: a.next().map(PathBuf::from), begun: false });
        }
        s
    }
    fn button(ui: &egui::Ui, r: Rect, text: &str, main: bool) -> bool {
        let resp = ui.interact(r, ui.id().with(text), Sense::click());
        let hot = resp.hovered();
        let fill = match (main, hot) { (true, false) => YELLOW, (true, true) => c(255, 217, 64), (false, true) => HOVER, _ => PANEL };
        ui.painter().rect(r, 7.0, fill, if main { Stroke::NONE } else { Stroke::new(1.0_f32, BORDER) }, StrokeKind::Inside);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, bold(14.0), if main { INK } else { TEXT });
        if hot { ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
        resp.clicked()
    }
    fn option(ui: &egui::Ui, at: Pos2, w: f32, title: &str, note: &str, on: &mut bool) {
        let r = Rect::from_min_size(at, vec2(w, 46.0));
        let resp = ui.interact(r, ui.id().with(title), Sense::click());
        let p = ui.painter();
        if resp.hovered() { p.rect_filled(r, 7.0, c(62, 62, 65)); }
        p.text(at + vec2(12.0, 14.0), Align2::LEFT_CENTER, title, bold(13.5), TEXT);
        p.text(at + vec2(12.0, 32.0), Align2::LEFT_CENTER, note, font(12.0), DIM);
        let s = Rect::from_center_size(pos2(r.right() - 30.0, r.center().y), vec2(36.0, 20.0));
        p.rect_filled(s, 10.0, if *on { YELLOW } else { c(90, 90, 94) });
        p.circle_filled(pos2(if *on { s.right() - 10.0 } else { s.left() + 10.0 }, s.center().y), 7.0, if *on { INK } else { TEXT });
        if resp.clicked() { *on ^= true; }
    }
    /// Мова інсталятора й самої програми.
    fn language(&mut self, ui: &egui::Ui, right: Pos2) {
        let r = Rect::from_min_size(right - vec2(156.0, 0.0), vec2(156.0, 28.0));
        let p = ui.painter();
        p.rect_filled(r, 7.0, PANEL);
        for (i, (name, en)) in [("Українська", false), ("English", true)].into_iter().enumerate() {
            let w = [88.0, 68.0][i];
            let q = Rect::from_min_size(pos2(r.left() + 88.0 * i as f32, r.top()), vec2(w, 28.0));
            let resp = ui.interact(q, ui.id().with(name), Sense::click());
            let on = lang::english() == en;
            if on { p.rect_filled(q.shrink(2.0), 5.5, YELLOW); } else if resp.hovered() { p.rect_filled(q.shrink(2.0), 5.5, HOVER); ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand); }
            p.text(q.center(), Align2::CENTER_CENTER, name, if on { bold(12.0) } else { font(12.0) }, if on { INK } else { TEXT });
            if resp.clicked() && !on { lang::set(if en { "en" } else { "uk" }); self.lang = Some(en); ui.ctx().request_repaint(); }
        }
    }
    fn begin(&mut self, ctx: &egui::Context) {
        // Вибране тут діє і в програмі. Без вибору вона й далі йде за мовою Windows.
        if let (Some(en), Some(d)) = (self.lang, std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("Shybka"))) {
            let _ = std::fs::create_dir_all(&d);
            let _ = std::fs::write(d.join("lang.txt"), if en { "en" } else { "uk" });
        }
        let (tx, rx) = channel();
        let f = |k: &str, v: bool| format!("/{k}={}", v as u8);
        let args = vec![format!("/LANG={}", if lang::english() { "en" } else { "uk" }), f("OPEN", self.open), f("MENU", self.menu), f("THUMB", self.thumb), f("DESK", self.desk)];
        let (dir, ctx) = (self.dir.clone(), ctx.clone());
        let pid = self.auto.as_ref().map_or(0, |a| a.pid);
        std::thread::spawn(move || { wait_for(pid); let r = install(&dir, &args); let ok = r.is_ok(); let _ = tx.send(r); ctx.request_repaint(); if ok { warm(&dir); } });
        self.step = Step::Work(Instant::now(), rx);
    }
    fn run(&self, what: &str) {
        #[cfg(windows)]
        {
            if what.is_empty() {
                let mut c = std::process::Command::new(self.dir.join("shybka.exe"));
                if let Some(m) = self.auto.as_ref().and_then(|a| a.model.as_ref()) { c.arg(m); }
                let _ = c.spawn();
            }
            // Старіші Windows не знають сторінки окремої програми: тоді відкриваємо загальну.
            else if !shell_open(what) { shell_open("ms-settings:defaultapps"); }
        }
        let _ = what;
    }

    fn side(&self, ui: &egui::Ui, full: Rect) {
        let r = Rect::from_min_size(full.min, vec2(SIDE, full.height()));
        let p = ui.painter().with_clip_rect(r);
        p.rect_filled(r, 0.0, PANEL);
        // Підлога з перспективою, як у самій програмі.
        let (hz, cx) = (r.top() + 262.0, r.center().x);
        for i in -14..=14 {
            let s = Stroke::new(1.0_f32, if i % 5 == 0 { c(68, 68, 71) } else { c(52, 52, 55) });
            p.line_segment([pos2(cx + i as f32 * 9.0, hz), pos2(cx + i as f32 * 62.0, r.bottom())], s);
        }
        for i in 0..12 {
            let y = hz + (r.bottom() - hz) * (1.0 / (1.0 + (11 - i) as f32 * 0.42));
            p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0_f32, if i % 5 == 1 { c(68, 68, 71) } else { c(52, 52, 55) }));
        }
        for i in 0..40 { let y = hz + i as f32 * 1.6; p.hline(r.x_range(), y, Stroke::new(1.8_f32, PANEL.gamma_multiply(1.0 - i as f32 / 40.0))); }
        // Скельця шибки роз'їжджаються на старті.
        let t = (self.born.elapsed().as_secs_f32() / 0.45).min(1.0);
        if t < 1.0 { ui.ctx().request_repaint(); }
        pane(&p, pos2(cx, r.top() + 132.0), 70.0, 1.0 - (1.0 - t).powi(3));
        p.text(pos2(cx, r.top() + 226.0), Align2::CENTER_CENTER, "Shybka", bold(32.0), TEXT);
        p.text(pos2(cx, r.top() + 256.0), Align2::CENTER_CENTER, tr("Переглядач 3D-моделей"), font(13.5), DIM);
        p.text(pos2(cx, r.bottom() - 20.0), Align2::CENTER_CENTER, tf("Версія {}  ·  by gato", &[&env!("CARGO_PKG_VERSION")]), font(11.5), DIM);
    }
}

impl eframe::App for Setup {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if let Some(d) = self.picked.as_ref().and_then(|r| r.try_recv().ok()) {
            // Завжди власна підтека, щоб не змішатися з чужими файлами.
            self.dir = if d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("shybka")) { d } else { d.join("Shybka") };
            self.picked = None;
        }
        if self.auto.as_ref().is_some_and(|a| !a.begun) {
            if let Some(a) = &mut self.auto { a.begun = true; }
            self.begin(ctx);
        }
        if self.auto.is_some() && matches!(self.step, Step::Done) {
            self.run("");
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            self.auto = None;
        }
        if let Step::Work(_, rx) = &self.step {
            match rx.try_recv() {
                Ok(Ok(())) => self.step = Step::Done,
                Ok(Err(e)) => self.step = Step::Failed(e),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.step = Step::Failed(tr("Встановлення перервалося.").into()),
                Err(_) => ctx.request_repaint_after(Duration::from_millis(16)),
            }
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(BG)).show(ctx, |ui| {
            let full = ui.max_rect();
            // Вікно без рамки: тягнеться за будь-яке вільне місце.
            if ui.interact(full, ui.id().with("drag"), Sense::drag()).drag_started() { ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag); }
            self.side(ui, full);
            let (x, w) = (full.left() + SIDE + 30.0, full.width() - SIDE - 60.0);
            let at = |y: f32| pos2(x, full.top() + y);
            let p = ui.painter().clone();
            let text = |y: f32, s: &str, col| { let g = p.layout(s.into(), font(13.5), col, w); let h = g.size().y; p.galley(at(y), g, col); h };
            let working = matches!(self.step, Step::Work(..));
            if !working {
                let r = Rect::from_min_size(pos2(full.right() - 44.0, full.top() + 8.0), vec2(34.0, 30.0));
                let resp = ui.interact(r, ui.id().with("close"), Sense::click());
                if resp.hovered() { p.rect_filled(r, 6.0, HOVER); }
                let (m, s) = (r.center(), Stroke::new(1.6_f32, if resp.hovered() { TEXT } else { DIM }));
                p.line_segment([m + vec2(-5.0, -5.0), m + vec2(5.0, 5.0)], s);
                p.line_segment([m + vec2(-5.0, 5.0), m + vec2(5.0, -5.0)], s);
                if resp.clicked() || ctx.input(|i| i.key_pressed(egui::Key::Escape)) { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
            }
            if matches!(self.step, Step::Choose) { self.language(ui, pos2(full.right() - 52.0, full.top() + 9.0)); }
            let foot = full.bottom() - 68.0 - full.top();
            let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
            let mut next = None;
            match &self.step {
                Step::Choose => {
                    p.text(at(42.0), Align2::LEFT_CENTER, if self.update { tr("Оновлення") } else { tr("Встановлення") }, bold(22.0), TEXT);
                    let (ox, ow) = (pos2(x - 12.0, full.top() + 70.0), w + 24.0);
                    Self::option(ui, ox, ow, tr("Відкривати подвійним клацанням"), tr("STL, 3MF, OBJ, STEP, FBX та інші моделі"), &mut self.open);
                    Self::option(ui, ox + vec2(0.0, 50.0), ow, tr("Пункт у меню правої кнопки"), tr("«Відкрити в Shybka» для файлів моделей"), &mut self.menu);
                    Self::option(ui, ox + vec2(0.0, 100.0), ow, tr("Прев'ю у Провіднику"), tr("Сама модель замість значка файлу"), &mut self.thumb);
                    Self::option(ui, ox + vec2(0.0, 150.0), ow, tr("Ярлик на робочому столі"), tr("У меню «Пуск» він буде в будь-якому разі"), &mut self.desk);
                    p.text(at(294.0), Align2::LEFT_CENTER, tr("Тека"), font(12.0), DIM);
                    let r = Rect::from_min_size(at(306.0), vec2(w - if self.update { 0.0 } else { 104.0 }, 34.0));
                    p.rect(r, 7.0, PANEL, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
                    let path = self.dir.display().to_string();
                    let mut job = egui::text::LayoutJob::simple_singleline(path, font(12.5), TEXT);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 22.0);
                    let g = p.layout_job(job);
                    p.galley(pos2(r.left() + 11.0, r.center().y - g.size().y * 0.5), g, TEXT);
                    if !self.update && Self::button(ui, Rect::from_min_size(pos2(r.right() + 8.0, r.top()), vec2(96.0, 34.0)), tr("Змінити"), false) && self.picked.is_none() {
                        let (tx, rx) = channel();
                        let ctx = ctx.clone();
                        std::thread::spawn(move || { if let Some(d) = rfd::FileDialog::new().set_title(tr("Куди встановити Shybka")).pick_folder() { let _ = tx.send(d); } drop(tx); ctx.request_repaint(); });
                        self.picked = Some(rx);
                    }
                    if self.picked.as_ref().is_some_and(|r| matches!(r.try_recv(), Err(std::sync::mpsc::TryRecvError::Disconnected))) { self.picked = None; }
                    p.text(at(foot + 20.0), Align2::LEFT_CENTER, tr("Займе 300 МБ"), font(12.5), DIM);
                    if Self::button(ui, Rect::from_min_size(pos2(x + w - 160.0, full.top() + foot), vec2(160.0, 40.0)), if self.update { tr("Оновити") } else { tr("Встановити") }, true) || enter { next = Some(0); }
                }
                Step::Work(t0, _) => {
                    p.text(at(42.0), Align2::LEFT_CENTER, if self.update { tr("Оновлюю") } else { tr("Встановлюю") }, bold(22.0), TEXT);
                    text(74.0, tr("Розпаковую програму. Зазвичай це до пів хвилини."), DIM);
                    let bar = Rect::from_min_size(at(190.0), vec2(w, 6.0));
                    p.rect_filled(bar, 3.0, PANEL);
                    let t = t0.elapsed().as_secs_f32() * 0.75 % 1.0;
                    let e = t * t * (3.0 - 2.0 * t);
                    let (a, b) = ((e * 1.35 - 0.35).max(0.0), (e * 1.35).min(1.0));
                    p.rect_filled(Rect::from_x_y_ranges((bar.left() + w * a)..=(bar.left() + w * b), bar.y_range()), 3.0, YELLOW);
                    p.text(at(214.0), Align2::LEFT_CENTER, tf("{} с", &[&t0.elapsed().as_secs()]), font(12.5), DIM);
                }
                Step::Done => {
                    p.circle_filled(at(44.0) + vec2(14.0, 0.0), 14.0, YELLOW);
                    let m = at(44.0) + vec2(14.0, 0.0);
                    p.add(Shape::line(vec![m + vec2(-6.0, 0.5), m + vec2(-1.5, 5.0), m + vec2(6.5, -4.5)], Stroke::new(2.4_f32, INK)));
                    p.text(at(44.0) + vec2(40.0, 0.0), Align2::LEFT_CENTER, if self.update { tr("Оновлено") } else { tr("Готово") }, bold(22.0), TEXT);
                    let h = text(84.0, tr("Shybka вже на комп'ютері. Програма є в меню «Пуск»."), TEXT);
                    if self.open {
                        text(84.0 + h + 16.0, tr("Якщо моделі й далі відкриває інша програма, виберіть Shybka у налаштуваннях Windows. Змінити це замість вас Windows не дозволяє."), DIM);
                        if Self::button(ui, Rect::from_min_size(at(84.0 + h + 92.0), vec2(232.0, 36.0)), tr("Відкрити налаштування"), false) { self.run("ms-settings:defaultapps?registeredAppUser=Shybka"); }
                    }
                    if Self::button(ui, Rect::from_min_size(pos2(x + w - 180.0, full.top() + foot), vec2(180.0, 40.0)), tr("Запустити Shybka"), true) || enter { next = Some(1); }
                }
                Step::Failed(e) => {
                    p.text(at(42.0), Align2::LEFT_CENTER, tr("Не вдалося встановити"), bold(22.0), TEXT);
                    text(78.0, e, WARN);
                    if Self::button(ui, Rect::from_min_size(pos2(x + w - 160.0, full.top() + foot), vec2(160.0, 40.0)), tr("Спробувати ще"), true) || enter { next = Some(0); }
                }
            }
            match next { Some(0) => self.begin(ctx), Some(_) => { self.run(""); ctx.send_viewport_cmd(egui::ViewportCommand::Close); } None => {} }
            p.rect_stroke(full, 0.0, Stroke::new(1.0_f32, BORDER), StrokeKind::Inside);
        });
    }
}

fn main() {
    // Мова, вибрана в самій програмі, а під час першого встановлення - мова Windows.
    let chosen = std::env::var_os("APPDATA").map(PathBuf::from).and_then(|d| std::fs::read_to_string(d.join("Shybka").join("lang.txt")).ok()).unwrap_or_default();
    lang::set(chosen.trim());
    let icon = egui::IconData { rgba: include_bytes!("../../../assets/icon.rgba").to_vec(), width: 64, height: 64 };
    let opt = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(tr("Встановлення Shybka")).with_inner_size(SIZE).with_resizable(false).with_maximize_button(false).with_decorations(false).with_icon(icon),
        centered: true,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    if eframe::run_native("shybka-setup", opt, Box::new(|cc| Ok(Box::new(Setup::new(cc))))).is_err() {
        // Без графіки показуємо звичайний майстер самого пакета.
        let f = std::env::temp_dir().join("shybka-payload.exe");
        if std::fs::write(&f, PAYLOAD).is_ok() { let _ = std::process::Command::new(&f).status(); let _ = std::fs::remove_file(&f); }
    }
}
