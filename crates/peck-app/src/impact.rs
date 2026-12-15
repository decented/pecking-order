//! Render-only landing positions for eliminated competitors and short-lived contact debris.
use super::ragdoll::{self, Blow, Joints, Trajectory};
use super::{Vertex, graphics, quad, tri};
use glam::{Mat4, Quat, Vec3};
use peck_session::{ArenaId, KillRecord, Remote, Snapshot, Weapon};
use std::{cell::RefCell, rc::Rc};

pub(super) struct Landing {
    pub pos: Vec3,
    pub tilt: Quat,
}

pub(super) fn landing(map: ArenaId, r: &Remote, jockey: bool) -> Landing {
    let t = f32::from(r.hurt_age) / 60.;
    let yaw = f32::from(r.yaw) / 10430.378;
    let forward = Vec3::new(yaw.sin(), 0., yaw.cos());
    let right = Vec3::new(forward.z, 0., -forward.x);
    let takeoff = r.position();
    let separated = jockey && r.mounted;
    let travel = (1. - (-3.8 * t).exp()) * (f32::from(r.speed) / 7. * 0.19).min(3.2);
    // The bird rolls to the opposite side of its detached jockey.
    let side = f32::from(r.hurt_side) * if separated { -1.65 } else { 0.18 };
    let delta = forward * travel + right * side * (t * 2.9).min(1.);
    let room = map
        .trace(takeoff + Vec3::Y * 0.22, delta, 0.33, 0.82)
        .map_or(1., |(fraction, _)| (fraction - 0.035).max(0.));
    let at = takeoff + delta * room;
    let radius = if jockey { 0.25 } else { 0. };
    let floor_ray = |radius| map.trace(at + Vec3::Y * 0.28, Vec3::NEG_Y * 55., radius, radius * 2.);
    let (floor, normal) = floor_ray(radius)
        .filter(|(_, n)| n.y >= 0.49)
        .or_else(|| floor_ray(0.))
        .map_or((takeoff.y, Vec3::Y), |(f, n)| {
            (
                at.y + 0.28 - 55. * f,
                if jockey && n.y < 0.49 {
                    Vec3::Y
                } else {
                    graphics(n)
                },
            )
        });
    let airborne = if separated { 1.02 + 3.4 * t } else { 0. };
    let y = floor.max(takeoff.y + airborne - 10.5 * t * t);
    let contact = (1. - (y - floor) / 0.45).clamp(0., 1.) * (t * 4.).min(1.);
    Landing {
        pos: graphics(at.with_y(y)),
        tilt: Quat::IDENTITY.slerp(Quat::from_rotation_arc(Vec3::Y, normal), contact),
    }
}

pub(super) fn roll(age: u32, side: f32, jockey: bool) -> Mat4 {
    let t = (age as f32 / if jockey { 31. } else { 23. }).min(1.);
    let eased = t * t * (3. - 2. * t);
    let settle = ((age as f32 - 25.) / 15.).clamp(0., 1.);
    let bounce = (std::f32::consts::PI * settle).sin() * 0.065;
    Mat4::from_translation(Vec3::Y * (if jockey { 0.27 } else { 0.49 } * eased + bounce))
        * Mat4::from_rotation_z((if jockey { -1.51 } else { 1.43 }) * side * eased)
        * Mat4::from_rotation_x(-0.18 * eased)
}

/// How far round its circle a bereft bird is, and the widest that circle
/// may be at this bearing without running into something, for a rider thrown
/// up `age` ticks ago over `centre` (game space).
pub(super) fn circling(map: ArenaId, centre: Vec3, age: u8) -> (Vec3, f32) {
    let through = f32::from(age.min(120)) / 120.;
    let angle = through * std::f32::consts::TAU * 1.25;
    let out = Vec3::new(angle.sin(), 0., angle.cos());
    let waist = centre + Vec3::Y * 1.1;
    let reach = 4.5;
    let radius = map
        .trace(waist, out * (reach + 1.), 0., 0.)
        .map_or(reach, |(t, _)| (t * (reach + 1.) - 1.).clamp(0.6, reach));
    let pos = centre + out * radius;
    // It runs along the circle, so it faces across the spoke.
    (pos, angle + std::f32::consts::FRAC_PI_2)
}

/// The ragdoll for one fragged jockey, shared by the camera, the shadow, the rig and the effects.
#[derive(Clone)]
pub(super) struct FallPath {
    traj: Rc<Trajectory>,
    pub(super) map: ArenaId,
    /// Where the body stood when it was hit, graphics space.
    pub(super) origin: Vec3,
    /// Thrown straight up in flames by a charged joust.
    pub(super) skyward: bool,
    /// Felled by an arcing Zap (v68): lightning bursts off the body.
    pub(super) zapped: bool,
}

struct Entry {
    id: u64,
    map: ArenaId,
    /// Zero when the hit tick was no longer known at first sight.
    tick: u32,
    xyz: [i16; 3],
    /// The blow came from the authority's kill record rather than from inference.
    recorded: bool,
    path: FallPath,
}

/// Kill records are matched to a death by victim and by the tick of the hit; the hit tick
/// the renderer derives from `hurt_age` is the record's tick exactly, so this only absorbs slack.
const RECORD_SLACK: u32 = 2;
/// A ragdoll this many ticks old or younger is thrown again when the kill record that
/// describes it arrives late. An older one keeps its tumble, so nothing visibly pops.
const RESEED_TICKS: u8 = 3;
/// The newest records kept for matching. A death is on screen for 120 ticks.
const KEPT_RECORDS: usize = 32;

thread_local! {
    static FALLS: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
    static KILLS: RefCell<Vec<KillRecord>> = const { RefCell::new(Vec::new()) };
}

/// Hand the renderer the kill records the client holds, from the live feed or from the
/// replay up to the playhead. Call it every frame, before the scene is prepared, so a
/// death is told the same way wherever it is watched.
pub(super) fn note_kills(records: &[KillRecord]) {
    KILLS.with(|kills| {
        let mut kills = kills.borrow_mut();
        kills.clear();
        kills.extend_from_slice(&records[records.len().saturating_sub(KEPT_RECORDS)..]);
    });
}

/// The record for `victim`'s death at `tick`, the nearest in time when several are close.
fn record_for(victim: u64, tick: u32) -> Option<KillRecord> {
    KILLS.with(|kills| {
        kills
            .borrow()
            .iter()
            .filter(|k| k.victim == victim && k.tick.abs_diff(tick) <= RECORD_SLACK)
            .min_by_key(|k| (k.tick.abs_diff(tick), std::cmp::Reverse(k.tick)))
            .copied()
    })
}

/// Whether a second reading of the same blow is close enough to keep the tumble running.
fn same_blow(a: Blow, b: Blow) -> bool {
    a.weapon == b.weapon && a.skyward == b.skyward && a.dir.dot(b.dir) > 0.98
}

/// The fall for a rider whose hit points are zero. The first sight of a death works out the
/// blow and runs the whole tumble; every later call, from the camera, the body, the shadow
/// and the effects, finds it again by rider and hit tick.
pub(super) fn fall(map: ArenaId, s: &Snapshot, r: &Remote) -> FallPath {
    // The age saturates at 255, so a long-dead body is matched by where it lies instead.
    let tick = (r.hurt_age < 120).then(|| s.tick.saturating_sub(u32::from(r.hurt_age)));
    FALLS.with(|falls| {
        let mut falls = falls.borrow_mut();
        let near = |a: [i16; 3], b: [i16; 3]| {
            a.iter()
                .zip(b)
                .all(|(&a, b)| (i32::from(a) - i32::from(b)).abs() <= 128)
        };
        let same =
            |e: &Entry| e.id == r.id && e.map == map && tick.is_none_or(|tick| tick == e.tick);
        // Your own death's direction is known exactly, but only the record says
        // a charged joust did it.
        let record = tick.and_then(|tick| record_for(r.id, tick));
        if let Some(at) = falls.iter().rposition(|e| same(e) && near(e.xyz, r.xyz)) {
            let found = &mut falls[at];
            if found.recorded || record.is_none() {
                return found.path.clone();
            }
            // The record arrived after the ragdoll started. Settle it now, once.
            found.recorded = true;
            if r.hurt_age > RESEED_TICKS {
                return found.path.clone();
            }
            let blow = blow(s, r, record.as_ref());
            if same_blow(blow, found.path.trajectory().blow) {
                return found.path.clone();
            }
            found.path = FallPath::new(map, r, found.tick, blow);
            return found.path.clone();
        }
        // A new match can reuse a rider id, an arena and a tick: replace what lies elsewhere.
        falls.retain(|e| !same(e));
        let tick_seed = tick.unwrap_or(0);
        let blow = blow(s, r, record.as_ref());
        let path = FallPath::new(map, r, tick_seed, blow);
        if falls.len() >= 24 {
            falls.remove(0);
        }
        falls.push(Entry {
            id: r.id,
            map,
            tick: tick_seed,
            xyz: r.xyz,
            recorded: record.is_some(),
            path: path.clone(),
        });
        path
    })
}

/// Ticks since the rider this loose bird carries was fragged, while it is still startled.
/// The bird's position is the simulation's; only its pose reacts.
pub(super) fn startle(s: &Snapshot, bird: &peck_session::ObjectView) -> Option<u32> {
    const STARTLE_TICKS: u32 = 40;
    s.others
        .iter()
        .filter(|r| r.hp == 0 && r.livery == bird.livery && u32::from(r.hurt_age) < STARTLE_TICKS)
        .filter(|r| r.position().distance(peck_session::unpack(bird.xyz)) < 14.)
        .map(|r| u32::from(r.hurt_age))
        .min()
}

/// What finished this rider. The local player's own record has it exactly, and so does the
/// authority's kill record when one has reached this client: its weapon sets the impulse and
/// the body goes away from where the killer is. Until a record arrives, an egg is told by the
/// blast beside the body on the tick of the hit, and any other weapon by the shooter whose
/// last shot just preceded it, preferring the one whose beam ended at the body.
fn blow(s: &Snapshot, victim: &Remote, record: Option<&KillRecord>) -> Blow {
    let side = |r: &Remote| {
        let yaw = f32::from(r.yaw) / 10430.378;
        graphics(Vec3::new(yaw.cos(), 0., -yaw.sin())) * -f32::from(r.hurt_side)
    };
    // A charged joust sends its victim straight up, alight (v68).
    let skyward = s.version >= peck_session::WEAPONS_VERSION
        && record.is_some_and(|k| k.flags & peck_session::kill_flags::JOUST != 0);
    let fallback = Blow {
        skyward,
        weapon: None,
        dir: side(victim).normalize_or_zero(),
    };
    if victim.id == s.id {
        let bearing = f32::from(s.own.hurt_bearing) / 10430.378;
        // The bearing points at the shooter; the body goes the other way.
        let away = graphics(-Vec3::new(bearing.sin(), 0., bearing.cos()));
        return Blow {
            skyward,
            weapon: Some(s.own.hit_by),
            dir: away.try_normalize().unwrap_or(fallback.dir),
        };
    }
    let away_from = |from: Vec3| graphics((victim.position() - from).with_y(0.)).try_normalize();
    if let Some(record) = record {
        // Positions are read through the quantised remote form, as every client sees them.
        let killer = if record.killer == s.id {
            Some(Remote::from_rider(s.id, s.own, s.tick).position())
        } else {
            s.others
                .iter()
                .find(|r| r.id == record.killer)
                .map(|r| r.position())
        };
        return Blow {
            skyward,
            weapon: Some(record.weapon),
            dir: killer.and_then(away_from).unwrap_or(fallback.dir),
        };
    }
    let age = u32::from(victim.hurt_age);
    let hit_tick = s.tick.saturating_sub(age);
    let at = victim.position() + Vec3::Y;
    let own = peck_session::Remote::from_rider(s.id, s.own, s.tick);
    let shooters = s
        .others
        .iter()
        .chain(std::iter::once(&own))
        .filter(|r| r.id != victim.id && r.last_shot != 0 && r.last_shot <= hit_tick);
    let ago = |r: &Remote| hit_tick - r.last_shot;
    // An egg bursts on the tick it lands, so a blast that old beside the body is the killer,
    // however many other shots have been fired since the egg left the launcher.
    let blast = s.arena.objects.iter().find(|o| {
        o.kind == peck_session::ObjectKind::Explosion
            && (peck_session::BLAST_TICKS.saturating_sub(u32::from(o.life_left))).abs_diff(age) <= 1
            && peck_session::unpack(o.xyz).distance(at)
                < peck_session::Balance::at(s.version).egg_blast_reach()
    });
    if let Some(blast) = blast {
        let launcher = shooters
            .filter(|r| r.weapon == Weapon::Egg && ago(r) <= 90)
            .min_by_key(|r| ago(r))
            .map(|r| r.position());
        let centre = peck_session::unpack(blast.xyz);
        return Blow {
            skyward,
            weapon: Some(Weapon::Egg),
            dir: launcher
                .and_then(away_from)
                .or_else(|| away_from(centre))
                .unwrap_or(fallback.dir),
        };
    }
    shooters
        .filter(|r| match r.weapon {
            Weapon::Laser | Weapon::Zap => ago(r) <= 8,
            Weapon::Peck => ago(r) <= 8 && r.position().distance(victim.position()) < 6.,
            _ => ago(r) <= 90,
        })
        .min_by_key(|r| (peck_session::unpack(r.end).distance(at) >= 3.5, ago(r)))
        .and_then(|shooter| {
            Some(Blow {
                skyward,
                weapon: Some(shooter.weapon),
                dir: away_from(shooter.position())?,
            })
        })
        .unwrap_or(fallback)
}

impl FallPath {
    fn new(map: ArenaId, r: &Remote, tick: u32, blow: Blow) -> Self {
        let yaw = f32::from(r.yaw) / 10430.378;
        let forward = graphics(Vec3::new(yaw.sin(), 0., yaw.cos()));
        // A rider still marked as mounted is thrown from the saddle.
        let lift = if r.mounted { 1.02 } else { 0. };
        let origin = graphics(r.position()) + Vec3::Y * lift;
        let carry = forward * (f32::from(r.speed) / 7.);
        let seed = if tick == 0 {
            (r.xyz
                .iter()
                .fold(0u64, |h, &c| h.rotate_left(17) ^ c as u16 as u64))
                ^ u64::from(r.yaw as u16)
        } else {
            u64::from(tick)
        };
        Self {
            traj: Rc::new(ragdoll::simulate(
                map,
                origin,
                std::f32::consts::PI - yaw,
                carry,
                blow,
                seed ^ r.id.rotate_left(32),
            )),
            map,
            origin,
            skyward: blow.skyward,
            zapped: blow.weapon == Some(Weapon::Zap),
        }
    }

    pub(super) fn joints(&self, age: u8) -> &Joints {
        self.traj.at(usize::from(age))
    }

    pub(super) fn trajectory(&self) -> &Trajectory {
        &self.traj
    }

    /// The middle of the torso, graphics space: what the death camera follows.
    pub(super) fn focus(&self, age: u8) -> Vec3 {
        let j = self.joints(age);
        j[ragdoll::PELVIS].midpoint(j[ragdoll::CHEST])
    }
}

/// A single soft footprint turns and lengthens with the rolling jockey. Sample
/// the receiver across its width and length so the patch follows slopes.
pub(super) fn fallen_shadow(
    out: &mut Vec<Vertex>,
    map: ArenaId,
    ankle: Vec3,
    crown: Vec3,
    cast: u8,
) {
    let floor = |p: Vec3| {
        let start = graphics(p) + Vec3::Y * 0.35;
        map.trace(start, Vec3::NEG_Y * 22., 0., 0.)
            .filter(|(_, n)| n.y > 0.35)
            .map(|(t, n)| (graphics(start - Vec3::Y * (22. * t)), graphics(n)))
    };
    let project = |p: Vec3| {
        if cast == 0 {
            return p;
        }
        let height = floor(p).map_or(3., |(f, _)| (p.y - f.y).clamp(0., 3.));
        p + Vec3::new(0.58, 0., 0.52) * (height * 0.52 * f32::from(cast.min(2)))
    };
    let ankle = project(ankle);
    let crown = project(crown);
    let span = (crown - ankle).with_y(0.);
    let along = span.try_normalize().unwrap_or(Vec3::Z);
    let side = Vec3::Y.cross(along);
    let centre = ankle.midpoint(crown);
    let length = span.length();
    let half_length = 0.38 + 0.5 * length;
    let row = |v: f32| {
        let t = (0.5 + v * half_length / length.max(0.001)).clamp(0., 1.);
        // When both endpoints project onto the boots, they share the same
        // contact shadow. Introduce the head height as they move apart.
        let y = ankle.y + (crown.y - ankle.y) * t * (length / 0.38).min(1.);
        [-1., 0., 1.].map(|u| {
            let p = (centre + along * (v * half_length) + side * (u * 0.41)).with_y(y);
            floor(p).map(|(surface, normal)| {
                let height = (p.y - surface.y).max(0.);
                let vertex = Vertex {
                    p: (surface + normal * 0.018).to_array(),
                    n: [0.67 / (1. + height * 0.8), -1., v],
                    rgb: [0.075, 0.091, 0.092],
                    kind: u,
                    crease: [255, 255, 255, 0],
                };
                (vertex, normal)
            })
        })
    };
    let mut previous = row(-1.);
    for v in [-0.5, 0., 0.5, 1.] {
        let next = row(v);
        for i in 0..2 {
            for triangle in [
                [previous[i], previous[i + 1], next[i + 1]],
                [previous[i], next[i + 1], next[i]],
            ] {
                let [Some((a, an)), Some((b, bn)), Some((c, cn))] = triangle else {
                    continue;
                };
                // Neighbouring samples on different tiers must not stretch a
                // diagonal sheet through the air between them.
                let connected = |a: Vertex, an: Vec3, b: Vertex, bn: Vec3| {
                    let edge = Vec3::from(b.p) - Vec3::from(a.p);
                    edge.dot(an).abs().min(edge.dot(bn).abs()) < 0.10
                };
                if connected(a, an, b, bn) && connected(b, bn, c, cn) && connected(c, cn, a, an) {
                    out.extend([a, b, c]);
                }
            }
        }
        previous = next;
    }
}

/// One feather as three triangles and a quill. `axis` runs along the quill; `vane` is half the width.
fn feather(out: &mut Vec<Vertex>, pos: Vec3, axis: Vec3, vane: Vec3, coat: [f32; 3], size: f32) {
    let root = pos - axis * (0.07 * size);
    let tip = pos + axis * (0.23 * size) + Vec3::Y * (0.024 * size);
    let mid = pos + axis * (0.09 * size);
    let vane = vane * size;
    tri(out, root, mid - vane, tip, coat.map(|x| x * 0.76), 4.);
    tri(out, root, tip, mid + vane, coat.map(|x| 0.10 + x * 0.9), 4.);
    quad(
        out,
        [
            root - vane * 0.08,
            root + vane * 0.08,
            mid + vane * 0.045,
            mid - vane * 0.045,
        ],
        [0.72, 0.62, 0.46],
        4.,
    );
}

/// Ticks the plumage from a kill stays in the air before it is gone.
pub(super) const KILL_FEATHER_TICKS: u32 = 110;

/// The plumage knocked loose by the finishing hit. Each feather has its own throw, drags
/// to a slow flutter, and settles on the floor; the count follows the effects setting.
fn kill_feathers(out: &mut Vec<Vertex>, r: &Remote, fall: &FallPath, age: u32, detail: u8) {
    if age >= KILL_FEATHER_TICKS {
        return;
    }
    let t = age as f32 / 60.;
    let coat = crate::garage::paint(r.livery)[0].map(|c| c.sqrt());
    let blow = fall.trajectory().blow;
    let (push, up, _) = ragdoll::launch(blow.weapon);
    let side = blow.dir.cross(Vec3::Y);
    let origin = fall.origin + Vec3::Y * 1.15;
    let floor = ragdoll::floor_at(fall.map, fall.origin).unwrap_or(fall.origin.y);
    let mut rng = ragdoll::Rng::new(r.id, fall.trajectory().seed ^ 0xFEA7);
    let shrink = ((KILL_FEATHER_TICKS - age) as f32 / 30.).min(1.);
    for _ in 0..8 + 6 * u32::from(detail.min(2)) {
        let v0 = blow.dir * (push * (0.15 + 0.45 * rng.f()))
            + side * (rng.s() * 3.0)
            + Vec3::Y * (1.8 + up * 0.35 * rng.f() + 2.2 * rng.f());
        let sink = Vec3::NEG_Y * (0.8 + 0.5 * rng.f());
        let phase = rng.f() * std::f32::consts::TAU;
        let drag = 1.7;
        let e = (-drag * t).exp();
        let flutter = side * (0.12 * (t * 7. + phase).sin() * (1. - e));
        let mut pos = origin + sink * t + (v0 - sink) * ((1. - e) / drag) + flutter;
        let landed = pos.y <= floor + 0.03;
        pos.y = pos.y.max(floor + 0.03);
        let spin = if landed { phase } else { phase + 7. * t };
        let axis = if landed {
            (side * phase.cos() + blow.dir * phase.sin()).normalize_or_zero()
        } else {
            (side * spin.cos() + blow.dir * spin.sin() + Vec3::Y * (0.42 - 2. * t)).normalize()
        };
        let vane = (axis.cross(Vec3::Y).normalize_or_zero() * (phase + 12. * t).cos()
            + Vec3::Y * (phase + 12. * t).sin())
            * 0.055;
        feather(out, pos, axis, vane, coat, shrink * 0.85);
    }
}

/// Dust thrown up where the tumbling body hits the ground, bigger for a harder landing.
pub(super) fn dust(out: &mut Vec<Vertex>, fall: &FallPath, age: u32, detail: u8) {
    let colour = match fall.map {
        ArenaId::Thornwatch | ArenaId::Gallery => [0.63, 0.57, 0.37],
        ArenaId::RedGorge | ArenaId::GorgeRun | ArenaId::Narrows => [0.84, 0.62, 0.45],
        ArenaId::Coop | ArenaId::CoopXl => [0.89, 0.72, 0.52],
        ArenaId::Clover => [0.52, 0.58, 0.36],
        ArenaId::Serpent => [0.93, 0.88, 0.80],
        ArenaId::Quarry => [0.62, 0.65, 0.68],
        ArenaId::Polder => [0.50, 0.56, 0.33],
        ArenaId::Cinder => [0.34, 0.30, 0.30],
        ArenaId::CoopOval => [0.89, 0.72, 0.52],
        ArenaId::Glacier => [0.92, 0.95, 1.0],
        ArenaId::Flyover => [0.30, 0.30, 0.32],
        ArenaId::Mesa => [0.86, 0.64, 0.42],
    };
    for impact in &fall.trajectory().impacts {
        let since = age as i32 - i32::from(impact.tick);
        if !(0..34).contains(&since) {
            continue;
        }
        let t = since as f32 / 34.;
        let hard = impact.speed.min(9.);
        let puffs = (4. + hard * 1.1) as u32 / if detail == 0 { 2 } else { 1 };
        for k in 0..puffs {
            let a = k as f32 * 2.399963 + f32::from(impact.tick) * 0.7;
            let outward = Vec3::new(a.cos(), 0., a.sin());
            let around = Vec3::new(-a.sin(), 0., a.cos());
            let reach = (0.20 + 0.11 * hard) * (1. - (1. - t) * (1. - t));
            let c = impact.at + outward * reach + Vec3::Y * (0.05 + 0.5 * t * (1. - 0.5 * t));
            let w = (0.05 + 0.022 * hard) * (0.5 + 1.1 * t) * (1. - t).sqrt();
            // A chunky flattened octahedron reads as a soft lump of dust from any side.
            let shade = 0.88 + 0.12 * (a * 3.1).sin();
            let rgb = colour.map(|c| (c * shade).min(1.));
            let (x, y, z) = (outward * w, Vec3::Y * (w * 0.75), around * w);
            for (p, q) in [(x, z), (z, -x), (-x, -z), (-z, x)] {
                tri(out, c + y, c + p, c + q, rgb, 4.);
                tri(out, c - y, c + q, c + p, rgb.map(|v| v * 0.86), 4.);
            }
        }
    }
}

pub(super) fn contact(
    out: &mut Vec<Vertex>,
    sparks: &mut Vec<super::combat_fx::Ray>,
    flashes: &mut Vec<super::combat_fx::Flash>,
    r: &Remote,
    age: u32,
    detail: u8,
    fall: Option<&FallPath>,
    calm: bool,
) {
    let t = age as f32 / 60.;
    let yaw = f32::from(r.yaw) / 10430.378;
    let side = graphics(Vec3::new(yaw.cos(), 0., -yaw.sin())) * f32::from(r.hurt_side);
    let forward = Vec3::new(-side.z, 0., side.x);
    let at = graphics(r.position())
        + side * if r.mounted { 0.36 } else { 0.22 }
        + Vec3::Y * if r.mounted { 1.5 } else { 1.10 };
    super::combat_fx::hit_sparks(sparks, flashes, at, side, age, detail, r.id);
    if let Some(fall) = fall {
        // The finishing hit: a bigger spray unless combat flashes are reduced, and the
        // plumage, which flies whether the rider was on the bird or on foot.
        if !calm {
            let outward = (fall.trajectory().blow.dir + Vec3::Y * 0.2).normalize();
            super::combat_fx::kill_sparks(sparks, flashes, at, outward, age, detail, r.id);
        }
        kill_feathers(out, r, fall, age, detail);
        return;
    }
    if !r.mounted {
        // A small flash at jacket height leaves the jockey silhouette readable.
        if age >= 10 {
            return;
        }
        for k in 0..6 {
            let a = k as f32 * std::f32::consts::TAU / 6. + 0.4;
            let d = (side * 0.48 + Vec3::Y * a.sin() + forward * a.cos()).normalize();
            let w = d.any_orthonormal_vector() * 0.022;
            let p = at + d * (0.12 + t * 2.9);
            tri(
                out,
                p - w,
                p + w,
                p + d * (0.18 * (1. - t * 5.)),
                [1., 0.79, 0.43],
                4.,
            );
        }
        return;
    }
    let coat = crate::garage::paint(r.livery)[0].map(|c| c.sqrt());
    // Bounded: at most 12 feathers per struck rider.
    for k in 0..(6 + detail.min(2) * 3) {
        let seed = (r.id % 71) as f32 + f32::from(k) * 2.40;
        let lift = 1.3 + 1.3 * (seed * 1.7).sin().abs();
        let v = side * (1.0 + seed.cos() * 0.65) + forward * (seed.sin() * 1.75) + Vec3::Y * lift;
        let pos = at + v * t + Vec3::NEG_Y * (5.7 * t * t);
        let axis = (side * (seed + 7. * t).cos()
            + forward * (seed + 7. * t).sin()
            + Vec3::Y * (0.42 - 2. * t))
            .normalize();
        let vane = (axis.cross(Vec3::Y).normalize_or_zero() * (seed + 12. * t).cos()
            + Vec3::Y * (seed + 12. * t).sin())
            * 0.055;
        feather(out, pos, axis, vane, coat, 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallen_shadow_follows_the_body_across_a_canopy_edge() {
        // Roll across the east edge of the Coop pit canopy, above the yard.
        let pose = Mat4::from_rotation_translation(
            Quat::from_rotation_z(-std::f32::consts::FRAC_PI_2),
            Vec3::new(13.15, 3.82, -18.),
        );
        let mut mesh = Vec::new();
        let point = |y| pose.transform_point3(Vec3::Y * y);
        fallen_shadow(&mut mesh, ArenaId::Coop, point(0.10), point(1.45), 0);
        assert!(mesh.iter().any(|v| v.p[1] > 3.5 && v.p[0] < 13.7));
        assert!(mesh.iter().any(|v| v.p[1] < 0.1 && v.p[0] > 14.4));
        for tri in mesh.chunks_exact(3) {
            assert!(tri.iter().all(|v| (v.p[1] - tri[0].p[1]).abs() < 0.1));
        }
    }
    /// A snapshot with a dead victim at `at` and nobody else, ready for shooters.
    fn scene(age: u8, at: Vec3) -> (Snapshot, Remote) {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.tick = 1000;
        s.own.shot = 0;
        s.arena.objects.clear();
        let base = s.others[0];
        let victim = Remote {
            id: 9001,
            hp: 0,
            hurt_age: age,
            xyz: peck_session::pack(at),
            last_shot: 0,
            ..base
        };
        s.others = vec![victim];
        (s, victim)
    }

    fn shooter(id: u64, weapon: Weapon, at: Vec3, last_shot: u32, end: Vec3) -> Remote {
        let (s, _) = scene(255, at);
        Remote {
            id,
            hp: 100,
            hurt_age: 255,
            weapon,
            last_shot,
            xyz: peck_session::pack(at),
            end: peck_session::pack(end),
            ..s.others[0]
        }
    }

    #[test]
    fn an_egg_kill_is_told_by_its_blast_not_by_whoever_fired_last() {
        let at = Vec3::new(0., 0.001, -39.);
        let (mut s, victim) = scene(4, at);
        // The launcher fired 44 ticks before the hit; a bystander's laser went off just before it.
        s.others
            .push(shooter(9002, Weapon::Egg, at - Vec3::Z * 20., 952, at));
        s.others.push(shooter(
            9003,
            Weapon::Laser,
            at + Vec3::X * 30.,
            995,
            at + Vec3::X * 60.,
        ));
        s.arena.objects.push(peck_session::ObjectView {
            id: 77,
            kind: peck_session::ObjectKind::Explosion,
            livery: 0,
            xyz: peck_session::pack(at + Vec3::Y),
            yaw: 0,
            velocity: [0; 3],
            life_left: (peck_session::BLAST_TICKS - 4) as u8,
        });
        let blow = blow(&s, &victim, None);
        assert_eq!(blow.weapon, Some(Weapon::Egg));
        // The shell came from -Z in sim space, so the body goes toward +Z there.
        assert!(blow.dir.dot(graphics(Vec3::Z)) > 0.99, "{:?}", blow.dir);
    }

    #[test]
    fn a_beam_kill_is_the_shooter_whose_beam_ended_at_the_body() {
        let at = Vec3::new(0., 0.001, -39.);
        let (mut s, victim) = scene(3, at);
        s.others.push(shooter(
            9002,
            Weapon::Laser,
            at + Vec3::X * 12.,
            996,
            at + Vec3::Y,
        ));
        // Fired on the very tick of the hit, but into the distance.
        s.others.push(shooter(
            9003,
            Weapon::Laser,
            at - Vec3::Z * 9.,
            997,
            at - Vec3::Z * 40.,
        ));
        let blow = blow(&s, &victim, None);
        assert_eq!(blow.weapon, Some(Weapon::Laser));
        assert!(blow.dir.dot(graphics(-Vec3::X)) > 0.99, "{:?}", blow.dir);
        // With nobody in sight the body is simply pushed to the side it was struck on.
        s.others.truncate(1);
        let alone = super::blow(&s, &victim, None);
        assert_eq!(alone.weapon, None);
        assert!(alone.dir.length() > 0.99);
    }

    #[test]
    fn a_fall_is_replaced_when_the_same_rider_dies_again_at_the_same_tick_elsewhere() {
        let (mut s, victim) = scene(0, Vec3::new(0., 0.001, -39.));
        let first = fall(ArenaId::Coop, &s, &victim);
        let again = fall(ArenaId::Coop, &s, &victim);
        assert!(Rc::ptr_eq(&first.traj, &again.traj));
        let moved = Remote {
            xyz: peck_session::pack(Vec3::new(20., 0.001, -39.)),
            ..victim
        };
        s.others = vec![moved];
        let elsewhere = fall(ArenaId::Coop, &s, &moved);
        assert!(!Rc::ptr_eq(&first.traj, &elsewhere.traj));
        assert!(elsewhere.origin.distance(first.origin) > 15.);
    }

    fn egg_record(tick: u32, killer: u64) -> KillRecord {
        KillRecord {
            seq: 0,
            tick,
            killer,
            victim: 9001,
            killer_rider: 0,
            victim_rider: 1,
            weapon: Weapon::Egg,
            flags: peck_session::kill_flags::DIRECT_EGG,
            speed: 0,
            distance: 200,
        }
    }

    /// One client watching the death of rider 9001 at tick 988, first seen at `first`
    /// ticks after the hit; the record is held from `recorded` ticks after the hit. It
    /// sees no blast, and the killer stands where it stood. Returns the blow and the
    /// settled pose.
    fn watch(first: u8, recorded: u8) -> (Blow, ragdoll::Joints) {
        let at = Vec3::new(0., 0.001, -39.);
        let record = egg_record(988, 9002);
        let mut out = None;
        for age in first..=(first + 8).min(119) {
            let (mut s, victim) = scene(age, at);
            s.tick = 988 + u32::from(age);
            s.others
                .push(shooter(9002, Weapon::Laser, at - Vec3::Z * 20., 0, at));
            let held = [record];
            note_kills(if age >= recorded { &held } else { &[] });
            let path = fall(ArenaId::Coop, &s, &victim);
            out = Some((path.trajectory().blow, *path.joints(119)));
        }
        out.unwrap()
    }

    #[test]
    fn a_kill_record_sets_the_impulse_class_even_with_no_blast_in_sight() {
        // The old inference sees neither blast nor recent shot and falls back to a medium throw.
        let (before, _) = watch(0, 255);
        assert_eq!(before.weapon, None);
        let (blow, _) = watch(0, 0);
        assert_eq!(blow.weapon, Some(Weapon::Egg));
        assert_eq!(
            ragdoll::launch(blow.weapon),
            ragdoll::launch(Some(Weapon::Egg))
        );
        // The killer stood at -Z, so the body goes toward +Z.
        assert!(blow.dir.dot(graphics(Vec3::Z)) > 0.99, "{:?}", blow.dir);
    }

    #[test]
    fn the_live_client_and_the_replay_seek_draw_the_same_death() {
        // Each reader has its own thread, so its own cache of falls, as separate clients would.
        let run = |first, recorded| {
            std::thread::spawn(move || {
                let (blow, pose) = watch(first, recorded);
                (blow.weapon, blow.dir, pose)
            })
            .join()
            .unwrap()
        };
        // Live: seen on the hit tick, the record arrives two frames later and re-seeds.
        let live = run(0, 2);
        // Replay: a seek lands thirty ticks into the death with the record already held.
        let seek = run(30, 0);
        // A client that only saw it from the start with the record at hand.
        let early = run(0, 0);
        assert_eq!(live.0, Some(Weapon::Egg));
        assert_eq!(live.2, seek.2);
        assert_eq!(live.2, early.2);
        assert_eq!(live.1, seek.1);
    }

    #[test]
    fn a_record_that_arrives_late_does_not_throw_the_body_again() {
        let (_, pose_none) = watch(0, 255);
        let (blow, late) = watch(0, 6);
        // Six ticks in is past the re-seed window, so the inferred tumble stays.
        assert_eq!(blow.weapon, None);
        assert_eq!(late, pose_none);
    }
}
