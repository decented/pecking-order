//! Practice courses (v55) for learning and comparing Breakaway riding: the
//! same pop-up targets at the same places every run, so one run can be set
//! against another.
//!
//! - **The Gallop Gallery** is a fairground figure of eight, two laps
//!   against the clock.
//! - **The Gorge Run** is one way down a canyon. The clock doesn't score:
//!   rockfalls block the way, and only an egg charged at a full gallop
//!   breaks one. Reach one still standing and the run is over.
//!
//! Both run on Breakaway's riding and laser rules, without the EMP, crates
//! or bots that think: practice rules otherwise.
//! - The rider spawns standing, [`Layout::run_up`] metres before the gate;
//!   the clock starts at the gate.
//! - Each target is a seat from a small pool of parked bots, crouched so its
//!   body is about a metre tall. It pops up as the rider's progress along
//!   the line passes its mark, stays up for its time, and a hit from any
//!   weapon knocks it down. The ordinary shot code decides hits.
//! - Retry (the practice reset) puts everything back to the start.
use super::*;

#[path = "gallery_course.rs"]
pub mod course;
#[path = "gorge_course.rs"]
pub mod gorge;

/// The first rules version with the practice courses.
pub const GALLERY_VERSION: u8 = 55;
/// Target seats; the most targets up at once.
pub const POOL: u8 = 10;
/// Half the width of the Gallery's painted track.
pub const TRACK_HALF: f32 = 7.;
/// Laps of the Gallery in a run.
pub const LAPS: f32 = 2.;
/// Eggs in the launcher at the start of a run.
const EGGS: u8 = 30;
/// Where parked targets wait, out of sight under the floor.
const PARK: Vec3 = Vec3::new(0., -40., 0.);
/// Ticks a rockfall takes to come down; eggs pass it until it lands.
pub const FALL_TICKS: u32 = 45;

/// One course: its line, targets and rockfalls.
pub struct Layout {
    pub map: ArenaId,
    /// The line as (x, floor y, z, metres from the gate).
    pub line: &'static [[f32; 4]],
    /// A closed line's lap in metres; 0 for a line ridden once.
    pub lap: f32,
    /// Metres from the gate to the finish.
    pub length: f32,
    /// The spawn (x, y, z) and its heading.
    pub spawn: (f32, f32, f32, f32),
    /// Metres from the spawn to the gate.
    pub run_up: f32,
    pub sections: &'static [&'static str],
    pub targets: &'static [Target],
    pub boulders: &'static [Boulder],
    /// Seconds a finish earns a time bonus under; `None` for no bonus.
    pub par: Option<f32>,
    /// Off the track from this far from the line.
    pub track_half: f32,
}
pub static GALLERY: Layout = Layout {
    map: ArenaId::Gallery,
    line: course::LINE,
    lap: course::LAP,
    length: LAPS * course::LAP,
    spawn: course::SPAWN,
    run_up: course::RUN_UP,
    sections: &course::SECTIONS,
    targets: course::TARGETS,
    boulders: course::BOULDERS,
    par: Some(75.),
    track_half: TRACK_HALF,
};
pub static GORGE: Layout = Layout {
    map: ArenaId::GorgeRun,
    line: gorge::LINE,
    lap: 0.,
    length: gorge::FINISH,
    spawn: gorge::SPAWN,
    run_up: gorge::RUN_UP,
    sections: &gorge::SECTIONS,
    targets: gorge::TARGETS,
    boulders: gorge::BOULDERS,
    par: None,
    track_half: 11.,
};
/// The course on `map`; the Gallery's for any other.
pub fn layout(map: ArenaId) -> &'static Layout {
    match map {
        ArenaId::GorgeRun => &GORGE,
        _ => &GALLERY,
    }
}
/// `map` is a practice course.
pub fn is_course(map: ArenaId) -> bool {
    matches!(map, ArenaId::Gallery | ArenaId::GorgeRun)
}
impl Layout {
    /// The line ends where it began.
    pub fn closed(&self) -> bool {
        self.lap > 0.
    }
    /// The point `along` metres from the gate, on the floor, and the line's
    /// direction there.
    pub fn on_line(&self, along: f32) -> (Vec3, Vec3) {
        let a = if self.closed() {
            along.rem_euclid(self.lap)
        } else {
            along
        };
        let n = self.line.len();
        let i = self
            .line
            .iter()
            .rposition(|p| p[3] <= a)
            .unwrap_or(0)
            .min(if self.closed() { n - 1 } else { n - 2 });
        let [ax, ay, az, start] = self.line[i];
        let [bx, by, bz, _] = self.line[(i + 1) % n];
        let span = Vec3::new(bx - ax, by - ay, bz - az);
        let flat = span.with_y(0.);
        let t = ((a - start) / flat.length()).clamp(0., if self.closed() { 1. } else { 4. });
        (Vec3::new(ax, ay, az) + span * t, flat.normalize())
    }
}

/// Weapon pads, tucked in the corners away from the course: the rider
/// carries the launcher from the start.
pub const PADS: [(Item, Vec3); 9] = spread([
    [-64., 0., -105.],
    [-60., 0., -105.],
    [-64., 0., -101.],
    [64., 0., -105.],
    [60., 0., -105.],
    [64., 0., 105.],
    [60., 0., 105.],
    [-64., 0., 105.],
    [-60., 0., 105.],
]);
/// The Gorge Run's pads, outside the canyon walls.
pub const GORGE_PADS: [(Item, Vec3); 9] = spread(gorge::PADS_AT);
const fn spread(spots: [[f32; 3]; 9]) -> [(Item, Vec3); 9] {
    let mut pads = crate::PADS;
    let mut i = 0;
    while i < 9 {
        pads[i].1 = Vec3::from_array(spots[i]);
        i += 1;
    }
    pads
}
/// Signs along the fence.
pub const SIGNS: [Vec3; 6] = [
    Vec3::new(-66., 1.9, -80.),
    Vec3::new(-66., 1.9, 0.),
    Vec3::new(-66., 1.9, 80.),
    Vec3::new(66., 1.9, -80.),
    Vec3::new(66., 1.9, 0.),
    Vec3::new(66., 1.9, 80.),
];
/// The Gorge Run's signs, out of sight beyond the walls.
pub const GORGE_SIGNS: [Vec3; 6] = {
    let mut signs = [Vec3::ZERO; 6];
    let mut i = 0;
    while i < 6 {
        signs[i] = Vec3::from_array(gorge::SIGNS_AT[i]);
        i += 1;
    }
    signs
};

/// One pop-up target, as generated into a course's `TARGETS`.
#[derive(Clone, Copy, Debug)]
pub struct Target {
    /// The section of the course it belongs to, from 1.
    pub section: u8,
    /// The foot of its body, and where a moving one slides to and back.
    pub at: Vec3,
    pub to: Vec3,
    /// Slide speed in m/s; 0 stands still.
    pub speed: f32,
    /// Run progress, in metres from the gate, that raises it.
    pub pop: f32,
    /// Ticks it stays up.
    pub up: u16,
    /// Only an egg knocks it down: lasers pass it by.
    pub egg: bool,
    pub kind: TargetKind,
    pub drill: Drill,
}
/// What a target looks like. A fed stands; the others crouch low.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    /// A flip-up bullseye board.
    Board,
    /// A coyote cut-out: low and quick.
    Coyote,
    /// A fed cut-out, standing.
    Fed,
}
/// The skill a target asks for, scored apart so setups can be compared on
/// each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drill {
    /// Straight ahead of the line.
    Ahead,
    /// Off to the side while the bird runs straight: aim off your line.
    Side,
    /// Ahead of where the bird must turn away: turn and hold the aim.
    Hold,
    /// High up: aim above the line.
    High,
}
impl Drill {
    pub const ALL: [Self; 4] = [Self::Ahead, Self::Side, Self::Hold, Self::High];
    pub fn label(self) -> &'static str {
        match self {
            Self::Ahead => "Ahead",
            Self::Side => "Aim off line",
            Self::Hold => "Turn and hold",
            Self::High => "High",
        }
    }
}
impl Target {
    /// Where it is `age` ticks after popping up.
    pub fn place(&self, age: u32) -> Vec3 {
        let span = self.at.distance(self.to);
        if self.speed <= 0. || span <= 0. {
            return self.at;
        }
        let travel = (age as f32 * self.speed * DT) % (2. * span);
        let t = if travel > span {
            2. * span - travel
        } else {
            travel
        };
        self.at + (self.to - self.at) * (t / span)
    }
}

/// A rockfall across the line: it comes down as the rider passes `fall`,
/// and only an egg of `charge` or more breaks it. Reaching it still
/// standing ends the run.
#[derive(Clone, Copy, Debug)]
pub struct Boulder {
    pub section: u8,
    /// The middle of its foot, on the line.
    pub at: Vec3,
    /// The line's direction there.
    pub dir: Vec3,
    /// Half its width: wall to wall.
    pub half: f32,
    /// Metres from the gate.
    pub along: f32,
    /// Run progress that brings it down.
    pub fall: f32,
    /// The egg charge, out of [`EGG_FULL`], that breaks it.
    pub charge: u8,
}
impl Boulder {
    /// Half its depth along the line, and its height.
    pub const DEPTH: f32 = 2.6;
    pub const HEIGHT: f32 = 6.;
    /// `p` is inside it, give or take `margin`.
    pub fn contains(&self, p: Vec3, margin: f32) -> bool {
        let local = p - self.at;
        let across = Vec3::new(self.dir.z, 0., -self.dir.x);
        local.dot(self.dir).abs() < Self::DEPTH + margin
            && local.dot(across).abs() < self.half + margin
            && local.y > -1.
            && local.y < Self::HEIGHT + margin
    }
}
/// The speed whose held egg grows to `charge`.
pub fn charge_speed(charge: u8) -> f32 {
    PULSE_SPEED + f32::from(charge) / f32::from(EGG_FULL) * (EGG_FULL_SPEED - PULSE_SPEED)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetState {
    #[default]
    Waiting,
    Up {
        since: u32,
        seat: u8,
    },
    Hit {
        at: u32,
        after: u32,
    },
    Missed {
        at: u32,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoulderState {
    #[default]
    Waiting,
    /// Coming down from `since`, landed [`FALL_TICKS`] later. `weak_at` is
    /// the last egg too weak to break it (0 for none), and its charge.
    Down {
        since: u32,
        weak_at: u32,
        weak_charge: u8,
    },
    Smashed {
        at: u32,
        charge: u8,
    },
    /// The rider reached it standing.
    Blocked {
        at: u32,
    },
}

/// One run's measures, for comparing steering setups.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GalleryStats {
    pub hits: u16,
    pub missed: u16,
    /// Sum of the ticks from pop-up to hit.
    pub hit_ticks: u32,
    /// Ticks below a trot (nothing fires) and at a gallop (beam).
    pub slow_ticks: u32,
    pub fast_ticks: u32,
    /// Ticks off the track, and the summed distance from the line.
    pub off_ticks: u32,
    pub line_error: f32,
    /// Sudden losses of speed: walls, rocks, a bad landing.
    pub bumps: u16,
    pub speed_sum: f32,
    pub ticks: u32,
    /// Hits by section, and targets by section.
    pub section_hits: [u8; 12],
    pub section_targets: [u8; 12],
    /// Rockfalls broken, and eggs that bounced off one.
    pub smashed: u8,
    pub weak: u8,
    /// Hits and targets by [`Drill`], in [`Drill::ALL`] order.
    pub drill_hits: [u8; 4],
    pub drill_targets: [u8; 4],
}
impl GalleryStats {
    pub fn average_speed(&self) -> f32 {
        self.speed_sum / self.ticks.max(1) as f32
    }
    /// Mean seconds from pop-up to hit.
    pub fn time_to_hit(&self) -> f32 {
        self.hit_ticks as f32 * DT / f32::from(self.hits.max(1))
    }
    pub fn line_error_m(&self) -> f32 {
        self.line_error / self.ticks.max(1) as f32
    }
}

/// The course state, in the checkpoint.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Course {
    map: ArenaId,
    /// Furthest progress this run, metres from the gate (negative on the run-up).
    best: f32,
    /// Progress now.
    along: f32,
    /// Laps of a closed line wrapped, from -1 at the spawn.
    lap: i8,
    /// The line point nearest the rider last tick.
    near: u16,
    started: u32,
    finished: u32,
    targets: Vec<TargetState>,
    boulders: Vec<BoulderState>,
    /// The rockfall that ended the run, if one did.
    blocked_by: Option<u8>,
    /// The newest field object already looked at for rockfall hits.
    seen: u32,
    /// The target each pool seat shows.
    slots: [Option<u16>; POOL as usize],
    stats: GalleryStats,
    last_speed: f32,
    bump_cooldown: u8,
    /// Runs started since the course was set up.
    runs: u16,
}
impl Course {
    pub(crate) fn new(map: ArenaId) -> Self {
        let l = layout(map);
        let mut stats = GalleryStats::default();
        for t in l.targets {
            stats.section_targets[usize::from(t.section - 1)] += 1;
            stats.drill_targets[t.drill as usize] += 1;
        }
        Self {
            map: l.map,
            best: -l.run_up,
            along: -l.run_up,
            lap: if l.closed() { -1 } else { 0 },
            near: spawn_point(l) as u16,
            started: 0,
            finished: 0,
            targets: vec![TargetState::Waiting; l.targets.len()],
            boulders: vec![BoulderState::Waiting; l.boulders.len()],
            blocked_by: None,
            seen: 0,
            slots: [None; POOL as usize],
            stats,
            last_speed: 0.,
            bump_cooldown: 0,
            runs: 0,
        }
    }

    /// Follow the rider along the line. Only points near the last one are
    /// searched, so the crossing of the eight can't swap diagonals, and a
    /// rider far off the line keeps the progress they had.
    fn track(&mut self, pos: Vec3) -> f32 {
        let l = layout(self.map);
        let n = l.line.len() as i32;
        let closed = l.closed();
        let mut best: Option<(f32, f32, i32)> = None;
        for k in -10..=36 {
            let mut i = i32::from(self.near) + k;
            if closed {
                i = i.rem_euclid(n);
            } else if i < 0 || i > n - 2 {
                continue;
            }
            let [ax, _, az, along] = l.line[i as usize];
            let [bx, _, bz, _] = l.line[((i + 1) % n) as usize];
            let (dx, dz) = (bx - ax, bz - az);
            let length2 = dx * dx + dz * dz;
            let t = (((pos.x - ax) * dx + (pos.z - az) * dz) / length2).clamp(0., 1.);
            let (px, pz) = (ax + dx * t, az + dz * t);
            let d = ((pos.x - px).powi(2) + (pos.z - pz).powi(2)).sqrt();
            if best.is_none_or(|(b, ..)| d < b) {
                best = Some((d, along + length2.sqrt() * t, i));
            }
        }
        let Some((distance, lap_along, i)) = best else {
            return f32::MAX;
        };
        if distance > 25. {
            return distance;
        }
        if closed {
            let before = self.along - f32::from(self.lap) * l.lap;
            if lap_along - before < -l.lap / 2. {
                self.lap += 1;
            } else if lap_along - before > l.lap / 2. {
                self.lap -= 1;
            }
            self.along = f32::from(self.lap) * l.lap + lap_along;
        } else {
            self.along = lap_along;
        }
        self.near = i as u16;
        self.best = self.best.max(self.along);
        distance
    }

    pub(crate) fn view(&self, tick: u32) -> GalleryView {
        GalleryView {
            map: self.map,
            tick,
            along: self.along,
            best: self.best,
            started: (self.started != 0).then_some(self.started),
            finished: (self.finished != 0).then_some(self.finished),
            targets: self.targets.clone(),
            boulders: self.boulders.clone(),
            blocked_by: self.blocked_by,
            stats: self.stats,
            runs: self.runs,
        }
    }
}

/// The course as a presentation sees it. Not sent: an in-process frame
/// fills it from the game; the courses are single-player practice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GalleryView {
    pub map: ArenaId,
    pub tick: u32,
    pub along: f32,
    pub best: f32,
    pub started: Option<u32>,
    pub finished: Option<u32>,
    pub targets: Vec<TargetState>,
    pub boulders: Vec<BoulderState>,
    /// The rockfall that ended the run, if one did.
    pub blocked_by: Option<u8>,
    pub stats: GalleryStats,
    /// Counts up with each retry, so a presentation can tell runs apart.
    pub runs: u16,
}
impl GalleryView {
    pub fn layout(&self) -> &'static Layout {
        layout(self.map)
    }
    /// Seconds on the clock.
    pub fn elapsed(&self) -> f32 {
        match (self.started, self.finished) {
            (Some(s), Some(f)) => (f - s) as f32 * DT,
            (Some(s), None) => self.tick.saturating_sub(s) as f32 * DT,
            _ => 0.,
        }
    }
    /// The run's length, in metres from the gate.
    pub fn length(&self) -> f32 {
        self.layout().length
    }
    /// The run reached the finish.
    pub fn cleared(&self) -> bool {
        self.finished.is_some() && self.blocked_by.is_none()
    }
    /// The section the rider is in: the section of the next target to pop,
    /// or of a rockfall still standing before it.
    pub fn section(&self) -> u8 {
        let l = self.layout();
        let target = l
            .targets
            .iter()
            .zip(&self.targets)
            .find(|(_, s)| matches!(s, TargetState::Waiting))
            .map_or(l.sections.len() as u8, |(t, _)| t.section);
        self.next_boulder()
            .map_or(target, |(_, b, _)| target.min(b.section))
    }
    /// Headline score: 100 a hit, 300 a rockfall broken, 1000 for getting
    /// down a course with rockfalls, a time bonus on a course with a par,
    /// less 25 a bump.
    pub fn score(&self) -> i32 {
        let l = self.layout();
        let time = match l.par {
            Some(par) if self.cleared() => ((par - self.elapsed()).max(0.) * 10.) as i32,
            _ => 0,
        };
        let cleared = if self.cleared() && !l.boulders.is_empty() {
            1000
        } else {
            0
        };
        i32::from(self.stats.hits) * 100 + i32::from(self.stats.smashed) * 300 + cleared + time
            - i32::from(self.stats.bumps) * 25
    }
    /// The next rockfall still standing ahead, with its index.
    pub fn next_boulder(&self) -> Option<(usize, &'static Boulder, BoulderState)> {
        let l = self.layout();
        l.boulders
            .iter()
            .enumerate()
            .find(|(i, _)| {
                matches!(
                    self.boulders[*i],
                    BoulderState::Waiting
                        | BoulderState::Down { .. }
                        | BoulderState::Blocked { .. }
                )
            })
            .map(|(i, b)| (i, b, self.boulders[i]))
    }
}

impl Rules {
    /// The Gallery: the course, its target pool and one rider.
    pub fn gallery() -> Self {
        Self::course(ArenaId::Gallery)
    }
    /// A practice course on `map`.
    pub fn course(map: ArenaId) -> Self {
        Self {
            map,
            practice: true,
            bots: POOL,
            seats: POOL + 1,
            ..Self::default()
        }
    }
}

fn spawn_point(l: &Layout) -> usize {
    let (x, _, z, _) = l.spawn;
    l.line
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a[0] - x).powi(2) + (a[2] - z).powi(2);
            let db = (b[0] - x).powi(2) + (b[2] - z).powi(2);
            da.total_cmp(&db)
        })
        .map_or(0, |(i, _)| i)
}

/// The rider at the start of a run, standing at the spawn.
pub(crate) fn start_rider(map: ArenaId, mut r: Rider) -> Rider {
    let (x, y, z, yaw) = layout(map).spawn;
    r.pos = Vec3::new(x, y + 0.004, z);
    r.vel = Vec3::ZERO;
    r.yaw = (yaw * 10430.378) as i32 as i16;
    r.pitch = 0;
    r.hp = 100;
    r.dead = 0;
    r.kit.foot_ticks = 0;
    r.kit.selected = 0;
    r.kit.charge = 0;
    r.kit.slots = [
        Slot {
            weapon: Weapon::Egg,
            ammo: EGGS,
        },
        Slot::default(),
    ];
    r
}

/// A pool seat waiting out of sight.
fn park(r: &mut Rider) {
    r.pos = PARK;
    r.vel = Vec3::ZERO;
    r.hp = 0;
    r.dead = 1;
}

impl Game {
    /// This match is a practice course.
    pub(crate) fn gallery(&self) -> bool {
        self.gallery.as_ref().is_some_and(Option::is_some)
    }
    pub fn gallery_view(&self) -> Option<GalleryView> {
        self.gallery
            .as_ref()?
            .as_ref()
            .map(|c| c.view(self.tick_no))
    }

    /// Captures and tools: seat rider `id` without a connection. Never
    /// part of a recorded match.
    pub fn seat_for_capture(&mut self, id: u64) {
        let seat = self.start_seat(id, false);
        self.seats.insert(id, seat);
    }
    /// Captures and tools: put rider `id` at `pos` moving at `vel`.
    pub fn place_for_capture(&mut self, id: u64, pos: Vec3, vel: Vec3) {
        if let Some(seat) = self.seats.get_mut(&id) {
            seat.r.pos = pos;
            seat.r.vel = vel;
        }
    }
    /// Captures and tools: knock seat `id` down, as a hit would.
    pub fn knock_down_for_capture(&mut self, id: u64) {
        if let Some(seat) = self.seats.get_mut(&id) {
            seat.r.hp = 0;
        }
    }
    /// Captures and tools: break rockfall `index`, as a full egg would.
    pub fn smash_for_capture(&mut self, index: usize) {
        if let Some(Some(course)) = &mut self.gallery
            && let Some(state) = course.boulders.get_mut(index)
        {
            *state = BoulderState::Smashed {
                at: self.tick_no,
                charge: EGG_FULL,
            };
        }
    }
    /// An egg target only falls to an egg: anything else passes it by.
    pub(super) fn gallery_ignores(&self, target: u64, weapon: Weapon) -> bool {
        let Some(Some(course)) = &self.gallery else {
            return false;
        };
        weapon != Weapon::Egg
            && target
                .checked_sub(1001)
                .and_then(|slot| course.slots.get(slot as usize).copied().flatten())
                .is_some_and(|index| layout(course.map).targets[usize::from(index)].egg)
    }
    /// Seat setup for a course: the rider at the spawn, the pool parked.
    pub(super) fn gallery_seat(&self, seat: &mut Seat, bot: bool) {
        if bot {
            seat.r.crouched = true;
            seat.r.kit.foot_ticks = 0;
            park(&mut seat.r);
        } else {
            seat.r = start_rider(self.rules.map, seat.r);
        }
    }

    /// Put the run back to the start.
    pub(super) fn reset_gallery(&mut self, id: u64) {
        let Some(Some(course)) = &mut self.gallery else {
            return;
        };
        let runs = course.runs + 1;
        *course = Course::new(course.map);
        course.runs = runs;
        for seat in self.seats.values_mut() {
            if seat.bot {
                park(&mut seat.r);
            }
        }
        if let Some(seat) = self.seats.get_mut(&id) {
            let (livery, prev, ack, score) = (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score);
            seat.r = start_rider(self.rules.map, Rider::spawn(id, 0));
            // Keep the held buttons, so a held Retry fires once.
            (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score) = (livery, prev, ack, score);
            seat.r.spawn_tick = self.tick_no;
            seat.r.spawn_yaw = seat.r.yaw;
        }
        self.field
            .objects
            .retain(|o| !o.kind.is_bird() || o.owner != id);
        self.field
            .objects
            .retain(|o| !matches!(o.kind, ObjectKind::Egg | ObjectKind::Explosion));
    }

    /// One tick of the course: follow the rider, keep the measures, raise,
    /// move and drop the targets, and bring down and break the rockfalls.
    pub(super) fn step_gallery(&mut self, tick: u32) {
        let Some(Some(course)) = &mut self.gallery else {
            return;
        };
        let l = layout(course.map);
        let Some((&rider_id, rider)) = self.seats.iter().find(|(_, s)| !s.bot) else {
            return;
        };
        let r = rider.r;
        if r.hp > 0 && r.dead == 0 {
            let distance = course.track(r.pos);
            let running = course.started != 0 && course.finished == 0;
            if course.started == 0 && course.best >= 0. {
                course.started = tick;
            }
            if running {
                let speed = r.vel.with_y(0.).length();
                let s = &mut course.stats;
                s.ticks += 1;
                s.speed_sum += speed;
                s.slow_ticks += u32::from(speed < PULSE_SPEED);
                s.fast_ticks += u32::from(speed >= BEAM_SPEED);
                if distance > l.track_half {
                    s.off_ticks += 1;
                }
                s.line_error += distance.min(25.);
                course.bump_cooldown = course.bump_cooldown.saturating_sub(1);
                if course.last_speed - speed > 2.5 && course.bump_cooldown == 0 {
                    s.bumps += 1;
                    course.bump_cooldown = 30;
                }
                if course.best >= l.length {
                    course.finished = tick;
                }
            }
            course.last_speed = r.vel.with_y(0.).length();
        }
        // Rockfalls: down as the rider comes, broken by a strong enough egg,
        // and the end of the run if reached standing.
        let mut stop_at = None;
        for (index, boulder) in l.boulders.iter().enumerate() {
            match course.boulders[index] {
                BoulderState::Waiting => {
                    if course.started != 0 && course.finished == 0 && course.best >= boulder.fall {
                        course.boulders[index] = BoulderState::Down {
                            since: tick,
                            weak_at: 0,
                            weak_charge: 0,
                        };
                    }
                }
                BoulderState::Down { since, .. } => {
                    let landed = tick >= since + FALL_TICKS;
                    let mut strongest = None;
                    let mut burst = Vec::new();
                    if landed {
                        for o in &mut self.field.objects {
                            let fresh_blast = o.kind == ObjectKind::Explosion && o.id > course.seen;
                            let egg = o.kind == ObjectKind::Egg;
                            if (egg && boulder.contains(o.pos, 0.3))
                                || (fresh_blast && boulder.contains(o.pos, 1.5))
                            {
                                let charge = breakaway::object_charge(o.yaw).unwrap_or(0);
                                strongest = strongest.max(Some(charge));
                                if egg {
                                    // It bursts on the rock.
                                    o.expires = 0;
                                    burst.push((o.owner, o.pos, o.yaw));
                                }
                            }
                        }
                    }
                    self.field
                        .objects
                        .retain(|o| !(o.kind == ObjectKind::Egg && o.expires == 0));
                    for (owner, pos, yaw) in burst {
                        let mut blast = weapons::object(
                            ObjectKind::Explosion,
                            owner,
                            pos,
                            Vec3::ZERO,
                            tick + BLAST_TICKS,
                        );
                        blast.yaw = yaw;
                        self.field.add(blast);
                    }
                    if let Some(charge) = strongest {
                        if charge >= boulder.charge {
                            course.boulders[index] = BoulderState::Smashed { at: tick, charge };
                            course.stats.smashed += 1;
                            continue;
                        }
                        course.boulders[index] = BoulderState::Down {
                            since,
                            weak_at: tick,
                            weak_charge: charge,
                        };
                        course.stats.weak = course.stats.weak.saturating_add(1);
                    }
                    if course.finished == 0 && course.along >= boulder.along - Boulder::DEPTH - 0.6
                    {
                        course.boulders[index] = BoulderState::Blocked { at: tick };
                        course.blocked_by = Some(index as u8);
                        course.finished = tick;
                        stop_at = Some(*boulder);
                    }
                }
                _ => {}
            }
        }
        course.seen = self.field.serial;
        if let Some(boulder) = stop_at
            && let Some(seat) = self.seats.get_mut(&rider_id)
        {
            // Stopped dead at the foot of the rocks.
            let back = boulder.at - boulder.dir * (Boulder::DEPTH + 1.2);
            seat.r.pos = Vec3::new(back.x, seat.r.pos.y.max(boulder.at.y + 0.004), back.z);
            seat.r.vel = Vec3::ZERO;
        }
        // A blocked pile is a wall: the rider can turn about but not pass.
        if let Some(seat) = self.seats.get_mut(&rider_id) {
            for (index, boulder) in l.boulders.iter().enumerate() {
                if !matches!(course.boulders[index], BoulderState::Blocked { .. }) {
                    continue;
                }
                let off = (seat.r.pos - boulder.at).with_y(0.);
                let ahead = off.dot(boulder.dir);
                let face = -(Boulder::DEPTH + 1.);
                let across = boulder.dir.cross(Vec3::Y);
                if ahead > face
                    && ahead < Boulder::DEPTH
                    && off.dot(across).abs() < boulder.half + 2.
                {
                    seat.r.pos += boulder.dir * (face - ahead);
                    let into = seat.r.vel.dot(boulder.dir);
                    if into > 0. {
                        seat.r.vel -= boulder.dir * into;
                    }
                }
            }
        }
        let pool: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| s.bot)
            .map(|(&id, _)| id)
            .collect();
        for (index, target) in l.targets.iter().enumerate() {
            let section = usize::from(target.section - 1);
            match course.targets[index] {
                TargetState::Waiting => {
                    if course.started == 0 || course.finished != 0 || course.best < target.pop {
                        continue;
                    }
                    let Some(slot) = course.slots.iter().position(Option::is_none) else {
                        continue;
                    };
                    let Some(seat) = pool.get(slot).and_then(|id| self.seats.get_mut(id)) else {
                        continue;
                    };
                    course.slots[slot] = Some(index as u16);
                    course.targets[index] = TargetState::Up {
                        since: tick,
                        seat: slot as u8,
                    };
                    seat.r.pos = target.at;
                    seat.r.vel = Vec3::ZERO;
                    seat.r.hp = 1;
                    seat.r.dead = 0;
                    seat.r.crouched = target.kind != TargetKind::Fed;
                    seat.r.spawn_tick = tick;
                }
                TargetState::Up { since, seat: slot } => {
                    let Some(seat) = pool
                        .get(usize::from(slot))
                        .and_then(|id| self.seats.get_mut(id))
                    else {
                        continue;
                    };
                    if seat.r.hp <= 0 {
                        course.targets[index] = TargetState::Hit {
                            at: tick,
                            after: tick - since,
                        };
                        course.slots[usize::from(slot)] = None;
                        course.stats.hits += 1;
                        course.stats.hit_ticks += tick - since;
                        course.stats.section_hits[section] += 1;
                        course.stats.drill_hits[target.drill as usize] += 1;
                        park(&mut seat.r);
                    } else if tick - since >= u32::from(target.up) || course.finished != 0 {
                        course.targets[index] = TargetState::Missed { at: tick };
                        course.slots[usize::from(slot)] = None;
                        course.stats.missed += 1;
                        park(&mut seat.r);
                    } else {
                        let now = target.place(tick - since);
                        seat.r.vel = (now - seat.r.pos) * HZ as f32;
                        seat.r.pos = now;
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_closed_and_the_targets_sit_in_order_on_it() {
        let first = course::LINE[0];
        let last = course::LINE[course::LINE.len() - 1];
        let gap = ((first[0] - last[0]).powi(2) + (first[2] - last[2]).powi(2)).sqrt();
        assert!(gap < 2., "{gap}");
        assert!((course::LAP - 541.).abs() < 2.);
        for t in course::TARGETS {
            assert!(t.pop > 0. && t.pop < GALLERY.length, "{t:?}");
            assert!((1..=12).contains(&t.section));
            assert!(t.at.x.abs() < arena::HALF_WIDTH && t.at.z.abs() < arena::HALF_LENGTH);
        }
        assert!(
            course::TARGETS
                .windows(2)
                .all(|w| w[0].section <= w[1].section)
        );
    }

    fn step(g: &mut Game) {
        let time = crate::authority::Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
        g.tick(time).unwrap();
    }

    /// The point `along` metres from the gate on the Gallery, and the
    /// line's direction there.
    fn on_line(along: f32) -> (Vec3, Vec3) {
        let (pos, dir) = GALLERY.on_line(along);
        (pos + Vec3::Y * 0.004, dir)
    }

    #[test]
    fn a_run_raises_every_target_once_and_stops_the_clock_after_two_laps() {
        let mut g = Game::new(Rules::gallery(), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        assert!(g.gallery() && g.breakaway_on());
        let r = g.rider(1).unwrap();
        assert!(r.pos.distance(Vec3::new(0., 0.004, -98.)) < 0.01);
        assert_eq!(r.kit.slots[0].weapon, Weapon::Egg);
        let speed = 22.;
        let mut along = -course::RUN_UP;
        let mut killed = 0;
        let mut ticks = 0;
        while g.gallery_view().unwrap().finished.is_none() {
            ticks += 1;
            assert!(ticks < 6000, "never finished");
            along += speed * DT;
            let (pos, dir) = on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos;
            seat.r.vel = dir * speed;
            step(&mut g);
            let view = g.gallery_view().unwrap();
            // Knock down every other target as it comes up.
            for (index, state) in view.targets.iter().enumerate() {
                if let TargetState::Up { since, seat } = *state
                    && index % 2 == 0
                    && g.tick_no - since == 20
                {
                    let id = 1001 + u64::from(seat);
                    let target = &mut g.seats.get_mut(&id).unwrap().r;
                    assert_eq!(target.hp, 1);
                    assert!(target.pos.distance(course::TARGETS[index].at) < 3.);
                    target.hp = 0;
                    killed += 1;
                }
            }
        }
        let view = g.gallery_view().unwrap();
        let s = view.stats;
        assert_eq!(usize::from(s.hits), killed);
        assert_eq!(usize::from(s.hits + s.missed), course::TARGETS.len());
        assert!(
            (view.elapsed() - GALLERY.length / speed).abs() < 0.5,
            "{}",
            view.elapsed()
        );
        assert!(s.off_ticks == 0 && s.line_error_m() < 0.5, "{s:?}");
        assert_eq!(s.slow_ticks, 0);
        assert!(view.score() > 0);
        // Retry puts the run back to the start.
        g.seats.get_mut(&1).unwrap().last.buttons = 16;
        step(&mut g);
        let view = g.gallery_view().unwrap();
        assert!(view.started.is_none() && view.runs == 1);
        assert!(view.targets.iter().all(|t| *t == TargetState::Waiting));
        assert!(g.rider(1).unwrap().pos.distance(Vec3::new(0., 0.004, -98.)) < 1.);
    }

    #[test]
    fn a_laser_pulse_at_a_trot_knocks_a_target_down() {
        let mut g = Game::new(Rules::gallery(), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        // Ride the line until the first target is up.
        let mut along = -course::RUN_UP;
        let (index, slot) = loop {
            along += 15. * DT;
            let (pos, dir) = on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos;
            seat.r.vel = dir * 15.;
            step(&mut g);
            let view = g.gallery_view().unwrap();
            if let Some((i, TargetState::Up { seat, .. })) = view
                .targets
                .iter()
                .enumerate()
                .find(|(_, t)| matches!(t, TargetState::Up { .. }))
            {
                break (i, *seat);
            }
        };
        let centre = course::TARGETS[index].at + Vec3::Y * 0.55;
        let mut hit = false;
        for tick in 0..90 {
            let seat = g.seats.get_mut(&1).unwrap();
            let (pos, dir) = on_line(along);
            seat.r.pos = pos;
            seat.r.vel = dir * 15.;
            along += 15. * DT;
            let aim = (centre - seat.r.eye()).normalize();
            seat.last = Input {
                seq: g.tick_no + 1,
                yaw: (aim.x.atan2(aim.z) * 10430.378) as i32 as i16,
                pitch: (aim.y.asin() / std::f32::consts::FRAC_PI_2 * 32768.) as i16,
                buttons: if tick % 2 == 0 { FIRE } else { 0 },
                forward: 1,
                ..Input::default()
            };
            step(&mut g);
            let view = g.gallery_view().unwrap();
            if matches!(view.targets[index], TargetState::Hit { .. }) {
                hit = true;
                break;
            }
        }
        assert!(hit, "target {index} in slot {slot} never fell");
        assert_eq!(g.gallery_view().unwrap().stats.hits, 1);
    }

    /// An egg from the line at speed can reach an egg target: some aim
    /// knocks it down. A laser never does.
    #[test]
    fn an_egg_reaches_an_egg_target_and_a_laser_passes_it_by() {
        let index = course::TARGETS.iter().position(|t| t.egg).unwrap();
        let target = course::TARGETS[index];
        let speed = 18.;
        let mut reached = Vec::new();
        for lead in [0., 6., 12., 18.] {
            for pitch in [0f32, 3., 6., 10.] {
                let mut g = Game::new(Rules::gallery(), 5);
                let seat = g.start_seat(1, false);
                g.seats.insert(1, seat);
                let mut along = -course::RUN_UP;
                // Ride until the pen's target is up.
                loop {
                    along += speed * DT;
                    let (pos, dir) = on_line(along);
                    let seat = g.seats.get_mut(&1).unwrap();
                    seat.r.pos = pos;
                    seat.r.vel = dir * speed;
                    seat.last.forward = 1;
                    step(&mut g);
                    if matches!(
                        g.gallery_view().unwrap().targets[index],
                        TargetState::Up { .. }
                    ) {
                        break;
                    }
                }
                {
                    let seat = g.seats.get_mut(&1).unwrap();
                    seat.r.kit.selected = 1;
                }
                let mut hit = false;
                for tick in 0..150 {
                    let seat = g.seats.get_mut(&1).unwrap();
                    let (pos, dir) = on_line(along);
                    seat.r.pos = pos;
                    seat.r.vel = dir * speed;
                    along += speed * DT;
                    // Aim ahead of the target by `lead` metres against the run.
                    let aim_at = target.at - dir * lead;
                    let flat = (aim_at - seat.r.eye()).with_y(0.).normalize();
                    seat.last = Input {
                        seq: g.tick_no + 1,
                        yaw: (flat.x.atan2(flat.z) * 10430.378) as i32 as i16,
                        pitch: (pitch / 90. * 32768.) as i16,
                        buttons: if tick == 30 { FIRE } else { 0 },
                        forward: 1,
                        slot: 2,
                        ..Input::default()
                    };
                    step(&mut g);
                    if matches!(
                        g.gallery_view().unwrap().targets[index],
                        TargetState::Hit { .. }
                    ) {
                        hit = true;
                        break;
                    }
                }
                if hit {
                    reached.push((lead, pitch));
                }
            }
        }
        assert!(!reached.is_empty(), "no egg reached the target");
        let mut g = Game::new(Rules::gallery(), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        g.seats.get_mut(&1).unwrap().r.pos = Vec3::new(0., 0.004, -98.);
        let mut along = -course::RUN_UP;
        while !matches!(
            g.gallery_view().unwrap().targets[index],
            TargetState::Up { .. }
        ) {
            along += speed * DT;
            let (pos, dir) = on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos;
            seat.r.vel = dir * speed;
            step(&mut g);
        }
        let TargetState::Up { seat: slot, .. } = g.gallery_view().unwrap().targets[index] else {
            unreachable!()
        };
        g.damage(
            1,
            1001 + u64::from(slot),
            50,
            false,
            Weapon::Laser,
            Vec3::ZERO,
            true,
        );
        assert_eq!(g.rider(1001 + u64::from(slot)).unwrap().hp, 1);
        g.damage(
            1,
            1001 + u64::from(slot),
            50,
            false,
            Weapon::Egg,
            Vec3::ZERO,
            true,
        );
        assert_eq!(g.rider(1001 + u64::from(slot)).unwrap().hp, 0);
    }

    #[test]
    fn a_slider_goes_there_and_back() {
        let t = course::TARGETS.iter().find(|t| t.speed > 0.).unwrap();
        let span = t.at.distance(t.to);
        let ticks = (span / t.speed * HZ as f32) as u32;
        assert!(t.place(ticks).distance(t.to) < 0.2);
        assert!(t.place(ticks * 2).distance(t.at) < 0.2);
    }

    /// A rider carried down the Gorge Run at `speed`, egg in hand, lobbing
    /// an egg at each rockfall once it has landed, and at nothing else.
    fn ride_gorge(speed: f32) -> GalleryView {
        let mut g = Game::new(Rules::course(ArenaId::GorgeRun), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        g.seats.get_mut(&1).unwrap().r.kit.selected = 1;
        let mut along = -GORGE.run_up;
        for _ in 0..6000 {
            along += speed * DT;
            let view = g.gallery_view().unwrap();
            if view.finished.is_some() {
                return view;
            }
            let (pos, dir) = GORGE.on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos + Vec3::Y * 0.004;
            seat.r.vel = dir * speed;
            let eye = seat.r.eye();
            let shot = view.next_boulder().and_then(|(_, b, state)| match state {
                BoulderState::Down { since, .. }
                    if g.tick_no >= since + FALL_TICKS && b.at.distance(eye) < 30. =>
                {
                    Some(b.at + Vec3::Y * 5.)
                }
                _ => None,
            });
            let aim = shot.map_or(dir, |at| (at - eye).normalize());
            seat.last = Input {
                seq: g.tick_no + 1,
                yaw: (aim.x.atan2(aim.z) * 10430.378) as i32 as i16,
                pitch: (aim.y.asin() / std::f32::consts::FRAC_PI_2 * 32768.) as i16,
                buttons: if shot.is_some() && g.tick_no.is_multiple_of(20) {
                    FIRE
                } else {
                    0
                },
                forward: 1,
                slot: 2,
                ..Input::default()
            };
            step(&mut g);
        }
        panic!("the run never ended");
    }

    #[test]
    fn a_blocked_pile_cannot_be_ridden_through() {
        let mut g = Game::new(Rules::course(ArenaId::GorgeRun), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        let mut along = -GORGE.run_up;
        while g.gallery_view().unwrap().blocked_by.is_none() {
            along += 15. * DT;
            let (pos, dir) = GORGE.on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos + Vec3::Y * 0.004;
            seat.r.vel = dir * 15.;
            step(&mut g);
            assert!(along < 600., "never blocked");
        }
        // Keep galloping at the rocks for two seconds.
        let b = GORGE.boulders[0];
        for _ in 0..120 {
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.vel = b.dir * 15.;
            step(&mut g);
        }
        let pos = g.seats[&1].r.pos;
        assert!(
            (pos - b.at).with_y(0.).dot(b.dir) < -Boulder::DEPTH,
            "{pos:?} got past"
        );
    }

    #[test]
    fn the_gorge_line_runs_one_way_clear_of_the_walls() {
        assert!(!GORGE.closed());
        assert!(
            gorge::LINE.windows(2).all(|w| w[1][3] > w[0][3]),
            "the line runs forward"
        );
        for t in gorge::TARGETS {
            assert!(t.pop > 0. && t.pop < GORGE.length, "{t:?}");
            assert!((1..=12).contains(&t.section));
        }
        for b in gorge::BOULDERS {
            assert!(b.fall < b.along - 40., "a rockfall needs a run-up: {b:?}");
        }
        // Along the line, a metre and a half up, nothing stands in the way
        // but the rocks of the rock garden.
        for w in gorge::LINE.windows(2) {
            let a = Vec3::new(w[0][0], w[0][1] + 1.5, w[0][2]);
            let b = Vec3::new(w[1][0], w[1][1] + 1.5, w[1][2]);
            if let Some((_, _, hull)) = ArenaId::GorgeRun.first_hull(a, b - a, 0.45, 0.4) {
                assert!(
                    hull.name.starts_with("COL_Rock"),
                    "{} at {:?}",
                    hull.name,
                    w[0]
                );
            }
        }
        // Walls all round: from every few metres down the line, a ride in
        // any direction meets rock before it is far from the line (further
        // than the forks reach), so nobody leaves the canyon.
        let from_line = |q: Vec3| {
            gorge::LINE
                .iter()
                .map(|p| (q.x - p[0]).hypot(q.z - p[2]))
                .fold(f32::MAX, f32::min)
        };
        for p in gorge::LINE.iter().step_by(4) {
            let from = Vec3::new(p[0], p[1] + 1.5, p[2]);
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::TAU / 16.;
                let ray = Vec3::new(a.sin(), 0., a.cos()) * 70.;
                let reach = ArenaId::GorgeRun
                    .trace(from, ray, 0.45, 0.4)
                    .map_or(1., |(t, _)| t);
                for step in 0..=35 {
                    let q = from + ray * (reach * step as f32 / 35.);
                    assert!(from_line(q) < 40., "a way out at {p:?}, heading {k}/16");
                }
            }
        }
        // The floor is under every point of the line.
        for p in gorge::LINE {
            let top = Vec3::new(p[0], p[1] + 3., p[2]);
            let hit = ArenaId::GorgeRun.first_hull(top, Vec3::Y * -6., 0.3, 0.3);
            assert!(
                hit.is_some_and(|(t, _, hull)| hull.name.starts_with("COL_Rock")
                    || hull.name.starts_with("COL_Log")
                    || (top.y - 6. * t - p[1]).abs() < 0.8),
                "{p:?}"
            );
        }
    }

    #[test]
    fn a_slow_rider_is_stopped_by_the_first_rockfall() {
        let view = ride_gorge(15.);
        assert_eq!(view.blocked_by, Some(0));
        assert!(!view.cleared());
        assert!(view.stats.weak >= 1, "{:?}", view.stats);
        assert_eq!(view.stats.smashed, 0);
        assert!(matches!(view.boulders[0], BoulderState::Blocked { .. }));
    }

    #[test]
    fn a_gallop_breaks_every_rockfall_and_clears_the_gorge() {
        let view = ride_gorge(23.);
        assert!(view.cleared(), "{:?} {:?}", view.boulders, view.stats);
        assert_eq!(usize::from(view.stats.smashed), gorge::BOULDERS.len());
        assert!(view.score() >= 1000 + 300 * 3 - 25 * i32::from(view.stats.bumps));
    }
}
