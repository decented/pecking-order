//! Public rooms: the "Public rooms" card and Quick play on Join a match, and
//! the host's "List publicly" switch in an internet room's lobby. Everything
//! comes from [`PublicView`], built each frame (see `crate::public`).

use super::account::para;
use super::*;
use peck_session::public_rooms::Listed;

/// One public room as Join a match lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicRow {
    /// "The Coop · 1/16 · Speed kills".
    pub title: String,
    /// The host's build.
    pub build: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PublicView {
    /// Rooms open to join, fullest first.
    pub rooms: Vec<PublicRow>,
    /// Rooms listed on newer rules, as "Red Gorge · Speed kills · needs
    /// 0.9.60": shown greyed, with no Join.
    pub newer: Vec<String>,
    /// The list's relays, reached of those tried, once it listens.
    pub relays: Option<(usize, usize)>,
    /// Not signed in: joining by code (and so a public room) needs it.
    pub signed_out: bool,
    /// The hosted internet room's listing; `None` when this window hosts no
    /// internet room.
    pub listed: Option<Listed>,
}

/// Height of the Friends' rooms card above the public one on Join a match.
pub(super) const FRIENDS_CARD: f32 = 205.;
const CARD_W: f32 = 396.;
const CARD_H: f32 = 205.;

/// The Public rooms card on Join a match, under Friends' rooms.
pub(super) fn join_public(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    v: &PublicView,
) -> Option<Choice> {
    let left = screen.width() / p.scale - 420.;
    let top = base + 146. + FRIENDS_CARD + 10.;
    p.ui.painter()
        .rect_filled(p.rect(left, top, CARD_W, CARD_H), 3., INK);
    p.text(left + 15., top + 9., 21., "PUBLIC ROOMS", MINT, true);
    let (label, choice) = if v.signed_out {
        ("Sign in", Choice::Account)
    } else if v.rooms.is_empty() {
        ("Host a public room", Choice::HostPublic)
    } else {
        ("Quick play", Choice::QuickPlay)
    };
    let w = if v.rooms.is_empty() && !v.signed_out {
        170.
    } else {
        120.
    };
    let quick = p.small_button(
        egui::Id::new("public quick play"),
        left + CARD_W - 12. - w,
        top + 9.,
        w,
        label,
        !v.rooms.is_empty(),
    );
    if quick.clicked() {
        return Some(choice);
    }
    let empty = if v.signed_out {
        Some("Sign in with My Signet to see the rooms hosts have listed, and to join one.")
    } else if v.rooms.is_empty() && v.newer.is_empty() {
        Some(match v.relays {
            None | Some((0, _)) => "Reaching the relays…",
            Some(_) => {
                "None listed right now. A host lists an internet room from its lobby; this list keeps looking while the page is open."
            }
        })
    } else {
        None
    };
    if let Some(empty) = empty {
        para(p, left + 15., top + 46., CARD_W - 30., 15., empty, PAPER);
        return None;
    }
    let list = p.rect(left + 10., top + 42., CARD_W - 16., CARD_H - 50.);
    let scale = p.scale;
    let mut chosen = None;
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical()
        .id_salt("public rooms")
        .max_height(list.height())
        .show(&mut child, |u| {
            for (i, r) in v.rooms.iter().enumerate() {
                u.horizontal(|u| {
                    u.set_min_height(42. * scale);
                    u.vertical(|u| {
                        u.set_width(260. * scale);
                        u.add(
                            egui::Label::new(
                                egui::RichText::new(&r.title).size(16. * scale).color(PAPER),
                            )
                            .truncate(),
                        );
                        u.add(
                            egui::Label::new(
                                egui::RichText::new(format!("Build {}", r.build))
                                    .size(12. * scale)
                                    .color(MINT)
                                    .strong(),
                            )
                            .truncate(),
                        );
                    });
                    let b = u.add_sized(
                        vec2(90., 26.) * scale,
                        egui::Button::new(egui::RichText::new("Join").size(14. * scale)),
                    );
                    accessible_name(b.clone(), &format!("Join {}", r.title));
                    if b.clicked() {
                        chosen = Some(Choice::PublicRoom(i));
                    }
                });
            }
            // On newer rules: this build can't join them, so no Join.
            for row in &v.newer {
                u.vertical(|u| {
                    u.set_min_height(42. * scale);
                    u.set_width(350. * scale);
                    u.add(
                        egui::Label::new(egui::RichText::new(row).size(16. * scale).color(GREYED))
                            .truncate(),
                    );
                    u.add(
                        egui::Label::new(
                            egui::RichText::new(format!(
                                "A newer version than yours ({})",
                                crate::update::THIS
                            ))
                            .size(12. * scale)
                            .color(GREYED),
                        )
                        .truncate(),
                    );
                });
            }
        });
    chosen
}

/// A row this build can't join.
const GREYED: Color32 = Color32::from_rgb(150, 156, 150);

/// The host's "List publicly" switch, in an internet room's lobby: orange
/// while on, with what it means under it.
pub(super) fn lobby_listing(p: &mut Panel<'_>, y: f32, v: &PublicView) -> Option<Choice> {
    let listed = v.listed?;
    let on = listed != Listed::Off;
    let clicked = p
        .small_button(
            egui::Id::new("list publicly"),
            40.,
            y,
            200.,
            "List publicly",
            on,
        )
        .clicked();
    let line = match listed {
        Listed::Off => "Off: only people you give the code can join.",
        Listed::Listed => "On: anyone can find this room and join it.",
        Listed::Full => "On: every seat is taken, so it is not listed.",
        Listed::Waiting => "On: listed once the room is open to join.",
    };
    p.text(
        40.,
        y + 32.,
        13.,
        line,
        if on { MINT } else { PAPER },
        false,
    );
    clicked.then_some(Choice::ListPublicly(!on))
}
