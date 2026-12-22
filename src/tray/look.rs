//! Each system gets its own panel design.

use super::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Windows,
    Mac,
    Gnome,
}

impl Default for Look {
    fn default() -> Self {
        Self::current()
    }
}

impl Look {
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::Mac
        } else if cfg!(target_os = "linux") {
            Self::Gnome
        } else {
            Self::Windows
        }
    }

    pub fn theme(self, light: bool) -> Theme {
        match (self, light) {
            (Self::Windows, false) => Theme::dark(),
            (Self::Windows, true) => Theme::light(),
            (Self::Mac, false) => Theme::mac_dark(),
            (Self::Mac, true) => Theme::mac_light(),
            (Self::Gnome, false) => Theme::gnome_dark(),
            (Self::Gnome, true) => Theme::gnome_light(),
        }
    }

    pub const fn startup_label(self) -> &'static str {
        match self {
            Self::Windows => "Start with Windows",
            Self::Mac => "Launch at Login",
            Self::Gnome => "Start at login",
        }
    }

    /// macOS Capitalizes Each Word.
    pub fn text(self, label: &str) -> String {
        if self != Self::Mac {
            return label.to_string();
        }
        if label == "Side tone" {
            return "Sidetone".to_string();
        }
        let capitalized = label.split(' ').map(|word| {
            let (first, rest) = word.split_at(word.len().min(1));
            first.to_uppercase() + rest
        });
        capitalized.collect::<Vec<String>>().join(" ")
    }

    /// Heights of the tip and the ends of each arrow.
    pub fn drop_down_arrows(self) -> &'static [(f32, f32)] {
        match self {
            Self::Mac => &[(-5.0, -2.0), (5.0, 2.0)],
            _ => &[(2.0, -1.5)],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_writing_style_of_the_system() {
        assert_eq!(Look::Mac.text("Turn off when idle"), "Turn Off When Idle");
        assert_eq!(Look::Mac.text("Side tone"), "Sidetone");
        assert_eq!(Look::Gnome.text("Side tone"), "Side tone");
    }
}
