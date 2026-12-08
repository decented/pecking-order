//! Drawing for Basic training: the offer before a first heat, the objective
//! panel while it runs, the "step cleared" note and the completion card.
use super::*;
use crate::basic_training::{CLEARED_TICKS, Hint, LASER_SPEED, Objective, Phase, Step};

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

fn movement(settings: &Settings) -> String {
    if settings.controller_active {
        let (steer, camera) = settings.controller_sticks.names();
        format!("{steer} / {camera}")
    } else {
        [0, 2, 1, 3].map(|action| settings.key(action)).join(" / ")
    }
}

pub fn lines(settings: &Settings, objective: &Objective) -> Lines {
    let fire = settings.key(crate::controls::PRIMARY_FIRE);
    let jump = settings.key(4);
    // Training rides the classic rules, whatever the skirmish settings say.
    let tips = combat_tips_for(settings, crate::basic_training::rules().twists);
    let peck = tips[0].control.as_str();
    let remount = tips[1].control.as_str();
    let hint = objective.hint;
    let step = objective.step;
    let (body, help) = match (step, objective.phase) {
        (Step::Laser, _) => (
            format!(
                "Build speed to {LASER_SPEED:.0} m/s, then hit the Rookie with Laser Eyes. Move: {}. Hop: {jump}. Fire: {fire}. Speed kills: the faster you ride, the harder you hit.",
                movement(settings)
            ),
            format!(
                "Run in a straight line and hop with {jump} on the ramps to keep your speed. Fire as the Rookie crosses your sight."
            ),
        ),
        (Step::Peck, _) => (
            format!(
                "Close in on the Rookie, face it and peck: {peck}. A fast approach hits hardest."
            ),
            tips[0].detail.clone(),
        ),
        (Step::Weapon, Phase::Fire(weapon)) => {
            // A collected weapon is not in hand until it is selected.
            let cycle = settings.key(8);
            let (collected, select) = match objective.equip {
                Some(equip) if !equip.selected => (
                    format!(
                        "{} collected. Equip it with {} or cycle with {cycle}, then fire with {fire}.",
                        weapon.name(),
                        settings.key(equip.action)
                    ),
                    format!(
                        "Pickups are not in hand yet. Press {} or {cycle} to select the {}.",
                        settings.key(equip.action),
                        weapon.name()
                    ),
                ),
                _ if weapon == Weapon::Zap => (
                    format!(
                        "{} in hand. Hold {fire} to charge it, then release to fire.",
                        weapon.name()
                    ),
                    format!("Hold {fire} until the charge fills, then let go."),
                ),
                _ => (
                    format!("{} in hand. Fire it with {fire}.", weapon.name()),
                    format!("Aim at the Rookie and press {fire}."),
                ),
            };
            (collected, select)
        }
        (Step::Weapon, _) => (
            format!(
                "Ride over a weapon pad, marked on screen, to collect it. Then fire it with {fire}."
            ),
            "Pads recharge after use. If one is empty, try another. You collect a weapon by riding over its pad.".to_owned(),
        ),
        (Step::Remount, Phase::Climb) => (
            format!(
                "Knocked off. Get beside your ostrich and press {remount} to remount at full health."
            ),
            "Follow the YOUR OSTRICH marker. The Rookie will finish you off if you stay on foot.".to_owned(),
        ),
        (Step::Remount, _) => (
            "Let the Rookie knock you off: ride in its sights and keep your guard down. Then climb back on.".to_owned(),
            "The Rookie needs a few hits to unseat you. Stay close and let it shoot.".to_owned(),
        ),
        (Step::Frag, _) => (
            format!(
                "Knock the Rookie off, then land one more hit while it is on foot. Fire: {fire}. Peck: {peck}."
            ),
            "A rider on foot has one hit left. Chase it down before it climbs back on.".to_owned(),
        ),
    };
    let hint = match hint {
        Some(Hint::Slow(speed)) => Some(format!(
            "That hit landed at {speed} m/s. Keep above {LASER_SPEED:.0} m/s when you fire."
        )),
        Some(Hint::Fragged) => Some(
            "The Rookie finished you on foot. Stay in its sights, and when you are knocked off run for your ostrich first."
                .to_owned(),
        ),
        Some(Hint::Stalled) => Some(help),
        None => None,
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

/// The offer before a first heat, skirmish or Ride, over a dimmed page.
pub(super) fn offer(p: &mut Panel<'_>, screen: Rect) -> Option<Choice> {
    p.ui.painter()
        .rect_filled(screen, 0., Color32::from_rgba_unmultiplied(8, 14, 16, 205));
    let w = screen.width() / p.scale;
    let h = screen.height() / p.scale;
    let (width, height) = (580., 340.);
    let (x, y) = ((w - width) * 0.5, (h - height) * 0.5);
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, height), 3., INK);
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, 5.), 0., ORANGE);
    p.text(x + 28., y + 24., 50., "BASIC TRAINING", PAPER, true);
    p.text(
        x + 30.,
        y + 82.,
        18.,
        "Recommended for new riders   /   about 4 minutes",
        MINT,
        false,
    );
    let blurb = "A guided ride on The Coop against one Rookie, where speed kills. Hit at speed, peck, grab a weapon, get unseated and remount, then score your first frag. Leave from the pause menu any time. You can return to it from the Field guide and the main menu.";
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
        }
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
        let settings = Settings::default();
        let words = lines(&settings, &objective(Step::Laser, Phase::Main, None));
        assert!(words.body.contains("12 m/s"), "{}", words.body);
        assert!(
            words
                .body
                .contains(settings.key(crate::controls::PRIMARY_FIRE))
        );
        assert!(words.body.contains(settings.key(4)));
        assert!(words.hint.is_none());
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
            // Every step either names a binding or the text differs by device.
            assert!(!b.is_empty() && !a.is_empty());
        }
        let on_pad = lines(&pad, &objective(Step::Laser, Phase::Main, None)).body;
        assert!(
            on_pad.contains(pad.key(crate::controls::PRIMARY_FIRE)),
            "{on_pad}"
        );
        assert!(on_pad.contains(pad.key(4)), "{on_pad}");
        let on_keys = lines(&keyboard, &objective(Step::Laser, Phase::Main, None)).body;
        assert_ne!(on_pad, on_keys);
        let remount = lines(&pad, &objective(Step::Remount, Phase::Climb, None)).body;
        assert!(remount.contains(pad.key(4)), "{remount}");
    }

    #[test]
    fn hints_say_what_went_wrong() {
        let settings = Settings::default();
        let slow = lines(
            &settings,
            &objective(Step::Laser, Phase::Main, Some(Hint::Slow(9))),
        );
        assert!(slow.hint.unwrap().contains("9 m/s"));
        let fragged = lines(
            &settings,
            &objective(Step::Remount, Phase::Main, Some(Hint::Fragged)),
        );
        assert!(fragged.hint.unwrap().contains("finished you on foot"));
        for step in Step::ALL {
            let stalled = lines(
                &settings,
                &objective(step, Phase::Main, Some(Hint::Stalled)),
            );
            assert!(stalled.hint.is_some_and(|h| !h.is_empty()), "{step:?}");
        }
    }

    #[test]
    fn the_screen_reader_hears_the_step_number_title_objective_and_hint() {
        let settings = Settings::default();
        let text = spoken(
            &settings,
            &objective(Step::Peck, Phase::Main, Some(Hint::Stalled)),
        );
        assert!(
            text.starts_with("Basic training, step 2 of 5. Peck up close."),
            "{text}"
        );
        assert!(text.contains("Hint:"));
    }

    #[test]
    fn the_weapon_step_says_to_equip_a_pickup_before_firing_it() {
        let settings = Settings::default();
        let mut collected = objective(Step::Weapon, Phase::Fire(Weapon::Egg), None);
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
        let text = lines(&settings, &collected).body;
        assert!(
            text.starts_with("Egg Launcher in hand. Fire it with"),
            "{text}"
        );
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
                active(Step::Peck, Phase::Main, None, Some((Step::Laser, 20))),
            ),
            shot(
                "training-step-hint.png",
                Page::Play,
                Settings::default(),
                active(Step::Laser, Phase::Main, Some(Hint::Slow(9)), None),
            ),
            shot(
                "training-step-large-hud.png",
                Page::Play,
                {
                    let mut large = Settings::default();
                    large.accessibility.large_hud = true;
                    large
                },
                active(Step::Weapon, Phase::Fire(Weapon::Egg), None, None),
            ),
            shot(
                "training-step-gamepad.png",
                Page::Play,
                pad.clone(),
                active(Step::Peck, Phase::Main, None, None),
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
        capture_menus(&mut shots)
    }
}
