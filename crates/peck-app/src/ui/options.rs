use super::*;
use widgets::{ON_INK, button, choices, heading, paragraph, percent, rule, slider, toggle};

/// The Game options page's tabs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    #[default]
    Graphics,
    Audio,
    Gameplay,
    HouseRules,
}

/// Where the open tab is kept between frames.
pub(super) fn tab_id() -> egui::Id {
    egui::Id::new("game options tab")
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
            (Tab::HouseRules, "House rules"),
        ],
        |title| format!("{title} options"),
        look,
    );
    body.add_space(4. * scale);

    // A label column wide enough for "Feathers / sparks".
    let column = 128.;
    let scrolled = egui::ScrollArea::vertical()
        .id_salt(tab)
        .max_height(rect.height() - 47. * scale)
        .show(&mut body, |u| match tab {
            Tab::Graphics => {
                heading(u, scale, "Graphics quality");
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
                    GraphicsPreset::ALL[preset].apply(settings);
                }
                if button(
                    u,
                    scale,
                    &format!("Use recommended  ·  {}", recommended.label()),
                    true,
                ) {
                    recommended.apply(settings);
                    settings.cap = display_cap;
                }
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
                    &mut settings.invert_y,
                    "Invert vertical aim (mouse)",
                    true,
                    look,
                );
                toggle(
                    u,
                    scale,
                    &mut settings.pad_invert_y,
                    "Invert vertical aim (controller)",
                    true,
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
                rule(u, scale);
                heading(u, scale, "Controller sticks");
                toggle(
                    u,
                    scale,
                    &mut settings.controller_sticks.swapped,
                    "Swap steering and aim sticks",
                    true,
                    look,
                );
                for (value, label) in [
                    (
                        &mut settings.controller_sticks.steering_deadzone,
                        "Steering deadzone",
                    ),
                    (&mut settings.controller_sticks.aim_deadzone, "Aim deadzone"),
                ] {
                    slider(
                        u,
                        scale,
                        label,
                        true,
                        value,
                        0.0..=0.5,
                        0.01,
                        percent("None"),
                        look,
                    )
                    .on_hover_text("Raise the deadzone if the stick drifts when released.");
                }
                slider(
                    u,
                    scale,
                    "Rumble",
                    true,
                    &mut settings.controller_sticks.rumble,
                    0.0..=1.0,
                    0.01,
                    percent("Off"),
                    look,
                )
                .on_hover_text(
                    "Controller vibration for hits, falls, shots and scores. Slide to 0 to turn it off.",
                );
                if button(u, scale, "Restore default controller settings", true) {
                    settings.controller_sticks = Default::default();
                }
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
        "The joust: hold Peck to lower the beak; at a gallop it kills",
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
