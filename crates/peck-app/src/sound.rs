use crate::ui::Settings;
use peck_session::{BLAST_TICKS, ObjectKind, ObjectView, Snapshot, Vec3, Weapon};
use rodio::{OutputStream, OutputStreamHandle, Sink, Source, buffer::SamplesBuffer};

type Clip = SamplesBuffer<f32>;
fn pcm(bytes: &[u8]) -> Clip {
    SamplesBuffer::new(
        1,
        24000,
        bytes
            .chunks_exact(2)
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32768.)
            .collect::<Vec<_>>(),
    )
}
macro_rules! clip {
    ($name:literal) => {
        pcm(include_bytes!(concat!(
            "../../../assets/audio/",
            $name,
            ".pcm"
        )))
    };
}

/// Stereo image in game coordinates (+Z ahead at zero yaw).
fn stereo(delta: Vec3, yaw: i16, falloff: f32) -> ([f32; 2], u32) {
    let angle = f32::from(yaw) * std::f32::consts::PI / 32768.;
    let (sin, cos) = angle.sin_cos();
    let direction = delta / delta.length().max(0.8);
    let pan = 0.86 * (direction.x * cos - direction.z * sin);
    let gain = 1. / (1. + falloff * delta.length());
    let forward = direction.x * sin + direction.z * cos;
    (
        [(1. - pan).sqrt() * gain, (1. + pan).sqrt() * gain],
        (11000. + 6100. * forward.min(0.)) as u32,
    )
}

fn stereo_source(
    effect: Clip,
    levels: [f32; 2],
    cutoff: u32,
    volume: f32,
    pitch: f32,
) -> impl Source<Item = f32> {
    let source = effect
        .speed(pitch)
        .low_pass(cutoff)
        .amplify(volume.clamp(0., 1.) * 0.65);
    rodio::source::ChannelVolume::new(source, levels.to_vec())
}

fn new_blasts(
    objects: &[ObjectView],
    tick: u32,
    observed: u32,
) -> impl Iterator<Item = &ObjectView> {
    objects.iter().filter(move |o| {
        o.kind == ObjectKind::Explosion
            && tick.saturating_sub(BLAST_TICKS.saturating_sub(u32::from(o.life_left))) > observed
    })
}

fn combat_pressure(s: &Snapshot) -> f32 {
    let recent = [s.own.shot, s.own.hurt_tick, s.own.confirmed_hit]
        .into_iter()
        .chain(
            s.others
                .iter()
                .filter(|r| r.id != s.id && r.position().distance_squared(s.own.pos) < 24. * 24.)
                .map(|r| r.last_shot),
        )
        .max()
        .unwrap_or(0);
    if recent == 0 {
        return 0.;
    }
    let fade = 1. - (s.tick.saturating_sub(recent) as f32 / 150.).min(1.);
    fade * fade
}

#[derive(Default)]
struct AirSounds {
    flapped: bool,
    descent: f32,
}
impl AirSounds {
    fn observe(&mut self, rider: &peck_session::Rider) -> (bool, f32) {
        if rider.hp <= 0 || rider.kit.foot_ticks > 0 {
            *self = Self::default();
            return (false, 0.);
        }
        let flap = rider.flapped && !self.flapped && !rider.grounded;
        self.flapped = rider.flapped;
        let impact = if rider.grounded {
            std::mem::take(&mut self.descent)
        } else {
            self.descent = self.descent.max(-rider.vel.y);
            0.
        };
        (
            flap,
            if impact >= 3.8 {
                (impact / 14.).clamp(0.28, 1.)
            } else {
                0.
            },
        )
    }
}
pub struct Sound {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    effects: [Clip; 10],
    contact: Clip,
    rack: Clip,
    pouch: Clip,
    elimination: Clip,
    impact: Clip,
    flap: Clip,
    landing: Clip,
    motion: AirSounds,
    listener: Option<u64>,
    venues: [Sink; 3],
    active_venue: Option<usize>,
    voice: [Clip; 4],
    loops: [Sink; 3],
    observed: u32,
    score: i16,
    foot: u16,
    hp: i16,
    step: u32,
    planted_side: Option<usize>,
    previous_zap: u16,
}
impl Sound {
    pub fn open() -> Option<Self> {
        let (stream, handle) = OutputStream::try_default().ok()?;
        let mut stems = Vec::new();
        for sample in [clip!("grid"), clip!("chase"), clip!("wind")] {
            let sink = Sink::try_new(&handle).ok()?;
            sink.set_volume(0.);
            sink.append(sample.repeat_infinite());
            stems.push(sink);
        }
        let mut venues = Vec::new();
        for clip in [
            clip!("coop-stands"),
            clip!("gorge-wash"),
            clip!("thornwatch-relay"),
        ] {
            let sink = Sink::try_new(&handle).ok()?;
            sink.pause();
            sink.append(clip.repeat_infinite());
            venues.push(sink);
        }
        Some(Self {
            _stream: stream,
            handle,
            loops: stems.try_into().ok()?,
            effects: [
                clip!("laser"),
                clip!("egg"),
                clip!("seed"),
                clip!("zap"),
                clip!("peck"),
                clip!("sling"),
                clip!("blast"),
                clip!("hoof"),
                clip!("buck"),
                clip!("bell"),
            ],
            contact: clip!("contact"),
            rack: clip!("pickup-rack"),
            pouch: clip!("pickup-pouch"),
            elimination: clip!("elimination"),
            impact: clip!("saddle-impact"),
            flap: clip!("wingbeat"),
            landing: clip!("track-landing"),
            motion: AirSounds::default(),
            listener: None,
            venues: venues.try_into().ok()?,
            active_venue: None,
            voice: [
                clip!("start"),
                clip!("respawn"),
                clip!("finish"),
                clip!("power"),
            ],
            observed: 0,
            score: 0,
            foot: 0,
            hp: 100,
            step: 0,
            planted_side: None,
            previous_zap: 0,
        })
    }
    fn effect(&self, index: usize, volume: f32, speed: f32) {
        let _ = self.handle.play_raw(
            self.effects[index]
                .clone()
                .speed(speed)
                .amplify(volume.clamp(0., 1.) * 0.65),
        );
    }
    fn in_world(&self, effect: &Clip, levels: [f32; 2], cutoff: u32, volume: f32, pitch: f32) {
        let _ = self
            .handle
            .play_raw(stereo_source(effect.clone(), levels, cutoff, volume, pitch));
    }
    pub fn call(&self, index: usize, volume: f32) {
        let _ = self
            .handle
            .play_raw(self.voice[index].clone().amplify(volume.clamp(0., 1.)));
    }
    pub fn click(&self, volume: f32) {
        self.effect(9, volume, 1.);
    }
    pub fn update(
        &mut self,
        s: Option<&Snapshot>,
        cfg: &Settings,
        active: bool,
        collected: crate::pickups::Collection,
        planted_side: Option<usize>,
    ) {
        let speed = s.map_or(0., |f| f.own.speed());
        self.loops[0].set_volume(cfg.music * if active { 0.42 } else { 0.19 });
        self.loops[1].set_volume(
            cfg.music
                * if active {
                    0.12 + (speed / 25.).min(1.) * 0.44 + s.map_or(0., combat_pressure) * 0.36
                } else {
                    0.
                },
        );
        self.loops[2].set_speed(0.79 + speed.min(peck_session::MAX_RIDE_SPEED) * 0.021);
        self.loops[2].set_volume(
            cfg.ambience
                * if active {
                    0.06 + (speed / peck_session::MAX_RIDE_SPEED).min(1.) * 0.72
                } else {
                    0.035
                },
        );
        let venue = s.filter(|_| active).map(|s| s.arena.map as usize);
        if self.active_venue != venue {
            if let Some(i) = self.active_venue {
                self.venues[i].pause();
            }
            if let Some(i) = venue {
                self.venues[i].play();
            }
            self.active_venue = venue;
        }
        if let Some(i) = venue {
            self.venues[i].set_volume(cfg.ambience * (0.58 - (speed / 30.).min(1.) * 0.19));
        }
        let Some(s) = s.filter(|_| active) else {
            self.observed = 0;
            self.planted_side = None;
            return;
        };
        if collected.respawn {
            self.call(1, cfg.voice);
        }
        if let Some((_, _, new)) = collected.weapon {
            let _ = self.handle.play_raw(
                self.rack
                    .clone()
                    .speed(if new { 1. } else { 1.23 })
                    .amplify(cfg.volume * 0.74),
            );
        }
        if collected.health > 0 {
            let _ = self
                .handle
                .play_raw(self.pouch.clone().amplify(cfg.volume * 0.78));
        }
        if s.tick < self.observed
            || self.observed == 0
            || self.listener != Some(s.id)
            || s.own.spawn_tick > self.observed
        {
            self.listener = Some(s.id);
            self.motion = AirSounds {
                flapped: s.own.flapped,
                descent: 0.,
            };
            self.score = s.own.score;
            self.foot = s.own.kit.foot_ticks;
            self.step = s.tick;
            self.observed = s.tick;
            self.hp = s.own.hp;
            self.previous_zap = s.arena.timers[4];
        }
        if s.tick == self.observed {
            return;
        }
        let (flap, landing) = self.motion.observe(&s.own);
        if flap {
            let _ = self
                .handle
                .play_raw(self.flap.clone().amplify(cfg.volume * 0.61));
        }
        if landing > 0. {
            let _ = self.handle.play_raw(
                self.landing
                    .clone()
                    .speed(1.11 - landing * 0.23)
                    .amplify(cfg.volume * landing),
            );
        }
        let power = 1. + s.own.laser_power() * 0.17;
        if s.own.score > self.score {
            let _ = self
                .handle
                .play_raw(self.elimination.clone().amplify(cfg.volume * 0.72));
        } else if s.own.confirmed_hit > self.observed {
            let _ = self
                .handle
                .play_raw(self.contact.clone().amplify(cfg.volume * 0.60));
        }
        self.score = s.own.score;
        if s.own.hurt_tick > self.observed && s.own.hp > 0 {
            let bearing = f32::from(s.own.hurt_bearing) * std::f32::consts::PI / 32768.;
            let (levels, cutoff) =
                stereo(Vec3::new(bearing.sin(), 0., bearing.cos()), s.own.yaw, 0.);
            self.in_world(&self.impact, levels, cutoff, cfg.volume, 1.);
        }
        if s.own.shot > self.observed {
            self.effect(s.own.kit.last_weapon as usize, cfg.volume, power);
        }
        let mut nearby: Vec<_> = s
            .others
            .iter()
            .filter(|r| r.id != s.id && r.last_shot > self.observed)
            .collect();
        nearby.sort_by(|a, b| {
            a.position()
                .distance_squared(s.own.pos)
                .total_cmp(&b.position().distance_squared(s.own.pos))
        });
        for r in nearby.into_iter().take(3) {
            let (levels, cutoff) = stereo(r.position() - s.own.pos, s.own.yaw, 0.07);
            self.in_world(
                &self.effects[r.weapon as usize],
                levels,
                cutoff,
                cfg.volume,
                0.94 + (r.id % 5) as f32 * 0.035,
            );
        }
        let blasts = || new_blasts(&s.arena.objects, s.tick, self.observed);
        let group_gain = 1. / (blasts().count().max(1) as f32).sqrt();
        for b in blasts() {
            let (levels, cutoff) =
                stereo(peck_session::unpack(b.xyz) - s.own.pos, s.own.yaw, 0.055);
            self.in_world(
                &self.effects[6],
                levels,
                cutoff,
                cfg.volume * group_gain,
                1.,
            );
        }
        if s.own.kit.foot_ticks > 0 && self.foot == 0 || (self.hp > 0 && s.own.hp == 0) {
            self.effect(8, cfg.volume, 0.91);
        }
        if self.previous_zap > 0 && s.arena.timers[4] == 0 {
            self.call(3, cfg.voice);
            self.effect(Weapon::Zap as usize, cfg.volume * 0.48, 1.48);
        }
        let mounted_contact = planted_side.is_some() && planted_side != self.planted_side;
        self.planted_side = planted_side;
        let on_foot = s.own.kit.foot_ticks > 0
            && s.tick.saturating_sub(self.step) > (29. - speed.min(24.) * 0.77) as u32;
        if s.own.hp > 0 && s.own.grounded && speed > 2. && (mounted_contact || on_foot) {
            self.step = s.tick;
            self.effect(
                7,
                cfg.volume * (speed / 23.).clamp(0.15, 0.75),
                0.96 + (s.tick % 7) as f32 * 0.025,
            );
        }
        self.previous_zap = s.arena.timers[4];
        self.observed = s.tick;
        self.foot = s.own.kit.foot_ticks;
        self.hp = s.own.hp;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn movement_cues_play_once_and_battle_intensity_decays_at_rest() {
        let game = peck_session::Game::new(
            peck_session::Rules {
                bots: 3,
                ..Default::default()
            },
            42,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.tick = 500;
        s.own.vel = Vec3::ZERO;
        assert_eq!(combat_pressure(&s), 0.);
        s.own.shot = s.tick;
        assert_eq!(combat_pressure(&s), 1.);
        s.tick += 75;
        assert_eq!(combat_pressure(&s), 0.25);
        s.tick += 75;
        assert_eq!(combat_pressure(&s), 0.);
        s.others[0].last_shot = s.tick;
        s.others[0].xyz = s.own.pos.to_array().map(|v| (v * 128.) as i16);
        assert_eq!(combat_pressure(&s), 1.);
        let r = &mut s.own;
        let mut movement = AirSounds::default();
        r.grounded = false;
        assert_eq!(movement.observe(r), (false, 0.));
        r.flapped = true;
        assert_eq!(movement.observe(r), (true, 0.));
        r.vel.y = -9.;
        assert_eq!(movement.observe(r), (false, 0.));
        r.grounded = true;
        r.flapped = false;
        assert!(movement.observe(r).1 > 0.6);
        assert_eq!(movement.observe(r), (false, 0.));
    }
    #[test]
    fn shots_change_ears_when_the_listener_turns() {
        let shot = clip!("seed");
        let mut example = Vec::new();
        let mut energies = Vec::new();
        for (pos, yaw) in [
            (Vec3::X * 8., 0),
            (Vec3::X * 8., i16::MIN),
            (Vec3::Z * 8., 0),
        ] {
            let (levels, cutoff) = stereo(pos, yaw, 0.07);
            let source = stereo_source(shot.clone(), levels, cutoff, 1., 1.);
            assert_eq!(source.channels(), 2);
            let samples: Vec<f32> = source.collect();
            let mut energy = [0.; 2];
            for frame in samples.chunks_exact(2) {
                for ch in 0..2 {
                    energy[ch] += frame[ch] * frame[ch];
                }
            }
            energies.push(energy);
            example.extend(samples);
        }
        let [right, left, centre] = energies.as_slice() else {
            unreachable!()
        };
        assert!(right[1] > 10. * right[0] && left[0] > 10. * left[1]);
        assert!((centre[0] - centre[1]).abs() < 0.00001);
        assert!(stereo(-Vec3::Z, 0, 0.).1 < stereo(Vec3::Z, 0, 0.).1);
        println!(
            "8 m shotgun, normalised channel powers L/R. Right {:.3}/{:.3}, turned {:.3}/{:.3}, centre {:.3}/{:.3}.",
            right[0], right[1], left[0], left[1], centre[0], centre[1]
        );
        if let Some(path) = std::env::var_os("PECK_AUDIO_CAPTURE") {
            let bytes: Vec<_> = example
                .into_iter()
                .flat_map(|s| ((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes())
                .collect();
            std::fs::write(path, bytes).unwrap();
        }
    }

    #[test]
    fn simultaneous_blasts_sound_once_across_skipped_snapshots() {
        let demo = |id, life_left| ObjectView {
            velocity: [0; 3],
            id,
            life_left,
            kind: ObjectKind::Explosion,
            livery: 0,
            xyz: [0; 3],
            yaw: 0,
        };
        let blasts = [demo(1, 12), demo(2, 23), demo(3, 24), demo(4, 24)];
        assert_eq!(
            new_blasts(&blasts, 100, 97)
                .map(|v| v.id)
                .collect::<Vec<_>>(),
            vec![2, 3, 4]
        );
        assert_eq!(new_blasts(&blasts, 100, 100).count(), 0);
        let next = blasts.map(|mut o| {
            o.life_left -= 1;
            o
        });
        assert_eq!(new_blasts(&next, 101, 100).count(), 0);
    }
}
