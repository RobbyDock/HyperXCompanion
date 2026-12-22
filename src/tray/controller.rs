//! Panel state and input. Knows nothing about windows.

use std::time::{Duration, Instant};

use hyperx_companion::headset::{HeadsetState, Update};
use winit::keyboard::{Key, ModifiersState, NamedKey};

use super::{
    canvas::{Canvas, Fonts, Rect},
    look::Look,
    panel::{self, Control, Drawing, HitArea, OpenList, View},
    theme::Theme,
};

/// How long to show a change the headset has not confirmed.
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(8);
/// Headsets round the volume to their own steps.
const VOLUME_TOLERANCE: u8 = 6;
const COMMAND: ModifiersState = if cfg!(target_os = "macos") {
    ModifiersState::SUPER
} else {
    ModifiersState::CONTROL
};

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    None,
    Redraw,
    Change(Update),
    ToggleStartup,
    Hide,
    Quit,
}

/// Not confirmed by the headset yet.
struct PendingChange {
    event: Update,
    since: Instant,
}

#[derive(Default)]
pub struct Controller {
    look: Look,
    /// As the headset last reported it.
    reported: Option<HeadsetState>,
    pending: Vec<PendingChange>,
    hits: Vec<HitArea>,
    slider: Option<Rect>,
    list: Option<OpenList>,
    pointer: Option<(f32, f32)>,
    hover: Option<Control>,
    focus: Option<Control>,
    dragged_volume: Option<u8>,
}

impl Controller {
    pub fn reported(&self) -> Option<&HeadsetState> {
        self.reported.as_ref()
    }

    /// Includes unconfirmed changes, so controls react right away.
    pub fn displayed(&self) -> Option<HeadsetState> {
        let mut device = self.reported.clone()?;
        for change in &self.pending {
            device.apply(&change.event);
        }
        Some(device)
    }

    pub fn set_device(&mut self, state: Option<HeadsetState>) {
        self.reported = state;
        let Some(device) = &self.reported else {
            self.pending.clear();
            return;
        };
        let connected = device.online == Some(true);
        self.pending.retain(|change| {
            !is_reported(&change.event, device)
                || (connected
                    && change.since.elapsed() < CONFIRM_TIMEOUT
                    && !is_confirmed(&change.event, device))
        });
    }

    pub fn draw(
        &mut self,
        fonts: &Fonts,
        theme: &Theme,
        scale: f32,
        start_at_login: bool,
    ) -> Canvas {
        let device = self.displayed();
        let view = View {
            look: self.look,
            device: device.as_ref(),
            start_at_login,
            hover: self.hover,
            focus: self.focus,
            dragged_volume: self.dragged_volume,
            list: self.list,
        };
        let Drawing {
            canvas,
            hits,
            slider,
        } = view.draw(fonts, theme, scale);
        self.hits = hits;
        self.slider = slider;
        canvas
    }

    /// Call when the panel opens or closes.
    pub fn reset_input(&mut self) {
        self.pointer = None;
        self.hover = None;
        self.focus = None;
        self.dragged_volume = None;
        self.list = None;
    }

    pub fn hovers_control(&self) -> bool {
        self.hover.is_some()
    }

    pub fn move_pointer(&mut self, x: f32, y: f32) -> Action {
        self.pointer = Some((x, y));
        let hover = self.control_at_pointer();
        let volume = match (self.dragged_volume, self.slider) {
            (Some(_), Some(slider)) => Some(panel::volume_at(x, slider)),
            (volume, _) => volume,
        };
        if hover == self.hover && volume == self.dragged_volume {
            return Action::None;
        }
        self.hover = hover;
        self.dragged_volume = volume;
        Action::Redraw
    }

    pub fn pointer_left(&mut self) -> Action {
        self.pointer = None;
        self.hover = None;
        Action::Redraw
    }

    pub fn press_mouse(&mut self) -> Action {
        self.focus = None;
        match (self.control_at_pointer(), self.pointer, self.slider) {
            (Some(Control::SideToneVolume), Some((x, _)), Some(slider)) => {
                self.dragged_volume = Some(panel::volume_at(x, slider));
                Action::Redraw
            }
            (Some(control), ..) => self.activate(control),
            (None, ..) if self.list.take().is_some() => Action::Redraw,
            (None, ..) => Action::None,
        }
    }

    pub fn release_mouse(&mut self) -> Action {
        match self.dragged_volume.take() {
            Some(percent) => self.change(panel::volume_event(percent)),
            None => Action::None,
        }
    }

    pub fn scroll(&mut self, lines: f32) -> Action {
        if lines == 0.0 {
            return Action::None;
        }
        if let Some((list, device)) = self.list.zip(self.displayed()) {
            self.list = Some(panel::scroll_list(list, -lines.signum() as i16, &device));
            return Action::Redraw;
        }
        if self.hover == Some(Control::SideToneVolume) {
            self.step_volume(lines.signum() as i16)
        } else {
            Action::None
        }
    }

    pub fn press_key(&mut self, key: &Key, modifiers: ModifiersState) -> Action {
        match key {
            Key::Character(letter) if modifiers == COMMAND && letter.eq_ignore_ascii_case("q") => {
                Action::Quit
            }
            Key::Named(NamedKey::Escape) if self.list.take().is_some() => Action::Redraw,
            Key::Named(NamedKey::Escape) => Action::Hide,
            Key::Named(arrow @ (NamedKey::ArrowUp | NamedKey::ArrowDown)) => {
                self.move_focus(*arrow == NamedKey::ArrowUp)
            }
            Key::Named(NamedKey::Tab) => self.move_focus(modifiers.shift_key()),
            Key::Named(NamedKey::Enter | NamedKey::Space) => self
                .focus
                .map_or(Action::None, |control| self.activate(control)),
            Key::Named(arrow @ (NamedKey::ArrowLeft | NamedKey::ArrowRight))
                if self.focus == Some(Control::SideToneVolume) =>
            {
                self.step_volume(if *arrow == NamedKey::ArrowRight {
                    1
                } else {
                    -1
                })
            }
            _ => Action::None,
        }
    }

    fn activate(&mut self, control: Control) -> Action {
        match control {
            Control::Quit => Action::Quit,
            Control::Startup => Action::ToggleStartup,
            _ => {
                let Some(device) = self.displayed() else {
                    return Action::None;
                };
                let list = panel::list_for(control, &device);
                if list.is_some() || self.list.is_some() {
                    self.list = list;
                    self.focus = None;
                }
                match panel::event_for(control, &device) {
                    Some(event) => self.change(event),
                    None => Action::Redraw,
                }
            }
        }
    }

    fn change(&mut self, event: Update) -> Action {
        self.pending.retain(|change| {
            std::mem::discriminant(&change.event) != std::mem::discriminant(&event)
        });
        self.pending.push(PendingChange {
            event: event.clone(),
            since: Instant::now(),
        });
        Action::Change(event)
    }

    fn step_volume(&mut self, steps: i16) -> Action {
        let Some(device) = self.displayed() else {
            return Action::None;
        };
        let current = panel::volume_percent(&device) as i16;
        // Snap to 5, since headsets round in their own way.
        let percent = ((current + 2) / 5 + steps) * 5;
        self.change(panel::volume_event(percent.clamp(0, 100) as u8))
    }

    fn control_at_pointer(&self) -> Option<Control> {
        let (x, y) = self.pointer?;
        self.hits
            .iter()
            .find(|hit| hit.rect.contains(x, y))
            .map(|hit| hit.control)
    }

    fn move_focus(&mut self, backwards: bool) -> Action {
        let count = self.hits.len();
        if count == 0 {
            return Action::None;
        }
        // In a list, start from the current value.
        let start = self.focus.or_else(|| {
            let (list, device) = self.list.zip(self.displayed())?;
            panel::chosen_option(list, &device)
        });
        let current = self.hits.iter().position(|hit| Some(hit.control) == start);
        let next = match (current, backwards) {
            (None, false) => 0,
            (None, true) => count - 1,
            (Some(index), false) => (index + 1) % count,
            (Some(index), true) => (index + count - 1) % count,
        };
        self.focus = Some(self.hits[next].control);
        Action::Redraw
    }
}

/// Some headsets never report a setting. The panel keeps showing what was picked.
fn is_reported(event: &Update, device: &HeadsetState) -> bool {
    match event {
        Update::SideTone(_) => device.side_tone.is_some(),
        Update::SideToneLevel(_) => device.side_tone_level.is_some(),
        Update::MicMuted(_) => device.mic_muted.is_some(),
        Update::VoicePrompts(_) => device.voice_prompts.is_some(),
        Update::Surround(_) => device.surround.is_some(),
        Update::PlaybackMuted(_) => device.playback_muted.is_some(),
        Update::NoiseGate(_) => device.noise_gate.is_some(),
        Update::IdleOff(_) => device.idle_off.is_some(),
        _ => true,
    }
}

fn is_confirmed(event: &Update, device: &HeadsetState) -> bool {
    if let Update::SideToneLevel(volume) = event {
        return device
            .side_tone_level
            .is_some_and(|current| current.abs_diff(*volume) <= VOLUME_TOLERANCE);
    }
    let mut changed = device.clone();
    changed.apply(event);
    changed == *device
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray::test_headset;

    fn open(device: HeadsetState) -> Controller {
        open_as(Look::Windows, device)
    }

    fn open_as(look: Look, device: HeadsetState) -> Controller {
        let mut controller = Controller {
            look,
            ..Default::default()
        };
        controller.set_device(Some(device));
        draw(&mut controller);
        controller
    }

    fn draw(controller: &mut Controller) {
        controller.draw(&Fonts::load(), &Theme::dark(), 1.0, true);
    }

    fn point_at(controller: &mut Controller, control: Control) {
        let rect = controller
            .hits
            .iter()
            .find(|hit| hit.control == control)
            .unwrap_or_else(|| panic!("{control:?} is not shown"))
            .rect;
        controller.move_pointer(rect.x + rect.width / 2.0, rect.center_y());
    }

    fn click(controller: &mut Controller, control: Control) -> Action {
        point_at(controller, control);
        let action = controller.press_mouse();
        match controller.release_mouse() {
            Action::None => action,
            released => released,
        }
    }

    fn side_tone_shown(controller: &Controller) -> Option<bool> {
        controller.displayed().unwrap().side_tone
    }

    #[test]
    fn a_click_shows_at_once_and_stays_until_the_headset_confirms() {
        let mut controller = open(test_headset());
        let action = click(&mut controller, Control::SideTone);
        assert_eq!(action, Action::Change(Update::SideTone(false)));
        assert_eq!(side_tone_shown(&controller), Some(false));

        // An old report must not flip the switch back.
        controller.set_device(Some(test_headset()));
        assert_eq!(side_tone_shown(&controller), Some(false));

        let mut confirmed = test_headset();
        confirmed.side_tone = Some(false);
        controller.set_device(Some(confirmed));
        // A later change on the headset counts.
        controller.set_device(Some(test_headset()));
        assert_eq!(side_tone_shown(&controller), Some(true));
    }

    #[test]
    fn unconfirmed_changes_are_dropped_after_a_while_and_at_power_off() {
        let mut controller = open(test_headset());
        click(&mut controller, Control::SideTone);
        controller.pending[0].since = Instant::now()
            .checked_sub(CONFIRM_TIMEOUT)
            .expect("the system runs longer than the timeout");
        controller.set_device(Some(test_headset()));
        assert_eq!(side_tone_shown(&controller), Some(true));

        click(&mut controller, Control::SideTone);
        let mut off = test_headset();
        off.online = Some(false);
        controller.set_device(Some(off));
        assert_eq!(side_tone_shown(&controller), Some(true));
    }

    #[test]
    fn a_setting_the_headset_never_reports_stays_as_chosen() {
        let mut silent = test_headset();
        silent.side_tone = None;
        let mut controller = open(silent.clone());
        click(&mut controller, Control::SideTone);
        controller.pending[0].since = Instant::now()
            .checked_sub(CONFIRM_TIMEOUT)
            .expect("the system runs longer than the timeout");
        controller.set_device(Some(silent));
        assert_eq!(side_tone_shown(&controller), Some(true));
        controller.set_device(None);
        assert!(controller.pending.is_empty());
    }

    #[test]
    fn dragging_the_slider_sends_one_change_at_the_end() {
        let mut controller = open(test_headset());
        point_at(&mut controller, Control::SideToneVolume);
        assert_eq!(controller.press_mouse(), Action::Redraw);
        assert_eq!(controller.move_pointer(1000.0, 0.0), Action::Redraw);
        assert_eq!(
            controller.release_mouse(),
            Action::Change(Update::SideToneLevel(250))
        );
        assert_eq!(controller.release_mouse(), Action::None);

        // Rounded by the headset, but still confirmed.
        let mut rounded = test_headset();
        rounded.side_tone_level = Some(245);
        controller.set_device(Some(rounded));
        assert!(controller.pending.is_empty());
    }

    #[test]
    fn volume_steps_stop_at_both_ends() {
        let mut device = test_headset();
        device.side_tone_level = Some(250);
        let mut controller = open(device);
        assert_eq!(controller.scroll(1.0), Action::None, "pointer elsewhere");
        point_at(&mut controller, Control::SideToneVolume);
        assert_eq!(
            controller.scroll(1.0),
            Action::Change(Update::SideToneLevel(250))
        );
        assert_eq!(
            controller.scroll(-1.0),
            Action::Change(Update::SideToneLevel(238))
        );
    }

    #[test]
    fn panel_works_with_the_keyboard_alone() {
        let key = |name| Key::Named(name);
        let mut controller = open(test_headset());
        assert_eq!(
            controller.press_key(&key(NamedKey::Enter), ModifiersState::empty()),
            Action::None
        );
        controller.press_key(&key(NamedKey::Tab), ModifiersState::empty());
        assert_eq!(
            controller.press_key(&key(NamedKey::Space), ModifiersState::empty()),
            Action::Change(Update::SideTone(false))
        );
        controller.press_key(&key(NamedKey::Tab), ModifiersState::empty());
        assert_eq!(
            controller.press_key(&key(NamedKey::ArrowRight), ModifiersState::empty()),
            Action::Change(Update::SideToneLevel(138))
        );
        assert_eq!(
            controller.press_key(&key(NamedKey::ArrowLeft), ModifiersState::empty()),
            Action::Change(Update::SideToneLevel(125))
        );
        // Wraps around.
        controller.press_key(&key(NamedKey::Tab), ModifiersState::SHIFT);
        controller.press_key(&key(NamedKey::Tab), ModifiersState::SHIFT);
        assert_eq!(
            controller.press_key(&key(NamedKey::Enter), ModifiersState::empty()),
            Action::Quit
        );
        assert_eq!(
            controller.press_key(&key(NamedKey::Escape), ModifiersState::empty()),
            Action::Hide
        );
    }

    #[test]
    fn app_controls_work_without_a_headset() {
        let mut controller = Controller::default();
        draw(&mut controller);
        assert_eq!(
            click(&mut controller, Control::Startup),
            Action::ToggleStartup
        );
        assert_eq!(click(&mut controller, Control::Quit), Action::Quit);
        assert!(controller.hovers_control());
        assert_eq!(controller.pointer_left(), Action::Redraw);
        assert!(!controller.hovers_control());
        assert_eq!(controller.press_mouse(), Action::None);
    }

    #[test]
    fn equalizer_presets_are_stepped_through_in_a_circle() {
        let mut device = test_headset();
        device.can.equalizer = true;
        device.eq_presets = vec!["Flat".into(), "Voice".into()];
        device.eq_preset = Some("Voice".into());
        let mut controller = open(device);
        let preset = |name: &str| Action::Change(Update::EqPreset(name.into()));
        assert_eq!(click(&mut controller, Control::PresetNext), preset("Flat"));
        assert_eq!(
            click(&mut controller, Control::PresetPrevious),
            preset("Voice")
        );
    }

    /// A switch reacts at once, waits for the headset, then settles.
    #[test]
    fn every_setting_is_shown_until_confirmed() {
        let mut device = test_headset();
        device.can.noise_gate = true;
        device.can.surround = true;
        device.can.playback_mute = true;
        device.noise_gate = Some(false);
        device.surround = Some(false);
        device.playback_muted = Some(false);
        device.mic_muted = Some(false);
        for control in [
            Control::SideTone,
            Control::MicMute,
            Control::VoicePrompt,
            Control::NoiseGate,
            Control::SurroundSound,
            Control::PlaybackMute,
            Control::ShutdownLess,
        ] {
            let mut controller = open(device.clone());
            assert!(matches!(click(&mut controller, control), Action::Change(_)));
            let changed = controller.displayed().unwrap();
            assert_ne!(changed, device, "{control:?}");

            controller.set_device(Some(device.clone()));
            assert_eq!(controller.displayed().unwrap(), changed, "{control:?}");
            controller.set_device(Some(changed));
            assert!(controller.pending.is_empty(), "{control:?}");
        }
    }

    #[test]
    fn reopening_the_panel_forgets_pointer_and_focus() {
        let mut controller = open(test_headset());
        point_at(&mut controller, Control::SideToneVolume);
        controller.press_mouse();
        controller.press_key(&Key::Named(NamedKey::Tab), ModifiersState::empty());
        controller.reset_input();
        assert!(!controller.hovers_control());
        assert_eq!(controller.release_mouse(), Action::None);
        assert_eq!(
            controller.press_key(&Key::Named(NamedKey::Enter), ModifiersState::empty()),
            Action::None
        );
    }

    #[test]
    fn idle_time_is_chosen_from_a_list() {
        for look in [Look::Mac, Look::Gnome] {
            let mut controller = open_as(look, test_headset());
            assert_eq!(
                click(&mut controller, Control::ShutdownList),
                Action::Redraw
            );
            draw(&mut controller);
            assert_eq!(
                click(&mut controller, Control::ShutdownOption(60)),
                Action::Change(Update::IdleOff(Duration::from_secs(60 * 60)))
            );
            // The list is closed and everything else works again.
            draw(&mut controller);
            point_at(&mut controller, Control::Quit);
        }
    }

    #[test]
    fn a_list_closes_without_a_change() {
        let mut controller = open_as(Look::Gnome, test_headset());
        click(&mut controller, Control::ShutdownList);
        draw(&mut controller);
        controller.move_pointer(1.0, 1.0);
        assert_eq!(controller.press_mouse(), Action::Redraw);
        draw(&mut controller);

        click(&mut controller, Control::ShutdownList);
        draw(&mut controller);
        let escape = Key::Named(NamedKey::Escape);
        let none = ModifiersState::empty();
        assert_eq!(controller.press_key(&escape, none), Action::Redraw);
        assert_eq!(controller.press_key(&escape, none), Action::Hide);
        assert!(controller.pending.is_empty());
    }

    #[test]
    fn a_list_works_with_the_keyboard() {
        let mut controller = open_as(Look::Mac, test_headset());
        controller.focus = Some(Control::ShutdownList);
        let key = |controller: &mut Controller, name| {
            let action = controller.press_key(&Key::Named(name), ModifiersState::empty());
            draw(controller);
            action
        };
        key(&mut controller, NamedKey::Enter);
        key(&mut controller, NamedKey::ArrowUp);
        key(&mut controller, NamedKey::ArrowUp);
        assert_eq!(
            key(&mut controller, NamedKey::Enter),
            Action::Change(Update::IdleOff(Duration::from_secs(10 * 60)))
        );
    }

    #[test]
    fn the_quit_shortcut_needs_its_modifier() {
        let mut controller = open(test_headset());
        let key = Key::Character("q".into());
        assert_eq!(controller.press_key(&key, COMMAND), Action::Quit);
        let none = ModifiersState::empty();
        assert_eq!(controller.press_key(&key, none), Action::None);
    }
}
