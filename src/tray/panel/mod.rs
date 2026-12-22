//! Draws the panel and tells where its controls are.

mod gnome;
mod mac;
mod paint;
mod windows;

use std::time::Duration;

use hyperx_companion::headset::{HeadsetState, Update};

use super::{
    canvas::{Canvas, Fonts, Rect},
    look::Look,
    theme::Theme,
};
use paint::{Painter, VISIBLE_OPTIONS};

const VOLUME_LABEL: &str = "Tone volume";
const VOLUME_SCALE: f32 = 250.0;
const SHUTDOWN_MINUTES: [u8; 8] = [0, 5, 10, 15, 20, 30, 40, 60];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    SideTone,
    SideToneVolume,
    MicMute,
    VoicePrompt,
    SurroundSound,
    PlaybackMute,
    NoiseGate,
    ShutdownLess,
    ShutdownMore,
    PresetPrevious,
    PresetNext,
    ShutdownList,
    PresetList,
    /// In minutes.
    ShutdownOption(u8),
    /// Index of the preset.
    PresetOption(usize),
    Startup,
    Quit,
}

#[derive(Debug, Clone, Copy)]
pub struct HitArea {
    pub control: Control,
    pub rect: Rect,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenList {
    pub control: Control,
    /// The first visible option.
    pub first: usize,
}

struct ListOption {
    control: Control,
    label: String,
    selected: bool,
}

pub struct View<'a> {
    pub look: Look,
    pub device: Option<&'a HeadsetState>,
    pub start_at_login: bool,
    pub hover: Option<Control>,
    pub focus: Option<Control>,
    /// In percent, while dragging.
    pub dragged_volume: Option<u8>,
    pub list: Option<OpenList>,
}

pub struct Drawing {
    pub canvas: Canvas,
    /// In tab order.
    pub hits: Vec<HitArea>,
    /// `None` if it can't be moved.
    pub slider: Option<Rect>,
}

struct Choice {
    control: Control,
    label: &'static str,
    value: String,
}

enum Row {
    Toggle {
        control: Control,
        label: &'static str,
        on: bool,
    },
    Volume {
        percent: u8,
        enabled: bool,
    },
    Choice(Choice),
}

impl View<'_> {
    fn connected_device(&self) -> Option<&HeadsetState> {
        self.device.filter(|device| device.online.unwrap_or(false))
    }

    /// Only what this headset supports.
    fn groups(&self) -> Vec<Vec<Row>> {
        let Some(device) = self.connected_device() else {
            return Vec::new();
        };
        let toggle = |supported: bool, control, label, value: Option<bool>| {
            supported.then_some(Row::Toggle {
                control,
                label,
                on: value.unwrap_or(false),
            })
        };
        let side_tone = vec![
            toggle(
                device.can.side_tone,
                Control::SideTone,
                "Side tone",
                device.side_tone,
            ),
            device.can.side_tone_level.then(|| Row::Volume {
                percent: self
                    .dragged_volume
                    .unwrap_or_else(|| volume_percent(device)),
                enabled: !device.can.side_tone || device.side_tone == Some(true),
            }),
        ];
        let microphone = vec![
            toggle(
                device.can.mic_mute,
                Control::MicMute,
                "Mute microphone",
                device.mic_muted,
            ),
            toggle(
                device.can.noise_gate,
                Control::NoiseGate,
                "Noise gate",
                device.noise_gate,
            ),
        ];
        let headset = vec![
            toggle(
                device.can.surround,
                Control::SurroundSound,
                "Surround sound",
                device.surround,
            ),
            toggle(
                device.can.playback_mute,
                Control::PlaybackMute,
                "Mute playback",
                device.playback_muted,
            ),
            toggle(
                device.can.voice_prompts,
                Control::VoicePrompt,
                "Voice prompts",
                device.voice_prompts,
            ),
            device.can.idle_off.then(|| {
                Row::Choice(Choice {
                    control: Control::ShutdownList,
                    label: "Turn off when idle",
                    value: minutes_label(shutdown_minutes(device)),
                })
            }),
            (device.can.equalizer && !device.eq_presets.is_empty()).then(|| {
                let active = device.eq_preset.clone();
                Row::Choice(Choice {
                    control: Control::PresetList,
                    label: "Equalizer",
                    value: active.unwrap_or_else(|| "None".to_string()),
                })
            }),
        ];
        [side_tone, microphone, headset]
            .into_iter()
            .map(|rows| rows.into_iter().flatten().collect::<Vec<Row>>())
            .filter(|rows| !rows.is_empty())
            .collect()
    }

    fn shutdown_minutes(&self) -> u8 {
        self.device.map_or(0, shutdown_minutes)
    }

    fn options(&self, control: Control) -> Vec<ListOption> {
        let Some(device) = self.connected_device() else {
            return Vec::new();
        };
        if control == Control::ShutdownList {
            let current = shutdown_minutes(device);
            return SHUTDOWN_MINUTES
                .map(|minutes| ListOption {
                    control: Control::ShutdownOption(minutes),
                    label: minutes_label(minutes),
                    selected: minutes == current,
                })
                .into();
        }
        let names = device.eq_presets.iter().enumerate();
        names
            .map(|(index, name)| ListOption {
                control: Control::PresetOption(index),
                label: name.clone(),
                selected: device.eq_preset.as_ref() == Some(name),
            })
            .collect()
    }

    /// In logical units.
    pub fn size(&self) -> (f32, f32) {
        match self.look {
            Look::Windows => (windows::WIDTH, windows::height(self)),
            Look::Mac => (mac::WIDTH, mac::height(self)),
            Look::Gnome => (gnome::WIDTH, gnome::height(self)),
        }
    }

    pub fn draw(&self, fonts: &Fonts, theme: &Theme, scale: f32) -> Drawing {
        let (width, height) = self.size();
        let mut canvas = Canvas::new(width, height, scale);
        let panel = Rect::new(0.0, 0.0, width, height);
        let radius = corner_radius(self.look);
        if radius > 0.0 {
            canvas.fill_round_rect(panel, radius, theme.background);
        } else {
            canvas.clear(theme.background);
        }
        let mut painter = Painter {
            canvas,
            fonts,
            theme,
            view: self,
            hits: Vec::new(),
            slider: None,
            control_radius: 8.0,
        };
        match self.look {
            Look::Windows => windows::draw(&mut painter),
            Look::Mac => {
                painter.control_radius = 6.0;
                mac::draw(&mut painter);
            }
            Look::Gnome => {
                painter.control_radius = 11.0;
                gnome::draw(&mut painter);
            }
        }
        if radius > 0.0 {
            painter
                .canvas
                .stroke_round_rect(panel.grow(-0.5), radius, 1.0, theme.separator);
        }
        painter.open_list(panel);
        Drawing {
            canvas: painter.canvas,
            hits: painter.hits,
            slider: painter.slider,
        }
    }
}

/// Windows rounds the window itself.
pub const fn corner_radius(look: Look) -> f32 {
    match look {
        Look::Windows => 0.0,
        Look::Mac => mac::RADIUS,
        Look::Gnome => gnome::RADIUS,
    }
}

/// The option in use.
pub fn chosen_option(list: OpenList, device: &HeadsetState) -> Option<Control> {
    match list.control {
        Control::ShutdownList => Some(Control::ShutdownOption(shutdown_minutes(device))),
        _ => preset_index(device).map(Control::PresetOption),
    }
}

/// Opens scrolled to the current value.
pub fn list_for(control: Control, device: &HeadsetState) -> Option<OpenList> {
    let current = match control {
        Control::ShutdownList => 0,
        Control::PresetList => preset_index(device).unwrap_or(0),
        _ => return None,
    };
    Some(OpenList {
        control,
        first: current.saturating_sub(VISIBLE_OPTIONS / 2),
    })
}

pub fn scroll_list(list: OpenList, lines: i16, device: &HeadsetState) -> OpenList {
    let count = match list.control {
        Control::PresetList => device.eq_presets.len(),
        _ => SHUTDOWN_MINUTES.len(),
    };
    let first = list
        .first
        .saturating_add_signed(lines as isize)
        .min(count.saturating_sub(VISIBLE_OPTIONS));
    OpenList { first, ..list }
}

/// The volume at `x`, in steps of 5 percent.
pub fn volume_at(x: f32, slider: Rect) -> u8 {
    let fraction = ((x - slider.x) / slider.width).clamp(0.0, 1.0);
    (fraction * 20.0).round() as u8 * 5
}

pub fn volume_percent(device: &HeadsetState) -> u8 {
    let volume = device.side_tone_level.unwrap_or(0) as f32;
    (volume / VOLUME_SCALE * 100.0).round().min(100.0) as u8
}

pub fn volume_event(percent: u8) -> Update {
    Update::SideToneLevel((percent.min(100) as f32 / 100.0 * VOLUME_SCALE).round() as u8)
}

fn shutdown_minutes(device: &HeadsetState) -> u8 {
    device
        .idle_off
        .map_or(0, |delay| (delay.as_secs() / 60) as u8)
}

fn minutes_label(minutes: u8) -> String {
    match minutes {
        0 => "Never".to_string(),
        _ => format!("{minutes} min"),
    }
}

fn shutdown_event(minutes: u8) -> Update {
    Update::IdleOff(Duration::from_secs(minutes as u64 * 60))
}

fn shutdown_step(control: Control, minutes: u8) -> Option<u8> {
    let mut steps = SHUTDOWN_MINUTES.into_iter();
    if control == Control::ShutdownMore {
        steps.find(|step| *step > minutes)
    } else {
        steps.rev().find(|step| *step < minutes)
    }
}

fn preset_index(device: &HeadsetState) -> Option<usize> {
    let active = device.eq_preset.as_ref()?;
    let mut names = device.eq_presets.iter();
    names.position(|name| name == active)
}

fn next_preset(control: Control, device: &HeadsetState) -> Option<String> {
    let names = &device.eq_presets;
    let current = preset_index(device);
    let index = match (current, control) {
        (Some(index), Control::PresetPrevious) => (index + names.len() - 1) % names.len(),
        (Some(index), _) => (index + 1) % names.len(),
        (None, _) => 0,
    };
    names.get(index).cloned()
}

/// What a click on `control` changes.
pub fn event_for(control: Control, device: &HeadsetState) -> Option<Update> {
    let flipped = |value: Option<bool>| !value.unwrap_or(false);
    Some(match control {
        Control::SideTone => Update::SideTone(flipped(device.side_tone)),
        Control::MicMute => Update::MicMuted(flipped(device.mic_muted)),
        Control::VoicePrompt => Update::VoicePrompts(flipped(device.voice_prompts)),
        Control::SurroundSound => Update::Surround(flipped(device.surround)),
        Control::PlaybackMute => Update::PlaybackMuted(flipped(device.playback_muted)),
        Control::NoiseGate => Update::NoiseGate(flipped(device.noise_gate)),
        Control::ShutdownLess | Control::ShutdownMore => {
            shutdown_event(shutdown_step(control, shutdown_minutes(device))?)
        }
        Control::ShutdownOption(minutes) => shutdown_event(minutes),
        Control::PresetOption(index) => Update::EqPreset(device.eq_presets.get(index)?.clone()),
        Control::PresetPrevious | Control::PresetNext => {
            Update::EqPreset(next_preset(control, device)?)
        }
        Control::SideToneVolume
        | Control::ShutdownList
        | Control::PresetList
        | Control::Startup
        | Control::Quit => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::{canvas::Weight, test_headset};

    const LOOKS: [Look; 3] = [Look::Windows, Look::Mac, Look::Gnome];

    /// Supports everything.
    fn full_headset() -> HeadsetState {
        let mut device = test_headset();
        device.can.noise_gate = true;
        device.can.surround = true;
        device.can.playback_mute = true;
        device.can.equalizer = true;
        device.eq_presets = vec!["Flat".into(), "Treble".into()];
        device
    }

    fn view(look: Look, device: Option<&HeadsetState>) -> View<'_> {
        View {
            look,
            device,
            start_at_login: true,
            hover: None,
            focus: None,
            dragged_volume: None,
            list: None,
        }
    }

    fn draw(view: &View) -> Drawing {
        view.draw(&Fonts::load(), &view.look.theme(false), 1.0)
    }

    fn controls(view: &View) -> Vec<Control> {
        draw(view).hits.iter().map(|hit| hit.control).collect()
    }

    fn assert_apart_and_inside(view: &View) {
        let (width, height) = view.size();
        let hits = draw(view).hits;
        assert!(!hits.is_empty());
        for (index, hit) in hits.iter().enumerate() {
            let rect = hit.rect;
            assert!(rect.x >= 0.0 && rect.right() <= width, "{hit:?}");
            assert!(rect.y >= 0.0 && rect.bottom() <= height, "{hit:?}");
            for other in &hits[index + 1..] {
                let apart = rect.right() <= other.rect.x
                    || other.rect.right() <= rect.x
                    || rect.bottom() <= other.rect.y
                    || other.rect.bottom() <= rect.y;
                assert!(apart, "{:?}: {hit:?} overlaps {other:?}", view.look);
            }
        }
    }

    #[test]
    fn controls_stay_inside_the_panel_and_apart() {
        let device = full_headset();
        for look in LOOKS {
            let mut view = view(look, Some(&device));
            assert_apart_and_inside(&view);
            for control in [Control::ShutdownList, Control::PresetList] {
                view.list = list_for(control, &device);
                if look != Look::Windows {
                    assert_apart_and_inside(&view);
                }
            }
            view.device = None;
            view.list = None;
            assert_apart_and_inside(&view);
        }
    }

    #[test]
    fn disconnected_panel_only_offers_app_controls() {
        let mut device = test_headset();
        device.online = Some(false);
        for look in LOOKS {
            let controls = controls(&view(look, Some(&device)));
            assert_eq!(controls, [Control::Startup, Control::Quit]);
        }
    }

    #[test]
    fn only_supported_settings_are_shown() {
        let mut device = test_headset();
        device.can.side_tone_level = false;
        device.can.idle_off = false;
        for look in LOOKS {
            assert_eq!(
                controls(&view(look, Some(&device))),
                [
                    Control::SideTone,
                    Control::MicMute,
                    Control::VoicePrompt,
                    Control::Startup,
                    Control::Quit
                ]
            );
        }
    }

    #[test]
    fn the_glow_matches_the_headset_but_the_switches_stay_the_same() {
        let mut blue = test_headset();
        (blue.vendor, blue.product) = (0x0951, 0x16ED);
        let red = test_headset();
        let theme = Look::Windows.theme(false);
        let pixels = |device| {
            let view = view(Look::Windows, Some(device));
            let drawing = view.draw(&Fonts::load(), &theme, 1.0);
            let switch = drawing.hits[0].rect;
            let at = |x: f32, y: f32| drawing.canvas.pixmap.pixel(x as u32, y as u32).unwrap();
            let on = (switch.x as u32..switch.right() as u32)
                .filter(|&x| at(x as f32, switch.center_y()).red() > 200)
                .count();
            (at(110.0, 20.0), on)
        };
        let ((red_glow, red_switch), (blue_glow, blue_switch)) = (pixels(&red), pixels(&blue));
        assert!(red_glow.red() > red_glow.blue());
        assert!(blue_glow.blue() > blue_glow.red());
        assert!(red_switch > 0);
        assert_eq!(red_switch, blue_switch);
    }

    #[test]
    fn slider_is_locked_while_side_tone_is_off() {
        let mut device = test_headset();
        device.side_tone = Some(false);
        for look in LOOKS {
            let drawing = draw(&view(look, Some(&device)));
            assert!(drawing.slider.is_none());
            assert!(drawing
                .hits
                .iter()
                .all(|hit| hit.control != Control::SideToneVolume));
        }
    }

    #[test]
    fn an_open_list_is_the_only_thing_that_reacts() {
        let device = full_headset();
        let mut view = view(Look::Gnome, Some(&device));
        view.list = list_for(Control::ShutdownList, &device);
        assert_eq!(
            controls(&view),
            SHUTDOWN_MINUTES.map(Control::ShutdownOption)
        );
    }

    #[test]
    fn long_lists_open_at_the_current_value_and_scroll_to_both_ends() {
        let mut device = full_headset();
        device.eq_presets = (0..20).map(|index| format!("Preset {index}")).collect();
        device.eq_preset = Some("Preset 12".into());
        let visible = |list: OpenList| {
            let mut view = view(Look::Mac, Some(&device));
            view.list = Some(list);
            let controls = controls(&view);
            (controls[0], *controls.last().unwrap())
        };
        let list = list_for(Control::PresetList, &device).unwrap();
        let (first, last) = visible(list);
        assert_eq!(first, Control::PresetOption(8));
        assert_eq!(last, Control::PresetOption(15));
        let end = scroll_list(list, 99, &device);
        assert_eq!(visible(end).1, Control::PresetOption(19));
        let start = scroll_list(end, -99, &device);
        assert_eq!(visible(start).0, Control::PresetOption(0));
    }

    #[test]
    fn labels_fit_their_space_on_windows() {
        let fonts = Fonts::load();
        let label = fonts.width(VOLUME_LABEL, 13.0, Weight::Regular);
        assert!(label > 0.0, "no font was found");
        let room = windows::VOLUME_LABEL_WIDTH - windows::CARD_PADDING - 10.0;
        assert!(label <= room, "{label}");
        let startup = fonts.width(Look::Windows.startup_label(), 12.0, Weight::Regular);
        let room = windows::STARTUP_WIDTH - windows::CARD_PADDING - 26.0;
        assert!(startup <= room, "{startup}");
    }

    #[test]
    fn slider_positions_match_the_volume_they_send() {
        let device = test_headset();
        for look in LOOKS {
            let slider = draw(&view(look, Some(&device))).slider.unwrap();
            for percent in (0..=100).step_by(5) {
                let x = slider.x + slider.width * percent as f32 / 100.0;
                assert_eq!(volume_at(x, slider), percent);
                let Update::SideToneLevel(volume) = volume_event(percent) else {
                    panic!("not a volume");
                };
                let device = HeadsetState {
                    side_tone_level: Some(volume),
                    ..Default::default()
                };
                assert_eq!(volume_percent(&device), percent);
            }
        }
    }

    #[test]
    fn idle_time_moves_through_its_steps() {
        let mut device = test_headset();
        let minutes = |control, device: &HeadsetState| match event_for(control, device) {
            Some(Update::IdleOff(delay)) => Some(delay.as_secs() / 60),
            None => None,
            other => panic!("{other:?}"),
        };
        assert_eq!(minutes(Control::ShutdownLess, &device), Some(15));
        assert_eq!(minutes(Control::ShutdownMore, &device), Some(30));
        // Values set elsewhere can be between the steps.
        device.idle_off = Some(Duration::from_secs(7 * 60));
        assert_eq!(minutes(Control::ShutdownLess, &device), Some(5));
        device.idle_off = None;
        assert_eq!(minutes(Control::ShutdownLess, &device), None);
        device.idle_off = Some(Duration::from_secs(60 * 60));
        assert_eq!(minutes(Control::ShutdownMore, &device), None);
    }

    #[test]
    fn switches_send_the_opposite_of_their_state() {
        let device = full_headset();
        for (control, event) in [
            (Control::SideTone, Update::SideTone(false)),
            (Control::MicMute, Update::MicMuted(true)),
            (Control::VoicePrompt, Update::VoicePrompts(false)),
            (Control::SurroundSound, Update::Surround(true)),
            (Control::PlaybackMute, Update::PlaybackMuted(true)),
            (Control::NoiseGate, Update::NoiseGate(true)),
        ] {
            assert_eq!(event_for(control, &device), Some(event));
        }
    }
}
