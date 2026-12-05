//! The Gallop Gallery (v55): a practice assault course for comparing
//! Breakaway steering. A figure of eight, two laps, the same pop-up targets
//! at the same places every run, so one run can be set against another.
//!
//! - It runs on Breakaway's riding and laser rules, without the EMP, crates
//!   or bots that think: practice rules otherwise.
//! - The rider spawns on the south lobe, standing, [`course::RUN_UP`] metres
//!   before the timing gate; the clock starts at the gate and stops there
//!   two laps later.
//! - Each target is a seat from a small pool of parked bots, crouched so its
//!   body is about a metre tall. It pops up as the rider's progress along
//!   the line passes its mark, stays up for its time, and a hit from any
//!   weapon knocks it down. The ordinary shot code decides hits.
//! - Retry (the practice reset) puts everything back to the start.
use super::*;

#[path = "gallery_course.rs"]
pub mod course;

/// The first rules version with the Gallery.
pub const GALLERY_VERSION: u8 = 55;
/// Target seats; the most targets up at once.
pub const POOL: u8 = 10;
/// Half the width of the painted track.
pub const TRACK_HALF: f32 = 7.;
/// Laps in a run.
pub const LAPS: f32 = 2.;
/// Eggs in the launcher at the start of a run.
const EGGS: u8 = 30;
/// Where parked targets wait, out of sight under the floor.
const PARK: Vec3 = Vec3::new(0., -40., 0.);

/// Weapon pads, tucked in the corners away from the course: the rider
/// carries the launcher from the start.
pub const PADS: [(Item, Vec3); 9] = {
    let mut pads = crate::PADS;
    let spots = [
        [-64., 0., -105.],
        [-60., 0., -105.],
        [-64., 0., -101.],
        [64., 0., -105.],
        [60., 0., -105.],
        [64., 0., 105.],
        [60., 0., 105.],
        [-64., 0., 105.],
        [-60., 0., 105.],
    ];
    let mut i = 0;
    while i < 9 {
        pads[i].1 = Vec3::from_array(spots[i]);
        i += 1;
    }
    pads
};
/// Signs along the fence.
pub const SIGNS: [Vec3; 6] = [
    Vec3::new(-66., 1.9, -80.),
    Vec3::new(-66., 1.9, 0.),
    Vec3::new(-66., 1.9, 80.),
    Vec3::new(66., 1.9, -80.),
    Vec3::new(66., 1.9, 0.),
    Vec3::new(66., 1.9, 80.),
];

/// One pop-up target, as generated into [`course::TARGETS`].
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
    /// Ticks off the painted track, and the summed distance from the line.
    pub off_ticks: u32,
    pub line_error: f32,
    /// Sudden losses of speed: walls, blocks, a bad landing.
    pub bumps: u16,
    pub speed_sum: f32,
    pub ticks: u32,
    /// Hits by section, and targets by section.
    pub section_hits: [u8; 12],
    pub section_targets: [u8; 12],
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
    /// Furthest progress this run, metres from the gate (negative on the run-up).
    best: f32,
    /// Progress now.
    along: f32,
    /// Laps of the line wrapped, from -1 at the spawn.
    lap: i8,
    /// The line point nearest the rider last tick.
    near: u16,
    started: u32,
    finished: u32,
    targets: Vec<TargetState>,
    /// The target each pool seat shows.
    slots: [Option<u16>; POOL as usize],
    stats: GalleryStats,
    last_speed: f32,
    bump_cooldown: u8,
    /// Runs started since the course was set up.
    runs: u16,
}
impl Course {
    pub(crate) fn new() -> Self {
        let mut stats = GalleryStats::default();
        for t in course::TARGETS {
            stats.section_targets[usize::from(t.section - 1)] += 1;
        }
        Self {
            best: -course::RUN_UP,
            along: -course::RUN_UP,
            lap: -1,
            near: spawn_point() as u16,
            started: 0,
            finished: 0,
            targets: vec![TargetState::Waiting; course::TARGETS.len()],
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
        let n = course::LINE.len() as i32;
        let mut best: Option<(f32, f32, i32)> = None;
        for k in -10..=36 {
            let i = (i32::from(self.near) + k).rem_euclid(n);
            let [ax, az, along] = course::LINE[i as usize];
            let [bx, bz, _] = course::LINE[((i + 1) % n) as usize];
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
        let before = self.along - f32::from(self.lap) * course::LAP;
        if lap_along - before < -course::LAP / 2. {
            self.lap += 1;
        } else if lap_along - before > course::LAP / 2. {
            self.lap -= 1;
        }
        self.near = i as u16;
        self.along = f32::from(self.lap) * course::LAP + lap_along;
        self.best = self.best.max(self.along);
        distance
    }

    pub(crate) fn view(&self, tick: u32) -> GalleryView {
        GalleryView {
            tick,
            along: self.along,
            best: self.best,
            started: (self.started != 0).then_some(self.started),
            finished: (self.finished != 0).then_some(self.finished),
            targets: self.targets.clone(),
            stats: self.stats,
            runs: self.runs,
        }
    }
}

/// The course as a presentation sees it. Not sent: an in-process frame
/// fills it from the game; the Gallery is a single-player practice.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GalleryView {
    pub tick: u32,
    pub along: f32,
    pub best: f32,
    pub started: Option<u32>,
    pub finished: Option<u32>,
    pub targets: Vec<TargetState>,
    pub stats: GalleryStats,
    /// Counts up with each retry, so a presentation can tell runs apart.
    pub runs: u16,
}
impl GalleryView {
    /// Seconds on the clock.
    pub fn elapsed(&self) -> f32 {
        match (self.started, self.finished) {
            (Some(s), Some(f)) => (f - s) as f32 * DT,
            (Some(s), None) => self.tick.saturating_sub(s) as f32 * DT,
            _ => 0.,
        }
    }
    /// The run's length, in metres from the gate.
    pub fn length() -> f32 {
        LAPS * course::LAP
    }
    /// The section the rider is in: the section of the next target to pop.
    pub fn section(&self) -> u8 {
        course::TARGETS
            .iter()
            .zip(&self.targets)
            .find(|(_, s)| matches!(s, TargetState::Waiting))
            .map_or(course::SECTIONS.len() as u8, |(t, _)| t.section)
    }
    /// Headline score: 100 a hit, a time bonus, less 25 a bump.
    pub fn score(&self) -> i32 {
        let time = if self.finished.is_some() {
            ((75. - self.elapsed()).max(0.) * 10.) as i32
        } else {
            0
        };
        i32::from(self.stats.hits) * 100 + time - i32::from(self.stats.bumps) * 25
    }
}

impl Rules {
    /// The Gallery: the course, its target pool and one rider.
    pub fn gallery() -> Self {
        Self {
            map: ArenaId::Gallery,
            practice: true,
            bots: POOL,
            seats: POOL + 1,
            ..Self::default()
        }
    }
}

fn spawn_point() -> usize {
    let (x, z, _) = course::SPAWN;
    course::LINE
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let da = (a[0] - x).powi(2) + (a[1] - z).powi(2);
            let db = (b[0] - x).powi(2) + (b[1] - z).powi(2);
            da.total_cmp(&db)
        })
        .map_or(0, |(i, _)| i)
}

/// The rider at the start of a run, standing at the spawn.
pub(crate) fn start_rider(schema: u8, mut r: Rider) -> Rider {
    let (x, z, yaw) = course::SPAWN;
    r.pos = Vec3::new(x, 0.004, z);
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
    let _ = schema;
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
    /// This match is the Gallery.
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
    /// An egg target only falls to an egg: anything else passes it by.
    pub(super) fn gallery_ignores(&self, target: u64, weapon: Weapon) -> bool {
        let Some(Some(course)) = &self.gallery else {
            return false;
        };
        weapon != Weapon::Egg
            && target
                .checked_sub(1001)
                .and_then(|slot| course.slots.get(slot as usize).copied().flatten())
                .is_some_and(|index| course::TARGETS[usize::from(index)].egg)
    }
    /// Seat setup for the Gallery: the rider at the spawn, the pool parked.
    pub(super) fn gallery_seat(&self, seat: &mut Seat, bot: bool) {
        if bot {
            seat.r.crouched = true;
            seat.r.kit.foot_ticks = 0;
            park(&mut seat.r);
        } else {
            seat.r = start_rider(self.schema, seat.r);
        }
    }

    /// Put the run back to the start.
    pub(super) fn reset_gallery(&mut self, id: u64) {
        let Some(Some(course)) = &mut self.gallery else {
            return;
        };
        let runs = course.runs + 1;
        *course = Course::new();
        course.runs = runs;
        for seat in self.seats.values_mut() {
            if seat.bot {
                park(&mut seat.r);
            }
        }
        if let Some(seat) = self.seats.get_mut(&id) {
            let (livery, prev, ack, score) = (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score);
            seat.r = start_rider(self.schema, Rider::spawn(id, 0));
            // Keep the held buttons, so a held Retry fires once.
            (seat.r.livery, seat.r.prev, seat.r.ack, seat.r.score) = (livery, prev, ack, score);
            seat.r.spawn_tick = self.tick_no;
            seat.r.spawn_yaw = seat.r.yaw;
        }
        self.field
            .objects
            .retain(|o| !o.kind.is_bird() || o.owner != id);
    }

    /// One tick of the course: follow the rider, keep the measures, raise,
    /// move and drop the targets.
    pub(super) fn step_gallery(&mut self, tick: u32) {
        let Some(Some(course)) = &mut self.gallery else {
            return;
        };
        let Some((_, rider)) = self.seats.iter().find(|(_, s)| !s.bot) else {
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
                if distance > TRACK_HALF {
                    s.off_ticks += 1;
                }
                s.line_error += distance.min(25.);
                course.bump_cooldown = course.bump_cooldown.saturating_sub(1);
                if course.last_speed - speed > 2.5 && course.bump_cooldown == 0 {
                    s.bumps += 1;
                    course.bump_cooldown = 30;
                }
                if course.best >= GalleryView::length() {
                    course.finished = tick;
                }
            }
            course.last_speed = r.vel.with_y(0.).length();
        }
        let pool: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| s.bot)
            .map(|(&id, _)| id)
            .collect();
        for (index, target) in course::TARGETS.iter().enumerate() {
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
                    seat.r.crouched = true;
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
        let gap = ((first[0] - last[0]).powi(2) + (first[1] - last[1]).powi(2)).sqrt();
        assert!(gap < 2., "{gap}");
        assert!((course::LAP - 541.).abs() < 2.);
        for t in course::TARGETS {
            assert!(t.pop > 0. && t.pop < GalleryView::length(), "{t:?}");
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

    /// The point `along` metres from the gate, and the line's direction there.
    fn on_line(along: f32) -> (Vec3, Vec3) {
        let a = along.rem_euclid(course::LAP);
        let n = course::LINE.len();
        let i = course::LINE.iter().rposition(|p| p[2] <= a).unwrap_or(0);
        let [ax, az, start] = course::LINE[i];
        let [bx, bz, _] = course::LINE[(i + 1) % n];
        let dir = Vec3::new(bx - ax, 0., bz - az);
        let t = (a - start) / dir.length();
        (Vec3::new(ax, 0.004, az) + dir * t, dir.normalize())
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
            (view.elapsed() - GalleryView::length() / speed).abs() < 0.5,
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
}
