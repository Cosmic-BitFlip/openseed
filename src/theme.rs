//! Noctil Dark OLED theme for Snapseed Rust
//!
//! A dark, OLED-optimized theme inspired by Noctalia-style design:
//! deep blacks, light-green accent, subtle dividers.

use rgb::RGB8;

/// Light green accent used across the whole UI.
pub const ACCENT: RGB8 = RGB8 { r: 140, g: 233, b: 154 };
/// Pressed / dimmed variant of the accent.
pub const ACCENT_DIM: RGB8 = RGB8 { r: 84, g: 150, b: 98 };
/// Text / icon color drawn on top of a filled accent surface.
pub const ON_ACCENT: RGB8 = RGB8 { r: 6, g: 20, b: 10 };

/// Core theme colors - Noctil Dark OLED
pub struct NoctilTheme {
    /// Pure OLED black background
    pub bg: RGB8,
    /// Slightly lifted surface (panels, toolbars)
    pub surface: RGB8,
    /// Elevated surface (popovers, dialogs)
    pub surface_elevated: RGB8,
    /// Primary accent (light green, tuned for OLED)
    pub accent: RGB8,
    /// Accent dimmed (pressed states)
    pub accent_dim: RGB8,
    /// Primary text
    pub text: RGB8,
    /// Secondary text (labels, hints)
    pub text_secondary: RGB8,
    /// Disabled text
    pub text_disabled: RGB8,
    /// Divider lines
    pub divider: RGB8,
    /// Success (save confirmations)
    pub success: RGB8,
    /// Warning
    pub warning: RGB8,
    /// Error/destructive
    pub error: RGB8,
    /// Brush/mask overlay tint
    pub mask_tint: RGB8,
    /// Selection highlight
    pub selection: RGB8,
    /// Shadow color for floating panels
    pub shadow: RGB8,
}

impl NoctilTheme {
    /// OLED-optimized dark theme - true blacks save power on OLED panels
    pub const OLED: Self = NoctilTheme {
        bg: RGB8 { r: 0, g: 0, b: 0 },
        surface: RGB8 { r: 10, g: 10, b: 12 },
        surface_elevated: RGB8 { r: 18, g: 18, b: 21 },
        accent: ACCENT,
        accent_dim: ACCENT_DIM,
        text: RGB8 { r: 245, g: 245, b: 247 },
        text_secondary: RGB8 { r: 150, g: 150, b: 156 },
        text_disabled: RGB8 { r: 82, g: 82, b: 88 },
        divider: RGB8 { r: 34, g: 34, b: 38 },
        success: RGB8 { r: 52, g: 199, b: 89 },
        warning: RGB8 { r: 255, g: 193, b: 64 },
        error: RGB8 { r: 240, g: 82, b: 82 },
        mask_tint: RGB8 { r: 255, g: 60, b: 60 },
        selection: RGB8 { r: 84, g: 160, b: 255 },
        shadow: RGB8 { r: 0, g: 0, b: 0 },
    };

    /// Softer dark theme (non-OLED, less contrast)
    pub const DARK: Self = NoctilTheme {
        bg: RGB8 { r: 18, g: 18, b: 20 },
        surface: RGB8 { r: 26, g: 26, b: 29 },
        surface_elevated: RGB8 { r: 34, g: 34, b: 38 },
        accent: ACCENT,
        accent_dim: ACCENT_DIM,
        text: RGB8 { r: 240, g: 240, b: 242 },
        text_secondary: RGB8 { r: 148, g: 148, b: 154 },
        text_disabled: RGB8 { r: 88, g: 88, b: 94 },
        divider: RGB8 { r: 48, g: 48, b: 52 },
        success: RGB8 { r: 52, g: 199, b: 89 },
        warning: RGB8 { r: 255, g: 193, b: 64 },
        error: RGB8 { r: 240, g: 82, b: 82 },
        mask_tint: RGB8 { r: 255, g: 60, b: 60 },
        selection: RGB8 { r: 84, g: 160, b: 255 },
        shadow: RGB8 { r: 0, g: 0, b: 0 },
    };

    /// Convert to normalized wgpu color
    pub fn to_wgpu(&self, c: RGB8, alpha: f64) -> wgpu::Color {
        wgpu::Color {
            r: c.r as f64 / 255.0,
            g: c.g as f64 / 255.0,
            b: c.b as f64 / 255.0,
            a: alpha,
        }
    }

    /// Convert to linear-space wgpu color (for sRGB targets wgpu does conversion)
    pub fn to_wgpu_srgb(&self, c: RGB8, alpha: f64) -> wgpu::Color {
        // wgpu color attachments with *Srgb formats expect linear values
        let srgb_to_linear = |v: u8| -> f64 {
            let s = v as f64 / 255.0;
            if s <= 0.04045 {
                s / 12.92
            } else {
                ((s + 0.055) / 1.055).powf(2.4)
            }
        };
        wgpu::Color {
            r: srgb_to_linear(c.r),
            g: srgb_to_linear(c.g),
            b: srgb_to_linear(c.b),
            a: alpha,
        }
    }
}

/// Global theme instance (OLED by default)
pub static THEME: NoctilTheme = NoctilTheme::OLED;

/// UI metrics for the theme
pub struct Metrics {
    /// Height of the top bar
    pub top_bar_height: f32,
    /// Height of the bottom tool carousel
    pub tool_bar_height: f32,
    /// Height of the filter carousel
    pub filter_bar_height: f32,
    /// Standard icon button size
    pub icon_button: f32,
    /// Tool button size
    pub tool_button: f32,
    /// Corner radius for panels
    pub corner_radius: f32,
    /// Margin around content
    pub margin: f32,
    /// Divider thickness
    pub divider_width: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            top_bar_height: 56.0,
            tool_bar_height: 72.0,
            filter_bar_height: 96.0,
            icon_button: 40.0,
            tool_button: 56.0,
            corner_radius: 8.0,
            margin: 12.0,
            divider_width: 1.0,
        }
    }
}

/// Snapseed tool identifiers, mirroring the original app's tool set
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    /// Tune image (exposure, contrast, saturation, etc.)
    TuneImage,
    /// Detail (structure, sharpening)
    Detail,
    /// Curves (RGB tone curves)
    Curves,
    /// White balance
    WhiteBalance,
    /// Crop
    Crop,
    /// Rotate
    Rotate,
    /// Expand (generative fill-style)
    Expand,
    /// Lens blur (tilt-shift)
    LensBlur,
    /// Vignette
    Vignette,
    /// HDR Scape
    HdrScape,
    /// Glamour glow
    GlamourGlow,
    /// Drama (texture/contrast)
    Drama,
    /// Grunge
    Grunge,
    /// Grainy film
    GrainyFilm,
    /// Black & White
    BlackAndWhite,
    /// Noir (high-contrast B&W)
    Noir,
    /// Retrolux (light leaks)
    Retrolux,
    /// Vintage
    Vintage,
    /// Retrolux
    LensFlare,
    /// Selective (control points)
    Selective,
    /// Healing
    Healing,
    /// Brush
    Brush,
    /// Double exposure
    DoubleExposure,
    /// Text
    Text,
    /// Frames
    Frames,
    /// Face tune / portrait
    Portrait,
    Tonality,
    ColorMixer,
    Perspective,
    Bloom,
    Halation,
}

impl Tool {
    /// Display name (matching Snapseed naming)
    pub fn name(&self) -> &'static str {
        match self {
            Tool::TuneImage => "Tune Image",
            Tool::Detail => "Details",
            Tool::Curves => "Curves",
            Tool::WhiteBalance => "White Balance",
            Tool::Crop => "Crop",
            Tool::Rotate => "Rotate",
            Tool::Expand => "Expand",
            Tool::LensBlur => "Lens Blur",
            Tool::Vignette => "Vignette",
            Tool::HdrScape => "HDR Scape",
            Tool::GlamourGlow => "Glamour Glow",
            Tool::Drama => "Drama",
            Tool::Grunge => "Grunge",
            Tool::GrainyFilm => "Grainy Film",
            Tool::BlackAndWhite => "Black & White",
            Tool::Noir => "Noir",
            Tool::Retrolux => "Retrolux",
            Tool::Vintage => "Vintage",
            Tool::LensFlare => "Lens Flare",
            Tool::Selective => "Selective",
            Tool::Healing => "Healing",
            Tool::Brush => "Brush",
            Tool::DoubleExposure => "Double Exposure",
            Tool::Text => "Text",
            Tool::Frames => "Frames",
            Tool::Portrait => "Portrait",
            Tool::Tonality => "Tonality",
            Tool::ColorMixer => "Color Mixer",
            Tool::Perspective => "Perspective",
            Tool::Bloom => "Bloom",
            Tool::Halation => "Halation",
        }
    }

    /// Short icon identifier (for icon font / atlas lookup)
    pub fn icon(&self) -> &'static str {
        match self {
            Tool::TuneImage => "tune",
            Tool::Detail => "detail",
            Tool::Curves => "curves",
            Tool::WhiteBalance => "wb",
            Tool::Crop => "crop",
            Tool::Rotate => "rotate",
            Tool::Expand => "expand",
            Tool::LensBlur => "blur",
            Tool::Vignette => "vignette",
            Tool::HdrScape => "hdr",
            Tool::GlamourGlow => "glow",
            Tool::Drama => "drama",
            Tool::Grunge => "grunge",
            Tool::GrainyFilm => "grain",
            Tool::BlackAndWhite => "bw",
            Tool::Noir => "noir",
            Tool::Retrolux => "retrolux",
            Tool::Vintage => "vintage",
            Tool::LensFlare => "flare",
            Tool::Selective => "selective",
            Tool::Healing => "heal",
            Tool::Brush => "brush",
            Tool::DoubleExposure => "double",
            Tool::Text => "text",
            Tool::Frames => "frame",
            Tool::Portrait => "portrait",
            Tool::Tonality => "tonality",
            Tool::ColorMixer => "mixer",
            Tool::Perspective => "perspective",
            Tool::Bloom => "bloom",
            Tool::Halation => "halation",
        }
    }

    /// All tools in Snapseed's original grid order
    pub fn all() -> &'static [Tool] {
        &[
            Tool::TuneImage,
            Tool::Detail,
            Tool::Curves,
            Tool::WhiteBalance,
            Tool::Crop,
            Tool::Rotate,
            Tool::Expand,
            Tool::LensBlur,
            Tool::Vignette,
            Tool::HdrScape,
            Tool::GlamourGlow,
            Tool::Drama,
            Tool::Grunge,
            Tool::GrainyFilm,
            Tool::BlackAndWhite,
            Tool::Noir,
            Tool::Retrolux,
            Tool::Vintage,
            Tool::LensFlare,
            Tool::Selective,
            Tool::Healing,
            Tool::Brush,
            Tool::DoubleExposure,
            Tool::Text,
            Tool::Frames,
            Tool::Portrait,
            Tool::Tonality,
            Tool::ColorMixer,
            Tool::Perspective,
            Tool::Bloom,
            Tool::Halation,
        ]
    }

    /// Tools shown in the main "Tools" grid (most-used)
    pub fn primary() -> &'static [Tool] {
        &[
            Tool::TuneImage,
            Tool::Detail,
            Tool::Curves,
            Tool::WhiteBalance,
            Tool::Crop,
            Tool::Rotate,
            Tool::Vignette,
            Tool::Selective,
            Tool::Healing,
            Tool::Brush,
            Tool::Text,
            Tool::Frames,
        ]
    }
}
