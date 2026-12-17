//! Обробник мініатюр для Провідника. Windows завантажує його в окремий процес dllhost,
//! тож навіть збій на пошкодженому файлі не зачепить сам Провідник.
#![cfg(windows)]
#![allow(non_snake_case)]
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, HMODULE, E_POINTER, E_UNEXPECTED, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HBITMAP};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl, IStream, STATFLAG_NONAME, STATSTG};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithStream, IInitializeWithStream_Impl};
use windows::Win32::UI::Shell::{IThumbnailProvider, IThumbnailProvider_Impl, WTSAT_ARGB, WTS_ALPHATYPE};
use windows_core::{implement, Interface, Ref, BOOL, GUID, HRESULT, IUnknown, PCWSTR};

/// Останній байт - номер формату в `formats::all()`: так розширення відоме, навіть коли
/// Провідник не передає назви файлу. Те саме правило в `examples/registry.rs`.
const BASE: GUID = GUID::from_u128(0x8e2f6d1a_5c47_4b0e_9a3d_6f0b3d0e0000);
const MAX_FILE: u64 = 400 << 20;
static LIVE: AtomicUsize = AtomicUsize::new(0);

fn ext_of(id: &GUID) -> Option<&'static str> {
    let d = id.to_u128().checked_sub(BASE.to_u128())?;
    shybka_core::formats::all().nth(usize::try_from(d).ok()?)
}

/// Тека, де лежить сама ця бібліотека (процес - чужий dllhost).
fn own_dir() -> PathBuf {
    let mut h = HMODULE::default();
    let mut buf = [0u16; 2048];
    unsafe {
        let _ = GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(own_dir as *const u16), &mut h);
        let n = GetModuleFileNameW(Some(h), &mut buf) as usize;
        PathBuf::from(String::from_utf16_lossy(&buf[..n])).parent().map(PathBuf::from).unwrap_or_default()
    }
}

struct Live;
impl Live { fn new() -> Self { LIVE.fetch_add(1, Ordering::SeqCst); Live } }
impl Drop for Live { fn drop(&mut self) { LIVE.fetch_sub(1, Ordering::SeqCst); } }

#[implement(IThumbnailProvider, IInitializeWithStream)]
struct Thumb { ext: &'static str, data: Mutex<Option<Vec<u8>>>, _live: Live }

impl IInitializeWithStream_Impl for Thumb_Impl {
    fn Initialize(&self, stream: Ref<'_, IStream>, _mode: u32) -> windows_core::Result<()> {
        let s = stream.ok()?;
        let mut st = STATSTG::default();
        unsafe { s.Stat(&mut st, STATFLAG_NONAME)? };
        if st.cbSize > MAX_FILE { return Err(E_FAIL.into()); }
        let mut buf = vec![0u8; st.cbSize as usize];
        let mut at = 0;
        while at < buf.len() {
            let want = (buf.len() - at).min(16 << 20);
            let mut got = 0u32;
            unsafe { s.Read(buf[at..].as_mut_ptr() as *mut c_void, want as u32, Some(&mut got)).ok()? };
            if got == 0 { break; }
            at += got as usize;
        }
        buf.truncate(at);
        *self.data.lock().map_err(|_| E_UNEXPECTED)? = Some(buf);
        Ok(())
    }
}

impl IThumbnailProvider_Impl for Thumb_Impl {
    fn GetThumbnail(&self, cx: u32, out: *mut HBITMAP, alpha: *mut WTS_ALPHATYPE) -> windows_core::Result<()> {
        if out.is_null() || alpha.is_null() { return Err(E_POINTER.into()); }
        let data = self.data.lock().map_err(|_| E_UNEXPECTED)?.take().ok_or(E_UNEXPECTED)?;
        let size = cx.clamp(16, 1024) as usize;
        let name = PathBuf::from(format!("model.{}", self.ext));
        let (tx, rx) = mpsc::channel();
        let live = Live::new();
        std::thread::Builder::new().stack_size(64 << 20).spawn(move || {
            let _live = live;
            let img = std::panic::catch_unwind(move || {
                let l = shybka_core::load::load_bytes(&data, &name, false).ok()?;
                Some(shybka_core::raster::render(&l.parts, size))
            });
            let _ = tx.send(img.ok().flatten());
        }).map_err(|_| E_FAIL)?;
        // Надто складна модель не має тримати Провідник.
        let img = rx.recv_timeout(Duration::from_secs(20)).ok().flatten().ok_or(E_FAIL)?;
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: size as i32, biHeight: -(size as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            if bits.is_null() { return Err(E_FAIL.into()); }
            let dst = std::slice::from_raw_parts_mut(bits as *mut u8, size * size * 4);
            for (d, s) in dst.chunks_exact_mut(4).zip(img.chunks_exact(4)) {
                let m = |c: u8| (c as u32 * s[3] as u32 / 255) as u8;
                d.copy_from_slice(&[m(s[2]), m(s[1]), m(s[0]), s[3]]);
            }
            *out = bmp;
            *alpha = WTSAT_ARGB;
        }
        Ok(())
    }
}

#[implement(IClassFactory)]
struct Factory { ext: &'static str, _live: Live }
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(&self, outer: Ref<'_, IUnknown>, iid: *const GUID, obj: *mut *mut c_void) -> windows_core::Result<()> {
        if iid.is_null() || obj.is_null() { return Err(E_POINTER.into()); }
        unsafe { *obj = std::ptr::null_mut() };
        if !outer.is_null() { return Err(CLASS_E_NOAGGREGATION.into()); }
        let t: IThumbnailProvider = Thumb { ext: self.ext, data: Mutex::new(None), _live: Live::new() }.into();
        unsafe { t.query(iid, obj).ok() }
    }
    fn LockServer(&self, lock: BOOL) -> windows_core::Result<()> {
        if lock.as_bool() { LIVE.fetch_add(1, Ordering::SeqCst); } else { LIVE.fetch_sub(1, Ordering::SeqCst); }
        Ok(())
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(clsid: *const GUID, iid: *const GUID, obj: *mut *mut c_void) -> HRESULT {
    if clsid.is_null() || iid.is_null() || obj.is_null() { return E_POINTER; }
    *obj = std::ptr::null_mut();
    shybka_core::cad::DIR.get_or_init(own_dir);
    let Some(ext) = ext_of(&*clsid) else { return CLASS_E_CLASSNOTAVAILABLE };
    let f: IClassFactory = Factory { ext, _live: Live::new() }.into();
    f.query(iid, obj)
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT { if LIVE.load(Ordering::SeqCst) == 0 { S_OK } else { S_FALSE } }
