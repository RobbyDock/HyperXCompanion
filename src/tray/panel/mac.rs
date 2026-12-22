//! The macOS design, modeled on menu bar panels.

use tiny_skia::Color;

use super::{
    paint::{style, Painter},
    Control, Row, View,
};
use crate::tray::{
    canvas::{Align, Rect, Weight},
    symbols::{draw_symbol, Symbol},
    theme::with_alpha,
};

pub const WIDTH: f32 = 310.0;
pub const RADIUS: f32 = 12.0;
const PADDING: f32 = 16.0;
const INNER_WIDTH: f32 = WIDTH - 2.0 * PADDING;
const HEADER_HEIGHT: f32 = 92.0;
const PHOTO_SIZE: f32 = 72.0;
const ROW_HEIGHT: f32 = 30.0;
const VOLUME_HEIGHT: f32 = 60.0;
const SLIDER_HEIGHT: f32 = 24.0;
const GAP: f32 = 13.0;
const MESSAGE_HEIGHT: f32 = 44.0;

fn row_height(row: &Row) -> f32 {
    match row {
        Row::Volume { .. } => VOLUME_HEIGHT,
        _ => ROW_HEIGHT,
    }
}

pub fn height(view: &View) -> f32 {
    let groups = view.groups();
    let body: f32 = if groups.is_empty() {
        MESSAGE_HEIGHT + GAP
    } else {
        groups
            .iter()
            .map(|rows| rows.iter().map(row_height).sum::<f32>() + GAP)
            .sum()
    };
    HEADER_HEIGHT + GAP + body + 2.0 * ROW_HEIGHT + 8.0
}

pub fn draw(painter: &mut Painter) {
    header(painter);
    let mut y = HEADER_HEIGHT;
    let groups = painter.view.groups();
    let separate = |painter: &mut Painter, y: &mut f32| {
        painter.separator(PADDING, WIDTH - PADDING, *y + GAP / 2.0 - 3.0);
        *y += GAP;
    };
    separate(painter, &mut y);
    if groups.is_empty() {
        message(painter, y);
        y += MESSAGE_HEIGHT;
        separate(painter, &mut y);
    }
    for rows in groups {
        for row in &rows {
            draw_row(painter, row, y);
            y += row_height(row);
        }
        separate(painter, &mut y);
    }
    footer(painter, y);
}

fn header(painter: &mut Painter) {
    let theme = painter.theme;
    let center = HEADER_HEIGHT / 2.0 + 2.0;
    let photo = (PADDING + PHOTO_SIZE / 2.0 - 4.0, center);
    painter.glow_in(theme.glow, photo, PHOTO_SIZE, PHOTO_SIZE * 0.6);
    painter.portrait(photo, PHOTO_SIZE);

    let left = PADDING + PHOTO_SIZE + 10.0;
    let right = WIDTH - PADDING;
    let has_battery = painter
        .view
        .connected_device()
        .is_some_and(|device| device.battery.is_some());
    let top = center - if has_battery { 22.0 } else { 9.0 };
    let name = painter.name();
    painter.fitted_text(
        &name,
        (left, top),
        right - left,
        style(14.0, Weight::Semibold, Align::Left, theme.text),
    );
    painter.status_with_dot((left, top + 19.0), 12.0);
    painter.battery(
        Rect::new(left, top + 43.0, right - left - 40.0, 5.0),
        right,
        style(12.0, Weight::Semibold, Align::Right, theme.muted_text),
    );
}

fn message(painter: &mut Painter, y: f32) {
    let (title, hint) = painter.message();
    let theme = painter.theme;
    painter.text(
        title,
        (PADDING, y + 11.0),
        style(13.0, Weight::Semibold, Align::Left, theme.text),
    );
    painter.fitted_text(
        hint,
        (PADDING, y + 30.0),
        INNER_WIDTH,
        style(12.0, Weight::Regular, Align::Left, theme.muted_text),
    );
}

fn symbol_for(control: Control) -> Symbol {
    match control {
        Control::SideTone => Symbol::Ear,
        Control::MicMute => Symbol::Microphone,
        Control::NoiseGate => Symbol::Filter,
        Control::SurroundSound => Symbol::Surround,
        Control::PlaybackMute => Symbol::SpeakerOff,
        Control::ShutdownList => Symbol::Moon,
        Control::PresetList => Symbol::Equalizer,
        _ => Symbol::Waveform,
    }
}

/// A bit wider than the content.
fn row_area(y: f32) -> Rect {
    Rect::new(PADDING - 8.0, y, INNER_WIDTH + 16.0, ROW_HEIGHT)
}

fn draw_row(painter: &mut Painter, row: &Row, y: f32) {
    let center = y + ROW_HEIGHT / 2.0;
    let right = WIDTH - PADDING;
    match row {
        &Row::Toggle { control, label, on } => {
            painter.hover_background(control, row_area(y));
            row_label(painter, control, label, center);
            painter.pill_switch(on, Rect::new(right - 30.0, center - 8.5, 30.0, 17.0), 1.5);
            painter.add_hit(control, row_area(y));
        }
        &Row::Volume { percent, enabled } => volume(painter, y, percent, enabled),
        Row::Choice(choice) => {
            row_label(painter, choice.control, choice.label, center);
            painter.drop_down(choice, right, center, 22.0);
        }
    }
}

fn row_label(painter: &mut Painter, control: Control, label: &str, center: f32) {
    let theme = painter.theme;
    draw_symbol(
        &mut painter.canvas,
        symbol_for(control),
        (PADDING, center - 8.0),
        theme.muted_text,
    );
    let label = painter.view.look.text(label);
    painter.text(
        &label,
        (PADDING + 26.0, center),
        style(13.0, Weight::Semibold, Align::Left, theme.text),
    );
}

/// A thick slider with a speaker, like in Control Center.
fn volume(painter: &mut Painter, y: f32, percent: u8, enabled: bool) {
    let theme = painter.theme;
    let opacity = if enabled { 1.0 } else { 0.4 };
    let color = with_alpha(theme.muted_text, opacity);
    let title = Rect::new(PADDING, y + 4.0, INNER_WIDTH, 22.0);
    painter.volume_title(title, percent, (color, color));

    let bar = Rect::new(PADDING, y + 30.0, INNER_WIDTH, SLIDER_HEIGHT);
    let white = theme.on_accent;
    painter.canvas.fill_round_rect(
        bar,
        SLIDER_HEIGHT / 2.0,
        with_alpha(theme.track, 0.8 * opacity),
    );
    let filled = Rect {
        width: SLIDER_HEIGHT + (bar.width - SLIDER_HEIGHT) * percent as f32 / 100.0,
        ..bar
    };
    painter
        .canvas
        .fill_round_rect(filled, SLIDER_HEIGHT / 2.0, with_alpha(white, opacity));
    let dark = Color::from_rgba8(0x4A, 0x48, 0x50, 0xFF);
    draw_symbol(
        &mut painter.canvas,
        Symbol::Speaker,
        (bar.x + 5.0, bar.center_y() - 8.0),
        with_alpha(dark, opacity),
    );
    if enabled {
        // Filled up to the pointer.
        let half = SLIDER_HEIGHT / 2.0;
        painter.slider = Some(Rect::new(
            bar.x + half,
            bar.y,
            bar.width - SLIDER_HEIGHT,
            bar.height,
        ));
        painter.add_hit(Control::SideToneVolume, bar.grow(1.0));
    }
}

fn footer(painter: &mut Painter, y: f32) {
    let theme = painter.theme;
    let label = style(13.0, Weight::Semibold, Align::Left, theme.text);
    let left = PADDING + 21.0;

    let startup = row_area(y - 4.0);
    painter.hover_background(Control::Startup, startup);
    if painter.view.start_at_login {
        painter.check_mark(PADDING + 6.0, startup.center_y(), theme.text);
    }
    let text = painter.view.look.startup_label();
    painter.text(text, (left, startup.center_y()), label);
    painter.add_hit(Control::Startup, startup);

    let quit = row_area(startup.bottom());
    let center = quit.center_y();
    painter.hover_background(Control::Quit, quit);
    painter.text("Quit", (left, center), label);
    let right = WIDTH - PADDING;
    draw_symbol(
        &mut painter.canvas,
        Symbol::Command,
        (right - 26.0, center - 8.0),
        theme.muted_text,
    );
    painter.text(
        "Q",
        (right, center),
        style(13.0, Weight::Regular, Align::Right, theme.muted_text),
    );
    painter.add_hit(Control::Quit, quit);
}
