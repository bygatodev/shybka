//! CAD-формати живуть в окремій бібліотеці `shybka_cad`: вона велика, тож вантажиться лише тоді,
//! коли відкривають STEP, SolidWorks тощо.
use crate::load::{Loaded, Part};
use libloading::Library;
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::OnceLock;

pub type PartCb = unsafe extern "C" fn(*mut c_void, *const u8, usize, u32, u8, *const [f32; 3], usize, *const u32, usize, *const [u8; 4], usize);
pub type FailCb = unsafe extern "C" fn(*mut c_void, *const u8, usize);
pub type Entry = unsafe extern "C" fn(*const u8, usize, *const u8, usize, *const u8, usize, *mut c_void, PartCb, FailCb) -> i64;

/// Тека бібліотеки, якщо вона не поруч із програмою (так робить обробник прев'ю).
pub static DIR: OnceLock<PathBuf> = OnceLock::new();
static LIB: OnceLock<Option<Library>> = OnceLock::new();

fn library() -> Option<&'static Library> {
    LIB.get_or_init(|| {
        // Android сам знає теку бібліотек APK, тож досить назви.
        // SAFETY: власна бібліотека з того самого підписаного APK.
        if cfg!(target_os = "android") { return unsafe { Library::new("libshybka_cad.so") }.ok(); }
        let dir = DIR.get().cloned().or_else(|| Some(std::env::current_exe().ok()?.parent()?.to_path_buf()))?;
        let name = libloading::library_filename("shybka_cad");
        // Друга тека - для прикладів cargo. На Mac бібліотеки програми лежать у Contents/Frameworks.
        // SAFETY: власна бібліотека з теки програми, за повним шляхом.
        [dir.join(&name), dir.parent()?.join(&name), dir.parent()?.join("Frameworks").join(&name)].iter().filter(|p| p.is_file()).find_map(|p| unsafe { Library::new(p) }.ok())
    }).as_ref()
}

#[derive(Default)]
struct Out { parts: Vec<Part>, err: String }

unsafe fn list<T: Copy>(p: *const T, n: usize) -> Vec<T> { if n == 0 { vec![] } else { std::slice::from_raw_parts(p, n).to_vec() } }
unsafe extern "C" fn part(ctx: *mut c_void, name: *const u8, nl: usize, color: u32, hidden: u8, pos: *const [f32; 3], np: usize, idx: *const u32, ni: usize, col: *const [u8; 4], nc: usize) {
    (*(ctx as *mut Out)).parts.push(Part {
        name: String::from_utf8_lossy(&list(name, nl)).into_owned(),
        color: (color != 0).then(|| [(color >> 16) as u8, (color >> 8) as u8, color as u8]),
        hidden: hidden != 0, pos: list(pos, np), idx: list(idx, ni), vcol: list(col, nc), ..Default::default()
    });
}
unsafe extern "C" fn fail(ctx: *mut c_void, s: *const u8, n: usize) { (*(ctx as *mut Out)).err = String::from_utf8_lossy(&list(s, n)).into_owned(); }

pub fn load(data: &[u8], ext: &str, stem: &str) -> Result<Loaded, String> {
    if cfg!(any(target_os = "android", target_os = "ios")) && !cfg!(feature = "cad") { return Err(if cfg!(target_os = "ios") { "CAD-файли на iPhone та iPad поки не читаються" } else { "CAD-файли відкриває окрема програма «Шибка КАД»" }.into()); }
    let lib = library().ok_or("Для CAD-форматів потрібна бібліотека shybka_cad поруч із програмою")?;
    let mut out = Out::default();
    // SAFETY: підпис функції перевірено під час збірки самої бібліотеки (`const _: Entry`).
    let n = unsafe {
        let f = lib.get::<Entry>(b"shybka_cad_load\0").map_err(|e| e.to_string())?;
        f(data.as_ptr(), data.len(), ext.as_ptr(), ext.len(), stem.as_ptr(), stem.len(), &mut out as *mut Out as *mut c_void, part, fail)
    };
    if n < 0 { Err(out.err) } else { Ok(Loaded { parts: out.parts, skipped: n as usize, ..Default::default() }) }
}
