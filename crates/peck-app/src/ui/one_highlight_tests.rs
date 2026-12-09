//! One highlight in the menus: the pointer moving onto a control focuses
//! it, so the control that shows lit is the one Enter fires, and a mouse
//! resting still never takes focus back from the arrows or the pad.
use super::*;
use crate::ui::account::tests::shot;

struct Home {
    ctx: egui::Context,
    blank: egui::TextureHandle,
    shot: MenuCapture<'static>,
}

impl Home {
    fn new() -> Self {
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
        Self {
            ctx,
            blank,
            shot: shot(Page::Home, AccountView::default()),
        }
    }

    /// One frame with `events`, through the desktop's arrow handling.
    /// Returns the choice made and the controls painted lit.
    fn frame(&mut self, mut events: Vec<egui::Event>) -> (Option<Choice>, Vec<egui::Id>) {
        arrow_focus(&self.ctx, &mut events);
        LIT.with(|l| l.borrow_mut().clear());
        TEST_CHOICE.with(|c| c.set(None));
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page_with(&self.ctx, screen, &mut self.shot, &self.blank, events);
        (
            TEST_CHOICE.with(std::cell::Cell::get),
            LIT.with(|l| l.borrow().clone()),
        )
    }

    /// Where a control drew last frame.
    fn centre(&self, label: &str) -> Pos2 {
        self.ctx
            .viewport(|v| {
                v.prev_pass
                    .widgets
                    .get(egui::Id::new(label))
                    .map(|w| w.rect)
            })
            .unwrap_or_else(|| panic!("{label} is on Home"))
            .center()
    }

    fn focused(&self) -> Option<egui::Id> {
        self.ctx.memory(|m| m.focused())
    }
}

fn press(key: egui::Key) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    }
}

#[test]
fn enter_fires_the_button_under_the_pointer_and_only_it_is_lit() {
    let mut home = Home::new();
    home.frame(vec![]);
    home.frame(vec![]);
    let garage = home.centre("Rider garage");
    // The pointer comes in from the art and stops on Rider garage.
    home.frame(vec![egui::Event::PointerMoved(pos2(900., 400.))]);
    let (_, lit) = home.frame(vec![egui::Event::PointerMoved(garage)]);
    assert_eq!(lit, vec![egui::Id::new("Rider garage")]);
    assert_eq!(home.focused(), Some(egui::Id::new("Rider garage")));
    // Still resting there, the page draws one lit button.
    let (_, lit) = home.frame(vec![]);
    assert_eq!(lit, vec![egui::Id::new("Rider garage")]);
    let (choice, lit) = home.frame(vec![press(egui::Key::Enter)]);
    assert!(
        matches!(choice, Some(Choice::Garage)),
        "Enter fired another button"
    );
    assert_eq!(lit.len(), 1, "{lit:?}");
}

#[test]
fn arrows_move_focus_away_from_a_pointer_resting_still() {
    let mut home = Home::new();
    home.frame(vec![]);
    home.frame(vec![]);
    let garage = home.centre("Rider garage");
    home.frame(vec![egui::Event::PointerMoved(pos2(900., 400.))]);
    home.frame(vec![egui::Event::PointerMoved(garage)]);
    assert_eq!(home.focused(), Some(egui::Id::new("Rider garage")));
    // Down with the mouse still: focus leaves the hovered button, and the
    // pointer over it doesn't take focus back or light it.
    let (_, lit) = home.frame(vec![press(egui::Key::ArrowDown)]);
    let moved = home.focused().expect("focus moved on");
    assert_ne!(moved, egui::Id::new("Rider garage"));
    assert!(lit.len() <= 1, "{lit:?}");
    for _ in 0..3 {
        let (_, lit) = home.frame(vec![]);
        assert_eq!(home.focused(), Some(moved));
        assert_eq!(lit, vec![moved]);
    }
    // Enter fires what the keys chose, not what the pointer rests on.
    let (choice, _) = home.frame(vec![press(egui::Key::Enter)]);
    assert!(choice.is_some_and(|c| !matches!(c, Choice::Garage)));
}

#[test]
fn a_parked_pointer_leaves_the_first_down_to_the_primary_button() {
    let mut home = Home::new();
    home.frame(vec![]);
    home.frame(vec![]);
    let garage = home.centre("Rider garage");
    // The mouse was already resting on Rider garage when Home opened: it
    // never moved, so it lights nothing and focuses nothing.
    let parked = vec![egui::Event::PointerMoved(garage)];
    let (_, lit) = home.frame(parked);
    assert!(lit.is_empty(), "{lit:?}");
    assert_eq!(home.focused(), None);
    // The pad's first Down starts from the primary button, as before.
    let (_, lit) = home.frame(vec![press(egui::Key::ArrowDown)]);
    let first = home.focused().expect("the first Down focuses");
    assert_ne!(first, egui::Id::new("Rider garage"));
    assert_eq!(lit.len(), 1, "{lit:?}");
    // With nothing focused Enter still takes the primary Ride.
    let mut fresh = Home::new();
    fresh.frame(vec![]);
    fresh.frame(vec![]);
    let (choice, _) = fresh.frame(vec![press(egui::Key::Enter)]);
    assert!(matches!(choice, Some(Choice::Ride)));
}
