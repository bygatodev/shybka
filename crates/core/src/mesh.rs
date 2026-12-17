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
    /// Зшита версія: у 5-6 разів менше вершин, тож відеокарті легше. Порожня, якщо кольори по вершинах.
    pub welded: Option<(Vec<[f32; 3]>, Vec<u32>)>,
    pub lines: Vec<[f32; 3]>,
    /// None - модель завелика, ребра не шукали.
    pub stats: Stats,
    pub edges_known: bool,
    /// Спрощені сітки на тих самих вершинах, детальна й груба: для руху на слабкій відеокарті.
    pub lod: [Vec<u32>; 2],
    /// Шматки важкої сітки: ті, що поза кадром, можна не малювати.
    pub chunks: Vec<Chunk>,
    /// Замкнене тіло з гранями назовні: задній бік можна не малювати.
    pub outward: bool,
}

/// Сусідні трикутники, що лежать у списку підряд.
#[derive(Clone, Copy)]
pub struct Chunk { pub from: u32, pub n: u32, pub bounds: Bounds }

/// Однакові координати -> один індекс. Власна таблиця, бо HashMap тут утричі повільніший.
pub(crate) fn weld(p: &Part) -> (Vec<[f32; 3]>, Vec<u32>) {
    let n = p.pos.len();
    let cap = (n * 2).next_power_of_two().max(16);
    let mask = cap - 1;
    let mut table = vec![u32::MAX; cap];
    let mut out: Vec<[f32; 3]> = Vec::with_capacity(n / 4);
    let remap: Vec<u32> = p.pos.iter().map(|v| {
        let v = v.map(|c| c + 0.0); // -0.0 -> 0.0
        let b = v.map(|c| c.to_bits() as u64);
        let mut h = (b[0] ^ (b[1] << 32)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 32) ^ b[2]).wrapping_mul(0xD6E8_FEB8_6659_FD93);
        let mut i = (h ^ (h >> 32)) as usize & mask;
        loop {
            let t = table[i];
            if t == u32::MAX {
                table[i] = out.len() as u32;
                out.push(v);
                return out.len() as u32 - 1;
            }
            if out[t as usize] == v { return t; }
            i = (i + 1) & mask;
        }
    }).collect();
    drop(table);
    let idx = if p.idx.is_empty() { remap } else { p.idx.par_iter().map(|i| remap[*i as usize]).collect() };
    (out, idx)
}

pub fn analyze(p: &Part) -> Analysis {
    // Розфарбоване тіло малюється як є, а рахується за початковою сіткою.
    if let Some(b) = &p.base { return measure(b, false); }
    measure(p, p.vcol.is_empty() && p.tex.is_none())
}
fn measure(p: &Part, welded_ok: bool) -> Analysis {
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
        let scan = |from: usize, to: usize, e: &mut [(u32, u32)], base: usize| {
            let (mut lines, mut open_edges) = (vec![], 0);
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
                    if j - i != 2 || sharp() { lines.push(pos[a]); lines.push(pos[l[i].0 as usize]); }
                    i = j;
                }
            }
            (lines, open_edges)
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
        for (l, o) in jobs.into_par_iter().map(|(a, b, e, base)| scan(a, b, e, base)).collect::<Vec<_>>() { lines.extend(l); stats.open_edges += o; }
    }
    let (mut lod, mut chunks) = ([vec![], vec![]], vec![]);
    if welded_ok && tris >= HEAVY {
        (idx, chunks) = chunk(&pos, &idx);
        let (a, b) = rayon::join(|| simplify(&pos, &idx, 420.0), || simplify(&pos, &idx, 240.0));
        lod = [a, b];
    }
    let outward = edges_known && stats.open_edges == 0 && volume > 0.0;
    Analysis { lod, chunks, outward, welded: welded_ok.then_some((pos, idx)), lines, stats, edges_known }
}

/// Від скількох трикутників модель варто ділити й спрощувати.
const HEAVY: usize = 150_000;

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

/// Швидке спрощення: вершини однієї клітинки простору зливаються в ту, що найближча до їх середини.
/// Порожній результат означає, що спрощувати майже нічого.
fn simplify(pos: &[[f32; 3]], idx: &[u32], cells: f32) -> Vec<u32> {
    let (lo, hi) = extent(pos);
    let k = cells / (hi - lo).max_element().max(1e-9);
    let mut ids: std::collections::HashMap<u32, u32> = std::collections::HashMap::with_capacity(200_000);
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
    let mut best = vec![(f32::INFINITY, 0u32); sum.len()];
    for (i, (v, c)) in pos.iter().zip(&map).enumerate() {
        let (s, n) = sum[*c as usize];
        let d = (Vec3::from(*v) - lo).distance_squared(s / n);
        let b = &mut best[*c as usize];
        if d < b.0 { *b = (d, i as u32); }
    }
    map.par_iter_mut().for_each(|c| *c = best[*c as usize].1);
    let mut t: Vec<[u32; 3]> = idx.par_chunks_exact(3).filter_map(|t| {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| map[i as usize]);
        // Найменший індекс першим: однакові трикутники стануть поруч.
        (a != b && b != c && a != c).then(|| if a < b && a < c { [a, b, c] } else if b < c { [b, c, a] } else { [c, a, b] })
    }).collect();
    t.par_sort_unstable();
    t.dedup();
    if t.len() * 10 > idx.len() / 3 * 7 { return vec![]; }
    t.into_flattened()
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
        if !(0.0..=1.0).contains(&u) { return None; }
        let q = s.cross(e1);
        let v = f * d.dot(q);
        if v < 0.0 || u + v > 1.0 { return None; }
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
        let (pos, idx) = a.welded.unwrap();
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
        assert!(!a.lod[0].is_empty() && a.lod[0].len() < idx.len() && a.lod[1].len() < a.lod[0].len());
    }
    #[test]
    fn light_models_stay_whole() {
        let a = analyze(&wave(100));
        assert!(a.chunks.is_empty() && a.lod.iter().all(|l| l.is_empty()));
    }
}
