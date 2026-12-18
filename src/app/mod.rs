//! OpenSeed application: state, preview/export pipeline and the main loop.
//!
//! Screens: Open (file browser), Editor, Camera, Settings. The editor is in
//! `editor.rs`, tool panels in `panels.rs`, other screens/dialogs in `screens.rs`.

pub mod editor;
pub mod panels;
pub mod screens;
pub mod session;

use crate::camera::Camera;
use crate::filters::*;
use crate::renderer::{Renderer, TexId};
use crate::steps::{self, *};
use crate::theme::{NoctilTheme, Tool};
use crate::ui::{Palette, Rect, Ui};
use crate::window::Window;
use image::RgbaImage;
use session::ToolSession;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

pub const TOP_H: f32 = 56.0;
pub const TOOLS_H: f32 = 78.0;
pub const LOOKS_H: f32 = 104.0;
pub const PANEL_H: f32 = 176.0;
pub const LOOK_THUMB: u32 = 64;
/// Height of the LOOKS / TOOLS / EXPORT tab bar and of the ✕ ✓ tool action bar.
pub const NAV_H: f32 = 56.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditorTab {
    Looks,
    Tools,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Open,
    Editor,
    Camera,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PickMode {
    None,
    DoubleExposure,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ToastKind {
    Info,
    Success,
    Error,
}

pub struct Toast {
    pub msg: String,
    pub kind: ToastKind,
    pub age: f32,
}

pub struct LookThumb {
    pub look: Look,
    pub name: &'static str,
    pub tex: TexId,
}

#[derive(Clone, Copy, Default)]
pub struct Carousel {
    pub offset: f32,
}

pub struct FbEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub is_image: bool,
    pub size: u64,
    pub thumb: Option<TexId>,
    pub thumb_size: Option<(u32, u32)>,
    pub thumb_tried: bool,
}

pub struct FileBrowser {
    pub dir: PathBuf,
    pub entries: Vec<FbEntry>,
    pub error: Option<String>,
    pub truncated: bool,
    pub scroll: f32,
    pub path_edit: String,
    pub search: String,
    pub grid_scroll: f32,
}

impl FileBrowser {
    fn new() -> Self {
        FileBrowser {
            dir: PathBuf::from("."),
            entries: Vec::new(),
            error: None,
            truncated: false,
            scroll: 0.0,
            path_edit: String::new(),
            search: String::new(),
            grid_scroll: 0.0,
        }
    }
    pub fn pending_thumbs(&self) -> usize {
        self.entries.iter().filter(|e| e.is_image && !e.thumb_tried).count()
    }
}

pub struct ExportDialog {
    pub open: bool,
    pub format: usize, // 0 = JPEG, 1 = PNG
    pub quality: f32,
    pub scale: usize, // 0 = 100%, 1 = 75%, 2 = 50%
    pub name: String,
    pub dir: String,
    pub last_path: Option<PathBuf>,
}

impl ExportDialog {
    fn new() -> Self {
        ExportDialog {
            open: false,
            format: 0,
            quality: 92.0,
            scale: 0,
            name: String::new(),
            dir: String::new(),
            last_path: None,
        }
    }
}

pub struct App {
    pub ui: Ui,
    pub renderer: Renderer,
    pub win: Window,
    pub palette: Palette,
    pub oled: bool,
    pub screen: Screen,
    pub settings_return: Screen,
    pub fb_return: Screen,
    pub pick_mode: PickMode,
    pub fb: FileBrowser,
    pub base: Option<Arc<RgbaImage>>,
    pub base_path: Option<PathBuf>,
    pub base_name: String,
    pub preview_base: Option<RgbaImage>,
    pub preview_tex: TexId,
    pub preview_w: u32,
    pub preview_h: u32,
    pub preview_dirty: bool,
    pub preview_max: u32,
    pub preview_ms: f32,
    pub steps: Vec<EditStep>,
    pub redo: Vec<EditStep>,
    pub session: Option<ToolSession>,
    pub look_thumbs: Vec<LookThumb>,
    pub look_slots: Vec<TexId>,
    pub look_base: Option<LinearImage>,
    pub car_tools: Carousel,
    pub car_looks: Carousel,
    pub car_strip: Carousel,
    pub looks_strip: bool,
    pub tab: EditorTab,
    pub export: ExportDialog,
    pub discard_open: bool,
    pub toasts: Vec<Toast>,
    pub cam: Camera,
    pub cam_tex: TexId,
    pub cam_buf: Vec<u8>,
    pub cam_err: Option<String>,
    pub cam_initialized: bool,
    pub cam_ctrl_tab: usize,
    pub cam_last_frame: Instant,
    pub cam_focus: Option<(f32, f32, Instant)>,
    pub cam_has_frame: bool,
    pub cam_flash: Option<Instant>,
    pub car_cam1: Carousel,
    pub car_cam2: Carousel,
    pub preview_slider: f32,
    pub shortcuts_open: bool,
    pub default_quality: f32,
    dt: f32,
    last_frame: Instant,
}

impl App {
    pub fn run(initial: Option<PathBuf>) -> Result<(), String> {
        let win = Window::new("OpenSeed", "openseed", true)?;
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::GL | wgpu::Backends::VULKAN,
            ..Default::default()
        });
        let surface = unsafe { instance.create_surface(&win.handles) }
            .map_err(|e| format!("create surface: {e}"))?;
        let renderer = Renderer::new(&instance, surface, win.width(), win.height())?;
        log::info!(
            "renderer ready on {} (srgb target: {})",
            renderer.adapter_name(),
            renderer.srgb_target
        );
        let mut renderer = renderer;
        let preview_tex = renderer.create_texture_slot();
        let cam_tex = renderer.create_texture_slot();
        let n_looks = Look::all().len();
        let mut look_slots = Vec::with_capacity(n_looks);
        for _ in 0..n_looks {
            look_slots.push(renderer.create_texture_slot());
        }
        let palette = Palette::from_theme(&NoctilTheme::OLED);
        let ui = Ui::new(renderer.srgb_target, palette);
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let fb = FileBrowser::new();
        let mut app = App {
            ui,
            renderer,
            win,
            palette,
            oled: true,
            screen: Screen::Open,
            settings_return: Screen::Open,
            fb_return: Screen::Open,
            pick_mode: PickMode::None,
            fb,
            base: None,
            base_path: None,
            base_name: String::new(),
            preview_base: None,
            preview_tex,
            preview_w: 0,
            preview_h: 0,
            preview_dirty: false,
            preview_max: 640,
            preview_ms: 0.0,
            steps: Vec::new(),
            redo: Vec::new(),
            session: None,
            look_thumbs: Vec::new(),
            look_slots,
            look_base: None,
            car_tools: Carousel::default(),
            car_looks: Carousel::default(),
            car_strip: Carousel::default(),
            looks_strip: false,
            tab: EditorTab::Tools,
            export: ExportDialog::new(),
            discard_open: false,
            toasts: Vec::new(),
            cam: Camera::new(),
            cam_tex,
            cam_buf: Vec::new(),
            cam_err: None,
            cam_initialized: false,
            cam_ctrl_tab: 0,
            cam_last_frame: Instant::now(),
            cam_focus: None,
            cam_has_frame: false,
            cam_flash: None,
            car_cam1: Carousel::default(),
            car_cam2: Carousel::default(),
            preview_slider: 640.0,
            shortcuts_open: false,
            default_quality: 92.0,
            dt: 0.016,
            last_frame: Instant::now(),
        };
        let start_dir = pick_start_dir(&home);
        app.fb_load(start_dir);
        if let Some(p) = initial {
            if p.is_dir() {
                app.fb_load(p);
            } else {
                app.open_image_path(&p);
            }
        }
        app.main_loop();
        app.stop_camera();
        Ok(())
    }

    fn main_loop(&mut self) {
        let mut force = true;
        loop {
            if self.win.should_close() {
                break;
            }
            let events = self.win.drain_events();
            let had_events = !events.is_empty();
            for ev in events {
                self.ui.push_event(ev);
            }
            let mut resized = false;
            if let Some((w, h)) = self.win.take_resize() {
                self.renderer.resize(w, h);
                resized = true;
                log::debug!("resize {}x{}", w, h);
            }
            let anim = self.is_animating();
            if force || had_events || resized || anim {
                self.draw_frame();
                force = false;
                // Input is processed during draw_frame; draw one settle frame so
                // state changes made by this batch of events (opening a tool,
                // dialogs, navigation, theme switches…) become visible even when
                // nothing is animating.
                if had_events && !self.is_animating() {
                    self.draw_frame();
                }
            }
            let timeout = if self.screen == Screen::Camera {
                8
            } else if anim {
                16
            } else {
                80
            };
            if let Err(e) = self.win.pump(timeout) {
                log::error!("wayland connection error: {e}");
                break;
            }
        }
    }

    fn is_animating(&self) -> bool {
        !self.toasts.is_empty()
            || self.ui.focus_id.is_some()
            || self.ui.active_id.is_some()
            || self.screen == Screen::Camera
            || (self.screen == Screen::Open && self.fb.pending_thumbs() > 0)
    }

    fn draw_frame(&mut self) {
        let now = Instant::now();
        self.dt = (now - self.last_frame).as_secs_f32().clamp(0.0005, 0.1);
        self.last_frame = now;
        // Toasts age in real time
        for t in self.toasts.iter_mut() {
            t.age += self.dt;
        }
        self.toasts.retain(|t| t.age < 2.6);
        if self.toasts.len() > 4 {
            let drop = self.toasts.len() - 4;
            self.toasts.drain(0..drop);
        }

        let (w, h) = (self.win.width() as f32, self.win.height() as f32);
        self.ui.begin_frame(w, h, self.dt);
        let p = self.palette;
        self.renderer.clear_rgb(p.bg.r, p.bg.g, p.bg.b);
        self.ui.rect(Rect::new(0.0, 0.0, w, h), self.ui.c(p.bg, 1.0), 0.0);

        let modal = self.export.open || self.discard_open || self.shortcuts_open;
        self.ui.input_enabled = !modal;
        match self.screen {
            Screen::Open => self.draw_open(),
            Screen::Editor => self.draw_editor(),
            Screen::Camera => self.draw_camera(),
            Screen::Settings => self.draw_settings(),
        }
        self.ui.input_enabled = true;
        if self.export.open {
            self.draw_export_dialog();
        }
        if self.discard_open {
            self.draw_discard_dialog();
        }
        if self.shortcuts_open {
            self.draw_shortcuts_dialog();
        }
        self.draw_toasts(w, h);

        if self.ui.atlas.take_dirty() {
            self.renderer.upload_atlas(&self.ui.atlas.data);
        }
        self.ui.end_frame();
        if let Err(e) = self.renderer.render(&self.ui.draw) {
            log::error!("render error: {e}");
        }
    }

    // ------------------------------------------------------------
    // Toasts & theme
    // ------------------------------------------------------------

    pub fn toast(&mut self, msg: impl Into<String>, kind: ToastKind) {
        self.toasts.push(Toast { msg: msg.into(), kind, age: 0.0 });
    }

    pub fn set_theme(&mut self, oled: bool) {
        self.oled = oled;
        let theme = if oled { &NoctilTheme::OLED } else { &NoctilTheme::DARK };
        self.palette = Palette::from_theme(theme);
        self.ui.palette = self.palette;
    }

    // ------------------------------------------------------------
    // Image loading & preview pipeline
    // ------------------------------------------------------------

    pub fn open_image_path(&mut self, path: &Path) -> bool {
        let t0 = Instant::now();
        match image::open(path) {
            Ok(d) => {
                let rgba = d.to_rgba8();
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image")
                    .to_string();
                let (w, h) = rgba.dimensions();
                self.load_rgba(rgba, Some(path.to_path_buf()), name);
                self.toast(
                    format!("Opened {w}×{h} in {} ms", t0.elapsed().as_millis()),
                    ToastKind::Success,
                );
                true
            }
            Err(e) => {
                self.toast(format!("Could not open image: {e}"), ToastKind::Error);
                false
            }
        }
    }

    pub fn load_rgba(&mut self, img: RgbaImage, path: Option<PathBuf>, name: String) {
        let preview_base = build_preview_base(&img, self.preview_max);
        self.base = Some(Arc::new(img));
        self.base_path = path;
        self.base_name = name;
        self.steps.clear();
        self.redo.clear();
        self.session = None;
        self.looks_strip = false;
        self.car_tools.offset = 0.0;
        self.car_looks.offset = 0.0;
        self.build_look_thumbs(&preview_base);
        self.preview_base = Some(preview_base);
        self.refresh_preview();
        self.export.name = default_export_name(&self.base_name);
        self.export.dir = self.default_export_dir();
        self.screen = Screen::Editor;
    }

    fn build_look_thumbs(&mut self, preview_base: &RgbaImage) {
        // Center-crop to a square and downscale to the thumbnail size.
        let (w, h) = preview_base.dimensions();
        let side = w.min(h);
        let square = image::imageops::crop_imm(
            preview_base,
            (w - side) / 2,
            (h - side) / 2,
            side,
            side,
        )
        .to_image();
        let thumb = image::imageops::thumbnail(&square, LOOK_THUMB, LOOK_THUMB);
        let base_lin = LinearImage::from_rgba8(LOOK_THUMB, LOOK_THUMB, thumb.as_raw());
        self.look_base = Some(base_lin.clone());
        self.look_thumbs.clear();
        let all = Look::all();
        for (i, look) in all.iter().enumerate() {
            let mut img = base_lin.clone();
            if *look != Look::Original {
                look.apply(&mut img);
            }
            let rgba = steps::linear_to_rgba_vec(&img);
            let slot = self.look_slots[i];
            self.renderer.upload_rgba(slot, LOOK_THUMB, LOOK_THUMB, &rgba);
            self.look_thumbs.push(LookThumb { look: *look, name: look.name(), tex: slot });
        }
    }

    pub fn refresh_preview(&mut self) {
        let Some(pb) = self.preview_base.clone() else {
            return;
        };
        let mut all: Vec<EditStep> = self.steps.clone();
        if let Some(s) = &self.session {
            all.extend(s.preview_steps());
        }
        let t0 = Instant::now();
        let img = steps::build_linear(&pb, &all, None);
        let rgba = steps::linear_to_rgba_vec(&img);
        self.preview_ms = t0.elapsed().as_secs_f32() * 1000.0;
        self.preview_w = img.width;
        self.preview_h = img.height;
        if img.width > 0 && img.height > 0 {
            self.renderer.upload_rgba(self.preview_tex, img.width, img.height, &rgba);
        }
        self.preview_dirty = false;
    }

    pub fn set_preview_max(&mut self, max: u32) {
        if max == self.preview_max {
            return;
        }
        self.preview_max = max;
        if let Some(base) = self.base.clone() {
            let pb = build_preview_base(&base, max);
            self.preview_base = Some(pb);
            self.build_look_thumbs(&self.preview_base.clone().unwrap());
            self.refresh_preview();
        }
    }

    // ------------------------------------------------------------
    // Edit stack
    // ------------------------------------------------------------

    pub fn begin_tool(&mut self, tool: Tool) {
        self.session = Some(ToolSession::new(tool));
        if let Some(s) = &mut self.session {
            // Start the Look draft from the most recent Look in the stack.
            if let session::SessionKind::Look { look, strength } = &mut s.kind {
                if let Some(EditStep::Look { look: l, strength: st }) =
                    self.steps.iter().rev().find(|s| matches!(s, EditStep::Look { .. }))
                {
                    *look = *l;
                    *strength = *st;
                }
            }
        }
        self.refresh_preview();
        self.dirty_mark();
    }

    pub fn commit_session(&mut self) {
        let Some(s) = self.session.take() else {
            return;
        };
        let new_steps = s.commit_steps();
        if new_steps.is_empty() {
            self.toast("No change to apply", ToastKind::Info);
        } else {
            let label = new_steps[0].label();
            for st in new_steps {
                self.steps.push(st);
            }
            self.redo.clear();
            self.toast(format!("Applied {label}"), ToastKind::Success);
        }
        self.refresh_preview();
        self.dirty_mark();
    }

    pub fn cancel_session(&mut self) {
        if self.session.take().is_some() {
            self.refresh_preview();
            self.dirty_mark();
        }
    }

    pub fn add_step(&mut self, step: EditStep) {
        let label = step.label();
        self.steps.push(step);
        self.redo.clear();
        self.toast(format!("Applied {label}"), ToastKind::Success);
        self.refresh_preview();
        self.dirty_mark();
    }

    pub fn undo(&mut self) {
        if self.session.is_some() {
            self.cancel_session();
            return;
        }
        if let Some(step) = self.steps.pop() {
            let label = step.label();
            self.redo.push(step);
            self.toast(format!("Undid {label}"), ToastKind::Info);
            self.refresh_preview();
            self.dirty_mark();
        } else {
            self.toast("Nothing to undo", ToastKind::Info);
        }
    }

    pub fn redo(&mut self) {
        if self.session.is_some() {
            return;
        }
        if let Some(step) = self.redo.pop() {
            let label = step.label();
            self.steps.push(step);
            self.toast(format!("Redid {label}"), ToastKind::Info);
            self.refresh_preview();
            self.dirty_mark();
        } else {
            self.toast("Nothing to redo", ToastKind::Info);
        }
    }

    fn dirty_mark(&mut self) {
        // Reserved for future incremental caching; preview is refreshed eagerly.
    }

    // ------------------------------------------------------------
    // Camera
    // ------------------------------------------------------------

    pub fn start_camera(&mut self) {
        self.screen = Screen::Camera;
        self.cam_initialized = false;
        self.cam_err = None;
        self.cam_ctrl_tab = 0;
        self.cam_focus = None;
        self.cam_last_frame = Instant::now();
    }

    pub fn stop_camera(&mut self) {
        if self.cam.open {
            self.cam.close();
        }
        self.cam_initialized = false;
    }

    // ------------------------------------------------------------
    // Export
    // ------------------------------------------------------------

    pub fn default_export_dir(&self) -> String {
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from(&home).join("storage/shared/Pictures"),
            PathBuf::from(&home).join("Pictures"),
            PathBuf::from("/sdcard/Pictures"),
        ];
        if let Some(p) = &self.base_path {
            if let Some(d) = p.parent() {
                candidates.push(d.to_path_buf());
            }
        }
        candidates.push(PathBuf::from(&home));
        candidates.push(PathBuf::from("."));
        for c in candidates {
            if c.is_dir() {
                return c.display().to_string();
            }
        }
        home
    }

    pub fn do_export(&mut self) {
        let Some(base) = self.base.clone() else {
            self.toast("No image loaded", ToastKind::Error);
            return;
        };
        // Committed edits only; if a tool draft is active, include it.
        let mut all = self.steps.clone();
        if let Some(s) = &self.session {
            all.extend(s.commit_steps());
        }
        let dir = self.export.dir.trim().to_string();
        let dir = if dir.is_empty() { self.default_export_dir() } else { dir };
        let mut name = sanitize_filename(&self.export.name);
        // Tolerate users typing the extension into the name box.
        for ext in [".jpg", ".jpeg", ".png"] {
            if name.len() > ext.len() && name.to_ascii_lowercase().ends_with(ext) {
                name.truncate(name.len() - ext.len());
                break;
            }
        }
        if name.is_empty() {
            self.export.last_path = None;
            self.toast("Enter a file name", ToastKind::Error);
            return;
        }
        let format = self.export.format;
        let quality = self.export.quality.clamp(5.0, 100.0).round() as u8;
        let scale = self.export.scale;

        let t0 = Instant::now();
        // 1. Full resolution replay
        let img = steps::build_linear(&base, &all, None);
        let mut rgba = steps::linear_to_rgba(&img);
        // 2. Optional downscale
        let f = match scale {
            1 => 0.75f32,
            2 => 0.5f32,
            _ => 1.0f32,
        };
        if f < 0.999 {
            let (w, h) = rgba.dimensions();
            let nw = ((w as f32 * f).round() as u32).max(1);
            let nh = ((h as f32 * f).round() as u32).max(1);
            rgba = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::CatmullRom);
        }
        // 3. Write to disk
        let dir_path = PathBuf::from(&dir);
        if let Err(e) = std::fs::create_dir_all(&dir_path) {
            self.export.last_path = None;
            self.toast(format!("Cannot create folder: {e}"), ToastKind::Error);
            return;
        }
        let ext = if format == 0 { "jpg" } else { "png" };
        let mut out_path = dir_path.join(format!("{name}.{ext}"));
        let mut n = 1;
        while out_path.exists() {
            out_path = dir_path.join(format!("{name}_{n}.{ext}"));
            n += 1;
        }
        let res: Result<(), String> = (|| {
            if format == 0 {
                let rgb = image::DynamicImage::ImageRgba8(rgba.clone()).to_rgb8();
                let file = std::fs::File::create(&out_path).map_err(|e| e.to_string())?;
                let mut w = std::io::BufWriter::new(file);
                let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut w, quality);
                enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ColorType::Rgb8)
                    .map_err(|e| e.to_string())?;
                Ok(())
            } else {
                rgba.save(&out_path).map_err(|e| e.to_string())
            }
        })();
        match res {
            Ok(()) => {
                let (w, h) = (rgba.width(), rgba.height());
                self.export.last_path = Some(out_path.clone());
                self.export.open = false;
                self.toast(
                    format!(
                        "Exported {w}×{h} to {} ({} ms)",
                        out_path.display(),
                        t0.elapsed().as_millis()
                    ),
                    ToastKind::Success,
                );
            }
            Err(e) => {
                self.export.last_path = None;
                self.toast(format!("Export failed: {e}"), ToastKind::Error);
            }
        }
    }

    // ------------------------------------------------------------
    // File browser
    // ------------------------------------------------------------

    pub fn fb_load(&mut self, dir: PathBuf) {
        // Release old thumbnail textures
        let old: Vec<TexId> = self.fb.entries.iter().filter_map(|e| e.thumb).collect();
        for t in old {
            self.renderer.destroy_texture(t);
        }
        self.fb.entries.clear();
        self.fb.error = None;
        self.fb.truncated = false;
        self.fb.scroll = 0.0;
        self.fb.grid_scroll = 0.0;
        self.fb.search.clear();
        match std::fs::read_dir(&dir) {
            Ok(rd) => {
                const EXTS: [&str; 9] = ["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff", "ico"];
                let mut dirs: Vec<FbEntry> = Vec::new();
                let mut files: Vec<FbEntry> = Vec::new();
                for ent in rd.flatten() {
                    let name = ent.file_name().to_string_lossy().to_string();
                    if name.starts_with('.') {
                        continue;
                    }
                    let path = ent.path();
                    let meta = match ent.metadata() {
                        Ok(m) => m,
                        Err(_) => continue,
                    };
                    if meta.is_dir() {
                        dirs.push(FbEntry {
                            name,
                            path,
                            is_dir: true,
                            is_image: false,
                            size: 0,
                            thumb: None,
                            thumb_size: None,
                            thumb_tried: true,
                        });
                    } else if meta.is_file() {
                        let ext = path
                            .extension()
                            .and_then(|e| e.to_str())
                            .map(|s| s.to_ascii_lowercase())
                            .unwrap_or_default();
                        if EXTS.contains(&ext.as_str()) {
                            files.push(FbEntry {
                                name,
                                path,
                                is_dir: false,
                                is_image: true,
                                size: meta.len(),
                                thumb: None,
                                thumb_size: None,
                                thumb_tried: false,
                            });
                        }
                    }
                }
                dirs.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                files.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                let mut all = dirs;
                all.extend(files);
                if all.len() > 300 {
                    all.truncate(300);
                    self.fb.truncated = true;
                }
                self.fb.entries = all;
                self.fb.dir = dir.canonicalize().unwrap_or(dir);
                self.fb.path_edit = self.fb.dir.display().to_string();
            }
            Err(e) => {
                self.fb.error = Some(format!("Cannot open folder: {e}"));
                self.fb.path_edit = dir.display().to_string();
            }
        }
    }

    pub fn fb_up(&mut self) {
        if let Some(parent) = self.fb.dir.parent() {
            let p = parent.to_path_buf();
            self.fb_load(p);
        }
    }

    /// Load up to `budget` pending thumbnails for the current folder.
    pub fn fb_process_thumbs(&mut self, budget: usize) {
        let mut done = 0;
        let mut i = 0;
        while i < self.fb.entries.len() && done < budget {
            if self.fb.entries[i].is_image && !self.fb.entries[i].thumb_tried {
                self.fb.entries[i].thumb_tried = true;
                let path = self.fb.entries[i].path.clone();
                let slot = match self.fb.entries[i].thumb {
                    Some(t) => t,
                    None => {
                        let t = self.renderer.create_texture_slot();
                        self.fb.entries[i].thumb = Some(t);
                        t
                    }
                };
                if let Ok(img) = image::open(&path) {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    if w > 0 && h > 0 {
                        let th = image::imageops::thumbnail(&rgba, 200, 150);
                        let (tw, thh) = th.dimensions();
                        self.renderer.upload_rgba(slot, tw, thh, th.as_raw());
                        self.fb.entries[i].thumb_size = Some((tw, thh));
                    }
                }
                done += 1;
            }
            i += 1;
        }
    }

    /// Select a file from the browser: navigate into folders or open images.
    pub fn fb_activate(&mut self, index: usize) {
        let Some(e) = self.fb.entries.get(index) else {
            return;
        };
        if e.is_dir {
            let p = e.path.clone();
            self.fb_load(p);
            return;
        }
        if !e.is_image {
            return;
        }
        let path = e.path.clone();
        if self.pick_mode == PickMode::DoubleExposure {
            self.pick_second_image(&path);
        } else if self.open_image_path(&path) {
            // opened into Editor
        }
    }

    pub fn pick_second_image(&mut self, path: &Path) {
        match image::open(path) {
            Ok(d) => {
                let rgba = Arc::new(d.to_rgba8());
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("image")
                    .to_string();
                let mut applied = false;
                if let Some(sess) = &mut self.session {
                    if let session::SessionKind::DoubleExposure { img, name: n, .. } = &mut sess.kind {
                        *img = Some(rgba);
                        *n = name;
                        applied = true;
                    }
                }
                self.pick_mode = PickMode::None;
                self.screen = Screen::Editor;
                if applied {
                    self.refresh_preview();
                }
            }
            Err(e) => {
                self.toast(format!("Could not open image: {e}"), ToastKind::Error);
            }
        }
    }

    /// Request picking a second image for Double Exposure: show the browser.
    pub fn begin_pick_second(&mut self) {
        self.pick_mode = PickMode::DoubleExposure;
        self.fb_return = Screen::Editor;
        self.screen = Screen::Open;
        if self.fb.entries.is_empty() {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
            self.fb_load(pick_start_dir(&home));
        }
    }
}

// ============================================================
// Free helpers
// ============================================================

fn build_preview_base(img: &RgbaImage, max_dim: u32) -> RgbaImage {
    let (w, h) = img.dimensions();
    let m = w.max(h);
    if m <= max_dim {
        return img.clone();
    }
    let s = max_dim as f32 / m as f32;
    let nw = ((w as f32 * s).round() as u32).max(1);
    let nh = ((h as f32 * s).round() as u32).max(1);
    image::imageops::resize(img, nw, nh, image::imageops::FilterType::Triangle)
}

fn default_export_name(base_name: &str) -> String {
    let stem = Path::new(base_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("image");
    let stem: String = stem
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' })
        .collect();
    format!("{}_openseed", stem.trim())
}

fn sanitize_filename(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| if c == '/' || c == '\\' || c == '\0' || c == ':' { '_' } else { c })
        .collect::<String>()
        .trim_matches('.')
        .to_string()
}

fn pick_start_dir(home: &str) -> PathBuf {
    let h = PathBuf::from(home);
    for c in [
        h.join("Pictures"),
        h.join("DCIM/Camera"),
        h.join("Downloads"),
        h.join("Download"),
        h.join("storage/shared/Pictures"),
        h.clone(),
    ] {
        if c.is_dir() {
            return c;
        }
    }
    h
}
