//! Fake headset for tests. Only the USB port is fake, the rest is the real code.

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, MutexGuard},
};

use hidapi::HidError;

use super::{models, port::Port, search::Candidate, usb::UsbHeadset, HeadsetState};

type Answer = Box<dyn FnMut(&[u8]) -> Vec<Vec<u8>> + Send>;

#[derive(Default)]
struct Wire {
    written: Vec<Vec<u8>>,
    reports: VecDeque<Vec<u8>>,
    feature_report: Vec<u8>,
    input_report: Vec<u8>,
    answer: Option<Answer>,
    refused_writes: u32,
    unplugged: bool,
    feature_reports_only: bool,
}

#[derive(Clone, Default)]
pub(crate) struct FakeHeadset(Arc<Mutex<Wire>>);

impl FakeHeadset {
    fn wire(&self) -> MutexGuard<'_, Wire> {
        self.0.lock().unwrap()
    }

    pub fn open(&self, vendor: u16, product: u16) -> UsbHeadset {
        let Candidate {
            port,
            profile,
            state,
        } = self.candidate(vendor, product);
        UsbHeadset::new(port, profile, state)
    }

    pub fn candidate(&self, vendor: u16, product: u16) -> Candidate {
        Candidate {
            port: Box::new(self.clone()),
            profile: models::find(vendor, product).expect("a supported headset"),
            state: HeadsetState::new(vendor, product, None),
        }
    }

    pub fn on_write(&self, answer: impl FnMut(&[u8]) -> Vec<Vec<u8>> + Send + 'static) {
        self.wire().answer = Some(Box::new(answer));
    }

    /// For reports the headset sends unasked.
    pub fn report(&self, report: &[u8]) {
        self.wire().reports.push_back(report.to_vec());
    }

    pub fn set_feature_report(&self, report: &[u8]) {
        self.wire().feature_report = report.to_vec();
    }

    pub fn refuse_writes(&self, count: u32) {
        self.wire().refused_writes = count;
    }

    /// Some dongles do this on Windows.
    #[cfg(target_os = "windows")]
    pub fn accept_only_feature_reports(&self) {
        self.wire().feature_reports_only = true;
    }

    pub fn set_unplugged(&self, unplugged: bool) {
        self.wire().unplugged = unplugged;
    }

    pub fn written(&self) -> Vec<Vec<u8>> {
        self.wire().written.clone()
    }

    /// Changes the state behind `on_write` without recording a packet.
    pub fn write_from_host(&self, packet: &[u8]) {
        if let Some(answer) = &mut self.wire().answer {
            answer(packet);
        }
    }
}

fn error(message: &str) -> HidError {
    HidError::HidApiError {
        message: message.to_string(),
    }
}

fn copy(report: &[u8], buffer: &mut [u8]) -> usize {
    let length = report.len().min(buffer.len());
    buffer[..length].copy_from_slice(&report[..length]);
    length
}

impl Wire {
    fn accept(&mut self, data: &[u8]) -> Result<(), HidError> {
        if self.unplugged {
            return Err(error("the device is not connected"));
        }
        if self.refused_writes > 0 {
            self.refused_writes -= 1;
            return Err(error("busy"));
        }
        self.written.push(data.to_vec());
        Ok(())
    }

    fn answer_to(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.answer
            .as_mut()
            .map_or(Vec::new(), |answer| answer(data))
    }

    fn check(&self, report: &[u8]) -> Result<(), HidError> {
        if self.unplugged || report.is_empty() {
            return Err(error("no report"));
        }
        Ok(())
    }
}

impl Port for FakeHeadset {
    fn write(&self, data: &[u8]) -> Result<usize, HidError> {
        let mut wire = self.wire();
        if wire.feature_reports_only {
            return Err(error("WriteFile: (0x00000001) Incorrect function."));
        }
        wire.accept(data)?;
        let answers = wire.answer_to(data);
        // Some headsets only answer when asked for the report.
        if let Some(last) = answers.last() {
            wire.input_report = last.clone();
        }
        wire.reports.extend(answers);
        Ok(data.len())
    }

    /// Doesn't wait, to keep the tests fast.
    fn read(&self, buffer: &mut [u8], _milliseconds: i32) -> Result<usize, HidError> {
        let mut wire = self.wire();
        if wire.unplugged {
            return Err(error("the device is not connected"));
        }
        Ok(wire
            .reports
            .pop_front()
            .map_or(0, |report| copy(&report, buffer)))
    }

    fn write_feature(&self, data: &[u8]) -> Result<(), HidError> {
        let mut wire = self.wire();
        wire.accept(data)?;
        if let Some(last) = wire.answer_to(data).pop() {
            wire.feature_report = last;
        }
        Ok(())
    }

    fn read_feature(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        let wire = self.wire();
        wire.check(&wire.feature_report)?;
        Ok(copy(&wire.feature_report, buffer))
    }

    fn read_input(&self, buffer: &mut [u8]) -> Result<usize, HidError> {
        let wire = self.wire();
        wire.check(&wire.input_report)?;
        Ok(copy(&wire.input_report, buffer))
    }
}
