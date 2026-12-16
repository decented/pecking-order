use crate::{authority::*, *};
use bincode::Options;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::collections::{BTreeMap, VecDeque};

#[path = "brains.rs"]
mod brains;
#[path = "momentum.rs"]
mod momentum;
#[path = "predicted_blast.rs"]
mod predicted_blast;
pub use predicted_blast::{BirdSeen, RemountStep, RemountTrace, RiderPredictor};
#[path = "companion.rs"]
mod companion;
pub use companion::RETURN_SPEED;
#[path = "breakaway.rs"]
mod breakaway;
pub use breakaway::{
    ARMED_VERSION, BEAM_DAMAGE, BEAM_REFIRE, BEAM_SPEED, BLINK_DAMAGE, BREAKAWAY_VERSION,
    BreakawayView, CHARGED_VERSION, CRATE_DROP_HEIGHT, CRATE_FALL_TICKS, EGG_FULL, EGG_FULL_SPEED,
    EMP_BLAST_RADIUS, EMP_WARNING_TICKS, FULL_BEAM_SPEED, Gadget, LASSO_PLUCK_SPEED, LaserTier,
    PULSE_SPEED, beam_strength, burn_end_second, burn_ticks, charged_blast, egg_charge_target,
    object_charge, swing,
};
#[path = "gallery.rs"]
pub mod gallery;
pub use gallery::{GALLERY_VERSION, GalleryStats, GalleryView, TargetState};
#[path = "bunting.rs"]
mod bunting;
#[path = "cake.rs"]
mod cake;
#[path = "furthest.rs"]
mod furthest;
pub use bunting::{
    BUNTING_VERSION, Crossing, FAIR_WARNING, HALF_SPAN, LINE_AHEAD, LINE_TICKS, ROPE_HEIGHT,
};
#[path = "joust.rs"]
mod joust;
#[path = "zap.rs"]
mod zap;
pub use zap::{
    ZAP_BITE, ZAP_BLAST_DAMAGE, ZAP_CHAIN, ZAP_CHAIN_REACH, ZAP_COOL, ZAP_DISCARD_TICKS, ZAP_EVERY,
    ZAP_FAR, ZAP_FINAL_TICKS, ZAP_HEAT_FULL, ZAP_LIFE, ZAP_NEAR, ZAP_SELF_BITE, ZAP_STAGE_SECONDS,
    ZAP_USE, ZAP_USE_TICKS, ZAP_WRECK, ZAP_WRECK_TICKS, ZapGauge, ZapWreck, zap_chain,
    zap_chain_damage, zap_live, zap_reach, zap_rise, zap_wear,
};
#[path = "goose.rs"]
mod goose;
pub use goose::{
    BROOD_TICKS, Brood, CHICK_AIM, CHICK_BITE, CHICK_EVERY, CHICK_EYE, CHICK_LIFE_TICKS,
    CHICK_REACH, CHICK_REACH_TRAIL, CHICK_SCATTER_TICKS, ChickLaser, ChickView, EggView,
    GOOSE_DROP_FROM, GOOSE_DROP_HEIGHT, GOOSE_DROP_SPAN, GOOSE_EGGS, GOOSE_FALL_TICKS,
    GOOSE_HATCH_TICKS, GOOSE_LAY_EVERY, GOOSE_REACH, GOOSE_TRAIL_MAX, GoldenEggView, Trail,
};
#[path = "mischief.rs"]
mod mischief;
pub use furthest::{
    FURLONG_CLOCK_TICKS, FURLONG_SHARE, FURTHEST_VERSION, RunView, TROT_SPEED, distance_target,
};
pub use joust::{
    CHARGE_DOWN_TICKS, CHARGE_FULL_TICKS, COUCH_TICKS, COUCHED_TURN_VERSION, JOUST_KILL_SPEED,
    JOUST_MARGIN, JOUST_REACH, JOUST_SPEED, JOUST_VERSION,
};
use mischief::beside;
pub use mischief::{
    HONK, HONK_RANGE, HONK_SHOWN_TICKS, MISCHIEF_VERSION, STRANDED_BESIDE_VERSION, STRANDED_TICKS,
};
#[path = "remount.rs"]
mod remount;
#[path = "return_route.rs"]
mod return_route;
#[path = "rider_contact.rs"]
mod rider_contact;
#[path = "weapons.rs"]
mod weapons;
pub use cake::{
    CAKE_IMMUNITY_TICKS, CAKE_PACING_VERSION, CAKE_RESET_TICKS, CAKE_SPEED_CAP, CAKE_TARGET_POINTS,
    CAKE_TARGET_TICKS, CAKE_TOUCH, CAKE_VERSION, CakeEvent, CakeEventKind, CakeView,
    cake_reset_ticks, cake_spawns, cake_target_points, cake_target_ticks,
};
pub use weapons::{PECK_DAMAGE, shot_damage};
/// Current wire protocol and deterministic match rules. New recordings
/// carry this value. Old recordings use the rules in their own header.
pub const VERSION: u8 = 73;
/// Rules v73: a jockey back in the saddle leaves at no more than
/// [`REMOUNT_PACE_CAP`] ([`remount_speed`]). Catching a bird at its full run sent the jockey off
/// at up to 42 m/s, and a guest whose forecast caught it a tick apart from
/// the host's was corrected by metres.
pub const REMOUNT_PACE_VERSION: u8 = 73;
/// Rules v73: a rider's own movement meets each hull with a flat top bevel
/// as well as its faces. Without it the back face of a slope pushed out by
/// the rider's shape stood as a wall some 0.3 m tall where the slope met a
/// flat deck, and a rider landing there could be pinned for good.
pub const HULL_BEVEL_VERSION: u8 = 73;
/// From v73 the most a remount carries on of the bird's speed. A trot
/// (10 m/s) cost the newcomer's Ride ramp its first step on the design
/// probe's wide seeds; 20 m/s keeps the ramp, and a guest whose forecast
/// catches the bird a tick apart from the host strays under 4 m.
pub const REMOUNT_PACE_CAP: f32 = 20.;
/// The most a remount carries on of the bird's speed under rules `schema`.
pub fn remount_speed(schema: u8) -> f32 {
    if schema >= REMOUNT_PACE_VERSION {
        REMOUNT_PACE_CAP
    } else {
        MAX_RIDE_SPEED
    }
}
/// Rules v71, the one gate for both of its changes: the Zap Cannon chains
/// from rider to mounted rider, heats while held and wears with use until it
/// explodes or sputters out (see `zap`), and the Golden Goose drops once a
/// match.
pub const GOOSE_VERSION: u8 = 71;
/// Rules v72, the Golden Goose put right: a chick's laser is stopped by
/// whatever stops a rider's shot (walls and cover, what moves, a standing
/// sign), and the eggs fall where the bird really ran while it laid, not
/// along the line it was running when it began (see `goose`).
pub const GOOSE_TRAIL_VERSION: u8 = 72;
/// Rules v70, the brawler: the Bag of Seed has the bird blast mouthfuls of
/// instant pellets for close scraps ([`crate::SEED_PELLETS`]), and a bot fires
/// only at what lies ahead of where it is going, after a moment to react
/// (see `brains::fire_cone`).
pub const BRAWL_VERSION: u8 = 70;
/// Rules v69: Laser Eyes are one steady beam from a trot, its strength rising
/// with speed to [`FULL_BEAM_SPEED`], and a charging rider turns sharply into
/// a banking.
pub const BEAM_VERSION: u8 = 69;
/// Rules v68, the weapons redesign: a rider knocked off their bird loses every
/// weapon and gadget, the slingshot can always be picked and stands in for a
/// laser too slow to fire, and a gadget already held stacks its uses.
pub const WEAPONS_VERSION: u8 = 68;
/// Additional Coop bank drops for standard Club and Pro bot matches.
pub const COOP_BANK_VERSION: u8 = 67;
/// Per-skill remount delays, Rookie reactions and the longer mixed-field target.
pub const REACTION_VERSION: u8 = 66;
pub const COOP_XL_VERSION: u8 = 65;
pub const CRATE_WEAPONS_VERSION: u8 = 64;
pub const INVENTORY_VERSION: u8 = 63;
/// The first rules version that accepts the mounted Arena control flag.
pub const ARENA_CONTROL_VERSION: u8 = 62;
/// Club bots' Egg Launcher decisions under speed kills affect recorded matches.
const CLUB_EGG_VERSION: u8 = 61;
/// Rules v58: the joust as a house rule under kills ([`Twists::JOUST`]), a
/// slipstream that reaches the redline under Breakaway
/// ([`crate::SLIPSTREAM_TOP`]), and a speed-kills target sized by the bots'
/// level as well as the field ([`score_target_at`]).
pub const ROUND_11_VERSION: u8 = 58;
/// Rules v59 (round 12): under Breakaway a wall is a glance, not a dead
/// stop, and a rider starts and comes back down the longest straight.
pub const GLANCE_VERSION: u8 = 59;
/// Rules v60 (round 13): on The Coop a mounted Breakaway bird glances off
/// the oval's outer lip instead of riding over it into the service lane, a
/// glance from a trot or faster keeps a trot, and a spring throws a mounted
/// bird onto the racing line, running along the oval. The snapshot also
/// says whether the rider rides a wake ([`Snapshot::drafting`]), and bots
/// lower the beak earlier, so a joust is called by the lowered beak itself.
pub const ARENA_VERSION: u8 = 60;
/// The same version, by the name the signal changes use.
pub const ROUND_13_VERSION: u8 = ARENA_VERSION;
/// Whether the standard rules include the joust ([`Twists::JOUST`]). On,
/// because with it eight Club bots lower the beak about 14 times a minute,
/// jousts make about 15% of kills and Laser Eyes under 60% of scoring hits,
/// with matches still five to eight minutes long (the design probe checks
/// all of it). Whether it belongs in the standard is the owner's call: this
/// one switch takes it out, and the probe then checks the standard without.
pub const STANDARD_JOUST: bool = true;
/// From rules v57 Breakaway stands without Nobody dies: the standard mode,
/// "speed kills". Riders are killed, not only thrown, and under Breakaway a
/// faster rider hits harder with every weapon, as under Nobody dies.
pub const SPEED_KILLS_VERSION: u8 = 57;
/// The first rules version where, under Nobody dies, a faster rider hits
/// harder with every weapon: see [`hit_scale`].
pub const SPEED_HITS_VERSION: u8 = 47;
/// The first rules version with [`Twists`]: experimental rules chosen per
/// match, stored in the recording header and sent in every snapshot.
pub const TWISTS_VERSION: u8 = 44;
/// Experimental rules a match can switch on, from [`TWISTS_VERSION`]. A bit
/// set, so later twists never change the recorded layout.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Twists(pub u16);
impl Twists {
    /// Nobody dies: losing your grip throws you off your bird and scores a
    /// knock-off for whoever did it. A rider on foot can't be hit or attack,
    /// flies further the faster they were riding, and runs back to the bird.
    pub const NOBODY_DIES: u16 = 1;
    /// Any saddle (from v45, with Nobody dies): a rider on foot can take any
    /// loose bird, not only their own.
    pub const ANY_SADDLE: u16 = 2;
    /// Furthest run (from v46, with Nobody dies, free-for-all): the score is
    /// metres ridden, plus half the run of every rider you knock off.
    pub const FURTHEST_RUN: u16 = 4;
    /// Bunting (from v49, with Nobody dies): pads hand out a kit that strings
    /// a line across the lane ahead, throwing riders who meet it.
    pub const BUNTING: u16 = 8;
    /// Breakaway (from v52, with Nobody dies; from v57 on its own): split
    /// steering, Laser Eyes that run on speed, the EMP on crowds and
    /// airdropped gadgets.
    pub const BREAKAWAY: u16 = 16;
    /// The joust without Nobody dies (from v58): a lowered beak kills
    /// whoever it reaches. Under Nobody dies the joust is always on.
    pub const JOUST: u16 = 32;
    /// The standard rules, "speed kills": Breakaway with kills (v57), and
    /// from v58 the joust ([`STANDARD_JOUST`]). Every other bit is an
    /// experiment, and switching the joust off is a house rule.
    pub const STANDARD: Self = Self(if STANDARD_JOUST {
        Self::BREAKAWAY | Self::JOUST
    } else {
        Self::BREAKAWAY
    });
    /// The standard rules of v57, before the joust: an older profile on
    /// these is on the standard.
    pub const STANDARD_57: Self = Self(Self::BREAKAWAY);
    /// Every bit this build understands.
    pub const KNOWN: u16 = Self::NOBODY_DIES
        | Self::ANY_SADDLE
        | Self::FURTHEST_RUN
        | Self::BUNTING
        | Self::BREAKAWAY
        | Self::JOUST;
    /// The bits a recording of rules version `schema` may carry.
    pub fn known_at(schema: u8) -> u16 {
        if schema >= ROUND_11_VERSION {
            Self::KNOWN
        } else if schema >= BREAKAWAY_VERSION {
            Self::KNOWN & !Self::JOUST
        } else if schema >= BUNTING_VERSION {
            Self::KNOWN & !Self::BREAKAWAY
        } else if schema >= FURTHEST_VERSION {
            Self::NOBODY_DIES | Self::ANY_SADDLE | Self::FURTHEST_RUN
        } else if schema >= MISCHIEF_VERSION {
            Self::NOBODY_DIES | Self::ANY_SADDLE
        } else {
            Self::NOBODY_DIES
        }
    }
    pub fn nobody_dies(self) -> bool {
        self.0 & Self::NOBODY_DIES != 0
    }
    /// Any saddle takes effect only under Nobody dies.
    pub fn any_saddle(self) -> bool {
        self.nobody_dies() && self.0 & Self::ANY_SADDLE != 0
    }
    /// Furthest run takes effect only under Nobody dies.
    pub fn furthest_run(self) -> bool {
        self.nobody_dies() && self.0 & Self::FURTHEST_RUN != 0
    }
    /// Bunting takes effect only under Nobody dies.
    pub fn bunting(self) -> bool {
        self.nobody_dies() && self.0 & Self::BUNTING != 0 && !self.breakaway()
    }
    /// Breakaway replaces Bunting. Before v57 it took effect only under
    /// Nobody dies, and no build set it without; the game checks the
    /// version too.
    pub fn breakaway(self) -> bool {
        self.0 & Self::BREAKAWAY != 0
    }
    /// The joust bit, [`Twists::JOUST`]. Whether the joust is on also
    /// depends on the rules version: see `Game::joust_on`.
    pub fn joust(self) -> bool {
        self.0 & Self::JOUST != 0
    }
    /// Whether the joust is on under these rules at rules `version`: always
    /// under Nobody dies (v48), and from v58 with [`Twists::JOUST`]. Not in
    /// practice; the game checks that too.
    pub fn joust_at(self, version: u8) -> bool {
        version >= JOUST_VERSION
            && (self.nobody_dies() || (version >= ROUND_11_VERSION && self.joust()))
    }
    /// Under kills, a joust at a gallop kills (v58); under Nobody dies it
    /// throws.
    pub fn joust_kills(self, version: u8) -> bool {
        self.joust_at(version) && !self.nobody_dies()
    }
    /// The standard mode: Breakaway with kills.
    pub fn speed_kills(self) -> bool {
        self.breakaway() && !self.nobody_dies()
    }
    /// Whether these are the standard rules with no experiment on.
    pub fn standard(self) -> bool {
        self == Self::STANDARD
    }
    pub fn with(self, bit: u16, on: bool) -> Self {
        Self(if on { self.0 | bit } else { self.0 & !bit })
    }
}
/// Seconds on foot under [`Twists::NOBODY_DIES`] before the bird sprints to
/// its rider whatever happens.
pub const RUN_BACK_CAP_TICKS: u16 = 7 * HZ as u16;
/// The first rules version with a fair opening: everyone starts shielded for
/// [`SPAWN_SHIELD_TICKS`], grid slots face around the arena rather than at its
/// centre, The Coop's grid bots start on the far straight, and Team Frag teams
/// start on opposite halves.
pub const OPENING_VERSION: u8 = 43;
/// The first rules version with a match mode and teams.
pub const TEAMS_VERSION: u8 = 38;
/// The first rules version that respawns a rider in the saddle at full
/// health, shielded for [`SPAWN_SHIELD_TICKS`], with the v39 weapon balance.
pub const SADDLE_RESPAWN_VERSION: u8 = 39;
/// Spawn protection from v39: two seconds, ended early by firing or pecking.
pub const SPAWN_SHIELD_TICKS: u32 = 2 * HZ;
pub const WAITING_FOR_RIVAL: u32 = u32::MAX;
/// Frags that won a free-for-all before v42, whatever the field.
pub const FRAG_LIMIT: i16 = 25;
/// The first rules version whose free-for-all target follows the field size.
pub const FRAG_TARGET_VERSION: u8 = 42;
/// Frags that win a free-for-all of rules `version` for `riders` riders.
///
/// From v42 a small field plays to a lower target: 7 for a duel, 10 for
/// three, then about 3 more per rider, reaching 25 at eight. At 25 for every
/// field, 17 of 18 headless matches with two to four riders ran the full ten
/// minutes.
pub fn frag_target(version: u8, riders: usize) -> i16 {
    if version < FRAG_TARGET_VERSION {
        return FRAG_LIMIT;
    }
    match riders {
        0..=2 => 7,
        3 => 10,
        4 => 13,
        5 => 17,
        6 => 20,
        7 => 23,
        _ => FRAG_LIMIT,
    }
}
/// Under [`Twists::NOBODY_DIES`] every knock-off scores, and riders are
/// thrown about three times as often as they were killed under the classic
/// rules, so the targets are three times the frag targets. Eight Club bots
/// then finish in five to seven minutes.
/// Knock-offs come about 1.4 times as often as frags, so the target is
/// 11/4 of the frag target: a match runs about as long as a classic one.
pub const KNOCK_OFF_SCALE: (i16, i16) = (11, 4);
/// Points that win a free-for-all: frags, or knock-offs under Nobody dies.
/// Under Furthest run (from v46), metres: [`distance_target`].
pub fn score_target(version: u8, twists: Twists, riders: usize) -> i16 {
    score_target_at(version, twists, riders, None)
}
/// Speed kills (from v58): a match whose bots are Rookies plays to this
/// share of the frag target. Eight Rookies score about two thirds as often
/// as eight Club bots, and at the full target most of their matches ran the
/// ten-minute clock.
pub const ROOKIE_TARGET_SCALE: (i16, i16) = (5, 8);
/// The level [`Game::bot_level`] reports for a [`MIXED_FIELD`].
pub const MIXED_LEVEL: u8 = 3;
/// With slower Rookie remounts a mixed field scores faster. Keep the earlier
/// two-thirds target for existing recordings.
pub const MIXED_TARGET_SCALE: (i16, i16) = (7, 8);
/// From v70 bots fire only ahead of them and score about half as often, so
/// under speed kills a field with bots plays to this share of the frag
/// target, by level (Rookie, Club, Pro, [`MIXED_LEVEL`]), and to no fewer
/// than five. At the full target nearly every Club and Rookie match ran the
/// ten-minute clock. Eight riders play to 6, 11, 18 and 10.
pub const BRAWL_TARGET_SCALE: [(i16, i16); 4] = [(1, 4), (4, 9), (3, 4), (5, 12)];
/// [`score_target`] for a match with bots of level `bots` (0 Rookie, 1 Club,
/// 2 Pro, [`MIXED_LEVEL`] a mixed field), or `None` without bots. From v58
/// under speed kills, Rookie bots play to a smaller target:
/// [`ROOKIE_TARGET_SCALE`], and a mixed field to [`MIXED_TARGET_SCALE`].
/// From v70 every bot field does: [`BRAWL_TARGET_SCALE`].
pub fn score_target_at(version: u8, twists: Twists, riders: usize, bots: Option<u8>) -> i16 {
    let frags = frag_target(version, riders);
    if version >= BRAWL_VERSION
        && twists.speed_kills()
        && let Some(&(num, den)) = bots.and_then(|level| BRAWL_TARGET_SCALE.get(usize::from(level)))
    {
        return (frags * num / den).max(frags.min(5));
    }
    if version >= ROUND_11_VERSION && twists.speed_kills() {
        let scale = match bots {
            Some(0) => Some(ROOKIE_TARGET_SCALE),
            Some(MIXED_LEVEL) if version < REACTION_VERSION => Some((2, 3)),
            Some(MIXED_LEVEL) => Some(MIXED_TARGET_SCALE),
            _ => None,
        };
        if let Some((num, den)) = scale {
            return (frags * num / den).max(frags.min(5));
        }
    }
    if version >= FURTHEST_VERSION && twists.furthest_run() {
        distance_target(riders)
    } else if twists.nobody_dies() {
        frags * KNOCK_OFF_SCALE.0 / KNOCK_OFF_SCALE.1
    } else {
        frags
    }
}
/// Points that win a team match: frags, or knock-offs under Nobody dies.
pub fn team_score_target(twists: Twists, riders: usize) -> i16 {
    let frags = team_frag_target(riders);
    if twists.nobody_dies() {
        frags * KNOCK_OFF_SCALE.0 / KNOCK_OFF_SCALE.1
    } else {
        frags
    }
}
pub const MATCH_TICKS: u32 = 60 * 600;
pub const MAX_REWIND_TICKS: u32 = 15;
pub const GATE_RADIUS_SQUARED: f32 = 18.;
pub const PRACTICE_TARGETS: u8 = 3;
pub const GATES: [(f32, f32, &str); 7] = [
    (-3., -26., "HOP LANE"),
    (-15., -39., "AIR STRAFE"),
    (-25., -14., "SURF BANK"),
    (-17., -1., "STRIDE JUMP"),
    (0., 0., "FLAP"),
    (13., 13., "EGG JUMP"),
    (3., 38., "BELLY SLIDE"),
];
pub fn encode<T: Serialize>(value: &T) -> Vec<u8> {
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .serialize(value)
        .expect("serializable game state")
}
pub fn decode<T: DeserializeOwned>(bytes: &[u8], limit: u64) -> Option<T> {
    if bytes.len() as u64 > limit {
        return None;
    }
    bincode::DefaultOptions::new()
        .with_fixint_encoding()
        .with_limit(limit)
        .reject_trailing_bytes()
        .deserialize(bytes)
        .ok()
}
/// How frags decide a match.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    /// Every rider for themselves: first to [`FRAG_LIMIT`].
    #[default]
    FreeForAll,
    /// Team Frag: Mint against Copper, first team to [`team_frag_target`].
    Teams,
    /// King of the Cake (v40): every rider for themselves, first to hold the
    /// cake for [`CAKE_TARGET_POINTS`] seconds.
    Cake,
}
/// A side in a Team Frag match.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Team {
    Mint,
    Copper,
}
impl Team {
    pub const BOTH: [Self; 2] = [Self::Mint, Self::Copper];
    /// The wire byte: 0 is no team (free-for-all).
    pub fn byte(team: Option<Self>) -> u8 {
        match team {
            None => 0,
            Some(Self::Mint) => 1,
            Some(Self::Copper) => 2,
        }
    }
    pub fn from_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Mint),
            2 => Some(Self::Copper),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Mint => "Mint",
            Self::Copper => "Copper",
        }
    }
    pub fn rival(self) -> Self {
        match self {
            Self::Mint => Self::Copper,
            Self::Copper => Self::Mint,
        }
    }
}
/// Team frags that win a Team Frag match for a field of `riders`: 50, or
/// six per rider on the larger team for a small field, never below 20.
pub fn team_frag_target(riders: usize) -> i16 {
    let per_team = riders.div_ceil(2) as i16;
    (6 * per_team).clamp(20, 50)
}
/// Team totals from a standings list, as (Mint, Copper).
pub fn team_totals(scores: impl IntoIterator<Item = ScoreEntry>) -> (i32, i32) {
    scores
        .into_iter()
        .fold((0, 0), |(mint, copper), entry| match entry.team() {
            Some(Team::Mint) => (mint + i32::from(entry.frags), copper),
            Some(Team::Copper) => (mint, copper + i32::from(entry.frags)),
            None => (mint, copper),
        })
}
/// [`Rules::difficulty`] on an arena: a field of Rookies and Club bots in
/// turn, Rookie first. Players meet it between three Rookies and seven
/// Club bots. Earlier builds read any value above 2 as Pro, and none ever
/// sent one, so no recording changes.
pub const MIXED_FIELD: u8 = 3;
/// The Ride ramp, bottom to top, as (bots, [`Rules::difficulty`]): three
/// Rookies, then fields with more Club bots a rung at a time, then seven
/// Club bots. `PROBE=ramp` checks that a newcomer who never fires dies at
/// most half a time a minute more on each rung, and that every rung's
/// matches end on target in four to eight minutes.
///
/// Each mixed rung adds exactly one Club rival. Two Rookies stay in the
/// field through the first two promotions, before a third joins the six.
pub const RIDE_RAMP: [(u8, u8); 7] = [
    (3, 0),
    (3, MIXED_FIELD),
    (4, MIXED_FIELD),
    (6, MIXED_FIELD),
    (6, MIXED_HEAVY),
    (7, MIXED_HEAVY),
    (7, 1),
];
/// [`Rules::difficulty`] on an arena: Basic training's cooperative Rookie.
/// It trots round, shoots now and then, never shoots a rider on foot, and
/// never pecks, jousts or grabs a gadget, so a newcomer can try each move
/// on it.
pub const TRAINER: u8 = 4;
/// [`Rules::difficulty`] on an arena: a Club-heavy mixed field, two Club
/// bots to every Rookie (Club, Club, Rookie in turn). It plays to the Club
/// target. The ramp's upper rungs use it: under v60 Club bots are deadlier
/// and a half-and-half field stayed flat (1.48-1.66 deaths a minute for
/// four to six bots) below seven Club bots' 2.52.
pub const MIXED_HEAVY: u8 = 5;
/// A bot's intent as Breakaway riding: steering by the bird, and a hop only
/// over what's ahead, since a gallop builds on the ground.
fn bot_ride(map: ArenaId, r: &Rider, input: Input, schema: u8) -> Input {
    let mut input = bot_breakaway_input(r, input);
    // On ice or oil a bot holds its line (v69): steering within 20 degrees
    // of it, no side input, so it never comes off crossed up.
    let line = r.vel.with_y(0.);
    if r.kit.foot_ticks == 0
        && line.length() > 8.
        && crate::Surface::under(map, r.pos, schema) == crate::Surface::Slick
    {
        let along = libm::atan2f(line.x, line.z);
        let want = f32::from(input.yaw) / 10430.378;
        let mut off = (want - along) % std::f32::consts::TAU;
        if off > std::f32::consts::PI {
            off -= std::f32::consts::TAU;
        } else if off < -std::f32::consts::PI {
            off += std::f32::consts::TAU;
        }
        let held = along + off.clamp(-0.35, 0.35);
        input.yaw = (held * 10430.378) as i32 as i16;
        input.side = 0;
    }
    if r.kit.foot_ticks == 0 && input.buttons & JUMP != 0 {
        let ahead = r.vel.with_y(0.).normalize_or_zero() * (2. + r.speed() * 0.25);
        let blocked = map
            .trace(r.pos + Vec3::Y * 0.3, ahead, RADIUS, 1.)
            .is_some();
        if !blocked {
            input.buttons &= !JUMP;
        }
    }
    input
}
/// The level a field's target is sized for (see [`score_target_at`]):
/// 0 Rookie, 1 Club, 2 Pro, or [`MIXED_LEVEL`]. The trainer plays to the
/// Rookie target.
pub fn field_level(map: ArenaId, difficulty: u8) -> u8 {
    match difficulty {
        TRAINER if !gallery::is_course(map) => 0,
        MIXED_FIELD if !gallery::is_course(map) => MIXED_LEVEL,
        MIXED_HEAVY if !gallery::is_course(map) => 1,
        d => d.min(2),
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rules {
    pub map: ArenaId,
    pub difficulty: u8,
    pub practice: bool,
    pub bots: u8,
    pub seats: u8,
    /// Carried on the wire and in recordings from v38.
    pub mode: Mode,
    /// Recorded from v44.
    pub twists: Twists,
}
impl Default for Rules {
    fn default() -> Self {
        Self {
            map: ArenaId::Coop,
            difficulty: 1,
            practice: false,
            bots: 0,
            seats: 16,
            mode: Mode::FreeForAll,
            twists: Twists::default(),
        }
    }
}
/// The v38–43 recording header layout, before [`Twists`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rules43 {
    pub map: ArenaId,
    pub difficulty: u8,
    pub practice: bool,
    pub bots: u8,
    pub seats: u8,
    pub mode: Mode,
}
impl From<Rules43> for Rules {
    fn from(r: Rules43) -> Self {
        Self {
            map: r.map,
            difficulty: r.difficulty,
            practice: r.practice,
            bots: r.bots,
            seats: r.seats,
            mode: r.mode,
            twists: Twists::default(),
        }
    }
}
/// The v8–37 rules layout: recording headers before v38 and every checkpoint.
/// The mode is stored beside it in the checkpoint, so older hashes are unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LegacyRules {
    pub map: ArenaId,
    pub difficulty: u8,
    pub practice: bool,
    pub bots: u8,
    pub seats: u8,
}
impl From<LegacyRules> for Rules {
    fn from(r: LegacyRules) -> Self {
        Self {
            map: r.map,
            difficulty: r.difficulty,
            practice: r.practice,
            bots: r.bots,
            seats: r.seats,
            mode: Mode::FreeForAll,
            twists: Twists::default(),
        }
    }
}
impl From<Rules> for LegacyRules {
    fn from(r: Rules) -> Self {
        Self {
            map: r.map,
            difficulty: r.difficulty,
            practice: r.practice,
            bots: r.bots,
            seats: r.seats,
        }
    }
}
mod legacy_rules {
    use super::*;
    pub fn serialize<S: serde::Serializer>(rules: &Rules, s: S) -> Result<S::Ok, S::Error> {
        LegacyRules::from(*rules).serialize(s)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Rules, D::Error> {
        LegacyRules::deserialize(d).map(Rules::from)
    }
}
impl Rules {
    pub fn target_practice() -> Self {
        Self {
            practice: true,
            bots: PRACTICE_TARGETS,
            seats: PRACTICE_TARGETS + 1,
            ..Self::default()
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Inputs {
    pub version: u8,
    pub received: u32,
    pub frames: [Input; 4],
}
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug)]
pub struct Trial {
    pub gate: u8,
    pub start: u32,
    pub best: u32,
    pub splits: Option<[u32; 7]>,
    pub approach: u8,
}
impl Trial {
    /// The route aids are optional. A rider who takes a faster line still earns the gate.
    pub fn waypoint(self, pos: Vec3) -> Option<(Vec3, &'static str)> {
        match (self.gate, self.approach) {
            (2, 0) if pos.y < 4. => Some((Vec3::new(-30.8, 0., -49.4), "RAMP ENTRY")),
            (2, 0 | 1) if pos.y < 9.1 => Some((Vec3::new(-30.8, 9.95, -15.), "HIGH RIM")),
            (4, 0) if pos.y < 2.7 => Some((Vec3::new(-19.8, 0., 0.), "BRIDGE RUN-UP")),
            _ => None,
        }
    }
    fn guide(&mut self, pos: Vec3) {
        if let Some((at, _)) = self.waypoint(pos)
            && pos.with_y(0.).distance_squared(at.with_y(0.)) < 3.0f32.powi(2)
        {
            self.approach = if self.gate == 2 && at.y > 1. {
                2
            } else {
                self.approach + 1
            };
        }
    }
    fn pass(&mut self, tick: u32) {
        let elapsed = tick - self.start;
        self.splits.get_or_insert([0; 7])[usize::from(self.gate)] = elapsed;
        self.gate += 1;
        self.approach = 0;
        if usize::from(self.gate) == GATES.len() {
            self.best = if self.best == 0 {
                elapsed
            } else {
                self.best.min(elapsed)
            };
            self.gate = 0;
            self.start = 0;
        }
    }
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct Remote {
    pub livery: u64,
    pub mounted: bool,
    pub weapon: Weapon,
    pub held: Weapon,
    pub hurt_age: u8,
    pub hurt_side: i8,
    pub pitch: i16,
    pub charge: u8,
    pub id: u64,
    pub xyz: [i16; 3],
    pub yaw: i16,
    pub speed: u8,
    pub hp: u8,
    pub score: i16,
    /// The rider's run in whole metres under Furthest run (v46), else 0.
    pub run: u16,
    pub motion: RideMotion,
    pub last_shot: u32,
    pub end: [i16; 3],
    /// The bird's line of travel, in yaw units: under Breakaway (v52) the
    /// bird faces where it runs while the rider aims anywhere.
    pub heading: i16,
}
impl Remote {
    pub fn from_rider(id: u64, r: Rider, tick: u32) -> Self {
        Self {
            mounted: r.kit.foot_ticks == 0,
            livery: r.livery,
            weapon: r.kit.last_weapon,
            held: r.kit.handheld(),
            hurt_age: if r.hurt_tick == 0 {
                u8::MAX
            } else {
                tick.saturating_sub(r.hurt_tick).min(255) as u8
            },
            hurt_side: r.hurt_side,
            pitch: r.pitch,
            charge: r.kit.charge,
            id,
            xyz: pack(r.pos),
            yaw: r.yaw,
            speed: (r.speed() * 7.) as u8,
            hp: r.hp.max(0) as u8,
            score: r.score,
            run: 0,
            motion: r.motion(),
            last_shot: r.shot,
            end: pack(r.beam),
            heading: if r.speed() > crate::movement::STEER_FROM {
                (libm::atan2f(r.vel.x, r.vel.z) * 10430.378) as i32 as i16
            } else {
                r.yaw
            },
        }
    }
    fn hit_body(&self) -> HitBody {
        HitBody {
            id: self.id,
            pos: self.position(),
            height: hit_height(self.motion.crouched(), self.mounted),
        }
    }
    /// Rules v70: this rider's Bag of Seed at `tick`, if it is in hand. A
    /// new [`Self::last_shot`] while it is in hand is a blast: kick the
    /// bird's head back.
    pub fn seed_mouth(&self, version: u8, tick: u32) -> Option<crate::SeedMouth> {
        (Balance::at(version).seed_brawl() && self.held == Weapon::Seed)
            .then(|| crate::SeedMouth::unpack(self.charge, self.last_shot, tick))
    }
    pub fn sight_intersection(self, eye: Vec3, direction: Vec3) -> Option<f32> {
        ray_capsule(eye, direction, &self.hit_body())
    }
    pub fn position(self) -> Vec3 {
        unpack(self.xyz)
    }
    /// A moving jockey may still be flying off the saddle. Heading carries
    /// velocity above STEER_FROM even when the rider leaves no slipstream.
    pub(crate) fn travel(&self) -> Option<(Vec3, f32)> {
        let speed = f32::from(self.speed) / 7.;
        if self.hp == 0 || speed <= crate::movement::STEER_FROM {
            return None;
        }
        let a = f32::from(self.heading) / 10430.378;
        Some((Vec3::new(libm::sinf(a), 0., libm::cosf(a)), speed))
    }
}
pub fn pack(p: Vec3) -> [i16; 3] {
    p.to_array().map(|x| (x * 128.) as i16)
}
pub fn unpack(v: [i16; 3]) -> Vec3 {
    Vec3::from_array(v.map(|x| x as f32 / 128.))
}
/// Ticks of spawn protection left for a rider under the v39 rules: from a
/// respawn until [`SPAWN_SHIELD_TICKS`] pass or the rider fires or pecks.
/// The caller checks the rules version and practice. A rider's first grid
/// start (spawn tick 0) is not a respawn.
pub fn spawn_shield_left(r: &Rider, tick: u32) -> u32 {
    if r.hp <= 0 || r.dead > 0 || r.spawn_tick == 0 || r.shot >= r.spawn_tick {
        return 0;
    }
    (r.spawn_tick + SPAWN_SHIELD_TICKS).saturating_sub(tick)
}
/// Protection left for a rider under rules `schema`: a v39 respawn shield, or
/// from v43 the opening shield every rider has from green until two seconds
/// pass or they fire or peck.
pub fn shield_left(r: &Rider, tick: u32, schema: u8) -> u32 {
    let respawn = spawn_shield_left(r, tick);
    if respawn > 0
        || schema < OPENING_VERSION
        || r.spawn_tick != 0
        || r.hp <= 0
        || r.dead > 0
        || r.shot != 0
    {
        return respawn;
    }
    SPAWN_SHIELD_TICKS.saturating_sub(tick)
}
#[derive(Clone, Copy, Serialize, Deserialize, Debug)]
pub struct ScoreEntry {
    pub id: u64,
    pub frags: i16,
    pub rider: u8,
    /// [`Team::byte`]: 0 in free-for-all.
    pub team: u8,
}
impl ScoreEntry {
    pub fn team(&self) -> Option<Team> {
        Team::from_byte(self.team)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Standings {
    pub version: u8,
    pub first: bool,
    pub started: u32,
    pub outcome: Option<u64>,
    pub scores: Vec<ScoreEntry>,
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FragAward {
    pub tick: u32,
    pub points: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CombatMoment {
    pub frags: u8,
    pub knocked_out: bool,
}

// Old recordings still generate presentation events during replay. Only v32
// and later include the award in the deterministic checkpoint bytes.
#[derive(Clone, Default, Serialize, Deserialize)]
struct FragHistory {
    latest: FragAward,
    #[serde(skip)]
    legacy: bool,
}
impl FragHistory {
    fn legacy(&self) -> bool {
        self.legacy
    }
    fn award(&mut self, tick: u32) {
        if self.latest.tick == tick {
            self.latest.points = self.latest.points.saturating_add(1);
        } else {
            self.latest = FragAward { tick, points: 1 };
        }
    }
}

/// Where a rider out of sight is, for the map and nothing else.
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq, Eq)]
pub struct Spot {
    pub id: u64,
    /// East and south, packed as [`pack`] does.
    pub xz: [i16; 2],
}
#[derive(Clone, Serialize, Deserialize, Debug)]
pub struct Snapshot {
    pub arena: ArenaView,
    pub version: u8,
    pub tick: u32,
    pub id: u64,
    pub own: Rider,
    pub last_unseat: u32,
    pub last_frag: FragAward,
    pub eliminated_by: Option<u64>,
    pub confirmed_peck: bool,
    pub others: Vec<Remote>,
    pub trial: Trial,
    pub outcome: Option<u64>,
    pub practice: bool,
    /// The match's experimental rules, from v44.
    pub twists: Twists,
    /// This rider honked or whistled just now (v45).
    pub honked: bool,
    /// This rider has the beak down for a joust (v48).
    pub couched: bool,
    /// Bunting (v49): 0 without a kit, 1 carrying one.
    pub bunting: u8,
    /// Furthest run (v46): this rider's run, the crown and the final furlong.
    pub furthest: Option<RunView>,
    /// Breakaway (v52): this rider's gadget, laser and hook.
    pub breakaway: Option<BreakawayView>,
    /// The bots' level (0 Rookie, 1 Club, 2 Pro) if the match has bots:
    /// from v58 it sizes the speed-kills target ([`score_target_at`]).
    pub bot_level: Option<u8>,
    /// From v60: the rider is in a rival's wake as the next tick begins, by
    /// the rules' own test over every rider, carried or not.
    pub drafting: bool,
    /// From v68: the living riders `others` leaves out, behind a wall or
    /// trimmed to fit, so the map can still place them.
    pub spotted: Vec<Spot>,
    /// Teammates of this rider in Team Frag. Not sent: an in-process frame
    /// fills it from the game and a client fills it from the standings.
    #[serde(skip)]
    pub allies: Vec<u64>,
    /// The cake in King of the Cake. Not sent: an in-process frame fills it
    /// from the game. LAN matches don't offer the mode.
    #[serde(skip)]
    pub cake: Option<CakeView>,
    /// The Gallery's course. Not sent: an in-process frame fills it from
    /// the game, as for the cake.
    #[serde(skip)]
    pub gallery: Option<GalleryView>,
}
impl Snapshot {
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let s: Self = decode(bytes, 1024)?;
        (s.version == VERSION
            && s.last_unseat <= s.tick
            && s.last_frag.tick <= s.tick
            && (s.last_frag.tick == 0) == (s.last_frag.points == 0)
            && s.others.len() <= 32
            // Every seat of the largest room, less the riders sent in full.
            && s.spotted.len() <= 64
            && s.own.pos.is_finite()
            && s.own.vel.is_finite()
            && s.own.beam.is_finite()
            && s.own.heat.is_finite()
            && (s.trial.gate as usize) < GATES.len())
        .then_some(s)
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Seat {
    mind: brains::Mind,
    used: bool,
    mount_target: u32,
    r: Rider,
    bot: bool,
    life: u32,
    last: Input,
    pending: BTreeMap<u32, Input>,
    due: u32,
    sent: u32,
    seen: u32,
    trial: Trial,
    // Replaying v8–24 must reproduce the original seat bytes in the state hash.
    #[serde(skip_serializing_if = "Option::is_none")]
    last_unseat: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_peck_hit: Option<u32>,
    // A qualifying takeoff for the current gate lasts until touchdown.
    #[serde(skip_serializing_if = "Option::is_none")]
    gate_jump: Option<bool>,
    #[serde(skip_serializing_if = "FragHistory::legacy")]
    frags: FragHistory,
    // Older recordings omit the race number from their checkpoint bytes.
    #[serde(skip_serializing_if = "Option::is_none")]
    eliminator: Option<u64>,
    // From v38: the [`Team::byte`] of this seat, 0 in free-for-all.
    #[serde(skip_serializing_if = "Option::is_none")]
    team: Option<u8>,
    // From v40 in every mode: held cake ticks and a bot's look at the carrier.
    #[serde(skip_serializing_if = "Option::is_none")]
    cake: Option<cake::SeatCake>,
    // From v45 in every mode: honk, whistle and dive state.
    #[serde(skip_serializing_if = "Option::is_none")]
    mischief: Option<mischief::Mischief>,
    // From v46 in every mode: metres ridden for Furthest run.
    #[serde(skip_serializing_if = "Option::is_none")]
    run: Option<furthest::Run>,
    // From v48 in every mode: the beak, for the joust.
    #[serde(skip_serializing_if = "Option::is_none")]
    joust: Option<joust::Joust>,
    // From v49 in every mode: the bunting kit.
    #[serde(skip_serializing_if = "Option::is_none")]
    bunting: Option<bunting::Kit>,
    // From v52 in every mode: Breakaway's gadget, laser and hook.
    #[serde(skip_serializing_if = "Option::is_none")]
    gear: Option<breakaway::Gear>,
    // From v70 in every mode: since when a bot has had its rival ahead.
    #[serde(skip_serializing_if = "Option::is_none")]
    sight: Option<brains::Sight>,
    // From v70 in every mode: the tick from which a Bag of Seed blast may
    // stagger this rider again (a stagger, then a second of immunity).
    #[serde(skip_serializing_if = "Option::is_none")]
    stagger_free: Option<u32>,
    // From v71 in every mode: the Zap Cannon's heat, burst and discard.
    #[serde(skip_serializing_if = "Option::is_none")]
    zap: Option<zap::ZapHeat>,
    // Diagnostics only: a bot that never attacks. Outside the checkpoint.
    #[serde(skip)]
    holding_fire: bool,
    // Diagnostics only: this bot rides at this skill whatever the field.
    // Outside the checkpoint.
    #[serde(skip)]
    skill: Option<u8>,
}
/// The host trims input bursts to this many samples before executing one.
/// A predicting client must leave room for this queue even after a stall.
pub const INPUT_BURST_LIMIT: usize = 6;

impl Seat {
    /// Keep a bot's new plan, and from v70 its sight of its rival.
    fn keep_mind(&mut self, mind: brains::Mind) {
        if let Some(sight) = &mut self.sight {
            *sight = mind.sight();
        }
        self.mind = mind;
    }
    fn trim_input_burst(&mut self, schema: u8) {
        const LIMIT: usize = INPUT_BURST_LIMIT;
        if self.pending.len() <= LIMIT {
            return;
        }
        if schema >= 21 {
            let mut remaining = self.pending.len() - LIMIT;
            let newest = *self.pending.last_key_value().unwrap().0;
            let mut previous = (self.last.buttons, self.last.slot);
            self.pending.retain(|&seq, input| {
                let action = (input.buttons, input.slot);
                let changed = action != previous;
                previous = action;
                // Keep both edges of a recent tap with the aim at the time
                // it was pressed. Drop repeated steering samples first.
                let recent_edge = changed && newest - seq <= 15;
                if remaining > 0 && seq != newest && !recent_edge {
                    remaining -= 1;
                    false
                } else {
                    true
                }
            });
        }
        while self.pending.len() > LIMIT {
            self.pending.pop_first();
        }
    }

    fn new(rider: Rider, bot: bool) -> Self {
        Self {
            mind: Default::default(),
            used: false,
            mount_target: 0,
            r: rider,
            bot,
            life: 0,
            last: Input {
                yaw: rider.yaw,
                pitch: rider.pitch,
                ..Input::default()
            },
            pending: BTreeMap::new(),
            due: 0,
            sent: 0,
            seen: 0,
            trial: Trial::default(),
            last_unseat: Some(0),
            last_peck_hit: Some(0),
            gate_jump: Some(false),
            frags: FragHistory::default(),
            eliminator: Some(0),
            team: Some(0),
            cake: Some(Default::default()),
            mischief: Some(Default::default()),
            run: Some(Default::default()),
            joust: Some(Default::default()),
            bunting: Some(Default::default()),
            gear: Some(Default::default()),
            sight: Some(Default::default()),
            stagger_free: Some(0),
            zap: Some(Default::default()),
            holding_fire: false,
            skill: None,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct HitBody {
    id: u64,
    pos: Vec3,
    height: f32,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Game {
    pub kills: [u32; 6],
    pub shots: [u32; 6],
    pub pickups: [u32; 4],
    field: Field,
    schema: u8,
    #[serde(with = "legacy_rules")]
    rules: Rules,
    seed: u64,
    pub tick_no: u32,
    seats: BTreeMap<u64, Seat>,
    history: VecDeque<(u32, Vec<HitBody>)>,
    outcome: Option<u64>,
    started: Option<u32>,
    standings_changed: bool,
    // From v38 the match mode follows the older checkpoint layout.
    #[serde(skip_serializing_if = "Option::is_none")]
    mode: Option<Mode>,
    // From v40 in every mode: the cake, present only in King of the Cake.
    #[serde(skip_serializing_if = "Option::is_none")]
    cake: Option<Option<cake::Cake>>,
    // From v44 in every mode: the experimental rules of this match.
    #[serde(skip_serializing_if = "Option::is_none")]
    twists: Option<Twists>,
    // Presentation output only: it stays out of the checkpoint and its hash.
    #[serde(skip)]
    feed: crate::feed::KillTrail,
    // Diagnostics only, outside the checkpoint like the feed.
    #[serde(skip)]
    team_audit: TeamAudit,
    // Set while a joust's throw is applied, so the hit is scored as one.
    #[serde(skip)]
    jousting: bool,
    // From v49 in every mode: lines of bunting that are up.
    #[serde(skip_serializing_if = "Option::is_none")]
    lines: Option<Vec<bunting::Line>>,
    // Set while a line's catch is applied, so the hit is scored as a trap.
    #[serde(skip)]
    trapping: bool,
    // Diagnostics only: line crossings for the design probe.
    #[serde(skip)]
    crossings: Vec<bunting::Crossing>,
    // Diagnostics only: blows from the arena's moving obstacles that hurt.
    #[serde(skip)]
    pub mover_hits: u32,
    // Riders seated since the last tick, who are owed the current feed window.
    #[serde(skip)]
    joined: Vec<u64>,
    // From v52 in every mode: Breakaway's EMP, crates and hot egg.
    #[serde(skip_serializing_if = "Option::is_none")]
    breakaway: Option<breakaway::State>,
    // From v55 in every mode: the Gallery's course, present only there.
    #[serde(skip_serializing_if = "Option::is_none")]
    gallery: Option<Option<gallery::Course>>,
    // From v71 in every mode: the Golden Goose, idle where there is none.
    #[serde(skip_serializing_if = "Option::is_none")]
    goose: Option<goose::Goose>,
}
/// Friendly-fire diagnostics for Team Frag tests and tools. Not hashed.
#[derive(Clone, Default, Debug)]
pub struct TeamAudit {
    /// Hits from a teammate that the no-friendly-fire rule discarded.
    pub blocked: u32,
    /// (attacker, victim) of every hit applied on the latest tick.
    pub hits: Vec<(u64, u64)>,
    /// Bot shots in a Team Frag match.
    pub bot_shots: u32,
    /// Bot shots with a teammate as the perceived target, or with a
    /// teammate's body in view on the shot line within 20 m and nearer than
    /// the target: a shot through a teammate.
    pub bot_shots_at_teammates: u32,
}
fn respawn_exposure<'a>(
    map: ArenaId,
    eye: Vec3,
    occupied: impl Iterator<Item = &'a (Vec3, Vec3, u64)>,
) -> f32 {
    occupied
        .map(|(_, threat, _)| {
            let distance = eye.distance(*threat);
            if distance >= weapons::DIRECT_RANGE || map.occluded(*threat, eye) {
                return 0.;
            }
            // A nearby clear shot matters more than one across the arena.
            (1. - distance / weapons::DIRECT_RANGE) * (1. + (60. - distance).max(0.) / 20.)
        })
        .sum()
}

impl Game {
    pub fn new(rules: Rules, seed: u64) -> Self {
        Self::new_for_schema(rules, seed, VERSION)
    }
    pub fn from_recorded_rules(
        rules: Rules,
        seed: u64,
        schema: u8,
    ) -> Result<Self, AuthorityError> {
        if !(8..=VERSION).contains(&schema)
            || (rules.map == ArenaId::CoopXl && schema < COOP_XL_VERSION)
            || (rules.map.spec().is_some() && schema < WEAPONS_VERSION)
        {
            return Err(AuthorityError::new(
                ErrorCode::InvalidConfig,
                "recording version",
            ));
        }
        if rules.seats == 0 || rules.bots > rules.seats || rules.seats > 128 {
            return Err(AuthorityError::new(ErrorCode::InvalidConfig, "seat count"));
        }
        if rules.mode != Mode::FreeForAll && (schema < TEAMS_VERSION || rules.practice)
            || rules.mode == Mode::Cake && schema < CAKE_VERSION
        {
            return Err(AuthorityError::new(ErrorCode::InvalidConfig, "match mode"));
        }
        if rules.twists != Twists::default()
            && (schema < TWISTS_VERSION
                || rules.practice
                || rules.twists.0 & !Twists::known_at(schema) != 0)
        {
            return Err(AuthorityError::new(
                ErrorCode::InvalidConfig,
                "match twists",
            ));
        }
        Ok(Self::new_for_schema(rules, seed, schema))
    }
    fn new_for_schema(mut rules: Rules, seed: u64, schema: u8) -> Self {
        let gallery = schema >= GALLERY_VERSION && rules.practice && gallery::is_course(rules.map);
        if rules.practice && !gallery {
            rules.map = ArenaId::Coop;
        }
        let mut g = Self {
            kills: [0; 6],
            shots: [0; 6],
            pickups: [0; 4],
            schema,
            field: Field::default(),
            rules,
            seed,
            tick_no: 0,
            seats: BTreeMap::new(),
            history: VecDeque::new(),
            outcome: None,
            started: (rules.bots >= 2).then_some(0),
            standings_changed: true,
            mode: (schema >= TEAMS_VERSION).then_some(rules.mode),
            cake: (schema >= CAKE_VERSION).then(|| {
                (rules.mode == Mode::Cake && !rules.practice)
                    .then(|| cake::Cake::new(rules.map, seed))
            }),
            twists: (schema >= TWISTS_VERSION)
                .then_some(rules.twists)
                .filter(|_| !rules.practice),
            feed: Default::default(),
            team_audit: Default::default(),
            jousting: false,
            lines: (schema >= BUNTING_VERSION).then(Vec::new),
            trapping: false,
            crossings: Vec::new(),
            mover_hits: 0,
            joined: Vec::new(),
            breakaway: (schema >= BREAKAWAY_VERSION).then(Default::default),
            gallery: (schema >= GALLERY_VERSION).then(|| {
                gallery.then(|| {
                    gallery::Course::new(rules.map, gallery::Setup::from_byte(rules.difficulty))
                })
            }),
            goose: (schema >= GOOSE_VERSION).then(Default::default),
        };
        for n in 0..rules.bots {
            let id = 1001 + n as u64;
            let seat = g.start_seat(id, true);
            g.seats.insert(id, seat);
        }
        g
    }
    fn grid_start(&self, id: u64, life: u32) -> Rider {
        let mut r = if self.schema == 8 {
            Rider::grid_start(self.rules.map, id, life)
        } else {
            Rider::spawn_for(self.rules.map, id, life)
        };
        if self.straight_starts() {
            r.straighten(self.rules.map);
        }
        r
    }
    /// Rules v59: Breakaway riders start and come back down a straight.
    fn straight_starts(&self) -> bool {
        self.schema >= GLANCE_VERSION && self.breakaway_on() && !self.gallery()
    }

    fn respawn_sites(&self) -> BTreeMap<u64, Rider> {
        let mut arrivals = BTreeMap::new();
        if self.schema == 8 || !self.seats.values().any(|seat| seat.r.dead == 1) {
            return arrivals;
        }
        let mut occupied: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, seat)| seat.r.hp > 0)
            .map(|(&id, seat)| (seat.r.pos, seat.r.eye(), id))
            .collect();
        for (&id, seat) in self.seats.iter().filter(|(_, s)| s.r.dead == 1) {
            let bird = (self.schema >= 27).then(|| {
                self.field
                    .objects
                    .iter()
                    .find(|bird| bird.owner == id && bird.kind.is_bird())
                    .map_or(seat.r.pos, |bird| bird.pos)
            });
            let mut best = None;
            // In Team Frag only rivals threaten a site, and a site near a
            // teammate is preferred. Free-for-all keeps every rider a threat.
            let teams = self.team(id).is_some();
            let rivals = || {
                occupied
                    .iter()
                    .filter(move |(_, _, other)| !self.allies(id, *other))
            };
            for offset in 0..16 {
                let life = seat.life + 1 + offset;
                let rider = Rider::grid_start(self.rules.map, id, life);
                let clearance = occupied
                    .iter()
                    .map(|(pos, _, _)| pos.distance_squared(rider.pos))
                    .fold(f32::MAX, f32::min);
                // Metres to the nearest teammate, in 8 m steps; constant in free-for-all.
                let escort = if teams {
                    occupied
                        .iter()
                        .filter(|(_, _, other)| self.allies(id, *other))
                        .map(|(pos, _, _)| pos.distance(rider.pos))
                        .fold(f32::MAX, f32::min)
                        .min(160.) as u32
                        / 8
                } else {
                    0
                };
                let away = self.schema < 19 || rider.pos.distance_squared(seat.r.pos) > 16. * 16.;
                let safe = away && clearance >= 8. * 8.;
                let room = clearance.min(32. * 32.) as u32;
                let (danger, wait) = if let Some(bird) = bird {
                    let mounted = self.schema >= SADDLE_RESPAWN_VERSION;
                    let eye = rider.pos + Vec3::Y * rider.motion().eye_height(mounted);
                    // From v39 the rider arrives mounted, so no bird has to travel.
                    let travel = if self.schema >= SADDLE_RESPAWN_VERSION {
                        0.
                    } else {
                        bird.distance(rider.pos) / companion::RETURN_SPEED
                    };
                    let danger = respawn_exposure(self.rules.map, eye, rivals()) * (1. + travel);
                    // Among covered sites, allow any return within one second.
                    ((256. * danger) as u32, ((travel - 1.).max(0.) * 10.) as u32)
                } else {
                    let sight_lines = rivals()
                        .filter(|(pos, eye, _)| {
                            pos.distance_squared(rider.pos) < 32. * 32.
                                && !self.rules.map.occluded(*eye, rider.eye())
                        })
                        .count();
                    (sight_lines as u32, 0)
                };
                let rank = (
                    safe,
                    bird.is_some() && away,
                    std::cmp::Reverse(danger),
                    std::cmp::Reverse(escort),
                    std::cmp::Reverse(wait),
                    room,
                );
                if best.as_ref().is_none_or(|(score, _)| rank > *score) {
                    best = Some((rank, life));
                }
                if bird.is_none() && safe && danger == 0 && !teams {
                    break;
                }
            }
            let (_, life) = best.expect("each course has sixteen grid starts");
            let rider = self.grid_start(id, life);
            // Up to v38 the rider arrives on foot; from v39 in the saddle.
            let eye = if bird.is_some() {
                let mounted = self.schema >= SADDLE_RESPAWN_VERSION;
                rider.pos + Vec3::Y * rider.motion().eye_height(mounted)
            } else {
                rider.eye()
            };
            occupied.push((rider.pos, eye, id));
            arrivals.insert(id, rider);
        }
        arrivals
    }
    /// For tests of a fight in progress: start the clock after the v43 opening shield.
    #[cfg(test)]
    pub(crate) fn past_opening(mut self) -> Self {
        self.tick_no = self.tick_no.max(SPAWN_SHIELD_TICKS);
        self
    }
    fn start_seat(&self, id: u64, bot: bool) -> Seat {
        let mut seat = Seat::new(self.grid_start(id, 0), bot);
        seat.last_unseat = (self.schema >= 25).then_some(0);
        seat.last_peck_hit = (self.schema >= 30).then_some(0);
        seat.gate_jump = (self.schema >= 31).then_some(false);
        seat.frags.legacy = self.schema < 32;
        seat.eliminator = (self.schema >= 33).then_some(id);
        seat.team = (self.schema >= TEAMS_VERSION).then(|| Team::byte(self.join_team(bot)));
        seat.cake = (self.schema >= CAKE_VERSION).then(cake::SeatCake::default);
        seat.mischief = (self.schema >= MISCHIEF_VERSION).then(Default::default);
        seat.run = (self.schema >= FURTHEST_VERSION).then(Default::default);
        seat.joust = (self.schema >= JOUST_VERSION).then(Default::default);
        seat.bunting = (self.schema >= BUNTING_VERSION).then(Default::default);
        seat.gear = (self.schema >= BREAKAWAY_VERSION).then(Default::default);
        seat.sight = (self.schema >= BRAWL_VERSION).then(Default::default);
        seat.stagger_free = (self.schema >= BRAWL_VERSION).then_some(0);
        seat.zap = (self.schema >= GOOSE_VERSION).then(Default::default);
        if self.gallery() {
            self.gallery_seat(&mut seat, bot);
            return seat;
        }
        if self.is_target_practice() {
            seat.r.pos = Vec3::new(-3., 0.004, -39.);
            seat.r.vel = Vec3::ZERO;
            seat.r.yaw = 0;
            if bot {
                let index = (id - 1001) as usize;
                let (x, z) = [(-3., -24.), (-9., -25.), (3., -20.)][index];
                seat.r.pos = Vec3::new(x, 0.004, z);
                seat.r.yaw = i16::MIN;
                seat.r.hp = 25;
                seat.r.livery = Appearance {
                    breed: index,
                    rider: index,
                    ..Appearance::default()
                }
                .pack();
            } else {
                seat.r.kit.slots = [
                    Slot {
                        weapon: Weapon::Seed,
                        ammo: Balance::at(self.schema).ammo(Weapon::Seed),
                    },
                    Slot {
                        weapon: Weapon::Egg,
                        ammo: Balance::at(self.schema).ammo(Weapon::Egg),
                    },
                    Slot::default(),
                ];
            }
            return seat;
        }
        let opening = self.schema >= OPENING_VERSION;
        let team_sides = opening && self.rules.mode == Mode::Teams;
        let coop_grid = matches!(self.rules.map, ArenaId::Coop | ArenaId::CoopXl)
            && self.rules.bots > 0
            && !self.rules.practice
            && !team_sides
            && (!bot || (1001..=1003).contains(&id));
        if coop_grid {
            // The skirmish grid points down the home straight into the paddock.
            seat.r.pos = Vec3::new(46., 0.16, -64.);
            let mut direction = Vec3::new(0.415, 0., 0.91).normalize();
            if bot {
                let (x, z) = [(47., -50.), (55., -45.), (48., -36.)][(id - 1001) as usize];
                seat.r.pos.x = x;
                seat.r.pos.z = z;
                if opening && self.rules.bots > 1 {
                    // From v43 the grid bots start on the far straight, the same way round.
                    // A lone bot (a duel, or Basic training's Rookie) stays on the grid.
                    seat.r.pos = Vec3::new(-x, 0.16, -z);
                    direction = -direction;
                }
            }
            seat.r.pos = self.rules.map.scale_xz(seat.r.pos);
            seat.r.yaw = (libm::atan2f(direction.x, direction.z) * 10430.378) as i16;
            seat.r.vel = direction * 8.;
            if let Some((t, _)) =
                self.rules
                    .map
                    .trace(seat.r.pos.with_y(16.), Vec3::NEG_Y * 17., 0., 0.)
            {
                seat.r.pos.y = 16. - 17. * t + 0.02;
            }
            seat.last.yaw = seat.r.yaw;
        }
        if self
            .seats
            .values()
            .any(|s| s.r.hp > 0 && s.r.pos.distance_squared(seat.r.pos) < 4.)
        {
            let mut best = 0.;
            for i in 0..16 {
                let candidate = self.grid_start(id, i);
                let room = self
                    .seats
                    .values()
                    .filter(|s| s.r.hp > 0)
                    .map(|s| s.r.pos.distance_squared(candidate.pos))
                    .fold(f32::MAX, f32::min);
                if room > best {
                    best = room;
                    seat.r = candidate;
                }
            }
            seat.last.yaw = seat.r.yaw;
        }
        if opening && !self.rules.practice && !coop_grid {
            if let Some(team) = seat.team.and_then(Team::from_byte) {
                // Mint opens on the south half and Copper on the north, in the
                // slot farthest from everyone already seated.
                let side = if team == Team::Mint { -1. } else { 1. };
                let mut best = f32::MIN;
                for i in 0..16 {
                    let candidate = self.grid_start(id, i);
                    if candidate.pos.z * side <= 0. {
                        continue;
                    }
                    let room = self
                        .seats
                        .values()
                        .filter(|s| s.r.hp > 0)
                        .map(|s| s.r.pos.distance_squared(candidate.pos))
                        .fold(f32::MAX, f32::min);
                    if room > best {
                        best = room;
                        seat.r = candidate;
                    }
                }
            }
            // A data arena's starts already face along their loop.
            if self.rules.map.spec().is_none() {
                seat.r.face_around(self.rules.map);
            }
            if self.straight_starts() {
                seat.r.straighten(self.rules.map);
            }
            seat.last.yaw = seat.r.yaw;
        }
        seat
    }
    /// The standings as the authority sends them, page by page: what a
    /// rider who takes a held seat back needs to see the match as it is.
    pub fn standings_pages(&self) -> Vec<Vec<u8>> {
        let scores: Vec<_> = self.scores().collect();
        // A short final page marks the complete result, including fields of exactly 80.
        let terminator =
            (self.outcome.is_some() && !scores.is_empty() && scores.len().is_multiple_of(80))
                .then_some(&[][..]);
        scores
            .chunks(80)
            .chain(terminator)
            .enumerate()
            .map(|(page, chunk)| {
                encode(&Standings {
                    version: VERSION,
                    first: page == 0,
                    started: self.started.unwrap_or(WAITING_FOR_RIVAL),
                    outcome: self.outcome,
                    scores: chunk.to_vec(),
                })
            })
            .collect()
    }
    /// The kill feed's current window as a rider who joins mid-match gets
    /// it, if anything is in it.
    pub fn kill_feed_window(&self) -> Option<Vec<u8>> {
        self.feed
            .recent()
            .next()
            .is_some()
            .then(|| KillFeed::new(self.feed.recent().copied()).to_bytes())
    }
    /// Rider `id`'s seat as its inputs see it: the last input it rode on,
    /// and the newest sequence number it has had or has waiting. Read only:
    /// the host uses it to hold a dropped rider's seat.
    pub fn seat_input(&self, id: u64) -> Option<(Input, u32)> {
        let s = self.seats.get(&id).filter(|s| !s.bot)?;
        let newest = s
            .pending
            .last_key_value()
            .map_or(s.last.seq, |(&seq, _)| seq.max(s.last.seq));
        Some((s.last, newest))
    }
    pub fn scores(&self) -> impl Iterator<Item = ScoreEntry> + '_ {
        self.seats.iter().map(|(&id, seat)| ScoreEntry {
            id,
            frags: seat.r.score,
            rider: crate::Appearance::unpack(seat.r.livery).rider as u8,
            team: seat.team.unwrap_or(0),
        })
    }
    /// The rules as configured, including the match mode.
    pub fn rules(&self) -> Rules {
        Rules {
            mode: self.mode(),
            twists: self.twists(),
            ..self.rules
        }
    }
    pub fn team_audit(&self) -> &TeamAudit {
        &self.team_audit
    }
    pub fn mode(&self) -> Mode {
        self.mode.unwrap_or_default()
    }
    /// The experimental rules of this match: none before v44 or in practice.
    /// Furthest run scores only a free-for-all.
    pub fn twists(&self) -> Twists {
        let twists = self.twists.unwrap_or_default();
        twists.with(
            Twists::FURTHEST_RUN,
            twists.0 & Twists::FURTHEST_RUN != 0 && self.mode() == Mode::FreeForAll,
        )
    }
    /// The side of a seated rider in a Team Frag match.
    pub fn team(&self, id: u64) -> Option<Team> {
        self.seats
            .get(&id)
            .and_then(|seat| Team::from_byte(seat.team.unwrap_or(0)))
    }
    /// Two different riders on the same side. Always false in free-for-all.
    pub fn allies(&self, a: u64, b: u64) -> bool {
        a != b && self.team(a).is_some() && self.team(a) == self.team(b)
    }
    /// Team frags so far, as (Mint, Copper). Zero in free-for-all.
    pub fn team_scores(&self) -> (i32, i32) {
        team_totals(self.scores())
    }
    /// The team frags that end this match, if it is a Team Frag match.
    pub fn team_target(&self) -> Option<i16> {
        (self.mode() == Mode::Teams).then(|| team_score_target(self.twists(), self.seats.len()))
    }
    /// Team for a new seat: the smaller side. Ties put bots on Copper and
    /// people on Mint, so the skirmish player rides for Mint.
    fn join_team(&self, bot: bool) -> Option<Team> {
        if self.mode() != Mode::Teams {
            return None;
        }
        let count = |team| {
            self.seats
                .values()
                .filter(|seat| seat.team == Some(Team::byte(Some(team))))
                .count()
        };
        let (mint, copper) = (count(Team::Mint), count(Team::Copper));
        Some(if mint < copper {
            Team::Mint
        } else if copper < mint || bot {
            Team::Copper
        } else {
            Team::Mint
        })
    }
    pub fn arena(&self) -> ArenaId {
        self.rules.map
    }
    /// The seed this match was dealt with. Read only: a room that rebuilds
    /// its next match in the lobby (new rules) deals it the same seed.
    pub fn seed(&self) -> u64 {
        self.seed
    }
    pub fn is_practice(&self) -> bool {
        self.rules.practice
    }
    pub fn is_target_practice(&self) -> bool {
        // The three targets and their one guest fit the existing recorded Rules layout.
        self.schema >= 35
            && self.rules.practice
            && self.rules.bots == PRACTICE_TARGETS
            && self.rules.seats == PRACTICE_TARGETS + 1
    }
    /// Frags that win this free-for-all, for the riders seated now.
    pub fn frag_target(&self) -> i16 {
        score_target_at(
            self.schema,
            self.twists(),
            self.seats.len(),
            self.bot_level(),
        )
    }
    /// QA only (`PECK_INPUT_SCRIPT` in the app): what a bot of `skill` (0
    /// Rookie, 1 Club, 2 Pro) would press in rider `id`'s saddle this tick.
    /// The seat keeps the bot's plan between ticks; the rules read a plan
    /// and a skill only for bots, so a recording of the inputs replays the
    /// same.
    pub fn autopilot_input(&mut self, id: u64, skill: u8) -> Option<Input> {
        let s = self.seats.get_mut(&id)?;
        if s.r.dead > 0 {
            return None;
        }
        let own = s.skill.replace(skill);
        let s = self.seats.get(&id)?;
        let (mut input, mind) = self.think(id, s);
        if self.breakaway_on() {
            input = bot_ride(self.rules.map, &s.r, input, self.schema);
        }
        let s = self.seats.get_mut(&id)?;
        s.keep_mind(mind);
        s.skill = own;
        Some(input)
    }
    /// The bots' level (0 Rookie, 1 Club, 2 Pro), if the match has bots:
    /// it sizes the speed-kills target from v58.
    pub fn bot_level(&self) -> Option<u8> {
        (self.rules.bots > 0).then_some(field_level(self.rules.map, self.rules.difficulty))
    }
    /// Bot `id`'s skill: 0 Rookie, 1 Club, 2 Pro. In a [`MIXED_FIELD`] the
    /// bots take turns, Rookie first; the [`TRAINER`] is a Rookie.
    pub(crate) fn bot_skill(&self, id: u64) -> u32 {
        if let Some(skill) = self.seats.get(&id).and_then(|s| s.skill) {
            return u32::from(skill.min(2));
        }
        let d = self.rules.difficulty;
        if gallery::is_course(self.rules.map) {
            return u32::from(d.min(2));
        }
        match d {
            MIXED_FIELD => u32::from(id.saturating_sub(1001) % 2 == 1),
            MIXED_HEAVY => u32::from(id.saturating_sub(1001) % 3 != 2),
            TRAINER => 0,
            _ => u32::from(d.min(2)),
        }
    }
    /// Whether this match's bots are Basic training's cooperative Rookie.
    pub(crate) fn trainer(&self) -> bool {
        self.rules.difficulty == TRAINER && !gallery::is_course(self.rules.map)
    }
    /// Diagnostics: bot `id` never fires or pecks from now on. For design
    /// probes; it isn't recorded.
    pub fn hold_fire(&mut self, id: u64) {
        if let Some(seat) = self.seats.get_mut(&id) {
            seat.holding_fire = true;
        }
    }
    /// Diagnostics: bot `id` rides at `skill` (0 Rookie, 1 Club, 2 Pro)
    /// whatever the field. For design probes, such as a stand-in for a
    /// newcomer; it isn't recorded.
    pub fn ride_at(&mut self, id: u64, skill: u8) {
        if let Some(seat) = self.seats.get_mut(&id) {
            seat.skill = Some(skill);
        }
    }
    pub fn bot_count(&self) -> u8 {
        self.rules.bots
    }
    pub fn rider(&self, id: u64) -> Option<Rider> {
        self.seats.get(&id).map(|s| s.r)
    }
    /// A rider's own loose bird as the authority has it, for network
    /// diagnostics: place, speed, whether it runs back, flee ticks left.
    pub fn own_loose_bird(&self, id: u64) -> Option<(Vec3, Vec3, bool, u8)> {
        self.field
            .objects
            .iter()
            .find(|o| o.owner == id && o.kind.is_bird())
            .map(|o| (o.pos, o.vel, o.kind == ObjectKind::ReturningBird, o.ammo))
    }
    /// Outcomes produced on this tick, without constructing view snapshots.
    pub fn combat_moments(&self) -> impl Iterator<Item = (u64, CombatMoment)> + '_ {
        self.seats.iter().filter_map(|(&id, seat)| {
            let award = seat.frags.latest;
            let frags = if award.tick == self.tick_no {
                award.points
            } else {
                0
            };
            let knocked_out = seat.r.dead > 0 && seat.r.hurt_tick == self.tick_no;
            (frags > 0 || knocked_out).then_some((id, CombatMoment { frags, knocked_out }))
        })
    }
    /// The most recent frags and unseats, oldest first, at most [`KILL_WINDOW`].
    pub fn kill_records(&self) -> impl Iterator<Item = &KillRecord> + '_ {
        self.feed.recent()
    }
    pub fn last_received_snapshot(&self, id: u64) -> Option<u32> {
        self.seats
            .get(&id)
            .and_then(|s| (s.seen != 0).then_some(s.seen))
    }
    fn snapshot_with_arena(&self, id: u64, s: &Seat, mut arena: ArenaView) -> Snapshot {
        self.confirm_stationary_emp(id, s, &mut arena);
        Snapshot {
            arena,
            version: self.schema,
            tick: self.tick_no,
            id,
            own: s.r,
            last_unseat: s.last_unseat.unwrap_or(0),
            last_frag: s.frags.latest,
            eliminated_by: s.eliminator.filter(|_| {
                (s.r.dead > 0 || (self.twists().nobody_dies() && s.r.kit.foot_ticks > 0))
                    && s.r.attacker_rider.is_some()
            }),
            confirmed_peck: s.r.shot != 0
                && s.r.shot == s.r.confirmed_hit
                && s.last_peck_hit == Some(s.r.shot),
            others: Vec::new(),
            spotted: Vec::new(),
            trial: s.trial,
            outcome: self.outcome,
            practice: self.rules.practice,
            // The Gallery shows as Breakaway, so the HUD, steering and
            // prediction follow it.
            twists: if self.gallery() {
                Twists(Twists::NOBODY_DIES | Twists::BREAKAWAY)
            } else {
                self.twists()
            },
            honked: self.honking(id),
            couched: self.couched(id),
            bunting: u8::from(self.has_bunting(id)),
            furthest: self.run_view(id),
            breakaway: self.breakaway_view(id),
            bot_level: self.bot_level(),
            drafting: self.drafting(id, &s.r),
            allies: self
                .seats
                .keys()
                .copied()
                .filter(|&other| self.allies(id, other))
                .collect(),
            cake: self.cake_view(),
            gallery: self.gallery_view_for(id),
        }
    }
    /// Whether `rider` (seat `id`) rides a wake as the next tick begins:
    /// the test the authority runs then, over every rider's wake (v60).
    fn drafting(&self, id: u64, rider: &Rider) -> bool {
        self.schema >= ROUND_13_VERSION
            && self.breakaway_on()
            && !self.gallery()
            && !self.rules.practice
            && rider.dead == 0
            && in_slipstream(
                rider,
                self.seats
                    .iter()
                    .filter(|(other, _)| **other != id)
                    .filter_map(|(&other, o)| {
                        Wake::of(&Remote::from_rider(other, o.r, self.tick_no))
                    }),
            )
    }
    pub fn snapshot(&self, id: u64) -> Option<Snapshot> {
        const MAX_BYTES: u64 = 1023;
        const MAX_RIDERS: usize = 23;
        let s = self.seats.get(&id)?;
        let eye = s.r.eye();
        let mut nearby = Vec::with_capacity(self.seats.len().saturating_sub(1));
        for (&key, seat) in &self.seats {
            if key != id {
                // Rank by the position the recipient will actually receive.
                let distance = unpack(pack(seat.r.pos)).distance_squared(s.r.pos);
                nearby.push((distance, key, &seat.r));
            }
        }
        nearby.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut arena = self
            .field
            .view(self.rules.map, self.tick_no, s.r.pos, id, self.schema);
        // v71: the golden egg and the brood go first, never trimmed.
        let goose = self.goose_objects();
        if !goose.is_empty() {
            let objects = std::mem::take(&mut arena.objects);
            arena.objects = goose.into_iter().chain(objects).take(18).collect();
        }
        let mut snapshot = self.snapshot_with_arena(id, s, arena);
        let base_bytes = bincode::serialized_size(&snapshot).unwrap();
        let rider_bytes =
            bincode::serialized_size(&Remote::from_rider(id, s.r, self.tick_no)).unwrap();
        // Keep the closest crate and warning markers in view during overlapping
        // waves. Continue trimming distant riders within the same datagram budget.
        let reserved = if self.crate_weapons() {
            snapshot
                .arena
                .objects
                .iter()
                .take(7)
                .rposition(|o| {
                    matches!(
                        o.kind,
                        ObjectKind::Crate
                            | ObjectKind::EmpWarning
                            | ObjectKind::EmpBlast
                            | ObjectKind::HotEgg
                            | ObjectKind::GoldenEgg
                            | ObjectKind::Brood
                            | ObjectKind::BroodTrail
                    )
                })
                .map_or(4, |i| (i + 1).max(4))
        } else {
            4
        };
        let limit = if nearby.len() > MAX_RIDERS {
            let optional_objects: u64 = snapshot
                .arena
                .objects
                .iter()
                .skip(reserved)
                .map(|object| bincode::serialized_size(object).unwrap())
                .sum();
            let rider_budget = MAX_BYTES.saturating_sub(base_bytes - optional_objects);
            // One extra rider is enough to trigger the existing trimming order
            // when the closest visible riders alone exceed the packet budget.
            (rider_budget / rider_bytes + 1).min(MAX_RIDERS as u64) as usize
        } else {
            MAX_RIDERS
        };
        snapshot.others = nearby
            .into_iter()
            .filter(|(_, _, rider)| !self.rules.map.occluded(eye, rider.eye()))
            .take(limit)
            .map(|(_, key, rider)| self.remote(key, rider))
            .collect();
        let mut bytes = base_bytes + snapshot.others.len() as u64 * rider_bytes;
        // Both lists have fixed-width length prefixes on the wire. Removing
        // an entry reduces the serialized size by the size of that entry.
        while bytes > MAX_BYTES {
            let removed = if snapshot.arena.objects.len() > reserved || snapshot.others.is_empty() {
                bincode::serialized_size(&snapshot.arena.objects.pop()?).unwrap()
            } else {
                snapshot.others.pop()?;
                rider_bytes
            };
            bytes -= removed;
        }
        debug_assert_eq!(bytes, bincode::serialized_size(&snapshot).unwrap());
        // The map places everyone still riding, in what room is left.
        let spot_bytes = bincode::serialized_size(&Spot::default()).unwrap();
        for (&key, seat) in &self.seats {
            if key == id || seat.r.dead > 0 || snapshot.others.iter().any(|o| o.id == key) {
                continue;
            }
            // A rider's place matters more than far scenery in flight.
            // Crates and warnings keep their places.
            while bytes + spot_bytes > MAX_BYTES
                && let Some(spare) = snapshot.arena.objects.iter().rposition(|o| {
                    !matches!(
                        o.kind,
                        ObjectKind::Crate
                            | ObjectKind::EmpWarning
                            | ObjectKind::EmpBlast
                            | ObjectKind::HotEgg
                            | ObjectKind::GoldenEgg
                            | ObjectKind::Brood
                            | ObjectKind::BroodTrail
                    )
                })
                && spare >= reserved
            {
                let dropped = snapshot.arena.objects.remove(spare);
                bytes -= bincode::serialized_size(&dropped).unwrap();
            }
            if bytes + spot_bytes > MAX_BYTES {
                break;
            }
            let [x, _, z] = pack(seat.r.pos);
            snapshot.spotted.push(Spot {
                id: key,
                xz: [x, z],
            });
            bytes += spot_bytes;
        }
        // Fill spare bytes with nearby flying grain after riders, eggs and pickups have their places.
        if self
            .field
            .objects
            .iter()
            .any(|o| o.kind == ObjectKind::Seed)
        {
            let remaining = MAX_BYTES - bytes;
            let mut pellets: Vec<_> = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    o.kind == ObjectKind::Seed && o.pos.distance_squared(s.r.pos) <= 42. * 42.
                })
                .collect();
            pellets.sort_by(|a, b| {
                a.pos
                    .distance_squared(s.r.pos)
                    .total_cmp(&b.pos.distance_squared(s.r.pos))
            });
            if let Some(first) = pellets.first() {
                let bytes =
                    bincode::serialized_size(&first.view(self.tick_no, self.schema)).unwrap();
                let slots = (remaining / bytes).min(10) as usize;
                snapshot.arena.objects.extend(
                    pellets
                        .into_iter()
                        .filter(|o| !self.rules.map.occluded(eye, o.pos))
                        .take(slots)
                        .map(|o| o.view(self.tick_no, self.schema)),
                );
            }
        }
        Some(snapshot)
    }
    /// An in-process camera can follow the full field without the network packet budget.
    pub fn broadcast_frame(&self, subject: u64) -> Option<Snapshot> {
        let seat = self.seats.get(&subject)?;
        let mut arena =
            self.field
                .broadcast_view(self.rules.map, self.tick_no, subject, self.schema);
        arena.objects.splice(0..0, self.goose_objects());
        let mut frame = self.snapshot_with_arena(subject, seat, arena);
        frame.others = self
            .seats
            .iter()
            .map(|(&id, seat)| self.remote(id, &seat.r))
            .collect();
        Some(frame)
    }
    pub fn outcome(&self) -> Option<u64> {
        self.outcome
    }
    /// Whether `r` has spawn protection under these rules (v39 and later).
    pub(crate) fn shielded(&self, r: &Rider) -> bool {
        self.schema >= SADDLE_RESPAWN_VERSION
            && !self.rules.practice
            && (shield_left(r, self.tick_no, self.schema) > 0 || self.untouchable(r))
    }
    /// Under [`Twists::NOBODY_DIES`] a rider on foot can't be hit: shots,
    /// eggs and pecks pass through them as through a shielded rider.
    pub(crate) fn untouchable(&self, r: &Rider) -> bool {
        self.twists().nobody_dies() && r.kit.foot_ticks > 0 && r.dead == 0
    }
    /// Whether seat `id` has spawn protection. A shielded rider neither takes
    /// nor stops a shot: lines, eggs and seeds pass through as if it were absent.
    pub(crate) fn shielded_id(&self, id: u64) -> bool {
        self.seats.get(&id).is_some_and(|s| self.shielded(&s.r))
    }
    /// Another rider as sent to clients. From v39 a spare motion bit marks
    /// spawn protection, so the wire size is unchanged.
    fn remote(&self, id: u64, r: &Rider) -> Remote {
        let mut remote = Remote::from_rider(id, *r, self.tick_no);
        // A held Bag of Seed (v70) sends its mouthful in the charge byte.
        if let Some(mouth) = crate::SeedMouth::held(r, self.tick_no, self.schema) {
            remote.charge = mouth.pack();
        }
        if self.shielded(r) {
            remote.motion = remote.motion.with_shield();
        }
        if self.honking(id) {
            remote.motion = remote.motion.with_honk();
        }
        if self.couched(id) {
            remote.motion = remote.motion.with_couch();
        }
        if self.furthest_on() {
            remote.run = self.run_metres(id) as u16;
        }
        remote
    }
    /// Rebuild a recorded tick without producing packets for each rider.
    pub fn tick_replay(&mut self, time: Time) -> Result<(), AuthorityError> {
        self.tick_with_output(time, |_| Ok(()))
    }
    /// Build packets only for riders that are due an update on this tick.
    pub fn tick_with_snapshots(
        &mut self,
        time: Time,
        mut send_to: impl FnMut(&Self, u64) -> bool,
    ) -> Result<Vec<Command>, AuthorityError> {
        self.tick_with_output(time, |game| {
            let mut out = Vec::new();
            // Ahead of the standings, so the deciding frag arrives before the outcome.
            if game.feed.added_on(game.tick_no) {
                out.push(Command::Send {
                    target: Target::Broadcast,
                    delivery: Delivery::Reliable,
                    bytes: KillFeed::new(game.feed.recent().copied()).to_bytes(),
                });
            } else if game.feed.recent().next().is_some() {
                // A rider who joins mid-match gets the current window at once.
                for &id in &game.joined {
                    out.push(Command::Send {
                        target: Target::Player(PlayerId(id)),
                        delivery: Delivery::Reliable,
                        bytes: KillFeed::new(game.feed.recent().copied()).to_bytes(),
                    });
                }
            }
            if game.standings_changed {
                for bytes in game.standings_pages() {
                    out.push(Command::Send {
                        target: Target::Broadcast,
                        delivery: Delivery::Reliable,
                        bytes,
                    });
                }
            }
            for (&id, s) in &game.seats {
                if !s.bot && send_to(game, id) {
                    let bytes = encode(&game.snapshot(id).unwrap());
                    if bytes.len() > 1024 {
                        return Err(AuthorityError::fault("snapshot budget"));
                    }
                    out.push(Command::Send {
                        target: Target::Player(PlayerId(id)),
                        delivery: Delivery::Lossy,
                        bytes,
                    });
                }
            }
            Ok(out)
        })
    }
    fn tick_with_output<T>(
        &mut self,
        time: Time,
        output: impl FnOnce(&Self) -> Result<T, AuthorityError>,
    ) -> Result<T, AuthorityError> {
        if time != Time::at_tick(self.tick_no as u64 + 1, HZ)? {
            return Err(AuthorityError::fault("simulation tick"));
        }
        self.tick_no += 1;
        self.advance();
        let output = output(self);
        self.standings_changed = false;
        self.joined.clear();
        let output = output?;
        // Input acknowledgement bounds stay the same across live play and replay.
        for s in self.seats.values_mut() {
            if !s.bot {
                s.sent = self.tick_no;
            }
        }
        Ok(output)
    }
    fn advance(&mut self) {
        let tick = self.tick_no;
        self.team_audit.hits.clear();
        let target_practice = self.is_target_practice();
        let gallery = self.gallery();
        let range_start = target_practice.then(|| self.start_seat(1, false).r);
        // Gallery riders who asked for a retry or came back from a fall.
        let mut gallery_resets = Vec::new();
        if self.started.is_none() && self.seats.len() >= 2 {
            self.started = Some(tick);
            self.standings_changed = true;
        }
        if self.outcome.is_some() {
            return;
        }
        self.step_gallery(tick);
        self.perceive_cake();
        let brains: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.bot)
            .map(|(&id, s)| {
                let (input, mind) = if target_practice || gallery {
                    (
                        Input {
                            seq: tick,
                            yaw: s.r.yaw,
                            livery: s.r.livery,
                            ..Input::default()
                        },
                        s.mind,
                    )
                } else {
                    self.think(id, s)
                };
                (id, (input, mind))
            })
            .collect();
        let breakaway = self.breakaway_on();
        // From v60 Basic training's Rookie keeps its own easing off: the
        // Breakaway bot steering below otherwise holds every bot at a run.
        let trainer_eases = self.trainer() && self.schema >= ARENA_VERSION;
        let trainer = self.trainer();
        // Riders who threw a gadget away this tick: that press is not a peck.
        let mut dropped = std::collections::BTreeSet::new();
        for (id, (mut input, mind)) in brains {
            let map = self.rules.map;
            let schema = self.schema;
            let s = self.seats.get_mut(&id).unwrap();
            if s.holding_fire {
                input.buttons &= !(FIRE | crate::MELEE);
            }
            if breakaway {
                let easing = trainer_eases && input.forward <= 0;
                input = bot_ride(map, &s.r, input, schema);
                if easing {
                    input.forward = 0;
                }
            }
            // A bot presses Peck itself, so it needs no right click mapped to
            // it, and it keeps its gadget.
            s.last = input;
            s.keep_mind(mind);
            s.seen = tick;
        }
        let mut arrivals = self.respawn_sites();
        let mut triggers = Vec::new();
        let mut bumps = Vec::new();
        let carrier = self.cake_carrier();
        // The slipstream (v58): every rider's wake as this tick begins, read
        // as a snapshot carries it so a client predicts the same wake.
        let wakes: Vec<(u64, Wake)> = if breakaway && !gallery && self.schema >= ROUND_11_VERSION {
            self.seats
                .iter()
                .filter_map(|(&id, s)| {
                    Wake::of(&Remote::from_rider(id, s.r, tick)).map(|w| (id, w))
                })
                .collect()
        } else {
            Vec::new()
        };
        for (&id, s) in &mut self.seats {
            s.trim_input_burst(self.schema);
            if !s.bot
                && tick >= s.due
                && !s.pending.is_empty()
                && let Some((_, mut input)) = s.pending.pop_first()
            {
                // A live rider can change colours, but cannot alternate breeds
                // between launch and cornering. Saddle transfers below still
                // override the personal mount with the bird actually ridden.
                if breakaway
                    && !self.rules.practice
                    && self.schema >= ARENA_CONTROL_VERSION
                    && s.last.seq != 0
                    && s.r.dead == 0
                    && input.livery != s.last.livery
                {
                    input.livery = Appearance {
                        breed: Appearance::unpack(s.last.livery).breed,
                        ..Appearance::unpack(input.livery)
                    }
                    .pack();
                }
                // Right click and the Peck key, as v68 reads them.
                if self.schema >= WEAPONS_VERSION && joust::claws(s, &mut input) {
                    dropped.insert(id);
                }
                s.last = input;
            }
            if gallery && s.bot {
                // A target: the course places it and it never moves itself.
                s.r.ack = s.last.seq;
                continue;
            }
            if s.r.dead > 0 {
                if target_practice && s.bot {
                    continue;
                }
                if let Some(jump) = &mut s.gate_jump {
                    *jump = false;
                }
                s.r.dead -= 1;
                if s.r.dead == 0 {
                    s.life += 1;
                    let score = s.r.score;
                    let death_pos = s.r.pos;
                    s.r = range_start
                        .or_else(|| arrivals.remove(&id))
                        .unwrap_or_else(|| Rider::grid_start(self.rules.map, id, s.life));
                    s.r.spawn_tick = tick;
                    s.r.spawn_yaw = s.r.yaw;
                    s.r.score = score;
                    s.r.livery = s.last.livery;
                    if gallery {
                        gallery_resets.push(id);
                    }
                    if self.schema >= SADDLE_RESPAWN_VERSION && !self.rules.practice {
                        // Back in the saddle at full health with a rolling
                        // start. The previous life's ostrich leaves the field.
                        self.field
                            .objects
                            .retain(|o| !o.kind.is_bird() || o.owner != id);
                    } else if self.schema >= 19 && !self.rules.practice {
                        s.r.kit.foot_ticks = 1;
                        s.r.hp = 1;
                        s.r.vel = Vec3::ZERO;
                        companion::recall(&mut self.field, id, death_pos, s.r.livery);
                    }
                    if self.schema >= 11 {
                        s.mount_target = 0;
                    }
                    self.standings_changed = true;
                }
                s.r.ack = s.last.seq;
                continue;
            }
            let mut i = s.r.spawn_input(s.last);
            if self.schema >= 11 && s.r.kit.foot_ticks == 0 && s.mount_target != 0 {
                // A completed saddle transfer keeps that bird's coat and tack until the next dismount.
                i.livery = Appearance {
                    rider: Appearance::unpack(i.livery).rider,
                    ..Appearance::unpack(s.r.livery)
                }
                .pack();
            }
            if gallery && i.buttons & 16 != 0 && s.r.prev & 16 == 0 {
                gallery_resets.push(id);
            } else if self.rules.practice
                && !target_practice
                && !gallery
                && i.buttons & 16 != 0
                && s.r.prev & 16 == 0
            {
                if let Some(jump) = &mut s.gate_jump {
                    *jump = false;
                }
                let best = s.trial.best;
                s.r = Rider::spawn(1, 0);
                if self.schema >= 19 {
                    self.field
                        .objects
                        .retain(|o| !o.kind.is_bird() || o.owner != id);
                }
                s.trial = Trial {
                    best,
                    ..Trial::default()
                };
            }
            i.slot &= !crate::CHARGING_MOVEMENT;
            if self.schema >= WEAPONS_VERSION && s.joust.is_some_and(|j| j.down) {
                i.slot |= crate::CHARGING_MOVEMENT;
            }
            let previous = s.r;
            // The ground under the feet before the move, for a spill (v69).
            let was = crate::surface::kind_under(self.rules.map, s.r.pos, self.schema);
            // A Use press sampled on foot belongs to remounting, even when
            // the saddle is regained before gadgets are processed this tick.
            if self.schema >= CRATE_WEAPONS_VERSION
                && breakaway
                && previous.kit.foot_ticks > 0
                && i.buttons & USE != 0
                && let Some(gear) = &mut s.gear
            {
                gear.using = true;
            }
            let cap = (carrier == Some(id)).then_some(CAKE_SPEED_CAP);
            let jumped = if breakaway {
                let drafting = in_slipstream(
                    &s.r,
                    wakes.iter().filter(|(o, _)| *o != id).map(|(_, w)| *w),
                );
                move_breakaway_drafting(
                    self.rules.map,
                    &mut s.r,
                    i,
                    self.rules.practice,
                    self.schema,
                    cap,
                    drafting,
                )
            } else {
                move_capped(
                    self.rules.map,
                    &mut s.r,
                    i,
                    self.rules.practice,
                    self.schema,
                    cap,
                )
            };
            if self.schema >= COUCHED_TURN_VERSION && s.joust.is_some_and(|j| j.down) {
                couched_carve(
                    self.rules.map,
                    &mut s.r,
                    previous.vel,
                    i.slot & crate::CHARGING_MOVEMENT != 0,
                    self.schema,
                );
            }
            // The arena's moving obstacles, where they are this tick (v68).
            if self.schema >= WEAPONS_VERSION
                && let Some(bump) = crate::movers::collide(self.rules.map, tick, &mut s.r)
            {
                bumps.push((id, bump));
            } else if !self.rules.practice
                && let Some(spill) =
                    crate::surface::spill(self.rules.map, was, &s.r, i, self.schema)
            {
                bumps.push((id, spill));
            }
            // Lifts throw riders up, and hold gliders up in their plumes (v69).
            if !self.rules.practice {
                crate::lifts::apply(self.rules.map, tick, &mut s.r, i, self.schema);
            }
            if previous.livery != s.r.livery
                && crate::Appearance::unpack(previous.livery).rider
                    != crate::Appearance::unpack(s.r.livery).rider
            {
                self.standings_changed = true;
            }
            if self.rules.practice && !target_practice && !gallery {
                if s.trial.start == 0 && (i.forward != 0 || i.side != 0 || i.buttons & JUMP != 0) {
                    s.trial.start = tick;
                }
                s.trial.guide(s.r.pos);
                let (x, z, _) = GATES[s.trial.gate as usize];
                let turn = i.yaw.wrapping_sub(previous.yaw);
                let carving = i.side != 0 && turn.signum() == (i.side as i16).signum();
                if let Some(active) = &mut s.gate_jump {
                    if s.r.grounded {
                        *active = false;
                    } else if jumped {
                        *active = s.trial.gate == 0 || (s.trial.gate == 3 && carving);
                    }
                }
                let demonstrates = match s.trial.gate {
                    0 => s
                        .gate_jump
                        .unwrap_or(i.buttons & JUMP != 0 && !s.r.grounded),
                    1 => carving && !s.r.grounded,
                    2 => i.side != 0 && self.rules.map.on_surf_bank(s.r.pos),
                    3 => s.gate_jump.unwrap_or(carving && i.buttons & JUMP != 0) && s.r.vel.y > 0.,
                    4 => s.r.flapped && s.r.pos.y > 3.,
                    5 => s.r.hp < previous.hp && i.buttons & EGG_JUMP != 0,
                    _ => s.r.slide > 0 && s.r.crouched,
                };
                if s.trial.start != 0
                    && demonstrates
                    && (s.r.pos - Vec3::new(x, s.r.pos.y, z)).length_squared() < GATE_RADIUS_SQUARED
                {
                    if let Some(active) = &mut s.gate_jump {
                        *active = false;
                    }
                    s.trial.pass(tick);
                    if s.trial.gate == 5 {
                        s.r.kit.collect_at(
                            Slot {
                                weapon: Weapon::Egg,
                                ammo: 6,
                            },
                            true,
                            Balance::at(self.schema),
                        );
                    }
                }
            }
            triggers.push((id, i, i.buttons & !previous.prev));
        }
        for id in gallery_resets {
            self.reset_gallery(id);
        }
        for (id, bump) in bumps {
            self.struck_by_mover(id, bump);
        }
        let bodies: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0)
            .map(|(&id, s)| weapons::hit_body(id, s.r))
            .collect();
        self.history.push_back((tick, bodies));
        if self.history.len() > MAX_REWIND_TICKS as usize + 1 {
            self.history.pop_front();
        }
        let mut jumps = Vec::new();
        let mut shots = Vec::new();
        let mut zap_firing = Vec::new();
        let mut layers = Vec::new();
        self.couch();
        for (id, input, edge) in triggers {
            if edge & JUMP != 0 && self.seats[&id].r.kit.foot_ticks > 0 {
                jumps.push(id);
            }
            let (input, edge) = self.restrain_carrier(id, input, edge);
            let mut input = self.beak_input(id, input);
            // From v68 a peck is a fresh press with no gadget in hand: held
            // on, it winds up the joust.
            if self.schema >= WEAPONS_VERSION
                && (edge & crate::MELEE == 0
                    || dropped.contains(&id)
                    || (!self.seats[&id].bot && self.gadget(id) != crate::Gadget::None))
            {
                input.buttons &= !crate::MELEE;
            }
            let seat = self.seats.get_mut(&id).unwrap();
            let view = input
                .view
                .min(seat.seen)
                .clamp(tick.saturating_sub(MAX_REWIND_TICKS), tick);
            let before = (seat.r.kit.selected, seat.r.kit.handheld());
            let attack = weapons::prepare_attack(&mut seat.r, input, edge, self.schema);
            // v71: Cycle twice quickly with the Zap Cannon in hand throws it.
            if edge & crate::CYCLE != 0 && seat.zap.is_some() {
                self.zap_cycle(id, before.0, before.1);
            }
            let seat = self.seats.get_mut(&id).unwrap();
            let close = if attack {
                let eye = seat.r.eye();
                let bodies = &self
                    .history
                    .iter()
                    .rev()
                    .find(|(t, _)| *t <= view)
                    .unwrap_or(&self.history[0])
                    .1;
                weapons::peck_line(
                    self.rules.map,
                    &self.field.sign_damage,
                    eye,
                    input.direction(),
                    bodies
                        .iter()
                        .filter(|b| {
                            b.id != id
                                && !self.allies(id, b.id)
                                && self.seats.get(&b.id).is_some_and(|v| {
                                    v.r.hp > 0 && v.r.spawn_tick <= view && !self.shielded(&v.r)
                                })
                        })
                        .cloned(),
                )
            } else {
                None
            };
            let seat = self.seats.get_mut(&id).unwrap();
            let bot = seat.bot;
            let opponent = seat.mind.opponent();
            let target = seat.mind.target();
            // Nobody dies: a rider on foot has no weapon.
            let unarmed = self.twists.is_some_and(Twists::nobody_dies) && seat.r.kit.foot_ticks > 0;
            let tier = if breakaway {
                seat.gear
                    .get_or_insert_default()
                    .tier(&seat.r, tick, self.schema)
            } else {
                LaserTier::Classic
            };
            if !unarmed
                && seat.zap.is_some()
                && input.buttons & FIRE != 0
                && seat.r.kit.handheld() == Weapon::Zap
            {
                zap_firing.push(id);
            }
            // v71: the Golden Goose lays when fired.
            if !unarmed
                && input.buttons & FIRE != 0
                && seat.r.kit.handheld() == Weapon::Goose
                && seat.r.kit.foot_ticks == 0
            {
                layers.push(id);
            }
            if let Some(shot) = (!unarmed)
                .then(|| {
                    // Basic training's Rookie has Laser Eyes only: no sling
                    // stands in for them below a trot.
                    let mut input = input;
                    if trainer
                        && bot
                        && tier == LaserTier::Cold
                        && seat.r.kit.handheld() == Weapon::Laser
                    {
                        input.buttons &= !FIRE;
                    }
                    weapons::trigger(
                        id,
                        &mut seat.r,
                        input,
                        tick,
                        seat.seen,
                        close,
                        self.schema,
                        tier,
                    )
                })
                .flatten()
            {
                if bot && self.team(id).is_some() {
                    self.team_audit.bot_shots += 1;
                    if self.allies(id, opponent)
                        || self.ally_in_line(id, shot.eye, shot.dir, target, 20., 0.)
                    {
                        self.team_audit.bot_shots_at_teammates += 1;
                    }
                }
                shots.push(shot);
            }
        }
        for shot in shots {
            self.shoot(shot);
        }
        self.zap_upkeep(&zap_firing);
        if (18..22).contains(&self.schema) {
            rider_contact::resolve(self.rules.map, &mut self.seats, &mut []);
        }
        self.advance_field();
        if !self.rules.practice {
            self.mischief();
            self.interact(&jumps);
            self.joust();
            self.string_bunting();
            self.run_breakaway();
            self.ride_for_metres();
            self.goose_upkeep(&layers);
        }
        if self.schema >= 22 {
            // A remount places the rider at the saddle and changes their body size.
            rider_contact::resolve(self.rules.map, &mut self.seats, &mut self.field.objects);
        }
        self.advance_cake();
        if target_practice
            && self
                .seats
                .values()
                .filter(|seat| seat.bot)
                .all(|seat| seat.r.hp == 0)
        {
            self.outcome = self
                .seats
                .iter()
                .find_map(|(&id, seat)| (!seat.bot).then_some(id));
            self.standings_changed = self.outcome.is_some();
        }
        if let Some(target) = self.team_target() {
            let (mint, copper) = self.team_scores();
            if !self.rules.practice
                && (self.started.is_some_and(|t| tick - t >= MATCH_TICKS)
                    || mint.max(copper) >= i32::from(target))
            {
                // The outcome names the top rider on the winning side, or the
                // top rider overall in a draw. Clients read the result from
                // the team totals in the standings.
                let winner = match mint.cmp(&copper) {
                    std::cmp::Ordering::Greater => Some(Team::Mint),
                    std::cmp::Ordering::Less => Some(Team::Copper),
                    std::cmp::Ordering::Equal => None,
                };
                self.standings_changed = true;
                self.outcome = self
                    .seats
                    .iter()
                    .filter(|(id, _)| winner.is_none() || self.team(**id) == winner)
                    .max_by_key(|(id, s)| (s.r.score, std::cmp::Reverse(**id)))
                    .map(|(&id, _)| id);
            }
        } else if self.cake_state().is_some() {
            // King of the Cake: frags never end the match.
            if let Some(winner) = self.cake_outcome() {
                self.standings_changed = true;
                self.outcome = Some(winner);
            }
        } else if !self.rules.practice
            && (self.started.is_some_and(|t| tick - t >= MATCH_TICKS)
                || self.seats.values().any(|s| s.r.score >= self.frag_target()))
        {
            self.standings_changed = true;
            self.outcome = self
                .seats
                .iter()
                .max_by_key(|(id, s)| (s.r.score, std::cmp::Reverse(**id)))
                .map(|(&id, _)| id);
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AimTarget {
    Rider(u64),
    LooseBird(u32),
}

pub struct PrimarySight {
    pub weapon: Weapon,
    pub direction: Vec3,
    pub point: Vec3,
    pub target: Option<AimTarget>,
}

impl Snapshot {
    /// Spawn protection left for this rider as a fraction of the full two
    /// seconds, from v39. `None` when unprotected.
    pub fn spawn_shield(&self) -> Option<f32> {
        let left = shield_left(&self.own, self.tick, self.version);
        (self.version >= SADDLE_RESPAWN_VERSION && !self.practice && left > 0)
            .then(|| left as f32 / SPAWN_SHIELD_TICKS as f32)
    }
    /// What this rider would fire now, as the server's trigger decides it.
    pub fn in_hand(&self) -> Weapon {
        let cold = self.version >= WEAPONS_VERSION
            && self.own.kit.foot_ticks == 0
            && self
                .breakaway
                .is_some_and(|b| !b.beam && self.own.speed() < breakaway::PULSE_SPEED);
        self.own.kit.in_hand(cold)
    }

    /// The head is down for a charged joust: the view holds still (v68).
    pub fn charging(&self) -> bool {
        self.version >= WEAPONS_VERSION && self.couched && self.own.kit.foot_ticks == 0
    }

    fn assisted_peck(&self, aim: Vec3) -> Option<Vec3> {
        // From v68 the trigger no longer turns into a peck.
        if self.version >= WEAPONS_VERSION
            || self.version < 18
            || self.own.hp <= 0
            || self.own.kit.foot_ticks != 0
            || self.in_hand() != Weapon::Laser
        {
            return None;
        }
        self.arena
            .close_peck(self.own.eye(), aim, &self.others, self.id, &self.allies)
    }

    pub fn primary_pecks(&self, aim: Vec3) -> bool {
        self.assisted_peck(aim).is_some()
    }

    /// Test the finite camera-to-marker segment against the visible combatants.
    pub fn actor_blocks_view(&self, camera: Vec3, marker: Vec3) -> bool {
        let delta = marker - camera;
        let Some(direction) = delta.try_normalize() else {
            return false;
        };
        let distance = delta.length();
        self.others.iter().any(|r| {
            r.id != self.id
                && r.hp > 0
                && r.sight_intersection(camera, direction)
                    .is_some_and(|hit| hit < distance)
        }) || companion::intersect(
            self.arena
                .objects
                .iter()
                .filter(|o| o.kind.is_bird())
                .map(|o| (o.id, unpack(o.xyz))),
            camera,
            direction,
            distance,
            0.,
        )
        .is_some()
    }

    /// Sightline from this rendered frame. Launched projectiles can drift in flight.
    pub fn primary_sight(&self, aim: Vec3) -> PrimarySight {
        let (weapon, line) = self
            .assisted_peck(aim)
            .map_or((self.in_hand(), aim), |line| (Weapon::Peck, line));
        let hit = weapons::fire_line(
            (self.arena.map, self.tick),
            &self.arena.sign_damage,
            self.own.eye(),
            line,
            weapon,
            // A rider with spawn protection does not stop the shot (v39).
            self.others
                .iter()
                .filter(|r| r.id != self.id && r.hp > 0 && !r.motion.shielded())
                .map(Remote::hit_body),
            self.arena
                .objects
                .iter()
                .filter(|o| self.version >= 19 && o.kind.is_bird())
                .map(|o| (o.id, unpack(o.xyz))),
        );
        PrimarySight {
            weapon,
            direction: line,
            point: hit.end,
            target: hit.target,
        }
    }
}
impl ArenaView {
    fn close_peck(
        &self,
        eye: Vec3,
        aim: Vec3,
        others: &[Remote],
        own_id: u64,
        allies: &[u64],
    ) -> Option<Vec3> {
        weapons::peck_line(
            self.map,
            &self.sign_damage,
            eye,
            aim,
            others
                .iter()
                .filter(|o| {
                    o.hp > 0 && o.id != own_id && !allies.contains(&o.id) && !o.motion.shielded()
                })
                .map(Remote::hit_body),
        )
    }
    pub fn sight_limit(&self, eye: Vec3, direction: Vec3, range: f32) -> f32 {
        let wall = self
            .map
            .trace(eye, direction * range, 0., 0.)
            .map_or(range, |(t, _)| range * t);
        weapons::sign_intersection(self.map, &self.sign_damage, eye, direction, wall)
            .map_or(wall, |(_, distance)| distance)
    }
}
fn hit_height(crouched: bool, mounted: bool) -> f32 {
    if crouched {
        1.1
    } else if mounted {
        HEIGHT
    } else {
        1.5
    }
}
fn ray_capsule(eye: Vec3, dir: Vec3, b: &HitBody) -> Option<f32> {
    sphere_cast(eye, dir, b, 0.)
}
fn sphere_cast(eye: Vec3, dir: Vec3, b: &HitBody, projectile_radius: f32) -> Option<f32> {
    let radius = RADIUS + projectile_radius;
    let p = eye - b.pos;
    if (p - Vec3::Y * p.y.clamp(RADIUS, b.height - RADIUS)).length_squared() <= radius * radius {
        return Some(0.);
    }
    let a = dir.x * dir.x + dir.z * dir.z;
    let q = p.x * dir.x + p.z * dir.z;
    let disc = q * q - a * (p.x * p.x + p.z * p.z - radius * radius);
    let mut best = f32::INFINITY;
    if a > 0.00001 && disc >= 0. {
        let t = (-q - libm::sqrtf(disc)) / a;
        let h = p.y + t * dir.y;
        if t >= 0. && h >= RADIUS && h <= b.height - RADIUS {
            best = t;
        }
    }
    for h in [RADIUS, b.height - RADIUS] {
        let rel = p - Vec3::Y * h;
        let q = rel.dot(dir);
        let disc = q * q - rel.length_squared() + radius * radius;
        if disc >= 0. {
            let t = -q - libm::sqrtf(disc);
            if t >= 0. {
                best = best.min(t);
            }
        }
    }
    best.is_finite().then_some(best)
}
impl Authority for Game {
    fn init(config: &[u8], seed: u64) -> Result<Self, AuthorityError> {
        let rules: Rules = decode(config, 128)
            .ok_or_else(|| AuthorityError::new(ErrorCode::InvalidConfig, "match settings"))?;
        Self::from_recorded_rules(rules, seed, VERSION)
    }
    fn on_event(&mut self, time: Time, event: Event) -> Result<Vec<Command>, AuthorityError> {
        if time != Time::at_tick(self.tick_no as u64 + 1, HZ)? {
            return Err(AuthorityError::fault("event tick"));
        }
        match event {
            Event::Joined(p) if self.seats.len() < self.rules.seats as usize => {
                self.standings_changed = true;
                if !self.seats.contains_key(&p.id.0) {
                    let seat = self.start_seat(p.id.0, false);
                    self.seats.insert(p.id.0, seat);
                    self.joined.push(p.id.0);
                }
            }
            Event::Joined(p) => {
                return Ok(vec![Command::Disconnect {
                    player: p.id,
                    reason: "room full".into(),
                }]);
            }
            Event::Left { player, .. } => {
                self.seats.remove(&player.0);
                if self.schema >= 19 {
                    self.field
                        .objects
                        .retain(|o| !o.kind.is_bird() || o.owner != player.0);
                }
                self.standings_changed = true;
                if self.seats.is_empty() {
                    self.started = None;
                    self.outcome = None;
                    self.history.clear();
                    self.field = Field::default();
                }
            }
            Event::Message {
                player,
                delivery: Delivery::Lossy,
                bytes,
            } => {
                if let Some(s) = self.seats.get_mut(&player.0)
                    && let Some(msg) = decode::<Inputs>(&bytes, 1024)
                    && msg.version == self.schema
                {
                    s.seen = s.seen.max(msg.received.min(s.sent));
                    let mut slot_mask = 7;
                    if self.schema >= 35 {
                        slot_mask |= ANALOG_MOVEMENT;
                    }
                    if self.schema >= ARENA_CONTROL_VERSION {
                        slot_mask |= ARENA_MOVEMENT;
                    }
                    for i in msg.frames {
                        if i.seq > s.last.seq
                            && i.seq <= s.last.seq.saturating_add(180)
                            && i.slot & !slot_mask == 0
                            && i.equipment_slot()
                                <= if self.schema >= WEAPONS_VERSION {
                                    // The slingshot's own slot.
                                    Loadout::SLING_SLOT + 1
                                } else if self.schema >= INVENTORY_VERSION {
                                    4
                                } else {
                                    3
                                }
                        {
                            s.pending.insert(i.seq, i);
                        }
                    }
                    if s.due == 0 {
                        s.due = self.tick_no + 2;
                    }
                }
            }
            Event::Message { .. } | Event::Control(_) => {}
        }
        Ok(Vec::new())
    }
    fn tick(&mut self, time: Time) -> Result<Vec<Command>, AuthorityError> {
        self.tick_with_snapshots(time, |_, _| true)
    }
    fn checkpoint(&self) -> Result<Vec<u8>, AuthorityError> {
        let b = encode(self);
        if b.len() > MAX_CHECKPOINT_BYTES {
            return Err(AuthorityError::fault("checkpoint budget"));
        }
        Ok(b)
    }
    fn state_hash(&self) -> Result<[u8; 32], AuthorityError> {
        checkpoint_hash(&self.checkpoint()?)
    }
    fn restore(config: &[u8], bytes: &[u8]) -> Result<Self, AuthorityError> {
        let game: Self = decode(bytes, MAX_CHECKPOINT_BYTES as u64)
            .ok_or_else(|| AuthorityError::new(ErrorCode::InvalidCheckpoint, "checkpoint"))?;
        let mut game = game;
        game.rules.mode = game.mode();
        // The checkpoint keeps the pre-v38 rules layout; the mode and, from
        // v44, the twists travel in their own fields.
        game.rules.twists = game.twists.unwrap_or_default();
        if game.schema != VERSION || encode(&game.rules) != config {
            return Err(AuthorityError::new(
                ErrorCode::InvalidCheckpoint,
                "config mismatch",
            ));
        }
        Ok(game)
    }
}

#[cfg(test)]
#[path = "arena_control_tests.rs"]
mod arena_control_tests;
#[cfg(test)]
#[path = "arena_golden_tests.rs"]
mod arena_golden_tests;
#[cfg(test)]
#[path = "arena_v69_tests.rs"]
mod arena_v69_tests;
#[cfg(test)]
#[path = "breakaway_tests.rs"]
mod breakaway_tests;
#[cfg(test)]
#[path = "bunting_tests.rs"]
mod bunting_tests;
#[cfg(test)]
#[path = "cake_tests.rs"]
mod cake_tests;
#[cfg(test)]
#[path = "combat_tests.rs"]
mod combat_tests;
#[cfg(test)]
#[path = "field_tests.rs"]
mod field_tests;
#[cfg(test)]
#[path = "furthest_tests.rs"]
mod furthest_tests;
#[cfg(test)]
#[path = "gauge_tests.rs"]
mod gauge_tests;
#[cfg(test)]
#[path = "joust_tests.rs"]
mod joust_tests;
#[cfg(test)]
#[path = "mischief_tests.rs"]
mod mischief_tests;
#[cfg(test)]
#[path = "mover_tests.rs"]
mod mover_tests;
#[cfg(test)]
#[path = "nobody_dies_tests.rs"]
mod nobody_dies_tests;
#[cfg(test)]
#[path = "round_11_tests.rs"]
mod round_11_tests;
#[cfg(test)]
#[path = "round_12_tests.rs"]
mod round_12_tests;
#[cfg(test)]
#[path = "round_13_tests.rs"]
mod round_13_tests;
#[cfg(test)]
#[path = "team_tests.rs"]
mod team_tests;
#[cfg(test)]
#[path = "zap_tests.rs"]
mod zap_tests;
