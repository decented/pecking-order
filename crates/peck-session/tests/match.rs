use peck_session::{authority::*, *};
#[test]
fn replay_and_restore_match_every_tick() {
    let dir = std::env::temp_dir().join(format!("peck-replay-test-{}", std::process::id()));
    let rules = Rules {
        bots: 3,
        ..Default::default()
    };
    let mut run = Runner::new(&dir, rules, 788).unwrap();
    run.events.push(Action::Join(1));
    let mut mirror = None;
    let mut view = ClientView::default();
    let outfit = Appearance {
        breed: 2,
        rider: 30,
        headwear: 1,
        eyewear: 2,
        neckwear: 1,
        trim: 5,
        coat_rgb: Some([12, 114, 131]),
        ..Default::default()
    }
    .pack();
    for tick in 1..=300 {
        let input = Input {
            seq: tick,
            forward: 100,
            livery: outfit,
            yaw: (tick * 173) as i16,
            buttons: JUMP | FIRE,
            ..Default::default()
        };
        let bytes = view.packet(input);
        run.events.push(Action::Input(1, bytes.clone()));
        let time = Time::at_tick(tick as u64, HZ).unwrap();
        if let Some(other) = &mut mirror {
            let other: &mut Game = other;
            other
                .on_event(
                    time,
                    Event::Message {
                        player: PlayerId(1),
                        delivery: Delivery::Lossy,
                        bytes,
                    },
                )
                .unwrap();
            other.tick(time).unwrap();
        }
        for c in run.step().unwrap() {
            if let Command::Send {
                bytes, delivery, ..
            } = c
            {
                assert!(bytes.len() <= 1024);
                match delivery {
                    Delivery::Lossy => view.receive(&bytes),
                    Delivery::Reliable => view.standings(&bytes),
                }
            }
        }
        if let Some(other) = &mirror {
            assert_eq!(run.game.state_hash().unwrap(), other.state_hash().unwrap());
        }
        if tick == 144 {
            mirror = Some(Game::restore(&encode(&rules), &run.game.checkpoint().unwrap()).unwrap());
        }
    }
    assert_eq!(view.latest.as_ref().unwrap().own.livery, outfit);
    run.flush().unwrap();
    assert_eq!(replay(&run.path).unwrap(), 300);
    assert_eq!(view.scores[&1].rider, 30);
    assert_eq!(view.scores.len(), 4);
    let folder = run.path.parent().unwrap();
    let legacy = folder.join("zzz-legacy.peck");
    let damaged = folder.join("zzz-damaged.peck");
    std::fs::write(&legacy, b"PECKREC7").unwrap();
    std::fs::write(&damaged, b"PECKREC8").unwrap();
    assert_eq!(latest_record(folder).as_ref(), Some(&run.path));
    std::fs::remove_file(legacy).unwrap();
    std::fs::remove_file(damaged).unwrap();
    std::fs::remove_file(&run.path).unwrap();
}
#[test]
fn sixteen_bot_ten_minute_budget() {
    let mut g = Game::new(
        Rules {
            bots: 16,
            ..Default::default()
        },
        776,
    );
    let mut times = Vec::new();
    let mut ended = 0;
    for _ in 0..MATCH_TICKS {
        let t = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
        let start = std::time::Instant::now();
        g.tick(t).unwrap();
        times.push(start.elapsed().as_micros());
        if g.outcome().is_some() {
            ended += 1;
            g = Game::new(
                Rules {
                    bots: 16,
                    ..Default::default()
                },
                776 + ended,
            );
        }
    }
    times.sort_unstable();
    let p99 = times[times.len() * 99 / 100];
    println!("16 bots, 36000 active ticks, {ended} completed matches, p99 {p99} us");
    assert!(ended > 0 && p99 < 4000);
}
