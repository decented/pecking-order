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
    let font = |size: f32| fonts::new(size * p.scale, FontFamily::Name("Display".into()));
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
        let hot = lit(&response);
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

/// "7 bots", "1 bot", or the word for none.
fn bots_label(count: f64, none: &str) -> String {
    match count.round() as u32 {
        0 => none.to_owned(),
        1 => "1 bot".to_owned(),
        n => format!("{n} bots"),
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
            "HOST A MATCH"
        } else {
            "ARENA SKIRMISH"
        },
        INK,
        false,
    );
    p.text(25., base + 48., 48., "CHOOSE ARENA", INK, true);
    // The two hint lines between the heading and the cards, and the
    // cards' title and subtitle, hold Largest text at most; the
    // rest of the page takes Huge.
    let page_factor = fonts::factor();
    fonts::set(page_factor.min(TextSize::Largest.factor()));
    p.text_in(
        (28., base + 109., 351.),
        15.,
        if hosting {
            "Arrows to choose   ·   Enter to host"
        } else {
            "Arrows to choose   ·   Enter to start"
        },
        INK,
        false,
    );
    if !hosting {
        // Couch play needs no room: a spare pad joins this machine's match.
        p.text(
            28.,
            base + 127.,
            13.,
            "Press Y on a second pad to ride along",
            INK,
            false,
        );
    }
    let rules_open_id = egui::Id::new(("house rules open", hosting));
    let rules_open =
        p.ui.data(|data| data.get_temp::<bool>(rules_open_id).unwrap_or(false));
    let ids = ArenaId::ALL.map(|arena| egui::Id::new(("arena-card", arena as u8)));
    // Match cards are contiguous, but the course IDs precede XL in the enum.
    let current = ArenaId::ALL
        .iter()
        .position(|&arena| arena == m.settings.map)
        .unwrap_or(0);
    let (mut selected, launch_key) = if rules_open {
        (current, false)
    } else {
        arena_keyboard(p.ui, &ids, current)
    };
    const CARD_HEIGHT: f32 = 45.;
    // Two columns, five and four: room for nine arenas.
    const CARD_WIDTH: f32 = 164.;
    let card_x = |i: usize| 27. + (i / ARENA_ROWS) as f32 * (CARD_WIDTH + 8.);
    let card_y = |i: usize| base + 146. + (i % ARENA_ROWS) as f32 * (CARD_HEIGHT + 6.);
    let cards: [_; ArenaId::ALL.len()] = std::array::from_fn(|i| {
        let rect = p.rect(card_x(i), card_y(i), CARD_WIDTH, CARD_HEIGHT);
        let sense = if rules_open {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        };
        let response = p.ui.interact(rect, ids[i], sense);
        if response.clicked() {
            selected = i;
        }
        (rect, response)
    });
    m.settings.map = ArenaId::ALL[selected];
    let subtitles: Vec<&str> = ArenaId::ALL.iter().map(|&map| subtitle(map)).collect();
    // One text size for every card: the largest at which each one's title
    // and subtitle fit it.
    let lines = |i: usize, hot: bool| {
        let (x, y) = (card_x(i), card_y(i));
        (
            (y + CARD_HEIGHT * 0.5, Some(CARD_HEIGHT)),
            [
                (
                    x + 13.,
                    21.,
                    ArenaId::ALL[i].title(),
                    if hot { PAPER } else { INK },
                    true,
                    Some(CARD_WIDTH - 19.),
                ),
                (
                    x + 14.,
                    14.,
                    subtitles[i],
                    if hot { MINT } else { INK },
                    false,
                    Some(CARD_WIDTH - 20.),
                ),
            ],
        )
    };
    while fonts::factor() > 1.
        && !(0..subtitles.len()).all(|i| {
            let (room, lines) = lines(i, false);
            p.stack_at(room, &lines, false)
        })
    {
        fonts::set((fonts::factor() - 0.03).max(1.));
    }
    for (i, arena) in ArenaId::ALL.into_iter().enumerate().filter(|_| !rules_open) {
        let (x, y) = (card_x(i), card_y(i));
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
        } else if lit(response) {
            Color32::WHITE
        } else {
            Color32::from_rgb(226, 213, 188)
        };
        p.ui.painter().rect_filled(*rect, 2., bg);
        if hot {
            p.ui.painter()
                .rect_filled(p.rect(x, y, 5., CARD_HEIGHT), 0., ORANGE);
        }
        if response.has_focus() {
            p.ui.painter().rect_stroke(
                rect.shrink(3. * p.scale),
                2.,
                Stroke::new(2. * p.scale, if hot { MINT } else { INK }),
                egui::StrokeKind::Inside,
            );
        }
        // The title over its subtitle, the two centred in the card.
        let (room, lines) = lines(i, hot);
        p.text_stack(room, &lines);
    }
    fonts::set(page_factor);
    if rules_open {
        house_rules_panel(p, base, hosting, m.settings);
    } else {
        p.text_in(
            (28., base + 402., 351.),
            16.,
            arena_briefing(m.settings.map),
            INK,
            true,
        );
    }
    // The LAN host shares this page. Its rooms offer free-for-all and Team
    // Frag with an optional bot fill; King of the Cake stays local.
    // The host's room choice takes a row more than the skirmish's setup.
    let (button_y, back_y) = if hosting {
        (base + 568., base + 618.)
    } else {
        (base + 550., base + 600.)
    };
    if m.page == Page::SkirmishSelect {
        combat_basics(p, screen, m.settings, None, false);
        rules_line(p, base + 426., false, m.settings);
        p.text(28., base + 482., 16., "Opponents", INK, true);
        widgets::slider_at(
            p,
            [131., base + 479., 227.],
            "Opponents",
            false,
            &mut m.settings.bots,
            1..=15,
            1.,
            |v| bots_label(v, "None"),
            &widgets::ON_PAPER,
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
        if m.settings.lan_mode == peck_session::Mode::Cake {
            m.settings.lan_mode = peck_session::Mode::FreeForAll;
        }
        rules_line(p, base + 426., true, m.settings);
        p.text(28., base + 470., 16., "Bot fill", INK, true);
        widgets::slider_at(
            p,
            [131., base + 467., 227.],
            "Bot fill",
            false,
            &mut m.settings.lan_bots,
            0..=14,
            1.,
            |v| bots_label(v, "No bots"),
            &widgets::ON_PAPER,
        );
        p.text(28., base + 503., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 498., 79., 28.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
        // The room's reach, then how many people it seats beside the bots.
        let people = 16 - m.settings.lan_bots.min(14);
        let chips_y = room_chip_y();
        for (i, (online, label, width)) in
            [(false, "LAN only", 100.), (true, "Internet room", 128.)]
                .into_iter()
                .enumerate()
        {
            if chip(
                p,
                [28. + i as f32 * 106., base + chips_y, width, 28.],
                label,
                m.settings.lan_online == online,
            ) {
                m.settings.lan_online = online;
            }
        }
        let seats = format!("Up to {people} riders");
        p.text_in((268., base + chips_y - 1., 96.), 13., &seats, INK, false);
        // Guests need this very version: say which it is.
        let version = format!("Version {}", crate::update::THIS);
        p.text_in((268., base + chips_y + 15., 96.), 12., &version, INK, false);
        p.accessible_label(
            p.rect(268., base + chips_y, 96., 28.),
            egui::Id::new("host seats"),
            &format!("{seats}. Guests need {version}, the same as yours."),
        );
    }
    let action = if hosting && m.settings.lan_online {
        "Open internet room"
    } else if hosting {
        "Open LAN room"
    } else if !m.settings.house_rules(false) {
        "Ride speed kills"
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
    // Back is a narrow chip; the house rules chip fills the row beside it.
    let back = chip_response(
        p,
        [28., back_y, 34., 34.],
        egui::Id::new("skirmish-back"),
        "‹",
        false,
    );
    accessible_button(&back, "Back");
    if back.clicked() {
        if rules_open {
            p.ui.data_mut(|data| data.insert_temp(rules_open_id, false));
        } else {
            return Some(Choice::Home);
        }
    }
    let house = m.settings.house_rules(hosting);
    let width = if house { 196. } else { 296. };
    let label = if rules_open {
        "Done"
    } else if house {
        "House rules on"
    } else {
        "House rules"
    };
    if chip(p, [68., back_y, width, 34.], label, rules_open || house) {
        p.ui.data_mut(|data| data.insert_temp(rules_open_id, !rules_open));
    }
    if house && chip(p, [270., back_y, 94., 34.], "Standard", false) {
        m.settings.standard_rules();
    }
    None
}

/// The rules a skirmish or hosted room will use, in a title and a line:
/// "Speed kills" when no house rule is on.
pub(super) fn rules_summary(settings: &Settings, hosting: bool) -> (&'static str, String) {
    let mode = if hosting {
        settings.lan_mode
    } else {
        settings.skirmish_mode
    };
    rules_summary_of(mode, settings.twists)
}

/// [`rules_summary`] for a mode and twists, wherever they come from (a
/// hosted room's lobby names them for its guests).
pub(super) fn rules_summary_of(
    mode: peck_session::Mode,
    twists: peck_session::Twists,
) -> (&'static str, String) {
    use peck_session::Mode;
    if twists.standard() && mode == Mode::FreeForAll {
        return (
            "SPEED KILLS",
            "Run to fire. The faster you ride, the harder you hit.".into(),
        );
    }
    let mut parts: Vec<&str> = Vec::new();
    match mode {
        Mode::Teams => parts.push("Team Frag"),
        Mode::Cake => parts.push("King of the Cake"),
        Mode::FreeForAll => {}
    }
    if twists.furthest_run() && mode == Mode::FreeForAll {
        parts.push("Furthest run");
    } else if twists.nobody_dies() {
        parts.push("Nobody dies");
    }
    if twists.any_saddle() {
        parts.push("Any saddle");
    }
    if twists.bunting() {
        parts.push("Bunting");
    } else if !twists.breakaway() {
        parts.push("classic, no Breakaway");
    }
    // Under kills the joust is its own switch (v58); Nobody dies always has it.
    if !twists.nobody_dies() && twists.joust() != peck_session::Twists::STANDARD.joust() {
        parts.push(if twists.joust() {
            "the joust"
        } else {
            "no joust"
        });
    }
    ("HOUSE RULES", parts.join("  ·  "))
}

/// The rules in a title and a line on the setup pages.
/// The rules' title and summary line, between the arena's line and the
/// bot rows: they hold Largest text at most, as at Huge the title's
/// capitals and the line under it stand taller than that gap.
fn rules_line(p: &mut Panel<'_>, y: f32, hosting: bool, settings: &Settings) {
    held_at_largest(|| rules_lines(p, y, hosting, settings));
}

fn rules_lines(p: &mut Panel<'_>, y: f32, hosting: bool, settings: &Settings) {
    let (title, line) = rules_summary(settings, hosting);
    let house = settings.house_rules(hosting);
    p.text(
        28.,
        y - 2.,
        24.,
        title,
        if house {
            ORANGE
        } else {
            Color32::from_rgb(164, 56, 34)
        },
        true,
    );
    // One line where it fits (a larger menu text size gives back its
    // growth first); a long house-rules list wraps as before.
    let one = p.line_galley(28., 13., &line, INK, false, Some(330. * p.scale));
    let painter = p.ui.painter();
    let galley = if one.size().x <= 330. * p.scale {
        one
    } else {
        fit_layout(
            &painter,
            line.clone(),
            fonts::proportional(13. * p.scale),
            INK,
            330. * p.scale,
        )
    };
    painter.galley(p.xy(28., y + 26.), galley, INK);
    p.accessible_label(
        p.rect(28., y, 336., 40.),
        egui::Id::new(("rules line", hosting)),
        &format!("Rules: {}. {line}", title.to_lowercase()),
    );
}

/// House rules: the experiments, off by default. The match mode and the
/// twists, with a way back to the standard rules.
fn house_rules_panel(p: &mut Panel<'_>, base: f32, hosting: bool, settings: &mut Settings) {
    use peck_session::Mode;
    p.ui.painter().rect_filled(
        p.rect(27., base + 146., 336., 262.),
        2.,
        Color32::from_rgb(226, 213, 188),
    );
    p.text(40., base + 152., 26., "HOUSE RULES", INK, true);
    p.text(
        41.,
        base + 184.,
        13.,
        "Experiments, off by default. Speed kills is the standard.",
        INK,
        false,
    );
    if hosting {
        for (i, (mode, label)) in [
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
        ]
        .into_iter()
        .enumerate()
        {
            if chip(
                p,
                [40. + i as f32 * 158., base + 212., 152., 30.],
                label,
                settings.lan_mode == mode,
            ) {
                settings.lan_mode = mode;
            }
        }
        p.text(
            41.,
            base + 248.,
            13.,
            "King of the Cake is local only.",
            INK,
            false,
        );
    } else {
        // The selector spans the panel from x 28; inset its card a little.
        mode_selector(p, base + 212., settings);
    }
    // The Twists label and the Joust chip share a row, centred on one line,
    // the chip squared over the twist row's third column (Breakaway).
    let row = [40., base + 302., 312., 34.];
    let [joust_x, joust_w] = twist_columns(row)[2];
    p.text_mid(41., base + 286., 15., "Twists", INK, true);
    // The joust under kills (v58): on in the standard, a house rule off.
    // Nobody dies always has it, so the chip shows on and stands still.
    let jousting = settings.twists.joust() || settings.twists.nobody_dies();
    if chip(p, [joust_x, base + 274., joust_w, 24.], "Joust", jousting)
        && !settings.twists.nobody_dies()
    {
        settings.twists = settings
            .twists
            .with(peck_session::Twists::JOUST, !settings.twists.joust());
    }
    twist_switch(p, row, hosting, settings);
    let twists = settings.twists;
    let note = if twists.bunting() {
        "Bunting needs Nobody dies and stands in for Breakaway."
    } else if !twists.breakaway() {
        "Breakaway off: the classic rules, no run-to-fire."
    } else if twists.nobody_dies() {
        "Nobody dies: knock-offs score and riders run back."
    } else if !twists.joust() {
        "Joust off: the beak only pecks."
    } else {
        "Each chip steps through its choices."
    };
    p.text(41., base + 344., 13., note, INK, false);
    if p.button(
        40.,
        base + 362.,
        312.,
        "Back to standard  ·  Speed kills",
        false,
    ) {
        settings.standard_rules();
    }
}

/// The twist row's three chips, as (left, width), 6 apart.
fn twist_columns([x, _, width, _]: [f32; 4]) -> [[f32; 2]; 3] {
    let first = (width - 12.) * 0.35;
    let second = (width - 12.) * 0.31;
    let third = width - 12. - first - second;
    [
        [x, first],
        [x + first + 6., second],
        [x + first + second + 12., third],
    ]
}

/// The twists in the house rules panel, shared by the skirmish and host
/// pages. The first chip picks the scoring: kills, Nobody dies (knock-offs),
/// or Furthest run (metres, free-for-all only). Any saddle and Bunting need
/// Nobody dies and so turn it on.
fn twist_switch(p: &mut Panel<'_>, bounds: [f32; 4], hosting: bool, settings: &mut Settings) {
    use peck_session::Twists;
    let [x, y, _, height] = bounds;
    let [[_, first], [_, second], [_, third]] = twist_columns(bounds);
    // Furthest run scores a free-for-all only.
    let mode = if hosting {
        settings.lan_mode
    } else {
        settings.skirmish_mode
    };
    let ffa = mode == peck_session::Mode::FreeForAll;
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
            // From v57 Breakaway stands on its own: only the twists that
            // need Nobody dies go with it. Bunting gives way to Breakaway.
            let bunting = settings.twists.bunting();
            settings
                .twists
                .with(
                    Twists::NOBODY_DIES
                        | Twists::ANY_SADDLE
                        | Twists::FURTHEST_RUN
                        | Twists::BUNTING,
                    false,
                )
                .with(Twists::BREAKAWAY, bunting || settings.twists.breakaway())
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
    // The third chip: Breakaway (the standard), Bunting, then off (the
    // classic rules), then Breakaway again. Bunting needs Nobody dies, and
    // both use Use (F), so only one is on at a time.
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
                .with(Twists::NOBODY_DIES | Twists::BUNTING, true)
        } else if bunting {
            settings.twists.with(Twists::BUNTING, false)
        } else {
            settings
                .twists
                .with(Twists::BUNTING, false)
                .with(Twists::BREAKAWAY, true)
        };
    }
}

/// A room's next match in one line: "Speed kills  ·  3 Club bots", or the
/// house rules in place of speed kills, and the host's rotation if on.
pub(super) fn room_rules_label(
    mode: peck_session::Mode,
    twists: peck_session::Twists,
    bots: u8,
    difficulty: u8,
    rotation: crate::rotation::Rotation,
) -> String {
    use crate::rotation::Rotation;
    let (title, line) = rules_summary_of(mode, twists);
    let rules = if title == "SPEED KILLS" {
        "Speed kills".to_owned()
    } else {
        line
    };
    let bots = match bots {
        0 => "no bots".to_owned(),
        n => format!(
            "{n} {} bot{}",
            ["Rookie", "Club", "Pro"][usize::from(difficulty.min(2))],
            if n == 1 { "" } else { "s" }
        ),
    };
    let mut parts = vec![rules, bots];
    match rotation {
        Rotation::Off => {}
        Rotation::Cycle => parts.push("arenas cycle".into()),
        Rotation::Random => parts.push("random arena".into()),
    }
    parts.join("  ·  ")
}

/// A hosted room's lobby before the countdown: the next match's arena as
/// a row of chips, at `y` across `width`.
pub(super) fn lobby_arena(p: &mut Panel<'_>, y: f32, width: f32, settings: &mut Settings) {
    use peck_session::ArenaId;
    let scale = p.scale;
    let rect = p.rect(40., y, width, 30.);
    let mut row = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    // Keep the row inside the 297-unit lobby column, with full spoken names.
    let arenas = ArenaId::ALL.map(|arena| (arena, short_name(arena)));
    held_at_largest(|| {
        widgets::choices(
            &mut row,
            scale,
            None,
            &mut settings.map,
            &arenas,
            |label| {
                let (arena, _) = arenas.iter().find(|(_, text)| *text == label).unwrap();
                format!("Next arena, {}", arena.title())
            },
            &widgets::ON_INK,
        );
    });
}

/// A hosted room's house rules, in its lobby: the mode, the twists, the
/// bot fill and the rotation, in a scrolling column at (40, `y`).
pub(super) fn lobby_rules_panel(
    p: &mut Panel<'_>,
    y: f32,
    width: f32,
    height: f32,
    settings: &mut Settings,
) {
    use crate::rotation::Rotation;
    use peck_session::Mode;
    use widgets::{ON_INK, button, choices, paragraph, slider};
    let scale = p.scale;
    let look = &ON_INK;
    let rect = p.rect(40., y, width, height);
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.spacing_mut().item_spacing = vec2(9., 9.) * scale;
    egui::ScrollArea::vertical()
        .id_salt("lobby house rules")
        .max_height(rect.height())
        .show(&mut body, |u| {
            paragraph(u, scale, "After each match", MINT);
            choices(
                u,
                scale,
                None,
                &mut settings.room_rotation,
                &Rotation::CHOICES,
                |label| format!("Arena rotation, {label}"),
                look,
            );
            paragraph(u, scale, "Mode", MINT);
            choices(
                u,
                scale,
                None,
                &mut settings.lan_mode,
                &[
                    (Mode::FreeForAll, "Free-for-all"),
                    (Mode::Teams, "Team Frag"),
                ],
                |label| format!("Room mode, {label}"),
                look,
            );
            slider(
                u,
                scale,
                "Bot fill",
                true,
                &mut settings.lan_bots,
                0..=14,
                1.,
                |v| bots_label(v, "No bots"),
                look,
            );
            choices(
                u,
                scale,
                Some(("Bot skill", 72.)),
                &mut settings.difficulty,
                &[(0, "Rookie"), (1, "Club"), (2, "Pro")],
                |label| format!("Bot skill, {label}"),
                look,
            );
            paragraph(u, scale, "Twists", MINT);
            options::twist_toggles(u, scale, settings);
            if button(
                u,
                scale,
                "Back to standard  ·  Speed kills",
                settings.house_rules(true),
            ) {
                settings.twists = peck_session::Twists::STANDARD;
                settings.lan_mode = Mode::FreeForAll;
            }
        });
}

/// Where the host page's LAN / Internet chips sit, below the page's base.
#[cfg(not(test))]
fn room_chip_y() -> f32 {
    532.
}
#[cfg(test)]
fn room_chip_y() -> f32 {
    TEST_ROOM_CHIP_Y.with(std::cell::Cell::get).unwrap_or(532.)
}
#[cfg(test)]
thread_local! {
    /// A test's own place for the room chips, to break the layout on purpose.
    pub(super) static TEST_ROOM_CHIP_Y: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// An arena's name in a word or two, for a row of chips.
pub(super) fn short_name(arena: peck_session::ArenaId) -> &'static str {
    match arena {
        peck_session::ArenaId::Coop => "Coop",
        peck_session::ArenaId::RedGorge => "Gorge",
        peck_session::ArenaId::CoopXl => "Coop XL",
        peck_session::ArenaId::Clover => "Clover",
        peck_session::ArenaId::Serpent => "Serpent",
        peck_session::ArenaId::Quarry => "Quarry",
        peck_session::ArenaId::Polder => "Polder",
        peck_session::ArenaId::Cinder => "Cinder",
        peck_session::ArenaId::CoopOval => "Coop",
        peck_session::ArenaId::Glacier => "Glacier",
        peck_session::ArenaId::Flyover => "Flyover",
        peck_session::ArenaId::Mesa => "Mesa",
        _ => arena.title(),
    }
}

/// The line under an arena's name on its card.
fn subtitle(map: peck_session::ArenaId) -> &'static str {
    use peck_session::ArenaId;
    match map {
        ArenaId::Coop => "Banked stadium",
        ArenaId::RedGorge => "Canyon riverbed",
        ArenaId::Thornwatch => "Savannah relay",
        ArenaId::CoopXl => "Wider and longer",
        ArenaId::Clover => "Four banked loops",
        ArenaId::Serpent => "Salt flat ribbon",
        ArenaId::Quarry => "Terraces, boulders",
        ArenaId::Polder => "Dike circuit and mill",
        ArenaId::Cinder => "Spiral road, geyser",
        ArenaId::CoopOval => "Wall ride, tin roof",
        ArenaId::Glacier => "Quarter pipes, ice",
        ArenaId::Flyover => "Bridge gap, oil",
        ArenaId::Mesa => "Thermals, gliding",
        _ => "",
    }
}
