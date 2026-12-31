//! Формати 3D-графіки через Assimp.
use crate::load::{allowed, beside, Part, Texture, MAX_TRIS};
use glam::{Mat4, Vec3};
use std::ffi::{c_char, c_void, CStr, CString};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

type Cb = unsafe extern "C" fn(*mut c_void, *const c_char, *const f32, *const f32, usize, *const u32, usize, *const f32, *const f32, *const f32, i32);
type OkCb = unsafe extern "C" fn(*mut c_void, *const c_char) -> i32;
type TexCb = unsafe extern "C" fn(*mut c_void, i32, *const c_char, *const u8, usize, u32, u32);
/// Що збирається за час обходу сцени.
struct Out<'a> { parts: Vec<Part>, tex: HashMap<i32, Option<Arc<Texture>>>, path: Option<&'a Path> }
extern "C" {
    fn shybka_import(path: *const c_char, data: *const u8, len: usize, hint: *const c_char, ctx: *mut c_void, cb: Cb, tcb: TexCb, ok: OkCb, limit: usize, unit: *mut f64, err: *mut c_char, cap: usize) -> i32;
}

unsafe extern "C" fn take(ctx: *mut c_void, name: *const c_char, m: *const f32, pos: *const f32, nv: usize, idx: *const u32, ni: usize, rgb: *const f32, vcol: *const f32, uv: *const f32, tex: i32) {
    let out = &mut *(ctx as *mut Out);
    let tex = out.tex.get(&tex).cloned().flatten().filter(|_| !uv.is_null());
    let m = Mat4::from_cols_slice(std::slice::from_raw_parts(m, 16));
    let to8 = |c: f32| (c.clamp(0.0, 1.0) * 255.0) as u8;
    let pos: Vec<[f32; 3]> = std::slice::from_raw_parts(pos, nv * 3).chunks_exact(3).map(|p| m.transform_point3(Vec3::from_slice(p)).to_array()).collect();
    let mut idx = std::slice::from_raw_parts(idx, ni).to_vec();
    if m.determinant() < 0.0 { idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2)); }
    out.parts.push(Part {
        name: CStr::from_ptr(name).to_string_lossy().into_owned(),
        color: (!rgb.is_null()).then(|| { let c = std::slice::from_raw_parts(rgb, 3); [to8(c[0]), to8(c[1]), to8(c[2])] }),
        hidden: false,
        pos, idx,
        uv: if tex.is_some() { std::slice::from_raw_parts(uv, nv * 2).chunks_exact(2).map(|c| [c[0], c[1]]).collect() } else { vec![] },
        tex,
        vcol: if vcol.is_null() { vec![] } else { std::slice::from_raw_parts(vcol, nv * 4).chunks_exact(4).map(|c| [to8(c[0]), to8(c[1]), to8(c[2]), 255]).collect() }, ..Default::default() });
}

/// Чи дати Assimp відкрити файл: сама модель або те, на що вона посилається.
unsafe extern "C" fn may(ctx: *mut c_void, path: *const c_char) -> i32 {
    let out = &*(ctx as *const Out);
    out.path.is_some_and(|m| allowed(m, Path::new(&*CStr::from_ptr(path).to_string_lossy()))) as i32
}
unsafe extern "C" fn take_tex(ctx: *mut c_void, id: i32, path: *const c_char, data: *const u8, len: usize, w: u32, h: u32) {
    let out = &mut *(ctx as *mut Out);
    let t = if data.is_null() {
        out.path.and_then(|m| beside(m, &CStr::from_ptr(path).to_string_lossy())).and_then(|b| Texture::decode(&b))
    } else if h == 0 { Texture::decode(std::slice::from_raw_parts(data, len)) } else {
        let mut px = std::slice::from_raw_parts(data, len).to_vec();
        px.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
        Some(Arc::new(Texture { w, h, px }))
    };
    out.tex.insert(id, t);
}

pub fn load(data: &[u8], path: Option<&Path>, ext: &str) -> Result<Vec<Part>, String> {
    let hint = CString::new(ext).unwrap_or_default();
    // Шлях потрібен форматам, що посилаються на сусідні файли.
    let cpath = path.and_then(|p| CString::new(p.to_string_lossy().as_bytes()).ok());
    let mut out = Out { parts: vec![], tex: HashMap::new(), path };
    let (mut unit, mut err) = (0f64, [0 as c_char; 512]);
    let ok = unsafe {
        shybka_import(cpath.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()), data.as_ptr(), data.len(), hint.as_ptr(), &mut out as *mut _ as *mut c_void, take, take_tex, may, MAX_TRIS, &mut unit, err.as_mut_ptr(), err.len())
    };
    if ok == 0 {
        let e = unsafe { CStr::from_ptr(err.as_ptr()) }.to_string_lossy().into_owned();
        return Err(format!("Не вдалося розібрати файл: {e}"));
    }
    let mut parts = out.parts;
    // Assimp віддає сцену з віссю Y вгору; переводимо в Z вгору та міліметри.
    let k = match ext {
        "fbx" => if unit > 0.0 { unit as f32 * 10.0 } else { 10.0 },
        "dae" | "blend" | "ifc" | "glb" | "gltf" => 1000.0,
        _ => 1.0,
    };
    let z_up = matches!(ext, "dxf" | "blend");
    for p in &mut parts {
        for v in &mut p.pos { *v = if z_up { [v[0] * k, v[1] * k, v[2] * k] } else { [v[0] * k, -v[2] * k, v[1] * k] }; }
    }
    Ok(parts)
}
