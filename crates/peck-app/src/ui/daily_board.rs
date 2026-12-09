//! The Daily gorge card's friends board: today's times of the friends who
//! share theirs, yours among them, and "Ride against" a friend's ghost.
//! The board is off until a signed-in rider turns it on here; the rules and
//! the relay event live in `daily_board`.
use super::*;

/// A run's length as "1:25.3".
pub fn run_time(ticks: u32) -> String {
    let tenths = ticks * 10 / peck_session::HZ;
    format!("{}:{:02}.{}", tenths / 600, tenths / 10 % 60, tenths % 10)
}

/// The board in `[x, y, w, h]` of the Daily gorge card.
pub(super) fn daily_board_card(p: &mut Panel<'_>, bounds: [f32; 4], m: &Menu) -> Option<Choice> {
    let [x, y, w, h] = bounds;
    let carbon = Color32::from_rgb(35, 44, 40);
    let green = Color32::from_rgb(49, 95, 86);
    let red = Color32::from_rgb(164, 56, 34);
    let soft = Color32::from_rgb(110, 104, 84);
    let board = &m.account.daily;
    let mut selected = None;
    p.text(x, y, 14., "FRIENDS TODAY", green, true);
    let toggle_w = 150.;
    if board.available {
        let label = if board.on {
            "Stop sharing"
        } else {
            "Share with friends"
        };
        let id = egui::Id::new("daily board toggle");
        if p.small_button(id, x + w - toggle_w, y - 6., toggle_w, label, !board.on)
            .clicked()
        {
            selected = Some(Choice::DailyBoard(!board.on));
        }
    }
    let wrap = |p: &Panel<'_>, y: f32, text: &str, colour: Color32| {
        let galley = p.ui.painter().layout(
            text.to_owned(),
            FontId::proportional(14. * p.scale),
            colour,
            (w - toggle_w - 12.) * p.scale,
        );
        p.ui.painter().galley(p.xy(x, y), galley, colour);
    };
    let top = y + 24.;
    if !board.available {
        wrap(
            p,
            top,
            "Sign in with My Signet to compare today's run with your friends and race their ghosts.",
            carbon,
        );
        return selected;
    }
    if !board.on {
        wrap(
            p,
            top,
            "Off. Share your best run today (its time and ghost) with friends and see theirs. \
             Only friends and My Signet contacts you've ridden with see it, and Stop sharing \
             takes it back.",
            carbon,
        );
        return selected;
    }
    // Two columns of rows when one won't hold them.
    // Rows grow with the menu text size so a name never spills out.
    let row_h = 27. + 15. * (super::fonts::factor() - 1.);
    let per_column = (((h - 24.) / row_h).floor() as usize).max(1);
    let columns = if board.rows.len() > per_column { 2 } else { 1 };
    let col_w = (w - 12. * (columns - 1) as f32) / columns as f32;
    if board.rows.is_empty() {
        let text = if board.looking {
            "Looking for your friends' times…"
        } else {
            "No times yet today. Ride it, and your friends' times show here when they share theirs."
        };
        wrap(p, top, text, soft);
    }
    for (i, row) in board.rows.iter().enumerate() {
        let (c, r) = (i / per_column, i % per_column);
        if c >= columns {
            break;
        }
        let rx = x + c as f32 * (col_w + 12.);
        let ry = top + r as f32 * row_h;
        let rect = p.rect(rx - 4., ry - 2., col_w + 4., row_h - 3.);
        // A friend's row with a ghost is the "Ride against" button.
        let lit = if row.ghost {
            let id = egui::Id::new(("ride against", i));
            let response = p.ui.interact(rect, id, egui::Sense::click());
            accessible_button(&response, &format!("Ride against {}", row.name));
            note_hover(&response);
            if response.clicked() {
                selected = Some(Choice::RideDailyAgainst(i as u8));
            }
            lit(&response)
        } else {
            false
        };
        if row.you || lit {
            let fill = if lit {
                Color32::WHITE
            } else {
                Color32::from_rgb(232, 220, 190)
            };
            p.ui.painter().rect_filled(rect, 2., fill);
        }
        let ink = if row.you { red } else { carbon };
        // Every piece of the row stands in its middle by its glyph box.
        let mid = ry - 2. + (row_h - 3.) * 0.5;
        let band = Some(row_h - 3.);
        p.text_level(
            (rx, mid, None, band),
            15.,
            &format!("{}", i + 1),
            soft,
            true,
        );
        // The times line up whether a row offers a ride or not.
        let ride_w = 64.;
        let result_w = 104.;
        let name_w = col_w - 22. - result_w - ride_w - 8.;
        p.fit_text_level(rx + 22., mid, 15., (&row.name, ""), ink, row.you, name_w);
        let result = p.ui.painter().layout_no_wrap(
            format!("{}  ·  {}", row.score, run_time(row.ticks)),
            FontId::proportional(15. * p.scale),
            ink,
        );
        let font = FontId::proportional(15. * p.scale);
        let right = p.xy(rx + col_w - ride_w - 6., mid);
        let at = pos2(
            right.x - result.size().x,
            right.y - super::widgets::glyph_box(p.ui.painter(), &font).center(),
        );
        p.ui.painter().galley(at, result, ink);
        if row.ghost {
            p.text_level(
                (rx + col_w - ride_w + 2., mid, None, band),
                15.,
                "Ride  >",
                green,
                true,
            );
        }
    }
    if let Some(note) = &board.note {
        p.text(x, y + h - 16., 13., note, soft, false);
    }
    selected
}

#[cfg(test)]
pub(in crate::ui) mod tests {
    use super::*;
    use crate::daily_board::{Row, View};

    /// A board as a signed-in rider sees it: on, with friends and you.
    pub(in crate::ui) fn board_on() -> View {
        let row = |name: &str, score: i32, secs: u32, you: bool, ghost: bool| Row {
            name: name.into(),
            score,
            ticks: secs * peck_session::HZ,
            you,
            ghost,
        };
        View {
            available: true,
            on: true,
            rows: vec![
                row("Sam Jones", 2140, 92, false, true),
                row("Priya", 1985, 97, false, true),
                row("You", 1870, 99, true, false),
                row("Kim Okafor-Lindqvist", 1640, 104, false, false),
                row("Dev", 1210, 118, false, true),
                row("Alex", 990, 131, false, true),
            ],
            looking: false,
            note: None,
        }
    }

    /// The Courses page on the Daily gorge, with this board.
    pub(in crate::ui) fn daily_shot(daily: View) -> MenuCapture<'static> {
        let mut shot = crate::ui::account::tests::shot(
            Page::Courses,
            AccountView {
                daily,
                ..crate::ui::account::tests::view()
            },
        );
        shot.settings.course_pick = 2;
        shot
    }

    /// The Daily gorge card with the board on, off and signed out.
    /// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_daily_friends -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_daily_friends() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let off = View {
            available: true,
            ..View::default()
        };
        let mut shots = vec![
            (
                dir.join("daily-friends.png"),
                1280,
                720,
                daily_shot(board_on()),
            ),
            (
                dir.join("daily-friends-1080x648.png"),
                1080,
                648,
                daily_shot(board_on()),
            ),
            (
                dir.join("daily-friends-660x440.png"),
                660,
                440,
                daily_shot(board_on()),
            ),
            (
                dir.join("daily-friends-off.png"),
                1280,
                720,
                daily_shot(off),
            ),
            (
                dir.join("daily-friends-signed-out.png"),
                1280,
                720,
                daily_shot(View::default()),
            ),
        ];
        capture_menus(&mut shots)
    }

    #[test]
    fn ride_against_offers_each_friend_with_a_ghost_and_the_toggle_says_what_it_does() {
        let mut shot = daily_shot(board_on());
        let buttons = crate::ui::account::tests::buttons(&mut shot);
        for name in [
            "Ride against Sam Jones",
            "Ride against Priya",
            "Ride against Dev",
            "Ride against Alex",
            "Stop sharing",
        ] {
            assert!(buttons.iter().any(|b| b == name), "{name} in {buttons:?}");
        }
        assert!(
            !buttons.iter().any(|b| b.contains("Kim")),
            "no ghost, no ride"
        );
        let off = View {
            available: true,
            ..View::default()
        };
        let buttons = crate::ui::account::tests::buttons(&mut daily_shot(off));
        assert!(buttons.iter().any(|b| b == "Share with friends"));
        let buttons = crate::ui::account::tests::buttons(&mut daily_shot(View::default()));
        assert!(
            !buttons.iter().any(|b| b.contains("Share")),
            "signed out: nothing to turn on"
        );
    }

    #[test]
    fn run_times_read_as_minutes_seconds_and_tenths() {
        assert_eq!(run_time(0), "0:00.0");
        assert_eq!(run_time(60 * 85 + 18), "1:25.3");
        assert_eq!(run_time(60 * 600), "10:00.0");
    }
}
