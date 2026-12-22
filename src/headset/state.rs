//! What is known about a headset.

use std::time::Duration;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeadsetState {
    pub vendor: u16,
    pub product: u16,
    pub name: Option<String>,
    /// The headset itself, not just its dongle.
    pub online: Option<bool>,
    pub battery: Option<u8>,
    pub power: Option<Power>,
    pub mic_muted: Option<bool>,
    /// Zero means never.
    pub idle_off: Option<Duration>,
    pub side_tone: Option<bool>,
    /// 0 to 250 on every model.
    pub side_tone_level: Option<u8>,
    pub surround: Option<bool>,
    pub voice_prompts: Option<bool>,
    pub playback_muted: Option<bool>,
    pub noise_gate: Option<bool>,
    /// Kept by the app. Headsets can't report their equalizer.
    pub eq_preset: Option<String>,
    pub eq_presets: Vec<String>,
    pub can: Abilities,
}

impl HeadsetState {
    pub fn new(vendor: u16, product: u16, name: Option<String>) -> Self {
        Self {
            vendor,
            product,
            name,
            ..Self::default()
        }
    }

    pub fn apply(&mut self, update: &Update) {
        match *update {
            Update::Online(on) => self.online = Some(on),
            Update::Battery(percent) => self.battery = Some(percent),
            Update::Power(power) => self.power = Some(power),
            Update::MicMuted(muted) => self.mic_muted = Some(muted),
            Update::IdleOff(delay) => self.idle_off = Some(delay),
            Update::SideTone(on) => self.side_tone = Some(on),
            Update::SideToneLevel(level) => self.side_tone_level = Some(level),
            Update::Surround(on) => self.surround = Some(on),
            Update::VoicePrompts(on) => self.voice_prompts = Some(on),
            Update::PlaybackMuted(muted) => self.playback_muted = Some(muted),
            Update::NoiseGate(on) => self.noise_gate = Some(on),
            Update::EqPreset(ref name) => self.eq_preset = Some(name.clone()),
        }
    }
}

/// A new value, reported by the headset or wanted by the user.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    Online(bool),
    Battery(u8),
    Power(Power),
    MicMuted(bool),
    IdleOff(Duration),
    SideTone(bool),
    SideToneLevel(u8),
    Surround(bool),
    VoicePrompts(bool),
    PlaybackMuted(bool),
    NoiseGate(bool),
    EqPreset(String),
}

impl Update {
    /// `None` for values that can't be set.
    pub fn setting(&self) -> Option<Setting> {
        Some(match self {
            Self::MicMuted(_) => Setting::MicMute,
            Self::IdleOff(_) => Setting::IdleOff,
            Self::SideTone(_) => Setting::SideTone,
            Self::SideToneLevel(_) => Setting::SideToneLevel,
            Self::Surround(_) => Setting::Surround,
            Self::VoicePrompts(_) => Setting::VoicePrompts,
            Self::PlaybackMuted(_) => Setting::PlaybackMute,
            Self::NoiseGate(_) => Setting::NoiseGate,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    MicMute,
    IdleOff,
    SideTone,
    SideToneLevel,
    Surround,
    VoicePrompts,
    PlaybackMute,
    NoiseGate,
}

impl Setting {
    pub fn name(self) -> &'static str {
        match self {
            Self::MicMute => "microphone mute",
            Self::IdleOff => "automatic shutdown",
            Self::SideTone => "side tone",
            Self::SideToneLevel => "side tone volume",
            Self::Surround => "surround sound",
            Self::VoicePrompts => "voice prompts",
            Self::PlaybackMute => "playback mute",
            Self::NoiseGate => "noise gate",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Abilities {
    pub mic_mute: bool,
    pub surround: bool,
    pub side_tone: bool,
    pub idle_off: bool,
    pub side_tone_level: bool,
    pub voice_prompts: bool,
    pub playback_mute: bool,
    pub equalizer: bool,
    pub noise_gate: bool,
}

impl Abilities {
    pub fn of(settings: impl IntoIterator<Item = Setting>) -> Self {
        let mut can = Self::default();
        for setting in settings {
            *match setting {
                Setting::MicMute => &mut can.mic_mute,
                Setting::IdleOff => &mut can.idle_off,
                Setting::SideTone => &mut can.side_tone,
                Setting::SideToneLevel => &mut can.side_tone_level,
                Setting::Surround => &mut can.surround,
                Setting::VoicePrompts => &mut can.voice_prompts,
                Setting::PlaybackMute => &mut can.playback_mute,
                Setting::NoiseGate => &mut can.noise_gate,
            } = true;
        }
        can
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    OnBattery,
    Charging,
    Full,
    Fault,
}
