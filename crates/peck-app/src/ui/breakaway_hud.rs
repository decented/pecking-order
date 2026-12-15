//! Breakaway (v52): the laser's level and charge, the gadget in hand, the
//! EMP's warning, the hot egg's fuse and where the crates are.
use super::*;
use peck_session::{Gadget, ObjectKind};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Cue {
    #[default]
    Idle,
    Tug,
    Pluck,
    Anchor,
    Swing,
    Nearby,
    Plant,
    Busy,
    BindGadget,
}

impl Cue {
    fn opportunity(self) -> bool {
        matches!(
            self,
            Self::Tug | Self::Pluck | Self::Anchor | Self::Nearby | Self::Plant
        )
    }

    fn control(self, gadget: Gadget, key: &str) -> String {
        if self == Self::BindGadget {
            return "BIND GADGET".to_owned();
        }
        if !use_is_bound(key) {
            return "BIND USE".to_owned();
        }
        match self {
            Self::Busy => format!("{key} · WAIT"),
            Self::Swing => format!("RELEASE {key}"),
            _ if gadget == Gadget::Hook => format!("HOLD {key}"),
            _ => format!("TAP {key}"),
        }
    }

    fn advice(self, gadget: Gadget) -> &'static str {
        match self {
            Self::BindGadget => "Set Use gadget in Controls",
            Self::Tug => "Tug now · 16 m/s to pluck",
            Self::Pluck => "Pluck now · keep the rider in sight",
            Self::Anchor => "Hold to swing · release to let go",
            Self::Swing => "Let go to fly straight",
            Self::Nearby => "EMP follows you · stay close for 2 s",
            Self::Plant => "Nearest rider · no aim needed",
            Self::Busy if gadget == Gadget::Rod => "Wait for the EMP to clear",
            Self::Busy => "Wait for the hot egg to hatch",
            Self::Idle => gadget.hint(),
        }
    }
}

fn gadget_cue(s: &Snapshot, aim: glam::Vec3) -> Cue {
    let Some(b) = s.breakaway else {
        return Cue::Idle;
    };
    if s.own.hp <= 0 || s.own.dead > 0 || s.own.kit.foot_ticks > 0 {
        return Cue::Idle;
    }
    let gadget = b.gadget();
    if gadget == Gadget::Hook && b.hook.is_some() {
        return Cue::Swing;
    }
    if b.uses == 0 {
        return Cue::Idle;
    }
    let active = |kind| s.arena.objects.iter().any(|o| o.kind == kind);
    match gadget {
        Gadget::Rod if b.emp > 0 || active(ObjectKind::EmpWarning) => Cue::Busy,
        Gadget::HotEgg if b.egg > 0 || active(ObjectKind::HotEgg) => Cue::Busy,
        _ if !s.gadget_in_range(aim) => Cue::Idle,
        Gadget::Hook => Cue::Anchor,
        Gadget::Lasso if s.own.speed() >= peck_session::LASSO_PLUCK_SPEED => Cue::Pluck,
        Gadget::Lasso => Cue::Tug,
        Gadget::Rod => Cue::Nearby,
        Gadget::HotEgg => Cue::Plant,
        Gadget::None => Cue::Idle,
    }
}

pub(super) fn gadget_colour(gadget: peck_session::Gadget) -> Color32 {
    let [r, g, b] = crate::equipment::gadget_color(gadget);
    Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8)
}

/// Compute targeting and timing once per seat. The centre reminder and the
/// inventory row both describe the same moment, even while the player aims.
#[derive(Clone, Copy)]
pub(super) struct GadgetHint<'a> {
    key: &'a str,
    cue: Cue,
    swap_crate: Option<u32>,
    opacity: f32,
}

impl<'a> GadgetHint<'a> {
    pub(super) fn for_rider(
        ctx: &egui::Context,
        s: &Snapshot,
        aim: glam::Vec3,
        key: &'a str,
        calm: bool,
        dedicated_key: bool,
    ) -> Self {
        let mut hint = Self {
            key,
            cue: Cue::Idle,
            swap_crate: None,
            opacity: 0.,
        };
        let Some(b) = s.breakaway else {
            return hint;
        };
        let holding = s.own.kit.foot_ticks == 0
            && s.own.hp > 0
            && s.own.dead == 0
            && b.gadget() != Gadget::None;
        hint.swap_crate = gadget_swap_crate(s, b.gadget());
        if holding && hint.swap_crate.is_none() {
            if use_is_bound(key) {
                hint.cue = gadget_cue(s, aim);
            } else if dedicated_key {
                hint.cue = Cue::BindGadget;
            }
        }
        let held = if holding { (b.gadget, b.uses) } else { (0, 0) };
        let shown = ctx.data_mut(|data| {
            data.get_temp_mut_or_default::<Prompt>(prompt_id(s.id))
                .update(s.tick, held, hint.cue, calm)
        });
        if holding && hint.swap_crate.is_none() && b.emp == 0 && b.egg == 0 {
            hint.opacity = shown;
        }
        hint
    }

    /// Only replace the optional beak reminder during an actionable prompt.
    /// The rider still sees a lowered beak and warnings about incoming riders.
    pub(super) fn show_beak(&self, s: &Snapshot, lane_free: bool) -> bool {
        let opportunity =
            lane_free && self.opacity > 0. && (self.cue.opportunity() || self.cue == Cue::Swing);
        s.couched || (!opportunity && super::play_hud::lower_the_beak(s))
    }
}

pub(super) fn held_gadget_row(
    p: &Panel<'_>,
    s: &Snapshot,
    slots: Rect,
    hint: GadgetHint<'_>,
) -> Rect {
    let Some(b) = s
        .breakaway
        .filter(|b| s.own.kit.foot_ticks == 0 && b.gadget() != Gadget::None)
    else {
        return slots;
    };
    let gadget = b.gadget();
    let use_key = hint.key;
    let cue = hint.cue;
    let swapping = hint.swap_crate.is_some();
    let (control, action) = if swapping {
        let control = if use_is_bound(use_key) {
            format!("TAP {use_key}")
        } else {
            "BIND USE".to_owned()
        };
        (control, "SWAP GADGET")
    } else {
        let action = match (gadget, cue) {
            (Gadget::Hook, Cue::Swing) => "SWINGING",
            (Gadget::Hook, Cue::Anchor) => "HOOK WALL NOW",
            (Gadget::Hook, _) => "HOOK WALL",
            (Gadget::Lasso, Cue::Pluck) => "LASSO · PLUCK",
            (Gadget::Lasso, Cue::Tug) => "LASSO · TUG",
            (Gadget::Lasso, _) => "LASSO RIDER",
            (Gadget::Rod, Cue::Busy) => "EMP ACTIVE",
            (Gadget::Rod, Cue::Nearby) => "CALL EMP NOW",
            (Gadget::Rod, _) => "CALL EMP",
            (Gadget::HotEgg, Cue::Busy) => "EGG ACTIVE",
            (Gadget::HotEgg, Cue::Plant) => "PLANT EGG NOW",
            (Gadget::HotEgg, _) => "PLANT HOT EGG",
            (Gadget::None, _) => return slots,
        };
        (cue.control(gadget, use_key), action)
    };
    let action = if cue == Cue::Swing && b.uses == 0 {
        format!("  •  {action}")
    } else {
        format!("  •  {action}  ·  {} LEFT", b.uses)
    };
    let row = Rect::from_min_size(
        slots.left_top() - vec2(0., 26. * p.scale),
        vec2(slots.width(), 23. * p.scale),
    );
    p.ui.painter().rect_filled(row, 2., gadget_colour(gadget));
    equipment_line(p, row, 13., &control, &action, INK);
    slots.union(row)
}

const CRATE_SWAP_REACH: f32 = 2.8;

fn crate_in_reach(at: glam::Vec3, rider: glam::Vec3) -> bool {
    let to = at - rider;
    to.with_y(0.).length_squared() < CRATE_SWAP_REACH * CRATE_SWAP_REACH && to.y.abs() < 3.
}

fn use_is_bound(key: &str) -> bool {
    !matches!(key, "" | "Unbound" | "Use")
}

fn gadget_swap_crate(s: &Snapshot, held: peck_session::Gadget) -> Option<u32> {
    if s.version < LOADOUT_VERSION
        || s.version >= CRATE_WEAPONS_VERSION
        || s.own.kit.foot_ticks > 0
        || s.own.hp <= 0
        || s.own.dead > 0
        || held == peck_session::Gadget::None
    {
        return None;
    }
    s.arena
        .objects
        .iter()
        .filter(|o| {
            o.kind == peck_session::ObjectKind::Crate
                && o.velocity[1] == 0
                && crate_in_reach(peck_session::unpack(o.xyz), s.own.pos)
        })
        // The server takes the first eligible crate in drop order.
        .map(|o| o.id)
        .min()
}

#[derive(Clone, Copy, Default)]
struct Prompt {
    held: (u8, u8),
    tick: u32,
    until: u32,
    cue: Cue,
}

fn prompt_id(seat: u64) -> egui::Id {
    egui::Id::new(("gadget prompt", seat))
}

impl Prompt {
    // One introduction, then a short cue on acquiring a target. Require
    // quiet time before another cue so sweeping the sight cannot spam it.
    fn update(&mut self, tick: u32, held: (u8, u8), cue: Cue, calm: bool) -> f32 {
        let hz = peck_session::HZ;
        // Spending a charge should never restart the pickup tutorial.
        if self.held.0 != held.0 || held.1 > self.held.1 || tick < self.tick {
            self.until = tick.saturating_add(3 * hz);
        } else if (cue == Cue::Swing && self.cue != Cue::Swing)
            || (cue.opportunity()
                && !self.cue.opportunity()
                && tick.saturating_sub(self.until) >= 5 * hz)
        {
            self.until = self.until.max(tick.saturating_add(hz + hz / 2));
        }
        self.held = held;
        self.tick = tick;
        self.cue = cue;
        let left = self.until.saturating_sub(tick);
        if calm && left > 0 {
            1.
        } else {
            (left as f32 / (hz / 2) as f32).min(1.)
        }
    }
}

fn plate(
    painter: &egui::Painter,
    at: Pos2,
    text: String,
    size: f32,
    fill: Color32,
    ink: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(
        text,
        FontId::new(size, FontFamily::Name("Display".into())),
        ink,
    );
    let rect = Rect::from_center_size(at, galley.size() + vec2(14., 6.) * (size / 15.));
    painter.rect_filled(rect, 3., fill);
    painter.galley(rect.center() - galley.size() * 0.5, galley, ink);
    rect
}

/// An off-screen crate's name plate and the arrow beside it that points the
/// way.
#[derive(Debug)]
pub(super) struct EdgeMarker {
    pub plate: Rect,
    pub arrow: [Pos2; 3],
}

/// Where an off-screen crate's marker goes: a plate of `plate_size` pinned
/// toward `dir` (screen space, y down) and its arrow, both inside `edge`.
/// The arrow starts just outside the plate, clear of its name on every side.
pub(super) fn edge_marker(
    edge: Rect,
    dir: egui::Vec2,
    plate_size: egui::Vec2,
    scale: f32,
) -> EdgeMarker {
    let dir = if dir.length_sq() > 1e-6 {
        dir.normalized()
    } else {
        vec2(0., -1.)
    };
    let (gap, length, half_width) = (2. * scale, 10. * scale, 6. * scale);
    let half = plate_size * 0.5;
    let side = vec2(-dir.y, dir.x);
    // How far along `dir` the arrow's base must sit for the whole triangle
    // to clear the plate past one of its sides: the base's corners reach
    // back by `half_width` across the arrow.
    let (ax, ay) = (dir.x.abs(), dir.y.abs());
    let past_x = if ax > 1e-4 {
        (half.x + gap + half_width * ay) / ax
    } else {
        f32::INFINITY
    };
    let past_y = if ay > 1e-4 {
        (half.y + gap + half_width * ax) / ay
    } else {
        f32::INFINITY
    };
    let base = past_x.min(past_y);
    let shape = |centre: Pos2| {
        let foot = centre + dir * base;
        (
            Rect::from_center_size(centre, plate_size),
            [
                centre + dir * (base + length),
                foot + side * half_width,
                foot - side * half_width,
            ],
        )
    };
    // The tip on the edge, where the ray from the middle leaves it; then
    // the plate and arrow moved in until both are inside.
    let span = edge.size() * 0.5;
    let reach = (span.x / ax.max(1e-3)).min(span.y / ay.max(1e-3));
    let mut centre = edge.center() + dir * (reach - base - length);
    let (plate, arrow) = shape(centre);
    let bounds = plate.union(Rect::from_points(&arrow));
    let shift = |lo: f32, hi: f32, min: f32, max: f32| {
        if hi - lo > max - min {
            (min + max) * 0.5 - (lo + hi) * 0.5
        } else if lo < min {
            min - lo
        } else if hi > max {
            max - hi
        } else {
            0.
        }
    };
    centre += vec2(
        shift(bounds.left(), bounds.right(), edge.left(), edge.right()),
        shift(bounds.top(), bounds.bottom(), edge.top(), edge.bottom()),
    );
    let (plate, arrow) = shape(centre);
    EdgeMarker { plate, arrow }
}

/// With `prompt` false a higher cue holds the lane under the sight, and the
/// gadget's prompt waits.
#[allow(clippy::too_many_arguments)]
pub(super) fn breakaway_hud(
    p: &Panel<'_>,
    screen: Rect,
    scale: f32,
    centre: Pos2,
    project: &dyn Fn(glam::Vec3) -> Option<Pos2>,
    s: &peck_session::Snapshot,
    m: &Menu<'_>,
    hint: GadgetHint<'_>,
    prompt: bool,
) {
    overlay(
        p.ui.painter(),
        screen,
        scale,
        centre,
        Some(project),
        s,
        m.aim,
        hint,
        prompt,
        crate_labels(s, m.settings.newcomer()),
        m.settings.accessibility.reduce_motion || m.settings.accessibility.reduce_flashes,
        Rect::NOTHING,
    );
}

/// How many crates get a label: the nearest two, or for a newcomer the
/// nearest one while riding and none on foot, or badly hurt: the way to
/// health comes first.
pub(super) fn crate_labels(s: &peck_session::Snapshot, newcomer: bool) -> usize {
    let busy = s.own.kit.foot_ticks > 0 || super::recovery_pad(s).is_some();
    match (newcomer, busy) {
        (false, _) => 2,
        (true, false) => 1,
        (true, true) => 0,
    }
}

/// Signed direction of travel relative to the sight, including sideways movement.
fn heading_offset(rider: &peck_session::Rider, aim: glam::Vec3) -> Option<f32> {
    let line = crate::steering::heading(rider)?;
    Some(crate::steering::wrap(line - aim.x.atan2(aim.z)))
}

/// Centre the travel indicator on the sight. Use the actual loadout bounds
/// so four long bindings, the gadget row and compact couch layouts all fit.
pub(super) fn heading_strip(
    painter: &egui::Painter,
    screen: Rect,
    scale: f32,
    s: &Snapshot,
    aim: glam::Vec3,
    slots: Rect,
) {
    if s.breakaway.is_none() || s.own.kit.foot_ticks != 0 || s.own.hp <= 0 || s.own.dead > 0 {
        return;
    }
    if let Some(off) = heading_offset(&s.own, aim) {
        let span = 2.1_f32;
        let mut y = screen.bottom() - 128. * scale;
        let mut half = (screen.width() * 0.5 - 360. * scale).clamp(45. * scale, 150. * scale);
        // Allow room for the BIRD caption even with the arrow at an end.
        if slots.is_positive() && y + 24. * scale > slots.top() && y - 8. * scale < slots.bottom() {
            let room = slots.left() - screen.center().x - 20. * scale;
            if room < 45. * scale {
                y = slots.top() - 27. * scale;
            } else {
                half = half.min(room);
            }
        }
        let mid = pos2(screen.center().x, y);
        let strip = Rect::from_center_size(mid, vec2(half * 2. + 12. * scale, 14. * scale));
        HudLoad::panel(painter.ctx(), strip);
        painter.rect_filled(strip, 3., INK.gamma_multiply(0.55));
        for k in -4..=4 {
            let x = mid.x + half * (k as f32 * 0.5) / span;
            let tall = if k == 0 { 6. } else { 3. } * scale;
            painter.line_segment(
                [pos2(x, y - tall), pos2(x, y + tall)],
                Stroke::new(
                    1.5 * scale,
                    PAPER.gamma_multiply(if k == 0 { 0.95 } else { 0.4 }),
                ),
            );
        }
        let away = off.abs() > 0.35;
        let colour = if away {
            Color32::from_rgb(255, 170, 60)
        } else {
            MINT
        };
        let x = mid.x + half * (off / span).clamp(-1., 1.);
        let tip = if off.abs() > span {
            // Behind you: an arrow at the end it lies past.
            let d = off.signum() * 7. * scale;
            vec![
                pos2(x + d, y),
                pos2(x - d * 0.4, y - 6. * scale),
                pos2(x - d * 0.4, y + 6. * scale),
            ]
        } else {
            vec![
                pos2(x, y - 7. * scale),
                pos2(x + 6. * scale, y + 5. * scale),
                pos2(x - 6. * scale, y + 5. * scale),
            ]
        };
        painter.add(egui::Shape::convex_polygon(tip, colour, Stroke::NONE));
        if away {
            let text = painter.layout_no_wrap(
                "BIRD".to_owned(),
                FontId::new(10. * scale, FontFamily::Name("Display".into())),
                colour,
            );
            let at = pos2(x - text.size().x * 0.5, y + 8. * scale);
            let caption = Rect::from_min_size(at, text.size()).expand2(vec2(3., 1.) * scale);
            painter.rect_filled(caption, 2. * scale, INK.gamma_multiply(0.86));
            painter.galley(at, text, colour);
        }
    }
}

/// The movement requirement is shared by all four slots. The short beam
/// grace period still permits a shot while coasting under the threshold.
pub(super) fn below_trot(s: &Snapshot) -> bool {
    s.version >= peck_session::ARMED_VERSION
        && s.breakaway.is_some_and(|b| !b.beam)
        && s.own.kit.foot_ticks == 0
        && s.own.dead == 0
        && s.own.hp > 0
        && s.own.speed() < peck_session::PULSE_SPEED
}

/// A single tap is too brief to read. Hold the reason for three quarters of
/// a second, ending immediately when speed, weapon or eligibility changes.
fn show_speed_hint(ctx: &egui::Context, s: &Snapshot) -> bool {
    let id = egui::Id::new(("slow trigger", s.id));
    ctx.data_mut(|data| {
        let weapon = s.in_hand();
        // The slingshot fires at any pace, so it needs no "run to fire".
        if !below_trot(s)
            || weapon == Weapon::Sling
            || s.couched
            || (weapon == Weapon::Laser && s.own.overheat > 0)
        {
            data.remove::<(u32, Weapon)>(id);
            return false;
        }
        if s.own.prev & peck_session::FIRE != 0 {
            data.insert_temp(id, (s.tick, weapon));
            return true;
        }
        if let Some((start, held)) = data.get_temp::<(u32, Weapon)>(id) {
            if weapon == held
                && s.tick
                    .checked_sub(start)
                    .is_some_and(|age| age < 3 * peck_session::HZ / 4)
            {
                return true;
            }
            data.remove::<(u32, Weapon)>(id);
        }
        false
    })
}

/// The Breakaway HUD inside `screen`, for the main player or a split-screen
/// guest. Without `project`, crates show as arrows at the edge. The gadget's
/// prompt, under the sight, shows only while `prompt` (the lane is free).
#[allow(clippy::too_many_arguments)]
pub(super) fn overlay(
    painter: &egui::Painter,
    screen: Rect,
    scale: f32,
    centre: Pos2,
    project: Option<&dyn Fn(glam::Vec3) -> Option<Pos2>>,
    s: &peck_session::Snapshot,
    aim: glam::Vec3,
    hint: GadgetHint<'_>,
    prompt: bool,
    crate_labels: usize,
    calm: bool,
    protected: Rect,
) {
    let Some(b) = s.breakaway else {
        return;
    };
    let mounted = s.own.kit.foot_ticks == 0 && s.own.hp > 0 && s.own.dead == 0;
    let modern = s.version >= LOADOUT_VERSION;
    let GadgetHint {
        key: use_key,
        cue,
        swap_crate,
        opacity: shown,
    } = hint;
    let blocked = show_speed_hint(painter.ctx(), s);
    // Keep one line beneath the ring. The rest of the lane stays available
    // for pickup, joust and gadget prompts on both full and split screens.
    let ring_label = |text: String, colour: Color32| {
        if !blocked {
            let text = painter.layout_no_wrap(
                text,
                FontId::new(11. * scale, FontFamily::Name("Display".into())),
                colour,
            );
            painter.galley(
                centre + vec2(-text.size().x * 0.5, 28. * scale),
                text,
                colour,
            );
        }
    };
    if blocked {
        // A full guest inventory lifts the travel strip right up to the
        // sight in a quarter screen. Leave its arrow and caption visible.
        let offset = if screen.height() < 510. * scale {
            -37.
        } else {
            37.
        };
        plate(
            painter,
            centre + vec2(0., offset * scale),
            format!("TROT TO FIRE · {:.0} m/s", peck_session::PULSE_SPEED),
            14. * scale,
            INK,
            ORANGE,
        );
    }
    // Laser Eyes: a ring round the sight, its level and what's left.
    if mounted && s.own.kit.handheld() == Weapon::Laser {
        let tier = match peck_session::LaserTier::at(s.own.speed()) {
            _ if b.beam => peck_session::LaserTier::Beam,
            peck_session::LaserTier::Blink if s.version >= peck_session::ARMED_VERSION => {
                peck_session::LaserTier::Cold
            }
            tier => tier,
        };
        // One speed vocabulary: the ring names the speed band the gauge
        // shows (trot, gallop, redline), never a second set of laser words.
        let band = peck_session::SpeedBand::of(s.own.speed());
        let (colour, word) = match tier {
            peck_session::LaserTier::Beam => (
                Color32::from_rgb(255, 236, 170),
                band.max(peck_session::SpeedBand::Gallop).name(),
            ),
            peck_session::LaserTier::Pulse => (Color32::from_rgb(255, 170, 60), band.name()),
            // Below a trot nothing fires: the ring goes grey and says why.
            peck_session::LaserTier::Cold => (Color32::from_gray(205), "RUN TO FIRE"),
            _ => (Color32::from_rgb(230, 80, 50), band.name()),
        };
        let left = if s.own.overheat > 0 {
            0.
        } else {
            (1. - s.own.heat / 100.).clamp(0., 1.)
        };
        let radius = 22. * scale;
        let full = std::f32::consts::TAU;
        let steps = 40;
        let arc = |fraction: f32, colour: Color32, width: f32| {
            let n = ((steps as f32 * fraction).ceil() as usize).max(1);
            let points: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + full * fraction * i as f32 / n as f32;
                    centre + vec2(a.cos(), a.sin()) * radius
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(width, colour)));
        };
        arc(1., INK.gamma_multiply(0.45), 3. * scale);
        let steady = crate::steady_beam(s)
            && matches!(
                tier,
                peck_session::LaserTier::Pulse | peck_session::LaserTier::Beam
            );
        if steady && s.own.overheat == 0 {
            // From v69 the ring fills with the beam's strength.
            let strength = peck_session::beam_strength(s.own.speed());
            arc(
                0.06 + 0.94 * strength,
                colour,
                (1.5 + 2. * strength) * scale,
            );
        } else if tier == peck_session::LaserTier::Beam {
            arc(1., colour, 3. * scale);
        } else if left > 0. {
            arc(left, colour, 3. * scale);
        }
        let label = if s.own.overheat > 0 {
            "EMPTY · RUN TO REFILL".to_owned()
        } else {
            word.to_owned()
        };
        ring_label(label, colour);
    }
    // The egg launcher (v55): a ring that fills as the egg grows.
    if mounted && s.own.kit.handheld() == Weapon::Egg && s.version >= peck_session::CHARGED_VERSION
    {
        let charge = f32::from(s.own.kit.charge) / f32::from(peck_session::EGG_FULL);
        let full = s.own.kit.charge >= peck_session::EGG_FULL;
        let cold = below_trot(s);
        let pulse = if calm {
            1.
        } else {
            0.75 + 0.25 * (s.tick as f32 * 0.35).sin()
        };
        let colour = if full {
            Color32::from_rgb(255, 214, 90).gamma_multiply(pulse)
        } else if cold {
            Color32::from_gray(205)
        } else {
            Color32::from_rgb(255, 150, 50)
        };
        let radius = 22. * scale;
        let n = 40;
        let arc = |fraction: f32, colour: Color32, width: f32| {
            let steps = ((n as f32 * fraction).ceil() as usize).max(1);
            let points: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + std::f32::consts::TAU * fraction * i as f32 / steps as f32;
                    centre + vec2(a.cos(), a.sin()) * radius
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(width, colour)));
        };
        arc(1., INK.gamma_multiply(0.45), 3. * scale);
        if charge > 0. {
            arc(charge, colour, if full { 5. } else { 3. } * scale);
        }
        let label = if cold {
            "RUN TO FIRE".to_owned()
        } else if full {
            "FULL EGG · BIG BLAST".to_owned()
        } else {
            format!("EGG {:.0}%", charge * 100.)
        };
        ring_label(label, colour);
    }
    // The gadget in hand, and what Use does with it.
    let gadget = b.gadget();
    if shown > 0. && prompt {
        let mut faded = painter.clone();
        faded.multiply_opacity(shown);
        let painter = &faded;
        let uses = if gadget.uses() > 1 && b.uses > 0 {
            format!(" ×{}", b.uses)
        } else {
            String::new()
        };
        let control = cue.control(gadget, use_key);
        let title = match gadget {
            Gadget::Hook if cue == Cue::Swing => "SWINGING",
            Gadget::Hook => "HOOK 36 m",
            Gadget::Lasso => "LASSO 30 m",
            Gadget::HotEgg => "HOT EGG",
            Gadget::Rod => "LIGHTNING ROD",
            Gadget::None => unreachable!(),
        };
        let offset = if centre.y + 110. * scale <= screen.bottom() - 212. * scale {
            72.
        } else {
            -90.
        };
        let rect = plate(
            painter,
            centre + vec2(0., offset * scale),
            format!("{control}  ·  {title}{uses}"),
            14. * scale,
            gadget_colour(gadget),
            INK,
        );
        let hint = painter.layout_no_wrap(
            cue.advice(gadget).to_owned(),
            FontId::proportional(12. * scale),
            PAPER,
        );
        let back = Rect::from_center_size(
            rect.center_bottom() + vec2(0., 4. * scale + hint.size().y * 0.5),
            hint.size() + vec2(10., 2.) * scale,
        );
        painter.rect_filled(back, 3., INK.gamma_multiply(0.7));
        painter.galley(back.center() - hint.size() * 0.5, hint, PAPER);
    }
    // The EMP: get out of the ring.
    if b.emp > 0 {
        let seconds = f32::from(b.emp) / peck_session::HZ as f32;
        let flash = !calm && (s.tick / 8).is_multiple_of(2);
        plate(
            painter,
            pos2(screen.center().x, screen.top() + 120. * scale),
            format!("EMP!  RIDE OUT OF THE RING  {seconds:.1}"),
            24. * scale,
            if flash {
                Color32::from_rgb(220, 40, 30)
            } else {
                Color32::from_rgb(255, 200, 40)
            },
            if flash { PAPER } else { INK },
        );
    }
    // The hot egg on your saddle.
    if b.egg > 0 {
        let seconds = f32::from(b.egg) / peck_session::HZ as f32;
        plate(
            painter,
            pos2(screen.center().x, screen.top() + 160. * scale),
            format!("HOT EGG  {seconds:.1}  ·  ride past a rival to pass it on"),
            18. * scale,
            Color32::from_rgb(255, 120, 20),
            INK,
        );
    }
    // The nearest crates, wherever they are: an arrow on the edge for those
    // behind.
    let mut crates: Vec<_> = s
        .arena
        .objects
        .iter()
        .filter(|o| o.kind == peck_session::ObjectKind::Crate)
        .collect();
    crates.sort_by(|a, b| {
        let da = (peck_session::unpack(a.xyz) - s.own.pos)
            .with_y(0.)
            .length_squared();
        let db = (peck_session::unpack(b.xyz) - s.own.pos)
            .with_y(0.)
            .length_squared();
        (swap_crate == Some(b.id))
            .cmp(&(swap_crate == Some(a.id)))
            .then_with(|| da.total_cmp(&db))
    });
    // Keep clear of the speed and grip panels along the bottom.
    let edge = Rect::from_min_max(
        screen.min + vec2(90., 40.) * scale,
        screen.max - vec2(90., if modern { 207. } else { 110. }) * scale,
    );
    let compact = screen.height() <= 400.;
    // Preserve legibility while leaving room in a 320 x 180 part.
    let minimum = (screen.width() / 30.).min(screen.height() / 17.).min(11.);
    let sight = Rect::from_center_size(centre, vec2(54., 54.) * scale);
    let clear = |rect| !protected.intersects(rect) && !sight.intersects(rect);
    let mut occupied = Rect::NOTHING;
    for o in crates.into_iter().take(crate_labels) {
        let gadget = peck_session::Gadget::from_code(o.yaw.clamp(0, 8) as u8);
        let crate_pos = peck_session::unpack(o.xyz);
        let at = crate_pos + glam::Vec3::Y * 3.;
        let distance = (at - s.own.pos).with_y(0.).length();
        let weapon = (s.version >= CRATE_WEAPONS_VERSION)
            .then(|| o.crate_weapon())
            .flatten();
        let (name, colour) = match weapon {
            Some(weapon) => {
                let item = match weapon {
                    Weapon::Egg => Item::Egg,
                    Weapon::Seed => Item::Seed,
                    Weapon::Zap => Item::Zap,
                    _ => continue,
                };
                let [r, g, b] = crate::equipment::pit_color(item);
                (
                    weapon.name(),
                    Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8),
                )
            }
            None => (gadget.name(), gadget_colour(gadget)),
        };
        let mystery = s.version >= peck_session::WEAPONS_VERSION;
        let (name, colour) = if mystery {
            let [r, g, b] = crate::scene::MYSTERY_CRATE;
            let gold = Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8);
            ("Mystery", gold)
        } else {
            (name, colour)
        };
        let name = if compact {
            name.to_owned()
        } else {
            name.to_uppercase()
        };
        let kind = if mystery {
            if compact { "box" } else { "CRATE" }
        } else if weapon.is_some() {
            if compact { "weapon" } else { "WEAPON CRATE" }
        } else if s.version >= CRATE_WEAPONS_VERSION {
            if compact { "gadget" } else { "GADGET CRATE" }
        } else if compact {
            "crate"
        } else {
            "CRATE"
        };
        let text = if modern {
            if swap_crate == Some(o.id) {
                if !use_is_bound(use_key) {
                    format!("{name} CRATE  ·  Bind Use to swap")
                } else {
                    format!("{name} CRATE  ·  {use_key} to swap")
                }
            } else if o.velocity[1] < 0 {
                format!("{name} {kind}  ·  Falling  ·  {distance:.0} m")
            } else {
                format!("{name} {kind}  ·  {distance:.1} m")
            }
        } else if mounted && b.gadget() != peck_session::Gadget::None && distance < 12. {
            format!("GADGET FULL  ·  {use_key}")
        } else {
            format!("{name}  {distance:.0} m")
        };
        let layout = |size: f32| {
            let size = (size * scale).max(minimum);
            let galley = painter.layout_no_wrap(
                text.clone(),
                FontId::new(size, FontFamily::Name("Display".into())),
                INK,
            );
            let plate_size = galley.size() + vec2(14., 6.) * (size / 15.);
            (galley, plate_size)
        };
        let (galley, size) = layout(13.);
        let projected = project
            .and_then(|project| project(at))
            .map(|point| Rect::from_center_size(point, size))
            .filter(|plate| edge.contains_rect(*plate) && clear(*plate));
        let (galley, plate, arrow) = if let Some(plate) = projected {
            (galley, plate, None)
        } else {
            let look = aim.with_y(0.).normalize_or_zero();
            let to = (at - s.own.pos).with_y(0.).normalize_or_zero();
            let right = glam::Vec3::new(look.z, 0., -look.x);
            let (galley, size) = layout(12.);
            let marker = edge_marker(edge, vec2(to.dot(right), -to.dot(look)), size, scale);
            (galley, marker.plate, Some(marker.arrow))
        };
        let bounds = arrow.map_or(plate, |points| plate.union(Rect::from_points(&points)));
        if !edge.expand(0.01).contains_rect(bounds) || !clear(bounds) || occupied.intersects(bounds)
        {
            continue;
        }
        occupied = bounds;
        HudLoad::world_label(painter, true, || {
            if let Some(arrow) = arrow {
                painter.add(egui::Shape::convex_polygon(
                    arrow.to_vec(),
                    colour,
                    Stroke::NONE,
                ));
            }
            painter.rect_filled(plate, 3., colour);
            painter.galley(plate.center() - galley.size() * 0.5, galley, INK);
            bounds
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::hud_audit::gadget_frame;

    #[test]
    fn slow_trigger_is_brief_and_clears_on_a_shot_window_or_rewind() {
        let ctx = egui::Context::default();
        let mut s = super::super::hud_audit::slow_frame(0);
        let press = |s: &mut Snapshot| {
            s.own.prev = peck_session::FIRE;
            assert!(show_speed_hint(&ctx, s));
            s.own.prev = 0;
        };
        press(&mut s);
        let mut guest = s.clone();
        guest.id += 1;
        assert!(!show_speed_hint(&ctx, &guest));
        s.tick += 3 * peck_session::HZ / 4 - 1;
        assert!(show_speed_hint(&ctx, &s));
        s.tick += 1;
        assert!(!show_speed_hint(&ctx, &s));
        press(&mut s);
        s.tick -= 1;
        assert!(!show_speed_hint(&ctx, &s));
        press(&mut s);
        s.own.kit.selected = 2;
        assert!(!show_speed_hint(&ctx, &s));
        press(&mut s);
        s.own.vel = glam::Vec3::Z * peck_session::PULSE_SPEED;
        assert!(!show_speed_hint(&ctx, &s));
        s.own.vel = glam::Vec3::ZERO;
        assert!(!show_speed_hint(&ctx, &s));
    }

    #[test]
    fn slow_trigger_respects_grace_beak_cooling_foot_and_older_rules() {
        let ctx = egui::Context::default();
        let base = super::super::hud_audit::slow_frame(0);
        assert!(show_speed_hint(&ctx, &base));
        for change in [
            (|s: &mut Snapshot| s.breakaway.as_mut().unwrap().beam = true) as fn(&mut Snapshot),
            |s| s.own.kit.foot_ticks = 55,
            |s| s.couched = true,
            |s| s.own.overheat = 10,
            |s| s.own.hp = 0,
            |s| s.own.dead = 1,
            |s| s.version = peck_session::ARMED_VERSION - 1,
            |s| s.breakaway = None,
        ] {
            let mut s = base.clone();
            change(&mut s);
            assert!(!show_speed_hint(&ctx, &s));
        }
    }

    #[test]
    fn a_brief_gadget_opportunity_yields_to_danger_and_a_committed_joust() {
        use glam::Vec3;
        let ctx = egui::Context::default();
        let mut s = gadget_frame(Gadget::Lasso);
        s.own.vel = Vec3::Z * 24.;
        s.tick = 100;
        let read = |s: &Snapshot| GadgetHint::for_rider(&ctx, s, Vec3::Z, "LB", true, false);
        let hint = read(&s);
        assert_eq!(hint.cue, Cue::Pluck);
        assert_eq!(hint.opacity, 1.);
        assert!(!hint.show_beak(&s, true));
        assert!(hint.show_beak(&s, false));
        s.couched = true;
        assert!(hint.show_beak(&s, true));
        s.couched = false;
        s.breakaway.as_mut().unwrap().emp = 1;
        assert_eq!(read(&s).opacity, 0.);
        s.breakaway.as_mut().unwrap().emp = 0;
        s.tick += 3 * peck_session::HZ;
        let expired = read(&s);
        assert_eq!(expired.opacity, 0.);
        assert!(expired.show_beak(&s, true));
        let other = s.id + 100;
        s.id = other;
        assert_eq!(read(&s).opacity, 1.);
        s.id -= 100;
        assert_eq!(read(&s).opacity, 0.);
    }

    #[test]
    fn an_unbound_action_never_promises_a_gadget_opportunity() {
        let ctx = egui::Context::default();
        let s = gadget_frame(Gadget::Lasso);
        let read =
            |dedicated| GadgetHint::for_rider(&ctx, &s, glam::Vec3::Z, "Unbound", true, dedicated);
        assert_eq!(read(true).cue, Cue::BindGadget);
        assert_eq!(read(false).cue, Cue::Idle);
    }

    #[test]
    fn lasso_checks_sight_speed_and_eligible_riders() {
        use glam::Vec3;
        let mut s = gadget_frame(Gadget::Lasso);
        let cue = |s: &Snapshot| gadget_cue(s, Vec3::Z);
        assert_eq!(cue(&s), Cue::Tug);
        s.own.vel = Vec3::X * 16.;
        assert_eq!(cue(&s), Cue::Pluck);
        assert_eq!(
            gadget_cue(&s, Vec3::new(0.2, 0., 1.).normalize()),
            Cue::Idle
        );
        s.allies.push(2);
        assert_eq!(cue(&s), Cue::Idle);
        s.allies.clear();
        let rider = s.others[0];
        s.others[0].mounted = false;
        assert_eq!(cue(&s), Cue::Idle);
        s.others[0] = rider;
        s.others[0].motion = rider.motion.with_shield();
        assert_eq!(cue(&s), Cue::Idle);
        s.others[0] = rider;
        s.others[0].xyz = peck_session::pack(Vec3::Z * 30.);
        assert_eq!(cue(&s), Cue::Idle);
        // A rider below the solid floor is in the cone but occluded.
        s.others[0].xyz = peck_session::pack(Vec3::NEG_Y * 10.);
        assert_eq!(gadget_cue(&s, Vec3::NEG_Y), Cue::Idle);
    }

    #[test]
    fn hook_needs_a_surface_and_horizontal_clearance_even_on_the_last_use() {
        use glam::Vec3;
        let mut s = gadget_frame(Gadget::Hook);
        s.own.pos.y = 10.;
        assert_eq!(gadget_cue(&s, Vec3::NEG_Y), Cue::Idle);
        let down = (Vec3::Z - Vec3::Y).normalize();
        assert_eq!(gadget_cue(&s, down), Cue::Anchor);
        assert_eq!(gadget_cue(&s, Vec3::Y), Cue::Idle);
        let b = s.breakaway.as_mut().unwrap();
        b.hook = Some(([0; 3], 1000));
        b.uses = 0;
        assert_eq!(gadget_cue(&s, Vec3::Y), Cue::Swing);
    }

    #[test]
    fn egg_ignores_aim_and_rod_counts_one_nearby_rival_even_on_foot() {
        use glam::Vec3;
        let mut s = gadget_frame(Gadget::HotEgg);
        let cue = |s: &Snapshot| gadget_cue(s, Vec3::Z);
        s.others[0].xyz = peck_session::pack(Vec3::NEG_Z * 9.);
        assert_eq!(cue(&s), Cue::Idle);
        s.others[0].xyz = peck_session::pack(Vec3::NEG_Z * 8.);
        assert_eq!(cue(&s), Cue::Plant);
        s.arena.objects[0].kind = ObjectKind::HotEgg;
        assert_eq!(cue(&s), Cue::Busy);
        s.arena.objects[0].kind = ObjectKind::Crate;
        s.others[0].mounted = false;
        assert_eq!(cue(&s), Cue::Idle);
        s.breakaway.as_mut().unwrap().gadget = Gadget::Rod.code();
        s.others[0].xyz = peck_session::pack(Vec3::new(17., 8., 0.));
        assert_eq!(cue(&s), Cue::Idle);
        s.others[0].xyz = peck_session::pack(Vec3::new(17., 7., 0.));
        assert_eq!(cue(&s), Cue::Nearby);
        s.arena.objects[0].kind = ObjectKind::EmpWarning;
        assert_eq!(cue(&s), Cue::Busy);
    }

    #[test]
    fn the_row_tracks_keyboard_rebinding_and_legacy_use() {
        use crate::controls::{GADGET, KEYS};
        let mut keys = KEYS.map(|(_, key)| key);
        keys[6] = "KeyG";
        keys[GADGET] = "KeyH";
        let mut settings = Settings {
            bindings: serde_json::from_value(serde_json::json!(keys)).unwrap(),
            ..Settings::default()
        };
        let (mut s, _) = super::super::hud_audit::crate_frame(135.);
        let b = s.breakaway.as_mut().unwrap();
        b.gadget = Gadget::HotEgg.code();
        b.uses = 1;
        s.own.pos = s.arena.map.pads()[0].1;
        let mut rider = s.own;
        rider.pos += glam::Vec3::Z * 5.;
        s.others = vec![peck_session::Remote::from_rider(2, rider, s.tick)];
        for (version, control) in [(LOADOUT_VERSION, "TAP G"), (CRATE_WEAPONS_VERSION, "TAP H")] {
            s.version = version;
            let drawn =
                super::super::hud_audit::draw_with(&s, &[], &[], &settings, Default::default());
            assert!(drawn.texts.iter().any(|t| t == control));
            assert!(drawn.texts.iter().any(|t| t.contains("PLANT EGG NOW")));
        }
        keys[GADGET] = "";
        settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
        let drawn = super::super::hud_audit::draw_with(&s, &[], &[], &settings, Default::default());
        assert!(drawn.texts.iter().any(|t| t == "BIND GADGET"));
        assert!(!drawn.texts.iter().any(|t| t.contains("PLANT EGG NOW")));
    }

    #[test]
    fn a_held_target_expires_and_rewind_restores_the_prompt() {
        let mut prompt = Prompt::default();
        let held = (Gadget::Lasso.code(), 3);
        assert_eq!(prompt.update(0, held, Cue::Idle, false), 1.);
        assert_eq!(prompt.update(165, held, Cue::Idle, false), 0.5);
        assert_eq!(prompt.update(165, held, Cue::Idle, true), 1.);
        assert_eq!(prompt.update(180, held, Cue::Tug, true), 0.);
        assert_eq!(prompt.update(600, held, Cue::Pluck, true), 0.);
        assert_eq!(prompt.update(601, held, Cue::Idle, true), 0.);
        assert_eq!(prompt.update(602, held, Cue::Tug, true), 1.);
        assert_eq!(prompt.update(692, held, Cue::Tug, true), 0.);
        assert_eq!(prompt.update(1, held, Cue::Tug, true), 1.);
    }

    #[test]
    fn charges_do_not_repeat_the_tutorial_and_the_last_swing_still_teaches_release() {
        let mut prompt = Prompt::default();
        let lasso = Gadget::Lasso.code();
        let hook = Gadget::Hook.code();
        assert_eq!(prompt.update(0, (lasso, 3), Cue::Idle, true), 1.);
        assert_eq!(prompt.update(200, (lasso, 2), Cue::Tug, true), 0.);
        assert_eq!(prompt.update(201, (lasso, 1), Cue::Idle, true), 0.);
        assert_eq!(prompt.update(202, (lasso, 3), Cue::Idle, true), 1.);
        assert_eq!(prompt.update(203, (hook, 1), Cue::Anchor, true), 1.);
        assert_eq!(prompt.update(390, (hook, 1), Cue::Anchor, true), 0.);
        assert_eq!(prompt.update(391, (hook, 0), Cue::Swing, true), 1.);
        assert_eq!(prompt.update(481, (hook, 0), Cue::Swing, true), 0.);
    }

    #[test]
    fn heading_strip_tracks_strafing_and_wraps_across_the_yaw_boundary() {
        use glam::Vec3;
        let mut bird = peck_session::Rider::spawn(1, 0);
        bird.kit.foot_ticks = 0;
        bird.hp = 100;
        bird.vel = Vec3::ZERO;
        assert_eq!(heading_offset(&bird, Vec3::Z), None);
        for side in [-1., 1.] {
            bird.vel = Vec3::X * side * 20.;
            let offset = heading_offset(&bird, Vec3::Z).unwrap();
            assert!((offset - side * std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        }
        bird.vel = Vec3::new(0.1, 0., -10.);
        let offset = heading_offset(&bird, Vec3::new(-0.01, 0., -1.)).unwrap();
        assert!((offset + 0.02).abs() < 1e-5);
    }

    /// Round 17: an off-screen crate's arrow never covers its name, and the
    /// plate and arrow stay inside the edge, in 16 directions round the
    /// circle, for a short and a long name, at two scales.
    #[test]
    fn an_edge_markers_arrow_never_covers_its_name() {
        for scale in [1., 0.6] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.) * scale);
            let edge = Rect::from_min_max(
                screen.min + vec2(90., 40.) * scale,
                screen.max - vec2(90., 110.) * scale,
            );
            for text in [vec2(46., 12.), vec2(152., 14.)] {
                let text = text * scale;
                let plate_size = text + vec2(14., 6.) * 0.8 * scale;
                for i in 0..16 {
                    let angle = i as f32 * std::f32::consts::TAU / 16.;
                    let dir = vec2(angle.sin(), -angle.cos());
                    let m = edge_marker(edge, dir, plate_size, scale);
                    let name = Rect::from_center_size(m.plate.center(), text);
                    let arrow = Rect::from_points(&m.arrow);
                    assert!(
                        !arrow.intersects(m.plate),
                        "{i}/16 at {scale}: the arrow {arrow:?} touches the plate {:?}",
                        m.plate
                    );
                    assert!(!arrow.intersects(name), "{i}/16: the arrow covers the name");
                    for (what, r) in [("plate", m.plate), ("arrow", arrow)] {
                        assert!(
                            edge.expand(0.01).contains_rect(r),
                            "{i}/16 at {scale}: the {what} {r:?} leaves {edge:?}"
                        );
                    }
                    // The arrow points the way: its tip is further along `dir`.
                    let tip = m.arrow[0] - m.plate.center();
                    assert!(tip.normalized().dot(dir) > 0.99, "{i}/16 points {tip:?}");
                }
            }
        }
    }
}
