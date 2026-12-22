//! Raw USB transfers.

use std::{
    thread::sleep,
    time::{Duration, Instant},
};

use hidapi::{HidDevice, HidError};

use super::profile::{Pickup, Transfer, REPORT_SIZE};

/// For answers that have to be fetched.
const PICKUP_SIZE: usize = 64;
const PICKUP_PAUSE: Duration = Duration::from_millis(5);

/// One USB interface. Reads return 0 if there is nothing.
pub trait Port {
    fn write(&self, packet: &[u8]) -> Result<usize, HidError>;
    fn read(&self, buffer: &mut [u8], milliseconds: i32) -> Result<usize, HidError>;
    fn write_feature(&self, packet: &[u8]) -> Result<(), HidError>;
    /// The first byte of `buffer` is the report ID.
    fn read_feature(&self, buffer: &mut [u8]) -> Result<usize, HidError>;
    fn read_input(&self, buffer: &mut [u8]) -> Result<usize, HidError>;
}

impl Port for HidDevice {
    fn write(&self, packet: &[u8]) -> Result<usize, HidError> {
        HidDevice::write(self, packet)
    }

    fn read(&self, buffer: &mut [u8], milliseconds: i32) -> Result<usize, HidError> {
        self.read_timeout(buffer, milliseconds)
    }

    fn write_feature(&self, packet: &[u8]) -> Result<(), HidError> {
        self.send_feature_report(packet)
    }

    fn read_feature(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        self.get_feature_report(buffer)
    }

    fn read_input(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        self.get_input_report(buffer)
    }
}

pub struct Line {
    port: Box<dyn Port>,
    transfer: &'static Transfer,
    /// The packet whose answer still has to be fetched.
    unanswered: Option<Vec<u8>>,
}

impl Line {
    pub fn new(port: Box<dyn Port>, transfer: &'static Transfer) -> Self {
        Self {
            port,
            transfer,
            unanswered: None,
        }
    }

    pub fn send(&mut self, packet: &[u8]) -> Result<(), HidError> {
        match self.transfer {
            Transfer::Stream { wake_with, .. } => {
                if let Some(id) = wake_with {
                    let _ = self.fetch(*id, false);
                }
                self.write(packet)
            }
            Transfer::Pickup(pickup) => {
                if pickup.feature {
                    self.port.write_feature(packet)?;
                } else if self.port.write(packet).is_err() {
                    // It takes no packet while an answer is waiting.
                    let _ = self.fetch(pickup.id, false);
                    self.port.write(packet)?;
                }
                self.unanswered = (pickup.answered)(packet).then(|| packet.to_vec());
                Ok(())
            }
        }
    }

    pub fn receive(&mut self, patience: Duration) -> Result<Option<Vec<u8>>, HidError> {
        match self.transfer {
            Transfer::Stream { id, .. } => {
                let mut report = blank(*id);
                let length = self.port.read(&mut report, patience.as_millis() as i32)?;
                Ok((length > 0).then_some(report))
            }
            Transfer::Pickup(pickup) => match self.unanswered.take() {
                Some(packet) => self.pick_up(pickup, &packet, patience),
                None => Ok(None),
            },
        }
    }

    fn pick_up(
        &self,
        pickup: &Pickup,
        packet: &[u8],
        patience: Duration,
    ) -> Result<Option<Vec<u8>>, HidError> {
        sleep(pickup.settle);
        let until = Instant::now() + patience;
        loop {
            let answer = self.fetch(pickup.id, pickup.feature);
            if let Ok(Some(report)) = &answer {
                if (pickup.fits)(packet, report) {
                    return answer;
                }
            }
            if !pickup.retry {
                return answer.map(|_| None);
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            sleep(PICKUP_PAUSE);
        }
    }

    fn fetch(&self, id: u8, feature: bool) -> Result<Option<Vec<u8>>, HidError> {
        let mut report = blank(id);
        let buffer = &mut report[..PICKUP_SIZE];
        let length = if feature {
            self.port.read_feature(buffer)?
        } else {
            self.port.read_input(buffer)?
        };
        Ok((length > 0).then_some(report))
    }

    /// Some dongles refuse output reports on Windows but accept the same packet as a feature
    /// report.
    fn write(&self, packet: &[u8]) -> Result<(), HidError> {
        match self.port.write(packet) {
            Ok(_) => Ok(()),
            Err(error) if cfg!(target_os = "windows") && wrong_kind(&error) => {
                self.port.write_feature(packet).map_err(|_| error)
            }
            Err(error) => Err(error),
        }
    }
}

fn blank(id: u8) -> Vec<u8> {
    let mut report = vec![0; REPORT_SIZE];
    report[0] = id;
    report
}

/// Windows error 1, "Incorrect function".
fn wrong_kind(error: &HidError) -> bool {
    let text = error.to_string();
    text.contains("(0x00000001)") || text.contains("Incorrect function")
}
