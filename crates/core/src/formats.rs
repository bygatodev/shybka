//! Перелік форматів - єдине місце, де їх додають. Його ж використовують інсталятор і прев'ю.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reader { Own, Cad, Assimp }
use Reader::*;

/// Група для діалогу відкриття, читач і розширення.
pub const GROUPS: &[(&str, Reader, &[&str])] = &[
    ("3D-друк і сітки", Own, &["stl", "3mf", "obj", "ply", "off", "amf", "glb", "gltf"]),
    ("CAD", Cad, &["step", "stp", "p21", "iges", "igs", "fcstd", "3dm", "f3d", "f3z", "sldprt", "sldasm", "ipt", "catpart", "prt", "par", "psm", "ad_prt", "pvz", "eprt", "sat", "sab", "smt", "smb", "x_t", "xmt_txt", "ics", "usd", "usda", "usdc", "usdz"]),
    ("3D-графіка", Assimp, &["fbx", "dae", "3ds", "blend", "lwo", "lws", "ase", "x", "x3d", "wrl", "ac", "b3d", "cob", "ms3d", "md2", "md3", "md5mesh", "mdl", "smd", "nff", "iqm", "irrmesh", "ogex", "xgl", "zgl", "pmx", "ifc", "dxf", "ndo", "sib", "hmp", "ter", "q3o", "q3s"]),
];

pub fn reader(ext: &str) -> Option<Reader> { GROUPS.iter().find(|g| g.2.contains(&ext)).map(|g| g.1) }
/// Типи, додані після 0.9.9. Нові дописувати в кінець: номер у `all()` - це номер обробника прев'ю у Windows,
/// і в уже встановлених програм він не повинен змінитися.
const LATER: &[&str] = &["f3z", "sldasm", "x_t", "xmt_txt"];
/// `.ics` - це ще й календар, і трапляється він набагато частіше за IronCAD. Відкриваємо, лише коли файл дали самі:
/// без прев'ю, реєстрації в системі та гортання теки.
const QUIET: &str = "ics";
/// Усі типи, які реєструємо в системі.
pub fn all() -> impl Iterator<Item = &'static str> {
    GROUPS.iter().flat_map(|g| g.2.iter().copied()).filter(|e| !LATER.contains(e) && *e != QUIET).chain(LATER.iter().copied())
}

#[test]
fn numbers_stay() {
    let v: Vec<_> = all().collect();
    assert_eq!((v[0], v[8], v[32], v[33], v[66]), ("stl", "step", "usdz", "fbx", "q3s"));
    assert!(LATER.iter().all(|e| reader(e).is_some()) && v.len() == GROUPS.iter().map(|g| g.2.len()).sum::<usize>() - 1);
}
