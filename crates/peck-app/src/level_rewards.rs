//! A reward at every level from 2 to 50.
//!
//! Every fifth level opens a rider title ([`crate::progression::TITLES`]).
//! The four levels between pay, in turn, a rider plate, a colourway, a stage
//! light and another colourway ([`ladder`]).
//!
//! # Nothing new crosses the wire
//!
//! - **Colourways** are a plumage and a tack colour. Worn, they go into the
//!   livery as the free RGB the garage's hex fields already write
//!   (`Appearance::coat_rgb`, `trim_rgb`): every build since the first public
//!   one reads them, so riders on 0.9.55 to 0.9.58 see the colours as they
//!   are and nothing in the packed appearance gains a new value.
//! - **Rider plates** frame the level card on the main menu and the XP card on
//!   the results. Only this machine draws them.
//! - **Stage lights** light the turntable in the garage. Only this machine
//!   draws them.
//!
//! The choices are kept in [`crate::progression::Progress`] (plate, light)
//! and the livery (colourway), on this machine.
use crate::cup::Reward;
use crate::progression::{MAX_LEVEL, TITLES, title_level};

/// What a level pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A rider title, an index into [`TITLES`].
    Title,
    /// A plumage and tack colourway, an index into [`COLOURWAYS`].
    Colourway,
    /// A rider plate, an index into [`PLATES`].
    Plate,
    /// A garage stage light, an index into [`LIGHTS`].
    Light,
}

/// One level's reward.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelReward {
    pub level: u8,
    pub kind: Kind,
    pub index: usize,
}

impl LevelReward {
    pub fn name(self) -> &'static str {
        match self.kind {
            Kind::Title => TITLES[self.index],
            Kind::Colourway => COLOURWAYS[self.index].name,
            Kind::Plate => PLATES[self.index].name,
            Kind::Light => LIGHTS[self.index].name,
        }
    }
    /// What it is: "colourway", "rider plate", "stage light" or "title".
    pub fn kind_word(self) -> &'static str {
        match self.kind {
            Kind::Title => "title",
            Kind::Colourway => "colourway",
            Kind::Plate => "rider plate",
            Kind::Light => "stage light",
        }
    }
    /// "Sandpiper colourway".
    pub fn label(self) -> String {
        format!("{} {}", self.name(), self.kind_word())
    }
}

/// A locked reward on try in the garage. Never saved and never sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TryOn {
    /// A Cup reward colourway, an index into [`crate::cup::REWARDS`].
    Cup(usize),
    Colourway(usize),
    Plate(usize),
    Light(usize),
}

/// The reward pattern between titles, by the level's place after the last
/// title (1 to 4). Level 1 pays nothing: it is where everyone starts.
const BETWEEN: [Kind; 4] = [Kind::Plate, Kind::Colourway, Kind::Light, Kind::Colourway];

/// The whole ladder, levels 2 to 50 in order: one reward a level.
pub fn ladder() -> Vec<LevelReward> {
    let mut counts = [0usize; 4];
    let mut out = Vec::new();
    for level in 2..=MAX_LEVEL {
        let kind = if level % 5 == 0 {
            Kind::Title
        } else {
            BETWEEN[usize::from(level % 5) - 1]
        };
        let slot = kind as usize;
        let index = if kind == Kind::Title {
            usize::from(level / 5) - 1
        } else {
            counts[slot]
        };
        counts[slot] += 1;
        out.push(LevelReward { level, kind, index });
    }
    out
}

/// The level that opens reward `index` of `kind`.
pub fn level_of(kind: Kind, index: usize) -> u8 {
    if kind == Kind::Title {
        return title_level(index);
    }
    ladder()
        .into_iter()
        .find(|r| r.kind == kind && r.index == index)
        .map_or(u8::MAX, |r| r.level)
}

/// Whether reward `index` of `kind` is open at `level`.
pub fn open(kind: Kind, index: usize, level: u8) -> bool {
    level >= level_of(kind, index)
}

/// The rewards crossed going from `before` to `after`: levels above `before`
/// up to and including `after`.
pub fn crossed(before: u8, after: u8) -> Vec<LevelReward> {
    ladder()
        .into_iter()
        .filter(|r| r.level > before && r.level <= after)
        .collect()
}

/// The next reward above `level`, if any is left.
pub fn next_after(level: u8) -> Option<LevelReward> {
    ladder().into_iter().find(|r| r.level > level)
}

/// "Next: Golden hour stage light at level 3", or, at the top, that every
/// reward is in.
pub fn next_line(level: u8) -> String {
    next_after(level).map_or_else(
        || "Every level reward is yours".to_owned(),
        |r| format!("Next: {} at level {}", r.label(), r.level),
    )
}

/// Colourways the levels pay: plumage and tack, worn as the livery's free
/// RGB, so no new value goes to other riders.
pub const COLOURWAYS: [Reward; 20] = [
    colourway("Sandpiper", [214, 190, 150], [120, 72, 44]),
    colourway("Saltbush", [150, 170, 140], [70, 84, 60]),
    colourway("Ember Trot", [196, 96, 52], [60, 40, 34]),
    colourway("Mint Julep", [120, 210, 180], [30, 60, 62]),
    colourway("Night Heron", [52, 62, 84], [200, 170, 90]),
    colourway("Rosefinch", [214, 120, 140], [90, 40, 60]),
    colourway("Thunder Egg", [96, 92, 104], [236, 186, 64]),
    colourway("Paprika", [170, 52, 40], [240, 220, 190]),
    colourway("Lagoon", [40, 130, 150], [236, 230, 214]),
    colourway("Lichen", [170, 180, 100], [80, 60, 40]),
    colourway("Cinder", [44, 40, 42], [230, 92, 40]),
    colourway("Marigold", [240, 170, 40], [120, 40, 30]),
    colourway("Storm Petrel", [120, 136, 150], [30, 34, 40]),
    colourway("Pomegranate", [130, 30, 60], [220, 180, 120]),
    colourway("Glacier", [210, 230, 240], [60, 110, 160]),
    colourway("Moss Agate", [60, 110, 80], [210, 200, 170]),
    colourway("Flamingo", [244, 150, 160], [40, 40, 50]),
    colourway("Old Brass", [160, 130, 70], [60, 50, 40]),
    colourway("Midnight Rally", [24, 30, 60], [240, 240, 240]),
    colourway("Phoenix", [230, 70, 30], [250, 200, 60]),
];

const fn colourway(name: &'static str, plumage: [u8; 3], tack: [u8; 3]) -> Reward {
    Reward {
        name,
        plumage,
        tack,
    }
}

/// How a rider plate frames a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frame {
    /// A line all the way round.
    Rim,
    /// A thick band along the top.
    Band,
    /// Brackets at the four corners.
    Corners,
    /// All three.
    Full,
}

pub struct Plate {
    pub name: &'static str,
    pub colour: [u8; 3],
    pub frame: Frame,
}

/// Rider plates: a frame round the level card (main menu) and the XP card
/// (results), on this machine only.
pub const PLATES: [Plate; 9] = [
    plate("Copper rim", [214, 122, 66], Frame::Rim),
    plate("Paddock band", [94, 214, 180], Frame::Band),
    plate("Cobalt corners", [96, 140, 236], Frame::Corners),
    plate("Brass rim", [214, 182, 86], Frame::Rim),
    plate("Rose band", [236, 128, 160], Frame::Band),
    plate("Thorn corners", [140, 196, 84], Frame::Corners),
    plate("Ice rim", [176, 224, 244], Frame::Rim),
    plate("Ember band", [244, 104, 44], Frame::Band),
    plate("Gold leaf", [244, 204, 84], Frame::Full),
];

const fn plate(name: &'static str, colour: [u8; 3], frame: Frame) -> Plate {
    Plate {
        name,
        colour,
        frame,
    }
}

/// A light for the garage's turntable: the sun's colour and the sky and
/// ground fill, as the character pass takes them.
pub struct Light {
    pub name: &'static str,
    pub sun: [f32; 3],
    pub sky: [f32; 3],
    pub ground: [f32; 3],
}

/// The paddock's own light, before any stage light is chosen.
pub const DAYLIGHT: Light = Light {
    name: "Paddock daylight",
    sun: [1.43, 1.28, 1.12],
    sky: [0.48, 0.55, 0.65],
    ground: [0.39, 0.32, 0.28],
};

/// Stage lights for the garage turntable, on this machine only.
pub const LIGHTS: [Light; 10] = [
    light(
        "Golden hour",
        [1.62, 1.12, 0.70],
        [0.46, 0.42, 0.44],
        [0.44, 0.30, 0.20],
    ),
    light(
        "Blue hour",
        [0.86, 1.00, 1.46],
        [0.36, 0.46, 0.72],
        [0.22, 0.24, 0.34],
    ),
    light(
        "Lantern glow",
        [1.58, 1.02, 0.52],
        [0.30, 0.24, 0.22],
        [0.42, 0.26, 0.14],
    ),
    light(
        "Dawn pink",
        [1.50, 1.08, 1.10],
        [0.56, 0.48, 0.60],
        [0.40, 0.30, 0.32],
    ),
    light(
        "Storm grey",
        [1.02, 1.06, 1.12],
        [0.50, 0.52, 0.56],
        [0.30, 0.30, 0.30],
    ),
    light(
        "Footlights",
        [1.20, 1.10, 0.96],
        [0.24, 0.24, 0.30],
        [0.70, 0.56, 0.42],
    ),
    light(
        "Moonlit",
        [0.80, 0.92, 1.30],
        [0.22, 0.28, 0.46],
        [0.14, 0.14, 0.20],
    ),
    light(
        "Ember pit",
        [1.70, 0.82, 0.46],
        [0.34, 0.20, 0.18],
        [0.56, 0.24, 0.12],
    ),
    light(
        "Mint neon",
        [0.92, 1.46, 1.24],
        [0.26, 0.50, 0.46],
        [0.20, 0.34, 0.30],
    ),
    light(
        "Council gold",
        [1.74, 1.40, 0.76],
        [0.52, 0.46, 0.34],
        [0.48, 0.36, 0.18],
    ),
];

const fn light(name: &'static str, sun: [f32; 3], sky: [f32; 3], ground: [f32; 3]) -> Light {
    Light {
        name,
        sun,
        sky,
        ground,
    }
}

/// A light's swatch: its sun's colour, brought into display range.
pub fn light_swatch(light: &Light) -> [u8; 3] {
    let top = light.sun.iter().copied().fold(0f32, f32::max).max(1.);
    light
        .sun
        .map(|c| (c / top * 255.).round().clamp(0., 255.) as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::{MatchSummary, Progress, xp_for_level};

    #[test]
    fn every_level_from_2_to_50_pays_a_reward_and_each_is_used() {
        let ladder = ladder();
        for level in 2..=MAX_LEVEL {
            let paid: Vec<_> = ladder.iter().filter(|r| r.level == level).collect();
            assert!(!paid.is_empty(), "level {level} pays nothing");
        }
        assert!(ladder.iter().all(|r| r.level >= 2));
        // Every entry of every table is on the ladder once, at the level the
        // table's own lookup gives, and nothing points past a table.
        for (kind, len) in [
            (Kind::Title, TITLES.len()),
            (Kind::Colourway, COLOURWAYS.len()),
            (Kind::Plate, PLATES.len()),
            (Kind::Light, LIGHTS.len()),
        ] {
            let on: Vec<_> = ladder.iter().filter(|r| r.kind == kind).collect();
            assert_eq!(on.len(), len, "{kind:?}: every entry, once");
            for (i, r) in on.iter().enumerate() {
                assert_eq!(r.index, i, "{kind:?} in table order");
                assert_eq!(level_of(kind, i), r.level);
                assert!(!r.name().is_empty());
            }
        }
        // Titles keep their levels.
        for (i, _) in TITLES.iter().enumerate() {
            assert_eq!(level_of(Kind::Title, i), title_level(i));
        }
        // Names are distinct within a kind, so a "Wearing" match is exact.
        let mut names: Vec<_> = COLOURWAYS.iter().map(|c| c.name).collect();
        names.extend(crate::cup::REWARDS.iter().map(|c| c.name));
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), COLOURWAYS.len() + crate::cup::REWARDS.len());
        // No level colourway repeats a Cup reward's colours, so wearing one
        // names one.
        for c in &COLOURWAYS {
            assert!(
                crate::cup::REWARDS
                    .iter()
                    .all(|r| (r.plumage, r.tack) != (c.plumage, c.tack))
            );
        }
        assert_eq!(next_after(1).map(|r| r.level), Some(2));
        assert_eq!(next_after(MAX_LEVEL), None);
        assert_eq!(
            next_line(1),
            format!("Next: {} colourway at level 2", COLOURWAYS[0].name)
        );
    }

    #[test]
    fn a_colourway_worn_packs_as_free_rgb_old_builds_read() {
        use peck_session::Appearance;
        for c in &COLOURWAYS {
            let worn = Appearance {
                breed: 1,
                rider: 9,
                coat_rgb: Some(c.plumage),
                trim_rgb: Some(c.tack),
                ..Default::default()
            };
            let code = worn.pack();
            // The same code an earlier build's hex field writes for these
            // colours: nothing in it is new.
            assert_eq!(Appearance::unpack(code), worn);
        }
    }

    #[test]
    fn a_match_lists_the_rewards_it_crossed() {
        let summary = MatchSummary {
            arena: peck_session::ArenaId::Coop,
            place: 1,
            field: 4,
            won: true,
            frags: 8,
            frag_weapons: vec![peck_session::Weapon::Laser; 8],
            ..Default::default()
        };
        let mut progress = Progress {
            version: 1,
            xp: xp_for_level(2) - 1,
            ..Default::default()
        };
        let report = progress.award(&summary, 1_765_324_800);
        let (before, after) = (report.level_before(), report.level_after());
        assert!(after >= 2, "{before} → {after}");
        assert_eq!(report.new_rewards, crossed(before, after));
        assert_eq!(report.new_rewards[0].level, 2);
        assert_eq!(report.new_rewards[0].kind, Kind::Colourway);
        // The titles crossed are among them.
        for &t in &report.new_titles {
            assert!(
                report
                    .new_rewards
                    .iter()
                    .any(|r| r.kind == Kind::Title && r.index == t)
            );
        }
        // A match that crosses no level lists none.
        let mut top = Progress {
            version: 1,
            xp: xp_for_level(u32::from(MAX_LEVEL)),
            ..Default::default()
        };
        assert!(top.award(&summary, 1_765_324_800).new_rewards.is_empty());
    }

    #[test]
    fn plates_and_lights_open_at_their_level_only() {
        let mut progress = Progress::default();
        progress.choose_plate(Some(0));
        assert_eq!(progress.worn_plate(), None, "locked at level 1");
        progress.xp = xp_for_level(u32::from(level_of(Kind::Plate, 0)));
        progress.choose_plate(Some(0));
        assert_eq!(progress.worn_plate(), Some(0));
        progress.choose_plate(Some(1));
        assert_eq!(progress.worn_plate(), Some(0), "plate 1 is still locked");
        // At level 6, the first stage light (level 3) is open, the second
        // (level 8) is not.
        progress.choose_light(Some(1));
        assert_eq!(progress.worn_light(), None);
        progress.choose_light(Some(0));
        assert_eq!(progress.worn_light(), Some(0));
        progress.xp = xp_for_level(u32::from(level_of(Kind::Light, 1)));
        progress.choose_light(Some(1));
        assert_eq!(progress.worn_light(), Some(1));
        progress.choose_light(None);
        assert_eq!(progress.worn_light(), None);
    }
}
