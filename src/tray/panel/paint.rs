//! Used by all three designs.

use hyperx_companion::headset::Power;
use tiny_skia::Color;

use super::{Choice, Control, HitArea, View, VOLUME_LABEL};
use crate::tray::{
    canvas::{Align, Canvas, Fonts, Rect, TextStyle, Weight},
    icon::{draw_bolt, draw_headset},
    photos,
    theme::{with_alpha, Theme},
};

/// The rest is reached by scrolling.
pub const VISIBLE_OPTIONS: usize = 8;

pub struct Painter<'a> {
    pub canvas: Canvas,
    pub fonts: &'a Fonts,
    pub theme: &'a Theme,
    pub view: &'a View<'a>,
    pub hits: Vec<HitArea>,
    pub slider: Option<Rect>,
    /// For hover and focus.
    pub control_radius: f32,
}

pub fn style(size: f32, weight: Weight, align: Align, color: Color) -> TextStyle {
    TextStyle {
        size,
        weight,
        align,
        color,
    }
}

impl Painter<'_> {
    pub fn text(&mut self, text: &str, position: (f32, f32), style: TextStyle) {
        self.canvas.text(self.fonts, text, position, style);
    }

    /// Shrinks text that is wider than `width`.
    pub fn fitted_text(
        &mut self,
        text: &str,
        position: (f32, f32),
        width: f32,
        mut style: TextStyle,
    ) {
        let needed = self.fonts.width(text, style.size, style.weight);
        style.size *= (width / needed.max(1.0)).min(1.0);
        self.text(text, position, style);
    }

    pub fn hover_background(&mut self, control: Control, rect: Rect) {
        if self.view.hover == Some(control) {
            self.canvas
                .fill_round_rect(rect, self.control_radius, self.theme.hover);
        }
    }

    pub fn add_hit(&mut self, control: Control, rect: Rect) {
        if self.view.focus == Some(control) {
            self.canvas.stroke_round_rect(
                rect.grow(-1.0),
                self.control_radius,
                1.5,
                self.theme.text,
            );
        }
        self.hits.push(HitArea { control, rect });
    }

    pub fn separator(&mut self, left: f32, right: f32, y: f32) {
        let line = Rect::new(left, y - 0.5, right - left, 1.0);
        self.canvas.fill_round_rect(line, 0.0, self.theme.separator);
    }

    /// Without the brand.
    pub fn name(&self) -> String {
        self.view
            .device
            .and_then(|device| device.name.as_deref())
            .map(|name| name.trim_start_matches("HyperX ").trim())
            .filter(|name| !name.is_empty())
            .unwrap_or("HyperX headset")
            .to_string()
    }

    pub fn status(&self) -> &'static str {
        match self.view.connected_device().map(|device| device.power) {
            None => "Not connected",
            Some(Some(Power::Charging)) => "Charging",
            Some(Some(Power::Full)) => "Fully charged",
            Some(_) => "Connected",
        }
    }

    /// With a dot that is green while connected.
    pub fn status_with_dot(&mut self, (left, center): (f32, f32), size: f32) {
        let theme = self.theme;
        let connected = self.view.connected_device().is_some();
        let dot = if connected { theme.good } else { theme.track };
        self.canvas.fill_circle(left + 3.5, center, 3.5, dot);
        self.text(
            self.status(),
            (left + 13.0, center),
            style(size, Weight::Semibold, Align::Left, theme.muted_text),
        );
    }

    pub fn message(&self) -> (&'static str, &'static str) {
        if self.view.device.is_some() {
            (
                "Headset is off",
                "Saved settings are restored when it connects.",
            )
        } else {
            ("No headset found", "Turn it on and check its USB dongle.")
        }
    }

    /// A light behind the headset, in its color and as strong as the theme wants it.
    pub fn glow(&mut self, photo: (f32, f32), size: f32, radius: f32) {
        let strength = self.theme.glow.alpha();
        let color = self.view.device.and_then(photos::glow);
        let color = color.map_or(self.theme.glow, |color| with_alpha(color, strength));
        self.glow_in(color, photo, size, radius);
    }

    pub fn glow_in(&mut self, color: Color, photo: (f32, f32), size: f32, radius: f32) {
        let middle = self.view.device.and_then(photos::middle);
        let (x, y) = middle.unwrap_or((0.5, 0.5));
        let center = (photo.0 + (x - 0.5) * size, photo.1 + (y - 0.5) * size);
        self.canvas.glow(center, radius, color);
    }

    /// Or a symbol, if there is no photo.
    pub fn portrait(&mut self, center: (f32, f32), size: f32) {
        let theme = self.theme;
        let connected = self.view.connected_device().is_some();
        let corner = |size: f32| (center.0 - size / 2.0, center.1 - size / 2.0);
        if let Some(photo) = self.view.device.and_then(photos::of) {
            let opacity = if connected { 1.0 } else { 0.4 };
            self.canvas.image(photo, corner(size), size, opacity);
        } else {
            let size = size * 0.64;
            let (x, y) = corner(size);
            let color = if connected {
                theme.text
            } else {
                with_alpha(theme.muted_text, 0.5)
            };
            draw_headset(&mut self.canvas, x, y, size, color);
        }
    }

    pub fn battery(&mut self, mut track: Rect, right: f32, text: TextStyle) {
        let Some(device) = self.view.connected_device() else {
            return;
        };
        let Some(percent) = device.battery.map(|percent| percent.min(100)) else {
            return;
        };
        let theme = self.theme;
        let center = track.center_y();
        if device.power == Some(Power::Charging) {
            track.width -= 14.0;
            let left = track.right() + 4.0;
            draw_bolt(&mut self.canvas, left, center - 6.5, 13.0, theme.warning);
        }
        self.bar(
            track,
            percent,
            theme.battery(percent),
            with_alpha(theme.track, 0.5),
        );
        self.text(&format!("{percent}%"), (right, center), text);
    }

    pub fn bar(&mut self, track: Rect, percent: u8, fill: Color, background: Color) {
        let radius = track.height / 2.0;
        self.canvas.fill_round_rect(track, radius, background);
        let filled = Rect {
            width: (track.width * percent as f32 / 100.0).max(track.height),
            ..track
        };
        self.canvas.fill_round_rect(filled, radius, fill);
    }

    /// Like on macOS and GNOME.
    pub fn pill_switch(&mut self, on: bool, switch: Rect, gap: f32) {
        let theme = self.theme;
        let radius = switch.height / 2.0;
        let color = if on { theme.accent } else { theme.track };
        self.canvas.fill_round_rect(switch, radius, color);
        let knob = if on {
            switch.right() - radius
        } else {
            switch.x + radius
        };
        self.canvas
            .fill_circle(knob, switch.center_y(), radius - gap, theme.on_accent);
    }

    pub fn volume_title(&mut self, rect: Rect, percent: u8, colors: (Color, Color)) {
        let center = rect.center_y();
        let label = self.view.look.text(VOLUME_LABEL);
        self.text(
            &label,
            (rect.x, center),
            style(13.0, Weight::Semibold, Align::Left, colors.0),
        );
        self.text(
            &format!("{percent}%"),
            (rect.right(), center),
            style(12.0, Weight::Semibold, Align::Right, colors.1),
        );
    }

    pub fn drop_down(&mut self, choice: &Choice, right: f32, center: f32, height: f32) {
        const ARROW: f32 = 22.0;
        let theme = self.theme;
        let text = style(12.0, Weight::Semibold, Align::Left, theme.text);
        let needed = self.fonts.width(&choice.value, text.size, text.weight);
        let width = needed.min(120.0) + ARROW + 14.0;
        let button = Rect::new(right - width, center - height / 2.0, width, height);
        let background = if self.view.hover == Some(choice.control) {
            theme.hover
        } else {
            theme.button
        };
        self.canvas.fill_round_rect(button, 6.0, background);
        self.canvas
            .stroke_round_rect(button.grow(-0.5), 6.0, 1.0, theme.separator);
        self.fitted_text(&choice.value, (button.x + 10.0, center), 120.0, text);
        let x = button.right() - ARROW / 2.0 - 1.0;
        for (tip, end) in self.view.look.drop_down_arrows() {
            let points = [
                (x - 3.0, center + end),
                (x, center + tip),
                (x + 3.0, center + end),
            ];
            self.canvas.stroke_line(&points, 1.25, theme.muted_text);
        }
        self.add_hit(choice.control, button);
    }

    /// Only the list takes clicks while it is open.
    pub fn open_list(&mut self, panel: Rect) {
        const ENTRY_HEIGHT: f32 = 26.0;
        const MARGIN: f32 = 5.0;
        let Some(list) = self.view.list else {
            return;
        };
        let Some(button) = self.hits.iter().find(|hit| hit.control == list.control) else {
            return;
        };
        let button = button.rect;
        let theme = self.theme;
        let options = self.view.options(list.control);
        let first = list
            .first
            .min(options.len().saturating_sub(VISIBLE_OPTIONS));
        let shown = options.iter().skip(first).take(VISIBLE_OPTIONS);

        let widest = options
            .iter()
            .map(|option| self.fonts.width(&option.label, 12.0, Weight::Regular))
            .fold(0.0, f32::max);
        let width = (widest + 48.0).clamp(button.width, 200.0);
        let height = shown.len() as f32 * ENTRY_HEIGHT + 2.0 * MARGIN;
        // Below the button if it fits, otherwise as low as possible.
        let top = (button.bottom() + 4.0)
            .min(panel.bottom() - height - 6.0)
            .max(panel.y + 6.0);
        let frame = Rect::new(button.right() - width, top, width, height);
        self.canvas.fill_round_rect(frame, 8.0, theme.button);
        self.canvas
            .stroke_round_rect(frame.grow(-0.5), 8.0, 1.0, theme.separator);

        self.hits.clear();
        for (index, option) in shown.enumerate() {
            let entry = Rect::new(
                frame.x + MARGIN,
                frame.y + MARGIN + index as f32 * ENTRY_HEIGHT,
                width - 2.0 * MARGIN,
                ENTRY_HEIGHT,
            );
            self.hover_background(option.control, entry);
            if option.selected {
                self.check_mark(entry.x + 12.0, entry.center_y(), theme.text);
            }
            self.fitted_text(
                &option.label,
                (entry.x + 24.0, entry.center_y()),
                width - 48.0 + MARGIN,
                style(12.0, Weight::Regular, Align::Left, theme.text),
            );
            self.add_hit(option.control, entry);
        }
    }

    pub fn check_mark(&mut self, x: f32, center: f32, color: Color) {
        let points = [
            (x - 4.0, center),
            (x - 1.0, center + 3.0),
            (x + 4.0, center - 3.5),
        ];
        self.canvas.stroke_line(&points, 1.5, color);
    }
}
