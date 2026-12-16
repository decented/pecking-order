//! Rules v71: the Zap Cannon chains, heats, wears, explodes and can be thrown.
use super::zap::ZapHeat;
use super::*;

const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}

/// A fight in the open at the current rules: rider 1 holds a fresh Zap
/// Cannon, and riders 2 onwards stand at `rivals`, mounted and well.
fn field(rivals: &[Vec3]) -> Game {
    let mut game = Game::new(Rules::default(), 19);
    game.tick_no = 1000;
    game.started = Some(0);
    for id in 1..=rivals.len() as u64 + 1 {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    for (id, at) in std::iter::once(&Vec3::ZERO).chain(rivals).enumerate() {
        let r = &mut game.seats.get_mut(&(id as u64 + 1)).unwrap().r;
        r.pos = FIELD + *at;
        r.vel = Vec3::ZERO;
        r.yaw = 0;
        r.spawn_tick = 0;
        r.hp = 100;
    }
    let r = &mut game.seats.get_mut(&1).unwrap().r;
    r.kit.slots[0] = Slot {
        weapon: Weapon::Zap,
        ammo: ZAP_LIFE,
    };
    r.kit.selected = 1;
    game
}

/// One tick of rider 1's arc along +Z, landing on a bite.
fn bite(game: &mut Game) {
    game.tick_no = game.tick_no.next_multiple_of(ZAP_EVERY);
    let eye = game.rider(1).unwrap().eye();
    game.zap_arc(1, eye, Vec3::Z);
}

fn hurt(game: &Game, id: u64) -> i16 {
    100 - game.rider(id).unwrap().hp
}

fn heat(game: &Game) -> ZapHeat {
    game.seats[&1].zap.unwrap()
}

fn wear(game: &Game) -> Option<u8> {
    let slot = game.rider(1).unwrap().kit.slots[0];
    (slot.weapon == Weapon::Zap && slot.ammo > 0).then(|| zap_wear(slot.ammo))
}

fn wrecks(game: &Game) -> Vec<(ZapWreck, u8)> {
    game.field
        .objects
        .iter()
        .filter(|o| o.kind == ObjectKind::ZapWreck)
        .map(|o| ZapWreck::from_yaw(o.yaw))
        .collect()
}

/// Hold the trigger for `ticks`, then let it go and cool right down.
fn burst(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick_no += 1;
        game.zap_upkeep(&[1]);
    }
    cool(game);
}

fn cool(game: &mut Game) {
    for _ in 0..200 {
        game.tick_no += 1;
        game.zap_upkeep(&[]);
    }
}

#[test]
fn the_arc_chains_through_four_mounted_riders_biting_less_each_link() {
    let line = [0., 4., 8., 12., 16.].map(|x| Vec3::new(x, 0., 8.));
    let mut game = field(&line);
    bite(&mut game);
    let taken: Vec<i16> = (2..=6).map(|id| hurt(&game, id)).collect();
    assert_eq!(taken, [4, 3, 2, 1, 0], "the fifth rider is past the chain");
    assert_eq!(
        (0..4).map(zap_chain_damage).collect::<Vec<_>>(),
        [4, 3, 2, 1]
    );
    assert_eq!(hurt(&game, 1), 0, "the shooter is untouched");
    // A gap wider than the chain's reach stops it.
    let mut game = field(&[Vec3::Z * 8., Vec3::new(13., 0., 8.)]);
    bite(&mut game);
    assert_eq!((hurt(&game, 2), hurt(&game, 3)), (4, 0));
}

#[test]
fn the_chain_never_jumps_to_a_rider_on_foot() {
    let mut game = field(&[Vec3::Z * 8., Vec3::new(5., 0., 8.), Vec3::new(2., 0., 4.)]);
    for id in [3, 4] {
        game.seats.get_mut(&id).unwrap().r.kit.foot_ticks = 40;
    }
    bite(&mut game);
    assert_eq!(hurt(&game, 2), 4);
    assert_eq!((hurt(&game, 3), hurt(&game, 4)), (0, 0), "on foot: no link");
    // The beam itself still finishes a rider on foot it is aimed at, but
    // the chain goes no further.
    let mut game = field(&[Vec3::Z * 8., Vec3::new(4., 0., 8.)]);
    game.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 40;
    game.seats.get_mut(&3).unwrap().r.kit.foot_ticks = 40;
    bite(&mut game);
    assert!(hurt(&game, 2) > 0);
    assert_eq!(hurt(&game, 3), 0);
    assert_eq!(hurt(&game, 1), 0, "it had someone to take");
}

#[test]
fn with_nobody_in_reach_the_arc_bites_its_shooter_and_runs_hotter() {
    let mut game = field(&[Vec3::Z * 40.]);
    bite(&mut game);
    assert_eq!(hurt(&game, 1), ZAP_SELF_BITE);
    assert_eq!(hurt(&game, 2), 0);
    let r = game.rider(1).unwrap();
    assert!(
        r.beam.distance(r.pos) < 2.,
        "the arc comes back to the shooter"
    );
    // Half as much heat again as holding it alone.
    assert_eq!(heat(&game).heat, zap_rise(0) / 2);
    game.tick_no += 1;
    game.zap_upkeep(&[1]);
    assert_eq!(heat(&game).heat, zap_rise(0) / 2 + zap_rise(0));
}

#[test]
fn at_full_heat_the_cannon_explodes_and_throws_its_rider() {
    let mut game = field(&[Vec3::Z * 40.]);
    let limit = u32::from(ZAP_STAGE_SECONDS[0]) * HZ;
    for _ in 1..limit {
        game.tick_no += 1;
        game.zap_upkeep(&[1]);
    }
    assert_eq!(wear(&game), Some(0), "one tick short, still in hand");
    assert_eq!(game.rider(1).unwrap().kit.foot_ticks, 0);
    let held = ZapGauge::unpack(game.rider(1).unwrap().kit.charge);
    assert_eq!((held.heat, held.wear), (31, 0), "white hot");
    game.tick_no += 1;
    game.zap_upkeep(&[1]);
    let r = game.rider(1).unwrap();
    assert_eq!(wear(&game), None, "the cannon is gone");
    assert!(r.kit.foot_ticks > 0, "the shooter is thrown");
    assert!(r.hp <= 100 - ZAP_BLAST_DAMAGE);
    assert_eq!(wrecks(&game), [(ZapWreck::Exploded, 0)]);
    assert_eq!(heat(&game), ZapHeat::default());
}

#[test]
fn the_cannon_wears_from_eight_seconds_to_two_then_sputters_out() {
    let mut game = field(&[Vec3::Z * 40.]);
    for (stage, seconds) in ZAP_STAGE_SECONDS.into_iter().enumerate() {
        let limit = u32::from(seconds) * HZ;
        assert_eq!(wear(&game), Some(stage as u8));
        assert_eq!(
            ZapGauge::unpack(stage as u8 * 32).hold_seconds(),
            Some(seconds)
        );
        // A tick more than this stage allows blows it up...
        let mut blown = game.clone();
        for _ in 0..limit {
            blown.tick_no += 1;
            blown.zap_upkeep(&[1]);
        }
        assert_eq!(wear(&blown), None, "stage {stage}");
        assert_eq!(wrecks(&blown), [(ZapWreck::Exploded, stage as u8)]);
        // ... and a tick less is a use.
        burst(&mut game, limit - 1);
    }
    assert_eq!(wear(&game), Some(ZAP_WRECK));
    // The wreck's last burst runs two seconds and never explodes.
    for _ in 1..ZAP_FINAL_TICKS {
        game.tick_no += 1;
        game.zap_upkeep(&[1]);
    }
    assert_eq!(wear(&game), Some(ZAP_WRECK));
    game.tick_no += 1;
    game.zap_upkeep(&[1]);
    assert_eq!(wear(&game), None);
    assert_eq!(game.rider(1).unwrap().kit.foot_ticks, 0, "still mounted");
    assert_eq!(game.rider(1).unwrap().hp, 100);
    assert_eq!(wrecks(&game), [(ZapWreck::Sputtered, ZAP_WRECK)]);
    // A shorter last burst ends it as well, as soon as it is let go.
    let mut game = field(&[Vec3::Z * 40.]);
    game.seats.get_mut(&1).unwrap().r.kit.slots[0].ammo = 5;
    burst(&mut game, 3);
    assert_eq!(wear(&game), None);
}

#[test]
fn taps_barely_wear_the_cannon() {
    let mut game = field(&[Vec3::Z * 40.]);
    for _ in 0..9 {
        burst(&mut game, ZAP_USE_TICKS as u32 - 1);
    }
    assert_eq!(wear(&game), Some(0), "nine taps are under one use");
    burst(&mut game, 1);
    assert_eq!(wear(&game), Some(1), "ten taps are one");
    burst(&mut game, ZAP_USE_TICKS as u32);
    assert_eq!(wear(&game), Some(2), "a full second is a use");
}

#[test]
fn it_cools_fully_in_three_seconds() {
    let mut game = field(&[Vec3::Z * 40.]);
    for _ in 0..HZ * 7 {
        game.tick_no += 1;
        game.zap_upkeep(&[1]);
    }
    for _ in 0..HZ * 3 {
        game.tick_no += 1;
        game.zap_upkeep(&[]);
    }
    assert_eq!(heat(&game).heat, 0);
}

#[test]
fn a_double_press_of_cycle_throws_the_cannon_away() {
    let press = |gap: u32| {
        let mut game = field(&[Vec3::Z * 40.]);
        let mut buttons = vec![CYCLE];
        buttons.extend(std::iter::repeat_n(0, gap as usize - 1));
        buttons.push(CYCLE);
        buttons.push(0);
        for b in buttons {
            game.seats.get_mut(&1).unwrap().last.buttons = b;
            step(&mut game);
        }
        game
    };
    let game = press(ZAP_DISCARD_TICKS);
    assert_eq!(wear(&game), None, "thrown");
    assert_eq!(wrecks(&game), [(ZapWreck::Thrown, 0)]);
    let r = game.rider(1).unwrap();
    assert_eq!(
        r.kit.handheld(),
        Weapon::Sling,
        "the first press's pick stays"
    );
    // Nobody can take it up.
    assert_eq!(ObjectKind::ZapWreck.dropped_weapon(), None);
    // Too slow: two separate presses only cycle.
    let game = press(ZAP_DISCARD_TICKS + 8);
    assert_eq!(wear(&game), Some(0));
    assert!(wrecks(&game).is_empty());
}

#[test]
fn the_heat_and_wear_reach_every_client_in_the_charge_byte() {
    let mut game = field(&[Vec3::Z * 8.]);
    game.seats.get_mut(&1).unwrap().r.kit.slots[0].ammo = ZAP_LIFE - 2 * ZAP_USE;
    for _ in 0..HZ {
        game.tick_no += 1;
        game.zap_upkeep(&[1]);
    }
    let gauge = ZapGauge::unpack(game.rider(1).unwrap().kit.charge);
    assert_eq!(gauge.wear, 2);
    assert_eq!(gauge.heat, 8, "a quarter of four seconds");
    let seen = game.snapshot(2).unwrap();
    let rival = seen.others.iter().find(|o| o.id == 1).unwrap();
    assert_eq!(
        ZapGauge::of(seen.version, rival.held, rival.charge),
        Some(gauge)
    );
    assert_eq!(ZapGauge::of(BRAWL_VERSION, rival.held, rival.charge), None);
}

#[test]
fn a_crowded_snapshot_with_wrecks_still_fits_one_datagram() {
    let rivals: Vec<Vec3> = (0..22)
        .map(|n| Vec3::new((n % 6) as f32 * 3., 0., 6. + (n / 6) as f32 * 3.))
        .collect();
    let mut game = field(&rivals);
    for id in 1..=23 {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.kit.slots = [Slot {
            weapon: Weapon::Zap,
            ammo: ZAP_LIFE,
        }; 3];
        r.kit.selected = 1;
        r.kit.charge = 255;
    }
    for n in 0..30 {
        let mut o = weapons::object(
            ObjectKind::ZapWreck,
            1,
            Vec3::X * n as f32,
            Vec3::new(9., 9., 9.),
            game.tick_no + 200,
        );
        o.yaw = ZapWreck::Exploded.yaw(4);
        game.field.add(o);
    }
    for id in 1..=23 {
        let s = game.snapshot(id).unwrap();
        assert!(encode(&s).len() <= 1023, "{} bytes", encode(&s).len());
    }
}

#[test]
fn bots_put_a_hot_cannon_away_and_throw_a_wreck() {
    // A Club bot in a fight holds the Zap only while it is cool enough.
    let mut game = field(&[Vec3::Z * 8.]);
    game.seats.get_mut(&1).unwrap().bot = true;
    game.seats.get_mut(&1).unwrap().skill = Some(1);
    let mut hottest = 0;
    for _ in 0..HZ * 20 {
        step(&mut game);
        let seat = game.seats.get_mut(&1).unwrap();
        hottest = hottest.max(seat.zap.unwrap().heat);
        seat.r.pos = FIELD;
        seat.r.hp = 100;
        let rival = game.seats.get_mut(&2).unwrap();
        rival.r.pos = FIELD + Vec3::Z * 8.;
        rival.r.hp = 100;
        rival.r.kit.foot_ticks = 0;
    }
    assert!(hottest > 0, "it used the Zap");
    assert!(wear(&game).is_some(), "it never blew up");
    assert!(hottest < ZAP_HEAT_FULL);
    // A wreck with nobody in reach goes.
    let mut game = field(&[Vec3::Z * 80.]);
    let seat = game.seats.get_mut(&1).unwrap();
    seat.bot = true;
    seat.r.kit.slots[0].ammo = 5;
    for _ in 0..16 {
        step(&mut game);
    }
    assert_eq!(wear(&game), None);
    assert_eq!(wrecks(&game), [(ZapWreck::Thrown, ZAP_WRECK)]);
}
