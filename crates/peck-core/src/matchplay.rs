use crate::{authority::*, *};
use bincode::Options;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, VecDeque};

#[path = "brains.rs"]
mod brains;
#[path = "predicted_blast.rs"]
mod predicted_blast;
pub use predicted_blast::RiderPredictor;
#[path = "remount.rs"]
mod remount;
#[path = "weapons.rs"]
mod weapons;
pub const VERSION: u8 = 14;
pub const WAITING_FOR_RIVAL: u32 = u32::MAX;
pub const FRAG_LIMIT: i16 = 25;
pub const MATCH_TICKS: u32 = 60 * 600;
pub const GATES: [(f32, f32, &str); 7] = [
    (-3., -26., "HOP LANE"),
    (-15., -39., "AIR STRAFE"),
    (-25., -14., "SURF BANK"),
    (-17., -1., "STRIDE JUMP"),
    (0., 0., "FLAP"),
    (13., 13., "EGG JUMP"),
    (3., 38., "BELLY SLIDE"),
];
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .serialize(value)
        .expect("serializable game state")
}
pub fn decode<T: DeserializeOwned>(bytes: &[u8], limit: u64) -> Option<T> {
    if bytes.len() as u64 > limit {
        return None;
    }
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(limit)
        .reject_trailing_bytes()
        .deserialize(bytes)
        .ok()
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub map: ArenaId,
    pub difficulty: u8,
    pub practice: bool,
    pub bots: u8,
    pub seats: u8,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            map: ArenaId::Coop,
            difficulty: 1,
            practice: false,
            bots: 0,
            seats: 16,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Inputs {
    pub version: u8,
    pub received: u32,
    pub frames: [Input; 4],
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
pub struct Trial {
    pub gate: u8,
    pub start: u32,
    pub best: u32,
    pub splits: Option<[u32; 7]>,
    pub approach: u8,
}
impl Trial {
    /// The route aids are optional. A rider who takes a faster line still earns the gate.
    pub fn waypoint(self, pos: Vec3) -> Option<(Vec3, &'static str)> {
        match (self.gate, self.approach) {
            (2, 0) if pos.y < 4. => Some((Vec3::new(-30.8, 0., -49.4), "RAMP ENTRY")),
            (2, 0 | 1) if pos.y < 9.1 => Some((Vec3::new(-30.8, 9.95, -15.), "HIGH RIM")),
            (4, 0) if pos.y < 2.7 => Some((Vec3::new(-19.8, 0., 0.), "BRIDGE RUN-UP")),
            _ => None,
        }
    }
    fn guide(&mut self, pos: Vec3) {
        if let Some((at, _)) = self.waypoint(pos)
            && pos.with_y(0.).distance_squared(at.with_y(0.)) < 3.0f32.powi(2)
        {
            self.approach = if self.gate == 2 && at.y > 1. {
                2
            } else {
                self.approach + 1
            };
        }
    }
    fn pass(&mut self, tick: u32) {
        let elapsed = tick - self.start;
        self.splits.get_or_insert([0; 7])[usize::from(self.gate)] = elapsed;
        self.gate += 1;
        self.approach = 0;
        if usize::from(self.gate) == GATES.len() {
            self.best = if self.best == 0 {
                elapsed
            } else {
                self.best.min(elapsed)
            };
            self.gate = 0;
            self.start = 0;
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Remote {
    pub livery: u64,
    pub mounted: bool,
    pub weapon: Weapon,
    pub held: Weapon,
    pub hurt_age: u8,
    pub hurt_side: i8,
    pub pitch: i16,
    pub charge: u8,
    pub id: u64,
    pub xyz: [i16; 3],
    pub yaw: i16,
    pub speed: u8,
    pub hp: u8,
    pub score: i16,
    pub motion: RideMotion,
    pub last_shot: u32,
    pub end: [i16; 3],
}
impl Remote {
    pub fn from_rider(id: u64, r: Rider, tick: u32) -> Self {
        Self {
            mounted: r.kit.foot_ticks == 0,
            livery: r.livery,
            weapon: r.kit.last_weapon,
            held: r.kit.handheld(),
            hurt_age: if r.hurt_tick == 0 {
                u8::MAX
            } else {
                tick.saturating_sub(r.hurt_tick).min(255) as u8
            },
            hurt_side: r.hurt_side,
            pitch: r.pitch,
            charge: r.kit.charge,
            id,
            xyz: pack(r.pos),
            yaw: r.yaw,
            speed: (r.speed() * 7.) as u8,
            hp: r.hp.max(0) as u8,
            score: r.score,
            motion: r.motion(),
            last_shot: r.shot,
            end: pack(r.beam),
        }
    }
    pub fn sight_intersection(self, eye: Vec3, direction: Vec3) -> Option<f32> {
        ray_capsule(
            eye,
            direction,
            &HitBody {
                id: self.id,
                pos: self.position(),
                height: hit_height(self.motion.crouched(), self.mounted),
            },
        )
    }
    pub fn position(self) -> Vec3 {
        unpack(self.xyz)
    }
}
fn pack(p: Vec3) -> [i16; 3] {
    p.to_array().map(|x| (x * 128.) as i16)
}
pub fn unpack(v: [i16; 3]) -> Vec3 {
    Vec3::from_array(v.map(|x| x as f32 / 128.))
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct ScoreEntry {
    pub id: u64,
    pub frags: i16,
    pub rider: u8,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Standings {
    pub version: u8,
    pub first: bool,
    pub started: u32,
    pub outcome: Option<u64>,
    pub scores: Vec<ScoreEntry>,
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Snapshot {
    pub arena: ArenaView,
    pub version: u8,
    pub tick: u32,
    pub id: u64,
    pub own: Rider,
    pub others: Vec<Remote>,
    pub trial: Trial,
    pub outcome: Option<u64>,
    pub practice: bool,
}
impl Snapshot {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let s: Self = decode(bytes, 1024)?;
        (s.version == VERSION
            && s.others.len() <= 32
            && s.own.pos.is_finite()
            && s.own.vel.is_finite()
            && s.own.beam.is_finite()
            && s.own.heat.is_finite()
            && (s.trial.gate as usize) < GATES.len())
        .then_some(s)
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Seat {
    mind: brains::Mind,
    used: bool,
    mount_target: u32,
    r: Rider,
    bot: bool,
    life: u32,
    last: Input,
    pending: BTreeMap<u32, Input>,
    due: u32,
    sent: u32,
    seen: u32,
    trial: Trial,
}
impl Seat {
    fn new(rider: Rider, bot: bool) -> Self {
        Self {
            mind: Default::default(),
            used: false,
            mount_target: 0,
            r: rider,
            bot,
            life: 0,
            last: Input {
                yaw: rider.yaw,
                pitch: rider.pitch,
                ..Input::default()
            },
            pending: BTreeMap::new(),
            due: 0,
            sent: 0,
            seen: 0,
            trial: Trial::default(),
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct HitBody {
    id: u64,
    pos: Vec3,
    height: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub kills: [u32; 6],
    pub shots: [u32; 6],
    pub pickups: [u32; 4],
    field: Field,
    schema: u8,
    rules: Rules,
    seed: u64,
    pub tick_no: u32,
    seats: BTreeMap<u64, Seat>,
    history: VecDeque<(u32, Vec<HitBody>)>,
    outcome: Option<u64>,
    started: Option<u32>,
    standings_changed: bool,
}
impl Game {
    pub fn new(rules: Rules, seed: u64) -> Self {
        Self::new_for_schema(rules, seed, VERSION)
    }
    pub fn from_recorded_rules(
        rules: Rules,
        seed: u64,
        schema: u8,
    ) -> Result<Self, AuthorityError> {
        if !(8..=VERSION).contains(&schema) {
            return Err(AuthorityError::new(
                ErrorCode::InvalidConfig,
                "recording version",
            ));
        }
        if rules.seats == 0 || rules.bots > rules.seats || rules.seats > 128 {
            return Err(AuthorityError::new(ErrorCode::InvalidConfig, "seat count"));
        }
        Ok(Self::new_for_schema(rules, seed, schema))
    }
    fn new_for_schema(mut rules: Rules, seed: u64, schema: u8) -> Self {
        if rules.practice {
            rules.map = ArenaId::Coop;
        }
        let mut g = Self {
            kills: [0; 6],
            shots: [0; 6],
            pickups: [0; 4],
            schema,
            field: Field::default(),
            rules,
            seed,
            tick_no: 0,
            seats: BTreeMap::new(),
            history: VecDeque::new(),
            outcome: None,
            started: (rules.bots >= 2).then_some(0),
            standings_changed: true,
        };
        for n in 0..rules.bots {
            let id = 1001 + n as u64;
            let seat = g.start_seat(id, true);
            g.seats.insert(id, seat);
        }
        g
    }
    fn grid_start(&self, id: u64, life: u32) -> Rider {
        if self.schema == 8 {
            Rider::grid_start(self.rules.map, id, life)
        } else {
            Rider::spawn_for(self.rules.map, id, life)
        }
    }

    fn respawn_sites(&self) -> BTreeMap<u64, Rider> {
        let mut arrivals = BTreeMap::new();
        if self.schema == 8 || !self.seats.values().any(|seat| seat.r.dead == 1) {
            return arrivals;
        }
        let mut occupied: Vec<_> = self
            .seats
            .values()
            .filter(|seat| seat.r.hp > 0)
            .map(|seat| (seat.r.pos, seat.r.eye()))
            .collect();
        for (&id, seat) in self.seats.iter().filter(|(_, s)| s.r.dead == 1) {
            let mut best = None;
            for offset in 0..16 {
                let rider = self.grid_start(id, seat.life + 1 + offset);
                let clearance = occupied
                    .iter()
                    .map(|(pos, _)| pos.distance_squared(rider.pos))
                    .fold(f32::MAX, f32::min);
                let sight_lines = occupied
                    .iter()
                    .filter(|(pos, eye)| {
                        pos.distance_squared(rider.pos) < 32. * 32.
                            && !self.rules.map.occluded(*eye, rider.eye())
                    })
                    .count();
                let rank = (
                    clearance >= 8. * 8.,
                    std::cmp::Reverse(sight_lines),
                    clearance.min(32. * 32.) as u32,
                );
                if best.as_ref().is_none_or(|(score, _)| rank > *score) {
                    best = Some((rank, rider));
                }
                if rank.0 && sight_lines == 0 {
                    break;
                }
            }
            let (_, rider) = best.expect("each course has sixteen grid starts");
            occupied.push((rider.pos, rider.eye()));
            arrivals.insert(id, rider);
        }
        arrivals
    }
    fn start_seat(&self, id: u64, bot: bool) -> Seat {
        let mut seat = Seat::new(self.grid_start(id, 0), bot);
        if self.rules.map == ArenaId::Coop
            && self.rules.bots > 0
            && !self.rules.practice
            && (!bot || (1001..=1003).contains(&id))
        {
            // The skirmish grid points down the home straight into the paddock.
            seat.r.pos = Vec3::new(46., 0.16, -64.);
            if bot {
                let (x, z) = [(47., -50.), (55., -45.), (48., -36.)][(id - 1001) as usize];
                seat.r.pos.x = x;
                seat.r.pos.z = z;
            }
            let direction = Vec3::new(0.415, 0., 0.91).normalize();
            seat.r.yaw = (libm::atan2f(direction.x, direction.z) * 10430.378) as i16;
            seat.r.vel = direction * 8.;
            if let Some((t, _)) =
                self.rules
                    .map
                    .trace(seat.r.pos.with_y(16.), Vec3::NEG_Y * 17., 0., 0.)
            {
                seat.r.pos.y = 16. - 17. * t + 0.02;
            }
            seat.last.yaw = seat.r.yaw;
        }
        if self
            .seats
            .values()
            .any(|s| s.r.hp > 0 && s.r.pos.distance_squared(seat.r.pos) < 4.)
        {
            let mut best = 0.;
            for i in 0..16 {
                let candidate = self.grid_start(id, i);
                let room = self
                    .seats
                    .values()
                    .filter(|s| s.r.hp > 0)
                    .map(|s| s.r.pos.distance_squared(candidate.pos))
                    .fold(f32::MAX, f32::min);
                if room > best {
                    best = room;
                    seat.r = candidate;
                }
            }
            seat.last.yaw = seat.r.yaw;
        }
        seat
    }
    pub fn scores(&self) -> impl Iterator<Item = ScoreEntry> + '_ {
        self.seats.iter().map(|(&id, seat)| ScoreEntry {
            id,
            frags: seat.r.score,
            rider: crate::Appearance::unpack(seat.r.livery).rider as u8,
        })
    }
    pub fn rider(&self, id: u64) -> Option<Rider> {
        self.seats.get(&id).map(|s| s.r)
    }
    pub fn last_received_snapshot(&self, id: u64) -> Option<u32> {
        self.seats
            .get(&id)
            .and_then(|s| (s.seen != 0).then_some(s.seen))
    }
    pub fn snapshot(&self, id: u64) -> Option<Snapshot> {
        let s = self.seats.get(&id)?;
        let mut others = vec![];
        for (&key, b) in &self.seats {
            if key == id || self.rules.map.occluded(s.r.eye(), b.r.eye()) {
                continue;
            }
            others.push(Remote::from_rider(key, b.r, self.tick_no));
        }
        others.sort_by(|a, b| {
            a.position()
                .distance_squared(s.r.pos)
                .total_cmp(&b.position().distance_squared(s.r.pos))
        });
        others.truncate(23);
        let mut snapshot = Snapshot {
            arena: self.field.view(self.rules.map, self.tick_no, s.r.pos),
            version: VERSION,
            tick: self.tick_no,
            id,
            own: s.r,
            others,
            trial: s.trial,
            outcome: self.outcome,
            practice: self.rules.practice,
        };
        while bincode::serialized_size(&snapshot).unwrap() > 1023 {
            if snapshot.arena.objects.len() > 4 || snapshot.others.is_empty() {
                snapshot.arena.objects.pop();
            } else {
                snapshot.others.pop();
            }
        }
        // Fill spare bytes with nearby flying grain after riders, eggs and pickups have their places.
        if self
            .field
            .objects
            .iter()
            .any(|o| o.kind == ObjectKind::Seed)
        {
            let remaining = 1023 - bincode::serialized_size(&snapshot).unwrap();
            let mut pellets: Vec<_> = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    o.kind == ObjectKind::Seed && o.pos.distance_squared(s.r.pos) <= 42. * 42.
                })
                .collect();
            pellets.sort_by(|a, b| {
                a.pos
                    .distance_squared(s.r.pos)
                    .total_cmp(&b.pos.distance_squared(s.r.pos))
            });
            if let Some(first) = pellets.first() {
                let bytes = bincode::serialized_size(&first.view(self.tick_no)).unwrap();
                let slots = (remaining / bytes).min(10) as usize;
                snapshot.arena.objects.extend(
                    pellets
                        .into_iter()
                        .filter(|o| !self.rules.map.occluded(s.r.eye(), o.pos))
                        .take(slots)
                        .map(|o| o.view(self.tick_no)),
                );
            }
        }
        Some(snapshot)
    }
    /// An in-process camera can follow the full field without the network packet budget.
    pub fn broadcast_frame(&self, subject: u64) -> Option<Snapshot> {
        let mut frame = self.snapshot(subject)?;
        frame.others = self
            .seats
            .iter()
            .map(|(&id, seat)| Remote::from_rider(id, seat.r, self.tick_no))
            .collect();
        frame.arena.objects = self
            .field
            .objects
            .iter()
            .map(|o| o.view(self.tick_no))
            .collect();
        Some(frame)
    }
    pub fn outcome(&self) -> Option<u64> {
        self.outcome
    }
    fn advance(&mut self) {
        let tick = self.tick_no;
        if self.started.is_none() && self.seats.len() >= 2 {
            self.started = Some(tick);
            self.standings_changed = true;
        }
        if self.outcome.is_some() {
            return;
        }
        let brains: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.bot)
            .map(|(&id, s)| (id, self.think(id, s)))
            .collect();
        for (id, (input, mind)) in brains {
            let s = self.seats.get_mut(&id).unwrap();
            s.last = input;
            s.mind = mind;
            s.seen = tick;
        }
        let mut arrivals = self.respawn_sites();
        let mut shots = Vec::new();
        for (&id, s) in &mut self.seats {
            // A delayed burst must not leave a permanent queue of stale steering.
            // Keep the most recent six ticks, taking at most one step this tick.
            while s.pending.len() > 6 {
                s.pending.pop_first();
            }
            if !s.bot
                && tick >= s.due
                && !s.pending.is_empty()
                && let Some((_, input)) = s.pending.pop_first()
            {
                s.last = input;
            }
            if s.r.dead > 0 {
                s.r.dead -= 1;
                if s.r.dead == 0 {
                    s.life += 1;
                    let score = s.r.score;
                    s.r = arrivals
                        .remove(&id)
                        .unwrap_or_else(|| Rider::grid_start(self.rules.map, id, s.life));
                    s.r.spawn_tick = tick;
                    s.r.spawn_yaw = s.r.yaw;
                    s.r.score = score;
                    s.r.livery = s.last.livery;
                    if self.schema >= 11 {
                        s.mount_target = 0;
                    }
                    self.standings_changed = true;
                }
                s.r.ack = s.last.seq;
                continue;
            }
            let mut i = s.r.spawn_input(s.last);
            if self.schema >= 11 && s.r.kit.foot_ticks == 0 && s.mount_target != 0 {
                // A completed saddle transfer keeps that bird's coat and tack until the next dismount.
                i.livery = Appearance {
                    rider: Appearance::unpack(i.livery).rider,
                    ..Appearance::unpack(s.r.livery)
                }
                .pack();
            }
            if self.rules.practice && i.buttons & 16 != 0 && s.r.prev & 16 == 0 {
                let best = s.trial.best;
                s.r = Rider::spawn(1, 0);
                s.trial = Trial {
                    best,
                    ..Trial::default()
                };
            }
            let previous = s.r;
            move_with_rules(
                self.rules.map,
                &mut s.r,
                i,
                self.rules.practice,
                self.schema,
            );
            if previous.livery != s.r.livery
                && crate::Appearance::unpack(previous.livery).rider
                    != crate::Appearance::unpack(s.r.livery).rider
            {
                self.standings_changed = true;
            }
            if self.rules.practice {
                if s.trial.start == 0 && (i.forward != 0 || i.side != 0 || i.buttons & JUMP != 0) {
                    s.trial.start = tick;
                }
                s.trial.guide(s.r.pos);
                let (x, z, _) = GATES[s.trial.gate as usize];
                let turn = i.yaw.wrapping_sub(previous.yaw);
                let carving = i.side != 0 && turn.signum() == (i.side as i16).signum();
                let demonstrates = match s.trial.gate {
                    0 => i.buttons & JUMP != 0 && !s.r.grounded,
                    1 => carving && !s.r.grounded,
                    2 => i.side != 0 && self.rules.map.on_surf_bank(s.r.pos),
                    3 => carving && i.buttons & JUMP != 0 && s.r.vel.y > 0.,
                    4 => s.r.flapped && s.r.pos.y > 3.,
                    5 => s.r.hp < previous.hp && i.buttons & EGG_JUMP != 0,
                    _ => s.r.slide > 0 && s.r.crouched,
                };
                if s.trial.start != 0
                    && demonstrates
                    && (s.r.pos - Vec3::new(x, s.r.pos.y, z)).length_squared() < 18.
                {
                    s.trial.pass(tick);
                    if s.trial.gate == 5 {
                        s.r.kit.collect(
                            Slot {
                                weapon: Weapon::Egg,
                                ammo: 6,
                            },
                            true,
                        );
                    }
                }
            }
            if let Some(shot) =
                weapons::trigger(id, &mut s.r, i, i.buttons & !previous.prev, tick, s.seen)
            {
                shots.push(shot);
            }
        }
        let bodies: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0)
            .map(|(&id, s)| weapons::hit_body(id, s.r))
            .collect();
        self.history.push_back((tick, bodies));
        if self.history.len() > 16 {
            self.history.pop_front();
        }
        for shot in shots {
            self.shoot(shot);
        }
        self.advance_field();
        if !self.rules.practice {
            self.interact();
        }
        if !self.rules.practice
            && (self.started.is_some_and(|t| tick - t >= MATCH_TICKS)
                || self.seats.values().any(|s| s.r.score >= FRAG_LIMIT))
        {
            self.standings_changed = true;
            self.outcome = self
                .seats
                .iter()
                .max_by_key(|(id, s)| (s.r.score, std::cmp::Reverse(**id)))
                .map(|(&id, _)| id);
        }
    }
}
impl ArenaView {
    pub fn sight_limit(&self, eye: Vec3, direction: Vec3, range: f32) -> f32 {
        let wall = self
            .map
            .trace(eye, direction * range, 0., 0.)
            .map_or(range, |(t, _)| range * t);
        weapons::sign_intersection(self.map, &self.sign_damage, eye, direction, wall)
            .map_or(wall, |(_, distance)| distance)
    }
}
fn hit_height(crouched: bool, mounted: bool) -> f32 {
    if crouched {
        1.1
    } else if mounted {
        HEIGHT
    } else {
        1.5
    }
}
fn ray_capsule(eye: Vec3, dir: Vec3, b: &HitBody) -> Option<f32> {
    sphere_cast(eye, dir, b, 0.)
}
fn sphere_cast(eye: Vec3, dir: Vec3, b: &HitBody, projectile_radius: f32) -> Option<f32> {
    let radius = RADIUS + projectile_radius;
    let p = eye - b.pos;
    if (p - Vec3::Y * p.y.clamp(RADIUS, b.height - RADIUS)).length_squared() <= radius * radius {
        return Some(0.);
    }
    let a = dir.x * dir.x + dir.z * dir.z;
    let q = p.x * dir.x + p.z * dir.z;
    let disc = q * q - a * (p.x * p.x + p.z * p.z - radius * radius);
    let mut best = f32::INFINITY;
    if a > 0.00001 && disc >= 0. {
        let t = (-q - libm::sqrtf(disc)) / a;
        let h = p.y + t * dir.y;
        if t >= 0. && h >= RADIUS && h <= b.height - RADIUS {
            best = t;
        }
    }
    for h in [RADIUS, b.height - RADIUS] {
        let rel = p - Vec3::Y * h;
        let q = rel.dot(dir);
        let disc = q * q - rel.length_squared() + radius * radius;
        if disc >= 0. {
            let t = -q - libm::sqrtf(disc);
            if t >= 0. {
                best = best.min(t);
            }
        }
    }
    best.is_finite().then_some(best)
}
impl Authority for Game {
    fn init(config: &[u8], seed: u64) -> Result<Self, AuthorityError> {
        let rules: Rules = decode(config, 128)
            .ok_or_else(|| AuthorityError::new(ErrorCode::InvalidConfig, "match settings"))?;
        Self::from_recorded_rules(rules, seed, VERSION)
    }
    fn on_event(&mut self, time: Time, event: Event) -> Result<Vec<Command>, AuthorityError> {
        if time != Time::at_tick(self.tick_no as u64 + 1, HZ)? {
            return Err(AuthorityError::fault("event tick"));
        }
        match event {
            Event::Joined(p) if self.seats.len() < self.rules.seats as usize => {
                self.standings_changed = true;
                if !self.seats.contains_key(&p.id.0) {
                    let seat = self.start_seat(p.id.0, false);
                    self.seats.insert(p.id.0, seat);
                }
            }
            Event::Joined(p) => {
                return Ok(vec![Command::Disconnect {
                    player: p.id,
                    reason: "room full".into(),
                }]);
            }
            Event::Left { player, .. } => {
                self.seats.remove(&player.0);
                self.standings_changed = true;
                if self.seats.is_empty() {
                    self.started = None;
                    self.outcome = None;
                    self.history.clear();
                    self.field = Field::default();
                }
            }
            Event::Message {
                player,
                delivery: Delivery::Lossy,
                bytes,
            } => {
                if let Some(s) = self.seats.get_mut(&player.0)
                    && let Some(msg) = decode::<Inputs>(&bytes, 1024)
                    && msg.version == self.schema
                {
                    s.seen = s.seen.max(msg.received.min(s.sent));
                    for i in msg.frames {
                        if i.seq > s.last.seq
                            && i.seq <= s.last.seq.saturating_add(180)
                            && i.slot <= 3
                        {
                            s.pending.insert(i.seq, i);
                        }
                    }
                    if s.due == 0 {
                        s.due = self.tick_no + 2;
                    }
                }
            }
            Event::Message { .. } | Event::Control(_) => {}
        }
        Ok(Vec::new())
    }
    fn tick(&mut self, time: Time) -> Result<Vec<Command>, AuthorityError> {
        if time != Time::at_tick(self.tick_no as u64 + 1, HZ)? {
            return Err(AuthorityError::fault("simulation tick"));
        }
        self.tick_no += 1;
        self.advance();
        let mut out = Vec::new();
        if self.standings_changed {
            let scores: Vec<_> = self.scores().collect();
            // A short final page marks the complete result, including fields of exactly 80.
            let terminator =
                (self.outcome.is_some() && !scores.is_empty() && scores.len().is_multiple_of(80))
                    .then_some(&[][..]);
            for (page, chunk) in scores.chunks(80).chain(terminator).enumerate() {
                let update = Standings {
                    version: VERSION,
                    first: page == 0,
                    started: self.started.unwrap_or(WAITING_FOR_RIVAL),
                    outcome: self.outcome,
                    scores: chunk.to_vec(),
                };
                out.push(Command::Send {
                    target: Target::Broadcast,
                    delivery: Delivery::Reliable,
                    bytes: encode(&update),
                });
            }
            self.standings_changed = false;
        }
        for (&id, s) in &self.seats {
            if !s.bot {
                let bytes = encode(&self.snapshot(id).unwrap());
                if bytes.len() > 1024 {
                    return Err(AuthorityError::fault("snapshot budget"));
                }
                out.push(Command::Send {
                    target: Target::Player(PlayerId(id)),
                    delivery: Delivery::Lossy,
                    bytes,
                });
            }
        }
        for s in self.seats.values_mut() {
            if !s.bot {
                s.sent = self.tick_no;
            }
        }
        Ok(out)
    }
    fn checkpoint(&self) -> Result<Vec<u8>, AuthorityError> {
        let b = encode(self);
        if b.len() > MAX_CHECKPOINT_BYTES {
            return Err(AuthorityError::fault("checkpoint budget"));
        }
        Ok(b)
    }
    fn state_hash(&self) -> Result<[u8; 32], AuthorityError> {
        checkpoint_hash(&self.checkpoint()?)
    }
    fn restore(config: &[u8], bytes: &[u8]) -> Result<Self, AuthorityError> {
        let game: Self = decode(bytes, MAX_CHECKPOINT_BYTES as u64)
            .ok_or_else(|| AuthorityError::new(ErrorCode::InvalidCheckpoint, "checkpoint"))?;
        if game.schema != VERSION || encode(&game.rules) != config {
            return Err(AuthorityError::new(
                ErrorCode::InvalidCheckpoint,
                "config mismatch",
            ));
        }
        Ok(game)
    }
}

#[cfg(test)]
#[path = "combat_tests.rs"]
mod combat_tests;
