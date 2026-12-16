//! The foot travels backwards during stance. At arena speeds the bird spends
//! more of each stride in flight while the cadence stays legible.
use character_render::{CharacterAsset, Pose};
use std::collections::BTreeMap;

const AUTHORED_STANCE: f32 = 0.34;

pub fn loose_bird_id(object: u32) -> u64 {
    u64::MAX - u64::from(object)
}

/// Two mounts meeting bill to bill keep to the side they chose on approach.
#[derive(Default)]
pub struct Faceoffs(Vec<([u64; 2], f32)>);

impl Faceoffs {
    pub fn update(&mut self, frame: Option<&peck_session::Snapshot>, use_travel: bool) {
        use peck_session::{Remote, Vec3};
        let mut next = Vec::new();
        if let Some(s) = frame {
            let own = Remote::from_rider(s.id, s.own, s.tick);
            let riders = s
                .others
                .iter()
                .copied()
                .filter(|r| r.id != s.id)
                .chain(std::iter::once(own))
                .filter(|r| r.mounted && r.hp > 0);
            for (i, a) in riders.clone().enumerate() {
                for b in riders.clone().skip(i + 1) {
                    let delta = b.position() - a.position();
                    if delta.length_squared() >= 2.7 * 2.7 {
                        continue;
                    }
                    let heading = |r: Remote| {
                        let yaw = if use_travel { r.heading } else { r.yaw };
                        let (x, z) = (f32::from(yaw) / 10430.378).sin_cos();
                        Vec3::new(x, 0., z)
                    };
                    let (a_dir, b_dir) = (heading(a), heading(b));
                    if a_dir.dot(delta) <= 0. || b_dir.dot(-delta) <= 0. {
                        continue;
                    }
                    let axis = (a_dir - b_dir).normalize_or_zero();
                    let offset = delta.dot(Vec3::Y.cross(axis));
                    let weight = ((2.7 - delta.dot(axis)) / 0.9).clamp(0., 1.)
                        * ((0.75 - offset.abs()) / 0.40).clamp(0., 1.)
                        * ((0.65 - delta.y.abs()) / 0.4).clamp(0., 1.)
                        * ((-a_dir.dot(b_dir) - 0.5) / 0.4).clamp(0., 1.);
                    if weight <= 0.
                        || s.arena
                            .map
                            .occluded(a.position() + Vec3::Y, b.position() + Vec3::Y)
                    {
                        continue;
                    }
                    let pair = [a.id.min(b.id), a.id.max(b.id)];
                    let side = self.0.iter().find(|(ids, _)| *ids == pair).map_or_else(
                        || if offset > 0.03 { -1. } else { 1. },
                        |(_, angle)| angle.signum(),
                    );
                    next.push((pair, side * 0.24 * weight * weight * (3. - 2. * weight)));
                }
            }
        }
        self.0 = next;
    }

    pub fn bend(&self, id: u64) -> f32 {
        self.0
            .iter()
            .filter(|(ids, _)| ids.contains(&id))
            .map(|(_, angle)| *angle)
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.)
    }
}

#[derive(Clone, Copy)]
pub struct Stride {
    pub phase: f32,
    pub touchdown: Option<usize>,
    run_mix: f32,
    stance: f32,
    cadence: f32,
    swing_timing: f32,
}

impl Stride {
    fn new(speed: f32, model_scale: f32) -> Self {
        let t = ((speed - 2.) / 7.).clamp(0., 1.);
        let run_mix = t * t * (3. - 2. * t);
        let sweep = (0.66 + 0.62 * run_mix) * model_scale;
        let cadence = (speed * AUTHORED_STANCE / sweep).min(2.4 + 1.8 * run_mix);
        let stance = (sweep * cadence / speed.max(0.001)).clamp(0.055, AUTHORED_STANCE);
        Self {
            phase: 0.,
            touchdown: None,
            run_mix,
            stance,
            cadence,
            swing_timing: 0.,
        }
    }

    pub fn for_breed(mut self, style: MountStyle, reduce_motion: bool) -> Self {
        if !reduce_motion {
            self.swing_timing = style.swing_timing * self.run_mix;
        }
        self
    }

    fn authored_phase(self) -> f32 {
        let half = (self.phase * 2.).floor() * 0.5;
        let p = self.phase - half;
        half + if p < self.stance {
            p * AUTHORED_STANCE / self.stance
        } else {
            let flight_time = p - self.stance;
            let flight = 0.5 - self.stance;
            let swing = flight_time / flight;
            // Change how quickly the foot recovers in the air while preserving its
            // planted sweep and the timing of the next ground contact.
            let authored_flight = 0.5 - AUTHORED_STANCE;
            AUTHORED_STANCE
                + flight_time * authored_flight / flight
                + self.swing_timing * swing * (1. - swing) * authored_flight
        }
    }
}

#[derive(Clone, Copy)]
pub struct MountStyle {
    swing_timing: f32,
    pub rider_weight: f32,
}

impl MountStyle {
    pub fn for_livery(livery: u64) -> Self {
        let (swing_timing, rider_weight) = match peck_session::Appearance::unpack(livery).breed {
            1 => (-0.30, 1.22), // Salt Heron settles longer into each step.
            2 => (0.26, 0.81),  // Cinder Runner snaps its feet through with less rider sway.
            _ => (0., 1.),
        };
        Self {
            swing_timing,
            rider_weight,
        }
    }
}

#[derive(Default)]
pub struct Strides(BTreeMap<u64, (f32, f32)>);
impl Strides {
    /// The rendered stride can come from the saddle bird or the chase model.
    pub fn planted_side(&self, id: u64) -> Option<usize> {
        self.0.get(&id).map(|(_, phase)| usize::from(*phase >= 0.5))
    }
    pub fn rider_foot(&self, s: &peck_session::Snapshot) -> Option<usize> {
        let moving = if s.own.kit.foot_ticks > 0 {
            s.own.speed() > 1.
        } else {
            !s.own.crouched && s.own.speed() > 2.
        };
        (s.own.hp > 0 && s.own.grounded && moving)
            .then(|| self.planted_side(s.id))
            .flatten()
    }
    pub fn jockey(&mut self, id: u64, clock: f32, speed: f32) -> Stride {
        self.advance(id, clock, speed, 0.86)
    }
    /// A jockey on foot has put `side` down, so footfall sounds can tell a left step from a right.
    pub fn plant(&mut self, id: u64, clock: f32, side: usize) {
        self.0
            .insert(id, (clock, if side == 0 { 0.25 } else { 0.75 }));
    }
    /// Where in its stride this rider's mount is, 0..1 per full cycle.
    pub fn phase(&self, id: u64) -> Option<f32> {
        self.0.get(&id).map(|(_, phase)| *phase)
    }
    pub fn retain_visible(&mut self, clock: f32) {
        self.0
            .retain(|_, (seen, _)| (0.0..1.).contains(&(clock - *seen)));
    }
    pub fn advance(&mut self, id: u64, clock: f32, speed: f32, model_scale: f32) -> Stride {
        let mut stride = Stride::new(speed, model_scale);
        let state = self.0.entry(id).or_insert((clock, (id % 17) as f32 / 17.));
        stride.phase = (state.1 + (clock - state.0).clamp(0., 0.15) * stride.cadence).fract();
        if (state.1 >= 0.5) != (stride.phase >= 0.5) {
            stride.touchdown = Some(usize::from(stride.phase >= 0.5));
        }
        *state = (clock, stride.phase);
        stride
    }
}

#[derive(Default)]
pub struct GroundImpact(f32);

impl GroundImpact {
    pub fn observe(&mut self, rider: &peck_session::Rider) -> f32 {
        if !rider.grounded {
            self.0 = self.0.max(-rider.vel.y);
            return 0.;
        }
        let descent = std::mem::take(&mut self.0);
        if descent >= 3.8 {
            (descent / 14.).clamp(0.28, 1.)
        } else {
            0.
        }
    }
}

#[derive(Default)]
pub struct JockeyGrip {
    subject: Option<(u64, u32)>,
    clock: f32,
    offset: glam::Vec2,
    landing: GroundImpact,
    brace: f32,
}

impl JockeyGrip {
    /// The grip moves in camera space while the eye and firing direction stay fixed.
    pub fn update(
        &mut self,
        s: &peck_session::Snapshot,
        stride: Stride,
        clock: f32,
        shake: f32,
    ) -> glam::Vec2 {
        let subject = Some((s.id, s.own.spawn_tick));
        let elapsed = clock - self.clock;
        let dt = if self.subject == subject && (0.0..0.25).contains(&elapsed) {
            elapsed
        } else {
            *self = Self::default();
            0.
        };
        self.subject = subject;
        self.clock = clock;

        let phase = stride.phase * std::f32::consts::TAU;
        let pace = if s.own.grounded {
            (s.own.speed() / 5.).clamp(0., 1.)
        } else {
            0.
        };
        let rise = (s.own.vel.y * 0.005).clamp(-0.036, 0.036);
        let target = glam::vec2(
            phase.sin() * 0.025 * pace,
            -(2. * phase).cos() * 0.036 * pace - rise,
        );
        self.offset = self.offset.lerp(target, 1. - (-26. * dt).exp());
        self.brace = (self.brace * (-15. * dt).exp()).max(self.landing.observe(&s.own));
        (self.offset - glam::Vec2::Y * (0.047 * self.brace)) * (4. * shake).clamp(0., 1.6)
    }
}

#[derive(Default)]
pub struct Wings {
    seen: Option<u32>,
    used: bool,
    start: Option<u32>,
}
impl Wings {
    pub fn visible(&self, tick: u32) -> bool {
        self.seen
            .is_some_and(|seen| tick >= seen && tick - seen < 120)
    }
    pub fn stroke_time(&self, tick: u32) -> f32 {
        self.start
            .map_or(0., |start| tick.saturating_sub(start) as f32 / 24.)
    }
    pub fn pose(
        &mut self,
        state: peck_session::RideMotion,
        tick: u32,
        on_bank: bool,
    ) -> &'static str {
        let continuous = self
            .seen
            .is_some_and(|seen| tick >= seen && tick - seen < 16);
        if !continuous || state.grounded() || !state.flapped() {
            self.start = None;
        } else if !self.used {
            self.start = Some(tick);
        }
        self.seen = Some(tick);
        self.used = state.flapped();
        if state.crouched() {
            "Brake"
        } else if state.grounded() {
            "Run"
        } else if self.start.is_some_and(|t| tick.saturating_sub(t) < 24) {
            "Flap"
        } else if on_bank {
            "Surf"
        } else {
            "Glide"
        }
    }
}
pub struct MountClips {
    jog: usize,
    run: usize,
    idle: usize,
    torso: Vec<usize>,
    rest: Pose,
    /// The crouch a landing squats toward, and the bones it moves.
    brake: Option<usize>,
    squat: Vec<usize>,
    /// The base of the neck and the root of the tail, for the turn's lead and lag.
    pub tail: Option<usize>,
}
impl MountClips {
    pub fn new(asset: &CharacterAsset) -> Result<Self, String> {
        let clip = |name| {
            asset
                .clips
                .iter()
                .position(|c| c.name == name)
                .ok_or(format!("Missing mount clip {name}"))
        };
        Ok(Self {
            jog: clip("Jog")?,
            run: clip("Run")?,
            idle: clip("Paddock")?,
            torso: [
                "body", "neck_1", "neck_2", "neck_3", "neck_4", "neck_5", "neck_6", "wing_1_L",
                "wing_1_R",
            ]
            .iter()
            .filter_map(|n| asset.node_index(n))
            .collect(),
            rest: asset.rest_pose(),
            brake: asset.clips.iter().position(|c| c.name == "Brake"),
            squat: [
                "body", "thigh_L", "thigh_R", "shin_L", "shin_R", "tarsus_L", "tarsus_R", "toe_L",
                "toe_R",
            ]
            .iter()
            .filter_map(|n| asset.node_index(n))
            .collect(),
            tail: asset.node_index("tail_1"),
        })
    }
    /// Sink the body and fold the legs `amount` (0 to 1) of the way toward
    /// the braking crouch, which keeps the feet on the ground: a landing's
    /// squat.
    pub fn squat(&self, asset: &CharacterAsset, amount: f32, out: &mut Pose) {
        let amount = amount.clamp(0., 1.);
        if amount <= 0. {
            return;
        }
        let mut crouch = Pose::default();
        asset.sample(self.brake, 0., &mut crouch);
        for &n in &self.squat {
            if let (Some((t, r, _)), Some((ct, cr, _))) = (out.local(n), crouch.local(n)) {
                out.set_translation(n, t.lerp(ct, amount));
                out.set_rotation(n, r.slerp(cr, amount));
            }
        }
    }
    pub fn sample(
        &self,
        asset: &CharacterAsset,
        stride: Stride,
        clip: &str,
        clock: f32,
        out: &mut Pose,
    ) {
        if !matches!(clip, "Run" | "Strike" | "Impact") || stride.cadence < 0.02 {
            let index = if clip == "Run" {
                Some(self.idle)
            } else {
                asset.clips.iter().position(|c| c.name == clip)
            };
            asset.sample(index, clock, out);
            return;
        }
        let phase = stride.authored_phase();
        let mut overlay = Pose::default();
        let primary = if stride.run_mix >= 1. {
            self.run
        } else {
            self.jog
        };
        asset.sample(Some(primary), asset.clips[primary].duration * phase, out);
        if stride.run_mix > 0. && stride.run_mix < 1. {
            asset.sample(
                Some(self.run),
                asset.clips[self.run].duration * phase,
                &mut overlay,
            );
            out.blend(&overlay, stride.run_mix);
        }
        if clip != "Run" {
            asset.sample(
                asset.clips.iter().position(|c| c.name == clip),
                clock,
                &mut overlay,
            );
            for &n in &self.torso {
                if let (Some((_, r, _)), Some((_, rest, _))) =
                    (overlay.local(n), self.rest.local(n))
                {
                    out.rotate(n, rest.inverse() * r);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;
    #[test]
    fn facing_mounts_keep_their_passing_side_through_contact() {
        use peck_session::{Game, Remote, Rider, Rules};
        let mut s = Game::new(
            Rules {
                bots: 2,
                ..Default::default()
            },
            1,
        )
        .snapshot(1001)
        .unwrap();
        s.version = peck_session::ARENA_CONTROL_VERSION - 1;
        s.own.pos = Vec3::new(0., 0., -16.);
        s.own.yaw = 0;
        let mut rival = Rider::spawn(2, 0);
        rival.pos = s.own.pos + Vec3::Z * 1.72;
        rival.yaw = i16::MIN;
        let mut faceoffs = Faceoffs::default();
        for x in [0., 0.05, -0.04] {
            rival.pos.x = x;
            s.others = vec![Remote::from_rider(2, rival, s.tick)];
            faceoffs.update(Some(&s), false);
            assert!(faceoffs.bend(s.id) > 0.20);
            assert_eq!(faceoffs.bend(s.id), faceoffs.bend(2));
        }
        rival.yaw = 0;
        s.others[0] = Remote::from_rider(2, rival, s.tick);
        faceoffs.update(Some(&s), false);
        assert_eq!(faceoffs.bend(s.id), 0.);
    }

    #[test]
    fn arena_passing_cue_follows_the_approach_while_riders_look_sideways() {
        use peck_session::{Game, Remote, Rider, Rules, Twists};
        let mut s = Game::new(
            Rules {
                bots: 2,
                ..Rules::default()
            },
            1,
        )
        .snapshot(1001)
        .unwrap();
        s.version = peck_session::ARENA_CONTROL_VERSION;
        s.twists = Twists::STANDARD;
        s.own.pos = Vec3::new(0., 0., -16.);
        s.own.vel = 12. * Vec3::Z;
        s.own.yaw = 16384;
        let mut rival = Rider::spawn(2, 0);
        rival.pos = s.own.pos + Vec3::Z * 1.72;
        rival.vel = -12. * Vec3::Z;
        rival.yaw = 16384;
        s.others = vec![Remote::from_rider(2, rival, s.tick)];
        let mut faceoffs = Faceoffs::default();
        faceoffs.update(Some(&s), true);
        assert!(faceoffs.bend(s.id) > 0.20);
        faceoffs.update(Some(&s), false);
        assert_eq!(faceoffs.bend(s.id), 0.);
    }
    // Blender's long toe ends here relative to its rest knuckle (glTF Y up, +Z forward).
    fn toe_tip(asset: &CharacterAsset, local: &Pose, side: &str) -> Vec3 {
        let node = asset.node_index(side).unwrap();
        let rest = asset.node_transform(&asset.rest_pose(), node);
        let at_rest = rest.w_axis.truncate() + Vec3::new(0., -0.037, 0.345);
        (asset.node_transform(local, node) * rest.inverse()).transform_point3(at_rest)
    }

    #[test]
    fn exported_running_feet_plant_and_clear_the_ground() {
        for (name, bytes) in crate::scene::BIRDS.into_iter().chain(crate::scene::LODS) {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let clips = MountClips::new(&asset).unwrap();
            let scale = 2.12 * asset.fit.x_axis.x;
            for speed in [3., 8., 20., 28.] {
                let mut stride = Stride::new(speed, scale);
                let mut local = Pose::default();
                for (side, offset) in [("toe_L", 0.), ("toe_R", 0.5)] {
                    let mut planted = Vec::new();
                    let mut apex = 0.0_f32;
                    for i in 0..200 {
                        let t = i as f32 / 200.;
                        stride.phase = (t + offset).fract();
                        clips.sample(&asset, stride, "Run", 0., &mut local);
                        let tip = toe_tip(&asset, &local, side);
                        if t < stride.stance * 0.90 {
                            planted.push(
                                Vec3::new(tip.x, tip.y, tip.z) * scale
                                    + Vec3::Z * (t * speed / stride.cadence),
                            );
                        }
                        apex = apex.max(tip.y * scale);
                    }
                    let first = planted[0];
                    let drift = planted
                        .iter()
                        .map(|p| p.distance(first))
                        .fold(0.0_f32, f32::max);
                    eprintln!(
                        "{name} {side} at {speed} m/s: planted tip drift {drift:.3} m, swing height {apex:.2} m"
                    );
                    assert!(drift < 0.025, "{name} {side}: {drift} m of drift");
                    assert!(apex > 0.12, "{name} {side} stays low throughout the cycle");
                    assert!(
                        first.y.abs() < 0.10,
                        "{name} {side}: missed ground {}",
                        first.y
                    );
                }
            }
        }
    }
    #[test]
    fn all_slide_exports_lower_the_saddle_and_keep_both_toes_on_the_track() {
        for (name, bytes) in crate::scene::BIRDS.into_iter().chain(crate::scene::LODS) {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let index = asset.clips.iter().position(|c| c.name == "Brake").unwrap();
            let saddle = asset.node_index("anchor_saddle").unwrap();
            let scale = 2.12 * asset.fit.x_axis.x;
            let upright = asset.node_transform(&asset.rest_pose(), saddle).w_axis.y;
            let mut local = Pose::default();
            for fraction in [0., 0.22, 0.51, 0.79] {
                asset.sample(
                    Some(index),
                    asset.clips[index].duration * fraction,
                    &mut local,
                );
                let drop = (upright - asset.node_transform(&local, saddle).w_axis.y) * scale;
                println!("{name} slide {fraction}: saddle drop {drop:.2} m");
                assert!(drop > 0.48 && drop < 0.95);
                for side in ["toe_L", "toe_R"] {
                    let foot = toe_tip(&asset, &local, side).y * scale;
                    assert!(foot.abs() < 0.11, "{name} {side} slide foot {foot:.2} m");
                }
            }
        }
    }
    #[test]
    fn jumping_and_surfing_leave_a_single_wingbeat_for_the_second_press() {
        use peck_session::RideMotion;
        let mut wing = Wings::default();
        let air = RideMotion::new(false, false, false);
        let beat = RideMotion::new(false, false, true);
        for state in [air, beat, RideMotion::new(true, true, false)] {
            assert_eq!(peck_session::encode(&state).len(), 1);
        }
        assert_eq!(wing.pose(air, 1, false), "Glide");
        assert_eq!(wing.pose(air, 2, true), "Surf");
        for tick in 3..27 {
            assert_eq!(wing.pose(beat, tick, false), "Flap");
            assert!((wing.stroke_time(tick) - (tick - 3) as f32 / 24.).abs() < 1e-5);
        }
        assert_eq!(wing.pose(beat, 27, false), "Glide");
        assert_eq!(
            wing.pose(RideMotion::new(false, true, false), 28, false),
            "Run"
        );
        assert_eq!(wing.pose(air, 29, false), "Glide");
        assert_eq!(wing.pose(beat, 30, false), "Flap");
        assert_eq!(wing.pose(beat, 170, false), "Glide");
    }
    #[test]
    fn a_jockey_grip_moves_with_the_gait_and_settles_after_landing() {
        let mut frame = peck_session::Game::new(
            peck_session::Rules {
                bots: 1,
                ..Default::default()
            },
            2,
        )
        .snapshot(1001)
        .unwrap();
        frame.own.kit.foot_ticks = 90;
        frame.own.grounded = true;
        frame.own.vel = glam::Vec3::Z * 5.;
        let mut grip = JockeyGrip::default();
        let mut stride = Stride::new(5., 0.86);
        grip.update(&frame, stride, 0., 0.25);
        stride.phase = 0.25;
        assert!(grip.update(&frame, stride, 0.05, 0.25).x > 0.012);

        frame.own.grounded = false;
        frame.own.vel = -glam::Vec3::Y * 12.;
        let falling = grip.update(&frame, stride, 0.10, 0.25);
        assert!(falling.y > 0.);
        frame.own.grounded = true;
        frame.own.vel = glam::Vec3::ZERO;
        let landed = grip.update(&frame, stride, 0.12, 0.25);
        assert!(falling.y - landed.y > 0.042);
        assert_eq!(grip.update(&frame, stride, 0.14, 0.), glam::Vec2::ZERO);
        for step in 8..56 {
            grip.update(&frame, stride, step as f32 / 60. + 0.03, 0.25);
        }
        assert!(grip.update(&frame, stride, 1., 0.25).length() < 0.001);
        frame.own.spawn_tick += 1;
        assert_eq!(grip.update(&frame, stride, 1.016, 0.25), glam::Vec2::ZERO);
    }

    #[test]
    fn accelerating_late_in_a_match_preserves_phase() {
        let mut g = Strides::default();
        let a = g.advance(17, 2000., 8., 0.65);
        let b = g.advance(17, 2000. + 1. / 60., 22., 0.65);
        assert!((b.phase - a.phase).rem_euclid(1.) < 0.08);
        assert_eq!(g.advance(17, 2000. + 1. / 60., 22., 0.65).phase, b.phase);
    }

    #[test]
    fn breed_stride_varies_in_flight_with_fixed_foot_contacts() {
        let salt = MountStyle::for_livery(1);
        let cinder = MountStyle::for_livery(2);
        let mut stride = Stride::new(24., 0.65);
        for phase in [
            0.,
            stride.stance * 0.5,
            stride.stance,
            0.5,
            0.5 + stride.stance,
        ] {
            stride.phase = phase;
            let phase = stride.authored_phase();
            for style in [salt, cinder] {
                assert!((stride.for_breed(style, false).authored_phase() - phase).abs() < 1e-6);
            }
        }

        stride.phase = (stride.stance + 0.5) * 0.5;
        let normal = stride.authored_phase();
        assert!(stride.for_breed(salt, false).authored_phase() < normal - 0.01);
        assert!(stride.for_breed(cinder, false).authored_phase() > normal + 0.01);
        for style in [salt, cinder] {
            assert_eq!(stride.for_breed(style, true).authored_phase(), normal);
        }
    }
}
