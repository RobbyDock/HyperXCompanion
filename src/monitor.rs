//! The main loop: find a headset, read it, restore its settings, wait for changes.

use std::{
    mem::discriminant,
    sync::mpsc::{Receiver, RecvTimeoutError, TryRecvError},
    thread::sleep,
    time::{Duration, Instant},
};

#[cfg(feature = "eq-support")]
use crate::eq::session::{choose, EqualizerSync};
use crate::{
    headset::{Headset, HeadsetError, HeadsetState, Heard, Rhythm, Update, PACKET_GAP},
    settings::{Check, SettingsKeeper},
    trace,
};

/// Rounds between full reads. Some headsets get upset if asked more often.
const ROUNDS_PER_READ: u32 = 30;
/// Keeps the panel responsive while listening.
const LISTEN_STEP: Duration = Duration::from_millis(100);
const SEARCH_PAUSE: Duration = Duration::from_secs(1);

pub trait SystemHooks {
    fn headset_updated(&mut self, was_muted: Option<bool>, state: &HeadsetState);
    /// Called regularly while nothing happens.
    fn idle(&mut self, _state: &HeadsetState) {}
}

pub struct Monitor<Publish, Hooks> {
    wishes: Receiver<Update>,
    publish: Publish,
    hooks: Hooks,
    settings: SettingsKeeper,
    round_time: Duration,
    #[cfg(feature = "eq-support")]
    equalizer: Option<EqualizerSync>,
}

struct Contact {
    headset: Box<dyn Headset>,
    rounds: u32,
    /// Everything known is out of date.
    outdated: bool,
}

impl Contact {
    fn has_to_be_read(&self) -> bool {
        self.outdated
            || self.headset.rhythm() == Rhythm::EachRound
            || self.rounds.is_multiple_of(ROUNDS_PER_READ)
    }
}

enum Step {
    Search,
    Round(Contact),
    /// Wait for news until the next round.
    Wait(Contact, Instant),
    /// Do what the user asked for.
    Grant(Contact, Update),
    Quit,
}

impl<Publish, Hooks> Monitor<Publish, Hooks>
where
    Publish: FnMut(Option<HeadsetState>),
    Hooks: SystemHooks,
{
    /// `wishes` are the user's changes. `publish` gets every new state, `None` without a headset.
    pub fn new(
        wishes: Receiver<Update>,
        round_time: Duration,
        settings: SettingsKeeper,
        hooks: Hooks,
        publish: Publish,
    ) -> Self {
        Self {
            wishes,
            publish,
            hooks,
            settings,
            round_time,
            #[cfg(feature = "eq-support")]
            equalizer: EqualizerSync::new(),
        }
    }

    /// Runs until the sender of `wishes` is gone, so until the app closes.
    pub fn run(&mut self, mut find: impl FnMut() -> Result<Box<dyn Headset>, HeadsetError>) {
        let mut last_problem = String::new();
        let mut step = Step::Search;
        loop {
            step = match step {
                Step::Search => match find() {
                    Ok(headset) => {
                        last_problem.clear();
                        self.meet(headset)
                    }
                    Err(error) => {
                        let problem = error.to_string();
                        if problem != last_problem {
                            eprintln!("No headset: {problem}");
                            last_problem = problem;
                        }
                        self.pause_search()
                    }
                },
                Step::Round(contact) => self.round(contact),
                Step::Wait(contact, until) => self.wait(contact, until),
                Step::Grant(contact, wish) => self.grant(contact, wish),
                Step::Quit => return,
            };
        }
    }

    fn pause_search(&mut self) -> Step {
        (self.publish)(None);
        match self.wishes.recv_timeout(SEARCH_PAUSE) {
            Err(RecvTimeoutError::Disconnected) => Step::Quit,
            _ => Step::Search,
        }
    }

    fn meet(&mut self, headset: Box<dyn Headset>) -> Step {
        let mut contact = Contact {
            headset,
            rounds: 0,
            outdated: true,
        };
        self.settings.meet_headset();
        self.prepare_equalizer(&mut contact);
        Step::Round(contact)
    }

    fn lose(&mut self, contact: Contact, error: HeadsetError) -> Step {
        eprintln!("Lost the headset: {error}");
        self.show(&contact);
        Step::Search
    }

    fn show(&mut self, contact: &Contact) {
        (self.publish)(Some(contact.headset.state().clone()));
    }

    fn round(&mut self, mut contact: Contact) -> Step {
        let was_muted = contact.headset.state().mic_muted;
        if contact.has_to_be_read() {
            if let Err(error) = contact.headset.read_all() {
                return self.lose(contact, error);
            }
        }
        contact.outdated = false;
        contact.rounds = contact.rounds.wrapping_add(1);
        self.hooks
            .headset_updated(was_muted, contact.headset.state());
        self.restore_settings(&mut *contact.headset);
        self.update_equalizer(&mut contact);
        self.show(&contact);
        Step::Wait(contact, Instant::now() + self.round_time)
    }

    /// Restores what the headset forgot while it was off.
    fn restore_settings(&mut self, headset: &mut dyn Headset) {
        let Some(start) = headset.power_ons() else {
            return;
        };
        match self.settings.check(start, headset.state()) {
            Check::NotNeeded => return,
            Check::Now => {}
            Check::AfterReading => {
                let _ = headset.read_all();
            }
        }
        let lost = self.settings.lost_settings(headset.state());
        if lost.is_empty() {
            return;
        }
        for update in &lost {
            change(headset, update);
        }
        let _ = headset.read_all();
    }

    fn wait(&mut self, contact: Contact, until: Instant) -> Step {
        if contact.headset.rhythm() == Rhythm::Announces {
            return self.wait_listening(contact, until);
        }
        let left = until.saturating_duration_since(Instant::now());
        match self.wishes.recv_timeout(left) {
            Ok(wish) => Step::Grant(contact, wish),
            Err(RecvTimeoutError::Timeout) => Step::Round(contact),
            Err(RecvTimeoutError::Disconnected) => Step::Quit,
        }
    }

    fn wait_listening(&mut self, mut contact: Contact, until: Instant) -> Step {
        match self.wishes.try_recv() {
            Ok(wish) => return Step::Grant(contact, wish),
            Err(TryRecvError::Disconnected) => return Step::Quit,
            Err(TryRecvError::Empty) => {}
        }
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Step::Round(contact);
        }
        let was_muted = contact.headset.state().mic_muted;
        let heard = match contact.headset.listen(left.min(LISTEN_STEP)) {
            Ok(heard) => heard,
            Err(error) => return self.lose(contact, error),
        };
        if heard == Heard::Nothing {
            self.hooks.idle(contact.headset.state());
            return Step::Wait(contact, until);
        }
        self.hooks
            .headset_updated(was_muted, contact.headset.state());
        self.show(&contact);
        if heard == Heard::CameOn {
            trace!("The headset turned on");
            contact.outdated = true;
            return Step::Round(contact);
        }
        Step::Wait(contact, until)
    }

    /// Applies `first` and everything queued behind it, then reads once.
    fn grant(&mut self, mut contact: Contact, first: Update) -> Step {
        let headset = &mut *contact.headset;
        let mut reads_back = false;
        for wish in last_of_each_kind([first].into_iter().chain(self.wishes.try_iter())) {
            self.settings.remember(&wish);
            reads_back |= !matches!(wish, Update::EqPreset(_));
            change(headset, &wish);
        }
        // Presets can't be read back, so leave a headset alone that never answers.
        if reads_back || !headset.answers_nothing() {
            let _ = headset.read_all();
        }
        self.show(&contact);
        Step::Round(contact)
    }

    #[cfg(feature = "eq-support")]
    fn prepare_equalizer(&mut self, contact: &mut Contact) {
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.attach(&mut *contact.headset);
        }
    }

    /// Reloads edited presets, and sends the chosen one after power on.
    #[cfg(feature = "eq-support")]
    fn update_equalizer(&mut self, contact: &mut Contact) {
        if let Some(equalizer) = &mut self.equalizer {
            equalizer.reload_if_changed(&mut *contact.headset);
            equalizer.push_after_reconnect(&mut *contact.headset);
        }
    }

    #[cfg(not(feature = "eq-support"))]
    fn prepare_equalizer(&mut self, contact: &mut Contact) {
        static HINT: std::sync::Once = std::sync::Once::new();
        if contact.headset.state().can.equalizer {
            HINT.call_once(|| {
                eprintln!("Build with --features eq-support to use this headset's equalizer.");
            });
        }
    }

    #[cfg(not(feature = "eq-support"))]
    fn update_equalizer(&mut self, _contact: &mut Contact) {}
}

fn change(headset: &mut dyn Headset, update: &Update) {
    let result = match update {
        #[cfg(feature = "eq-support")]
        Update::EqPreset(name) => choose(headset, name),
        _ => headset.change(update),
    };
    if let Err(error) = result {
        eprintln!("{error}");
    }
    sleep(PACKET_GAP);
}

/// Keeps the last wish of each kind. Dragging a slider makes a lot of them.
fn last_of_each_kind(wishes: impl Iterator<Item = Update>) -> Vec<Update> {
    let mut kept: Vec<Update> = Vec::new();
    for wish in wishes {
        kept.retain(|earlier| discriminant(earlier) != discriminant(&wish));
        kept.push(wish);
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::headset::fake::FakeHeadset;
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::mpsc::{channel, Sender},
    };

    const QUERY_SIDE_TONE: u8 = 132;
    const SET_SIDE_TONE: u8 = 1;
    const QUERY_VOLUME: u8 = 136;
    const SET_VOLUME: u8 = 5;
    const QUERY_CONNECTED: u8 = 130;
    const MUTE_REPORT: u8 = 10;
    const CONNECTED_REPORT: u8 = 11;

    #[derive(Clone, Default)]
    struct RecordedMutes(Rc<RefCell<Vec<MuteChange>>>);

    type MuteChange = (Option<bool>, Option<bool>);

    impl SystemHooks for RecordedMutes {
        fn headset_updated(&mut self, was_muted: Option<bool>, state: &HeadsetState) {
            if was_muted != state.mic_muted {
                self.0.borrow_mut().push((was_muted, state.mic_muted));
            }
        }
    }

    /// A Cloud II Core that stores its settings like the real one.
    fn core_headset() -> FakeHeadset {
        let fake = FakeHeadset::default();
        let (mut side_tone, mut volume) = (0, 0);
        fake.on_write(move |packet| {
            let reply = |value| vec![vec![102, packet[1], value, 0, 0, 0, 0, 0]];
            match packet[1] {
                QUERY_CONNECTED => reply(1),
                SET_SIDE_TONE => {
                    side_tone = packet[2];
                    vec![]
                }
                QUERY_SIDE_TONE => reply(side_tone),
                SET_VOLUME => {
                    volume = packet[2];
                    vec![]
                }
                QUERY_VOLUME => reply(volume),
                _ => vec![],
            }
        });
        fake
    }

    fn core(fake: &FakeHeadset) -> Box<dyn Headset> {
        Box::new(fake.open(0x03F0, 0x0995))
    }

    type States = Rc<RefCell<Vec<Option<HeadsetState>>>>;

    /// `react` sees each state. It can send commands, or drop the sender to stop.
    fn run(
        settings: SettingsKeeper,
        connect: impl FnMut() -> Result<Box<dyn Headset>, HeadsetError>,
        mut react: impl FnMut(&Option<HeadsetState>, &mut Option<Sender<Update>>),
    ) -> (States, RecordedMutes) {
        let (sender, commands) = channel();
        let mut sender = Some(sender);
        let states = States::default();
        let mutes = RecordedMutes::default();
        let seen = Rc::clone(&states);
        Monitor::new(
            commands,
            Duration::from_millis(150),
            settings,
            mutes.clone(),
            move |state| {
                react(&state, &mut sender);
                seen.borrow_mut().push(state);
            },
        )
        .run(connect);
        (states, mutes)
    }

    #[test]
    fn a_setting_change_reaches_the_headset_and_is_read_back() {
        let fake = core_headset();
        let mut asked = false;
        let (states, _) = run(
            SettingsKeeper::load_from(None),
            || Ok(core(&fake)),
            |state, sender| {
                if !asked {
                    asked = true;
                    let sender = sender.as_ref().unwrap();
                    for volume in [25, 50, 250] {
                        sender.send(Update::SideToneLevel(volume)).unwrap();
                    }
                    sender.send(Update::SideTone(true)).unwrap();
                } else if state.as_ref().unwrap().side_tone == Some(true) {
                    sender.take();
                }
            },
        );
        assert_eq!(states.borrow()[0].as_ref().unwrap().side_tone, Some(false));
        let volumes: Vec<u8> = fake
            .written()
            .iter()
            .filter(|packet| packet[1] == SET_VOLUME)
            .map(|packet| packet[2])
            .collect();
        assert_eq!(volumes, [5], "only the last slider step is sent");
    }

    #[test]
    fn saved_settings_return_after_the_headset_was_off() {
        let fake = core_headset();
        let mut settings = SettingsKeeper::load_from(None);
        settings.remember(&Update::SideTone(true));
        let restores = || {
            fake.written()
                .iter()
                .filter(|packet| packet[..3] == [102, SET_SIDE_TONE, 1])
                .count()
        };
        let mut power_cycled = false;
        run(
            settings,
            || Ok(core(&fake)),
            |_, sender| match (restores(), power_cycled) {
                (1, false) => {
                    power_cycled = true;
                    // Side tone is lost at power off.
                    fake.write_from_host(&[102, SET_SIDE_TONE, 0]);
                    fake.report(&[102, CONNECTED_REPORT, 0, 0, 0, 0, 0, 0]);
                    fake.report(&[102, CONNECTED_REPORT, 1, 0, 0, 0, 0, 0]);
                }
                (2.., true) => {
                    sender.take();
                }
                _ => (),
            },
        );
        assert_eq!(restores(), 2);
    }

    #[test]
    fn mute_button_reaches_the_system_while_waiting() {
        let fake = core_headset();
        let mut presses = [1u8, 0].into_iter();
        let (_, mutes) = run(
            SettingsKeeper::load_from(None),
            || Ok(core(&fake)),
            |_, sender| match presses.next() {
                Some(muted) => fake.report(&[102, MUTE_REPORT, muted, 0, 0, 0, 0, 0]),
                None => {
                    sender.take();
                }
            },
        );
        assert_eq!(
            *mutes.0.borrow(),
            [(None, Some(true)), (Some(true), Some(false))]
        );
    }

    #[test]
    fn an_unplugged_dongle_is_found_again() {
        let fake = core_headset();
        let mut attempts = 0;
        let (states, _) = run(
            SettingsKeeper::load_from(None),
            || {
                attempts += 1;
                fake.set_unplugged(false);
                if attempts == 2 {
                    Err(HeadsetError::NotFound)
                } else {
                    Ok(core(&fake))
                }
            },
            {
                let mut published = 0;
                let fake = fake.clone();
                move |state, sender| {
                    published += 1;
                    match (published, state) {
                        (1, _) => fake.set_unplugged(true),
                        (3.., Some(_)) => {
                            sender.take();
                        }
                        _ => (),
                    }
                }
            },
        );
        let shown: Vec<bool> = states.borrow().iter().map(Option::is_some).collect();
        assert_eq!(shown, [true, true, false, true]);
    }

    #[test]
    fn headsets_that_never_report_are_queried_each_round() {
        let fake = FakeHeadset::default();
        fake.set_feature_report(&[0x20, 0x06, 1]);
        let mut rounds = 0;
        run(
            SettingsKeeper::load_from(None),
            || Ok(Box::new(fake.open(0x03F0, 0x089D))),
            |state, sender| {
                assert_eq!(state.as_ref().unwrap().side_tone, Some(true));
                rounds += 1;
                if rounds == 2 {
                    sender.take();
                }
            },
        );
        assert_eq!(fake.written().len(), 2);
    }

    /// Battery only and no settings, like over Bluetooth.
    struct ReadOnly(HeadsetState);

    impl Headset for ReadOnly {
        fn state(&self) -> &HeadsetState {
            &self.0
        }
        fn state_mut(&mut self) -> &mut HeadsetState {
            &mut self.0
        }
        fn rhythm(&self) -> Rhythm {
            Rhythm::EachRound
        }
        fn read_all(&mut self) -> Result<(), HeadsetError> {
            self.0.online = Some(true);
            self.0.battery = Some(self.0.battery.map_or(50, |battery| battery - 1));
            Ok(())
        }
    }

    #[test]
    fn a_read_only_headset_stays_in_use_when_a_change_is_refused() {
        let mut settings = SettingsKeeper::load_from(None);
        settings.remember(&Update::VoicePrompts(true));
        let mut found = 0;
        let (states, _) = run(
            settings,
            || {
                found += 1;
                Ok(Box::new(ReadOnly(HeadsetState::default())) as Box<dyn Headset>)
            },
            |state, sender| match state.as_ref().unwrap().battery {
                Some(50) => {
                    let wishes = sender.as_ref().unwrap();
                    wishes.send(Update::SideTone(true)).unwrap();
                }
                Some(47) => {
                    sender.take();
                }
                _ => (),
            },
        );
        let states = states.borrow();
        assert!(states
            .iter()
            .flatten()
            .all(|state| state.side_tone.is_none()));
        assert_eq!(found, 1);
    }
}
