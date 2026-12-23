//! Те, що рахується у фоні після показу моделі: зшивання вершин, ребра, об'єм, перевірка на отвори. І вибір точки мишею.
use crate::load::Part;
use glam::Vec3;
use rayon::prelude::*;

pub type Bounds = (Vec3, Vec3);

pub fn bounds(p: &Part) -> Bounds {
    let one = |v: &[f32; 3]| { let v = Vec3::from(*v); (v, v) };
    let join = |a: Bounds, b: Bounds| (a.0.min(b.0), a.1.max(b.1));
    let zero = || (Vec3::INFINITY, Vec3::NEG_INFINITY);
    p.pos.par_iter().with_min_len(65536).map(one).reduce(zero, join)
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub area: f64,
    pub volume: f64,
    pub open_edges: usize,
}

pub struct Analysis {
    /// Зшита версія (координати, номери, кольори): у 5-6 разів менше вершин, тож відеокарті легше. Порожня для текстур.
    pub welded: Option<(Vec<[f32; 3]>, Vec<u32>, Vec<[u8; 4]>)>,
    pub lines: Vec<[f32; 3]>,
    /// None - модель завелика, ребра не шукали.
    pub stats: Stats,
    pub edges_known: bool,
    /// Спрощені сітки, детальна й груба: для руху на слабкій відеокарті.
    pub lod: [Lod; 2],
    /// Шматки важкої сітки: ті, що поза кадром, можна не малювати.
    pub chunks: Vec<Chunk>,
    /// Замкнене тіло з гранями назовні: задній бік можна не малювати.
    pub outward: bool,
}

/// Спрощена сітка. Без власних вершин вона користується вершинами повної.
#[derive(Default)]
pub struct Lod { pub idx: Vec<u32>, pub pos: Vec<[f32; 3]>, pub vcol: Vec<[u8; 4]>, /// Розмір клітинки: на стільки вершина могла зрушити.
    pub cell: f32 }

/// Сусідні трикутники, що лежать у списку підряд.
#[derive(Clone, Copy)]
pub struct Chunk { pub from: u32, pub n: u32, pub bounds: Bounds }

/// Однакові координати -> один індекс. Власна таблиця, бо HashMap тут утричі повільніший.
pub(crate) fn weld(p: &Part) -> (Vec<[f32; 3]>, Vec<u32>) { let (pos, idx, _) = weld_by::<false>(p); (pos, idx) }
/// З `COLOR` зливаються лише вершини одного кольору.
fn weld_by<const COLOR: bool>(p: &Part) -> (Vec<[f32; 3]>, Vec<u32>, Vec<[u8; 4]>) {
    let n = p.pos.len();
    let cap = (n * 2).next_power_of_two().max(16);
    let mask = cap - 1;
    let mut table = vec![u32::MAX; cap];
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(n / 4);
    let mut ink: Vec<[u8; 4]> = vec![];
    let remap: Vec<u32> = p.pos.iter().enumerate().map(|(n, v)| {
        let v = v.map(|c| c + 0.0); // -0.0 -> 0.0
        let b = v.map(|c| c.to_bits() as u64);
        let mut h = (b[0] ^ (b[1] << 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 32) ^ b[2]).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let c = if COLOR { p.vcol[n] } else { [0; 4] };
        if COLOR { h = (h ^ (h >> 32) ^ u32::from_le_bytes(c) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
        let mut i = (h ^ (h >> 32)) as usize & mask;
        loop {
            let t = table[i];
            if t == u32::MAX {
                table[i] = out.len() as u32;
                out.push(v);
                if COLOR { ink.push(c); }
                return out.len() as u32 - 1;
            }
            if out[t as usize] == v && (!COLOR || ink[t as usize] == c) { return t; }
            i = (i + 1) & mask;
        }
    }).collect();
    drop(table);
    let idx = if p.idx.is_empty() { remap } else { p.idx.par_iter().map(|i| remap[*i as usize]).collect() };
    (out, idx, ink)
}

/// Уся сцена: найбільший розмір і чи важка вона загалом.
#[derive(Clone, Copy)]
pub struct Scene { span: f32, heavy: bool }
impl Scene {
    pub fn of<P: std::borrow::Borrow<Part>>(parts: &[P]) -> Scene {
        let (lo, hi) = parts.iter().map(|p| bounds(p.borrow())).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)));
        Scene { span: (hi - lo).max_element(), heavy: parts.iter().map(|p| p.borrow().tris()).sum::<usize>() >= HEAVY }
    }
    /// На скільки клітинок ділити саме це тіло, щоб клітинка була однакова для всієї сцени.
    fn cells(&self, pos: &[[f32; 3]], all: f32) -> f32 {
        let (lo, hi) = extent(pos);
        (all * (hi - lo).max_element() / self.span.max(1e-9)).clamp(6.0, all)
    }
    fn cell(&self, pos: &[[f32; 3]], all: f32) -> f32 { let (lo, hi) = extent(pos); (hi - lo).max_element() / self.cells(pos, all) }
    fn worth(&self, tris: usize) -> bool { tris >= HEAVY || self.heavy && tris >= LIGHT }
}
pub fn analyze(p: &Part) -> Analysis { analyze_in(p, Scene::of(&[p])) }
pub fn analyze_in(p: &Part, scene: Scene) -> Analysis {
    // Розфарбоване тіло рахується за початковою сіткою, а малюється своєю.
    let mut a = measure(p.solid(), p.vcol.is_empty() && p.tex.is_none(), scene);
    let worth = scene.worth(p.tris());
    if p.vcol.is_empty() || p.tex.is_some() || !(worth || p.idx.is_empty()) { return a; }
    let (pos, mut idx, vcol) = weld_by::<true>(p);
    if p.tris() >= HEAVY { (idx, a.chunks) = chunk(&pos, &idx); }
    if worth {
        // Окремі вершини кожного трикутника означають, що колір у нього один.
        let flat = p.idx.is_empty();
        let (x, y) = rayon::join(|| simplify_colored(&pos, &idx, &vcol, flat, scene.cells(&pos, 420.0)), || simplify_colored(&pos, &idx, &vcol, flat, scene.cells(&pos, 240.0)));
        a.lod = [Lod { cell: scene.cell(&pos, 420.0), ..x }, Lod { cell: scene.cell(&pos, 240.0), ..y }];
    }
    a.welded = Some((pos, idx, vcol));
    a
}
fn measure(p: &Part, welded_ok: bool, scene: Scene) -> Analysis {
    let origin = p.pos.first().map_or(Vec3::ZERO, |v| Vec3::from(*v)).as_dvec3();
    let (area, volume) = (0..p.tris()).into_par_iter().with_min_len(16384).map(|t| {
        let [a, b, c] = p.tri(t).map(|v| v.as_dvec3() - origin);
        let n = (b - a).cross(c - a);
        (n.length() * 0.5, a.dot(n) / 6.0)
    }).reduce(|| (0.0, 0.0), |a, b| (a.0 + b.0, a.1 + b.1));
    let mut stats = Stats { area, volume: volume.abs(), open_edges: 0 };

    let (pos, mut idx) = weld(p);
    let tris = idx.len() / 3;
    let edges_known = tris <= 12_000_000;
    let mut lines = vec![];
    if edges_known {
        let nrm: Vec<Vec3> = idx.par_chunks_exact(3).map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(pos[i as usize]).as_dvec3());
            (b - a).cross(c - a).normalize_or_zero().as_vec3()
        }).collect();
        // Ребра розкладаємо за меншою з двох вершин: у кожної їх лише кілька,
        // тож загальне сортування мільйонів записів не потрібне.
        let edges = |v: &[u32]| { let bad = v[0] == v[1] || v[1] == v[2] || v[0] == v[2]; [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])].into_iter().filter(move |_| !bad).map(|(a, b)| (a.min(b), a.max(b))) };
        let mut start = vec![0u32; pos.len() + 1];
        for t in idx.chunks_exact(3) { for (a, _) in edges(t) { start[a as usize + 1] += 1; } }
        for i in 1..start.len() { start[i] += start[i - 1]; }
        let mut e = vec![(0u32, 0u32); start[pos.len()] as usize];
        for (t, v) in idx.chunks_exact(3).enumerate() { for (a, b) in edges(v) {
            let s = &mut start[a as usize];
            e[*s as usize] = (b, t as u32);
            *s += 1;
        } }
        // Після заповнення кожен початок зсунувся до кінця свого списку.
        let folds = Folds::new(&pos, &idx);
        let scan = |from: usize, to: usize, e: &mut [(u32, u32)], base: usize| {
            let (mut lines, mut open_edges, mut doubt) = (vec![], 0, vec![]);
            for a in from..to {
                let s = if a == 0 { 0 } else { start[a - 1] as usize } - base;
                let l = &mut e[s..start[a] as usize - base];
                l.sort_unstable();
                let mut i = 0;
                while i < l.len() {
                    let mut j = i + 1;
                    while j < l.len() && l[j].0 == l[i].0 { j += 1; }
                    open_edges += (j - i) % 2;
                    let sharp = || {
                        let (a, b) = (nrm[l[i].1 as usize], nrm[l[i + 1].1 as usize]);
                        // Кут між гранями понад 30 градусів; вироджені грані не рахуємо.
                        a.dot(b) < 0.866 && a != Vec3::ZERO && b != Vec3::ZERO
                    };
                    if j - i != 2 { lines.push(pos[a]); lines.push(pos[l[i].0 as usize]); } else if sharp() {
                        let (e, t) = ((a as u32, l[i].0), [l[i].1, l[i + 1].1]);
                        if folds.plain(e, t) { lines.push(pos[a]); lines.push(pos[e.1 as usize]); } else { doubt.push((e, t)); }
                    }
                    i = j;
                }
            }
            (lines, open_edges, doubt)
        };
        // Кожному потоку - свій діапазон вершин і свій шматок списку.
        let step = pos.len().div_ceil(rayon::current_num_threads() * 4).max(4096);
        let (mut jobs, mut rest, mut base) = (vec![], &mut e[..], 0);
        for from in (0..pos.len()).step_by(step) {
            let to = (from + step).min(pos.len());
            let end = start[to - 1] as usize;
            let (a, b) = rest.split_at_mut(end - base);
            jobs.push((from, to, a, base));
            (rest, base) = (b, end);
        }
        let mut doubt = vec![];
        for (l, o, d) in jobs.into_par_iter().map(|(a, b, e, base)| scan(a, b, e, base)).collect::<Vec<_>>() { lines.extend(l); stats.open_edges += o; doubt.extend(d); }
        if !doubt.is_empty() {
            // Сусідів рахуємо, лише коли є що перевіряти. Списки `e` вже впорядковані.
            let mut adj = vec![u32::MAX; idx.len()];
            let mut link = |a: u32, b: u32, t: u32, m: u32| {
                let v = &idx[t as usize * 3..t as usize * 3 + 3];
                if let Some(k) = (0..3).find(|k| { let (x, y) = (v[*k], v[(*k + 1) % 3]); (x.min(y), x.max(y)) == (a, b) }) { adj[t as usize * 3 + k] = m; }
            };
            let mut s = 0;
            for a in 0..pos.len() {
                let l = &e[s..start[a] as usize];
                s = start[a] as usize;
                for g in l.chunk_by(|x, y| x.0 == y.0) { if let [x, y] = g { link(a as u32, x.0, x.1, y.1); link(a as u32, x.0, y.1, x.1); } }
            }
            let real: Vec<(u32, u32)> = doubt.into_par_iter().filter(|(e, t)| folds.real(*e, *t, &adj)).map(|d| d.0).collect();
            lines.extend(real.iter().flat_map(|(a, b)| [pos[*a as usize], pos[*b as usize]]));
        }
    }
    let (mut lod, mut chunks) = (<[Lod; 2]>::default(), vec![]);
    if welded_ok && tris >= HEAVY { (idx, chunks) = chunk(&pos, &idx); }
    if welded_ok && scene.worth(tris) {
        let (a, b) = rayon::join(|| simplify(&pos, &idx, scene.cells(&pos, 420.0)), || simplify(&pos, &idx, scene.cells(&pos, 240.0)));
        lod = [(a, 420.0), (b, 240.0)].map(|(idx, n)| Lod { idx, cell: scene.cell(&pos, n), ..Default::default() });
    }
    let outward = edges_known && stats.open_edges == 0 && volume > 0.0;
    Analysis { lod, chunks, outward, welded: welded_ok.then_some((pos, idx, vec![])), lines, stats, edges_known }
}

/// Чи справді злам між двома трикутниками, чи лише шум сітки. Після вирізання в слайсері стінка буває з трикутників
/// завширшки в мікрони, і їхні нормалі випадкові: тоді порівнюємо середні нормалі трохи ширших смуг по обидва боки.
pub(crate) struct Folds<'a> { pub pos: &'a [[f32; 3]], pub idx: &'a [u32], size: f64 }
impl<'a> Folds<'a> {
    pub fn new(pos: &'a [[f32; 3]], idx: &'a [u32]) -> Self { let (lo, hi) = extent(pos); Folds { pos, idx, size: (hi - lo).max_element() as f64 } }
    fn p(&self, i: u32) -> glam::DVec3 { Vec3::from(self.pos[i as usize]).as_dvec3() }
    fn tri(&self, t: u32) -> [u32; 3] { let t = t as usize * 3; [self.idx[t], self.idx[t + 1], self.idx[t + 2]] }
    /// Подвоєна площа, помножена на нормаль.
    fn n(&self, t: u32) -> glam::DVec3 { let [a, b, c] = self.tri(t).map(|i| self.p(i)); (b - a).cross(c - a) }
    /// Злам помітний і без перевірки сусідів: обидва трикутники відходять від ребра досить далеко.
    pub fn plain(&self, e: (u32, u32), t: [u32; 2]) -> bool {
        let len = self.p(e.0).distance(self.p(e.1)).max(1e-30);
        let [m, n] = t.map(|t| self.n(t));
        let cos = m.normalize_or_zero().dot(n.normalize_or_zero());
        let thin = m.length().min(n.length()) / len;
        // Крутому зламу віримо, якщо хоч один трикутник широкий: у шумній стінці вузькі обидва.
        if cos < 0.5 && m.length().max(n.length()) / len > self.size * 5e-3 && thin > self.size * 1e-6 { return true; }
        thin * (1.0 - cos * cos).max(0.0).sqrt() > self.size * 5e-4 || cos < -0.5 && thin > self.size * 5e-4
    }
    /// `adj` - сусід за кожною стороною трикутника або `u32::MAX`.
    pub fn real(&self, e: (u32, u32), t: [u32; 2], adj: &[u32]) -> bool {
        let (o, d) = (self.p(e.0), (self.p(e.1) - self.p(e.0)).normalize_or_zero());
        let far = |t: u32| self.tri(t).iter().map(|i| { let v = self.p(*i) - o; (v - d * v.dot(d)).length() }).fold(0.0, f64::max);
        let side = |from: u32, not: u32| {
            let (mut seen, mut i, mut sum) = (vec![from], 0, glam::DVec3::ZERO);
            while i < seen.len() {
                let t = seen[i];
                i += 1;
                sum += self.n(t);
                if far(t) > self.size * 2e-3 || seen.len() > 48 { continue; }
                let v = self.tri(t);
                for k in 0..3 {
                    let m = adj[t as usize * 3 + k];
                    // Йдемо лише впоперек ребра: інакше смуга перелізла б на торець або на інший бік.
                    if m == u32::MAX || m == not || seen.contains(&m) || (self.p(v[(k + 1) % 3]) - self.p(v[k])).normalize_or_zero().dot(d).abs() < 0.9 { continue; }
                    // Через справжній злам не переходимо.
                    let e = (v[k], v[(k + 1) % 3]);
                    if self.n(t).normalize_or_zero().dot(self.n(m).normalize_or_zero()) < 0.866 && self.plain(e, [t, m]) { continue; }
                    seen.push(m);
                }
            }
            sum.normalize_or_zero()
        };
        side(t[0], t[1]).dot(side(t[1], t[0])) < 0.866
    }
}

/// Від скількох трикутників модель варто ділити й спрощувати.
const HEAVY: usize = 150_000;
/// У важкій сцені спрощуємо й дрібні тіла, але не зовсім прості.
const LIGHT: usize = 300;

/// Переставляє трикутники так, щоб сусіди в просторі були сусідами і в списку.
fn chunk(pos: &[[f32; 3]], idx: &[u32]) -> (Vec<u32>, Vec<Chunk>) {
    const N: usize = 16;
    let (lo, hi) = extent(pos);
    let k = N as f32 * 0.9999 / (hi - lo).max_element().max(1e-9);
    let key: Vec<u16> = idx.par_chunks_exact(3).map(|t| {
        let c = ((Vec3::from(pos[t[0] as usize]) - lo) * k).as_uvec3().min(glam::UVec3::splat(N as u32 - 1)).as_usizevec3();
        (c.x + N * (c.y + N * c.z)) as u16
    }).collect();
    let mut at = vec![0usize; N * N * N + 1];
    for k in &key { at[*k as usize + 1] += 1; }
    for i in 1..at.len() { at[i] += at[i - 1]; }
    let start = at.clone();
    let mut out = vec![0u32; idx.len()];
    for (t, k) in idx.chunks_exact(3).zip(&key) {
        let s = &mut at[*k as usize];
        out[*s * 3..*s * 3 + 3].copy_from_slice(t);
        *s += 1;
    }
    let chunks = start.par_windows(2).filter(|w| w[0] < w[1]).map(|w| {
        let bounds = out[w[0] * 3..w[1] * 3].iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |b, i| {
            let v = Vec3::from(pos[*i as usize]);
            (b.0.min(v), b.1.max(v))
        });
        Chunk { from: w[0] as u32 * 3, n: (w[1] - w[0]) as u32 * 3, bounds }
    }).collect();
    (out, chunks)
}
fn extent(pos: &[[f32; 3]]) -> Bounds {
    pos.par_iter().with_min_len(65536).map(|v| { let v = Vec3::from(*v); (v, v) })
        .reduce(|| (Vec3::INFINITY, Vec3::NEG_INFINITY), |a, b| (a.0.min(b.0), a.1.max(b.1)))
}

/// Сума квадратів відстаней до площин трикутників навколо клітинки, зважена площею.
#[derive(Clone, Copy, Default)]
struct Quad { m: [f64; 6], b: [f64; 3], c: f64, w: f64 }
impl Quad {
    fn add(&mut self, n: glam::DVec3, d: f64, w: f64) {
        for (s, v) in self.m.iter_mut().zip([n.x * n.x, n.y * n.y, n.z * n.z, n.x * n.y, n.x * n.z, n.y * n.z]) { *s += v * w; }
        for (s, v) in self.b.iter_mut().zip([n.x, n.y, n.z]) { *s += v * d * w; }
        self.c += d * d * w;
        self.w += w;
    }
    /// Середній квадрат відстані точки до цих площин.
    fn at(&self, p: glam::DVec3) -> f64 {
        let [xx, yy, zz, xy, xz, yz] = self.m;
        let q = p.x * p.x * xx + p.y * p.y * yy + p.z * p.z * zz + 2.0 * (p.x * p.y * xy + p.x * p.z * xz + p.y * p.z * yz) - 2.0 * (p.x * self.b[0] + p.y * self.b[1] + p.z * self.b[2]) + self.c;
        q.max(0.0) / self.w.max(1e-300)
    }
}
/// Вершини однієї клітинки простору зливаються в ту, що найменше псує форму: на зламі лишається вершина зламу,
/// тож рівні грані лишаються рівними. Якщо різниці немає, беремо найближчу до середини.
fn cluster(pos: &[[f32; 3]], idx: &[u32], cells: f32) -> Vec<u32> {
    let (lo, hi) = extent(pos);
    let k = cells / (hi - lo).max_element().max(1e-9);
    let mut ids: std::collections::HashMap<u32, u32> = std::collections::HashMap::with_capacity(pos.len().min(200_000));
    let mut sum: Vec<(Vec3, f32)> = vec![];
    // Сусідні вершини часто в одній клітинці: останню пам'ятаємо, щоб не шукати.
    let mut last = (u32::MAX, 0);
    let mut map: Vec<u32> = pos.iter().map(|v| {
        let v = Vec3::from(*v) - lo;
        let c = (v * k).as_uvec3();
        let c = c.x | c.y << 10 | c.z << 20;
        if c != last.0 { last = (c, *ids.entry(c).or_insert_with(|| { sum.push((Vec3::ZERO, 0.0)); sum.len() as u32 - 1 })); }
        let s = &mut sum[last.1 as usize];
        s.0 += v;
        s.1 += 1.0;
        last.1
    }).collect();
    drop(ids);
    let mut quads = vec![Quad::default(); sum.len()];
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| (Vec3::from(pos[i as usize]) - lo).as_dvec3());
        let n = (b - a).cross(c - a);
        let w = n.length();
        if w < 1e-18 { continue; }
        let n = n / w;
        let d = n.dot(a);
        for i in t { quads[map[*i as usize] as usize].add(n, d, w); }
    }
    let mut best = vec![(f64::INFINITY, 0u32); sum.len()];
    for (i, (v, c)) in pos.iter().zip(&map).enumerate() {
        let (s, n) = sum[*c as usize];
        let v = Vec3::from(*v) - lo;
        let d = quads[*c as usize].at(v.as_dvec3()) + v.distance_squared(s / n) as f64 * 0.003;
        let b = &mut best[*c as usize];
        if d < b.0 { *b = (d, i as u32); }
    }
    map.par_iter_mut().for_each(|c| *c = best[*c as usize].1);
    map
}
/// Трикутник після злиття вершин, найменший номер першим: однакові трикутники стануть поруч.
fn merged(map: &[u32], t: &[u32]) -> Option<[u32; 3]> {
    let [a, b, c] = [t[0], t[1], t[2]].map(|i| map[i as usize]);
    (a != b && b != c && a != c).then(|| if a < b && a < c { [a, b, c] } else if b < c { [b, c, a] } else { [c, a, b] })
}
/// Швидке спрощення. Порожній результат означає, що спрощувати майже нічого.
fn simplify(pos: &[[f32; 3]], idx: &[u32], cells: f32) -> Vec<u32> {
    let map = cluster(pos, idx, cells);
    let mut t: Vec<[u32; 3]> = idx.par_chunks_exact(3).filter_map(|t| merged(&map, t)).collect();
    t.par_sort_unstable();
    t.dedup();
    if t.len() * 10 > idx.len() / 3 * 7 { return vec![]; }
    t.into_flattened()
}
/// Те саме для розфарбованих: місце вершини спільне, тож між кольорами немає щілин, а колір у кожного трикутника свій.
fn simplify_colored(pos: &[[f32; 3]], idx: &[u32], vcol: &[[u8; 4]], flat: bool, cells: f32) -> Lod {
    let map = cluster(pos, idx, cells);
    let mut t: Vec<([u32; 3], [u8; 4])> = idx.par_chunks_exact(3).filter_map(|t| Some((merged(&map, t)?, if flat { vcol[t[0] as usize] } else { [0; 4] }))).collect();
    t.par_sort_unstable();
    t.dedup_by_key(|t| t.0);
    if t.len() * 10 > idx.len() / 3 * 7 { return Lod::default(); }
    let mut out = Lod::default();
    let mut ids: std::collections::HashMap<(u32, [u8; 4]), u32> = std::collections::HashMap::with_capacity(t.len() / 2);
    for (t, c) in t { for i in t {
        out.idx.push(*ids.entry((i, c)).or_insert_with(|| {
            out.pos.push(pos[i as usize]);
            out.vcol.push(if flat { c } else { vcol[i as usize] });
            out.pos.len() as u32 - 1
        }));
    } }
    out
}

/// Окремі потоки для фонової роботи: зі зниженим пріоритетом, щоб вікно не завмирало на слабкому процесорі.
pub fn background<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    static POOL: std::sync::OnceLock<Option<rayon::ThreadPool>> = std::sync::OnceLock::new();
    let pool = POOL.get_or_init(|| {
        let n = std::thread::available_parallelism().map_or(2, |n| n.get());
        rayon::ThreadPoolBuilder::new().num_threads((n - 1).max(1)).start_handler(|_| lower_priority()).build().ok()
    });
    match pool { Some(p) => p.install(f), None => f() }
}
#[cfg(windows)]
fn lower_priority() {
    #[link(name = "kernel32")]
    extern "system" { fn GetCurrentThread() -> *mut std::ffi::c_void; fn SetThreadPriority(t: *mut std::ffi::c_void, p: i32) -> i32; }
    // SAFETY: звичайний виклик для власного потоку; -1 - нижче звичайного.
    unsafe { SetThreadPriority(GetCurrentThread(), -1); }
}
#[cfg(not(windows))]
fn lower_priority() {}

/// Чи зачіпає промінь коробку. Відсіює тіла, у які точно не влучити.
pub fn hits_box(lo: Vec3, hi: Vec3, o: Vec3, d: Vec3) -> bool {
    let pad = Vec3::splat((hi - lo).max_element() * 1e-4 + 1e-6);
    let (mut a, mut b) = (0.0f32, f32::INFINITY);
    let (lo, hi) = (lo - pad, hi + pad);
    for i in 0..3 {
        if d[i].abs() < 1e-12 { if o[i] < lo[i] || o[i] > hi[i] { return false; } continue; }
        let (s, t) = ((lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]);
        (a, b) = (a.max(s.min(t)), b.min(s.max(t)));
    }
    a <= b
}
/// Найближче влучання променя: відстань і трикутник.
pub fn pick(p: &Part, o: Vec3, d: Vec3, keep: impl Fn(Vec3) -> bool + Sync) -> Option<(f32, usize)> {
    (0..p.tris()).into_par_iter().with_min_len(16384).filter_map(|t| {
        let [a, b, c] = p.tri(t);
        let (e1, e2) = (b - a, c - a);
        let h = d.cross(e2);
        let det = e1.dot(h);
        if det == 0.0 { return None; }
        let f = 1.0 / det;
        let s = o - a;
        let u = f * s.dot(h);
        // Крихітний запас, щоб промінь не прослизнув рівно між двома трикутниками.
        const E: f32 = 1e-5;
        if !(-E..=1.0 + E).contains(&u) { return None; }
        let q = s.cross(e1);
        let v = f * d.dot(q);
        if v < -E || u + v > 1.0 + E { return None; }
        let k = f * e2.dot(q);
        (k > 0.0 && keep(o + d * k)).then_some((k, t))
    }).min_by(|a, b| a.0.total_cmp(&b.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Хвиляста поверхня, досить густа, щоб її ділили й спрощували.
    fn wave(n: u32) -> Part {
        let pos = (0..n * n).map(|i| { let (x, y) = ((i % n) as f32, (i / n) as f32); [x, y, (x * 0.02).sin() * 20.0] }).collect();
        let idx = (0..(n - 1) * (n - 1)).flat_map(|i| { let a = i / (n - 1) * n + i % (n - 1); [a, a + 1, a + n, a + 1, a + n + 1, a + n] }).collect();
        Part { pos, idx, ..Default::default() }
    }
    #[test]
    fn chunks_cover_everything() {
        let p = wave(1000);
        let a = analyze(&p);
        let (pos, idx, _) = a.welded.unwrap();
        assert_eq!(idx.len(), p.idx.len());
        let mut next = 0;
        for c in &a.chunks {
            assert_eq!(c.from, next);
            next += c.n;
            for i in &idx[c.from as usize..next as usize] {
                let v = Vec3::from(pos[*i as usize]);
                assert!(v.cmpge(c.bounds.0).all() && v.cmple(c.bounds.1).all());
            }
        }
        assert_eq!(next as usize, idx.len());
        // Спрощені сітки: легші за повну, груба легша за детальну.
        assert!(!a.lod[0].idx.is_empty() && a.lod[0].idx.len() < idx.len() && a.lod[1].idx.len() < a.lod[0].idx.len());
    }
    /// Дно з довгих трикутників і густа кругла стінка: у спрощеній сітці дно має лишитися рівним.
    #[test]
    fn flat_faces_stay_flat() {
        let (n, h) = (3000u32, 240u32);
        let mut pos: Vec<[f32; 3]> = (0..h).flat_map(|j| (0..n).map(move |i| {
            let (a, b) = (std::f32::consts::TAU * i as f32 / n as f32, 0.3 + (std::f32::consts::PI - 0.6) * j as f32 / (h - 1) as f32);
            let r = 50.0 + 8.0 * b.sin();
            [r * a.cos(), r * a.sin(), 8.0 - 8.0 * b.cos() / 0.3f32.cos()]
        })).collect();
        pos.extend([[0.0; 3], [0.0, 0.0, 16.0]]);
        let mut idx: Vec<u32> = (0..h - 1).flat_map(|j| (0..n).flat_map(move |i| { let (a, b) = (j * n + i, j * n + (i + 1) % n); [a, b, b + n, a, b + n, a + n] })).collect();
        idx.extend((0..n).flat_map(|i| [(i + 1) % n, i, n * h, (h - 1) * n + i, (h - 1) * n + (i + 1) % n, n * h + 1]));
        let a = analyze(&Part { pos, idx, ..Default::default() });
        let p = &a.welded.as_ref().unwrap().0;
        for l in &a.lod {
            let mut flat = 0.0;
            for t in l.idx.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(p[i as usize]));
                let n = (b - a).cross(c - a);
                if a.z.max(b.z).max(c.z) < 0.5 && n.z.abs() > n.length() * 0.9999 { flat += n.length() * 0.5; }
            }
            let full = std::f32::consts::PI * (50.0 + 8.0 * 0.3f32.sin()).powi(2);
            assert!(!l.idx.is_empty() && flat > full * 0.985, "{flat} {full}");
        }
    }
    #[test]
    fn light_models_stay_whole() {
        let a = analyze(&wave(100));
        assert!(a.chunks.is_empty() && a.lod.iter().all(|l| l.idx.is_empty()));
    }
    #[test]
    fn colors_survive_simplification() {
        let p = wave(700);
        let tint = |t: usize| if p.tri(t)[0].x < 350.0 { [200, 0, 0] } else { [0, 0, 200] };
        let col: Vec<[u8; 3]> = (0..p.tris()).map(tint).collect();
        let reds = col.iter().filter(|c| c[0] > 0).count() as f32 / col.len() as f32;
        let c = crate::load::colorize(p.clone(), col);
        let a = analyze(&c);
        let (pos, idx, vcol) = a.welded.unwrap();
        assert!(idx.len() == p.idx.len() && pos.len() == vcol.len() && pos.len() < p.pos.len() + 2000);
        for l in &a.lod {
            assert!(!l.idx.is_empty() && l.pos.len() == l.vcol.len() && l.idx.iter().all(|i| (*i as usize) < l.pos.len()));
            assert!(l.idx.chunks_exact(3).all(|t| l.vcol[t[0] as usize] == l.vcol[t[1] as usize] && l.vcol[t[0] as usize] == l.vcol[t[2] as usize]));
            let r = l.idx.chunks_exact(3).filter(|t| l.vcol[t[0] as usize][0] > 0).count() as f32 / (l.idx.len() / 3) as f32;
            assert!((r - reds).abs() < 0.02, "{r} {reds}");
        }
    }
    #[test]
    fn many_small_bodies_are_simplified() {
        let one = wave(40);
        let scene = Scene { span: 400.0, heavy: true };
        let a = analyze_in(&one, scene);
        assert!(a.chunks.is_empty() && !a.lod[1].idx.is_empty() && a.lod[1].idx.len() * 2 < one.idx.len());
        assert!(analyze_in(&wave(10), scene).lod[1].idx.is_empty());
    }
    /// Циліндр із дуже вузьких смуг, радіус яких тремтить на мікрони, як після вирізання в слайсері.
    pub(crate) fn noisy_tube(n: u32, noise: f32, sliver: bool) -> Part {
        let at = |i: u32| { let a = std::f32::consts::TAU * (i as f32 + if sliver && i % 7 == 3 { 0.93 } else { 0.0 }) / n as f32; let r = 2.0 + noise * ((i * 7919 % 13) as f32 / 6.0 - 1.0); (r * a.cos(), r * a.sin()) };
        let mut pos: Vec<[f32; 3]> = (0..n).flat_map(|i| { let (x, y) = at(i); [[x, y, 0.0], [x, y, 2.0]] }).collect();
        pos.extend([[0.0; 3], [0.0, 0.0, 2.0]]);
        let idx = (0..n).flat_map(|i| { let (a, b) = (i * 2, (i + 1) % n * 2); [a, b, b + 1, a, b + 1, a + 1, b, a, n * 2, a + 1, b + 1, n * 2 + 1] }).collect();
        Part { pos, idx, ..Default::default() }
    }
    #[test]
    fn noise_is_not_an_edge() {
        // Лишаються тільки два кола: верхнє й нижнє.
        for n in [24, 1300] { let a = analyze(&noisy_tube(n, 0.0, false)); assert_eq!((a.lines.len(), a.stats.open_edges), (n as usize * 4, 0)); }
        let a = analyze(&noisy_tube(1300, 0.0008, true));
        assert_eq!((a.lines.len(), a.stats.open_edges), (1300 * 4, 0));
        assert!(a.lines.chunks(2).all(|l| l[0][2] == l[1][2]));
    }
    #[test]
    fn thin_steps_keep_edges() {
        // Сходинки по 0,2 мм на деталі 200 мм - справжні ребра.
        let prof: Vec<[f32; 2]> = (0..20).flat_map(|i| [[i as f32 * 10.0, i as f32 * 0.2], [i as f32 * 10.0 + 10.0, i as f32 * 0.2]]).collect();
        let pos = prof.iter().flat_map(|p| [[p[0], 0.0, p[1]], [p[0], 50.0, p[1]]]).collect();
        let idx = (0..prof.len() as u32 - 1).flat_map(|i| { let a = i * 2; [a, a + 2, a + 3, a, a + 3, a + 1] }).collect();
        let a = analyze(&Part { pos, idx, ..Default::default() });
        // 38 зламів між сходинками й край.
        assert_eq!(a.lines.chunks(2).filter(|l| l[0][0] == l[1][0] && l[0][2] == l[1][2]).count(), 40);
    }
}
