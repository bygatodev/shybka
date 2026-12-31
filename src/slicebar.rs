//! Меню «Слайсер» поруч із нижньою панеллю: фарба, філаменти, столи, службові частини. Кнопка є, лише коли їй є що показати.
use crate::*;

/// Що показувати з даних слайсера.
#[derive(Clone, Copy, PartialEq)]
pub struct Show { pub paint: bool, /// Сховані філаменти, біт на номер.
    pub hide: u32, pub plate: u16, pub service: bool }
/// Замість номера столу: лише те, що лежить поза столами.
pub const OFF: u16 = u16::MAX;
impl Show {
    pub const ALL: Show = Show { paint: true, hide: 0, plate: 0, service: false };
    fn placed(&self, it: &Item) -> bool { match self.plate { 0 => true, OFF => it.part.plate == 0, n => it.part.plate == n } }
    /// Філаменти, які зараз видно на тілі.
    fn slots(&self, it: &Item) -> u32 { if self.paint && it.part.mapped { it.slots } else { bit(it.part.slot) } }
    /// Чи видно звичайне тіло, хоча б частково.
    pub fn body(&self, it: &Item) -> bool {
        let s = self.slots(it);
        it.part.role == Role::Normal && it.visible && self.placed(it) && (s == 0 || s & !self.hide != 0)
    }
    pub fn ghost(&self, it: &Item) -> bool { it.part.role != Role::Normal && self.service && it.visible && self.placed(it) }
    /// Частину тіла сховано разом із філаментом.
    pub fn partial(&self, it: &Item) -> bool { self.paint && it.part.mapped && it.slots & self.hide != 0 }
    /// Є схований філамент: ця частина тіла (або все) малюється майже прозорою.
    pub fn faded(&self, it: &Item) -> bool { it.part.role == Role::Normal && it.visible && self.placed(it) && self.slots(it) & self.hide != 0 }
    /// Чи стоїть тіло у списку ліворуч.
    pub fn listed(&self, it: &Item) -> bool { self.placed(it) && (self.service || it.part.role == Role::Normal) }
}
/// «Стіл 2», а з власною назвою - «Стіл 2 · Корпуси». Назви на кшталт «plate-1» слайсери й сайти ставлять самі.
fn plate_name(n: u16, own: &str) -> String {
    let name = tf("Стіл {}", &[&n]);
    let word = own.trim().to_lowercase();
    let auto = ["plate", "стіл", "стол"].iter().any(|w| word.strip_prefix(w).is_some_and(|r| r.chars().all(|c| c.is_ascii_digit() || " -_#.".contains(c))));
    if word.is_empty() || auto { name } else { format!("{name} · {}", own.trim()) }
}
pub fn bit(n: u8) -> u32 { if (1..=32).contains(&n) { 1 << (n - 1) } else { 0 } }
/// Філаменти тіла: у розфарбованого їх кілька.
pub fn slots(p: &Part) -> u32 { if p.mapped { p.vcol.iter().step_by(3).fold(bit(p.slot), |s, c| s | bit(c[3])) } else { bit(p.slot) } }

#[derive(Clone, Copy, PartialEq)]
pub enum Tool { Paint, Fils, Plates, Service }

/// Усі столи моделі з назвами; 0 - усі разом.
pub fn plates(d: &Doc) -> Vec<(u16, String)> {
    std::iter::once((0, tr("Усі столи").to_string())).chain(d.print.plates.iter().map(|(n, t)| (*n, plate_name(*n, t)))).chain(d.loose.then(|| (OFF, tr("Поза столами").to_string()))).collect()
}

/// Ширина нижньої панелі: 14 кнопок, два роздільники, поля.
const MAIN: f32 = 502.0;
/// Проміжок між нижньою панеллю та меню слайсера.
const GAP: f32 = 3.0;
/// Картка з двома кнопками; такі самі з обох країв верхнього ряду.
pub const SIDE: f32 = 78.0;
/// Найменша ширина вмісту, за якої влазить підпис «Слайсер».
const LABEL: f32 = 46.0;

impl App {
    pub fn tools(&self) -> Vec<Tool> {
        let Some(d) = &self.doc else { return vec![] };
        let mut v = vec![];
        if d.items.iter().any(|i| i.part.mapped) { v.push(Tool::Paint); }
        if !d.print.fils.is_empty() && d.used != 0 { v.push(Tool::Fils); }
        if d.print.plates.len() + d.loose as usize > 1 { v.push(Tool::Plates); }
        if d.items.iter().any(|i| i.part.role != Role::Normal) { v.push(Tool::Service); }
        v
    }
    fn tools_w(n: usize) -> f32 { (n as f32 * 34.0 - 2.0).max(LABEL) + 12.0 }
    /// Лівий край і ширина обох нижніх панелей разом. За ними рівняється й верхній ряд.
    pub fn span(&self, ctx: &egui::Context) -> (f32, f32) {
        let n = self.tools().len();
        let w = MAIN + if n > 0 { GAP + Self::tools_w(n) } else { 0.0 };
        (((ctx.content_rect().width() - w) * 0.5).round(), w)
    }
    pub fn slicer_bar(&mut self, ctx: &egui::Context) {
        let tools = self.tools();
        if tools.is_empty() { return; }
        let (x, w) = self.span(ctx);
        let n = tools.len();
        let bar = egui::Area::new("slicer".into()).pivot(Align2::RIGHT_BOTTOM).fixed_pos(pos2(x + w, ctx.content_rect().bottom() - 12.0)).show(ctx, |ui| self.card().show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.group(ui, tr("Слайсер"), |s, ui| {
                let full = n as f32 * 34.0 - 2.0;
                let (r, _) = ui.allocate_exact_size(vec2(full.max(LABEL), 30.0), Sense::hover());
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_center_size(r.center(), vec2(full, 30.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                for t in &tools { s.tool(&mut ui, *t); }
            });
        })).response.rect;
        match self.menu { Menu::Fils if tools.contains(&Tool::Fils) => self.fils_menu(ctx, bar), Menu::Plates if tools.contains(&Tool::Plates) => self.plates_menu(ctx, bar), _ => {} }
    }
    fn tool(&mut self, ui: &mut egui::Ui, t: Tool) {
        match t {
            Tool::Paint => if self.btn(ui, Icon::Paint, self.view.paint, tr(if self.view.paint { "Фарба. Показати кольори самих філаментів" } else { "Показати фарбу" })) { self.view.paint ^= true; self.rebound(); },
            Tool::Fils => if self.btn(ui, Icon::Spool, self.menu == Menu::Fils || self.view.hide != 0, tr("Філаменти")) { self.toggle(Menu::Fils); },
            Tool::Plates => if self.btn(ui, Icon::Bed, self.menu == Menu::Plates || self.view.plate != 0, tr("Столи")) { self.toggle(Menu::Plates); },
            // Кнопка показує або ховає всі одразу; окремо - у списку ліворуч.
            Tool::Service => if self.btn(ui, Icon::Parts, self.view.service, tr(if self.view.service { "Сховати службові частини" } else { "Показати службові частини: від'ємні об'єми, модифікатори, підтримки" })) {
                self.view.service ^= true;
                if let Some(d) = self.doc.as_mut().filter(|_| self.view.service) { d.items.iter_mut().filter(|i| i.part.role != Role::Normal).for_each(|i| i.visible = true); }
            },
        }
    }
    /// Список над меню слайсера. Рядок: кольоровий квадрат або номер, текст, праворуч позначка.
    fn popup(&self, ctx: &egui::Context, bar: Rect, add: impl FnOnce(&mut egui::Ui)) -> Rect {
        // Над розрізом чи підказкою лінійки, якщо вони тут стоять.
        let top = self.at.low.iter().filter(|r| r.right() > bar.center().x - 110.0).map(|r| r.top()).fold(bar.top(), f32::min);
        let room = (top - 90.0).max(80.0);
        egui::Area::new("slicer_menu".into()).order(egui::Order::Foreground).pivot(Align2::CENTER_BOTTOM).fixed_pos(pos2(bar.center().x, top - 8.0)).show(ctx, |ui| self.card().inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            // Вікно пам'ятає висоту попереднього меню: без найменшої висоти довший список обрізався б.
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, add);
        })).response.rect
    }
    fn fils_menu(&mut self, ctx: &egui::Context, bar: Rect) {
        let (Some(d), p) = (&self.doc, self.pal()) else { return };
        let (mut toggled, mut only, hide) = (None, None, self.view.hide);
        let used = d.used;
        let area = self.popup(ctx, bar, |ui| for (i, (c, kind)) in d.print.fils.iter().enumerate().take(32).filter(|f| d.used >> f.0 & 1 == 1) {
            let (r, resp) = ui.allocate_exact_size(vec2(172.0, 32.0), Sense::click());
            let on = hide >> i & 1 == 0;
            let eye = Rect::from_center_size(pos2(r.right() - 18.0, r.center().y), vec2(28.0, 28.0));
            let er = ui.interact(eye, ui.id().with((i, "eye")), Sense::click());
            if resp.hovered() || er.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
            if er.hovered() { ui.painter().rect_filled(eye, 5.0, p.border); }
            let c = load::shown(*c);
            let tile = Rect::from_center_size(pos2(r.left() + 20.0, r.center().y), vec2(18.0, 18.0));
            ui.painter().rect(tile, 5.0, Color32::from_rgb(c[0], c[1], c[2]).gamma_multiply(if on { 1.0 } else { 0.3 }), Stroke::new(1.0_f32, p.dim.gamma_multiply(0.6)), StrokeKind::Inside);
            let ink = if on { p.text } else { p.dim };
            ui.painter().text(pos2(r.left() + 40.0, r.center().y), Align2::LEFT_CENTER, i + 1, FontId::new(13.0, FontFamily::Name("b".into())), ink);
            ui.painter().with_clip_rect(r.with_max_x(r.right() - 34.0)).text(pos2(r.left() + 62.0, r.center().y), Align2::LEFT_CENTER, kind, FontId::proportional(13.0), ink);
            icons::paint(ui.painter(), Rect::from_center_size(eye.center(), vec2(17.0, 17.0)), if on { Icon::Eye } else { Icon::EyeOff }, if on { p.icon } else { p.dim }, p.accent);
            if er.on_hover_text(tr(if on { "Зробити прозорим" } else { "Показати" })).clicked() { toggled = Some(i) }
            else if resp.on_hover_text(tr("Клацніть, щоб виділити цей колір: решта стане прозорою.\nЩе раз - показати все.")).clicked() { only = Some(i) }
        });
        if let Some(i) = only {
            // Цей колір уже виділено - повертаємо все.
            let rest = used & !(1 << i);
            self.view.hide = if hide & used == rest { 0 } else { rest };
        } else if let Some(i) = toggled { self.view.hide ^= 1 << i; }
        if self.view.hide != hide { self.clear_marks(); self.rebound(); }
        self.dismiss(ctx, area, bar);
    }
    fn plates_menu(&mut self, ctx: &egui::Context, bar: Rect) {
        let (Some(d), p) = (&self.doc, self.pal()) else { return };
        let mut pick = None;
        let now = self.view.plate;
        let area = self.popup(ctx, bar, |ui| for (n, name) in plates(d) {
            let (r, resp) = ui.allocate_exact_size(vec2(172.0, 32.0), Sense::click());
            if n == now { ui.painter().rect_filled(r, 6.0, YELLOW); } else if resp.hovered() { ui.painter().rect_filled(r, 6.0, p.hover); }
            let ink = if n == now { ON_YELLOW } else { p.text };
            let g = egui::WidgetText::from(RichText::new(&name).color(ink)).into_galley(ui, Some(egui::TextWrapMode::Truncate), r.width() - 20.0, egui::TextStyle::Body);
            ui.painter().galley(r.center() - g.size() * 0.5, g, ink);
            if resp.on_hover_text(name).clicked() { pick = Some(n); }
        });
        if let Some(n) = pick {
            self.menu = Menu::None;
            if n != now {
                self.view.plate = n;
                self.clear_marks();
                self.rebound();
                let t = self.fitted(self.cam.yaw, self.cam.pitch);
                self.go(ctx, t);
            }
        } else { self.dismiss(ctx, area, bar); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(role: Role, plate: u16, slot: u8, paint: &[u8]) -> Item {
        let part = Part { role, plate, slot, mapped: !paint.is_empty(), vcol: paint.iter().flat_map(|n| [[0, 0, 0, *n]; 3]).collect(), ..Default::default() };
        Item { slots: slots(&part), part: Arc::new(part), visible: true, bounds: (Vec3::ZERO, Vec3::ONE), tris: 1, stats: None, edges: true }
    }
    #[test]
    fn plates_are_named_alike() {
        for own in ["", "plate-1", "Plate 1", "Стіл 1", " "] { assert_eq!(plate_name(1, own), "Стіл 1", "{own}"); }
        assert_eq!(plate_name(2, "Корпуси"), "Стіл 2 · Корпуси");
        assert_eq!(plate_name(3, "Plates for Ann"), "Стіл 3 · Plates for Ann");
    }
    #[test]
    fn what_is_shown() {
        let (a, b, neg) = (item(Role::Normal, 1, 1, &[1, 3]), item(Role::Normal, 2, 2, &[]), item(Role::Negative, 1, 1, &[]));
        let all = Show::ALL;
        assert!(all.body(&a) && all.body(&b) && !all.body(&neg) && !all.ghost(&neg) && !all.listed(&neg));
        let s = Show { service: true, plate: 2, ..all };
        assert!(!s.body(&a) && s.body(&b) && !s.ghost(&neg) && Show { plate: 1, ..s }.ghost(&neg));
        let loose = item(Role::Normal, 0, 1, &[]);
        assert!(Show { plate: OFF, ..all }.body(&loose) && !Show { plate: OFF, ..all }.body(&a) && !Show { plate: 1, ..all }.body(&loose));
        // Сховано перший філамент: розфарбоване тіло лишається частково, а без фарби зникає цілком.
        let s = Show { hide: bit(1), ..all };
        assert!(s.body(&a) && s.partial(&a) && s.faded(&a) && !s.faded(&b) && !Show { service: true, ..s }.faded(&neg) && !Show { paint: false, ..s }.body(&a));
        assert!(!Show { hide: bit(1) | bit(3), ..all }.body(&a));
        // Номери поза межами не ховаються й не псують чужих.
        assert_eq!((bit(0), bit(33), bit(255), bit(32)), (0, 0, 0, 1 << 31));
        assert!(Show { hide: u32::MAX, ..all }.body(&item(Role::Normal, 0, 0, &[])));
    }
}
