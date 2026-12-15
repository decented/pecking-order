//! Audits of the riding HUD as drawn, frame by frame, through a real
//! standard-rules match: one speed vocabulary, a first-match budget of
//! panels and world labels, and a Field guide that names every HUD noun.
use super::*;
use peck_session::{ArenaId, Game, Rules, Twists, authority::*};

/// The words for how fast you ride: the gauge's speed bands.
pub(super) const SPEED_WORDS: [&str; 4] = ["WALK", "TROT", "GALLOP", "REDLINE"];
/// The laser's own tier words, which once sat beside the bands.
const TIER_WORDS: [&str; 3] = ["PULSE", "BEAM", "BLINK"];

/// The most panels a newcomer's riding HUD shows at once, the death
/// recap's card after a respawn included.
const FIRST_MATCH_PANELS: u32 = 7;
/// The most world labels (crates, pads, guide markers) a newcomer sees at once.
const FIRST_MATCH_LABELS: u32 = 2;

/// What one HUD frame put on screen.
pub(crate) struct Drawn {
    pub texts: Vec<String>,
    pub load: HudLoad,
    /// Everything painted, in order, for geometry checks.
    pub shapes: Vec<egui::epaint::ClippedShape>,
}

fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
    match shape {
        egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
        egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

/// The camera the desktop would use: the rider's eyes, looking where they aim.
pub(super) fn camera(s: &Snapshot, aspect: f32) -> TestCamera {
    let aim = peck_session::Input {
        yaw: s.own.yaw,
        pitch: s.own.pitch,
        ..Default::default()
    }
    .direction();
    let eye = s.own.eye();
    let (eye_g, focus_g) = (
        crate::scene::graphics(eye),
        crate::scene::graphics(eye + aim),
    );
    TestCamera {
        matrix: crate::scene::projection(80., aspect)
            * glam::Mat4::look_at_rh(eye_g, focus_g, glam::Vec3::Y),
        viewpoint: crate::scene::Viewpoint::from_camera(eye_g, focus_g),
        aim,
    }
}

thread_local! {
    /// While [`first_match`] runs, its frames share one egui context, as the
    /// desktop's do, so HUD state held between frames (such as how long a
    /// gadget's prompt has shown) carries over.
    static MATCH_CTX: std::cell::RefCell<Option<egui::Context>> = const { std::cell::RefCell::new(None) };
    /// The window the audit draws in: the desktop's default unless a test
    /// sets another.
    static AUDIT_SCREEN: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((1280., 720.)) };
}

pub(super) fn audit_context() -> egui::Context {
    if let Some(ctx) = MATCH_CTX.with(|c| c.borrow().clone()) {
        return ctx;
    }
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    let proportional = fonts.families[&FontFamily::Proportional].clone();
    fonts
        .families
        .insert(FontFamily::Name("Display".into()), proportional);
    ctx.set_fonts(fonts);
    ctx
}

/// Draw the riding HUD for `frame` as the desktop would at 1280×720, with
/// a Basic training view: its objective card and marker.
pub(crate) fn draw_with(
    frame: &Snapshot,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    settings: &Settings,
    training: super::training::View,
) -> Drawn {
    draw_for(
        frame,
        scores,
        kills,
        settings,
        training,
        AccountView::default(),
    )
    .0
}

/// [`draw_with`] for a player with `account`'s invites and requests waiting:
/// also the context, to read back where the notice chip went.
fn draw_for(
    frame: &Snapshot,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    settings: &Settings,
    training: super::training::View,
    account: AccountView,
) -> (Drawn, egui::Context) {
    draw_page_ctx(
        frame,
        (scores, kills),
        settings,
        (Page::Play, training),
        account,
    )
}

/// [`draw_with`] for any page, with a My Signet view (its roster names).
pub(crate) fn draw_page(
    frame: &Snapshot,
    (scores, kills): (&[ScoreEntry], &[KillRecord]),
    settings: &Settings,
    (page, training): (Page, super::training::View),
    account: AccountView,
) -> Drawn {
    draw_page_ctx(frame, (scores, kills), settings, (page, training), account).0
}

fn draw_page_ctx(
    frame: &Snapshot,
    (scores, kills): (&[ScoreEntry], &[KillRecord]),
    settings: &Settings,
    (page, training): (Page, super::training::View),
    account: AccountView,
) -> (Drawn, egui::Context) {
    let ctx = audit_context();
    let blank = ctx.load_texture(
        "blank",
        egui::ColorImage::new([1, 1], vec![INK]),
        Default::default(),
    );
    let (w, h) = AUDIT_SCREEN.with(std::cell::Cell::get);
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
    let mut shot = MenuCapture {
        next_ride: None,
        replay_available: true,
        lan_role: None,
        rematch: None,
        account,
        relays: RelaysView::default(),
        lobby: None,
        page,
        frame: Some(frame),
        scores,
        kills,
        settings: settings.clone(),
        heat: false,
        award: None,
        xp_seconds: 0.,
        now: 0,
        training,
    };
    TEST_CAMERA.with(|c| c.set(Some(camera(frame, w / h))));
    paint_page(&ctx, screen, &mut shot, &blank);
    let out = paint_page(&ctx, screen, &mut shot, &blank);
    TEST_CAMERA.with(|c| c.set(None));
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        collect(&clipped.shape, &mut texts);
    }
    (
        Drawn {
            texts,
            load: HudLoad::get(&ctx),
            shapes: out.shapes,
        },
        ctx,
    )
}

/// The riding HUD three seconds into a standard match, in a `window`.
pub(crate) fn draw_sized(settings: &Settings, window: (f32, f32)) -> Drawn {
    let mut game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: 3,
            seats: 8,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        11,
    );
    for tick in 1..=3 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
    }
    let frame = game.snapshot(1001).expect("a seat");
    let scores: Vec<_> = game.scores().collect();
    let before = AUDIT_SCREEN.with(|s| s.replace(window));
    let drawn = draw_with(&frame, &scores, &[], settings, Default::default());
    AUDIT_SCREEN.with(|s| s.set(before));
    drawn
}

/// A newcomer's first Ride: the standard rules on The Coop against the
/// newcomer's field, seen from the first seat, sampled every `every` ticks
/// for `seconds`.
pub(super) fn first_match(
    seconds: u32,
    every: u32,
    settings: &Settings,
    mut check: impl FnMut(u32, &Snapshot, &Drawn),
) {
    first_match_for(
        seconds,
        every,
        settings,
        &AccountView::default(),
        |tick, frame, drawn, _| check(tick, frame, drawn),
    );
}

/// [`first_match`] for a player with `account`'s notices waiting.
pub(super) fn first_match_for(
    seconds: u32,
    every: u32,
    settings: &Settings,
    account: &AccountView,
    mut check: impl FnMut(u32, &Snapshot, &Drawn, &egui::Context),
) {
    let (bots, difficulty) = settings.ride_field();
    let mut game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: bots + 1,
            difficulty,
            seats: 16,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        11,
    );
    let mut log = peck_session::KillLog::default();
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
    let ctx = audit_context();
    MATCH_CTX.with(|c| *c.borrow_mut() = Some(ctx));
    for tick in 1..=seconds * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        log.merge(game.kill_records().copied());
        if tick % every == 0 {
            let Some(frame) = game.snapshot(1001) else {
                continue;
            };
            let mut scores: Vec<_> = game.scores().collect();
            scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
            let (drawn, ctx) = draw_for(
                &frame,
                &scores,
                log.records(),
                settings,
                Default::default(),
                account.clone(),
            );
            check(tick, &frame, &drawn, &ctx);
        }
    }
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|w| !w.is_empty())
}

#[test]
fn the_hud_never_speaks_two_speed_vocabularies_in_one_frame() {
    let settings = Settings::default();
    let mut speeds = 0;
    first_match(90, 20, &settings, |tick, _, drawn| {
        let all: Vec<&str> = drawn.texts.iter().flat_map(|t| words(t)).collect();
        let bands = SPEED_WORDS.iter().any(|w| all.contains(w));
        let tiers: Vec<_> = TIER_WORDS.iter().filter(|w| all.contains(*w)).collect();
        speeds += usize::from(bands);
        assert!(
            tiers.is_empty() || !bands,
            "tick {tick}: speed bands and laser tiers {tiers:?} together: {:?}",
            drawn.texts
        );
    });
    assert!(speeds > 0, "the audit saw the gauge name a band");
}

/// A speed multiplier such as "0.8x" or "1.4×".
fn multiplier(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(2).enumerate().any(|(i, w)| {
        w[0].is_ascii_digit()
            && matches!(w[1], 'x' | '×')
            && chars.get(i + 2).is_none_or(|c| !c.is_alphanumeric())
    })
}

/// One damage number: the gauge shows the damage a hit lands, never a
/// multiplier beside a DMG figure for the player to work out.
#[test]
fn the_gauge_never_shows_a_multiplier_beside_its_damage() {
    assert!(multiplier("0.8x") && multiplier("speed 1.4×") && !multiplier("x2 LASER 30 DMG"));
    let mut damage = 0;
    first_match(90, 10, &Settings::default(), |tick, _, drawn| {
        let dmg = drawn.texts.iter().any(|t| words(t).any(|w| w == "DMG"));
        let times = drawn.texts.iter().any(|t| multiplier(t));
        damage += usize::from(dmg);
        assert!(
            !(dmg && times),
            "tick {tick}: a multiplier beside DMG: {:?}",
            drawn.texts
        );
    });
    assert!(damage > 0, "the audit saw the gauge's DMG");
}

/// Round 13: a world label that lands on a HUD card is not painted, whether
/// the card was drawn before it or after it; one clear of every card is.
#[test]
fn world_labels_never_paint_over_a_hud_card() {
    let ctx = egui::Context::default();
    let card = Rect::from_min_size(pos2(20., 170.), vec2(360., 180.));
    let under = Rect::from_min_size(pos2(100., 300.), vec2(150., 20.));
    let clear = Rect::from_min_size(pos2(600., 300.), vec2(150., 20.));
    let fills = |out: &egui::FullOutput, colour: Color32| {
        out.shapes
            .iter()
            .filter(|c| matches!(&c.shape, egui::Shape::Rect(r) if r.fill == colour))
            .count()
    };
    for card_first in [true, false] {
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            HudLoad::reset(ui.ctx());
            let painter = ui.painter().clone();
            let label = |rect: Rect, colour| {
                HudLoad::world_label(&painter, true, || {
                    painter.rect_filled(rect, 2., colour);
                    rect
                });
            };
            if card_first {
                HudLoad::card(ui.ctx(), card);
            }
            label(under, ORANGE);
            label(clear, MINT);
            if !card_first {
                HudLoad::panel(ui.ctx(), card);
            }
            HudLoad::settle(ui.ctx());
        });
        let load = HudLoad::get(&ctx);
        assert_eq!(fills(&out, ORANGE), 0, "the label under the card");
        assert_eq!(fills(&out, MINT), 1, "the label clear of it");
        assert_eq!((load.world_labels, load.hidden, load.overlaps), (1, 1, 0));
    }
}

/// The guide names the pickups, the wheel, and how to replace a gadget.
#[test]
fn the_field_guide_names_every_breakaway_pickup() {
    let find = |term: &str| {
        guide::terms()
            .find(|(t, _)| *t == term)
            .map(|(_, d)| *d)
            .unwrap_or_else(|| panic!("no Field guide entry {term}"))
    };
    let gadgets = find("GADGET CRATES");
    for gadget in peck_session::Gadget::ALL {
        assert!(
            gadgets.contains(&gadget.name().to_uppercase()),
            "{}",
            gadget.name()
        );
    }
    let weapons = find("WEAPON CRATES");
    for weapon in [Weapon::Egg, Weapon::Seed, Weapon::Zap] {
        assert!(weapons.contains(&weapon.name().to_uppercase()));
        let label = weapon.label();
        assert_eq!(
            play_hud::weapon_pad_label(weapon, 0),
            format!("{label} PAD")
        );
        assert_eq!(
            play_hud::weapon_pad_label(weapon, 61),
            format!("{label} PAD  2s")
        );
    }
    assert!(weapons.contains("slots 2–4") && weapons.contains("mouse wheel"));
    assert!(weapons.contains("Classic and practice use weapon pads"));
    assert!(gadgets.contains("landed gadget crate to replace or refill"));
    find("SEED POUCH");
    first_match(120, 30, &Settings::default(), |_, _, drawn| {
        assert!(!drawn.texts.iter().any(|t| {
            ["EGG PAD", "SEED PAD", "ZAP PAD"]
                .iter()
                .any(|pad| t.starts_with(pad))
        }));
    });
}

/// Round 13: the results card times throws to kills from the real kill log
/// of a standard match, so designers see how two-stage the kill is.
#[test]
fn the_results_card_times_thrown_to_killed() {
    let mut game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: 8,
            difficulty: 1,
            seats: 16,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        7,
    );
    let mut log = peck_session::KillLog::default();
    for tick in 1..=180 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        log.merge(game.kill_records().copied());
    }
    let f = super::stats::thrown_to_killed(log.records());
    assert!(f.thrown > 0 && f.killed > 0, "{f:?}");
    let line = finishes_line(log.records()).unwrap();
    eprintln!("{line}");
    assert!(
        line.starts_with(&format!(
            "Killed after a throw: {} of {} · median ",
            f.killed, f.thrown
        )),
        "{line}"
    );
    assert_eq!(finishes_line(&[]), None);
}

/// Round 13: the status line says the score in plain words.
#[test]
fn the_status_line_speaks_plainly() {
    let settings = Settings::default();
    let mut tied = 0;
    first_match(30, 20, &settings, |tick, _, drawn| {
        assert!(
            !drawn.texts.iter().any(|t| t.contains("Level on")),
            "tick {tick}: {:?}",
            drawn.texts
        );
        tied += usize::from(drawn.texts.iter().any(|t| t.starts_with("Tied at 0")));
    });
    assert!(tied > 0, "the audit saw the opening status line");
}

/// Round 13: a held gadget's prompt doesn't sit under the sight all match:
/// over a five-minute first match it shows at most a fifth of the time.
#[test]
fn a_held_gadgets_prompt_leaves_the_sight() {
    let settings = Settings::default();
    let (mut frames, mut held, mut shown) = (0, 0, 0);
    first_match(300, 10, &settings, |_, frame, drawn| {
        frames += 1;
        let gadget = frame
            .breakaway
            .map_or(peck_session::Gadget::None, |b| b.gadget());
        if gadget == peck_session::Gadget::None {
            return;
        }
        held += 1;
        // The short instruction changes when a target comes into reach.
        // Count the centre title, including those opportunities.
        shown += usize::from(drawn.texts.iter().any(|t| {
            t.split_once("  ·  ").is_some_and(|(_, title)| {
                [
                    "HOOK 36 m",
                    "SWINGING",
                    "LASSO 30 m",
                    "LIGHTNING ROD",
                    "HOT EGG",
                ]
                .iter()
                .any(|label| title.starts_with(label))
            })
        }));
    });
    eprintln!("gadget held {held} of {frames} frames, prompt shown {shown}");
    assert!(held > 0, "the first seat picked up a gadget");
    assert!(shown > 0, "the first seat saw a gadget instruction");
    assert!(
        shown * 5 <= frames,
        "prompt on {shown} of {frames} frames (held {held})"
    );
}

#[test]
fn a_newcomers_first_match_stays_inside_the_hud_budget() {
    let settings = Settings::default();
    assert!(settings.newcomer());
    let mut worst = HudLoad::default();
    let mut recap = 0;
    let account = AccountView::default();
    // With the weaker starter this fixture can survive its first 90 seconds.
    // Cover three minutes so the audit still checks a real post-respawn recap.
    first_match_for(180, 20, &settings, &account, |tick, frame, drawn, ctx| {
        if frame.own.dead > 0 {
            return;
        }
        // The death recap's card after a respawn is inside the budget too.
        recap += usize::from(
            hurt::kept_death(ctx, 0)
                .filter(|last| last.id == frame.id)
                .and_then(|last| last.card_opacity(frame.tick))
                .is_some(),
        );
        worst.panels = worst.panels.max(drawn.load.panels);
        worst.world_labels = worst.world_labels.max(drawn.load.world_labels);
        assert!(
            drawn.load.panels <= FIRST_MATCH_PANELS
                && drawn.load.world_labels <= FIRST_MATCH_LABELS
                && drawn.load.overlaps == 0,
            "tick {tick}: {:?}: {:?}",
            drawn.load,
            drawn.texts
        );
    });
    assert!(worst.panels >= 4, "the audit counted the HUD: {worst:?}");
    assert!(recap > 0, "the match showed the death recap's card");
}

/// Round 16: with Run forward latched the gauge says CRUISE, inside the
/// budget, in words the Field guide explains, and gone again once let go.
#[test]
fn the_cruise_tag_stays_inside_the_hud_budget() {
    let glossary = guide::terms()
        .map(|(term, detail)| format!("{term} {detail}"))
        .collect::<String>();
    assert!(glossary.contains("CRUISE"));
    let settings = Settings::default();
    let mut tagged = 0;
    super::TEST_CRUISE.with(|c| c.set(true));
    let account = AccountView::default();
    first_match_for(60, 20, &settings, &account, |tick, frame, drawn, _| {
        if frame.own.dead > 0 || frame.own.kit.foot_ticks > 0 {
            return;
        }
        tagged += usize::from(drawn.texts.iter().any(|t| t == "CRUISE"));
        assert!(
            drawn.load.panels <= FIRST_MATCH_PANELS && drawn.load.overlaps == 0,
            "tick {tick}: {:?}: {:?}",
            drawn.load,
            drawn.texts
        );
    });
    super::TEST_CRUISE.with(|c| c.set(false));
    assert!(tagged > 0, "the gauge showed CRUISE");
    first_match(10, 10, &settings, |_, _, drawn| {
        assert!(!drawn.texts.iter().any(|t| t == "CRUISE"));
    });
}

/// A standard-rules frame on The Coop with one Lightning Rod crate 30 m
/// from the rider at `bearing` degrees from where they look (to the right
/// on screen), and the settings of a rider past their first matches.
pub(super) fn crate_frame(bearing: f32) -> (Snapshot, Settings) {
    let mut game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: 2,
            seats: 4,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        11,
    );
    for tick in 1..=2 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
    }
    let mut frame = game.snapshot(1001).expect("a seat");
    let look = peck_session::Input {
        yaw: frame.own.yaw,
        ..Default::default()
    }
    .direction()
    .with_y(0.)
    .normalize_or_zero();
    let right = glam::Vec3::new(look.z, 0., -look.x);
    let (sin, cos) = bearing.to_radians().sin_cos();
    let at = frame.own.pos + (look * cos + right * sin) * 30.;
    frame
        .arena
        .objects
        .retain(|o| o.kind != peck_session::ObjectKind::Crate);
    frame.arena.objects.push(peck_session::ObjectView {
        velocity: [0; 3],
        life_left: 255,
        id: 9_001,
        kind: peck_session::ObjectKind::Crate,
        livery: 0,
        xyz: peck_session::pack(at.with_y(frame.own.pos.y)),
        yaw: i16::from(peck_session::Gadget::Rod.code()),
    });
    let settings = Settings {
        matches: 20,
        ..Settings::default()
    };
    (frame, settings)
}

pub(super) fn gadget_frame(gadget: peck_session::Gadget) -> Snapshot {
    let (mut s, _) = crate_frame(135.);
    let b = s.breakaway.as_mut().unwrap();
    b.gadget = gadget.code();
    b.uses = gadget.uses();
    s.own.pos = glam::Vec3::ZERO;
    s.own.vel = glam::Vec3::ZERO;
    s.own.crouched = false;
    s.own.yaw = 0;
    s.own.pitch = 0;
    s.own.kit.foot_ticks = 0;
    s.own.hp = 100;
    s.own.dead = 0;
    s.allies.clear();
    s.arena.objects.retain(|o| o.id == 9_001);
    let mut rider = s.own;
    rider.pos = glam::Vec3::Z * 12.;
    s.others = vec![peck_session::Remote::from_rider(2, rider, s.tick)];
    s
}

/// Stable opportunities for sight, timing and binding checks. Run from
/// the same build as the gameplay playback, with the normal HUD renderer.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_gadget_opportunities() -> Result<(), Box<dyn std::error::Error>> {
    use peck_session::Gadget;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for (name, gadget) in [
        ("slow", Gadget::Lasso),
        ("tug", Gadget::Lasso),
        ("pluck", Gadget::Lasso),
        ("anchor", Gadget::Hook),
        ("swing", Gadget::Hook),
        ("egg", Gadget::HotEgg),
        ("rod", Gadget::Rod),
    ] {
        let mut s = gadget_frame(gadget);
        s.arena.objects.clear();
        s.own.vel = glam::Vec3::Z * if name == "tug" { 12. } else { 22. };
        match gadget {
            Gadget::Lasso if name == "pluck" => s.own.vel = glam::Vec3::X * 22.,
            Gadget::HotEgg => s.others[0].xyz = peck_session::pack(glam::Vec3::X * 6.),
            Gadget::Hook => {
                s.own.pos.y = 10.;
                s.own.pitch = -16384;
                if name == "swing" {
                    let b = s.breakaway.as_mut().unwrap();
                    b.hook = Some((peck_session::pack(glam::Vec3::Z * 10.), 1000));
                    b.uses = 0;
                }
            }
            _ => (),
        }
        s.own.kit.slots = [Weapon::Egg, Weapon::Seed, Weapon::Zap]
            .map(|weapon| peck_session::Slot { weapon, ammo: 12 });
        s.own.kit.selected = 3;
        if name == "slow" {
            s.own.vel = glam::Vec3::Z * 4.;
            s.own.prev = peck_session::FIRE;
            s.breakaway.as_mut().unwrap().beam = false;
        }
        for (device, w, h) in [("mouse", 1280, 720), ("pad", 660, 440), ("guest", 330, 220)] {
            let mut settings = Settings {
                matches: 20,
                controller_active: device != "mouse",
                ..Settings::default()
            };
            settings.accessibility.reduce_motion = device != "mouse";
            settings.accessibility.large_hud = device != "mouse";
            let path = format!("gadget-{name}-{device}.png");
            let scores = guest_frame(12.).1;
            let mut shot = hud_shot(&dir, &path, Page::Play, Some(&s), &settings);
            shot.1 = w;
            shot.2 = h;
            shot.3.scores = &scores;
            TEST_GUEST_VIEW.with(|c| c.set(device == "guest"));
            TEST_CAMERA.with(|c| c.set(Some(camera(&s, w as f32 / h as f32))));
            let result = capture_menus(&mut [shot]);
            TEST_CAMERA.with(|c| c.set(None));
            TEST_GUEST_VIEW.with(|c| c.set(false));
            result?;
        }
    }
    Ok(())
}

#[test]
fn legacy_gadget_swaps_require_a_nearby_landed_crate() {
    let (mut frame, settings) = crate_frame(90.);
    frame.version = LOADOUT_VERSION;
    frame.own.kit.slots[2] = peck_session::Slot {
        weapon: Weapon::Zap,
        ammo: 2,
    };
    frame.own.kit.selected = 3;
    let held = peck_session::Gadget::Lasso;
    let b = frame.breakaway.as_mut().unwrap();
    b.gadget = held.code();
    b.uses = 3;
    let at = frame.arena.map.pads()[0].1;
    frame.own.pos = at - glam::Vec3::X * 2.7;
    frame
        .arena
        .objects
        .iter_mut()
        .find(|o| o.id == 9_001)
        .unwrap()
        .xyz = peck_session::pack(at);
    let swap = format!("LIGHTNING ROD CRATE  ·  {} to swap", settings.key(6));
    let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(
        drawn
            .texts
            .iter()
            .any(|t| t.contains("SWAP GADGET") && t.contains("3 LEFT")),
        "{:?}",
        drawn.texts
    );
    assert!(drawn.texts.iter().any(|t| t == "4"));
    assert!(drawn.texts.iter().any(|t| t == "ZAP 2"));
    assert!(drawn.texts.contains(&swap), "{:?}", drawn.texts);
    assert!(!drawn.texts.iter().any(|t| t == held.hint()));

    frame.own.pos = at - glam::Vec3::X * 2.9;
    let far = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(!far.texts.contains(&swap));
    assert!(far.texts.iter().any(|t| t == held.hint()));
    assert!(
        far.texts
            .iter()
            .any(|t| t.contains("LASSO RIDER") && t.contains("3 LEFT"))
    );
    assert!(far.texts.contains(&format!("TAP {}", settings.key(6))));

    frame.own.pos = at - glam::Vec3::X;
    frame
        .arena
        .objects
        .iter_mut()
        .find(|o| o.id == 9_001)
        .unwrap()
        .xyz = peck_session::pack(at + glam::Vec3::Y * 0.12);
    frame
        .arena
        .objects
        .iter_mut()
        .find(|o| o.id == 9_001)
        .unwrap()
        .velocity[1] = -6;
    let falling = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(!falling.texts.contains(&swap));
    assert!(
        falling
            .texts
            .iter()
            .any(|t| t.contains("CRATE") && t.contains("Falling"))
    );

    frame
        .arena
        .objects
        .iter_mut()
        .find(|o| o.id == 9_001)
        .unwrap()
        .xyz = peck_session::pack(at);
    frame
        .arena
        .objects
        .iter_mut()
        .find(|o| o.id == 9_001)
        .unwrap()
        .velocity[1] = 0;
    frame.breakaway.as_mut().unwrap().gadget = 0;
    let empty = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(!empty.texts.contains(&swap));
    assert!(
        empty
            .texts
            .iter()
            .any(|t| t.contains("LIGHTNING ROD CRATE"))
    );

    let b = frame.breakaway.as_mut().unwrap();
    b.gadget = peck_session::Gadget::Hook.code();
    b.uses = 2;
    frame.own.pos = at - glam::Vec3::X * 2.9;
    let hook = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(hook.texts.contains(&format!("HOLD {}", settings.key(6))));
    assert!(
        hook.texts
            .iter()
            .any(|t| t.contains("HOOK WALL") && t.contains("2 LEFT"))
    );
}

#[test]
fn weapon_crate_markers_use_pickup_colours_and_leave_use_for_gadgets() {
    use peck_session::Gadget;
    let (mut frame, settings) = crate_frame(135.);
    frame.version = CRATE_WEAPONS_VERSION;
    let gadget_crate = *frame.arena.objects.iter().find(|o| o.id == 9_001).unwrap();
    let crate_index = frame
        .arena
        .objects
        .iter()
        .position(|o| o.id == 9_001)
        .unwrap();
    let gear = frame.breakaway.as_mut().unwrap();
    gear.gadget = Gadget::Lasso.code();
    gear.uses = 3;
    // Rules 64 object views use crate codes 5–7 for the three weapons.
    for (code, item) in [(5, Item::Egg), (6, Item::Seed), (7, Item::Zap)] {
        let o = &mut frame.arena.objects[crate_index];
        o.yaw = code;
        o.velocity[1] = -6;
        let weapon = item.weapon().unwrap();
        assert_eq!(o.crate_weapon(), Some(weapon));
        let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
        let label = format!("{} WEAPON CRATE", weapon.name().to_uppercase());
        assert!(
            drawn
                .texts
                .iter()
                .any(|t| t.starts_with(&label) && t.contains("Falling")),
            "{:?}",
            drawn.texts
        );
        let [r, g, b] = crate::equipment::pit_color(item);
        let colour = Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8);
        assert!(drawn.shapes.iter().any(|s| {
            matches!(&s.shape, egui::Shape::Path(p) if p.points.len() == 3 && p.fill == colour)
        }));
    }

    // Keep the rider on the course so a TURN IN cue can't take the sight lane.
    let pad = frame.arena.map.pads()[0].1;
    frame.own.pos = pad - glam::Vec3::X * 2.9;
    frame.own.vel = glam::Vec3::ZERO;
    frame.others.clear();
    let near = peck_session::pack(pad - glam::Vec3::X * 1.9);
    let o = &mut frame.arena.objects[crate_index];
    o.xyz = near;
    o.velocity[1] = 0;
    let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(
        !drawn
            .texts
            .iter()
            .any(|t| t.contains("to swap") || t.contains("SWAP GADGET"))
    );
    assert!(drawn.texts.iter().any(|t| t == Gadget::Lasso.hint()));

    frame.arena.objects[crate_index] = peck_session::ObjectView {
        xyz: near,
        ..gadget_crate
    };
    let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(
        drawn
            .texts
            .iter()
            .any(|t| t.starts_with("LIGHTNING ROD GADGET CRATE"))
    );
    assert!(
        !drawn
            .texts
            .iter()
            .any(|t| t.contains("to swap") || t.contains("SWAP GADGET"))
    );
    assert!(drawn.texts.contains(&"TAP Right click".to_owned()));
    assert!(drawn.texts.iter().any(|t| t == Gadget::Lasso.hint()));

    let gear = frame.breakaway.as_mut().unwrap();
    gear.gadget = Gadget::Rod.code();
    gear.uses = 1;
    let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
    assert!(
        drawn
            .texts
            .iter()
            .any(|t| t.contains("CALL EMP") && t.contains("1 LEFT"))
    );
    assert!(drawn.load.world_labels <= FIRST_MATCH_LABELS && drawn.load.overlaps == 0);
}

#[test]
fn the_empty_wheel_points_to_the_pickups_in_the_match_rules() {
    let (mut frame, settings) = crate_frame(90.);
    frame.own.kit = Default::default();
    let cases = [
        (
            CRATE_WEAPONS_VERSION,
            Twists::STANDARD,
            false,
            "Look for a parachute crate",
        ),
        (
            CRATE_WEAPONS_VERSION,
            Twists::default(),
            false,
            "Look for a weapon pad",
        ),
        (
            LOADOUT_VERSION,
            Twists::STANDARD,
            false,
            "Look for a weapon pad",
        ),
        (
            CRATE_WEAPONS_VERSION,
            Twists::STANDARD,
            true,
            "No other weapons collected",
        ),
    ];
    let breakaway = frame.breakaway;
    TEST_EMPTY_WHEEL.with(|flag| flag.set(true));
    let drawn = cases.map(|(version, twists, practice, hint)| {
        frame.version = version;
        frame.twists = twists;
        frame.practice = practice;
        frame.breakaway = breakaway.filter(|_| !practice && twists.breakaway());
        (
            hint,
            draw_with(&frame, &[], &[], &settings, Default::default()),
        )
    });
    TEST_EMPTY_WHEEL.with(|flag| flag.set(false));
    for (hint, drawn) in drawn {
        assert!(
            drawn.texts.iter().any(|t| t.contains(hint)),
            "{:?}",
            drawn.texts
        );
    }
}

/// Round 17: with a crate off screen on each diagonal, its marker's arrow
/// (a triangle in the gadget's colour) never lies over its name.
#[test]
fn an_off_screen_crates_arrow_leaves_its_name_readable() {
    let [r, g, b] = crate::scene::MYSTERY_CRATE;
    let colour = Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8);
    for bearing in [45., 135., 225., 315.] {
        let (frame, settings) = crate_frame(bearing);
        let drawn = draw_with(&frame, &[], &[], &settings, Default::default());
        let mut names = Vec::new();
        let mut arrows = Vec::new();
        fn walk(
            shape: &egui::Shape,
            colour: Color32,
            names: &mut Vec<Rect>,
            arrows: &mut Vec<Rect>,
        ) {
            match shape {
                egui::Shape::Text(t) if t.galley.text().starts_with("MYSTERY CRATE") => {
                    names.push(t.galley.rect.translate(t.pos.to_vec2()));
                }
                egui::Shape::Path(p) if p.points.len() == 3 && p.fill == colour => {
                    arrows.push(Rect::from_points(&p.points));
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, colour, names, arrows)),
                _ => {}
            }
        }
        for clipped in &drawn.shapes {
            walk(&clipped.shape, colour, &mut names, &mut arrows);
        }
        assert_eq!(
            names.len(),
            1,
            "{bearing}°: the crate is named once: {:?}",
            drawn.texts
        );
        if bearing > 90. && bearing < 270. {
            assert_eq!(arrows.len(), 1, "{bearing}°: a crate behind has an arrow");
        }
        for arrow in &arrows {
            assert!(
                !arrow.intersects(names[0]),
                "{bearing}°: the arrow {arrow:?} covers the name {:?}",
                names[0]
            );
        }
    }
}

/// Round 17: crates off screen on the four diagonals, each with its edge
/// marker (`crate-edge-markers-<bearing>.png`).
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_crate_edge_markers -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_crate_edge_markers() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for bearing in [45., 135., 225., 315.] {
        let (frame, settings) = crate_frame(bearing);
        let name = format!("crate-edge-markers-{bearing:03.0}.png");
        TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
        let result =
            capture_menus(&mut [hud_shot(&dir, &name, Page::Play, Some(&frame), &settings)]);
        TEST_CAMERA.with(|c| c.set(None));
        result?;
    }
    Ok(())
}

/// Every word the HUD prints in capitals across a match is a noun the Field
/// guide explains (names of places and riders aside).
#[test]
fn the_field_guide_names_every_hud_noun() {
    let glossary: String = guide::terms()
        .map(|(term, detail)| format!("{term} {detail} "))
        .collect::<String>()
        .to_uppercase();
    let known: Vec<&str> = words(&glossary).collect();
    let mut seen = std::collections::BTreeSet::new();
    for settings in [Settings::default(), {
        let mut veteran = Settings::default();
        veteran.complete_training();
        veteran.matches = 10;
        veteran
    }] {
        first_match(120, 30, &settings, |_, frame, drawn| {
            let names: Vec<String> = std::iter::once(frame.arena.map.title().to_uppercase())
                .chain(crate::garage::COUNCIL.iter().map(|c| c.name.to_uppercase()))
                .collect();
            for text in &drawn.texts {
                if names
                    .iter()
                    .any(|n| text.to_uppercase().contains(n.as_str()))
                {
                    continue;
                }
                for word in words(text) {
                    if word.len() >= 3 && word.chars().all(|c| c.is_ascii_uppercase()) {
                        seen.insert(word.to_owned());
                    }
                }
            }
        });
    }
    let missing: Vec<_> = seen
        .iter()
        .filter(|w| !known.contains(&w.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "HUD words the Field guide never explains: {missing:?}"
    );
    for noun in SPEED_WORDS {
        assert!(known.contains(&noun), "{noun}");
    }
    for medal in peck_session::Medal::ALL {
        let name = medal.name().to_uppercase();
        assert!(glossary.contains(&name), "{name}");
    }
    for gadget in peck_session::Gadget::ALL {
        let name = gadget.name().to_uppercase();
        assert!(glossary.contains(&name), "{name}");
    }
}

/// A capture with no page behind it but the HUD.
fn hud_shot<'a>(
    dir: &std::path::Path,
    name: &str,
    page: Page,
    frame: Option<&'a Snapshot>,
    settings: &Settings,
) -> (std::path::PathBuf, u32, u32, MenuCapture<'a>) {
    (
        dir.join(name),
        1280,
        720,
        MenuCapture {
            next_ride: None,
            replay_available: true,
            lan_role: None,
            rematch: None,
            account: AccountView::default(),
            relays: RelaysView::default(),
            lobby: None,
            page,
            frame,
            scores: &[],
            kills: &[],
            settings: settings.clone(),
            heat: false,
            award: None,
            xp_seconds: 0.,
            now: 0,
            training: Default::default(),
        },
    )
}

/// A newcomer's first-match HUD at a few moments (the file names carry the
/// panel and world-label counts) and the Field guide's HUD tab.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_first_match_hud -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_first_match_hud() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    let mut frames = Vec::new();
    first_match(60, 600, &settings, |tick, frame, drawn| {
        frames.push((tick, frame.clone(), drawn.load));
    });
    for (tick, frame, load) in &frames {
        let name = format!(
            "first-match-hud-{:02}s-{}p-{}l.png",
            tick / peck_session::HZ,
            load.panels,
            load.world_labels
        );
        TEST_CAMERA.with(|c| c.set(Some(camera(frame, 1280. / 720.))));
        let result =
            capture_menus(&mut [hud_shot(&dir, &name, Page::Play, Some(frame), &settings)]);
        TEST_CAMERA.with(|c| c.set(None));
        result?;
    }
    guide::CAPTURE_TAB.with(|t| t.set(guide::Tab::Speed));
    let result = capture_menus(&mut [hud_shot(
        &dir,
        "field-guide-hud.png",
        Page::FieldGuide,
        None,
        &settings,
    )]);
    guide::CAPTURE_TAB.with(|t| t.set(guide::Tab::Ride));
    result
}

/// The riding HUD half a minute into a bot match on each arena built for
/// speed, for its map panel: `SLUG-minimap.png`.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_speed_arena_maps -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_speed_arena_maps() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    for map in ArenaId::ALL {
        if map.spec().is_none() {
            continue;
        }
        let mut game = Game::new(
            Rules {
                map,
                bots: 8,
                difficulty: 2,
                seats: 16,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            11,
        );
        for tick in 1..=30 * peck_session::HZ {
            game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
                .unwrap();
        }
        let frame = game.snapshot(1001).ok_or("no frame")?;
        TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
        let result = capture_menus(&mut [hud_shot(
            &dir,
            &format!("{}-minimap.png", map.slug()),
            Page::Play,
            Some(&frame),
            &settings,
        )]);
        TEST_CAMERA.with(|c| c.set(None));
        result?;
    }
    Ok(())
}

/// Round 16: the riding HUD twenty seconds in with Run forward latched
/// (`cruise-hud.png`), the gauge's CRUISE tag by its m/s.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_cruise_hud -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_cruise_hud() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    let mut frames = Vec::new();
    first_match(20, 1200, &settings, |_, frame, _| {
        frames.push(frame.clone())
    });
    let frame = frames.pop().ok_or("no frame")?;
    TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
    super::TEST_CRUISE.with(|c| c.set(true));
    let result = capture_menus(&mut [hud_shot(
        &dir,
        "cruise-hud.png",
        Page::Play,
        Some(&frame),
        &settings,
    )]);
    super::TEST_CRUISE.with(|c| c.set(false));
    TEST_CAMERA.with(|c| c.set(None));
    result
}

/// The round 12 cues in a first match: the first moment in a wake
/// (`cue-slipstream.png`), the first rival lined up with the beak still up
/// (`cue-joust-lined-up.png`) and the first with it down
/// (`cue-joust-down.png`).
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_rider_cues -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_rider_cues() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    let mut found: [Option<Snapshot>; 3] = Default::default();
    first_match(300, 1, &settings, |_, frame, _| {
        let threats = crate::rider_cues::joust_threats(frame);
        let picks = [
            crate::rider_cues::drafting(frame),
            threats.first().is_some_and(|t| !t.down && t.distance > 9.),
            threats.first().is_some_and(|t| t.down && t.distance > 9.),
        ];
        for (slot, hit) in found.iter_mut().zip(picks) {
            if hit && slot.is_none() {
                *slot = Some(frame.clone());
            }
        }
    });
    for (name, frame) in ["cue-slipstream", "cue-joust-lined-up", "cue-joust-down"]
        .iter()
        .zip(&found)
    {
        let Some(frame) = frame else {
            println!("{name}: not seen");
            continue;
        };
        println!("{name}: tick {}", frame.tick);
        TEST_CAMERA.with(|c| c.set(Some(camera(frame, 1280. / 720.))));
        let result = capture_menus(&mut [hud_shot(
            &dir,
            &format!("{name}.png"),
            Page::Play,
            Some(frame),
            &settings,
        )]);
        TEST_CAMERA.with(|c| c.set(None));
        result?;
    }
    Ok(())
}

/// An invite and a friend request waiting, the invite just in.
pub(super) fn notified() -> AccountView {
    AccountView {
        name: Some("Alex Rider".into()),
        invites: vec![InviteRow {
            from: "Sam".into(),
            code: "KMTRWX".into(),
        }],
        social: SocialView {
            hellos: vec!["Kit".into()],
            ..Default::default()
        },
        notice_age: 1.,
        ..Default::default()
    }
}

/// Through a first match, the in-play notice chip names the invite and never
/// lands on a HUD panel; with the pop-ups off in Settings, it never shows,
/// and six seconds on it has faded.
#[test]
fn the_in_play_notice_chip_stays_clear_of_the_hud() {
    let settings = Settings::default();
    let account = notified();
    let mut frames = 0;
    first_match_for(90, 30, &settings, &account, |tick, _, drawn, ctx| {
        let chip = super::notify::chip_rect(ctx).expect("the chip shows");
        let panels = super::notify::hud_panels(ctx);
        assert!(
            !panels.is_empty(),
            "tick {tick}: the HUD reported its panels"
        );
        for panel in &panels {
            assert!(
                !chip.intersects(*panel),
                "tick {tick}: chip {chip:?} on panel {panel:?}"
            );
        }
        assert!(
            chip.bottom() < 720. * 0.5,
            "tick {tick}: chip {chip:?} too low"
        );
        assert!(
            drawn.texts.iter().any(|t| t.contains("Sam invited you")),
            "{:?}",
            drawn.texts
        );
        frames += 1;
    });
    assert!(frames > 0);
    let mut off = Settings::default();
    off.alerts_in_play = false;
    first_match_for(4, 60, &off, &account, |tick, _, drawn, ctx| {
        assert!(super::notify::chip_rect(ctx).is_none(), "tick {tick}");
        assert!(!drawn.texts.iter().any(|t| t.contains("invited you")));
    });
    let stale = AccountView {
        notice_age: 6.5,
        ..notified()
    };
    first_match_for(4, 60, &settings, &stale, |tick, _, _, ctx| {
        assert!(super::notify::chip_rect(ctx).is_none(), "tick {tick}");
    });
}

/// Through a first match, a weekly challenge chip stays clear of every HUD
/// panel and of the invite chip, high on the screen; with in-play notices
/// off it never shows, and past its three seconds it is gone.
#[test]
fn the_challenge_chip_stays_clear_of_the_hud() {
    let set = |chip: Option<(&str, f32)>| {
        super::TEST_CHALLENGE.with(|c| *c.borrow_mut() = chip.map(|(t, a)| (t.to_owned(), a)))
    };
    let text = "Take Revenge twice  ·  1 / 2";
    set(Some((text, 1.)));
    let settings = Settings::default();
    let mut frames = 0;
    for account in [AccountView::default(), notified()] {
        first_match_for(90, 30, &settings, &account, |tick, _, drawn, ctx| {
            let chip = super::notify::challenge_chip_rect(ctx).expect("the chip shows");
            for panel in &super::notify::hud_panels(ctx) {
                assert!(
                    !chip.intersects(*panel),
                    "tick {tick}: chip {chip:?} on panel {panel:?}"
                );
            }
            if let Some(invite) = super::notify::chip_rect(ctx) {
                assert!(!chip.intersects(invite), "tick {tick}: on the invite chip");
            }
            assert!(
                chip.bottom() < 720. * 0.5,
                "tick {tick}: chip {chip:?} too low"
            );
            assert!(drawn.texts.iter().any(|t| t == text), "{:?}", drawn.texts);
            frames += 1;
        });
    }
    assert!(frames > 0);
    let mut off = Settings::default();
    off.alerts_in_play = false;
    first_match_for(
        4,
        60,
        &off,
        &AccountView::default(),
        |tick, _, drawn, ctx| {
            assert!(
                super::notify::challenge_chip_rect(ctx).is_none(),
                "tick {tick}"
            );
            assert!(!drawn.texts.iter().any(|t| t == text));
        },
    );
    set(Some((text, crate::challenge_live::CHIP_SECONDS + 0.1)));
    first_match_for(
        4,
        60,
        &settings,
        &AccountView::default(),
        |tick, _, _, ctx| {
            assert!(
                super::notify::challenge_chip_rect(ctx).is_none(),
                "tick {tick}"
            );
        },
    );
    set(None);
}

/// A challenge chip over a live first-match HUD: `challenge-chip.png`.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_challenge_chip -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_challenge_chip() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    let mut frame = None;
    first_match(20, 1200, &settings, |_, f, _| frame = Some(f.clone()));
    let frame = frame.ok_or("no frame")?;
    super::TEST_CHALLENGE.with(|c| {
        *c.borrow_mut() = Some(("Take Revenge twice  ·  Done  ·  +125 XP".to_owned(), 1.))
    });
    TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
    let result = capture_menus(&mut [hud_shot(
        &dir,
        "challenge-chip.png",
        Page::Play,
        Some(&frame),
        &settings,
    )]);
    TEST_CAMERA.with(|c| c.set(None));
    super::TEST_CHALLENGE.with(|c| *c.borrow_mut() = None);
    result
}

/// The notice chip over a live first-match HUD: `notify-in-play.png` (and
/// earlier moments as `notify-in-play-N.png`).
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_notify_in_play -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_notify_in_play() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let settings = Settings::default();
    let mut frames = Vec::new();
    first_match_for(
        30,
        300,
        &settings,
        &notified(),
        |tick, frame, drawn, ctx| {
            let chip = super::notify::chip_rect(ctx);
            let panels = super::notify::hud_panels(ctx);
            println!(
                "tick {tick}: chip {chip:?}, {} panels, {:?}",
                panels.len(),
                drawn.load
            );
            frames.push(frame.clone());
        },
    );
    for (i, frame) in frames.iter().enumerate() {
        let name = if i + 1 == frames.len() {
            "notify-in-play.png".to_owned()
        } else {
            format!("notify-in-play-{i}.png")
        };
        let mut shot = hud_shot(&dir, &name, Page::Play, Some(frame), &settings);
        shot.3.account = notified();
        TEST_CAMERA.with(|c| c.set(Some(camera(frame, 1280. / 720.))));
        let result = capture_menus(&mut [shot]);
        TEST_CAMERA.with(|c| c.set(None));
        result?;
    }
    Ok(())
}

/// The first death in the audit's standard match: who went down and when,
/// with the rules to replay the match up to it from the same seed.
fn first_death() -> (Rules, u64, u32) {
    let (bots, difficulty) = Settings::default().ride_field();
    first_death_by((bots, difficulty), |_| true)
}

/// [`first_death`] by the first frag that `how` picks.
fn first_death_by(
    (bots, difficulty): (u8, u8),
    how: impl Fn(&KillRecord) -> bool,
) -> (Rules, u64, u32) {
    let rules = Rules {
        map: ArenaId::Coop,
        bots: bots + 1,
        difficulty,
        seats: 16,
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 11);
    for tick in 1..=300 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        if let Some(death) = game
            .kill_records()
            .find(|r| r.tick == tick && r.is_frag() && r.killer != r.victim && how(r))
        {
            return (rules, death.victim, tick);
        }
    }
    panic!("nobody went down in five minutes");
}

/// The standings and kill records a death frame was drawn with.
type DeathField = (Vec<ScoreEntry>, Vec<KillRecord>);

/// The death recap's frames at `size`: the last 4 s of a life (for the
/// recap's tally), then the first frames down. Returns the last frame
/// down's drawing, its context, the frame and its [`DeathField`].
fn death_frames(size: (f32, f32)) -> (Drawn, egui::Context, Snapshot, DeathField) {
    death_frames_with(size, &Settings::default())
}

/// [`death_frames`] drawn with `settings`.
fn death_frames_with(
    size: (f32, f32),
    settings: &Settings,
) -> (Drawn, egui::Context, Snapshot, DeathField) {
    // A shot, as the recap's tips expect: from rules v70 bots fire only
    // ahead, and the default field's first death is a joust.
    let (bots, difficulty) = Settings::default().ride_field();
    let (rules, victim, death) = first_death_by((bots, difficulty), |r| r.weapon != Weapon::Peck);
    let mut game = Game::new(rules, 11);
    let mut log = peck_session::KillLog::default();
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
    let ctx = audit_context();
    MATCH_CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    AUDIT_SCREEN.with(|s| s.set(size));
    let mut last = None;
    for tick in 1..=death + 2 {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        log.merge(game.kill_records().copied());
        if tick + 4 * peck_session::HZ < death || (tick < death && tick % 2 == 1) {
            continue;
        }
        let Some(frame) = game.snapshot(victim) else {
            continue;
        };
        let scores: Vec<_> = game.scores().collect();
        let drawn = draw_for(
            &frame,
            &scores,
            log.records(),
            settings,
            Default::default(),
            AccountView::default(),
        )
        .0;
        if frame.own.dead > 0 {
            last = Some((drawn, frame, (scores, log.records().to_vec())));
        }
    }
    AUDIT_SCREEN.with(|s| s.set((1280., 720.)));
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
    let (drawn, frame, field) = last.expect("the rider went down");
    (drawn, ctx, frame, field)
}

/// Round 16: while down, the recap card says who, with what, how fast and
/// from how far; your speed; the last 3 s of damage; and a tip. At
/// 1280×720 and 660×440 it stays on screen, clear of every other panel, and
/// no world label paints over it.
#[test]
fn the_death_recap_fits_the_hud_at_two_sizes() {
    const TIPS: [&str; 6] = ["trot", "redline", "faster", "crossfire", "cover", "Outride"];
    for size in [(1280., 720.), (660., 440.)] {
        let (drawn, ctx, frame, _) = death_frames(size);
        let texts = &drawn.texts;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        assert!(
            texts
                .iter()
                .any(|t| t.contains(" m/s  ·  ") && t.ends_with(" m")),
            "{size:?}: the killer's speed and range: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.starts_with("You: ") && t.contains("m/s")),
            "{size:?}: your speed: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t == "Damage in the last 3 s"),
            "{size:?}: the damage rows: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|t| t.ends_with('.') && TIPS.iter().any(|w| t.contains(w))),
            "{size:?}: a tip: {texts:?}"
        );
        assert_eq!(drawn.load.overlaps, 0, "{size:?}: {:?}", drawn.load);
        let panels = super::notify::hud_panels(&ctx);
        assert!(panels.len() >= 2, "{size:?}: {panels:?}");
        for (i, a) in panels.iter().enumerate() {
            assert!(
                screen.expand(0.5).contains_rect(*a),
                "{size:?}: panel {a:?} off screen"
            );
            for b in &panels[i + 1..] {
                let both = a.intersect(*b);
                assert!(
                    !(both.is_positive() && both.area() > 1.),
                    "{size:?} tick {}: panels {a:?} and {b:?} overlap",
                    frame.tick
                );
            }
        }
    }
}

/// The font size of `text` as painted in `drawn`.
fn font_size(drawn: &Drawn, text: &str) -> Option<f32> {
    fn walk(shape: &egui::Shape, text: &str, out: &mut Option<f32>) {
        match shape {
            egui::Shape::Text(t) if t.galley.text() == text => {
                *out = t.galley.job.sections.first().map(|s| s.format.font_id.size);
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, text, out)),
            _ => {}
        }
    }
    let mut out = None;
    for clipped in &drawn.shapes {
        walk(&clipped.shape, text, &mut out);
    }
    out
}

/// Round 18: Larger match HUD sets the death recap at the menu text size
/// (never below Large); without it the recap stands still whatever the
/// size. At Huge, the recap still fits the HUD at both sizes.
#[test]
fn larger_match_hud_sets_the_death_recap_at_the_text_size() {
    const LINE: &str = "Damage in the last 3 s";
    let size_at = |large_hud: bool, text: TextSize, size: (f32, f32)| {
        let mut s = Settings::default();
        s.accessibility.large_hud = large_hud;
        s.accessibility.text_size = text;
        let (drawn, ctx, ..) = death_frames_with(size, &s);
        (
            font_size(&drawn, LINE).expect("the damage rows"),
            drawn,
            ctx,
        )
    };
    let plain = size_at(false, TextSize::Standard, (1280., 720.)).0;
    assert_eq!(plain, size_at(false, TextSize::Huge, (1280., 720.)).0);
    let large = size_at(true, TextSize::Standard, (1280., 720.)).0;
    let huge = size_at(true, TextSize::Huge, (1280., 720.)).0;
    let k = TextSize::Huge.factor() / TextSize::Large.factor();
    assert!((huge - large * k).abs() < 0.01, "{large} → {huge}");
    for size in [(1280., 720.), (660., 440.)] {
        let (_, drawn, ctx) = size_at(true, TextSize::Huge, size);
        assert_eq!(drawn.load.overlaps, 0, "{size:?}: {:?}", drawn.load);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let panels = super::notify::hud_panels(&ctx);
        for (i, a) in panels.iter().enumerate() {
            assert!(
                screen.expand(0.5).contains_rect(*a),
                "{size:?}: {a:?} off screen"
            );
            for b in &panels[i + 1..] {
                let both = a.intersect(*b);
                assert!(
                    !(both.is_positive() && both.area() > 1.),
                    "{size:?}: panels {a:?} and {b:?} overlap"
                );
            }
        }
    }
}

/// The death recap in a standard match: `death-recap.png` (1280×720) and
/// `death-recap-small.png` (660×440).
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_death_recap -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_death_recap() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut large = Settings::default();
    large.accessibility.large_hud = true;
    large.accessibility.text_size = TextSize::Huge;
    for (name, size, settings) in [
        ("death-recap.png", (1280u32, 720u32), Settings::default()),
        ("death-recap-small.png", (660, 440), Settings::default()),
        // Round 18: Larger match HUD with Huge text.
        ("death-recap-large-huge.png", (1280, 720), large.clone()),
        (
            "death-recap-large-huge-small.png",
            (660, 440),
            large.clone(),
        ),
    ] {
        let (_, ctx, frame, (scores, kills)) =
            death_frames_with((size.0 as f32, size.1 as f32), &settings);
        let mut shot = hud_shot(&dir, name, Page::Play, Some(&frame), &settings);
        shot.3.scores = &scores;
        shot.3.kills = &kills;
        (shot.1, shot.2) = size;
        // The capture paints in its own context: carry the tally over.
        let tally = ctx.data(|d| d.get_temp::<super::hurt::Tally>(super::hurt::tally_id(0)));
        TEST_TALLY.with(|t| *t.borrow_mut() = tally);
        TEST_CAMERA.with(|c| c.set(Some(camera(&frame, size.0 as f32 / size.1 as f32))));
        let result = capture_menus(&mut [shot]);
        TEST_CAMERA.with(|c| c.set(None));
        TEST_TALLY.with(|t| *t.borrow_mut() = None);
        result?;
    }
    Ok(())
}

/// One painted text and where its ink lands.
struct Inked {
    text: String,
    ink: Rect,
}

fn inked(shape: &egui::Shape, out: &mut Vec<Inked>) {
    match shape {
        egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
            let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
            if ink.is_positive() {
                out.push(Inked {
                    text: t.galley.text().to_owned(),
                    ink,
                });
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| inked(s, out)),
        _ => {}
    }
}

/// A couch guest's HUD for `hud`, drawn in the lower of two stacked parts
/// `size` big, at the scale the split view gives it: the texts and the part.
fn draw_guest(ctx: &egui::Context, size: (f32, f32), hud: &GuestHud) -> (Vec<Inked>, Rect) {
    let part = Rect::from_min_size(pos2(0., size.1), vec2(size.0, size.1));
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1 * 2.));
    let scale = interface_scale(part.size(), false) * 1.4;
    let out = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| super::split_hud::guest_hud(ui, part, hud, scale),
    );
    let mut texts = Vec::new();
    for clipped in &out.shapes {
        inked(&clipped.shape, &mut texts);
    }
    (texts, part)
}

pub(super) fn slow_frame(slot: u8) -> Snapshot {
    let (mut s, _) = guest_frame(4.);
    // The "trot to fire" feedback is for riders with nothing that fires slowly;
    // from v68 that is a carried weapon, never the starter.
    s.version = peck_session::WEAPONS_VERSION - 1;
    s.own.kit.slots = [Weapon::Egg, Weapon::Seed, Weapon::Zap]
        .map(|weapon| peck_session::Slot { weapon, ammo: 12 });
    s.own.kit.selected = slot;
    s.own.prev = peck_session::FIRE;
    s.own.recharge = 0;
    s.own.overheat = 0;
    s.own.kit.charge = 0;
    s.couched = false;
    s.arena.objects.clear();
    s
}

#[test]
fn a_slow_trigger_explains_all_slots_in_a_solo_or_guest_view() {
    let settings = Settings {
        matches: 20,
        ..Default::default()
    };
    let hint = format!("TROT TO FIRE · {:.0} m/s", peck_session::PULSE_SPEED);
    for slot in 0..4 {
        let s = slow_frame(slot);
        for size in [(660., 440.), (1280., 720.)] {
            let before = AUDIT_SCREEN.with(|screen| screen.replace(size));
            let drawn = draw_with(&s, &[], &[], &settings, Default::default());
            AUDIT_SCREEN.with(|screen| screen.set(before));
            assert!(!drawn.texts.iter().any(|t| t == "READY"), "slot {slot}");
            let mark = ink_of(&drawn, &hint).expect("trigger feedback");
            for label in lettered(&drawn) {
                assert!(
                    label.text == hint || !mark.intersects(label.ink),
                    "{slot} at {size:?} meets {}",
                    label.text
                );
            }
        }
        let hud = GuestHud {
            number: 2,
            frame: Some(s),
            scores: guest_frame(4.).1,
            ..Default::default()
        };
        for size in [(330., 220.), (540., 324.), (640., 360.)] {
            let (texts, part) = draw_guest(&audit_context(), size, &hud);
            assert!(
                texts.iter().any(|t| t.text == hint),
                "slot {slot} at {size:?}"
            );
            let faults = guest_faults(&texts, part);
            assert!(faults.is_empty(), "{slot} at {size:?}: {faults:?}");
        }
    }
}

#[test]
fn looking_sideways_with_a_full_inventory_keeps_the_travel_caption_visible() {
    let mut s = gadget_frame(peck_session::Gadget::Lasso);
    s.own.kit.slots = [Weapon::Egg, Weapon::Seed, Weapon::Zap]
        .map(|weapon| peck_session::Slot { weapon, ammo: 12 });
    s.own.kit.selected = 3;
    s.arena.objects.clear();
    for controller_active in [false, true] {
        let mut settings = Settings {
            controller_active,
            matches: 20,
            ..Settings::default()
        };
        settings.accessibility.large_hud = true;
        settings.accessibility.reduce_motion = true;
        for size in [(660., 440.), (800., 600.), (960., 540.), (1280., 720.)] {
            for travel in [glam::Vec3::X, glam::Vec3::NEG_X, glam::Vec3::NEG_Z] {
                s.own.vel = travel * 22.;
                let before = AUDIT_SCREEN.with(|screen| screen.replace(size));
                let drawn = draw_with(&s, &[], &[], &settings, Default::default());
                AUDIT_SCREEN.with(|screen| screen.set(before));
                let caption = ink_of(&drawn, "BIRD").expect("heading shows actual travel");
                assert!(
                    drawn
                        .texts
                        .iter()
                        .any(|text| text.contains("LASSO · PLUCK"))
                );
                for other in lettered(&drawn) {
                    assert!(
                        other.text == "BIRD" || !caption.intersects(other.ink),
                        "{size:?} pad={controller_active} {travel:?}: {caption:?} meets {} {:?}",
                        other.text,
                        other.ink
                    );
                }
            }
        }
    }
}

#[test]
fn slot_hints_use_each_riders_own_pad_and_cycle_binding() {
    use crate::controls::{CYCLE_WEAPON, THIRD_PICKUP};
    use gilrs::Button;
    let (mut frame, mut settings) = crate_frame(135.);
    frame.own.kit.slots = [Weapon::Egg, Weapon::Seed, Weapon::Zap]
        .map(|weapon| peck_session::Slot { weapon, ammo: 12 });
    frame.own.kit.selected = 3;
    let player =
        |settings: &Settings| draw_with(&frame, &[], &[], settings, Default::default()).texts;
    let mouse = player(&settings);
    assert!(mouse.iter().any(|label| label == "4"));
    settings.controller_active = true;
    let pad = player(&settings);
    assert!(pad.iter().any(|label| label == "Y cycle"));
    assert!(!pad.iter().any(|label| label == "Unbound"));
    let mut guest = GuestHud {
        number: 2,
        frame: Some(frame),
        scores: guest_frame(12.).1,
        ..Default::default()
    };
    let ctx = audit_context();
    // Move cycle to D-pad left, then give Y to the fourth slot.
    for (action, button, expected) in [
        (CYCLE_WEAPON, Button::DPadLeft, "D-left cycle"),
        (THIRD_PICKUP, Button::North, "Y"),
    ] {
        guest.bindings.assign(action, button);
        for size in [(330., 220.), (400., 300.), (540., 324.), (640., 360.)] {
            let (text, part) = draw_guest(&ctx, size, &guest);
            assert!(
                text.iter().any(|line| line.text == expected),
                "{expected:?}"
            );
            assert!(!text.iter().any(|line| line.text == "Unbound"));
            let faults = guest_faults(&text, part);
            assert!(faults.is_empty(), "{size:?}: {faults:?}");
        }
    }
}

/// Every text lies inside the part, none on another, and the frame speaks
/// one speed vocabulary.
fn guest_faults(texts: &[Inked], part: Rect) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in texts.iter().enumerate() {
        if !part.expand(0.75).contains_rect(a.ink) {
            out.push(format!("\"{}\" runs out of the part: {:?}", a.text, a.ink));
        }
        for b in &texts[i + 1..] {
            let both = a.ink.intersect(b.ink);
            if both.is_positive()
                && both.area() > 1.
                && !shadow_pair(&a.text, &b.text, a.ink, b.ink)
            {
                out.push(format!("\"{}\" overlaps \"{}\"", a.text, b.text));
            }
        }
    }
    let all: Vec<&str> = texts.iter().flat_map(|t| words(&t.text)).collect();
    let bands = SPEED_WORDS.iter().any(|w| all.contains(w));
    if bands && TIER_WORDS.iter().any(|w| all.contains(w)) {
        out.push(format!("speed bands and laser tiers together: {all:?}"));
    }
    out
}

/// A standard match's frame from the first seat, riding at `speed` m/s
/// straight down +Z, its rivals stood well behind.
pub(super) fn guest_frame(speed: f32) -> (Snapshot, Vec<ScoreEntry>) {
    let mut game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: 3,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        4,
    );
    for tick in 1..=30 {
        game.tick(Time::at_tick(tick, peck_session::HZ).unwrap())
            .unwrap();
    }
    let mut s = game.snapshot(1001).unwrap();
    s.own.yaw = 0;
    s.own.pitch = 0;
    s.own.vel = glam::Vec3::Z * speed;
    s.own.grounded = true;
    if let Some(b) = s.breakaway.as_mut() {
        b.beam = speed >= peck_session::BEAM_SPEED;
    }
    for (i, o) in s.others.iter_mut().enumerate() {
        o.xyz = peck_session::pack(s.own.pos - glam::Vec3::Z * (60. + 5. * i as f32));
        o.speed = 0;
    }
    (s, game.scores().collect())
}

/// Round 18: a couch guest rides with the speed-kills HUD. In 540×324 and
/// 640×360 parts: a rival at 25 m/s lined up with the beak down reads
/// "JOUST"; the guest at 22 m/s reads GALLOP and DMG; pinned to a wall, how
/// to back off; killed by a laser, the guest's own recap says who, how fast
/// and from how far. Every text lies inside the part and clear of the others.
#[test]
fn a_couch_guest_rides_with_the_speed_kills_hud() {
    // From rules v70 bots fire only ahead, and a newcomer's Rookies seldom
    // hold a beam on each other long enough: a Club field has the laser kill.
    let (rules, victim, death) = first_death_by((5, 1), |r| r.weapon == Weapon::Laser);
    for size in [(540., 324.), (640., 360.)] {
        let ctx = audit_context();
        // A rival 12 m ahead at 25 m/s, coming at the guest, beak down.
        let (mut s, scores) = guest_frame(10.);
        let rival = &mut s.others[0];
        rival.xyz = peck_session::pack(s.own.pos + glam::Vec3::Z * 12.);
        rival.yaw = i16::MIN;
        rival.heading = i16::MIN;
        rival.speed = 25 * 7;
        rival.mounted = true;
        rival.hp = 100;
        rival.motion = peck_session::RideMotion::new(false, true, false).with_couch();
        s.couched = true;
        let hud = GuestHud {
            number: 2,
            frame: Some(s),
            scores: scores.clone(),
            ..Default::default()
        };
        let (texts, part) = draw_guest(&ctx, size, &hud);
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert!(
            said.iter().any(|t| t.contains("JOUST")),
            "{size:?}: {said:?}"
        );
        assert!(said.contains(&"BEAK DOWN"), "{size:?}: {said:?}");
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
        // At a gallop: the band and the damage a hit lands.
        let (s, scores) = guest_frame(22.);
        let hud = GuestHud {
            number: 2,
            frame: Some(s),
            scores,
            cruise: true,
            ..Default::default()
        };
        let (texts, part) = draw_guest(&ctx, size, &hud);
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert!(said.contains(&"GALLOP"), "{size:?}: {said:?}");
        assert!(said.iter().any(|t| t.contains("DMG")), "{size:?}: {said:?}");
        assert!(said.contains(&"CRUISE"), "{size:?}: {said:?}");
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
        // Pinned against a wall: how to back off.
        let (s, _) = guest_frame(0.);
        let hud = GuestHud {
            number: 3,
            frame: Some(s),
            wall_wedged: true,
            ..Default::default()
        };
        let (texts, part) = draw_guest(&ctx, size, &hud);
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert!(
            said.contains(&"Stick back · Back off the wall"),
            "{size:?}: {said:?}"
        );
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
        // Down to a laser: the last 4 s of the life, then the recap.
        let mut game = Game::new(rules, 11);
        let mut log = peck_session::KillLog::default();
        let mut last = None;
        for tick in 1..=death + 2 {
            game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
                .unwrap();
            log.merge(game.kill_records().copied());
            if tick + 4 * peck_session::HZ < death || (tick < death && tick % 2 == 1) {
                continue;
            }
            let Some(frame) = game.snapshot(victim) else {
                continue;
            };
            let down = frame.own.dead > 0;
            let hud = GuestHud {
                number: 2,
                frame: Some(frame),
                scores: game.scores().collect(),
                kills: log.records().to_vec(),
                ..Default::default()
            };
            let drawn = draw_guest(&ctx, size, &hud);
            if down {
                last = Some(drawn);
            }
        }
        let (texts, part) = last.expect("the guest went down");
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert!(
            said.iter().any(|t| t.contains("Laser eyes at ")
                && t.contains(" m/s  ·  ")
                && t.ends_with(" m")),
            "{size:?}: the recap's how line: {said:?}"
        );
        assert!(
            said.iter().any(|t| t.starts_with("You: ")),
            "{size:?}: {said:?}"
        );
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
        // The guest's tally is their own, not the main player's.
        assert!(
            ctx.data(|d| d.get_temp::<super::hurt::Tally>(super::hurt::tally_id(0)))
                .is_none()
        );
        assert!(
            ctx.data(|d| d.get_temp::<super::hurt::Tally>(super::hurt::tally_id(1)))
                .is_some()
        );
    }
}

/// A standard match's frame from the first seat, `age` ticks after it
/// fragged (or with `unseat`, threw) its first rival at `speed` m/s with
/// the egg launcher: the frame, the standings and the feed.
fn frag_frame(speed: f32, age: u32, unseat: bool) -> (Snapshot, Vec<ScoreEntry>, Vec<KillRecord>) {
    let (mut s, scores) = guest_frame(speed);
    let tick = s.tick;
    let victim = s.others[0];
    let record = KillRecord {
        seq: 1,
        tick,
        killer: s.id,
        victim: victim.id,
        killer_rider: peck_session::Appearance::unpack(s.own.livery).rider as u8,
        victim_rider: peck_session::Appearance::unpack(victim.livery).rider as u8,
        weapon: Weapon::Egg,
        flags: if unseat {
            peck_session::kill_flags::UNSEAT
        } else {
            0
        },
        speed: (speed * 10.) as u16,
        distance: 180,
    };
    if unseat {
        s.last_unseat = tick;
    } else {
        s.last_frag = peck_session::FragAward { tick, points: 1 };
    }
    s.own.confirmed_hit = tick;
    s.tick = tick + age;
    (s, scores, vec![record])
}

/// One painted text: what, where its ink lands, and in what font.
struct Lettered {
    text: String,
    ink: Rect,
    font: FontId,
}

fn lettered(drawn: &Drawn) -> Vec<Lettered> {
    fn walk(shape: &egui::Shape, out: &mut Vec<Lettered>) {
        match shape {
            egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
                if let Some(section) = t.galley.job.sections.first()
                    && ink.is_positive()
                {
                    out.push(Lettered {
                        text: t.galley.text().to_owned(),
                        ink,
                        font: section.format.font_id.clone(),
                    });
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    for clipped in &drawn.shapes {
        walk(&clipped.shape, &mut out);
    }
    out
}

fn display(font: &FontId) -> bool {
    font.family == FontFamily::Name("Display".into())
}

/// A drop shadow: the same text, a few points off.
fn shadow_pair(a: &str, b: &str, a_ink: Rect, b_ink: Rect) -> bool {
    a == b && (a_ink.min - b_ink.min).length() <= 4.5
}

/// Texts in `of` that overlap any other text, drop shadows aside.
fn overlaps_of(texts: &[Lettered], of: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            if !(of.contains(&a.text.as_str()) || of.contains(&b.text.as_str()))
                || shadow_pair(&a.text, &b.text, a.ink, b.ink)
            {
                continue;
            }
            let both = a.ink.intersect(b.ink);
            if both.is_positive() && both.area() > 1. {
                out.push(format!("\"{}\" overlaps \"{}\"", a.text, b.text));
            }
        }
    }
    out
}

/// Round 19: an ordinary frag reads as the main scoring event. At a trot,
/// five ticks on, a display-font FRAG at least 30 pt × scale, larger than
/// the pickup notice showing at the same moment, the victim and weapon on
/// the banner under it, and none of it on other HUD text; at a gallop one
/// word, GALLOP KILL, and no separate FRAG; an unseat keeps its small mint
/// UNSEATED. At every text size, with and without Larger match HUD.
#[test]
fn an_ordinary_frag_gets_a_display_word_bigger_than_the_pickup_note() {
    const PICKUP: &str = "Egg Launcher  +1 ammo";
    TEST_PICKUP.with(|p| p.set(Some(PICKUP)));
    let trot = peck_session::SpeedBand::TROT + 1.;
    for large_hud in [false, true] {
        for text_size in [
            TextSize::Standard,
            TextSize::Large,
            TextSize::Largest,
            TextSize::Huge,
        ] {
            let mut settings = Settings::default();
            settings.accessibility.large_hud = large_hud;
            settings.accessibility.text_size = text_size;
            let at = format!("{text_size:?}, large HUD {large_hud}");
            let (s, scores, kills) = frag_frame(trot, 5, false);
            let drawn = draw_with(&s, &scores, &kills, &settings, Default::default());
            let scale = TEST_LAST_SCALE.with(std::cell::Cell::get);
            let texts = lettered(&drawn);
            let word = texts
                .iter()
                .find(|t| t.text == super::banner_word() && display(&t.font))
                .unwrap_or_else(|| panic!("{at}: no FRAG word: {:?}", drawn.texts));
            assert!(
                word.font.size >= 30. * scale,
                "{at}: FRAG at {} pt, scale {scale}",
                word.font.size
            );
            let pickup = texts
                .iter()
                .find(|t| t.text == PICKUP)
                .unwrap_or_else(|| panic!("{at}: no pickup notice: {:?}", drawn.texts));
            assert!(
                pickup.font.size < word.font.size && pickup.ink.height() < word.ink.height(),
                "{at}: pickup {} pt against FRAG {} pt",
                pickup.font.size,
                word.font.size
            );
            let banner = texts
                .iter()
                .find(|t| t.text.ends_with("  ·  Egg Launcher"))
                .unwrap_or_else(|| panic!("{at}: no victim banner: {:?}", drawn.texts));
            assert!(
                banner.ink.top() > word.ink.bottom(),
                "{at}: banner under the word"
            );
            assert!(
                !banner.text.starts_with(super::banner_word()),
                "{at}: {}",
                banner.text
            );
            let ours = [super::banner_word(), banner.text.as_str()];
            assert_eq!(overlaps_of(&texts, &ours), Vec::<String>::new(), "{at}");

            // At a gallop: one word.
            let (s, scores, kills) = frag_frame(peck_session::SpeedBand::GALLOP + 1., 5, false);
            let drawn = draw_with(&s, &scores, &kills, &settings, Default::default());
            let texts = lettered(&drawn);
            assert!(
                texts
                    .iter()
                    .any(|t| t.text == "GALLOP KILL" && display(&t.font)),
                "{at}: {:?}",
                drawn.texts
            );
            assert!(
                !texts.iter().any(|t| t.text == super::banner_word()),
                "{at}: a separate FRAG at a gallop: {:?}",
                drawn.texts
            );
            assert_eq!(
                overlaps_of(&texts, &["GALLOP KILL"]),
                Vec::<String>::new(),
                "{at}"
            );

            // An unseat: UNSEATED, small, in the body font, and no word.
            let (s, scores, kills) = frag_frame(trot, 5, true);
            let drawn = draw_with(&s, &scores, &kills, &settings, Default::default());
            let texts = lettered(&drawn);
            let unseated = texts
                .iter()
                .find(|t| t.text == "UNSEATED")
                .unwrap_or_else(|| panic!("{at}: {:?}", drawn.texts));
            assert!(
                !display(&unseated.font) && unseated.font.size < 30. * scale,
                "{at}"
            );
            assert!(
                !texts.iter().any(|t| t.text == super::banner_word()),
                "{at}"
            );
            assert_eq!(
                overlaps_of(&texts, &["UNSEATED"]),
                Vec::<String>::new(),
                "{at}"
            );
        }
    }
    TEST_PICKUP.with(|p| p.set(None));
}

/// Reduce combat flashes and Reduce motion keep the word from popping: it
/// shows at its resting size from the first tick.
#[test]
fn a_calm_hud_shows_the_frag_word_without_the_pop() {
    let trot = peck_session::SpeedBand::TROT + 1.;
    let size = |settings: &Settings| {
        let (s, scores, kills) = frag_frame(trot, 1, false);
        let drawn = draw_with(&s, &scores, &kills, settings, Default::default());
        let scale = TEST_LAST_SCALE.with(std::cell::Cell::get);
        let word = lettered(&drawn)
            .into_iter()
            .find(|t| t.text == super::banner_word() && display(&t.font))
            .expect("the word");
        word.font.size / scale
    };
    let lively = size(&Settings::default());
    assert!(lively > super::play_hud::FRAG_WORD + 1., "{lively}");
    let calm: [fn(&mut Settings); 2] = [
        |s| s.accessibility.reduce_flashes = true,
        |s| s.accessibility.reduce_motion = true,
    ];
    for calm in calm {
        let mut settings = Settings::default();
        calm(&mut settings);
        let still = size(&settings);
        assert!((still - super::play_hud::FRAG_WORD).abs() < 0.01, "{still}");
    }
}

/// A couch guest's part gets the same frag word, X and victim line, scaled
/// to the part, and its UNSEATED; every text stays in the part and clear
/// of the others.
#[test]
fn a_couch_guest_sees_its_own_frag_word() {
    let trot = peck_session::SpeedBand::TROT + 1.;
    for size in [(540., 324.), (640., 360.)] {
        let ctx = audit_context();
        for (speed, unseat, word) in [
            (trot, false, super::banner_word()),
            (peck_session::SpeedBand::GALLOP + 1., false, "GALLOP KILL"),
            (trot, true, "UNSEATED"),
        ] {
            let (s, scores, kills) = frag_frame(speed, 5, unseat);
            let hud = GuestHud {
                number: 2,
                frame: Some(s),
                scores,
                kills,
                ..Default::default()
            };
            let (texts, part) = draw_guest(&ctx, size, &hud);
            let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
            assert!(said.contains(&word), "{size:?}: {said:?}");
            if word != super::banner_word() {
                assert!(!said.contains(&super::banner_word()), "{size:?}: {said:?}");
            }
            if !unseat {
                assert!(
                    said.iter().any(|t| t.ends_with("  ·  Egg Launcher")),
                    "{size:?}: {said:?}"
                );
            }
            assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
        }
    }
}

/// Round 19: a frag at a trot, a gallop and an unseat, five ticks on, at
/// Standard and Larger match HUD, with a pickup notice showing:
/// `frag-banner-{trot,gallop,unseat}-{standard,large}.png`.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_frag_banner -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_frag_banner() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    TEST_PICKUP.with(|p| p.set(Some("Egg Launcher  +1 ammo")));
    let trot = peck_session::SpeedBand::TROT + 1.;
    let mut result = Ok(());
    for (hud, large_hud) in [("standard", false), ("large", true)] {
        let mut settings = Settings::default();
        settings.accessibility.large_hud = large_hud;
        for (kind, speed, unseat) in [
            ("trot", trot, false),
            ("gallop", peck_session::SpeedBand::GALLOP + 1., false),
            ("unseat", trot, true),
        ] {
            let (frame, scores, kills) = frag_frame(speed, 5, unseat);
            let name = format!("frag-banner-{kind}-{hud}.png");
            let mut shot = hud_shot(&dir, &name, Page::Play, Some(&frame), &settings);
            shot.3.scores = &scores;
            shot.3.kills = &kills;
            TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
            result = capture_menus(&mut [shot]);
            TEST_CAMERA.with(|c| c.set(None));
            if result.is_err() {
                break;
            }
        }
    }
    TEST_PICKUP.with(|p| p.set(None));
    result
}

/// Round 20: the frames of [`first_death`]'s rider from 4 s before the
/// death to `after` ticks past the respawn, drawn at `size` with
/// `settings` (the Tab board held open with `scoreboard`). Back on the
/// grid the rider holds fire, unless `fire_at` ticks after the respawn.
/// Returns the last frame's drawing, its context, the frame and its
/// [`DeathField`].
fn after_death_frames(
    size: (f32, f32),
    settings: &Settings,
    (after, fire_at, scoreboard): (u32, Option<u32>, bool),
) -> (Drawn, egui::Context, Snapshot, DeathField) {
    let (rules, victim, death) = first_death();
    let mut game = Game::new(rules, 11);
    let mut log = peck_session::KillLog::default();
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
    let ctx = audit_context();
    MATCH_CTX.with(|c| *c.borrow_mut() = Some(ctx.clone()));
    AUDIT_SCREEN.with(|s| s.set(size));
    let mut respawn = None;
    let mut tick = 0;
    let last = loop {
        tick += 1;
        assert!(tick < death + 20 * peck_session::HZ, "no respawn");
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        log.merge(game.kill_records().copied());
        if tick + 4 * peck_session::HZ < death {
            continue;
        }
        let Some(mut frame) = game.snapshot(victim) else {
            continue;
        };
        let back = (tick > death && frame.own.dead == 0).then(|| {
            let at = *respawn.get_or_insert(frame.own.spawn_tick);
            frame.own.shot = match fire_at {
                Some(fire) if tick >= at + fire => tick,
                _ => 0,
            };
            tick - at
        });
        let last = back.is_some_and(|age| age >= after);
        let draw = last
            || match back {
                Some(age) => age % 6 == 0 || fire_at.is_some_and(|f| age == f),
                None if frame.own.dead > 0 => tick % 4 == 0,
                None => tick % 2 == 0,
            };
        if !draw {
            continue;
        }
        let scores: Vec<_> = game.scores().collect();
        TEST_SCOREBOARD.with(|b| b.set(scoreboard && last));
        let drawn = draw_for(
            &frame,
            &scores,
            log.records(),
            settings,
            Default::default(),
            AccountView::default(),
        )
        .0;
        TEST_SCOREBOARD.with(|b| b.set(false));
        if last {
            break (drawn, frame, (scores, log.records().to_vec()));
        }
    };
    AUDIT_SCREEN.with(|s| s.set((1280., 720.)));
    MATCH_CTX.with(|c| *c.borrow_mut() = None);
    let (drawn, frame, field) = last;
    (drawn, ctx, frame, field)
}

/// The text sizes the riding HUD's reading cards take: Larger match HUD
/// off, and on at each menu text size.
fn reading_settings() -> Vec<Settings> {
    let mut out = vec![Settings::default()];
    for text in [
        TextSize::Standard,
        TextSize::Large,
        TextSize::Largest,
        TextSize::Huge,
    ] {
        let mut s = Settings::default();
        s.accessibility.large_hud = true;
        s.accessibility.text_size = text;
        out.push(s);
        // Without Larger match HUD the menu text size leaves the HUD be.
        let mut plain = Settings::default();
        plain.accessibility.text_size = text;
        out.push(plain);
    }
    out
}

/// No two HUD panels overlap, each is on screen, and no text runs into
/// another (a text and its own drop shadow aside).
fn hud_faults(drawn: &Drawn, ctx: &egui::Context, screen: Rect) -> Vec<String> {
    let mut out = Vec::new();
    if drawn.load.overlaps != 0 {
        out.push(format!("world labels on panels: {:?}", drawn.load));
    }
    let panels = super::notify::hud_panels(ctx);
    for (i, a) in panels.iter().enumerate() {
        if !screen.expand(0.5).contains_rect(*a) {
            out.push(format!("panel {a:?} off screen"));
        }
        for b in &panels[i + 1..] {
            let both = a.intersect(*b);
            if both.is_positive() && both.area() > 1. {
                out.push(format!("panels {a:?} and {b:?} overlap"));
            }
        }
    }
    let mut texts = Vec::new();
    for clipped in &drawn.shapes {
        inked(&clipped.shape, &mut texts);
    }
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            let both = a.ink.intersect(b.ink);
            if both.is_positive()
                && both.area() > 1.
                && !shadow_pair(&a.text, &b.text, a.ink, b.ink)
            {
                out.push(format!("\"{}\" overlaps \"{}\"", a.text, b.text));
            }
        }
    }
    out
}

/// Where `text` was painted in `drawn`.
fn ink_of(drawn: &Drawn, text: &str) -> Option<Rect> {
    let mut texts = Vec::new();
    for clipped in &drawn.shapes {
        inked(&clipped.shape, &mut texts);
    }
    texts.into_iter().find(|t| t.text == text).map(|t| t.ink)
}

/// Round 20: 3 s after the respawn, the recap stays as a compact card
/// (who, with what, how fast, and the tip) under the map and feed, out of
/// the centre: clear of the reticle and every other panel and text, with
/// and without Larger match HUD at every text size, at 1280×720 and
/// 660×440.
#[test]
fn the_recap_stays_three_seconds_after_the_respawn() {
    for size in [(1280., 720.), (660., 440.)] {
        for settings in reading_settings() {
            let (drawn, ctx, frame, _) =
                after_death_frames(size, &settings, (3 * peck_session::HZ, None, false));
            let tag = format!(
                "{size:?} large {} {:?}",
                settings.accessibility.large_hud, settings.accessibility.text_size
            );
            assert_eq!(frame.own.dead, 0, "{tag}: back on the grid");
            let last = ctx
                .data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)))
                .expect("the death is kept");
            assert!(last.card_opacity(frame.tick).is_some(), "{tag}: {last:?}");
            // A long name is cut short to keep the speed and range.
            let tail = &last.recap.how[last.recap.how.find("  ·  ").unwrap_or(0)..];
            let shown = drawn.texts.iter().find(|t| t.ends_with(tail));
            let how = ink_of(&drawn, shown.map_or(&last.recap.how, String::as_str))
                .unwrap_or_else(|| panic!("{tag}: the how line: {:?}", drawn.texts));
            assert!(
                drawn.texts.iter().any(|t| t == last.recap.tip),
                "{tag}: the tip: {:?}",
                drawn.texts
            );
            // The card sits right of centre, well clear of the reticle.
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
            let card = super::notify::hud_panels(&ctx)
                .into_iter()
                .find(|p| p.contains_rect(how))
                .expect("the card is a HUD panel");
            let sight = Rect::from_center_size(screen.center(), vec2(150., 150.));
            assert!(!card.intersects(sight), "{tag}: {card:?} on the reticle");
            assert!(card.center().x > screen.center().x, "{tag}: {card:?}");
            assert_eq!(
                hud_faults(&drawn, &ctx, screen),
                Vec::<String>::new(),
                "{tag}"
            );
        }
    }
}

/// Round 20: the compact card goes at once when the rider fires, and by
/// itself 6 s after the respawn; Tab's standings keep "Last death" until
/// the next, at every text size.
#[test]
fn firing_or_six_seconds_ends_the_card_and_tab_keeps_the_last_death() {
    let size = (1280., 720.);
    let settings = Settings::default();
    let (drawn, ctx, ..) = after_death_frames(size, &settings, (60, Some(30), false));
    let last = ctx
        .data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)))
        .expect("the death is kept");
    assert!(last.fired);
    assert!(!drawn.texts.contains(&last.recap.how), "{:?}", drawn.texts);
    let (drawn, ctx, ..) = after_death_frames(size, &settings, (6 * peck_session::HZ, None, false));
    let last = ctx
        .data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)))
        .expect("the death is kept");
    assert!(!drawn.texts.contains(&last.recap.how), "{:?}", drawn.texts);
    for settings in reading_settings() {
        for screen in [(1280., 720.), (660., 440.)] {
            let (drawn, ctx, ..) = after_death_frames(screen, &settings, (400, Some(30), true));
            let tag = format!(
                "{screen:?} large {} {:?}",
                settings.accessibility.large_hud, settings.accessibility.text_size
            );
            let last = ctx
                .data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)))
                .expect("the death is kept");
            assert!(
                drawn.texts.iter().any(|t| t == "MATCH STANDINGS"),
                "{tag}: {:?}",
                drawn.texts
            );
            for line in [
                "LAST DEATH",
                &last.recap.how,
                &last.recap.you,
                last.recap.tip,
            ] {
                assert!(
                    drawn.texts.iter().any(|t| t == line),
                    "{tag}: {line:?} in {:?}",
                    drawn.texts
                );
            }
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(screen.0, screen.1));
            assert_eq!(
                hud_faults(&drawn, &ctx, rect),
                Vec::<String>::new(),
                "{tag}"
            );
        }
    }
}

/// Round 20: one weapon name. The "eliminated by" header and the recap
/// card name the weapon in the same words, the kill record's when the feed
/// has it.
#[test]
fn the_header_and_the_card_name_the_weapon_alike() {
    let (rules, victim, death) = first_death();
    let mut game = Game::new(rules, 11);
    let mut log = peck_session::KillLog::default();
    for tick in 1..=death + 2 {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
        log.merge(game.kill_records().copied());
    }
    let mut s = game.snapshot(victim).unwrap();
    assert!(s.own.dead > 0);
    let scores: Vec<_> = game.scores().collect();
    let tally = super::hurt::Tally::default();
    for weapon in [Weapon::Egg, Weapon::Laser, Weapon::HotEgg, Weapon::Seed] {
        // The rules' last hit and the feed's record may name two weapons:
        // both lines take the record's.
        s.own.hit_by = Weapon::Peck;
        let mut kills = log.records().to_vec();
        let record = kills.iter_mut().rev().find(|r| r.victim == victim).unwrap();
        record.weapon = weapon;
        let record = super::play_hud::death_record(&kills, &s, &tally);
        assert_eq!(record.map(|r| r.weapon), Some(weapon));
        let header = super::play_hud::death_cause(&s, record, &scores);
        let recap = super::play_hud::recap_of(&s, record, &scores, &tally);
        let said = super::hurt::death_weapon(record, s.own.hit_by);
        assert_eq!(said, weapon.name());
        assert!(header.ends_with(&format!("·  {said}")), "{header}");
        assert!(
            recap.how.contains(&format!("  ·  {said} at ")),
            "{}",
            recap.how
        );
        assert!(!recap.how.contains(weapon.label()), "{}", recap.how);
        // Without a record, both take the rules' last hit.
        s.own.hit_by = weapon;
        let header = super::play_hud::death_cause(&s, None, &scores);
        let recap = super::play_hud::recap_of(&s, None, &scores, &tally);
        assert!(header.ends_with(weapon.name()), "{header}");
        assert!(recap.how.ends_with(weapon.name()), "{}", recap.how);
    }
}

/// Round 20: a couch guest keeps the recap card 3 s after the respawn, in
/// their own part, clear of their other text.
#[test]
fn a_couch_guest_keeps_the_recap_after_the_respawn() {
    let (rules, victim, death) = first_death();
    for size in [(540., 324.), (640., 360.)] {
        let ctx = audit_context();
        let mut game = Game::new(rules, 11);
        let mut log = peck_session::KillLog::default();
        let mut respawn = None;
        let mut last = None;
        for tick in 1..death + 20 * peck_session::HZ {
            game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
                .unwrap();
            log.merge(game.kill_records().copied());
            if tick + 4 * peck_session::HZ < death || tick % 2 == 1 {
                continue;
            }
            let Some(mut frame) = game.snapshot(victim) else {
                continue;
            };
            if tick > death && frame.own.dead == 0 {
                respawn.get_or_insert(frame.own.spawn_tick);
                frame.own.shot = 0;
            }
            let done = respawn.is_some_and(|at| tick >= at + 3 * peck_session::HZ);
            let hud = GuestHud {
                number: 2,
                frame: Some(frame),
                scores: game.scores().collect(),
                kills: log.records().to_vec(),
                ..Default::default()
            };
            let drawn = draw_guest(&ctx, size, &hud);
            if done {
                last = Some(drawn);
                break;
            }
        }
        let (texts, part) = last.expect("back on the grid");
        let kept = ctx
            .data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(1)))
            .expect("the guest's death is kept as theirs");
        assert!(
            ctx.data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)))
                .is_none()
        );
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        // A narrow part shortens a long name, never what follows it.
        let how = &kept.recap.how;
        let after = how
            .split_once("  ·  ")
            .map_or(how.as_str(), |(_, rest)| rest);
        assert!(
            said.iter().any(|t| t.ends_with(after)),
            "{size:?}: {said:?}"
        );
        assert!(said.contains(&kept.recap.tip), "{size:?}: {said:?}");
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
    }
}

/// Round 20: the compact recap 3 s after the respawn, `after-death.png`
/// (1280×720), `after-death-small.png` (660×440) and with Larger match HUD
/// at Huge; and Tab's "Last death", `after-death-tab.png`.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_after_death -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_after_death() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut large = Settings::default();
    large.accessibility.large_hud = true;
    large.accessibility.text_size = TextSize::Huge;
    for (name, size, settings, tab) in [
        (
            "after-death.png",
            (1280u32, 720u32),
            Settings::default(),
            false,
        ),
        (
            "after-death-small.png",
            (660, 440),
            Settings::default(),
            false,
        ),
        (
            "after-death-large-huge.png",
            (1280, 720),
            large.clone(),
            false,
        ),
        (
            "after-death-tab.png",
            (1280, 720),
            Settings::default(),
            true,
        ),
        (
            "after-death-tab-large-huge.png",
            (1280, 720),
            large.clone(),
            true,
        ),
    ] {
        let (_, ctx, frame, (scores, kills)) = after_death_frames(
            (size.0 as f32, size.1 as f32),
            &settings,
            (3 * peck_session::HZ, None, tab),
        );
        let mut shot = hud_shot(&dir, name, Page::Play, Some(&frame), &settings);
        shot.3.scores = &scores;
        shot.3.kills = &kills;
        (shot.1, shot.2) = size;
        // The capture paints in its own context: carry the death over.
        let last =
            ctx.data(|d| d.get_temp::<super::hurt::LastDeath>(super::hurt::last_death_id(0)));
        TEST_LAST_DEATH.with(|t| *t.borrow_mut() = last);
        TEST_SCOREBOARD.with(|b| b.set(tab));
        TEST_CAMERA.with(|c| c.set(Some(camera(&frame, size.0 as f32 / size.1 as f32))));
        let result = capture_menus(&mut [shot]);
        TEST_CAMERA.with(|c| c.set(None));
        TEST_SCOREBOARD.with(|b| b.set(false));
        TEST_LAST_DEATH.with(|t| *t.borrow_mut() = None);
        result?;
    }
    Ok(())
}

/// Round 20: a marker's plate never lands in the sight's keep-out. Swept
/// over plate centres across the whole screen, at interface scales from a
/// small window's to Huge text on Larger match HUD, with short and long
/// plates: each comes out clear of the disc, inside the safe area.
#[test]
fn a_marker_plate_keeps_out_of_the_sight() {
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
    let sight = screen.center();
    let mut moved = 0;
    for scale in [0.75, 1., 1.25, 1.5, 1.875, 2.25] {
        for width in [90., 160., 260.] {
            let size = vec2(width, 22.) * scale;
            let safe = Rect::from_min_max(
                screen.min + vec2(size.x * 0.5 + 28. * scale, 184. * scale),
                screen.max - vec2(size.x * 0.5 + 28. * scale, 122. * scale),
            );
            let radius = RETICLE_KEEP_OUT * scale;
            for dx in (-80..=80).map(|i| i as f32 * 4.) {
                for dy in (-30..=30).map(|i| i as f32 * 4.) {
                    let at = safe.clamp(sight + vec2(dx, dy));
                    let out = clear_of_reticle(safe, at, size, sight, radius);
                    let plate = Rect::from_center_size(out, size);
                    assert!(
                        plate.distance_to_pos(sight) >= radius - 0.01,
                        "scale {scale}, width {width}: {at:?} went to {out:?}"
                    );
                    // Where the safe area has room round the disc, the
                    // plate stays in it; the keep-out wins where it hasn't.
                    let roomy = safe.height() >= 2. * radius + size.y
                        || safe.width() >= 2. * radius + size.x;
                    assert!(
                        !roomy || safe.expand(0.5).contains(out),
                        "scale {scale}, width {width}: {at:?} left the safe area"
                    );
                    if out != at {
                        moved += 1;
                        // Only as far as it must: just outside the disc.
                        assert!(plate.distance_to_pos(sight) < radius + 1., "{at:?}");
                    }
                }
            }
        }
    }
    assert!(moved > 0);
}

/// Where a test frame's sight is: the middle of the window, as the saddle
/// view holds it for the laser.
fn sight_at() -> Pos2 {
    let (w, h) = AUDIT_SCREEN.with(std::cell::Cell::get);
    pos2(w * 0.5, h * 0.5)
}

/// The world marker's plate text for The Coop's TURN IN ("TURN IN   38 m"),
/// as against the banner ("TURN IN  >").
fn turn_in_marker(texts: &[Lettered]) -> Option<&Lettered> {
    texts
        .iter()
        .find(|t| t.text.starts_with("TURN IN   ") && t.text.ends_with(" m"))
}

/// Round 20: through the real HUD, The Coop's TURN IN marker swept across
/// the sight by turning the head, at Standard and Huge text, with and
/// without Larger match HUD: its plate's lettering never enters the keep-out.
#[test]
fn the_turn_in_marker_sweeps_round_the_sight() {
    let (base, scores) = guest_frame(peck_session::SpeedBand::GALLOP + 1.);
    let turn = peck_session::coop_return::turn_in_point(&base.own).expect("a turn-in point");
    let (mut near, mut seen_near) = (0, 0);
    for large_hud in [false, true] {
        for text_size in [TextSize::Standard, TextSize::Huge] {
            let mut settings = Settings::default();
            settings.accessibility.large_hud = large_hud;
            settings.accessibility.text_size = text_size;
            for pitch in [-1400_i16, -700, -300, 0] {
                for step in -24_i16..=24 {
                    let mut s = base.clone();
                    s.own.yaw = (f32::from(step) * 2.5_f32.to_radians() * 10430.378) as i16;
                    s.own.pitch = pitch;
                    let drawn = draw_with(&s, &scores, &[], &settings, Default::default());
                    let scale = TEST_LAST_SCALE.with(std::cell::Cell::get);
                    let sight = sight_at();
                    let radius = RETICLE_KEEP_OUT * scale;
                    let (w, h) = AUDIT_SCREEN.with(std::cell::Cell::get);
                    let clip = camera(&s, w / h).matrix
                        * crate::scene::graphics(turn + glam::Vec3::Y * 0.6).extend(1.);
                    let target = (clip.w > 0.001)
                        .then(|| sight + vec2(clip.x * w, -clip.y * h) / (2. * clip.w));
                    // The plate would sit just over its target: on the sight.
                    let close = target.is_some_and(|t| t.distance(sight) < radius + 30. * scale);
                    near += usize::from(close);
                    let texts = lettered(&drawn);
                    let Some(marker) = turn_in_marker(&texts) else {
                        continue;
                    };
                    seen_near += usize::from(close);
                    assert!(
                        marker.ink.distance_to_pos(sight) >= radius,
                        "{text_size:?}, large HUD {large_hud}, yaw step {step}, pitch {pitch}: \
                         \"{}\" at {:?}, {:.1} from the sight (keep-out {radius:.1})",
                        marker.text,
                        marker.ink,
                        marker.ink.distance_to_pos(sight)
                    );
                }
            }
        }
    }
    eprintln!("target near the sight on {near} frames, its plate shown on {seen_near}");
    assert!(near > 0 && seen_near > 0, "the sweep crossed the sight");
}

/// The texts with a plate in the band under the sight: as wide as the
/// side slots reach and 160 points deep. The sight's own ring word (the
/// speed band under the laser's ring) belongs to the sight, not a plate.
fn plates_under_the_sight(texts: &[Lettered], sight: Pos2, scale: f32) -> Vec<String> {
    let band = Rect::from_min_max(
        sight + vec2(-170., 4.) * scale,
        sight + vec2(170., 160.) * scale,
    );
    texts
        .iter()
        .filter(|t| band.contains(t.ink.center()))
        .filter(|t| {
            !(t.font.size <= 11. * scale + 0.1
                && (SPEED_WORDS.contains(&t.text.as_str()) || t.text == "RUN TO FIRE"))
        })
        .map(|t| t.text.clone())
        .collect()
}

/// Every overlap between two texts, drop shadows aside.
fn all_overlaps(texts: &[Lettered]) -> Vec<String> {
    let all: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
    overlaps_of(texts, &all)
}

/// Round 20: the frag-banner centre stack. A gallop kill on The Coop's
/// bank, with TURN IN due and a pickup note showing: the banner holds the
/// lane, TURN IN leaves its banner to the marker (out of the keep-out), at
/// most one text plate sits under the sight, and no text lies on another,
/// at every text size with and without Larger match HUD. With the beak
/// down as well, BEAK DOWN moves beside the sight. Without the frag, TURN
/// IN holds the lane; with the beak down, the joust does.
#[test]
fn the_frag_banner_holds_the_lane_round_the_sight() {
    const PICKUP: &str = "Egg Launcher  +1 ammo";
    TEST_PICKUP.with(|p| p.set(Some(PICKUP)));
    let banner = |t: &str| t.contains("TURN IN  ") && (t.starts_with('<') || t.ends_with('>'));
    for large_hud in [false, true] {
        for text_size in TextSize::ALL {
            let mut settings = Settings::default();
            settings.accessibility.large_hud = large_hud;
            settings.accessibility.text_size = text_size;
            let at = format!("{text_size:?}, large HUD {large_hud}");
            let sight = sight_at();
            for couched in [false, true] {
                let (mut s, scores, kills) =
                    frag_frame(peck_session::SpeedBand::GALLOP + 1., 5, false);
                s.couched = couched;
                let drawn = draw_with(&s, &scores, &kills, &settings, Default::default());
                let scale = TEST_LAST_SCALE.with(std::cell::Cell::get);
                let texts = lettered(&drawn);
                let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
                assert!(said.contains(&"GALLOP KILL"), "{at}: {said:?}");
                assert!(
                    !said.iter().any(|t| banner(t)),
                    "{at}: the TURN IN banner under a frag: {said:?}"
                );
                if let Some(marker) = turn_in_marker(&texts) {
                    assert!(
                        marker.ink.distance_to_pos(sight) >= RETICLE_KEEP_OUT * scale,
                        "{at}: {:?}",
                        marker.ink
                    );
                }
                let under = plates_under_the_sight(&texts, sight, scale);
                assert!(under.len() <= 1, "{at}, beak down {couched}: {under:?}");
                assert_eq!(
                    all_overlaps(&texts),
                    Vec::<String>::new(),
                    "{at}, beak down {couched}"
                );
                if couched {
                    let beak = texts
                        .iter()
                        .find(|t| t.text == "BEAK DOWN")
                        .unwrap_or_else(|| panic!("{at}: {said:?}"));
                    assert!(
                        (beak.ink.center().x - sight.x).abs()
                            > RETICLE_KEEP_OUT * scale + beak.ink.width() * 0.5,
                        "{at}: BEAK DOWN beside the sight: {:?}",
                        beak.ink
                    );
                }
            }
            // Without the frag, TURN IN holds the lane: its banner under the
            // sight, and nothing else there.
            let (s, scores) = guest_frame(peck_session::SpeedBand::GALLOP + 1.);
            let drawn = draw_with(&s, &scores, &[], &settings, Default::default());
            let scale = TEST_LAST_SCALE.with(std::cell::Cell::get);
            let texts = lettered(&drawn);
            let under = plates_under_the_sight(&texts, sight, scale);
            assert!(under.len() == 1 && banner(&under[0]), "{at}: {under:?}");
            assert_eq!(all_overlaps(&texts), Vec::<String>::new(), "{at}");
            // With the beak down, the joust holds it: BEAK DOWN under the
            // sight and no TURN IN banner.
            let mut s = s;
            s.couched = true;
            let drawn = draw_with(&s, &scores, &[], &settings, Default::default());
            let texts = lettered(&drawn);
            let under = plates_under_the_sight(&texts, sight, scale);
            assert_eq!(under, vec!["BEAK DOWN".to_owned()], "{at}");
            assert_eq!(all_overlaps(&texts), Vec::<String>::new(), "{at}");
        }
    }
    TEST_PICKUP.with(|p| p.set(None));
}

/// Round 20: a couch guest's part keeps the same lane. A frag with the beak
/// down: the word over the sight, BEAK DOWN beside it, every text in the
/// part and clear of the others.
#[test]
fn a_couch_guests_frag_moves_beak_down_beside_the_sight() {
    for size in [(540., 324.), (640., 360.)] {
        let ctx = audit_context();
        let (mut s, scores, kills) = frag_frame(peck_session::SpeedBand::GALLOP + 1., 5, false);
        s.couched = true;
        let hud = GuestHud {
            number: 2,
            frame: Some(s),
            scores,
            kills,
            ..Default::default()
        };
        let (texts, part) = draw_guest(&ctx, size, &hud);
        let said: Vec<&str> = texts.iter().map(|t| t.text.as_str()).collect();
        assert!(said.contains(&"GALLOP KILL"), "{size:?}: {said:?}");
        let beak = texts
            .iter()
            .find(|t| t.text == "BEAK DOWN")
            .unwrap_or_else(|| panic!("{size:?}: {said:?}"));
        assert!(
            (beak.ink.center().x - part.center().x).abs() > beak.ink.width() * 0.5,
            "{size:?}: BEAK DOWN beside the sight: {:?}",
            beak.ink
        );
        assert_eq!(guest_faults(&texts, part), Vec::<String>::new(), "{size:?}");
    }
}

/// Round 20: the frag-banner centre stack at Standard and Larger match HUD,
/// with and without the beak down:
/// `frag-centre-stack-{standard,large}{,-beak-down}.png`; and The Coop's
/// TURN IN point dead on the sight: `turn-in-on-sight-{standard,large}.png`.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_frag_centre_stack -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_frag_centre_stack() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    TEST_PICKUP.with(|p| p.set(Some("Egg Launcher  +1 ammo")));
    let mut result = Ok(());
    'all: for (hud, large_hud) in [("standard", false), ("large", true)] {
        let mut settings = Settings::default();
        settings.accessibility.large_hud = large_hud;
        for couched in [false, true] {
            let (mut frame, scores, kills) =
                frag_frame(peck_session::SpeedBand::GALLOP + 1., 5, false);
            frame.couched = couched;
            let beak = if couched { "-beak-down" } else { "" };
            let name = format!("frag-centre-stack-{hud}{beak}.png");
            let mut shot = hud_shot(&dir, &name, Page::Play, Some(&frame), &settings);
            shot.3.scores = &scores;
            shot.3.kills = &kills;
            TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
            result = capture_menus(&mut [shot]);
            TEST_CAMERA.with(|c| c.set(None));
            if result.is_err() {
                break 'all;
            }
        }
        // The turn-in point dead on the sight: its plate slides out.
        let (mut frame, scores) = guest_frame(peck_session::SpeedBand::GALLOP + 1.);
        let turn = peck_session::coop_return::turn_in_point(&frame.own).expect("turn-in");
        let to = turn + glam::Vec3::Y * 0.6 - frame.own.eye();
        frame.own.yaw = (to.x.atan2(to.z) * 10430.378) as i16;
        frame.own.pitch = (to.y.atan2(to.with_y(0.).length()) * 20860.756) as i16;
        let name = format!("turn-in-on-sight-{hud}.png");
        let mut shot = hud_shot(&dir, &name, Page::Play, Some(&frame), &settings);
        shot.3.scores = &scores;
        TEST_CAMERA.with(|c| c.set(Some(camera(&frame, 1280. / 720.))));
        result = capture_menus(&mut [shot]);
        TEST_CAMERA.with(|c| c.set(None));
        if result.is_err() {
            break;
        }
    }
    TEST_PICKUP.with(|p| p.set(None));
    result
}
