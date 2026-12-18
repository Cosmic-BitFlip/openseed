//! Immediate-mode UI toolkit for OpenSeed.
//!
//! The UI is rebuilt every frame: widgets append rounded quads and glyph
//! quads into a `DrawList`, while a small amount of interaction state
//! (active drag id, focused text input, pending pointer/key events) persists
//! between frames.

use crate::renderer::{DrawList, TexId, Vertex, TEX_ATLAS, TEX_WHITE};
use crate::text::FontAtlas;
use std::collections::HashMap;

// ============================================================
// Geometry
// ============================================================

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Rect { x, y, w, h }
    }
    pub fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 < self.x + self.w && p.1 >= self.y && p.1 < self.y + self.h
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w * 0.5
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h * 0.5
    }
    pub fn inset(&self, d: f32) -> Rect {
        Rect::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
    pub fn inset_xy(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, (self.w - 2.0 * dx).max(0.0), (self.h - 2.0 * dy).max(0.0))
    }
    pub fn intersect(&self, o: Rect) -> Rect {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = self.right().min(o.right());
        let y1 = self.bottom().min(o.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
    /// Fit a `bw x bh` box inside this rect preserving aspect, centered.
    pub fn fit(&self, bw: f32, bh: f32) -> Rect {
        if bw <= 0.0 || bh <= 0.0 || self.w <= 0.0 || self.h <= 0.0 {
            return Rect::new(self.x, self.y, 0.0, 0.0);
        }
        let s = (self.w / bw).min(self.h / bh);
        let w = bw * s;
        let h = bh * s;
        Rect::new(self.x + (self.w - w) * 0.5, self.y + (self.h - h) * 0.5, w, h)
    }
}

// ============================================================
// Input events
// ============================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(char),
    Backspace,
    Enter,
    Escape,
    Tab,
    Left,
    Right,
    Up,
    Down,
    Delete,
    Home,
    End,
    Undo,
    Redo,
}

#[derive(Clone, Debug)]
pub enum InputEvent {
    Motion { x: f32, y: f32 },
    Button { pressed: bool, x: f32, y: f32 },
    Scroll { delta: f32 },
    Key(Key),
    /// Release without click (touch cancelled by the compositor).
    Cancel { x: f32, y: f32 },
    /// Move the pointer off-screen once the current frame is done (clears hover).
    Park,
}

// ============================================================
// Palette (mirrors NoctilTheme as plain RGB8)
// ============================================================

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: rgb::RGB8,
    pub surface: rgb::RGB8,
    pub surface_elevated: rgb::RGB8,
    pub accent: rgb::RGB8,
    pub accent_dim: rgb::RGB8,
    pub text: rgb::RGB8,
    pub text_secondary: rgb::RGB8,
    pub text_disabled: rgb::RGB8,
    pub divider: rgb::RGB8,
    pub success: rgb::RGB8,
    pub warning: rgb::RGB8,
    pub error: rgb::RGB8,
    pub mask_tint: rgb::RGB8,
    pub selection: rgb::RGB8,
}

impl Default for Palette {
    fn default() -> Self {
        Palette::from_theme(&crate::theme::NoctilTheme::OLED)
    }
}

impl Palette {
    pub fn from_theme(t: &crate::theme::NoctilTheme) -> Self {
        Palette {
            bg: t.bg,
            surface: t.surface,
            surface_elevated: t.surface_elevated,
            accent: t.accent,
            accent_dim: t.accent_dim,
            text: t.text,
            text_secondary: t.text_secondary,
            text_disabled: t.text_disabled,
            divider: t.divider,
            success: t.success,
            warning: t.warning,
            error: t.error,
            mask_tint: t.mask_tint,
            selection: t.selection,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BtnStyle {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Interaction {
    pub hovered: bool,
    pub pressed: bool,
    pub clicked: bool,
    pub active: bool,
    pub just_pressed_inside: bool,
}

// ============================================================
// Ui
// ============================================================

pub struct Ui {
    pub width: f32,
    pub height: f32,
    pub time: f32,
    pub dt: f32,
    pub pointer: (f32, f32),
    pub pointer_down: bool,
    pub just_pressed: bool,
    pub just_released: bool,
    /// Wheel scroll accumulated this frame (positive = down)
    pub scroll: f32,
    /// Pressed keys this frame not yet consumed
    pub keys: Vec<Key>,
    /// Set by `text_input` when Enter commits the focused field this frame.
    pub submit: bool,
    pub active_id: Option<u64>,
    pub focus_id: Option<u64>,
    pub hover_id: Option<u64>,
    pub atlas: FontAtlas,
    pub draw: DrawList,
    pub srgb: bool,
    /// When false, widgets still draw but ignore pointer/keyboard input
    /// (used to block the screen underneath modal dialogs).
    pub input_enabled: bool,
    pub palette: Palette,
    /// 0 = arrow, 1 = hand, 2 = text
    pub cursor: u8,
    clips: Vec<Rect>,
    pending_motion: Option<(f32, f32)>,
    pending_down: bool,
    pending_up: bool,
    pending_cancel: bool,
    pending_park: bool,
    pending_scroll: f32,
    pending_keys: Vec<Key>,
    /// Horizontal / vertical pointer delta since last frame (for carousels & drags)
    pub pointer_dx: f32,
    pub pointer_dy: f32,
    last_pointer: (f32, f32),
    /// Pointer position when the current press began, and whether it has since
    /// been dragged beyond the click slop (cancels clicks, keeps drags alive).
    pub press_pos: (f32, f32),
    pub drag_exceeded: bool,
    // glyph cache for very fast repeated text width checks
    width_cache: HashMap<(bool, u32, String), f32>,
}

pub fn hash_id(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn srgb_to_linear_f(v: u8) -> f32 {
    let s = v as f32 / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

impl Ui {
    pub fn new(srgb: bool, palette: Palette) -> Self {
        Ui {
            width: 1.0,
            height: 1.0,
            time: 0.0,
            dt: 0.0,
            pointer: (0.0, 0.0),
            pointer_down: false,
            just_pressed: false,
            just_released: false,
            scroll: 0.0,
            keys: Vec::new(),
            submit: false,
            active_id: None,
            focus_id: None,
            hover_id: None,
            atlas: FontAtlas::new(),
            draw: DrawList::new(),
            srgb,
            input_enabled: true,
            palette,
            cursor: 0,
            clips: Vec::new(),
            pending_motion: None,
            pending_down: false,
            pending_up: false,
            pending_cancel: false,
            pending_park: false,
            pending_scroll: 0.0,
            pending_keys: Vec::new(),
            pointer_dx: 0.0,
            pointer_dy: 0.0,
            last_pointer: (0.0, 0.0),
            press_pos: (0.0, 0.0),
            drag_exceeded: false,
            width_cache: HashMap::new(),
        }
    }

    pub fn push_event(&mut self, ev: InputEvent) {
        match ev {
            InputEvent::Motion { x, y } => self.pending_motion = Some((x, y)),
            InputEvent::Button { pressed, x, y } => {
                self.pending_motion = Some((x, y));
                if pressed {
                    self.pending_down = true;
                } else {
                    self.pending_up = true;
                }
            }
            InputEvent::Cancel { x, y } => {
                self.pending_motion = Some((x, y));
                self.pending_up = true;
                self.pending_cancel = true;
            }
            InputEvent::Park => self.pending_park = true,
            InputEvent::Scroll { delta } => self.pending_scroll += delta,
            InputEvent::Key(k) => self.pending_keys.push(k),
        }
    }

    pub fn begin_frame(&mut self, w: f32, h: f32, dt: f32) {
        self.width = w;
        self.height = h;
        self.dt = dt;
        self.time += dt;
        self.draw.clear();
        self.clips.clear();
        if let Some(p) = self.pending_motion.take() {
            if self.pending_down {
                // A new press (touch lands anywhere) must not look like a drag from the old position.
                self.last_pointer = p;
            }
            self.pointer_dx = p.0 - self.last_pointer.0;
            self.pointer_dy = p.1 - self.last_pointer.1;
            self.last_pointer = p;
            self.pointer = p;
        } else {
            self.pointer_dx = 0.0;
            self.pointer_dy = 0.0;
        }
        self.just_pressed = self.pending_down;
        self.just_released = self.pending_up;
        self.pending_down = false;
        self.pending_up = false;
        if self.just_pressed {
            self.pointer_down = true;
            self.active_id = None;
            self.press_pos = self.pointer;
            self.drag_exceeded = false;
        }
        if self.pointer_down {
            let d = ((self.pointer.0 - self.press_pos.0).powi(2)
                + (self.pointer.1 - self.press_pos.1).powi(2))
            .sqrt();
            if d > 8.0 {
                self.drag_exceeded = true;
            }
        }
        if self.pending_cancel {
            self.drag_exceeded = true;
            self.pending_cancel = false;
        }
        if self.just_released {
            self.pointer_down = false;
        }
        self.scroll = self.pending_scroll;
        self.pending_scroll = 0.0;
        self.keys = std::mem::take(&mut self.pending_keys);
        self.submit = false;
        self.hover_id = None;
        self.cursor = 0;
    }

    pub fn end_frame(&mut self) {
        if self.just_released {
            self.active_id = None;
            self.drag_exceeded = false;
        }
        self.just_pressed = false;
        self.just_released = false;
        self.scroll = 0.0;
        self.pointer_dx = 0.0;
        self.pointer_dy = 0.0;
        self.keys.clear();
        if self.pending_park {
            self.pending_park = false;
            self.pointer = (-1000.0, -1000.0);
            self.last_pointer = self.pointer;
        }
    }

    // ------------------------------------------------------------
    // Colors
    // ------------------------------------------------------------

    pub fn rgba(&self, r: u8, g: u8, b: u8, a: f32) -> [f32; 4] {
        if self.srgb {
            [srgb_to_linear_f(r), srgb_to_linear_f(g), srgb_to_linear_f(b), a]
        } else {
            [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, a]
        }
    }

    pub fn c(&self, c: rgb::RGB8, a: f32) -> [f32; 4] {
        self.rgba(c.r, c.g, c.b, a)
    }

    /// Multiply alpha of a color
    pub fn with_alpha(&self, mut c: [f32; 4], a: f32) -> [f32; 4] {
        c[3] *= a;
        c
    }

    /// Mix two colors (in encoded space for predictable results)
    pub fn mix(a: rgb::RGB8, b: rgb::RGB8, t: f32, alpha: f32) -> [f32; 4] {
        let t = t.clamp(0.0, 1.0);
        let l = |x: u8, y: u8| -> u8 { (x as f32 + (y as f32 - x as f32) * t).round() as u8 };
        [
            l(a.r, b.r) as f32 / 255.0,
            l(a.g, b.g) as f32 / 255.0,
            l(a.b, b.b) as f32 / 255.0,
            alpha,
        ]
    }

    // ------------------------------------------------------------
    // Draw list helpers
    // ------------------------------------------------------------

    pub fn push_clip(&mut self, r: Rect) {
        let r = match self.clips.last() {
            Some(parent) => parent.intersect(r),
            None => r,
        };
        self.clips.push(r);
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    fn current_clip(&self) -> Option<Rect> {
        self.clips.last().copied()
    }

    fn clip_allows(&self, p: (f32, f32)) -> bool {
        match self.clips.last() {
            Some(c) => c.contains(p),
            None => true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn emit_corners(
        &mut self,
        tex: TexId,
        corners: [(f32, f32); 4], // TL, TR, BR, BL
        w: f32,
        h: f32,
        radius: f32,
        uv: [f32; 4],
        color: [f32; 4],
        textured: bool,
    ) {
        if color[3] <= 0.0 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let clip = self.current_clip();
        let iw = 1.0 / self.width.max(1.0);
        let ih = 1.0 / self.height.max(1.0);
        let ndc = |p: (f32, f32)| -> [f32; 2] { [p.0 * iw * 2.0 - 1.0, 1.0 - p.1 * ih * 2.0] };
        let locals = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let uvs = [
            [uv[0], uv[1]],
            [uv[2], uv[1]],
            [uv[2], uv[3]],
            [uv[0], uv[3]],
        ];
        let rect = [w, h, radius, if textured { 1.0 } else { 0.0 }];
        let mut v = [Vertex {
            pos: [0.0; 2],
            uv: [0.0; 2],
            local: [0.0; 2],
            color,
            rect,
        }; 6];
        for i in 0..4 {
            v[i].pos = ndc(corners[i]);
            v[i].uv = uvs[i];
            v[i].local = [locals[i].0, locals[i].1];
            v[i].color = color;
            v[i].rect = rect;
        }
        // triangles: (0,1,2) = TL,TR,BR and (3,4,5) = BL,TL,BR
        v[4] = v[0];
        v[5] = v[2];
        let clip_arr = clip.map(|c| [c.x, c.y, c.w, c.h]);
        self.draw.push(tex, clip_arr, v);
    }

    /// Solid (or rounded) rectangle.
    pub fn rect(&mut self, r: Rect, color: [f32; 4], radius: f32) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let corners = [
            (r.x, r.y),
            (r.x + r.w, r.y),
            (r.x + r.w, r.y + r.h),
            (r.x, r.y + r.h),
        ];
        self.emit_corners(TEX_WHITE, corners, r.w, r.h, radius, [0.0; 4], color, false);
    }

    /// Rotated rectangle centered at (cx, cy).
    pub fn rect_rot(&mut self, cx: f32, cy: f32, w: f32, h: f32, angle: f32, color: [f32; 4], radius: f32) {
        let (s, c) = angle.sin_cos();
        let hw = w * 0.5;
        let hh = h * 0.5;
        let rot = |x: f32, y: f32| -> (f32, f32) { (cx + x * c - y * s, cy + x * s + y * c) };
        let corners = [
            rot(-hw, -hh),
            rot(hw, -hh),
            rot(hw, hh),
            rot(-hw, hh),
        ];
        self.emit_corners(TEX_WHITE, corners, w, h, radius, [0.0; 4], color, false);
    }

    /// Line with round caps.
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [f32; 4]) {
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        self.rect_rot((x0 + x1) * 0.5, (y0 + y1) * 0.5, len, width, dy.atan2(dx), color, width * 0.5);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: [f32; 4]) {
        if r <= 0.0 {
            return;
        }
        self.rect(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), color, r);
    }

    /// Ring (outline circle)
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: [f32; 4], bg: [f32; 4]) {
        self.circle(cx, cy, r, color);
        self.circle(cx, cy, (r - width).max(0.0), bg);
    }

    /// Bordered panel: draws a border color rect then the fill inset by 1px.
    pub fn card(&mut self, r: Rect, fill: [f32; 4], border: [f32; 4], radius: f32) {
        self.rect(r, border, radius);
        self.rect(r.inset(1.0), fill, (radius - 1.0).max(0.0));
    }

    /// Textured rectangle (image or atlas region).
    pub fn image_uv(&mut self, tex: TexId, r: Rect, uv: [f32; 4], color: [f32; 4], radius: f32) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let corners = [
            (r.x, r.y),
            (r.x + r.w, r.y),
            (r.x + r.w, r.y + r.h),
            (r.x, r.y + r.h),
        ];
        self.emit_corners(tex, corners, r.w, r.h, radius, uv, color, true);
    }

    pub fn image(&mut self, tex: TexId, r: Rect, radius: f32) {
        self.image_uv(tex, r, [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, 1.0], radius);
    }

    /// Soft drop shadow approximation using concentric translucent rounded rects.
    pub fn shadow(&mut self, r: Rect, radius: f32, spread: f32, alpha: f32) {
        let steps = 4;
        for i in (0..steps).rev() {
            let t = (i as f32 + 1.0) / steps as f32;
            let d = spread * t;
            let a = alpha * (1.0 - t * 0.7) / steps as f32 * 2.0;
            self.rect(r.inset(-d), [0.0, 0.0, 0.0, a], radius + d);
        }
    }

    // ------------------------------------------------------------
    // Text
    // ------------------------------------------------------------

    pub fn text_width(&mut self, s: &str, size: f32) -> f32 {
        self.text_width_bold(s, size, false)
    }

    pub fn text_width_bold(&mut self, s: &str, size: f32, bold: bool) -> f32 {
        let q = (size * 2.0).round() as u32;
        let key = (bold, q, s.to_string());
        if let Some(w) = self.width_cache.get(&key) {
            return *w;
        }
        let mut w = 0.0;
        for ch in s.chars() {
            w += self.atlas.glyph(bold, size, ch).advance;
        }
        if self.width_cache.len() > 4096 {
            self.width_cache.clear();
        }
        self.width_cache.insert(key, w);
        w
    }

    /// Draw text with the top of the line box at `y`. Returns the width.
    pub fn text(&mut self, x: f32, y: f32, s: &str, size: f32, color: [f32; 4], bold: bool, align: Align) -> f32 {
        let width = self.text_width_bold(s, size, bold);
        let start_x = match align {
            Align::Left => x,
            Align::Center => x - width * 0.5,
            Align::Right => x - width,
        };
        let ascent = self.atlas.ascent(bold, size);
        self.draw_text_run(start_x, (y + ascent).round(), s, size, color, bold);
        width
    }

    /// Draw text with its visual center at (cx, cy).
    pub fn text_mid(&mut self, cx: f32, cy: f32, s: &str, size: f32, color: [f32; 4], bold: bool, align: Align) {
        let width = self.text_width_bold(s, size, bold);
        let start_x = match align {
            Align::Left => cx,
            Align::Center => cx - width * 0.5,
            Align::Right => cx - width,
        };
        let baseline = (cy + size * 0.36).round();
        self.draw_text_run(start_x, baseline, s, size, color, bold);
    }

    /// Draw text with an explicit baseline.
    pub fn draw_text_run(&mut self, start_x: f32, baseline: f32, s: &str, size: f32, color: [f32; 4], bold: bool) {
        if color[3] <= 0.0 {
            return;
        }
        let mut pen = start_x;
        for ch in s.chars() {
            let g = self.atlas.glyph(bold, size, ch);
            if g.w > 0.0 && g.h > 0.0 {
                let gx = (pen + g.xmin).round();
                let gy = (baseline - g.ymin - g.h).round();
                let r = Rect::new(gx, gy, g.w, g.h);
                self.image_uv(TEX_ATLAS, r, g.uv, color, 0.0);
            }
            pen += g.advance;
        }
    }

    /// Simple word-wrapped paragraph. Returns the total height consumed.
    pub fn text_wrapped(&mut self, x: f32, y: f32, max_w: f32, s: &str, size: f32, color: [f32; 4], bold: bool) -> f32 {
        let lh = self.atlas.line_height(bold, size).round();
        let mut cy = y;
        for line in s.split('\n') {
            if line.is_empty() {
                cy += lh;
                continue;
            }
            let mut cur = String::new();
            for word in line.split_whitespace() {
                let cand = if cur.is_empty() {
                    word.to_string()
                } else {
                    format!("{cur} {word}")
                };
                if self.text_width_bold(&cand, size, bold) > max_w && !cur.is_empty() {
                    self.text(x, cy, &cur, size, color, bold, Align::Left);
                    cy += lh;
                    cur = word.to_string();
                } else {
                    cur = cand;
                }
            }
            if !cur.is_empty() {
                self.text(x, cy, &cur, size, color, bold, Align::Left);
                cy += lh;
            }
        }
        cy - y
    }

    // ------------------------------------------------------------
    // Interaction & widgets
    // ------------------------------------------------------------

    pub fn hit(&self, r: Rect) -> bool {
        r.contains(self.pointer) && self.clip_allows(self.pointer)
    }

    pub fn interact(&mut self, id: u64, r: Rect) -> Interaction {
        if !self.input_enabled {
            return Interaction::default();
        }
        let inside = self.hit(r);
        if self.just_pressed && inside && self.active_id.is_none() {
            self.active_id = Some(id);
        }
        let active = self.active_id == Some(id);
        let hovered = inside && (self.active_id.is_none() || active);
        if hovered {
            self.hover_id = Some(id);
            if self.cursor == 0 {
                self.cursor = 1;
            }
        }
        let clicked = self.just_released && active && inside && !self.drag_exceeded;
        Interaction {
            hovered,
            pressed: active && self.pointer_down,
            clicked,
            active,
            just_pressed_inside: self.just_pressed && active,
        }
    }

    pub fn button(&mut self, id: &str, r: Rect, label: &str, style: BtnStyle, size: f32) -> bool {
        let wid = hash_id(id);
        let it = self.interact(wid, r);
        let p = self.palette;
        let (bg, fg) = match style {
            BtnStyle::Primary => {
                let bg = if it.pressed {
                    self.c(p.accent_dim, 1.0)
                } else if it.hovered {
                    Ui::mix(p.accent, p.text, 0.15, 1.0)
                } else {
                    self.c(p.accent, 1.0)
                };
                (bg, self.c(crate::theme::ON_ACCENT, 1.0))
            }
            BtnStyle::Secondary => {
                let col = if it.pressed {
                    p.accent_dim
                } else if it.hovered {
                    rgb::RGB8 {
                        r: p.surface_elevated.r.saturating_add(22),
                        g: p.surface_elevated.g.saturating_add(22),
                        b: p.surface_elevated.b.saturating_add(24),
                    }
                } else {
                    p.surface_elevated
                };
                (self.c(col, 1.0), self.c(p.text, 1.0))
            }
            BtnStyle::Ghost => {
                let bg = if it.pressed {
                    self.c(p.accent, 0.2)
                } else if it.hovered {
                    self.c(p.surface_elevated, 0.9)
                } else {
                    [0.0, 0.0, 0.0, 0.0]
                };
                (bg, self.c(if it.hovered || it.pressed { p.accent } else { p.text }, 1.0))
            }
            BtnStyle::Danger => {
                let bg = if it.pressed {
                    self.c(p.error, 0.75)
                } else {
                    self.c(p.error, if it.hovered { 1.0 } else { 0.9 })
                };
                (bg, self.c(rgb::RGB8 { r: 255, g: 245, b: 245 }, 1.0))
            }
        };
        let radius = (r.h * 0.28).min(14.0);
        if bg[3] > 0.0 {
            self.rect(r, bg, radius);
        }
        self.text_mid(r.cx(), r.cy(), label, size, fg, true, Align::Center);
        it.clicked
    }

    /// Icon button using a caller-supplied draw closure. Returns clicked.
    pub fn icon_button<F: FnOnce(&mut Ui, Rect, [f32; 4])>(
        &mut self,
        id: &str,
        r: Rect,
        active: bool,
        enabled: bool,
        draw: F,
    ) -> bool {
        let wid = hash_id(id);
        let it = if enabled {
            self.interact(wid, r)
        } else {
            Interaction::default()
        };
        let p = self.palette;
        if it.pressed {
            self.rect(r, self.c(p.accent, 0.25), 10.0);
        } else if it.hovered && enabled {
            self.rect(r, self.c(p.surface_elevated, 0.95), 10.0);
        }
        let col = if !enabled {
            self.c(p.text_disabled, 1.0)
        } else if active {
            self.c(p.accent, 1.0)
        } else {
            self.c(p.text, 1.0)
        };
        draw(self, r.inset(r.w.min(r.h) * 0.24), col);
        it.clicked
    }

    /// Snapseed-style horizontal value slider. Returns true if the value changed.
    #[allow(clippy::too_many_arguments)]
    pub fn slider(
        &mut self,
        id: &str,
        r: Rect,
        label: &str,
        value: &mut f32,
        min: f32,
        max: f32,
        default: f32,
        accent: rgb::RGB8,
    ) -> bool {
        let wid = hash_id(id);
        let it = self.interact(wid, r);
        let p = self.palette;
        let label_w = (r.w * 0.30).clamp(70.0, 150.0);
        let value_w = 56.0;
        let track = Rect::new(r.x + label_w, r.cy() - 3.0, (r.w - label_w - value_w).max(10.0), 6.0);
        let mut changed = false;
        let map = |px: f32| -> f32 {
            let f = ((px - track.x) / track.w).clamp(0.0, 1.0);
            min + f * (max - min)
        };
        if it.just_pressed_inside {
            let nv = map(self.pointer.0);
            if (nv - *value).abs() > 1e-6 {
                *value = nv;
                changed = true;
            }
        } else if it.active && (self.pointer_down || self.just_released) {
            let nv = map(self.pointer.0);
            if (nv - *value).abs() > 1e-6 {
                *value = nv;
                changed = true;
            }
        }

        // Row background highlight when active/hovered
        if it.active || it.hovered {
            self.rect(r.inset_xy(-6.0, 1.0), self.c(p.surface_elevated, if it.active { 0.9 } else { 0.5 }), 10.0);
        }
        let label_col = if it.active { self.c(p.text, 1.0) } else { self.c(p.text_secondary, 1.0) };
        self.text_mid(r.x + 4.0, r.cy(), label, 14.0, label_col, it.active, Align::Left);

        // Track + origin fill
        self.rect(track, self.c(p.divider, 1.0), 3.0);
        let origin_f = ((default.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0);
        let value_f = ((value.clamp(min, max) - min) / (max - min)).clamp(0.0, 1.0);
        let ox = track.x + track.w * origin_f;
        let vx = track.x + track.w * value_f;
        let fill = self.c(accent, 1.0);
        self.rect(Rect::new(ox.min(vx), track.y, (vx - ox).abs(), track.h), fill, 3.0);
        let kr = if it.active || it.hovered { 10.0 } else { 8.0 };
        self.circle(vx, track.cy(), kr, self.c(p.text, 1.0));
        if it.active || it.hovered {
            self.circle(vx, track.cy(), kr - 3.0, fill);
        }
        // Tick mark at origin
        self.circle(ox, track.cy(), 1.5, self.c(p.text, 0.55));

        let val_text = if (max - min) <= 2.0 {
            format!("{:.2}", value)
        } else {
            format!("{:.0}", value.round())
        };
        let val_col = if it.active { self.c(p.accent, 1.0) } else { self.c(p.text, 1.0) };
        self.text_mid(r.right() - 4.0, r.cy(), &val_text, 14.0, val_col, true, Align::Right);
        changed
    }

    pub fn chip(&mut self, id: &str, r: Rect, label: &str, selected: bool) -> bool {
        let wid = hash_id(id);
        let it = self.interact(wid, r);
        let p = self.palette;
        let (bg, fg) = if selected {
            (self.c(p.accent, 1.0), self.c(crate::theme::ON_ACCENT, 1.0))
        } else if it.hovered {
            (self.c(p.divider, 1.0), self.c(p.text, 1.0))
        } else {
            (self.c(p.surface_elevated, 1.0), self.c(p.text_secondary, 1.0))
        };
        self.rect(r, bg, r.h * 0.5);
        self.text_mid(r.cx(), r.cy(), label, (r.h * 0.38).clamp(11.0, 14.0), fg, selected, Align::Center);
        it.clicked
    }

    /// Text input field. Returns true when the text changed.
    pub fn text_input(&mut self, id: &str, r: Rect, text: &mut String, placeholder: &str, max_len: usize) -> bool {
        let wid = hash_id(id);
        let it = self.interact(wid, r);
        let p = self.palette;
        if self.just_pressed && !self.hit(r) && self.focus_id == Some(wid) {
            self.focus_id = None;
        }
        if it.just_pressed_inside {
            self.focus_id = Some(wid);
        }
        let focused = self.focus_id == Some(wid) && self.input_enabled;
        let mut changed = false;
        if focused && !self.keys.is_empty() {
            let keys = std::mem::take(&mut self.keys);
            for k in keys {
                match k {
                    Key::Char(c) => {
                        if !c.is_control() && text.chars().count() < max_len {
                            text.push(c);
                            changed = true;
                        }
                    }
                    Key::Backspace => {
                        if text.pop().is_some() {
                            changed = true;
                        }
                    }
                    Key::Enter => {
                        self.focus_id = None;
                        self.submit = true;
                    }
                    Key::Escape => {
                        self.focus_id = None;
                    }
                    other => self.keys.push(other),
                }
            }
        }
        let border = if focused { self.c(p.accent, 1.0) } else { self.c(p.divider, 1.0) };
        self.card(r, self.c(p.surface_elevated, 1.0), border, 10.0);
        let tx = r.x + 14.0;
        let ty = r.cy();
        // Show the tail of the text so the caret stays inside the box.
        let avail = (r.w - 28.0).max(10.0);
        let shown: String = if self.text_width(text, 15.0) <= avail {
            text.clone()
        } else {
            let chars: Vec<char> = text.chars().collect();
            let mut start = 1;
            while start + 1 < chars.len() {
                let cand: String = chars[start..].iter().collect();
                if self.text_width(&cand, 15.0) <= avail {
                    break;
                }
                start += 1;
            }
            chars[start..].iter().collect()
        };
        if text.is_empty() {
            self.text_mid(tx, ty, placeholder, 15.0, self.c(p.text_disabled, 1.0), false, Align::Left);
        } else {
            self.text_mid(tx, ty, &shown, 15.0, self.c(p.text, 1.0), false, Align::Left);
        }
        if focused && (self.time * 1.6).fract() < 0.55 {
            let w = self.text_width(&shown, 15.0);
            let cx = (tx + w + 1.0).min(r.right() - 8.0);
            self.rect(Rect::new(cx, r.y + 10.0, 2.0, r.h - 20.0), self.c(p.accent, 1.0), 1.0);
        }
        changed
    }

    /// Horizontal carousel scroll helper: updates offset from drag/wheel inside `view`.
    /// Returns the (clamped) offset.
    pub fn scroll_x(&mut self, _id: &str, view: Rect, offset: &mut f32, content_w: f32) -> bool {
        let max_off = (content_w - view.w).max(0.0);
        let mut changed = false;
        // The items inside the strip claim `active_id` on press, so drag
        // scrolling works off the raw pointer state instead of `it.active`.
        if self.input_enabled
            && self.pointer_down
            && view.contains(self.press_pos)
            && self.hit(view)
            && self.pointer_dx.abs() > 0.0
        {
            let no = (*offset - self.pointer_dx).clamp(0.0, max_off);
            if (no - *offset).abs() > 0.01 {
                *offset = no;
                changed = true;
            }
        }
        if self.input_enabled && !self.pointer_down && self.hit(view) && self.scroll.abs() > 0.01 {
            let no = (*offset + self.scroll * 28.0).clamp(0.0, max_off);
            if (no - *offset).abs() > 0.01 {
                *offset = no;
                changed = true;
            }
        }
        *offset = offset.clamp(0.0, max_off);
        changed
    }
}
