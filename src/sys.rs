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

/// Економна й потужна відеокарти. Якщо карта одна, друга назва порожня.
#[cfg(windows)]
pub fn gpus() -> (String, String) {
    use windows::core::Interface;
    use windows::Win32::Graphics::Dxgi::*;
    let find = || -> windows::core::Result<(String, String)> { unsafe {
        let f: IDXGIFactory1 = CreateDXGIFactory1()?;
        let f: IDXGIFactory6 = f.cast()?;
        let get = |p| -> windows::core::Result<(String, (u32, i32))> {
            let d = f.EnumAdapterByGpuPreference::<IDXGIAdapter1>(0, p)?.GetDesc1()?;
            let n = d.Description.iter().position(|c| *c == 0).unwrap_or(d.Description.len());
            Ok((String::from_utf16_lossy(&d.Description[..n]), (d.AdapterLuid.LowPart, d.AdapterLuid.HighPart)))
        };
        let (low, high) = (get(DXGI_GPU_PREFERENCE_MINIMUM_POWER)?, get(DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?);
        Ok((low.0, if low.1 == high.1 { String::new() } else { high.0 }))
    } };
    find().unwrap_or_default()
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
    fn gpu_setting_keeps_neighbours() {
        assert_eq!(super::gpu_text("", 2), "GpuPreference=2;");
        assert_eq!(super::gpu_text("SwapEffectUpgradeEnable=1;GpuPreference=1;", 2), "SwapEffectUpgradeEnable=1;GpuPreference=2;");
        assert_eq!(super::gpu_text("GpuPreference=1;", 0), "");
    }
}
