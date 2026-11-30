use peck_core::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct ClientView {
    pub latest: Option<Snapshot>,
    pub predicted: Option<Rider>,
    pending: VecDeque<Input>,
    sequence: u32,
    motion: RiderPredictor,
    history: VecDeque<Snapshot>,
    offset: Vec3,
    pub correction: f32,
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
    pub started: Option<u32>,
    pub finished: Option<u64>,
    pub gaps: u64,
    pub received: u64,
    last_arrival: Option<std::time::Instant>,
    elapsed: f32,
    previous_tick: u32,
}
fn position_between(a: [i16; 3], b: [i16; 3], mix: f32) -> [i16; 3] {
    std::array::from_fn(|k| {
        (f32::from(a[k]) + (f32::from(b[k]) - f32::from(a[k])) * mix).round() as i16
    })
}
fn heading_between(a: i16, b: i16, mix: f32) -> i16 {
    a.wrapping_add((f32::from(b.wrapping_sub(a)) * mix).round() as i16)
}
impl ClientView {
    pub fn packet(&mut self, mut input: Input) -> Vec<u8> {
        self.sequence += 1;
        input.seq = self.sequence;
        input.view = self
            .latest
            .as_ref()
            .map_or(0, |s| s.tick.saturating_sub(self.interpolation_ticks()));
        self.pending.push_back(input);
        if self.pending.len() > 160 {
            self.pending.pop_front();
        }
        if let (Some(r), Some(s)) = (&mut self.predicted, &self.latest)
            && r.hp > 0
            && s.outcome.is_none()
        {
            self.motion.step(
                r,
                input,
                s.practice,
                s.tick.saturating_add(self.pending.len() as u32),
                &s.arena,
            );
        }
        self.unacknowledged().expect("input was just queued")
    }
    pub fn input_send_due(&self) -> bool {
        // Four consecutive commands travel in every datagram. On a backed-up
        // link pair commands into one packet while keeping prediction at 60 Hz.
        self.pending.len() < 18 || self.sequence.is_multiple_of(2)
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
        (2. + (self.jitter_ms * 0.06).clamp(0., 4.)).round() as u32
    }
    pub fn receive_wire(&mut self, packet: &[u8]) {
        if packet.is_empty() || packet.len() > 1024 {
            return;
        }
        let mut expanded = [0u8; 1023];
        let payload = match packet[0] {
            0 => &packet[1..],
            1 => {
                let Ok(len) = lz4_flex::block::decompress_into(&packet[1..], &mut expanded) else {
                    return;
                };
                &expanded[..len]
            }
            _ => return,
        };
        self.receive_counted(payload, packet.len());
    }
    pub fn receive(&mut self, bytes: &[u8]) {
        self.receive_counted(bytes, bytes.len());
    }
    fn receive_counted(&mut self, bytes: &[u8], wire_len: usize) {
        let Some(mut s) = Snapshot::read(bytes) else {
            return;
        };
        s.outcome = self.finished.or(s.outcome);
        if s.tick <= self.previous_tick {
            return;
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
        self.received_bytes += wire_len as u64;
        self.max_wire = self.max_wire.max(wire_len);
        self.previous_tick = s.tick;
        self.elapsed = 0.;
        self.max_payload = self.max_payload.max(bytes.len());
        while self.pending.front().is_some_and(|i| i.seq <= s.own.ack) {
            self.pending.pop_front();
        }
        self.motion.reconcile(s.own.ack, s.own.hp > 0);
        let mut r = s.own;
        if r.hp > 0 && s.outcome.is_none() {
            for (n, &i) in self.pending.iter().enumerate() {
                self.motion.step(
                    &mut r,
                    i,
                    s.practice,
                    s.tick.saturating_add(n as u32 + 1),
                    &s.arena,
                );
            }
        }
        if s.own.dead > 0 {
            // The server can announce a death after the player has already seen
            // several more frames of movement. Hold the last camera position while
            // the authoritative corpse and its acknowledged inputs stay exact.
            if let Some(old) = self.predicted {
                self.offset = old.pos + self.offset - r.pos;
            }
            self.max_death_camera_offset = self.max_death_camera_offset.max(self.offset.length());
            self.correction = 0.;
            self.easing_left = 0.;
        } else if self.latest.as_ref().is_some_and(|prior| prior.own.dead > 0) {
            self.correction = 0.;
            self.offset = Vec3::ZERO;
            self.easing_left = 0.;
        } else if let Some(old) = self.predicted {
            let error = old.pos + self.offset - r.pos;
            self.correction = error.length();
            self.easing_left = 0.10;
            self.offset = if self.correction < 3. {
                error
            } else {
                Vec3::ZERO
            };
        }
        self.predicted = Some(r);
        self.history.push_back(s.clone());
        if self.history.len() > 16 {
            self.history.pop_front();
        }
        self.latest = Some(s);
    }
    pub fn elapse(&mut self, dt: f32) {
        self.elapsed += dt;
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
        let render =
            f.tick as f32 - self.interpolation_ticks() as f32 + (self.elapsed * HZ as f32).min(1.);
        let lo = self.history.iter().rev().find(|s| s.tick as f32 <= render);
        let hi = self.history.iter().find(|s| s.tick as f32 >= render);
        if let (Some(a), Some(b)) = (lo, hi) {
            let mix = ((render - a.tick as f32) / (b.tick - a.tick).max(1) as f32).clamp(0., 1.);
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
                let same = |o: &&ObjectView| o.id == item.id && o.kind == item.kind;
                if let (Some(x), Some(y)) = (
                    a.arena.objects.iter().find(same),
                    b.arena.objects.iter().find(same),
                ) && unpack(x.xyz).distance_squared(unpack(y.xyz)) <= 64.
                    && unpack(y.xyz).distance_squared(unpack(item.xyz)) <= 64.
                {
                    item.xyz = position_between(x.xyz, y.xyz, mix);
                    item.yaw = heading_between(x.yaw, y.yaw, mix);
                }
            }
        }
        Some(f)
    }
    pub fn standings(&mut self, bytes: &[u8]) {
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
    pub fn input_lead(&self) -> u32 {
        (self.rtt_ms * 0.03).ceil().clamp(0., 12.) as u32 + 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_death_keeps_the_camera_steady_and_the_corpse_authoritative() {
        let mut view = ClientView::default();
        let mut snapshot = Snapshot {
            arena: Default::default(),
            version: VERSION,
            tick: 1,
            id: 1,
            own: Rider::spawn(1, 0),
            others: vec![],
            trial: Trial::default(),
            outcome: None,
            practice: false,
        };
        view.receive(&encode(&snapshot));
        let visible = view.frame().unwrap().own.pos;
        snapshot.tick += 1;
        snapshot.own.pos.x += 12.;
        snapshot.own.hp = 0;
        snapshot.own.dead = 119;
        view.receive(&encode(&snapshot));
        view.elapse(0.25);
        assert_eq!(view.predicted.unwrap(), snapshot.own);
        assert_eq!(view.frame().unwrap().own.pos, visible);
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
