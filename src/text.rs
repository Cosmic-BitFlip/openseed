//! Font atlas and text rasterization for the immediate-mode UI.
//!
//! Uses fontdue to rasterize glyphs on demand into a single R8GBA coverage
//! atlas that the wgpu renderer samples.

use fontdue::{Font, FontSettings};
use std::collections::HashMap;

pub const ATLAS_SIZE: u32 = 2048;

const FONT_REGULAR: &[u8] = include_bytes!("../assets/Montserrat-Regular.ttf");
const FONT_BOLD: &[u8] = include_bytes!("../assets/Montserrat-Bold.ttf");

#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    /// Atlas uv rect: [u0, v0, u1, v1]
    pub uv: [f32; 4],
    /// Bitmap width in pixels
    pub w: f32,
    /// Bitmap height in pixels
    pub h: f32,
    /// Left bearing (pixels from pen position)
    pub xmin: f32,
    /// Bottom bearing relative to baseline (positive up)
    pub ymin: f32,
    /// Advance width in pixels
    pub advance: f32,
}

pub struct FontAtlas {
    pub fonts: [Font; 2],
    /// RGBA atlas data (white RGB, coverage in alpha)
    pub data: Vec<u8>,
    pub size: u32,
    cursor_x: u32,
    cursor_y: u32,
    row_h: u32,
    /// Bumped every time glyphs are added so the renderer can re-upload
    pub dirty_gen: u64,
    uploaded_gen: u64,
    cache: HashMap<(u8, u32, char), Glyph>,
}

impl FontAtlas {
    pub fn new() -> Self {
        let settings = FontSettings::default();
        let regular = Font::from_bytes(FONT_REGULAR, settings).expect("embedded regular font");
        let bold = Font::from_bytes(FONT_BOLD, settings).expect("embedded bold font");
        FontAtlas {
            fonts: [regular, bold],
            data: vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize],
            size: ATLAS_SIZE,
            cursor_x: 0,
            cursor_y: 0,
            row_h: 0,
            dirty_gen: 1,
            uploaded_gen: 0,
            cache: HashMap::new(),
        }
    }

    fn reset_pack(&mut self) {
        self.cursor_x = 0;
        self.cursor_y = 0;
        self.row_h = 0;
        self.cache.clear();
        self.data.iter_mut().for_each(|b| *b = 0);
        self.dirty_gen += 1;
    }

    /// Vertical ascent of a font at the given pixel size.
    pub fn ascent(&self, bold: bool, px: f32) -> f32 {
        let f = &self.fonts[bold as usize];
        f.horizontal_line_metrics(px)
            .map(|m| m.ascent)
            .unwrap_or(px * 0.82)
    }

    /// Line height (ascent + descent + gap) at the given pixel size.
    pub fn line_height(&self, bold: bool, px: f32) -> f32 {
        let f = &self.fonts[bold as usize];
        f.horizontal_line_metrics(px)
            .map(|m| m.new_line_size)
            .unwrap_or(px * 1.2)
    }

    /// Get (or rasterize into the atlas) the glyph for `ch` at `px` size.
    pub fn glyph(&mut self, bold: bool, px: f32, ch: char) -> Glyph {
        let font_idx = bold as u8;
        // Quantize to half-pixel sizes to keep the cache small
        let q = (px * 2.0).round().clamp(4.0, 400.0) as u32;
        let key = (font_idx, q, ch);
        if let Some(g) = self.cache.get(&key) {
            return *g;
        }
        let size = q as f32 / 2.0;
        let font = &self.fonts[font_idx as usize];
        let (metrics, bitmap) = font.rasterize(ch, size);
        let w = metrics.width as u32;
        let h = metrics.height as u32;
        let advance = metrics.advance_width;

        if w == 0 || h == 0 {
            let g = Glyph {
                uv: [0.0; 4],
                w: 0.0,
                h: 0.0,
                xmin: metrics.xmin as f32,
                ymin: metrics.ymin as f32,
                advance,
            };
            self.cache.insert(key, g);
            return g;
        }

        // Shelf-pack with 1px padding
        if self.cursor_x + w + 1 > self.size {
            self.cursor_x = 0;
            self.cursor_y += self.row_h + 1;
            self.row_h = 0;
        }
        if self.cursor_y + h + 1 > self.size {
            self.reset_pack();
        }

        let x0 = self.cursor_x;
        let y0 = self.cursor_y;
        for gy in 0..h {
            for gx in 0..w {
                let cov = bitmap[(gy * w + gx) as usize];
                let idx = (((y0 + gy) * self.size + (x0 + gx)) * 4) as usize;
                self.data[idx] = 255;
                self.data[idx + 1] = 255;
                self.data[idx + 2] = 255;
                self.data[idx + 3] = cov;
            }
        }
        self.cursor_x += w + 1;
        if h + 1 > self.row_h {
            self.row_h = h + 1;
        }
        self.dirty_gen += 1;

        let s = self.size as f32;
        let g = Glyph {
            uv: [
                x0 as f32 / s,
                y0 as f32 / s,
                (x0 + w) as f32 / s,
                (y0 + h) as f32 / s,
            ],
            w: w as f32,
            h: h as f32,
            xmin: metrics.xmin as f32,
            ymin: metrics.ymin as f32,
            advance,
        };
        self.cache.insert(key, g);
        g
    }

    /// Returns true once per batch of new glyph data so the renderer can upload.
    pub fn take_dirty(&mut self) -> bool {
        if self.dirty_gen != self.uploaded_gen {
            self.uploaded_gen = self.dirty_gen;
            true
        } else {
            false
        }
    }
}
