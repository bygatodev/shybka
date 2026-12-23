//! Власні значки, намальовані кодом у сітці 24x24. Вигляди моделі показано кулею, решту - простими знаками.
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq)]
#[cfg_attr(not(feature = "mobile"), allow(dead_code))]
pub enum Icon { Open, Fit, Full, Edges, Faces, Wire, Xray, Section, Measure, Prev, Next, Shown, Hidden, Persp, Ortho, Grid, Up, Dark, Night, Light, Color, Gray, Slice, Plus, Rescan, Eye, EyeOff, Save, Shot, Gear, Copy, Star, StarOff, Clear, Paint, Spool, Bed, Parts, Tiles, List, Info, Dots, Share, Pivot, Turn, Finger, Aim, Flip, Cross, Tools }

pub fn paint(p: &Painter, r: Rect, icon: Icon, ink: Color32, acc: Color32) {
    let k = r.width() / 24.0;
    let at = |x: f32, y: f32| pos2(r.left() + x * k, r.top() + y * k);
    let w = (1.7 * k).max(1.2);
    let st = Stroke::new(w, ink);
    let sa = Stroke::new(w, acc);
    let poly = |v: &[(f32, f32)]| v.iter().map(|q| at(q.0, q.1)).collect::<Vec<Pos2>>();
    let line = |v: &[(f32, f32)], s: Stroke| { p.add(Shape::line(poly(v), s)); };
    let fill = |v: &[(f32, f32)], c: Color32| { p.add(Shape::convex_polygon(poly(v), c, Stroke::NONE)); };
    // Дуга еліпса від кута a до b.
    let arc = |rx: f32, ry: f32, a: f32, b: f32| (0..=20).map(|i| { let t = a + (b - a) * i as f32 / 20.0; (12.0 + rx * t.cos(), 12.0 + ry * t.sin()) }).collect::<Vec<_>>();
    let c = at(12.0, 12.0);
    let ball = 8.8;
    match icon {
        Icon::Open => {
            // Аркуш, що виходить із лотка.
            fill(&[(12.0, 2.5), (18.0, 9.0), (6.0, 9.0)], acc);
            line(&[(12.0, 8.0), (12.0, 15.5)], Stroke::new(w * 1.5, acc));
            line(&[(3.5, 13.0), (3.5, 20.5), (20.5, 20.5), (20.5, 13.0)], st);
        }
        Icon::Save => {
            // Пара до «Відкрити»: стрілка вниз, у лоток.
            fill(&[(12.0, 15.5), (6.0, 9.0), (18.0, 9.0)], acc);
            line(&[(12.0, 2.5), (12.0, 10.0)], Stroke::new(w * 1.5, acc));
            line(&[(3.5, 13.0), (3.5, 20.5), (20.5, 20.5), (20.5, 13.0)], st);
        }
        Icon::Shot => {
            line(&[(3.0, 7.0), (7.0, 7.0), (9.0, 4.0), (15.0, 4.0), (17.0, 7.0), (21.0, 7.0), (21.0, 19.5), (3.0, 19.5), (3.0, 7.0)], st);
            p.circle_filled(at(12.0, 13.0), 3.9 * k, acc);
        }
        Icon::Gear => {
            for i in 0..8 {
                let (s, c) = (TAU * i as f32 / 8.0).sin_cos();
                line(&[(12.0 + 6.4 * c, 12.0 + 6.4 * s), (12.0 + 9.8 * c, 12.0 + 9.8 * s)], Stroke::new(w * 1.9, ink));
            }
            p.circle_stroke(c, 6.2 * k, Stroke::new(w * 1.25, ink));
            p.circle_filled(c, 2.7 * k, acc);
        }
        Icon::Star | Icon::StarOff => {
            let v: Vec<(f32, f32)> = (0..10).map(|i| { let (s, c) = (PI * i as f32 / 5.0).sin_cos(); let r = if i % 2 == 0 { 9.8 } else { 4.4 }; (12.0 + r * s, 12.8 - r * c) }).collect();
            if icon == Icon::Star {
                // Зірка не опукла: складаємо її з трикутників від центра.
                for i in 0..10 { fill(&[(12.0, 12.8), v[i], v[(i + 1) % 10]], acc); }
                let mut o = v; o.push(o[0]);
                line(&o, Stroke::new(1.0_f32, acc));
            } else { let mut o = v; o.push(o[0]); line(&o, st); }
        }
        Icon::Info => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * k, st);
            line(&[(12.0, 11.0), (12.0, 16.6)], Stroke::new(w * 1.3, acc));
            p.circle_filled(at(12.0, 7.6), 1.35 * k, acc);
        }
        Icon::Dots => for y in [5.0, 12.0, 19.0] { p.circle_filled(at(12.0, y), 2.0 * k, ink); },
        Icon::Pivot => {
            let arc = |a: f32, b: f32| line(&(0..=14).map(|i| { let t = (a + (b - a) * i as f32 / 14.0).to_radians(); (12.0 + 9.0 * t.cos(), 12.0 + 9.0 * t.sin()) }).collect::<Vec<_>>(), st);
            arc(-60.0, 95.0);
            arc(120.0, 275.0);
            line(&[(20.6, 3.0), (16.4, 4.2), (17.6, 8.4)], st);
            line(&[(3.4, 21.0), (7.6, 19.8), (6.4, 15.6)], st);
            p.circle_filled(at(12.0, 12.0), 3.1 * k, acc);
        }
        Icon::Turn => {
            line(&[(3.0, 3.0), (10.5, 3.0), (10.5, 15.0), (3.0, 15.0), (3.0, 3.0)], st);
            line(&[(10.5, 13.5), (21.0, 13.5), (21.0, 21.0), (9.0, 21.0), (9.0, 15.0)], st);
            line(&[(14.0, 4.5), (18.5, 4.5), (18.5, 10.0)], Stroke::new(w * 1.1, acc));
            line(&[(16.0, 7.8), (18.5, 10.3), (21.0, 7.8)], Stroke::new(w * 1.1, acc));
        }
        Icon::Aim => {
            line(&[(12.0, 2.5), (12.0, 21.5)], st);
            line(&[(2.5, 12.0), (21.5, 12.0)], st);
            line(&[(5.5, 5.5), (18.5, 5.5), (18.5, 18.5), (5.5, 18.5), (5.5, 5.5)], Stroke::new(w * 0.7, ink));
            p.circle_filled(at(12.0, 12.0), 3.2 * k, acc);
        }
        Icon::Finger => {
            p.circle_stroke(at(12.0, 12.0), 9.0 * k, st);
            p.circle_stroke(at(12.0, 12.0), 5.6 * k, Stroke::new(w * 0.9, ink));
            p.circle_filled(at(12.0, 12.0), 2.8 * k, acc);
        }
        Icon::Share => {
            line(&[(17.5, 5.5), (6.5, 12.0), (17.5, 18.5)], st);
            for q in [(17.5, 5.5), (6.5, 12.0), (17.5, 18.5)] { p.circle_filled(at(q.0, q.1), 3.0 * k, acc); }
        }
        Icon::Clear => {
            // Шахівниця в рамці: прозорий фон.
            for i in 0..9 { if i % 2 == 0 { let (x, y) = (4.0 + (i % 3) as f32 * 5.4, 4.0 + (i / 3) as f32 * 5.4); fill(&[(x, y), (x + 5.4, y), (x + 5.4, y + 5.4), (x, y + 5.4)], acc); } }
            line(&[(3.2, 3.2), (21.0, 3.2), (21.0, 21.0), (3.2, 21.0), (3.2, 3.2)], st);
        }
        Icon::Paint => {
            // Пензель навскіс, на кінці фарба.
            line(&[(20.5, 3.5), (11.0, 13.0)], Stroke::new(w * 2.0, ink));
            p.circle_filled(at(8.0, 16.0), 4.3 * k, acc);
            fill(&[(3.0, 21.0), (4.4, 13.6), (10.4, 19.6)], acc);
        }
        Icon::Spool => {
            // Котушка: дві щоки, між ними намотка.
            fill(&[(7.5, 6.5), (16.5, 6.5), (16.5, 17.5), (7.5, 17.5)], acc);
            for x in [5.5, 18.5] { line(&[(x, 3.0), (x, 21.0)], Stroke::new(w * 1.5, ink)); }
            for y in [10.2, 13.8] { line(&[(7.5, y), (16.5, y)], Stroke::new(w * 0.7, ink)); }
        }
        Icon::Bed => {
            // Стіл у перспективі, на ньому деталь.
            line(&[(6.5, 12.5), (17.5, 12.5), (21.5, 20.5), (2.5, 20.5), (6.5, 12.5)], st);
            fill(&[(8.5, 4.0), (15.5, 4.0), (15.5, 16.0), (8.5, 16.0)], acc);
        }
        Icon::Parts => {
            // Деталь і вирізаний з неї кут.
            line(&[(13.0, 4.0), (4.0, 4.0), (4.0, 20.0), (20.0, 20.0), (20.0, 11.0), (13.0, 11.0), (13.0, 4.0)], st);
            fill(&[(15.5, 2.5), (21.5, 2.5), (21.5, 8.5), (15.5, 8.5)], acc);
        }
        Icon::Tiles => for i in 0..4 {
            let (x, y) = (3.5 + (i % 2) as f32 * 9.5, 3.5 + (i / 2) as f32 * 9.5);
            fill(&[(x, y), (x + 7.5, y), (x + 7.5, y + 7.5), (x, y + 7.5)], if i == 0 { acc } else { ink });
        },
        Icon::List => for y in [5.5, 12.0, 18.5] {
            p.circle_filled(at(4.5, y), 1.8 * k, acc);
            line(&[(9.0, y), (21.0, y)], st);
        },
        Icon::Copy => {
            line(&[(8.0, 8.0), (20.0, 8.0), (20.0, 20.5), (8.0, 20.5), (8.0, 8.0)], st);
            line(&[(4.0, 15.5), (4.0, 3.5), (16.0, 3.5)], sa);
        }
        Icon::Fit => {
            // Приціл навколо моделі.
            p.circle_stroke(c, 6.6 * k, st);
            p.circle_filled(c, 3.0 * k, acc);
            for (x, y) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0f32)] { line(&[(12.0 + 6.6 * x, 12.0 + 6.6 * y), (12.0 + 10.2 * x, 12.0 + 10.2 * y)], st); }
        }
        Icon::Full => {
            // Стрілки назовні по діагоналі.
            line(&[(13.5, 10.5), (19.5, 4.5)], st);
            line(&[(10.5, 13.5), (4.5, 19.5)], st);
            fill(&[(21.0, 3.0), (21.0, 10.0), (14.0, 3.0)], acc);
            fill(&[(3.0, 21.0), (3.0, 14.0), (10.0, 21.0)], acc);
        }
        Icon::Edges => {
            p.circle_filled(c, ball * k, acc.gamma_multiply(0.35));
            p.circle_stroke(c, ball * k, st);
            line(&arc(ball, 3.2, 0.0, PI), st);
        }
        Icon::Faces => {
            p.circle_filled(c, (ball + 0.6) * k, acc.gamma_multiply(0.55));
            p.circle_filled(at(10.6, 10.4), 6.4 * k, acc);
        }
        Icon::Wire => {
            let s = Stroke::new(w * 0.75, ink);
            p.circle_stroke(c, ball * k, Stroke::new(w * 0.75, acc));
            line(&arc(3.8, ball, 0.0, TAU), s);
            line(&[(12.0 - ball, 12.0), (12.0 + ball, 12.0)], s);
            line(&[(4.6, 7.4), (19.4, 7.4)], s);
            line(&[(4.6, 16.6), (19.4, 16.6)], s);
        }
        Icon::Xray => {
            // Дві кулі, що просвічують одна крізь одну.
            p.circle_filled(at(9.0, 12.0), 6.4 * k, acc.gamma_multiply(0.4));
            p.circle_filled(at(15.0, 12.0), 6.4 * k, acc.gamma_multiply(0.4));
            p.circle_stroke(at(9.0, 12.0), 6.4 * k, st);
            p.circle_stroke(at(15.0, 12.0), 6.4 * k, st);
        }
        Icon::Section => {
            // Куля, розрізана навскіс.
            let h = |d: f32, a: f32| (0..=16).map(|i| { let t = a + PI * i as f32 / 16.0; (12.0 + d + 7.6 * t.cos(), 12.0 + d * 0.6 + 7.6 * t.sin()) }).collect::<Vec<_>>();
            let tilt = -PI / 4.0;
            fill(&h(1.2, tilt), acc);
            let mut o = h(-1.2, tilt + PI);
            o.push(o[0]);
            line(&o, st);
        }
        Icon::Measure => {
            // Розмірна лінія, як на кресленні.
            line(&[(3.0, 5.0), (3.0, 19.0)], st);
            line(&[(21.0, 5.0), (21.0, 19.0)], st);
            line(&[(7.0, 12.0), (17.0, 12.0)], sa);
            fill(&[(4.5, 12.0), (9.5, 8.5), (9.5, 15.5)], acc);
            fill(&[(19.5, 12.0), (14.5, 8.5), (14.5, 15.5)], acc);
        }
        Icon::Prev => line(&[(14.5, 5.5), (8.0, 12.0), (14.5, 18.5)], Stroke::new(w * 1.3, ink)),
        Icon::Next => line(&[(9.5, 5.5), (16.0, 12.0), (9.5, 18.5)], Stroke::new(w * 1.3, ink)),
        Icon::Shown => { p.rect_filled(Rect::from_center_size(c, vec2(17.0, 17.0) * k), 4.0 * k, acc); }
        Icon::Hidden => { p.rect_stroke(Rect::from_center_size(c, vec2(16.0, 16.0) * k), 4.0 * k, Stroke::new(1.2_f32, ink), egui::StrokeKind::Inside); }
        Icon::Persp => {
            // Колія, що сходиться до обрію.
            line(&[(3.0, 20.0), (10.5, 4.0)], st);
            line(&[(21.0, 20.0), (13.5, 4.0)], st);
            for (y, h) in [(8.0, 3.0), (12.5, 5.0), (18.0, 7.6)] { line(&[(12.0 - h, y), (12.0 + h, y)], sa); }
        }
        Icon::Ortho => {
            line(&[(5.5, 3.5), (5.5, 20.5)], st);
            line(&[(18.5, 3.5), (18.5, 20.5)], st);
            for y in [6.5, 12.0, 17.5] { line(&[(5.5, y), (18.5, y)], sa); }
        }
        Icon::Grid => for i in 0..9 {
            let (x, y) = (5.0 + (i % 3) as f32 * 7.0, 5.0 + (i / 3) as f32 * 7.0);
            p.circle_filled(at(x, y), if i == 4 { 2.7 } else { 1.8 } * k, if i == 4 { acc } else { ink });
        },
        Icon::Flip => for (y, s) in [(8.0, 1.0), (16.0, -1.0)] {
            let x = |v: f32| 12.0 + s * v;
            line(&[(x(-9.0), y), (x(9.0), y)], if s > 0.0 { st } else { sa });
            line(&[(x(5.0), y - 4.0), (x(9.0), y), (x(5.0), y + 4.0)], if s > 0.0 { st } else { sa });
        },
        Icon::Cross => for s in [1.0, -1.0] { line(&[(6.0, 12.0 - 6.0 * s), (18.0, 12.0 + 6.0 * s)], Stroke::new(w * 1.2, ink)); },
        Icon::Tools => for (y, x) in [(6.0, 15.5), (12.0, 8.5), (18.0, 13.5)] {
            line(&[(3.5, y), (20.5, y)], st);
            p.circle_filled(at(x, y), 2.9 * k, acc);
        },
        Icon::Up => {
            line(&[(4.0, 20.0), (20.0, 20.0)], st);
            line(&[(12.0, 17.0), (12.0, 9.0)], Stroke::new(w * 1.4, acc));
            fill(&[(12.0, 3.0), (17.5, 10.0), (6.5, 10.0)], acc);
        }
        Icon::Slice => {
            // Сопло над шарами друку.
            fill(&[(7.5, 2.5), (16.5, 2.5), (16.5, 6.5), (13.2, 10.5), (10.8, 10.5), (7.5, 6.5)], acc);
            for (y, h) in [(13.5, 5.0), (17.2, 7.0), (20.9, 9.0)] { line(&[(12.0 - h, y), (12.0 + h, y)], st); }
        }
        Icon::Plus => {
            line(&[(12.0, 5.0), (12.0, 19.0)], Stroke::new(w * 1.2, acc));
            line(&[(5.0, 12.0), (19.0, 12.0)], Stroke::new(w * 1.2, acc));
        }
        Icon::Rescan => {
            line(&arc(7.6, 7.6, -0.5, PI - 0.9), st);
            line(&arc(7.6, 7.6, PI - 0.5, TAU - 0.9), st);
            fill(&[(22.4, 10.4), (16.4, 10.4), (19.4, 5.0)], acc);
            fill(&[(1.6, 13.6), (7.6, 13.6), (4.6, 19.0)], acc);
        }
        Icon::Eye | Icon::EyeOff => {
            line(&arc(9.5, 6.4, 0.0, TAU), st);
            p.circle_filled(c, 2.8 * k, ink);
            if icon == Icon::EyeOff { line(&[(4.5, 19.5), (19.5, 4.5)], Stroke::new(w * 1.3, ink)); }
        }
        Icon::Color => {
            // Три фарби, що перетинаються.
            for (x, y, c) in [(12.0, 8.4, Color32::from_rgb(236, 92, 78)), (8.2, 15.0, Color32::from_rgb(96, 190, 98)), (15.8, 15.0, Color32::from_rgb(84, 148, 240))] { p.circle_filled(at(x, y), 5.4 * k, c); }
        }
        Icon::Gray => for (x, y, a) in [(12.0, 8.4, 1.0), (8.2, 15.0, 0.75), (15.8, 15.0, 0.5f32)] { p.circle_filled(at(x, y), 5.4 * k, Color32::from_gray((190.0 * a) as u8)); },
        Icon::Dark => {
            // Наполовину зафарбоване коло.
            p.circle_stroke(c, 8.2 * k, st);
            let mut half = arc(8.2, 8.2, -PI / 2.0, PI / 2.0);
            half.dedup();
            fill(&half, acc);
        }
        Icon::Night => {
            // Місяць і дві зірки.
            let mut moon = arc(8.6, 8.6, 0.35, TAU - 1.95);
            let n = moon.len();
            // Внутрішній край - дуга між кінцями зовнішнього.
            let (a, b) = (moon[n - 1], moon[0]);
            for i in 1..10 { let t = i as f32 / 10.0; let q = (1.0 - t) * (1.0 - t); let m = 2.0 * t * (1.0 - t); moon.push((a.0 * q + 8.2 * m + b.0 * t * t, a.1 * q + 15.8 * m + b.1 * t * t)); }
            moon.push(b);
            line(&moon, sa);
            for (x, y, z) in [(17.6, 5.6, 1.7), (20.6, 10.4, 1.2)] { p.circle_filled(at(x, y), z * k, ink); }
        }
        Icon::Light => {
            p.circle_filled(c, 4.2 * k, acc);
            for i in 0..8 {
                let (s, c) = (TAU * i as f32 / 8.0).sin_cos();
                line(&[(12.0 + 6.8 * c, 12.0 + 6.8 * s), (12.0 + 9.8 * c, 12.0 + 9.8 * s)], st);
            }
        }
    }
}
