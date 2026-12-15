//! Arena FPS movement is camera-relative. Look around lets the bird coast.
//! Only a press of Recentre aligns the view with the bird's line.
use peck_session::{ARENA_MOVEMENT, ArenaId, DT, Input, Rider, VERSION, charge_turn};
use std::f32::consts::{PI, TAU};

/// Look around (held) and Recentre view, in [`crate::controls::KEYS`].
pub const LOOK_AROUND: usize = 17;
pub const RECENTRE: usize = 18;

#[derive(Default)]
pub struct Steering {
    recentre_down: bool,
}

pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The bird's line as a yaw, when it is running.
pub fn heading(r: &Rider) -> Option<f32> {
    let flat = glam::Vec2::new(r.vel.x, r.vel.z);
    (flat.length() >= 1. && r.kit.foot_ticks == 0 && r.hp > 0).then(|| flat.x.atan2(flat.y))
}

impl Steering {
    /// Only live mounted Breakaway riders use camera-relative drive.
    pub fn tick(
        &mut self,
        own: Option<&Rider>,
        look: bool,
        recentre: bool,
        yaw: &mut f32,
        pitch: &mut f32,
        mut i: Input,
    ) -> Input {
        let recentre_edge = recentre && !self.recentre_down;
        self.recentre_down = recentre;
        let Some(rider) = own.filter(|r| r.hp > 0 && r.kit.foot_ticks == 0) else {
            return i;
        };
        // Flag even a standing start. The rules handle both axes, speed
        // and momentum. Looking around lets the bird coast on its line.
        i.slot |= ARENA_MOVEMENT;
        if look {
            i.forward = 0;
            i.side = 0;
        }
        if recentre_edge {
            if let Some(line) = heading(rider) {
                *yaw = line.rem_euclid(TAU);
            }
            *pitch = 0.;
        }
        i.yaw = (*yaw * 10430.378) as i32 as i16;
        i.pitch = (*pitch * 20860.75) as i16;
        i
    }
}

/// The most the view may lead the bird round a charged corner, in radians.
const CHARGE_LEAD: f32 = 0.25;

/// Left and right with the head down (v69): the mouse is locked, so the keys
/// or stick swing the bird and the view together, as fast as the ground
/// allows. A banking allows a sharp turn into its corner, the flat does not.
pub fn charge(map: ArenaId, r: &Rider, yaw: &mut f32, mut i: Input) -> Input {
    if i.side == 0 || i.forward < 0 {
        return i;
    }
    let side = f32::from(i.side) / 127.;
    let rate = charge_turn(map, r, side.signum(), VERSION);
    let lead = heading(r).map_or(0., |line| wrap(*yaw - line) * side.signum());
    if lead < CHARGE_LEAD {
        *yaw = (*yaw + side * rate * DT).rem_euclid(TAU);
    }
    i.yaw = (*yaw * 10430.378) as i32 as i16;
    i.forward = 127;
    i.side = 0;
    i
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::ANALOG_MOVEMENT;

    fn frame(speed: f32) -> Rider {
        let mut r = Rider::spawn(1, 0);
        r.kit.foot_ticks = 0;
        r.vel = glam::Vec3::new(0., 0., speed);
        r.grounded = true;
        r.hp = 100;
        r
    }

    fn run(st: &mut Steering, s: &Rider, look: bool, yaw: &mut f32, i: Input) -> Input {
        let mut pitch = 0.;
        st.tick(Some(s), look, false, yaw, &mut pitch, i)
    }

    #[test]
    fn arena_marks_standing_starts_and_keeps_the_drive_and_equipment_bits() {
        let mut st = Steering::default();
        let mut yaw = 0.;
        for speed in [0., 0.5, 18.] {
            for (forward, side, slot) in
                [(0, 0, 0), (-127, 127, 2), (-41, -73, ANALOG_MOVEMENT | 3)]
            {
                let input = Input {
                    forward,
                    side,
                    slot,
                    buttons: peck_session::JUMP,
                    ..Default::default()
                };
                let out = run(&mut st, &frame(speed), false, &mut yaw, input);
                assert_eq!(
                    out,
                    Input {
                        slot: slot | ARENA_MOVEMENT,
                        ..input
                    }
                );
            }
        }
    }

    #[test]
    fn only_a_breakaway_snapshot_enables_the_predicted_mount() {
        let mut view = peck_session::ClientView::default();
        let mut snapshot = peck_session::Exhibition::new().frame().unwrap();
        view.predicted = Some(frame(0.));
        assert!(crate::breakaway_rider(Some(&view)).is_none());
        snapshot.twists = peck_session::Twists(0);
        view.latest = Some(snapshot);
        assert!(crate::breakaway_rider(Some(&view)).is_none());
        view.latest.as_mut().unwrap().twists = peck_session::Twists::STANDARD;
        let rider = crate::breakaway_rider(Some(&view)).unwrap();
        let mut yaw = 0.;
        let out = run(
            &mut Steering::default(),
            &rider,
            false,
            &mut yaw,
            Input::default(),
        );
        assert_eq!(out.slot, ARENA_MOVEMENT);
    }

    #[test]
    fn arena_is_only_for_a_live_mount_in_breakaway() {
        let mut st = Steering::default();
        let (mut yaw, mut pitch) = (0., 0.);
        let mut foot = frame(12.);
        foot.kit.foot_ticks = 1;
        let mut down = frame(12.);
        down.hp = 0;
        let input = Input {
            forward: 127,
            side: 42,
            slot: ANALOG_MOVEMENT | 1,
            ..Default::default()
        };
        for own in [None, Some(&foot), Some(&down)] {
            let out = st.tick(own, true, true, &mut yaw, &mut pitch, input);
            assert_eq!(out, input);
        }
    }

    #[test]
    fn arena_coasts_on_look_and_only_recentres_on_a_press() {
        let mut st = Steering::default();
        let mut bird = frame(20.);
        let (mut yaw, mut pitch) = (0.35, -0.2);
        let input = Input {
            forward: 127,
            side: -127,
            slot: 2,
            ..Default::default()
        };
        let mut tick = |bird: &Rider, look, recentre, yaw: &mut f32, pitch: &mut f32| {
            st.tick(Some(bird), look, recentre, yaw, pitch, input)
        };
        let look = tick(&bird, true, false, &mut yaw, &mut pitch);
        assert_eq!(
            (look.forward, look.side, look.slot),
            (0, 0, ARENA_MOVEMENT | 2)
        );
        yaw = 2.;
        for n in 0..120 {
            if n == 20 {
                bird.vel = glam::Vec3::X * 20.;
            }
            let out = tick(&bird, false, false, &mut yaw, &mut pitch);
            assert_eq!((out.forward, out.side), (127, -127));
            assert_eq!((yaw, pitch), (2., -0.2));
            assert!((out.yaw_rad() - yaw).abs() < 1e-4);
        }
        tick(&bird, false, true, &mut yaw, &mut pitch);
        assert!((yaw - PI / 2.).abs() < 1e-5);
        assert_eq!(pitch, 0.);
        tick(&frame(20.), false, true, &mut yaw, &mut pitch);
        assert!(
            (yaw - PI / 2.).abs() < 1e-5,
            "holding Recentre must not track the line"
        );
    }

    /// With the mouse locked, the keys swing a charging rider sharply into a
    /// banking's corner. On the flat the same keys only bend the line.
    #[test]
    fn keys_carry_a_charge_round_a_banking() {
        let swing = |at: glam::Vec3, side: i8| {
            let map = ArenaId::Clover;
            let mut r = frame(28.);
            let (t, _) = map
                .trace(
                    at.with_y(20.),
                    glam::Vec3::NEG_Y * 30.,
                    peck_session::RADIUS,
                    2.1,
                )
                .unwrap();
            r.pos = at.with_y(20. - 30. * t + 0.02);
            let (mut yaw, mut turned) = (0., 0.);
            for _ in 0..30 {
                let keys = Input {
                    forward: 127,
                    side,
                    slot: ARENA_MOVEMENT | peck_session::CHARGING_MOVEMENT,
                    ..Default::default()
                };
                let before = r.vel;
                let i = charge(map, &r, &mut yaw, keys);
                peck_session::move_breakaway_among(map, &mut r, i, false, &[]);
                peck_session::couched_carve(map, &mut r, before, true, VERSION);
                turned += wrap(r.vel.x.atan2(r.vel.z) - before.x.atan2(before.z));
            }
            (
                turned.abs(),
                r.speed(),
                wrap(yaw - r.vel.x.atan2(r.vel.z)).abs(),
            )
        };
        let (bank, speed, lead) = swing(glam::Vec3::new(72. + 43., 0., -6.), -127);
        let (flat, ..) = swing(glam::Vec3::new(-8., 0., -20.), -127);
        println!("bank {bank:.2} flat {flat:.2} speed {speed:.1} lead {lead:.2}");
        assert!(bank > flat * 1.8, "{bank} {flat}");
        assert!(speed > 24. && lead < 0.5, "{speed} {lead}");
    }
}
