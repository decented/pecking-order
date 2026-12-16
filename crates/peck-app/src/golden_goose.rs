//! The Golden Goose (rules v71), drawn plainly: the big golden egg and its
//! parachute, the eggs of a laying as gold balls, the chicks as small gold
//! boxes and each chick's laser as a thin red line. Everything comes from
//! the snapshot's [`GoldenEggView`] and [`Brood`] objects; the brood's eggs,
//! chicks and lasers are derived with the rules' own code.
use super::super::{Vertex, graphics, quad};
use super::{Flash, Ray, cube};
use glam::Vec3;
use peck_session::{Brood, GoldenEggView, ObjectView, Snapshot, unpack};
use std::f32::consts::{PI, TAU};

const GOLD: [f32; 3] = [1.5, 1.08, 0.22];
const CHICK: [f32; 3] = [1.3, 1.05, 0.3];
const CANOPY: [f32; 3] = [0.95, 0.25, 0.2];
const LASER: [f32; 3] = [2.4, 0.15, 0.1];

/// An ellipsoid of `radius` across and `tall` high, centred at `centre`
/// (graphics space).
fn ball(out: &mut Vec<Vertex>, centre: Vec3, radius: f32, tall: f32, colour: [f32; 3]) {
    const RINGS: usize = 6;
    const SIDES: usize = 10;
    let point = |ring: usize, side: usize| {
        let lat = PI * ring as f32 / RINGS as f32 - PI / 2.;
        let lon = TAU * side as f32 / SIDES as f32;
        centre
            + Vec3::new(
                lat.cos() * lon.cos() * radius,
                lat.sin() * tall,
                lat.cos() * lon.sin() * radius,
            )
    };
    for ring in 0..RINGS {
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            quad(
                out,
                [
                    point(ring, side),
                    point(ring + 1, side),
                    point(ring + 1, next),
                    point(ring, next),
                ],
                colour,
                4.,
            );
        }
    }
}

/// The big golden egg: under its parachute while it falls, then on the
/// ground with a beam of light over it. Carried, its carrier shows it.
pub(in crate::scene) fn golden_egg(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    o: &ObjectView,
    tick: u32,
) {
    let Some(egg) = GoldenEggView::from_object(o) else {
        return;
    };
    if egg.carrier.is_some() {
        return;
    }
    let at = graphics(egg.pos);
    ball(out, at + Vec3::Y * 0.85, 0.62, 0.85, GOLD);
    if egg.parachute() {
        let top = at + Vec3::Y * 6.5;
        let rim: Vec<Vec3> = (0..8)
            .map(|k| {
                let a = TAU * k as f32 / 8.;
                top + Vec3::new(a.cos() * 3., -1.2, a.sin() * 3.)
            })
            .collect();
        for k in 0..8 {
            let next = rim[(k + 1) % 8];
            quad(out, [top, rim[k], next, top], CANOPY, 4.);
            quad(out, [top, next, rim[k], top], CANOPY, 4.);
            rays.push(Ray::new(
                at + Vec3::Y * 1.5,
                rim[k],
                [0.9, 0.9, 0.85],
                0.01,
                0.6,
            ));
        }
    } else {
        let pulse = 0.6 + 0.4 * (tick as f32 * 0.08).sin();
        rays.push(
            Ray::new(
                at + Vec3::Y * 1.7,
                at + Vec3::Y * 30.,
                [1.2, 0.9, 0.2],
                0.12,
                0.5 * pulse,
            )
            .glow(2.),
        );
        flashes.push(Flash::flare(
            at + Vec3::Y * 0.9,
            [1., 0.8, 0.25],
            1.5 * pulse,
            1.2,
            pulse,
        ));
    }
}

/// A laying: its rolling eggs, its chicks and their lasers at the riders
/// in `s` (the viewer's teammates left out).
pub(in crate::scene) fn brood(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    o: &ObjectView,
    s: &Snapshot,
) {
    let Some(brood) = Brood::from_object(o, s.tick) else {
        return;
    };
    let map = s.arena.map;
    for egg in brood.eggs(map, s.tick) {
        let at = graphics(egg.pos) + Vec3::Y * 0.28;
        let lean = Vec3::new(egg.wobble.sin(), 0., 0.) * 0.08;
        ball(out, at + lean, 0.21, 0.28, GOLD);
    }
    for chick in brood.chicks(map, s.tick) {
        let at = graphics(chick.pos);
        let ahead = graphics(Vec3::new(chick.heading.sin(), 0., chick.heading.cos()));
        let across = ahead.cross(Vec3::Y);
        // A hop as it runs.
        let hop = ((chick.age as f32 * 0.5).sin().abs()) * 0.08;
        cube(
            out,
            at + Vec3::Y * hop,
            across * 0.14,
            ahead * 0.18,
            Vec3::Y * 0.36,
            CHICK,
        );
    }
    // The chicks' targets: every rider up but the owner's side, as far as
    // the viewer can tell it (its own teammates, when it is on that side).
    let owner_side = s.id == brood.owner || s.allies.contains(&brood.owner);
    let mut riders: Vec<(u64, Vec3)> = s
        .others
        .iter()
        .filter(|r| r.hp > 0)
        .map(|r| (r.id, unpack(r.xyz)))
        .collect();
    if s.own.hp > 0 {
        riders.push((s.id, s.own.pos));
    }
    let riders = riders
        .into_iter()
        .filter(|&(id, _)| !(owner_side && (id == s.id || s.allies.contains(&id))));
    for laser in brood.lasers(map, s.tick, riders) {
        rays.push(Ray::new(graphics(laser.from), graphics(laser.to), LASER, 0.015, 0.9).glow(2.4));
    }
}
