//! Feedback for the Coop spring crossing, shared with the launch sound.
use peck_session::{ArenaId, Snapshot, coop_return};

pub fn rising(s: &Snapshot) -> bool {
    matches!(s.arena.map, ArenaId::Coop | ArenaId::CoopXl)
        && s.own.hp > 0
        && !s.own.grounded
        && s.own.vel.y > 14.
        && s.own.pos.y < 3.4
        && coop_return::return_deck_on(s.arena.map, s.own.pos)
            .is_some_and(|deck| deck.distance_squared(s.own.pos.with_y(0.)) < 14.)
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Game, Rules, Vec3};

    #[test]
    fn xl_cues_follow_the_relocated_springs() {
        let map = ArenaId::CoopXl;
        let mut frame = Game::new(
            Rules {
                map,
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        frame.own.grounded = false;
        frame.own.vel = Vec3::Y * 18.5;
        for deck in coop_return::DECKS {
            frame.own.pos = deck;
            assert!(!rising(&frame));
            frame.own.pos = map.scale_xz(deck);
            assert!(rising(&frame));
        }
    }

    #[test]
    fn a_spring_cue_requires_a_launch_and_a_grounded_return() {
        let mut frame = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        let mut notice = SpringReturn::default();
        let deck = coop_return::DECKS[2];
        frame.own.pos = deck;
        frame.own.grounded = false;
        frame.own.vel = Vec3::Y * 8.;
        assert_eq!(notice.observe(Some(&frame)), None);

        frame.own.vel.y = 18.5;
        frame.tick = 20;
        assert_eq!(notice.observe(Some(&frame)), Some(SpringCue::Airborne));
        frame.own.pos += (coop_return::inward(deck) + Vec3::Y) * 8.;
        frame.own.vel.y = -7.;
        frame.tick += 67;
        assert_eq!(notice.observe(Some(&frame)), Some(SpringCue::Airborne));
        assert_eq!(notice.observe(None), None);

        frame.own.pos.y = 0.001;
        frame.own.grounded = true;
        frame.tick += 29;
        assert_eq!(notice.observe(Some(&frame)), Some(SpringCue::Landed));
        frame.tick += 84;
        assert_eq!(notice.observe(Some(&frame)), None);

        frame.own.grounded = false;
        frame.own.pos = deck;
        frame.own.vel.y = 18.5;
        assert_eq!(notice.observe(Some(&frame)), Some(SpringCue::Airborne));
        frame.own.grounded = true;
        frame.tick += 90;
        assert_eq!(notice.observe(Some(&frame)), None);
        frame.own.grounded = false;
        assert_eq!(notice.observe(Some(&frame)), Some(SpringCue::Airborne));
        frame.own.spawn_tick = frame.tick;
        frame.own.vel.y = 0.;
        assert_eq!(notice.observe(Some(&frame)), None);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpringCue {
    Airborne,
    Landed,
}

struct Trip {
    rider: u64,
    spawn: u32,
    started: u32,
    landed: Option<u32>,
}

#[derive(Default)]
pub struct SpringReturn(Option<Trip>);

impl SpringReturn {
    pub fn observe(&mut self, frame: Option<&Snapshot>) -> Option<SpringCue> {
        let s = frame?;
        if !matches!(s.arena.map, ArenaId::Coop | ArenaId::CoopXl) || s.own.hp <= 0 {
            self.0 = None;
            return None;
        }
        if self.0.as_ref().is_some_and(|trip| {
            trip.rider != s.id || trip.spawn != s.own.spawn_tick || s.tick < trip.started
        }) {
            self.0 = None;
        }
        if rising(s) && self.0.as_ref().is_none_or(|trip| trip.landed.is_some()) {
            self.0 = Some(Trip {
                rider: s.id,
                spawn: s.own.spawn_tick,
                started: s.tick,
                landed: None,
            });
        }
        let trip = self.0.as_mut()?;
        if trip.landed.is_none() && s.own.grounded {
            if coop_return::return_deck_on(s.arena.map, s.own.pos.with_y(0.)).is_some() {
                self.0 = None;
                return None;
            }
            trip.landed = Some(s.tick);
        }
        if let Some(landed) = trip.landed {
            if s.tick.saturating_sub(landed) < 84 {
                return Some(SpringCue::Landed);
            }
        } else if s.tick - trip.started < 150 {
            return Some(SpringCue::Airborne);
        }
        self.0 = None;
        None
    }
}
