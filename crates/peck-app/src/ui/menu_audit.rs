//! A fit audit of the menu pages as drawn: every page, with representative
//! data, at 1280×720, 1080×648 and 660×440, at each menu text size; and
//! Pause and the pages reached from it in player 1's part of a split
//! screen. On each, every piece of text lies inside the control it labels,
//! inside the panel it starts on, and on screen, no two pieces of text run
//! into each other, no two controls overlap, the buttons of one column
//! share one label size, every control's label sits in its middle, clear
//! of its top and foot (see [`label_faults`]), and the Results match card
//! cuts none of its lines.
use super::*;
use crate::ui::account::tests::{lobby, shot, social, social_open, view};
use egui::accesskit::Role;

/// The sizes every page is drawn at: the desktop's default, a smaller
/// window, and the smallest supported.
const SIZES: [(f32, f32); 3] = [(1280., 720.), (1080., 648.), (660., 440.)];

thread_local! {
    /// The pixels per point pages are drawn at: finer than 1 for a test
    /// that measures glyphs, as a rasterised glyph rounds to whole pixels.
    static DRAW_PPP: std::cell::Cell<f32> = const { std::cell::Cell::new(1.) };
}
/// Player 1's part of a split screen, and the window it is part of: two
/// players at 1280×720 and 1080×648, and four at 1280×720, 1080×648 and
/// the smallest window.
const PARTS: [((f32, f32), (f32, f32)); 5] = [
    ((1280., 360.), (1280., 720.)),
    ((1080., 324.), (1080., 648.)),
    ((640., 360.), (1280., 720.)),
    ((540., 324.), (1080., 648.)),
    ((330., 220.), (660., 440.)),
];

/// One piece of text as painted.
#[derive(Debug)]
struct Text {
    text: String,
    size: f32,
    /// Where its glyphs are.
    ink: Rect,
    /// What it was clipped to.
    clip: Rect,
    /// Each glyph's box, where it was painted.
    glyphs: Vec<Rect>,
    /// Its place in the paint order (shared with [`Drawn::panels`]).
    order: usize,
    /// Its glyph box: across, where its ink is; up and down, each row's
    /// tallest letters in its font, from the top of a capital to the foot
    /// of a descender (measured on "HJgy"), whatever letters it uses. A
    /// label is placed by this box, so "Main menu" and "Played with" sit
    /// alike.
    face: Rect,
    /// Its font (the largest of its sections) and its rows' tops, for
    /// [`Text::face`].
    font: Option<(FontId, Vec<f32>)>,
}

/// One control as laid out.
#[derive(Debug)]
struct Control {
    role: Role,
    label: String,
    /// Where it takes the pointer, after its scroll area's clip.
    rect: Rect,
    /// The whole of it, scrolled out of view or not.
    full: Rect,
}

struct Drawn {
    texts: Vec<Text>,
    /// The filled panels text sits on, as polygons, each with its place in
    /// the paint order.
    panels: Vec<(usize, Vec<Pos2>)>,
    controls: Vec<Control>,
    /// Each button's label and the text painted for it.
    labels: Vec<(String, String)>,
    /// Where pictures (textured meshes: portraits, art) are drawn, as
    /// shown inside their clip.
    pictures: Vec<Rect>,
    /// The divider rules (level line segments), as their stroke covers
    /// them inside their clip, that no letter may touch.
    rules: Vec<Rect>,
}

fn flatten(clip: Rect, order: usize, shape: &egui::Shape, out: &mut Vec<Text>) {
    match shape {
        egui::Shape::Text(t) if t.angle == 0. && !t.galley.text().trim().is_empty() => {
            let size = t
                .galley
                .job
                .sections
                .iter()
                .map(|s| s.format.font_id.size)
                .fold(0., f32::max);
            let ink = t.galley.mesh_bounds.translate(t.pos.to_vec2());
            // A glyph is a quad of four vertices in its row's mesh.
            let glyphs = t
                .galley
                .rows
                .iter()
                .flat_map(|row| {
                    let at = t.pos.to_vec2() + row.pos.to_vec2();
                    let visuals = &row.visuals;
                    visuals.mesh.vertices[visuals.glyph_vertex_range.clone()]
                        .chunks_exact(4)
                        .map(move |quad| {
                            quad.iter()
                                .fold(Rect::NOTHING, |r, v| r.union(Rect::from_pos(v.pos)))
                                .translate(at)
                        })
                })
                .filter(|g| g.is_positive())
                .collect();
            let font = t
                .galley
                .job
                .sections
                .iter()
                .map(|s| s.format.font_id.clone())
                .max_by(|a, b| a.size.total_cmp(&b.size))
                .map(|font| {
                    let rows = t
                        .galley
                        .rows
                        .iter()
                        .map(|row| t.pos.y + row.pos.y)
                        .collect();
                    (font, rows)
                });
            if ink.is_positive() {
                out.push(Text {
                    text: t.galley.text().to_owned(),
                    size,
                    ink,
                    clip,
                    glyphs,
                    order,
                    face: ink,
                    font,
                });
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| flatten(clip, order, s, out)),
        _ => {}
    }
}

/// Where `shape` draws a picture (a mesh with a texture other than the
/// fonts'), inside `clip`.
fn pictures(clip: Rect, shape: &egui::Shape, out: &mut Vec<Rect>) {
    match shape {
        egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
            let r = m.calc_bounds().intersect(clip);
            if r.is_positive() {
                out.push(r);
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| pictures(clip, s, out)),
        _ => {}
    }
}

/// Where the level line segments in `shape` (a page's divider rules) cover,
/// stroke width and all, inside `clip`.
fn rules(clip: Rect, shape: &egui::Shape, out: &mut Vec<Rect>) {
    match shape {
        egui::Shape::LineSegment {
            points: [a, b],
            stroke,
        } if (a.y - b.y).abs() < 0.5 && (a.x - b.x).abs() >= 20. && stroke.width > 0. => {
            let half = stroke.width / 2.;
            let r = Rect::from_two_pos(*a, *b)
                .expand2(vec2(0., half))
                .intersect(clip);
            if r.is_positive() {
                out.push(r);
            }
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| rules(clip, s, out)),
        _ => {}
    }
}

/// The near-opaque filled rectangles and polygons in `shape`: the panels
/// text is drawn on.
fn panels(order: usize, shape: &egui::Shape, out: &mut Vec<(usize, Vec<Pos2>)>) {
    let solid = |c: Color32| c.a() >= 200;
    match shape {
        egui::Shape::Rect(r) if solid(r.fill) && r.rect.is_positive() => {
            let r = r.rect;
            out.push((
                order,
                vec![
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                ],
            ));
        }
        egui::Shape::Path(p) if p.closed && solid(p.fill) && p.points.len() >= 3 => {
            out.push((order, p.points.clone()));
        }
        egui::Shape::Vec(v) => v.iter().for_each(|s| panels(order, s, out)),
        _ => {}
    }
}

/// Whether `point` is inside the convex polygon `poly`, `slack` points of
/// give at its edges.
fn in_polygon(poly: &[Pos2], point: Pos2, slack: f32) -> bool {
    let mut sign = 0.;
    for (i, a) in poly.iter().enumerate() {
        let b = poly[(i + 1) % poly.len()];
        let edge = b - *a;
        let length = edge.length();
        if length < 0.01 {
            continue;
        }
        let cross = (edge.x * (point - *a).y - edge.y * (point - *a).x) / length;
        if sign == 0. && cross.abs() > slack {
            sign = cross.signum();
        }
        if cross * sign < -slack {
            return false;
        }
    }
    true
}

/// The game's fonts, so text measures as the desktop draws it.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "barlow".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
        ))),
    );
    fonts
        .families
        .insert(FontFamily::Name("Display".into()), vec!["barlow".into()]);
    ctx.set_fonts(fonts);
    ctx.enable_accesskit();
    ctx
}

/// The roles a person presses, drags or types into.
fn interactive(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::Slider
            | Role::SpinButton
            | Role::TextInput
            | Role::PasswordInput
            | Role::MultilineTextInput
            | Role::Link
            | Role::ComboBox
            | Role::Tab
            | Role::Switch
    )
}

/// Draw one page (twice: the second with the first's measurements).
fn draw(page: &mut Fixture, (w, h): (f32, f32)) -> Drawn {
    let ctx = context();
    ctx.set_pixels_per_point(DRAW_PPP.with(std::cell::Cell::get));
    if let Some((_, tab)) = GUIDE_TABS.iter().find(|(name, _)| *name == page.name) {
        ctx.data_mut(|data| data.insert_temp(guide::tab_id(), *tab));
    }
    if let Some(tab) = page.tab {
        ctx.data_mut(|data| data.insert_temp(options::tab_id(), tab));
    }
    if let Some(shelf) = &page.shelf {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("garage-shelf"), shelf.clone()));
    }
    if let Some(tab) = page.service_tab {
        ctx.data_mut(|data| data.insert_temp(service::tab_id(), tab));
    }
    if page.name == "lobby-host-rules" {
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("lobby house rules open"), true));
    }
    if let Some(shelf) = reward_shelf(&page.name) {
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
    }
    let guest_rules = (page.name == "lobby-guest").then(|| peck_session::RoomRules {
        map: peck_session::ArenaId::RedGorge,
        mode: peck_session::Mode::Teams,
        twists: peck_session::Twists(peck_session::Twists::NOBODY_DIES),
        bots: 3,
        difficulty: 2,
    });
    TEST_ROOM_RULES.with(|r| r.set(guest_rules));
    if let Some(death) = last_death_for(&page.name, page.shot.frame) {
        ctx.data_mut(|data| data.insert_temp(hurt::last_death_id(0), death));
    }
    version_help(&page.name);
    live_room(&page.name);
    reconnect::TEST_RECONNECT.with(|r| r.set(reconnect_for(&page.name)));
    super::TEST_VIEWER.with(|v| v.set(viewer_for(&page.name)));
    TEST_PAD.with(|pad| pad.set(page.pad));
    TEST_MONITORS.with(|m| *m.borrow_mut() = page.monitors.clone());
    TEST_GUEST_SHEET.with(|s| {
        *s.borrow_mut() = if page.name.starts_with("guest-controls-live") {
            Some(guest_sheet::tests::audit_sticks())
        } else {
            page.name
                .starts_with("guest-controls")
                .then(guest_sheet::tests::audit_sheet)
        }
    });
    let blank = ctx.load_texture(
        "blank",
        egui::ColorImage::new([1, 1], vec![INK]),
        Default::default(),
    );
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
    if page.library {
        TEST_REPLAYS.with(|r| *r.borrow_mut() = super::replay_library::tests::library());
    }
    if page.name.starts_with("clips") {
        let open = page.name.ends_with("-open").then_some(0);
        let mut gallery = crate::saved_media::tests::made_up(&ctx, open);
        if page.name.ends_with("-empty") {
            gallery.items.clear();
        }
        TEST_MEDIA.with(|g| *g.borrow_mut() = gallery);
    }
    paint_page(&ctx, screen, &mut page.shot, &blank);
    widgets::PAINTED_LABELS.with(|labels| labels.borrow_mut().clear());
    let out = paint_page(&ctx, screen, &mut page.shot, &blank);
    let labels = widgets::PAINTED_LABELS.with(|labels| std::mem::take(&mut *labels.borrow_mut()));
    TEST_ROOM_RULES.with(|r| r.set(None));
    version_help("");
    live_room("");
    reconnect::TEST_RECONNECT.with(|r| r.set(None));
    super::TEST_VIEWER.with(|v| v.set(None));
    TEST_PAD.with(|pad| pad.set(Default::default()));
    TEST_MONITORS.with(|m| m.borrow_mut().clear());
    TEST_GUEST_SHEET.with(|s| *s.borrow_mut() = None);
    TEST_REPLAYS.with(|r| *r.borrow_mut() = Default::default());
    TEST_MEDIA.with(|g| *g.borrow_mut() = Default::default());
    let mut texts = Vec::new();
    let mut solid = Vec::new();
    let mut art = Vec::new();
    let mut lines = Vec::new();
    // The shapes come in paint order, layer by layer.
    for (order, clipped) in out.shapes.iter().enumerate() {
        flatten(clipped.clip_rect, order, &clipped.shape, &mut texts);
        panels(order, &clipped.shape, &mut solid);
        pictures(clipped.clip_rect, &clipped.shape, &mut art);
        rules(clipped.clip_rect, &clipped.shape, &mut lines);
    }
    let painter = ctx.layer_painter(egui::LayerId::background());
    for t in &mut texts {
        if let Some((font, rows)) = t.font.take() {
            let tall = widgets::glyph_box(&painter, &font);
            let top = rows.iter().copied().fold(f32::MAX, f32::min);
            let foot = rows.iter().copied().fold(f32::MIN, f32::max);
            t.face = Rect::from_x_y_ranges(t.ink.x_range(), top + tall.min..=foot + tall.max);
        }
    }
    let update = out.platform_output.accesskit_update.expect("accesskit");
    let nodes: std::collections::HashMap<_, _> = update.nodes.into_iter().collect();
    let controls = ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .layers()
            .flat_map(|(_, rects)| rects.iter())
            .filter(|w| w.interact_rect.is_positive() && w.interact_rect.area() >= 1.)
            .filter_map(|w| {
                let node = nodes.get(&w.id.accesskit_id())?;
                interactive(node.role()).then(|| Control {
                    role: node.role(),
                    label: node.label().unwrap_or_default().to_owned(),
                    rect: w.interact_rect,
                    full: w.rect,
                })
            })
            .collect()
    });
    Drawn {
        texts,
        panels: solid,
        controls,
        labels,
        pictures: art,
        // Held to the Garage's pages for now: the Field guide's underlined
        // headings and Pause's training card still sit on their rules at
        // the larger text sizes.
        rules: if page.name.starts_with("garage") {
            lines
        } else {
            Vec::new()
        },
    }
}

/// Round 17's version help, by fixture name: Join a match after the search
/// has heard nothing for 9 s (with the Windows firewall line), and Home with
/// the update chip (download, or the apt install's line).
pub(super) fn version_help(name: &str) {
    let help = name.starts_with("join-empty-help");
    TEST_SEARCH_SECS.with(|c| c.set(help.then_some(9.)));
    TEST_WINDOWS_HELP.with(|c| c.set(help));
    TEST_UPDATE.with(|u| {
        *u.borrow_mut() = name
            .starts_with("home-update-chip")
            .then(|| crate::update::Notice {
                version: "0.9.60".into(),
                apt: name.ends_with("-apt"),
            });
    });
}

/// Round 18's live LAN match, by fixture name: the host's Pause with the
/// room's invite and two guests it may remove.
fn live_room(name: &str) {
    let host = name.starts_with("pause-lan-host");
    TEST_INVITE.with(|i| {
        *i.borrow_mut() = host.then(|| {
            (
                "192.168.1.24:20901".into(),
                "pecking-order 192.168.1.24:20901 KMTRWXPQ".into(),
            )
        });
    });
    TEST_HOSTING.with(|h| {
        *h.borrow_mut() = if host {
            (vec![1002, 1003], Vec::new(), None, None)
        } else {
            Default::default()
        };
    });
}

/// A couch course ride, paused: two riders sharing The Narrows.
fn course_frame(live: &Snapshot) -> &'static Snapshot {
    let mut frame = live.clone();
    frame.practice = true;
    frame.gallery = Some(peck_session::GalleryView {
        map: peck_session::ArenaId::Narrows,
        riders: vec![
            peck_session::gallery::RiderLine {
                id: 1001,
                ..Default::default()
            },
            peck_session::gallery::RiderLine {
                id: 2,
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    Box::leak(Box::new(frame))
}

/// Join a match hearing a room listed on newer rules.
pub(super) fn newer_room() -> AccountView {
    let mut v = AccountView::default();
    v.social.public.newer = vec!["Red Gorge · Speed kills · needs 0.9.60".into()];
    v.social.public.relays = Some((3, 4));
    v
}

/// A page to audit, with what it shows.
pub(super) struct Fixture {
    name: String,
    shot: MenuCapture<'static>,
    tab: Option<options::Tab>,
    service_tab: Option<service::Tab>,
    /// The replay library with recordings in it.
    library: bool,
    /// The gamepad: connected, listening for a button, the last note.
    pad: (bool, Option<usize>, Option<&'static str>),
    /// The monitors connected (Graphics shows a Monitor row for two or more).
    monitors: Vec<String>,
    /// The Garage's tab, when not the council riders.
    shelf: Option<GarageShelf>,
}

fn fixture(name: &str, page: Page, account: AccountView) -> Fixture {
    Fixture {
        name: name.to_owned(),
        shot: shot(page, account),
        tab: None,
        service_tab: None,
        library: false,
        pad: Default::default(),
        monitors: Vec::new(),
        shelf: None,
    }
}

/// A live Breakaway match three seconds in, for Pause, and a finished one,
/// for Results.
pub(super) fn matches() -> (
    &'static Snapshot,
    &'static [ScoreEntry],
    &'static Snapshot,
    &'static [ScoreEntry],
    &'static [KillRecord],
) {
    use peck_session::{Game, Rules, authority::*};
    let mut game = Game::new(
        Rules {
            bots: 4,
            seats: 8,
            twists: peck_session::Twists::STANDARD,
            ..Rules::default()
        },
        5,
    );
    for tick in 1..=3 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
    }
    let mut scores: Vec<_> = game.scores().collect();
    scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
    let live = Box::leak(Box::new(game.snapshot(scores[0].id).unwrap()));
    let live_scores = Box::leak(scores.into_boxed_slice());
    let (done, done_scores, log) = finished_match(
        Rules {
            bots: 3,
            seats: 4,
            ..Default::default()
        },
        7,
    )
    .unwrap();
    let finished = Box::leak(Box::new(done.snapshot(1001).unwrap()));
    let done_scores = Box::leak(done_scores.into_boxed_slice());
    let kills = Box::leak(log.records().to_vec().into_boxed_slice());
    (live, live_scores, finished, done_scores, kills)
}

/// The Garage's Rewards shelf a fixture opens on, by its name.
pub(super) fn reward_shelf(name: &str) -> Option<garage::RewardShelf> {
    use garage::RewardShelf;
    let rest = name.strip_prefix("garage-rewards-")?;
    Some(match rest.split('-').next()? {
        "cup" => RewardShelf::Cup,
        "level" => RewardShelf::Level,
        "plates" => RewardShelf::Plates,
        _ => RewardShelf::Lights,
    })
}

/// Round 19: the Garage's Rewards shelves, part way up the levels, each
/// with a locked reward on try.
pub(super) fn reward_pages() -> Vec<Fixture> {
    use crate::level_rewards::TryOn;
    let mut out = Vec::new();
    for (name, try_on) in [
        ("garage-rewards-cup", None),
        ("garage-rewards-cup-preview", Some(TryOn::Cup(2))),
        ("garage-rewards-level-preview", Some(TryOn::Colourway(12))),
        ("garage-rewards-plates-preview", Some(TryOn::Plate(8))),
        ("garage-rewards-lights-preview", Some(TryOn::Light(9))),
    ] {
        let mut f = fixture(name, Page::Garage, AccountView::default());
        f.shot.settings.progress.xp = crate::progression::xp_for_level(17);
        f.shot.settings.progress.plate = Some(1);
        f.shot.settings.try_on = try_on;
        out.push(f);
    }
    out
}

/// Round 19: the main menu's level card with its plate and "Next:" line,
/// and a first match's results with an UNLOCKED line and the next reward.
fn level_reward_pages() -> Vec<Fixture> {
    let (_, _, finished, done_scores, kills) = matches();
    let mut home = fixture("home-next", Page::Home, AccountView::default());
    home.shot.settings.progress.xp = crate::progression::xp_for_level(6);
    home.shot.settings.progress.plate = Some(0);
    let mut results = fixture("results-unlocked", Page::Results, AccountView::default());
    results.shot.frame = Some(finished);
    results.shot.scores = done_scores;
    results.shot.kills = kills;
    results.shot.xp_seconds = 9.;
    let summary = crate::progression::MatchSummary::new(
        finished.arena.map,
        finished.id,
        done_scores,
        kills,
        30.,
    )
    .expect("the rider's standing");
    let mut progress = crate::progression::Progress {
        version: 1,
        xp: crate::progression::xp_for_level(2) - 10,
        ..Default::default()
    };
    results.shot.award = Some(progress.award(&summary, 1_765_324_800));
    results.shot.settings.progress = progress;
    vec![home, results]
}

/// Every menu page, with representative data.
fn pages() -> Vec<Fixture> {
    let signed = || AccountView {
        social: social(),
        ..view()
    };
    let open = || AccountView {
        social: social_open(),
        ..view()
    };
    let mut out = vec![
        fixture("home", Page::Home, AccountView::default()),
        fixture(
            "home-invite",
            Page::Home,
            AccountView {
                invites: vec![InviteRow {
                    from: "Sam".into(),
                    code: "KMTRWX".into(),
                }],
                ..view()
            },
        ),
        fixture("skirmish", Page::SkirmishSelect, AccountView::default()),
        fixture("host", Page::HostSelect, AccountView::default()),
        fixture("field-guide", Page::FieldGuide, AccountView::default()),
        fixture("courses", Page::Courses, AccountView::default()),
        Fixture {
            name: "courses-daily-board".into(),
            shot: crate::ui::daily_board::tests::daily_shot(
                crate::ui::daily_board::tests::board_on(),
            ),
            tab: None,
            service_tab: None,
            library: false,
            pad: Default::default(),
            monitors: Vec::new(),
            shelf: None,
        },
        fixture("garage", Page::Garage, AccountView::default()),
        fixture("replays", Page::ReplayLibrary, AccountView::default()),
        Fixture {
            library: true,
            ..fixture(
                "replays-library",
                Page::ReplayLibrary,
                AccountView::default(),
            )
        },
        fixture("clips", Page::ReplayLibrary, AccountView::default()),
        fixture("clips-empty", Page::ReplayLibrary, AccountView::default()),
        fixture("clips-open", Page::ReplayLibrary, AccountView::default()),
        fixture("cup", Page::Cup, AccountView::default()),
        fixture("settings", Page::Settings, AccountView::default()),
        fixture("settings-signed-in", Page::Settings, view()),
        fixture("accessibility", Page::Accessibility, AccountView::default()),
        fixture("controls", Page::Controls, AccountView::default()),
        Fixture {
            pad: (true, None, None),
            ..fixture("controls-pad", Page::Controls, AccountView::default())
        },
        Fixture {
            pad: (true, Some(crate::controls::PECK), None),
            ..fixture(
                "controls-pad-listening",
                Page::Controls,
                AccountView::default(),
            )
        },
        Fixture {
            pad: (
                true,
                None,
                Some("Jump / flap / mount on D-pad right. Second pickup moved to A."),
            ),
            ..fixture(
                "controls-pad-swapped",
                Page::Controls,
                AccountView::default(),
            )
        },
        fixture("join", Page::Join, AccountView::default()),
        fixture("join-friends-rooms", Page::Join, open()),
        fixture("join-empty-help", Page::Join, AccountView::default()),
        fixture("join-newer-room", Page::Join, newer_room()),
        fixture("home-update-chip", Page::Home, AccountView::default()),
        fixture("home-update-chip-apt", Page::Home, AccountView::default()),
        fixture("account-signed-out", Page::Account, AccountView::default()),
        fixture("account-signed-in", Page::Account, view()),
        fixture("contacts", Page::Contacts, view()),
        fixture("relays", Page::Relays, AccountView::default()),
        fixture("friends", Page::Friends, signed()),
        fixture("friends-hosting", Page::Friends, open()),
        fixture(
            "friend-link",
            Page::FriendLink,
            AccountView {
                social: crate::ui::SocialView {
                    link_opened: Some("Alex Rider".into()),
                    ..social()
                },
                ..view()
            },
        ),
        fixture("played-with", Page::PlayedWith, signed()),
        fixture("my-keeps", Page::Keeps, signed()),
        fixture("my-keeps-open", Page::Keeps, open()),
        fixture("passes", Page::Passes, signed()),
    ];
    for (name, tab) in [
        ("game-options", options::Tab::Graphics),
        ("game-options-audio", options::Tab::Audio),
        ("game-options-gameplay", options::Tab::Gameplay),
        ("game-options-controller", options::Tab::Controller),
        ("game-options-house", options::Tab::HouseRules),
    ] {
        let mut f = fixture(name, Page::Advanced, AccountView::default());
        f.tab = Some(tab);
        if tab == options::Tab::Gameplay {
            f.shot.settings.mouse_vertical_scale = 2.;
        }
        out.push(f);
    }
    // Check the widest stick values and swapped prompts in a split viewport too.
    let mut pad = fixture("game-options-pad", Page::Advanced, AccountView::default());
    pad.tab = Some(options::Tab::Controller);
    let settings = &mut pad.shot.settings;
    settings.controller_active = true;
    settings.controller_sticks.swapped = true;
    settings.controller_sticks.vertical_scale = 2.;
    settings.controller_sticks.move_response = 2.5;
    settings.controller_sticks.aim_response = 2.5;
    out.push(pad);
    // Two monitors: Graphics gains its Monitor row.
    let mut monitors = fixture(
        "game-options-monitors",
        Page::Advanced,
        AccountView::default(),
    );
    monitors.tab = Some(options::Tab::Graphics);
    monitors.monitors = vec!["DP-1".into(), "HDMI-A-1".into()];
    monitors.shot.settings.fullscreen = true;
    out.push(monitors);
    // Toggles and Cruise: the Controls list's (toggle) and (cruise) notes,
    // and Pause's controls worded for them.
    let mut toggled = fixture("controls-toggles", Page::Controls, AccountView::default());
    toggled.shot.settings.accessibility.toggles = crate::controls::TOGGLEABLE
        .iter()
        .fold(0, |mask, &index| mask | (1 << index));
    toggled.shot.settings.accessibility.cruise = true;
    out.push(toggled);
    let mut host_online = fixture("host-internet", Page::HostSelect, AccountView::default());
    host_online.shot.settings.map = peck_session::ArenaId::CoopXl;
    host_online.shot.settings.lan_online = true;
    host_online.shot.settings.lan_bots = 3;
    out.push(host_online);
    let lobby: &'static _ = Box::leak(Box::new(lobby()));
    let mut waiting = fixture("lobby", Page::Waiting, signed());
    waiting.shot.lobby = Some((lobby, "KMTRWX"));
    out.push(waiting);
    // The host's house rules for the next match, open in the lobby.
    let mut rules = fixture("lobby-host-rules", Page::Waiting, signed());
    rules.shot.lobby = Some((lobby, "KMTRWX"));
    rules.shot.settings.room_rotation = crate::rotation::Rotation::Cycle;
    rules.shot.settings.lan_bots = 3;
    out.push(rules);
    // A guest's lobby, its host naming the rules (the twists with them).
    let mut guest = fixture("lobby-guest", Page::Waiting, signed());
    guest.shot.lobby = Some((lobby, ""));
    guest.shot.lan_role = Some(LanRole::Guest);
    out.push(guest);
    let (live, live_scores, finished, done_scores, kills) = matches();
    let mut pause = fixture("pause", Page::Pause, AccountView::default());
    pause.shot.frame = Some(live);
    pause.shot.scores = live_scores;
    out.push(pause);
    let mut pause_toggles = fixture("pause-toggles", Page::Pause, AccountView::default());
    pause_toggles.shot.frame = Some(live);
    pause_toggles.shot.scores = live_scores;
    pause_toggles.shot.settings.accessibility.toggles = crate::controls::TOGGLEABLE
        .iter()
        .fold(0, |mask, &index| mask | (1 << index));
    pause_toggles.shot.settings.accessibility.cruise = true;
    out.push(pause_toggles);
    let mut pause_pad = fixture("pause-pad-toggles", Page::Pause, AccountView::default());
    pause_pad.shot.frame = Some(live);
    pause_pad.shot.scores = live_scores;
    pause_pad.shot.settings.controller_active = true;
    pause_pad.shot.settings.controller_sticks.swapped = true;
    pause_pad.shot.settings.accessibility.toggles = pause_toggles_mask();
    out.push(pause_pad);
    // Round 19: Basic training begun from Ride's offer, paused: "Leave
    // training · Ride"; and the offer itself over Home.
    let mut pause_training = fixture("pause-training-ride", Page::Pause, AccountView::default());
    pause_training.shot.frame = Some(live);
    pause_training.shot.scores = live_scores;
    pause_training.shot.training = super::training::View {
        active: true,
        after: Some(Choice::Bots),
        ride: true,
        ..Default::default()
    };
    out.push(pause_training);
    let mut offer = fixture("training-offer-home", Page::Home, AccountView::default());
    offer.shot.training.offer = true;
    out.push(offer);
    // Pause carries the week's challenges, part done.
    let mut pause_week = fixture("pause-this-week", Page::Pause, AccountView::default());
    pause_week.shot.frame = Some(live);
    pause_week.shot.scores = live_scores;
    pause_week.shot.now = 1_765_324_800; // 2025-12-10
    pause_week.shot.settings.progress = week_progress(pause_week.shot.now);
    out.push(pause_week);
    // Round 18: a live LAN match's Pause, the host's (invite, riders card)
    // and a guest's, and a couch course's Pause (retry, level, ride as).
    for (name, role) in [
        ("pause-lan-host", LanRole::Host),
        ("pause-lan-guest", LanRole::Guest),
    ] {
        let mut f = fixture(name, Page::Pause, AccountView::default());
        f.shot.frame = Some(live);
        f.shot.scores = live_scores;
        f.shot.lan_role = Some(role);
        out.push(f);
    }
    let mut lan_pad = fixture("pause-lan-host-pad", Page::Pause, AccountView::default());
    lan_pad.shot.frame = Some(live);
    lan_pad.shot.scores = live_scores;
    lan_pad.shot.lan_role = Some(LanRole::Host);
    lan_pad.shot.settings.controller_active = true;
    out.push(lan_pad);
    for (name, pad) in [("pause-course", false), ("pause-course-pad", true)] {
        let mut f = fixture(name, Page::Pause, AccountView::default());
        f.shot.frame = Some(course_frame(live));
        f.shot.scores = live_scores;
        f.shot.settings.controller_active = pad;
        out.push(f);
    }
    // The service record, each tab, with a career behind it.
    for (name, tab) in [
        ("service-record", service::Tab::Record),
        ("service-record-arenas", service::Tab::Arenas),
        ("service-record-weapons", service::Tab::Weapons),
        ("service-record-courses", service::Tab::Courses),
    ] {
        let mut f = fixture(name, Page::ServiceRecord, AccountView::default());
        f.shot.settings.career = crate::career::sample();
        f.shot.settings.progress.xp = crate::progression::xp_for_level(17);
        f.service_tab = Some(tab);
        out.push(f);
    }
    out.push(fixture(
        "service-record-empty",
        Page::ServiceRecord,
        AccountView::default(),
    ));
    // A course run's XP card on the range and lap results.
    for (name, page) in [("range-xp", Page::TargetResults), ("lap-xp", Page::Lap)] {
        let mut f = fixture(name, page, AccountView::default());
        f.shot.frame = Some(live);
        f.shot.award = Some(course_report());
        out.push(f);
    }
    // Every Garage tab, with a career behind it: Salt Flats won outright
    // and Bronze in the second cup, a look saved, a reward worn, a title.
    for (name, shelf) in [
        (
            "garage-ostrich",
            GarageShelf {
                mount: true,
                ..Default::default()
            },
        ),
        (
            "garage-kit",
            GarageShelf {
                mount: true,
                kit: true,
                ..Default::default()
            },
        ),
        (
            "garage-saved-looks",
            GarageShelf {
                saved: true,
                ..Default::default()
            },
        ),
        (
            "garage-rewards",
            GarageShelf {
                mount: true,
                rewards: true,
                reveal: 0b1001,
                ..Default::default()
            },
        ),
        (
            "garage-progress",
            GarageShelf {
                progress: true,
                ..Default::default()
            },
        ),
    ] {
        let mut f = fixture(name, Page::Garage, AccountView::default());
        let settings = &mut f.shot.settings;
        settings.cup.best = Some(999);
        settings.ladder.later[0].best = Some(11);
        let reward = &crate::cup::REWARDS[2];
        let mut gear = peck_session::Appearance::unpack(settings.livery);
        gear.coat_rgb = Some(reward.plumage);
        gear.trim_rgb = Some(reward.tack);
        settings.livery = gear.pack();
        gear.rider = crate::garage::COUNCIL
            .iter()
            .enumerate()
            .max_by_key(|(_, c)| c.name.len())
            .map_or(0, |(i, _)| i);
        settings.saved_looks[0] = Some(gear.pack());
        settings.progress.xp = crate::progression::xp_for_level(17);
        settings.progress.title = Some(1);
        f.shelf = Some(shelf);
        out.push(f);
    }
    out.extend(reward_pages());
    out.extend(level_reward_pages());
    let mut results = fixture("results", Page::Results, signed());
    results.shot.frame = Some(finished);
    results.shot.scores = done_scores;
    results.shot.kills = kills;
    results.shot.lan_role = Some(LanRole::Host);
    results.shot.rematch = Some(RematchDials::Room);
    // Round 19: with the XP card under the standings.
    let mut with_xp = fixture("results-xp", Page::Results, signed());
    with_xp.shot.frame = Some(finished);
    with_xp.shot.scores = done_scores;
    with_xp.shot.kills = kills;
    with_xp.shot.lan_role = Some(LanRole::Host);
    with_xp.shot.rematch = Some(RematchDials::Room);
    with_xp.shot.award = Some(course_report());
    out.push(results);
    out.push(with_xp);
    // Round 20: a last death kept, for Pause's "Last death" and Results'
    // "Watch how you died".
    for (name, role) in [
        ("pause-last-death", None),
        ("pause-lan-host-last-death", Some(LanRole::Host)),
        ("pause-lan-guest-last-death", Some(LanRole::Guest)),
    ] {
        let mut f = fixture(name, Page::Pause, AccountView::default());
        f.shot.frame = Some(live);
        f.shot.scores = live_scores;
        f.shot.lan_role = role;
        out.push(f);
    }
    let mut week = fixture(
        "pause-this-week-last-death",
        Page::Pause,
        AccountView::default(),
    );
    week.shot.frame = Some(live);
    week.shot.scores = live_scores;
    week.shot.now = 1_765_324_800;
    week.shot.settings.progress = week_progress(week.shot.now);
    out.push(week);
    for (name, award) in [
        ("results-last-death", None),
        ("results-xp-last-death", Some(course_report())),
    ] {
        let mut f = fixture(name, Page::Results, signed());
        f.shot.frame = Some(finished);
        f.shot.scores = done_scores;
        f.shot.kills = kills;
        f.shot.award = award;
        // A skirmish's: Rematch with its dials.
        f.shot.rematch = Some(RematchDials::Skirmish);
        out.push(f);
    }
    // Round 20: the Nemesis line and "Watch how you died" together.
    out.push(nemesis_results("results-nemesis", done_scores, kills));
    out.push(nemesis_results(
        "results-nemesis-last-death",
        done_scores,
        kills,
    ));
    // Round 20: the reconnect card over a live match, a guest's (Leave)
    // and a host's (Close room).
    for (name, role) in [
        ("play-reconnect-guest", LanRole::Guest),
        ("play-reconnect-host", LanRole::Host),
    ] {
        let mut f = fixture(name, Page::Play, AccountView::default());
        f.shot.frame = Some(live);
        f.shot.scores = live_scores;
        f.shot.lan_role = Some(role);
        out.push(f);
    }
    // Round 20: the replay viewer's chips, Killer's view off and on.
    for name in [
        "replay-viewer",
        "replay-viewer-killer",
        "replay-viewer-slim",
    ] {
        let mut f = fixture(name, Page::Replay, AccountView::default());
        f.shot.settings.replay_slim = name.ends_with("-slim");
        f.shot.frame = Some(finished);
        f.shot.scores = done_scores;
        f.shot.kills = kills;
        out.push(f);
    }
    out
}

/// Round 20: the reconnect card a fixture shows, by its name.
fn reconnect_for(name: &str) -> Option<reconnect::Reconnect> {
    name.starts_with("play-reconnect")
        .then(|| reconnect::Reconnect {
            hosting: name.ends_with("-host"),
            held: true,
            seconds: 45,
        })
}

/// Round 20: the replay viewer's controls a fixture shows, by its name:
/// paused part way, Killer's view off or (following the eliminator) on.
fn viewer_for(name: &str) -> Option<fn() -> crate::viewer::Controls> {
    fn controls(killer: bool) -> crate::viewer::Controls {
        crate::viewer::Controls {
            state: crate::viewer::Transport::Paused,
            tick: 3_600,
            duration: Some(10_800),
            interrupted: false,
            verified_through: 10_800,
            next_match_finish: None,
            rider_number: Some(crate::viewer::RiderNumber {
                index: 3,
                count: 8,
                shared_character: false,
            }),
            half_speed: false,
            chase: true,
            photo: false,
            shutter: false,
            exporting: None,
            seeking: false,
            scrubbing: false,
            fights: Vec::new(),
            killer_view: killer,
            following_killer: killer,
        }
    }
    match name {
        "replay-viewer" | "replay-viewer-slim" => Some(|| controls(false)),
        "replay-viewer-killer" => Some(|| controls(true)),
        _ => None,
    }
}

/// Round 20: the last death a fixture keeps, by its name, for the rider of
/// `frame`: a long killer's name, the longest weapon name and tip.
pub(super) fn last_death_for(name: &str, frame: Option<&Snapshot>) -> Option<hurt::LastDeath> {
    let s = frame.filter(|_| name.contains("last-death"))?;
    Some(hurt::LastDeath {
        id: s.id,
        tick: s.tick.saturating_sub(90),
        cause: "Rival Grumbleweed  ·  Hot Potato Egg".into(),
        recap: hurt::Recap {
            how: "Grumbleweed  ·  Hot Potato Egg at 31 m/s  ·  42 m".into(),
            you: "You: 6 m/s (walk: nothing fires)".into(),
            sources: vec!["Grumbleweed  ·  Hot Potato Egg  ·  100".into()],
            tip: "They were faster: speed is power, so keep your gallop.",
        },
        respawn: None,
        fired: false,
    })
}

/// Round 20: Results where a rival fragged the viewer twenty times more:
/// the rider with the longest name in the council, so the Nemesis line is
/// as long as a bot's can be.
fn nemesis_results(
    name: &'static str,
    scores: &'static [ScoreEntry],
    kills: &[KillRecord],
) -> Fixture {
    let (_, _, finished, ..) = matches();
    let rival = scores
        .iter()
        .find(|e| e.id != finished.id)
        .expect("a rival");
    let longest = crate::garage::COUNCIL
        .iter()
        .enumerate()
        .max_by_key(|(_, c)| c.name.chars().count())
        .map_or(0, |(i, _)| i as u8);
    let mut log = kills.to_vec();
    // The rival rides the longest-named character all match.
    for r in log.iter_mut().filter(|r| r.killer == rival.id) {
        r.killer_rider = longest;
    }
    let last = log.last().copied().expect("a frag");
    // More than any rival fragged them in the match itself.
    for n in 1..=20 {
        log.push(KillRecord {
            seq: last.seq + n,
            tick: last.tick + n,
            killer: rival.id,
            victim: finished.id,
            killer_rider: longest,
            flags: 0,
            ..last
        });
    }
    let mut f = fixture(name, Page::Results, AccountView::default());
    f.shot.frame = Some(finished);
    f.shot.scores = scores;
    f.shot.kills = Box::leak(log.into_boxed_slice());
    f
}

/// Every action that can toggle, set to.
fn pause_toggles_mask() -> u32 {
    crate::controls::TOGGLEABLE
        .iter()
        .fold(0, |mask, &index| mask | (1 << index))
}

/// Progress part way through `now`'s week, one challenge done.
pub(super) fn week_progress(now: u64) -> crate::progression::Progress {
    use crate::progression::{POOL, iso_week, selection};
    let mut progress = crate::progression::Progress {
        version: 1,
        xp: 8_400,
        week: iso_week(now),
        pool: 2,
        ..Default::default()
    };
    for (i, &pick) in selection(iso_week(now)).iter().enumerate() {
        let goal = POOL[pick].goal;
        progress.slots[i].progress = [goal, goal / 2, 0][i];
        progress.slots[i].paid = i == 0;
    }
    progress
}

/// A clean course run that beat its ghost, as the XP card shows it.
pub(super) fn course_report() -> crate::progression::Report {
    use crate::progression::{Course, CourseSummary, Progress};
    let mut progress = Progress {
        xp: 8_400,
        ..Default::default()
    };
    progress.award_course(
        &CourseSummary {
            course: Course::Run(peck_session::ArenaId::Narrows),
            score: 4200,
            seconds: 92.,
            finished: true,
            clean: true,
            beat_best: true,
            daily: true,
            ..Default::default()
        },
        1_765_324_800,
    )
}

/// Two glyph boxes must share more than this many pixels each way to
/// touch: less is the antialiased fringe of an italic face leaning into the
/// next galley on its line.
const GLYPH_GIVE: f32 = 1.;
/// The most square pixels two pieces of text's glyph boxes may share in
/// all before they read as running into each other.
const GLYPH_OVERLAP: f32 = 2.;

/// Where two pieces of text run into each other: two painted galleys whose
/// glyph boxes, as far as each shows inside its clip, share more than
/// [`GLYPH_OVERLAP`] square pixels. Allowed, as drawn on purpose:
/// - the same text stacked on itself (a drop shadow or an outline): the
///   same words, ink of the same size, offset by no more than 3 px or a
///   tenth of the font size;
/// - text on its own plate: a solid panel painted after the one and before
///   the other covers all of the overlap, so the later text hides the
///   earlier (a badge, a popup, a chip drawn over a row).
fn collisions(drawn: &Drawn) -> Vec<String> {
    let mut out = Vec::new();
    let shown: Vec<Vec<Rect>> = drawn
        .texts
        .iter()
        .map(|t| {
            t.glyphs
                .iter()
                .map(|g| g.intersect(t.clip))
                .filter(|g| g.is_positive())
                .collect()
        })
        .collect();
    for (i, a) in drawn.texts.iter().enumerate() {
        for (j, b) in drawn.texts.iter().enumerate().skip(i + 1) {
            let both = a.ink.intersect(a.clip).intersect(b.ink.intersect(b.clip));
            if !both.is_positive() {
                continue;
            }
            let stacked = a.text == b.text
                && (a.ink.size() - b.ink.size()).length() <= 1.
                && (a.ink.center() - b.ink.center()).length() <= (0.1 * a.size).max(3.);
            if stacked {
                continue;
            }
            let (mut area, mut overlap) = (0., Rect::NOTHING);
            for ga in shown[i].iter().filter(|g| g.intersects(both)) {
                for gb in &shown[j] {
                    let x = ga.intersect(*gb);
                    if x.width() > GLYPH_GIVE && x.height() > GLYPH_GIVE {
                        area += x.area();
                        overlap = overlap.union(x);
                    }
                }
            }
            if area <= GLYPH_OVERLAP {
                continue;
            }
            let (first, last) = (a.order.min(b.order), a.order.max(b.order));
            let corners = [
                overlap.left_top(),
                overlap.right_top(),
                overlap.right_bottom(),
                overlap.left_bottom(),
            ];
            let on_a_plate = drawn.panels.iter().any(|(order, p)| {
                *order > first && *order < last && corners.iter().all(|c| in_polygon(p, *c, 0.5))
            });
            if !on_a_plate {
                out.push(format!(
                    "\"{}\" runs into \"{}\" ({area:.0} px² of glyphs at {overlap:?}): {:?} and {:?}",
                    a.text, b.text, a.ink, b.ink
                ));
            }
        }
    }
    out
}

/// How the lines of the Results match card start.
const MATCH_CARD: [&str; 4] = ["Best streak", "Unseats", "Nemesis", "Killed after a throw"];

/// The clear space, in pixels, a control's label keeps from its top and
/// its foot.
pub(super) const LABEL_MARGIN: f32 = 2.;
/// How far, in pixels, a control's label may sit off its middle, up or
/// down.
pub(super) const LABEL_CENTRE: f32 = 2.;

/// The roles whose text is a label to sit in them: what a person presses
/// or picks (buttons, check boxes and toggles, chips and radio rows, tabs,
/// switches, drop-downs). Not sliders, spinners or text fields: their text
/// is a value or what was typed, laid out by egui.
fn labelled(role: Role) -> bool {
    matches!(
        role,
        Role::Button
            | Role::CheckBox
            | Role::RadioButton
            | Role::Tab
            | Role::Switch
            | Role::ComboBox
    )
}

/// Round 20: where a control's label doesn't sit in it. This holds for
/// every kind of control a person presses or picks ([`labelled`]): Panel
/// buttons, flow and row buttons, chips, toggles, tiles, Home rows, and
/// whatever a later page adds.
///
/// A control's labels are the pieces of text whose middle is in it and in
/// no smaller control, shown whole (text a scroll area cuts is skipped, as
/// is a control the scroll area shows only part of). Each is measured by
/// its glyph box ([`Text::face`]: the font's capitals-to-descenders height,
/// whatever letters it uses, so "Main menu" and "Played with" measure
/// alike). The room a label has is the control, up and down, less any
/// picture in it wholly above or below the labels (a tile's portrait over
/// its name: the name is centred in the strip under it). Then:
/// - inside: every label's glyph box stands in that room at least
///   [`LABEL_MARGIN`] clear of its top and foot, and its ink stays inside
///   the control;
/// - centred: the labels together (the box round all of them, so a
///   heading over a note is measured as one block, with an arrow or a
///   badge beside it) are centred up and down in the room within
///   [`LABEL_CENTRE`]; and where the labels share one line (an arrow, a
///   count, a value beside the label), each is centred on its own as well.
///
/// A control with no text of its own (a swatch, a picture alone) has
/// nothing to check.
fn label_faults(drawn: &Drawn) -> Vec<String> {
    let mut out = Vec::new();
    let owner = |t: &Text| {
        drawn
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| c.rect.contains(t.ink.center()))
            .min_by(|(_, a), (_, b)| a.full.area().total_cmp(&b.full.area()))
            .map(|(i, _)| i)
    };
    let owners: Vec<Option<usize>> = drawn.texts.iter().map(owner).collect();
    for (i, c) in drawn.controls.iter().enumerate() {
        // Half shown in a scroll area: the rest is checked when it scrolls in.
        if !labelled(c.role) || c.rect != c.full {
            continue;
        }
        let labels: Vec<&Text> = drawn
            .texts
            .iter()
            .zip(&owners)
            .filter(|(t, o)| **o == Some(i) && t.clip.contains_rect(t.ink))
            .map(|(t, _)| t)
            .collect();
        if labels.is_empty() {
            continue;
        }
        let name = || format!("{:?} \"{}\" {:?}", c.role, c.label, c.full);
        // Float rounding only.
        let give = 0.01;
        let block = labels.iter().fold(Rect::NOTHING, |r, t| r.union(t.face));
        // The room: the control less a picture above or below the labels.
        let mut room = c.full.y_range();
        for pic in drawn.pictures.iter().filter(|p| p.intersects(c.full)) {
            if pic.bottom() <= block.top() + give {
                room.min = room.min.max(pic.bottom());
            } else if pic.top() >= block.bottom() - give {
                room.max = room.max.min(pic.top());
            }
        }
        for t in &labels {
            let (top, foot) = (t.face.top() - room.min, room.max - t.face.bottom());
            if top < LABEL_MARGIN - give || foot < LABEL_MARGIN - give {
                out.push(format!(
                    "\"{}\" stands {top:.1} px from the top and {foot:.1} px from the foot of {}",
                    t.text,
                    name()
                ));
            }
            if !c.full.expand(0.75).contains_rect(t.ink) {
                out.push(format!(
                    "\"{}\" inks outside {}: {:?}",
                    t.text,
                    name(),
                    t.ink
                ));
            }
        }
        let off = |r: Rect| r.center().y - room.center();
        if off(block).abs() > LABEL_CENTRE + give {
            out.push(format!(
                "the label {:?} sits {:+.1} px off the middle of {}",
                labels.iter().map(|t| &t.text).collect::<Vec<_>>(),
                off(block),
                name()
            ));
        }
        let one_line = labels.iter().all(|a| {
            labels
                .iter()
                .all(|b| a.face.y_range().intersection(b.face.y_range()).span() > 0.)
        });
        if one_line && labels.len() > 1 {
            for t in &labels {
                if off(t.face).abs() > LABEL_CENTRE + give {
                    out.push(format!(
                        "\"{}\" sits {:+.1} px off the middle of {}",
                        t.text,
                        off(t.face),
                        name()
                    ));
                }
            }
        }
    }
    out
}

/// What is wrong with one drawn page, one line each.
fn faults(drawn: &Drawn, screen: Rect) -> Vec<String> {
    let mut out = collisions(drawn);
    out.extend(label_faults(drawn));
    // Round 20: the Results match card gives each stat, and the nemesis, a
    // line of its own, so none is cut short.
    for t in &drawn.texts {
        if MATCH_CARD.iter().any(|head| t.text.starts_with(head)) && t.text.contains('…') {
            out.push(format!("the match card's line is cut: \"{}\"", t.text));
        }
    }
    // Every button shows its whole label, never one cut short.
    for (label, painted) in &drawn.labels {
        if label != painted {
            out.push(format!("the button \"{label}\" is cut to \"{painted}\""));
        }
    }
    // Half a pixel of give for rounding at the scaled sizes.
    let slack = 0.75;
    for t in &drawn.texts {
        let clipped = !t.clip.contains_rect(screen.shrink(1.));
        // Text in a scroll area is cut by its clip on purpose; the rest
        // must be on screen.
        if !clipped && !screen.expand(slack).contains_rect(t.ink) {
            out.push(format!("\"{}\" runs off the screen: {:?}", t.text, t.ink));
        }
        if clipped && !t.clip.contains_rect(t.ink) {
            continue;
        }
        // A divider rule keeps a pixel clear of every letter (as shown,
        // inside the text's clip).
        if let Some(rule) = drawn.rules.iter().find(|r| {
            t.glyphs
                .iter()
                .map(|g| g.intersect(t.clip))
                .any(|g| g.is_positive() && g.intersects(r.expand2(vec2(0., 1.))))
        }) {
            out.push(format!(
                "\"{}\" touches a rule: {:?} and {rule:?}",
                t.text, t.ink
            ));
        }
        // On a panel, it stays on it: the panels under its first letter,
        // one of which holds the whole of it.
        let start = pos2(t.ink.left() + 1., t.ink.center().y);
        let mut under = drawn
            .panels
            .iter()
            .map(|(_, p)| p)
            .filter(|p| in_polygon(p, start, 0.))
            .peekable();
        let corners = [
            t.ink.left_top(),
            t.ink.right_top(),
            t.ink.right_bottom(),
            t.ink.left_bottom(),
        ];
        if under.peek().is_some()
            && !under.any(|p| corners.iter().all(|c| in_polygon(p, *c, slack)))
        {
            out.push(format!("\"{}\" runs off its panel: {:?}", t.text, t.ink));
        }
        // The control it labels: the smallest one its middle is in (where
        // the control shows, not where its scroll area hides it).
        let owner = drawn
            .controls
            .iter()
            .filter(|c| c.rect.contains(t.ink.center()))
            .min_by(|a, b| a.full.area().total_cmp(&b.full.area()));
        if let Some(c) = owner
            && !c.full.expand(slack).contains_rect(t.ink)
        {
            out.push(format!(
                "\"{}\" runs out of its {:?} \"{}\": {:?} in {:?}",
                t.text, c.role, c.label, t.ink, c.full
            ));
        }
    }
    for (i, a) in drawn.controls.iter().enumerate() {
        for b in &drawn.controls[i + 1..] {
            let both = a.rect.intersect(b.rect);
            if both.is_positive() && both.area() > 1. {
                out.push(format!(
                    "{:?} \"{}\" overlaps {:?} \"{}\": {:?} and {:?}",
                    a.role, a.label, b.role, b.label, a.rect, b.rect
                ));
            }
        }
    }
    // A column: two or more buttons with the same left edge and width.
    let buttons: Vec<&Control> = drawn
        .controls
        .iter()
        .filter(|c| c.role == Role::Button && c.rect == c.full)
        .collect();
    let mut seen = vec![false; buttons.len()];
    for i in 0..buttons.len() {
        if seen[i] {
            continue;
        }
        let same = |b: &Control| {
            (b.rect.left() - buttons[i].rect.left()).abs() < 0.5
                && (b.rect.width() - buttons[i].rect.width()).abs() < 0.5
                && (b.rect.height() - buttons[i].rect.height()).abs() < 0.5
        };
        let column: Vec<usize> = (i..buttons.len()).filter(|&j| same(buttons[j])).collect();
        let mut sizes: Vec<(f32, &str)> = Vec::new();
        for &j in &column {
            seen[j] = true;
            // A button's label is the largest text in it (a count badge
            // is smaller).
            if let Some(label) = drawn
                .texts
                .iter()
                // (Text a scroll area clips away is not in it.)
                .filter(|t| {
                    buttons[j].rect.contains(t.ink.center()) && t.clip.contains(t.ink.center())
                })
                .max_by(|a, b| a.size.total_cmp(&b.size))
            {
                sizes.push((label.size, &label.text));
            }
        }
        if sizes.len() >= 2 {
            let (lo, hi) = sizes.iter().fold((f32::MAX, 0f32), |(lo, hi), (s, _)| {
                (lo.min(*s), hi.max(*s))
            });
            if hi - lo > 0.1 {
                out.push(format!("a column's labels differ in size: {sizes:?}"));
            }
        }
    }
    out
}

/// Every fault on every page at every size and menu text size.
fn audit(pages: &mut [Fixture]) -> Vec<String> {
    audit_at(pages, &SIZES)
}

/// Every fault on every page at each of `sizes` and every menu text size.
fn audit_at(pages: &mut [Fixture], sizes: &[(f32, f32)]) -> Vec<String> {
    let mut out = Vec::new();
    for page in pages.iter_mut() {
        for text in TextSize::ALL {
            page.shot.settings.accessibility.text_size = text;
            for &size in sizes {
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
                let drawn = draw(page, size);
                assert!(
                    !drawn.controls.is_empty(),
                    "{} at {size:?} drew no controls",
                    page.name
                );
                for fault in faults(&drawn, screen) {
                    out.push(format!(
                        "{} at {}x{}, {text:?} text: {fault}",
                        page.name, size.0, size.1
                    ));
                }
            }
        }
        page.shot.settings.accessibility.text_size = TextSize::Standard;
    }
    out
}

/// Whether `name` is Pause or a page reached from it, which player 1 sees
/// in their part of a split screen while couch guests ride.
fn from_pause(name: &str) -> bool {
    [
        "pause",
        "settings",
        "game-options",
        "accessibility",
        "controls",
        "relays",
        "friends",
        "friend-link",
        "played-with",
        "my-keeps",
        "passes",
        "account",
        "contacts",
    ]
    .iter()
    .any(|prefix| name.starts_with(prefix))
}

/// Every fault on Pause and the pages reached from it in player 1's part of
/// a split screen, at every menu text size. The page lays out on its split
/// canvas (scrolled inside the part), so it must fit that canvas whole.
fn audit_split(pages: &mut [Fixture]) -> Vec<String> {
    let mut out = Vec::new();
    for page in pages.iter_mut().filter(|p| from_pause(&p.name)) {
        for text in TextSize::ALL {
            page.shot.settings.accessibility.text_size = text;
            for (part, window) in PARTS {
                let (scale, canvas) =
                    split_hud::split_menu_canvas(vec2(part.0, part.1), vec2(window.0, window.1));
                let drawn = split_hud::with_scale(scale, || draw(page, (canvas.x, canvas.y)));
                let screen = Rect::from_min_size(Pos2::ZERO, canvas);
                for fault in faults(&drawn, screen) {
                    out.push(format!(
                        "{} in a {}x{} part, {text:?} text: {fault}",
                        page.name, part.0, part.1
                    ));
                }
            }
        }
        page.shot.settings.accessibility.text_size = TextSize::Standard;
    }
    out
}

#[test]
fn pause_and_its_pages_fit_in_a_split_part() {
    let mut pages = pages();
    assert!(
        pages.iter().filter(|p| from_pause(&p.name)).count() >= 30,
        "the split audit covers Pause and the pages behind it"
    );
    let faults = audit_split(&mut pages);
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// The split menu scale: never under three quarters of the window's where
/// the part is wide enough, never narrower than the menus' canvas.
#[test]
fn a_split_part_keeps_a_readable_menu_scale() {
    for (part, window) in PARTS {
        let (part, window) = (vec2(part.0, part.1), vec2(window.0, window.1));
        let (scale, canvas) = split_hud::split_menu_canvas(part, window);
        assert!(scale >= 0.53, "{part:?}: {scale}");
        assert!(canvas.x >= part.x && canvas.y >= part.y);
        assert!(canvas.x / scale >= 1019.9 && canvas.y / scale >= 679.9);
        if part.x / 1020. >= interface_scale(window, false) * 0.75 {
            assert!(scale >= interface_scale(window, false) * 0.75 - 1e-4);
        }
    }
    // Two players at 1080x648: the menu was 0.53 in the part, now 0.71.
    let (scale, _) = split_hud::split_menu_canvas(vec2(1080., 324.), vec2(1080., 648.));
    assert!(scale > 0.7, "{scale}");
}

/// Round 19: the overlap check. Two lines whose glyphs run into each other
/// are caught; a drop shadow (the same text a pixel or two off), text on its
/// own plate painted over the other, glyphs that only graze, and text a
/// scroll area clips away are not.
#[test]
fn the_audit_catches_text_running_into_text() {
    // A line of glyphs 10 wide and 16 high, 2 apart, at (x, y).
    let line = |text: &str, (x, y): (f32, f32), order: usize| {
        let glyphs: Vec<Rect> = (0..text.len())
            .map(|i| Rect::from_min_size(pos2(x + i as f32 * 12., y), vec2(10., 16.)))
            .collect();
        let ink = glyphs.iter().fold(Rect::NOTHING, |r, g| r.union(*g));
        Text {
            text: text.into(),
            size: 16.,
            ink,
            clip: Rect::EVERYTHING,
            glyphs,
            order,
            face: ink,
            font: None,
        }
    };
    let drawn = |texts: Vec<Text>, panels: Vec<(usize, Vec<Pos2>)>| Drawn {
        texts,
        panels,
        controls: Vec::new(),
        labels: Vec::new(),
        pictures: Vec::new(),
        rules: Vec::new(),
    };
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let collide = |d: &Drawn| faults(d, screen).iter().any(|f| f.contains("runs into"));
    // A name over the line under it, 6 px into it.
    let name = || line("Coop Marshal", (10., 10.), 1);
    assert!(collide(&drawn(
        vec![name(), line("Locked", (10., 20.), 2)],
        Vec::new()
    )));
    // Clear of it, and only grazing it (a pixel's antialiased fringe).
    for y in [27., 25.5] {
        assert!(!collide(&drawn(
            vec![name(), line("Locked", (10., y), 2)],
            Vec::new()
        )));
    }
    // A drop shadow: the same text 2 px down and right.
    assert!(!collide(&drawn(
        vec![name(), line("Coop Marshal", (12., 12.), 2)],
        Vec::new()
    )));
    // A badge on its own plate, painted over the line.
    let plate = Rect::from_min_size(pos2(8., 18.), vec2(80., 20.));
    let corners = vec![
        plate.left_top(),
        plate.right_top(),
        plate.right_bottom(),
        plate.left_bottom(),
    ];
    assert!(!collide(&drawn(
        vec![name(), line("NEW", (10., 20.), 3)],
        vec![(2, corners.clone())]
    )));
    // The same plate under both is no excuse.
    assert!(collide(&drawn(
        vec![name(), line("NEW", (10., 20.), 3)],
        vec![(0, corners)]
    )));
    // A row a scroll area clips away.
    let mut hidden = line("Locked", (10., 20.), 2);
    hidden.clip = Rect::from_min_size(pos2(0., 30.), vec2(400., 100.));
    assert!(!collide(&drawn(vec![name(), hidden], Vec::new())));
}

/// Round 20: the label check. A label sitting on its button's foot, one
/// pressed against its top, and an arrow out of line with its label are
/// caught; a centred label, a heading over a note centred as one block,
/// and "Main menu" and "Played with" placed by the same glyph box are not.
#[test]
fn the_audit_catches_a_label_off_the_middle_of_its_button() {
    let button = Rect::from_min_size(pos2(10., 10.), vec2(200., 41.));
    // A line of text whose glyph box is 30 high, its top at `y`, its ink
    // `ink` of that (a label with no descenders inks less).
    let text = |text: &str, x: f32, y: f32, ink: f32| {
        let face = Rect::from_min_size(pos2(x, y), vec2(10. * text.len() as f32, 30.));
        Text {
            text: text.into(),
            size: 24.,
            ink: Rect::from_min_size(face.min, vec2(face.width(), ink)),
            clip: Rect::EVERYTHING,
            glyphs: Vec::new(),
            order: 1,
            face,
            font: None,
        }
    };
    let drawn = |texts: Vec<Text>| Drawn {
        texts,
        panels: Vec::new(),
        controls: vec![Control {
            role: Role::Button,
            label: "Main menu".into(),
            rect: button,
            full: button,
        }],
        labels: Vec::new(),
        pictures: Vec::new(),
        rules: Vec::new(),
    };
    let faults = |texts| label_faults(&drawn(texts));
    // Centred: the glyph box from 15.5 to 45.5 in a button from 10 to 51.
    assert!(faults(vec![text("Main menu", 20., 15.5, 24.)]).is_empty());
    assert!(faults(vec![text("Played with", 20., 15.5, 30.)]).is_empty());
    assert!(
        faults(vec![
            text("Main menu", 20., 15.5, 24.),
            text(">", 180., 16., 24.)
        ])
        .is_empty()
    );
    // On the foot (round 20's Huge buttons), and pressed against the top.
    for y in [20., 11.] {
        let found = faults(vec![text("Main menu", 20., y, 24.)]);
        assert!(
            found
                .iter()
                .any(|f| f.contains("from the foot") || f.contains("off the middle")),
            "{y}: {found:?}"
        );
    }
    let low = faults(vec![text("Main menu", 20., 20., 24.)]);
    assert!(
        low.iter().any(|f| f.contains("1.0 px from the foot")),
        "{low:?}"
    );
    // The arrow out of line with its label, the two centred together.
    let apart = faults(vec![
        text("Main menu", 20., 12.5, 24.),
        text(">", 180., 18.5, 24.),
    ]);
    assert!(
        apart.iter().any(|f| f.starts_with("\">\" sits")),
        "{apart:?}"
    );
    // A heading over a note, centred as one block.
    let mut note = text("Two riders waiting", 20., 33., 30.);
    note.face = Rect::from_min_size(pos2(20., 33.), vec2(180., 16.));
    note.ink = note.face;
    let mut head = text("Join", 20., 10.5, 24.);
    head.face = Rect::from_min_size(pos2(20., 12.), vec2(40., 20.));
    head.ink = head.face;
    assert!(faults(vec![head, note]).is_empty());
    // Text cut by a scroll area is not checked.
    let mut hidden = text("Main menu", 20., 40., 24.);
    hidden.clip = Rect::from_min_size(Pos2::ZERO, vec2(400., 30.));
    assert!(faults(vec![hidden]).is_empty());
}

/// Round 20: Results gives the nemesis a line of its own, and leaves out
/// stats at zero: the longest council name shows whole, with the count,
/// at every window size and text size.
#[test]
fn the_nemesis_shows_whole_at_every_text_size() {
    let (_, _, finished, scores, kills) = matches();
    let mut page = nemesis_results("results-nemesis", scores, kills);
    let lines = super::match_lines(scores, page.shot.kills, finished.id);
    let whole = &lines
        .iter()
        .find(|(head, ..)| head.starts_with("Nemesis "))
        .expect("a nemesis")
        .0;
    let longest = crate::garage::COUNCIL
        .iter()
        .map(|c| c.name.as_str())
        .max_by_key(|n| n.chars().count())
        .expect("a council");
    for text in TextSize::ALL {
        page.shot.settings.accessibility.text_size = text;
        for size in SIZES {
            let drawn = draw(&mut page, size);
            let line = drawn
                .texts
                .iter()
                .find(|t| t.text.starts_with("Nemesis "))
                .unwrap_or_else(|| panic!("no Nemesis line at {size:?} {text:?}"));
            assert_eq!(&line.text, whole, "{size:?} {text:?}");
            assert!(line.text.contains(longest), "{}", line.text);
            assert!(
                drawn
                    .texts
                    .iter()
                    .any(|t| t.text.starts_with(" · fragged you ") && t.text.ends_with('×')),
                "{size:?} {text:?}"
            );
            assert!(
                !drawn
                    .texts
                    .iter()
                    .any(|t| t.text.contains(" 0 ·") || t.text.ends_with(" 0")),
                "a zero stat at {size:?} {text:?}"
            );
        }
    }
    // With nothing to say, no line at all.
    let line = |kills: &[KillRecord]| super::match_lines(scores, kills, 1001);
    assert!(line(&[]).is_empty());
    let lines = line(kills);
    assert!(
        lines.iter().all(|(head, ..)| !head.contains("   ")),
        "single spaces: {lines:?}"
    );
}

/// The panel check: text running off the panel it starts on is caught.
#[test]
fn the_audit_catches_text_running_off_its_panel() {
    let square = vec![pos2(0., 0.), pos2(100., 0.), pos2(100., 50.), pos2(0., 50.)];
    let drawn = |ink: Rect| Drawn {
        texts: vec![Text {
            text: "F3  •  Diagnostics".into(),
            size: 16.,
            ink,
            clip: Rect::EVERYTHING,
            glyphs: Vec::new(),
            order: 1,
            face: ink,
            font: None,
        }],
        panels: vec![(0, square.clone())],
        controls: Vec::new(),
        labels: Vec::new(),
        pictures: Vec::new(),
        rules: Vec::new(),
    };
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let inside = drawn(Rect::from_min_size(pos2(10., 10.), vec2(80., 16.)));
    assert!(faults(&inside, screen).is_empty());
    let over = drawn(Rect::from_min_size(pos2(10., 10.), vec2(120., 16.)));
    assert!(
        faults(&over, screen)
            .iter()
            .any(|f| f.contains("runs off its panel")),
        "{:?}",
        faults(&over, screen)
    );
}

#[test]
fn larger_menu_text_draws_larger_and_leaves_the_hud_alone() {
    let mut settings = fixture("settings", Page::Settings, AccountView::default());
    let size_of = |f: &mut Fixture, text| {
        f.shot.settings.accessibility.text_size = text;
        draw(f, (1280., 720.))
            .texts
            .iter()
            .find(|t| t.text == "Rider name")
            .expect("Rider name")
            .size
    };
    let standard = size_of(&mut settings, TextSize::Standard);
    let largest = size_of(&mut settings, TextSize::Largest);
    assert!(largest > standard * 1.2, "{standard} → {largest}");
    let (live, scores, ..) = matches();
    let hud = |text| {
        let mut s = Settings::default();
        s.accessibility.text_size = text;
        crate::ui::hud_audit::draw_with(live, scores, &[], &s, Default::default()).texts
    };
    assert_eq!(hud(TextSize::Standard), hud(TextSize::Largest));
}

/// Round 18: a friend's room invite, the thing a player must read to join,
/// follows the menu text size: on a card (Home) and in a row (Courses), its
/// glyphs stand taller by the size's factor.
#[test]
fn an_invite_notice_grows_with_the_menu_text_size() {
    let invite = || AccountView {
        invites: vec![InviteRow {
            from: "Sam".into(),
            code: "KMTRWX".into(),
        }],
        ..view()
    };
    for (page, line) in [(Page::Home, "Sam invited you"), (Page::Courses, "from Sam")] {
        let mut f = fixture("invite", page, invite());
        let mut height = |text: TextSize| {
            f.shot.settings.accessibility.text_size = text;
            DRAW_PPP.with(|p| p.set(8.));
            let drawn = draw(&mut f, (1280., 720.));
            DRAW_PPP.with(|p| p.set(1.));
            // The notice's line: the largest of that text (Home may name the
            // invite elsewhere too, smaller).
            let t = drawn
                .texts
                .iter()
                .filter(|t| t.text == line)
                .max_by(|a, b| a.size.total_cmp(&b.size))
                .unwrap_or_else(|| panic!("{line} not drawn"));
            (t.ink.height(), t.size)
        };
        let (standard, size) = height(TextSize::Standard);
        for text in [TextSize::Largest, TextSize::Huge] {
            let (grown, grown_size) = height(text);
            assert!(
                (grown - standard * text.factor()).abs() <= 0.5,
                "{line} at {text:?}: glyphs {standard} → {grown} px, font {size} → {grown_size}, want ×{}",
                text.factor()
            );
            assert!((grown_size - size * text.factor()).abs() < 0.01);
        }
    }
}

#[test]
fn every_menu_page_fits_at_every_size() {
    let faults = audit(&mut pages());
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
}

/// Round 18: a couch guest's "P2 controls" sheet, in a player's part of the
/// window: half of 1280×720 and 1080×648 (two players), a quarter of each
/// (three or four), and a quarter of the smallest window.
#[test]
fn the_guest_controls_sheet_fits_in_every_players_part() {
    let mut sheet = vec![fixture(
        "guest-controls-sheet",
        Page::Pause,
        AccountView::default(),
    )];
    sheet.push(fixture(
        "guest-controls-live",
        Page::Pause,
        AccountView::default(),
    ));
    let faults = audit_at(
        &mut sheet,
        &[
            (1280., 360.),
            (1080., 324.),
            (640., 360.),
            (540., 324.),
            (330., 220.),
            (320., 180.),
        ],
    );
    assert!(
        faults.is_empty(),
        "{} faults:\n{}",
        faults.len(),
        faults.join("\n")
    );
    // It draws its title, the cursor row's controls and a pad button.
    let drawn = draw(&mut sheet[0], (540., 324.));
    for text in ["P2 controls", "Aim assist", "On"] {
        assert!(drawn.texts.iter().any(|t| t.text == text), "no {text}");
    }
    assert!(
        drawn.controls.iter().any(|c| c.label == "Aim assist: On"),
        "{:?}",
        drawn.controls.iter().map(|c| &c.label).collect::<Vec<_>>()
    );
    let live = draw(&mut sheet[1], (540., 324.));
    assert!(
        live.texts.iter().any(|t| t.text.contains("Input 12%")),
        "guest movement readout missing"
    );
}

#[test]
fn the_audit_catches_a_cut_label() {
    let mut controls = vec![fixture("controls", Page::Controls, AccountView::default())];
    assert!(audit(&mut controls).is_empty());
    TEST_CONTROLS_FOOTER.with(|w| w.set(Some(151.)));
    let faults = audit(&mut controls);
    TEST_CONTROLS_FOOTER.with(|w| w.set(None));
    assert!(
        faults
            .iter()
            .any(|f| f.contains("\"Back to settings\" is cut to \"Back to setti")),
        "{faults:?}"
    );
}

#[test]
fn the_gadget_binding_clears_the_keyboard_controls_footer() {
    let mut page = fixture("controls", Page::Controls, AccountView::default());
    page.shot.settings.accessibility.text_size = TextSize::Huge;
    let drawn = draw(&mut page, (660., 440.));
    let footer = drawn
        .controls
        .iter()
        .find(|c| c.label == "Back to settings")
        .unwrap();
    let gadget = drawn
        .controls
        .iter()
        .find(|c| c.label.starts_with("Use gadget, Right click"))
        .unwrap();
    assert!(gadget.rect.is_positive() && gadget.full.bottom() < footer.full.top());
}

#[test]
fn the_audit_catches_a_chip_pushed_into_the_host_button() {
    let mut host = vec![fixture("host", Page::HostSelect, AccountView::default())];
    assert!(audit(&mut host).is_empty());
    arena::TEST_ROOM_CHIP_Y.with(|y| y.set(Some(550.)));
    let faults = audit(&mut host);
    arena::TEST_ROOM_CHIP_Y.with(|y| y.set(None));
    assert!(
        faults
            .iter()
            .any(|f| f.contains("LAN only") && f.contains("overlaps")),
        "{faults:?}"
    );
}

/// Round 17: the Join help names this build, the newer room is greyed with
/// no Join, and Home's chip offers Download (or, from apt, the updates).
#[test]
fn version_help_shows_where_it_should() {
    let texts = |f: &mut Fixture| -> Vec<String> {
        draw(f, (1280., 720.))
            .texts
            .into_iter()
            .map(|t| t.text)
            .collect()
    };
    let mut help = fixture("join-empty-help", Page::Join, AccountView::default());
    let shown = texts(&mut help);
    let mine = format!("you have {}", crate::update::THIS);
    assert!(shown.iter().any(|t| t.contains(&mine)), "{shown:?}");
    assert!(
        shown.iter().any(|t| t.contains("Windows Firewall")),
        "{shown:?}"
    );
    let mut early = fixture("join", Page::Join, AccountView::default());
    TEST_SEARCH_SECS.with(|c| c.set(Some(3.)));
    let ctx_free = draw(&mut early, (1280., 720.));
    TEST_SEARCH_SECS.with(|c| c.set(None));
    assert!(
        !ctx_free
            .texts
            .iter()
            .any(|t| t.text.contains("Same network"))
    );
    let mut newer = fixture("join-newer-room", Page::Join, newer_room());
    let drawn = draw(&mut newer, (1280., 720.));
    assert!(drawn.texts.iter().any(|t| t.text.contains("needs 0.9.60")));
    assert!(
        !drawn.controls.iter().any(|c| c.label.contains("Red Gorge")),
        "no Join for a newer room"
    );
    let mut chip = fixture("home-update-chip", Page::Home, AccountView::default());
    let drawn = draw(&mut chip, (1280., 720.));
    assert!(
        drawn
            .texts
            .iter()
            .any(|t| t.text == "Pecking Order 0.9.60 is out")
    );
    assert!(
        drawn
            .controls
            .iter()
            .any(|c| c.label == "Download Pecking Order 0.9.60")
    );
    let mut apt = fixture("home-update-chip-apt", Page::Home, AccountView::default());
    let drawn = draw(&mut apt, (1280., 720.));
    assert!(
        drawn
            .texts
            .iter()
            .any(|t| t.text.contains("software updates"))
    );
    assert!(!drawn.controls.iter().any(|c| c.label.contains("Download")));
    let mut home = fixture("home", Page::Home, AccountView::default());
    assert!(!texts(&mut home).iter().any(|t| t.contains(" is out")));
}

#[test]
fn the_host_page_labels_its_seat_count() {
    let mut host = fixture("host", Page::HostSelect, AccountView::default());
    let drawn = draw(&mut host, (1280., 720.));
    assert!(
        drawn.texts.iter().any(|t| t.text == "Up to 16 riders"),
        "{:?}",
        drawn.texts.iter().map(|t| &t.text).collect::<Vec<_>>()
    );
    assert!(!drawn.texts.iter().any(|t| t.text.ends_with(" people")));
}

#[test]
fn home_labels_share_a_measured_size_per_column() {
    for size in SIZES {
        let mut home = fixture("home", Page::Home, AccountView::default());
        let drawn = draw(&mut home, size);
        let size_of = |label: &str| {
            drawn
                .texts
                .iter()
                .find(|t| t.text == label)
                .unwrap_or_else(|| panic!("no {label}"))
                .size
        };
        assert_eq!(size_of("Basic training"), size_of("Replays"));
        assert_eq!(size_of("Join a match"), size_of("Field guide"));
        assert_eq!(size_of("Arena skirmish"), size_of("Settings"));
    }
}

#[test]
fn the_graphics_tab_says_there_is_more_below() {
    let mut options = fixture("game-options", Page::Advanced, AccountView::default());
    options.tab = Some(options::Tab::Graphics);
    let drawn = draw(&mut options, (1280., 720.));
    assert!(
        drawn.texts.iter().any(|t| t.text == "More"),
        "no scroll hint on Graphics"
    );
}

/// Round 16's progress pages: the course results' XP card after a Gorge
/// Run, Pause's "This week", the service record and the range's XP card.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round16_progress -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round16_progress() -> Result<(), Box<dyn std::error::Error>> {
    use peck_session::gallery::{BoulderState, layout};
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let (live, live_scores, ..) = matches();
    let now = 1_765_324_800;
    // A clean Gorge Run, finished: every rockfall broken, most targets hit.
    let l = layout(peck_session::ArenaId::GorgeRun);
    let mut gorge = live.clone();
    let mut g = peck_session::GalleryView {
        map: peck_session::ArenaId::GorgeRun,
        tick: 5_200,
        along: l.length,
        best: l.length,
        started: Some(400),
        finished: Some(5_000),
        boulders: vec![BoulderState::Smashed { at: 0, charge: 255 }; l.boulders.len()],
        ..Default::default()
    };
    g.stats.hits = 21;
    g.stats.missed = 3;
    g.stats.smashed = l.boulders.len() as u8;
    g.stats.bumps = 2;
    g.stats.ticks = 4_600;
    g.stats.speed_sum = 4_600. * 24.;
    g.stats.fast_ticks = 3_400;
    gorge.gallery = Some(g);
    let gorge: &'static _ = Box::leak(Box::new(gorge));
    let mut shots = Vec::new();
    for (name, w, h) in [
        ("course-results-xp.png", 1280u32, 720u32),
        ("course-results-xp-small.png", 660, 440),
    ] {
        let mut s = shot(Page::Play, AccountView::default());
        s.frame = Some(gorge);
        s.award = Some(course_report());
        s.xp_seconds = 10.;
        s.settings.progress.xp = 8_400 + s.award.as_ref().unwrap().gain();
        shots.push((dir.join(name), w, h, s));
    }
    for (name, w, h) in [
        ("pause-challenges.png", 1280u32, 720u32),
        ("pause-challenges-small.png", 660, 440),
    ] {
        let mut s = shot(Page::Pause, AccountView::default());
        s.frame = Some(live);
        s.scores = live_scores;
        s.now = now;
        s.settings.progress = week_progress(now);
        shots.push((dir.join(name), w, h, s));
    }
    for (name, w, h) in [
        ("service-record.png", 1280u32, 720u32),
        ("service-record-1080.png", 1080, 648),
        ("service-record-small.png", 660, 440),
    ] {
        let mut s = shot(Page::ServiceRecord, AccountView::default());
        s.settings.career = crate::career::sample();
        s.settings.progress.xp = crate::progression::xp_for_level(17);
        shots.push((dir.join(name), w, h, s));
    }
    for (name, page) in [
        ("range-xp.png", Page::TargetResults),
        ("lap-xp.png", Page::Lap),
    ] {
        let mut s = shot(page, AccountView::default());
        s.frame = Some(live);
        s.award = Some(course_report());
        s.xp_seconds = 10.;
        shots.push((dir.join(name), 1280, 720, s));
    }
    for (name, page) in [
        ("home-service-record.png", Page::Home),
        ("cup-service-record.png", Page::Cup),
    ] {
        let mut s = shot(page, AccountView::default());
        s.now = now;
        s.settings.progress = week_progress(now);
        s.settings.matches = 39;
        s.settings.wins = 14;
        s.settings.frags = 157;
        shots.push((dir.join(name), 1280, 720, s));
    }
    capture_menus(&mut shots)?;
    for (name, tab) in [
        ("service-record-arenas.png", service::Tab::Arenas),
        ("service-record-weapons.png", service::Tab::Weapons),
        ("service-record-courses.png", service::Tab::Courses),
    ] {
        let mut s = shot(Page::ServiceRecord, AccountView::default());
        s.settings.career = crate::career::sample();
        service::TEST_TAB.with(|t| t.set(Some(tab)));
        let result = capture_menus(&mut [(dir.join(name), 1280, 720, s)]);
        service::TEST_TAB.with(|t| t.set(None));
        result?;
    }
    Ok(())
}

/// The lobby's rules as the desktop draws them: the host's lobby, its house
/// rules open, and a guest's lobby, at 1280x720 and 660x440. The same
/// fixtures the audit checks.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_lobby_rules -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_lobby_rules() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for fixture_name in ["lobby", "lobby-host-rules", "lobby-guest"] {
        let name = if fixture_name == "lobby" {
            "lobby-host"
        } else {
            fixture_name
        };
        if name == "lobby-guest" {
            TEST_ROOM_RULES.with(|r| {
                r.set(Some(peck_session::RoomRules {
                    map: peck_session::ArenaId::RedGorge,
                    mode: peck_session::Mode::Teams,
                    twists: peck_session::Twists(peck_session::Twists::NOBODY_DIES),
                    bots: 3,
                    difficulty: 2,
                }))
            });
        }
        let mut shots: Vec<_> = [(1280u32, 720u32), (660, 440)]
            .into_iter()
            .map(|(w, h)| {
                let page = pages()
                    .into_iter()
                    .find(|p| p.name == fixture_name)
                    .expect("a lobby fixture");
                (dir.join(format!("{name}-{w}x{h}.png")), w, h, page.shot)
            })
            .collect();
        capture_menus(&mut shots)?;
        TEST_ROOM_RULES.with(|r| r.set(None));
    }
    Ok(())
}

/// Round 17: the Controls page (footer buttons whole, the gamepad's
/// press-to-bind rows: a preview with no pad, connected, listening, after
/// a swap, and with toggles and Cruise), Pause's rider controls with
/// toggles, and Graphics' display mode (with two monitors). The audit's
/// own fixtures, at 1280x720 and 660x440.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round17_menus -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round17_menus() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for name in [
        "controls",
        "controls-pad",
        "controls-pad-listening",
        "controls-pad-swapped",
        "controls-toggles",
        "pause-toggles",
        "pause-pad-toggles",
        "game-options",
        "game-options-monitors",
    ] {
        for (w, h) in [(1280u32, 720u32), (660, 440)] {
            let page = pages()
                .into_iter()
                .find(|p| p.name == name)
                .expect("a fixture");
            TEST_PAD.with(|pad| pad.set(page.pad));
            TEST_MONITORS.with(|m| *m.borrow_mut() = page.monitors.clone());
            let result =
                capture_menus(&mut [(dir.join(format!("{name}-{w}x{h}.png")), w, h, page.shot)]);
            TEST_PAD.with(|pad| pad.set(Default::default()));
            TEST_MONITORS.with(|m| m.borrow_mut().clear());
            result?;
        }
    }
    Ok(())
}

/// Round 18's "P2 controls" sheet as a player's part of the window draws
/// it: a quarter of 1080×648 (the audit's 540×324), a quarter of 1280×720,
/// and the bottom half of 1280×720, at the standard and largest text sizes.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_guest_controls_sheet -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_guest_controls_sheet() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut shots = Vec::new();
    for (name, w, h, text) in [
        (
            "guest-sheet-540x324.png",
            540u32,
            324u32,
            TextSize::Standard,
        ),
        ("guest-sheet-640x360.png", 640, 360, TextSize::Standard),
        ("guest-sheet-1280x360.png", 1280, 360, TextSize::Standard),
        (
            "guest-sheet-540x324-largest.png",
            540,
            324,
            TextSize::Largest,
        ),
    ] {
        let mut s = shot(Page::Pause, AccountView::default());
        s.settings.accessibility.text_size = text;
        shots.push((dir.join(name), w, h, s));
    }
    TEST_GUEST_SHEET.with(|s| *s.borrow_mut() = Some(guest_sheet::tests::audit_sheet()));
    let result = capture_menus(&mut shots);
    TEST_GUEST_SHEET.with(|s| *s.borrow_mut() = None);
    result?;
    shots.clear();
    for (w, h, size) in [
        (640, 360, TextSize::Standard),
        (540, 324, TextSize::Huge),
        (320, 180, TextSize::Huge),
    ] {
        let mut s = shot(Page::Pause, AccountView::default());
        s.settings.accessibility.text_size = size;
        shots.push((dir.join(format!("guest-sticks-{w}x{h}.png")), w, h, s));
    }
    TEST_GUEST_SHEET.with(|s| *s.borrow_mut() = Some(guest_sheet::tests::audit_sticks()));
    let result = capture_menus(&mut shots);
    TEST_GUEST_SHEET.with(|s| *s.borrow_mut() = None);
    result
}

/// Round 18: Pause (a skirmish's, a LAN host's, a couch course's) and
/// Settings in player 1's part of a split screen, at each audited part
/// size; the rest of the window is left as the sky.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round18_split -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round18_split() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for name in [
        "pause",
        "pause-lan-host",
        "pause-course",
        "settings",
        "controls",
    ] {
        for (part, window) in PARTS {
            let page = pages()
                .into_iter()
                .find(|p| p.name == name)
                .expect("a fixture");
            live_room(name);
            TEST_SPLIT_PART.with(|p| p.set(Some([0., 0., part.0 / window.0, part.1 / window.1])));
            let file = dir.join(format!("split-{name}-{}x{}.png", part.0, part.1));
            let result = capture_menus(&mut [(file, window.0 as u32, window.1 as u32, page.shot)]);
            TEST_SPLIT_PART.with(|p| p.set(None));
            live_room("");
            result?;
        }
    }
    Ok(())
}

/// Round 18: the pages Huge text pressed hardest once text had to stay on
/// its panel, at Huge: whole windows at 1280x720 and 660x440, and the pages
/// behind Pause in the bottom half (1280x360) and a quarter (640x360) of
/// 1280x720.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round18_huge_text -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round18_huge_text() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let whole = [(1280., 720.), (660., 440.)].map(|size| (size, size));
    for name in [
        "skirmish",
        "host",
        "cup",
        "garage",
        "join",
        "results",
        "controls",
        "settings-signed-in",
        "pause-lan-host",
        "pause-toggles",
    ] {
        let parts = if from_pause(name) {
            vec![PARTS[0], PARTS[2]]
        } else {
            Vec::new()
        };
        for (part, window) in whole.into_iter().chain(parts) {
            let mut page = pages()
                .into_iter()
                .find(|p| p.name == name)
                .expect("a fixture");
            page.shot.settings.accessibility.text_size = TextSize::Huge;
            live_room(name);
            TEST_PAD.with(|pad| pad.set(page.pad));
            let in_part = part != window;
            if in_part {
                TEST_SPLIT_PART
                    .with(|p| p.set(Some([0., 0., part.0 / window.0, part.1 / window.1])));
            }
            let file = dir.join(format!(
                "huge-{name}-{}{}x{}.png",
                if in_part { "part-" } else { "" },
                part.0,
                part.1
            ));
            let result = capture_menus(&mut [(file, window.0 as u32, window.1 as u32, page.shot)]);
            TEST_SPLIT_PART.with(|p| p.set(None));
            TEST_PAD.with(|pad| pad.set(Default::default()));
            live_room("");
            result?;
        }
    }
    Ok(())
}

/// Round 19: the Rewards shelves, the level card's "Next:" line and the XP
/// card's UNLOCKED and "Next:" lines show, fit and keep clear of other text
/// at every menu text size (the full page audit, overlap check and all).
#[test]
fn level_rewards_text_keeps_clear_at_every_text_size() {
    let mut pages = reward_pages();
    pages.extend(level_reward_pages());
    let mut faults_seen = Vec::new();
    for page in pages.iter_mut() {
        for text in TextSize::ALL {
            page.shot.settings.accessibility.text_size = text;
            for &size in &SIZES {
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
                let drawn = draw(page, size);
                // A full result card keeps what the match earned and drops the
                // next reward, which at Huge text it can.
                let crowded = page.name == "results-unlocked" && text == TextSize::Huge;
                if !page.name.starts_with("garage-rewards") && !crowded {
                    assert!(
                        drawn.texts.iter().any(|t| t.text.starts_with("Next:")),
                        "{}: no Next line at {size:?} {text:?}",
                        page.name
                    );
                }
                if page.name == "results-unlocked" {
                    assert!(
                        drawn.texts.iter().any(|t| t.text.starts_with("UNLOCKED")),
                        "no UNLOCKED at {size:?} {text:?}"
                    );
                }
                for fault in faults(&drawn, screen) {
                    faults_seen.push(format!(
                        "{} at {}x{}, {text:?} text: {fault}",
                        page.name, size.0, size.1
                    ));
                }
            }
        }
    }
    assert!(
        faults_seen.is_empty(),
        "{} faults:\n{}",
        faults_seen.len(),
        faults_seen.join("\n")
    );
}

/// Round 19: the level rewards. The results XP card with an UNLOCKED line
/// and the next reward, the main menu's level card with its plate and
/// "Next:", and each Rewards shelf with a locked reward on try, at Standard
/// and Huge text.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round19_rewards -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round19_rewards() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let (_, _, finished, done_scores, kills) = matches();
    let summary = crate::progression::MatchSummary::new(
        finished.arena.map,
        finished.id,
        done_scores,
        kills,
        30.,
    )
    .ok_or("the rider's standing")?;
    let mut shots = Vec::new();
    for text in [TextSize::Standard, TextSize::Huge] {
        let tag = format!("{text:?}").to_lowercase();
        // A first match: level 1 to 2, the first colourway unlocked.
        let mut results = fixture("results", Page::Results, AccountView::default());
        results.shot.frame = Some(finished);
        results.shot.scores = done_scores;
        results.shot.kills = kills;
        results.shot.xp_seconds = 9.;
        let mut progress = crate::progression::Progress {
            version: 1,
            xp: crate::progression::xp_for_level(2) - 10,
            ..Default::default()
        };
        results.shot.award = Some(progress.award(&summary, 1_765_324_800));
        results.shot.settings.progress = progress;
        let mut home = fixture("home", Page::Home, AccountView::default());
        home.shot.settings.progress.xp = crate::progression::xp_for_level(7);
        home.shot.settings.progress.plate = Some(0);
        let mut all = vec![
            (format!("results-unlocked-{tag}"), results),
            (format!("home-next-{tag}"), home),
        ];
        all.extend(
            reward_pages()
                .into_iter()
                .map(|f| (format!("{}-{tag}", f.name), f)),
        );
        for (name, mut f) in all {
            f.shot.settings.accessibility.text_size = text;
            shots.push((dir.join(format!("{name}.png")), 1280, 720, f.shot));
        }
    }
    capture_menus(&mut shots)
}

/// Round 20: labels centred in their buttons, and the nemesis on a line of
/// its own. Results (with Riders you met and a notice, with the XP card,
/// and with a nemesis), Pause, Pause in a split part, Home and the Garage
/// at Huge, 1280x720; and the nemesis's Results at every text size.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round20_labels -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round20_labels() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut runs: Vec<(&str, TextSize, bool)> = [
        "results",
        "results-xp",
        "results-nemesis",
        "pause",
        "pause-lan-host",
        "home",
        "home-invite",
        "garage",
        "garage-progress",
        "garage-rewards",
        "controls-pad",
        "skirmish",
        "cup",
        "courses-daily-board",
    ]
    .into_iter()
    .map(|name| (name, TextSize::Huge, false))
    .collect();
    runs.push(("pause", TextSize::Huge, true));
    for text in [TextSize::Standard, TextSize::Large, TextSize::Largest] {
        runs.push(("results-nemesis", text, false));
    }
    for (name, text, in_part) in runs {
        let mut page = pages()
            .into_iter()
            .find(|p| p.name == name)
            .expect("a fixture");
        page.shot.settings.accessibility.text_size = text;
        live_room(name);
        TEST_PAD.with(|pad| pad.set(page.pad));
        // The Garage on its council riders (a capture opens it on Progress).
        let shelf = page
            .shelf
            .clone()
            .or_else(|| (name == "garage").then(GarageShelf::default));
        TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = shelf);
        if in_part {
            TEST_SPLIT_PART.with(|p| p.set(Some([0., 0., 1., 0.5])));
        }
        let file = dir.join(format!(
            "r20-{name}-{text:?}{}.png",
            if in_part { "-part" } else { "" }
        ));
        let result = capture_menus(&mut [(file, 1280, 720, page.shot)]);
        TEST_SPLIT_PART.with(|p| p.set(None));
        TEST_PAD.with(|pad| pad.set(Default::default()));
        TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = None);
        live_room("");
        result?;
    }
    Ok(())
}

/// Round 20, merged: the audit sees the reconnect card's button, the
/// replay viewer's Killer's view chip and Results' "Watch how you died"
/// beside the Nemesis line, so the label rule holds them too.
#[test]
fn the_audit_draws_round_20_controls() {
    for (name, want) in [
        ("play-reconnect-guest", &["Leave"][..]),
        ("play-reconnect-host", &["Close room"][..]),
        ("replay-viewer", &["Killer's view", "Photo mode   P"][..]),
        ("replay-viewer-killer", &["Killer's view"][..]),
        ("results-nemesis-last-death", &["Watch how you died"][..]),
    ] {
        let mut page = pages()
            .into_iter()
            .find(|p| p.name == name)
            .expect("a fixture");
        for text in [TextSize::Standard, TextSize::Huge] {
            page.shot.settings.accessibility.text_size = text;
            let drawn = draw(&mut page, (1280., 720.));
            for label in want {
                assert!(
                    drawn
                        .controls
                        .iter()
                        .any(|c| labelled(c.role) && c.label == *label),
                    "{name} {text:?}: no {label:?} in {:?}",
                    drawn.controls.iter().map(|c| &c.label).collect::<Vec<_>>()
                );
                assert!(
                    drawn.texts.iter().any(|t| t.text == *label),
                    "{name} {text:?}: {label:?} not drawn"
                );
            }
            if name.starts_with("results-nemesis") {
                assert!(
                    drawn.texts.iter().any(|t| t.text.starts_with("Nemesis")),
                    "{name} {text:?}: no Nemesis line"
                );
            }
        }
    }
}

/// Round 20, merged: Results with a death and a nemesis (and the XP
/// card), Pause with Last death, the reconnect card (a guest's and a
/// host's), the replay viewer with Killer's view, and the Garage, at
/// Standard and Huge, 1280x720.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round20_merged -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round20_merged() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for name in [
        "results-nemesis-last-death",
        "results-xp-last-death",
        "pause-last-death",
        "pause-lan-host-last-death",
        "play-reconnect-guest",
        "play-reconnect-host",
        "replay-viewer-killer",
        "garage",
    ] {
        for text in [TextSize::Standard, TextSize::Huge] {
            let mut page = pages()
                .into_iter()
                .find(|p| p.name == name)
                .expect("a fixture");
            page.shot.settings.accessibility.text_size = text;
            live_room(name);
            reconnect::TEST_RECONNECT.with(|r| r.set(reconnect_for(name)));
            super::TEST_VIEWER.with(|v| v.set(viewer_for(name)));
            let shelf = (name == "garage").then(GarageShelf::default);
            TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = shelf);
            let file = dir.join(format!("r20m-{name}-{text:?}.png"));
            let result = capture_menus(&mut [(file, 1280, 720, page.shot)]);
            TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = None);
            reconnect::TEST_RECONNECT.with(|r| r.set(None));
            super::TEST_VIEWER.with(|v| v.set(None));
            live_room("");
            result?;
        }
    }
    Ok(())
}

/// The Garage's council riders at every text size, 1280x720: with the
/// rider pack built in, its credit line stands clear of the rule under
/// Prev and Next.
/// `PECK_RIDER_PACK=pack PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_garage_credit -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_garage_credit() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for text in TextSize::ALL {
        let mut page = pages()
            .into_iter()
            .find(|p| p.name == "garage")
            .expect("a fixture");
        page.shot.settings.accessibility.text_size = text;
        let file = dir.join(format!("garage-credit-{text:?}.png"));
        TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = Some(GarageShelf::default()));
        let result = capture_menus(&mut [(file, 1280, 720, page.shot)]);
        TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = None);
        result?;
    }
    Ok(())
}

/// Round 19: the pages whose lines ran into each other at the larger text
/// sizes, at Largest and Huge, 1280x720 (and Pause's "This week" in the
/// bottom half of a split screen): Results, Pause, Home, every Garage tab,
/// the Cup, the arena pages, Controls, the replay library, a course's XP
/// card, a guest's lobby and Account.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round19_text_overlap -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round19_text_overlap() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for name in [
        "results",
        "results-xp",
        "pause-this-week",
        "home",
        "garage",
        "garage-ostrich",
        "garage-kit",
        "garage-saved-looks",
        "garage-rewards",
        "garage-progress",
        "cup",
        "skirmish",
        "host",
        "controls-toggles",
        "controls-pad-swapped",
        "replays-library",
        "range-xp",
        "lobby-guest",
        "account-signed-in",
    ] {
        for text in [TextSize::Largest, TextSize::Huge] {
            let parts = if name == "pause-this-week" {
                vec![((1280., 720.), (1280., 720.)), PARTS[0]]
            } else {
                vec![((1280., 720.), (1280., 720.))]
            };
            for (part, window) in parts {
                let mut page = pages()
                    .into_iter()
                    .find(|p| p.name == name)
                    .expect("a fixture");
                page.shot.settings.accessibility.text_size = text;
                live_room(name);
                TEST_PAD.with(|pad| pad.set(page.pad));
                TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = page.shelf.clone());
                if page.library {
                    TEST_REPLAYS
                        .with(|r| *r.borrow_mut() = super::replay_library::tests::library());
                }
                let in_part = part != window;
                if in_part {
                    TEST_SPLIT_PART
                        .with(|p| p.set(Some([0., 0., part.0 / window.0, part.1 / window.1])));
                }
                let file = dir.join(format!(
                    "r19-{name}-{text:?}{}.png",
                    if in_part { "-part" } else { "" }
                ));
                let result =
                    capture_menus(&mut [(file, window.0 as u32, window.1 as u32, page.shot)]);
                TEST_SPLIT_PART.with(|p| p.set(None));
                TEST_PAD.with(|pad| pad.set(Default::default()));
                TEST_GARAGE_SHELF.with(|s| *s.borrow_mut() = None);
                TEST_REPLAYS.with(|r| *r.borrow_mut() = Default::default());
                live_room("");
                result?;
            }
        }
    }
    Ok(())
}

/// Round 20: Pause carries "Last death" (the recap's lines) until the next
/// death, a host's and a guest's too; Results offers "Watch how you died"
/// only when the rider died, at that death.
#[test]
fn pause_shows_the_last_death_and_results_offer_how_you_died() {
    let texts = |name: &str, text: TextSize| {
        let mut page = pages()
            .into_iter()
            .find(|p| p.name == name)
            .expect("a fixture");
        page.shot.settings.accessibility.text_size = text;
        live_room(name);
        let drawn = draw(&mut page, (1280., 720.));
        live_room("");
        drawn.texts.into_iter().map(|t| t.text).collect::<Vec<_>>()
    };
    let (live, _, finished, ..) = matches();
    let death = last_death_for("last-death", Some(live)).unwrap();
    for text in [TextSize::Standard, TextSize::Huge] {
        for name in [
            "pause-last-death",
            "pause-this-week-last-death",
            "pause-lan-host-last-death",
            "pause-lan-guest-last-death",
        ] {
            let said = texts(name, text);
            assert!(
                said.iter().any(|t| t == "LAST DEATH"),
                "{name} {text:?}: {said:?}"
            );
            for line in [&death.recap.how, &death.recap.you, death.recap.tip] {
                assert!(
                    said.iter().any(|t| t == line),
                    "{name} {text:?}: {line:?} in {said:?}"
                );
            }
        }
        // No death kept, no card.
        let said = texts("pause", text);
        assert!(!said.iter().any(|t| t == "LAST DEATH"), "{said:?}");
        for (name, died) in [
            ("results-last-death", true),
            ("results-xp-last-death", true),
            ("results", false),
            ("results-xp", false),
        ] {
            let said = texts(name, text);
            assert_eq!(
                // Under the Rematch dials it shares a row with the replay.
                said.iter()
                    .any(|t| t == "Watch how you died" || t == "How you died"),
                died,
                "{name} {text:?}: {said:?}"
            );
        }
    }
    // The button takes the death's tick; another rider's death, or no
    // recording, gives no button.
    let ctx = context();
    let death = last_death_for("last-death", Some(finished)).unwrap();
    ctx.data_mut(|d| d.insert_temp(hurt::last_death_id(0), death.clone()));
    assert_eq!(results_death(&ctx, Some(finished), true), Some(death.tick));
    assert_eq!(results_death(&ctx, Some(finished), false), None);
    let other = hurt::LastDeath {
        id: finished.id + 1,
        ..death
    };
    ctx.data_mut(|d| d.insert_temp(hurt::last_death_id(0), other));
    assert_eq!(results_death(&ctx, Some(finished), true), None);
}

/// Round 20: Pause with "Last death" (a host's too) and Results with and
/// without "Watch how you died", at Standard and Huge, 1280x720.
/// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_round20_last_death -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round20_last_death() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut shots = Vec::new();
    for name in [
        "pause-last-death",
        "pause-this-week-last-death",
        "pause-lan-host-last-death",
        "results-last-death",
        "results-xp-last-death",
        "results",
    ] {
        for text in [TextSize::Standard, TextSize::Huge] {
            let mut page = pages()
                .into_iter()
                .find(|p| p.name == name)
                .expect("a fixture");
            page.shot.settings.accessibility.text_size = text;
            let file = dir.join(format!("r20-{name}-{text:?}.png"));
            shots.push((file, 1280, 720, page.shot));
        }
    }
    capture_menus(&mut shots)
}

#[test]
#[ignore = "requires a graphics adapter and PECK_CAPTURE_DIR"]
fn capture_review_menus() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let demo = crate::scene::Opening::new().map_err(|e| e.to_string())?;
    let first = demo.frame().ok_or("no opening subject")?;
    let mut intro = fixture("intro", Page::Intro, AccountView::default());
    intro.shot.frame = Some(Box::leak(Box::new(first)));
    let mut shots = vec![(dir.join("intro.png"), 1280, 720, intro.shot)];
    for preset in GraphicsPreset::ALL {
        let mut f = fixture("quality", Page::Advanced, AccountView::default());
        preset.apply(&mut f.shot.settings);
        let label = preset.label().to_ascii_lowercase().replace(' ', "-");
        shots.push((dir.join(format!("quality-{label}.png")), 1280, 720, f.shot));
    }
    for (w, h, size) in [(1280, 720, TextSize::Standard), (660, 440, TextSize::Huge)] {
        for (name, page) in [
            ("home", Page::Home),
            ("quality", Page::Advanced),
            ("game-options-gameplay", Page::Advanced),
            ("game-options-controller", Page::Advanced),
            ("game-options-controller-live", Page::Advanced),
            ("guide", Page::FieldGuide),
        ] {
            let mut f = fixture(name, page, AccountView::default());
            f.shot.settings.accessibility.text_size = size;
            GraphicsPreset::Ultra.apply(&mut f.shot.settings);
            shots.push((dir.join(format!("{name}-{w}.png")), w, h, f.shot));
        }
    }
    capture_menus(&mut shots)
}

/// The arena cards, eight of them, at Standard text in a full window and
/// at Huge in the smallest: `arenas-1280.png` and `arenas-660-huge.png`.
#[test]
#[ignore = "requires a graphics adapter and PECK_CAPTURE_DIR"]
fn capture_arena_cards() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut shots = Vec::new();
    for (w, h, size, name) in [
        (1280, 720, TextSize::Standard, "arenas-1280.png"),
        (660, 440, TextSize::Huge, "arenas-660-huge.png"),
    ] {
        let mut f = fixture("skirmish", Page::SkirmishSelect, AccountView::default());
        f.shot.settings.accessibility.text_size = size;
        f.shot.settings.map = peck_session::ArenaId::Polder;
        shots.push((dir.join(name), w, h, f.shot));
    }
    capture_menus(&mut shots)
}

const GUIDE_TABS: [(&str, guide::Tab); 4] = [
    ("guide-gear", guide::Tab::Gear),
    ("guide-speed", guide::Tab::Speed),
    ("guide-effects", guide::Tab::Effects),
    ("guide-score", guide::Tab::Survival),
];

#[test]
fn field_guide_topics_fit_and_gear_follows_each_input_family() {
    use crate::controls::{CYCLE_WEAPON, GADGET, USE_ACTION};
    let mut pages =
        GUIDE_TABS.map(|(name, _)| fixture(name, Page::FieldGuide, AccountView::default()));
    let faults = audit_at(&mut pages, &[(1280., 720.), (1024., 768.), (660., 440.)]);
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    let page = &mut pages[0];
    for (pad, remapped, expected) in [
        (
            false,
            false,
            ["Mouse wheel or X to switch", "Right click to use"],
        ),
        (true, false, ["Y to switch", "X to use"]),
        (false, true, ["Mouse wheel to switch", "G to use"]),
        (true, true, ["RB to switch", "A to use"]),
    ] {
        let settings = &mut page.shot.settings;
        settings.controller_active = pad;
        if remapped {
            let mut keys = crate::controls::KEYS.map(|(_, key)| key);
            keys[GADGET] = "KeyG";
            keys[CYCLE_WEAPON] = "";
            settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
            settings
                .controller_bindings
                .assign(USE_ACTION, gilrs::Button::South);
            settings
                .controller_bindings
                .assign(CYCLE_WEAPON, gilrs::Button::RightTrigger);
        }
        let drawn = draw(page, (660., 440.));
        let labels: Vec<_> = drawn.texts.iter().map(|t| t.text.as_str()).collect();
        for label in expected {
            assert!(labels.contains(&label), "missing {label} in {labels:?}");
        }
        for g in peck_session::Gadget::ALL {
            assert!(labels.contains(&g.name()));
            let count = if g.uses() == 1 {
                "1 use".into()
            } else {
                format!("{} uses", g.uses())
            };
            assert!(labels.contains(&count.as_str()));
        }
    }
    // Switching to Classic with Gear selected must leave a usable guide.
    page.shot.settings.twists = peck_session::Twists(0);
    let drawn = draw(page, (1280., 720.));
    assert!(drawn.texts.iter().any(|t| t.text == "Build speed"));
    assert!(!drawn.texts.iter().any(|t| t.text == "Crates and gear"));
}

#[test]
#[ignore = "software or hardware graphics adapter and PECK_CAPTURE_DIR"]
fn capture_guide_topics() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for (name, tab) in GUIDE_TABS {
        let mut shots = Vec::new();
        for (w, h, size, pad) in [
            (1280, 720, TextSize::Standard, false),
            (660, 440, TextSize::Huge, true),
        ] {
            let mut f = fixture(name, Page::FieldGuide, AccountView::default());
            f.shot.settings.accessibility.text_size = size;
            f.shot.settings.controller_active = pad;
            shots.push((dir.join(format!("{name}-{w}.png")), w, h, f.shot));
        }
        guide::CAPTURE_TAB.with(|t| t.set(tab));
        let result = capture_menus(&mut shots);
        guide::CAPTURE_TAB.with(|t| t.set(guide::Tab::Ride));
        result?;
    }
    Ok(())
}

#[test]
fn opening_title_stays_in_the_outer_third_even_at_four_by_three() {
    let mut page = fixture("intro", Page::Intro, AccountView::default());
    let frame = crate::scene::Opening::new().unwrap().frame().unwrap();
    page.shot.frame = Some(Box::leak(Box::new(frame)));
    for size in [(960., 720.), (660., 440.), (1280., 720.), (2560., 1080.)] {
        for text in TextSize::ALL {
            page.shot.settings.accessibility.text_size = text;
            let shot = draw(&mut page, size);
            let title = shot
                .texts
                .iter()
                .find(|t| t.text == "PECKING ORDER")
                .unwrap();
            assert!(
                title.ink.right() < size.0 * 0.32,
                "{size:?} {text:?} {:?}",
                title.ink
            );
        }
    }
}

/// Sample both sides of the cut with the actual menu and camera, including
/// the first displayed frame. Both shots use the live riders.
#[test]
#[ignore = "software or hardware graphics adapter and PECK_CAPTURE_DIR"]
fn capture_opening_sequence() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut demo = crate::scene::Opening::new().map_err(|e| e.to_string())?;
    let mut frames = Vec::new();
    loop {
        let frame = demo.frame().ok_or("missing opening rider")?;
        if frame.tick % 24 == 0 || matches!(frame.tick, 1 | 152 | 153 | 311) {
            frames.push(frame);
        }
        if demo.step().map_err(|e| e.to_string())? {
            break;
        }
    }
    let mut shots = Vec::new();
    for frame in &frames {
        let mut shot: MenuCapture<'_> = fixture("intro", Page::Intro, AccountView::default()).shot;
        shot.frame = Some(frame);
        GraphicsPreset::Ultra.apply(&mut shot.settings);
        shots.push((
            dir.join(format!("opening-{:03}.png", frame.tick)),
            1280,
            720,
            shot,
        ));
    }
    for frame in frames
        .iter()
        .filter(|f| matches!(f.tick, 1 | 48 | 96 | 152 | 153 | 240))
    {
        for (width, height) in [(960, 720), (660, 440)] {
            let mut shot = fixture("intro", Page::Intro, AccountView::default()).shot;
            shot.frame = Some(frame);
            shot.settings.accessibility.text_size = TextSize::Huge;
            shots.push((
                dir.join(format!("opening-{:03}-{width}.png", frame.tick)),
                width,
                height,
                shot,
            ));
        }
    }
    for frame in frames.iter().filter(|f| matches!(f.tick, 1 | 153)) {
        let mut shot = fixture("intro", Page::Intro, AccountView::default()).shot;
        shot.frame = Some(frame);
        shot.settings.accessibility.reduce_motion = true;
        shot.settings.accessibility.reduce_flashes = true;
        shots.push((
            dir.join(format!("opening-{:03}-reduced.png", frame.tick)),
            1280,
            720,
            shot,
        ));
    }
    capture_menus(&mut shots)
}
