//! Breakaway steering schemes, all on the client: the rules only ever see
//! the aim and the side input, so every scheme plays against every other.
//!
//! - **Keys steer** (0.9.47): A/D turn the bird and the view rides with it,
//!   like a driver's; the mouse only looks.
//! - **Keys steer, steady aim**: A/D turn the bird but the view stays put,
//!   so the crosshair holds a target while the bird swings under it.
//! - **Look to steer**: the bird turns toward the crosshair at the rate its
//!   speed allows. Held A/D still steer, with the view riding along.
//!
//! In every scheme, holding Look around frees the view (the bird keeps its
//! line) and letting go snaps the view back to where it was; Recentre
//! snaps it to the bird's line; and Drift back eases an idle view home.
use peck_session::{
    ANALOG_MOVEMENT, Input, Rider, STEER_FROM, breakaway_steer, breakaway_turn_rate,
};
use std::f32::consts::{PI, TAU};

/// Look around (held) and Recentre view, in [`crate::controls::KEYS`].
pub const LOOK_AROUND: usize = 17;
pub const RECENTRE: usize = 18;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Scheme {
    #[default]
    Keys,
    SteadyAim,
    LookToSteer,
}
impl Scheme {
    pub const ALL: [Self; 3] = [Self::Keys, Self::SteadyAim, Self::LookToSteer];
    pub fn label(self) -> &'static str {
        match self {
            Self::Keys => "Keys steer",
            Self::SteadyAim => "Keys steer, steady aim",
            Self::LookToSteer => "Look to steer",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Drift {
    Off,
    #[default]
    Gentle,
    Firm,
}
impl Drift {
    pub const ALL: [Self; 3] = [Self::Off, Self::Gentle, Self::Firm];
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Gentle => "Gentle",
            Self::Firm => "Firm",
        }
    }
    /// The share of the look offset taken back each tick.
    fn rate(self) -> f32 {
        match self {
            Self::Off => 0.,
            // Halves in about 0.6 s and 0.25 s.
            Self::Gentle => 0.019,
            Self::Firm => 0.045,
        }
    }
}

/// The view stays where it is put for this long before drifting home.
const IDLE_TICKS: u32 = 24;
/// A snap back takes this many ticks, about 0.15 s.
const SNAP_TICKS: u8 = 9;
/// Look to steer turns this share of the remaining offset a tick, and
/// leaves anything under this alone.
const LOOK_GAIN: f32 = 0.2;
const LOOK_DEADZONE: f32 = 0.03;

/// One player's steering state.
#[derive(Default)]
pub struct Steering {
    /// Ticks since the mouse or look stick last moved.
    idle: u32,
    /// The look offset and pitch when Look around went down.
    held: Option<(f32, f32)>,
    /// Easing the view back to this offset and pitch.
    snap: Option<(f32, f32, u8)>,
    recentre_down: bool,
    /// The bird's line last tick, to follow a sudden turn the rider did not
    /// steer (a glance off a wall, from rules v59).
    last_line: Option<f32>,
}

/// A change of line bigger than this in one tick was not steered: the view
/// turns with it.
const GLANCE_TURN: f32 = 0.08;

pub fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}

/// The bird's line as a yaw, when it is running.
pub fn heading(r: &Rider) -> Option<f32> {
    let flat = glam::Vec2::new(r.vel.x, r.vel.z);
    (flat.length() >= 1. && r.kit.foot_ticks == 0 && r.hp > 0).then(|| flat.x.atan2(flat.y))
}

impl Steering {
    pub fn looked(&mut self) {
        self.idle = 0;
    }

    /// Run one tick: adjust the view in `yaw` and `pitch` and return the
    /// input to send. `own` is the predicted rider in a Breakaway match,
    /// and `look` and `recentre` are the two keys held.
    #[allow(clippy::too_many_arguments)]
    pub fn tick(
        &mut self,
        scheme: Scheme,
        drift: Drift,
        own: Option<&Rider>,
        look: bool,
        recentre: bool,
        yaw: &mut f32,
        pitch: &mut f32,
        mut i: Input,
    ) -> Input {
        self.idle = self.idle.saturating_add(1);
        let recentre_edge = recentre && !self.recentre_down;
        self.recentre_down = recentre;
        let Some((own, line)) = own.and_then(|r| Some((r, heading(r)?))) else {
            self.held = None;
            self.snap = None;
            self.last_line = None;
            return i;
        };
        // A glance swings the bird along the wall: keep the view where it
        // was relative to the bird, so it doesn't stare at the wall (and
        // look to steer doesn't turn straight back into it).
        if let Some(last) = self.last_line.replace(line) {
            let turned = wrap(line - last);
            if turned.abs() > GLANCE_TURN && self.held.is_none() {
                *yaw += turned;
            }
        }
        let offset = wrap(*yaw - line);
        // Look around: remember the view, free it, and snap it back after.
        match (look, self.held) {
            (true, None) => {
                self.held = Some((offset, *pitch));
                self.snap = None;
            }
            (false, Some((o, p))) => {
                self.held = None;
                self.snap = Some((o, p, SNAP_TICKS));
            }
            _ => {}
        }
        if recentre_edge {
            self.held = None;
            self.snap = Some((0., 0., SNAP_TICKS));
        }
        let keys = i.side != 0;
        let steering = own.speed() >= STEER_FROM;
        // The view rides with a bird turned by the keys, except under a
        // steady aim.
        if scheme != Scheme::SteadyAim || self.held.is_some() {
            *yaw += breakaway_steer(own, i);
        }
        if scheme == Scheme::LookToSteer && !keys && self.held.is_none() && steering {
            let to_go = match self.snap {
                Some((o, ..)) => offset - o,
                None => offset,
            };
            let step = breakaway_turn_rate(own.speed())
                * peck_session::DT
                * if own.grounded { 1. } else { 0.6 };
            if to_go.abs() > LOOK_DEADZONE && step > 0. {
                let side = (to_go * LOOK_GAIN / step).clamp(-1., 1.);
                i.side = (side * 127.).round() as i8;
                i.slot |= ANALOG_MOVEMENT;
            }
        }
        if let Some((o, p, left)) = self.snap {
            let share = 1. / f32::from(left);
            let now = wrap(*yaw - line);
            *yaw += wrap(o - now) * share;
            *pitch += (p - *pitch) * share;
            self.snap = (left > 1).then_some((o, p, left - 1));
        } else if self.held.is_none()
            && scheme != Scheme::LookToSteer
            && self.idle > IDLE_TICKS
            && steering
        {
            let k = drift.rate();
            *yaw -= wrap(*yaw - line) * k;
            *pitch -= *pitch * k * 0.6;
        }
        *yaw = yaw.rem_euclid(TAU);
        i.yaw = (*yaw * 10430.378) as i32 as i16;
        i.pitch = (*pitch * 20860.75) as i16;
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(speed: f32) -> Rider {
        let mut r = Rider::spawn(1, 0);
        r.kit.foot_ticks = 0;
        r.vel = glam::Vec3::new(0., 0., speed);
        r.grounded = true;
        r.hp = 100;
        r
    }

    fn run(
        st: &mut Steering,
        scheme: Scheme,
        s: &Rider,
        look: bool,
        yaw: &mut f32,
        i: Input,
    ) -> Input {
        let mut pitch = 0.;
        st.tick(
            scheme,
            Drift::Gentle,
            Some(s),
            look,
            false,
            yaw,
            &mut pitch,
            i,
        )
    }

    #[test]
    fn the_view_turns_with_a_glance_off_a_wall() {
        let mut steering = Steering::default();
        let (mut yaw, mut pitch) = (0., 0.);
        let mut bird = frame(14.);
        for _ in 0..3 {
            steering.tick(Scheme::LookToSteer, Drift::Gentle, Some(&bird), false, false, &mut yaw, &mut pitch, Input::default());
        }
        let before = wrap(yaw - heading(&bird).unwrap());
        // The wall turns the bird's line by 0.6 rad in one tick.
        let (x, z) = (bird.vel.x, bird.vel.z);
        let (s, c) = 0.6f32.sin_cos();
        bird.vel.x = x * c + z * s;
        bird.vel.z = z * c - x * s;
        let input = steering.tick(Scheme::LookToSteer, Drift::Gentle, Some(&bird), false, false, &mut yaw, &mut pitch, Input::default());
        let after = wrap(yaw - heading(&bird).unwrap());
        assert!((after - before).abs() < 0.05, "view kept its place on the bird: {before} -> {after}");
        assert_eq!(input.side, 0, "look to steer does not turn back into the wall");
    }

    #[test]
    fn look_to_steer_turns_toward_the_crosshair_and_keys_still_win() {
        let s = frame(20.);
        let mut st = Steering::default();
        let mut yaw = 0.6;
        let i = run(
            &mut st,
            Scheme::LookToSteer,
            &s,
            false,
            &mut yaw,
            Input::default(),
        );
        assert!(i.side > 0 && i.analog_movement(), "{i:?}");
        assert!((yaw - 0.6).abs() < 1e-4, "the view stays on the crosshair");
        let keys = Input {
            side: -127,
            ..Default::default()
        };
        let i = run(&mut st, Scheme::LookToSteer, &s, false, &mut yaw, keys);
        assert_eq!(i.side, -127);
        // Looking around leaves the bird on its line.
        let i = run(
            &mut st,
            Scheme::LookToSteer,
            &s,
            true,
            &mut yaw,
            Input::default(),
        );
        assert_eq!(i.side, 0);
    }

    #[test]
    fn steady_aim_holds_the_view_while_keys_ride_it_along() {
        let s = frame(20.);
        let turn = Input {
            side: 127,
            ..Default::default()
        };
        let (mut a, mut b) = (0.2, 0.2);
        run(
            &mut Steering::default(),
            Scheme::SteadyAim,
            &s,
            false,
            &mut a,
            turn,
        );
        run(
            &mut Steering::default(),
            Scheme::Keys,
            &s,
            false,
            &mut b,
            turn,
        );
        assert!((a - 0.2).abs() < 1e-4);
        assert!(b > 0.2);
    }

    #[test]
    fn letting_go_of_look_around_snaps_back_and_an_idle_view_drifts_home() {
        let s = frame(20.);
        let mut st = Steering::default();
        let mut yaw = 0.3;
        run(&mut st, Scheme::Keys, &s, true, &mut yaw, Input::default());
        yaw = 2.0;
        for _ in 0..SNAP_TICKS {
            st.looked();
            run(&mut st, Scheme::Keys, &s, false, &mut yaw, Input::default());
        }
        assert!((wrap(yaw - 0.3)).abs() < 1e-3, "{yaw}");
        for _ in 0..240 {
            run(&mut st, Scheme::Keys, &s, false, &mut yaw, Input::default());
        }
        assert!(wrap(yaw).abs() < 0.05, "{yaw}");
    }
}
