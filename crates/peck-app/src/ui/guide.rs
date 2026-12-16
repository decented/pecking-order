//! Questions a player can answer between rides. Use the same bindings and
//! item counts as the in-match prompts, including remaps and controller swaps.
use super::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tab {
    #[default]
    Ride,
    Gear,
    Speed,
    Effects,
    Survival,
}

pub(super) fn tab_id() -> egui::Id {
    egui::Id::new("field guide tab")
}

#[cfg(test)]
thread_local! {
    pub(super) static CAPTURE_TAB: std::cell::Cell<Tab> = const { std::cell::Cell::new(Tab::Ride) };
}

fn initial_tab() -> Tab {
    #[cfg(test)]
    return CAPTURE_TAB.with(std::cell::Cell::get);
    #[cfg(not(test))]
    Tab::Ride
}

type Entry = (&'static str, &'static str);

struct Chapter {
    tab: Tab,
    name: &'static str,
    entries: &'static [Entry],
}

const CHAPTERS: &[Chapter] = &[
    Chapter {
        tab: Tab::Speed,
        name: "Speed and aim",
        entries: &[
            (
                "WALK · TROT · GALLOP · REDLINE",
                "Your bird’s eyes and speed gauge show the same band. RUN TO FIRE means you need a trot. Speed raises DMG. SLIDING and CROUCHED show your stance. CRUISE keeps you running.",
            ),
            (
                "LASER EYES",
                "Slot 1 is always LASER EYES: a thin beam at a trot, full burn at 30 m/s. DMG/S tracks damage per second. Full HEAT means COOLING. If EMPTY, RUN TO REFILL. Fast finishes earn GALLOP KILL or REDLINE KILL.",
            ),
            (
                "PECK",
                "With no gadget, right click pecks at CLOSE RANGE. Hold it to charge a joust: BEAK DOWN, then FULL POWER, which takes a rival out. You can’t shoot and barely steer meanwhile. A gold JOUST arc marks a rival lining you up. Turn aside when the brackets appear.",
            ),
            (
                "SLIPSTREAM",
                "Follow a fleeing rival closely at a trot or faster. Streaks of air show the wake pulling you beyond redline.",
            ),
            (
                "TURN IN",
                "Turn away from the lip of The Coop. If you go over, follow AROUND THE BANK, AROUND THE SPRING, EASE OFF & TURN and SPRING TO ARENA.",
            ),
        ],
    },
    Chapter {
        tab: Tab::Effects,
        name: "Crates and effects",
        entries: &[
            (
                "WEAPON CRATES",
                "Ride over a landed crate for the EGG LAUNCHER, BAG OF SEED or ZAP CANNON in slots 2–4. Use the mouse wheel or your Cycle weapon button. Classic and practice use weapon pads. FULL EGG means BIG BLAST. SHOT shows launch speed. With the BAG OF SEED in hand, your bird blasts beakfuls of seed instead of the laser: a mighty spray up close, a sad sprinkle by 16 m, and tighter the slower you ride. BEAK shows blasts left in the mouthful, BAG the mouthfuls to come; at REFILL the bird tips its head back while you pour in more. CHARGE the ZAP. CHARGING shows progress and READY means you can fire.",
            ),
            (
                "GADGET CRATES",
                "A mystery crate keeps quiet about what is inside until you take it. Ride over a landed gadget crate to replace or refill your gadget; more of what you carry stacks. Check uses LEFT. TAP LASSO WORM to TUG or PLUCK. HOLD the GRAPPLING HOOK to swing; HOOK WALL NOW means a wall is within reach. While SWINGING, RELEASE to LET GO. Tap LIGHTNING ROD to CALL an EMP, or PLANT a HOT POTATO EGG, near rivals. WAIT while one is ACTIVE.",
            ),
            (
                "EMP",
                "EMP! RIDE OUT OF THE RING before the countdown ends.",
            ),
            (
                "GOLDEN GOOSE",
                "Once a match a giant golden egg parachutes in. Follow the gold beacon and ride over it. FIRE to lay twelve eggs behind you: the chicks laser nearby rivals for 10 s. Any hit pops a chick.",
            ),
            (
                "HOT EGG",
                "Pass the egg to a nearby rival before it goes off.",
            ),
        ],
    },
    Chapter {
        tab: Tab::Survival,
        name: "Riders and score",
        entries: &[
            (
                "HP",
                "LOW HEALTH warns you before 0 HP knocks you off. ON FOOT, use your SLING (SLINGSHOT). After a frag your SHIELD lasts until you fire or it expires.",
            ),
            (
                "YOUR OSTRICH",
                "Follow the BIRD marker back to YOUR OSTRICH. If you see UNARMED, RUN BACK and remount.",
            ),
            (
                "SEED POUCH",
                "Recover lost seeds from your pouch. A line of BUNTING can unseat a rider.",
            ),
            (
                "FRAGS",
                "Compare your score with the target and clock. Watch for FINAL SECONDS. Some house rules count KOs.",
            ),
            (
                "MEDALS",
                "The feed calls FIRST BLOOD, DOUBLE FRAG, TRIPLE FRAG, FRAG CHAIN, REVENGE, SPEED DEMON, LONG SHOT, AIRBORNE, PECK FINISH, COMEBACK and CAKE THIEF. Medals pay XP. UNSEATED means knocked off.",
            ),
        ],
    },
];

#[cfg(test)]
pub(super) fn terms() -> impl Iterator<Item = &'static Entry> {
    CHAPTERS.iter().flat_map(|chapter| chapter.entries)
}

const CARBON: Color32 = Color32::from_rgb(35, 44, 40);
const GREEN: Color32 = Color32::from_rgb(49, 95, 86);
const RED: Color32 = Color32::from_rgb(164, 56, 34);

pub(super) fn field_guide(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    settings: &Settings,
) -> Option<Choice> {
    let stock = Color32::from_rgb(239, 223, 184);
    let rule = Color32::from_rgb(160, 151, 122);
    let canvas = screen.width() / p.scale;
    let width = canvas.min(1030.);
    let x = (canvas - width) * 0.5;
    let painter = p.ui.painter();
    painter.rect_filled(screen, 0., stock);
    let line = |x: f32, y: f32, w: f32| {
        painter.line_segment([p.xy(x, y), p.xy(x + w, y)], Stroke::new(p.scale, rule));
    };
    p.text(x + 38., base + 41., 19., "PECKING ORDER", GREEN, true);
    p.text(x + 35., base + 62., 71., "FIELD GUIDE", CARBON, true);
    line(x + 39., base + 154., width - 78.);
    let mut tab =
        p.ui.ctx()
            .data(|d| d.get_temp::<Tab>(tab_id()))
            .unwrap_or_else(initial_tab);
    let crates = settings.twists.breakaway();
    if !crates && tab == Tab::Gear {
        tab = Tab::Ride;
    }
    let tabs_x = x + width - 39. - if crates { 485. } else { 320. };
    if chip(
        p,
        [tabs_x, base + 104., 140., 36.],
        "How to ride",
        tab == Tab::Ride,
    ) {
        tab = Tab::Ride;
    }
    if crates
        && chip(
            p,
            [tabs_x + 150., base + 104., 155., 36.],
            "Crates and gear",
            tab == Tab::Gear,
        )
    {
        tab = Tab::Gear;
    }
    let hud = CHAPTERS.iter().any(|c| c.tab == tab);
    if chip(
        p,
        [x + width - 209., base + 104., 170., 36.],
        "Reading the HUD",
        hud,
    ) && !hud
    {
        tab = Tab::Speed;
    }
    if CHAPTERS.iter().any(|c| c.tab == tab) {
        for (i, c) in CHAPTERS.iter().enumerate() {
            let left = x + 39. + i as f32 * 210.;
            if chip(p, [left, base + 168., 200., 36.], c.name, tab == c.tab) {
                tab = c.tab;
            }
        }
    }
    p.ui.ctx().data_mut(|d| d.insert_temp(tab_id(), tab));
    if let Some(chapter) = CHAPTERS.iter().find(|c| c.tab == tab) {
        return hud_glossary(p, x, base, width, chapter);
    }
    if tab == Tab::Gear {
        return gear(p, x, base, width, settings);
    }
    let painter = p.ui.painter();
    let line = |x: f32, y: f32, w: f32| {
        painter.line_segment([p.xy(x, y), p.xy(x + w, y)], Stroke::new(p.scale, rule));
    };

    let keys = |actions: &[usize]| {
        actions
            .iter()
            .map(|&action| settings.key(action))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let (steer, camera) = settings.controller_sticks.names();
    let movement = if settings.controller_active {
        format!("{steer} / {camera}")
    } else {
        keys(&[0, 2, 1, 3])
    };
    let speed = crates;
    let aim = if settings.controller_active {
        format!("{steer} moves and strafes. {camera} aims freely.")
    } else {
        format!(
            "{}. Move the mouse to look and aim.",
            movement_label(settings.twists)
        )
    };
    let jump = settings.key(4);
    let fire = settings.key(crate::controls::PRIMARY_FIRE);
    let tips = combat_tips(settings);
    let remount = remount_controls(settings);
    let beak = settings.verb(crate::controls::PECK, settings.key(crate::controls::PECK));
    let sections = [
        (
            if speed { "Arena FPS" } else { "Build speed" },
            [
                (movement.as_str(), aim.as_str()),
                (
                    jump,
                    "Jump, then release and press again in the air to flap.",
                ),
            ],
        ),
        (
            "Take the shot",
            [
                (
                    fire,
                    if speed {
                        "Reach a trot to fire. Gallop for steady fire and harder hits."
                    } else {
                        "Aim at a rival and fire Laser Eyes."
                    },
                ),
                if speed && settings.twists.joust_at(peck_session::VERSION) {
                    (
                        beak.as_str(),
                        "Lower the beak and ride through a rival at a gallop to joust.",
                    )
                } else if speed {
                    (
                        settings.key(crate::controls::PECK),
                        "Peck a nearby rival from the saddle.",
                    )
                } else {
                    (tips[0].control.as_str(), tips[0].detail.as_str())
                },
            ],
        ),
        (
            "Back in the saddle",
            [
                (
                    remount.as_str(),
                    "Get beside your bird and jump on to remount at full health.",
                ),
                (
                    tips[2].control.as_str(),
                    if speed {
                        "Tap for gadgets. Hold to swing with a hook. See Crates and gear."
                    } else {
                        tips[2].detail.as_str()
                    },
                ),
            ],
        ),
    ];
    let inset = x + 39.;
    let card_width = (width - 110.) / 3.;
    for (index, (title, rows)) in sections.into_iter().enumerate() {
        let left = inset + index as f32 * (card_width + 16.);
        let top = base + 179.;
        painter.rect_filled(p.rect(left, top, card_width, 281.), 2., PAPER);
        painter.rect_filled(p.rect(left, top, card_width, 5.), 0., GREEN);
        p.text_mid_in(
            (left + 15., top + 33., Some(card_width - 30.)),
            30.,
            title,
            CARBON,
            true,
        );
        for (i, (binding, detail)) in rows.into_iter().enumerate() {
            let y = top + 70. + i as f32 * 105.;
            line(left + 15., y - 8., card_width - 30.);
            p.accessible_label(
                p.rect(left + 15., y, card_width - 30., 97.),
                egui::Id::new(("field guide instruction", index, i)),
                &format!("{binding}. {detail}"),
            );
            let paragraph = |value: &str, size: f32, colour| {
                fit_layout(
                    painter,
                    value.to_owned(),
                    fonts::proportional(size * p.scale),
                    colour,
                    (card_width - 30.) * p.scale,
                )
            };
            let label = paragraph(binding, 17., RED);
            let label_height = label.size().y;
            painter.galley(p.xy(left + 15., y), label, RED);
            painter.galley(
                p.xy(left + 15., y + 6.) + vec2(0., label_height),
                paragraph(detail, 18., CARBON),
                CARBON,
            );
        }
    }
    p.text_in(
        (inset, base + 485., width - 78.),
        19.,
        "Learn to ride in Basic training, then try the movement course, the firing range and the gorges in Courses.",
        CARBON,
        false,
    );
    if p.primary_button(inset, base + 531., 230., "Basic training") {
        return Some(Choice::BasicTraining);
    }
    if p.button(
        inset + 246.,
        base + 531.,
        284.,
        "Ride the movement course",
        false,
    ) {
        return Some(Choice::Practice);
    }
    if p.button(inset + 546., base + 531., 150., "Courses", false) {
        return Some(Choice::Courses);
    }
    p.button(inset + 712., base + 531., 121., "Back", false)
        .then_some(Choice::LeaveFieldGuide)
}

/// Keep the explanations at body size by grouping the HUD by topic.
fn hud_glossary(
    p: &mut Panel<'_>,
    x: f32,
    base: f32,
    width: f32,
    chapter: &Chapter,
) -> Option<Choice> {
    let inset = x + 39.;
    let column = (width - 78. - 24.) / 2.;
    let mut y = [base + 217.; 2];
    for (i, (term, detail)) in chapter.entries.iter().enumerate() {
        // Each entry goes under the shorter column, so both end level above
        // the Back button.
        let col = usize::from(y[1] < y[0]);
        let left = inset + col as f32 * (column + 24.);
        let painter = p.ui.painter();
        let label = fit_layout(
            painter,
            (*term).to_owned(),
            fonts::new(21. * p.scale, FontFamily::Name("Display".into())),
            RED,
            column * p.scale,
        );
        let body = fit_layout(
            painter,
            (*detail).to_owned(),
            fonts::proportional(17. * p.scale),
            CARBON,
            column * p.scale,
        );
        let tall = (label.size().y + body.size().y) / p.scale + 12.;
        p.accessible_label(
            p.rect(left, y[col], column, tall),
            egui::Id::new(("hud glossary", chapter.name, i)),
            &format!("{term}. {detail}"),
        );
        let painter = p.ui.painter();
        let label_height = label.size().y;
        painter.galley(p.xy(left, y[col]), label, RED);
        painter.galley(
            p.xy(left, y[col] + 2.) + vec2(0., label_height),
            body,
            CARBON,
        );
        y[col] += tall;
    }
    p.button(inset, base + 591., 121., "Back", false)
        .then_some(Choice::LeaveFieldGuide)
}

/// The keyboard has a separate gadget binding. The pad shares Use with
/// remount. A wheel is always available on keyboard, even with Cycle unbound.
fn gear_controls(settings: &Settings) -> (String, String) {
    let cycle = match (
        settings.controller_active,
        settings.bound_key(crate::controls::CYCLE_WEAPON),
    ) {
        (false, Some(key)) => format!("Mouse wheel or {key} to switch"),
        (false, None) => "Mouse wheel to switch".into(),
        (true, Some(key)) => format!("{key} to switch"),
        (true, None) => "Bind Cycle weapon in Controls".into(),
    };
    let activate = match settings.gadget_binding(peck_session::VERSION) {
        Some(key) => format!("{key} to use"),
        None if settings.controller_active => "Bind Use in Controls".into(),
        None => "Bind Use gadget in Controls".into(),
    };
    (cycle, activate)
}

fn gear(p: &mut Panel<'_>, x: f32, base: f32, width: f32, settings: &Settings) -> Option<Choice> {
    use peck_session::Gadget;
    let left = x + 39.;
    let room = width - 78.;
    let painter = p.ui.painter();
    let (cycle, activate) = gear_controls(settings);
    let heading = |top: f32, title: &str, action: &str, detail: &str| {
        let y = base + top;
        p.text_mid_in((left, y, Some(213.)), 29., title, CARBON, true);
        p.text_mid_in((left + 232., y, Some(room - 232.)), 21., action, RED, false);
        p.text_mid_in((left, y + 34., Some(room)), 18., detail, CARBON, false);
        p.accessible_label(
            p.rect(left, y - 18., room, 62.),
            egui::Id::new(("gear", title)),
            &format!("{title}. {action}. {detail}"),
        );
    };
    heading(
        183.,
        "WEAPONS",
        &cycle,
        "Laser Eyes stays in slot 1. Crates fill slots 2–4. Zap chains rider to rider but heats: let go before it blows.",
    );
    let tile = (room - 3. * 10.) / 4.;
    for (i, weapon) in [Weapon::Laser, Weapon::Egg, Weapon::Seed, Weapon::Zap]
        .into_iter()
        .enumerate()
    {
        let x = left + i as f32 * (tile + 10.);
        let y = base + 241.;
        let rect = p.rect(x, y, tile, 55.);
        painter.rect_filled(rect, 2., INK);
        weapon_glyph(
            painter,
            p.xy(x + 25., y + 27.5),
            25. * p.scale,
            weapon,
            if i == 0 { MINT } else { ORANGE },
        );
        let name = weapon.name();
        p.text_mid_in(
            (x + 48., y + 27.5, Some(tile - 58.)),
            23.,
            name,
            PAPER,
            true,
        );
        let source = if i == 0 { "Starter" } else { "Crate" };
        p.accessible_label(
            rect,
            egui::Id::new(("guide weapon", i)),
            &format!("{name}. {source}."),
        );
    }
    heading(
        330.,
        "ONE GADGET",
        &activate,
        "The next gadget crate replaces or refills yours. Tap to use a charge. Hold for the hook.",
    );
    let card = (room - 14.) / 2.;
    for (i, gadget) in Gadget::ALL.into_iter().enumerate() {
        let (icon, detail) = match gadget {
            Gadget::Lasso => (
                Weapon::Lasso,
                format!(
                    "Aim at a rider. Tug at low speed or pluck them off at {:.0} m/s.",
                    peck_session::LASSO_PLUCK_SPEED
                ),
            ),
            Gadget::Rod => (
                Weapon::Rod,
                "Tap near a group of rivals. Your own ring spares you and your team.".into(),
            ),
            Gadget::Hook => (
                Weapon::Hook,
                "Aim at a wall. Hold to swing, then release to let go.".into(),
            ),
            Gadget::HotEgg => (
                Weapon::HotEgg,
                format!(
                    "Tap within {:.0} m to tag the nearest rider. Keep away until it pops.",
                    gadget.reach().unwrap()
                ),
            ),
            Gadget::None => continue,
        };
        let x = left + (i % 2) as f32 * (card + 14.);
        let y = base + 389. + (i / 2) as f32 * 98.;
        let rect = p.rect(x, y, card, 90.);
        painter.rect_filled(rect, 2., PAPER);
        painter.rect_filled(p.rect(x, y, 51., 90.), 2., INK);
        weapon_glyph(
            painter,
            p.xy(x + 25.5, y + 45.),
            29. * p.scale,
            icon,
            breakaway_hud::gadget_colour(gadget),
        );
        let uses = gadget.uses();
        let count = if uses == 1 {
            "1 use".into()
        } else {
            format!("{uses} uses")
        };
        let name = gadget.name();
        let inner = card - 78.;
        p.text_mid_in(
            (x + 64., y + 22., Some(inner - 77.)),
            24.,
            name,
            GREEN,
            true,
        );
        p.text_mid_in(
            (x + card - 86., y + 22., Some(73.)),
            18.,
            &count,
            RED,
            false,
        );
        p.accessible_label(
            rect,
            egui::Id::new(("guide gadget", i)),
            &format!("{name}. {count}. {detail}"),
        );
        let body = fit_layout(
            painter,
            detail,
            fonts::proportional(17. * p.scale),
            CARBON,
            inner * p.scale,
        );
        painter.galley(p.xy(x + 64., y + 38.), body, CARBON);
    }
    p.button(left, base + 591., 121., "Back", false)
        .then_some(Choice::LeaveFieldGuide)
}
