use glam::{Mat4, Vec3};

#[derive(Clone, Copy, PartialEq)]
pub struct Camera { pub yaw: f32, pub pitch: f32, pub dist: f32, pub target: Vec3, pub ortho: bool }

const HALF: f32 = 0.2867; // tan(16°): кут огляду 32°, мало спотворює деталі
const LIM: f32 = std::f32::consts::FRAC_PI_2 - 0.0005;

impl Camera {
    pub fn new() -> Self { let (yaw, pitch) = HOME; Camera { yaw, pitch, dist: 300.0, target: Vec3::ZERO, ortho: false } }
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
    pub fn keep_near(&mut self, mid: Vec3, radius: f32) {
        self.target = mid + (self.target - mid).clamp_length_max(radius * 0.8 + self.dist * HALF * 0.7);
    }
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.008).clamp(-LIM, LIM);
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
    pub fn fit(&mut self, c: Vec3, half: Vec3, aspect: f32) {
        // Точна рамка: найменша відстань, за якої всі кути коробки в кадрі.
        self.target = c;
        let (r, u, b) = (self.right(), self.up(), self.back());
        let (tx, ty) = (HALF * aspect * 0.84, HALF * 0.78);
        self.dist = (0..8).map(|i| {
            let s = |n: i32| if i & n == 0 { -1.0 } else { 1.0 };
            let p = half * Vec3::new(s(1), s(2), s(4));
            let z = if self.ortho { 0.0 } else { p.dot(b) };
            z + (p.dot(r).abs() / tx).max(p.dot(u).abs() / ty)
        }).fold(1e-4, f32::max);
    }
    /// Промінь крізь піксель (той самий відлік, що й у `zoom`).
    pub fn ray(&self, x: f32, y: f32, h: f32, radius: f32) -> (Vec3, Vec3) {
        let k = self.mm_per_px(h);
        let p = self.target + (self.right() * x + self.up() * y) * k;
        if self.ortho { (p + self.back() * (self.dist + radius * 4.0), -self.back()) } else { (self.eye(), (p - self.eye()).normalize()) }
    }
}
pub const HOME: (f32, f32) = (-0.9, 0.72);
