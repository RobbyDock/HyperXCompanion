//! Some headsets forget their settings at power off. This remembers what the user chose and
//! puts it back.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::headset::{HeadsetState, Update};

/// Headsets round the volume to their own steps.
const VOLUME_TOLERANCE: u8 = 6;
/// Some reset again right after turning on, so check more than once.
const CHECKS: u8 = 2;

/// `None` means the user never touched it, so leave it alone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SavedSettings {
    pub side_tone: Option<bool>,
    pub side_tone_level: Option<u8>,
    pub voice_prompts: Option<bool>,
    pub idle_off_minutes: Option<u8>,
    pub surround: Option<bool>,
    pub noise_gate: Option<bool>,
}

impl SavedSettings {
    fn load_from(path: &Path) -> Self {
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => {
                if error.kind() != io::ErrorKind::NotFound {
                    eprintln!("Could not read {}: {error}", path.display());
                }
                return Self::default();
            }
        };
        serde_json::from_str(&text).unwrap_or_else(|error| {
            eprintln!("Ignored damaged settings in {}: {error}", path.display());
            Self::default()
        })
    }

    /// Writes a temporary file first, so a crash can't leave half a file.
    fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        let temporary = path.with_extension("json.tmp");
        fs::write(&temporary, serde_json::to_string_pretty(self)?)?;
        fs::rename(&temporary, path)
    }

    /// Everything but mute.
    fn record(&mut self, event: &Update) {
        match event {
            Update::SideTone(on) => self.side_tone = Some(*on),
            Update::SideToneLevel(volume) => self.side_tone_level = Some(*volume),
            Update::VoicePrompts(on) => self.voice_prompts = Some(*on),
            Update::IdleOff(delay) => self.idle_off_minutes = Some((delay.as_secs() / 60) as u8),
            Update::Surround(on) => self.surround = Some(*on),
            Update::NoiseGate(on) => self.noise_gate = Some(*on),
            _ => (),
        }
    }

    /// What has to change to match the saved settings.
    fn changes_for(&self, device: &HeadsetState) -> Vec<Update> {
        let differs = |supported: bool, saved: Option<bool>, current: Option<bool>| {
            saved.filter(|_| supported && saved != current)
        };
        let shutdown = self
            .idle_off_minutes
            .map(|minutes| Duration::from_secs(minutes as u64 * 60))
            .filter(|delay| device.can.idle_off && device.idle_off != Some(*delay));
        let volume = self.side_tone_level.filter(|saved| {
            device.can.side_tone_level
                && device
                    .side_tone_level
                    .is_none_or(|current| current.abs_diff(*saved) > VOLUME_TOLERANCE)
        });
        [
            volume.map(Update::SideToneLevel),
            differs(device.can.side_tone, self.side_tone, device.side_tone).map(Update::SideTone),
            differs(
                device.can.voice_prompts,
                self.voice_prompts,
                device.voice_prompts,
            )
            .map(Update::VoicePrompts),
            shutdown.map(Update::IdleOff),
            differs(device.can.surround, self.surround, device.surround).map(Update::Surround),
            differs(device.can.noise_gate, self.noise_gate, device.noise_gate)
                .map(Update::NoiseGate),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    NotNeeded,
    /// It just turned on and was just read.
    Now,
    /// Read it again first.
    AfterReading,
}

pub struct SettingsKeeper {
    path: Option<PathBuf>,
    saved: SavedSettings,
    /// The power on that was checked last.
    checked_start: Option<u32>,
    checks_left: u8,
}

impl SettingsKeeper {
    pub fn load() -> Self {
        let folder = dirs::config_dir().map(|folder| folder.join("HyperXCompanion"));
        Self::load_from(folder.map(|folder| folder.join("settings.json")))
    }

    /// Without a path nothing is saved.
    pub fn load_from(path: Option<PathBuf>) -> Self {
        let saved = path.as_deref().map(SavedSettings::load_from);
        Self {
            path,
            saved: saved.unwrap_or_default(),
            checked_start: None,
            checks_left: 0,
        }
    }

    /// Call when a headset is found.
    pub fn meet_headset(&mut self) {
        self.checked_start = None;
        self.checks_left = 0;
    }

    pub fn remember(&mut self, event: &Update) {
        let before = self.saved.clone();
        self.saved.record(event);
        if self.saved == before {
            return;
        }
        if let Some(path) = &self.path {
            if let Err(error) = self.saved.save_to(path) {
                eprintln!("Could not save settings to {}: {error}", path.display());
            }
        }
    }

    /// `start` counts how often the headset turned on.
    pub fn check(&mut self, start: u32, state: &HeadsetState) -> Check {
        if self.saved == SavedSettings::default() || state.online != Some(true) {
            return Check::NotNeeded;
        }
        if self.checked_start != Some(start) {
            self.checked_start = Some(start);
            self.checks_left = CHECKS;
            return Check::Now;
        }
        if self.checks_left > 0 {
            Check::AfterReading
        } else {
            Check::NotNeeded
        }
    }

    /// What has to change to match the saved settings. Uses up one check.
    pub fn lost_settings(&mut self, state: &HeadsetState) -> Vec<Update> {
        if state.online != Some(true) {
            return Vec::new();
        }
        self.checks_left = self.checks_left.saturating_sub(1);
        self.saved.changes_for(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headset() -> HeadsetState {
        let mut device = HeadsetState::new(0, 0, None);
        device.can.side_tone = true;
        device.can.side_tone_level = true;
        device.can.idle_off = true;
        device
    }

    #[test]
    fn restores_side_tone_after_a_reset() {
        let saved = SavedSettings {
            side_tone: Some(true),
            ..Default::default()
        };
        let mut device = headset();
        device.side_tone = Some(false);
        assert!(matches!(
            saved.changes_for(&device)[..],
            [Update::SideTone(true)]
        ));
        device.side_tone = Some(true);
        assert!(saved.changes_for(&device).is_empty());
    }

    #[test]
    fn leaves_untouched_and_unsupported_settings_alone() {
        let mut device = headset();
        device.side_tone = Some(false);
        assert!(SavedSettings::default().changes_for(&device).is_empty());

        let saved = SavedSettings {
            surround: Some(true),
            ..Default::default()
        };
        assert!(saved.changes_for(&device).is_empty());
    }

    #[test]
    fn accepts_a_volume_rounded_by_the_headset() {
        let saved = SavedSettings {
            side_tone_level: Some(50),
            ..Default::default()
        };
        let mut device = headset();
        device.side_tone_level = Some(45);
        assert!(saved.changes_for(&device).is_empty());
        device.side_tone_level = Some(0);
        assert_eq!(saved.changes_for(&device).len(), 1);
    }

    #[test]
    fn remembered_settings_survive_a_restart() {
        let folder = std::env::temp_dir().join(format!("hyperx-companion-{}", std::process::id()));
        let path = folder.join("settings.json");
        let mut keeper = SettingsKeeper::load_from(Some(path.clone()));
        keeper.remember(&Update::SideTone(true));
        keeper.remember(&Update::MicMuted(true));

        let reloaded = SavedSettings::load_from(&path);
        assert_eq!(reloaded.side_tone, Some(true));

        fs::write(&path, "not json").unwrap();
        assert_eq!(SavedSettings::load_from(&path), SavedSettings::default());
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn every_remembered_setting_is_restored() {
        let mut device = headset();
        device.can.voice_prompts = true;
        device.can.surround = true;
        device.can.noise_gate = true;
        let changes = [
            Update::SideTone(true),
            Update::SideToneLevel(125),
            Update::VoicePrompts(false),
            Update::IdleOff(Duration::from_secs(30 * 60)),
            Update::Surround(true),
            Update::NoiseGate(true),
        ];
        let mut keeper = SettingsKeeper::load_from(None);
        for change in &changes {
            keeper.remember(change);
        }
        device.online = Some(true);
        let restored = keeper.lost_settings(&device);
        assert_eq!(restored.len(), changes.len());
        assert!(changes.iter().all(|change| restored.contains(change)));
    }

    #[test]
    fn a_headset_is_checked_twice_each_time_it_turns_on() {
        let mut keeper = SettingsKeeper::load_from(None);
        let mut device = headset();
        device.online = Some(true);
        assert_eq!(keeper.check(1, &device), Check::NotNeeded, "nothing saved");

        keeper.remember(&Update::SideTone(true));
        for start in [1, 2] {
            assert_eq!(keeper.check(start, &device), Check::Now);
            keeper.lost_settings(&device);
            assert_eq!(keeper.check(start, &device), Check::AfterReading);
            keeper.lost_settings(&device);
            assert_eq!(keeper.check(start, &device), Check::NotNeeded);
        }
        device.online = Some(false);
        assert_eq!(keeper.check(3, &device), Check::NotNeeded);
    }
}
