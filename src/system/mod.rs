//! What the system does when the headset changes.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::LinuxHooks;

use enigo::{Direction, Enigo, Key, Keyboard, Settings};

use crate::{headset::HeadsetState, monitor::SystemHooks};

fn keyboard() -> Option<Enigo> {
    Enigo::new(&Settings::default())
        .inspect_err(|error| eprintln!("The mute key is not available: {error}"))
        .ok()
}

fn press(keyboard: &mut Enigo, key: Key) {
    if let Err(error) = keyboard.key(key, Direction::Click) {
        eprintln!("Could not press the mute key: {error}");
    }
}

/// Presses F20 on mute and unmute. Few keyboards have that key, so apps can use it as a shortcut.
pub struct MuteKey<Press = Box<dyn FnMut()>> {
    press: Press,
}

impl MuteKey {
    pub fn new(enabled: bool) -> Self {
        let mut keyboard = enabled.then(keyboard).flatten();
        Self {
            press: Box::new(move || {
                if let Some(keyboard) = &mut keyboard {
                    press(keyboard, Key::F20);
                }
            }),
        }
    }
}

impl<Press: FnMut()> SystemHooks for MuteKey<Press> {
    fn headset_updated(&mut self, was_muted: Option<bool>, device: &HeadsetState) {
        if was_muted.is_some() && was_muted != device.mic_muted {
            (self.press)();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_pressed_once_per_mute_change() {
        let mut presses = 0;
        let mut key = MuteKey {
            press: || presses += 1,
        };
        let device = HeadsetState {
            mic_muted: Some(true),
            ..Default::default()
        };
        key.headset_updated(None, &device);
        key.headset_updated(Some(false), &device);
        key.headset_updated(Some(true), &device);
        assert_eq!(presses, 1);
    }
}
