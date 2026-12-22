use hyperx_companion::headset::{HeadsetState, Power};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum HeadsetStatus {
    Missing,
    Off,
    /// On, but the battery level is not known yet.
    On,
    Level {
        percent: u8,
        charging: bool,
    },
}

impl HeadsetStatus {
    pub fn of(headset: Option<&HeadsetState>) -> Self {
        match headset {
            None => Self::Missing,
            Some(headset) if headset.online != Some(true) => Self::Off,
            Some(HeadsetState {
                battery: Some(percent),
                power,
                ..
            }) => Self::Level {
                percent: (*percent).min(100),
                charging: matches!(power, Some(Power::Charging | Power::Full)),
            },
            Some(_) => Self::On,
        }
    }

    pub fn tooltip(self) -> String {
        let Self::Level { percent, charging } = self else {
            return match self {
                Self::Missing => "No headset found",
                Self::Off => "Headset is off",
                _ => "Headset connected",
            }
            .into();
        };
        let charging = if charging { ", charging" } else { "" };
        format!("Headset battery {percent}%{charging}")
    }

    /// Empty if unknown.
    pub fn percent(self) -> String {
        if let Self::Level { percent, .. } = self {
            format!("{percent}%")
        } else {
            String::new()
        }
    }
}

#[cfg(not(target_os = "linux"))]
impl HeadsetStatus {
    pub fn without_level(self) -> Self {
        if let Self::Level { .. } = self {
            Self::On
        } else {
            self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_follows_the_headset() {
        let tooltip = |headset: &HeadsetState| HeadsetStatus::of(Some(headset)).tooltip();
        assert_eq!(HeadsetStatus::of(None).tooltip(), "No headset found");
        let mut headset = HeadsetState::default();
        assert_eq!(tooltip(&headset), "Headset is off");
        headset.online = Some(true);
        assert_eq!(tooltip(&headset), "Headset connected");
        headset.battery = Some(40);
        assert_eq!(tooltip(&headset), "Headset battery 40%");
        headset.power = Some(Power::Charging);
        assert_eq!(tooltip(&headset), "Headset battery 40%, charging");
    }

    #[cfg(not(target_os = "linux"))]
    #[test]
    fn the_menu_bar_shows_the_level_as_text_only() {
        let charging = HeadsetStatus::Level {
            percent: 44,
            charging: true,
        };
        assert_eq!(charging.percent(), "44%");
        assert_eq!(charging.without_level(), HeadsetStatus::On);
        assert_eq!(HeadsetStatus::Off.percent(), "");
        assert_eq!(HeadsetStatus::Off.without_level(), HeadsetStatus::Off);
    }
}
