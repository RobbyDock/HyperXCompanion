//! Talks to a headset over USB, following its profile.

use std::{
    fmt::Debug,
    thread::sleep,
    time::{Duration, Instant},
};

use super::{
    port::{Line, Port},
    profile::{Editing, Profile, Rhythm, Set},
    Abilities, Headset, HeadsetError, HeadsetState, Heard, Update, PACKET_GAP,
};
use crate::trace;

/// Longest wait for an answer.
const ANSWER_WAIT: Duration = Duration::from_secs(1);
/// How long to wait for late answers after a full read, and how often.
const STRAGGLER_WAIT: Duration = Duration::from_millis(200);
const STRAGGLER_ROUNDS: usize = 8;
/// How often to look for the settings block.
const BLOCK_WAIT: Duration = Duration::from_millis(100);
const BAND_GAP: Duration = Duration::from_millis(3);
/// Reports handled in one go.
const REPORTS_AT_ONCE: usize = 64;
/// Gain is in hundredths of a dB, up to 12 dB either way.
const GAIN_UNIT: f32 = 100.0;
const GAIN_LIMIT: f32 = 1200.0;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reading {
    Answers,
    Announcements,
}

pub struct UsbHeadset {
    line: Line,
    profile: &'static Profile,
    state: HeadsetState,
    power_ons: u32,
    /// Asked everything once, and got anything back.
    asked_all: bool,
    answers: bool,
    block: Option<Vec<u8>>,
}

impl UsbHeadset {
    pub fn new(port: Box<dyn Port>, profile: &'static Profile, mut state: HeadsetState) -> Self {
        state.online = profile.presumed_on.then_some(true);
        state.can = Abilities {
            equalizer: profile.equalizer.is_some(),
            ..Abilities::of(profile.sets.iter().map(|set| set.setting))
        };
        Self {
            line: Line::new(port, &profile.transfer),
            profile,
            state,
            power_ons: 0,
            asked_all: false,
            answers: false,
            block: None,
        }
    }

    /// Only the interface that takes commands answers.
    pub fn passes_test(&mut self) -> bool {
        let question = self
            .profile
            .question(&self.profile.asks[self.profile.test_with]);
        if let Err(_error) = self.line.send(&question) {
            trace!("The interface refused the test: {_error:?}");
            return false;
        }
        sleep(PACKET_GAP);
        match self.line.receive(ANSWER_WAIT) {
            Ok(Some(report)) => !self.understand(&report).is_empty(),
            _ => false,
        }
    }

    fn understand(&mut self, report: &[u8]) -> Vec<Update> {
        if let Editing::Block {
            report_head, find, ..
        } = self.profile.editing
        {
            if report.starts_with(report_head) {
                self.block = find(report).map(<[u8]>::to_vec);
            }
        }
        self.profile.updates_in(report)
    }

    /// Waits for a report, then takes all that are there. Fails only if nothing came in.
    fn take_in(&mut self, patience: Duration, reading: Reading) -> Result<Heard, HeadsetError> {
        let mut heard = Heard::Nothing;
        let mut wait = patience;
        for _ in 0..REPORTS_AT_ONCE {
            let report = match self.line.receive(wait) {
                Ok(Some(report)) => report,
                Err(error) if heard == Heard::Nothing => return Err(error.into()),
                Ok(None) | Err(_) => break,
            };
            wait = Duration::ZERO;
            for update in self.understand(&report) {
                if self.learn(&update, reading) {
                    heard = Heard::CameOn;
                } else if heard == Heard::Nothing {
                    heard = Heard::Changes;
                }
            }
        }
        Ok(heard)
    }

    /// Returns whether the headset just turned on.
    fn learn(&mut self, update: &Update, reading: Reading) -> bool {
        let on = *update == Update::Online(true);
        let announced = on && reading == Reading::Announcements;
        // Counts even if the headset seemed to be on. A quick restart can skip the "off" report.
        if announced || on && !self.is_on() {
            self.power_ons += 1;
        }
        if reading == Reading::Answers && !matches!(update, Update::Online(_)) {
            self.answers = true;
        }
        self.state.apply(update);
        announced
    }

    /// Returns whether there was an answer. A failed read counts as none.
    fn hear_answers(&mut self, patience: Duration) -> bool {
        self.take_in(patience, Reading::Answers)
            .is_ok_and(|heard| heard != Heard::Nothing)
    }

    fn is_on(&self) -> bool {
        self.state.online == Some(true)
    }

    /// For settings that can only be toggled.
    fn flip(&mut self, set: &Set, update: &Update) -> Result<(), String> {
        self.read_all()
            .map_err(|error| format!("Failed to read {}: {error}", set.setting.name()))?;
        let mut wanted = self.state.clone();
        wanted.apply(update);
        if wanted == self.state {
            return Ok(());
        }
        let packet = self.profile.packet(self.profile.set_head, &[set.code]);
        let answer = self.line.send(&packet);
        answer
            .and_then(|()| self.line.receive(ANSWER_WAIT))
            .map(|_| ())
            .map_err(|error| failure("change", set.setting.name(), error))
    }

    /// Always read it again. The buttons on the hardware change it too.
    fn read_block(&mut self, ask: &[u8]) -> Result<Vec<u8>, String> {
        self.block = None;
        self.line
            .send(&self.profile.packet(ask, &[]))
            .map_err(|error| failure("ask for", "the settings", error))?;
        let until = Instant::now() + ANSWER_WAIT;
        while Instant::now() < until {
            self.take_in(BLOCK_WAIT, Reading::Announcements)
                .map_err(|error| failure("read", "the settings", error))?;
            if let Some(block) = self.block.take() {
                return Ok(block);
            }
        }
        Err("The headset did not send its settings".to_string())
    }
}

impl Headset for UsbHeadset {
    fn state(&self) -> &HeadsetState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut HeadsetState {
        &mut self.state
    }

    fn rhythm(&self) -> Rhythm {
        self.profile.rhythm
    }

    fn read_all(&mut self) -> Result<(), HeadsetError> {
        let mut answered = false;
        for ask in self.profile.asks {
            let question = self.profile.question(ask);
            trace!("Asking {question:02X?}");
            self.line.send(&question)?;
            sleep(PACKET_GAP);
            answered |= self.hear_answers(ANSWER_WAIT);
            if !self.is_on() {
                break;
            }
        }
        if self.is_on() {
            for _ in 0..STRAGGLER_ROUNDS {
                if !self.hear_answers(STRAGGLER_WAIT) {
                    break;
                }
                answered = true;
            }
        }
        self.asked_all = true;
        answered.then_some(()).ok_or(HeadsetError::Silent)
    }

    fn listen(&mut self, patience: Duration) -> Result<Heard, HeadsetError> {
        self.take_in(patience, Reading::Announcements)
    }

    fn change(&mut self, update: &Update) -> Result<(), String> {
        let setting = update
            .setting()
            .ok_or_else(|| format!("{update:?} is not a setting"))?;
        let set = self
            .profile
            .sets
            .iter()
            .find(|set| set.setting == setting)
            .ok_or_else(|| format!("This headset does not support changing {}", setting.name()))?;
        if let Some(packet) = set.packet {
            return self
                .line
                .send(&self.profile.packet(&packet(update), &[]))
                .map_err(|error| failure("change", setting.name(), error));
        }
        let [first, second] = (set.value)(update);
        let body = match self.profile.editing {
            Editing::Direct => vec![set.code, first, second],
            Editing::Flip => return self.flip(set, update),
            Editing::Block { ask, .. } => {
                let mut block = self.read_block(ask)?;
                block[usize::from(set.code)] = first;
                block
            }
        };
        self.line
            .send(&self.profile.packet(self.profile.set_head, &body))
            .map_err(|error| failure("change", setting.name(), error))
    }

    fn send_equalizer(&mut self, gains: &[f32]) -> Result<(), String> {
        let code = self
            .profile
            .equalizer
            .ok_or("This headset has no equalizer")?;
        for (band, gain) in (0u8..).zip(gains) {
            let gain = (gain * GAIN_UNIT).clamp(-GAIN_LIMIT, GAIN_LIMIT) as i16;
            let [high, low] = gain.to_be_bytes();
            let packet = self
                .profile
                .packet(self.profile.set_head, &[code, band, high, low]);
            self.line
                .send(&packet)
                .map_err(|error| failure("send", "the equalizer", error))?;
            sleep(BAND_GAP);
        }
        Ok(())
    }

    fn power_ons(&self) -> Option<u32> {
        Some(self.power_ons)
    }

    fn answers_nothing(&self) -> bool {
        self.asked_all && !self.answers
    }
}

fn failure(action: &str, what: &str, error: impl Debug) -> String {
    format!("Failed to {action} {what}: {error:?}")
}
