//! Верхній ряд із меню та вікно налаштувань.
use crate::gl::Frame;
use crate::icons::{self, Icon};
use crate::lang::{self, msg, tf, tr};
use crate::*;
use crate::update::State;
use shybka_core::export;

#[derive(Clone, Copy, PartialEq)]
pub enum Menu { None, Apps, Save, Shot, Settings, Fils, Plates, News, Help, Crash }
#[derive(Clone, Copy, PartialEq)]
pub enum Shot { Copy, Save }
/// Стан прев'ю у Провіднику.
#[derive(Clone, Copy, PartialEq)]
pub enum Previews { Unknown, Busy, Fixing, Confirm, Good, Bad, Off, Absent }
impl Previews {
    /// Коди відповідей із `shybka-preview`.
    pub fn from(code: i32) -> Self { match code { 0 | 10 => Self::Good, 20 => Self::Bad, 30 => Self::Off, 40 => Self::Absent, _ => Self::Unknown } }
}
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const W: f32 = 352.0;
/// Ширина перемикача в рядку налаштувань.
const PICK: f32 = 222.0;
fn now() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }

fn bold(z: f32) -> FontId { FontId::new(z, FontFamily::Name("b".into())) }

impl App {
    pub fn toggle(&mut self, m: Menu) { self.menu = if self.menu == m { Menu::None } else { m }; }
    /// Закриває меню клацанням повз нього.
    pub fn dismiss(&mut self, ctx: &egui::Context, area: Rect, bar: Rect) {
        self.at.menu = Some(area);
        if ctx.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|q| !area.contains(q) && !bar.contains(q))) { self.menu = Menu::None; }
    }
    pub fn say(&mut self, text: String, bad: bool) { self.toast = Some((text, bad, Instant::now())); }

    /// Рядок меню зі значком і поясненням праворуч.
    fn row(&self, ui: &mut egui::Ui, w: f32, icon: Icon, text: &str, note: &str) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 32.0), Sense::click());
        if resp.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 19.0, r.center().y), vec2(17.0, 17.0)), icon, p.icon, p.accent);
        ui.painter().text(pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, text, FontId::proportional(13.0), p.text);
        ui.painter().text(pos2(r.right() - 10.0, r.center().y), Align2::RIGHT_CENTER, note, FontId::proportional(12.0), p.dim);
        resp.clicked()
    }

    /// Відкрити й зберегти: ліворуч від перемикача, а без моделі сама кнопка «Відкрити».
    pub fn top(&mut self, ctx: &egui::Context) {
        let has = self.doc.is_some();
        // Без моделі тут сама кнопка «Відкрити», а поруч, якщо є що гортати, перемикач.
        let x = if has { self.span(ctx).0 } else { (ctx.content_rect().width() * 0.5).round() - if self.files.len() > 1 { 174.0 } else { 22.0 } };
        let bar = egui::Area::new("top".into()).fixed_pos(pos2(x, 10.0)).show(ctx, |ui| self.card().show(ui, |ui| ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if self.btn(ui, Icon::Open, false, tr("Відкрити файл (O)")) { self.menu = Menu::None; self.dialog(); }
            if has && self.btn(ui, Icon::Save, self.menu == Menu::Save, tr("Зберегти як (Ctrl+S)")) { self.toggle(Menu::Save); }
        }))).response.rect;
        if !has || self.menu != Menu::Save { return; }
        let mut pick = None;
        let area = egui::Area::new("save_menu".into()).order(egui::Order::Foreground).pivot(Align2::CENTER_TOP).fixed_pos(pos2(bar.center().x, bar.bottom() + 8.0)).show(ctx, |ui| self.card().inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (e, n) in [("stl", "для друку"), ("3mf", "з кольорами й деталями"), ("obj", "для 3D-програм"), ("ply", "з кольорами")] {
                if self.row(ui, 244.0, Icon::Save, &e.to_uppercase(), tr(n)) { pick = Some(e); }
            }
            if self.doc.as_ref().is_some_and(|d| d.items.iter().any(|i| i.part.role == Role::Normal && !self.view.body(i))) {
                let (r, _) = ui.allocate_exact_size(vec2(244.0, 24.0), Sense::hover());
                ui.painter().text(r.center(), Align2::CENTER_CENTER, tr("Приховані деталі не зберігаються"), FontId::proportional(12.0), self.pal().dim);
            }
        })).response.rect;
        if let Some(e) = pick { self.menu = Menu::None; self.save_as(e); } else { self.dismiss(ctx, area, bar); }
    }

    fn save_as(&mut self, ext: &'static str) {
        let Some(d) = &self.doc else { return };
        let parts: Vec<Arc<Part>> = d.items.iter().filter(|i| self.view.body(i)).map(|i| i.part.clone()).collect();
        if parts.is_empty() { return; }
        let (m, tx) = (self.model(), self.tx.clone());
        let (dir, stem) = (d.path.parent().map(Path::to_path_buf), d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        std::thread::spawn(move || {
            let mut f = rfd::FileDialog::new().set_title(tr("Зберегти модель")).add_filter(ext.to_uppercase(), &[ext]).set_file_name(format!("{stem}.{ext}"));
            if let Some(d) = dir { f = f.set_directory(d); }
            let Some(p) = f.save_file() else { return };
            // Інше розширення, вписане вручну, має сенс, лише якщо ми вміємо такий формат.
            let p = if export::FORMATS.contains(&load::ext(&p).as_str()) { p } else { PathBuf::from(format!("{}.{ext}", p.display())) };
            post(&tx, Msg::Note(tr("Зберігаю…").into(), false));
            let refs: Vec<&Part> = parts.iter().map(|p| &**p).collect();
            post(&tx, match export::save(&p, &refs, m) { Ok(()) => Msg::Note(tf("Збережено: {}", &[&short(&fname(&p))]), false), Err(e) => Msg::Note(tf("Не вдалося зберегти: {}", &[&e]), true) });
        });
    }

    /// Знімок: у правому куті, дзеркально до шестерні в лівому.
    pub fn camera(&mut self, ctx: &egui::Context) {
        if self.doc.is_none() { return; }
        let bar = egui::Area::new("shot".into()).anchor(Align2::RIGHT_TOP, vec2(-10.0, 10.0)).show(ctx, |ui| self.card().show(ui, |ui| if self.btn(ui, Icon::Shot, self.menu == Menu::Shot, tr("Скріншот (Ctrl+C - у буфер)")) { self.toggle(Menu::Shot); })).response.rect;
        if self.menu != Menu::Shot { return; }
        let mut pick = None;
        let area = egui::Area::new("shot_menu".into()).order(egui::Order::Foreground).pivot(Align2::RIGHT_TOP).fixed_pos(pos2(bar.right(), bar.bottom() + 8.0)).show(ctx, |ui| self.card().inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let p = self.pal();
            for (name, icon, clear) in [("Скріншот", Icon::Shot, false), ("Без фону", Icon::Clear, true)] {
                let (r, resp) = ui.allocate_exact_size(vec2(216.0, 36.0), Sense::click());
                let spot = |x: f32| Rect::from_center_size(pos2(r.right() - x, r.center().y), vec2(30.0, 28.0));
                let save = ui.interact(spot(19.0), ui.id().with((name, "save")), Sense::click());
                let copy = ui.interact(spot(53.0), ui.id().with((name, "copy")), Sense::click());
                if resp.hovered() || save.hovered() || copy.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.left() + 19.0, r.center().y), vec2(18.0, 18.0)), icon, p.icon, p.accent);
                ui.painter().text(pos2(r.left() + 38.0, r.center().y), Align2::LEFT_CENTER, tr(name), FontId::proportional(13.0), p.text);
                for (b, i) in [(&save, Icon::Save), (&copy, Icon::Copy)] {
                    if b.hovered() { ui.painter().rect_filled(b.rect, 5.0, p.border); }
                    icons::paint(ui.painter(), Rect::from_center_size(b.rect.center(), vec2(17.0, 17.0)), i, p.icon, p.accent);
                }
                // Клацання по назві - найчастіша дія: у буфер.
                if save.on_hover_text(tr("Зберегти PNG")).clicked() { pick = Some((Shot::Save, clear)); }
                else if copy.on_hover_text(tr("Скопіювати в буфер")).clicked() || resp.clicked() { pick = Some((Shot::Copy, clear)); }
            }
        })).response.rect;
        if pick.is_some() { self.shot = pick; self.menu = Menu::None; } else { self.dismiss(ctx, area, bar); }
    }
    /// Малює сцену вдвічі більшою, ніж на екрані, без панелей.
    pub fn take_shot(&mut self, ctx: &egui::Context, gl: &eframe::glow::Context) {
        let Some((how, clear)) = self.shot.take() else { return };
        let Some((f, (w, h))) = self.frame.clone() else { return };
        let k = (4096.0 / w.max(h) as f32).clamp(1.0, 2.0);
        let f = if clear { Frame { clear: true, grid: None, shadow: None, ..f } } else { f };
        let mut ren = self.ren.lock().unwrap();
        let (w, h) = ren.snapshot_size(gl, ((w as f32 * k) as i32, (h as f32 * k) as i32));
        let px = ren.snapshot(gl, &f, (w, h));
        drop(ren);
        let Some(px) = px else { self.say(tr("Не вдалося зробити скріншот").into(), true); return };
        if how == Shot::Copy {
            ctx.copy_image(egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px));
            self.say(tr("Скріншот скопійовано").into(), false);
            return;
        }
        let Some(d) = &self.doc else { return };
        #[cfg(feature = "mobile")]
        {
            let (name, how, tx) = (d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), self.phone.how, self.tx.clone());
            std::thread::spawn(move || {
                let Some(f) = droid::out(&format!("{name}.png")) else { return };
                let res = export::png(w as u32, h as u32, &px).ok_or_else(|| "PNG".to_string()).and_then(|b| std::fs::write(&f, b).map_err(|e| e.to_string()));
                match res { Ok(()) => droid::send(&f, how), Err(e) => post(&tx, Msg::Note(tf("Не вдалося зберегти: {}", &[&e]), true)) }
            });
            return;
        }
        let (dir, name, tx) = (d.path.parent().map(Path::to_path_buf), d.path.file_stem().unwrap_or_default().to_string_lossy().into_owned(), self.tx.clone());
        std::thread::spawn(move || {
            let mut f = rfd::FileDialog::new().set_title(tr("Зберегти скріншот")).add_filter("PNG", &["png"]).set_file_name(format!("{name}.png"));
            if let Some(d) = dir { f = f.set_directory(d); }
            let Some(p) = f.save_file() else { return };
            let p = if load::ext(&p) == "png" { p } else { PathBuf::from(format!("{}.png", p.display())) };
            let res = export::png(w as u32, h as u32, &px).ok_or_else(|| "PNG".to_string()).and_then(|b| std::fs::write(&p, b).map_err(|e| e.to_string()));
            post(&tx, match res { Ok(()) => Msg::Note(tf("Збережено: {}", &[&short(&fname(&p))]), false), Err(e) => Msg::Note(tf("Не вдалося зберегти: {}", &[&e]), true) });
        });
    }

    // ---------- останні файли ----------

    /// Заголовок, три кнопки вигляду й самі файли: плитками або списком.
    pub fn recents(&mut self, ui: &mut egui::Ui) {
        use crate::recent::{self, View};
        let p = self.pal();
        ui.add_space(14.0);
        ui.label(RichText::new(tr("Останні файли")).font(bold(13.5)).color(p.text));
        ui.add_space(4.0);
        let (r, _) = ui.allocate_exact_size(vec2(100.0, 30.0), Sense::hover());
        let mut pick = None;
        {
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::left_to_right(egui::Align::Center)));
            ui.spacing_mut().item_spacing.x = 2.0;
            for (v, i, t) in [(View::Tiles, Icon::Tiles, "Плитками"), (View::List, Icon::List, "Списком"), (View::Off, Icon::EyeOff, "Не показувати й стерти список")] {
                if self.btn(&mut ui, i, self.recent_view == v, tr(t)) { pick = Some(v); }
            }
        }
        if let Some(v) = pick.filter(|v| *v != self.recent_view) {
            self.recent_view = v;
            v.save();
            if v == View::Off { self.recent.clear(); recent::forget(); }
        }
        if self.recent_view == View::Off || self.recent.is_empty() { return; }
        ui.add_space(8.0);
        let mut open = None;
        let tip = |p: &Path| format!("{}\n{}", fname(p), p.parent().map(|d| d.to_string_lossy()).unwrap_or_default());
        let name = |ui: &egui::Ui, p: &Path, w: f32, col| egui::WidgetText::from(RichText::new(fname(p)).size(12.5).color(col)).into_galley(ui, Some(egui::TextWrapMode::Truncate), w, egui::TextStyle::Body);
        let full = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        if self.recent_view == View::List {
            ui.spacing_mut().item_spacing.y = 2.0;
            for (f, shot) in &self.recent {
                let (r, resp) = ui.allocate_exact_size(vec2(TILE * 3.0 + 16.0, 28.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
                let pic = Rect::from_center_size(pos2(r.left() + 18.0, r.center().y), vec2(22.0, 22.0));
                if let Some(t) = shot { ui.painter().image(t.id(), pic, full, Color32::WHITE); } else { icons::paint(ui.painter(), pic.shrink(2.0), Icon::Edges, p.dim, p.dim); }
                let g = name(ui, f, 250.0, p.text);
                ui.painter().galley(pos2(r.left() + 38.0, r.center().y - g.size().y * 0.5), g, p.text);
                let dir = f.parent().and_then(|d| d.file_name()).unwrap_or_default().to_string_lossy().into_owned();
                let g = egui::WidgetText::from(RichText::new(dir).size(12.0).color(p.dim)).into_galley(ui, Some(egui::TextWrapMode::Truncate), 150.0, egui::TextStyle::Body);
                ui.painter().galley(pos2(r.right() - 10.0 - g.size().x, r.center().y - g.size().y * 0.5), g, p.dim);
                if resp.on_hover_text(tip(f)).clicked() { open = Some(f.clone()); }
            }
        } else {
            // У низькому вікні плитки нижчі, а якщо й так тісно, лишається один ряд.
            let room = ui.ctx().content_rect().height() - 390.0;
            let two = self.recent.len() > 3 && room >= 148.0;
            let h = (if two { (room - 8.0) * 0.5 } else { room }).clamp(70.0, 130.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            for row in self.recent.chunks(3).take(if two { 2 } else { 1 }) {
                let n = row.len() as f32;
                let (line, _) = ui.allocate_exact_size(vec2(n * TILE + (n - 1.0) * 8.0, h), Sense::hover());
                for (k, (f, shot)) in row.iter().enumerate() {
                    let r = Rect::from_min_size(pos2(line.left() + k as f32 * (TILE + 8.0), line.top()), vec2(TILE, h));
                    let resp = ui.interact(r, ui.id().with(("recent", f)), Sense::click());
                    ui.painter().rect(r, 7.0, if resp.hovered() { p.border } else { p.hover }, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                    let side = h - 32.0;
                    let pic = Rect::from_center_size(pos2(r.center().x, r.top() + 5.0 + side * 0.5), vec2(side, side));
                    if let Some(t) = shot { ui.painter().image(t.id(), pic, full, Color32::WHITE); } else { icons::paint(ui.painter(), Rect::from_center_size(pic.center(), vec2(32.0, 32.0)), Icon::Edges, p.dim, p.dim); }
                    let g = name(ui, f, TILE - 16.0, p.text);
                    ui.painter().galley(pos2(r.center().x - g.size().x * 0.5, r.bottom() - 15.0 - g.size().y * 0.5), g, p.text);
                    if resp.on_hover_text(tip(f)).clicked() { open = Some(f.clone()); }
                }
            }
        }
        if let Some(f) = open { self.open(&ui.ctx().clone(), f, true); }
    }

    // ---------- налаштування ----------

    fn run_previews(&mut self, arg: &'static str, asked: bool) {
        self.previews = if arg == "--previews-fix" { Previews::Fixing } else { Previews::Busy };
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            if let Some(c) = std::env::var("SHYBKA_PREVIEWS").ok().and_then(|s| s.parse().ok()) { return post(&tx, Msg::Previews(c, asked)); }
            let mut c = sys::helper(arg);
            if arg == "--previews-undo" { c = sys::helper("--previews-check"); }
            post(&tx, Msg::Previews(c.unwrap_or(-1), asked));
        });
    }
    /// Одна тиха перевірка після встановлення чи оновлення.
    pub fn previews_at_start(&mut self) {
        if !cfg!(windows) && std::env::var_os("SHYBKA_PREVIEWS").is_none() { return; }
        let s = setting("previews");
        if let Some((v, c)) = s.split_once(' ') { if v == VERSION { self.previews = Previews::from(c.parse().unwrap_or(-1)); return; } }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            // Спершу хай відкриється модель.
            std::thread::sleep(std::time::Duration::from_secs(3));
            let c = std::env::var("SHYBKA_PREVIEWS").ok().and_then(|s| s.parse().ok()).or_else(|| sys::helper("--previews-check"));
            post(&tx, Msg::Previews(c.unwrap_or(-1), false));
        });
    }
    pub fn previews_answer(&mut self, code: i32, asked: bool) {
        let fixing = self.previews == Previews::Fixing;
        self.previews = Previews::from(code);
        save_setting("previews", &format!("{VERSION} {code}"));
        self.repaired = sys::repaired();
        if fixing {
            let ok = self.previews == Previews::Good;
            self.say(tr(if ok { "Прев'ю у Провіднику працюють" } else { "Полагодити прев'ю не вдалося" }).into(), !ok);
        } else if !asked && self.previews == Previews::Bad { self.say(tr("Прев'ю у Провіднику не працюють. Полагодити можна в налаштуваннях").into(), true); }
    }

    pub fn set_pivot(&mut self, n: usize) { (self.pivot, self.pin) = (n as u8, None); save_setting("pivot", &n.to_string()); }
    pub fn settings(&mut self, ctx: &egui::Context) {
        let p = self.pal();
        let alert = if self.previews == Previews::Bad { Some(p.warn) } else { self.fresh.as_ref().map(|_| YELLOW) };
        let bar = egui::Area::new("gear".into()).anchor(Align2::LEFT_TOP, vec2(10.0, 10.0)).show(ctx, |ui| {
            let r = self.card().show(ui, |ui| if self.btn(ui, Icon::Gear, self.menu == Menu::Settings, tr("Налаштування")) { self.toggle(Menu::Settings); }).response.rect;
            if let Some(col) = alert { ui.painter().circle(r.right_top() + vec2(-9.0, 9.0), 4.0, col, Stroke::new(1.5_f32, p.panel)); }
        }).response.rect;
        if self.menu != Menu::Settings { return; }
        if self.gpus.is_none() && !self.gpus_asked {
            self.gpus_asked = true;
            let tx = self.tx.clone();
            std::thread::spawn(move || post(&tx, Msg::Gpus(sys::gpus())));
        }
        if self.previews == Previews::Unknown && !self.previews_asked && (cfg!(windows) || std::env::var_os("SHYBKA_PREVIEWS").is_some()) { self.previews_asked = true; self.run_previews("--previews-check", true); }
        // У низькому вікні налаштування гортаються.
        let room = (self.at.floor(10.0..W + 40.0, ctx.content_rect().height()) - bar.bottom() - 38.0).max(160.0);
        let area = egui::Area::new("settings".into()).order(egui::Order::Foreground).fixed_pos(pos2(bar.left(), bar.bottom() + 8.0)).show(ctx, |ui| self.card().inner_margin(Margin { left: 14, right: 5, top: 14, bottom: 14 }).show(ui, |ui| egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
            ui.set_width(W + 9.0); // смужка гортання стоїть поруч із кнопками, а не на них
            ui.spacing_mut().item_spacing.y = 6.0;
            let line = |ui: &mut egui::Ui| { ui.add_space(3.0); ui.add_sized(vec2(W, 1.0), egui::Separator::default().horizontal().spacing(1.0)); ui.add_space(3.0); };

            // Нова версія - угорі, щоб її не шукати. Решту часу оновлення внизу.
            if self.fresh.is_some() { self.updates(ui); line(ui); }
            ui.spacing_mut().item_spacing.y = 4.0;
            if let Some(n) = self.pick_row(ui, tr("Тема"), &[tr("Темна"), tr("Нічна"), tr("Світла")], self.theme.index()) { self.set_theme(ctx, n); }
            if let Some(n) = self.pick_row(ui, tr("Проєкція"), &[tr("Перспектива"), tr("Паралельна")], self.cam.ortho as usize) { self.set_ortho(n == 1); }
            if let Some(n) = self.pick_row(ui, tr("При відкритті"), &[tr("Кнопки"), tr("Лише модель")], self.clean as usize) {
                self.set_clean(n == 1);
                if n == 1 { self.say(tr("Панелі з'являться, коли підвести курсор до краю вікна").into(), false); }
            }
            if self.switch_row(ui, tr("Сітка на підлозі"), self.grid) { self.set_grid(!self.grid); }
            line(ui);
            if let Some(n) = self.pick_row(ui, tr("Якість"), &[tr("Швидко"), tr("Баланс"), tr("Якісно")], self.quality as usize) { self.quality = n as u8; save_setting("quality", &n.to_string()); self.ren.lock().unwrap().set_quality(n as u8); }
            if let Some(n) = self.pick_row(ui, tr("Центр обертання"), &[tr("Звичайно"), tr("Модель"), tr("Курсор")], self.pivot as usize) { self.set_pivot(n); }
            if let Some(n) = self.pick_row(ui, tr("Миша"), &[tr("Звичайна"), tr("Навпаки")], self.swap as usize) {
                self.swap = n == 1;
                save_setting("mouse", if self.swap { "swap" } else { "normal" });
                self.say(tr(if self.swap { "Ліва кнопка пересуває, права обертає" } else { "Ліва кнопка обертає, середня пересуває" }).into(), false);
            }
            let card = { let r = self.ren.lock().unwrap(); r.card.split("/PCIe").next().unwrap_or_default().to_string() };
            match self.gpus.clone() {
                Some((low, high)) if !high.is_empty() => {
                    if let Some(n) = self.pick_row(ui, tr("Відеокарта"), &[tr("Авто"), tr("Вбудована"), tr("Окрема")], self.gpu as usize) { self.gpu = n as u8; sys::set_gpu(self.gpu); }
                    if self.gpu != self.gpu_start {
                        self.side_note(ui, match self.gpu { 1 => &low, 2 => &high, _ => tr("Вирішує Windows") });
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(W - 118.0, 28.0), Sense::hover());
                            ui.painter().with_clip_rect(r).text(r.left_center(), Align2::LEFT_CENTER, tr("Зміниться після перезапуску"), FontId::proportional(12.0), p.dim);
                            ui.spacing_mut().item_spacing.x = 0.0;
                            if self.action(ui, tr("Перезапустити"), 110.0, true) && sys::restart(self.current.as_deref()) { ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                        });
                    } else { self.side_note(ui, &tf("Зараз: {}", &[&card])); }
                }
                Some(_) => self.word_row(ui, tr("Відеокарта"), &card, p.dim),
                None => self.word_row(ui, tr("Відеокарта"), tr("Шукаю…"), p.dim),
            }
            self.zoom_row(ui);
            const LANGS: [&str; 3] = ["auto", "uk", "en"];
            let now = LANGS.iter().position(|l| *l == setting("lang")).unwrap_or(0);
            if let Some(n) = self.pick_row(ui, tr("Мова"), &[tr("Авто"), "Українська", "English"], now) {
                save_setting("lang", LANGS[n]);
                lang::set(LANGS[n]);
                self.retitle(ctx);
            }

            if self.previews != Previews::Unknown {
                line(ui);
                let (text, col) = match self.previews {
                    Previews::Busy => ("Перевіряю…", p.dim), Previews::Fixing => ("Лагоджу…", p.dim), Previews::Good => ("Працюють", p.text),
                    Previews::Off => ("Вимкнені у Windows", p.warn), Previews::Absent => ("Вимкнені", p.dim), _ => ("Не працюють", p.warn),
                };
                self.word_row(ui, tr("Прев'ю у Провіднику"), tr(text), col);
                match self.previews {
                    Previews::Bad | Previews::Off => if self.action(ui, tr(if self.previews == Previews::Off { "Увімкнути" } else { "Полагодити" }), W, true) { self.previews = Previews::Confirm; },
                    Previews::Confirm => {
                        self.note(ui, tr("Провідник закриється на кілька секунд"));
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if self.action(ui, tr("Продовжити"), (W - 8.0) * 0.5, true) { self.run_previews("--previews-fix", true); }
                            else if self.action(ui, tr("Скасувати"), (W - 8.0) * 0.5, false) { self.previews = Previews::from(setting("previews").split(' ').nth(1).and_then(|c| c.parse().ok()).unwrap_or(20)); }
                        });
                    }
                    Previews::Good if self.repaired => if self.action(ui, tr("Прибрати ремонт"), W, false) { self.run_previews("--previews-undo", true); },
                    _ => {}
                }
            }
            line(ui);
            if self.action(ui, tr("Клавіші й миша"), W, false) { self.menu = Menu::Help; }
            ui.add_space(2.0);
            if self.fresh.is_none() && update::supported() { return self.updates(ui); }
            // Номер версії відкриває «Що нового».
            let (r, resp) = ui.allocate_exact_size(vec2(W, 16.0), Sense::click());
            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("Shybka {VERSION}  ·  by gato"), FontId::proportional(12.5), if resp.hovered() { p.text } else { p.dim });
            if resp.on_hover_text(tr("Що нового")).clicked() { self.menu = Menu::News; }
        }))).response.rect;
        if self.menu == Menu::Settings { self.dismiss(ctx, area, bar); }
    }
    // ---------- оновлення ----------

    fn check_updates(&mut self, asked: bool, wait: u64) {
        if asked { self.upd = State::Checking; }
        let tx = self.tx.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(wait));
            post(&tx, Msg::Update(update::check(), asked));
        });
    }
    /// Не частіше ніж раз на день і лише коли модель уже на екрані.
    pub fn updates_at_start(&mut self) {
        if !update::supported() { return; }
        std::thread::spawn(|| { std::thread::sleep(std::time::Duration::from_secs(20)); update::tidy(); });
        // Знайдене раніше пам'ятаємо без нового запиту.
        self.fresh = update::newer(&setting("update_found"));
        if self.fresh.is_some() { self.upd = State::Ready; }
        if self.auto && now() - setting("update_last").parse::<i64>().unwrap_or(0) > 86_400 { self.check_updates(false, 5); }
    }
    pub fn update_answer(&mut self, r: Result<Option<update::Info>, &'static str>, asked: bool) {
        // Поки людина вже завантажує, тиха відповідь нічого не міняє.
        if matches!(self.upd, State::Loading(_) | State::Waiting(_)) { return; }
        match r {
            Ok(i) => {
                save_setting("update_last", &now().to_string());
                save_setting("update_found", i.as_ref().map_or("", |i| &i.raw));
                if let Some(i) = i.as_ref().filter(|_| !asked && self.fresh != i) { self.say(tf("Є нова версія {}. Оновити можна в налаштуваннях", &[&i.version]), false); }
                self.upd = if i.is_some() { State::Ready } else { State::Latest };
                self.fresh = i;
            }
            Err(e) => if asked { self.upd = State::Failed(e); }
        }
    }
    pub fn update_ready(&mut self, ctx: &egui::Context, r: Result<PathBuf, &'static str>) {
        match r {
            Ok(p) if crate::sys::others() > 0 => { self.others = (0, None); self.upd = State::Waiting(p); }
            Ok(p) if update::launch(&p, self.current.as_deref()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Ok(_) => self.upd = State::Failed("Не вдалося запустити оновлення"),
            Err(e) => self.upd = State::Failed(e),
        }
    }
    fn updates(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let Some(i) = self.fresh.clone() else {
            if self.switch_row(ui, tr("Перевіряти оновлення"), self.auto) { self.auto ^= true; save_setting("updates", if self.auto { "on" } else { "off" }); }
            if let State::Failed(e) = self.upd { ui.add(egui::Label::new(RichText::new(tr(e)).size(12.0).color(p.warn)).wrap()); }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                // Номер версії відкриває «Що нового».
                let (r, resp) = ui.allocate_exact_size(vec2(W - 108.0, 28.0), Sense::click());
                let state = match self.upd { State::Checking => tr("Перевіряю…"), State::Latest => tr("Найновіша версія"), _ => "by gato" };
                ui.painter().text(r.left_center(), Align2::LEFT_CENTER, format!("Shybka {VERSION}  ·  {state}"), FontId::proportional(12.5), if resp.hovered() { p.text } else { p.dim });
                if resp.on_hover_text(tr("Що нового")).clicked() { self.menu = Menu::News; }
                if self.action(ui, tr("Перевірити"), 100.0, false) && self.upd != State::Checking { self.check_updates(true, 0); }
            });
            return;
        };
        let (r, _) = ui.allocate_exact_size(vec2(W, 20.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tf("Нова версія {}", &[&i.version]), bold(13.5), p.text);
        if let State::Failed(e) = self.upd { ui.add(egui::Label::new(RichText::new(tr(e)).size(12.0).color(p.warn)).wrap()); }
        for n in i.notes().iter().take(4) { ui.add(egui::Label::new(RichText::new(format!("• {n}")).size(12.0).color(p.dim)).wrap()); }
        if let State::Loading(t) = self.upd {
            let (r, _) = ui.allocate_exact_size(vec2(W, 28.0), Sense::hover());
            let bar = Rect::from_center_size(pos2(r.center().x - 20.0, r.center().y), vec2(W - 40.0, 6.0));
            ui.painter().rect_filled(bar, 3.0, p.border);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * t.clamp(0.02, 1.0), 6.0)), 3.0, YELLOW);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("{:.0}%", t * 100.0), FontId::proportional(12.0), p.dim);
            return;
        }
        // Інсталятор не замінить програму, поки відкрите хоч одне її вікно: кажемо про це до завантаження.
        const EVERY: std::time::Duration = std::time::Duration::from_millis(700);
        if self.others.1.is_none_or(|t| t.elapsed() >= EVERY) { self.others = (crate::sys::others(), Some(std::time::Instant::now())); }
        ui.ctx().request_repaint_after(EVERY);
        let alone = self.others.0 == 0;
        if !alone { ui.add(egui::Label::new(RichText::new(tf("Відкрито ще вікон Shybka: {}. Закрийте їх, щоб оновити програму.", &[&self.others.0])).size(12.0).color(p.warn)).wrap()); }
        if self.action(ui, tr("Оновити та перезапустити"), W, alone) {
            self.others = (crate::sys::others(), Some(std::time::Instant::now()));
            if self.others.0 > 0 { return; }
            if let State::Waiting(f) = self.upd.clone() { self.update_ready(ui.ctx(), Ok(f)); return; }
            self.upd = State::Loading(0.0);
            let tx = self.tx.clone();
            std::thread::spawn(move || {
                let mut last = 0.0;
                let r = update::fetch(&i, |t| if t - last >= 0.01 { last = t; post(&tx, Msg::Fetching(t)); });
                post(&tx, Msg::Fetched(r));
            });
        }
    }
    pub fn retitle(&self, ctx: &egui::Context) {
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.doc.as_ref().map_or("Shybka".into(), |d| format!("{} - Shybka", fname(&d.path)))));
        ctx.request_repaint();
    }

    /// Рядок налаштувань: назва ліворуч, вибір праворуч.
    fn pick_row(&self, ui: &mut egui::Ui, text: &str, names: &[&str], now: usize) -> Option<usize> {
        let (r, _) = ui.allocate_exact_size(vec2(W, 34.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(13.0), self.pal().text);
        self.segments_at(ui, text, Rect::from_min_max(pos2(r.right() - PICK, r.top() + 2.0), pos2(r.right(), r.bottom() - 2.0)), names, now)
    }
    /// Масштаб кнопок і літер: менше, поточний, більше. Клацання по числу повертає звичайний.
    fn zoom_row(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let (r, _) = ui.allocate_exact_size(vec2(W, 34.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tr("Масштаб"), FontId::proportional(13.0), p.text);
        let r = Rect::from_min_max(pos2(r.right() - PICK, r.top() + 2.0), pos2(r.right(), r.bottom() - 2.0));
        ui.painter().rect_filled(r, 7.0, p.hover);
        let real = (self.base * 100.0).round() as u16;
        let side = 56.0;
        for (i, x0, x1) in [(-1, r.left(), r.left() + side), (0, r.left() + side, r.right() - side), (1, r.right() - side, r.right())] {
            let q = Rect::from_min_max(pos2(x0, r.top()), pos2(x1, r.bottom()));
            let can = match i { -1 => self.zoom > ZOOMS[0], 0 => self.zoom != 100, _ => self.zoom < ZOOMS[ZOOMS.len() - 1] && real >= self.zoom };
            let resp = ui.interact(q, ui.id().with(("zoom", i)), if can { Sense::click() } else { Sense::hover() });
            if can && resp.hovered() { ui.painter().rect_filled(q.shrink(2.0), 5.5, p.border); }
            let (c, s) = (q.center(), Stroke::new(1.8_f32, if can { p.text } else { p.dim.gamma_multiply(0.6) }));
            if i == 0 { ui.painter().text(c, Align2::CENTER_CENTER, format!("{real}%"), bold(12.5), p.text); } else {
                ui.painter().line_segment([c - vec2(5.0, 0.0), c + vec2(5.0, 0.0)], s);
                if i == 1 { ui.painter().line_segment([c - vec2(0.0, 5.0), c + vec2(0.0, 5.0)], s); }
            }
            let resp = resp.on_hover_text(match i { -1 => tr("Менше (Ctrl і мінус)"), 0 => tr("Звичайний (Ctrl+0)"), _ => tr("Більше (Ctrl і плюс)") });
            if can && resp.clicked() { self.zoom_by(i); }
        }
    }
    fn word_row(&self, ui: &mut egui::Ui, text: &str, value: &str, col: Color32) {
        let (r, _) = ui.allocate_exact_size(vec2(W, 34.0), Sense::hover());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(13.0), self.pal().text);
        let g = egui::WidgetText::from(RichText::new(value).size(13.0).color(col)).into_galley(ui, Some(egui::TextWrapMode::Truncate), PICK, egui::TextStyle::Body);
        ui.painter().galley(pos2(r.right() - g.size().x, r.center().y - g.size().y * 0.5), g, col);
    }
    fn side_note(&self, ui: &mut egui::Ui, text: &str) {
        let (r, _) = ui.allocate_exact_size(vec2(W, 15.0), Sense::hover());
        ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, text, FontId::proportional(12.0), self.pal().dim);
    }
    fn switch_row(&self, ui: &mut egui::Ui, text: &str, on: bool) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(W, 34.0), Sense::click());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(13.0), p.text);
        self.knob(ui, pos2(r.right() - 17.0, r.center().y), 1.0, on);
        if resp.hovered() { ui.ctx().set_cursor_icon(CursorIcon::PointingHand); }
        resp.clicked()
    }
    /// Перемикач «увімкнено - вимкнено».
    pub fn knob(&self, ui: &egui::Ui, at: Pos2, k: f32, on: bool) {
        let p = self.pal();
        let s = Rect::from_center_size(at, vec2(34.0, 18.0) * k);
        ui.painter().rect_filled(s, 9.0 * k, if on { YELLOW } else { p.border });
        ui.painter().circle_filled(pos2(if on { s.right() - 9.0 * k } else { s.left() + 9.0 * k }, at.y), 6.0 * k, if on { ON_YELLOW } else { p.text });
    }
    fn note(&self, ui: &mut egui::Ui, text: &str) {
        ui.set_max_width(W);
        ui.add(egui::Label::new(RichText::new(msg(text)).size(12.0).color(self.pal().dim)).wrap());
    }
    pub fn action(&self, ui: &mut egui::Ui, text: &str, w: f32, main: bool) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click());
        let fill = match (main, resp.hovered()) { (true, false) => YELLOW, (true, true) => c(255, 217, 64), (false, true) => p.border, _ => p.hover };
        ui.painter().rect_filled(r, 6.0, fill);
        ui.painter().text(r.center(), Align2::CENTER_CENTER, text, if main { bold(12.5) } else { FontId::proportional(12.5) }, if main { ON_YELLOW } else { p.text });
        resp.clicked()
    }
    /// Вибір одного з кількох рівних варіантів.
    pub fn segments(&self, ui: &mut egui::Ui, id: &str, size: Vec2, names: &[&str], now: usize) -> Option<usize> {
        let (r, _) = ui.allocate_exact_size(size, Sense::hover());
        self.segments_at(ui, id, r, names, now)
    }
    pub fn segments_at(&self, ui: &egui::Ui, id: &str, r: Rect, names: &[&str], now: usize) -> Option<usize> {
        let p = self.pal();
        ui.painter().rect_filled(r, 7.0, p.hover);
        let w = r.width() / names.len() as f32;
        let mut out = None;
        for (i, n) in names.iter().enumerate() {
            let q = Rect::from_min_size(pos2(r.left() + w * i as f32, r.top()), vec2(w, r.height()));
            let resp = ui.interact(q, ui.id().with((id, i)), Sense::click());
            if i == now { ui.painter().rect_filled(q.shrink(2.0), 5.5, YELLOW); } else if resp.hovered() { ui.painter().rect_filled(q.shrink(2.0), 5.5, p.border); }
            ui.painter().text(q.center(), Align2::CENTER_CENTER, n, if i == now { bold(12.5) } else { FontId::proportional(12.5) }, if i == now { ON_YELLOW } else { p.text });
            if resp.clicked() && i != now { out = Some(i); }
        }
        out
    }
}
