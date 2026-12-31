//! Інтерфейс для телефона. Одні правила для всіх екранів:
//! зліва вгорі одна картка з трьох кнопок (налаштування, відомості, знімок).
//! Вертикально: рейка інструментів рядком унизу, панель над нею, куб видів угорі праворуч.
//! Горизонтально: рейка стовпчиком за кнопкою внизу праворуч, панель поруч із нею, куб унизу ліворуч.
//! Дотик повз модель ховає все.
use crate::droid::{self, How};
use crate::slicebar::{self, Tool};
use crate::*;
use shybka_core::export;

/// Збірка «Шибка КАД»: та сама програма, але з CAD-форматами й під власною назвою.
const KAD: bool = cfg!(feature = "kad");

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sheet { None, View, Slicer, Pivot, Section, Info, Shot, Set, Gest, Default }
impl Sheet {
    /// Відкривається на весь екран.
    fn page(self) -> bool { matches!(self, Sheet::Set | Sheet::Gest | Sheet::Default) }
}
/// Двома пальцями обертають або масштабують. Пальці завжди трохи сходяться й розходяться, тож спершу дивимося,
/// чого більше, і далі робимо лише це: інакше під час обертання модель стрибала б то ближче, то далі.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Grip { kind: Kind2, moved: Vec2, zoomed: f32 }
#[derive(Clone, Copy, Default, PartialEq, Debug)]
enum Kind2 { #[default] Unsure, Turn, Zoom }
impl Grip {
    fn feel(&mut self, d: Vec2, zoom: f32) -> Kind2 {
        self.moved += d;
        if zoom > 0.0 { self.zoomed += zoom.ln(); }
        self.kind = match self.kind {
            Kind2::Unsure if self.zoomed.abs() > 0.06 && self.zoomed.abs() * 160.0 > self.moved.length() => Kind2::Zoom,
            Kind2::Unsure if self.moved.length() > 9.0 => { self.zoomed = 0.0; Kind2::Turn }
            // Під час обертання пальці виразно розвели: людина передумала й масштабує.
            Kind2::Turn if self.zoomed.abs() > 0.5 => Kind2::Zoom,
            k => k,
        };
        self.kind
    }
}
/// Кнопки рейки, згори вниз.
#[derive(Clone, Copy, PartialEq)]
enum Act { View, Color, Slicer, Pivot, Ruler, Section }

pub struct State {
    pub sheet: Sheet,
    /// Дотик лінійкою, який чекає, поки порахується сусідство граней.
    tap: Option<Pos2>,
    /// Був другий палець: поки не піднімуть усі, модель не обертаємо.
    pinched: bool, /// Що роблять двома пальцями в жестах «Навпаки».
    grip: Grip, /// Один палець уже тягне модель.
    held: bool,
    /// Де намальовано модель.
    pub view: Rect,
    /// 0 - файл як є, далі формати збереження.
    fmt: usize,
    clear: bool, pub how: How, /// Положення екрана: 0 - авто, 1 - вертикально, 2 - горизонтально.
    turn: u8, /// Повертати екран за телефоном: в авто - в усі боки, інакше - лише догори дриґом.
    flip: bool, cube: bool,
    /// Жести: 1 палець пересуває, 2 обертають.
    swap: bool, /// Подвійний дотик показує всю модель.
    whole: bool, /// Дотик повз модель нічого не ховає.
    keep: bool,
    /// Що робити з файлом: у картці відомостей розгорнуто вибір формату.
    send: Option<How>, /// У картці розгорнуто список деталей.
    parts: bool,
    /// Горизонтально: рейку відкрито і коли саме, щоб на мить показати підписи.
    rail: bool, opened: f64,
    /// Кнопки сховано дотиком повз модель.
    hidden: bool, /// Коли торкнулися: чекаємо, чи не буде другого дотику.
    lone: Option<f64>, /// Модель відкрила людина: у режимі «Лише модель» кнопки сховаються.
    pub opening: bool,
    /// Модель стоїть так, як її поставила програма: коли екран зміниться, центруємо знову.
    pub fresh: bool,
    /// Розмір відкритої панелі в минулому кадрі.
    panel: Vec2, /// Скільки екрана зайнято: ліворуч, вгорі, праворуч, унизу.
    busy: [f32; 4],
    /// Копіювання файлу скасовано: коли він прийде, не відкривати.
    pub cancel: bool, /// Android саме копіює файл.
    pub copying: bool, /// Розміри панелей, щоб відкрита вдруге одразу стала на місце.
    sizes: std::collections::HashMap<(u8, bool), Vec2>, logo: Option<egui::TextureHandle>,
}
impl State {
    pub fn new() -> Self {
        let turn = setting("turn").parse().ok().filter(|t| *t < 3).unwrap_or(0);
        let flip = setting("flip") != "off";
        droid::turn(turn, flip);
        // `SHYBKA_SHEET` - лише для перевірки вигляду на комп'ютері.
        let v = std::env::var("SHYBKA_SHEET").unwrap_or_default();
        let sheet = match v.as_str() { "view" => Sheet::View, "slicer" => Sheet::Slicer, "pivot" => Sheet::Pivot, "section" => Sheet::Section, "info" => Sheet::Info, "shot" => Sheet::Shot, "set" => Sheet::Set, "gest" => Sheet::Gest, "default" => Sheet::Default, _ => Sheet::None };
        State {
            sheet, tap: None, pinched: false, grip: Grip::default(), held: false, view: Rect::ZERO, fmt: 0, clear: false, how: How::Share, turn, flip, cube: setting("cube") != "off",
            swap: setting("gesture") == "swap", whole: setting("double") == "whole", keep: setting("miss") == "keep",
            send: None, parts: false, rail: v == "rail" || !matches!(sheet, Sheet::None | Sheet::Info | Sheet::Shot), opened: 0.0, hidden: false, lone: None, opening: true, logo: None, fresh: true, panel: Vec2::ZERO, busy: [0.0; 4], cancel: false, copying: false, sizes: Default::default(),
        }
    }
}
/// Відступ від краю, проміжок між картками, картка з кнопками, висота рейки внизу.
const EDGE: f32 = 8.0;
const GAP: f32 = 6.0;
const KEY: f32 = 46.0;
const RAIL: f32 = 54.0;
/// Кут кадру, який займає куб видів.
const CUBE: f32 = 112.0;

fn bold(z: f32) -> FontId { FontId::new(z, FontFamily::Name("b".into())) }
/// Перші кілька разів підказуємо, далі людина вже знає.
fn hint_left() -> bool {
    let n = setting("hints").parse::<u8>().unwrap_or(0);
    if n < 3 { save_setting("hints", &(n + 1).to_string()); }
    n < 3
}

/// Розміри екрана без вирізу камери й системних панелей.
#[derive(Clone, Copy)]
struct Lay { all: Rect, safe: Rect, wide: bool }
impl Lay {
    /// Рейка внизу, вертикально.
    fn rail(&self) -> Rect { let w = self.safe.width().min(480.0); Rect::from_min_size(pos2(self.safe.center().x - w * 0.5, self.safe.bottom() - RAIL), vec2(w, RAIL)) }
    /// Стовпчик рейки, горизонтально: на всю висоту екрана, від верхнього краю до кнопки відкривання.
    fn column(&self) -> Rect { Rect::from_min_max(pos2(self.safe.right() - KEY, self.safe.top()), pos2(self.safe.right(), self.safe.bottom() - KEY - GAP)) }
    /// Висота кнопки рейки, горизонтально: `n` кнопок ділять стовпчик порівну.
    fn step(&self, n: usize) -> f32 { (self.column().height() - 8.0) / n.max(1) as f32 }
    fn under(&self) -> f32 { self.safe.top() + KEY + GAP }
}

impl App {
    pub fn phone(&mut self, ctx: &egui::Context) {
        self.pivot = 0;
        self.back(ctx);
        let pad = droid::insets(ctx);
        let all = ctx.viewport_rect();
        let l = Lay { all, wide: all.width() > all.height(), safe: Rect::from_min_max(all.min + vec2(pad[0], pad[1]) + Vec2::splat(EDGE), all.max - vec2(pad[2], pad[3]) - Vec2::splat(EDGE)) };
        let has = self.doc.is_some();
        let s = self.phone.sheet;
        if !has && !s.page() || s == Sheet::Slicer && self.tools().is_empty() { self.phone.sheet = Sheet::None; }
        if s == Sheet::Section { if has && self.section.is_none() { self.toggle_section(); } self.phone.sheet = Sheet::None; }
        self.wake(ctx, has);
        if self.phone.sheet.page() {
            self.place(false);
            egui::CentralPanel::default().frame(egui::Frame::new().fill(self.pal().panel)).show(ctx, |ui| self.page(ui, l));
            self.notes(ctx, l);
            return;
        }
        self.place(self.phone.sheet == Sheet::Pivot);
        let (bare, tools) = (self.phone.hidden, self.acts());
        self.phone.panel = self.phone.sizes.get(&self.panel_key(l.wide)).copied().unwrap_or(self.phone.panel);
        self.occupy(ctx, l, has && !bare);
        let bg = if has { egui::Frame::NONE } else { egui::Frame::new().fill(self.pal().bg) };
        egui::CentralPanel::default().frame(bg).show(ctx, |ui| { self.phone.view = ui.max_rect(); if has { self.scene(ui); } });
        if has && !bare {
            let s = self.phone.sheet;
            // Горизонтально куб стоїть там, куди сягають картки ліворуч.
            let tight = if l.wide { matches!(s, Sheet::Info | Sheet::Shot) || l.safe.width() < 640.0 && matches!(s, Sheet::View | Sheet::Slicer | Sheet::Pivot) } else { s == Sheet::Info && l.safe.width() < 330.0 };
            if self.phone.cube && !tight { self.compass(ctx); }
            self.keys_card(ctx, l);
            self.rail(ctx, l, &tools);
            self.panel(ctx, l, &tools);
        } else if !has {
            if let Some(n) = self.loading.clone() { self.loading_card(ctx, l, &n); } else if self.error.is_some() { self.error_card(ctx, l); } else { self.start_screen(ctx, l); }
        }
        self.notes(ctx, l);
    }
    /// Місце для куба видів: лівий верхній кут області, у якій його малює `compass`.
    pub fn cube_at(&self, ctx: &egui::Context) -> Pos2 {
        let (pad, all) = (droid::insets(ctx), ctx.viewport_rect());
        if all.width() > all.height() { pos2(pad[0] - 6.0, all.bottom() - pad[3] - EDGE - 164.0) } else { pos2(all.right() - pad[2] - 128.0, pad[1] - 8.0) }
    }
    /// Один дотик повз модель ховає або повертає кнопки; з двома чекаємо, щоб екран не блимав.
    fn wake(&mut self, ctx: &egui::Context, has: bool) {
        if !has { (self.phone.hidden, self.phone.lone) = (false, None); }
        else if std::mem::take(&mut self.phone.opening) && self.clean {
            (self.phone.hidden, self.phone.sheet, self.phone.fresh) = (true, Sheet::None, true);
            if hint_left() { self.say(tr("Торкніться, щоб показати кнопки").into(), false); }
        }
        let Some(t) = self.phone.lone else { return };
        let left = t + 0.3 - ctx.input(|i| i.time);
        if left > 0.0 { return ctx.request_repaint_after(std::time::Duration::from_secs_f64(left)); }
        self.phone.lone = None;
        self.phone.hidden ^= true;
        if self.phone.hidden { self.phone.sheet = Sheet::None; if hint_left() { self.say(tr("Торкніться, щоб показати кнопки").into(), false); } } else { self.toast = None; }
    }
    /// Рахує, скільки екрана закривають картки: модель стає посередині решти.
    fn occupy(&mut self, ctx: &egui::Context, l: Lay, shown: bool) {
        let (v, s, p) = (l.all, self.phone.sheet, self.phone.panel);
        let b = if !shown { [0.0; 4] } else {
            let mut b = [l.safe.left(), l.safe.top(), v.right() - l.safe.right(), v.bottom() - l.safe.bottom()];
            let low = self.low_panel();
            if l.wide {
                (b[0], b[2]) = (b[0] + KEY, b[2] + KEY);
                if matches!(s, Sheet::Info | Sheet::Shot) { b[0] = l.safe.left() + p.x + 8.0; }
                else if self.phone.rail && low { b[2] = v.right() - l.safe.right() + KEY + GAP + p.x + 8.0; }
            } else {
                b[1] += KEY + if s == Sheet::Info { GAP + p.y.min(v.height() * 0.4) } else { 0.0 };
                b[3] += RAIL + if low { GAP + p.y } else { 0.0 };
            }
            b
        };
        if b.iter().zip(&self.phone.busy).all(|(a, b)| (a - b).abs() < 1.0) { return; }
        self.phone.busy = b;
        if self.phone.fresh && self.doc.is_some() { self.fit_next = true; ctx.request_repaint(); }
    }
    fn panel_key(&self, wide: bool) -> (u8, bool) { (if self.phone.sheet == Sheet::None { Sheet::Section } else { self.phone.sheet } as u8, wide) }
    /// Чи відкрито панель біля рейки.
    fn low_panel(&self) -> bool { matches!(self.phone.sheet, Sheet::View | Sheet::Slicer | Sheet::Pivot) || self.section.is_some() && !matches!(self.phone.sheet, Sheet::Info | Sheet::Shot) }
    /// Вільне місце для моделі, частками половини екрана: ліворуч, праворуч, унизу, вгорі.
    pub fn phone_room(&self) -> [f32; 4] {
        let (v, b) = (self.phone.view.size(), self.phone.busy);
        if v.x < 1.0 || v.y < 1.0 { return [0.88, 0.88, 0.8, 0.8]; }
        // Протилежні краї не мають зійтися, навіть коли панель велика.
        let part = |a: f32, z: f32, full: f32| { let k = ((full * 0.75) / (a + z).max(1.0)).min(1.0); ((1.0 - 2.0 * a * k / full) * 0.94, (1.0 - 2.0 * z * k / full) * 0.94) };
        let ((x0, x1), (y0, y1)) = (part(b[0], b[2], v.x), part(b[3], b[1], v.y));
        [x0, x1, y0, y1]
    }

    /// Кнопка «Назад»: панель, рейка, лінійка, розріз, модель, а тоді програма ховається.
    fn back(&mut self, ctx: &egui::Context) {
        if !ctx.input(|i| i.key_pressed(Key::BrowserBack) || i.key_pressed(Key::Escape)) { return; }
        let s = self.phone.sheet;
        if matches!(s, Sheet::Gest | Sheet::Default) { self.phone.sheet = Sheet::Set }
        else if s != Sheet::None { self.phone.sheet = Sheet::None }
        else if self.measuring { self.ruler() }
        else if self.section.is_some() { self.section = None }
        // Файл дала інша програма: одразу повертаємося до неї.
        else if droid::outside() { if self.doc.is_none() { self.close(); } droid::hide() }
        else if self.phone.hidden { self.phone.hidden = false }
        else if self.doc.is_some() || self.error.is_some() || self.loading.is_some() { self.close() }
        else { droid::hide() }
    }
    fn close(&mut self) {
        // Те, що ще читається, уже не потрібне.
        GEN.fetch_add(1, Ordering::SeqCst);
        (self.doc, self.error, self.loading, self.current) = (None, None, None, None);
        self.files.clear();
        self.clear_marks();
        let tx = self.tx.clone();
        post(&tx, Msg::Closed);
        if self.recent_view != recent::View::Off { std::thread::spawn(move || post(&tx, Msg::Recent(recent::read()))); }
    }
    fn ruler(&mut self) { self.measuring ^= true; self.phone.tap = None; self.clear_marks(); }
    fn show(&mut self, s: Sheet) { self.phone.sheet = if self.phone.sheet == s { Sheet::None } else { s }; self.phone.send = None; self.phone.panel = Vec2::ZERO; }
    fn ask_file(&self) { droid::pick(); if !cfg!(any(target_os = "android", feature = "ios")) { self.dialog(); } }

    // ---------- жести ----------

    /// Звичайно один палець обертає, два пересувають; «Навпаки» - міняються. Щипок масштабує завжди.
    pub fn touch(&mut self, ctx: &egui::Context, r: &egui::Response, rect: Rect) {
        let (h, rad) = (rect.height(), self.radius());
        let mid = self.middle();
        let was = self.cam.target;
        let from = |p: Pos2| (p.x - rect.center().x, rect.center().y - p.y);
        if let Some(m) = ctx.multi_touch().filter(|m| rect.contains(m.start_pos) && (self.phone.pinched || ctx.layer_id_at(m.start_pos).is_none_or(|l| l.order == egui::Order::Background))) {
            if !std::mem::replace(&mut self.phone.pinched, true) { (self.phone.grip, self.spin) = (Grip::default(), None); }
            (self.anim, self.phone.lone, self.phone.held) = (None, None, false);
            let (x, y) = from(m.center_pos);
            let turn = self.phone.swap && match self.phone.grip.feel(m.translation_delta, m.zoom_delta) { Kind2::Unsure => return, k => k == Kind2::Turn };
            if turn {
                if self.spin.is_none() { self.grab(x, y, h); }
                self.cam.orbit_at(self.spin.unwrap_or(self.cam.heart()), m.translation_delta.x, m.translation_delta.y);
            } else {
                self.spin = None;
                self.phone.fresh = false;
                self.cam.pan(m.translation_delta.x, m.translation_delta.y, h);
                if m.zoom_delta > 0.0 && m.zoom_delta != 1.0 { self.cam.zoom(1.0 / m.zoom_delta, x, y, h, rad); }
                self.cam.keep_near(mid, rad, was);
            }
            return;
        }
        if self.phone.pinched { self.phone.pinched = ctx.input(|i| i.any_touches() || i.pointer.any_down()); self.spin = None; return; }
        let d = r.drag_delta();
        if d != Vec2::ZERO {
            self.anim = None;
            if self.phone.swap {
                self.phone.fresh = false;
                // Те, що взяли, іде рівно за пальцем, хоч би як далеко воно від середини.
                if !std::mem::replace(&mut self.phone.held, true) { let (x, y) = from(r.interact_pointer_pos().unwrap_or(rect.center())); if let Some(p) = self.pick(x, y, h) { self.cam.depth_to(p.2); } }
                self.cam.pan(d.x, d.y, h);
                self.cam.keep_near(mid, rad, was);
            } else {
                if self.spin.is_none() {
                    // Після пересування чи масштабу посеред екрана може бути порожньо: тоді обертаємо довкола моделі поруч, щоб вона не відлітала.
                    let seen = self.cam.at(self.cam.heart(), h).filter(|_| self.pin.is_none() && !self.phone.fresh);
                    if let Some((x, y)) = seen { self.grab(x, y, h); } else { let (x, y) = from(r.interact_pointer_pos().unwrap_or(rect.center())); self.start_spin(x, y, rect); }
                }
                self.cam.orbit_at(self.spin.unwrap_or(self.cam.heart()), d.x, d.y);
            }
        }
        if !r.dragged() { self.spin = None; self.phone.held = false; }
        // На комп'ютері під час перевірки масштаб дає коліщатко.
        let wheel = ctx.input(|i| i.smooth_scroll_delta.y);
        if let Some(p) = r.hover_pos().filter(|_| wheel != 0.0) { let (x, y) = from(p); self.cam.zoom((-wheel * 0.0035).exp(), x, y, h, rad); self.phone.fresh = false; }
        let Some(p) = r.interact_pointer_pos() else { return };
        // Сховані кнопки повертає будь-який короткий дотик, навіть якщо модель на весь екран.
        if self.phone.hidden && r.clicked() && !r.double_clicked() { self.phone.lone = Some(ctx.input(|i| i.time)); return; }
        if self.measuring { if r.clicked() { self.phone.tap = Some(p); } }
        else if self.placing { if r.clicked() { let (x, y) = from(p); self.aim_at(x, y, h, 24.0, false); } }
        else if r.double_clicked() {
            self.phone.lone = None;
            let (x, y) = from(p);
            if self.phone.whole { self.show_all(ctx) } else { self.zoom_tap(ctx, x, y, h) }
        } else if r.clicked() && !self.phone.keep {
            let (x, y) = from(p);
            if self.pick(x, y, h).is_none() { self.phone.lone = Some(ctx.input(|i| i.time)); }
        }
    }
    /// Центр обертання для двох пальців: місце моделі між ними, найближчий її край або середина того, що видно.
    fn grab(&mut self, x: f32, y: f32, h: f32) {
        if let Some(p) = self.pin { self.cam.depth_to(p); self.spin = Some(p); return; }
        let p = match self.spot(x, y, h, 90.0) {
            Some(s) => s.2,
            None => {
                // Повз модель: беремо середину найближчого до пальців тіла, а не порожнє місце посеред екрана.
                let m = self.model();
                let Some(d) = &self.doc else { return };
                let far = |q: Vec3| self.cam.at(q, h).map_or(f32::MAX, |(u, v)| (u - x).hypot(v - y));
                d.items.iter().filter(|i| self.view.body(i)).map(|i| m.transform_point3((i.bounds.0 + i.bounds.1) * 0.5)).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(self.middle())
            }
        };
        self.cam.depth_to(p);
        self.spin = Some(p);
    }
    /// Дотик лінійкою вибирає грань, ребро, отвір або кут.
    pub fn touch_measure(&mut self, rect: Rect) {
        let Some(p) = self.phone.tap else { return };
        let (x, y, h) = (p.x - rect.center().x, rect.center().y - p.y, rect.height());
        match self.element(x, y, h, false) {
            Some(f) => { if self.sel.len() >= 2 { self.sel.clear(); } self.sel.push(f); }
            None if self.ruler_busy() => return,
            None => {}
        }
        self.phone.tap = None;
        self.remark();
    }
    fn ruler_busy(&self) -> bool { self.topo_asked.iter().any(|i| !self.topo.contains_key(i)) }
    /// Модель лишається такою самою завбільшки, коли екран повернули або висунулася панель.
    pub fn reshape(&mut self, aspect: f32) {
        let k = self.aspect.min(1.0) / aspect.min(1.0);
        if self.aspect == aspect || !k.is_finite() || k <= 0.0 { return; }
        if self.phone.fresh && self.doc.is_some() { self.anim = None; self.fit_next = true; return; }
        self.cam.dist *= k;
        if let Some((a, b, _)) = &mut self.anim { a.dist *= k; b.dist *= k; }
    }
    // ---------- кнопки ----------

    /// Картка-підкладка: не пропускає дотики до моделі.
    fn board(&self, ctx: &egui::Context, id: &'static str, r: Rect, add: impl FnOnce(&mut egui::Ui)) {
        let p = self.pal();
        egui::Area::new(id.into()).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            let (q, _) = ui.allocate_exact_size(r.size(), Sense::click_and_drag());
            ui.painter().rect(q, 12.0, p.panel, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
            add(ui)
        });
    }
    /// Кнопка-значок без підпису.
    fn key(&self, ui: &egui::Ui, q: Rect, icon: Icon, on: bool, id: &str) -> bool {
        let p = self.pal();
        let resp = ui.interact(q, ui.id().with(id), Sense::click());
        let spot = Rect::from_center_size(q.center(), vec2(36.0, 34.0f32.min(q.height() - 4.0)));
        if on || resp.is_pointer_button_down_on() { ui.painter().rect_filled(spot, 9.0, if on { YELLOW } else { p.hover }); }
        icons::paint(ui.painter(), Rect::from_center_size(q.center(), vec2(24.0, 24.0)), icon, if on { ON_YELLOW } else { p.icon }, if on { ON_YELLOW } else { p.accent });
        resp.clicked()
    }
    fn keys_card(&mut self, ctx: &egui::Context, l: Lay) {
        let mut hit = None;
        let s = self.phone.sheet;
        self.board(ctx, "keys", Rect::from_min_size(l.safe.min, vec2(134.0, KEY)), |ui| {
            let r = ui.min_rect().shrink(1.0);
            for (i, (icon, to, id)) in [(Icon::Gear, Sheet::Set, "set"), (Icon::Info, Sheet::Info, "info"), (Icon::Shot, Sheet::Shot, "shot")].into_iter().enumerate() {
                if self.key(ui, Rect::from_min_size(r.min + vec2(44.0 * i as f32, 0.0), vec2(44.0, 44.0)), icon, s == to, id) { hit = Some(to); }
            }
        });
        if let Some(s) = hit { self.show(s); }
    }
    /// Що є в рейці. «Колір» і «Слайсер» - лише коли у файлі є такі дані.
    fn acts(&self) -> Vec<(Act, Icon, &'static str)> {
        let look = match self.mode { Mode::Edges => Icon::Edges, Mode::Faces => Icon::Faces, Mode::Wire => Icon::Wire, Mode::Xray => Icon::Xray };
        let mut v = vec![(Act::View, look, tr("Вигляд"))];
        if self.painted() { v.push((Act::Color, if self.gray { Icon::Gray } else { Icon::Color }, tr("Колір"))); }
        if !self.tools().is_empty() { v.push((Act::Slicer, Icon::Spool, tr("Слайсер"))); }
        v.extend([(Act::Pivot, Icon::Pivot, tr("Центр")), (Act::Ruler, Icon::Measure, tr("Лінійка")), (Act::Section, Icon::Section, tr("Розріз"))]);
        v
    }
    /// Жовтим - лише те, що зараз увімкнено.
    fn lit(&self, a: Act) -> bool {
        let s = self.phone.sheet;
        match a { Act::View => s == Sheet::View, Act::Color => false, Act::Slicer => s == Sheet::Slicer || self.view.hide != 0 || self.view.plate != 0, Act::Pivot => s == Sheet::Pivot || self.pin.is_some(), Act::Ruler => self.measuring, Act::Section => self.section.is_some() }
    }
    fn rail(&mut self, ctx: &egui::Context, l: Lay, tools: &[(Act, Icon, &'static str)]) {
        let p = self.pal();
        let mut hit = None;
        if !l.wide {
            let r = l.rail();
            self.board(ctx, "rail", r, |ui| {
                let w = (r.width() - 4.0) / tools.len() as f32;
                for (i, (act, icon, text)) in tools.iter().enumerate() {
                    let q = Rect::from_min_size(pos2(r.left() + 2.0 + w * i as f32, r.top()), vec2(w, RAIL));
                    let on = self.lit(*act);
                    let resp = ui.interact(q, ui.id().with(i), Sense::click());
                    let pill = Rect::from_center_size(pos2(q.center().x, q.top() + 20.0), vec2(40.0, 28.0));
                    if on || resp.is_pointer_button_down_on() { ui.painter().rect_filled(pill, 9.0, if on { YELLOW } else { p.hover }); }
                    let (ink, acc) = if on { (ON_YELLOW, ON_YELLOW) } else { (p.icon, p.accent) };
                    icons::paint(ui.painter(), Rect::from_center_size(pill.center(), vec2(22.0, 22.0)), *icon, ink, acc);
                    let col = if on { p.text } else { p.dim };
                    let g = egui::WidgetText::from(RichText::new(*text).size(10.5).color(col)).into_galley(ui, Some(egui::TextWrapMode::Truncate), w - 1.0, egui::TextStyle::Body);
                    ui.painter().galley(pos2(q.center().x - g.size().x * 0.5, q.bottom() - 11.5 - g.size().y * 0.5), g, col);
                    if resp.clicked() { hit = Some(*act); }
                }
            });
        } else {
            let open = self.phone.rail;
            let r = Rect::from_min_max(l.safe.max - Vec2::splat(KEY), l.safe.max);
            let mut flip = false;
            // Рейку сховано, але щось із неї працює: про це нагадує крапка.
            let busy = !open && tools.iter().any(|t| self.lit(t.0));
            self.board(ctx, "rail_key", r, |ui| {
                flip = self.key(ui, r, if open { Icon::Cross } else { Icon::Tools }, false, "key");
                if busy { ui.painter().circle(r.right_top() + vec2(-9.0, 9.0), 4.5, YELLOW, Stroke::new(1.5_f32, p.panel)); }
            });
            if open {
                let (c, h) = (l.column(), l.step(tools.len()));
                self.board(ctx, "rail", c, |ui| for (i, (act, icon, text)) in tools.iter().enumerate() {
                    if self.key(ui, Rect::from_min_size(pos2(c.left() + 1.0, c.top() + 4.0 + h * i as f32), vec2(44.0, h)), *icon, self.lit(*act), text) { hit = Some(*act); }
                });
                // Перші дві секунди видно підписи.
                let left = self.phone.opened + 2.0 - ctx.input(|i| i.time);
                if left > 0.0 && !self.low_panel() {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                    let pa = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("rail_names")));
                    for (i, (_, _, text)) in tools.iter().enumerate() {
                        let g = pa.layout_no_wrap((*text).into(), FontId::proportional(13.0), p.text);
                        let q = Rect::from_min_size(pos2(c.left() - GAP - g.size().x - 18.0, c.top() + 4.0 + h * (i as f32 + 0.5) - 13.0), vec2(g.size().x + 18.0, 26.0));
                        pa.rect(q, 8.0, p.panel, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                        pa.galley(pos2(q.left() + 9.0, q.center().y - g.size().y * 0.5), g, p.text);
                    }
                }
            }
            if flip {
                self.phone.rail ^= true;
                self.phone.opened = ctx.input(|i| i.time);
                self.phone.sheet = Sheet::None;
            }
        }
        match hit {
            Some(Act::View) => self.show(Sheet::View),
            Some(Act::Slicer) => self.show(Sheet::Slicer),
            Some(Act::Pivot) => { if self.measuring { self.ruler(); } self.show(Sheet::Pivot) }
            Some(Act::Color) => self.gray ^= true,
            Some(Act::Ruler) => { self.phone.sheet = Sheet::None; self.place(false); self.ruler(); }
            // Повторний дотик вимикає розріз: модель знову ціла.
            Some(Act::Section) => { self.toggle_section(); self.phone.sheet = Sheet::None; self.phone.panel = Vec2::ZERO; }
            None => {}
        }
    }

    /// Повідомлення й підказки над рейкою; горизонтально - внизу посередині.
    fn notes(&mut self, ctx: &egui::Context, l: Lay) {
        let p = self.pal();
        if let Some((_, bad, at)) = &self.toast {
            let left = std::time::Duration::from_millis(if *bad { 6000 } else { 2500 }).saturating_sub(at.elapsed());
            if left.is_zero() { self.toast = None; } else { ctx.request_repaint_after(left); }
        }
        let has = self.doc.is_some() && !self.phone.sheet.page();
        let (text, ink, spin) = if let Some(n) = self.loading.as_ref().filter(|_| has) { (tf("Відкриваю {}", &[&short(n)]), p.text, true) }
            else if let Some((t, bad, _)) = &self.toast { (t.clone(), if *bad { p.warn } else { p.text }, false) }
            else if self.measuring && has && self.phone.tap.is_some() && self.ruler_busy() { (tr("Готую лінійку…").into(), p.text, true) }
            else if self.measuring && has && self.sel.len() < 2 { (tr(if self.sel.is_empty() { "Торкніться грані, ребра, отвору або кута" } else { "Торкніться другого елемента" }).into(), p.text, false) }
            else { return };
        let shown = has && !self.phone.hidden;
        let up = if !shown { 8.0 } else if l.wide { 0.0 } else { RAIL + GAP + if self.low_panel() { self.phone.panel.y + GAP } else { 0.0 } };
        // Горизонтально праворуч стоїть рейка, ліворуч куб: підказка між ними.
        let room = if l.wide && shown { Rect::from_min_max(pos2(l.safe.left() + if self.phone.cube { CUBE } else { 0.0 }, 0.0), pos2(l.all.right() - self.phone.busy[2] - 8.0, 0.0)) } else { l.safe };
        let w = (room.width() - 60.0).clamp(120.0, 420.0);
        let top = !has && !self.phone.sheet.page() && self.loading.is_none();
        let (at, y) = if top { (Align2::CENTER_BOTTOM, l.safe.bottom() - if l.wide { 0.0 } else { RAIL + GAP }) } else { (Align2::CENTER_BOTTOM, l.safe.bottom() - up) };
        egui::Area::new(egui::Id::new(("notes", spin))).order(egui::Order::Foreground).interactable(false).pivot(at).fixed_pos(pos2(room.center().x, y)).show(ctx, |ui| self.card().corner_radius(12.0).inner_margin(Margin::symmetric(16, 9)).show(ui, |ui| ui.horizontal(|ui| {
            if spin { ui.add(egui::Spinner::new().size(18.0).color(p.accent)); }
            let g = egui::WidgetText::from(RichText::new(text).size(14.0).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Wrap), w, egui::TextStyle::Body);
            let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(r.min, g, ink);
        })));
    }

    // ---------- без моделі ----------

    fn start_screen(&mut self, ctx: &egui::Context, l: Lay) {
        let p = self.pal();
        let s = l.safe;
        let (mut set, mut ask, mut open) = (false, false, None);
        let head = Rect::from_min_size(s.min, vec2(KEY, KEY));
        self.board(ctx, "start_gear", head, |ui| set = self.key(ui, head, Icon::Gear, false, "gear"));
        let empty = self.recent.is_empty();
        let yellow = |ui: &mut egui::Ui, r: Rect| {
            let resp = ui.interact(r, ui.id().with("open"), Sense::click());
            ui.painter().rect_filled(r, 12.0, if resp.is_pointer_button_down_on() { c(255, 217, 64) } else { YELLOW });
            let g = ui.painter().layout_no_wrap(tr("Відкрити файл").into(), bold(15.0), ON_YELLOW);
            let x = r.center().x - (g.size().x + 31.0) * 0.5;
            icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 11.0, r.center().y), vec2(22.0, 22.0)), Icon::Open, ON_YELLOW, ON_YELLOW);
            ui.painter().galley(pos2(x + 31.0, r.center().y - g.size().y * 0.5), g, ON_YELLOW);
            resp.clicked()
        };
        // Вертикально кнопка стоїть там, де потім буде рейка.
        let main = if !l.wide { l.rail() } else if empty { Rect::from_center_size(pos2(s.center().x, s.center().y + 92.0), vec2(220.0, 48.0)) } else { Rect::from_min_size(pos2(s.right() - 172.0, s.top()), vec2(172.0, KEY)) };
        egui::Area::new("start_open".into()).fixed_pos(main.min).show(ctx, |ui| { ui.allocate_exact_size(main.size(), Sense::hover()); ask = yellow(ui, main); });
        if empty {
            let mid = s.center().y - if l.wide { 30.0 } else { 0.0 };
            let pa = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("hello")));
            let logo = self.phone.logo.get_or_insert_with(|| ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied([64, 64], include_bytes!("../assets/icon.rgba")), egui::TextureOptions::LINEAR));
            pa.image(logo.id(), Rect::from_center_size(pos2(s.center().x, mid - 56.0), vec2(72.0, 72.0)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            pa.text(pos2(s.center().x, mid + 6.0), Align2::CENTER_CENTER, tr("Відкрийте 3D-модель"), bold(20.0), p.text);
            pa.text(pos2(s.center().x, mid + 32.0), Align2::CENTER_CENTER, tr("STL, 3MF, OBJ, FBX та десятки інших"), FontId::proportional(14.0), p.dim);
            pa.text(pos2(s.center().x, mid + 53.0), Align2::CENTER_CENTER, tr("Або «Поділитися» з іншої програми"), FontId::proportional(14.0), p.dim);
        } else {
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("hello"))).text(pos2(head.right() + 12.0, head.center().y), Align2::LEFT_CENTER, tr("Останні файли"), bold(19.0), p.text);
            let w = if l.wide { s.width().min(900.0) } else { s.width() };
            let cols = if l.wide || w >= 544.0 { 3 } else { 2 };
            let tw = (w - 8.0 * (cols - 1) as f32) / cols as f32;
            let top = head.bottom() + 10.0;
            let room = s.bottom() - top - if l.wide { 0.0 } else { RAIL + 8.0 };
            let lines = 6usize.div_ceil(cols) as f32;
            let th = (tw * if l.wide { 0.8 } else { 0.86 }).min((room - 8.0 * (lines - 1.0)) / lines).max(96.0);
            egui::Area::new("start".into()).fixed_pos(pos2(s.center().x - w * 0.5, top)).show(ctx, |ui| {
                egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                    ui.set_width(w);
                    ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
                    for row in self.recent.chunks(cols) {
                        let (line, _) = ui.allocate_exact_size(vec2(w, th), Sense::hover());
                        for (k, (f, shot)) in row.iter().enumerate() {
                            let r = Rect::from_min_size(pos2(line.left() + k as f32 * (tw + 8.0), line.top()), vec2(tw, th));
                            let resp = ui.interact(r, ui.id().with(("recent", f)), Sense::click());
                            ui.painter().rect(r, 12.0, if resp.is_pointer_button_down_on() { p.border } else { p.panel }, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                            let side = (th - 40.0).min(tw - 16.0);
                            let pic = Rect::from_center_size(pos2(r.center().x, r.top() + 8.0 + (th - 40.0) * 0.5), vec2(side, side));
                            if let Some(t) = shot { ui.painter().image(t.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); } else { icons::paint(ui.painter(), Rect::from_center_size(pic.center(), vec2(36.0, 36.0)), Icon::Edges, p.dim, p.dim); }
                            self.name(ui, pos2(r.center().x, r.bottom() - 16.0), tw - 20.0, &fname(f), FontId::proportional(13.0));
                            if resp.clicked() { open = Some(f.clone()); }
                        }
                    }
                });
            });
        }
        if set { self.show(Sheet::Set); }
        if ask { self.ask_file(); }
        if let Some(f) = open { droid::inside(); self.open(ctx, f, true); }
    }
    /// Назва файлу по центру: довга скорочується, але розширення видно завжди.
    fn name(&self, ui: &egui::Ui, at: Pos2, w: f32, name: &str, font: FontId) {
        let col = self.pal().text;
        let (stem, ext) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") };
        let e = ui.painter().layout_no_wrap(ext.into(), font.clone(), col);
        let g = egui::WidgetText::from(RichText::new(stem).font(font).color(col)).into_galley(ui, Some(egui::TextWrapMode::Truncate), (w - e.size().x).max(10.0), egui::TextStyle::Body);
        let x = at.x - (g.size().x + e.size().x) * 0.5;
        let (gw, y) = (g.size().x, at.y - g.size().y * 0.5);
        ui.painter().galley(pos2(x, y), g, col);
        ui.painter().galley(pos2(x + gw, y), e, col);
    }
    /// Картка посеред екрана.
    fn mid_card(&self, ctx: &egui::Context, l: Lay, add: impl FnOnce(&mut egui::Ui, f32)) {
        let w = (l.safe.width() - 16.0).min(340.0) - 34.0;
        egui::Area::new("mid".into()).pivot(Align2::CENTER_CENTER).fixed_pos(l.safe.center()).show(ctx, |ui| self.card().corner_radius(12.0).inner_margin(Margin { left: 17, right: 17, top: 18, bottom: 16 }).show(ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(8.0, 6.0);
            ui.vertical_centered(|ui| add(ui, w));
        }));
    }
    fn loading_card(&mut self, ctx: &egui::Context, l: Lay, name: &str) {
        let p = self.pal();
        let mut stop = false;
        self.mid_card(ctx, l, |ui, w| {
            ui.add(egui::Spinner::new().size(32.0).color(p.accent));
            ui.add_space(4.0);
            ui.label(RichText::new(tr("Відкриваю")).size(13.0).color(p.dim));
            let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
            self.name(ui, r.center(), w, name, bold(16.0));
            ui.add_space(6.0);
            stop = self.wide(ui, w, None, tr("Скасувати"), false);
        });
        if stop { self.phone.cancel = std::mem::take(&mut self.phone.copying); self.close(); if droid::outside() { droid::hide(); } }
    }
    fn error_card(&mut self, ctx: &egui::Context, l: Lay) {
        let p = self.pal();
        let Some((name, e)) = self.error.clone() else { return };
        let ext = load::ext(Path::new(&name));
        let alien = formats::reader(&ext).is_none();
        let cad = e.contains("CAD") && !alien;
        let (title, text) = if alien { (tr("Це не 3D-модель"), tr(if KAD { "Шибка КАД не знає файлів такого типу." } else { "Шибка не знає файлів такого типу." }).into()) } else if cad { (tr("Це файл САПР"), msg(&e)) } else { (tr("Не вдалося відкрити"), msg(&e)) };
        let (mut a, mut b) = (false, false);
        self.mid_card(ctx, l, |ui, w| {
            ui.label(RichText::new(title).font(bold(17.0)).color(p.text));
            let (r, _) = ui.allocate_exact_size(vec2(w, 20.0), Sense::hover());
            self.name(ui, r.center(), w, &name, FontId::proportional(14.0));
            ui.add(egui::Label::new(RichText::new(text).size(14.0).color(p.text)).wrap());
            ui.add_space(8.0);
            let w = (w - 8.0) * 0.5;
            ui.horizontal(|ui| {
                a = self.wide(ui, w, None, tr(if alien { "Закрити" } else { "До списку" }), false);
                b = self.wide(ui, w, None, tr(if alien { "Інша програма" } else { "Відкрити інший" }), true);
            });
        });
        if a { let out = droid::outside(); self.close(); if out && alien { droid::hide(); } }
        if b { if alien { if let Some(f) = &self.current { droid::send(f, How::View); } } else { self.ask_file(); } }
    }

    // ---------- панелі ----------

    fn panel(&mut self, ctx: &egui::Context, l: Lay, tools: &[(Act, Icon, &'static str)]) {
        let s = self.phone.sheet;
        let p = self.pal();
        // Горизонтально розріз - вузький стовпчик поруч із рейкою.
        let cut = !matches!(s, Sheet::View | Sheet::Slicer | Sheet::Pivot | Sheet::Info | Sheet::Shot);
        if cut && self.section.is_none() || l.wide && !self.phone.rail && !matches!(s, Sheet::Info | Sheet::Shot) { return; }
        if cut && l.wide { return self.cut_column(ctx, l); }
        let frame = egui::Frame::new().fill(p.panel).stroke(Stroke::new(1.0_f32, p.border)).corner_radius(12.0).inner_margin(Margin::same(9));
        let top = matches!(s, Sheet::Info | Sheet::Shot);
        let w = if top { if s == Sheet::Shot { 272.0f32 } else { 290.0 }.min(l.safe.width() - if l.wide || !self.phone.cube || l.safe.width() < 330.0 { 0.0 } else { CUBE }) } else if l.wide { if s == Sheet::View { 326.0 } else { 296.0 } } else { l.rail().width() };
        let room = if top { l.safe.bottom() - l.under() - if l.wide { 0.0 } else { RAIL + GAP } } else if l.wide { l.safe.height() } else { l.rail().top() - GAP - l.under() - 60.0 } - 20.0;
        let (at, pos) = if top { (Align2::LEFT_TOP, pos2(l.safe.left(), l.under())) } else if l.wide {
            // Панель стає навпроти своєї кнопки, але не виходить за край.
            let i = tools.iter().position(|t| matches!((t.0, s), (Act::View, Sheet::View) | (Act::Slicer, Sheet::Slicer) | (Act::Pivot, Sheet::Pivot))).unwrap_or(0) as f32;
            let c = l.column();
            let h = self.phone.panel.y;
            let y = (c.top() + 4.0 + l.step(tools.len()) * (i + 0.5) - h * 0.5).min(l.safe.bottom() - h).max(l.safe.top());
            (Align2::RIGHT_TOP, pos2(c.left() - GAP, y))
        } else { (Align2::LEFT_BOTTOM, pos2(l.rail().left(), l.rail().top() - GAP)) };
        let id = egui::Id::new(("panel", s as u8, l.wide));
        let size = egui::Area::new(id).pivot(at).fixed_pos(pos).constrain(false).show(ctx, |ui| frame.show(ui, |ui| {
            ui.set_width(w - 20.0);
            egui::ScrollArea::vertical().id_salt(id).max_height(room).min_scrolled_height(room).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(ui, |ui| {
                ui.set_width(w - 20.0);
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                match s { Sheet::View => self.view_sheet(ui, ctx), Sheet::Slicer => self.slicer_sheet(ui, ctx), Sheet::Pivot => self.pivot_sheet(ui), Sheet::Info => self.info_sheet(ui, ctx), Sheet::Shot => self.shot_sheet(ui), _ => self.section_sheet(ui) }
            });
        })).response.rect.size();
        if self.phone.sheet == s && (size - self.phone.panel).length() > 0.5 { self.phone.panel = size; let k = self.panel_key(l.wide); self.phone.sizes.insert(k, size); ctx.request_repaint(); }
    }

    /// Плитки зі значком і підписом; повертає номер натиснутої.
    fn tiles(&self, ui: &mut egui::Ui, cols: usize, v: &[(Icon, &str, bool)]) -> Option<usize> {
        let p = self.pal();
        let w = (ui.available_width() - 6.0 * (cols - 1) as f32) / cols as f32;
        let mut hit = None;
        for (n, row) in v.chunks(cols).enumerate() {
            let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            for (k, (icon, text, on)) in row.iter().enumerate() {
                let r = Rect::from_min_size(pos2(line.left() + (w + 6.0) * k as f32, line.top()), vec2(w, line.height()));
                let resp = ui.interact(r, ui.id().with(("tile", *text)), Sense::click());
                ui.painter().rect_filled(r, 9.0, if *on { YELLOW } else if resp.is_pointer_button_down_on() { p.border } else { p.hover });
                let ink = if *on { ON_YELLOW } else { p.text };
                icons::paint(ui.painter(), Rect::from_center_size(pos2(r.center().x, r.top() + 20.0), vec2(22.0, 22.0)), *icon, if *on { ON_YELLOW } else { p.icon }, if *on { ON_YELLOW } else { p.accent });
                let g = egui::WidgetText::from(RichText::new(*text).size(12.0).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Truncate), w - 2.0, egui::TextStyle::Body);
                ui.painter().galley(pos2(r.center().x - g.size().x * 0.5, r.bottom() - 13.0 - g.size().y * 0.5), g, ink);
                if resp.clicked() { hit = Some(n * cols + k); }
            }
        }
        hit
    }
    fn wide(&self, ui: &mut egui::Ui, w: f32, icon: Option<Icon>, text: &str, main: bool) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(w, 46.0), Sense::click());
        let down = resp.is_pointer_button_down_on();
        ui.painter().rect_filled(r, 10.0, match (main, down) { (true, false) => YELLOW, (true, true) => c(255, 217, 64), (false, true) => p.border, _ => p.hover });
        let ink = if main { ON_YELLOW } else { p.text };
        let g = ui.painter().layout_no_wrap(text.into(), bold(14.0), ink);
        let iw = if icon.is_some() { 27.0 } else { 0.0 };
        let x = r.center().x - (g.size().x + iw) * 0.5;
        if let Some(i) = icon { icons::paint(ui.painter(), Rect::from_center_size(pos2(x + 9.0, r.center().y), vec2(19.0, 19.0)), i, if main { ON_YELLOW } else { p.icon }, if main { ON_YELLOW } else { p.accent }); }
        ui.painter().galley(pos2(x + iw, r.center().y - g.size().y * 0.5), g, ink);
        resp.clicked()
    }
    fn label(&self, ui: &mut egui::Ui, text: &str) { ui.add_space(2.0); ui.label(RichText::new(text).size(13.0).color(self.pal().dim)); }
    fn choice(&self, ui: &mut egui::Ui, id: &str, names: &[&str], now: usize) -> Option<usize> { let w = ui.available_width(); self.segments(ui, id, vec2(w, 42.0), names, now) }
    fn view_sheet(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        const M: [(Mode, Icon, &str); 4] = [(Mode::Edges, Icon::Edges, "Ребра"), (Mode::Faces, Icon::Faces, "Грані"), (Mode::Wire, Icon::Wire, "Сітка"), (Mode::Xray, Icon::Xray, "Прозоро")];
        let mut v: Vec<_> = M.iter().map(|m| (m.1, tr(m.2), self.mode == m.0)).collect();
        v.push((Icon::Fit, tr("Уся"), false));
        match self.tiles(ui, 5, &v) { Some(4) => self.show_all(ctx), Some(i) => self.mode = M[i].0, None => {} }
    }
    fn pivot_sheet(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new(tr("Торкніться моделі або посуньте")).size(13.0).color(self.pal().dim));
        let w = ui.available_width();
        ui.scope(|ui| { ui.spacing_mut().item_spacing.y = 0.0; self.place_rows(ui, w, 40.0); });
        let w = (w - 6.0) * 0.5;
        ui.horizontal(|ui| {
            if self.wide(ui, w, None, tr("Посередині"), false) { self.pin = Some(self.middle()); }
            if self.wide(ui, w, None, tr("Скинути"), false) { self.reset_pivot(); self.phone.sheet = Sheet::None; self.say(tr("Центр обертання стандартний").into(), false); }
        });
    }
    fn shot_sheet(&mut self, ui: &mut egui::Ui) {
        if let Some(n) = self.choice(ui, "clear", &[tr("З фоном"), tr("Без фону")], self.phone.clear as usize) { self.phone.clear = n == 1; }
        let w = (ui.available_width() - 6.0) * 0.5;
        ui.horizontal(|ui| {
            for (icon, text, how) in [(Icon::Share, tr("Надіслати"), How::Share), (Icon::Save, tr("Зберегти"), How::Save)] {
                if self.wide(ui, w, Some(icon), text, how == How::Share) { self.phone.how = how; self.shot = Some((Shot::Save, self.phone.clear)); }
            }
        });
    }
    fn section_sheet(&mut self, ui: &mut egui::Ui) {
        let (Some(mut s), Some(d), p) = (self.section, &self.doc, self.pal()) else { return };
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        if let Some(i) = self.segments_at(ui, "axis", Rect::from_min_size(r.min + vec2(0.0, 3.0), vec2(138.0, 38.0)), &["X", "Y", "Z"], s.axis) { s.axis = i; }
        if self.key(ui, r.with_min_x(r.right() - 44.0), Icon::Flip, false, "flip") { s.flip ^= true; }
        ui.painter().text(pos2((r.left() + 138.0 + r.right() - 44.0) * 0.5, r.center().y), Align2::CENTER_CENTER, len((d.hi[s.axis] - d.lo[s.axis]) * s.t), bold(15.0), p.text);
        ui.spacing_mut().interact_size.y = 42.0;
        ui.spacing_mut().slider_width = ui.available_width();
        ui.add(egui::Slider::new(&mut s.t, 0.0..=1.0).show_value(false).handle_shape(egui::style::HandleShape::Circle));
        self.section = Some(s);
    }
    fn cut_column(&mut self, ctx: &egui::Context, l: Lay) {
        let (Some(mut s), Some(d), p) = (self.section, &self.doc, self.pal()) else { return };
        let at = (d.hi[s.axis] - d.lo[s.axis]) * s.t;
        let c = l.column().translate(vec2(-KEY - GAP, 0.0));
        self.board(ctx, "cut", c, |ui| {
            let pa = ui.painter().clone();
            let axis = Rect::from_center_size(pos2(c.center().x, c.top() + 25.0), vec2(44.0, 44.0));
            let resp = ui.interact(axis, ui.id().with("axis"), Sense::click());
            pa.rect_filled(axis.shrink(5.0), 9.0, if resp.is_pointer_button_down_on() { p.border } else { p.hover });
            pa.text(axis.center(), Align2::CENTER_CENTER, ["X", "Y", "Z"][s.axis], bold(16.0), p.text);
            if resp.clicked() { s.axis = (s.axis + 1) % 3; }
            if self.key(ui, Rect::from_center_size(pos2(c.center().x, c.bottom() - 25.0), vec2(44.0, 44.0)), Icon::Flip, false, "flip") { s.flip ^= true; }
            let g = pa.layout_no_wrap(bare(at), bold(12.0), p.text);
            let g = if g.size().x > c.width() - 6.0 { pa.layout_no_wrap(bare(at), bold(9.5), p.text) } else { g };
            pa.galley(pos2(c.center().x - g.size().x * 0.5, c.bottom() - 56.0 - g.size().y * 0.5), g, p.text);
            let r = Rect::from_min_max(pos2(c.left() + 1.0, axis.bottom() + 6.0), pos2(c.right() - 1.0, c.bottom() - 72.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(r).layout(egui::Layout::top_down(egui::Align::Center)));
            ui.spacing_mut().interact_size.y = 40.0;
            ui.spacing_mut().slider_width = r.height();
            ui.add(egui::Slider::new(&mut s.t, 0.0..=1.0).vertical().show_value(false).handle_shape(egui::style::HandleShape::Circle));
        });
        self.section = Some(s);
        self.phone.panel = vec2(KEY, c.height());
        let k = self.panel_key(true);
        self.phone.sizes.insert(k, self.phone.panel);
    }

    /// Усе про файл: перемикач моделей теки, розміри, вісь угору, деталі, відкрити, надіслати, зберегти.
    fn info_sheet(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let p = self.pal();
        let w = ui.available_width();
        let many = self.files.len() > 1;
        ui.spacing_mut().item_spacing.y = 4.0;
        let (r, _) = ui.allocate_exact_size(vec2(w, 36.0), Sense::hover());
        let side = if many { 38.0 } else { 0.0 };
        let mut step = 0;
        if many {
            if self.key(ui, r.with_max_x(r.left() + 38.0), Icon::Prev, false, "prev") { step = -1; }
            if self.key(ui, r.with_min_x(r.right() - 38.0), Icon::Next, false, "next") { step = 1; }
        }
        let name = self.current.as_deref().map(fname).unwrap_or_default();
        self.name(ui, r.center(), w - side * 2.0 - 4.0, &name, bold(15.0));
        self.info_rows(ui);
        let line = |ui: &mut egui::Ui| { let (r, _) = ui.allocate_exact_size(vec2(w, 1.0), Sense::hover()); ui.painter().rect_filled(r, 0.0, p.border); };
        line(ui);
        if let Some(how) = self.phone.send {
            if let Some(n) = self.choice(ui, "fmt", &[tr("Як є"), "STL", "3MF", "OBJ", "PLY"], self.phone.fmt) { self.phone.fmt = n; }
            if self.phone.fmt > 0 && self.doc.as_ref().is_some_and(|d| d.items.iter().any(|i| i.part.role == Role::Normal && !self.view.body(i))) { self.label(ui, tr("Приховані деталі не зберігаються")); }
            let save = how == How::Save;
            if self.wide(ui, w, Some(if save { Icon::Save } else { Icon::Share }), tr(if save { "Зберегти" } else { "Надіслати" }), true) { self.send_model(how); }
            if !save && self.wide(ui, w, Some(Icon::Slice), tr("Відкрити в іншій програмі"), false) { self.send_model(How::View); }
        }
        let (send, save) = (self.phone.send == Some(How::Share), self.phone.send == Some(How::Save));
        match self.tiles(ui, 3, &[(Icon::Open, tr("Відкрити"), false), (Icon::Share, tr("Надіслати"), send), (Icon::Save, tr("Зберегти"), save)]) {
            Some(0) => self.ask_file(),
            Some(1) => self.phone.send = if send { None } else { Some(How::Share) },
            Some(_) => self.phone.send = if save { None } else { Some(How::Save) },
            None => {}
        }
        if step != 0 { self.step(ctx, step); }
    }
    fn info_rows(&mut self, ui: &mut egui::Ui) {
        let (p, view, gray, light) = (self.pal(), self.view, self.gray, self.light());
        let Some(mut d) = self.doc.take() else { return };
        let mut row = |k: &'static str, v: String, col: Color32| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 16.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tr(k), FontId::proportional(13.0), p.dim);
            ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, v, FontId::proportional(13.0), col);
        };
        let s = d.hi - d.lo;
        let vis = || d.items.iter().filter(|i| view.body(i));
        // «96 × 58 × 53 мм»; довгі дробові не вмістилися б поруч із назвою, тоді три рядки.
        let trim = |v: f32| { let t = bare(v); if t.contains([',', '.']) { t.trim_end_matches('0').trim_end_matches([',', '.']).to_string() } else { t } };
        let all = format!("{} × {} × {} {}", trim(s.x), trim(s.y), trim(s.z), if inch() { "in" } else { tr("мм") });
        if all.chars().count() <= 21 { row("Розміри", all, p.text); } else { row("Ширина X", len(s.x), p.text); row("Глибина Y", len(s.y), p.text); row("Висота Z", len(s.z), p.text); }
        if vis().all(|i| i.stats.is_some()) {
            let stats = || vis().filter_map(|i| i.stats.as_ref());
            let open: usize = stats().map(|s| s.open_edges).sum();
            if open == 0 && vis().all(|i| i.edges) { row("Об'єм", volume(stats().map(|s| s.volume).sum::<f64>() as f32), p.text); }
            row("Площа", area(stats().map(|s| s.area).sum::<f64>() as f32), p.text);
            if open > 0 { row("Відкриті ребра", group(open), p.warn); }
        }
        if d.skipped > 0 { row("Пропущено граней", group(d.skipped), p.warn); }
        row("Трикутники", group(vis().map(|i| i.tris).sum()), p.text);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        ui.painter().hline(r.x_range(), r.top() + 2.0, Stroke::new(1.0_f32, p.border));
        ui.painter().text(r.left_center() + vec2(0.0, 2.0), Align2::LEFT_CENTER, tr("Вісь угору"), FontId::proportional(13.0), p.text);
        let up = self.segments_at(ui, "up", Rect::from_min_max(pos2(r.right() - 92.0, r.top() + 6.0), pos2(r.right(), r.bottom())), &["Y", "Z"], !self.y_up as usize);
        let rows: Vec<usize> = (0..d.items.len()).filter(|i| view.listed(&d.items[*i])).collect();
        let (mut toggled, mut only) = (None, None);
        if rows.len() > 1 {
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
            ui.painter().hline(r.x_range(), r.top() + 3.0, Stroke::new(1.0_f32, p.border));
            ui.painter().text(r.left_center() + vec2(0.0, 2.0), Align2::LEFT_CENTER, tf("Деталі: {}", &[&rows.len()]), bold(13.0), p.text);
            let (c, k) = (pos2(r.right() - 8.0, r.center().y + 2.0), if self.phone.parts { -3.0 } else { 3.0 });
            ui.painter().line(vec![c + vec2(-5.0, -k), c + vec2(0.0, k), c + vec2(5.0, -k)], Stroke::new(2.0_f32, p.icon));
            if resp.clicked() { self.phone.parts ^= true; }
        }
        if rows.len() > 1 && self.phone.parts {
            ui.label(RichText::new(tr("Довгий дотик лишає одну деталь")).size(11.0).color(p.dim));
            // Тіл бувають тисячі, а панель гортається вся: малюємо лише рядки, які видно.
            const H: f32 = 36.0;
            let (list, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows.len() as f32 * H), Sense::hover());
            let clip = ui.clip_rect();
            let (a, b) = (((clip.top() - list.top()) / H).max(0.0) as usize, (((clip.bottom() - list.top()) / H).max(0.0) as usize + 1).min(rows.len()));
            for (n, i) in rows.iter().copied().enumerate().take(b).skip(a) {
                let it = &d.items[i];
                let seen = view.body(it) || view.ghost(it);
                let r = Rect::from_min_size(pos2(list.left(), list.top() + n as f32 * H), vec2(list.width(), H));
                let resp = ui.interact(r, ui.id().with(("part", i)), Sense::click());
                if resp.is_pointer_button_down_on() { ui.painter().rect_filled(r, 8.0, p.hover); }
                let col = match it.part.role { Role::Normal => it.part.color.filter(|_| !gray).map_or(p.icon, |c| { let c = load::shown(c); c3(c[0], c[1], c[2]) }), r => { let c = r.color(); c3(c[0], c[1], c[2]) } };
                let mark = Rect::from_center_size(pos2(r.left() + 14.0, r.center().y), vec2(20.0, 20.0));
                icons::paint(ui.painter(), mark, if seen { Icon::Shown } else { Icon::Hidden }, if seen { p.icon } else { p.dim.gamma_multiply(0.7) }, col);
                if seen && !light && !gray && it.part.role == Role::Normal && it.part.color.is_some_and(load::is_dark) { ui.painter().rect_stroke(mark.shrink(2.8), 3.5, Stroke::new(1.0_f32, p.dim.gamma_multiply(0.8)), StrokeKind::Inside); }
                let ink = if seen { p.text } else { p.dim };
                let g = egui::WidgetText::from(RichText::new(msg(&it.part.name)).size(13.0).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 40.0, egui::TextStyle::Body);
                ui.painter().galley(pos2(r.left() + 34.0, r.center().y - g.size().y * 0.5), g, ink);
                if resp.long_touched() || resp.secondary_clicked() { only = Some(i) } else if resp.clicked() { toggled = Some(i) }
            }
        }
        if let Some(i) = only {
            let was = rows.iter().all(|k| *k == i || !d.items[*k].visible);
            for k in rows { d.items[k].visible = was || k == i; }
        } else if let Some(i) = toggled {
            let it = &mut d.items[i];
            if it.visible && !view.body(it) && !view.ghost(it) { self.view.hide &= !(it.slots | slicebar::bit(it.part.slot)); } else { it.visible ^= true; }
        }
        self.doc = Some(d);
        if only.is_some() || toggled.is_some() { self.rebound(); }
        if let Some(n) = up { self.set_up(n == 0); }
    }
    fn slicer_sheet(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tools = self.tools();
        let p = self.pal();
        let has = |t: Tool| tools.contains(&t);
        let was = self.view;
        let Some(d) = &self.doc else { return };
        let mut hide = self.view.hide;
        if has(Tool::Fils) {
            self.label(ui, tr("Філаменти. Торкніться, щоб виділити"));
            for (i, (c, kind)) in d.print.fils.iter().enumerate().take(32).filter(|f| d.used >> f.0 & 1 == 1) {
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::click());
                let on = hide >> i & 1 == 0;
                let eye = Rect::from_center_size(pos2(r.right() - 24.0, r.center().y), vec2(48.0, 42.0));
                let er = ui.interact(eye, ui.id().with((i, "eye")), Sense::click());
                ui.painter().rect_filled(r, 10.0, if resp.is_pointer_button_down_on() { p.border } else { p.hover });
                let c = load::shown(*c);
                ui.painter().rect(Rect::from_center_size(pos2(r.left() + 22.0, r.center().y), vec2(22.0, 22.0)), 6.0, c3(c[0], c[1], c[2]).gamma_multiply(if on { 1.0 } else { 0.3 }), Stroke::new(1.0_f32, p.dim.gamma_multiply(0.6)), StrokeKind::Inside);
                let ink = if on { p.text } else { p.dim };
                ui.painter().text(pos2(r.left() + 44.0, r.center().y), Align2::LEFT_CENTER, i + 1, bold(14.0), ink);
                ui.painter().with_clip_rect(r.with_max_x(eye.left())).text(pos2(r.left() + 70.0, r.center().y), Align2::LEFT_CENTER, kind, FontId::proportional(14.0), ink);
                icons::paint(ui.painter(), Rect::from_center_size(eye.center(), vec2(20.0, 20.0)), if on { Icon::Eye } else { Icon::EyeOff }, if on { p.icon } else { p.dim }, p.accent);
                if er.clicked() { hide ^= 1 << i } else if resp.clicked() { let rest = d.used & !(1 << i); hide = if hide & d.used == rest { 0 } else { rest }; }
            }
        }
        let mut plate = self.view.plate;
        if has(Tool::Plates) {
            self.label(ui, tr("Столи"));
            let all = slicebar::plates(d);
            // Кілька столів - одним рядком, з номерами; багато або з «Поза столами» - списком.
            if all.len() <= 6 && !d.loose {
                let names: Vec<String> = all.iter().map(|(n, t)| if *n == 0 { if all.len() > 4 { tr("Усі").into() } else { t.clone() } } else { n.to_string() }).collect();
                let names: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
                if let Some(i) = self.choice(ui, "plates", &names, all.iter().position(|a| a.0 == plate).unwrap_or(0)) { plate = all[i].0; }
            } else { for (n, name) in all {
                let on = n == plate;
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                ui.painter().rect_filled(r, 10.0, if on { YELLOW } else if resp.is_pointer_button_down_on() { p.border } else { p.hover });
                let ink = if on { ON_YELLOW } else { p.text };
                let g = egui::WidgetText::from(RichText::new(name).size(14.0).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 24.0, egui::TextStyle::Body);
                ui.painter().galley(pos2(r.left() + 12.0, r.center().y - g.size().y * 0.5), g, ink);
                if resp.clicked() { plate = n; }
            } }
        }
        (self.view.hide, self.view.plate) = (hide, plate);
        let mut v = vec![];
        if has(Tool::Paint) { v.push((Tool::Paint, Icon::Paint, tr("Фарба"), self.view.paint)); }
        if has(Tool::Service) { v.push((Tool::Service, Icon::Parts, tr("Службові"), self.view.service)); }
        if !v.is_empty() {
            let t: Vec<_> = v.iter().map(|t| (t.1, t.2, t.3)).collect();
            match self.tiles(ui, 2, &t).map(|i| v[i].0) {
                Some(Tool::Paint) => self.view.paint ^= true,
                Some(_) => {
                    self.view.service ^= true;
                    if let Some(d) = self.doc.as_mut().filter(|_| self.view.service) { d.items.iter_mut().filter(|i| i.part.role != Role::Normal).for_each(|i| i.visible = true); }
                }
                None => {}
            }
        }
        if self.view != was {
            self.clear_marks();
            self.rebound();
            if plate != was.plate { self.show_all(ctx); }
        }
    }
    fn send_model(&mut self, how: How) {
        let Some(d) = &self.doc else { return };
        if self.phone.fmt == 0 { return droid::send(&d.path, how); }
        let ext = export::FORMATS[self.phone.fmt - 1];
        let parts: Vec<Arc<Part>> = d.items.iter().filter(|i| self.view.body(i)).map(|i| i.part.clone()).collect();
        let Some(f) = droid::out(&format!("{}.{ext}", d.path.file_stem().unwrap_or_default().to_string_lossy())).filter(|_| !parts.is_empty()) else { return };
        let (m, tx) = (self.model(), self.tx.clone());
        self.say(tr("Готую файл…").into(), false);
        std::thread::spawn(move || {
            let refs: Vec<&Part> = parts.iter().map(|p| &**p).collect();
            match export::save(&f, &refs, m) { Ok(()) => droid::send(&f, how), Err(e) => post(&tx, Msg::Note(tf("Не вдалося зберегти: {}", &[&e]), true)) }
        });
    }
    // ---------- налаштування ----------

    fn page(&mut self, ui: &mut egui::Ui, l: Lay) {
        let p = self.pal();
        let s = self.phone.sheet;
        let (title, icon) = match s { Sheet::Gest => (tr("Жести"), Icon::Prev), Sheet::Default => (tr("За замовчуванням"), Icon::Prev), _ => (tr("Налаштування"), Icon::Cross) };
        let q = Rect::from_min_size(l.safe.min, vec2(KEY, KEY));
        ui.painter().rect(q, 12.0, p.panel, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
        if self.key(ui, q, icon, false, "close") { self.phone.sheet = if s == Sheet::Set { Sheet::None } else { Sheet::Set }; }
        ui.painter().text(pos2(q.right() + 12.0, q.center().y), Align2::LEFT_CENTER, title, bold(19.0), p.text);
        let ver = if KAD { concat!("Shybka CAD ", env!("CARGO_PKG_VERSION"), "  ·  by gato") } else { concat!("Shybka ", env!("CARGO_PKG_VERSION"), "  ·  by gato") };
        if l.wide { ui.painter().text(pos2(l.safe.right() - 12.0, q.center().y), Align2::RIGHT_CENTER, ver, FontId::proportional(12.0), p.dim); }
        // Один стовпчик вертикально, два горизонтально.
        let w = (l.safe.width() - 24.0).min(if l.wide { 880.0 } else { 480.0 });
        let body = Rect::from_min_max(pos2(l.safe.center().x - w * 0.5, q.bottom() + 8.0), pos2(l.safe.center().x + w * 0.5, l.all.bottom()));
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        let foot = l.all.bottom() - l.safe.bottom();
        egui::ScrollArea::vertical().id_salt(s as u8).max_height(body.height()).min_scrolled_height(body.height()).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden).show(&mut ui, |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);
            let two = |s: &mut Self, ui: &mut egui::Ui, a: fn(&mut Self, &mut egui::Ui), b: fn(&mut Self, &mut egui::Ui)| if l.wide {
                let half = (w - 48.0) * 0.5;
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| { ui.set_width(half); a(s, ui); });
                    ui.add_space(48.0);
                    ui.vertical(|ui| { ui.set_width(half); b(s, ui); });
                });
            } else { a(s, ui); ui.add_space(14.0); b(s, ui); };
            match s {
                Sheet::Gest => {
                    two(self, ui, |s, ui| s.gesture_card(ui, false), |s, ui| s.gesture_card(ui, true));
                    ui.add_space(12.0);
                    if let Some(n) = self.set_row(ui, tr("Подвійний дотик"), &[tr("Наближає"), tr("Уся модель")], self.phone.whole as usize) { self.phone.whole = n == 1; save_setting("double", if n == 1 { "whole" } else { "zoom" }); }
                    if let Some(n) = self.set_row(ui, tr("Дотик повз модель"), &[tr("Ховає все"), tr("Нічого")], self.phone.keep as usize) { self.phone.keep = n == 1; save_setting("miss", if n == 1 { "keep" } else { "hide" }); }
                    ui.add_space(8.0);
                    self.label(ui, tr("Щипок двома пальцями змінює масштаб в обох варіантах"));
                }
                Sheet::Default => self.default_page(ui),
                _ => two(self, ui, Self::set_look, Self::set_app),
            }
            if !l.wide { ui.add_space(18.0); ui.vertical_centered(|ui| ui.label(RichText::new(ver).size(12.0).color(p.dim))); }
            ui.add_space(foot + 8.0);
        });
    }
    fn head_line(&self, ui: &mut egui::Ui, text: &str) { ui.label(RichText::new(text).font(bold(13.0)).color(self.pal().dim)); ui.add_space(2.0); }
    /// Рядок налаштувань: назва ліворуч, вибір праворуч.
    fn set_row(&self, ui: &mut egui::Ui, text: &str, names: &[&str], now: usize) -> Option<usize> {
        let w = ui.available_width();
        let (r, _) = ui.allocate_exact_size(vec2(w, 46.0), Sense::hover());
        let g = ui.painter().layout_no_wrap(text.into(), FontId::proportional(14.0), self.pal().text);
        let k = (w - g.size().x - 12.0).min(216.0);
        ui.painter().galley(pos2(r.left(), r.center().y - g.size().y * 0.5), g, self.pal().text);
        self.segments_at(ui, text, Rect::from_center_size(pos2(r.right() - k * 0.5, r.center().y), vec2(k, 38.0)), names, now)
    }
    fn set_switch(&self, ui: &mut egui::Ui, text: &str, on: bool) -> bool {
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(14.0), self.pal().text);
        self.knob(ui, pos2(r.right() - 23.0, r.center().y), 1.35, on);
        resp.clicked()
    }
    fn set_link(&self, ui: &mut egui::Ui, text: &str, value: &str) -> bool {
        let p = self.pal();
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::click());
        if resp.is_pointer_button_down_on() { ui.painter().rect_filled(r.expand2(vec2(8.0, 0.0)), 9.0, p.hover); }
        ui.painter().text(r.left_center(), Align2::LEFT_CENTER, text, FontId::proportional(14.0), p.text);
        ui.painter().text(pos2(r.right() - 26.0, r.center().y), Align2::RIGHT_CENTER, value, FontId::proportional(14.0), p.dim);
        icons::paint(ui.painter(), Rect::from_center_size(pos2(r.right() - 10.0, r.center().y), vec2(20.0, 20.0)), Icon::Next, p.icon, p.icon);
        resp.clicked()
    }
    fn set_look(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.head_line(ui, tr("Показ"));
        if let Some(n) = self.set_row(ui, tr("Тема"), &[tr("Темна"), tr("Нічна"), tr("Світла")], self.theme.index()) { self.set_theme(&ctx, n); }
        if let Some(n) = self.set_row(ui, tr("Проєкція"), &[tr("Перспектива"), tr("Паралельна")], self.cam.ortho as usize) { self.set_ortho(n == 1); }
        if let Some(n) = self.set_row(ui, tr("Розміри"), &[tr("мм"), tr("дюйми")], inch() as usize) { INCH.store(n == 1, Ordering::Relaxed); save_setting("units", if n == 1 { "in" } else { "mm" }); }
        if let Some(n) = self.set_row(ui, tr("При відкритті"), &[tr("Кнопки"), tr("Лише модель")], self.clean as usize) { self.set_clean(n == 1); }
        if self.set_switch(ui, tr("Сітка на підлозі"), self.grid) { self.set_grid(!self.grid); }
        if self.set_switch(ui, tr("Куб виду"), self.phone.cube) { self.phone.cube ^= true; save_setting("cube", if self.phone.cube { "on" } else { "off" }); }
    }
    fn set_app(&mut self, ui: &mut egui::Ui) {
        self.head_line(ui, tr("Програма"));
        if let Some(n) = self.set_row(ui, tr("Якість"), &[tr("Швидко"), tr("Баланс"), tr("Якісно")], self.quality as usize) { self.quality = n as u8; save_setting("quality", &n.to_string()); self.ren.lock().unwrap().set_quality(n as u8); }
        if droid::turns() { self.set_turn(ui); }
        const LANGS: [&str; 3] = ["auto", "uk", "en"];
        let now = LANGS.iter().position(|l| *l == setting("lang")).unwrap_or(0);
        if let Some(n) = self.set_row(ui, tr("Мова"), &[tr("Авто"), "УКР", "ENG"], now) { save_setting("lang", LANGS[n]); lang::set(LANGS[n]); }
        if self.set_link(ui, tr("Жести"), tr(if self.phone.swap { "Навпаки" } else { "Звичайні" })) { self.phone.sheet = Sheet::Gest; }
        // На iOS програму для файлів щоразу вибирає система.
        if !cfg!(feature = "ios") && self.set_link(ui, tr("Програма за замовчуванням"), "") { self.phone.sheet = Sheet::Default; }
    }
    fn set_turn(&mut self, ui: &mut egui::Ui) {
        // Довгі слова не стають поруч із назвою на вузькому екрані: тоді вибір окремим рядком.
        let names = [tr("Авто"), tr("Горизонтально"), tr("Вертикально")];
        let now = [0, 2, 1][self.phone.turn as usize];
        let w = ui.available_width();
        let hit = if w < 400.0 {
            let (r, _) = ui.allocate_exact_size(vec2(w, 70.0), Sense::hover());
            ui.painter().text(pos2(r.left(), r.top() + 15.0), Align2::LEFT_CENTER, tr("Положення екрана"), FontId::proportional(14.0), self.pal().text);
            self.segments_at(ui, "turn", Rect::from_min_max(pos2(r.left(), r.top() + 29.0), pos2(r.right(), r.top() + 67.0)), &names, now)
        } else {
            let (r, _) = ui.allocate_exact_size(vec2(w, 46.0), Sense::hover());
            ui.painter().text(r.left_center(), Align2::LEFT_CENTER, tr("Екран"), FontId::proportional(14.0), self.pal().text);
            self.segments_at(ui, "turn", Rect::from_center_size(pos2(r.right() - 160.0, r.center().y), vec2(320.0, 38.0)), &names, now)
        };
        if let Some(n) = hit { self.phone.turn = [0, 2, 1][n]; save_setting("turn", &self.phone.turn.to_string()); droid::turn(self.phone.turn, self.phone.flip); }
        if self.set_switch(ui, tr("Автообертання екрана"), self.phone.flip) { self.phone.flip ^= true; save_setting("flip", if self.phone.flip { "on" } else { "off" }); droid::turn(self.phone.turn, self.phone.flip); }
    }
    /// Картка одного з двох варіантів жестів: кола-пальці та що вони роблять.
    fn gesture_card(&mut self, ui: &mut egui::Ui, swap: bool) {
        let p = self.pal();
        let on = self.phone.swap == swap;
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 112.0), Sense::click());
        ui.painter().rect(r, 12.0, p.hover, Stroke::new(if on { 2.0_f32 } else { 1.0 }, if on { YELLOW } else { p.border }), StrokeKind::Inside);
        ui.painter().text(pos2(r.left() + 14.0, r.top() + 20.0), Align2::LEFT_CENTER, tr(if swap { "Навпаки" } else { "Звичайні" }), bold(15.0), p.text);
        let dot = pos2(r.right() - 22.0, r.top() + 20.0);
        ui.painter().circle_stroke(dot, 8.0, Stroke::new(1.8_f32, if on { p.accent } else { p.dim }));
        if on { ui.painter().circle_filled(dot, 4.5, p.accent); }
        for (i, fingers) in [1, 2].into_iter().enumerate() {
            let y = r.top() + 52.0 + 32.0 * i as f32;
            for k in 0..fingers { ui.painter().circle(pos2(r.left() + 26.0 + if fingers == 2 { -7.0 + 14.0 * k as f32 } else { 0.0 }, y), 7.0, p.accent.gamma_multiply(0.35), Stroke::new(1.8_f32, p.accent)); }
            let turns = (fingers == 1) != swap;
            ui.painter().text(pos2(r.left() + 54.0, y), Align2::LEFT_CENTER, tr(match (fingers, turns) { (1, true) => "Один палець обертає", (1, false) => "Один палець пересуває", (_, true) => "Два пальці обертають", _ => "Два пальці пересувають" }), FontId::proportional(14.0), p.text);
        }
        if resp.clicked() { self.phone.swap = swap; save_setting("gesture", if swap { "swap" } else { "normal" }); }
    }
    fn default_page(&mut self, ui: &mut egui::Ui) {
        let p = self.pal();
        let text = |ui: &mut egui::Ui, t: &str, z: f32, col| { ui.add(egui::Label::new(RichText::new(t).size(z).color(col)).wrap()); };
        text(ui, tr(if KAD { "CAD-файли відкриватимуться в Шибці КАД одним дотиком: з провідника, завантажень і месенджерів." } else { "3D-файли відкриватимуться в Шибці одним дотиком: з провідника, завантажень і месенджерів." }), 15.0, p.text);
        ui.add_space(8.0);
        for (i, t) in [if KAD { "Торкніться STEP або IGES у провіднику" } else { "Торкніться STL або 3MF у провіднику" }, if KAD { "Виберіть «Шибка КАД»" } else { "Виберіть «Шибка»" }, "Натисніть «Завжди»"].into_iter().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), Sense::hover());
            let at = pos2(r.left() + 14.0, r.center().y);
            ui.painter().circle_filled(at, 14.0, p.hover);
            ui.painter().text(at, Align2::CENTER_CENTER, i + 1, bold(14.0), p.text);
            ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, tr(t), FontId::proportional(15.0), p.text);
        }
        ui.add_space(8.0);
        text(ui, tr("Android не питає? Файли вже відкриває інша програма. Скиньте це в її налаштуваннях: «Відкривати за замовчуванням»."), 13.0, p.dim);
        ui.add_space(14.0);
        let w = ui.available_width().min(340.0);
        if self.wide(ui, w, None, tr("Програми в налаштуваннях Android"), false) { droid::apps(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(steps: &[(f32, f32)]) -> Kind2 { let mut g = Grip::default(); for (d, z) in steps { g.feel(vec2(*d, 0.0), *z); } g.kind }
    #[test]
    fn two_fingers_turn_or_zoom() {
        // Обертання з тремтінням пальців лишається обертанням, розведення - масштабом.
        let shaky: Vec<_> = (0..60).map(|i| (4.0, if i % 2 == 0 { 1.02 } else { 0.985 })).collect();
        assert_eq!(run(&shaky), Kind2::Turn);
        assert_eq!(run(&[(0.6, 1.03); 12]), Kind2::Zoom);
        assert_eq!(run(&[(0.5, 1.001); 4]), Kind2::Unsure);
        let mut both = vec![(5.0, 1.0); 10];
        both.extend([(0.3, 1.05); 12]);
        assert_eq!(run(&both), Kind2::Zoom);
    }
}
