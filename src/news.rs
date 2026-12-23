//! «Що нового»: вікно, яке один раз з'являється після оновлення. Відкрити його знову можна з номера версії в налаштуваннях.
//! Перед кожним випуском оновити `NEWS`.
use crate::panels::VERSION;
use crate::*;

const NEWS: [(&str, &[&str]); 2] = [
    ("Нове", &[
        "Компактніше меню налаштувань: тема, проєкція, сітка, миша та вигляд при відкритті",
        "Режим «Лише модель»: панелі з'являються, коли курсор біля краю вікна",
        "Проєкція й сітка запам'ятовуються, а кнопки миші можна поміняти місцями",
        "Центр обертання на вибір: звичайний, середина моделі або точка під курсором",
        "Центр обертання можна поставити вручну: клацанням або повзунками, з допоміжними сітками",
        "Подвійне клацання наближає місце, ще одне показує всю модель",
    ]),
    ("Виправлено", &[
        "Модель стає рівно посередині: рахується її видимий обрис, а не габаритна коробка",
        "Після зсуву й масштабу модель більше не тікає з екрана під час обертання",
        "Недокачаний або пошкоджений glTF більше не забирає всю пам'ять",
    ]),
];

/// Чи показати новини: програма вже працювала тут раніше, але іншої версії.
fn updated(seen: &str, used_before: bool) -> bool { if seen.is_empty() { used_before } else { seen != VERSION } }
/// Викликати один раз під час запуску.
pub fn pending() -> bool {
    let seen = setting("version");
    if seen == VERSION { return false; }
    // До 0.9.1 версію не записували, зате був розмір вікна.
    let show = updated(&seen, !setting("window").is_empty());
    save_setting("version", VERSION);
    show
}

impl App {
    pub fn news(&mut self, ctx: &egui::Context) {
        if self.menu != Menu::News { return; }
        let p = self.pal();
        const W: f32 = 400.0;
        let bold = |s: &str, z: f32, c| RichText::new(s).family(FontFamily::Name("b".into())).size(z).color(c);
        let room = (ctx.content_rect().height() - 220.0).max(140.0);
        let mut close = false;
        let area = egui::Area::new("news".into()).order(egui::Order::Foreground).anchor(Align2::CENTER_CENTER, Vec2::ZERO).show(ctx, |ui| self.card().inner_margin(Margin::symmetric(24, 20)).show(ui, |ui| {
            ui.set_width(W);
            ui.vertical_centered(|ui| ui.label(bold(&tf("Що нового в Shybka {}", &[&VERSION]), 16.0, p.text)));
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(room).min_scrolled_height(room).show(ui, |ui| {
                ui.set_width(W);
                ui.spacing_mut().item_spacing.y = 5.0;
                for (head, lines) in NEWS {
                    ui.add_space(4.0);
                    ui.label(bold(tr(head), 13.5, p.accent));
                    for l in lines { ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.label(RichText::new("•").color(p.dim));
                        ui.add(egui::Label::new(RichText::new(tr(l)).color(p.text)).wrap());
                    }); }
                }
            });
            ui.add_space(14.0);
            ui.vertical_centered(|ui| {
                let b = egui::Button::new(bold(tr("Зрозуміло"), 13.5, ON_YELLOW)).fill(YELLOW).corner_radius(6.0).min_size(vec2(150.0, 34.0));
                close = ui.add(b).clicked();
            });
        })).response.rect;
        if close { self.menu = Menu::None; } else { self.dismiss(ctx, area, area); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shown_once_after_update() {
        assert!(updated("0.9.0", true) && updated("", true));
        // Перше встановлення й та сама версія: показувати нічого.
        assert!(!updated("", false) && !updated(VERSION, true));
    }
}
