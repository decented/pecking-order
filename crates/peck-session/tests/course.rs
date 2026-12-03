//! Drive a complete lap using the same messages that arrive from a keyboard.
//! Every checkpoint must be traversable in order, including the access ramp.
use peck_session::{authority::*, *};
#[test]
fn every_training_gate_can_be_ridden_in_one_lap() {
    ride_lap(false);
}

#[test]
fn the_egg_launcher_finishes_the_unassisted_course_and_records_all_splits() {
    ride_lap(true);
}

#[test]
fn all_range_targets_can_be_hit_from_the_start_and_the_result_replays() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-firing-range-{}", std::process::id()));
    let mut runner = Runner::new(&dir, Rules::target_practice(), 17)?;
    runner.events.push(Action::Join(1));
    runner.step()?;
    let player = runner.game.rider(1).unwrap();
    assert_eq!(player.kit.slots[0].weapon, Weapon::Seed);
    let targets = 1001..1001 + u64::from(PRACTICE_TARGETS);
    for id in targets.clone() {
        let target = runner.game.rider(id).unwrap();
        assert!(
            !ArenaId::Coop.occluded(player.eye(), target.eye() - Vec3::Y * 0.45),
            "obstructed target {id}"
        );
    }
    for _ in 0..240 {
        let Some(target) = targets
            .clone()
            .filter_map(|id| runner.game.rider(id))
            .find(|r| r.hp > 0)
        else {
            break;
        };
        let shooter = runner.game.rider(1).unwrap();
        let delta = target.eye() - Vec3::Y * 0.45 - shooter.eye();
        let tick = runner.game.tick_no;
        let input = Input {
            seq: tick,
            view: tick,
            yaw: (delta.x.atan2(delta.z) * 10430.378) as i32 as i16,
            pitch: (delta.y.atan2(delta.x.hypot(delta.z)) * 20860.75) as i16,
            buttons: FIRE,
            ..Input::default()
        };
        runner.events.push(Action::Input(
            1,
            encode(&Inputs {
                version: VERSION,
                received: tick,
                frames: [input; 4],
            }),
        ));
        runner.step()?;
    }
    assert_eq!(runner.game.outcome(), Some(1));
    assert_eq!(
        runner.game.rider(1).unwrap().score,
        i16::from(PRACTICE_TARGETS)
    );
    runner.flush()?;
    assert_eq!(replay(&runner.path)?, runner.game.tick_no);
    drop(runner);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

fn ride_lap(use_launcher: bool) {
    let mut game = Game::new(
        Rules {
            map: Default::default(),
            difficulty: 1,
            practice: true,
            bots: 0,
            seats: 1,
            mode: Mode::FreeForAll,
            twists: Default::default(),
        },
        1,
    );
    game.on_event(
        Time::at_tick(1, HZ).unwrap(),
        Event::Joined(Player {
            id: PlayerId(1),
            identity: None,
            metadata: vec![],
        }),
    )
    .unwrap();
    let mut access = 0;
    let mut bridge_aligned = false;
    let mut last_gate = 0;
    let mut entered = 0;
    for tick in 1..=9000u32 {
        let s = game.snapshot(1).unwrap();
        let r = s.own;
        let gate = s.trial.gate;
        if gate != last_gate {
            println!("gate {last_gate} passed at {tick}, pos {:?}", r.pos);
            last_gate = gate;
            entered = tick;
        }
        let (x, z, _) = GATES[gate as usize];
        let mut target = Vec3::new(x, 0., z);
        if gate == 2 && access < 2 {
            target = if access == 0 {
                Vec3::new(-30.8, 0., -49.4)
            } else {
                Vec3::new(-30.8, 0., -15.)
            };
            if (r.pos.with_y(0.) - target).length() < 1.4 {
                access += 1;
            }
        }
        if gate == 4 && !bridge_aligned {
            target = Vec3::new(-19.8, 0., 0.);
            if (r.pos.with_y(0.) - target).length() < 1.3 && r.grounded {
                bridge_aligned = true;
                target = Vec3::new(x, 0., z);
            }
        }
        // Aim through the checkpoint and compensate a little for lateral momentum.
        let raw = target - r.pos.with_y(0.);
        let d = raw - r.vel.with_y(0.) * 0.18;
        let mut i = Input {
            seq: tick,
            view: tick.saturating_sub(1),
            yaw: (d.x.atan2(d.z) * 10430.378) as i32 as i16,
            forward: 127,
            ..Default::default()
        };
        if raw.length() < 7. {
            match gate {
                0 => i.buttons = JUMP,
                1 | 3 => {
                    i.buttons = JUMP;
                    i.side = 25;
                    i.yaw = r.yaw.wrapping_add(160);
                }
                2 if access >= 2 => {
                    i.side = 10;
                }
                4 if bridge_aligned => {
                    if r.grounded || (r.vel.y < 3. && !r.flapped && r.prev & JUMP == 0) {
                        i.buttons = JUMP;
                    }
                }
                5 if raw.length() < 3.5 && r.grounded && r.prev & EGG_JUMP == 0 => {
                    if use_launcher {
                        i.pitch = -32767;
                        i.buttons = FIRE;
                    } else {
                        i.buttons = EGG_JUMP;
                    }
                }
                6 if raw.length() < 4.5 => i.buttons = SLIDE,
                _ => {}
            }
        }
        let now = Time::at_tick(tick as u64, HZ).unwrap();
        game.on_event(
            now,
            Event::Message {
                player: PlayerId(1),
                delivery: Delivery::Lossy,
                bytes: encode(&Inputs {
                    version: VERSION,
                    received: tick.saturating_sub(1),
                    frames: [i; 4],
                }),
            },
        )
        .unwrap();
        game.tick(now).unwrap();
        let trial = game.snapshot(1).unwrap().trial;
        if trial.best > 0 {
            let splits = trial.splits.unwrap();
            assert!(splits[0] > 0 && splits.windows(2).all(|pair| pair[1] > pair[0]));
            assert_eq!(splits[6], trial.best);
            println!(
                "Finished in {:.2} s; gate ticks {splits:?}",
                trial.best as f32 / 60.
            );
            return;
        }
        assert!(
            tick - entered < 2200,
            "stuck at gate {gate} access {access} pos {:?} vel {:?}",
            r.pos,
            r.vel
        );
    }
    panic!("lap unfinished");
}
