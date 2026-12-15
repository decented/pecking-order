use super::*;
use crate::gamepad::Sticks;
use std::ops::RangeInclusive;
use widgets::{ON_INK, button, choices, heading, paragraph, percent, rule, slider, toggle};

/// The Game options page's tabs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    #[default]
    Graphics,
    Audio,
    Gameplay,
    Controller,
    HouseRules,
}

const VERTICAL: RangeInclusive<f32> = 0.25..=2.;
pub(super) const VERTICAL_HINT: &str =
    "1.00× keeps normal vertical aim. Lower it to slow up and down without changing turns.";
pub(super) const RESPONSE_HINT: &str =
    "1.00 is linear. Higher values soften small stick movements. Full tilt still gives full speed.";
pub(super) const DEADZONE_HINT: &str =
    "Raise the deadzone if a released stick still moves or aims.";
pub(super) const RESET_STICKS: &str = "Reset stick tuning";

fn multiplier(v: f64) -> String {
    format!("{v:.2}×")
}

/// One definition for the menu sliders and the guest pad's discrete steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Axis {
    Sensitivity,
    Vertical,
    MoveResponse,
    AimResponse,
    MoveDeadzone,
    AimDeadzone,
    Rumble,
}

impl Axis {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Sensitivity => "Stick aim sensitivity",
            Self::Vertical => "Stick vertical scale",
            Self::MoveResponse => "Move response",
            Self::AimResponse => "Aim response",
            Self::MoveDeadzone => "Movement deadzone",
            Self::AimDeadzone => "Aim deadzone",
            Self::Rumble => "Rumble",
        }
    }

    fn value<'a>(
        self,
        sensitivity: &'a mut f32,
        sticks: &'a mut Sticks,
    ) -> (&'a mut f32, RangeInclusive<f32>, f64) {
        match self {
            Self::Sensitivity => (sensitivity, 0.2..=3., 0.05),
            Self::Vertical => (&mut sticks.vertical_scale, VERTICAL, 0.05),
            Self::MoveResponse => (&mut sticks.move_response, 1.0..=2.5, 0.05),
            Self::AimResponse => (&mut sticks.aim_response, 1.0..=2.5, 0.05),
            Self::MoveDeadzone => (&mut sticks.steering_deadzone, 0.0..=0.5, 0.01),
            Self::AimDeadzone => (&mut sticks.aim_deadzone, 0.0..=0.5, 0.01),
            Self::Rumble => (&mut sticks.rumble, 0.0..=1., 0.01),
        }
    }

    pub(super) fn adjust(self, way: i32, sensitivity: &mut f32, sticks: &mut Sticks) {
        let (value, range, step) = self.value(sensitivity, sticks);
        let next = (f64::from(*value) / step).round() + f64::from(way);
        *value = ((next * step) as f32).clamp(*range.start(), *range.end());
    }

    pub(super) fn slider(
        self,
        ui: &mut Ui,
        scale: f32,
        sensitivity: &mut f32,
        sticks: &mut Sticks,
        show_name: bool,
    ) {
        let (value, range, step) = self.value(sensitivity, sticks);
        let format = |v| match self {
            Self::Sensitivity | Self::Vertical => multiplier(v),
            Self::MoveResponse | Self::AimResponse => format!("{v:.2}"),
            Self::MoveDeadzone | Self::AimDeadzone => percent("None")(v),
            Self::Rumble => percent("Off")(v),
        };
        slider(
            ui,
            scale,
            self.label(),
            show_name,
            value,
            range,
            step,
            format,
            &ON_INK,
        );
    }
}

/// Where the open tab is kept between frames.
pub(super) fn tab_id() -> egui::Id {
    egui::Id::new("game options tab")
}

/// A single comparison survives repeated pad presses. Only the recommendation
/// can change the frame limit. Leave a later manual adjustment alone.
#[derive(Clone, Copy)]
struct PresetChange {
    quality: Quality,
    label: &'static str,
    cap: Option<(u16, u16)>,
    redo: bool,
}

impl PresetChange {
    fn remember(settings: &Settings) -> Self {
        Self {
            quality: Quality::read(settings),
            label: GraphicsPreset::name_of(settings),
            cap: None,
            redo: false,
        }
    }

    fn swap(self, settings: &mut Settings) -> Self {
        let mut other = Self::remember(settings);
        other.redo = !self.redo;
        self.quality.restore(settings);
        if let Some((old, applied)) = self.cap
            && settings.cap == applied
        {
            settings.cap = old;
            other.cap = Some((applied, old));
        }
        other
    }
}

pub(super) fn advanced_options(
    p: &mut Panel<'_>,
    base: f32,
    settings: &mut Settings,
    recommended: GraphicsPreset,
    (display_cap, (monitors, on)): (u16, (&[String], Option<usize>)),
    loading: bool,
    audio_available: bool,
) -> bool {
    let id = tab_id();
    let mut tab =
        p.ui.data(|data| data.get_temp::<Tab>(id).unwrap_or_default());
    let mut reconnect = false;
    let rect = p.rect(40., base + 146., 354., 436.);
    let scale = p.scale;
    let look = &ON_INK;
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.spacing_mut().item_spacing = vec2(9., 9.) * scale;
    choices(
        &mut body,
        scale,
        None,
        &mut tab,
        &[
            (Tab::Graphics, "Graphics"),
            (Tab::Audio, "Audio"),
            (Tab::Gameplay, "Gameplay"),
        ],
        |title| format!("{title} options"),
        look,
    );
    choices(
        &mut body,
        scale,
        None,
        &mut tab,
        &[
            (Tab::Controller, "Controller"),
            (Tab::HouseRules, "House rules"),
        ],
        |title| format!("{title} options"),
        look,
    );
    body.add_space(4. * scale);

    // A label column wide enough for "Feathers / sparks".
    let column = 128.;
    let scroll = egui::ScrollArea::vertical()
        .id_salt(tab)
        .max_height(body.available_height())
        .animated(false);
    let scrolled = scroll.show(&mut body, |u| {
        let before = focus_in_pass(u);
        match tab {
            Tab::Graphics => {
                heading(
                    u,
                    scale,
                    &format!("Graphics quality  ·  {}", GraphicsPreset::name_of(settings)),
                );
                let undo = u.id().with("last-quality");
                let mut before = PresetChange::remember(settings);
                let mut preset = GraphicsPreset::ALL
                    .iter()
                    .position(|preset| preset.matches(settings))
                    .unwrap_or(usize::MAX);
                let presets: Vec<(usize, &str)> = GraphicsPreset::ALL
                    .iter()
                    .enumerate()
                    .map(|(i, preset)| (i, preset.label()))
                    .collect();
                if choices(
                    u,
                    scale,
                    None,
                    &mut preset,
                    &presets,
                    |label| format!("{label} graphics preset"),
                    look,
                ) {
                    u.data_mut(|data| data.insert_temp(undo, before));
                    GraphicsPreset::ALL[preset].apply(settings);
                }
                if button(
                    u,
                    scale,
                    &format!("Use recommended  ·  {}", recommended.label()),
                    true,
                ) {
                    if settings.cap != 0 && settings.cap != display_cap {
                        before.cap = Some((settings.cap, display_cap));
                    }
                    recommended.apply(settings);
                    settings.cap = display_cap;
                    if before.cap.is_some() || before.quality != Quality::read(settings) {
                        u.data_mut(|data| data.insert_temp(undo, before));
                    }
                }
                if let Some(change) = u.data(|data| data.get_temp::<PresetChange>(undo)) {
                    let action = if change.redo { "Redo" } else { "Undo" };
                    let label = format!("{action} preset  ·  {}", change.label);
                    if button(u, scale, &label, true) {
                        let other = change.swap(settings);
                        u.data_mut(|data| data.insert_temp(undo, other));
                    }
                }
                let couch = settings
                    .split_preset
                    .map_or("Same as solo", GraphicsPreset::label);
                heading(u, scale, &format!("Split screen  ·  {couch}"));
                let split: Vec<_> = std::iter::once((None, "Same"))
                    .chain(GraphicsPreset::ALL.map(|p| (Some(p), p.label())))
                    .collect();
                choices(
                    u,
                    scale,
                    None,
                    &mut settings.split_preset,
                    &split,
                    |label| format!("Split screen, {label}"),
                    look,
                );
                heading(u, scale, "Display");
                if settings.cap == 0 {
                    // Not matched to a display yet: show the one in use.
                    settings.cap = display_cap;
                }
                choices(
                    u,
                    scale,
                    Some(("Display mode", column)),
                    &mut settings.fullscreen,
                    &[(false, "Windowed"), (true, "Borderless fullscreen")],
                    |label| format!("Display mode, {label}"),
                    look,
                );
                if monitors.len() > 1 {
                    // The chosen monitor, else the one the window is on.
                    let mut pick = crate::gpu::monitor_index(monitors, settings.monitor.as_deref())
                        .or(on)
                        .unwrap_or(usize::MAX);
                    let numbers: Vec<String> = (1..=monitors.len()).map(|n| n.to_string()).collect();
                    let options: Vec<(usize, &str)> =
                        numbers.iter().map(String::as_str).enumerate().collect();
                    if choices(
                        u,
                        scale,
                        Some(("Monitor", column)),
                        &mut pick,
                        &options,
                        |label| {
                            let name = label
                                .parse::<usize>()
                                .ok()
                                .and_then(|n| monitors.get(n.wrapping_sub(1)))
                                .map_or("", String::as_str);
                            format!("Monitor {label}, {name}")
                        },
                        look,
                    ) {
                        settings.monitor = monitors.get(pick).cloned();
                    }
                    if let Some(name) = monitors.get(pick) {
                        paragraph(u, scale, &format!("Monitor {}: {name}", pick + 1), PAPER);
                    }
                }
                let previous_output = settings.output;
                let medium_scale = !settings.dynamic && GraphicsPreset::Medium.matches(settings);
                choices(
                    u,
                    scale,
                    Some(("Window size", column)),
                    &mut settings.output,
                    &[(0, "Default"), (1, "720p"), (2, "1080p")],
                    |label| format!("Window size, {label}"),
                    look,
                );
                if previous_output != settings.output && medium_scale {
                    settings.scale = GraphicsPreset::Medium.detail_and_scale(settings.output).1;
                }
                slider(
                    u,
                    scale,
                    "Frame limit",
                    true,
                    &mut settings.cap,
                    30..=240,
                    1.,
                    fps,
                    look,
                );
                // The default mark: the display's own rate, paced by vsync.
                let matching = settings.cap == display_cap;
                if button(
                    u,
                    scale,
                    &if matching {
                        format!("Matches display ({display_cap} Hz)")
                    } else {
                        format!("Match display ({display_cap} Hz)")
                    },
                    !matching,
                ) {
                    settings.cap = display_cap;
                }
                slider(
                    u,
                    scale,
                    "Arena brightness",
                    true,
                    &mut settings.brightness,
                    0.7..=1.5,
                    0.01,
                    percent("0%"),
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.dynamic,
                    "Dynamic resolution",
                    true,
                    look,
                );
                if settings.dynamic {
                    slider(
                        u,
                        scale,
                        "Minimum scale",
                        true,
                        &mut settings.minimum,
                        0.4..=1.,
                        0.01,
                        percent("0%"),
                        look,
                    );
                    slider(
                        u,
                        scale,
                        "Target FPS",
                        true,
                        &mut settings.target,
                        30..=144,
                        1.,
                        fps,
                        look,
                    );
                } else {
                    slider(
                        u,
                        scale,
                        "3D render scale",
                        true,
                        &mut settings.scale,
                        0.4..=1.,
                        0.01,
                        percent("0%"),
                        look,
                    );
                }
                rule(u, scale);
                for (value, label, name) in [
                    (&mut settings.texture, "Texture detail", "Texture detail"),
                    (
                        &mut settings.shadows,
                        "Shadows / lights",
                        "Shadows and lights",
                    ),
                    (
                        &mut settings.detail,
                        "Models / scenery",
                        "Models and scenery",
                    ),
                    (
                        &mut settings.effects,
                        "Feathers / sparks",
                        "Feathers and sparks",
                    ),
                ] {
                    choices(
                        u,
                        scale,
                        Some((label, column)),
                        value,
                        &[(0, "Low"), (1, "Med"), (2, "High")],
                        |short| {
                            let quality = if short == "Med" { "Medium" } else { short };
                            format!("{name}, {quality}")
                        },
                        look,
                    );
                }
                toggle(
                    u,
                    scale,
                    &mut settings.antialias,
                    "Smooth 3D edges",
                    true,
                    look,
                );
                toggle(u, scale, &mut settings.outlines, "Ink outlines", true, look);
                heading(u, scale, "Fine detail");
                let v = &mut settings.visuals;
                for (value, label) in [
                    (&mut v.materials, "Track grain and highlights"),
                    (&mut v.lighting, "Soft sunlight and reflected light"),
                    (&mut v.atmosphere, "Distance haze"),
                    (&mut v.crowd, "Crowd variation"),
                    (&mut v.riders, "Rider detail"),
                    (&mut v.disable_glow, "Disable glow"),
                ] {
                    toggle(u, scale, value, label, true, look);
                }
                toggle(
                    u,
                    scale,
                    &mut settings.burn_marks,
                    "Laser burn marks",
                    true,
                    look,
                );
            }
            Tab::Audio => {
                if !audio_available {
                    paragraph(u, scale, "No audio output available.", ORANGE);
                }
                reconnect = button(u, scale, "Reconnect audio output", true);
                rule(u, scale);
                for (value, label, zero) in [
                    (&mut settings.master_volume, "Master volume", "Muted"),
                    (&mut settings.volume, "Sound effects", "Off"),
                    (&mut settings.music, "Music", "Off"),
                    (&mut settings.ambience, "Wind / crowd", "Off"),
                    (&mut settings.voice, "Race calls", "Off"),
                ] {
                    slider(
                        u,
                        scale,
                        label,
                        true,
                        value,
                        0.0..=1.,
                        0.01,
                        percent(zero),
                        look,
                    );
                }
                if button(u, scale, "Restore default mix", true) {
                    let defaults = Settings::default();
                    settings.master_volume = defaults.master_volume;
                    settings.volume = defaults.volume;
                    settings.music = defaults.music;
                    settings.ambience = defaults.ambience;
                    settings.voice = defaults.voice;
                }
            }
            Tab::HouseRules => house_rules(u, scale, settings),
            Tab::Gameplay => {
                heading(u, scale, "Mouse aim");
                slider(
                    u,
                    scale,
                    "Mouse sensitivity",
                    true,
                    &mut settings.sensitivity,
                    0.2..=3.,
                    0.05,
                    multiplier,
                    look,
                );
                slider(
                    u,
                    scale,
                    "Mouse vertical scale",
                    true,
                    &mut settings.mouse_vertical_scale,
                    VERTICAL,
                    0.05,
                    multiplier,
                    look,
                );
                paragraph(u, scale, VERTICAL_HINT, PAPER);
                toggle(
                    u,
                    scale,
                    &mut settings.invert_y,
                    "Invert vertical aim (mouse)",
                    true,
                    look,
                );
                if button(u, scale, "Reset mouse vertical scale", true) {
                    settings.mouse_vertical_scale = Settings::default().mouse_vertical_scale;
                }
                rule(u, scale);
                heading(u, scale, "Camera and play");
                slider(
                    u,
                    scale,
                    "Camera shake",
                    true,
                    &mut settings.shake,
                    0.0..=1.,
                    0.01,
                    percent("Off"),
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.speed_fov,
                    "Widen field of view at speed",
                    true,
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.show_practice_pace,
                    "Show personal best pace marker",
                    true,
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.alerts_in_play,
                    "Invite pop-ups and chime while riding",
                    true,
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.check_updates,
                    "Check for new versions",
                    true,
                    look,
                );
                paragraph(
                    u,
                    scale,
                    "Once a session, asks GitHub which release is newest. Sends nothing about you or this game. Off: no request is made.",
                    PAPER,
                );
            }
            Tab::Controller => {
                heading(u, scale, "P1 · Stick aim");
                paragraph(
                    u,
                    scale,
                    "Use left and right to adjust. Guests press Start on their own pad to tune it.",
                    PAPER,
                );
                let sticks = &mut settings.controller_sticks;
                let sensitivity = &mut settings.controller_sensitivity;
                for axis in [Axis::Sensitivity, Axis::Vertical] {
                    axis.slider(u, scale, sensitivity, sticks, true);
                }
                paragraph(u, scale, VERTICAL_HINT, PAPER);
                toggle(
                    u,
                    scale,
                    &mut settings.pad_invert_y,
                    "Invert vertical aim (controller)",
                    true,
                    look,
                );
                toggle(u, scale, &mut settings.aim_assist, "Aim assist", true, look);
                rule(u, scale);
                heading(u, scale, "Stick response");
                paragraph(u, scale, RESPONSE_HINT, PAPER);
                for axis in [Axis::MoveResponse, Axis::AimResponse] {
                    axis.slider(u, scale, sensitivity, sticks, true);
                }
                paragraph(u, scale, DEADZONE_HINT, PAPER);
                for axis in [Axis::MoveDeadzone, Axis::AimDeadzone, Axis::Rumble] {
                    axis.slider(u, scale, sensitivity, sticks, true);
                }
                toggle(
                    u,
                    scale,
                    &mut sticks.swapped,
                    "Swap movement and aim sticks",
                    true,
                    look,
                );
                if button(u, scale, RESET_STICKS, true) {
                    *sticks = Default::default();
                }
                paragraph(
                    u,
                    scale,
                    "Resets vertical scale, response, deadzones, rumble and stick swap. Keeps sensitivity, invert and bindings.",
                    PAPER,
                );
            }
        }
        // D-pad up/down use Shift+Tab/Tab. Keep the focused row clear of both fades.
        if let Some(id) = focus_in_pass(u)
            && Some(id) != before
            && let Some(row) = u.ctx().read_response(id)
            && row.gained_focus()
            && u.input(|i| !i.pointer.any_down())
        {
            u.scroll_to_rect(row.rect.expand(FADE * scale), None);
        }
    });
    scroll_hints(p.ui, scale, &scrolled);
    p.ui.data_mut(|data| data.insert_temp(id, tab));
    if loading && tab == Tab::Graphics {
        p.ui.put(
            p.rect(355., base + 609., 25., 25.),
            egui::Spinner::new().color(MINT),
        )
        .on_hover_text("Loading arena textures");
    }
    reconnect
}

/// Only count widgets already drawn in this pass. A scroll area can then
/// follow focus entering one of its rows without chasing a tab or footer.
pub(super) fn focus_in_pass(ui: &Ui) -> Option<egui::Id> {
    let id = ui.memory(|m| m.focused())?;
    ui.ctx()
        .viewport(|v| v.this_pass.widgets.contains(id))
        .then_some(id)
}

/// How far a scroll area's fade reaches into it, in panel units.
const FADE: f32 = 34.;

/// Over a scroll area with more above or below: a fade into the panel's ink
/// at that edge, so no row is simply cut through, and under the area a
/// "More" chevron that says there is more to scroll to.
pub(super) fn scroll_hints<R>(ui: &Ui, scale: f32, out: &egui::scroll_area::ScrollAreaOutput<R>) {
    let view = out.inner_rect;
    let hidden_below = out.content_size.y - out.state.offset.y - view.height();
    let hidden_above = out.state.offset.y;
    let painter = ui.painter().with_clip_rect(view);
    // The slanted panel's ink, as it reads behind the options.
    let ink = Color32::from_rgb(20, 30, 35);
    let fade = |edge: f32, toward: f32| {
        let steps = 12;
        let depth = FADE * scale;
        for i in 0..steps {
            let t0 = i as f32 / steps as f32;
            let t1 = (i + 1) as f32 / steps as f32;
            let (a, b) = (edge + toward * depth * t0, edge + toward * depth * t1);
            let band = Rect::from_x_y_ranges(view.x_range(), a.min(b)..=a.max(b));
            // Opaque at the edge, clear at the fade's inner end.
            let alpha = ((1. - t0) * 255.) as u8;
            painter.rect_filled(
                band,
                0.,
                Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), alpha),
            );
        }
    };
    if hidden_above > 1. {
        fade(view.top(), 1.);
    }
    if hidden_below > 1. {
        fade(view.bottom(), -1.);
        // Under the list, clear of its rows.
        let painter = ui.painter();
        let centre = pos2(view.center().x - 20. * scale, view.bottom() + 11. * scale);
        let pen = Stroke::new(2. * scale, MINT);
        for (a, b) in [
            (vec2(-7., -4.), vec2(0., 3.)),
            (vec2(0., 3.), vec2(7., -4.)),
        ] {
            painter.line_segment([centre + a * scale, centre + b * scale], pen);
        }
        painter.text(
            centre + vec2(12., 0.) * scale,
            Align2::LEFT_CENTER,
            "More",
            fonts::proportional(12. * scale),
            MINT,
        );
    }
}

/// Frames a second, as a limit or a target.
fn fps(v: f64) -> String {
    format!("{v:.0} fps")
}

/// The house rules tab: the experiments for skirmishes and hosted rooms,
/// off by default. Ride on Home always plays the standard rules.
fn house_rules(u: &mut egui::Ui, scale: f32, settings: &mut Settings) {
    use peck_session::Mode;
    let look = &ON_INK;
    let (title, line) = super::arena::rules_summary(settings, false);
    heading(u, scale, &title);
    paragraph(u, scale, &line, PAPER);
    paragraph(
        u,
        scale,
        "Speed kills is the standard: Breakaway with kills. These experiments \
         change Arena skirmish and the rooms you host; Ride on Home always plays \
         the standard.",
        PAPER,
    );
    rule(u, scale);
    paragraph(u, scale, "Arena skirmish", MINT);
    choices(
        u,
        scale,
        None,
        &mut settings.skirmish_mode,
        &[
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
            (Mode::Cake, "King of the Cake"),
        ],
        |label| format!("Skirmish mode, {label}"),
        look,
    );
    paragraph(u, scale, "Hosted rooms", MINT);
    choices(
        u,
        scale,
        None,
        &mut settings.lan_mode,
        &[
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
        ],
        |label| format!("Hosted room mode, {label}"),
        look,
    );
    rule(u, scale);
    twist_toggles(u, scale, settings);
    rule(u, scale);
    if button(
        u,
        scale,
        "Back to standard  ·  Speed kills",
        settings.house_rules(false) || settings.house_rules(true),
    ) {
        settings.standard_rules();
    }
}

/// The twists as switches on the dark panel: Game options' House rules tab
/// and a hosted room's lobby.
pub(super) fn twist_toggles(u: &mut egui::Ui, scale: f32, settings: &mut Settings) {
    use peck_session::Twists;
    let look = &ON_INK;
    let mut twists = settings.twists;
    let mut breakaway = twists.breakaway();
    if toggle(
        u,
        scale,
        &mut breakaway,
        "Breakaway: run to fire, gadgets and the EMP",
        true,
        look,
    )
    .changed()
    {
        twists = twists.with(Twists::BREAKAWAY, breakaway);
        if breakaway {
            twists = twists.with(Twists::BUNTING, false);
        }
    }
    // The joust under kills (v58): in the standard, a house rule off.
    // Nobody dies always has it.
    let mut joust = twists.joust() || twists.nobody_dies();
    if toggle(
        u,
        scale,
        &mut joust,
        "The joust: with no gadget, hold right click; at full power it kills",
        !twists.nobody_dies(),
        look,
    )
    .changed()
    {
        twists = twists.with(Twists::JOUST, joust);
    }
    let mut nobody_dies = twists.nobody_dies();
    if toggle(
        u,
        scale,
        &mut nobody_dies,
        "Nobody dies: knock-offs score, nobody is killed",
        true,
        look,
    )
    .changed()
    {
        twists = if nobody_dies {
            twists.with(Twists::NOBODY_DIES, true)
        } else {
            twists.with(
                Twists::NOBODY_DIES | Twists::ANY_SADDLE | Twists::FURTHEST_RUN | Twists::BUNTING,
                false,
            )
        };
    }
    let mut furthest = twists.furthest_run();
    if toggle(
        u,
        scale,
        &mut furthest,
        "Furthest run: score metres (needs Nobody dies)",
        true,
        look,
    )
    .changed()
    {
        twists = twists
            .with(Twists::FURTHEST_RUN, furthest)
            .with(Twists::NOBODY_DIES, furthest || twists.nobody_dies());
    }
    let mut saddle = twists.any_saddle();
    if toggle(
        u,
        scale,
        &mut saddle,
        "Any saddle: take any loose bird (needs Nobody dies)",
        true,
        look,
    )
    .changed()
    {
        twists = twists
            .with(Twists::ANY_SADDLE, saddle)
            .with(Twists::NOBODY_DIES, saddle || twists.nobody_dies());
    }
    let mut bunting = twists.bunting();
    if toggle(
        u,
        scale,
        &mut bunting,
        "Bunting: string lines across the lane (needs Nobody dies, no Breakaway)",
        true,
        look,
    )
    .changed()
    {
        twists = if bunting {
            twists
                .with(Twists::NOBODY_DIES | Twists::BUNTING, true)
                .with(Twists::BREAKAWAY, false)
        } else {
            twists.with(Twists::BUNTING, false)
        };
    }
    settings.twists = twists;
}

#[cfg(test)]
pub(super) fn tuning_context() -> egui::Context {
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "barlow".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("Display".into()), vec!["barlow".into()]);
    ctx.set_fonts(fonts);
    ctx.enable_accesskit();
    ctx
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Key;

    // The events main sends for D-pad down, right and South. No injected
    // focus, pointer position or preselected tab.
    fn frame(ctx: &egui::Context, settings: &mut Settings, key: Option<Key>) -> String {
        let events = key
            .into_iter()
            .flat_map(|key| {
                [true, false].map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
            })
            .collect();
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                events,
                ..Default::default()
            },
            |ui| {
                let mut panel = Panel {
                    ui,
                    origin: Pos2::ZERO,
                    scale: 1.,
                };
                advanced_options(
                    &mut panel,
                    0.,
                    settings,
                    GraphicsPreset::Medium,
                    (60, (&[], None)),
                    false,
                    true,
                );
                // Read the laid-out response in this pass. After run_ui swaps
                // passes, read_response can return the pre-scroll rectangle.
                if key.is_none()
                    && let Some(id) = focus_in_pass(ui)
                {
                    let row = ui.ctx().read_response(id).unwrap();
                    assert!(
                        row.interact_rect.contains_rect(row.rect),
                        "focused row {:?} is clipped by {:?}",
                        row.rect,
                        row.interact_rect,
                    );
                }
            },
        );
        let update = output.platform_output.accesskit_update.unwrap();
        update
            .nodes
            .iter()
            .find(|(id, _)| *id == update.focus)
            .and_then(|(_, node)| node.label())
            .unwrap_or_default()
            .to_owned()
    }

    fn down_to(ctx: &egui::Context, settings: &mut Settings, target: &str) {
        for _ in 0..24 {
            if frame(ctx, settings, Some(Key::Tab)) == target {
                // Give scrolling and the slider's horizontal focus lock a frame.
                assert_eq!(frame(ctx, settings, None), target);
                return;
            }
        }
        panic!("D-pad could not reach {target}");
    }

    #[test]
    fn pad_compares_presets_without_losing_personal_changes() {
        let ctx = tuning_context();
        let mut s = Settings {
            cap: 144,
            ..Settings::default()
        };
        GraphicsPreset::Ultra.apply(&mut s);
        let original = Quality::read(&s);
        frame(&ctx, &mut s, None);
        assert!(graphics_tab(&ctx));
        down_to(&ctx, &mut s, "Use recommended  ·  Medium");
        frame(&ctx, &mut s, Some(Key::Enter));
        assert_eq!(s.cap, 60);
        let recommended = Quality::read(&s);
        assert_ne!(original, recommended);
        s.split_preset = Some(GraphicsPreset::Low);
        s.accessibility.reduce_motion = true;
        down_to(&ctx, &mut s, "Undo preset  ·  Ultra");
        frame(&ctx, &mut s, Some(Key::Enter));
        assert_eq!((Quality::read(&s), s.cap), (original, 144));
        assert_eq!(frame(&ctx, &mut s, None), "Redo preset  ·  Medium");
        s.cap = 90;
        frame(&ctx, &mut s, Some(Key::Enter));
        assert_eq!((Quality::read(&s), s.cap), (recommended, 90));
        assert_eq!(frame(&ctx, &mut s, None), "Undo preset  ·  Ultra");
        frame(&ctx, &mut s, Some(Key::Enter));
        assert_eq!((Quality::read(&s), s.cap), (original, 90));
        assert_eq!(s.split_preset, Some(GraphicsPreset::Low));
        assert!(s.accessibility.reduce_motion);
    }

    #[test]
    fn pad_alone_reaches_tuning_and_reset_on_both_tabs() {
        for controller in [false, true] {
            let ctx = tuning_context();
            let mut s = Settings::default();
            frame(&ctx, &mut s, None);
            let tab = if controller {
                "Controller options"
            } else {
                "Gameplay options"
            };
            down_to(&ctx, &mut s, tab);
            frame(&ctx, &mut s, Some(Key::Enter));
            if controller {
                for axis in [
                    Axis::Sensitivity,
                    Axis::Vertical,
                    Axis::MoveResponse,
                    Axis::AimResponse,
                    Axis::MoveDeadzone,
                    Axis::AimDeadzone,
                    Axis::Rumble,
                ] {
                    down_to(&ctx, &mut s, axis.label());
                    frame(&ctx, &mut s, Some(Key::ArrowRight));
                }
                assert_eq!(s.controller_sticks.vertical_scale, 1.05);
                assert_eq!(s.controller_sticks.move_response, 1.05);
                assert_eq!(s.controller_sticks.aim_response, 1.75);
                assert_eq!(s.mouse_vertical_scale, 1.);
                down_to(&ctx, &mut s, RESET_STICKS);
                frame(&ctx, &mut s, Some(Key::Enter));
                assert_eq!(s.controller_sticks, Sticks::default());
                assert_eq!(s.controller_sensitivity, 1.05);
            } else {
                down_to(&ctx, &mut s, "Mouse sensitivity");
                frame(&ctx, &mut s, Some(Key::ArrowRight));
                assert_eq!(s.sensitivity, 1.05);
                down_to(&ctx, &mut s, "Mouse vertical scale");
                frame(&ctx, &mut s, Some(Key::ArrowRight));
                assert_eq!(s.mouse_vertical_scale, 1.05);
                assert_eq!(s.controller_sticks, Sticks::default());
                down_to(&ctx, &mut s, "Reset mouse vertical scale");
                frame(&ctx, &mut s, Some(Key::Enter));
                assert_eq!(s.mouse_vertical_scale, 1.);
                assert_eq!(s.sensitivity, 1.05);
            }
        }
    }
}
