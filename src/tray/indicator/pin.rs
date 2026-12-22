//! Windows 11 hides new tray icons behind the arrow. This moves ours next to the clock, unless
//! the user has already put it somewhere. The registry key is undocumented.

use std::{env, io, path::Path, thread, time::Duration};

use winreg::{
    enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE},
    RegKey,
};

const ICONS: &str = r"Control Panel\NotifyIconSettings";
const PROGRAM: &str = "ExecutablePath";
/// Missing until the user or an app decides.
const PINNED: &str = "IsPromoted";

/// Windows lists an icon some time after it first shows up.
const TRIES: u32 = 20;
const PAUSE: Duration = Duration::from_millis(500);

/// Debug builds skip this, like auto-start.
pub fn pin_by_default() {
    if cfg!(debug_assertions) {
        return;
    }
    thread::spawn(|| {
        let result = env::current_exe().and_then(|program| {
            let icons = RegKey::predef(HKEY_CURRENT_USER).open_subkey(ICONS)?;
            for _ in 0..TRIES {
                if pin(&icons, &program)? {
                    break;
                }
                thread::sleep(PAUSE);
            }
            Ok(())
        });
        // Windows 10 has no such key.
        if let Err(error) = result.or_else(ignore_missing) {
            eprintln!("Could not pin the tray icon: {error}");
        }
    });
}

fn ignore_missing(error: io::Error) -> io::Result<()> {
    match error.kind() {
        io::ErrorKind::NotFound => Ok(()),
        _ => Err(error),
    }
}

/// Returns whether the icon is listed.
fn pin(icons: &RegKey, program: &Path) -> io::Result<bool> {
    let mut listed = false;
    for name in icons.enum_keys().flatten() {
        let Ok(icon) = icons.open_subkey_with_flags(&name, KEY_READ | KEY_SET_VALUE) else {
            continue;
        };
        let path = icon.get_value::<String, _>(PROGRAM).unwrap_or_default();
        if !is_same(&path, program) {
            continue;
        }
        listed = true;
        if icon.get_raw_value(PINNED).is_err() {
            icon.set_value(PINNED, &1u32)?;
        }
    }
    Ok(listed)
}

/// Windows replaces the start of some paths with a folder ID in braces.
fn is_same(listed: &str, program: &Path) -> bool {
    let program = program.to_string_lossy().to_lowercase();
    let listed = listed.to_lowercase();
    match listed.split_once('}') {
        Some((id, rest)) if id.starts_with('{') => !rest.is_empty() && program.ends_with(rest),
        _ => listed == program,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROGRAM_PATH: &str = r"C:\Program Files\HyperXCompanion\hyperx-companion.exe";

    /// Deleted at the end, even if the test fails.
    struct Icons(RegKey, String);

    impl Icons {
        fn new(test: &str) -> Self {
            let path = format!(
                r"Software\HyperXCompanionTest-{}-{test}",
                std::process::id()
            );
            let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
                .create_subkey(&path)
                .unwrap();
            Self(key, path)
        }

        fn add(&self, name: &str, program: &str, pinned: Option<u32>) {
            let (icon, _) = self.0.create_subkey(name).unwrap();
            icon.set_value(PROGRAM, &program).unwrap();
            if let Some(pinned) = pinned {
                icon.set_value(PINNED, &pinned).unwrap();
            }
        }

        fn pinned(&self, name: &str) -> Option<u32> {
            self.0.open_subkey(name).unwrap().get_value(PINNED).ok()
        }

        fn pin(&self) -> bool {
            pin(&self.0, Path::new(PROGRAM_PATH)).unwrap()
        }
    }

    impl Drop for Icons {
        fn drop(&mut self) {
            let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(&self.1);
        }
    }

    #[test]
    fn pins_only_its_own_new_icon() {
        let icons = Icons::new("new");
        icons.add("other", r"C:\Other\other.exe", None);
        assert!(!icons.pin());
        icons.add("ours", &PROGRAM_PATH.to_uppercase(), None);
        icons.add(
            "short",
            r"{6D809377-6AF0-444B-8957-A3773F02200E}\HyperXCompanion\hyperx-companion.exe",
            None,
        );
        assert!(icons.pin());
        assert_eq!(icons.pinned("ours"), Some(1));
        assert_eq!(icons.pinned("short"), Some(1));
        assert_eq!(icons.pinned("other"), None);
    }

    #[test]
    fn leaves_the_choice_of_the_user_alone() {
        let icons = Icons::new("chosen");
        icons.add("hidden", PROGRAM_PATH, Some(0));
        assert!(icons.pin());
        assert_eq!(icons.pinned("hidden"), Some(0));
    }
}
