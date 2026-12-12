//! Spring decks in the service apron behind the Coop's banked oval.
use crate::{ArenaId, Rider, Vec3};
pub const HALF_WIDTH: f32 = 2.5;
pub const HALF_DEPTH: f32 = 1.35;

pub const DECKS: [Vec3; 8] = [
    Vec3::new(65., 0., 0.),
    Vec3::new(-65., 0., 0.),
    Vec3::new(0., 0., 106.8),
    Vec3::new(0., 0., -106.8),
    Vec3::new(55.7, 0., 80.2),
    Vec3::new(-55.7, 0., 80.2),
    Vec3::new(55.7, 0., -80.2),
    Vec3::new(-55.7, 0., -80.2),
];

/// The end straights have a narrower apron. Keep a walking lane beside those beds.
pub fn half_depth(deck: Vec3) -> f32 {
    if deck.x == 0. { 0.80 } else { HALF_DEPTH }
}

/// The oval's outer lip, from the end-bend centres: beyond it a rider is in
/// the service lane.
pub const LIP: f32 = 61.6;

/// Rules v60: the horizontal speeds a spring gives a mounted bird once it
/// clears the lip, inward across the bank and along the oval, so it lands
/// on the racing line at a run instead of across the infield's edge.
pub const SPRING_IN: f32 = 8.;
pub const SPRING_ALONG: f32 = 13.;

pub(crate) fn has_oval(map: ArenaId) -> bool {
    matches!(map, ArenaId::Coop | ArenaId::CoopXl)
}

/// Measure the oval and its ramps in the original Coop's coordinates.
/// Deck footprints, rider speeds and collision sweeps stay in world metres.
pub(crate) fn local(map: ArenaId, pos: Vec3) -> Vec3 {
    if map == ArenaId::CoopXl {
        pos / map.scale_xz(Vec3::ONE)
    } else {
        pos
    }
}

pub fn decks_on(map: ArenaId) -> [Vec3; 8] {
    DECKS.map(|deck| map.scale_xz(deck))
}

pub(crate) fn radial(pos: Vec3) -> Vec3 {
    Vec3::new(pos.x, 0., pos.z - pos.z.clamp(-43., 43.))
}

pub fn inward(deck: Vec3) -> Vec3 {
    inward_on(ArenaId::Coop, deck)
}

pub fn inward_on(map: ArenaId, deck: Vec3) -> Vec3 {
    -map.scale_xz(radial(local(map, deck))).normalize()
}

fn nearest(map: ArenaId, pos: Vec3) -> Vec3 {
    decks_on(map)
        .into_iter()
        .min_by(|a, b| {
            pos.distance_squared(*a)
                .total_cmp(&pos.distance_squared(*b))
        })
        .unwrap()
}

pub fn return_deck(pos: Vec3) -> Option<Vec3> {
    return_deck_on(ArenaId::Coop, pos)
}

pub fn return_deck_on(map: ArenaId, pos: Vec3) -> Option<Vec3> {
    (has_oval(map) && pos.y < 4.65 && radial(local(map, pos)).length_squared() > LIP * LIP)
        .then(|| nearest(map, pos))
}

/// Allow for the distance a mounted rider will travel while reacting to the HUD.
pub fn guided_return_deck(rider: &Rider) -> Option<Vec3> {
    guided_return_deck_on(ArenaId::Coop, rider)
}

pub fn guided_return_deck_on(map: ArenaId, rider: &Rider) -> Option<Vec3> {
    let deck = return_deck_on(map, rider.pos)?;
    let motion = rider.vel.with_y(0.);
    if rider.kit.foot_ticks != 0
        || motion.length_squared() < 36.
        || deck.distance_squared(rider.pos) < 36.
    {
        return Some(deck);
    }
    Some(nearest(
        map,
        rider.pos + motion.clamp_length_max(20.) * 0.55,
    ))
}

/// The oval's racing line sits about this far out from the end-bend centres.
const RACING_LINE: f32 = 50.;

/// For the HUD only: a point back on the racing line when a mounted rider's
/// heading will carry them over the oval's outer lip within the next 2.5 s.
pub fn turn_in_point(rider: &Rider) -> Option<Vec3> {
    turn_in_point_on(ArenaId::Coop, rider)
}

pub fn turn_in_point_on(map: ArenaId, rider: &Rider) -> Option<Vec3> {
    let motion = rider.vel.with_y(0.);
    let out = radial(local(map, rider.pos));
    if !has_oval(map)
        || rider.kit.foot_ticks != 0
        || rider.pos.y > 6.5
        || return_deck_on(map, rider.pos).is_some()
        || motion.length_squared() < 36.
        || out.length_squared() < 45. * 45.
        || out.dot(local(map, motion)) <= 0.
    {
        return None;
    }
    let ahead = local(map, rider.pos + motion * 2.5).with_y(0.);
    let reach = radial(ahead);
    (reach.length_squared() > LIP * LIP)
        .then(|| map.scale_xz(ahead - reach.normalize() * (reach.length() - RACING_LINE)))
}

/// A tight turn at riding speed can carry the rider in a circle around the pad.
pub fn ease_onto_deck(rider: &Rider, heading: Vec3, deck: Vec3) -> bool {
    let offset = (deck - rider.pos).with_y(0.);
    let toward = offset.normalize_or_zero();
    rider.kit.foot_ticks == 0
        && rider.speed() < 10.
        && offset.length_squared() < 25.
        && heading.with_y(0.).normalize_or_zero().dot(toward) < 0.35
        && rider.vel.dot(toward) < 3.
}

/// Give the HUD a point on the apron when riding straight at the deck would hit the bank.
pub fn approach_waypoint(pos: Vec3, deck: Vec3) -> Option<Vec3> {
    approach_waypoint_on(ArenaId::Coop, pos, deck)
}

pub fn approach_waypoint_on(map: ArenaId, pos: Vec3, deck: Vec3) -> Option<Vec3> {
    let start = pos.with_y(0.3);
    let travel = deck.with_y(start.y) - start;
    let (t, normal) = map.trace(start, travel, crate::RADIUS, crate::HEIGHT)?;
    let turn = start + travel * t + normal * 3.;
    // Leave a rider's width between the turn and the perimeter rail.
    let limit_x = map.half_width() - 1.1;
    let limit_z = map.half_length() - 1.1;
    Some(Vec3::new(
        turn.x.clamp(-limit_x, limit_x),
        0.,
        turn.z.clamp(-limit_z, limit_z),
    ))
}

/// When chasing a loose ostrich on the apron, walk around an intervening live
/// spring. The jockey only needs to reach the saddle from one side.
pub fn chase_waypoint(rider: &Rider, bird: Vec3) -> Option<Vec3> {
    chase_waypoint_on(ArenaId::Coop, rider, bird)
}

pub fn chase_waypoint_on(map: ArenaId, rider: &Rider, bird: Vec3) -> Option<Vec3> {
    let deck = return_deck_on(map, rider.pos)?;
    if rider.kit.foot_ticks == 0 || return_deck_on(map, bird).is_none() || rider.pos.y > 1. {
        return None;
    }
    let from = rider.pos.with_y(0.);
    if from.distance_squared(deck) > 16. * 16. {
        return None;
    }
    let forward = inward_on(map, deck);
    let side = forward.cross(Vec3::Y);
    let bed_depth = half_depth(deck);
    let crosses = |a: Vec3, b: Vec3| {
        // Separating axes for a line segment and the rotated deck rectangle.
        let mid = (a + b) * 0.5 - deck;
        let half = (b - a) * 0.5;
        let (x, z) = (mid.dot(side), mid.dot(forward));
        let (dx, dz) = (half.dot(side), half.dot(forward));
        x.abs() <= HALF_WIDTH + dx.abs()
            && z.abs() <= bed_depth + dz.abs()
            && (x * dz - z * dx).abs() <= HALF_WIDTH * dz.abs() + bed_depth * dx.abs()
    };
    let mount_edge = |at: Vec3| {
        // Leave enough room to finish a jump beside a bird parked on the deck.
        let delta = (bird - at).with_y(0.);
        let reach = (1.85_f32.powi(2) - bird.y.powi(2)).max(0.).sqrt();
        bird.with_y(0.) - delta.clamp_length_max(reach)
    };
    if !crosses(from, mount_edge(from)) {
        return None;
    }
    let clear = |a: Vec3, b: Vec3| {
        !crosses(a, b)
            && map
                .trace(a + Vec3::Y * 0.12, b - a, crate::RADIUS, 1.5)
                .is_none()
    };
    let width = side * (HALF_WIDTH + 0.45);
    let depth = forward * (bed_depth + 0.32);
    let skirt = [
        deck + depth,
        deck + depth + width,
        deck + width,
        deck + width - depth,
        deck - depth,
        deck - depth - width,
        deck - width,
        deck - width + depth,
    ];
    let mut best = None;
    for entry in skirt {
        if from.distance_squared(entry) < 0.02 || !clear(from, entry) {
            continue;
        }
        for exit in skirt {
            let goal = mount_edge(exit);
            if clear(entry, exit) && clear(exit, goal) {
                let length = from.distance(entry) + entry.distance(exit) + exit.distance(goal);
                if best.is_none_or(|(d, _)| length < d) {
                    best = Some((length, entry));
                }
            }
        }
    }
    best.map(|(_, at)| at)
}

fn deck_offset(pos: Vec3, deck: Vec3, forward: Vec3) -> (f32, f32) {
    let delta = pos - deck;
    (delta.dot(forward.cross(Vec3::Y)).abs(), delta.dot(forward))
}

fn launch(r: &mut Rider, forward: Vec3) {
    r.vel = Vec3::Y * 18.5 + forward;
    r.grounded = false;
    r.flapped = false;
    r.slide = 0;
}

fn foot_overlaps_deck(pos: Vec3, deck: Vec3, forward: Vec3, depth: f32) -> bool {
    let (side, along) = deck_offset(pos, deck, forward);
    let dx = (side - HALF_WIDTH).max(0.);
    let dz = (along.abs() - depth).max(0.);
    dx * dx + dz * dz <= crate::RADIUS * crate::RADIUS
}

/// `along_oval`: a mounted Breakaway bird from rules v60, which a spring
/// throws onto the racing line running along the oval ([`SPRING_ALONG`]).
pub(crate) fn move_rider(
    map: ArenaId,
    r: &mut Rider,
    takeoff: Option<Vec3>,
    schema: u8,
    along_oval: bool,
) {
    // The service apron is playable. Crossing the actual safety net or falling
    // below the foundation instead returns the rider to the closest spring.
    if r.pos.y < -3.
        || r.pos.x.abs() > map.half_width() + 0.12
        || r.pos.z.abs() > map.half_length() + 0.12
    {
        r.pos = nearest(map, r.pos) + Vec3::Y * 0.01;
        r.vel = Vec3::ZERO;
        r.grounded = true;
    }
    if r.pos.y > 6.5 || radial(local(map, r.pos)).length_squared() < 60. * 60. {
        return;
    }
    let deck = nearest(map, r.pos);
    let forward = inward_on(map, deck);
    let (side, along) = deck_offset(r.pos, deck, forward);
    let depth = if schema >= 29 {
        half_depth(deck)
    } else {
        HALF_DEPTH
    };
    let jumped_on_spring = takeoff.is_some_and(|start| {
        start.y < 0.4
            && (foot_overlaps_deck(start, deck, forward, depth)
                || foot_overlaps_deck(r.pos, deck, forward, depth))
    });
    if jumped_on_spring
        || (r.grounded && r.pos.y < 0.4 && side <= HALF_WIDTH && along.abs() <= depth)
    {
        launch(r, forward);
    } else if r.vel.y > 0.
        && r.pos.y >= 5.15
        && side < HALF_WIDTH + 1.4
        && (-2.8..4.).contains(&along)
    {
        // Clear the tall outside lip first, then push across the racing surface.
        if along_oval {
            // Run on the way the rider faces, else anticlockwise.
            let a = f32::from(r.yaw) * std::f32::consts::PI / 32768.;
            let facing = Vec3::new(libm::sinf(a), 0., libm::cosf(a));
            let mut tangent = forward.cross(Vec3::Y);
            if facing.dot(tangent) < -0.2 {
                tangent = -tangent;
            }
            r.vel.x = forward.x * SPRING_IN + tangent.x * SPRING_ALONG;
            r.vel.z = forward.z * SPRING_IN + tangent.z * SPRING_ALONG;
        } else {
            r.vel.x = forward.x * 18.;
            r.vel.z = forward.z * 18.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Input, move_on};

    #[test]
    fn turn_in_warns_before_an_unsteered_grid_start_leaves_the_oval() {
        let mut rider = Rider::spawn(1, 0);
        rider.pos = Vec3::new(46., 0.16, -64.);
        let direction = Vec3::new(0.415, 0., 0.91).normalize();
        let yaw = (direction.x.atan2(direction.z) * 10430.378) as i16;
        rider.vel = direction * 8.;
        let input = Input {
            yaw,
            forward: 127,
            ..Default::default()
        };
        let mut warned = None;
        for tick in 0..60 * 30 {
            if return_deck(rider.pos).is_some() {
                let warned = warned.expect("the cue shows before the rider leaves the oval");
                assert!(
                    tick - warned >= 90,
                    "warned only {} ticks ahead",
                    tick - warned
                );
                return;
            }
            if warned.is_none()
                && let Some(point) = turn_in_point(&rider)
            {
                assert!(radial(point).length() < 51.);
                warned = Some(tick);
            }
            move_on(ArenaId::Coop, &mut rider, input, false);
        }
        panic!("an unsteered rider was expected to leave the oval");
    }

    #[test]
    fn turn_in_stays_quiet_along_the_straight_and_across_the_infield() {
        let mut rider = Rider::spawn(1, 0);
        rider.pos = Vec3::new(50., 0.2, 0.);
        rider.vel = Vec3::Z * 18.;
        assert_eq!(turn_in_point(&rider), None);
        // Crossing the infield toward the bank is not a mistake yet.
        rider.pos = Vec3::new(30., 0.2, 0.);
        rider.vel = Vec3::X * 18.;
        assert_eq!(turn_in_point(&rider), None);
        rider.pos = Vec3::new(52., 0.2, 0.);
        assert!(turn_in_point(&rider).is_some());
        rider.kit.foot_ticks = 1;
        assert_eq!(turn_in_point(&rider), None);
    }

    #[test]
    fn mounted_guide_accounts_for_momentum_between_springs() {
        let mut rider = Rider::spawn(1, 0);
        rider.pos = Vec3::new(65.5, 0.01, -46.);
        rider.vel = Vec3::Z * 16.6;
        assert_eq!(guided_return_deck(&rider), Some(DECKS[0]));
        rider.kit.foot_ticks = 1;
        assert_eq!(guided_return_deck(&rider), Some(DECKS[6]));
        rider.kit.foot_ticks = 0;
        rider.vel = Vec3::ZERO;
        assert_eq!(guided_return_deck(&rider), Some(DECKS[6]));
    }

    #[test]
    fn following_the_guide_boards_the_spring_on_a_tight_turn() {
        let mut rider = Rider::spawn(1, 0);
        rider.pos = Vec3::new(60., 0.01, 86.);
        rider.vel = Vec3::Y.cross(radial(rider.pos).normalize()) * 12.;
        let mut yaw = rider.vel.x.atan2(rider.vel.z);
        rider.grounded = true;
        let mut eased = false;
        for _ in 0..240 {
            let deck = guided_return_deck(&rider).unwrap();
            let turn = approach_waypoint(rider.pos, deck);
            let offset = turn.unwrap_or(deck) - rider.pos;
            let steer = (offset.x.atan2(offset.z) - yaw + std::f32::consts::PI)
                .rem_euclid(std::f32::consts::TAU)
                - std::f32::consts::PI;
            let ease =
                turn.is_none() && ease_onto_deck(&rider, Vec3::new(yaw.sin(), 0., yaw.cos()), deck);
            eased |= ease;
            yaw += steer.clamp(-2_f32.to_radians(), 2_f32.to_radians());
            let input = Input {
                yaw: (yaw * 10430.378) as i32 as i16,
                forward: i8::from(!ease),
                ..Default::default()
            };
            move_on(ArenaId::Coop, &mut rider, input, false);
            if rider.vel.y > 15. {
                break;
            }
        }
        assert!(eased && rider.vel.y > 15.);
    }

    #[test]
    fn a_jockey_can_round_each_spring_to_reach_a_loose_bird() {
        for deck in DECKS {
            let along = inward(deck).cross(Vec3::Y);
            for bird in [deck, deck + along * 6., deck - along * 6.] {
                let mut rider = Rider::spawn(1, 0);
                rider.pos = deck
                    + along
                        * if (bird - deck).dot(along) < 0. {
                            8.
                        } else {
                            -8.
                        }
                    + Vec3::Y * 0.01;
                rider.vel = Vec3::ZERO;
                rider.kit.foot_ticks = 60;
                for _ in 0..240 {
                    if ArenaId::Coop.can_mount(&rider, bird) {
                        break;
                    }
                    let delta = chase_waypoint(&rider, bird).unwrap_or(bird) - rider.pos;
                    let input = Input {
                        yaw: (libm::atan2f(delta.x, delta.z) * 10430.378) as i32 as i16,
                        forward: 1,
                        ..Default::default()
                    };
                    move_on(ArenaId::Coop, &mut rider, input, false);
                    assert!(rider.vel.y < 10., "unexpected launch at {deck}");
                }
                assert!(ArenaId::Coop.can_mount(&rider, bird), "{deck} to {bird}");
            }
        }
    }

    #[test]
    fn each_deck_returns_mounted_and_dismounted_riders_without_input_or_lost_health() {
        for map in [ArenaId::Coop, ArenaId::CoopXl] {
            for deck in decks_on(map) {
                assert_eq!(return_deck_on(map, deck), Some(deck));
                let forward = inward_on(map, deck);
                let side = forward.cross(Vec3::Y);
                for foot in [0, 240] {
                    for offset in [-2.35, 0., 2.35] {
                        let mut rider = Rider::spawn(1, 0);
                        rider.pos = deck + side * offset + Vec3::Y * 0.02;
                        rider.vel = Vec3::ZERO;
                        rider.hp = 13;
                        rider.kit.foot_ticks = foot;
                        let mut peak = 0.0f32;
                        let mut landed = None;
                        for tick in 1..=180 {
                            move_on(map, &mut rider, Input::default(), false);
                            peak = peak.max(rider.pos.y);
                            if peak > 5. && rider.grounded && rider.vel.y <= 0.5 {
                                landed = Some(tick);
                                break;
                            }
                        }
                        assert!(
                            landed.is_some() && radial(local(map, rider.pos)).length() < 59.,
                            "deck {deck}, foot {foot}, offset {offset}, end {}, peak {peak}, landed {landed:?}",
                            rider.pos
                        );
                        assert_eq!(rider.hp, 13);
                    }
                }
            }
        }
    }
    #[test]
    fn jumping_as_the_feet_cross_a_spring_launches_on_first_contact() {
        for deck in DECKS {
            let side = inward(deck).cross(Vec3::Y);
            for foot in [false, true] {
                let mut rider = Rider::spawn(1, 0);
                rider.kit.foot_ticks = if foot { 1 } else { 0 };
                rider.pos = deck - side * 7. + Vec3::Y * 0.001;
                rider.vel = side * if foot { 5. } else { 16. };
                let run = Input {
                    forward: 1,
                    yaw: (libm::atan2f(side.x, side.z) * 10430.378) as i32 as i16,
                    ..Default::default()
                };
                let mut launch_tick = None;
                for tick in 1..=180 {
                    let mut walking = rider;
                    move_on(ArenaId::Coop, &mut walking, run, false);
                    if launch_tick.is_none() && walking.vel.y > 15. {
                        let jump = Input {
                            buttons: crate::JUMP,
                            ..run
                        };
                        let mut previous = rider;
                        crate::movement::move_with_rules(
                            ArenaId::Coop,
                            &mut previous,
                            jump,
                            false,
                            22,
                        );
                        assert!(previous.vel.y < 9.);
                        move_on(ArenaId::Coop, &mut rider, jump, false);
                        assert!(rider.vel.y > 18., "{deck:?} on foot {foot}");
                        launch_tick = Some(tick);
                    } else {
                        rider = walking;
                    }
                    if launch_tick.is_some() && rider.grounded && radial(rider.pos).length() < 59. {
                        break;
                    }
                }
                assert!(
                    launch_tick.is_some() && rider.grounded && radial(rider.pos).length() < 59.
                );
            }
        }
    }

    #[test]
    fn riding_into_the_old_outer_wall_now_returns_to_the_infield() {
        let mut original = Rider::spawn(1, 0);
        original.pos = Vec3::new(65., 0.01, 0.);
        original.vel = Vec3::ZERO;
        let mut current = original;
        let input = Input {
            forward: 1,
            yaw: -16384,
            ..Default::default()
        };
        for _ in 0..156 {
            crate::movement::move_with_rules(ArenaId::Coop, &mut original, input, false, 16);
            move_on(ArenaId::Coop, &mut current, input, false);
        }
        assert!(original.pos.x > 62. && original.pos.y < 0.1);
        assert!(current.pos.x < 46. && current.hp == original.hp);
        println!(
            "Identical forward input for 2.6 s: old {}, current {}",
            original.pos, current.pos
        );
    }

    #[test]
    fn ride_from_the_infield_over_the_lip_then_back_from_the_service_lane() {
        let mut rider = Rider::spawn(1, 0);
        let mut ticks = 0;
        let mut visited_apron = false;
        for (x, z) in [(-3., -53.), (65., -53.), (65., 0.)] {
            let mut reached = false;
            for _ in 0..1800 {
                let delta = Vec3::new(x, 0., z) - rider.pos.with_y(0.);
                if delta.length() < 1.2 || (z == 0. && rider.vel.y > 15.) {
                    reached = true;
                    break;
                }
                let input = Input {
                    yaw: (libm::atan2f(delta.x, delta.z) * 10430.378) as i32 as i16,
                    forward: i8::from(rider.speed() < 9.),
                    ..Default::default()
                };
                move_on(ArenaId::Coop, &mut rider, input, true);
                ticks += 1;
                visited_apron |= return_deck(rider.pos).is_some() && rider.pos.y < 0.3;
            }
            assert!(reached, "failed to reach ({x}, {z}) from {}", rider.pos);
        }
        assert!(visited_apron);
        for _ in 0..180 {
            move_on(ArenaId::Coop, &mut rider, Input::default(), true);
        }
        assert!(rider.pos.x < 58. && rider.grounded, "{}", rider.pos);
        println!(
            "Reached the east spring in {ticks} ticks and landed at {}",
            rider.pos
        );
    }

    #[test]
    fn the_marked_route_is_rideable_from_both_straights_and_all_around_the_bends() {
        let mut starts = Vec::new();
        for side in [-1., 1.] {
            for z in [-41., -25., -9., 7., 23., 39.] {
                starts.push(Vec3::new(side * 64., 0.01, z));
            }
            for segment in 0..32 {
                let angle = (segment as f32 + 0.5) * std::f32::consts::PI / 32.;
                for radius in [62.55, 63.5, 66., 75.] {
                    let x = (side * radius * angle.cos()).clamp(-66.8, 66.8);
                    let z = (side * (43. + radius * angle.sin())).clamp(-107.7, 107.7);
                    starts.push(Vec3::new(x, 0.01, z));
                }
            }
            starts.push(Vec3::new(side * 66.8, 0.01, 107.7));
            starts.push(Vec3::new(side * 66.8, 0.01, -107.7));
        }
        for start in starts {
            let mut rider = Rider::spawn(1, 0);
            rider.pos = start;
            rider.vel = Vec3::ZERO;
            let mut launched = false;
            for _ in 0..1800 {
                let mut input = Input::default();
                if !launched && let Some(at) = return_deck(rider.pos) {
                    let delta = at - rider.pos;
                    input.forward = 1;
                    input.yaw = (libm::atan2f(delta.x, delta.z) * 10430.378) as i32 as i16;
                }
                move_on(ArenaId::Coop, &mut rider, input, false);
                launched |= rider.vel.y > 15.;
                if launched && rider.grounded && radial(rider.pos).length() < 59. {
                    break;
                }
            }
            assert!(
                launched && radial(rider.pos).length() < 59.,
                "from {start} ended at {}",
                rider.pos
            );
        }
    }

    #[test]
    fn the_spring_guide_points_around_the_bank_until_the_deck_is_reachable() {
        for side in [-1., 1.] {
            for end in [-1., 1.] {
                let mut rider = Rider::spawn(1, 0);
                rider.pos = Vec3::new(side * 63., 0.01, end * 41.);
                rider.vel = Vec3::ZERO;
                let deck = return_deck(rider.pos).unwrap();
                let turn = approach_waypoint(rider.pos, deck).unwrap();
                assert!(approach_waypoint(rider.pos, turn).is_none());
                let mut saw_spring = false;
                for _ in 0..900 {
                    let target = approach_waypoint(rider.pos, deck).unwrap_or(deck);
                    saw_spring |= target == deck;
                    let delta = target - rider.pos;
                    let input = Input {
                        forward: 1,
                        yaw: (libm::atan2f(delta.x, delta.z) * 10430.378) as i32 as i16,
                        ..Default::default()
                    };
                    move_on(ArenaId::Coop, &mut rider, input, false);
                    if rider.vel.y > 15. {
                        break;
                    }
                }
                assert!(saw_spring && rider.vel.y > 15.);
            }
        }
    }

    #[test]
    fn xl_uses_the_outer_rail_and_warns_at_the_scaled_bends() {
        let map = ArenaId::CoopXl;
        for axis in [Vec3::X, Vec3::NEG_Z] {
            let mut rider = Rider::spawn(1, 0);
            let centre = if axis == Vec3::X { 0. } else { 43. };
            let at = |radius| map.scale_xz(axis * (centre + radius));
            rider.pos = at(56.);
            rider.vel = axis * 12.;
            assert!(return_deck_on(map, rider.pos).is_none());
            let turn = turn_in_point_on(map, &rider).unwrap();
            assert!(turn.distance(at(RACING_LINE)) < 0.001);
            let inside = rider.pos;
            move_rider(map, &mut rider, None, crate::VERSION, false);
            assert_eq!(rider.pos, inside);
            rider.pos = at(69.);
            let deck = return_deck_on(map, rider.pos).unwrap();
            move_rider(map, &mut rider, None, crate::VERSION, false);
            assert_eq!(rider.pos, deck + Vec3::Y * 0.01);
            assert!(rider.vel.y > 15.);
        }
    }

    #[test]
    fn an_escape_beyond_the_safety_net_returns_to_the_arena() {
        for outside in [
            Vec3::new(-75., 6., 3.),
            Vec3::new(68.65, 1.26, 8.),
            Vec3::new(-4., 1.26, -109.65),
            Vec3::new(26., -8., 118.),
            Vec3::new(0., -5., 0.),
        ] {
            let mut rider = Rider::spawn(1, 0);
            rider.pos = outside;
            for _ in 0..150 {
                move_on(ArenaId::Coop, &mut rider, Input::default(), false);
            }
            assert!(
                rider.grounded && radial(rider.pos).length() < 59.,
                "{}",
                rider.pos
            );
        }
    }
}
