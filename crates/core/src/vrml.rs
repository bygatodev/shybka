//! VRML 1.0 і 2.0 (.wrl): сітки, прості тіла, перетворення та кольори матеріалів.
use crate::load::{polygon, Part};
use glam::{Mat4, Quat, Vec3};
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Default, Debug)]
struct Node { kind: String, nums: HashMap<String, Vec<f32>>, kids: Vec<(String, Rc<Node>)> }
impl Node {
    fn n(&self, k: &str) -> &[f32] { self.nums.get(k).map_or(&[], |v| v) }
    fn v3(&self, k: &str, d: Vec3) -> Vec3 { let n = self.n(k); if n.len() >= 3 { Vec3::from_slice(n) } else { d } }
    fn f(&self, k: &str, d: f32) -> f32 { self.n(k).first().copied().unwrap_or(d) }
    fn kid(&self, k: &str) -> Option<&Rc<Node>> { self.kids.iter().find(|c| c.0 == k).map(|c| &c.1) }
    fn rot(&self, k: &str) -> Quat { let n = self.n(k); if n.len() < 4 { return Quat::IDENTITY; } let a = Vec3::from_slice(n).normalize_or_zero(); if a == Vec3::ZERO { Quat::IDENTITY } else { Quat::from_axis_angle(a, n[3]) } }
}

struct P<'a> { b: &'a [u8], i: usize, defs: HashMap<String, Rc<Node>> }
impl<'a> P<'a> {
    fn peek(&mut self) -> Option<&'a [u8]> { let i = self.i; let t = self.next(); self.i = i; t }
    fn next(&mut self) -> Option<&'a [u8]> {
        let b = self.b;
        loop {
            while self.i < b.len() && (b[self.i] <= b' ' || b[self.i] == b',') { self.i += 1; }
            if b.get(self.i) != Some(&b'#') { break; }
            self.i += memchr::memchr(b'\n', &b[self.i..])?;
        }
        let s = self.i;
        match *b.get(s)? {
            b'{' | b'}' | b'[' | b']' => self.i += 1,
            b'"' => {
                self.i += 1;
                while self.i < b.len() && b[self.i] != b'"' { self.i += if b[self.i] == b'\\' { 2 } else { 1 }; }
                self.i = (self.i + 1).min(b.len());
            }
            _ => while self.i < b.len() && b[self.i] > b' ' && !b"{}[],#\"".contains(&b[self.i]) { self.i += 1; },
        }
        Some(&b[s..self.i])
    }
    fn skip_block(&mut self) {
        let mut d = 0i32;
        while let Some(t) = self.next() { match t { b"{" | b"[" => d += 1, b"}" | b"]" => { d -= 1; if d <= 0 { return } } _ => {} } }
    }
    /// Вузол, чия назва вже прочитана.
    fn node(&mut self, first: &[u8], depth: u32) -> Option<Rc<Node>> {
        // Перевірка на вході: ланцюг «DEF a DEF b …» теж вкладеність і може вичерпати стек.
        if depth > 200 { return None; }
        let s = |t: &[u8]| String::from_utf8_lossy(t).into_owned();
        match first {
            b"USE" => { let n = s(self.next()?); return self.defs.get(&n).cloned(); }
            b"DEF" => {
                let n = s(self.next()?);
                let k = self.next()?;
                let r = self.node(k, depth + 1)?;
                self.defs.insert(n, r.clone());
                return Some(r);
            }
            b"PROTO" | b"EXTERNPROTO" => { self.next(); self.skip_block(); self.skip_block(); return None; }
            b"ROUTE" => { for _ in 0..3 { self.next(); } return None; }
            _ => {}
        }
        if self.peek() != Some(b"{") { return None; }
        self.next();
        let mut out = Node { kind: s(first), ..Default::default() };
        loop {
            let f = self.next()?;
            if f == b"}" { break; }
            if matches!(f, b"DEF" | b"USE" | b"ROUTE" | b"PROTO" | b"EXTERNPROTO") || self.peek() == Some(b"{") {
                if let Some(n) = self.node(f, depth + 1) { out.kids.push((String::new(), n)); }
                continue;
            }
            let name = s(f);
            let mut nums = vec![];
            let mut list = false;
            loop {
                let Some(t) = self.peek() else { return Some(Rc::new(out)) };
                match t {
                    b"[" if !list && nums.is_empty() => { self.next(); list = true; }
                    b"]" => { self.next(); break; }
                    b"}" => break,
                    _ => {
                        if let Ok(v) = fast_float2::parse::<f32, _>(t) { self.next(); nums.push(v); continue; }
                        if !list && !nums.is_empty() { break; }
                        self.next();
                        match t {
                            b"TRUE" => nums.push(1.0),
                            b"FALSE" => nums.push(0.0),
                            b"IS" => { self.next(); }
                            _ if t[0] == b'"' || t == b"NULL" => {}
                            _ => if let Some(n) = self.node(t, depth + 1) { out.kids.push((name.clone(), n)); },
                        }
                        if !list { break; }
                    }
                }
            }
            if !nums.is_empty() { out.nums.insert(name, nums); }
        }
        Some(Rc::new(out))
    }
}

/// Стан VRML 1.0: останні координати й матеріал діють на наступні фігури.
#[derive(Clone, Default)]
struct State { steps: Rc<std::cell::Cell<u32>>, tris: Rc<std::cell::Cell<usize>>, m: Mat4, pts: Option<Rc<Node>>, color: Option<[u8; 3]> }

fn rgb(v: &[f32]) -> Option<[u8; 3]> { (v.len() >= 3).then(|| [v[0], v[1], v[2]].map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8)) }

fn emit(out: &mut Vec<Part>, st: &State, pos: Vec<Vec3>, idx: Vec<u32>, col: Vec<[u8; 3]>) {
    st.tris.set(st.tris.get() + idx.len() / 3);
    let pos = pos.iter().map(|p| { let p = st.m.transform_point3(*p); [p.x, -p.z, p.y] }).collect();
    let p = Part { name: String::new(), color: st.color, hidden: false, pos, idx, ..Default::default() };
    out.push(if col.is_empty() { p } else { crate::load::colorize(p, col) });
}

fn shape(n: &Node, st: &State, out: &mut Vec<Part>) {
    let lathe = |prof: &[(f32, f32)]| {
        let (k, mut pos, mut idx) = (32u32, vec![], vec![]);
        for (r, y) in prof { for i in 0..k { let a = std::f32::consts::TAU * i as f32 / k as f32; pos.push(Vec3::new(r * a.sin(), *y, r * a.cos())); } }
        for j in 0..prof.len() as u32 - 1 { for i in 0..k { let (a, b, l) = (j * k, j * k + k, (i + 1) % k); idx.extend([a + i, a + l, b + l, a + i, b + l, b + i]); } }
        (pos, idx)
    };
    match n.kind.as_str() {
        "IndexedFaceSet" => {
            let Some(c) = n.kid("coord").or(st.pts.as_ref()) else { return };
            let pos: Vec<Vec3> = c.n("point").chunks_exact(3).map(Vec3::from_slice).collect();
            let cols: Vec<[u8; 3]> = n.kid("color").map(|c| c.n("color").chunks_exact(3).filter_map(rgb).collect()).unwrap_or_default();
            let per_face = n.f("colorPerVertex", 1.0) == 0.0;
            let ci = n.n("colorIndex");
            let cw = n.f("ccw", 1.0) == 0.0;
            let (mut idx, mut col, mut poly, mut face, mut corner) = (vec![], vec![], vec![], 0usize, 0usize);
            for v in n.n("coordIndex").iter().chain(&[-1.0]) {
                if *v >= 0.0 { poly.push(*v as u32); continue; }
                polygon(poly.len(), |k| pos.get(poly[k] as usize).copied().unwrap_or(Vec3::NAN), |t| {
                    let [a, b, c] = t.map(|k| poly[k]);
                    idx.extend(if cw { [a, c, b] } else { [a, b, c] });
                    if !cols.is_empty() {
                        let i = if per_face { ci.get(face).map_or(face, |c| *c as usize) } else { ci.get(corner + t[0]).map_or(a as usize, |c| *c as usize) };
                        col.push(cols.get(i).copied().unwrap_or(cols[0]));
                    }
                });
                corner += poly.len() + 1;
                if !poly.is_empty() { face += 1; }
                poly.clear();
            }
            emit(out, st, pos, idx, col);
        }
        "Box" | "Cube" => {
            let s = if n.kind == "Box" { n.v3("size", Vec3::splat(2.0)) } else { Vec3::new(n.f("width", 2.0), n.f("height", 2.0), n.f("depth", 2.0)) } * 0.5;
            let pos = (0..8).map(|i| s * Vec3::new(if i & 1 > 0 { 1.0 } else { -1.0 }, if i & 2 > 0 { 1.0 } else { -1.0 }, if i & 4 > 0 { 1.0 } else { -1.0 })).collect();
            emit(out, st, pos, vec![0, 2, 1, 1, 2, 3, 4, 5, 6, 5, 7, 6, 0, 1, 4, 1, 5, 4, 2, 6, 3, 3, 6, 7, 0, 4, 2, 2, 4, 6, 1, 3, 5, 3, 7, 5], vec![]);
        }
        "Cylinder" => { let (r, h) = (n.f("radius", 1.0), n.f("height", 2.0) * 0.5); let (p, i) = lathe(&[(0.0, -h), (r, -h), (r, h), (0.0, h)]); emit(out, st, p, i, vec![]); }
        "Cone" => { let (r, h) = (n.f("bottomRadius", 1.0), n.f("height", 2.0) * 0.5); let (p, i) = lathe(&[(0.0, -h), (r, -h), (0.0, h)]); emit(out, st, p, i, vec![]); }
        "Sphere" => { let r = n.f("radius", 1.0); let prof: Vec<_> = (0..=16).map(|i| { let a = std::f32::consts::PI * (i as f32 / 16.0 - 0.5); (r * a.cos(), r * a.sin()) }).collect(); let (p, i) = lathe(&prof); emit(out, st, p, i, vec![]); }
        _ => {}
    }
}

fn walk(n: &Rc<Node>, st: &mut State, out: &mut Vec<Part>, depth: u32) {
    // Той самий вузол можна вставляти багато разів, тож обхід порожніх груп не мав би кінця.
    st.steps.set(st.steps.get() + 1);
    if depth > 200 || out.len() > 20_000 || st.steps.get() > 1_000_000 || st.tris.get() > crate::load::MAX_TRIS { return; }
    match n.kind.as_str() {
        "Transform" => {
            let (c, so) = (n.v3("center", Vec3::ZERO), n.rot("scaleOrientation"));
            let m = Mat4::from_translation(n.v3("translation", Vec3::ZERO) + c) * Mat4::from_quat(n.rot("rotation")) * Mat4::from_quat(so)
                * Mat4::from_scale(n.v3("scale", n.v3("scaleFactor", Vec3::ONE))) * Mat4::from_quat(so.inverse()) * Mat4::from_translation(-c);
            if n.kids.is_empty() { st.m *= m; return; }
            let mut s = State { m: st.m * m, ..st.clone() };
            for (_, k) in &n.kids { walk(k, &mut s, out, depth + 1); }
        }
        "Translation" => st.m *= Mat4::from_translation(n.v3("translation", Vec3::ZERO)),
        "Rotation" => st.m *= Mat4::from_quat(n.rot("rotation")),
        "Scale" => st.m *= Mat4::from_scale(n.v3("scaleFactor", Vec3::ONE)),
        "MatrixTransform" => if n.n("matrix").len() == 16 { st.m *= Mat4::from_cols_slice(n.n("matrix")) },
        "Coordinate3" => st.pts = Some(n.clone()),
        "Material" => st.color = rgb(n.n("diffuseColor")).or(st.color),
        "Shape" => {
            let mut s = st.clone();
            if let Some(m) = n.kid("appearance").and_then(|a| a.kid("material")) { s.color = rgb(m.n("diffuseColor")); }
            if let Some(g) = n.kid("geometry") { shape(g, &s, out); }
        }
        // Показуємо найдетальніший рівень.
        "LOD" | "Switch" => { let i = if n.kind == "LOD" { 0 } else { n.f("whichChoice", -1.0) as i64 }; if let Some((_, k)) = usize::try_from(i).ok().and_then(|i| n.kids.get(i)) { walk(k, &mut st.clone(), out, depth + 1); } }
        "Separator" | "Group" | "Anchor" | "Collision" | "Billboard" | "TransformSeparator" => {
            let mut s = st.clone();
            for (_, k) in &n.kids { walk(k, &mut s, out, depth + 1); }
        }
        _ => shape(n, st, out),
    }
}

pub fn load(data: &[u8]) -> Result<Vec<Part>, String> {
    if !data.starts_with(b"#VRML") { return Err("Це не текстовий файл VRML".into()); }
    let mut p = P { b: data, i: 0, defs: HashMap::new() };
    let mut st = State { m: Mat4::IDENTITY, ..Default::default() };
    let mut out = vec![];
    while let Some(t) = p.next() { if let Some(n) = p.node(t, 0) { walk(&n, &mut st, &mut out, 0); } }
    Ok(out)
}

#[cfg(test)]
mod tests {
    #[test]
    fn hostile_nesting_ends() {
        let mut t = String::from("#VRML V2.0 utf8\nDEF n0 Group { children [] }\n");
        for i in 1..40 { t += &format!("DEF n{i} Group {{ children [ {} ] }}\n", format!("USE n{} ", i - 1).repeat(10)); }
        t += "Shape { geometry Box {} }\n";
        super::load(t.as_bytes()).unwrap();
        super::load(format!("#VRML V2.0 utf8\n{}", "DEF a ".repeat(2_000_000)).as_bytes()).unwrap();
        assert_eq!(super::load(b"#VRML V2.0 utf8\nDEF a Shape { geometry Box {} } USE a").unwrap().len(), 2);
    }
}
