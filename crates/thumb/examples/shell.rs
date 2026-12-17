//! Викликає обробник так, як це робить Провідник: `shell.exe бібліотека номер_формату файл розмір вихід.ppm`.
#[cfg(windows)]
fn main() -> windows_core::Result<()> {
    use std::ffi::c_void;
    use windows::Win32::Graphics::Gdi::{GetObjectW, BITMAP};
    use windows::Win32::System::Com::IClassFactory;
    use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
    use windows::Win32::UI::Shell::{IThumbnailProvider, SHCreateMemStream};
    use windows_core::{s, Interface, GUID, HRESULT, HSTRING};
    let a: Vec<String> = std::env::args().collect();
    let id = GUID::from_u128(0x8e2f6d1a_5c47_4b0e_9a3d_6f0b3d0e0000 + a[2].parse::<u128>().unwrap());
    unsafe {
        let lib = LoadLibraryW(&HSTRING::from(&a[1]))?;
        let f: unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT = std::mem::transmute(GetProcAddress(lib, s!("DllGetClassObject")).unwrap());
        let mut p = std::ptr::null_mut();
        f(&id, &IClassFactory::IID, &mut p).ok()?;
        let fac = IClassFactory::from_raw(p);
        let ini: IInitializeWithStream = fac.CreateInstance(None)?;
        ini.Initialize(&SHCreateMemStream(Some(&std::fs::read(&a[3]).unwrap())).unwrap(), 0)?;
        let (mut bmp, mut alpha) = Default::default();
        let t = std::time::Instant::now();
        ini.cast::<IThumbnailProvider>()?.GetThumbnail(a[4].parse().unwrap(), &mut bmp, &mut alpha)?;
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), std::mem::size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as *mut c_void));
        let px = std::slice::from_raw_parts(b.bmBits as *const u8, (b.bmWidth * b.bmHeight * 4) as usize);
        let mut o = format!("P6 {} {} 255\n", b.bmWidth, b.bmHeight).into_bytes();
        for c in px.chunks(4) { for k in [2, 1, 0] { o.push(c[k].saturating_add(((255 - c[3] as u32) * 32 / 255) as u8)); } }
        std::fs::write(&a[5], o).unwrap();
        println!("{} {}x{} {:?}", a[3], b.bmWidth, b.bmHeight, t.elapsed());
    }
    Ok(())
}
#[cfg(not(windows))]
fn main() {}
