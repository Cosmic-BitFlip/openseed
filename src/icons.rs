//! Vector icons drawn with UI primitives (no image assets needed).

use crate::theme::Tool;
use crate::ui::{Rect, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Back,
    Close,
    Check,
    Undo,
    Redo,
    Eye,
    Save,
    Settings,
    Camera,
    Image,
    Plus,
    Minus,
    Trash,
    RotateLeft,
    RotateRight,
    FlipH,
    FlipV,
    Shuffle,
    ChevronLeft,
    ChevronRight,
    Reset,
    Folder,
    File,
    Up,
    Home,
    Grid,
    Flash,
    Timer,
    // tools
    Tune,
    Detail,
    Curves,
    Wb,
    Crop,
    Rotate,
    Expand,
    Blur,
    Vignette,
    Hdr,
    Glow,
    Drama,
    Grunge,
    Grain,
    Bw,
    Noir,
    Retrolux,
    Vintage,
    Flare,
    Selective,
    Heal,
    Brush,
    Double,
    Text,
    Frame,
    Portrait,
    Tonality,
    Mixer,
    Perspective,
    Bloom,
    Halation,
    Layers,
}

pub fn tool_icon(t: Tool) -> Icon {
    match t {
        Tool::TuneImage => Icon::Tune,
        Tool::Detail => Icon::Detail,
        Tool::Curves => Icon::Curves,
        Tool::WhiteBalance => Icon::Wb,
        Tool::Crop => Icon::Crop,
        Tool::Rotate => Icon::Rotate,
        Tool::Expand => Icon::Expand,
        Tool::LensBlur => Icon::Blur,
        Tool::Vignette => Icon::Vignette,
        Tool::HdrScape => Icon::Hdr,
        Tool::GlamourGlow => Icon::Glow,
        Tool::Drama => Icon::Drama,
        Tool::Grunge => Icon::Grunge,
        Tool::GrainyFilm => Icon::Grain,
        Tool::BlackAndWhite => Icon::Bw,
        Tool::Noir => Icon::Noir,
        Tool::Retrolux => Icon::Retrolux,
        Tool::Vintage => Icon::Vintage,
        Tool::LensFlare => Icon::Flare,
        Tool::Selective => Icon::Selective,
        Tool::Healing => Icon::Heal,
        Tool::Brush => Icon::Brush,
        Tool::DoubleExposure => Icon::Double,
        Tool::Text => Icon::Text,
        Tool::Frames => Icon::Frame,
        Tool::Portrait => Icon::Portrait,
        Tool::Tonality => Icon::Tonality,
        Tool::ColorMixer => Icon::Mixer,
        Tool::Perspective => Icon::Perspective,
        Tool::Bloom => Icon::Bloom,
        Tool::Halation => Icon::Halation,
    }
}

struct Pen {
    cx: f32,
    cy: f32,
    s: f32,
    lw: f32,
    col: [f32; 4],
}

impl Pen {
    fn new(r: Rect, col: [f32; 4]) -> Self {
        let s = r.w.min(r.h) * 0.5;
        Pen { cx: r.cx(), cy: r.cy(), s, lw: (s * 0.19).max(1.4), col }
    }
    fn line(&self, ui: &mut Ui, a: (f32, f32), b: (f32, f32)) {
        ui.line(
            self.cx + a.0 * self.s,
            self.cy + a.1 * self.s,
            self.cx + b.0 * self.s,
            self.cy + b.1 * self.s,
            self.lw,
            self.col,
        );
    }
    fn poly(&self, ui: &mut Ui, pts: &[(f32, f32)]) {
        for w in pts.windows(2) {
            self.line(ui, w[0], w[1]);
        }
    }
    fn dot(&self, ui: &mut Ui, p: (f32, f32), r: f32) {
        ui.circle(self.cx + p.0 * self.s, self.cy + p.1 * self.s, r * self.s, self.col);
    }
    fn arc(&self, ui: &mut Ui, c: (f32, f32), radius: f32, a0: f32, a1: f32, steps: usize) {
        let mut prev: Option<(f32, f32)> = None;
        for i in 0..=steps {
            let t = i as f32 / steps as f32;
            let ang = (a0 + (a1 - a0) * t).to_radians();
            let p = (c.0 + radius * ang.cos(), c.1 + radius * ang.sin());
            if let Some(pr) = prev {
                self.line(ui, pr, p);
            }
            prev = Some(p);
        }
    }
    fn circle_outline(&self, ui: &mut Ui, c: (f32, f32), radius: f32) {
        self.arc(ui, c, radius, 0.0, 360.0, 24);
    }
    fn rect_outline(&self, ui: &mut Ui, x0: f32, y0: f32, x1: f32, y1: f32) {
        self.poly(ui, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1), (x0, y0)]);
    }
    fn arrow_head(&self, ui: &mut Ui, tip: (f32, f32), dir: f32, size: f32) {
        // dir in degrees, pointing toward tip
        let a1 = (dir + 150.0).to_radians();
        let a2 = (dir - 150.0).to_radians();
        let p1 = (tip.0 + size * a1.cos(), tip.1 + size * a1.sin());
        let p2 = (tip.0 + size * a2.cos(), tip.1 + size * a2.sin());
        self.poly(ui, &[p1, tip, p2]);
    }
}

pub fn draw(ui: &mut Ui, icon: Icon, r: Rect, col: [f32; 4]) {
    let p = Pen::new(r, col);
    match icon {
        Icon::Back => {
            p.poly(ui, &[(0.35, 0.0), (-0.35, 0.0)]);
            p.poly(ui, &[(-0.05, -0.42), (-0.45, 0.0), (-0.05, 0.42)]);
        }
        Icon::Close => {
            p.line(ui, (-0.45, -0.45), (0.45, 0.45));
            p.line(ui, (-0.45, 0.45), (0.45, -0.45));
        }
        Icon::Check => {
            p.line(ui, (-0.55, 0.05), (-0.15, 0.45));
            p.line(ui, (-0.15, 0.45), (0.6, -0.45));
        }
        Icon::Undo => {
            p.poly(ui, &[(0.55, 0.45), (0.55, 0.05), (0.25, -0.3), (-0.3, -0.35)]);
            p.poly(ui, &[(-0.02, -0.65), (-0.42, -0.35), (-0.05, -0.05)]);
        }
        Icon::Redo => {
            p.poly(ui, &[(-0.55, 0.45), (-0.55, 0.05), (-0.25, -0.3), (0.3, -0.35)]);
            p.poly(ui, &[(0.02, -0.65), (0.42, -0.35), (0.05, -0.05)]);
        }
        Icon::Eye => {
            p.poly(
                ui,
                &[
                    (-0.9, 0.0),
                    (-0.55, -0.38),
                    (0.0, -0.52),
                    (0.55, -0.38),
                    (0.9, 0.0),
                    (0.55, 0.38),
                    (0.0, 0.52),
                    (-0.55, 0.38),
                    (-0.9, 0.0),
                ],
            );
            p.dot(ui, (0.0, 0.0), 0.24);
        }
        Icon::Save => {
            p.line(ui, (0.0, -0.7), (0.0, 0.1));
            p.poly(ui, &[(-0.35, -0.18), (0.0, 0.12), (0.35, -0.18)]);
            p.poly(ui, &[(-0.75, 0.2), (-0.75, 0.6), (0.75, 0.6), (0.75, 0.2)]);
        }
        Icon::Settings => {
            for (yy, kx) in [(-0.48f32, -0.25f32), (0.0, 0.3), (0.48, -0.05)] {
                p.line(ui, (-0.7, yy), (0.7, yy));
                p.dot(ui, (kx, yy), 0.19);
            }
        }
        Icon::Camera => {
            p.rect_outline(ui, -0.75, -0.35, 0.75, 0.6);
            p.poly(ui, &[(-0.3, -0.35), (-0.2, -0.62), (0.2, -0.62), (0.3, -0.35)]);
            p.circle_outline(ui, (0.0, 0.12), 0.3);
            p.dot(ui, (0.0, 0.12), 0.12);
        }
        Icon::Image => {
            p.rect_outline(ui, -0.75, -0.65, 0.75, 0.65);
            p.poly(ui, &[(-0.65, 0.5), (-0.2, -0.1), (0.1, 0.3), (0.3, 0.1), (0.65, 0.5)]);
            p.dot(ui, (0.38, -0.32), 0.12);
        }
        Icon::Plus => {
            p.line(ui, (-0.55, 0.0), (0.55, 0.0));
            p.line(ui, (0.0, -0.55), (0.0, 0.55));
        }
        Icon::Minus => {
            p.line(ui, (-0.55, 0.0), (0.55, 0.0));
        }
        Icon::Trash => {
            p.line(ui, (-0.65, -0.4), (0.65, -0.4));
            p.poly(ui, &[(-0.25, -0.4), (-0.2, -0.62), (0.2, -0.62), (0.25, -0.4)]);
            p.poly(ui, &[(-0.48, -0.4), (-0.38, 0.62), (0.38, 0.62), (0.48, -0.4)]);
            p.line(ui, (-0.15, -0.15), (-0.12, 0.4));
            p.line(ui, (0.15, -0.15), (0.12, 0.4));
        }
        Icon::RotateLeft | Icon::Reset => {
            p.arc(ui, (0.0, 0.05), 0.55, -60.0, 220.0, 18);
            let tip = (0.5, -0.42);
            p.arrow_head(ui, tip, 160.0, 0.34);
        }
        Icon::RotateRight => {
            p.arc(ui, (0.0, 0.05), 0.55, 240.0, 520.0, 18);
            let tip = (-0.5, -0.42);
            p.arrow_head(ui, tip, 20.0, 0.34);
        }
        Icon::FlipH => {
            p.line(ui, (0.0, -0.7), (0.0, -0.3));
            p.line(ui, (0.0, -0.12), (0.0, 0.12));
            p.line(ui, (0.0, 0.3), (0.0, 0.7));
            p.poly(ui, &[(-0.25, 0.55), (-0.25, -0.55), (-0.72, 0.35), (-0.25, 0.55)]);
            p.poly(ui, &[(0.25, 0.55), (0.25, -0.55), (0.72, 0.35), (0.25, 0.55)]);
        }
        Icon::FlipV => {
            p.line(ui, (-0.7, 0.0), (-0.3, 0.0));
            p.line(ui, (-0.12, 0.0), (0.12, 0.0));
            p.line(ui, (0.3, 0.0), (0.7, 0.0));
            p.poly(ui, &[(0.55, -0.25), (-0.55, -0.25), (0.35, -0.72), (0.55, -0.25)]);
            p.poly(ui, &[(0.55, 0.25), (-0.55, 0.25), (0.35, 0.72), (0.55, 0.25)]);
        }
        Icon::Shuffle => {
            p.poly(ui, &[(-0.7, -0.4), (-0.2, -0.4), (0.25, 0.35), (0.65, 0.35)]);
            p.poly(ui, &[(0.42, 0.1), (0.72, 0.35), (0.42, 0.6)]);
            p.poly(ui, &[(-0.7, 0.4), (-0.2, 0.4), (0.05, 0.0)]);
            p.poly(ui, &[(-0.2, -0.4), (0.05, 0.0), (0.25, -0.35), (0.65, -0.35)]);
            p.poly(ui, &[(0.42, -0.6), (0.72, -0.35), (0.42, -0.1)]);
        }
        Icon::ChevronLeft => {
            p.poly(ui, &[(0.2, -0.5), (-0.3, 0.0), (0.2, 0.5)]);
        }
        Icon::ChevronRight => {
            p.poly(ui, &[(-0.2, -0.5), (0.3, 0.0), (-0.2, 0.5)]);
        }
        Icon::Folder => {
            p.poly(
                ui,
                &[
                    (-0.75, -0.5),
                    (-0.2, -0.5),
                    (-0.02, -0.3),
                    (0.75, -0.3),
                    (0.75, 0.55),
                    (-0.75, 0.55),
                    (-0.75, -0.5),
                ],
            );
        }
        Icon::File => {
            p.poly(
                ui,
                &[
                    (-0.5, -0.7),
                    (0.15, -0.7),
                    (0.5, -0.35),
                    (0.5, 0.7),
                    (-0.5, 0.7),
                    (-0.5, -0.7),
                ],
            );
            p.poly(ui, &[(0.15, -0.7), (0.15, -0.35), (0.5, -0.35)]);
        }
        Icon::Up => {
            p.line(ui, (0.0, 0.5), (0.0, -0.5));
            p.poly(ui, &[(-0.4, -0.1), (0.0, -0.52), (0.4, -0.1)]);
        }
        Icon::Home => {
            p.poly(ui, &[(-0.62, 0.02), (0.0, -0.6), (0.62, 0.02)]);
            p.poly(ui, &[(-0.45, -0.05), (-0.45, 0.55), (0.45, 0.55), (0.45, -0.05)]);
            p.poly(ui, &[(-0.14, 0.55), (-0.14, 0.18), (0.14, 0.18), (0.14, 0.55)]);
        }
        Icon::Grid => {
            p.line(ui, (-0.25, -0.65), (-0.25, 0.65));
            p.line(ui, (0.25, -0.65), (0.25, 0.65));
            p.line(ui, (-0.65, -0.25), (0.65, -0.25));
            p.line(ui, (-0.65, 0.25), (0.65, 0.25));
        }
        Icon::Flash => {
            p.poly(ui, &[(0.15, -0.72), (-0.4, 0.08), (0.0, 0.08), (-0.18, 0.72), (0.4, -0.12), (0.0, -0.12), (0.15, -0.72)]);
        }
        Icon::Timer => {
            p.circle_outline(ui, (0.0, 0.08), 0.52);
            p.line(ui, (0.0, 0.08), (0.0, -0.25));
            p.line(ui, (0.0, 0.08), (0.25, 0.2));
            p.line(ui, (-0.2, -0.68), (0.2, -0.68));
        }
        Icon::Tune => {
            for (yy, kx) in [(-0.48f32, 0.25f32), (0.0, -0.3), (0.48, 0.12)] {
                p.line(ui, (-0.7, yy), (0.7, yy));
                p.dot(ui, (kx, yy), 0.2);
            }
        }
        Icon::Detail => {
            p.circle_outline(ui, (-0.12, -0.12), 0.45);
            p.line(ui, (0.22, 0.22), (0.65, 0.65));
            p.line(ui, (-0.3, -0.12), (0.06, -0.12));
            p.line(ui, (-0.12, -0.3), (-0.12, 0.06));
        }
        Icon::Curves => {
            p.poly(ui, &[(-0.65, -0.65), (-0.65, 0.65), (0.65, 0.65)]);
            p.poly(ui, &[(-0.65, 0.55), (-0.35, 0.1), (0.05, -0.25), (0.65, -0.55)]);
        }
        Icon::Wb => {
            p.circle_outline(ui, (0.0, 0.0), 0.32);
            for i in 0..8 {
                let a = (i as f32) * 45.0_f32.to_radians();
                let (c, s) = (a.cos(), a.sin());
                p.line(ui, (c * 0.48, s * 0.48), (c * 0.7, s * 0.7));
            }
        }
        Icon::Crop => {
            p.poly(ui, &[(-0.55, -0.8), (-0.55, 0.55), (0.8, 0.55)]);
            p.poly(ui, &[(-0.8, -0.55), (0.55, -0.55), (0.55, 0.8)]);
        }
        Icon::Rotate => {
            p.arc(ui, (0.0, 0.05), 0.55, -60.0, 220.0, 18);
            p.arrow_head(ui, (0.5, -0.42), 160.0, 0.34);
        }
        Icon::Expand => {
            p.poly(ui, &[(-0.5, -0.2), (-0.5, -0.5), (-0.2, -0.5)]);
            p.poly(ui, &[(0.2, -0.5), (0.5, -0.5), (0.5, -0.2)]);
            p.poly(ui, &[(0.5, 0.2), (0.5, 0.5), (0.2, 0.5)]);
            p.poly(ui, &[(-0.2, 0.5), (-0.5, 0.5), (-0.5, 0.2)]);
            p.line(ui, (-0.22, -0.22), (0.22, 0.22));
            p.poly(ui, &[(0.05, 0.22), (0.22, 0.22), (0.22, 0.05)]);
            p.line(ui, (0.22, -0.22), (-0.22, 0.22));
            p.poly(ui, &[(-0.05, -0.22), (-0.22, -0.22), (-0.22, -0.05)]);
        }
        Icon::Blur => {
            p.dot(ui, (0.0, 0.0), 0.3);
            for i in 0..8 {
                let a = i as f32 * 45.0_f32.to_radians();
                p.dot(ui, (a.cos() * 0.6, a.sin() * 0.6), 0.09);
            }
        }
        Icon::Vignette => {
            p.rect_outline(ui, -0.72, -0.72, 0.72, 0.72);
            p.dot(ui, (0.0, 0.0), 0.38);
        }
        Icon::Hdr => {
            p.rect_outline(ui, -0.72, -0.55, 0.72, 0.6);
            p.dot(ui, (0.28, -0.18), 0.15);
            p.poly(ui, &[(-0.62, 0.48), (-0.18, -0.05), (0.1, 0.28), (0.28, 0.08), (0.62, 0.48)]);
        }
        Icon::Glow => {
            p.dot(ui, (0.0, 0.0), 0.28);
            for i in 0..8 {
                let a = (i as f32) * 45.0_f32.to_radians();
                let (c, s) = (a.cos(), a.sin());
                p.line(ui, (c * 0.45, s * 0.45), (c * 0.72, s * 0.72));
            }
        }
        Icon::Drama => {
            p.poly(ui, &[(0.15, -0.72), (-0.4, 0.08), (0.0, 0.08), (-0.18, 0.72), (0.4, -0.12), (0.0, -0.12), (0.15, -0.72)]);
        }
        Icon::Grunge => {
            for (x, y, r) in [
                (-0.35, -0.3, 0.2),
                (0.2, -0.42, 0.12),
                (0.42, 0.1, 0.22),
                (-0.1, 0.25, 0.28),
                (-0.5, 0.42, 0.11),
                (0.15, 0.55, 0.1),
                (0.0, -0.05, 0.09),
            ] {
                p.dot(ui, (x, y), r);
            }
        }
        Icon::Grain => {
            for gy in 0..4 {
                for gx in 0..4 {
                    let x = -0.55 + gx as f32 * 0.37;
                    let y = -0.55 + gy as f32 * 0.37;
                    let rr = 0.06 + ((gx * 7 + gy * 3) % 4) as f32 * 0.025;
                    p.dot(ui, (x, y), rr);
                }
            }
        }
        Icon::Bw => {
            p.circle_outline(ui, (0.0, 0.0), 0.6);
            p.dot(ui, (0.0, 0.0), 0.3);
        }
        Icon::Noir => {
            p.circle_outline(ui, (0.0, 0.0), 0.6);
            p.line(ui, (-0.4, -0.42), (0.42, 0.4));
        }
        Icon::Retrolux => {
            p.rect_outline(ui, -0.72, -0.5, 0.72, 0.5);
            for i in 0..4 {
                let x = -0.55 + i as f32 * 0.37;
                p.line(ui, (x - 0.08, -0.62), (x + 0.08, -0.62));
                p.line(ui, (x - 0.08, 0.62), (x + 0.08, 0.62));
            }
            p.dot(ui, (0.0, 0.0), 0.2);
        }
        Icon::Vintage => {
            p.circle_outline(ui, (0.0, 0.0), 0.58);
            p.circle_outline(ui, (0.0, 0.0), 0.34);
            p.dot(ui, (0.0, 0.0), 0.12);
        }
        Icon::Flare => {
            p.line(ui, (-0.65, 0.0), (0.65, 0.0));
            p.line(ui, (0.0, -0.65), (0.0, 0.65));
            p.line(ui, (-0.42, -0.42), (0.42, 0.42));
            p.line(ui, (-0.42, 0.42), (0.42, -0.42));
            p.dot(ui, (0.0, 0.0), 0.2);
        }
        Icon::Selective => {
            p.circle_outline(ui, (0.0, 0.0), 0.46);
            p.dot(ui, (0.0, 0.0), 0.16);
            p.line(ui, (0.0, -0.72), (0.0, -0.52));
            p.line(ui, (0.0, 0.52), (0.0, 0.72));
            p.line(ui, (-0.72, 0.0), (-0.52, 0.0));
            p.line(ui, (0.52, 0.0), (0.72, 0.0));
        }
        Icon::Heal => {
            p.circle_outline(ui, (0.0, 0.0), 0.62);
            p.line(ui, (-0.3, 0.0), (0.3, 0.0));
            p.line(ui, (0.0, -0.3), (0.0, 0.3));
        }
        Icon::Brush => {
            p.line(ui, (-0.5, 0.5), (0.2, -0.2));
            p.dot(ui, (0.42, -0.42), 0.2);
            p.dot(ui, (-0.5, 0.5), 0.15);
        }
        Icon::Double => {
            p.rect_outline(ui, -0.68, -0.58, 0.28, 0.38);
            p.circle_outline(ui, (0.18, 0.12), 0.45);
        }
        Icon::Text => {
            p.line(ui, (-0.55, -0.55), (0.55, -0.55));
            p.line(ui, (0.0, -0.55), (0.0, 0.6));
            p.line(ui, (-0.25, 0.6), (0.25, 0.6));
        }
        Icon::Frame => {
            p.rect_outline(ui, -0.72, -0.72, 0.72, 0.72);
            p.rect_outline(ui, -0.45, -0.45, 0.45, 0.45);
        }
        Icon::Tonality => {
            p.circle_outline(ui, (0.0, 0.0), 0.6);
            p.line(ui, (0.0, -0.6), (0.0, 0.6));
            p.line(ui, (0.12, -0.3), (0.45, -0.3));
            p.line(ui, (0.12, 0.0), (0.5, 0.0));
            p.line(ui, (0.12, 0.3), (0.45, 0.3));
        }
        Icon::Mixer => {
            p.circle_outline(ui, (-0.2, -0.16), 0.4);
            p.circle_outline(ui, (0.2, -0.16), 0.4);
            p.circle_outline(ui, (0.0, 0.24), 0.4);
        }
        Icon::Perspective => {
            p.poly(ui, &[(-0.35, -0.5), (0.35, -0.5), (0.68, 0.5), (-0.68, 0.5), (-0.35, -0.5)]);
        }
        Icon::Bloom => {
            p.circle_outline(ui, (0.0, 0.0), 0.2);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                p.line(ui, (a.cos() * 0.4, a.sin() * 0.4), (a.cos() * 0.68, a.sin() * 0.68));
            }
        }
        Icon::Halation => {
            p.dot(ui, (0.0, 0.0), 0.16);
            p.circle_outline(ui, (0.0, 0.0), 0.42);
            p.circle_outline(ui, (0.0, 0.0), 0.7);
        }
        Icon::Layers => {
            p.poly(ui, &[(0.0, -0.66), (0.7, -0.3), (0.0, 0.06), (-0.7, -0.3), (0.0, -0.66)]);
            p.poly(ui, &[(-0.7, 0.04), (0.0, 0.4), (0.7, 0.04)]);
            p.poly(ui, &[(-0.7, 0.36), (0.0, 0.72), (0.7, 0.36)]);
        }
        Icon::Portrait => {
            p.circle_outline(ui, (0.0, 0.0), 0.6);
            p.dot(ui, (-0.22, -0.15), 0.08);
            p.dot(ui, (0.22, -0.15), 0.08);
            p.arc(ui, (0.0, 0.02), 0.32, 25.0, 155.0, 8);
        }
    }
}
