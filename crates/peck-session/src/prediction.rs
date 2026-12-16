use crate::snapshot_wire;
use peck_core::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct ClientView {
    pub latest: Option<Snapshot>,
    pub predicted: Option<Rider>,
    /// The predicted rider one tick before `predicted`, for drawing between ticks.
    before: Option<Rider>,
    pending: VecDeque<Input>,
    /// Commands still awaiting a real acknowledgement whose elapsed ticks
    /// are already represented by a network snapshot with held input.
    held_ticks: usize,
    /// The leading pending commands the replay leaves out, and the prediction
    /// steps past, until the next snapshot: `held_ticks`, except that a lone
    /// held tick is replayed for a jockey on foot while the ack advances.
    replay_skip: usize,
    /// Leave every held tick out, the lone one too: for A/B network soaks.
    no_held_replay: bool,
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
    /// The last correction in parts, for network diagnostics: the old
    /// prediction, the display offset it still carried, and the new one.
    pub corrected: (Vec3, Vec3, Vec3),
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
            self.held_ticks = self.held_ticks.saturating_sub(1);
            self.replay_skip = self.replay_skip.saturating_sub(1);
        }
        self.before = self.predicted;
        if let (Some(r), Some(s)) = (&mut self.predicted, &self.latest)
            && r.hp > 0
            && s.outcome.is_none()
        {
            if let Some(weapon) = self.motion.step_with_rivals(
                r,
                input,
                s.practice,
                s.tick
                    .saturating_add((self.pending.len() - self.replay_skip) as u32),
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
        self.pending.len() < INPUT_BURST_LIMIT || self.sequence.is_multiple_of(2)
    }
    pub(crate) fn waiting_for_input_ack(&self) -> bool {
        // Keep the newest command inside the authority's acceptance window
        // even when the link stops carrying snapshots for several seconds.
        self.latest
            .as_ref()
            .is_some_and(|s| self.sequence.saturating_sub(s.own.ack) >= 90)
    }
    /// Commands awaiting acknowledgement, including the local input lead.
    pub fn pending_inputs(&self) -> usize {
        self.pending.len()
    }
    /// Pending commands the replay leaves out as already played on held
    /// input, for network diagnostics.
    pub fn held_ticks(&self) -> usize {
        self.held_ticks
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
        let Some(mut s) =
            Snapshot::read(bytes).filter(|s| s.own.kit.selected <= Loadout::SLING_SLOT)
        else {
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
        // During an uplink stall the host advances using the last command
        // without advancing ack. Replaying every missing tick from the newer
        // pose would run the rider forward twice, then pull it back when the
        // next packet arrives. Keep the full send queue and at least one
        // authority burst in the prediction. Fresh taps still go on the wire.
        self.held_ticks = previous_wire_frame
            .filter(|prior| {
                prior.own.ack > 0
                    && prior.own.ack <= s.own.ack
                    && prior.own.hp > 0
                    && s.own.hp > 0
                    && prior.id == s.id
                    && prior.arena.map == s.arena.map
            })
            .map_or(0, |prior| {
                let advanced = s.own.ack - prior.own.ack;
                self.held_ticks
                    .saturating_add((s.tick - prior.tick) as usize)
                    .saturating_sub(advanced as usize)
                    .min(self.pending.len().saturating_sub(INPUT_BURST_LIMIT))
            });
        // A jockey on foot is playing again once the ack advances, and the
        // host plays the next command on the tick after this snapshot. Left
        // out, a lone held tick puts every replayed command, a jump for the
        // returning bird among them, one tick early: the remount comes a tick
        // off the host's, at rest instead of at the bird's run or the other
        // way round. Replay it then; otherwise leave out every held tick.
        let ack_advancing = previous_wire_frame.is_some_and(|prior| s.own.ack > prior.own.ack);
        self.replay_skip = if self.held_ticks == 1
            && s.own.kit.foot_ticks > 0
            && ack_advancing
            && !self.no_held_replay
        {
            0
        } else {
            self.held_ticks
        };
        self.motion.reconcile(s.own.ack, s.own.hp > 0);
        self.motion.observe_rivals(&s, previous_wire_frame);
        self.immediate_correction = 0.;
        let mut r = s.own;
        if r.hp > 0 && s.outcome.is_none() {
            for (n, &i) in self.pending.iter().skip(self.replay_skip).enumerate() {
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
            self.corrected = (old.pos, self.offset, r.pos);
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
        // Keep the drawn position continuous: the correction lives in `offset`.
        if let (Some(old), Some(before)) = (self.predicted, self.before.as_mut()) {
            before.pos += r.pos - old.pos;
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
    /// Stop drawing between ticks until the next input is predicted: on a
    /// tick that does not step this view, the rider holds still.
    pub fn hold_own(&mut self) {
        self.before = self.predicted;
    }
    /// Where to draw the own rider `alpha` of a tick after the previous
    /// predicted tick (0 = previous, 1 = current). Rules, hit tests and the
    /// HUD stay on whole ticks; this is for the camera and the rider's body.
    /// A respawn, a mount or dismount, or a jump over 4 m is drawn at once.
    pub fn own_position_at(&self, alpha: f32) -> Option<Vec3> {
        Some(self.predicted?.pos + self.offset + self.own_shift_at(alpha))
    }
    /// How far the own rider drawn `alpha` of a tick after the previous tick
    /// sits from the whole-tick frame's rider. Zero when the view holds still
    /// or the step is one to draw at once.
    pub fn own_shift_at(&self, alpha: f32) -> Vec3 {
        match (self.before, self.predicted) {
            (Some(b), Some(now))
                if b.spawn_tick == now.spawn_tick
                    && (b.hp > 0) == (now.hp > 0)
                    && (b.dead > 0) == (now.dead > 0)
                    && (b.kit.foot_ticks == 0) == (now.kit.foot_ticks == 0)
                    && b.pos.distance_squared(now.pos) <= 16. =>
            {
                (b.pos - now.pos) * (1. - alpha.clamp(0., 1.))
            }
            _ => Vec3::ZERO,
        }
    }
    /// The frame with the own rider drawn between ticks: see [`Self::own_position_at`].
    pub fn frame_at(&self, alpha: f32) -> Option<Snapshot> {
        let mut f = self.frame()?;
        f.own.pos += self.own_shift_at(alpha);
        Some(f)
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
    /// Turn off the lone held tick's replay for a jockey on foot, for A/B
    /// network diagnostics only.
    pub fn skip_every_held_tick(&mut self, on: bool) {
        self.no_held_replay = on;
    }
    /// Keep a trace of the remount forecast, for network diagnostics.
    pub fn trace_remounts(&mut self, on: bool) {
        self.motion.trace_remounts(on);
    }
    /// The remount forecast the last snapshot corrected, and its replay.
    pub fn remount_traces(&self) -> (&RemountTrace, &RemountTrace) {
        self.motion.remount_traces()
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
        // Extra commands added at startup cannot be taken back. A single
        // RTT spike must not fill the entire host input queue for the rest
        // of a round. Allow two ticks for a paired packet, and reserve half
        // of the authority burst for the real flight time and jitter.
        let one_way = self.rtt_ms * HZ as f32 / 2000.;
        (one_way.ceil() as u32).clamp(2, INPUT_BURST_LIMIT as u32 / 2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_latency_leaves_room_for_live_commands() {
        let mut view = ClientView::default();
        for (ms, ticks) in [(0., 2), (50., 2), (100., 3), (900., 3)] {
            view.rtt_ms = ms;
            assert_eq!(view.input_lead(), ticks);
        }
        for n in 1..=12 {
            view.queue_input(Input::default());
            assert_eq!(view.input_send_due(), n < INPUT_BURST_LIMIT || n % 2 == 0);
        }
    }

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
    fn a_lan_view_accepts_the_third_pickup_slot_and_rejects_out_of_range_selection() {
        let mut snapshot = crate::Exhibition::new().frame().unwrap();
        let mut view = ClientView::default();
        snapshot.tick = 25;
        snapshot.own.kit.slots[2] = Slot {
            weapon: Weapon::Zap,
            ammo: 2,
        };
        snapshot.own.kit.selected = 3;
        view.receive(&encode(&snapshot));
        let kit = view.latest.as_ref().unwrap().own.kit;
        assert_eq!(kit.slots, snapshot.own.kit.slots);
        assert_eq!(kit.handheld(), Weapon::Zap);

        snapshot.tick += 1;
        snapshot.own.kit.selected = 5;
        view.receive(&encode(&snapshot));
        assert_eq!(view.latest.unwrap().tick, 25);
    }

    #[test]
    fn arena_flags_survive_a_partial_ack_and_reprediction() {
        let mut s = crate::Exhibition::new().frame().unwrap();
        s.tick = 20;
        s.twists = Twists::STANDARD;
        s.practice = false;
        s.others.clear();
        s.own = Rider::spawn(1, 0);
        let mut view = ClientView::default();
        view.receive(&encode(&s));
        view.queue_input(Input {
            slot: ARENA_MOVEMENT,
            forward: 127,
            ..Input::default()
        });
        s.own = view.predicted.unwrap();
        s.own.ack = 1;
        s.tick += 1;

        let steer = Input {
            slot: ARENA_MOVEMENT | ANALOG_MOVEMENT | 1,
            side: 84,
            ..Input::default()
        };
        view.queue_input(steer);
        assert_eq!(view.pending_inputs(), 2);
        let predicted = view.predicted.unwrap();
        view.receive(&encode(&s));
        assert_eq!(view.pending_inputs(), 1);
        let packet: Inputs = decode(&view.unacknowledged().unwrap(), 1024).unwrap();
        assert!(
            packet
                .frames
                .iter()
                .all(|i| i.seq == 2 && i.slot == steer.slot)
        );
        let replayed = view.predicted.unwrap();
        assert_eq!(replayed.pos, predicted.pos);
        assert_eq!(replayed.vel, predicted.vel);
    }

    #[test]
    fn a_stalled_ack_does_not_move_a_rider_twice_or_drop_the_send_queue() {
        let wire = |s: &Snapshot| {
            let mut packet = vec![0];
            packet.extend(encode(s));
            packet
        };
        let mut s = crate::Exhibition::new().frame().unwrap();
        s.tick = 300;
        s.twists = Twists::STANDARD;
        s.practice = false;
        s.others.clear();
        s.arena.objects.clear();
        s.own = Rider::spawn(s.id, 0);
        s.own.pos = Vec3::new(52., 0.001, -22.);
        s.own.vel = Vec3::Z * 23.;
        s.own.grounded = true;
        s.own.ack = 270;
        let mut view = ClientView {
            sequence: 270,
            ..Default::default()
        };
        view.receive_wire(&wire(&s));
        let drive = Input {
            forward: 127,
            slot: ARENA_MOVEMENT,
            ..Default::default()
        };
        for _ in 0..10 {
            view.queue_input(drive);
        }
        s.own = view.predicted.unwrap();
        s.own.ack = 270;
        s.tick += 10;
        for _ in 0..7 {
            view.queue_input(drive);
        }
        view.queue_input(Input {
            buttons: JUMP,
            ..drive
        });
        let before = view.predicted.unwrap();
        view.receive_wire(&wire(&s));
        assert_eq!(view.held_ticks, 10);
        assert!(view.predicted.unwrap().pos.distance(before.pos) < 0.01);
        assert_eq!(view.pending_inputs(), 18);
        let packet: Inputs = decode(&view.unacknowledged().unwrap(), 1024).unwrap();
        assert_eq!(packet.frames[0].seq, 288);
        assert_eq!(packet.frames[0].buttons, JUMP);
        s.tick += 8;
        s.own = before;
        s.own.ack = 288;
        view.receive_wire(&wire(&s));
        assert_eq!(view.held_ticks, 0);
        assert_eq!(view.pending_inputs(), 0);
        assert!(view.unacknowledged().is_none());
    }

    fn on_foot_snapshot() -> Snapshot {
        let mut s = crate::Exhibition::new().frame().unwrap();
        s.tick = 300;
        s.twists = Twists::STANDARD;
        s.practice = false;
        s.others.clear();
        s.arena.objects.clear();
        s.own = Rider::spawn(s.id, 0);
        s.own.vel = Vec3::ZERO;
        s.own.grounded = true;
        s.own.kit.foot_ticks = 200;
        s.own.ack = 270;
        s
    }

    fn wire(s: &Snapshot) -> Vec<u8> {
        let mut packet = vec![0];
        packet.extend(encode(s));
        packet
    }

    #[test]
    fn a_stalled_ack_on_foot_does_not_move_a_jockey_twice() {
        let walk = Input {
            forward: 127,
            ..Default::default()
        };
        // Ten held ticks, then one: with no ack advance the jockey on foot
        // is not walked over the held ticks again.
        for held in [10, 1] {
            let mut s = on_foot_snapshot();
            let mut view = ClientView {
                sequence: 270,
                ..Default::default()
            };
            view.receive_wire(&wire(&s));
            for _ in 0..held {
                view.queue_input(walk);
            }
            s.own = view.predicted.unwrap();
            s.own.ack = 270;
            s.tick += held as u32;
            for _ in 0..8 {
                view.queue_input(walk);
            }
            let before = view.predicted.unwrap();
            assert!(before.pos.distance(s.own.pos) > 0.1, "walking");
            view.receive_wire(&wire(&s));
            assert_eq!((view.held_ticks, view.replay_skip), (held, held));
            assert!(view.predicted.unwrap().pos.distance(before.pos) < 0.01);
            assert_eq!(view.pending_inputs(), held + 8);
        }
    }

    #[test]
    fn a_jockey_on_foot_one_held_tick_behind_jumps_on_the_hosts_tick() {
        // The capped Polder miss: the host held one command and has since
        // played two, so it plays the next on the tick after the snapshot.
        // The bird runs back at 72 m/s and comes to rest within reach; the
        // jump on the tick after must find it at rest, as the host does.
        const JUMPS: u32 = 278;
        let bird = |s: &mut Snapshot, metres: f32| {
            s.arena.own_bird = 77;
            s.arena.objects = vec![ObjectView {
                velocity: [0, 0, -72],
                life_left: 0,
                id: 77,
                kind: ObjectKind::ReturningBird,
                livery: 0,
                xyz: pack(s.own.pos + Vec3::Z * metres),
                yaw: 0,
            }];
        };
        let mut s = on_foot_snapshot();
        bird(&mut s, 8. + 3. * RETURN_SPEED * DT);
        let mut view = ClientView {
            sequence: 270,
            ..Default::default()
        };
        view.trace_remounts(true);
        view.receive_wire(&wire(&s));
        let command = |seq: u32| Input {
            buttons: if seq == JUMPS { JUMP } else { 0 },
            ..Default::default()
        };
        for seq in 271..=280 {
            view.queue_input(command(seq));
        }
        let previous = s.clone();
        s.tick += 3;
        s.own.ack = 272;
        s.own.kit.foot_ticks += 3;
        bird(&mut s, 8.);
        view.receive_wire(&wire(&s));
        assert_eq!((view.held_ticks, view.replay_skip), (1, 0));
        let trace = view.remount_traces().1.clone();
        for step in &trace.steps {
            // Command `seq` runs on the host's tick for it.
            assert_eq!(step.tick, s.tick + step.seq - s.own.ack, "{step:?}");
        }
        let mount = trace
            .steps
            .iter()
            .find(|step| step.mounted)
            .expect("no remount");
        assert_eq!((mount.seq, mount.tick), (JUMPS, s.tick + JUMPS - s.own.ack));
        assert!(mount.bird_velocity.length() < 1., "{mount:?}");
        assert_eq!(view.predicted.unwrap().kit.foot_ticks, 0);
        // Leaving the held command out, the jump finds the bird still running.
        let mut skipped = RiderPredictor::default();
        skipped.trace_remounts(true);
        skipped.observe_rivals(&s, Some(&previous));
        let mut r = s.own;
        for (n, seq) in (s.own.ack + 2..=280).enumerate() {
            let _ = skipped.step_with_rivals(
                &mut r,
                command(seq),
                false,
                s.tick + n as u32 + 1,
                &s.arena,
                &s.others,
                &s.allies,
            );
        }
        let early = skipped
            .remount_traces()
            .1
            .steps
            .iter()
            .find(|step| step.mounted)
            .cloned()
            .unwrap();
        assert!(early.bird_velocity.length() > 40., "{early:?}");
        // The skip holds until the next snapshot, past the remount.
        view.queue_input(command(281));
        assert_eq!(view.replay_skip, 0);
        // The diagnostic switch leaves the held tick out again.
        let mut off = ClientView {
            sequence: 270,
            ..Default::default()
        };
        off.skip_every_held_tick(true);
        off.receive_wire(&wire(&previous));
        for seq in 271..=280 {
            off.queue_input(command(seq));
        }
        off.receive_wire(&wire(&s));
        assert_eq!((off.held_ticks, off.replay_skip), (1, 1));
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
    fn a_confirmed_siren_keeps_pending_strafe_inputs_aligned_through_the_throw() {
        // Reduced from the 16-seat capped run at tick 4894. The warning's
        // last tick leads the input acknowledgement by 29 ticks. The next
        // frame reaches this client with 11 more commands still in flight.
        let mut s = Game::new(
            Rules {
                bots: 1,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            42,
        )
        .snapshot(1001)
        .unwrap();
        s.id = 14;
        s.tick = 4893;
        s.others.clear();
        s.drafting = true;
        s.own = Rider::spawn(14, 0);
        s.own.livery = 2;
        s.own.ack = 4864;
        s.own.yaw = -6070;
        s.own.pos = Vec3::new(-13.37229, 1.3271115, -6.082461);
        s.own.vel = Vec3::new(11.243414, -2.333333, 25.363646);
        s.own.grounded = false;
        s.own.hp = 51;
        s.breakaway = Some(BreakawayView {
            emp: 1,
            ..Default::default()
        });
        s.arena.objects = vec![ObjectView {
            kind: ObjectKind::EmpWarning,
            id: 1036,
            xyz: pack(Vec3::new(-21.835938, 0., -5.671875)),
            life_left: 1,
            velocity: [0; 3],
            yaw: 1,
            livery: 0,
        }];
        let mut thrown = s.clone();
        thrown.tick += 1;
        thrown.drafting = false;
        thrown.arena.objects.clear();
        thrown.breakaway = Some(BreakawayView::default());
        thrown.own.ack += 1;
        thrown.own.yaw = -6008;
        thrown.own.pos = Vec3::new(-13.182173, 1.5818336, -5.6609526);
        thrown.own.vel = Vec3::new(23.42046, 10.633795, 0.042239282);
        thrown.own.hp = 1;
        thrown.own.kit.foot_ticks = 1;
        for confirmed in [false, true] {
            let mut encoder = snapshot_wire::Encoder::default();
            let mut view = ClientView {
                sequence: s.own.ack,
                ..Default::default()
            };
            s.arena.objects[0].yaw = i16::from(confirmed);
            view.receive_wire(&encoder.packet(s.tick, None, encode(&s)));
            for n in 1..=12 {
                view.queue_input(Input {
                    yaw: s.own.yaw + 62 * n,
                    side: 127,
                    slot: ARENA_MOVEMENT,
                    livery: 2,
                    ..Default::default()
                });
            }
            let before = view.predicted.unwrap();
            assert_eq!(before.hp, 51, "health waits for the server");
            assert_eq!(before.kit.foot_ticks > 0, confirmed);
            view.receive_wire(&encoder.packet(thrown.tick, Some(s.tick), encode(&thrown)));
            assert_eq!(view.pending.len(), 11);
            let settled = view.predicted.unwrap();
            assert_eq!(settled.hp, 1);
            assert!(
                settled
                    .pos
                    .distance(Vec3::new(-8.888424, 3.1096966, -5.6532106))
                    < 0.01
            );
            if confirmed {
                assert!(view.correction < 0.01, "{}", view.correction);
                assert!(view.immediate_correction() < 0.01);
            } else {
                assert!(view.correction > 4., "{}", view.correction);
            }
        }
    }

    #[test]
    fn delayed_unseat_replays_pending_inputs_and_reports_the_visible_jump() {
        // Reduced v61 capped-link trace for rider 7. The EMP unseated the rider
        // at 909. Reconcile the first on-foot snapshot with two delivery delays.
        let mut mounted = crate::Exhibition::new().frame().unwrap();
        mounted.tick = 904;
        mounted.id = 7;
        mounted.twists = Twists::STANDARD;
        mounted.others.clear();
        mounted.own = Rider::spawn(7, 0);
        mounted.own.ack = 894;
        mounted.own.yaw = -9922;
        mounted.own.pos = Vec3::new(-7.0456324, 2.285943, 82.60997);
        mounted.own.vel = Vec3::new(-4.7254987, -3.1, 8.813049);
        mounted.own.grounded = false;
        mounted.own.prev = JUMP;
        let mut thrown = mounted.clone();
        thrown.tick = 912;
        thrown.own.ack = 902;
        thrown.own.yaw = -9426;
        thrown.own.pos = Vec3::new(-7.8233433, 2.773066, 82.09009);
        thrown.own.vel = Vec3::new(-7.936663, 10.442467, -25.213835);
        thrown.own.hp = 1;
        thrown.own.kit.foot_ticks = 4;

        // Positions at ticks 917 and 923. The longer delay leaves no easing.
        for (last_seq, authority, immediate) in [
            (907, Vec3::new(-8.49, 3.55, 79.99), 2.09),
            (913, Vec3::new(-9.33, 4.27, 77.47), 8.67),
        ] {
            let mut view = ClientView {
                sequence: mounted.own.ack,
                ..Default::default()
            };
            view.receive(&encode(&mounted));
            for seq in mounted.own.ack + 1..=last_seq {
                let t = seq + 3; // Soak input clock for this seat after filling the lead.
                view.queue_input(Input {
                    yaw: (t * 62) as i16,
                    forward: 110,
                    side: if t < 900 { 72 } else { -72 },
                    buttons: JUMP | if t == 915 { FIRE } else { 0 },
                    ..Default::default()
                });
            }
            let before = view.predicted.unwrap().pos;
            view.receive(&encode(&thrown));
            let predicted = view.predicted.unwrap().pos;
            assert!(predicted.distance(authority) < 0.01);
            assert_eq!(view.correction, before.distance(predicted));
            assert!((view.immediate_correction() - immediate).abs() < 0.01);
            let drawn = view.frame().unwrap().own.pos;
            assert!((before.distance(drawn) - view.immediate_correction()).abs() < 0.001);
        }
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
            spotted: vec![],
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

#[cfg(test)]
mod between_ticks {
    use super::*;

    /// A view holding a live rider at `pos`, as after the first snapshot.
    fn view_at(pos: Vec3) -> ClientView {
        let mut s = crate::Exhibition::new().frame().unwrap();
        s.tick = 20;
        s.own = Rider::spawn(s.id, 0);
        s.own.pos = pos;
        s.others.clear();
        let mut view = ClientView::default();
        view.receive(&encode(&s));
        view
    }

    /// One 60 Hz tick as the frame loop runs it: hold, then predict the next
    /// rider (standing in for the movement rules, which `queue_input` runs).
    fn tick(view: &mut ClientView, next: Rider) {
        view.hold_own();
        view.before = view.predicted;
        view.predicted = Some(next);
    }

    /// Run the frame loop's accumulator over `frames` frame times and return
    /// the drawn own position after each frame.
    fn drawn(view: &mut ClientView, speed: f32, frames: impl Iterator<Item = f64>) -> Vec<Vec3> {
        let mut accum = 0f64;
        let mut out = Vec::new();
        for dt in frames {
            accum += dt;
            while accum >= 1. / 60. {
                accum -= 1. / 60.;
                let mut r = view.predicted.unwrap();
                r.pos.x += speed * DT;
                tick(view, r);
            }
            out.push(view.frame_at((accum * 60.) as f32).unwrap().own.pos);
        }
        out
    }

    fn steps(positions: &[Vec3]) -> Vec<f32> {
        positions.windows(2).map(|w| w[0].distance(w[1])).collect()
    }

    #[test]
    fn a_gallop_moves_every_144_hz_frame_by_an_even_step() {
        let mut view = view_at(Vec3::new(0., 1., 0.));
        let positions = drawn(&mut view, 20., std::iter::repeat_n(1. / 144., 600));
        let steps = steps(&positions[10..]);
        assert!(
            steps.iter().all(|&d| d > 0.),
            "a frame repeated its position"
        );
        let mean = steps.iter().sum::<f32>() / steps.len() as f32;
        let variance = steps.iter().map(|d| (d - mean).powi(2)).sum::<f32>() / steps.len() as f32;
        let cv = variance.sqrt() / mean;
        assert!(cv < 0.1, "per-frame displacement varies by {cv}");
        assert!((mean - 20. / 144.).abs() < 0.005, "mean step {mean}");
    }

    #[test]
    fn jittered_60_hz_frames_never_repeat_or_double_a_step() {
        let mut view = view_at(Vec3::new(0., 1., 0.));
        let mut seed = 0x2545_f491_u32;
        let jitter = std::iter::repeat_with(move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            1. / 60. + (f64::from(seed % 2001) / 1000. - 1.) / 1000.
        });
        let positions = drawn(&mut view, 20., jitter.take(600));
        let step = 20. * DT;
        for (n, d) in steps(&positions[10..]).into_iter().enumerate() {
            assert!(
                d > 0.5 * step && d < 1.5 * step,
                "frame {n} moved {d} m, a tick is {step} m"
            );
        }
    }

    #[test]
    fn a_respawn_mount_or_long_jump_is_drawn_at_once() {
        let start = Vec3::new(0., 1., 0.);
        let moved = |view: &mut ClientView, change: &dyn Fn(&mut Rider)| {
            let mut r = view.predicted.unwrap();
            r.pos.x += 0.33;
            change(&mut r);
            tick(view, r);
            view.frame_at(0.5).unwrap().own.pos
        };
        // An ordinary tick blends.
        let mut view = view_at(start);
        let halfway = moved(&mut view, &|_| {});
        assert!((halfway.x - 0.165).abs() < 1e-4);
        // A respawn: a new life, two metres away.
        let mut view = view_at(start);
        let p = moved(&mut view, &|r| {
            r.spawn_tick += 1;
            r.pos.z += 2.;
        });
        assert_eq!(p, view.predicted.unwrap().pos);
        // Dying.
        let mut view = view_at(start);
        let p = moved(&mut view, &|r| r.hp = 0);
        assert_eq!(p, view.predicted.unwrap().pos);
        // Getting off the bird.
        let mut view = view_at(start);
        let p = moved(&mut view, &|r| r.kit.foot_ticks = 1);
        assert_eq!(p, view.predicted.unwrap().pos);
        // A jump over four metres in one tick.
        let mut view = view_at(start);
        let p = moved(&mut view, &|r| r.pos.x += 4.);
        assert_eq!(p, view.predicted.unwrap().pos);
        // A tick that doesn't step the view holds the rider still.
        let mut view = view_at(start);
        moved(&mut view, &|_| {});
        view.hold_own();
        assert_eq!(
            view.frame_at(0.2).unwrap().own.pos,
            view.frame_at(0.9).unwrap().own.pos
        );
    }

    #[test]
    fn predicted_input_moves_the_drawn_rider_smoothly_and_a_correction_keeps_it_still() {
        let mut snapshot = crate::Exhibition::new().frame().unwrap();
        snapshot.tick = 20;
        snapshot.own = Rider::spawn_for(snapshot.arena.map, snapshot.id, 0);
        snapshot.others.clear();
        let mut view = ClientView::default();
        view.receive(&encode(&snapshot));
        let forward = Input {
            forward: 1,
            ..Input::default()
        };
        let mut accum = 0f64;
        let mut last: Option<Vec3> = None;
        for _ in 0..72 {
            accum += 1. / 144.;
            while accum >= 1. / 60. {
                accum -= 1. / 60.;
                view.hold_own();
                view.packet(forward);
            }
            if view.before.is_none() {
                continue; // Before the first predicted tick.
            }
            let alpha = (accum * 60.) as f32;
            let p = view.frame_at(alpha).unwrap().own.pos;
            let (b, now) = (view.before.unwrap().pos, view.predicted.unwrap().pos);
            assert!(p.distance(b) + p.distance(now) <= b.distance(now) + 1e-4);
            if let Some(last) = last {
                assert!(p.distance(last) > 0., "the rider stood still for a frame");
            }
            last = Some(p);
        }
        // The authority places the rider 0.3 m aside: the drawn rider stays put
        // and the correction eases out from there.
        let alpha = (accum * 60.) as f32;
        let drawn = view.frame_at(alpha).unwrap().own.pos;
        snapshot.tick += 1;
        snapshot.own = view.predicted.unwrap();
        snapshot.own.pos.x += 0.3;
        snapshot.own.ack = view.sequence;
        view.receive(&encode(&snapshot));
        let after = view.frame_at(alpha).unwrap().own.pos;
        assert!(drawn.distance(after) < 1e-3, "{drawn} became {after}");
    }
}
