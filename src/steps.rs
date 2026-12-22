//! Non-destructive edit stack.
//!
//! Every tool commits an `EditStep`. A preview (or full-resolution export) is
//! produced by replaying the stack on the base image, which gives free
//! undo/redo and consistent behavior between preview and export.

use crate::filters::*;
use fontdue::{Font, FontSettings};
use image::RgbaImage;
use std::sync::{Arc, OnceLock};

const TEXT_FONT_REGULAR: &[u8] = include_bytes!("../assets/Montserrat-Regular.ttf");
const TEXT_FONT_BOLD: &[u8] = include_bytes!("../assets/Montserrat-Bold.ttf");

fn font_regular() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| Font::from_bytes(TEXT_FONT_REGULAR, FontSettings::default()).expect("regular font"))
}
fn font_bold() -> &'static Font {
    static F: OnceLock<Font> = OnceLock::new();
    F.get_or_init(|| Font::from_bytes(TEXT_FONT_BOLD, FontSettings::default()).expect("bold font"))
}

// ============================================================
// Parameter types
// ============================================================

#[derive(Clone, Debug)]
pub struct Stroke {
    pub x: f32,
    pub y: f32,
    /// Radius relative to the image's larger dimension
    pub r: f32,
}

#[derive(Clone, Debug)]
pub struct CurvesSpec {
    /// 0 = RGB composite, 1 = R, 2 = G, 3 = B
    pub channel: usize,
    /// Control points in 0..=1 (input, output)
    pub points: Vec<[f32; 2]>,
}

impl Default for CurvesSpec {
    fn default() -> Self {
        CurvesSpec { channel: 0, points: vec![[0.0, 0.0], [1.0, 1.0]] }
    }
}

#[derive(Clone, Debug)]
pub struct TextParams {
    pub text: String,
    /// Anchor (center of text block), normalized 0..1
    pub x: f32,
    pub y: f32,
    /// Font size as a fraction of image height
    pub size: f32,
    pub color: [u8; 3],
    pub bold: bool,
    pub opacity: f32,
    pub shadow: bool,
}

impl Default for TextParams {
    fn default() -> Self {
        TextParams {
            text: "OpenSeed".into(),
            x: 0.5,
            y: 0.5,
            size: 0.09,
            color: [255, 255, 255],
            bold: true,
            opacity: 1.0,
            shadow: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct FrameParams {
    /// Border thickness as a fraction of the smaller image dimension
    pub thickness: f32,
    pub color: [u8; 3],
    /// 0 = solid, 1 = double line
    pub style: usize,
}

impl Default for FrameParams {
    fn default() -> Self {
        FrameParams { thickness: 0.035, color: [245, 245, 247], style: 0 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BrushParams {
    /// -100..=100
    pub brightness: f32,
    pub saturation: f32,
    pub temperature: f32,
}

#[derive(Clone, Debug)]
pub enum EditStep {
    Tune(TuneParams),
    Detail(DetailParams),
    Curves(CurvesSpec),
    WhiteBalance(WhiteBalanceParams),
    Crop {
        /// Normalized crop rect [x0, y0, x1, y1] applied after rotation
        rect: [f32; 4],
        quarter_turns: i32,
        flip_h: bool,
        flip_v: bool,
        straighten: f32,
    },
    Vignette(VignetteParams),
    Selective(SelectiveParams),
    Healing {
        strokes: Vec<Stroke>,
    },
    Brush {
        strokes: Vec<Stroke>,
        params: BrushParams,
    },
    Text(TextParams),
    Frames(FrameParams),
    Look {
        look: Look,
        strength: f32,
    },
    BlackWhite {
        params: BlackWhiteParams,
    },
    Hdr {
        strength: f32,
    },
    Glow {
        glow: f32,
        warmth: f32,
    },
    Drama {
        texture: f32,
        brightness: f32,
        saturation: f32,
    },
    GrainyFilm {
        grain: f32,
        style: usize,
    },
    Vintage {
        style: usize,
        intensity: f32,
    },
    Retrolux {
        style: usize,
        intensity: f32,
    },
    Grunge {
        style: usize,
        strength: f32,
    },
    Noir {
        contrast: f32,
        grain: f32,
        vignette: f32,
    },
    LensFlare {
        style: usize,
        strength: f32,
        x: f32,
        y: f32,
    },
    LensBlur {
        strength: f32,
        transition: f32,
        shape: usize,
        center: [f32; 2],
    },
    DoubleExposure {
        img: Arc<RgbaImage>,
        opacity: f32,
        /// 0 screen, 1 multiply, 2 overlay, 3 lighten, 4 add
        mode: usize,
    },
    Expand {
        left: f32,
        right: f32,
        top: f32,
        bottom: f32,
    },
    Tonality(crate::extra::TonalityParams),
    ColorMixer(crate::extra::ColorMixerParams),
    Perspective(crate::extra::PerspectiveParams),
    Bloom {
        amount: f32,
        radius: f32,
    },
    Halation {
        amount: f32,
        radius: f32,
    },
    Portrait {
        smooth: f32,
        glow: f32,
        warmth: f32,
    },
}

impl EditStep {
    /// Human-readable label for the history list.
    pub fn label(&self) -> &'static str {
        match self {
            EditStep::Tune(_) => "Tune Image",
            EditStep::Detail(_) => "Details",
            EditStep::Curves(_) => "Curves",
            EditStep::WhiteBalance(_) => "White Balance",
            EditStep::Crop { .. } => "Crop / Rotate",
            EditStep::Vignette(_) => "Vignette",
            EditStep::Selective(_) => "Selective",
            EditStep::Healing { .. } => "Healing",
            EditStep::Brush { .. } => "Brush",
            EditStep::Text(_) => "Text",
            EditStep::Frames(_) => "Frames",
            EditStep::Look { .. } => "Look",
            EditStep::BlackWhite { .. } => "Black & White",
            EditStep::Hdr { .. } => "HDR Scape",
            EditStep::Glow { .. } => "Glamour Glow",
            EditStep::Drama { .. } => "Drama",
            EditStep::GrainyFilm { .. } => "Grainy Film",
            EditStep::Vintage { .. } => "Vintage",
            EditStep::Retrolux { .. } => "Retrolux",
            EditStep::Grunge { .. } => "Grunge",
            EditStep::Noir { .. } => "Noir",
            EditStep::LensFlare { .. } => "Lens Flare",
            EditStep::LensBlur { .. } => "Lens Blur",
            EditStep::DoubleExposure { .. } => "Double Exposure",
            EditStep::Expand { .. } => "Expand",
            EditStep::Portrait { .. } => "Portrait",
            EditStep::Tonality(_) => "Tonality",
            EditStep::ColorMixer(_) => "Color Mixer",
            EditStep::Perspective(_) => "Perspective",
            EditStep::Bloom { .. } => "Bloom",
            EditStep::Halation { .. } => "Halation",
        }
    }
}

// ============================================================
// Replay entry points
// ============================================================

/// Build the edited image at preview resolution (or full resolution when
/// `max_dim` is None). Returns the linear image.
pub fn build_linear(base: &RgbaImage, steps: &[EditStep], max_dim: Option<u32>) -> LinearImage {
    let (mut w, mut h) = (base.width(), base.height());
    let mut src: std::borrow::Cow<RgbaImage> = std::borrow::Cow::Borrowed(base);
    if let Some(m) = max_dim {
        if w.max(h) > m {
            let s = m as f32 / w.max(h) as f32;
            w = ((w as f32 * s).round() as u32).max(1);
            h = ((h as f32 * s).round() as u32).max(1);
            src = std::borrow::Cow::Owned(image::imageops::resize(
                base,
                w,
                h,
                image::imageops::FilterType::Triangle,
            ));
        }
    }
    let mut img = LinearImage::from_rgba8(w, h, src.as_raw());
    for step in steps {
        img = apply_step(img, step);
    }
    img
}

pub fn linear_to_rgba(img: &LinearImage) -> RgbaImage {
    let data = img.to_rgba8();
    RgbaImage::from_raw(img.width, img.height, data).expect("rgba buffer size")
}

/// Convert a linear preview to RGBA8 bytes.
pub fn linear_to_rgba_vec(img: &LinearImage) -> Vec<u8> {
    img.to_rgba8()
}

/// Compute the output pixel dimensions after replaying `steps` on a `w`×`h`
/// image without doing any pixel work. Used for the Export dialog's live size
/// readout (crop, rotate, expand and frames all change the canvas size).
pub fn output_dims(mut w: u32, mut h: u32, steps: &[EditStep]) -> (u32, u32) {
    for step in steps {
        match step {
            EditStep::Crop { rect, quarter_turns, .. } => {
                if quarter_turns.rem_euclid(4) % 2 == 1 {
                    std::mem::swap(&mut w, &mut h);
                }
                let x0 = (rect[0].clamp(0.0, 0.99) * w as f32).floor() as u32;
                let y0 = (rect[1].clamp(0.0, 0.99) * h as f32).floor() as u32;
                let x1 = ((rect[2].clamp(0.01, 1.0) * w as f32).ceil() as u32).max(x0 + 2).min(w);
                let y1 = ((rect[3].clamp(0.01, 1.0) * h as f32).ceil() as u32).max(y0 + 2).min(h);
                w = x1.saturating_sub(x0).max(1);
                h = y1.saturating_sub(y0).max(1);
            }
            EditStep::Expand { left, right, top, bottom } => {
                let (wi, hi) = (w as i32, h as i32);
                let el = (left.clamp(0.0, 1.0) * wi as f32).round() as i32;
                let er = (right.clamp(0.0, 1.0) * wi as f32).round() as i32;
                let et = (top.clamp(0.0, 1.0) * hi as f32).round() as i32;
                let eb = (bottom.clamp(0.0, 1.0) * hi as f32).round() as i32;
                w = (wi + el + er).max(1) as u32;
                h = (hi + et + eb).max(1) as u32;
            }
            EditStep::Frames(f) => {
                let min_dim = w.min(h) as f32;
                let t = (f.thickness.clamp(0.0, 0.3) * min_dim).round() as i32;
                if t > 0 {
                    w = (w as i32 + 2 * t).max(1) as u32;
                    h = (h as i32 + 2 * t).max(1) as u32;
                }
            }
            _ => {}
        }
    }
    (w, h)
}

pub fn apply_step(mut img: LinearImage, step: &EditStep) -> LinearImage {
    match step {
        EditStep::Tune(p) => apply_tune(&mut img, p),
        EditStep::Detail(p) => apply_detail(&mut img, p),
        EditStep::Curves(spec) => apply_curve_spec(&mut img, spec),
        EditStep::WhiteBalance(p) => apply_white_balance(&mut img, p),
        EditStep::Crop { rect, quarter_turns, flip_h, flip_v, straighten } => {
            img = apply_crop_transform(img, *rect, *quarter_turns, *flip_h, *flip_v, *straighten);
        }
        EditStep::Vignette(p) => apply_vignette(&mut img, p),
        EditStep::Selective(p) => apply_selective(&mut img, p),
        EditStep::Healing { strokes } => apply_healing(&mut img, strokes),
        EditStep::Brush { strokes, params } => apply_brush(&mut img, strokes, params),
        EditStep::Text(t) => apply_text_overlay(&mut img, t),
        EditStep::Frames(f) => img = apply_frame(img, f),
        EditStep::Look { look, strength } => apply_look_strength(&mut img, *look, *strength),
        EditStep::BlackWhite { params } => apply_black_white(&mut img, params),
        EditStep::Hdr { strength } => apply_hdr(&mut img, &HdrParams { strength: *strength }),
        EditStep::Glow { glow, warmth } => {
            apply_glow(&mut img, &GlowParams { glow: *glow, warmth: *warmth })
        }
        EditStep::Drama { texture, brightness, saturation } => apply_drama(
            &mut img,
            &DramaParams { texture: *texture, brightness: *brightness, saturation: *saturation },
        ),
        EditStep::GrainyFilm { grain, style } => {
            // Each film style also carries a subtle monochrome/colour grade.
            apply_grainy_film_style(&mut img, *style, 60.0);
            apply_grain(&mut img, &GrainParams { grain: *grain, style: *style as u32 });
        }
        EditStep::Vintage { style, intensity } => {
            apply_vintage(&mut img, &VintageParams { style: *style as u32, intensity: *intensity })
        }
        EditStep::Retrolux { style, intensity } => apply_retrolux(&mut img, *style, *intensity),
        EditStep::Grunge { style, strength } => apply_grunge(&mut img, *style, *strength),
        EditStep::Noir { contrast, grain, vignette } => {
            apply_noir(&mut img, *contrast, *grain, *vignette)
        }
        EditStep::LensFlare { style, strength, x, y } => {
            apply_lens_flare(&mut img, *style, *strength, *x, *y)
        }
        EditStep::LensBlur { strength, transition, shape, center } => {
            apply_lens_blur(&mut img, *strength, *transition, *shape, *center)
        }
        EditStep::DoubleExposure { img: second, opacity, mode } => {
            apply_double_exposure(&mut img, second, *opacity, *mode)
        }
        EditStep::Expand { left, right, top, bottom } => {
            img = apply_expand(img, *left, *right, *top, *bottom)
        }
        EditStep::Portrait { smooth, glow, warmth } => apply_portrait(&mut img, *smooth, *glow, *warmth),
        EditStep::Tonality(p) => crate::extra::apply_tonality(&mut img, p),
        EditStep::ColorMixer(p) => crate::extra::apply_color_mixer(&mut img, p),
        EditStep::Perspective(p) => img = crate::extra::apply_perspective(img, p),
        EditStep::Bloom { amount, radius } => crate::extra::apply_bloom(&mut img, *amount, *radius),
        EditStep::Halation { amount, radius } => crate::extra::apply_halation(&mut img, *amount, *radius),
    }
    img
}

// ============================================================
// Curves
// ============================================================

fn apply_curve_spec(img: &mut LinearImage, spec: &CurvesSpec) {
    let ident: Vec<(f32, f32)> = vec![(0.0, 0.0), (1.0, 1.0)];
    let mut pts: Vec<(f32, f32)> = spec.points.iter().map(|p| (p[0], p[1])).collect();
    if pts.len() < 2 {
        pts = vec![(0.0, 0.0), (1.0, 1.0)];
    }
    let curve = match spec.channel {
        0 => Curve::from_points(&pts, &pts, &pts),
        1 => Curve::from_points(&pts, &ident, &ident),
        2 => Curve::from_points(&ident, &pts, &ident),
        _ => Curve::from_points(&ident, &ident, &pts),
    };
    curve.apply(img);
}

// ============================================================
// Look with strength
// ============================================================

fn apply_look_strength(img: &mut LinearImage, look: Look, strength: f32) {
    let s = (strength / 100.0).clamp(0.0, 1.0);
    if s <= 0.001 {
        return;
    }
    if s >= 0.999 {
        look.apply(img);
        return;
    }
    let original = img.data.clone();
    look.apply(img);
    for (px, orig) in img.data.iter_mut().zip(original.iter()) {
        for c in 0..3 {
            px[c] = orig[c] + (px[c] - orig[c]) * s;
        }
    }
}

// ============================================================
// Geometry: rotate / flip / straighten / crop / expand
// ============================================================

pub(crate) fn sample_bilinear(img: &LinearImage, fx: f32, fy: f32) -> [f32; 3] {
    let x = fx.clamp(0.0, img.width as f32 - 1.0);
    let y = fy.clamp(0.0, img.height as f32 - 1.0);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(img.width - 1);
    let y1 = (y0 + 1).min(img.height - 1);
    let tx = x - x0 as f32;
    let ty = y - y0 as f32;
    let p00 = img.pixel(x0, y0);
    let p10 = img.pixel(x1, y0);
    let p01 = img.pixel(x0, y1);
    let p11 = img.pixel(x1, y1);
    let mut o = [0.0f32; 3];
    for c in 0..3 {
        let top = p00[c] * (1.0 - tx) + p10[c] * tx;
        let bot = p01[c] * (1.0 - tx) + p11[c] * tx;
        o[c] = top * (1.0 - ty) + bot * ty;
    }
    o
}

pub fn rotate_quarters(img: LinearImage, turns: i32) -> LinearImage {
    match turns.rem_euclid(4) {
        0 => img,
        1 => {
            let mut out = LinearImage::new(img.height, img.width);
            for ny in 0..out.height {
                for nx in 0..out.width {
                    let p = img.pixel(ny, img.height - 1 - nx);
                    out.set_pixel(nx, ny, p);
                }
            }
            out
        }
        2 => {
            let mut out = LinearImage::new(img.width, img.height);
            for y in 0..img.height {
                for x in 0..img.width {
                    let p = img.pixel(img.width - 1 - x, img.height - 1 - y);
                    out.set_pixel(x, y, p);
                }
            }
            out
        }
        _ => {
            let mut out = LinearImage::new(img.height, img.width);
            for ny in 0..out.height {
                for nx in 0..out.width {
                    let p = img.pixel(img.width - 1 - ny, nx);
                    out.set_pixel(nx, ny, p);
                }
            }
            out
        }
    }
}

pub fn flip_img(img: LinearImage, flip_h: bool, flip_v: bool) -> LinearImage {
    if !flip_h && !flip_v {
        return img;
    }
    let mut out = LinearImage::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            let sx = if flip_h { img.width - 1 - x } else { x };
            let sy = if flip_v { img.height - 1 - y } else { y };
            let p = img.pixel(sx, sy);
            out.set_pixel(x, y, p);
        }
    }
    out
}

pub fn straighten(img: LinearImage, deg: f32) -> LinearImage {
    if deg.abs() < 0.01 {
        return img;
    }
    let (s, c) = deg.to_radians().sin_cos();
    let w = img.width as f32;
    let h = img.height as f32;
    let cx = (w - 1.0) * 0.5;
    let cy = (h - 1.0) * 0.5;
    // Zoom in just enough that the rotated source still covers the output
    // frame, so no smeared clamped edges appear in the corners.
    let zoom = (c.abs() + s.abs() * (h / w).max(w / h)).max(1.0);
    let inv = 1.0 / zoom;
    let mut out = LinearImage::new(img.width, img.height);
    for y in 0..img.height {
        for x in 0..img.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let sx = cx + (dx * c - dy * s) * inv;
            let sy = cy + (dx * s + dy * c) * inv;
            let p = sample_bilinear(&img, sx, sy);
            out.set_pixel(x, y, p);
        }
    }
    out
}

fn crop(img: &LinearImage, rect: [f32; 4]) -> LinearImage {
    let x0 = (rect[0].clamp(0.0, 0.99) * img.width as f32).floor() as u32;
    let y0 = (rect[1].clamp(0.0, 0.99) * img.height as f32).floor() as u32;
    let x1 = ((rect[2].clamp(0.01, 1.0) * img.width as f32).ceil() as u32).max(x0 + 2).min(img.width);
    let y1 = ((rect[3].clamp(0.01, 1.0) * img.height as f32).ceil() as u32).max(y0 + 2).min(img.height);
    let nw = x1.saturating_sub(x0).max(1);
    let nh = y1.saturating_sub(y0).max(1);
    let mut out = LinearImage::new(nw, nh);
    for y in 0..nh {
        for x in 0..nw {
            let p = img.pixel((x0 + x).min(img.width - 1), (y0 + y).min(img.height - 1));
            out.set_pixel(x, y, p);
        }
    }
    out
}

pub fn apply_crop_transform(
    img: LinearImage,
    rect: [f32; 4],
    quarter_turns: i32,
    flip_h: bool,
    flip_v: bool,
    straighten_deg: f32,
) -> LinearImage {
    let mut img = rotate_quarters(img, quarter_turns);
    img = straighten(img, straighten_deg);
    img = flip_img(img, flip_h, flip_v);
    crop(&img, rect)
}

fn reflect_coord(mut v: i32, n: i32) -> i32 {
    if n <= 1 {
        return 0;
    }
    let period = 2 * (n - 1);
    v = v.rem_euclid(period);
    if v >= n {
        period - v
    } else {
        v
    }
}

pub fn apply_expand(img: LinearImage, left: f32, right: f32, top: f32, bottom: f32) -> LinearImage {
    let w = img.width as i32;
    let h = img.height as i32;
    let el = (left.clamp(0.0, 1.0) * w as f32).round() as i32;
    let er = (right.clamp(0.0, 1.0) * w as f32).round() as i32;
    let et = (top.clamp(0.0, 1.0) * h as f32).round() as i32;
    let eb = (bottom.clamp(0.0, 1.0) * h as f32).round() as i32;
    if el + er + et + eb == 0 {
        return img;
    }
    let nw = w + el + er;
    let nh = h + et + eb;
    let mut out = LinearImage::new(nw as u32, nh as u32);
    for y in 0..nh {
        for x in 0..nw {
            let sx = reflect_coord(x - el, w);
            let sy = reflect_coord(y - et, h);
            let p = img.pixel(sx as u32, sy as u32);
            out.set_pixel(x as u32, y as u32, p);
        }
    }
    out
}

// ============================================================
// Blur (separable box blur, 2 passes ~ gaussian)
// ============================================================

pub fn box_blur(img: &LinearImage, radius: u32) -> LinearImage {
    if radius == 0 || img.width < 2 || img.height < 2 {
        return LinearImage { width: img.width, height: img.height, data: img.data.clone() };
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let r = radius as i32;
    let mut cur = img.data.clone();
    let mut tmp = vec![[0.0f32; 3]; cur.len()];
    let div = (2 * r + 1) as f32;
    for _ in 0..2 {
        // horizontal: cur -> tmp
        for y in 0..h {
            let row = y * w;
            let mut acc = [0.0f32; 3];
            for k in -r..=r {
                let p = cur[(row + k.clamp(0, w - 1)) as usize];
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
            }
            for x in 0..w {
                tmp[(row + x) as usize] = [acc[0] / div, acc[1] / div, acc[2] / div];
                let out = cur[(row + (x - r).clamp(0, w - 1)) as usize];
                let inn = cur[(row + (x + r + 1).clamp(0, w - 1)) as usize];
                acc[0] += inn[0] - out[0];
                acc[1] += inn[1] - out[1];
                acc[2] += inn[2] - out[2];
            }
        }
        // vertical: tmp -> cur
        for x in 0..w {
            let mut acc = [0.0f32; 3];
            for k in -r..=r {
                let p = tmp[(k.clamp(0, h - 1) * w + x) as usize];
                acc[0] += p[0];
                acc[1] += p[1];
                acc[2] += p[2];
            }
            for y in 0..h {
                cur[(y * w + x) as usize] = [acc[0] / div, acc[1] / div, acc[2] / div];
                let out = tmp[((y - r).clamp(0, h - 1) * w + x) as usize];
                let inn = tmp[((y + r + 1).clamp(0, h - 1) * w + x) as usize];
                acc[0] += inn[0] - out[0];
                acc[1] += inn[1] - out[1];
                acc[2] += inn[2] - out[2];
            }
        }
    }
    LinearImage { width: img.width, height: img.height, data: cur }
}

// ============================================================
// Healing
// ============================================================

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn apply_healing(img: &mut LinearImage, strokes: &[Stroke]) {
    if strokes.is_empty() {
        return;
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let maxdim = w.max(h) as f32;
    let src = img.data.clone();
    for s in strokes {
        let cx = s.x * w as f32;
        let cy = s.y * h as f32;
        let r = (s.r * maxdim).max(2.0);
        let x0 = ((cx - r).floor() as i32).max(0);
        let x1 = ((cx + r).ceil() as i32).min(w - 1);
        let y0 = ((cy - r).floor() as i32).max(0);
        let y1 = ((cy + r).ceil() as i32).min(h - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                if d > r {
                    continue;
                }
                let (ux, uy) = if d > 0.001 { (dx / d, dy / d) } else { (0.0, -1.0) };
                // Sample from the ring just outside the stroke (clone-like smear)
                let sx = (cx + ux * r * 1.2).round() as i32;
                let sy = (cy + uy * r * 1.2).round() as i32;
                let sample = src[(sy.clamp(0, h - 1) * w + sx.clamp(0, w - 1)) as usize];
                let weight = 1.0 - smoothstep(0.78 * r, r, d);
                let idx = (y * w + x) as usize;
                let orig = img.data[idx];
                img.data[idx] = [
                    orig[0] + (sample[0] - orig[0]) * weight,
                    orig[1] + (sample[1] - orig[1]) * weight,
                    orig[2] + (sample[2] - orig[2]) * weight,
                ];
            }
        }
    }
}

// ============================================================
// Brush
// ============================================================

pub fn apply_brush(img: &mut LinearImage, strokes: &[Stroke], p: &BrushParams) {
    if strokes.is_empty() {
        return;
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let maxdim = w.max(h) as f32;
    let gain = 1.0 + p.brightness / 100.0 * 0.8;
    let sat = 1.0 + p.saturation / 100.0;
    let warmth = p.temperature / 100.0;
    for s in strokes {
        let cx = s.x * w as f32;
        let cy = s.y * h as f32;
        let r = (s.r * maxdim).max(2.0);
        let x0 = ((cx - r).floor() as i32).max(0);
        let x1 = ((cx + r).ceil() as i32).min(w - 1);
        let y0 = ((cy - r).floor() as i32).max(0);
        let y1 = ((cy + r).ceil() as i32).min(h - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let d = (dx * dx + dy * dy).sqrt();
                if d > r {
                    continue;
                }
                let wgt = 1.0 - smoothstep(0.6 * r, r, d);
                let idx = (y * w + x) as usize;
                let orig = img.data[idx];
                let mut out = [orig[0] * gain, orig[1] * gain, orig[2] * gain];
                if (sat - 1.0).abs() > 1e-4 {
                    let l = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
                    for c in out.iter_mut() {
                        *c = (l + (*c - l) * sat).max(0.0);
                    }
                }
                if warmth.abs() > 1e-4 {
                    out[0] = (out[0] * (1.0 + warmth * 0.25)).max(0.0);
                    out[2] = (out[2] * (1.0 - warmth * 0.25)).max(0.0);
                }
                img.data[idx] = [
                    orig[0] + (out[0] - orig[0]) * wgt,
                    orig[1] + (out[1] - orig[1]) * wgt,
                    orig[2] + (out[2] - orig[2]) * wgt,
                ];
            }
        }
    }
}

// ============================================================
// Text overlay
// ============================================================

#[inline]
fn blend_px(img: &mut LinearImage, x: i32, y: i32, color: [f32; 3], a: f32) {
    if a <= 0.0 || x < 0 || y < 0 || x >= img.width as i32 || y >= img.height as i32 {
        return;
    }
    let idx = (y as u32 * img.width + x as u32) as usize;
    let px = &mut img.data[idx];
    for c in 0..3 {
        px[c] = px[c] * (1.0 - a) + color[c] * a;
    }
}

fn lin_color(c: [u8; 3]) -> [f32; 3] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2])]
}

pub fn apply_text_overlay(img: &mut LinearImage, t: &TextParams) {
    if t.text.is_empty() {
        return;
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let font = if t.bold { font_bold() } else { font_regular() };
    let px = (t.size * h as f32).clamp(6.0, 3000.0);
    let lines: Vec<&str> = t.text.split('\n').collect();
    let line_h = px * 1.22;
    let widths: Vec<f32> = lines
        .iter()
        .map(|l| l.chars().map(|c| font.metrics(c, px).advance_width).sum::<f32>())
        .collect();
    let block_h = line_h * lines.len() as f32;
    let cx = t.x * w as f32;
    let cy = t.y * h as f32;
    let color = lin_color(t.color);
    let opacity = t.opacity.clamp(0.0, 1.0);
    let ascent = font
        .horizontal_line_metrics(px)
        .map(|m| m.ascent)
        .unwrap_or(px * 0.8);
    let shadow_off = (px * 0.045).max(1.0).round() as i32;
    for (li, line) in lines.iter().enumerate() {
        let mut pen = cx - widths[li] * 0.5;
        let baseline = cy - block_h * 0.5 + li as f32 * line_h + ascent;
        for ch in line.chars() {
            let (m, bits) = font.rasterize(ch, px);
            if m.width == 0 || m.height == 0 {
                pen += m.advance_width;
                continue;
            }
            let gx0 = (pen + m.xmin as f32).round() as i32;
            let gy0 = (baseline - m.ymin as f32 - m.height as f32).round() as i32;
            for gy in 0..m.height {
                for gx in 0..m.width {
                    let cov = bits[gy * m.width + gx];
                    if cov == 0 {
                        continue;
                    }
                    let x = gx0 + gx as i32;
                    let y = gy0 + gy as i32;
                    let a = (cov as f32 / 255.0) * opacity;
                    if t.shadow {
                        blend_px(img, x + shadow_off, y + shadow_off, [0.0, 0.0, 0.0], a * 0.6);
                    }
                    blend_px(img, x, y, color, a);
                }
            }
            pen += m.advance_width;
        }
    }
}

// ============================================================
// Frames
// ============================================================

pub fn apply_frame(img: LinearImage, f: &FrameParams) -> LinearImage {
    let w = img.width as i32;
    let h = img.height as i32;
    let min_dim = w.min(h) as f32;
    let t = ((f.thickness.clamp(0.0, 0.3)) * min_dim).round() as i32;
    if t <= 0 {
        return img;
    }
    let nw = w + 2 * t;
    let nh = h + 2 * t;
    let border = lin_color(f.color);
    let mut out = LinearImage::new(nw as u32, nh as u32);
    for px in out.data.iter_mut() {
        *px = border;
    }
    for y in 0..h {
        for x in 0..w {
            let p = img.pixel(x as u32, y as u32);
            out.set_pixel((x + t) as u32, (y + t) as u32, p);
        }
    }
    if f.style == 1 {
        // Double line: thin inset accent line
        let line_w = (t as f32 * 0.18).round().max(1.0) as i32;
        let inner = border.map(|c| c * 0.25);
        let gap = (t as f32 * 0.28).round().max(1.0) as i32;
        for lw in 0..line_w {
            let inset = t + gap + lw;
            for x in inset..nw - inset {
                out.set_pixel(x as u32, inset as u32, inner);
                out.set_pixel(x as u32, (nh - 1 - inset) as u32, inner);
            }
            for y in inset..nh - inset {
                out.set_pixel(inset as u32, y as u32, inner);
                out.set_pixel((nw - 1 - inset) as u32, y as u32, inner);
            }
        }
    }
    out
}

// ============================================================
// Lens blur
// ============================================================

pub fn apply_lens_blur(img: &mut LinearImage, strength: f32, transition: f32, shape: usize, center: [f32; 2]) {
    if strength <= 0.5 {
        return;
    }
    let min_dim = img.width.min(img.height) as f32;
    let radius = ((strength / 100.0) * min_dim * 0.06).round().max(1.0) as u32;
    let blurred = box_blur(img, radius);
    let (w, h) = (img.width as f32, img.height as f32);
    let cx = w * center[0];
    let cy = h * center[1];
    let maxr = (w * w * 0.25 + h * h * 0.25).sqrt().max(1.0);
    let start = (1.0 - (0.15 + 0.8 * (transition / 100.0))).clamp(0.0, 0.95);
    let span = (1.0 - start).max(0.05);
    for y in 0..img.height {
        for x in 0..img.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let d = match shape {
                0 => (dx * dx + dy * dy).sqrt() / maxr,
                1 => dy.abs() / (h * 0.5).max(1.0),
                _ => (dx * dx + dy * dy).sqrt() / (min_dim * 0.5).max(1.0),
            };
            let t = ((d - start) / span).clamp(0.0, 1.0);
            let m = t * t * (3.0 - 2.0 * t);
            if m <= 0.001 {
                continue;
            }
            let idx = (y * img.width + x) as usize;
            let a = img.data[idx];
            let b = blurred.data[idx];
            img.data[idx] = [
                a[0] + (b[0] - a[0]) * m,
                a[1] + (b[1] - a[1]) * m,
                a[2] + (b[2] - a[2]) * m,
            ];
        }
    }
}

// ============================================================
// Double exposure
// ============================================================

pub fn apply_double_exposure(img: &mut LinearImage, second: &RgbaImage, opacity: f32, mode: usize) {
    let a = (opacity / 100.0).clamp(0.0, 1.0);
    if a <= 0.001 {
        return;
    }
    let resized = image::imageops::resize(second, img.width, img.height, image::imageops::FilterType::Triangle);
    let raw = resized.as_raw();
    for (i, px) in img.data.iter_mut().enumerate() {
        let o = i * 4;
        let s = [
            srgb_to_linear(raw[o]),
            srgb_to_linear(raw[o + 1]),
            srgb_to_linear(raw[o + 2]),
        ];
        for c in 0..3 {
            let b = px[c];
            let sv = s[c];
            let blended = match mode {
                0 => 1.0 - (1.0 - b) * (1.0 - sv),                       // screen
                1 => b * sv,                                             // multiply
                2 => if b < 0.5 { 2.0 * b * sv } else { 1.0 - 2.0 * (1.0 - b) * (1.0 - sv) }, // overlay
                3 => b.max(sv),                                          // lighten
                _ => (b + sv).min(1.0),                                  // add
            };
            px[c] = b + (blended - b) * a;
        }
    }
}

// ============================================================
// Retrolux (vintage + light leak)
// ============================================================

pub fn apply_retrolux(img: &mut LinearImage, style: usize, intensity: f32) {
    let amt = (intensity / 100.0).clamp(0.0, 1.0);
    if amt <= 0.001 {
        return;
    }
    apply_vintage(
        img,
        &VintageParams { style: (style as u32) % 7, intensity: (intensity * 0.9).min(100.0) },
    );
    let (w, h) = (img.width as f32, img.height as f32);
    let leak_colors: [[f32; 3]; 4] = [
        [1.0, 0.45, 0.12], // warm orange
        [1.0, 0.25, 0.35], // red/pink
        [0.95, 0.75, 0.25], // golden
        [0.25, 0.75, 0.85], // teal
    ];
    let lc = leak_colors[style % 4];
    let flip = style % 2 == 1;
    for y in 0..img.height {
        for x in 0..img.width {
            let u = x as f32 / w;
            let v = y as f32 / h;
            // radial leak from right/left corner + diagonal streak
            let (lu, lv) = if flip { (1.0 - u, v) } else { (u, v) };
            let dx = lu - 1.0;
            let dy = lv - 0.15;
            let d = (dx * dx * 1.6 + dy * dy).sqrt();
            let mut leak = (1.0 - d / 0.85).max(0.0);
            leak *= leak;
            let streak = (((lu * 0.8 + lv * 0.6) * 6.0 + style as f32 * 0.7).sin() * 0.5 + 0.5).powf(3.0)
                * (1.0 - lu).max(0.0)
                * 0.25;
            let k = (leak + streak) * amt * 0.75;
            let idx = (y * img.width + x) as usize;
            let px = &mut img.data[idx];
            for c in 0..3 {
                px[c] = (px[c] + lc[c] * k * (0.35 + px[c])).min(1.5);
            }
        }
    }
}

// ============================================================
// Portraits / skin smoothing
// ============================================================

pub fn apply_portrait(img: &mut LinearImage, smooth: f32, glow: f32, warmth: f32) {
    let s = (smooth / 100.0).clamp(0.0, 1.0);
    if s > 0.001 {
        let radius = ((img.width.min(img.height) as f32) / 160.0).round().max(1.0) as u32;
        let blurred = box_blur(img, radius);
        for (px, b) in img.data.iter_mut().zip(blurred.data.iter()) {
            // Skin-tone-aware smoothing: stronger on warm, mid-bright pixels,
            // gentler on very dark or saturated pixels.
            let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            let skin = smoothstep(0.08, 0.3, l) * (1.0 - smoothstep(0.85, 1.0, l));
            let warm = ((px[0] - px[2]) * 4.0).clamp(0.0, 1.0);
            let w = s * (0.35 + 0.65 * skin * (0.5 + 0.5 * warm));
            for c in 0..3 {
                px[c] = px[c] + (b[c] - px[c]) * w;
            }
        }
    }
    if glow > 0.5 {
        apply_glow(img, &GlowParams { glow, warmth });
    } else if warmth.abs() > 0.01 {
        apply_white_balance(img, &WhiteBalanceParams { temperature: warmth, tint: 0.0 });
    }
}

// ============================================================
// Grainy film style grades
// ============================================================

pub fn apply_grainy_film_style(img: &mut LinearImage, style: usize, amount: f32) {
    match style % 6 {
        0 => {
            // B&W classic (Ilford-like)
            apply_black_white(img, &BlackWhiteParams { contrast: 18.0, ..Default::default() });
        }
        1 => {
            // Sepia / warm tone
            apply_black_white(
                img,
                &BlackWhiteParams { contrast: 25.0, tint: 35.0, ..Default::default() },
            );
        }
        2 => {
            // Kodak Gold-ish colour film
            apply_vintage(img, &VintageParams { style: 0, intensity: amount });
        }
        3 => {
            // Fuji-ish cool colour film
            apply_vintage(img, &VintageParams { style: 1, intensity: amount });
        }
        4 => {
            // Portrait film
            apply_vintage(img, &VintageParams { style: 3, intensity: amount });
        }
        _ => {
            // High contrast B&W
            apply_black_white(img, &BlackWhiteParams { contrast: 55.0, ..Default::default() });
        }
    }
}


// ============================================================
// Grunge (5 gritty styles)
// ============================================================

pub fn apply_grunge(img: &mut LinearImage, style: usize, strength: f32) {
    let amt = (strength / 100.0).clamp(0.0, 1.0);
    if amt <= 0.001 {
        return;
    }
    match style % 5 {
        0 => {
            // Grit: punchy contrast, muted colour, heavy grain + vignette
            apply_tune(
                img,
                &TuneParams {
                    contrast: 35.0 * amt,
                    saturation: -15.0 * amt,
                    ambiance: 25.0 * amt,
                    ..Default::default()
                },
            );
            apply_grain(img, &GrainParams { grain: 55.0 * amt, style: 1 });
            apply_vignette(img, &VignetteParams { amount: -65.0 * amt, size: 45.0 });
        }
        1 => {
            // Rust: warm, faded, brownish shadows
            apply_tune(
                img,
                &TuneParams {
                    contrast: 25.0 * amt,
                    saturation: -20.0 * amt,
                    warmth: 35.0 * amt,
                    ambiance: 20.0 * amt,
                    ..Default::default()
                },
            );
            apply_grain(img, &GrainParams { grain: 45.0 * amt, style: 2 });
            apply_vignette(img, &VignetteParams { amount: -55.0 * amt, size: 40.0 });
        }
        2 => {
            // Dust: washed-out vintage with large grain
            apply_vintage(img, &VintageParams { style: 3, intensity: 70.0 * amt });
            apply_tune(
                img,
                &TuneParams {
                    saturation: -30.0 * amt,
                    highlights: -20.0 * amt,
                    ..Default::default()
                },
            );
            apply_grain(img, &GrainParams { grain: 65.0 * amt, style: 3 });
        }
        3 => {
            // Ink: cool high-contrast monochrome
            apply_black_white(
                img,
                &BlackWhiteParams {
                    contrast: 45.0 * amt,
                    red_mix: -10.0 * amt,
                    blue_mix: 10.0 * amt,
                    ..Default::default()
                },
            );
            apply_white_balance(img, &WhiteBalanceParams { temperature: -25.0 * amt, tint: 0.0 });
            apply_grain(img, &GrainParams { grain: 50.0 * amt, style: 4 });
            apply_vignette(img, &VignetteParams { amount: -70.0 * amt, size: 40.0 });
        }
        _ => {
            // Ash: cool, desaturated, smoky
            apply_tune(
                img,
                &TuneParams {
                    saturation: -45.0 * amt,
                    contrast: 20.0 * amt,
                    highlights: -10.0 * amt,
                    ..Default::default()
                },
            );
            apply_white_balance(img, &WhiteBalanceParams { temperature: -20.0 * amt, tint: 0.0 });
            apply_grain(img, &GrainParams { grain: 40.0 * amt, style: 5 });
            apply_vignette(img, &VignetteParams { amount: -50.0 * amt, size: 50.0 });
        }
    }
}

// ============================================================
// Noir (high-contrast black & white)
// ============================================================

pub fn apply_noir(img: &mut LinearImage, contrast: f32, grain: f32, vignette: f32) {
    apply_black_white(img, &BlackWhiteParams { contrast, ..Default::default() });
    if grain > 0.01 {
        apply_grain(img, &GrainParams { grain, style: 2 });
    }
    if vignette.abs() > 0.01 {
        apply_vignette(img, &VignetteParams { amount: -vignette.abs(), size: 42.0 });
    }
}

// ============================================================
// Lens flare (synthetic light streaks + ghosts)
// ============================================================

pub fn apply_lens_flare(img: &mut LinearImage, style: usize, strength: f32, x: f32, y: f32) {
    let amt = (strength / 100.0).clamp(0.0, 1.0);
    if amt <= 0.001 {
        return;
    }
    let w = img.width as f32;
    let h = img.height as f32;
    let maxdim = w.max(h);
    let mindim = w.min(h);
    let fx = x.clamp(0.0, 1.0) * w;
    let fy = y.clamp(0.0, 1.0) * h;
    let colors: [[f32; 3]; 4] = [
        [1.0, 0.72, 0.36], // warm sun
        [0.55, 0.76, 1.0], // cool
        [1.0, 0.88, 0.55], // golden
        [0.86, 0.62, 1.0], // violet ghost
    ];
    let col = colors[style % 4];
    let core_sigma = 0.09 * mindim;
    let halo_r = 0.26 * mindim;
    let halo_sigma = 0.028 * mindim;
    // Ghosts sit along the line through the image centre from the flare.
    let cx = w * 0.5;
    let cy = h * 0.5;
    let ghosts: [(f32, f32, f32); 3] = [
        (-0.55, 0.045, 0.45),
        (-1.15, 0.075, 0.3),
        (-1.7, 0.035, 0.4),
    ];
    for py in 0..img.height {
        let dyf = py as f32 - fy;
        for px in 0..img.width {
            let dxf = px as f32 - fx;
            let d = (dxf * dxf + dyf * dyf).sqrt();
            // Core + soft bloom
            let mut k = (-d / core_sigma).exp() * 1.1 + (-d / (core_sigma * 3.2)).exp() * 0.35;
            // Halo ring
            let hd = d - halo_r;
            k += (-(hd * hd) / (2.0 * halo_sigma * halo_sigma)).exp() * 0.28;
            // Star streaks (horizontal, vertical, diagonals)
            let hstreak = (-(dyf * dyf) / (2.0 * (0.005 * mindim + 0.5).powi(2))).exp()
                * (-dxf.abs() / (0.42 * maxdim)).exp();
            let vstreak = (-(dxf * dxf) / (2.0 * (0.005 * mindim + 0.5).powi(2))).exp()
                * (-dyf.abs() / (0.42 * maxdim)).exp();
            let ang = dyf.atan2(dxf);
            let diag = ang * 4.0;
            let star = (diag.cos().abs()
                * (diag.sin().abs() * 0.6 + 0.4))
            .clamp(0.0, 1.0)
            .powf(10.0)
                * (-d / (0.34 * maxdim)).exp();
            k += hstreak * 0.55 + vstreak * 0.4 + star * 0.65;
            // Ghosts along the optical axis
            for (t, gr, ga) in ghosts {
                let gx = fx + (cx - fx) * t;
                let gy = fy + (cy - fy) * t;
                let gd = ((px as f32 - gx).powi(2) + (py as f32 - gy).powi(2)).sqrt();
                let rad = gr * mindim;
                let ring = (-((gd - rad) * (gd - rad)) / (2.0 * (rad * 0.18).powi(2))).exp();
                let fill = if gd < rad { 0.35 + 0.65 * (gd / rad).powi(2) } else { 0.0 };
                k += (ring * 0.4 + fill * 0.25) * ga;
            }
            if k <= 0.002 {
                continue;
            }
            let idx = (py * img.width + px) as usize;
            let pxv = &mut img.data[idx];
            let l = 0.2126 * pxv[0] + 0.7152 * pxv[1] + 0.0722 * pxv[2];
            // Screen-like brightening, stronger in darker areas
            let wgt = k * amt * (0.55 + 0.45 * (1.0 - l.min(1.0)));
            for c in 0..3 {
                pxv[c] = pxv[c] + col[c] * wgt * (0.4 + 0.6 * pxv[c]);
            }
        }
    }
}
