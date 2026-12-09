//! The notification layer: room invites, friend requests and "added you",
//! drawn over every page so they are seen wherever the player is.
//!
//! - Riding (Play, the opening, a replay): a small chip at the top centre,
//!   kept clear of the HUD's panels, that fades out after [`CHIP_SECONDS`].
//! - Pause and Results: a row per item, with Join for an invite.
//! - Every other page: a card per item, bottom right, with Join and Dismiss
//!   for an invite, or a way to the Friends page for the rest.
//!
//! Home's account button carries the count ([`waiting`]).
//!
//! On the menu pages it all follows the menu text size; while riding, the
//! chips follow it only under Larger match HUD
//! ([`Accessibility::reading_factor`]).
use super::*;

/// `text` on one line in `family`, `size` pixels at the standard text size
/// times this frame's text size, giving back that growth (never below the
/// standard size) to fit `room` pixels. Returns the galley and the factor
/// it kept.
fn fit_line(
    painter: &egui::Painter,
    text: &str,
    size: f32,
    family: FontFamily,
    color: Color32,
    room: f32,
) -> (std::sync::Arc<egui::Galley>, f32) {
    let mut factor = fonts::factor();
    loop {
        let galley = painter.layout_no_wrap(
            text.to_owned(),
            FontId::new(size * factor, family.clone()),
            color,
        );
        if factor <= 1. || galley.size().x <= room {
            return (galley, factor);
        }
        factor = (factor - 0.03).max(1.);
    }
}

/// The rows' and cards' measures at the frame's text size: a taller
/// row or card puts the larger lines one under another.
struct Measures {
    /// The body line's top, below the small heading.
    body: f32,
    /// The buttons' top, on a card.
    buttons: f32,
    /// A row's or card's height.
    height: f32,
}
fn row_measures() -> Measures {
    let k = fonts::factor();
    Measures {
        body: 5. + 16. * k,
        buttons: 5.,
        height: 12. + 38. * k,
    }
}
fn card_measures() -> Measures {
    let k = fonts::factor();
    Measures {
        body: 8. + 17. * k,
        buttons: 8. + 38. * k,
        height: 52. + 38. * k,
    }
}

/// How long the in-play chip shows after the newest item arrives.
pub(super) const CHIP_SECONDS: f32 = 6.;
/// The last second of those, the chip fades.
const CHIP_FADE: f32 = 1.;

/// One thing waiting for the player.
#[derive(Clone, Copy)]
enum Item<'a> {
    /// A room invite: its index in `AccountView::invites`, and who from.
    Invite(usize, &'a str),
    /// Someone used your friend link and waits for Add.
    Request(&'a str),
    /// Someone added you as a friend.
    Added(&'a str),
}
impl Item<'_> {
    fn name(&self) -> String {
        let raw = match self {
            Item::Invite(_, n) | Item::Request(n) | Item::Added(n) => n,
        };
        let name = crate::account::clean(raw);
        if name.chars().count() > 20 {
            format!("{}…", name.chars().take(19).collect::<String>())
        } else {
            name
        }
    }
    /// What a screen reader says, and the test looks for.
    fn spoken(&self) -> String {
        let name = self.name();
        match self {
            Item::Invite(..) => format!("{name} invited you to a room"),
            Item::Request(_) => format!("{name} wants to be friends"),
            Item::Added(_) => format!("{name} added you as a friend"),
        }
    }
    /// Its key for the "Later" a card offers.
    fn key(&self) -> String {
        match self {
            Item::Invite(_, n) => format!("invite:{n}"),
            Item::Request(n) => format!("hello:{n}"),
            Item::Added(n) => format!("added:{n}"),
        }
    }
}

/// Everything waiting: invites first, then friend requests, then news.
fn items(a: &AccountView) -> Vec<Item<'_>> {
    a.invites
        .iter()
        .enumerate()
        .map(|(i, inv)| Item::Invite(i, inv.from.as_str()))
        .chain(a.social.hellos.iter().map(|n| Item::Request(n.as_str())))
        .chain(a.added_you.iter().map(|n| Item::Added(n.as_str())))
        .collect()
}

/// How many items wait: the count on Home's account button.
pub(super) fn waiting(a: &AccountView) -> usize {
    a.invites.len() + a.social.hellos.len() + a.added_you.len()
}

/// How much of the foot of the screen, right side, the rows on Results
/// take (with an 8 gap above): the Riders you met card keeps clear of it.
pub(super) fn results_rows_height(a: &AccountView) -> f32 {
    let n = waiting(a);
    if n == 0 {
        return 0.;
    }
    let shown = n.min(2) as f32;
    24. + shown * (row_measures().height + 8.) + if n > 2 { 22. } else { 0. } + 8.
}

/// Where the chip was drawn this frame, for the tests.
fn chip_id() -> egui::Id {
    egui::Id::new("notify chip")
}
#[cfg(test)]
pub(super) fn chip_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Option<Rect>>(chip_id()).flatten())
}
/// The HUD panels drawn this frame.
#[cfg(test)]
pub(super) fn hud_panels(ctx: &egui::Context) -> Vec<Rect> {
    ctx.data(|d| d.get_temp::<HudPlates>(HudLoad::plates()))
        .map(|p| p.panels)
        .unwrap_or_default()
}

fn hidden_id() -> egui::Id {
    egui::Id::new("notify later")
}

/// What the layer needs from the frame's menu.
pub(super) struct Frame<'a> {
    pub page: Page,
    pub account: &'a AccountView,
    /// Settings › Gameplay: show the chip (and chime) while riding.
    pub in_play: bool,
    pub large_hud: bool,
    /// The chips' text factor while riding.
    pub reading: f32,
    /// Accessibility: no fades.
    pub reduce_motion: bool,
    /// The game's own notices: the last session crashed, sound moved.
    pub system: SystemNotices<'a>,
}

/// What the game itself tells the player, beside invites and friends.
#[derive(Clone, Copy, Default)]
pub struct SystemNotices<'a> {
    /// The last session ended in a crash: offer the crash folder until
    /// dismissed.
    pub crashed: bool,
    /// "Audio moved to …", and how many seconds it has shown.
    pub audio: Option<(&'a str, f32)>,
    /// While riding: a weekly challenge that just moved ("Take Revenge twice
    /// · 1 / 2"), and how many seconds it has shown.
    pub challenge: Option<(&'a str, f32)>,
}

/// How long the quiet audio notice shows; it fades over its last second.
pub const AUDIO_SECONDS: f32 = 4.;

/// Draw the notification layer over whatever page `f.page` drew.
pub(super) fn layer(ui: &mut Ui, f: Frame<'_>) -> Option<Choice> {
    ui.ctx().data_mut(|d| {
        d.insert_temp::<Option<Rect>>(chip_id(), None);
        d.insert_temp::<Option<Rect>>(challenge_chip_id(), None);
    });
    let all = items(f.account);
    let screen = ui.max_rect();
    let scale = interface_scale(screen.size(), f.page == Page::Play && f.large_hud);
    let mut p = Panel {
        ui,
        origin: screen.min,
        scale,
    };
    // The menu pages' text size is already this frame's; riding, the
    // chips take Larger match HUD's.
    let outer = fonts::factor();
    if f.page == Page::Play {
        fonts::set(f.reading);
    }
    let chosen = layer_items(&mut p, screen, &f, &all);
    fonts::set(outer);
    chosen
}

fn layer_items(p: &mut Panel<'_>, screen: Rect, f: &Frame<'_>, all: &[Item<'_>]) -> Option<Choice> {
    let chosen = if card_page(f.page) {
        cards(p, screen, all, f.system.crashed)
    } else if all.is_empty() {
        None
    } else {
        item_layer(p, screen, f, all)
    };
    if let Some((text, age)) = f
        .system
        .challenge
        .filter(|_| f.in_play && f.page == Page::Play)
    {
        challenge_chip(p, screen, text, age, f.reduce_motion);
    }
    if let Some((text, age)) = f.system.audio {
        quiet_chip(p, screen, f.page, text, age);
    }
    chosen
}

/// Where the challenge chip was drawn this frame.
fn challenge_chip_id() -> egui::Id {
    egui::Id::new("challenge chip")
}
#[cfg(test)]
pub(super) fn challenge_chip_rect(ctx: &egui::Context) -> Option<Rect> {
    ctx.data(|d| d.get_temp::<Option<Rect>>(challenge_chip_id()).flatten())
}

/// Move `rect` down past anything in `avoid` it would touch.
fn step_clear(mut rect: Rect, avoid: &[Rect], scale: f32) -> Rect {
    for _ in 0..8 {
        let margin = rect.expand(6. * scale);
        let Some(below) = avoid
            .iter()
            .filter(|r| r.intersects(margin))
            .map(|r| r.bottom())
            .reduce(f32::max)
        else {
            break;
        };
        rect = rect.translate(vec2(0., below + 8. * scale - rect.top()));
    }
    rect
}

/// A weekly challenge that moved while riding: top centre, below an invite
/// chip and clear of the HUD panels, for its three seconds. It fades out
/// over the last half second unless motion is reduced.
fn challenge_chip(p: &mut Panel<'_>, screen: Rect, text: &str, age: f32, reduce_motion: bool) {
    let total = crate::challenge_live::CHIP_SECONDS;
    if age.is_nan() || !(0. ..total).contains(&age) {
        return;
    }
    let fade = if reduce_motion {
        1.
    } else {
        ((total - age) / 0.5).clamp(0., 1.)
    };
    let scale = p.scale;
    let painter = p.ui.painter().clone();
    let (galley, k) = fit_line(
        &painter,
        text,
        16. * scale,
        FontFamily::Proportional,
        PAPER.gamma_multiply(fade),
        screen.width() - 60. * scale,
    );
    let size = vec2(galley.size().x + 44. * scale, 30. * scale * k);
    let rect = Rect::from_center_size(
        pos2(screen.center().x, screen.top() + 12. * scale + size.y * 0.5),
        size,
    );
    let mut avoid: Vec<Rect> =
        p.ui.ctx()
            .data(|d| d.get_temp::<HudPlates>(HudLoad::plates()))
            .map(|plates| plates.panels)
            .unwrap_or_default();
    avoid.extend(
        p.ui.ctx()
            .data(|d| d.get_temp::<Option<Rect>>(chip_id()).flatten()),
    );
    let rect = step_clear(rect, &avoid, scale);
    painter.rect_filled(
        rect,
        4. * scale,
        Color32::from_rgba_unmultiplied(20, 30, 35, 220).gamma_multiply(fade),
    );
    // The challenge mark: a mint tab on the left.
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(6. * scale, rect.height())),
        2. * scale,
        MINT.gamma_multiply(fade),
    );
    painter.galley(
        pos2(
            rect.left() + 22. * scale,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        PAPER,
    );
    p.ui.ctx()
        .data_mut(|d| d.insert_temp::<Option<Rect>>(challenge_chip_id(), Some(rect)));
    p.announce(
        rect,
        egui::Id::new("challenge notice"),
        &format!("Weekly challenge: {text}"),
    );
}

/// The pages that show notices as cards, bottom right.
fn card_page(page: Page) -> bool {
    !matches!(
        page,
        Page::Play
            | Page::Intro
            | Page::Replay
            | Page::Pause
            | Page::Results
            | Page::Courses
            | Page::FieldGuide
            | Page::ReplayLibrary
            | Page::SkirmishSelect
            | Page::HostSelect
            | Page::Garage
            | Page::ServiceRecord
            | Page::Controls
            | Page::Contacts
            | Page::Relays
            | Page::PlayedWith
            | Page::Keeps
            | Page::Passes
            | Page::Join
            | Page::Waiting
            | Page::Friends
    )
}

/// Invites and friend news on the pages without cards.
fn item_layer(p: &mut Panel<'_>, screen: Rect, f: &Frame<'_>, all: &[Item<'_>]) -> Option<Choice> {
    match f.page {
        Page::Play | Page::Intro | Page::Replay => {
            if f.in_play {
                chip(p, screen, f.page, all, f.account.notice_age);
            }
            None
        }
        // Pause: under the fullscreen button (Combat basics fills the
        // bottom). Results: at the bottom (the standings fill the top).
        Page::Pause => rows(p, screen, f.page, all, Some(80.)),
        Page::Results => rows(p, screen, f.page, all, None),
        // Full-width pages, and pages with a list or panel down the right:
        // a strip across the top right, the one place they leave free.
        Page::Courses
        | Page::FieldGuide
        | Page::ReplayLibrary
        | Page::SkirmishSelect
        | Page::HostSelect
        | Page::Garage
        | Page::ServiceRecord
        | Page::Controls
        | Page::Contacts
        | Page::Relays
        | Page::PlayedWith
        | Page::Keeps
        | Page::Passes
        | Page::Join
        | Page::Waiting => rows(p, screen, f.page, all, Some(10.)),
        // The Friends page lists requests and news itself.
        Page::Friends => {
            let invites: Vec<_> = all
                .iter()
                .copied()
                .filter(|i| matches!(i, Item::Invite(..)))
                .collect();
            if invites.is_empty() {
                None
            } else {
                rows(p, screen, f.page, &invites, Some(10.))
            }
        }
        _ => None,
    }
}

/// The quiet notice that sound moved device: top centre, below any invite
/// chip and clear of the HUD panels, fading out after [`AUDIO_SECONDS`].
fn quiet_chip(p: &mut Panel<'_>, screen: Rect, page: Page, text: &str, age: f32) {
    if age.is_nan() || !(0. ..AUDIO_SECONDS).contains(&age) {
        return;
    }
    let fade = (AUDIO_SECONDS - age).clamp(0., 1.);
    let scale = p.scale;
    let painter = p.ui.painter().clone();
    let (galley, k) = fit_line(
        &painter,
        text,
        15. * scale,
        FontFamily::Proportional,
        PAPER.gamma_multiply(fade),
        screen.width() - 46. * scale,
    );
    let size = vec2(galley.size().x + 30. * scale, 28. * scale * k);
    let mut rect = Rect::from_center_size(
        pos2(screen.center().x, screen.top() + 12. * scale + size.y * 0.5),
        size,
    );
    let mut avoid = Vec::new();
    if page == Page::Play {
        avoid.extend(
            p.ui.ctx()
                .data(|d| d.get_temp::<HudPlates>(HudLoad::plates()))
                .map(|plates| plates.panels)
                .unwrap_or_default(),
        );
    }
    avoid.extend(
        p.ui.ctx()
            .data(|d| d.get_temp::<Option<Rect>>(chip_id()).flatten()),
    );
    avoid.extend(
        p.ui.ctx()
            .data(|d| d.get_temp::<Option<Rect>>(challenge_chip_id()).flatten()),
    );
    for _ in 0..8 {
        let margin = rect.expand(6. * scale);
        let Some(below) = avoid
            .iter()
            .filter(|r| r.intersects(margin))
            .map(|r| r.bottom())
            .reduce(f32::max)
        else {
            break;
        };
        rect = rect.translate(vec2(0., below + 8. * scale - rect.top()));
    }
    painter.rect_filled(
        rect,
        4. * scale,
        Color32::from_rgba_unmultiplied(20, 30, 35, 210).gamma_multiply(fade),
    );
    painter.galley(
        pos2(
            rect.left() + 15. * scale,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        PAPER,
    );
    p.announce(rect, egui::Id::new("audio notice"), text);
}

/// The in-play chip: the first item, top centre, clear of the HUD panels.
fn chip(p: &mut Panel<'_>, screen: Rect, page: Page, all: &[Item<'_>], age: f32) {
    if age.is_nan() || age >= CHIP_SECONDS {
        return;
    }
    let fade = ((CHIP_SECONDS - age) / CHIP_FADE).clamp(0., 1.);
    let first = all[0];
    let mut line = first.spoken();
    match first {
        Item::Invite(..) => line.push_str("  ·  open Pause to join"),
        Item::Request(_) => line.push_str("  ·  answer in Friends"),
        Item::Added(_) => {}
    }
    if all.len() > 1 {
        line.push_str(&format!("  ·  +{} more", all.len() - 1));
    }
    let scale = p.scale;
    let painter = p.ui.painter().clone();
    let (galley, k) = fit_line(
        &painter,
        &line,
        17. * scale,
        FontFamily::Proportional,
        PAPER.gamma_multiply(fade),
        screen.width() - 50. * scale,
    );
    let size = vec2(galley.size().x + 34. * scale, 34. * scale * k);
    let mut rect = Rect::from_center_size(
        pos2(screen.center().x, screen.top() + 12. * scale + size.y * 0.5),
        size,
    );
    // Step down past any HUD panel in the way. Only the riding HUD reports
    // its panels, each frame.
    if page == Page::Play {
        let panels =
            p.ui.ctx()
                .data(|d| d.get_temp::<HudPlates>(HudLoad::plates()))
                .map(|plates| plates.panels)
                .unwrap_or_default();
        for _ in 0..8 {
            let margin = rect.expand(6. * scale);
            let Some(below) = panels
                .iter()
                .filter(|panel| panel.intersects(margin))
                .map(|panel| panel.bottom())
                .reduce(f32::max)
            else {
                break;
            };
            rect = rect.translate(vec2(0., below + 8. * scale - rect.top()));
        }
    }
    painter.rect_filled(
        rect,
        4. * scale,
        Color32::from_rgba_unmultiplied(20, 30, 35, 232).gamma_multiply(fade),
    );
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(5. * scale, rect.height())),
        2. * scale,
        MINT.gamma_multiply(fade),
    );
    painter.galley(
        pos2(
            rect.left() + 18. * scale,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        PAPER,
    );
    // A screen reader hears every item, not only the first.
    let mut said = line.split("  ·  +").next().unwrap_or(&line).to_owned();
    for item in &all[1..] {
        said.push_str(". ");
        said.push_str(&item.spoken());
    }
    p.announce(rect, chip_id().with("label"), &said);
    p.ui.ctx()
        .data_mut(|d| d.insert_temp(chip_id(), Some(rect)));
}

/// A slim row per item on the right, from `top` down or up from the
/// bottom: for pages with no room for cards. Joining from Pause leaves the
/// match, so it asks twice, and friends wait until the match is over.
fn rows(
    p: &mut Panel<'_>,
    screen: Rect,
    page: Page,
    all: &[Item<'_>],
    top: Option<f32>,
) -> Option<Choice> {
    let w = 430.;
    let left = screen.width() / p.scale - w - 24.;
    let bottom = screen.height() / p.scale - 24.;
    let shown = all.len().min(2);
    let from_top = top.is_some();
    let m = row_measures();
    let step = m.height + 8.;
    let top = top.unwrap_or(bottom - shown as f32 * step);
    let mut chosen = None;
    if all.len() > shown {
        p.text(
            left,
            if from_top {
                top + shown as f32 * step
            } else {
                top - 22.
            },
            14.,
            &format!("+{} more waiting on Home", all.len() - shown),
            PAPER,
            false,
        );
    }
    for (row, item) in all.iter().take(shown).enumerate() {
        let y = top + row as f32 * step;
        let bounds = p.rect(left, y, w, m.height);
        p.ui.painter().rect_filled(bounds, 3., INK);
        p.ui.painter()
            .rect_filled(p.rect(left, y, 5., m.height), 2., MINT);
        let (head, text) = match item {
            Item::Invite(..) => ("ROOM INVITE", format!("from {}", item.name())),
            Item::Request(_) => (
                "FRIEND REQUEST",
                format!("{} wants to be friends", item.name()),
            ),
            Item::Added(_) => ("FRIENDS", format!("{} added you", item.name())),
        };
        p.text(left + 16., y + 5., 12., head, MINT, true);
        let painter =
            p.ui.painter()
                .with_clip_rect(p.rect(left, y, w - 140., m.height));
        let (galley, _) = fit_line(
            &painter,
            &text,
            18. * p.scale,
            FontFamily::Proportional,
            PAPER,
            (w - 156.) * p.scale,
        );
        painter.galley(p.xy(left + 16., y + m.body), galley, PAPER);
        p.announce(bounds, egui::Id::new(("notify row", row)), &item.spoken());
        let bx = left + w - 132.;
        match *item {
            Item::Invite(i, _) => {
                // Joining leaves this match or room: ask twice.
                let joined = if matches!(page, Page::Pause | Page::Waiting) {
                    p.confirm_button(bx, y + 5., 122., "Join", "Again")
                } else {
                    p.button_with_id(
                        egui::Id::new(("join invite", i)),
                        bx,
                        y + 5.,
                        122.,
                        "Join",
                        true,
                    )
                    .clicked()
                };
                if joined {
                    chosen = Some(Choice::JoinInvite(i));
                }
            }
            // Friends waits until the match is over.
            _ if page == Page::Pause => {
                p.text(bx, y + 16., 14., "After the match", MINT, false);
            }
            _ => {
                if p.button_with_id(
                    egui::Id::new(("notify friends", row)),
                    bx,
                    y + 5.,
                    122.,
                    "Friends",
                    false,
                )
                .clicked()
                {
                    chosen = Some(Choice::Friends);
                }
            }
        }
    }
    chosen
}

/// The menu pages: a card per item, bottom right.
fn cards(p: &mut Panel<'_>, screen: Rect, all: &[Item<'_>], crashed: bool) -> Option<Choice> {
    let hidden: std::collections::BTreeSet<String> =
        p.ui.ctx()
            .data(|d| d.get_temp(hidden_id()))
            .unwrap_or_default();
    let shown: Vec<_> = all
        .iter()
        .filter(|i| matches!(i, Item::Invite(..)) || !hidden.contains(&i.key()))
        .collect();
    let mut chosen = None;
    let w = 340.;
    let left = screen.width() / p.scale - w - 24.;
    let bottom = screen.height() / p.scale - 24.;
    let m = card_measures();
    let step = m.height + 8.;
    // The crash card takes the bottom slot.
    let first = usize::from(crashed);
    if crashed {
        chosen = crash_card(p, left, bottom - step, w);
    }
    let count = shown.len().min(3 - first);
    if shown.len() > count {
        p.text(
            left,
            bottom - (first + count) as f32 * step - 20.,
            14.,
            &format!("+{} more waiting", shown.len() - count),
            PAPER,
            false,
        );
    }
    for (slot, item) in shown.into_iter().take(count).enumerate() {
        let y = bottom - (first + slot) as f32 * step - step;
        p.ui.painter()
            .rect_filled(p.rect(left, y, w, m.height), 3., INK);
        let (head, title) = match item {
            Item::Invite(..) => ("ROOM INVITE", format!("{} invited you", item.name())),
            Item::Request(_) => (
                "FRIEND REQUEST",
                format!("{} wants to be friends", item.name()),
            ),
            Item::Added(_) => ("FRIENDS", format!("{} added you", item.name())),
        };
        p.text(left + 14., y + 8., 13., head, MINT, true);
        title_line(p, (left, y, w), m.body, &title);
        p.announce(
            p.rect(left, y, w, m.height),
            egui::Id::new(("invite", slot)),
            &item.spoken(),
        );
        let (first, second, first_label, second_label) = match *item {
            Item::Invite(i, _) => (
                Choice::JoinInvite(i),
                Some(Choice::DismissInvite(i)),
                "Join",
                "Dismiss",
            ),
            Item::Request(_) => (Choice::Friends, None, "Friends", "Later"),
            Item::Added(_) => (Choice::Friends, Some(Choice::SeenAddedYou), "Friends", "OK"),
        };
        let id = |what: &str| match *item {
            Item::Invite(i, _) => egui::Id::new((format!("{what} invite"), i)),
            _ => egui::Id::new(("notify card", what, slot)),
        };
        let join = if first_label == "Join" {
            "join"
        } else {
            "open"
        };
        if p.button_with_id(id(join), left + 14., y + m.buttons, 150., first_label, true)
            .clicked()
        {
            chosen = Some(first);
        }
        let dismiss = if second_label == "Dismiss" {
            "dismiss"
        } else {
            "later"
        };
        if p.button_with_id(
            id(dismiss),
            left + 174.,
            y + m.buttons,
            150.,
            second_label,
            false,
        )
        .clicked()
        {
            match second {
                Some(c) => chosen = Some(c),
                None => {
                    let key = item.key();
                    p.ui.ctx().data_mut(|d| {
                        d.get_temp_mut_or_default::<std::collections::BTreeSet<String>>(hidden_id())
                            .insert(key)
                    });
                }
            }
        }
    }
    chosen
}

/// A card's title line, in the display face, at `body` below its top:
/// a long name gives back the text size's growth before it is cut.
fn title_line(p: &Panel<'_>, (left, y, w): (f32, f32, f32), body: f32, title: &str) {
    let m = card_measures();
    let painter =
        p.ui.painter()
            .with_clip_rect(p.rect(left, y, w - 8., m.height));
    let (galley, _) = fit_line(
        &painter,
        title,
        18. * p.scale,
        FontFamily::Name("Display".into()),
        PAPER,
        (w - 22.) * p.scale,
    );
    painter.galley(p.xy(left + 14., y + body), galley, PAPER);
}

/// The card after a crash: Open crash folder and Dismiss.
fn crash_card(p: &mut Panel<'_>, left: f32, y: f32, w: f32) -> Option<Choice> {
    let m = card_measures();
    p.ui.painter()
        .rect_filled(p.rect(left, y, w, m.height), 3., INK);
    p.ui.painter()
        .rect_filled(p.rect(left, y, 5., m.height), 2., COPPER);
    p.text(left + 14., y + 8., 13., "LAST TIME", COPPER, true);
    title_line(p, (left, y, w), m.body, "The game closed unexpectedly");
    p.announce(
        p.rect(left, y, w, m.height),
        egui::Id::new("crash notice"),
        "Pecking Order closed unexpectedly last time. A crash report was saved.",
    );
    let mut chosen = None;
    if p.button_with_id(
        egui::Id::new("open crash folder"),
        left + 14.,
        y + m.buttons,
        176.,
        "Open crash folder",
        true,
    )
    .clicked()
    {
        chosen = Some(Choice::OpenCrashFolder);
    }
    if p.button_with_id(
        egui::Id::new("dismiss crash"),
        left + 200.,
        y + m.buttons,
        124.,
        "Dismiss",
        false,
    )
    .clicked()
    {
        chosen = Some(Choice::DismissCrash);
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::super::account::tests::{buttons, shot, texts};
    use super::super::hud_audit::notified;
    use super::*;

    /// A seeded bot match a few seconds in, seen from the first seat.
    fn live() -> (Snapshot, Vec<ScoreEntry>) {
        use peck_session::{Game, Rules, authority::*};
        let mut game = Game::new(
            Rules {
                bots: 4,
                seats: 8,
                ..Rules::default()
            },
            5,
        );
        for tick in 1..=5 * peck_session::HZ {
            game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
                .unwrap();
        }
        let mut scores: Vec<_> = game.scores().collect();
        scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
        (game.snapshot(1001).unwrap(), scores)
    }

    /// One invite and one friend request reach the player wherever they
    /// are: an "… invited you" node on every page, riding included.
    #[test]
    fn an_invite_is_seen_on_every_page() {
        let (frame, scores) = live();
        for page in [
            Page::Play,
            Page::Results,
            Page::Settings,
            Page::Courses,
            Page::Cup,
            Page::Pause,
            Page::Home,
            Page::Advanced,
            Page::Garage,
            Page::Friends,
            Page::Keeps,
            Page::Waiting,
            Page::Replay,
        ] {
            let mut s = shot(page, notified());
            if matches!(page, Page::Play | Page::Pause | Page::Results) {
                s.frame = Some(&frame);
                s.scores = &scores;
            }
            let t = texts(&mut s);
            assert!(
                t.iter().any(|l| l.contains(" invited you")),
                "page {}: no invite in {t:?}",
                page as u8
            );
            if page != Page::Friends {
                assert!(
                    t.iter().any(|l| l.contains("Kit wants to be friends")),
                    "page {}: no request in {t:?}",
                    page as u8
                );
            }
        }
    }

    /// Home's account button counts what waits; with nothing, it's the name.
    #[test]
    fn the_account_button_counts_what_waits() {
        let b = buttons(&mut shot(Page::Home, notified()));
        assert!(b.iter().any(|l| l == "Alex · 2 waiting"), "{b:?}");
        let three = AccountView {
            added_you: vec!["Pat".into()],
            ..notified()
        };
        let b = buttons(&mut shot(Page::Home, three));
        assert!(b.iter().any(|l| l == "Alex · 3 waiting"), "{b:?}");
        let quiet = AccountView {
            name: Some("Alex Rider".into()),
            ..Default::default()
        };
        let b = buttons(&mut shot(Page::Home, quiet));
        assert!(b.iter().any(|l| l == "Alex"), "{b:?}");
        assert!(!b.iter().any(|l| l.contains("waiting")), "{b:?}");
    }

    /// Menu cards act: Join and Dismiss for an invite, Open Friends for a
    /// request; Pause asks twice before joining; Results offers Friends.
    #[test]
    fn the_cards_and_rows_offer_their_actions() {
        let b = buttons(&mut shot(Page::Settings, notified()));
        for want in ["Join", "Dismiss", "Friends", "Later"] {
            assert!(b.iter().any(|l| l == want), "{want}: {b:?}");
        }
        let (frame, scores) = live();
        let mut s = shot(Page::Pause, notified());
        s.frame = Some(&frame);
        s.scores = &scores;
        let b = buttons(&mut s);
        assert!(b.iter().any(|l| l == "Join"), "{b:?}");
        let t = texts(&mut s);
        assert!(t.iter().any(|l| l == "Sam invited you to a room"), "{t:?}");
        let mut s = shot(Page::Results, notified());
        s.frame = Some(&frame);
        s.scores = &scores;
        let b = buttons(&mut s);
        assert!(
            b.iter().any(|l| l == "Join") && b.iter().any(|l| l == "Friends"),
            "{b:?}"
        );
    }

    /// Set the game's own notices for the next shots on this thread.
    fn system(crashed: bool, audio: Option<(&str, f32)>) {
        super::super::TEST_SYSTEM.with(|s| {
            *s.borrow_mut() = (
                crashed,
                audio.map(|(text, _)| text.to_owned()),
                audio.map_or(0., |(_, age)| age),
            )
        });
    }

    /// After a crash, Home offers the crash folder and Dismiss, below any
    /// invite card; without one, neither button is there.
    #[test]
    fn home_offers_the_crash_folder_after_a_crash() {
        system(true, None);
        let b = buttons(&mut shot(Page::Home, AccountView::default()));
        let t = texts(&mut shot(Page::Home, AccountView::default()));
        system(false, None);
        for want in ["Open crash folder", "Dismiss"] {
            assert!(b.iter().any(|l| l == want), "{want}: {b:?}");
        }
        assert!(
            t.iter()
                .any(|l| l.contains("Pecking Order closed unexpectedly last time")),
            "{t:?}"
        );
        // With invites waiting too, both show.
        system(true, None);
        let b = buttons(&mut shot(Page::Settings, notified()));
        system(false, None);
        for want in ["Open crash folder", "Join", "Dismiss"] {
            assert!(b.iter().any(|l| l == want), "{want}: {b:?}");
        }
        let b = buttons(&mut shot(Page::Home, AccountView::default()));
        assert!(!b.iter().any(|l| l == "Open crash folder"), "{b:?}");
    }

    /// "Audio moved to …" shows quietly on any page, riding included, and
    /// is gone once its time is up.
    #[test]
    fn the_audio_notice_shows_and_fades() {
        let (frame, scores) = live();
        for page in [Page::Home, Page::Play, Page::Join, Page::Results] {
            system(false, Some(("Audio moved to Headphones", 1.)));
            let mut s = shot(page, notified());
            if matches!(page, Page::Play | Page::Results) {
                s.frame = Some(&frame);
                s.scores = &scores;
            }
            let t = texts(&mut s);
            assert!(
                t.iter().any(|l| l == "Audio moved to Headphones"),
                "page {}: {t:?}",
                page as u8
            );
            system(
                false,
                Some(("Audio moved to Headphones", AUDIO_SECONDS + 0.1)),
            );
            let t = texts(&mut s);
            system(false, None);
            assert!(
                !t.iter().any(|l| l == "Audio moved to Headphones"),
                "page {}: {t:?}",
                page as u8
            );
        }
    }

    /// The crash card and the audio notice, as drawn.
    /// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_system_notices -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_system_notices() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let (frame, scores) = live();
        system(true, Some(("Audio moved to Headphones (USB Audio)", 1.)));
        let mut shots: Vec<_> = [
            ("home", Page::Home, AccountView::default(), 1280u32, 720u32),
            ("home-invites", Page::Home, notified(), 1280, 720),
            ("home-small", Page::Home, AccountView::default(), 660, 440),
            ("play", Page::Play, AccountView::default(), 1280, 720),
        ]
        .into_iter()
        .map(|(name, page, account, w, h)| {
            let mut s = shot(page, account);
            if page == Page::Play {
                s.frame = Some(&frame);
                s.scores = &scores;
            }
            (dir.join(format!("system-notice-{name}.png")), w, h, s)
        })
        .collect();
        let result = capture_menus(&mut shots);
        system(false, None);
        result
    }

    /// The notice cards and rows on the menu pages, as drawn.
    /// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_notify_pages -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_notify_pages() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let (frame, scores) = live();
        let mut shots: Vec<_> = [
            ("home", Page::Home),
            ("settings", Page::Settings),
            ("courses", Page::Courses),
            ("cup", Page::Cup),
            ("pause", Page::Pause),
            ("results", Page::Results),
            ("garage", Page::Garage),
            ("lobby", Page::Waiting),
            ("friends", Page::Friends),
            ("field-guide", Page::FieldGuide),
            ("skirmish", Page::SkirmishSelect),
            ("host", Page::HostSelect),
            ("replays", Page::ReplayLibrary),
            ("options", Page::Advanced),
            ("accessibility", Page::Accessibility),
            ("controls", Page::Controls),
            ("join", Page::Join),
            ("account", Page::Account),
            ("contacts", Page::Contacts),
            ("relays", Page::Relays),
            ("friend-link", Page::FriendLink),
            ("played-with", Page::PlayedWith),
            ("keeps", Page::Keeps),
            ("passes", Page::Passes),
            ("lap", Page::Lap),
            ("range", Page::TargetResults),
            ("training-done", Page::TrainingDone),
        ]
        .into_iter()
        .map(|(name, page)| {
            let mut s = shot(page, notified());
            if matches!(page, Page::Pause | Page::Results) {
                s.frame = Some(&frame);
                s.scores = &scores;
            }
            (dir.join(format!("notify-{name}.png")), 1280u32, 720u32, s)
        })
        .collect();
        capture_menus(&mut shots)
    }
}
