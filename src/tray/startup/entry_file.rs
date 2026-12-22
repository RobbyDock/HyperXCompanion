//! Autostart file: a desktop entry on Linux, a launch agent on macOS.
#![cfg_attr(target_os = "windows", allow(dead_code))]

use std::{
    fs, io,
    path::{Path, PathBuf},
};

#[derive(Clone, Copy)]
struct Format {
    render: fn(executable: &str, enabled: bool) -> String,
    /// Only in the file while autostart is off.
    disabled_mark: &'static str,
}

const DESKTOP_ENTRY: Format = Format {
    render: desktop_entry,
    disabled_mark: "Hidden=true",
};
const LAUNCH_AGENT: Format = Format {
    render: launch_agent,
    disabled_mark: "<false/>",
};

fn desktop_entry(executable: &str, enabled: bool) -> String {
    let mut quoted = String::new();
    for character in executable.chars() {
        match character {
            '%' => quoted.push_str("%%"),
            // Escaped twice, for the quotes and for the string.
            '"' | '`' | '$' => quoted.extend(["\\\\", character.encode_utf8(&mut [0; 4])]),
            '\\' => quoted.push_str(r"\\\\"),
            _ => quoted.push(character),
        }
    }
    format!(
        "[Desktop Entry]\nType=Application\nName=HyperXCompanion\nExec=\"{quoted}\"\n\
         Icon=audio-headset\nTerminal=false\nHidden={}\n",
        !enabled
    )
}

fn launch_agent(executable: &str, enabled: bool) -> String {
    let escaped = executable
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>HyperXCompanion</string>
    <key>ProgramArguments</key>
    <array>
        <string>{escaped}</string>
    </array>
    <key>RunAtLoad</key>
    <{enabled}/>
</dict>
</plist>
"#
    )
}

fn entry() -> Option<(PathBuf, Format)> {
    if cfg!(target_os = "macos") {
        let path = dirs::home_dir()?.join("Library/LaunchAgents/HyperXCompanion.plist");
        Some((path, LAUNCH_AGENT))
    } else {
        let path = dirs::config_dir()?.join("autostart/hyperx-companion.desktop");
        Some((path, DESKTOP_ENTRY))
    }
}

fn is_enabled_in(path: &Path, format: Format) -> bool {
    fs::read_to_string(path).is_ok_and(|text| !text.contains(format.disabled_mark))
}

/// Writes "off" too, or it would look like a first run.
fn write(path: &Path, format: Format, executable: &str, enabled: bool) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(path, (format.render)(executable, enabled))
}

pub fn is_enabled() -> bool {
    entry().is_some_and(|(path, format)| is_enabled_in(&path, format))
}

pub fn set_enabled(enabled: bool) -> io::Result<()> {
    let (path, format) = entry().ok_or_else(|| io::Error::other("no home folder found"))?;
    let executable = std::env::current_exe()?;
    write(&path, format, &executable.to_string_lossy(), enabled)
}

/// Leaves an existing entry alone. The user may have edited it.
pub fn initialize() -> io::Result<()> {
    match entry() {
        Some((path, _)) if path.exists() => Ok(()),
        _ => set_enabled(true),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_is_stored_in_both_formats() {
        let folder = std::env::temp_dir().join(format!("hyper_startup_{}", std::process::id()));
        for (name, format) in [("entry", DESKTOP_ENTRY), ("agent", LAUNCH_AGENT)] {
            let path = folder.join(name);
            assert!(!is_enabled_in(&path, format));
            for enabled in [true, false, true] {
                write(&path, format, "/opt/app", enabled).unwrap();
                assert_eq!(is_enabled_in(&path, format), enabled);
            }
        }
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn special_characters_in_the_path_are_escaped() {
        let entry = desktop_entry(r#"/my apps/100% "$x"/app"#, true);
        assert!(entry.contains(r#"Exec="/my apps/100%% \\"\\$x\\"/app""#));
        let agent = launch_agent("/a&b/<app>", true);
        assert!(agent.contains("<string>/a&amp;b/&lt;app&gt;</string>"));
    }
}
