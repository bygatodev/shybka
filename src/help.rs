//! Вікно «Клавіші й миша» та звіт про помилку, після якої програма закрилася.
use crate::lang::tr;
use crate::panels::VERSION;
use crate::*;

const CTRL: &str = if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" };
type Row = (&'static str, String);

/// Два стовпці: миша з файлами та вигляд з інструментами. `swap` - ліва кнопка пересуває.
fn rows(swap: bool) -> [Vec<(&'static str, Vec<Row>)>; 2] {
    let t = |s: &'static str| tr(s).to_string();
    let k = |s: &str| s.to_string();
    let c = |s: &str| format!("{CTRL}+{s}");
    [vec![
        ("Миша", vec![
            ("Обертати", t(if swap { "Права кнопка" } else { "Ліва кнопка" })), ("Пересувати", t(if swap { "Ліва кнопка" } else { "Середня або Shift" })),
            ("Наближати", t("Коліщатко")), ("Наблизити місце", t("Двічі клацнути")), ("Показати все", t("Двічі середньою"))]),
        ("Файли", vec![
            ("Відкрити", k("O")), ("Зберегти як", c("S")), ("Сусідня модель у теці", k("← →")), ("Перечитати файл", k("F5")),
            ("Відкрити у слайсері", k("P")), ("Скріншот у буфер", c("C"))]),
    ], vec![
        ("Вигляд", vec![
            ("Показати все", k("F")), ("Початковий вигляд", k("H")), ("Грані, ребра, сітка", k("E")), ("Кольори моделі", k("C")), ("На весь екран", k("F11")), ("Масштаб кнопок", format!("{CTRL} + − 0"))]),
        ("Інструменти", vec![
            ("Розріз", k("X")), ("Лінійка", k("M")), ("Центр обертання", k("R")), ("Крок назад", k("Esc")), ("Ця підказка", k("F1"))]),
    ]]
}

impl App {
    pub fn help(&mut self, ctx: &egui::Context) {
        if self.menu != Menu::Help { return; }
        let p = self.pal();
        const COL: f32 = 262.0;
        const GAP: f32 = 28.0;
        let bold = |z: f32| FontId::new(z, FontFamily::Name("b".into()));
        let room = (ctx.content_rect().height() - 150.0).max(140.0);
        let mut close = false;
        let area = egui::Area::new("help".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(22, 18)).show(ui, |ui| {
            ui.set_width(COL * 2.0 + GAP);
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.vertical_centered(|ui| ui.label(RichText::new(tr("Клавіші й миша")).font(bold(16.0)).color(p.text)));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(room).show(ui, |ui| {
                ui.set_width(COL * 2.0 + GAP);
                let high = |c: &Vec<(&str, Vec<Row>)>| c.iter().map(|g| 34.0 + 25.0 * g.1.len() as f32).sum::<f32>();
                let all = rows(self.swap);
                let (r, _) = ui.allocate_exact_size(vec2(COL * 2.0 + GAP, high(&all[0]).max(high(&all[1]))), Sense::hover());
                for (n, col) in all.iter().enumerate() {
                    let x = r.left() + n as f32 * (COL + GAP);
                    let mut y = r.top();
                    for (head, rows) in col {
                        ui.painter().text(pos2(x, y + 20.0), Align2::LEFT_CENTER, tr(head), bold(13.0), p.accent);
                        y += 34.0;
                        for (what, key) in rows {
                            let mid = y + 12.5;
                            ui.painter().text(pos2(x, mid), Align2::LEFT_CENTER, tr(what), FontId::proportional(13.0), p.text);
                            let g = ui.painter().layout_no_wrap(key.clone(), FontId::proportional(12.0), p.text);
                            let q = Rect::from_min_max(pos2(x + COL - g.size().x - 14.0, mid - 10.0), pos2(x + COL, mid + 10.0));
                            ui.painter().rect(q, 5.0, p.hover, Stroke::new(1.0_f32, p.border), StrokeKind::Inside);
                            ui.painter().galley(q.center() - g.size() * 0.5, g, p.text);
                            y += 25.0;
                        }
                    }
                }
            });
            ui.add_space(12.0);
            ui.vertical_centered(|ui| close = self.action(ui, tr("Зрозуміло"), 150.0, true));
        })).response.rect;
        if close { self.menu = Menu::None; } else { self.dismiss(ctx, area, area); }
    }

    /// Минулого разу програма закрилася через помилку. Звіт сам нікуди не йде.
    pub fn crash(&mut self, ctx: &egui::Context) {
        if self.menu != Menu::Crash { return; }
        let Some(what) = self.crash.clone() else { self.menu = Menu::None; return };
        let p = self.pal();
        const W: f32 = 400.0;
        let (mut copy, mut close) = (false, false);
        egui::Area::new("crash".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(24, 20)).show(ui, |ui| {
            ui.set_width(W);
            ui.vertical_centered(|ui| ui.label(RichText::new(tr("Минулого разу Shybka закрилася через помилку")).font(FontId::new(15.0, FontFamily::Name("b".into()))).color(p.text)));
            ui.add_space(8.0);
            ui.add(egui::Label::new(RichText::new(tr("Вибачте. Щоб це виправити, скопіюйте звіт і вставте його на сторінці, яка відкриється. У звіті немає назв файлів і тек, сам він нікуди не йде.")).color(p.dim)).wrap());
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                copy = self.action(ui, tr("Скопіювати звіт і відкрити сторінку"), W - 118.0, true);
                close = self.action(ui, tr("Не треба"), 110.0, false);
            });
        }));
        if copy {
            let card = self.ren.lock().unwrap().card.clone();
            ctx.copy_text(format!("Shybka {VERSION}, {} {}\n{card}\nzoom {}%, quality {}\n\n{what}", std::env::consts::OS, std::env::consts::ARCH, self.zoom, self.quality));
            ctx.open_url(egui::OpenUrl::new_tab("https://github.com/bygatodev/shybka/issues/new"));
            self.say(tr("Звіт скопійовано").into(), false);
        }
        if copy || close { self.forget_crash(); self.menu = Menu::None; }
    }
    pub fn forget_crash(&mut self) { self.crash = None; if let Some(f) = setting_file("crash") { let _ = std::fs::remove_file(f); } }
}

/// Помилка в головному потоці закриває програму: лишаємо короткий запис поруч із налаштуваннями.
/// Помилки читання моделей ідуть в інших потоках, їх програма ловить і працює далі.
pub fn arm() {
    let main = std::thread::current().id();
    let was = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |i| {
        if std::thread::current().id() == main {
            let what = i.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| i.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
            let at = i.location().map(|l| format!("{}:{}", l.file().rsplit(['/', '\\']).next().unwrap_or(""), l.line())).unwrap_or_default();
            save_setting("crash", &format!("{at}\n{}", scrub(&what)));
        }
        was(i);
    }));
}
pub fn crashed() -> Option<String> { Some(setting("crash")).filter(|s| !s.is_empty()) }
/// Прибирає шляхи. Краще зайве, ніж чуже ім'я у звіті.
fn scrub(s: &str) -> String {
    s.chars().take(600).collect::<String>().lines().map(|l| match l.find(['/', '\\']) {
        // У шляху бувають пробіли, тож чужим вважаємо все від початку слова зі скісною рискою.
        Some(i) => format!("{}<path>", &l[..l[..i].rfind([' ', '"', '\'', '(']).map_or(0, |n| n + 1)]),
        None => l.to_string(),
    }).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn report_has_no_paths() {
        for (a, b) in [("open C:\\Users\\Олена П\\деталь.stl failed", "open <path>"), ("called on \"/home/olena/x y.stl\"", "called on \"<path>"), ("index 5 out of 3", "index 5 out of 3"), ("a\n\\\\nas\\b", "a\n<path>")] { assert_eq!(super::scrub(a), b); }
    }
    #[test]
    fn mouse_follows_the_setting() {
        assert_eq!(super::rows(false)[0][0].1[0].1, "Ліва кнопка");
        assert_eq!(super::rows(true)[0][0].1[0].1, "Права кнопка");
    }
}
