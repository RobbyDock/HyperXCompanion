//! Sound and mute on Linux.

use std::{
    sync::{atomic::AtomicBool, Arc},
    time::{Duration, Instant},
};

use enigo::{Enigo, Key};

use super::{keyboard, press};
use crate::sound::{pactl, SoundRouter};
use crate::{headset::HeadsetState, monitor::SystemHooks, trace};

/// How long the desktop gets to react to the first key press.
const KEY_TIMEOUT: Duration = Duration::from_millis(500);

const KEY_CHECK: Duration = Duration::from_millis(20);

pub struct LinuxHooks {
    mute: Option<SystemMute<PulseMicrophone>>,
    audio: SoundRouter,
}

impl LinuxHooks {
    pub fn new(
        use_mute_key: bool,
        follow_headset: Arc<AtomicBool>,
        fallback: Option<String>,
    ) -> Self {
        let keyboard = if use_mute_key { keyboard() } else { None };
        Self {
            mute: keyboard.map(|keyboard| SystemMute::new(PulseMicrophone { keyboard })),
            audio: SoundRouter::new(follow_headset, fallback),
        }
    }
}

impl SystemHooks for LinuxHooks {
    fn headset_updated(&mut self, was_muted: Option<bool>, device: &HeadsetState) {
        if let Some(mute) = &mut self.mute {
            mute.sync(was_muted, device.mic_muted);
        }
        self.audio.sync(device);
    }

    fn idle(&mut self, device: &HeadsetState) {
        if self.audio.was_toggled() {
            self.audio.sync(device);
        }
    }
}

trait Microphone {
    /// `None` if the system can't tell.
    fn is_muted(&self) -> Option<bool>;
    fn set_muted(&mut self, muted: bool);
    fn press_mute_key(&mut self);
}

struct PulseMicrophone {
    keyboard: Enigo,
}

impl Microphone for PulseMicrophone {
    fn is_muted(&self) -> Option<bool> {
        let reply = pactl(&["get-source-mute", "@DEFAULT_SOURCE@"]).ok()?;
        // Reads "Mute: yes" or "Mute: no".
        let answer = reply.split_once(':')?.1.trim();
        ["no", "yes"]
            .iter()
            .position(|word| *word == answer)
            .map(|at| at == 1)
    }

    fn set_muted(&mut self, muted: bool) {
        let flag = ["0", "1"][usize::from(muted)];
        if let Err(error) = pactl(&["set-source-mute", "@DEFAULT_SOURCE@", flag]) {
            eprintln!("Could not set the system mute: {error}");
        }
    }

    fn press_mute_key(&mut self) {
        press(&mut self.keyboard, Key::MicMute);
    }
}

/// Presses MicMute to keep the system in step, so desktops show their own mute indicator.
/// Only on a mismatch: some headsets follow the system mute, and with an extra press the two
/// would keep toggling each other.
struct SystemMute<M> {
    microphone: M,
    /// Found out at the first press. If the key does nothing, the mute is also set directly.
    key_works: Option<bool>,
}

impl<M: Microphone> SystemMute<M> {
    fn new(microphone: M) -> Self {
        Self {
            microphone,
            key_works: None,
        }
    }

    fn sync(&mut self, was_muted: Option<bool>, muted: Option<bool>) {
        let (Some(before), Some(muted)) = (was_muted, muted) else {
            return;
        };
        if before == muted {
            return;
        }
        trace!("The headset mute is now {muted}");
        match self.key_works {
            // Does nothing here, but apps may listen for it.
            Some(false) => {
                self.microphone.press_mute_key();
                self.microphone.set_muted(muted);
            }
            _ if self.microphone.is_muted() == Some(muted) => {}
            Some(true) => self.microphone.press_mute_key(),
            None => {
                self.microphone.press_mute_key();
                self.key_works = self.settles_at(muted);
                if self.key_works == Some(false) {
                    trace!("MicMute does nothing here; setting the system mute directly");
                    self.microphone.set_muted(muted);
                }
            }
        }
    }

    /// `None` if the system never says.
    fn settles_at(&self, muted: bool) -> Option<bool> {
        let give_up = Instant::now() + KEY_TIMEOUT;
        let mut heard = false;
        while Instant::now() < give_up {
            match self.microphone.is_muted() {
                Some(now) if now == muted => return Some(true),
                Some(_) => heard = true,
                None => {}
            }
            std::thread::sleep(KEY_CHECK);
        }
        heard.then_some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeMicrophone {
        muted: bool,
        key_works: bool,
        presses: u32,
    }

    impl Microphone for FakeMicrophone {
        fn is_muted(&self) -> Option<bool> {
            Some(self.muted)
        }
        fn set_muted(&mut self, muted: bool) {
            self.muted = muted;
        }
        fn press_mute_key(&mut self) {
            self.presses += 1;
            if self.key_works {
                self.muted = !self.muted;
            }
        }
    }

    fn system(muted: bool, key_works: bool) -> SystemMute<FakeMicrophone> {
        SystemMute::new(FakeMicrophone {
            muted,
            key_works,
            presses: 0,
        })
    }

    #[test]
    fn the_system_follows_whether_the_key_works_or_not() {
        for key_works in [true, false] {
            let mut system = system(false, key_works);
            for muted in [true, false, true] {
                system.sync(Some(!muted), Some(muted));
                assert_eq!(system.microphone.muted, muted);
            }
            assert_eq!(system.microphone.presses, 3);
        }
    }

    #[test]
    fn no_press_when_the_system_agrees_already() {
        let mut system = system(true, true);
        system.sync(Some(false), Some(true));
        system.sync(None, Some(false));
        system.sync(Some(true), Some(true));
        assert_eq!(system.microphone.presses, 0);
        assert!(system.microphone.muted);
    }
}
