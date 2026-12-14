//! How a bird and rider standing for the camera fill their time, on Home and
//! the podium. Each rider keeps their own time, so no two move together.
//! Presentation only and a pure function of the rider and the clock.

/// One moment of a standing bird.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Idle {
    /// The clock the authored stance plays on: this bird's own pace and start.
    pub clock: f32,
    /// The head turned to one side, radians.
    pub turn: f32,
    /// The head lowered (positive) or raised, radians.
    pub dip: f32,
    /// The head cocked over, radians.
    pub tilt: f32,
    /// Weight carried to one side, metres.
    pub sway: f32,
    /// A shuffle forward or back, metres.
    pub shuffle: f32,
    /// Leg speed while taking those steps, m/s. Zero when stood still.
    pub step: f32,
    /// Where the rider is looking, radians from the bird's heading.
    pub look: f32,
}

/// A steady number in 0..1 for a rider, a purpose and a turn.
fn random(id: u64, purpose: u64, turn: u64) -> f32 {
    let mut z = id
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        .wrapping_add(purpose.wrapping_mul(0xBF58_476D_1CE4_E5B9))
        .wrapping_add(turn.wrapping_mul(0x94D0_49BB_1331_11EB));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((z ^ (z >> 31)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Holds one choice in -1..1, then eases to the next, on this rider's beat.
fn wander(id: u64, purpose: u64, clock: f32) -> f32 {
    let period = 1.8 + 2.2 * random(id, purpose, 0);
    let t = clock.max(0.) / period + random(id, purpose, 1) * 16.;
    let turn = t as u64;
    let choice = |turn| random(id, purpose, turn + 2) * 2. - 1.;
    let ease = ((t.fract() - 0.65) / 0.35).clamp(0., 1.);
    let ease = ease * ease * (3. - 2. * ease);
    choice(turn) + (choice(turn + 1) - choice(turn)) * ease
}

/// `calm` is reduced motion: smaller movements and no steps, still unmatched.
pub fn idle(id: u64, clock: f32, calm: bool) -> Idle {
    let amount = if calm { 0.35 } else { 1. };
    // A few steps now and then: out and back, so nobody drifts off their mark.
    let period = 5. + 4. * random(id, 20, 0);
    let since = (clock.max(0.) + period * random(id, 20, 1)) % period;
    let stepping = !calm && since < 1.2;
    let way = if random(id, 21, 0) < 0.5 { -1. } else { 1. };
    let shuffle = if stepping {
        way * 0.16 * (std::f32::consts::PI * since / 1.2).sin()
    } else {
        0.
    };
    Idle {
        clock: clock * (0.75 + 0.5 * random(id, 1, 0)) + 10. * random(id, 2, 0),
        turn: 0.5 * amount * wander(id, 3, clock),
        dip: 0.22 * amount * wander(id, 4, clock),
        tilt: 0.16 * amount * wander(id, 5, clock),
        sway: 0.05 * amount * wander(id, 6, clock),
        shuffle,
        step: if stepping { 1.4 } else { 0. },
        look: 0.9 * amount * wander(id, 7, clock),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standing_birds_never_move_in_step() {
        for calm in [false, true] {
            for (a, b) in [(1001, 1002), (1002, 1003), (1, 2)] {
                let alike = (0..600)
                    .map(|frame| frame as f32 / 30.)
                    .filter(|&t| {
                        let (x, y) = (idle(a, t, calm), idle(b, t, calm));
                        (x.turn - y.turn).abs() < 0.02 && (x.dip - y.dip).abs() < 0.02
                    })
                    .count();
                assert!(alike < 90, "{a} and {b} matched in {alike} of 600 frames");
            }
        }
    }

    #[test]
    fn motion_is_smooth_bounded_and_steps_end_where_they_began() {
        let mut stepped = false;
        let mut last = idle(1001, 0., false);
        for frame in 1..3600 {
            let now = idle(1001, frame as f32 / 60., false);
            assert!((now.turn - last.turn).abs() < 0.08, "frame {frame}");
            assert!((now.shuffle - last.shuffle).abs() < 0.02, "frame {frame}");
            assert!(now.turn.abs() <= 0.5 && now.shuffle.abs() <= 0.161);
            stepped |= now.step > 0.;
            last = now;
        }
        assert!(stepped);
        assert_eq!(idle(1001, 12., true).step, 0.);
        assert_eq!(idle(1001, 12., false), idle(1001, 12., false));
    }
}
