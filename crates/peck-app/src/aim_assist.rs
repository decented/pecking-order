//! Gamepad aiming: a turn boost at full stick and, unless switched off,
//! slowdown and follow on a visible rival.
//!
//! Everything here shapes the camera's yaw and pitch before they become
//! `Input`, so the authority, recordings and replays see only the resulting
//! aim. Mouse aim never passes through it.
//! - **Turn boost.** Holding the look stick past [`BOOST_TILT`] for
//!   [`BOOST_DELAY`] ramps yaw speed up to [`BOOST_MAX`]× over
//!   [`BOOST_RAMP`], so a half turn takes about 0.6 s instead of 1.1 s.
//! - **Slowdown.** With the reticle on a rival, the stick turns at
//!   [`SLOWDOWN`] of its rate, so a small correction stays on target. A stick
//!   moving with the rival's sweep is not slowed.
//! - **Follow.** While the player steers the stick and the reticle stays on
//!   the same rival, the camera carries [`FOLLOW`] of that rival's angular
//!   motion. A rider crossing at 30 m/s at 10 m sweeps about 3 rad/s, past
//!   what the stick alone can turn.
//!
//! Rivals count when they are alive, not on the viewer's team, within
//! [`RANGE`] and in clear sight of the viewer's eye.
use glam::{Vec2, Vec3};
use peck_session::{ScoreEntry, Snapshot};

pub const BOOST_TILT: f32 = 0.92;
pub const BOOST_DELAY: f32 = 0.12;
pub const BOOST_RAMP: f32 = 0.25;
pub const BOOST_MAX: f32 = 2.2;
pub const SLOWDOWN: f32 = 0.55;
pub const FOLLOW: f32 = 0.5;
pub const RANGE: f32 = 80.;
/// Base stick rates in radians per second at sensitivity 1.
const YAW_RATE: f32 = 2.8;
const PITCH_RATE: f32 = 1.9;

/// A rival's direction from the viewer's eye and how wide it looks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub id: u64,
    pub yaw: f32,
    pub pitch: f32,
    /// Half-width of the assist cone around the rival, in radians.
    pub cone: f32,
}

/// Yaw and pitch, in the camera's convention, that look along `d`.
fn angles(d: Vec3) -> (f32, f32) {
    let yaw = d.x.atan2(d.z);
    let pitch = (d.y / d.length().max(1e-4)).clamp(-1., 1.).asin();
    (yaw, pitch)
}

fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// Rivals the assist may use in `s`, for a viewer whose team is in `scores`.
pub fn targets(s: &Snapshot, scores: &[ScoreEntry]) -> Vec<Target> {
    if s.practice || s.own.hp <= 0 {
        return Vec::new();
    }
    let team = |id: u64| {
        scores
            .iter()
            .find(|e| e.id == id)
            .and_then(ScoreEntry::team)
    };
    let own_team = team(s.id);
    let eye = s.own.eye();
    s.others
        .iter()
        .filter(|r| r.id != s.id && r.id != crate::ghost::GHOST_ID && r.hp > 0)
        .filter(|r| own_team.is_none() || team(r.id) != own_team)
        .filter_map(|r| {
            let chest = r.position() + Vec3::Y * r.motion.eye_height(r.mounted) * 0.75;
            let to = chest - eye;
            let distance = to.length();
            if !(1.5..=RANGE).contains(&distance) {
                return None;
            }
            // Walls and terrain hide a rival from the assist.
            if let Some((t, _)) = s.arena.map.trace(eye, to, 0., 0.)
                && t < 0.97
            {
                return None;
            }
            let (yaw, pitch) = angles(to);
            // A rider's body is about a metre across; allow a little more.
            let cone = (1.1 / distance).atan() + 0.02;
            Some(Target {
                id: r.id,
                yaw,
                pitch,
                cone,
            })
        })
        .collect()
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Assist {
    held: f32,
    last: Option<Target>,
    /// Carry very fine stick motion that rounded away at the current angle.
    remainder: Vec2,
}

impl Assist {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    /// The rival the reticle rests on, if any.
    fn on_target(yaw: f32, pitch: f32, targets: &[Target]) -> Option<Target> {
        targets
            .iter()
            .copied()
            .map(|t| {
                let off = Vec2::new(wrap(t.yaw - yaw), t.pitch - pitch).length() / t.cone;
                (t, off)
            })
            .filter(|(_, off)| *off <= 1.)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(t, _)| t)
    }
    /// Apply the signed vertical scale only to manual pitch. Follow uses
    /// the original shaped stick magnitude and the rival's actual motion.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        look: Vec2,
        yaw: &mut f32,
        pitch: &mut f32,
        targets: &[Target],
        sensitivity: f32,
        pitch_scale: f32,
        assist: bool,
        dt: f32,
    ) {
        if !look.is_finite() || !dt.is_finite() || dt <= 0. {
            self.reset();
            return;
        }
        if look.x.abs() >= BOOST_TILT {
            self.held += dt;
        } else {
            self.held = 0.;
        }
        let ramp = ((self.held - BOOST_DELAY) / BOOST_RAMP).clamp(0., 1.);
        let boost = 1. + (BOOST_MAX - 1.) * ramp * ramp * (3. - 2. * ramp);
        let target = assist
            .then(|| Self::on_target(*yaw, *pitch, targets))
            .flatten();
        // The rival's sweep since last tick, if the reticle stayed on it.
        let sweep = match (target, self.last) {
            (Some(now), Some(before)) if now.id == before.id => {
                Some((wrap(now.yaw - before.yaw), now.pitch - before.pitch))
            }
            _ => None,
        };
        // Slowdown helps fine corrections. A deliberate full-tilt turn sweeps
        // past rivals unhindered, and a stick already chasing the rival's
        // sweep isn't held back.
        let chasing = sweep.is_some_and(|(dy, _)| dy * look.x > 0.);
        let slow = if target.is_some() && self.held == 0. && !chasing {
            SLOWDOWN
        } else {
            1.
        };
        let mut d_yaw = look.x * YAW_RATE * sensitivity * dt * boost * slow;
        let mut d_pitch = look.y * PITCH_RATE * sensitivity * dt * pitch_scale * slow;
        if let Some((dy, dp)) = sweep
            && look.length() > 0.15
        {
            d_yaw += FOLLOW * dy;
            d_pitch += FOLLOW * dp;
        }
        self.last = target;
        let advance = |angle: f32, delta: f32, remainder: &mut f32| {
            let step = delta + *remainder;
            let next = angle + step;
            // For sub-precision inputs carry the signed error, including
            // overshoot when the accumulated step finally moves the view.
            *remainder = if delta.abs() < angle.abs() * f32::EPSILON {
                step - (next - angle)
            } else {
                0.
            };
            next
        };
        *yaw = advance(*yaw, d_yaw, &mut self.remainder.x).rem_euclid(std::f32::consts::TAU);
        *pitch = advance(*pitch, d_pitch, &mut self.remainder.y).clamp(-1.48, 1.48);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DT: f32 = 1. / 60.;

    fn turn(seconds: f32, look: Vec2, targets: &[Target], assist: bool) -> (f32, f32) {
        let mut a = Assist::default();
        let (mut yaw, mut pitch) = (0., 0.);
        for _ in 0..(seconds / DT).round() as usize {
            a.step(look, &mut yaw, &mut pitch, targets, 1., 1., assist, DT);
        }
        (wrap(yaw), pitch)
    }

    #[test]
    fn fine_look_accumulates_even_when_one_tick_rounds_away() {
        let mut assist = Assist::default();
        let (mut yaw, mut pitch) = (5., 1.);
        for _ in 0..120 {
            assist.step(
                Vec2::splat(1e-6),
                &mut yaw,
                &mut pitch,
                &[],
                0.2,
                0.25,
                false,
                DT,
            );
        }
        assert_eq!(yaw, 5. + 2. * 1e-6 * YAW_RATE * 0.2);
        assert_eq!(pitch, 1. + 2. * 1e-6 * PITCH_RATE * 0.2 * 0.25);
    }

    #[test]
    fn vertical_scale_neither_triggers_nor_disables_follow() {
        for (tilt, scale, expected) in [(0.1, 2., 0.), (0.2, -0.25, 0.02 * FOLLOW)] {
            let mut assist = Assist::default();
            let (mut yaw, mut pitch) = (0., 0.);
            for angle in [0., 0.02] {
                let target = Target {
                    id: 1,
                    yaw: angle,
                    pitch: 0.,
                    cone: 0.1,
                };
                assist.step(
                    Vec2::Y * tilt,
                    &mut yaw,
                    &mut pitch,
                    &[target],
                    1.,
                    scale,
                    true,
                    DT,
                );
            }
            assert!((yaw - expected).abs() < 1e-6);
            assert!((pitch - 2. * tilt * PITCH_RATE * DT * scale * SLOWDOWN).abs() < 1e-6);
        }
    }

    #[test]
    fn full_tilt_ramps_to_a_faster_turn_and_partial_tilt_does_not() {
        // Without the boost, 0.5 s at full tilt turns 1.4 rad.
        let (boosted, _) = turn(0.5, Vec2::X, &[], false);
        assert!(boosted > 1.4 * 1.4, "{boosted}");
        let (partial, _) = turn(0.5, Vec2::new(0.9, 0.), &[], false);
        assert!((partial - 0.9 * 2.8 * 0.5).abs() < 1e-3, "{partial}");
        // A half turn takes well under the old 1.1 s.
        let mut a = Assist::default();
        let (mut yaw, mut pitch, mut t) = (0f32, 0f32, 0f32);
        while yaw < std::f32::consts::PI {
            a.step(Vec2::X, &mut yaw, &mut pitch, &[], 1., 1., false, DT);
            t += DT;
        }
        assert!(t < 0.75, "{t}");
    }

    #[test]
    fn the_stick_slows_on_a_rival_only_when_assist_is_on() {
        let rival = Target {
            id: 9,
            yaw: 0.,
            pitch: 0.,
            cone: 0.2,
        };
        let look = Vec2::new(0.3, 0.);
        let mut a = Assist::default();
        let (mut yaw, mut pitch) = (0f32, 0f32);
        a.step(look, &mut yaw, &mut pitch, &[rival], 1., 1., true, DT);
        assert!((yaw - 0.3 * 2.8 * DT * SLOWDOWN).abs() < 1e-6);
        let (mut yaw, mut pitch) = (0f32, 0f32);
        Assist::default().step(look, &mut yaw, &mut pitch, &[rival], 1., 1., false, DT);
        assert!((yaw - 0.3 * 2.8 * DT).abs() < 1e-6);
    }

    #[test]
    fn the_camera_follows_a_crossing_rival_while_the_stick_is_engaged() {
        let mut a = Assist::default();
        let (mut yaw, mut pitch) = (0f32, 0f32);
        let mut rival = Target {
            id: 4,
            yaw: 0.,
            pitch: 0.,
            cone: 0.12,
        };
        // The rival sweeps 3 rad/s; the stick alone turns 1.7 rad/s.
        for _ in 0..30 {
            rival.yaw += 3. * DT;
            a.step(
                Vec2::new(0.6, 0.),
                &mut yaw,
                &mut pitch,
                &[rival],
                1.,
                1.,
                true,
                DT,
            );
        }
        let off = wrap(rival.yaw - yaw).abs();
        assert!(off < rival.cone, "lost the rival by {off}");
        // With the assist off the same stick falls behind.
        let mut a = Assist::default();
        let (mut yaw, mut pitch) = (0f32, 0f32);
        rival.yaw = 0.;
        for _ in 0..30 {
            rival.yaw += 3. * DT;
            a.step(
                Vec2::new(0.6, 0.),
                &mut yaw,
                &mut pitch,
                &[rival],
                1.,
                1.,
                false,
                DT,
            );
        }
        assert!(wrap(rival.yaw - yaw).abs() > rival.cone);
        // No follow when the stick rests.
        let mut a = Assist::default();
        let (mut yaw, mut pitch) = (0f32, 0f32);
        rival.yaw = 0.;
        for _ in 0..10 {
            rival.yaw += 3. * DT;
            a.step(Vec2::ZERO, &mut yaw, &mut pitch, &[rival], 1., 1., true, DT);
        }
        assert_eq!(yaw, 0.);
    }

    #[test]
    fn angles_match_the_input_direction_convention() {
        let i = peck_session::Input {
            yaw: (1.1f32 * 10430.378) as i16,
            pitch: (0.3f32 * 20860.75) as i16,
            ..Default::default()
        };
        let (yaw, pitch) = angles(i.direction());
        assert!((yaw - 1.1).abs() < 1e-3 && (pitch - 0.3).abs() < 1e-3);
    }
}
