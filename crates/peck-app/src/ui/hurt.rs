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

/// The ledger kept in egui's memory between frames.
pub(super) fn ledger(ctx: &egui::Context, own: &peck_session::Rider, tick: u32) -> Ledger {
    let id = egui::Id::new("incoming hit ledger");
    ctx.data_mut(|d| {
        let ledger = d.get_temp_mut_or_default::<Ledger>(id);
        ledger.observe(own, tick);
        ledger.clone()
    })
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
