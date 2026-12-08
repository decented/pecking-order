use crate::snapshot_wire;
use peck_core::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct ClientView {
    pub latest: Option<Snapshot>,
    pub predicted: Option<Rider>,
    pending: VecDeque<Input>,
    sequence: u32,
    motion: RiderPredictor,
    fired_weapon: Option<Weapon>,
    history: VecDeque<Snapshot>,
    wire_history: snapshot_wire::History,
    offset: Vec3,
    pub correction: f32,
    immediate_correction: f32,
    pub max_death_camera_offset: f32,
    easing_left: f32,
    pub max_payload: usize,
    pub max_wire: usize,
    pub received_bytes: u64,
    pub jitter_ms: f32,
    pub rtt_ms: f32,
    pub lost: u64,
    pub queue: u32,
    pub scores: std::collections::BTreeMap<u64, ScoreEntry>,
    /// Frags and unseats received from the authority this match.
    pub kills: KillLog,
    pub started: Option<u32>,
    pub finished: Option<u64>,
    pub gaps: u64,
    pub received: u64,
    last_arrival: Option<std::time::Instant>,
    render_tick: f64,
    render_rate: f64,
    previous_tick: u32,
    expected_rider: Option<u64>,
}

fn position_between(a: [i16; 3], b: [i16; 3], mix: f32) -> [i16; 3] {
    std::array::from_fn(|k| {
        (f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * mix).round() as i16
    })
}
fn heading_between(a: i16, b: i16, mix: f32) -> i16 {
    a.wrapping_add((f32::from(b.wrapping_sub(a)) * mix).round() as i16)
}
fn correction_offset(map: ArenaId, position: Vec3, error: Vec3) -> Vec3 {
    let size = error.length_squared();
    if !(0.00001..=36.).contains(&size) {
        return Vec3::ZERO;
    }
    // Keep part of the previous camera pose on clear track. Even a short
    // correction can cross a thin wall or bring the camera under a ramp.
    let offset = error.clamp_length_max(3.);
    let origin = position + Vec3::Y * 0.018;
    let Some((_, normal)) = map.trace(origin, offset, RADIUS, HEIGHT) else {
        return offset;
    };
    // Keep the part of the offset that runs along the surface if it stays clear.
    let parallel = offset - normal * offset.dot(normal);
    if parallel.length_squared() >= 0.00001 && map.trace(origin, parallel, RADIUS, HEIGHT).is_none()
    {
        parallel
    } else {
        Vec3::ZERO
    }
}
fn continuous_object_motion(a: &ObjectView, b: &ObjectView, ticks: u32) -> bool {
    let distance = unpack(a.xyz).distance_squared(unpack(b.xyz));
    distance <= 64.
        || (a.kind == ObjectKind::ReturningBird
            && ticks <= crate::net::MAX_SNAPSHOT_INTERVAL
            && distance <= (RETURN_SPEED * DT * ticks as f32 + 0.05).powi(2))
}

fn object_position(map: ArenaId, a: &ObjectView, b: &ObjectView, ticks: u32, mix: f32) -> [i16; 3] {
    if a.kind != ObjectKind::ReturningBird || ticks <= 1 {
        return position_between(a.xyz, b.xyz, mix);
    }
    let from = unpack(a.xyz);
    let to = unpack(b.xyz);
    let clear = |start: Vec3, end: Vec3| {
        map.trace(start + Vec3::Y * 0.04, end - start, RADIUS, HEIGHT)
            .is_none()
    };
    if clear(from, to) {
        return position_between(a.xyz, b.xyz, mix);
    }
    // A chord can cross cover when the recalled bird turns between packets.
    // Try the approach and departure velocities, accepting only two clear legs.
    let half = ticks as f32 * DT * 0.5;
    let reach = RETURN_SPEED * half + 0.10;
    let velocity = |o: &ObjectView| Vec3::from_array(o.velocity.map(f32::from));
    for mid in [from + velocity(a) * half, to - velocity(b) * half] {
        if mid.distance(from) <= reach
            && mid.distance(to) <= reach
            && clear(from, mid)
            && clear(mid, to)
        {
            return if mix < 0.5 {
                position_between(a.xyz, pack(mid), mix * 2.)
            } else {
                position_between(pack(mid), b.xyz, mix * 2. - 1.)
            };
        }
    }
    a.xyz
}
impl ClientView {
    /// Teammates of `id` according to the latest standings.
    pub fn allies_of(&self, id: u64) -> Vec<u64> {
        let Some(team) = self.scores.get(&id).and_then(ScoreEntry::team) else {
            return Vec::new();
        };
        self.scores
            .values()
            .filter(|row| row.id != id && row.team() == Some(team))
            .map(|row| row.id)
            .collect()
    }
    pub(crate) fn expect_rider(&mut self, id: u64) {
        self.expected_rider = Some(id);
    }

    pub fn packet(&mut self, input: Input) -> Vec<u8> {
        self.queue_input(input);
        self.unacknowledged().expect("input was just queued")
    }

    pub(crate) fn queue_input(&mut self, mut input: Input) {
        self.sequence += 1;
        input.seq = self.sequence;
        input.view = self.render_tick.round() as u32;
        self.pending.push_back(input);
        if self.pending.len() > 160 {
            self.pending.pop_front();
        }
        if let (Some(r), Some(s)) = (&mut self.predicted, &self.latest)
            && r.hp > 0
            && s.outcome.is_none()
        {
            if let Some(weapon) = self.motion.step_with_rivals(
                r,
                input,
                s.practice,
                s.tick.saturating_add(self.pending.len() as u32),
                &s.arena,
                &s.others,
                &s.allies,
            ) {
                self.fired_weapon = Some(weapon);
            }
            if self.offset != Vec3::ZERO {
                let clipped = correction_offset(s.arena.map, r.pos, self.offset);
                self.immediate_correction =
                    self.immediate_correction.max(self.offset.distance(clipped));
                self.offset = clipped;
            }
        }
    }
    pub fn take_fired_weapon(&mut self) -> Option<Weapon> {
        self.fired_weapon.take()
    }
    pub fn input_send_due(&self) -> bool {
        // Four consecutive commands travel in every datagram. On a backed-up
        // link pair commands into one packet while keeping prediction at 60 Hz.
        self.pending.len() < 12 || self.sequence.is_multiple_of(2)
    }
    pub(crate) fn waiting_for_input_ack(&self) -> bool {
        // Keep the newest command inside the authority's acceptance window
        // even when the link stops carrying snapshots for several seconds.
        self.latest
            .as_ref()
            .is_some_and(|s| self.sequence.saturating_sub(s.own.ack) >= 90)
    }
    pub fn unacknowledged(&self) -> Option<Vec<u8>> {
        let mut frames = [*self.pending.back()?; 4];
        for (dst, src) in frames.iter_mut().zip(self.pending.iter().rev()) {
            *dst = *src;
        }
        Some(encode(&Inputs {
            version: VERSION,
            received: self.latest.as_ref().map_or(0, |s| s.tick),
            frames,
        }))
    }
    fn interpolation_ticks(&self) -> u32 {
        // A single lost or batched packet should not change the usual send interval.
        let mut gaps = [1; 5];
        let mut count = 0;
        for (new, old) in self
            .history
            .iter()
            .rev()
            .zip(self.history.iter().rev().skip(1))
            .take(gaps.len())
        {
            gaps[count] = new.tick - old.tick;
            count += 1;
        }
        gaps[..count].sort_unstable();
        let interval =
            gaps[count.saturating_sub(1) / 2].clamp(2, crate::net::MAX_SNAPSHOT_INTERVAL);
        (interval + (self.jitter_ms * 0.06).clamp(0., 4.).round() as u32).min(MAX_REWIND_TICKS)
    }
    pub fn receive_wire(&mut self, packet: &[u8]) {
        let mut buffer = [0; snapshot_wire::MAX_PAYLOAD];
        let Some(payload) = self.wire_history.expand(packet, &mut buffer) else {
            return;
        };
        self.receive_counted(payload, Some(packet.len()));
    }
    pub fn receive(&mut self, bytes: &[u8]) {
        self.receive_counted(bytes, None);
    }
    fn receive_counted(&mut self, bytes: &[u8], wire_len: Option<usize>) {
        let Some(mut s) = Snapshot::read(bytes) else {
            return;
        };
        s.allies = self.allies_of(s.id);
        if self.expected_rider.is_some_and(|id| s.id != id) {
            return;
        }
        s.outcome = self.finished.or(s.outcome);
        if s.tick <= self.previous_tick {
            return;
        }
        if wire_len.is_some() {
            self.wire_history.remember(s.tick, bytes.to_vec());
        }
        let now = std::time::Instant::now();
        if let Some(arrival) = self.last_arrival {
            let gap = (s.tick - self.previous_tick) as f32 * 1000. / HZ as f32;
            self.jitter_ms +=
                (0.08) * (((now - arrival).as_secs_f32() * 1000. - gap).abs() - self.jitter_ms);
        }
        self.last_arrival = Some(now);
        if self.previous_tick > 0 {
            self.gaps += u64::from(s.tick - self.previous_tick - 1);
        }
        self.received += 1;
        let previous_wire_frame = wire_len.and(self.latest.as_ref());
        let wire_len = wire_len.unwrap_or(bytes.len());
        self.received_bytes += wire_len as u64;
        self.max_wire = self.max_wire.max(wire_len);
        self.previous_tick = s.tick;
        self.max_payload = self.max_payload.max(bytes.len());
        while self.pending.front().is_some_and(|i| i.seq <= s.own.ack) {
            self.pending.pop_front();
        }
        self.motion.reconcile(s.own.ack, s.own.hp > 0);
        self.motion.observe_rivals(&s, previous_wire_frame);
        self.immediate_correction = 0.;
        let mut r = s.own;
        if r.hp > 0 && s.outcome.is_none() {
            for (n, &i) in self.pending.iter().enumerate() {
                let _ = self.motion.step_with_rivals(
                    &mut r,
                    i,
                    s.practice,
                    s.tick.saturating_add(n as u32 + 1),
                    &s.arena,
                    &s.others,
                    &s.allies,
                );
            }
        }
        if s.own.dead > 0 {
            // The trackside death view and the fallen jockey share the confirmed
            // impact position, even when the last locally predicted pose was ahead.
            if let Some(old) = self.predicted {
                let error = old.pos + self.offset - r.pos;
                self.max_death_camera_offset = self.max_death_camera_offset.max(error.length());
            }
            self.offset = Vec3::ZERO;
            self.correction = 0.;
            self.easing_left = 0.;
        } else if self.latest.as_ref().is_some_and(|prior| prior.own.dead > 0) {
            self.correction = 0.;
            self.offset = Vec3::ZERO;
            self.easing_left = 0.;
        } else if let Some(old) = self.predicted {
            let error = old.pos + self.offset - r.pos;
            self.correction = error.length();
            self.offset = correction_offset(s.arena.map, r.pos, error);
            self.immediate_correction = error.distance(self.offset);
            self.easing_left = if previous_wire_frame.is_some()
                && self.easing_left > 0.
                && old.pos.distance_squared(r.pos) < 0.18_f32.powi(2)
            {
                // Small follow-up corrections can settle within the current glide.
                self.easing_left.max(2. * DT)
            } else if self.correction < 3. {
                0.10
            } else {
                0.16
            };
        }
        self.predicted = Some(r);
        self.history.push_back(s.clone());
        if self.history.len() > MAX_REWIND_TICKS as usize + 1 {
            self.history.pop_front();
        }
        let target = f64::from(s.tick.saturating_sub(self.interpolation_ticks()));
        let oldest = self.history[0]
            .tick
            .max(s.tick.saturating_sub(MAX_REWIND_TICKS));
        self.render_tick = self.render_tick.max(f64::from(oldest));
        // Change playback speed briefly as the send cadence changes. Only skip time
        // when the old position has left the history used for drawing and hit tests.
        self.render_rate = (1. + (target - self.render_tick) / 12.).clamp(0.8, 1.2);
        self.latest = Some(s);
    }
    pub fn elapse(&mut self, dt: f32) {
        if let Some(s) = &self.latest {
            self.render_tick = (self.render_tick
                + f64::from(dt) * f64::from(HZ) * self.render_rate)
                .min(f64::from(s.tick));
        }
        if self.latest.as_ref().is_some_and(|s| s.own.dead > 0) {
            return;
        }
        let fraction = (dt / self.easing_left.max(0.00001)).min(1.);
        self.offset *= 1. - fraction;
        self.easing_left = (self.easing_left - dt).max(0.);
        if self.offset.length_squared() < 0.00001 {
            self.offset = Vec3::ZERO;
        }
    }
    pub fn frame(&self) -> Option<Snapshot> {
        let mut f = self.latest.clone()?;
        f.own = self.predicted?;
        f.own.pos += self.offset;
        let render = self.render_tick;
        let lo = self
            .history
            .iter()
            .rev()
            .find(|s| f64::from(s.tick) <= render);
        let hi = self.history.iter().find(|s| f64::from(s.tick) >= render);
        if let (Some(a), Some(b)) = (lo, hi) {
            let mix = ((render - f64::from(a.tick)) / f64::from((b.tick - a.tick).max(1))) as f32;
            for r in &mut f.others {
                if let (Some(x), Some(y)) = (
                    a.others.iter().find(|v| v.id == r.id),
                    b.others.iter().find(|v| v.id == r.id),
                ) {
                    if (x.hp == 0) != (y.hp == 0)
                        || (y.hp == 0) != (r.hp == 0)
                        || x.mounted != y.mounted
                        || y.mounted != r.mounted
                        || x.position().distance_squared(y.position()) > 64.
                        || y.position().distance_squared(r.position()) > 64.
                    {
                        continue;
                    }
                    r.xyz = position_between(x.xyz, y.xyz, mix);
                    r.yaw = heading_between(x.yaw, y.yaw, mix);
                    r.pitch = (f32::from(x.pitch) + (f32::from(y.pitch) - f32::from(x.pitch)) * mix)
                        .round() as i16;
                    r.speed = (f32::from(x.speed) + (f32::from(y.speed) - f32::from(x.speed)) * mix)
                        .round() as u8;
                }
            }
            for item in &mut f.arena.objects {
                if !matches!(
                    item.kind,
                    ObjectKind::Seed
                        | ObjectKind::Egg
                        | ObjectKind::Bird
                        | ObjectKind::ReturningBird
                ) {
                    continue;
                }
                let same = |o: &&ObjectView| {
                    o.id == item.id
                        && (o.kind == item.kind || (item.kind.is_bird() && o.kind.is_bird()))
                };
                if let (Some(x), Some(y)) = (
                    a.arena.objects.iter().find(same),
                    b.arena.objects.iter().find(same),
                ) && continuous_object_motion(x, y, b.tick - a.tick)
                    && continuous_object_motion(y, item, f.tick - b.tick)
                {
                    item.xyz = object_position(f.arena.map, x, y, b.tick - a.tick, mix);
                    item.yaw = heading_between(x.yaw, y.yaw, mix);
                    if item.kind.is_bird() {
                        item.kind = x.kind;
                        item.velocity = std::array::from_fn(|axis| {
                            let start = f32::from(x.velocity[axis]);
                            (start + (f32::from(y.velocity[axis]) - start) * mix).round() as i8
                        });
                    }
                }
            }
        }
        f.separate_view_contacts();
        Some(f)
    }
    /// Apply a reliable authority message: a standings page or the kill feed.
    pub fn standings(&mut self, bytes: &[u8]) {
        if let Some(feed) = KillFeed::read(bytes) {
            // The deciding frag can share the final tick with the outcome.
            self.kills.merge(feed.records);
            return;
        }
        if self.finished.is_none()
            && let Some(s) = decode::<Standings>(bytes, 1024)
            && s.version == VERSION
            && s.scores.len() <= 80
            && s.scores.iter().all(|row| usize::from(row.rider) < RIDERS)
        {
            if s.outcome.is_some() && s.scores.len() < 80 {
                self.finished = s.outcome;
            }
            if s.first {
                self.scores.clear();
            }
            self.scores
                .extend(s.scores.into_iter().map(|row| (row.id, row)));
            if let Some(id) = self.latest.as_ref().map(|frame| frame.id) {
                let allies = self.allies_of(id);
                if let Some(frame) = &mut self.latest {
                    frame.allies = allies;
                }
            }
            self.started = (s.started != WAITING_FOR_RIVAL).then_some(s.started);
            if let Some(frame) = &mut self.latest
                && let Some(winner) = s.outcome
            {
                frame.outcome = Some(winner);
            }
        }
    }
    pub fn age_ms(&self) -> f32 {
        self.last_arrival
            .map_or(0., |a| a.elapsed().as_secs_f32() * 1000.)
            + self.rtt_ms * 0.5
    }
    pub fn immediate_correction(&self) -> f32 {
        self.immediate_correction
    }
    pub fn snapshot_delayed(&self) -> bool {
        self.finished.is_none()
            && self
                .last_arrival
                .is_some_and(|last| last.elapsed() >= std::time::Duration::from_millis(800))
    }
    pub fn input_lead(&self) -> u32 {
        (self.rtt_ms * 0.03).ceil().clamp(0., 12.) as u32 + 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lan_view_accepts_only_snapshots_for_its_seat() {
        let mut first = crate::Exhibition::new().frame().unwrap();
        let mut view = ClientView::default();
        first.tick = 25;
        view.expect_rider(first.id + 1);
        let mut wire = vec![0];
        wire.extend(encode(&first));
        view.receive_wire(&wire);
        assert!(view.latest.is_none());
        first.id += 1;
        view.receive(&encode(&first));
        assert_eq!(view.latest.unwrap().tick, 25);
    }

    #[test]
    fn a_locally_predicted_shot_is_reported_once_before_authority_updates() {
        let mut snapshot = crate::Exhibition::new().frame().unwrap();
        snapshot.tick = 20;
        snapshot.own = Rider::spawn(snapshot.id, 0);
        snapshot.others.clear();
        let mut view = ClientView::default();
        view.receive(&encode(&snapshot));
        let fire = Input {
            buttons: FIRE,
            ..Input::default()
        };
        view.packet(fire);
        assert_eq!(view.take_fired_weapon(), Some(Weapon::Laser));
        assert_eq!(view.predicted.unwrap().shot, snapshot.own.shot);

        snapshot.tick += 1;
        view.receive(&encode(&snapshot));
        assert_eq!(view.take_fired_weapon(), None);
        view.packet(fire);
        assert_eq!(view.take_fired_weapon(), None);
    }

    #[test]
    fn a_late_impact_eases_along_clear_surfaces_without_crossing_cover() {
        let map = ArenaId::Coop;
        let air = Vec3::new(33., 14., 8.);
        assert_eq!(correction_offset(map, air, Vec3::X * 2.), Vec3::X * 2.);
        assert_eq!(correction_offset(map, air, Vec3::X * 5.), Vec3::X * 3.);
        assert_eq!(correction_offset(map, air, Vec3::X * 8.), Vec3::ZERO);
        let above_floor = Vec3::new(33., 1., 8.);
        assert_eq!(
            correction_offset(map, above_floor, -Vec3::Y * 5.),
            Vec3::ZERO
        );
        assert_eq!(
            correction_offset(map, above_floor, -Vec3::Y * 2.),
            Vec3::ZERO
        );
        assert_eq!(
            correction_offset(map, above_floor, Vec3::new(2., -2., 0.)),
            Vec3::X * 2.
        );
        assert_eq!(
            correction_offset(map, Vec3::new(8.7, 1.11, -33.55), Vec3::Z * 2.32),
            Vec3::ZERO
        );
    }

    #[test]
    fn small_lan_adjustments_preserve_the_current_easing_window() {
        let mut snapshot = crate::Exhibition::new().frame().unwrap();
        snapshot.tick = 18;
        snapshot.own.pos = Vec3::new(33., 14., 8.);
        let mut view = ClientView::default();
        let receive = |view: &mut ClientView, snapshot: &mut Snapshot| {
            snapshot.tick += 1;
            let mut frame = vec![0];
            frame.extend(encode(snapshot));
            view.receive_wire(&frame);
        };
        receive(&mut view, &mut snapshot);
        view.predicted.as_mut().unwrap().pos.x += 1.;
        receive(&mut view, &mut snapshot);
        view.elapse(0.05);
        assert_eq!(view.easing_left, 0.05);

        snapshot.own.pos.x += 0.08;
        receive(&mut view, &mut snapshot);
        assert_eq!(view.easing_left, 0.05);
        view.elapse(0.05);
        assert_eq!(view.offset, Vec3::ZERO);
    }

    #[test]
    fn delayed_death_frames_the_authoritative_corpse_until_respawn() {
        let mut view = ClientView::default();
        let mut snapshot = Snapshot {
            arena: Default::default(),
            version: VERSION,
            tick: 1,
            id: 1,
            own: Rider::spawn(1, 0),
            last_unseat: 0,
            last_frag: Default::default(),
            eliminated_by: None,
            confirmed_peck: false,
            others: vec![],
            trial: Trial::default(),
            outcome: None,
            practice: false,
            allies: Vec::new(),
            cake: None,
            gallery: None,
            twists: Default::default(),
            honked: false,
            couched: false,
            bunting: 0,
            furthest: None,
            breakaway: None,
            bot_level: None,
            drafting: false,
        };
        view.receive(&encode(&snapshot));

        snapshot.tick += 1;
        snapshot.own.pos.x += 12.;
        snapshot.own.hp = 0;
        snapshot.own.dead = 119;
        view.receive(&encode(&snapshot));
        view.elapse(0.25);
        assert_eq!(view.predicted.unwrap(), snapshot.own);
        assert_eq!(view.frame().unwrap().own.pos, snapshot.own.pos);
        assert_eq!(view.max_death_camera_offset, 12.);
        snapshot.tick += 120;
        snapshot.own = Rider::spawn(1, 1);
        view.receive(&encode(&snapshot));
        assert_eq!(view.frame().unwrap().own.pos, snapshot.own.pos);
    }
}

#[cfg(test)]
mod scene_motion_tests {
    use super::*;

    #[test]
    fn the_recall_turn_stays_clear_of_the_coop_pit_wall() {
        let map = ArenaId::Coop;
        let a = ObjectView {
            id: 42,
            kind: ObjectKind::ReturningBird,
            xyz: pack(Vec3::new(-4.21875, 0., -42.125)),
            velocity: [-15, 0, 70],
            yaw: 0,
            livery: 0,
            life_left: 0,
        };
        let b = ObjectView {
            xyz: pack(Vec3::new(-8.6796875, 0.0078125, -28.632813)),
            velocity: [-32, 0, 64],
            ..a
        };
        let mut prev = unpack(a.xyz);
        let clear = |start: Vec3, end: Vec3| {
            map.trace(start + Vec3::Y * 0.04, end - start, RADIUS, HEIGHT)
                .is_none()
        };
        assert!(!clear(prev, unpack(b.xyz)));
        for i in 1..=24 {
            let next = unpack(object_position(map, &a, &b, 12, i as f32 / 24.));
            assert!(clear(prev, next));
            assert!((0.55..0.64).contains(&prev.distance(next)));
            prev = next;
        }
        assert_eq!(prev, unpack(b.xyz));
    }

    #[test]
    fn a_fast_recall_moves_between_sparse_packets_and_aim_uses_the_visible_tick() {
        let game = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            42,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.tick = 100;
        let from = Vec3::new(-3., 0.01, -44.);
        let bird = ObjectView {
            id: 42,
            kind: ObjectKind::ReturningBird,
            xyz: pack(from),
            velocity: [0, 0, 72],
            yaw: 0,
            livery: 0,
            life_left: 0,
        };
        s.arena.objects = vec![bird];
        let mut v = ClientView::default();
        v.receive(&encode(&s));
        v.last_arrival = None;
        s.tick += 12;
        let to = from + Vec3::Z * RETURN_SPEED * DT * 12.;
        s.arena.objects[0].xyz = pack(to);
        v.receive(&encode(&s));
        for tick in 1..=12 {
            v.elapse(DT);
            let pos = unpack(v.frame().unwrap().arena.objects[0].xyz);
            assert!(pos.distance(from + Vec3::Z * RETURN_SPEED * DT * tick as f32) < 0.03);
            let input: Inputs = decode(&v.packet(Input::default()), 1024).unwrap();
            assert_eq!(input.frames[0].view, 100 + tick);
        }
        v.elapse(1.);
        assert_eq!(v.frame().unwrap().arena.objects[0].xyz, pack(to));
        let end = &s.arena.objects[0];
        assert!(!continuous_object_motion(
            &ObjectView {
                kind: ObjectKind::Egg,
                ..bird
            },
            end,
            12
        ));
        assert!(!continuous_object_motion(&bird, end, 3));
    }

    #[test]
    fn buffered_aim_and_eggs_cross_the_midpoint_while_hidden_objects_stay_hidden() {
        let game = Game::new(
            Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut first = game.snapshot(1001).unwrap();
        first.tick = 10;
        first.others.truncate(1);
        first.others[0].xyz = [0, 0, 0];
        first.others[0].yaw = 32000;
        first.others[0].pitch = -400;
        first.others[0].speed = 12;
        let egg = ObjectView {
            velocity: [0; 3],
            id: 40,
            kind: ObjectKind::Egg,
            xyz: [10, 20, 30],
            yaw: 0,
            livery: 0,
            life_left: 50,
        };
        first.arena.objects = vec![egg, ObjectView { id: 41, ..egg }];
        let mut last = first.clone();
        last.tick = 12;
        last.others[0].xyz[0] = 256;
        last.others[0].yaw = -32000;
        last.others[0].pitch = 400;
        last.others[0].speed = 20;
        last.arena.objects.truncate(1);
        last.arena.objects[0].xyz[0] += 128;
        let mut view = ClientView::default();
        view.receive(&encode(&first));
        view.receive(&encode(&last));
        view.jitter_ms = 0.;
        view.elapse(DT);
        let frame = view.frame().unwrap();
        let rival = frame.others[0];
        assert_eq!(
            (rival.xyz[0], rival.yaw, rival.pitch, rival.speed),
            (128, i16::MIN, 0, 16)
        );
        assert_eq!(frame.arena.objects.len(), 1);
        assert_eq!(frame.arena.objects[0].xyz, [74, 20, 30]);
        assert_eq!(
            view.latest.as_ref().unwrap().arena.objects[0].xyz,
            [138, 20, 30]
        );
        last.tick = 13;
        last.others[0].hp = 0;
        last.others[0].xyz[0] = 2300;
        view.receive(&encode(&last));
        assert_eq!(view.frame().unwrap().others[0].xyz[0], 2300);
    }
}

#[cfg(test)]
mod final_standings_tests {
    use super::*;
    #[test]
    fn a_two_page_finish_is_complete_before_it_is_used_or_frozen() {
        let mut view = ClientView::default();
        let page = |first: bool, ids: std::ops::RangeInclusive<u64>| Standings {
            version: VERSION,
            first,
            started: 1,
            outcome: Some(1),
            scores: ids
                .map(|id| ScoreEntry {
                    team: 0,
                    id,
                    frags: 2,
                    rider: 0,
                })
                .collect(),
        };
        view.standings(&encode(&page(true, 1..=80)));
        assert_eq!(view.finished, None);
        view.standings(&encode(&page(false, 81..=128)));
        assert_eq!((view.finished, view.scores.len()), (Some(1), 128));
        view.standings(&encode(&page(true, 2..=5)));
        assert_eq!(view.scores.len(), 128);
    }
}
