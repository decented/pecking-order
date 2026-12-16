//! Controller rumble: turns changes in the local rider's frame into short
//! motor pulses. The pad plays them; this only decides what to feel.

use peck_session::{Snapshot, Weapon};

/// One motor pulse. Magnitudes are 0..=1 before the player's strength setting.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulse {
    /// The heavy low-frequency motor (left grip on an Xbox pad).
    pub strong: f32,
    /// The light high-frequency motor (right grip).
    pub weak: f32,
    pub ms: u32,
}

impl Pulse {
    const fn new(strong: f32, weak: f32, ms: u32) -> Self {
        Self { strong, weak, ms }
    }

    fn weight(self) -> f32 {
        (self.strong + self.weak * 0.5) * self.ms as f32
    }
}

pub const DIED: Pulse = Pulse::new(1., 1., 550);
pub const THROWN: Pulse = Pulse::new(1., 0.6, 350);
pub const FRAG: Pulse = Pulse::new(0.75, 0.4, 250);
pub const UNSEAT: Pulse = Pulse::new(0.55, 0.5, 200);
pub const LANDED: Pulse = Pulse::new(0., 0.35, 60);

fn hurt(weapon: Weapon) -> Pulse {
    match weapon {
        Weapon::Egg | Weapon::Zap => Pulse::new(0.9, 0.4, 260),
        Weapon::Peck => Pulse::new(0.75, 0.3, 200),
        Weapon::Seed => Pulse::new(0.45, 0.3, 120),
        Weapon::Laser | Weapon::Sling | Weapon::Goose => Pulse::new(0.5, 0.2, 120),
        Weapon::Lasso | Weapon::HotEgg | Weapon::Rod | Weapon::Hook => Pulse::new(0.9, 0.5, 260),
        // A boulder or a sail: the heaviest thump there is.
        Weapon::Hazard => Pulse::new(1., 0.5, 320),
    }
}

fn fired(weapon: Weapon) -> Pulse {
    match weapon {
        Weapon::Zap => Pulse::new(0.55, 0.7, 200),
        Weapon::Egg => Pulse::new(0.45, 0.5, 150),
        Weapon::Seed => Pulse::new(0.2, 0.55, 100),
        Weapon::Peck => Pulse::new(0.15, 0.45, 100),
        Weapon::Laser | Weapon::Sling => Pulse::new(0., 0.3, 60),
        // The bird lays: a soft plop.
        Weapon::Goose => Pulse::new(0.2, 0.3, 80),
        Weapon::Lasso | Weapon::HotEgg | Weapon::Rod | Weapon::Hook => Pulse::new(0.3, 0.5, 120),
        // Nobody fires an obstacle.
        Weapon::Hazard => Pulse::new(0., 0., 0),
    }
}

/// Watches successive frames of one rider and reports the pulse to play.
#[derive(Default)]
pub struct Watch {
    rider: Option<u64>,
    observed: u32,
    on_foot: bool,
    alive: bool,
}

impl Watch {
    /// Forget the rider, so the next frame only sets a baseline.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn observe(&mut self, s: &Snapshot) -> Option<Pulse> {
        let continuous = self.rider == Some(s.id) && self.observed != 0 && s.tick >= self.observed;
        let since = self.observed;
        let on_foot = s.own.kit.foot_ticks > 0;
        let alive = s.own.hp > 0 && s.own.dead == 0;
        let (was_on_foot, was_alive) = (self.on_foot, self.alive);
        self.rider = Some(s.id);
        self.observed = s.tick;
        self.on_foot = on_foot;
        self.alive = alive;
        if !continuous || s.tick == since {
            return None;
        }
        // Only events from ticks this watch has not yet seen, and recent ones.
        let fresh = |tick: u32| tick > since && s.tick - tick < 30;
        let mut pulses = Vec::new();
        if was_alive && !alive {
            pulses.push(DIED);
        } else if !was_on_foot && on_foot {
            pulses.push(THROWN);
        }
        if fresh(s.own.hurt_tick) {
            pulses.push(hurt(s.own.hit_by));
        }
        if s.last_frag.tick != 0 && fresh(s.last_frag.tick) {
            pulses.push(FRAG);
        } else if fresh(s.last_unseat) {
            pulses.push(UNSEAT);
        }
        if fresh(s.own.shot) {
            pulses.push(fired(s.own.kit.last_weapon));
        }
        if fresh(s.own.confirmed_hit) {
            pulses.push(LANDED);
        }
        pulses
            .into_iter()
            .max_by(|a, b| a.weight().total_cmp(&b.weight()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(tick: u32) -> Snapshot {
        let mut s = peck_session::Exhibition::new().frame().expect("frame");
        s.id = 7;
        s.tick = tick;
        s.own.hp = 100;
        s.own.dead = 0;
        s.own.kit.foot_ticks = 0;
        s.own.shot = 0;
        s.own.confirmed_hit = 0;
        s.own.hurt_tick = 0;
        s.last_unseat = 0;
        s.last_frag = Default::default();
        s
    }

    #[test]
    fn first_frame_only_sets_a_baseline() {
        let mut w = Watch::default();
        let mut s = frame(100);
        s.own.hurt_tick = 99;
        s.own.shot = 100;
        assert_eq!(w.observe(&s), None);
    }

    #[test]
    fn a_new_hit_rumbles_once() {
        let mut w = Watch::default();
        w.observe(&frame(100));
        let mut s = frame(102);
        s.own.hurt_tick = 101;
        s.own.hit_by = Weapon::Egg;
        assert_eq!(w.observe(&s), Some(hurt(Weapon::Egg)));
        s.tick = 103;
        assert_eq!(w.observe(&s), None);
    }

    #[test]
    fn dying_outweighs_the_hit_that_caused_it() {
        let mut w = Watch::default();
        w.observe(&frame(100));
        let mut s = frame(101);
        s.own.hurt_tick = 101;
        s.own.hp = 0;
        assert_eq!(w.observe(&s), Some(DIED));
    }

    #[test]
    fn being_thrown_off_rumbles() {
        let mut w = Watch::default();
        w.observe(&frame(100));
        let mut s = frame(101);
        s.own.kit.foot_ticks = 1;
        assert_eq!(w.observe(&s), Some(THROWN));
        s.tick = 102;
        s.own.kit.foot_ticks = 2;
        assert_eq!(w.observe(&s), None);
    }

    #[test]
    fn firing_and_scoring() {
        let mut w = Watch::default();
        w.observe(&frame(100));
        let mut s = frame(101);
        s.own.shot = 101;
        s.own.kit.last_weapon = Weapon::Zap;
        assert_eq!(w.observe(&s), Some(fired(Weapon::Zap)));
        s.tick = 110;
        s.last_frag.tick = 109;
        s.last_frag.points = 1;
        assert_eq!(w.observe(&s), Some(FRAG));
    }

    #[test]
    fn a_new_rider_or_rewind_rebases() {
        let mut w = Watch::default();
        w.observe(&frame(100));
        let mut s = frame(50);
        s.own.hurt_tick = 49;
        assert_eq!(w.observe(&s), None);
        let mut s = frame(60);
        s.id = 8;
        s.own.hurt_tick = 59;
        assert_eq!(w.observe(&s), None);
    }
}
