//! Мініатюра без відеокарти: z-буфер на процесорі, той самий ракурс і те саме світло, що й у програмі.
use crate::load::{shown, Part, DEFAULT_COLOR};
use crate::mesh::bounds;
use glam::{Vec2, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy)]
struct Px { z: f32, n: Vec3, c: [u8; 3] }
const EMPTY: Px = Px { z: f32::INFINITY, n: Vec3::ZERO, c: [0; 3] };

/// RGBA зі звичайною (не помноженою) прозорістю, `size` x `size`.
pub fn render<P: std::borrow::Borrow<Part>>(parts: &[P], size: usize) -> Vec<u8> {
    let ss = if size <= 300 { 3 } else { 2 };
    let n = size * ss;
    let list: Vec<&Part> = parts.iter().map(|p| p.borrow()).filter(|p| !p.hidden).collect();
    let (lo, hi) = list.iter().map(|p| bounds(p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let (yaw, pitch) = (-0.9f32, 0.60f32);
    let (sy, cy) = yaw.sin_cos();
    let (sp, cp) = pitch.sin_cos();
    let back = Vec3::new(cp * cy, cp * sy, sp);
    let right = Vec3::new(-sy, cy, 0.0);
    let up = back.cross(right);
    let mid = (lo + hi) * 0.5;
    // Рамка за справжніми точками, а не за коробкою: деталь займає весь значок.
    let span = |p: &Part| p.pos.par_iter().with_min_len(65536).map(|v| { let d = Vec3::from(*v) - mid; let q = Vec2::new(d.dot(right), d.dot(up)); (q, q) })
        .reduce(|| (Vec2::INFINITY, Vec2::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let (a, b) = list.iter().map(|p| span(p)).fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
    let k = n as f32 * 0.94 / (b - a).max_element().max(1e-9);
    let c = (a + b) * 0.5;
    let proj = |v: Vec3| { let d = v - mid; Vec3::new((d.dot(right) - c.x) * k + n as f32 * 0.5, n as f32 * 0.5 - (d.dot(up) - c.y) * k, -d.dot(back) * k) };

    // Смуги екрана: кожен потік малює свою, тож об'єднувати нічого не треба.
    let bands = rayon::current_num_threads().clamp(1, 16);
    let h = n.div_ceil(bands);
    let mut buf = vec![EMPTY; n * n];
    buf.par_chunks_mut(n * h).enumerate().for_each(|(i, band)| {
        let (y0, y1) = (i * h, (i * h + band.len() / n));
        for p in &list {
            let base = shown(p.color.unwrap_or(DEFAULT_COLOR));
            for t in 0..p.tris() {
                let w = p.tri(t);
                let [a, b, c] = w.map(proj);
                let (top, bot) = (a.y.min(b.y).min(c.y), a.y.max(b.y).max(c.y));
                if bot < y0 as f32 || top >= y1 as f32 { continue; }
                let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
                if area == 0.0 || !area.is_finite() { continue; }
                let mut nr = (w[1] - w[0]).cross(w[2] - w[0]).normalize_or_zero();
                if nr.dot(back) < 0.0 { nr = -nr; }
                let col = if p.vcol.is_empty() { base } else { let v = p.vcol[if p.idx.is_empty() { t * 3 } else { p.idx[t * 3] as usize }]; shown([v[0], v[1], v[2]]) };
                let uv = p.tex.as_ref().map(|x| (x, [0, 1, 2].map(|k| Vec2::from(p.uv[if p.idx.is_empty() { t * 3 + k } else { p.idx[t * 3 + k] as usize }]))));
                let inv = 1.0 / area;
                let (x0, x1) = ((a.x.min(b.x).min(c.x) - 0.5).ceil().max(0.0) as usize, (a.x.max(b.x).max(c.x) - 0.5).floor().min(n as f32 - 1.0));
                if x1 < 0.0 { continue; }
                for y in ((top - 0.5).ceil().max(y0 as f32) as usize)..=((bot - 0.5).floor().min(y1 as f32 - 1.0).max(-1.0) as isize).max(-1) as usize {
                    if y >= y1 { break; }
                    let fy = y as f32 + 0.5;
                    for x in x0..=x1 as usize {
                        let fx = x as f32 + 0.5;
                        let u = ((b.x - fx) * (c.y - fy) - (b.y - fy) * (c.x - fx)) * inv;
                        let v = ((c.x - fx) * (a.y - fy) - (c.y - fy) * (a.x - fx)) * inv;
                        let s = 1.0 - u - v;
                        if u < 0.0 || v < 0.0 || s < 0.0 { continue; }
                        let z = a.z * u + b.z * v + c.z * s;
                        let q = &mut band[(y - y0) * n + x];
                        // На спільній поверхні зверху пізніша частина, як і в програмі.
                        if z < q.z + 0.01 {
                            let c = uv.as_ref().map_or(col, |(x, k)| { let q = k[0] * u + k[1] * v + k[2] * s; x.at(q.x, q.y) });
                            *q = Px { z: z.min(q.z), n: nr, c };
                        }
                    }
                }
            }
        }
    });
    let light = |l: Vec3| (right * l.x + up * l.y + back * l.z).normalize();
    let (l1, l2) = (light(Vec3::new(-0.35, 0.55, 0.75)), light(Vec3::new(0.7, -0.1, 0.5)));
    let edge_z = n as f32 * 0.02;
    let mut out = vec![0u8; size * size * 4];
    out.par_chunks_mut(size * 4).enumerate().for_each(|(y, row)| for x in 0..size {
        let (mut sum, mut cover) = ([0f32; 3], 0f32);
        for j in 0..ss { for i in 0..ss {
            let (px, py) = (x * ss + i, y * ss + j);
            let q = buf[py * n + px];
            if q.z == f32::INFINITY { continue; }
            let l = 0.40 + 0.40 * q.n.dot(l1).max(0.0) + 0.14 * q.n.dot(l2).max(0.0) + 0.20 * (q.n.z * 0.5 + 0.5);
            // Темна лінія на зламах форми та на контурі.
            let d = (ss / 2).max(1);
            let hard = [(d, 0), (0, d)].iter().any(|(dx, dy)| {
                let (ax, ay) = (px + dx, py + dy);
                if ax >= n || ay >= n { return false; }
                let o = buf[ay * n + ax];
                o.z != f32::INFINITY && (o.n.dot(q.n) < 0.80 || (o.z - q.z).abs() > edge_z)
            });
            let hi = q.c[0].max(q.c[1]).max(q.c[2]) as f32;
            // Чорне: полиск замість підсвічування й світлі ребра, як у вікні програми.
            let dark = ((87.0 - hi) / 70.0).clamp(0.0, 1.0);
            // На темному тлі Провідника чорний силует без контуру губиться.
            let rim = dark > 0.0 && [(d as isize, 0), (-(d as isize), 0), (0, d as isize), (0, -(d as isize))].iter().any(|(dx, dy)| {
                let (ax, ay) = (px as isize + dx, py as isize + dy);
                ax < 0 || ay < 0 || ax >= n as isize || ay >= n as isize || buf[ay as usize * n + ax as usize].z == f32::INFINITY
            });
            let sheen = dark * if hard || rim { 112.0 } else { 20.0 * q.n.dot(l1).max(0.0) + 5.0 * q.n.dot(l2).max(0.0) + 12.0 * (1.0 - q.n.dot(back).abs()).powi(3) };
            let l = if hard { l * 0.35 } else { l };
            for m in 0..3 { sum[m] += (q.c[m] as f32 * l + sheen).min(255.0); }
            cover += 1.0;
        } }
        if cover > 0.0 {
            for m in 0..3 { row[x * 4 + m] = (sum[m] / cover) as u8; }
            row[x * 4 + 3] = (cover / (ss * ss) as f32 * 255.0) as u8;
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn later_part_wins_on_shared_surface() {
        let quad = |r: f32, turn: f32, color| {
            let pos = (0..4).map(|i| { let a = turn + i as f32 * std::f32::consts::FRAC_PI_2; [r * a.cos() + 0.37, r * a.sin() - 0.21, 2.013] }).collect();
            Part { pos, idx: vec![0, 1, 2, 0, 2, 3], color: Some(color), ..Default::default() }
        };
        let px = render(&[quad(50.0, 0.1, [0, 0, 250]), quad(30.0, 0.9, [250, 0, 0])], 128);
        let (red, mixed) = px.chunks_exact(4).filter(|p| p[3] > 0).fold((0, 0), |(r, m), p| (r + (p[0] > 100 && p[2] < 40) as usize, m + (p[0] > 40 && p[2] > 40) as usize));
        assert!(red > 1000 && mixed < red / 6, "{red} {mixed}");
    }
}
