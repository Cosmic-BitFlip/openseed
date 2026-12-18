//! Per-tool draft editing sessions.
//!
//! Opening a tool creates a `ToolSession` holding the draft parameters. The
//! draft is replayed on top of the committed `EditStep` stack for live
//! preview; pressing ✓ converts it to committed `EditStep`s, pressing ✕
//! simply drops the session.

use crate::filters::*;
use crate::steps::*;
use crate::theme::Tool;
use image::RgbaImage;
use std::sync::Arc;

pub const TEXT_COLORS: [(&str, [u8; 3]); 6] = [
    ("White", [255, 255, 255]),
    ("Black", [14, 14, 16]),
    ("Green", [140, 233, 154]),
    ("Red", [240, 82, 82]),
    ("Blue", [84, 160, 255]),
    ("Gold", [255, 193, 64]),
];

pub const FRAME_COLORS: [(&str, [u8; 3]); 5] = [
    ("White", [245, 245, 247]),
    ("Black", [10, 10, 12]),
    ("Green", [140, 233, 154]),
    ("Graphite", [70, 70, 78]),
    ("Cream", [236, 224, 200]),
];

pub const GRUNGE_STYLES: [&str; 5] = ["Grit", "Rust", "Dust", "Ink", "Ash"];
pub const GRAIN_FILM_STYLES: [&str; 6] = [
    "B&W Classic",
    "Sepia",
    "Kodak Gold",
    "Fuji",
    "Portrait",
    "High Contrast",
];
pub const RETROLUX_STYLES: [&str; 4] = ["Orange", "Red", "Gold", "Teal"];
pub const VINTAGE_STYLES: [&str; 7] = [
    "Kodak Gold",
    "Fuji",
    "B&W",
    "Portra",
    "Agfa",
    "Lomo",
    "Cross Process",
];
pub const FLARE_STYLES: [&str; 4] = ["Warm", "Cool", "Golden", "Violet"];
pub const BLUR_SHAPES: [&str; 3] = ["Radial", "Linear", "Oval"];
pub const BLEND_MODES: [&str; 5] = ["Screen", "Multiply", "Overlay", "Lighten", "Add"];
pub const CROP_ASPECTS: [&str; 6] = ["Free", "Original", "1:1", "4:3", "3:2", "16:9"];
pub const TUNE_PARAMS: [&str; 7] = [
    "Brightness",
    "Contrast",
    "Saturation",
    "Ambiance",
    "Highlights",
    "Shadows",
    "Warmth",
];
pub const BW_PARAMS: [&str; 5] = ["Contrast", "Red Mix", "Green Mix", "Blue Mix", "Tint"];
pub const SELECTIVE_PARAMS: [&str; 5] =
    ["Brightness", "Contrast", "Saturation", "Structure", "Radius"];
pub const BRUSH_PARAMS: [&str; 3] = ["Exposure", "Saturation", "Temperature"];

/// The full state of an active tool draft.
pub enum SessionKind {
    Tune {
        p: TuneParams,
        sel: usize,
    },
    Detail {
        p: DetailParams,
    },
    Curves {
        ch: usize,
        curves: [Vec<[f32; 2]>; 4],
        drag: Option<usize>,
    },
    WhiteBalance {
        p: WhiteBalanceParams,
    },
    Crop {
        rect: [f32; 4],
        turns: i32,
        flip_h: bool,
        flip_v: bool,
        straighten: f32,
        aspect: usize,
        drag: Option<u8>,
    },
    Rotate {
        turns: i32,
        flip_h: bool,
        flip_v: bool,
        straighten: f32,
    },
    Expand {
        /// Percent added to each side (0..=40)
        amount: f32,
    },
    LensBlur {
        strength: f32,
        transition: f32,
        shape: usize,
    },
    Vignette {
        p: VignetteParams,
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
    Grunge {
        style: usize,
        strength: f32,
    },
    GrainyFilm {
        style: usize,
        grain: f32,
    },
    Bw {
        p: BlackWhiteParams,
        sel: usize,
    },
    Noir {
        contrast: f32,
        grain: f32,
        vignette: f32,
    },
    Retrolux {
        style: usize,
        intensity: f32,
    },
    Vintage {
        style: usize,
        intensity: f32,
    },
    LensFlare {
        style: usize,
        strength: f32,
        x: f32,
        y: f32,
    },
    Selective {
        points: Vec<ControlPoint>,
        sel: usize,
        param: usize,
        drag: Option<usize>,
    },
    Healing {
        strokes: Vec<Stroke>,
        /// Brush radius in screen pixels
        radius: f32,
        painting: bool,
        last: Option<(f32, f32)>,
    },
    Brush {
        strokes: Vec<Stroke>,
        p: BrushParams,
        sel: usize,
        radius: f32,
        painting: bool,
        last: Option<(f32, f32)>,
    },
    DoubleExposure {
        img: Option<Arc<RgbaImage>>,
        name: String,
        opacity: f32,
        mode: usize,
    },
    Text {
        p: TextParams,
        color: usize,
        dragging: bool,
    },
    Frames {
        p: FrameParams,
        color: usize,
    },
    Portrait {
        smooth: f32,
        glow: f32,
        warmth: f32,
    },
    Look {
        look: Look,
        strength: f32,
    },
}

pub struct ToolSession {
    pub kind: SessionKind,
    /// Two horizontal scroll offsets for chip rows.
    pub scroll: [f32; 2],
}

fn identity_curve() -> Vec<[f32; 2]> {
    vec![[0.0, 0.0], [0.25, 0.25], [0.5, 0.5], [0.75, 0.75], [1.0, 1.0]]
}

impl ToolSession {
    pub fn new(tool: Tool) -> Self {
        let kind = match tool {
            Tool::TuneImage => SessionKind::Tune { p: TuneParams::default(), sel: 0 },
            Tool::Detail => SessionKind::Detail { p: DetailParams::default() },
            Tool::Curves => SessionKind::Curves {
                ch: 0,
                curves: [
                    identity_curve(),
                    identity_curve(),
                    identity_curve(),
                    identity_curve(),
                ],
                drag: None,
            },
            Tool::WhiteBalance => SessionKind::WhiteBalance { p: WhiteBalanceParams::default() },
            Tool::Crop => SessionKind::Crop {
                rect: [0.0, 0.0, 1.0, 1.0],
                turns: 0,
                flip_h: false,
                flip_v: false,
                straighten: 0.0,
                aspect: 1,
                drag: None,
            },
            Tool::Rotate => SessionKind::Rotate { turns: 0, flip_h: false, flip_v: false, straighten: 0.0 },
            Tool::Expand => SessionKind::Expand { amount: 8.0 },
            Tool::LensBlur => SessionKind::LensBlur { strength: 45.0, transition: 50.0, shape: 0 },
            Tool::Vignette => SessionKind::Vignette {
                p: VignetteParams { amount: -40.0, size: 50.0 },
            },
            Tool::HdrScape => SessionKind::Hdr { strength: 40.0 },
            Tool::GlamourGlow => SessionKind::Glow { glow: 40.0, warmth: 0.0 },
            Tool::Drama => SessionKind::Drama { texture: 50.0, brightness: 0.0, saturation: 0.0 },
            Tool::Grunge => SessionKind::Grunge { style: 0, strength: 50.0 },
            Tool::GrainyFilm => SessionKind::GrainyFilm { style: 0, grain: 40.0 },
            Tool::BlackAndWhite => SessionKind::Bw { p: BlackWhiteParams::default(), sel: 0 },
            Tool::Noir => SessionKind::Noir { contrast: 50.0, grain: 30.0, vignette: 20.0 },
            Tool::Retrolux => SessionKind::Retrolux { style: 0, intensity: 60.0 },
            Tool::Vintage => SessionKind::Vintage { style: 0, intensity: 60.0 },
            Tool::LensFlare => SessionKind::LensFlare { style: 0, strength: 60.0, x: 0.78, y: 0.22 },
            Tool::Selective => SessionKind::Selective {
                points: vec![ControlPoint {
                    x: 0.5,
                    y: 0.5,
                    radius: 0.25,
                    brightness: 15.0,
                    contrast: 0.0,
                    saturation: 0.0,
                    structure: 0.0,
                }],
                sel: 0,
                param: 0,
                drag: None,
            },
            Tool::Healing => SessionKind::Healing {
                strokes: Vec::new(),
                radius: 24.0,
                painting: false,
                last: None,
            },
            Tool::Brush => SessionKind::Brush {
                strokes: Vec::new(),
                p: BrushParams { brightness: 20.0, saturation: 0.0, temperature: 0.0 },
                sel: 0,
                radius: 34.0,
                painting: false,
                last: None,
            },
            Tool::DoubleExposure => SessionKind::DoubleExposure {
                img: None,
                name: String::new(),
                opacity: 65.0,
                mode: 0,
            },
            Tool::Text => SessionKind::Text { p: TextParams::default(), color: 0, dragging: false },
            Tool::Frames => SessionKind::Frames {
                p: FrameParams { thickness: 0.04, color: FRAME_COLORS[0].1, style: 0 },
                color: 0,
            },
            Tool::Portrait => SessionKind::Portrait { smooth: 35.0, glow: 20.0, warmth: 0.0 },
        };
        ToolSession { kind, scroll: [0.0, 0.0] }
    }

    pub fn tool(&self) -> Tool {
        match self.kind {
            SessionKind::Tune { .. } => Tool::TuneImage,
            SessionKind::Detail { .. } => Tool::Detail,
            SessionKind::Curves { .. } => Tool::Curves,
            SessionKind::WhiteBalance { .. } => Tool::WhiteBalance,
            SessionKind::Crop { .. } => Tool::Crop,
            SessionKind::Rotate { .. } => Tool::Rotate,
            SessionKind::Expand { .. } => Tool::Expand,
            SessionKind::LensBlur { .. } => Tool::LensBlur,
            SessionKind::Vignette { .. } => Tool::Vignette,
            SessionKind::Hdr { .. } => Tool::HdrScape,
            SessionKind::Glow { .. } => Tool::GlamourGlow,
            SessionKind::Drama { .. } => Tool::Drama,
            SessionKind::Grunge { .. } => Tool::Grunge,
            SessionKind::GrainyFilm { .. } => Tool::GrainyFilm,
            SessionKind::Bw { .. } => Tool::BlackAndWhite,
            SessionKind::Noir { .. } => Tool::Noir,
            SessionKind::Retrolux { .. } => Tool::Retrolux,
            SessionKind::Vintage { .. } => Tool::Vintage,
            SessionKind::LensFlare { .. } => Tool::LensFlare,
            SessionKind::Selective { .. } => Tool::Selective,
            SessionKind::Healing { .. } => Tool::Healing,
            SessionKind::Brush { .. } => Tool::Brush,
            SessionKind::DoubleExposure { .. } => Tool::DoubleExposure,
            SessionKind::Text { .. } => Tool::Text,
            SessionKind::Frames { .. } => Tool::Frames,
            SessionKind::Portrait { .. } => Tool::Portrait,
            SessionKind::Look { .. } => Tool::TuneImage, // replaced by panel title
        }
    }

    pub fn title(&self) -> &'static str {
        match &self.kind {
            SessionKind::Look { .. } => "Looks",
            _ => self.tool().name(),
        }
    }

    /// Steps used for live preview (crop shows the full transformed image so
    /// the crop overlay can be drawn on top of it).
    pub fn preview_steps(&self) -> Vec<EditStep> {
        match &self.kind {
            SessionKind::Crop { turns, flip_h, flip_v, straighten, .. } => {
                vec![EditStep::Crop {
                    rect: [0.0, 0.0, 1.0, 1.0],
                    quarter_turns: *turns,
                    flip_h: *flip_h,
                    flip_v: *flip_v,
                    straighten: *straighten,
                }]
            }
            SessionKind::DoubleExposure { img: None, .. } => Vec::new(),
            SessionKind::DoubleExposure { img: Some(img), opacity, mode, .. } => {
                vec![EditStep::DoubleExposure { img: img.clone(), opacity: *opacity, mode: *mode }]
            }
            _ => self.commit_steps(),
        }
    }

    /// Steps produced when the user confirms the tool. Empty when the draft
    /// is an identity (nothing to commit).
    pub fn commit_steps(&self) -> Vec<EditStep> {
        match &self.kind {
            SessionKind::Tune { p, .. } => {
                if p.is_identity() {
                    vec![]
                } else {
                    vec![EditStep::Tune(*p)]
                }
            }
            SessionKind::Detail { p } => {
                if p.structure.abs() < 0.01 && p.sharpening.abs() < 0.01 {
                    vec![]
                } else {
                    vec![EditStep::Detail(*p)]
                }
            }
            SessionKind::Curves { curves, .. } => {
                let mut out = Vec::new();
                for (ch, pts) in curves.iter().enumerate() {
                    let is_ident = pts.iter().all(|p| (p[0] - p[1]).abs() < 0.004);
                    if !is_ident {
                        let mut sorted = pts.clone();
                        sorted.sort_by(|a, b| a[0].partial_cmp(&b[0]).unwrap_or(std::cmp::Ordering::Equal));
                        out.push(EditStep::Curves(CurvesSpec { channel: ch, points: sorted }));
                    }
                }
                out
            }
            SessionKind::WhiteBalance { p } => {
                if p.temperature.abs() < 0.01 && p.tint.abs() < 0.01 {
                    vec![]
                } else {
                    vec![EditStep::WhiteBalance(*p)]
                }
            }
            SessionKind::Crop { rect, turns, flip_h, flip_v, straighten, .. } => {
                let untouched = (rect[0]).abs() < 1e-4
                    && (rect[1]).abs() < 1e-4
                    && (rect[2] - 1.0).abs() < 1e-4
                    && (rect[3] - 1.0).abs() < 1e-4
                    && turns.rem_euclid(4) == 0
                    && !*flip_h
                    && !*flip_v
                    && straighten.abs() < 0.01;
                if untouched {
                    vec![]
                } else {
                    vec![EditStep::Crop {
                        rect: *rect,
                        quarter_turns: *turns,
                        flip_h: *flip_h,
                        flip_v: *flip_v,
                        straighten: *straighten,
                    }]
                }
            }
            SessionKind::Rotate { turns, flip_h, flip_v, straighten } => {
                if turns.rem_euclid(4) == 0 && !*flip_h && !*flip_v && straighten.abs() < 0.01 {
                    vec![]
                } else {
                    vec![EditStep::Crop {
                        rect: [0.0, 0.0, 1.0, 1.0],
                        quarter_turns: *turns,
                        flip_h: *flip_h,
                        flip_v: *flip_v,
                        straighten: *straighten,
                    }]
                }
            }
            SessionKind::Expand { amount } => {
                if *amount < 0.05 {
                    vec![]
                } else {
                    let a = (amount / 100.0).clamp(0.0, 0.5);
                    vec![EditStep::Expand { left: a, right: a, top: a, bottom: a }]
                }
            }
            SessionKind::LensBlur { strength, transition, shape } => {
                if *strength <= 0.5 {
                    vec![]
                } else {
                    vec![EditStep::LensBlur {
                        strength: *strength,
                        transition: *transition,
                        shape: *shape,
                    }]
                }
            }
            SessionKind::Vignette { p } => {
                if p.amount.abs() < 0.01 {
                    vec![]
                } else {
                    vec![EditStep::Vignette(*p)]
                }
            }
            SessionKind::Hdr { strength } => vec![EditStep::Hdr { strength: *strength }],
            SessionKind::Glow { glow, warmth } => {
                vec![EditStep::Glow { glow: *glow, warmth: *warmth }]
            }
            SessionKind::Drama { texture, brightness, saturation } => {
                vec![EditStep::Drama {
                    texture: *texture,
                    brightness: *brightness,
                    saturation: *saturation,
                }]
            }
            SessionKind::Grunge { style, strength } => {
                vec![EditStep::Grunge { style: *style, strength: *strength }]
            }
            SessionKind::GrainyFilm { style, grain } => {
                vec![EditStep::GrainyFilm { grain: *grain, style: *style }]
            }
            SessionKind::Bw { p, .. } => vec![EditStep::BlackWhite { params: *p }],
            SessionKind::Noir { contrast, grain, vignette } => {
                vec![EditStep::Noir { contrast: *contrast, grain: *grain, vignette: *vignette }]
            }
            SessionKind::Retrolux { style, intensity } => {
                vec![EditStep::Retrolux { style: *style, intensity: *intensity }]
            }
            SessionKind::Vintage { style, intensity } => {
                vec![EditStep::Vintage { style: *style, intensity: *intensity }]
            }
            SessionKind::LensFlare { style, strength, x, y } => {
                vec![EditStep::LensFlare { style: *style, strength: *strength, x: *x, y: *y }]
            }
            SessionKind::Selective { points, .. } => {
                if points.is_empty() {
                    vec![]
                } else {
                    vec![EditStep::Selective(SelectiveParams { points: points.clone() })]
                }
            }
            SessionKind::Healing { strokes, .. } => {
                if strokes.is_empty() {
                    vec![]
                } else {
                    vec![EditStep::Healing { strokes: strokes.clone() }]
                }
            }
            SessionKind::Brush { strokes, p, .. } => {
                if strokes.is_empty() {
                    vec![]
                } else {
                    vec![EditStep::Brush { strokes: strokes.clone(), params: *p }]
                }
            }
            SessionKind::DoubleExposure { img: Some(img), opacity, mode, .. } => {
                vec![EditStep::DoubleExposure { img: img.clone(), opacity: *opacity, mode: *mode }]
            }
            SessionKind::DoubleExposure { img: None, .. } => vec![],
            SessionKind::Text { p, .. } => {
                if p.text.trim().is_empty() {
                    vec![]
                } else {
                    vec![EditStep::Text(p.clone())]
                }
            }
            SessionKind::Frames { p, .. } => vec![EditStep::Frames(p.clone())],
            SessionKind::Portrait { smooth, glow, warmth } => {
                vec![EditStep::Portrait { smooth: *smooth, glow: *glow, warmth: *warmth }]
            }
            SessionKind::Look { look, strength } => {
                vec![EditStep::Look { look: *look, strength: *strength }]
            }
        }
    }

    pub fn has_steps(&self) -> bool {
        !self.commit_steps().is_empty()
    }
}
