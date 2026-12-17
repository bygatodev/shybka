//! Запис моделей: STL, 3MF, OBJ і PLY. Розміри в міліметрах, як і під час читання.
use crate::load::{Part, DEFAULT_COLOR};
use crate::mesh::weld;
use glam::{Mat4, Vec3};
use std::collections::HashMap;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Формати, у які вміємо зберігати.
pub const FORMATS: [&str; 4] = ["stl", "3mf", "obj", "ply"];

/// Пише у тимчасовий файл поруч і лише потім підміняє ним потрібний: збій не зіпсує наявну модель.
pub fn save(path: &Path, parts: &[&Part], m: Mat4) -> io::Result<()> {
    let ext = crate::load::ext(path);
    let tmp = path.with_file_name(format!(".{}.{}.tmp", path.file_name().unwrap_or_default().to_string_lossy(), std::process::id()));
    let res = (|| {
        let mut w = BufWriter::with_capacity(1 << 20, std::fs::File::create(&tmp)?);
        match ext.as_str() {
            "stl" => stl(&mut w, parts, m)?,
            "3mf" => threemf(&mut w, parts, m)?,
            "obj" => obj(&mut w, parts, m)?,
            "ply" => ply(&mut w, parts, m)?,
            _ => return Err(io::Error::other("format")),
        }
        w.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if res.is_err() { let _ = std::fs::remove_file(&tmp); }
    res
}

/// Картинка PNG з прозорістю.
pub fn png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut o = io::Cursor::new(vec![]);
    image::write_buffer_with_format(&mut o, rgba, w, h, image::ExtendedColorType::Rgba8, image::ImageFormat::Png).ok()?;
    Some(o.into_inner())
}

/// Одне тіло, готове до запису: зшиті вершини на місці у світі, трикутники без вироджених, кольори граней.
struct Body { pos: Vec<[f32; 3]>, idx: Vec<u32>, col: Vec<[u8; 3]> }
fn body(p: &Part, m: Mat4) -> Body {
    let (pos, idx) = weld(p);
    let pos: Vec<[f32; 3]> = pos.into_iter().map(|v| m.transform_point3(v.into()).to_array()).collect();
    let painted = !p.vcol.is_empty() || p.tex.is_some();
    let at = |t: usize, k: usize| if p.idx.is_empty() { t * 3 + k } else { p.idx[t * 3 + k] as usize };
    let (mut keep, mut col) = (Vec::with_capacity(idx.len()), vec![]);
    for (t, f) in idx.chunks_exact(3).enumerate() {
        if f[0] == f[1] || f[1] == f[2] || f[0] == f[2] || f.iter().any(|i| pos[*i as usize].iter().any(|c| !c.is_finite())) { continue; }
        keep.extend_from_slice(f);
        if painted {
            let mut s = [0u32; 3];
            for k in 0..3 {
                let i = at(t, k);
                let c = match (&p.tex, p.uv.get(i), p.vcol.get(i)) {
                    (Some(x), Some(u), _) => x.at(u[0], u[1]),
                    (_, _, Some(c)) => [c[0], c[1], c[2]],
                    _ => p.color.unwrap_or(DEFAULT_COLOR),
                };
                for j in 0..3 { s[j] += c[j] as u32; }
            }
            col.push(s.map(|c| (c / 3) as u8));
        }
    }
    let pos = pos.into_iter().map(|v| if v.iter().all(|c| c.is_finite()) { v } else { [0.0; 3] }).collect();
    Body { pos, idx: keep, col }
}

fn stl(w: &mut impl Write, parts: &[&Part], m: Mat4) -> io::Result<()> {
    let b: Vec<Body> = parts.iter().map(|p| body(p.solid(), m)).collect();
    let n: usize = b.iter().map(|b| b.idx.len() / 3).sum();
    let mut head = [0u8; 80];
    head[..6].copy_from_slice(b"Shybka");
    w.write_all(&head)?;
    w.write_all(&u32::try_from(n).map_err(io::Error::other)?.to_le_bytes())?;
    for b in &b { for t in b.idx.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|i| Vec3::from(b.pos[i as usize]));
        let n = (v[1] - v[0]).as_dvec3().cross((v[2] - v[0]).as_dvec3()).normalize_or_zero().as_vec3();
        for c in [n, v[0], v[1], v[2]].iter().flat_map(|v| v.to_array()) { w.write_all(&c.to_le_bytes())?; }
        w.write_all(&[0, 0])?;
    } }
    Ok(())
}

fn esc(s: &str) -> String { s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
/// Відтінків, яких око не розрізнить, у палітру не пишемо.
fn rough(c: [u8; 3]) -> [u8; 3] { c.map(|c| c & 0xFC | c >> 6) }

fn threemf(w: &mut (impl Write + io::Seek), parts: &[&Part], m: Mat4) -> io::Result<()> {
    let mut z = zip::ZipWriter::new(w);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).compression_level(Some(3)).large_file(true);
    let small = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    z.start_file("[Content_Types].xml", small)?;
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#)?;
    z.start_file("_rels/.rels", small)?;
    z.write_all(br#"<?xml version="1.0" encoding="UTF-8"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#)?;
    z.start_file("3D/3dmodel.model", o)?;
    let mut x = BufWriter::with_capacity(1 << 18, &mut z);
    write!(x, r#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02"><metadata name="Application">Shybka</metadata><resources>"#)?;
    let mut id = 0;
    let mut items = vec![];
    for p in parts {
        let b = body(p, m);
        if b.idx.is_empty() { continue; }
        let (mut pal, mut at): (Vec<[u8; 3]>, HashMap<[u8; 3], usize>) = (vec![], HashMap::new());
        let mut paint = |c: [u8; 3]| *at.entry(c).or_insert_with(|| { pal.push(c); pal.len() - 1 });
        if let Some(c) = p.color { paint(c); }
        let col: Vec<usize> = b.col.iter().map(|c| paint(rough(*c))).collect();
        let group = (!pal.is_empty()).then(|| { id += 1; id });
        if let Some(g) = group {
            // Один колір - звичайний матеріал, його розуміють усі. Розфарбоване тіло - група кольорів.
            if col.is_empty() {
                write!(x, "<basematerials id=\"{g}\"><base name=\"{}\" displaycolor=\"#{}\"/></basematerials>", esc(&p.name), hex(pal[0]))?;
            } else {
                write!(x, "<m:colorgroup id=\"{g}\">")?;
                for c in &pal { write!(x, "<m:color color=\"#{}\"/>", hex(*c))?; }
                write!(x, "</m:colorgroup>")?;
            }
        }
        id += 1;
        items.push(id);
        write!(x, "<object id=\"{id}\" type=\"model\" name=\"{}\"", esc(&p.name))?;
        if let Some(g) = group { write!(x, " pid=\"{g}\" pindex=\"0\"")?; }
        write!(x, "><mesh><vertices>")?;
        for v in &b.pos {
            write!(x, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", v[0], v[1], v[2])?;
        }
        write!(x, "</vertices><triangles>")?;
        for (i, t) in b.idx.chunks_exact(3).enumerate() {
            write!(x, "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"", t[0], t[1], t[2])?;
            if let (Some(g), Some(c)) = (group, col.get(i)) { write!(x, " pid=\"{g}\" p1=\"{c}\"")?; }
            write!(x, "/>")?;
        }
        write!(x, "</triangles></mesh></object>")?;
    }
    write!(x, "</resources><build>")?;
    for i in items { write!(x, "<item objectid=\"{i}\"/>")?; }
    write!(x, "</build></model>")?;
    x.into_inner().map_err(|e| e.into_error())?;
    z.finish()?.flush()
}
fn hex(c: [u8; 3]) -> String { format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2]) }

/// Розфарбовані тіла: у кожного трикутника свої вершини, інакше кольори змішаються.
fn split(b: Body) -> (Vec<[f32; 3]>, Vec<u32>, Vec<[u8; 3]>) {
    if b.col.is_empty() { return (b.pos, b.idx, vec![]); }
    let pos = b.idx.iter().map(|i| b.pos[*i as usize]).collect::<Vec<_>>();
    let idx = (0..pos.len() as u32).collect();
    (pos, idx, b.col.iter().flat_map(|c| [*c; 3]).collect())
}

fn obj(w: &mut impl Write, parts: &[&Part], m: Mat4) -> io::Result<()> {
    writeln!(w, "# Shybka")?;
    let colored = parts.iter().any(|p| p.color.is_some() || !p.vcol.is_empty() || p.tex.is_some());
    let mut base = 1u64;
    for p in parts {
        let (pos, idx, col) = split(body(p, m));
        if idx.is_empty() { continue; }
        writeln!(w, "o {}", p.name.replace(['\r', '\n'], " "))?;
        for (i, v) in pos.iter().enumerate() {
            write!(w, "v {} {} {}", v[0], v[1], v[2])?;
            // Колір вершини - поширене розширення формату, окремий файл матеріалів не потрібен.
            if colored {
                let c = col.get(i).copied().or(p.color).unwrap_or(DEFAULT_COLOR).map(|c| c as f32 / 255.0);
                write!(w, " {:.4} {:.4} {:.4}", c[0], c[1], c[2])?;
            }
            writeln!(w)?;
        }
        for t in idx.chunks_exact(3) { writeln!(w, "f {} {} {}", t[0] as u64 + base, t[1] as u64 + base, t[2] as u64 + base)?; }
        base += pos.len() as u64;
    }
    Ok(())
}

fn ply(w: &mut impl Write, parts: &[&Part], m: Mat4) -> io::Result<()> {
    let colored = parts.iter().any(|p| p.color.is_some() || !p.vcol.is_empty() || p.tex.is_some());
    let b: Vec<_> = parts.iter().map(|p| (p.color.unwrap_or(DEFAULT_COLOR), split(body(p, m)))).collect();
    let (nv, nf) = (b.iter().map(|b| b.1 .0.len()).sum::<usize>(), b.iter().map(|b| b.1 .1.len() / 3).sum::<usize>());
    writeln!(w, "ply\nformat binary_little_endian 1.0\ncomment Shybka\nelement vertex {nv}\nproperty float x\nproperty float y\nproperty float z")?;
    if colored { writeln!(w, "property uchar red\nproperty uchar green\nproperty uchar blue")?; }
    writeln!(w, "element face {nf}\nproperty list uchar int vertex_indices\nend_header")?;
    for (c, (pos, _, col)) in &b { for (i, v) in pos.iter().enumerate() {
        for x in v { w.write_all(&x.to_le_bytes())?; }
        if colored { w.write_all(col.get(i).unwrap_or(c))?; }
    } }
    let mut base = 0u32;
    for (_, (pos, idx, _)) in &b {
        for t in idx.chunks_exact(3) {
            w.write_all(&[3])?;
            for i in t { w.write_all(&((i + base) as i32).to_le_bytes())?; }
        }
        base += pos.len() as u32;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{load, mesh};
    fn cube(name: &str, at: f32, color: Option<[u8; 3]>) -> Part {
        let pos = (0..8).map(|i| [i & 1, i >> 1 & 1, i >> 2].map(|c| c as f32 * 10.0 + at)).collect();
        let q = [[0u32, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        Part { name: name.into(), color, pos, idx: q.iter().flat_map(|f| [f[0], f[1], f[2], f[0], f[2], f[3]]).collect(), ..Default::default() }
    }
    /// Збережене й прочитане знову має бути тим самим тілом: об'єм, замкненість, кольори, назви.
    #[test]
    fn round_trip() {
        let red = cube("Кришка <1> & \"2\"", 0.0, Some([200, 30, 30]));
        let painted = load::colorize(cube("Плата", 30.0, None), (0..12).map(|i| if i < 6 { [20, 120, 240] } else { [252, 252, 0] }).collect());
        for e in FORMATS {
            let f = std::env::temp_dir().join(format!("shybka-експорт-{}.{e}", std::process::id()));
            save(&f, &[&red, &painted], Mat4::IDENTITY).unwrap();
            let l = load::load(&f).unwrap();
            let _ = std::fs::remove_file(&f);
            let a: Vec<_> = l.parts.iter().map(mesh::analyze).collect();
            let vol: f64 = a.iter().map(|a| a.stats.volume).sum();
            assert!((vol - 2000.0).abs() < 0.01, "{e}: {vol}");
            assert!(a.iter().all(|a| a.stats.open_edges == 0), "{e}");
            if e == "3mf" {
                assert_eq!(l.parts.len(), 2);
                assert_eq!((l.parts[0].name.as_str(), l.parts[0].color), ("Кришка <1> & \"2\"", Some([200, 30, 30])));
                assert!(l.parts[1].vcol.iter().any(|c| c[2] > 230) && l.parts[1].vcol.iter().any(|c| c[0] > 245));
            }
            if e != "stl" { assert!(l.parts.iter().any(|p| !p.vcol.is_empty()), "{e}"); }
        }
    }
    #[test]
    fn turned_and_sound() {
        let c = cube("x", 0.0, None);
        let f = std::env::temp_dir().join(format!("shybka-поворот-{}.stl", std::process::id()));
        save(&f, &[&c], Mat4::from_rotation_x(std::f32::consts::FRAC_PI_2)).unwrap();
        let b = mesh::bounds(&load::load(&f).unwrap().parts[0]);
        let _ = std::fs::remove_file(&f);
        assert!((b.0 - Vec3::new(0.0, -10.0, 0.0)).length() < 1e-4 && (b.1 - Vec3::new(10.0, 0.0, 10.0)).length() < 1e-4);
        // Невдалий запис не лишає сміття й не чіпає наявний файл.
        assert!(save(&std::env::temp_dir().join("немає-теки/x.stl"), &[&c], Mat4::IDENTITY).is_err());
    }
}
