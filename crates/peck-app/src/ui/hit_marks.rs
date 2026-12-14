//! What your hits did: a number over each rider you struck, sized by the
//! damage.
//!
//! The rules say only when your last hit landed (`Rider::confirmed_hit`),
//! and each rival's health and how long ago they were last hurt. A rival hurt
//! on the tick of your hit took your blow, so the client works the damage out
//! itself, with nothing new on the wire. The tally lives in egui's frame
//! memory, one per local player.
use super::*;
use glam::Vec3;

/// Hits on one rider this close together add up in one number, so a
/// repeating weapon reads as one growing total.
const JOIN_TICKS: u32 = 30;
/// A number is gone this long after its last hit.
const LIFE_TICKS: u32 = 60;
/// The full-strength share of that.
const HOLD_TICKS: u32 = 36;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Hit {
    pub rider: u64,
    /// The latest hit's tick.
    pub tick: u32,
    pub damage: u16,
    pub down: bool,
    /// Where the rider was when last seen.
    pub at: Vec3,
}

#[derive(Clone, Default)]
pub(super) struct Tally {
    player: u64,
    tick: u32,
    confirmed: u32,
    seen: Vec<(u64, u8)>,
    hits: Vec<Hit>,
}

impl Tally {
    pub fn observe(&mut self, s: &Snapshot) {
        // Another rider's view, or a replay that sought backwards.
        if s.id != self.player || s.tick < self.tick {
            *self = Self {
                player: s.id,
                confirmed: s.own.confirmed_hit,
                ..Self::default()
            };
        }
        let landed = s.own.confirmed_hit;
        let fresh = landed > self.confirmed;
        for rival in &s.others {
            let before = self
                .seen
                .iter()
                .find(|(id, _)| *id == rival.id)
                .map(|&(_, hp)| hp);
            let lost = before.map_or(0, |hp| hp.saturating_sub(rival.hp));
            let hurt = s.tick.checked_sub(u32::from(rival.hurt_age));
            if let Some(hit) = self.hits.iter_mut().find(|hit| hit.rider == rival.id)
                && rival.hp > 0
                && !hit.down
            {
                hit.at = rival.position();
            }
            if !fresh || lost == 0 || hurt != Some(landed) {
                continue;
            }
            let down = rival.hp == 0;
            match self.hits.iter_mut().find(|hit| {
                hit.rider == rival.id && !hit.down && landed.saturating_sub(hit.tick) < JOIN_TICKS
            }) {
                Some(hit) => {
                    hit.tick = landed;
                    hit.damage += u16::from(lost);
                    hit.down = down;
                }
                None => {
                    self.hits.retain(|hit| hit.rider != rival.id);
                    self.hits.push(Hit {
                        rider: rival.id,
                        tick: landed,
                        damage: u16::from(lost),
                        down,
                        at: rival.position(),
                    });
                }
            }
        }
        self.seen.clear();
        self.seen.extend(s.others.iter().map(|r| (r.id, r.hp)));
        self.hits
            .retain(|hit| s.tick.saturating_sub(hit.tick) < LIFE_TICKS);
        self.confirmed = landed;
        self.tick = s.tick;
    }

    pub fn hits(&self) -> &[Hit] {
        &self.hits
    }

    /// The damage of the hit that landed on `tick`, for the sight's marker.
    pub fn landed(&self, tick: u32) -> Option<u16> {
        self.hits
            .iter()
            .filter(|hit| hit.tick == tick)
            .map(|hit| hit.damage)
            .max()
    }
}

/// The tally for local player `player` (0 the main player, 1 to 3 the couch
/// guests), brought up to date with this frame.
pub(super) fn tally(ctx: &egui::Context, s: &Snapshot, player: usize) -> Tally {
    let id = egui::Id::new(("damage dealt", player));
    ctx.data_mut(|d| {
        let tally = d.get_temp_mut_or_default::<Tally>(id);
        tally.observe(s);
        tally.clone()
    })
}

fn hidden_id() -> egui::Id {
    egui::Id::new("damage numbers hidden")
}

/// Keep the player's choice where every seat's HUD can read it.
pub(super) fn set_hidden(ctx: &egui::Context, hidden: bool) {
    ctx.data_mut(|d| d.insert_temp(hidden_id(), hidden));
}

/// The marker round the sight grows with the hit, up to double.
pub(super) fn marker_weight(damage: Option<u16>) -> f32 {
    1. + f32::from(damage.unwrap_or(0).min(100)) / 100.
}

/// Draw each live number over its rider. `project` gives the screen point of
/// a world position, if it is in front of the camera.
pub(super) fn draw(
    painter: &egui::Painter,
    tally: &Tally,
    tick: u32,
    project: &dyn Fn(Vec3) -> Option<Pos2>,
    screen: Rect,
    scale: f32,
    calm: bool,
) {
    let hidden = painter
        .ctx()
        .data(|d| d.get_temp::<bool>(hidden_id()))
        .unwrap_or_default();
    if hidden {
        return;
    }
    for hit in tally.hits() {
        let age = tick.saturating_sub(hit.tick);
        let Some(point) = project(hit.at + Vec3::Y * 3.) else {
            continue;
        };
        if !screen.expand(-12. * scale).contains(point) {
            continue;
        }
        let fade = 1. - age.saturating_sub(HOLD_TICKS) as f32 / (LIFE_TICKS - HOLD_TICKS) as f32;
        // A still number for a rider who asked for less motion.
        let rise = if calm { 0. } else { age as f32 * 0.45 };
        let strength = f32::from(hit.damage.min(100)) / 100.;
        let size = (17. + 17. * strength) * scale;
        let ink = if hit.down || hit.damage >= 60 {
            ORANGE
        } else if hit.damage >= 25 {
            Color32::from_rgb(255, 205, 92)
        } else {
            PAPER
        };
        let words = if hit.down {
            format!("{}  DOWN", hit.damage)
        } else {
            hit.damage.to_string()
        };
        let at = point - vec2(0., rise * scale);
        let font = fonts::new(size, FontFamily::Name("Display".into()));
        let edge = 1.6 * scale;
        for offset in [
            vec2(-edge, 0.),
            vec2(edge, 0.),
            vec2(0., -edge),
            vec2(0., edge),
        ] {
            painter.text(
                at + offset,
                Align2::CENTER_BOTTOM,
                &words,
                font.clone(),
                INK.gamma_multiply(fade),
            );
        }
        painter.text(
            at,
            Align2::CENTER_BOTTOM,
            words,
            font,
            ink.gamma_multiply(fade),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Game, Remote, Rules};

    fn scene() -> Snapshot {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                ..Rules::default()
            },
            7,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.tick = 100;
        let mut rival = s.own;
        rival.hp = 100;
        rival.hurt_tick = 0;
        s.others = vec![Remote::from_rider(1002, rival, s.tick)];
        s
    }

    fn hurt(s: &mut Snapshot, tick: u32, hp: u8) {
        s.tick = tick;
        s.others[0].hp = hp;
        s.others[0].hurt_age = 0;
    }

    #[test]
    fn your_hits_add_up_over_the_rider_and_end_with_the_knock_down() {
        let mut s = scene();
        let mut tally = Tally::default();
        tally.observe(&s);
        hurt(&mut s, 101, 96);
        s.own.confirmed_hit = 101;
        tally.observe(&s);
        // Seeing the same frame again adds nothing.
        tally.observe(&s);
        hurt(&mut s, 107, 92);
        s.own.confirmed_hit = 107;
        tally.observe(&s);
        assert_eq!(tally.hits()[0].damage, 8);
        assert_eq!(tally.landed(107), Some(8));
        hurt(&mut s, 113, 0);
        s.own.confirmed_hit = 113;
        tally.observe(&s);
        assert_eq!(tally.hits()[0].damage, 100);
        assert!(tally.hits()[0].down);
        s.tick = 113 + LIFE_TICKS;
        tally.observe(&s);
        assert!(tally.hits().is_empty());
    }

    #[test]
    fn damage_someone_else_dealt_is_not_yours() {
        let mut s = scene();
        let mut tally = Tally::default();
        tally.observe(&s);
        // Hurt with no hit of ours.
        hurt(&mut s, 101, 80);
        tally.observe(&s);
        // Our hit on someone else, five ticks before theirs on this rival.
        hurt(&mut s, 110, 60);
        s.own.confirmed_hit = 105;
        tally.observe(&s);
        assert!(tally.hits().is_empty());
    }
}
