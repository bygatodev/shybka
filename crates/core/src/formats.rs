//! Перелік форматів - єдине місце, де їх додають. Його ж використовують інсталятор і прев'ю.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reader { Own, Cad, Assimp }
use Reader::*;

/// Група для діалогу відкриття, читач і розширення.
pub const GROUPS: &[(&str, Reader, &[&str])] = &[
    ("3D-друк і сітки", Own, &["stl", "3mf", "obj", "ply", "off", "amf", "glb", "gltf"]),
    ("CAD", Cad, &["step", "stp", "p21", "iges", "igs", "fcstd", "3dm", "f3d", "sldprt", "ipt", "catpart", "prt", "par", "psm", "ad_prt", "pvz", "eprt", "sat", "sab", "smt", "smb", "usd", "usda", "usdc", "usdz"]),
    ("3D-графіка", Assimp, &["fbx", "dae", "3ds", "blend", "lwo", "lws", "ase", "x", "x3d", "wrl", "ac", "b3d", "cob", "ms3d", "md2", "md3", "md5mesh", "mdl", "smd", "nff", "iqm", "irrmesh", "ogex", "xgl", "zgl", "pmx", "ifc", "dxf", "ndo", "sib", "hmp", "ter", "q3o", "q3s"]),
];

pub fn reader(ext: &str) -> Option<Reader> { GROUPS.iter().find(|g| g.2.contains(&ext)).map(|g| g.1) }
pub fn all() -> impl Iterator<Item = &'static str> { GROUPS.iter().flat_map(|g| g.2.iter().copied()) }
