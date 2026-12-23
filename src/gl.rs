//! Малювання. На диску й у пам'яті відеокарти лише координати: нормаль кожної грані рахує шейдер.
use std::collections::HashMap;
use std::time::Instant;
use std::sync::Arc;
use shybka_core::mesh::{Chunk, Lod};
use shybka_core::load::{is_dark, shown, Part, Role, Texture, DEFAULT_COLOR};
use eframe::glow::{self, HasContext};
use glam::{Mat4, Vec3, Vec4};

const VS: &str = r#"in vec3 p; in vec4 c; in vec2 t;
uniform mat4 model, view, proj; out vec3 w, v; out vec3 col; out vec2 uv; out float slot;
void main(){ uv=t; slot=c.a*255.; vec4 a=model*vec4(p,1); w=a.xyz; vec4 b=view*a; v=b.xyz; col=c.rgb; gl_Position=proj*b; }"#;
const FS: &str = r#"in vec3 w, v; in vec3 col; in vec2 uv; in float slot; out vec4 o; uniform sampler2D tex; uniform bool textured, masked, rest; uniform int hide;
uniform vec4 color, cut; uniform vec3 up; uniform bool vc, sect, flatc, ortho;
void main(){
  if(sect && dot(w,cut.xyz)>cut.w) discard;
  // Філамент розфарбованої деталі: спершу малюємо видимі, а з rest - лише сховані, майже прозорими.
  if(masked){ int n=int(slot+.5); bool h=n>0 && n<=32 && ((hide>>(n-1))&1)==1; if(h!=rest) discard; }
  if(flatc){ o=color; return; }
  vec3 n=normalize(cross(dFdx(v),dFdy(v)));
  if(any(isnan(n))) n=vec3(0,0,1);
  vec3 e=ortho?vec3(0,0,1):normalize(-v);
  float k=0.36+0.40*max(dot(n,normalize(vec3(-.35,.55,.75))),0.)+0.14*max(dot(n,normalize(vec3(.7,-.1,.5))),0.)+0.20*(dot(n,up)*.5+.5);
  k+=0.10*pow(max(dot(n,normalize(e+vec3(-.35,.55,.75))),0.),24.);
  vec3 c=textured?texture(tex,uv).rgb:vc?col:color.rgb;
  // Полиск темного пластику: множення на світло чорного не освітлює, тож форму показує відбите.
  float d=1.-smoothstep(.06,.34,max(c.r,max(c.g,c.b)));
  float s=.075*max(dot(n,normalize(vec3(-.35,.55,.75))),0.)+.02*max(dot(n,normalize(vec3(.7,-.1,.5))),0.)+.09*pow(1.-max(dot(n,e),0.),3.);
  o=vec4(c*k+d*s,color.a);
}"#;
const GRID_VS: &str = r#"uniform mat4 view, proj; uniform vec4 at; out vec2 q;
void main(){ vec2 c=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.; q=c*at.w+at.xy; gl_Position=proj*view*vec4(q,at.z,1); }"#;
const GRID_FS: &str = r#"in vec2 q; out vec4 o; uniform vec3 minor, major; uniform float unit, dim; uniform vec4 at;
float g(vec2 p){ vec2 f=fwidth(p); vec2 a=abs(fract(p-.5)-.5)/max(f,1e-6); float d=max(f.x,f.y);
  return (1.-min(min(a.x,a.y),1.))*(1.-smoothstep(.15,.5,d)); }
void main(){ float a=g(q/unit), b=g(q/(unit*10.)); float fade=1.-smoothstep(.25,1.,length(q-at.xy)/at.w);
  o=vec4(mix(minor,major,b),max(a*.8,b)*fade*dim); if(o.a<.004) discard; }"#;

/// Площина зрізу: чотирикутник навколо `c` з осями `a` та `b`.
const CAP_VS: &str = r#"uniform mat4 view, proj; uniform vec3 c, a, b;
void main(){ vec2 q=vec2(gl_VertexID&1,gl_VertexID>>1)*2.-1.; gl_Position=proj*view*vec4(c+a*q.x+b*q.y,1); }"#;
const CAP_FS: &str = "out vec4 o; uniform vec3 color; void main(){ o=vec4(color,1); }";
const SH_VS: &str = r#"in vec3 p; uniform mat4 model; uniform vec4 at; uniform vec2 zr;
void main(){ vec4 a=model*vec4(p,1); gl_Position=vec4((a.xy-at.xy)/at.w,clamp((a.z-zr.x)/zr.y,0.,1.)*1.98-.99,1); }"#;
const SH_FS: &str = r#"out vec4 o; void main(){ o=vec4(mix(1.,.45,gl_FragCoord.z)); }"#;
/// Розмиття силуету: виконується один раз, а не в кожному кадрі.
const BLUR_VS: &str = "out vec2 u; void main(){ u=vec2(gl_VertexID&1,gl_VertexID>>1); gl_Position=vec4(u*2.-1.,0,1); }";
const BLUR_FS: &str = r#"in vec2 u; out vec4 o; uniform sampler2D tex;
void main(){ float s=0.,t=0.;
  for(int i=0;i<32;i++){ float r=sqrt((float(i)+.5)/32.), a=float(i)*2.39996; float k=exp(-2.*r*r);
    s+=k*textureLod(tex,u+vec2(cos(a),sin(a))*r*.06,3.).r; t+=k; }
  o=vec4(s/t); }"#;
const SHADOW_FS: &str = r#"in vec2 q; out vec4 o; uniform sampler2D tex; uniform vec4 at;
void main(){ float a=texture(tex,(q-at.xy)/at.w*.5+.5).r*.62; if(a<.004) discard; o=vec4(0,0,0,a); }"#;
/// Перехід від полегшеного кадру до повного.
const FADE_FS: &str = "in vec2 u; out vec4 o; uniform sampler2D tex; uniform float a; void main(){ o=vec4(texture(tex,u).rgb,a); }";
/// Згладжування країв готового кадру одним проходом: для руху, коли багаторазові вибірки вимкнено. `px` - розмір пікселя кадру.
const SOFT_FS: &str = "in vec2 u; out vec4 o; uniform sampler2D tex; uniform vec2 px;
float lum(vec3 c){ return dot(c,vec3(.299,.587,.114)); }
void main(){
  vec3 m=texture(tex,u).rgb;
  float a=lum(texture(tex,u+vec2(-1.,-1.)*px).rgb), b=lum(texture(tex,u+vec2(1.,-1.)*px).rgb), c=lum(texture(tex,u+vec2(-1.,1.)*px).rgb), d=lum(texture(tex,u+vec2(1.,1.)*px).rgb), e=lum(m);
  float lo=min(e,min(min(a,b),min(c,d))), hi=max(e,max(max(a,b),max(c,d)));
  if(hi-lo<max(.04,hi*.1)){ o=vec4(m,1.); return; }
  vec2 v=vec2((c+d)-(a+b),(a+c)-(b+d));
  float k=1./(min(abs(v.x),abs(v.y))+max((a+b+c+d)*.03125,.0078));
  v=clamp(v*k,-6.,6.)*px;
  vec3 p=.5*(texture(tex,u-v/6.).rgb+texture(tex,u+v/6.).rgb);
  vec3 q=p*.5+.25*(texture(tex,u-v*.5).rgb+texture(tex,u+v*.5).rgb);
  float l=lum(q);
  o=vec4(l<lo||l>hi?p:q,1.);
}";
const FADE_MS: f32 = 120.0;
const SH_SIZE: i32 = 512;
/// Ребра на чорних деталях.
const LIGHT_EDGE: [f32; 3] = [0.43, 0.43, 0.44];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mode { Edges, Faces, Wire, Xray }

/// Підсвічені грані лінійки: під курсором і вибрані.
pub struct Marks { pub id: u64, pub hover: Vec<[f32; 3]>, pub sel: Vec<[f32; 3]> }
impl PartialEq for Marks { fn eq(&self, o: &Self) -> bool { self.id == o.id } }

#[derive(Clone, PartialEq)]
pub struct Frame {
    pub model: Mat4, pub view: Mat4, pub proj: Mat4, pub ortho: bool,
    pub mode: Mode,
    /// Усе сірим, без кольорів і текстур.
    pub gray: bool,
    pub cut: Option<Vec4>,
    /// Прозорий фон: лише для знімків.
    pub clear: bool,
    pub bg: [f32; 3], pub edge: [f32; 3], pub minor: [f32; 3], pub major: [f32; 3], pub cap: [f32; 3],
    /// Центр сітки та її низ, крок, непрозорість.
    pub grid: Option<(Vec4, f32, f32)>,
    /// Центр тіні, її низ і півширина; висота моделі.
    pub shadow: Option<(Vec4, f32)>,
    pub visible: Vec<bool>,
    /// Службові частини, які треба показати напівпрозорими.
    pub ghost: Vec<bool>,
    /// Фарба й сховані філаменти (біт на номер).
    pub paint: bool, pub hide: u32,
    /// Тіла, з яких через схований філамент видно лише частину.
    pub partial: Vec<bool>,
    /// Тіла зі схованим філаментом, цілком або частково: схована частина лишається майже прозорою.
    pub faded: Vec<bool>,
    /// Замкнені тіла: лише їхній зріз можна залити.
    pub solid: Vec<bool>,
    /// Центр і радіус моделі.
    pub ball: Vec4,
    pub marks: std::sync::Arc<Marks>,
}

struct Buf { vao: glow::VertexArray, vbo: Vec<glow::Buffer>, n: i32, indexed: bool, /// Відрізки сторін трикутників для мобільного OpenGL; складаються, коли вперше знадобляться.
    wire: std::cell::Cell<Option<(glow::Buffer, i32)>> }
struct GpuPart { body: Buf, lod: [Option<Buf>; 2], /// Розмір клітинки спрощених сіток.
    cell: [f32; 2], chunks: Vec<Chunk>, outward: bool, bounds: (Vec3, Vec3), lines: Option<Buf>, color: [f32; 3], dark: [bool; 2], vc: bool, mapped: bool, role: Role, /// Черга на спільній поверхні: більше число лежить нижче.
    under: f32, tex: Option<glow::Texture> }

impl GpuPart {
    /// Сітка потрібної грубості: 0 - повна, 1 - детальна спрощена, 2 - груба.
    fn level(&self, n: usize) -> &Buf { self.lod[..n].iter().rev().flatten().next().unwrap_or(&self.body) }
    /// Найгрубіша сітка, у якій вершини зрушать на екрані не більше ніж на `err` пікселів. `h` - висота кадру.
    fn within(&self, mvp: &Mat4, scale: f32, h: f32, err: f32) -> usize {
        let (a, b) = self.bounds;
        // Найближчий кут тіла: у перспективі там похибка найбільша.
        let w = (0..8).map(|i| { let p = Vec3::new(if i & 1 == 0 { a.x } else { b.x }, if i & 2 == 0 { a.y } else { b.y }, if i & 4 == 0 { a.z } else { b.z }); (*mvp * p.extend(1.0)).w }).fold(f32::MAX, f32::min);
        if w <= 0.0 || !w.is_finite() { return 0; }
        fit_level(self.cell, scale * h * 0.5 / w, err)
    }
}
/// `px` - скільки пікселів в одиниці довжини. Клітинка вдвічі більша за справжнє зрушення: вершина зсувається щонайбільше до її середини.
fn fit_level(cell: [f32; 2], px: f32, err: f32) -> usize { (0..2).rev().find(|i| cell[*i] > 0.0 && cell[*i] * px * 0.5 <= err).map_or(0, |i| i + 1) }

/// Як вибрати грубість сітки: на комп'ютері за сходинкою, на телефоні за похибкою на екрані, у пікселях.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Detail { Step(usize), Pixels(f32) }

/// Програма шейдера з адресами параметрів: шукати їх за назвою щокадру дорого.
struct Prog { id: glow::Program, loc: HashMap<String, glow::UniformLocation> }

pub struct Renderer { mesh: Prog, /// Без `discard`: відеокарта телефона тоді не рахує закритих пікселів.
    fast: Prog, /// Кадри, які відеокарта ще малює.
    fences: Vec<Fence>, /// Палець на екрані: повний кадр трохи зачекає.
    hold: bool, /// Коли малювали вікно минулого разу й чи рухалася тоді модель.
    #[cfg_attr(not(feature = "mobile"), allow(dead_code))]
    ticked: Instant, moved: bool, pace: Pace, /// Розмір вікна, для якого намальовано кадр.
    window: (i32, i32), grid: Prog, empty: glow::VertexArray, parts: Vec<GpuPart>, textures: Vec<glow::Texture>, fade: Prog, soft: Prog,
    cap: Prog, sh_make: Prog, sh_blur: Prog, sh_draw: Prog, sh: [(glow::Texture, glow::Framebuffer); 2], sh_key: Option<(Mat4, Vec<bool>)>,
    marks: (u64, Vec<(Buf, f32)>),
    /// Повна якість і полегшений кадр для руху.
    targets: [Option<Target>; 2], shown: usize, last: Option<Frame>, drawn: Instant, fading: bool, /// Скільки малюється повний кадр, мс.
    full: f32,
    tier: usize, slow: u32, calm: u32, patience: u32, stats: bool, es: bool,
    /// 0 - продуктивність, 1 - баланс, 2 - якість.
    quality: u8,
    /// Назва відеокарти.
    pub card: String }
#[cfg_attr(not(feature = "mobile"), allow(dead_code))]
/// Стежить за плавністю руху на телефоні й вибирає сходинку з `ES_TIERS`.
struct Pace { tier: usize, slow: u32, calm: u32, patience: u32, /// Останні кадри та найкраща середня швидкість: за нею видно частоту екрана.
    last: [f32; 4], n: usize, best: f32 }
impl Default for Pace { fn default() -> Self { Pace { tier: 1, slow: 0, calm: 0, patience: 90, last: [0.0; 4], n: 0, best: 16.7 } } }
#[cfg_attr(not(feature = "mobile"), allow(dead_code))]
impl Pace {
    fn step(&mut self, ms: f32, fast: bool) {
        // Відкрили меню чи прийшов дзвінок: це не швидкість малювання.
        if !(0.5..400.0).contains(&ms) { return; }
        self.last[self.n % 4] = ms;
        self.n += 1;
        let mean = if self.n < 4 { ms } else { self.last.iter().sum::<f32>() * 0.25 };
        if self.n >= 4 { self.best = self.best.min(mean.max(6.0)); }
        // «Швидко» тримає рух плавнішим, але не вимагає від екрана більше, ніж він уміє.
        let limit = (self.best * 1.35).max(if fast { 13.0 } else { 20.0 });
        if ms > limit {
            self.slow += if ms > limit * 2.5 { 2 } else { 1 };
            self.calm = 0;
            if self.slow < 4 { return; }
            self.slow = 0;
            self.patience = (self.patience * 2).min(240);
            self.tier = (self.tier + if mean > limit * 4.0 { 3 } else if mean > limit * 2.0 { 2 } else { 1 }).min(ES_TIERS.len() - 1);
        } else {
            self.slow = self.slow.saturating_sub(1);
            self.calm += 1;
            if self.calm > self.patience && self.tier > 1 { (self.tier, self.calm) = (self.tier - 1, 0); }
        }
    }
}
/// Позначка в черзі відеокарти.
struct Fence(glow::Fence);
// SAFETY: це лише номер об'єкта OpenGL, і користується ним тільки потік малювання.
unsafe impl Send for Fence {}
/// Згладжений буфер сцени та його готова копія.
struct Target { size: (i32, i32), samples: i32, ms: glow::Framebuffer, out: glow::Framebuffer, rb: [glow::Renderbuffer; 2], tex: glow::Texture }
/// Сходинки якості під час руху: згладжування, частка роздільності, грубість сітки. Перша - повна якість.
/// Спершу віддаємо те, чого не видно; груба сітка й великі пікселі - лише коли інакше рух смикається.
/// Те саме для телефона: згладжування, скільки пікселів малювати (млн), похибка спрощеної сітки в пікселях.
/// У телефона дрібні пікселі й повільна пам'ять, тож у русі згладжування робить один прохід по готовому кадру.
const ES_TIERS: [(i32, f32, f32); 6] = [(4, 3.2, 0.0), (0, 2.4, 0.7), (0, 1.8, 1.0), (0, 1.35, 1.6), (0, 1.0, 2.6), (0, 0.75, 5.0)];
/// Як малювати на телефоні. Після зупинки модель завжди повна; лише в надважких сценах менше пікселів, щоб телефон не завмирав.
/// Судимо за кількістю трикутників: час першого кадру випадковий, бо все ще прокидається.
fn es_plan(tier: usize, tris: i64) -> (i32, f32, f32) {
    match tier { 0 if tris > 6_000_000 => (0, 1.7, 0.0), 0 if tris > 2_000_000 => (2, 2.4, 0.0), t => ES_TIERS[t] }
}
const TIERS: [(i32, f32, usize); 6] = [(4, 1.0, 0), (2, 1.0, 0), (2, 1.0, 1), (2, 0.75, 1), (0, 0.66, 2), (0, 0.5, 2)];

unsafe fn drop_target(gl: &glow::Context, t: &Target) {
    gl.delete_framebuffer(t.ms);
    gl.delete_framebuffer(t.out);
    for r in t.rb { gl.delete_renderbuffer(r); }
    gl.delete_texture(t.tex);
}
unsafe fn target(gl: &glow::Context, slot: &mut Option<Target>, size: (i32, i32), samples: i32) -> bool {
    let samples = samples.min(gl.get_parameter_i32(glow::MAX_SAMPLES));
    if slot.as_ref().is_some_and(|t| t.size == size && t.samples == samples) { return true; }
    if let Some(t) = slot.take() { drop_target(gl, &t); }
    let (Ok(ms), Ok(out), Ok(a), Ok(b), Ok(c)) = (gl.create_framebuffer(), gl.create_framebuffer(), gl.create_renderbuffer(), gl.create_renderbuffer(), gl.create_texture()) else { return false };
    // Без згладжування проміжний буфер кольору не потрібен.
    let direct = samples == 0;
    for (r, k, fmt) in [(a, samples, glow::RGBA8), (b, samples, glow::DEPTH24_STENCIL8)].into_iter().skip(direct as usize) {
        gl.bind_renderbuffer(glow::RENDERBUFFER, Some(r));
        gl.renderbuffer_storage_multisample(glow::RENDERBUFFER, k, fmt, size.0, size.1);
    }
    gl.bind_renderbuffer(glow::RENDERBUFFER, None);
    gl.active_texture(glow::TEXTURE0);
    gl.bind_texture(glow::TEXTURE_2D, Some(c));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, size.0, size.1, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
    for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] { gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32); }
    gl.bind_texture(glow::TEXTURE_2D, None);
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ms));
    if direct { gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(c), 0); }
    else { gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::RENDERBUFFER, Some(a)); }
    gl.framebuffer_renderbuffer(glow::FRAMEBUFFER, glow::DEPTH_STENCIL_ATTACHMENT, glow::RENDERBUFFER, Some(b));
    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(out));
    gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(c), 0);
    *slot = Some(Target { size, samples, ms, out, rb: [a, b], tex: c });
    true
}

/// Найстарша мова шейдерів, якої вистачає: програма працює вже з OpenGL 3.0.
fn header(gl: &glow::Context) -> &'static str {
    let v = gl.version();
    if v.is_embedded { return "#version 300 es\nprecision highp float;precision highp int;precision highp sampler2D;\n"; }
    match (v.major, v.minor) { (3, 0) => "#version 130\n", (3, 1) => "#version 140\n", (3, 2) => "#version 150\n", _ => "#version 330 core\n" }
}

unsafe fn bound(gl: &glow::Context) -> Option<glow::Framebuffer> {
    std::num::NonZeroU32::new(gl.get_parameter_i32(glow::FRAMEBUFFER_BINDING) as u32).map(glow::NativeFramebuffer)
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // Лише f32, u32 та u8 без вирівнювальних проміжків.
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, std::mem::size_of_val(v)) }
}

unsafe fn program(gl: &glow::Context, v: &str, f: &str) -> Result<Prog, String> {
    let p = gl.create_program()?;
    for (k, s) in [(glow::VERTEX_SHADER, v), (glow::FRAGMENT_SHADER, f)] {
        let h = gl.create_shader(k)?;
        gl.shader_source(h, &format!("{}{s}", header(gl)));
        gl.compile_shader(h);
        if !gl.get_shader_compile_status(h) { return Err(gl.get_shader_info_log(h)); }
        gl.attach_shader(p, h);
        gl.delete_shader(h);
    }
    for (i, n) in ["p", "c", "t"].iter().enumerate() { gl.bind_attrib_location(p, i as u32, n); }
    gl.link_program(p);
    if !gl.get_program_link_status(p) { return Err(gl.get_program_info_log(p)); }
    let loc = (0..gl.get_active_uniforms(p)).filter_map(|i| {
        let n = gl.get_active_uniform(p, i)?.name;
        let l = gl.get_uniform_location(p, &n)?;
        Some((n, l))
    }).collect();
    Ok(Prog { id: p, loc })
}

unsafe fn buffer(gl: &glow::Context, pos: &[[f32; 3]], idx: &[u32], col: &[[u8; 4]], uv: &[[f32; 2]]) -> Result<Buf, String> {
    let vao = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(vao));
    let mut vbo = vec![gl.create_buffer()?];
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo[0]));
    gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(pos), glow::STATIC_DRAW);
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
    if !col.is_empty() {
        let b = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(col), glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_f32(1, 4, glow::UNSIGNED_BYTE, true, 4, 0);
        vbo.push(b);
    }
    if !uv.is_empty() {
        let b = gl.create_buffer()?;
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(b));
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(uv), glow::STATIC_DRAW);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_f32(2, 2, glow::FLOAT, false, 8, 0);
        vbo.push(b);
    }
    if !idx.is_empty() {
        let b = gl.create_buffer()?;
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(b));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(idx), glow::STATIC_DRAW);
        vbo.push(b);
    }
    gl.bind_vertex_array(None);
    gl.bind_buffer(glow::ARRAY_BUFFER, None);
    Ok(Buf { vao, vbo, n: if idx.is_empty() { pos.len() } else { idx.len() } as i32, indexed: !idx.is_empty(), wire: Default::default() })
}
/// Інший список трикутників на вже завантажених вершинах.
unsafe fn reindex(gl: &glow::Context, of: &Buf, idx: &[u32]) -> Result<Buf, String> {
    let vao = gl.create_vertex_array()?;
    gl.bind_vertex_array(Some(vao));
    gl.bind_buffer(glow::ARRAY_BUFFER, Some(of.vbo[0]));
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, 12, 0);
    let b = gl.create_buffer()?;
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(b));
    gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(idx), glow::STATIC_DRAW);
    gl.bind_vertex_array(None);
    gl.bind_buffer(glow::ARRAY_BUFFER, None);
    Ok(Buf { vao, vbo: vec![b], n: idx.len() as i32, indexed: true, wire: Default::default() })
}
/// Чи може коробка тіла потрапити в кадр.
fn in_view(m: &Mat4, b: (Vec3, Vec3)) -> bool {
    let c: [Vec4; 8] = std::array::from_fn(|i| *m * Vec3::new(if i & 1 > 0 { b.1.x } else { b.0.x }, if i & 2 > 0 { b.1.y } else { b.0.y }, if i & 4 > 0 { b.1.z } else { b.0.z }).extend(1.0));
    !(c.iter().all(|v| v.x < -v.w) || c.iter().all(|v| v.x > v.w) || c.iter().all(|v| v.y < -v.w) || c.iter().all(|v| v.y > v.w))
}
unsafe fn texture(gl: &glow::Context, t: &Texture) -> Result<glow::Texture, String> {
    let id = gl.create_texture()?;
    gl.bind_texture(glow::TEXTURE_2D, Some(id));
    gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, t.w as i32, t.h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(&t.px)));
    gl.generate_mipmap(glow::TEXTURE_2D);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR as i32);
    gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAG_FILTER, glow::LINEAR as i32);
    gl.bind_texture(glow::TEXTURE_2D, None);
    Ok(id)
}
unsafe fn free(gl: &glow::Context, b: Buf) {
    gl.delete_vertex_array(b.vao);
    if let Some((w, _)) = b.wire.get() { gl.delete_buffer(w); }
    for v in b.vbo { gl.delete_buffer(v); }
}
unsafe fn draw(gl: &glow::Context, b: &Buf, kind: u32) {
    gl.bind_vertex_array(Some(b.vao));
    if b.indexed { gl.draw_elements(kind, b.n, glow::UNSIGNED_INT, 0) } else { gl.draw_arrays(kind, 0, b.n) }
}

/// Сітка трикутників там, де немає `polygon_mode`: малюємо самі сторони.
unsafe fn draw_wire(gl: &glow::Context, b: &Buf) {
    gl.bind_vertex_array(Some(b.vao));
    let own = b.vbo.last().copied().filter(|_| b.indexed);
    if b.wire.get().is_none() {
        let tris: Vec<u32> = if own.is_some() {
            // Список трикутників лишився тільки у відеопам'яті.
            let size = b.n as usize * 4;
            let p = gl.map_buffer_range(glow::ELEMENT_ARRAY_BUFFER, 0, size as i32, glow::MAP_READ_BIT);
            if p.is_null() { gl.bind_vertex_array(None); return; }
            let v = std::slice::from_raw_parts(p as *const u32, b.n as usize).to_vec();
            gl.unmap_buffer(glow::ELEMENT_ARRAY_BUFFER);
            v
        } else { (0..b.n as u32).collect() };
        let lines: Vec<u32> = tris.chunks_exact(3).flat_map(|t| [t[0], t[1], t[1], t[2], t[2], t[0]]).collect();
        let Ok(w) = gl.create_buffer() else { return };
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(w));
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, bytes(&lines), glow::STATIC_DRAW);
        b.wire.set(Some((w, lines.len() as i32)));
    }
    if let Some((w, n)) = b.wire.get() {
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(w));
        gl.draw_elements(glow::LINES, n, glow::UNSIGNED_INT, 0);
    }
    gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, own);
}

/// Кольори для показу; номер філамента лишається.
fn tint(v: &[[u8; 4]]) -> Vec<[u8; 4]> { v.iter().map(|c| { let s = shown([c[0], c[1], c[2]]); [s[0], s[1], s[2], c[3]] }).collect() }

impl Renderer {
    pub fn new(gl: &glow::Context) -> Result<Self, String> {
        unsafe {
            let old = bound(gl);
            let make = || -> Result<_, String> {
                let tex = gl.create_texture()?;
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::R8 as i32, SH_SIZE, SH_SIZE, 0, glow::RED, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
                for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                    gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
                }
                let fbo = gl.create_framebuffer()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
                gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(tex), 0);
                Ok((tex, fbo))
            };
            let sh = [make()?, make()?];
            // Прозорі пікселі й так нічого не міняють, а `discard` на телефоні дорогий.
            let es = gl.version().is_embedded;
            let smooth = |s: &str| if es { s.replace("if(o.a<.004) discard;", "").replace("if(a<.004) discard;", "") } else { s.to_string() };
            gl.bind_framebuffer(glow::FRAMEBUFFER, old);
            gl.bind_texture(glow::TEXTURE_2D, None);
            Ok(Renderer {
                mesh: program(gl, VS, FS)?, fast: program(gl, VS, &FS.lines().filter(|l| !l.contains("discard")).collect::<Vec<_>>().join("\n"))?, fences: vec![], hold: false, ticked: Instant::now(), moved: false, pace: Pace::default(), window: (0, 0),
                grid: program(gl, GRID_VS, &smooth(GRID_FS))?, empty: gl.create_vertex_array()?, parts: vec![], textures: vec![], fade: program(gl, BLUR_VS, FADE_FS)?, soft: program(gl, BLUR_VS, SOFT_FS)?, fading: false, full: 0.0,
                cap: program(gl, CAP_VS, CAP_FS)?, sh_make: program(gl, SH_VS, SH_FS)?, sh_blur: program(gl, BLUR_VS, BLUR_FS)?, sh_draw: program(gl, GRID_VS, &smooth(SHADOW_FS))?, sh, sh_key: None,
                marks: (0, vec![]), targets: [None, None], shown: 0, last: None, drawn: Instant::now(), tier: 0, slow: 0, calm: 0, patience: 15,
                es: gl.version().is_embedded, stats: std::env::var_os("SHYBKA_STATS").is_some(), quality: 1,
                card: gl.get_parameter_string(glow::RENDERER),
            })
        }
    }
    pub fn clear(&mut self, gl: &glow::Context) {
        self.sh_key = None;
        self.last = None;
        for p in self.parts.drain(..) { unsafe { free(gl, p.body); for b in p.lod.into_iter().chain([p.lines]).flatten() { free(gl, b) } } }
        for t in self.textures.drain(..) { unsafe { gl.delete_texture(t); } }
    }
    pub fn set(&mut self, gl: &glow::Context, parts: &[std::sync::Arc<Part>]) -> Result<(), String> {
        self.clear(gl);
        self.tier = 0;
        self.pace = Pace { best: self.pace.best, ..Pace::default() };
        self.tier = self.pace.tier * self.es as usize;
        self.patience = 15;
        // Спільна картинка кількох частин іде на відеокарту один раз.
        let mut known: HashMap<*const Texture, glow::Texture> = HashMap::new();
        for p in parts {
            let body = unsafe { buffer(gl, &p.pos, &p.idx, &tint(&p.vcol), &p.uv)? };
            let color = shown(p.color.unwrap_or(DEFAULT_COLOR)).map(|c| c as f32 / 255.0);
            // Розфарбована деталь темна, якщо темна більша частина її вершин.
            let plain = p.tex.is_none() && is_dark(p.color.unwrap_or(DEFAULT_COLOR));
            let dark = if p.vcol.is_empty() || p.tex.is_some() { plain } else {
                let step = (p.vcol.len() / 20_000).max(1);
                let (n, d) = p.vcol.iter().step_by(step).fold((0, 0), |(n, d), c| (n + 1, d + is_dark([c[0], c[1], c[2]]) as usize));
                d * 2 > n
            };
            let tex = match &p.tex {
                Some(t) => Some(match known.get(&Arc::as_ptr(t)) { Some(id) => *id, None => {
                    let id = unsafe { texture(gl, t)? };
                    self.textures.push(id);
                    known.insert(Arc::as_ptr(t), id);
                    id
                } }),
                None => None,
            };
            self.parts.push(GpuPart { body, lod: [None, None], cell: [0.0; 2], chunks: vec![], outward: false, bounds: shybka_core::mesh::bounds(p), lines: None, color, dark: [plain, dark], vc: !p.vcol.is_empty(), mapped: p.mapped, role: p.role, under: 0.0, tex });
        }
        // Поверхні різних кольорів на одній висоті мерехтіли б. Як і в слайсері, зверху та частина, що у списку пізніше.
        let (mut n, mut last) = (0.0f32, None);
        for (g, p) in self.parts.iter_mut().zip(parts).rev() {
            let key = (g.color, g.vc, g.tex.is_some());
            if last.is_some_and(|l| l != key) || p.mapped { n = (n + 1.0).min(15.0); }
            last = Some(key);
            g.under = n;
        }
        Ok(())
    }
    /// Фоновий аналіз готовий: підміняємо геометрію на зшиту й додаємо ребра.
    pub fn refine(&mut self, gl: &glow::Context, i: usize, welded: Option<&Part>, lines: &[[f32; 3]], lod: &[Lod; 2], chunks: Vec<Chunk>, outward: bool) {
        self.last = None;
        let Some(g) = self.parts.get_mut(i) else { return };
        unsafe {
            if let Some(b) = welded.and_then(|p| buffer(gl, &p.pos, &p.idx, &tint(&p.vcol), &[]).ok()) { free(gl, std::mem::replace(&mut g.body, b)); }
            g.outward = outward;
            for (b, l) in g.lod.iter_mut().zip(lod).filter(|x| !x.1.idx.is_empty()) {
                *b = if l.pos.is_empty() { reindex(gl, &g.body, &l.idx) } else { buffer(gl, &l.pos, &l.idx, &tint(&l.vcol), &[]) }.ok();
            }
            g.cell = [lod[0].cell, lod[1].cell];
            g.chunks = chunks;
            if !lines.is_empty() { g.lines = buffer(gl, lines, &[], &[], &[]).ok(); }
        }
    }
    /// Силует моделі згори. Перемальовується лише коли змінились видимі тіла або орієнтація.
    unsafe fn bake_shadow(&mut self, gl: &glow::Context, f: &Frame, at: Vec4, h: f32) {
        if self.sh_key.as_ref().is_some_and(|k| k.0 == f.model && k.1 == f.visible) { return; }
        self.sh_key = Some((f.model, f.visible.clone()));
        let old = bound(gl);
        let mut vp = [0; 4];
        gl.get_parameter_i32_slice(glow::VIEWPORT, &mut vp);
        let sc = gl.is_enabled(glow::SCISSOR_TEST);
        gl.disable(glow::SCISSOR_TEST);
        gl.disable(glow::DEPTH_TEST);
        gl.enable(glow::BLEND);
        gl.blend_equation(glow::MAX);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.sh[0].1));
        gl.viewport(0, 0, SH_SIZE, SH_SIZE);
        gl.clear_color(0.0, 0.0, 0.0, 0.0);
        gl.clear(glow::COLOR_BUFFER_BIT);
        let p = &self.sh_make;
        gl.use_program(Some(p.id));
        gl.uniform_matrix_4_f32_slice(p.loc.get("model"), false, &f.model.to_cols_array());
        gl.uniform_4_f32(p.loc.get("at"), at.x, at.y, at.z, at.w);
        gl.uniform_2_f32(p.loc.get("zr"), at.z, h.max(1e-6));
        for (g, _) in self.parts.iter().zip(&f.visible).filter(|x| *x.1) { draw(gl, g.level(2), glow::TRIANGLES); }
        gl.blend_equation(glow::FUNC_ADD);
        gl.disable(glow::BLEND);
        gl.active_texture(glow::TEXTURE0);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.sh[0].0));
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.sh[1].1));
        gl.use_program(Some(self.sh_blur.id));
        gl.bind_vertex_array(Some(self.empty));
        gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
        gl.bind_framebuffer(glow::FRAMEBUFFER, old);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.sh[1].0));
        gl.generate_mipmap(glow::TEXTURE_2D);
        gl.bind_texture(glow::TEXTURE_2D, None);
        gl.viewport(vp[0], vp[1], vp[2], vp[3]);
        if sc { gl.enable(glow::SCISSOR_TEST); }
    }
    /// Показує сцену у вікні. Якщо нічого не змінилося, просто копіює готовий кадр.
    /// Під час руху якість підлаштовується під відеокарту. Відповідь - через скільки мілісекунд намалювати ще раз:
    /// спрощений кадр після зупинки м'яко змінюється повним.
    pub fn show(&mut self, gl: &glow::Context, f: &Frame, at: [i32; 4]) -> Option<u64> {
        if !self.prepare(gl, f, (at[2], at[3])) { return None; }
        let r = self.present(gl, at);
        if self.stats { let e = unsafe { gl.get_error() }; if e != glow::NO_ERROR { eprintln!("помилка OpenGL {e:#x}"); } }
        r
    }
    /// Малює сцену у власний буфер, якщо щось змінилося. На телефоні викликається ще до панелей:
    /// інакше відеокарта двічі переганяла б увесь екран через пам'ять.
    pub fn prepare(&mut self, gl: &glow::Context, f: &Frame, (w, h): (i32, i32)) -> bool {
        if w < 1 || h < 1 { return false; }
        unsafe {
            let screen = bound(gl);
            let idle = self.drawn.elapsed().as_millis();
            let changed = self.last.as_ref() != Some(f);
            // Повний кадр на телефоні буває менший за вікно, тож порівнюємо з розміром вікна, а не буфера.
            let resized = self.window != (w, h);
            self.window = (w, h);
            let moving = changed && self.last.as_ref().is_some_and(|l| l.view != f.view || idle < 250);
            let settle = !changed && !resized && self.shown == 1 && idle >= self.wait() as u128 ;
            if changed || resized || settle {
                // Нова або щойно уточнена модель: заздалегідь міряємо повний кадр, щоб уже перший рух був плавним.
                let fresh = self.last.is_none();
                if fresh { gl.finish(); }
                if self.es { if moving { self.drain(gl); } else { for s in self.fences.drain(..) { gl.delete_sync(s.0); } } }
                let tier = match (moving, self.quality) { (false, _) | (_, 2) => 0, (_, 0) => self.tier.max(1), _ => self.tier.max(self.es as usize) };
                let (mut samples, mut scale, step) = TIERS[tier];
                let mut lod = Detail::Step(step);
                if self.es {
                    let tris = self.parts.iter().zip(&f.visible).filter(|x| *x.1).map(|x| x.0.body.n as i64 / 3).sum::<i64>();
                    let (s, mpx, err) = es_plan(tier, tris);
                    (samples, scale, lod) = (s, (mpx * 1e6 / (w as f32 * h as f32)).sqrt().min(1.0), Detail::Pixels(err));
                } else if self.quality == 0 { samples = samples.min(2); }
                let slot = (tier > 0) as usize;
                let size = if scale < 1.0 { (((w as f32 * scale) as i32).max(1), ((h as f32 * scale) as i32).max(1)) } else { (w, h) };
                if !target(gl, &mut self.targets[slot], size, samples) { self.window = (0, 0); gl.bind_framebuffer(glow::FRAMEBUFFER, screen); return false; }
                let (ms, out) = self.targets[slot].as_ref().map(|t| (t.ms, t.out)).unwrap();
                let t = Instant::now();
                gl.disable(glow::SCISSOR_TEST);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ms));
                gl.viewport(0, 0, size.0, size.1);
                self.draw(gl, f, lod, size.1 as f32);
                if samples > 0 {
                    gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(ms));
                    gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(out));
                    gl.blit_framebuffer(0, 0, size.0, size.1, 0, 0, size.0, size.1, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                }
                if self.es {
                    // Глибина й вибірки більше не потрібні: не змушуємо телефон записувати їх у пам'ять.
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(ms));
                    gl.invalidate_framebuffer(glow::FRAMEBUFFER, if samples > 0 { &[glow::DEPTH_STENCIL_ATTACHMENT, glow::COLOR_ATTACHMENT0] } else { &[glow::DEPTH_STENCIL_ATTACHMENT] });
                    if moving { if let Ok(s) = gl.fence_sync(glow::SYNC_GPU_COMMANDS_COMPLETE, 0) { self.fences.push(Fence(s)); } }
                }
                // Телефон чекати на відеокарту не може: вона малює наступний кадр, поки готується цей.
                if fresh || self.stats || !self.es && (moving || settle) {
                    gl.finish();
                    let ms = t.elapsed().as_secs_f32() * 1000.0;
                    if self.stats { eprintln!("кадр {ms:.1} мс, якість {tier}{}", if moving { ", рух" } else { "" }); }
                    if moving && !self.es { self.adapt(ms); }
                    if tier == 0 { self.full = ms; }
                    // На телефоні перший кадр завжди повільний, бо все ще прокидається: про плавність судить лише `pace`.
                    if fresh && !moving && self.quality < 2 { (self.tier, self.slow, self.calm) = (if self.es { self.pace.tier } else { self.needed(ms) }, 0, 0); }
                    // Кадр після зупинки повний: якщо він швидкий (скажімо, модель наблизили), рухаємо далі в повній якості.
                    if settle && !self.es && ms < self.limit() * 0.75 { (self.tier, self.slow, self.patience) = (0, 0, 15); }
                }
                self.shown = slot;
                self.moved = moving;
                self.fading = settle && self.targets[1].is_some();
                self.last = Some(f.clone());
                self.drawn = Instant::now();
                gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            }
        }
        true
    }
    /// Кладе готовий кадр у вікно.
    fn present(&mut self, gl: &glow::Context, [x, y, w, h]: [i32; 4]) -> Option<u64> {
        unsafe {
            let screen = bound(gl);
            // Поки триває перехід, знизу лежить полегшений кадр, а повний проступає поверх.
            let k = if self.fading { self.drawn.elapsed().as_secs_f32() * 1000.0 / FADE_MS } else { 1.0 };
            if k >= 1.0 { self.fading = false; }
            let Some(t) = &self.targets[if self.fading { 1 } else { self.shown }] else { return None };
            gl.disable(glow::SCISSOR_TEST);
            let soft = t.samples == 0;
            if self.es || soft {
                // Копіювання буферів посеред кадру на телефоні дороге, звичайна картинка - ні.
                gl.viewport(x, y, w, h);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::CULL_FACE);
                gl.disable(glow::BLEND);
                let p = if soft { &self.soft } else { &self.fade };
                gl.use_program(Some(p.id));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(t.tex));
                if soft { gl.uniform_2_f32(p.loc.get("px"), 1.0 / t.size.0 as f32, 1.0 / t.size.1 as f32); } else { gl.uniform_1_f32(p.loc.get("a"), 1.0); }
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.bind_vertex_array(None);
                gl.bind_texture(glow::TEXTURE_2D, None);
                gl.use_program(None);
            } else {
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.out));
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, screen);
            gl.blit_framebuffer(0, 0, t.size.0, t.size.1, x, y, x + w, y + h, glow::COLOR_BUFFER_BIT, if t.size == (w, h) { glow::NEAREST } else { glow::LINEAR });
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, screen);
            if let Some(full) = self.targets[0].as_ref().filter(|_| self.fading) {
                gl.viewport(x, y, w, h);
                gl.disable(glow::DEPTH_TEST);
                gl.disable(glow::CULL_FACE);
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.use_program(Some(self.fade.id));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(full.tex));
                gl.uniform_1_f32(self.fade.loc.get("a"), k * k * (3.0 - 2.0 * k));
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.bind_vertex_array(None);
                gl.bind_texture(glow::TEXTURE_2D, None);
                gl.use_program(None);
            }
        }
        if self.fading { Some(0) } else { (self.shown == 1).then_some(self.wait() + 10) }
    }
    /// Пауза перед повним кадром. Якщо він довгий, чекаємо довше: коротка зупинка посеред руху не має смикати.
    fn wait(&self) -> u64 { 
        // Палець завмер, але ще на екрані: чекаємо трохи довше, щоб не заважати повільному руху.
        if self.es { return 90 + if self.hold { 120 } else { 0 }; }
        (120.0 + self.full * 0.6).min(450.0) as u64 }
    /// На скільки сходинок треба спуститися, якщо кадр малювався стільки.
    fn needed(&self, ms: f32) -> usize {
        let r = ms / self.limit();
        [1.0, 1.5, 2.5, 5.0, 10.0].iter().filter(|k| r > **k).count()
    }
    /// Найдовший кадр, який ще не заважає руху.
    fn limit(&self) -> f32 { if self.quality == 0 { 18.0 } else { 33.0 } }
    pub fn set_quality(&mut self, q: u8) {
        if self.quality == q { return; }
        (self.quality, self.tier, self.slow, self.patience, self.last) = (q, 0, 0, 15, None);
        self.pace = Pace { best: self.pace.best, ..Pace::default() };
    }
    /// Знімок сцени без панелей: RGBA згори вниз.
    pub fn snapshot(&mut self, gl: &glow::Context, f: &Frame, size: (i32, i32)) -> Option<Vec<u8>> {
        unsafe {
            let old = bound(gl);
            let mut vp = [0; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut vp);
            let sc = gl.is_enabled(glow::SCISSOR_TEST);
            gl.disable(glow::SCISSOR_TEST);
            let mut slot = None;
            let mut px = None;
            if target(gl, &mut slot, size, 4) {
                let t = slot.as_ref().unwrap();
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.ms));
                gl.viewport(0, 0, size.0, size.1);
                self.draw(gl, f, Detail::Step(0), 0.0);
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(t.ms));
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(t.out));
                gl.blit_framebuffer(0, 0, size.0, size.1, 0, 0, size.0, size.1, glow::COLOR_BUFFER_BIT, glow::NEAREST);
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(t.out));
                let row = size.0 as usize * 4;
                let mut b = vec![0u8; row * size.1 as usize];
                gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
                gl.read_pixels(0, 0, size.0, size.1, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelPackData::Slice(Some(&mut b)));
                if gl.get_error() == glow::NO_ERROR {
                    for p in b.chunks_exact_mut(4) {
                        // Колір намальовано вже помноженим на прозорість, а PNG чекає чистий.
                        if !f.clear { p[3] = 255 } else if p[3] > 0 { for i in 0..3 { p[i] = (p[i] as u32 * 255 / p[3] as u32).min(255) as u8; } }
                    }
                    px = Some(b.chunks_exact(row).rev().flatten().copied().collect());
                }
                drop_target(gl, t);
            }
            gl.bind_framebuffer(glow::FRAMEBUFFER, old);
            gl.viewport(vp[0], vp[1], vp[2], vp[3]);
            if sc { gl.enable(glow::SCISSOR_TEST); }
            px
        }
    }
    /// Розмір знімка після обмеження відеокарти.
    pub fn snapshot_size(&self, gl: &glow::Context, size: (i32, i32)) -> (i32, i32) {
        let k = (unsafe { gl.get_parameter_i32(glow::MAX_RENDERBUFFER_SIZE) } as f32 / size.0.max(size.1) as f32).min(1.0);
        ((size.0 as f32 * k) as i32, (size.1 as f32 * k) as i32)
    }
    /// Викликати раз на кадр вікна на телефоні. Поки палець на екрані й модель рухається, вікно малюється безперервно,
    /// тож проміжок між кадрами - це справжня швидкість телефона, а не те, як рухається палець.
    #[cfg_attr(not(feature = "mobile"), allow(dead_code))]
    pub fn beat(&mut self, hold: bool) {
        let gap = self.ticked.elapsed().as_secs_f32() * 1000.0;
        self.ticked = Instant::now();
        if std::mem::take(&mut self.moved) && hold && self.hold && self.es {
            self.pace.step(gap, self.quality == 0);
            self.tier = self.pace.tier;
        }
        self.hold = hold;
    }
    /// Чи малювати вікно безперервно: модель щойно рухалася під пальцем.
    #[cfg_attr(not(feature = "mobile"), allow(dead_code))]
    pub fn lively(&self) -> bool { self.es && self.hold && self.drawn.elapsed().as_millis() < 250 }
    /// Черга з кількох кадрів відчувалась би як запізнення за пальцем: більше двох не накопичуємо.
    unsafe fn drain(&mut self, gl: &glow::Context) {
        while self.fences.len() >= 2 {
            let Fence(s) = self.fences.remove(0);
            gl.client_wait_sync(s, glow::SYNC_FLUSH_COMMANDS_BIT, 200_000_000);
            gl.delete_sync(s);
        }
    }
    /// Довгі кадри знижують якість руху, стабільно короткі повертають.
    fn adapt(&mut self, ms: f32) {
        if ms > self.limit() {
            // Один довгий кадр буває й випадково, тож чекаємо другого.
            self.slow += 1;
            if self.slow < 2 && ms < 120.0 { return; }
            self.slow = 0;
            // Якщо щойно піднята якість не втрималась, наступного разу чекаємо довше.
            if self.calm < 5 && self.tier > 0 { self.patience = (self.patience * 2).min(600); }
            self.tier = (self.tier + self.needed(ms)).min(TIERS.len() - 1);
            self.calm = 0;
        } else {
            self.slow = 0;
            self.calm = if ms < 12.0 { self.calm + 1 } else { 5 };
            if self.calm > self.patience && self.tier > 0 { self.tier -= 1; self.calm = 0; }
        }
    }
    fn draw(&mut self, gl: &glow::Context, f: &Frame, detail: Detail, height: f32) {
        unsafe {
            if let Some((at, h)) = f.shadow { self.bake_shadow(gl, f, at, h); }
            gl.disable(glow::BLEND);
            gl.disable(glow::CULL_FACE);
            gl.depth_mask(true);
            if f.clear { gl.clear_color(0.0, 0.0, 0.0, 0.0) } else { gl.clear_color(f.bg[0], f.bg[1], f.bg[2], 1.0) }
            gl.clear(glow::COLOR_BUFFER_BIT | glow::DEPTH_BUFFER_BIT);
            gl.enable(glow::DEPTH_TEST);
            gl.depth_func(glow::LEQUAL);
            let m4 = |p: &Prog, n: &str, m: &Mat4| gl.uniform_matrix_4_f32_slice(p.loc.get(n), false, &m.to_cols_array());
            let v3 = |p: &Prog, n: &str, v: [f32; 3]| gl.uniform_3_f32(p.loc.get(n), v[0], v[1], v[2]);
            let v4 = |p: &Prog, n: &str, v: Vec4| gl.uniform_4_f32(p.loc.get(n), v.x, v.y, v.z, v.w);
            let b1 = |p: &Prog, n: &str, v: bool| gl.uniform_1_i32(p.loc.get(n), v as i32);
            let p = if f.cut.is_none() && f.hide == 0 { &self.fast } else { &self.mesh };
            let mesh = p.id;
            gl.use_program(Some(p.id));
            m4(p, "model", &f.model);
            m4(p, "view", &f.view);
            m4(p, "proj", &f.proj);
            v3(p, "up", f.view.transform_vector3(Vec3::Z).to_array());
            b1(p, "ortho", f.ortho);
            b1(p, "masked", false);
            b1(p, "rest", false);
            gl.uniform_1_i32(p.loc.get("hide"), f.hide as i32);
            b1(p, "sect", f.cut.is_some());
            v4(p, "cut", f.cut.unwrap_or(Vec4::ZERO));
            let mvp = f.proj * f.view * f.model;
            let seen: Vec<bool> = self.parts.iter().zip(&f.visible).map(|(g, v)| *v && in_view(&mvp, g.bounds)).collect();
            let shown = || self.parts.iter().zip(&seen).filter(|x| *x.1).map(|x| x.0);
            // Частково сховане тіло вже не замкнене: видно його зсередини, а ребра висіли б у повітрі.
            let whole = || self.parts.iter().zip(seen.iter().zip(&f.partial)).filter(|x| *x.1 .0 && !*x.1 .1).map(|x| x.0);
            // Ребра в русі малюємо, лише поки їх небагато на всю сцену.
            let full = matches!(detail, Detail::Step(0)) || detail == Detail::Pixels(0.0);
            fn body_of<'a>(g: &'a GpuPart, d: Detail, mvp: &Mat4, scale: f32, h: f32) -> &'a Buf { g.level(match d { Detail::Step(n) => n, Detail::Pixels(e) if e <= 0.0 => 0, Detail::Pixels(e) => g.within(mvp, scale, h, e) }) }
            let edges = full || shown().filter_map(|g| g.lines.as_ref()).map(|l| l.n as i64).sum::<i64>() < if self.es { 300_000 } else { 400_000 };
            // Повну важку сітку малюємо шматками, лише ті, що в кадрі.
            let solid = |g: &GpuPart, kind: u32| {
                let b = body_of(g, detail, &mvp, f.proj.y_axis.y, height);
                if !std::ptr::eq(b, &g.body) || g.chunks.is_empty() { return draw(gl, b, kind); }
                gl.bind_vertex_array(Some(b.vao));
                let (mut from, mut to) = (0, 0);
                for c in g.chunks.iter().filter(|c| in_view(&mvp, c.bounds)) {
                    if c.from != to {
                        if to > from { gl.draw_elements(kind, (to - from) as i32, glow::UNSIGNED_INT, from as i32 * 4); }
                        from = c.from;
                    }
                    to = c.from + c.n;
                }
                if to > from { gl.draw_elements(kind, (to - from) as i32, glow::UNSIGNED_INT, from as i32 * 4); }
            };
            // Задній бік замкненого тіла видно лише в розрізі та крізь прозоре.
            let cull = f.cut.is_none() && matches!(f.mode, Mode::Edges | Mode::Faces);
            let grid = || { if let Some((at, _)) = f.shadow {
                let p = &self.sh_draw;
                gl.use_program(Some(p.id));
                m4(p, "view", &f.view);
                m4(p, "proj", &f.proj);
                v4(p, "at", at);
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.sh[1].0));
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            if let Some((at, unit, dim)) = f.grid {
                let p = &self.grid;
                gl.use_program(Some(p.id));
                m4(p, "view", &f.view);
                m4(p, "proj", &f.proj);
                v4(p, "at", at);
                v3(p, "minor", f.minor);
                v3(p, "major", f.major);
                gl.uniform_1_f32(p.loc.get("unit"), unit);
                gl.uniform_1_f32(p.loc.get("dim"), dim);
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                gl.bind_vertex_array(Some(self.empty));
                gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
            }
            gl.use_program(Some(mesh)); };
            let gray = DEFAULT_COLOR.map(|c| c as f32 / 255.0);
            let alpha = if f.mode == Mode::Xray { 0.22 } else { 1.0 };
            if f.mode == Mode::Xray {
                grid();
                // Без сітки змішування лишалося вимкненим, і модель ставала непрозорою.
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
            }
            if f.mode != Mode::Wire {
                b1(p, "flatc", false);
                gl.enable(glow::POLYGON_OFFSET_FILL);
                gl.polygon_offset(1.0, 1.0);
                for (g, (_, part)) in self.parts.iter().zip(seen.iter().zip(&f.partial)).filter(|x| *x.1 .0) {
                    b1(p, "vc", g.vc && !f.gray && (f.paint || !g.mapped));
                    b1(p, "masked", g.mapped && f.paint && f.hide != 0);
                    b1(p, "textured", g.tex.is_some() && !f.gray);
                    if g.tex.is_some() { gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, g.tex); }
                    v4(p, "color", Vec3::from(if f.gray { gray } else { g.color }).extend(alpha));
                    if cull && g.outward && !part { gl.enable(glow::CULL_FACE); } else { gl.disable(glow::CULL_FACE); }
                    gl.polygon_offset(1.0 + g.under * 0.05, 1.0 + g.under * 2.0);
                    solid(g, glow::TRIANGLES);
                }
                gl.polygon_offset(1.0, 1.0);
                gl.disable(glow::CULL_FACE);
                b1(p, "masked", false);
                if let Some(cut) = f.cut.filter(|_| f.mode != Mode::Xray) {
                    // Рахуємо входи й виходи променя крізь залишок тіла: де вони не парні, там відкритий зріз.
                    gl.enable(glow::STENCIL_TEST);
                    gl.clear_stencil(0);
                    gl.clear(glow::STENCIL_BUFFER_BIT);
                    gl.color_mask(false, false, false, false);
                    gl.depth_mask(false);
                    gl.disable(glow::DEPTH_TEST);
                    gl.stencil_func(glow::ALWAYS, 0, 0xff);
                    gl.stencil_op_separate(glow::FRONT, glow::KEEP, glow::KEEP, glow::INCR_WRAP);
                    gl.stencil_op_separate(glow::BACK, glow::KEEP, glow::KEEP, glow::DECR_WRAP);
                    b1(p, "flatc", true);
                    for (g, _) in self.parts.iter().zip(f.visible.iter().zip(&f.solid)).filter(|x| *x.1 .0 && *x.1 .1) { solid(g, glow::TRIANGLES); }
                    gl.color_mask(true, true, true, true);
                    gl.depth_mask(true);
                    gl.enable(glow::DEPTH_TEST);
                    gl.stencil_func(glow::NOTEQUAL, 0, 0xff);
                    gl.stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
                    let n = cut.truncate();
                    let (mid, rad) = (f.ball.truncate(), f.ball.w * 1.5);
                    let at = mid + n * (cut.w - mid.dot(n));
                    let a = n.any_orthonormal_vector();
                    let c = &self.cap;
                    gl.use_program(Some(c.id));
                    m4(c, "view", &f.view);
                    m4(c, "proj", &f.proj);
                    v3(c, "c", at.to_array());
                    v3(c, "a", (a * rad).to_array());
                    v3(c, "b", (n.cross(a) * rad).to_array());
                    v3(c, "color", f.cap);
                    gl.bind_vertex_array(Some(self.empty));
                    gl.draw_arrays(glow::TRIANGLE_STRIP, 0, 4);
                    gl.disable(glow::STENCIL_TEST);
                    gl.use_program(Some(p.id));
                }
                gl.disable(glow::POLYGON_OFFSET_FILL);
            }
            b1(p, "flatc", true);
            if self.marks.0 != f.marks.id {
                for (b, _) in self.marks.1.drain(..) { free(gl, b); }
                self.marks.0 = f.marks.id;
                for (v, a) in [(&f.marks.sel, 0.62), (&f.marks.hover, 0.30)] {
                    if !v.is_empty() { if let Ok(b) = buffer(gl, v, &[], &[], &[]) { self.marks.1.push((b, a)); } }
                }
            }
            if !self.marks.1.is_empty() {
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                for (b, a) in &self.marks.1 {
                    v4(p, "color", glam::vec4(1.0, 0.8, 0.0, *a));
                    draw(gl, b, glow::TRIANGLES);
                }
                gl.depth_mask(true);
                gl.disable(glow::BLEND);
            }
            if f.mode == Mode::Wire {
                if !self.es { gl.polygon_mode(glow::FRONT_AND_BACK, glow::LINE); }
                for g in shown() {
                    b1(p, "masked", g.mapped && f.paint && f.hide != 0);
                    v4(p, "color", Vec3::from(if f.gray { gray } else if g.dark[0] { LIGHT_EDGE } else { g.color }).extend(1.0));
                    if self.es { draw_wire(gl, body_of(g, detail, &mvp, f.proj.y_axis.y, height)) } else { solid(g, glow::TRIANGLES) }
                }
                if !self.es { gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL); }
                b1(p, "masked", false);
            } else if f.mode != Mode::Faces {
                for g in whole() { if let Some(l) = g.lines.as_ref().filter(|_| edges) {
                    v4(p, "color", Vec3::from(if g.dark[f.paint as usize] && !f.gray { LIGHT_EDGE } else { f.edge }).extend(1.0));
                    draw(gl, l, glow::LINES);
                } }
            }
            if f.mode != Mode::Xray { grid(); }
            // Сховані філаменти: ледь помітні грані й виразніші ребра.
            if f.faded.iter().any(|g| *g) {
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                b1(p, "rest", true);
                for (i, g) in self.parts.iter().enumerate().filter(|(i, g)| f.faded[*i] && in_view(&mvp, g.bounds)) {
                    let part = f.partial[i];
                    b1(p, "flatc", false);
                    b1(p, "vc", g.vc && !f.gray && (f.paint || !g.mapped));
                    b1(p, "textured", g.tex.is_some() && !f.gray);
                    b1(p, "masked", part);
                    if g.tex.is_some() { gl.active_texture(glow::TEXTURE0); gl.bind_texture(glow::TEXTURE_2D, g.tex); }
                    if cull && g.outward && !part { gl.enable(glow::CULL_FACE); } else { gl.disable(glow::CULL_FACE); }
                    v4(p, "color", Vec3::from(if f.gray { gray } else { g.color }).extend(0.13));
                    draw(gl, body_of(g, detail, &mvp, f.proj.y_axis.y, height), glow::TRIANGLES);
                    if let Some(l) = g.lines.as_ref().filter(|l| full || l.n < 400_000) {
                        b1(p, "flatc", true);
                        b1(p, "masked", false);
                        // Ребро кольору деталі, світліше на темному тлі й темніше на світлому: чорне на прозорому губиться.
                        let col = Vec3::from(if f.gray { gray } else { g.color });
                        v4(p, "color", if f.bg[1] < 0.5 { col.lerp(Vec3::ONE, 0.4) } else { col * 0.45 }.extend(0.6));
                        draw(gl, l, glow::LINES);
                    }
                }
                b1(p, "rest", false);
                b1(p, "masked", false);
                gl.disable(glow::CULL_FACE);
                gl.disable(glow::BLEND);
            }
            // Службові частини: крізь модель ледь видно, перед нею - виразніше.
            if f.ghost.iter().any(|g| *g) {
                b1(p, "vc", false);
                b1(p, "textured", false);
                gl.enable(glow::BLEND);
                gl.blend_func_separate(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA, glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
                gl.depth_mask(false);
                for (test, a) in [(glow::GREATER, 0.16), (glow::LEQUAL, 0.42)] {
                    gl.depth_func(test);
                    for (g, _) in self.parts.iter().zip(&f.ghost).filter(|x| *x.1 && in_view(&mvp, x.0.bounds)) {
                        let col = if f.gray { gray } else { g.role.color().map(|c| c as f32 / 255.0) };
                        b1(p, "flatc", false);
                        if g.outward { gl.enable(glow::CULL_FACE); } else { gl.disable(glow::CULL_FACE); }
                        v4(p, "color", Vec3::from(col).extend(a));
                        draw(gl, body_of(g, detail, &mvp, f.proj.y_axis.y, height), glow::TRIANGLES);
                        if let Some(l) = g.lines.as_ref().filter(|l| full || l.n < 400_000) {
                            b1(p, "flatc", true);
                            v4(p, "color", if f.bg[1] < 0.5 { Vec3::from(col).lerp(Vec3::ONE, 0.25) } else { Vec3::from(col) * 0.5 }.extend(a * 1.6));
                            draw(gl, l, glow::LINES);
                        }
                    }
                }
                gl.disable(glow::CULL_FACE);
                gl.depth_func(glow::LEQUAL);
                gl.disable(glow::BLEND);
            }
            gl.depth_mask(true);
            gl.disable(glow::DEPTH_TEST);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
fn still_frame_is_never_simplified() {
        for tris in [1_000, 300_000, 3_000_000, 50_000_000] { assert_eq!(es_plan(0, tris).2, 0.0); }
        for t in 1..6 { assert!(ES_TIERS[t].1 < ES_TIERS[t - 1].1 && ES_TIERS[t].2 > ES_TIERS[t - 1].2); }
    }
    #[test]
    fn mesh_is_simplified_only_when_unseen() {
        // Клітинка 1 і 2 мм. Здалеку вистачає грубої сітки, зблизька потрібна повна.
        let cell = [1.0, 2.0];
        assert_eq!((fit_level(cell, 0.5, 0.7), fit_level(cell, 1.0, 0.7), fit_level(cell, 5.0, 0.7)), (2, 1, 0));
        // Спрощеної сітки немає.
        assert_eq!(fit_level([0.0; 2], 0.1, 5.0), 0);
    }
    fn run(p: &mut Pace, n: usize, ms: f32, fast: bool) { for _ in 0..n { p.step(ms, fast); } }
    #[test]
    fn pace_follows_the_phone() {
        // Швидкий телефон, 120 і 60 Гц: якість не знижується в жодному режимі.
        for (hz, fast) in [(8.3, true), (8.3, false), (16.7, true), (16.7, false)] { let mut p = Pace::default(); run(&mut p, 2000, hz, fast); assert_eq!(p.tier, 1, "{hz} {fast}"); }
        // Поодинокі довгі кадри нічого не міняють.
        let mut p = Pace::default();
        for i in 0..2000 { p.step(if i % 9 == 0 { 34.0 } else { 8.3 }, true); }
        assert_eq!(p.tier, 1);
        // Справді важко: за пів секунди спускаємося, а коли полегшало - повертаємося.
        let mut p = Pace::default();
        run(&mut p, 4, 100.0, false);
        assert!(p.tier >= 3);
        run(&mut p, 2, 400.0, false);
        run(&mut p, 1200, 9.0, false);
        assert_eq!(p.tier, 1);
    }
}
