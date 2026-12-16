//! Kill records: who fragged or unseated whom, how, and the medals a rider
//! earns from them. The authority writes the records; clients and the replay
//! viewer derive the feed and the medals from the same list.
use crate::{HZ, Rider, VERSION, Weapon, decode, encode};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

/// Records the authority keeps and resends after each new one. A client
/// that misses a message recovers every record still inside this window.
pub const KILL_WINDOW: usize = 16;
/// Prefix of the reliable kill-feed message. It differs from the standings
/// page, the seat reply and the other tagged reliable messages.
pub const KILL_FEED_TAG: &[u8] = b"PECKKIL";
/// Frags by one rider no further apart than this chain into a multi-frag.
pub const MULTI_FRAG_TICKS: u32 = 4 * HZ;
/// Killer ground speed, in metres per second, for Speed Demon.
pub const SPEED_DEMON: f32 = 30.;
/// Killer-to-victim distance, in metres, for Long Shot.
pub const LONG_SHOT: f32 = 45.;
/// Clear drop below an airborne killer. A plain jump peaks lower than this,
/// so the flag marks flaps, ledges and launches rather than every stride.
pub const AIRBORNE_HEIGHT: f32 = 1.75;

pub mod kill_flags {
    /// The victim was knocked off the ostrich rather than eliminated.
    pub const UNSEAT: u8 = 1;
    /// A peck that closed at buck speed.
    pub const FAST_PECK: u8 = 2;
    /// An egg that struck the victim rather than splashing nearby.
    pub const DIRECT_EGG: u8 = 4;
    /// The killer was high off the ground (see [`super::AIRBORNE_HEIGHT`]).
    pub const AIRBORNE: u8 = 8;
    /// The killer was on foot.
    pub const ON_FOOT: u8 = 16;
    /// The victim was carrying the cake and dropped it (King of the Cake, v40).
    pub const CAKE: u8 = 32;
    /// A joust: a lowered beak threw the victim (v48).
    pub const JOUST: u8 = 64;
    /// A line of bunting threw the victim; the killer set it (v49).
    pub const TRAP: u8 = 128;
    pub const ALL: u8 = UNSEAT | FAST_PECK | DIRECT_EGG | AIRBORNE | ON_FOOT | CAKE | JOUST | TRAP;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KillRecord {
    /// Match-wide sequence number, counting frags and unseats together.
    pub seq: u32,
    pub tick: u32,
    pub killer: u64,
    pub victim: u64,
    /// Character indices, so names survive a rider leaving the roster.
    pub killer_rider: u8,
    pub victim_rider: u8,
    pub weapon: Weapon,
    pub flags: u8,
    /// Killer ground speed in tenths of a metre per second.
    pub speed: u16,
    /// Killer-to-victim distance in tenths of a metre.
    pub distance: u16,
}

impl KillRecord {
    pub(crate) fn between(
        tick: u32,
        (killer, k): (u64, &Rider),
        (victim, v): (u64, &Rider),
        weapon: Weapon,
        mut flags: u8,
    ) -> Self {
        if k.kit.foot_ticks > 0 {
            flags |= kill_flags::ON_FOOT;
        }
        let tenths = |x: f32| (x * 10.).round().clamp(0., f32::from(u16::MAX)) as u16;
        Self {
            seq: 0,
            tick,
            killer,
            victim,
            killer_rider: crate::Appearance::unpack(k.livery).rider as u8,
            victim_rider: crate::Appearance::unpack(v.livery).rider as u8,
            weapon,
            flags,
            speed: tenths(k.speed()),
            distance: tenths(k.pos.distance(v.pos)),
        }
    }
    pub fn is_frag(&self) -> bool {
        self.flags & kill_flags::UNSEAT == 0
    }
    /// A moving obstacle threw or killed the victim (v68). Nobody scored:
    /// the record names the victim as its own killer and is never a frag.
    pub fn by_obstacle(&self) -> bool {
        self.weapon == Weapon::Hazard
    }
    /// A Zap Cannon that blew up in its rider's hands (v71): the rider is
    /// named twice and nobody scores.
    pub(crate) fn backfire(tick: u32, (rider, r): (u64, &Rider)) -> Self {
        Self::between(
            tick,
            (rider, r),
            (rider, r),
            Weapon::Zap,
            kill_flags::UNSEAT,
        )
    }
    /// The Zap Cannon of the record's rider went bang (v71).
    pub fn backfired(&self) -> bool {
        self.weapon == Weapon::Zap && self.killer == self.victim
    }
    /// The call of the golden egg's landing (v71): no rider at all.
    pub(crate) fn goose_landed(tick: u32) -> Self {
        Self {
            seq: 0,
            tick,
            killer: 0,
            victim: 0,
            killer_rider: 0,
            victim_rider: 0,
            weapon: Weapon::Goose,
            flags: kill_flags::UNSEAT,
            speed: 0,
            distance: 0,
        }
    }
    /// "THE GOLDEN GOOSE HAS LANDED" (v71).
    pub fn goose_landing(&self) -> bool {
        self.weapon == Weapon::Goose && self.killer == 0 && self.victim == 0
    }
    /// A line of the feed nobody scored or lost by a rival's hand: an
    /// obstacle's blow, a Zap Cannon's backfire or the Golden Goose's landing.
    pub fn notice(&self) -> bool {
        self.by_obstacle() || self.backfired() || self.goose_landing()
    }
    /// An obstacle's record of `victim`, thrown or killed by a `kind`.
    pub(crate) fn obstacle(
        tick: u32,
        (victim, v): (u64, &Rider),
        kind: crate::movers::MoverKind,
    ) -> Self {
        Self {
            // No distance to a killer: the field says what struck.
            distance: kind as u16,
            ..Self::between(
                tick,
                (victim, v),
                (victim, v),
                Weapon::Hazard,
                kill_flags::UNSEAT,
            )
        }
    }
    /// Which kind of obstacle an obstacle's record is of.
    pub fn obstacle_kind(&self) -> Option<crate::movers::MoverKind> {
        use crate::movers::MoverKind::*;
        self.by_obstacle()
            .then(|| {
                [Boulder, Log, Gate, Sail, Snowball, WreckingBall, Ice, Oil]
                    .get(usize::from(self.distance))
                    .copied()
            })
            .flatten()
    }
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    pub fn killer_speed(&self) -> f32 {
        f32::from(self.speed) / 10.
    }
    pub fn distance(&self) -> f32 {
        f32::from(self.distance) / 10.
    }
}

/// The authority's bounded list of recent records. It is presentation output
/// and stays out of the checkpoint, so the simulation hash is unchanged.
#[derive(Clone, Default, Debug)]
pub(crate) struct KillTrail {
    next: u32,
    recent: VecDeque<KillRecord>,
}
impl KillTrail {
    pub(crate) fn push(&mut self, mut record: KillRecord) {
        record.seq = self.next;
        self.next = self.next.wrapping_add(1);
        if self.recent.len() == KILL_WINDOW {
            self.recent.pop_front();
        }
        self.recent.push_back(record);
    }
    pub(crate) fn recent(&self) -> impl Iterator<Item = &KillRecord> {
        self.recent.iter()
    }
    pub(crate) fn added_on(&self, tick: u32) -> bool {
        self.recent.back().is_some_and(|r| r.tick == tick)
    }
}

/// The reliable message that carries the authority's recent records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KillFeed {
    pub version: u8,
    pub records: Vec<KillRecord>,
}
impl KillFeed {
    pub fn new(records: impl IntoIterator<Item = KillRecord>) -> Self {
        Self {
            version: VERSION,
            records: records.into_iter().collect(),
        }
    }
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = KILL_FEED_TAG.to_vec();
        bytes.extend(encode(self));
        bytes
    }
    pub fn read(bytes: &[u8]) -> Option<Self> {
        let feed: Self = decode(bytes.strip_prefix(KILL_FEED_TAG)?, 1024)?;
        (feed.version == VERSION
            && feed.records.len() <= KILL_WINDOW
            && feed
                .records
                .windows(2)
                .all(|w| w[1].seq == w[0].seq.wrapping_add(1) && w[1].tick >= w[0].tick)
            && feed
                .records
                .iter()
                // From v49 every flag bit has a meaning, so any flags are valid.
                // Only a notice names one rider twice (or none, as 0).
                .all(|r| (r.killer == r.victim) == r.notice()))
        .then_some(feed)
    }
}

/// Every record a client has seen this match, in sequence order.
#[derive(Clone, Default, Debug)]
pub struct KillLog {
    records: Vec<KillRecord>,
}
impl KillLog {
    /// A ten-minute match produces a few hundred records at most.
    pub const LIMIT: usize = 4096;
    /// Insert records not yet held. Re-delivered records are ignored.
    pub fn merge(&mut self, incoming: impl IntoIterator<Item = KillRecord>) {
        for record in incoming {
            match self.records.binary_search_by_key(&record.seq, |r| r.seq) {
                Ok(_) => {}
                Err(at) if self.records.len() < Self::LIMIT => self.records.insert(at, record),
                Err(_) => {}
            }
        }
    }
    pub fn records(&self) -> &[KillRecord] {
        &self.records
    }
    /// Records up to and including `tick`, for a replay playhead.
    pub fn until(&self, tick: u32) -> &[KillRecord] {
        &self.records[..self.records.partition_point(|r| r.tick <= tick)]
    }
    pub fn clear(&mut self) {
        self.records.clear();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Medal {
    FirstBlood,
    DoubleFrag,
    TripleFrag,
    Revenge,
    SpeedDemon,
    LongShot,
    Airborne,
    PeckFinish,
    Comeback,
    /// Unseated or fragged the cake carrier, knocking the cake loose.
    CakeThief,
}
impl Medal {
    pub const ALL: [Self; 10] = [
        Self::FirstBlood,
        Self::DoubleFrag,
        Self::TripleFrag,
        Self::Revenge,
        Self::SpeedDemon,
        Self::LongShot,
        Self::Airborne,
        Self::PeckFinish,
        Self::Comeback,
        Self::CakeThief,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::FirstBlood => "First Blood",
            Self::DoubleFrag => "Double Frag",
            Self::TripleFrag => "Triple Frag",
            Self::Revenge => "Revenge",
            Self::SpeedDemon => "Speed Demon",
            Self::LongShot => "Long Shot",
            Self::Airborne => "Airborne",
            Self::PeckFinish => "Peck Finish",
            Self::Comeback => "Comeback",
            Self::CakeThief => "Cake Thief",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MedalAward {
    pub seq: u32,
    pub tick: u32,
    pub medal: Medal,
    /// Frags in the current chain, for multi-frag medals.
    pub chain: u8,
}
impl MedalAward {
    pub fn label(&self) -> String {
        if self.medal == Medal::TripleFrag && self.chain > 3 {
            format!("Frag Chain ×{}", self.chain)
        } else {
            self.medal.name().to_owned()
        }
    }
}

/// Medals `rider` earned from `records`, in award order. The records must be
/// in sequence order. First Blood needs every record from the first one.
pub fn medals(records: &[KillRecord], rider: u64) -> Vec<MedalAward> {
    let mut awards = Vec::new();
    let mut contiguous = true;
    let mut previous: Option<u32> = None;
    let mut any_frag = false;
    let mut chain: Option<(u32, u8)> = None;
    let mut nemesis = None;
    for r in records {
        contiguous &= match previous {
            None => r.seq == 0,
            Some(seq) => r.seq == seq.wrapping_add(1),
        };
        previous = Some(r.seq);
        // Cake Thief counts an unseat as well as a frag: either knocks the
        // cake loose.
        if r.killer == rider && r.has(kill_flags::CAKE) {
            awards.push(MedalAward {
                seq: r.seq,
                tick: r.tick,
                medal: Medal::CakeThief,
                chain: 1,
            });
        }
        if !r.is_frag() {
            continue;
        }
        let first = !any_frag && contiguous;
        any_frag = true;
        if r.victim == rider {
            nemesis = Some(r.killer);
            // A death ends the multi-frag chain: the next life starts afresh.
            chain = None;
            continue;
        }
        if r.killer != rider {
            continue;
        }
        let mut award = |medal, chain| {
            awards.push(MedalAward {
                seq: r.seq,
                tick: r.tick,
                medal,
                chain,
            })
        };
        if first {
            award(Medal::FirstBlood, 1);
        }
        let count = match chain {
            Some((tick, count)) if r.tick.saturating_sub(tick) <= MULTI_FRAG_TICKS => {
                count.saturating_add(1)
            }
            _ => 1,
        };
        chain = Some((r.tick, count));
        match count {
            2 => award(Medal::DoubleFrag, 2),
            3.. => award(Medal::TripleFrag, count),
            _ => {}
        }
        if nemesis == Some(r.victim) {
            nemesis = None;
            award(Medal::Revenge, count);
        }
        if r.killer_speed() >= SPEED_DEMON {
            award(Medal::SpeedDemon, count);
        }
        if r.distance() >= LONG_SHOT {
            award(Medal::LongShot, count);
        }
        if r.has(kill_flags::AIRBORNE) {
            award(Medal::Airborne, count);
        }
        if r.weapon == Weapon::Peck {
            award(Medal::PeckFinish, count);
        }
        if r.has(kill_flags::ON_FOOT) {
            award(Medal::Comeback, count);
        }
    }
    awards
}

/// Medal totals for a results card, in display order.
pub fn medal_tally(awards: &[MedalAward]) -> Vec<(Medal, u32)> {
    Medal::ALL
        .into_iter()
        .filter_map(|medal| {
            let count = awards.iter().filter(|a| a.medal == medal).count() as u32;
            (count > 0).then_some((medal, count))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const ME: u64 = 1;
    fn frag(seq: u32, tick: u32, killer: u64, victim: u64) -> KillRecord {
        KillRecord {
            seq,
            tick,
            killer,
            victim,
            killer_rider: 0,
            victim_rider: 1,
            weapon: Weapon::Laser,
            flags: 0,
            speed: 120,
            distance: 150,
        }
    }
    fn medals_of(records: &[KillRecord]) -> Vec<Medal> {
        medals(records, ME).into_iter().map(|a| a.medal).collect()
    }

    #[test]
    fn first_blood_needs_the_first_frag_of_a_complete_log() {
        assert_eq!(medals_of(&[frag(0, 90, ME, 2)]), [Medal::FirstBlood]);
        // Someone else drew first blood.
        assert!(medals_of(&[frag(0, 90, 3, 2), frag(1, 900, ME, 2)]).is_empty());
        // An earlier unseat does not count as a frag.
        let mut unseat = frag(0, 60, 3, 2);
        unseat.flags = kill_flags::UNSEAT;
        assert_eq!(
            medals_of(&[unseat, frag(1, 900, ME, 2)]),
            [Medal::FirstBlood]
        );
        // A log that misses its start can't prove the frag came first.
        assert!(medals_of(&[frag(4, 900, ME, 2)]).is_empty());
    }

    #[test]
    fn double_frag_needs_two_frags_within_four_seconds() {
        let close = [frag(0, 10, 3, 4), frag(1, 100, ME, 2), frag(2, 340, ME, 3)];
        assert_eq!(medals_of(&close), [Medal::DoubleFrag]);
        let apart = [frag(0, 10, 3, 4), frag(1, 100, ME, 2), frag(2, 341, ME, 3)];
        assert!(medals_of(&apart).is_empty());
        // Two victims of one blast chain on the same tick.
        let blast = [frag(0, 10, 3, 4), frag(1, 100, ME, 2), frag(2, 100, ME, 3)];
        assert_eq!(medals_of(&blast), [Medal::DoubleFrag]);
    }

    #[test]
    fn dying_ends_the_multi_frag_chain() {
        let records = [
            frag(0, 100, 7, 8),
            frag(1, 110, ME, 2),
            frag(2, 130, 3, ME),
            frag(3, 170, ME, 4),
            frag(4, 200, ME, 5),
        ];
        // Two frags 60 ticks apart either side of a death: no Double Frag.
        // The two after the respawn still chain.
        let multi: Vec<_> = medals(&records, ME)
            .into_iter()
            .filter(|a| matches!(a.medal, Medal::DoubleFrag | Medal::TripleFrag))
            .map(|a| (a.seq, a.chain))
            .collect();
        assert_eq!(multi, [(4, 2)]);
    }

    #[test]
    fn triple_frag_continues_the_chain_and_counts_it() {
        let records = [
            frag(0, 10, 3, 4),
            frag(1, 100, ME, 2),
            frag(2, 300, ME, 3),
            frag(3, 500, ME, 4),
            frag(4, 700, ME, 5),
        ];
        let awards = medals(&records, ME);
        let chain: Vec<_> = awards.iter().map(|a| (a.medal, a.chain)).collect();
        assert_eq!(
            chain,
            [
                (Medal::DoubleFrag, 2),
                (Medal::TripleFrag, 3),
                (Medal::TripleFrag, 4)
            ]
        );
        assert_eq!(awards[1].label(), "Triple Frag");
        assert_eq!(awards[2].label(), "Frag Chain ×4");
    }

    #[test]
    fn revenge_targets_the_rider_who_last_fragged_you() {
        let records = [
            frag(0, 10, 3, 4),
            frag(1, 100, 2, ME),
            frag(2, 200, 5, ME),
            // Rider 2 is no longer the most recent attacker.
            frag(3, 900, ME, 2),
            frag(4, 1800, ME, 5),
            // Revenge is earned once per fragging.
            frag(5, 2700, ME, 5),
        ];
        let awards = medals(&records, ME);
        assert_eq!(awards.len(), 1);
        assert_eq!((awards[0].seq, awards[0].medal), (4, Medal::Revenge));
    }

    #[test]
    fn speed_demon_starts_at_thirty_metres_per_second() {
        let mut fast = frag(1, 100, ME, 2);
        fast.speed = 300;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), fast]), [Medal::SpeedDemon]);
        fast.speed = 299;
        assert!(medals_of(&[frag(0, 1, 3, 4), fast]).is_empty());
    }

    #[test]
    fn long_shot_starts_at_forty_five_metres() {
        let mut far = frag(1, 100, ME, 2);
        far.distance = 450;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), far]), [Medal::LongShot]);
        far.distance = 449;
        assert!(medals_of(&[frag(0, 1, 3, 4), far]).is_empty());
    }

    #[test]
    fn airborne_peck_finish_and_comeback_follow_the_record() {
        let mut air = frag(1, 100, ME, 2);
        air.flags = kill_flags::AIRBORNE;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), air]), [Medal::Airborne]);
        let mut peck = frag(1, 100, ME, 2);
        peck.weapon = Weapon::Peck;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), peck]), [Medal::PeckFinish]);
        let mut foot = frag(1, 100, ME, 2);
        foot.flags = kill_flags::ON_FOOT;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), foot]), [Medal::Comeback]);
    }

    #[test]
    fn unseats_and_other_riders_frags_earn_nothing() {
        let mut unseat = frag(1, 100, ME, 2);
        unseat.flags = kill_flags::UNSEAT | kill_flags::AIRBORNE;
        unseat.weapon = Weapon::Peck;
        assert!(medals_of(&[frag(0, 1, 3, 4), unseat]).is_empty());
        let mut other = frag(1, 100, 3, 2);
        other.weapon = Weapon::Peck;
        assert!(medals_of(&[frag(0, 1, 3, 4), other]).is_empty());
        let tally = medal_tally(&medals(&[frag(0, 1, ME, 4), frag(1, 2, ME, 5)], ME));
        assert_eq!(tally, [(Medal::FirstBlood, 1), (Medal::DoubleFrag, 1)]);
    }

    #[test]
    fn knocking_the_cake_loose_earns_cake_thief_by_frag_or_unseat() {
        let mut unseat = frag(1, 100, ME, 2);
        unseat.flags = kill_flags::UNSEAT | kill_flags::CAKE;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), unseat]), [Medal::CakeThief]);
        let mut finish = frag(1, 100, ME, 2);
        finish.flags = kill_flags::CAKE;
        assert_eq!(medals_of(&[frag(0, 1, 3, 4), finish]), [Medal::CakeThief]);
        // Someone else's steal earns nothing here.
        let mut other = frag(1, 100, 3, 2);
        other.flags = kill_flags::CAKE;
        assert!(medals_of(&[frag(0, 1, 3, 4), other]).is_empty());
        assert_eq!(Medal::CakeThief.name(), "Cake Thief");
    }

    #[test]
    fn a_full_window_fits_one_reliable_message_and_validates() {
        let records: Vec<_> = (0..KILL_WINDOW as u32)
            .map(|n| {
                let mut r = frag(n + 40, 100 + n, u64::MAX - 1, u64::MAX);
                r.flags = kill_flags::ALL;
                r.weapon = Weapon::Sling;
                r
            })
            .collect();
        let bytes = KillFeed::new(records.clone()).to_bytes();
        assert!(bytes.len() <= 1024, "{} bytes", bytes.len());
        assert_eq!(KillFeed::read(&bytes).unwrap().records, records);
        let mut gap = records.clone();
        gap.remove(3);
        assert!(KillFeed::read(&KillFeed::new(gap).to_bytes()).is_none());
        assert!(KillFeed::read(&bytes[1..]).is_none());
        let mut log = KillLog::default();
        log.merge(records[4..].iter().copied());
        log.merge(records.iter().copied());
        assert_eq!(log.records(), &records[..]);
        assert_eq!(log.until(104).len(), 5);
    }
}
