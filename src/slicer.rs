//! Пошук встановлених слайсерів і запуск вибраного з поточним файлом.
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug)]
pub struct Slicer { pub name: String, pub exe: PathBuf, step: bool,
    /// Додана вручну: відкриває будь-які моделі, не лише придатні для друку.
    pub own: bool }

/// Назва, початок назви теки або запису в системі, назви програми; чи читає STEP.
/// Порівнюємо малими літерами без пробілів, `-` і `_`.
const KNOWN: &[(&str, &[&str], &[&str], bool)] = &[
    ("Bambu Studio", &["bambustudio"], &["bambustudio"], true),
    ("OrcaSlicer", &["orcaslicer"], &["orcaslicer"], true),
    ("PrusaSlicer", &["prusaslicer", "prusa3d"], &["prusaslicer"], true),
    ("Cura", &["ultimakercura", "cura"], &["ultimakercura", "cura"], false),
    ("SuperSlicer", &["superslicer"], &["superslicer"], true),
    ("Creality Print", &["creality"], &["crealityprint"], true),
    ("Anycubic Slicer", &["anycubic"], &["anycubicslicernext", "anycubicslicer"], true),
    ("ElegooSlicer", &["elegoo"], &["elegooslicer"], true),
    ("QIDI Studio", &["qidi"], &["qidistudio", "qidislicer"], true),
    ("Orca-Flashforge", &["orcaflashforge", "flashforge"], &["orcaflashforge"], true),
    ("FlashPrint", &["flashprint", "flashforge"], &["flashprint", "flashprint5"], false),
    ("Snapmaker Orca", &["snapmaker"], &["snapmakerorca"], true),
    ("ideaMaker", &["ideamaker", "raise3d"], &["ideamaker"], true),
    ("Simplify3D", &["simplify3d"], &["simplify3d"], false),
    ("Lychee Slicer", &["lychee"], &["lycheeslicer"], false),
    ("CHITUBOX", &["chitubox"], &["chitubox", "chituboxbasic"], false),
];

fn plain(s: &str) -> String { s.to_lowercase().replace([' ', '-', '_'], "") }

/// Чи приймають слайсери такі файли.
fn printable(ext: &str) -> bool { matches!(ext, "stl" | "3mf" | "obj" | "step" | "stp") }

impl Slicer {
    pub fn reads(&self, ext: &str) -> bool { self.own || printable(ext) && (self.step || !matches!(ext, "step" | "stp")) }
    /// Програма, яку користувач указав сам.
    pub fn custom(exe: PathBuf) -> Slicer {
        let stem = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = KNOWN.iter().find(|k| k.2.contains(&plain(&stem).as_str())).map_or(stem, |k| k.0.to_string());
        Slicer { name, exe, step: true, own: true }
    }
    pub fn open(&self, file: &Path) -> Result<(), String> {
        let mut c = std::process::Command::new(&self.exe);
        c.arg(file);
        if let Some(d) = self.exe.parent().filter(|d| d.is_absolute()) { c.current_dir(d); }
        c.spawn().map(|_| ()).map_err(|e| format!("{}: {e}", crate::lang::tf("Не вдалося запустити {}", &[&self.name])))
    }
}

/// Іконка програми, 32x32 RGBA.
pub fn icon(exe: &Path) -> Option<Vec<u8>> {
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Graphics::Gdi::*;
        use windows_sys::Win32::UI::{Shell::ExtractIconExW, WindowsAndMessaging::{DestroyIcon, DrawIconEx, DI_NORMAL}};
        let path: Vec<u16> = exe.as_os_str().encode_wide().chain([0]).collect();
        let mut h = std::ptr::null_mut();
        if ExtractIconExW(path.as_ptr(), 0, &mut h, std::ptr::null_mut(), 1) == 0 || h.is_null() { return None; }
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: 32, biHeight: -32, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp as _);
            if DrawIconEx(dc, 0, 0, h, 32, 32, 0, std::ptr::null_mut(), DI_NORMAL) != 0 {
                GdiFlush();
                let mut px = std::slice::from_raw_parts(bits as *const u8, 32 * 32 * 4).to_vec();
                // Старі іконки без прозорості: вважаємо непрозорим усе, що намальовано.
                let opaque = px.chunks_exact(4).all(|p| p[3] == 0);
                for p in px.chunks_exact_mut(4) { p.swap(0, 2); if opaque && p[..3] != [0, 0, 0] { p[3] = 255; } }
                if px.chunks_exact(4).any(|p| p[3] != 0) { out = Some(px); }
            }
            SelectObject(dc, old);
            DeleteObject(bmp as _);
        }
        DeleteDC(dc);
        DestroyIcon(h);
        return out;
    }
    #[cfg(not(windows))]
    { let _ = exe; None }
}

struct Found { list: Vec<(usize, Slicer)>, seen: HashSet<String> }
impl Found {
    /// Шукає програму зі списку в одній теці; `only` - номери підхожих слайсерів.
    fn dir(&mut self, dir: &Path, only: &[usize]) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for p in rd.flatten().map(|e| e.path()) {
            let exe = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) || !cfg!(windows);
            let Some(stem) = p.file_stem().filter(|_| exe).map(|s| plain(&s.to_string_lossy())) else { continue };
            for &i in only {
                let k = &KNOWN[i];
                if k.2.contains(&stem.as_str()) && p.is_file() && self.seen.insert(p.to_string_lossy().to_lowercase()) {
                    self.list.push((i, Slicer { name: k.0.into(), exe: p.clone(), step: k.3, own: false }));
                }
            }
        }
    }
}
#[cfg_attr(not(windows), allow(dead_code))]
fn matching(name: &str) -> Vec<usize> {
    let n = plain(name);
    (0..KNOWN.len()).filter(|i| KNOWN[*i].1.iter().any(|p| n.starts_with(p))).collect()
}

/// Триває частки секунди, але виконується у фоні: диск може бути повільним.
pub fn find() -> Vec<Slicer> {
    let mut f = Found { list: vec![], seen: HashSet::new() };
    #[cfg(windows)]
    {
        use winreg::{enums::*, RegKey};
        // Список установлених програм: знаходить і ті, що стоять на інших дисках.
        const UN: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
        for (root, view) in [(HKEY_CURRENT_USER, 0), (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY), (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY)] {
            let Ok(list) = RegKey::predef(root).open_subkey_with_flags(UN, KEY_READ | view) else { continue };
            for k in list.enum_keys().flatten() {
                let Ok(k) = list.open_subkey_with_flags(&k, KEY_READ | view) else { continue };
                let get = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
                let only = matching(&get("DisplayName"));
                if only.is_empty() { continue; }
                let icon = get("DisplayIcon");
                let icon = icon.rsplit_once(',').map_or(icon.as_str(), |x| x.0).trim_matches('"');
                for d in [Some(PathBuf::from(get("InstallLocation").trim_matches('"'))), Path::new(icon).parent().map(PathBuf::from)].into_iter().flatten() {
                    if d.is_absolute() { f.dir(&d, &only); }
                }
            }
        }
        // Звичайні теки програм.
        let env = |n: &str| std::env::var_os(n).map(PathBuf::from);
        let local = env("LOCALAPPDATA");
        for root in [env("ProgramW6432"), env("ProgramFiles"), env("ProgramFiles(x86)"), local.as_ref().map(|l| l.join("Programs")), local].into_iter().flatten() {
            for d in std::fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()) {
                let only = matching(&d.file_name().unwrap_or_default().to_string_lossy());
                if only.is_empty() { continue; }
                f.dir(&d, &only);
                for s in std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) { f.dir(&s, &only); }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let all: Vec<usize> = (0..KNOWN.len()).collect();
        for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) { f.dir(&d, &all); }
    }
    f.list.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.exe.cmp(&a.1.exe)));
    let mut out: Vec<Slicer> = f.list.into_iter().map(|x| x.1).collect();
    // Кілька версій одного слайсера розрізняємо за текою.
    let names: Vec<String> = out.iter().map(|s| s.name.clone()).collect();
    for s in &mut out {
        if names.iter().filter(|n| **n == s.name).count() > 1 {
            if let Some(d) = s.exe.parent().and_then(|d| d.file_name()) { s.name = d.to_string_lossy().into_owned(); }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names() {
        let d = std::env::temp_dir().join("shybka-slicers");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        for n in ["orca-slicer.exe", "UltiMaker-Cura.exe", "Creality_Print.exe", "unins000.exe", "prusa-slicer-console.exe", "prusa-slicer.exe"] { std::fs::write(d.join(n), "").unwrap(); }
        let mut f = Found { list: vec![], seen: HashSet::new() };
        f.dir(&d, &(0..KNOWN.len()).collect::<Vec<_>>());
        let mut n: Vec<_> = f.list.iter().map(|s| s.1.name.as_str()).collect();
        n.sort();
        assert_eq!(n, ["Creality Print", "Cura", "OrcaSlicer", "PrusaSlicer"]);
        assert_eq!(matching("UltiMaker Cura 5.9.0"), [3]);
        assert!(!Slicer { name: String::new(), exe: PathBuf::new(), step: false, own: false }.reads("step"));
        assert!(!printable("sldprt"));
    }
}
