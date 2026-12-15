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
#[path = "narrows_course.rs"]
pub mod narrows;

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
/// The first pool seat's id: bots take ids from here, and on a course the
/// pool seats are the targets.
pub const POOL_FIRST: u64 = 1001;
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
    pub gates: &'static [Gate],
    /// A dust storm that chases the rider down part of the line.
    pub chase: Option<Chase>,
    /// Slow ground: stretches of the line, (from, to) metres from the gate.
    pub mud: &'static [[f32; 2]],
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
    gates: course::GATES,
    chase: None,
    mud: course::MUD,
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
    gates: gorge::GATES,
    chase: gorge::CHASE,
    mud: gorge::MUD,
    par: None,
    track_half: 11.,
};
pub static NARROWS: Layout = Layout {
    map: ArenaId::Narrows,
    line: narrows::LINE,
    lap: 0.,
    length: narrows::FINISH,
    spawn: narrows::SPAWN,
    run_up: narrows::RUN_UP,
    sections: &narrows::SECTIONS,
    targets: narrows::TARGETS,
    boulders: narrows::BOULDERS,
    gates: narrows::GATES,
    chase: narrows::CHASE,
    mud: narrows::MUD,
    par: None,
    track_half: 11.,
};
/// Buttes standing off in the desert round a gorge: (x, z, radius, height).
pub fn buttes(map: ArenaId) -> &'static [[f32; 4]] {
    match map {
        ArenaId::GorgeRun => gorge::BUTTES,
        ArenaId::Narrows => narrows::BUTTES,
        _ => &[],
    }
}
/// The gorges in the order of the series.
pub const SERIES: [ArenaId; 2] = [ArenaId::GorgeRun, ArenaId::Narrows];
/// The course on `map`; the Gallery's for any other.
pub fn layout(map: ArenaId) -> &'static Layout {
    match map {
        ArenaId::GorgeRun => &GORGE,
        ArenaId::Narrows => &NARROWS,
        _ => &GALLERY,
    }
}
/// `map` is a practice course.
pub fn is_course(map: ArenaId) -> bool {
    matches!(map, ArenaId::Gallery | ArenaId::GorgeRun | ArenaId::Narrows)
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
pub const NARROWS_PADS: [(Item, Vec3); 9] = spread(narrows::PADS_AT);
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
pub const GORGE_SIGNS: [Vec3; 6] = signs(gorge::SIGNS_AT);
pub const NARROWS_SIGNS: [Vec3; 6] = signs(narrows::SIGNS_AT);
const fn signs(spots: [[f32; 3]; 6]) -> [Vec3; 6] {
    let mut signs = [Vec3::ZERO; 6];
    let mut i = 0;
    while i < 6 {
        signs[i] = Vec3::from_array(spots[i]);
        i += 1;
    }
    signs
}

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
    /// A fed who fires back once, [`SHOT_AFTER`] after he pops.
    pub shoots: bool,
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
    /// A prospector who wandered in: don't shoot him.
    Miner,
    /// A crate of dynamite with a long fuse: only a held beam lights it.
    Fuse,
}
impl TargetKind {
    /// Shooting it costs points instead of scoring.
    pub fn innocent(self) -> bool {
        self == Self::Miner
    }
}
/// A dust storm: it rises [`Chase::BEHIND`] metres back when the rider
/// passes `from`, rolls down the line at `speed` (Club) and blows itself
/// out at `to`. If it reaches the rider, the run is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chase {
    pub from: f32,
    pub to: f32,
    pub speed: f32,
}
impl Chase {
    /// How fast the storm rolls at a level: slower for a Rookie, faster at Pro.
    pub fn speed_on(self, level: Level) -> f32 {
        self.speed
            * match level {
                Level::Rookie => 0.85,
                Level::Club => 1.,
                Level::Pro => 1.1,
            }
    }
}
impl Chase {
    pub const BEHIND: f32 = 45.;
}
/// A fed's shot: slow enough to see and to slide or hop under.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shot {
    pub pos: Vec3,
    pub vel: Vec3,
    pub until: u32,
}
/// Ticks from a shooter popping up to his shot, the shot's speed, and how
/// near it must pass the rider's chest to hit.
pub const SHOT_AFTER: u32 = 40;
pub const SHOT_SPEED: f32 = 24.;
pub const SHOT_REACH: f32 = 0.55;
/// A fuse's hidden health, the beam hits in a row that light it, and the
/// longest gap between hits that still counts as held.
const FUSE_HP: i16 = 1000;
pub const FUSE_HITS: u8 = 12;
const FUSE_GAP: u8 = 7;

/// A speed gate: an arch that counts only when ridden through at `speed`
/// or faster.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gate {
    pub section: u8,
    /// The middle of the arch's foot, on the line.
    pub at: Vec3,
    pub dir: Vec3,
    /// Half its span.
    pub half: f32,
    pub along: f32,
    pub speed: f32,
}
/// A gate as the run has met it, with the speed in tenths of a m/s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GateState {
    Waiting,
    Made { at: u32, tenths: u16 },
    Slow { at: u32, tenths: u16 },
}
/// A medal for a run, a drill or the run's momentum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Medal {
    Bronze,
    Silver,
    Gold,
}
impl Medal {
    /// The medal for a share of the best: half, seven tenths or 85%.
    pub fn of(share: f32) -> Option<Self> {
        if share >= 0.85 {
            Some(Self::Gold)
        } else if share >= 0.7 {
            Some(Self::Silver)
        } else if share >= 0.5 {
            Some(Self::Bronze)
        } else {
            None
        }
    }
    /// The medal for a share of a run spent at a gallop: half, 65%, 80%.
    pub fn momentum(share: f32) -> Option<Self> {
        if share >= 0.8 {
            Some(Self::Gold)
        } else if share >= 0.65 {
            Some(Self::Silver)
        } else if share >= 0.5 {
            Some(Self::Bronze)
        } else {
            None
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Bronze => "BRONZE",
            Self::Silver => "SILVER",
            Self::Gold => "GOLD",
        }
    }
}

/// How hard a course run is: what the rockfalls and gates ask, how much
/// rock a bird can hit before it crashes, and how long targets stand.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Rookie,
    #[default]
    Club,
    Pro,
}
impl Level {
    pub const ALL: [Self; 3] = [Self::Rookie, Self::Club, Self::Pro];
    pub fn label(self) -> &'static str {
        match self {
            Self::Rookie => "Rookie",
            Self::Club => "Club",
            Self::Pro => "Pro",
        }
    }
}
/// A twist on a course run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunTwist {
    #[default]
    None,
    /// The laser scores nothing: every target is an egg target.
    EggsOnly,
    /// A weak egg on a rockfall blocks the run.
    OneShot,
    /// Any bump or crash ends the run.
    Glass,
}
impl RunTwist {
    pub const ALL: [Self; 4] = [Self::None, Self::EggsOnly, Self::OneShot, Self::Glass];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "No twist",
            Self::EggsOnly => "Eggs only",
            Self::OneShot => "One shot",
            Self::Glass => "Glass bird",
        }
    }
}
/// How two or more riders share a course.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pair {
    /// One team: each target is keyed to one rider, a rockfall wants eggs
    /// from two, and the score is shared.
    #[default]
    Coop,
    /// Each for themselves: any rider may shoot any target, and one keyed
    /// to a rival is a steal.
    Versus,
}
impl Pair {
    pub const ALL: [Self; 2] = [Self::Coop, Self::Versus];
    pub fn label(self) -> &'static str {
        match self {
            Self::Coop => "Co-op",
            Self::Versus => "Versus",
        }
    }
}
/// A course run's level, twist and pair mode, carried in
/// [`Rules::difficulty`] on a course map: the level in the low two bits,
/// the twist in the next two, and versus in bit four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Setup {
    pub level: Level,
    pub twist: RunTwist,
    #[serde(default)]
    pub pair: Pair,
}
impl Setup {
    pub fn from_byte(b: u8) -> Self {
        Self {
            level: Level::ALL[usize::from(b & 3).min(2)],
            twist: RunTwist::ALL[usize::from((b >> 2) & 3)],
            pair: Pair::ALL[usize::from((b >> 4) & 1)],
        }
    }
    pub fn byte(self) -> u8 {
        self.level as u8 | (self.twist as u8) << 2 | (self.pair as u8) << 4
    }
    /// The egg charge, out of [`EGG_FULL`], that breaks `b`.
    pub fn need(self, b: &Boulder) -> u8 {
        let k = match self.level {
            Level::Rookie => 66,
            Level::Club => 83,
            Level::Pro => 100,
        };
        (u32::from(b.charge) * k / 100) as u8
    }
    /// The speed `g` asks.
    pub fn gate_speed(self, g: &Gate) -> f32 {
        g.speed
            - match self.level {
                Level::Rookie => 3.,
                Level::Club => 1.5,
                Level::Pro => 0.,
            }
    }
    /// Speed lost in one tick that makes a bump a crash.
    pub fn crash_loss(self) -> f32 {
        match self.level {
            Level::Rookie => 8.,
            Level::Club => 7.,
            Level::Pro => CRASH_LOSS,
        }
    }
    /// How long `t` stands, in ticks.
    pub fn up(self, t: &Target) -> u32 {
        let k = match self.level {
            Level::Rookie => 130,
            Level::Club => 110,
            Level::Pro => 100,
        };
        u32::from(t.up) * k / 100
    }
}

/// How much of its speed a bird keeps each tick on slow ground. With
/// forward held a galloping bird ploughs through still over a trot; a slow
/// one bogs down to a walk.
pub const MUD_KEEP: f32 = 0.9925;
/// Speed lost in one tick that makes a bump a crash: the bird stumbles to
/// [`CRASH_KEEP`] of its speed and the egg in hand loses its charge.
pub const CRASH_LOSS: f32 = 6.;
pub const CRASH_KEEP: f32 = 0.3;
/// Ticks of scraping along rock that count as a bump.
pub const SCRAPE_TICKS: u8 = 15;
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
    /// Speed gates made, of the gates met.
    pub gates_made: u8,
    pub gates: u8,
    /// Prospectors shot.
    pub innocents: u8,
    /// Hard hits: walls or rocks met near a gallop.
    pub crashes: u8,
    /// Bumps that were rubbing along rock.
    pub scrapes: u8,
    /// Fuses lit, shots fired at the rider and shots that hit.
    pub fuses: u8,
    pub shots: u8,
    pub shot_hits: u8,
}
impl GalleryStats {
    /// The share of the run at a gallop (beam speed or faster).
    pub fn momentum(&self) -> f32 {
        self.fast_ticks as f32 / self.ticks.max(1) as f32
    }
    /// The targets there are to hit: prospectors aren't.
    pub fn scoring_targets(&self) -> u16 {
        self.section_targets.iter().map(|&n| u16::from(n)).sum()
    }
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

/// One rider's run on a course: their progress, measures and fate. A solo
/// run has one; couch riders have one each.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Lane {
    id: u64,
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
    gates: Vec<GateState>,
    /// The rockfall that ended the run, if one did.
    blocked_by: Option<u8>,
    stats: GalleryStats,
    last_speed: f32,
    bump_cooldown: u8,
    /// Ticks of rubbing along rock with forward held.
    scrape_ticks: u8,
    /// The tick of the last crash; 0 for none.
    crashed_at: u32,
    /// A glass bird broke: the run is over.
    shattered: bool,
    /// The storm caught the rider.
    caught: bool,
    /// The tick a shot last hit the rider; 0 for none.
    stung_at: u32,
    /// Targets keyed to a rival that this rider shot first (versus).
    steals: u8,
    /// Ticks riding in another rider's slipstream.
    draft_ticks: u32,
    /// Riding in a slipstream this tick.
    drafting: bool,
}
impl Lane {
    fn new(l: &Layout, id: u64) -> Self {
        let mut stats = GalleryStats::default();
        for t in l.targets.iter().filter(|t| !t.kind.innocent()) {
            stats.section_targets[usize::from(t.section - 1)] += 1;
            stats.drill_targets[t.drill as usize] += 1;
        }
        Self {
            id,
            best: -l.run_up,
            along: -l.run_up,
            lap: if l.closed() { -1 } else { 0 },
            near: spawn_point(l) as u16,
            started: 0,
            finished: 0,
            gates: vec![GateState::Waiting; l.gates.len()],
            blocked_by: None,
            stats,
            last_speed: 0.,
            bump_cooldown: 0,
            scrape_ticks: 0,
            crashed_at: 0,
            shattered: false,
            caught: false,
            stung_at: 0,
            steals: 0,
            draft_ticks: 0,
            drafting: false,
        }
    }

    /// Follow the rider along the line. Only points near the last one are
    /// searched, so the crossing of the eight can't swap diagonals, and a
    /// rider far off the line keeps the progress they had.
    fn track(&mut self, l: &Layout, pos: Vec3) -> f32 {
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

    fn running(&self) -> bool {
        self.started != 0 && self.finished == 0
    }
}

/// The course state, in the checkpoint: the world every rider shares, and a
/// lane for each rider.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Course {
    map: ArenaId,
    targets: Vec<TargetState>,
    boulders: Vec<BoulderState>,
    /// The newest field object already looked at for rockfall hits.
    seen: u32,
    /// The target each pool seat shows.
    slots: [Option<u16>; POOL as usize],
    setup: Setup,
    shots: Vec<Shot>,
    /// Beam hits in a row on each target, and ticks since the last.
    burns: Vec<u8>,
    gaps: Vec<u8>,
    /// The dust storm's place on the line, once it has risen.
    chase_at: Option<f32>,
    /// Runs started since the course was set up.
    runs: u16,
    /// The riders' lanes, in seat order.
    lanes: Vec<Lane>,
    /// The rider whose shot last landed on each target.
    hit_by: Vec<u64>,
    /// Co-op: the first egg on each rockfall from a rider, waiting for a
    /// second rider's.
    first_egg: Vec<Option<(u64, u32)>>,
}
impl Course {
    pub(crate) fn new(map: ArenaId, setup: Setup) -> Self {
        let l = layout(map);
        Self {
            map: l.map,
            targets: vec![TargetState::Waiting; l.targets.len()],
            boulders: vec![BoulderState::Waiting; l.boulders.len()],
            seen: 0,
            slots: [None; POOL as usize],
            setup,
            shots: Vec::new(),
            burns: vec![0; l.targets.len()],
            gaps: vec![0; l.targets.len()],
            chase_at: None,
            runs: 0,
            lanes: Vec::new(),
            hit_by: vec![0; l.targets.len()],
            first_egg: vec![None; l.boulders.len()],
        }
    }

    fn lane_index(&self, id: u64) -> Option<usize> {
        self.lanes.iter().position(|lane| lane.id == id)
    }

    /// The lane target `index` is keyed to, when riders share the course.
    fn owner(&self, index: usize) -> Option<usize> {
        key_of(layout(self.map), index, self.lanes.len())
    }

    /// The furthest any rider has come, and whether any run is under way.
    fn leader(&self) -> (f32, bool) {
        let best = self
            .lanes
            .iter()
            .map(|lane| lane.best)
            .fold(f32::MIN, f32::max);
        (best, self.lanes.iter().any(Lane::running))
    }

    /// Every rider's run is over (and there is one).
    fn all_finished(&self) -> bool {
        !self.lanes.is_empty() && self.lanes.iter().all(|lane| lane.finished != 0)
    }

    pub(crate) fn view(&self, tick: u32, id: Option<u64>) -> GalleryView {
        let l = layout(self.map);
        let you = id.and_then(|id| self.lane_index(id)).unwrap_or(0);
        let fresh = Lane::new(l, id.unwrap_or(0));
        let lane = self.lanes.get(you).unwrap_or(&fresh);
        let mut view = GalleryView {
            map: self.map,
            tick,
            along: lane.along,
            best: lane.best,
            started: (lane.started != 0).then_some(lane.started),
            finished: (lane.finished != 0).then_some(lane.finished),
            targets: self.targets.clone(),
            boulders: self.boulders.clone(),
            gates: lane.gates.clone(),
            blocked_by: lane.blocked_by,
            crashed_at: (lane.crashed_at != 0).then_some(lane.crashed_at),
            setup: self.setup,
            shattered: lane.shattered,
            shots: self.shots.clone(),
            burns: self.burns.clone(),
            chase_at: self.chase_at,
            caught: lane.caught,
            stung_at: (lane.stung_at != 0).then_some(lane.stung_at),
            stats: lane.stats,
            runs: self.runs,
            you: you as u8,
            riders: Vec::new(),
            steals: lane.steals,
            drafting: lane.drafting,
            draft_ticks: lane.draft_ticks,
        };
        if self.lanes.len() > 1 {
            view.riders = self
                .lanes
                .iter()
                .map(|other| {
                    let mut v = view.clone();
                    v.riders.clear();
                    v.along = other.along;
                    v.best = other.best;
                    v.started = (other.started != 0).then_some(other.started);
                    v.finished = (other.finished != 0).then_some(other.finished);
                    v.blocked_by = other.blocked_by;
                    v.shattered = other.shattered;
                    v.caught = other.caught;
                    v.stats = other.stats;
                    v.steals = other.steals;
                    RiderLine {
                        id: other.id,
                        along: other.along,
                        score: v.own_score(),
                        finished: other.finished != 0,
                        cleared: v.cleared(),
                    }
                })
                .collect();
        }
        view
    }
}

/// The lane target `index` is keyed to with `lanes` riders: none alone, and
/// prospectors and fuses belong to everyone.
pub fn key_of(l: &Layout, index: usize, lanes: usize) -> Option<usize> {
    let t = l.targets.get(index)?;
    if lanes < 2 || t.kind.innocent() || t.kind == TargetKind::Fuse {
        return None;
    }
    // Alternate down the course, counting only keyed targets.
    let n = l.targets[..index]
        .iter()
        .filter(|t| !t.kind.innocent() && t.kind != TargetKind::Fuse)
        .count();
    Some(n % lanes)
}

/// Another rider on the course, as the scoreboard sees them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RiderLine {
    pub id: u64,
    pub along: f32,
    pub score: i32,
    pub finished: bool,
    pub cleared: bool,
}

/// Points for a steal in versus.
pub const STEAL_POINTS: i32 = 50;
/// A slipstream: up to this far behind another rider, and this far to the
/// side of their track.
pub const DRAFT_BEHIND: f32 = 12.;
pub const DRAFT_SIDE: f32 = 2.5;
/// Extra pull in a slipstream, m/s², up to a gallop.
pub const DRAFT_PULL: f32 = 4.;
/// Co-op: the second rider's egg must land within this many ticks of the
/// first, and each needs this share of a lone rider's charge.
pub const PAIR_WINDOW: u32 = 180;
pub const PAIR_SHARE: u32 = 70;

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
    pub gates: Vec<GateState>,
    /// The rockfall that ended the run, if one did.
    pub blocked_by: Option<u8>,
    /// The tick of the last crash, if there was one.
    pub crashed_at: Option<u32>,
    pub setup: Setup,
    /// A glass bird broke: the run ended on a bump.
    pub shattered: bool,
    /// Feds' shots in the air.
    pub shots: Vec<Shot>,
    /// Beam hits in a row on each target: a fuse lights at [`FUSE_HITS`].
    pub burns: Vec<u8>,
    /// The dust storm's place on the line, once it has risen.
    pub chase_at: Option<f32>,
    /// The storm caught the rider.
    pub caught: bool,
    /// The tick a shot last hit the rider.
    pub stung_at: Option<u32>,
    pub stats: GalleryStats,
    /// Counts up with each retry, so a presentation can tell runs apart.
    pub runs: u16,
    /// This rider's lane, when riders share the course.
    pub you: u8,
    /// Every rider on a shared course, in lane order; empty alone.
    pub riders: Vec<RiderLine>,
    /// Targets keyed to a rival this rider shot first (versus).
    pub steals: u8,
    /// Riding in another's slipstream now, and ticks of it this run.
    pub drafting: bool,
    pub draft_ticks: u32,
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
        self.finished.is_some() && self.blocked_by.is_none() && !self.shattered && !self.caught
    }
    /// The best score a run could make: every target, rockfall and gate,
    /// and on a course with a par, a fast finish.
    pub fn top_score(&self) -> i32 {
        let l = self.layout();
        let par = l.par.map_or(0., |p| p * 10. * 0.4) as i32;
        let clear = if l.boulders.is_empty() { 0 } else { 1000 };
        let fuses = l
            .targets
            .iter()
            .filter(|t| t.kind == TargetKind::Fuse)
            .count() as i32;
        fuses * 100
            + i32::from(self.stats.scoring_targets()) * 100
            + l.boulders.len() as i32 * 300
            + l.gates.len() as i32 * 150
            + clear
            + par
    }
    /// The run's medal: none unless the run got to the end.
    pub fn medal(&self) -> Option<Medal> {
        if !self.cleared() {
            return None;
        }
        Medal::of(self.score() as f32 / self.top_score().max(1) as f32)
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
    /// Headline score: 100 a hit, 300 a rockfall broken, 150 a speed gate
    /// made, 1000 for getting down a course with rockfalls, a time bonus on
    /// a course with a par, less 25 a bump, 150 a crash and 200 a
    /// prospector shot.
    /// The score to show: this rider's own, or in co-op the team's.
    pub fn score(&self) -> i32 {
        if self.riders.len() > 1 && self.setup.pair == Pair::Coop {
            return self.riders.iter().map(|r| r.score).sum();
        }
        self.own_score()
    }
    /// The egg charge this rider's egg needs on `b`: in co-op, each of two
    /// riders' eggs needs only a share of it.
    pub fn egg_need(&self, b: &Boulder) -> u8 {
        let need = u32::from(self.setup.need(b));
        if self.shared() && self.setup.pair == Pair::Coop {
            (need * PAIR_SHARE / 100) as u8
        } else {
            need as u8
        }
    }
    /// Riders sharing the course.
    pub fn shared(&self) -> bool {
        self.riders.len() > 1
    }
    /// The lane target `index` is keyed to on a shared course.
    pub fn key(&self, index: usize) -> Option<usize> {
        key_of(self.layout(), index, self.riders.len())
    }
    /// This rider's own points.
    pub fn own_score(&self) -> i32 {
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
        i32::from(self.stats.hits) * 100
            + i32::from(self.stats.smashed) * 300
            + i32::from(self.stats.gates_made) * 150
            + i32::from(self.stats.fuses) * 100
            - i32::from(self.stats.shot_hits) * 75
            + cleared
            + time
            - i32::from(self.stats.bumps) * 25
            - i32::from(self.stats.crashes) * 150
            - i32::from(self.stats.innocents) * 200
            + i32::from(self.steals) * STEAL_POINTS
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
            // Up to four riders share a course on one screen.
            seats: POOL + 4,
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
        Slot::default(),
    ];
    r
}

/// A pool seat waiting out of sight.
/// Where rider `place` of `count` starts, across the line from the spawn.
fn side_by_side(map: ArenaId, place: usize, count: usize) -> Vec3 {
    if count < 2 {
        return Vec3::ZERO;
    }
    let (_, dir) = layout(map).on_line(-layout(map).run_up);
    let across = Vec3::new(dir.z, 0., -dir.x);
    across * ((place as f32 - (count - 1) as f32 / 2.) * 3.)
}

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
    /// The course as the first rider sees it.
    pub fn gallery_view(&self) -> Option<GalleryView> {
        self.gallery
            .as_ref()?
            .as_ref()
            .map(|c| c.view(self.tick_no, None))
    }
    /// The course as rider `id` sees it.
    pub fn gallery_view_for(&self, id: u64) -> Option<GalleryView> {
        self.gallery
            .as_ref()?
            .as_ref()
            .map(|c| c.view(self.tick_no, Some(id)))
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
        let Some(t) = target
            .checked_sub(POOL_FIRST)
            .and_then(|slot| course.slots.get(slot as usize).copied().flatten())
            .map(|index| &layout(course.map).targets[usize::from(index)])
        else {
            return false;
        };
        weapon != Weapon::Egg
            && (t.egg || (course.setup.twist == RunTwist::EggsOnly && t.kind != TargetKind::Fuse))
    }
    /// Co-op keys: a target keyed to one rider takes no hits from another.
    /// Otherwise the shot counts, and the course notes whose it was.
    pub(super) fn gallery_hit(&mut self, owner: u64, target: u64) -> bool {
        let Some(Some(course)) = &mut self.gallery else {
            return true;
        };
        let Some(index) = target
            .checked_sub(POOL_FIRST)
            .and_then(|slot| course.slots.get(slot as usize).copied().flatten())
            .map(usize::from)
        else {
            return true;
        };
        if course.setup.pair == Pair::Coop
            && let Some(key) = course.owner(index)
            && course.lane_index(owner) != Some(key)
        {
            return false;
        }
        course.hit_by[index] = owner;
        true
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
        *course = Course::new(course.map, course.setup);
        course.runs = runs;
        // Everyone on the course goes back to the start, side by side.
        let riders: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| !s.bot)
            .map(|(&rider, _)| rider)
            .collect();
        let _ = id;
        for seat in self.seats.values_mut() {
            if seat.bot {
                park(&mut seat.r);
            }
        }
        for (place, &rider) in riders.iter().enumerate() {
            let Some(seat) = self.seats.get_mut(&rider) else {
                continue;
            };
            let (livery, prev, ack, score) = (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score);
            seat.r = start_rider(self.rules.map, Rider::spawn(rider, 0));
            seat.r.pos += side_by_side(self.rules.map, place, riders.len());
            // Keep the held buttons, so a held Retry fires once.
            (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score) = (livery, prev, ack, score);
            seat.r.spawn_tick = self.tick_no;
            seat.r.spawn_yaw = seat.r.yaw;
        }
        self.field
            .objects
            .retain(|o| !o.kind.is_bird() || !riders.contains(&o.owner));
        self.field
            .objects
            .retain(|o| !matches!(o.kind, ObjectKind::Egg | ObjectKind::Explosion));
    }

    /// One tick of the course: follow each rider, keep their measures,
    /// raise, move and drop the targets, and bring down and break the
    /// rockfalls.
    pub(super) fn step_gallery(&mut self, tick: u32) {
        let Some(Some(course)) = &mut self.gallery else {
            return;
        };
        let l = layout(course.map);
        // A lane for each rider, in seat order; riders who left lose theirs.
        let riders: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| !s.bot)
            .map(|(&id, _)| id)
            .collect();
        course.lanes.retain(|lane| riders.contains(&lane.id));
        for &id in &riders {
            if course.lane_index(id).is_none() {
                course.lanes.push(Lane::new(l, id));
            }
        }
        course.lanes.sort_by_key(|lane| lane.id);
        if course.lanes.is_empty() {
            return;
        }
        let setup = course.setup;
        let shared = course.lanes.len() > 1;
        // Where everyone is, for slipstreams and the feds' aim.
        let places: Vec<(u64, Vec3, Vec3, bool)> = course
            .lanes
            .iter()
            .filter_map(|lane| {
                let r = &self.seats.get(&lane.id)?.r;
                Some((lane.id, r.pos, r.vel, r.hp > 0 && r.dead == 0))
            })
            .collect();
        for lane in &mut course.lanes {
            let Some(seat) = self.seats.get_mut(&lane.id) else {
                continue;
            };
            let r = seat.r;
            lane.drafting = false;
            if r.hp <= 0 || r.dead != 0 {
                continue;
            }
            let distance = lane.track(l, r.pos);
            let running = lane.running();
            if lane.started == 0 && lane.best >= 0. {
                lane.started = tick;
            }
            let mut crashed = false;
            if running {
                let speed = r.vel.with_y(0.).length();
                let s = &mut lane.stats;
                s.ticks += 1;
                s.speed_sum += speed;
                s.slow_ticks += u32::from(speed < PULSE_SPEED);
                s.fast_ticks += u32::from(speed >= BEAM_SPEED);
                if distance > l.track_half {
                    s.off_ticks += 1;
                }
                s.line_error += distance.min(25.);
                lane.bump_cooldown = lane.bump_cooldown.saturating_sub(1);
                let lost = lane.last_speed - speed;
                // Rubbing along the rock: speed bleeding away with forward
                // held, on firm ground. Every quarter second of it is a bump.
                let in_mud = l.mud.iter().any(|m| (m[0]..m[1]).contains(&lane.along));
                if speed > 12.
                    && (0.25..=2.5).contains(&lost)
                    && seat.last.forward > 0
                    && r.grounded
                    && !in_mud
                {
                    lane.scrape_ticks += 1;
                    if lane.scrape_ticks >= SCRAPE_TICKS {
                        lane.scrape_ticks = 0;
                        s.bumps += 1;
                        s.scrapes += 1;
                        if setup.twist == RunTwist::Glass {
                            lane.shattered = true;
                            lane.finished = tick;
                        }
                    }
                }
                // A fed's shot has its own cost: the speed it took is no bump.
                let stung = lane.stung_at != 0 && tick - lane.stung_at <= 2;
                if lost > 2.5 && lane.bump_cooldown == 0 && !stung {
                    if lost >= setup.crash_loss() {
                        s.crashes += 1;
                        crashed = true;
                    } else {
                        s.bumps += 1;
                    }
                    lane.bump_cooldown = 30;
                    if setup.twist == RunTwist::Glass {
                        lane.shattered = true;
                        lane.finished = tick;
                    }
                }
                if lane.best >= l.length {
                    lane.finished = tick;
                }
                // Speed gates count the speed they are ridden through at.
                for (gate, state) in l.gates.iter().zip(lane.gates.iter_mut()) {
                    if *state == GateState::Waiting && lane.best >= gate.along {
                        let tenths = (speed * 10.).round() as u16;
                        s.gates += 1;
                        *state = if speed >= setup.gate_speed(gate) && distance <= gate.half {
                            s.gates_made += 1;
                            GateState::Made { at: tick, tenths }
                        } else {
                            GateState::Slow { at: tick, tenths }
                        };
                    }
                }
                // The storm takes whoever it reaches.
                if let (Some(at), Some(c)) = (course.chase_at, l.chase)
                    && at < c.to
                    && at >= lane.along - 1.
                {
                    lane.caught = true;
                    lane.finished = tick;
                }
                // A slipstream: close behind another rider, on their track.
                if shared && seat.last.forward > 0 && speed > 8. {
                    let ahead = r.vel.with_y(0.).normalize_or_zero();
                    lane.drafting = places.iter().any(|&(other, pos, vel, up)| {
                        let off = (pos - r.pos).with_y(0.);
                        let along = off.dot(ahead);
                        other != lane.id
                            && up
                            && vel.with_y(0.).dot(ahead) > 8.
                            && (1.5..DRAFT_BEHIND).contains(&along)
                            && (off - ahead * along).length() < DRAFT_SIDE
                    });
                    if lane.drafting {
                        lane.draft_ticks += 1;
                        if speed < crate::GALLOP_SPEED {
                            let pull = (DRAFT_PULL * DT).min(crate::GALLOP_SPEED - speed);
                            seat.r.vel += ahead * pull;
                        }
                    }
                }
            }
            lane.last_speed = seat.r.vel.with_y(0.).length();
            if crashed {
                lane.crashed_at = tick;
                seat.r.vel.x *= CRASH_KEEP;
                seat.r.vel.z *= CRASH_KEEP;
                seat.r.kit.charge = 0;
                lane.last_speed *= CRASH_KEEP;
            }
            // Slow ground drags at the bird.
            if running
                && distance <= l.track_half
                && l.mud.iter().any(|m| (m[0]..m[1]).contains(&lane.along))
                && seat.r.grounded
            {
                seat.r.vel.x *= MUD_KEEP;
                seat.r.vel.z *= MUD_KEEP;
            }
        }
        let (best, live) = course.leader();
        // The dust storm rises behind the leader and rolls down the line.
        if let Some(c) = l.chase {
            match course.chase_at {
                None if live && best >= c.from => {
                    course.chase_at = Some(c.from - Chase::BEHIND);
                }
                Some(at) if at < c.to && live => {
                    course.chase_at = Some((at + c.speed_on(setup.level) * DT).min(c.to));
                }
                _ => {}
            }
        }
        // Rockfalls: down as the leader comes, broken by a strong enough egg
        // (in co-op, eggs from two riders), and the end of a run that reaches
        // one standing.
        let mut stops = Vec::new();
        let pairing = shared && setup.pair == Pair::Coop;
        for (index, boulder) in l.boulders.iter().enumerate() {
            match course.boulders[index] {
                BoulderState::Waiting => {
                    if live && best >= boulder.fall {
                        course.boulders[index] = BoulderState::Down {
                            since: tick,
                            weak_at: 0,
                            weak_charge: 0,
                        };
                    }
                }
                BoulderState::Down { since, .. } => {
                    let landed = tick >= since + FALL_TICKS;
                    let mut eggs: Vec<(u8, u64)> = Vec::new();
                    let mut burst = Vec::new();
                    if landed {
                        for o in &mut self.field.objects {
                            let fresh_blast = o.kind == ObjectKind::Explosion && o.id > course.seen;
                            let egg = o.kind == ObjectKind::Egg;
                            if (egg && boulder.contains(o.pos, 0.3))
                                || (fresh_blast && boulder.contains(o.pos, 1.5))
                            {
                                let charge = breakaway::object_charge(o.yaw).unwrap_or(0);
                                eggs.push((charge, o.owner));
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
                    let strongest = eggs.iter().copied().max_by_key(|&(charge, _)| charge);
                    if let Some((charge, owner)) = strongest {
                        let need = setup.need(boulder);
                        let mut smashed = false;
                        let mut owner = owner;
                        if pairing {
                            // Two riders' eggs, each most of a lone egg.
                            let share = (u32::from(need) * PAIR_SHARE / 100) as u8;
                            for &(charge, by) in &eggs {
                                if charge < share {
                                    continue;
                                }
                                match course.first_egg[index] {
                                    Some((first, at))
                                        if first != by && tick - at <= PAIR_WINDOW =>
                                    {
                                        smashed = true;
                                        owner = by;
                                    }
                                    Some((first, at))
                                        if first == by && tick - at <= PAIR_WINDOW => {}
                                    _ => course.first_egg[index] = Some((by, tick)),
                                }
                            }
                        } else {
                            smashed = charge >= need;
                        }
                        let thrower = course.lane_index(owner);
                        if smashed {
                            course.boulders[index] = BoulderState::Smashed { at: tick, charge };
                            if let Some(lane) = thrower.and_then(|i| course.lanes.get_mut(i)) {
                                lane.stats.smashed += 1;
                            }
                            continue;
                        }
                        course.boulders[index] = BoulderState::Down {
                            since,
                            weak_at: tick,
                            weak_charge: charge,
                        };
                        if let Some(lane) = thrower.and_then(|i| course.lanes.get_mut(i)) {
                            lane.stats.weak = lane.stats.weak.saturating_add(1);
                            if setup.twist == RunTwist::OneShot && lane.finished == 0 && !pairing {
                                // One shot: that was the egg.
                                course.boulders[index] = BoulderState::Blocked { at: tick };
                                lane.blocked_by = Some(index as u8);
                                lane.finished = tick;
                                stops.push((lane.id, *boulder));
                                continue;
                            }
                        }
                    }
                    for lane in &mut course.lanes {
                        if lane.finished == 0 && lane.along >= boulder.along - Boulder::DEPTH - 0.6
                        {
                            course.boulders[index] = BoulderState::Blocked { at: tick };
                            lane.blocked_by = Some(index as u8);
                            lane.finished = tick;
                            stops.push((lane.id, *boulder));
                        }
                    }
                }
                BoulderState::Blocked { .. } => {
                    // A pile left standing ends the run of each rider to reach it.
                    for lane in &mut course.lanes {
                        if lane.finished == 0 && lane.along >= boulder.along - Boulder::DEPTH - 0.6
                        {
                            lane.blocked_by = Some(index as u8);
                            lane.finished = tick;
                            stops.push((lane.id, *boulder));
                        }
                    }
                }
                BoulderState::Smashed { .. } => {}
            }
        }
        course.seen = self.field.serial;
        for (id, boulder) in stops {
            if let Some(seat) = self.seats.get_mut(&id) {
                // Stopped dead at the foot of the rocks.
                let back = boulder.at - boulder.dir * (Boulder::DEPTH + 1.2);
                seat.r.pos = Vec3::new(back.x, seat.r.pos.y.max(boulder.at.y + 0.004), back.z);
                seat.r.vel = Vec3::ZERO;
            }
        }
        // Feds' shots fly straight; one that meets a rider's chest (low in
        // a slide, high in a hop) shoves the bird and costs points.
        if !course.shots.is_empty() {
            let chests: Vec<(u64, Vec3)> = course
                .lanes
                .iter()
                .filter_map(|lane| {
                    let r = &self.seats.get(&lane.id)?.r;
                    let low = r.slide > 0 || r.crouched;
                    (r.hp > 0 && r.dead == 0)
                        .then(|| (lane.id, r.pos + Vec3::Y * if low { 0.7 } else { 1.4 }))
                })
                .collect();
            let mut struck = Vec::new();
            course.shots.retain_mut(|shot| {
                shot.pos += shot.vel * DT;
                if let Some(&(id, _)) = chests.iter().find(|(id, chest)| {
                    !struck.contains(id) && shot.pos.distance(*chest) < SHOT_REACH
                }) {
                    struck.push(id);
                    return false;
                }
                tick < shot.until && shot.pos.y > -1.
            });
            for id in struck {
                let (Some(i), Some(seat)) = (course.lane_index(id), self.seats.get_mut(&id)) else {
                    continue;
                };
                let lane = &mut course.lanes[i];
                if lane.finished != 0 {
                    continue;
                }
                lane.stats.shot_hits += 1;
                lane.stung_at = tick;
                seat.r.vel.x *= 0.6;
                seat.r.vel.z *= 0.6;
                if setup.twist == RunTwist::Glass {
                    lane.shattered = true;
                    lane.finished = tick;
                }
            }
        }
        // A blocked pile is a wall: a rider can turn about but not pass.
        for lane in &course.lanes {
            let Some(seat) = self.seats.get_mut(&lane.id) else {
                continue;
            };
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
        let over = course.all_finished();
        for (index, target) in l.targets.iter().enumerate() {
            let section = usize::from(target.section - 1);
            match course.targets[index] {
                TargetState::Waiting => {
                    if !live || best < target.pop {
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
                    seat.r.hp = if target.kind == TargetKind::Fuse {
                        FUSE_HP
                    } else {
                        1
                    };
                    course.burns[index] = 0;
                    course.gaps[index] = FUSE_GAP + 1;
                    course.hit_by[index] = 0;
                    seat.r.dead = 0;
                    seat.r.crouched = !matches!(target.kind, TargetKind::Fed | TargetKind::Miner);
                    seat.r.spawn_tick = tick;
                }
                TargetState::Up { since, seat: slot } => {
                    // From v69 a trot's faint beam is steady too: only a
                    // gallop's lights a fuse, as before.
                    let faint = self.schema >= crate::BEAM_VERSION
                        && self
                            .seats
                            .get(&course.hit_by[index])
                            .is_some_and(|s| s.r.speed() < BEAM_SPEED);
                    let Some(seat) = pool
                        .get(usize::from(slot))
                        .and_then(|id| self.seats.get_mut(id))
                    else {
                        continue;
                    };
                    let hitter = course
                        .lane_index(course.hit_by[index])
                        .or((!shared).then_some(0));
                    if target.kind == TargetKind::Fuse {
                        // A fuse burns only under hits close together: a
                        // held beam, not pulses.
                        if seat.r.hp < FUSE_HP {
                            let held = course.gaps[index] <= FUSE_GAP && !faint;
                            course.burns[index] = if held { course.burns[index] + 1 } else { 1 };
                            course.gaps[index] = 0;
                            seat.r.hp = FUSE_HP;
                            if course.burns[index] >= FUSE_HITS {
                                seat.r.hp = 0;
                                if let Some(lane) = hitter.and_then(|i| course.lanes.get_mut(i)) {
                                    lane.stats.fuses += 1;
                                }
                            }
                        } else {
                            course.gaps[index] = course.gaps[index].saturating_add(1);
                            if course.gaps[index] > FUSE_GAP {
                                course.burns[index] = 0;
                            }
                        }
                    }
                    if seat.r.hp <= 0 {
                        course.targets[index] = TargetState::Hit {
                            at: tick,
                            after: tick - since,
                        };
                        course.slots[usize::from(slot)] = None;
                        let key = course.owner(index);
                        if let Some(i) = hitter {
                            let lane = &mut course.lanes[i];
                            if target.kind.innocent() {
                                lane.stats.innocents += 1;
                            } else if target.kind != TargetKind::Fuse {
                                lane.stats.hits += 1;
                                lane.stats.hit_ticks += tick - since;
                                lane.stats.section_hits[section] += 1;
                                lane.stats.drill_hits[target.drill as usize] += 1;
                                if setup.pair == Pair::Versus && key.is_some_and(|k| k != i) {
                                    lane.steals += 1;
                                }
                            }
                        }
                        park(&mut seat.r);
                    } else if tick - since >= setup.up(target) || over {
                        course.targets[index] = TargetState::Missed { at: tick };
                        course.slots[usize::from(slot)] = None;
                        if !target.kind.innocent() {
                            // Missed by its keyholder, or by everyone.
                            for (i, lane) in course.lanes.iter_mut().enumerate() {
                                if course_key_misses(key_of(l, index, places.len()), i) {
                                    lane.stats.missed += 1;
                                }
                            }
                        }
                        park(&mut seat.r);
                    } else {
                        let now = target.place(tick - since);
                        seat.r.vel = (now - seat.r.pos) * HZ as f32;
                        seat.r.pos = now;
                        if target.shoots && tick - since == SHOT_AFTER && !over {
                            // One shot at where the nearest rider will be.
                            let from = now + Vec3::Y * 1.5;
                            let aim = course
                                .lanes
                                .iter()
                                .filter(|lane| lane.finished == 0)
                                .filter_map(|lane| {
                                    let &(_, pos, vel, up) =
                                        places.iter().find(|p| p.0 == lane.id)?;
                                    up.then_some((lane.along, pos, vel))
                                })
                                .min_by(|a, b| a.1.distance(from).total_cmp(&b.1.distance(from)));
                            if let Some((along, pos, vel)) = aim {
                                // Where the rider will be if they keep to
                                // the line at their speed, ten guesses deep.
                                let speed = vel.with_y(0.).length();
                                let off = pos - l.on_line(along).0;
                                let mut at = pos + Vec3::Y * 1.4;
                                for _ in 0..10 {
                                    let lead = at.distance(from) / SHOT_SPEED;
                                    let (on, _) = l.on_line(along + speed * lead);
                                    at = on
                                        + off.with_y(0.)
                                        + Vec3::Y * (pos.y - on.y).max(0.)
                                        + Vec3::Y * 1.4;
                                }
                                course.shots.push(Shot {
                                    pos: from,
                                    vel: (at - from).normalize_or_zero() * SHOT_SPEED,
                                    until: tick + 150,
                                });
                                for lane in &mut course.lanes {
                                    lane.stats.shots += 1;
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

/// A missed target counts against lane `i`: its keyholder, or everyone when
/// it has no key.
fn course_key_misses(key: Option<usize>, i: usize) -> bool {
    key.is_none_or(|k| k == i)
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

    /// How a test rider rides the gorge with real inputs.
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Riding {
        /// Forward held from start to finish.
        NeverLift,
        /// Eases off for corners the bird can't take at its speed.
        Careful,
    }

    fn wrap(a: f32) -> f32 {
        (a + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI
    }

    /// A rider steering down the Gorge Run with real inputs: aiming at the
    /// nearest target up (never a prospector) with the laser, and lobbing
    /// full eggs at a landed rockfall. Logs are hopped.
    fn drive_gorge(riding: Riding) -> GalleryView {
        drive(&GORGE, &[694., 716.], Setup::default(), riding)
    }

    fn drive(l: &Layout, logs: &[f32], setup: Setup, riding: Riding) -> GalleryView {
        use crate::movement::{ANALOG_MOVEMENT, JUMP, breakaway_turn_rate};
        let mut rules = Rules::course(l.map);
        rules.difficulty = setup.byte();
        let mut g = Game::new(rules, 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        let heading = |v: Vec3| v.x.atan2(v.z);
        for _ in 0..9000 {
            let view = g.gallery_view().unwrap();
            if view.finished.is_some() {
                return view;
            }
            let r = g.seats[&1].r;
            let speed = r.vel.with_y(0.).length();
            let along = view.along;
            // Steer for a point a little way down the line, or the nearest
            // clear one beside it when a rock is in the way.
            let (ahead, dir) = l.on_line(along + 5. + speed * 0.5);
            let across = Vec3::new(dir.z, 0., -dir.x);
            let from = r.pos + Vec3::Y * 0.6;
            let mut weaving = false;
            let ahead = [0., 2.5, -2.5, 5., -5., 7.5, -7.5]
                .iter()
                .map(|o| ahead + across * *o + Vec3::Y * 0.6)
                .enumerate()
                .find(|(_, p)| {
                    l.map
                        .first_hull(from, *p - from, 0.8, 0.5)
                        .is_none_or(|(_, _, h)| {
                            !h.name.starts_with("COL_Rock") && !h.name.starts_with("COL_Stone")
                        })
                })
                .map_or(ahead, |(k, p)| {
                    weaving = k > 0;
                    p
                });
            let want = heading(ahead - r.pos);
            let have = if speed > 1. { heading(r.vel) } else { want };
            let error = wrap(want - have);
            let side = (error * 3.).clamp(-1., 1.);
            // The tightest corner in the next stretch, as radians a metre.
            let bend = (0..8)
                .map(|k| {
                    let a = along + 4. + k as f32 * 4.;
                    let (_, d0) = l.on_line(a);
                    let (_, d1) = l.on_line(a + 4.);
                    wrap(heading(d1) - heading(d0)).abs() / 4.
                })
                .fold(0., f32::max);
            let too_fast =
                speed * bend > breakaway_turn_rate(speed) * 0.92 || (weaving && speed > 16.);
            let forward: i8 = match riding {
                Riding::NeverLift => 127,
                Riding::Careful if too_fast => -127,
                Riding::Careful => 127,
            };
            let eye = r.eye();
            let rock = view.next_boulder().and_then(|(_, b, state)| match state {
                BoulderState::Down { since, .. } if b.along - along < 140. => Some((
                    b,
                    g.tick_no >= since + FALL_TICKS && b.at.distance(eye) < 30.,
                )),
                BoulderState::Waiting if b.along - along < 140. => Some((b, false)),
                _ => None,
            });
            let target = l
                .targets
                .iter()
                .zip(&view.targets)
                .filter(|(t, s)| {
                    !t.egg && !t.kind.innocent() && matches!(s, TargetState::Up { .. })
                })
                .map(|(t, s)| match s {
                    TargetState::Up { since, .. } => t.place(g.tick_no - since) + Vec3::Y * 0.9,
                    _ => unreachable!(),
                })
                .filter(|at| at.distance(eye) < 45.)
                .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)));
            let (aim, fire, slot) = match rock {
                Some((b, reach)) => (
                    b.at + Vec3::Y * 5.,
                    reach && r.kit.charge >= view.setup.need(b) && g.tick_no.is_multiple_of(10),
                    2,
                ),
                None => (target.unwrap_or(eye + r.vel), target.is_some(), 1),
            };
            let aim = (aim - eye).normalize_or_zero();
            // Hold fire with a prospector in the line of it.
            let clear = l
                .targets
                .iter()
                .zip(&view.targets)
                .filter(|(t, _)| t.kind.innocent())
                .filter_map(|(t, s)| match s {
                    TargetState::Up { since, .. } => {
                        Some(t.place(g.tick_no - since) + Vec3::Y * 0.9)
                    }
                    _ => None,
                })
                .all(|m| {
                    let to = m - eye;
                    let along_ray = to.dot(aim);
                    along_ray < 0. || (to - aim * along_ray).length() > 2.5
                });
            let fire = fire && (riding == Riding::NeverLift || clear);
            let log = logs
                .iter()
                .any(|l| (l - along - 2.5..l - along).contains(&(speed * 0.24)));
            let seat = g.seats.get_mut(&1).unwrap();
            seat.last = Input {
                seq: g.tick_no + 1,
                yaw: (aim.x.atan2(aim.z) * 10430.378) as i32 as i16,
                pitch: (aim.y.asin() / std::f32::consts::FRAC_PI_2 * 32768.) as i16,
                buttons: (u8::from(fire) * FIRE) | (u8::from(log) * JUMP),
                forward,
                side: (side * 127.) as i8,
                slot: slot | ANALOG_MOVEMENT,
                ..Input::default()
            };
            step(&mut g);
        }
        panic!("the run never ended: {:?}", g.gallery_view().unwrap().along);
    }

    #[test]
    fn a_setup_rides_in_the_difficulty_byte() {
        for level in Level::ALL {
            for twist in RunTwist::ALL {
                let setup = Setup {
                    level,
                    twist,
                    ..Setup::default()
                };
                assert_eq!(Setup::from_byte(setup.byte()), setup);
            }
        }
        // A plain course keeps the old default: Club, no twist.
        assert_eq!(
            Setup::from_byte(Rules::course(ArenaId::GorgeRun).difficulty),
            Setup::default()
        );
    }

    #[test]
    fn the_level_sets_how_fast_a_rockfall_needs_the_egg() {
        let rookie = Setup {
            level: Level::Rookie,
            twist: RunTwist::None,
            ..Setup::default()
        };
        let pro = Setup {
            level: Level::Pro,
            twist: RunTwist::None,
            ..Setup::default()
        };
        // About 18 m/s breaks them on Rookie; Pro needs the full 22.
        assert!(charge_speed(rookie.need(&GORGE.boulders[0])) < 18.5);
        assert!(ride_gorge_set(19., rookie).cleared());
        let pro_run = ride_gorge_set(19., pro);
        assert_eq!(pro_run.blocked_by, Some(0));
        assert!(pro_run.medal().is_none());
        let gallop = ride_gorge_set(23., pro);
        assert!(gallop.cleared(), "{:?}", gallop.stats);
        // Rockfalls, gates and the clear without a target hit: under half
        // the best, so no medal.
        assert!(gallop.medal().is_none());
        assert_eq!(Medal::of(0.86), Some(Medal::Gold));
        assert_eq!(Medal::of(0.7), Some(Medal::Silver));
        assert_eq!(Medal::momentum(0.66), Some(Medal::Silver));
    }

    #[test]
    fn one_shot_blocks_on_the_first_weak_egg_and_glass_breaks_on_a_bump() {
        let one_shot = Setup {
            level: Level::Pro,
            twist: RunTwist::OneShot,
            ..Setup::default()
        };
        let run = ride_gorge_set(15., one_shot);
        assert_eq!(run.blocked_by, Some(0));
        assert_eq!(run.stats.weak, 1);
        let glass = Setup {
            level: Level::Club,
            twist: RunTwist::Glass,
            ..Setup::default()
        };
        let mut rules = Rules::course(ArenaId::GorgeRun);
        rules.difficulty = glass.byte();
        let mut g = Game::new(rules, 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        // Gallop down the line, then stop dead as if into rock.
        let mut along = -GORGE.run_up;
        for k in 0..400 {
            along += 22. * DT;
            let (pos, dir) = GORGE.on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos + Vec3::Y * 0.004;
            seat.r.vel = if k == 300 { Vec3::ZERO } else { dir * 22. };
            step(&mut g);
        }
        let view = g.gallery_view().unwrap();
        assert!(view.shattered && view.finished.is_some() && !view.cleared());
    }

    #[test]
    fn holding_forward_all_the_way_loses_to_riding_the_corners() {
        let reckless = drive_gorge(Riding::NeverLift);
        let careful = drive_gorge(Riding::Careful);
        let line = |v: &GalleryView| {
            format!(
                "score {} cleared {} hits {} gates {}/{} bumps {} crashes {} momentum {:.0}% blocked {:?}",
                v.score(),
                v.cleared(),
                v.stats.hits,
                v.stats.gates_made,
                v.stats.gates,
                v.stats.bumps,
                v.stats.crashes,
                v.stats.momentum() * 100.,
                v.blocked_by
            )
        };
        eprintln!(
            "never lift: {}\ncareful:    {}",
            line(&reckless),
            line(&careful)
        );
        assert!(careful.cleared(), "{}", line(&careful));
        assert_eq!(careful.stats.innocents, 0);
        assert!(
            careful.score() > reckless.score() + 200,
            "{}\n{}",
            line(&reckless),
            line(&careful)
        );
    }

    /// A rider carried down the Gorge Run at `speed`, egg in hand, lobbing
    /// an egg at each rockfall once it has landed, and at nothing else.
    fn ride_gorge(speed: f32) -> GalleryView {
        ride_gorge_set(speed, Setup::default())
    }

    fn ride_gorge_set(speed: f32, setup: Setup) -> GalleryView {
        ride_course(&GORGE, speed, setup)
    }

    fn ride_course(l: &Layout, speed: f32, setup: Setup) -> GalleryView {
        let mut rules = Rules::course(l.map);
        rules.difficulty = setup.byte();
        let mut g = Game::new(rules, 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        g.seats.get_mut(&1).unwrap().r.kit.selected = 1;
        let mut along = -l.run_up;
        for _ in 0..6000 {
            along += speed * DT;
            let view = g.gallery_view().unwrap();
            if view.finished.is_some() {
                return view;
            }
            let (pos, dir) = l.on_line(along);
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

    /// A Narrows rider teleported down the line at `speed`, until `until`
    /// says stop; `each` sets the input on every tick.
    fn ride_narrows(
        speed: f32,
        mut each: impl FnMut(&GalleryView, &mut Rider, Vec3) -> Input,
        until: impl Fn(&GalleryView) -> bool,
    ) -> GalleryView {
        let mut g = Game::new(Rules::course(ArenaId::Narrows), 5);
        let seat = g.start_seat(1, false);
        g.seats.insert(1, seat);
        let mut along = -NARROWS.run_up;
        for _ in 0..4000 {
            along += speed * DT;
            let view = g.gallery_view().unwrap();
            if until(&view) || view.finished.is_some() {
                return view;
            }
            let (pos, dir) = NARROWS.on_line(along);
            let seat = g.seats.get_mut(&1).unwrap();
            seat.r.pos = pos + Vec3::Y * 0.004;
            seat.r.vel = dir * speed;
            let mut input = each(&view, &mut seat.r, dir);
            input.seq = g.tick_no + 1;
            input.forward = 1;
            seat.last = input;
            step(&mut g);
        }
        g.gallery_view().unwrap()
    }

    fn aim(r: &Rider, at: Vec3) -> (i16, i16) {
        let aim = (at - r.eye()).normalize();
        (
            (aim.x.atan2(aim.z) * 10430.378) as i32 as i16,
            (aim.y.asin() / std::f32::consts::FRAC_PI_2 * 32768.) as i16,
        )
    }

    fn fuse_ride(held: bool) -> GalleryView {
        let fuse = NARROWS
            .targets
            .iter()
            .position(|t| t.kind == TargetKind::Fuse)
            .unwrap();
        let at = NARROWS.targets[fuse].at + Vec3::Y * 0.5;
        let mut ticks = 0u32;
        ride_narrows(
            22.,
            |view, r, dir| {
                let up = matches!(view.targets[fuse], TargetState::Up { .. });
                ticks += u32::from(up);
                let (yaw, pitch) = if up {
                    aim(r, at)
                } else {
                    aim(r, r.eye() + dir)
                };
                let fire = up && (held || ticks.is_multiple_of(20));
                Input {
                    yaw,
                    pitch,
                    buttons: if fire { FIRE } else { 0 },
                    slot: 1,
                    ..Input::default()
                }
            },
            |view| view.along > 390.,
        )
    }

    #[test]
    fn a_fuse_lights_under_a_held_beam_but_not_under_pulses() {
        assert_eq!(fuse_ride(true).stats.fuses, 1);
        assert_eq!(fuse_ride(false).stats.fuses, 0);
    }

    fn gun_line(duck: bool) -> GalleryView {
        ride_narrows(
            18.,
            |view, _, dir| {
                let (yaw, pitch) = ((dir.x.atan2(dir.z) * 10430.378) as i32 as i16, 0);
                Input {
                    yaw,
                    pitch,
                    buttons: if duck && !view.shots.is_empty() {
                        SLIDE
                    } else {
                        0
                    },
                    slot: 2,
                    ..Input::default()
                }
            },
            |view| view.along > 300.,
        )
    }

    #[test]
    fn a_shot_can_be_slid_under() {
        let upright = gun_line(false);
        let ducking = gun_line(true);
        assert!(upright.stats.shots >= 4, "{:?}", upright.stats);
        assert!(upright.stats.shot_hits >= 3, "{:?}", upright.stats);
        assert!(
            ducking.stats.shot_hits < upright.stats.shot_hits,
            "{:?} vs {:?}",
            ducking.stats,
            upright.stats
        );
    }

    #[test]
    fn a_careful_rider_outruns_the_storm_at_every_level() {
        for level in Level::ALL {
            let setup = Setup {
                level,
                twist: RunTwist::None,
                ..Setup::default()
            };
            let view = drive(&NARROWS, &[652.], setup, Riding::Careful);
            assert!(
                view.cleared(),
                "{level:?}: caught {} at {:.0}, storm {:?}, {:?}",
                view.caught,
                view.along,
                view.chase_at,
                view.stats
            );
            eprintln!(
                "{level:?}: {} points in {:.1} s, shot {} of {}, fuses {}",
                view.score(),
                view.elapsed(),
                view.stats.shot_hits,
                view.stats.shots,
                view.stats.fuses
            );
        }
    }

    #[test]
    fn the_storm_catches_a_slow_rider_but_not_a_gallop() {
        let slow = ride_course(&NARROWS, 12., Setup::default());
        assert!(slow.caught, "{:?}", slow.chase_at);
        assert!(!slow.cleared());
        let fast = ride_course(&NARROWS, 23., Setup::default());
        assert!(!fast.caught);
        assert!(fast.cleared(), "{:?} {:?}", fast.boulders, fast.stats);
    }

    /// Two riders teleported abreast down `l` at `speed`; `each` gives
    /// rider `k`'s input from their own view.
    fn ride_two(
        l: &Layout,
        setup: Setup,
        speed: f32,
        mut each: impl FnMut(usize, &GalleryView, &Rider, Vec3) -> Input,
        until: impl Fn(&GalleryView) -> bool,
    ) -> [GalleryView; 2] {
        let mut rules = Rules::course(l.map);
        rules.difficulty = setup.byte();
        let mut g = Game::new(rules, 5);
        for id in [1, 2] {
            let seat = g.start_seat(id, false);
            g.seats.insert(id, seat);
        }
        let mut along = -l.run_up;
        for _ in 0..6000 {
            along += speed * DT;
            let views = [1, 2].map(|id| g.gallery_view_for(id).unwrap());
            if until(&views[0]) || views.iter().all(|v| v.finished.is_some()) {
                return views;
            }
            let (pos, dir) = l.on_line(along);
            let across = Vec3::new(dir.z, 0., -dir.x);
            for (k, id) in [1u64, 2].into_iter().enumerate() {
                let seat = g.seats.get_mut(&id).unwrap();
                seat.r.pos = pos + across * (k as f32 * 4. - 2.) + Vec3::Y * 0.004;
                seat.r.vel = dir * speed;
                let mut input = each(k, &views[k], &seat.r, dir);
                input.seq = g.tick_no + 1;
                input.forward = 1;
                seat.last = input;
            }
            step(&mut g);
        }
        [1, 2].map(|id| g.gallery_view_for(id).unwrap())
    }

    /// Rider `shooter` holds the laser on the gorge's first target.
    fn shoot_first(pair: Pair, shooter: usize) -> [GalleryView; 2] {
        let setup = Setup {
            pair,
            ..Setup::default()
        };
        let at = GORGE.targets[0].at + Vec3::Y * 0.9;
        ride_two(
            &GORGE,
            setup,
            20.,
            |k, view, r, dir| {
                let up = matches!(view.targets[0], TargetState::Up { .. });
                let (yaw, pitch) = if up && k == shooter {
                    aim(r, at)
                } else {
                    aim(r, r.eye() + dir)
                };
                Input {
                    yaw,
                    pitch,
                    buttons: if up && k == shooter { FIRE } else { 0 },
                    slot: 1,
                    ..Input::default()
                }
            },
            |view| {
                !matches!(
                    view.targets[0],
                    TargetState::Waiting | TargetState::Up { .. }
                )
            },
        )
    }

    #[test]
    fn co_op_keys_a_target_to_one_rider_and_versus_lets_a_rival_steal_it() {
        assert_eq!(key_of(&GORGE, 0, 2), Some(0));
        assert_eq!(key_of(&GORGE, 0, 1), None);
        // Co-op: the first target is rider one's; rider two's beam does nothing.
        let [one, two] = shoot_first(Pair::Coop, 1);
        assert!(
            matches!(one.targets[0], TargetState::Missed { .. }),
            "{:?}",
            one.targets[0]
        );
        assert_eq!(two.stats.hits, 0);
        assert!(one.shared() && two.shared());
        assert_eq!(one.you, 0);
        assert_eq!(two.you, 1);
        // Its keyholder can.
        let [one, _] = shoot_first(Pair::Coop, 0);
        assert!(matches!(one.targets[0], TargetState::Hit { .. }));
        assert_eq!(one.stats.hits, 1);
        assert_eq!(one.steals, 0);
        // Versus: rider two takes it, and it is a steal.
        let [one, two] = shoot_first(Pair::Versus, 1);
        assert!(matches!(two.targets[0], TargetState::Hit { .. }));
        assert_eq!((two.stats.hits, two.steals), (1, 1));
        assert_eq!(two.own_score() - one.own_score(), 100 + STEAL_POINTS);
        // Co-op shows the team's score to both, versus each their own.
        let [one, two] = shoot_first(Pair::Coop, 0);
        assert_eq!(one.score(), two.score());
        assert_eq!(one.score(), one.riders.iter().map(|r| r.score).sum::<i32>());
    }

    /// Both riders lob charged eggs at the first rockfall, or only rider one.
    fn pair_rockfall(both: bool) -> [GalleryView; 2] {
        ride_two(
            &GORGE,
            Setup::default(),
            23.,
            |k, view, r, dir| {
                let eye = r.eye();
                let shot = view.next_boulder().and_then(|(_, b, state)| match state {
                    BoulderState::Down { since, .. }
                        if view.tick >= since + FALL_TICKS && b.at.distance(eye) < 30. =>
                    {
                        Some(b.at + Vec3::Y * 5.)
                    }
                    _ => None,
                });
                let (yaw, pitch) = aim(r, shot.unwrap_or(eye + dir));
                let throw = shot.is_some() && (both || k == 0) && view.tick.is_multiple_of(20);
                Input {
                    yaw,
                    pitch,
                    buttons: if throw { FIRE } else { 0 },
                    slot: 2,
                    ..Input::default()
                }
            },
            |view| view.blocked_by.is_some() || view.stats.smashed > 0 || view.along > 340.,
        )
    }

    #[test]
    fn a_co_op_rockfall_wants_eggs_from_both_riders() {
        let [one, two] = pair_rockfall(false);
        assert!(
            !matches!(one.boulders[0], BoulderState::Smashed { .. }),
            "{:?}",
            one.boulders[0]
        );
        assert!(one.stats.weak >= 1);
        let _ = two;
        let [one, two] = pair_rockfall(true);
        assert!(
            matches!(one.boulders[0], BoulderState::Smashed { .. }),
            "{:?}",
            one.boulders[0]
        );
        assert_eq!(one.stats.smashed + two.stats.smashed, 1);
    }

    #[test]
    fn a_rider_close_behind_another_is_pulled_along() {
        let mut g = Game::new(Rules::course(ArenaId::GorgeRun), 5);
        for id in [1, 2] {
            let seat = g.start_seat(id, false);
            g.seats.insert(id, seat);
        }
        // Walk both down the line, so the course follows them.
        let mut along = -GORGE.run_up;
        while along < 114. {
            along += 1.5;
            for (id, ahead) in [(1u64, 6.), (2, 0.)] {
                let (pos, dir) = GORGE.on_line(along + ahead);
                let seat = g.seats.get_mut(&id).unwrap();
                seat.r.pos = pos + Vec3::Y * 0.004;
                seat.r.vel = dir * 16.;
                seat.last = Input {
                    seq: g.tick_no + 1,
                    ..Input::default()
                };
            }
            step(&mut g);
        }
        // On the canyon floor, rider two six metres behind rider one.
        let (front, dir) = GORGE.on_line(120.);
        let (back, _) = GORGE.on_line(114.);
        for (id, pos) in [(1, front), (2, back)] {
            let seat = g.seats.get_mut(&id).unwrap();
            seat.r.pos = pos + Vec3::Y * 0.004;
            seat.r.vel = dir * 16.;
            seat.r.yaw = (dir.x.atan2(dir.z) * 10430.378) as i32 as i16;
        }
        for _ in 0..20 {
            for id in [1u64, 2] {
                let seat = g.seats.get_mut(&id).unwrap();
                seat.last = Input {
                    seq: g.tick_no + 1,
                    yaw: seat.r.yaw,
                    forward: 1,
                    ..Input::default()
                };
            }
            step(&mut g);
        }
        let one = g.gallery_view_for(1).unwrap();
        let two = g.gallery_view_for(2).unwrap();
        assert!(
            two.draft_ticks > 10,
            "{} {}",
            two.draft_ticks,
            one.draft_ticks
        );
        assert_eq!(one.draft_ticks, 0);
        let speed = |id: u64| g.seats[&id].r.vel.with_y(0.).length();
        assert!(speed(2) > speed(1) + 0.5, "{} vs {}", speed(2), speed(1));
    }

    #[test]
    fn a_retry_puts_both_riders_back_side_by_side() {
        let mut g = Game::new(Rules::course(ArenaId::GorgeRun), 5);
        for id in [1, 2] {
            let seat = g.start_seat(id, false);
            g.seats.insert(id, seat);
        }
        g.reset_gallery(1);
        let (a, b) = (g.seats[&1].r.pos, g.seats[&2].r.pos);
        assert!((a.distance(b) - 3.).abs() < 0.01, "{a} {b}");
        let (spawn, _) = GORGE.on_line(-GORGE.run_up);
        assert!(((a + b) / 2.).with_y(0.).distance(spawn.with_y(0.)) < 1.);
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
        one_way_and_walled(&GORGE);
    }

    #[test]
    fn the_narrows_line_runs_one_way_clear_of_the_walls() {
        one_way_and_walled(&NARROWS);
        assert!(NARROWS.chase.is_some());
        assert!(NARROWS.targets.iter().any(|t| t.shoots));
        assert_eq!(
            NARROWS
                .targets
                .iter()
                .filter(|t| t.kind == TargetKind::Fuse)
                .count(),
            2
        );
    }

    fn one_way_and_walled(l: &Layout) {
        let map = l.map;
        assert!(!l.closed());
        assert!(
            l.line.windows(2).all(|w| w[1][3] > w[0][3]),
            "the line runs forward"
        );
        for t in l.targets {
            assert!(t.pop > 0. && t.pop < l.length, "{t:?}");
            assert!((1..=l.sections.len() as u8).contains(&t.section));
        }
        for b in l.boulders {
            assert!(b.fall < b.along - 40., "a rockfall needs a run-up: {b:?}");
        }
        // Along the line, a metre and a half up, nothing stands in the way
        // but the rocks of the rock garden.
        for w in l.line.windows(2) {
            let a = Vec3::new(w[0][0], w[0][1] + 1.5, w[0][2]);
            let b = Vec3::new(w[1][0], w[1][1] + 1.5, w[1][2]);
            if let Some((_, _, hull)) = map.first_hull(a, b - a, 0.45, 0.4) {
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
            l.line
                .iter()
                .map(|p| (q.x - p[0]).hypot(q.z - p[2]))
                .fold(f32::MAX, f32::min)
        };
        for p in l.line.iter().step_by(4) {
            let from = Vec3::new(p[0], p[1] + 1.5, p[2]);
            for k in 0..16 {
                let a = k as f32 * std::f32::consts::TAU / 16.;
                let ray = Vec3::new(a.sin(), 0., a.cos()) * 70.;
                let reach = map.trace(from, ray, 0.45, 0.4).map_or(1., |(t, _)| t);
                for step in 0..=35 {
                    let q = from + ray * (reach * step as f32 / 35.);
                    assert!(from_line(q) < 40., "a way out at {p:?}, heading {k}/16");
                }
            }
        }
        // The floor is under every point of the line.
        for p in l.line {
            let top = Vec3::new(p[0], p[1] + 3., p[2]);
            let hit = map.first_hull(top, Vec3::Y * -6., 0.3, 0.3);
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
