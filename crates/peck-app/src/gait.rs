//! The foot travels backwards during stance. At arena speeds the bird spends
//! more of each stride in flight while the cadence stays legible.
use character_render::{CharacterAsset, Pose};
use std::collections::BTreeMap;

const AUTHORED_STANCE: f32 = 0.34;

#[derive(Clone, Copy)]
pub struct Stride {
    pub phase: f32,
    pub touchdown: Option<usize>,
    run_mix: f32,
    stance: f32,
    cadence: f32,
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
        }
    }
    fn authored_phase(self) -> f32 {
        let half = (self.phase * 2.).floor() * 0.5;
        let p = self.phase - half;
        half + if p < self.stance {
            p * AUTHORED_STANCE / self.stance
        } else {
            AUTHORED_STANCE + (p - self.stance) * (0.5 - AUTHORED_STANCE) / (0.5 - self.stance)
        }
    }
}

#[derive(Default)]
pub struct Strides(BTreeMap<u64, (f32, f32)>);
impl Strides {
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
        })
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
    fn accelerating_late_in_a_match_preserves_phase() {
        let mut g = Strides::default();
        let a = g.advance(17, 2000., 8., 0.65);
        let b = g.advance(17, 2000. + 1. / 60., 22., 0.65);
        assert!((b.phase - a.phase).rem_euclid(1.) < 0.08);
        assert_eq!(g.advance(17, 2000. + 1. / 60., 22., 0.65).phase, b.phase);
    }
}
