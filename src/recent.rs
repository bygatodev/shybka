//! Останні файли стартового екрана: список шляхів у налаштуваннях і прев'ю поруч, у теці `recent`.
use crate::{path_list, save_paths, save_setting, setting, setting_file, Part};
use shybka_core::{export, load::Texture, mesh, raster};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub const MAX: usize = 6;
const SIZE: usize = 256;

#[derive(Clone, Copy, PartialEq)]
pub enum View { Tiles, List, Off }
impl View {
    pub fn load() -> View { match setting("recent-view").as_str() { "list" => View::List, "off" => View::Off, _ => View::Tiles } }
    pub fn save(self) { save_setting("recent-view", match self { View::Tiles => "tiles", View::List => "list", View::Off => "off" }); }
}
pub struct Shot { pub size: [usize; 2], pub px: Vec<u8> }
/// Список і прев'ю міняє лише один потік за раз.
static BUSY: Mutex<()> = Mutex::new(());

fn dir() -> Option<PathBuf> { Some(setting_file("recent")?.with_extension("")) }
/// Назва прев'ю: відбиток шляху (FNV-1a), однаковий у всіх версіях програми.
fn key(p: &Path) -> String {
    format!("{:016x}.png", p.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)))
}
/// Новий файл іде першим, повтори й зайве зникають.
fn push(mut v: Vec<PathBuf>, p: &Path) -> Vec<PathBuf> {
    v.retain(|x| x != p);
    v.insert(0, p.to_path_buf());
    v.truncate(MAX);
    v
}
fn prune(keep: &[PathBuf]) {
    let names: Vec<String> = keep.iter().map(|p| key(p)).collect();
    for e in dir().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
        if !names.iter().any(|n| e.file_name() == n.as_str()) { let _ = std::fs::remove_file(e.path()); }
    }
}
/// Запам'ятовує відкритий файл. `false` - список вимкнено.
pub fn remember(p: &Path) -> bool {
    let Ok(_one) = BUSY.lock() else { return false };
    // Шлях, який не записати текстом, не відкрити й потім.
    if View::load() == View::Off || p.to_str().is_none_or(|s| s.contains('\n')) { return false; }
    let list = push(path_list("recent"), p);
    save_paths("recent", &list);
    prune(&list);
    true
}
/// Малює прев'ю, якщо старе вже не годиться.
pub fn picture(p: &Path, parts: &[Arc<Part>]) {
    let Some(f) = dir().map(|d| d.join(key(p))) else { return };
    let time = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    if time(&f).zip(time(p)).is_some_and(|(shot, model)| shot >= model) { return; }
    let px = mesh::background(|| raster::render(parts, SIZE));
    let Some(b) = export::png(SIZE as u32, SIZE as u32, &px) else { return };
    // Поки малювали, список могли стерти.
    let Ok(_one) = BUSY.lock() else { return };
    if !path_list("recent").iter().any(|x| x == p) { return; }
    let _ = f.parent().map(std::fs::create_dir_all);
    let _ = std::fs::write(f, b);
}
/// Файли, що ще існують, разом із прев'ю. Викликати у фоні: тека може бути мережевою.
pub fn read() -> Vec<(PathBuf, Option<Shot>)> {
    let Ok(_one) = BUSY.lock() else { return vec![] };
    let all = path_list("recent");
    let mut list: Vec<PathBuf> = vec![];
    for p in &all { if list.len() < MAX && p.is_file() && !list.contains(p) { list.push(p.clone()); } }
    if list != all { save_paths("recent", &list); prune(&list); }
    list.into_iter().map(|p| { let s = dir().and_then(|d| shot(&d.join(key(&p)))); (p, s) }).collect()
}
/// Пошкоджене чи підмінене прев'ю просто не показується.
fn shot(f: &Path) -> Option<Shot> {
    if std::fs::metadata(f).ok()?.len() > 4 << 20 { return None; }
    let b = std::fs::read(f).ok()?;
    let t = std::panic::catch_unwind(|| Texture::decode(&b)).ok()??;
    (t.w as usize <= SIZE * 2 && t.h as usize <= SIZE * 2).then(|| Shot { size: [t.w as usize, t.h as usize], px: t.px.clone() })
}
pub fn forget() {
    let Ok(_one) = BUSY.lock() else { return };
    save_setting("recent", "");
    prune(&[]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order_and_limit() {
        let v = (0..9).fold(vec![], |v, i| push(v, Path::new(&format!("{i}.stl"))));
        assert_eq!(v.len(), MAX);
        let v = push(v, Path::new("5.stl"));
        assert_eq!((v[0].to_str(), v[1].to_str(), v.len()), (Some("5.stl"), Some("8.stl"), MAX));
        assert_ne!(key(Path::new("a.stl")), key(Path::new("b.stl")));
    }
    #[test]
    fn broken_previews_are_ignored() {
        let f = std::env::temp_dir().join(format!("shybka-прев'ю-{}.png", std::process::id()));
        let good = export::png(8, 8, &[200; 256]).unwrap();
        for i in 0..good.len() {
            let mut b = good.clone();
            b[i] ^= 0x5a;
            std::fs::write(&f, if i % 2 == 0 { &b[..] } else { &b[..i] }).unwrap();
            shot(&f);
        }
        std::fs::write(&f, &good).unwrap();
        assert!(shot(&f).is_some_and(|s| s.size == [8, 8]));
        std::fs::write(&f, export::png(2000, 8, &vec![9; 64_000]).unwrap()).unwrap();
        assert!(shot(&f).is_none());
        let _ = std::fs::remove_file(&f);
    }
}
