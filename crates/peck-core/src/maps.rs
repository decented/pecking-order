//! Fixed arena data shared by authority, prediction and presentation.
#[path = "../coop_xl.rs"]
pub(crate) mod coop_xl;
use crate::{Item, PADS, SIGNS, Vec3, arena};
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArenaId {
    #[default]
    Coop,
    RedGorge,
    Thornwatch,
    /// The Gallop Gallery: a practice assault course of pop-up targets
    /// (v55). Never in a match, a Cup or a LAN room.
    Gallery,
    /// The Gorge Run: a one-way canyon course whose rockfalls only fall to
    /// an egg charged at a full gallop (v55). Never in a match either.
    GorgeRun,
    /// The Narrows: the second gorge, with feds who fire back, fuses that
    /// need a held beam and a dust storm on the rider's heels (v56).
    Narrows,
    CoopXl,
    /// Clover Downs: four banked loops round a hub (v68). The first arena
    /// built wholly from data: see [`crate::arenas`].
    Clover,
    /// Mirage Serpent: a wide ribbon across a salt flat (v68).
    Serpent,
    /// Quarry Run: three terraces, with boulders, logs and a gate that move (v68).
    Quarry,
    /// Polder Mill: a dike circuit round a windmill whose sails sweep (v68).
    Polder,
    /// Cinder Cone: a banked road down the inside of a volcano (v68).
    Cinder,
    /// The Coop rebuilt for speed (v69): an oval with a wall to ride, round
    /// a henhouse whose roof is a banking.
    CoopOval,
    /// Glacier Pipe: a valley of quarter pipes round an ice river (v69).
    Glacier,
    /// Midnight Flyover: a broken bridge and two corkscrews (v69).
    Flyover,
    /// Red Mesa: table rocks and thermals to glide from (v69).
    Mesa,
}
impl std::str::FromStr for ArenaId {
    type Err = &'static str;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "coop-xl" => Ok(Self::CoopXl),
            "coop" => Ok(Self::Coop),
            "red-gorge" => Ok(Self::RedGorge),
            "thornwatch" => Ok(Self::Thornwatch),
            "gallery" => Ok(Self::Gallery),
            "gorge-run" => Ok(Self::GorgeRun),
            "narrows" => Ok(Self::Narrows),
            "clover" => Ok(Self::Clover),
            "serpent" => Ok(Self::Serpent),
            "quarry" => Ok(Self::Quarry),
            "polder" => Ok(Self::Polder),
            "cinder" => Ok(Self::Cinder),
            "coop-oval" => Ok(Self::CoopOval),
            "glacier" => Ok(Self::Glacier),
            "flyover" => Ok(Self::Flyover),
            "mesa" => Ok(Self::Mesa),
            _ => Err(
                "Choose coop, coop-xl, red-gorge, thornwatch, clover, serpent, quarry, polder or cinder.",
            ),
        }
    }
}
impl ArenaId {
    /// The arenas offered in menus, rooms and rotation: from 0.9.64 the
    /// arenas built for speed. The first four and Mirage Serpent stay for
    /// their recordings.
    pub const ALL: [Self; 8] = [
        Self::CoopOval,
        Self::Clover,
        Self::Polder,
        Self::Quarry,
        Self::Cinder,
        Self::Glacier,
        Self::Flyover,
        Self::Mesa,
    ];
    /// One more than the last discriminant, for tables indexed by arena.
    pub const COUNT: usize = Self::Mesa as usize + 1;
    pub const fn half_width(self) -> f32 {
        match self {
            Self::Clover => return crate::arenas::CLOVER_HALF.0,
            Self::Serpent => return crate::arenas::SERPENT_HALF.0,
            Self::Quarry => return crate::arenas::QUARRY_HALF.0,
            Self::Polder => return crate::arenas::POLDER_HALF.0,
            Self::Cinder => return crate::arenas::CINDER_HALF.0,
            Self::CoopOval => return crate::arenas::COOP_OVAL_HALF.0,
            Self::Glacier => return crate::arenas::GLACIER_HALF.0,
            Self::Flyover => return crate::arenas::FLYOVER_HALF.0,
            Self::Mesa => return crate::arenas::MESA_HALF.0,
            _ => {}
        }
        self.scale_xz(Vec3::new(arena::HALF_WIDTH, 0., 0.)).x
    }
    pub const fn half_length(self) -> f32 {
        match self {
            Self::Clover => return crate::arenas::CLOVER_HALF.1,
            Self::Serpent => return crate::arenas::SERPENT_HALF.1,
            Self::Quarry => return crate::arenas::QUARRY_HALF.1,
            Self::Polder => return crate::arenas::POLDER_HALF.1,
            Self::Cinder => return crate::arenas::CINDER_HALF.1,
            Self::CoopOval => return crate::arenas::COOP_OVAL_HALF.1,
            Self::Glacier => return crate::arenas::GLACIER_HALF.1,
            Self::Flyover => return crate::arenas::FLYOVER_HALF.1,
            Self::Mesa => return crate::arenas::MESA_HALF.1,
            _ => {}
        }
        self.scale_xz(Vec3::new(0., 0., arena::HALF_LENGTH)).z
    }
    /// The spec of an arena that has one; the arenas before v68 do not.
    pub(crate) fn data(self) -> &'static crate::arenas::ArenaSpec {
        self.spec().expect("an arena built from data")
    }
    /// The command-line name.
    pub fn slug(self) -> &'static str {
        match self {
            Self::CoopXl => "coop-xl",
            Self::Coop => "coop",
            Self::RedGorge => "red-gorge",
            Self::Thornwatch => "thornwatch",
            Self::Gallery => "gallery",
            Self::GorgeRun => "gorge-run",
            Self::Narrows => "narrows",
            Self::Clover
            | Self::Serpent
            | Self::Quarry
            | Self::Polder
            | Self::Cinder
            | Self::CoopOval
            | Self::Glacier
            | Self::Flyover
            | Self::Mesa => self.data().slug,
        }
    }
    pub const fn scale_xz(self, pos: Vec3) -> Vec3 {
        if matches!(self, Self::CoopXl) {
            Vec3::new(
                pos.x * coop_xl::WIDTH_FACTOR,
                pos.y,
                pos.z * coop_xl::LENGTH_FACTOR,
            )
        } else {
            pos
        }
    }
    pub const ORIGINAL: [Self; 3] = [Self::Coop, Self::RedGorge, Self::Thornwatch];
    pub fn title(self) -> &'static str {
        match self {
            Self::CoopXl => "The Coop XL",
            // Kept for the Cups, basic training and old replays; the Coop
            // in the arena list is the one rebuilt for speed.
            Self::Coop => "Classic Coop",
            Self::RedGorge => "Red Gorge",
            Self::Thornwatch => "Thornwatch",
            Self::Gallery => "Gallop Gallery",
            Self::GorgeRun => "Gorge Run",
            Self::Narrows => "The Narrows",
            Self::Clover
            | Self::Serpent
            | Self::Quarry
            | Self::Polder
            | Self::Cinder
            | Self::CoopOval
            | Self::Glacier
            | Self::Flyover
            | Self::Mesa => self.data().title,
        }
    }
    pub fn description(self) -> &'static str {
        match self {
            Self::CoopXl => {
                "Longer straights, wide drops and two new shortcuts up to the pit roofs."
            }
            Self::Coop => "Banked plywood and pit galleries. Carry speed along the high rim.",
            Self::RedGorge => {
                "A dry river cuts between sandstone shelves. Contest the weapon on the rock span."
            }
            Self::Thornwatch => {
                "Race beneath acacias and through the hangars. The relay tower commands the yard."
            }
            Self::Gallery => {
                "A fairground assault course of pop-up targets. Ride it again and again to compare."
            }
            Self::GorgeRun => {
                "Drop into the canyon. Rockfalls only break under an egg charged at a full gallop."
            }
            Self::Narrows => {
                "Feds fire back, fuses want a held beam, and a dust storm rides your heels."
            }
            Self::Clover
            | Self::Serpent
            | Self::Quarry
            | Self::Polder
            | Self::Cinder
            | Self::CoopOval
            | Self::Glacier
            | Self::Flyover
            | Self::Mesa => self.data().description,
        }
    }
    pub fn hulls(self) -> &'static [arena::Hull] {
        match self {
            Self::CoopXl => arena::COOP_XL,
            Self::Coop => arena::COURSE,
            Self::RedGorge => arena::GORGE,
            Self::Thornwatch => arena::OUTPOST,
            Self::Gallery => arena::GALLERY,
            Self::GorgeRun => arena::GORGE_RUN,
            Self::Narrows => arena::NARROWS_RUN,
            Self::Clover => arena::CLOVER,
            Self::Serpent => arena::SERPENT,
            Self::Quarry => arena::QUARRY,
            Self::Polder => arena::POLDER,
            Self::Cinder => arena::CINDER,
            Self::CoopOval => arena::COOP_OVAL,
            Self::Glacier => arena::GLACIER,
            Self::Flyover => arena::FLYOVER,
            Self::Mesa => arena::MESA,
        }
    }
    pub fn pads(self) -> &'static [(Item, Vec3); 9] {
        const G: [(Item, Vec3); 9] = layout([
            [-15., 0., -50.],
            [40., 0., 55.],
            [-7., 0., -19.],
            [13., 0., 44.],
            [0., 9., 23.],
            [-42., 0., -61.],
            [17., 0., 75.],
            [43., 0., -24.],
            [-36., 0., 71.],
        ]);
        const T: [(Item, Vec3); 9] = layout([
            [-5., 0., -34.],
            [32., 0., 52.],
            [-21., 0., -43.],
            [19., 0., 34.],
            [0., 8.25, 0.],
            [-40., 0., -53.],
            [-30., 0., 68.],
            [49., 0., -41.],
            [6., 0., 83.],
        ]);
        const XL: [(Item, Vec3); 9] = {
            let mut points = PADS;
            let mut i = 0;
            while i < points.len() {
                points[i].1 = ArenaId::CoopXl.scale_xz(points[i].1);
                i += 1;
            }
            points
        };
        match self {
            Self::CoopXl => &XL,
            Self::Coop => &PADS,
            Self::RedGorge => &G,
            Self::Thornwatch => &T,
            Self::Gallery => &crate::gallery::PADS,
            Self::GorgeRun => &crate::gallery::GORGE_PADS,
            Self::Narrows => &crate::gallery::NARROWS_PADS,
            Self::Clover
            | Self::Serpent
            | Self::Quarry
            | Self::Polder
            | Self::Cinder
            | Self::CoopOval
            | Self::Glacier
            | Self::Flyover
            | Self::Mesa => &self.data().pads,
        }
    }
    pub fn signs(self) -> &'static [Vec3; 6] {
        const G: [Vec3; 6] = [
            Vec3::new(-20., 1.9, -50.),
            Vec3::new(19., 1.9, 45.),
            Vec3::new(39., 1.9, -22.),
            Vec3::new(-35., 1.9, 65.),
            Vec3::new(5., 1.9, 36.),
            Vec3::new(15., 1.9, -71.),
        ];
        const T: [Vec3; 6] = [
            Vec3::new(-11., 1.9, -38.),
            Vec3::new(13., 1.9, 42.),
            Vec3::new(-37., 1.9, 28.),
            Vec3::new(36., 1.9, -24.),
            Vec3::new(-15., 1.9, 65.),
            Vec3::new(18., 1.9, -63.),
        ];
        const XL: [Vec3; 6] = {
            let mut points = SIGNS;
            let mut i = 0;
            while i < points.len() {
                points[i] = ArenaId::CoopXl.scale_xz(points[i]);
                i += 1;
            }
            points
        };
        match self {
            Self::CoopXl => &XL,
            Self::Coop => &SIGNS,
            Self::RedGorge => &G,
            Self::Thornwatch => &T,
            Self::Gallery => &crate::gallery::SIGNS,
            Self::GorgeRun => &crate::gallery::GORGE_SIGNS,
            Self::Narrows => &crate::gallery::NARROWS_SIGNS,
            Self::Clover
            | Self::Serpent
            | Self::Quarry
            | Self::Polder
            | Self::Cinder
            | Self::CoopOval
            | Self::Glacier
            | Self::Flyover
            | Self::Mesa => &self.data().signs,
        }
    }
}
pub(crate) const fn layout(points: [[f32; 3]; 9]) -> [(Item, Vec3); 9] {
    let mut pads = PADS;
    let mut i = 0;
    while i < 9 {
        pads[i].1 = Vec3::from_array(points[i]);
        i += 1;
    }
    pads
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ARENA_MOVEMENT, CRATE_WEAPONS_VERSION, Game, Input, Rider, Rules, move_on};

    #[test]
    fn coop_xl_keeps_the_old_course_and_schema_separate() {
        let map = ArenaId::CoopXl;
        assert_eq!((map.half_width(), map.half_length()), (85., 136.5));
        assert_eq!(map.hulls()[0].max, Vec3::new(85., 0., 136.5));
        assert_eq!(ArenaId::Coop.hulls()[0].max, Vec3::new(68., 0., 109.));
        assert!(
            Game::from_recorded_rules(
                Rules {
                    map,
                    ..Default::default()
                },
                1,
                CRATE_WEAPONS_VERSION
            )
            .is_err()
        );
    }

    #[test]
    fn coop_xl_can_ride_both_spurs_onto_the_pit_roofs() {
        let map = ArenaId::CoopXl;
        for (sign, x) in [(-1., -13.), (1., 18.25)] {
            let mut rider = Rider::spawn(1, 0);
            rider.pos = map.scale_xz(Vec3::new(x, 0.004, sign * 41.));
            rider.vel = Vec3::Z * sign * 14.;
            rider.yaw = if sign > 0. { 0 } else { i16::MIN };
            let input = Input {
                yaw: rider.yaw,
                forward: 127,
                slot: ARENA_MOVEMENT,
                ..Default::default()
            };
            for _ in 0..180 {
                move_on(map, &mut rider, input, false);
                if sign * rider.pos.z > 73. {
                    break;
                }
            }
            assert!(
                sign * rider.pos.z > 73. && rider.pos.y >= 4.2,
                "{:?}",
                rider.pos
            );
        }
    }
}
