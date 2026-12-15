use super::*;

fn ride(map: ArenaId) -> Game {
    let mut g = Game::new(
        Rules {
            twists: Twists::STANDARD,
            map,
            bots: 0,
            ..Rules::default()
        },
        42,
    )
    .past_opening();
    let seat = g.start_seat(1, false);
    g.seats.insert(1, seat);
    g
}

fn step(g: &mut Game, i: Input) {
    g.seats.get_mut(&1).unwrap().pending.insert(i.seq, i);
    g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
        .unwrap();
}

#[test]
fn a_live_bird_keeps_its_breed_but_can_change_colours() {
    let mut g = ride(ArenaId::Coop);
    for seq in 1..=3 {
        let outfit = Appearance {
            breed: seq as usize % 3,
            coat: seq as usize,
            ..Default::default()
        };
        step(
            &mut g,
            Input {
                seq,
                livery: outfit.pack(),
                slot: crate::ARENA_MOVEMENT,
                ..Default::default()
            },
        );
        let shown = Appearance::unpack(g.rider(1).unwrap().livery);
        assert_eq!(shown.breed, 1);
        assert_eq!(shown.coat, outfit.coat);
    }
}

#[test]
fn arena_prediction_matches_authority_from_first_step_across_all_maps() {
    for map in ArenaId::ALL {
        for breed in 0..3 {
            let mut g = ride(map);
            let mut predictor = RiderPredictor::default();
            let mut worst = 0_f32;
            let mut fast = 0;
            let (mut slow, mut longest_stall) = (0, 0);
            for seq in 1..=HZ * 30 {
                let snap = g.snapshot(1).unwrap();
                predictor.observe_rivals(&snap, None);
                let mut r = snap.own;
                let side_look = seq % 120 >= 60;
                let i = Input {
                    seq,
                    view: snap.tick,
                    slot: crate::ARENA_MOVEMENT,
                    livery: Appearance {
                        breed,
                        ..Default::default()
                    }
                    .pack(),
                    yaw: ((seq * 79) as i16).wrapping_sub(if side_look { 16384 } else { 0 }),
                    forward: if side_look { 0 } else { 127 },
                    side: if side_look { 127 } else { 0 },
                    buttons: if seq % 360 == 180 { crate::JUMP } else { 0 },
                    ..Default::default()
                };
                predictor.step_with_rivals(
                    &mut r,
                    i,
                    false,
                    g.tick_no + 1,
                    &snap.arena,
                    &snap.others,
                    &[],
                );
                step(&mut g, i);
                let truth = g.rider(1).unwrap();
                assert_eq!(truth.ack, seq);
                assert_eq!(truth.livery, r.livery);
                assert!(truth.vel.is_finite() && r.vel.is_finite());
                // A blow from a moving obstacle is the authority's to give, and
                // a rider it threw walks beside a loose bird this test does not
                // show the predictor.
                let struck = truth.hit_by == Weapon::Hazard
                    && (truth.hurt_tick == g.tick_no
                        || truth.kit.foot_ticks > 0
                        || snap.own.kit.foot_ticks > 0);
                if !struck {
                    worst = worst
                        .max(r.pos.distance(truth.pos) + r.vel.distance(truth.vel) / HZ as f32);
                }
                // Crawling up a quarter pipe's wall is slow, not wedged.
                let climbing = truth.vel.y > 0.25;
                slow = if truth.speed() < 2. && !climbing {
                    slow + 1
                } else {
                    0
                };
                longest_stall = longest_stall.max(slow);
                if truth.speed() >= 10. {
                    fast += 1;
                }
            }
            println!(
                "{map:?} breed {breed} worst {worst} fast {fast} longest stall {longest_stall}"
            );
            assert!(worst < 0.001, "{map:?} breed {breed}: {worst} m");
            // This blind circle drives into scenery. A hard turn may
            // drop below a trot, but holding drive should never wedge.
            assert!(longest_stall < HZ, "stalled for {longest_stall} ticks");
            assert!(fast > HZ * 15, "below a trot for most of the run");
        }
    }
}

#[test]
fn pressing_into_a_wall_keeps_a_line_and_steering_out_releases_it() {
    let mut g = ride(ArenaId::Coop);
    let r = &mut g.seats.get_mut(&1).unwrap().r;
    r.pos = Vec3::new(0., 0.004, 0.);
    r.vel = Vec3::X * 20.;
    let mut contact = None;
    for seq in 1..=120 {
        let yaw = if contact.is_some_and(|tick| seq > tick + 12) {
            -16384
        } else {
            16384
        };
        step(
            &mut g,
            Input {
                seq,
                forward: 127,
                slot: crate::ARENA_MOVEMENT,
                yaw,
                ..Default::default()
            },
        );
        let r = g.rider(1).unwrap();
        if r.vel.z.abs() > 3. {
            contact.get_or_insert(seq);
        }
        if let Some(tick) = contact {
            if seq <= tick + 12 {
                assert!(
                    r.speed() >= 9.99,
                    "speed {} after {} ticks",
                    r.speed(),
                    seq - tick
                );
            }
            if seq == tick + 30 {
                assert!(r.vel.x < -1., "pulling away failed: {:?}", r.vel);
                return;
            }
        }
    }
    panic!("wall fixture missed");
}

#[test]
fn xl_mounted_riders_glance_at_the_scaled_lip() {
    use crate::coop_return::{LIP, local, radial};
    let map = ArenaId::CoopXl;
    for out in [Vec3::X, Vec3::NEG_Z, (Vec3::X + Vec3::Z).normalize()] {
        let centre = Vec3::Z
            * if out.z == 0. {
                0.
            } else {
                43. * out.z.signum()
            };
        let mut r = Rider::spawn_for(map, 1, 0);
        r.pos = map.scale_xz(centre + out * (LIP - 0.05)).with_y(8.);
        r.vel = out * 16.;
        r.grounded = false;
        crate::move_breakaway_on(map, &mut r, Input::default(), false);
        let radius = radial(local(map, r.pos)).length();
        assert!((LIP - 0.02..LIP).contains(&radius), "{out} at {}", r.pos);
        assert!(r.vel.dot(out).abs() < 0.1);
    }
}
