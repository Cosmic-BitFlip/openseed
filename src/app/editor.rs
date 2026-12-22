//! Editor screen: top bar, live-preview canvas with tool overlays, Looks
//! filmstrip, tool carousel and the active tool panel.

use super::panels::PanelCmd;
use super::session::*;
use super::*;
use crate::icons::{self, Icon};
use crate::theme::Tool;
use crate::ui::{hash_id, Align, BtnStyle, Rect};

const TRANSPARENT: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

// ============================================================
// Crop helpers
// ============================================================

pub fn aspect_pixel(idx: usize, img_aspect: f32) -> Option<f32> {
    match idx {
        1 => Some(img_aspect.max(0.01)),
        2 => Some(1.0),
        3 => Some(4.0 / 3.0),
        4 => Some(3.0 / 2.0),
        5 => Some(16.0 / 9.0),
        _ => None,
    }
}

/// Fit a crop rect to the chosen aspect while keeping its centre.
pub fn constrain_crop(rect: [f32; 4], aspect_idx: usize, img_aspect: f32) -> [f32; 4] {
    let Some(target) = aspect_pixel(aspect_idx, img_aspect) else {
        return rect;
    };
    if img_aspect <= 0.0 {
        return rect;
    }
    let r = target / img_aspect; // normalized width / height
    let cx = (rect[0] + rect[2]) * 0.5;
    let cy = (rect[1] + rect[3]) * 0.5;
    let mut w = (rect[2] - rect[0]).max(0.08);
    let mut h = (rect[3] - rect[1]).max(0.08);
    if w / h > r {
        w = h * r;
    } else {
        h = w / r;
    }
    if w > 1.0 {
        w = 1.0;
        h = w / r;
    }
    if h > 1.0 {
        h = 1.0;
        w = h * r;
    }
    let x0 = (cx - w * 0.5).clamp(0.0, 1.0 - w);
    let y0 = (cy - h * 0.5).clamp(0.0, 1.0 - h);
    [x0, y0, x0 + w, y0 + h]
}

fn drag_corner(
    rect: [f32; 4],
    corner: u8,
    nx: f32,
    ny: f32,
    aspect_idx: usize,
    img_aspect: f32,
) -> [f32; 4] {
    let min_s = 0.08;
    let min_h = 0.08;
    let (ax, ay) = match corner {
        0 => (rect[2], rect[3]),
        1 => (rect[0], rect[3]),
        2 => (rect[0], rect[1]),
        _ => (rect[2], rect[1]),
    };
    if let Some(target) = aspect_pixel(aspect_idx, img_aspect) {
        if img_aspect > 0.0 {
            let r = target / img_aspect;
            let sx = if corner == 0 || corner == 3 { -1.0 } else { 1.0 };
            let sy = if corner == 0 || corner == 1 { -1.0 } else { 1.0 };
            let mut w = ((nx - ax) * sx).max(0.0);
            let mut h = ((ny - ay) * sy).max(0.0);
            if w < 1e-4 && h < 1e-4 {
                w = min_s;
                h = w / r;
            }
            if w / h.max(1e-5) > r {
                h = w / r;
            } else {
                w = h * r;
            }
            if w < min_s {
                w = min_s;
                h = w / r;
            }
            if h < min_h {
                h = min_h;
                w = h * r;
            }
            let max_w = if sx > 0.0 { 1.0 - ax } else { ax };
            let max_h = if sy > 0.0 { 1.0 - ay } else { ay };
            if w > max_w {
                w = max_w;
                h = w / r;
            }
            if h > max_h {
                h = max_h;
                w = h * r;
            }
            let bx = ax + sx * w;
            let by = ay + sy * h;
            return [ax.min(bx), ay.min(by), ax.max(bx), ay.max(by)];
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (rect[0], rect[1], rect[2], rect[3]);
    match corner {
        0 => {
            x0 = nx.min(x1 - min_s);
            y0 = ny.min(y1 - min_h);
        }
        1 => {
            x1 = nx.max(x0 + min_s);
            y0 = ny.min(y1 - min_h);
        }
        2 => {
            x1 = nx.max(x0 + min_s);
            y1 = ny.max(y0 + min_h);
        }
        _ => {
            x0 = nx.min(x1 - min_s);
            y1 = ny.max(y0 + min_h);
        }
    }
    [
        x0.clamp(0.0, 1.0),
        y0.clamp(0.0, 1.0),
        x1.clamp(0.0, 1.0),
        y1.clamp(0.0, 1.0),
    ]
}

// ============================================================
// Editor frame
// ============================================================

impl App {
    pub fn draw_editor(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        let has_session = self.session.is_some();
        let is_look = matches!(
            self.session.as_ref().map(|s| &s.kind),
            Some(SessionKind::Look { .. })
        );
        let look_strip_h = if has_session && is_look { LOOKS_H } else { 0.0 };
        let bottom_h = if has_session {
            PANEL_H + look_strip_h + NAV_H
        } else if self.tab == EditorTab::Looks {
            LOOKS_H + NAV_H
        } else {
            TOOLS_H + NAV_H
        };
        let bottom_top = h - bottom_h;

        // ---------------- Top bar (flat, like Snapseed: back · undo redo · more) ----------------
        let accent = self.ui.palette.accent;
        let mut need_refresh = false;
        if !has_session {
            if self.ui.icon_button("tb-back", Rect::new(10.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
                icons::draw(ui, Icon::Back, r, col)
            }) {
                if self.steps.is_empty() {
                    self.screen = Screen::Open;
                } else {
                    self.discard_open = true;
                }
            }
            let cx = w * 0.5;
            if self.ui.icon_button("tb-undo", Rect::new(cx - 72.0, 8.0, 40.0, 40.0), false, !self.steps.is_empty(), |ui, r, col| {
                icons::draw(ui, Icon::Undo, r, col)
            }) {
                self.undo();
            }
            if self.ui.icon_button("tb-stack", Rect::new(cx - 20.0, 8.0, 40.0, 40.0), self.stack_open, !self.steps.is_empty(), |ui, r, col| {
                icons::draw(ui, Icon::Layers, r.inset(8.0), col)
            }) {
                self.stack_open = !self.stack_open;
                self.tools_open = false;
                self.stack_scroll = 0.0;
            }
            if self.ui.icon_button("tb-redo", Rect::new(cx + 32.0, 8.0, 40.0, 40.0), false, !self.redo.is_empty(), |ui, r, col| {
                icons::draw(ui, Icon::Redo, r, col)
            }) {
                self.redo();
            }
            if self.ui.icon_button("tb-settings", Rect::new(w - 50.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
                for dy in [-7.0f32, 0.0, 7.0] {
                    ui.circle(r.cx(), r.cy() + dy, 2.2, col);
                }
            }) {
                self.settings_return = Screen::Editor;
                self.screen = Screen::Settings;
            }
        }

        // ---------------- Canvas ----------------
        let area = Rect::new(0.0, TOP_H + 4.0, w, (bottom_top - TOP_H - 8.0).max(40.0));
        let img_aspect = if self.preview_w > 0 && self.preview_h > 0 {
            self.preview_w as f32 / self.preview_h as f32
        } else {
            1.0
        };
        if self.preview_w > 0 && self.preview_h > 0 {
            let fit = area.fit(self.preview_w as f32, self.preview_h as f32);
            self.ui.image(self.preview_tex, fit, 0.0);
            if has_session {
                if self.canvas_overlay(fit) {
                    need_refresh = true;
                }
            }
            // Subtle performance badge in bottom-left of the canvas region while editing
            if has_session && self.preview_ms > 0.0 {
                let txt = format!("preview {:.0} ms", self.preview_ms);
                let tw = self.ui.text_width(&txt, 10.5) + 16.0;
                let br = Rect::new(area.x + 4.0, area.bottom() - 22.0, tw, 20.0);
                self.ui.rect(br, self.ui.c(p.surface, 0.75), 10.0);
                self.ui.text_mid(br.cx(), br.cy(), &txt, 10.5, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
            }
        } else {
            self.ui.text_mid(w * 0.5, area.cy(), "Loading image…", 16.0, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
        }

        // ---------------- Bottom: panel + strips ----------------
        let nav_r = Rect::new(0.0, h - NAV_H, w, NAV_H);
        self.ui.rect(nav_r, self.ui.c(p.bg, 1.0), 0.0);
        if has_session {
            // ✕  Title  ✓  action bar
            let mut apply = false;
            let mut cancel = false;
            if self.ui.icon_button("act-cancel", Rect::new(14.0, nav_r.y + 8.0, 56.0, 40.0), false, true, |ui, r, col| {
                icons::draw(ui, Icon::Close, r, col)
            }) {
                cancel = true;
            }
            if self.ui.icon_button("act-apply", Rect::new(w - 70.0, nav_r.y + 8.0, 56.0, 40.0), true, true, |ui, r, col| {
                icons::draw(ui, Icon::Check, r, col)
            }) {
                apply = true;
            }
            let ttl = self.session.as_ref().map(|s| s.title()).unwrap_or("");
            self.ui.text_mid(w * 0.5, nav_r.cy(), &ttl.to_uppercase(), 13.0, self.ui.c(p.text_secondary, 1.0), true, Align::Center);

            let panel_r = Rect::new(0.0, nav_r.y - PANEL_H, w, PANEL_H);
            if is_look {
                let strip_r = Rect::new(0.0, panel_r.y - LOOKS_H, w, LOOKS_H);
                let sel_look = match self.session.as_ref().map(|s| &s.kind) {
                    Some(SessionKind::Look { look, .. }) => Some(*look),
                    _ => None,
                };
                self.draw_looks_strip(strip_r, sel_look);
            }
            self.ui.rect(panel_r, self.ui.c(p.surface, 1.0), 0.0);
            self.ui.rect(Rect::new(0.0, panel_r.y, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);
            let content = Rect::new(18.0, panel_r.y + 12.0, (w - 36.0).max(100.0), PANEL_H - 22.0);
            let out = if let Some(sess) = &mut self.session {
                sess.draw_panel(&mut self.ui, content, img_aspect)
            } else {
                super::panels::PanelOut { changed: false, cmd: PanelCmd::None }
            };
            if out.changed {
                need_refresh = true;
            }
            match out.cmd {
                PanelCmd::None => {}
                PanelCmd::PickSecond => self.begin_pick_second(),
            }
            if cancel {
                self.cancel_session();
            } else if apply {
                self.commit_session();
            }
        } else {
            // LOOKS | TOOLS | EXPORT tab bar (as in Snapseed)
            let content_h = if self.tab == EditorTab::Looks { LOOKS_H } else { TOOLS_H };
            let content_r = Rect::new(0.0, nav_r.y - content_h, w, content_h);
            if self.tab == EditorTab::Looks {
                self.draw_looks_strip(content_r, None);
            } else {
                self.ui.rect(content_r, self.ui.c(p.bg, 1.0), 0.0);
                self.draw_tools_bar(content_r);
            }
            let tw = w / 3.0;
            let tabs = [("LOOKS", 0usize), ("TOOLS", 1), ("EXPORT", 2)];
            for (label, i) in tabs {
                let tr = Rect::new(tw * i as f32, nav_r.y + 1.0, tw, NAV_H - 1.0);
                let it = self.ui.interact(hash_id(&format!("nav-{i}")), tr);
                let active = (i == 0 && self.tab == EditorTab::Looks) || (i == 1 && self.tab == EditorTab::Tools);
                let col = if active || it.pressed {
                    self.ui.c(p.accent, 1.0)
                } else {
                    self.ui.c(p.text_secondary, 1.0)
                };
                self.ui.text_mid(tr.cx(), tr.cy(), label, 14.0, col, true, Align::Center);
                if i == 1 {
                    // chevron above TOOLS (points down when the sheet is open)
                    let (cx, cy) = (tr.cx(), tr.y + 8.0);
                    let d = if self.tools_open { -4.0 } else { 4.0 };
                    self.ui.line(cx - 6.0, cy - d * 0.5, cx, cy + d * 0.5, 1.8, col);
                    self.ui.line(cx, cy + d * 0.5, cx + 6.0, cy - d * 0.5, 1.8, col);
                }
                if it.clicked {
                    match i {
                        0 => {
                            self.tab = EditorTab::Looks;
                            self.tools_open = false;
                        }
                        1 => {
                            if self.tab == EditorTab::Tools {
                                self.tools_open = !self.tools_open;
                            } else {
                                self.tab = EditorTab::Tools;
                            }
                        }
                        _ => {
                            self.tools_open = false;
                            if self.base.is_none() {
                                self.toast("Open an image first", ToastKind::Error);
                            } else {
                                self.export.quality = self.default_quality;
                                self.export.open = true;
                                self.export.last_path = None;
                            }
                        }
                    }
                }
            }
        }
        let _ = accent;
        if !has_session && self.tools_open && self.tab == EditorTab::Tools {
            self.draw_tools_sheet(nav_r.y);
        }
        if !has_session && self.stack_open {
            self.draw_stack_sheet(nav_r.y);
        }

        // Keyboard shortcuts while no modal dialog owns the keyboard.
        if self.ui.focus_id.is_none() && !self.export.open && !self.discard_open && !self.shortcuts_open {
            let keys = std::mem::take(&mut self.ui.keys);
            for k in keys {
                match k {
                    crate::ui::Key::Undo => self.undo(),
                    crate::ui::Key::Redo => self.redo(),
                    crate::ui::Key::Enter => {
                        if self.session.is_some() {
                            self.commit_session();
                        }
                    }
                    crate::ui::Key::Escape => {
                        if self.stack_open {
                            self.stack_open = false;
                        } else if self.tools_open {
                            self.tools_open = false;
                        } else if self.session.is_some() {
                            self.cancel_session();
                        } else if self.steps.is_empty() {
                            self.screen = Screen::Open;
                        } else {
                            self.discard_open = true;
                        }
                    }
                    _ => {}
                }
            }
        }

        if need_refresh {
            self.preview_dirty = true;
            self.live_dirty = true;
        }
        // While the pointer is down, render a small live preview each time a value
        // changed (committed edits are cached); on release render the full-size one.
        if self.preview_dirty {
            if self.ui.pointer_down && self.session.is_some() {
                if self.live_dirty {
                    self.render_preview(true);
                    self.live_dirty = false;
                }
            } else {
                self.refresh_preview();
            }
        }
    }

    // ------------------------------------------------------------
    // Looks filmstrip & tool carousel
    // ------------------------------------------------------------

    fn draw_looks_strip(&mut self, r: Rect, selected: Option<Look>) {
        let p = self.palette;
        self.ui.rect(r, self.ui.c(p.surface, 1.0), 0.0);
        let n = self.look_thumbs.len();
        if n == 0 {
            self.ui.text_mid(r.cx(), r.cy(), "Loading looks…", 12.0, self.ui.c(p.text_disabled, 1.0), false, Align::Center);
            return;
        }
        let item_w = 82.0;
        let pad = 10.0;
        let content_w = n as f32 * item_w + pad * 2.0;
        let mut clicked: Option<Look> = None;
        self.ui.push_clip(r);
        for i in 0..n {
            let x = r.x + pad + i as f32 * item_w - self.car_looks.offset;
            if x + item_w < r.x || x > r.right() + 2.0 {
                continue;
            }
            let thumb = Rect::new(x + 10.0, r.y + 11.0, 62.0, 62.0);
            let it = self.ui.interact(hash_id(&format!("look-i-{i}")), thumb);
            let look = self.look_thumbs[i].look;
            let is_sel = selected == Some(look);
            let border = if is_sel {
                self.ui.c(p.accent, 1.0)
            } else if it.hovered {
                self.ui.c(p.text_secondary, 1.0)
            } else {
                self.ui.c(p.divider, 1.0)
            };
            self.ui.rect(thumb.inset(-2.0), border, 12.0);
            self.ui.image(self.look_thumbs[i].tex, thumb, 10.0);
            let name = self.look_thumbs[i].name;
            let col = if is_sel {
                self.ui.c(p.accent, 1.0)
            } else if it.hovered {
                self.ui.c(p.text, 1.0)
            } else {
                self.ui.c(p.text_secondary, 1.0)
            };
            self.ui.text_mid(thumb.cx(), r.y + 88.0, name, 11.0, col, is_sel, Align::Center);
            if it.clicked {
                clicked = Some(look);
            }
        }
        self.ui.pop_clip();
        self.ui.scroll_x("looks-x", r, &mut self.car_looks.offset, content_w);

        if let Some(look) = clicked {
            let in_look_session = matches!(
                self.session.as_ref().map(|s| &s.kind),
                Some(SessionKind::Look { .. })
            );
            if in_look_session {
                if look == Look::Original {
                    self.cancel_session();
                } else {
                    if let Some(s) = &mut self.session {
                        if let SessionKind::Look { look: l, strength } = &mut s.kind {
                            *l = look;
                            if *strength < 1.0 {
                                *strength = 100.0;
                            }
                        }
                    }
                    self.refresh_preview();
                }
            } else if look == Look::Original {
                self.toast("Pick a look to preview it, then Apply", ToastKind::Info);
            } else {
                self.session = Some(ToolSession {
                    kind: SessionKind::Look { look, strength: 100.0 },
                    scroll: [0.0, 0.0],
                    swipe: Swipe::default(),
                });
                self.refresh_preview();
            }
        }
    }

    /// Favourites strip (Tune Image, Selective, Crop, Healing + Customize), as in Snapseed.
    fn draw_tools_bar(&mut self, r: Rect) {
        let p = self.palette;
        const FAVES: [Tool; 4] = [Tool::TuneImage, Tool::Selective, Tool::Crop, Tool::Healing];
        let n = FAVES.len() + 1;
        let cell_w = r.w / n as f32;
        let mut clicked: Option<Tool> = None;
        for i in 0..n {
            let x = r.x + i as f32 * cell_w;
            let hit_r = Rect::new(x, r.y + 2.0, cell_w, r.h - 4.0);
            let it = self.ui.interact(hash_id(&format!("fave-{i}")), hit_r);
            let ir = Rect::new(x + (cell_w - 46.0) * 0.5, r.y + 6.0, 46.0, 46.0);
            let col = if it.pressed { self.ui.c(p.accent, 1.0) } else { self.ui.c(p.text, 1.0) };
            let label;
            if i < FAVES.len() {
                icons::draw(&mut self.ui, icons::tool_icon(FAVES[i]), ir.inset(11.0), col);
                label = FAVES[i].name();
                if it.clicked {
                    clicked = Some(FAVES[i]);
                }
            } else {
                // Customize: opens the full tool sheet
                if self.tools_open {
                    self.ui.ring(ir.cx(), ir.cy(), 21.0, 1.5, col, [0.0; 4]);
                }
                icons::draw(&mut self.ui, Icon::Grid, ir.inset(11.0), col);
                label = "Customize";
                if it.clicked {
                    self.tools_open = true;
                }
            }
            let lcol = self.ui.c(p.text_secondary, 1.0);
            self.ui.text_mid(x + cell_w * 0.5, r.y + 62.0, label, 11.0, lcol, false, Align::Center);
        }
        if let Some(t) = clicked {
            self.begin_tool(t);
        }
    }

    /// Edit stack: reorder, delete and undo the last stack change.
    fn draw_stack_sheet(&mut self, bottom: f32) {
        enum Act {
            Up(usize),
            Down(usize),
            Del(usize),
            UndoChange,
        }
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        if self.steps.is_empty() {
            self.stack_open = false;
            return;
        }
        let top = (h * 0.30).max(TOP_H + 40.0);
        let outside = Rect::new(0.0, 0.0, w, top);
        if self.ui.interact(hash_id("stack-outside"), outside).clicked {
            self.stack_open = false;
            return;
        }
        let sheet = Rect::new(0.0, top, w, bottom - top);
        self.ui.rect(sheet, self.ui.c(p.surface, 1.0), 18.0);
        self.ui.rect(Rect::new(w * 0.5 - 24.0, top + 8.0, 48.0, 4.0), self.ui.c(p.divider, 1.0), 2.0);
        let mut act: Option<Act> = None;
        let title = format!("Edit stack · {}", self.steps.len());
        self.ui.text(16.0, top + 34.0, &title, 15.0, self.ui.c(p.text, 1.0), true, Align::Left);
        let has_backup = matches!(&self.stack_backup, Some((rev, _)) if *rev == self.steps_rev);
        if has_backup && self.ui.button("stack-undo", Rect::new(w - 132.0, top + 16.0, 116.0, 34.0), "Undo change", BtnStyle::Secondary, 12.0) {
            act = Some(Act::UndoChange);
        }
        let view = Rect::new(0.0, top + 58.0, w, sheet.h - 58.0);
        let row_h = 54.0;
        let content_h = self.steps.len() as f32 * row_h + 12.0;
        let max_off = (content_h - view.h).max(0.0);
        if self.ui.input_enabled && self.ui.pointer_down && view.contains(self.ui.press_pos) && self.ui.pointer_dy.abs() > 0.0 {
            self.stack_scroll = (self.stack_scroll - self.ui.pointer_dy).clamp(0.0, max_off);
        }
        if self.ui.input_enabled && !self.ui.pointer_down && self.ui.scroll.abs() > 0.01 {
            self.stack_scroll = (self.stack_scroll + self.ui.scroll * 28.0).clamp(0.0, max_off);
        }
        self.stack_scroll = self.stack_scroll.clamp(0.0, max_off);
        let n = self.steps.len();
        self.ui.push_clip(view);
        for i in 0..n {
            let y = view.y + 4.0 + i as f32 * row_h - self.stack_scroll;
            if y + row_h < view.y || y > view.bottom() {
                continue;
            }
            let row = Rect::new(12.0, y, w - 24.0, row_h - 6.0);
            self.ui.rect(row, self.ui.c(p.surface_elevated, 1.0), 12.0);
            let idx = format!("{}", i + 1);
            self.ui.text_mid(row.x + 20.0, row.cy(), &idx, 13.0, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
            let label = self.steps[i].label();
            self.ui.text_mid(row.x + 44.0, row.cy(), label, 15.0, self.ui.c(p.text, 1.0), false, Align::Left);
            let bw = 38.0;
            let bx = row.right() - bw * 3.0 - 6.0;
            if self.ui.icon_button(&format!("st-up-{i}"), Rect::new(bx, row.y + 3.0, bw, row.h - 6.0), false, i > 0, |ui, r, col| {
                ui.line(r.cx() - 6.0, r.cy() + 3.0, r.cx(), r.cy() - 3.0, 1.8, col);
                ui.line(r.cx(), r.cy() - 3.0, r.cx() + 6.0, r.cy() + 3.0, 1.8, col);
            }) {
                act = Some(Act::Up(i));
            }
            if self.ui.icon_button(&format!("st-dn-{i}"), Rect::new(bx + bw, row.y + 3.0, bw, row.h - 6.0), false, i + 1 < n, |ui, r, col| {
                ui.line(r.cx() - 6.0, r.cy() - 3.0, r.cx(), r.cy() + 3.0, 1.8, col);
                ui.line(r.cx(), r.cy() + 3.0, r.cx() + 6.0, r.cy() - 3.0, 1.8, col);
            }) {
                act = Some(Act::Down(i));
            }
            if self.ui.icon_button(&format!("st-del-{i}"), Rect::new(bx + bw * 2.0, row.y + 3.0, bw, row.h - 6.0), false, true, |ui, r, col| {
                icons::draw(ui, Icon::Close, r.inset(12.0), col)
            }) {
                act = Some(Act::Del(i));
            }
        }
        self.ui.pop_clip();
        if let Some(a) = act {
            let before = self.steps.clone();
            let mut restore: Option<Vec<EditStep>> = None;
            match a {
                Act::Up(i) if i > 0 => self.steps.swap(i, i - 1),
                Act::Down(i) if i + 1 < n => self.steps.swap(i, i + 1),
                Act::Del(i) => {
                    self.steps.remove(i);
                }
                Act::UndoChange => restore = self.stack_backup.take().map(|(_, s)| s),
                _ => return,
            }
            let is_undo = restore.is_some();
            if let Some(s) = restore {
                self.steps = s;
            }
            self.steps_rev += 1;
            self.redo.clear();
            if !is_undo {
                self.stack_backup = Some((self.steps_rev, before));
            }
            self.refresh_preview();
        }
    }

    /// Full tool sheet in three sections, 4 columns, scrollable (Snapseed "Tools" tab).
    fn draw_tools_sheet(&mut self, bottom: f32) {
        let p = self.palette;
        let w = self.ui.width;
        let h = self.ui.height;
        let top = (h * 0.34).max(TOP_H + 40.0);
        let sheet = Rect::new(0.0, top, w, bottom - top);
        // tap outside closes
        let outside = Rect::new(0.0, 0.0, w, top);
        if self.ui.interact(hash_id("sheet-outside"), outside).clicked {
            self.tools_open = false;
            return;
        }
        self.ui.rect(sheet, self.ui.c(p.surface, 1.0), 18.0);
        self.ui.rect(Rect::new(w * 0.5 - 24.0, top + 8.0, 48.0, 4.0), self.ui.c(p.divider, 1.0), 2.0);
        let sections: [(&str, &[Tool]); 3] = [
            ("Adjust & Correct", &[Tool::TuneImage, Tool::Detail, Tool::Tonality, Tool::Curves, Tool::WhiteBalance, Tool::ColorMixer, Tool::LensBlur, Tool::Vignette]),
            ("Retouch & Transform", &[Tool::Selective, Tool::Brush, Tool::Healing, Tool::Portrait, Tool::Crop, Tool::Rotate, Tool::Perspective, Tool::Expand]),
            ("Style", &[Tool::GrainyFilm, Tool::GlamourGlow, Tool::Bloom, Tool::Halation, Tool::Retrolux, Tool::Vintage, Tool::BlackAndWhite, Tool::HdrScape, Tool::Drama, Tool::Noir, Tool::Grunge, Tool::LensFlare, Tool::DoubleExposure, Tool::Text, Tool::Frames]),
        ];
        let view = Rect::new(0.0, top + 20.0, w, sheet.h - 20.0);
        let cols = 4usize;
        let gap = 8.0;
        let pad = 14.0;
        let cell_w = (w - pad * 2.0 - gap * (cols as f32 - 1.0)) / cols as f32;
        let cell_h = 82.0;
        // content height
        let mut content_h = 8.0;
        for (_, tools) in &sections {
            content_h += 30.0 + ((tools.len() + cols - 1) / cols) as f32 * (cell_h + gap) + 8.0;
        }
        // vertical drag / wheel scroll
        let max_off = (content_h - view.h).max(0.0);
        if self.ui.input_enabled && self.ui.pointer_down && view.contains(self.ui.press_pos) && self.ui.pointer_dy.abs() > 0.0 {
            self.sheet_scroll = (self.sheet_scroll - self.ui.pointer_dy).clamp(0.0, max_off);
        }
        if self.ui.input_enabled && !self.ui.pointer_down && self.ui.scroll.abs() > 0.01 {
            self.sheet_scroll = (self.sheet_scroll + self.ui.scroll * 28.0).clamp(0.0, max_off);
        }
        self.sheet_scroll = self.sheet_scroll.clamp(0.0, max_off);
        let mut clicked: Option<Tool> = None;
        self.ui.push_clip(view);
        let mut y = view.y + 8.0 - self.sheet_scroll;
        for (title, tools) in &sections {
            self.ui.text(pad + 2.0, y + 4.0, title, 13.0, self.ui.c(p.text_secondary, 1.0), true, Align::Left);
            y += 30.0;
            for (k, tool) in tools.iter().enumerate() {
                let (row, col) = (k / cols, k % cols);
                let x = pad + col as f32 * (cell_w + gap);
                let cy = y + row as f32 * (cell_h + gap);
                let cell = Rect::new(x, cy, cell_w, cell_h);
                if cy + cell_h < view.y || cy > view.bottom() {
                    continue;
                }
                let it = self.ui.interact(hash_id(&format!("sheet-tool-{}", tool.name())), cell);
                let bg = if it.pressed { self.ui.c(p.accent, 0.22) } else { self.ui.c(p.surface_elevated, 1.0) };
                self.ui.rect(cell, bg, 12.0);
                let ic = if it.pressed { self.ui.c(p.accent, 1.0) } else { self.ui.c(p.text, 1.0) };
                icons::draw(&mut self.ui, icons::tool_icon(*tool), Rect::new(cell.cx() - 15.0, cell.y + 12.0, 30.0, 30.0), ic);
                self.ui.text_mid(cell.cx(), cell.y + 62.0, tool.name(), 10.5, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
                if it.clicked {
                    clicked = Some(*tool);
                }
            }
            y += ((tools.len() + cols - 1) / cols) as f32 * (cell_h + gap) + 8.0;
        }
        self.ui.pop_clip();
        if let Some(t) = clicked {
            self.begin_tool(t);
        }
    }

    // ------------------------------------------------------------
    // Canvas overlays & direct manipulation
    // ------------------------------------------------------------

    fn canvas_overlay(&mut self, fit: Rect) -> bool {
        let mut changed = false;
        let p = self.palette;
        let accent_col = self.ui.c(p.accent, 0.95);
        let Some(sess) = &mut self.session else {
            return false;
        };
        match &mut sess.kind {
            // -------------------- Crop --------------------
            SessionKind::Crop { rect, aspect, drag, .. } => {
                let img_aspect = if fit.h > 0.0 { fit.w / fit.h } else { 1.0 };
                let it = self.ui.interact(hash_id("canvas-crop"), fit);
                let corner_pos = |r: [f32; 4], i: usize| -> (f32, f32) {
                    let (nx, ny) = match i {
                        0 => (r[0], r[1]),
                        1 => (r[2], r[1]),
                        2 => (r[2], r[3]),
                        _ => (r[0], r[3]),
                    };
                    (fit.x + nx * fit.w, fit.y + ny * fit.h)
                };
                if it.just_pressed_inside {
                    let (px, py) = self.ui.pointer;
                    let mut best: Option<(u8, f32)> = None;
                    for i in 0..4 {
                        let (cx, cy) = corner_pos(*rect, i);
                        let d = ((cx - px).powi(2) + (cy - py).powi(2)).sqrt();
                        if d < 28.0 && best.map_or(true, |b| d < b.1) {
                            best = Some((i as u8, d));
                        }
                    }
                    if let Some((i, _)) = best {
                        *drag = Some(i);
                    } else {
                        let cr = Rect::new(
                            fit.x + rect[0] * fit.w,
                            fit.y + rect[1] * fit.h,
                            (rect[2] - rect[0]) * fit.w,
                            (rect[3] - rect[1]) * fit.h,
                        );
                        if cr.contains((px, py)) {
                            *drag = Some(4);
                        } else {
                            *drag = None;
                        }
                    }
                }
                if !self.ui.pointer_down {
                    // keep last handle selected? clear to avoid accidental jump next press
                    if !it.pressed {
                        *drag = None;
                    }
                }
                if it.active && self.ui.pointer_down {
                    if let Some(d) = *drag {
                        if d == 4 {
                            let dx = self.ui.pointer_dx / fit.w.max(1.0);
                            let dy = self.ui.pointer_dy / fit.h.max(1.0);
                            if dx.abs() > 0.0 || dy.abs() > 0.0 {
                                let w = rect[2] - rect[0];
                                let h = rect[3] - rect[1];
                                let nx0 = (rect[0] + dx).clamp(0.0, 1.0 - w);
                                let ny0 = (rect[1] + dy).clamp(0.0, 1.0 - h);
                                rect[0] = nx0;
                                rect[1] = ny0;
                                rect[2] = nx0 + w;
                                rect[3] = ny0 + h;
                                changed = true;
                            }
                        } else {
                            let (px, py) = self.ui.pointer;
                            let nx = ((px - fit.x) / fit.w).clamp(0.0, 1.0);
                            let ny = ((py - fit.y) / fit.h).clamp(0.0, 1.0);
                            let nr = drag_corner(*rect, d, nx, ny, *aspect, img_aspect);
                            if nr != *rect {
                                *rect = nr;
                                changed = true;
                            }
                        }
                    }
                }

                // Draw dimmed outside + crop frame
                let cr = Rect::new(
                    fit.x + rect[0] * fit.w,
                    fit.y + rect[1] * fit.h,
                    (rect[2] - rect[0]) * fit.w,
                    (rect[3] - rect[1]) * fit.h,
                );
                let shade = [0.0, 0.0, 0.0, 0.58];
                self.ui.rect(Rect::new(fit.x, fit.y, fit.w, (cr.y - fit.y).max(0.0)), shade, 0.0);
                self.ui.rect(Rect::new(fit.x, cr.bottom(), fit.w, (fit.bottom() - cr.bottom()).max(0.0)), shade, 0.0);
                self.ui.rect(Rect::new(fit.x, cr.y, (cr.x - fit.x).max(0.0), cr.h), shade, 0.0);
                self.ui.rect(Rect::new(cr.right(), cr.y, (fit.right() - cr.right()).max(0.0), cr.h), shade, 0.0);
                // grid
                let grid = [1.0, 1.0, 1.0, 0.32];
                for i in 1..3 {
                    let gx = cr.x + cr.w * i as f32 / 3.0;
                    let gy = cr.y + cr.h * i as f32 / 3.0;
                    self.ui.rect(Rect::new(gx - 0.5, cr.y, 1.0, cr.h), grid, 0.0);
                    self.ui.rect(Rect::new(cr.x, gy - 0.5, cr.w, 1.0), grid, 0.0);
                }
                // border (accent)
                let bc = self.ui.c(p.accent, 0.95);
                let bw = 2.0;
                self.ui.rect(Rect::new(cr.x, cr.y, cr.w, bw), bc, 0.0);
                self.ui.rect(Rect::new(cr.x, cr.bottom() - bw, cr.w, bw), bc, 0.0);
                self.ui.rect(Rect::new(cr.x, cr.y, bw, cr.h), bc, 0.0);
                self.ui.rect(Rect::new(cr.right() - bw, cr.y, bw, cr.h), bc, 0.0);
                // corner brackets
                let bl = 22.0;
                let bth = 5.0;
                let corners = [
                    Rect::new(cr.x - 3.0, cr.y - 3.0, bl + 3.0, bth),
                    Rect::new(cr.x - 3.0, cr.y - 3.0, bth, bl + 3.0),
                    Rect::new(cr.right() - bl, cr.y - 3.0, bl + 3.0, bth),
                    Rect::new(cr.right() - bth + 3.0, cr.y - 3.0, bth, bl + 3.0),
                    Rect::new(cr.x - 3.0, cr.bottom() - bth + 3.0, bl + 3.0, bth),
                    Rect::new(cr.x - 3.0, cr.bottom() - bl, bth, bl + 3.0),
                    Rect::new(cr.right() - bl, cr.bottom() - bth + 3.0, bl + 3.0, bth),
                    Rect::new(cr.right() - bth + 3.0, cr.bottom() - bl, bth, bl + 3.0),
                ];
                for c in corners {
                    self.ui.rect(c, bc, 2.0);
                }
                // hovered handle highlight
                if let Some(d) = *drag {
                    if d < 4 {
                        let (cx, cy) = corner_pos(*rect, d as usize);
                        self.ui.circle(cx, cy, 22.0, self.ui.with_alpha(self.ui.c(p.accent, 1.0), 0.22));
                    }
                }
            }
            // -------------------- Selective --------------------
            SessionKind::Selective { points, sel, drag, .. } => {
                let it = self.ui.interact(hash_id("canvas-sel"), fit);
                let (px, py) = self.ui.pointer;
                if it.just_pressed_inside {
                    let mut best: Option<(usize, f32)> = None;
                    for (i, pt) in points.iter().enumerate() {
                        let x = fit.x + pt.x * fit.w;
                        let y = fit.y + pt.y * fit.h;
                        let d = ((x - px).powi(2) + (y - py).powi(2)).sqrt();
                        if d < 20.0 && best.map_or(true, |b| d < b.1) {
                            best = Some((i, d));
                        }
                    }
                    if let Some((i, _)) = best {
                        *sel = i;
                        *drag = Some(i);
                    } else if points.len() < 8 {
                        points.push(ControlPoint {
                            x: ((px - fit.x) / fit.w).clamp(0.0, 1.0),
                            y: ((py - fit.y) / fit.h).clamp(0.0, 1.0),
                            radius: 0.25,
                            brightness: 15.0,
                            contrast: 0.0,
                            saturation: 0.0,
                            structure: 0.0,
                        });
                        *sel = points.len() - 1;
                        *drag = Some(*sel);
                        changed = true;
                    }
                }
                if it.active && self.ui.pointer_down {
                    if let Some(i) = *drag {
                        if i < points.len() {
                            let nx = ((px - fit.x) / fit.w).clamp(0.0, 1.0);
                            let ny = ((py - fit.y) / fit.h).clamp(0.0, 1.0);
                            if (nx - points[i].x).abs() > 1e-4 || (ny - points[i].y).abs() > 1e-4 {
                                points[i].x = nx;
                                points[i].y = ny;
                                changed = true;
                            }
                        }
                    }
                }
                if !it.pressed {
                    *drag = None;
                }
                // Draw control points
                let maxdim = fit.w.max(fit.h);
                for (i, pt) in points.iter().enumerate() {
                    let x = fit.x + pt.x * fit.w;
                    let y = fit.y + pt.y * fit.h;
                    let r = (pt.radius * maxdim).clamp(14.0, fit.w.max(fit.h));
                    let is_sel = i == *sel;
                    let ring_col = if is_sel {
                        self.ui.c(p.accent, 0.95)
                    } else {
                        [1.0, 1.0, 1.0, 0.75]
                    };
                    self.ui.ring(x, y, r, 2.0, ring_col, TRANSPARENT);
                    self.ui.ring(x, y, r - 2.5, 1.0, [0.0, 0.0, 0.0, 0.45], TRANSPARENT);
                    self.ui.circle(x, y, if is_sel { 9.0 } else { 7.0 }, self.ui.c(p.bg, 0.92));
                    self.ui.ring(x, y, if is_sel { 9.0 } else { 7.0 }, 2.2, ring_col, TRANSPARENT);
                    let num = format!("{}", i + 1);
                    self.ui.text_mid(x, y, &num, 9.5, if is_sel { self.ui.c(p.accent, 1.0) } else { [1.0, 1.0, 1.0, 0.95] }, true, Align::Center);
                }
            }
            // -------------------- Tune Image: Snapseed swipe gesture --------------------
            // Vertical swipe picks the parameter, horizontal swipe changes its value.
            SessionKind::Tune { p: tune, sel } => {
                let it = self.ui.interact(hash_id("canvas-tune"), fit);
                if it.active && self.ui.pointer_down {
                    let (dx, dy) = (self.ui.pointer_dx, self.ui.pointer_dy);
                    let n = TUNE_PARAMS.len();
                    let axis = lock_axis(&mut sess.swipe, true, dx, dy);
                    if axis == 2 {
                        sess.scroll[1] += dy;
                        let step = 36.0;
                        while sess.scroll[1] > step {
                            *sel = (*sel + 1) % n;
                            sess.scroll[1] -= step;
                        }
                        while sess.scroll[1] < -step {
                            *sel = (*sel + n - 1) % n;
                            sess.scroll[1] += step;
                        }
                    } else if axis == 1 && dx != 0.0 {
                        let v = super::panels::tune_ref(tune, *sel);
                        let nv = (*v + dx * 200.0 / fit.w.max(1.0)).clamp(-100.0, 100.0);
                        if (nv - *v).abs() > 1e-4 {
                            *v = nv;
                            changed = true;
                        }
                    }
                } else if !self.ui.pointer_down {
                    sess.scroll[1] = 0.0;
                    lock_axis(&mut sess.swipe, false, 0.0, 0.0);
                }
                let val = *super::panels::tune_ref(tune, *sel);
                let label = format!("{}  {:+.0}", TUNE_PARAMS[*sel], val);
                let bar = Rect::new(fit.x, fit.y, fit.w, 34.0);
                self.ui.rect(bar, [0.0, 0.0, 0.0, 0.55], 0.0);
                self.ui.text_mid(bar.cx(), bar.cy(), &label, 15.0, self.ui.c(p.text, 1.0), true, Align::Center);
            }
            // -------------------- Healing --------------------
            SessionKind::Healing { strokes, radius, painting, last } => {
                changed |= paint_canvas(&mut self.ui, fit, "canvas-heal", strokes, *radius, painting, last, [1.0, 0.82, 0.55, 0.95]);
            }
            // -------------------- Brush --------------------
            SessionKind::Brush { strokes, radius, painting, last, .. } => {
                changed |= paint_canvas(&mut self.ui, fit, "canvas-brush", strokes, *radius, painting, last, accent_col);
            }
            // -------------------- Lens Flare --------------------
            SessionKind::LensFlare { x, y, .. } => {
                let it = self.ui.interact(hash_id("canvas-flare"), fit);
                let (px, py) = self.ui.pointer;
                if it.just_pressed_inside || (it.active && self.ui.pointer_down) {
                    let nx = ((px - fit.x) / fit.w).clamp(0.0, 1.0);
                    let ny = ((py - fit.y) / fit.h).clamp(0.0, 1.0);
                    if (nx - *x).abs() > 1e-4 || (ny - *y).abs() > 1e-4 {
                        *x = nx;
                        *y = ny;
                        changed = true;
                    }
                }
                let fx = fit.x + *x * fit.w;
                let fy = fit.y + *y * fit.h;
                let col = self.ui.c(p.accent, 0.95);
                self.ui.ring(fx, fy, 15.0, 2.2, col, TRANSPARENT);
                self.ui.circle(fx, fy, 3.0, col);
                for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0)] {
                    self.ui.line(fx + dx * 19.0, fy + dy * 19.0, fx + dx * 29.0, fy + dy * 29.0, 2.2, col);
                }
            }
            // -------------------- Text --------------------
            SessionKind::Text { p: tp, dragging, .. } => {
                let it = self.ui.interact(hash_id("canvas-text"), fit);
                let (px, py) = self.ui.pointer;
                if it.just_pressed_inside {
                    *dragging = true;
                }
                if !self.ui.pointer_down {
                    *dragging = false;
                }
                if *dragging && it.active {
                    let nx = ((px - fit.x) / fit.w).clamp(0.03, 0.97);
                    let ny = ((py - fit.y) / fit.h).clamp(0.03, 0.97);
                    if (nx - tp.x).abs() > 1e-4 || (ny - tp.y).abs() > 1e-4 {
                        tp.x = nx;
                        tp.y = ny;
                        changed = true;
                    }
                }
                // anchor crosshair
                let tx = fit.x + tp.x * fit.w;
                let ty = fit.y + tp.y * fit.h;
                let col = self.ui.c(p.accent, 0.9);
                let show = *dragging || it.hovered;
                if show {
                    self.ui.ring(tx, ty, 11.0, 2.0, col, TRANSPARENT);
                    self.ui.line(tx - 20.0, ty, tx - 5.0, ty, 2.0, col);
                    self.ui.line(tx + 5.0, ty, tx + 20.0, ty, 2.0, col);
                    self.ui.line(tx, ty - 20.0, tx, ty - 5.0, 2.0, col);
                    self.ui.line(tx, ty + 5.0, tx, ty + 20.0, 2.0, col);
                }
            }
            SessionKind::LensBlur { center, drag, .. } => {
                let (px, py) = self.ui.pointer;
                let (sx, sy) = self.ui.press_pos;
                let (ox, oy) = (fit.x + center[0] * fit.w, fit.y + center[1] * fit.h);
                if !self.ui.pointer_down {
                    *drag = false;
                } else if (sx - ox).hypot(sy - oy) < 40.0 && (px - sx).hypot(py - sy) < 12.0 {
                    *drag = true;
                }
                let dragging = *drag;
                if dragging {
                    let n = [((px - fit.x) / fit.w).clamp(0.0, 1.0), ((py - fit.y) / fit.h).clamp(0.0, 1.0)];
                    changed |= n != *center;
                    *center = n;
                }
                let (ox, oy) = (fit.x + center[0] * fit.w, fit.y + center[1] * fit.h);
                self.ui.rect(Rect::new(ox - 9.0, oy - 9.0, 18.0, 18.0), accent_col, 9.0);
                if !dragging {
                    changed |= swipe_gesture(&mut self.ui, sess, fit);
                }
            }
            _ => {
                changed |= swipe_gesture(&mut self.ui, sess, fit);
            }
        }
        changed
    }

}

/// Decide (and remember) whether a drag is horizontal or vertical.
fn lock_axis(sw: &mut Swipe, down: bool, dx: f32, dy: f32) -> u8 {
    if !down {
        *sw = Swipe { sel: sw.sel, ..Swipe::default() };
        return 0;
    }
    if sw.axis == 0 {
        sw.mx += dx;
        sw.my += dy;
        if sw.mx.abs().max(sw.my.abs()) > 8.0 {
            sw.axis = if sw.my.abs() > sw.mx.abs() { 2 } else { 1 };
        }
    }
    sw.axis
}

/// Snapseed-style canvas gesture for every tool with plain parameters:
/// vertical swipe picks the parameter, horizontal swipe changes its value.
fn swipe_gesture(ui: &mut Ui, sess: &mut ToolSession, fit: Rect) -> bool {
    let n = sess.swipe_params().len();
    if n == 0 {
        return false;
    }
    let p = ui.palette;
    let it = ui.interact(hash_id("canvas-swipe"), fit);
    let down = it.active && ui.pointer_down;
    let (dx, dy) = (ui.pointer_dx, ui.pointer_dy);
    let axis = lock_axis(&mut sess.swipe, down, dx, dy);
    if sess.swipe.sel >= n {
        sess.swipe.sel = 0;
    }
    let mut changed = false;
    if down && axis == 2 && n > 1 {
        sess.swipe.acc += dy;
        let step = 36.0;
        while sess.swipe.acc > step {
            sess.swipe.sel = (sess.swipe.sel + 1) % n;
            sess.swipe.acc -= step;
        }
        while sess.swipe.acc < -step {
            sess.swipe.sel = (sess.swipe.sel + n - 1) % n;
            sess.swipe.acc += step;
        }
    }
    let sel = sess.swipe.sel;
    let mut ps = sess.swipe_params();
    let Some((name, v, lo, hi)) = ps.get_mut(sel).map(|(a, b, c, d)| (*a, &mut **b, *c, *d)) else {
        return false;
    };
    if down && axis == 1 && dx != 0.0 {
        let nv = (*v + dx * (hi - lo) / fit.w.max(1.0)).clamp(lo, hi);
        if (nv - *v).abs() > 1e-4 {
            *v = nv;
            changed = true;
        }
    }
    let label = if lo < 0.0 {
        format!("{name}  {:+.0}", *v)
    } else {
        format!("{name}  {:.0}", *v)
    };
    let bar = Rect::new(fit.x, fit.y, fit.w, 34.0);
    ui.rect(bar, [0.0, 0.0, 0.0, 0.55], 0.0);
    ui.text_mid(bar.cx(), bar.cy(), &label, 15.0, ui.c(p.text, 1.0), true, Align::Center);
    changed
}

#[allow(clippy::too_many_arguments)]
fn paint_canvas(
    ui: &mut Ui,
    fit: Rect,
    id: &str,
    strokes: &mut Vec<Stroke>,
    radius: f32,
    painting: &mut bool,
    last: &mut Option<(f32, f32)>,
    cursor_col: [f32; 4],
) -> bool {
        let mut changed = false;
        let it = ui.interact(hash_id(id), fit);
        let (px, py) = ui.pointer;
        if it.just_pressed_inside {
            *painting = true;
            *last = None;
        }
        if !ui.pointer_down {
            *painting = false;
            *last = None;
        }
        let maxdim = fit.w.max(fit.h).max(1.0);
        if *painting && it.active && ui.pointer_down && fit.contains((px, py)) {
            let nx = ((px - fit.x) / fit.w).clamp(0.0, 1.0);
            let ny = ((py - fit.y) / fit.h).clamp(0.0, 1.0);
            let r_frac = (radius / maxdim).clamp(0.004, 0.5);
            match *last {
                None => {
                    strokes.push(Stroke { x: nx, y: ny, r: r_frac });
                    *last = Some((nx, ny));
                    changed = true;
                }
                Some((lx, ly)) => {
                    let dist_px = ((nx - lx).powi(2) + (ny - ly).powi(2)).sqrt() * maxdim;
                    let step = (radius * 0.35).max(2.0);
                    if dist_px >= step {
                        let n = (dist_px / step).ceil().max(1.0) as usize;
                        let n = n.min(64);
                        for k in 1..=n {
                            let t = k as f32 / n as f32;
                            strokes.push(Stroke {
                                x: lx + (nx - lx) * t,
                                y: ly + (ny - ly) * t,
                                r: r_frac,
                            });
                        }
                        *last = Some((nx, ny));
                        changed = true;
                    }
                }
            }
        }
        // brush cursor
        if fit.contains((px, py)) {
            ui.ring(px, py, radius, 2.0, cursor_col, TRANSPARENT);
            ui.ring(px, py, radius - 2.5, 1.0, [0.0, 0.0, 0.0, 0.35], TRANSPARENT);
            ui.circle(px, py, 1.8, cursor_col);
        }
        changed
}

fn truncate_to_width(ui: &mut Ui, s: &str, size: f32, bold: bool, max_w: f32) -> String {
    if ui.text_width_bold(s, size, bold) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let mut test = out.clone();
        test.push(ch);
        test.push('…');
        if ui.text_width_bold(&test, size, bold) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}
