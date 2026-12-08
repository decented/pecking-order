use super::*;

pub(super) fn advanced_options(
    p: &mut Panel<'_>,
    base: f32,
    settings: &mut Settings,
    recommended: GraphicsPreset,
    loading: bool,
    audio_available: bool,
) -> bool {
    #[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
    enum Tab {
        #[default]
        Graphics,
        Audio,
        Gameplay,
        HouseRules,
    }
    let id = egui::Id::new("game options tab");
    let mut tab =
        p.ui.data(|data| data.get_temp::<Tab>(id).unwrap_or_default());
    let mut reconnect = false;
    let rect = p.rect(40., base + 146., 354., 436.);
    let scale = p.scale;
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.spacing_mut().item_spacing = vec2(9., 9.) * scale;
    body.style_mut().override_font_id = Some(FontId::proportional(16. * scale));
    body.horizontal(|u| {
        for (value, title) in [
            (Tab::Graphics, "Graphics"),
            (Tab::Audio, "Audio"),
            (Tab::Gameplay, "Gameplay"),
            (Tab::HouseRules, "House rules"),
        ] {
            u.selectable_value(&mut tab, value, title);
        }
    });
    body.separator();

    egui::ScrollArea::vertical()
        .id_salt(tab)
        .max_height(rect.height() - 38. * scale)
        .show(&mut body, |u| match tab {
            Tab::Graphics => {
                u.label("Graphics quality");
                u.horizontal(|u| {
                    for preset in GraphicsPreset::ALL {
                        let control = u.selectable_label(preset.matches(settings), preset.label());
                        if control.clicked() {
                            preset.apply(settings);
                        }
                        accessible_radio(
                            control,
                            &format!("{} graphics preset", preset.label()),
                            preset.matches(settings),
                        );
                    }
                });
                if u.button(format!("Use recommended  ·  {}", recommended.label()))
                    .clicked()
                {
                    recommended.apply(settings);
                }
                let previous_output = settings.output;
                let medium_scale = !settings.dynamic && GraphicsPreset::Medium.matches(settings);
                u.horizontal(|u| {
                    u.label("Window size");
                    for (value, label) in [(0, "Default"), (1, "720p"), (2, "1080p")] {
                        let control = u.selectable_value(&mut settings.output, value, label);
                        accessible_radio(
                            control,
                            &format!("Window size, {label}"),
                            settings.output == value,
                        );
                    }
                });
                if previous_output != settings.output && medium_scale {
                    settings.scale = GraphicsPreset::Medium.detail_and_scale(settings.output).1;
                }
                u.add(egui::Slider::new(&mut settings.cap, 30..=240).text("Frame limit"));
                u.add(
                    egui::Slider::new(&mut settings.brightness, 0.7..=1.5)
                        .text("Arena brightness")
                        .fixed_decimals(2),
                );
                u.checkbox(&mut settings.dynamic, "Dynamic resolution");
                if settings.dynamic {
                    u.add(egui::Slider::new(&mut settings.minimum, 0.4..=1.).text("Minimum scale"));
                    u.add(egui::Slider::new(&mut settings.target, 30..=144).text("Target FPS"));
                } else {
                    u.add(egui::Slider::new(&mut settings.scale, 0.4..=1.).text("3D render scale"));
                }
                u.separator();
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
                    u.horizontal(|u| {
                        u.label(label);
                        for (index, (short, quality)) in
                            [("Low", "Low"), ("Med", "Medium"), ("High", "High")]
                                .into_iter()
                                .enumerate()
                        {
                            let control = u.selectable_value(value, index as u8, short);
                            accessible_radio(
                                control,
                                &format!("{name}, {quality}"),
                                *value == index as u8,
                            );
                        }
                    });
                }
                u.checkbox(&mut settings.antialias, "Smooth 3D edges");
                u.checkbox(&mut settings.outlines, "Ink outlines");
            }
            Tab::Audio => {
                if !audio_available {
                    u.label("No audio output available.");
                }
                reconnect = u.button("Reconnect audio output").clicked();
                u.separator();
                for (value, label) in [
                    (&mut settings.master_volume, "Master volume"),
                    (&mut settings.volume, "Sound effects"),
                    (&mut settings.music, "Music"),
                    (&mut settings.ambience, "Wind / crowd"),
                    (&mut settings.voice, "Race calls"),
                ] {
                    u.add(egui::Slider::new(value, 0.0..=1.).text(label));
                }
                if u.button("Restore default mix").clicked() {
                    let defaults = Settings::default();
                    settings.master_volume = defaults.master_volume;
                    settings.volume = defaults.volume;
                    settings.music = defaults.music;
                    settings.ambience = defaults.ambience;
                    settings.voice = defaults.voice;
                }
            }
            Tab::HouseRules => house_rules(u, settings),
            Tab::Gameplay => {
                u.add(egui::Slider::new(&mut settings.shake, 0.0..=1.).text("Camera shake"));
                u.checkbox(&mut settings.invert_y, "Invert vertical aim");
                u.checkbox(&mut settings.speed_fov, "Widen field of view at speed");
                u.checkbox(
                    &mut settings.show_practice_pace,
                    "Show personal best pace marker",
                );
                u.checkbox(
                    &mut settings.alerts_in_play,
                    "Invite pop-ups and chime while riding",
                );
                u.separator();
                u.label("Skirmish bot difficulty");
                u.horizontal(|u| {
                    for (value, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
                        let control =
                            u.selectable_value(&mut settings.difficulty, value as u8, label);
                        accessible_radio(
                            control,
                            &format!("Skirmish bot difficulty, {label}"),
                            settings.difficulty == value as u8,
                        );
                    }
                });
                u.separator();
                u.label("Controller sticks");
                u.checkbox(
                    &mut settings.controller_sticks.swapped,
                    "Swap steering and aim sticks",
                );
                for (value, label) in [
                    (
                        &mut settings.controller_sticks.steering_deadzone,
                        "Steering deadzone",
                    ),
                    (&mut settings.controller_sticks.aim_deadzone, "Aim deadzone"),
                ] {
                    u.add(
                        egui::Slider::new(value, 0.0..=0.5)
                            .text(label)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
                            .custom_parser(|s| {
                                s.trim()
                                    .trim_end_matches('%')
                                    .parse::<f64>()
                                    .ok()
                                    .map(|v| v / 100.)
                            }),
                    )
                    .on_hover_text("Raise the deadzone if the stick drifts when released.");
                }
                u.add(
                    egui::Slider::new(&mut settings.controller_sticks.rumble, 0.0..=1.0)
                        .text("Rumble")
                        .custom_formatter(|v, _| {
                            if v <= 0. {
                                "Off".into()
                            } else {
                                format!("{:.0}%", v * 100.)
                            }
                        })
                        .custom_parser(|s| {
                            let s = s.trim();
                            if s.eq_ignore_ascii_case("off") {
                                return Some(0.);
                            }
                            s.trim_end_matches('%').parse::<f64>().ok().map(|v| v / 100.)
                        }),
                )
                .on_hover_text("Controller vibration for hits, falls, shots and scores. Slide to 0 to turn it off.");
                if u.button("Restore default controller settings").clicked() {
                    settings.controller_sticks = Default::default();
                }
            }
        });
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

/// The house rules tab: the experiments for skirmishes and hosted rooms,
/// off by default. Ride on Home always plays the standard rules.
fn house_rules(u: &mut egui::Ui, settings: &mut Settings) {
    use peck_session::{Mode, Twists};
    let (title, line) = super::arena::rules_summary(settings, false);
    u.label(egui::RichText::new(title).strong());
    u.label(line);
    u.label(
        "Speed kills is the standard: Breakaway with kills. These experiments \
         change Arena skirmish and the rooms you host; Ride on Home always plays \
         the standard.",
    );
    u.separator();
    u.label("Arena skirmish");
    u.horizontal(|u| {
        for (mode, label) in [
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
            (Mode::Cake, "King of the Cake"),
        ] {
            let control = u.selectable_value(&mut settings.skirmish_mode, mode, label);
            accessible_radio(
                control,
                &format!("Skirmish mode, {label}"),
                settings.skirmish_mode == mode,
            );
        }
    });
    u.label("Hosted rooms");
    u.horizontal(|u| {
        for (mode, label) in [
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
        ] {
            let control = u.selectable_value(&mut settings.lan_mode, mode, label);
            accessible_radio(
                control,
                &format!("Hosted room mode, {label}"),
                settings.lan_mode == mode,
            );
        }
    });
    u.separator();
    let mut twists = settings.twists;
    let mut breakaway = twists.breakaway();
    if u.checkbox(
        &mut breakaway,
        "Breakaway: run to fire, gadgets and the EMP",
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
    if u.add_enabled(
        !twists.nobody_dies(),
        egui::Checkbox::new(
            &mut joust,
            "The joust: hold Peck to lower the beak; at a gallop it kills",
        ),
    )
    .changed()
    {
        twists = twists.with(Twists::JOUST, joust);
    }
    let mut nobody_dies = twists.nobody_dies();
    if u.checkbox(
        &mut nobody_dies,
        "Nobody dies: knock-offs score, nobody is killed",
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
    if u.checkbox(
        &mut furthest,
        "Furthest run: score metres (needs Nobody dies)",
    )
    .changed()
    {
        twists = twists
            .with(Twists::FURTHEST_RUN, furthest)
            .with(Twists::NOBODY_DIES, furthest || twists.nobody_dies());
    }
    let mut saddle = twists.any_saddle();
    if u.checkbox(
        &mut saddle,
        "Any saddle: take any loose bird (needs Nobody dies)",
    )
    .changed()
    {
        twists = twists
            .with(Twists::ANY_SADDLE, saddle)
            .with(Twists::NOBODY_DIES, saddle || twists.nobody_dies());
    }
    let mut bunting = twists.bunting();
    if u.checkbox(
        &mut bunting,
        "Bunting: string lines across the lane (needs Nobody dies, no Breakaway)",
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
    u.separator();
    if u.add_enabled(
        settings.house_rules(false) || settings.house_rules(true),
        egui::Button::new("Back to standard  ·  Speed kills"),
    )
    .clicked()
    {
        settings.standard_rules();
    }
}
