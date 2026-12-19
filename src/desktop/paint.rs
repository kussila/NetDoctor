//! Rasterize the desktop UI in logical coordinates.

use crate::model::Action;
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use tiny_skia::{Color, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

pub const INK: u32 = 0x122e3c;
pub const TEXT: u32 = 0x304b57;
pub const MUTED: u32 = 0x58707b;
pub const TEAL: u32 = 0x007969;
pub const DEEP: u32 = 0x006254;
pub const MINT: u32 = 0xe0f3ed;
pub const FAINT: u32 = 0xf1f6f6;
pub const RULE: u32 = 0xdce5e7;
pub const BG: u32 = 0xf6f8fa;
pub const WHITE: u32 = 0xffffff;
pub const WARM: u32 = 0x9a4b0a;
pub const BLUE: u32 = 0x3465b6;
pub const HEIGHT: f32 = 680.;
pub const WIDTH: f32 = 1000.;
pub type Area = [f32; 4];
pub type Mark = (Area, Action);
pub const REG: bool = false;
pub const BOLD: bool = true;
fn rgba(c: u32) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, 255)
}

fn ink(c: u32) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(rgba(c));
    p
}

pub fn hit(marks: &[Mark], x: f32, y: f32) -> Option<Action> {
    marks
        .iter()
        .rev()
        .find(|([l, t, w, h], _)| x >= *l && y >= *t && x < l + w && y < t + h)
        .map(|v| v.1)
}

pub struct Canvas {
    pub px: Pixmap,
    pub marks: Vec<Mark>,
    pub scale: f32,
    pub dy: f32,
    pub width: f32,
    pub hover: Option<Action>,
    pub focus: Option<Action>,
    pub pressed: Option<Action>,
    fonts: [FontRef<'static>; 2],
}

impl Canvas {
    pub fn new(w: u32, h: u32) -> Option<Self> {
        let scale = (w as f32 / WIDTH).min(h as f32 / HEIGHT);
        let dy = ((h as f32 / scale) - HEIGHT) * 0.5;
        let fonts = [
            FontRef::try_from_slice(include_bytes!("../../assets/DMSans_400Regular.ttf")).ok()?,
            FontRef::try_from_slice(include_bytes!("../../assets/DMSans_700Bold.ttf")).ok()?,
        ];
        Some(Self {
            px: Pixmap::new(w, h)?,
            scale,
            dy,
            width: w as f32 / scale,
            fonts,
            marks: vec![],
            hover: None,
            focus: None,
            pressed: None,
        })
    }

    pub fn clear(&mut self) {
        self.px.fill(rgba(BG));
        self.marks.clear();
    }

    pub fn button(&mut self, area: Area, a: Action) -> bool {
        self.marks.push((area, a));
        self.hover == Some(a)
    }

    pub fn focus_ring(&mut self) {
        if let Some(([x, y, w, h], _)) =
            self.marks.iter().find(|v| Some(v.1) == self.focus).copied()
        {
            self.outline([x - 2., y - 2., w + 4., h + 4.], 9., 2., BLUE);
        }
    }

    fn tr(&self) -> Transform {
        Transform::from_row(self.scale, 0., 0., self.scale, 0., self.dy * self.scale)
    }

    fn shape(a: Area, r: f32) -> Option<tiny_skia::Path> {
        let [x, y, w, h] = a;
        if w <= 0. || h <= 0. {
            return None;
        }
        let r = r.min(w * 0.5).min(h * 0.5);
        let k = r * 0.5522848;
        let (l, t, b, d) = (x, y, x + w, y + h);
        let mut path = PathBuilder::new();
        path.move_to(l + r, t);
        path.line_to(b - r, t);
        path.cubic_to(b - r + k, t, b, t + r - k, b, t + r);
        path.line_to(b, d - r);
        path.cubic_to(b, d - r + k, b - r + k, d, b - r, d);
        path.line_to(l + r, d);
        path.cubic_to(l + r - k, d, l, d - r + k, l, d - r);
        path.line_to(l, t + r);
        path.cubic_to(l, t + r - k, l + r - k, t, l + r, t);
        path.close();
        path.finish()
    }

    pub fn rect(&mut self, a: Area, r: f32, c: u32) {
        if let Some(p) = Self::shape(a, r) {
            self.px
                .fill_path(&p, &ink(c), tiny_skia::FillRule::Winding, self.tr(), None);
        }
    }

    pub fn outline(&mut self, a: Area, r: f32, w: f32, c: u32) {
        if let Some(p) = Self::shape(a, r) {
            self.stroke(&p, w, c)
        }
    }

    pub fn line(&mut self, pts: &[(f32, f32)], w: f32, c: u32) {
        if pts.len() < 2 {
            return;
        }
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0, pts[0].1);
        for (x, y) in &pts[1..] {
            p.line_to(*x, *y)
        }
        if let Some(path) = p.finish() {
            self.stroke(&path, w, c)
        }
    }

    fn stroke(&mut self, path: &tiny_skia::Path, w: f32, c: u32) {
        self.px.stroke_path(
            path,
            &ink(c),
            &Stroke {
                width: w,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Default::default()
            },
            self.tr(),
            None,
        );
    }

    pub fn disc(&mut self, x: f32, y: f32, r: f32, c: u32) {
        self.rect([x - r, y - r, 2. * r, 2. * r], r, c);
    }

    pub fn ring(&mut self, x: f32, y: f32, r: f32, w: f32, c: u32) {
        self.outline([x - r, y - r, 2. * r, 2. * r], r, w, c);
    }

    pub fn rule(&mut self, x: f32, y: f32, w: f32) {
        self.rect([x, y, w, 1.], 0., RULE)
    }

    fn font(&self, size: f32, bold: bool) -> ab_glyph::PxScaleFont<&FontRef<'static>> {
        let f = &self.fonts[bold as usize];
        f.as_scaled(PxScale::from(
            size * f.height_unscaled() / f.units_per_em().unwrap_or(1000.),
        ))
    }

    pub fn length(&self, text: &str, size: f32, bold: bool) -> f32 {
        let font = self.font(size, bold);
        text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum()
    }

    pub fn text(&mut self, x: f32, y: f32, text: &str, size: f32, c: u32, bold: bool) {
        let scale = self.scale;
        let px_scale = self.font(size * scale, bold).scale();
        let mut left = x * scale;
        let baseline = ((y + self.dy) * scale).round();
        let channels = [(c >> 16) as u8, (c >> 8) as u8, c as u8];
        let (w, h) = (self.px.width() as i32, self.px.height() as i32);
        // The canvas is opaque before drawing text. Blend coverage directly into RGB.
        let face = &self.fonts[bold as usize];
        let font = face.as_scaled(px_scale);
        let pixels = self.px.data_mut();
        for ch in text.chars() {
            let id = font.glyph_id(ch);
            let glyph = id.with_scale_and_position(font.scale(), point(left, baseline));
            left += font.h_advance(id);
            if let Some(g) = font.outline_glyph(glyph) {
                let min = g.px_bounds().min;
                g.draw(|dx, dy, a| {
                    let x = min.x as i32 + dx as i32;
                    let y = min.y as i32 + dy as i32;
                    if x < 0 || x >= w || y < 0 || y >= h {
                        return;
                    }
                    let i = (y as usize * w as usize + x as usize) * 4;
                    for k in 0..3 {
                        let v = pixels[i + k] as f32;
                        pixels[i + k] = (v + (channels[k] as f32 - v) * a + 0.5) as u8;
                    }
                });
            }
        }
    }

    pub fn middle(&mut self, x: f32, y: f32, t: &str, s: f32, c: u32, b: bool) {
        self.text(x - self.length(t, s, b) / 2., y, t, s, c, b)
    }

    pub fn right(&mut self, x: f32, y: f32, t: &str, s: f32, c: u32, b: bool) {
        self.text(x - self.length(t, s, b), y, t, s, c, b)
    }

    pub fn fit(&mut self, x: f32, y: f32, w: f32, t: &str, s: f32, c: u32) {
        let size = s.min(s * w / self.length(t, s, BOLD).max(1.));
        self.text(x, y, t, size, c, BOLD)
    }

    pub fn para(&mut self, x: f32, y: f32, w: f32, t: &str, size: f32, c: u32) -> f32 {
        let mut top = y;
        let mut line = String::new();
        for word in t.split_whitespace() {
            let next = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && self.length(&next, size, REG) > w {
                self.text(x, top, &line, size, c, REG);
                line = word.into();
                top += size * 1.42;
            } else {
                line = next
            }
        }
        self.text(x, top, &line, size, c, REG);
        top
    }
}
