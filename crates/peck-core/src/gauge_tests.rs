//! The speed gauge's damage number ([`shot_damage`]) is the damage a shot
//! really lands under speed kills.
use super::*;

const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn speed_kills() -> Game {
    let rules = Rules {
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19);
    game.tick_no = 1000;
    game.started = Some(0);
    for id in [1, 2] {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    for (id, x) in [(1, 0.), (2, 8.)] {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos = FIELD + Vec3::X * x;
        r.vel = Vec3::ZERO;
        r.yaw = 0;
        r.spawn_tick = 0;
    }
    game
}

/// Fire `weapon` once at `speed` through the real trigger and damage
/// path: (damage landed, ticks to the next shot), or `None` if nothing fired.
fn landed(speed: f32, weapon: Weapon) -> Option<(i16, u8)> {
    let mut g = speed_kills();
    assert!(g.speed_hits_on() && g.breakaway_on());
    let tick = g.tick_no;
    let mut r = g.rider(1).unwrap();
    r.vel = Vec3::Z * speed;
    r.recharge = 0;
    g.seats.get_mut(&1).unwrap().r = r;
    let mut beam_until = 0;
    let tier = breakaway::rider_tier(&mut beam_until, &r, tick, g.schema);
    let input = Input {
        buttons: if weapon == Weapon::Peck { MELEE } else { FIRE },
        ..Default::default()
    };
    let shot = weapons::trigger(1, &mut r, input, tick, tick, None, g.schema, tier)?;
    let stands_in = tier == LaserTier::Cold && weapon == Weapon::Laser;
    assert_eq!(shot.weapon, if stands_in { Weapon::Sling } else { weapon });
    g.damage(1, 2, shot.damage, false, shot.weapon, FIELD, true);
    Some((100 - g.rider(2).unwrap().hp, r.recharge))
}

#[test]
fn the_gauge_shows_the_damage_a_shot_lands_at_every_speed() {
    let g = speed_kills();
    let speeds = [4., 9.9, 10., 13.5, 16., 19.9, 20., 24., 30., 34.];
    for weapon in [Weapon::Laser, Weapon::Peck] {
        for speed in speeds {
            let mut r = g.rider(1).unwrap();
            r.vel = Vec3::Z * speed;
            let mut beam_until = 0;
            let tier = breakaway::rider_tier(&mut beam_until, &r, g.tick_no, g.schema);
            let shown = shot_damage(g.schema, &r, weapon, tier, g.speed_hits_on());
            // Below a trot the peck is off and the slingshot takes the
            // laser's place (v68).
            assert_eq!(
                shown,
                landed(speed, weapon),
                "{weapon:?} at {speed} m/s: the gauge says {shown:?}"
            );
        }
    }
    // Speed is power: the gauge's number grows with the band.
    let per_second = |speed: f32| {
        let mut r = g.rider(1).unwrap();
        r.vel = Vec3::Z * speed;
        let mut beam_until = 0;
        let tier = breakaway::rider_tier(&mut beam_until, &r, g.tick_no, g.schema);
        let (damage, refire) = shot_damage(g.schema, &r, Weapon::Laser, tier, true).unwrap();
        f32::from(damage) * HZ as f32 / f32::from(refire)
    };
    assert!(per_second(12.) < per_second(19.) && per_second(19.) <= per_second(24.));
}
