//! Moving obstacles (v68, arenas built from data). Where one is depends on
//! the tick alone: nothing is stored, sent or recorded, so the authority, a
//! predicting client and a replay sought to any tick all agree.
use crate::{ArenaId, DT, HEIGHT, HZ, RADIUS, Rider, Vec3};

/// What it is, for how it looks, sounds and is named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoverKind {
    Boulder,
    Log,
    Gate,
    Sail,
    /// Glacier Pipe's snowball, rolling down the ice river.
    Snowball,
    /// Midnight Flyover's wrecking ball, swinging across the gap.
    WreckingBall,
    /// Not a mover: a spill coming off ice onto ground that grips (v69).
    Ice,
    /// Not a mover: a spill coming off oil.
    Oil,
}

impl MoverKind {
    /// How a rider it knocked off is told of it.
    pub fn verdict(self) -> &'static str {
        match self {
            Self::Boulder => "Flattened by a boulder",
            Self::Log => "Swatted by a log",
            Self::Gate => "Shut out by the gate",
            Self::Sail => "Swept off by a sail",
            Self::Snowball => "Flattened by a snowball",
            Self::WreckingBall => "Clocked by the wrecking ball",
            Self::Ice => "Spun out on the ice",
            Self::Oil => "Spun out on the oil",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// Centred on the pose.
    Sphere { radius: f32 },
    /// Upright, standing on the pose.
    Cylinder { radius: f32, height: f32 },
    /// Centred on the pose and turned to its yaw: `half.x` lies along the
    /// yaw, `half.z` across it.
    Block { half: Vec3 },
}

/// Times are in ticks.
#[derive(Clone, Copy, Debug)]
pub enum Path {
    /// Rests at `a`, eases across to `b`, rests, and eases back.
    Slide {
        a: Vec3,
        b: Vec3,
        travel: u32,
        dwell_a: u32,
        dwell_b: u32,
    },
    /// Round `centre` on the level, facing the way it goes.
    Orbit {
        centre: Vec3,
        radius: f32,
        period: u32,
    },
    /// An arm turning about `pivot`: the mover sits `arm` out along it.
    Spin { pivot: Vec3, arm: f32, period: u32 },
    /// Hung `length` below `pivot`, swinging `reach` radians either way in
    /// the upright plane that lies along `heading`.
    Swing {
        pivot: Vec3,
        length: f32,
        reach: f32,
        heading: f32,
        period: u32,
    },
}

pub struct Mover {
    pub kind: MoverKind,
    pub shape: Shape,
    pub path: Path,
    /// Ticks into its round at tick zero.
    pub phase: u32,
    /// Which way a block lies when its path does not turn it.
    pub yaw: f32,
}

/// Where a mover is. Angles are radians with x = cos and z = sin.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
}

/// What a mover did to a rider this tick.
#[derive(Clone, Copy, Debug)]
pub struct Bump {
    pub kind: MoverKind,
    /// From the mover to the rider.
    pub normal: Vec3,
    /// How hard they met, in metres a second; nothing if the mover was at rest.
    pub blow: f32,
    pub at: Vec3,
}

/// A blow this hard throws a rider from the saddle.
pub const UNSEAT_BLOW: f32 = 11.;
/// A blow this hard hurts.
pub const HURT_BLOW: f32 = 5.;

fn along(angle: f32) -> Vec3 {
    Vec3::new(libm::cosf(angle), 0., libm::sinf(angle))
}

impl Mover {
    pub fn period(&self) -> u32 {
        match self.path {
            Path::Slide {
                travel,
                dwell_a,
                dwell_b,
                ..
            } => 2 * travel + dwell_a + dwell_b,
            Path::Orbit { period, .. } | Path::Spin { period, .. } | Path::Swing { period, .. } => {
                period
            }
        }
        .max(1)
    }

    /// The place and facing `t` ticks into the round.
    fn place(&self, t: f32) -> (Vec3, f32) {
        let period = self.period() as f32;
        let t = t - libm::floorf(t / period) * period;
        let turn = std::f32::consts::TAU * t / period;
        match self.path {
            Path::Slide {
                a,
                b,
                travel,
                dwell_a,
                dwell_b,
            } => {
                let (travel, dwell_a, dwell_b) = (travel as f32, dwell_a as f32, dwell_b as f32);
                let out = t - dwell_a;
                let back = out - travel - dwell_b;
                let u = if out <= 0. {
                    0.
                } else if out < travel {
                    out / travel
                } else if back <= 0. {
                    1.
                } else {
                    1. - (back / travel).min(1.)
                };
                (a.lerp(b, u * u * (3. - 2. * u)), self.yaw)
            }
            Path::Orbit { centre, radius, .. } => (
                centre + along(turn) * radius,
                turn + std::f32::consts::FRAC_PI_2,
            ),
            Path::Spin { pivot, arm, .. } => (pivot + along(turn) * arm, turn),
            Path::Swing {
                pivot,
                length,
                reach,
                heading,
                ..
            } => {
                let angle = reach * libm::sinf(turn);
                let out = along(heading) * (length * libm::sinf(angle));
                (
                    pivot + out - Vec3::Y * (length * libm::cosf(angle)),
                    self.yaw,
                )
            }
        }
    }

    /// Where it is at `tick`, and `frac` of a tick on for drawing between two.
    pub fn pose(&self, tick: u32, frac: f32) -> Pose {
        let period = self.period();
        let t = ((tick % period + self.phase % period) % period) as f32 + frac;
        let (pos, yaw) = self.place(t);
        let (before, _) = self.place(t - 0.5);
        let (after, _) = self.place(t + 0.5);
        Pose {
            pos,
            vel: (after - before) * HZ as f32,
            yaw,
        }
    }

    /// How far its body reaches from its pose, on the level.
    pub fn reach(&self) -> f32 {
        match self.shape {
            Shape::Sphere { radius } | Shape::Cylinder { radius, .. } => radius,
            Shape::Block { half } => libm::sqrtf(half.x * half.x + half.z * half.z),
        }
    }

    /// Whether a point on the ground at `at` is ever within `margin` of its body.
    pub fn sweeps(&self, at: Vec3, margin: f32) -> bool {
        (0..self.period()).step_by(2).any(|tick| {
            let pose = self.pose(tick, 0.);
            let low = match self.shape {
                Shape::Sphere { radius } => pose.pos.y - radius,
                Shape::Cylinder { .. } => pose.pos.y,
                Shape::Block { half } => pose.pos.y - half.y,
            };
            low < at.y + HEIGHT + 1. && self.gap(&pose, at) < margin
        })
    }

    /// From its body to a point, on the level.
    fn gap(&self, pose: &Pose, at: Vec3) -> f32 {
        let rel = (at - pose.pos).with_y(0.);
        match self.shape {
            Shape::Sphere { radius } | Shape::Cylinder { radius, .. } => rel.length() - radius,
            Shape::Block { half } => {
                let axis = along(pose.yaw);
                let across = Vec3::new(-axis.z, 0., axis.x);
                let (x, z) = (rel.dot(axis).abs() - half.x, rel.dot(across).abs() - half.z);
                if x <= 0. && z <= 0. {
                    x.max(z)
                } else {
                    libm::sqrtf(x.max(0.) * x.max(0.) + z.max(0.) * z.max(0.))
                }
            }
        }
    }

    /// The way out of its body for a rider standing `height` tall at `feet`,
    /// and how deep they are in it.
    fn overlap(&self, pose: &Pose, feet: Vec3, height: f32) -> Option<(Vec3, f32)> {
        let level = |rel: Vec3, radius: f32| {
            let gap = rel.length();
            (gap < radius + RADIUS).then(|| {
                let out = if gap > 0.001 { rel / gap } else { Vec3::X };
                (out, radius + RADIUS - gap)
            })
        };
        match self.shape {
            Shape::Sphere { radius } => {
                // The nearest point of the rider's upright middle line.
                let y = pose
                    .pos
                    .y
                    .clamp(feet.y + RADIUS, feet.y + (height - RADIUS).max(RADIUS));
                let rel = Vec3::new(feet.x, y, feet.z) - pose.pos;
                let gap = rel.length();
                (gap < radius + RADIUS).then(|| {
                    let out = if gap > 0.001 { rel / gap } else { Vec3::X };
                    // Never down into the ground.
                    let out = out.with_y(out.y.max(0.)).normalize_or(Vec3::X);
                    (out, radius + RADIUS - gap)
                })
            }
            Shape::Cylinder {
                radius,
                height: tall,
            } => {
                if feet.y + height < pose.pos.y || feet.y > pose.pos.y + tall {
                    return None;
                }
                level((feet - pose.pos).with_y(0.), radius)
            }
            Shape::Block { half } => {
                if feet.y + height < pose.pos.y - half.y || feet.y > pose.pos.y + half.y {
                    return None;
                }
                let axis = along(pose.yaw);
                let across = Vec3::new(-axis.z, 0., axis.x);
                let rel = (feet - pose.pos).with_y(0.);
                let (x, z) = (rel.dot(axis), rel.dot(across));
                let (over_x, over_z) = (x.abs() - half.x, z.abs() - half.z);
                if over_x <= 0. && over_z <= 0. {
                    // Inside: out by the nearer face.
                    return Some(if over_x > over_z {
                        (axis * x.signum(), RADIUS - over_x)
                    } else {
                        (across * z.signum(), RADIUS - over_z)
                    });
                }
                let near = axis * x.clamp(-half.x, half.x) + across * z.clamp(-half.z, half.z);
                level(rel - near, 0.)
            }
        }
    }
}

impl Mover {
    /// How far along the line from `from` by `delta` its body is first met,
    /// from 0 to 1: it stops a shot as a wall does.
    fn stops(&self, pose: &Pose, from: Vec3, delta: Vec3) -> Option<f32> {
        // The stretch of the line inside a round body of `radius` about `rel`.
        let round = |rel: Vec3, way: Vec3, radius: f32| {
            let (a, b) = (way.length_squared(), rel.dot(way));
            let c = rel.length_squared() - radius * radius;
            if a < 1e-9 {
                return (c <= 0.).then_some((0., 1.));
            }
            let disc = b * b - a * c;
            (disc >= 0.).then(|| {
                let root = libm::sqrtf(disc);
                ((-b - root) / a, (-b + root) / a)
            })
        };
        // The stretch between two faces `half` either side of the middle.
        let slab = |at: f32, way: f32, half: f32| {
            if way.abs() < 1e-6 {
                return (at.abs() <= half).then_some((f32::MIN, f32::MAX));
            }
            let (p, q) = ((-half - at) / way, (half - at) / way);
            Some((p.min(q), p.max(q)))
        };
        let rel = from - pose.pos;
        let (enter, leave) = match self.shape {
            Shape::Sphere { radius } => round(rel, delta, radius)?,
            Shape::Cylinder { radius, height } => {
                let side = round(rel.with_y(0.), delta.with_y(0.), radius)?;
                let ends = slab(rel.y - height / 2., delta.y, height / 2.)?;
                (side.0.max(ends.0), side.1.min(ends.1))
            }
            Shape::Block { half } => {
                let axis = along(pose.yaw);
                let across = Vec3::new(-axis.z, 0., axis.x);
                let x = slab(rel.dot(axis), delta.dot(axis), half.x)?;
                let y = slab(rel.y, delta.y, half.y)?;
                let z = slab(rel.dot(across), delta.dot(across), half.z)?;
                (x.0.max(y.0).max(z.0), x.1.min(y.1).min(z.1))
            }
        };
        (enter <= leave && leave >= 0. && enter <= 1.).then_some(enter.max(0.))
    }
}

/// How far along the line from `from` by `delta` a shot gets at `tick`
/// before something that moves stops it, from 0 to 1.
pub fn stop_shot(map: ArenaId, tick: u32, from: Vec3, delta: Vec3) -> Option<f32> {
    let reach = delta.length();
    map.movers()
        .iter()
        .filter_map(|mover| {
            let pose = mover.pose(tick, 0.);
            // Cheap first: nowhere near the line.
            let far = reach + mover.reach() + 6.;
            ((pose.pos - from).length_squared() < far * far)
                .then(|| mover.stops(&pose, from, delta))
                .flatten()
        })
        .min_by(f32::total_cmp)
}

/// Whether something that moves stands between `from` and `to` at `tick`.
pub fn shields(map: ArenaId, tick: u32, from: Vec3, to: Vec3) -> bool {
    stop_shot(map, tick, from, to - from).is_some()
}

impl ArenaId {
    pub fn movers(self) -> &'static [Mover] {
        self.spec().map_or(&[], |spec| spec.movers)
    }
}

/// Moves a rider out of any mover it is in at `tick` and knocks it away.
/// The authority and a predicting client both run this after the rider's
/// own move, with the same tick.
pub fn collide(map: ArenaId, tick: u32, r: &mut Rider) -> Option<Bump> {
    let movers = map.movers();
    if movers.is_empty() || r.hp <= 0 || r.dead > 0 {
        return None;
    }
    // As tall as the rider's own move takes them to be.
    let height = if r.crouched {
        1.1
    } else if r.kit.foot_ticks > 0 {
        1.5
    } else {
        HEIGHT
    };
    let mut worst: Option<Bump> = None;
    for mover in movers {
        let pose = mover.pose(tick, 0.);
        // Cheap first: nowhere near it.
        if (r.pos - pose.pos).with_y(0.).length_squared()
            > (mover.reach() + RADIUS + 0.5) * (mover.reach() + RADIUS + 0.5)
        {
            continue;
        }
        let Some((normal, depth)) = mover.overlap(&pose, r.pos, height) else {
            continue;
        };
        // Out of it, as far as the arena allows.
        let push = normal * (depth + 0.01);
        let room = map
            .trace(r.pos + Vec3::Y * 0.02, push, RADIUS, height)
            .map_or(1., |(fraction, _)| fraction);
        r.pos += push * room;
        let closing = (pose.vel - r.vel).dot(normal);
        if closing > 0. {
            r.vel += normal * (closing * 1.35);
        }
        // Something at rest is only a wall.
        let blow = if pose.vel.length() > 1.5 {
            closing.max(0.)
        } else {
            0.
        };
        if blow >= HURT_BLOW {
            r.vel.y = r.vel.y.max(3.5 + 0.12 * blow);
            r.grounded = false;
        }
        if worst.is_none_or(|w| blow > w.blow) {
            worst = Some(Bump {
                kind: mover.kind,
                normal,
                blow,
                at: pose.pos,
            });
        }
    }
    worst
}

/// What a bot should do about the movers near its way: `None` to carry on,
/// or a point to make for and whether to pull up there.
pub(crate) fn steer_clear(map: ArenaId, tick: u32, r: &Rider, aim: Vec3) -> Option<(Vec3, bool)> {
    const LOOK: [u32; 5] = [8, 18, 30, 44, 60];
    const MARGIN: f32 = RADIUS + 1.6;
    let movers = map.movers();
    if movers.is_empty() {
        return None;
    }
    let heading = (aim - r.pos).with_y(0.).normalize_or_zero();
    let pace = r.vel.with_y(0.).length().max(8.);
    for mover in movers {
        let now = mover.pose(tick, 0.);
        if (r.pos - now.pos).with_y(0.).length() > mover.reach() + pace * 1.2 + 12. {
            continue;
        }
        let reaches = |at: Vec3, ahead: u32| {
            let pose = mover.pose(tick + ahead, 0.);
            let low = match mover.shape {
                Shape::Sphere { radius } => pose.pos.y - radius,
                Shape::Cylinder { .. } => pose.pos.y,
                Shape::Block { half } => pose.pos.y - half.y,
            };
            low < at.y + HEIGHT && mover.gap(&pose, at) < MARGIN
        };
        // Carrying on meets it; standing here does not: wait for it to pass.
        let onward = LOOK
            .iter()
            .any(|&n| reaches(r.pos + heading * (pace * n as f32 * DT), n));
        if !onward {
            continue;
        }
        let staying = LOOK.iter().any(|&n| reaches(r.pos, n)) || reaches(r.pos, 0);
        if !staying {
            return Some((aim, true));
        }
        // It is coming here: out of its way, across its line.
        let line = now.vel.with_y(0.).normalize_or_zero();
        let across = if line == Vec3::ZERO {
            (r.pos - now.pos).with_y(0.).normalize_or(Vec3::X)
        } else {
            let side = Vec3::new(-line.z, 0., line.x);
            if side.dot(r.pos - now.pos) >= 0. {
                side
            } else {
                -side
            }
        };
        return Some((r.pos + across * 12., false));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boulder() -> Mover {
        Mover {
            kind: MoverKind::Boulder,
            shape: Shape::Sphere { radius: 2. },
            path: Path::Slide {
                a: Vec3::new(0., 2., -20.),
                b: Vec3::new(0., 2., 20.),
                travel: 240,
                dwell_a: 60,
                dwell_b: 60,
            },
            phase: 0,
            yaw: 0.,
        }
    }

    #[test]
    fn a_slide_rests_at_each_end_and_comes_back_to_where_it_began() {
        let m = boulder();
        assert_eq!(m.period(), 600);
        assert_eq!(m.pose(0, 0.).pos.z, -20.);
        assert_eq!(m.pose(59, 0.).pos.z, -20.);
        assert!(m.pose(180, 0.).pos.z.abs() < 0.01);
        assert_eq!(m.pose(320, 0.).pos.z, 20.);
        assert_eq!(m.pose(600, 0.).pos.z, -20.);
        assert_eq!(m.pose(600 * 7_000_000 + 180, 0.).pos, m.pose(180, 0.).pos);
        // Fastest in the middle, still at the ends, and it never jumps.
        assert!(m.pose(180, 0.).vel.z > 7.);
        assert_eq!(m.pose(30, 0.).vel, Vec3::ZERO);
        for tick in 0..600 {
            let step = m.pose(tick + 1, 0.).pos.distance(m.pose(tick, 0.).pos);
            assert!(step < 0.26, "{tick} {step}");
            let drawn = m.pose(tick, 0.5).pos;
            assert!(drawn.distance(m.pose(tick, 0.).pos) <= step + 0.001);
        }
    }

    #[test]
    fn a_spun_block_is_met_along_its_length_and_ducked_under() {
        let sail = Mover {
            kind: MoverKind::Sail,
            shape: Shape::Block {
                half: Vec3::new(6., 0.4, 0.5),
            },
            path: Path::Spin {
                pivot: Vec3::new(0., 1.9, 0.),
                arm: 20.,
                period: 720,
            },
            phase: 0,
            yaw: 0.,
        };
        let pose = sail.pose(0, 0.);
        assert!(pose.pos.distance(Vec3::new(20., 1.9, 0.)) < 0.001);
        // Turning towards +z at the tip's pace.
        assert!(pose.vel.z > 9. && pose.vel.x.abs() < 0.2);
        // A rider just behind its long side is pushed back the way it came.
        let (out, depth) = sail
            .overlap(&pose, Vec3::new(24., 0., -0.7), HEIGHT)
            .unwrap();
        assert!(out.z < -0.99 && depth > 0.2, "{out:?} {depth}");
        // Beyond its end, or crouched beneath it, nothing.
        assert!(
            sail.overlap(&pose, Vec3::new(27., 0., 0.), HEIGHT)
                .is_none()
        );
        assert!(sail.overlap(&pose, Vec3::new(24., 0., 0.), 1.3).is_none());
        // A quarter turn on it lies along z.
        let later = sail.pose(180, 0.);
        assert!(later.pos.distance(Vec3::new(0., 1.9, 20.)) < 0.01);
        assert!(
            sail.overlap(&later, Vec3::new(0.7, 0., 24.), HEIGHT)
                .is_some()
        );
    }

    #[test]
    fn a_swung_log_is_lowest_and_fastest_under_its_pivot() {
        let log = Mover {
            kind: MoverKind::Log,
            shape: Shape::Block {
                half: Vec3::new(0.6, 0.6, 3.),
            },
            path: Path::Swing {
                pivot: Vec3::new(0., 9., 0.),
                length: 7.5,
                reach: 0.9,
                heading: 0.,
                period: 360,
            },
            phase: 0,
            yaw: 0.,
        };
        let low = log.pose(0, 0.);
        assert!((low.pos.y - 1.5).abs() < 0.001 && low.vel.x > 5.);
        let high = log.pose(90, 0.);
        assert!(high.pos.y > 4. && high.pos.x > 5. && high.vel.length() < 0.3);
        assert!(log.sweeps(Vec3::new(1., 0., 2.), 1.));
        assert!(!log.sweeps(Vec3::new(1., 0., 9.), 1.));
    }
}
