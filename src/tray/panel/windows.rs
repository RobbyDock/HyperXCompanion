//! The Windows design, modeled on Windows 11 settings.

use tiny_skia::Color;

use super::{
    paint::{style, Painter},
    shutdown_step, Choice, Control, Row, View, VOLUME_LABEL,
};
use crate::tray::{
    canvas::{Align, Rect, Weight},
    theme::with_alpha,
};

pub const WIDTH: f32 = 340.0;
const PADDING: f32 = 16.0;
const CARD_WIDTH: f32 = WIDTH - 2.0 * PADDING;
const CARD_GAP: f32 = 8.0;
pub const CARD_RADIUS: f32 = 8.0;
pub const CARD_PADDING: f32 = 14.0;
const HEADER_HEIGHT: f32 = 112.0;
const PHOTO_SIZE: f32 = 112.0;
const ROW_HEIGHT: f32 = 44.0;
pub const VOLUME_LABEL_WIDTH: f32 = 112.0;
pub const STARTUP_WIDTH: f32 = 176.0;
const MESSAGE_HEIGHT: f32 = 88.0;
const FOOTER_HEIGHT: f32 = 36.0;

pub fn height(view: &View) -> f32 {
    let groups = view.groups();
    let body: f32 = if groups.is_empty() {
        MESSAGE_HEIGHT + CARD_GAP
    } else {
        groups
            .iter()
            .map(|rows| rows.len() as f32 * ROW_HEIGHT + CARD_GAP)
            .sum()
    };
    PADDING + HEADER_HEIGHT + CARD_GAP + body + FOOTER_HEIGHT + CARD_GAP
}

pub fn draw(painter: &mut Painter) {
    header(painter);
    let mut y = PADDING + HEADER_HEIGHT + CARD_GAP;
    let groups = painter.view.groups();
    if groups.is_empty() {
        message(painter, Rect::new(PADDING, y, CARD_WIDTH, MESSAGE_HEIGHT));
        y += MESSAGE_HEIGHT + CARD_GAP;
    }
    for rows in groups {
        let height = rows.len() as f32 * ROW_HEIGHT;
        let card = Rect::new(PADDING, y, CARD_WIDTH, height);
        let color = painter.theme.card;
        painter.canvas.fill_round_rect(card, CARD_RADIUS, color);
        for (index, row) in rows.iter().enumerate() {
            let top = y + index as f32 * ROW_HEIGHT;
            draw_row(
                painter,
                row,
                Rect::new(PADDING, top, CARD_WIDTH, ROW_HEIGHT),
            );
        }
        y += height + CARD_GAP;
    }
    footer(painter, y);
}

fn header(painter: &mut Painter) {
    let theme = painter.theme;
    let center = PADDING + HEADER_HEIGHT / 2.0;
    let connected = painter.view.connected_device();
    let photo = (PADDING + PHOTO_SIZE / 2.0, center);
    if connected.is_some() {
        painter.glow(photo, PHOTO_SIZE, PHOTO_SIZE * 0.85);
    }
    painter.portrait(photo, PHOTO_SIZE);

    let left = PADDING + PHOTO_SIZE + 16.0;
    let right = WIDTH - PADDING;
    let has_battery = connected.is_some_and(|device| device.battery.is_some());
    let top = center - if has_battery { 26.0 } else { 10.0 };
    let name = painter.name();
    painter.fitted_text(
        &name,
        (left, top),
        right - left,
        style(16.0, Weight::Semibold, Align::Left, theme.text),
    );
    painter.text(
        painter.status(),
        (left, top + 21.0),
        style(12.0, Weight::Regular, Align::Left, theme.muted_text),
    );
    painter.battery(
        Rect::new(left, top + 47.0, right - left - 42.0, 6.0),
        right,
        style(13.0, Weight::Semibold, Align::Right, theme.text),
    );
}

fn message(painter: &mut Painter, card: Rect) {
    let theme = painter.theme;
    let (title, hint) = painter.message();
    painter
        .canvas
        .fill_round_rect(card, CARD_RADIUS, theme.card);
    let center = card.center_y();
    painter.text(
        title,
        (WIDTH / 2.0, center - 11.0),
        style(14.0, Weight::Semibold, Align::Center, theme.text),
    );
    painter.text(
        hint,
        (WIDTH / 2.0, center + 12.0),
        style(12.0, Weight::Regular, Align::Center, theme.muted_text),
    );
}

fn draw_row(painter: &mut Painter, row: &Row, rect: Rect) {
    let text = painter.theme.text;
    match row {
        &Row::Toggle { control, label, on } => {
            painter.hover_background(control, rect);
            row_label(painter, label, rect, text);
            toggle(painter, on, rect.right() - CARD_PADDING, rect.center_y());
            painter.add_hit(control, rect);
        }
        &Row::Volume { percent, enabled } => volume(painter, rect, percent, enabled),
        Row::Choice(choice) => {
            row_label(painter, choice.label, rect, text);
            stepper(painter, choice, rect);
        }
    }
}

fn row_label(painter: &mut Painter, label: &str, row: Rect, color: Color) {
    painter.text(
        label,
        (row.x + CARD_PADDING, row.center_y()),
        style(13.0, Weight::Regular, Align::Left, color),
    );
}

fn toggle(painter: &mut Painter, on: bool, right: f32, center: f32) {
    let theme = painter.theme;
    let track = Rect::new(right - 38.0, center - 10.0, 38.0, 20.0);
    if on {
        painter.pill_switch(true, track, 3.5);
    } else {
        painter
            .canvas
            .stroke_round_rect(track.grow(-0.75), 10.0, 1.5, theme.track);
        painter
            .canvas
            .fill_circle(track.x + 10.0, center, 5.5, theme.muted_text);
    }
}

fn volume(painter: &mut Painter, row: Rect, percent: u8, enabled: bool) {
    const CONTROL: Control = Control::SideToneVolume;
    let theme = painter.theme;
    let center = row.center_y();
    let opacity = if enabled { 1.0 } else { 0.4 };
    let text = with_alpha(theme.text, opacity);
    row_label(painter, VOLUME_LABEL, row, text);

    let left = row.x + VOLUME_LABEL_WIDTH;
    let right = row.right() - CARD_PADDING;
    let track = Rect::new(left, center - 2.0, right - 48.0 - left, 4.0);
    painter.bar(
        track,
        percent,
        with_alpha(theme.accent, opacity),
        with_alpha(theme.track, 0.6 * opacity),
    );
    if enabled {
        let x = track.x + track.width * percent as f32 / 100.0;
        let active = painter.view.hover == Some(CONTROL) || painter.view.dragged_volume.is_some();
        let dot = if active { 6.0 } else { 5.0 };
        for (radius, color) in [
            (9.0, theme.track),
            (8.0, theme.on_accent),
            (dot, theme.accent),
        ] {
            painter.canvas.fill_circle(x, center, radius, color);
        }
        painter.slider = Some(track);
        painter.add_hit(CONTROL, track.grow(13.0));
    }
    painter.text(
        &format!("{percent}%"),
        (right, center),
        style(12.0, Weight::Semibold, Align::Right, text),
    );
}

/// Minus and plus with the value between them.
fn stepper(painter: &mut Painter, choice: &Choice, row: Rect) {
    const BUTTON: f32 = 28.0;
    type Lines = &'static [[(f32, f32); 2]];
    const MINUS: Lines = &[[(-4.5, 0.0), (4.5, 0.0)]];
    const PLUS: Lines = &[[(-4.5, 0.0), (4.5, 0.0)], [(0.0, -4.5), (0.0, 4.5)]];
    const PREVIOUS: Lines = &[[(2.0, -4.5), (-2.5, 0.0)], [(-2.5, 0.0), (2.0, 4.5)]];
    const NEXT: Lines = &[[(-2.0, -4.5), (2.5, 0.0)], [(2.5, 0.0), (-2.0, 4.5)]];

    let theme = painter.theme;
    let center = row.center_y();
    let right = row.right() - CARD_PADDING;
    let (value_width, buttons) = if choice.control == Control::ShutdownList {
        let minutes = painter.view.shutdown_minutes();
        let available = |control| shutdown_step(control, minutes).is_some();
        let (less, more) = (Control::ShutdownLess, Control::ShutdownMore);
        let buttons = [
            (less, available(less), MINUS),
            (more, available(more), PLUS),
        ];
        (60.0, buttons)
    } else {
        let previous = (Control::PresetPrevious, true, PREVIOUS);
        (110.0, [previous, (Control::PresetNext, true, NEXT)])
    };
    let lefts = [right - value_width - 2.0 * BUTTON, right - BUTTON];
    for ((control, available, lines), left) in buttons.into_iter().zip(lefts) {
        let button = Rect::new(left, center - BUTTON / 2.0, BUTTON, BUTTON);
        if available {
            painter.hover_background(control, button);
            painter.add_hit(control, button);
        }
        let color = with_alpha(theme.text, if available { 1.0 } else { 0.3 });
        for line in lines {
            let points = line.map(|(x, y)| (left + BUTTON / 2.0 + x, center + y));
            painter.canvas.stroke_line(&points, 1.5, color);
        }
    }
    painter.fitted_text(
        &choice.value,
        (right - BUTTON - value_width / 2.0, center),
        value_width,
        style(12.0, Weight::Semibold, Align::Center, theme.text),
    );
}

fn footer(painter: &mut Painter, y: f32) {
    let theme = painter.theme;
    let startup = Rect::new(PADDING, y, STARTUP_WIDTH, FOOTER_HEIGHT);
    let quit = Rect::new(WIDTH - PADDING - 60.0, y, 60.0, FOOTER_HEIGHT);
    let center = startup.center_y();

    painter.hover_background(Control::Startup, startup);
    let check = Rect::new(startup.x + CARD_PADDING, center - 8.0, 16.0, 16.0);
    if painter.view.start_at_login {
        painter.canvas.fill_round_rect(check, 4.0, theme.accent);
        painter.check_mark(check.x + 8.0, center, theme.on_accent);
    } else {
        painter
            .canvas
            .stroke_round_rect(check.grow(-0.75), 4.0, 1.5, theme.track);
    }
    let label = painter.view.look.startup_label();
    painter.text(
        label,
        (check.right() + 10.0, center),
        style(12.0, Weight::Regular, Align::Left, theme.muted_text),
    );
    painter.add_hit(Control::Startup, startup);

    painter.hover_background(Control::Quit, quit);
    painter.text(
        "Quit",
        (quit.x + quit.width / 2.0, center),
        style(12.0, Weight::Regular, Align::Center, theme.muted_text),
    );
    painter.add_hit(Control::Quit, quit);
}
