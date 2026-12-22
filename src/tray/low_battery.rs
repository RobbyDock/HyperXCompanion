//! Decides when to warn about a low battery.

use super::status::HeadsetStatus;

/// Warn once at each of these, in percent.
const LEVELS: [u8; 2] = [20, 10];
/// Readings go up and down a little, so only start over above this.
const RECOVERED: u8 = 25;

#[derive(Default)]
pub struct LowBattery {
    warned_at: Option<u8>,
}

impl LowBattery {
    /// Returns whether to warn now.
    pub fn check(&mut self, status: HeadsetStatus) -> bool {
        let HeadsetStatus::Level { percent, charging } = status else {
            return false;
        };
        if charging || percent > RECOVERED {
            self.warned_at = None;
            return false;
        }
        let reached = LEVELS.into_iter().filter(|level| percent <= *level).min();
        let warn = reached.is_some_and(|level| self.warned_at.is_none_or(|last| level < last));
        if warn {
            self.warned_at = reached;
        }
        warn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the readings that gave a warning.
    fn warnings(battery: &mut LowBattery, readings: &[u8]) -> Vec<u8> {
        let level = |percent| HeadsetStatus::Level {
            percent,
            charging: false,
        };
        let warned = |percent: &u8| battery.check(level(*percent));
        readings.iter().copied().filter(warned).collect()
    }

    #[test]
    fn warns_once_at_each_level() {
        let mut battery = LowBattery::default();
        let readings = [40, 21, 20, 19, 21, 20, 11, 10, 9, 10, 1];
        assert_eq!(warnings(&mut battery, &readings), [20, 10]);
    }

    #[test]
    fn a_nearly_empty_battery_gives_one_warning() {
        assert_eq!(warnings(&mut LowBattery::default(), &[5, 5, 4]), [5]);
    }

    #[test]
    fn starts_over_after_charging() {
        let mut battery = LowBattery::default();
        assert_eq!(warnings(&mut battery, &[15]), [15]);
        assert!(!battery.check(HeadsetStatus::Level {
            percent: 15,
            charging: true,
        }));
        assert_eq!(warnings(&mut battery, &[18]), [18]);
    }

    #[test]
    fn turning_the_headset_off_and_on_does_not_warn_again() {
        let mut battery = LowBattery::default();
        assert_eq!(warnings(&mut battery, &[15]), [15]);
        assert!(!battery.check(HeadsetStatus::Off));
        assert!(!battery.check(HeadsetStatus::On));
        assert!(warnings(&mut battery, &[15]).is_empty());
    }
}
