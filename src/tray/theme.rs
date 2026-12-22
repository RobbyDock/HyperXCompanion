//! Light and dark colors.

use tiny_skia::Color;

use super::look::Look;

/// Windows can have a dark taskbar with light apps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    App,
    Taskbar,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub background: Color,
    pub card: Color,
    pub hover: Color,
    /// Buttons and lists.
    pub button: Color,
    /// Separators and borders.
    pub separator: Color,
    /// Glow behind the photo. Black headsets disappear without it. Windows and GNOME only use
    /// the opacity if the headset has a color of its own.
    pub glow: Color,
    pub track: Color,
    pub text: Color,
    pub muted_text: Color,
    pub accent: Color,
    pub on_accent: Color,
    pub good: Color,
    pub warning: Color,
    pub critical: Color,
}

impl Theme {
    pub fn dark() -> Self {
        Self {
            background: rgb(0x1B1C20),
            card: rgb(0x26272D),
            hover: rgb(0x32343C),
            button: rgb(0x26272D),
            separator: rgb(0x3A3C45),
            glow: with_alpha(rgb(0xE8384D), 0.55),
            track: rgb(0x5A5D69),
            text: rgb(0xF4F4F6),
            muted_text: rgb(0xA6A9B4),
            accent: rgb(0xE8384D),
            on_accent: rgb(0xFFFFFF),
            good: rgb(0x4CCB7F),
            warning: rgb(0xF2B544),
            critical: rgb(0xFF6B5E),
        }
    }

    pub fn light() -> Self {
        Self {
            background: rgb(0xF2F2F5),
            card: rgb(0xFFFFFF),
            hover: rgb(0xE8E8ED),
            button: rgb(0xFFFFFF),
            separator: rgb(0xD8D8DE),
            glow: with_alpha(rgb(0xE8384D), 0.18),
            track: rgb(0x9A9DA8),
            text: rgb(0x1B1C20),
            muted_text: rgb(0x5D606B),
            accent: rgb(0xD42A40),
            on_accent: rgb(0xFFFFFF),
            good: rgb(0x1F9D55),
            warning: rgb(0xC27C0A),
            critical: rgb(0xCF3426),
        }
    }

    pub fn mac_dark() -> Self {
        Self {
            background: rgb(0x2B2930),
            card: rgb(0x2B2930),
            hover: rgb(0x423F49),
            button: rgb(0x3B3842),
            separator: rgb(0x4A4752),
            glow: with_alpha(rgb(0xFFFFFF), 0.16),
            track: rgb(0x5C5966),
            text: rgb(0xF5F5F7),
            muted_text: rgb(0xB3B0BB),
            accent: rgb(0xE6283F),
            good: rgb(0x30D158),
            warning: rgb(0xFFB340),
            critical: rgb(0xFF6961),
            ..Self::dark()
        }
    }

    pub fn mac_light() -> Self {
        Self {
            background: rgb(0xF1F0F4),
            card: rgb(0xF1F0F4),
            hover: rgb(0xE2E1E7),
            button: rgb(0xFFFFFF),
            separator: rgb(0xD3D1D9),
            glow: with_alpha(rgb(0xFFFFFF), 0.8),
            track: rgb(0xB9B7C1),
            text: rgb(0x1D1D1F),
            muted_text: rgb(0x5F5D66),
            good: rgb(0x1A8F4C),
            warning: rgb(0xAD6C06),
            ..Self::light()
        }
    }

    /// The colors of GNOME apps.
    pub fn gnome_dark() -> Self {
        Self {
            background: rgb(0x242424),
            card: rgb(0x303030),
            hover: rgb(0x454545),
            button: rgb(0x3C3C3C),
            separator: rgb(0x444444),
            track: rgb(0x5A5A5A),
            text: rgb(0xFFFFFF),
            muted_text: rgb(0xB6B6B6),
            accent: rgb(0xE62D42),
            good: rgb(0x33D17A),
            warning: rgb(0xF5C211),
            critical: rgb(0xFF7B63),
            ..Self::dark()
        }
    }

    pub fn gnome_light() -> Self {
        Self {
            background: rgb(0xFAFAFA),
            card: rgb(0xFFFFFF),
            hover: rgb(0xE6E6E6),
            button: rgb(0xF0F0F0),
            separator: rgb(0xDADADA),
            track: rgb(0xB4B2AF),
            text: rgb(0x2E2E2E),
            muted_text: rgb(0x5E5C64),
            accent: rgb(0xD92B40),
            good: rgb(0x1F9A5F),
            warning: rgb(0xB06F08),
            critical: rgb(0xC01C28),
            ..Self::light()
        }
    }

    pub fn current(surface: Surface) -> Self {
        Look::current().theme(prefers_light(surface))
    }

    /// Battery levels in the text color.
    pub fn monochrome(self) -> Self {
        Self {
            good: self.text,
            warning: self.text,
            critical: self.text,
            ..self
        }
    }

    pub fn battery(&self, percent: u8) -> Color {
        match percent {
            0..=15 => self.critical,
            16..=35 => self.warning,
            _ => self.good,
        }
    }
}

#[cfg(target_os = "windows")]
fn prefers_light(surface: Surface) -> bool {
    use winreg::{enums::HKEY_CURRENT_USER, RegKey};
    const KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
    let name = match surface {
        Surface::App => "AppsUseLightTheme",
        Surface::Taskbar => "SystemUsesLightTheme",
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(KEY_PATH)
        .and_then(|key| key.get_value::<u32, _>(name))
        .is_ok_and(|value| value != 0)
}

#[cfg(target_os = "macos")]
fn prefers_light(_surface: Surface) -> bool {
    // This value only exists in dark mode.
    std::process::Command::new("defaults")
        .args(["read", "-g", "AppleInterfaceStyle"])
        .output()
        .is_ok_and(|output| !output.status.success())
}

#[cfg(target_os = "linux")]
fn prefers_light(surface: Surface) -> bool {
    is_light(color_scheme().unwrap_or(PREFERS_DARK), surface)
}

#[cfg(target_os = "linux")]
const PREFERS_DARK: u64 = 1;
#[cfg(target_os = "linux")]
const PREFERS_LIGHT: u64 = 2;

/// Without a preference apps are light, but the top bar is usually dark.
#[cfg(target_os = "linux")]
fn is_light(color_scheme: u64, surface: Surface) -> bool {
    match surface {
        Surface::App => color_scheme != PREFERS_DARK,
        Surface::Taskbar => color_scheme == PREFERS_LIGHT,
    }
}

/// Asks the desktop portal.
#[cfg(target_os = "linux")]
fn color_scheme() -> Option<u64> {
    use dbus::{
        arg::{RefArg, Variant},
        blocking::Connection,
    };
    const TIMEOUT: std::time::Duration = std::time::Duration::from_millis(300);
    let connection = Connection::new_session().ok()?;
    let portal = connection.with_proxy(
        "org.freedesktop.portal.Desktop",
        "/org/freedesktop/portal/desktop",
        TIMEOUT,
    );
    let (value,): (Variant<Box<dyn RefArg>>,) = portal
        .method_call(
            "org.freedesktop.portal.Settings",
            "Read",
            ("org.freedesktop.appearance", "color-scheme"),
        )
        .ok()?;
    value.0.as_u64()
}

pub fn rgb(hex: u32) -> Color {
    Color::from_rgba8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255)
}

pub fn with_alpha(mut color: Color, alpha: f32) -> Color {
    color.set_alpha(alpha);
    color
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(first: Color, second: Color) -> f32 {
        let luminance = |color: Color| {
            let linear = |value: f32| {
                if value <= 0.04045 {
                    value / 12.92
                } else {
                    ((value + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(color.red())
                + 0.7152 * linear(color.green())
                + 0.0722 * linear(color.blue())
        };
        let (first, second) = (luminance(first), luminance(second));
        (first.max(second) + 0.05) / (first.min(second) + 0.05)
    }

    /// The limits of WCAG AA.
    #[test]
    fn colors_are_easy_to_tell_apart() {
        let looks = [Look::Windows, Look::Mac, Look::Gnome];
        for theme in looks
            .into_iter()
            .flat_map(|look| [false, true].map(|l| look.theme(l)))
        {
            for background in [theme.background, theme.card, theme.hover, theme.button] {
                assert!(contrast(theme.text, background) >= 4.5);
                assert!(contrast(theme.muted_text, background) >= 4.5);
            }
            assert!(contrast(theme.accent, theme.card) >= 3.0);
            for percent in [5, 30, 90] {
                assert!(contrast(theme.battery(percent), theme.background) >= 3.0);
            }
        }
    }

    #[test]
    fn battery_color_warns_when_low() {
        let theme = Theme::dark();
        assert_eq!(theme.battery(15), theme.critical);
        assert_eq!(theme.battery(16), theme.warning);
        assert_eq!(theme.battery(36), theme.good);
        assert_eq!(theme.monochrome().battery(15), theme.text);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn desktop_without_a_preference_gets_a_dark_taskbar_and_light_apps() {
        assert!(is_light(0, Surface::App) && !is_light(0, Surface::Taskbar));
        assert!(is_light(PREFERS_LIGHT, Surface::Taskbar));
        assert!(!is_light(PREFERS_DARK, Surface::App));
    }
}
