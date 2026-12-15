//! What the ground is made of (rules v69, arenas built from data): how hard a
//! bird can turn on it, what a hard cut costs, how fast it runs there and how
//! it brakes. The surface is the kind of the hull under the rider's feet, so
//! it is a function of position alone: the authority, a predicting client and
//! a replay all agree, and nothing is stored or sent.
use crate::{ArenaId, Input, Rider, Vec3};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    /// Turf, slate, basalt, tarmac, packed snow: the reference.
    #[default]
    Firm,
    /// Plywood and tin: the crispest ground there is.
    Boards,
    /// Salt pan and cracked clay: fast, and it pushes wide in a bend.
    Hardpan,
    /// Chippings: vague in a gentle turn, and the tail lets go in a hard one.
    Gravel,
    /// Sand, ash, powder snow, sawdust: a run-off that eats speed.
    Soft,
    /// Deep mud: slow to turn, slow to pull away, slow on foot.
    Mud,
    /// Puddles and wet slate: greasy, wide in the turns.
    Wet,
    /// Ice and oil: you go where you were going, and keep your speed.
    Slick,
}

/// A zone of different ground in an arena built from data (v69): a flat
/// polygon, and the heights between which feet in it stand on it.
#[derive(Clone, Copy, Debug)]
pub struct Patch {
    /// The material, as the generator names it, for how it looks and sounds.
    pub kind: &'static str,
    pub surface: Surface,
    /// Its corners (x, z), in order round it.
    pub corners: &'static [(f32, f32)],
    pub low: f32,
    pub high: f32,
}

impl Patch {
    /// Whether feet at `pos` stand in it.
    pub fn holds(&self, pos: Vec3) -> bool {
        if pos.y < self.low || pos.y > self.high {
            return false;
        }
        // Even-odd crossings of a ray along +x.
        let mut inside = false;
        let n = self.corners.len();
        for k in 0..n {
            let (ax, az) = self.corners[k];
            let (bx, bz) = self.corners[(k + 1) % n];
            if (az > pos.z) != (bz > pos.z) && pos.x < ax + (pos.z - az) / (bz - az) * (bx - ax) {
                inside = !inside;
            }
        }
        inside
    }
}

/// How a surface changes the drive: each a factor on a term `drive_on`
/// already has, but `top`, which adds to the top speed in m/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    pub grip: f32,
    pub scrub: f32,
    pub brake: f32,
    pub top: f32,
    pub fade: f32,
    pub drive: f32,
    pub foot: f32,
}

impl Feel {
    pub const FIRM: Self = Self {
        grip: 1.,
        scrub: 1.,
        brake: 1.,
        top: 0.,
        fade: 1.,
        drive: 1.,
        foot: 1.,
    };
}

/// Gravel's break-away: past this angle off the line the tail lets go.
const BREAKAWAY: f32 = 0.349;
/// A spill (leaving ice or oil crossed up) needs this pace, in m/s...
pub const SPILL_SPEED: f32 = 22.;
/// ...and steering at least this far (radians) off the line of travel.
pub const SPILL_ANGLE: f32 = 1.047;

impl Surface {
    /// The surface of a hull of `kind`, as the generators name them.
    pub fn of(kind: &str) -> Self {
        match kind {
            "boards" | "boards_bank" | "boards_line" | "boards_wall" | "tin" | "tin_roof" => {
                Self::Boards
            }
            "salt_pan" | "clay_pan" => Self::Hardpan,
            "gravel" | "scree" => Self::Gravel,
            "sand" | "ash" | "powder" | "sawdust" => Self::Soft,
            "mud" => Self::Mud,
            "puddle" | "wet_slate" => Self::Wet,
            "ice" | "oil" => Self::Slick,
            _ => Self::Firm,
        }
    }

    /// The ground under a rider standing at `pos` on `map`: a zone first,
    /// then the hull under the feet.
    pub fn under(map: ArenaId, pos: Vec3, schema: u8) -> Self {
        kind_under(map, pos, schema).map_or(Self::Firm, Self::of)
    }

    /// The name shown beside the speed read-out, and in the feed.
    pub fn name(self) -> &'static str {
        match self {
            Self::Firm => "Firm",
            Self::Boards => "Boards",
            Self::Hardpan => "Salt pan",
            Self::Gravel => "Gravel",
            Self::Soft => "Soft",
            Self::Mud => "Mud",
            Self::Wet => "Wet",
            Self::Slick => "Slick",
        }
    }

    /// How it drives, turning `angle` radians off the line of travel.
    pub fn feel(self, angle: f32) -> Feel {
        let hard = angle.abs() > BREAKAWAY;
        let f = |grip, scrub, brake, top, fade, drive, foot| Feel {
            grip,
            scrub,
            brake,
            top,
            fade,
            drive,
            foot,
        };
        match self {
            Self::Firm => Feel::FIRM,
            Self::Boards => f(1.15, 1., 1.1, 0., 1., 1.1, 1.),
            Self::Hardpan => f(0.8, 0.7, 0.8, 2., 0.7, 0.9, 1.),
            Self::Gravel if hard => f(1.5, 1.8, 0.7, -1., 1., 0.8, 0.9),
            Self::Gravel => f(0.85, 1., 0.7, -1., 1., 0.8, 0.9),
            Self::Soft => f(0.9, 1.2, 1.3, -6., 2.5, 0.85, 0.8),
            Self::Mud => f(0.7, 0.8, 1.2, -7., 4., 0.85, 0.7),
            Self::Wet => f(0.6, 0.5, 0.6, 0., 1., 0.85, 1.),
            Self::Slick => f(0.22, 0.1, 0.2, 3., 0.25, 0.3, 0.6),
        }
    }

    /// Ground a rider crossed up on ice bites on hard enough to throw them.
    pub fn bites(self) -> bool {
        self.feel(0.).grip >= 0.8
    }
}

/// The kind of the hull under a rider standing at `pos` (v69, arenas built
/// from data only).
pub fn kind_under(map: ArenaId, pos: Vec3, schema: u8) -> Option<&'static str> {
    if schema < crate::matchplay::BEAM_VERSION || map.spec().is_none() {
        return None;
    }
    let spec = map.spec()?;
    if let Some(zone) = spec.patches.iter().find(|zone| zone.holds(pos)) {
        return Some(zone.kind);
    }
    map.first_hull(
        pos + Vec3::Y * 0.05,
        Vec3::NEG_Y * 0.12,
        crate::RADIUS,
        crate::HEIGHT,
    )
    .map(|(_, _, hull)| hull.kind)
}

/// The direction the rider is steering, flat, from this tick's input.
pub(crate) fn steering(i: Input) -> Vec3 {
    let a = i.yaw_rad();
    let (s, c) = (libm::sinf(a), libm::cosf(a));
    let wish =
        Vec3::new(s, 0., c) * f32::from(i.forward) + Vec3::new(c, 0., -s) * f32::from(i.side);
    wish.normalize_or_zero()
}

/// Spun out (v69): a mounted, grounded rider who came off ice or oil this
/// tick onto ground that grips, at a gallop or more, steering 60 degrees or
/// more off their line, is thrown, as a motorcycle high-sides. Not steering
/// is always safe. `was` is the kind of ground under them before the tick's
/// move. The throw comes as a blow from the side they were steering away
/// from, so the host and a predicting client both take it as a mover's.
pub fn spill(
    map: ArenaId,
    was: Option<&str>,
    r: &Rider,
    i: Input,
    schema: u8,
) -> Option<crate::movers::Bump> {
    let kind = match was {
        Some("ice") => crate::movers::MoverKind::Ice,
        Some("oil") => crate::movers::MoverKind::Oil,
        _ => return None,
    };
    if !r.grounded || r.kit.foot_ticks > 0 || r.hp <= 0 || r.dead != 0 {
        return None;
    }
    let speed = r.speed();
    if speed < SPILL_SPEED || !Surface::under(map, r.pos, schema).bites() {
        return None;
    }
    let wish = steering(i);
    let line = r.vel.with_y(0.) / speed;
    if wish == Vec3::ZERO || line.dot(wish) > libm::cosf(SPILL_ANGLE) {
        return None;
    }
    // The tail swings out away from the turn.
    let normal = (line - wish).with_y(0.).normalize_or_zero();
    Some(crate::movers::Bump {
        kind,
        normal,
        blow: crate::movers::UNSEAT_BLOW + speed - SPILL_SPEED,
        at: r.pos - normal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_map_to_surfaces_and_the_rest_is_firm() {
        assert_eq!(Surface::of("ice"), Surface::Slick);
        assert_eq!(Surface::of("oil"), Surface::Slick);
        assert_eq!(Surface::of("mud"), Surface::Mud);
        assert_eq!(Surface::of("gravel"), Surface::Gravel);
        assert_eq!(Surface::of("tin_roof"), Surface::Boards);
        for kind in ["turf", "slate", "dike", "cinder_road", "net", "salt_bank"] {
            assert_eq!(Surface::of(kind), Surface::Firm, "{kind}");
        }
        assert_eq!(Surface::Firm.feel(1.), Feel::FIRM);
        // Gravel lets go past 20 degrees.
        assert!(Surface::Gravel.feel(0.5).grip > Surface::Gravel.feel(0.1).grip);
        assert!(!Surface::Slick.bites() && !Surface::Mud.bites());
        assert!(Surface::Firm.bites() && Surface::Hardpan.bites());
    }

    #[test]
    fn the_old_arenas_and_old_rules_are_all_firm() {
        let at = Vec3::new(0., 0.001, 0.);
        for map in [ArenaId::Coop, ArenaId::RedGorge, ArenaId::Thornwatch] {
            assert_eq!(Surface::under(map, at, crate::VERSION), Surface::Firm);
        }
    }
}
