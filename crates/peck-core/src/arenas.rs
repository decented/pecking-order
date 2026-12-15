//! Arenas that are wholly data: what an arena is besides its hulls. Each
//! comes from one file in `assets/runtime/arenas`, written by its generator
//! in `tools`.
#[allow(unused_imports)]
use crate::lifts::{Lift, LiftKind};
use crate::movers::{Mover, MoverKind, Path, Shape};
#[allow(unused_imports)]
use crate::surface::{Patch, Surface};
use crate::{ArenaId, Item, Vec3};

/// A place on the grid and the way it faces (radians, 0 along +z).
pub struct Start {
    pub at: Vec3,
    pub yaw: f32,
}

/// An island in a loop. Bots ride round it, not into it.
pub struct Round {
    pub centre: Vec3,
    pub radius: f32,
}

/// A way up to higher ground: bots line up at the foot before they climb.
pub struct Ramp {
    pub foot: Vec3,
    pub top: Vec3,
    /// Half its width.
    pub half: f32,
}

pub struct ArenaSpec {
    pub slug: &'static str,
    pub title: &'static str,
    /// One line for the briefing card.
    pub brief: &'static str,
    pub description: &'static str,
    /// Half the footprint, east-west and north-south.
    pub half: (f32, f32),
    pub pads: [(Item, Vec3); 9],
    pub signs: [Vec3; 6],
    pub starts: [Start; 16],
    pub cake: [Vec3; 3],
    /// Ground for airdropped crates, besides the pads and the grid.
    pub crates: &'static [Vec3],
    pub rounds: &'static [Round],
    pub ramps: &'static [Ramp],
    /// The fast lines: along the high band of each banking.
    pub lanes: &'static [&'static [Vec3]],
    /// Roads that wind between levels, low end first. Bots keep to them.
    pub roads: &'static [&'static [Vec3]],
    /// What moves about it: see [`crate::movers`].
    pub movers: &'static [Mover],
    /// Pads that throw a rider up to glide (v69): see [`crate::lifts`].
    pub lifts: &'static [Lift],
    /// Ground that drives differently (v69): see [`crate::surface`].
    pub patches: &'static [Patch],
}

include!(concat!(env!("OUT_DIR"), "/arenas.rs"));

/// What a bot reckons a route by, in m/s: a gallop on the flat, the pace a
/// banking's high line holds, and what is left of it on the run in after.
const GALLOP: f32 = 22.;
const HIGH_LINE: f32 = 31.;
const RUN_IN: f32 = 27.;
/// How much longer than the straight way a lone rider will take for a line.
const DETOUR: f32 = 1.3;

impl ArenaId {
    /// The spec of an arena built from data. The arenas before v68 have none.
    pub fn spec(self) -> Option<&'static ArenaSpec> {
        match self {
            Self::Clover => Some(&CLOVER),
            Self::Serpent => Some(&SERPENT),
            Self::Quarry => Some(&QUARRY),
            Self::Polder => Some(&POLDER),
            Self::Cinder => Some(&CINDER),
            Self::CoopOval => Some(&COOP_OVAL),
            Self::Glacier => Some(&GLACIER),
            Self::Flyover => Some(&FLYOVER),
            Self::Mesa => Some(&MESA),
            _ => None,
        }
    }

    /// The point to make for to ride a banking's fast line towards a far
    /// `goal`: only when the line is near and its far end is on the way.
    /// A rider `alone`, with no rival in reach, takes any line that gets it
    /// there sooner, and arrives with the speed.
    pub(crate) fn high_line(self, pos: Vec3, speed: f32, goal: Vec3, alone: bool) -> Option<Vec3> {
        let flat = |v: Vec3| v.with_y(0.);
        let trip = flat(goal - pos).length();
        if trip < if alone { 32. } else { 45. } {
            return None;
        }
        // Far enough ahead along the line to steer smoothly onto it.
        let step = 1 + (speed * 0.5 / 7.) as usize;
        let mut best: Option<(f32, Vec3)> = None;
        for lane in self.spec()?.lanes {
            let Some((near, gap)) = lane
                .iter()
                .enumerate()
                // A line on another level is out of reach.
                .filter(|(_, p)| (p.y - pos.y).abs() < 6.)
                .map(|(i, p)| (i, flat(*p - pos).length()))
                .min_by(|a, b| a.1.total_cmp(&b.1))
            else {
                continue;
            };
            for forward in [true, false] {
                let ahead = if forward { lane.len() - 1 - near } else { near };
                if ahead < 3 {
                    continue;
                }
                let aim = if forward {
                    (near + step).min(lane.len() - 1)
                } else {
                    near.saturating_sub(step)
                };
                if !alone {
                    // Worth it only if it ends nearer the goal.
                    let end = if forward { lane.len() - 1 } else { 0 };
                    let left = flat(lane[end] - goal).length();
                    if gap <= 26.
                        && left + 12. <= trip
                        && best.is_none_or(|(least, _)| left < least)
                    {
                        best = Some((left, lane[aim]));
                    }
                    continue;
                }
                // Seconds to the goal by this line, leaving it wherever is
                // best: a gallop to it, the banking's pace along it and
                // most of that kept on the run in.
                let mut along = 0.;
                let mut at = near;
                for _ in 0..ahead {
                    let next = if forward { at + 1 } else { at - 1 };
                    along += lane[at].distance(lane[next]);
                    at = next;
                    // Already on it and up to speed: the line is all gain.
                    let on = if gap < 6. && speed > 20. { 0.8 } else { 1. };
                    let time = on
                        * (gap / GALLOP
                            + along / HIGH_LINE
                            + flat(goal - lane[at]).length() / RUN_IN);
                    if along >= 24. && best.is_none_or(|(least, _)| time < least) {
                        best = Some((time, lane[aim]));
                    }
                }
            }
        }
        best.filter(|(time, _)| !alone || *time < trip / GALLOP * DETOUR)
            .map(|(_, point)| point)
    }

    /// The next point on the way up to a `goal` on higher ground: the foot
    /// of the handiest ramp, then its top.
    pub(crate) fn way_up(self, pos: Vec3, goal: Vec3) -> Option<Vec3> {
        let spec = self.spec()?;
        if goal.y < pos.y + 1.5 {
            return None;
        }
        // Only a ramp that leads up from here, and first one whose foot is
        // on this level.
        let level = |r: &Ramp| (r.foot.y - pos.y).abs() < 2.5;
        let near = spec.ramps.iter().any(|r| r.top.y > pos.y + 1. && level(r));
        let ramp = spec
            .ramps
            .iter()
            .filter(|r| r.top.y > pos.y + 1. && (!near || level(r)))
            .min_by(|a, b| {
                let trip = |r: &Ramp| pos.distance(r.foot) + r.top.distance(goal);
                trip(a).total_cmp(&trip(b))
            })?;
        let run = (ramp.top - ramp.foot).with_y(0.).normalize_or_zero();
        let from_foot = (pos - ramp.foot).with_y(0.);
        let along = from_foot.dot(run);
        let aside = (from_foot - run * along).length();
        Some(if aside < ramp.half - 1.5 && along > -3. {
            ramp.top + run * 4.
        } else {
            ramp.foot - run * 5.
        })
    }

    /// The next point along a road that winds between levels, when both the
    /// rider and a far `goal` are on it. A short way down is left to the
    /// straight line: off the edge is quicker.
    pub(crate) fn road_to(self, pos: Vec3, goal: Vec3) -> Option<Vec3> {
        let flat = |v: Vec3| v.with_y(0.);
        if goal.y < pos.y - 3. && flat(goal - pos).length() < 70. {
            return None;
        }
        for road in self.spec()?.roads {
            let nearest = |p: Vec3| {
                road.iter()
                    .enumerate()
                    .filter(|(_, q)| (q.y - p.y).abs() < 3.)
                    .map(|(i, q)| (i, flat(*q - p).length()))
                    .min_by(|a, b| a.1.total_cmp(&b.1))
            };
            let (Some((here, off)), Some((there, miss))) = (nearest(pos), nearest(goal)) else {
                continue;
            };
            if off > 14. || miss > 16. || here.abs_diff(there) < 3 {
                continue;
            }
            let next = if there > here {
                (here + 2).min(road.len() - 1)
            } else {
                here.saturating_sub(2)
            };
            return Some(road[next]);
        }
        None
    }

    /// The point to make for on the way to `goal`, round any island in the
    /// way. A rider up on an island is left alone.
    pub(crate) fn round_islands(self, pos: Vec3, goal: Vec3) -> Vec3 {
        const MARGIN: f32 = 2.5;
        let Some(spec) = self.spec() else {
            return goal;
        };
        if pos.y > 1.2 || goal.y > 1.2 {
            return goal;
        }
        let flat = |v: Vec3| Vec3::new(v.x, 0., v.z);
        let path = flat(goal - pos);
        let length = path.length();
        if length < 1. {
            return goal;
        }
        let along = path / length;
        // The first island the straight line crosses.
        let mut first: Option<(f32, &Round)> = None;
        for round in spec.rounds {
            let reach = round.radius + MARGIN;
            let to = flat(round.centre - pos);
            if flat(goal - round.centre).length() < reach {
                continue;
            }
            let ahead = to.dot(along);
            let aside = (to - along * ahead).length();
            let inside = to.length() < reach;
            if (inside || (ahead > 0. && ahead < length && aside < reach))
                && first.is_none_or(|(near, _)| ahead < near)
            {
                first = Some((ahead, round));
            }
        }
        let Some((_, round)) = first else {
            return goal;
        };
        let reach = round.radius + MARGIN;
        let to = flat(round.centre - pos);
        let distance = to.length().max(0.01);
        let inward = to / distance;
        // Pass on the side the goal lies.
        let left = Vec3::new(-inward.z, 0., inward.x);
        let side = if left.dot(path) >= 0. { left } else { -left };
        if distance <= reach {
            // Too close: along the rim and a little out.
            return pos + side * 10. - inward * (reach - distance + 1.);
        }
        let angle = libm::asinf(reach / distance);
        let (sin, cos) = (libm::sinf(angle), libm::cosf(angle));
        let tangent = inward * cos + side * sin;
        pos + tangent * libm::sqrtf(distance * distance - reach * reach).max(6.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_through_a_bed_bends_round_it_on_the_goal_side() {
        let map = ArenaId::Clover;
        let from = Vec3::new(72., 0., -30.);
        let goal = Vec3::new(75., 0., 30.);
        let next = map.round_islands(from, goal);
        // East of the bed, clear of its rim.
        assert!(next.x > 78. && next.z < 10., "{next:?}");
        // The knoll in the crossing is ridden over, not round.
        let across = Vec3::new(-30., 0., 4.);
        assert_eq!(map.round_islands(Vec3::new(30., 0., 0.), across), across);
        assert!(
            map.way_up(Vec3::new(30., 0., 0.), map.pads()[4].1)
                .is_none()
        );
        assert_eq!(ArenaId::Coop.round_islands(from, goal), goal);
    }

    #[test]
    fn the_high_line_is_taken_only_when_it_leads_towards_a_far_goal() {
        let map = ArenaId::Clover;
        // At the south end of the east leaf's banking, bound for the north of the crossing.
        let pos = Vec3::new(72., 0., -36.);
        let goal = Vec3::new(20., 0., 40.);
        let aim = map.high_line(pos, 24., goal, false).unwrap();
        // Up onto the banking and on round it, anticlockwise.
        assert!(aim.y > 2. && aim.x > 80. && aim.z > pos.z - 4., "{aim:?}");
        // Not for a goal close by, nor one the banking leads away from.
        assert!(
            map.high_line(pos, 24., Vec3::new(60., 0., -10.), false)
                .is_none()
        );
        assert!(
            map.high_line(pos, 24., Vec3::new(20., 0., -40.), false)
                .is_none()
        );
        // Nor on the old arenas.
        assert!(ArenaId::Coop.high_line(pos, 24., goal, false).is_none());
    }
}
