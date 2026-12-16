//! Local self-blast and rider contact prediction. The authority decides damage, frags and mount ownership.
use super::*;

#[derive(Clone, Copy)]
struct LocalBlast {
    fired: u32,
    impact: u32,
    point: Vec3,
}

// Limit extrapolation to 400 ms even when a connection goes quiet.
const RUN_AHEAD: f32 = 24.;

#[derive(Clone, Copy, Default)]
struct Leg {
    start_tick: f32,
    origin: Vec3,
    step: Vec3,
}

struct Run {
    index: usize,
    legs: [Leg; 4],
    count: usize,
    clear_ticks: f32,
    rebound_at: u32,
}

impl Run {
    /// Sweep once per snapshot, then reuse the path while replaying pending
    /// inputs. The same floor threshold and four contact limit as movement
    /// let a leader run up a bank without forecasting through walls or roofs.
    fn trace(map: ArenaId, index: usize, from: Vec3, step: Vec3, height: f32, lift: f32) -> Self {
        let run = Self::trace_from(map, index, from, step, height, lift);
        if run.clear_ticks >= RUN_AHEAD {
            return run;
        }
        // A packed position can be just inside a wall, and only meet the
        // next section of it some ticks later. Leave the run unchanged if
        // the required displacement exceeds the packing error or moves the
        // feet vertically.
        let feet = from + Vec3::Y * (0.035 + lift);
        let mut repaired_feet = feet;
        let mut repaired_step = step;
        map.separate(
            &mut repaired_feet,
            &mut repaired_step,
            RADIUS,
            height - lift,
        );
        let repair = repaired_feet - feet;
        if !(1e-8..=0.015_f32.powi(2)).contains(&repair.length_squared()) || repair.y.abs() > 0.001
        {
            return run;
        }
        let repaired = Self::trace_from(map, index, from + repair, repaired_step, height, lift);
        if repaired.clear_ticks > run.clear_ticks {
            repaired
        } else {
            run
        }
    }

    fn trace_from(
        map: ArenaId,
        index: usize,
        from: Vec3,
        step: Vec3,
        height: f32,
        lift: f32,
    ) -> Self {
        let mut run = Self {
            index,
            legs: [Leg::default(); 4],
            count: 0,
            clear_ticks: 0.,
            rebound_at: 0,
        };
        let clearance = Vec3::Y * (0.035 + lift);
        let mut leg = Leg {
            start_tick: 0.,
            origin: from,
            step,
        };
        // The surface struck by the previous leg.
        let mut prior: Option<Vec3> = None;
        for next in &mut run.legs {
            *next = leg;
            run.count += 1;
            let remaining = RUN_AHEAD - leg.start_tick;
            let Some((fraction, normal)) = map.trace(
                leg.origin + clearance,
                leg.step * remaining,
                RADIUS,
                height - lift,
            ) else {
                run.clear_ticks = RUN_AHEAD;
                break;
            };
            let elapsed = fraction * remaining;
            run.clear_ticks = leg.start_tick + elapsed;
            // A glancing impact retains motion parallel to the wall. A
            // head-on hit has no reliable exit direction to extrapolate.
            let mut slide = leg.step - normal * leg.step.dot(normal).min(0.);
            // Where a bank meets a wall, sliding off one turns straight back
            // into the other. Run along the crease between them, or the legs
            // are used up in a tick and the rival looks parked.
            if let Some(other) = prior.filter(|&other| {
                elapsed < 1. && normal.y.max(other.y) > 0.68 && slide.dot(other) < -1e-6
            }) && let Some(crease) = normal.cross(other).try_normalize()
            {
                slide = crease * leg.step.dot(crease);
            }
            prior = Some(normal);
            if run.clear_ticks >= RUN_AHEAD
                || normal.y < -0.5
                || (normal.y <= 0.68
                    && slide.with_y(0.).length_squared()
                        < leg.step.with_y(0.).length_squared() * GLANCE_KEEP.powi(2))
            {
                break;
            }
            leg.origin += leg.step * elapsed + normal * 0.001;
            leg.start_tick = run.clear_ticks;
            leg.step = slide;
        }
        run
    }

    fn sample(&self, age: f32) -> (Vec3, Vec3) {
        let at = age.min(self.clear_ticks);
        let legs = &self.legs[..self.count];
        let index = legs
            .partition_point(|leg| leg.start_tick <= at)
            .saturating_sub(1);
        let leg = legs[index];
        (leg.origin + leg.step * (at - leg.start_tick), leg.step)
    }
}

#[derive(Default)]
struct ContactForecast {
    tick: u32,
    steps: usize,
    riders: [Vec<Remote>; 4],
    runs: Vec<Run>,
    moving: Vec<Remote>,
}

impl ContactForecast {
    // Replay the rival's outgoing path, otherwise they charge into us again
    // on every pending input. A new snapshot replaces this estimate.
    fn record_rebound(&mut self, map: ArenaId, tick: u32, rebound: rider_contact::Rebound) {
        if let Some(run) = self.runs.iter_mut().find(|run| run.index == rebound.index) {
            *run = Run::trace(
                map,
                rebound.index,
                rebound.start,
                rebound.velocity.with_y(0.) * DT,
                rebound.height,
                0.,
            );
            run.rebound_at = tick - self.tick;
        }
    }

    fn at(&mut self, tick: u32) -> Option<&[Remote]> {
        let age = tick.saturating_sub(self.tick);
        let index = (age as usize).min(self.steps).checked_sub(1)?;
        let short = &self.riders[index];
        if self.runs.is_empty() {
            return Some(short);
        }
        self.moving.clone_from(short);
        for run in &self.runs {
            let rider = &mut self.moving[run.index];
            let run_age = age.saturating_sub(run.rebound_at) as f32;
            let until = (RUN_AHEAD - run.rebound_at as f32).min(run.clear_ticks);
            let (pos, step) = run.sample(run_age.min(until));
            rider.xyz = pack(pos);
            if run_age > until {
                rider.speed = 0;
            } else if run.rebound_at != 0 || step != run.legs[0].step {
                rider.speed = (step.with_y(0.).length() * (7. / DT)) as u8;
                rider.heading = (libm::atan2f(step.x, step.z) * 10430.378) as i32 as i16;
            }
        }
        Some(&self.moving)
    }
}

/// A mounted rider an obstacle strikes hard enough is thrown, as the host
/// will decide a few ticks before its snapshot says so. Only the jockey's
/// movement is foreseen: the damage and the loose bird stay the host's.
fn foresee_throw(r: &mut Rider, bump: crate::movers::Bump, tick: u32, fling: bool) {
    if bump.blow < crate::movers::UNSEAT_BLOW
        || r.hp <= 0
        || r.dead != 0
        || r.kit.foot_ticks != 0
        || crate::matchplay::shield_left(r, tick, VERSION) > 0
    {
        return;
    }
    let angle = f32::from(r.yaw) / 10430.378;
    let right = Vec3::new(libm::cosf(angle), 0., -libm::sinf(angle));
    r.hurt_side = if (bump.at - r.pos).dot(right) >= 0. {
        -1
    } else {
        1
    };
    companion::throw_off(r, fling);
}

/// Our own loose bird as a snapshot showed it, and the pace the remount
/// forecast starts it at. Kept only while remount tracing is on.
#[derive(Clone, Copy, Debug, Default)]
pub struct BirdSeen {
    pub tick: u32,
    pub ack: u32,
    pub at: Vec3,
    pub wire_velocity: Vec3,
    pub pace: Vec3,
    pub returning: bool,
    pub flee_left: u8,
    /// The previous snapshot's tick, when the pace came from two places.
    pub paced_from: Option<u32>,
}

/// One step of the remount forecast, for network diagnostics.
#[derive(Clone, Copy, Debug, Default)]
pub struct RemountStep {
    /// The tick the step was predicted for, and the input it replayed.
    pub tick: u32,
    pub seq: u32,
    pub rider: Vec3,
    pub bird: Vec3,
    pub bird_velocity: Vec3,
    pub returning: bool,
    pub flee_left: u8,
    pub foot_ticks: u16,
    pub mounting: u8,
    pub grounded: bool,
    /// Use, a fresh jump or a pending one asked for the saddle.
    pub wants: bool,
    pub landed: bool,
    pub recovering: bool,
    pub reach: bool,
    pub mounted: bool,
}

/// What the remount forecast did since a snapshot: the bird it started
/// from and each step it took.
#[derive(Clone, Debug, Default)]
pub struct RemountTrace {
    pub seen: Option<BirdSeen>,
    pub steps: Vec<RemountStep>,
}

/// A jockey on foot who jumps or holds use with their own bird in reach
/// is back in the saddle, where the bird is, at its speed. The bird is
/// carried on from the last snapshot at the speed it had there.
#[allow(clippy::too_many_arguments)]
fn foresee_remount(
    own: &mut Option<MovingObject>,
    fling: bool,
    returns: bool,
    pace: f32,
    r: &mut Rider,
    i: Input,
    edge: u8,
    map: ArenaId,
    bodies: &[(Vec3, f32)],
    trace: Option<(&mut Vec<RemountStep>, u32)>,
) {
    let Some(bird) = own else {
        return;
    };
    if r.kit.foot_ticks == 0 || r.hp <= 0 || r.dead != 0 {
        return;
    }
    // Time on foot runs on as the host counts it, before it looks for a bird.
    r.kit.foot_ticks = r.kit.foot_ticks.saturating_add(1);
    let jump = edge & JUMP != 0;
    let pending = r.kit.mounting > 0;
    r.kit.mounting = if jump {
        6
    } else {
        r.kit.mounting.saturating_sub(1)
    };
    let landed = !fling || r.grounded || r.kit.foot_ticks > HZ as u16;
    // The bird moves after the jockey, as the host moves its field.
    companion::advance(map, bird, Some(*r));
    let (at, vel) = (bird.pos, bird.vel);
    let wants = i.buttons & USE != 0 || jump || pending;
    let mounts = wants && !r.kit.recovering_on_foot() && landed && map.can_mount(r, at);
    if let Some((steps, tick)) = trace {
        steps.push(RemountStep {
            tick,
            seq: i.seq,
            rider: r.pos,
            bird: at,
            bird_velocity: vel,
            returning: bird.kind == ObjectKind::ReturningBird,
            flee_left: bird.ammo,
            foot_ticks: r.kit.foot_ticks,
            mounting: r.kit.mounting,
            grounded: r.grounded,
            wants,
            landed,
            recovering: r.kit.recovering_on_foot(),
            reach: map.can_mount(r, at),
            mounted: mounts,
        });
    }
    if mounts {
        r.pos = at;
        r.vel = vel.clamp_length_max(pace);
        r.kit.foot_ticks = 0;
        r.kit.mounting = 0;
        *own = None;
    } else if returns && r.kit.foot_ticks >= RUN_BACK_CAP_TICKS + STRANDED_TICKS {
        // A second and a half past the cap the host calls no more: a bird
        // out of reach is set down beside its rider, clear of the bodies
        // the last snapshot showed, and one in reach stays put.
        if (bird.kind != ObjectKind::Bird || !map.can_mount(r, bird.pos))
            && let Some(spot) = beside(map, r, bodies)
        {
            bird.kind = ObjectKind::Bird;
            bird.pos = spot;
            bird.vel = Vec3::ZERO;
            bird.launch = Vec3::ZERO;
            bird.ammo = 0;
        }
    } else if returns && r.kit.foot_ticks >= RUN_BACK_CAP_TICKS && bird.kind == ObjectKind::Bird {
        // The cap: the host calls the bird back to its rider.
        bird.kind = ObjectKind::ReturningBird;
        bird.launch = Vec3::ZERO;
        bird.ammo = 0;
    }
}

#[derive(Default)]
pub struct RiderPredictor {
    blasts: Vec<LocalBlast>,
    emp: Option<breakaway::StationaryEmp>,
    contact_forecast: Option<Box<ContactForecast>>,
    /// The last snapshot had our beak down (v50): turns are limited.
    couched: bool,
    /// The head is down for a charged joust (v68).
    charging: bool,
    /// The match is played under Breakaway (v52).
    breakaway: bool,
    /// The grappling hook we swing on, from the last snapshot.
    hook: Option<(Vec3, f32)>,
    /// When our laser beam stops holding.
    beam_until: u32,
    /// From v60: the authority has us in a wake the last snapshot left out
    /// (a rival behind a wall), so prediction drafts as the authority does.
    hidden_draft: bool,
    /// The last snapshot's tick, and whether the authority had us drafting.
    seen: u32,
    drafted: bool,
    /// The match plays the v68 weapons, and we hold a gadget there.
    weapons: bool,
    laden: bool,
    /// From v69 an obstacle's throw is foreseen as the host decides it, and
    /// how: flung on under Nobody dies, or off to the side.
    throws: bool,
    fling: bool,
    /// The most a remount carries on of the bird's speed (v73: 20 m/s).
    remount_pace: f32,
    /// Our own bird as the last snapshot had it, and its speed (v69): a
    /// remount onto it is foreseen as the host will decide it.
    bird: Option<MovingObject>,
    /// Every other rider and loose bird as the last snapshot placed them:
    /// where the host will not set a stranded bird down.
    bodies: Vec<(Vec3, f32)>,
    /// The loose bird of the last snapshot the forecast has us riding now.
    ridden: Option<u32>,
    /// Remount tracing for network diagnostics: what the forecast did since
    /// the last snapshot, and since the one before. Off unless asked for.
    tracing: bool,
    trace: RemountTrace,
    traced: RemountTrace,
}

impl RiderPredictor {
    /// Keep a trace of the remount forecast (diagnostics only).
    pub fn trace_remounts(&mut self, on: bool) {
        self.tracing = on;
    }
    /// The remount forecast since the snapshot before the last, and since
    /// the last: the prediction a new snapshot corrects, and its replay.
    pub fn remount_traces(&self) -> (&RemountTrace, &RemountTrace) {
        (&self.traced, &self.trace)
    }
    pub fn observe_rivals(&mut self, current: &Snapshot, previous: Option<&Snapshot>) {
        self.couched = current.couched && current.version >= crate::COUCHED_TURN_VERSION;
        self.charging = self.couched && current.version >= crate::matchplay::WEAPONS_VERSION;
        self.breakaway = current.twists.breakaway()
            && (!current.practice || crate::gallery::is_course(current.arena.map));
        self.hook = current.breakaway.and_then(|b| b.hook());
        self.emp = breakaway::StationaryEmp::read(current).filter(|_| self.breakaway);
        self.seen = current.tick;
        self.weapons = current.version >= crate::matchplay::WEAPONS_VERSION;
        self.throws = current.version >= crate::matchplay::BEAM_VERSION;
        self.fling = current.twists.nobody_dies();
        self.remount_pace = crate::matchplay::remount_speed(current.version);
        // Any saddle lets a jockey take another bird: leave that to the host.
        self.bird = (self.throws && !current.twists.any_saddle())
            .then(|| {
                current
                    .arena
                    .objects
                    .iter()
                    .find(|o| o.id == current.arena.own_bird && o.kind.is_bird())
            })
            .flatten()
            .map(|o| {
                let at = unpack(o.xyz);
                // Whole metres a second on the wire: the bird's last two
                // places, a few ticks apart, give its pace far closer.
                let wire = Vec3::from_array(o.velocity.map(f32::from));
                let pace = previous
                    .filter(|p| p.tick < current.tick && current.tick - p.tick <= 12)
                    .and_then(|p| {
                        let b = p
                            .arena
                            .objects
                            .iter()
                            .find(|b| b.id == o.id && b.kind == o.kind)?;
                        let span = current.tick - p.tick;
                        // A loose bird loses 6% of its speed each tick, so weigh
                        // the run to give its pace at the last of them.
                        let ticks = if o.kind == ObjectKind::Bird && b.life_left == 0 {
                            (0..span).map(|k| libm::powf(0.94, -(k as f32))).sum()
                        } else {
                            span as f32
                        };
                        let run = at - unpack(b.xyz);
                        let pace = (run.with_y(0.) / ticks).with_y(run.y / span as f32) / DT;
                        // The wire rounds each part to the nearest whole m/s. A
                        // pace far outside that was a bird set down or knocked
                        // between the two, and the wire's word is the better one.
                        let off = (pace - wire).abs().max_element();
                        (off <= 1.).then(|| pace.clamp(wire - 0.5, wire + 0.5))
                    })
                    .unwrap_or(wire);
                let mut bird = weapons::object(o.kind, current.id, at, pace, 0);
                bird.id = o.id;
                bird.ammo = o.life_left;
                // A fleeing bird runs on the way it was sent; a returning
                // one finds its own way, as the host's does.
                bird.launch = if o.life_left > 0 {
                    pace.with_y(0.) / companion::FLEE_SPEED
                } else {
                    Vec3::ZERO
                };
                bird
            });
        self.bodies.clear();
        self.ridden = None;
        if self.bird.is_some() {
            let riders = current
                .others
                .iter()
                .filter(|o| o.id != current.id && o.hp > 0)
                .map(|o| (o.position(), if o.mounted { 0.86 } else { RADIUS }));
            let birds = current
                .arena
                .objects
                .iter()
                .filter(|o| o.kind.is_bird() && o.id != current.arena.own_bird)
                .map(|o| (unpack(o.xyz), 0.86));
            self.bodies.extend(riders.chain(birds));
        }
        if self.tracing {
            self.traced = std::mem::take(&mut self.trace);
            self.trace.seen = self.bird.as_ref().and_then(|bird| {
                let o = current.arena.objects.iter().find(|o| o.id == bird.id)?;
                Some(BirdSeen {
                    tick: current.tick,
                    ack: current.own.ack,
                    at: bird.pos,
                    wire_velocity: Vec3::from_array(o.velocity.map(f32::from)),
                    pace: bird.vel,
                    returning: bird.kind == ObjectKind::ReturningBird,
                    flee_left: bird.ammo,
                    // The pace came from two places when it is not the wire's.
                    paced_from: previous
                        .filter(|_| bird.vel != Vec3::from_array(o.velocity.map(f32::from)))
                        .map(|p| p.tick),
                })
            });
        }
        self.laden = current
            .breakaway
            .is_some_and(|b| b.gadget() != breakaway::Gadget::None);
        self.drafted = current.drafting;
        self.hidden_draft = current.version >= ROUND_13_VERSION
            && current.drafting
            && !crate::movement::in_slipstream(
                &current.own,
                current
                    .others
                    .iter()
                    .filter(|o| o.id != current.id)
                    .filter_map(crate::Wake::of),
            );
        if let Some(forecast) = &mut self.contact_forecast {
            forecast.steps = 0;
            forecast.runs.clear();
        }
        let Some(previous) = previous.filter(|frame| frame.arena.map == current.arena.map) else {
            return;
        };
        let span = current.tick.saturating_sub(previous.tick);
        let runs = self.breakaway && current.version >= ARENA_CONTROL_VERSION;
        if span == 0
            || span > (if runs { 18 } else { 9 })
            || current.others.is_empty()
            || current.outcome.is_some()
        {
            return;
        }
        let forecast = self.contact_forecast.get_or_insert_default();
        forecast.tick = current.tick;
        // Sparse snapshots provide a weaker estimate when a rival turns or hits cover.
        forecast.steps = if span <= 2 { forecast.riders.len() } else { 2 };
        let predicted = &mut forecast.riders[..forecast.steps];
        for rivals in &mut *predicted {
            rivals.clone_from(&current.others);
        }
        let max_motion = (MAX_RIDE_SPEED * span as f32 * DT + 0.125).powi(2);
        for (index, rider) in current.others.iter().enumerate() {
            let Some(prior) = previous.others.iter().find(|other| other.id == rider.id) else {
                continue;
            };
            if rider.hp == 0 || prior.hp == 0 || rider.mounted != prior.mounted {
                continue;
            }
            let from = rider.position();
            let movement = from - prior.position();
            let horizontal = movement.with_y(0.);
            if horizontal == Vec3::ZERO || movement.length_squared() > max_motion {
                continue;
            }
            let height = hit_height(rider.motion.crouched(), rider.mounted);
            // A snapshot can acknowledge inputs well behind its own tick.
            // Freezing a galloping rival after two ticks makes the follower
            // repeatedly collide with a bird that has already moved on.
            // Trust a run only when observed motion agrees with the bearing.
            // A single airborne frame on a falling bank does not stop
            // horizontal motion. Use the same cross-check through takeoff.
            if runs
                && let Some((direction, speed)) = rider.travel()
                && horizontal.normalize().dot(direction) > 0.82
                && from.distance_squared(current.own.pos) < 36. * 36.
            {
                let step = direction * (speed * DT);
                // The horizontal body sweep otherwise freezes an airborne
                // rival on the low edge it is already jumping over. Allow
                // one step of foot clearance and cap the rise at jump speed.
                // Keep the head at full height so tall cover still stops it.
                let vertical_step = if !rider.motion.grounded() {
                    let observed = movement.y / span as f32;
                    // Two airborne snapshots can establish a descent.
                    // Keep the full body in the sweep while falling.
                    let falling = !prior.motion.grounded() && observed < -0.02;
                    observed.clamp(if falling { -8.4 * DT } else { 0. }, 8.4 * DT)
                } else {
                    0.
                };
                let lift = if vertical_step > 0.01 { 0.34 } else { 0. };
                let run = Run::trace(
                    current.arena.map,
                    index,
                    from,
                    step.with_y(vertical_step),
                    height,
                    lift,
                );
                forecast.runs.push(run);
                continue;
            }
            if span > 9 || rider.hp != prior.hp {
                continue;
            }
            for (age, rivals) in predicted.iter_mut().enumerate() {
                let delta = horizontal * ((age + 1) as f32 / span as f32);
                let clear = current
                    .arena
                    .map
                    .trace(from + Vec3::Y * 0.035, delta, RADIUS, height)
                    .map_or(1., |(fraction, _)| fraction);
                rivals[index].xyz = pack(from + delta * clear);
            }
        }
        if span > 9 && forecast.runs.is_empty() {
            forecast.steps = 0;
        }
    }

    pub fn reconcile(&mut self, ack: u32, alive: bool) {
        self.blasts
            .retain(|b| alive && b.fired <= ack && b.impact > ack);
    }
    pub fn step(&mut self, r: &mut Rider, i: Input, practice: bool, tick: u32, world: &ArenaView) {
        let _ = self.step_with_rivals(r, i, practice, tick, world, &[], &[]);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_rivals(
        &mut self,
        r: &mut Rider,
        i: Input,
        practice: bool,
        tick: u32,
        world: &ArenaView,
        others: &[Remote],
        allies: &[u64],
    ) -> Option<Weapon> {
        let mut i = r.spawn_input(i);
        // Only the authority knows which bird a jockey has mounted.
        // Before the first acknowledgement the personal bird is already
        // known locally. Afterwards use the confirmed mount, including swaps.
        if !self.breakaway || r.ack != 0 || i.slot & crate::ARENA_MOVEMENT == 0 {
            i.livery = r.livery;
        }
        let edge = i.buttons & !r.prev;
        let prior = r.prev;
        let before = r.vel;
        let was = crate::surface::kind_under(world.map, r.pos, VERSION);
        let charging = self.charging && self.couched;
        i.slot &= !crate::CHARGING_MOVEMENT;
        if charging {
            i.slot |= crate::CHARGING_MOVEMENT;
        }
        let contacts = self
            .contact_forecast
            .as_mut()
            .and_then(|forecast| forecast.at(tick))
            .unwrap_or(others);
        // Past the rival forecast a wake is only where a rival used to be. A
        // long-lead client would gather speed behind it for the rest of the
        // replay, so it starts no slipstream the authority has not reported.
        let stale = tick.saturating_sub(self.seen) > RUN_AHEAD as u32 && !self.drafted;
        if self.breakaway {
            if stale {
                crate::movement::move_breakaway_drafting(
                    world.map, r, i, practice, VERSION, None, false,
                );
            } else if self.hidden_draft {
                crate::movement::move_breakaway_drafting(
                    world.map, r, i, practice, VERSION, None, !practice,
                );
            } else {
                let rivals = if i.slot & ARENA_MOVEMENT != 0 {
                    contacts
                } else {
                    others
                };
                crate::movement::move_breakaway_among(world.map, r, i, practice, rivals);
            }
        } else {
            move_on(world.map, r, i, practice);
        }
        if self.couched && r.kit.foot_ticks == 0 {
            crate::movement::couched_carve(world.map, r, before, charging, VERSION);
        }
        // The same obstacles, in the same places, as the authority has them.
        // The authority throws after the tick's lifts, so this does too.
        let throw = if self.weapons
            && let Some(bump) = crate::movers::collide(world.map, tick, r)
        {
            Some(bump)
        } else if !practice {
            // A spill off ice or oil, as the authority will judge it.
            crate::surface::spill(world.map, was, r, i, VERSION)
        } else {
            None
        };
        if !practice {
            crate::lifts::apply(world.map, tick, r, i, VERSION);
        }
        if let Some(bump) = throw
            && self.throws
            && !practice
        {
            foresee_throw(r, bump, tick, self.fling);
        }
        if !practice {
            // From v57 Breakaway's bird runs back, as under Nobody dies.
            let (fling, returns) = (self.fling, self.fling || self.breakaway);
            let trace = self.tracing.then_some((&mut self.trace.steps, tick));
            let bodies = &self.bodies;
            let own = self.bird.as_ref().map(|b| b.id);
            foresee_remount(
                &mut self.bird,
                fling,
                returns,
                self.remount_pace,
                r,
                i,
                edge,
                world.map,
                bodies,
                trace,
            );
            if self.bird.is_none() && own.is_some() {
                self.ridden = own;
            }
        }
        if let Some((anchor, length)) = self.hook.filter(|_| r.kit.foot_ticks == 0) {
            swing(r, anchor, length);
        }
        let tier = if self.breakaway {
            breakaway::rider_tier(&mut self.beam_until, r, tick, VERSION)
        } else {
            LaserTier::Classic
        };
        // Shot effects use confirmed impact endpoints from the last snapshot.
        let confirmed = (r.shot, r.kit.last_weapon);
        // As the authority reads Peck under v68: a fresh press with no gadget,
        // from the Peck key or right click.
        let (mut attack, mut attack_edge) = (i, edge);
        if self.weapons {
            let clicked = edge & USE != 0 && prior & MELEE == 0;
            if !self.laden && clicked {
                attack.buttons |= MELEE;
                attack_edge |= MELEE;
            }
            if self.laden || attack_edge & MELEE == 0 {
                attack.buttons &= !MELEE;
            }
        }
        let close = if weapons::prepare_attack(r, attack, attack_edge, VERSION) {
            world.close_peck(r.eye(), i.direction(), others, 0, allies)
        } else {
            None
        };
        let local_shot = weapons::trigger(0, r, attack, tick, tick, close, VERSION, tier)
            // The arc is live most ticks; it is heard once a bite, as on the host.
            .filter(|s| {
                !(self.weapons && s.weapon == Weapon::Zap)
                    || tick.is_multiple_of(crate::matchplay::ZAP_EVERY)
            });
        // Weapon cues keep the observed rivals.
        if let Some(rebound) =
            rider_contact::predict(world, r, contacts, self.breakaway, self.ridden)
            && let Some(forecast) = &mut self.contact_forecast
        {
            forecast.record_rebound(world.map, tick, rebound);
        }
        (r.shot, r.kit.last_weapon) = confirmed;
        if let Some(s) = &local_shot
            && s.weapon == Weapon::Egg
        {
            // Any egg that immediately meets track geometry can push the shooter. Plan the
            // collision in input time so a rewind only reapplies the outstanding impulse.
            let mut pos = s.eye;
            let mut vel =
                s.velocity + s.dir.normalize_or_zero() * Weapon::Egg.projectile_speed().unwrap();
            for dt in 0..12 {
                vel.y -= weapons::EGG_GRAVITY * DT;
                let delta = vel * DT;
                let dir = delta.normalize_or_zero();
                let limit = world
                    .map
                    .trace(pos, delta, 0., 0.)
                    .map(|(t, _)| t * delta.length());
                let sign = weapons::sign_intersection(
                    world.map,
                    &world.sign_damage,
                    pos,
                    dir,
                    limit.unwrap_or(delta.length()),
                );
                if let Some(dist) = sign.map(|(_, t)| t).or(limit) {
                    self.blasts.push(LocalBlast {
                        fired: i.seq,
                        impact: i.seq.saturating_add(dt),
                        point: pos + dir * (dist - 0.015).max(0.),
                    });
                    break;
                }
                pos += delta;
            }
        }
        for blast in &self.blasts {
            if blast.impact == i.seq {
                weapons::push_owner(world.map, r, blast.point);
            }
        }
        self.blasts
            .retain(|b| i.seq.saturating_sub(b.impact) <= 160);
        // The host resolves the blast after movement. Tick here is world
        // time, which can be well ahead of this rider's input sequence.
        if let Some(emp) = self.emp
            && tick == emp.impact
            && emp.forecast(r)
        {
            self.emp = None;
            self.hook = None;
            self.couched = false;
        }
        local_shot.map(|shot| shot.weapon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rival_contacts_forecast_short_motion_without_crossing_the_arena_rim() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                ..Rules::default()
            },
            7,
        );
        let mut previous = game.snapshot(1001).unwrap();
        previous.tick = 60;
        previous.others[0].xyz = pack(Vec3::new(-66.7, 11.48, -29.9));
        let mut current = previous.clone();
        current.tick += 1;
        current.others[0].xyz = pack(Vec3::new(-67.1, 11.48, -29.9));

        let mut predictor = RiderPredictor::default();
        predictor.observe_rivals(&current, Some(&previous));
        let estimated = predictor.contact_forecast.as_mut().unwrap().at(65).unwrap()[0].position();
        assert!(estimated.x < -67.1 && estimated.x >= -arena::HALF_WIDTH);
        assert_eq!(estimated.y, current.others[0].position().y);

        current.others[0].hp -= 1;
        predictor.observe_rivals(&current, Some(&previous));
        assert_eq!(
            predictor.contact_forecast.as_mut().unwrap().at(65).unwrap()[0].xyz,
            current.others[0].xyz
        );

        current.tick += 12;
        predictor.observe_rivals(&current, Some(&previous));
        assert!(
            predictor
                .contact_forecast
                .as_mut()
                .unwrap()
                .at(75)
                .is_none()
        );
    }

    #[test]
    fn head_on_prediction_uses_the_outgoing_path_until_the_next_snapshot() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            7,
        );
        let mut current = game.snapshot(1001).unwrap();
        current.tick = 100;
        current.arena.objects.clear();
        current.own.pos = Vec3::new(0., 0.001, -32.);
        current.own.vel = Vec3::Z * 31.;
        current.own.grounded = true;
        let mut other = current.own;
        other.pos.z += 2.1;
        other.vel = Vec3::NEG_Z * 6.;
        current.others = vec![Remote::from_rider(1002, other, current.tick)];
        let mut previous = current.clone();
        previous.tick -= 1;
        other.pos -= other.vel * DT;
        previous.others = vec![Remote::from_rider(1002, other, previous.tick)];

        let mut p = RiderPredictor::default();
        p.observe_rivals(&current, Some(&previous));
        let mut rider = current.own;
        p.step_with_rivals(
            &mut rider,
            Input {
                seq: 1,
                view: 100,
                slot: ARENA_MOVEMENT,
                forward: 127,
                ..Default::default()
            },
            false,
            101,
            &current.arena,
            &current.others,
            &[],
        );
        let forecast = p.contact_forecast.as_mut().unwrap();
        assert_eq!(forecast.runs[0].rebound_at, 1);
        let after = forecast.at(102).unwrap()[0];
        assert!(after.travel().unwrap().0.z > 0.95);
        assert!(after.position().z > current.others[0].position().z);
        assert!(forecast.at(110).unwrap()[0].position().z > after.position().z);
        assert_eq!(forecast.at(125).unwrap()[0].speed, 0);
        assert!(current.others[0].travel().unwrap().0.z < 0.);

        // A new snapshot replaces the rebound, and a missing sample drops it.
        p.observe_rivals(&current, Some(&previous));
        let forecast = p.contact_forecast.as_mut().unwrap();
        assert!(forecast.at(102).unwrap()[0].travel().unwrap().0.z < 0.);
        p.observe_rivals(&current, None);
        assert!(p.contact_forecast.as_mut().unwrap().at(102).is_none());
    }

    #[test]
    fn sparse_snapshots_do_not_turn_a_running_leader_into_a_stationary_wall() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            7,
        );
        let mut current = game.snapshot(1001).unwrap();
        current.tick = 100;
        current.own.pos = Vec3::new(0., 0.001, -32.);
        current.own.vel = Vec3::Z * 24.;
        current.own.grounded = true;
        current.arena.objects.clear();
        let mut leader = current.own;
        leader.pos.z += 1.85;
        for (gap, grounded) in [(6, true), (6, false), (12, false)] {
            let mut leader = leader;
            let mut previous = current.clone();
            previous.tick -= gap;
            leader.grounded = grounded;
            current.others = vec![Remote::from_rider(1002, leader, current.tick)];
            leader.pos.z -= 24. * DT * gap as f32;
            leader.grounded = true;
            previous.others = vec![Remote::from_rider(1002, leader, previous.tick)];
            let mut p = RiderPredictor::default();
            p.observe_rivals(&current, Some(&previous));
            let mut rider = current.own;
            // The follower is drafting on a clear straight.
            // A stationary copy would arrest the follower after just two ticks.
            for n in 1..=21 {
                p.step_with_rivals(
                    &mut rider,
                    Input {
                        seq: n,
                        view: 100,
                        slot: ARENA_MOVEMENT,
                        forward: 127,
                        ..Default::default()
                    },
                    false,
                    current.tick + n,
                    &current.arena,
                    &current.others,
                    &[],
                );
            }
            let distance = rider.pos.z - current.own.pos.z;
            assert!(distance > 7.5, "leader blocked the run at {distance} m");
        }
    }

    #[test]
    fn a_follower_on_the_coop_bend_does_not_brake_for_the_floor() {
        // Two runs from the 8- and 16-seat bandwidth-limited loopback.
        // In each a level sweep touches a driveable bank within four ticks.
        for (from, velocity) in [
            (Vec3::new(-57.5, 4.2, -59.), Vec3::new(-12., 0., 24.2)),
            (Vec3::new(-60.4, 4.7, -54.9), Vec3::new(-4.2, 0., 21.2)),
        ] {
            let map = ArenaId::Coop;
            let step = velocity * DT;
            let (_, surface) = map
                .trace(from + Vec3::Y * 0.035, step * 8., RADIUS, HEIGHT)
                .expect("this fixture must encounter the rising bank");
            assert!(surface.y > 0.68);
            let run = Run::trace(map, 0, from, step, HEIGHT, 0.);
            assert_eq!(run.sample(0.).0, from);
            let mut previous = from;
            for tick in 1..=15 {
                let pos = run.sample(tick as f32).0;
                assert!(
                    (pos - previous).dot(step) > 0.85 * step.length_squared(),
                    "leader froze at tick {tick} from {from:?}: {pos:?}"
                );
                previous = pos;
            }
            assert!(previous.y > from.y);
            assert_eq!(run.sample(RUN_AHEAD), run.sample(RUN_AHEAD + 1.));
        }
    }

    #[test]
    fn a_leader_glances_along_the_coop_barrier_without_crossing_it() {
        let map = ArenaId::Coop;
        let from = Vec3::new(61.6, 4.7, 43.8);
        let step = Vec3::new(0.4, 0., -30.3) * DT;
        let (distance, wall) = map
            .trace(from + Vec3::Y * 0.035, step * 15., RADIUS, HEIGHT)
            .unwrap();
        assert!(wall.y.abs() < 0.05);
        let hit = from + step * 15. * distance;
        let run = Run::trace(map, 0, from, step, HEIGHT, 0.);
        let (exit, slide) = run.sample(15.);
        assert!(exit.z < hit.z - 2. && exit.x < hit.x - 1., "{exit:?}");
        assert!((exit - hit).dot(wall) >= -0.002);
        assert!(slide.dot(wall).abs() < 0.002);
    }

    #[test]
    fn a_long_replay_does_not_draft_behind_where_a_rival_used_to_be() {
        let fastest = |ahead: f32| {
            let game = Game::new(
                Rules {
                    seats: 2,
                    bots: 2,
                    twists: Twists::STANDARD,
                    ..Rules::default()
                },
                7,
            );
            let mut snap = game.snapshot(1001).unwrap();
            snap.arena.objects.clear();
            snap.practice = false;
            snap.drafting = false;
            snap.own.pos = Vec3::new(0., 0.001, -40.);
            snap.own.vel = Vec3::Z * 25.;
            snap.own.grounded = true;
            snap.own.yaw = 0;
            let mut leader = snap.own;
            leader.pos.z += ahead;
            snap.others = vec![Remote::from_rider(1002, leader, snap.tick)];
            let mut p = RiderPredictor::default();
            p.observe_rivals(&snap, None);
            let mut r = snap.own;
            let mut fastest = 0_f32;
            for n in 1..=48 {
                let i = Input {
                    forward: 127,
                    ..Default::default()
                };
                p.step_with_rivals(
                    &mut r,
                    i,
                    false,
                    snap.tick + n,
                    &snap.arena,
                    &snap.others,
                    &[],
                );
                fastest = fastest.max(r.speed());
            }
            fastest
        };
        // In range from the start, the wake pulls as it does on the host.
        let near = fastest(40.);
        // In range only after half a second, by which time the rival has gone.
        let far = fastest(59.);
        assert!(near > 28. && far < 26.5, "{near} and {far}");
    }

    #[test]
    fn a_flying_jockey_keeps_moving_without_leaving_a_slipstream() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                twists: Twists::STANDARD,
                ..Default::default()
            },
            7,
        );
        let mut s = game.snapshot(1001).unwrap();
        s.tick = 690;
        s.own.pos = Vec3::new(2.2, 0., -85.8);
        let mut other = s.own;
        other.kit.foot_ticks = 25;
        other.hp = 1;
        other.pos = Vec3::new(1.1, 1.1, -85.2);
        other.vel = -Vec3::X * 17.;
        s.others = vec![Remote::from_rider(1002, other, 690)];
        let mut prior = s.clone();
        prior.tick -= 6;
        other.pos -= 6. * DT * other.vel;
        prior.others = vec![Remote::from_rider(1002, other, 684)];
        let mut p = RiderPredictor::default();
        p.observe_rivals(&s, Some(&prior));
        let future = &p.contact_forecast.as_mut().unwrap().at(702).unwrap()[0];
        assert!(future.position().x < -2.);
        assert!(Wake::of(future).is_none());
    }

    #[test]
    fn a_rising_run_forecasts_over_a_low_edge_but_stops_at_the_rim() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            7,
        );
        let mut snap = game.snapshot(1001).unwrap();
        snap.tick = 100;
        let mut run = |pos: Vec3, velocity: Vec3| {
            snap.own.pos = pos - velocity * 0.1;
            let mut leader = snap.own;
            leader.pos = pos;
            leader.vel = velocity;
            leader.grounded = false;
            snap.others = vec![Remote::from_rider(1002, leader, 100)];
            let mut prior = snap.clone();
            prior.tick -= 6;
            leader.pos -= velocity * 0.1;
            prior.others = vec![Remote::from_rider(1002, leader, 94)];
            let mut p = RiderPredictor::default();
            p.observe_rivals(&snap, Some(&prior));
            p.contact_forecast.as_mut().unwrap().at(119).unwrap()[0].position()
        };
        // The takeoff approaching the low edge in The Coop.
        let over = run(Vec3::new(29.9, 0.602, 54.17), Vec3::new(7.2, 6., 24.9));
        assert!(over.z > 59., "{over:?}");
        let rim = run(Vec3::new(-67.1, 11.48, -29.9), Vec3::new(-24., 6., 0.));
        assert!(rim.x < -67.1 && rim.x >= -arena::HALF_WIDTH, "{rim:?}");
    }
}

#[cfg(test)]
mod quantized_wall_tests {
    use super::*;

    #[test]
    fn a_packed_parallel_run_does_not_stop_at_the_wall_seam() {
        let map = ArenaId::Coop;
        let from = unpack(pack(Vec3::new(62.481, 1.366, -41.65071)));
        let step = Vec3::new(0., -0.0203125, -0.5619048);
        let run = Run::trace(map, 0, from, step, HEIGHT, 0.);
        assert!(run.sample(0.).0.x > from.x);
        assert!(run.sample(10.).0.z < -47.0);
    }

    #[test]
    fn a_running_forecast_on_the_bank_keeps_the_original_path() {
        let from = unpack(pack(Vec3::new(-61.03879, 4.53459, -10.94281)));
        let step = Vec3::new(-0.1335156, 0.021875, 0.2280801);
        let run = Run::trace(ArenaId::Coop, 0, from, step, HEIGHT, 0.34);
        let original = Run::trace_from(ArenaId::Coop, 0, from, step, HEIGHT, 0.34);
        assert_eq!(run.clear_ticks, RUN_AHEAD);
        assert_eq!(run.sample(10.), original.sample(10.));
    }

    #[test]
    fn a_packed_run_passes_a_wall_seam_a_few_strides_ahead() {
        // A recorded pair galloping nose to tail: the follower braked to a
        // walk behind a leader the forecast had parked at this seam.
        let from = unpack(pack(Vec3::new(62.4766, 1.3672, -41.4922)));
        let step = Vec3::new(0., 0.0442708, -0.4595238);
        let run = Run::trace(ArenaId::Coop, 0, from, step, HEIGHT, 0.34);
        assert_eq!(run.clear_ticks, RUN_AHEAD);
    }

    #[test]
    fn a_run_follows_the_crease_between_the_bank_and_a_wall() {
        // A recorded rider met an angled wall on the bank and ran on up it.
        // The follower was predicted to brake behind a leader stopped there.
        let from = unpack(pack(Vec3::new(-61.5477, 4.6868, -10.3358)));
        let step = Vec3::new(0.92, 0., 33.826) * DT;
        let run = Run::trace(ArenaId::Coop, 0, from, step, HEIGHT, 0.);
        assert!(run.clear_ticks > 10., "{}", run.clear_ticks);
        let (pos, step) = run.sample(10.);
        assert!(pos.z > -7. && pos.x < -62., "{pos:?}");
        assert!(step.length() > 0.4, "{step:?}");
    }

    #[test]
    fn correcting_the_start_does_not_extend_a_run_through_a_head_on_wall() {
        let from = Vec3::new(-67.1, 11.48, -29.9);
        let step = Vec3::new(-24., -7., 0.) * DT;
        let run = Run::trace(ArenaId::Coop, 0, from, step, HEIGHT, 0.);
        assert_eq!(run.sample(0.).0, from);
        assert!(run.clear_ticks < 10.);
        assert!(run.sample(10.).0.x >= -arena::HALF_WIDTH);
    }
}
