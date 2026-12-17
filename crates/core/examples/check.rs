//! `cargo run --example check -- файли...` друкує, що прочитано з кожного.
use shybka_core::{load, mesh};
fn main() {
    for f in std::env::args().skip(1) {
        let p = std::path::PathBuf::from(&f);
        let t = std::time::Instant::now();
        let r = std::panic::catch_unwind(|| load::load(&p)).unwrap_or(Err("PANIC".into()));
        let ms = t.elapsed().as_millis();
        let name = p.file_name().unwrap().to_string_lossy();
        match r {
            Ok(l) => {
                let b = l.parts.iter().map(mesh::bounds).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))).unwrap();
                let open: usize = l.parts.iter().map(|p| mesh::analyze(p).stats.open_edges).sum();
                println!("OK  {name:40} {ms:5}ms parts={} tris={} skip={} open={open} col={} size={:.1}", l.parts.len(), l.parts.iter().map(|p| p.tris()).sum::<usize>(), l.skipped, l.parts.iter().filter(|p| p.color.is_some() || !p.vcol.is_empty()).count(), b.1 - b.0);
            }
            Err(e) => println!("ERR {name:40} {ms:5}ms {}", e.chars().take(150).collect::<String>()),
        }
    }
}
