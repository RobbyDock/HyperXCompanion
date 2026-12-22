//! Headsets forget their preset at power off, so send it again when they come back.

use crate::{
    eq::presets::{self, Watcher},
    headset::Headset,
    trace,
};

pub struct EqualizerSync {
    watcher: Watcher,
    /// The headset was on and has the preset.
    up_to_date: bool,
    in_use: bool,
}

impl EqualizerSync {
    pub fn new() -> Option<Self> {
        let watcher = Watcher::new()
            .map_err(|error| eprintln!("Preset changes won't be noticed: {error}"))
            .ok()?;
        Some(Self {
            watcher,
            up_to_date: false,
            in_use: false,
        })
    }

    /// A new headset gets the preset once it is on.
    pub fn attach(&mut self, headset: &mut dyn Headset) {
        self.in_use = headset.state().can.equalizer;
        if self.in_use {
            show_presets(headset);
            // Earlier changes are already in the state.
            self.watcher.changed();
            self.up_to_date = false;
        }
    }

    pub fn reload_if_changed(&self, headset: &mut dyn Headset) {
        if self.in_use && self.watcher.changed() {
            show_presets(headset);
        }
    }

    /// Failed sends are tried again next time.
    pub fn push_after_reconnect(&mut self, headset: &mut dyn Headset) {
        if !self.in_use {
            return;
        }
        let online = headset.state().online == Some(true);
        let sent = !online || self.up_to_date || send_choice(headset);
        self.up_to_date = online && sent;
    }
}

/// Returns whether the headset has the preset now.
fn send_choice(headset: &mut dyn Headset) -> bool {
    let choice = presets::chosen();
    let Some(name) = choice.preset.filter(|_| !choice.on_headset) else {
        return true;
    };
    trace!("Sending the preset '{name}' to the headset");
    choose(headset, &name)
        .map_err(|error| eprintln!("{error}"))
        .is_ok()
}

/// A headset that is off gets it once it is back on.
pub fn choose(headset: &mut dyn Headset, name: &str) -> Result<(), String> {
    let state = headset.state();
    if !state.can.equalizer {
        return Err("This headset has no equalizer".to_string());
    }
    let on = state.online == Some(true);
    let sent = if on {
        let preset = presets::find(name).ok_or_else(|| format!("No preset is named '{name}'"))?;
        headset.send_equalizer(&preset.bands)
    } else {
        Ok(())
    };
    let on_headset = on && sent.is_ok();
    let state = headset.state_mut();
    state.eq_preset = Some(name.to_string());
    let choice = presets::Choice {
        preset: Some(name.to_string()),
        on_headset,
    };
    if let Err(error) = presets::save_choice(&choice) {
        eprintln!("Could not save the preset choice: {error}");
    }
    sent
}

fn show_presets(headset: &mut dyn Headset) {
    let choice = presets::chosen();
    let state = headset.state_mut();
    state.eq_presets = presets::every_preset()
        .into_iter()
        .map(|preset| preset.name)
        .collect();
    state.eq_preset = choice.preset;
}
