//! Drawing for Basic training: the offer before a first heat, the objective
//! panel while it runs, the "step cleared" note and the completion card.
use super::*;
use crate::basic_training::{
    CLEARED_TICKS, Hint, LASER_SPEED, Objective, Phase, STEER_DISTANCE, Step,
};

/// What the interface needs to know about Basic training this frame.
#[derive(Clone, Copy, Default)]
pub struct View {
    /// The offer is open over the Cup card or the skirmish page.
    pub offer: bool,
    /// A training session is running or paused.
    pub active: bool,
    pub objective: Option<Objective>,
    /// What the completion card continues to: a Cup heat or a skirmish.
    pub after: Option<Choice>,
    /// That skirmish is the Ride from Home: leaving training goes on to it.
    pub ride: bool,
    /// The XP before and after a first finish, for the completion card.
    pub award: Option<(u32, u32)>,
}

/// The words for one objective: a title, what to do with the current
/// bindings, and a hint when the step has stalled.
pub struct Lines {
    pub title: &'static str,
    pub body: String,
    pub hint: Option<String>,
}

pub fn lines(settings: &Settings, objective: &Objective) -> Lines {
    let fire = settings.key(crate::controls::PRIMARY_FIRE);
    let peck = settings.key(7);
    // The words for working each key follow the Hold, Toggle and Cruise
    // settings (Accessibility).
    use crate::controls::{PECK, Press, RUN_FORWARD};
    let run = settings.key(RUN_FORWARD);
    let cruise = settings.press(RUN_FORWARD) == Press::Cruise;
    let run_verb = settings.verb(RUN_FORWARD, run);
    let keep_run = settings.keep(RUN_FORWARD, run);
    let peck_verb = settings.verb(PECK, peck);
    let hint = objective.hint;
    let step = objective.step;
    let (body, help) = match (step, objective.phase) {
        (Step::Steer, _) => {
            let drive = if settings.controller_active {
                let (drive, aim) = settings.controller_sticks.names();
                let start = if cruise { format!("{run_verb}. ") } else { String::new() };
                format!("{start}{drive} moves and strafes. {aim} aims freely.")
            } else {
                let start = if cruise { run_verb } else { format!("{run_verb} to run") };
                format!(
                    "{start}. Strafe with {} / {}. Aim freely with the mouse.",
                    settings.key(2), settings.key(3)
                )
            };
            let progress = objective.progress.map(|p| format!(" {p}% done.")).unwrap_or_default();
            (
                format!("{drive} Ride {STEER_DISTANCE:.0} m round the oval at a trot or faster.{progress}"),
                "Turn in early. Momentum carries you wide. Stay on the oval, inside the service lane."
                    .to_owned(),
            )
        }
        (Step::RunToFire, _) => (
            format!(
                "Below a trot nothing fires. {keep_run} to stay above {LASER_SPEED:.0} m/s, then hit the Rookie with Laser Eyes: {fire}. The faster you ride, the harder you hit."
            ),
            format!(
                "At a gallop the eyes fire steadily. Ride straight behind a rival to catch its slipstream and reach the redline. {keep_run} while you shoot."
            ),
        ),
        (Step::Egg, Phase::Fire(weapon)) => {
            // A collected weapon is not in hand until it is selected.
            let cycle = settings.key(8);
            match objective.equip {
                Some(equip) if !equip.selected => (
                    format!(
                        "{} collected. Equip it with {} or cycle with {cycle}, then keep running.",
                        weapon.name(),
                        settings.key(equip.action)
                    ),
                    format!(
                        "Pickups are not in hand yet. Press {} or {cycle} to select the {}.",
                        settings.key(equip.action),
                        weapon.name()
                    ),
                ),
                _ => (
                    format!(
                        "{} in hand. Keep running: the egg grows until it glows. Fire it at the Rookie with {fire} once it is charged.{}",
                        weapon.name(),
                        objective
                            .progress
                            .map(|p| format!(" Charge {p}%."))
                            .unwrap_or_default()
                    ),
                    format!(
                        "The egg only grows at a trot or faster, and fastest at a gallop. {run_verb}{} wait for the glow, then {fire}.",
                        if cruise { ";" } else { "," }
                    ),
                ),
            }
        }
        (Step::Egg, _) => (
            "Ride over the egg launcher, marked on screen, to pick it up.".to_owned(),
            "Ride straight over the marker. If its egg is gone, another one comes back after a while."
                .to_owned(),
        ),
        (Step::Joust, _) => (
            format!(
                "Catch the Rookie at a gallop, {} to lower the beak, and ride through it from behind or the side. At a gallop a joust kills.",
                lower_first(&peck_verb)
            ),
            format!(
                "{}, {}, and steer straight into the Rookie. With the beak down you can't shoot.",
                if settings.press(PECK) == Press::Hold {
                    format!("{peck_verb} until BEAK DOWN shows")
                } else {
                    format!("{peck_verb} so BEAK DOWN shows")
                },
                lower_first(&keep_run)
            ),
        ),
        (Step::Frag, _) => (
            format!(
                "Take the Rookie out: shoot it at speed, egg it or joust it. Fire: {fire}. Beak: {}.",
                lower_first(&peck_verb)
            ),
            format!(
                "Keep moving: a slow rider can't fire back. {run_verb}{} close in.",
                if cruise { ", and" } else { " and" }
            ),
        ),
    };
    // Out in the service lane: the way back comes first, whatever the step.
    let body = if hint == Some(Hint::Lane) {
        "You're in the service lane, outside the oval. Follow SPRING TO ARENA onto a spring deck: it throws you back over the bank, where the Rookie waits.".to_owned()
    } else {
        body
    };
    let hint = match hint {
        Some(Hint::Weak(charge)) => Some(format!(
            "That egg was only {charge}% charged. Keep running until it glows before you fire."
        )),
        Some(Hint::Stalled) => Some(help),
        Some(Hint::Lane) | None => None,
    };
    Lines {
        title: step.title(),
        body,
        hint,
    }
}

/// The full sentence a screen reader hears for the panel.
pub fn spoken(settings: &Settings, objective: &Objective) -> String {
    let words = lines(settings, objective);
    let mut text = format!(
        "Basic training, step {} of {}. {}. {}",
        objective.step.number(),
        Step::ALL.len(),
        words.title,
        words.body
    );
    if let Some(hint) = words.hint {
        text.push_str(&format!(" Hint: {hint}"));
    }
    text
}

fn wrapped(
    p: &Panel<'_>,
    text: &str,
    size: f32,
    colour: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    p.ui.painter().layout(
        text.to_owned(),
        FontId::proportional(size * p.scale),
        colour,
        width * p.scale,
    )
}

/// One row of progress squares: filled for the steps done, outlined for the rest.
fn pips(p: &Panel<'_>, x: f32, y: f32, done: usize, current: Option<usize>) {
    for i in 0..Step::ALL.len() {
        let rect = p.rect(x + i as f32 * 20., y, 14., 8.);
        if i < done {
            p.ui.painter().rect_filled(rect, 1., MINT);
        } else {
            p.ui.painter().rect_stroke(
                rect,
                1.,
                Stroke::new(
                    p.scale * if current == Some(i) { 2. } else { 1. },
                    if current == Some(i) {
                        PAPER
                    } else {
                        Color32::from_gray(120)
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
    }
}

/// The objective panel, under the status panels on the left. Returns its bounds.
pub(super) fn objective(p: &Panel<'_>, settings: &Settings, o: &Objective, top: f32) -> Rect {
    let width = 338.;
    let inner = width - 26.;
    let words = lines(settings, o);
    let header = format!(
        "BASIC TRAINING   /   STEP {} OF {}",
        o.step.number(),
        Step::ALL.len()
    );
    let body = wrapped(p, &words.body, 16., PAPER, inner);
    let hint = words
        .hint
        .as_deref()
        .map(|text| wrapped(p, text, 15., ORANGE, inner));
    let hint_height = hint
        .as_ref()
        .map_or(0., |galley| galley.size().y + 8. * p.scale);
    // Header, title, then the text, then a row of progress squares.
    let height = 60. * p.scale + body.size().y + hint_height + 26. * p.scale;
    let rect = Rect::from_min_size(p.xy(20., top), vec2(width * p.scale, height));
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 230));
    p.ui.painter().rect_filled(
        Rect::from_min_size(rect.min, vec2(4. * p.scale, rect.height())),
        0.,
        MINT,
    );
    p.text(33., top + 8., 14., &header, MINT, false);
    p.text(32., top + 25., 26., words.title, PAPER, true);
    let left = rect.left() + 14. * p.scale;
    let mut y = rect.top() + 60. * p.scale;
    let drop = body.size().y + 8. * p.scale;
    p.ui.painter().galley(pos2(left, y), body, PAPER);
    y += drop;
    if let Some(galley) = hint {
        p.ui.painter().galley(pos2(left, y), galley, ORANGE);
    }
    pips(
        p,
        33.,
        (rect.bottom() - p.origin.y) / p.scale - 17.,
        o.step.number() - 1,
        Some(o.step.number() - 1),
    );
    p.announce(
        rect,
        egui::Id::new("training objective"),
        &spoken(settings, o),
    );
    rect
}

/// The brief "step cleared" note, at the top of the screen.
pub(super) fn cleared(p: &Panel<'_>, w: f32, step: Step, age: u32, reduce_motion: bool) {
    let fade = if reduce_motion || age < CLEARED_TICKS - 30 {
        1.
    } else {
        (CLEARED_TICKS - age) as f32 / 30.
    };
    let text = format!("STEP {} CLEARED   /   {}", step.number(), step.title());
    let painter = p.ui.painter();
    let galley = painter.layout_no_wrap(
        text.clone(),
        FontId::new(22. * p.scale, FontFamily::Name("Display".into())),
        INK.gamma_multiply(fade),
    );
    let rect = Rect::from_center_size(p.xy(w * 0.5, 88.), galley.size());
    painter.rect_filled(
        rect.expand2(vec2(16., 7.) * p.scale),
        3.,
        MINT.gamma_multiply(fade),
    );
    painter.galley(rect.min, galley, INK.gamma_multiply(fade));
    p.announce(
        rect,
        egui::Id::new(("training cleared", step.number())),
        &format!("Step {} cleared. {}.", step.number(), step.title()),
    );
}

/// The pages a Basic training offer can be raised from, and so where its
/// card is drawn: the Cup, Arena skirmish and Home (Ride).
pub fn shows_offer(page: Page) -> bool {
    matches!(page, Page::Cup | Page::SkirmishSelect | Page::Home)
}

/// The offer before a first heat, skirmish or Ride, over the arena: the
/// living backdrop where it runs, else the menus' arena art, dimmed only
/// enough for the card to stand out.
pub(super) fn offer(p: &mut Panel<'_>, screen: Rect, m: &Menu<'_>) -> Option<Choice> {
    if !m.world_visible && m.page == Page::Home {
        // Home paints its own art beside its card; the offer replaces both.
        let aspect = screen.width() / screen.height();
        let source = m.menu_art.aspect_ratio();
        let half = vec2((aspect / source).min(1.), (source / aspect).min(1.)) * 0.5;
        let centre = pos2(0.5, 0.5);
        p.ui.painter().image(
            m.menu_art.id(),
            screen,
            Rect::from_min_max(centre - half, centre + half),
            Color32::from_gray(170),
        );
    }
    p.ui.painter()
        .rect_filled(screen, 0., Color32::from_rgba_unmultiplied(8, 14, 16, 120));
    let w = screen.width() / p.scale;
    let h = screen.height() / p.scale;
    let (width, height) = (580., 340.);
    let (x, y) = ((w - width) * 0.5, (h - height) * 0.5);
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, height), 3., INK);
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, 5.), 0., ORANGE);
    p.text(x + 28., y + 24., 50., "BASIC TRAINING", PAPER, true);
    p.text_in(
        (x + 30., y + 82., width - 60.),
        18.,
        "Recommended for new riders   /   about 4 minutes",
        MINT,
        false,
    );
    let blurb = "A guided ride on the Classic Coop against one Rookie, where speed kills. Steer round the oval, run to fire, charge an egg, joust, then score your first frag. Leave from the pause menu any time. You can return to it from the Field guide and the main menu.";
    let galley = wrapped(p, blurb, 17., PAPER, width - 60.);
    p.ui.painter()
        .galley(p.xy(x + 30., y + 114.), galley, PAPER);
    p.announce(
        p.rect(x + 28., y + 24., width - 56., 170.),
        egui::Id::new("training offer"),
        &format!("Basic training. Recommended for new riders, about 4 minutes. {blurb}"),
    );
    let mut chosen = None;
    if p.primary_button(
        x + 30.,
        y + 216.,
        width - 60.,
        "Basic training (recommended, ~4 min)",
    ) {
        chosen = Some(Choice::TrainingBegin);
    }
    if p.button(x + 30., y + 270., width - 60., "Skip", false) {
        chosen = Some(Choice::TrainingSkip);
    }
    chosen
}

/// The pause menu's way out of a session: one started from Ride's offer
/// leaves into that Ride, the rest back where they came from.
pub(super) fn leave_label(view: View) -> &'static str {
    if view.after == Some(Choice::Bots) && view.ride {
        "Leave training · Ride"
    } else {
        "Leave training"
    }
}

/// The completion card, on the panel's left side over the finished arena.
pub(super) fn complete(p: &mut Panel<'_>, base: f32, view: View, bw: f32) -> Option<Choice> {
    p.text(40., base + 150., 26., "ALL FIVE STEPS CLEARED", MINT, true);
    let (xp_line, spoken_xp) = match view.award {
        Some((before, after)) => (
            format!("+{} XP", after - before),
            format!(
                "Plus {} XP. You are level {}.",
                after - before,
                crate::progression::level_of(after)
            ),
        ),
        None => (
            "No extra XP".to_owned(),
            "The training XP was already earned.".to_owned(),
        ),
    };
    p.text(40., base + 190., 50., &xp_line, PAPER, true);
    let level = match view.award {
        Some((_, after)) => format!("Level {}", crate::progression::level_of(after)),
        None => "XP is earned once".to_owned(),
    };
    p.text(41., base + 252., 17., &level, PAPER, false);
    for (i, step) in Step::ALL.iter().enumerate() {
        let y = base + 284. + i as f32 * 19.;
        p.ui.painter()
            .rect_filled(p.rect(42., y + 6., 10., 7.), 1., MINT);
        p.text(62., y, 15., step.title(), PAPER, false);
    }
    p.announce(
        p.rect(40., base + 150., bw, 235.),
        egui::Id::new("training complete"),
        &format!("Basic training complete. All five steps cleared. {spoken_xp}"),
    );
    let label = match view.after {
        Some(Choice::Heat) => "Start the Cup heat",
        Some(Choice::Bots) if view.ride => "Start the Ride",
        Some(Choice::Bots) => "Start the skirmish",
        _ => "Enter the Cup programme",
    };
    if p.primary_button(40., base + 392., bw, label) {
        return Some(Choice::TrainingContinue);
    }
    if p.button(40., base + 446., bw, "Train again", false) {
        return Some(Choice::BasicTraining);
    }
    if p.button(40., base + 500., bw, "Main menu", false) {
        return Some(Choice::Home);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn objective(step: Step, phase: Phase, hint: Option<Hint>) -> Objective {
        Objective {
            step,
            phase,
            hint,
            cleared: None,
            can_skip: false,
            marker: None,
            equip: None,
            progress: None,
        }
    }

    /// Every training text a rider can be shown, on keyboard and controller.
    fn every_line() -> Vec<String> {
        let mut out = Vec::new();
        for settings in [
            Settings::default(),
            Settings {
                controller_active: true,
                ..Default::default()
            },
        ] {
            for step in Step::ALL {
                for phase in [Phase::Main, Phase::Fire(Weapon::Egg)] {
                    for hint in [
                        None,
                        Some(Hint::Stalled),
                        Some(Hint::Weak(30)),
                        Some(Hint::Lane),
                    ] {
                        for selected in [false, true] {
                            let mut o = objective(step, phase, hint);
                            o.equip = Some(crate::basic_training::Equip {
                                action: 13,
                                selected,
                            });
                            o.progress = Some(40);
                            let words = lines(&settings, &o);
                            out.push(words.title.to_owned());
                            out.push(words.body);
                            out.extend(words.hint);
                        }
                    }
                }
            }
        }
        out
    }

    /// Basic training has no weapon pads or remount lesson.
    #[test]
    fn no_training_text_mentions_weapon_pads_or_remounts() {
        for line in every_line() {
            // A controller's "D-pad" is a button, not a weapon pad.
            let lower = line.to_lowercase().replace("d-pad", "dpad");
            let words: Vec<&str> = lower
                .split(|c: char| !c.is_alphanumeric())
                .filter(|w| !w.is_empty())
                .collect();
            for banned in ["pad", "pads", "remount"] {
                assert!(!words.contains(&banned), "{banned:?} in {line:?}");
            }
            // The v58 wedge recovery: from v59 a wall glances the bird.
            for banned in ["nose-first", "back off"] {
                assert!(!lower.contains(banned), "{banned:?} in {line:?}");
            }
        }
    }

    /// Out in the service lane, the card points the way back whatever the
    /// step, by the HUD's own words.
    #[test]
    fn in_the_service_lane_the_card_points_to_spring_to_arena() {
        for step in Step::ALL {
            let words = lines(
                &Settings::default(),
                &objective(step, Phase::Main, Some(Hint::Lane)),
            );
            assert!(words.body.contains("SPRING TO ARENA"), "{}", words.body);
            assert!(words.hint.is_none());
        }
    }

    /// The pause page and training card agree on the active controls.
    #[test]
    fn the_training_pause_card_agrees_with_its_controls_list() {
        let twists = crate::basic_training::rules().twists;
        assert_eq!(movement_label(twists), "Run and strafe");
        assert_eq!(movement_label(peck_session::Twists(0)), "Move and strafe");
        let version = LOADOUT_VERSION - 1;
        let tips = combat_tips_for(&Settings::default(), twists, version, true);
        let titles: Vec<_> = tips.iter().map(|t| t.title).collect();
        assert_eq!(titles[0], "Arena FPS", "{titles:?}");
        assert!(tips[0].detail.contains("Hold Left Alt"));
        assert!(tips[0].detail.contains("V to recentre"));
        assert!(titles.contains(&"Speed kills"), "{titles:?}");
        assert!(!titles.contains(&"Remount"), "{titles:?}");
        // A house rule picked for skirmishes doesn't leak into training's card.
        let house = Settings {
            twists: peck_session::Twists(peck_session::Twists::NOBODY_DIES),
            ..Default::default()
        };
        let shown = pause_tips(&house, Some((twists, version)), true);
        assert_eq!(shown[0].title, "Arena FPS");
    }

    /// The card is drawn on every page an offer can be raised from, and
    /// while it is up only its own answers can be pressed.
    #[test]
    fn the_offer_card_is_drawn_over_home_cup_and_skirmish() {
        use crate::ui::account::tests::{buttons, shot};
        for page in [Page::Home, Page::Cup, Page::SkirmishSelect] {
            assert!(shows_offer(page));
            let mut s = shot(page, AccountView::default());
            s.training.offer = true;
            let b = buttons(&mut s);
            assert!(
                b.iter()
                    .any(|l| l == "Basic training (recommended, ~4 min)"),
                "{}: {b:?}",
                page as u8
            );
            assert!(b.iter().any(|l| l == "Skip"), "{}: {b:?}", page as u8);
            assert!(
                !b.iter().any(|l| l.starts_with("Ride")),
                "{}: the page behind the card is not pressable: {b:?}",
                page as u8
            );
        }
        let b = buttons(&mut shot(Page::Home, AccountView::default()));
        assert!(b.iter().any(|l| l.starts_with("Ride")), "{b:?}");
    }

    #[test]
    fn keyboard_and_mouse_prompts_name_the_bound_keys() {
        let mut settings = Settings::default();
        settings.bindings.assign(0, "ArrowUp".into());
        settings.bindings.assign(2, "ArrowLeft".into());
        settings.bindings.assign(3, "ArrowRight".into());
        settings
            .bindings
            .assign(crate::controls::PRIMARY_FIRE, "MouseBack".into());
        let steer = lines(&settings, &objective(Step::Steer, Phase::Main, None));
        assert!(steer.body.contains("Strafe") && steer.body.contains("mouse"));
        for key in [0, 2, 3] {
            assert!(steer.body.contains(settings.key(key)), "{}", steer.body);
        }
        let fire = lines(&settings, &objective(Step::RunToFire, Phase::Main, None));
        assert!(fire.body.contains("10 m/s"), "{}", fire.body);
        assert!(
            fire.body
                .contains(settings.key(crate::controls::PRIMARY_FIRE))
        );
        let joust = lines(&settings, &objective(Step::Joust, Phase::Main, None));
        assert!(joust.body.contains(settings.key(7)), "{}", joust.body);
        assert!(fire.hint.is_none());
    }

    #[test]
    fn controller_prompts_switch_to_the_pad_labels() {
        let keyboard = Settings::default();
        let pad = Settings {
            controller_active: true,
            ..Default::default()
        };
        for step in Step::ALL {
            let a = lines(&keyboard, &objective(step, Phase::Main, None)).body;
            let b = lines(&pad, &objective(step, Phase::Main, None)).body;
            assert!(!b.is_empty() && !a.is_empty());
        }
        let on_pad = lines(&pad, &objective(Step::RunToFire, Phase::Main, None)).body;
        assert!(
            on_pad.contains(pad.key(crate::controls::PRIMARY_FIRE)),
            "{on_pad}"
        );
        let on_keys = lines(&keyboard, &objective(Step::RunToFire, Phase::Main, None)).body;
        assert_ne!(on_pad, on_keys);
        for swapped in [false, true] {
            let mut settings = pad.clone();
            settings.controller_sticks.swapped = swapped;
            let (drive, aim) = settings.controller_sticks.names();
            let body = lines(&settings, &objective(Step::Steer, Phase::Main, None)).body;
            assert!(
                body.starts_with(&format!("{drive} moves and strafes. {aim} aims freely.")),
                "{body}"
            );
        }
    }

    #[test]
    fn hints_say_what_went_wrong() {
        let settings = Settings::default();
        let weak = lines(
            &settings,
            &objective(Step::Egg, Phase::Fire(Weapon::Egg), Some(Hint::Weak(30))),
        );
        assert!(weak.hint.unwrap().contains("30%"));
        for step in Step::ALL {
            let stalled = lines(
                &settings,
                &objective(step, Phase::Main, Some(Hint::Stalled)),
            );
            assert!(stalled.hint.is_some_and(|h| !h.is_empty()), "{step:?}");
        }
        // A stalled steering step says how to take the bends, and that the
        // service lane doesn't count.
        let bends = lines(
            &settings,
            &objective(Step::Steer, Phase::Main, Some(Hint::Stalled)),
        );
        let bends = bends.hint.unwrap();
        assert!(bends.contains("Turn in early") && bends.contains("service lane"));
        // The slipstream gets its mention.
        let fire = lines(
            &settings,
            &objective(Step::RunToFire, Phase::Main, Some(Hint::Stalled)),
        );
        assert!(fire.hint.unwrap().contains("slipstream"));
    }

    #[test]
    fn the_screen_reader_hears_the_step_number_title_objective_and_hint() {
        let settings = Settings::default();
        let text = spoken(
            &settings,
            &objective(Step::RunToFire, Phase::Main, Some(Hint::Stalled)),
        );
        assert!(
            text.starts_with("Basic training, step 2 of 5. Run to fire."),
            "{text}"
        );
        assert!(text.contains("Hint:"));
    }

    #[test]
    fn the_egg_step_says_to_equip_it_then_charge_it() {
        let settings = Settings::default();
        let mut collected = objective(Step::Egg, Phase::Fire(Weapon::Egg), None);
        collected.equip = Some(crate::basic_training::Equip {
            action: 13,
            selected: false,
        });
        let text = lines(&settings, &collected).body;
        assert!(
            text.starts_with("Egg Launcher collected. Equip it with"),
            "{text}"
        );
        assert!(
            text.contains(settings.key(13)) && text.contains(settings.key(8)),
            "{text}"
        );
        collected.equip = Some(crate::basic_training::Equip {
            action: 13,
            selected: true,
        });
        collected.progress = Some(45);
        let text = lines(&settings, &collected).body;
        assert!(
            text.starts_with("Egg Launcher in hand. Keep running"),
            "{text}"
        );
        assert!(text.contains("Charge 45%"), "{text}");
    }

    /// The offer, the objective panel with keyboard and gamepad prompts, and the
    /// completion card, drawn offscreen at 1280 x 720.
    /// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_training_pages -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_training_pages() -> Result<(), Box<dyn std::error::Error>> {
        use peck_session::{Game, authority::*};
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let mut game = Game::new(
            peck_session::Rules {
                bots: 3,
                ..crate::basic_training::rules()
            },
            11,
        );
        for tick in 1..=360u64 {
            game.tick(Time::at_tick(tick, peck_session::HZ)?)?;
        }
        let frame = game.snapshot(1001).ok_or("rider")?;
        let pad = Settings {
            controller_active: true,
            ..Settings::default()
        };
        let shot = |name: &str, page, settings: Settings, training: View| {
            (
                dir.join(name),
                1280u32,
                720u32,
                MenuCapture {
                    next_ride: None,
                    replay_available: true,
                    lan_role: None,
                    rematch: None,
                    account: AccountView::default(),
                    relays: RelaysView::default(),
                    lobby: None,
                    page,
                    frame: Some(&frame),
                    scores: &[],
                    kills: &[],
                    settings,
                    heat: false,
                    award: None,
                    xp_seconds: 0.,
                    now: 0,
                    training,
                },
            )
        };
        let active = |step, phase, hint, cleared| View {
            active: true,
            objective: Some(Objective {
                step,
                phase,
                hint,
                cleared,
                can_skip: false,
                marker: None,
                equip: None,
                progress: Some(40),
            }),
            ..Default::default()
        };
        let mut shots = vec![
            shot(
                "training-offer.png",
                Page::Cup,
                Settings::default(),
                View {
                    offer: true,
                    ..Default::default()
                },
            ),
            shot(
                "training-offer-home.png",
                Page::Home,
                Settings::default(),
                View {
                    offer: true,
                    ..Default::default()
                },
            ),
            shot(
                "training-step-keyboard.png",
                Page::Play,
                Settings::default(),
                active(Step::RunToFire, Phase::Main, None, Some((Step::Steer, 20))),
            ),
            shot(
                "training-step-hint.png",
                Page::Play,
                Settings::default(),
                active(Step::Steer, Phase::Main, Some(Hint::Stalled), None),
            ),
            shot(
                "training-step-large-hud.png",
                Page::Play,
                {
                    let mut large = Settings::default();
                    large.accessibility.large_hud = true;
                    large
                },
                active(
                    Step::Egg,
                    Phase::Fire(Weapon::Egg),
                    Some(Hint::Weak(30)),
                    None,
                ),
            ),
            shot(
                "training-step-gamepad.png",
                Page::Play,
                pad.clone(),
                active(Step::Joust, Phase::Main, None, None),
            ),
            // Round 17: the words follow Cruise and Toggle.
            shot(
                "training-step1-cruise.png",
                Page::Play,
                {
                    let mut cruise = Settings::default();
                    cruise.accessibility.cruise = true;
                    cruise
                },
                active(Step::Steer, Phase::Main, None, None),
            ),
            shot(
                "training-step4-peck-toggle.png",
                Page::Play,
                {
                    let mut toggle = Settings::default();
                    toggle.accessibility.toggles = 1 << crate::controls::PECK;
                    toggle
                },
                active(Step::Joust, Phase::Main, Some(Hint::Stalled), None),
            ),
            shot(
                "training-complete.png",
                Page::TrainingDone,
                Settings::default(),
                View {
                    after: Some(Choice::Heat),
                    award: Some((0, crate::progression::TRAINING_XP)),
                    ..Default::default()
                },
            ),
        ];
        capture_menus(&mut shots)?;
        // Round 19: step 2 with the Rookie behind the rider, through the
        // rider's own eyes: the ROOKIE edge marker and its distance.
        let mut turned = frame.clone();
        let rookie = crate::basic_training::rookie_marker(&turned).ok_or("a Rookie")?;
        let away = (rookie - turned.own.pos).with_y(0.).normalize_or_zero();
        turned.own.pitch = 0;
        turned.own.yaw = (0..16)
            .map(|i| (i * 4096 - 32768) as i16)
            .min_by(|&a, &b| {
                let along = |yaw: i16| {
                    peck_session::Input {
                        yaw,
                        ..Default::default()
                    }
                    .direction()
                    .with_y(0.)
                    .dot(away)
                };
                along(a).total_cmp(&along(b))
            })
            .unwrap_or(0);
        let objective = Objective {
            step: Step::RunToFire,
            phase: Phase::Main,
            hint: None,
            cleared: None,
            can_skip: false,
            marker: Some(rookie),
            equip: None,
            progress: None,
        };
        let capture = |name: &str, frame: &Snapshot| {
            TEST_CAMERA.with(|c| c.set(Some(super::super::hud_audit::camera(frame, 1280. / 720.))));
            let result = capture_menus(&mut [(
                dir.join(name),
                1280u32,
                720u32,
                MenuCapture {
                    next_ride: None,
                    replay_available: true,
                    lan_role: None,
                    rematch: None,
                    account: AccountView::default(),
                    relays: RelaysView::default(),
                    lobby: None,
                    page: Page::Play,
                    frame: Some(frame),
                    scores: &[],
                    kills: &[],
                    settings: Settings::default(),
                    heat: false,
                    award: None,
                    xp_seconds: 0.,
                    now: 0,
                    training: View {
                        active: true,
                        objective: Some(objective),
                        ..Default::default()
                    },
                },
            )]);
            TEST_CAMERA.with(|c| c.set(None));
            result
        };
        capture("training-rookie-marker.png", &turned)?;
        // Half turned: the Rookie off to one side.
        turned.own.yaw = turned.own.yaw.wrapping_add(i16::MAX / 2 + 1);
        capture("training-rookie-marker-side.png", &turned)
    }

    /// The pause menu names where leaving training goes: on to the Ride
    /// when Ride's offer began it, else plain "Leave training".
    #[test]
    fn leaving_training_from_ride_says_it_goes_to_the_ride() {
        let ride = View {
            active: true,
            after: Some(Choice::Bots),
            ride: true,
            ..Default::default()
        };
        assert_eq!(leave_label(ride), "Leave training · Ride");
        let skirmish = View {
            ride: false,
            ..ride
        };
        assert_eq!(leave_label(skirmish), "Leave training");
        let home = View {
            active: true,
            ride: true,
            ..Default::default()
        };
        assert_eq!(leave_label(home), "Leave training");
    }

    /// Every step, phase and hint, plus Combat basics for each rule set.
    fn taught(settings: &Settings) -> Vec<String> {
        let mut out = Vec::new();
        for step in Step::ALL {
            for phase in [Phase::Main, Phase::Fire(Weapon::Egg)] {
                for hint in [
                    None,
                    Some(Hint::Stalled),
                    Some(Hint::Weak(30)),
                    Some(Hint::Lane),
                ] {
                    for selected in [false, true] {
                        let mut o = objective(step, phase, hint);
                        o.equip = Some(crate::basic_training::Equip {
                            action: 13,
                            selected,
                        });
                        o.progress = Some(40);
                        let words = lines(settings, &o);
                        out.push(words.body);
                        out.extend(words.hint);
                    }
                }
            }
        }
        use peck_session::Twists;
        for twists in [
            Twists::STANDARD,
            Twists(Twists::BREAKAWAY),
            Twists(0),
            Twists(Twists::NOBODY_DIES),
            Twists(Twists::NOBODY_DIES | Twists::BREAKAWAY),
            Twists(Twists::NOBODY_DIES | Twists::BUNTING),
        ] {
            for tip in combat_tips_for(settings, twists, LOADOUT_VERSION - 1, true) {
                out.push(format!("{} | {} | {}", tip.title, tip.control, tip.detail));
            }
        }
        out
    }

    fn taught_on_hold() -> String {
        let mut text = String::new();
        for controller_active in [false, true] {
            let settings = Settings {
                controller_active,
                ..Default::default()
            };
            for line in taught(&settings) {
                text.push_str(&line);
                text.push('\n');
            }
        }
        text
    }

    #[test]
    fn hold_prompts_match_on_keyboard_and_controller() {
        // Line endings as written, whatever a checkout did to them.
        let golden = include_str!("training_hold.txt").replace("\r\n", "\n");
        let actual = taught_on_hold();
        for (i, (now, then)) in actual.lines().zip(golden.lines()).enumerate() {
            assert_eq!(now, then, "line {}", i + 1);
        }
        assert_eq!(actual, golden);
    }

    /// The hold, toggle and Cruise choices a rider can make, on keyboard
    /// and controller.
    fn latched_settings() -> Vec<Settings> {
        let all = crate::controls::TOGGLEABLE
            .iter()
            .fold(0, |mask, &index| mask | (1 << index));
        let mut out = Vec::new();
        for controller_active in [false, true] {
            for (toggles, cruise) in [(all, false), (0, true), (all, true)] {
                let mut s = Settings {
                    controller_active,
                    ..Default::default()
                };
                s.accessibility.toggles = toggles;
                s.accessibility.cruise = cruise;
                out.push(s);
            }
        }
        out
    }

    /// Round 17: an action set to Toggle, or Run forward on Cruise, is never
    /// taught as "Hold {key}" or "keep {key} held".
    #[test]
    fn toggled_and_cruised_actions_are_never_taught_as_held() {
        for settings in latched_settings() {
            let latched: Vec<String> = crate::controls::TOGGLEABLE
                .into_iter()
                .filter(|&a| settings.press(a) != crate::controls::Press::Hold)
                .map(|a| settings.key(a).to_lowercase())
                .collect();
            assert!(!latched.is_empty());
            for line in taught(&settings) {
                let lower = line.to_lowercase();
                for key in &latched {
                    for held in [format!("hold {key}"), format!("keep {key} held")] {
                        assert!(!lower.contains(&held), "{held:?} in {line:?}");
                    }
                }
            }
        }
    }

    /// Cruise is taught as a tap and a brake; Toggle as a tap.
    #[test]
    fn cruise_and_toggle_are_taught_as_taps() {
        use crate::controls::{PECK, Press, RUN_FORWARD};
        let mut cruise = Settings::default();
        cruise.accessibility.cruise = true;
        assert_eq!(cruise.press(RUN_FORWARD), Press::Cruise);
        let steer = lines(&cruise, &objective(Step::Steer, Phase::Main, None)).body;
        assert!(
            steer.starts_with("Tap W to cruise, S to stop. Strafe with A / D."),
            "{steer}"
        );
        let fire = lines(&cruise, &objective(Step::RunToFire, Phase::Main, None)).body;
        assert!(
            fire.contains("Keep cruising (S stops) to stay above"),
            "{fire}"
        );
        let mut toggle = Settings::default();
        toggle.accessibility.toggles = 1 << PECK;
        let joust = lines(&toggle, &objective(Step::Joust, Phase::Main, None)).body;
        assert!(
            joust.contains("tap Q (toggle) to lower the beak"),
            "{joust}"
        );
        let help = lines(
            &toggle,
            &objective(Step::Joust, Phase::Main, Some(Hint::Stalled)),
        );
        assert!(
            help.hint
                .unwrap()
                .starts_with("Tap Q (toggle) so BEAK DOWN shows, keep W held,"),
        );
        // The pad's stick runs by how far it's pushed, so only Cruise changes it.
        let mut pad = Settings {
            controller_active: true,
            ..Default::default()
        };
        pad.accessibility.toggles = 1 << RUN_FORWARD;
        assert_eq!(pad.press(RUN_FORWARD), Press::Hold);
        pad.accessibility.cruise = true;
        assert_eq!(
            pad.verb(RUN_FORWARD, "Left stick"),
            "Push Left stick all the way to cruise, pull back to stop"
        );
    }
}
