//! The tray icon and the headset symbol.

use tiny_skia::Color;

use super::{
    canvas::{Canvas, Rect},
    status::HeadsetStatus,
    theme::{with_alpha, Theme},
};

/// Symbols are drawn on a grid of this size.
const GRID: f32 = 16.0;

pub fn draw_headset(canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
    let unit = size / GRID;
    let at = |px: f32, py: f32| (x + px * unit, y + py * unit);
    canvas.stroke_arc(at(8.0, 7.5), 5.75 * unit, (-90.0, 180.0), 1.5 * unit, color);
    for cup in [1.25, 11.25] {
        let (left, top) = at(cup, 7.0);
        canvas.fill_round_rect(
            Rect::new(left, top, 3.5 * unit, 6.0 * unit),
            1.5 * unit,
            color,
        );
    }
    // Mic
    canvas.stroke_line(
        &[at(13.25, 12.5), at(12.25, 14.5), at(9.0, 14.75)],
        1.25 * unit,
        color,
    );
}

pub fn draw_bolt(canvas: &mut Canvas, x: f32, y: f32, size: f32, color: Color) {
    let points = [
        (9.5, 1.0),
        (3.5, 9.0),
        (7.5, 9.0),
        (6.5, 15.0),
        (12.5, 6.5),
        (8.5, 6.5),
    ]
    .map(|(px, py)| (x + px * size / GRID, y + py * size / GRID));
    canvas.fill_polygon(&points, color);
}

/// A headset above a battery bar. No bar if the level is unknown, faded if not connected.
pub fn draw_tray_icon(state: HeadsetStatus, theme: &Theme, pixels: u32) -> Canvas {
    let mut canvas = Canvas::new(GRID, GRID, pixels as f32 / GRID);
    let (percent, charging) = match state {
        HeadsetStatus::Level { percent, charging } => (percent, charging),
        HeadsetStatus::On => {
            draw_headset(&mut canvas, 0.0, 0.0, GRID, theme.text);
            return canvas;
        }
        HeadsetStatus::Missing | HeadsetStatus::Off => {
            draw_headset(&mut canvas, 0.0, 0.0, GRID, with_alpha(theme.text, 0.45));
            return canvas;
        }
    };

    canvas.stroke_arc((8.0, 6.5), 5.25, (-90.0, 180.0), 1.5, theme.text);
    for cup in [1.0, 11.5] {
        canvas.fill_round_rect(Rect::new(cup, 5.5, 3.5, 5.5), 1.25, theme.text);
    }
    if charging {
        draw_bolt(&mut canvas, 4.5, 4.0, 7.0, theme.warning);
    }

    let bar = Rect::new(1.0, 13.0, 14.0, 2.5);
    canvas.fill_round_rect(bar, 1.25, with_alpha(theme.text, 0.3));
    let level = Rect {
        width: (bar.width * percent as f32 / 100.0).max(bar.height),
        ..bar
    };
    canvas.fill_round_rect(level, 1.25, theme.battery(percent));
    canvas
}

/// Icons need straight alpha.
pub fn to_rgba(canvas: &Canvas) -> Vec<u8> {
    canvas
        .pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn icon(state: HeadsetStatus) -> Vec<u8> {
        to_rgba(&draw_tray_icon(state, &Theme::dark(), 16))
    }

    fn battery(percent: u8, charging: bool) -> HeadsetStatus {
        HeadsetStatus::Level { percent, charging }
    }

    /// Counts the bar pixels in the color of the level.
    fn bar_width(percent: u8) -> usize {
        let theme = Theme::dark();
        let canvas = draw_tray_icon(battery(percent, false), &theme, 16);
        let level = theme.battery(percent).to_color_u8();
        (0..16)
            .filter_map(|x| canvas.pixmap.pixel(x, 14))
            .filter(|pixel| pixel.demultiply() == level)
            .count()
    }

    #[test]
    fn bar_grows_with_the_battery_level() {
        let widths = [10, 30, 60, 100].map(bar_width);
        assert!(widths.is_sorted() && widths[0] > 0, "{widths:?}");
        assert!(widths[3] >= 12, "{widths:?}");
    }

    #[test]
    fn states_look_different() {
        let icons = [
            HeadsetStatus::Off,
            HeadsetStatus::On,
            battery(60, false),
            battery(60, true),
        ]
        .map(icon);
        for (index, first) in icons.iter().enumerate() {
            assert!(icons[..index].iter().all(|second| first != second));
        }
    }
}
