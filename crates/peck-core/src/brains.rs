//! Bots perceive visible opponents periodically; their steering and firing use normal input frames.
use super::*;

/// Basic training's Rookie ([`TRAINER`]) keeps under this speed, m/s: a
/// trot, so a newcomer at a gallop catches it.
pub const TRAINER_SPEED: f32 = 14.;
/// A Coop spring throws a rider about this far in from its deck, metres.
const SPRING_LANDING: f32 = 22.4;

// These are decision delays. The rider and bird still use normal movement,
// protection, damage and remount rules, whoever is riding against them.
const ROOKIE_REFOCUS: u16 = 80;
/// v71: the share of full heat at which a Rookie, Club or Pro bot puts the
/// Zap Cannon away, and the share it lets it cool to before taking it up.
const ZAP_RELEASE: [f32; 3] = [0.75, 0.7, 0.8];
const ZAP_COOLED: f32 = 0.35;
/// v71: a Rookie forgets the heat for one ten-second spell in this many,
/// and may hold on until the cannon blows.
const ZAP_MISJUDGE: u32 = 11;
/// v71: how much more a bot likes the Zap for each other rival in reach of
/// the chain.
const ZAP_CROWD: f32 = 0.25;
/// v71: from this speed a Rookie bot leaves a Zap Cannon holstered
/// against a lone rival; Club and Pro bots have no such limit.
const ZAP_LONE_SPEED: [f32; 1] = [BEAM_SPEED];
/// v71: how far a Rookie, Club or Pro bot rides out of its way for a
/// golden egg lying loose, and the reach of the rivals that make a bot lay
/// the Golden Goose: one close behind, or a crowd around.
const GOOSE_SEEK: [f32; 3] = [25., 40., 55.];
const GOOSE_BEHIND: f32 = 18.;
const GOOSE_CROWD: f32 = 14.;
const CLUB_STARTER_REFOCUS: u16 = 27;
// Earliest remount is the next tick after this delay for Rookie, Club and Pro.
const REMOUNT_DELAY: [u16; 3] = [108, 45, 35];

impl Game {
    /// Basic training's Rookie: where a mounted newcomer out in The Coop's
    /// service lane will land once a spring throws them back over the bank,
    /// so the Rookie can wait for them there.
    fn trainer_wait(&self, id: u64) -> Option<Vec3> {
        if !crate::coop_return::has_oval(self.rules.map) {
            return None;
        }
        self.seats
            .iter()
            .filter(|(other, s)| **other != id && s.r.hp > 0 && s.r.kit.foot_ticks == 0)
            .find_map(|(_, s)| {
                let deck = crate::coop_return::guided_return_deck_on(self.rules.map, &s.r)?;
                Some(deck + crate::coop_return::inward_on(self.rules.map, deck) * SPRING_LANDING)
            })
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(super) struct Mind {
    opponent: u64,
    last_sensed: u32,
    aim: Vec3,
    velocity: Vec3,
    vitality: u8,
    pad: u8,
    plan_until: u32,
    last_position: Vec3,
    detour: Vec3,
    detour_until: u32,
    /// This think's [`Sight`], carried back to the seat, which keeps it in
    /// the checkpoint from v70. Older recordings never had it.
    #[serde(skip)]
    sight: Sight,
}
/// From rules v70: the rival a bot has ahead of it, inside its
/// [`fire_cone`], and the tick it came into the cone, or 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Sight {
    opponent: u64,
    since: u32,
    /// The last tick the rival was in the cone.
    last: u32,
}
impl Sight {
    /// A sight of `opponent` held since the first tick, for tests: a bot
    /// that has long since reacted.
    #[cfg(test)]
    pub(super) fn ready(opponent: u64) -> Self {
        Self {
            opponent,
            since: 1,
            // Still in the cone, whatever tick the test asks about.
            last: u32::MAX,
        }
    }
}
/// From v70 a bot shoots as a player does: only at what lies ahead of where
/// it is going. At a run that is a cone round its direction of travel, this
/// half-angle in degrees by skill (Rookie, Club, Pro): none of them shoots
/// over the shoulder while running away ...
const MOVING_CONE: [f32; 3] = [50., 65., 75.];
/// ... and nearly still, a wider cone round the way it faces.
const STILL_CONE: [f32; 3] = [100., 110., 120.];
/// Below this speed, m/s, a rider is nearly still and its body faces where
/// it looks; from it to a trot the cone narrows to the moving one.
const STILL_SPEED: f32 = 4.;
/// From v70, once a rival comes into the cone, a bot takes this many ticks
/// to react before it fires, by skill: 0.35 s, 0.22 s and 0.12 s.
const REACTION_TICKS: [u32; 3] = [21, 13, 7];
/// A rival out of the cone for no longer than this many ticks (a quarter
/// second) comes back without a fresh reaction delay.
const SIGHT_GRACE: u32 = 15;
/// From v70 a bot turns round for a rival behind it within this many metres,
/// by skill: about the reach of its Laser Eyes. A Rookie turned only inside
/// 30 m at first, and a small Rookie field on a big arena rode past each
/// other for minutes.
const TURN_ROUND_REACH: [f32; 3] = [45., 45., 52.];
/// From v70 a bot takes up the Bag of Seed, and blasts it, only within this
/// many metres: past it the pellets have spent most of their bite.
const BRAWL_SEED_RANGE: f32 = 10.;

/// Whether a bot of `skill` riding as `r` has `toward` (from its eye) inside
/// its fire cone (v70): round its travel when it moves faster than a walk,
/// round its facing when nearly still.
pub(super) fn fire_cone(skill: usize, r: &Rider, toward: Vec3) -> bool {
    let bearing = horizontal(toward).normalize_or_zero();
    if bearing == Vec3::ZERO {
        return true;
    }
    let speed = horizontal(r.vel).length();
    let axis = if speed > STILL_SPEED {
        horizontal(r.vel) / speed
    } else {
        Input {
            yaw: r.yaw,
            ..Default::default()
        }
        .direction()
        .with_y(0.)
        .normalize_or_zero()
    };
    let blend = ((speed - STILL_SPEED) / (SpeedBand::TROT - STILL_SPEED)).clamp(0., 1.);
    let skill = skill.min(2);
    let half = STILL_CONE[skill] + (MOVING_CONE[skill] - STILL_CONE[skill]) * blend;
    axis.dot(bearing) >= libm::cosf(half.to_radians())
}
impl Mind {
    /// This think's sight of its rival (v70).
    pub(super) fn sight(&self) -> Sight {
        self.sight
    }
    /// The rival this bot last saw, or 0.
    pub(super) fn opponent(&self) -> u64 {
        self.opponent
    }
    /// Where this bot last saw its rival, if it has one.
    pub(super) fn target(&self) -> Option<Vec3> {
        (self.opponent != 0).then_some(self.aim)
    }
    /// A mind that has just seen `opponent` at `aim`, for tests.
    #[cfg(test)]
    pub(super) fn sighted(opponent: u64, aim: Vec3, tick: u32) -> Self {
        Self {
            opponent,
            aim,
            last_sensed: tick,
            plan_until: 200,
            ..Default::default()
        }
    }
}
fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0., v.z)
}
/// `Mind::vitality` for a jockey last seen still recovering on foot (v36).
/// Under kills with the joust (v58): a Rookie, Club or Pro bot thinks of
/// the joust in one four-second spell of this many.
const KILLS_JOUST_SPELLS: [u32; 3] = [4, 3, 5];
/// From v60 a bot lowers the beak this long before contact, by its own
/// read of the closing speed, and no further out than [`EARLY_JOUST_RANGE`].
const EARLY_JOUST_SECONDS: f32 = 2.4;
/// ... and no later than this: a beak lowered later would land unannounced.
const EARLY_JOUST_LATEST: f32 = 1.25;
const EARLY_JOUST_RANGE: f32 = 55.;
/// From v60, how many spells in how many a bot thinks of the joust, by
/// skill (Rookie, Club, Pro): it passes up a joust too late to announce.
const EARLY_JOUST_SPELLS: [(u32, u32); 3] = [(1, 2), (1, 1), (2, 3)];
/// From v70, with bots firing only ahead, the joust spells for Club and Pro
/// bots: thinking of the joust in every spell, as from v68, jousts made
/// almost two kills in five, and a bot committed to a joust passed up shots
/// it could take. A Rookie thinks of the charged joust in every spell
/// instead of three in five: the joust is most of what a Rookie scores.
const BRAWL_JOUST_SPELLS: [(u32, u32); 3] = [(1, 2), (2, 5), (1, 2)];
/// From v68 a bot too slow for the laser shoots the slingshot no further
/// than this, by skill (Rookie, Club, Pro): its stones fly straight and at
/// once, so without a limit a bot would plink from across the arena.
const SLING_REACH: [f32; 3] = [14., 16., 26.];
/// ... and only in this many spells of three: a Rookie shoots least.
const SLING_SPELLS: [u32; 3] = [1, 2, 3];
/// The length of one such spell, in ticks. A Rookie's pecks use it too.
const SLING_SPELL: u32 = 90;
const RECOVERING: u8 = u8::MAX;
/// `Mind::vitality` for a rider last seen with spawn protection (v39).
const SHIELDED: u8 = u8::MAX - 1;
/// Sixteen headings, 22.5 degrees apart, as (cos, sin) pairs.
const FAN: [(f32, f32); 16] = [
    (1., 0.),
    (0.9239, 0.3827),
    (0.7071, 0.7071),
    (0.3827, 0.9239),
    (0., 1.),
    (-0.3827, 0.9239),
    (-0.7071, 0.7071),
    (-0.9239, 0.3827),
    (-1., 0.),
    (-0.9239, -0.3827),
    (-0.7071, -0.7071),
    (-0.3827, -0.9239),
    (0., -1.),
    (0.3827, -0.9239),
    (0.7071, -0.7071),
    (0.9239, -0.3827),
];
fn flat_dir(v: Vec3) -> Vec3 {
    horizontal(v).normalize_or_zero()
}
fn route_to(map: ArenaId, r: Rider, goal: Vec3, reach: f32, modern: bool) -> Vec3 {
    // From v36 a ramp waypoint still goes through the wall check below, so a
    // rider pinned beside a ramp slides along the wall instead of pushing into it.
    let goal = match ramp_waypoint(map, r, goal, modern) {
        Some(waypoint) if !modern => return waypoint,
        Some(waypoint) => waypoint,
        None => goal,
    };
    let goal = map
        .road_to(r.pos, goal)
        .or_else(|| map.way_up(r.pos, goal))
        .unwrap_or(goal);
    let goal = map.round_islands(r.pos, goal);
    let delta = goal - r.pos;
    if let Some((_, normal)) = map.trace(
        r.pos + Vec3::Y * 0.55,
        horizontal(delta).normalize_or_zero() * reach,
        RADIUS,
        1.,
    ) && normal.y < 0.4
    {
        let tangent = Vec3::Y.cross(normal);
        return r.pos + normal * 1.2 + tangent * if tangent.dot(delta) >= 0. { 5. } else { -5. };
    }
    goal
}
/// The next point on the way up to a raised goal, while the rider is below it.
fn ramp_waypoint(map: ArenaId, r: Rider, goal: Vec3, modern: bool) -> Option<Vec3> {
    // XL's two pit roofs have a direct approach from midfield. A bot
    // underneath the roof must go back to the foot of the spur first.
    if map == ArenaId::CoopXl && r.pos.y < 4. && (4. ..=6.).contains(&goal.y) {
        let roof = crate::coop_return::local(map, goal);
        let end = roof.z.signum();
        if (5. ..=21.).contains(&(roof.x * end)) && (55. ..=63.).contains(&roof.z.abs()) {
            let pos = crate::coop_return::local(map, r.pos);
            let along = pos.z * end;
            // Leave a metre on either side of the line. The narrower
            // positive-z spur runs beside the low service walkway.
            let (x, width) = crate::maps::coop_xl::pit_spur(end > 0.);
            let lined_up = (pos.x - x).abs() < width * 0.5 - 1.
                && along >= 41.
                && pos.y >= 4.25 * ((along - 44.) / 11.) - 1.;
            let (y, z) = if lined_up { (4.25, 56.) } else { (0., 42.) };
            return Some(map.scale_xz(Vec3::new(x, y, z * end)));
        }
    }
    // Red Gorge and Thornwatch, and the courses that ride as they do. A data
    // arena has no ramp written here.
    if !crate::coop_return::has_oval(map) && map.spec().is_none() && goal.y > 7. {
        let side = if r.pos.x < 0. { -1. } else { 1. };
        let end = if r.pos.z < 0. { -1. } else { 1. };
        let (x, foot, lip, level, crossing) = if map == ArenaId::RedGorge {
            (32.7, 64., 36., 9., 23.)
        } else {
            (25., 48., 28., 5.9, 0.)
        };
        // From v36 a rider below the ramp surface (under the span) first
        // returns to the foot of the ramp.
        let under = modern && r.pos.y < level * ((foot - r.pos.z.abs()) / (foot - lip)) - 1.2;
        if r.pos.y < level - 0.4 {
            if (r.pos.x - x * side).abs() > 3. || (r.pos.z.abs() < lip && r.pos.y < 1.) || under {
                return Some(Vec3::new(x * side, 0., foot * end));
            }
            return Some(Vec3::new(x * side, level, lip * end));
        }
        if (r.pos.z - crossing).abs() > 1.25 {
            return Some(Vec3::new(x * side, level, crossing));
        }
    }
    if crate::coop_return::has_oval(map) && goal.y > 8. && r.pos.y < 8.8 {
        let pos = crate::coop_return::local(map, r.pos);
        let side = goal.x.signum();
        let end = if r.pos.z < 0. { -1. } else { 1. };
        // From v36 only the ramp itself counts as being on the ramp, not the
        // bank beside it.
        if pos.x * side < 29.
            || (pos.z.abs() < 29. && r.pos.y < 2.)
            || (modern
                && ((pos.x - 30.5 * side).abs() > 3.
                    || r.pos.y < 10.2 * ((48. - pos.z.abs()) / 22.) - 1.2))
        {
            return Some(map.scale_xz(Vec3::new(30.5 * side, 0., 48. * end)));
        }
        return Some(map.scale_xz(Vec3::new(30.5 * side, 10.2, 26. * end)));
    }
    None
}
/// A bot holds fire while a teammate is in its line of fire this close.
pub(super) const HOLD_FIRE_REACH: f32 = 22.;
/// Extra body radius for the hold-fire check. Bodies move between the bot's
/// decision and the shot, so the check is wider than the audit's.
pub(super) const HOLD_FIRE_MARGIN: f32 = 0.8;
/// A target this close to the line of fire is the one the line is aimed at.
const TARGET_CORRIDOR: f32 = 2.5;
impl Game {
    /// A living teammate of `id` in the line of fire from `eye`: its body,
    /// widened by `margin`, meets the line within `reach`, nearer than the
    /// `target` the line is aimed at (plus `margin`), with no wall between.
    /// A teammate beyond the target, or behind cover, is not in the way.
    pub(super) fn ally_in_line(
        &self,
        id: u64,
        eye: Vec3,
        line: Vec3,
        target: Option<Vec3>,
        reach: f32,
        margin: f32,
    ) -> bool {
        self.ally_in_line_ahead(id, eye, line, target, reach, margin, 0.)
    }
    /// [`Self::ally_in_line`] with every teammate moved on by `lead` seconds
    /// at its current velocity: where it will be when the shot leaves.
    #[allow(clippy::too_many_arguments)]
    fn ally_in_line_ahead(
        &self,
        id: u64,
        eye: Vec3,
        line: Vec3,
        target: Option<Vec3>,
        reach: f32,
        margin: f32,
        lead: f32,
    ) -> bool {
        let reach = target
            .map(|at| at - eye)
            .filter(|to| {
                let along = to.dot(line);
                along > 0. && (*to - line * along).length() < TARGET_CORRIDOR
            })
            .map_or(reach, |to| (to.dot(line) + margin).min(reach));
        // A teammate with spawn protection does not stop a shot (v39).
        self.seats.iter().any(|(&other, mate)| {
            mate.r.hp > 0
                && self.allies(id, other)
                && !self.shielded(&mate.r)
                && sphere_cast(
                    eye,
                    line,
                    &HitBody {
                        pos: mate.r.pos + mate.r.vel * lead,
                        ..weapons::hit_body(other, mate.r)
                    },
                    margin,
                )
                .is_some_and(|t| {
                    t <= reach
                        && !self
                            .rules
                            .map
                            .occluded(eye, eye + line * (t - 0.05).max(0.))
                })
        })
    }
    /// A bot's phase and the ticks between its looks around.
    pub(super) fn perception(&self, id: u64) -> (u32, u32) {
        let phase = (self.seed ^ id) as u32 % 1_000_003;
        let skill = self.bot_skill(id);
        (phase, 18 - 5 * skill + phase % 4)
    }
    pub(super) fn think(&self, id: u64, s: &Seat) -> (Input, Mind) {
        let t = self.tick_no;
        let r = s.r;
        let mut mind = s.mind;
        let (phase, interval) = self.perception(id);
        let skill = self.bot_skill(id);
        let trainer = self.trainer();
        let paced_recovery =
            self.schema >= REACTION_VERSION && !trainer && self.twists().speed_kills();
        let rookie = paced_recovery && skill == 0;
        // A Club bot has a reason to carry a crate pickup: the starter alone
        // needs 450 ms to reacquire a rider on foot.
        let refocus_ticks = if rookie {
            ROOKIE_REFOCUS
        } else if paced_recovery && skill == 1 && r.kit.slots.iter().all(|s| s.ammo == 0) {
            CLUB_STARTER_REFOCUS
        } else {
            0
        };
        let personality = phase % 4;
        // From v36 bots ride the momentum game and contest pickups, scaled by skill.
        let modern = self.schema >= 36;
        // From v39 a respawn is mounted and shielded: there is no bird to fetch,
        // and a shielded rival is not worth a shot until the shield drops.
        let saddle_respawn = self.schema >= SADDLE_RESPAWN_VERSION;
        let teams = self.team(id).is_some();
        let zap_in_hand = r
            .kit
            .slots
            .iter()
            .any(|slot| slot.weapon == Weapon::Zap && slot.ammo > 0);
        // King of the Cake (v40): the carrier draws the field.
        let cake = self.cake_state();
        let carrier = self.cake_carrier();
        let carrying_cake = carrier == Some(id);
        // Furthest run (v46): the crown, and a rider with a long run, are
        // worth riding further for. Better riders weigh them more.
        let crown = self.crown().filter(|&leader| leader != id);
        let furthest = self.furthest_on();
        if (t + phase).is_multiple_of(interval) {
            let eye = r.eye();
            let facing = Input {
                yaw: r.yaw,
                ..Default::default()
            }
            .direction();
            // In Team Frag a bot never perceives a teammate as a target.
            let candidates = || {
                self.seats
                    .iter()
                    .filter(|(key, other)| **key != id && other.r.hp > 0 && !self.allies(id, **key))
            };
            let distance = |seat: &Seat| r.pos.distance_squared(seat.r.pos);
            // Teammates under pressure: hurt in the last two seconds, badly
            // hurt, or knocked off. Rivals close to them are taken first.
            let threatened: Vec<Vec3> = if teams {
                self.seats
                    .iter()
                    .filter(|(key, mate)| {
                        self.allies(id, **key)
                            && mate.r.hp > 0
                            && ((mate.r.hurt_tick > 0 && t.saturating_sub(mate.r.hurt_tick) < 120)
                                || mate.r.hp < 50
                                || mate.r.kit.foot_ticks > 0)
                    })
                    .map(|(_, mate)| mate.r.pos)
                    .collect()
            } else {
                Vec::new()
            };
            let escort = |seat: &Seat| {
                if threatened
                    .iter()
                    .any(|mate| mate.distance_squared(seat.r.pos) < 18. * 18.)
                {
                    0.4
                } else {
                    1.
                }
            };
            // A dismounted jockey has one hit left. Better riders, and anyone
            // holding the Zap Cannon, look for that finish first.
            let priority = |key: u64, seat: &Seat| {
                let d = distance(seat);
                let d =
                    if modern && seat.r.kit.foot_ticks > 0 && !rookie && (skill > 0 || zap_in_hand)
                    {
                        d * if skill == 2 || zap_in_hand { 0.36 } else { 0.6 }
                    } else {
                        d
                    };
                let d = if saddle_respawn && self.shielded(&seat.r) {
                    d * 6.25
                } else {
                    d
                };
                // Better riders single out the carrier from further away.
                let d = if carrier == Some(key) {
                    d * [0.7, 0.55, 0.4][skill as usize]
                } else {
                    d
                };
                let d = if furthest {
                    let keen = 1. + skill as f32;
                    let run = self.run_metres(key);
                    let d = d / (1. + keen * run / 600.);
                    if crown == Some(key) {
                        d * [0.7, 0.55, 0.4][skill as usize]
                    } else {
                        d
                    }
                } else {
                    d
                };
                if teams { d * escort(seat) } else { d }
            };
            let visible = candidates()
                .filter(|(_, other)| {
                    let delta = horizontal(other.r.eye() - eye);
                    let in_view = self.schema < 16 || facing.dot(delta) >= 0.174 * delta.length();
                    in_view
                        && !self.rules.map.occluded(eye, other.r.eye())
                        // Nor through a boulder, a gate or a sail (v68).
                        && !crate::movers::shields(self.rules.map, t, eye, other.r.eye())
                })
                .min_by(|a, b| priority(*a.0, a.1).total_cmp(&priority(*b.0, b.1)));
            if let Some((&key, b)) = visible {
                mind.opponent = key;
                mind.last_sensed = t;
                mind.aim = b.r.eye();
                mind.velocity = b.r.vel;
                // From v36 a jockey seen still recovering on foot is remembered
                // as out of reach until the next look.
                mind.vitality = if (modern && b.r.kit.recovering_on_foot())
                    || (1..=refocus_ticks).contains(&b.r.kit.foot_ticks)
                {
                    RECOVERING
                } else if saddle_respawn && self.shielded(&b.r) {
                    SHIELDED
                } else {
                    b.r.hp as u8
                };
            } else if self.schema >= 16 && (mind.opponent == 0 || t - mind.last_sensed >= interval)
            {
                // A sound turns the jockey's head. Only a subsequent visual
                // observation supplies an attack target and its velocity.
                let heard = candidates()
                    .filter(|(_, other)| {
                        let runner = other.r;
                        let recent_shot =
                            runner.shot > 0 && t.saturating_sub(runner.shot) < interval;
                        let galloping = runner.kit.foot_ticks == 0
                            && runner.grounded
                            && !runner.crouched
                            && runner.speed() > 2.;
                        let range = if recent_shot {
                            42.
                        } else if galloping {
                            20.
                        } else {
                            return false;
                        };
                        distance(other) < range * range
                            && !self.rules.map.occluded(eye, runner.eye())
                    })
                    .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)));
                if let Some((_, source)) = heard {
                    mind.opponent = 0;
                    mind.last_sensed = t;
                    mind.aim = source.r.eye();
                    mind.velocity = Vec3::ZERO;
                    mind.vitality = 0;
                }
            }
        }
        let age = t.saturating_sub(mind.last_sensed);
        let knows = mind.opponent != 0 && age < interval + 12;
        let refocusing = refocus_ticks > 0 && knows && mind.vitality == RECOVERING;
        // Recheck progress over two seconds so a wall cannot pin a rider indefinitely.
        // From v36 every rider notices a stall within two seconds.
        let recheck = if modern { 30 } else { 120 };
        let stalled = if modern { 0.75 } else { 2.5 };
        if (t + phase).is_multiple_of(recheck) {
            if horizontal(r.pos - mind.last_position).length_squared() < stalled * stalled {
                let heading = horizontal(self.rules.map.pads()[mind.pad as usize].1 - r.pos)
                    .normalize_or_zero();
                let side = Vec3::Y.cross(heading);
                let flip = if ((t + phase) / 120).is_multiple_of(2) {
                    1.
                } else {
                    -1.
                };
                let origin = r.pos + Vec3::Y * 0.4;
                // From v36 a detour that has not moved the rider counts as failed.
                let failing = modern && t < mind.detour_until;
                let tried = horizontal(mind.detour - r.pos).normalize_or_zero();
                let mut best = 0.;
                for dir in [side * flip, -side * flip, -heading] {
                    let clear = self
                        .rules
                        .map
                        .trace(origin, dir * 9., RADIUS, 1.45)
                        .map_or(1., |(t, _)| t);
                    if clear > best {
                        best = clear;
                        mind.detour = r.pos + dir * (clear * 9. - 0.3).max(0.);
                    }
                }
                if modern && (best < 0.6 || failing) {
                    // Boxed in on all three sides, or with only a short way out:
                    // sweep a full circle and take the most open heading. The
                    // circle is fixed to the arena axes, so a narrow gap along a
                    // wall is not missed. After a failed detour, steer away from
                    // the heading already tried.
                    let mut top = if failing { f32::MIN } else { best };
                    for (cos, sin) in FAN {
                        let dir = Vec3::new(sin, 0., cos);
                        let clear = self
                            .rules
                            .map
                            .trace(origin, dir * 9., RADIUS, 1.45)
                            .map_or(1., |(t, _)| t);
                        let score = if failing {
                            clear - 0.6 * dir.dot(tried).max(0.)
                        } else {
                            clear
                        };
                        if score > top {
                            top = score;
                            best = clear;
                            mind.detour = r.pos + dir * (clear * 9. - 0.3).max(0.);
                        }
                    }
                }
                if best > 0.2 {
                    mind.detour_until = t + 66;
                }
                mind.plan_until = t;
            }
            mind.last_position = r.pos;
        }
        let tactical = self.schema >= 10;
        let carrying = |weapon| {
            r.kit
                .slots
                .iter()
                .any(|slot| slot.weapon == weapon && slot.ammo > 0)
        };
        // Contest the Zap Cannon when it is up, or nearly up, within reach.
        let zap_run = modern
            && r.hp >= 50
            && r.kit.foot_ticks == 0
            && !carrying(Weapon::Zap)
            && self.field.pads[4].saturating_sub(t) <= 45 + 30 * skill
            && momentum::zap_trip(self.rules.map, r.pos) <= 30. + 35. * skill as f32;
        let power_run = (tactical
            && personality == 2
            && r.hp >= 65
            && r.kit.foot_ticks == 0
            && !carrying(Weapon::Zap)
            && self.field.pads[4].saturating_sub(t) <= 90)
            || zap_run;
        // Bunting (v49): a bot without a kit or a line goes for a pad, and a
        // health pad will do.
        let wants_kit = self.bunting_on()
            && r.kit.foot_ticks == 0
            && s.bunting.is_some_and(|k| !k.held)
            && self.line_of(id).is_none();
        if t >= mind.plan_until {
            let next = self
                .rules
                .map
                .pads()
                .iter()
                .enumerate()
                .filter(|(i, (item, pos))| {
                    self.field.pads[*i].saturating_sub(t) as f32
                        <= (r.pos.distance(*pos) * 4.5).max(28.)
                        && (*item != Item::Health || r.hp < 80 || wants_kit)
                })
                .map(|(i, &(item, pos))| {
                    let interest = match item {
                        Item::Health => {
                            if r.hp < 65 {
                                4.
                            } else if wants_kit {
                                3.
                            } else {
                                0.05
                            }
                        }
                        Item::Zap => {
                            if r.pos.y > 5. && (r.pos.y - pos.y).abs() < 3. {
                                8.
                            } else if modern
                                && r.hp >= 50
                                && momentum::zap_trip(self.rules.map, r.pos)
                                    <= 40. + 40. * skill as f32
                            {
                                6. + 2. * skill as f32
                            } else if personality == 2 {
                                5.
                            } else {
                                1.
                            }
                        }
                        Item::Egg => {
                            if personality == 1 {
                                4. + if modern { 0.5 * skill as f32 } else { 0. }
                            } else if modern {
                                2.5 + 0.5 * skill as f32
                            } else {
                                2.
                            }
                        }
                        Item::Seed => {
                            if personality == 3 {
                                4. + if modern { 0.5 * skill as f32 } else { 0. }
                            } else if modern {
                                2.5 + 0.5 * skill as f32
                            } else {
                                2.
                            }
                        }
                    };
                    let own = item.weapon().is_some_and(|w| {
                        r.kit
                            .slots
                            .iter()
                            .any(|slot| slot.weapon == w && slot.ammo > 2)
                    });
                    let distance = r.pos.distance(pos);
                    (i, interest * if own { 0.1 } else { 1. } / (10. + distance))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            mind.pad = next.map_or(0, |(i, _)| i as u8);
            mind.plan_until = t + 135 + phase % 65;
        }
        if power_run {
            mind.pad = 4;
        }
        let mut goal = self.rules.map.pads()[mind.pad as usize].1;
        if self.field.pads[mind.pad as usize].saturating_sub(t) > 150 {
            mind.plan_until = t;
        }
        let direction_to_enemy = mind.aim - r.eye();
        let range = direction_to_enemy.length();
        let mut engaging = false;
        if knows
            && !power_run
            && r.kit.slots.iter().any(|slot| slot.ammo > 0)
            && r.hp >= 40
            && !(mind.pad == 4 && r.pos.y > 5. && !carrying(Weapon::Zap))
        {
            engaging = true;
            let radial = horizontal(direction_to_enemy).normalize_or_zero();
            // Swapping flanks at a gallop throws the speed away, so a pro
            // commits to a side for longer.
            let period = if modern && skill == 2 { 420 } else { 120 };
            let strafe = if (t / period + phase).is_multiple_of(2) {
                1.
            } else {
                -1.
            };
            let comfortable = if carrying(Weapon::Seed) {
                3.8
            } else if carrying(Weapon::Zap) {
                18.
            } else {
                8.
            };
            goal = if carrying(Weapon::Zap) && r.pos.y > self.rules.map.pads()[4].1.y - 0.5 {
                r.pos + Vec3::Z * (4. * strafe)
            } else if modern && skill == 2 && r.kit.foot_ticks == 0 {
                // Make attack runs: ride past the rival's flank at speed, then
                // carve back round rather than stop and backpedal.
                mind.aim
                    + Vec3::Y.cross(radial) * strafe * if carrying(Weapon::Seed) { 2.5 } else { 6. }
            } else if range < comfortable && self.schema < BRAWL_VERSION {
                r.pos - radial * 5. + Vec3::Y.cross(radial) * strafe * 3.
            } else if range < comfortable {
                // From v70 backing away would turn the gun away too (bots
                // fire only ahead): ride past the flank instead.
                mind.aim + Vec3::Y.cross(radial) * strafe * 3.
            } else {
                mind.aim
                    + Vec3::Y.cross(radial) * strafe * if carrying(Weapon::Seed) { 1.5 } else { 4. }
            };
        }
        // The joust (v48): riding fast straight at a mounted rival, lower the
        // beak and ride through them. Skill sets how keen a bot is. Once the
        // beak is down, it stays down through the pass.
        let bearing = horizontal(direction_to_enemy).normalize_or_zero();
        let heading = flat_dir(r.vel).dot(bearing);
        // A charged joust (v68) takes two seconds to wind up, so a bot that
        // has started one sees it through.
        let charged = self.schema >= WEAPONS_VERSION;
        let committed = self.couched(id) || charged && s.joust.is_some_and(|j| j.held > 0);
        // Under kills (v58) a joust kills only at a gallop, and the laser is
        // the everyday weapon: a bot lowers the beak only at a gallop, and
        // only in one spell of [`KILLS_JOUST_SPELLS`].
        let joust_kills = !self.twists.is_some_and(Twists::nobody_dies);
        // From v60 a bot passes up a joust it is too late to announce, so it
        // thinks of the joust in more spells to keep its share of kills.
        let spell = t / 240 + phase;
        let skill_at = skill.min(2) as usize;
        let (least, keen) = if joust_kills {
            (
                12.,
                if self.schema >= crate::ROUND_13_VERSION {
                    let fewer = self.schema >= BRAWL_VERSION && !rookie;
                    let (thinks, of) = if rookie {
                        if charged && self.schema >= BRAWL_VERSION {
                            (1, 1)
                        } else if charged {
                            (3, 5)
                        } else {
                            (1, 3)
                        }
                    } else if fewer {
                        BRAWL_JOUST_SPELLS[skill_at]
                    } else {
                        EARLY_JOUST_SPELLS[skill_at]
                    };
                    charged && !rookie && !fewer || spell % of < thinks
                } else {
                    spell.is_multiple_of(KILLS_JOUST_SPELLS[skill_at])
                },
            )
        } else {
            (12., skill > 0 || (t / 240 + phase).is_multiple_of(2))
        };
        let closing = (r.vel - mind.velocity).dot(bearing);
        // From v60 (round 13) a bot lowers the beak by the time to contact,
        // not a fixed range: at a head-on gallop a fixed range left the beak
        // going down a quarter second before the pass, too late for the
        // rival to read it. Now it drops about a second out and stays down.
        let early = self.schema >= crate::ROUND_13_VERSION;
        let in_range = if early {
            let contact = (range - JOUST_REACH).max(0.) / closing.max(1.);
            // Too late to lower it in time for the rival to see: no joust.
            // It starts a second and a half sooner for the longer wind-up,
            // and not so late that full power is out of reach.
            let (lead, spread, reach) = if charged {
                (0.85, 1.65, 2.)
            } else {
                (0., 0., 1.)
            };
            range < EARLY_JOUST_RANGE * reach
                && (EARLY_JOUST_LATEST + lead..EARLY_JOUST_SECONDS + lead + spread)
                    .contains(&contact)
        } else {
            range < 22. + 6. * skill as f32
        };
        let hold = if early { EARLY_JOUST_RANGE + 6. } else { 30. } * if charged { 2. } else { 1. };
        let jousting = self.joust_on()
            && knows
            && r.kit.foot_ticks == 0
            && !carrying_cake
            && mind.vitality != RECOVERING
            && mind.vitality != SHIELDED
            && if committed {
                r.speed() >= JOUST_SPEED && range < hold && heading > if charged { 0. } else { 0.3 }
            } else {
                r.speed() >= least
                    && in_range
                    && heading
                        > if charged {
                            0.
                        } else if early {
                            0.5
                        } else {
                            0.75
                        }
                    // Closing on them, not chasing a rival who is as quick.
                    && closing > 3.
                    // A rookie only sometimes thinks of it.
                    && keen
            };
        if jousting {
            // Ride for where the rival will be, not where they are.
            // The long wind-up asks for a longer look ahead.
            let lead = (range / r.speed()).min(if charged { 2. } else { 1. });
            goal = mind.aim + horizontal(mind.velocity) * lead;
            engaging = true;
        }
        // From v70 a bot fires only ahead (see `fire_cone`). A rider with a
        // rival within reach behind curves round to face them, as a player
        // would, unless it is badly hurt or racing for something better.
        let brawl = self.schema >= BRAWL_VERSION;
        let ahead = !brawl || fire_cone(skill_at, &r, direction_to_enemy);
        let turn_round = brawl
            && knows
            && !ahead
            && !jousting
            && !power_run
            && !carrying_cake
            && !trainer
            && r.kit.foot_ticks == 0
            && r.hp >= 40
            && range < TURN_ROUND_REACH[skill_at];
        if turn_round {
            goal = mind.aim;
            engaging = true;
        }
        let mut clear_to_mount = false;
        let mischief = self.mischief_on();
        let any_saddle = mischief && self.twists.is_some_and(Twists::any_saddle);
        if r.kit.foot_ticks > 0
            && let Some(b) = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    if any_saddle {
                        // Any saddle: the nearest loose bird will do.
                        o.kind.is_bird() && o.owner == id || o.kind == ObjectKind::Bird
                    } else if self.schema >= 19 {
                        o.kind.is_bird() && o.owner == id
                    } else {
                        o.kind == ObjectKind::Bird
                            && !self.rules.map.occluded(r.eye(), o.pos + Vec3::Y)
                    }
                })
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(r.pos)
                        .total_cmp(&b.pos.distance_squared(r.pos))
                })
        {
            goal = b.pos;
            if self.schema >= 20 && (goal.y - r.pos.y).abs() < 0.65 {
                // Stop the probe at the saddle. A wall beyond the bird should
                // neither start a detour nor keep an old detour alive.
                let delta = goal - r.pos;
                clear_to_mount = self
                    .rules
                    .map
                    .trace(r.pos + Vec3::Y * 0.04, delta, RADIUS, 1.5)
                    .is_none();
            }
        }
        if r.kit.foot_ticks == 0
            && (r.kit.slots.iter().all(|slot| slot.ammo == 0)
                || modern
                    && r.kit.slots[..Balance::at(self.schema).pickup_slots()]
                        .iter()
                        .any(|slot| slot.ammo == 0))
            && let Some(drop) = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    matches!(
                        o.kind,
                        ObjectKind::EggDrop | ObjectKind::ZapDrop | ObjectKind::SeedDrop
                    ) && r.pos.distance_squared(o.pos) < r.pos.distance_squared(goal)
                        && !self.rules.map.occluded(r.eye(), o.pos + Vec3::Y * 0.5)
                })
                .min_by(|a, b| {
                    r.pos
                        .distance_squared(a.pos)
                        .total_cmp(&r.pos.distance_squared(b.pos))
                })
        {
            goal = drop.pos;
        }
        // In fields playing to the Club target, keep the pickup route when
        // a rival goes out of sight. The lighter mixed field keeps its chase.
        let club_eggs = self.schema >= CLUB_EGG_VERSION
            && field_level(self.rules.map, self.rules.difficulty) == 1
            && skill == 1
            && self.twists().speed_kills();
        let seeking_egg = club_eggs && r.kit.foot_ticks == 0 && !carrying(Weapon::Egg);
        if !knows
            && !power_run
            && !seeking_egg
            && mind.opponent != 0
            && age < 180
            && r.hp >= 65
            && range > 8.
        {
            goal = mind.aim;
        }
        // Furthest run: the crown is marked for everyone. With nobody in
        // sight, an armed bot in the saddle often rides for the leader.
        if furthest
            && !knows
            && !power_run
            && r.kit.foot_ticks == 0
            && r.hp >= 40
            && r.kit.slots.iter().any(|slot| slot.ammo > 0)
            && (t / 300 + phase) % 10 < [4, 6, 8][skill as usize]
            && let Some(leader) = crown.and_then(|leader| self.seats.get(&leader))
        {
            goal = leader.r.pos;
        }
        // The cake goal layer. The carrier rides for open space away from the
        // field. The riders nearest a loose cake ride for it, and the nearest
        // to the carrier run it down from their last look at it; the rest of
        // the field keeps its own fight but singles out the carrier in sight.
        // Skill sets how many give chase and how keenly: a rookie gets
        // distracted, a pro never lets it go. A jockey on foot remounts first
        // unless the cake is within a few strides.
        let mut chasing_cake = false;
        if let Some(cake) = cake {
            let focus = match skill {
                0 => (t / 300 + phase) % 10 < 6,
                1 => (t / 300 + phase) % 10 < 9,
                _ => true,
            };
            let hurting = r.hp < 40 && skill < 2 && mind.pad >= 5;
            let sighting = s
                .cake
                .and_then(|c| c.sighting)
                .filter(|_| carrier.is_some());
            let target = sighting.map_or(cake.pos, |(seen, _, _)| seen);
            let near = horizontal(target - r.pos).length();
            // Mounted rivals nearer the cake than this rider.
            let ahead = self
                .seats
                .iter()
                .filter(|(other, o)| {
                    **other != id
                        && Some(**other) != carrier
                        && o.r.hp > 0
                        && o.r.dead == 0
                        && o.r.kit.foot_ticks == 0
                        && horizontal(target - o.r.pos).length() < near
                })
                .count();
            let pack = ahead < 1 + skill.min(1) as usize || near < 18.;
            if carrying_cake {
                if cake.flee != Vec3::ZERO {
                    goal = cake.flee;
                }
                engaging = false;
            } else if carrier.is_none()
                && self.may_take_cake(id, &r)
                && (focus || near < 30.)
                && pack
                && !hurting
                && (r.kit.foot_ticks == 0 || near < 8.)
            {
                goal = cake.pos;
                chasing_cake = true;
                clear_to_mount = false;
            } else if let Some((seen, velocity, at)) = sighting
                && focus
                && pack
                && !hurting
                && r.kit.foot_ticks == 0
            {
                // Lead the last look by up to half a second.
                let lead = (t.saturating_sub(at) as f32 * DT).min(0.5);
                goal = seen + horizontal(velocity) * lead;
                chasing_cake = true;
            }
        }
        // A run for the Zap Cannon gives way to the cake.
        let power_run = power_run && !chasing_cake && !carrying_cake;
        // Breakaway (v52): flee the siren, fetch crates, pass the hot egg.
        // Basic training's Rookie leaves crates and the egg to the newcomer.
        // v71: a golden egg lying near is worth the detour.
        let golden_egg = (!trainer && r.hp > 0 && r.kit.foot_ticks == 0)
            .then(|| self.golden_egg_near(r.pos, GOOSE_SEEK[skill_at]))
            .flatten();
        if let Some(egg) = golden_egg {
            goal = egg;
        } else if !trainer && let Some(g) = self.bot_breakaway_goal(id, &r, skill) {
            goal = g;
        } else if turn_round && !chasing_cake {
            // Nothing more pressing: come round for the rival (v70).
            goal = mind.aim;
        }
        // Basic training's Rookie waits where a newcomer out in the service
        // lane lands when a spring throws them back.
        let waiting = trainer.then(|| self.trainer_wait(id)).flatten();
        if let Some(spot) = waiting {
            goal = spot;
        }
        // A fast rider looks further ahead for the wall it is about to meet.
        let look_ahead = if modern && skill > 0 && r.kit.foot_ticks == 0 {
            (r.speed() * 0.35).max(3.)
        } else {
            3.
        };
        let map = self.rules.map;
        let return_deck = (self.schema >= 17 && crate::coop_return::has_oval(map))
            .then(|| crate::coop_return::return_deck_on(map, r.pos))
            .flatten();
        let mut crossing = false;
        let mut on_line = false;
        let lane = if clear_to_mount {
            goal
        } else if modern && t < mind.detour_until {
            // From v36 a stall detour also overrides the way back to a deck.
            mind.detour
        } else if let Some(deck) = return_deck {
            route_to(self.rules.map, r, deck, look_ahead, modern)
        } else if t < mind.detour_until {
            mind.detour
        } else if power_run
            && crate::coop_return::has_oval(map)
            && r.pos.y < 1.75
            && (crate::coop_return::local(map, r.pos).x - 30.5).abs() > 1.5
        {
            // Cross the oval beyond the end of both banks, then line up with the open ramp mouth.
            crossing = true;
            let end = if r.pos.z < 0. { -52. } else { 52. };
            let mut target = map.scale_xz(Vec3::new(30.5, 0., end));
            if crate::coop_return::local(map, r.pos).z.abs() < 50. {
                target.x = r.pos.x;
            }
            target
        } else {
            // With a long way to go, Club and Pro take a banking's high
            // line: it is the fast one (v68, arenas built for speed).
            let line = skill > 0 && !trainer && r.kit.foot_ticks == 0;
            // No rival within a few seconds' ride: time to build speed.
            let alone = line
                && !self.seats.iter().any(|(other, o)| {
                    *other != id
                        && o.r.hp > 0
                        && o.r.dead == 0
                        && horizontal(o.r.pos - r.pos).length() < 32.
                });
            let high = line
                .then(|| map.high_line(r.pos, r.speed(), goal, alone))
                .flatten();
            on_line = high.is_some();
            let goal = high.unwrap_or(goal);
            route_to(self.rules.map, r, goal, look_ahead, modern)
        };
        // Look ahead to where the arena's moving obstacles will be (v68).
        let warned = crate::movers::steer_clear(map, t, &r, lane);
        let lane = warned.map_or(lane, |(clear, _)| clear);
        let pull_up = warned.is_some_and(|(_, wait)| wait);
        let mut steer = horizontal(lane - r.pos).normalize_or_zero();
        let special = clear_to_mount || return_deck.is_some() || t < mind.detour_until || crossing;
        let momentum_ride = modern && skill > 0 && r.kit.foot_ticks == 0;
        let speed = r.speed();
        let line = steer;
        // Hold a surf bank by leaning into the slope. Elsewhere, carve the turn
        // instead of braking through it.
        let bank = (momentum_ride && !r.grounded && r.vel.y <= 0.5)
            .then(|| momentum::surf_bank(self.rules.map, &r))
            .flatten();
        if let Some(up) = bank {
            steer = (steer + up * 0.35).normalize_or_zero();
        } else if momentum_ride && r.grounded && !special && speed > 12. {
            steer = momentum::carve(steer, &r, lane - r.pos, skill);
        }
        let wake = age.min(interval);
        let zap_target =
            mind.aim + mind.velocity * (wake.saturating_sub(2) as f32 * DT) - Vec3::Y * 0.5;
        let zap_clear = self.schema >= 35
            && carrying(Weapon::Zap)
            && knows
            && age < interval + 2
            && (4. ..=48. + 8. * skill as f32).contains(&range)
            && !self.rules.map.occluded(r.eye(), zap_target);
        // From v68 there is no charge to see through: the arc is just held.
        let charging_zap =
            self.schema < WEAPONS_VERSION && r.kit.handheld() == Weapon::Zap && r.kit.charge > 0;
        // From v36 a rider keeps a Zap charge through a brief loss of sight and
        // aims it at where the rival should be. A charge fires itself once
        // full, so only a charge about to fire with no clear line is dropped.
        let zap_hold = modern && charging_zap && mind.opponent != 0 && age < interval + 57;
        let zap_needs_alignment = charging_zap
            && r.kit.charge
                >= Balance::at(self.schema)
                    .charge_ticks(r.laser_power())
                    .saturating_sub(4);
        let zap_aligned = || {
            let facing = Input {
                yaw: r.yaw,
                ..Default::default()
            }
            .direction();
            facing.dot(horizontal(zap_target - r.eye()).normalize_or_zero()) >= 0.985
        };
        // Past the arc's reach a Zap (v68) has nothing to bite.
        let arcs = Balance::at(self.schema).zap_arcs();
        let zap_reach = crate::matchplay::zap_reach(r.speed());
        // v71: the Zap Cannon heats and wears. A bot lets it cool before
        // taking it up again and puts it away before it blows (a Rookie, now
        // and then, too late), and likes it best into a crowd.
        let heats = self.schema >= GOOSE_VERSION && s.zap.is_some();
        let zap = s.zap.unwrap_or_default();
        let zap_slot = r
            .kit
            .slots
            .iter()
            .position(|x| x.weapon == Weapon::Zap && x.ammo > 0);
        let zap_worn = zap_slot.map_or(0, |i| crate::zap_wear(r.kit.slots[i].ammo));
        let zap_heat = f32::from(zap.heat) / f32::from(crate::ZAP_HEAT_FULL);
        let misjudged = skill == 0 && (t / 600 + phase).is_multiple_of(ZAP_MISJUDGE);
        let zap_cool = !heats
            || zap_worn >= crate::ZAP_WRECK
            || if zap.burst > 0 {
                misjudged || zap_heat < ZAP_RELEASE[skill_at]
            } else {
                zap_heat < ZAP_COOLED
            };
        let crowd = if heats && knows {
            self.seats
                .iter()
                .filter(|&(&other, o)| {
                    other != id
                        && other != mind.opponent
                        && !self.allies(id, other)
                        && o.r.hp > 0
                        && o.r.kit.foot_ticks == 0
                        && o.r.pos.distance(mind.aim) <= crate::ZAP_CHAIN_REACH
                })
                .count()
        } else {
            0
        };
        // An arc coming back at the bot: it found nobody, so let go.
        let backfiring = heats
            && zap.burst > 0
            && r.kit.handheld() == Weapon::Zap
            && r.beam.distance(r.pos) < 2.2;
        let mut slot = 0;
        let mut best = 0.;
        // A Club rider carrying a crate pickup can use it through a mid-range
        // pass. Save the starter for gaps in the inventory and distant aims.
        let club_pickup = paced_recovery && skill == 1;
        // From v70 the Bag of Seed is for scraps: no use past 10 m, and
        // best taken up slow and close.
        let seed_range = if brawl {
            BRAWL_SEED_RANGE
        } else if club_pickup {
            22.
        } else {
            17.
        };
        let scrap = if brawl && r.speed() < SpeedBand::TROT {
            0.5
        } else {
            0.
        };
        let zap_min = if club_pickup { 12. } else { 20. };
        // A dismounted jockey falls to any hit, so spend a pickup on the finish
        // and keep the starter for mounted riders.
        let finishing = modern && knows && mind.vitality <= 1;
        // Speed kills (v57): an egg grows only in hand and at a run, so a
        // bot takes it up at a canter or once it has grown, and keeps Laser
        // Eyes for slow moments.
        let charged_eggs = self.schema >= SPEED_KILLS_VERSION && self.breakaway_on();
        // From v71 a Zap Cannon in hand keeps its heat in the charge byte.
        let grown = r.kit.charge >= 50 && !(heats && r.kit.handheld() == Weapon::Zap);
        let cold_egg = charged_eggs && !finishing && !grown && r.speed() < 14.;
        // Changing slots discards the charge. Keep a grown egg for the next pass.
        let keep_egg = club_eggs && grown && r.kit.handheld() == Weapon::Egg;
        for (i, item) in r.kit.slots.iter().enumerate() {
            let value = match item.weapon {
                // v71: an arc that found nobody comes back at the bot.
                Weapon::Zap if heats && backfiring => 0.,
                Weapon::Egg if cold_egg => 0.,
                Weapon::Zap if finishing && zap_clear => 3.6,
                Weapon::Zap if zap_hold && !zap_needs_alignment => 3.4,
                // Club riders snipe with a full charge from range. Pros unseat
                // with the starter and keep the Zap Cannon for the finish.
                Weapon::Zap if arcs && range > zap_reach => 0.,
                Weapon::Zap if !zap_cool => 0.,
                // On a lone rival at a gallop the full beam bites harder:
                // Rookies keep the Zap for a crowd or a slower moment.
                Weapon::Zap
                    if heats
                        && crowd == 0
                        && r.speed()
                            >= ZAP_LONE_SPEED.get(skill_at).copied().unwrap_or(f32::MAX) =>
                {
                    0.
                }
                Weapon::Zap
                    if modern
                        && !arcs
                        && !charging_zap
                        && ((skill == 2 && mind.vitality > 40)
                            || (skill == 1 && range < zap_min)) =>
                {
                    0.
                }
                Weapon::Seed if finishing && range < seed_range => 3.5,
                Weapon::Egg if finishing && range < 28. => 3.3,
                Weapon::Seed if range < seed_range => 3.2 + scrap,
                Weapon::Seed if !tactical || !knows => 0.6,
                Weapon::Egg if !tactical || !knows || range < 42. || keep_egg => 2.6,
                Weapon::Zap if self.schema < 35 && range > 4. => 3.,
                Weapon::Zap if zap_clear && (!zap_needs_alignment || zap_aligned()) => {
                    if charging_zap {
                        3.4
                    } else {
                        3.0 + ZAP_CROWD * crowd.min(3) as f32
                    }
                }
                _ => 0.,
            };
            if value > best && item.ammo > 0 {
                slot = i as u8 + 1;
                best = value;
            }
        }
        let pad = self.rules.map.pads()[mind.pad as usize];
        let swap = tactical
            && !carrying_cake
            && self.field.pads[mind.pad as usize] <= t
            && pad.1.distance_squared(r.pos) < 2.65
            && pad.0.weapon().is_some_and(|w| !carrying(w))
            && r.kit.slots[..Balance::at(self.schema).pickup_slots()]
                .iter()
                .all(|s| s.ammo > 0);
        if swap {
            let expendable = r.kit.slots[..Balance::at(self.schema).pickup_slots()]
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| {
                    (
                        s.weapon == Weapon::Zap,
                        u16::from(s.ammo) * 100
                            / u16::from(Balance::at(self.schema).ammo(s.weapon).max(1)),
                    )
                })
                .unwrap()
                .0;
            slot = expendable as u8 + 1;
        }
        // The carrier fires only the starter.
        if carrying_cake {
            slot = 0;
        }
        let armed = if slot > 0 {
            r.kit.slots[(slot - 1) as usize].weapon
        } else if tactical && r.kit.foot_ticks > 0 {
            Weapon::Sling
        } else {
            Weapon::Laser
        };
        // A Rookie follows the last sighting and underestimates a fast turn.
        let flight_age = wake as f32 * DT * if rookie { 0.75 } else { 1. };
        let lead = match armed {
            Weapon::Egg => (range
                / (36.
                    + horizontal(r.vel).dot(horizontal(direction_to_enemy).normalize_or_zero()))
                .max(12.))
            .min(1.4),
            Weapon::Seed if brawl => 0.,
            Weapon::Seed => (range / 70.).min(0.30),
            _ => 0.,
        };
        // The v70 shotgun's pellets land at once: nothing to lead.
        let flying = armed
            .projectile_speed()
            .filter(|_| !(brawl && armed == Weapon::Seed));
        let lead = if let Some(projectile_speed) = flying {
            let rel = horizontal(mind.velocity - r.vel);
            let offset = horizontal(direction_to_enemy + mind.velocity * flight_age);
            (0..3)
                .fold(lead, |dt, _| {
                    (offset + rel * dt).length() / projectile_speed
                })
                .min(1.4)
        } else {
            lead
        };
        let mut aim = if knows {
            direction_to_enemy + mind.velocity * flight_age + (mind.velocity - r.vel) * lead
                - Vec3::Y * 0.5
        } else {
            lane - r.pos
        };
        if self.schema >= 35 && armed == Weapon::Zap && (knows || zap_hold) {
            aim = zap_target - r.eye();
        }
        if knows && armed == Weapon::Egg {
            let target_floor = self
                .rules
                .map
                .trace(mind.aim, Vec3::NEG_Y * 25., 0., 0.)
                .map_or(mind.aim.y - 2., |(t, _)| mind.aim.y - t * 25.);
            let horizon = lead + flight_age;
            let predicted = (mind.aim.y - 0.65 + mind.velocity.y * horizon
                - 10. * horizon * horizon)
                .max(target_floor + 0.75);
            aim.y = predicted - r.eye().y - r.vel.y * lead + 6.5 * lead * lead;
        }
        let error = libm::sinf(((t / interval + phase) % 8192) as f32 * 1.73)
            * if rookie && knows {
                760.
            } else {
                490. - 160. * skill as f32
            };
        // A rider can aim independently while strafing toward a pickup or cover.
        let investigating =
            self.schema >= 16 && mind.opponent == 0 && mind.last_sensed > 0 && age < 42;
        let mut track = knows || investigating || zap_hold;
        if momentum_ride && skill == 2 && knows && !investigating && !zap_hold {
            // Shoot what is ahead and keep the nose on the lane rather than
            // backpedal to cover a rival behind. After a pass the rider turns
            // back on the line before taking aim again.
            let bearing = horizontal(direction_to_enemy).normalize_or_zero();
            track = range < 52. + 10. * skill as f32
                && if engaging {
                    speed < 10. || bearing.dot(flat_dir(r.vel)) > -0.3
                } else {
                    bearing.dot(line) > 0.17
                };
        }
        if investigating {
            aim = direction_to_enemy;
        } else if !track {
            aim = lane - r.pos;
        }
        let mut desired = (libm::atan2f(aim.x, aim.z) * 10430.378 + error) as i32 as i16;
        // A pro carries a bend in the air: sweep the view into the turn with
        // the matching strafe held, a little ahead of the travel direction.
        let travel = if speed > 1. {
            momentum::heading(r.vel)
        } else {
            r.yaw
        };
        let bend = momentum::heading(line).wrapping_sub(travel);
        let reach = horizontal(lane - r.pos).length();
        // Free travel: no rival in the sights and an open run to the lane point.
        // Leave time to settle onto a route point; the final goal can be overrun.
        let settle = if lane == goal { 0.5 } else { 0.9 };
        let cruising = momentum_ride && !track && !special && reach > (speed * settle).max(10.);
        let strafing = cruising
            && skill == 2
            && !r.grounded
            && bank.is_none()
            && speed > 2.
            && lane.y - r.pos.y <= 2.3;
        // Strafe toward the lane. Keep the current sweep until the lane is
        // clearly on the other side, which zig-zags along a straight.
        let sweep: i16 = if bend > 2000 {
            1
        } else if bend < -2000 {
            -1
        } else if r.yaw.wrapping_sub(travel) >= 0 {
            1
        } else {
            -1
        };
        if strafing {
            // Lead the travel direction by 17-25 degrees. That caps the gain
            // near 38 m/s, short of the 42 m/s ride limit.
            let into = i32::from(r.yaw.wrapping_sub(travel)) * i32::from(sweep);
            let offset = (into + 120).clamp(3130, 4600);
            desired = (i32::from(travel) + offset * i32::from(sweep) + error as i32) as i16;
        }
        let limit = 750 + skill as i16 * 240;
        let yaw = desired
            .wrapping_sub(r.yaw)
            .clamp(-limit, limit)
            .wrapping_add(r.yaw);
        let angle = f32::from(yaw) / 10430.378;
        let front = Vec3::new(libm::sinf(angle), 0., libm::cosf(angle));
        // Nobody dies: a thrown bot takes a person's moment to get its bearings
        // before it reaches for the saddle (0.6 s at Club, less at Pro).
        let bearings = 45 - 9 * skill as u16;
        let dazed = self.twists.is_some_and(Twists::nobody_dies)
            && r.kit.foot_ticks > 0
            && r.kit.foot_ticks < bearings;
        let mut buttons = if (!tactical || r.kit.foot_ticks > 0 || (swap && !s.used)) && !dazed {
            USE
        } else {
            0
        };
        if mischief && !dazed {
            // Tap honk on alternate ticks: the rules allow one per cooldown.
            let tap = t.is_multiple_of(2);
            let own = self
                .field
                .objects
                .iter()
                .find(|o| o.owner == id && o.kind == ObjectKind::Bird);
            if r.kit.foot_ticks > 0 {
                let gap = own.map_or(0., |o| horizontal(o.pos - r.pos).length());
                // Whistle a distant bird over, dive for a near one.
                if gap > 8. && tap {
                    buttons |= HONK;
                }
                let target = horizontal(goal - r.pos).length();
                if r.grounded && (3. ..6.).contains(&target) {
                    buttons |= SLIDE;
                }
            } else if tap
                && skill > 0
                && !carrying_cake
                && self.field.objects.iter().any(|o| {
                    o.kind == ObjectKind::Bird
                        && o.ammo == 0
                        && !self.allies(id, o.owner)
                        && o.pos.distance_squared(r.pos) < 12. * 12.
                })
            {
                // Shoo a rival's loose bird: it costs nothing but a button.
                buttons |= HONK;
            }
        }
        // The older hop-and-slide habit: hop above a walk, with a brief release
        // every 83 ticks.
        let mut hop = return_deck.is_none()
            && !power_run
            && horizontal(goal - r.pos).length() > 6.
            && r.kit.foot_ticks == 0
            && (r.speed() > 7. || r.pos.distance(lane) > 14.)
            && (t + phase) % 83 < 77;
        let mut slide = !power_run && r.grounded && r.speed() > 12. && (t + phase) % 220 < 26;
        if momentum_ride {
            // Gallop where the lane runs straight ahead and speed is still
            // building, and ride climbs on the ground where the hooves drive up
            // the grade. A rival's eye sits about 1.8 m above the floor.
            let pro = skill == 2;
            let climbing = lane.y - r.pos.y > 2.3;
            let building = speed < if pro { 23. } else { 16. }
                && bend.unsigned_abs() < 3640
                && front.dot(steer) > 0.5
                && (pro || !track);
            if r.grounded && (building || climbing) {
                hop = false;
            }
            // Pros strafe-jump open runs, flap over gaps and onto ledges, and
            // jump on a Coop spring to launch at a gallop.
            if pro && cruising && !climbing && speed > 2. {
                hop = true;
            }
            if pro && return_deck.is_some_and(|deck| horizontal(deck - r.pos).length() < 1.2) {
                hop = true;
            }
            if r.grounded && momentum::hurdle_ahead(self.rules.map, &r, steer) {
                hop = true;
            }
            if pro
                && !r.grounded
                && !r.flapped
                && r.vel.y < 0.
                && bank.is_none()
                && ((lane.y > r.pos.y + 0.6 && reach < 14.)
                    || momentum::gap_below(self.rules.map, &r))
            {
                // Release, then press again: one flap per airtime.
                hop = r.prev & JUMP == 0;
            }
            if bank.is_some() || on_line {
                // Hold the surf rather than hop off it, and a banking's
                // high line: its speed is in the hooves.
                hop = false;
            }
            // A pro belly slides through a close pass instead of braking with
            // the rival they are tracking behind the line of travel. Club riders
            // keep the older slide habit.
            let braking = track && speed > 9. && front.dot(steer) < 0.1;
            let pass = knows && range < 10. && flat_dir(r.vel).dot(steer) > 0.9;
            let sliding = r.prev & SLIDE != 0 && r.slide > 1;
            if pro {
                slide = r.grounded && speed > 15. && ((braking && pass) || sliding);
            }
        }
        if modern && t < mind.detour_until && r.grounded && r.kit.foot_ticks == 0 && r.speed() < 2.
        {
            // Pinned on a detour: hop, as a rider would, to clear a lip the
            // hooves cannot step over.
            hop = r.prev & JUMP == 0;
            slide = false;
        }
        if hop {
            buttons |= JUMP;
        }
        if slide {
            buttons = (buttons & !JUMP) | SLIDE;
        }
        // From v68 the slingshot takes the place of a laser too slow to fire,
        // by the same tier the trigger reads, the beam's hold included.
        // Basic training's Rookie has no sling: it holds its trigger as before,
        // and nothing comes of it below a trot.
        let cold = charged
            && !trainer
            && self.breakaway_on()
            && r.kit.foot_ticks == 0
            && s.gear.unwrap_or_default().tier(&r, t, self.schema) == LaserTier::Cold;
        // A rider racing to a pickup looks along their escape route. Gunners keep their target in view.
        let attack = match armed {
            Weapon::Laser if cold => {
                range < SLING_REACH[skill_at]
                    && (t / SLING_SPELL + phase) % 3 < SLING_SPELLS[skill_at]
            }
            Weapon::Seed => range < seed_range.min(17.),
            // A charging egg waits until it is worth the throw.
            Weapon::Egg if charged_eggs => range < 42. && (r.kit.charge >= 60 || finishing),
            Weapon::Egg => range < 42.,
            Weapon::Zap => !arcs || range < zap_reach,
            _ => range < 42. + 10. * skill as f32,
        };
        if armed == Weapon::Zap && r.kit.charge > 0 && !arcs {
            buttons |= FIRE;
        }
        // From v70: a rival ahead, and seen there for long enough to react.
        // A rival who slips out of the cone for a moment and back is still
        // the one the bot was reacting to.
        let held = s.sight.unwrap_or_default();
        let same = held.opponent == mind.opponent && held.since != 0;
        mind.sight = if !brawl || !knows {
            Sight::default()
        } else if ahead {
            Sight {
                opponent: mind.opponent,
                since: if same && t.saturating_sub(held.last) <= SIGHT_GRACE {
                    held.since
                } else {
                    t.max(1)
                },
                last: t.max(1),
            }
        } else if same && t.saturating_sub(held.last) <= SIGHT_GRACE {
            held
        } else {
            Sight::default()
        };
        let reacted = !brawl
            || (ahead
                && mind.sight.since != 0
                && t.saturating_sub(mind.sight.since) >= REACTION_TICKS[skill_at]);
        if knows
            && track
            && attack
            && age < interval + 2
            && desired.wrapping_sub(yaw).unsigned_abs() < 1500
        {
            // Below a trot a peck does nothing (v68): the sling answers.
            let pecking = range < 2.45
                && r.kit.foot_ticks == 0
                && !cold
                && (r.speed() > 12. || armed == Weapon::Laser);
            buttons |= if !pecking {
                if reacted { FIRE } else { 0 }
            } else if !charged {
                MELEE
            } else if r.recharge <= 1
                && s.last.buttons & MELEE == 0
                && (skill > 0 || (t / SLING_SPELL + phase).is_multiple_of(2))
            {
                // From v68 a peck is a fresh press, as a player's right click
                // is: let go, then press again once the beak is ready. A
                // Rookie is ready for it only half the time.
                MELEE
            } else {
                0
            };
        }
        // A part-charged Zap still finishes a dismounted jockey, and a pro
        // releases early on a badly hurt rider. Release as soon as the charge
        // covers the remaining health.
        if modern && !arcs && armed == Weapon::Zap && knows && r.kit.charge > 0 {
            let needed = u16::from(
                Balance::at(self.schema)
                    .charge_ticks(r.laser_power())
                    .max(1),
            );
            let dealt = (100 * u16::from(r.kit.charge) / needed).max(1);
            let health = u16::from(mind.vitality);
            // As last seen: a recovering jockey cannot be hurt yet.
            let exposed = mind.vitality != RECOVERING && mind.vitality != SHIELDED;
            let finish = health <= 1 || (skill == 2 && health <= 40);
            if finish
                && exposed
                && zap_clear
                && dealt >= health + if health <= 1 { 0 } else { 8 }
                && desired.wrapping_sub(yaw).unsigned_abs() < 200
            {
                buttons &= !FIRE;
            }
        }
        // Hold fire on a rival last seen shielded. A Zap charge keeps charging.
        if saddle_respawn && knows && mind.vitality == SHIELDED && (r.kit.charge == 0 || arcs) {
            buttons &= !(FIRE | MELEE);
        }
        if jousting && mind.vitality != SHIELDED {
            buttons = (buttons & !FIRE) | MELEE;
        } else if early && s.joust.is_some_and(|j| j.held + 2 >= crate::COUCH_TICKS) {
            // From v60 a peck is a tap: held on, it would lower the beak
            // close in, a joust nobody could see coming.
            buttons &= !MELEE;
        }
        // Bunting (v49): set a line for a chaser, slide under one ahead.
        let pad = self.rules.map.pads()[mind.pad as usize].1;
        let (set_line, keep_down, duck) = self.bot_bunting(id, &r, skill, phase, pad);
        if set_line {
            buttons |= USE;
        }
        // Breakaway (v52): Use is the gadget, pressed only when it pays.
        if self.breakaway_on() && r.kit.foot_ticks == 0 {
            buttons &= !USE;
            let facing = Input {
                yaw: r.yaw,
                pitch: r.pitch,
                ..Default::default()
            }
            .direction();
            if self.bot_breakaway_use(id, &r, facing) {
                buttons |= USE;
            }
        }
        if keep_down {
            buttons &= !JUMP;
        }
        if duck {
            buttons |= SLIDE;
        }
        let lift = armed == Weapon::Egg
            && !chasing_cake
            && r.hp > 60
            && r.grounded
            && !knows
            && goal.y - r.pos.y > 2.
            && r.pos.distance(lane) < 7.;
        if lift && !power_run {
            buttons = if tactical { FIRE } else { USE | FIRE };
        }
        // A pro with eggs to spare blasts off the ground on a long straight.
        let egg_slot = r
            .kit
            .slots
            .iter()
            .position(|slot| slot.weapon == Weapon::Egg && slot.ammo >= 2);
        let blast = momentum_ride
            && skill == 2
            && !carrying_cake
            && !knows
            && !power_run
            && !special
            && r.grounded
            && r.hp >= 75
            && r.recharge == 0
            && speed > 12.
            && horizontal(goal - r.pos).length() > 30.
            && front.dot(steer) > 0.97
            && (t + phase) % 600 < 2;
        if let Some(egg) = egg_slot.filter(|_| blast) {
            slot = egg as u8 + 1;
            buttons = FIRE | JUMP;
        }
        let blast = blast && egg_slot.is_some();
        let pitch = if (lift && !power_run) || blast {
            -31900
        } else {
            (libm::atan2f(aim.y, libm::hypotf(aim.x, aim.z)) * 20860.) as i16
        };
        // Team Frag: hold fire while a teammate is in the line of fire nearby.
        // A Zap charge fires when it fills or when the trigger is released, so
        // it keeps charging if it can and is otherwise abandoned.
        let zap_charge = r.kit.charge > 0
            && r.kit.handheld() == Weapon::Zap
            && !Balance::at(self.schema).zap_arcs();
        if teams && (buttons & (FIRE | MELEE) != 0 || zap_charge) {
            let line = Input {
                yaw,
                pitch,
                ..Default::default()
            }
            .direction();
            let target = knows.then_some(mind.aim);
            // From v39 check where both riders will be when the shot leaves,
            // after this tick's movement.
            let lead = if saddle_respawn { DT } else { 0. };
            if self.ally_in_line_ahead(
                id,
                r.eye() + r.vel * lead,
                line,
                target,
                HOLD_FIRE_REACH,
                // Crowded ledges with riders hopping past: a wider berth.
                if saddle_respawn {
                    1.2
                } else {
                    HOLD_FIRE_MARGIN
                },
                lead,
            ) {
                buttons &= !(FIRE | MELEE);
                let needed = Balance::at(self.schema).charge_ticks(r.laser_power());
                if zap_charge {
                    if r.kit.charge.saturating_add(1) < needed {
                        buttons |= FIRE;
                    } else {
                        slot = 0;
                    }
                }
            }
        }
        let (forward, side) = if jousting {
            // Full tilt at the rival: never ease off with the beak down.
            (127, (Vec3::Y.cross(front).dot(steer) * 127.) as i8)
        } else if strafing {
            (127, 127 * sweep as i8)
        } else {
            (
                (front.dot(steer) * 127.) as i8,
                (Vec3::Y.cross(front).dot(steer) * 127.) as i8,
            )
        };
        let (forward, side) = if pull_up { (0, 0) } else { (forward, side) };
        let mut forward = forward;
        // From v70 a Club rider with no rival ahead to shoot eases off at the
        // redline rather than hold it: firing only ahead, it fights less and
        // spent more of its riding there than the 2-8% a Club field aims at.
        if brawl && skill == 1 && !(knows && ahead) && !jousting && speed >= SpeedBand::REDLINE {
            forward = forward.min(0);
        }
        if refocusing {
            // Releasing a charged Zap would still fire. Holster it instead.
            buttons &= !(FIRE | MELEE);
            if zap_charge {
                slot = 0;
            }
        }
        if paced_recovery && (1..=REMOUNT_DELAY[skill_at]).contains(&r.kit.foot_ticks) {
            // A bot can run back to the saddle, but won't take it on the
            // first legal tick. Both Use and a jump tap can mount.
            buttons &= !(USE | JUMP);
        }
        // v71: a wreck with nobody in reach for its last burst is thrown
        // away, with the double press of Cycle a player would use.
        if heats
            && let Some(wreck) = zap_slot
            && zap_worn >= crate::ZAP_WRECK
            && !(knows && range < zap_reach)
            && buttons & FIRE == 0
        {
            match (t + phase) % 8 {
                0 | 1 => slot = wreck as u8 + 1,
                2 | 4 => buttons |= CYCLE,
                _ => {}
            }
        }
        // v71: lay the Golden Goose with a rival close behind, or in a crowd.
        if let Some(goose) = r
            .kit
            .slots
            .iter()
            .position(|x| x.weapon == Weapon::Goose && x.ammo > 0)
            .filter(|_| r.kit.foot_ticks == 0 && !trainer)
        {
            let travel = horizontal(r.vel).normalize_or_zero();
            let (mut behind, mut around) = (0, 0);
            for (&other, o) in &self.seats {
                if other == id || self.allies(id, other) || o.r.hp <= 0 || o.r.dead > 0 {
                    continue;
                }
                let offset = horizontal(o.r.pos - r.pos);
                let distance = offset.length();
                if distance < GOOSE_BEHIND && offset.dot(travel) < 0. {
                    behind += 1;
                }
                if distance < GOOSE_CROWD {
                    around += 1;
                }
            }
            if (behind > 0 && r.speed() > 8.) || around >= 3 {
                slot = goose as u8 + 1;
                if r.kit.handheld() == Weapon::Goose {
                    buttons |= FIRE;
                }
            }
        }
        if trainer {
            // Basic training's Rookie: a steady trot a newcomer can catch,
            // Laser Eyes only, a shot now and then, never at a rider on
            // foot, and no pecks, jousts, gadgets or hops.
            if r.speed() > TRAINER_SPEED {
                forward = forward.min(0);
            }
            // At the landing spot: ease off and wait there.
            if waiting.is_some_and(|spot| horizontal(spot - r.pos).length() < 6.) {
                forward = forward.min(0);
            }
            slot = 0;
            let rival_on_foot = self
                .seats
                .iter()
                .any(|(&other, o)| other != id && o.r.hp > 0 && o.r.kit.foot_ticks > 0);
            let shooting = (t / 120 + phase).is_multiple_of(3) && !rival_on_foot;
            buttons &= FIRE;
            if !shooting {
                buttons = 0;
            }
        }
        (
            Input {
                seq: t,
                view: t.saturating_sub(2),
                forward,
                side,
                yaw,
                pitch,
                slot: slot + 1,
                livery: crate::Appearance {
                    breed: phase as usize % 3,
                    rider: phase as usize % crate::RIDERS,
                    coat: phase as usize % crate::COATS,
                    trim: phase as usize % crate::TRIMS,
                    headwear: phase as usize % 3,
                    eyewear: phase as usize / 3 % 3,
                    neckwear: phase as usize / 7 % 3,
                    ..Default::default()
                }
                .pack(),
                buttons,
            },
            mind,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rookie_reacts_to_the_last_seen_throw_and_holsters_a_live_charge() {
        let rules = Rules {
            map: ArenaId::RedGorge,
            difficulty: 0,
            twists: Twists::STANDARD,
            ..Default::default()
        };
        let mut game = Game::new(rules, 19);
        // The charged Zap, before the arc of v68.
        game.schema = WEAPONS_VERSION - 1;
        let (phase, interval) = game.perception(1);
        game.tick_no = interval * 20 - phase % interval;
        let mut bot = Seat::new(game.grid_start(1, 0), true);
        bot.r.pos = Vec3::new(-14., 0., -18.);
        bot.r.yaw = 0;
        bot.r.kit.slots[0] = Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        };
        bot.r.kit.selected = 1;
        bot.r.kit.charge = 12;
        let mut target = Seat::new(game.grid_start(2, 0), false);
        target.r.pos = bot.r.pos + Vec3::Z * 14.;
        target.r.hp = 1;
        target.r.kit.foot_ticks = ROOKIE_REFOCUS;
        game.seats.insert(2, target);
        let (input, sighting) = game.think(1, &bot);
        assert_eq!(sighting.opponent, 2);
        assert_eq!(sighting.vitality, RECOVERING);
        assert_eq!(input.buttons & (FIRE | MELEE), 0);
        assert_eq!(input.slot, 1);
        bot.r.kit.choose(input.slot, false, true);
        assert_eq!(bot.r.kit.charge, 0);
        assert_eq!(bot.r.kit.slots[0].ammo, 3);
        // Passing the delay between looks must not reveal live target state.
        bot.mind = sighting;
        game.tick_no += 1;
        game.seats.get_mut(&2).unwrap().r.kit.foot_ticks += 1;
        assert_eq!(game.think(1, &bot).1.vitality, RECOVERING);
        game.tick_no += interval - 1;
        assert_eq!(game.think(1, &bot).1.vitality, 1);
        game.schema = COOP_XL_VERSION;
        game.seats.get_mut(&2).unwrap().r.kit.foot_ticks = ROOKIE_REFOCUS;
        assert_eq!(game.think(1, &bot).1.vitality, 1);
    }

    #[test]
    fn remount_reaction_is_a_bot_decision_only_in_new_speed_kills_matches() {
        for (difficulty, limit) in REMOUNT_DELAY.into_iter().enumerate() {
            let decide = |schema, twists, ticks| {
                let rules = Rules {
                    difficulty: difficulty as u8,
                    twists,
                    ..Rules::default()
                };
                let mut game = Game::from_recorded_rules(rules, 19, schema).unwrap();
                game.tick_no = 360;
                let mut bot = Seat::new(game.grid_start(1, 0), true);
                bot.r.kit.foot_ticks = ticks;
                bot.r.hp = 1;
                game.think(1, &bot).0.buttons
            };
            assert_eq!(decide(VERSION, Twists::STANDARD, limit) & (USE | JUMP), 0);
            assert_ne!(decide(VERSION, Twists::STANDARD, limit + 1) & USE, 0);
            assert_ne!(decide(VERSION, Twists(0), limit) & USE, 0);
            assert_ne!(decide(COOP_XL_VERSION, Twists::STANDARD, limit) & USE, 0);
        }
    }

    #[test]
    fn xl_bots_line_up_with_the_scaled_bridge_and_both_pit_spurs() {
        let map = ArenaId::CoopXl;
        for (end, x) in [(-1., -13.), (1., 18.25)] {
            let mut r = Rider::spawn(1, 0);
            r.pos = Vec3::Z * end;
            let bridge = map.pads()[4].1;
            let foot = map.scale_xz(Vec3::new(30.5, 0., 48. * end));
            let lip = map.scale_xz(Vec3::new(30.5, 10.2, 26. * end));
            assert_eq!(ramp_waypoint(map, r, bridge, true), Some(foot));
            r.pos = foot;
            assert_eq!(ramp_waypoint(map, r, bridge, true), Some(lip));
            let roof = map.scale_xz(Vec3::new(13. * end, 4.25, 59. * end));
            r.pos = roof.with_y(0.);
            let entry = map.scale_xz(Vec3::new(x, 0., 42. * end));
            assert_eq!(ramp_waypoint(map, r, roof, true), Some(entry));
            if end > 0. {
                // The old centre and the inside edge both need a realignment.
                for off_line in [13., 16.] {
                    r.pos = map.scale_xz(Vec3::new(off_line, 0., 43.));
                    assert_eq!(ramp_waypoint(map, r, roof, true), Some(entry));
                }
            }
            r.pos = entry;
            let top = map.scale_xz(Vec3::new(x, 4.25, 56. * end));
            assert_eq!(ramp_waypoint(map, r, roof, true), Some(top));
        }
    }

    #[test]
    fn an_obstructed_zap_charge_is_cancelled_without_spending_ammo() {
        let mut game = Game::new(
            Rules {
                map: ArenaId::RedGorge,
                ..Default::default()
            },
            19,
        );
        // The charged Zap, before the arc of v68.
        game.schema = WEAPONS_VERSION - 1;
        game.tick_no = 31;
        let mut bot = Seat::new(game.grid_start(1, 0), true);
        bot.r.pos = Vec3::new(-14., 0., -18.);
        bot.r.yaw = 16384;
        bot.r.kit.slots[0] = Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        };
        bot.r.kit.selected = 1;
        bot.r.kit.charge = 38;
        bot.mind.opponent = 2;
        bot.mind.aim = bot.r.eye() + Vec3::X * 8.;
        bot.mind.last_sensed = 30;
        bot.mind.plan_until = 200;
        assert!(
            game.rules
                .map
                .occluded(bot.r.eye(), bot.mind.aim - Vec3::Y * 0.5)
        );
        // From v36 the charge is kept while it builds, then dropped just before
        // it would fire into the wall.
        let mut early = bot.clone();
        early.r.kit.charge = 8;
        let building = game.think(1, &early).0;
        assert_eq!(building.slot, 2);
        assert_ne!(building.buttons & FIRE, 0);
        bot.r.kit.charge = Balance::current().charge_ticks(bot.r.laser_power()) - 2;
        let current = game.think(1, &bot).0;
        assert_eq!(current.slot, 1);
        let mut cancelled = bot.r.kit;
        cancelled.choose(current.slot, false, true);
        assert_eq!(cancelled.charge, 0);
        assert_eq!(cancelled.slots[0].ammo, 3);

        game.schema = 34;
        let legacy = game.think(1, &bot).0;
        assert_eq!(legacy.slot, 2);
        assert_ne!(legacy.buttons & FIRE, 0);
    }

    #[test]
    fn a_jockey_reaches_its_ostrich_with_a_wall_just_beyond_the_saddle() {
        let run = |schema| {
            let map = ArenaId::RedGorge;
            let mut game = Game::from_recorded_rules(
                Rules {
                    map,
                    ..Rules::default()
                },
                142,
                schema,
            )
            .unwrap();
            let id = 1004;
            let mut bot = Seat::new(game.grid_start(id, 0), true);
            let bird = Vec3::new(36.82, 0.001, 18.68);
            bot.r.pos = Vec3::new(39.42, 0.001, 18.8);
            bot.r.vel = Vec3::ZERO;
            bot.r.kit.foot_ticks = 60;
            bot.r.hp = 1;
            bot.mind.detour_until = 66;
            bot.mind.detour = bot.r.pos + Vec3::X * 5.;
            let delta = bird - bot.r.pos;
            let origin = bot.r.pos + Vec3::Y * 0.55;
            assert!(map.trace(origin, delta, RADIUS, 1.).is_none());
            assert!(
                map.trace(origin, delta.normalize() * 3., RADIUS, 1.)
                    .is_some()
            );
            game.seats.insert(id, bot);
            game.field
                .add(weapons::object(ObjectKind::Bird, id, bird, Vec3::ZERO, 0));
            for tick in 1..=60 {
                game.tick(Time::at_tick(tick, HZ).unwrap()).unwrap();
                if game.rider(id).unwrap().kit.foot_ticks == 0 {
                    return Some(tick);
                }
            }
            None
        };
        assert_eq!(run(19), None);
        assert!(run(VERSION).is_some_and(|ticks| ticks <= 20));
    }

    #[test]
    fn club_riders_without_eggs_keep_the_pickup_route_after_losing_sight_from_v61() {
        // The second seat is Club in both mixed fields.
        let id = 1002;
        let steer = |schema, difficulty, twists, ammo| {
            let rules = Rules {
                difficulty,
                twists,
                ..Rules::default()
            };
            let mut g = Game::from_recorded_rules(rules, 19, schema).unwrap();
            g.tick_no = 62;
            g.field.pads[4] = 1000;
            // Facing the rival's last position, with the egg pad just behind.
            let mut bot = Seat::new(g.grid_start(id, 0), true);
            bot.r.pos = rules.map.pads()[0].1 + Vec3::Z * 3.;
            bot.r.yaw = 0;
            bot.r.vel = Vec3::ZERO;
            bot.r.kit.slots[0] = Slot {
                weapon: Weapon::Egg,
                ammo,
            };
            bot.mind = Mind::sighted(2, bot.r.eye() + Vec3::Z * 16., 1);
            g.think(id, &bot).0.forward
        };
        assert!(steer(60, 1, Twists::STANDARD, 0) > 0);
        assert!(steer(VERSION, 1, Twists::STANDARD, 0) < 0);
        assert!(steer(VERSION, 1, Twists::STANDARD, 1) > 0);
        assert!(steer(VERSION, 0, Twists::STANDARD, 0) > 0);
        assert!(steer(VERSION, 2, Twists::STANDARD, 0) > 0);
        assert!(steer(VERSION, MIXED_FIELD, Twists::STANDARD, 0) > 0);
        assert!(steer(VERSION, MIXED_HEAVY, Twists::STANDARD, 0) < 0);
        assert!(steer(VERSION, 1, Twists::default(), 0) > 0);
    }

    #[test]
    fn club_riders_keep_a_grown_egg_for_the_next_pass_from_v61() {
        let slot = |schema, difficulty, charge| {
            let rules = Rules {
                difficulty,
                twists: Twists::STANDARD,
                ..Rules::default()
            };
            let mut g = Game::from_recorded_rules(rules, 19, schema).unwrap();
            g.tick_no = 31;
            let mut bot = Seat::new(g.grid_start(1, 0), true);
            bot.r.kit.slots[0] = Slot {
                weapon: Weapon::Egg,
                ammo: 2,
            };
            bot.r.kit.selected = 1;
            bot.r.kit.charge = charge;
            bot.mind = Mind::sighted(2, bot.r.eye() + Vec3::Z * 50., g.tick_no);
            bot.mind.vitality = 100;
            let input = g.think(1, &bot).0;
            if input.slot == 2 {
                assert_eq!(input.buttons & FIRE, 0, "still out of range");
            }
            input.slot
        };
        assert_eq!(slot(60, 1, 60), 1);
        assert_eq!(slot(VERSION, 1, 49), 1);
        assert_eq!(slot(VERSION, 1, 50), 2);
        assert_eq!(slot(VERSION, 1, 60), 2);
        assert_eq!(slot(VERSION, MIXED_HEAVY, 60), 2);
    }

    #[test]
    fn a_loaded_short_range_pickup_does_not_silence_the_starter_at_range() {
        let mut g = Game::new(Rules::default(), 19);
        g.tick_no = 31;
        let mut bot = Seat::new(g.grid_start(1, 0), true);
        bot.r.kit.slots = [
            Slot {
                weapon: Weapon::Seed,
                ammo: 8,
            },
            Slot {
                weapon: Weapon::Egg,
                ammo: 6,
            },
            Slot::default(),
        ];
        bot.mind.opponent = 2;
        bot.mind.aim = bot.r.eye() + Vec3::Z * 50.;
        bot.mind.last_sensed = g.tick_no;
        bot.sight = Some(Sight::ready(2));
        bot.mind.plan_until = 200;
        let (input, _) = g.think(1, &bot);
        assert_eq!(input.slot, 1);
        assert_ne!(input.buttons & FIRE, 0);
        bot.mind.aim = bot.r.eye() + Vec3::Z * 9.;
        assert_eq!(g.think(1, &bot).0.slot, 2);
    }

    #[test]
    fn a_legacy_bot_swaps_its_low_ammo_slot_at_the_power_station() {
        let mut g = Game::new_for_schema(Rules::default(), 19, 62);
        g.tick_no = 31;
        let mut bot = Seat::new(g.grid_start(1, 0), true);
        bot.r.pos = g.rules.map.pads()[4].1;
        bot.r.kit.slots = [
            Slot {
                weapon: Weapon::Seed,
                ammo: 8,
            },
            Slot {
                weapon: Weapon::Egg,
                ammo: 1,
            },
            Slot::default(),
        ];
        bot.mind.pad = 4;
        bot.mind.plan_until = 200;
        let (input, _) = g.think(1, &bot);
        assert_eq!(input.slot, 3);
        assert_ne!(input.buttons & USE, 0);
        bot.r.kit.choose(input.slot, false, true);
        bot.last = input;
        g.seats.insert(1, bot);
        g.interact(&[]);
        let kit = g.rider(1).unwrap().kit;
        assert_eq!(kit.slots[0].weapon, Weapon::Seed);
        assert_eq!(kit.slots[1].weapon, Weapon::Zap);
    }

    #[test]
    fn a_rider_behind_the_bot_needs_a_cue_to_draw_its_attention() {
        let mut g = Game::new(
            Rules {
                bots: 2,
                difficulty: 1,
                ..Rules::default()
            },
            1001,
        );
        // Seed matches the observing rider's ID so tick 26 is a perception tick.
        g.tick_no = 26;
        let observer = g.seats.get_mut(&1001).unwrap();
        observer.r.pos = Vec3::new(46., 0.16, -40.);
        observer.r.vel = Vec3::ZERO;
        observer.r.yaw = 0;
        let rival = &mut g.seats.get_mut(&1002).unwrap().r;
        rival.pos = Vec3::new(46., 0.16, -55.);
        rival.vel = Vec3::ZERO;
        rival.shot = 0;
        let look = |g: &Game| g.think(1001, &g.seats[&1001]);
        assert!(
            !g.rules
                .map
                .occluded(g.seats[&1001].r.eye(), g.seats[&1002].r.eye())
        );
        let mut old = g.clone();
        old.schema = 15;
        assert_eq!(look(&old).1.opponent, 1002);
        let (_, quiet) = look(&g);
        assert_eq!(quiet.opponent, 0, "stationary, silent rider behind the bot");
        assert_eq!(quiet.last_sensed, 0);

        g.seats.get_mut(&1002).unwrap().r.shot = 25;
        let (input, heard) = look(&g);
        assert_eq!(heard.opponent, 0);
        assert_eq!(input.buttons & (FIRE | MELEE), 0);
        assert_ne!(input.yaw, 0);
        assert_eq!(heard.aim, g.seats[&1002].r.eye());

        let mut turning = g.clone();
        let mut saw = None;
        let mut fired = None;
        for tick in 26..100 {
            turning.tick_no = tick;
            let (input, mind) = look(&turning);
            if mind.opponent != 0 {
                saw.get_or_insert(tick);
            }
            if input.buttons & FIRE != 0 {
                fired = Some(tick);
                break;
            }
            let bot = turning.seats.get_mut(&1001).unwrap();
            bot.r.yaw = input.yaw;
            bot.keep_mind(mind);
        }
        assert!(matches!((saw,fired), (Some(seen),Some(shot)) if seen > 26 && shot >= seen));
        println!("Rear shot heard at tick 26, acquired at {saw:?}, returned fire at {fired:?}");

        g.seats.get_mut(&1001).unwrap().r.yaw = i16::MIN;
        assert_eq!(look(&g).1.opponent, 1002);
        g.seats.get_mut(&1001).unwrap().r.yaw = 0;
        let rival = &mut g.seats.get_mut(&1002).unwrap().r;
        rival.shot = 0;
        rival.grounded = true;
        rival.vel = Vec3::Z * 12.;
        assert_eq!(look(&g).1.last_sensed, 26);
        g.seats.get_mut(&1002).unwrap().r.pos.z = -67.;
        assert_eq!(look(&g).1.last_sensed, 0);

        let bot = &mut g.seats.get_mut(&1001).unwrap().r;
        bot.pos = Vec3::new(-21.4, 0.004, -59.5);
        bot.yaw = 16384;
        let rival = &mut g.seats.get_mut(&1002).unwrap().r;
        rival.pos = Vec3::new(-17.3, 0.004, -59.5);
        rival.shot = 25;
        assert_eq!(look(&g).1.last_sensed, 0);
    }

    /// Run a lone bot and return the share of its mounted ticks at or above 18 m/s
    /// and its top speed.
    fn lone_ride(difficulty: u8, schema: u8) -> (f32, f32) {
        let mut game = Game::from_recorded_rules(
            Rules {
                bots: 1,
                seats: 1,
                difficulty,
                ..Rules::default()
            },
            77,
            schema,
        )
        .unwrap();
        let (mut fast, mut mounted, mut top) = (0, 0, 0f32);
        for tick in 1..=1800 {
            game.tick(Time::at_tick(tick, HZ).unwrap()).unwrap();
            let r = game.rider(1001).unwrap();
            if r.kit.foot_ticks == 0 && r.dead == 0 {
                mounted += 1;
                fast += u32::from(r.speed() >= 18.);
                top = top.max(r.speed());
            }
        }
        (fast as f32 / mounted as f32, top)
    }

    #[test]
    fn a_pro_builds_speed_from_v36_and_older_rules_keep_the_old_rider() {
        let (old_share, old_top) = lone_ride(2, 35);
        let (pro_share, pro_top) = lone_ride(2, VERSION);
        let (rookie_share, _) = lone_ride(0, VERSION);
        println!(
            "time at 18 m/s: v35 pro {old_share:.2} (top {old_top:.1}), \
             v36 pro {pro_share:.2} (top {pro_top:.1}), v36 rookie {rookie_share:.2}"
        );
        assert!(pro_share > old_share + 0.1, "{pro_share} vs {old_share}");
        assert!(
            pro_share > rookie_share + 0.1,
            "{pro_share} vs {rookie_share}"
        );
        // Same physics as a player: never past the ride limit.
        assert!(pro_top <= MAX_RIDE_SPEED + 0.01);
        // A rookie keeps the older habits: same speed profile as before.
        assert_eq!(lone_ride(0, VERSION).0, rookie_share);
    }

    #[test]
    fn a_part_charged_zap_finishes_a_dismounted_jockey_from_v36() {
        let mut game = Game::new(
            Rules {
                map: ArenaId::RedGorge,
                ..Default::default()
            },
            19,
        );
        // The charged Zap, before the arc of v68.
        game.schema = WEAPONS_VERSION - 1;
        game.tick_no = 31;
        let mut bot = Seat::new(game.grid_start(1, 0), true);
        bot.r.pos = Vec3::new(-14., 0., -18.);
        bot.r.vel = Vec3::ZERO;
        bot.r.kit.slots[0] = Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        };
        bot.r.kit.selected = 1;
        bot.r.kit.charge = 2;
        let mut jockey = Seat::new(game.grid_start(2, 0), false);
        jockey.r.pos = bot.r.pos + Vec3::Z * 14.;
        jockey.r.vel = Vec3::ZERO;
        jockey.r.hp = 1;
        jockey.r.kit.foot_ticks = 40;
        bot.mind.opponent = 2;
        bot.mind.aim = jockey.r.eye();
        bot.mind.vitality = 1;
        bot.mind.last_sensed = 30;
        bot.mind.plan_until = 200;
        bot.r.yaw = 0;
        assert!(
            !game
                .rules
                .map
                .occluded(bot.r.eye(), bot.mind.aim - Vec3::Y * 0.5)
        );
        game.seats.insert(2, jockey);
        let (current, _) = game.think(1, &bot);
        assert_eq!(current.slot, 2, "the Zap Cannon stays selected");
        assert_eq!(current.buttons & FIRE, 0, "release the part charge");

        // The bot goes by what it saw, not by the jockey's current state.
        game.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 5;
        assert_eq!(game.think(1, &bot).0.buttons & FIRE, 0);
        // A jockey last seen recovering cannot be hurt yet, so keep charging.
        let mut seen_recovering = bot.clone();
        seen_recovering.mind.vitality = RECOVERING;
        assert_ne!(game.think(1, &seen_recovering).0.buttons & FIRE, 0);
        game.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 40;

        // A rival out of sight for a moment keeps the charge going.
        let mut lost = bot.clone();
        lost.mind.vitality = 100;
        lost.mind.last_sensed = 1;
        let held = game.think(1, &lost).0;
        assert_eq!(held.slot, 2, "the charge is kept");
        assert_ne!(held.buttons & FIRE, 0);
        let mut gone = lost.clone();
        gone.mind.last_sensed = 0;
        game.tick_no = 200;
        gone.mind.plan_until = 400;
        assert_ne!(
            game.think(1, &gone).0.slot,
            2,
            "a long-gone rival frees the slot"
        );
        game.tick_no = 31;

        game.schema = 35;
        let legacy = game.think(1, &bot).0;
        assert_eq!(legacy.slot, 2);
        assert_ne!(legacy.buttons & FIRE, 0, "v35 bots always charge fully");
    }

    /// A Coop match with no other bots, and a bot with empty hands that has
    /// just seen a rival `range` metres dead ahead, moving at `speed`.
    fn empty_handed(schema: u8, difficulty: u8, range: f32, speed: f32) -> (Game, Seat) {
        let rules = Rules {
            bots: 0,
            difficulty,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let mut game = Game::from_recorded_rules(rules, 19, schema).unwrap();
        game.tick_no = 540;
        // No run for the Zap Cannon or new route to take the eyes elsewhere.
        game.field.pads[4] = 100_000;
        let mut bot = Seat::new(game.grid_start(1, 0), true);
        // Short of the first pad, so that even a pro keeps its eyes ahead.
        bot.r.pos = rules.map.pads()[0].1 - Vec3::Z * 8.;
        bot.r.yaw = 0;
        bot.r.vel = Vec3::Z * speed;
        bot.mind = Mind::sighted(2, bot.r.eye() + Vec3::Z * range, game.tick_no);
        bot.mind.vitality = 100;
        bot.mind.plan_until = 100_000;
        bot.sight = Some(Sight::ready(2));
        (game, bot)
    }

    /// The buttons the bot presses over three spells of the slingshot.
    fn presses(game: &mut Game, bot: &mut Seat) -> Vec<u8> {
        (540..540 + 3 * SLING_SPELL)
            .map(|tick| {
                game.tick_no = tick;
                bot.mind.last_sensed = tick;
                game.think(1, bot).0.buttons
            })
            .collect()
    }

    fn count(presses: &[u8], button: u8) -> usize {
        presses.iter().filter(|&&b| b & button != 0).count()
    }

    #[test]
    fn a_slow_bot_slings_within_reach_and_a_rookie_least_from_v68() {
        let mut shots = [0; 3];
        for difficulty in 0..3u8 {
            let reach = SLING_REACH[usize::from(difficulty)];
            let (mut game, mut bot) = empty_handed(VERSION, difficulty, reach - 3., 0.);
            shots[usize::from(difficulty)] = count(&presses(&mut game, &mut bot), FIRE);
            let (mut game, mut bot) = empty_handed(VERSION, difficulty, 40., 0.);
            assert_eq!(
                count(&presses(&mut game, &mut bot), FIRE),
                0,
                "out of reach"
            );
            // At a trot the laser is back, at its own longer range.
            let (mut game, mut bot) = empty_handed(VERSION, difficulty, 40., 11.);
            assert!(count(&presses(&mut game, &mut bot), FIRE) > 0);
            // Older rules hold the trigger as they always did.
            let (mut game, mut bot) = empty_handed(WEAPONS_VERSION - 1, difficulty, 40., 0.);
            assert!(count(&presses(&mut game, &mut bot), FIRE) > 0);
        }
        assert!(
            0 < shots[0] && shots[0] < shots[1] && shots[1] < shots[2],
            "{shots:?}"
        );
    }

    #[test]
    fn a_bot_pecks_with_fresh_presses_from_v68() {
        let (game, mut bot) = empty_handed(VERSION, 1, 1.8, 14.);
        let press = game.think(1, &bot).0.buttons;
        assert_eq!(press & (FIRE | MELEE), MELEE);
        // Still down from the last tick: let go before pecking again.
        bot.last.buttons = MELEE;
        assert_eq!(game.think(1, &bot).0.buttons & (FIRE | MELEE), 0);
        bot.last.buttons = 0;
        bot.r.recharge = 20;
        assert_eq!(game.think(1, &bot).0.buttons & (FIRE | MELEE), 0);

        // A Rookie is ready for it less often than a Club rider.
        let pecks = |difficulty| {
            let (mut game, mut bot) = empty_handed(VERSION, difficulty, 1.8, 14.);
            count(&presses(&mut game, &mut bot), MELEE)
        };
        assert!(0 < pecks(0) && pecks(0) < pecks(1));

        // Below a trot no peck lands, so the sling answers instead.
        let (mut game, mut bot) = empty_handed(VERSION, 1, 1.8, 0.);
        let slow = presses(&mut game, &mut bot);
        assert_eq!(count(&slow, MELEE), 0);
        assert!(count(&slow, FIRE) > 0);

        // Older rules hold Peck down.
        let (game, mut bot) = empty_handed(WEAPONS_VERSION - 1, 1, 1.8, 14.);
        bot.last.buttons = MELEE;
        assert_eq!(game.think(1, &bot).0.buttons & (FIRE | MELEE), MELEE);
    }

    /// One whole tick of a Club bot and a standing rival `range` metres ahead.
    fn face_off(range: f32, speed: f32) -> Game {
        let rules = Rules {
            bots: 0,
            difficulty: 1,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let mut game = Game::new(rules, 19);
        // A tick inside one of the bot's slingshot spells.
        let spell = (3 - game.perception(1).0 % 3) % 3 + 6;
        game.tick_no = spell * SLING_SPELL;
        let at = Vec3::new(0., 0.004, -18.);
        let mut bot = Seat::new(game.grid_start(1, 0), true);
        bot.r.pos = at;
        bot.r.yaw = 0;
        bot.r.vel = Vec3::Z * speed;
        let mut rival = Seat::new(game.grid_start(2, 0), false);
        rival.r.pos = at + Vec3::Z * range;
        rival.r.vel = Vec3::ZERO;
        bot.mind = Mind::sighted(2, rival.r.eye(), game.tick_no);
        bot.mind.vitality = 100;
        bot.sight = Some(Sight::ready(2));
        game.seats.insert(1, bot);
        game.seats.insert(2, rival);
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        game
    }

    #[test]
    fn a_bot_fires_the_sling_and_its_trigger_never_pecks_from_v68() {
        let slow = face_off(8., 0.);
        assert_eq!(slow.rider(1).unwrap().kit.last_weapon, Weapon::Sling);
        assert!(slow.rider(2).unwrap().hp < 100);
        // Just past its own pecking distance, inside a player's old reach.
        let near = face_off(2.8, 14.);
        assert_eq!(near.rider(1).unwrap().kit.last_weapon, Weapon::Laser);
        assert!(near.rider(1).unwrap().shot > 0);
    }

    /// A bot of `difficulty` riding along `travel` at `speed`, with a rival
    /// seen `behind` metres the other way, then turned to face them. The
    /// bot's view turns as it likes; it keeps its sight between ticks as a
    /// match does. Returns the ticks it fired on, counted from the start.
    fn ride_past(schema: u8, difficulty: u8, speed: f32, ticks: u32, turn_at: u32) -> Vec<u32> {
        let (mut game, mut bot) = empty_handed(schema, difficulty, 15., speed);
        // Past the first pad, which lies behind with the rival: a Pro keeps
        // its eyes on the way to its pad.
        bot.r.pos = game.rules.map.pads()[0].1 + Vec3::Z * 8.;
        // The rival stays put, 15 m behind the bot's direction of travel.
        let rival = bot.r.eye() - Vec3::Z * 15.;
        bot.mind.aim = rival;
        bot.sight = Some(Sight::default());
        bot.r.yaw = i16::MIN;
        let mut fired = Vec::new();
        for n in 0..ticks {
            let tick = 540 + n;
            game.tick_no = tick;
            // Turned round: now riding toward the rival.
            bot.r.vel = Vec3::Z * if n < turn_at { speed } else { -speed };
            bot.mind.last_sensed = tick;
            bot.mind.aim = rival;
            let (input, mind) = game.think(1, &bot);
            bot.keep_mind(mind);
            bot.r.yaw = input.yaw;
            if input.buttons & FIRE != 0 {
                fired.push(n);
            }
        }
        fired
    }

    #[test]
    fn a_bot_running_away_never_shoots_back_over_its_shoulder_from_v70() {
        for difficulty in 0..3u8 {
            for speed in [12., 20., 30.] {
                let fired = ride_past(VERSION, difficulty, speed, 300, u32::MAX);
                assert!(fired.is_empty(), "skill {difficulty} at {speed}: {fired:?}");
            }
        }
        // Older rules turned and fired while running away.
        let fired = ride_past(BRAWL_VERSION - 1, 1, 20., 300, u32::MAX);
        assert!(!fired.is_empty(), "v69 shot back");
    }

    #[test]
    fn a_bot_that_turns_to_face_fires_after_its_reaction_delay_from_v70() {
        let turn_at = 120;
        let mut first = [0; 2];
        // A Pro keeps its nose on the lane to its pad (v36), wherever the
        // rival is, so the Rookie and the Club rider show the delay here.
        for difficulty in 0..2usize {
            let fired = ride_past(VERSION, difficulty as u8, 20., 300, turn_at);
            let Some(&shot) = fired.first() else {
                panic!("skill {difficulty} never fired once it faced the rival");
            };
            assert!(
                shot >= turn_at + REACTION_TICKS[difficulty],
                "skill {difficulty}: {shot}"
            );
            assert!(shot < turn_at + 90, "skill {difficulty}: {shot}");
            first[difficulty] = shot;
        }
        // A Rookie takes longer to react than a Club rider, and a Pro least.
        assert!(REACTION_TICKS[0] > REACTION_TICKS[1] && REACTION_TICKS[1] > REACTION_TICKS[2]);
        assert!(first[0] > first[1], "{first:?}");
    }

    #[test]
    fn the_fire_cone_follows_travel_at_a_run_and_facing_when_still() {
        let mut r = Rider::spawn(1, 0);
        r.yaw = 0;
        // Running along +Z, facing back the other way.
        r.vel = Vec3::Z * 20.;
        r.yaw = i16::MIN;
        let side = |degrees: f32| {
            let a = degrees.to_radians();
            Vec3::new(libm::sinf(a), 0., libm::cosf(a))
        };
        for skill in 0..3 {
            assert!(fire_cone(skill, &r, side(0.)));
            assert!(!fire_cone(skill, &r, side(180.)));
            assert!(!fire_cone(skill, &r, side(90.)));
        }
        // A Rookie's cone is the narrowest.
        assert!(!fire_cone(0, &r, side(60.)));
        assert!(fire_cone(2, &r, side(60.)));
        // Nearly still, the body faces where it looks, with a wider cone.
        r.vel = Vec3::Z * 1.;
        assert!(fire_cone(0, &r, side(180.)));
        assert!(fire_cone(2, &r, side(70.)));
        assert!(!fire_cone(2, &r, side(0.)));
    }

    #[test]
    fn a_bot_takes_up_the_shotgun_only_close_from_v70() {
        let choose = |schema: u8, range: f32, speed: f32| {
            let (game, mut bot) = empty_handed(schema, 1, range, speed);
            bot.r.kit.slots[0] = Slot {
                weapon: Weapon::Seed,
                ammo: Balance::at(schema).ammo(Weapon::Seed),
            };
            // The first carried slot is the input's second choice.
            game.think(1, &bot).0.slot == 2
        };
        assert!(choose(VERSION, 6., 4.));
        assert!(!choose(VERSION, 14., 4.));
        // Older rules took it up further out.
        assert!(choose(BRAWL_VERSION - 1, 14., 4.));
    }
}
