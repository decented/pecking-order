//! Procedural animation for the jockey rigs, on foot and in the saddle.
//!
//! The authored clips carry only a stance, a seated ride and a dismount fling, so the
//! locomotion is built here: stride-locked two-bone legs whose planted feet stay put in the
//! world, a torso that twists toward the aim inside a limit, an aimed weapon arm, breathing and
//! fidgets, and a closed-form hit flinch. Every layer is a pure function of what the snapshot
//! says plus a little per-rider state, and every bone is looked up once, by name, at load, so a
//! rig that lacks one keeps its authored pose there.
use crate::rival_marker::{Crown, CrownMesh};
use character_render::{CharacterAsset, Pose};
use glam::{Mat3, Mat4, Quat, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

const HZ: f32 = 60.;
/// Metres a rig that is posed by its authored run covers per cycle of it.
const AUTHORED_STRIDE: f32 = 1.9;
/// A ragdoll fades in from the last live pose over this many ticks.
pub const HANDOFF_TICKS: u32 = 7;
/// The torso may twist this far from the way the legs face.
pub const TWIST_LIMIT: f32 = 70. * PI / 180.;
/// The longest stride, in model units, either side of the hips.
const REACH: f32 = 0.38;
/// How long a flinch lasts. Past it the layer is exactly zero.
pub const FLINCH_SECONDS: f32 = 0.26;
/// Both feet are down in these two phases of the cycle.
const SETTLE: [f32; 2] = [0.075, 0.575];

fn wrap(a: f32) -> f32 {
    (a + PI).rem_euclid(TAU) - PI
}
fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}
/// Move `now` toward `target` at a steady rate that takes `seconds` to cross 0..1.
fn ramp(now: f32, target: f32, dt: f32, seconds: f32) -> f32 {
    now + (target - now).clamp(-dt / seconds, dt / seconds)
}
fn follow(now: f32, target: f32, dt: f32, tau: f32) -> f32 {
    target + (now - target) * (-dt / tau).exp()
}
fn follow_angle(now: f32, target: f32, dt: f32, tau: f32) -> f32 {
    now + wrap(target - now) * (1. - (-dt / tau).exp())
}
/// A steady number in 0..1 for a rider and a purpose.
fn hash(id: u64, salt: u64) -> f32 {
    let mut x = id
        .wrapping_add(salt.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    ((x ^ (x >> 31)) >> 40) as f32 / 16_777_216.
}
fn rotation(m: &Mat4) -> Quat {
    Quat::from_mat3(&Mat3::from_mat4(*m)).normalize()
}
/// The yaw, as a rotation about +Y from +Z, of a ground-plane vector.
fn heading(v: Vec2) -> f32 {
    v.x.atan2(v.y)
}
fn along(angle: f32) -> Vec2 {
    Vec2::new(angle.sin(), angle.cos())
}
/// The model's own +X, which is the rider's left, as a ground-plane vector.
fn left_of(angle: f32) -> Vec2 {
    Vec2::new(angle.cos(), -angle.sin())
}
/// The inverse of [`into_model`].
fn out_of_model(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(v.x * c + v.y * s, -v.x * s + v.y * c)
}
/// A ground-plane vector in the axes of a model turned by `angle` about +Y.
fn into_model(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    Vec2::new(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// The flinch envelope for a hit `age` ticks old: 0 on the hit tick, a snap to 1 within three
/// ticks, a small overshoot the other way, and exactly 0 from [`FLINCH_SECONDS`] on.
pub fn flinch(age: u32) -> f32 {
    let t = age as f32 / HZ;
    if t >= FLINCH_SECONDS {
        return 0.;
    }
    let u = t / FLINCH_SECONDS;
    1.8 * smooth(t / 0.033) * (1. - u).powi(2) * (TAU * 1.5 * t).cos()
}
/// How hard a hit that took `damage` hit points flinches.
pub fn flinch_scale(damage: f32) -> f32 {
    (0.45 + damage / 55.).clamp(0.45, 1.25)
}

/// A two-bone limb whose tip is placed in model space.
#[derive(Clone)]
struct Limb {
    parent: usize,
    upper: usize,
    lower: usize,
    tip: Option<usize>,
    l1: f32,
    l2: f32,
    upper_rest: Quat,
    lower_rest: Quat,
    tip_rest: Quat,
    upper_axis: Vec3,
    lower_axis: Vec3,
    /// The way the lower bone points in its own axes, from its child's offset.
    lower_dir: Vec3,
    /// The boot's toe, in the lower bone's own axes.
    toe: Vec3,
    tip_axis: Vec3,
}

impl Limb {
    fn grip(&self, nodes: &[Mat4]) -> Vec3 {
        self.tip.map_or_else(
            || nodes[self.lower].transform_point3(self.lower_dir * self.l2),
            |tip| nodes[tip].w_axis.truncate(),
        )
    }

    fn new(
        asset: &CharacterAsset,
        rest: &Pose,
        nodes: &[Mat4],
        names: [&str; 2],
        tip: Option<&str>,
        sole: Option<f32>,
        reach: Option<Vec3>,
    ) -> Option<Self> {
        let upper = asset.node_index(names[0])?;
        let lower = asset.node_index(names[1])?;
        let tip = tip.and_then(|n| asset.node_index(n));
        let l1 = rest.local(lower)?.0.length();
        let upper_rest = rotation(&nodes[upper]);
        let lower_rest = rotation(&nodes[lower]);
        let tip_rest = tip.map_or(Quat::IDENTITY, |t| rotation(&nodes[t]));
        // A bone points at its child, whichever of its own axes that happens to be.
        let upper_dir = rest.local(lower)?.0.try_normalize()?;
        let lower_dir = tip
            .and_then(|t| rest.local(t)?.0.try_normalize())
            .or_else(|| reach?.try_normalize())
            .unwrap_or(upper_dir);
        let lower_axis = lower_rest * lower_dir;
        let l2 = match (tip, sole) {
            (Some(t), _) => rest.local(t)?.0.length(),
            (None, None) if reach.is_some() => reach?.length(),
            (None, Some(ground)) => {
                let reach = (nodes[lower].w_axis.y - ground) / lower_axis.y.abs().max(0.2);
                reach.clamp(l1 * 0.5, l1 * 1.3)
            }
            (None, None) => return None,
        };
        if l1 < 1e-3 || l2 < 1e-3 {
            return None;
        }
        Some(Self {
            parent: asset.node_parent(upper)?,
            upper,
            lower,
            tip,
            l1,
            l2,
            upper_rest,
            lower_rest,
            tip_rest,
            upper_axis: upper_rest * upper_dir,
            lower_dir,
            lower_axis,
            toe: lower_rest.inverse() * Vec3::Z,
            tip_axis: tip_rest * lower_dir,
        })
    }

    /// Bend this limb so its tip lands on `target` (or as near as it reaches), with the middle
    /// joint toward `pole`. `nodes` is the current model-space pose, whose parents are final.
    /// `toe` turns a boot to face a direction; `point` aims the bone past the tip. Returns the
    /// lower bone as placed, in model space.
    fn solve(
        &self,
        nodes: &[Mat4],
        pose: &mut Pose,
        target: Vec3,
        pole: Vec3,
        toe: Option<Vec3>,
        point: Option<Vec3>,
    ) -> Mat4 {
        let root = nodes[self.upper].w_axis.truncate();
        let parent = rotation(&nodes[self.parent]);
        let to = target - root;
        let reach = (self.l1 + self.l2) * 0.999;
        let least = (self.l1 - self.l2).abs() + 0.002;
        let dist = to.length().clamp(least, reach);
        let line = to.try_normalize().unwrap_or(Vec3::NEG_Y);
        let a = (self.l1 * self.l1 - self.l2 * self.l2 + dist * dist) / (2. * dist);
        let h = (self.l1 * self.l1 - a * a).max(0.).sqrt();
        let bend = (pole - line * pole.dot(line))
            .try_normalize()
            .unwrap_or_else(|| line.any_orthonormal_vector());
        let middle = root + line * a + bend * h;
        let tip = root + line * dist;
        let d1 = (middle - root) / self.l1;
        let d2 = ((tip - middle) / self.l2).normalize_or(Vec3::NEG_Y);
        let upper = Quat::from_rotation_arc(self.upper_axis, d1.normalize_or(Vec3::NEG_Y))
            * self.upper_rest;
        let mut lower = Quat::from_rotation_arc(self.lower_axis, d2) * self.lower_rest;
        if let Some(face) = toe {
            // Roll the boot about its own bone until the toe points where the stride goes.
            let now = lower * self.toe;
            let flat = |v: Vec3| v - d2 * v.dot(d2);
            let (from, want) = (flat(now), flat(face));
            if from.length_squared() > 1e-6 && want.length_squared() > 1e-6 {
                let angle = d2.dot(from.cross(want)).atan2(from.dot(want));
                lower = Quat::from_axis_angle(d2, angle) * lower;
            }
        }
        pose.set_rotation(self.upper, parent.inverse() * upper);
        pose.set_rotation(self.lower, upper.inverse() * lower);
        if let (Some(tip_node), Some(dir)) = (self.tip, point) {
            let hand =
                Quat::from_rotation_arc(self.tip_axis, dir.normalize_or(Vec3::Z)) * self.tip_rest;
            pose.set_rotation(tip_node, lower.inverse() * hand);
        }
        Mat4::from_rotation_translation(lower, middle)
    }
}

/// Everything the animator needs to know about one jockey model, found once at load.
pub struct Rig {
    hips: usize,
    chest: Option<usize>,
    head: Option<usize>,
    /// Left then right.
    legs: Option<[Limb; 2]>,
    arms: Option<[Limb; 2]>,
    stance: Pose,
    run: Option<usize>,
    ride: Option<usize>,
    rein_hold: [Vec3; 2],
    buck: Option<usize>,
    /// Model-space height of the soles.
    ground: f32,
    /// Metres per model unit once the jockey is scaled and fitted.
    scale: f32,
    /// The ground-plane point of the asset that stands on the jockey's feet position.
    centre: Vec2,
    palm_node: usize,
    palm_local: Vec3,
    crown: CrownMesh,
    /// Each shoulder and the hand's hold on a relaxed arm, in the hips' axes.
    shoulder: [Vec3; 2],
    hold: [Vec3; 2],
}

/// The balanced stance a jockey holds on foot: opposite strides averaged. The ragdoll starts here too.
pub fn stance(asset: &CharacterAsset) -> Pose {
    let run = asset
        .clips
        .iter()
        .position(|c| c.name.eq_ignore_ascii_case("Run"));
    let mut pose = Pose::default();
    let mut opposite = Pose::default();
    asset.sample(run, 0., &mut pose);
    asset.sample(
        run,
        run.map_or(0., |i| asset.clips[i].duration * 0.5),
        &mut opposite,
    );
    pose.blend(&opposite, 0.5);
    pose
}

impl Rig {
    pub fn new(
        asset: &CharacterAsset,
        palm: (usize, Vec3),
        scale: f32,
        crown: CrownMesh,
    ) -> Option<Self> {
        let hips = asset.node_index("hips")?;
        let rest = asset.rest_pose();
        let mut rest_nodes = Vec::new();
        asset.model_space(&rest, &mut rest_nodes);
        let ground = asset.rest_bounds.0.y;
        let stance = stance(asset);
        let mut base = Vec::new();
        asset.model_space(&stance, &mut base);
        let leg = |s: &str, foot: bool| {
            Limb::new(
                asset,
                &rest,
                &rest_nodes,
                [&format!("thigh.{s}"), &format!("shin.{s}")],
                None,
                foot.then_some(ground),
                None,
            )
        };
        let arm = |s: &str| {
            Limb::new(
                asset,
                &rest,
                &rest_nodes,
                [&format!("arm.{s}"), &format!("forearm.{s}")],
                Some(&format!("hand.{s}")),
                None,
                // A rig with no hands grips with its forearms' ends, where its palm socket is.
                (palm.0 == asset.node_index("forearm.R")?).then(|| {
                    Vec3::new(
                        if s == "L" { -palm.1.x } else { palm.1.x },
                        palm.1.y,
                        palm.1.z,
                    )
                }),
            )
        };
        let legs = leg("L", true).zip(leg("R", true)).map(|(l, r)| [l, r]);
        let arms = arm("L").zip(arm("R")).map(|(l, r)| [l, r]);
        let ride = asset
            .clips
            .iter()
            .position(|c| c.name.eq_ignore_ascii_case("Ride"));
        let mut seated = Pose::default();
        asset.sample(ride, 0., &mut seated);
        let mut seated_nodes = Vec::new();
        asset.model_space(&seated, &mut seated_nodes);
        let rein_hold = arms.as_ref().map_or([Vec3::ZERO; 2], |arms| {
            arms.each_ref().map(|arm| arm.grip(&seated_nodes))
        });
        let inverse = base[hips].inverse();
        let local = |limb: &Option<[Limb; 2]>, side: usize, hand: bool| {
            limb.as_ref().map_or(Vec3::ZERO, |l| {
                if hand {
                    let l = &l[side];
                    let at = l.tip.map_or_else(
                        || base[l.lower].transform_point3(l.lower_dir * l.l2),
                        |t| base[t].w_axis.truncate(),
                    );
                    inverse.transform_point3(at)
                } else {
                    inverse.transform_point3(base[l[side].upper].w_axis.truncate())
                }
            })
        };
        Some(Self {
            hips,
            chest: asset.node_index("chest"),
            head: asset.node_index("head"),
            shoulder: [0, 1].map(|s| local(&arms, s, false)),
            hold: [0, 1].map(|s| local(&arms, s, true)),
            legs,
            arms,
            stance,
            run: asset
                .clips
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case("Run")),
            ride,
            rein_hold,
            buck: asset
                .clips
                .iter()
                .position(|c| c.name.eq_ignore_ascii_case("Buck")),
            ground,
            scale,
            centre: Vec2::new(
                -asset.fit.w_axis.x / asset.fit.x_axis.x,
                -asset.fit.w_axis.z / asset.fit.x_axis.x,
            ),
            palm_node: palm.0,
            palm_local: palm.1,
            crown,
        })
    }
}

/// Where hand `i` reaches to hug a big egg to the chest, and the elbow's
/// pole, in the hips' space from the two shoulders: round the egg's sides,
/// low and out in front, elbows wide.
pub(crate) fn hug_reach(shoulders: [Vec3; 2], i: usize) -> (Vec3, Vec3) {
    let mid = (shoulders[0] + shoulders[1]) * 0.5;
    let out = shoulders[i] - mid;
    let width = out.length().max(1e-4) * 2.;
    let side = out / (width * 0.5);
    let target = mid + side * 0.62 * width + Vec3::new(0., -0.95 * width, 1.05 * width);
    (target, side + Vec3::new(0., -0.2, -0.3))
}

/// What the snapshot says about a jockey on foot this frame.
#[derive(Clone, Copy)]
pub struct Frame {
    pub tick: u32,
    pub clock: f32,
    /// Graphics-space feet.
    pub pos: Vec3,
    /// The aim as a rotation about +Y from +Z, which is also the model yaw that faces the aim.
    pub aim_yaw: f32,
    /// Radians, up positive.
    pub aim_pitch: f32,
    pub grounded: bool,
    pub crouched: bool,
    /// A weapon is held out.
    pub armed: bool,
    pub hp: u8,
    pub hurt_age: u8,
    pub hurt_side: i8,
    /// Ticks since the jockey left the saddle while the dismount fling still plays.
    pub buck_age: Option<u32>,
}

/// What the snapshot says about a jockey in the saddle this frame.
#[derive(Clone, Copy)]
pub struct Seat {
    pub tick: u32,
    pub clock: f32,
    /// Which way the bird faces, as a rotation about +Y from +Z.
    pub heading: f32,
    pub aim_yaw: f32,
    pub aim_pitch: f32,
    /// The bird's stride, 0..1 per full cycle.
    pub stride: f32,
    /// Metres per second.
    pub speed: f32,
    pub armed: bool,
    /// Both arms wrapped round something big held to the chest: the Golden
    /// Goose's egg (v71). The palms come back as the reins.
    pub hug: bool,
    pub hp: u8,
    pub hurt_age: u8,
    pub hurt_side: i8,
    /// Arena rein grip and the scale of the rider's response to the mount, zero for reduced motion.
    pub arena_motion: Option<f32>,
    /// How far the mount leans, for the head to stay level above it.
    pub level: crate::scene::lean::Tilt,
}

/// A jockey's finished pose.
pub struct Solved {
    /// Model-space transform of every node.
    pub nodes: Vec<Mat4>,
    pub palette: Vec<Mat4>,
    /// Where the right palm is, in model space.
    pub palm: Vec3,
    /// Left and right rein grips, in model space.
    pub reins: Option<[Vec3; 2]>,
    pub crown: Crown,
    /// The model yaw: the way the legs face.
    pub yaw: f32,
}

/// Where a jockey's body was drawn last, for the ragdoll to start from.
#[derive(Clone)]
pub struct Handoff {
    pub tick: u32,
    /// Every node in world space.
    pub nodes: Vec<Mat4>,
}

#[derive(Clone, Default)]
pub struct State {
    ready: bool,
    seat_ready: bool,
    tick: u32,
    clock: f32,
    pos: Vec3,
    vel: Vec2,
    /// The velocity the upper body leans and swings with: slower to change than the feet.
    easy: Vec2,
    vy: f32,
    /// The speed the stride is sized for: it follows the true speed over a moment.
    pace: f32,
    grounded: bool,
    leg_yaw: f32,
    gait_yaw: f32,
    /// The aim the body shows: a hair behind the true one, so a flick never snaps a joint.
    aim: f32,
    pitch: f32,
    backward: bool,
    phase: f32,
    /// How far through the authored run a rig without leg bones is.
    cycle: f32,
    feet: [Vec2; 2],
    lifted: [Vec2; 2],
    /// Each foot is on the ground until the cycle lifts it, and stays up until the cycle lands it.
    down: [bool; 2],
    /// Ticks without moving.
    still: u8,
    /// The foot that touched down last: 0 is the left.
    landed: usize,
    air: f32,
    land: f32,
    /// The landing impulse, arriving over a few ticks instead of at once.
    dip: f32,
    crouch: f32,
    armed: f32,
    // Seat
    ride: f32,
    stride: f32,
    heading: f32,
    turn: f32,
    speed: f32,
    brace: f32,
    seat_look: f32,
    // Hit bookkeeping
    hp: u8,
    hit: u32,
    damage: f32,
    pub last: Option<Handoff>,
    /// Identity for the seeded idle fidget.
    pub id: u64,
}

struct Gait {
    /// Half a stride, in model units.
    reach: f32,
    duty: f32,
}

fn gait(speed: f32, scale: f32) -> Gait {
    let speed_m = speed / scale;
    let duty = 0.65 - 0.23 * ((speed - 1.5) / 3.).clamp(0., 1.);
    let cadence = 0.7 + 0.36 * speed.min(5.5);
    Gait {
        reach: (duty * speed_m / (2. * cadence)).min(REACH),
        duty,
    }
}

/// A jockey's torso, head and arms for one frame.
struct Layers {
    twist: f32,
    pitch: f32,
    roll: f32,
    head: Quat,
    /// How far the hips sink and shift, in model units.
    sink: f32,
    shift: Vec2,
    recoil: f32,
}

impl State {
    pub fn new(id: u64) -> Self {
        Self {
            id,
            ..Default::default()
        }
    }

    fn seed(&mut self, f: &Frame, rig: &Rig) {
        self.ready = true;
        self.tick = f.tick;
        self.clock = f.clock;
        self.pos = f.pos;
        self.vel = Vec2::ZERO;
        self.pace = 0.;
        self.easy = Vec2::ZERO;
        self.vy = 0.;
        self.grounded = f.grounded;
        self.leg_yaw = f.aim_yaw;
        self.gait_yaw = f.aim_yaw;
        self.aim = f.aim_yaw;
        self.pitch = f.aim_pitch;
        self.backward = false;
        self.phase = SETTLE[0];
        self.air = f32::from(!f.grounded);
        self.land = 0.;
        self.dip = 0.;
        self.crouch = f32::from(f.crouched);
        self.armed = f32::from(f.armed);
        self.hp = f.hp;
        self.plant(rig, 0.);
    }

    /// Where the hips are on the ground, once the model is turned to face the legs' way.
    fn hips(&self, rig: &Rig) -> Vec2 {
        Vec2::new(self.pos.x, self.pos.z) + out_of_model(-rig.centre * rig.scale, self.leg_yaw)
    }

    /// Put both feet down under the hips with a stride of `reach` ahead.
    fn plant(&mut self, rig: &Rig, reach: f32) {
        let hips = self.hips(rig);
        let lat = left_of(self.leg_yaw) * 0.12 * rig.scale;
        let ahead = along(self.gait_yaw) * reach * rig.scale;
        self.feet = [hips + lat + ahead, hips - lat + ahead];
        self.lifted = self.feet;
        self.down = [true; 2];
        self.still = 0;
    }

    /// Whether a leg's foot is planted.
    #[cfg(test)]
    fn planted(&self, leg: usize) -> bool {
        self.down[leg]
    }

    /// The kinematic half of an animation step, once per simulation tick: where the body went,
    /// how its legs face and where each foot is planted.
    fn advance(&mut self, rig: &Rig, f: &Frame) {
        let ticks = f.tick.wrapping_sub(self.tick);
        let at = Vec2::new(f.pos.x, f.pos.z);
        let moved = at - Vec2::new(self.pos.x, self.pos.z);
        if f.tick < self.tick || ticks > 8 || moved.length() > 3. {
            self.seed(f, rig);
            return;
        }
        if ticks == 0 {
            return;
        }
        let dt = ticks as f32 / HZ;
        let step = moved.length();
        let before = self.speed;
        self.vel = self.vel.lerp(moved / dt, 1. - (-dt / 0.06).exp());
        self.speed = self.vel.length();
        if self.speed < 0.04 {
            self.speed = 0.;
        }
        self.pace = follow(self.pace, self.speed, dt, 0.12);
        let rise = (f.pos.y - self.pos.y) / dt;
        let was_grounded = self.grounded;
        let fall = self.vy;
        self.vy = self.vy + (rise - self.vy) * (1. - (-dt / 0.05).exp());
        if f.grounded && !was_grounded {
            self.land = (-fall.min(rise) / 5.).clamp(0.35, 1.);
            self.pos = f.pos;
            let g = gait(self.speed, rig.scale);
            self.plant(rig, g.reach * 0.6);
            self.phase = SETTLE[1];
        }
        self.grounded = f.grounded;
        self.pos = f.pos;
        self.tick = f.tick;
        // Which way the legs face: toward the travel, or the other way when backing up, and never
        // more than the twist limit away from the aim.
        if self.speed > 0.3 {
            let travel = heading(self.vel);
            self.gait_yaw = follow_angle(self.gait_yaw, travel, dt, 0.11);
            let off = wrap(travel - f.aim_yaw);
            self.backward = if self.backward {
                off.abs() > 1.48
            } else {
                off.abs() > 2.0
            };
            let want = if self.backward { wrap(off - PI) } else { off };
            let target = f.aim_yaw + want.clamp(-TWIST_LIMIT, TWIST_LIMIT);
            let rate = if before > 0.3 { 0.07 } else { 0.05 };
            self.leg_yaw = follow_angle(self.leg_yaw, target, dt, rate);
        } else {
            self.backward = false;
            let off = wrap(self.leg_yaw - f.aim_yaw);
            let pull = if off.abs() > TWIST_LIMIT * 0.6 {
                0.15
            } else {
                0.9
            };
            self.leg_yaw = follow_angle(self.leg_yaw, f.aim_yaw, dt, pull);
            self.gait_yaw = follow_angle(self.gait_yaw, self.leg_yaw, dt, 0.1);
        }
        let off = wrap(self.leg_yaw - f.aim_yaw);
        if off.abs() > TWIST_LIMIT {
            self.leg_yaw = f.aim_yaw + off.clamp(-TWIST_LIMIT, TWIST_LIMIT);
        }

        let g = gait(self.pace, rig.scale);
        let hips = self.hips(rig);
        let before = self.phase;
        if rig.legs.is_none() && f.grounded {
            self.cycle = (self.cycle + step / AUTHORED_STRIDE).fract();
        }
        self.still = if step < 0.002 {
            self.still.saturating_add(1)
        } else {
            0
        };
        if f.grounded && rig.legs.is_some() {
            if self.still < 3 {
                let travel = step / rig.scale;
                self.phase = (self.phase + travel * g.duty / (2. * g.reach.max(0.03))).fract();
            } else {
                // Standing: cycle on, in time, until both feet are down beside each other.
                let lat = left_of(self.leg_yaw) * 0.12 * rig.scale;
                let restless = (0..2).any(|i| {
                    let home = hips + if i == 0 { lat } else { -lat };
                    !self.down[i] || self.feet[i].distance(home) > 0.05
                });
                if restless {
                    self.phase = (self.phase + 2.2 * dt).fract();
                }
            }
        }
        let u = along(self.gait_yaw);
        let lat = left_of(self.leg_yaw) * (0.12 - 0.04 * (self.speed / 5.).min(1.)) * rig.scale;
        for i in 0..2 {
            let side = if i == 0 { lat } else { -lat };
            let (was, now) = (
                (before + 0.5 * i as f32).fract(),
                (self.phase + 0.5 * i as f32).fract(),
            );
            if self.down[i] {
                // The foot leaves the ground when the cycle reaches the end of its stance.
                if now >= g.duty && now >= was {
                    self.down[i] = false;
                    self.lifted[i] = self.feet[i];
                }
            } else if now < was {
                // It lands where the cycle wraps, which is where the swing is aimed.
                self.down[i] = true;
                self.landed = i;
                self.feet[i] = hips + u * g.reach * rig.scale + side;
            }
        }
        // A foot never trails further than the leg reaches.
        let limit = (REACH + 0.05) * rig.scale;
        for i in 0..2 {
            let off = self.feet[i] - hips;
            if self.down[i] && off.length() > limit * 1.35 {
                self.feet[i] = hips + off.normalize() * limit * 1.35;
            }
        }
    }

    /// The time half of a step: blends that ease with the clock, not the tick.
    fn ease(&mut self, f: &Frame) {
        let dt = (f.clock - self.clock).clamp(0., 0.1);
        self.clock = f.clock;
        self.aim = follow_angle(self.aim, f.aim_yaw, dt, 0.03);
        self.pitch = follow(self.pitch, f.aim_pitch, dt, 0.03);
        let keep = (-dt / 0.12).exp();
        self.easy = self.vel + (self.easy - self.vel) * keep;
        self.air = ramp(self.air, f32::from(!f.grounded), dt, 0.2);
        self.crouch = ramp(self.crouch, f32::from(f.crouched), dt, 0.26);
        self.armed = ramp(self.armed, f32::from(f.armed), dt, 0.16);
        self.land = follow(self.land, 0., dt, 0.14);
        self.dip = follow(self.dip, self.land, dt, 0.05);
        if f.hurt_age < 120 {
            let hit = f.tick.saturating_sub(u32::from(f.hurt_age));
            if hit != self.hit {
                self.hit = hit;
                self.damage = if self.hp > f.hp {
                    f32::from(self.hp - f.hp)
                } else {
                    20.
                };
            }
        }
        self.hp = f.hp;
    }

    /// The torso, head and arm layers shared by both seats.
    fn layers(&self, aim_yaw: f32, aim_pitch: f32, hurt: (u8, i8), face: f32, calm: f32) -> Layers {
        let clock = self.clock;
        let seed = hash(self.id, 2) * TAU;
        let side = f32::from(hurt.1);
        let strength = flinch_scale(self.damage);
        let snap = flinch(u32::from(hurt.0)) * strength;
        let follow_through = flinch(u32::from(hurt.0).saturating_sub(2)) * strength;
        let aim = wrap(aim_yaw - face);
        let twist = aim.clamp(-TWIST_LIMIT, TWIST_LIMIT);
        let breath = (clock * TAU * 0.27 + seed).sin() * calm;
        let sway = (clock * TAU / 5.3 + seed * 1.7).sin() * calm;
        let period = 6. + 5. * hash(self.id, 3);
        let at = (clock + hash(self.id, 4) * period).rem_euclid(period * 4.);
        let (slot, local) = ((at / period).floor(), at % period);
        let glance = if local < 1.5 {
            let envelope = (PI * local / 1.5).sin().powi(2);
            envelope
                * (0.55 + 0.25 * hash(self.id, 5 + slot as u64))
                * if hash(self.id, 20 + slot as u64) < 0.5 {
                    -1.
                } else {
                    1.
                }
        } else {
            0.
        } * calm;
        // Looking up lifts the head most, and the shoulders follow a little.
        let pitch = -0.30 * aim_pitch + 0.012 * breath - 0.42 * snap;
        let roll = 0.028 * sway + side * 0.34 * snap;
        let head_pitch =
            -0.65 * aim_pitch - 0.012 * breath + 0.05 * glance.abs() - 0.45 * follow_through;
        let head_roll = side * 0.48 * follow_through + 0.04 * glance;
        let head_yaw = aim + glance * 0.6;
        Layers {
            twist,
            pitch,
            roll,
            head: Quat::from_rotation_y(head_yaw)
                * Quat::from_rotation_x(head_pitch)
                * Quat::from_rotation_z(head_roll),
            sink: 0.004 * breath,
            shift: Vec2::new(0.014 * sway, 0.),
            recoil: snap,
        }
    }

    /// Pose a jockey on foot.
    pub fn on_foot(&mut self, rig: &Rig, asset: &CharacterAsset, f: &Frame) -> Solved {
        self.seat_ready = false;
        if !self.ready {
            self.seed(f, rig);
        }
        self.advance(rig, f);
        self.ease(f);
        let (air, crouch, armed) = (smooth(self.air), smooth(self.crouch), smooth(self.armed));
        let g = gait(self.pace, rig.scale);
        let pace = self.easy.length();
        let run = (pace / 5.).min(1.);
        let moving = smooth(pace / 0.6);
        let calm = 1. - moving;
        let mut pose = rig.stance.clone();
        if let (None, Some(run)) = (&rig.legs, rig.run) {
            // Without leg bones to place, the authored run is all there is to move the legs.
            let mut stride = Pose::default();
            asset.sample(
                Some(run),
                self.cycle * asset.clips[run].duration,
                &mut stride,
            );
            pose.blend(&stride, moving * (1. - air));
        }
        let mut nodes = Vec::new();
        let layers = self.layers(
            self.aim,
            self.pitch,
            (f.hurt_age, f.hurt_side),
            self.leg_yaw,
            calm * (1. - air),
        );
        // The hips: lean with the travel, brace on landing, sink with the stride.
        let forward = along(self.leg_yaw).dot(self.easy);
        let lateral = left_of(self.leg_yaw).dot(self.easy);
        let lean = if forward >= 0. {
            0.20 * (forward / 5.).min(1.)
        } else {
            0.08 * (forward / 5.).max(-1.)
        };
        let bounce = 0.5 + 0.5 * (2. * TAU * (self.phase - g.duty * 0.5)).cos();
        let stride = moving * (1. - air);
        let sink = 0.010 + 0.055 * run * moving + 0.014 * run * bounce * stride;
        let legged = rig.legs.is_some();
        let hips_y = if legged {
            -(sink * stride + 0.12 * crouch + 0.10 * self.dip + 0.03 * air - layers.sink)
        } else {
            0.
        };
        let torso_pitch = layers.pitch + lean * moving + 0.26 * crouch + 0.22 * self.dip;
        let torso_roll = layers.roll - 0.17 * (lateral / 5.).clamp(-1., 1.)
            + 0.03 * (TAU * self.phase).sin() * run * stride;
        let torso = Quat::from_rotation_y(layers.twist)
            * Quat::from_rotation_x(torso_pitch)
            * Quat::from_rotation_z(torso_roll);
        let hips_t = pose.local(rig.hips).map_or(Vec3::ZERO, |l| l.0);
        pose.set_translation(
            rig.hips,
            hips_t + Vec3::new(layers.shift.x, hips_y, layers.shift.y),
        );
        let upper = rig.chest.unwrap_or(rig.hips);
        // The torso turns on the chest when there is one. Legs that follow the hips would drag
        // through the floor, so without leg bones the hips hold still or barely turn.
        let (tilt_hips, tilt_upper) = match (rig.chest.is_some(), legged) {
            (true, true) => (
                Quat::IDENTITY.slerp(torso, 0.3),
                Quat::IDENTITY.slerp(torso, 0.7),
            ),
            (true, false) => (Quat::IDENTITY, torso),
            (false, true) => (torso, Quat::IDENTITY),
            (false, false) => (Quat::IDENTITY.slerp(torso, 0.4), Quat::IDENTITY),
        };
        let turned = |pose: &mut Pose, node: usize, q: Quat| {
            let base = pose.local(node).map_or(Quat::IDENTITY, |l| l.1);
            pose.set_rotation(node, q * base);
        };
        turned(&mut pose, rig.hips, tilt_hips);
        if rig.chest.is_some() {
            turned(&mut pose, upper, tilt_upper);
        }
        asset.model_space(&pose, &mut nodes);

        // Legs: planted feet stay where they are in the world.
        if let Some(legs) = &rig.legs {
            let hips = self.hips(rig);
            let u = along(self.gait_yaw);
            let span = g.reach * rig.scale;
            let swing_span = (1. - g.duty) * 2. * g.reach.max(0.03) / g.duty;
            let lat = left_of(self.leg_yaw) * (0.12 - 0.04 * run) * rig.scale;
            let toe_out = 0.12;
            for (i, leg) in legs.iter().enumerate() {
                let side = if i == 0 { lat } else { -lat };
                let frac = (self.phase + 0.5 * i as f32).fract();
                let (spot, lift) = if self.down[i] {
                    (self.feet[i], 0.)
                } else {
                    let q = ((frac - g.duty) / (1. - g.duty)).clamp(0., 1.);
                    let ahead = hips + u * ((1. - q) * swing_span * rig.scale + span) + side;
                    let spot = self.lifted[i].lerp(ahead, smooth(q));
                    (
                        spot,
                        (0.035 + 0.075 * run) * (PI * q).sin().max(0.).powf(0.8),
                    )
                };
                let local = rig.centre
                    + into_model(spot - Vec2::new(self.pos.x, self.pos.z), self.leg_yaw)
                        / rig.scale;
                let mut foot = Vec3::new(local.x, rig.ground + lift, local.y);
                let tuck = Vec3::new(
                    local.x * 0.6,
                    rig.ground + if i == 0 { 0.17 } else { 0.12 },
                    if i == 0 { 0.10 } else { -0.04 },
                );
                foot = foot.lerp(tuck, air);
                let flip = if i == 0 { 1. } else { -1. };
                let pole = Vec3::new(0.25 * flip, 0., 1.);
                let face = Vec3::new(toe_out * flip, 0., 1.);
                leg.solve(&nodes, &mut pose, foot, pole, Some(face), None);
            }
        }
        asset.model_space(&pose, &mut nodes);

        // Arms: the right one holds the weapon out along the aim, the others swing.
        if let Some(arms) = &rig.arms {
            let torso = nodes[rig.hips];
            let swing_amp = 0.30 * run * moving * (1. - air);
            let aim = Quat::from_rotation_y(wrap(self.aim - self.leg_yaw))
                * Quat::from_rotation_x(-self.pitch);
            for (i, arm) in arms.iter().enumerate() {
                let flip = if i == 0 { 1. } else { -1. };
                let shoulder = rig.shoulder[i];
                let hold = rig.hold[i] - shoulder;
                let swing_phase = TAU * (self.phase + 0.5 * i as f32 + 0.5);
                let swing = Quat::from_rotation_x(swing_amp * swing_phase.sin());
                let free = swing * (hold * (1. - 0.16 * run * moving));
                let lifted = hold * 0.85 + Vec3::new(0.12 * flip, 0.14, -0.04);
                let mut want = free.lerp(lifted, air);
                let mut point = None;
                if i == 1 && armed > 0.001 {
                    // The weapon points down the aim and the palm sits out on it.
                    let held = Quat::from_rotation_x(-0.75 * self.pitch) * hold
                        + Vec3::new(0., 0.01 * (self.clock * 1.7).sin() * calm, 0.)
                        - Vec3::new(0., -0.45, 1.).normalize() * layers.recoil * 0.11;
                    want = want.lerp(held, armed);
                    point = Some(aim * Vec3::Z);
                }
                let target = torso.transform_point3(shoulder + want);
                let pole = torso.transform_vector3(Vec3::new(0.55 * flip, -0.7, -0.45));
                arm.solve(&nodes, &mut pose, target, pole, None, point);
            }
        }
        if let Some(head) = rig.head {
            let hips_rot = rotation(&nodes[rig.hips]);
            let chest_rot = rig
                .chest
                .map_or(Quat::IDENTITY, |c| rotation(&nodes[c]) * hips_rot.inverse());
            let carried = hips_rot * chest_rot;
            let base = pose.local(head).map_or(Quat::IDENTITY, |l| l.1);
            pose.set_rotation(head, carried.inverse() * layers.head * base);
        }

        // The dismount fling plays over everything until the jockey finds their feet.
        if let (Some(age), Some(clip)) = (f.buck_age, rig.buck) {
            let weight = smooth(age as f32 / 3.) * (1. - smooth((age as f32 - 17.) / 9.));
            if weight > 0. {
                let mut fling = Pose::default();
                let t = (age as f32 / 30.).min(1.) * asset.clips[clip].duration;
                asset.sample(Some(clip), t, &mut fling);
                pose.blend(&fling, weight);
            }
        }
        self.finish(rig, asset, &pose, nodes, self.leg_yaw)
    }

    /// Pose a jockey in the saddle.
    pub fn seated(&mut self, rig: &Rig, asset: &CharacterAsset, s: &Seat) -> Solved {
        let arena = s.arena_motion.is_some();
        let first = !self.seat_ready || (arena && !(0.0..0.25).contains(&(s.clock - self.clock)));
        let dt = if first {
            0.
        } else {
            (s.clock - self.clock).clamp(0., 0.1)
        };
        self.seat_ready = true;
        // A rider who climbs down starts the stride afresh.
        self.ready = false;
        self.clock = s.clock;
        self.tick = s.tick;
        if first {
            self.aim = s.aim_yaw;
            self.pitch = s.aim_pitch;
            self.hp = s.hp;
            self.stride = s.stride;
            self.heading = s.heading;
            self.speed = s.speed;
            self.seat_look = wrap(s.aim_yaw - s.heading);
            if arena {
                self.turn = 0.;
                self.brace = 0.;
            }
        }
        // The seat follows the bird's stride when it runs and rocks at its own pace at rest.
        let moved = (s.stride - self.stride).rem_euclid(1.);
        let moved = if moved > 0.5 { 0. } else { moved };
        self.stride = s.stride;
        let go = smooth(s.speed / 1.5);
        self.ride = (self.ride + moved * go + dt * (7. / 12.) * (1. - go)).fract();
        if dt > 0. {
            let rate = wrap(s.heading - self.heading) / dt;
            self.turn = follow(self.turn, rate.clamp(-6., 6.), dt, 0.1);
            self.brace = follow(
                self.brace,
                ((s.speed - self.speed) / dt).clamp(-30., 30.),
                dt,
                0.12,
            );
        }
        if !arena || dt > 0. {
            self.heading = s.heading;
            self.speed = s.speed;
        }
        self.aim = follow_angle(self.aim, s.aim_yaw, dt, 0.03);
        self.pitch = follow(self.pitch, s.aim_pitch, dt, 0.03);
        if s.hurt_age < 120 {
            let hit = s.tick.saturating_sub(u32::from(s.hurt_age));
            if hit != self.hit {
                self.hit = hit;
                self.damage = if self.hp > s.hp {
                    f32::from(self.hp - s.hp)
                } else {
                    20.
                };
            }
        }
        self.hp = s.hp;
        self.armed = ramp(self.armed, f32::from(s.armed), dt, 0.16);
        let armed = smooth(self.armed);
        let mut pose = Pose::default();
        let t = rig.ride.map_or(0., |i| asset.clips[i].duration * self.ride);
        asset.sample(rig.ride, t, &mut pose);
        let mut base = Vec::new();
        asset.model_space(&pose, &mut base);
        let look = if arena {
            // Local smoothing also eases the change of shoulder when the view passes directly behind.
            let target = wrap(self.aim - s.heading).clamp(-1.65, 1.65);
            self.seat_look = follow(self.seat_look.clamp(-1.65, 1.65), target, dt, 0.08);
            s.heading + self.seat_look
        } else {
            self.aim
        };
        let calm = if s.arena_motion == Some(0.) {
            0.
        } else {
            0.7 * (1. - go)
        };
        let mut layers = self.layers(look, self.pitch, (s.hurt_age, s.hurt_side), s.heading, calm);
        let response = s.arena_motion.unwrap_or(1.);
        let level = s.level;
        // The head stays near the horizon while the body leans under it, and
        // looks into the turn a moment before the bird goes there.
        let into_turn = (0.2 * self.turn).clamp(-0.4, 0.4) * response;
        layers.head = Quat::from_rotation_y(into_turn)
            * Quat::from_rotation_z(-level.bank * 0.85)
            * Quat::from_rotation_x(-level.pitch * 0.85)
            * layers.head;
        let canter = (s.speed / 24.).clamp(0., 1.);
        let bob = 0.014 * canter * (2. * TAU * self.stride).sin() * response;
        // The rider leans further than the bird and hangs off inside, tucks
        // with speed and in the air, and soaks up a landing in the knees.
        let further = (level.rider - level.bank) * response;
        let roll = layers.roll + further + 0.12 * level.flail * response;
        let squat = level.land.max(-0.3);
        let pitch = layers.pitch
            + 0.0035 * self.brace.clamp(-30., 30.) / 6. * response
            + (0.62 * level.crouch + 0.28 * squat) * response;
        let shoulders = (0.07 * self.turn).clamp(-0.14, 0.14) * response;
        let twist = if arena {
            // Both reins are within reach while the rider looks over either shoulder.
            0.56 * (self.aim - s.heading).sin()
        } else {
            layers.twist
        } + shoulders;
        let torso = Quat::from_rotation_y(twist)
            * Quat::from_rotation_x(pitch)
            * Quat::from_rotation_z(roll);
        let hang = Vec3::new(-0.45 * further, -0.05 * squat * response, 0.);
        let hips_t = pose.local(rig.hips).map_or(Vec3::ZERO, |l| l.0);
        pose.set_translation(
            rig.hips,
            hips_t + Vec3::new(layers.shift.x * 0.4, bob + layers.sink, 0.) + hang,
        );
        let base_turn = pose.local(rig.hips).map_or(Quat::IDENTITY, |l| l.1);
        pose.set_rotation(rig.hips, torso * base_turn);
        let mut nodes = Vec::new();
        asset.model_space(&pose, &mut nodes);
        // Legs stay in the stirrups and the free hand keeps the reins.
        let wide_seat = asset.node_index("spine").is_some();
        let pin = |limb: &Limb, pose: &mut Pose, nodes: &[Mat4], base: &[Mat4], leg: bool| {
            let mut tip = base[limb.lower].transform_point3(limb.lower_dir * limb.l2);
            if leg && wide_seat {
                tip = stirrup(tip);
            }
            let knee = base[limb.lower].w_axis.truncate();
            limb.solve(
                nodes,
                pose,
                tip,
                knee - base[limb.upper].w_axis.truncate(),
                None,
                None,
            );
        };
        if let Some(legs) = &rig.legs {
            for leg in legs {
                pin(leg, &mut pose, &nodes, &base, true);
            }
        }
        if let Some(arms) = &rig.arms {
            let torso = nodes[rig.hips];
            let aim_dir = Quat::from_rotation_y(wrap(self.aim - s.heading))
                * Quat::from_rotation_x(-self.pitch)
                * Vec3::Z;
            for (i, arm) in arms.iter().enumerate() {
                if s.hug {
                    let (target, pole) = hug_reach(rig.shoulder, i);
                    arm.solve(
                        &nodes,
                        &mut pose,
                        torso.transform_point3(target),
                        torso.transform_vector3(pole),
                        None,
                        None,
                    );
                } else if i == 1 && armed > 0.001 {
                    let hold = rig.hold_in(&base, arm, rig.hips);
                    let shoulder = rig.shoulder[1];
                    let rel = Quat::from_rotation_x(-0.75 * self.pitch) * (hold - shoulder);
                    let held = rel - Vec3::new(0., -0.45, 1.).normalize() * layers.recoil * 0.11;
                    let want = (hold - shoulder).lerp(held, armed);
                    let target = torso.transform_point3(shoulder + want);
                    let pole = torso.transform_vector3(Vec3::new(-0.55, -0.7, -0.45));
                    arm.solve(&nodes, &mut pose, target, pole, None, Some(aim_dir));
                } else if arena {
                    let pole =
                        base[arm.lower].w_axis.truncate() - base[arm.upper].w_axis.truncate();
                    // On ice the hands come up off the reins, windmilling.
                    let wave = level.flail * if i == 0 { 1. } else { -1. };
                    let flail = Vec3::new(0., 0.16 * wave.abs(), 0.05 * wave) * response;
                    arm.solve(
                        &nodes,
                        &mut pose,
                        rig.rein_hold[i] + flail,
                        pole,
                        None,
                        None,
                    );
                } else {
                    pin(arm, &mut pose, &nodes, &base, false);
                }
            }
        }
        if let Some(head) = rig.head {
            let hips_rot = rotation(&nodes[rig.hips]);
            let base_head = pose.local(head).map_or(Quat::IDENTITY, |l| l.1);
            pose.set_rotation(head, hips_rot.inverse() * layers.head * base_head);
        }
        let mut solved = self.finish(rig, asset, &pose, nodes, 0.);
        if (arena || s.hug)
            && let Some(arms) = &rig.arms
        {
            let left = &arms[0];
            let left_palm = left.tip.map_or_else(
                || left.grip(&solved.nodes),
                |hand| solved.nodes[hand].transform_point3(rig.palm_local),
            );
            solved.reins = Some([left_palm, solved.palm]);
        }
        solved
    }

    /// Keep where the body was drawn, in world space, for a ragdoll to start from.
    pub fn remember(&mut self, tick: u32, model: Mat4, solved: &Solved) {
        let last = self.last.get_or_insert_with(|| Handoff {
            tick,
            nodes: Vec::new(),
        });
        last.tick = tick;
        last.nodes.clear();
        last.nodes.extend(solved.nodes.iter().map(|n| model * *n));
    }
    /// The foot that touched down last, 0 for the left: what a footstep sound keys on.
    pub fn landed(&self) -> usize {
        self.landed
    }
    /// The last tick this jockey was posed.
    pub fn seen(&self) -> u32 {
        self.tick
    }

    fn finish(
        &self,
        rig: &Rig,
        asset: &CharacterAsset,
        pose: &Pose,
        mut nodes: Vec<Mat4>,
        yaw: f32,
    ) -> Solved {
        asset.model_space(pose, &mut nodes);
        let mut palette = Vec::new();
        asset.palette_from(&nodes, &mut palette);
        Solved {
            palm: nodes[rig.palm_node].transform_point3(rig.palm_local),
            reins: None,
            crown: rig.crown.posed(asset, &palette),
            nodes,
            palette,
            yaw,
        }
    }
}

impl Rig {
    /// The hand's hold, in the hips' axes, in the pose `base`.
    fn hold_in(&self, base: &[Mat4], arm: &Limb, hips: usize) -> Vec3 {
        let at = arm.tip.map_or_else(
            || base[arm.lower].transform_point3(arm.lower_dir * arm.l2),
            |t| base[t].w_axis.truncate(),
        );
        base[hips].inverse().transform_point3(at)
    }
}

/// Blend a live pose into a ragdoll's, node by node. At `weight` 0 the live pose comes back
/// exactly, with no decomposing, so the hand-off cannot pop.
pub fn hand_off(live: &[Mat4], ragdoll: &[Mat4], weight: f32) -> Vec<Mat4> {
    if weight <= 0. || live.len() != ragdoll.len() {
        return live.to_vec();
    }
    if weight >= 1. {
        return ragdoll.to_vec();
    }
    live.iter()
        .zip(ragdoll)
        .map(|(a, b)| {
            let (sa, ra, ta) = a.to_scale_rotation_translation();
            let (sb, rb, tb) = b.to_scale_rotation_translation();
            Mat4::from_scale_rotation_translation(
                sa.lerp(sb, weight),
                ra.slerp(rb, weight),
                ta.lerp(tb, weight),
            )
        })
        .collect()
}

/// Where a full-avatar rider's boots go in the saddle (the council riders,
/// whose rigs have a spine), in their model units: at most this far out from
/// the middle, and no lower than this. Their shared seat was authored on a
/// broader mount, so the boots hung a hand's width clear of the ostrich's
/// flank. Drawn in and up a little, like a jockey's short stirrups, each boot
/// rests in the flank's boot channel (bird_plumage.py `RIDER_*`), the same
/// one the club rider's boots fit; the knee keeps its outward bend.
pub(crate) const STIRRUP: Vec2 = Vec2::new(0.257, -0.513);

fn stirrup(ankle: Vec3) -> Vec3 {
    Vec3::new(
        ankle.x.clamp(-STIRRUP.x, STIRRUP.x),
        ankle.y.max(STIRRUP.y),
        ankle.z,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::equipment::{JOCKEY_HEIGHT, palm_socket};

    /// Where each rider's knee and ankle sit in the saddle, in the bird
    /// author's design space (Blender, forward -Y, before the body's lift):
    /// the numbers bird_plumage.py fits the flank's boot channel to
    /// (`RIDER_KNEE`, `RIDER_FOOT`, `RIDER_SHIN_X`). Every boot must end up in
    /// that channel, against the feathers: not out in the air beside the bird.
    #[test]
    fn seated_boots_rest_in_the_flank_channel() {
        let club: (&str, &[u8]) = (
            "club",
            include_bytes!("../../../assets/club-rider/club.glb"),
        );
        let riders = crate::equipment::MODELS[7..]
            .iter()
            .copied()
            .chain(crate::equipment::COUNCIL_MODELS.iter().copied())
            .chain([club]);
        for (name, bytes) in riders {
            let (asset, _) = CharacterAsset::load_bytes(bytes, 64).unwrap();
            let Ok(palm) = palm_socket(&asset, name) else {
                continue;
            };
            let crown = CrownMesh::new(&asset, u64::MAX).unwrap();
            let Some(rig) = Rig::new(&asset, palm, JOCKEY_HEIGHT * asset.fit.x_axis.x, crown)
            else {
                continue;
            };
            let Some(legs) = &rig.legs else { continue };
            let (offset, height) = if asset.node_index("spine").is_some() {
                (0.12, 1.13)
            } else {
                (0.10, 1.10)
            };
            let design = |p: Vec3| {
                Vec3::new(
                    p.x * height,
                    0.08 - p.z * height,
                    1.86 + offset + p.y * height,
                )
            };
            let mut pose = Pose::default();
            asset.sample(rig.ride, 0., &mut pose);
            let mut base = Vec::new();
            asset.model_space(&pose, &mut base);
            for leg in legs.iter() {
                let ankle = base[leg.lower].transform_point3(leg.lower_dir * leg.l2);
                let knee = base[leg.lower].w_axis.truncate();
                let held = if asset.node_index("spine").is_some() {
                    stirrup(ankle)
                } else {
                    ankle
                };
                println!(
                    "{name}: knee {:.3?} ankle {:.3?} held {:.3?}",
                    design(knee).to_array(),
                    design(ankle).to_array(),
                    design(held).to_array()
                );
                let boot = design(held);
                assert!(
                    (0.22..=0.31).contains(&boot.x.abs()) && (1.38..=1.48).contains(&boot.z),
                    "{name}: the boot at {boot:?} is not in the flank's boot channel"
                );
            }
        }
    }

    pub(super) fn club() -> (CharacterAsset, Rig) {
        let bytes: &[u8] = include_bytes!("../../../assets/club-rider/club.glb");
        let (asset, _) = CharacterAsset::load_bytes(bytes, 64).unwrap();
        let palm = palm_socket(&asset, "club").unwrap();
        let crown = CrownMesh::new(&asset, u64::MAX).unwrap();
        let rig = Rig::new(&asset, palm, JOCKEY_HEIGHT * asset.fit.x_axis.x, crown).unwrap();
        (asset, rig)
    }

    /// One rider walked through a script of ticks.
    struct Sim {
        asset: CharacterAsset,
        rig: Rig,
        state: State,
        tick: u32,
        pos: Vec3,
        /// Where the snapshot puts the rider: `pos` to 1/128 m.
        shown: Vec3,
        aim: f32,
        pitch: f32,
        grounded: bool,
        crouched: bool,
        armed: bool,
        hurt: (u8, i8),
        buck: Option<u32>,
    }
    struct Out {
        solved: Solved,
        model: Mat4,
    }
    impl Sim {
        fn new() -> Self {
            let (asset, rig) = club();
            Self {
                asset,
                rig,
                state: State::new(7),
                tick: 1000,
                pos: Vec3::new(3., 0., -4.),
                shown: Vec3::new(3., 0., -4.),
                aim: 0.4,
                pitch: 0.,
                grounded: true,
                crouched: false,
                armed: true,
                hurt: (u8::MAX, 1),
                buck: None,
            }
        }
        /// Advance one tick with the rider moving at `velocity` (metres per second, graphics).
        fn step(&mut self, velocity: Vec3) -> Out {
            self.tick += 1;
            self.pos += velocity / HZ;
            self.shown = (self.pos * 128.).round() / 128.;
            let hurt_age = if self.hurt.0 < u8::MAX {
                self.hurt.0 = self.hurt.0.saturating_add(1).min(254);
                self.hurt.0
            } else {
                u8::MAX
            };
            let frame = Frame {
                tick: self.tick,
                clock: self.tick as f32 / HZ,
                pos: self.shown,
                aim_yaw: self.aim,
                aim_pitch: self.pitch,
                grounded: self.grounded,
                crouched: self.crouched,
                armed: self.armed,
                hp: 100,
                hurt_age,
                hurt_side: self.hurt.1,
                buck_age: self.buck.map(|age| {
                    self.buck = Some(age + 1);
                    age
                }),
            };
            let solved = self.state.on_foot(&self.rig, &self.asset, &frame);
            let model = Mat4::from_translation(self.shown)
                * Mat4::from_rotation_y(solved.yaw)
                * Mat4::from_scale(Vec3::splat(JOCKEY_HEIGHT))
                * self.asset.fit;
            Out { solved, model }
        }
        /// Where each sole is in the world.
        fn soles(&self, out: &Out) -> [Vec3; 2] {
            let legs = self.rig.legs.as_ref().unwrap();
            [0, 1].map(|i| {
                let m = out.solved.nodes[legs[i].lower];
                out.model
                    .transform_point3(m.transform_point3(legs[i].lower_dir * legs[i].l2))
            })
        }
        /// The joints that ride with the body, relative to the feet, in metres.
        fn body(&self, out: &Out) -> Vec<Vec3> {
            let r = &self.rig;
            let mut nodes = vec![r.hips];
            nodes.extend(r.head);
            for arm in r.arms.iter().flatten() {
                nodes.extend([arm.upper, arm.lower]);
                nodes.extend(arm.tip);
            }
            let to_world = out.model;
            nodes
                .into_iter()
                .map(|n| {
                    to_world.transform_point3(out.solved.nodes[n].w_axis.truncate()) - self.shown
                })
                .collect()
        }
        fn planted(&self, leg: usize) -> bool {
            self.state.planted(leg)
        }
    }

    fn velocity(aim: f32, speed: f32, relative: f32) -> Vec3 {
        // A heading is a rotation about +Y from +Z, and the aim is one too.
        let h = aim + relative;
        Vec3::new(h.sin(), 0., h.cos()) * speed
    }

    #[test]
    fn the_palette_moves_every_tick_above_one_metre_a_second() {
        for speed in [1.1, 1.8, 2.6, 3.5, 4.4, 5.] {
            for relative in [0., 1.5, -1.5, PI] {
                let mut sim = Sim::new();
                let v = velocity(sim.aim, speed, relative);
                let mut last = sim.step(v).solved.palette;
                for tick in 0..120 {
                    let now = sim.step(v).solved.palette;
                    // The first ticks ease the speed in.
                    if tick > 12 {
                        assert!(
                            now != last,
                            "tick {tick} at {speed} m/s, heading {relative}"
                        );
                    }
                    last = now;
                }
            }
        }
    }

    fn peak_step(sim: &Sim, before: &[Vec3], after: &[Vec3]) -> f32 {
        let _ = sim;
        before
            .iter()
            .zip(after)
            .map(|(a, b)| a.distance(*b))
            .fold(0., f32::max)
    }

    #[test]
    fn nothing_jumps_when_the_gait_changes() {
        // A foot in the air covers ground faster than the body, so each script's feet are held
        // to the fastest swing of a steady run at that script's own top speed plus 4 cm (a plain
        // 4 cm where the rider stands); everything else rides with the body and moves at most
        // 4 cm a tick.
        let steady_foot = |top: f32| {
            let mut sim = Sim::new();
            let v = velocity(sim.aim, top, 0.);
            let first = sim.step(v);
            let mut last = sim.soles(&first);
            let mut peak = 0.0_f32;
            for tick in 0..180 {
                let out = sim.step(v);
                let now = sim.soles(&out);
                if tick > 30 {
                    peak = peak
                        .max(last[0].distance(now[0]))
                        .max(last[1].distance(now[1]));
                }
                last = now;
            }
            peak
        };
        type Script = fn(&mut Sim, usize) -> Vec3;
        let scripts: [(&str, f32, Script); 6] = [
            ("idle, jog, run, sprint, stop", 5., |sim, t| {
                let speed = match t / 40 {
                    0 => 0.,
                    1 => 1.6,
                    2 => 3.2,
                    3 => 5.,
                    _ => 0.,
                };
                velocity(sim.aim, speed, 0.)
            }),
            // Turning from one strafe to the other reverses the body, so allow a faster foot.
            ("backpedal and strafe", 4., |sim, t| match t / 40 {
                0 => velocity(sim.aim, 3., PI),
                1 => velocity(sim.aim, 3., 1.57),
                2 => velocity(sim.aim, 3., -1.57),
                _ => velocity(sim.aim, 0., 0.),
            }),
            // The whole body leaves the ground at up to 3 m/s, so its feet go with it.
            ("jump and land", 4., |sim, t| {
                sim.grounded = !(40..70).contains(&t);
                let rise = if (40..70).contains(&t) {
                    3. - (t - 40) as f32 * 0.2
                } else {
                    0.
                };
                velocity(sim.aim, 2.5, 0.) + Vec3::Y * rise
            }),
            ("crouch", 2., |sim, t| {
                sim.crouched = (30..90).contains(&t);
                velocity(sim.aim, 2., 0.)
            }),
            ("turn on the spot", 0., |sim, t| {
                sim.aim += if (30..50).contains(&t) { 0.05 } else { 0. };
                Vec3::ZERO
            }),
            ("dismount fling", 0., |sim, t| {
                sim.buck = (t >= 30).then_some(0).or(sim.buck);
                if t >= 70 {
                    sim.buck = None;
                }
                Vec3::ZERO
            }),
        ];
        for (name, top, script) in scripts {
            let allowed = steady_foot(top) + 0.04;
            let mut sim = Sim::new();
            let mut last: Option<(Vec<Vec3>, [Vec3; 2])> = None;
            let mut moving = Vec3::ZERO;
            for t in 0..200 {
                // A foot-bound rider gains or loses at most 75 m/s^2 on the ground.
                let want = script(&mut sim, t);
                let ground = (want - moving).with_y(0.);
                moving += ground.clamp_length_max(1.25);
                moving.y = want.y;
                let out = sim.step(moving);
                let (body, feet) = (sim.body(&out), sim.soles(&out));
                if let Some((lb, lf)) = last.take() {
                    let moved: f32 = peak_step(&sim, &lb, &body);
                    let which = lb
                        .iter()
                        .zip(&body)
                        .map(|(a, b)| a.distance(*b))
                        .enumerate()
                        .fold((0, 0.), |m, x| if x.1 > m.1 { x } else { m })
                        .0;
                    assert!(
                        moved < 0.04,
                        "{name}: body joint {which} moved {moved} m at tick {t}"
                    );
                    for i in 0..2 {
                        let foot = Vec3::distance(lf[i], feet[i]);
                        assert!(
                            foot < allowed,
                            "{name}: a foot moved {foot} m at tick {t} (allowed {allowed})"
                        );
                    }
                }
                last = Some((body, feet));
            }
        }
    }

    #[test]
    fn planted_feet_do_not_slip() {
        for (name, relative) in [
            ("forward", 0.),
            ("backpedal", PI),
            ("strafe", 1.57),
            ("diagonal", 2.4),
        ] {
            for speed in [0.3, 0.5, 1., 2., 3.5, 5.] {
                let mut sim = Sim::new();
                let v = velocity(sim.aim, speed, relative);
                let first = sim.step(v);
                let mut last = sim.soles(&first);
                let mut checked = 0;
                let mut worst = 0.0_f32;
                let mut was = [false; 2];
                for tick in 0..240 {
                    let out = sim.step(v);
                    let before = was;
                    was = [sim.planted(0), sim.planted(1)];
                    let was = before;
                    let now = sim.soles(&out);
                    if tick > 90 {
                        for i in 0..2 {
                            if sim.planted(i) && was[i] {
                                let slip = last[i].distance(now[i]);
                                worst = worst.max(slip);
                                checked += 1;
                            }
                        }
                    }
                    last = now;
                }
                assert!(checked > 100, "{name} at {speed}: feet never planted");
                assert!(
                    worst < 0.005,
                    "{name} at {speed} m/s: a planted foot slid {worst} m in a tick"
                );
            }
        }
    }

    #[test]
    fn a_rider_who_stops_closes_their_feet_together_and_stands_still() {
        for speed in [1.2, 3., 4.6] {
            let mut sim = Sim::new();
            let mut moving = Vec3::ZERO;
            for t in 0..90 {
                let want = if t < 60 {
                    velocity(sim.aim, speed, 0.)
                } else {
                    Vec3::ZERO
                };
                moving += (want - moving).with_y(0.).clamp_length_max(1.25);
                sim.step(moving);
            }
            // After the stop each foot may lift at most once more, and by 40 ticks they are down.
            let mut lifts = [0; 2];
            let mut down = sim.state.down;
            for t in 0..60 {
                sim.step(Vec3::ZERO);
                for i in 0..2 {
                    if down[i] && !sim.state.down[i] {
                        lifts[i] += 1;
                    }
                }
                down = sim.state.down;
                if t == 40 {
                    let hips = sim.state.hips(&sim.rig);
                    let lat = left_of(sim.state.leg_yaw) * 0.12 * sim.rig.scale;
                    for i in 0..2 {
                        let home = hips + if i == 0 { lat } else { -lat };
                        let off = sim.state.feet[i].distance(home);
                        assert!(
                            down[i] && off < 0.05,
                            "{speed} m/s: foot {i} {off} m from home"
                        );
                    }
                }
            }
            assert!(
                lifts.iter().all(|&n| n <= 1),
                "{speed} m/s: kept stepping {lifts:?}"
            );
            // And it stays put: at rest the solved feet do not move at all.
            let (a, b) = (sim.step(Vec3::ZERO), sim.step(Vec3::ZERO));
            let (a, b) = (sim.soles(&a), sim.soles(&b));
            assert!(a[0].distance(b[0]) < 0.002 && a[1].distance(b[1]) < 0.002);
        }
    }

    #[test]
    fn legs_reach_their_planted_feet_and_the_ground_holds_them_up() {
        for relative in [0., PI, 1.57] {
            for speed in [0.4, 1.5, 3., 5.] {
                let mut sim = Sim::new();
                let v = velocity(sim.aim, speed, relative);
                for tick in 0..200 {
                    let out = sim.step(v);
                    if tick > 60 {
                        for (i, sole) in sim.soles(&out).iter().enumerate() {
                            assert!(
                                sole.y > -0.02,
                                "foot {i} under the floor at {speed}: {}",
                                sole.y
                            );
                            if sim.planted(i) {
                                assert!(sole.y < 0.03, "planted foot {i} in the air: {}", sole.y);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_flinch_snaps_away_from_the_hit_and_is_gone_within_three_tenths_of_a_second() {
        assert_eq!(flinch(0), 0.);
        assert!((0..18).map(flinch).fold(0., f32::max) > 1.2);
        assert!((18..300).all(|age| flinch(age) == 0.));
        let head = |sim: &Sim, out: &Out| {
            let h = out.solved.nodes[sim.rig.head.unwrap()].w_axis.truncate();
            out.model.transform_point3(h) - sim.shown
        };
        let side = |relative: f32| {
            let mut calm = Sim::new();
            let mut hit = Sim::new();
            calm.armed = false;
            hit.armed = false;
            for _ in 0..60 {
                calm.step(Vec3::ZERO);
                hit.step(Vec3::ZERO);
            }
            hit.hurt = (0, relative as i8);
            let mut gaps = Vec::new();
            for _ in 0..30 {
                let (a, b) = (calm.step(Vec3::ZERO), hit.step(Vec3::ZERO));
                gaps.push((
                    head(&hit, &b) - head(&calm, &a),
                    a.solved.palette == b.solved.palette,
                ));
            }
            gaps
        };
        let left = side(1.);
        let right = side(-1.);
        // The shoulders and head roll away from the side that was hit: a hit from the left (+1) leans
        // the head to the right, which is -X in the model's own axes.
        let model_x = |v: Vec3| Mat4::from_rotation_y(0.4).inverse().transform_vector3(v).x;
        assert!(model_x(left[2].0) < -0.01, "{:?}", left[2].0);
        assert!(model_x(right[2].0) > 0.01);
        for (gap, same) in left.iter().skip(17) {
            assert!(gap.length() < 1e-4 && *same, "still flinching: {gap:?}");
        }
    }

    #[test]
    fn an_unarmed_idle_rider_is_never_frozen() {
        let mut sim = Sim::new();
        sim.armed = false;
        let mut last = sim.step(Vec3::ZERO).solved.palette;
        for tick in 0..400 {
            let now = sim.step(Vec3::ZERO).solved.palette;
            assert!(now != last, "frozen at tick {tick}");
            last = now;
        }
    }

    #[test]
    fn aim_pitch_bends_the_head_and_lifts_the_weapon_hand() {
        let at = |pitch: f32| {
            let mut sim = Sim::new();
            sim.pitch = pitch;
            let mut out = sim.step(Vec3::ZERO);
            for _ in 0..40 {
                out = sim.step(Vec3::ZERO);
            }
            (out.solved.palm, out.solved.nodes[sim.rig.head.unwrap()])
        };
        let (down, head_down) = at(-0.6);
        let (up, head_up) = at(0.6);
        assert!(up.y > down.y + 0.08, "{down:?} {up:?}");
        let tilt = |m: Mat4| (m * Vec3::Z.extend(0.)).y;
        assert!(tilt(head_up) > tilt(head_down) + 0.3);
    }

    #[test]
    fn the_torso_twists_toward_the_aim_inside_the_limit_and_the_legs_turn_beyond_it() {
        let mut sim = Sim::new();
        let facing = sim.aim;
        for _ in 0..30 {
            sim.step(Vec3::ZERO);
        }
        let twist = |sim: &Sim, out: &Out| {
            let h = rotation(&out.solved.nodes[sim.rig.hips]);
            (h * Vec3::Z).x.atan2((h * Vec3::Z).z)
        };
        sim.aim = facing + 1.0;
        let mut out = sim.step(Vec3::ZERO);
        // The body answers a flick within a couple of ticks, never all in one.
        assert!(
            twist(&sim, &out) > 0.2 && twist(&sim, &out) < 0.8,
            "{}",
            twist(&sim, &out)
        );
        for _ in 0..10 {
            out = sim.step(Vec3::ZERO);
        }
        // The torso, as the world sees it, faces the aim; the legs follow behind it.
        let world = wrap(out.solved.yaw + twist(&sim, &out) - sim.aim);
        assert!(world.abs() < 0.1, "torso {world} off the aim");
        sim.aim = facing + 2.6;
        for _ in 0..120 {
            out = sim.step(Vec3::ZERO);
        }
        assert!(twist(&sim, &out).abs() <= TWIST_LIMIT + 0.02);
        assert!(wrap(out.solved.yaw - sim.aim).abs() <= TWIST_LIMIT + 0.02);
        assert!(
            wrap(out.solved.yaw - facing).abs() > 0.5,
            "the legs never turned"
        );
    }

    #[test]
    fn strafing_leans_sideways_and_backpedalling_keeps_the_legs_facing_the_aim() {
        let mut sim = Sim::new();
        let v = velocity(sim.aim, 4., PI);
        let mut out = sim.step(v);
        for _ in 0..90 {
            out = sim.step(v);
        }
        assert!(
            wrap(out.solved.yaw - sim.aim).abs() < 0.3,
            "backpedal legs {}",
            out.solved.yaw
        );
        let mut sim = Sim::new();
        let v = velocity(sim.aim, 4., 1.57);
        for _ in 0..90 {
            out = sim.step(v);
        }
        assert!(
            wrap(out.solved.yaw - sim.aim).abs() > 0.8,
            "strafing legs stayed square"
        );
        let lean = (rotation(&out.solved.nodes[sim.rig.hips]) * Vec3::Y).x;
        assert!(lean.abs() > 0.05);
    }

    #[test]
    fn the_ragdoll_starts_from_the_last_blended_pose() {
        let mut sim = Sim::new();
        sim.pitch = 0.3;
        let v = velocity(sim.aim, 3., 0.6);
        let mut out = sim.step(v);
        for _ in 0..50 {
            out = sim.step(v);
        }
        sim.state.remember(sim.tick, out.model, &out.solved);
        let held = sim.state.last.as_ref().unwrap();
        // The ragdoll model has no translation: its nodes carry the world position.
        let model = Mat4::from_scale(Vec3::splat(JOCKEY_HEIGHT)) * sim.asset.fit;
        let live: Vec<Mat4> = held.nodes.iter().map(|n| model.inverse() * *n).collect();
        let ragdoll: Vec<Mat4> = live
            .iter()
            .map(|n| {
                Mat4::from_translation(Vec3::new(0., 0.3, 1.)) * *n * Mat4::from_rotation_x(1.2)
            })
            .collect();
        let first = hand_off(&live, &ragdoll, 0.);
        let mut palette = Vec::new();
        sim.asset.palette_from(&first, &mut palette);
        for (drawn, shown) in out.solved.palette.iter().zip(&palette) {
            let was = out.model * *drawn;
            let now = model * *shown;
            assert!(
                was.abs_diff_eq(now, 2e-4),
                "the ragdoll's first frame is not the last live pose"
            );
        }
        // Midway it is neither, and by the end it is the ragdoll.
        assert_ne!(hand_off(&live, &ragdoll, 0.5), live);
        assert_eq!(hand_off(&live, &ragdoll, 1.), ragdoll);
    }

    #[test]
    fn a_rig_missing_its_bones_keeps_its_authored_pose() {
        let (asset, mut rig) = club();
        rig.legs = None;
        rig.arms = None;
        rig.head = None;
        rig.chest = None;
        let mut state = State::new(3);
        let aim = 0.2;
        for tick in 0..90 {
            let solved = state.on_foot(
                &rig,
                &asset,
                &Frame {
                    tick: 100 + tick,
                    clock: tick as f32 / HZ,
                    pos: Vec3::new(tick as f32 * 0.03, 0., 0.),
                    aim_yaw: aim,
                    aim_pitch: 0.2,
                    grounded: tick < 40 || tick > 50,
                    crouched: false,
                    armed: true,
                    hp: 100,
                    hurt_age: 3,
                    hurt_side: 1,
                    buck_age: Some(tick),
                },
            );
            assert!(solved.palette.iter().all(|m| m.is_finite()));
            assert!(solved.palm.is_finite());
            let seat = state.seated(
                &rig,
                &asset,
                &Seat {
                    tick: 100 + tick,
                    clock: tick as f32 / HZ,
                    heading: 0.,
                    aim_yaw: 0.5,
                    aim_pitch: 0.1,
                    stride: 0.1 * tick as f32,
                    speed: 8.,
                    armed: true,
                    hug: false,
                    hp: 100,
                    hurt_age: 2,
                    hurt_side: -1,
                    arena_motion: None,
                    level: Default::default(),
                },
            );
            assert!(seat.palette.iter().all(|m| m.is_finite()));
        }
    }

    /// Every rig of the rider pack (`PECK_RIDER_PACK`, or the `characters` submodule when it
    /// is checked out): whatever bones each has, the animator must give a finite pose that
    /// stays on the ground.
    #[test]
    fn every_rig_of_a_rider_pack_animates_without_breaking() {
        let pack = std::env::var_os("PECK_RIDER_PACK")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../characters")
            });
        let dir = pack.join("riders");
        if !dir.is_dir() {
            return;
        }
        let mut seen = 0;
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_string_lossy().into_owned();
            let bytes = std::fs::read(&path).unwrap();
            let (asset, _) = CharacterAsset::load_bytes(&bytes, 64).unwrap();
            let Ok(palm) = palm_socket(&asset, &name) else {
                continue;
            };
            let crown = CrownMesh::new(&asset, u64::MAX).unwrap();
            let Some(rig) = Rig::new(&asset, palm, JOCKEY_HEIGHT * asset.fit.x_axis.x, crown)
            else {
                eprintln!("{name}: no hips, held still");
                continue;
            };
            eprintln!(
                "{name}: legs {} arms {} head {} chest {}",
                rig.legs.is_some(),
                rig.arms.is_some(),
                rig.head.is_some(),
                rig.chest.is_some()
            );
            seen += 1;
            let mut state = State::new(1);
            let low = asset.rest_bounds.0.y;
            for tick in 0..240u32 {
                let speed = [0., 2., 5., 3.][(tick / 60) as usize];
                let solved = state.on_foot(
                    &rig,
                    &asset,
                    &Frame {
                        tick: 100 + tick,
                        clock: tick as f32 / HZ,
                        pos: Vec3::new(0.2, 0., tick as f32 * speed / HZ),
                        aim_yaw: 0.3,
                        aim_pitch: 0.2,
                        grounded: true,
                        crouched: tick > 200,
                        armed: true,
                        hp: 100,
                        hurt_age: (tick % 100) as u8,
                        hurt_side: 1,
                        buck_age: None,
                    },
                );
                assert!(solved.palette.iter().all(|m| m.is_finite()), "{name}");
                // No skinned vertex sinks through the floor by more than a boot's tilt.
                let lowest = asset
                    .vertices
                    .iter()
                    .map(|v| {
                        let mut at = Vec3::ZERO;
                        for (j, w) in v.joints.into_iter().zip(v.weights) {
                            if w > 0. {
                                at += solved.palette[usize::from(j)].transform_point3(v.pos.into())
                                    * w;
                            }
                        }
                        at.y
                    })
                    .fold(f32::MAX, f32::min);
                // A boot's tilt; a long tail rides on the hips and can brush the ground in a
                // stride and drag in a crouch.
                let give = if tick > 200 { 0.4 } else { 0.3 };
                assert!(
                    lowest > low - give,
                    "{name} sank {} model units at tick {tick}",
                    low - lowest
                );
            }
            let mut seat = State::new(2);
            for tick in 0..90u32 {
                let solved = seat.seated(
                    &rig,
                    &asset,
                    &Seat {
                        tick,
                        clock: tick as f32 / HZ,
                        heading: 0.,
                        aim_yaw: 0.1,
                        aim_pitch: 0.2,
                        stride: tick as f32 * 0.03,
                        speed: 15.,
                        armed: true,
                        hug: false,
                        hp: 100,
                        hurt_age: (tick % 50) as u8,
                        hurt_side: -1,
                        arena_motion: None,
                        level: Default::default(),
                    },
                );
                assert!(solved.palette.iter().all(|m| m.is_finite()), "{name}");
            }
        }
        assert!(seen > 0);
    }

    #[test]
    fn the_seat_twists_bounces_with_the_stride_and_holds_the_legs_in_the_stirrups() {
        let (asset, rig) = club();
        let mut state = State::new(9);
        let mut seat = |t: u32, aim: f32, pitch: f32, stride: f32| {
            state.seated(
                &rig,
                &asset,
                &Seat {
                    tick: 100 + t,
                    clock: t as f32 / HZ,
                    heading: 0.,
                    aim_yaw: aim,
                    aim_pitch: pitch,
                    stride,
                    speed: 20.,
                    armed: false,
                    hug: false,
                    hp: 100,
                    hurt_age: u8::MAX,
                    hurt_side: 1,
                    arena_motion: None,
                    level: Default::default(),
                },
            )
        };
        let mut heights = Vec::new();
        let straight = seat(0, 0., 0., 0.);
        for t in 1..60 {
            let s = seat(t, 0., 0., t as f32 * 0.02);
            heights.push(s.nodes[rig.hips].w_axis.y);
        }
        let range = heights.iter().cloned().fold(f32::MIN, f32::max)
            - heights.iter().cloned().fold(f32::MAX, f32::min);
        assert!(range > 0.01 && range < 0.06, "bounce {range}");
        let turned = seat(61, 0.9, 0.4, 1.22);
        let legs = rig.legs.as_ref().unwrap();
        for leg in legs {
            let a = straight.nodes[leg.lower].transform_point3(leg.lower_dir * leg.l2);
            let b = turned.nodes[leg.lower].transform_point3(leg.lower_dir * leg.l2);
            assert!(
                a.distance(b) < 0.02,
                "the stirrup foot moved {}",
                a.distance(b)
            );
        }
        let twist = rotation(&turned.nodes[rig.hips]) * Vec3::Z;
        assert!(twist.x.atan2(twist.z) > 0.5);
    }

    #[test]
    fn arena_rider_turns_at_the_waist_and_keeps_hands_on_the_reins() {
        let (asset, rig) = club();
        let mut seat = Seat {
            tick: 1,
            clock: 0.,
            heading: 0.,
            aim_yaw: 0.,
            aim_pitch: 0.,
            stride: 0.,
            speed: 18.,
            armed: false,
            hug: false,
            hp: 100,
            hurt_age: u8::MAX,
            hurt_side: 1,
            arena_motion: Some(0.),
            level: Default::default(),
        };
        let mut state = State::new(9);
        let forward = state.seated(&rig, &asset, &seat).reins.unwrap();
        seat.aim_yaw = 0.9;
        let mut turned = state.seated(&rig, &asset, &seat);
        for tick in 2..30 {
            seat.tick = tick;
            seat.clock = tick as f32 / HZ;
            turned = state.seated(&rig, &asset, &seat);
        }
        let facing = rotation(&turned.nodes[rig.hips]) * Vec3::Z;
        assert!((0.4..0.7).contains(&facing.x.atan2(facing.z)));
        for (at, straight) in turned.reins.unwrap().into_iter().zip(forward) {
            assert!(
                at.distance(straight) < 0.08,
                "rein grip moved by {}",
                at.distance(straight)
            );
        }
        seat.tick += 1;
        seat.aim_yaw = PI;
        let _ = state.seated(&rig, &asset, &seat);
        assert!(state.seat_look.abs() <= 1.65);
        seat.arena_motion = None;
        assert!(State::new(9).seated(&rig, &asset, &seat).reins.is_none());
    }

    #[test]
    fn sixteen_riders_cost_well_under_a_third_of_a_millisecond_a_frame() {
        let (asset, rig) = club();
        let mut states: Vec<State> = (0..16).map(State::new).collect();
        let mut samples = Vec::new();
        for frame in 0..400u32 {
            let started = std::time::Instant::now();
            for (i, state) in states.iter_mut().enumerate() {
                let t = frame as f32 / HZ;
                let speed = [0., 1.5, 3., 5.][i % 4];
                let heading = i as f32 * 0.4;
                if i % 5 == 0 {
                    state.seated(
                        &rig,
                        &asset,
                        &Seat {
                            tick: frame,
                            clock: t,
                            heading,
                            aim_yaw: heading + 0.3,
                            aim_pitch: 0.1,
                            stride: t * 2.,
                            speed: speed * 4.,
                            armed: true,
                            hug: false,
                            hp: 100,
                            hurt_age: (frame % 40) as u8,
                            hurt_side: 1,
                            arena_motion: None,
                            level: Default::default(),
                        },
                    );
                } else {
                    state.on_foot(
                        &rig,
                        &asset,
                        &Frame {
                            tick: frame,
                            clock: t,
                            pos: Vec3::new(heading.sin(), 0., heading.cos()) * speed * t
                                + Vec3::X * i as f32,
                            aim_yaw: heading + 0.5,
                            aim_pitch: 0.2,
                            grounded: true,
                            crouched: false,
                            armed: true,
                            hp: 100,
                            hurt_age: (frame % 90) as u8,
                            hurt_side: -1,
                            buck_age: None,
                        },
                    );
                }
            }
            if frame >= 40 {
                samples.push(started.elapsed().as_secs_f64() * 1000.);
            }
        }
        samples.sort_by(f64::total_cmp);
        let median = samples[samples.len() / 2];
        eprintln!(
            "16 riders: median {median:.4} ms, p95 {:.4} ms over {} frames",
            samples[samples.len() * 95 / 100],
            samples.len()
        );
        #[cfg(not(debug_assertions))]
        assert!(median < 0.3, "{median} ms");
    }
}
