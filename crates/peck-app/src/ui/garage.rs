use super::*;

/// The pad keyboard for the rider search.
const SEARCH_KEYS: pad_keyboard::Field = pad_keyboard::Field {
    limit: 32,
    ..pad_keyboard::Field::link("FIND A RIDER")
};
/// The pad keyboard for the plumage and tack hex colours: six digits and
/// letters, the "#" optional.
const HEX_KEYS: [pad_keyboard::Field; 2] = [
    pad_keyboard::Field {
        limit: 7,
        ..pad_keyboard::Field::link("PLUMAGE HEX")
    },
    pad_keyboard::Field {
        limit: 7,
        ..pad_keyboard::Field::link("TACK HEX")
    },
];

fn hex_colour([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

pub(super) fn garage_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    m: Menu<'_>,
) -> Option<Choice> {
    use crate::garage::{BREEDS, COATS, COUNCIL, TACK};
    use peck_session::Appearance;
    let earned = m.settings.rewards_earned();
    let mut gear = Appearance::unpack(m.settings.livery);
    let state_id = egui::Id::new("garage-shelf");
    let mut shelf =
        p.ui.data_mut(|data| data.get_temp::<GarageShelf>(state_id))
            .unwrap_or_else(|| GarageShelf {
                page: gear.rider / 8,
                hex: [gear.coat_rgb, gear.trim_rgb].map(|c| c.map_or(String::new(), hex_colour)),
                ..Default::default()
            });
    let left = p.rect(0., 0., 454., screen.height() / p.scale);
    p.ui.painter().rect_filled(left, 0., PAPER);
    p.ui.painter()
        .rect_filled(p.rect(450., 0., 4., left.height() / p.scale), 0., ORANGE);
    p.text(
        28.,
        base + 4.,
        14.,
        "SALT FLATS    /    ENTRIES",
        INK,
        false,
    );
    p.text(25., base + 20., 52., "THE PADDOCK", INK, true);
    for (x, w, label, mount, kit) in [
        (28., 144., "Council riders", false, false),
        (178., 122., "My ostrich", true, false),
        (306., 119., "Race kit", true, true),
    ] {
        if chip(
            p,
            [x, base + 92., w, 33.],
            label,
            !shelf.saved
                && !shelf.rewards
                && !shelf.progress
                && shelf.mount == mount
                && shelf.kit == kit,
        ) {
            shelf.saved = false;
            shelf.rewards = false;
            shelf.progress = false;
            shelf.mount = mount;
            shelf.kit = kit;
            m.settings.inspection = if kit {
                Inspection::Bird
            } else {
                Inspection::Full
            };
        }
    }
    if shelf.progress {
        progress::garage_tab(p, base, m.settings);
    } else if shelf.saved {
        p.text(28., base + 145., 22., "Saved looks", INK, true);
        // A slot's buttons keep a line height under its name.
        let chips = 30. + p.line_grow(19., true);
        for (index, slot) in m.settings.saved_looks.iter_mut().enumerate() {
            let y = base + 187. + index as f32 * 97.;
            let slot_number = index + 1;
            let id = egui::Id::new(("saved look", index));
            let name = slot.map_or_else(
                || "Empty".into(),
                |code| {
                    let a = Appearance::unpack(code);
                    format!("{}  /  {}", COUNCIL[a.rider].name, BREEDS[a.breed])
                },
            );
            p.text_in(
                (28., y, 397.),
                19.,
                &format!("{slot_number}   {name}"),
                INK,
                true,
            );
            p.accessible_label(
                p.rect(28., y, 397., 25.),
                id,
                &format!("Saved look {slot_number}, {name}"),
            );
            if let Some(code) = *slot {
                let wear = chip_response(
                    p,
                    [28., y + chips, 124., 33.],
                    id.with("wear"),
                    "Wear look",
                    gear.pack() == code,
                );
                accessible_button(&wear, &format!("Wear look in slot {slot_number}"));
                if wear.clicked() {
                    gear = Appearance::unpack(code);
                    shelf.search.clear();
                    shelf.page = gear.rider / 8;
                    shelf.hex =
                        [gear.coat_rgb, gear.trim_rgb].map(|c| c.map_or(String::new(), hex_colour));
                }
                if gear.pack() != code {
                    let replace = chip_response(
                        p,
                        [162., y + chips, 144., 33.],
                        id.with("replace"),
                        "Replace look",
                        false,
                    );
                    accessible_button(&replace, &format!("Replace look in slot {slot_number}"));
                    if replace.clicked() {
                        *slot = Some(gear.pack());
                    }
                }
            } else {
                let store = chip_response(
                    p,
                    [28., y + chips, 167., 33.],
                    id.with("store"),
                    "Store current look",
                    false,
                );
                accessible_button(&store, &format!("Store current look in slot {slot_number}"));
                if store.clicked() {
                    *slot = Some(gear.pack());
                }
            }
        }
    } else if shelf.rewards {
        p.text(28., base + 141., 22., "Cup rewards", INK, true);
        let wearing = (gear.coat_rgb, gear.trim_rgb);
        // Each row: the colourway's name, and a line below it the Cup and
        // tier that earn it. The list scrolls when a larger text size makes
        // it taller than its room.
        let top = base + 176. + p.line_grow(22., true);
        let under = p.line_below((16., true), (11., false));
        let pitch = (under + p.line_h(11., false)).max(33.);
        let rows = crate::cup::REWARDS.len() as f32;
        let room = base + 482. - top;
        let mut wear = None;
        let reveal = shelf.reveal;
        scrolled(
            p,
            "garage rewards",
            (28., top, 397., room),
            rows * pitch,
            |p| {
                for (i, reward) in crate::cup::REWARDS.iter().enumerate() {
                    let y = top + i as f32 * pitch;
                    let held = earned >> i & 1 == 1;
                    let (plumage, tack) = if held {
                        (reward.plumage, reward.tack)
                    } else {
                        ([185, 176, 154], [160, 152, 132])
                    };
                    let [r, g, b] = plumage;
                    let [tr, tg, tb] = tack;
                    p.ui.painter().rect_filled(
                        p.rect(28., y + 2., 20., 26.),
                        1.,
                        Color32::from_rgb(r, g, b),
                    );
                    p.ui.painter().rect_filled(
                        p.rect(48., y + 2., 10., 26.),
                        1.,
                        Color32::from_rgb(tr, tg, tb),
                    );
                    p.text_in(
                        (68., y, 207.),
                        16.,
                        reward.name,
                        if held { INK } else { Color32::from_gray(110) },
                        true,
                    );
                    let unlock = format!(
                        "{} · {}",
                        crate::cup::def(i / 3).name,
                        crate::cup::TIERS[i % 3]
                    );
                    p.text_in((68., y + under, 255.), 11., &unlock, INK, false);
                    let label = crate::cup::reward_label(i);
                    if reveal >> i & 1 == 1 {
                        p.ui.painter()
                            .rect_filled(p.rect(283., y + 6., 36., 15.), 7., ORANGE);
                        p.text_mid_in((290., y + 13.5, Some(24.)), 11., "NEW", INK, true);
                    }
                    if held {
                        let on = wearing == (Some(reward.plumage), Some(reward.tack));
                        let id = egui::Id::new(("reward wear", i));
                        let button = chip_response(
                            p,
                            [327., y, 98., 29.],
                            id,
                            if on { "Wearing" } else { "Wear" },
                            on,
                        );
                        accessible_button(
                            &button,
                            &format!("Wear {} colourway, {label}", reward.name),
                        );
                        if button.clicked() {
                            wear = Some(reward);
                        }
                    } else {
                        p.text(327., y + 5., 13., "Locked", Color32::from_gray(110), true);
                        p.accessible_label(
                            p.rect(28., y, 397., 30.),
                            egui::Id::new(("reward locked", i)),
                            &format!(
                                "{}, locked. Earn {} in the {}.",
                                reward.name,
                                crate::cup::TIERS[i % 3],
                                crate::cup::def(i / 3).name
                            ),
                        );
                    }
                }
            },
        );
        if let Some(reward) = wear {
            gear.coat_rgb = Some(reward.plumage);
            gear.trim_rgb = Some(reward.tack);
            shelf.hex = [reward.plumage, reward.tack]
                .map(hex_colour)
                .map(Into::into);
        }
    } else if !shelf.mount {
        let search = p.rect(28., base + 140., 397., 31.);
        let edit = egui::TextEdit::singleline(&mut shelf.search)
            .hint_text("Find a rider…")
            .font(egui::TextStyle::Body)
            .margin(egui::Margin::symmetric(9, 5));
        let search_field = p.ui.put(search, edit);
        let typed = shelf.search.clone();
        pad_keyboard::attach(p, &search_field, &mut shelf.search, SEARCH_KEYS);
        if search_field.changed() || shelf.search != typed {
            shelf.page = 0;
        }
        accessible_name(search_field, "Find a council rider");
        let search = shelf.search.trim().to_lowercase();
        let matches: Vec<_> = COUNCIL
            .iter()
            .enumerate()
            .filter(|(_, c)| c.name.to_lowercase().contains(&search))
            .collect();
        let pages = matches.len().div_ceil(8).max(1);
        shelf.page = shelf.page.min(pages - 1);
        if matches.is_empty() {
            p.text(
                28.,
                base + 215.,
                21.,
                "No riders match your search.",
                INK,
                false,
            );
        }
        for (slot, (idx, member)) in matches.iter().skip(shelf.page * 8).take(8).enumerate() {
            let x = 28. + (slot % 4) as f32 * 101.;
            let y = base + 185. + (slot / 4) as f32 * 126.;
            let tile = p.rect(x, y, 94., 116.);
            let res =
                p.ui.interact(tile, egui::Id::new(("rider", idx)), egui::Sense::click())
                    .on_hover_text(&member.name);
            if res.clicked() {
                gear.rider = *idx;
            }
            let selected = gear.rider == *idx;
            res.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    res.enabled(),
                    selected,
                    &member.name,
                )
            });
            p.ui.painter()
                .rect_filled(tile, 1., if selected { ORANGE } else { INK });
            let u = (*idx % 8) as f32 / 8.;
            let v = (*idx / 8) as f32 / 4.;
            p.ui.painter().image(
                m.portraits,
                p.rect(x + 2., y + 2., 90., 88.),
                Rect::from_min_max(pos2(u, v), pos2(u + 0.125, v + 0.25)),
                Color32::WHITE,
            );
            p.text(
                x + 4.,
                y + 92.,
                // A fixed tile under fixed art: its name keeps the standard
                // size whatever the menu text size.
                (if member.name.len() > 8 { 15. } else { 18. }) / super::fonts::factor(),
                &member.name,
                if selected { INK } else { PAPER },
                true,
            );
            if selected || res.hovered() || res.has_focus() {
                p.ui.painter().rect_stroke(
                    tile,
                    1.,
                    Stroke::new(2. * p.scale, if selected { ORANGE } else { MINT }),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if chip(p, [28., base + 441., 80., 31.], "Prev", false) {
            shelf.page = (shelf.page + pages - 1) % pages;
        }
        p.text(
            132.,
            base + 446.,
            16.,
            &format!(
                "{} of {}   ·   {} riders",
                shelf.page + 1,
                pages,
                matches.len()
            ),
            INK,
            false,
        );
        if chip(p, [345., base + 441., 80., 31.], "Next", false) {
            shelf.page = (shelf.page + 1) % pages;
        }
        if let Some(credit) = option_env!("PECK_COUNCIL_CREDIT") {
            p.text_in((28., base + 475., 397.), 12., credit, INK, false);
        }
    } else if shelf.kit {
        for (j, (label, choices, selected)) in [
            (
                "HEADWEAR",
                ["Bare head", "Racing cap", "Ridge helmet"],
                &mut gear.headwear,
            ),
            (
                "EYEWEAR",
                ["Bare eyes", "Amber goggles", "Smoke visor"],
                &mut gear.eyewear,
            ),
            (
                "NECKWEAR",
                ["Bare neck", "Rally scarf", "Check kerchief"],
                &mut gear.neckwear,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = base + 147. + j as f32 * 96.;
            p.text(28., y, 15., label, INK, false);
            // The choices keep a line height under their heading.
            let chips = y + 29. + p.line_grow(15., false);
            for (i, name) in choices.iter().enumerate() {
                if chip(
                    p,
                    [28. + 134. * i as f32, chips, 128., 36.],
                    name,
                    *selected == i,
                ) {
                    *selected = i;
                }
            }
        }
        if chip(p, [28., base + 441., 161., 31.], "Remove all kit", false) {
            gear.headwear = 0;
            gear.eyewear = 0;
            gear.neckwear = 0;
        }
    } else {
        p.text(28., base + 148., 15., "BIRD", INK, false);
        for (idx, name) in BREEDS.iter().enumerate() {
            if chip(
                p,
                [28. + idx as f32 * 134., base + 176., 128., 34.],
                name,
                gear.breed == idx,
            ) {
                gear.breed = idx;
            }
        }
        for (idx, (y, title, items, which, custom)) in [
            (
                base + 240.,
                "PLUMAGE",
                &COATS[..],
                &mut gear.coat,
                &mut gear.coat_rgb,
            ),
            (
                base + 336.,
                "TACK",
                &TACK[..],
                &mut gear.trim,
                &mut gear.trim_rgb,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            p.text(28., y, 15., title, INK, false);
            // The colour's name follows its heading, short of the hex field;
            // the swatches keep a line height under it.
            let named = 28. + p.line_galley(28., 15., title, INK, false, None).size().x / p.scale;
            let name_x = (named + 14.).max(107.);
            let below = p.line_grow(19., true);
            let paint_name = if let Some(rgb) = *custom {
                crate::cup::REWARDS
                    .iter()
                    .enumerate()
                    .find(|(i, r)| earned >> i & 1 == 1 && [r.plumage, r.tack][idx] == rgb)
                    .map_or("Custom", |(_, r)| r.name)
            } else {
                items[*which].0
            };
            p.fit_text(
                name_x,
                y - 3.,
                19.,
                (paint_name, ""),
                INK,
                true,
                238. - name_x,
            );
            let swatch = |i: usize| {
                if idx == 0 && i == 0 {
                    crate::garage::BREED_COATS[gear.breed]
                } else {
                    items[i].1
                }
            };
            let mut colour = custom.unwrap_or_else(|| swatch(*which));
            let hex = &mut shelf.hex[idx];
            let entry = egui::TextEdit::singleline(hex)
                .char_limit(7)
                .hint_text("#RRGGBB");
            let hex_field = p.ui.put(p.rect(246., y - 5., 113., 27.), entry);
            let typed = hex.clone();
            pad_keyboard::attach(p, &hex_field, hex, HEX_KEYS[idx]);
            if hex_field.changed() || *hex != typed {
                let text = hex.strip_prefix('#').unwrap_or(hex);
                if text.len() == 6
                    && let Ok(rgb) = u32::from_str_radix(text, 16)
                {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    colour = [r, g, b];
                    *custom = Some(colour);
                    *which = 0;
                }
            }
            let colour_name = if idx == 0 { "Plumage" } else { "Tack" };
            accessible_name(hex_field, &format!("{colour_name} hex colour"));
            let rect = p.rect(367., y - 5., 58., 27.);
            p.ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("paint", idx))
                    .max_rect(rect),
                |ui| {
                    ui.spacing_mut().interact_size = rect.size();
                    let picker = ui
                        .color_edit_button_srgb(&mut colour)
                        .on_hover_text("Mix a custom colour");
                    if picker.changed() {
                        *hex = hex_colour(colour);
                        *custom = Some(colour);
                        *which = 0;
                    }
                    accessible_name(picker, &format!("{colour_name} colour picker"));
                },
            );
            let digits = hex.strip_prefix('#').unwrap_or(hex);
            if !hex.is_empty()
                && (digits.len() != 6 || !digits.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                let hint = "Use six hex digits, e.g. #398E98. Previous paint is on the bird.";
                p.text(28., y + 71. + below, 13., hint, INK, false);
                p.announce(
                    p.rect(28., y + 71. + below, 397., 20.),
                    egui::Id::new(("colour entry warning", idx)),
                    &format!("{colour_name}. {hint}"),
                );
            }
            for (i, (label, _)) in items.iter().enumerate() {
                let c = swatch(i);
                let rect = p.rect(28. + i as f32 * 57., y + 29. + below, 48., 39.);
                let response =
                    p.ui.interact(
                        rect,
                        egui::Id::new(("swatch", title, i)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(*label);
                accessible_button(&response, &format!("{title}, {label}"));
                if response.clicked() {
                    *which = i;
                    *custom = None;
                    hex.clear();
                }
                p.ui.painter()
                    .rect_filled(rect, 2., Color32::from_rgb(c[0], c[1], c[2]));
                if (custom.is_none() && *which == i) || response.hovered() || response.has_focus() {
                    p.ui.painter().rect_stroke(
                        rect.expand(2. * p.scale),
                        3.,
                        Stroke::new(2. * p.scale, INK),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
        if chip(p, [28., base + 441., 161., 31.], "Breed defaults", false) {
            gear.coat = 0;
            gear.trim = 0;
            gear.trim_rgb = None;
            gear.coat_rgb = None;
            shelf.hex = Default::default();
        }
    }
    p.ui.painter().line_segment(
        [p.xy(28., base + 488.), p.xy(425., base + 488.)],
        Stroke::new(p.scale, INK),
    );
    // The rider's name and role, short of the Saved looks and Rewards
    // buttons (and the Rewards badge left of them), the role a line height
    // under the name.
    let unseen = m.settings.rewards_unseen();
    let badge = unseen != 0 || shelf.reveal != 0;
    p.fit_text(
        28.,
        base + 499.,
        28.,
        (&COUNCIL[gear.rider].name, ""),
        INK,
        true,
        266.,
    );
    p.fit_text(
        28.,
        base + 499. + p.line_below((28., true), (17., false)).max(40.),
        17.,
        (
            &format!(
                "{}    /    {}",
                COUNCIL[gear.rider].role, BREEDS[gear.breed]
            ),
            "",
        ),
        INK,
        false,
        if badge { 222. } else { 266. },
    );
    if chip(
        p,
        [302., base + 503., 123., 33.],
        "Saved looks",
        shelf.saved,
    ) {
        shelf.saved = !shelf.saved;
        shelf.rewards = false;
        shelf.progress = false;
        m.settings.inspection = Inspection::Full;
    }
    let reward_chip = chip(
        p,
        [302., base + 541., 123., 33.],
        "Rewards",
        shelf.rewards && !shelf.saved,
    );
    if badge {
        // Beside the Rewards button, at its middle.
        let badge = p.rect(256., base + 550., 40., 15.);
        p.ui.painter().rect_filled(badge, 7., ORANGE);
        p.text_mid_in((263., base + 557.5, Some(30.)), 11., "NEW", INK, true);
    }
    if reward_chip {
        shelf.rewards = !shelf.rewards || shelf.saved;
        shelf.saved = false;
        shelf.progress = false;
        if shelf.rewards {
            shelf.mount = true;
            shelf.kit = false;
            // Flag what has not been seen, then count it as seen.
            shelf.reveal = unseen;
            m.settings.ladder.seen |= earned;
            m.settings.inspection = Inspection::Bird;
        } else {
            shelf.reveal = 0;
        }
    }
    if chip(p, [302., base + 30., 123., 33.], "Progress", shelf.progress) {
        shelf.progress = !shelf.progress;
        shelf.saved = false;
        shelf.rewards = false;
        shelf.reveal = 0;
        if shelf.progress {
            shelf.mount = false;
            shelf.kit = false;
            m.settings.inspection = Inspection::Full;
        }
    }
    m.settings.livery = gear.pack();
    let preview = Rect::from_min_max(p.xy(455., 0.), pos2(screen.max.x, p.xy(0., base + 577.).y));
    let turn =
        p.ui.interact(preview, egui::Id::new("turntable"), egui::Sense::drag());
    if turn.dragged() {
        m.settings.inspection_angle += turn.drag_motion().x * 0.009 / p.scale;
    }
    let detail = if shelf.mount && !shelf.saved {
        Inspection::Bird
    } else {
        Inspection::Rider
    };
    let label = match m.settings.inspection {
        Inspection::Full if detail == Inspection::Bird => "Bird close-up",
        Inspection::Full => "Rider close-up",
        _ => "Full mount",
    };
    if chip(p, [474., base + 578., 146., 38.], label, true) {
        m.settings.inspection = if m.settings.inspection == Inspection::Full {
            detail
        } else {
            Inspection::Full
        };
    }
    let gait = ["Pose: standing", "Pose: jogging", "Pose: sprinting"]
        [usize::from(m.settings.stride_preview.min(2))];
    if chip(p, [628., base + 578., 159., 38.], gait, true) {
        m.settings.stride_preview = (m.settings.stride_preview + 1) % 3;
    }
    if screen.width() / p.scale > 910. {
        let plaque = p.rect(795., base + 578., 125., 38.);
        p.ui.painter().rect_filled(plaque, 2., INK);
        p.text_in(
            (804., base + 586., 107.),
            14.,
            "Drag to rotate",
            PAPER,
            false,
        );
    }
    p.ui.data_mut(|data| data.insert_temp(state_id, shelf));
    p.button(28., base + 578., 397., "Save and return", true)
        .then_some(Choice::Back)
}
