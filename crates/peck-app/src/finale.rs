//! The end of a match: a slow-motion replay of the deciding frag from the killer's chase
//! camera, then a podium for the top riders while the results panel slides in.
//!
//! The replay is cut from a short buffer of frames kept while the match runs. In a local
//! match the frames come from the in-process authority and hold the whole field; on a LAN
//! they are the client's own snapshots, which leave out riders the local rider cannot see,
//! so the two riders in the frag are held where they were last seen. A frag opens a clip that
//! keeps the run-up and the aftermath, so a match that ends on the clock still has its last
//! frag to show. A recording would work for a host but not for a guest, and would have to be
//! re-simulated from the grid before it could be played.
use crate::scene::{self, Camera};
use glam::Vec3;
use peck_session::{
    ArenaId, CakeView, HEIGHT, HZ, KillRecord, RADIUS, Remote, RideMotion, Rider, ScoreEntry,
    Snapshot, Team, Weapon, pack, team_totals,
};
use std::collections::VecDeque;

/// Ticks of run-up kept before a frag, and of aftermath after it.
pub const LEAD_TICKS: u32 = 72;
pub const TAIL_TICKS: u32 = 18;
const KEEP_CLIPS: usize = 4;
/// Game ticks that pass per tick of the replay.
pub const SLOW_MOTION: f32 = 0.5;
/// Under Reduced camera motion the replay runs at ordinary speed.
const REDUCED_LEAD: u32 = 48;
const REDUCED_TAIL: u32 = 12;
const BEAT_HOLD: f32 = 0.4;
/// Seconds the podium moves before a still backdrop settles.
pub const SETTLE: f32 = 5.;
const SLIDE_AT: f32 = 0.3;
const SLIDE_FOR: f32 = 0.8;
const BANNER_HOLD: f32 = 2.8;
const BANNER_FADE: f32 = 0.6;
const BANNER_IN: f32 = 0.35;

/// The riders on the podium and the order they stand in.
const PODIUM: usize = 3;

fn ease_out(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}

/// The side that won a Team Frag match, if the totals are not level.
pub fn winning_side(standings: &[ScoreEntry]) -> Option<Team> {
    if !standings.iter().any(|row| row.team().is_some()) {
        return None;
    }
    let (mint, copper) = team_totals(standings.iter().copied());
    match mint.cmp(&copper) {
        std::cmp::Ordering::Greater => Some(Team::Mint),
        std::cmp::Ordering::Less => Some(Team::Copper),
        std::cmp::Ordering::Equal => None,
    }
}

fn ranked(standings: &[ScoreEntry], side: Option<Team>) -> Vec<ScoreEntry> {
    let mut rows: Vec<_> = standings
        .iter()
        .copied()
        .filter(|row| side.is_none_or(|team| row.team() == Some(team)))
        .collect();
    rows.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
    rows
}

/// The rider the finish belongs to: the top rider, or in Team Frag the top rider of the
/// winning side.
pub fn winner(standings: &[ScoreEntry]) -> Option<ScoreEntry> {
    ranked(standings, winning_side(standings)).first().copied()
}

/// The riders who stand on the podium, best first. In Team Frag these are the winning
/// team's top riders.
pub fn podium_riders(standings: &[ScoreEntry]) -> Vec<ScoreEntry> {
    let mut rows = ranked(standings, winning_side(standings));
    rows.truncate(PODIUM);
    rows
}

/// Whom the end-of-match camera follows: the rider who made the deciding frag, and
/// failing that the winner.
pub fn camera_target(deciding: Option<&KillRecord>, standings: &[ScoreEntry]) -> Option<u64> {
    deciding
        .map(|record| record.killer)
        .or_else(|| winner(standings).map(|row| row.id))
}

fn on_winning_side(killer: u64, standings: &[ScoreEntry]) -> bool {
    match winning_side(standings) {
        Some(side) => standings
            .iter()
            .any(|row| row.id == killer && row.team() == Some(side)),
        None => winner(standings).is_some_and(|row| row.id == killer),
    }
}

/// A frag with the snapshots around it, oldest first.
#[derive(Clone)]
pub struct Clip {
    pub record: KillRecord,
    frames: Vec<Snapshot>,
}

fn heading_between(a: i16, b: i16, mix: f32) -> i16 {
    a.wrapping_add((f32::from(b.wrapping_sub(a)) * mix).round() as i16)
}

impl Clip {
    pub fn first_tick(&self) -> u32 {
        self.frames.first().map_or(0, |s| s.tick)
    }
    pub fn last_tick(&self) -> u32 {
        self.frames.last().map_or(0, |s| s.tick)
    }
    pub fn len(&self) -> usize {
        self.frames.len()
    }
    /// The frame at a fractional tick, with the riders moved between the two nearest snapshots.
    /// The frame at a fractional tick. A client's snapshots leave out riders the local rider
    /// cannot see, so the two in the frag are held where they were last seen when they drop out.
    fn at(&self, tick: f32) -> Option<Snapshot> {
        let mut frame = self.interpolated(tick)?;
        let nearest = self.frames.partition_point(|f| f.tick as f32 <= tick);
        for id in [self.record.killer, self.record.victim] {
            if frame.others.iter().any(|r| r.id == id) {
                continue;
            }
            let earlier = self.frames[..nearest].iter().rev();
            let later = self.frames[nearest..].iter();
            if let Some(rider) = earlier
                .chain(later)
                .find_map(|f| f.others.iter().find(|r| r.id == id))
            {
                frame.others.push(*rider);
            }
        }
        Some(frame)
    }
    /// Whether `id` appears anywhere in the clip.
    fn features(&self, id: u64) -> bool {
        self.frames
            .iter()
            .any(|f| f.others.iter().any(|r| r.id == id))
    }
    fn interpolated(&self, tick: f32) -> Option<Snapshot> {
        let after = self.frames.partition_point(|f| f.tick as f32 <= tick);
        let a = &self.frames[after
            .saturating_sub(1)
            .min(self.frames.len().checked_sub(1)?)];
        let mut frame = a.clone();
        let Some(b) = self.frames.get(after).filter(|b| b.tick > a.tick) else {
            return Some(frame);
        };
        let mix = ((tick - a.tick as f32) / (b.tick - a.tick) as f32).clamp(0., 1.);
        for rider in &mut frame.others {
            let Some(next) = b.others.iter().find(|r| r.id == rider.id) else {
                continue;
            };
            if (next.hp == 0) != (rider.hp == 0)
                || next.position().distance_squared(rider.position()) > 64.
            {
                continue;
            }
            let (x, y) = (rider.xyz, next.xyz);
            rider.xyz = std::array::from_fn(|k| {
                (f32::from(x[k]) + (f32::from(y[k]) - f32::from(x[k])) * mix).round() as i16
            });
            rider.yaw = heading_between(rider.yaw, next.yaw, mix);
            rider.pitch = (f32::from(rider.pitch)
                + (f32::from(next.pitch) - f32::from(rider.pitch)) * mix)
                .round() as i16;
        }
        Some(frame)
    }
    fn position(&self, tick: f32, id: u64) -> Option<Vec3> {
        self.at(tick)?
            .others
            .iter()
            .find(|r| r.id == id)
            .map(|r| r.position())
    }
}

/// Where a rider stands, as the camera sees it, in a frame whose own rider is that rider.
fn rider_view(frame: &mut Snapshot, remote: &Remote, velocity: Vec3) {
    let mut own = frame.own;
    own.pos = remote.position();
    own.vel = velocity;
    own.yaw = remote.yaw;
    own.pitch = remote.pitch;
    own.hp = i16::from(remote.hp);
    own.livery = remote.livery;
    own.crouched = remote.motion.crouched();
    own.grounded = remote.motion.grounded();
    own.kit.foot_ticks = if remote.mounted { 0 } else { 60 };
    own.kit.charge = 0;
    own.shot = 0;
    own.hurt_tick = 0;
    own.dead = 0;
    frame.own = own;
    frame.id = remote.id;
}

/// Keeps the recent snapshots and cuts a clip whenever a frag is recorded, and in King of
/// the Cake whenever someone takes the cake.
#[derive(Default)]
pub struct Recorder {
    ring: VecDeque<Snapshot>,
    seen: Option<u32>,
    open: Option<Clip>,
    clips: VecDeque<Clip>,
    cake_seen: Option<u32>,
    take: Option<Clip>,
    takes: VecDeque<Clip>,
    /// The most spectacular knock-off of the match so far (Nobody dies).
    best: Option<Clip>,
}

/// How a knock-off ranks for the play of the match: a joust first, then a
/// bunting catch, a knock-off from the air, a fast peck and a long shot,
/// with speed breaking ties.
pub fn spectacle(record: &KillRecord) -> f32 {
    use peck_session::kill_flags::{AIRBORNE, FAST_PECK, JOUST, TRAP};
    let kind = if record.has(JOUST) {
        100.
    } else if record.has(TRAP) {
        80.
    } else if record.has(AIRBORNE) {
        60.
    } else if record.has(FAST_PECK) {
        50.
    } else if record.distance() >= 40. {
        30. + record.distance() / 10.
    } else {
        0.
    };
    kind + record.killer_speed().min(45.) / 2.
}

/// What the play of the match was, in a few words.
pub fn play_words(record: &KillRecord, name: &dyn Fn(u64, u8) -> String) -> String {
    use peck_session::kill_flags::{AIRBORNE, FAST_PECK, JOUST, TRAP};
    let killer = name(record.killer, record.killer_rider);
    let victim = name(record.victim, record.victim_rider);
    let speed = record.killer_speed().round();
    if record.has(JOUST) {
        format!("{killer} jousts {victim} off at {speed} m/s")
    } else if record.has(TRAP) {
        format!("{victim} rides into {killer}'s bunting")
    } else if record.has(AIRBORNE) {
        format!("{killer} knocks {victim} off from the air")
    } else if record.has(FAST_PECK) {
        format!("{killer} pecks {victim} off at {speed} m/s")
    } else if record.distance() >= 40. {
        format!(
            "{killer} knocks {victim} off from {:.0} m",
            record.distance()
        )
    } else {
        format!("{killer} knocks {victim} off")
    }
}

impl Recorder {
    pub fn clear(&mut self) {
        *self = Self::default();
    }
    /// A rider's look, from the newest frame that holds the rider.
    fn livery(&self, id: u64) -> Option<u64> {
        self.ring
            .iter()
            .rev()
            .find_map(|f| f.others.iter().find(|r| r.id == id).map(|r| r.livery))
    }
    pub fn clips(&self) -> std::collections::vec_deque::Iter<'_, Clip> {
        self.clips.iter()
    }
    /// Take the newest frame and any frag records that came with it.
    pub fn observe(&mut self, latest: Option<&Snapshot>, kills: &[KillRecord]) {
        let Some(latest) = latest else { return };
        if self.ring.back().is_some_and(|last| latest.tick < last.tick) {
            self.clear();
        }
        let fresh = self.ring.back().is_none_or(|last| latest.tick > last.tick);
        if fresh {
            let mut frame = latest.clone();
            if !frame.others.iter().any(|r| r.id == frame.id) {
                frame
                    .others
                    .push(Remote::from_rider(frame.id, frame.own, frame.tick));
            }
            self.ring.push_back(frame.clone());
            while self.ring.len() > LEAD_TICKS as usize + 8 {
                self.ring.pop_front();
            }
            if let Some(clip) = &mut self.take {
                clip.frames.push(frame.clone());
                if latest.tick >= clip.record.tick + TAIL_TICKS {
                    self.finish_take();
                }
            }
            if let Some(clip) = &mut self.open {
                clip.frames.push(frame);
                if latest.tick >= clip.record.tick + TAIL_TICKS {
                    self.finish();
                }
            }
        }
        let takes: Vec<_> = latest
            .cake
            .iter()
            .flat_map(|cake| cake.events.iter())
            .filter(|e| e.kind.taken() && self.cake_seen.is_none_or(|seen| e.seq > seen))
            .copied()
            .collect();
        for event in takes {
            self.cake_seen = Some(event.seq);
            self.finish_take();
            let from = event.tick.saturating_sub(LEAD_TICKS);
            self.take = Some(Clip {
                record: moment(event.tick, event.rider, event.character),
                frames: self
                    .ring
                    .iter()
                    .filter(|f| f.tick >= from)
                    .cloned()
                    .collect(),
            });
        }
        let fresh: Vec<_> = kills
            .iter()
            .filter(|r| r.is_frag() && self.seen.is_none_or(|seen| r.seq > seen))
            .copied()
            .collect();
        for record in &fresh {
            self.seen = Some(record.seq);
            self.finish();
            let from = record.tick.saturating_sub(LEAD_TICKS);
            self.open = Some(Clip {
                record: *record,
                frames: self
                    .ring
                    .iter()
                    .filter(|f| f.tick >= from)
                    .cloned()
                    .collect(),
            });
        }
    }
    /// Close the cake clip that is still collecting its aftermath.
    fn finish_take(&mut self) {
        if let Some(clip) = self.take.take()
            && clip.len() > 1
        {
            if self.takes.len() == 2 {
                self.takes.pop_front();
            }
            self.takes.push_back(clip);
        }
    }
    /// The winning moment of a cake match: the final seconds if `winner` ends it holding
    /// the cake, otherwise the last time they took it.
    fn cake_moment(&mut self, latest: &Snapshot, winner: u64, character: u8) -> Option<Clip> {
        self.finish_take();
        let holding = latest.cake.as_ref().and_then(|c| c.carrier) == Some(winner);
        if holding {
            let frames: Vec<_> = self.ring.iter().cloned().collect();
            let last = frames.last()?.tick;
            return Some(Clip {
                record: moment(last.saturating_sub(TAIL_TICKS), winner, character),
                frames,
            });
        }
        self.takes
            .iter()
            .rev()
            .find(|clip| clip.record.killer == winner)
            .cloned()
    }
    /// The play of the match so far.
    pub fn best(&self) -> Option<&Clip> {
        self.best.as_ref()
    }
    /// Close the clip that is still collecting its aftermath.
    pub fn finish(&mut self) {
        if let Some(clip) = self.open.take()
            && clip.len() > 1
        {
            if self
                .best
                .as_ref()
                .is_none_or(|best| spectacle(&clip.record) > spectacle(&best.record))
            {
                self.best = Some(clip.clone());
            }
            if self.clips.len() == KEEP_CLIPS {
                self.clips.pop_front();
            }
            self.clips.push_back(clip);
        }
    }
}

/// A cake moment as a clip record: the rider is both ends, so the replay holds them.
fn moment(tick: u32, rider: u64, character: u8) -> KillRecord {
    KillRecord {
        seq: 0,
        tick,
        killer: rider,
        victim: rider,
        killer_rider: character,
        victim_rider: character,
        weapon: Weapon::Peck,
        flags: 0,
        speed: 0,
        distance: 0,
    }
}

/// Riders by cake points, then frags, then id.
fn cake_ranked(standings: &[ScoreEntry], cake: &CakeView) -> Vec<ScoreEntry> {
    let mut rows = standings.to_vec();
    rows.sort_by_key(|row| {
        (
            std::cmp::Reverse(cake.held_by(row.id)),
            std::cmp::Reverse(row.frags),
            row.id,
        )
    });
    rows
}

/// The banner for a cake match: the winner and their points, or a draw.
fn cake_banner(end: &End, cake: &CakeView) -> (String, String) {
    let rows = cake_ranked(end.standings, cake);
    let points = |n: u32| {
        if n == 1 {
            "1 point".to_owned()
        } else {
            format!("{n} points")
        }
    };
    match rows.as_slice() {
        [first, second, ..] if cake.held_by(first.id) == cake.held_by(second.id) => (
            format!("Dead heat on {}", points(cake.points(first.id))),
            String::new(),
        ),
        [first, ..] => (
            if first.id == end.own {
                "You take the cake".to_owned()
            } else {
                format!("{} takes the cake", (end.name)(first.id, first.rider))
            },
            points(cake.points(first.id)),
        ),
        [] => ("Match complete".to_owned(), String::new()),
    }
}

/// An open patch of ground to stage the riders on, and the way the camera should face it from.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub pos: Vec3,
    /// Bearing, from the site, of the widest clear run: where the camera starts.
    pub azimuth: f32,
}

fn floor(map: ArenaId, at: Vec3) -> Option<f32> {
    let top = at.y + 2.5;
    map.trace(at.with_y(top), Vec3::NEG_Y * 6., 0., 0.)
        .map(|(t, _)| top - 6. * t)
}

impl Site {
    /// The flattest, clearest spawn point on the map, faced so the podium
    /// camera's whole swing has open sky above it and a clear view of
    /// every rider's head: no roof over the shot, no wall across it.
    pub fn find(map: ArenaId) -> Self {
        // Every spawn's ground: how open and flat it is.
        let mut spots: Vec<(f32, Vec3, [f32; 16])> = (1..=16)
            .flat_map(|id| (0..2).map(move |life| Rider::spawn_for(map, id, life).pos))
            .map(|pos| {
                let reach: [f32; 16] = std::array::from_fn(|k| {
                    let a = k as f32 * std::f32::consts::TAU / 16.;
                    let direction = Vec3::new(a.sin(), 0., a.cos()) * 12.;
                    map.trace(pos + Vec3::Y * 0.015, direction, RADIUS, HEIGHT)
                        .map_or(12., |(t, _)| 12. * t)
                });
                let worst = reach.iter().copied().fold(f32::MAX, f32::min);
                let mean = reach.iter().sum::<f32>() / 16.;
                let mut slope = 0.0_f32;
                for k in 0..8 {
                    let a = k as f32 * std::f32::consts::TAU / 8.;
                    let probe = pos + Vec3::new(a.sin(), 0., a.cos()) * 2.6;
                    slope = slope.max(floor(map, probe).map_or(9., |y| (y - pos.y).abs()));
                }
                (mean + worst - slope * 10., pos, reach)
            })
            .collect();
        // Then the view from each way of facing the best of them, the
        // best ground first, until even a perfect view couldn't catch up.
        spots.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut best: Option<(f32, Self)> = None;
        for (ground, pos, reach) in spots {
            if best.is_some_and(|(top, _)| ground + VIEW_WORTH <= top) {
                break;
            }
            for k in 0..16 {
                let wide = reach[k] + 0.5 * (reach[(k + 1) % 16] + reach[(k + 15) % 16]);
                let site = Self {
                    pos,
                    azimuth: k as f32 * std::f32::consts::TAU / 16.,
                };
                let view = site.view(map);
                let score =
                    ground + 0.25 * wide + 40. * view.sky + 40. * view.sight + 30. * view.backdrop;
                if best.is_none_or(|(top, _)| score > top) {
                    best = Some((score, site));
                }
            }
        }
        best.map_or(
            Self {
                pos: Vec3::ZERO,
                azimuth: 0.,
            },
            |(_, site)| site,
        )
    }
    /// How open the podium shot is from here: the share of the slots and
    /// sampled camera eyes with 20 m of open sky over them, the share of
    /// eyes that see every rider's head with nothing pulling the camera
    /// in, and how far the top of the picture sees past the riders.
    fn view(self, map: ArenaId) -> View {
        let slots = self.slots(map);
        let open_sky = |at: Vec3, radius: f32, height: f32| {
            map.trace(at, Vec3::Y * 20., radius, height).is_none()
                && blocked(map, at, Vec3::Y * 20.).is_none()
        };
        let slots_open = slots
            .iter()
            .filter(|(at, _)| open_sky(*at + Vec3::Y * 0.015, RADIUS, HEIGHT))
            .count();
        let focus = podium_focus(&slots);
        let heads = slots.map(|(at, _)| at + Vec3::Y * 1.25);
        let eyes = podium_eyes(self.azimuth, focus);
        let (mut sky, mut sight, mut backdrop) = (0, 0, 0.);
        for &eye in &eyes {
            if blocked(map, eye, Vec3::Y * 20.).is_none() {
                sky += 1;
            }
            // The top of the picture: how far the eye sees past the riders
            // there, so a gantry or an arch close behind them doesn't fill it.
            let ahead = (focus - eye).with_y(0.).normalize_or_zero();
            let across = Vec3::new(ahead.z, 0., -ahead.x);
            for (up, side) in [
                (0.04, -0.2),
                (0.04, 0.),
                (0.04, 0.2),
                (0.14, -0.2),
                (0.14, 0.),
                (0.14, 0.2),
            ] {
                let ray = (ahead + across * side + Vec3::Y * up).normalize() * BACKDROP_REACH;
                backdrop += blocked(map, eye, ray).unwrap_or(1.) / 6.;
            }
            let arm = map.trace(focus, eye - focus, 0.14, 0.28).is_none();
            if arm
                && heads
                    .iter()
                    .all(|&head| blocked(map, eye, head - eye).is_none())
            {
                sight += 1;
            }
        }
        let share = |n: usize, of: usize| n as f32 / of as f32;
        View {
            sky: 0.5 * share(slots_open, slots.len()) + 0.5 * share(sky, eyes.len()),
            sight: share(sight, eyes.len()),
            backdrop: backdrop / eyes.len() as f32,
        }
    }
    /// Podium slots: the winner in front, the others a little behind on either side, close
    /// enough that all three fit the gap between the results panel and the standings. They
    /// face the middle of the camera's swing, a quarter turn off so the shot reads in
    /// three-quarter view.
    fn slots(self, map: ArenaId) -> [(Vec3, i16); PODIUM] {
        let toward = Vec3::new(self.azimuth.sin(), 0., self.azimuth.cos());
        let side = Vec3::new(toward.z, 0., -toward.x);
        let yaw = ((self.azimuth + SWING_CENTRE + 0.35) * 10430.378) as i32 as i16;
        let place = |across: f32, back: f32| {
            let flat = self.pos + side * across - toward * back;
            let y = floor(map, flat.with_y(self.pos.y)).unwrap_or(self.pos.y);
            (flat.with_y(y + 0.01), yaw)
        };
        [place(0., 0.), place(-1.6, 1.0), place(1.6, 1.0)]
    }
}

/// Where along `ray` from `from` (0 to 1) the first thing stands in the
/// way: the arena's solids, or a tree's crown, which the arena drawing
/// spreads over each trunk but nothing collides with.
fn blocked(map: ArenaId, from: Vec3, ray: Vec3) -> Option<f32> {
    let solid = map.trace(from, ray, 0., 0.).map(|(t, _)| t);
    map.hulls()
        .iter()
        .filter(|h| h.name.starts_with("Tree_trunk"))
        .filter_map(|h| crown_entry(from, ray, (h.min + h.max) * 0.5))
        .chain(solid)
        .reduce(f32::min)
}

/// A thorn tree's crown, as `stadium` draws one over a trunk centred at
/// `trunk`: within this reach of the trunk, between these heights.
const CROWN_REACH: f32 = 6.;
const CROWN_LOW: f32 = 4.;
const CROWN_HIGH: f32 = 10.5;

/// Where `ray` from `from` enters the crown over `trunk`, if it does.
fn crown_entry(from: Vec3, ray: Vec3, trunk: Vec3) -> Option<f32> {
    let (fx, fz) = (from.x - trunk.x, from.z - trunk.z);
    let a = ray.x * ray.x + ray.z * ray.z;
    let c = fx * fx + fz * fz - CROWN_REACH * CROWN_REACH;
    let (mut t0, mut t1) = if a < 1e-6 {
        if c > 0. {
            return None;
        }
        (0., 1.)
    } else {
        let b = 2. * (fx * ray.x + fz * ray.z);
        let disc = b * b - 4. * a * c;
        if disc < 0. {
            return None;
        }
        let root = disc.sqrt();
        ((-b - root) / (2. * a), (-b + root) / (2. * a))
    };
    t0 = t0.max(0.);
    t1 = t1.min(1.);
    if ray.y.abs() < 1e-6 {
        if !(CROWN_LOW..=CROWN_HIGH).contains(&from.y) {
            return None;
        }
    } else {
        let at = |y: f32| (y - from.y) / ray.y;
        let (a, b) = (at(CROWN_LOW), at(CROWN_HIGH));
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
    }
    (t0 <= t1).then_some(t0)
}

/// How open a site's podium shot is, each share 0 to 1.
#[derive(Clone, Copy, Debug)]
struct View {
    sky: f32,
    sight: f32,
    backdrop: f32,
}

/// How far past the riders the top of the podium shot should look.
const BACKDROP_REACH: f32 = 60.;
/// The most a site's facing and view add to its ground's score.
const VIEW_WORTH: f32 = 0.25 * 24. + 40. + 40. + 30.;

/// The podium camera's swing about the site's azimuth: it sways about
/// `SWING_CENTRE`, `SWING_REACH` either way. Off-centre, the rider on the
/// standings card's side of the picture stands farther back and nearer
/// the middle, clear of the card.
const SWING_CENTRE: f32 = 0.3;
const SWING_REACH: f32 = 0.25;
/// The podium camera's distance as it eases in, and settled.
const ORBIT_FAR: f32 = 17.;
const ORBIT_NEAR: f32 = 12.5;
/// Check the approach inside the settled orbit as well.
const INNER_PROBE: f32 = ORBIT_NEAR * 0.8;

/// Where the podium camera looks: over the middle of the riders' feet,
/// as [`scene`]'s podium camera finds it.
fn podium_focus(slots: &[(Vec3, i16); PODIUM]) -> Vec3 {
    slots.iter().fold(Vec3::ZERO, |sum, (at, _)| sum + *at) / PODIUM as f32 + Vec3::Y * 1.25
}

/// The podium camera's eye at `angle` and `radius` around `focus`.
fn podium_eye(focus: Vec3, angle: f32, radius: f32) -> Vec3 {
    focus
        + Vec3::new(
            angle.sin() * radius,
            0.9 + radius * 0.09,
            angle.cos() * radius,
        )
}

/// Eyes along the podium camera's path: both ends and the middle of its
/// swing, from its far start, where it settles and just inside.
fn podium_eyes(azimuth: f32, focus: Vec3) -> Vec<Vec3> {
    let mut eyes = Vec::new();
    for swing in [-SWING_REACH, 0., SWING_REACH] {
        let angle = azimuth + SWING_CENTRE + swing;
        for radius in [ORBIT_NEAR, ORBIT_FAR, INNER_PROBE] {
            eyes.push(podium_eye(focus, angle, radius));
        }
    }
    eyes
}

/// A rider standing on the podium.
#[derive(Clone, Copy)]
pub struct Stand {
    pub id: u64,
    pub livery: u64,
    pub score: i16,
}

/// A frame with the riders in `stands` idling on the site and nothing else going on.
pub fn staged(base: &Snapshot, site: Site, stands: &[Stand]) -> Snapshot {
    let mut frame = base.clone();
    let map = base.arena.map;
    frame.arena.objects.clear();
    frame.others.clear();
    let slots = site.slots(map);
    for (stand, (pos, yaw)) in stands.iter().zip(slots) {
        frame.others.push(Remote {
            livery: stand.livery,
            mounted: true,
            weapon: Weapon::Peck,
            held: Weapon::Peck,
            hurt_age: u8::MAX,
            hurt_side: 0,
            pitch: 0,
            charge: 0,
            id: stand.id,
            xyz: pack(pos),
            yaw,
            speed: 0,
            hp: 100,
            score: stand.score,
            run: 0,
            motion: RideMotion::new(false, true, false),
            last_shot: 0,
            end: pack(pos),
            heading: 0,
        });
    }
    if let (Some(lead), Some((pos, yaw))) = (stands.first(), slots.first()) {
        let mut own = frame.own;
        own.pos = *pos;
        own.vel = Vec3::ZERO;
        own.yaw = *yaw;
        own.pitch = 0;
        own.hp = 100;
        own.dead = 0;
        own.shot = 0;
        own.hurt_tick = 0;
        own.grounded = true;
        own.crouched = false;
        own.livery = lead.livery;
        own.kit.foot_ticks = 0;
        own.kit.charge = 0;
        frame.own = own;
        frame.id = lead.id;
    }
    frame
}

/// What the screen shows during the finale.
pub struct Shot {
    pub frame: Snapshot,
    pub camera: Camera,
    /// The scene clock: replay time during the beat.
    pub clock: f32,
    /// How far the picture slides toward the open part of the results screen, 0 to 1.
    pub shift: f32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Idle,
    /// The slow-motion replay of the deciding frag.
    Beat,
    /// The podium, with the results panel arriving.
    Podium,
}

/// Everything the menu needs to draw the finale.
#[derive(Clone)]
pub struct Overlay {
    /// 1 when the results panel is fully in, 0 when it is out of sight.
    pub slide: f32,
    pub beat: bool,
    /// Title, subtitle and opacity.
    pub banner: Option<(String, String, f32)>,
}

impl Default for Overlay {
    fn default() -> Self {
        Self {
            slide: 1.,
            beat: false,
            banner: None,
        }
    }
}

struct Beat {
    clip: Clip,
    /// The rider the replay camera rides with.
    subject: u64,
    speed: f32,
    start: f32,
    end: f32,
    length: f32,
    /// A fixed wide shot, for Reduced camera motion.
    wide: Option<Camera>,
}

struct Podium {
    frame: Snapshot,
    site: Site,
    tick: u32,
}

pub struct End<'a> {
    pub standings: &'a [ScoreEntry],
    pub latest: Option<&'a Snapshot>,
    pub own: u64,
    pub heat: bool,
    pub reduced: bool,
    /// Readable names for the riders in `standings`.
    pub name: &'a dyn Fn(u64, u8) -> String,
}

/// The title and subtitle of the banner.
pub fn banner_text(end: &End, clip: Option<&Clip>) -> (String, String) {
    let unit = if end.heat { "Cup heat" } else { "match" };
    let twists = end.latest.map(|s| s.twists).unwrap_or_default();
    let (one, many) = if twists.furthest_run() {
        ("1 m", " m")
    } else if twists.nobody_dies() {
        ("1 knock-off", " knock-offs")
    } else {
        ("1 frag", " frags")
    };
    let frags = |n: i16| {
        if n == 1 {
            one.to_owned()
        } else {
            format!("{n}{many}")
        }
    };
    let (title, mut subtitle) = if let Some(side) = winning_side(end.standings) {
        let (mint, copper) = team_totals(end.standings.iter().copied());
        (
            format!("{} wins", side.name()),
            format!("Mint {mint} – {copper} Copper"),
        )
    } else if end.standings.iter().any(|row| row.team().is_some()) {
        let (mint, _) = team_totals(end.standings.iter().copied());
        (format!("Teams level on {mint}"), String::new())
    } else {
        let rows = ranked(end.standings, None);
        match rows.as_slice() {
            [first, second, ..] if first.frags == second.frags => (
                format!("Dead heat on {}", frags(first.frags)),
                String::new(),
            ),
            [first, ..] => (
                if first.id == end.own {
                    format!("You take the {unit}")
                } else {
                    format!("{} takes the {unit}", (end.name)(first.id, first.rider))
                },
                frags(first.frags),
            ),
            [] => (format!("{unit} complete"), String::new()),
        }
    };
    if let Some(clip) = clip {
        let record = clip.record;
        subtitle = if twists.nobody_dies() && !end.heat {
            format!("Play of the match  ·  {}", play_words(&record, end.name))
        } else {
            format!(
                "Final frag  ·  {} on {}",
                (end.name)(record.killer, record.killer_rider),
                (end.name)(record.victim, record.victim_rider)
            )
        };
    }
    (title, subtitle)
}

#[derive(Default)]
pub struct Finale {
    pub recorder: Recorder,
    stage: Stage,
    clock: f32,
    beat: Option<Beat>,
    podium: Option<Podium>,
    banner: Option<(String, String)>,
    reduced: bool,
    changed: bool,
    queued_skip: bool,
    sites: [Option<Site>; ArenaId::COUNT],
    lounge: Option<Snapshot>,
}

impl Finale {
    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn in_beat(&self) -> bool {
        self.stage == Stage::Beat
    }
    /// Whether the picture or the panel is still moving.
    pub fn animating(&self, living: bool) -> bool {
        match self.stage {
            Stage::Idle => false,
            Stage::Beat => true,
            Stage::Podium => living || self.clock < SETTLE,
        }
    }
    /// True once after the shot changes, so the scene can forget its motion history.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }
    pub fn clear(&mut self) {
        self.stage = Stage::Idle;
        self.beat = None;
        self.podium = None;
        self.banner = None;
        self.clock = 0.;
    }
    fn site(&mut self, map: ArenaId) -> Site {
        *self.sites[map as usize].get_or_insert_with(|| Site::find(map))
    }
    /// Start the finale. Returns the stage it begins in, `Idle` if there is nothing to show.
    pub fn begin(&mut self, end: &End) -> Stage {
        self.recorder.finish();
        self.clear();
        self.queued_skip = false;
        self.reduced = end.reduced;
        let Some(latest) = end.latest else {
            return Stage::Idle;
        };
        // King of the Cake ranks the podium by cake points and replays the winning moment.
        let cake = latest.cake.as_ref().filter(|_| !end.heat);
        let podium_rows = match cake {
            Some(cake) => {
                let mut rows = cake_ranked(end.standings, cake);
                rows.truncate(PODIUM);
                rows
            }
            None => podium_riders(end.standings),
        };
        let stands: Vec<_> = podium_rows
            .into_iter()
            .map(|row| Stand {
                id: row.id,
                score: match cake {
                    Some(cake) => cake.points(row.id).min(i16::MAX as u32) as i16,
                    None => row.frags,
                },
                // The recorder holds the full field in a local match; a client's snapshot leaves
                // out riders it cannot see. Failing both, dress the rider as their character.
                livery: if row.id == latest.id {
                    latest.own.livery
                } else {
                    self.recorder
                        .livery(row.id)
                        .or_else(|| {
                            latest
                                .others
                                .iter()
                                .find(|r| r.id == row.id)
                                .map(|r| r.livery)
                        })
                        .unwrap_or_else(|| {
                            peck_session::Appearance {
                                rider: usize::from(row.rider),
                                ..Default::default()
                            }
                            .pack()
                        })
                },
            })
            .collect();
        if stands.is_empty() {
            return Stage::Idle;
        }
        let site = self.site(latest.arena.map);
        let mut frame = staged(latest, site, &stands);
        if let Some(cake) = cake {
            // The winner holds the cake on the top step.
            frame.cake = Some(CakeView {
                carrier: Some(stands[0].id),
                pos: site.slots(latest.arena.map)[0].0,
                on_spawn: false,
                reset_in: 0,
                immune: None,
                events: Vec::new(),
                ..cake.clone()
            });
        }
        self.podium = Some(Podium {
            frame,
            site,
            tick: latest.tick,
        });
        let (clip, subject) = match cake {
            Some(cake) => {
                let winner = stands[0].id;
                let character = end
                    .standings
                    .iter()
                    .find(|row| row.id == winner)
                    .map_or(0, |row| row.rider);
                let clip = self.recorder.cake_moment(latest, winner, character);
                let mut banner = cake_banner(end, cake);
                if let Some(clip) = &clip {
                    let at = clip.record.tick;
                    banner.1 = if latest.cake.as_ref().and_then(|c| c.carrier) == Some(winner) {
                        format!("{}  ·  the final seconds", banner.1)
                    } else {
                        let ago = latest.tick.saturating_sub(at) / HZ;
                        format!("{}  ·  their last take, {ago} s from the end", banner.1)
                    };
                }
                self.banner = Some(banner);
                (clip, Some(winner))
            }
            None => {
                // Under Nobody dies the replay is the play of the match, the
                // best knock-off anyone made; otherwise the winner's last frag.
                let play = latest.twists.nobody_dies() && !end.heat;
                let clip = if play {
                    self.recorder.best().cloned()
                } else {
                    self.recorder
                        .clips()
                        .rev()
                        .find(|clip| on_winning_side(clip.record.killer, end.standings))
                        .cloned()
                };
                self.banner = Some(banner_text(end, clip.as_ref()));
                let subject = if play {
                    clip.as_ref().map(|c| c.record.killer)
                } else {
                    camera_target(clip.as_ref().map(|c| &c.record), end.standings)
                };
                (clip, subject)
            }
        };
        self.changed = true;
        self.stage = Stage::Podium;
        if let Some(clip) = clip
            && let Some(subject) = subject
            && let Some(beat) = self.plan_beat(clip, subject)
        {
            self.beat = Some(beat);
            self.stage = Stage::Beat;
        }
        self.stage
    }
    fn plan_beat(&self, clip: Clip, subject: u64) -> Option<Beat> {
        let frag = clip.record.tick as f32;
        let (lead, tail, speed) = if self.reduced {
            (REDUCED_LEAD, REDUCED_TAIL, 1.)
        } else {
            (LEAD_TICKS, TAIL_TICKS, SLOW_MOTION)
        };
        let start = (frag - lead as f32).max(clip.first_tick() as f32);
        let end = (frag + tail as f32).min(clip.last_tick() as f32);
        if end - start < 6. || !clip.features(subject) {
            return None;
        }
        let wide = self.reduced.then(|| {
            let at = clip.at(frag)?;
            let killer = clip.position(frag, subject)?;
            let focus = clip
                .position(frag, clip.record.victim)
                .map_or(killer, |victim| killer.midpoint(victim));
            let line = (focus - killer)
                .with_y(0.)
                .try_normalize()
                .unwrap_or(Vec3::X);
            let offset = Vec3::new(line.z, 0., -line.x) * 15. + Vec3::Y * 7.;
            Some(scene::vantage(&at, focus + Vec3::Y * 1.2, offset, 58.))
        });
        Some(Beat {
            subject,
            speed,
            length: (end - start) / (speed * 60.) + BEAT_HOLD,
            start,
            end,
            wide: wide.flatten(),
            clip,
        })
    }
    pub fn skip(&mut self) {
        if self.stage == Stage::Beat {
            self.to_podium();
        }
    }
    /// Skip once the frame being built has been drawn, so the key press that asked for it
    /// cannot also confirm a button on the results panel that appears.
    pub fn queue_skip(&mut self) {
        self.queued_skip = self.stage == Stage::Beat;
    }
    pub fn apply_queued_skip(&mut self) {
        if std::mem::take(&mut self.queued_skip) {
            self.skip();
        }
    }
    fn to_podium(&mut self) {
        self.beat = None;
        self.stage = Stage::Podium;
        self.clock = 0.;
        self.changed = true;
    }
    pub fn advance(&mut self, dt: f32) {
        if self.stage == Stage::Idle {
            return;
        }
        self.clock += dt;
        if self.stage == Stage::Beat
            && let Some(beat) = &self.beat
            && self.clock >= beat.length
        {
            self.to_podium();
        }
    }
    fn slide(&self) -> f32 {
        match self.stage {
            Stage::Beat => 0.,
            Stage::Podium if !self.reduced => ease_out((self.clock - SLIDE_AT) / SLIDE_FOR),
            _ => 1.,
        }
    }
    pub fn overlay(&self) -> Overlay {
        let banner = self.banner.as_ref().and_then(|(title, subtitle)| {
            let alpha = match self.stage {
                Stage::Idle => 0.,
                Stage::Beat => (self.clock / BANNER_IN).clamp(0., 1.),
                Stage::Podium => 1. - ((self.clock - BANNER_HOLD) / BANNER_FADE).clamp(0., 1.),
            };
            (alpha > 0.).then(|| (title.clone(), subtitle.clone(), alpha))
        });
        Overlay {
            slide: self.slide(),
            beat: self.stage == Stage::Beat,
            banner,
        }
    }
    /// The scene to draw. `living` lets the podium keep moving after it has settled.
    pub fn shot(&self, living: bool) -> Option<Shot> {
        match self.stage {
            Stage::Idle => None,
            Stage::Beat => {
                let beat = self.beat.as_ref()?;
                let tick = (beat.start + self.clock * 60. * beat.speed).min(beat.end);
                let mut frame = beat.clip.at(tick)?;
                let id = beat.subject;
                let remote = *frame.others.iter().find(|r| r.id == id)?;
                let velocity = match (
                    beat.clip.position(tick - 5., id),
                    beat.clip.position(tick + 5., id),
                ) {
                    (Some(before), Some(after)) => (after - before) * (60. / 10.),
                    _ => Vec3::ZERO,
                };
                rider_view(&mut frame, &remote, velocity);
                Some(Shot {
                    frame,
                    camera: beat.wide.unwrap_or(Camera::Chase),
                    clock: tick / 60.,
                    shift: 0.,
                })
            }
            Stage::Podium => {
                let podium = self.podium.as_ref()?;
                let c = if living {
                    self.clock
                } else {
                    self.clock.min(SETTLE)
                };
                Some(orbit(
                    podium.frame.clone(),
                    podium.site,
                    podium.tick,
                    c,
                    self.reduced,
                    self.slide(),
                    1.,
                ))
            }
        }
    }
    /// Home has a fixed spot on the straight, so it can skip the podium site search.
    pub fn lounge(&mut self, livery: u64, clock: f32, reduced: bool) -> Option<Shot> {
        if self.lounge.is_none() {
            let mut demo = peck_session::Exhibition::new();
            demo.step().ok()?;
            self.lounge = Some(scene::stage_home(demo.frame()?));
        }
        // Cache the grounded pose. A new garage choice only changes its livery.
        let mut frame = self.lounge.clone()?;
        frame.own.livery = livery;
        frame.others.first_mut()?.livery = livery;
        if !reduced {
            frame.tick += (clock * 60.) as u32;
        }
        Some(Shot {
            camera: Camera::Home,
            clock: frame.tick as f32 / 60.,
            frame,
            shift: 1.,
        })
    }

    /// Hold the same instant and viewpoint while comparing graphics settings.
    pub fn quality_preview(&mut self, livery: u64) -> Option<Shot> {
        let mut shot = self.lounge(livery, 0., true)?;
        shot.camera = Camera::Quality;
        Some(shot)
    }
}

/// The podium camera at `clock` seconds: a slow swing around the riders, easing in from afar.
pub(crate) fn orbit(
    mut frame: Snapshot,
    site: Site,
    tick: u32,
    clock: f32,
    reduced: bool,
    shift: f32,
    zoom: f32,
) -> Shot {
    let (swing, radius) = if reduced {
        (SWING_CENTRE, ORBIT_NEAR * zoom)
    } else {
        (
            SWING_CENTRE + SWING_REACH * (clock * 0.22).cos(),
            (ORBIT_FAR - (ORBIT_FAR - ORBIT_NEAR) * ease_out(clock / 3.)) * zoom,
        )
    };
    frame.tick = tick + (clock * 60.) as u32;
    Shot {
        camera: Camera::Podium {
            angle: site.azimuth + swing,
            radius,
        },
        clock: frame.tick as f32 / 60.,
        frame,
        shift,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Exhibition, kill_flags};

    #[test]
    fn quality_comparison_holds_the_pose_when_the_rider_changes() {
        let mut finale = Finale::default();
        let first = finale.quality_preview(1).unwrap();
        let moving = finale.lounge(2, 15., false).unwrap();
        let second = finale.quality_preview(3).unwrap();
        assert!(moving.clock > first.clock);
        assert_eq!(first.clock, second.clock);
        assert_eq!(first.frame.own.pos, second.frame.own.pos);
        assert_eq!(first.frame.own.livery, 1);
        assert_eq!(second.frame.own.livery, 3);
        assert_eq!(second.frame.others[0].livery, 3);
        assert!(matches!(
            (first.camera, second.camera),
            (Camera::Quality, Camera::Quality)
        ));
    }

    fn row(id: u64, frags: i16, team: Option<Team>) -> ScoreEntry {
        ScoreEntry {
            id,
            frags,
            rider: (id % 8) as u8,
            team: Team::byte(team),
        }
    }
    fn record(seq: u32, tick: u32, killer: u64, victim: u64) -> KillRecord {
        KillRecord {
            seq,
            tick,
            killer,
            victim,
            killer_rider: 0,
            victim_rider: 1,
            weapon: Weapon::Peck,
            flags: 0,
            speed: 0,
            distance: 0,
        }
    }
    fn name(id: u64, _: u8) -> String {
        format!("Rider {id}")
    }
    fn frames(count: u32) -> Vec<Snapshot> {
        let mut demo = Exhibition::new();
        (0..count)
            .map(|_| {
                demo.step().unwrap();
                demo.frame().unwrap()
            })
            .collect()
    }
    fn recorded(first: u32, last: u32, frag: Option<(u32, u64)>) -> (Recorder, Vec<Snapshot>) {
        let all = frames(last + 1);
        let victim = all[0].others.iter().find(|r| r.id != all[0].id).unwrap().id;
        let mut recorder = Recorder::default();
        let mut kills = Vec::new();
        for frame in &all[first as usize..] {
            if let Some((tick, killer)) = frag
                && frame.tick == tick
            {
                kills.push(record(0, tick, killer, victim));
            }
            recorder.observe(Some(frame), &kills);
        }
        (recorder, all)
    }

    #[test]
    fn the_camera_follows_the_deciding_killer_then_the_leader() {
        let table = [row(1, 9, None), row(2, 25, None), row(3, 12, None)];
        let frag = record(7, 900, 3, 1);
        assert_eq!(camera_target(Some(&frag), &table), Some(3));
        assert_eq!(camera_target(None, &table), Some(2));
        assert_eq!(camera_target(None, &[]), None);
        // Level on frags, the lower id leads, as the authority breaks ties.
        let level = [row(5, 10, None), row(4, 10, None)];
        assert_eq!(camera_target(None, &level), Some(4));
    }

    #[test]
    fn in_team_frag_the_winning_teams_top_rider_leads_the_podium() {
        let table = [
            row(1, 14, Some(Team::Copper)),
            row(2, 9, Some(Team::Mint)),
            row(3, 8, Some(Team::Mint)),
            row(4, 7, Some(Team::Copper)),
            row(5, 6, Some(Team::Mint)),
            row(6, 2, Some(Team::Copper)),
        ];
        // Mint 23 against Copper 23 is level, so make Mint ahead.
        assert_eq!(winning_side(&table), None);
        let ahead = [
            row(2, 9, Some(Team::Mint)),
            row(3, 8, Some(Team::Mint)),
            row(1, 14, Some(Team::Copper)),
            row(4, 3, Some(Team::Copper)),
            row(5, 6, Some(Team::Mint)),
            row(6, 1, Some(Team::Copper)),
        ];
        assert_eq!(winning_side(&ahead), Some(Team::Mint));
        // Copper's rider 1 has the most frags, but the winning side is Mint.
        assert_eq!(camera_target(None, &ahead), Some(2));
        let ids: Vec<_> = podium_riders(&ahead).iter().map(|r| r.id).collect();
        assert_eq!(ids, [2, 3, 5]);
        // A deciding killer on the winning side comes first.
        let frag = record(1, 100, 5, 1);
        assert_eq!(camera_target(Some(&frag), &ahead), Some(5));
        assert!(on_winning_side(5, &ahead) && !on_winning_side(1, &ahead));
    }

    #[test]
    fn a_frag_makes_a_clip_with_its_run_up_and_aftermath() {
        let (recorder, _) = recorded(0, 300, Some((200, 1001)));
        let clip = recorder.clips.back().cloned();
        let clip = clip.expect("the frag opened a clip and the aftermath closed it");
        assert_eq!(clip.record.tick, 200);
        assert_eq!(clip.first_tick(), 200 - LEAD_TICKS);
        assert_eq!(clip.last_tick(), 200 + TAIL_TICKS);
        // A frame between two snapshots moves the riders part of the way.
        let mid = clip.at(200.5).unwrap();
        let a = clip.at(200.).unwrap();
        let b = clip.at(201.).unwrap();
        let id = mid
            .others
            .iter()
            .find(|r| r.speed > 0)
            .map(|r| r.id)
            .unwrap();
        let at = |s: &Snapshot| s.others.iter().find(|r| r.id == id).unwrap().position();
        assert!(at(&mid).distance(at(&a)) <= at(&b).distance(at(&a)) + 0.01);
    }

    #[test]
    fn the_play_of_the_match_is_the_most_spectacular_knock_off() {
        use peck_session::kill_flags::{AIRBORNE, JOUST, TRAP};
        let all = frames(700);
        let victim = all[0].others.iter().find(|r| r.id != all[0].id).unwrap().id;
        let mut recorder = Recorder::default();
        let mut kills = Vec::new();
        let plays = [(100, AIRBORNE, 30), (300, JOUST, 180), (500, TRAP, 0)];
        for frame in &all {
            for (seq, &(tick, flags, speed)) in plays.iter().enumerate() {
                if frame.tick == tick {
                    let mut r = record(seq as u32, tick, 1001, victim);
                    (r.flags, r.speed) = (flags, speed);
                    kills.push(r);
                }
            }
            recorder.observe(Some(frame), &kills);
        }
        let best = recorder.best().unwrap();
        assert_eq!(
            best.record.tick, 300,
            "the joust beats the later bunting catch"
        );
        assert!(play_words(&best.record, &name).contains("jousts"));
        let mut slow = record(0, 0, 1, 2);
        slow.distance = 450;
        assert!(
            spectacle(&slow) > spectacle(&record(0, 0, 1, 2)),
            "a long shot counts"
        );
    }

    #[test]
    fn a_match_that_ends_inside_the_aftermath_still_keeps_its_clip() {
        let (mut recorder, _) = recorded(0, 210, Some((200, 1001)));
        assert!(recorder.clips().next().is_none());
        recorder.finish();
        assert_eq!(recorder.clips().count(), 1);
    }

    fn end<'a>(standings: &'a [ScoreEntry], latest: &'a Snapshot, reduced: bool) -> End<'a> {
        End {
            standings,
            latest: Some(latest),
            own: 1001,
            heat: false,
            reduced,
            name: &name,
        }
    }

    #[test]
    fn the_beat_follows_the_killer_and_skipping_ends_it() {
        let (recorder, all) = recorded(0, 300, Some((200, 1002)));
        let table = [row(1002, 25, None), row(1001, 4, None), row(1003, 3, None)];
        let mut finale = Finale {
            recorder,
            ..Default::default()
        };
        let stage = finale.begin(&end(&table, &all[300], false));
        assert_eq!(stage, Stage::Beat);
        assert!(finale.in_beat() && finale.overlay().beat);
        assert_eq!(finale.overlay().slide, 0.);
        let shot = finale.shot(true).unwrap();
        assert_eq!(shot.frame.id, 1002);
        assert!(matches!(shot.camera, Camera::Chase));
        // The replay is slow: a second of screen time covers half a second of play.
        finale.advance(1.);
        let later = finale.shot(true).unwrap();
        let moved = later.frame.tick - shot.frame.tick;
        assert!((28..=32).contains(&moved), "{moved}");
        finale.skip();
        assert_eq!(finale.stage(), Stage::Podium);
        assert!(!finale.overlay().beat);
        // Skipping outside the beat changes nothing.
        finale.skip();
        assert_eq!(finale.stage(), Stage::Podium);
    }

    #[test]
    fn the_beat_ends_by_itself_and_the_panel_slides_in_afterwards() {
        let (recorder, all) = recorded(0, 300, Some((200, 1002)));
        let table = [row(1002, 25, None), row(1001, 4, None)];
        let mut finale = Finale {
            recorder,
            ..Default::default()
        };
        finale.begin(&end(&table, &all[300], false));
        for _ in 0..600 {
            finale.advance(1. / 60.);
            if !finale.in_beat() {
                break;
            }
        }
        assert_eq!(finale.stage(), Stage::Podium);
        assert!(finale.take_changed());
        assert_eq!(finale.overlay().slide, 0.);
        finale.advance(0.6);
        let halfway = finale.overlay().slide;
        assert!(halfway > 0. && halfway < 1.);
        finale.advance(1.5);
        assert_eq!(finale.overlay().slide, 1.);
        // The banner holds, then fades out.
        assert!(finale.overlay().banner.is_some());
        finale.advance(2.5);
        assert!(finale.overlay().banner.is_none());
    }

    #[test]
    fn reduced_camera_motion_takes_the_static_path() {
        let (recorder, all) = recorded(0, 300, Some((200, 1002)));
        let table = [row(1002, 25, None), row(1001, 4, None)];
        let mut calm = Finale {
            recorder,
            ..Default::default()
        };
        assert_eq!(calm.begin(&end(&table, &all[300], true)), Stage::Beat);
        let first = calm.shot(true).unwrap();
        assert!(matches!(first.camera, Camera::Vantage { .. }));
        let Camera::Vantage { eye, target, fov } = first.camera else {
            unreachable!()
        };
        calm.advance(0.5);
        let second = calm.shot(true).unwrap();
        let Camera::Vantage {
            eye: e,
            target: t,
            fov: f,
        } = second.camera
        else {
            panic!("the wide shot must not move");
        };
        assert!(eye.distance(e) < 1e-4 && target.distance(t) < 1e-4 && fov == f);
        // The replay runs at ordinary speed: half a second covers about thirty ticks.
        let moved = second.frame.tick - first.frame.tick;
        assert!((28..=32).contains(&moved), "{moved}");
        // The podium holds still and the panel is simply there.
        calm.skip();
        assert_eq!(calm.overlay().slide, 1.);
        let a = calm.shot(true).unwrap();
        calm.advance(3.);
        let b = calm.shot(true).unwrap();
        let (
            Camera::Podium {
                angle: x,
                radius: r,
            },
            Camera::Podium {
                angle: y,
                radius: s,
            },
        ) = (a.camera, b.camera)
        else {
            panic!("podium camera expected");
        };
        assert_eq!((x, r), (y, s));
    }

    #[test]
    fn without_a_frag_the_finale_goes_straight_to_the_podium() {
        let (recorder, all) = recorded(0, 120, None);
        let table = [row(1002, 25, None), row(1001, 4, None)];
        let mut finale = Finale {
            recorder,
            ..Default::default()
        };
        assert_eq!(finale.begin(&end(&table, &all[120], false)), Stage::Podium);
        assert_eq!(
            finale.begin(&End {
                latest: None,
                ..end(&table, &all[120], false)
            }),
            Stage::Idle
        );
    }

    #[test]
    fn a_still_backdrop_stops_moving_and_a_living_one_keeps_going() {
        let (recorder, all) = recorded(0, 120, None);
        let table = [row(1002, 25, None), row(1001, 4, None)];
        let mut finale = Finale {
            recorder,
            ..Default::default()
        };
        finale.begin(&end(&table, &all[120], false));
        finale.advance(SETTLE + 1.);
        assert!(!finale.animating(false) && finale.animating(true));
        let key = |shot: Shot| {
            let Camera::Podium { angle, radius } = shot.camera else {
                panic!()
            };
            (angle.to_bits(), radius.to_bits(), shot.frame.tick)
        };
        let still = key(finale.shot(false).unwrap());
        finale.advance(3.);
        assert_eq!(still, key(finale.shot(false).unwrap()));
        assert_ne!(key(finale.shot(true).unwrap()), still);
    }

    #[test]
    fn a_rider_the_client_cannot_see_is_held_where_it_was_last_seen() {
        let (recorder, _) = recorded(0, 300, Some((200, 1002)));
        let mut clip = recorder.clips().next().cloned().unwrap();
        let hidden = clip.record.killer;
        // The authority leaves out riders behind cover: drop the killer from the later frames.
        let last_seen = clip.first_tick() + 20;
        let mut held = None;
        for frame in &mut clip.frames {
            if frame.tick > last_seen {
                frame.others.retain(|r| r.id != hidden);
            } else if frame.tick == last_seen {
                held = frame.others.iter().find(|r| r.id == hidden).map(|r| r.xyz);
            }
        }
        assert!(clip.features(hidden));
        let frame = clip.at(clip.record.tick as f32).unwrap();
        let rider = frame.others.iter().find(|r| r.id == hidden).unwrap();
        assert_eq!(Some(rider.xyz), held);
        // A killer who never appears leaves nothing to follow.
        for frame in &mut clip.frames {
            frame.others.retain(|r| r.id != hidden);
        }
        assert!(!clip.features(hidden));
    }

    #[test]
    fn the_banner_names_the_winner_the_side_and_the_deciding_frag() {
        let (recorder, all) = recorded(0, 300, Some((200, 1002)));
        let clip = recorder.clips().next().cloned();
        let table = [row(1002, 25, None), row(1001, 4, None)];
        let mut stage = end(&table, &all[300], false);
        let (title, subtitle) = banner_text(&stage, clip.as_ref());
        assert_eq!(title, "Rider 1002 takes the match");
        assert!(subtitle.starts_with("Final frag"), "{subtitle}");
        stage.heat = true;
        assert_eq!(banner_text(&stage, None).0, "Rider 1002 takes the Cup heat");
        assert_eq!(banner_text(&stage, None).1, "25 frags");
        stage.own = 1002;
        assert_eq!(banner_text(&stage, None).0, "You take the Cup heat");
        let teams = [row(1, 9, Some(Team::Mint)), row(2, 3, Some(Team::Copper))];
        let stage = End {
            standings: &teams,
            ..stage
        };
        assert_eq!(
            banner_text(&stage, None),
            ("Mint wins".into(), "Mint 9 – 3 Copper".into())
        );
        let level = [row(1, 5, None), row(2, 5, None)];
        let stage = End {
            standings: &level,
            ..stage
        };
        assert_eq!(banner_text(&stage, None).0, "Dead heat on 5 frags");
        // A non-frag record never opens a clip.
        let mut unseat = record(3, 90, 1, 2);
        unseat.flags = kill_flags::UNSEAT;
        let mut recorder = Recorder::default();
        recorder.observe(Some(&all[100]), &[unseat]);
        recorder.finish();
        assert_eq!(recorder.clips().count(), 0);
    }

    #[test]
    fn every_arena_has_a_flat_open_podium_with_the_riders_on_the_ground() {
        let mut finale = Finale::default();
        for map in ArenaId::ALL {
            let site = finale.site(map);
            let mut demo = Exhibition::new();
            demo.step().unwrap();
            let mut base = demo.frame().unwrap();
            base.arena.map = map;
            let stands: Vec<_> = (0..3)
                .map(|i| Stand {
                    id: 1 + i,
                    livery: 0,
                    score: 0,
                })
                .collect();
            let frame = staged(&base, site, &stands);
            assert_eq!(frame.others.len(), 3);
            for rider in &frame.others {
                let at = rider.position();
                let ground = floor(map, at).expect("ground under the rider");
                assert!((ground - at.y).abs() < 0.2, "{map:?}: {at} over {ground}");
                // Clear air above and around the rider.
                assert!(
                    map.trace(at + Vec3::Y * 0.015, Vec3::Y * 2.6, RADIUS, HEIGHT)
                        .is_none(),
                    "{map:?} podium under cover at {at}"
                );
            }
            // Open sky over every rider: no roof over the shot.
            for rider in &frame.others {
                let at = rider.position();
                assert!(
                    blocked(map, at + Vec3::Y * 0.015, Vec3::Y * 20.).is_none(),
                    "{map:?} podium slot {at} has cover within 20 m overhead"
                );
            }
        }
    }

    /// The podium camera, all along its swing and its ease in, shoots
    /// from under open sky and sees every rider's head: The Coop's shot
    /// once came from under the pit shed's roof.
    #[test]
    fn the_podium_camera_sees_every_rider_under_open_sky_on_every_arena() {
        for map in ArenaId::ALL {
            let started = std::time::Instant::now();
            let site = Site::find(map);
            println!("{map:?}: podium site found in {:?}", started.elapsed());
            let mut demo = Exhibition::new();
            demo.step().unwrap();
            let mut base = demo.frame().unwrap();
            base.arena.map = map;
            let stands: Vec<_> = (0..3)
                .map(|i| Stand {
                    id: 1 + i,
                    livery: 0,
                    score: 0,
                })
                .collect();
            let frame = staged(&base, site, &stands);
            let heads: Vec<_> = frame
                .others
                .iter()
                .map(|r| r.position() + Vec3::Y * 1.25)
                .collect();
            // The eyes the shot itself takes as its clock runs, and in
            // reduced motion.
            let mut eyes = Vec::new();
            for reduced in [false, true] {
                for k in 0..=12 {
                    let shot = orbit(frame.clone(), site, 0, k as f32 * 2.5, reduced, 1., 1.);
                    let Camera::Podium { angle, radius } = shot.camera else {
                        panic!("podium camera expected");
                    };
                    let swing = angle - site.azimuth;
                    assert!(swing.abs() <= 0.55 + 1e-4, "{map:?} swing {swing}");
                    assert!((12.5..=17. + 1e-4).contains(&radius), "{radius}");
                    let (eye, _, _) = scene::podium_camera(&frame, angle, radius);
                    eyes.push(scene::graphics(eye));
                }
            }
            assert!(eyes.len() >= 8);
            let focus = frame
                .others
                .iter()
                .fold(Vec3::ZERO, |sum, r| sum + r.position())
                / frame.others.len() as f32
                + Vec3::Y * 1.25;
            for eye in eyes {
                // Nothing pulled the camera in: it is as far out as asked.
                assert!(
                    eye.distance(focus) > 12.,
                    "{map:?}: camera pulled in to {eye}"
                );
                assert!(
                    blocked(map, eye, Vec3::Y * 20.).is_none(),
                    "{map:?}: cover over the camera at {eye}"
                );
                for &head in &heads {
                    assert!(
                        blocked(map, eye, head - eye).is_none(),
                        "{map:?}: no sight from {eye} to the rider at {head}"
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod cake_tests {
    use super::*;
    use peck_session::{ArenaId, Game, Mode, Rules, authority::*};

    fn row(id: u64, frags: i16) -> ScoreEntry {
        ScoreEntry {
            id,
            frags,
            rider: (id % 8) as u8,
            team: 0,
        }
    }

    #[test]
    fn a_cake_finale_crowns_the_cake_leader_and_replays_their_last_take() {
        let mut game = Game::new(
            Rules {
                map: ArenaId::Thornwatch,
                bots: 6,
                seats: 6,
                mode: Mode::Cake,
                ..Rules::default()
            },
            19,
        );
        let mut finale = Finale::default();
        let mut takes = 0;
        while game.tick_no < 60 * 120 {
            game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ).unwrap())
                .unwrap();
            let frame = game.broadcast_frame(1001).unwrap();
            finale.recorder.observe(Some(&frame), &[]);
            takes = frame.cake.as_ref().unwrap().changes;
        }
        assert!(takes > 0, "nobody took the cake in two minutes");
        let latest = game.broadcast_frame(1001).unwrap();
        let cake = latest.cake.clone().unwrap();
        // Frags would crown 1006; the cake crowns its leader.
        let mut standings: Vec<_> = (1001..=1006).map(|id| row(id, 0)).collect();
        standings[5].frags = 30;
        let (leader, _) = cake.leader().unwrap();
        let name = |id: u64, _: u8| format!("R{id}");
        let end = End {
            standings: &standings,
            latest: Some(&latest),
            own: 1001,
            heat: false,
            reduced: false,
            name: &name,
        };
        let stage = finale.begin(&end);
        let (title, subtitle) = finale.banner.clone().unwrap();
        if leader == 1001 {
            assert_eq!(title, "You take the cake");
        } else {
            assert_eq!(title, format!("R{leader} takes the cake"));
        }
        assert!(subtitle.contains("points"), "{subtitle}");
        let podium = finale.podium.as_ref().unwrap();
        assert_eq!(podium.frame.id, leader);
        assert_eq!(podium.frame.cake.as_ref().unwrap().carrier, Some(leader));
        if stage == Stage::Beat {
            assert_eq!(finale.beat.as_ref().unwrap().subject, leader);
        }
    }
}
