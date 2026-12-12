//! First-person Breakaway rig. Positions are in graphics space, in metres.
use super::{CUFF, OCTAGON, THUMB_GRIP, Vertex, glove_frame, graphics, quad, tri};
use glam::{Mat4, Quat, Vec3};
use peck_session::Input;

const UPPER_ARM: f32 = 0.36;
const HALF_WIDTH: f32 = 0.18;

// Positive X on the fitted bird points to the rider's left.
pub(super) fn rein_grip(frame: Mat4, mirror: f32, stride: f32) -> Vec3 {
    frame.transform_point3(Vec3::new(-0.291 * mirror, stride * mirror - 0.253, 0.515))
}

/// A stopped mount has no velocity bearing. Hold its last line until it
/// moves again, seeding from the rider on spawn or after a camera cut.
#[derive(Default)]
pub(super) struct TravelLine(Option<(u64, i16)>);

impl TravelLine {
    pub fn heading(&mut self, id: u64, velocity: Vec3, spawn_yaw: i16) -> i16 {
        let yaw = if velocity.with_y(0.).length_squared() > 0.05 * 0.05 {
            (velocity.x.atan2(velocity.z) * 10430.378).round() as i32 as i16
        } else {
            self.0
                .filter(|&(last, _)| last == id)
                .map_or(spawn_yaw, |(_, yaw)| yaw)
        };
        self.0 = Some((id, yaw));
        yaw
    }
}

pub(super) struct SaddlePose {
    origin: Vec3,
    forward: Vec3,
    side: Vec3,
    pub line: Input,
    chest: Vec3,
    shoulders: Vec3,
    turn: f32,
    pitch: f32,
}

impl SaddlePose {
    pub fn new(origin: Vec3, yaw: i16, aim: Input) -> Self {
        let line = Input {
            yaw,
            pitch: 0,
            ..aim
        };
        let forward = graphics(line.direction());
        let side = forward.cross(Vec3::Y);
        let turn = f32::from(aim.yaw.wrapping_sub(yaw)) / 10430.378;
        let pitch = f32::from(aim.pitch) * std::f32::consts::FRAC_PI_2 / 32768.;

        // The pelvis stays square. Twist the rib cage at most 26 degrees,
        // unwinding through a rear look so neither shoulder swaps sides.
        let twist = 0.45 * turn.sin();
        let shoulders = side * twist.cos() - forward * twist.sin();
        let lean = pitch.sin();
        let chest = origin - Vec3::Y * (0.315 - 0.045 * lean) - forward * (0.02 + 0.025 * lean);
        Self {
            origin,
            forward,
            side,
            line,
            chest,
            shoulders,
            turn,
            pitch,
        }
    }

    pub fn frame(&self) -> Mat4 {
        Mat4::from_cols(
            (-self.side).extend(0.),
            Vec3::Y.extend(0.),
            self.forward.extend(0.),
            self.origin.extend(1.),
        )
    }

    fn shoulder(&self, mirror: f32) -> Vec3 {
        self.chest + self.shoulders * (HALF_WIDTH * mirror)
    }

    // Looking down exposes the open ends of the sleeves. Sink them into
    // the jacket, twisting from a fixed waist to the moving shoulder line.
    pub fn jacket(&self, mesh: &mut Vec<Vertex>) {
        let ring = |centre: Vec3, side: Vec3, width: f32, depth: f32| {
            let front = Vec3::Y.cross(side);
            OCTAGON.map(|(x, z)| centre + side * (x * width) + front * (z * depth))
        };
        let waist = self.origin - Vec3::Y * 0.63 - self.forward * 0.06;
        let neck = self.chest + Vec3::Y * 0.064 - self.forward * 0.03;
        let rings = [
            ring(waist, self.side, 0.16, 0.11),
            ring(self.chest - Vec3::Y * 0.06, self.shoulders, 0.23, 0.12),
            ring(self.chest + Vec3::Y * 0.035, self.shoulders, 0.24, 0.11),
            ring(neck, self.shoulders, 0.10, 0.07),
        ];
        for i in 0..8 {
            let j = (i + 1) % 8;
            for [lo, hi] in rings.array_windows() {
                quad(mesh, [lo[i], lo[j], hi[j], hi[i]], [0.17, 0.22, 0.20], 4.);
            }
            tri(mesh, neck, rings[3][i], rings[3][j], [0.10, 0.13, 0.12], 4.);
        }
    }

    // Preserve the forward presentation. The right hand can sweep farther
    // out than across the chest. Lower it alongside the saddle looking back.
    pub fn equipment_grip(&self, reach: f32, right: f32, drop: f32) -> Vec3 {
        let swing = self.turn.clamp(-0.32, 0.90);
        let flat = self.forward * swing.cos() + self.side * swing.sin();
        let side = flat.cross(Vec3::Y);
        let (rise, run) = self.pitch.clamp(-0.62, 0.62).sin_cos();
        let hand = flat * (reach * run + drop * rise).max(0.30)
            + side * right
            + Vec3::Y * (reach * rise - drop * run);
        // Lower between about 80 and 130 degrees. Both paths meet well
        // before the yaw wraps, clear of the eye even with a long item.
        let low = self.side * 0.52 + self.forward * 0.32 - Vec3::Y * 0.78;
        let lower = ((0.15 - self.turn.cos()) * 1.3).clamp(0., 1.);
        let target = self.origin + hand.lerp(low, lower * lower * (3. - 2. * lower));
        let shoulder = self.shoulder(1.);
        let max = UPPER_ARM + (CUFF - THUMB_GRIP).length() - 0.012;
        shoulder + (target - shoulder).clamp_length(0.23, max)
    }

    pub fn equipment_arm(&self, grip: Vec3) -> (Mat4, Vec3) {
        // The wrist follows the limited reach. Using the sight direction as
        // its roll reference would flip the glove when looking back.
        let wrist = (grip - self.shoulder(1.) + self.forward * 0.30).normalize();
        self.arm(grip, glove_frame(grip, wrist, -0.84, 1.), 1.)
    }

    // The glove mesh includes the whole forearm. Solve for its cuff (the
    // elbow), then rotate about the thumb so the rein or item stays seated.
    pub fn arm(&self, grip: Vec3, glove: Mat4, mirror: f32) -> (Mat4, Vec3) {
        let shoulder = self.shoulder(mirror);
        let reach = grip - shoulder;
        let distance = reach.length();
        let line = reach / distance;
        let lower = glove.transform_vector3((CUFF - THUMB_GRIP) * Vec3::new(mirror, 1., 1.));
        let along = (UPPER_ARM * UPPER_ARM + distance * distance - lower.length_squared())
            / (2. * distance);
        let height = (UPPER_ARM * UPPER_ARM - along * along).max(0.).sqrt();
        let pole = self.shoulders * (0.70 * mirror) - Vec3::Y - self.forward * 0.60;
        let bend = (pole - line * pole.dot(line)).normalize_or(self.side * mirror);
        let elbow = shoulder + line * along + bend * height;
        let rotation = Quat::from_rotation_arc(lower.normalize(), (elbow - grip).normalize());
        let mut frame = Mat4::from_quat(rotation) * glove;
        let thumb = THUMB_GRIP * Vec3::new(mirror, 1., 1.);
        frame.w_axis = (grip - frame.transform_vector3(thumb)).extend(1.);
        (frame, shoulder)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(yaw: i16, pitch: i16) -> Input {
        Input {
            yaw,
            pitch,
            ..Input::default()
        }
    }

    #[test]
    fn travel_ignores_look_vertical_speed_and_drift_at_rest() {
        let mut line = TravelLine::default();
        assert_eq!(line.heading(1, Vec3::ZERO, 900), 900);
        assert_eq!(line.heading(1, Vec3::new(0.6, 8., 0.), 0), 16384);
        assert_eq!(line.heading(1, Vec3::new(0., -5., 0.01), -700), 16384);
        assert_eq!(line.heading(1, Vec3::NEG_Z * 20., 3000), i16::MIN);
        assert_eq!(line.heading(2, Vec3::ZERO, -700), -700);
    }

    #[test]
    fn forward_grips_match_the_original_saddle_and_rear_look_wraps_smoothly() {
        let pose = SaddlePose::new(Vec3::ZERO, 0, look(0, 0));
        let grip = |p: &SaddlePose| p.equipment_grip(0.51, 0.285, 0.245);
        assert!(grip(&pose).abs_diff_eq(Vec3::new(0.285, -0.245, -0.51), 1e-6));
        for mirror in [-1., 1.] {
            let hand = rein_grip(pose.frame(), mirror, 0.);
            assert!(hand.abs_diff_eq(Vec3::new(0.291 * mirror, -0.253, -0.515), 1e-6));
        }
        let left = SaddlePose::new(Vec3::ZERO, 0, look(i16::MIN, 30000));
        let right = SaddlePose::new(Vec3::ZERO, 0, look(i16::MAX, 30000));
        assert!(grip(&left).abs_diff_eq(grip(&right), 1e-4));
        assert!(left.shoulder(1.).abs_diff_eq(right.shoulder(1.), 1e-4));
    }

    fn clearance(a: Vec3, b: Vec3) -> f32 {
        let d = b - a;
        (a + d * (-a.dot(d) / d.length_squared()).clamp(0., 1.)).length()
    }

    fn check_arm(grip: Vec3, mirror: f32, (glove, shoulder): (Mat4, Vec3)) {
        let hand = Vec3::new(mirror, 1., 1.);
        let elbow = glove.transform_point3(CUFF * hand);
        assert!(
            glove
                .transform_point3(THUMB_GRIP * hand)
                .abs_diff_eq(grip, 1e-5)
        );
        assert!((elbow.distance(shoulder) - UPPER_ARM).abs() < 1e-5);
        assert!((elbow.distance(grip) - (CUFF - THUMB_GRIP).length()).abs() < 1e-5);
        assert!(clearance(shoulder, elbow) > 0.25 && clearance(elbow, grip) > 0.25);
        assert!(elbow.x * mirror > 0.);
    }

    #[test]
    fn look_moves_shoulders_within_reach_of_fixed_reins_and_keeps_gear_clear() {
        let rest = SaddlePose::new(Vec3::ZERO, 0, look(0, 0));
        for yaw in (i16::MIN..=i16::MAX).step_by(1024) {
            for pitch in [-30800, -16000, -9000, 0, 9000, 16000, 30800] {
                let aim = look(yaw, pitch);
                let pose = SaddlePose::new(Vec3::ZERO, 0, aim);
                assert_eq!(pose.frame(), rest.frame());
                assert!(pose.shoulders.dot(rest.side) > 0.90);
                if yaw == 16384 {
                    assert!(pose.shoulder(1.).z > rest.shoulder(1.).z + 0.05);
                }
                if pitch > 0 {
                    assert!(pose.chest.y > rest.chest.y);
                }
                for mirror in [-1., 1.] {
                    let grip = rein_grip(pose.frame(), mirror, 0.011);
                    let glove = glove_frame(grip, pose.forward, -0.22 * mirror, mirror);
                    check_arm(grip, mirror, pose.arm(grip, glove, mirror));
                }
                let f = graphics(aim.direction());
                let up = f.cross(Vec3::Y).normalize().cross(f);
                for (reach, drop, kick) in [(0.51, 0.245, 0.), (0.435, 0.205, 0.075)] {
                    let grip = pose.equipment_grip(reach, 0.285, drop);
                    check_arm(grip, 1., pose.equipment_arm(grip));
                    // Approximate the longest held model at full recoil.
                    let axis = (f + up * kick).normalize();
                    let start = grip + up * 0.16;
                    assert!(clearance(start - axis * 0.10, start + axis * 0.50) > 0.25);
                }
            }
        }
    }
}
