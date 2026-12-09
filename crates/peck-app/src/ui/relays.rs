//! Settings → Relays: the game's Nostr relays and the ones Sign in with My
//! Signet looks on first. Each list on the right, with a dot per relay from
//! the last check and what its last relay test found; adding, checking,
//! testing and restoring on the left.

use super::*;
use crate::relays::{Probe, Which};

/// One relay row.
#[derive(Clone, Debug, PartialEq)]
pub struct RelayRowView {
    pub url: String,
    pub probe: Option<Probe>,
    /// The last relay test's verdict per kind (empty: never tested).
    pub tested: Vec<(u16, peck_session::KindVerdict)>,
}

/// What the Relays page shows this frame.
#[derive(Clone, Debug)]
pub struct RelaysView {
    pub tab: Which,
    pub rows: Vec<RelayRowView>,
    pub is_default: bool,
    /// `PECK_RELAYS` chooses this list this run.
    pub locked: bool,
    pub checking: bool,
    /// "Test relays" is under way.
    pub testing: bool,
    /// The last action's line, and whether it went wrong.
    pub notice: Option<(String, bool)>,
    /// The other list's length, for its tab label.
    pub other_len: usize,
}

impl Default for RelaysView {
    fn default() -> Self {
        Self {
            tab: Which::Game,
            rows: Vec::new(),
            is_default: true,
            locked: false,
            checking: false,
            testing: false,
            notice: None,
            other_len: 0,
        }
    }
}

impl RelaysView {
    pub fn of(r: &crate::relays::Relays) -> RelaysView {
        let other = match r.tab {
            Which::Game => Which::SignIn,
            Which::SignIn => Which::Game,
        };
        RelaysView {
            tab: r.tab,
            rows: r
                .list(r.tab)
                .iter()
                .map(|url| RelayRowView {
                    url: url.clone(),
                    probe: r.probe(url),
                    tested: r.tested(url),
                })
                .collect(),
            is_default: r.is_default(r.tab),
            locked: r.locked(r.tab),
            checking: r.checking(),
            testing: r.testing(),
            notice: r.notice.clone(),
            other_len: r.list(other).len(),
        }
    }
}

const GREEN: Color32 = Color32::from_rgb(52, 211, 153);
const RED: Color32 = Color32::from_rgb(239, 83, 80);
const GREY: Color32 = Color32::from_rgb(128, 140, 145);

#[derive(Clone, Copy)]
enum Icon {
    Up,
    Down,
    Remove,
}

/// A small square button with a drawn icon (the menu font has no arrows).
fn icon_button(u: &mut Ui, icon: Icon, name: &str, enabled: bool, scale: f32) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, resp) = u.allocate_exact_size(vec2(28., 26.) * scale, sense);
    let hot = enabled && (resp.hovered() || resp.has_focus());
    let painter = u.painter();
    painter.rect_filled(
        rect,
        2.,
        if hot {
            ORANGE
        } else {
            Color32::from_rgb(52, 66, 72)
        },
    );
    let ink = if !enabled {
        Color32::from_rgb(90, 102, 107)
    } else if hot {
        INK
    } else {
        PAPER
    };
    let c = rect.center();
    let r = 6. * scale;
    match icon {
        Icon::Up | Icon::Down => {
            let d = if matches!(icon, Icon::Up) { -1. } else { 1. };
            let pts = vec![
                pos2(c.x - r, c.y - d * r * 0.55),
                pos2(c.x + r, c.y - d * r * 0.55),
                pos2(c.x, c.y + d * r * 0.65),
            ];
            painter.add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
        }
        Icon::Remove => {
            let k = r * 0.75;
            let stroke = Stroke::new(2. * scale, ink);
            painter.line_segment([pos2(c.x - k, c.y - k), pos2(c.x + k, c.y + k)], stroke);
            painter.line_segment([pos2(c.x - k, c.y + k), pos2(c.x + k, c.y - k)], stroke);
        }
    }
    let resp = resp.on_hover_text(name);
    accessible_name(resp.clone(), name);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    enabled && resp.clicked()
}

/// A relay's dot and the words beside it.
fn status(probe: Option<&Probe>) -> (Color32, String) {
    match probe {
        None => (GREY, "not checked".into()),
        Some(Probe::Checking) => (GREY, "checking…".into()),
        Some(Probe::Answered(ms)) if *ms > 1500 => (ORANGE, format!("slow · {ms} ms")),
        Some(Probe::Answered(ms)) => (GREEN, format!("{ms} ms")),
        Some(Probe::Failed(why)) => (RED, why.clone()),
    }
}

pub(super) fn relays_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    r: &RelaysView,
    input: &mut String,
) -> Option<Choice> {
    let bw = 297.;
    let mut y = base + 140.;
    let (game_label, signin_label) = match r.tab {
        Which::Game => (
            format!("Game ({})", r.rows.len()),
            format!("Sign-in ({})", r.other_len),
        ),
        Which::SignIn => (
            format!("Game ({})", r.other_len),
            format!("Sign-in ({})", r.rows.len()),
        ),
    };
    if p.button_with_id(
        egui::Id::new("relay tab game"),
        40.,
        y,
        171.,
        &game_label,
        r.tab == Which::Game,
    )
    .clicked()
    {
        return Some(Choice::RelayTab(Which::Game));
    }
    if p.button_with_id(
        egui::Id::new("relay tab signin"),
        220.,
        y,
        171.,
        &signin_label,
        r.tab == Which::SignIn,
    )
    .clicked()
    {
        return Some(Choice::RelayTab(Which::SignIn));
    }
    y += 50.;
    let about = match r.tab {
        Which::Game => {
            "Internet room codes, My Signet once you're signed in, contact names and invites travel through these. Only the code's encrypted offer and answer pass through, never the match."
        }
        Which::SignIn => {
            "Sign in with My Signet looks for My Signet's answer on these first, then on your game relays. relay.primal.net is My Signet's own. With none listed, sign-in uses your game relays."
        }
    };
    y += super::account::para(p, 40., y, 400., 14., about, PAPER) + 10.;
    if r.locked {
        y += super::account::para(
            p,
            40.,
            y,
            400.,
            14.,
            "PECK_RELAYS chooses these relays this run. Start the game without it to change them here.",
            ORANGE,
        ) + 8.;
    } else {
        p.text(40., y, 15., "ADD A RELAY", MINT, true);
        y += 22.;
        let field = p.ui.put(
            p.rect(40., y, 260., 34.),
            egui::TextEdit::singleline(input).hint_text("wss://relay.example.com"),
        );
        let done =
            pad_keyboard::attach(p, &field, input, pad_keyboard::Field::link("RELAY ADDRESS"));
        let entered = done || field.lost_focus() && p.ui.input(|i| i.key_pressed(egui::Key::Enter));
        accessible_name(field, "Relay address");
        if p.button(308., y, 83., "Add", false) || (entered && !input.trim().is_empty()) {
            return Some(Choice::RelayAdd);
        }
        y += 46.;
    }
    if let Some((notice, error)) = &r.notice {
        let color = if *error { ORANGE } else { MINT };
        y += super::account::para(p, 40., y, 400., 14., notice, color) + 8.;
    }
    let check = if r.checking {
        "Checking…"
    } else {
        "Check all"
    };
    if p.button(40., y, 171., check, false) && !r.checking {
        return Some(Choice::RelayCheck);
    }
    if !r.locked && !r.is_default && p.confirm_button(220., y, 171., "Defaults", "Again: restore") {
        return Some(Choice::RelayRestore);
    }
    y += 50.;
    let test = if r.testing {
        "Testing…"
    } else {
        "Test relays"
    };
    if p.button(40., y, 171., test, false) && !r.testing && !r.rows.is_empty() {
        return Some(Choice::RelayTest);
    }
    y += 48.;
    super::account::para(
        p,
        40.,
        y,
        400.,
        13.,
        "Test relays sends each relay one throwaway message of every kind the game uses (a new key, nothing about you, gone in 5 minutes) and reads it back. Public rooms and the daily board then skip a relay that refuses theirs.",
        PAPER,
    );
    if p.button(40., base + 570., bw, "Back", false) {
        return Some(Choice::Back);
    }
    relay_list(p, screen, base, r)
}

/// The list on the right: dot, address, status, and move / remove buttons.
fn relay_list(p: &mut Panel<'_>, screen: Rect, base: f32, r: &RelaysView) -> Option<Choice> {
    let width = 470.;
    let left = screen.width() / p.scale - width - 24.;
    let rect = p.rect(left, base + 140., width, 430.);
    p.ui.painter().rect_filled(rect, 3., INK);
    let title = match r.tab {
        Which::Game => "GAME RELAYS",
        Which::SignIn => "SIGN-IN RELAYS",
    };
    p.text(left + 15., base + 149., 21., title, MINT, true);
    if r.is_default {
        p.text(
            left + width - 90.,
            base + 154.,
            13.,
            "Defaults",
            PAPER,
            false,
        );
    }
    if r.rows.is_empty() {
        super::account::para(
            p,
            left + 15.,
            base + 186.,
            width - 30.,
            15.,
            "None: Sign in with My Signet uses your game relays.",
            PAPER,
        );
        return None;
    }
    let list = p.rect(left + 10., base + 182., width - 20., 350.);
    let scale = p.scale;
    let n = r.rows.len();
    let mut chosen = None;
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical()
        .max_height(list.height())
        .show(&mut child, |u| {
            for (i, row) in r.rows.iter().enumerate() {
                let (color, words) = status(row.probe.as_ref());
                let tested = crate::relay_test::summary(&row.tested);
                u.horizontal(|u| {
                    u.set_min_height(30. * scale);
                    let (dot, _) =
                        u.allocate_exact_size(vec2(14., 26.) * scale, egui::Sense::hover());
                    u.painter().circle_filled(dot.center(), 5.5 * scale, color);
                    let ltr = egui::Layout::left_to_right(egui::Align::Center);
                    let url = row.url.trim_start_matches("wss://");
                    let first = if i == 0 { " · first" } else { "" };
                    u.allocate_ui_with_layout(vec2(196., 26.) * scale, ltr, |u| {
                        u.set_width(196. * scale);
                        u.add(
                            egui::Label::new(
                                egui::RichText::new(url).size(15. * scale).color(PAPER),
                            )
                            .truncate(),
                        )
                        .on_hover_text(&row.url);
                    });
                    u.allocate_ui_with_layout(vec2(118., 26.) * scale, ltr, |u| {
                        u.set_width(118. * scale);
                        u.add(
                            egui::Label::new(
                                egui::RichText::new(format!("{words}{first}"))
                                    .size(12.5 * scale)
                                    .color(if color == RED { ORANGE } else { MINT }),
                            )
                            .truncate(),
                        );
                    });
                    if r.locked {
                        return;
                    }
                    let small = |u: &mut Ui, icon: Icon, name: String, enabled: bool| {
                        icon_button(u, icon, &name, enabled, scale)
                    };
                    let short = url.to_owned();
                    if small(u, Icon::Up, format!("Move {short} up"), i > 0) {
                        chosen = Some(Choice::RelayMove(i, true));
                    }
                    if small(u, Icon::Down, format!("Move {short} down"), i + 1 < n) {
                        chosen = Some(Choice::RelayMove(i, false));
                    }
                    let can_remove = r.tab == Which::SignIn || n > 1;
                    if small(u, Icon::Remove, format!("Remove {short}"), can_remove) {
                        chosen = Some(Choice::RelayRemove(i));
                    }
                });
                if let Some((words, bad)) = &tested {
                    u.horizontal(|u| {
                        u.add_space(18. * scale);
                        u.set_width(width * scale - 40. * scale);
                        u.add(
                            egui::Label::new(
                                egui::RichText::new(format!("Test: {words}"))
                                    .size(12. * scale)
                                    .color(if *bad { ORANGE } else { GREY }),
                            )
                            .truncate(),
                        )
                        .on_hover_text(crate::relay_test::detail(&row.tested));
                    });
                }
            }
        });
    super::account::para(
        p,
        left + 15.,
        base + 540.,
        width - 30.,
        13.,
        "The top relay is tried first. Changes save and apply at once.",
        PAPER,
    );
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::account::tests::{buttons, shot};

    /// A test result for row `i`: every kind works, sign-in lost, not
    /// reached, rooms refused, never tested.
    fn tested(i: usize) -> Vec<(u16, peck_session::KindVerdict)> {
        use peck_session::KindVerdict::*;
        let every = |v| {
            crate::relay_test::KINDS
                .iter()
                .map(|t| (t.kind, v))
                .collect::<Vec<_>>()
        };
        match i {
            0 => every(Works),
            1 => every(Works)
                .into_iter()
                .map(|(k, v)| (k, if k == 24133 { Lost } else { v }))
                .collect(),
            2 => every(NoAnswer),
            3 => every(Works)
                .into_iter()
                .map(|(k, v)| (k, if k == 30912 { Refused } else { v }))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn rows(which: Which) -> Vec<RelayRowView> {
        let probes = [
            Some(Probe::Answered(142)),
            Some(Probe::Answered(2310)),
            Some(Probe::Failed("no such address".into())),
            Some(Probe::Checking),
            None,
            Some(Probe::Answered(88)),
        ];
        which
            .defaults()
            .into_iter()
            .zip(probes)
            .enumerate()
            .map(|(i, (url, probe))| RelayRowView {
                url,
                probe,
                tested: tested(i),
            })
            .collect()
    }

    fn view(which: Which) -> RelaysView {
        RelaysView {
            tab: which,
            rows: rows(which),
            is_default: true,
            other_len: 3,
            ..Default::default()
        }
    }

    fn page(r: RelaysView) -> Vec<String> {
        let mut s = shot(Page::Relays, Default::default());
        s.relays = r;
        buttons(&mut s)
    }

    #[test]
    fn the_relays_page_adds_checks_and_moves_relays() {
        let b = page(view(Which::Game));
        for want in [
            "Game (6)",
            "Sign-in (3)",
            "Add",
            "Check all",
            "Test relays",
            "Back",
            "Move relay.damus.io down",
            "Remove nos.lol",
        ] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        assert!(!b.iter().any(|l| l == "Defaults"), "already the defaults");
        let changed = page(RelaysView {
            is_default: false,
            ..view(Which::Game)
        });
        assert!(changed.iter().any(|l| l == "Defaults"));
    }

    #[test]
    fn a_list_from_peck_relays_is_shown_but_not_editable() {
        let b = page(RelaysView {
            locked: true,
            is_default: false,
            ..view(Which::Game)
        });
        assert!(
            !b.iter()
                .any(|l| l == "Add" || l == "Defaults" || l.starts_with("Remove"))
        );
        assert!(b.iter().any(|l| l == "Check all"));
    }

    #[test]
    fn settings_my_signet_and_join_open_the_relays_page() {
        for (p, name) in [
            (Page::Settings, "Settings"),
            (Page::Account, "My Signet"),
            (Page::Join, "Join"),
        ] {
            let b = buttons(&mut shot(p, Default::default()));
            assert!(
                b.iter().any(|l| l == "Relays"),
                "{name} lacks Relays: {b:?}"
            );
        }
    }

    /// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_relays_page -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_relays_page() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let pages = [
            ("relays-game", view(Which::Game)),
            (
                "relays-tested",
                RelaysView {
                    notice: Some((
                        "Tested 6 relays. 2 relays turned some kinds away (marked in the list); public rooms and the daily board skip a relay that refuses theirs. 1 couldn't be reached.".into(),
                        true,
                    )),
                    ..view(Which::Game)
                },
            ),
            (
                "relays-testing",
                RelaysView {
                    testing: true,
                    ..view(Which::Game)
                },
            ),
            (
                "relays-signin",
                RelaysView {
                    notice: Some(("Added relay.example.com.".into(), false)),
                    is_default: false,
                    other_len: 6,
                    ..view(Which::SignIn)
                },
            ),
            (
                "relays-signin-empty",
                RelaysView {
                    rows: vec![],
                    is_default: false,
                    other_len: 6,
                    ..view(Which::SignIn)
                },
            ),
        ];
        let mut shots: Vec<_> = pages
            .into_iter()
            .map(|(name, r)| {
                let mut s = shot(Page::Relays, Default::default());
                s.relays = r;
                (dir.join(format!("{name}.png")), 1280u32, 720u32, s)
            })
            .collect();
        crate::ui::capture_menus(&mut shots)
    }
}
