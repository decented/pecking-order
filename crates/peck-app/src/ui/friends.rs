//! Friends and Keeps: the Friends page (the played-with book, friend links),
//! the "Riders you met" card on the results and in the lobby, My Keeps (the
//! Keeps this player can rejoin) and the passes this player's own Keep gives
//! out. Everything comes from [`SocialView`], built each frame.

use super::account::{AccountView, para};
use super::*;

/// A friend: someone in the played-with book.
#[derive(Clone, Debug, PartialEq)]
pub struct FriendRow {
    pub name: String,
    /// Shared matches (0: added by a friend link, not played yet).
    pub games: u32,
    /// They have added you too (said so in a room, invited you, or added you
    /// from your friend link): invites go both ways.
    pub both_ways: bool,
    /// Their room is open now: Join goes there.
    pub hosting: Option<RoomJoin>,
}

/// How a friend row says whether they have added you too.
pub fn both_ways_text(both_ways: bool) -> &'static str {
    if both_ways {
        "Friends both ways"
    } else {
        "Waiting for them to add you"
    }
}

/// A signed-in rider in this room or match.
#[derive(Clone, Debug, PartialEq)]
pub struct MetRow {
    pub name: String,
    /// Already a friend.
    pub friend: bool,
    /// They have added you: the button says Add back.
    pub added_you: bool,
}

/// Someone on Played with: shared a match, friend or not.
#[derive(Clone, Debug, PartialEq)]
pub struct PlayedRow {
    pub name: String,
    /// "3 matches · 2 days ago".
    pub detail: String,
    pub status: PlayedStatus,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlayedStatus {
    /// Not a friend: Add friend.
    Add,
    /// Already a friend here.
    Friend,
    /// They used your friend link and wait for you (the hello at this place).
    AskedYou(usize),
    /// They have added you and you haven't added them: Add back.
    AddBack,
}

/// A saved Keep, as My Keeps lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct KeepRow {
    /// Its place in My Keeps as saved (rows are sorted open first).
    pub index: usize,
    pub name: String,
    /// "Last in 2 days ago".
    pub when: String,
    /// "Open now · 2/4 riders", "Not hosting".
    pub status: String,
    /// A room is open now.
    pub open: bool,
    /// Join is offered: open, or not known well enough to rule it out.
    pub joinable: bool,
}

/// An open room of someone this player knows, on Join a match.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomRow {
    pub name: String,
    /// "Open now · 2/4 riders".
    pub detail: String,
    pub join: RoomJoin,
}

/// How to go to an open room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RoomJoin {
    /// A Keep in My Keeps (its place as saved), with its pass.
    Keep(usize),
    /// A room on this network.
    Lan(std::net::SocketAddr),
}

impl RoomJoin {
    pub fn choice(self) -> Choice {
        match self {
            RoomJoin::Keep(i) => Choice::JoinKeep(i),
            RoomJoin::Lan(addr) => Choice::Room(addr),
        }
    }
}

/// What the Friends and Keeps pages show this frame.
#[derive(Clone, Debug, Default)]
pub struct SocialView {
    pub friends: Vec<FriendRow>,
    pub met: Vec<MetRow>,
    /// Played with, newest first.
    pub played: Vec<PlayedRow>,
    /// Names of people who used one of your friend links, waiting for Add.
    pub hellos: Vec<String>,
    /// The friend link you just made, as the line to copy.
    pub friend_link: Option<String>,
    /// A friend link opened here: the name they would see.
    pub link_opened: Option<String>,
    /// The hosted internet room's code: friends can be invited to it.
    pub room_code: Option<String>,
    /// My Keeps, open ones first.
    pub keeps: Vec<KeepRow>,
    /// Friends' rooms open now: open Keeps, and friends' rooms on this
    /// network.
    pub rooms: Vec<RoomRow>,
    /// The first look for open rooms is still under way.
    pub rooms_checking: bool,
    pub passes: Vec<crate::passes::PassRow>,
    /// Passes are off (invites.json can't be read): why.
    pub passes_problem: Option<String>,
    /// The pass just made: its link, shown until the page is left.
    pub pass_made: Option<String>,
    /// One line about the last Keep action.
    pub keep_notice: Option<String>,
    /// "Sam's Keep is in My Keeps": the host of this room sent a pass back.
    pub keep_saved: Option<String>,
    /// Riders get a pass back to this Keep after a match.
    pub give_back: bool,
    /// Public rooms, and this room's listing.
    pub public: super::PublicView,
}

/// A small button inside a list row.
fn row_button(u: &mut egui::Ui, scale: f32, w: f32, label: &str, name: &str) -> bool {
    widgets::row_button(
        u,
        scale,
        Some(w),
        label,
        &format!("{label} {name}"),
        (true, false),
    )
    .clicked()
}

/// The grey of a row that has nothing open.
const DIM: Color32 = Color32::from_rgb(150, 160, 160);

/// A Keep row's Join: "Join" for an open room, "Try" when nobody knows yet
/// (or the answer is old), off for a Keep known not to be hosting.
fn keep_join(u: &mut egui::Ui, scale: f32, k: &KeepRow) -> bool {
    let label = if k.open || !k.joinable { "Join" } else { "Try" };
    widgets::row_button(
        u,
        scale,
        Some(70.),
        label,
        &format!("{label} {}", k.name),
        (k.joinable, k.open),
    )
    .clicked()
}

/// A button that asks to be pressed again before it acts.
fn row_confirm(
    u: &mut egui::Ui,
    scale: f32,
    w: f32,
    id: egui::Id,
    label: &str,
    name: &str,
) -> bool {
    let now = u.ctx().input(|i| i.time);
    let armed = u
        .ctx()
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 3.);
    let text = if armed { "Again" } else { label };
    let said = if armed {
        format!("Again: {label} {name}")
    } else {
        format!("{label} {name}")
    };
    let b = widgets::row_button(u, scale, Some(w), text, &said, (true, armed));
    if armed {
        u.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
    if b.clicked() {
        if armed {
            u.ctx().data_mut(|d| d.remove::<f64>(id));
            return true;
        }
        u.ctx().data_mut(|d| d.insert_temp(id, now));
    }
    false
}

/// A titled card on the right with a scrolling list; `row` draws each line
/// and may pick a choice.
fn list_card(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    title: &str,
    empty: &str,
    rows: usize,
    row: impl FnMut(&mut egui::Ui, usize, f32) -> Option<Choice>,
) -> Option<Choice> {
    list_card_high(p, screen, base, 420., title, empty, rows, row)
}

/// [`list_card`] `height` high.
#[allow(clippy::too_many_arguments)]
fn list_card_high(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    height: f32,
    title: &str,
    empty: &str,
    rows: usize,
    mut row: impl FnMut(&mut egui::Ui, usize, f32) -> Option<Choice>,
) -> Option<Choice> {
    let left = screen.width() / p.scale - 420.;
    p.ui.painter()
        .rect_filled(p.rect(left, base + 146., 396., height), 3., INK);
    p.text(left + 15., base + 155., 21., title, MINT, true);
    if rows == 0 {
        para(p, left + 15., base + 190., 366., 15., empty, PAPER);
        return None;
    }
    let list = p.rect(left + 10., base + 188., 380., height - 50.);
    let scale = p.scale;
    let mut chosen = None;
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical()
        .max_height(list.height())
        .show(&mut child, |u| {
            for i in 0..rows {
                u.horizontal(|u| {
                    u.set_min_height(30. * scale);
                    if let Some(c) = row(u, i, scale) {
                        chosen = Some(c);
                    }
                });
            }
        });
    chosen
}

/// A name cell `w` wide, cut short when it doesn't fit.
fn name_cell(u: &mut egui::Ui, scale: f32, w: f32, text: &str, color: Color32) {
    let left = egui::Layout::left_to_right(egui::Align::Center);
    let name = egui::RichText::new(text).size(16. * scale).color(color);
    u.allocate_ui_with_layout(vec2(w, 26.) * scale, left, |u| {
        u.set_width(w * scale);
        u.add(egui::Label::new(name).truncate());
    });
}

/// The Friends page.
pub(super) fn friends_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
    paste: &mut String,
) -> Option<Choice> {
    let s = &a.social;
    let bw = 297.;
    let mut y = base + 150.;
    if let Some(notice) = &a.notice {
        y += para(p, 40., y, 400., 15., notice, ORANGE) + 10.;
    }
    if a.name.is_none() {
        para(
            p,
            40.,
            y,
            400.,
            16.,
            "Sign in with My Signet to keep friends. After a match, add the riders you liked, then invite them to your rooms with a tap.",
            PAPER,
        );
        if p.primary_button(40., y + 90., bw, "Sign in") {
            return Some(Choice::Account);
        }
        if p.button(40., base + 570., bw, "Back", false) {
            return Some(Choice::Back);
        }
        return None;
    }
    y += para(
        p,
        40.,
        y,
        400.,
        15.,
        "Add riders after a match, or send a friend link to someone you haven't played with yet. You can invite each other once you've both added each other.",
        PAPER,
    ) + 14.;
    match &s.friend_link {
        Some(line) => {
            copy_line_button(p, 40., y, bw, "Copy my friend link", line);
            y += 46.;
            y += para(
                p,
                40.,
                y,
                400.,
                13.,
                "Lasts a week. Whoever opens it is asked to send you their details; you add them here.",
                MINT,
            ) + 10.;
        }
        None => {
            if p.primary_button(40., y, bw, "Make a friend link") {
                return Some(Choice::ShareFriendLink);
            }
            y += 56.;
        }
    }
    p.text(40., y, 15., "GOT A FRIEND LINK?", MINT, true);
    let field = p.ui.put(
        p.rect(40., y + 22., 297., 32.),
        egui::TextEdit::singleline(paste).hint_text("Paste it here"),
    );
    let done = pad_keyboard::attach(p, &field, paste, pad_keyboard::Field::link("FRIEND LINK"));
    accessible_name(field, "Friend link");
    if (p.button(345., y + 22., 90., "Open", false) || done) && !paste.trim().is_empty() {
        return Some(Choice::OpenFriendLink);
    }
    y += 66.;
    for (i, name) in s.hellos.iter().enumerate().take(3) {
        p.text(
            40.,
            y + 6.,
            15.,
            &format!("{} wants to be friends", crate::account::clean(name)),
            PAPER,
            false,
        );
        if p.button_with_id(
            egui::Id::new(("hello add", i)),
            40.,
            y + 28.,
            140.,
            "Add",
            true,
        )
        .clicked()
        {
            return Some(Choice::AcceptHello(i));
        }
        if p.button_with_id(
            egui::Id::new(("hello no", i)),
            190.,
            y + 28.,
            140.,
            "Decline",
            false,
        )
        .clicked()
        {
            return Some(Choice::DeclineHello(i));
        }
        y += 74.;
    }
    let invite = s.room_code.is_some();
    let chosen = list_card(
        p,
        screen,
        base,
        "FRIENDS",
        "No friends yet. Add riders from Played with after a match, or send a friend link.",
        s.friends.len(),
        |u, i, scale| {
            let f = &s.friends[i];
            let games = match f.games {
                0 => "new".to_owned(),
                1 => "1 match".to_owned(),
                n => format!("{n} matches"),
            };
            u.set_min_height(42. * scale);
            // A friend hosting now gets a Join, and their name less room.
            let hosting = f.hosting.is_some();
            u.vertical(|u| {
                u.set_width(if hosting { 126. } else { 174. } * scale);
                u.horizontal(|u| {
                    if hosting {
                        // Room for the Join: the name alone.
                        name_cell(u, scale, 122., &crate::account::clean(&f.name), PAPER);
                    } else {
                        name_cell(u, scale, 106., &crate::account::clean(&f.name), PAPER);
                        u.label(egui::RichText::new(games).size(12. * scale).color(MINT));
                    }
                });
                if hosting {
                    let text = egui::RichText::new("Hosting now")
                        .size(12. * scale)
                        .color(MINT)
                        .strong();
                    u.add(egui::Label::new(text).truncate());
                } else {
                    let status = both_ways_text(f.both_ways);
                    let color = if f.both_ways { MINT } else { ORANGE };
                    u.add(
                        egui::Label::new(
                            egui::RichText::new(status).size(12. * scale).color(color),
                        )
                        .truncate(),
                    );
                }
            });
            if let Some(join) = f.hosting
                && row_button(u, scale, 44., "Join", &f.name)
            {
                return Some(join.choice());
            }
            if invite && row_button(u, scale, 54., "Invite", &f.name) {
                return Some(Choice::InviteFriend(i));
            }
            if row_button(u, scale, 44., "Pass", &f.name) {
                return Some(Choice::PassForFriend(i));
            }
            if row_confirm(
                u,
                scale,
                60.,
                egui::Id::new(("unfriend", i)),
                "Remove",
                &f.name,
            ) {
                return Some(Choice::RemoveFriend(i));
            }
            None
        },
    );
    if chosen.is_some() {
        return chosen;
    }
    if p.button(40., base + 570., 145., "Back", false) {
        return Some(Choice::Back);
    }
    if p.button(192., base + 570., 145., "Played with", false) {
        return Some(Choice::PlayedWith);
    }
    None
}

/// Played with: everyone you've shared a match with, newest first, each with
/// Add friend. On this computer only; it grants nothing.
pub(super) fn played_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
) -> Option<Choice> {
    let s = &a.social;
    let bw = 297.;
    let mut y = base + 150.;
    if let Some(notice) = &a.notice {
        y += para(p, 40., y, 400., 15., notice, ORANGE) + 10.;
    }
    if a.name.is_none() {
        para(
            p,
            40.,
            y,
            400.,
            16.,
            "Sign in with My Signet to keep a list of the riders you've played with.",
            PAPER,
        );
        if p.primary_button(40., y + 70., bw, "Sign in") {
            return Some(Choice::Account);
        }
        if p.button(40., base + 570., bw, "Back", false) {
            return Some(Choice::Back);
        }
        return None;
    }
    y += para(
        p,
        40.,
        y,
        400.,
        15.,
        "The signed-in riders you've shared a match with, newest first. Nobody becomes a friend by playing: tap Add friend for the ones you liked.",
        PAPER,
    ) + 10.;
    y += para(
        p,
        40.,
        y,
        400.,
        13.,
        "This list stays on this computer. It shares nothing and lets nobody invite you.",
        MINT,
    ) + 16.;
    if !s.played.is_empty() && p.confirm_button(40., y, bw, "Clear the list", "Again: clear it") {
        return Some(Choice::ClearPlayed);
    }
    let chosen = list_card(
        p,
        screen,
        base,
        "PLAYED WITH",
        "Nobody yet. Signed-in riders you share a match with appear here.",
        s.played.len(),
        |u, i, scale| {
            let r = &s.played[i];
            let name = crate::account::clean(&r.name);
            u.set_min_height(42. * scale);
            u.vertical(|u| {
                u.set_width(150. * scale);
                u.add(
                    egui::Label::new(egui::RichText::new(&name).size(15. * scale).color(PAPER))
                        .truncate(),
                );
                u.label(egui::RichText::new(&r.detail).size(12. * scale).color(MINT));
            });
            let picked =
                match r.status {
                    PlayedStatus::Friend => {
                        u.allocate_ui_with_layout(
                            vec2(110., 26.) * scale,
                            egui::Layout::left_to_right(egui::Align::Center),
                            |u| {
                                u.set_width(110. * scale);
                                u.label(
                                    egui::RichText::new("Friend")
                                        .size(14. * scale)
                                        .color(MINT)
                                        .strong(),
                                );
                            },
                        );
                        None
                    }
                    PlayedStatus::AskedYou(h) => row_button(u, scale, 110., "Add back", &name)
                        .then_some(Choice::AcceptHello(h)),
                    PlayedStatus::AddBack => row_button(u, scale, 110., "Add back", &name)
                        .then_some(Choice::AddPlayed(i)),
                    PlayedStatus::Add => row_button(u, scale, 110., "Add friend", &name)
                        .then_some(Choice::AddPlayed(i)),
                };
            if picked.is_some() {
                return picked;
            }
            row_confirm(
                u,
                scale,
                64.,
                egui::Id::new(("forget played", i)),
                "Remove",
                &name,
            )
            .then_some(Choice::ForgetPlayed(i))
        },
    );
    if chosen.is_some() {
        return chosen;
    }
    if p.button(40., base + 570., 145., "Back", false) {
        return Some(Choice::Back);
    }
    if p.button(192., base + 570., 145., "Friends", false) {
        return Some(Choice::Friends);
    }
    None
}

/// A copy button whose label says when it has copied.
pub(super) fn copy_line_button(p: &mut Panel<'_>, x: f32, y: f32, w: f32, label: &str, text: &str) {
    let ctx = p.ui.ctx().clone();
    let id = egui::Id::new(("copied", label, text.len()));
    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 2.);
    if p.button_with_id(id, x, y, w, if copied { "Copied" } else { label }, true)
        .clicked()
    {
        ctx.copy_text(text.to_owned());
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
}

/// A friend link opened here: send your details so they can add you?
pub(super) fn friend_link_menu(p: &mut Panel<'_>, base: f32, a: &AccountView) -> Option<Choice> {
    let bw = 297.;
    let mut y = base + 150.;
    y += para(
        p,
        40.,
        y,
        400.,
        18.,
        "Send your details so they can add you?",
        PAPER,
    ) + 14.;
    let name = a
        .social
        .link_opened
        .clone()
        .unwrap_or_else(|| "Someone".into());
    p.text(40., y, 13., "THEY WILL SEE", MINT, true);
    p.text(
        40.,
        y + 18.,
        26.,
        &crate::account::clean(&name),
        ORANGE,
        true,
    );
    y += 64.;
    if p.primary_button(40., y, bw, "Send") {
        return Some(Choice::SendFriendHello);
    }
    if p.button(40., y + 52., bw, "Cancel", false) {
        return Some(Choice::Back);
    }
    None
}

/// The met card's title strip, one rider row, and the "Played with" strip
/// under the rows.
const MET_HEAD: f32 = 26.;
const MET_ROW: f32 = 30.;
const MET_FOOT: f32 = 34.;
/// A collapsed met card, or the lone "Played with" button.
const MET_BUTTON: f32 = 41.;

/// The met card's title strip at the menu text size: its 14-point heading
/// stands taller at a larger size, and the rows move down under it.
fn met_head() -> f32 {
    MET_HEAD + 14. * 1.2 * (super::fonts::factor() - 1.)
}

/// The height the met card takes in full; 0 when it has nothing to show.
pub(super) fn met_card_height(a: &AccountView) -> f32 {
    if a.name.is_none() {
        0.
    } else if a.social.met.is_empty() {
        if a.social.played.is_empty() {
            0.
        } else {
            MET_BUTTON
        }
    } else {
        met_head() + a.social.met.len().min(3) as f32 * MET_ROW + MET_FOOT
    }
}

/// The signed-in riders of this room or match, each with Add friend, and
/// "Played with" under them. When the card doesn't fit in `room` it
/// collapses to one "N riders you met" button that opens Played with; when
/// not even that fits it draws nothing. Returns the height used.
pub(super) fn met_card(
    p: &mut Panel<'_>,
    x: f32,
    y: f32,
    w: f32,
    room: f32,
    a: &AccountView,
) -> (f32, Option<Choice>) {
    let rows = &a.social.met;
    let full = met_card_height(a);
    if full == 0. || room < MET_BUTTON {
        return (0., None);
    }
    if rows.is_empty() {
        // Nobody signed in here: the list of everyone else played with.
        let open = p.button(x, y, w, "Played with", false);
        return (MET_BUTTON, open.then_some(Choice::PlayedWith));
    }
    if full > room {
        let label = match rows.len() {
            1 => "1 rider you met".to_owned(),
            n => format!("{n} riders you met"),
        };
        let open = p
            .button_with_id(egui::Id::new("met collapsed"), x, y, w, &label, false)
            .clicked();
        return (MET_BUTTON, open.then_some(Choice::PlayedWith));
    }
    let shown = rows.len().min(3);
    p.ui.painter().rect_filled(p.rect(x, y, w, full), 3., INK);
    p.text(x + 12., y + 7., 14., "RIDERS YOU MET", MINT, true);
    let mut chosen = None;
    let button_w = 118.;
    let button_x = x + w - 12. - button_w;
    for (i, r) in rows.iter().enumerate().take(shown) {
        let ry = y + met_head() + i as f32 * MET_ROW;
        let name = crate::account::clean(&r.name);
        // The name and "Friend" share a line, level with the label of the
        // row's button: each centred on the button's middle by its glyph
        // box.
        let mid = ry + 13.;
        p.text_level(
            (x + 12., mid, Some(button_x - x - 20.), Some(26.)),
            16.,
            &name,
            PAPER,
            false,
        );
        let label = if r.added_you {
            "Add back"
        } else {
            "Add friend"
        };
        if r.friend {
            p.text_level(
                (button_x + 13., mid, None, Some(26.)),
                16.,
                "Friend",
                MINT,
                true,
            );
            p.accessible_label(
                p.rect(x + 12., ry, w - 24., 26.),
                egui::Id::new(("met friend", i)),
                &format!("{name}, friend"),
            );
        } else if p
            .small_button(
                egui::Id::new(("add friend", i)),
                button_x,
                ry,
                button_w,
                label,
                r.added_you,
            )
            .clicked()
        {
            chosen = Some(Choice::AddFriend(i));
        }
    }
    let foot = y + met_head() + shown as f32 * MET_ROW + 2.;
    if p.small_button(
        egui::Id::new("met played with"),
        x + 12.,
        foot,
        w - 24.,
        "Played with",
        false,
    )
    .clicked()
    {
        chosen = Some(Choice::PlayedWith);
    }
    (full, chosen)
}

/// My Keeps: the Keeps this player can go back to.
pub(super) fn keeps_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
    paste: &mut String,
) -> Option<Choice> {
    let s = &a.social;
    let bw = 297.;
    let mut y = base + 150.;
    if let Some(notice) = &s.keep_notice {
        y += para(p, 40., y, 400., 15., notice, ORANGE) + 10.;
    }
    y += para(
        p,
        40.,
        y,
        400.,
        15.,
        "A Keep is a friend's game. Join one once with a pass link, or play a match in it and get a pass back, and it stays here: come back any time its host has a room open. An internet room answers from anywhere, a LAN room on its own network.",
        PAPER,
    ) + 14.;
    p.text(40., y, 15., "GOT A PASS LINK?", MINT, true);
    let field = p.ui.put(
        p.rect(40., y + 22., 297., 32.),
        egui::TextEdit::singleline(paste).hint_text("pecking-order://keep/…"),
    );
    let done = pad_keyboard::attach(p, &field, paste, pad_keyboard::Field::link("PASS LINK"));
    accessible_name(field, "Pass link");
    if (p.button(345., y + 22., 90., "Join", true) || done) && !paste.trim().is_empty() {
        return Some(Choice::Address);
    }
    y += 70.;
    if p.button(40., y, bw, "Passes to my Keep", false) {
        return Some(Choice::Passes);
    }
    let chosen = list_card(
        p,
        screen,
        base,
        "MY KEEPS",
        "None yet. Open a pass link a friend sent you, and their Keep is saved here.",
        s.keeps.len(),
        |u, i, scale| {
            let k = &s.keeps[i];
            u.set_min_height(42. * scale);
            u.vertical(|u| {
                u.set_width(200. * scale);
                u.add(
                    egui::Label::new(egui::RichText::new(&k.name).size(16. * scale).color(PAPER))
                        .truncate(),
                );
                let (status, color) = if k.open {
                    (k.status.clone(), MINT)
                } else {
                    (format!("{} · {}", k.status, k.when), DIM)
                };
                let line = egui::RichText::new(status).size(12. * scale).color(color);
                u.add(egui::Label::new(if k.open { line.strong() } else { line }).truncate());
            });
            if keep_join(u, scale, k) {
                return Some(Choice::JoinKeep(k.index));
            }
            if row_confirm(
                u,
                scale,
                70.,
                egui::Id::new(("forget keep", k.index)),
                "Forget",
                &k.name,
            ) {
                return Some(Choice::ForgetKeep(k.index));
            }
            None
        },
    );
    if chosen.is_some() {
        return chosen;
    }
    if p.button(40., base + 570., bw, "Back", false) {
        return Some(Choice::Back);
    }
    None
}

/// The passes this player's Keep gives out.
pub(super) fn passes_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
) -> Option<Choice> {
    let s = &a.social;
    let bw = 297.;
    let mut y = base + 150.;
    if let Some(problem) = &s.passes_problem {
        y += para(
            p,
            40.,
            y,
            400.,
            15.,
            &format!("Passes are off: {problem}. Fix or move the file and restart."),
            ORANGE,
        ) + 10.;
    } else if let Some(notice) = &s.keep_notice {
        y += para(p, 40., y, 400., 15., notice, ORANGE) + 10.;
    }
    y += para(
        p,
        40.,
        y,
        400.,
        15.,
        "A pass lets someone into your rooms without a code, now and after a restart. A guest pass lasts a day and is for the first person who uses it. Cancel one and whoever it let in leaves.",
        PAPER,
    ) + 14.;
    match &s.pass_made {
        Some(link) => {
            copy_line_button(p, 40., y, bw, "Copy the pass link", link);
            y += 50.;
        }
        None => {
            if p.primary_button(40., y, bw, "New guest pass") {
                return Some(Choice::NewGuestPass);
            }
            y += 56.;
        }
    }
    y += para(
        p,
        40.,
        y,
        400.,
        13.,
        "Passes work in your internet rooms from anywhere, and in your LAN rooms for riders on the same network. To give a friend a pass of their own (30 days), use Pass on the Friends page.",
        MINT,
    ) + 10.;
    let mut give_back = s.give_back;
    let scale = p.scale;
    let check =
        p.ui.scope_builder(
            egui::UiBuilder::new().max_rect(p.rect(40., y, 400., 26.)),
            |ui| {
                // The menus' own check box: its label stands in the middle
                // of its row at every text size.
                super::widgets::toggle(
                    ui,
                    scale,
                    &mut give_back,
                    "Give riders a pass back",
                    true,
                    &super::widgets::ON_INK,
                )
            },
        )
        .inner;
    if check.changed() {
        return Some(Choice::GiveReturnPasses(give_back));
    }
    // Under the check box, which stands taller at a larger text size.
    para(
        p,
        40.,
        y + (check.rect.height() / scale).max(26.) + 4.,
        400.,
        13.,
        "After a match in your room, each rider with no pass of theirs gets one, saved in their My Keeps: 30 days for a signed-in rider, a day for a guest.",
        MINT,
    );
    let chosen = list_card(
        p,
        screen,
        base,
        "PASSES",
        "No passes yet.",
        s.passes.len(),
        |u, i, scale| {
            let r = &s.passes[i];
            let who = match &r.label {
                Some(l) => format!("{l} · {}", r.who),
                None => r.who.clone(),
            };
            u.vertical(|u| {
                u.set_width(190. * scale);
                u.add(
                    egui::Label::new(
                        egui::RichText::new(&who)
                            .size(15. * scale)
                            .color(if r.live { PAPER } else { MINT }),
                    )
                    .truncate(),
                );
                u.label(egui::RichText::new(&r.state).size(12. * scale).color(MINT));
            });
            if let Some(link) = &r.link {
                if row_button(u, scale, 64., "Copy", &who) {
                    u.ctx().copy_text(link.clone());
                }
                if row_confirm(u, scale, 80., egui::Id::new(("revoke", i)), "Cancel", &who) {
                    return Some(Choice::RevokePass(i));
                }
            }
            None
        },
    );
    if chosen.is_some() {
        return chosen;
    }
    if s.passes.iter().any(|r| !r.live) && p.button(40., base + 518., bw, "Clear old passes", false)
    {
        return Some(Choice::ClearPasses);
    }
    if p.button(40., base + 570., bw, "Back", false) {
        return Some(Choice::Back);
    }
    None
}

/// Join a match's right-hand list: the rooms of people this player knows
/// that are open now (Keeps in My Keeps, friends on this network).
pub(super) fn friends_rooms(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
) -> Option<Choice> {
    let s = &a.social;
    let empty = if s.rooms_checking {
        "Looking for your friends' rooms…"
    } else if s.keeps.is_empty() {
        "None open. A friend's Keep shows here while its host has a room open: join it once with their pass link, and it's in My Keeps."
    } else {
        "None of your Keeps has a room open right now. Looked again every 20 seconds while this page is open."
    };
    // Public rooms take the lower part of the column.
    list_card_high(
        p,
        screen,
        base,
        super::public_rooms::FRIENDS_CARD,
        "FRIENDS' ROOMS",
        empty,
        s.rooms.len(),
        |u, i, scale| {
            let r = &s.rooms[i];
            u.set_min_height(42. * scale);
            u.vertical(|u| {
                u.set_width(260. * scale);
                u.add(
                    egui::Label::new(egui::RichText::new(&r.name).size(16. * scale).color(PAPER))
                        .truncate(),
                );
                u.add(
                    egui::Label::new(
                        egui::RichText::new(&r.detail)
                            .size(12. * scale)
                            .color(MINT)
                            .strong(),
                    )
                    .truncate(),
                );
            });
            row_button(u, scale, 90., "Join", &r.name).then_some(r.join.choice())
        },
    )
}

/// The lobby's invite list: each friend with Invite, into this internet room.
pub(super) fn lobby_friends(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
) -> Option<Choice> {
    let s = &a.social;
    let chosen = list_card(
        p,
        screen,
        base,
        "INVITE FRIENDS",
        "No friends yet. Add riders after a match, or send a friend link from the Friends page. Anyone else: copy a guest pass or the room code.",
        s.friends.len(),
        |u, i, scale| {
            let f = &s.friends[i];
            name_cell(u, scale, 230., &crate::account::clean(&f.name), PAPER);
            row_button(u, scale, 110., "Invite", &f.name).then_some(Choice::InviteFriend(i))
        },
    );
    let left = screen.width() / p.scale - 420.;
    if !s.friends.is_empty() {
        para(
            p,
            left + 15.,
            base + 520.,
            366.,
            13.,
            "An invite reaches a friend who has added you too. Anyone else: copy a guest pass or the room code.",
            PAPER,
        );
    }
    chosen
}
