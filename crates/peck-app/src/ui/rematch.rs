//! Results' Rematch dials: the next match's bot count and arena, set right
//! under the Rematch button for a hosted room or a skirmish, prefilled with
//! the match just played.

use super::*;
use peck_session::ArenaId;

/// Whose next match the dials set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RematchDials {
    /// A hosted room: its bot fill beside the guests.
    Room,
    /// A skirmish against bots on this machine.
    Skirmish,
}

impl RematchDials {
    /// The bot counts this match can take, as its setup page offers them.
    pub fn bots(self) -> std::ops::RangeInclusive<u8> {
        match self {
            Self::Room => 0..=14,
            Self::Skirmish => 1..=15,
        }
    }
    /// One more bot (`up`) or one fewer, held within [`Self::bots`].
    pub fn step_bots(self, bots: u8, up: bool) -> u8 {
        let range = self.bots();
        let next = if up {
            bots.saturating_add(1)
        } else {
            bots.saturating_sub(1)
        };
        next.clamp(*range.start(), *range.end())
    }
    /// The settings field the bot dial sets.
    fn bots_of(self, settings: &mut Settings) -> &mut u8 {
        match self {
            Self::Room => &mut settings.lan_bots,
            Self::Skirmish => &mut settings.bots,
        }
    }
}

/// The arena after `map` in [`ArenaId::ALL`] (`forward`), or before it,
/// round the ends. An arena no longer listed steps onto the list.
pub fn step_arena(map: ArenaId, forward: bool) -> ArenaId {
    let all = ArenaId::ALL;
    let Some(at) = all.iter().position(|&a| a == map) else {
        return if forward { all[0] } else { all[all.len() - 1] };
    };
    let next = if forward {
        (at + 1) % all.len()
    } else {
        (at + all.len() - 1) % all.len()
    };
    all[next]
}

/// How tall the dials' row is, with the gap under it, in panel units.
pub(super) const ROW: f32 = 40.;

/// The dials' row at (`x`, `y`), `w` wide: "− 3 bots +" and "‹ Clover ›".
/// Each step is a button of its own, so the keyboard and a pad reach them
/// as they reach any other.
pub(super) fn dials(
    p: &mut Panel<'_>,
    (x, y, w): (f32, f32, f32),
    kind: RematchDials,
    settings: &mut Settings,
) {
    const STEP: f32 = 30.;
    let half = (w - 10.) / 2.;
    let bots = *kind.bots_of(settings);
    let range = kind.bots();
    let bots_text = match bots {
        0 => "No bots".to_owned(),
        1 => "1 bot".to_owned(),
        n => format!("{n} bots"),
    };
    let mid = y + STEP / 2.;
    let value = |p: &Panel<'_>, left: f32, text: &str| {
        let room = half - 2. * STEP - 12.;
        p.text_mid_in((left + STEP + 6., mid, Some(room)), 15., text, PAPER, false);
    };
    if step(
        p,
        [x, y, STEP, STEP],
        "rematch fewer bots",
        "−",
        &format!("Fewer bots: {bots_text} now"),
    ) && bots > *range.start()
    {
        *kind.bots_of(settings) = kind.step_bots(bots, false);
    }
    value(p, x, &bots_text);
    if step(
        p,
        [x + half - STEP, y, STEP, STEP],
        "rematch more bots",
        "+",
        &format!("More bots: {bots_text} now"),
    ) && bots < *range.end()
    {
        *kind.bots_of(settings) = kind.step_bots(bots, true);
    }
    let right = x + w - half;
    let arena = arena::short_name(settings.map);
    if step(
        p,
        [right, y, STEP, STEP],
        "rematch arena back",
        "‹",
        &format!("Previous arena: {} now", settings.map.title()),
    ) {
        settings.map = step_arena(settings.map, false);
    }
    value(p, right, arena);
    if step(
        p,
        [right + half - STEP, y, STEP, STEP],
        "rematch arena on",
        "›",
        &format!("Next arena: {} now", settings.map.title()),
    ) {
        settings.map = step_arena(settings.map, true);
    }
}

/// One step button of a dial, named for a screen reader by `spoken`.
fn step(p: &mut Panel<'_>, bounds: [f32; 4], id: &str, label: &str, spoken: &str) -> bool {
    let response = chip_response(p, bounds, egui::Id::new(id), label, false);
    accessible_button(&response, spoken);
    response.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bot_dial_stays_within_each_setup_pages_range() {
        for kind in [RematchDials::Room, RematchDials::Skirmish] {
            let range = kind.bots();
            let (low, high) = (*range.start(), *range.end());
            assert_eq!(kind.step_bots(low, false), low);
            assert_eq!(kind.step_bots(high, true), high);
            assert_eq!(kind.step_bots(low, true), low + 1);
            assert_eq!(kind.step_bots(high, false), high - 1);
            // Out-of-range counts (an old profile) come back inside.
            assert_eq!(kind.step_bots(u8::MAX, true), high);
            assert_eq!(kind.step_bots(0, false), low);
            let mut bots = low;
            for _ in 0..40 {
                bots = kind.step_bots(bots, true);
                assert!(range.contains(&bots));
            }
            assert_eq!(bots, high);
        }
        assert_eq!(RematchDials::Room.bots(), 0..=14);
        assert_eq!(RematchDials::Skirmish.bots(), 1..=15);
    }

    /// The arrows (a pad's d-pad too) reach each step of the dials from
    /// Rematch, and Enter (a pad's A) turns the one focused.
    #[test]
    fn the_keys_reach_every_dial_step_and_enter_turns_it() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        let blank = ctx.load_texture(
            "blank",
            egui::ColorImage::new([1, 1], vec![INK]),
            Default::default(),
        );
        let mut shot = crate::ui::account::tests::shot(Page::Results, AccountView::default());
        shot.rematch = Some(RematchDials::Skirmish);
        shot.settings.bots = 3;
        shot.settings.map = ArenaId::ALL[0];
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let frame = |shot: &mut MenuCapture<'_>, key: Option<egui::Key>| {
            let mut events: Vec<_> = key
                .into_iter()
                .map(|key| egui::Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect();
            arrow_focus(&ctx, &mut events);
            paint_page_with(&ctx, screen, shot, &blank, events);
            ctx.memory(|m| m.focused())
        };
        frame(&mut shot, None);
        frame(&mut shot, None);
        let steps = [
            "rematch fewer bots",
            "rematch more bots",
            "rematch arena back",
            "rematch arena on",
        ]
        .map(egui::Id::new);
        let mut seen = Vec::new();
        // Down from Rematch lands on the dials' row; Right walks along it.
        for key in [egui::Key::ArrowDown]
            .into_iter()
            .chain([egui::Key::ArrowRight; 3])
            .chain([egui::Key::ArrowLeft; 2])
        {
            if let Some(id) = frame(&mut shot, Some(key)) {
                seen.push(id);
            }
        }
        for step in steps {
            assert!(seen.contains(&step), "the keys never reached {step:?}");
        }
        // Back to "more bots" and press it.
        for _ in 0..10 {
            if frame(&mut shot, None) == Some(steps[1]) {
                break;
            }
            let Some(at) = ctx.memory(|m| m.focused()) else {
                panic!("focus lost");
            };
            let key = if steps[..1].contains(&at) {
                egui::Key::ArrowRight
            } else {
                egui::Key::ArrowLeft
            };
            frame(&mut shot, Some(key));
        }
        frame(&mut shot, Some(egui::Key::Enter));
        assert_eq!(shot.settings.bots, 4);
    }

    #[test]
    fn the_arena_dial_cycles_through_the_listed_arenas() {
        let all = ArenaId::ALL;
        let mut map = all[0];
        for i in 1..=all.len() {
            map = step_arena(map, true);
            assert_eq!(map, all[i % all.len()]);
        }
        assert_eq!(step_arena(all[0], false), all[all.len() - 1]);
        for &arena in &all {
            assert_eq!(step_arena(step_arena(arena, true), false), arena);
        }
        // An arena kept only for old recordings steps onto the list.
        assert!(all.contains(&step_arena(ArenaId::Coop, true)));
        assert!(all.contains(&step_arena(ArenaId::RedGorge, false)));
    }
}
