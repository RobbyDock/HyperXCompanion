//! Shapes and text, in logical units that are scaled to the display.

use ab_glyph::{Font, FontVec, GlyphId, PxScale, ScaleFont, VariableFont};
use std::path::PathBuf;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, Paint, Path, PathBuilder,
    Pixmap, PixmapPaint, Point, PremultipliedColorU8, RadialGradient, SpreadMode, Stroke,
    Transform,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    pub fn grow(&self, by: f32) -> Self {
        Self::new(
            self.x - by,
            self.y - by,
            self.width + 2.0 * by,
            self.height + 2.0 * by,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular,
    Semibold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// The system font. Without one there is no text.
pub struct Fonts {
    regular: Option<FontVec>,
    semibold: Option<FontVec>,
}

impl Fonts {
    pub fn load() -> Self {
        let load = |weight| {
            font_files(weight).into_iter().find_map(|path| {
                let mut font = FontVec::try_from_vec(std::fs::read(path).ok()?).ok()?;
                // Only matters for variable fonts.
                font.set_variation(
                    b"wght",
                    match weight {
                        Weight::Regular => 400.0,
                        Weight::Semibold => 600.0,
                    },
                );
                Some(font)
            })
        };
        Self {
            regular: load(Weight::Regular),
            semibold: load(Weight::Semibold),
        }
    }

    /// In logical units.
    pub fn width(&self, text: &str, size: f32, weight: Weight) -> f32 {
        self.get(weight)
            .map_or(0.0, |font| lay_out(font, text, glyph_scale(font, size)).1)
    }

    fn get(&self, weight: Weight) -> Option<&FontVec> {
        match weight {
            Weight::Regular => self.regular.as_ref(),
            Weight::Semibold => self.semibold.as_ref(),
        }
    }
}

#[cfg(target_os = "windows")]
fn font_files(weight: Weight) -> Vec<PathBuf> {
    let windows = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    let folder = PathBuf::from(windows).join("Fonts");
    match weight {
        Weight::Regular => ["segoeui.ttf", "arial.ttf"],
        Weight::Semibold => ["seguisb.ttf", "arialbd.ttf"],
    }
    .map(|name| folder.join(name))
    .into()
}

#[cfg(target_os = "macos")]
fn font_files(weight: Weight) -> Vec<PathBuf> {
    let fallback = match weight {
        Weight::Regular => "/System/Library/Fonts/Supplemental/Arial.ttf",
        Weight::Semibold => "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
    };
    vec!["/System/Library/Fonts/SFNS.ttf".into(), fallback.into()]
}

/// The font the desktop uses.
#[cfg(target_os = "linux")]
fn font_files(weight: Weight) -> Vec<PathBuf> {
    let output = |program: &str, arguments: &[&str]| {
        let output = std::process::Command::new(program).args(arguments).output();
        output.map_or(String::new(), |output| {
            String::from_utf8_lossy(&output.stdout).into_owned()
        })
    };
    let (weight, fallback) = match weight {
        Weight::Regular => ("80", "DejaVuSans.ttf"),
        Weight::Semibold => ("180", "DejaVuSans-Bold.ttf"),
    };
    let setting = output(
        "gsettings",
        &["get", "org.gnome.desktop.interface", "font-name"],
    );
    let pattern = format!("{},sans-serif:weight={weight}", font_family(&setting));
    let fallback = PathBuf::from("/usr/share/fonts/truetype/dejavu").join(fallback);
    let matched = output("fc-match", &["-f", "%{file}", &pattern]);
    vec![matched.into(), fallback]
}

/// `'Cantarell 11'` becomes `Cantarell`.
#[cfg(target_os = "linux")]
fn font_family(setting: &str) -> &str {
    let setting = setting.trim().trim_matches('\'');
    setting.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ')
}

#[derive(Debug, Clone, Copy)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
    pub align: Align,
    pub color: Color,
}

pub struct Canvas {
    pub pixmap: Pixmap,
    scale: f32,
}

impl Canvas {
    pub fn new(width: f32, height: f32, scale: f32) -> Self {
        let pixels = |length: f32| ((length * scale).round() as u32).max(1);
        Self {
            pixmap: Pixmap::new(pixels(width), pixels(height)).expect("canvas size is valid"),
            scale,
        }
    }

    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(color);
    }

    pub fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        if let Some(path) = round_rect(rect, radius) {
            self.fill(&path, color);
        }
    }

    pub fn stroke_round_rect(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        if let Some(path) = round_rect(rect, radius) {
            self.stroke(&path, width, color);
        }
    }

    pub fn fill_circle(&mut self, x: f32, y: f32, radius: f32, color: Color) {
        if let Some(path) = PathBuilder::from_circle(x, y, radius) {
            self.fill(&path, color);
        }
    }

    /// A soft round glow.
    pub fn glow(&mut self, (x, y): (f32, f32), radius: f32, color: Color) {
        let faded = |share: f32| {
            let mut faded = color;
            faded.apply_opacity(share);
            faded
        };
        let shader = RadialGradient::new(
            Point::from_xy(x, y),
            0.0,
            Point::from_xy(x, y),
            radius,
            vec![
                GradientStop::new(0.0, color),
                GradientStop::new(0.35, faded(0.6)),
                GradientStop::new(0.7, faded(0.16)),
                GradientStop::new(1.0, faded(0.0)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        );
        let (Some(shader), Some(path)) = (shader, PathBuilder::from_circle(x, y, radius)) else {
            return;
        };
        let paint = Paint {
            shader,
            ..Default::default()
        };
        let transform = self.transform();
        self.pixmap
            .fill_path(&path, &paint, FillRule::Winding, transform, None);
    }

    pub fn fill_polygon(&mut self, points: &[(f32, f32)], color: Color) {
        let mut builder = polyline(points);
        builder.close();
        if let Some(path) = builder.finish() {
            self.fill(&path, color);
        }
    }

    pub fn stroke_line(&mut self, points: &[(f32, f32)], width: f32, color: Color) {
        if let Some(path) = polyline(points).finish() {
            self.stroke(&path, width, color);
        }
    }

    /// Clockwise, in degrees, starting at the top.
    pub fn stroke_arc(
        &mut self,
        center: (f32, f32),
        radius: f32,
        (start, sweep): (f32, f32),
        width: f32,
        color: Color,
    ) {
        let steps = (sweep.abs() / 4.0).ceil().max(1.0) as usize;
        let points: Vec<(f32, f32)> = (0..=steps)
            .map(|step| {
                let angle = (start + sweep * step as f32 / steps as f32).to_radians();
                (
                    center.0 + radius * angle.sin(),
                    center.1 - radius * angle.cos(),
                )
            })
            .collect();
        self.stroke_line(&points, width, color);
    }

    pub fn image(&mut self, image: &Pixmap, (x, y): (f32, f32), size: f32, opacity: f32) {
        let target = size * self.scale;
        // Halve it first. Large reductions look rough otherwise.
        let mut image = image.clone();
        while image.width() as f32 >= 2.0 * target {
            let Some(smaller) = halve(&image) else {
                break;
            };
            image = smaller;
        }
        let zoom = target / image.width() as f32;
        let paint = PixmapPaint {
            opacity,
            quality: FilterQuality::Bicubic,
            ..Default::default()
        };
        let transform = Transform::from_row(zoom, 0.0, 0.0, zoom, x * self.scale, y * self.scale);
        self.pixmap
            .draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
    }

    /// One line, vertically centered on `y`.
    pub fn text(&mut self, fonts: &Fonts, text: &str, (x, y): (f32, f32), style: TextStyle) {
        let Some(font) = fonts.get(style.weight) else {
            return;
        };
        let pixels = style.size * self.scale;
        let scale = glyph_scale(font, pixels);
        let (glyphs, width) = lay_out(font, text, scale);

        let start = x * self.scale
            - match style.align {
                Align::Left => 0.0,
                Align::Center => width / 2.0,
                Align::Right => width,
            };
        // Capitals are about 0.7 em tall.
        let baseline = (y * self.scale + pixels * 0.35).round();
        for (id, offset) in glyphs {
            let glyph =
                id.with_scale_and_position(scale, ab_glyph::point(start + offset, baseline));
            let Some(outline) = font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            outline.draw(|dx, dy, coverage| {
                let x = bounds.min.x as i32 + dx as i32;
                let y = bounds.min.y as i32 + dy as i32;
                self.blend(x, y, style.color, coverage);
            });
        }
    }

    fn transform(&self) -> Transform {
        Transform::from_scale(self.scale, self.scale)
    }

    fn fill(&mut self, path: &Path, color: Color) {
        let transform = self.transform();
        self.pixmap
            .fill_path(path, &paint(color), FillRule::Winding, transform, None);
    }

    fn stroke(&mut self, path: &Path, width: f32, color: Color) {
        let stroke = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let transform = self.transform();
        self.pixmap
            .stroke_path(path, &paint(color), &stroke, transform, None);
    }

    fn blend(&mut self, x: i32, y: i32, color: Color, coverage: f32) {
        let (width, height) = (self.pixmap.width() as i32, self.pixmap.height() as i32);
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }
        let pixel = &mut self.pixmap.pixels_mut()[(y * width + x) as usize];
        let opacity = coverage.clamp(0.0, 1.0) * color.alpha();
        let mix = |source: f32, target: u8| {
            (source * 255.0 * opacity + target as f32 * (1.0 - opacity)).round() as u8
        };
        let alpha = mix(1.0, pixel.alpha());
        if let Some(blended) = PremultipliedColorU8::from_rgba(
            mix(color.red(), pixel.red()).min(alpha),
            mix(color.green(), pixel.green()).min(alpha),
            mix(color.blue(), pixel.blue()).min(alpha),
            alpha,
        ) {
            *pixel = blended;
        }
    }
}

fn glyph_scale(font: &FontVec, pixels_per_em: f32) -> PxScale {
    let em = font.units_per_em().unwrap_or(2048.0);
    PxScale::from(pixels_per_em * font.height_unscaled() / em)
}

/// The glyphs with their x positions, and the total width.
fn lay_out(font: &FontVec, text: &str, scale: PxScale) -> (Vec<(GlyphId, f32)>, f32) {
    let font = font.as_scaled(scale);
    let mut glyphs: Vec<(GlyphId, f32)> = Vec::new();
    let mut pen = 0.0;
    for character in text.chars() {
        let id = font.glyph_id(character);
        if let Some((previous, _)) = glyphs.last() {
            pen += font.kern(*previous, id);
        }
        glyphs.push((id, pen));
        pen += font.h_advance(id);
    }
    (glyphs, pen)
}

fn paint(color: Color) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(color);
    paint.anti_alias = true;
    paint
}

fn halve(image: &Pixmap) -> Option<Pixmap> {
    let (width, height) = (image.width() / 2, image.height() / 2);
    let mut smaller = Pixmap::new(width, height)?;
    let stride = image.width() as usize * 4;
    let source = image.data();
    for (index, target) in smaller.data_mut().iter_mut().enumerate() {
        let (pixel, channel) = (index / 4, index % 4);
        let (x, y) = (pixel % width as usize, pixel / width as usize);
        let corner = 2 * y * stride + 2 * x * 4 + channel;
        let sum: u16 = [corner, corner + 4, corner + stride, corner + stride + 4]
            .iter()
            .map(|position| source[*position] as u16)
            .sum();
        *target = ((sum + 2) / 4) as u8;
    }
    Some(smaller)
}

fn polyline(points: &[(f32, f32)]) -> PathBuilder {
    let mut builder = PathBuilder::new();
    for (index, (x, y)) in points.iter().enumerate() {
        if index == 0 {
            builder.move_to(*x, *y);
        } else {
            builder.line_to(*x, *y);
        }
    }
    builder
}

fn round_rect(rect: Rect, radius: f32) -> Option<Path> {
    // Close enough to a quarter circle.
    const HANDLE: f32 = 0.447_715;
    let radius = radius.min(rect.width / 2.0).min(rect.height / 2.0);
    let handle = radius * HANDLE;
    let (left, top, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());

    let mut path = PathBuilder::new();
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(
        right - handle,
        top,
        right,
        top + handle,
        right,
        top + radius,
    );
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - handle,
        right - handle,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(left + radius, bottom);
    path.cubic_to(
        left + handle,
        bottom,
        left,
        bottom - handle,
        left,
        bottom - radius,
    );
    path.line_to(left, top + radius);
    path.cubic_to(left, top + handle, left + handle, top, left + radius, top);
    path.close();
    path.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::WHITE;

    fn painted(canvas: &Canvas) -> Vec<(usize, usize)> {
        let width = canvas.pixmap.width() as usize;
        let pixels = canvas.pixmap.pixels().iter().enumerate();
        pixels
            .filter(|(_, pixel)| pixel.alpha() > 0)
            .map(|(index, _)| (index % width, index / width))
            .collect()
    }

    #[test]
    fn text_is_aligned_to_its_position() {
        let fonts = Fonts::load();
        let width = fonts.width("Tone", 13.0, Weight::Regular);
        assert!((20.0..45.0).contains(&width), "{width}");
        for (align, start) in [
            (Align::Left, 100.0),
            (Align::Center, 100.0 - width / 2.0),
            (Align::Right, 100.0 - width),
        ] {
            let mut canvas = Canvas::new(200.0, 30.0, 2.0);
            let style = TextStyle {
                size: 13.0,
                weight: Weight::Regular,
                align,
                color: WHITE,
            };
            canvas.text(&fonts, "Tone", (100.0, 15.0), style);
            let left = painted(&canvas).iter().map(|(x, _)| *x).min().unwrap();
            assert!((left as f32 / 2.0 - start).abs() < 2.0, "{align:?}");
        }
    }

    #[test]
    fn shapes_scale_with_the_display() {
        let mut canvas = Canvas::new(10.0, 10.0, 3.0);
        canvas.fill_round_rect(Rect::new(2.0, 2.0, 4.0, 4.0), 0.0, WHITE);
        let painted = painted(&canvas);
        assert_eq!(painted.len(), 12 * 12);
        assert_eq!(painted[0], (6, 6));
    }

    #[test]
    fn large_images_shrink_to_the_wanted_size() {
        let mut photo = Pixmap::new(400, 400).unwrap();
        photo.fill(WHITE);
        let mut canvas = Canvas::new(100.0, 100.0, 1.0);
        canvas.image(&photo, (10.0, 10.0), 50.0, 1.0);
        let center = canvas.pixmap.pixel(35, 35).unwrap();
        assert_eq!((center.red(), center.alpha()), (255, 255));
        assert_eq!(canvas.pixmap.pixel(65, 65).unwrap().alpha(), 0);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_font_setting_loses_its_size() {
        assert_eq!(font_family("'Cantarell 11'\n"), "Cantarell");
        assert_eq!(font_family("'Noto Sans 10.5'"), "Noto Sans");
        assert_eq!(font_family(""), "");
    }
}
