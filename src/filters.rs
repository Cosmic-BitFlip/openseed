//! Snapseed image filter implementations
//!
//! CPU implementations of the core Snapseed adjustment filters and looks.
//! Each filter operates on linear RGB float buffers for quality, with
//! conversion helpers to/from 8-bit sRGB.

/// A linear RGB image buffer (f32, 0.0..=1.0+ for HDR headroom)
#[derive(Clone)]
pub struct LinearImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<[f32; 3]>,
}

impl LinearImage {
    pub fn new(width: u32, height: u32) -> Self {
        LinearImage {
            width,
            height,
            data: vec![[0.0, 0.0, 0.0]; (width * height) as usize],
        }
    }

    pub fn from_rgba8(width: u32, height: u32, rgba: &[u8]) -> Self {
        let mut img = LinearImage::new(width, height);
        for (i, px) in rgba.chunks_exact(4).enumerate() {
            if i >= img.data.len() {
                break;
            }
            img.data[i] = [
                srgb_to_linear(px[0]),
                srgb_to_linear(px[1]),
                srgb_to_linear(px[2]),
            ];
        }
        img
    }

    pub fn to_rgba8(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.data.len() * 4);
        for px in &self.data {
            out.push(linear_to_srgb(px[0]));
            out.push(linear_to_srgb(px[1]));
            out.push(linear_to_srgb(px[2]));
            out.push(255);
        }
        out
    }

    pub fn pixel(&self, x: u32, y: u32) -> [f32; 3] {
        let x = x.min(self.width - 1);
        let y = y.min(self.height - 1);
        self.data[(y * self.width + x) as usize]
    }

    pub fn set_pixel(&mut self, x: u32, y: u32, v: [f32; 3]) {
        let x = x.min(self.width - 1);
        let y = y.min(self.height - 1);
        self.data[(y * self.width + x) as usize] = v;
    }

    /// Luminance (Rec.709)
    pub fn luma(&self, x: u32, y: u32) -> f32 {
        let p = self.pixel(x, y);
        0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
    }
}

// ============================================================
// Color space helpers
// ============================================================

pub fn srgb_to_linear(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.0031308 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// RGB to HSL
pub fn rgb_to_hsl(rgb: [f32; 3]) -> [f32; 3] {
    let (r, g, b) = (rgb[0], rgb[1], rgb[2]);
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;

    if d.abs() < 1e-6 {
        return [0.0, 0.0, l];
    }

    let s = if l > 0.5 {
        d / (2.0 - max - min)
    } else {
        d / (max + min)
    };

    let h = if (max - r).abs() < 1e-6 {
        ((g - b) / d) % 6.0
    } else if (max - g).abs() < 1e-6 {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };

    [h / 6.0, s, l]
}

/// HSL to RGB
pub fn hsl_to_rgb(hsl: [f32; 3]) -> [f32; 3] {
    let (h, s, l) = (hsl[0].rem_euclid(1.0), hsl[1], hsl[2]);
    if s.abs() < 1e-6 {
        return [l, l, l];
    }
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let hue = |mut t: f32| -> f32 {
        t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    [hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0)]
}

// ============================================================
// Tune Image adjustments (Snapseed's main tool)
// ============================================================

/// All Tune Image parameters, values in Snapseed's -100..=100 range
#[derive(Clone, Copy, Debug, Default)]
pub struct TuneParams {
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub ambiance: f32,
    pub highlights: f32,
    pub shadows: f32,
    pub warmth: f32,
}

impl TuneParams {
    pub fn is_identity(&self) -> bool {
        self.brightness.abs() < 0.01
            && self.contrast.abs() < 0.01
            && self.saturation.abs() < 0.01
            && self.ambiance.abs() < 0.01
            && self.highlights.abs() < 0.01
            && self.shadows.abs() < 0.01
            && self.warmth.abs() < 0.01
    }
}

/// Apply the full Tune Image stack in Snapseed's order:
/// brightness -> contrast -> shadows/highlights -> ambiance -> saturation -> warmth
pub fn apply_tune(img: &mut LinearImage, p: &TuneParams) {
    if p.is_identity() {
        return;
    }

    // Precompute curves
    let brightness = p.brightness / 100.0 * 0.5; // ±0.5 stops-ish
    let contrast = p.contrast / 100.0;
    let saturation = 1.0 + p.saturation / 100.0;
    let ambiance = p.ambiance / 100.0;
    let highlights = p.highlights / 100.0;
    let shadows = p.shadows / 100.0;
    let warmth = p.warmth / 100.0;

    for px in img.data.iter_mut() {
        let mut rgb = *px;

        // 1. Brightness (exposure-like, in linear space)
        if brightness != 0.0 {
            let gain = (brightness * 2.0).exp2();
            rgb[0] *= gain;
            rgb[1] *= gain;
            rgb[2] *= gain;
        }

        // 2. Contrast around mid-grey (0.18 linear)
        if contrast != 0.0 {
            let k = 1.0 + contrast;
            for c in rgb.iter_mut() {
                *c = (0.18 + (*c - 0.18) * k).max(0.0);
            }
        }

        // 3. Shadows / highlights (tone mapping by luminance zones)
        if shadows != 0.0 || highlights != 0.0 {
            let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            // Smooth zone weights
            let shadow_w = (1.0 - smoothstep(0.0, 0.4, l)).max(0.0);
            let highlight_w = smoothstep(0.5, 1.0, l).max(0.0);

            let s_gain = 1.0 + shadows * 0.8 * shadow_w;
            let h_gain = 1.0 + highlights * 0.6 * highlight_w;
            let gain = s_gain * h_gain;
            rgb[0] *= gain;
            rgb[1] *= gain;
            rgb[2] *= gain;
        }

        // 4. Ambiance (local contrast-ish; approximate with saturation + midtone lift)
        if ambiance != 0.0 {
            let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            let mid_w = 1.0 - (l - 0.5).abs() * 2.0;
            let mid_w = mid_w.max(0.0);
            let sat_boost = 1.0 + ambiance * 0.5 * mid_w;
            let grey = l;
            for c in rgb.iter_mut() {
                *c = grey + (*c - grey) * sat_boost;
            }
            let lift = ambiance * 0.08 * mid_w;
            rgb[0] = (rgb[0] + lift).max(0.0);
            rgb[1] = (rgb[1] + lift).max(0.0);
            rgb[2] = (rgb[2] + lift).max(0.0);
        }

        // 5. Saturation
        if saturation != 1.0 {
            let l = 0.2126 * rgb[0] + 0.7152 * rgb[1] + 0.0722 * rgb[2];
            for c in rgb.iter_mut() {
                *c = l + (*c - l) * saturation;
            }
        }

        // 6. Warmth (temperature: boost R, reduce B or vice versa)
        if warmth != 0.0 {
            rgb[0] = (rgb[0] * (1.0 + warmth * 0.25)).max(0.0);
            rgb[2] = (rgb[2] * (1.0 - warmth * 0.25)).max(0.0);
        }

        *px = rgb;
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ============================================================
// Detail (Structure + Sharpening)
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct DetailParams {
    pub structure: f32,   // -100..=100
    pub sharpening: f32,  // 0..=100
}

/// Apply detail enhancement: unsharp mask + structure (local contrast)
pub fn apply_detail(img: &mut LinearImage, p: &DetailParams) {
    if p.structure.abs() < 0.01 && p.sharpening.abs() < 0.01 {
        return;
    }

    // Compute blurred copy for unsharp masking (3x3 gaussian)
    let blurred = gaussian_blur_3x3(img);

    let structure_amt = p.structure / 100.0 * 1.5;
    let sharpen_amt = p.sharpening / 100.0 * 2.0;

    for i in 0..img.data.len() {
        let orig = img.data[i];
        let blur = blurred.data[i];

        // Structure: local contrast enhancement on luminance
        if structure_amt != 0.0 {
            let l_orig = 0.2126 * orig[0] + 0.7152 * orig[1] + 0.0722 * orig[2];
            let l_blur = 0.2126 * blur[0] + 0.7152 * blur[1] + 0.0722 * blur[2];
            let detail = l_orig - l_blur;
            let boosted = l_orig + detail * structure_amt;
            let ratio = if l_orig > 1e-4 { boosted / l_orig } else { 1.0 };
            img.data[i][0] = (orig[0] * ratio).max(0.0);
            img.data[i][1] = (orig[1] * ratio).max(0.0);
            img.data[i][2] = (orig[2] * ratio).max(0.0);
        }

        // Sharpening: unsharp mask per channel
        if sharpen_amt != 0.0 {
            for c in 0..3 {
                let d = orig[c] - blur[c];
                img.data[i][c] = (orig[c] + d * sharpen_amt).max(0.0);
            }
        }
    }
}

fn gaussian_blur_3x3(img: &LinearImage) -> LinearImage {
    // raio proporcional ao tamanho: preview e exportacao ficam iguais
    let r = (img.width.max(img.height) as f32 / 1000.0).round() as u32;
    if r > 1 {
        return crate::steps::box_blur(&crate::steps::box_blur(img, r), r);
    }
    let mut out = LinearImage::new(img.width, img.height);
    let kernel = [1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0,
                  2.0 / 16.0, 4.0 / 16.0, 2.0 / 16.0,
                  1.0 / 16.0, 2.0 / 16.0, 1.0 / 16.0];
    for y in 0..img.height {
        for x in 0..img.width {
            let mut acc = [0.0f32; 3];
            let mut k = 0;
            for dy in -1i32..=1 {
                for dx in -1i32..=1 {
                    let sx = (x as i32 + dx).clamp(0, img.width as i32 - 1) as u32;
                    let sy = (y as i32 + dy).clamp(0, img.height as i32 - 1) as u32;
                    let p = img.pixel(sx, sy);
                    acc[0] += p[0] * kernel[k];
                    acc[1] += p[1] * kernel[k];
                    acc[2] += p[2] * kernel[k];
                    k += 1;
                }
            }
            out.set_pixel(x, y, acc);
        }
    }
    out
}

// ============================================================
// White Balance
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct WhiteBalanceParams {
    pub temperature: f32, // -100 (cool) ..= 100 (warm)
    pub tint: f32,        // -100 (green) ..= 100 (magenta)
}

pub fn apply_white_balance(img: &mut LinearImage, p: &WhiteBalanceParams) {
    if p.temperature.abs() < 0.01 && p.tint.abs() < 0.01 {
        return;
    }
    let t = p.temperature / 100.0;
    let tint = p.tint / 100.0;

    for px in img.data.iter_mut() {
        // Temperature: warm = more red, less blue
        px[0] = (px[0] * (1.0 + t * 0.3)).max(0.0);
        px[2] = (px[2] * (1.0 - t * 0.3)).max(0.0);
        // Tint: magenta = more red+blue, less green; green = more green
        px[1] = (px[1] * (1.0 - tint * 0.2)).max(0.0);
        px[0] = (px[0] * (1.0 + tint * 0.1)).max(0.0);
        px[2] = (px[2] * (1.0 + tint * 0.1)).max(0.0);
    }
}

// ============================================================
// Curves (tone curve LUT)
// ============================================================

/// A tone curve defined by control points (0..1 in, 0..1 out)
#[derive(Clone)]
pub struct Curve {
    /// 256-entry LUT per channel: [R, G, B]
    lut: [[f32; 3]; 256],
}

impl Curve {
    /// Build an identity curve
    pub fn identity() -> Self {
        let mut lut = [[0.0f32; 3]; 256];
        for i in 0..256 {
            let v = i as f32 / 255.0;
            lut[i] = [v, v, v];
        }
        Curve { lut }
    }

    /// Build from per-channel control points: (input, output) pairs in 0..=1
    /// Points are sorted by input; interpolation is monotone cubic-ish (linear fallback).
    pub fn from_points(r_pts: &[(f32, f32)], g_pts: &[(f32, f32)], b_pts: &[(f32, f32)]) -> Self {
        let mut lut = [[0.0f32; 3]; 256];
        for i in 0..256 {
            let v = i as f32 / 255.0;
            lut[i] = [
                interpolate_points(r_pts, v),
                interpolate_points(g_pts, v),
                interpolate_points(b_pts, v),
            ];
        }
        Curve { lut }
    }

    /// Apply curve to a linear image (curve operates in sRGB-ish space for intuition)
    pub fn apply(&self, img: &mut LinearImage) {
        for px in img.data.iter_mut() {
            for c in 0..3 {
                let srgb = linear_to_srgb(px[c]) as usize;
                let mapped = self.lut[srgb.min(255)][c];
                px[c] = srgb_to_linear((mapped * 255.0).round().clamp(0.0, 255.0) as u8);
            }
        }
    }
}

fn interpolate_points(pts: &[(f32, f32)], x: f32) -> f32 {
    if pts.is_empty() {
        return x;
    }
    if pts.len() == 1 {
        return pts[0].1;
    }
    let mut sorted = pts.to_vec();
    sorted.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    if x <= sorted[0].0 {
        return sorted[0].1;
    }
    if x >= sorted[sorted.len() - 1].0 {
        return sorted[sorted.len() - 1].1;
    }
    for w in sorted.windows(2) {
        let (x0, y0) = w[0];
        let (x1, y1) = w[1];
        if x >= x0 && x <= x1 {
            let t = if (x1 - x0).abs() < 1e-6 { 0.0 } else { (x - x0) / (x1 - x0) };
            // Smoothstep interpolation for nicer curves
            let ts = t * t * (3.0 - 2.0 * t);
            return y0 + (y1 - y0) * ts;
        }
    }
    x
}

// ============================================================
// Vignette
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct VignetteParams {
    pub amount: f32,  // -100 (darken) ..= 100 (lighten) edges
    pub size: f32,    // 0..=100, how far from center the vignette starts
}

pub fn apply_vignette(img: &mut LinearImage, p: &VignetteParams) {
    if p.amount.abs() < 0.01 {
        return;
    }
    let cx = img.width as f32 / 2.0;
    let cy = img.height as f32 / 2.0;
    let max_dist = (cx * cx + cy * cy).sqrt();
    let start = (p.size / 100.0).clamp(0.1, 0.95);
    let amt = p.amount / 100.0;

    for y in 0..img.height {
        for x in 0..img.width {
            let dx = x as f32 - cx;
            let dy = y as f32 - cy;
            let dist = (dx * dx + dy * dy).sqrt() / max_dist;
            let t = ((dist - start) / (1.0 - start)).clamp(0.0, 1.0);
            let falloff = t * t * (3.0 - 2.0 * t);
            let gain = 1.0 + amt * falloff * 0.7;
            let px = img.data[(y * img.width + x) as usize];
            img.data[(y * img.width + x) as usize] = [
                (px[0] * gain).max(0.0),
                (px[1] * gain).max(0.0),
                (px[2] * gain).max(0.0),
            ];
        }
    }
}

// ============================================================
// Grainy Film
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct GrainParams {
    pub grain: f32,  // 0..=100
    pub style: u32,  // film stock index
}

/// Deterministic pseudo-random for grain (no external RNG dependency)
fn hash_noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut h = x.wrapping_mul(374761393)
        .wrapping_add(y.wrapping_mul(668265263))
        .wrapping_add(seed.wrapping_mul(2246822519));
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h as f32 / u32::MAX as f32) - 0.5
}

pub fn apply_grain(img: &mut LinearImage, p: &GrainParams) {
    if p.grain.abs() < 0.01 {
        return;
    }
    let strength = p.grain / 100.0 * 0.12;
    let seed = p.style * 7919;
    for y in 0..img.height {
        for x in 0..img.width {
            let idx = (y * img.width + x) as usize;
            // Luminance-weighted grain (more in midtones, like real film)
            let px = img.data[idx];
            let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
            let weight = 4.0 * l * (1.0 - l); // peaks at mid-grey
            let n = hash_noise(x, y, seed) * strength * weight;
            img.data[idx][0] = (px[0] + n).max(0.0);
            img.data[idx][1] = (px[1] + n).max(0.0);
            img.data[idx][2] = (px[2] + n).max(0.0);
        }
    }
}

// ============================================================
// Black & White
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct BlackWhiteParams {
    /// Channel mixers, -100..=100, default 0
    pub red_mix: f32,
    pub green_mix: f32,
    pub blue_mix: f32,
    /// Tint: 0 = neutral, >0 = sepia, <0 = cool
    pub tint: f32,
    /// Contrast boost for Noir-style
    pub contrast: f32,
}

pub fn apply_black_white(img: &mut LinearImage, p: &BlackWhiteParams) {
    for px in img.data.iter_mut() {
        // Channel mixer
        let r = 0.2126 + p.red_mix / 100.0 * 0.5;
        let g = 0.7152 + p.green_mix / 100.0 * 0.5;
        let b = 0.0722 + p.blue_mix / 100.0 * 0.5;
        let sum = r + g + b;
        let l = if sum.abs() > 1e-6 {
            (px[0] * r + px[1] * g + px[2] * b) / sum
        } else {
            0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2]
        };

        // Contrast (Noir-style)
        let l = if p.contrast.abs() > 0.01 {
            let k = 1.0 + p.contrast / 100.0;
            (0.18 + (l - 0.18) * k).max(0.0)
        } else {
            l
        };

        // Tint
        if p.tint > 0.01 {
            let t = p.tint / 100.0;
            *px = [l * (1.0 + t * 0.15), l, l * (1.0 - t * 0.2)];
        } else if p.tint < -0.01 {
            let t = -p.tint / 100.0;
            *px = [l * (1.0 - t * 0.1), l, l * (1.0 + t * 0.15)];
        } else {
            *px = [l, l, l];
        }
    }
}

// ============================================================
// HDR Scape
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct HdrParams {
    pub strength: f32, // 0..=100
}

pub fn apply_hdr(img: &mut LinearImage, p: &HdrParams) {
    if p.strength.abs() < 0.01 {
        return;
    }
    // Local tone mapping approximation: compress highlights, lift shadows
    let amt = p.strength / 100.0;
    let blurred = gaussian_blur_3x3(img);

    for i in 0..img.data.len() {
        let orig = img.data[i];
        let blur = blurred.data[i];
        let mut out = [0.0f32; 3];
        for c in 0..3 {
            let local = blur[c].max(1e-4);
            let detail = orig[c] / local;
            // Compress dynamic range
            let compressed = local.powf(1.0 - amt * 0.4) * detail.powf(1.0 + amt * 0.2);
            out[c] = orig[c] * (1.0 - amt) + compressed * amt;
        }
        img.data[i] = out;
    }
}

// ============================================================
// Drama (texture + contrast)
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct DramaParams {
    pub texture: f32,   // 0..=100
    pub brightness: f32,
    pub saturation: f32,
}

pub fn apply_drama(img: &mut LinearImage, p: &DramaParams) {
    if p.texture.abs() < 0.01 {
        return;
    }
    let structure = p.texture * 2.0;
    let detail = DetailParams {
        structure,
        sharpening: 0.0,
    };
    apply_detail(img, &detail);

    // Apply brightness/saturation adjustments
    let tune = TuneParams {
        brightness: p.brightness,
        saturation: p.saturation,
        contrast: p.texture * 0.3,
        ..Default::default()
    };
    apply_tune(img, &tune);
}

// ============================================================
// Glamour Glow (soft bloom)
// ============================================================

#[derive(Clone, Copy, Debug, Default)]
pub struct GlowParams {
    pub glow: f32,     // 0..=100
    pub warmth: f32,
}

pub fn apply_glow(img: &mut LinearImage, p: &GlowParams) {
    if p.glow.abs() < 0.01 {
        return;
    }
    let amt = p.glow / 100.0;

    // Create bloom: blur + add
    let blurred = gaussian_blur_3x3(&gaussian_blur_3x3(img));
    for i in 0..img.data.len() {
        let orig = img.data[i];
        let bloom = blurred.data[i];
        // Screen blend for glow
        for c in 0..3 {
            let base = orig[c];
            let glow_c = bloom[c];
            let screened = 1.0 - (1.0 - base) * (1.0 - glow_c);
            img.data[i][c] = base * (1.0 - amt) + screened * amt;
        }
    }

    if p.warmth.abs() > 0.01 {
        let wb = WhiteBalanceParams {
            temperature: p.warmth,
            tint: 0.0,
        };
        apply_white_balance(img, &wb);
    }
}

// ============================================================
// Vintage / Retrolux looks
// ============================================================

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FilmStyle {
    KodakGold,
    FujiSuperia,
    IlfordHP5,
    KodakPortra,
    AgfaVista,
    Lomo,
    CrossProcess,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct VintageParams {
    pub style: u32,
    pub intensity: f32, // 0..=100
}

pub fn apply_vintage(img: &mut LinearImage, p: &VintageParams) {
    if p.intensity.abs() < 0.01 {
        return;
    }
    let amt = p.intensity / 100.0;

    // Style-dependent color grading
    let (shadow_tint, highlight_tint, contrast_boost) = match p.style {
        0 => ([1.02, 0.98, 0.92], [1.05, 1.0, 0.9], 0.15),   // Kodak Gold
        1 => ([0.98, 1.0, 1.02], [1.0, 1.0, 0.95], 0.1),     // Fuji
        2 => ([1.0, 1.0, 1.0], [1.0, 1.0, 1.0], 0.3),        // B&W film
        3 => ([1.0, 0.98, 0.96], [1.02, 1.0, 0.98], 0.05),   // Portra
        4 => ([1.05, 0.98, 0.95], [1.0, 1.0, 1.0], 0.2),     // Agfa
        5 => ([0.95, 0.98, 1.05], [1.1, 1.0, 0.9], 0.35),    // Lomo
        _ => ([0.9, 0.95, 1.1], [1.1, 1.0, 0.85], 0.25),     // Cross process
    };

    for px in img.data.iter_mut() {
        let l = 0.2126 * px[0] + 0.7152 * px[1] + 0.0722 * px[2];
        let shadow_w = (1.0 - l).clamp(0.0, 1.0);
        let highlight_w = l.clamp(0.0, 1.0);

        for c in 0..3 {
            let tint = shadow_tint[c] * shadow_w + highlight_tint[c] * highlight_w;
            let graded = px[c] * tint;
            // Contrast boost
            let contrasted = (0.18 + (graded - 0.18) * (1.0 + contrast_boost)).max(0.0);
            px[c] = px[c] * (1.0 - amt) + contrasted * amt;
        }
    }

    // Slight fade (lift blacks)
    let fade = 0.02 * amt;
    for px in img.data.iter_mut() {
        for c in 0..3 {
            px[c] = (px[c] + fade).min(1.0);
        }
    }
}

// ============================================================
// Selective (control points)
// ============================================================

#[derive(Clone, Debug)]
pub struct ControlPoint {
    pub x: f32,      // normalized 0..1
    pub y: f32,
    pub radius: f32, // normalized
    pub brightness: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub structure: f32,
}

#[derive(Clone, Debug, Default)]
pub struct SelectiveParams {
    pub points: Vec<ControlPoint>,
}

pub fn apply_selective(img: &mut LinearImage, p: &SelectiveParams) {
    if p.points.is_empty() {
        return;
    }
    let w = img.width as f32;
    let h = img.height as f32;

    for pt in &p.points {
        let cx = pt.x * w;
        let cy = pt.y * h;
        let radius = pt.radius * (w.max(h));
        let blur = (pt.structure.abs() > 0.01)
            .then(|| crate::steps::box_blur(img, ((w.max(h) / 200.0) as u32).max(1)));

        for y in 0..img.height {
            for x in 0..img.width {
                let dx = x as f32 - cx;
                let dy = y as f32 - cy;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist > radius {
                    continue;
                }
                let falloff = 1.0 - (dist / radius);
                let falloff = falloff * falloff * (3.0 - 2.0 * falloff);
                let idx = (y * img.width + x) as usize;
                let px = img.data[idx];

                let gain = 1.0 + pt.brightness / 100.0 * 0.5 * falloff;
                let mut out = [px[0] * gain, px[1] * gain, px[2] * gain];

                let sat = 1.0 + pt.saturation / 100.0 * falloff;
                let l = 0.2126 * out[0] + 0.7152 * out[1] + 0.0722 * out[2];
                for c in 0..3 {
                    out[c] = l + (out[c] - l) * sat;
                }

                let k = 1.0 + pt.contrast / 100.0 * falloff;
                for c in 0..3 {
                    out[c] = (0.18 + (out[c] - 0.18) * k).max(0.0);
                }

                if let Some(b) = &blur {
                    let lum = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
                    let l = lum(out);
                    if l > 1e-4 {
                        let d = lum(px) - lum(b.data[idx]);
                        let r = ((l + d * pt.structure / 100.0 * 1.5 * falloff) / l).max(0.0);
                        out = [out[0] * r, out[1] * r, out[2] * r];
                    }
                }

                img.data[idx] = out;
            }
        }
    }
}

// ============================================================
// Preset "Looks" (one-click filters)
// ============================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Original,
    Pop,
    Accentuate,
    Portrait,
    Smooth,
    Vintage,
    Retro,
    BlackWhite,
    Noir,
    Drama,
    Grunge,
    GrainyFilm,
    Push,
    FineArt,
    Morning,
    Bright,
    FadedGlow,
    Silhouette,
    Sunset,
    Golden,
    Cool,
    TonalContrast,
    Structure,
    Charcoal,
}

impl Look {
    pub fn name(&self) -> &'static str {
        match self {
            Look::Original => "Original",
            Look::Pop => "Pop",
            Look::Accentuate => "Accentuate",
            Look::Portrait => "Portrait",
            Look::Smooth => "Smooth",
            Look::Vintage => "Vintage",
            Look::Retro => "Retro",
            Look::BlackWhite => "Black & White",
            Look::Noir => "Noir",
            Look::Drama => "Drama",
            Look::Grunge => "Grunge",
            Look::GrainyFilm => "Grainy Film",
            Look::Push => "Push",
            Look::FineArt => "Fine Art",
            Look::Morning => "Morning",
            Look::Bright => "Bright",
            Look::FadedGlow => "Faded Glow",
            Look::Silhouette => "Silhouette",
            Look::Sunset => "Sunset",
            Look::Golden => "Golden",
            Look::Cool => "Cool",
            Look::TonalContrast => "Tonal Contrast",
            Look::Structure => "Structure",
            Look::Charcoal => "Charcoal",
        }
    }

    pub fn all() -> &'static [Look] {
        &[
            Look::Original,
            Look::Pop,
            Look::Accentuate,
            Look::Portrait,
            Look::Smooth,
            Look::Vintage,
            Look::Retro,
            Look::BlackWhite,
            Look::Noir,
            Look::Drama,
            Look::Grunge,
            Look::GrainyFilm,
            Look::Push,
            Look::FineArt,
            Look::Morning,
            Look::Bright,
            Look::FadedGlow,
            Look::Silhouette,
            Look::Sunset,
            Look::Golden,
            Look::Cool,
            Look::TonalContrast,
            Look::Structure,
            Look::Charcoal,
        ]
    }

    /// Apply this look to an image
    pub fn apply(&self, img: &mut LinearImage) {
        match self {
            Look::Original => {}
            Look::Pop => {
                apply_tune(img, &TuneParams {
                    saturation: 30.0,
                    contrast: 15.0,
                    ..Default::default()
                });
            }
            Look::Accentuate => {
                apply_tune(img, &TuneParams {
                    saturation: 10.0,
                    contrast: 10.0,
                    ambiance: 20.0,
                    ..Default::default()
                });
            }
            Look::Portrait => {
                apply_tune(img, &TuneParams {
                    warmth: 10.0,
                    saturation: 5.0,
                    ..Default::default()
                });
                apply_glow(img, &GlowParams { glow: 15.0, warmth: 0.0 });
            }
            Look::Smooth => {
                apply_glow(img, &GlowParams { glow: 25.0, warmth: 0.0 });
            }
            Look::Vintage => {
                apply_vintage(img, &VintageParams { style: 0, intensity: 70.0 });
            }
            Look::Retro => {
                apply_vintage(img, &VintageParams { style: 5, intensity: 80.0 });
            }
            Look::BlackWhite => {
                apply_black_white(img, &BlackWhiteParams::default());
            }
            Look::Noir => {
                apply_black_white(img, &BlackWhiteParams {
                    contrast: 60.0,
                    ..Default::default()
                });
            }
            Look::Drama => {
                apply_drama(img, &DramaParams {
                    texture: 60.0,
                    brightness: 5.0,
                    saturation: 10.0,
                });
            }
            Look::Grunge => {
                apply_drama(img, &DramaParams {
                    texture: 40.0,
                    brightness: -5.0,
                    saturation: 20.0,
                });
                apply_vintage(img, &VintageParams { style: 5, intensity: 40.0 });
            }
            Look::GrainyFilm => {
                apply_black_white(img, &BlackWhiteParams::default());
                apply_grain(img, &GrainParams { grain: 40.0, style: 2 });
            }
            Look::Push => {
                apply_tune(img, &TuneParams {
                    contrast: 30.0,
                    saturation: 15.0,
                    ..Default::default()
                });
            }
            Look::FineArt => {
                apply_tune(img, &TuneParams {
                    brightness: 10.0,
                    contrast: 20.0,
                    saturation: -20.0,
                    ..Default::default()
                });
                apply_vignette(img, &VignetteParams { amount: 30.0, size: 50.0 });
            }
            Look::Morning => {
                apply_tune(img, &TuneParams {
                    warmth: 20.0,
                    brightness: 5.0,
                    ..Default::default()
                });
            }
            Look::Bright => {
                apply_tune(img, &TuneParams {
                    brightness: 20.0,
                    contrast: -5.0,
                    ..Default::default()
                });
            }
            Look::FadedGlow => {
                apply_glow(img, &GlowParams { glow: 30.0, warmth: 5.0 });
                apply_tune(img, &TuneParams {
                    contrast: -15.0,
                    ..Default::default()
                });
            }
            Look::Silhouette => {
                apply_tune(img, &TuneParams {
                    contrast: 40.0,
                    shadows: -50.0,
                    ..Default::default()
                });
            }
            Look::Sunset => {
                apply_tune(img, &TuneParams {
                    warmth: 35.0,
                    saturation: 20.0,
                    ..Default::default()
                });
                apply_vintage(img, &VintageParams { style: 4, intensity: 40.0 });
            }
            Look::Golden => {
                apply_tune(img, &TuneParams {
                    warmth: 25.0,
                    brightness: 10.0,
                    saturation: 10.0,
                    ..Default::default()
                });
            }
            Look::Cool => {
                apply_tune(img, &TuneParams {
                    warmth: -25.0,
                    ..Default::default()
                });
            }
            Look::TonalContrast => {
                apply_detail(img, &DetailParams { structure: 30.0, sharpening: 0.0 });
                apply_tune(img, &TuneParams {
                    contrast: 25.0,
                    ..Default::default()
                });
            }
            Look::Structure => {
                apply_detail(img, &DetailParams { structure: 60.0, sharpening: 20.0 });
            }
            Look::Charcoal => {
                apply_black_white(img, &BlackWhiteParams {
                    contrast: 30.0,
                    tint: -10.0,
                    ..Default::default()
                });
                apply_detail(img, &DetailParams { structure: 40.0, sharpening: 0.0 });
            }
        }
    }
}
