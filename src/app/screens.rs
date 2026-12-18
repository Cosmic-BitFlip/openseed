//! File browser (Open screen), Camera screen, Settings, and modal dialogs.

use super::panels::chip_row;
use super::*;
use crate::camera::{CONTROL_NAMES, CONTROL_OPTIONS, OUT_H, OUT_W};
use crate::icons::{self, Icon};
use crate::ui::{hash_id, Align, BtnStyle, Rect};
use std::path::PathBuf;
use std::time::Instant;

const CELL_W: f32 = 164.0;
const CELL_H: f32 = 150.0;
const CELL_GAP: f32 = 12.0;

fn format_size(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.0} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

fn truncate(ui: &mut Ui, s: &str, size: f32, bold: bool, max_w: f32) -> String {
    if ui.text_width_bold(s, size, bold) <= max_w {
        return s.to_string();
    }
    let mut out = String::new();
    for ch in s.chars() {
        let mut t = out.clone();
        t.push(ch);
        t.push('…');
        if ui.text_width_bold(&t, size, bold) > max_w {
            break;
        }
        out.push(ch);
    }
    out.push('…');
    out
}

impl App {
    // ============================================================
    // Open screen (file browser)
    // ============================================================
    pub fn draw_open(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        let picking = self.pick_mode == PickMode::DoubleExposure;

        // Load a couple of thumbnails per frame
        self.fb_process_thumbs(2);

        // ---------------- Top bar ----------------
        self.ui.rect(Rect::new(0.0, 0.0, w, TOP_H), self.ui.c(p.surface, 1.0), 0.0);
        self.ui.rect(Rect::new(0.0, TOP_H - 1.0, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);

        if picking {
            if self.ui.icon_button("pick-back", Rect::new(10.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
                icons::draw(ui, Icon::Back, r, col)
            }) {
                self.pick_mode = PickMode::None;
                self.screen = Screen::Editor;
            }
            self.ui.text(60.0, 10.0, "Choose second image", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);
            self.ui.text(60.0, 32.0, "Double Exposure · pick a photo to blend on top", 12.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        } else {
            // Logo mark
            let logo = Rect::new(16.0, 12.0, 32.0, 32.0);
            self.ui.rect(logo, self.ui.c(p.accent, 1.0), 9.0);
            let logo_col = self.ui.c(p.bg, 1.0);
            icons::draw(&mut self.ui, Icon::Tune, logo.inset(6.0), logo_col);
            self.ui.text(58.0, 8.0, "OpenSeed", 20.0, self.ui.c(p.text, 1.0), true, Align::Left);
            self.ui.text(59.0, 31.0, "Snapseed for Wayland · Noctil OLED", 11.5, self.ui.c(p.text_secondary, 1.0), false, Align::Left);

            // Camera button
            let cam_btn = Rect::new(w - 128.0, 10.0, 118.0, 36.0);
            if self.ui.button("open-camera", cam_btn, "    Camera", BtnStyle::Primary, 14.0) {
                self.start_camera();
            }
            let ic_col = self.ui.c(p.bg, 1.0);
            icons::draw(&mut self.ui, Icon::Camera, Rect::new(cam_btn.x + 14.0, cam_btn.y + 9.0, 18.0, 18.0), ic_col);
            // Settings button
            if self.ui.icon_button("open-settings", Rect::new(w - 128.0 - 44.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
                icons::draw(ui, Icon::Settings, r, col)
            }) {
                self.settings_return = Screen::Open;
                self.screen = Screen::Settings;
            }
            // Shortcuts button
            if self.ui.icon_button("open-shortcuts", Rect::new(w - 128.0 - 88.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
                ui.text_mid(r.cx(), r.cy(), "?", 17.0, col, true, Align::Center);
            }) {
                self.shortcuts_open = true;
            }
        }

        // ---------------- Path row ----------------
        let row_y = TOP_H + 10.0;
        let mut nav: Option<PathBuf> = None;
        if self.ui.icon_button("fb-up", Rect::new(12.0, row_y, 38.0, 38.0), false, self.fb.dir.parent().is_some(), |ui, r, col| {
            icons::draw(ui, Icon::Up, r, col)
        }) {
            self.fb_up();
        }
        if self.ui.icon_button("fb-home", Rect::new(54.0, row_y, 38.0, 38.0), false, true, |ui, r, col| {
            icons::draw(ui, Icon::Home, r, col)
        }) {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            nav = Some(PathBuf::from(home));
        }
        let go_w = 60.0;
        let path_r = Rect::new(100.0, row_y, (w - 100.0 - go_w - 10.0 - 16.0).max(80.0), 38.0);
        let was_focused = self.ui.focus_id == Some(hash_id("fb-path"));
        self.ui.text_input("fb-path", path_r, &mut self.fb.path_edit, "Path to folder or image…", 400);
        let mut go = false;
        if was_focused && self.ui.focus_id.is_none() && !self.ui.just_pressed && self.ui.submit {
            // Enter ended editing — treat as Go
            go = true;
        }
        if self.ui.button("fb-go", Rect::new(path_r.right() + 8.0, row_y, go_w, 38.0), "Go", BtnStyle::Secondary, 13.0) {
            go = true;
        }
        if go {
            let input = self.fb.path_edit.trim().to_string();
            let expanded = if let Some(rest) = input.strip_prefix("~/") {
                let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
                format!("{home}/{rest}")
            } else if input == "~" {
                std::env::var("HOME").unwrap_or_else(|_| ".".into())
            } else {
                input.clone()
            };
            let path = PathBuf::from(&expanded);
            if path.is_dir() {
                nav = Some(path);
            } else if path.is_file() {
                if self.pick_mode == PickMode::DoubleExposure {
                    self.pick_second_image(&path);
                    return;
                } else if self.open_image_path(&path) {
                    return;
                }
            } else {
                self.toast(format!("Not found: {}", expanded), ToastKind::Error);
            }
        }
        if let Some(n) = nav.take() {
            self.fb_load(n);
        }

        // ---------------- Shortcuts + search ----------------
        let row2_y = row_y + 48.0;
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let hpath = PathBuf::from(&home);
        let mut shorts: Vec<(String, PathBuf)> = Vec::new();
        for (label, path) in [
            ("Pictures", hpath.join("Pictures")),
            ("DCIM", hpath.join("DCIM/Camera")),
            ("Downloads", hpath.join("Downloads")),
            ("Download", hpath.join("Download")),
            ("Home", hpath.clone()),
            ("/sdcard/Pictures", PathBuf::from("/sdcard/Pictures")),
        ] {
            if path.is_dir() && !shorts.iter().any(|(_, p)| *p == path) {
                shorts.push((label.to_string(), path));
            }
        }
        let search_w = 200.0;
        let chips_r = Rect::new(12.0, row2_y, (w - 24.0 - search_w - 12.0).max(120.0), 30.0);
        let labels: Vec<&str> = shorts.iter().map(|(l, _)| l.as_str()).collect();
        let cur_sel = shorts.iter().position(|(_, p)| *p == self.fb.dir).unwrap_or(usize::MAX);
        let sel_idx = if cur_sel == usize::MAX { 99 } else { cur_sel };
        if let Some(i) = chip_row(&mut self.ui, "fb-shorts", chips_r, &labels, sel_idx, &mut self.car_strip.offset) {
            if let Some((_, path)) = shorts.get(i) {
                nav = Some(path.clone());
            }
        }
        let search_r = Rect::new(w - 12.0 - search_w, row2_y, search_w, 30.0);
        self.ui.text_input("fb-search", search_r, &mut self.fb.search, "Search this folder…", 60);
        if let Some(n) = nav.take() {
            self.fb_load(n);
        }

        // ---------------- Grid ----------------
        let list_y = row2_y + 42.0;
        let content = Rect::new(12.0, list_y, (w - 24.0).max(50.0), (h - 36.0 - list_y).max(60.0));
        let q = self.fb.search.trim().to_lowercase();
        let visible: Vec<usize> = (0..self.fb.entries.len())
            .filter(|&i| q.is_empty() || self.fb.entries[i].name.to_lowercase().contains(&q))
            .collect();

        if let Some(err) = &self.fb.error {
            self.ui.text_mid(w * 0.5, content.cy() - 12.0, err, 15.0, self.ui.c(p.error, 1.0), false, Align::Center);
            self.ui.text_mid(w * 0.5, content.cy() + 14.0, "Use Up or a shortcut above to navigate elsewhere.", 12.5, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
        } else if visible.is_empty() {
            let msg = if self.fb.entries.is_empty() {
                "This folder has no images or subfolders"
            } else {
                "No files match your search"
            };
            self.ui.text_mid(w * 0.5, content.cy() - 10.0, msg, 15.0, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
            self.ui.text_mid(w * 0.5, content.cy() + 14.0, "Use Up or a shortcut above to pick another folder.", 12.0, self.ui.c(p.text_disabled, 1.0), false, Align::Center);
        } else {
            let cols = ((content.w + CELL_GAP) / (CELL_W + CELL_GAP)).floor().max(1.0) as usize;
            let rows = (visible.len() + cols - 1) / cols;
            let total_h = rows as f32 * (CELL_H + CELL_GAP) + 8.0;
            let max_scroll = (total_h - content.h).max(0.0);
            if self.ui.input_enabled && content.contains(self.ui.pointer) && self.ui.scroll.abs() > 0.01 {
                self.fb.grid_scroll += self.ui.scroll * 76.0;
            }
            // Touch / drag scrolling: a press that started inside the grid and moved
            // past the click slop scrolls the list (and cancels the click).
            if self.ui.input_enabled
                && self.ui.pointer_down
                && self.ui.drag_exceeded
                && content.contains(self.ui.press_pos)
            {
                self.fb.grid_scroll -= self.ui.pointer_dy;
            }
            self.fb.grid_scroll = self.fb.grid_scroll.clamp(0.0, max_scroll);
            let grid_w = cols as f32 * CELL_W + (cols - 1) as f32 * CELL_GAP;
            let gx0 = content.x + ((content.w - grid_w) * 0.5).max(0.0);

            let mut clicked_entry: Option<usize> = None;
            self.ui.push_clip(content);
            let scroll = self.fb.grid_scroll;
            for (k, &idx) in visible.iter().enumerate() {
                let col = k % cols;
                let row = k / cols;
                let x = gx0 + col as f32 * (CELL_W + CELL_GAP);
                let y = content.y + row as f32 * (CELL_H + CELL_GAP) - scroll;
                if y + CELL_H < content.y || y > content.bottom() {
                    continue;
                }
                let cell = Rect::new(x, y, CELL_W, CELL_H);
                let e = &self.fb.entries[idx];
                let it = self.ui.interact(hash_id(&format!("fb-e-{idx}")), cell);
                let (fill, border) = if it.pressed {
                    (self.ui.c(p.surface_elevated, 1.0), self.ui.c(p.accent, 1.0))
                } else if it.hovered {
                    (self.ui.c(p.surface_elevated, 1.0), self.ui.c(p.accent, 0.55))
                } else {
                    (self.ui.c(p.surface, 1.0), self.ui.c(p.divider, 1.0))
                };
                self.ui.card(cell, fill, border, 10.0);
                let img_area = Rect::new(cell.x + 8.0, cell.y + 8.0, CELL_W - 16.0, 96.0);
                if e.is_dir {
                    let folder_col = self.ui.c(p.accent, 0.9);
                    icons::draw(&mut self.ui, Icon::Folder, Rect::new(img_area.cx() - 28.0, img_area.y + 18.0, 56.0, 56.0), folder_col);
                } else if let Some((Some(tex), Some((tw, th)))) = e.thumb.map(|t| (Some(t), e.thumb_size)) {
                    let f = img_area.fit(tw as f32, th as f32);
                    self.ui.image(tex, f, 6.0);
                } else {
                    // placeholder while thumb loads / on failure
                    let ph_bg = self.ui.c(p.bg, 0.7);
                    self.ui.rect(img_area, ph_bg, 6.0);
                    let ph_col = self.ui.c(p.text_disabled, 1.0);
                    icons::draw(&mut self.ui, Icon::Image, Rect::new(img_area.cx() - 16.0, img_area.cy() - 16.0, 32.0, 32.0), ph_col);
                }
                let name = truncate(&mut self.ui, &e.name, 12.0, false, CELL_W - 20.0);
                self.ui.text(cell.x + 10.0, cell.y + 110.0, &name, 12.0, self.ui.c(p.text, 1.0), false, Align::Left);
                let meta = if e.is_dir { "Folder".to_string() } else { format_size(e.size) };
                self.ui.text(cell.x + 10.0, cell.y + 128.0, &meta, 10.5, self.ui.c(p.text_disabled, 1.0), false, Align::Left);
                if e.is_image && !e.thumb_tried {
                    let txt = "loading…";
                    let tw = self.ui.text_width(txt, 10.0);
                    self.ui.text(cell.right() - 10.0 - tw, cell.y + 128.0, txt, 10.0, self.ui.c(p.text_disabled, 1.0), false, Align::Left);
                }
                if it.clicked {
                    clicked_entry = Some(idx);
                }
            }
            self.ui.pop_clip();

            // Scrollbar
            if max_scroll > 0.5 {
                let track = Rect::new(content.right() - 4.0, content.y, 4.0, content.h);
                self.ui.rect(track, self.ui.c(p.divider, 0.6), 2.0);
                let th = (content.h * (content.h / total_h)).max(28.0);
                let ty = content.y + (self.fb.grid_scroll / max_scroll) * (content.h - th);
                self.ui.rect(Rect::new(track.x, ty, 4.0, th), self.ui.c(p.accent, 0.85), 2.0);
            }
            if let Some(i) = clicked_entry {
                self.fb_activate(i);
                if self.screen != Screen::Open {
                    return;
                }
            }
        }

        // ---------------- Bottom status bar ----------------
        let bar = Rect::new(0.0, h - 32.0, w, 32.0);
        self.ui.rect(bar, self.ui.c(p.surface, 1.0), 0.0);
        self.ui.rect(Rect::new(0.0, bar.y, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);
        let hint = format!(
            "{} item(s) · Click a photo to edit · Scroll to browse · JPG PNG WebP BMP GIF TIFF{}",
            visible.len(),
            if self.fb.truncated { " · showing first 300" } else { "" }
        );
        self.ui.text_mid(14.0, bar.cy(), &hint, 11.5, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        self.ui.text_mid(w - 14.0, bar.cy(), "Esc: shortcuts", 11.5, self.ui.c(p.text_disabled, 1.0), false, Align::Right);

        if self.ui.focus_id.is_none()
            && !self.shortcuts_open
            && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape))
        {
            if picking {
                self.pick_mode = PickMode::None;
                self.screen = Screen::Editor;
            } else {
                self.shortcuts_open = true;
                // Consume the key so the freshly opened dialog doesn't close itself.
                self.ui.keys.retain(|k| !matches!(k, crate::ui::Key::Escape));
            }
        }
    }

    // ============================================================
    // Camera screen
    // ============================================================
    pub fn draw_camera(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);

        if !self.cam_initialized {
            self.cam_initialized = true;
            self.cam_has_frame = false;
            let ids = self.cam.enumerate();
            if ids.is_empty() {
                self.cam_err = Some("No camera devices found on this device.".into());
            } else {
                match self.cam.open_index(0) {
                    Ok(()) => {
                        self.cam_err = None;
                        self.cam.apply_controls();
                    }
                    Err(e) => self.cam_err = Some(format!("Could not open camera: {e}")),
                }
            }
        }

        // Pull preview frames (throttled)
        if self.cam.open && self.cam_has_frame || (self.cam.open && self.cam_last_frame.elapsed().as_millis() > 30) {
            if self.cam_last_frame.elapsed().as_millis() > 30 {
                self.cam_last_frame = Instant::now();
                if self.cam.grab_preview(&mut self.cam_buf) {
                    self.renderer.upload_rgba(self.cam_tex, OUT_W, OUT_H, &self.cam_buf);
                    self.cam_has_frame = true;
                }
            }
        }
        // Finished JPEG capture?
        if self.cam.open {
            if let Some(jpeg) = self.cam.poll_photo() {
                match image::load_from_memory(&jpeg) {
                    Ok(dynimg) => {
                        let rgba = dynimg.to_rgba8();
                        let (cw, ch) = rgba.dimensions();
                        self.stop_camera();
                        self.pick_mode = PickMode::None;
                        self.load_rgba(rgba, None, "Camera.jpg".into());
                        self.toast(format!("Captured {cw}×{ch} photo"), ToastKind::Success);
                        return;
                    }
                    Err(e) => self.toast(format!("Could not decode capture: {e}"), ToastKind::Error),
                }
            }
        }
        if self.cam_flash.map_or(false, |t| t.elapsed().as_secs_f32() > 0.35) {
            self.cam_flash = None;
        }

        // ---------------- Top bar ----------------
        self.ui.rect(Rect::new(0.0, 0.0, w, TOP_H), self.ui.c(p.surface, 1.0), 0.0);
        self.ui.rect(Rect::new(0.0, TOP_H - 1.0, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);
        if self.ui.icon_button("cam-back", Rect::new(10.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
            icons::draw(ui, Icon::Back, r, col)
        }) {
            self.stop_camera();
            self.screen = if self.base.is_some() { Screen::Editor } else { Screen::Open };
            return;
        }
        self.ui.text(60.0, 10.0, "Camera", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);
        let sub = if self.cam.open {
            format!("Camera {} · {}×{} portrait preview", self.cam.ids.get(self.cam.active).map(|s| s.as_str()).unwrap_or("0"), OUT_W, OUT_H)
        } else {
            "Android NDK camera · manual controls".to_string()
        };
        self.ui.text(60.0, 32.0, &sub, 11.5, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        // Torch chip
        if self.cam.open {
            let torch_r = Rect::new(w - 106.0, 13.0, 92.0, 30.0);
            if self.ui.chip("cam-torch", torch_r, if self.cam.torch { "Torch: On" } else { "Torch: Off" }, self.cam.torch) {
                self.cam.torch = !self.cam.torch;
                self.cam.apply_controls();
            }
        }

        // ---------------- Controls area layout ----------------
        let ctrl_h = 172.0;
        let ctrl_r = Rect::new(0.0, h - ctrl_h, w, ctrl_h);
        let area = Rect::new(12.0, TOP_H + 8.0, (w - 24.0).max(40.0), (h - ctrl_h - TOP_H - 16.0).max(60.0));
        let fit = area.fit(OUT_W as f32, OUT_H as f32);
        let border_col = self.ui.c(p.divider, 1.0);
        self.ui.rect(fit.inset(-1.0), border_col, 12.0);
        self.ui.rect(fit, self.ui.c(rgb::RGB8 { r: 6, g: 6, b: 8 }, 1.0), 11.0);

        if self.cam_err.is_some() {
            let err = self.cam_err.clone().unwrap_or_default();
            self.ui.push_clip(fit);
            self.ui.text_mid(fit.cx(), fit.cy() - 54.0, "Camera unavailable", 19.0, self.ui.c(p.text, 1.0), true, Align::Center);
            // wrapped error text
            let msg = err.clone();
            let est_w = msg.chars().count() as f32 * 7.4;
            let box_w = (fit.w - 60.0).min(460.0).max(120.0);
            let lines = (est_w / box_w).ceil().max(1.0) as usize;
            let ty = fit.cy() - 22.0 - lines as f32 * 8.0;
            self.ui.text_wrapped(fit.cx() - box_w * 0.5, ty, box_w, &msg, 13.0, self.ui.c(p.text_secondary, 1.0), false);
            let bw = 180.0;
            let retry = Rect::new(fit.cx() - bw * 0.5, fit.cy() + 26.0, bw, 40.0);
            if self.ui.button("cam-retry", retry, "Retry", BtnStyle::Primary, 14.0) {
                self.cam_err = None;
                self.cam_initialized = false;
            }
            let open_files = Rect::new(fit.cx() - bw * 0.5, fit.cy() + 74.0, bw, 38.0);
            if self.ui.button("cam-files", open_files, "Open a File Instead", BtnStyle::Secondary, 13.0) {
                self.stop_camera();
                self.screen = Screen::Open;
            }
            self.ui.pop_clip();
        } else {
            if self.cam_has_frame {
                self.ui.push_clip(fit);
                self.ui.image(self.cam_tex, fit, 11.0);
                self.ui.pop_clip();
                // tap to focus
                let it = self.ui.interact(hash_id("cam-preview"), fit);
                if it.clicked || it.just_pressed_inside {
                    let (px, py) = self.ui.pointer;
                    let un = ((px - fit.x) / fit.w).clamp(0.0, 1.0);
                    let vn = ((py - fit.y) / fit.h).clamp(0.0, 1.0);
                    let frontal = self.cam.active == 1;
                    let (u, t) = if frontal { (1.0 - un, 1.0 - vn) } else { (un, vn) };
                    self.cam.focus_at(u, t);
                    self.cam_focus = Some((un, vn, Instant::now()));
                }
                // focus ring animation
                if let Some((un, vn, t0)) = self.cam_focus {
                    let age = t0.elapsed().as_secs_f32();
                    if age < 0.9 {
                        let fx = fit.x + un * fit.w;
                        let fy = fit.y + vn * fit.h;
                        let k = (age / 0.9).clamp(0.0, 1.0);
                        let rad = 22.0 + 10.0 * k;
                        let col = self.ui.with_alpha(self.ui.c(p.accent, 1.0), 1.0 - k * 0.6);
                        self.ui.ring(fx, fy, rad, 2.4, col, [0.0, 0.0, 0.0, 0.0]);
                    } else {
                        self.cam_focus = None;
                    }
                }
                // flash overlay
                if let Some(t) = self.cam_flash {
                    let k = 1.0 - (t.elapsed().as_secs_f32() / 0.35).clamp(0.0, 1.0);
                    self.ui.rect(fit, [1.0, 1.0, 1.0, 0.7 * k], 11.0);
                }
            } else {
                self.ui.text_mid(fit.cx(), fit.cy() - 8.0, "Starting camera…", 15.0, self.ui.c(p.text_secondary, 1.0), false, Align::Center);
                self.ui.text_mid(fit.cx(), fit.cy() + 14.0, "Warming up the sensor preview", 12.0, self.ui.c(p.text_disabled, 1.0), false, Align::Center);
            }
        }

        // ---------------- Bottom controls ----------------
        self.ui.rect(ctrl_r, self.ui.c(p.surface, 1.0), 0.0);
        self.ui.rect(Rect::new(0.0, ctrl_r.y, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);

        // Manual control tabs + options
        let top_y = ctrl_r.y + 10.0;
        let tab_labels: Vec<&str> = CONTROL_NAMES.to_vec();
        if let Some(i) = chip_row(&mut self.ui, "cam-tabs", Rect::new(18.0, top_y, (w - 36.0).max(100.0), 28.0), &tab_labels, self.cam_ctrl_tab, &mut self.car_cam1.offset) {
            self.cam_ctrl_tab = i;
        }
        let tab = self.cam_ctrl_tab.min(5);
        let opts = CONTROL_OPTIONS[tab];
        let cur_opt = self.cam.controls[tab].min(opts.len() - 1);
        if let Some(i) = chip_row(&mut self.ui, &format!("cam-opts-{tab}"), Rect::new(18.0, top_y + 34.0, (w - 36.0).max(100.0), 28.0), opts, cur_opt, &mut self.car_cam2.offset) {
            self.cam.controls[tab] = i;
            self.cam.apply_controls();
        }

        // Shutter row
        let row_y = top_y + 72.0;
        let row_h = (ctrl_r.bottom() - 8.0 - row_y).max(56.0);
        let cy = row_y + row_h * 0.5;
        let enabled = self.cam.open && self.cam_err.is_none();
        // Shutter button
        let sr = 34.0;
        let scx = w * 0.5;
        let sit = self.ui.interact(hash_id("cam-shutter"), Rect::new(scx - sr - 8.0, cy - sr - 8.0, (sr + 8.0) * 2.0, (sr + 8.0) * 2.0));
        let ring_col = if !enabled {
            self.ui.c(p.text_disabled, 1.0)
        } else if sit.pressed || sit.hovered {
            self.ui.c(p.accent, 1.0)
        } else {
            self.ui.c(p.text, 1.0)
        };
        self.ui.circle(scx, cy, sr, ring_col);
        self.ui.circle(scx, cy, sr - 4.0, self.ui.c(p.surface, 1.0));
        let inner = if !enabled {
            self.ui.c(p.text_disabled, 0.6)
        } else if sit.pressed {
            self.ui.c(p.accent_dim, 1.0)
        } else {
            self.ui.c(p.accent, 1.0)
        };
        self.ui.circle(scx, cy, sr - 8.0, inner);
        if enabled && sit.clicked {
            self.cam.capture();
            self.cam_flash = Some(Instant::now());
        }

        // Left: Files button
        let side_w = 116.0_f32.min((scx - 60.0 - 50.0).max(70.0));
        let files_r = Rect::new(20.0, cy - 19.0, side_w, 38.0);
        if self.ui.button("cam-open-files", files_r, "Files", BtnStyle::Secondary, 13.5) {
            self.stop_camera();
            self.screen = Screen::Open;
            return;
        }
        // Right: switch camera
        let multi = self.cam.ids.len() > 1;
        let switch_r = Rect::new(w - 20.0 - side_w, cy - 19.0, side_w, 38.0);
        if self.ui.button("cam-switch", switch_r, if multi { "Switch" } else { "Rear" }, BtnStyle::Secondary, 13.5) {
            if multi && self.cam.open {
                let next = (self.cam.active + 1) % self.cam.ids.len();
                self.cam_has_frame = false;
                match self.cam.open_index(next) {
                    Ok(()) => {
                        self.cam.apply_controls();
                        self.cam_focus = None;
                    }
                    Err(e) => self.toast(format!("Could not switch camera: {e}"), ToastKind::Error),
                }
            } else if !multi {
                self.toast("Only one camera device available", ToastKind::Info);
            }
        }
        // Current settings caption (small, above shutter row would be tight; draw on the left of shutter)
        let _ = CONTROL_NAMES[tab];

        if self.ui.focus_id.is_none() && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape)) {
            self.stop_camera();
            self.screen = if self.base.is_some() { Screen::Editor } else { Screen::Open };
        }
    }

    // ============================================================
    // Settings screen
    // ============================================================
    pub fn draw_settings(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);

        self.ui.rect(Rect::new(0.0, 0.0, w, TOP_H), self.ui.c(p.surface, 1.0), 0.0);
        self.ui.rect(Rect::new(0.0, TOP_H - 1.0, w, 1.0), self.ui.c(p.divider, 1.0), 0.0);
        if self.ui.icon_button("set-back", Rect::new(10.0, 8.0, 40.0, 40.0), false, true, |ui, r, col| {
            icons::draw(ui, Icon::Back, r, col)
        }) {
            self.screen = self.settings_return;
            if self.screen == Screen::Editor && self.base.is_none() {
                self.screen = Screen::Open;
            }
        }
        self.ui.text(60.0, 16.0, "Settings", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);

        let col_w = (w - 40.0).min(720.0);
        let x0 = (w - col_w) * 0.5;
        let mut y = TOP_H + 18.0;
        if y + 200.0 > h {
            // tiny window guard
        }

        // ---- Appearance card ----
        let c1 = Rect::new(x0, y, col_w, 166.0);
        self.ui.card(c1, self.ui.c(p.surface, 1.0), self.ui.c(p.divider, 1.0), 14.0);
        self.ui.text(c1.x + 20.0, c1.y + 14.0, "Appearance", 15.0, self.ui.c(p.text, 1.0), true, Align::Left);
        self.ui.text(c1.x + 20.0, c1.y + 38.0, "Theme", 12.5, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        let th1 = Rect::new(c1.x + 20.0, c1.y + 60.0, 200.0, 34.0);
        if self.ui.chip("set-oled", th1, "Noctil OLED · pure black", self.oled) && !self.oled {
            self.set_theme(true);
        }
        let th2 = Rect::new(c1.x + 232.0, c1.y + 60.0, 150.0, 34.0);
        if self.ui.chip("set-dark", th2, "Charcoal Dark", !self.oled) && self.oled {
            self.set_theme(false);
        }
        self.ui.text_wrapped(c1.x + 20.0, c1.y + 106.0, col_w - 40.0, "Noctil OLED uses true #000000 backgrounds to save power on OLED panels, with a light-green accent.", 12.0, self.ui.c(p.text_secondary, 1.0), false);
        y = c1.bottom() + 14.0;

        // ---- Preview & export card ----
        let c2 = Rect::new(x0, y, col_w, 174.0);
        if c2.bottom() > h - 12.0 {
            return;
        }
        self.ui.card(c2, self.ui.c(p.surface, 1.0), self.ui.c(p.divider, 1.0), 14.0);
        self.ui.text(c2.x + 20.0, c2.y + 14.0, "Performance & Export", 15.0, self.ui.c(p.text, 1.0), true, Align::Left);
        let mut pv = self.preview_slider;
        let sr = Rect::new(c2.x + 20.0, c2.y + 46.0, col_w - 40.0, 34.0);
        if self.ui.slider("set-preview", sr, "Preview Resolution", &mut pv, 448.0, 1024.0, 640.0, p.accent) {
            let q = ((pv / 64.0).round() * 64.0).clamp(448.0, 1024.0) as u32;
            self.preview_slider = q as f32;
            if q != self.preview_max {
                self.set_preview_max(q);
            }
        }
        let qr = Rect::new(c2.x + 20.0, c2.y + 84.0, col_w - 40.0, 34.0);
        ui_slider_f32(&mut self.ui, "set-quality", qr, "Default JPEG Quality", &mut self.default_quality, 50.0, 100.0, 92.0, p.accent);
        let note = format!(
            "Preview runs on a {} px base ({} ms last render). Export always replays every edit at full resolution.",
            self.preview_max, self.preview_ms.round()
        );
        let sec_col = self.ui.c(p.text_secondary, 1.0);
        self.ui.text_wrapped(c2.x + 20.0, c2.y + 124.0, col_w - 40.0, &note, 11.5, sec_col, false);
        y = c2.bottom() + 14.0;

        // ---- About card ----
        let c3 = Rect::new(x0, y, col_w, 150.0);
        if c3.bottom() > h - 12.0 {
            return;
        }
        self.ui.card(c3, self.ui.c(p.surface, 1.0), self.ui.c(p.divider, 1.0), 14.0);
        self.ui.text(c3.x + 20.0, c3.y + 14.0, "About OpenSeed", 15.0, self.ui.c(p.text, 1.0), true, Align::Left);
        let info = [
            format!("OpenSeed {} · pure Wayland + wgpu (GLES/virgl) · Noctil UI", env!("CARGO_PKG_VERSION")),
            format!("Renderer: {} · sRGB target: {}", self.renderer.adapter_name(), self.renderer.srgb_target),
            format!("Frames rendered: {}", self.renderer.frames_rendered),
        ];
        let mut ly = c3.y + 42.0;
        for line in info {
            let line_s = truncate(&mut self.ui, &line, 12.0, false, col_w - 40.0);
            let sec_col = self.ui.c(p.text_secondary, 1.0);
            self.ui.text(c3.x + 20.0, ly, &line_s, 12.0, sec_col, false, Align::Left);
            ly += 22.0;
        }
        let sb = Rect::new(c3.x + 20.0, c3.bottom() - 44.0, 170.0, 32.0);
        if self.ui.button("set-shortcuts", sb, "Tips & Controls", BtnStyle::Secondary, 13.0) {
            self.shortcuts_open = true;
        }

        if self.ui.focus_id.is_none() && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape)) {
            self.screen = self.settings_return;
            if self.screen == Screen::Editor && self.base.is_none() {
                self.screen = Screen::Open;
            }
        }
    }

    // ============================================================
    // Export dialog (modal)
    // ============================================================
    pub fn draw_export_dialog(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        self.ui.rect(Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 0.0, 0.66], 0.0);
        let dw = 540.0_f32.min(w - 32.0);
        let dh = 446.0_f32.min(h - 24.0);
        let d = Rect::new((w - dw) * 0.5, (h - dh) * 0.5, dw, dh);
        self.ui.shadow(d, 16.0, 18.0, 0.6);
        self.ui.card(d, self.ui.c(p.surface_elevated, 1.0), self.ui.c(p.divider, 1.0), 16.0);

        self.ui.text(d.x + 22.0, d.y + 18.0, "Export Image", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);
        if self.ui.icon_button("exp-close", Rect::new(d.right() - 50.0, d.y + 12.0, 36.0, 36.0), false, true, |ui, r, col| {
            icons::draw(ui, Icon::Close, r, col)
        }) {
            self.export.open = false;
        }
        self.ui.rect(Rect::new(d.x + 1.0, d.y + 56.0, dw - 2.0, 1.0), self.ui.c(p.divider, 1.0), 0.0);

        let cx = d.x + 22.0;
        let cw = dw - 44.0;
        let mut y = d.y + 70.0;

        // Format
        self.ui.text(cx, y, "Format", 12.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        y += 20.0;
        let f1 = Rect::new(cx, y, 170.0, 34.0);
        if self.ui.chip("exp-fmt-jpg", f1, "JPEG · smaller", self.export.format == 0) {
            self.export.format = 0;
        }
        let f2 = Rect::new(cx + 182.0, y, 170.0, 34.0);
        if self.ui.chip("exp-fmt-png", f2, "PNG · lossless", self.export.format == 1) {
            self.export.format = 1;
        }
        y += 44.0;

        // Quality
        let qr = Rect::new(cx, y, cw, 34.0);
        if self.export.format == 0 {
            self.ui.slider("exp-quality", qr, "JPEG Quality", &mut self.export.quality, 50.0, 100.0, 92.0, p.accent);
        } else {
            self.ui.text_mid(cx + 4.0, qr.cy(), "PNG is lossless — no quality setting needed", 12.5, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        }
        y += 42.0;

        // Scale
        self.ui.text(cx, y, "Size", 12.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        y += 20.0;
        let scales = ["Original", "75%", "50%"];
        let mut sx = cx;
        for (i, l) in scales.iter().enumerate() {
            if self.ui.chip(&format!("exp-scale-{i}"), Rect::new(sx, y, 100.0, 32.0), l, self.export.scale == i) {
                self.export.scale = i;
            }
            sx += 108.0;
        }
        let mult = match self.export.scale {
            1 => 0.75f32,
            2 => 0.5f32,
            _ => 1.0f32,
        };
        let (bw, bh) = self.base.as_ref().map(|b| (b.width(), b.height())).unwrap_or((0, 0));
        let (ow, oh) = steps::output_dims(bw, bh, &self.steps);
        let out_txt = format!("Output: {}×{}", ((ow as f32 * mult).round() as u32).max(1), ((oh as f32 * mult).round() as u32).max(1));
        self.ui.text_mid(cx + cw, y + 16.0, &out_txt, 12.5, self.ui.c(p.text, 1.0), true, Align::Right);
        y += 44.0;

        // File name
        self.ui.text(cx, y, "File name", 12.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        y += 20.0;
        self.ui.text_input("exp-name", Rect::new(cx, y, cw, 36.0), &mut self.export.name, "file name", 80);
        let ext = if self.export.format == 0 { ".jpg" } else { ".png" };
        let ew = self.ui.text_width(ext, 13.0);
        self.ui.text_mid(cx + cw - 10.0 - ew, y + 18.0, ext, 13.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        y += 46.0;

        // Destination
        self.ui.text(cx, y, "Destination folder", 12.0, self.ui.c(p.text_secondary, 1.0), false, Align::Left);
        y += 20.0;
        self.ui.text_input("exp-dir", Rect::new(cx, y, cw, 36.0), &mut self.export.dir, "folder path", 300);
        y += 44.0;

        let full = format!("{}/{}", self.export.dir.trim_end_matches('/'), format!("{}{}", self.export.name.trim(), ext));
        let full_s = truncate(&mut self.ui, &full, 11.5, false, cw);
        self.ui.text(cx, y, &full_s, 11.5, self.ui.c(p.text_disabled, 1.0), false, Align::Left);

        // Buttons (anchored to dialog bottom)
        let by = d.bottom() - 54.0;
        if self.ui.button("exp-cancel", Rect::new(d.right() - 22.0 - 110.0 - 12.0 - 132.0, by, 110.0, 38.0), "Cancel", BtnStyle::Secondary, 14.0) {
            self.export.open = false;
        }
        if self.ui.button("exp-go", Rect::new(d.right() - 22.0 - 132.0, by, 132.0, 38.0), "Export", BtnStyle::Primary, 14.0) {
            self.do_export();
            return;
        }
        if self.ui.focus_id.is_none() && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape)) {
            self.export.open = false;
        }
    }

    // ============================================================
    // Discard-changes dialog (modal)
    // ============================================================
    pub fn draw_discard_dialog(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        self.ui.rect(Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 0.0, 0.66], 0.0);
        let dw = 480.0_f32.min(w - 32.0);
        let dh = 210.0;
        let d = Rect::new((w - dw) * 0.5, (h - dh) * 0.5, dw, dh);
        self.ui.shadow(d, 16.0, 18.0, 0.6);
        self.ui.card(d, self.ui.c(p.surface_elevated, 1.0), self.ui.c(p.divider, 1.0), 16.0);
        self.ui.text(d.x + 22.0, d.y + 20.0, "Discard edits?", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);
        let n = self.steps.len();
        let msg = format!("You have {n} edit{}. Leaving the editor will discard {}.", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "them" });
        self.ui.text_wrapped(d.x + 22.0, d.y + 56.0, dw - 44.0, &msg, 13.5, self.ui.c(p.text_secondary, 1.0), false);
        let by = d.bottom() - 54.0;
        if self.ui.button("dis-cancel", Rect::new(d.x + 22.0, by, 100.0, 38.0), "Cancel", BtnStyle::Secondary, 14.0) {
            self.discard_open = false;
        }
        if self.ui.button("dis-export", Rect::new(d.x + 132.0, by, 150.0, 38.0), "Export First…", BtnStyle::Primary, 14.0) {
            self.discard_open = false;
            self.export.quality = self.default_quality;
            self.export.open = true;
        }
        if self.ui.button("dis-discard", Rect::new(d.right() - 22.0 - 118.0, by, 118.0, 38.0), "Discard", BtnStyle::Danger, 14.0) {
            self.discard_open = false;
            self.session = None;
            self.steps.clear();
            self.redo.clear();
            self.base = None;
            self.preview_base = None;
            self.base_path = None;
            self.base_name.clear();
            self.preview_w = 0;
            self.preview_h = 0;
            self.screen = Screen::Open;
        }
        if self.ui.focus_id.is_none() && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape)) {
            self.discard_open = false;
        }
    }

    // ============================================================
    // Tips & shortcuts dialog (modal)
    // ============================================================
    pub fn draw_shortcuts_dialog(&mut self) {
        let p = self.palette;
        let (w, h) = (self.ui.width, self.ui.height);
        self.ui.rect(Rect::new(0.0, 0.0, w, h), [0.0, 0.0, 0.0, 0.66], 0.0);
        let dw = 580.0_f32.min(w - 32.0);
        let dh = 500.0_f32.min(h - 24.0);
        let d = Rect::new((w - dw) * 0.5, (h - dh) * 0.5, dw, dh);
        self.ui.shadow(d, 16.0, 18.0, 0.6);
        self.ui.card(d, self.ui.c(p.surface_elevated, 1.0), self.ui.c(p.divider, 1.0), 16.0);
        self.ui.text(d.x + 22.0, d.y + 18.0, "Tips & Controls", 18.0, self.ui.c(p.text, 1.0), true, Align::Left);
        if self.ui.icon_button("tips-close", Rect::new(d.right() - 50.0, d.y + 12.0, 36.0, 36.0), false, true, |ui, r, col| {
            icons::draw(ui, Icon::Close, r, col);
        }) {
            self.shortcuts_open = false;
        }
        self.ui.rect(Rect::new(d.x + 1.0, d.y + 56.0, dw - 2.0, 1.0), self.ui.c(p.divider, 1.0), 0.0);
        let lines: [(&str, &str); 10] = [
            ("Open", "Click any thumbnail to edit it; folders open on click. Use Go or Enter in the path box."),
            ("Apply / Cancel", "Press Apply to commit a tool; the Close button or Esc cancels the draft."),
            ("Undo / Redo", "Top-bar arrows (or Ctrl+Z / Ctrl+Y) step through committed edits."),
            ("Looks", "Click a look thumbnail to preview it, adjust Strength, then Apply."),
            ("Tune / B&W", "Pick a parameter chip, then drag its slider. Double-click not needed."),
            ("Curves", "Click the graph to add points, drag to shape, Delete removes the selected point."),
            ("Crop", "Drag corners or the frame itself on the photo; chips set aspect ratio."),
            ("Selective", "Click the photo to drop a control point, drag it to move; sliders tune it."),
            ("Healing / Brush", "Press and drag on the photo to paint strokes; Undo Stroke removes the last."),
            ("Lens Flare / Text", "Click or drag on the photo to position the flare or text anchor."),
        ];
        let mut y = d.y + 68.0;
        let bottom_limit = d.bottom() - 62.0;
        for (title, desc) in lines.iter() {
            if y > bottom_limit {
                break;
            }
            self.ui.text(d.x + 22.0, y, title, 12.5, self.ui.c(p.accent, 1.0), true, Align::Left);
            // Wrapped descriptions push following rows down instead of colliding.
            let h = self.ui.text_wrapped(d.x + 150.0, y - 1.0, dw - 172.0, desc, 12.0, self.ui.c(p.text_secondary, 1.0), false);
            y += h.max(16.0) + 9.0;
        }
        let by = d.bottom() - 50.0;
        if self.ui.button("tips-ok", Rect::new(d.right() - 22.0 - 110.0, by, 110.0, 36.0), "Got it", BtnStyle::Primary, 14.0) {
            self.shortcuts_open = false;
        }
        if self.ui.focus_id.is_none() && self.ui.keys.iter().any(|k| matches!(k, crate::ui::Key::Escape)) {
            self.shortcuts_open = false;
        }
    }

    // ============================================================
    // Toasts
    // ============================================================
    pub fn draw_toasts(&mut self, w: f32, _h: f32) {
        let p = self.palette;
        let mut y = TOP_H + 10.0;
        let toasts: Vec<(String, ToastKind, f32)> =
            self.toasts.iter().map(|t| (t.msg.clone(), t.kind, t.age)).collect();
        for (msg, kind, age) in toasts {
            let tw = self.ui.text_width(&msg, 13.0);
            let pw = (tw + 44.0).min(w - 24.0);
            let r = Rect::new((w - pw) * 0.5, y, pw, 36.0);
            let fade_in = (age / 0.15).clamp(0.0, 1.0);
            let fade_out = ((2.6 - age) / 0.3).clamp(0.0, 1.0);
            let a = fade_in.min(fade_out);
            let (dot, border) = match kind {
                ToastKind::Success => (p.success, p.success),
                ToastKind::Error => (p.error, p.error),
                ToastKind::Info => (p.accent, p.divider),
            };
            self.ui.shadow(r, 12.0, 8.0, 0.4 * a);
            self.ui.rect(r, self.ui.with_alpha(self.ui.c(p.surface_elevated, 1.0), 0.97 * a), 12.0);
            self.ui.rect(r, self.ui.with_alpha(self.ui.c(border, 1.0), 0.55 * a), 12.0);
            self.ui.rect(r.inset(1.0), self.ui.with_alpha(self.ui.c(p.surface_elevated, 1.0), 0.97 * a), 11.0);
            self.ui.circle(r.x + 18.0, r.cy(), 4.0, self.ui.with_alpha(self.ui.c(dot, 1.0), a));
            let shown = truncate(&mut self.ui, &msg, 13.0, false, pw - 44.0);
            self.ui.text_mid(r.x + 30.0, r.cy(), &shown, 13.0, self.ui.with_alpha(self.ui.c(p.text, 1.0), a), false, Align::Left);
            y += 44.0;
        }
    }
}

fn ui_slider_f32(
    ui: &mut Ui,
    id: &str,
    r: Rect,
    label: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    default: f32,
    accent: rgb::RGB8,
) -> bool {
    ui.slider(id, r, label, value, min, max, default, accent)
}
