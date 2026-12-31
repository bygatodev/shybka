use glam::{Mat4, Vec3};

#[derive(Clone, Copy, PartialEq)]
pub struct Camera { pub yaw: f32, pub pitch: f32, pub dist: f32, pub target: Vec3, pub ortho: bool, /// Місце звичайного центра обертання на екрані, у частках відстані. Нуль - рівно посередині.
    pub spot: [f32; 2] }

const HALF: f32 = 0.2867; // tan(16°): кут огляду 32°, мало спотворює деталі
const LIM: f32 = std::f32::consts::FRAC_PI_2 - 0.0005;

impl Camera {
    pub fn new() -> Self { let (yaw, pitch) = HOME; Camera { yaw, pitch, dist: 300.0, target: Vec3::ZERO, ortho: false, spot: [0.0; 2] } }
    /// Від цілі до ока.
    pub fn back(&self) -> Vec3 {
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();
        Vec3::new(cp * cy, cp * sy, sp)
    }
    pub fn right(&self) -> Vec3 { Vec3::new(-self.yaw.sin(), self.yaw.cos(), 0.0) }
    pub fn up(&self) -> Vec3 { self.back().cross(self.right()) }
    pub fn eye(&self) -> Vec3 { self.target + self.back() * self.dist }
    pub fn view(&self) -> Mat4 { Mat4::look_at_rh(self.eye(), self.target, self.up()) }
    pub fn proj(&self, aspect: f32, radius: f32) -> Mat4 {
        let far = self.dist + self.floor_size(radius) * 1.5;
        if self.ortho {
            let h = self.dist * HALF;
            Mat4::orthographic_rh_gl(-h * aspect, h * aspect, -h, h, -far, far)
        } else {
            Mat4::perspective_rh_gl(2.0 * HALF.atan(), aspect, (self.dist * 0.02).max(radius * 3e-4), far)
        }
    }
    /// Півширина сітки: росте разом із відстанню, тож край ніколи не потрапляє в кадр.
    pub fn floor_size(&self, radius: f32) -> f32 { (self.dist + radius) * 20.0 }
    /// Не дає відвести погляд від моделі: хоч частина її завжди лишається на екрані.
    /// `was` - де ціль була до руху: повертати її стрибком не можна, лише не пускати далі.
    pub fn keep_near(&mut self, mid: Vec3, radius: f32, was: Vec3) {
        let max = (radius * 0.8 + self.dist * HALF * 0.7).max(was.distance(mid));
        self.target = mid + (self.target - mid).clamp_length_max(max);
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-LIM, LIM);
    }
    /// Обертає довкола довільної точки: вона лишається на тому самому місці екрана.
    pub fn orbit_at(&mut self, p: Vec3, dx: f32, dy: f32) {
        let d = p - self.target;
        let (x, y, z) = (d.dot(self.right()), d.dot(self.up()), d.dot(self.back()));
        self.orbit(dx, dy);
        self.target = p - self.right() * x - self.up() * y - self.back() * z;
    }
    /// Звичайний центр обертання: те, на що дивляться. Після «Показати все» це середина моделі,
    /// а далі він лишається на тому самому місці екрана, хоч би як зсували й масштабували.
    pub fn heart(&self) -> Vec3 { self.target + (self.right() * self.spot[0] + self.up() * self.spot[1]) * self.dist }
    /// Переносить ціль на глибину точки. Картинка не міняється, а масштаб і зсув далі відповідають тому, на що дивляться.
    pub fn depth_to(&mut self, p: Vec3) {
        let k = (p - self.target).dot(self.back());
        if self.ortho { self.target += self.back() * k; }
        else if self.dist - k > self.dist * 0.05 { self.target += self.back() * k; self.dist -= k; }
    }
    /// Де точка на екрані: пікселі від центра, y вгору. `None` - позаду ока.
    pub fn at(&self, p: Vec3, h: f32) -> Option<(f32, f32)> {
        let d = p - self.target;
        let z = if self.ortho { self.dist } else { self.dist - d.dot(self.back()) };
        (z > self.dist * 1e-3).then(|| { let k = h * 0.5 / (HALF * z); (d.dot(self.right()) * k, d.dot(self.up()) * k) })
    }
    /// Скільки міліметрів в одному пікселі на глибині цілі.
    pub fn mm_per_px(&self, h: f32) -> f32 { 2.0 * self.dist * HALF / h }
    pub fn pan(&mut self, dx: f32, dy: f32, h: f32) {
        let k = self.mm_per_px(h);
        self.target += (self.up() * dy - self.right() * dx) * k;
    }
    /// Точка під курсором лишається на місці. `x`,`y` - пікселі від центра, y вгору.
    pub fn zoom(&mut self, f: f32, x: f32, y: f32, h: f32, radius: f32) {
        let new = (self.dist * f).clamp(radius * 1e-3, radius * 14.0);
        let k = self.mm_per_px(h) * (1.0 - new / self.dist);
        self.target += (self.right() * x + self.up() * y) * k;
        self.dist = new;
    }
    /// Ставить модель рівно посередині вільного місця: рахує видимий обрис, а не габаритну коробку.
    /// `room` - частки половини екрана ліворуч, праворуч, унизу й угорі, які можна зайняти.
    pub fn fit(&mut self, c: Vec3, pts: &[Vec3], aspect: f32, room: [f32; 4]) {
        let (r, u, b) = (self.right(), self.up(), self.back());
        let [al, ar, ab, at] = [room[0] * HALF * aspect, room[1] * HALF * aspect, room[2] * HALF, room[3] * HALF];
        let v: Vec<(f32, f32, f32)> = pts.iter().map(|p| { let d = *p - c; (d.dot(r), d.dot(u), if self.ortho { 0.0 } else { d.dot(b) }) }).collect();
        if v.is_empty() { (self.target, self.spot) = (c, [0.0; 2]); return; }
        // Найменша відстань, за якої обрис уміщується між двома краями.
        let need = |q: &dyn Fn(&(f32, f32, f32)) -> f32, lo: f32, hi: f32| {
            let (m1, m2) = v.iter().fold((f32::MIN, f32::MIN), |m, p| (m.0.max(q(p) + hi * p.2), m.1.max(lo * p.2 - q(p))));
            (m1 + m2) / (lo + hi)
        };
        let near = v.iter().fold(f32::MIN, |m, p| m.max(p.2));
        self.dist = need(&|p| p.0, al, ar).max(need(&|p| p.1, ab, at)).max(near * 1.02).max(1e-4);
        // Перспектива зміщує ближні частини, тож середину обрису шукаємо поділом навпіл.
        let mid = |q: &dyn Fn(&(f32, f32, f32)) -> f32, want: f32| {
            let (mut lo, mut hi) = v.iter().fold((f32::MAX, f32::MIN), |m, p| (m.0.min(q(p)), m.1.max(q(p))));
            let w = (hi - lo) + self.dist;
            (lo, hi) = (lo - w, hi + w);
            for _ in 0..24 {
                let t = (lo + hi) * 0.5;
                let (a, z) = v.iter().fold((f32::MAX, f32::MIN), |m, p| { let s = (q(p) - t) / (self.dist - p.2); (m.0.min(s), m.1.max(s)) });
                if (a + z) * 0.5 > want { lo = t } else { hi = t }
            }
            (lo + hi) * 0.5
        };
        let (x, y) = (mid(&|p| p.0, (ar - al) * 0.5), mid(&|p| p.1, (at - ab) * 0.5));
        self.target = c + r * x + u * y;
        self.spot = [-x / self.dist, -y / self.dist];
    }
    /// Промінь крізь піксель (той самий відлік, що й у `zoom`).
    pub fn ray(&self, x: f32, y: f32, h: f32, radius: f32) -> (Vec3, Vec3) {
        let k = self.mm_per_px(h);
        let p = self.target + (self.right() * x + self.up() * y) * k;
        if self.ortho { (p + self.back() * (self.dist + radius * 4.0), -self.back()) } else { (self.eye(), (p - self.eye()).normalize()) }
    }
}
pub const HOME: (f32, f32) = (-0.9, 0.72);

/// Видима частина відрізка на екрані `size`, у пікселях від його середини, y вниз. `None` - увесь поза екраном.
/// Кінець позаду ока або далеко збоку дав би координати в мільярди пікселів, а пунктир такої довжини забрав би всю пам'ять.
pub fn visible(m: &glam::DMat4, a: glam::DVec3, b: glam::DVec3, size: [f32; 2]) -> Option<[[f32; 2]; 2]> {
    let (mut a, mut b) = (*m * a.extend(1.0), *m * b.extend(1.0));
    let near = a.w.max(b.w) * 1e-3;
    if near <= 0.0 || !(a.is_finite() && b.is_finite()) { return None; }
    if a.w < near { a = a.lerp(b, (near - a.w) / (b.w - a.w)); } else if b.w < near { b = b.lerp(a, (near - b.w) / (a.w - b.w)); }
    let half = size.map(|s| s as f64 * 0.5);
    let p = |v: glam::DVec4| [v.x / v.w * half[0], -v.y / v.w * half[1]];
    let (p, q) = (p(a), p(b));
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for k in 0..2 {
        let (d, edge) = (q[k] - p[k], half[k] + 64.0);
        if d == 0.0 { if p[k].abs() > edge { return None; } continue; }
        let (u, v) = ((-edge - p[k]) / d, (edge - p[k]) / d);
        (from, to) = (from.max(u.min(v)), to.min(u.max(v)));
    }
    (from <= to).then(|| [from, to].map(|t| [0, 1].map(|k| (p[k] + (q[k] - p[k]) * t) as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn spot(c: &Camera, p: Vec3) -> (f32, f32) { let q = c.proj(1.0, 10.0) * c.view() * p.extend(1.0); (q.x / q.w * 500.0, q.y / q.w * 500.0) }
    fn near(a: (f32, f32), b: (f32, f32), e: f32) { assert!((a.0 - b.0).abs() < e && (a.1 - b.1).abs() < e, "{a:?} {b:?}"); }

    #[test]
    fn long_lines_are_cut_to_the_screen() {
        for ortho in [false, true] {
            let c = Camera { ortho, dist: 50.0, ..Camera::new() };
            let m = (c.proj(1.5, 100.0) * c.view()).as_dmat4();
            let see = |a: Vec3, b: Vec3| visible(&m, a.as_dvec3(), b.as_dvec3(), [900.0, 600.0]);
            // Вісь крізь ціль: один кінець далеко позаду ока.
            for far in [51.0, 1e3, 1e7] { for side in [0.0, 0.3] {
                let d = c.back() + c.right() * side;
                let l = see(c.target - d * far, c.target + d * far).unwrap();
                assert!(l.iter().all(|p| p[0].abs() < 515.0 && p[1].abs() < 365.0), "{l:?}");
            } }
            // Короткий відрізок у кадрі не міняється, а повз екран не малюється.
            let (a, b) = (c.target, c.target + c.right() * 3.0);
            let (l, s) = (see(a, b).unwrap(), c.at(b, 600.0).unwrap());
            assert!(l[0][0].abs() < 0.01 && (l[1][0] - s.0).abs() < 0.05 && (l[1][1] + s.1).abs() < 0.05);
            assert!(see(a + c.right() * 900.0, b + c.right() * 900.0).is_none());
            if !ortho { assert!(see(c.eye() + c.back(), c.eye() + c.back() * 9.0).is_none()); }
        }
    }
    #[test]
    fn pivot_stays_on_screen() {
        for ortho in [false, true] {
            let mut c = Camera { ortho, target: Vec3::new(3.0, 1.0, 2.0), ..Camera::new() };
            let p = Vec3::new(20.0, -15.0, 9.0);
            let was = spot(&c, p);
            near(c.at(p, 1000.0).unwrap(), was, 0.1);
            c.depth_to(p);
            near(spot(&c, p), was, 0.1);
            c.orbit_at(p, 90.0, -40.0);
            near(spot(&c, p), was, 0.2);
        }
    }
    #[test]
    fn heart_keeps_its_place() {
        let pts = [Vec3::ZERO, Vec3::new(100.0, 0.0, 0.0), Vec3::new(0.0, 60.0, 0.0), Vec3::new(0.0, 0.0, 80.0)];
        let mid = Vec3::new(50.0, 30.0, 40.0);
        for ortho in [false, true] {
            let mut c = Camera { ortho, ..Camera::new() };
            c.fit(mid, &pts, 1.0, [0.9, 0.9, 0.9, 0.5]);
            assert!(c.heart().distance(mid) < 0.01);
            let was = spot(&c, mid);
            c.orbit_at(c.heart(), 70.0, 25.0);
            near(spot(&c, mid), was, 0.5);
            c.pan(120.0, -40.0, 1000.0);
            c.zoom(0.4, 90.0, 60.0, 1000.0, 100.0);
            near(spot(&c, c.heart()), was, 0.5);
            let p = c.heart();
            c.orbit_at(p, -50.0, 10.0);
            assert!(c.heart().distance(p) < 0.01);
        }
    }
    #[test]
    fn no_jump_after_far_pivot() {
        // Ціль уже далі межі: наступний крихітний зсув не має смикнути картинку.
        let mut c = Camera { target: Vec3::new(500.0, 0.0, 0.0), dist: 100.0, ..Camera::new() };
        let was = c.target;
        c.pan(1.0, 0.0, 1000.0);
        c.keep_near(Vec3::ZERO, 50.0, was);
        assert!(c.target.distance(was) < 1.0);
    }
    #[test]
    fn outline_is_centered() {
        // Кутник: габаритна коробка великою мірою порожня.
        let pts: Vec<Vec3> = [(0, 0, 0), (100, 0, 0), (0, 10, 0), (100, 10, 0), (0, 0, 80), (0, 10, 80), (8, 0, 80), (8, 10, 80)].map(|p| Vec3::new(p.0 as f32, p.1 as f32, p.2 as f32)).to_vec();
        for ortho in [false, true] { for room in [[0.8; 4], [0.9, 0.9, 0.9, 0.6]] {
            let mut c = Camera { ortho, ..Camera::new() };
            c.fit(Vec3::new(50.0, 5.0, 40.0), &pts, 1.0, room);
            let (mut a, mut b) = ((f32::MAX, f32::MAX), (f32::MIN, f32::MIN));
            for p in &pts { let q = spot(&c, *p); a = (a.0.min(q.0), a.1.min(q.1)); b = (b.0.max(q.0), b.1.max(q.1)); }
            near(((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5), ((room[1] - room[0]) * 250.0, (room[3] - room[2]) * 250.0), 1.0);
            assert!(a.0 > -500.0 * room[0] - 1.0 && b.0 < 500.0 * room[1] + 1.0 && a.1 > -500.0 * room[2] - 1.0 && b.1 < 500.0 * room[3] + 1.0);
        } }
    }
}
