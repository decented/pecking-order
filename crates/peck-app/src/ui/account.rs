//! The My Signet pages: sign-in (Account) and Contacts, the lobby's contact
//! picker and the invite card on Home. Everything they show comes from an
//! [`AccountView`] built each frame from `crate::account::Account`.

use super::*;
use crate::account::{PairStage, SignInStage};
use std::collections::BTreeMap;

/// One contact, as the Contacts page and the lobby picker list it.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactRow {
    pub name: String,
    /// "Kin", "Kith", "Ken", or "" when My Signet gives no tier.
    pub tier: &'static str,
    /// My Signet lets this game invite them (their tier allows it).
    pub may_invite: bool,
    /// In the played-with book, so an invite can reach their game.
    pub played: bool,
}

/// An invite someone sent to this game.
#[derive(Clone, Debug, PartialEq)]
pub struct InviteRow {
    pub from: String,
    pub code: String,
}

/// What the My Signet pages show this frame.
#[derive(Clone, Debug)]
pub struct AccountView {
    /// The persona's name, while signed in.
    pub name: Option<String>,
    /// This install holds a live attestation.
    pub attested: bool,
    pub stage: SignInStage,
    /// The My Signet link to open (Sign in with Signet).
    pub app_link: Option<String>,
    /// The `nostrconnect://` URI for the QR (the other way).
    pub qr: Option<String>,
    /// Signing in with a pasted bunker:// (nothing to open or scan).
    pub bunker: bool,
    pub pair: PairStage,
    /// (web link, `signet-grant://` for a phone's QR).
    pub pair_links: Option<(String, String)>,
    pub has_grant: bool,
    pub stale: bool,
    pub refreshing: bool,
    pub contacts: Vec<ContactRow>,
    pub played_with: usize,
    pub invites: Vec<InviteRow>,
    pub notice: Option<String>,
    /// Verified persona names in the hosted room, by rider id.
    pub roster_names: BTreeMap<u64, String>,
    /// The lobby's contact picker is open.
    pub picker: bool,
    /// Friends, riders met, My Keeps and passes.
    pub social: super::SocialView,
    /// Names of friends who added you, not yet seen on the Friends page.
    pub added_you: Vec<String>,
    /// Seconds since the newest invite, request or "added you" arrived:
    /// the in-play chip shows for the first six.
    pub notice_age: f32,
    /// The daily gorge's friends board.
    pub daily: crate::daily_board::View,
}

impl Default for AccountView {
    fn default() -> Self {
        Self {
            name: None,
            attested: false,
            stage: SignInStage::Idle,
            app_link: None,
            qr: None,
            bunker: false,
            pair: PairStage::Idle,
            pair_links: None,
            has_grant: false,
            stale: false,
            refreshing: false,
            contacts: Vec::new(),
            played_with: 0,
            invites: Vec::new(),
            notice: None,
            roster_names: BTreeMap::new(),
            picker: false,
            social: Default::default(),
            added_you: Vec::new(),
            notice_age: 0.,
            daily: Default::default(),
        }
    }
}

/// A QR code for `data`, drawn as dark modules on a light square of side `size`.
pub(super) fn qr(p: &Panel<'_>, x: f32, y: f32, size: f32, data: &str) {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else {
        p.text(x, y, 14., "Link too long for a QR code", ORANGE, false);
        return;
    };
    let width = code.width();
    let quiet = 2;
    let cells = (width + 2 * quiet) as f32;
    let cell = size / cells;
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(x, y, size, size), 0., Color32::WHITE);
    let colors = code.to_colors();
    for (i, c) in colors.iter().enumerate() {
        if *c == qrcode::Color::Dark {
            let (cx, cy) = ((i % width + quiet) as f32, (i / width + quiet) as f32);
            painter.rect_filled(
                p.rect(x + cx * cell, y + cy * cell, cell + 0.05, cell + 0.05),
                0.,
                Color32::BLACK,
            );
        }
    }
    p.accessible_label(
        p.rect(x, y, size, size),
        egui::Id::new(("qr", data.len())),
        "QR code to scan with My Signet",
    );
}

/// "Got a bunker:// link?": paste your signer's own address and sign in
/// with it. The field hides what's pasted: the link carries a secret.
fn bunker_field(p: &mut Panel<'_>, y: f32, bunker: &mut String) -> Option<Choice> {
    p.text(40., y, 15., "GOT A BUNKER:// LINK?", MINT, true);
    let field = p.ui.put(
        p.rect(40., y + 22., 287., 32.),
        egui::TextEdit::singleline(bunker)
            .password(true)
            .hint_text("Paste it from your signer"),
    );
    let done = pad_keyboard::attach(
        p,
        &field,
        bunker,
        pad_keyboard::Field::secret("BUNKER LINK"),
    );
    accessible_name(field.clone(), "Bunker link");
    let enter = done || field.lost_focus() && p.ui.input(|i| i.key_pressed(egui::Key::Enter));
    let go = p.button(335., y + 22., 112., "Sign in", false);
    ((go || enter) && !bunker.trim().is_empty()).then_some(Choice::SignInBunker)
}

/// A copy button whose label says when it has copied.
fn copy_button(p: &mut Panel<'_>, x: f32, y: f32, w: f32, label: &str, text: &str) {
    let ctx = p.ui.ctx().clone();
    let id = egui::Id::new(("copied", label));
    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 2.);
    if p.button_with_id(id, x, y, w, if copied { "Copied" } else { label }, false)
        .clicked()
    {
        ctx.copy_text(text.to_owned());
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
}

/// Wrapped text inside the panel, `width` wide; returns its height.
pub(super) fn para(
    p: &Panel<'_>,
    x: f32,
    y: f32,
    width: f32,
    size: f32,
    text: &str,
    color: Color32,
) -> f32 {
    let galley = fit_layout(
        p.ui.painter(),
        text.to_owned(),
        fonts::proportional(size * p.scale),
        color,
        width * p.scale,
    );
    let h = galley.size().y / p.scale;
    p.ui.painter().galley(p.xy(x, y), galley, color);
    h
}

/// The Account page: sign in with My Signet, or who is signed in.
pub(super) fn account_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
    bunker: &mut String,
) -> Option<Choice> {
    let bw = 297.;
    let mut y = base + 150.;
    if let Some(notice) = &a.notice {
        y += para(p, 40., y, 400., 15., notice, ORANGE) + 10.;
    }
    if let Some(name) = &a.name {
        p.text(40., y, 15., "SIGNED IN AS", MINT, true);
        p.text(40., y + 19., 34., name, PAPER, true);
        // The next line keeps a line height under the name.
        y += (19. + p.line_h(34., true) + 2.).max(66.);
        let line = match &a.stage {
            SignInStage::Done { warning: Some(w) } => w.clone(),
            _ if a.attested => "Everyone in a room with you can see it's really you.".into(),
            _ => "This computer isn't confirmed yet. Sign out and in again to confirm it.".into(),
        };
        y += para(p, 40., y, 400., 15., &line, PAPER) + 14.;
        if p.button(40., y, 145., "Friends", false) {
            return Some(Choice::Friends);
        }
        if p.button(192., y, 145., "Contacts", false) {
            return Some(Choice::Contacts);
        }
        if p.confirm_button(40., y + 52., bw, "Sign out", "Again: sign out") {
            return Some(Choice::SignOut);
        }
        para(
            p,
            40.,
            y + 108.,
            400.,
            13.,
            "Signing out forgets this persona and its contacts here, and gives this computer a new key: passes to your Keep stop working.",
            MINT,
        );
    } else {
        match &a.stage {
            SignInStage::Idle | SignInStage::Done { .. } => {
                y += para(
                    p,
                    40.,
                    y,
                    400.,
                    16.,
                    "Sign in with My Signet to show riders it's really you, see your contacts, and invite them to your rooms. It's optional: rooms work without it.",
                    PAPER,
                ) + 18.;
                if p.primary_button(40., y, bw, "Sign in with My Signet") {
                    return Some(Choice::SignIn);
                }
                if p.button(40., y + 52., bw, "Sign in another way", false) {
                    return Some(Choice::SignInOtherWay);
                }
                p.text(
                    40.,
                    y + 100.,
                    13.,
                    "A QR code for My Signet on your phone.",
                    MINT,
                    false,
                );
                if let Some(c) = bunker_field(p, y + 136., bunker) {
                    return Some(c);
                }
            }
            SignInStage::Preparing => {
                let line = if a.bunker {
                    "Reaching your signer…"
                } else {
                    "Finding a relay…"
                };
                p.text(40., y, 18., line, MINT, false);
                if p.button(40., y + 40., bw, "Cancel", false) {
                    return Some(Choice::CancelSignIn);
                }
            }
            SignInStage::Approve => {
                if let Some(uri) = &a.qr {
                    y += para(
                        p,
                        40.,
                        y,
                        400.,
                        16.,
                        "Scan this with My Signet on your phone, then approve.",
                        PAPER,
                    ) + 12.;
                    qr(p, screen.width() / p.scale - 330., base + 146., 290., uri);
                    copy_button(p, 40., y, bw, "Copy the link", uri);
                    y += 52.;
                } else if a.bunker {
                    y += para(
                        p,
                        40.,
                        y,
                        400.,
                        16.,
                        "Approve Pecking Order in your signer if it asks. Then it carries on by itself.",
                        PAPER,
                    ) + 14.;
                } else {
                    y += para(
                        p,
                        40.,
                        y,
                        400.,
                        16.,
                        "Open My Signet in your browser and approve Pecking Order, or scan the code with your phone. Then it carries on by itself.",
                        PAPER,
                    ) + 12.;
                    if p.primary_button(40., y, bw, "Open My Signet") {
                        return Some(Choice::OpenSignInLink);
                    }
                    if let Some(link) = &a.app_link {
                        copy_button(p, 40., y + 52., bw, "Copy the link", link);
                        // From the couch: scan it with a phone, approve there.
                        let x = screen.width() / p.scale - 330.;
                        qr(p, x, base + 146., 290., link);
                        p.ui.painter()
                            .rect_filled(p.rect(x, base + 442., 290., 30.), 3., INK);
                        p.text(
                            x + 10.,
                            base + 448.,
                            14.,
                            "Scan with your phone to approve there",
                            PAPER,
                            false,
                        );
                    }
                    y += 104.;
                }
                if p.button(40., y, bw, "Cancel", false) {
                    return Some(Choice::CancelSignIn);
                }
            }
            SignInStage::Signing => {
                para(
                    p,
                    40.,
                    y,
                    400.,
                    18.,
                    "Approved. My Signet is confirming this computer…",
                    MINT,
                );
                if p.button(40., y + 52., bw, "Cancel", false) {
                    return Some(Choice::CancelSignIn);
                }
            }
            SignInStage::Failed(reason) => {
                y += para(p, 40., y, 400., 16., reason, ORANGE) + 14.;
                if p.primary_button(40., y, bw, "Try again") {
                    return Some(Choice::SignIn);
                }
                if p.button(40., y + 52., bw, "Sign in another way", false) {
                    return Some(Choice::SignInOtherWay);
                }
                if let Some(c) = bunker_field(p, y + 110., bunker) {
                    return Some(c);
                }
            }
        }
    }
    if p.button(40., base + 520., 171., "Relays", false) {
        return Some(Choice::Relays);
    }
    if p.button(40., base + 570., bw, "Back", false) {
        return Some(Choice::Back);
    }
    None
}

/// The Contacts page: the contacts My Signet shares with this game.
pub(super) fn contacts_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
) -> Option<Choice> {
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
            "Sign in with My Signet first: the contacts it shares belong to your persona.",
            PAPER,
        );
        if p.primary_button(40., y + 70., bw, "Sign in") {
            return Some(Choice::Account);
        }
    } else {
        match &a.pair {
            PairStage::Waiting => {
                y += para(
                    p,
                    40.,
                    y,
                    400.,
                    15.,
                    "Open My Signet and allow Pecking Order to read your contacts, or scan the code with My Signet on your phone. My Signet then shows a code.",
                    PAPER,
                ) + 12.;
                if p.primary_button(40., y, bw, "Open My Signet") {
                    return Some(Choice::OpenPairLink);
                }
                if let Some((web, uri)) = &a.pair_links {
                    copy_button(p, 40., y + 52., bw, "Copy the link", web);
                    qr(p, screen.width() / p.scale - 330., base + 146., 290., uri);
                }
                if p.button(40., y + 104., bw, "Cancel", false) {
                    return Some(Choice::CancelPairing);
                }
            }
            PairStage::Code(code) => {
                p.text(40., y, 15., "TYPE THIS CODE INTO MY SIGNET", MINT, true);
                p.text(40., y + 20., 44., code, ORANGE, true);
                p.announce(
                    p.rect(40., y, 330., 70.),
                    egui::Id::new("pairing code"),
                    &format!("Verification code {code}"),
                );
                y += 80.;
                y += para(
                    p,
                    40.,
                    y,
                    400.,
                    15.,
                    "Press Continue only after My Signet says the code matched. If it didn't, cancel and start again.",
                    PAPER,
                ) + 12.;
                if p.primary_button(40., y, bw, "Continue") {
                    return Some(Choice::ConfirmPairing);
                }
                if p.button(40., y + 52., bw, "Cancel", false) {
                    return Some(Choice::CancelPairing);
                }
            }
            PairStage::Confirming => {
                p.text(40., y, 18., "Fetching your contacts…", MINT, false);
            }
            PairStage::Idle | PairStage::Failed(_) => {
                if let PairStage::Failed(reason) = &a.pair {
                    y += para(p, 40., y, 400., 15., reason, ORANGE) + 8.;
                }
                if !a.has_grant {
                    y += para(
                        p,
                        40.,
                        y,
                        400.,
                        15.,
                        "Let My Signet share your contacts with Pecking Order: their names and tiers, and who you've blocked. Your Kin and Kith can be invited to your rooms.",
                        PAPER,
                    ) + 14.;
                    if p.primary_button(40., y, bw, "Link my contacts") {
                        return Some(Choice::PairContacts);
                    }
                } else {
                    let status = if a.refreshing {
                        "Refreshing…".to_owned()
                    } else if a.stale {
                        "Out of date: refresh to invite anyone.".to_owned()
                    } else {
                        format!(
                            "{} contacts · {} played with",
                            a.contacts.len(),
                            a.played_with
                        )
                    };
                    p.text(
                        40.,
                        y,
                        15.,
                        &status,
                        if a.stale { ORANGE } else { MINT },
                        false,
                    );
                    if p.button(40., y + 28., 171., "Refresh", false) {
                        return Some(Choice::RefreshContacts);
                    }
                    if p.confirm_button(220., y + 28., 160., "Forget", "Again") {
                        return Some(Choice::ForgetContacts);
                    }
                    contact_list(p, screen, base, &a.contacts, None);
                }
            }
        }
    }
    if p.button(40., base + 570., bw, "Back", false) {
        return Some(Choice::Back);
    }
    None
}

/// The contacts on the right of the screen; with `invite` (the room code),
/// a button by each one this game may invite.
fn contact_list(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    contacts: &[ContactRow],
    invite: Option<&str>,
) -> Option<Choice> {
    let left = screen.width() / p.scale - 380.;
    let rect = p.rect(left, base + 146., 356., 420.);
    p.ui.painter().rect_filled(rect, 3., INK);
    p.text(
        left + 15.,
        base + 155.,
        21.,
        if invite.is_some() {
            "INVITE A CONTACT"
        } else {
            "MY SIGNET CONTACTS"
        },
        MINT,
        true,
    );
    if contacts.is_empty() {
        p.text(
            left + 15.,
            base + 190.,
            15.,
            "No contacts shared yet.",
            PAPER,
            false,
        );
        return None;
    }
    let list = p.rect(left + 10., base + 188., 340., 370.);
    let scale = p.scale;
    let mut chosen = None;
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(list));
    egui::ScrollArea::vertical()
        .max_height(list.height())
        .show(&mut child, |u| {
            for (i, c) in contacts.iter().enumerate() {
                u.horizontal(|u| {
                    u.set_min_height(28. * scale);
                    let left = egui::Layout::left_to_right(egui::Align::Center);
                    let name = egui::RichText::new(&c.name).size(16. * scale).color(PAPER);
                    u.allocate_ui_with_layout(vec2(170., 26.) * scale, left, |u| {
                        u.set_width(170. * scale);
                        u.add(egui::Label::new(name).truncate());
                    });
                    let tier = if c.tier.is_empty() { "—" } else { c.tier };
                    let tier = egui::RichText::new(tier).size(14. * scale).color(MINT);
                    u.allocate_ui_with_layout(vec2(48., 26.) * scale, left, |u| {
                        u.set_width(48. * scale);
                        u.label(tier);
                    });
                    if invite.is_some() {
                        if c.may_invite && c.played {
                            let b = widgets::row_button(
                                u,
                                scale,
                                Some(100.),
                                "Invite",
                                &format!("Invite {}", c.name),
                                (true, false),
                            );
                            if b.clicked() {
                                chosen = Some(Choice::InviteContact(i));
                            }
                        } else {
                            let why = if !c.may_invite {
                                "Not invitable"
                            } else {
                                "Send the code"
                            };
                            u.label(egui::RichText::new(why).size(13. * scale).color(PAPER));
                        }
                    } else if c.played {
                        u.label(egui::RichText::new("Played").size(13. * scale).color(PAPER));
                    }
                });
            }
        });
    chosen
}

/// The lobby's invite list: friends, each with Invite, into this internet room.
pub(super) fn lobby_picker(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    a: &AccountView,
    _code: &str,
) -> Option<Choice> {
    super::friends::lobby_friends(p, screen, base, a)
}

#[cfg(test)]
pub(in crate::ui) mod tests {
    use super::*;
    use egui::accesskit::Role;

    pub(in crate::ui) fn view() -> AccountView {
        AccountView {
            name: Some("Alex Rider".into()),
            attested: true,
            has_grant: true,
            contacts: vec![
                ContactRow {
                    name: "Sam".into(),
                    tier: "Kin",
                    may_invite: true,
                    played: true,
                },
                ContactRow {
                    name: "Jo".into(),
                    tier: "Kith",
                    may_invite: true,
                    played: false,
                },
                ContactRow {
                    name: "Pat".into(),
                    tier: "Ken",
                    may_invite: false,
                    played: true,
                },
            ],
            played_with: 2,
            ..Default::default()
        }
    }

    pub(in crate::ui) fn lobby() -> peck_session::LobbyStatus {
        peck_session::LobbyStatus {
            arena: Default::default(),
            riders: vec![
                peck_session::LobbyRider {
                    id: 1,
                    character: 0,
                },
                peck_session::LobbyRider {
                    id: 2,
                    character: 3,
                },
            ],
            seats: 4,
            countdown: None,
            mode: Default::default(),
            bots: 0,
            difficulty: 1,
            round: 1,
        }
    }

    pub(in crate::ui) fn shot(page: Page, account: AccountView) -> MenuCapture<'static> {
        MenuCapture {
            next_ride: None,
            replay_available: true,
            lan_role: None,
            rematch: None,
            account,
            relays: super::RelaysView::default(),
            lobby: None,
            page,
            frame: None,
            scores: &[],
            kills: &[],
            settings: Settings::default(),
            heat: false,
            award: None,
            xp_seconds: 0.,
            now: 0,
            training: Default::default(),
        }
    }

    /// The accessible buttons a page offers.
    pub(in crate::ui) fn buttons(shot: &mut MenuCapture<'_>) -> Vec<String> {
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
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page(&ctx, screen, shot, &blank);
        let out = paint_page(&ctx, screen, shot, &blank);
        out.platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Button)
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect()
    }

    /// The buttons a page offers that can be pressed now.
    fn enabled_buttons(shot: &mut MenuCapture<'_>) -> Vec<String> {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let blank = ctx.load_texture(
            "blank",
            egui::ColorImage::new([1, 1], vec![INK]),
            Default::default(),
        );
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page(&ctx, screen, shot, &blank);
        let out = paint_page(&ctx, screen, shot, &blank);
        out.platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::Button && !n.is_disabled())
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect()
    }

    /// Every piece of text a page shows that assistive tech can read.
    pub(in crate::ui) fn texts(shot: &mut MenuCapture<'_>) -> Vec<String> {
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
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page(&ctx, screen, shot, &blank);
        let out = paint_page(&ctx, screen, shot, &blank);
        out.platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .flat_map(|(_, n)| [n.label(), n.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    #[test]
    fn signed_out_the_account_page_offers_both_ways_in() {
        let b = buttons(&mut shot(Page::Account, AccountView::default()));
        for want in ["Sign in with My Signet", "Sign in another way", "Back"] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        assert!(!b.iter().any(|l| l == "Sign out"));
    }

    #[test]
    fn signed_out_a_bunker_link_can_be_pasted() {
        let mut s = shot(Page::Account, AccountView::default());
        let b = buttons(&mut s);
        assert!(b.iter().any(|l| l == "Sign in"), "{b:?}");
        assert!(texts(&mut s).iter().any(|t| t == "Bunker link"));
        // And after a failed sign-in, too.
        let failed = AccountView {
            stage: SignInStage::Failed("No answer".into()),
            ..Default::default()
        };
        assert!(
            buttons(&mut shot(Page::Account, failed))
                .iter()
                .any(|l| l == "Sign in")
        );
        // Signed in: no bunker field.
        assert!(
            !texts(&mut shot(Page::Account, view()))
                .iter()
                .any(|t| t == "Bunker link")
        );
    }

    #[test]
    fn sign_in_with_my_signet_shows_a_qr_for_the_couch() {
        let a = AccountView {
            stage: SignInStage::Approve,
            app_link: Some("https://mysignet.app/?auth=1&challenge=abc".into()),
            ..Default::default()
        };
        let t = texts(&mut shot(Page::Account, a));
        assert!(
            t.iter().any(|l| l == "QR code to scan with My Signet"),
            "{t:?}"
        );
        // A pasted bunker: nothing to open or scan.
        let a = AccountView {
            stage: SignInStage::Approve,
            bunker: true,
            ..Default::default()
        };
        let mut s = shot(Page::Account, a);
        assert!(!buttons(&mut s).iter().any(|l| l == "Open My Signet"));
        assert!(
            !texts(&mut s)
                .iter()
                .any(|l| l == "QR code to scan with My Signet")
        );
        assert!(buttons(&mut s).iter().any(|l| l == "Cancel"));
    }

    #[test]
    fn signed_in_the_account_page_offers_contacts_and_sign_out() {
        let b = buttons(&mut shot(Page::Account, view()));
        for want in ["Contacts", "Sign out", "Back"] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        let b = buttons(&mut shot(Page::Home, view()));
        assert!(
            b.iter().any(|l| l == "Alex"),
            "Home names the persona: {b:?}"
        );
        let b = buttons(&mut shot(Page::Home, AccountView::default()));
        assert!(b.iter().any(|l| l == "My Signet"), "{b:?}");
    }

    pub(in crate::ui) fn social() -> crate::ui::SocialView {
        use crate::ui::{FriendRow, KeepRow, MetRow, PlayedRow, PlayedStatus};
        crate::ui::SocialView {
            played: vec![
                PlayedRow {
                    name: "Sam Jones".into(),
                    detail: "3 matches · just now".into(),
                    status: PlayedStatus::Friend,
                },
                PlayedRow {
                    name: "Kit".into(),
                    detail: "1 match · 2 d ago".into(),
                    status: PlayedStatus::AskedYou(0),
                },
                PlayedRow {
                    name: "Lee".into(),
                    detail: "2 matches · yesterday".into(),
                    status: PlayedStatus::Add,
                },
                PlayedRow {
                    name: "Rae".into(),
                    detail: "1 match · just now".into(),
                    status: PlayedStatus::AddBack,
                },
            ],
            friends: vec![
                FriendRow {
                    name: "Sam Jones".into(),
                    games: 3,
                    both_ways: true,
                    hosting: None,
                },
                FriendRow {
                    name: "Dee".into(),
                    games: 0,
                    both_ways: false,
                    hosting: None,
                },
            ],
            met: vec![
                MetRow {
                    name: "Sam Jones".into(),
                    friend: true,
                    added_you: true,
                },
                MetRow {
                    name: "Lee".into(),
                    friend: false,
                    added_you: false,
                },
                MetRow {
                    name: "Rae".into(),
                    friend: false,
                    added_you: true,
                },
            ],
            hellos: vec!["Kit".into()],
            room_code: Some("KMTRWX".into()),
            keeps: vec![KeepRow {
                index: 0,
                name: "Sam Jones's Keep".into(),
                when: "last in yesterday".into(),
                status: "Checking…".into(),
                open: false,
                joinable: true,
            }],
            rooms: vec![],
            rooms_checking: false,
            passes: vec![
                crate::passes::PassRow {
                    id: "00".repeat(16),
                    kind: crate::passes::Kind::Guest,
                    label: None,
                    who: "Guest pass · used by Lee".into(),
                    state: "23 hours left".into(),
                    live: true,
                    link: Some(format!(
                        "pecking-order://keep/{}/{}",
                        "ab".repeat(32),
                        "cd".repeat(32)
                    )),
                },
                crate::passes::PassRow {
                    id: "11".repeat(16),
                    kind: crate::passes::Kind::Personal,
                    label: Some("Dee".into()),
                    who: "For Dee".into(),
                    state: "Cancelled".into(),
                    live: false,
                    link: None,
                },
            ],
            ..Default::default()
        }
    }

    /// [`social_open`] with three public rooms listed, fullest first.
    fn public_rooms() -> crate::ui::SocialView {
        let row = |title: &str| crate::ui::PublicRow {
            title: title.into(),
            build: "0.9.58".into(),
        };
        crate::ui::SocialView {
            public: crate::ui::PublicView {
                rooms: vec![
                    row("The Coop · 6/8 · Speed kills"),
                    row("The Coop · 3/16 · Speed kills"),
                    row("Thornwatch · 1/16 · Team Frag"),
                ],
                relays: Some((4, 6)),
                ..Default::default()
            },
            ..social_open()
        }
    }

    /// [`social`] once the presence looks have answered: Sam's Keep open,
    /// Lee's not hosting, Kit's answer old, and Dee's room on this network.
    pub(in crate::ui) fn social_open() -> crate::ui::SocialView {
        let keep = |index: usize, name: &str, status: &str, open: bool, joinable: bool| KeepRow {
            index,
            name: name.into(),
            when: "last in 3 days ago".into(),
            status: status.into(),
            open,
            joinable,
        };
        let mut s = social();
        s.keeps = vec![
            KeepRow {
                when: "last in yesterday".into(),
                ..keep(2, "Sam Jones's Keep", "Open now · 2/4 riders", true, true)
            },
            keep(0, "Lee's Keep", "Not hosting", false, false),
            keep(1, "Kit's Keep", "Not hosting (a while ago)", false, true),
        ];
        s.friends[0].hosting = Some(crate::ui::RoomJoin::Keep(2));
        s.rooms = vec![
            crate::ui::RoomRow {
                name: "Sam Jones's Keep".into(),
                detail: "Open now · 2/4 riders".into(),
                join: crate::ui::RoomJoin::Keep(2),
            },
            crate::ui::RoomRow {
                name: "Dee's room".into(),
                detail: "Open on this network · 1/4 riders".into(),
                join: crate::ui::RoomJoin::Lan("192.168.1.20:4000".parse().unwrap()),
            },
        ];
        s
    }

    /// My Keeps says which Keeps are open, offers Join only for those (Try
    /// for an old answer), and its rows act on the Keep as saved.
    #[test]
    fn my_keeps_marks_open_keeps_and_joins_only_those() {
        let a = AccountView {
            social: social_open(),
            ..view()
        };
        let t = texts(&mut shot(Page::Keeps, a.clone()));
        for want in ["Open now · 2/4 riders", "Not hosting · last in 3 days ago"] {
            assert!(t.iter().any(|l| l == want), "{want} missing from {t:?}");
        }
        let b = controls(&mut shot(Page::Keeps, a.clone()));
        for want in ["Join Sam Jones's Keep", "Join Lee's Keep", "Try Kit's Keep"] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        let on = enabled_buttons(&mut shot(Page::Keeps, a.clone()));
        assert!(
            !on.iter().any(|l| l == "Join Lee's Keep"),
            "a Keep not hosting can't be joined: {on:?}"
        );
        assert!(on.iter().any(|l| l == "Join Sam Jones's Keep"));
        // Not looked for yet: Try.
        let t = buttons(&mut shot(
            Page::Keeps,
            AccountView {
                social: social(),
                ..view()
            },
        ));
        assert!(t.iter().any(|l| l == "Try Sam Jones's Keep"), "{t:?}");
    }

    /// Friends says who is hosting now, with a Join; Join a match lists
    /// friends' open rooms.
    #[test]
    fn friends_hosting_now_and_friends_rooms_on_join() {
        let a = AccountView {
            social: social_open(),
            ..view()
        };
        let t = texts(&mut shot(Page::Friends, a.clone()));
        assert!(t.iter().any(|l| l == "Hosting now"), "{t:?}");
        let b = buttons(&mut shot(Page::Friends, a.clone()));
        assert!(b.iter().any(|l| l == "Join Sam Jones"), "{b:?}");
        assert!(!b.iter().any(|l| l == "Join Dee"), "{b:?}");
        let t = texts(&mut shot(Page::Join, a.clone()));
        for want in [
            "Sam Jones's Keep",
            "Dee's room",
            "Open on this network · 1/4 riders",
        ] {
            assert!(t.iter().any(|l| l == want), "{want} missing from {t:?}");
        }
        let b = buttons(&mut shot(Page::Join, a));
        for want in ["Join Sam Jones's Keep", "Join Dee's room", "My Keeps"] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        // Nothing open: nothing to join there.
        let b = buttons(&mut shot(
            Page::Join,
            AccountView {
                social: social(),
                ..view()
            },
        ));
        assert!(!b.iter().any(|l| l.starts_with("Join Sam")), "{b:?}");
    }

    #[test]
    fn the_lobby_invites_friends_with_a_tap_and_offers_a_guest_pass() {
        let lobby = lobby();
        let mut s = shot(
            Page::Waiting,
            AccountView {
                picker: true,
                social: social(),
                ..view()
            },
        );
        s.lobby = Some((&lobby, "KMTRWX"));
        let b = buttons(&mut s);
        for want in ["Invite Sam Jones", "Invite Dee", "Roster", "Guest pass"] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        // Closed, the lobby offers it (signed in, internet room), and Add
        // friend for a rider met who isn't one yet.
        let mut s = shot(
            Page::Waiting,
            AccountView {
                social: social(),
                ..view()
            },
        );
        s.lobby = Some((&lobby, "KMTRWX"));
        let b = buttons(&mut s);
        assert!(b.iter().any(|l| l == "Invite"), "{b:?}");
        assert_eq!(b.iter().filter(|l| *l == "Add friend").count(), 1, "{b:?}");
        // Signed out: no friends, but a guest pass still works.
        let mut s = shot(Page::Waiting, AccountView::default());
        s.lobby = Some((&lobby, "KMTRWX"));
        let b = buttons(&mut s);
        assert!(
            !b.iter().any(|l| l == "Invite" || l == "Add friend"),
            "{b:?}"
        );
        assert!(b.iter().any(|l| l == "Copy a guest pass"), "{b:?}");
    }

    #[test]
    fn the_results_offer_add_friend_for_riders_met() {
        let a = AccountView {
            social: social(),
            ..view()
        };
        let b = buttons(&mut shot(Page::Results, a));
        assert_eq!(b.iter().filter(|l| *l == "Add friend").count(), 1, "{b:?}");
        assert_eq!(
            b.iter().filter(|l| *l == "Add back").count(),
            1,
            "a rider who added you is added back: {b:?}"
        );
        // Signed out, the card is not shown.
        let a = AccountView {
            social: social(),
            ..Default::default()
        };
        let b = buttons(&mut shot(Page::Results, a));
        assert!(!b.iter().any(|l| l == "Add friend"), "{b:?}");
    }

    /// The accessible nodes a page draws at a screen size, with their bounds.
    fn nodes(shot: &mut MenuCapture<'_>, w: f32, h: f32) -> Vec<(Role, String, Rect)> {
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
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
        paint_page(&ctx, screen, shot, &blank);
        let out = paint_page(&ctx, screen, shot, &blank);
        out.platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, n)| !matches!(n.role(), Role::Window | Role::GenericContainer))
            .filter_map(|(_, n)| {
                let b = n.bounds()?;
                let label = n.label().unwrap_or_default().to_owned();
                Some((
                    n.role(),
                    label,
                    Rect::from_min_max(
                        Pos2::new(b.x0 as f32, b.y0 as f32),
                        Pos2::new(b.x1 as f32, b.y1 as f32),
                    ),
                ))
            })
            .collect()
    }

    /// Results after a four-rider room with one, two or three signed-in
    /// riders met, with and without a replay, as host and as guest: at every
    /// supported size each button and accessible node is on screen, none
    /// overlaps another, and every rider met can be added (on the card, or
    /// through the collapsed card's button).
    #[test]
    fn the_results_met_card_fits_every_screen() -> Result<(), Box<dyn std::error::Error>> {
        let rules = peck_session::Rules {
            bots: 3,
            seats: 4,
            ..Default::default()
        };
        let (game, scores, log) = crate::ui::finished_match(rules, 7)?;
        let frame = game.snapshot(1001).ok_or("rider")?;
        let met = [
            MetRow {
                name: "Sam Jones".into(),
                friend: true,
                added_you: true,
            },
            MetRow {
                name: "Lee".into(),
                friend: false,
                added_you: false,
            },
            MetRow {
                name: "Rae".into(),
                friend: false,
                added_you: true,
            },
        ];
        for (w, h) in [(1280., 720.), (1080., 648.), (660., 440.)] {
            for count in 1..=3 {
                for replay in [true, false] {
                    for role in [LanRole::Host, LanRole::Guest] {
                        let mut settings = Settings::default();
                        let (report, now) =
                            crate::ui::capture_award(&mut settings, &frame, &scores, &log, false);
                        let mut s = shot(
                            Page::Results,
                            AccountView {
                                social: crate::ui::SocialView {
                                    met: met[..count].to_vec(),
                                    ..social()
                                },
                                ..view()
                            },
                        );
                        s.frame = Some(&frame);
                        s.scores = &scores;
                        s.kills = log.records();
                        s.settings = settings;
                        s.award = Some(report);
                        s.now = now;
                        s.xp_seconds = 6.;
                        s.replay_available = replay;
                        s.lan_role = Some(role);
                        let case = format!("{w}x{h}, {count} met, replay {replay}, {role:?}");
                        let all = nodes(&mut s, w, h);
                        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h)).expand(0.5);
                        for (role, label, r) in &all {
                            assert!(
                                screen.contains_rect(*r),
                                "{case}: {role:?} {label:?} {r:?} off screen"
                            );
                        }
                        for (i, (ra, la, a)) in all.iter().enumerate() {
                            for (rb, lb, b) in &all[i + 1..] {
                                // A blank frame around its own controls (a
                                // notice row) holds them; it doesn't collide.
                                let holds = |l: &str, o: &Rect, i: &Rect| {
                                    l.is_empty() && o.expand(0.5).contains_rect(*i)
                                };
                                if holds(la, a, b) || holds(lb, b, a) {
                                    continue;
                                }
                                assert!(
                                    !a.shrink(0.5).intersects(b.shrink(0.5)),
                                    "{case}: {ra:?} {la:?} {a:?} overlaps {rb:?} {lb:?} {b:?}"
                                );
                            }
                        }
                        let labels: Vec<&str> = all.iter().map(|(_, l, _)| l.as_str()).collect();
                        let collapsed = labels.iter().any(|l| l.ends_with("you met"));
                        // Without the replay button there is room for all three rows,
                        // frag medals and all.
                        assert!(replay || !collapsed, "{case}: collapsed");
                        if !collapsed {
                            let adds = labels
                                .iter()
                                .filter(|l| **l == "Add friend" || **l == "Add back")
                                .count();
                            assert_eq!(adds, count - 1, "{case}: {labels:?}");
                            assert!(labels.contains(&"Played with"), "{case}: {labels:?}");
                        }
                        let replay_shown = labels.contains(&"Watch match replay");
                        assert_eq!(replay_shown, replay, "{case}");
                        println!("{case}: {}", if collapsed { "collapsed" } else { "full" });
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_friends_page_invites_passes_and_links() {
        let a = AccountView {
            social: social(),
            ..view()
        };
        let t = texts(&mut shot(Page::Friends, a.clone()));
        assert!(t.iter().any(|l| l == "Friends both ways"), "{t:?}");
        assert!(
            t.iter().any(|l| l == "Waiting for them to add you"),
            "{t:?}"
        );
        let b = buttons(&mut shot(Page::Friends, a));
        for want in [
            "Invite Sam Jones",
            "Pass Sam Jones",
            "Remove Sam Jones",
            "Make a friend link",
            "Open",
            "Add",
            "Decline",
            "Back",
        ] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        // Not hosting an internet room: no Invite.
        let mut social = social();
        social.room_code = None;
        let b = buttons(&mut shot(Page::Friends, AccountView { social, ..view() }));
        assert!(!b.iter().any(|l| l.starts_with("Invite")), "{b:?}");
        // Signed out: sign in first.
        let b = buttons(&mut shot(Page::Friends, AccountView::default()));
        assert!(b.iter().any(|l| l == "Sign in"), "{b:?}");
    }

    #[test]
    fn played_with_adds_friends_with_a_tap_and_is_reachable() {
        let a = AccountView {
            social: social(),
            ..view()
        };
        let b = buttons(&mut shot(Page::PlayedWith, a.clone()));
        for want in [
            "Add friend Lee",
            "Add back Kit",
            "Add back Rae",
            "Remove Lee",
            "Remove Sam Jones",
            "Clear the list",
            "Friends",
            "Back",
        ] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        assert!(
            !b.iter().any(|l| l == "Add friend Sam Jones"),
            "a friend shows Friend: {b:?}"
        );
        // Reached from Friends, the results and the lobby.
        for page in [Page::Friends, Page::Results] {
            let b = buttons(&mut shot(page, a.clone()));
            assert!(b.iter().any(|l| l == "Played with"), "{b:?}");
        }
        let lobby = lobby();
        let mut s = shot(Page::Waiting, a.clone());
        s.lobby = Some((&lobby, "KMTRWX"));
        assert!(buttons(&mut s).iter().any(|l| l == "Played with"));
        // Nobody signed in at the results: still one tap to the list.
        let mut quiet = social();
        quiet.met.clear();
        let b = buttons(&mut shot(
            Page::Results,
            AccountView {
                social: quiet,
                ..view()
            },
        ));
        assert!(b.iter().any(|l| l == "Played with"), "{b:?}");
        // Signed out: sign in first.
        let b = buttons(&mut shot(Page::PlayedWith, AccountView::default()));
        assert!(b.iter().any(|l| l == "Sign in"), "{b:?}");
    }

    #[test]
    fn my_keeps_rejoins_and_the_passes_page_cancels() {
        let a = AccountView {
            social: social(),
            ..view()
        };
        let b = buttons(&mut shot(Page::Keeps, a.clone()));
        for want in [
            "Try Sam Jones's Keep",
            "Forget Sam Jones's Keep",
            "Passes to my Keep",
            "Back",
        ] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        let b = buttons(&mut shot(Page::Passes, a));
        for want in [
            "New guest pass",
            "Copy Guest pass · used by Lee",
            "Cancel Guest pass · used by Lee",
            "Clear old passes",
        ] {
            assert!(b.iter().any(|l| l == want), "{want} missing from {b:?}");
        }
        assert!(
            !b.iter()
                .any(|l| l.contains("For Dee") && l.starts_with("Copy")),
            "a cancelled pass has no link"
        );
        // Signed out, My Keeps works the same: passes need no sign-in.
        let b = buttons(&mut shot(Page::Keeps, AccountView::default()));
        assert!(b.iter().any(|l| l == "Passes to my Keep"), "{b:?}");
    }

    /// Every labelled control a page offers (buttons, check boxes).
    fn controls(shot: &mut MenuCapture<'_>) -> Vec<String> {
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
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page(&ctx, screen, shot, &blank);
        let out = paint_page(&ctx, screen, shot, &blank);
        out.platform_output
            .accesskit_update
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, n)| matches!(n.role(), Role::Button | Role::CheckBox))
            .filter_map(|(_, n)| n.label().map(str::to_owned))
            .collect()
    }

    #[test]
    fn passes_work_in_a_lan_room_and_riders_can_get_one_back() {
        // The passes page: the return-pass switch, on by default.
        let mut on = social();
        on.give_back = true;
        let a = AccountView {
            social: on,
            ..view()
        };
        let c = controls(&mut shot(Page::Passes, a));
        assert!(c.iter().any(|l| l == "Give riders a pass back"), "{c:?}");
        // A LAN room's host can copy a guest pass and see the passes too;
        // friends are invited to internet rooms only.
        let lobby = lobby();
        let mut s = shot(
            Page::Waiting,
            AccountView {
                social: social(),
                ..view()
            },
        );
        s.lobby = Some((&lobby, ""));
        let b = buttons(&mut s);
        assert!(b.iter().any(|l| l == "Copy a guest pass"), "{b:?}");
        assert!(b.iter().any(|l| l == "Passes"), "{b:?}");
        assert!(!b.iter().any(|l| l == "Invite"), "{b:?}");
    }

    #[test]
    fn an_invite_on_home_can_be_joined_or_dismissed() {
        let a = AccountView {
            invites: vec![InviteRow {
                from: "Sam".into(),
                code: "KMTRWX".into(),
            }],
            ..view()
        };
        let b = buttons(&mut shot(Page::Home, a));
        assert!(
            b.iter().any(|l| l == "Join") && b.iter().any(|l| l == "Dismiss"),
            "{b:?}"
        );
    }

    /// Join a match lists public rooms with Join on each and Quick play;
    /// with none, Quick play offers to host one; signed out, to sign in.
    /// The lobby's "List publicly" shows only in a hosted internet room.
    #[test]
    fn join_lists_public_rooms_and_the_lobby_can_list() {
        let b = buttons(&mut shot(
            Page::Join,
            AccountView {
                social: public_rooms(),
                ..view()
            },
        ));
        for want in [
            "Quick play",
            "Join The Coop · 6/8 · Speed kills",
            "Join Thornwatch · 1/16 · Team Frag",
        ] {
            assert!(b.iter().any(|l| l == want), "{want}: {b:?}");
        }
        let none = AccountView {
            social: crate::ui::SocialView {
                public: crate::ui::PublicView {
                    relays: Some((3, 6)),
                    ..Default::default()
                },
                ..social_open()
            },
            ..view()
        };
        let b = buttons(&mut shot(Page::Join, none));
        assert!(b.iter().any(|l| l == "Host a public room"), "{b:?}");
        let signed_out = AccountView {
            social: crate::ui::SocialView {
                public: crate::ui::PublicView {
                    signed_out: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };
        let b = buttons(&mut shot(Page::Join, signed_out));
        assert!(b.iter().any(|l| l == "Sign in"), "{b:?}");
        let lobby = lobby();
        let mut s = shot(Page::Waiting, view());
        s.lobby = Some((&lobby, "KMTRWX"));
        assert!(!buttons(&mut s).iter().any(|l| l == "List publicly"));
        let mut s = shot(
            Page::Waiting,
            AccountView {
                social: crate::ui::SocialView {
                    public: crate::ui::PublicView {
                        listed: Some(peck_session::public_rooms::Listed::Off),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                ..view()
            },
        );
        s.lobby = Some((&lobby, "KMTRWX"));
        assert!(buttons(&mut s).iter().any(|l| l == "List publicly"));
    }

    /// The My Signet pages as the desktop draws them.
    /// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_account_pages -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_account_pages() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let lobby = lobby();
        let qr = "nostrconnect://0f3e2d1c0b0a09080706050403020100ffeeddccbbaa99887766554433221100?relay=wss%3A%2F%2Frelay.primal.net&secret=0000&name=Pecking+Order";
        let grant = "signet-grant://pair?app=0f3e&relay=wss%3A%2F%2Fnos.lol&t=1&c=abcd";
        let invite = || {
            vec![InviteRow {
                from: "Sam".into(),
                code: "KMTRWX".into(),
            }]
        };
        let pages: Vec<(&str, Page, AccountView)> = vec![
            ("account-signed-out", Page::Account, AccountView::default()),
            (
                "account-approve",
                Page::Account,
                AccountView {
                    stage: SignInStage::Approve,
                    app_link: Some("https://mysignet.app/?auth=1".into()),
                    ..Default::default()
                },
            ),
            (
                "account-qr",
                Page::Account,
                AccountView {
                    stage: SignInStage::Approve,
                    qr: Some(qr.into()),
                    ..Default::default()
                },
            ),
            (
                "account-approve-couch",
                Page::Account,
                AccountView {
                    stage: SignInStage::Approve,
                    app_link: Some("https://mysignet.app/?auth=1&challenge=7c2f6e1d9a8b4c3e2f1a0b9c8d7e6f5a&origin=https%3A%2F%2Fdecented.org&name=Pecking+Order&relay=wss%3A%2F%2Frelay.primal.net&callback=pecking-order%3A%2F%2Fsignin&online=1&app=pecking-order&runtime=8ee964a40639b78d14c16eb11db152b34742212f4198bd14cbccb765e15ebeeb".into()),
                    ..Default::default()
                },
            ),
            ("account-signed-in", Page::Account, view()),
            (
                "contacts-link",
                Page::Contacts,
                AccountView {
                    has_grant: false,
                    contacts: vec![],
                    ..view()
                },
            ),
            (
                "contacts-pairing",
                Page::Contacts,
                AccountView {
                    pair: PairStage::Waiting,
                    pair_links: Some(("https://mysignet.app/?pair=1".into(), grant.into())),
                    ..view()
                },
            ),
            (
                "contacts-code",
                Page::Contacts,
                AccountView {
                    pair: PairStage::Code("4821".into()),
                    ..view()
                },
            ),
            ("contacts-list", Page::Contacts, view()),
            (
                "home-invite",
                Page::Home,
                AccountView {
                    invites: invite(),
                    ..view()
                },
            ),
            (
                "lobby-roster",
                Page::Waiting,
                AccountView {
                    roster_names: BTreeMap::from([(2, "Sam Jones".into())]),
                    ..view()
                },
            ),
            (
                "lobby-picker",
                Page::Waiting,
                AccountView {
                    picker: true,
                    social: social(),
                    ..view()
                },
            ),
            ("settings", Page::Settings, view()),
            (
                "friends",
                Page::Friends,
                AccountView {
                    social: social(),
                    ..view()
                },
            ),
            (
                "friend-link-open",
                Page::FriendLink,
                AccountView {
                    social: crate::ui::SocialView {
                        link_opened: Some("Alex Rider".into()),
                        ..social()
                    },
                    ..view()
                },
            ),
            (
                "my-keeps",
                Page::Keeps,
                AccountView {
                    social: social(),
                    ..view()
                },
            ),
            (
                "my-keeps-open",
                Page::Keeps,
                AccountView {
                    social: social_open(),
                    ..view()
                },
            ),
            (
                "join-friends-rooms",
                Page::Join,
                AccountView {
                    social: social_open(),
                    ..view()
                },
            ),
            (
                "join-public-rooms",
                Page::Join,
                AccountView {
                    social: public_rooms(),
                    ..view()
                },
            ),
            (
                "lobby-listed",
                Page::Waiting,
                AccountView {
                    social: crate::ui::SocialView {
                        public: crate::ui::PublicView {
                            listed: Some(peck_session::public_rooms::Listed::Listed),
                            ..Default::default()
                        },
                        ..social()
                    },
                    ..view()
                },
            ),
            (
                "friends-hosting",
                Page::Friends,
                AccountView {
                    social: social_open(),
                    ..view()
                },
            ),
            (
                "keep-passes",
                Page::Passes,
                AccountView {
                    social: social(),
                    ..view()
                },
            ),
            (
                "lobby-met",
                Page::Waiting,
                AccountView {
                    roster_names: BTreeMap::from([(2, "Lee".into())]),
                    social: social(),
                    ..view()
                },
            ),
            (
                "results-met",
                Page::Results,
                AccountView {
                    social: social(),
                    ..view()
                },
            ),
        ];
        let mut shots: Vec<_> = pages
            .into_iter()
            .map(|(name, page, account)| {
                let mut s = shot(page, account);
                if page == Page::Waiting {
                    s.lobby = Some((&lobby, "KMTRWX"));
                }
                (dir.join(format!("{name}.png")), 1280u32, 720u32, s)
            })
            .collect();
        // Results after a four-rider room with three riders met, standings,
        // XP card and all: in full without a replay, collapsed with one.
        let rules = peck_session::Rules {
            bots: 3,
            seats: 4,
            ..Default::default()
        };
        let (game, scores, log) = crate::ui::finished_match(rules, 7)?;
        let frame = game.snapshot(1001).ok_or("rider")?;
        for (name, w, h, replay, role) in [
            ("results-met-4p", 1280, 720, false, LanRole::Host),
            ("results-met-4p-replay", 1280, 720, true, LanRole::Host),
            (
                "results-met-4p-guest-660x440",
                660,
                440,
                false,
                LanRole::Guest,
            ),
        ] {
            let mut settings = Settings::default();
            let (report, now) =
                crate::ui::capture_award(&mut settings, &frame, &scores, &log, false);
            let mut s = shot(
                Page::Results,
                AccountView {
                    social: social(),
                    ..view()
                },
            );
            s.frame = Some(&frame);
            s.scores = &scores;
            s.kills = log.records();
            s.settings = settings;
            s.award = Some(report);
            s.now = now;
            s.xp_seconds = 6.;
            s.replay_available = replay;
            s.lan_role = Some(role);
            shots.push((dir.join(format!("{name}.png")), w, h, s));
        }
        capture_menus(&mut shots)
    }
}
