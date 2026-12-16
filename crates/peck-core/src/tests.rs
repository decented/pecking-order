use super::*;

#[test]
fn authority_accepts_input_slot_flags_only_from_their_rules_version() {
    use crate::authority::{Authority, Delivery, Event, Player, PlayerId, Time};

    let time = Time::at_tick(1, HZ).unwrap();
    let rider = PlayerId(1);
    for schema in [34, 35, 61, ARENA_CONTROL_VERSION] {
        let mut game = Game::from_recorded_rules(Rules::default(), 42, schema).unwrap();
        game.on_event(
            time,
            Event::Joined(Player {
                id: rider,
                identity: None,
                metadata: Vec::new(),
            }),
        )
        .unwrap();
        let mut newest = 0;
        for (index, (slot, accepted)) in [
            (3, true),
            (ANALOG_MOVEMENT | 2, schema >= 35),
            (ARENA_MOVEMENT | 2, schema >= ARENA_CONTROL_VERSION),
            (
                ANALOG_MOVEMENT | ARENA_MOVEMENT | 2,
                schema >= ARENA_CONTROL_VERSION,
            ),
            (4, false),
            (ANALOG_MOVEMENT | ARENA_MOVEMENT | 4, false),
        ]
        .into_iter()
        .enumerate()
        {
            let seq = index as u32 + 1;
            let input = Input {
                seq,
                slot,
                ..Input::default()
            };
            game.on_event(
                time,
                Event::Message {
                    player: rider,
                    delivery: Delivery::Lossy,
                    bytes: encode(&Inputs {
                        version: schema,
                        received: 0,
                        frames: [input; 4],
                    }),
                },
            )
            .unwrap();
            if accepted {
                newest = seq;
            }
            assert_eq!(
                game.seat_input(1).unwrap().1,
                newest,
                "v{schema}, slot {slot}"
            );
        }
    }
}

#[test]
fn arena_movement_flags_leave_equipment_selection_intact() {
    let input = Input {
        slot: ANALOG_MOVEMENT | ARENA_MOVEMENT | 2,
        ..Input::default()
    };
    assert_eq!(input.equipment_slot(), 2);
    assert!(input.analog_movement());
}

#[test]
fn selecting_snapshot_recipients_preserves_the_match_state_and_packet_bytes() {
    use crate::authority::{Authority, Command, Delivery, Event, Player, PlayerId, Target, Time};

    let mut full = Game::new(Rules::default(), 42);
    let time = Time::at_tick(1, HZ).unwrap();
    for id in 1..=3 {
        full.on_event(
            time,
            Event::Joined(Player {
                id: PlayerId(id),
                identity: None,
                metadata: Vec::new(),
            }),
        )
        .unwrap();
    }
    let mut limited = full.clone();
    let mut expected = full.tick(time).unwrap();
    expected.retain(|command| {
        !matches!(command, Command::Send {
            target: Target::Player(id),
            delivery: Delivery::Lossy,
            ..
        } if *id != PlayerId(2))
    });
    let sent = limited.tick_with_snapshots(time, |_, id| id == 2).unwrap();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent, expected);
    assert_eq!(limited.state_hash().unwrap(), full.state_hash().unwrap());
}

fn rider(pos: Vec3, vel: Vec3) -> Rider {
    let mut r = Rider::spawn(1, 0);
    r.pos = pos;
    r.vel = vel;
    r
}
#[test]
fn timed_hop_preserves_the_incoming_pace() {
    let start = rider(Vec3::new(0., 0.003, -15.), Vec3::Z * 19.);
    let mut hop = start;
    let mut brake = start;
    move_tick(
        &mut hop,
        Input {
            buttons: JUMP,
            ..Input::default()
        },
        true,
    );
    move_tick(&mut brake, Input::default(), true);
    assert!((hop.speed() - 19.).abs() < 0.001 && hop.vel.y > 7.);
    assert!(brake.speed() < hop.speed());
}
#[test]
fn surf_converts_height_to_speed_on_the_exported_bank() {
    let mut r = rider(Vec3::new(28., 9.35, -15.), Vec3::Z * 6.);
    let y = r.pos.y;
    for seq in 1..40 {
        move_tick(
            &mut r,
            Input {
                seq,
                side: 1,
                ..Input::default()
            },
            true,
        );
    }
    println!(
        "surf height {y:.2} -> {:.2}, speed 6 -> {:.2}",
        r.pos.y,
        r.speed()
    );
    assert!(r.pos.y < y - 1.0 && r.speed() > 7. && !r.grounded);
}
#[test]
fn strafe_turns_gain_speed_and_high_speed_gains_taper() {
    fn gain(speed: f32) -> f32 {
        let mut r = rider(Vec3::new(0., 9., 15.), Vec3::Z * speed);
        move_tick(
            &mut r,
            Input {
                side: 1,
                yaw: 1,
                ..Input::default()
            },
            true,
        );
        r.vel.x
    }
    assert!(gain(12.) > 0.5 && gain(34.) < gain(12.) * 0.6 && gain(MAX_RIDE_SPEED).abs() < 0.001);
}
#[test]
fn flap_stride_and_training_blast() {
    let mut r = rider(Vec3::new(0., 0.003, 16.), Vec3::Z * 8.);
    move_tick(
        &mut r,
        Input {
            side: 1,
            yaw: 900,
            buttons: JUMP,
            ..Input::default()
        },
        true,
    );
    assert!(r.vel.x > 1.);
    move_tick(&mut r, Input::default(), true);
    let initial = r.speed();
    move_tick(
        &mut r,
        Input {
            buttons: JUMP,
            ..Input::default()
        },
        true,
    );
    assert!(r.flapped && r.vel.y > 10. && (r.speed() - initial).abs() < 0.001);
    let mut egg = rider(Vec3::new(0., 0.003, 16.), Vec3::Z * (MAX_RIDE_SPEED - 1.));
    move_tick(
        &mut egg,
        Input {
            buttons: EGG_JUMP,
            ..Input::default()
        },
        true,
    );
    assert!(egg.hp == 80 && egg.vel.y > 12. && egg.speed() <= MAX_RIDE_SPEED + 0.001);
}
#[test]
fn slide_has_a_finite_low_friction_window() {
    let mut r = rider(Vec3::new(0., 0.003, 16.), Vec3::Z * 16.);
    for _ in 0..59 {
        move_tick(
            &mut r,
            Input {
                buttons: SLIDE,
                ..Input::default()
            },
            true,
        );
    }
    assert!(r.crouched && r.slide == 1 && r.speed() > 11.);
    move_tick(
        &mut r,
        Input {
            buttons: SLIDE,
            ..Input::default()
        },
        true,
    );
    assert_eq!(r.slide, 0);
}

#[test]
fn rim_catches_an_airborne_rider_above_the_track_wall() {
    let mut r = rider(Vec3::new(-67.1, 11.48, -29.9), Vec3::new(-16., 1.1, 0.8));
    for _ in 0..600 {
        move_tick(
            &mut r,
            Input {
                side: -127,
                buttons: JUMP,
                ..Default::default()
            },
            false,
        );
        assert!(
            r.pos.x >= -arena::HALF_WIDTH && r.pos.y >= -0.01 && r.pos.z.abs() < arena::HALF_LENGTH
        );
    }
}

#[test]
fn simultaneous_wall_contacts_keep_every_rider_in_the_stadium() {
    let mut riders: Vec<_> = (1..=16).map(|n| Rider::spawn(n, 0)).collect();
    for tick in 1..=36000u32 {
        for (k, r) in riders.iter_mut().enumerate() {
            let i = Input {
                seq: tick,
                yaw: (tick * 62 + k as u32 * 7000) as i16,
                side: if (tick / 60 + k as u32).is_multiple_of(2) {
                    72
                } else {
                    -72
                },
                forward: 110,
                buttons: JUMP,
                ..Default::default()
            };
            move_tick(r, i, false);
            assert!(
                r.pos.x.abs() < arena::HALF_WIDTH
                    && r.pos.z.abs() < arena::HALF_LENGTH
                    && r.pos.y > -0.05,
                "escaped at tick {tick}: {r:?}"
            );
        }
    }
}

#[test]
fn a_rider_can_complete_the_outer_oval_on_both_banked_turns() {
    use std::f32::consts::PI;
    let radius = 54.;
    let mut points = vec![Vec3::new(radius, 0., 43.)];
    for j in 1..=32 {
        let angle = PI * j as f32 / 32.;
        points.push(Vec3::new(
            radius * angle.cos(),
            0.,
            43. + radius * angle.sin(),
        ));
    }
    points.push(Vec3::new(-radius, 0., -43.));
    for j in 1..=32 {
        let angle = PI + PI * j as f32 / 32.;
        points.push(Vec3::new(
            radius * angle.cos(),
            0.,
            -43. + radius * angle.sin(),
        ));
    }
    points.push(Vec3::X * radius);
    let mut r = rider(Vec3::new(radius, 2.52, 0.), Vec3::Z * 8.);
    let mut gate = 0;
    let mut metres = 0.;
    for tick in 1..=6600 {
        let delta = points[gate] - r.pos.with_y(0.);
        let input = Input {
            seq: tick,
            forward: 127,
            yaw: (delta.x.atan2(delta.z) * 10430.378) as i32 as i16,
            ..Default::default()
        };
        let prev = r.pos;
        move_tick(&mut r, input, false);
        metres += r.pos.distance(prev);
        assert!(
            r.pos.y > 1. && r.pos.y < 4.,
            "bank height at waypoint {gate}: {:?}",
            r.pos
        );
        if delta.length() < 1.5 {
            gate += 1;
            if gate == points.len() {
                println!("Outer circuit: {metres:.1} m over {tick} ticks");
                break;
            }
        }
    }
    assert_eq!(gate, points.len());
    assert!(metres > 500.);
}

#[test]
fn mounted_drive_builds_over_several_footfalls_and_brakes_on_release() {
    let mut r = rider(Vec3::new(54., 2.52, -41.), Vec3::ZERO);
    let mut old = r;
    let input = Input {
        forward: 1,
        ..Default::default()
    };
    for tick in 1..=330 {
        move_tick(&mut r, input, false);
        move_with_rules(ArenaId::Coop, &mut old, input, false, 13);
        if [60, 120, 240, 330].contains(&tick) {
            println!(
                "tick {tick}: {:.2} m/s (previous {:.2})",
                r.speed(),
                old.speed()
            );
        }
        if tick == 60 {
            assert!((4.3..5.3).contains(&r.speed()) && (old.speed() - 8.).abs() < 0.15);
        }
    }
    assert!((r.speed() - GALLOP_SPEED).abs() < 0.3, "{}", r.speed());
    for _ in 0..20 {
        move_tick(&mut r, Input::default(), false);
    }
    assert!(r.speed() < 2.5);
}

#[test]
fn stick_pressure_changes_speed_while_digital_inputs_keep_full_drive() {
    let start = rider(Vec3::new(54., 2.52, -41.), Vec3::ZERO);
    let run = |input, schema| {
        let mut rider = start;
        for _ in 0..100 {
            move_with_rules(ArenaId::Coop, &mut rider, input, false, schema);
        }
        rider
    };
    let keyboard = Input {
        forward: 1,
        ..Default::default()
    };
    let stick = Input {
        forward: 24,
        slot: ANALOG_MOVEMENT | 2,
        ..Default::default()
    };
    assert_eq!(stick.equipment_slot(), 2);
    let current = run(keyboard, VERSION);
    let low = run(stick, VERSION);
    let previous = run(keyboard, 34);
    assert_eq!(current, previous);
    assert!((3.5..5.).contains(&low.speed()) && current.speed() > low.speed() + 1.);
    let full = run(
        Input {
            forward: 127,
            ..stick
        },
        VERSION,
    );
    assert_eq!(full, current);
}

#[test]
fn crosshair_matches_rider_stance_and_intact_signs() {
    let game = Game::new(
        Rules {
            bots: 3,
            ..Default::default()
        },
        1,
    );
    let mut rival = game.snapshot(1001).unwrap().others[0];
    rival.xyz = [0, 0, 28 * 128];
    rival.motion = RideMotion::new(false, true, false);
    rival.mounted = true;
    let head = Vec3::Y * 1.85;
    assert!(rival.sight_intersection(head, Vec3::Z).is_some());
    assert!(
        rival
            .sight_intersection(head + Vec3::X * 0.60, Vec3::Z)
            .is_none()
    );
    rival.mounted = false;
    assert!(rival.sight_intersection(head, Vec3::Z).is_none());
    rival.motion = RideMotion::new(true, true, false);
    assert!(rival.sight_intersection(Vec3::Y * 1.3, Vec3::Z).is_none());
    let mut arena = ArenaView::default();
    let eye = arena.map.signs()[0] - Vec3::Z * 0.5;
    assert!((arena.sight_limit(eye, Vec3::Z, 1.) - 0.5).abs() < 0.001);
    arena.sign_damage[0] = 90;
    assert!(arena.sight_limit(eye, Vec3::Z, 1.) > 0.99);
}

/// Where a rider ends up after two seconds driving east off The Coop
/// oval's west deck, from each start in -67.55..=-67.40 (a centimetre
/// apart), set down on the deck or dropped onto it from 0.4 m.
fn off_the_west_deck(schema: u8) -> Vec<[Vec3; 2]> {
    let deck = 6.2428;
    let input = Input {
        forward: 1,
        yaw: 16384,
        ..Default::default()
    };
    (0..=15)
        .map(|step| {
            let x = -67.55 + step as f32 * 0.01;
            [0.001, 0.4].map(|drop| {
                let mut r = rider(Vec3::new(x, deck + drop, 0.), Vec3::ZERO);
                r.yaw = input.yaw;
                for _ in 0..120 {
                    move_with_rules(ArenaId::CoopOval, &mut r, input, false, schema);
                }
                r.pos
            })
        })
        .collect()
}

/// From v73 a hull with no flat top meets a rider with a top bevel: the
/// back face of the west banking no longer stands as a wall at the deck's
/// edge, and every start rolls on down it, a little further the further
/// east it set out.
#[test]
fn the_west_deck_edge_holds_no_rider_from_v73() {
    let ends = off_the_west_deck(HULL_BEVEL_VERSION);
    for (step, pair) in ends.iter().enumerate() {
        for end in pair {
            assert!(end.x > -50. && end.y < 0.5, "start {step}: {end}");
        }
    }
    for both in ends.windows(2) {
        for drop in 0..2 {
            let gap = both[0][drop].distance(both[1][drop]);
            assert!(gap < 1., "{} to {}", both[0][drop], both[1][drop]);
        }
    }
}

/// Under v72 the same edge still pins a rider at x = -67.48 for good,
/// while a start a centimetre on is dropped down the banking.
#[test]
fn the_west_deck_edge_still_pins_a_rider_under_v72() {
    let ends = off_the_west_deck(GOOSE_TRAIL_VERSION);
    let pinned = |end: &Vec3| (end.x + 67.481).abs() < 0.01 && (end.y - 6.2428).abs() < 0.01;
    assert!(ends.iter().all(|pair| pinned(&pair[0])));
    assert!(ends.iter().any(|pair| pinned(&pair[1])));
    assert!(ends.iter().any(|pair| pair[1].x > -50.));
}
