//! Round 20: the window's side of a link that drops mid-match.

use super::*;
use fray_netlab::shaper::{DirProfile, Profile, Shaper};

/// A guest's link to a hosted room is cut for 8 s, past the link's 6 s
/// timeout. The window stays on Play the whole time with the reconnect card
/// up, nobody presses anything, and the guest is back in the same seat.
#[test]
fn a_guest_window_stays_on_play_while_its_link_comes_back() -> Result<()> {
    let dir = crate::couch_tests::scratch();
    let rules = Rules {
        bots: 0,
        seats: 4,
        twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
        ..Rules::default()
    };
    let mut host = DesktopHost::open(&dir, rules, 11, false)?;
    let deadline = Instant::now() + std::time::Duration::from_secs(10);
    let (socket, token) = loop {
        host.poll()?;
        if let Some(a) = &host.address {
            break (a.socket, a.token.clone());
        }
        assert!(Instant::now() < deadline, "the room never opened");
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    let shaper = Shaper::spawn(socket, Profile::both(DirProfile::CLEAN), 5)?;
    // The host's own player, riding nowhere.
    let mut other = Client::dial(&dir, socket, &token);
    let mut app = GameApp::new();
    app.join_room(
        rejoin::Door::Dial(shaper.front_addr(), token.clone()),
        Identity::ephemeral(),
        Choice::Address,
    );
    let own_client = |app: &GameApp| match &app.link {
        Some(Link::Lan {
            host: None,
            client: Some(c),
        }) => Some((c.id, c.reconnecting())),
        _ => None,
    };
    let frame = |app: &mut GameApp, host: &mut DesktopHost, other: &mut Client| -> Result<()> {
        host.poll()?;
        other.poll()?;
        other.step(Input::default());
        app.advance(DT)?;
        std::thread::sleep(std::time::Duration::from_millis(16));
        Ok(())
    };
    let deadline = Instant::now() + std::time::Duration::from_secs(20);
    while !other
        .lobby
        .as_ref()
        .is_some_and(|lobby| lobby.riders.len() == 2)
    {
        assert!(Instant::now() < deadline, "never both in the lobby");
        frame(&mut app, &mut host, &mut other)?;
    }
    host.start_grid();
    let deadline = Instant::now() + std::time::Duration::from_secs(20);
    while app.page != Page::Play {
        assert!(Instant::now() < deadline, "the match never started");
        frame(&mut app, &mut host, &mut other)?;
    }
    let id = own_client(&app).and_then(|(id, _)| id).expect("seated");
    shaper.set_offline(true);
    let cut = Instant::now();
    let mut card = false;
    let mut status = String::new();
    while cut.elapsed() < std::time::Duration::from_secs(8) {
        frame(&mut app, &mut host, &mut other)?;
        assert_eq!(app.page, Page::Play, "on Play throughout");
        let (seat, back) = own_client(&app).expect("still in the room");
        assert_eq!(seat, Some(id));
        if back.is_some() {
            card = true;
            status.clone_from(&app.status);
        }
    }
    assert!(card, "the reconnect card came up");
    assert!(status.starts_with("Reconnecting… "), "{status}");
    shaper.set_offline(false);
    let deadline = Instant::now() + std::time::Duration::from_secs(20);
    loop {
        frame(&mut app, &mut host, &mut other)?;
        assert_eq!(app.page, Page::Play, "on Play throughout");
        let (seat, back) = own_client(&app).expect("still in the room");
        assert_eq!(seat, Some(id), "the same seat");
        if back.is_none() {
            break;
        }
        assert!(Instant::now() < deadline, "never back in the seat");
    }
    assert!(app.rejoin.is_none(), "nothing to rejoin: back in the seat");
    assert!(app.view().is_some_and(|v| v.latest.is_some()));
    drop(app);
    drop((other, shaper));
    drop(host);
    Ok(())
}
