//! Cues the riding HUD, the scene and the sound share, read from the latest
//! snapshot: the slipstream you ride in (v58) and a lowered beak coming at
//! you (the joust). Presentation only; the rules never read them.
use glam::Vec3;
use peck_session::{Remote, Snapshot, Wake, in_slipstream};

/// Whether `s` has the slipstream at all: Breakaway riding from rules v58,
/// outside practice and the Gallery.
fn slipstream_rules(s: &Snapshot) -> bool {
    s.version >= peck_session::ROUND_11_VERSION
        && s.breakaway.is_some()
        && s.gallery.is_none()
        && !s.practice
}

/// Whether you ride a wake now. From v60 the authority says so
/// ([`Snapshot::drafting`]), counting rivals the snapshot leaves out (behind
/// a wall); before, the client's own test over the riders it carries.
pub fn drafting(s: &Snapshot) -> bool {
    if s.version >= peck_session::ROUND_13_VERSION {
        slipstream_rules(s) && s.own.dead == 0 && s.drafting
    } else {
        slipstream(s).is_some()
    }
}

/// The rival whose wake you ride now, when the snapshot carries them, by
/// the rules' own test ([`in_slipstream`]) on the same rounded rider data
/// the authority reads. Whether you draft at all is [`drafting`].
pub fn slipstream(s: &Snapshot) -> Option<&Remote> {
    if !slipstream_rules(s)
        || s.own.dead > 0
        || (s.version >= peck_session::ROUND_13_VERSION && !s.drafting)
    {
        return None;
    }
    s.others
        .iter()
        .filter(|o| o.id != s.id)
        .filter_map(|o| Wake::of(o).map(|w| (o, w)))
        .filter(|(_, w)| in_slipstream(&s.own, [*w]))
        .min_by(|(a, _), (b, _)| {
            let d = |o: &Remote| (o.position() - s.own.pos).length_squared();
            d(a).total_cmp(&d(b))
        })
        .map(|(o, _)| o)
}

/// How far out a lowered beak aimed at you is called.
pub const JOUST_WARN_RANGE: f32 = 45.;
/// The beak's line must point at you within this cosine (about 50 degrees):
/// wider than its reach, because the rider can still swing in.
const JOUST_WARN_AIM: f32 = 0.65;
/// The joust's front cone (`FRONT` in peck-core's joust): a lowered beak
/// throws a rider anywhere inside it.
const JOUST_FRONT: f32 = 0.5;
/// A rival lined up on you with the beak still up is called inside this
/// time to contact: the beak goes down in a quarter second
/// ([`peck_session::COUCH_TICKS`]), so a joust can follow. From v60 bots
/// lower the beak about a second out, so the lowered beak carries the
/// warning and this thin arc is a last call for a rival at a gallop.
const LINED_UP_SECONDS: f32 = 1.2;
const LINED_UP_SECONDS_60: f32 = 0.5;
/// From v60 a lowered beak is called this long before the pass is due.
const DOWN_SECONDS_60: f32 = 1.6;
/// Lined up: the rival's nose points at you within this cosine (about 45
/// degrees): a bird swinging in to line you up.
const LINED_UP_AIM: f32 = 0.7;

/// A joust coming at you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoustThreat {
    pub id: u64,
    /// Where the rider is, game space.
    pub at: Vec3,
    /// Flat unit vector from you to them, game space.
    pub from: Vec3,
    pub distance: f32,
    /// The beak is down. Without it the rival is lined up on you at
    /// jousting speed, under a second away: the beak can drop any moment.
    pub down: bool,
    /// Under kills at a gallop or faster: this pass kills, not only throws.
    pub lethal: bool,
}

/// The jousts coming at you, mounted or on foot, most urgent first: each
/// rival with the beak down, at jousting speed,
/// within [`JOUST_WARN_RANGE`], pointed at you and closing, then each lined
/// up on you at jousting speed and under [`LINED_UP_SECONDS`] from reaching
/// you, nearest first.
pub fn joust_threats(s: &Snapshot) -> Vec<JoustThreat> {
    if !s.twists.joust_at(s.version) || s.practice || s.own.dead > 0 || s.own.hp <= 0 {
        return Vec::new();
    }
    let kills = s.twists.joust_kills(s.version);
    let mut threats: Vec<JoustThreat> = s
        .others
        .iter()
        .filter(|o| o.id != s.id && o.mounted && o.hp > 0 && !o.motion.shielded())
        .filter_map(|o| {
            let speed = f32::from(o.speed) / 7.;
            let gap = (s.own.pos - o.position()).with_y(0.);
            let distance = gap.length();
            // Alongside with the beak on you counts as coming, closing or not,
            // and a bird a little under a trot will be there in a moment.
            let reach = distance < peck_session::JOUST_REACH + 2.;
            let least = if reach {
                peck_session::JOUST_SPEED - 3.
            } else {
                peck_session::JOUST_SPEED
            };
            if speed < least || distance > JOUST_WARN_RANGE || distance < 0.01 {
                return None;
            }
            let toward = gap / distance;
            let a = f32::from(o.yaw) / 10430.378;
            let aim = Vec3::new(a.sin(), 0., a.cos()).dot(toward);
            let h = f32::from(o.heading) / 10430.378;
            let line = Vec3::new(h.sin(), 0., h.cos()) * speed;
            let closing = (line - s.own.vel.with_y(0.)).dot(toward);
            let down = o.motion.couched();
            let coming = if down {
                // Within reach, the joust's own front cone: a pass lands
                // anywhere it does, so the warning holds to contact.
                // From v60, at any range: a rival whose lowered beak points
                // elsewhere still throws whoever crosses its front.
                let cone = if reach || s.version >= peck_session::ROUND_13_VERSION {
                    JOUST_FRONT
                } else {
                    JOUST_WARN_AIM
                };
                // From v60 a lowered beak is called once the pass is due
                // within [`DOWN_SECONDS_60`]: bots lower it inside that.
                let due = s.version < peck_session::ROUND_13_VERSION
                    || (distance - peck_session::JOUST_REACH).max(0.) < closing * DOWN_SECONDS_60;
                aim > cone && (reach || (closing > 0. && due))
            } else if s.version >= peck_session::ROUND_13_VERSION {
                let contact = (distance - peck_session::JOUST_REACH).max(0.);
                speed >= peck_session::JOUST_KILL_SPEED
                    && aim > LINED_UP_AIM
                    && closing > 1.
                    && contact < closing * LINED_UP_SECONDS_60
            } else {
                let contact = (distance - peck_session::JOUST_REACH).max(0.);
                aim > LINED_UP_AIM
                    && (reach || (closing > 1. && contact < closing * LINED_UP_SECONDS))
            };
            coming.then_some(JoustThreat {
                id: o.id,
                at: o.position(),
                from: -toward,
                distance,
                down,
                lethal: kills && speed >= peck_session::JOUST_KILL_SPEED,
            })
        })
        .collect();
    threats.sort_by(|a, b| b.down.cmp(&a.down).then(a.distance.total_cmp(&b.distance)));
    threats
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{ArenaId, Game, KillLog, Rules, Twists, authority::*};

    fn standard(seed: u64, bots: u8, difficulty: u8) -> Game {
        Game::new(
            Rules {
                map: ArenaId::Coop,
                bots,
                difficulty,
                seats: 16,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            seed,
        )
    }

    fn step(game: &mut Game, tick: u32) {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
    }

    /// The SLIPSTREAM chip is on exactly when the rules draft the bird: the
    /// snapshot agrees with [`in_slipstream`] over every rider's wake, read
    /// as the authority reads them as the next tick begins. From v60 that
    /// includes wakes from riders the snapshot leaves out (behind walls):
    /// the authority's `drafting` bit carries them, so none go unseen. The
    /// rival shown in the scene ([`slipstream`]) is one the snapshot carries.
    #[test]
    fn the_slipstream_chip_matches_the_rules_tick_for_tick() {
        let mut game = standard(5, 8, 2);
        let ids: Vec<u64> = game.scores().map(|row| row.id).collect();
        let (mut on, mut unseen, mut hidden) = (0, 0, 0);
        for tick in 1..=180 * peck_session::HZ {
            step(&mut game, tick);
            for &id in &ids {
                let Some(frame) = game.snapshot(id) else {
                    continue;
                };
                let Some(rider) = game.rider(id) else {
                    continue;
                };
                let drafting: Vec<u64> = ids
                    .iter()
                    .filter(|&&o| o != id)
                    .filter(|&&o| {
                        game.rider(o)
                            .and_then(|r| Wake::of(&Remote::from_rider(o, r, frame.tick)))
                            .is_some_and(|w| in_slipstream(&rider, [w]))
                    })
                    .copied()
                    .collect();
                let truth = rider.dead == 0 && !drafting.is_empty();
                let chip = super::drafting(&frame);
                let carried = drafting
                    .iter()
                    .any(|o| frame.others.iter().any(|r| r.id == *o));
                if truth && !chip {
                    unseen += 1;
                }
                if truth && !carried {
                    hidden += 1;
                }
                assert_eq!(chip, truth, "rider {id} at tick {tick}");
                // The scene's rival is always one the snapshot carries.
                assert_eq!(slipstream(&frame).is_some(), truth && carried);
                on += usize::from(chip);
            }
        }
        println!(
            "chip on {on} rider-ticks, {hidden} of them in a wake the snapshot left out; \
             {unseen} unseen"
        );
        assert!(on > 300, "the bots rode some wakes: {on} ticks");
        assert_eq!(unseen, 0);
    }

    /// The joust arc sits on the side of the screen the rider is on: for
    /// warnings in a bot match, through the scene's own lens and the
    /// rider's view, the arc and the projected rider agree left or right.
    #[test]
    fn the_joust_arc_is_on_the_riders_side_of_the_screen() {
        let mut game = standard(7, 8, 1);
        let ids: Vec<u64> = game.scores().map(|row| row.id).collect();
        let lens = crate::scene::projection(90., 16. / 9.);
        let mut sampled = 0;
        'run: for tick in 1..=240 * peck_session::HZ {
            step(&mut game, tick);
            if tick % 7 != 0 {
                continue;
            }
            for &id in &ids {
                let Some(frame) = game.snapshot(id) else {
                    continue;
                };
                let Some(threat) = joust_threats(&frame).into_iter().next() else {
                    continue;
                };
                let view = peck_session::Input {
                    yaw: frame.own.yaw,
                    ..Default::default()
                };
                let eye = crate::scene::graphics(frame.own.eye());
                let look = crate::scene::graphics(view.direction());
                let clip = lens
                    * glam::Mat4::look_to_rh(eye, look, Vec3::Y)
                    * crate::scene::graphics(threat.at + Vec3::Y).extend(1.);
                if clip.w < 0.5 {
                    continue;
                }
                let x = clip.x / clip.w;
                if !(0.05..1.).contains(&x.abs()) {
                    continue;
                }
                let arc = crate::ui::play_hud::joust_arc_angle(&threat, frame.own.yaw).sin();
                assert_eq!(
                    arc > 0.,
                    x > 0.,
                    "rider {} seen at x {x:.2}, arc at {arc:.2}, tick {tick}",
                    threat.id
                );
                sampled += 1;
                if sampled == 20 {
                    break 'run;
                }
            }
        }
        assert_eq!(sampled, 20, "sampled {sampled} on-screen warnings");
    }

    /// The joust warning names the rider who jousts you at least half a
    /// second before the pass lands, in at least nine joust kills in ten.
    #[test]
    fn a_joust_is_called_half_a_second_before_it_lands() {
        let lead = peck_session::HZ / 2;
        let (mut jousts, mut warned, mut beak_down) = (0, 0, 0);
        let (mut riding, mut warning, mut down_warning) = (0, 0, 0);
        for seed in [3, 7, 11, 19, 23, 31] {
            let mut game = standard(seed, 8, 1);
            let ids: Vec<u64> = game.scores().map(|row| row.id).collect();
            let mut log = KillLog::default();
            // (tick, rival, beak down) for every warning each rider saw.
            let mut shown: std::collections::BTreeMap<u64, Vec<(u32, u64, bool)>> =
                Default::default();
            for tick in 1..=240 * peck_session::HZ {
                step(&mut game, tick);
                log.merge(game.kill_records().copied());
                for &id in &ids {
                    if let Some(frame) = game.snapshot(id) {
                        let alive = frame.own.hp > 0 && frame.own.dead == 0;
                        riding += usize::from(alive);
                        warning += usize::from(alive && !joust_threats(&frame).is_empty());
                        down_warning += usize::from(
                            alive && joust_threats(&frame).first().is_some_and(|t| t.down),
                        );
                        for threat in joust_threats(&frame) {
                            shown
                                .entry(id)
                                .or_default()
                                .push((frame.tick, threat.id, threat.down));
                        }
                    }
                }
            }
            // A pass that kills at a gallop is logged as a throw and a kill.
            let mut passes: Vec<_> = log
                .records()
                .iter()
                .filter(|k| k.flags & peck_session::kill_flags::JOUST != 0)
                .collect();
            passes.dedup_by_key(|k| (k.tick, k.victim, k.killer));
            for k in passes {
                jousts += 1;
                let seen: Vec<_> = shown
                    .get(&k.victim)
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .filter(|w| w.1 == k.killer && w.0 < k.tick && w.0 + 3 * lead >= k.tick)
                    .collect();
                let early = seen.iter().any(|w| w.0 + lead <= k.tick);
                let held = seen.iter().any(|w| w.0 + 6 >= k.tick);
                warned += usize::from(early && held);
                beak_down += usize::from(seen.iter().any(|w| w.2 && w.0 + lead <= k.tick));
            }
        }
        println!(
            "{warned} of {jousts} jousts called half a second ahead, {beak_down} with the beak \
             already down; a warning showed {:.1}% of the time alive, {:.1}% with the beak down",
            100. * warning as f32 / riding as f32,
            100. * down_warning as f32 / riding as f32
        );
        assert!(jousts >= 10, "the bots jousted: {jousts}");
        assert!(
            warned * 10 >= jousts * 9,
            "warned {warned} of {jousts} joust kills half a second ahead"
        );
        // From v60 the lowered beak itself leads, and the warning is rare
        // enough to mean something. Riders live longer under the v69 laser,
        // so more passes are lined up than the 6% before it, and from v70
        // bots come round to face a rival behind them (they fire only
        // ahead) and live longer still, so a few more passes are head-on.
        assert!(
            beak_down * 10 >= jousts * 8,
            "beak down half a second ahead in {beak_down} of {jousts}"
        );
        assert!(
            warning * 100 <= riding * 9,
            "a warning showed {:.1}% of the time alive",
            100. * warning as f32 / riding as f32
        );
    }
}
