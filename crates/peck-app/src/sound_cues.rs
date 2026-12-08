//! Synthesised interface cues, match stingers and the menu music bed.
//!
//! Everything here is built from sine partials the way `lance_call` is, so
//! nothing needs a recording: a small UI set (focus, confirm, back, toggle,
//! slider detent, error), the Results win and lose stings, the match
//! stingers (lead taken, lead lost, last frag, final minute), and a sparse
//! pad for Home and the menus that is nothing like the in-play stems.
use peck_session::{HZ, MATCH_TICKS, ScoreEntry, Snapshot};
use std::f32::consts::TAU;

/// The rate every synthesised one-shot is rendered at.
pub const CUE_RATE: u32 = 24000;

/// A sound for a menu action. `Start` is the start bell, kept for actually
/// starting a match; every other cue is synthesised.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UiCue {
    /// The pointer or the keyboard and pad focus lands on a control.
    Focus,
    /// A slider moved by a detent (throttled).
    Slider,
    /// A checkbox, chip or option flipped.
    Toggle,
    /// Back out of a page.
    Back,
    /// Open a page or do something.
    Confirm,
    /// What was asked for could not be done.
    Error,
    /// A match starts: the start bell.
    Start,
}

/// A moment in the match worth a short stinger, for the local rider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sting {
    LeadTaken,
    LeadLost,
    /// One frag from winning.
    LastFrag,
    FinalMinute,
}

/// One note of a synthesised cue: when it starts (s), its pitch, how long it
/// is held before its release (s), and its level.
#[derive(Clone, Copy)]
struct Note {
    at: f32,
    hz: f32,
    hold: f32,
    level: f32,
}
const fn note(at: f32, hz: f32, hold: f32, level: f32) -> Note {
    Note {
        at,
        hz,
        hold,
        level,
    }
}

/// How every note of a cue sounds: its partials (multiple, level), attack,
/// decay rate per second (upper partials decay faster) and release (s).
struct Voice {
    partials: &'static [(f32, f32)],
    attack: f32,
    decay: f32,
    release: f32,
}

/// Soft mallet: a round fundamental and a quiet, quickly dying overtone.
const MALLET: Voice = Voice {
    partials: &[(1., 1.), (2., 0.18), (4., 0.08)],
    attack: 0.003,
    decay: 9.,
    release: 0.04,
};
/// A muted horn for the stingers: warm, odd and even partials, slow attack.
const HORN: Voice = Voice {
    partials: &[(1., 1.), (2., 0.42), (3., 0.22), (4., 0.1)],
    attack: 0.025,
    decay: 1.1,
    release: 0.12,
};
/// A glassy chime for the clock: inharmonic like a small bell, but high and
/// thin, nothing like the round start bell.
const CHIME: Voice = Voice {
    partials: &[(1., 1.), (2.76, 0.35), (5.4, 0.12)],
    attack: 0.002,
    decay: 3.2,
    release: 0.2,
};

/// Render `notes` with `voice` into `seconds` of mono audio at [`CUE_RATE`].
fn synth(seconds: f32, voice: &Voice, notes: &[Note]) -> Vec<f32> {
    let len = (CUE_RATE as f32 * seconds) as usize;
    (0..len)
        .map(|i| {
            let t = i as f32 / CUE_RATE as f32;
            notes
                .iter()
                .filter(|n| t >= n.at)
                .map(|n| {
                    let age = t - n.at;
                    let attack = (age / voice.attack).min(1.);
                    let release = if age > n.hold {
                        (1. - (age - n.hold) / voice.release).max(0.).powi(2)
                    } else {
                        1.
                    };
                    let body: f32 = voice
                        .partials
                        .iter()
                        .map(|&(m, level)| {
                            let decay = voice.decay * (1. + 0.6 * (m - 1.));
                            (age * n.hz * m * TAU).sin() * level * (-decay * age).exp()
                        })
                        .sum();
                    body * attack * release * n.level
                })
                .sum()
        })
        .collect()
}

/// Scale to `peak`, then fade and filter as every one-shot is.
fn finish(samples: Vec<f32>, peak: f32) -> Vec<f32> {
    let top = samples.iter().fold(0_f32, |m, s| m.max(s.abs()));
    let samples = if top > 0. {
        samples.into_iter().map(|s| s * peak / top).collect()
    } else {
        samples
    };
    crate::sound::oneshot(samples, CUE_RATE)
}

/// A tiny, soft tick for focus and hover.
pub fn ui_focus() -> Vec<f32> {
    finish(synth(0.06, &MALLET, &[note(0., 2093., 0.01, 1.)]), 0.32)
}
/// Two quick rising mallet notes: open, do.
pub fn ui_confirm() -> Vec<f32> {
    finish(
        synth(
            0.26,
            &MALLET,
            &[note(0., 659.3, 0.05, 0.8), note(0.055, 987.8, 0.12, 1.)],
        ),
        0.55,
    )
}
/// The same two notes falling and a little lower: back out.
pub fn ui_back() -> Vec<f32> {
    finish(
        synth(
            0.24,
            &MALLET,
            &[note(0., 784., 0.04, 0.9), note(0.05, 523.3, 0.11, 0.85)],
        ),
        0.48,
    )
}
/// A short woody click with a falling pitch for a flipped option.
pub fn ui_toggle() -> Vec<f32> {
    let len = (CUE_RATE as f32 * 0.07) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / CUE_RATE as f32;
            phase += (1500. - 500. * (t / 0.07)) / CUE_RATE as f32;
            (phase * TAU).sin() * (-t * 70.).exp()
                + 0.3 * (phase * 2.02 * TAU).sin() * (-t * 120.).exp()
        })
        .collect();
    finish(samples, 0.42)
}
/// The slider detent: a very short, high tick.
pub fn ui_slider() -> Vec<f32> {
    finish(synth(0.035, &MALLET, &[note(0., 2637., 0.005, 1.)]), 0.24)
}
/// A low, soft double bump: that didn't work.
pub fn ui_error() -> Vec<f32> {
    let voice = Voice {
        partials: &[(1., 1.), (3., 0.33), (5., 0.12)],
        attack: 0.006,
        decay: 6.,
        release: 0.03,
    };
    finish(
        synth(
            0.3,
            &voice,
            &[note(0., 220., 0.07, 1.), note(0.12, 185., 0.09, 1.)],
        ),
        0.5,
    )
}

/// Taking the lead: a quick rising major arpeggio on the horn.
pub fn sting_lead() -> Vec<f32> {
    finish(
        synth(
            0.8,
            &HORN,
            &[
                note(0., 523.3, 0.08, 0.7),
                note(0.08, 659.3, 0.08, 0.75),
                note(0.16, 784., 0.36, 0.9),
                note(0.16, 1046.5, 0.36, 0.45),
            ],
        ),
        0.55,
    )
}
/// Losing the lead: the horn falls through a minor third and fades.
pub fn sting_lead_lost() -> Vec<f32> {
    finish(
        synth(
            0.8,
            &HORN,
            &[
                note(0., 587.3, 0.1, 0.8),
                note(0.11, 493.9, 0.1, 0.8),
                note(0.22, 392., 0.34, 0.7),
            ],
        ),
        0.45,
    )
}
/// One frag from winning: a tight rising fourth twice, then held.
pub fn sting_last_frag() -> Vec<f32> {
    finish(
        synth(
            0.9,
            &HORN,
            &[
                note(0., 659.3, 0.06, 0.8),
                note(0.09, 880., 0.06, 0.85),
                note(0.2, 659.3, 0.06, 0.8),
                note(0.29, 880., 0.42, 1.),
                note(0.29, 1318.5, 0.42, 0.3),
            ],
        ),
        0.55,
    )
}
/// The final minute: two clock chimes, high then low.
pub fn sting_final_minute() -> Vec<f32> {
    finish(
        synth(
            1.4,
            &CHIME,
            &[note(0., 1174.7, 0.5, 1.), note(0.38, 880., 0.75, 0.9)],
        ),
        0.5,
    )
}
/// Results, won: a horn fanfare up to a held major chord.
pub fn sting_win() -> Vec<f32> {
    finish(
        synth(
            1.8,
            &HORN,
            &[
                note(0., 523.3, 0.1, 0.7),
                note(0.12, 659.3, 0.1, 0.75),
                note(0.24, 784., 0.1, 0.8),
                note(0.38, 1046.5, 1.05, 0.9),
                note(0.38, 784., 1.05, 0.5),
                note(0.38, 659.3, 1.05, 0.45),
                note(0.38, 261.6, 1.05, 0.5),
            ],
        ),
        0.6,
    )
}
/// Results, lost: a gentle fall onto a soft minor chord.
pub fn sting_lose() -> Vec<f32> {
    finish(
        synth(
            1.8,
            &HORN,
            &[
                note(0., 784., 0.12, 0.6),
                note(0.16, 698.5, 0.12, 0.6),
                note(0.32, 622.3, 0.12, 0.6),
                note(0.5, 523.3, 0.95, 0.6),
                note(0.5, 392., 0.95, 0.45),
                note(0.5, 311.1, 0.95, 0.4),
                note(0.5, 130.8, 0.95, 0.45),
            ],
        ),
        0.45,
    )
}

// ---------------------------------------------------------------------------------------
// The menu bed: a slow, sparse pad with a few music-box notes, generated as it plays.

/// The pad's chords, each held for [`CHORD_SECONDS`]: Fmaj7, Am7, Dm9, Bbmaj7.
const CHORDS: [[f32; 4]; 4] = [
    [174.61, 220., 261.63, 329.63],
    [220., 261.63, 329.63, 392.],
    [146.83, 174.61, 220., 329.63],
    [116.54, 146.83, 174.61, 220.],
];
/// Each chord's root, an octave down, for a soft bass.
const ROOTS: [f32; 4] = [87.31, 110., 73.42, 116.54];
const CHORD_SECONDS: f64 = 6.;
/// Chords overlap by this much on each side.
const CHORD_FADE: f64 = 2.;
const PLUCK_STEP: f64 = 0.75;
const PLUCK_TAIL: f64 = 3.;
/// Which pluck steps sound, over eight steps: sparse on purpose.
const PLUCK_PATTERN: [bool; 8] = [true, false, false, true, false, true, false, false];
pub const MENU_RATE: u32 = 48000;

/// The menu bed: stereo at [`MENU_RATE`], endless and deterministic.
#[derive(Clone, Default)]
pub struct MenuPad {
    frame: u64,
    right: bool,
    pending: f32,
}
impl MenuPad {
    /// One stereo frame at `t` seconds.
    fn frame_at(t: f64) -> [f32; 2] {
        let mut out = [0_f32; 2];
        let slot = (t / CHORD_SECONDS).floor() as i64;
        // The current chord and its neighbours, each faded in and out with a
        // raised cosine so the changes never click.
        for k in slot - 1..=slot + 1 {
            let start = k as f64 * CHORD_SECONDS - CHORD_FADE;
            let end = (k + 1) as f64 * CHORD_SECONDS + CHORD_FADE;
            if t < start || t >= end {
                continue;
            }
            let span = end - start;
            let x = (t - start) / span;
            let edge = CHORD_FADE * 2. / span;
            let env = if x < edge {
                0.5 - 0.5 * (std::f64::consts::PI * x / edge).cos()
            } else if x > 1. - edge {
                0.5 - 0.5 * (std::f64::consts::PI * (1. - x) / edge).cos()
            } else {
                1.
            } as f32;
            let chord = k.rem_euclid(4) as usize;
            for (v, &hz) in CHORDS[chord].iter().enumerate() {
                // Two slightly detuned sines per note for a slow chorus.
                let hz = f64::from(hz);
                let a = (t * hz * std::f64::consts::TAU).sin();
                let b = (t * hz * 1.0021 * std::f64::consts::TAU).sin();
                let c = (t * hz * 2. * std::f64::consts::TAU).sin();
                let tone = ((a + b) * 0.5 + 0.12 * c) as f32 * env * 0.11;
                let pan = 0.3 + 0.4 * v as f32 / 3.;
                out[0] += tone * (1. - pan);
                out[1] += tone * pan;
            }
            let bass = (t * f64::from(ROOTS[chord]) * std::f64::consts::TAU).sin() as f32;
            out[0] += bass * env * 0.09;
            out[1] += bass * env * 0.09;
        }
        // A slow swell so the pad breathes.
        let breath = 0.85 + 0.15 * (t * 0.07 * std::f64::consts::TAU).sin() as f32;
        out[0] *= breath;
        out[1] *= breath;
        // Sparse music-box notes an octave above the chord.
        let step = (t / PLUCK_STEP).floor() as i64;
        let reach = (PLUCK_TAIL / PLUCK_STEP).ceil() as i64;
        for n in step - reach..=step {
            if n < 0 || !PLUCK_PATTERN[n.rem_euclid(8) as usize] {
                continue;
            }
            let age = t - n as f64 * PLUCK_STEP;
            if !(0. ..PLUCK_TAIL).contains(&age) {
                continue;
            }
            let at = n as f64 * PLUCK_STEP;
            let chord = ((at / CHORD_SECONDS).floor() as i64).rem_euclid(4) as usize;
            let pick = (n.wrapping_mul(2_654_435_761) >> 7).rem_euclid(4) as usize;
            let hz = f64::from(CHORDS[chord][pick]) * 2.;
            let attack = (age / 0.006).min(1.);
            let tail = ((PLUCK_TAIL - age) / 0.5).clamp(0., 1.);
            let env = (attack * (-age / 0.5).exp() * tail) as f32;
            let tone = ((age * hz * std::f64::consts::TAU).sin()
                + 0.2 * (age * hz * 3. * std::f64::consts::TAU).sin())
                as f32
                * env
                * 0.1;
            let pan = if n % 2 == 0 { 0.35 } else { 0.65 };
            out[0] += tone * (1. - pan);
            out[1] += tone * pan;
        }
        out
    }
}
impl Iterator for MenuPad {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.right {
            self.right = false;
            self.frame += 1;
            return Some(self.pending);
        }
        let [l, r] = Self::frame_at(self.frame as f64 / f64::from(MENU_RATE));
        self.pending = r;
        self.right = true;
        Some(l)
    }
}
impl MenuPad {
    /// Skip a frame without computing it, for when the bed is silent.
    pub fn pass(&mut self) {
        if self.right {
            self.right = false;
            self.frame += 1;
        } else {
            self.right = true;
            self.pending = 0.;
        }
    }
}

/// How loud each bed is: the menu pad and the three play stems.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MusicMix {
    pub menu: f32,
    pub stems: [f32; 3],
}
/// The music mix for a context. Home, the menus, pause and Results get the
/// menu pad alone; a match gets the three stems, following speed and fighting.
pub fn music_mix(music: f32, active: bool, speed: f32, pressure: f32) -> MusicMix {
    if !active {
        return MusicMix {
            menu: music * 0.8,
            stems: [0.; 3],
        };
    }
    MusicMix {
        menu: 0.,
        stems: [
            music * 0.42,
            music * (0.12 + (speed / 25.).min(1.) * 0.44 + pressure * 0.36),
            music * (0.02 + (speed / peck_session::MAX_RIDE_SPEED).min(1.) * 0.20),
        ],
    }
}

// ---------------------------------------------------------------------------------------
// Match moments: read from the standings and the clock the HUD shows.

/// Stingers are held back this long after the start, while the field sorts itself out.
pub const QUIET_START: u32 = 5 * HZ;
pub const FINAL_MINUTE: u32 = 60 * HZ;

/// Watches the standings and the clock for the local rider's moments, each once.
#[derive(Default)]
pub struct Moments {
    primed: bool,
    listener: Option<u64>,
    tick: u32,
    /// Who holds the lead: kept through a tie, lost when passed.
    leader: Option<u64>,
    match_point: bool,
    final_minute: bool,
}
impl Moments {
    /// Forget the match, so the next frame is taken in silently.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Who leads now, given who led before: a sole top scorer above zero, or
    /// the previous leader while they are still level at the top.
    fn leader_of(previous: Option<u64>, scores: &[ScoreEntry]) -> Option<u64> {
        let top = scores.iter().map(|e| e.frags).max()?;
        if top <= 0 {
            return None;
        }
        let mut at_top = scores.iter().filter(|e| e.frags == top);
        let first = at_top.next()?.id;
        if at_top.next().is_none() {
            return Some(first);
        }
        previous.filter(|p| scores.iter().any(|e| e.id == *p && e.frags == top))
    }

    /// This frame's stingers for the rider `s` belongs to.
    pub fn observe(
        &mut self,
        s: &Snapshot,
        scores: &[ScoreEntry],
        started: Option<u32>,
        heat_ticks: Option<u32>,
    ) -> Vec<Sting> {
        let discontinuity = !self.primed || self.listener != Some(s.id) || s.tick < self.tick;
        self.listener = Some(s.id);
        self.tick = s.tick;
        let total = heat_ticks.unwrap_or(MATCH_TICKS);
        let left = match heat_ticks {
            Some(length) => Some(length.saturating_sub(s.tick)),
            None => started.map(|start| MATCH_TICKS.saturating_sub(s.tick.saturating_sub(start))),
        }
        .filter(|_| !s.practice);
        // Frags only rank riders in a free-for-all frag race.
        let ranked = !s.practice
            && s.cake.is_none()
            && !s.twists.furthest_run()
            && scores.iter().all(|e| e.team().is_none());
        let leader = if ranked {
            Self::leader_of(self.leader, scores)
        } else {
            None
        };
        let target = peck_session::score_target_at(s.version, s.twists, scores.len(), s.bot_level);
        let own = scores.iter().find(|e| e.id == s.id).map(|e| e.frags);
        let match_point = ranked && target > 1 && own == Some(target - 1);
        let final_minute = left.is_some_and(|left| left > 0 && left <= FINAL_MINUTE);
        let mut stings = Vec::new();
        let over = s.outcome.is_some() || left == Some(0);
        let early = left.is_some_and(|left| total.saturating_sub(left) < QUIET_START);
        if !discontinuity && !over && !early {
            if leader != self.leader {
                if leader == Some(s.id) {
                    stings.push(Sting::LeadTaken);
                } else if self.leader == Some(s.id) {
                    stings.push(Sting::LeadLost);
                }
            }
            if match_point && !self.match_point {
                stings.push(Sting::LastFrag);
            }
            if final_minute && !self.final_minute && total > FINAL_MINUTE + QUIET_START {
                stings.push(Sting::FinalMinute);
            }
        }
        self.primed = true;
        self.leader = leader;
        if discontinuity {
            // A new match or a scrub: take the moment as it stands, quietly.
            self.match_point = match_point;
            self.final_minute = final_minute;
        } else {
            // Once a match: reaching match point again after a fall stays quiet.
            self.match_point |= match_point;
            self.final_minute |= final_minute;
        }
        stings
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use peck_session::{Game, Rules, authority::*};

    /// Every new clip passes the checks the recorded one-shots do: silent
    /// ends, no full-swing spikes, and headroom under full scale.
    pub(crate) fn assert_clean(name: &str, s: &[f32]) {
        assert!(!s.is_empty(), "{name} is empty");
        assert!(
            s[0].abs() < 0.01 && s[s.len() - 1].abs() < 0.01,
            "{name} clicks at an end"
        );
        let step = s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
        assert!(step < 0.6, "{name} jumps {step} between samples");
        let peak = s.iter().fold(0_f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.1 && peak < 0.9, "{name} peaks at {peak}");
    }

    pub(crate) fn all_cues() -> Vec<(&'static str, Vec<f32>)> {
        vec![
            ("ui-focus", ui_focus()),
            ("ui-confirm", ui_confirm()),
            ("ui-back", ui_back()),
            ("ui-toggle", ui_toggle()),
            ("ui-slider", ui_slider()),
            ("ui-error", ui_error()),
            ("sting-lead", sting_lead()),
            ("sting-lead-lost", sting_lead_lost()),
            ("sting-last-frag", sting_last_frag()),
            ("sting-final-minute", sting_final_minute()),
            ("sting-win", sting_win()),
            ("sting-lose", sting_lose()),
        ]
    }

    #[test]
    fn synthesised_cues_start_and_end_silent_without_spikes() {
        let cues = all_cues();
        for (name, s) in &cues {
            assert_clean(name, s);
        }
        // Each is its own sound.
        for (i, (a, x)) in cues.iter().enumerate() {
            for (b, y) in &cues[i + 1..] {
                assert!(x != y, "{a} and {b} are the same clip");
            }
        }
        // UI cues are short; stings are longer but still brief.
        for (name, s) in &cues {
            let seconds = s.len() as f32 / CUE_RATE as f32;
            let limit = if name.starts_with("ui-") { 0.35 } else { 2. };
            assert!(seconds <= limit, "{name} lasts {seconds} s");
        }
    }

    #[test]
    fn the_menu_pad_is_smooth_bounded_and_unlike_the_play_stems() {
        let mut pad = MenuPad::default();
        // Thirty seconds crosses every chord change and wraps the progression.
        let samples: Vec<f32> = pad.by_ref().take(MENU_RATE as usize * 2 * 30).collect();
        let peak = samples.iter().fold(0_f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.15 && peak < 0.7, "pad peaks at {peak}");
        // Per channel, no sample-to-sample jump anywhere near a click.
        for channel in 0..2 {
            let side: Vec<f32> = samples.iter().skip(channel).step_by(2).copied().collect();
            let step = side
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0., f32::max);
            assert!(step < 0.05, "the pad jumps {step}");
        }
        // Deterministic: a fresh pad plays the same opening.
        let again: Vec<f32> = MenuPad::default().take(4800).collect();
        assert_eq!(&samples[..4800], &again[..]);
        // Skipping keeps the frame clock, so the bed never drifts.
        let mut skipped = MenuPad::default();
        for _ in 0..2000 {
            skipped.pass();
        }
        assert_eq!(skipped.frame, 1000);
        assert_eq!(skipped.next(), Some(samples[2000]));
    }

    #[test]
    fn menus_and_play_use_different_beds() {
        for music in [0.32, 1.] {
            let menu = music_mix(music, false, 0., 0.);
            assert!(menu.menu > 0., "the menu pad plays on menus");
            assert_eq!(menu.stems, [0.; 3], "no play stem plays on menus");
            for speed in [0., 12., 30.] {
                let play = music_mix(music, true, speed, 0.5);
                assert_eq!(play.menu, 0., "the menu pad is silent in play");
                assert!(play.stems[0] > 0. && play.stems[1] > 0. && play.stems[2] > 0.);
            }
        }
        // The music slider silences both.
        assert_eq!(music_mix(0., false, 0., 0.).menu, 0.);
        assert_eq!(music_mix(0., true, 20., 1.).stems, [0.; 3]);
    }

    fn rows(frags: &[(u64, i16)]) -> Vec<ScoreEntry> {
        frags
            .iter()
            .map(|&(id, frags)| ScoreEntry {
                id,
                frags,
                rider: 0,
                team: 0,
            })
            .collect()
    }

    fn frame(id: u64, tick: u32) -> Snapshot {
        let game = Game::new(
            Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut frame = game.broadcast_frame(id).unwrap();
        frame.tick = tick;
        frame.practice = false;
        frame.outcome = None;
        frame
    }

    #[test]
    fn the_lead_stings_once_per_change_and_ties_keep_the_leader() {
        let mut m = Moments::default();
        let started = Some(0);
        let mut s = frame(1001, 0);
        let mut at = |m: &mut Moments, tick: u32, table: &[(u64, i16)]| {
            s.tick = tick;
            m.observe(&s, &rows(table), started, None)
        };
        assert!(at(&mut m, 10, &[(1001, 0), (1002, 0)]).is_empty());
        // Inside the first five seconds nothing stings, even a new leader.
        assert!(at(&mut m, 100, &[(1001, 1), (1002, 0)]).is_empty());
        // Caught: a tie keeps the lead with who had it.
        assert!(at(&mut m, 400, &[(1001, 1), (1002, 1)]).is_empty());
        assert_eq!(at(&mut m, 500, &[(1001, 1), (1002, 2)]), [Sting::LeadLost]);
        assert!(at(&mut m, 501, &[(1001, 1), (1002, 2)]).is_empty());
        assert!(at(&mut m, 600, &[(1001, 2), (1002, 2)]).is_empty());
        assert_eq!(at(&mut m, 700, &[(1001, 3), (1002, 2)]), [Sting::LeadTaken]);
        assert!(at(&mut m, 800, &[(1001, 3), (1002, 2)]).is_empty());
        // Two others passing each other is none of ours.
        let mut m = Moments::default();
        at(&mut m, 400, &[(1001, 0), (1002, 1), (1003, 0)]);
        assert!(at(&mut m, 500, &[(1001, 0), (1002, 1), (1003, 2)]).is_empty());
    }

    #[test]
    fn a_bot_match_stings_once_per_change_of_leader_and_once_for_the_final_minute() {
        // A three-minute Cup-style heat with six bots, heard from every seat.
        const HEAT: u32 = 180 * HZ;
        let mut game = Game::new(
            Rules {
                bots: 6,
                seats: 6,
                ..Rules::default()
            },
            23,
        );
        let ids: Vec<u64> = (1001..=1006).collect();
        let mut moments: Vec<Moments> = ids.iter().map(|_| Moments::default()).collect();
        let mut heard: Vec<Vec<(u32, Sting)>> = vec![Vec::new(); ids.len()];
        // Reference: the sticky leader, worked out separately.
        let mut leader: Option<u64> = None;
        let mut changes: Vec<(u32, Option<u64>, Option<u64>)> = Vec::new();
        while game.tick_no < HEAT && game.outcome().is_none() {
            game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ).unwrap())
                .unwrap();
            let scores: Vec<ScoreEntry> = game.scores().collect();
            let top = scores.iter().map(|e| e.frags).max().unwrap_or(0);
            let tops: Vec<u64> = scores
                .iter()
                .filter(|e| e.frags == top)
                .map(|e| e.id)
                .collect();
            let now = if top <= 0 {
                None
            } else if tops.len() == 1 {
                Some(tops[0])
            } else {
                leader.filter(|l| tops.contains(l))
            };
            if now != leader {
                changes.push((game.tick_no, leader, now));
                leader = now;
            }
            for (k, &id) in ids.iter().enumerate() {
                let s = game.broadcast_frame(id).unwrap();
                for sting in moments[k].observe(&s, &scores, None, Some(HEAT)) {
                    heard[k].push((s.tick, sting));
                }
            }
        }
        assert!(
            changes.len() >= 2,
            "the bots never changed leader: {changes:?}"
        );
        for (k, &id) in ids.iter().enumerate() {
            let expect_taken: Vec<u32> = changes
                .iter()
                .filter(|c| c.2 == Some(id) && c.0 >= QUIET_START)
                .map(|c| c.0)
                .collect();
            let expect_lost: Vec<u32> = changes
                .iter()
                .filter(|c| c.1 == Some(id) && c.0 >= QUIET_START)
                .map(|c| c.0)
                .collect();
            let of = |kind: Sting| -> Vec<u32> {
                heard[k]
                    .iter()
                    .filter(|(_, s)| *s == kind)
                    .map(|(t, _)| *t)
                    .collect()
            };
            assert_eq!(of(Sting::LeadTaken), expect_taken, "rider {id} lead taken");
            assert_eq!(of(Sting::LeadLost), expect_lost, "rider {id} lead lost");
            assert!(heard[k].iter().all(|(t, _)| *t >= QUIET_START));
            let finals = of(Sting::FinalMinute);
            if game.tick_no > HEAT - FINAL_MINUTE {
                assert_eq!(finals, [HEAT - FINAL_MINUTE], "rider {id} final minute");
            }
            assert!(of(Sting::LastFrag).len() <= 1);
        }
        assert!(
            game.tick_no > HEAT - FINAL_MINUTE,
            "the heat ended before its final minute at {}",
            game.tick_no
        );
    }

    #[test]
    fn last_frag_and_final_minute_sting_once_and_scrubbing_is_quiet() {
        let mut s = frame(1001, 0);
        let target = peck_session::score_target_at(s.version, s.twists, 2, s.bot_level);
        let mut m = Moments::default();
        s.tick = 600;
        assert!(
            m.observe(&s, &rows(&[(1001, 0), (1002, 0)]), Some(0), None)
                .is_empty()
        );
        s.tick = 700;
        let got = m.observe(&s, &rows(&[(1001, target - 1), (1002, 0)]), Some(0), None);
        assert_eq!(got, [Sting::LeadTaken, Sting::LastFrag]);
        s.tick = 800;
        let got = m.observe(&s, &rows(&[(1001, target - 2), (1002, 0)]), Some(0), None);
        assert!(got.is_empty());
        s.tick = 900;
        let got = m.observe(&s, &rows(&[(1001, target - 1), (1002, 0)]), Some(0), None);
        assert!(got.is_empty(), "match point stings once a match");
        // The final minute.
        s.tick = MATCH_TICKS - FINAL_MINUTE - 1;
        let table = rows(&[(1001, target - 1), (1002, 0)]);
        assert!(m.observe(&s, &table, Some(0), None).is_empty());
        s.tick += 1;
        assert_eq!(m.observe(&s, &table, Some(0), None), [Sting::FinalMinute]);
        s.tick += 600;
        assert!(m.observe(&s, &table, Some(0), None).is_empty());
        // Scrubbing back and forth into the final minute is quiet.
        s.tick = 100;
        assert!(m.observe(&s, &table, Some(0), None).is_empty());
        s.tick = MATCH_TICKS - 30 * HZ;
        let mut fresh = Moments::default();
        assert!(fresh.observe(&s, &table, Some(0), None).is_empty());
        // Practice has no moments.
        let mut m = Moments::default();
        s.practice = true;
        s.tick = 600;
        m.observe(&s, &rows(&[(1001, 0)]), Some(0), None);
        s.tick = 700;
        assert!(m.observe(&s, &rows(&[(1001, 5)]), Some(0), None).is_empty());
    }
}
