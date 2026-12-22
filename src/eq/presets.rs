//! User presets are in `presets/<name>.json`. `equalizer.json` has the chosen one and whether
//! the headset got it.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver},
};

use serde::{Deserialize, Serialize};

use super::BANDS;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    /// In dB, lowest band first.
    pub bands: [f32; BANDS],
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Choice {
    pub preset: Option<String>,
    #[serde(default)]
    pub on_headset: bool,
}

/// In whole dB.
const BUILT_IN: [(&str, [i8; BANDS]); 5] = [
    ("Flat", [0; BANDS]),
    ("Bass", [5, 5, 4, 2, 1, 0, 0, 0, 0, 0]),
    ("Treble", [0, 0, 0, 0, 0, 1, 2, 3, 5, 5]),
    ("Lively", [4, 3, 2, 0, -1, -1, 0, 2, 3, 4]),
    ("Voice", [-3, -2, 0, 1, 3, 4, 3, 2, 0, -1]),
];

pub fn folder() -> PathBuf {
    let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("HyperXCompanion")
}

fn preset_folder() -> PathBuf {
    folder().join("presets")
}

fn choice_file() -> PathBuf {
    folder().join("equalizer.json")
}

/// A file name that can't leave the preset folder.
fn file_name(preset: &str) -> String {
    let kept: String = preset.chars().filter(|c| !"/\\:\0".contains(*c)).collect();
    format!("{}.json", kept.trim_start_matches('.'))
}

fn built_in() -> impl Iterator<Item = Preset> {
    BUILT_IN.iter().map(|(name, bands)| Preset {
        name: name.to_string(),
        bands: bands.map(f32::from),
    })
}

/// Warns about damaged files and skips them.
fn read(path: &Path) -> Option<Preset> {
    let text = fs::read_to_string(path).ok()?;
    serde_json::from_str(&text)
        .map_err(|error| eprintln!("Skipped the preset {}: {error}", path.display()))
        .ok()
}

/// User presets win over built-in ones.
pub fn find(name: &str) -> Option<Preset> {
    read(&preset_folder().join(file_name(name)))
        .or_else(|| built_in().find(|preset| preset.name == name))
}

fn user_presets() -> Vec<Preset> {
    let Ok(entries) = fs::read_dir(preset_folder()) else {
        return Vec::new();
    };
    let mut presets: Vec<Preset> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .filter_map(|path| read(&path))
        .collect();
    presets.sort_by_cached_key(|preset| preset.name.clone());
    presets
}

/// Built-in ones first, unless a user preset has the same name.
pub fn every_preset() -> Vec<Preset> {
    let mut presets: Vec<Preset> = built_in().collect();
    for preset in user_presets() {
        match presets.iter_mut().find(|known| known.name == preset.name) {
            Some(known) => *known = preset,
            None => presets.push(preset),
        }
    }
    presets
}

pub fn chosen() -> Choice {
    let path = choice_file();
    let Ok(text) = fs::read_to_string(&path) else {
        return Choice::default();
    };
    serde_json::from_str(&text).unwrap_or_else(|error| {
        eprintln!("Ignored the preset choice in {}: {error}", path.display());
        Choice::default()
    })
}

pub fn save_choice(choice: &Choice) -> std::io::Result<()> {
    let path = choice_file();
    fs::create_dir_all(folder())?;
    fs::write(path, serde_json::to_string_pretty(choice)?)
}

pub struct Watcher {
    _watching: notify::RecommendedWatcher,
    changes: Receiver<()>,
}

impl Watcher {
    pub fn new() -> notify::Result<Self> {
        use notify::{Event, EventKind, RecursiveMode, Watcher as _};

        let (presets, choice) = (preset_folder(), choice_file());
        // A folder that doesn't exist can't be watched.
        let _ = fs::create_dir_all(&presets);
        let (sender, changes) = channel();
        let mut watching = notify::recommended_watcher(move |event: notify::Result<Event>| {
            let Ok(event) = event else { return };
            let edits = matches!(
                event.kind,
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
            );
            let ours = |path: &PathBuf| path.starts_with(&presets) || *path == choice;
            if edits && event.paths.iter().any(ours) {
                let _ = sender.send(());
            }
        })?;
        watching.watch(&folder(), RecursiveMode::Recursive)?;
        Ok(Self {
            _watching: watching,
            changes,
        })
    }

    /// Whether anything changed since the last call.
    pub fn changed(&self) -> bool {
        self.changes.try_iter().count() > 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_preset_file_stays_in_its_folder() {
        assert_eq!(file_name("../../evil"), "evil.json");
        assert_eq!(file_name(r"C:\evil"), "Cevil.json");
        assert_eq!(file_name("Bass"), "Bass.json");
    }

    #[test]
    fn built_in_presets_stay_within_the_gain_range() {
        for preset in built_in() {
            assert!(preset
                .bands
                .iter()
                .all(|gain| super::super::GAIN.contains(gain)));
        }
    }

    #[test]
    fn a_choice_without_its_sync_state_is_sent_again() {
        let choice: Choice = serde_json::from_str(r#"{"preset": "Voice"}"#).unwrap();
        assert_eq!(choice.preset.as_deref(), Some("Voice"));
        assert!(!choice.on_headset);
    }
}
