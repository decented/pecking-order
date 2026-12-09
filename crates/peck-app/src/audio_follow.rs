//! Sound follows the output device. A headset unplugged, a dock pulled or
//! HDMI switched: the stream reports an error, or the system's default
//! output changes name, and the sound reopens on whatever is now the
//! default, keeping its volumes and its place in the music. If there was no
//! device at start-up, sound starts when one appears.
//!
//! The default device is looked at every [`MENU_POLL`] seconds in menus and
//! every [`RIDING_POLL`] while riding; a stream error is seen at once. After
//! a reopen, more changes wait out [`DEBOUNCE`], so two changes inside it
//! reopen once.

/// Seconds between looks at the default device on menu pages.
pub const MENU_POLL: f64 = 2.;
/// Seconds between looks while riding.
pub const RIDING_POLL: f64 = 5.;
/// After a reopen, further changes wait this long and then reopen once.
pub const DEBOUNCE: f64 = 1.;
/// A device that would not open is tried again after this long.
const RETRY: f64 = 30.;

/// What the follower drives: the game's sound.
pub trait Output {
    /// The device it plays on.
    fn device(&self) -> &str;
    /// Its stream reported an error.
    fn failed(&self) -> bool;
    /// Close the stream and open one on the default device: its name.
    fn reattach(&mut self) -> Result<String, String>;
}

impl Output for crate::sound::Sound {
    fn device(&self) -> &str {
        crate::sound::Sound::device(self)
    }
    fn failed(&self) -> bool {
        crate::sound::Sound::failed(self)
    }
    fn reattach(&mut self) -> Result<String, String> {
        crate::sound::Sound::reattach(self)
    }
}

/// What a step did, for the quiet notice.
#[derive(Debug, PartialEq, Eq)]
pub enum Moved {
    /// Sound now plays on this device.
    To(String),
    /// Sound came back on the same device after an error.
    Back(String),
    /// The device went away and nothing replaced it: sound waits for one.
    Lost,
}

impl Moved {
    /// The notice to show.
    pub fn notice(&self) -> String {
        match self {
            Self::To(name) => format!("Audio moved to {}", spoken(name)),
            Self::Back(name) => format!("Audio reconnected to {}", spoken(name)),
            Self::Lost => "Audio output disconnected".into(),
        }
    }
}

/// A device name for the notice: the system's generic names read as "the
/// default output".
pub fn spoken(name: &str) -> String {
    let generic = ["default", "sysdefault", "pulse", "pipewire", "jack"];
    let name = name.trim();
    if name.is_empty() || generic.iter().any(|g| name.eq_ignore_ascii_case(g)) {
        "the default output".into()
    } else {
        name.into()
    }
}

/// The follower: when to look, and the sound parked while no device works.
pub struct Follow<S> {
    next_poll: f64,
    hold_until: f64,
    pending: bool,
    /// A device that would not open, and when it was tried.
    refused: Option<(String, f64)>,
    /// The sound kept, volumes and all, while there is no device to play on.
    parked: Option<S>,
}

impl<S> Default for Follow<S> {
    fn default() -> Self {
        Self {
            next_poll: 0.,
            hold_until: f64::NEG_INFINITY,
            pending: false,
            refused: None,
            parked: None,
        }
    }
}

impl<S: Output> Follow<S> {
    /// One step at `now` seconds. `probe` names the default output device
    /// (`None`: there is none); `open` makes sound from scratch when there
    /// was never any. Reopens `sound` when its stream failed, the default
    /// device changed, or a device appeared where there was none; never
    /// while there is no device.
    pub fn step(
        &mut self,
        now: f64,
        riding: bool,
        sound: &mut Option<S>,
        probe: &mut dyn FnMut() -> Option<String>,
        open: &mut dyn FnMut() -> Option<S>,
    ) -> Option<Moved> {
        let failed = sound.as_ref().is_some_and(S::failed);
        let mut look = failed || self.pending;
        let mut found = None;
        if now >= self.next_poll {
            self.next_poll = now + if riding { RIDING_POLL } else { MENU_POLL };
            let current = probe();
            look |= match (&current, sound.as_ref()) {
                (Some(name), Some(s)) => name != s.device(),
                (Some(name), None) => !self.refused_now(name, now),
                (None, _) => {
                    self.refused = None;
                    false
                }
            };
            found = Some(current);
        }
        if !look {
            return None;
        }
        if now < self.hold_until {
            self.pending = true;
            return None;
        }
        self.pending = false;
        let Some(name) = found.unwrap_or_else(&mut *probe) else {
            // No device to play on: keep a failed sound until one appears.
            if failed {
                self.parked = sound.take();
                return Some(Moved::Lost);
            }
            return None;
        };
        if !failed && sound.as_ref().is_some_and(|s| s.device() == name) {
            // A change that came and went inside the hold.
            return None;
        }
        if sound.is_none() && self.refused_now(&name, now) {
            return None;
        }
        self.hold_until = now + DEBOUNCE;
        let was_live = sound.is_some();
        let Some(mut s) = sound.take().or_else(|| self.parked.take()) else {
            return match open() {
                Some(s) => {
                    let moved = Moved::To(s.device().to_owned());
                    *sound = Some(s);
                    Some(moved)
                }
                None => {
                    self.refused = Some((name, now));
                    None
                }
            };
        };
        let before = s.device().to_owned();
        match s.reattach() {
            Ok(opened) => {
                *sound = Some(s);
                self.refused = None;
                Some(if opened == before {
                    Moved::Back(opened)
                } else {
                    Moved::To(opened)
                })
            }
            Err(error) => {
                crate::diag!("audio: couldn’t open {} ({error})", spoken(&name));
                self.refused = Some((name, now));
                self.parked = Some(s);
                was_live.then_some(Moved::Lost)
            }
        }
    }

    /// The player pressed "Reconnect audio output": reopen now, parked
    /// sound included. Whether sound plays.
    pub fn reconnect(
        &mut self,
        now: f64,
        sound: &mut Option<S>,
        open: &mut dyn FnMut() -> Option<S>,
    ) -> bool {
        self.refused = None;
        self.pending = false;
        self.hold_until = now + DEBOUNCE;
        match sound.take().or_else(|| self.parked.take()) {
            Some(mut s) => {
                if s.reattach().is_ok() {
                    *sound = Some(s);
                } else {
                    self.parked = Some(s);
                }
            }
            None => *sound = open(),
        }
        sound.is_some()
    }

    fn refused_now(&self, name: &str, now: f64) -> bool {
        self.refused
            .as_ref()
            .is_some_and(|(refused, at)| refused == name && now - at < RETRY)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, rc::Rc};

    /// The fake system: its default device, or none.
    type System = Rc<RefCell<Option<String>>>;

    /// Sound on a fake device: it counts its reopens.
    struct Fake {
        system: System,
        device: String,
        failed: bool,
        reopens: Rc<RefCell<Vec<String>>>,
    }
    impl Output for Fake {
        fn device(&self) -> &str {
            &self.device
        }
        fn failed(&self) -> bool {
            self.failed
        }
        fn reattach(&mut self) -> Result<String, String> {
            let name = self.system.borrow().clone().ok_or("no device")?;
            self.reopens.borrow_mut().push(name.clone());
            self.device = name.clone();
            self.failed = false;
            Ok(name)
        }
    }

    fn fake(system: &System, reopens: &Rc<RefCell<Vec<String>>>) -> Option<Fake> {
        let device = system.borrow().clone()?;
        Some(Fake {
            system: system.clone(),
            device,
            failed: false,
            reopens: reopens.clone(),
        })
    }

    /// A, A, B, an error, no device, C: reopens exactly at B, at the error
    /// and at C, and never while there is no device.
    #[test]
    fn sound_follows_a_device_sequence() {
        let system: System = Rc::new(RefCell::new(Some("A".into())));
        let reopens = Rc::new(RefCell::new(Vec::new()));
        let mut sound = fake(&system, &reopens);
        let mut follow = Follow::default();
        let mut notices = Vec::new();
        let mut t = 0.;
        for step in ["A", "A", "B", "error", "none", "C"] {
            match step {
                "error" => sound.as_mut().expect("sound").failed = true,
                "none" => *system.borrow_mut() = None,
                name => *system.borrow_mut() = Some(name.into()),
            }
            let before = reopens.borrow().len();
            let probe_system = system.clone();
            let moved = follow.step(
                t,
                false,
                &mut sound,
                &mut || probe_system.borrow().clone(),
                &mut || panic!("never opens from scratch here"),
            );
            let reopened = reopens.borrow().len() > before;
            assert_eq!(
                reopened,
                matches!(step, "B" | "error" | "C"),
                "{step}: {moved:?}"
            );
            notices.extend(moved.map(|m| m.notice()));
            // Several frames before the next look: nothing more happens.
            for frame in 1..20 {
                let probe_system = system.clone();
                let more = follow.step(
                    t + f64::from(frame) * 0.09,
                    false,
                    &mut sound,
                    &mut || probe_system.borrow().clone(),
                    &mut || None,
                );
                assert_eq!(more, None, "{step} frame {frame}");
            }
            t += MENU_POLL;
        }
        assert_eq!(*reopens.borrow(), ["B", "B", "C"]);
        assert_eq!(
            notices,
            [
                "Audio moved to B",
                "Audio reconnected to B",
                "Audio moved to C"
            ]
        );
        assert_eq!(sound.as_ref().map(|s| s.device.as_str()), Some("C"));
    }

    /// The stream fails while no device is there: the sound is parked, not
    /// reopened, and comes back with the next device.
    #[test]
    fn a_failed_stream_waits_for_a_device() {
        let system: System = Rc::new(RefCell::new(Some("A".into())));
        let reopens = Rc::new(RefCell::new(Vec::new()));
        let mut sound = fake(&system, &reopens);
        let mut follow = Follow::default();
        let probe_system = system.clone();
        let mut probe = move || probe_system.borrow().clone();
        assert_eq!(
            follow.step(0., true, &mut sound, &mut probe, &mut || None),
            None
        );
        *system.borrow_mut() = None;
        sound.as_mut().expect("sound").failed = true;
        assert_eq!(
            follow.step(0.5, true, &mut sound, &mut probe, &mut || None),
            Some(Moved::Lost)
        );
        assert!(sound.is_none());
        for t in 1..10 {
            let now = 0.5 + f64::from(t);
            assert_eq!(
                follow.step(now, true, &mut sound, &mut probe, &mut || None),
                None
            );
        }
        assert!(reopens.borrow().is_empty());
        *system.borrow_mut() = Some("Headphones".into());
        // Riding: the next look is up to five seconds away.
        let mut moved = None;
        let mut now = 10.;
        while moved.is_none() && now < 10. + RIDING_POLL + 0.1 {
            moved = follow.step(now, true, &mut sound, &mut probe, &mut || None);
            now += 0.1;
        }
        assert_eq!(moved, Some(Moved::To("Headphones".into())));
        assert_eq!(*reopens.borrow(), ["Headphones"]);
    }

    /// No device at start-up, then one appears: sound after one look.
    #[test]
    fn sound_starts_when_a_device_appears() {
        let system: System = Rc::new(RefCell::new(None));
        let reopens = Rc::new(RefCell::new(Vec::new()));
        let mut sound: Option<Fake> = fake(&system, &reopens);
        assert!(sound.is_none());
        let mut follow = Follow::default();
        let probe_system = system.clone();
        let mut probe = move || probe_system.borrow().clone();
        let (open_system, open_reopens) = (system.clone(), reopens.clone());
        let mut open = move || fake(&open_system, &open_reopens);
        assert_eq!(
            follow.step(0., false, &mut sound, &mut probe, &mut open),
            None
        );
        assert!(sound.is_none());
        *system.borrow_mut() = Some("USB Speakers".into());
        let moved = follow.step(MENU_POLL, false, &mut sound, &mut probe, &mut open);
        assert_eq!(moved, Some(Moved::To("USB Speakers".into())));
        assert!(sound.is_some());
    }

    /// Two changes inside a second reopen once more, not twice.
    #[test]
    fn changes_inside_a_second_reopen_once() {
        let system: System = Rc::new(RefCell::new(Some("A".into())));
        let reopens = Rc::new(RefCell::new(Vec::new()));
        let mut sound = fake(&system, &reopens);
        let mut follow = Follow::default();
        let probe_system = system.clone();
        let mut probe = move || probe_system.borrow().clone();
        follow.step(0., false, &mut sound, &mut probe, &mut || None);
        *system.borrow_mut() = Some("B".into());
        assert!(
            follow
                .step(2., false, &mut sound, &mut probe, &mut || None)
                .is_some()
        );
        // The stream errors 0.2 s later, then the device changes again.
        sound.as_mut().expect("sound").failed = true;
        assert_eq!(
            follow.step(2.2, false, &mut sound, &mut probe, &mut || None),
            None
        );
        *system.borrow_mut() = Some("C".into());
        assert_eq!(
            follow.step(2.6, false, &mut sound, &mut probe, &mut || None),
            None
        );
        assert_eq!(
            follow.step(3.05, false, &mut sound, &mut probe, &mut || None),
            Some(Moved::To("C".into()))
        );
        for t in 1..40 {
            follow.step(
                3.05 + f64::from(t) * 0.05,
                false,
                &mut sound,
                &mut probe,
                &mut || None,
            );
        }
        assert_eq!(*reopens.borrow(), ["B", "C"]);
    }

    #[test]
    fn generic_names_read_as_the_default_output() {
        assert_eq!(
            Moved::To("default".into()).notice(),
            "Audio moved to the default output"
        );
        assert_eq!(
            Moved::To("Headphones (USB Audio)".into()).notice(),
            "Audio moved to Headphones (USB Audio)"
        );
    }
}
