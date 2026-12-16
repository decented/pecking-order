use crate::sound_cues::{self, MenuPad, Moments, Sting, UiCue};
use crate::{scene::Viewpoint, ui::Settings};
use peck_session::{
    Appearance, ArenaId, BLAST_TICKS, BREEDS, HZ, KillRecord, MATCH_TICKS, Medal, ObjectKind,
    ObjectView, ScoreEntry, Snapshot, Vec3, Weapon, medals,
};
use rodio::{Decoder, Sink, Source, buffer::SamplesBuffer};
use std::{
    cell::Cell,
    io::Cursor,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
    time::Instant,
};

type Clip = SamplesBuffer<f32>;
/// Raw mono signed 16-bit little-endian samples at `rate` Hz.
fn samples(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(2)
        .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.)
        .collect()
}
/// A clip that plays once: faded in and out so it never starts or stops on
/// a click, and with the sample-to-sample spikes above the hearing range
/// taken off, which otherwise crack on small speakers when hits pile up.
pub(crate) fn oneshot(mut s: Vec<f32>, rate: u32) -> Vec<f32> {
    // Butterworth low-pass at 8 kHz: the sounds keep their body, which sits
    // well below, and lose the single-sample spikes that crack.
    let cutoff = 8_000_f32.min(rate as f32 * 0.4);
    let w = std::f32::consts::TAU * cutoff / rate as f32;
    let alpha = w.sin() / std::f32::consts::SQRT_2;
    let a0 = 1. + alpha;
    let b1 = (1. - w.cos()) / a0;
    let b0 = b1 / 2.;
    let a1 = -2. * w.cos() / a0;
    let a2 = (1. - alpha) / a0;
    let (mut x1, mut x2, mut y1, mut y2) = (0., 0., 0., 0.);
    for x in &mut s {
        let y = b0 * *x + b1 * x1 + b0 * x2 - a1 * y1 - a2 * y2;
        (x2, x1, y2, y1) = (x1, *x, y1, y);
        *x = y;
    }
    let fade = (rate as usize * 3 / 1000).min(s.len() / 2).max(1);
    let n = s.len();
    for i in 0..fade {
        let g = i as f32 / fade as f32;
        s[i] *= g;
        s[n - 1 - i] *= g;
    }
    s
}
/// Breakaway's EMP siren: a two-tone wail for the two-second warning.
fn siren() -> Clip {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 2.) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let sweep = (t * 2.5 * std::f32::consts::TAU).sin() * 0.5 + 0.5;
            let freq = 620. + 520. * sweep;
            phase += freq / RATE as f32;
            let tone = (phase * std::f32::consts::TAU).sin() * 0.6
                + (phase * 2. * std::f32::consts::TAU).sin() * 0.2;
            tone * 0.55
        })
        .collect();
    SamplesBuffer::new(1, RATE, oneshot(samples, RATE))
}

/// Breakaway's EMP blast: a falling boom under an electric crackle.
fn emp_boom() -> Clip {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 1.4) as usize;
    let mut phase = 0_f32;
    let mut noise = 0x1234_5678_u32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let freq = 30. + 140. * (-t * 4.).exp();
            phase += freq / RATE as f32;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
            let boom = (phase * std::f32::consts::TAU).sin() * (-t * 2.6).exp();
            let crackle = hiss * (-t * 7.).exp() * 0.45;
            (boom * 0.9 + crackle) * 0.8
        })
        .collect();
    SamplesBuffer::new(1, RATE, oneshot(samples, RATE))
}

/// Scale `samples` so the loudest is `peak`.
fn normalised(mut samples: Vec<f32>, peak: f32) -> Vec<f32> {
    let top = samples.iter().fold(0_f32, |m, s| m.max(s.abs()));
    if top > 0. {
        for s in &mut samples {
            *s *= peak / top;
        }
    }
    samples
}

/// What a footfall adds on ground that is not firm (v69): a squelch in mud
/// and soft going, a crunch on gravel, a splash in the wet and a hiss on ice
/// and oil. Index by [`ground_layer`].
fn ground_steps() -> [Clip; 4] {
    const RATE: u32 = 24000;
    let make = |length: f32, seed: u32, voice: &dyn Fn(f32, f32, &mut f32, &mut f32) -> f32| {
        let len = (RATE as f32 * length) as usize;
        let mut noise = seed;
        let (mut low, mut high) = (0_f32, 0_f32);
        let samples = (0..len)
            .map(|i| {
                noise ^= noise << 13;
                noise ^= noise >> 17;
                noise ^= noise << 5;
                let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
                voice(i as f32 / RATE as f32, hiss, &mut low, &mut high)
            })
            .collect();
        SamplesBuffer::new(1, RATE, normalised(samples, 0.7))
    };
    // A suck: dark noise under a tone that drops away.
    let squelch = make(0.22, 0x5eed_0001, &|t, hiss, low, _| {
        *low += (hiss - *low) * 0.08;
        let tone = (std::f32::consts::TAU * (150. - 260. * t) * t).sin();
        (*low * 2.4 + tone * 0.5) * (t / 0.02).min(1.) * (-t * 14.).exp()
    });
    // Grit: sparse clicks through a bright band.
    let crunch = make(0.16, 0x5eed_0002, &|t, hiss, low, high| {
        let click = if hiss.abs() > 0.93 {
            hiss * 2.
        } else {
            hiss * 0.15
        };
        *low += (click - *low) * 0.55;
        let band = click - *low;
        *high = band;
        *high * (-t * 22.).exp()
    });
    // A slap of water: a burst that rings briefly.
    let splash = make(0.25, 0x5eed_0003, &|t, hiss, low, _| {
        *low += (hiss - *low) * 0.3;
        let ring = (std::f32::consts::TAU * 900. * t).sin() * (-t * 30.).exp() * 0.3;
        ((hiss - *low) * 0.9 + ring) * (t / 0.005).min(1.) * (-t * 16.).exp()
    });
    // A skate's hiss: thin, high and steady, fading.
    let skid = make(0.3, 0x5eed_0004, &|t, hiss, low, _| {
        *low += (hiss - *low) * 0.6;
        (hiss - *low) * 0.8 * (t / 0.03).min(1.) * (-t * 7.).exp()
    });
    [squelch, crunch, splash, skid]
}

/// The layer [`ground_steps`] adds for `surface`, and how loud.
fn ground_layer(surface: peck_session::Surface) -> Option<(usize, f32)> {
    use peck_session::Surface;
    match surface {
        Surface::Mud => Some((0, 1.)),
        Surface::Soft => Some((0, 0.45)),
        Surface::Gravel => Some((1, 0.8)),
        Surface::Wet => Some((2, 0.8)),
        Surface::Slick => Some((3, 0.7)),
        _ => None,
    }
}

/// The Gallop Gallery's hit: a wooden tock and a bright, short ping from two
/// inharmonic partials, nothing like the round start bell.
fn target_ping() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.32) as usize;
    let mut noise = 0x2468_ace1_u32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
            let tock = hiss * (-t * 160.).exp() * 0.5
                + (t * 620. * std::f32::consts::TAU).sin() * (-t * 55.).exp() * 0.5;
            let ping = ((t * 1760. * std::f32::consts::TAU).sin()
                + 0.45 * (t * 1760. * 2.76 * std::f32::consts::TAU).sin())
                * (-t * 14.).exp()
                * 0.42;
            tock + ping
        })
        .collect();
    normalised(samples, 0.8)
}
/// A short xorshift noise source in [-1, 1).
fn hiss_source(seed: u32) -> impl FnMut() -> f32 {
    let mut noise = seed;
    move || {
        noise ^= noise << 13;
        noise ^= noise >> 17;
        noise ^= noise << 5;
        (noise as f32 / u32::MAX as f32 - 0.5) * 2.
    }
}

/// The Bag of Seed's blast (v70): a soft "pf" of air and a round, dropping
/// "oomp" from the beak, with a rattle of grain. A cartoon, not a gun.
fn seed_pfoomp() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.34) as usize;
    let mut hiss = hiss_source(0x5eed_b1a5);
    let (mut low, mut phase) = (0_f32, 0_f32);
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            low += (h - low) * 0.35;
            let pf = (h - low) * (-t * 90.).exp() * 0.5;
            // The pitch drops from a hollow pop to a low thump.
            phase += std::f32::consts::TAU * (95. + 170. * (-t * 22.).exp()) / RATE as f32;
            let oomp = phase.sin() * (t / 0.012).min(1.) * (-t * 11.).exp();
            let rattle = if h.abs() > 0.97 { h * 0.35 } else { 0. } * (-t * 18.).exp();
            pf + oomp + rattle
        })
        .collect();
    normalised(samples, 0.62)
}

/// Seed poured into the beak (v70): a dry rustle of grain and three gulps,
/// after a beat for the head to tip back.
fn seed_glug() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 1.25) as usize;
    let mut hiss = hiss_source(0x5eed_6106);
    let mut low = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            low += (h - low) * 0.5;
            let pour = ((t - 0.22) / 0.06).clamp(0., 1.) * ((1.18 - t) / 0.1).clamp(0., 1.);
            let grit = if h.abs() > 0.9 { h } else { h * 0.1 };
            let rustle = (grit - low) * pour * 0.22;
            // Each gulp a rising bubble of a tone.
            let gulp: f32 = [0.36, 0.66, 0.96]
                .iter()
                .map(|&at| {
                    let g = t - at;
                    if !(0. ..0.12).contains(&g) {
                        return 0.;
                    }
                    let pitch = 170. + 1900. * g;
                    (std::f32::consts::TAU * pitch * g).sin()
                        * (g / 0.01).min(1.)
                        * (-g * 32.).exp()
                })
                .sum();
            rustle + gulp
        })
        .collect();
    normalised(samples, 0.5)
}

/// The Zap Cannon's crackle (v71) as the arc jumps rider to rider or
/// back into its shooter: a dry spit of sparks over a buzz.
fn zap_crackle() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.22) as usize;
    let mut hiss = hiss_source(0x2a9c_7ac1);
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            let spit = if h.abs() > 0.93 { h } else { h * 0.08 };
            phase += 120. / RATE as f32;
            let buzz = ((phase * std::f32::consts::TAU).sin().signum() * 0.25) * (-t * 14.).exp();
            (spit + buzz) * (t / 0.004).min(1.) * (-t * 9.).exp()
        })
        .collect();
    normalised(samples, 0.55)
}

/// The Zap Cannon blowing up in hand (v71): a sharp crack, a boom that
/// falls away and a rattle of bits.
fn zap_bang() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 1.1) as usize;
    let mut hiss = hiss_source(0xb1a5_7e0d);
    let (mut low, mut phase) = (0_f32, 0_f32);
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            low += (h - low) * 0.08;
            let crack = h * (-t * 60.).exp();
            phase += std::f32::consts::TAU * (45. + 140. * (-t * 7.).exp()) / RATE as f32;
            let boom = (phase.sin() * 0.8 + low * 3.) * (t / 0.006).min(1.) * (-t * 3.2).exp();
            let rattle = if h.abs() > 0.985 { h * 0.5 } else { 0. } * (-t * 4.).exp();
            crack + boom + rattle
        })
        .collect();
    normalised(samples, 0.85)
}

/// A worn-out Zap Cannon dying in hand (v71): a few failing pops, each
/// lower and further apart, and a last fizzle.
fn zap_sputter() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.95) as usize;
    let mut hiss = hiss_source(0x5b77_e4ed);
    let pops = [0., 0.13, 0.3, 0.52, 0.75];
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            let pop: f32 = pops
                .iter()
                .enumerate()
                .map(|(n, &at)| {
                    let g = t - at;
                    if !(0. ..0.09).contains(&g) {
                        return 0.;
                    }
                    let pitch = 260. - 40. * n as f32;
                    ((std::f32::consts::TAU * pitch * g).sin() * 0.7 + h * 0.4)
                        * (-g * 45.).exp()
                        * (1. - 0.15 * n as f32)
                })
                .sum();
            let fizzle =
                h * 0.12 * ((t - 0.7) / 0.05).clamp(0., 1.) * (-(t - 0.7).max(0.) * 6.).exp();
            pop + fizzle
        })
        .collect();
    normalised(samples, 0.5)
}

/// A thrown-away Zap Cannon landing (v71): a clank and two bounces of
/// tinny metal.
fn zap_clatter() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.6) as usize;
    let mut hiss = hiss_source(0xc1a7_7e55);
    let hits = [(0., 1.), (0.11, 0.6), (0.19, 0.35)];
    let modes = [612., 1340., 2280., 3170.];
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            hits.iter()
                .map(|&(at, gain)| {
                    let g = t - at;
                    if g < 0. {
                        return 0.;
                    }
                    let ring: f32 = modes
                        .iter()
                        .enumerate()
                        .map(|(k, f)| {
                            (std::f32::consts::TAU * f * (1. + 0.03 * at) * g).sin()
                                * (-g * (14. + 9. * k as f32)).exp()
                                / (1. + k as f32)
                        })
                        .sum();
                    (ring + h * 0.5 * (-g * 70.).exp()) * gain
                })
                .sum::<f32>()
        })
        .collect();
    normalised(samples, 0.5)
}

/// The Golden Goose's parachute (v71): a soft flutter of cloth in the wind.
fn goose_flutter() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.55) as usize;
    let mut hiss = hiss_source(0x90_05e1);
    let mut low = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            low += (hiss() - low) * 0.12;
            let flap = (std::f32::consts::TAU * 13. * t).sin().max(0.).powi(3);
            low * flap * (t / 0.05).min(1.) * ((0.55 - t) / 0.15).clamp(0., 1.)
        })
        .collect();
    normalised(samples, 0.35)
}

/// The golden egg landing (v71): a big hollow cartoon bonk.
fn goose_bonk() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.6) as usize;
    let mut hiss = hiss_source(0xb0_4c11);
    let mut low = 0_f32;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            low += (hiss() - low) * 0.05;
            phase += std::f32::consts::TAU * (150. + 260. * (-t * 18.).exp()) / RATE as f32;
            let tone = phase.sin() + 0.35 * (phase * 2.01).sin() + 0.15 * (phase * 3.03).sin();
            let thud = low * 4. * (-t * 30.).exp();
            (tone * (-t * 6.5).exp() + thud) * (t / 0.002).min(1.)
        })
        .collect();
    normalised(samples, 0.7)
}

/// An egg laid (v71): a cartoon plop, a quick upward bloop.
fn egg_plop() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.14) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * (240. + 900. * (t / 0.08).min(1.)) / RATE as f32;
            phase.sin() * (t / 0.004).min(1.) * (-t * 26.).exp()
        })
        .collect();
    normalised(samples, 0.45)
}

/// An egg cracking open (v71): a dry snap and a crackle of shell.
fn egg_crack() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.2) as usize;
    let mut hiss = hiss_source(0xc4_ac4e);
    let snaps = [0., 0.035, 0.07, 0.11];
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let h = hiss();
            snaps
                .iter()
                .enumerate()
                .map(|(n, &at)| {
                    let g = t - at;
                    if g < 0. {
                        return 0.;
                    }
                    let grit = if h.abs() > 0.6 { h } else { h * 0.2 };
                    grit * (-g * 90.).exp() * (1. - 0.2 * n as f32)
                })
                .sum::<f32>()
        })
        .collect();
    normalised(samples, 0.4)
}

/// A golden chick (v71): two high little peeps.
fn chick_peep() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.24) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let (g, rise) = if t < 0.1 { (t, 1.) } else { (t - 0.12, 0.85) };
            if !(0. ..0.08).contains(&g) {
                return 0.;
            }
            let pitch = rise * (2600. + 900. * (std::f32::consts::PI * g / 0.08).sin());
            phase += std::f32::consts::TAU * pitch / RATE as f32;
            phase.sin() * (std::f32::consts::PI * g / 0.08).sin()
        })
        .collect();
    normalised(samples, 0.3)
}

/// A chick's laser shot (v71): a tiny falling pew.
fn chick_pew() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.09) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            phase += std::f32::consts::TAU * (2400. * (-t * 22.).exp() + 500.) / RATE as f32;
            (phase.sin() + 0.3 * (phase * 2.).sin().signum() * 0.3)
                * (t / 0.002).min(1.)
                * (-t * 30.).exp()
        })
        .collect();
    normalised(samples, 0.22)
}

/// A chick popped (v71): a soft pop and a puff of feathers.
fn feather_pop() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.25) as usize;
    let mut hiss = hiss_source(0xfe_a7e5);
    let mut low = 0_f32;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            low += (hiss() - low) * 0.18;
            phase += std::f32::consts::TAU * (700. * (-t * 40.).exp() + 160.) / RATE as f32;
            let pop = phase.sin() * (-t * 45.).exp();
            let puff = low * 1.5 * (t / 0.02).min(1.) * (-t * 14.).exp();
            pop + puff
        })
        .collect();
    normalised(samples, 0.45)
}

/// THE GOLDEN GOOSE HAS LANDED (v71): a short brassy fanfare sting.
fn goose_fanfare() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 1.35) as usize;
    // G4, C5, E5 in quick steps, then a held C major chord.
    let notes: [(f32, f32, &[f32]); 4] = [
        (0., 0.11, &[392.]),
        (0.13, 0.11, &[523.25]),
        (0.26, 0.11, &[659.25]),
        (0.39, 0.95, &[523.25, 659.25, 783.99]),
    ];
    let mut low = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let raw: f32 = notes
                .iter()
                .map(|&(at, long, pitches)| {
                    let g = t - at;
                    if !(0. ..long).contains(&g) {
                        return 0.;
                    }
                    let env = (g / 0.015).min(1.) * ((long - g) / 0.08).clamp(0., 1.);
                    let vibrato = 1. + 0.006 * (g * 32.).sin() * (g / 0.3).min(1.);
                    pitches
                        .iter()
                        .map(|f| {
                            // A bright, brassy saw.
                            let x = (f * vibrato * g).fract();
                            2. * x - 1.
                        })
                        .sum::<f32>()
                        * env
                })
                .sum();
            low += (raw - low) * 0.22;
            low
        })
        .collect();
    normalised(samples, 0.5)
}

/// The Golden Goose's clips (v71).
struct GooseClips {
    flutter: Clip,
    bonk: Clip,
    plop: Clip,
    crack: Clip,
    peep: Clip,
    pew: Clip,
    pop: Clip,
    fanfare: Clip,
}
impl GooseClips {
    fn new() -> Self {
        let clip = |s| SamplesBuffer::new(1, 24000, oneshot(s, 24000));
        Self {
            flutter: clip(goose_flutter()),
            bonk: clip(goose_bonk()),
            plop: clip(egg_plop()),
            crack: clip(egg_crack()),
            peep: clip(chick_peep()),
            pew: clip(chick_pew()),
            pop: clip(feather_pop()),
            fanfare: clip(goose_fanfare()),
        }
    }
}

fn target_ding() -> Clip {
    SamplesBuffer::new(1, 24000, oneshot(target_ping(), 24000))
}

/// A rockfall broken by an egg: a crack, then rubble tumbling down low.
fn rock_rubble() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.9) as usize;
    let mut noise = 0x1357_9bdf_u32;
    let mut low = 0_f32;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
            // Rubble: low-passed noise in uneven bursts.
            low += (hiss - low) * 0.08;
            let bursts = 0.55 + 0.45 * (t * 23.).sin() * (t * 7.3).cos();
            let rubble = low * 2.4 * bursts * (-t * 3.2).exp();
            let crack = hiss * (-t * 90.).exp() * 0.8;
            phase += (55. + 60. * (-t * 9.).exp()) / RATE as f32;
            let thud = (phase * std::f32::consts::TAU).sin() * (-t * 6.).exp() * 0.7;
            rubble + crack + thud
        })
        .collect();
    normalised(samples, 0.85)
}
/// Timber taking a load: a slow stick-slip groan.
fn timber_creak() -> Clip {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.7) as usize;
    let mut noise = 0x2468_ace1_u32;
    let (mut phase, mut grit) = (0_f32, 0_f32);
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
            // The pitch climbs as the grain slips, in fits and starts.
            let slip = 0.5 + 0.5 * (t * 31.).sin();
            phase += (150. + 190. * t + 40. * slip) / RATE as f32;
            let saw = 2. * (phase - phase.floor()) - 1.;
            grit += (hiss - grit) * 0.3;
            let swell = (t * std::f32::consts::PI / 0.7).sin().powi(2);
            (saw * 0.6 + grit * 0.5) * slip * swell
        })
        .collect();
    SamplesBuffer::new(1, RATE, oneshot(normalised(samples, 0.7), RATE))
}

/// Steel shutting on steel: a clang that rings off.
fn steel_clang() -> Clip {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.8) as usize;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let ring: f32 = [
                (310., 1.0, 5.),
                (742., 0.7, 7.),
                (1130., 0.5, 9.),
                (1985., 0.35, 13.),
            ]
            .into_iter()
            .map(|(hz, level, fade): (f32, f32, f32)| {
                (t * hz * std::f32::consts::TAU).sin() * level * (-t * fade).exp()
            })
            .sum();
            let thud = (t * 70. * std::f32::consts::TAU).sin() * (-t * 22.).exp();
            ring * 0.5 + thud
        })
        .collect();
    SamplesBuffer::new(1, RATE, oneshot(normalised(samples, 0.8), RATE))
}

/// What an arena's moving obstacles did in the ticks after `from` up to
/// `to` that is worth hearing: each with where it happened. A boulder
/// setting off, a log through the bottom of its swing, the gate slamming
/// shut, and a sail sweeping past `ear`.
fn mover_cues(
    map: ArenaId,
    from: u32,
    to: u32,
    ear: Vec3,
) -> Vec<(peck_session::movers::MoverKind, Vec3)> {
    use peck_session::movers::MoverKind;
    let mut cues = Vec::new();
    // A long gap is a seek or a stall: say nothing of what was missed.
    if to <= from || to - from > 8 {
        return cues;
    }
    for mover in map.movers() {
        for tick in from + 1..=to {
            let (before, now, after) = (
                mover.pose(tick.saturating_sub(1), 0.),
                mover.pose(tick, 0.),
                mover.pose(tick + 1, 0.),
            );
            let (was, is, next) = (before.vel.length(), now.vel.length(), after.vel.length());
            let heard = match mover.kind {
                MoverKind::Boulder => was < 0.05 && is >= 0.05,
                MoverKind::Gate => was >= 0.05 && is < 0.05,
                MoverKind::Log => is > 1. && is >= was && is > next,
                MoverKind::Sail | MoverKind::WreckingBall => {
                    let gap = |p: Vec3| (p - ear).with_y(0.).length();
                    gap(now.pos) < 26.
                        && gap(now.pos) <= gap(before.pos)
                        && gap(now.pos) < gap(after.pos)
                }
                MoverKind::Snowball => was < 0.05 && is >= 0.05,
                MoverKind::Ice | MoverKind::Oil => false,
            };
            if heard {
                cues.push((mover.kind, now.pos));
            }
        }
    }
    cues
}

fn rock_smash() -> Clip {
    SamplesBuffer::new(1, 24000, oneshot(rock_rubble(), 24000))
}

/// Laid over the kill sound for a kill at a gallop or faster: an airy whoosh
/// that rises into a whip-crack. `redline` makes it brighter and longer.
fn speed_snap(redline: bool) -> Vec<f32> {
    const RATE: u32 = 24000;
    let length = if redline { 0.55 } else { 0.4 };
    let len = (RATE as f32 * length) as usize;
    let mut noise = 0x0bad_f00d_u32;
    let mut band = 0_f32;
    let mut prev = 0_f32;
    let crack_at = length * 0.72;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            noise ^= noise << 13;
            noise ^= noise >> 17;
            noise ^= noise << 5;
            let hiss = (noise as f32 / u32::MAX as f32 - 0.5) * 2.;
            // A rising band of air: a one-pole high-pass over a swelling low-pass.
            let open = 0.04 + 0.5 * (t / length).powi(2) * if redline { 1.3 } else { 1. };
            band += (hiss - band) * open.min(0.9);
            let air = (band - prev) * 2.;
            prev = band;
            let swell = (t / crack_at).min(1.).powi(2) * 0.6;
            let crack = if t >= crack_at {
                hiss * (-(t - crack_at) * 70.).exp() * 1.1
            } else {
                0.
            };
            air * swell + crack
        })
        .collect();
    normalised(samples, if redline { 0.8 } else { 0.65 })
}

/// A lowered beak coming at you: a short rising brass "lance" call, two
/// notes a fifth apart, the second held. Nothing like the hit or kill sound.
fn lance_call() -> Vec<f32> {
    const RATE: u32 = 24000;
    let length = 0.42;
    let len = (RATE as f32 * length) as usize;
    let mut phase = 0_f32;
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            // Up a fifth after 90 ms, with a little rise into each note.
            let (note, start) = if t < 0.09 { (523.3, 0.) } else { (784., 0.09) };
            let bend = 1. - 0.04 * (-(t - start) * 40.).exp();
            phase += note * bend / RATE as f32;
            let a = phase * std::f32::consts::TAU;
            // A brassy tone: odd and even partials, brighter as it swells.
            let tone =
                a.sin() + 0.5 * (2. * a).sin() + 0.33 * (3. * a).sin() + 0.2 * (4. * a).sin();
            let attack = ((t - start) / 0.012).min(1.);
            let release = ((length - t) / 0.08).clamp(0., 1.);
            tone * attack * release * if t < 0.09 { 0.7 } else { 1. }
        })
        .collect();
    normalised(samples, 0.7)
}

/// Someone wants you: a room invite, a friend request or "added you". Two
/// soft glass notes a fourth apart, rising, with a slow fade: a question
/// rather than a signal, and nothing like the start bell or a hit.
fn notice_tones() -> Vec<f32> {
    const RATE: u32 = 24000;
    let len = (RATE as f32 * 0.75) as usize;
    let note = |t: f32, freq: f32| {
        if t < 0. {
            return 0.;
        }
        let attack = (t / 0.012).min(1.);
        let body = (t * freq * std::f32::consts::TAU).sin()
            + 0.3 * (t * freq * 2. * std::f32::consts::TAU).sin() * (-t * 9.).exp()
            + 0.12 * (t * freq * 3.01 * std::f32::consts::TAU).sin() * (-t * 14.).exp();
        body * attack * (-t * 6.5).exp()
    };
    let samples = (0..len)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            note(t, 987.77) * 0.8 + note(t - 0.14, 1318.51)
        })
        .collect();
    normalised(samples, 0.7)
}
fn notice_chime() -> Clip {
    SamplesBuffer::new(1, 24000, oneshot(notice_tones(), 24000))
}

/// The gap between two notice chimes, so items that arrive together are
/// each heard.
const NOTICE_GAP: f32 = 0.9;

/// Which waiting items (invites, friend requests, "added you") have had
/// their chime: each new one queues exactly one, never again while the game
/// runs. The keys never leave this struct and are never logged.
#[derive(Default)]
pub struct NoticeChimes {
    heard: std::collections::HashSet<String>,
    queued: u32,
    next_at: f32,
    newest: Option<f32>,
}
impl NoticeChimes {
    /// What is waiting at `now` (seconds). A key not seen before counts as
    /// new: it queues one chime when `chime`, and restarts the in-play
    /// chip's clock either way. The number of new items.
    pub fn note<'a>(
        &mut self,
        keys: impl IntoIterator<Item = &'a str>,
        now: f32,
        chime: bool,
    ) -> usize {
        let mut new = 0;
        for key in keys {
            if self.heard.insert(key.to_owned()) {
                new += 1;
            }
        }
        if new > 0 {
            self.newest = Some(now);
            if chime {
                self.queued += new as u32;
            }
        }
        new
    }
    /// One queued chime to play now, spaced [`NOTICE_GAP`] apart.
    pub fn due(&mut self, now: f32) -> bool {
        if self.queued == 0 || now < self.next_at {
            return false;
        }
        self.queued -= 1;
        self.next_at = now + NOTICE_GAP;
        true
    }
    /// Seconds since the newest item arrived (none yet: forever).
    pub fn age(&self, now: f32) -> f32 {
        self.newest.map_or(f32::INFINITY, |at| (now - at).max(0.))
    }
}

/// Which `speed_kill` layer a kill at `speed` gets: none below a gallop.
fn speed_kill_layer(speed: f32) -> Option<usize> {
    match peck_session::SpeedBand::of(speed) {
        peck_session::SpeedBand::Gallop => Some(0),
        peck_session::SpeedBand::Redline => Some(1),
        _ => None,
    }
}

fn pcm(bytes: &[u8], rate: u32) -> Clip {
    SamplesBuffer::new(1, rate, oneshot(samples(bytes), rate))
}
/// A clip that repeats: untouched, so the loop stays seamless.
fn pcm_loop(bytes: &[u8], rate: u32) -> Clip {
    SamplesBuffer::new(1, rate, samples(bytes))
}
macro_rules! clip {
    ($name:expr) => {
        clip!($name, 24000)
    };
    ($name:expr, $rate:expr) => {
        pcm(
            include_bytes!(concat!("../../../assets/audio/", $name, ".pcm")),
            $rate,
        )
    };
}
macro_rules! clip_loop {
    ($name:expr) => {
        pcm_loop(
            include_bytes!(concat!("../../../assets/audio/", $name, ".pcm")),
            24000,
        )
    };
}

const HOOF_PCM: &[u8] = include_bytes!("../../../assets/audio/hoof.pcm");
const LANDING_PCM: &[u8] = include_bytes!("../../../assets/audio/track-landing.pcm");

fn mounted_variants(bytes: &[u8]) -> [Clip; BREEDS] {
    const RATE: u32 = 24_000;
    let original = samples(bytes);
    // Copper Kite keeps the original. Salt Heron has less low body, and
    // Cinder Runner keeps the body and softens the higher crack of the contact.
    [(1., 1.), (0.76, 0.98), (1., 0.72)].map(|(body_gain, attack_gain)| {
        let mut body = 0.;
        let shaped = original
            .iter()
            .map(|&sample| {
                body += 0.14 * (sample - body);
                sample * attack_gain + body * (body_gain - attack_gain)
            })
            .collect();
        SamplesBuffer::new(1, RATE, oneshot(shaped, RATE))
    })
}

/// Variants recorded for every weapon's fire sound.
const FIRE_VARIANTS: usize = 5;
const FIRE_RATE: u32 = 48000;
macro_rules! fire_set {
    ($weapon:literal) => {
        [
            clip!(concat!("fire-", $weapon, "-0"), FIRE_RATE),
            clip!(concat!("fire-", $weapon, "-1"), FIRE_RATE),
            clip!(concat!("fire-", $weapon, "-2"), FIRE_RATE),
            clip!(concat!("fire-", $weapon, "-3"), FIRE_RATE),
            clip!(concat!("fire-", $weapon, "-4"), FIRE_RATE),
        ]
    };
}
/// Interface cues sit well under the match: a menu is quiet.
const UI_GAIN: f32 = 0.42;
/// Stingers sit under the frag and hit sounds.
const STING_GAIN: f32 = 0.5;
fn cue_clip(samples: Vec<f32>) -> Clip {
    SamplesBuffer::new(1, sound_cues::CUE_RATE, samples)
}
/// Which of `Sound::ui` a cue plays; `None` is the start bell.
fn ui_clip(cue: UiCue) -> Option<usize> {
    Some(match cue {
        UiCue::Focus => 0,
        UiCue::Slider => 1,
        UiCue::Toggle => 2,
        UiCue::Back => 3,
        UiCue::Confirm => 4,
        UiCue::Error => 5,
        UiCue::Start => return None,
    })
}

/// Indices into `Sound::effects`.
const BLAST: usize = 0;
const BUCK: usize = 1;
const BELL: usize = 2;

/// Draw a variant in `0..count` that differs from `last`.
fn next_variant(state: &mut u32, last: Option<usize>, count: usize) -> usize {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    let draw = (*state >> 8) as usize;
    match last {
        Some(last) if count > 1 => {
            let pick = draw % (count - 1);
            pick + usize::from(pick >= last)
        }
        _ => draw % count,
    }
}

/// Random fire variants per weapon that never repeat back to back.
struct Variants {
    state: Cell<u32>,
    last: [Cell<Option<usize>>; 6],
}
impl Variants {
    fn new() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0x9e37_79b9, |d| d.subsec_nanos());
        Self {
            state: Cell::new(seed | 1),
            last: Default::default(),
        }
    }
    fn pick(&self, weapon: usize) -> usize {
        let mut state = self.state.get();
        let pick = next_variant(&mut state, self.last[weapon].get(), FIRE_VARIANTS);
        self.state.set(state);
        self.last[weapon].set(Some(pick));
        pick
    }
}

const STEM_FILES: [&[u8]; 3] = [
    include_bytes!("../../../assets/audio/music-base.ogg"),
    include_bytes!("../../../assets/audio/music-drive.ogg"),
    include_bytes!("../../../assets/audio/music-pace.ogg"),
];
const MUSIC_RATE: u32 = 48000;

type StemDecoder = Decoder<Cursor<&'static [u8]>>;

/// Open one embedded Ogg Vorbis stem for streaming; it must be stereo at 48 kHz.
fn open_stem(bytes: &'static [u8]) -> Option<StemDecoder> {
    let decoder = Decoder::new(Cursor::new(bytes)).ok()?;
    (decoder.channels() == 2 && decoder.sample_rate() == MUSIC_RATE).then_some(decoder)
}

fn open_stems() -> Option<[StemDecoder; 3]> {
    let [a, b, c] = STEM_FILES;
    Some([open_stem(a)?, open_stem(b)?, open_stem(c)?])
}

/// The three play stems' gains, then the menu pad's.
type StemGains = Arc<[AtomicU32; 4]>;
/// Index of the menu pad in [`StemGains`].
const MENU_PAD: usize = 3;

/// The three tempo-locked stems streamed from their embedded Ogg files and mixed in
/// lockstep as one endless stereo source, with the menu pad (see `sound_cues::MenuPad`)
/// mixed in on its own gain: menus hear the pad, a match hears the stems.
///
/// Streaming keeps memory to a few decoder windows instead of minutes of decoded audio.
/// All three decoders restart together when the first one ends, so the stems stay
/// sample-aligned (separate sinks would drift by a few milliseconds). Stem gains are
/// read from `target` and smoothed per sample.
struct MusicBed {
    decoders: [StemDecoder; 3],
    pad: MenuPad,
    count: usize,
    target: StemGains,
    goal: [f32; 4],
    level: [f32; 4],
}
impl MusicBed {
    fn new(target: StemGains) -> Option<Self> {
        Some(Self {
            decoders: open_stems()?,
            pad: MenuPad::default(),
            count: 0,
            target,
            goal: [0.; 4],
            level: [0.; 4],
        })
    }
    fn pull(&mut self) -> Option<[i16; 3]> {
        let [a, b, c] = &mut self.decoders;
        Some([a.next()?, b.next()?, c.next()?])
    }
}
impl Iterator for MusicBed {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let samples = match self.pull() {
            Some(samples) => samples,
            None => {
                self.decoders = open_stems()?;
                self.pull()?
            }
        };
        if self.count % 512 == 0 {
            for (goal, target) in self.goal.iter_mut().zip(self.target.iter()) {
                *goal = f32::from_bits(target.load(Ordering::Relaxed));
            }
        }
        self.count = self.count.wrapping_add(1);
        let mut sum = 0.;
        for ((sample, level), goal) in samples.iter().zip(&mut self.level).zip(&self.goal) {
            *level += (goal - *level) * 0.0007;
            sum += *level * f32::from(*sample);
        }
        // The pad crossfades a little slower than the stems, and costs
        // nothing while it is silent.
        let pad = &mut self.level[MENU_PAD];
        *pad += (self.goal[MENU_PAD] - *pad) * 0.00004;
        let pad = if *pad > 1e-4 {
            *pad * self.pad.next().unwrap_or(0.)
        } else {
            self.pad.pass();
            0.
        };
        Some(sum / 32768. + pad)
    }
}
impl Source for MusicBed {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        MUSIC_RATE
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// Every sound is mixed on our own bus and passes through one soft clip before the device, so
/// the sum of music, ambience, crowd and effects can never exceed full scale however the
/// sliders are set (rodio's stream mixer just adds, and the device would clip hard).
#[derive(Clone)]
struct Bus {
    controller: Arc<rodio::dynamic_mixer::DynamicMixerController<f32>>,
}
impl Bus {
    fn play_raw<S: Source<Item = f32> + Send + 'static>(&self, source: S) -> Result<(), ()> {
        self.controller.add(source);
        Ok(())
    }
    fn sink(&self) -> Sink {
        let (sink, output) = Sink::new_idle();
        self.controller.add(output);
        sink
    }
}

/// Linear below `SOFT_KNEE`, then a tanh shoulder that approaches `SOFT_CEILING` and never
/// reaches it, with a matching slope at the knee so quiet playback is untouched.
const SOFT_KNEE: f32 = 0.8;
const SOFT_CEILING: f32 = 0.98;
fn soft_clip(x: f32) -> f32 {
    let magnitude = x.abs();
    if magnitude <= SOFT_KNEE {
        x
    } else {
        let room = SOFT_CEILING - SOFT_KNEE;
        (SOFT_KNEE + room * ((magnitude - SOFT_KNEE) / room).tanh()).copysign(x)
    }
}

struct SoftClip<S>(S);
impl<S: Source<Item = f32>> Iterator for SoftClip<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        self.0.next().map(soft_clip)
    }
}
impl<S: Source<Item = f32>> Source for SoftClip<S> {
    fn current_frame_len(&self) -> Option<usize> {
        self.0.current_frame_len()
    }
    fn channels(&self) -> u16 {
        self.0.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.0.sample_rate()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        self.0.total_duration()
    }
}

/// The arena ambience beds, one per `ArenaId`: stereo 48 kHz Ogg loops of about a minute.
/// They stream from the embedded bytes like the music, so only a decoder window of each
/// is ever in memory.
const VENUE_BEDS: [&[u8]; 3] = [
    include_bytes!("../../../assets/audio/ambience-coop.ogg"),
    include_bytes!("../../../assets/audio/ambience-gorge.ogg"),
    include_bytes!("../../../assets/audio/ambience-thornwatch.ogg"),
];

/// An endless stereo loop streamed from an embedded Ogg. The file is authored so its end
/// runs into its start; the decoder is simply opened again at the end.
struct OggLoop {
    bytes: &'static [u8],
    decoder: StemDecoder,
}
impl OggLoop {
    fn new(bytes: &'static [u8]) -> Option<Self> {
        Some(Self {
            bytes,
            decoder: open_stem(bytes)?,
        })
    }
}
impl Iterator for OggLoop {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let sample = match self.decoder.next() {
            Some(sample) => sample,
            None => {
                self.decoder = open_stem(self.bytes)?;
                self.decoder.next()?
            }
        };
        Some(f32::from(sample) / 32768.)
    }
}
impl Source for OggLoop {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        MUSIC_RATE
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

macro_rules! crowd_set {
    ($arena:literal, $kind:literal) => {
        [
            include_bytes!(concat!(
                "../../../assets/audio/crowd-",
                $arena,
                "-",
                $kind,
                "-0.ogg"
            )),
            include_bytes!(concat!(
                "../../../assets/audio/crowd-",
                $arena,
                "-",
                $kind,
                "-1.ogg"
            )),
            include_bytes!(concat!(
                "../../../assets/audio/crowd-",
                $arena,
                "-",
                $kind,
                "-2.ogg"
            )),
            include_bytes!(concat!(
                "../../../assets/audio/crowd-",
                $arena,
                "-",
                $kind,
                "-3.ogg"
            )),
        ]
    };
}
macro_rules! crowd_arena {
    ($arena:literal) => {
        [
            crowd_set!($arena, "cheer"),
            crowd_set!($arena, "roar"),
            crowd_set!($arena, "gasp"),
            crowd_set!($arena, "groan"),
            crowd_set!($arena, "applause"),
            crowd_set!($arena, "chant"),
        ]
    };
}
/// The crowd reaction kit by arena, then `Reaction`, then variant: mono 48 kHz Ogg one-shots,
/// decoded as they play (a minute of every reaction would otherwise sit in memory as floats).
const CROWD_KIT: [[[&[u8]; CROWD_VARIANTS]; 6]; 3] = [
    crowd_arena!("coop"),
    crowd_arena!("gorge"),
    crowd_arena!("thornwatch"),
];
const CROWD_VARIANTS: usize = 4;

/// Stereo image in game coordinates (+Z ahead at zero yaw).
fn stereo(delta: Vec3, yaw: i16, falloff: f32) -> ([f32; 2], u32) {
    let angle = f32::from(yaw) * std::f32::consts::PI / 32768.;
    let (sin, cos) = angle.sin_cos();
    let direction = delta / delta.length().max(0.8);
    let pan = 0.86 * (direction.x * cos - direction.z * sin);
    let gain = 1. / (1. + falloff * delta.length());
    let forward = direction.x * sin + direction.z * cos;
    (
        [(1. - pan).sqrt() * gain, (1. + pan).sqrt() * gain],
        (11000. + 6100. * forward.min(0.)) as u32,
    )
}

/// Keep the direction of a sound behind cover while softening its transient.
fn arena_stereo(
    map: peck_session::ArenaId,
    view: Viewpoint,
    source: Vec3,
    falloff: f32,
) -> ([f32; 2], u32) {
    let delta = source - view.position;
    let (levels, cutoff) = stereo(delta, view.yaw, falloff);
    // An explosion on the listener's side of a wall can lie on its collision plane.
    let end = source - delta.normalize_or_zero() * 0.12_f32.min(delta.length());
    if map.occluded(view.position, end) {
        (levels.map(|level| level * 0.58), cutoff.min(2600))
    } else {
        (levels, cutoff)
    }
}

fn stereo_source(
    effect: Clip,
    levels: [f32; 2],
    cutoff: u32,
    volume: f32,
    pitch: f32,
) -> impl Source<Item = f32> {
    // Speed changes the source sample rate. Above Nyquist the low-pass
    // filter can diverge, even on a muted hit. Keep the same headroom as
    // the 11 kHz cutoff on an unpitched 24 kHz clip.
    let pitched = effect.speed(pitch);
    let cutoff = cutoff.min(pitched.sample_rate() * 11 / 24);
    let source = pitched
        .low_pass(cutoff)
        .amplify(volume.clamp(0., 1.) * 0.65);
    rodio::source::ChannelVolume::new(source, levels.to_vec())
}

fn new_blasts(
    objects: &[ObjectView],
    tick: u32,
    observed: u32,
) -> impl Iterator<Item = &ObjectView> {
    objects.iter().filter(move |o| {
        o.kind == ObjectKind::Explosion
            && tick.saturating_sub(BLAST_TICKS.saturating_sub(u32::from(o.life_left))) > observed
    })
}

fn nearby_shots(
    s: &Snapshot,
    view: Viewpoint,
    observed: u32,
) -> impl Iterator<Item = &peck_session::Remote> {
    let mut shots: Vec<_> = s
        .others
        .iter()
        .filter(|r| r.id != s.id && r.last_shot > observed)
        .collect();
    shots.sort_by(|a, b| {
        a.position()
            .distance_squared(view.position)
            .total_cmp(&b.position().distance_squared(view.position))
    });
    shots.into_iter().take(3)
}

// ---------------------------------------------------------------------------------------
// The crowd. Ambience beds give each arena a constant atmosphere; the director below adds
// reactions to what happens in the match, read from the authoritative kill records and the
// match clock. Both layers sit on the "Wind / crowd" slider (times master volume); the effects
// and race-call sliders do not touch them.

/// Bed loudness at standstill, as before the crowd existed; it falls a little with ride speed.
const BED_GAIN: f32 = 0.58;
/// Reactions are mixed against the bed with this gain, times the cue's own level.
const REACTION_GAIN: f32 = 1.4;
/// The bed falls to this fraction of itself under the loudest reaction.
const DUCK_DEPTH: f32 = 0.55;
/// The bed swells by up to this fraction when the match is tense.
const TENSION_SWELL: f32 = 0.4;
/// A reaction taken over by a louder one fades out over this long.
const CROSSFADE: f32 = 0.3;
/// The final stretch of a timed match, when the crowd starts to chant.
const FINALE_TICKS: u32 = 15 * HZ;
/// Records older than this when first seen are history, not news.
const STALE_TICKS: u32 = 3 * HZ;

/// Kill records, the match clock and the standings the crowd reacts to.
pub struct CrowdFeed<'a> {
    pub kills: &'a [KillRecord],
    pub started: Option<u32>,
    /// Length in ticks of the Cup heat being ridden, which ends at that tick instead of
    /// after [`MATCH_TICKS`] from `started`.
    pub heat_ticks: Option<u32>,
    pub scores: &'a [ScoreEntry],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reaction {
    Cheer,
    Roar,
    Gasp,
    Groan,
    Applause,
    Chant,
}
impl Reaction {
    /// A reaction may only interrupt a quieter one.
    fn priority(self) -> u8 {
        match self {
            Self::Cheer => 1,
            Self::Gasp => 2,
            Self::Groan | Self::Roar => 3,
            Self::Chant => 4,
            Self::Applause => 5,
        }
    }
    /// How long the recording is heard for, in seconds.
    fn seconds(self) -> f32 {
        match self {
            Self::Cheer => 3.,
            Self::Roar => 4.8,
            Self::Gasp => 2.,
            Self::Groan => 2.4,
            Self::Applause => 8.5,
            Self::Chant => 7.5,
        }
    }
    /// The soonest the same reaction may sound again.
    fn cooldown(self) -> f32 {
        match self {
            Self::Cheer => 1.4,
            Self::Roar => 3.2,
            Self::Gasp => 2.2,
            Self::Groan => 4.,
            Self::Applause => 60.,
            Self::Chant => 20.,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Cue {
    reaction: Reaction,
    variant: usize,
    /// 0 to 1 against the loudest recording of its kind.
    level: f32,
    /// Where the action is, so the nearest stand answers it.
    focus: Option<Vec3>,
}

struct Crowd {
    rng: u32,
    last_variant: [Option<usize>; 6],
    /// Earliest time (seconds on the sound clock) each reaction may sound again.
    ready: [f32; 6],
    busy_until: f32,
    busy_priority: u8,
    primed: bool,
    seen: Option<u32>,
    /// The newest cake event heard (King of the Cake).
    cake_seen: Option<u32>,
    listener: Option<u64>,
    tick: u32,
    /// A timed match is in progress, so its end earns applause.
    armed: bool,
    finale: bool,
    close: bool,
    intensity: f32,
    duck: f32,
    duck_clock: f32,
    duck_until: f32,
    duck_depth: f32,
}
impl Crowd {
    fn new(seed: u32) -> Self {
        Self {
            rng: seed | 1,
            last_variant: Default::default(),
            ready: [0.; 6],
            busy_until: 0.,
            busy_priority: 0,
            primed: false,
            seen: None,
            cake_seen: None,
            listener: None,
            tick: 0,
            armed: false,
            finale: false,
            close: false,
            intensity: 0.,
            duck: 1.,
            duck_clock: 0.,
            duck_until: 0.,
            duck_depth: 0.,
        }
    }

    /// Forget the match (a new life, a scrub or a different rider) without any sound.
    fn forget(&mut self) {
        self.primed = false;
        self.seen = None;
        self.cake_seen = None;
        self.listener = None;
        self.finale = false;
        self.close = false;
        self.armed = false;
    }

    /// Leave the match: the atmosphere relaxes and nothing is pending.
    fn calm(&mut self) {
        self.intensity = 0.;
        self.finale = false;
        self.close = false;
    }

    fn cue(&self, reaction: Reaction, level: f32, focus: Option<Vec3>) -> Cue {
        Cue {
            reaction,
            variant: 0,
            level,
            focus,
        }
    }

    /// Consider this frame. Returns at most one reaction to start: the most important of
    /// what happened, if the crowd is free to take it.
    fn observe(
        &mut self,
        now: f32,
        s: &Snapshot,
        feed: &CrowdFeed,
        near_miss: bool,
        active: bool,
    ) -> Option<Cue> {
        let discontinuity = !self.primed || self.listener != Some(s.id) || s.tick < self.tick;
        self.listener = Some(s.id);
        self.tick = s.tick;
        let latest = feed.kills.iter().map(|r| r.seq).max();
        let mut wanted: Vec<Cue> = Vec::new();
        // King of the Cake: the stands roar when the cake is stolen.
        let cake_events = s.cake.as_ref().map_or(&[][..], |cake| &cake.events[..]);
        let newest_cake = cake_events.iter().map(|e| e.seq).max();
        if !discontinuity && active && newest_cake >= self.cake_seen {
            for e in cake_events
                .iter()
                .filter(|e| self.cake_seen.is_none_or(|seen| e.seq > seen))
                .filter(|e| e.kind == peck_session::CakeEventKind::Steal)
                .filter(|e| s.tick.saturating_sub(e.tick) <= STALE_TICKS)
            {
                let level = if e.rider == s.id { 1. } else { 0.85 };
                wanted.push(self.cue(Reaction::Roar, level, Some(e.pos)));
            }
        }
        self.cake_seen = newest_cake;
        if discontinuity {
            // Opening a match, or scrubbing into the middle of one, should be quiet.
            self.primed = true;
            self.seen = latest;
            self.finale = false;
            self.close = false;
        } else if latest < self.seen {
            // A new match restarted the sequence count.
            self.seen = latest;
        } else {
            if active {
                for r in feed
                    .kills
                    .iter()
                    .filter(|r| self.seen.is_none_or(|seen| r.seq > seen))
                {
                    if s.tick.saturating_sub(r.tick) <= STALE_TICKS {
                        wanted.extend(self.react_to(s, feed, r));
                    }
                }
            }
            self.seen = latest;
        }
        let left = match feed.heat_ticks {
            Some(length) => Some(length.saturating_sub(s.tick)),
            None => feed
                .started
                .map(|started| MATCH_TICKS.saturating_sub(s.tick.saturating_sub(started))),
        }
        .filter(|_| !s.practice);
        // A heat ends on its clock with no outcome; a match ends on either.
        let over = s.outcome.is_some() || left == Some(0);
        if over {
            if self.armed {
                self.armed = false;
                wanted.push(self.cue(Reaction::Applause, 1., None));
            }
            self.calm();
        } else if let Some(left) = left.filter(|_| active) {
            self.armed = true;
            let mut tension = 0.;
            if left > 0 && left <= FINALE_TICKS {
                tension = 1. - left as f32 / FINALE_TICKS as f32;
                if !self.finale {
                    self.finale = true;
                    wanted.push(self.cue(Reaction::Chant, 0.9, None));
                }
            } else if left > FINALE_TICKS + 5 * HZ {
                self.finale = false;
            }
            let target =
                peck_session::score_target_at(s.version, s.twists, feed.scores.len(), s.bot_level);
            let close = close_score(feed.scores, left, target);
            if close && !self.close {
                wanted.push(self.cue(Reaction::Chant, 0.8, None));
            }
            self.close = close;
            self.intensity = if close { tension.max(0.6) } else { tension };
        } else if !active {
            self.calm();
        }
        if near_miss && active {
            wanted.push(self.cue(Reaction::Gasp, 0.6, Some(s.own.pos)));
        }
        wanted.sort_by_key(|cue| std::cmp::Reverse(cue.reaction.priority()));
        wanted.into_iter().find_map(|cue| self.admit(now, cue))
    }

    /// What one record means to the crowd.
    fn react_to(&self, s: &Snapshot, feed: &CrowdFeed, r: &KillRecord) -> Option<Cue> {
        let mine = r.killer == s.id;
        let focus = if r.victim == s.id {
            Some(s.own.pos)
        } else {
            s.others
                .iter()
                .find(|o| o.id == r.victim)
                .map(|o| o.position())
        };
        if !r.is_frag() {
            let level = if r.victim == s.id { 1. } else { 0.75 };
            return Some(self.cue(Reaction::Gasp, level, focus));
        }
        if r.victim == s.id {
            return Some(self.cue(Reaction::Groan, 0.95, focus));
        }
        // A joust always brings the crowd up.
        if r.has(peck_session::kill_flags::JOUST) {
            return Some(self.cue(Reaction::Roar, if mine { 1. } else { 0.85 }, focus));
        }
        // Medals roar for the player; for everyone else only a chain of frags does.
        let earned = medals(feed.kills, r.killer).iter().any(|m| {
            m.seq == r.seq && (mine || matches!(m.medal, Medal::DoubleFrag | Medal::TripleFrag))
        });
        Some(if earned {
            self.cue(Reaction::Roar, if mine { 1. } else { 0.8 }, focus)
        } else {
            self.cue(Reaction::Cheer, if mine { 1. } else { 0.9 }, focus)
        })
    }

    /// Rate limit and variant choice. A reaction is refused while it is cooling down or a
    /// reaction of equal or higher priority is still sounding, so the crowd never piles up.
    fn admit(&mut self, now: f32, mut cue: Cue) -> Option<Cue> {
        let index = cue.reaction as usize;
        let priority = cue.reaction.priority();
        if now < self.ready[index] || (now < self.busy_until && priority <= self.busy_priority) {
            return None;
        }
        cue.variant = next_variant(&mut self.rng, self.last_variant[index], CROWD_VARIANTS);
        self.last_variant[index] = Some(cue.variant);
        let seconds = cue.reaction.seconds();
        self.ready[index] = now + cue.reaction.cooldown();
        self.busy_until = now + 0.7 * seconds;
        self.busy_priority = priority;
        self.duck_until = now + 0.6 * seconds;
        self.duck_depth = DUCK_DEPTH * cue.level;
        Some(cue)
    }

    /// The bed's gain under the current reaction: quick to drop, slow to come back.
    fn duck(&mut self, now: f32) -> f32 {
        let target = if now < self.duck_until {
            1. - self.duck_depth
        } else {
            1.
        };
        let dt = (now - self.duck_clock).clamp(0., 1.);
        self.duck_clock = now;
        let rate = if target < self.duck {
            1. / 0.08
        } else {
            1. / 0.9
        };
        self.duck += (target - self.duck) * (1. - (-rate * dt).exp());
        self.duck
    }
}

/// The top two riders are a frag apart late in the match, or within a frag or two of the
/// limit.
fn close_score(scores: &[ScoreEntry], ticks_left: u32, target: i16) -> bool {
    let mut frags: Vec<i16> = scores.iter().map(|e| e.frags).collect();
    frags.sort_unstable_by_key(|f| std::cmp::Reverse(*f));
    let [leader, second, ..] = frags[..] else {
        return false;
    };
    leader >= 3 && leader - second <= 1 && (leader + 4 >= target || ticks_left <= 60 * HZ)
}

/// The Coop's grandstand runs along the east side of the bowl; the other arenas keep only
/// scattered spectators and have no stand to lean toward.
const COOP_STAND: (Vec3, Vec3) = (Vec3::new(76., 5., -46.), Vec3::new(76., 5., 40.));

/// How loud the redline whine is (0..1) and how far it has risen (0..1):
/// from your own bird past the redline, or the nearest rival's within 35 m.
fn redline_whine(s: &Snapshot) -> (f32, f32) {
    use peck_session::{MAX_RIDE_SPEED, SpeedBand};
    let rise = |speed: f32| {
        ((speed - SpeedBand::REDLINE) / (MAX_RIDE_SPEED - SpeedBand::REDLINE)).clamp(0., 1.)
    };
    let own = s.own.speed();
    if s.own.kit.foot_ticks == 0 && SpeedBand::of(own) == SpeedBand::Redline {
        return (0.6 + 0.4 * rise(own), rise(own));
    }
    s.others
        .iter()
        .filter(|o| o.mounted)
        .map(|o| (o, f32::from(o.speed) / 7.))
        .filter(|&(_, speed)| SpeedBand::of(speed) == SpeedBand::Redline)
        .map(|(o, speed)| {
            let near = 1. - o.position().distance(s.own.pos) / 35.;
            (0.5 * near, rise(speed))
        })
        .filter(|&(level, _)| level > 0.)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .unwrap_or((0., 0.))
}

/// The two Coops share a crowd and ambience, as do each venue and its courses.
fn venue_index(map: ArenaId) -> usize {
    match map {
        ArenaId::Coop | ArenaId::CoopXl => ArenaId::Coop as usize,
        // Clover Downs borrows the savannah's open-country bank for now.
        // Polder Mill is open country too.
        ArenaId::CoopOval => ArenaId::Coop as usize,
        ArenaId::Thornwatch
        | ArenaId::Gallery
        | ArenaId::Clover
        | ArenaId::Polder
        | ArenaId::Glacier
        | ArenaId::Flyover => ArenaId::Thornwatch as usize,
        // Mirage Serpent, Quarry Run and Cinder Cone borrow the canyon's dry rock bank.
        ArenaId::RedGorge
        | ArenaId::GorgeRun
        | ArenaId::Narrows
        | ArenaId::Serpent
        | ArenaId::Quarry
        | ArenaId::Cinder
        | ArenaId::Mesa => ArenaId::RedGorge as usize,
    }
}
fn nearest_stand(map: ArenaId, from: Vec3) -> Option<Vec3> {
    if map == ArenaId::RedGorge {
        // The rodeo crowd: lean toward whichever bleacher is nearest.
        return crate::scene::stadium::rodeo_stand_centres()
            .into_iter()
            .min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
    }
    if !matches!(map, ArenaId::Coop | ArenaId::CoopXl) {
        return None;
    }
    let a = map.scale_xz(COOP_STAND.0);
    let b = map.scale_xz(COOP_STAND.1);
    let along = ((from - a).dot(b - a) / (b - a).length_squared()).clamp(0., 1.);
    Some(a + (b - a) * along)
}

/// Stereo placement of a reaction. A crowd is a wide source, so the image only leans toward
/// the stand (or, in the open arenas, toward the action) and keeps its loudness.
fn crowd_stereo(map: ArenaId, view: Viewpoint, focus: Option<Vec3>) -> ([f32; 2], u32) {
    let Some(target) = nearest_stand(map, focus.unwrap_or(view.position)).or(focus) else {
        return ([1.; 2], 11000);
    };
    let lean = if matches!(map, ArenaId::Coop | ArenaId::CoopXl) {
        0.5
    } else {
        0.3
    };
    let (levels, cutoff) = stereo(target - view.position, view.yaw, 0.);
    let leaned = levels.map(|level| 1. - lean + lean * level);
    let power = ((leaned[0] * leaned[0] + leaned[1] * leaned[1]) / 2.).sqrt();
    (leaned.map(|level| level / power), cutoff)
}

fn reaction_source(
    map: ArenaId,
    cue: &Cue,
    view: Viewpoint,
) -> Option<impl Source<Item = f32> + use<>> {
    let bytes = CROWD_KIT[venue_index(map)][cue.reaction as usize][cue.variant];
    let decoder = Decoder::new(Cursor::new(bytes)).ok()?;
    let (levels, cutoff) = crowd_stereo(map, view, cue.focus);
    Some(rodio::source::ChannelVolume::new(
        decoder.convert_samples::<f32>().low_pass(cutoff),
        levels.to_vec(),
    ))
}

/// Master volume times the "Wind / crowd" slider: the bed and every reaction scale with it.
fn crowd_ambience(cfg: &Settings) -> f32 {
    cfg.master_volume.clamp(0., 1.) * cfg.ambience.clamp(0., 1.)
}

fn bed_volume(ambience: f32, speed: f32, duck: f32, intensity: f32) -> f32 {
    ambience
        * (BED_GAIN - (speed / 30.).min(1.) * 0.19)
        * duck
        * (1. + TENSION_SWELL * intensity.clamp(0., 1.))
}

fn reaction_volume(ambience: f32, level: f32) -> f32 {
    ambience * REACTION_GAIN * level.clamp(0., 1.)
}

struct CrowdVoice {
    sink: Sink,
    level: f32,
    /// When a louder reaction took over, so this one is fading out.
    fading: Option<f32>,
}

pub struct Caption {
    pub label: &'static str,
    pub source: Vec3,
    tick: u32,
}

#[derive(Default)]
pub struct Captions {
    listener: Option<u64>,
    observed: u32,
    prior: Vec<Caption>,
    /// Rivals already captioned for the beak they have down.
    lancers: Vec<u64>,
}

impl Captions {
    /// `kills` are the match's records: an obstacle that throws a rider
    /// within earshot is captioned from them.
    pub fn update(&mut self, snapshot: Option<&Snapshot>, view: Viewpoint, kills: &[KillRecord]) {
        let Some(s) = snapshot else {
            self.listener = None;
            self.prior.clear();
            return;
        };
        if self.listener != Some(s.id) || s.tick < self.observed || s.own.spawn_tick > self.observed
        {
            self.listener = Some(s.id);
            self.observed = s.tick;
            self.prior.clear();
            self.lancers.clear();
            return;
        }
        if s.tick == self.observed {
            return;
        }
        let shots = nearby_shots(s, view, self.observed).map(|r| {
            (
                r.weapon.name(),
                r.position() + Vec3::Y * r.motion.eye_height(r.mounted),
                0.07,
            )
        });
        let blasts = new_blasts(&s.arena.objects, s.tick, self.observed).map(|b| {
            (
                "Egg blast",
                peck_session::unpack(b.xyz) + Vec3::Y * 0.12,
                0.055,
            )
        });
        let observed = self.observed;
        let struck = kills
            .iter()
            .rev()
            .take_while(move |r| r.tick > observed)
            .filter(|r| r.victim != s.id)
            .filter_map(|r| {
                use peck_session::movers::MoverKind;
                let label = match r.obstacle_kind()? {
                    MoverKind::Boulder => "Boulder strike",
                    MoverKind::Log => "Log strike",
                    MoverKind::Gate => "Gate strike",
                    MoverKind::Sail => "Sail strike",
                    MoverKind::Snowball => "Snowball strike",
                    MoverKind::WreckingBall => "Wrecking ball strike",
                    MoverKind::Ice => "Spun out on ice",
                    MoverKind::Oil => "Spun out on oil",
                };
                let victim = s.others.iter().find(|o| o.id == r.victim)?;
                Some((label, victim.position() + Vec3::Y, 0.03))
            });
        self.observed = s.tick;
        self.prior
            .retain(|cue| s.tick.saturating_sub(cue.tick) < 90);
        // The lance call, written out: once as each beak comes down at you.
        let down: Vec<_> = crate::rider_cues::joust_threats(s)
            .into_iter()
            .filter(|t| t.down)
            .collect();
        for t in down.iter().filter(|t| !self.lancers.contains(&t.id)) {
            self.prior.insert(
                0,
                Caption {
                    label: "Joust coming",
                    source: t.at,
                    tick: s.tick,
                },
            );
            self.prior.truncate(3);
        }
        self.lancers = down.iter().map(|t| t.id).collect();
        for (label, source, falloff) in shots.chain(blasts).chain(struck) {
            let (levels, _) = arena_stereo(s.arena.map, view, source, falloff);
            if levels[0].max(levels[1]) < 0.16 {
                continue;
            }
            self.prior
                .retain(|cue| cue.label != label || cue.source.distance_squared(source) > 64.);
            self.prior.insert(
                0,
                Caption {
                    label,
                    source,
                    tick: s.tick,
                },
            );
            self.prior.truncate(3);
        }
    }

    pub fn active(&self) -> &[Caption] {
        &self.prior
    }
}

fn combat_pressure(s: &Snapshot) -> f32 {
    let recent = [s.own.shot, s.own.hurt_tick, s.own.confirmed_hit]
        .into_iter()
        .chain(
            s.others
                .iter()
                .filter(|r| r.id != s.id && r.position().distance_squared(s.own.pos) < 24. * 24.)
                .map(|r| r.last_shot),
        )
        .max()
        .unwrap_or(0);
    if recent == 0 {
        return 0.;
    }
    let fade = 1. - (s.tick.saturating_sub(recent) as f32 / 150.).min(1.);
    fade * fade
}

#[derive(Default)]
struct BirdStartles {
    // Remember the end tick even if the object drops out of a snapshot.
    heard: Vec<(u32, u32)>,
}

impl BirdStartles {
    fn observe(&mut self, s: &Snapshot, previous: Option<u32>, ear: Vec3) -> Vec<Vec3> {
        if previous.is_none() {
            self.heard.clear();
        }
        self.heard.retain(|&(_, until)| until > s.tick);
        let mut sources = Vec::new();
        for bird in &s.arena.objects {
            let Some(age) = bird.spook_age(s.version) else {
                continue;
            };
            let key = (bird.id, s.tick.saturating_add(u32::from(bird.life_left)));
            if self.heard.contains(&key) {
                continue;
            }
            self.heard.push(key);
            // A direct hit may already be one tick old in its first snapshot.
            if previous.is_none_or(|prev| u32::from(age) > s.tick.saturating_sub(prev)) {
                continue;
            }
            let source = peck_session::unpack(bird.xyz) + Vec3::Y;
            let own = bird.id == s.arena.own_bird;
            let distance = source.distance_squared(ear);
            if own || distance <= 32. * 32. {
                sources.push((own, distance, source));
            }
        }
        sources.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.total_cmp(&b.1)));
        sources.into_iter().take(3).map(|(_, _, at)| at).collect()
    }
}

/// Each recall gets one contact call as the owner's mount closes the last stretch.
#[derive(Default)]
struct ReturnCall {
    heard: Option<(u64, u32, u32)>,
}

impl ReturnCall {
    fn observe(&mut self, s: &Snapshot) -> Option<Vec3> {
        if s.version < 19 || s.own.hp <= 0 || s.own.kit.foot_ticks == 0 {
            return None;
        }
        let key = (s.id, s.own.spawn_tick, s.arena.own_bird);
        if self.heard == Some(key) {
            return None;
        }
        let bird = s.arena.objects.iter().find(|o| {
            o.id == s.arena.own_bird && o.kind == ObjectKind::ReturningBird && o.life_left == 0
        })?;
        let at = peck_session::unpack(bird.xyz);
        let to_rider = s.own.pos - at;
        let velocity = Vec3::from_array(bird.velocity.map(f32::from));
        if to_rider.length_squared() > 36. * 36. || velocity.dot(to_rider.normalize_or_zero()) < 6.
        {
            return None;
        }
        self.heard = Some(key);
        Some(at + Vec3::Y * 1.7)
    }
}

/// Honks and whistles (v45): one call as each rider starts one.
#[derive(Default)]
struct Honks {
    honking: Vec<u64>,
    own: bool,
}

impl Honks {
    fn observe(&mut self, s: &Snapshot) -> Vec<(Vec3, bool)> {
        let mut heard = Vec::new();
        if s.honked && !self.own {
            heard.push((s.own.eye(), true));
        }
        self.own = s.honked;
        let now: Vec<u64> = s
            .others
            .iter()
            .filter(|o| o.motion.honking())
            .map(|o| o.id)
            .collect();
        for o in s.others.iter().filter(|o| o.motion.honking()) {
            if !self.honking.contains(&o.id) {
                heard.push((peck_session::unpack(o.xyz) + Vec3::Y * 1.8, false));
            }
        }
        self.honking = now;
        heard
    }
}

#[derive(Default)]
struct AirSounds {
    flapped: bool,
    landing: crate::gait::GroundImpact,
}
impl AirSounds {
    fn observe(&mut self, rider: &peck_session::Rider) -> (bool, f32) {
        if rider.hp <= 0 {
            *self = Self::default();
            return (false, 0.);
        }
        let flap = rider.kit.foot_ticks == 0 && rider.flapped && !self.flapped && !rider.grounded;
        self.flapped = rider.flapped;
        (flap, self.landing.observe(rider))
    }
}

fn step_contact(previous: &mut Option<usize>, planted: Option<usize>, landing: f32) -> bool {
    let last = std::mem::replace(previous, planted);
    // A landing covers the first plant, even if this frame is observed again.
    landing == 0. && planted.is_some() && planted != last
}

#[derive(Clone, Copy)]
struct Footfall {
    id: u64,
    pos: Vec3,
    speed: f32,
    breed: usize,
}
#[derive(Default)]
struct NearbySteps([Option<(u64, usize)>; 3]);
impl NearbySteps {
    fn observe(&mut self, s: &Snapshot, strides: &crate::gait::Strides) -> [Option<Footfall>; 3] {
        let previous = std::mem::take(&mut self.0);
        let mut contacts = [None; 3];
        let rivals = s
            .others
            .iter()
            .filter(|r| {
                r.id != s.id
                    && r.hp > 0
                    && r.mounted
                    && r.motion.grounded()
                    && !r.motion.crouched()
                    && r.speed > 14
                    && r.position().distance_squared(s.own.pos) < 400.
            })
            .map(|r| Footfall {
                id: r.id,
                pos: r.position(),
                speed: f32::from(r.speed) / 7.,
                breed: Appearance::unpack(r.livery).breed,
            });
        // The jockey can hear their ostrich even when two opponents are closer.
        let companion = s
            .arena
            .objects
            .iter()
            .find(|o| {
                s.own.hp > 0
                    && s.own.kit.foot_ticks > 0
                    && o.id == s.arena.own_bird
                    && o.kind.is_bird()
            })
            .map(|o| Footfall {
                id: crate::gait::loose_bird_id(o.id),
                pos: peck_session::unpack(o.xyz),
                speed: f32::from(o.velocity[0]).hypot(f32::from(o.velocity[2])),
                breed: Appearance::unpack(o.livery).breed,
            })
            .filter(|bird| {
                bird.speed > 2.
                    && bird.pos.distance_squared(s.own.pos) < 400.
                    && s.arena
                        .map
                        .trace(
                            bird.pos + Vec3::Y * 0.06,
                            Vec3::NEG_Y * 0.25,
                            peck_session::RADIUS,
                            peck_session::HEIGHT,
                        )
                        .is_some_and(|(_, n)| n.y > 0.49)
            });
        let planted = |step: Footfall| Some((step, strides.planted_side(step.id)?));
        for (i, (runner, side)) in rivals
            .filter_map(planted)
            .take(2)
            .chain(companion.and_then(planted))
            .enumerate()
        {
            self.0[i] = Some((runner.id, side));
            if previous.contains(&Some((runner.id, 1 - side))) {
                contacts[i] = Some(runner);
            }
        }
        contacts
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum AudioMode {
    Menu,
    Match,
    LanMatch,
}

/// The listener and the events observed on the same rendered frame.
pub struct AudioFrame<'a> {
    pub snapshot: Option<&'a Snapshot>,
    pub mode: AudioMode,
    pub collected: crate::pickups::Collection,
    pub strides: &'a crate::gait::Strides,
    pub view: Viewpoint,
    pub feed: CrowdFeed<'a>,
}

/// The whole mix after its soft clip, shared so that a new device stream
/// carries on where the last one stopped: the music bed, the ambience and
/// every sink keep their place and their volume across a device change.
type SharedMix = Arc<std::sync::Mutex<SoftClip<rodio::dynamic_mixer::DynamicMixer<f32>>>>;

/// Samples the device stream takes from the shared mix per lock: even, so
/// the stereo pairs stay in step.
const PULL_CHUNK: usize = 512;

/// The device stream's view of the shared mix: it takes a chunk at a time.
struct Pull {
    mix: SharedMix,
    mono: bool,
    chunk: Vec<f32>,
    at: usize,
}
impl Iterator for Pull {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at == self.chunk.len() {
            let mut mix = self.mix.lock().unwrap_or_else(|p| p.into_inner());
            self.chunk.clear();
            // An empty mix is silence, never the end: the stream outlives it.
            let mut sample = || mix.next().unwrap_or(0.);
            if self.mono {
                // Rodio 0.20 drops surplus channels. Fold each post-limiter
                // pair here so a mono device gets both sides at unity centre.
                self.chunk
                    .extend((0..PULL_CHUNK / 2).map(|_| (sample() + sample()) * 0.5));
            } else {
                self.chunk.extend((0..PULL_CHUNK).map(|_| sample()));
            }
            self.at = 0;
        }
        self.at += 1;
        Some(self.chunk[self.at - 1])
    }
}
impl Source for Pull {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        if self.mono { 1 } else { 2 }
    }
    fn sample_rate(&self) -> u32 {
        MUSIC_RATE
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// A stream to an audio output device, and whether it has reported an
/// error (the device went away, or stopped).
pub struct Output {
    _stream: Option<cpal::Stream>,
    device: String,
    failed: Arc<std::sync::atomic::AtomicBool>,
}
impl Output {
    /// A stream on the system's default output device, playing `mix`.
    fn open(mix: &SharedMix) -> Result<Self, String> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("There is no audio output device.")?;
        let name = device.name().unwrap_or_else(|_| "the audio output".into());
        let failed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let mut configs = vec![device.default_output_config().map_err(|e| e.to_string())?];
        if let Ok(supported) = device.supported_output_configs() {
            configs.extend(supported.map(|c| c.with_max_sample_rate()));
        }
        let mut last_error = String::from("No output format worked.");
        for config in configs {
            match build_stream(&device, &config, mix, &failed) {
                Ok(stream) => {
                    stream.play().map_err(|e| e.to_string())?;
                    return Ok(Self {
                        _stream: Some(stream),
                        device: name,
                        failed,
                    });
                }
                Err(e) => last_error = e.to_string(),
            }
        }
        Err(last_error)
    }
    /// A stand-in output that plays nowhere, for tests.
    #[cfg(test)]
    fn silent(device: &str) -> Self {
        Self {
            _stream: None,
            device: device.into(),
            failed: Default::default(),
        }
    }
}

/// Shared by the device callback and the offline capture.
fn output_feed(
    mix: &SharedMix,
    channels: u16,
    rate: u32,
) -> rodio::dynamic_mixer::DynamicMixer<f32> {
    let (feed_in, feed) = rodio::dynamic_mixer::mixer::<f32>(channels, rate);
    feed_in.add(Pull {
        mix: mix.clone(),
        mono: channels == 1,
        chunk: Vec::with_capacity(PULL_CHUNK),
        at: 0,
    });
    feed
}

/// A device stream in the device's own format, fed from `mix` through a
/// rodio mixer that converts the rate and channels.
fn build_stream(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    mix: &SharedMix,
    failed: &Arc<std::sync::atomic::AtomicBool>,
) -> Result<cpal::Stream, cpal::BuildStreamError> {
    use cpal::{FromSample, SampleFormat, SizedSample, traits::DeviceTrait};
    fn typed<T: SizedSample + FromSample<f32> + Send + 'static>(
        device: &cpal::Device,
        config: &cpal::StreamConfig,
        mut feed: rodio::dynamic_mixer::DynamicMixer<f32>,
        failed: Arc<std::sync::atomic::AtomicBool>,
    ) -> Result<cpal::Stream, cpal::BuildStreamError> {
        device.build_output_stream::<T, _, _>(
            config,
            move |data: &mut [T], _| {
                for d in data {
                    *d = T::from_sample(feed.next().unwrap_or(0.));
                }
            },
            move |error| {
                if !failed.swap(true, Ordering::Relaxed) {
                    crate::crash::keep(&format!("audio: the output stream stopped ({error})"));
                }
            },
            None,
        )
    }
    let feed = output_feed(mix, config.channels(), config.sample_rate().0);
    let stream_config = config.config();
    let failed = failed.clone();
    match config.sample_format() {
        SampleFormat::F32 => typed::<f32>(device, &stream_config, feed, failed),
        SampleFormat::F64 => typed::<f64>(device, &stream_config, feed, failed),
        SampleFormat::I8 => typed::<i8>(device, &stream_config, feed, failed),
        SampleFormat::I16 => typed::<i16>(device, &stream_config, feed, failed),
        SampleFormat::I32 => typed::<i32>(device, &stream_config, feed, failed),
        SampleFormat::U8 => typed::<u8>(device, &stream_config, feed, failed),
        SampleFormat::U16 => typed::<u16>(device, &stream_config, feed, failed),
        SampleFormat::U32 => typed::<u32>(device, &stream_config, feed, failed),
        _ => Err(cpal::BuildStreamError::StreamConfigNotSupported),
    }
}

/// The levels a device change must not touch: the stem gains, then each
/// sink's volume and whether it is paused.
#[cfg(test)]
#[derive(Debug, PartialEq)]
struct Levels {
    stems: [f32; 4],
    sinks: Vec<(f32, bool)>,
}

pub struct Sound {
    output: Option<Output>,
    mix: SharedMix,
    bus: Bus,
    fire: [[Clip; FIRE_VARIANTS]; 6],
    variants: Variants,
    effects: [Clip; 3],
    /// The interface cues, by [`ui_clip`], and when each last sounded.
    ui: [Clip; 6],
    /// Lead taken, lead lost, last frag, final minute; then won and lost.
    stings: [Clip; 6],
    moments: Moments,
    contact: Clip,
    unseat: Clip,
    rack: Clip,
    pouch: Clip,
    elimination: Clip,
    /// The Gallop Gallery's target hit (see `target_ding`).
    target: Clip,
    /// An invite or a friend request came in (see `notice_tones`).
    notice: Clip,
    /// A rockfall broken (see `rock_smash`).
    smash: Clip,
    /// A swinging log or a sail (see `timber_creak`) and the quarry's gate.
    creak: Clip,
    clang: Clip,
    /// Over a kill at a gallop, and at the redline (see `speed_snap`).
    speed_kill: [Clip; 2],
    /// A lowered beak coming at you (see `lance_call`), and whose was heard.
    lance: Clip,
    lance_heard: Option<u64>,
    impact: Clip,
    flap: Clip,
    bird_call: Clip,
    return_call: ReturnCall,
    honks: Honks,
    hoof: [Clip; BREEDS],
    /// Laid over a footfall on ground that is not firm.
    ground: [Clip; 4],
    landing: [Clip; BREEDS],
    boot: Clip,
    spring: Clip,
    spring_rising: bool,
    bird_startles: BirdStartles,
    /// The Bag of Seed's blast and pour (v70), and whether the own beak was
    /// being filled when last heard.
    seed_blast: Clip,
    /// The Zap Cannon (v71): its crackle, its bang, its last sputter, the
    /// clatter of one thrown away, and the whine rising with its heat.
    zap_crackle: Clip,
    zap_bang: Clip,
    zap_sputter: Clip,
    zap_clatter: Clip,
    zap_whine: Sink,
    zap_whine_level: f32,
    /// The Golden Goose (v71): the parachute and landing, the eggs, the
    /// chicks and their pops, and the landing's fanfare.
    goose: GooseClips,
    /// Each golden egg's ticks left falling as last heard.
    goose_eggs: Vec<(u32, u8)>,
    /// Each laying's last tick and popped chicks as last heard.
    goose_broods: Vec<(u32, u32, u16)>,
    seed_pour: Clip,
    seed_refilling: bool,
    motion: AirSounds,
    listener: Option<u64>,
    nearby_steps: NearbySteps,
    venues: [Sink; 3],
    active_venue: Option<usize>,
    crowd: Crowd,
    crowd_voices: Vec<CrowdVoice>,
    clock: Instant,
    voice: [Clip; 4],
    _bed: Sink,
    stem_gains: StemGains,
    wind: Sink,
    /// The slipstream (v58): a higher rush of air while you ride a wake,
    /// eased in and out.
    draft: Sink,
    draft_level: f32,
    draft_seen: f32,
    /// The redline whine (v47): your own bird's, or the nearest rival's.
    whine: Sink,
    /// Your own steady Laser Eyes (v69): a hum that swells with speed.
    beam: Sink,
    beam_level: f32,
    /// When the beam last bit, in seconds on this clock.
    beam_bit: std::cell::Cell<f32>,
    slide: Sink,
    observed: u32,
    foot: u16,
    hp: i16,
    planted_side: Option<usize>,
    previous_zap: u16,
    /// The last joust heard, by feed sequence.
    heard_joust: u32,
    /// Bunting lines heard going up, and lines already warned of.
    strung: Vec<u32>,
    warned: Vec<u32>,
    /// Breakaway (v52): the siren and boom, and the objects already heard.
    siren: Clip,
    boom: Clip,
    heard: Vec<u32>,
    egg_beat: u16,
    gadget: u8,
}
impl Sound {
    /// Sound on the default output device, or `None` if there is none.
    pub fn open() -> Option<Self> {
        let mut sound = Self::detached()?;
        match Output::open(&sound.mix) {
            Ok(output) => sound.output = Some(output),
            Err(error) => {
                crate::diag!("audio: no output ({error})");
                return None;
            }
        }
        Some(sound)
    }
    /// The device the sound plays on.
    pub fn device(&self) -> &str {
        self.output.as_ref().map_or("", |o| o.device.as_str())
    }
    /// The device stream reported an error: the device went away or stopped.
    pub fn failed(&self) -> bool {
        self.output
            .as_ref()
            .is_none_or(|o| o.failed.load(Ordering::Relaxed))
    }
    /// Close the device stream and open one on the default device, with the
    /// mix carrying on where it was. The device it opened, or why not.
    pub fn reattach(&mut self) -> Result<String, String> {
        self.swap_output(Output::open)
    }
    #[cfg(test)]
    fn levels(&self) -> Levels {
        Levels {
            stems: std::array::from_fn(|i| {
                f32::from_bits(self.stem_gains[i].load(Ordering::Relaxed))
            }),
            sinks: [
                &self._bed,
                &self.wind,
                &self.draft,
                &self.whine,
                &self.beam,
                &self.slide,
            ]
            .into_iter()
            .chain(&self.venues)
            .map(|s| (s.volume(), s.is_paused()))
            .collect(),
        }
    }
    fn swap_output(
        &mut self,
        open: impl FnOnce(&SharedMix) -> Result<Output, String>,
    ) -> Result<String, String> {
        // The old stream stops pulling before the new one starts.
        drop(self.output.take());
        let output = open(&self.mix)?;
        let device = output.device.clone();
        self.output = Some(output);
        Ok(device)
    }
    /// Every sound and sink, mixed and ready, but on no device yet.
    fn detached() -> Option<Self> {
        let (controller, mixed) = rodio::dynamic_mixer::mixer::<f32>(2, MUSIC_RATE);
        let mix: SharedMix = Arc::new(std::sync::Mutex::new(SoftClip(mixed)));
        let bus = Bus { controller };
        let stem_gains: StemGains = Arc::new([const { AtomicU32::new(0) }; 4]);
        let bed = bus.sink();
        bed.append(MusicBed::new(stem_gains.clone())?);
        let wind = bus.sink();
        wind.set_volume(0.);
        wind.append(clip_loop!("wind").repeat_infinite());
        let draft = bus.sink();
        draft.set_volume(0.);
        draft.set_speed(1.55);
        draft.append(clip_loop!("wind").repeat_infinite());
        let whine = bus.sink();
        whine.set_volume(0.);
        whine.append(
            rodio::source::SineWave::new(880.)
                .mix(rodio::source::SineWave::new(1318.5).amplify(0.35))
                .amplify(0.6),
        );
        let beam = bus.sink();
        beam.set_volume(0.);
        beam.append(
            rodio::source::SineWave::new(196.)
                .mix(rodio::source::SineWave::new(293.).amplify(0.6))
                .mix(rodio::source::SineWave::new(591.).amplify(0.28))
                .mix(rodio::source::SineWave::new(1187.).amplify(0.12))
                .amplify(0.4),
        );
        let zap_whine = bus.sink();
        zap_whine.set_volume(0.);
        zap_whine.append(
            rodio::source::SineWave::new(440.)
                .mix(rodio::source::SineWave::new(887.).amplify(0.4))
                .mix(rodio::source::SineWave::new(1331.).amplify(0.18))
                .amplify(0.5),
        );
        let slide = bus.sink();
        slide.pause();
        slide.set_volume(0.);
        slide.append(clip_loop!("belly-slide").repeat_infinite());
        let mut venues = Vec::new();
        for bytes in VENUE_BEDS {
            let sink = bus.sink();
            sink.pause();
            sink.append(OggLoop::new(bytes)?);
            venues.push(sink);
        }
        Some(Self {
            output: None,
            mix,
            bus,
            _bed: bed,
            stem_gains,
            wind,
            draft,
            draft_level: 0.,
            draft_seen: 0.,
            whine,
            beam,
            beam_level: 0.,
            beam_bit: std::cell::Cell::new(f32::MIN),
            slide,
            fire: [
                fire_set!("laser"),
                fire_set!("egg"),
                fire_set!("seed"),
                fire_set!("zap"),
                fire_set!("peck"),
                fire_set!("sling"),
            ],
            variants: Variants::new(),
            effects: [clip!("blast"), clip!("buck"), clip!("bell")],
            ui: [
                sound_cues::ui_focus(),
                sound_cues::ui_slider(),
                sound_cues::ui_toggle(),
                sound_cues::ui_back(),
                sound_cues::ui_confirm(),
                sound_cues::ui_error(),
            ]
            .map(cue_clip),
            stings: [
                sound_cues::sting_lead(),
                sound_cues::sting_lead_lost(),
                sound_cues::sting_last_frag(),
                sound_cues::sting_final_minute(),
                sound_cues::sting_win(),
                sound_cues::sting_lose(),
            ]
            .map(cue_clip),
            moments: Moments::default(),
            contact: clip!("contact"),
            unseat: clip!("unseat"),
            rack: clip!("pickup-rack"),
            pouch: clip!("pickup-pouch"),
            elimination: clip!("elimination"),
            target: target_ding(),
            notice: notice_chime(),
            smash: rock_smash(),
            creak: timber_creak(),
            clang: steel_clang(),
            speed_kill: [false, true]
                .map(|redline| SamplesBuffer::new(1, 24000, oneshot(speed_snap(redline), 24000))),
            lance: SamplesBuffer::new(1, 24000, oneshot(lance_call(), 24000)),
            lance_heard: None,
            impact: clip!("saddle-impact"),
            flap: clip!("wingbeat"),
            bird_call: clip!("return-call"),
            return_call: ReturnCall::default(),
            honks: Honks::default(),
            hoof: mounted_variants(HOOF_PCM),
            ground: ground_steps(),
            landing: mounted_variants(LANDING_PCM),
            boot: clip!("jockey-step"),
            spring: clip!("return-spring"),
            spring_rising: false,
            bird_startles: BirdStartles::default(),
            seed_blast: SamplesBuffer::new(1, 24000, oneshot(seed_pfoomp(), 24000)),
            zap_crackle: SamplesBuffer::new(1, 24000, oneshot(zap_crackle(), 24000)),
            zap_bang: SamplesBuffer::new(1, 24000, oneshot(zap_bang(), 24000)),
            zap_sputter: SamplesBuffer::new(1, 24000, oneshot(zap_sputter(), 24000)),
            zap_clatter: SamplesBuffer::new(1, 24000, oneshot(zap_clatter(), 24000)),
            zap_whine,
            zap_whine_level: 0.,
            goose: GooseClips::new(),
            goose_eggs: Vec::new(),
            goose_broods: Vec::new(),
            seed_pour: SamplesBuffer::new(1, 24000, oneshot(seed_glug(), 24000)),
            seed_refilling: false,
            motion: AirSounds::default(),
            listener: None,
            nearby_steps: NearbySteps::default(),
            venues: venues.try_into().ok()?,
            active_venue: None,
            crowd: Crowd::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0x2545_f491, |d| d.subsec_nanos()),
            ),
            crowd_voices: Vec::new(),
            clock: Instant::now(),
            voice: [
                clip!("start"),
                clip!("respawn"),
                clip!("finish"),
                clip!("power"),
            ],
            observed: 0,
            foot: 0,
            hp: 100,
            planted_side: None,
            previous_zap: 0,
            heard_joust: 0,
            strung: Vec::new(),
            warned: Vec::new(),
            siren: siren(),
            boom: emp_boom(),
            heard: Vec::new(),
            egg_beat: 0,
            gadget: 0,
        })
    }
    /// The Golden Goose (v71): the parachute fluttering down, the bonk and
    /// fanfare as the egg lands, and a laying's plops, cracks, peeps, pews
    /// and pops where each happens.
    fn golden_goose(&mut self, s: &Snapshot, view: Viewpoint, effects: f32, quiet: bool) {
        use crate::scene::combat_fx::golden_goose::{Cue, cues, targets};
        use peck_session::{Brood, GoldenEggView};
        let eggs: Vec<GoldenEggView> = s
            .arena
            .objects
            .iter()
            .filter_map(GoldenEggView::from_object)
            .collect();
        for egg in &eggs {
            let was = self.goose_eggs.iter().find(|e| e.0 == egg.id).map(|e| e.1);
            if quiet || egg.carrier.is_some() {
                continue;
            }
            let (levels, cutoff) = arena_stereo(s.arena.map, view, egg.pos, 0.01);
            match was {
                // A flutter every half second or so on the way down.
                Some(w) if egg.falling > 0 && w / 30 != egg.falling / 30 => {
                    self.in_world(&self.goose.flutter, levels, cutoff, effects * 0.5, 1.);
                }
                Some(w) if w > 0 && egg.falling == 0 => {
                    self.in_world(&self.goose.bonk, levels, cutoff, effects * 0.8, 1.);
                    self.effect(&self.goose.fanfare, effects * 0.6, 1.);
                }
                _ => {}
            }
        }
        self.goose_eggs = eggs.iter().map(|e| (e.id, e.falling)).collect();
        let mut heard = Vec::new();
        for o in &s.arena.objects {
            let Some(brood) = Brood::from_objects(o, &s.arena.objects, s.tick, s.version) else {
                continue;
            };
            let last = self.goose_broods.iter().find(|b| b.0 == o.id).copied();
            heard.push((o.id, s.tick, brood.popped));
            let Some((_, from, was)) = last.filter(|l| !quiet && l.1 < s.tick) else {
                continue;
            };
            let riders = targets(s, &brood);
            // A swarm of chicks shoots many times a second: a couple of pews
            // a frame is plenty.
            let mut pews = 0;
            for (cue, at) in cues(
                &brood,
                s.arena.map,
                &s.arena.sign_damage,
                from,
                s.tick,
                was,
                &riders,
            ) {
                if at.distance(s.own.pos) > 70. {
                    continue;
                }
                let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.03);
                let wobble = 0.94 + 0.12 * ((at.x * 7.3 + at.z * 3.1).sin() * 0.5 + 0.5);
                let (clip, volume) = match cue {
                    Cue::Plop => (&self.goose.plop, 0.55),
                    Cue::Crack => (&self.goose.crack, 0.5),
                    Cue::Peep => (&self.goose.peep, 0.35),
                    Cue::Pop => (&self.goose.pop, 0.6),
                    Cue::Pew => {
                        pews += 1;
                        if pews > 2 {
                            continue;
                        }
                        (&self.goose.pew, 0.25)
                    }
                };
                self.in_world(clip, levels, cutoff, effects * volume, wobble);
            }
        }
        self.goose_broods = heard;
    }
    fn effect(&self, clip: &Clip, volume: f32, speed: f32) {
        let _ = self.bus.play_raw(
            clip.clone()
                .speed(speed)
                .amplify(volume.clamp(0., 1.) * 0.65),
        );
    }
    fn in_world(&self, effect: &Clip, levels: [f32; 2], cutoff: u32, volume: f32, pitch: f32) {
        let _ = self
            .bus
            .play_raw(stereo_source(effect.clone(), levels, cutoff, volume, pitch));
    }
    pub fn call(&self, index: usize, volume: f32) {
        let _ = self
            .bus
            .play_raw(self.voice[index].clone().amplify(volume.clamp(0., 1.)));
    }
    /// A menu action's cue. Only [`UiCue::Start`] is the start bell.
    pub fn ui(&self, cue: UiCue, volume: f32) {
        match ui_clip(cue) {
            None => self.effect(&self.effects[BELL], volume, 1.),
            Some(i) => {
                let _ = self
                    .bus
                    .play_raw(self.ui[i].clone().amplify(volume.clamp(0., 1.) * UI_GAIN));
            }
        }
    }
    /// A course gate passed: the bell, as before (a match cue, not a menu one).
    pub fn gate(&self, volume: f32) {
        self.effect(&self.effects[BELL], volume, 1.);
    }
    /// The Results sting, won or lost, after the finish call.
    pub fn result_sting(&self, won: bool, volume: f32) {
        self.sting(if won { 4 } else { 5 }, volume, 1.5);
    }
    fn sting(&self, index: usize, volume: f32, after: f32) {
        let _ = self.bus.play_raw(
            self.stings[index]
                .clone()
                .amplify(volume.clamp(0., 1.) * STING_GAIN)
                .delay(std::time::Duration::from_secs_f32(after)),
        );
    }
    /// Menus without an arena loaded yet: the menu bed, nothing else.
    pub fn idle(&mut self, cfg: &Settings) {
        self.set_music(cfg, false, 0., 0.);
    }
    fn set_music(&self, cfg: &Settings, active: bool, speed: f32, pressure: f32) {
        let music = cfg.master_volume.clamp(0., 1.) * cfg.music.clamp(0., 1.);
        let mix = sound_cues::music_mix(music, active, speed, pressure);
        for (stem, gain) in mix.stems.into_iter().enumerate() {
            self.set_stem(stem, gain);
        }
        self.set_stem(MENU_PAD, mix.menu);
    }
    /// A target hit on a practice course: a tock and a bright ping, its own
    /// sound rather than the start bell.
    pub fn hit_bell(&self, volume: f32) {
        self.effect(&self.target, volume * 0.8, 1.);
    }
    /// An invite, friend request or "added you" came in.
    pub fn notice_chime(&self, volume: f32) {
        self.effect(&self.notice, volume * 0.85, 1.);
    }
    /// A rockfall broken on a practice course.
    pub fn rock_smash(&self, volume: f32) {
        self.effect(&self.smash, volume, 1.);
    }
    pub fn grid_signal(&self, volume: f32) {
        self.effect(&self.effects[BELL], volume, 0.76);
    }
    /// A random recording of the weapon's fire sound, never the same twice running.
    fn fire_clip(&self, weapon: Weapon) -> &Clip {
        let weapon = weapon as usize;
        &self.fire[weapon][self.variants.pick(weapon)]
    }
    fn set_stem(&self, stem: usize, gain: f32) {
        self.stem_gains[stem].store(gain.max(0.).to_bits(), Ordering::Relaxed);
    }
    pub fn fire(&self, weapon: Weapon, laser_power: f32, volume: f32) {
        self.effect(self.fire_clip(weapon), volume, 1. + laser_power * 0.17);
    }
    /// One bite of the steady beam at `speed`. Only the first of a burst has
    /// an attack; the hum carries the rest.
    pub fn beam_bite(&self, speed: f32, volume: f32) {
        let now = self.clock.elapsed().as_secs_f32();
        if now - self.beam_bit.replace(now) > 0.25 {
            let strength = peck_session::beam_strength(speed);
            self.effect(
                self.fire_clip(Weapon::Laser),
                volume * (0.15 + 0.85 * strength),
                1.17,
            );
        }
    }
    pub fn suspend(&mut self) {
        for stem in 0..4 {
            self.set_stem(stem, 0.);
        }
        self.moments.forget();
        self.wind.set_volume(0.);
        self.whine.set_volume(0.);
        self.beam_level = 0.;
        self.beam.set_volume(0.);
        self.zap_whine_level = 0.;
        self.zap_whine.set_volume(0.);
        if let Some(venue) = self.active_venue.take() {
            self.venues[venue].pause();
        }
        self.crowd_voices.clear();
        self.crowd.calm();
        self.rebase();
    }

    pub fn rebase(&mut self) {
        self.slide.pause();
        self.slide.set_volume(0.);
        self.observed = 0;
        self.listener = None;
        self.planted_side = None;
        self.crowd.forget();
    }

    /// Start a reaction, taking over from any that is still sounding.
    fn start_reaction(&mut self, cue: Cue, map: ArenaId, view: Viewpoint, ambience: f32, now: f32) {
        let Some(source) = reaction_source(map, &cue, view) else {
            return;
        };
        let sink = self.bus.sink();
        for voice in &mut self.crowd_voices {
            voice.fading.get_or_insert(now);
        }
        sink.set_volume(reaction_volume(ambience, cue.level));
        sink.append(source);
        self.crowd_voices.push(CrowdVoice {
            sink,
            level: cue.level,
            fading: None,
        });
        let excess = self.crowd_voices.len().saturating_sub(3);
        self.crowd_voices.drain(..excess);
    }

    /// Follow the sliders and retire finished or faded reactions.
    fn tend_crowd(&mut self, ambience: f32, now: f32) {
        self.crowd_voices.retain(|voice| {
            let fade = voice
                .fading
                .map_or(1., |from| 1. - (now - from) / CROSSFADE);
            if fade <= 0. || voice.sink.empty() {
                voice.sink.stop();
                return false;
            }
            voice
                .sink
                .set_volume(reaction_volume(ambience, voice.level) * fade);
            true
        });
    }

    pub fn update(&mut self, cfg: &Settings, frame: AudioFrame<'_>) {
        self.update_at(cfg, frame, self.clock.elapsed().as_secs_f32());
    }

    fn update_at(&mut self, cfg: &Settings, frame: AudioFrame<'_>, now: f32) {
        let AudioFrame {
            snapshot: s,
            mode,
            collected,
            strides,
            view,
            feed,
        } = frame;
        let active = mode != AudioMode::Menu;
        let frame = s;
        let effects = cfg.effects_volume();
        let race_calls = cfg.race_calls_volume();
        let ambience = crowd_ambience(cfg);
        let speed = s.map_or(0., |f| f.own.speed());
        // The speed layer is tempo-locked to the other stems, so it follows ride speed by
        // volume alone; changing its playback speed would detune it and drift it off the beat.
        self.set_music(cfg, active, speed, s.map_or(0., combat_pressure));
        // The wind bed is a short noise loop, so it still speeds up with the rider.
        self.wind
            .set_speed(0.79 + speed.min(peck_session::MAX_RIDE_SPEED) * 0.021);
        self.wind.set_volume(
            ambience
                * if active {
                    0.06 + (speed / peck_session::MAX_RIDE_SPEED).min(1.) * 0.72
                } else {
                    0.035
                },
        );
        // The slipstream: a higher rush of air swells while you ride a wake.
        let drafting = s
            .filter(|_| active)
            .is_some_and(crate::rider_cues::drafting);
        let dt = (now - self.draft_seen).clamp(0., 0.1);
        self.draft_seen = now;
        let goal = if drafting { 1. } else { 0. };
        self.draft_level += (goal - self.draft_level) * (1. - (-dt * 5.).exp());
        self.draft.set_speed(1.45 + 0.25 * self.draft_level);
        self.draft.set_volume(effects * 0.5 * self.draft_level);
        let burning = s.filter(|s| {
            active
                && crate::steady_beam(s)
                && s.own.kit.last_weapon == Weapon::Laser
                && s.own.shot > 0
                && s.tick.saturating_sub(s.own.shot) <= 8
        });
        let strength = burning.map_or(0., |s| peck_session::beam_strength(s.own.speed()));
        let goal = burning.map_or(0., |_| 0.06 + 0.34 * strength);
        self.beam_level += (goal - self.beam_level) * (1. - (-dt * 18.).exp());
        if burning.is_some() {
            self.beam.set_speed(0.85 + 0.4 * strength);
        }
        self.beam.set_volume(effects * self.beam_level);
        // The Zap Cannon (v71) whines higher and louder as it heats.
        let zap_heat = s
            .filter(|_| active)
            .and_then(|s| {
                peck_session::ZapGauge::of(s.version, s.own.kit.handheld(), s.own.kit.charge)
            })
            .map_or(0., |g| g.heat());
        self.zap_whine_level += (zap_heat - self.zap_whine_level) * (1. - (-dt * 10.).exp());
        self.zap_whine.set_speed(0.55 + 1.6 * self.zap_whine_level);
        self.zap_whine.set_volume(
            effects * 0.16 * self.zap_whine_level.sqrt() * f32::from(self.zap_whine_level > 0.02),
        );
        // The redline whine rises with speed past the redline: your own, or
        // a rival's close by.
        let (whine, pitch) = s.filter(|_| active).map_or((0., 0.), redline_whine);
        self.whine.set_speed(0.85 + 0.55 * pitch);
        self.whine.set_volume(effects * 0.11 * whine);
        let venue = s.filter(|_| active).map(|s| venue_index(s.arena.map));
        if self.active_venue != venue {
            if let Some(i) = self.active_venue {
                self.venues[i].pause();
            }
            if let Some(i) = venue {
                self.venues[i].play();
            }
            self.active_venue = venue;
        }
        let duck = self.crowd.duck(now);
        if let Some(i) = venue {
            self.venues[i].set_volume(bed_volume(ambience, speed, duck, self.crowd.intensity));
        }
        self.tend_crowd(ambience, now);
        let Some(s) = s.filter(|_| active) else {
            // The final whistle can arrive on the frame the results page opens.
            let map = frame.map_or(ArenaId::Coop, |f| f.arena.map);
            let finished = frame.is_some_and(|f| f.outcome.is_some());
            match frame {
                Some(f) => {
                    if let Some(cue) = self.crowd.observe(now, f, &feed, false, false) {
                        self.start_reaction(cue, map, view, ambience, now);
                    }
                }
                None => {
                    self.crowd.forget();
                    self.crowd.calm();
                }
            }
            if !finished {
                self.crowd_voices.clear();
            }
            // Pause or Results: the next match frame is taken in quietly.
            self.moments.forget();
            self.observed = 0;
            self.slide.pause();
            self.slide.set_volume(0.);
            self.planted_side = None;
            return;
        };
        if collected.respawn {
            self.call(1, race_calls);
        }
        if collected.remounted {
            let _ = self
                .bus
                .play_raw(self.impact.clone().speed(1.16).amplify(effects * 0.46));
        }
        // A lowered beak coming at you: the lance call, once per rider's run.
        let threat = crate::rider_cues::joust_threats(s)
            .into_iter()
            .find(|t| t.down);
        if let Some(t) = &threat
            && self.lance_heard != Some(t.id)
        {
            // Pan the warning with the camera, keeping its gain independent
            // of distance and cover even at the edge of warning range.
            let (levels, _) = stereo((t.at - view.position).with_y(0.), view.yaw, 0.);
            let _ = self.bus.play_raw(rodio::source::ChannelVolume::new(
                self.lance.clone().amplify(effects * 0.55),
                levels.to_vec(),
            ));
        }
        self.lance_heard = threat.map(|t| t.id);
        if let Some((_, _, new)) = collected.weapon {
            let _ = self.bus.play_raw(
                self.rack
                    .clone()
                    .speed(if new { 1. } else { 1.23 })
                    .amplify(effects * 0.74),
            );
        }
        if collected.health > 0 {
            let _ = self
                .bus
                .play_raw(self.pouch.clone().amplify(effects * 0.78));
        }
        let discontinuity =
            s.tick < self.observed || self.observed == 0 || self.listener != Some(s.id);
        // Score credit can arrive in the first packet of a new life. Check
        // the event clock before rebasing the local movement and sound state.
        let fresh = |tick, duration| {
            !discontinuity
                && tick > self.observed
                && s.tick.checked_sub(tick).is_some_and(|age| age < duration)
        };
        if s.last_frag.tick >= s.last_unseat && fresh(s.last_frag.tick, 75) {
            let _ = self
                .bus
                .play_raw(self.elimination.clone().amplify(effects * 0.72));
            // Speed kills: a kill at a gallop or faster cracks like a whip.
            if let Some(snap) = speed_kill_layer(s.own.speed()) {
                let _ = self
                    .bus
                    .play_raw(self.speed_kill[snap].clone().amplify(effects * 0.6));
            }
        } else if fresh(s.last_unseat, 54) {
            let _ = self
                .bus
                .play_raw(self.unseat.clone().amplify(effects * 0.65));
        } else if fresh(s.own.confirmed_hit, 13) {
            let _ = self
                .bus
                .play_raw(self.contact.clone().amplify(effects * 0.60));
        }
        // Bunting (v49): a snap as a line goes up, and a flutter the first
        // time you come within 30 m of it.
        let lines: Vec<(u32, Vec3)> = s
            .arena
            .objects
            .iter()
            .filter(|o| o.kind == peck_session::ObjectKind::Bunting)
            .map(|o| {
                (
                    o.id,
                    peck_session::unpack(o.xyz) + Vec3::Y * peck_session::ROPE_HEIGHT,
                )
            })
            .collect();
        self.strung.retain(|id| lines.iter().any(|l| l.0 == *id));
        self.warned.retain(|id| lines.iter().any(|l| l.0 == *id));
        for &(id, at) in &lines {
            let distance = at.distance(s.own.pos);
            if !self.strung.contains(&id) {
                self.strung.push(id);
                if !discontinuity && distance < 45. {
                    let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.05);
                    self.in_world(&self.rack, levels, cutoff, effects * 0.8, 0.7);
                }
            }
            if distance < 30. && !self.warned.contains(&id) {
                self.warned.push(id);
                if !discontinuity {
                    let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.03);
                    self.in_world(&self.flap, levels, cutoff, effects * 0.9, 1.45);
                    self.in_world(&self.flap, levels, cutoff, effects * 0.7, 1.7);
                }
            }
        }
        // Breakaway (v52): the siren, the blast, crates landing, the lasso
        // and hook, and the hot egg ticking faster on your saddle.
        let live: Vec<u32> = s.arena.objects.iter().map(|o| o.id).collect();
        self.heard.retain(|id| live.contains(id));
        for o in &s.arena.objects {
            use peck_session::ObjectKind as K;
            if !matches!(
                o.kind,
                K::EmpWarning | K::EmpBlast | K::Lasso | K::Hook | K::Crate | K::ZapWreck
            ) {
                continue;
            }
            let at = peck_session::unpack(o.xyz);
            let thrown = o.kind == K::ZapWreck
                && peck_session::ZapWreck::from_yaw(o.yaw).0 == peck_session::ZapWreck::Thrown;
            let landed = if thrown {
                crate::scene::combat_fx::zap_cannon::toss(o) >= 1.
            } else {
                o.kind != K::Crate
                    || s.arena
                        .map
                        .trace(at + Vec3::Y * 0.2, Vec3::NEG_Y * 1.2, 0., 0.)
                        .is_some()
            };
            if self.heard.contains(&o.id) || !landed {
                continue;
            }
            self.heard.push(o.id);
            if discontinuity {
                continue;
            }
            let distance = at.distance(s.own.pos);
            let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.02);
            match o.kind {
                K::EmpWarning if distance < 90. => {
                    let near = 1. - (distance / 90.).min(1.);
                    self.in_world(
                        &self.siren,
                        levels,
                        cutoff,
                        effects * (0.35 + 0.65 * near),
                        1.,
                    );
                }
                K::EmpBlast if distance < 120. => {
                    let near = 1. - (distance / 120.).min(1.);
                    self.in_world(&self.boom, levels, cutoff, effects * (0.4 + 0.6 * near), 1.);
                    self.in_world(&self.effects[BLAST], levels, cutoff, effects * near, 0.6);
                }
                K::Lasso | K::Hook if distance < 50. => {
                    self.in_world(&self.flap, levels, cutoff, effects * 0.8, 1.9);
                    self.in_world(&self.rack, levels, cutoff, effects * 0.6, 1.3);
                }
                K::Crate if distance < 140. => {
                    self.in_world(&self.landing[0], levels, cutoff, effects * 0.9, 0.7);
                }
                K::ZapWreck if distance < 120. => {
                    let near = 1. - (distance / 120.).min(1.);
                    let clip = match peck_session::ZapWreck::from_yaw(o.yaw).0 {
                        peck_session::ZapWreck::Exploded => &self.zap_bang,
                        peck_session::ZapWreck::Sputtered => &self.zap_sputter,
                        peck_session::ZapWreck::Thrown => &self.zap_clatter,
                    };
                    self.in_world(clip, levels, cutoff, effects * (0.3 + 0.7 * near), 1.);
                }
                _ => {}
            }
        }
        self.golden_goose(s, view, effects, discontinuity);
        // A gadget taken from a crate.
        let gadget = s.breakaway.map_or(0, |b| b.gadget);
        if gadget != 0 && self.gadget == 0 && !discontinuity {
            self.effect(&self.rack, effects, 1.1);
            self.call(3, race_calls * 0.8);
        }
        self.gadget = gadget;
        if let Some(b) = s.breakaway.filter(|b| b.egg > 0) {
            // Ticks faster as the hatch nears.
            let gap = (8 + b.egg / 6).min(40);
            if b.egg < self.egg_beat.saturating_sub(gap) || self.egg_beat == 0 {
                self.egg_beat = b.egg;
                self.effect(&self.effects[BELL], effects * 0.7, 1.6);
            }
        } else {
            self.egg_beat = 0;
        }
        // A joust: a crunch and a buck where it happened, once each.
        let jousts: Vec<&KillRecord> = feed
            .kills
            .iter()
            .filter(|r| r.has(peck_session::kill_flags::JOUST) && r.seq > self.heard_joust)
            .collect();
        for r in jousts {
            self.heard_joust = r.seq;
            if discontinuity || s.tick.saturating_sub(r.tick) > 30 {
                continue;
            }
            let at = if r.victim == s.id {
                Some(s.own.pos)
            } else {
                s.others
                    .iter()
                    .find(|o| o.id == r.victim)
                    .map(|o| o.position())
            };
            let Some(at) = at else { continue };
            let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.05);
            let close = if r.killer == s.id || r.victim == s.id {
                1.
            } else {
                0.8
            };
            self.in_world(&self.impact, levels, cutoff, effects * close, 0.68);
            self.in_world(
                &self.effects[BUCK],
                levels,
                cutoff,
                effects * close * 0.8,
                0.82,
            );
        }
        if discontinuity || s.own.spawn_tick > self.observed {
            if discontinuity {
                if s.tick < self.observed || self.listener != Some(s.id) {
                    self.return_call = ReturnCall::default();
                }
                // Opening or scrubbing into the middle of a return should be quiet.
                self.return_call.observe(s);
            }
            self.slide.pause();
            self.slide.set_volume(0.);
            self.listener = Some(s.id);
            self.bird_startles.observe(s, None, view.position);
            self.spring_rising = crate::spring_return::rising(s);
            self.nearby_steps = NearbySteps::default();
            self.nearby_steps.observe(s, strides);
            self.motion = AirSounds {
                flapped: s.own.flapped,
                landing: Default::default(),
            };
            self.foot = s.own.kit.foot_ticks;
            self.planted_side = strides.rider_foot(s);
            self.observed = s.tick;
            self.hp = s.own.hp;
            self.previous_zap = s.arena.timers[4];
        }
        // The arena's own machinery, heard from where it is.
        for (kind, at) in mover_cues(s.arena.map, self.observed, s.tick, view.position) {
            use peck_session::movers::MoverKind;
            let (levels, cutoff) = arena_stereo(s.arena.map, view, at, 0.035);
            match kind {
                MoverKind::Boulder => self.in_world(&self.smash, levels, cutoff, effects, 0.55),
                MoverKind::Log => self.in_world(&self.creak, levels, cutoff, effects * 0.8, 0.8),
                MoverKind::Gate => self.in_world(&self.clang, levels, cutoff, effects, 1.),
                MoverKind::Sail => self.in_world(&self.creak, levels, cutoff, effects * 0.9, 0.5),
                MoverKind::Snowball => {
                    self.in_world(&self.smash, levels, cutoff, effects * 0.7, 0.4)
                }
                MoverKind::WreckingBall => {
                    self.in_world(&self.creak, levels, cutoff, effects, 0.35)
                }
                MoverKind::Ice | MoverKind::Oil => {}
            }
        }
        let near_miss = s.tick != self.observed
            && s.own.hurt_tick <= self.observed
            && new_blasts(&s.arena.objects, s.tick, self.observed)
                .any(|b| peck_session::unpack(b.xyz).distance(view.position) < 6.);
        if let Some(cue) = self.crowd.observe(now, s, &feed, near_miss, true) {
            self.start_reaction(cue, s.arena.map, view, ambience, now);
        }
        // Lead taken or lost, the last frag, the final minute: one stinger
        // a frame at most, the most telling, just after the frag's own crack.
        let stings = self
            .moments
            .observe(s, feed.scores, feed.started, feed.heat_ticks);
        let pick = [
            Sting::LastFrag,
            Sting::LeadTaken,
            Sting::LeadLost,
            Sting::FinalMinute,
        ]
        .into_iter()
        .find(|k| stings.contains(k));
        if let Some(sting) = pick {
            let (index, after) = match sting {
                Sting::LeadTaken => (0, 0.3),
                Sting::LeadLost => (1, 0.3),
                Sting::LastFrag => (2, 0.3),
                Sting::FinalMinute => (3, 0.),
            };
            // Stings are music: a rider who turns the music down hears none.
            self.sting(index, cfg.music_volume(), after);
        }
        if s.tick == self.observed {
            return;
        }
        if let Some(source) = self.return_call.observe(s) {
            let (levels, cutoff) = arena_stereo(s.arena.map, view, source, 0.035);
            self.in_world(&self.bird_call, levels, cutoff, effects * 0.90, 1.);
        }
        for (source, own) in self.honks.observe(s) {
            // The bird's call, pitched up into a honk; a whistle on foot is
            // higher still.
            let pitch = if own && s.own.kit.foot_ticks > 0 {
                1.9
            } else {
                1.45
            };
            let (levels, cutoff) = arena_stereo(s.arena.map, view, source, 0.035);
            self.in_world(&self.bird_call, levels, cutoff, effects * 0.85, pitch);
        }
        let slide_level = if s.own.belly_sliding() {
            effects * (speed / 21.).clamp(0.12, 0.83)
        } else {
            0.
        };
        if slide_level > 0. || !self.slide.is_paused() {
            let ticks = (s.tick - self.observed).min(12) as f32;
            let blend = 1. - (-0.48 * ticks).exp();
            let volume = self.slide.volume() + (slide_level - self.slide.volume()) * blend;
            self.slide.set_volume(volume);
            if volume < 0.002 && slide_level == 0. {
                self.slide.pause();
            } else {
                self.slide.set_speed(0.78 + speed.min(32.) * 0.022);
                self.slide.play();
            }
        }
        let rising = crate::spring_return::rising(s);
        if rising && !self.spring_rising {
            let _ = self
                .bus
                .play_raw(self.spring.clone().amplify(effects * 0.83));
        }
        self.spring_rising = rising;
        let on_foot = s.own.kit.foot_ticks > 0;
        let breed = Appearance::unpack(s.own.livery).breed;
        if !on_foot && self.foot > 0 {
            // Mounting has its own contact sound.
            self.motion.landing = Default::default();
        }
        let (flap, landing) = self.motion.observe(&s.own);
        if flap {
            let _ = self.bus.play_raw(self.flap.clone().amplify(effects * 0.61));
        }
        if landing > 0. {
            let (clip, pitch) = if on_foot {
                (&self.boot, 1. - landing * 0.28)
            } else {
                (&self.landing[breed], 1.11 - landing * 0.23)
            };
            let _ = self
                .bus
                .play_raw(clip.clone().speed(pitch).amplify(effects * landing));
        }
        if s.own.hurt_tick > self.observed && s.own.hp > 0 {
            let bearing = f32::from(s.own.hurt_bearing) * std::f32::consts::PI / 32768.;
            let (levels, cutoff) =
                stereo(Vec3::new(bearing.sin(), 0., bearing.cos()), view.yaw, 0.);
            self.in_world(&self.impact, levels, cutoff, effects, 1.);
        }
        if mode != AudioMode::LanMatch && s.own.shot > self.observed {
            // The arcing Zap crackles many times a second, so quieter.
            let crackle = s.own.kit.last_weapon == Weapon::Zap
                && peck_session::Balance::at(s.version).zap_arcs();
            if s.own.kit.last_weapon == Weapon::Laser && crate::steady_beam(s) {
                self.beam_bite(s.own.speed(), effects);
            } else if s.own.kit.last_weapon == Weapon::Seed
                && peck_session::Balance::at(s.version).seed_brawl()
            {
                self.effect(&self.seed_blast, effects * 0.8, 1.);
            } else {
                self.fire(
                    s.own.kit.last_weapon,
                    s.own.laser_power(),
                    effects * if crackle { 0.35 } else { 1. },
                );
            }
            // v71: the arc crackles as it chains on, or comes back at you.
            if crackle && peck_session::Balance::at(s.version).zap_heats() {
                let end = peck_session::unpack(peck_session::pack(s.own.beam));
                let back = end.distance(s.own.pos) < 2.2;
                let chained = crate::scene::combat_fx::zap_cannon::chains(s, s.arena.map)
                    .iter()
                    .any(|c| c.len() > 1);
                if back || chained {
                    self.effect(
                        &self.zap_crackle,
                        effects * if back { 0.7 } else { 0.4 },
                        1.,
                    );
                }
            }
        }
        for r in nearby_shots(s, view, self.observed) {
            let (levels, cutoff) = arena_stereo(
                s.arena.map,
                view,
                r.position() + Vec3::Y * r.motion.eye_height(r.mounted),
                0.07,
            );
            let seed =
                r.weapon == Weapon::Seed && peck_session::Balance::at(s.version).seed_brawl();
            self.in_world(
                if seed {
                    &self.seed_blast
                } else {
                    self.fire_clip(r.weapon)
                },
                levels,
                cutoff,
                // A rival's faint beam is faint to the ear too.
                effects
                    * if r.weapon == Weapon::Laser && crate::steady_beam(s) {
                        0.12 + 0.6 * peck_session::beam_strength(f32::from(r.speed) / 7.)
                    } else {
                        1.
                    },
                0.94 + (r.id % 5) as f32 * 0.035,
            );
        }
        // The own bird gulps down the next mouthful (v70).
        let refilling =
            peck_session::SeedMouth::held(&s.own, s.tick, s.version).is_some_and(|m| m.refill > 0);
        if refilling && !self.seed_refilling && mode != AudioMode::LanMatch {
            self.effect(&self.seed_pour, effects * 0.55, 1.);
        }
        self.seed_refilling = refilling;
        let birds = self
            .bird_startles
            .observe(s, Some(self.observed), view.position);
        let bird_gain = 0.88 / (birds.len().max(1) as f32).sqrt();
        for source in birds {
            let (levels, cutoff) = arena_stereo(s.arena.map, view, source, 0.07);
            self.in_world(&self.flap, levels, cutoff, effects * bird_gain, 1.22);
        }
        let blasts = || new_blasts(&s.arena.objects, s.tick, self.observed);
        let group_gain = 1. / (blasts().count().max(1) as f32).sqrt();
        for b in blasts() {
            let (levels, cutoff) = arena_stereo(
                s.arena.map,
                view,
                peck_session::unpack(b.xyz) + Vec3::Y * 0.12,
                0.055,
            );
            self.in_world(
                &self.effects[BLAST],
                levels,
                cutoff,
                effects * group_gain,
                1.,
            );
        }
        if s.own.kit.foot_ticks > 0 && self.foot == 0 || (self.hp > 0 && s.own.hp == 0) {
            self.effect(&self.effects[BUCK], effects, 0.91);
        }
        if self.previous_zap > 0 && s.arena.timers[4] == 0 {
            self.call(3, race_calls);
            self.effect(self.fire_clip(Weapon::Zap), effects * 0.48, 1.48);
        }
        for runner in self.nearby_steps.observe(s, strides).into_iter().flatten() {
            let distance = runner.pos.distance(s.own.pos);
            let (levels, cutoff) =
                arena_stereo(s.arena.map, view, runner.pos + Vec3::Y * 0.15, 0.055);
            let pace = (runner.speed / 22.).clamp(0.25, 1.);
            let near = effects * 0.70 * pace * (1. - distance / 20.);
            let pitch = 0.95 + (runner.id % 5) as f32 * 0.025;
            self.in_world(&self.hoof[runner.breed], levels, cutoff, near, pitch);
            let ground = peck_session::Surface::under(s.arena.map, runner.pos, s.version);
            if let Some((layer, gain)) = ground_layer(ground) {
                self.in_world(&self.ground[layer], levels, cutoff, near * gain, pitch);
            }
        }
        if step_contact(&mut self.planted_side, strides.rider_foot(s), landing) {
            let pitch = 0.96 + (s.tick % 7) as f32 * 0.025;
            let ground = peck_session::Surface::under(s.arena.map, s.own.pos, s.version);
            if let Some((layer, gain)) = ground_layer(ground) {
                let pace = if on_foot {
                    0.35
                } else {
                    (speed / 23.).clamp(0.2, 0.8)
                };
                self.effect(&self.ground[layer], effects * pace * gain, pitch);
            }
            if !on_foot {
                self.effect(
                    &self.hoof[breed],
                    effects * (speed / 23.).clamp(0.15, 0.75),
                    pitch,
                );
            } else {
                let gain = effects * (speed * 0.066).clamp(0.12, 0.40);
                let _ = self
                    .bus
                    .play_raw(self.boot.clone().speed(pitch).amplify(gain));
            }
        }
        self.previous_zap = s.arena.timers[4];
        self.observed = s.tick;
        self.foot = s.own.kit.foot_ticks;
        self.hp = s.own.hp;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind of ground has its own audible footfall layer, and firm
    /// ground adds none.
    #[test]
    fn soft_wet_and_slick_ground_add_their_own_footfall() {
        use peck_session::Surface;
        let clips = ground_steps();
        for clip in &clips {
            let samples: Vec<f32> = clip.clone().collect();
            let peak = samples.iter().fold(0_f32, |m, s| m.max(s.abs()));
            assert!(samples.len() > 2000 && (0.6..=0.71).contains(&peak));
        }
        let layers: Vec<_> = [Surface::Mud, Surface::Gravel, Surface::Wet, Surface::Slick]
            .map(|s| ground_layer(s).unwrap().0)
            .to_vec();
        assert_eq!(layers, [0, 1, 2, 3]);
        for firm in [Surface::Firm, Surface::Boards, Surface::Hardpan] {
            assert_eq!(ground_layer(firm), None);
        }
    }

    /// A device change swaps only the stream: every bus volume, stem gain
    /// and pause is the same after it, and the mix carries on. No device is
    /// opened (the stand-in output plays nowhere).
    #[test]
    fn a_reopen_keeps_the_bus_volumes() {
        let mut sound = Sound::detached().expect("the mix builds without a device");
        assert!(sound.failed(), "no device yet");
        sound
            .swap_output(|_| Ok(Output::silent("Speakers")))
            .expect("stand-in");
        assert_eq!(sound.device(), "Speakers");
        assert!(!sound.failed());
        let settings = Settings {
            master_volume: 0.8,
            music: 0.6,
            ..Default::default()
        };
        sound.idle(&settings);
        sound.wind.set_volume(0.4);
        sound.draft.set_volume(0.2);
        sound.whine.set_volume(0.1);
        sound.venues[1].play();
        sound.venues[1].set_volume(0.7);
        let before = sound.levels();
        assert!(before.stems.iter().any(|g| *g > 0.), "{before:?}");
        // The old stream fails; a new one opens on the headphones.
        sound
            .output
            .as_ref()
            .expect("output")
            .failed
            .store(true, Ordering::Relaxed);
        assert!(sound.failed());
        let opened = sound.swap_output(|_| Ok(Output::silent("Headphones")));
        assert_eq!(opened.as_deref(), Ok("Headphones"));
        assert!(!sound.failed());
        assert_eq!(sound.levels(), before);
        // A failed open leaves no output, and the levels alone.
        let failed = sound.swap_output(|_| Err("gone".into()));
        assert!(failed.is_err());
        assert!(sound.failed());
        assert_eq!(sound.levels(), before);
    }

    /// The device stream's pull keeps the mix going, even past its end.
    #[test]
    fn the_pull_never_ends() {
        let (controller, mixed) = rodio::dynamic_mixer::mixer::<f32>(2, MUSIC_RATE);
        let mix: SharedMix = Arc::new(std::sync::Mutex::new(SoftClip(mixed)));
        controller.add(SamplesBuffer::new(2, MUSIC_RATE, vec![0.25; 8]));
        let mut pull = Pull {
            mix,
            mono: false,
            chunk: Vec::new(),
            at: 0,
        };
        let head: Vec<f32> = pull.by_ref().take(8).collect();
        assert_eq!(head, vec![0.25; 8]);
        assert!(pull.take(PULL_CHUNK * 2).all(|s| s == 0.));
    }

    /// Zero crossings per second: a rough brightness, enough to tell a high
    /// ping from a round bell or a low crash.
    fn crossings(clip: &Clip) -> f32 {
        let rate = clip.sample_rate() as f32;
        let samples: Vec<f32> = clip.clone().collect();
        let loud = samples.iter().fold(0_f32, |m, s| m.max(s.abs())) * 0.05;
        let mut count = 0;
        let mut last = 0_f32;
        for &s in &samples {
            if s.abs() > loud {
                if last != 0. && s.signum() != last.signum() {
                    count += 1;
                }
                last = s;
            }
        }
        count as f32 / (samples.len() as f32 / rate)
    }
    fn same(a: &Clip, b: &Clip) -> bool {
        a.clone().zip(b.clone()).all(|(x, y)| (x - y).abs() < 1e-6)
            && a.clone().count() == b.clone().count()
    }

    /// Over one round of each, a boulder is heard setting off twice, the
    /// gate shutting once, a log at the bottom of each swing, and a sail
    /// only by a listener it passes.
    #[test]
    fn the_obstacles_are_heard_when_they_do_something() {
        use peck_session::movers::MoverKind;
        let count = |map: ArenaId, ear: Vec3, kind: MoverKind, ticks: u32| {
            (0..ticks)
                .flat_map(|t| mover_cues(map, t, t + 1, ear))
                .filter(|(k, _)| *k == kind)
                .count()
        };
        let far = Vec3::new(0., 0., 70.);
        assert_eq!(count(ArenaId::Quarry, far, MoverKind::Boulder, 600), 4);
        assert_eq!(count(ArenaId::Quarry, far, MoverKind::Gate, 540), 2);
        assert_eq!(count(ArenaId::Quarry, far, MoverKind::Log, 360), 4);
        // Four sails pass a rider on the island's rim in one turn of the mill.
        let rim = Vec3::new(26., 3., 0.);
        assert_eq!(count(ArenaId::Polder, rim, MoverKind::Sail, 720), 4);
        assert_eq!(
            count(
                ArenaId::Polder,
                Vec3::new(93., 3., 0.),
                MoverKind::Sail,
                720
            ),
            0
        );
        // A seek says nothing of what it skipped, and an arena without obstacles is silent.
        assert!(mover_cues(ArenaId::Quarry, 0, 600, far).is_empty());
        assert!(mover_cues(ArenaId::Clover, 5, 6, far).is_empty());
        assert!(!same(&timber_creak(), &steel_clang()));
    }

    /// The hit confirm, the kill confirm and the start signal are three clips,
    /// not one bell at three pitches: the round-11 finding.
    #[test]
    fn hit_kill_and_start_signal_are_three_distinct_sounds() {
        let bell = clip!("bell");
        let kill = clip!("elimination");
        let hit = target_ding();
        let contact = clip!("contact");
        for (name, clip) in [
            ("target hit", &hit),
            ("combat hit", &contact),
            ("kill", &kill),
        ] {
            assert!(!same(clip, &bell), "{name} is the start bell");
        }
        assert!(!same(&hit, &kill) && !same(&contact, &kill));
        // And they sound apart, not only differ in samples: the ping is far
        // brighter than the bell, the crash of a kill is not a ring.
        let (b, h, k) = (crossings(&bell), crossings(&hit), crossings(&kill));
        println!("crossings per second: bell {b:.0}, target hit {h:.0}, kill {k:.0}");
        assert!(h > b * 1.3 || h < b / 1.3, "hit {h} too close to bell {b}");
        assert!(k > b * 1.3 || k < b / 1.3, "kill {k} too close to bell {b}");
        // The rockfall break is not the bell either.
        assert!(!same(&rock_smash(), &bell));
    }

    /// The notice chime is its own sound: not the start bell, not a hit.
    #[test]
    fn the_notice_chime_is_not_the_start_bell() {
        let bell = clip!("bell");
        let chime = notice_chime();
        assert!(!same(&chime, &bell) && !same(&chime, &target_ding()));
        let (b, c) = (crossings(&bell), crossings(&chime));
        println!("crossings per second: bell {b:.0}, notice {c:.0}");
        assert!(
            c > b * 1.3 || c < b / 1.3,
            "notice {c} too close to bell {b}"
        );
        let peak = chime.clone().fold(0_f32, |m, s| m.max(s.abs()));
        assert!(peak > 0.3 && peak <= 0.75, "{peak}");
    }

    /// A new invite queues the chime exactly once, however many frames it
    /// stays waiting; a friend request beside it queues one more; two at
    /// once are heard a gap apart; nothing chimes while chimes are off, and
    /// the chip's clock still restarts.
    #[test]
    fn a_new_item_queues_the_notice_chime_exactly_once() {
        let mut n = NoticeChimes::default();
        assert_eq!(n.age(0.), f32::INFINITY);
        let mut played = 0;
        let mut t = 0.;
        for _ in 0..600 {
            n.note(["invite:Sam"], t, true);
            played += usize::from(n.due(t));
            t += 1. / 60.;
        }
        assert_eq!(played, 1);
        assert!((n.age(t) - t).abs() < 1e-3);
        // The invite still waits, a friend request arrives.
        let mut times = Vec::new();
        for _ in 0..600 {
            assert!(n.note(["invite:Sam", "hello:Kit"], t, true) <= 1);
            if n.due(t) {
                times.push(t);
            }
            t += 1. / 60.;
        }
        assert_eq!(times.len(), 1, "{times:?}");
        // Two at once: two chimes, a gap apart.
        let mut times = Vec::new();
        for _ in 0..600 {
            n.note(["invite:Jo", "added:Pat"], t, true);
            if n.due(t) {
                times.push(t);
            }
            t += 1. / 60.;
        }
        assert_eq!(times.len(), 2);
        assert!(times[1] - times[0] >= NOTICE_GAP - 1e-3);
        // Chimes off (riding, with alerts off): heard but silent.
        assert_eq!(n.note(["invite:Lee"], t, false), 1);
        assert!(!n.due(t + 5.));
        assert_eq!(n.age(t), 0.);
    }

    fn write_wav(dir: &std::path::Path, name: &str, clip: Clip) {
        let rate = clip.sample_rate();
        let channels = clip.channels();
        let data: Vec<u8> = clip
            .flat_map(|s| ((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes())
            .collect();
        let mut out = Vec::new();
        out.extend_from_slice(b"RIFF");
        out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        out.extend_from_slice(b"WAVEfmt ");
        out.extend_from_slice(&16u32.to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&channels.to_le_bytes());
        out.extend_from_slice(&rate.to_le_bytes());
        out.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        out.extend_from_slice(&(2 * channels).to_le_bytes());
        out.extend_from_slice(&16u16.to_le_bytes());
        out.extend_from_slice(b"data");
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&data);
        std::fs::write(dir.join(format!("{name}.wav")), out).unwrap();
    }

    #[test]
    fn slowed_joust_contacts_stay_finite_even_when_muted() {
        for (clip, pitch) in [(clip!("saddle-impact"), 0.68), (clip!("buck"), 0.82)] {
            for gain in [0., 1.] {
                let mut peak = 0_f32;
                for x in stereo_source(clip.clone(), [1.; 2], 11000, gain, pitch) {
                    assert!(x.is_finite());
                    peak = peak.max(x.abs());
                }
                assert!(peak <= gain && (peak > 0.) == (gain > 0.));
            }
        }
    }

    /// A live warning in isolation. Turning the camera swaps the loud side.
    /// Mono must keep the quieter side too, even across pull boundaries.
    #[test]
    fn joust_warning_tracks_the_view_and_survives_mono() {
        let mut s = match_frame();
        s.twists = peck_session::Twists::STANDARD;
        s.own.vel = Vec3::ZERO;
        let mut rider = peck_session::Remote::from_rider(1002, s.own, s.tick);
        rider.xyz = peck_session::pack(s.own.pos + Vec3::X * 12.);
        rider.speed = 15 * 7;
        rider.yaw = -16384;
        rider.heading = rider.yaw;
        rider.motion = rider.motion.with_couch();
        s.others = vec![rider];
        let warning = |yaw, channels| {
            let mut sound = Sound::detached().unwrap();
            let cfg = Settings {
                music: 0.,
                ambience: 0.,
                ..Settings::default()
            };
            let view = Viewpoint {
                position: s.own.eye(),
                yaw,
            };
            sound.update_at(
                &cfg,
                AudioFrame {
                    snapshot: Some(&s),
                    mode: AudioMode::Match,
                    collected: Default::default(),
                    strides: &Default::default(),
                    view,
                    feed: feed(&[], None, &[]),
                },
                0.,
            );
            output_feed(&sound.mix, channels, MUSIC_RATE)
                .take(2048 * channels as usize)
                .collect::<Vec<_>>()
        };
        let right = warning(0, 2);
        let left = warning(i16::MIN, 2);
        let mono = warning(0, 1);
        let mut energy = [0., 0.];
        for ((r, l), m) in right
            .as_chunks::<2>()
            .0
            .iter()
            .zip(left.as_chunks::<2>().0.iter())
            .zip(mono)
        {
            for ch in 0..2 {
                energy[ch] += r[ch] * r[ch];
                assert!((r[ch] - l[1 - ch]).abs() < 1e-6);
            }
            assert!((m - (r[0] + r[1]) * 0.5).abs() < 1e-6);
        }
        assert!(energy[1] > 10. * energy[0] && energy[0] > 0.);
    }

    // Sequence times in ticks. Each update is followed by exactly one tick of PCM.
    const FRAMES: usize = (MUSIC_RATE / HZ) as usize;
    const WARNING: u32 = 217;
    const CONTACT: u32 = 259;
    const REMOUNT: u32 = 319;

    /// Scripted snapshots drive the live mixer. Every pass starts with the
    /// same event clocks, variant draws, music, voice and venue decoders.
    fn ride_mix(cfg: &Settings, channels: u16) -> Vec<f32> {
        use peck_session::{Game, Remote, Rules, Twists, kill_flags};
        let mut sound = Sound::detached().unwrap();
        sound.variants.state.set(37);
        sound.crowd = Crowd::new(17);
        let mut output = output_feed(&sound.mix, channels, MUSIC_RATE);
        let game = Game::new(
            Rules {
                bots: 1,
                twists: Twists::STANDARD,
                ..Default::default()
            },
            42,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.arena.objects.clear();
        s.own.pos = Vec3::new(24., 0.16, -60.);
        s.own.grounded = true;
        s.own.kit.selected = 1;
        s.own.kit.slots[0] = peck_session::Slot {
            weapon: Weapon::Egg,
            ammo: 2,
        };
        let mut pickups = crate::pickups::Track::default();
        let mut strides = crate::gait::Strides::default();
        let mut kills = Vec::new();
        let mut pcm = Vec::new();
        sound.call(0, cfg.race_calls_volume());
        for t in 0..6 * HZ {
            let now = t as f32 / HZ as f32;
            s.tick = 1000 + t;
            // Launch, bank, ride the wake through redline, release a charged egg.
            let turn = ((t as f32 - 45.) / 45.).clamp(0., 1.) * std::f32::consts::FRAC_PI_2;
            s.own.yaw = (turn * 10430.378).round() as i16;
            let speed = match t {
                0..90 => 8. + t as f32 * 0.25,
                90..150 => 34.,
                150..184 => (184 - t) as f32,
                REMOUNT.. => 12.,
                _ => 0.,
            };
            s.own.vel = Vec3::new(turn.sin(), 0., turn.cos()) * speed;
            s.drafting = (75..121).contains(&t);
            if (75..135).contains(&t) {
                s.own.kit.charge = ((t - 74) * u32::from(peck_session::EGG_FULL) / 60) as u8;
            } else if t == 135 {
                s.own.kit.charge = 0;
                s.own.kit.last_weapon = Weapon::Egg;
                s.own.shot = s.tick;
                s.own.kit.slots[0].ammo -= 1;
            }
            // Facing +X, a rider approaching from -Z is on the right.
            s.others.clear();
            if (WARNING..CONTACT).contains(&t) {
                let mut r = Remote::from_rider(1002, s.own, s.tick);
                r.xyz =
                    peck_session::pack(s.own.pos - Vec3::Z * (4. + (CONTACT - t) as f32 * 0.25));
                r.speed = 15 * 7;
                r.yaw = 0;
                r.heading = 0;
                r.last_shot = 0;
                r.motion = r.motion.with_couch();
                s.others.push(r);
            }
            if t == CONTACT {
                kills.push(record(
                    1,
                    s.tick,
                    1002,
                    s.id,
                    kill_flags::JOUST | kill_flags::UNSEAT,
                ));
            }
            s.own.kit.foot_ticks = if (CONTACT..REMOUNT).contains(&t) {
                (REMOUNT - t) as u16
            } else {
                0
            };
            strides.advance(s.id, now, speed, 0.65);
            let view = Viewpoint {
                position: s.own.eye(),
                yaw: s.own.yaw,
            };
            sound.update_at(
                cfg,
                AudioFrame {
                    snapshot: Some(&s),
                    mode: AudioMode::Match,
                    collected: pickups.observe(Some((&s).into())),
                    strides: &strides,
                    view,
                    feed: feed(&kills, Some(1000), &[]),
                },
                now,
            );
            if t == 110 {
                assert!(sound.draft_level > 0.8);
                assert_eq!(sound.whine.volume() > 0., cfg.effects_volume() > 0.);
                assert_eq!(sound.venues[0].volume() > 0., crowd_ambience(cfg) > 0.);
                assert_eq!(sound.levels().stems[0] > 0., cfg.music_volume() > 0.);
            }
            if t == WARNING {
                assert!(sound.variants.last[Weapon::Egg as usize].get().is_some());
                assert!(sound.draft_level < 0.01 && sound.whine.volume() == 0.);
            }
            if t == CONTACT {
                assert_eq!(sound.crowd_voices.len(), 1);
            }
            pcm.extend(output.by_ref().take(FRAMES * usize::from(channels)));
        }
        assert_eq!(pcm.len(), 6 * MUSIC_RATE as usize * usize::from(channels));
        assert!(pcm.iter().all(|x| x.is_finite() && x.abs() <= SOFT_CEILING));
        pcm
    }

    #[test]
    #[ignore = "offline six-second mix, optionally writes WAVs to PECK_CAPTURE_DIR"]
    fn capture_ride_mix() {
        let cfg = Settings::default();
        let stereo = ride_mix(&cfg, 2);
        let mono = ride_mix(&cfg, 1);
        let muted = Settings {
            master_volume: 0.,
            ..cfg.clone()
        };
        assert!(ride_mix(&muted, 2).iter().all(|&x| x == 0.));
        // Mute only Effects in a matched render. In the three windows below
        // the other effects have decayed. Measure the first crossing of 0.2%
        // full scale relative to the event, allowing one simulation tick.
        let quiet = ride_mix(&Settings { volume: 0., ..cfg }, 2);
        let delta: Vec<_> = stereo.iter().zip(quiet).map(|(a, b)| a - b).collect();
        let window = |tick: u32, ticks: usize| {
            let start = tick as usize * FRAMES * 2;
            &delta[start..start + ticks * FRAMES * 2]
        };
        let rms = |ch: usize| {
            let x = window(WARNING, 20);
            (x.as_chunks::<2>()
                .0
                .iter()
                .map(|p| p[ch].powi(2))
                .sum::<f32>()
                / (x.len() / 2) as f32)
                .sqrt()
        };
        let (left, right) = (rms(0), rms(1));
        let error = stereo
            .as_chunks::<2>()
            .0
            .iter()
            .zip(&mono)
            .map(|(s, m)| ((s[0] + s[1]) * 0.5 - m).abs())
            .fold(0., f32::max);
        println!("warning RMS L={left:.6} R={right:.6}, max mono error {error:.8}");
        for tick in [WARNING, CONTACT, REMOUNT] {
            let onset = window(tick - 1, 3)
                .as_chunks::<2>()
                .0
                .iter()
                .position(|s| s[0].abs().max(s[1].abs()) > 0.002)
                .unwrap_or_else(|| panic!("no effect onset around tick {tick}"));
            println!("tick {tick} onset {} frames", onset as i32 - FRAMES as i32);
            assert!(
                (FRAMES..2 * FRAMES).contains(&onset),
                "tick {tick}: {onset}"
            );
        }
        assert!(
            right > 2. * left && left > 0.,
            "warning RMS {left} / {right}"
        );
        assert!(error < 1e-6, "mono difference {error}");
        if let Some(dir) = std::env::var_os("PECK_CAPTURE_DIR") {
            let dir = std::path::Path::new(&dir);
            std::fs::create_dir_all(dir).unwrap();
            write_wav(dir, "ride-stereo", Clip::new(2, MUSIC_RATE, stereo));
            write_wav(dir, "ride-mono", Clip::new(1, MUSIC_RATE, mono));
        }
    }

    /// The new clips and the bell as 16-bit WAV files, to look at their
    /// spectrograms (nobody here can listen).
    #[test]
    #[ignore = "writes WAV files to PECK_CAPTURE_DIR"]
    fn capture_feel_sounds() {
        let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let wav = |name, clip| write_wav(&dir, name, clip);
        wav("bell", clip!("bell"));
        wav("target-hit", target_ding());
        wav("seed-pfoomp", SamplesBuffer::new(1, 24000, seed_pfoomp()));
        wav("seed-glug", SamplesBuffer::new(1, 24000, seed_glug()));
        wav("rock-smash", rock_smash());
        wav("notice-chime", notice_chime());
        wav("kill", clip!("elimination"));
        wav("contact", clip!("contact"));
        for (redline, name) in [(false, "kill-gallop-layer"), (true, "kill-redline-layer")] {
            wav(
                name,
                SamplesBuffer::new(1, 24000, oneshot(speed_snap(redline), 24000)),
            );
        }
        // The interface cues and the stingers, each held to the one-shot checks.
        for (name, samples) in sound_cues::tests::all_cues() {
            sound_cues::tests::assert_clean(name, &samples);
            wav(name, cue_clip(samples));
        }
        // Thirty seconds of the menu bed at its default level.
        let music = sound_cues::music_mix(Settings::default().music, false, 0., 0.).menu;
        let bed: Vec<f32> = MenuPad::default()
            .take(sound_cues::MENU_RATE as usize * 2 * 30)
            .map(|s| s * music)
            .collect();
        wav(
            "menu-bed",
            SamplesBuffer::new(2, sound_cues::MENU_RATE, bed),
        );
    }

    /// The start bell is only for starting a match: every other cue is its own clip.
    #[test]
    fn only_the_start_cue_plays_the_bell() {
        use crate::sound_cues::UiCue::*;
        for cue in [Focus, Slider, Toggle, Back, Confirm, Error] {
            assert!(ui_clip(cue).is_some(), "{cue:?} plays the bell");
        }
        assert_eq!(ui_clip(Start), None);
        let mut seen: Vec<usize> = [Focus, Slider, Toggle, Back, Confirm, Error]
            .into_iter()
            .filter_map(ui_clip)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), 6, "two cues share a clip");
        let bell = clip!("bell");
        for (name, samples) in sound_cues::tests::all_cues() {
            assert!(!same(&cue_clip(samples), &bell), "{name} is the bell");
        }
    }

    #[test]
    fn only_a_kill_at_a_gallop_or_faster_cracks() {
        use peck_session::SpeedBand;
        assert_eq!(speed_kill_layer(SpeedBand::TROT + 1.), None);
        assert_eq!(speed_kill_layer(SpeedBand::GALLOP + 0.5), Some(0));
        assert_eq!(speed_kill_layer(SpeedBand::REDLINE + 0.5), Some(1));
        // The redline crack is longer and brighter than the gallop's.
        let gallop = speed_snap(false);
        let redline = speed_snap(true);
        assert!(redline.len() > gallop.len());
        // Never clips.
        for s in gallop
            .iter()
            .chain(&redline)
            .chain(&target_ping())
            .chain(&rock_rubble())
        {
            assert!(s.abs() <= 1., "{s}");
        }
    }

    #[test]
    fn captions_expire_and_ignore_frames_older_than_the_listener_state() {
        let game = peck_session::Game::new(
            peck_session::Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut frame = game.broadcast_frame(1001).unwrap();
        let view = Viewpoint {
            position: Vec3::new(46., 1.8, -56.),
            yaw: 0,
        };
        let mut captions = Captions::default();
        frame.tick = 100;
        captions.update(Some(&frame), view, &[]);
        assert!(captions.active().is_empty());
        frame.tick += 1;
        for rival in &mut frame.others {
            if rival.id == 1002 {
                rival.xyz = peck_session::pack(Vec3::new(46., 0.16, -51.));
                rival.weapon = Weapon::Laser;
                rival.last_shot = frame.tick;
            } else if rival.id == 1003 {
                rival.xyz = peck_session::pack(Vec3::new(230., 0.16, -90.));
                rival.weapon = Weapon::Zap;
                rival.last_shot = frame.tick;
            }
        }
        captions.update(Some(&frame), view, &[]);
        assert_eq!(captions.active().len(), 1);
        assert_eq!(captions.active()[0].label, "Laser eyes");
        captions.update(Some(&frame), view, &[]);
        assert_eq!(captions.active().len(), 1);
        frame.tick += 90;
        captions.update(Some(&frame), view, &[]);
        assert!(captions.active().is_empty());
        frame.tick -= 90;
        captions.update(Some(&frame), view, &[]);
        assert!(captions.active().is_empty());
    }

    #[test]
    fn movement_cues_play_once_and_battle_intensity_decays_at_rest() {
        let game = peck_session::Game::new(
            peck_session::Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.tick = 500;
        s.own.vel = Vec3::ZERO;
        assert_eq!(combat_pressure(&s), 0.);
        s.own.shot = s.tick;
        assert_eq!(combat_pressure(&s), 1.);
        s.tick += 75;
        assert_eq!(combat_pressure(&s), 0.25);
        s.tick += 75;
        assert_eq!(combat_pressure(&s), 0.);
        s.others[0].last_shot = s.tick;
        s.others[0].xyz = s.own.pos.to_array().map(|v| (v * 128.) as i16);
        assert_eq!(combat_pressure(&s), 1.);
        let r = &mut s.own;
        let mut movement = AirSounds::default();
        r.grounded = false;
        assert_eq!(movement.observe(r), (false, 0.));
        r.flapped = true;
        assert_eq!(movement.observe(r), (true, 0.));
        r.vel.y = -9.;
        assert_eq!(movement.observe(r), (false, 0.));
        r.grounded = true;
        r.flapped = false;
        assert!(movement.observe(r).1 > 0.6);
        assert_eq!(movement.observe(r), (false, 0.));
    }
    #[test]
    fn a_jockey_landing_sounds_once_and_never_flaps() {
        let mut rider = peck_session::Rider::spawn(1, 0);
        rider.kit.foot_ticks = 32;
        rider.grounded = false;
        rider.flapped = true;
        rider.vel.y = -11.;
        let mut motion = AirSounds::default();
        assert_eq!(motion.observe(&rider), (false, 0.));
        rider.grounded = true;
        rider.vel.y = 0.;
        let (flap, landing) = motion.observe(&rider);
        assert!(!flap && landing > 0.75);
        assert_eq!(motion.observe(&rider), (false, 0.));
    }

    #[test]
    fn mounted_contact_variants_keep_the_onset_and_mix_headroom() {
        for bytes in [HOOF_PCM, LANDING_PCM] {
            let [copper, salt, cinder] = mounted_variants(bytes).map(|clip| {
                assert_eq!(clip.sample_rate(), 24_000);
                assert_eq!(clip.channels(), 1);
                clip.collect::<Vec<_>>()
            });
            assert!(copper.iter().copied().eq(pcm(bytes, 24_000)));
            let peak = |clip: &[f32]| clip.iter().map(|x| x.abs()).fold(0., f32::max);
            let energy = |clip: &[f32]| clip.iter().map(|x| x * x).sum::<f32>();
            let brightness = |clip: &[f32]| {
                let edge_energy: f32 = clip.windows(2).map(|x| (x[1] - x[0]).powi(2)).sum();
                edge_energy / energy(clip)
            };
            let onset = |clip: &[f32]| clip.iter().position(|x| x.abs() > 0.02).unwrap();
            for clip in [&salt, &cinder] {
                assert_eq!(clip.len(), copper.len());
                assert_eq!(clip[0], 0.);
                assert_eq!(clip[clip.len() - 1], 0.);
                assert!(onset(clip).abs_diff(onset(&copper)) <= 4);
                assert!(peak(clip) <= peak(&copper));
                assert!(energy(clip) <= energy(&copper));
            }
            assert!(energy(&salt) < energy(&cinder));
            assert!(brightness(&salt) > brightness(&copper));
            assert!(brightness(&cinder) < brightness(&copper));
        }
    }

    #[test]
    fn a_mounted_landing_covers_the_plant_then_strafing_keeps_the_stride() {
        let mut s = peck_session::Exhibition::new().frame().unwrap();
        s.own.hp = 100;
        s.own.kit.foot_ticks = 0;
        s.own.crouched = false;
        s.own.yaw = 0;
        s.own.grounded = false;
        s.own.vel = Vec3::X * 8. - Vec3::Y * 10.;
        let mut motion = AirSounds::default();
        let mut strides = crate::gait::Strides::default();
        let mut previous = None;
        strides.plant(s.id, 0., 0);
        let (_, landing) = motion.observe(&s.own);
        let planted = strides.rider_foot(&s);
        assert!(!step_contact(&mut previous, planted, landing));

        s.own.grounded = true;
        s.own.vel.y = 0.;
        let (_, landing) = motion.observe(&s.own);
        assert!(landing > 0.);
        let planted = strides.rider_foot(&s);
        assert!(!step_contact(&mut previous, planted, landing));
        let (_, landing) = motion.observe(&s.own);
        assert_eq!(landing, 0.);
        assert!(!step_contact(&mut previous, planted, landing));
        strides.plant(s.id, 0.2, 1);
        assert!(step_contact(&mut previous, strides.rider_foot(&s), 0.));
        assert!(!step_contact(&mut previous, strides.rider_foot(&s), 0.));
    }

    #[test]
    fn shots_change_ears_when_the_listener_turns() {
        let shot = clip!("fire-seed-0", FIRE_RATE);
        let mut example = Vec::new();
        let mut energies = Vec::new();
        for (pos, yaw) in [
            (Vec3::X * 8., 0),
            (Vec3::X * 8., i16::MIN),
            (Vec3::Z * 8., 0),
        ] {
            let (levels, cutoff) = stereo(pos, yaw, 0.07);
            let source = stereo_source(shot.clone(), levels, cutoff, 1., 1.);
            assert_eq!(source.channels(), 2);
            let samples: Vec<f32> = source.collect();
            let mut energy = [0.; 2];
            for frame in samples.chunks_exact(2) {
                for ch in 0..2 {
                    energy[ch] += frame[ch] * frame[ch];
                }
            }
            energies.push(energy);
            example.extend(samples);
        }
        let [right, left, centre] = energies.as_slice() else {
            unreachable!()
        };
        assert!(right[1] > 10. * right[0] && left[0] > 10. * left[1]);
        assert!((centre[0] - centre[1]).abs() < 0.00001);
        assert!(stereo(-Vec3::Z, 0, 0.).1 < stereo(Vec3::Z, 0, 0.).1);
        println!(
            "8 m shotgun, normalised channel powers L/R. Right {:.3}/{:.3}, turned {:.3}/{:.3}, centre {:.3}/{:.3}.",
            right[0], right[1], left[0], left[1], centre[0], centre[1]
        );
        if let Some(path) = std::env::var_os("PECK_AUDIO_CAPTURE") {
            let bytes: Vec<_> = example
                .into_iter()
                .flat_map(|s| ((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes())
                .collect();
            std::fs::write(path, bytes).unwrap();
        }
    }

    #[test]
    fn nearby_gallops_follow_each_rider_through_a_pass() {
        use peck_session::{Game, Remote, RideMotion, Rules};
        let game = Game::new(
            Rules {
                bots: 1,
                ..Rules::default()
            },
            9,
        );
        let mut s = game.snapshot(1001).unwrap();
        let mut rider = s.own;
        rider.pos += Vec3::X * 3.;
        rider.vel = Vec3::Z * 14.;
        rider.grounded = true;
        rider.crouched = false;
        rider.livery = Appearance {
            breed: 1,
            ..Default::default()
        }
        .pack();
        let salt = Remote::from_rider(5, rider, 0);
        rider.livery = Appearance {
            breed: 2,
            headwear: 1,
            ..Default::default()
        }
        .pack();
        s.others = vec![salt, Remote::from_rider(11, rider, 0)];
        let mut steps = NearbySteps::default();
        let mut strides = crate::gait::Strides::default();
        let mut counts = [0; 2];
        for tick in 0..60 {
            for id in [5, 11] {
                strides.advance(id, tick as f32 / 60., 14., 0.65);
            }
            s.others.reverse();
            for step in steps.observe(&s, &strides).into_iter().flatten() {
                let index = usize::from(step.id == 11);
                assert_eq!(step.breed, index + 1);
                counts[index] += 1;
            }
            assert!(steps.observe(&s, &strides).iter().all(Option::is_none));
        }
        assert!(counts.into_iter().all(|n| (4..=9).contains(&n)));
        s.others[0].motion = RideMotion::new(false, false, false);
        s.others[1].xyz = [64 * 128; 3];
        for tick in 60..90 {
            for id in [5, 11] {
                strides.advance(id, tick as f32 / 60., 14., 0.65);
            }
            assert!(steps.observe(&s, &strides).iter().all(Option::is_none));
        }
    }

    #[test]
    fn startled_birds_sound_once_per_nearby_hit_across_snapshot_gaps() {
        let mut s = peck_session::Exhibition::new().frame().unwrap();
        let ear = Vec3::ZERO;
        let bird = ObjectView {
            id: 7,
            kind: ObjectKind::Bird,
            xyz: peck_session::pack(Vec3::X * 8.),
            velocity: [12, 0, 0],
            life_left: 33,
            yaw: 0,
            livery: 0,
        };
        s.arena.own_bird = 0;
        s.tick = 100;
        s.arena.objects = vec![bird];
        let mut cues = BirdStartles::default();
        assert!(cues.observe(&s, None, ear).is_empty());
        s.tick += 1;
        s.arena.objects.clear();
        assert!(cues.observe(&s, Some(100), ear).is_empty());
        s.tick += 1;
        s.arena.objects.push(ObjectView {
            life_left: 31,
            ..bird
        });
        assert!(cues.observe(&s, Some(101), ear).is_empty());
        s.tick += 1;
        s.arena.objects[0].life_left = 33;
        assert_eq!(cues.observe(&s, Some(102), ear), [Vec3::X * 8. + Vec3::Y]);
        s.tick += 3;
        s.arena.objects[0].life_left = 32;
        assert_eq!(cues.observe(&s, Some(103), ear).len(), 1);
        assert!(cues.observe(&s, Some(103), ear).is_empty());
        let far = Vec3::Z * 50.;
        s.tick += 1;
        s.arena.objects[0].life_left = 34;
        assert!(cues.observe(&s, Some(106), far).is_empty());
        s.arena.own_bird = bird.id;
        s.tick += 1;
        assert_eq!(cues.observe(&s, Some(107), far).len(), 1);
        s.tick += 1;
        s.version = 18;
        assert!(cues.observe(&s, Some(108), ear).is_empty());
    }

    #[test]
    fn the_return_call_belongs_to_one_incoming_bird_per_life() {
        use peck_session::{Game, Rules, pack};

        let mut s = Game::new(
            Rules {
                bots: 1,
                ..Rules::default()
            },
            4,
        )
        .snapshot(1001)
        .unwrap();
        s.own.kit.foot_ticks = 1;
        s.own.spawn_tick = 100;
        s.arena.own_bird = 42;
        let mut bird = ObjectView {
            id: 42,
            kind: ObjectKind::ReturningBird,
            xyz: pack(s.own.pos + Vec3::X * 30.),
            velocity: [-72, 0, 0],
            life_left: 0,
            yaw: 0,
            livery: 0,
        };
        let mut call = ReturnCall::default();
        for invalid in [
            ObjectView { id: 41, ..bird },
            ObjectView {
                kind: ObjectKind::Bird,
                ..bird
            },
            ObjectView {
                velocity: [72, 0, 0],
                ..bird
            },
            ObjectView {
                velocity: [0; 3],
                ..bird
            },
            ObjectView {
                life_left: 10,
                ..bird
            },
            ObjectView {
                xyz: pack(s.own.pos + Vec3::X * 80.),
                ..bird
            },
        ] {
            s.arena.objects = vec![invalid];
            assert!(call.observe(&s).is_none());
        }
        // The approach is audible while the bird vaults cover.
        bird.velocity[1] = 20;
        s.arena.objects = vec![bird];
        assert!(call.observe(&s).is_some());
        assert!(call.observe(&s).is_none());
        s.own.spawn_tick += 120;
        s.own.hp = 0;
        assert!(call.observe(&s).is_none());
        s.own.hp = 1;
        s.own.kit.foot_ticks = 0;
        assert!(call.observe(&s).is_none());
        s.own.kit.foot_ticks = 1;
        assert!(call.observe(&s).is_some());
    }

    #[test]
    fn the_jockey_hears_their_loose_ostrich_only_while_it_runs_on_the_ground() {
        let mut s = peck_session::Exhibition::new().frame().unwrap();
        s.others.clear();
        s.own.pos = Vec3::new(0., 0.004, -24.);
        s.own.kit.foot_ticks = 30;
        s.arena.own_bird = 42;
        let mut bird = ObjectView {
            id: 42,
            kind: ObjectKind::ReturningBird,
            velocity: [0, 0, 72],
            xyz: [3 * 128, 0, -24 * 128],
            yaw: 0,
            life_left: 0,
            livery: Appearance {
                breed: 2,
                ..Default::default()
            }
            .pack(),
        };
        let mut steps = NearbySteps::default();
        let mut strides = crate::gait::Strides::default();
        for (height, speed, id, audible) in [
            (0, 72, 42, true),
            (3, 72, 42, false),
            (0, 0, 42, false),
            (0, 12, 7, false),
            (0, 12, 42, true),
        ] {
            bird.xyz[1] = height * 128;
            bird.velocity[2] = speed;
            bird.id = id;
            s.arena.objects = vec![bird];
            let mut count = 0;
            for _ in 0..60 {
                s.tick += 1;
                strides.advance(
                    crate::gait::loose_bird_id(id),
                    s.tick as f32 / 60.,
                    f32::from(speed),
                    0.65,
                );
                for step in steps.observe(&s, &strides).into_iter().flatten() {
                    assert_eq!(step.breed, 2);
                    count += 1;
                }
                assert!(steps.observe(&s, &strides).iter().all(Option::is_none));
            }
            assert_eq!(count > 0, audible);
        }
    }

    #[test]
    fn chase_audio_pans_to_the_shooters_side_of_the_screen() {
        use crate::scene::graphics;
        // A rider facing +Z has the shooter to their right. From a camera on the
        // opposite side of the duel the same shooter appears left of centre.
        let rider = Vec3::new(0., 1.8, -32.);
        let shot = rider + Vec3::X * 2.;
        let camera = rider + Vec3::new(1., 2., 5.);
        let view = Viewpoint::from_camera(graphics(camera), graphics(rider));
        assert!(view.position.distance(camera) < 0.0001);
        let look = (rider - camera).normalize();
        let right = Vec3::new(look.z, 0., -look.x);
        assert!((shot - camera).dot(right) < 0.);
        let (channels, _) = arena_stereo(peck_session::ArenaId::Coop, view, shot, 0.07);
        assert!(channels[0] > channels[1]);
    }

    #[test]
    fn pit_cover_softens_the_shot_and_preserves_its_direction() {
        let listen = |z| {
            let ear = Vec3::new(-21.4, 1.8, z);
            let source = Vec3::new(-17.3, 1.8, z);
            arena_stereo(
                peck_session::ArenaId::Coop,
                Viewpoint {
                    position: ear,
                    yaw: 0,
                },
                source,
                0.07,
            )
        };
        let (open, clear_cutoff) = listen(-54.);
        let (covered, wall_cutoff) = listen(-59.5);
        assert!(wall_cutoff < clear_cutoff);
        assert!(covered[1] > covered[0] && open[1] > open[0]);
        let energy = |levels, cutoff| {
            stereo_source(clip!("fire-seed-0", FIRE_RATE), levels, cutoff, 1., 1.)
                .map(|sample| sample * sample)
                .sum::<f32>()
        };
        let behind = energy(covered, wall_cutoff);
        let clear = energy(open, clear_cutoff);
        assert!(behind > 0. && behind < clear * 0.5);
        println!("Covered/open shotgun energy ratio {:.3}", behind / clear);
    }

    #[test]
    fn simultaneous_blasts_sound_once_across_skipped_snapshots() {
        let demo = |id, life_left| ObjectView {
            velocity: [0; 3],
            id,
            life_left,
            kind: ObjectKind::Explosion,
            livery: 0,
            xyz: [0; 3],
            yaw: 0,
        };
        let blasts = [demo(1, 12), demo(2, 23), demo(3, 24), demo(4, 24)];
        assert_eq!(
            new_blasts(&blasts, 100, 97)
                .map(|v| v.id)
                .collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert_eq!(new_blasts(&blasts, 100, 100).count(), 0);
        let next = blasts.map(|mut o| {
            o.life_left -= 1;
            o
        });
        assert_eq!(new_blasts(&next, 101, 100).count(), 0);
    }
    #[test]
    fn fire_variants_never_repeat_back_to_back() {
        let variants = Variants::new();
        for weapon in 0..6 {
            let mut last = None;
            let mut seen = [false; FIRE_VARIANTS];
            for _ in 0..1000 {
                let pick = variants.pick(weapon);
                assert!(pick < FIRE_VARIANTS);
                assert_ne!(Some(pick), last, "weapon {weapon} repeated variant {pick}");
                seen[pick] = true;
                last = Some(pick);
            }
            assert!(
                seen.iter().all(|&used| used),
                "weapon {weapon} skipped a variant"
            );
        }
        let mut state = 7;
        let mut last = None;
        for _ in 0..100 {
            let pick = next_variant(&mut state, last, 2);
            assert_ne!(Some(pick), last);
            last = Some(pick);
        }
    }

    #[test]
    fn fire_clips_are_wideband_one_shots() {
        let variants = Variants::new();
        let sound_clips = [
            fire_set!("laser"),
            fire_set!("egg"),
            fire_set!("seed"),
            fire_set!("zap"),
            fire_set!("peck"),
            fire_set!("sling"),
        ];
        for set in &sound_clips {
            for clip in set {
                assert_eq!((clip.channels(), clip.sample_rate()), (1, FIRE_RATE));
                let seconds = clip.total_duration().unwrap().as_secs_f32();
                assert!((0.3..1.5).contains(&seconds));
            }
        }
        assert!(variants.pick(0) < sound_clips[0].len());
    }

    #[test]
    fn music_stems_are_equal_stereo_loops() {
        let mut lengths = Vec::new();
        for bytes in STEM_FILES {
            let decoder = open_stem(bytes).expect("embedded stem opens");
            let samples: Vec<i16> = decoder.collect();
            lengths.push(samples.len());
            let seam = (0..2)
                .map(|c| (i32::from(samples[c]) - i32::from(samples[samples.len() - 2 + c])).abs())
                .max()
                .unwrap();
            assert!(seam < 655, "loop seam {seam} / 32768");
            let peak = samples.iter().map(|s| i32::from(*s).abs()).max().unwrap();
            assert!(peak < 29_000, "peak {peak} / 32768");
        }
        assert!(lengths.iter().all(|&len| len == lengths[0]));
        let frames = lengths[0] / 2;
        assert!(frames >= 120 * MUSIC_RATE as usize);
        assert_eq!(frames % 80_000, 0, "whole 144 bpm bars");
    }

    #[test]
    fn music_bed_streams_in_lockstep_and_wraps_seamlessly() {
        let gains: StemGains = Arc::new([const { AtomicU32::new(0) }; 4]);
        let mut bed = MusicBed::new(gains.clone()).unwrap();
        assert_eq!((bed.channels(), bed.sample_rate()), (2, MUSIC_RATE));
        assert!(bed.by_ref().take(64).all(|sample| sample == 0.));
        // The play stems only; the menu pad stays silent.
        for gain in &gains[..MENU_PAD] {
            gain.store(1f32.to_bits(), Ordering::Relaxed);
        }
        let total = open_stem(STEM_FILES[0]).unwrap().count();
        // Pass one with the gains settled, then the start of pass two: equal samples mean
        // all three decoders restarted together at the loop point.
        bed.level = [1., 1., 1., 0.];
        bed.goal = [1., 1., 1., 0.];
        let mut reference = MusicBed::new(gains).unwrap();
        reference.level = [1., 1., 1., 0.];
        reference.goal = [1., 1., 1., 0.];
        let head: Vec<f32> = reference.by_ref().take(4_000).collect();
        let pass_two: Vec<f32> = bed.by_ref().skip(total - 64).take(4_000).collect();
        assert_eq!(pass_two.len(), 4_000);
        for (a, b) in head.iter().zip(&pass_two) {
            assert!((a - b).abs() < 1e-6, "second pass differs: {a} vs {b}");
        }
    }

    // ---- the crowd

    fn decode(bytes: &'static [u8]) -> (u16, Vec<f32>) {
        let decoder = Decoder::new(Cursor::new(bytes)).expect("embedded Ogg opens");
        assert_eq!(decoder.sample_rate(), MUSIC_RATE);
        (
            decoder.channels(),
            decoder.map(|s| f32::from(s) / 32768.).collect(),
        )
    }

    fn match_frame() -> Snapshot {
        let game = peck_session::Game::new(
            peck_session::Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut frame = game.broadcast_frame(1001).unwrap();
        frame.tick = 1000;
        frame.practice = false;
        frame.outcome = None;
        frame
    }

    #[test]
    fn the_redline_whine_follows_your_speed_or_a_close_rivals() {
        let mut frame = match_frame();
        frame.own.kit.foot_ticks = 0;
        frame.own.vel = Vec3::Z * 20.;
        for other in &mut frame.others {
            other.speed = 0;
        }
        assert_eq!(redline_whine(&frame), (0., 0.), "a gallop is quiet");
        frame.own.vel = Vec3::Z * peck_session::MAX_RIDE_SPEED;
        assert_eq!(redline_whine(&frame), (1., 1.), "flat out");
        frame.own.vel = Vec3::ZERO;
        let rival = &mut frame.others[0];
        rival.mounted = true;
        rival.speed = 34 * 7;
        rival.xyz = peck_session::pack(frame.own.pos + Vec3::X * 17.5);
        let (level, pitch) = redline_whine(&frame);
        assert!(
            (level - 0.25).abs() < 0.02 && pitch > 0.3,
            "{level} {pitch}"
        );
        frame.others[0].xyz = peck_session::pack(frame.own.pos + Vec3::X * 40.);
        assert_eq!(redline_whine(&frame).0, 0., "too far to hear");
    }

    fn record(seq: u32, tick: u32, killer: u64, victim: u64, flags: u8) -> KillRecord {
        KillRecord {
            seq,
            tick,
            killer,
            victim,
            killer_rider: 0,
            victim_rider: 0,
            weapon: Weapon::Laser,
            flags,
            speed: 0,
            distance: 100,
        }
    }

    fn feed<'a>(
        kills: &'a [KillRecord],
        started: Option<u32>,
        scores: &'a [ScoreEntry],
    ) -> CrowdFeed<'a> {
        CrowdFeed {
            kills,
            started,
            heat_ticks: None,
            scores,
        }
    }

    /// A director that has already seen the opening frame of a match, so only news counts.
    fn primed_crowd(frame: &Snapshot, started: Option<u32>) -> Crowd {
        let mut crowd = Crowd::new(7);
        assert!(
            crowd
                .observe(0., frame, &feed(&[], started, &[]), false, true)
                .is_none()
        );
        crowd
    }

    fn windows(samples: &[f32], size: usize, step: usize) -> impl Iterator<Item = f32> + '_ {
        (0..samples.len().saturating_sub(size))
            .step_by(step)
            .map(move |at| samples[at..at + size].iter().map(|x| x * x).sum::<f32>() / size as f32)
    }

    #[test]
    fn the_crowd_kit_and_venue_beds_are_well_formed() {
        for (arena, kit) in CROWD_KIT.iter().enumerate() {
            for (reaction, variants) in kit.iter().enumerate() {
                assert_eq!(variants.len(), CROWD_VARIANTS);
                for bytes in variants {
                    let (channels, samples) = decode(bytes);
                    let seconds = samples.len() as f32 / MUSIC_RATE as f32;
                    assert_eq!(channels, 1, "arena {arena} reaction {reaction}");
                    assert!((0.8..12.).contains(&seconds), "{seconds} s");
                    let peak = samples.iter().fold(0f32, |m, x| m.max(x.abs()));
                    assert!(peak < 0.89, "peak {peak}");
                }
            }
        }
        for (arena, bytes) in VENUE_BEDS.iter().enumerate() {
            let (channels, samples) = decode(bytes);
            let seconds = samples.len() as f32 / 2. / MUSIC_RATE as f32;
            assert_eq!(channels, 2);
            assert!(
                (48. ..=64.).contains(&seconds),
                "bed {arena} lasts {seconds} s"
            );
            let seam = (0..2)
                .map(|c| (samples[c] - samples[samples.len() - 2 + c]).abs())
                .fold(0., f32::max);
            assert!(seam < 0.02, "bed {arena} seam {seam}");
        }
        let mut looped = OggLoop::new(VENUE_BEDS[0]).unwrap();
        let total = decode(VENUE_BEDS[0]).1.len();
        assert_eq!(looped.by_ref().skip(total - 8).take(4_000).count(), 4_000);
    }

    #[test]
    fn a_frag_makes_the_crowd_swell_by_six_decibels_within_half_a_second() {
        let frame = match_frame();
        for arena in 0..3 {
            let (_, bed) = decode(VENUE_BEDS[arena]);
            // Compare with the bed at its loudest typical moment, at standstill.
            let size = MUSIC_RATE as usize / 2;
            let mut levels: Vec<f32> = windows(&bed, size * 2, size).collect();
            levels.sort_by(f32::total_cmp);
            let bed_power = levels[levels.len() * 9 / 10] * BED_GAIN * BED_GAIN;
            // The weakest frag cheer: a rival fragging a rival.
            let kills = [record(0, 990, 1002, 1003, 0)];
            for variant in 0..CROWD_VARIANTS {
                let (mut crowd, cue) = (1u32..)
                    .map(|seed| {
                        let mut crowd = Crowd::new(seed);
                        crowd.observe(0., &frame, &feed(&[], None, &[]), false, true);
                        let cue = crowd
                            .observe(1., &frame, &feed(&kills, None, &[]), false, true)
                            .expect("a frag draws a cheer");
                        (crowd, cue)
                    })
                    .find(|(_, cue)| cue.variant == variant)
                    .unwrap();
                assert_eq!(cue.reaction, Reaction::Cheer);
                // Through the real source chain, with the action behind the listener so the
                // low-pass is at its darkest (the stereo image is unit power, so one sample
                // of the interleaved pair carries the mono power).
                let behind = Cue {
                    focus: Some(Vec3::new(0., 0., -20.)),
                    ..cue
                };
                let view = Viewpoint {
                    position: Vec3::new(0., 1.8, 0.),
                    yaw: 0,
                };
                let map = ArenaId::ORIGINAL[arena];
                let source = reaction_source(map, &behind, view).unwrap();
                assert_eq!(source.channels(), 2);
                let first: Vec<f32> = source.take(MUSIC_RATE as usize).collect();
                let reaction_power = windows(&first, 9_600, 960).fold(0f32, f32::max)
                    * reaction_volume(1., cue.level).powi(2);
                let mut duck = 1.;
                for step in 1..=50 {
                    duck = crowd.duck(1. + step as f32 * 0.01);
                }
                let rise = 10. * ((bed_power * duck * duck + reaction_power) / bed_power).log10();
                assert!(
                    rise >= 6.,
                    "arena {arena} variant {variant}: bed {bed_power} reaction {reaction_power} duck {duck} rises {rise:.1} dB"
                );
            }
        }
    }

    #[test]
    fn the_bed_ducks_quickly_under_a_reaction_and_recovers_slowly() {
        let frame = match_frame();
        let mut crowd = primed_crowd(&frame, None);
        let kills = [record(0, 990, 1002, 1003, 0)];
        let cue = crowd
            .observe(10., &frame, &feed(&kills, None, &[]), false, true)
            .unwrap();
        assert_eq!(cue.reaction, Reaction::Cheer);
        crowd.duck_clock = 10.;
        let mut at = 10.;
        let mut ducked = 1.;
        while at < 10.3 {
            at += 0.02;
            ducked = crowd.duck(at);
        }
        assert!(ducked < 0.62, "{ducked}");
        while at < 14. {
            at += 0.02;
            ducked = crowd.duck(at);
        }
        assert!((0.62..0.99).contains(&ducked), "still recovering: {ducked}");
        while at < 30. {
            at += 0.02;
            ducked = crowd.duck(at);
        }
        assert!(ducked > 0.99, "{ducked}");
    }

    #[test]
    fn variants_never_repeat_back_to_back_and_all_get_used() {
        let mut frame = match_frame();
        let mut crowd = primed_crowd(&frame, None);
        let mut kills = Vec::new();
        let mut last: [Option<usize>; 6] = Default::default();
        let mut seen = [[false; CROWD_VARIANTS]; 6];
        for i in 0..400u32 {
            // Every fourth record is the player's own death or an unseat, for the other types.
            let (killer, victim, flags) = match i % 4 {
                0 => (1002, 1003, 0),
                1 => (1002, 1001, 0),
                2 => (1002, 1003, peck_session::kill_flags::UNSEAT),
                _ => (1001, 1003, 0),
            };
            // Ten seconds apart, so no chain of frags forms.
            frame.tick = 1000 + 600 * i;
            let mut kill = record(i, frame.tick - 10, killer, victim, flags);
            if i % 4 == 3 {
                // A peck finish is a medal: the crowd roars.
                kill.weapon = Weapon::Peck;
            }
            kills.push(kill);
            let cue = crowd.observe(
                10. * i as f32 + 10.,
                &frame,
                &feed(&kills, None, &[]),
                false,
                true,
            );
            if let Some(cue) = cue {
                let index = cue.reaction as usize;
                assert_ne!(
                    last[index],
                    Some(cue.variant),
                    "{:?} repeated",
                    cue.reaction
                );
                last[index] = Some(cue.variant);
                seen[index][cue.variant] = true;
            }
        }
        for reaction in [
            Reaction::Cheer,
            Reaction::Roar,
            Reaction::Gasp,
            Reaction::Groan,
        ] {
            assert!(
                seen[reaction as usize].iter().all(|&used| used),
                "{reaction:?} never used every variant"
            );
        }
    }

    #[test]
    fn reactions_are_rate_limited_and_never_stack() {
        let frame = match_frame();
        let mut crowd = primed_crowd(&frame, None);
        // Eight frags in one frame make one reaction.
        let burst: Vec<_> = (0..8).map(|i| record(i, 990, 1002, 1003, 0)).collect();
        let first = crowd.observe(5., &frame, &feed(&burst, None, &[]), false, true);
        assert!(first.is_some());
        // A frag every 0.25 s for ten seconds: the crowd takes only some of them.
        let mut kills = burst;
        let mut accepted = vec![(5., first.unwrap())];
        for i in 0..40u32 {
            let now = 5.25 + i as f32 * 0.25;
            kills.push(record(8 + i, 990, 1002, 1003, 0));
            if let Some(cue) = crowd.observe(now, &frame, &feed(&kills, None, &[]), false, true) {
                accepted.push((now, cue));
            }
        }
        assert!(accepted.len() <= 6, "{} reactions in 10 s", accepted.len());
        for pair in accepted.windows(2) {
            let (before, after) = (&pair[0], &pair[1]);
            let gap = after.0 - before.0;
            assert!(
                gap >= 0.7 * before.1.reaction.seconds()
                    || after.1.reaction.priority() > before.1.reaction.priority(),
                "{:?} then {:?} only {gap} s later",
                before.1.reaction,
                after.1.reaction
            );
            if before.1.reaction == after.1.reaction {
                assert!(gap >= before.1.reaction.cooldown());
            }
        }
    }

    #[test]
    fn each_event_draws_its_own_reaction() {
        let frame = match_frame();
        let react = |records: &[KillRecord]| {
            let mut crowd = primed_crowd(&frame, None);
            crowd
                .observe(10., &frame, &feed(records, None, &[]), false, true)
                .map(|c| (c.reaction, c.level))
        };
        let frag = |k, v| record(0, 990, k, v, 0);
        assert_eq!(react(&[frag(1002, 1003)]).unwrap().0, Reaction::Cheer);
        assert_eq!(react(&[frag(1002, 1001)]).unwrap().0, Reaction::Groan);
        let unseat = record(0, 990, 1002, 1003, peck_session::kill_flags::UNSEAT);
        assert_eq!(react(&[unseat]).unwrap().0, Reaction::Gasp);
        // First Blood is a medal: the player's first frag of the match roars.
        assert_eq!(react(&[frag(1001, 1003)]).unwrap().0, Reaction::Roar);
        // A rival's plain frag does not; their double frag does.
        let rival = [record(0, 900, 1002, 1003, 0), record(1, 960, 1002, 1004, 0)];
        let mut crowd = primed_crowd(&frame, None);
        let first = crowd.observe(10., &frame, &feed(&rival[..1], None, &[]), false, true);
        assert_eq!(first.unwrap().reaction, Reaction::Cheer);
        let second = crowd.observe(20., &frame, &feed(&rival, None, &[]), false, true);
        assert_eq!(second.unwrap().reaction, Reaction::Roar);
        // History in the records when the crowd first looks is not news.
        let mut crowd = Crowd::new(3);
        let old = [frag(1002, 1003)];
        assert!(
            crowd
                .observe(1., &frame, &feed(&old, None, &[]), false, true)
                .is_none()
        );
        assert!(
            crowd
                .observe(30., &frame, &feed(&old, None, &[]), false, true)
                .is_none()
        );
        // Records already old when they reach the crowd are skipped too.
        let stale = [old[0], record(1, 1, 1002, 1003, 0)];
        assert!(
            crowd
                .observe(40., &frame, &feed(&stale, None, &[]), false, true)
                .is_none()
        );
        // A near miss gasps.
        let mut crowd = primed_crowd(&frame, None);
        let cue = crowd.observe(10., &frame, &feed(&[], None, &[]), true, true);
        assert_eq!(cue.unwrap().reaction, Reaction::Gasp);
    }

    #[test]
    fn the_match_clock_and_standings_raise_a_chant_and_the_end_brings_applause() {
        let mut frame = match_frame();
        let started = frame.tick;
        let mut crowd = primed_crowd(&frame, Some(started));
        let level = |frags| {
            [1001, 1002].map(|id| ScoreEntry {
                id,
                frags,
                rider: 0,
                team: 0,
            })
        };
        // Mid-match, far apart: calm.
        frame.tick = started + 1000;
        let scores = level(1);
        assert!(
            crowd
                .observe(1., &frame, &feed(&[], Some(started), &scores), false, true)
                .is_none()
        );
        assert_eq!(crowd.intensity, 0.);
        // Fifteen seconds left: one chant, rising tension.
        frame.tick = started + MATCH_TICKS - FINALE_TICKS + 1;
        let cue = crowd.observe(2., &frame, &feed(&[], Some(started), &scores), false, true);
        assert_eq!(cue.unwrap().reaction, Reaction::Chant);
        frame.tick = started + MATCH_TICKS - 5 * HZ;
        assert!(
            crowd
                .observe(40., &frame, &feed(&[], Some(started), &scores), false, true)
                .is_none()
        );
        assert!(crowd.intensity > 0.6);
        // A close score late on chants once too.
        frame.tick = started + 5000;
        let mut crowd = primed_crowd(&frame, Some(started));
        let close = [
            ScoreEntry {
                id: 1001,
                frags: 22,
                rider: 0,
                team: 0,
            },
            ScoreEntry {
                id: 1002,
                frags: 21,
                rider: 0,
                team: 0,
            },
        ];
        let cue = crowd.observe(1., &frame, &feed(&[], Some(started), &close), false, true);
        assert_eq!(cue.unwrap().reaction, Reaction::Chant);
        assert!(crowd.intensity >= 0.6);
        assert!(
            crowd
                .observe(30., &frame, &feed(&[], Some(started), &close), false, true)
                .is_none()
        );
        // The final whistle: applause once, even from the results page (no longer active).
        frame.outcome = Some(1001);
        let cue = crowd.observe(60., &frame, &feed(&[], Some(started), &close), false, false);
        assert_eq!(cue.unwrap().reaction, Reaction::Applause);
        assert!(
            crowd
                .observe(
                    200.,
                    &frame,
                    &feed(&[], Some(started), &close),
                    false,
                    false
                )
                .is_none()
        );
        // Opening a finished match straight on the results page is silent.
        let mut crowd = Crowd::new(1);
        assert!(
            crowd
                .observe(1., &frame, &feed(&[], Some(started), &close), false, false)
                .is_none()
        );
    }

    #[test]
    fn a_cake_steal_draws_a_roar_and_a_take_from_the_spawn_does_not() {
        use peck_session::{CakeEvent, CakeEventKind, CakeView};
        let mut frame = match_frame();
        let event = |seq, tick, kind| CakeEvent {
            seq,
            tick,
            kind,
            rider: 1002,
            character: 0,
            pos: Vec3::new(10., 0., 10.),
        };
        frame.cake = Some(CakeView {
            events: vec![event(0, 990, CakeEventKind::Take)],
            ..Default::default()
        });
        let mut crowd = primed_crowd(&frame, None);
        frame.tick += 1;
        frame.cake.as_mut().unwrap().events = vec![
            event(0, 990, CakeEventKind::Take),
            event(1, frame.tick, CakeEventKind::Take),
        ];
        assert!(
            crowd
                .observe(1., &frame, &feed(&[], None, &[]), false, true)
                .is_none()
        );
        frame.tick += 1;
        frame
            .cake
            .as_mut()
            .unwrap()
            .events
            .push(event(2, frame.tick, CakeEventKind::Steal));
        let cue = crowd
            .observe(2., &frame, &feed(&[], None, &[]), false, true)
            .expect("a steal is news");
        assert_eq!(cue.reaction, Reaction::Roar);
        assert_eq!(cue.focus, Some(Vec3::new(10., 0., 10.)));
    }

    #[test]
    fn a_cup_heat_chants_in_its_last_seconds_and_applauds_when_its_clock_runs_out() {
        let mut frame = match_frame();
        let heat = 90 * HZ;
        let heat_feed = || CrowdFeed {
            kills: &[],
            started: Some(0),
            heat_ticks: Some(heat),
            scores: &[],
        };
        frame.tick = 100;
        let mut crowd = Crowd::new(5);
        assert!(
            crowd
                .observe(0., &frame, &heat_feed(), false, true)
                .is_none()
        );
        frame.tick = 1000;
        assert!(
            crowd
                .observe(1., &frame, &heat_feed(), false, true)
                .is_none()
        );
        // The heat is only 90 s long, not ten minutes: its last 15 s draw the chant.
        frame.tick = heat - FINALE_TICKS + 1;
        let cue = crowd.observe(2., &frame, &heat_feed(), false, true);
        assert_eq!(cue.unwrap().reaction, Reaction::Chant);
        assert!(crowd.intensity > 0.);
        // It ends on the clock with no outcome, and the page has moved on (not active).
        frame.tick = heat;
        assert!(frame.outcome.is_none());
        let cue = crowd.observe(30., &frame, &heat_feed(), false, false);
        assert_eq!(cue.unwrap().reaction, Reaction::Applause);
        assert!(
            crowd
                .observe(31., &frame, &heat_feed(), false, false)
                .is_none()
        );
    }

    #[test]
    fn volume_sliders_scale_the_bed_and_the_reactions() {
        let mut cfg = Settings::default();
        cfg.master_volume = 1.;
        cfg.ambience = 0.5;
        let base = crowd_ambience(&cfg);
        assert_eq!(base, 0.5);
        assert_eq!(bed_volume(base, 0., 1., 0.), 0.5 * BED_GAIN);
        assert!(bed_volume(base, 30., 1., 0.) < bed_volume(base, 0., 1., 0.));
        assert!(bed_volume(base, 0., 1., 1.) > bed_volume(base, 0., 1., 0.));
        assert!(bed_volume(base, 0., 0.5, 0.) < bed_volume(base, 0., 1., 0.));
        assert_eq!(reaction_volume(base, 1.), 0.5 * REACTION_GAIN);
        assert!(reaction_volume(base, 0.5) < reaction_volume(base, 1.));
        // Master volume scales both; zero ambience or zero master silences both.
        cfg.master_volume = 0.5;
        assert_eq!(crowd_ambience(&cfg), 0.25);
        cfg.ambience = 0.;
        assert_eq!(bed_volume(crowd_ambience(&cfg), 0., 1., 1.), 0.);
        assert_eq!(reaction_volume(crowd_ambience(&cfg), 1.), 0.);
        cfg.ambience = 1.;
        cfg.master_volume = 0.;
        assert_eq!(reaction_volume(crowd_ambience(&cfg), 1.), 0.);
        // The effects and race-call sliders do not touch the crowd.
        cfg.master_volume = 1.;
        cfg.ambience = 0.5;
        cfg.volume = 0.;
        cfg.voice = 0.;
        assert_eq!(crowd_ambience(&cfg), 0.5);
        // Out-of-range settings are clamped.
        cfg.ambience = 7.;
        assert_eq!(crowd_ambience(&cfg), 1.);
    }

    #[test]
    fn reactions_lean_toward_the_nearest_stand_without_losing_loudness() {
        let facing_north = Viewpoint {
            position: Vec3::new(40., 1.8, 0.),
            yaw: 0,
        };
        let focus = Some(Vec3::new(50., 0., 10.));
        let (levels, _) = crowd_stereo(ArenaId::Coop, facing_north, focus);
        assert!(
            levels[1] > levels[0],
            "the stand is to the right: {levels:?}"
        );
        let power = (levels[0].powi(2) + levels[1].powi(2)) / 2.;
        assert!((power - 1.).abs() < 1e-4);
        let turned = Viewpoint {
            yaw: i16::MIN,
            ..facing_north
        };
        let (levels, _) = crowd_stereo(ArenaId::Coop, turned, focus);
        assert!(
            levels[0] > levels[1],
            "turned round it is on the left: {levels:?}"
        );
        let stand = nearest_stand(ArenaId::Coop, Vec3::new(0., 0., 200.)).unwrap();
        assert_eq!(stand.z, 40.);
        let xl = ArenaId::CoopXl;
        assert_eq!(venue_index(xl), venue_index(ArenaId::Coop));
        let far = nearest_stand(xl, Vec3::new(0., 0., 200.)).unwrap();
        assert!(far.distance(xl.scale_xz(stand)) < 1e-4);
        assert!(nearest_stand(ArenaId::Thornwatch, Vec3::ZERO).is_none());
        // In Red Gorge the crowd leans toward the nearest rodeo bleacher.
        let north_east = nearest_stand(ArenaId::RedGorge, Vec3::new(60., 0., -95.)).unwrap();
        assert!(north_east.x > 70. && north_east.z < -90., "{north_east}");
    }

    #[test]
    fn one_shot_clips_start_and_end_silent_without_full_swing_spikes() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/audio");
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            if path.extension().is_none_or(|e| e != "pcm")
                || ["wind", "belly-slide"].contains(&name.as_str())
            {
                continue;
            }
            let rate = if name.starts_with("fire-") {
                FIRE_RATE
            } else {
                24000
            };
            let s = oneshot(samples(&std::fs::read(&path).unwrap()), rate);
            if s.is_empty() {
                continue;
            }
            assert!(
                s[0].abs() < 0.01 && s[s.len() - 1].abs() < 0.01,
                "{name} clicks at an end"
            );
            let step = s.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max);
            assert!(step < 0.6, "{name} jumps {step} between samples");
        }
    }

    #[test]
    fn the_master_soft_clip_is_transparent_when_quiet_and_never_reaches_full_scale() {
        for x in [0., 0.1, -0.5, 0.79, -0.8] {
            assert_eq!(soft_clip(x), x);
        }
        // Continuous and monotonic through the knee, odd-symmetric, bounded by the ceiling.
        let mut last = -1.;
        for i in -4000..=4000 {
            let x = i as f32 * 0.001;
            let y = soft_clip(x);
            assert!(y >= last && y.abs() < 1., "{x} -> {y}");
            assert_eq!(soft_clip(-x), -y);
            last = y;
        }
        assert!(soft_clip(1000.) <= SOFT_CEILING);
        // Worst case: every slider at maximum, a roar on top of music, the bed, wind and a
        // volley of effects, each at its full-scale peak.
        let mut cfg = Settings::default();
        (
            cfg.master_volume,
            cfg.music,
            cfg.ambience,
            cfg.volume,
            cfg.voice,
        ) = (1., 1., 1., 1., 1.);
        let ambience = crowd_ambience(&cfg);
        let stack = reaction_volume(ambience, 1.) * 0.89 // loudest kit peak
            + bed_volume(ambience, 0., 1., 1.)
            + ambience * 0.78 // wind
            + cfg.effects_volume() * 0.11 * 0.6 * 1.35 // redline whine, both partials
            + 0.42 + 0.44 // the loudest music stems
            + 6. * cfg.effects_volume() * 0.65; // six overlapping effects
        assert!(stack > 3., "the stack really overloads: {stack}");
        let mut loud = SoftClip(SamplesBuffer::new(
            1,
            48000,
            vec![stack, -stack, 0.5 * stack],
        ));
        assert!(loud.by_ref().all(|y| y.abs() < 1.));
        // Default-slider peaks sit below the knee, so they pass bit for bit.
        let quiet = reaction_volume(crowd_ambience(&Settings::default()), 1.) * 0.89;
        assert!(quiet < SOFT_KNEE);
        assert_eq!(soft_clip(quiet), quiet);
    }
}
