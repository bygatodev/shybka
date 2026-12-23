//! Розпізнавання елементів на сітці (вершина, ребро, коло, площина, циліндр) і вимірювання між ними.
use crate::load::Part;
use glam::{DVec3 as V, Vec3};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

const NONE: u32 = u32::MAX;
/// Плавний перехід між гранями: до 30 градусів, як і для чорних ребер.
const SMOOTH: f64 = 0.866;

/// Сусідство трикутників і гострі ребра одного тіла.
pub struct Topo { pos: Vec<[f32; 3]>, idx: Vec<u32>, adj: Vec<u32>, sharp: HashMap<u32, Vec<u32>> }

impl Topo {
    pub fn new(p: &Part) -> Topo {
        let (pos, idx) = crate::mesh::weld(p);
        let nrm = |t: usize| normal(&pos, &idx, t);
        let mut e: Vec<(u64, u32)> = idx.par_chunks_exact(3).enumerate().flat_map_iter(|(t, v)| {
            (0..3).map(move |k| { let (a, b) = (v[k], v[(k + 1) % 3]); (((a.min(b) as u64) << 32) | a.max(b) as u64, (t * 3 + k) as u32) })
        }).collect();
        e.par_sort_unstable();
        let mut adj = vec![NONE; idx.len()];
        let mut sharp: HashMap<u32, Vec<u32>> = HashMap::new();
        let folds = crate::mesh::Folds::new(&pos, &idx);
        let mut doubt = vec![];
        let mut i = 0;
        while i < e.len() {
            let mut j = i + 1;
            while j < e.len() && e[j].0 == e[i].0 { j += 1; }
            let (a, b) = ((e[i].0 >> 32) as u32, e[i].0 as u32);
            let mut hard = j - i != 2;
            if !hard {
                let (x, y) = (e[i].1, e[i + 1].1);
                adj[x as usize] = y / 3;
                adj[y as usize] = x / 3;
                let (n, m) = (nrm(x as usize / 3), nrm(y as usize / 3));
                hard = n.dot(m) < SMOOTH && n != V::ZERO && m != V::ZERO;
                if hard && !folds.plain((a, b), [x / 3, y / 3]) { doubt.push(((a, b), [x / 3, y / 3])); hard = false; }
            }
            if hard && a != b { sharp.entry(a).or_default().push(b); sharp.entry(b).or_default().push(a); }
            i = j;
        }
        for (e, t) in doubt { if folds.real(e, t, &adj) { sharp.entry(e.0).or_default().push(e.1); sharp.entry(e.1).or_default().push(e.0); } }
        Topo { pos, idx, adj, sharp }
    }
    fn v(&self, i: u32) -> V { Vec3::from(self.pos[i as usize]).as_dvec3() }
    fn n(&self, t: usize) -> V { normal(&self.pos, &self.idx, t) }
    fn tri(&self, t: usize) -> [u32; 3] { [self.idx[t * 3], self.idx[t * 3 + 1], self.idx[t * 3 + 2]] }
    /// Заливка від трикутника до сусідів, поки виконується умова.
    fn grow(&self, seed: usize, ok: impl Fn(usize, usize) -> bool) -> Vec<usize> {
        let mut seen = HashSet::from([seed]);
        let mut out = vec![seed];
        let mut i = 0;
        while i < out.len() {
            let t = out[i];
            i += 1;
            for k in 0..3 {
                let m = self.adj[t * 3 + k];
                if m != NONE && !seen.contains(&(m as usize)) && ok(t, m as usize) { seen.insert(m as usize); out.push(m as usize); }
            }
        }
        out
    }
    fn is_sharp(&self, a: u32, b: u32) -> bool { self.sharp.get(&a).is_some_and(|v| v.contains(&b)) }

    /// Елемент під курсором: `hit` - точка на трикутнику `t`, `tol` - радіус прилипання, `free` - лише точка.
    pub fn feature(&self, t: usize, hit: V, tol: f64, free: bool) -> Feature {
        if free || t * 3 >= self.idx.len() { return Feature::point(hit); }
        // Гострі ребра поруч із курсором.
        let mut near = self.grow(t, |_, m| { let v = self.tri(m).map(|i| self.v(i)); dist_tri(hit, v) < tol });
        near.truncate(4000);
        let mut best: Option<(f64, u32, u32)> = None;
        for &t in &near {
            let v = self.tri(t);
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                if !self.is_sharp(a, b) { continue; }
                let d = on_segment(hit, self.v(a), self.v(b)).distance(hit);
                if d < tol && best.is_none_or(|x| d < x.0) { best = Some((d, a, b)); }
            }
        }
        if let Some((_, a, b)) = best {
            // Кут деталі важливіший за ребро.
            for c in [a, b] { if self.v(c).distance(hit) < tol && self.next(if c == a { b } else { a }, c).is_none() { return Feature { kind: Kind::Point(self.v(c)), ..Feature::point(self.v(c)) }.named("Вершина"); } }
            return self.edge(a, b);
        }
        self.face(t, hit)
    }
    /// Продовження ребра без зламу.
    fn next(&self, from: u32, at: u32) -> Option<u32> {
        let d = (self.v(at) - self.v(from)).normalize_or_zero();
        let mut it = self.sharp.get(&at)?.iter().copied().filter(|c| *c != from);
        let c = it.next()?;
        (it.next().is_none() && (self.v(c) - self.v(at)).normalize_or_zero().dot(d) > 0.80).then_some(c)
    }
    fn edge(&self, a: u32, b: u32) -> Feature {
        let mut chain = std::collections::VecDeque::from([a, b]);
        let mut closed = false;
        while let Some(c) = self.next(chain[chain.len() - 2], chain[chain.len() - 1]) {
            if c == chain[0] { closed = true; break; }
            if chain.len() > 200_000 { break; }
            chain.push_back(c);
        }
        if !closed { while let Some(c) = self.next(chain[1], chain[0]) { if chain.len() > 200_000 { break; } chain.push_front(c); } }
        let mut pts: Vec<V> = chain.iter().map(|i| self.v(*i)).collect();
        // Прямий відрізок беремо від зламу до зламу навіть усередині плавного ланцюга.
        if closed { pts.push(pts[0]); }
        let len: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
        let (p, q) = (pts[0], *pts.last().unwrap());
        let lines = pts.windows(2).flat_map(|w| [w[0], w[1]]).collect();
        let straight = !closed && pts.iter().all(|x| on_segment(*x, p, q).distance(*x) < len * 1e-3);
        if straight { return Feature { kind: Kind::Line { a: p, b: q }, name: "Ребро", info: vec![("Довжина", len, Unit::Mm)], at: (p + q) * 0.5, tris: vec![], lines }; }
        if let Some((c, n, r)) = circle(&pts) {
            let mut info = vec![("Ø", r * 2.0, Unit::Mm), ("R", r, Unit::Mm)];
            if !closed { info.push(("Довжина дуги", len, Unit::Mm)); }
            return Feature { kind: Kind::Circle { c, n, r }, name: if closed { "Коло" } else { "Дуга" }, info, at: c, tris: vec![], lines };
        }
        // Складена крива: для вимірювання важливий саме той відрізок, на який вказали.
        let (p, q) = (self.v(a), self.v(b));
        Feature { kind: Kind::Line { a: p, b: q }, name: "Крива", info: vec![("Довжина", len, Unit::Mm)], at: (p + q) * 0.5, tris: vec![], lines }
    }
    fn face(&self, t: usize, hit: V) -> Feature {
        let n = self.n(t);
        if n == V::ZERO { return Feature::point(hit); }
        let o = self.v(self.tri(t)[0]);
        let flat = |t: usize| -> Vec<usize> {
            let (n, o) = (self.n(t), self.v(self.tri(t)[0]));
            self.grow(t, |_, m| { let k = self.n(m); (k.dot(n) > 0.99995 || k == V::ZERO) && self.tri(m).iter().all(|i| { let d = self.v(*i) - o; d.dot(n).abs() <= d.length() * 2e-3 + 1e-6 }) })
        };
        let plane = flat(t);
        if let Some(f) = self.cylinder(t, &plane, flat) { return f; }
        let area: f64 = plane.iter().map(|t| area(self.tri(*t).map(|i| self.v(i)))).sum();
        Feature { kind: Kind::Plane { p: hit - n * (hit - o).dot(n), n }, name: "Площина", info: vec![("Площа", area, Unit::Mm2)], at: hit, tris: self.soup(&plane), lines: vec![] }
    }
    fn soup(&self, t: &[usize]) -> Vec<V> { t.iter().flat_map(|t| self.tri(*t).map(|i| self.v(i))).collect() }

    fn cylinder(&self, seed: usize, f0: &[usize], flat: impl Fn(usize) -> Vec<usize>) -> Option<Feature> {
        let n0 = self.n(seed);
        let inside: HashSet<usize> = f0.iter().copied().collect();
        // Сусідні смужки, що плавно повертають.
        let mut turn: Vec<usize> = vec![];
        for &t in f0 { for k in 0..3 {
            let m = self.adj[t * 3 + k];
            if m == NONE || inside.contains(&(m as usize)) { continue; }
            let d = self.n(m as usize).dot(n0);
            if d > SMOOTH && d < 0.99995 { turn.push(m as usize); }
        } }
        let axis = turn.iter().map(|m| n0.cross(self.n(*m)).normalize_or_zero()).find(|a| turn.iter().filter(|m| self.n(**m).dot(*a).abs() < 0.02).count() * 2 > turn.len())?;
        let side = |m: usize| self.n(m).dot(axis).abs() < 0.02;
        // Сама грань, її сусідки та сусідки сусідок. Через дві смужки коло проходить завжди,
        // тож циліндр доводить лише третя.
        let mut strips = vec![f0.to_vec()];
        let mut seen: HashSet<usize> = inside.clone();
        let mut i = 0;
        while i < strips.len() && strips.len() < 6 {
            for t in strips[i].clone() { for k in 0..3 {
                let m = self.adj[t * 3 + k];
                if m == NONE || seen.contains(&(m as usize)) || !side(m as usize) || self.n(t).dot(self.n(m as usize)) < SMOOTH { continue; }
                let f = flat(m as usize);
                seen.extend(&f);
                strips.push(f);
            } }
            i += 1;
        }
        if strips.len() < 3 { return None; }
        let width = |ts: &[usize]| {
            let d = axis.cross(self.n(ts[0]));
            let (lo, hi) = ts.iter().flat_map(|t| self.tri(*t)).map(|i| self.v(i).dot(d)).fold((f64::INFINITY, f64::NEG_INFINITY), |a, x| (a.0.min(x), a.1.max(x)));
            hi - lo
        };
        let thin = strips.iter().map(|f| width(f)).fold(f64::INFINITY, f64::min);
        let pts: HashSet<u32> = strips.iter().flatten().flat_map(|t| self.tri(*t)).collect();
        let u = axis.any_orthonormal_vector();
        let w = axis.cross(u);
        let o = self.v(self.tri(seed)[0]);
        let flat2: Vec<(f64, f64)> = pts.iter().map(|i| { let d = self.v(*i) - o; (d.dot(u), d.dot(w)) }).collect();
        let (cx, cy, r) = circle2(&flat2)?;
        let tol = thin * 0.04 + r * 1e-5;
        if flat2.iter().any(|(x, y)| ((x - cx).hypot(y - cy) - r).abs() > tol) { return None; }
        let c = o + u * cx + w * cy;
        let off = |p: V| { let d = p - c; (d - axis * d.dot(axis)).length() };
        let all = self.grow(seed, |a, m| side(m) && self.n(a).dot(self.n(m)) > SMOOTH && self.tri(m).iter().all(|i| (off(self.v(*i)) - r).abs() < tol * 2.0));
        // Щонайменше три різні смужки, інакше це просто дві площини під кутом.
        let mut dirs: Vec<V> = vec![];
        for t in &all { let n = self.n(*t); if !dirs.iter().any(|d| d.dot(n) > 0.9999) { dirs.push(n); if dirs.len() > 2 { break; } } }
        if dirs.len() < 3 { return None; }
        let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
        for i in all.iter().flat_map(|t| self.tri(*t)) { let h = (self.v(i) - c).dot(axis); lo = lo.min(h); hi = hi.max(h); }
        let hole = (self.center(seed) - c).dot(n0) < 0.0;
        let (a, b) = (c + axis * lo, c + axis * hi);
        Some(Feature {
            kind: Kind::Cylinder { a, b, r }, name: if hole { "Отвір" } else { "Циліндр" },
            info: vec![("Ø", r * 2.0, Unit::Mm), (if hole { "Глибина" } else { "Висота" }, hi - lo, Unit::Mm)],
            at: (a + b) * 0.5, tris: self.soup(&all), lines: vec![],
        })
    }
    fn center(&self, t: usize) -> V { let v = self.tri(t).map(|i| self.v(i)); (v[0] + v[1] + v[2]) / 3.0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Unit { Mm, Mm2, Deg }
#[derive(Clone, Debug)]
pub enum Kind { Point(V), Line { a: V, b: V }, Circle { c: V, n: V, r: f64 }, Plane { p: V, n: V }, Cylinder { a: V, b: V, r: f64 } }

#[derive(Clone, Debug)]
pub struct Feature {
    pub kind: Kind,
    pub name: &'static str,
    pub info: Vec<(&'static str, f64, Unit)>,
    /// Де малювати позначку.
    pub at: V,
    /// Підсвітка: трикутники та відрізки.
    pub tris: Vec<V>,
    pub lines: Vec<V>,
}
impl Feature {
    /// Точка, до якої може прилипнути центр обертання: кут або середина кола, отвору чи циліндра.
    /// Дуга до півкола не годиться: у ледь вигнутої стінки вісь лежить далеко від моделі.
    pub fn middle(&self) -> Option<V> {
        let (c, n, pts) = match self.kind {
            Kind::Point(q) => return Some(q),
            Kind::Circle { c, n, .. } => (c, n, &self.lines),
            Kind::Cylinder { a, b, .. } => ((a + b) * 0.5, (b - a).normalize_or_zero(), &self.tris),
            _ => return None,
        };
        let u = n.any_orthonormal_vector();
        let w = n.cross(u);
        let mut t: Vec<f64> = pts.iter().map(|p| { let d = *p - c; d.dot(w).atan2(d.dot(u)) }).collect();
        t.sort_by(f64::total_cmp);
        let around = t.first()? + std::f64::consts::TAU - t.last()?;
        let gap = t.windows(2).map(|p| p[1] - p[0]).fold(around, f64::max);
        (gap < 3.0).then_some(c)
    }
    pub fn point(p: V) -> Self { Feature { kind: Kind::Point(p), name: "Точка", info: vec![], at: p, tris: vec![], lines: vec![] } }
    fn named(mut self, n: &'static str) -> Self { self.name = n; self }
}

/// Результат між двома елементами: головне значення, додаткові та відрізок для показу.
#[derive(Clone, Debug)]
pub struct Measure { pub what: &'static str, pub value: f64, pub unit: Unit, pub extra: Vec<(&'static str, f64, Unit)>, pub line: Option<(V, V)> }

pub fn between(a: &Feature, b: &Feature) -> Measure {
    use Kind::*;
    let mm = |what, p: V, q: V| Measure { what, value: p.distance(q), unit: Unit::Mm, extra: vec![], line: Some((p, q)) };
    let angle = |d: f64, line| Measure { what: "Кут", value: d.abs().min(1.0).acos().to_degrees(), unit: Unit::Deg, extra: vec![], line };
    const PAR: f64 = 0.99996; // пів градуса
    let dir = |a: V, b: V| (b - a).normalize_or_zero();
    match (&a.kind, &b.kind) {
        (Plane { p, n }, Plane { p: q, n: m }) => {
            let k = n.dot(*m);
            if k.abs() > PAR { mm("Між площинами", *p, *p + *m * (*q - *p).dot(*m)) } else {
                Measure { value: k.clamp(-1.0, 1.0).acos().to_degrees().min(180.0 - k.clamp(-1.0, 1.0).acos().to_degrees()), ..angle(k, None) }
            }
        }
        (Plane { .. }, _) => { let mut r = between(b, a); r.line = r.line.map(|l| (l.1, l.0)); r }
        (Line { a: s, b: e }, Plane { p, n }) | (Cylinder { a: s, b: e, .. }, Plane { p, n }) => {
            let d = dir(*s, *e);
            let mid = (*s + *e) * 0.5;
            let foot = |x: V| x - *n * (x - *p).dot(*n);
            let cyl = if let Cylinder { r, .. } = a.kind { Some(r) } else { None };
            if d.dot(*n).abs() < 0.0087 {
                let mut m = mm(if cyl.is_some() { "Від осі до площини" } else { "Від ребра до площини" }, mid, foot(mid));
                if let Some(r) = cyl { if m.value > r { m.extra.push(("Від стінки", m.value - r, Unit::Mm)); } }
                m
            } else if cyl.is_some() && d.dot(*n).abs() > PAR {
                // Вісь перпендикулярна до площини: корисна відстань до торця.
                let x = if (*s - *p).dot(*n).abs() < (*e - *p).dot(*n).abs() { *s } else { *e };
                mm("Від торця до площини", x, foot(x))
            } else {
                let v = d.dot(*n).abs().min(1.0).asin().to_degrees();
                Measure { value: v, ..angle(0.0, None) }
            }
        }
        (Point(c), Plane { p, n }) | (Circle { c, .. }, Plane { p, n }) => mm(if matches!(a.kind, Point(_)) { "Від точки до площини" } else { "Від центра до площини" }, *c, *c - *n * (*c - *p).dot(*n)),
        (Line { a: s, b: e }, Line { a: u, b: v }) | (Line { a: s, b: e }, Cylinder { a: u, b: v, .. }) | (Cylinder { a: s, b: e, .. }, Line { a: u, b: v }) | (Cylinder { a: s, b: e, .. }, Cylinder { a: u, b: v, .. }) => {
            let (d, f) = (dir(*s, *e), dir(*u, *v));
            let rad = |k: &Kind| if let Cylinder { r, .. } = k { *r } else { 0.0 };
            let (r1, r2) = (rad(&a.kind), rad(&b.kind));
            if d.dot(f).abs() > PAR {
                let mid = (*s + *e) * 0.5;
                let q = *u + f * (mid - *u).dot(f);
                let mut m = mm(if r1 > 0.0 && r2 > 0.0 { "Між осями" } else if r1 + r2 > 0.0 { "Від осі до ребра" } else { "Між ребрами" }, mid, q);
                if r1 + r2 > 0.0 && m.value > r1 + r2 { m.extra.push(("Між стінками", m.value - r1 - r2, Unit::Mm)); }
                if r1 > 0.0 && r2 > 0.0 && m.value < (r1 - r2).abs() { m.extra.push(("Товщина стінки", (r1 - r2).abs() - m.value, Unit::Mm)); }
                m
            } else {
                let (p, q) = closest(*s, d, *u, f);
                let mut m = angle(d.dot(f), Some((p, q)));
                m.extra.push(("Найкоротша відстань", p.distance(q), Unit::Mm));
                m
            }
        }
        (Point(c), Line { a: s, b: e }) | (Circle { c, .. }, Line { a: s, b: e }) => mm("До ребра", *c, on_segment(*c, *s, *e)),
        (Point(c), Cylinder { a: s, b: e, r }) | (Circle { c, .. }, Cylinder { a: s, b: e, r }) => {
            let f = dir(*s, *e);
            let mut m = mm("До осі", *c, *s + f * (*c - *s).dot(f));
            if m.value > *r { m.extra.push(("До стінки", m.value - r, Unit::Mm)); }
            m
        }
        (Line { .. } | Cylinder { .. }, _) => between(b, a),
        (Point(c) | Circle { c, .. }, Point(d) | Circle { c: d, .. }) => {
            let both = matches!((&a.kind, &b.kind), (Circle { .. }, Circle { .. }));
            mm(if both { "Між центрами" } else if matches!((&a.kind, &b.kind), (Point(_), Point(_))) { "Між точками" } else { "До центра" }, *c, *d)
        }
    }
}

fn normal(pos: &[[f32; 3]], idx: &[u32], t: usize) -> V {
    let [a, b, c] = [0, 1, 2].map(|k| Vec3::from(pos[idx[t * 3 + k] as usize]).as_dvec3());
    (b - a).cross(c - a).normalize_or_zero()
}
fn area(v: [V; 3]) -> f64 { (v[1] - v[0]).cross(v[2] - v[0]).length() * 0.5 }
fn on_segment(p: V, a: V, b: V) -> V { let d = b - a; a + d * ((p - a).dot(d) / d.length_squared().max(1e-30)).clamp(0.0, 1.0) }
fn dist_tri(p: V, v: [V; 3]) -> f64 { (0..3).map(|k| on_segment(p, v[k], v[(k + 1) % 3]).distance(p)).fold(f64::INFINITY, f64::min) }
fn closest(p: V, d: V, q: V, f: V) -> (V, V) {
    let (w, b) = (p - q, d.dot(f));
    let k = 1.0 - b * b;
    let s = (b * f.dot(w) - d.dot(w)) / k;
    let t = (f.dot(w) - b * d.dot(w)) / k;
    (p + d * s, q + f * t)
}
/// Коло за найменшими квадратами на площині.
fn circle2(p: &[(f64, f64)]) -> Option<(f64, f64, f64)> {
    let n = p.len() as f64;
    if p.len() < 3 { return None; }
    let (mx, my) = (p.iter().map(|v| v.0).sum::<f64>() / n, p.iter().map(|v| v.1).sum::<f64>() / n);
    let (mut a, mut b, mut c, mut d, mut e) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for (x, y) in p { let (x, y) = (x - mx, y - my); let z = x * x + y * y; a += x * x; b += x * y; c += y * y; d += x * z; e += y * z; }
    let det = a * c - b * b;
    if det.abs() <= (a + c).powi(2) * 1e-9 { return None; }
    let (x, y) = ((d * c - e * b) / det / 2.0, (a * e - b * d) / det / 2.0);
    Some((x + mx, y + my, (x * x + y * y + (a + c) / n).sqrt()))
}
fn circle(p: &[V]) -> Option<(V, V, f64)> {
    if p.len() < 4 { return None; }
    let o = p[0];
    // Нормаль площини кривої: сума площ, а для дуги - найбільший з добутків.
    let far = p.iter().max_by(|a, b| a.distance(o).total_cmp(&b.distance(o)))?;
    let n = p.iter().map(|x| (*far - o).cross(*x - o)).max_by(|a, b| a.length().total_cmp(&b.length()))?.normalize_or_zero();
    if n == V::ZERO { return None; }
    let u = n.any_orthonormal_vector();
    let w = n.cross(u);
    let f: Vec<(f64, f64)> = p.iter().map(|x| ((*x - o).dot(u), (*x - o).dot(w))).collect();
    let (x, y, r) = circle2(&f)?;
    let c = o + u * x + w * y;
    p.iter().all(|q| (q.distance(c) - r).abs() < r * 0.01 && (*q - o).dot(n).abs() < r * 0.01).then_some((c, n, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Труба: зовнішній радіус 10, внутрішній 4, висота 20.
    fn tube() -> Part {
        let n = 48;
        let mut p = Part::default();
        let ring = |r: f64, z: f64| (0..n).map(move |i| { let a = std::f64::consts::TAU * i as f64 / n as f64; [(r * a.cos()) as f32, (r * a.sin()) as f32, z as f32] }).collect::<Vec<_>>();
        for (r, z) in [(10.0, 0.0), (10.0, 20.0), (4.0, 20.0), (4.0, 0.0)] { p.pos.extend(ring(r, z)); }
        for k in 0..4u32 { for i in 0..n as u32 {
            let (a, b) = (k * n as u32, (k + 1) % 4 * n as u32);
            let j = (i + 1) % n as u32;
            p.idx.extend([a + i, a + j, b + j, a + i, b + j, b + i]);
        } }
        p
    }
    fn at(t: &Topo, q: V, tol: f64) -> Feature {
        let k = (0..t.idx.len() / 3).min_by(|a, b| { let d = |x: usize| { let v = t.tri(x).map(|i| t.v(i)); let n = t.n(x); dist_tri(q, v).min(if n.dot(q - v[0]).abs() < 0.05 && (0..3).all(|k| (v[(k + 1) % 3] - v[k]).cross(q - v[k]).dot(n) >= 0.0) { 0.0 } else { 9e9 }) }; d(*a).total_cmp(&d(*b)) }).unwrap();
        t.feature(k, q, tol, false)
    }
    /// Центр обертання липне до осі труби, але не до осі ледь вигнутої стінки.
    #[test]
    fn middle_stays_on_model() {
        let t = Topo::new(&tube());
        let f = at(&t, V::new(10.0, 0.0, 10.0), 0.1);
        assert!(matches!(f.kind, Kind::Cylinder { .. }));
        assert!(f.middle().unwrap().distance(V::new(0.0, 0.0, 10.0)) < 0.05);
        let mut p = Part::default();
        for z in [0.0f32, 17.0] { p.pos.extend((0..=20).map(|i| { let a = (i as f64 - 10.0) * 0.02; [(300.0 * a.cos()) as f32, (300.0 * a.sin()) as f32, z] })); }
        for i in 0..20u32 { p.idx.extend([i, i + 1, i + 22, i, i + 22, i + 21]); }
        let f = Topo::new(&p).feature(20, V::new(300.0, 0.0, 8.0), 0.1, false);
        assert!(matches!(f.kind, Kind::Cylinder { r, .. } if r > 250.0), "{:?}", f.kind);
        assert!(f.middle().is_none());
    }
    /// Пласка стінка біля заокруглення лишається площиною, а саме заокруглення - циліндром.
    #[test]
    fn rounded_bar() {
        let (mut ring, n) = (vec![], 12);
        for (cx, cy, a0) in [(25.0, 8.0, 0.0), (-25.0, 8.0, 90.0), (-25.0, -8.0, 180.0), (25.0, -8.0, 270.0f64)] {
            for i in 0..=n { let a = (a0 + 90.0 * i as f64 / n as f64).to_radians(); ring.push([cx + 3.0 * a.cos(), cy + 3.0 * a.sin()]); }
        }
        let m = ring.len() as u32;
        let mut p = Part::default();
        for z in [0.0f32, 10.0] { p.pos.extend(ring.iter().map(|q| [q[0] as f32, q[1] as f32, z])); }
        for i in 0..m { let j = (i + 1) % m; p.idx.extend([i, j, m + j, i, m + j, m + i]); }
        for i in 1..m - 1 { p.idx.extend([0, i + 1, i, m, m + i, m + i + 1]); }
        let t = Topo::new(&p);
        let wall = at(&t, V::new(3.0, 11.0, 5.0), 0.1);
        let side = at(&t, V::new(28.0, 1.0, 5.0), 0.1);
        let round = at(&t, V::new(25.0 + 3.0 * 0.6428, 8.0 + 3.0 * 0.766, 5.0), 0.1);
        println!("{} {} {} {:?}", wall.name, side.name, round.name, round.info);
        assert_eq!((wall.name, side.name, round.name), ("Площина", "Площина", "Циліндр"));
        assert!((round.info[0].1 - 6.0).abs() < 1e-3);
    }
    #[test]
    fn tube_features() {
        let t = Topo::new(&tube());
        let top = at(&t, V::new(7.0, 0.3, 20.0), 0.2);
        let bottom = at(&t, V::new(7.0, 0.3, 0.0), 0.2);
        let out = at(&t, V::new(9.98, 0.4, 10.0), 0.2);
        let hole = at(&t, V::new(3.99, 0.2, 10.0), 0.1);
        let rim = at(&t, V::new(9.97, 0.5, 20.0), 0.2);
        for f in [&top, &bottom, &out, &hole, &rim] { println!("{} {:?}", f.name, f.info); }
        assert_eq!((top.name, out.name, hole.name, rim.name), ("Площина", "Циліндр", "Отвір", "Коло"));
        assert!((between(&top, &bottom).value - 20.0).abs() < 1e-4);
        assert!((out.info[0].1 - 20.0).abs() < 1e-3 && (hole.info[0].1 - 8.0).abs() < 1e-3);
        let w = between(&out, &hole);
        assert!((w.extra[0].1 - 6.0).abs() < 1e-3, "{w:?}");
        assert!((between(&rim, &bottom).value - 20.0).abs() < 1e-4);
    }
}
