//! The Linux design, modeled on GNOME settings.

use super::{
    paint::{style, Painter},
    Control, Row, View,
};
use crate::tray::{
    canvas::{Align, Rect, Weight},
    theme::with_alpha,
};

pub const WIDTH: f32 = 340.0;
pub const RADIUS: f32 = 18.0;
const PADDING: f32 = 16.0;
const CARD_WIDTH: f32 = WIDTH - 2.0 * PADDING;
const CARD_PADDING: f32 = 14.0;
const CARD_RADIUS: f32 = 12.0;
const CARD_GAP: f32 = 12.0;
const HEADER_HEIGHT: f32 = 104.0;
const PHOTO_SIZE: f32 = 84.0;
const ROW_HEIGHT: f32 = 45.0;
const VOLUME_HEIGHT: f32 = 68.0;
const MESSAGE_HEIGHT: f32 = 84.0;
const FOOTER_HEIGHT: f32 = 46.0;

fn row_height(row: &Row) -> f32 {
    match row {
        Row::Volume { .. } => VOLUME_HEIGHT,
        _ => ROW_HEIGHT,
    }
}

fn card_height(rows: &[Row]) -> f32 {
    rows.iter().map(row_height).sum()
}

pub fn height(view: &View) -> f32 {
    let groups = view.groups();
    let body: f32 = if groups.is_empty() {
        MESSAGE_HEIGHT + CARD_GAP
    } else {
        groups.iter().map(|rows| card_height(rows) + CARD_GAP).sum()
    };
    HEADER_HEIGHT + body + FOOTER_HEIGHT
}

pub fn draw(painter: &mut Painter) {
    header(painter);
    let mut y = HEADER_HEIGHT;
    let groups = painter.view.groups();
    if groups.is_empty() {
        let frame = card(painter, y, MESSAGE_HEIGHT);
        message(painter, frame);
        y += MESSAGE_HEIGHT + CARD_GAP;
    }
    for rows in groups {
        let frame = card(painter, y, card_height(&rows));
        let mut top = y;
        for (index, row) in rows.iter().enumerate() {
            if index > 0 {
                painter.separator(frame.x, frame.right(), top);
            }
            let height = row_height(row);
            draw_row(painter, row, Rect::new(PADDING, top, CARD_WIDTH, height));
            top += height;
        }
        y = top + CARD_GAP;
    }
    footer(painter, y);
}

fn card(painter: &mut Painter, y: f32, height: f32) -> Rect {
    let theme = painter.theme;
    let frame = Rect::new(PADDING, y, CARD_WIDTH, height);
    painter
        .canvas
        .fill_round_rect(frame, CARD_RADIUS, theme.card);
    painter
        .canvas
        .stroke_round_rect(frame.grow(-0.5), CARD_RADIUS, 1.0, theme.separator);
    frame
}

fn header(painter: &mut Painter) {
    let theme = painter.theme;
    let center = HEADER_HEIGHT / 2.0;
    let photo = (PADDING + PHOTO_SIZE / 2.0 - 4.0, center);
    if painter.view.connected_device().is_some() {
        painter.glow(photo, PHOTO_SIZE, PHOTO_SIZE * 0.6);
    }
    painter.portrait(photo, PHOTO_SIZE);

    let left = PADDING + PHOTO_SIZE + 8.0;
    let right = WIDTH - PADDING;
    let has_battery = painter
        .view
        .connected_device()
        .is_some_and(|device| device.battery.is_some());
    let top = center - if has_battery { 23.0 } else { 10.0 };
    let name = painter.name();
    painter.fitted_text(
        &name,
        (left, top),
        right - left,
        style(15.0, Weight::Semibold, Align::Left, theme.text),
    );
    painter.status_with_dot((left, top + 21.0), 12.0);
    painter.battery(
        Rect::new(left, top + 43.0, right - left - 40.0, 6.0),
        right,
        style(12.0, Weight::Semibold, Align::Right, theme.muted_text),
    );
}

fn message(painter: &mut Painter, card: Rect) {
    let (title, hint) = painter.message();
    let theme = painter.theme;
    let center = card.center_y();
    painter.text(
        title,
        (WIDTH / 2.0, center - 11.0),
        style(14.0, Weight::Semibold, Align::Center, theme.text),
    );
    painter.fitted_text(
        hint,
        (WIDTH / 2.0, center + 12.0),
        CARD_WIDTH - 2.0 * CARD_PADDING,
        style(12.0, Weight::Regular, Align::Center, theme.muted_text),
    );
}

fn draw_row(painter: &mut Painter, row: &Row, rect: Rect) {
    let center = rect.center_y();
    let right = rect.right() - CARD_PADDING;
    match row {
        &Row::Toggle { control, label, on } => {
            painter.hover_background(control, rect.grow(-1.0));
            row_label(painter, label, rect);
            painter.pill_switch(on, Rect::new(right - 44.0, center - 12.0, 44.0, 24.0), 3.0);
            painter.add_hit(control, rect);
        }
        &Row::Volume { percent, enabled } => volume(painter, rect, percent, enabled),
        Row::Choice(choice) => {
            row_label(painter, choice.label, rect);
            painter.drop_down(choice, right, center, 28.0);
        }
    }
}

fn row_label(painter: &mut Painter, label: &str, row: Rect) {
    let color = painter.theme.text;
    painter.text(
        label,
        (row.x + CARD_PADDING, row.center_y()),
        style(13.0, Weight::Semibold, Align::Left, color),
    );
}

fn volume(painter: &mut Painter, row: Rect, percent: u8, enabled: bool) {
    let theme = painter.theme;
    let opacity = if enabled { 1.0 } else { 0.4 };
    let width = row.width - 2.0 * CARD_PADDING;
    let title = Rect::new(row.x + CARD_PADDING, row.y + 9.0, width, 22.0);
    painter.volume_title(
        title,
        percent,
        (
            with_alpha(theme.text, opacity),
            with_alpha(theme.muted_text, opacity),
        ),
    );

    let track = Rect::new(title.x, row.y + 45.0, width, 4.0);
    painter.bar(
        track,
        percent,
        with_alpha(theme.accent, opacity),
        with_alpha(theme.track, opacity),
    );
    if enabled {
        let x = track.x + track.width * percent as f32 / 100.0;
        let center = track.center_y();
        // Without a rim the white knob disappears on white cards.
        painter.canvas.fill_circle(x, center, 10.0, theme.separator);
        painter.canvas.fill_circle(x, center, 9.0, theme.on_accent);
        painter.slider = Some(track);
        painter.add_hit(Control::SideToneVolume, track.grow(11.0));
    }
}

fn footer(painter: &mut Painter, y: f32) {
    let theme = painter.theme;
    let center = y + 15.0;
    let startup = Rect::new(PADDING, center - 17.0, 200.0, 34.0);
    painter.hover_background(Control::Startup, startup);
    painter.pill_switch(
        painter.view.start_at_login,
        Rect::new(startup.x + 4.0, center - 10.0, 36.0, 20.0),
        2.5,
    );
    let label = painter.view.look.startup_label();
    painter.text(
        label,
        (startup.x + 52.0, center),
        style(12.0, Weight::Regular, Align::Left, theme.muted_text),
    );
    painter.add_hit(Control::Startup, startup);

    let quit = Rect::new(WIDTH - PADDING - 56.0, center - 16.0, 56.0, 32.0);
    let background = if painter.view.hover == Some(Control::Quit) {
        theme.hover
    } else {
        theme.button
    };
    painter.canvas.fill_round_rect(quit, 16.0, background);
    painter.text(
        "Quit",
        (quit.x + quit.width / 2.0, center),
        style(13.0, Weight::Semibold, Align::Center, theme.text),
    );
    painter.add_hit(Control::Quit, quit);
}
