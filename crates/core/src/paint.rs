//! Фарба, нанесена пензлем у слайсері: `paint_color` (Bambu Studio, OrcaSlicer) і `mmu_segmentation` (PrusaSlicer).
//! Кожен трикутник може мати рядок з деревом поділу: слайсер ділить його навпіл, доки межа фарби не стане рівною.
use crate::load::Part;
use crate::mesh::weld;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::sync::Arc;

/// Колір і номер філамента.
type Ink = [u8; 4];
/// Глибше слайсери не ділять; далі - лише пошкоджений файл.
const DEEP: u32 = 32;
const MAX_OUT: usize = 30_000_000;

/// Вузол дерева: або номер філамента (0 - без фарби), або поділ на 2-4 частини.
enum Node { Leaf(u16), Split { sides: u8, special: u8, kids: Vec<Node> } }

/// Рядок читається з кінця, по чотири біти.
fn tree(s: &[u8]) -> Option<Node> {
    let mut it = s.iter().rev().map(|c| (*c as char).to_digit(16));
    let mut next = || it.next()?;
    fn node(next: &mut dyn FnMut() -> Option<u32>, depth: u32) -> Option<Node> {
        let c = next()?;
        let (sides, special) = ((c & 3) as u8, (c >> 2) as u8);
        if sides == 0 {
            if special < 3 { return Some(Node::Leaf(special as u16)); }
            let n = next()?;
            return Some(Node::Leaf(if n == 15 { next()? + 18 } else { n + 3 } as u16));
        }
        if depth >= DEEP || (sides < 3 && special == 3) { return None; }
        // Частини записані у зворотному порядку.
        let mut kids = (0..=sides).map(|_| node(next, depth + 1)).collect::<Option<Vec<_>>>()?;
        kids.reverse();
        Some(Node::Split { sides, special: if sides == 3 { 0 } else { special }, kids })
    }
    node(&mut next, 0)
}
impl Node {
    /// Колір, якщо він один на весь трикутник.
    fn single(&self, col: &impl Fn(u16) -> Ink) -> Option<Ink> {
        match self {
            Node::Leaf(n) => Some(col(*n)),
            Node::Split { kids, .. } => { let c = kids[0].single(col)?; kids[1..].iter().all(|k| k.single(col) == Some(c)).then_some(c) }
        }
    }
}

#[derive(Default)]
struct Fast(u64);
impl Hasher for Fast {
    fn finish(&self) -> u64 { self.0 ^ self.0 >> 32 }
    fn write(&mut self, b: &[u8]) { for b in b { self.write_u64(*b as u64); } }
    fn write_u64(&mut self, v: u64) { self.0 = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
}
/// Вершини та середини поділених сторін. Середина спільна для обох сусідніх трикутників.
struct Mesh { pos: Vec<[f32; 3]>, mid: HashMap<u64, u32, BuildHasherDefault<Fast>> }
fn side(a: u32, b: u32) -> u64 { (a.min(b) as u64) << 32 | a.max(b) as u64 }
impl Mesh {
    fn halve(&mut self, a: u32, b: u32) -> u32 {
        let pos = &mut self.pos;
        *self.mid.entry(side(a, b)).or_insert_with(|| {
            let (p, q) = (pos[a as usize], pos[b as usize]);
            pos.push([0, 1, 2].map(|k| (p[k] + q[k]) * 0.5));
            pos.len() as u32 - 1
        })
    }
    fn split(&mut self, n: &Node, t: [u32; 3], col: &impl Fn(u16) -> Ink, out: &mut Vec<([u32; 3], Ink)>) {
        if let Some(c) = n.single(col) { out.push((t, c)); return; }
        let Node::Split { sides, special, kids } = n else { return };
        let s = *special as usize;
        let [a, b, c] = [t[s], t[(s + 1) % 3], t[(s + 2) % 3]];
        let parts = match sides {
            1 => { let m = self.halve(b, c); vec![[a, b, m], [m, c, a]] }
            2 => { let (m, n) = (self.halve(a, b), self.halve(c, a)); vec![[a, m, n], [m, b, n], [b, c, n]] }
            _ => { let (m, n, k) = (self.halve(a, b), self.halve(b, c), self.halve(c, a)); vec![[a, m, k], [m, b, n], [n, c, k], [m, n, k]] }
        };
        for (k, t) in kids.iter().zip(parts) { self.split(k, t, col, out); }
    }
    /// Якщо сусід поділив спільну сторону, ділимо й тут: інакше в сітці лишаться щілини.
    fn close(&self, t: [u32; 3], out: &mut Vec<[u32; 3]>) {
        if out.len() < MAX_OUT { for k in 0..3 {
            let [a, b, c] = [t[k], t[(k + 1) % 3], t[(k + 2) % 3]];
            if let Some(&m) = self.mid.get(&side(a, b)) {
                self.close([a, m, c], out);
                self.close([m, b, c], out);
                return;
            }
        } }
        out.push(t);
    }
}

/// Розфарбовує тіло. `marks` - номер трикутника й рядок з деревом, за зростанням номерів; `base` - колір трикутника
/// без фарби, `fil` - колір філамента. Початкова сітка лишається в `Part::base`: за нею рахуються розміри й об'єм.
pub fn apply(mut p: Part, marks: &[(u32, Box<[u8]>)], base: impl Fn(usize) -> Ink, fil: impl Fn(u16) -> Ink) -> Part {
    let ok = |t: &[u32]| t.iter().all(|i| p.pos.get(*i as usize).is_some_and(|v| v.iter().all(|c| c.is_finite())));
    let good: Vec<u32> = (0..p.idx.len() as u32 / 3).filter(|t| ok(&p.idx[*t as usize * 3..*t as usize * 3 + 3])).collect();
    p.idx = good.iter().flat_map(|t| { let t = *t as usize * 3; [p.idx[t], p.idx[t + 1], p.idx[t + 2]] }).collect();
    let (pos, idx) = weld(&p);
    let mut m = Mesh { pos: pos.clone(), mid: HashMap::default() };
    let (mut leaves, mut at) = (Vec::with_capacity(good.len()), 0);
    for (t, f) in good.iter().zip(idx.chunks_exact(3)) {
        let plain = base(*t as usize);
        let col = |n: u16| if n == 0 { plain } else { fil(n) };
        while at < marks.len() && marks[at].0 < *t { at += 1; }
        let n = marks.get(at).filter(|k| k.0 == *t).and_then(|k| tree(&k.1)).unwrap_or(Node::Leaf(0));
        m.split(&n, [f[0], f[1], f[2]], &col, &mut leaves);
    }
    (p.pos, p.idx) = (pos, idx);
    let Some(&(_, first)) = leaves.first() else { return p };
    // Фарба того ж філамента нічого не міняє.
    if leaves.iter().all(|l| l.1 == first) && good.first().is_some_and(|t| base(*t as usize) == first) { p.color = Some([first[0], first[1], first[2]]); return p; }
    let whole = Part { name: p.name.clone(), color: p.color, pos: std::mem::take(&mut p.pos), idx: std::mem::take(&mut p.idx), ..Default::default() };
    let mut one = vec![];
    for (t, c) in leaves {
        m.close(t, &mut one);
        for t in one.drain(..) {
            p.pos.extend(t.map(|i| m.pos[i as usize]));
            p.vcol.extend([c; 3]);
        }
    }
    p.mapped = true;
    p.base = Some(Arc::new(whole));
    p
}

/// Кольори, коли у файлі їх немає: головне, щоб фарбу було видно.
pub const SPARE: [[u8; 3]; 8] = [[235, 120, 40], [60, 130, 220], [70, 170, 90], [215, 65, 70], [235, 200, 60], [145, 95, 190], [60, 180, 180], [235, 235, 230]];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::analyze;
    use glam::Vec3;
    const PLAIN: Ink = [9, 9, 9, 1];
    fn fil(n: u16) -> Ink { [n as u8 * 10, 0, 0, n as u8] }
    fn tetra() -> Part {
        Part { pos: vec![[0.0; 3], [8.0, 0.0, 0.0], [0.0, 8.0, 0.0], [0.0, 0.0, 8.0]], idx: vec![0, 2, 1, 0, 1, 3, 0, 3, 2, 1, 2, 3], ..Default::default() }
    }
    fn paint(s: &str) -> Part { apply(tetra(), &[(0, s.as_bytes().into())], |_| PLAIN, fil) }
    fn area(p: &Part, c: Ink) -> f32 {
        (0..p.tris()).filter(|t| p.vcol[t * 3] == c).map(|t| { let [a, b, c] = p.tri(t); (b - a).cross(c - a).length() * 0.5 }).sum()
    }
    #[test]
    fn whole_triangles() {
        // 4 - перший філамент, 8 - другий, 0C - третій, 1C - четвертий, 0FC - вісімнадцятий.
        for (s, n) in [("4", 1), ("8", 2), ("0C", 3), ("1C", 4), ("DC", 16), ("0FC", 18)] {
            let p = paint(s);
            assert_eq!(area(&p, fil(n)), 32.0, "{s}");
            assert_eq!((p.tris(), p.solid().tris()), (4, 4));
        }
    }
    #[test]
    fn split_triangles_stay_closed() {
        // Вершини нульового трикутника: (0,0), (0,8), (8,0). Частини в рядку стоять у тому ж порядку, у якому їх ділить слайсер.
        let where_is = |p: &Part, n: u16| -> Vec<Vec3> { (0..p.tris()).filter(|t| p.vcol[t * 3] == fil(n)).flat_map(|t| p.tri(t)).collect() };
        for (s, size) in [("481", 16.0), ("4802", 8.0), ("40003", 8.0), ("44803", 8.0)] {
            let p = paint(s);
            assert_eq!(area(&p, fil(1)), if s == "44803" { 16.0 } else { size }, "{s}");
            let (a, whole) = (analyze(&p), analyze(&tetra()));
            assert_eq!((a.stats.volume, a.stats.open_edges, a.lines.len()), (whole.stats.volume, 0, whole.lines.len()));
            // Поділена сітка теж без щілин: її можна зберегти.
            let cut = Part { base: None, ..p.clone() };
            let cut = analyze(&cut);
            assert!(cut.stats.open_edges == 0 && (cut.stats.volume - whole.stats.volume).abs() < 1e-3, "{s}");
        }
        // Перша частина - кут біля першої вершини.
        assert!(where_is(&paint("40003"), 1).iter().all(|v| v.x + v.y <= 4.0));
        // Одна сторона: поділ навпроти особливої вершини (0,0), перша частина біля (0,8).
        assert!(where_is(&paint("401"), 1).iter().all(|v| v.y >= v.x));
    }
    #[test]
    fn broken_strings_change_nothing() {
        for s in ["", "3", "zz", "00003x", "D", "C", &"3".repeat(5000)] { assert_eq!(paint(s).color, Some([9, 9, 9]), "{s}"); }
        let mut t = tetra();
        t.idx[0] = 99;
        let p = apply(t, &[(0, (*b"4").into()), (1, (*b"8").into()), (77, (*b"8").into())], |_| PLAIN, fil);
        assert!(p.solid().tris() == 3 && area(&p, fil(2)) == 32.0);
    }
}
