//! Bottom panels for every editing tool (sliders, chips, curve editor, …).

use super::session::*;
use crate::filters::*;
use crate::ui::{hash_id, Align, BtnStyle, Rect, Ui};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelCmd {
    None,
    PickSecond,
}

pub struct PanelOut {
    pub changed: bool,
    pub cmd: PanelCmd,
}

impl PanelOut {
    fn new() -> Self {
        PanelOut { changed: false, cmd: PanelCmd::None }
    }
}

fn slider_row(
    ui: &mut Ui,
    pid: &str,
    r: Rect,
    label: &str,
    val: &mut f32,
    min: f32,
    max: f32,
    default: f32,
) -> bool {
    let accent = ui.palette.accent;
    ui.slider(&format!("sl-{pid}-{label}"), r, label, val, min, max, default, accent)
}

/// Horizontal row of selectable chips. Uses label-measured widths; falls back
/// to drag/wheel scrolling when the row doesn't fit.
pub fn chip_row(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    labels: &[&str],
    selected: usize,
    scroll: &mut f32,
) -> Option<usize> {
    let widths: Vec<f32> = labels
        .iter()
        .map(|l| (ui.text_width(l, 13.0) + 28.0).max(50.0))
        .collect();
    let gap = 8.0;
    let total: f32 = widths.iter().sum::<f32>() + gap * labels.len().saturating_sub(1) as f32;
    let mut clicked = None;
    if total <= r.w {
        let mut x = r.x;
        for (i, l) in labels.iter().enumerate() {
            let cr = Rect::new(x, r.y, widths[i], r.h);
            if ui.chip(&format!("chip-{id}-{i}"), cr, l, i == selected) {
                clicked = Some(i);
            }
            x += widths[i] + gap;
        }
    } else {
        ui.push_clip(r);
        let off = *scroll;
        let mut x = r.x - off;
        for (i, l) in labels.iter().enumerate() {
            let cr = Rect::new(x, r.y, widths[i], r.h);
            if cr.right() > r.x - 2.0 && cr.x < r.right() + 2.0 {
                if ui.chip(&format!("chip-{id}-{i}"), cr, l, i == selected) {
                    clicked = Some(i);
                }
            }
            x += widths[i] + gap;
        }
        ui.pop_clip();
        ui.scroll_x(&format!("chipsx-{id}"), r, scroll, total);
    }
    clicked
}

fn swatch_row(
    ui: &mut Ui,
    pid: &str,
    r: Rect,
    colors: &[(&str, [u8; 3])],
    sel: usize,
) -> Option<usize> {
    let mut clicked = None;
    let size = r.h;
    let mut x = r.x;
    for (i, (name, col)) in colors.iter().enumerate() {
        let cr = Rect::new(x, r.y, size, size);
        let it = ui.interact(hash_id(&format!("sw-{pid}-{i}")), cr);
        let p = ui.palette;
        let border = if i == sel {
            ui.c(p.accent, 1.0)
        } else if it.hovered {
            ui.c(p.text_secondary, 1.0)
        } else {
            ui.c(p.divider, 1.0)
        };
        ui.rect(cr, border, 8.0);
        ui.rect(cr.inset(3.0), ui.rgba(col[0], col[1], col[2], 1.0), 6.0);
        if it.clicked {
            clicked = Some(i);
        }
        let _ = name;
        x += size + 8.0;
    }
    clicked
}

fn small_button(ui: &mut Ui, id: &str, r: Rect, label: &str, style: BtnStyle) -> bool {
    ui.button(id, r, label, style, 13.0)
}

fn toggle_chip(ui: &mut Ui, id: &str, r: Rect, label: &str, on: bool) -> bool {
    ui.chip(id, r, label, on)
}

// ============================================================
// Curve helpers
// ============================================================

fn eval_curve(pts: &[[f32; 2]], x: f32) -> f32 {
    if pts.is_empty() {
        return x;
    }
    if x <= pts[0][0] {
        return pts[0][1];
    }
    let last = pts[pts.len() - 1];
    if x >= last[0] {
        return last[1];
    }
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x >= a[0] && x <= b[0] {
            let t = if (b[0] - a[0]).abs() < 1e-6 { 0.0 } else { (x - a[0]) / (b[0] - a[0]) };
            let ts = t * t * (3.0 - 2.0 * t);
            return a[1] + (b[1] - a[1]) * ts;
        }
    }
    x
}

fn curves_graph(
    ui: &mut Ui,
    id: &str,
    g: Rect,
    pts: &mut Vec<[f32; 2]>,
    sel: &mut Option<usize>,
    ch: usize,
) -> bool {
    let wid = hash_id(id);
    let it = ui.interact(wid, g);
    let p = ui.palette;
    ui.card(g, ui.c(p.surface_elevated, 1.0), ui.c(p.divider, 1.0), 10.0);
    // grid
    for i in 1..4 {
        let f = i as f32 / 4.0;
        let gx = g.x + g.w * f;
        let gy = g.y + g.h * f;
        ui.rect(Rect::new(gx - 0.5, g.y + 1.0, 1.0, g.h - 2.0), ui.c(p.divider, 0.9), 0.0);
        ui.rect(Rect::new(g.x + 1.0, gy - 0.5, g.w - 2.0, 1.0), ui.c(p.divider, 0.9), 0.0);
    }
    // identity diagonal
    ui.line(g.x, g.bottom(), g.right(), g.y, 1.0, ui.with_alpha(ui.c(p.text_disabled, 1.0), 0.45));

    let map = |pt: [f32; 2]| -> (f32, f32) { (g.x + pt[0] * g.w, g.bottom() - pt[1] * g.h) };
    let mut changed = false;

    // press: pick existing point or add a new one
    if it.just_pressed_inside {
        let (px, py) = ui.pointer;
        let mut best: Option<(usize, f32)> = None;
        for (i, pt) in pts.iter().enumerate() {
            let (x, y) = map(*pt);
            let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
            if d < 16.0 && best.map_or(true, |b| d < b.1) {
                best = Some((i, d));
            }
        }
        if let Some((i, _)) = best {
            *sel = Some(i);
        } else if pts.len() < 16 && g.contains((px, py)) {
            let nx = ((px - g.x) / g.w).clamp(0.01, 0.99);
            let ny = ((g.bottom() - py) / g.h).clamp(0.0, 1.0);
            pts.push([nx, ny]);
            pts.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
            let idx = pts.iter().position(|q| q[0] == nx && q[1] == ny).unwrap_or(0);
            *sel = Some(idx);
            changed = true;
        }
    }

    // drag the selected point
    if it.active && ui.pointer_down {
        if let Some(i) = *sel {
            if i < pts.len() {
                let (px, py) = ui.pointer;
                let is_first = i == 0;
                let is_last = i == pts.len() - 1;
                let lo = if is_first { 0.0 } else { pts[i - 1][0] + 0.02 };
                let hi = if is_last { 1.0 } else { pts[i + 1][0] - 0.02 };
                let mut nx = ((px - g.x) / g.w).clamp(lo.min(hi), hi.max(lo));
                if is_first {
                    nx = 0.0;
                }
                if is_last {
                    nx = 1.0;
                }
                let ny = ((g.bottom() - py) / g.h).clamp(0.0, 1.0);
                if (nx - pts[i][0]).abs() > 1e-4 || (ny - pts[i][1]).abs() > 1e-4 {
                    pts[i] = [nx, ny];
                    changed = true;
                }
            }
        }
    }

    // Delete selected interior point via keyboard
    if ui.focus_id.is_none() && !ui.keys.is_empty() {
        if let Some(i) = *sel {
            if i > 0 && i + 1 < pts.len() {
                let del = ui
                    .keys
                    .iter()
                    .any(|k| matches!(k, crate::ui::Key::Delete | crate::ui::Key::Backspace));
                if del {
                    pts.remove(i);
                    *sel = Some((i.saturating_sub(1)).min(pts.len() - 1));
                    changed = true;
                    ui.keys.retain(|k| !matches!(k, crate::ui::Key::Delete | crate::ui::Key::Backspace));
                }
            }
        }
    }

    // curve polyline
    let curve_col = match ch {
        1 => [0.94, 0.30, 0.30, 1.0],
        2 => [0.32, 0.82, 0.45, 1.0],
        3 => [0.36, 0.60, 1.0, 1.0],
        _ => ui.c(p.accent, 1.0),
    };
    let steps = 56;
    let mut prev: Option<(f32, f32)> = None;
    for i in 0..=steps {
        let x = i as f32 / steps as f32;
        let y = eval_curve(pts, x).clamp(0.0, 1.0);
        let pt = map([x, y]);
        if let Some(pr) = prev {
            ui.line(pr.0, pr.1, pt.0, pt.1, 2.6, curve_col);
        }
        prev = Some(pt);
    }
    // control points
    for (i, pt) in pts.iter().enumerate() {
        let (x, y) = map(*pt);
        let is_sel = *sel == Some(i);
        let rad = if is_sel { 6.5 } else { 4.5 };
        ui.circle(x, y, rad + 1.5, ui.c(p.bg, 1.0));
        ui.circle(x, y, rad, if is_sel { ui.c(p.accent, 1.0) } else { curve_col });
    }
    changed
}

// ============================================================
// Panel entry point
// ============================================================

impl ToolSession {
    pub fn draw_panel(&mut self, ui: &mut Ui, r: Rect, img_aspect: f32) -> PanelOut {
        let mut out = PanelOut::new();
        let p = ui.palette;
        match &mut self.kind {
            // ----------------------------------------------------
            SessionKind::Tune { p: tune, sel } => {
                if let Some(i) = chip_row(ui, "tune-params", Rect::new(r.x, r.y, r.w, 30.0), &TUNE_PARAMS, *sel, &mut self.scroll[0]) {
                    *sel = i;
                }
                let v = tune_ref(tune, *sel);
                let srow = Rect::new(r.x, r.y + 52.0, r.w, 40.0);
                if slider_row(ui, "tune", srow, TUNE_PARAMS[*sel], v, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 104.0, "Swipe up/down on the photo to pick a parameter, left/right to change it.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Detail { p: d } => {
                if slider_row(ui, "detail", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Structure", &mut d.structure, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "detail", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Sharpening", &mut d.sharpening, 0.0, 100.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Structure brings out fine detail and local contrast; Sharpening crisps up edges.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Curves { ch, curves, drag } => {
                let gsize = (r.h - 2.0).clamp(110.0, 230.0);
                let g = Rect::new(r.x, r.y + 1.0, gsize, gsize);
                let ch_names = ["RGB", "R", "G", "B"];
                if curves_graph(ui, "curves-graph", g, &mut curves[*ch], drag, *ch) {
                    out.changed = true;
                }
                let rx = g.right() + 22.0;
                let rw = (r.right() - rx).max(160.0);
                // channel chips
                let mut cx = rx;
                for (i, name) in ch_names.iter().enumerate() {
                    let cw = 58.0;
                    if ui.chip(&format!("curves-ch-{i}"), Rect::new(cx, r.y + 2.0, cw, 30.0), name, *ch == i) {
                        *ch = i;
                        *drag = None;
                    }
                    cx += cw + 8.0;
                }
                ui.text(rx, r.y + 42.0, &format!("Channel: {}", ch_names[*ch]), 13.0, ui.c(p.text_secondary, 1.0), false, Align::Left);
                let hint = "Click the graph to add a point, drag to shape\nthe tone curve. Select a point and press\nDelete to remove it.";
                ui.text_wrapped(rx, r.y + 62.0, rw, hint, 12.0, ui.c(p.text_disabled, 1.0), false);
                // buttons
                let by = r.bottom() - 34.0;
                if small_button(ui, "curves-reset-ch", Rect::new(rx, by, 118.0, 30.0), "Reset Channel", BtnStyle::Secondary) {
                    curves[*ch] = vec![[0.0, 0.0], [0.25, 0.25], [0.5, 0.5], [0.75, 0.75], [1.0, 1.0]];
                    *drag = None;
                    out.changed = true;
                }
                if small_button(ui, "curves-reset-all", Rect::new(rx + 126.0, by, 96.0, 30.0), "Reset All", BtnStyle::Secondary) {
                    for c in curves.iter_mut() {
                        *c = vec![[0.0, 0.0], [0.25, 0.25], [0.5, 0.5], [0.75, 0.75], [1.0, 1.0]];
                    }
                    *drag = None;
                    out.changed = true;
                }
            }
            // ----------------------------------------------------
            SessionKind::WhiteBalance { p: w } => {
                if slider_row(ui, "wb", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Temperature", &mut w.temperature, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "wb", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Tint", &mut w.tint, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Temperature: cool blue ↔ warm orange.  Tint: green ↔ magenta.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Crop { rect, turns, flip_h, flip_v, straighten, aspect, .. } => {
                if let Some(i) = chip_row(ui, "crop-aspect", Rect::new(r.x, r.y, r.w, 30.0), &CROP_ASPECTS, *aspect, &mut self.scroll[0]) {
                    *aspect = i;
                    *rect = super::editor::constrain_crop(*rect, i, img_aspect);
                    out.changed = true;
                }
                let srow = Rect::new(r.x, r.y + 38.0, r.w, 34.0);
                if slider_row(ui, "crop", srow, "Straighten", straighten, -45.0, 45.0, 0.0) {
                    out.changed = true;
                }
                let brow = Rect::new(r.x, r.y + 80.0, r.w, 34.0);
                let gap = 6.0;
                let bw = (r.w - gap * 4.0) / 5.0;
                let mut bx = brow.x;
                if small_button(ui, "crop-left", Rect::new(bx, brow.y, bw, brow.h), "Rotate Left", BtnStyle::Secondary) {
                    *turns = (*turns - 1).rem_euclid(4);
                    *rect = [0.0, 0.0, 1.0, 1.0];
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "crop-right", Rect::new(bx, brow.y, bw, brow.h), "Rotate Right", BtnStyle::Secondary) {
                    *turns = (*turns + 1).rem_euclid(4);
                    *rect = [0.0, 0.0, 1.0, 1.0];
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "crop-fliph", Rect::new(bx, brow.y, bw, brow.h), "Flip H", BtnStyle::Secondary) {
                    *flip_h = !*flip_h;
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "crop-flipv", Rect::new(bx, brow.y, bw, brow.h), "Flip V", BtnStyle::Secondary) {
                    *flip_v = !*flip_v;
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "crop-reset", Rect::new(bx, brow.y, bw, brow.h), "Reset", BtnStyle::Ghost) {
                    *rect = [0.0, 0.0, 1.0, 1.0];
                    *turns = 0;
                    *flip_h = false;
                    *flip_v = false;
                    *straighten = 0.0;
                    *aspect = 1;
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 122.0, "Drag the crop corners or move the frame directly on the photo.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Rotate { turns, flip_h, flip_v, straighten } => {
                let brow = Rect::new(r.x, r.y + 4.0, r.w, 36.0);
                let gap = 6.0;
                let bw = (r.w - gap * 4.0) / 5.0;
                let mut bx = brow.x;
                if small_button(ui, "rot-left", Rect::new(bx, brow.y, bw, brow.h), "Rotate Left", BtnStyle::Secondary) {
                    *turns = (*turns - 1).rem_euclid(4);
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "rot-right", Rect::new(bx, brow.y, bw, brow.h), "Rotate Right", BtnStyle::Secondary) {
                    *turns = (*turns + 1).rem_euclid(4);
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "rot-fliph", Rect::new(bx, brow.y, bw, brow.h), if *flip_h { "Flip H: On" } else { "Flip H" }, BtnStyle::Secondary) {
                    *flip_h = !*flip_h;
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "rot-flipv", Rect::new(bx, brow.y, bw, brow.h), if *flip_v { "Flip V: On" } else { "Flip V" }, BtnStyle::Secondary) {
                    *flip_v = !*flip_v;
                    out.changed = true;
                }
                bx += bw + gap;
                if small_button(ui, "rot-reset", Rect::new(bx, brow.y, bw, brow.h), "Reset", BtnStyle::Ghost) {
                    *turns = 0;
                    *flip_h = false;
                    *flip_v = false;
                    *straighten = 0.0;
                    out.changed = true;
                }
                if slider_row(ui, "rot", Rect::new(r.x, r.y + 52.0, r.w, 36.0), "Straighten", straighten, -45.0, 45.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 102.0, &format!("Rotation: {}°   ·   The image auto-zooms so no empty corners appear.", (turns.rem_euclid(4)) * 90), 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Expand { amount } => {
                if slider_row(ui, "expand", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "All Sides", amount, 0.0, 40.0, 8.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 56.0, "Expand extends the photo by mirroring the edges — works great for adding breathing room.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::LensBlur { strength, transition, shape, .. } => {
                if let Some(i) = chip_row(ui, "blur-shape", Rect::new(r.x, r.y, r.w, 30.0), &BLUR_SHAPES, *shape, &mut self.scroll[0]) {
                    *shape = i;
                    out.changed = true;
                }
                if slider_row(ui, "blur", Rect::new(r.x, r.y + 38.0, r.w, 34.0), "Blur Strength", strength, 0.0, 100.0, 45.0) {
                    out.changed = true;
                }
                if slider_row(ui, "blur", Rect::new(r.x, r.y + 76.0, r.w, 34.0), "Transition", transition, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
            }
            // ----------------------------------------------------
            SessionKind::Vignette { p: v } => {
                if slider_row(ui, "vig", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Amount", &mut v.amount, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "vig", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Size", &mut v.size, 10.0, 90.0, 50.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Negative Amount darkens the edges; positive brightens them.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            // ----------------------------------------------------
            SessionKind::Tonality { p: t } => {
                if slider_row(ui, "tonal", Rect::new(r.x, r.y + 2.0, r.w, 32.0), "Highlights", &mut t.highlights, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "tonal", Rect::new(r.x, r.y + 37.0, r.w, 32.0), "Midtones", &mut t.midtones, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "tonal", Rect::new(r.x, r.y + 72.0, r.w, 32.0), "Shadows", &mut t.shadows, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 112.0, "Tonal contrast: boosts or softens local contrast per tonal range.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::ColorMixer { p: m, sel } => {
                if let Some(i) = chip_row(ui, "mixer", Rect::new(r.x, r.y, r.w, 30.0), &crate::extra::MIX_NAMES, *sel, &mut self.scroll[0]) {
                    *sel = i;
                }
                let i = (*sel).min(7);
                let pid = format!("mixer{i}");
                let [hue, sat, lum] = &mut m.adj[i];
                if slider_row(ui, &pid, Rect::new(r.x, r.y + 38.0, r.w, 32.0), "Hue", hue, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, &pid, Rect::new(r.x, r.y + 72.0, r.w, 32.0), "Saturation", sat, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, &pid, Rect::new(r.x, r.y + 106.0, r.w, 32.0), "Luminance", lum, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
            }
            SessionKind::Perspective { p: pp } => {
                if slider_row(ui, "persp", Rect::new(r.x, r.y + 2.0, r.w, 30.0), "Vertical", &mut pp.vertical, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "persp", Rect::new(r.x, r.y + 34.0, r.w, 30.0), "Horizontal", &mut pp.horizontal, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "persp", Rect::new(r.x, r.y + 66.0, r.w, 30.0), "Rotate", &mut pp.rotate, -45.0, 45.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "persp", Rect::new(r.x, r.y + 98.0, r.w, 30.0), "Scale", &mut pp.scale, 50.0, 150.0, 100.0) {
                    out.changed = true;
                }
            }
            SessionKind::Bloom { amount, radius } => {
                if slider_row(ui, "bloom", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Amount", amount, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                if slider_row(ui, "bloom", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Radius", radius, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Bloom: a soft glow spilling from the bright areas.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Halation { amount, radius } => {
                if slider_row(ui, "halation", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Amount", amount, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                if slider_row(ui, "halation", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Radius", radius, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Halation: warm red fringe around highlights, like real film.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Hdr { strength } => {
                if slider_row(ui, "hdr", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Strength", strength, 0.0, 100.0, 40.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 56.0, "HDR Scape lifts shadows and tames highlights for a rich, detailed look.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Glow { glow, warmth } => {
                if slider_row(ui, "glow", Rect::new(r.x, r.y + 6.0, r.w, 34.0), "Glow", glow, 0.0, 100.0, 40.0) {
                    out.changed = true;
                }
                if slider_row(ui, "glow", Rect::new(r.x, r.y + 44.0, r.w, 34.0), "Warmth", warmth, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 96.0, "Glamour Glow adds a soft, dreamy bloom — perfect for portraits.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Drama { texture, brightness, saturation } => {
                if slider_row(ui, "drama", Rect::new(r.x, r.y + 2.0, r.w, 32.0), "Texture", texture, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                if slider_row(ui, "drama", Rect::new(r.x, r.y + 37.0, r.w, 32.0), "Brightness", brightness, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "drama", Rect::new(r.x, r.y + 72.0, r.w, 32.0), "Saturation", saturation, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
            }
            SessionKind::Grunge { style, strength } => {
                if let Some(i) = chip_row(ui, "grunge-style", Rect::new(r.x, r.y, r.w, 30.0), &GRUNGE_STYLES, *style, &mut self.scroll[0]) {
                    *style = i;
                    out.changed = true;
                }
                if slider_row(ui, "grunge", Rect::new(r.x, r.y + 40.0, r.w, 34.0), "Strength", strength, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
            }
            SessionKind::GrainyFilm { style, grain } => {
                if let Some(i) = chip_row(ui, "grain-style", Rect::new(r.x, r.y, r.w, 30.0), &GRAIN_FILM_STYLES, *style, &mut self.scroll[0]) {
                    *style = i;
                    out.changed = true;
                }
                if slider_row(ui, "grain", Rect::new(r.x, r.y + 40.0, r.w, 34.0), "Grain", grain, 0.0, 100.0, 40.0) {
                    out.changed = true;
                }
            }
            SessionKind::Bw { p: b, sel } => {
                if let Some(i) = chip_row(ui, "bw-params", Rect::new(r.x, r.y, r.w, 30.0), &BW_PARAMS, *sel, &mut self.scroll[0]) {
                    *sel = i;
                }
                let (v, lo, hi, def) = match *sel {
                    0 => (&mut b.contrast, -100.0, 100.0, 0.0),
                    1 => (&mut b.red_mix, -100.0, 100.0, 0.0),
                    2 => (&mut b.green_mix, -100.0, 100.0, 0.0),
                    3 => (&mut b.blue_mix, -100.0, 100.0, 0.0),
                    _ => (&mut b.tint, -100.0, 100.0, 0.0),
                };
                if slider_row(ui, "bw", Rect::new(r.x, r.y + 50.0, r.w, 40.0), BW_PARAMS[*sel], v, lo, hi, def) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 104.0, "Channel mixers change how colors turn to gray. Tint: cool ↔ sepia.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Noir { contrast, grain, vignette } => {
                if slider_row(ui, "noir", Rect::new(r.x, r.y + 2.0, r.w, 32.0), "Contrast", contrast, 0.0, 100.0, 50.0) {
                    out.changed = true;
                }
                if slider_row(ui, "noir", Rect::new(r.x, r.y + 37.0, r.w, 32.0), "Grain", grain, 0.0, 100.0, 30.0) {
                    out.changed = true;
                }
                if slider_row(ui, "noir", Rect::new(r.x, r.y + 72.0, r.w, 32.0), "Vignette", vignette, 0.0, 100.0, 20.0) {
                    out.changed = true;
                }
            }
            SessionKind::Retrolux { style, intensity } => {
                if let Some(i) = chip_row(ui, "retro-style", Rect::new(r.x, r.y, r.w, 30.0), &RETROLUX_STYLES, *style, &mut self.scroll[0]) {
                    *style = i;
                    out.changed = true;
                }
                if slider_row(ui, "retro", Rect::new(r.x, r.y + 40.0, r.w, 34.0), "Intensity", intensity, 0.0, 100.0, 60.0) {
                    out.changed = true;
                }
            }
            SessionKind::Vintage { style, intensity } => {
                if let Some(i) = chip_row(ui, "vintage-style", Rect::new(r.x, r.y, r.w, 30.0), &VINTAGE_STYLES, *style, &mut self.scroll[0]) {
                    *style = i;
                    out.changed = true;
                }
                if slider_row(ui, "vintage", Rect::new(r.x, r.y + 40.0, r.w, 34.0), "Intensity", intensity, 0.0, 100.0, 60.0) {
                    out.changed = true;
                }
            }
            SessionKind::LensFlare { style, strength, .. } => {
                if let Some(i) = chip_row(ui, "flare-style", Rect::new(r.x, r.y, r.w, 30.0), &FLARE_STYLES, *style, &mut self.scroll[0]) {
                    *style = i;
                    out.changed = true;
                }
                if slider_row(ui, "flare", Rect::new(r.x, r.y + 40.0, r.w, 34.0), "Strength", strength, 0.0, 100.0, 60.0) {
                    out.changed = true;
                }
                ui.text(r.x + 4.0, r.y + 90.0, "Click or drag on the photo to position the light source.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Selective { points, sel, param, .. } => {
                if let Some(i) = chip_row(ui, "sel-params", Rect::new(r.x, r.y, r.w, 30.0), &SELECTIVE_PARAMS, *param, &mut self.scroll[0]) {
                    *param = i;
                }
                let n = points.len();
                if n > 0 {
                    *sel = (*sel).min(n - 1);
                    let pt = &mut points[*sel];
                    let (v, lo, hi, def): (&mut f32, f32, f32, f32) = match *param {
                        0 => (&mut pt.brightness, -100.0, 100.0, 0.0),
                        1 => (&mut pt.contrast, -100.0, 100.0, 0.0),
                        2 => (&mut pt.saturation, -100.0, 100.0, 0.0),
                        3 => (&mut pt.structure, -100.0, 100.0, 0.0),
                        _ => (&mut pt.radius, 0.05, 0.60, 0.25),
                    };
                    if slider_row(ui, "sel", Rect::new(r.x, r.y + 38.0, r.w, 38.0), SELECTIVE_PARAMS[*param], v, lo, hi, def) {
                        out.changed = true;
                    }
                }
                let row = Rect::new(r.x, r.y + 86.0, r.w, 30.0);
                let count = format!("Point {} of {}  ·  Click photo to add a point, drag to move", if n == 0 { 0 } else { *sel + 1 }, n);
                ui.text_mid(row.x + 2.0, row.cy(), &count, 12.0, ui.c(p.text_secondary, 1.0), false, Align::Left);
                let del_w = 112.0;
                let del = Rect::new(row.right() - del_w, row.y, del_w, row.h);
                if small_button(ui, "sel-del", del, "Remove Point", BtnStyle::Ghost) && n > 0 {
                    points.remove(*sel);
                    *sel = sel.saturating_sub(1);
                    out.changed = true;
                }
            }
            SessionKind::Healing { strokes, radius, .. } => {
                if slider_row(ui, "heal", Rect::new(r.x, r.y + 4.0, r.w, 34.0), "Brush Size", radius, 8.0, 90.0, 24.0) {
                    // radius is display-only, never invalidates preview
                }
                let row = Rect::new(r.x, r.y + 48.0, r.w, 32.0);
                ui.text_mid(row.x + 2.0, row.cy(), &format!("{} healing stroke(s) painted", strokes.len()), 12.0, ui.c(p.text_secondary, 1.0), false, Align::Left);
                let bw = 120.0;
                if small_button(ui, "heal-undo", Rect::new(row.right() - bw, row.y, bw, row.h), "Undo Stroke", BtnStyle::Secondary) {
                    if strokes.pop().is_some() {
                        out.changed = true;
                    }
                }
                ui.text(r.x + 4.0, r.y + 90.0, "Paint over blemishes and unwanted objects — they are replaced from the surrounding area.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
            SessionKind::Brush { strokes, p: bp, sel, radius, .. } => {
                if let Some(i) = chip_row(ui, "brush-params", Rect::new(r.x, r.y, r.w, 28.0), &BRUSH_PARAMS, *sel, &mut self.scroll[0]) {
                    *sel = i;
                }
                let (v, label) = match *sel {
                    0 => (&mut bp.brightness, "Exposure"),
                    1 => (&mut bp.saturation, "Saturation"),
                    _ => (&mut bp.temperature, "Temperature"),
                };
                if slider_row(ui, "brush", Rect::new(r.x, r.y + 32.0, r.w, 32.0), label, v, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
                if slider_row(ui, "brush", Rect::new(r.x, r.y + 66.0, r.w, 32.0), "Brush Size", radius, 8.0, 90.0, 34.0) {
                    // display only
                }
                let row = Rect::new(r.x, r.y + 102.0, r.w, 28.0);
                ui.text_mid(row.x + 2.0, row.cy(), &format!("{} brush stroke(s)", strokes.len()), 12.0, ui.c(p.text_secondary, 1.0), false, Align::Left);
                let bw = 110.0;
                if small_button(ui, "brush-undo", Rect::new(row.right() - bw, row.y, bw, row.h), "Undo Stroke", BtnStyle::Ghost) {
                    if strokes.pop().is_some() {
                        out.changed = true;
                    }
                }
            }
            SessionKind::DoubleExposure { img, name, opacity, mode } => {
                if img.is_none() {
                    let bw = 260.0_f32.min(r.w);
                    let br = Rect::new(r.x + (r.w - bw) * 0.5, r.y + 22.0, bw, 42.0);
                    if ui.button("de-pick", br, "Choose second image…", BtnStyle::Primary, 15.0) {
                        out.cmd = PanelCmd::PickSecond;
                    }
                    ui.text_mid(r.x + r.w * 0.5, r.y + 88.0, "Blend another photo on top of your image", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Center);
                } else {
                    if let Some(i) = chip_row(ui, "de-mode", Rect::new(r.x, r.y, r.w, 30.0), &BLEND_MODES, *mode, &mut self.scroll[0]) {
                        *mode = i;
                        out.changed = true;
                    }
                    if slider_row(ui, "de", Rect::new(r.x, r.y + 38.0, r.w, 34.0), "Opacity", opacity, 0.0, 100.0, 65.0) {
                        out.changed = true;
                    }
                    let row = Rect::new(r.x, r.y + 84.0, r.w, 32.0);
                    let label = format!("Second image: {}", truncate(name, 40));
                    ui.text_mid(row.x + 2.0, row.cy(), &label, 12.0, ui.c(p.text_secondary, 1.0), false, Align::Left);
                    let bw = 132.0;
                    if small_button(ui, "de-change", Rect::new(row.right() - bw, row.y, bw, row.h), "Change Image…", BtnStyle::Secondary) {
                        out.cmd = PanelCmd::PickSecond;
                    }
                }
            }
            SessionKind::Text { p: tp, color, .. } => {
                let in_r = Rect::new(r.x, r.y, r.w, 36.0);
                if ui.text_input("text-input", in_r, &mut tp.text, "Type your text…", 48) {
                    out.changed = true;
                }
                let mut sz = tp.size * 100.0;
                if slider_row(ui, "text", Rect::new(r.x, r.y + 42.0, r.w, 30.0), "Size", &mut sz, 3.0, 25.0, 9.0) {
                    tp.size = sz / 100.0;
                    out.changed = true;
                }
                let mut op = tp.opacity * 100.0;
                if slider_row(ui, "text", Rect::new(r.x, r.y + 74.0, r.w, 30.0), "Opacity", &mut op, 0.0, 100.0, 100.0) {
                    tp.opacity = op / 100.0;
                    out.changed = true;
                }
                let brow = Rect::new(r.x, r.y + 114.0, r.w, 28.0);
                let sw = Rect::new(brow.x, brow.y, 6.0 * 36.0, 28.0);
                if let Some(i) = swatch_row(ui, "text", sw, &TEXT_COLORS, *color) {
                    *color = i;
                    tp.color = TEXT_COLORS[i].1;
                    out.changed = true;
                }
                let bx = brow.x + 6.0 * 36.0 + 10.0;
                if toggle_chip(ui, "text-bold", Rect::new(bx, brow.y, 62.0, 28.0), "Bold", tp.bold) {
                    tp.bold = !tp.bold;
                    out.changed = true;
                }
                if toggle_chip(ui, "text-shadow", Rect::new(bx + 70.0, brow.y, 74.0, 28.0), "Shadow", tp.shadow) {
                    tp.shadow = !tp.shadow;
                    out.changed = true;
                }
            }
            SessionKind::Frames { p: fp, color } => {
                let row1 = Rect::new(r.x, r.y, r.w, 30.0);
                let style_labels = ["Solid", "Double Line"];
                let mut sx = row1.x;
                for (i, l) in style_labels.iter().enumerate() {
                    let w = 96.0;
                    if ui.chip(&format!("frame-style-{i}"), Rect::new(sx, row1.y, w, 30.0), l, fp.style == i) {
                        fp.style = i;
                        out.changed = true;
                    }
                    sx += w + 8.0;
                }
                let brow = Rect::new(r.x, r.y + 40.0, r.w, 30.0);
                if let Some(i) = swatch_row(ui, "frame", Rect::new(brow.x, brow.y, 5.0 * 38.0, 30.0), &FRAME_COLORS, *color) {
                    *color = i;
                    fp.color = FRAME_COLORS[i].1;
                    out.changed = true;
                }
                let mut th = fp.thickness * 100.0;
                if slider_row(ui, "frame", Rect::new(r.x, r.y + 78.0, r.w, 32.0), "Thickness", &mut th, 1.0, 15.0, 4.0) {
                    fp.thickness = th / 100.0;
                    out.changed = true;
                }
            }
            SessionKind::Portrait { smooth, glow, warmth } => {
                if slider_row(ui, "portrait", Rect::new(r.x, r.y + 2.0, r.w, 32.0), "Smooth", smooth, 0.0, 100.0, 35.0) {
                    out.changed = true;
                }
                if slider_row(ui, "portrait", Rect::new(r.x, r.y + 37.0, r.w, 32.0), "Glow", glow, 0.0, 100.0, 20.0) {
                    out.changed = true;
                }
                if slider_row(ui, "portrait", Rect::new(r.x, r.y + 72.0, r.w, 32.0), "Warmth", warmth, -100.0, 100.0, 0.0) {
                    out.changed = true;
                }
            }
            SessionKind::Look { look, strength } => {
                let row = Rect::new(r.x, r.y + 4.0, r.w, 30.0);
                ui.text_mid(row.x + 2.0, row.cy(), &format!("Look: {}", look.name()), 14.0, ui.c(p.text, 1.0), true, Align::Left);
                if slider_row(ui, "look", Rect::new(r.x, r.y + 42.0, r.w, 38.0), "Strength", strength, 0.0, 100.0, 100.0) {
                    out.changed = true;
                }
                ui.text(row.x + 4.0, r.y + 92.0, "Pick another look in the strip above, then press Apply to commit it.", 12.0, ui.c(p.text_disabled, 1.0), false, Align::Left);
            }
        }
        out
    }
}

pub(super) fn tune_ref(p: &mut TuneParams, sel: usize) -> &mut f32 {
    match sel {
        0 => &mut p.brightness,
        1 => &mut p.contrast,
        2 => &mut p.saturation,
        3 => &mut p.ambiance,
        4 => &mut p.highlights,
        5 => &mut p.shadows,
        _ => &mut p.warmth,
    }
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let t: String = s.chars().take(max.saturating_sub(1)).collect();
        format!("{t}…")
    }
}
