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
        rewards_tab(p, base, m.settings, &mut shelf, &mut gear, earned);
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
            // In the strip under the portrait, centred by its glyph box.
            p.text_level(
                (x + 4., y + 103., None, Some(26.)),
                // A fixed tile under fixed art: its name keeps the standard
                // size whatever the menu text size.
                (if member.name.len() > 8 { 15. } else { 18. }) / super::fonts::factor(),
                &member.name,
                if selected { INK } else { PAPER },
                true,
            );
            if selected || lit(&res) {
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
            // In the 16-unit row between Prev/Next and the rule under
            // them, centred by its glyph box: a larger text size gives back
            // its growth to fit the width and the row, so it never touches
            // the rule.
            p.text_level(
                (28., base + 480., Some(397.), Some(16.)),
                12.,
                credit,
                INK,
                false,
            );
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
        let handling = match gear.breed {
            1 => "More grip in turns, slower acceleration",
            2 => "Faster acceleration, less grip in turns",
            _ => "Balanced acceleration and grip",
        };
        p.fit_text(28., base + 216., 14., (handling, ""), INK, false, 396.);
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
                worn_colourway_name(idx, rgb, earned, m.settings.progress.level())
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
                if (custom.is_none() && *which == i) || lit(&response) {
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
            // A reward paints plumage and tack: the whole mount shows them.
            m.settings.inspection = Inspection::Full;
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
    if !shelf.rewards {
        m.settings.end_preview();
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
    if m.settings.try_on.is_some() {
        try_on_card(p, screen, base, m.settings);
    }
    p.ui.data_mut(|data| data.insert_temp(state_id, shelf));
    let save = p.button(28., base + 578., 397., "Save and return", true);
    if save {
        m.settings.end_preview();
    }
    save.then_some(Choice::Back)
}

/// The name of a colourway worn as custom RGB: a Cup reward the rider holds
/// or a level colourway open at `level`, else "Custom". `idx` 0 is the
/// plumage, 1 the tack.
fn worn_colourway_name(idx: usize, rgb: [u8; 3], earned: u16, level: u8) -> &'static str {
    use crate::level_rewards::{COLOURWAYS, Kind, open};
    let held = |r: &crate::cup::Reward| [r.plumage, r.tack][idx] == rgb;
    crate::cup::REWARDS
        .iter()
        .enumerate()
        .find(|(i, r)| earned >> i & 1 == 1 && held(r))
        .or_else(|| {
            COLOURWAYS
                .iter()
                .enumerate()
                .find(|(i, r)| open(Kind::Colourway, *i, level) && held(r))
        })
        .map_or("Custom", |(_, r)| r.name)
}

/// The Rewards tab's shelves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RewardShelf {
    /// The Cup medals' colourways.
    #[default]
    Cup,
    /// The colourways the levels pay.
    Level,
    /// Rider plates.
    Plates,
    /// Garage stage lights.
    Lights,
}

impl RewardShelf {
    const ALL: [Self; 4] = [Self::Cup, Self::Level, Self::Plates, Self::Lights];
    fn chip(self) -> &'static str {
        match self {
            Self::Cup => "Cup",
            Self::Level => "Level",
            Self::Plates => "Plates",
            Self::Lights => "Lights",
        }
    }
    fn spoken(self) -> &'static str {
        match self {
            Self::Cup => "Cup colourways",
            Self::Level => "Level colourways",
            Self::Plates => "Rider plates",
            Self::Lights => "Stage lights",
        }
    }
}

/// What a reward's swatch shows.
#[derive(Clone, Copy)]
enum Swatch {
    Colours([u8; 3], [u8; 3]),
    Plate(Option<usize>),
    Light(&'static crate::level_rewards::Light),
}

/// What wearing or using an open reward does.
#[derive(Clone, Copy)]
enum Use {
    Colours([u8; 3], [u8; 3]),
    Plate(Option<usize>),
    Light(Option<usize>),
}

/// One reward on a Rewards shelf.
struct Row {
    name: &'static str,
    /// Under the name: where it comes from, or its level.
    sub: String,
    /// The same, as a screen reader says it.
    heard: String,
    open: bool,
    /// Worn or in use.
    on: bool,
    swatch: Swatch,
    /// Open: what Wear or Use does.
    put_on: Use,
    /// Locked: how it is tried on.
    try_on: Option<crate::level_rewards::TryOn>,
    /// Locked: how to earn it.
    earn: String,
    /// Flagged NEW on this visit.
    fresh: bool,
}

fn rows(
    shelf: RewardShelf,
    settings: &Settings,
    gear: &peck_session::Appearance,
    earned: u16,
    reveal: u16,
) -> Vec<Row> {
    use crate::level_rewards::{COLOURWAYS, DAYLIGHT, Kind, LIGHTS, PLATES, TryOn, level_of};
    let level = settings.progress.level();
    let wearing = (gear.coat_rgb, gear.trim_rgb);
    let reach = |kind, i| {
        let at = level_of(kind, i);
        (at, level >= at, format!("Reach level {at} to keep it"))
    };
    match shelf {
        RewardShelf::Cup => crate::cup::REWARDS
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let cup = crate::cup::def(i / 3).name;
                let tier = crate::cup::TIERS[i % 3];
                Row {
                    name: r.name,
                    sub: format!("{cup} · {tier}"),
                    heard: crate::cup::reward_label(i),
                    open: earned >> i & 1 == 1,
                    on: wearing == (Some(r.plumage), Some(r.tack)),
                    swatch: Swatch::Colours(r.plumage, r.tack),
                    put_on: Use::Colours(r.plumage, r.tack),
                    try_on: Some(TryOn::Cup(i)),
                    earn: format!("Earn {tier} in the {cup} to keep it"),
                    fresh: reveal >> i & 1 == 1,
                }
            })
            .collect(),
        RewardShelf::Level => COLOURWAYS
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let (at, open, earn) = reach(Kind::Colourway, i);
                Row {
                    name: r.name,
                    sub: level_note(at, open),
                    heard: level_note(at, open),
                    open,
                    on: wearing == (Some(r.plumage), Some(r.tack)),
                    swatch: Swatch::Colours(r.plumage, r.tack),
                    put_on: Use::Colours(r.plumage, r.tack),
                    try_on: Some(TryOn::Colourway(i)),
                    earn,
                    fresh: false,
                }
            })
            .collect(),
        RewardShelf::Plates => {
            let worn = settings.progress.worn_plate();
            std::iter::once(Row {
                name: "Plain card",
                sub: "Always yours".into(),
                heard: "always yours".into(),
                open: true,
                on: worn.is_none(),
                swatch: Swatch::Plate(None),
                put_on: Use::Plate(None),
                try_on: None,
                earn: String::new(),
                fresh: false,
            })
            .chain(PLATES.iter().enumerate().map(|(i, plate)| {
                let (at, open, earn) = reach(Kind::Plate, i);
                Row {
                    name: plate.name,
                    sub: level_note(at, open),
                    heard: level_note(at, open),
                    open,
                    on: worn == Some(i),
                    swatch: Swatch::Plate(Some(i)),
                    put_on: Use::Plate(Some(i)),
                    try_on: Some(TryOn::Plate(i)),
                    earn,
                    fresh: false,
                }
            }))
            .collect()
        }
        RewardShelf::Lights => {
            let worn = settings.progress.worn_light();
            std::iter::once(Row {
                name: DAYLIGHT.name,
                sub: "Always yours".into(),
                heard: "always yours".into(),
                open: true,
                on: worn.is_none(),
                swatch: Swatch::Light(&DAYLIGHT),
                put_on: Use::Light(None),
                try_on: None,
                earn: String::new(),
                fresh: false,
            })
            .chain(LIGHTS.iter().enumerate().map(|(i, light)| {
                let (at, open, earn) = reach(Kind::Light, i);
                Row {
                    name: light.name,
                    sub: level_note(at, open),
                    heard: level_note(at, open),
                    open,
                    on: worn == Some(i),
                    swatch: Swatch::Light(light),
                    put_on: Use::Light(Some(i)),
                    try_on: Some(TryOn::Light(i)),
                    earn,
                    fresh: false,
                }
            }))
            .collect()
        }
    }
}

fn level_note(at: u8, open: bool) -> String {
    if open {
        format!("Level {at}")
    } else {
        format!("Locked  ·  level {at}")
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

/// A padlock, `size` panel units tall, centred on `centre`.
fn padlock(p: &Panel<'_>, centre: Pos2, size: f32, ink: Color32, back: Color32) {
    let u = size * p.scale / 10.;
    let body = Rect::from_center_size(centre + vec2(0., 2. * u), vec2(8. * u, 6. * u));
    let shackle = Rect::from_center_size(centre + vec2(0., -1.5 * u), vec2(5. * u, 6. * u));
    p.ui.painter().rect_filled(body.expand(u * 0.8), u, back);
    p.ui.painter().rect_stroke(
        shackle,
        2.5 * u,
        Stroke::new(1.4 * u, ink),
        egui::StrokeKind::Middle,
    );
    p.ui.painter().rect_filled(body, u * 0.6, ink);
}

fn swatch(p: &Panel<'_>, rect: Rect, swatch: Swatch) {
    let painter = p.ui.painter();
    match swatch {
        Swatch::Colours(plumage, tack) => {
            let split = rect.left() + rect.width() * 2. / 3.;
            painter.rect_filled(
                Rect::from_min_max(rect.min, pos2(split, rect.max.y)),
                1.,
                rgb(plumage),
            );
            painter.rect_filled(
                Rect::from_min_max(pos2(split, rect.min.y), rect.max),
                1.,
                rgb(tack),
            );
        }
        Swatch::Plate(plate) => {
            painter.rect_filled(rect, 2., CARD);
            progress::plate_frame(p, rect, plate, 0.5);
        }
        Swatch::Light(light) => {
            let sky = light.sky.map(|c| (c * 255.).round().clamp(0., 255.) as u8);
            painter.rect_filled(rect, 2., rgb(sky));
            let sun = crate::level_rewards::light_swatch(light);
            painter.circle_filled(
                rect.center(),
                rect.width().min(rect.height()) * 0.32,
                rgb(sun),
            );
        }
    }
}

/// The dark of the level card, under a plate.
const CARD: Color32 = Color32::from_rgb(23, 34, 39);

/// The Rewards tab: four shelves (Cup colourways, level colourways, plates,
/// stage lights), each a paged list. An open reward is worn or used; a
/// locked one is tried on the turntable (or the try-on card) and never
/// saved.
fn rewards_tab(
    p: &mut Panel<'_>,
    base: f32,
    settings: &mut Settings,
    shelf: &mut GarageShelf,
    gear: &mut peck_session::Appearance,
    earned: u16,
) {
    for (i, kind) in RewardShelf::ALL.into_iter().enumerate() {
        let id = egui::Id::new(("reward shelf", i));
        let on = shelf.reward_shelf == kind;
        let response = chip_response(
            p,
            [28. + i as f32 * 101., base + 137., 94., 31.],
            id,
            kind.chip(),
            on,
        );
        accessible_button(&response, kind.spoken());
        if response.clicked() && !on {
            shelf.reward_shelf = kind;
            shelf.reward_page = 0;
            settings.end_preview();
        }
    }
    let rows = rows(shelf.reward_shelf, settings, gear, earned, shelf.reveal);
    // Each row: the reward's name, and a line below it where it comes from;
    // rows grow with the menu text size and the shelf pages instead of
    // scrolling.
    let under = p.line_below((16., true), (11., false));
    let row_h = (under + p.line_h(11., false)).max(31.);
    let pitch = row_h + 4.;
    let (top, bottom) = (base + 178., base + 484.);
    let fit = (((bottom - top) / pitch).floor() as usize).max(2);
    let per_page = if rows.len() > fit { fit - 1 } else { fit };
    let pages = rows.len().div_ceil(per_page).max(1);
    shelf.reward_page = shelf.reward_page.min(pages - 1);
    for (slot, (i, row)) in rows
        .iter()
        .enumerate()
        .skip(shelf.reward_page * per_page)
        .take(per_page)
        .enumerate()
    {
        let y = top + slot as f32 * pitch;
        let tile = p.rect(28., y + 1., 30., row_h - 2.);
        swatch(p, tile, row.swatch);
        if !row.open {
            padlock(p, tile.center(), 13., INK, PAPER);
        }
        let ink = if row.open {
            INK
        } else {
            Color32::from_gray(64)
        };
        let room = if row.fresh { 283. - 6. } else { 327. - 8. } - 68.;
        p.fit_text(68., y, 16., (row.name, ""), ink, true, room);
        p.fit_text(
            68.,
            y + under,
            11.,
            (&row.sub, ""),
            ink,
            false,
            327. - 8. - 68.,
        );
        if row.fresh {
            p.ui.painter()
                .rect_filled(p.rect(283., y + 6., 36., 15.), 7., ORANGE);
            p.text_mid_in((290., y + 13.5, Some(26.)), 11., "NEW", INK, true);
        }
        let id = egui::Id::new(("reward row", shelf.reward_shelf.chip(), i));
        let at = [327., y + (row_h - 29.) * 0.5, 98., 29.];
        if row.open {
            let (label, spoken) = match row.put_on {
                Use::Colours(..) => (
                    if row.on { "Wearing" } else { "Wear" },
                    format!("Wear {} colourway", row.name),
                ),
                Use::Plate(_) | Use::Light(_) => (
                    if row.on { "In use" } else { "Use" },
                    format!("Use {}", row.name),
                ),
            };
            let response = chip_response(p, at, id, label, row.on);
            accessible_button(&response, &format!("{spoken}, {}", row.heard));
            if response.clicked() {
                settings.end_preview();
                match row.put_on {
                    Use::Colours(plumage, tack) => {
                        gear.coat_rgb = Some(plumage);
                        gear.trim_rgb = Some(tack);
                        shelf.hex = [plumage, tack].map(hex_colour);
                    }
                    Use::Plate(plate) => settings.progress.choose_plate(plate),
                    Use::Light(light) => settings.progress.choose_light(light),
                }
            }
        } else if let Some(try_on) = row.try_on {
            let trying = settings.try_on == Some(try_on);
            let response = chip_response(
                p,
                at,
                id,
                if trying { "Previewing" } else { "Preview" },
                trying,
            );
            accessible_button(
                &response,
                &format!("Preview {}, locked. {}.", row.name, row.earn),
            );
            if response.clicked() {
                settings.try_on = (!trying).then_some(try_on);
            }
        }
    }
    if pages > 1 {
        let y = top + per_page as f32 * pitch + (pitch - 31.) * 0.5;
        if chip(p, [28., y, 80., 31.], "Prev", false) {
            shelf.reward_page = (shelf.reward_page + pages - 1) % pages;
        }
        p.text_mid_in(
            (132., y + 15.5, Some(190.)),
            16.,
            &format!("{} of {}", shelf.reward_page + 1, pages),
            INK,
            false,
        );
        if chip(p, [345., y, 80., 31.], "Next", false) {
            shelf.reward_page = (shelf.reward_page + 1) % pages;
        }
    }
}

/// While a locked reward is on try: a card over the turntable naming it and
/// how to earn it, framed in the tried-on plate (a plate is tried on here).
fn try_on_card(p: &Panel<'_>, screen: Rect, base: f32, settings: &Settings) {
    use crate::level_rewards::{COLOURWAYS, Kind, LIGHTS, PLATES, TryOn, level_of};
    let Some(try_on) = settings.try_on else {
        return;
    };
    let (name, kind, earn, plate) = match try_on {
        TryOn::Cup(i) => (
            crate::cup::REWARDS[i].name,
            "Cup colourway",
            format!(
                "Earn {} in the {} to keep it",
                crate::cup::TIERS[i % 3],
                crate::cup::def(i / 3).name
            ),
            None,
        ),
        TryOn::Colourway(i) => (
            COLOURWAYS[i].name,
            "Colourway",
            format!("Reach level {} to keep it", level_of(Kind::Colourway, i)),
            None,
        ),
        TryOn::Plate(i) => (
            PLATES[i].name,
            "Rider plate",
            format!(
                "Reach level {} to keep it  ·  frames your level card",
                level_of(Kind::Plate, i)
            ),
            Some(i),
        ),
        TryOn::Light(i) => (
            LIGHTS[i].name,
            "Stage light",
            format!("Reach level {} to keep it", level_of(Kind::Light, i)),
            None,
        ),
    };
    let left = 474.;
    let width = (screen.width() / p.scale - left - 20.).min(440.);
    let heading = format!("PREVIEW  ·  {kind}");
    let lines = [
        (13., heading.as_str(), MINT, true),
        (24., name, PAPER, true),
        (13., earn.as_str(), PAPER, false),
    ];
    let heights: Vec<f32> = lines
        .iter()
        .map(|&(size, text, ink, display)| {
            p.line_galley(
                left + 16.,
                size,
                text,
                ink,
                display,
                Some((width - 32.) * p.scale),
            )
            .size()
            .y / p.scale
        })
        .collect();
    // Over the turntable's foot, above its chips: the head and the plumage
    // stay in view.
    let height = 12. + heights.iter().sum::<f32>() + 12.;
    let top = base + 578. - 10. - height;
    let card = p.rect(left, top, width, height);
    p.ui.painter().rect_filled(card, 3., CARD);
    progress::plate_frame(p, card, plate, 1.);
    let mut y = top + 12.;
    for (&(size, text, ink, display), h) in lines.iter().zip(&heights) {
        p.fit_text(left + 16., y, size, (text, ""), ink, display, width - 32.);
        y += h;
    }
    p.accessible_label(
        card,
        egui::Id::new("reward try-on"),
        &format!("Previewing {name}, {kind}. {earn}. Not saved."),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::level_rewards::{COLOURWAYS, Kind, LIGHTS, PLATES, TryOn, level_of};
    use egui::accesskit::Role;
    use peck_session::Appearance;

    struct Garage {
        ctx: egui::Context,
        blank: egui::TextureHandle,
        shot: MenuCapture<'static>,
        screen: Rect,
        last: egui::FullOutput,
        /// What the last click chose.
        chosen: Option<Choice>,
    }

    impl Garage {
        /// The garage open on its Rewards tab, on `shelf`.
        fn on(shelf: RewardShelf, settings: Settings) -> Self {
            let ctx = egui::Context::default();
            let mut fonts = egui::FontDefinitions::default();
            let proportional = fonts.families[&FontFamily::Proportional].clone();
            fonts
                .families
                .insert(FontFamily::Name("Display".into()), proportional);
            ctx.set_fonts(fonts);
            ctx.enable_accesskit();
            let blank = ctx.load_texture(
                "blank",
                egui::ColorImage::new([1, 1], vec![INK]),
                Default::default(),
            );
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("garage-shelf"),
                    GarageShelf {
                        rewards: true,
                        mount: true,
                        reward_shelf: shelf,
                        ..Default::default()
                    },
                )
            });
            let mut shot = account::tests::shot(Page::Garage, AccountView::default());
            shot.settings = settings;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
            paint_page(&ctx, screen, &mut shot, &blank);
            let last = paint_page(&ctx, screen, &mut shot, &blank);
            Self {
                ctx,
                blank,
                shot,
                screen,
                last,
                chosen: None,
            }
        }
        fn frame(&mut self, events: Vec<egui::Event>) {
            self.last =
                paint_page_with(&self.ctx, self.screen, &mut self.shot, &self.blank, events);
        }
        /// The middle of the button labelled `label`, as last drawn.
        fn button(&self, label: &str) -> Pos2 {
            let update = self.last.platform_output.accesskit_update.as_ref().unwrap();
            let node = update
                .nodes
                .iter()
                .map(|(_, n)| n)
                .find(|n| n.role() == Role::Button && n.label() == Some(label))
                .unwrap_or_else(|| {
                    let all: Vec<_> = update
                        .nodes
                        .iter()
                        .filter(|(_, n)| n.role() == Role::Button)
                        .filter_map(|(_, n)| n.label())
                        .collect();
                    panic!("no button {label:?} in {all:?}")
                });
            let b = node.bounds().expect("bounds");
            pos2(((b.x0 + b.x1) / 2.) as f32, ((b.y0 + b.y1) / 2.) as f32)
        }
        fn has(&self, label: &str) -> bool {
            let update = self.last.platform_output.accesskit_update.as_ref().unwrap();
            update
                .nodes
                .iter()
                .any(|(_, n)| n.label() == Some(label) || n.value() == Some(label))
        }
        fn click(&mut self, label: &str) {
            let at = self.button(label);
            let press = |pressed| egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            self.frame(vec![egui::Event::PointerMoved(at)]);
            self.frame(vec![press(true)]);
            self.frame(vec![press(false)]);
            self.chosen = TEST_CHOICE.with(std::cell::Cell::get);
            self.frame(Vec::new());
        }
    }

    fn rider() -> Settings {
        Settings {
            livery: Appearance {
                breed: 1,
                rider: 4,
                coat: 3,
                trim: 2,
                ..Default::default()
            }
            .pack(),
            ..Default::default()
        }
    }

    fn reach(level: u8) -> u32 {
        crate::progression::xp_for_level(u32::from(level))
    }

    #[test]
    fn a_locked_cup_reward_previews_on_the_bird_and_is_never_saved() {
        let saved = rider();
        let mut g = Garage::on(RewardShelf::Cup, saved.clone());
        let label = "Preview Champion Gold, locked. Earn Gold in the Salt Flats Cup to keep it.";
        g.click(label);
        assert_eq!(g.shot.settings.try_on, Some(TryOn::Cup(2)));
        // The turntable wears it; the saved livery does not.
        let shown = Appearance::unpack(g.shot.settings.turntable_livery());
        let gold = &crate::cup::REWARDS[2];
        assert_eq!(
            (shown.coat_rgb, shown.trim_rgb),
            (Some(gold.plumage), Some(gold.tack))
        );
        assert_eq!((shown.rider, shown.breed), (4, 1), "the rider's own bird");
        assert_eq!(g.shot.settings.livery, saved.livery);
        assert!(g.has(
            "Previewing Champion Gold, Cup colourway. \
             Earn Gold in the Salt Flats Cup to keep it. Not saved."
        ));
        // Leaving the tab puts it away.
        g.click("Progress");
        assert_eq!(g.shot.settings.try_on, None);
        assert_eq!(g.shot.settings.turntable_livery(), saved.livery);
        assert_eq!(g.shot.settings.livery, saved.livery);
        // Back on Rewards, tried on again, then Save and return.
        g.click("Rewards");
        // Opening Rewards frames the whole mount, where the paint shows.
        assert!(matches!(g.shot.settings.inspection, Inspection::Full));
        g.click(label);
        assert_eq!(g.shot.settings.try_on, Some(TryOn::Cup(2)));
        g.click("Save and return");
        assert!(matches!(g.chosen, Some(Choice::Back)));
        assert_eq!(g.shot.settings.try_on, None);
        assert_eq!(g.shot.settings.livery, saved.livery);
    }

    #[test]
    fn level_rewards_are_worn_used_and_tried_in_the_garage() {
        let mut settings = rider();
        settings.progress.xp = reach(level_of(Kind::Colourway, 0));
        let mut g = Garage::on(RewardShelf::Level, settings);
        // The first level colourway is open at level 2: worn, it goes into the
        // livery as the free RGB every build reads.
        let first = &COLOURWAYS[0];
        g.click(&format!("Wear {} colourway, Level 2", first.name));
        let worn = Appearance::unpack(g.shot.settings.livery);
        assert_eq!(
            (worn.coat_rgb, worn.trim_rgb),
            (Some(first.plumage), Some(first.tack))
        );
        // The second is locked: tried on, never worn.
        let second = &COLOURWAYS[1];
        let at = level_of(Kind::Colourway, 1);
        g.click(&format!(
            "Preview {}, locked. Reach level {at} to keep it.",
            second.name
        ));
        assert_eq!(g.shot.settings.try_on, Some(TryOn::Colourway(1)));
        assert_eq!(
            Appearance::unpack(g.shot.settings.livery).coat_rgb,
            Some(first.plumage)
        );
        assert_eq!(
            Appearance::unpack(g.shot.settings.turntable_livery()).coat_rgb,
            Some(second.plumage)
        );
        // Lights: a locked one lights the turntable while tried; daylight
        // stays chosen.
        g.click("Stage lights");
        assert_eq!(g.shot.settings.try_on, None, "a new shelf ends the try-on");
        let first_light = level_of(Kind::Light, 0);
        g.click(&format!(
            "Preview {}, locked. Reach level {first_light} to keep it.",
            LIGHTS[0].name
        ));
        assert_eq!(g.shot.settings.stage_light().name, LIGHTS[0].name);
        assert_eq!(g.shot.settings.progress.light, None);
        g.click("Save and return");
        assert_eq!(
            g.shot.settings.stage_light().name,
            crate::level_rewards::DAYLIGHT.name
        );
        // At its level, the light is used and kept.
        g.shot.settings.progress.xp = reach(first_light);
        g.frame(Vec::new());
        g.click(&format!("Use {}, Level {first_light}", LIGHTS[0].name));
        assert_eq!(g.shot.settings.progress.worn_light(), Some(0));
        assert_eq!(g.shot.settings.stage_light().name, LIGHTS[0].name);
        // A plate at its level frames the level and XP cards.
        let plate_at = level_of(Kind::Plate, 0);
        g.shot.settings.progress.xp = reach(plate_at);
        g.click("Rider plates");
        g.click(&format!("Use {}, Level {plate_at}", PLATES[0].name));
        assert_eq!(g.shot.settings.progress.worn_plate(), Some(0));
    }
}
