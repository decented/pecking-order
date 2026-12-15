//! A mounted rider pinned head-on against a wall: holding forward, barely
//! moving, a wall in front. Under the standard rules a stopped rider can't fire,
//! so the HUD says how to get out ("S · back off").
use peck_session::{Input, Snapshot, Vec3};

/// Below this speed (m/s) a rider pressing forward is stuck, not riding.
pub const WEDGE_SPEED: f32 = 2.;
/// How long (ticks at 60 Hz) a rider stays stuck before the cue shows: long
/// enough that brushing a wall at a corner says nothing.
pub const CUE_AFTER: u32 = 30;
/// How far in front of the bird's body (m) a wall counts as pressed against.
const REACH: f32 = 0.6;

/// A stall with no wall found still cues, a little later: the bird is stuck
/// on something all the same (a lip, a corner, another bird).
pub const STALL_CUE_AFTER: u32 = 60;

#[derive(Default)]
pub struct WallWedge {
    /// The tick the current wedge (against a wall) began, while it lasts.
    since: Option<u32>,
    /// The tick the current stall (stopped, whatever stops it) began.
    stalled: Option<u32>,
}

impl WallWedge {
    /// Watch one frame. `forward` is whether the player is holding forward
    /// while riding, after the start. True while the cue should show.
    pub fn observe(&mut self, s: Option<&Snapshot>, forward: bool) -> bool {
        let Some(s) = s.filter(|s| forward && stalled(s)) else {
            self.since = None;
            self.stalled = None;
            return false;
        };
        let held = |since: &mut Option<u32>, on: bool| {
            if !on {
                *since = None;
                return 0;
            }
            // A new match or a rewound replay starts the count again.
            let start = since.filter(|&t| t <= s.tick).unwrap_or(s.tick);
            *since = Some(start);
            s.tick - start
        };
        let pressed = held(&mut self.since, pressed_to_wall(s));
        let stopped = held(&mut self.stalled, true);
        // Counted in frames, this one included.
        pressed + 1 >= CUE_AFTER || stopped + 1 >= STALL_CUE_AFTER
    }
}

/// Mounted, alive, on the ground and nearly stopped.
pub fn stalled(s: &Snapshot) -> bool {
    let r = &s.own;
    r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0 && r.grounded && r.speed() < WEDGE_SPEED
}

/// Mounted, alive, nearly stopped and with something it can't climb close
/// ahead or to either side of the bird's line: a wall, a crate stack, a
/// canyon side, the steep flank of a ramp.
pub fn pressed_to_wall(s: &Snapshot) -> bool {
    let r = &s.own;
    if r.hp <= 0 || r.dead > 0 || r.kit.foot_ticks > 0 || r.speed() >= WEDGE_SPEED {
        return false;
    }
    let ahead = Input {
        yaw: r.yaw,
        pitch: 0,
        ..Default::default()
    }
    .direction();
    // A wall struck well off square stops the bird just the same.
    (-4..=4).any(|step| {
        let (sin, cos) = (step as f32 * 0.3).sin_cos();
        let way = Vec3::new(
            ahead.x * cos + ahead.z * sin,
            0.,
            ahead.z * cos - ahead.x * sin,
        );
        // Lifted off the ground, so the floor under the feet never counts.
        s.arena
            .map
            .trace(
                r.pos + Vec3::Y * 0.35,
                way * REACH,
                peck_session::RADIUS,
                peck_session::HEIGHT - 0.35,
            )
            .is_some_and(|(_, n)| n.y < STEEP && n.dot(way) < -0.1)
    })
}
/// How far the saddle eye wants to see clear ahead before a wall (m).
const SADDLE_CLEAR: f32 = 2.4;
/// The most the saddle eye leans back (m), and how far up it rises per metre back.
const SADDLE_BACK: f32 = 1.5;
const SADDLE_RISE: f32 = 0.3;
/// On foot: the view kept clear before a wall (m), and the most the eye
/// steps back from it (m).
const FOOT_CLEAR: f32 = 1.;
const FOOT_BACK: f32 = 0.5;

/// How far the saddle eye at `eye` (game coordinates), looking along `yaw`,
/// should lean back and rise to keep [`SADDLE_CLEAR`] of view before a wall:
/// (back, up), both zero in the open. It grows smoothly as the wall comes
/// closer, and never backs into anything behind or above.
pub fn clearance(map: peck_session::ArenaId, eye: Vec3, yaw: i16) -> (f32, f32) {
    lean(map, eye, yaw, SADDLE_CLEAR, SADDLE_BACK, SADDLE_RISE)
}

/// How far the eye of a rider on foot should step back from a wall it walks
/// into (m): a smaller lean than the saddle's, with no rise, so the view
/// shows the wall rather than the inside of it.
pub fn foot_clearance(map: peck_session::ArenaId, eye: Vec3, yaw: i16) -> f32 {
    lean(map, eye, yaw, FOOT_CLEAR, FOOT_BACK, 0.).0
}

fn lean(
    map: peck_session::ArenaId,
    eye: Vec3,
    yaw: i16,
    clear: f32,
    most_back: f32,
    rise: f32,
) -> (f32, f32) {
    #[cfg(test)]
    if NO_CLEARANCE.load(std::sync::atomic::Ordering::Relaxed) {
        return (0., 0.);
    }
    let ahead = Input {
        yaw,
        ..Default::default()
    }
    .direction();
    // Straight ahead, a little to either side (a corner), and down the view
    // (a ramp's sloping flank): the nearest of them sets the lean.
    let nearest = [0_i16, 3800, -3800]
        .iter()
        .flat_map(|&turn| {
            [0_i16, -4000].map(|pitch| {
                Input {
                    yaw: yaw.wrapping_add(turn),
                    pitch,
                    ..Default::default()
                }
                .direction()
            })
        })
        .filter_map(|way| map.trace(eye, way * clear, 0., 0.))
        .map(|(t, _)| t)
        .reduce(f32::min);
    let Some(t) = nearest else {
        return (0., 0.);
    };
    let mut back = (clear * (1. - t)).min(most_back);
    if let Some((t, _)) = map.trace(eye, -ahead * (back + 0.3), 0., 0.) {
        back = ((back + 0.3) * t - 0.3).max(0.);
    }
    let mut up = back * rise;
    let from = eye - ahead * back;
    if let Some((t, _)) = map.trace(from, Vec3::Y * (up + 0.2), 0., 0.) {
        up = ((up + 0.2) * t - 0.2).max(0.);
    }
    (back, up)
}

/// Captures turn the lean off to show the view without it.
#[cfg(test)]
pub static NO_CLEARANCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Surfaces less upright than this a bird runs up; steeper ones stop it.
const STEEP: f32 = 0.68;

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{ArenaId, Game, Rider, Rules, move_on};

    /// Hold forward, with a random wander of the steering, from every spawn on
    /// all arenas and the Gorge Run drop-in. Whenever the rider is pinned
    /// to a wall for a second, the cue is up; it never shows riding free.
    #[test]
    fn holding_forward_into_a_wall_raises_the_back_off_cue_within_a_second() {
        let mut frame = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        let mut wedges = 0;
        let mut runs = 0;
        for map in ArenaId::ALL.into_iter().chain([ArenaId::GorgeRun]) {
            let spawns = if map == ArenaId::GorgeRun { 1 } else { 16 };
            for id in 1..=spawns {
                for wander in [0, 1, 2] {
                    runs += 1;
                    let mut rider = Rider::spawn_for(map, id, 0);
                    frame.arena.map = map;
                    let mut wedge = WallWedge::default();
                    let mut stuck_for = 0u32;
                    let mut slow_for = 0u32;
                    let mut noise = 0x9e37_79b9_u32 ^ (id as u32 * 977 + wander);
                    let mut turn = 0i16;
                    let mut yaw = rider.yaw;
                    for tick in 1..60 * 20 {
                        if wander > 0 && tick % 40 == 0 {
                            noise ^= noise << 13;
                            noise ^= noise >> 17;
                            noise ^= noise << 5;
                            turn = [0, 0, 90, -90, 180, -180][(noise % 6) as usize] * wander as i16;
                        }
                        yaw = yaw.wrapping_add(turn);
                        move_on(
                            map,
                            &mut rider,
                            Input {
                                forward: 1,
                                yaw,
                                ..Default::default()
                            },
                            map == ArenaId::GorgeRun,
                        );
                        frame.own = rider;
                        frame.tick = tick;
                        let cue = wedge.observe(Some(&frame), true);
                        if stalled(&frame) && pressed_to_wall(&frame) {
                            stuck_for += 1;
                        } else {
                            stuck_for = 0;
                        }
                        if stuck_for == 60 {
                            wedges += 1;
                        }
                        // Any stall at all, wall or not, while holding forward.
                        if stalled(&frame) {
                            slow_for += 1;
                        } else {
                            slow_for = 0;
                        }
                        if slow_for >= STALL_CUE_AFTER {
                            assert!(
                                cue,
                                "{map:?} spawn {id} wander {wander}: stalled a second at {:?} with no cue",
                                rider.pos
                            );
                        }
                        if stuck_for >= 60 {
                            assert!(cue, "{map:?} spawn {id}: wedged a second with no cue");
                        }
                        if !stalled(&frame) {
                            assert!(!cue, "{map:?} spawn {id}: cue while riding free");
                        }
                    }
                    // Letting go of forward clears the cue at once.
                    assert!(!wedge.observe(Some(&frame), false));
                }
            }
        }
        println!("{wedges} wedges in {runs} runs");
        assert!(wedges > 0, "no run found a wall: the test proves nothing");
    }

    /// Ride head-on into The Coop's outer wall: the saddle eye leans back
    /// smoothly as the wall nears, within its limits, and not at all in the open.
    #[test]
    fn the_saddle_eye_leans_back_only_near_a_wall() {
        let mut r = Rider::spawn_for(ArenaId::Coop, 1, 0);
        let yaw = r.yaw;
        assert_eq!(clearance(ArenaId::Coop, r.eye(), yaw), (0., 0.));
        let mut last = 0.;
        let mut grew = false;
        for _ in 0..60 * 15 {
            move_on(
                ArenaId::Coop,
                &mut r,
                Input {
                    forward: 1,
                    yaw,
                    ..Default::default()
                },
                false,
            );
            let (back, up) = clearance(ArenaId::Coop, r.eye(), yaw);
            assert!((0. ..=SADDLE_BACK).contains(&back));
            assert!(up <= back * SADDLE_RISE + 1e-4);
            // Smooth: no jump of more than a stride's worth in one tick.
            assert!((back - last).abs() < 0.5, "{last} -> {back}");
            grew |= back > 1.;
            last = back;
        }
        assert!(grew, "never met a wall");
    }

    /// A rider on foot 0.3 m from The Coop's outer wall: the eye steps back,
    /// no more than half a metre and into nothing; in the open it stays put.
    #[test]
    fn the_eye_on_foot_steps_back_off_a_wall() {
        let mut r = Rider::spawn_for(ArenaId::Coop, 1, 0);
        r.kit.foot_ticks = 60;
        let yaw = r.yaw;
        let ahead = Input {
            yaw,
            ..Default::default()
        }
        .direction();
        let eye = r.eye();
        assert_eq!(foot_clearance(ArenaId::Coop, eye, yaw), 0.);
        let reach = 200.;
        let (t, _) = ArenaId::Coop
            .trace(eye, ahead * reach, 0., 0.)
            .expect("a wall ahead of the spawn");
        let near = eye + ahead * (reach * t - 0.3);
        let back = foot_clearance(ArenaId::Coop, near, yaw);
        assert!(back > 0.1 && back <= FOOT_BACK, "{back}");
        assert!(ArenaId::Coop.trace(near, -ahead * back, 0., 0.).is_none());
    }

    #[test]
    fn a_rider_on_foot_or_down_is_never_cued() {
        let mut frame = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        frame.own.vel = Vec3::ZERO;
        frame.own.kit.foot_ticks = 30;
        assert!(!pressed_to_wall(&frame));
        frame.own.kit.foot_ticks = 0;
        frame.own.hp = 0;
        assert!(!pressed_to_wall(&frame));
    }
}
