//! `cargo run --example thumb -- файл розмір вихід.ppm` малює мініатюру на темному тлі.
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let n: usize = a[2].parse().unwrap();
    let t = std::time::Instant::now();
    let l = shybka_core::load::load(a[1].as_ref()).expect("load");
    let t1 = t.elapsed();
    let p = shybka_core::raster::render(&l.parts, n);
    eprintln!("{} load {t1:?} render {:?}", a[1], t.elapsed() - t1);
    let mut o = format!("P6 {n} {n} 255\n").into_bytes();
    for c in p.chunks(4) { for k in 0..3 { o.push((c[k] as u32 * c[3] as u32 / 255 + 32 * (255 - c[3] as u32) / 255) as u8); } }
    std::fs::write(&a[3], o).unwrap();
}
