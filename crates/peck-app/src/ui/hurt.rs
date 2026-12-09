//! Incoming-damage feedback: one arc per hit around the reticle, pointing at
//! where the shot came from, plus a brief red edge flash.
//!
//! The rules keep only the latest hit's bearing on the rider (`hurt_tick`,
//! `hurt_bearing`). The client keeps its own short ledger of hits, so two
//! attackers on different ticks show as two arcs, each held for
//! [`HOLD_TICKS`] and faded by [`LIFE_TICKS`]. The ledger lives in egui's
//! frame memory and resets on a new life or when a replay seeks backwards.
use super::*;

/// The arc stays at full strength for 0.45 s…
const HOLD_TICKS: u32 = 27;
/// …and is gone after 1.2 s.
const LIFE_TICKS: u32 = 72;
/// The edge flash lasts a quarter second.
const FLASH_TICKS: u32 = 15;
/// Hits from bearings this close, this soon after each other, share an arc.
const MERGE_TICKS: u32 = 12;
const MERGE_RADIANS: f32 = 0.35;
/// At most this many arcs are drawn at once.
const MAX_MARKS: usize = 6;
/// A red no other HUD element uses, outlined in ink so it reads on the
/// orange track, ochre rock and orange laser light.
pub const HURT_RED: Color32 = Color32::from_rgb(255, 46, 64);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Mark {
    pub tick: u32,
    /// World bearing the hit came from, as `Rider::hurt_bearing`.
    pub bearing: i16,
    /// Health lost, for the arc's width.
    pub damage: u16,
}

#[derive(Clone, Default)]
pub(super) struct Ledger {
    last_tick: u32,
    hurt_tick: u32,
    spawn_tick: u32,
    hp: i16,
    marks: Vec<Mark>,
}

impl Ledger {
    /// Record any new hit in `own` at `tick` and drop expired marks.
    pub fn observe(&mut self, own: &peck_session::Rider, tick: u32) {
        if tick < self.last_tick || own.spawn_tick != self.spawn_tick {
            // A rewind or a new life: nothing earlier applies.
            self.marks.clear();
            self.hurt_tick = own.hurt_tick;
            self.spawn_tick = own.spawn_tick;
        }
        if own.hurt_tick != self.hurt_tick && own.hurt_tick > own.spawn_tick {
            let damage = (self.hp - own.hp).clamp(0, 200) as u16;
            let damage = if damage == 0 { 25 } else { damage };
            let angle = |b: i16| f32::from(b) * std::f32::consts::PI / 32768.;
            let near = self.marks.iter_mut().find(|m| {
                own.hurt_tick.saturating_sub(m.tick) <= MERGE_TICKS
                    && wrap(angle(m.bearing) - angle(own.hurt_bearing)).abs() < MERGE_RADIANS
            });
            match near {
                Some(m) => {
                    m.tick = own.hurt_tick;
                    m.bearing = own.hurt_bearing;
                    m.damage = m.damage.saturating_add(damage);
                }
                None => self.marks.push(Mark {
                    tick: own.hurt_tick,
                    bearing: own.hurt_bearing,
                    damage,
                }),
            }
            if self.marks.len() > MAX_MARKS {
                self.marks.remove(0);
            }
            self.hurt_tick = own.hurt_tick;
        }
        self.marks
            .retain(|m| tick.saturating_sub(m.tick) < LIFE_TICKS && m.tick <= tick);
        self.hp = own.hp;
        self.last_tick = tick;
    }
    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }
    /// The newest hit's flash strength at `tick`, 0 to 1.
    pub fn flash(&self, tick: u32) -> f32 {
        self.marks
            .iter()
            .map(|m| {
                let age = tick.saturating_sub(m.tick);
                if age >= FLASH_TICKS {
                    return 0.;
                }
                let strength = (f32::from(m.damage) / 40.).clamp(0.35, 1.);
                strength * (1. - age as f32 / FLASH_TICKS as f32)
            })
            .fold(0., f32::max)
    }
}

fn wrap(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

/// Opacity of a mark at `tick`: full for [`HOLD_TICKS`], then a fade.
pub(super) fn opacity(mark: &Mark, tick: u32) -> Option<f32> {
    let age = tick.checked_sub(mark.tick)?;
    (age < LIFE_TICKS)
        .then(|| 1. - age.saturating_sub(HOLD_TICKS) as f32 / (LIFE_TICKS - HOLD_TICKS) as f32)
}

/// The arc for `mark` as a polyline around `centre`, with the angle on
/// screen (0 is straight up, clockwise positive) and its half-width.
pub(super) fn arc(mark: &Mark, camera_yaw: i16, centre: Pos2, scale: f32) -> (Vec<Pos2>, f32) {
    const RADIUS: f32 = 112.;
    let angle = f32::from(mark.bearing.wrapping_sub(camera_yaw)) * std::f32::consts::PI / 32768.;
    // 40° for a light hit up to 70° for a heavy one.
    let half = (20. + (f32::from(mark.damage) / 60.).min(1.) * 15.).to_radians();
    let points = (0..=12)
        .map(|k| {
            let a = angle - half + 2. * half * k as f32 / 12.;
            centre + vec2(a.sin(), -a.cos()) * RADIUS * scale
        })
        .collect();
    (points, angle)
}

/// Draw the live arcs and, unless combat flashes are reduced, the edge flash.
pub(super) fn draw(
    painter: &egui::Painter,
    ledger: &Ledger,
    tick: u32,
    camera_yaw: i16,
    screen: Rect,
    centre: Pos2,
    scale: f32,
    reduce_flashes: bool,
) {
    let flash = ledger.flash(tick);
    if flash > 0. && !reduce_flashes {
        draw_edge_flash(painter, screen, scale, flash);
    }
    for mark in ledger.marks() {
        let Some(fade) = opacity(mark, tick) else {
            continue;
        };
        let (points, angle) = arc(mark, camera_yaw, centre, scale);
        let weight = 7. + (f32::from(mark.damage) / 40.).min(1.) * 4.;
        for (width, color) in [(weight + 4.5, INK), (weight, HURT_RED)] {
            painter.add(egui::Shape::line(
                points.clone(),
                Stroke::new(width * scale, color.gamma_multiply(fade)),
            ));
        }
        // A pointed tip on the outside of the arc's middle shows the way.
        let out = vec2(angle.sin(), -angle.cos());
        let across = vec2(-out.y, out.x);
        let base = centre + out * (112. + weight * 0.5) * scale;
        let tip = [
            base + across * 9. * scale,
            base + out * 11. * scale,
            base - across * 9. * scale,
        ];
        painter.add(egui::Shape::convex_polygon(
            tip.to_vec(),
            HURT_RED.gamma_multiply(fade),
            Stroke::new(2. * scale, INK.gamma_multiply(fade)),
        ));
    }
}

fn draw_edge_flash(painter: &egui::Painter, screen: Rect, scale: f32, strength: f32) {
    let depth = 90. * scale;
    let tint = HURT_RED.gamma_multiply(0.38 * strength);
    let clear = Color32::TRANSPARENT;
    let inner = screen.shrink(depth);
    let mut mesh = egui::Mesh::default();
    // Four trapezoids from each screen edge in to the inner rectangle.
    let outer = [
        screen.left_top(),
        screen.right_top(),
        screen.right_bottom(),
        screen.left_bottom(),
    ];
    let inside = [
        inner.left_top(),
        inner.right_top(),
        inner.right_bottom(),
        inner.left_bottom(),
    ];
    for k in 0..4 {
        let first = mesh.vertices.len() as u32;
        let n = (k + 1) % 4;
        mesh.colored_vertex(outer[k], tint);
        mesh.colored_vertex(outer[n], tint);
        mesh.colored_vertex(inside[n], clear);
        mesh.colored_vertex(inside[k], clear);
        mesh.add_triangle(first, first + 1, first + 2);
        mesh.add_triangle(first, first + 2, first + 3);
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// The ledger kept in egui's memory between frames, one per local player
/// (0 the main player, 1 to 3 the couch guests).
pub(super) fn ledger(
    ctx: &egui::Context,
    own: &peck_session::Rider,
    tick: u32,
    player: usize,
) -> Ledger {
    let id = egui::Id::new(("incoming hit ledger", player));
    ctx.data_mut(|d| {
        let ledger = d.get_temp_mut_or_default::<Ledger>(id);
        ledger.observe(own, tick);
        ledger.clone()
    })
}

/// The death recap counts the damage of the last 3 s of a life.
pub(super) const RECAP_TICKS: u32 = 3 * peck_session::HZ;

/// One drop in health, and who the rules say dealt it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Blow {
    pub tick: u32,
    /// The attacker's character, as `Rider::attacker_rider`: none for a
    /// rider's own splash or the arena.
    pub attacker: Option<u8>,
    /// Which rider of that character, as [`attacker_id`] found them: two
    /// riders may share a character.
    pub attacker_id: Option<u64>,
    pub weapon: Weapon,
    pub damage: u16,
}

/// Damage from one attacker over the recap's window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Source {
    pub attacker: Option<u8>,
    pub attacker_id: Option<u64>,
    /// The weapon of their latest hit.
    pub weapon: Weapon,
    pub damage: u16,
}

/// A per-tick tally of the rider's health drops, keyed on who dealt them,
/// and the rider's own speed on their last tick alive: what the death
/// recap reads. Like [`Ledger`] it resets on a new life or a rewind.
#[derive(Clone, Default)]
pub(super) struct Tally {
    last_tick: u32,
    spawn_tick: u32,
    hp: i16,
    blows: Vec<Blow>,
    /// Ground speed on the last tick alive, in m/s.
    pub speed: f32,
    /// When the rider went down, while down.
    pub down_at: Option<u32>,
}

impl Tally {
    /// [`Tally::observe_from`] with the attacker known only by character.
    #[cfg(test)]
    pub fn observe(&mut self, own: &peck_session::Rider, tick: u32) {
        self.observe_from(own, tick, None);
    }
    /// Watch one frame; `attacker_id` is the rider behind `own`'s latest
    /// hit when it can be told (see [`attacker_id`]).
    pub fn observe_from(&mut self, own: &peck_session::Rider, tick: u32, attacker_id: Option<u64>) {
        if tick < self.last_tick || own.spawn_tick != self.spawn_tick {
            self.blows.clear();
            self.down_at = None;
            self.spawn_tick = own.spawn_tick;
            self.hp = own.hp;
            self.speed = own.speed();
        }
        let lost = self.hp - own.hp.max(0);
        if lost > 0 && self.down_at.is_none() {
            self.blows.push(Blow {
                tick,
                attacker: own.attacker_rider,
                attacker_id: own.attacker_rider.and(attacker_id),
                weapon: own.hit_by,
                damage: lost.min(i16::from(u8::MAX) * 4) as u16,
            });
        }
        if own.dead > 0 {
            self.down_at.get_or_insert(tick);
        } else {
            self.down_at = None;
            self.speed = own.speed();
            self.blows
                .retain(|b| tick.saturating_sub(b.tick) < RECAP_TICKS);
        }
        self.hp = own.hp.max(0);
        self.last_tick = tick;
    }
    /// Damage by attacker over the last [`RECAP_TICKS`] before going down
    /// (or before now), most first.
    pub fn sources(&self) -> Vec<Source> {
        let end = self.down_at.unwrap_or(self.last_tick);
        let mut out: Vec<Source> = Vec::new();
        for b in self
            .blows
            .iter()
            .filter(|b| end.saturating_sub(b.tick) < RECAP_TICKS && b.tick <= end)
        {
            match out
                .iter_mut()
                .find(|s| s.attacker == b.attacker && s.attacker_id == b.attacker_id)
            {
                Some(s) => {
                    s.damage = s.damage.saturating_add(b.damage);
                    s.weapon = b.weapon;
                }
                None => out.push(Source {
                    attacker: b.attacker,
                    attacker_id: b.attacker_id,
                    weapon: b.weapon,
                    damage: b.damage,
                }),
            }
        }
        out.sort_by(|a, b| b.damage.cmp(&a.damage));
        out
    }
}

/// Where local player `player`'s tally is kept: 0 the main player, 1 to 3
/// the couch guests.
pub(super) fn tally_id(player: usize) -> egui::Id {
    egui::Id::new(("death recap tally", player))
}

/// Which rider dealt `s`'s latest hit. The rules name only the attacker's
/// character, so of the riders on that character the one nearest the line
/// the hit came in on (`hurt_bearing`): two riders may share a character.
pub(super) fn attacker_id(s: &Snapshot) -> Option<u64> {
    let character = s.own.attacker_rider?;
    let bearing = f32::from(s.own.hurt_bearing) / 10430.378;
    let way = glam::Vec3::new(bearing.sin(), 0., bearing.cos());
    let line = |o: &peck_session::Remote| {
        (o.position() - s.own.pos)
            .with_y(0.)
            .normalize_or_zero()
            .dot(way)
    };
    s.others
        .iter()
        .filter(|o| {
            o.id != s.id && peck_session::Appearance::unpack(o.livery).rider as u8 == character
        })
        .max_by(|a, b| line(a).total_cmp(&line(b)))
        .map(|o| o.id)
}

/// Local player `player`'s tally, kept in egui's memory between frames.
pub(super) fn tally(ctx: &egui::Context, s: &Snapshot, player: usize) -> Tally {
    let id = tally_id(player);
    let attacker = attacker_id(s);
    ctx.data_mut(|d| {
        let tally = d.get_temp_mut_or_default::<Tally>(id);
        tally.observe_from(&s.own, s.tick, attacker);
        tally.clone()
    })
}

/// The death recap's lines: how you went down and what to try next.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Recap {
    /// "DNI · Laser eyes at 31 m/s · 42 m"
    pub how: String,
    /// "You: 6 m/s (walk: nothing fires)"
    pub you: String,
    /// "DNI · Laser eyes · 58", most damage first.
    pub sources: Vec<String>,
    pub tip: &'static str,
}

/// The weapon a death is put down to, in the words of both the "eliminated
/// by" header and the recap card: the kill record's if the feed has it,
/// else the rules' last hit.
pub(super) fn death_weapon(record: Option<&KillRecord>, hit_by: Weapon) -> &'static str {
    record.map_or(hit_by, |r| r.weapon).name()
}

/// After a respawn the recap stays, compact, for 6 s…
pub(super) const AFTER_RESPAWN_TICKS: u32 = 6 * peck_session::HZ;
/// …fading over its last second.
const AFTER_RESPAWN_FADE: u32 = peck_session::HZ;

/// A local player's last death, kept until the next: the compact card after
/// the respawn, and "Last death" on the Tab standings and Pause read it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct LastDeath {
    /// The rider who died: a replay's camera may move to another.
    pub id: u64,
    /// When they went down.
    pub tick: u32,
    /// The header's line: "shillie  ·  Egg Launcher".
    pub cause: String,
    pub recap: Recap,
    /// The next life's spawn tick, once back on the grid.
    pub respawn: Option<u32>,
    /// Fired since the respawn: the compact card has gone.
    pub fired: bool,
}

impl LastDeath {
    /// Watch a frame of `own` (rider `id`) at `tick`. False when this death
    /// no longer applies: a rewind to before it, or another rider.
    fn observe(&mut self, id: u64, own: &peck_session::Rider, tick: u32) -> bool {
        if id != self.id || tick < self.tick {
            return false;
        }
        if own.dead == 0 && own.spawn_tick > self.tick {
            if self.respawn != Some(own.spawn_tick) {
                self.respawn = Some(own.spawn_tick);
                self.fired = false;
            }
            self.fired |= own.shot >= own.spawn_tick && own.shot > 0;
        }
        true
    }
    /// The compact card's opacity at `tick`: for 6 s after the respawn,
    /// fading at the end, and gone once the rider fires.
    pub fn card_opacity(&self, tick: u32) -> Option<f32> {
        let age = tick.checked_sub(self.respawn?)?;
        (!self.fired && age < AFTER_RESPAWN_TICKS).then(|| {
            let left = AFTER_RESPAWN_TICKS - age;
            (left as f32 / AFTER_RESPAWN_FADE as f32).min(1.)
        })
    }
    /// The card's text in reading order, for a screen reader.
    pub fn spoken(&self) -> String {
        let mut said = format!("Last death: {}. {}.", self.recap.how, self.recap.you);
        for row in &self.recap.sources {
            said.push_str(&format!(" {row}."));
        }
        said.push(' ');
        said.push_str(self.recap.tip);
        said
    }
}

/// Where local player `player`'s last death is kept.
pub(super) fn last_death_id(player: usize) -> egui::Id {
    egui::Id::new(("last death", player))
}

/// Keep `death` as local player `player`'s last death (while down).
pub(super) fn remember_death(ctx: &egui::Context, player: usize, death: LastDeath) {
    ctx.data_mut(|d| {
        let kept = d.get_temp_mut_or_insert_with(last_death_id(player), || death.clone());
        // The same death keeps its place; a new one replaces it.
        if kept.id != death.id || kept.tick != death.tick || kept.respawn.is_some() {
            *kept = death;
        } else {
            kept.cause = death.cause;
            kept.recap = death.recap;
        }
    });
}

/// Local player `player`'s last death as of frame `s`, if it still applies.
pub(super) fn last_death(ctx: &egui::Context, s: &Snapshot, player: usize) -> Option<LastDeath> {
    let id = last_death_id(player);
    ctx.data_mut(|d| {
        let mut kept = d.get_temp::<LastDeath>(id)?;
        if kept.observe(s.id, &s.own, s.tick) {
            d.insert_temp(id, kept.clone());
            Some(kept)
        } else {
            d.remove::<LastDeath>(id);
            None
        }
    })
}

/// The kept last death without a frame to check it by: Pause and Results.
pub(super) fn kept_death(ctx: &egui::Context, player: usize) -> Option<LastDeath> {
    ctx.data(|d| d.get_temp::<LastDeath>(last_death_id(player)))
}

/// The recap for a rider who went down at `own_speed` to `killer` (their
/// name), by the kill `record` if the feed has it, else by `weapon`.
/// `run_to_fire` is the standard rules', where nothing fires below a trot.
/// `name` names an attacker in the damage rows.
pub(super) fn recap(
    killer: &str,
    record: Option<&KillRecord>,
    weapon: Weapon,
    own_speed: f32,
    run_to_fire: bool,
    sources: &[Source],
    name: impl Fn(&Source) -> String,
) -> Recap {
    use peck_session::SpeedBand;
    let how = match record {
        Some(r) => format!(
            "{killer}  ·  {} at {:.0} m/s  ·  {:.0} m",
            death_weapon(record, weapon),
            r.killer_speed(),
            r.distance()
        ),
        None => format!("{killer}  ·  {}", death_weapon(None, weapon)),
    };
    let band = SpeedBand::of(own_speed);
    let walking = band == SpeedBand::Walk;
    let note = if walking && run_to_fire {
        ": nothing fires"
    } else {
        ""
    };
    let you = format!(
        "You: {own_speed:.0} m/s ({}{note})",
        band.name().to_lowercase()
    );
    let sources: Vec<String> = sources
        .iter()
        .take(3)
        .map(|s| format!("{}  ·  {}  ·  {}", name(s), s.weapon.name(), s.damage))
        .collect();
    let killer_speed = record.map_or(0., KillRecord::killer_speed);
    let tip = if run_to_fire && walking {
        "Gallop to fire: you were below a trot."
    } else if killer_speed >= SpeedBand::REDLINE {
        "Slipstream behind a rider to reach the redline."
    } else if killer_speed >= own_speed + 8. {
        "They were faster: speed is power, so keep your gallop."
    } else if sources.len() >= 2 {
        "Two riders on you: break away from the crossfire."
    } else if record.is_some_and(|r| r.distance() >= peck_session::LONG_SHOT) {
        "A long shot: ride behind cover to break their line."
    } else {
        "Outride them: the faster you ride, the harder you hit."
    };
    Recap {
        how,
        you,
        sources,
        tip,
    }
}

#[cfg(test)]
mod recap_tests {
    use super::*;

    #[test]
    fn a_laser_at_the_redline_against_a_walk_reads_as_the_lesson() {
        let record = KillRecord {
            seq: 0,
            tick: 900,
            killer: 7,
            victim: 1001,
            killer_rider: 3,
            victim_rider: 0,
            weapon: Weapon::Laser,
            flags: 0,
            speed: 312,
            distance: 420,
        };
        let sources = [Source {
            attacker: Some(3),
            attacker_id: Some(7),
            weapon: Weapon::Laser,
            damage: 100,
        }];
        let recap = recap(
            "DNI",
            Some(&record),
            Weapon::Laser,
            6.0,
            true,
            &sources,
            |_| "DNI".into(),
        );
        assert_eq!(recap.how, "DNI  ·  Laser eyes at 31 m/s  ·  42 m");
        assert_eq!(recap.you, "You: 6 m/s (walk: nothing fires)");
        assert_eq!(recap.tip, "Gallop to fire: you were below a trot.");
        assert_eq!(recap.sources, ["DNI  ·  Laser eyes  ·  100"]);
        // At a gallop, the redliner's lesson is the slipstream.
        let fast = super::recap("DNI", Some(&record), Weapon::Laser, 22., true, &[], |_| {
            String::new()
        });
        assert_eq!(fast.you, "You: 22 m/s (gallop)");
        assert_eq!(fast.tip, "Slipstream behind a rider to reach the redline.");
        // Outside the standard rules a walk is only a walk.
        let classic = super::recap("DNI", None, Weapon::Egg, 6., false, &[], |_| String::new());
        assert_eq!(classic.how, "DNI  ·  Egg Launcher");
        assert_eq!(classic.you, "You: 6 m/s (walk)");
    }

    #[test]
    fn two_attackers_over_three_seconds_give_two_rows_summing_to_the_health_lost() {
        let mut r = rider();
        r.spawn_tick = 10;
        r.hp = 100;
        r.vel = glam::Vec3::Z * 6.;
        let mut tally = Tally::default();
        tally.observe(&r, 50);
        // An early hit, more than 3 s before going down: left out.
        r.hp = 90;
        r.attacker_rider = Some(5);
        r.hit_by = Weapon::Egg;
        tally.observe(&r, 60);
        let start_hp = 90;
        for (tick, attacker, weapon, hp) in [
            (300, 2u8, Weapon::Laser, 70),
            (320, 4, Weapon::Egg, 55),
            (350, 2, Weapon::Laser, 30),
            (400, 4, Weapon::Peck, 0),
        ] {
            r.hp = hp;
            r.attacker_rider = Some(attacker);
            r.hit_by = weapon;
            if hp == 0 {
                r.dead = 120;
                r.vel = glam::Vec3::ZERO;
            }
            tally.observe(&r, tick);
        }
        // Still down a second later: nothing changes.
        tally.observe(&r, 460);
        assert_eq!(tally.down_at, Some(400));
        assert!(
            (tally.speed - 6.).abs() < 1e-3,
            "speed alive {}",
            tally.speed
        );
        let sources = tally.sources();
        assert_eq!(sources.len(), 2, "{sources:?}");
        let total: u16 = sources.iter().map(|s| s.damage).sum();
        assert_eq!(i16::try_from(total).unwrap(), start_hp);
        assert_eq!(sources[0].attacker, Some(2));
        assert_eq!(sources[0].damage, 45);
        assert_eq!(sources[0].weapon, Weapon::Laser);
        assert_eq!(sources[1].attacker, Some(4));
        assert_eq!(sources[1].damage, 45);
        assert_eq!(sources[1].weapon, Weapon::Peck);
        // A new life starts a clean tally.
        r.spawn_tick = 520;
        r.dead = 0;
        r.hp = 100;
        tally.observe(&r, 520);
        assert!(tally.sources().is_empty() && tally.down_at.is_none());
    }

    /// Round 18: two riders on one character (mirror bots) are two rows,
    /// each told apart by the side their hits came from.
    #[test]
    fn two_riders_sharing_a_character_keep_their_own_damage() {
        let mut s = peck_session::Exhibition::new().frame().unwrap();
        let me = s.id;
        s.others.retain(|o| o.id != me);
        assert!(s.others.len() >= 2, "the exhibition has rivals");
        s.own.spawn_tick = 10;
        s.own.hp = 100;
        s.own.pos = glam::Vec3::ZERO;
        let mut twin = peck_session::Appearance::unpack(s.others[0].livery);
        twin.rider = 9;
        let (east, west) = (s.others[0].id, s.others[1].id);
        assert_ne!(east, west);
        for (i, x) in [(0, 30.), (1, -30.)] {
            s.others[i].livery = twin.pack();
            s.others[i].xyz = peck_session::pack(glam::Vec3::new(x, 0., 0.));
        }
        let mut tally = Tally::default();
        tally.observe_from(&s.own, 50, attacker_id(&s));
        // East hits for 60, then west for 25 just before the end.
        for (tick, bearing, hp) in [(60, 16_384_i16, 70), (70, 16_384, 40), (80, -16_384, 15)] {
            s.own.hp = hp;
            s.own.attacker_rider = Some(9);
            s.own.hit_by = Weapon::Laser;
            s.own.hurt_bearing = bearing;
            tally.observe_from(&s.own, tick, attacker_id(&s));
        }
        let sources = tally.sources();
        assert_eq!(sources.len(), 2, "{sources:?}");
        assert_eq!(
            (sources[0].attacker_id, sources[0].damage),
            (Some(east), 60)
        );
        assert_eq!(
            (sources[1].attacker_id, sources[1].damage),
            (Some(west), 25)
        );
        // Named by rider, the two rows stay apart.
        let recap = recap("Kid #1", None, Weapon::Laser, 20., true, &sources, |s| {
            format!("#{}", s.attacker_id.unwrap())
        });
        assert_eq!(
            recap.sources,
            [
                format!("#{east}  ·  Laser eyes  ·  60"),
                format!("#{west}  ·  Laser eyes  ·  25")
            ]
        );
    }

    fn rider() -> peck_session::Rider {
        let mut r = peck_session::Exhibition::new().frame().unwrap().own;
        r.spawn_tick = 10;
        r.hurt_tick = 0;
        r.hp = 100;
        r
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rider() -> peck_session::Rider {
        let mut r = peck_session::Exhibition::new().frame().unwrap().own;
        r.spawn_tick = 10;
        r.hurt_tick = 0;
        r.hp = 100;
        r
    }

    #[test]
    fn two_attackers_on_different_ticks_show_two_arcs() {
        let mut r = rider();
        let mut ledger = Ledger::default();
        ledger.observe(&r, 50);
        r.hurt_tick = 60;
        r.hurt_bearing = 0;
        r.hp = 71;
        ledger.observe(&r, 60);
        r.hurt_tick = 64;
        r.hurt_bearing = i16::MIN;
        r.hp = 42;
        ledger.observe(&r, 64);
        assert_eq!(ledger.marks().len(), 2);
        assert_eq!(ledger.marks()[0].damage, 29);
        assert_eq!(ledger.marks()[1].bearing, i16::MIN);
        // Both still show 0.4 s later; both are gone 1.2 s after the last.
        ledger.observe(&r, 84);
        assert_eq!(ledger.marks().len(), 2);
        ledger.observe(&r, 64 + LIFE_TICKS);
        assert!(ledger.marks().is_empty());
    }

    #[test]
    fn repeated_hits_from_one_side_share_and_refresh_one_arc() {
        let mut r = rider();
        let mut ledger = Ledger::default();
        ledger.observe(&r, 50);
        for (k, tick) in [60u32, 66, 72].into_iter().enumerate() {
            r.hurt_tick = tick;
            r.hurt_bearing = 8_000 + k as i16 * 500;
            r.hp -= 10;
            ledger.observe(&r, tick);
        }
        assert_eq!(ledger.marks().len(), 1);
        assert_eq!(ledger.marks()[0].tick, 72);
        assert_eq!(ledger.marks()[0].damage, 30);
    }

    #[test]
    fn a_new_life_or_a_rewind_clears_the_arcs() {
        let mut r = rider();
        let mut ledger = Ledger::default();
        ledger.observe(&r, 50);
        r.hurt_tick = 60;
        r.hp = 60;
        ledger.observe(&r, 60);
        assert_eq!(ledger.marks().len(), 1);
        r.spawn_tick = 70;
        r.hp = 100;
        ledger.observe(&r, 70);
        assert!(ledger.marks().is_empty());
        r.hurt_tick = 80;
        r.hp = 80;
        ledger.observe(&r, 80);
        assert_eq!(ledger.marks().len(), 1);
        ledger.observe(&r, 75);
        assert!(ledger.marks().is_empty());
    }

    #[test]
    fn arcs_hold_then_fade_and_flash_briefly() {
        let mark = Mark {
            tick: 100,
            bearing: 0,
            damage: 30,
        };
        assert_eq!(opacity(&mark, 99), None);
        assert_eq!(opacity(&mark, 100 + HOLD_TICKS), Some(1.));
        assert!(opacity(&mark, 150).is_some_and(|a| (0.2..1.).contains(&a)));
        assert_eq!(opacity(&mark, 100 + LIFE_TICKS), None);
        let ledger = Ledger {
            marks: vec![mark],
            ..Ledger::default()
        };
        assert!(ledger.flash(100) > 0.5);
        assert_eq!(ledger.flash(100 + FLASH_TICKS), 0.);
    }

    #[test]
    fn arcs_point_at_the_shooter_and_clear_the_frag_banner() {
        let centre = pos2(330., 220.);
        for scale in [0.53, 1., 1.7] {
            let banner =
                Rect::from_center_size(centre + vec2(0., 35.) * scale, vec2(87., 22.) * scale);
            for yaw in (0..=u16::MAX).step_by(512) {
                let mark = Mark {
                    tick: 0,
                    bearing: 0,
                    damage: 200,
                };
                let (points, _) = arc(&mark, yaw as i16, centre, scale);
                assert!(
                    points
                        .iter()
                        .all(|p| !banner.expand(3. * scale).contains(*p))
                );
            }
            let at = |camera: i16| {
                let mark = Mark {
                    tick: 0,
                    bearing: 0,
                    damage: 20,
                };
                arc(&mark, camera, centre, scale).0[6]
            };
            // Shot from straight ahead: the arc sits above the reticle.
            assert!(at(0).y < centre.y && (at(0).x - centre.x).abs() < 0.01);
            // Camera turned a quarter to the left: the shooter is to the right.
            assert!(at(-16_384).x > centre.x);
            // Shot from behind: below.
            assert!(at(i16::MIN).y > centre.y);
        }
    }
}
