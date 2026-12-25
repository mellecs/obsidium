//! Glass appearance: a soft ambient backdrop, translucent slabs with a lit rim, and a
//! real blur of whatever lies behind floating surfaces.
use super::theme::Theme;
use eframe::egui::epaint::{Mesh, PathShape, PathStroke, RectShape};
use eframe::egui::{self, Color32, ColorImage, CornerRadius, Painter, PaintCallback, Pos2, Rect, Shadow, Shape, Stroke, StrokeKind, pos2, vec2};
use eframe::egui_glow::{self, CallbackFn, ShaderVersion};
use eframe::glow::{self, HasContext};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

type Blobs = [(f32, f32, f32, u32); 4];

/// A colour theme for glass. Works in light and dark; light uses pastels of the same hues.
pub struct GlassTheme {
    pub id: &'static str,
    pub name: &'static str,
    /// Picking it also switches to the dark appearance.
    pub night: bool,
    base: u32,
    /// x, y, radius, colour.
    blobs: Blobs,
    /// Accent on dark, accent on light, accent behind white text, floating surface on dark.
    pub accents: [u32; 4],
}

pub const THEMES: &[GlassTheme] = &[
    GlassTheme {
        id: "graphite",
        name: "Dark",
        night: true,
        base: 0x141617,
        blobs: [(0.1, 0.0, 0.55, 0x3A4042), (0.9, 0.1, 0.45, 0x2B3033), (0.8, 1.0, 0.5, 0x34393A), (0.2, 1.0, 0.4, 0x202425)],
        accents: [0x86E6D6, 0x07574E, 0x0B7468, 0x24292A],
    },
    GlassTheme {
        id: "midnight",
        name: "Midnight",
        night: true,
        base: 0x05070D,
        blobs: [(0.15, 0.0, 0.45, 0x15233F), (0.9, 0.05, 0.4, 0x0E1A30), (0.75, 1.0, 0.5, 0x131C3A), (0.1, 0.95, 0.35, 0x0B1424)],
        accents: [0xB2D1FF, 0x1B457E, 0x2A5CA6, 0x141B29],
    },
    GlassTheme {
        id: "indigo",
        name: "Indigo",
        night: false,
        base: 0x12122B,
        blobs: [(0.1, 0.05, 0.5, 0x3B3AA6), (0.85, 0.0, 0.45, 0x4B3BB0), (0.95, 0.9, 0.5, 0x2A3590), (0.3, 1.0, 0.5, 0x352A7E)],
        accents: [0xC3C6FF, 0x3A3A9E, 0x4F4EC0, 0x24243F],
    },
    GlassTheme {
        id: "ocean",
        name: "Ocean",
        night: false,
        base: 0x08161F,
        blobs: [(0.1, 0.0, 0.5, 0x115A80), (0.85, 0.1, 0.5, 0x0E6C78), (0.7, 1.0, 0.55, 0x174A86), (0.1, 1.0, 0.4, 0x0D3F5C)],
        accents: [0x96DEFF, 0x0A4B69, 0x0F6A92, 0x1B2C36],
    },
    GlassTheme {
        id: "aurora",
        name: "Aurora",
        night: false,
        base: 0x0B1719,
        blobs: [(0.12, 0.05, 0.5, 0x136B60), (0.8, 0.0, 0.5, 0x1F4F8C), (0.95, 0.95, 0.5, 0x1B6A48), (0.35, 1.0, 0.5, 0x3D3A80)],
        accents: [0x86E6D6, 0x07574E, 0x0B7468, 0x202D2E],
    },
    GlassTheme {
        id: "forest",
        name: "Forest",
        night: false,
        base: 0x0E1710,
        blobs: [(0.1, 0.0, 0.5, 0x2F6636), (0.9, 0.1, 0.45, 0x4F6424), (0.8, 1.0, 0.5, 0x1C5A41), (0.15, 1.0, 0.45, 0x3A4E1E)],
        accents: [0xB0E8A8, 0x24552A, 0x2F7038, 0x212D23],
    },
    GlassTheme {
        id: "ember",
        name: "Ember",
        night: false,
        base: 0x1C1310,
        blobs: [(0.18, 0.02, 0.38, 0x4A6480), (0.5, 0.5, 0.62, 0x7A5018), (0.95, 0.75, 0.5, 0x6B3414), (0.1, 1.0, 0.45, 0x54263C)],
        accents: [0xFFD09A, 0x73390A, 0x95500F, 0x33271F],
    },
    GlassTheme {
        id: "dusk",
        name: "Dusk",
        night: false,
        base: 0x15121F,
        blobs: [(0.1, 0.1, 0.5, 0x3E3C96), (0.85, 0.12, 0.5, 0x7C3560), (0.6, 0.9, 0.55, 0x4A2C86), (0.05, 0.95, 0.4, 0x1D4F78)],
        accents: [0xF8C2E6, 0x722860, 0x96397F, 0x2D2435],
    },
    // Uses the picture itself; the colours only show when it cannot be read.
    GlassTheme {
        id: "wallpaper",
        name: "Wallpaper",
        night: false,
        base: 0x141617,
        blobs: [(0.1, 0.0, 0.55, 0x3A4042), (0.9, 0.1, 0.45, 0x2B3033), (0.8, 1.0, 0.5, 0x34393A), (0.2, 1.0, 0.4, 0x202425)],
        accents: [0xD5E4EA, 0x34474F, 0x4A6572, 0x24292B],
    },
];

pub fn theme(id: &str) -> &'static GlassTheme {
    THEMES.iter().find(|t| t.id == id).unwrap_or_else(|| THEMES.iter().find(|t| t.id == "aurora").unwrap())
}

// Limits on the relative luminance of the backdrop, so text on glass stays readable
// over any picture. The contrast test depends on them.
pub const DARK_MAX: f32 = 0.042;
pub const LIGHT_MIN: f32 = 0.62;

const W: usize = 192;
const H: usize = 120;

type Rgb = [f32; 3];

fn to_linear(v: f32) -> f32 {
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn to_gamma(v: f32) -> f32 {
    if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }
}
fn luminance(c: Rgb) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

/// Brings a linear colour inside the readable range, keeping its hue.
pub fn limit(c: Rgb, dark: bool) -> Rgb {
    let l = luminance(c);
    if dark && l > DARK_MAX {
        c.map(|v| v * DARK_MAX / l)
    } else if !dark && l < LIGHT_MIN {
        let k = (LIGHT_MIN - l) / (1.0 - l);
        c.map(|v| v + (1.0 - v) * k)
    } else {
        c
    }
}

fn preset(name: &str, dark: bool, [w, h]: [usize; 2]) -> Vec<Rgb> {
    let hex = |h: u32| [h >> 16, h >> 8, h].map(|v| to_linear((v & 255) as f32 / 255.0));
    let GlassTheme { base, blobs, .. } = *theme(name);
    let lift = |c: Rgb, k: f32| if dark { c } else { c.map(|v| v + (1.0 - v) * k) };
    (0..w * h)
        .map(|i| {
            let (x, y) = ((i % w) as f32 / (w - 1) as f32, (i / w) as f32 / (h - 1) as f32);
            let mut c = lift(hex(base), 0.94);
            for (bx, by, r, col) in blobs {
                let d2 = (x - bx).powi(2) + ((y - by) * 0.7).powi(2);
                let k = (-d2 / (r * r) * 2.6).exp();
                // Light mode wants pastels, so the hue is brightened before it is lifted.
                let col = hex(col).map(|v| if dark { v } else { (v * 4.0).min(1.0) });
                let col = lift(col, 0.45);
                c = std::array::from_fn(|j| c[j] + (col[j] - c[j]) * k);
            }
            c
        })
        .collect()
}

/// The GNOME wallpaper, blurred beyond recognition.
fn wallpaper(dark: bool) -> Option<Vec<Rgb>> {
    let key = if dark { "picture-uri-dark" } else { "picture-uri" };
    let out = std::process::Command::new("gsettings").args(["get", "org.gnome.desktop.background", key]).output().ok()?;
    let uri = String::from_utf8(out.stdout).ok()?;
    let path = percent_decode(uri.trim().trim_matches('\'').strip_prefix("file://")?);
    let img = image::ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let small = img.resize_to_fill(W as u32 / 2, H as u32 / 2, image::imageops::FilterType::Triangle).to_rgb8();
    let soft = image::imageops::blur(&small, 7.0);
    let full = image::imageops::resize(&soft, W as u32, H as u32, image::imageops::FilterType::CatmullRom);
    Some(full.pixels().map(|p| p.0.map(|v| to_linear(v as f32 / 255.0))).collect())
}

fn percent_decode(s: &str) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let b = s.as_bytes();
    let (mut out, mut i) = (vec![], 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    std::ffi::OsString::from_vec(out).into()
}

pub fn backdrop(name: &str, dark: bool) -> ColorImage {
    let px = (name == "wallpaper").then(|| wallpaper(dark)).flatten().unwrap_or_else(|| preset(name, dark, [W, H]));
    to_image(px, dark, [W, H])
}

/// Small sample for the theme picker.
pub fn swatch(name: &str, dark: bool) -> ColorImage {
    let size = [48, 30];
    to_image(preset(name, dark, size), dark, size)
}

fn to_image(px: Vec<Rgb>, dark: bool, size: [usize; 2]) -> ColorImage {
    let px = px
        .into_iter()
        .map(|c| {
            let [r, g, b] = limit(c, dark).map(|v| (to_gamma(v) * 255.0).round() as u8);
            Color32::from_rgb(r, g, b)
        })
        .collect();
    ColorImage::new(size, px)
}

/// `drift` is a time in seconds for the slow movement, `alpha` the opacity while cross-fading.
pub fn paint_backdrop(p: &Painter, rect: Rect, radius: u8, tex: egui::TextureId, drift: Option<f64>, alpha: f32) {
    let mut uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    if let Some(s) = drift {
        // Start centred and wander inside the picture without ever showing its edge.
        let at = |period: f64| (s * std::f64::consts::TAU / period).sin() as f32 * 0.1;
        uv = uv.shrink(0.1).translate(vec2(at(47.0), at(61.0)));
    }
    p.add(RectShape::filled(rect, radius, Color32::WHITE.gamma_multiply(alpha)).with_texture(tex, uv));
}

fn outline(r: Rect, radius: f32) -> Vec<Pos2> {
    let k = radius.min(r.width() / 2.0).min(r.height() / 2.0);
    let i = r.shrink(k);
    let mut v = vec![];
    for (c, a) in [(i.right_bottom(), 0.0), (i.left_bottom(), 90.0), (i.left_top(), 180.0), (i.right_top(), 270.0f32)] {
        for s in 0..=8 {
            let a = (a + 90.0 * s as f32 / 8.0).to_radians();
            v.push(c + k * vec2(a.cos(), a.sin()));
        }
    }
    // In a pill the arcs meet; repeated points would leave a notch in the rim.
    v.dedup_by(|a, b| a.distance(*b) < 0.01);
    if v.len() > 1 && v[0].distance(v[v.len() - 1]) < 0.01 {
        v.pop();
    }
    v
}

/// Light falling from above: a faint sheen and a rim that is brightest along the top.
fn lit(r: Rect, radius: f32, dark: bool) -> [Shape; 2] {
    let pts = outline(r, radius);
    let (top, bottom) = if dark { (15.0, 2.0) } else { (70.0, 10.0) };
    let at = |y: f32| Color32::from_white_alpha(egui::lerp(top..=bottom, ((y - r.top()) / r.height()).clamp(0.0, 1.0)) as u8);
    let mut m = Mesh::default();
    m.colored_vertex(r.center(), at(r.center().y));
    for p in &pts {
        m.colored_vertex(*p, at(p.y));
    }
    let n = pts.len() as u32;
    for i in 0..n {
        m.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    let rim = PathStroke::new_uv(1.0, move |b, p| {
        let y = ((p.y - b.top()) / b.height().max(1.0)).clamp(0.0, 1.0);
        // Bright above, dim in the middle, a little light again at the bottom edge.
        let k = (1.0 - y).powi(3) + 0.45 * y.powi(6);
        if dark { Color32::from_white_alpha((24.0 + 66.0 * k) as u8) } else { Color32::from_white_alpha((120.0 + 120.0 * k) as u8) }
    });
    [Shape::mesh(m), Shape::Path(PathShape::closed_line(outline(r.shrink(0.5), radius - 0.5), rim))]
}

/// A resting surface: sidebar, inspector, pane or rail.
pub fn slab(p: &Painter, t: &Theme, r: Rect, radius: u8, fill: Color32) {
    if !t.glass {
        p.rect(r, radius, fill, Stroke::new(1.0, t.border), StrokeKind::Inside);
        return;
    }
    p.rect_filled(r, radius, fill);
    p.extend(lit(r, radius as f32, t.dark));
    if !t.dark {
        // A white rim alone vanishes on a pale backdrop.
        p.rect_stroke(r, radius, Stroke::new(1.0, Color32::from_black_alpha(16)), StrokeKind::Outside);
    }
}

/// A surface floating over content. Glass blurs what is behind it.
/// `opacity` is the painter's, which cannot reach the blur by itself.
pub fn floating(t: &Theme, r: Rect, radius: u8, shadow: Shadow, opacity: f32) -> Shape {
    let c = CornerRadius::same(radius);
    let mut v = vec![Shape::from(shadow.as_shape(r, c))];
    if t.glass {
        v.push(blur(r, radius as f32, opacity));
        // Without a blur (old GL) the tint alone still has to hide the content.
        v.push(Shape::rect_filled(r, c, t.float.gamma_multiply(if t.dark { 0.74 } else { 0.8 })));
        v.extend(lit(r, radius as f32, t.dark));
    } else {
        v.push(Shape::rect_filled(r, c, t.float));
        v.push(Shape::rect_stroke(r, c, Stroke::new(1.0, t.border), StrokeKind::Inside));
    }
    Shape::Vec(v)
}

/// Like `Frame::show`, on a floating surface.
pub fn float_frame<R>(ui: &mut egui::Ui, t: &Theme, radius: u8, margin: egui::Margin, f: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let bg = ui.painter().add(Shape::Noop);
    let r = egui::Frame::new().inner_margin(margin).show(ui, f);
    ui.painter().set(bg, floating(t, r.response.rect, radius, t.shadow(), ui.opacity()));
    r.inner
}

// --- Blur ---

struct Gpu {
    program: glow::Program,
    texture: glow::Texture,
    vao: glow::VertexArray,
}

/// There is a single GL context for the life of the process.
static GPU: OnceLock<Option<Gpu>> = OnceLock::new();

const VERT: &str = "
void main() {
    vec2 p = vec2(float((gl_VertexID & 1) * 4 - 1), float((gl_VertexID >> 1) * 4 - 1));
    gl_Position = vec4(p, 0.0, 1.0);
}";

const FRAG: &str = "
precision highp float;
uniform sampler2D u_tex;
uniform vec4 u_src;  // copied region, in pixels
uniform vec4 u_rect; // surface, in pixels
uniform vec3 u_opt;  // corner radius, pixels per point, opacity
out vec4 color;
void main() {
    vec2 p = gl_FragCoord.xy;
    vec3 sum = vec3(0.0);
    float total = 0.0;
    float lod = 2.5 + log2(max(u_opt.y, 1.0));
    for (int y = -4; y <= 4; y++) {
        for (int x = -4; x <= 4; x++) {
            vec2 o = vec2(float(x), float(y));
            float w = exp(-dot(o, o) / 7.0);
            sum += w * textureLod(u_tex, (p + o * 6.0 * u_opt.y - u_src.xy) / u_src.zw, lod).rgb;
            total += w;
        }
    }
    vec3 c = sum / total;
    // A little extra saturation, as light picks up through thick glass.
    c = clamp(mix(vec3(dot(c, vec3(0.299, 0.587, 0.114))), c, 1.35), 0.0, 1.0);
    vec2 half_size = u_rect.zw * 0.5;
    vec2 q = abs(p - u_rect.xy - half_size) - half_size + u_opt.x;
    float d = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - u_opt.x;
    color = vec4(c, 1.0) * clamp(0.5 - d, 0.0, 1.0) * u_opt.z;
}";

unsafe fn build(gl: &glow::Context) -> Result<Gpu, String> {
    let v = ShaderVersion::get(gl);
    if !v.is_new_shader_interface() {
        return Err("needs OpenGL 3".into());
    }
    unsafe {
        let program = gl.create_program()?;
        for (kind, src) in [(glow::VERTEX_SHADER, VERT), (glow::FRAGMENT_SHADER, FRAG)] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{}\n{src}", v.version_declaration()));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            gl.delete_shader(s);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        let texture = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(texture));
        for (k, x) in [
            (glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR),
            (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, k, x as i32);
        }
        Ok(Gpu { program, texture, vao: gl.create_vertex_array()? })
    }
}

fn blur(rect: Rect, radius: f32, opacity: f32) -> Shape {
    let draw = move |info: egui::PaintCallbackInfo, painter: &egui_glow::Painter| {
        let gl = painter.gl();
        let gpu = GPU.get_or_init(|| unsafe { build(gl) }.inspect_err(|e| eprintln!("Glass blur is off: {e}")).ok());
        let Some(g) = gpu else { return };
        let v = info.viewport_in_pixels();
        let [sw, sh] = info.screen_size_px.map(|x| x as i32);
        let k = info.pixels_per_point;
        // Copy a little more than the surface so its edges blur with their surroundings.
        let pad = (32.0 * k) as i32;
        let (x0, y0) = ((v.left_px - pad).max(0), (v.from_bottom_px - pad).max(0));
        let (x1, y1) = ((v.left_px + v.width_px + pad).min(sw), (v.from_bottom_px + v.height_px + pad).min(sh));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        unsafe {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(g.texture));
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA, x0, y0, x1 - x0, y1 - y0, 0);
            gl.generate_mipmap(glow::TEXTURE_2D);
            gl.use_program(Some(g.program));
            let at = |n| gl.get_uniform_location(g.program, n);
            gl.uniform_1_i32(at("u_tex").as_ref(), 0);
            gl.uniform_4_f32(at("u_src").as_ref(), x0 as f32, y0 as f32, (x1 - x0) as f32, (y1 - y0) as f32);
            gl.uniform_4_f32(at("u_rect").as_ref(), v.left_px as f32, v.from_bottom_px as f32, v.width_px as f32, v.height_px as f32);
            gl.uniform_3_f32(at("u_opt").as_ref(), radius * k, k, opacity);
            gl.bind_vertex_array(Some(g.vao));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    };
    Shape::Callback(PaintCallback { rect, callback: Arc::new(CallbackFn::new(draw)) })
}
