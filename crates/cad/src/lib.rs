//! Межа бібліотеки: одна функція C, щоб програма й прев'ю могли вантажити її за потреби.
mod read;
use shybka_core::cad::Entry;
use std::ffi::c_void;

/// Типи параметрів описано в `shybka_core::cad`. Повертає кількість пропущених граней або -1.
#[no_mangle]
pub unsafe extern "C" fn shybka_cad_load(data: *const u8, len: usize, ext: *const u8, ext_len: usize, stem: *const u8, stem_len: usize, ctx: *mut c_void, part: shybka_core::cad::PartCb, fail: shybka_core::cad::FailCb) -> i64 {
    let s = |p, n| String::from_utf8_lossy(std::slice::from_raw_parts(p, n)).into_owned();
    let (ext, stem) = (s(ext, ext_len), s(stem, stem_len));
    let data = std::slice::from_raw_parts(data, len);
    let res = std::panic::catch_unwind(|| read::load(data, &ext, &stem)).unwrap_or_else(|_| Err("Файл пошкоджений або має невідому будову".into()));
    match res {
        Ok(l) => {
            for p in &l.parts {
                let c = p.color.map_or(0, |c| 0xff00_0000 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
                part(ctx, p.name.as_ptr(), p.name.len(), c, p.hidden as u8, p.pos.as_ptr(), p.pos.len(), p.idx.as_ptr(), p.idx.len(), p.vcol.as_ptr(), p.vcol.len());
            }
            l.skipped as i64
        }
        Err(e) => { fail(ctx, e.as_ptr(), e.len()); -1 }
    }
}
const _: Entry = shybka_cad_load;
