use super::*;

fn mode_selector(p: &mut Panel<'_>, y: f32, settings: &mut Settings) {
    use peck_session::Mode;
    const MODES: [(Mode, &str); 3] = [
        (Mode::FreeForAll, "Free-for-all"),
        (Mode::Teams, "Team Frag"),
        (Mode::Cake, "King of the Cake"),
    ];
    // Size the three chips to their labels across the panel.
    let (left, room, gap, pad) = (28., 335., 6., 18.);
    let font = |size: f32| FontId::new(size * p.scale, FontFamily::Name("Display".into()));
    let widths = |size: f32| {
        MODES.map(|(_, label)| {
            p.ui.painter()
                .layout_no_wrap(label.to_owned(), font(size), INK)
                .size()
                .x
                / p.scale
                + pad
        })
    };
    let mut size = 17.;
    while size > 12. && widths(size).iter().sum::<f32>() + 2. * gap > room {
        size -= 0.5;
    }
    let widths = widths(size);
    let spare = (room - widths.iter().sum::<f32>() - 2. * gap).max(0.) / 3.;
    let mut x = left;
    let mut focused = false;
    for ((mode, label), width) in MODES.into_iter().zip(widths) {
        let width = width + spare;
        let id = egui::Id::new(("skirmish mode", label));
        let active = settings.skirmish_mode == mode;
        let rect = p.rect(x, y, width, 30.);
        let response = p.ui.interact(rect, id, egui::Sense::click());
        let hot = response.hovered() || response.has_focus();
        p.ui.painter().rect_filled(
            rect,
            2.,
            if active {
                INK
            } else if hot {
                Color32::WHITE
            } else {
                Color32::from_rgb(221, 209, 182)
            },
        );
        p.ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font(size),
            if active { PAPER } else { INK },
        );
        if mode == Mode::Teams && active {
            team_glyph(
                p.ui.painter(),
                p.xy(x + width - 9., y + 15.),
                9. * p.scale,
                Team::Mint,
            );
        }
        accessible_radio(response.clone(), &format!("Match mode: {label}"), active);
        if response.clicked() {
            settings.skirmish_mode = mode;
        }
        focused |= response.has_focus();
        x += width + gap;
    }
    let description = mode_description(settings.skirmish_mode, settings.bots);
    p.text(left, y + 35., 14., &description, INK, false);
    if focused {
        let index = MODES
            .iter()
            .position(|(mode, _)| *mode == settings.skirmish_mode)
            .unwrap_or(0);
        let step = p.ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                Some(index.saturating_sub(1))
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                Some((index + 1).min(MODES.len() - 1))
            } else {
                None
            }
        });
        if let Some(next) = step {
            let (mode, label) = MODES[next];
            settings.skirmish_mode = mode;
            p.ui.memory_mut(|memory| memory.request_focus(egui::Id::new(("skirmish mode", label))));
        }
    }
}

pub(super) fn arena_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    m: Menu<'_>,
) -> Option<Choice> {
    use peck_session::ArenaId;
    let hosting = m.page == Page::HostSelect;
    let launch = if hosting { Choice::Host } else { Choice::Bots };
    let left = p.rect(0., 0., 391., screen.height() / p.scale);
    p.ui.painter().rect_filled(left, 0., PAPER);
    p.text(
        28.,
        base + 16.,
        15.,
        if hosting {
            "HOST LAN MATCH"
        } else {
            "ARENA SKIRMISH"
        },
        INK,
        false,
    );
    p.text(25., base + 48., 48., "CHOOSE ARENA", INK, true);
    p.text(
        28.,
        base + 109.,
        15.,
        if hosting {
            "Up / Down to choose   ·   Enter to host"
        } else {
            "Up / Down to choose   ·   Enter to start"
        },
        INK,
        false,
    );
    let ids = ArenaId::ALL.map(|arena| egui::Id::new(("arena-card", arena as u8)));
    let (mut selected, launch_key) = arena_keyboard(p.ui, &ids, m.settings.map as usize);
    let cards = ArenaId::ALL.map(|arena| {
        let i = arena as usize;
        let rect = p.rect(27., base + 146. + i as f32 * 83., 336., 70.);
        let response = p.ui.interact(rect, ids[i], egui::Sense::click());
        if response.clicked() {
            selected = i;
        }
        (rect, response)
    });
    m.settings.map = ArenaId::ALL[selected];
    for (i, (arena, subtitle)) in ArenaId::ALL
        .into_iter()
        .zip([
            "Banked stadium",
            "Canyon riverbed",
            "Savannah relay station",
        ])
        .enumerate()
    {
        let y = base + 146. + i as f32 * 83.;
        let hot = i == selected;
        let (rect, response) = &cards[i];
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                response.enabled(),
                hot,
                arena.title(),
            )
        });
        let bg = if hot {
            INK
        } else if response.hovered() || response.has_focus() {
            Color32::WHITE
        } else {
            Color32::from_rgb(226, 213, 188)
        };
        p.ui.painter().rect_filled(*rect, 2., bg);
        if hot {
            p.ui.painter()
                .rect_filled(p.rect(27., y, 5., 70.), 0., ORANGE);
        }
        if response.has_focus() {
            p.ui.painter().rect_stroke(
                rect.shrink(3. * p.scale),
                2.,
                Stroke::new(2. * p.scale, if hot { MINT } else { INK }),
                egui::StrokeKind::Inside,
            );
        }
        p.text(
            41.,
            y + 4.,
            30.,
            arena.title(),
            if hot { PAPER } else { INK },
            true,
        );
        p.text(
            43.,
            y + 43.,
            16.,
            subtitle,
            if hot { MINT } else { INK },
            false,
        );
    }
    p.text(
        28.,
        base + 402.,
        16.,
        crate::cup::LINES[selected],
        INK,
        true,
    );
    // The LAN host shares this page. Its rooms offer free-for-all and Team
    // Frag with an optional bot fill; King of the Cake stays local.
    let (button_y, back_y) = (base + 550., base + 600.);
    if m.page == Page::SkirmishSelect {
        combat_basics(p, screen, m.settings);
        mode_selector(p, base + 426., m.settings);
        p.text(28., base + 482., 16., "Opponents", INK, true);
        p.ui.put(
            p.rect(131., base + 479., 227., 28.),
            egui::Slider::new(&mut m.settings.bots, 1..=15),
        );
        p.text(28., base + 515., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 508., 79., 33.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
    } else {
        use peck_session::Mode;
        if m.settings.lan_mode == Mode::Cake {
            m.settings.lan_mode = Mode::FreeForAll;
        }
        for (i, (mode, label)) in [
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
        ]
        .into_iter()
        .enumerate()
        {
            if chip(
                p,
                [28. + i as f32 * 168., base + 426., 162., 30.],
                label,
                m.settings.lan_mode == mode,
            ) {
                m.settings.lan_mode = mode;
            }
        }
        p.text(28., base + 470., 16., "Bot fill", INK, true);
        p.ui.put(
            p.rect(131., base + 467., 227., 28.),
            egui::Slider::new(&mut m.settings.lan_bots, 0..=14),
        );
        p.text(28., base + 497., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 490., 79., 28.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
        let people = 16 - m.settings.lan_bots.min(14);
        for (i, (online, label)) in [(false, "LAN only"), (true, "Internet room")]
            .into_iter()
            .enumerate()
        {
            if chip(
                p,
                [28. + i as f32 * 126., base + 521., 120., 26.],
                label,
                m.settings.lan_online == online,
            ) {
                m.settings.lan_online = online;
            }
        }
        p.text(
            286.,
            base + 528.,
            12.,
            &format!("{people} people"),
            INK,
            false,
        );
    }
    let action = if hosting && m.settings.lan_online {
        "Open internet room"
    } else if hosting {
        "Open LAN room"
    } else if m.settings.skirmish_mode == peck_session::Mode::Teams {
        "Start Team Frag"
    } else if m.settings.skirmish_mode == peck_session::Mode::Cake {
        "Start cake match"
    } else {
        "Start skirmish"
    };
    let action_label = format!("{action}  ·  {}", m.settings.map.title());
    if p.button(28., button_y, 336., &action_label, true) || launch_key {
        return Some(launch);
    }
    // Back is a narrow chip so the four rules switches fit beside it.
    let back = chip_response(
        p,
        [28., back_y, 34., 34.],
        egui::Id::new("skirmish-back"),
        "‹",
        false,
    );
    accessible_button(&back, "Back");
    if back.clicked() {
        return Some(Choice::Home);
    }
    twist_switch(p, [68., back_y, 278., 34.], m.settings);
    None
}

/// The experimental rules, shared by the skirmish and LAN host pages. The
/// first chip picks the scoring: off, Nobody dies (knock-offs), or Furthest
/// run (metres, free-for-all only). Any saddle and Bunting need Nobody dies
/// and so turn it on.
fn twist_switch(p: &mut Panel<'_>, bounds: [f32; 4], settings: &mut Settings) {
    use peck_session::Twists;
    let [x, y, width, height] = bounds;
    let first = (width - 12.) * 0.35;
    let second = (width - 12.) * 0.31;
    let third = width - 12. - first - second;
    // Furthest run scores a free-for-all only.
    let ffa = settings.skirmish_mode == peck_session::Mode::FreeForAll;
    let on = settings.twists.nobody_dies();
    let furthest = ffa && settings.twists.furthest_run();
    let label = if furthest {
        "Furthest run"
    } else {
        "Nobody dies"
    };
    // One chip for the scoring: off, Nobody dies (knock-offs), Furthest run
    // (metres), then off again.
    if chip(p, [x, y, first, height], label, on) {
        settings.twists = if !on {
            settings
                .twists
                .with(Twists::NOBODY_DIES, true)
                .with(Twists::FURTHEST_RUN, false)
        } else if !furthest && ffa {
            settings.twists.with(Twists::FURTHEST_RUN, true)
        } else {
            settings.twists.with(
                Twists::NOBODY_DIES
                    | Twists::ANY_SADDLE
                    | Twists::FURTHEST_RUN
                    | Twists::BUNTING
                    | Twists::BREAKAWAY,
                false,
            )
        };
    }
    let saddle = settings.twists.any_saddle();
    if chip(p, [x + first + 6., y, second, height], "Any saddle", saddle) {
        settings.twists = if saddle {
            settings.twists.with(Twists::ANY_SADDLE, false)
        } else {
            settings
                .twists
                .with(Twists::NOBODY_DIES | Twists::ANY_SADDLE, true)
        };
    }
    // The third chip: off, Breakaway, Bunting, then off again. Both need
    // Nobody dies, and both use Use (F), so only one is on at a time.
    let breakaway = settings.twists.breakaway();
    let bunting = settings.twists.bunting();
    let label = if bunting { "Bunting" } else { "Breakaway" };
    if chip(
        p,
        [x + first + second + 12., y, third, height],
        label,
        breakaway || bunting,
    ) {
        settings.twists = if breakaway {
            settings
                .twists
                .with(Twists::BREAKAWAY, false)
                .with(Twists::BUNTING, true)
        } else if bunting {
            settings.twists.with(Twists::BUNTING, false)
        } else {
            settings
                .twists
                .with(Twists::BUNTING, false)
                .with(Twists::NOBODY_DIES | Twists::BREAKAWAY, true)
        };
    }
}
