//! Offers to install the udev rule. Without a terminal it also asks for the sudo password.

use std::{
    env, fs,
    io::{self, IsTerminal, Write},
    process::{Command, Stdio},
    time::Duration,
};

use dialog::{Choice, DialogBox};

pub const RULE: &str = include_str!("../99-hyperx-companion.rules");
/// Where it goes, and where if that fails.
const PACKAGED: &str = "/usr/lib/udev/rules.d/99-hyperx-companion.rules";
const LOCAL: &str = "/etc/udev/rules.d/99-hyperx-companion.rules";
/// Set it to 1 or true to skip the check.
const SKIP: &str = "HYPERXCOMPANION_NO_AUTO_UDEV";
const TITLE: &str = "HyperXCompanion";
const WITHOUT_RULE: &str = "Without the current udev rule the headset may not be found.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    Nothing,
    Unreadable,
    Other,
    Current,
}

pub fn installed(path: &str, rule: &str) -> Installed {
    match fs::read_to_string(path) {
        Ok(found) if found.trim() == rule.trim() => Installed::Current,
        Ok(_) => Installed::Other,
        Err(error) if error.kind() == io::ErrorKind::NotFound => Installed::Nothing,
        Err(_) => Installed::Unreadable,
    }
}

/// sudo starts the app again to ask for the password, so that comes first.
pub fn check() {
    let helper = env::var_os("SUDO_ASKPASS");
    if helper.is_some() && helper == env::current_exe().ok().map(Into::into) {
        answer_password_question();
    }
    if matches!(env::var(SKIP).as_deref(), Ok("1" | "true")) {
        println!("Skipping the udev rule check, as {SKIP} is set.");
        return;
    }
    let packaged = installed(PACKAGED, RULE);
    let local = installed(LOCAL, RULE);
    crate::trace!("udev rule at {PACKAGED}: {packaged:?}, at {LOCAL}: {local:?}");
    if let Some(offer) = what_to_offer(packaged, local) {
        ask(&offer);
    }
}

/// Writes to `path`, or to `other_path` if that fails.
#[derive(Debug, PartialEq, Eq)]
struct Offer {
    path: &'static str,
    other_path: &'static str,
    question: String,
    if_declined: &'static str,
}

/// Outdated rules are replaced where they are. Missing ones go to the packaged place.
fn what_to_offer(packaged: Installed, local: Installed) -> Option<Offer> {
    let replace = |path, other_path| Offer {
        path,
        other_path,
        question: format!("The udev rule at {path} is outdated. Replace it?"),
        if_declined: WITHOUT_RULE,
    };
    match (packaged, local) {
        (Installed::Current, _) | (_, Installed::Current) => None,
        (Installed::Other | Installed::Unreadable, _) => Some(replace(PACKAGED, LOCAL)),
        (Installed::Nothing, Installed::Other | Installed::Unreadable) => {
            Some(replace(LOCAL, PACKAGED))
        }
        (Installed::Nothing, Installed::Nothing) => Some(Offer {
            path: PACKAGED,
            other_path: LOCAL,
            question: format!("No udev rule found. Install it at {PACKAGED}?"),
            if_declined: "Without the udev rule the headset works only when run as root.",
        }),
    }
}

/// sudo reads it from standard output.
fn answer_password_question() -> ! {
    let password = dialog::Password::new("Password to install the HyperXCompanion udev rule:")
        .title(TITLE)
        .show()
        .expect("a password dialog can be shown");
    println!("{}", password.unwrap_or_default());
    std::process::exit(0)
}

fn in_terminal() -> bool {
    io::stdin().is_terminal()
}

/// In the terminal, or in a dialog without one.
fn ask(offer: &Offer) {
    let accepted = if in_terminal() {
        show_difference(offer.path, RULE);
        print!("{} (y/N): ", offer.question);
        let _ = io::stdout().flush();
        let mut answer = String::new();
        let _ = io::stdin().read_line(&mut answer);
        matches!(answer.trim(), "y" | "Y")
    } else {
        let asked = dialog::Question::new(&offer.question).title(TITLE).show();
        asked.unwrap_or(Choice::No) == Choice::Yes
    };
    if accepted {
        install(offer.path, offer.other_path, RULE);
    } else {
        tell(offer.if_declined);
    }
}

/// Writes to `path`, or to `other_path` if that fails, and reloads udev.
fn install(path: &str, other_path: &str, rule: &str) {
    let quoted = |text: &str| shell_escape::escape(text.to_string().into()).into_owned();
    let write = |target: &str| format!("printf '%s\\n' {} > {}", quoted(rule), quoted(target));
    let script = format!(
        "({} || {}) && udevadm control --reload-rules && udevadm trigger",
        write(path),
        write(other_path)
    );
    let mut sudo = Command::new("sudo");
    if !in_terminal() {
        if let Ok(program) = env::current_exe() {
            sudo.env("SUDO_ASKPASS", program);
        }
        sudo.arg("--askpass");
    }
    let finished = sudo.args(["sh", "-c", &script]).status();
    // udev needs a moment.
    std::thread::sleep(Duration::from_millis(500));
    tell(&match finished {
        Ok(status) if status.success() => format!(
            "Installed the udev rule at {path}.\nReplug the dongle if the headset is not found."
        ),
        Ok(status) => format!("Could not install the rule at {path}: {status}.\n{WITHOUT_RULE}"),
        Err(error) => format!("Could not install the rule at {path}: {error}\n{WITHOUT_RULE}"),
    });
}

fn tell(message: &str) {
    if in_terminal() {
        println!("{message}");
    } else {
        let _ = dialog::Message::new(message).title(TITLE).show();
    }
}

fn show_difference(path: &str, rule: &str) {
    if fs::metadata(path).is_err() {
        return;
    }
    let Ok(mut diff) = Command::new("diff")
        .args(["-u", path, "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
    else {
        return;
    };
    if let Some(mut input) = diff.stdin.take() {
        let _ = input.write_all(rule.as_bytes());
    }
    let Ok(output) = diff.wait_with_output() else {
        return;
    };
    println!("\nChanges to {path}:");
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        println!("{}", coloured(line));
    }
    println!();
}

/// Red for removed, green for added, cyan for positions.
fn coloured(line: &str) -> String {
    let colour = match line.as_bytes().first() {
        Some(b'-') => "31",
        Some(b'+') => "32",
        _ if line.starts_with("@@") => "36",
        _ => return line.to_string(),
    };
    format!("\x1b[{colour}m{line}\x1b[0m")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_installed_rule_is_compared_with_the_shipped_one() {
        let path = env::temp_dir().join(format!("hyperx-companion-{}.rules", std::process::id()));
        let state = || installed(path.to_str().unwrap(), RULE);
        assert_eq!(state(), Installed::Nothing);
        fs::write(&path, "# an older version").unwrap();
        assert_eq!(state(), Installed::Other);
        fs::write(&path, format!("{RULE}\n")).unwrap();
        assert_eq!(state(), Installed::Current);
        fs::remove_file(&path).unwrap();
    }

    #[test]
    fn differences_are_coloured_by_kind() {
        assert_eq!(coloured("--- old"), "\x1b[31m--- old\x1b[0m");
        assert_eq!(coloured("-gone"), "\x1b[31m-gone\x1b[0m");
        assert_eq!(coloured("+++ new"), "\x1b[32m+++ new\x1b[0m");
        assert_eq!(coloured("@@ -1 +1 @@"), "\x1b[36m@@ -1 +1 @@\x1b[0m");
        assert_eq!(coloured(" kept"), " kept");
    }

    #[test]
    fn an_old_rule_is_replaced_where_it_is_and_a_missing_one_is_offered() {
        use Installed::*;
        let target = |packaged, local| what_to_offer(packaged, local).map(|offer| offer.path);
        for other in [Nothing, Unreadable, Other, Current] {
            assert_eq!(target(Current, other), None);
            assert_eq!(target(other, Current), None);
        }
        for local in [Nothing, Unreadable, Other] {
            assert_eq!(target(Other, local), Some(PACKAGED));
            assert_eq!(target(Unreadable, local), Some(PACKAGED));
        }
        assert_eq!(target(Nothing, Other), Some(LOCAL));
        assert_eq!(target(Nothing, Unreadable), Some(LOCAL));

        let missing = what_to_offer(Nothing, Nothing).unwrap();
        assert_eq!((missing.path, missing.other_path), (PACKAGED, LOCAL));
        assert!(missing.if_declined.contains("root"));
        let old = what_to_offer(Nothing, Other).unwrap();
        assert_eq!(old.other_path, PACKAGED);
        assert!(old.question.contains(LOCAL) && old.if_declined == WITHOUT_RULE);
    }
}
