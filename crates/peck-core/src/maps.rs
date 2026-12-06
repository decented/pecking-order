//! Fixed arena data shared by authority, prediction and presentation.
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
}
impl std::str::FromStr for ArenaId {
    type Err = &'static str;

    fn from_str(name: &str) -> Result<Self, Self::Err> {
        match name {
            "coop" => Ok(Self::Coop),
            "red-gorge" => Ok(Self::RedGorge),
            "thornwatch" => Ok(Self::Thornwatch),
            "gallery" => Ok(Self::Gallery),
            "gorge-run" => Ok(Self::GorgeRun),
            "narrows" => Ok(Self::Narrows),
            _ => Err("Choose coop, red-gorge, or thornwatch."),
        }
    }
}
impl ArenaId {
    pub const ALL: [Self; 3] = [Self::Coop, Self::RedGorge, Self::Thornwatch];
    pub fn title(self) -> &'static str {
        match self {
            Self::Coop => "The Coop",
            Self::RedGorge => "Red Gorge",
            Self::Thornwatch => "Thornwatch",
            Self::Gallery => "Gallop Gallery",
            Self::GorgeRun => "Gorge Run",
            Self::Narrows => "The Narrows",
        }
    }
    pub fn description(self) -> &'static str {
        match self {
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
        }
    }
    pub fn hulls(self) -> &'static [arena::Hull] {
        match self {
            Self::Coop => arena::COURSE,
            Self::RedGorge => arena::GORGE,
            Self::Thornwatch => arena::OUTPOST,
            Self::Gallery => arena::GALLERY,
            Self::GorgeRun => arena::GORGE_RUN,
            Self::Narrows => arena::NARROWS_RUN,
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
        match self {
            Self::Coop => &PADS,
            Self::RedGorge => &G,
            Self::Thornwatch => &T,
            Self::Gallery => &crate::gallery::PADS,
            Self::GorgeRun => &crate::gallery::GORGE_PADS,
            Self::Narrows => &crate::gallery::NARROWS_PADS,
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
        match self {
            Self::Coop => &SIGNS,
            Self::RedGorge => &G,
            Self::Thornwatch => &T,
            Self::Gallery => &crate::gallery::SIGNS,
            Self::GorgeRun => &crate::gallery::GORGE_SIGNS,
            Self::Narrows => &crate::gallery::NARROWS_SIGNS,
        }
    }
}
const fn layout(points: [[f32; 3]; 9]) -> [(Item, Vec3); 9] {
    let mut pads = PADS;
    let mut i = 0;
    while i < 9 {
        pads[i].1 = Vec3::from_array(points[i]);
        i += 1;
    }
    pads
}
