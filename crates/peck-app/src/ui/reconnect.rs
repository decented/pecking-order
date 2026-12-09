//! Over the last frame while the link to a room is dialled again: a guest's
//! "Reconnecting… 37 s" with Leave, and a host's "Reconnecting to your
//! room…". The riding HUD is not drawn meanwhile, so nothing else's text is
//! under this card's.
use super::*;

/// A reconnect as the Play page shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reconnect {
    /// This window hosts the room (its own link to it dropped).
    pub hosting: bool,
    /// The host holds the seat meanwhile (an older host lets it go).
    pub held: bool,
    /// Whole seconds before the room lets the seat go.
    pub seconds: u64,
}

/// The card's two lines.
pub fn lines(r: Reconnect) -> (&'static str, String) {
    if r.hosting {
        (
            "RECONNECTING TO YOUR ROOM…",
            format!("Your room keeps running · {} s", r.seconds),
        )
    } else if r.held {
        (
            "RECONNECTING…",
            format!("Your seat is held · {} s", r.seconds),
        )
    } else {
        (
            "RECONNECTING…",
            format!("Trying the room again · {} s", r.seconds),
        )
    }
}

const W: f32 = 430.;
const H: f32 = 140.;

/// Draw the card in the middle of the screen; Leave (Close room, for a
/// host) is its one button.
pub(super) fn overlay(p: &mut Panel<'_>, screen: Rect, r: Reconnect) -> Option<Choice> {
    let x = (screen.width() / p.scale - W) * 0.5;
    let y = (screen.height() / p.scale - H) * 0.5;
    let rect = p.rect(x, y, W, H);
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 232));
    p.ui.painter().line_segment(
        [p.xy(x, y), p.xy(x + W, y)],
        Stroke::new(p.scale * 3., ORANGE),
    );
    let (title, line) = lines(r);
    p.text_in((x + 18., y + 14., W - 36.), 26., title, PAPER, true);
    p.text_in((x + 18., y + 52., W - 36.), 16., &line, MINT, false);
    p.announce(
        p.rect(x + 18., y + 14., W - 36., 20.),
        egui::Id::new("reconnect card"),
        // Said once, not every second of the countdown.
        if r.hosting {
            "Reconnecting to your room. It keeps running meanwhile."
        } else {
            "Reconnecting to the room. Your seat is held meanwhile."
        },
    );
    p.ui.ctx()
        .request_repaint_after(std::time::Duration::from_millis(250));
    let label = if r.hosting { "Close room" } else { "Leave" };
    p.button(x + 18., y + H - 55., 180., label, false)
        .then_some(if r.hosting {
            Choice::Home
        } else {
            Choice::StopReconnecting
        })
}

#[cfg(test)]
thread_local! {
    /// A test's reconnect card, for the capture pages.
    pub(crate) static TEST_RECONNECT: std::cell::Cell<Option<Reconnect>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::account::tests::shot;

    fn texts(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
        match shape {
            egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => out.push((
                t.galley.text().to_owned(),
                t.galley.mesh_bounds.translate(t.pos.to_vec2()),
            )),
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, out)),
            _ => {}
        }
    }

    /// Over a live match, at every window size the audits use, with and
    /// without the large HUD and at every menu text size: the card's text
    /// sits inside the card, clear of every other text, and the HUD is not
    /// drawn under it.
    #[test]
    fn the_reconnect_card_overlaps_no_text() {
        let (live, scores, ..) = super::super::menu_audit::matches();
        for hosting in [false, true] {
            TEST_RECONNECT.with(|r| {
                r.set(Some(Reconnect {
                    hosting,
                    held: true,
                    seconds: 45,
                }))
            });
            for large in [false, true] {
                for text in TextSize::ALL {
                    for (w, h) in [(1280., 720.), (1080., 648.), (800., 600.), (1920., 1080.)] {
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
                        let blank = ctx.load_texture(
                            "blank",
                            egui::ColorImage::new([1, 1], vec![INK]),
                            Default::default(),
                        );
                        let mut page = shot(Page::Play, AccountView::default());
                        page.frame = Some(live);
                        page.scores = scores;
                        page.lan_role = Some(if hosting {
                            LanRole::Host
                        } else {
                            LanRole::Guest
                        });
                        page.settings.accessibility.large_hud = large;
                        page.settings.accessibility.text_size = text;
                        let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
                        paint_page(&ctx, screen, &mut page, &blank);
                        let out = paint_page(&ctx, screen, &mut page, &blank);
                        let mut found = Vec::new();
                        for clipped in &out.shapes {
                            texts(&clipped.shape, &mut found);
                        }
                        let (title, line) = lines(Reconnect {
                            hosting,
                            held: true,
                            seconds: 45,
                        });
                        let at = format!("{w}x{h}, large HUD {large}, {text:?}, hosting {hosting}");
                        for want in [
                            title,
                            line.as_str(),
                            if hosting { "Close room" } else { "Leave" },
                        ] {
                            assert!(
                                found.iter().any(|(t, _)| t == want),
                                "{want} missing at {at}: {found:?}"
                            );
                        }
                        assert!(
                            !found.iter().any(|(t, _)| t.contains("join again")),
                            "{at}: {found:?}"
                        );
                        for (i, (a, ra)) in found.iter().enumerate() {
                            assert!(screen.contains_rect(*ra), "{a} off screen at {at}");
                            for (b, rb) in &found[i + 1..] {
                                assert!(
                                    !ra.shrink(0.5).intersects(rb.shrink(0.5)),
                                    "{a:?} runs into {b:?} at {at}"
                                );
                            }
                        }
                    }
                }
            }
        }
        TEST_RECONNECT.with(|r| r.set(None));
    }

    #[test]
    fn a_host_is_never_told_to_join_again() {
        for hosting in [false, true] {
            for held in [false, true] {
                let (title, line) = lines(Reconnect {
                    hosting,
                    held,
                    seconds: 45,
                });
                assert!(!title.to_lowercase().contains("join"), "{title}");
                assert!(!line.to_lowercase().contains("join"), "{line}");
                assert!(line.ends_with("45 s"), "{line}");
            }
        }
        let host = Reconnect {
            hosting: true,
            held: true,
            seconds: 3,
        };
        assert!(lines(host).0.contains("YOUR ROOM"));
        // An older host lets the seat go: no promise of it.
        let old = Reconnect {
            hosting: false,
            held: false,
            seconds: 3,
        };
        assert!(!lines(old).1.contains("held"));
    }
}
