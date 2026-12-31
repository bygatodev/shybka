//! Те, що залежить від Windows: вибір відеокарти, службові запуски, перезапуск програми.
use std::path::Path;
use std::process::Command;

/// Запускає цю ж програму зі службовим ключем і чекає на відповідь.
pub fn helper(arg: &str) -> Option<i32> {
    let mut c = Command::new(std::env::current_exe().ok()?);
    c.arg(arg);
    c.status().ok()?.code()
}
pub fn restart(file: Option<&Path>) -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let mut c = Command::new(exe);
    if let Some(f) = file { c.arg(f); }
    c.spawn().is_ok()
}

/// Скільки ще вікон цієї ж програми відкрито. Кожне вікно - окремий процес.
#[cfg(windows)]
pub fn others() -> usize {
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};
    unsafe extern "system" fn each(w: HWND, out: LPARAM) -> i32 {
        let mut pid = 0;
        if IsWindowVisible(w) != 0 { GetWindowThreadProcessId(w, &mut pid); }
        let v = &mut *(out as *mut Vec<u32>);
        if pid != 0 && pid != std::process::id() && !v.contains(&pid) { v.push(pid); }
        1
    }
    let path = |pid| unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() { return None; }
        let (mut b, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0;
        CloseHandle(h);
        ok.then(|| String::from_utf16_lossy(&b[..n as usize]).to_lowercase())
    };
    let Some(me) = path(std::process::id()) else { return 0 };
    let mut pids: Vec<u32> = vec![];
    unsafe { EnumWindows(Some(each), &mut pids as *mut _ as LPARAM); }
    pids.into_iter().filter(|p| path(*p).as_ref() == Some(&me)).count()
}
/// Для перевірки вигляду: число у файлі, на який вказує SHYBKA_OTHERS.
#[cfg(not(windows))]
pub fn others() -> usize { std::env::var_os("SHYBKA_OTHERS").and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| s.trim().parse().ok()).unwrap_or(0) }

/// Робоча частина монітора, на якому лежить точка: ліво, верх, право, низ і 1 для головного. `None` - там уже немає екрана.
#[cfg(windows)]
pub fn area_at(x: i32, y: i32) -> Option<[i32; 5]> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromRect, MONITORINFO, MONITOR_DEFAULTTONULL};
    // Смуга заголовка: саме за неї вікно тягнуть.
    let r = RECT { left: x + 20, top: y + 4, right: x + 240, bottom: y + 30 };
    // SAFETY: звичайні структури для відповіді, розмір указано.
    unsafe {
        let m = MonitorFromRect(&r, MONITOR_DEFAULTTONULL);
        let mut i: MONITORINFO = std::mem::zeroed();
        i.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if m.is_null() || GetMonitorInfoW(m, &mut i) == 0 { return None; }
        Some([i.rcWork.left, i.rcWork.top, i.rcWork.right, i.rcWork.bottom, (i.dwFlags & 1) as i32])
    }
}
/// Поза Windows місце вікна вирішує система. Для перевірки: SHYBKA_AREA="0 0 1920 1040".
#[cfg(not(windows))]
pub fn area_at(x: i32, y: i32) -> Option<[i32; 5]> {
    let v: Vec<i32> = std::env::var("SHYBKA_AREA").ok()?.split(' ').filter_map(|n| n.parse().ok()).collect();
    let [l, t, r, b] = v[..] else { return None };
    (x + 240 > l && x + 20 < r && y + 30 > t && y + 4 < b).then_some([l, t, r, b, 1])
}
/// Відкриває теку й виділяє в ній файл.
pub fn reveal(file: &Path) -> bool {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", file.display())).spawn().is_ok() }
    #[cfg(target_os = "macos")]
    { Command::new("open").arg("-R").arg(file).spawn().is_ok() }
    #[cfg(not(any(windows, target_os = "macos")))]
    { file.parent().is_some_and(|d| Command::new("xdg-open").arg(d).spawn().is_ok()) }
}

/// Економна й потужна відеокарти. Якщо карта одна, друга назва порожня.
#[cfg(windows)]
pub fn gpus() -> (String, String) {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::*;
    let name = |d: &DXGI_ADAPTER_DESC1| { let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len()); String::from_utf16_lossy(&d.Description[..n]).trim().to_string() };
    let find = || -> windows::core::Result<(String, String, Vec<(String, u64)>)> { unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        let mut all = vec![];
        for i in 0..32 {
            let Ok(d) = f.EnumAdapters1(i).and_then(|a| a.GetDesc1()) else { break };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0 { all.push((name(&d), d.DedicatedVideoMemory as u64)); }
        }
        let get = |p| f.cast::<IDXGIFactory6>().and_then(|f| f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, p)).and_then(|a| a.GetDesc1()).map(|d| name(&d)).unwrap_or_default();
        Ok((get(DXGI_GPU_PREFERENCE_MINIMUM_POWER), get(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE), all))
    } };
    let (low, high, all) = find().unwrap_or_default();
    pair(&low, &high, &all, &display_names())
}
/// Усі відеоадаптери, які знає Windows, навіть без монітора.
#[cfg(windows)]
fn display_names() -> Vec<String> {
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayDevicesW, DISPLAY_DEVICEW};
    let mut out: Vec<String> = vec![];
    for i in 0..64 {
        // SAFETY: звичайна структура для відповіді, розмір указано.
        let mut d: DISPLAY_DEVICEW = unsafe { std::mem::zeroed() };
        d.cb = std::mem::size_of::<DISPLAY_DEVICEW>() as u32;
        if unsafe { EnumDisplayDevicesW(std::ptr::null(), i, &mut d, 0) } == 0 { break; }
        let n = d.DeviceString.iter().position(|c| *c == 0).unwrap_or(d.DeviceString.len());
        out.push(String::from_utf16_lossy(&d.DeviceString[..n]).trim().to_string());
    }
    out
}
/// Драйвер ноутбука інколи підставляє потужну карту на обидва запити. Тоді другу шукаємо в загальних списках:
/// `all` - назви з обсягом власної пам'яті, `shown` - адаптери Windows.
#[cfg_attr(not(windows), allow(dead_code))]
fn pair(low: &str, high: &str, all: &[(String, u64)], shown: &[String]) -> (String, String) {
    if !low.is_empty() && !high.is_empty() && low != high { return (low.into(), high.into()); }
    let real = |n: &str| { let l = n.to_lowercase(); ["nvidia", "geforce", "amd", "radeon", "intel", "qualcomm", "adreno"].iter().any(|k| l.contains(k)) };
    let mut v: Vec<(&str, u64)> = vec![];
    for (n, m) in all.iter().map(|a| (a.0.as_str(), a.1)).chain(shown.iter().map(|n| (n.as_str(), 0))) {
        if real(n) && !v.iter().any(|x| x.0 == n) { v.push((n, m)); }
    }
    // Вбудована має найменше власної пам'яті; карта, якої немає в DXGI, прихована саме як слабша.
    v.sort_by_key(|x| (x.1, x.0.to_lowercase().contains("nvidia")));
    match &v[..] {
        [] => (if low.is_empty() { high } else { low }.into(), String::new()),
        [one] => (one.0.into(), String::new()),
        [a, .., b] => (a.0.into(), b.0.into()),
    }
}
#[cfg(not(windows))]
pub fn gpus() -> (String, String) {
    // Для перевірки вигляду: SHYBKA_GPUS="Intel UHD;GeForce RTX".
    std::env::var("SHYBKA_GPUS").ok().and_then(|s| s.split_once(';').map(|x| (x.0.into(), x.1.into()))).unwrap_or_default()
}

/// Вибір відеокарти лежить там само, де його зберігає Windows: 0 - авто, 1 - економна, 2 - потужна.
#[cfg(windows)]
const GPU_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
#[cfg(windows)]
fn gpu_value() -> Option<(String, String)> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().into_owned();
    let v = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).open_subkey(GPU_KEY).and_then(|k| k.get_value::<String, _>(&exe)).unwrap_or_default();
    Some((exe, v))
}
#[cfg(windows)]
pub fn gpu() -> u8 { gpu_value().and_then(|v| v.1.split(';').find_map(|t| t.trim().strip_prefix("GpuPreference=")?.parse().ok())).filter(|n| *n < 3).unwrap_or(0) }
#[cfg(windows)]
pub fn set_gpu(n: u8) {
    let Some((exe, old)) = gpu_value() else { return };
    let Ok((k, _)) = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER).create_subkey(GPU_KEY) else { return };
    let v = gpu_text(&old, n);
    let _ = if v.is_empty() { k.delete_value(&exe) } else { k.set_value(&exe, &v) };
}
#[cfg(not(windows))]
pub fn gpu() -> u8 { 0 }
#[cfg(not(windows))]
pub fn set_gpu(_: u8) {}
/// Решту параметрів у тому самому записі лишаємо.
#[cfg_attr(not(windows), allow(dead_code))]
fn gpu_text(old: &str, n: u8) -> String {
    let mut v: Vec<String> = old.split(';').map(str::trim).filter(|t| !t.is_empty() && !t.starts_with("GpuPreference=")).map(String::from).collect();
    if n > 0 { v.push(format!("GpuPreference={n}")); }
    v.iter().map(|t| format!("{t};")).collect()
}

#[cfg(windows)]
pub fn repaired() -> bool { shybka_preview::repaired() }
#[cfg(not(windows))]
pub fn repaired() -> bool { false }

#[cfg(test)]
mod tests {
    #[test]
    fn both_cards_are_found() {
        let (i, n) = ("Intel(R) UHD Graphics", "NVIDIA GeForce RTX 5060 Laptop GPU");
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let both = (i.to_string(), n.to_string());
        assert_eq!(super::pair(i, n, &[], &[]), both);
        // Драйвер відповів однією картою, але інша є в одному зі списків.
        assert_eq!(super::pair(n, n, &[(n.into(), 8 << 30), (i.into(), 128 << 20)], &[]), both);
        assert_eq!(super::pair(n, n, &[(n.into(), 8 << 30)], &s(&[n, n, i, i, "Parsec Virtual Display Adapter"])), both);
        assert_eq!(super::pair("", "", &[], &s(&[n, i])), both);
        assert_eq!(super::pair(n, n, &[(n.into(), 8 << 30)], &s(&[n, n])), (n.to_string(), String::new()));
    }
    #[test]
    fn gpu_setting_keeps_neighbours() {
        assert_eq!(super::gpu_text("", 2), "GpuPreference=2;");
        assert_eq!(super::gpu_text("SwapEffectUpgradeEnable=1;GpuPreference=1;", 2), "SwapEffectUpgradeEnable=1;GpuPreference=2;");
        assert_eq!(super::gpu_text("GpuPreference=1;", 0), "");
    }
}

/// Кожен потік у Linux бере пам'ять зі своєї купи, і звільнене в одній не придатне для іншої. Двох досить, читання не сповільнюється.
pub fn thrifty() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" { fn mallopt(param: i32, value: i32) -> i32; }
        // M_ARENA_MAX
        unsafe { mallopt(-8, 2); }
    }
}

/// Linux лишає звільнену пам'ять за програмою: після сотень переглянутих моделей набігало пів гігабайта. Просимо повернути її,
/// коли нова модель уже на екрані. В інших системах це робиться само.
pub fn trim() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        extern "C" { fn malloc_trim(pad: usize) -> i32; }
        static WAIT: AtomicBool = AtomicBool::new(false);
        if WAIT.swap(true, Ordering::Relaxed) { return; }
        std::thread::spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            WAIT.store(false, Ordering::Relaxed);
            unsafe { malloc_trim(0); }
        });
    }
}
