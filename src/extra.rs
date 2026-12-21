//! Extra tools: Tonality, Color Mixer, Perspective, Bloom, Halation.

use crate::filters::*;
use crate::steps::{box_blur, sample_bilinear};

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn luma(p: &[f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

fn perceptual(l: f32) -> f32 {
    l.max(0.0).powf(1.0 / 2.2)
}

/// Blur radius relative to the image size so preview and export match.
fn rel_radius(img: &LinearImage, frac: f32) -> u32 {
    ((img.width.max(img.height) as f32 * frac).round() as u32).max(1)
}

// ------------------------------------------------------------
// Tonality (tonal contrast per tonal range)
// ------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
pub struct TonalityParams {
    pub highlights: f32,
    pub midtones: f32,
    pub shadows: f32,
}

impl TonalityParams {
    pub fn is_identity(&self) -> bool {
        self.highlights.abs() < 0.01 && self.midtones.abs() < 0.01 && self.shadows.abs() < 0.01
    }
}

pub fn apply_tonality(img: &mut LinearImage, p: &TonalityParams) {
    if p.is_identity() {
        return;
    }
    let blur = box_blur(img, rel_radius(img, 0.03));
    for (px, bp) in img.data.iter_mut().zip(blur.data.iter()) {
        let l = luma(px);
        if l < 1e-5 {
            continue;
        }
        let lp = perceptual(l);
        let ws = 1.0 - smoothstep(0.0, 0.55, lp);
        let wh = smoothstep(0.45, 1.0, lp);
        let wm = (1.0 - ws - wh).max(0.0);
        let k = (p.shadows * ws + p.midtones * wm + p.highlights * wh) / 100.0;
        let detail = (l - luma(bp)).clamp(-0.4, 0.4);
        let nl = (l + detail * k * 1.8).max(0.0);
        let s = (nl / l).clamp(0.25, 4.0);
        px[0] *= s;
        px[1] *= s;
        px[2] *= s;
    }
}

// ------------------------------------------------------------
// Color Mixer (hue / saturation / luminance per colour range)
// ------------------------------------------------------------

pub const MIX_NAMES: [&str; 8] = ["Red", "Orange", "Yellow", "Green", "Aqua", "Blue", "Purple", "Magenta"];
const MIX_HUES: [f32; 8] = [0.0, 30.0, 60.0, 120.0, 180.0, 240.0, 270.0, 320.0];

/// adj[range] = [hue, saturation, luminance], each -100..=100
#[derive(Clone, Copy, Debug, Default)]
pub struct ColorMixerParams {
    pub adj: [[f32; 3]; 8],
}

impl ColorMixerParams {
    pub fn is_identity(&self) -> bool {
        self.adj.iter().all(|a| a.iter().all(|v| v.abs() < 0.01))
    }
}

fn hue_weights(h: f32) -> [f32; 8] {
    let mut w = [0.0f32; 8];
    for i in 0..8 {
        let a = MIX_HUES[i];
        let b = if i == 7 { 360.0 } else { MIX_HUES[i + 1] };
        if h >= a && h < b {
            let t = (h - a) / (b - a);
            w[i] = 1.0 - t;
            w[(i + 1) % 8] = t;
            break;
        }
    }
    w
}

pub fn apply_color_mixer(img: &mut LinearImage, p: &ColorMixerParams) {
    if p.is_identity() {
        return;
    }
    for px in img.data.iter_mut() {
        let g = [
            px[0].clamp(0.0, 1.0).powf(1.0 / 2.2),
            px[1].clamp(0.0, 1.0).powf(1.0 / 2.2),
            px[2].clamp(0.0, 1.0).powf(1.0 / 2.2),
        ];
        let hsl = rgb_to_hsl(g);
        if hsl[1] < 0.02 {
            continue;
        }
        let hue = hsl[0].rem_euclid(1.0) * 360.0;
        let w = hue_weights(hue.min(359.999));
        let (mut dh, mut ds, mut dl) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..8 {
            dh += w[i] * p.adj[i][0];
            ds += w[i] * p.adj[i][1];
            dl += w[i] * p.adj[i][2];
        }
        let sw = smoothstep(0.02, 0.2, hsl[1]);
        let h = hsl[0] + dh / 100.0 * 30.0 / 360.0 * sw;
        let s = (hsl[1] * (1.0 + ds / 100.0 * sw)).clamp(0.0, 1.0);
        let l = (hsl[2] * (1.0 + dl / 100.0 * 0.6 * sw)).clamp(0.0, 1.0);
        let o = hsl_to_rgb([h, s, l]);
        *px = [o[0].max(0.0).powf(2.2), o[1].max(0.0).powf(2.2), o[2].max(0.0).powf(2.2)];
    }
}

// ------------------------------------------------------------
// Perspective (keystone tilt + rotate + scale)
// ------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct PerspectiveParams {
    /// -100..=100
    pub vertical: f32,
    /// -100..=100
    pub horizontal: f32,
    /// degrees, -45..=45
    pub rotate: f32,
    /// percent, 50..=150
    pub scale: f32,
}

impl Default for PerspectiveParams {
    fn default() -> Self {
        PerspectiveParams { vertical: 0.0, horizontal: 0.0, rotate: 0.0, scale: 100.0 }
    }
}

impl PerspectiveParams {
    pub fn is_identity(&self) -> bool {
        self.vertical.abs() < 0.01
            && self.horizontal.abs() < 0.01
            && self.rotate.abs() < 0.01
            && (self.scale - 100.0).abs() < 0.01
    }
}

pub fn apply_perspective(img: LinearImage, p: &PerspectiveParams) -> LinearImage {
    if p.is_identity() || img.width < 2 || img.height < 2 {
        return img;
    }
    let (w, h) = (img.width, img.height);
    let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
    let kv = p.vertical / 100.0 * 0.4;
    let kh = p.horizontal / 100.0 * 0.4;
    let s = (p.scale / 100.0).clamp(0.3, 3.0);
    let (sin, cos) = p.rotate.to_radians().sin_cos();
    let mut out = LinearImage::new(w, h);
    for oy in 0..h {
        for ox in 0..w {
            let mut x = (ox as f32 + 0.5 - cx) / s;
            let mut y = (oy as f32 + 0.5 - cy) / s;
            let (rx, ry) = (x * cos + y * sin, -x * sin + y * cos);
            x = rx;
            y = ry;
            let den = (1.0 + kv * (y / cy) + kh * (x / cx)).max(0.2);
            let sx = x / den + cx - 0.5;
            let sy = y / den + cy - 0.5;
            out.set_pixel(ox, oy, sample_bilinear(&img, sx, sy));
        }
    }
    out
}

// ------------------------------------------------------------
// Bloom / Halation
// ------------------------------------------------------------

fn highlight_glow(img: &LinearImage, radius: f32, e0: f32, e1: f32) -> LinearImage {
    let mut hi = LinearImage { width: img.width, height: img.height, data: img.data.clone() };
    for px in hi.data.iter_mut() {
        let m = smoothstep(e0, e1, perceptual(luma(px)));
        px[0] *= m;
        px[1] *= m;
        px[2] *= m;
    }
    let r = rel_radius(img, 0.006 + 0.05 * radius.clamp(0.0, 100.0) / 100.0);
    box_blur(&box_blur(&hi, r), r)
}

/// Soft glow spilling from the bright areas.
pub fn apply_bloom(img: &mut LinearImage, amount: f32, radius: f32) {
    if amount < 0.01 {
        return;
    }
    let a = amount / 100.0;
    let glow = highlight_glow(img, radius, 0.5, 0.95);
    for (px, g) in img.data.iter_mut().zip(glow.data.iter()) {
        for c in 0..3 {
            px[c] += g[c] * 1.3 * a * (1.0 - px[c].clamp(0.0, 1.0));
        }
    }
}

/// Red-orange fringe around bright highlights, like light scattering in film.
pub fn apply_halation(img: &mut LinearImage, amount: f32, radius: f32) {
    if amount < 0.01 {
        return;
    }
    let a = amount / 100.0;
    let glow = highlight_glow(img, radius, 0.7, 1.0);
    const TINT: [f32; 3] = [1.0, 0.28, 0.10];
    for (px, g) in img.data.iter_mut().zip(glow.data.iter()) {
        let hl = luma(g);
        for c in 0..3 {
            px[c] += TINT[c] * hl * 1.8 * a * (1.0 - px[c].clamp(0.0, 1.0));
        }
    }
}
