//! Extra local players for split-screen. Each one is a separate network
//! guest in the same room, with its own pad, aim and rumble, so the host
//! needs nothing new and the same code works on one computer, over a LAN,
//! and later over the internet.

use crate::{aim_assist, controls, gamepad, rumble, scene};
use gilrs::GamepadId;
use glam::Vec2;
use peck_session::{Browse, Client, ClientView, Input, Snapshot};
use std::net::SocketAddr;
use std::path::Path;

/// How the main player reached the room, so a guest can follow.
#[derive(Clone)]
pub enum Door {
    /// An address and token, as the host's own client and invitations use.
    Dial(SocketAddr, String),
    /// A room found on the LAN.
    Room(SocketAddr),
    /// An internet room, by its code.
    Code(String),
    /// A seat in the game on this machine (a course), as this rider id.
    Local(u64),
}

enum Link {
    /// Still looking for the room on the LAN.
    Searching(Browse, SocketAddr),
    Joined(Client),
    /// Seated in the game on this machine: inputs go out through the outbox,
    /// and the game's packets come in through `deliver`.
    Local {
        id: u64,
        view: ClientView,
        outbox: Vec<Vec<u8>>,
    },
}

pub struct Guest {
    /// None only for the QA guest that `PECK_QA_GUEST` adds.
    pub pad: Option<GamepadId>,
    /// Local player number, retained until this guest leaves.
    pub number: usize,
    /// This player's rider and colours, varied from the main player's.
    pub livery: u64,
    link: Link,
    yaw: f32,
    steering: crate::steering::Steering,
    pitch: f32,
    aligned: bool,
    spawn_tick: u32,
    last_seen: crate::LastSeen,
    controls: controls::RideControls,
    drive: Vec2,
    look: Vec2,
    pad_ready: bool,
    /// A disconnect can be followed by a new sample before the next tick.
    neutral_tick: bool,
    assist: aim_assist::Assist,
    rumble: rumble::Watch,
    /// This player's camera state in the shared scene.
    pub view: scene::ViewState,
    /// Run forward held (or latched) on the last riding tick.
    held_forward: bool,
    wall_wedge: crate::wall_wedge::WallWedge,
}

impl Guest {
    pub fn slot(&self) -> usize {
        self.number - 2
    }

    /// Join as local player `number` (2 to 4), looking unlike the main player.
    pub fn join(
        data: &Path,
        pad: Option<GamepadId>,
        door: &Door,
        main_livery: u64,
        number: usize,
    ) -> Result<Self, String> {
        let mut looks = peck_session::Appearance::unpack(main_livery);
        looks.rider = (looks.rider + 7 * (number - 1)) % peck_session::RIDERS;
        looks.coat = (looks.coat + 2 * (number - 1)) % peck_session::COATS;
        looks.coat_rgb = None;
        looks.trim_rgb = None;
        let livery = looks.pack();
        let character = looks.rider as u8;
        let link = match door {
            Door::Dial(addr, token) => {
                Link::Joined(Client::dial(data, *addr, token).with_character(character))
            }
            Door::Room(addr) => {
                Link::Searching(Browse::new(data).map_err(|e| e.to_string())?, *addr)
            }
            Door::Code(code) => Link::Joined(Client::code(data, code).with_character(character)),
            Door::Local(id) => Link::Local {
                id: *id,
                view: ClientView::default(),
                outbox: Vec::new(),
            },
        };
        Ok(Self {
            pad,
            number,
            livery,
            link,
            yaw: 0.,
            steering: Default::default(),
            pitch: 0.,
            aligned: false,
            spawn_tick: 0,
            last_seen: Default::default(),
            controls: Default::default(),
            drive: Vec2::ZERO,
            look: Vec2::ZERO,
            pad_ready: false,
            neutral_tick: false,
            assist: Default::default(),
            rumble: Default::default(),
            view: Default::default(),
            held_forward: false,
            wall_wedge: Default::default(),
        })
    }

    /// Watch this player's `frame` (none off the Play page) for a rider
    /// pinned against a wall; `live` is false on the grid. True while the
    /// HUD should say how to back off.
    pub fn wall_wedged(&mut self, frame: Option<&Snapshot>, live: bool) -> bool {
        self.wall_wedge.observe(frame, live && self.held_forward)
    }

    /// Run forward latched, for this player's CRUISE tag.
    pub fn cruising(&self) -> bool {
        self.controls.cruising()
    }

    pub fn client(&self) -> Option<&Client> {
        match &self.link {
            Link::Joined(c) => Some(c),
            Link::Searching(..) | Link::Local { .. } => None,
        }
    }

    /// What this player's game has told them.
    pub fn view(&self) -> Option<&ClientView> {
        match &self.link {
            Link::Joined(c) => Some(&c.view),
            Link::Local { view, .. } => Some(view),
            Link::Searching(..) => None,
        }
    }

    /// Start a tick with the own rider held still: stepping it moves it on.
    pub fn hold_own(&mut self) {
        match &mut self.link {
            Link::Joined(c) => c.view.hold_own(),
            Link::Local { view, .. } => view.hold_own(),
            Link::Searching(..) => {}
        }
    }

    /// The rider id of a player seated in the game on this machine.
    pub fn local_id(&self) -> Option<u64> {
        match &self.link {
            Link::Local { id, .. } => Some(*id),
            _ => None,
        }
    }

    /// Send `input` as it is, to the game on this machine (QA).
    pub fn send(&mut self, input: Input) {
        if let Link::Local { view, outbox, .. } = &mut self.link {
            outbox.push(view.packet(input));
        }
    }

    /// Start afresh in a new game on this machine.
    pub fn reset_local(&mut self) {
        if let Link::Local { view, outbox, .. } = &mut self.link {
            *view = ClientView::default();
            outbox.clear();
            self.aligned = false;
            self.last_seen = Default::default();
        }
    }

    /// Input packets waiting for the game on this machine.
    pub fn take_outbox(&mut self) -> Vec<Vec<u8>> {
        match &mut self.link {
            Link::Local { outbox, .. } => std::mem::take(outbox),
            _ => Vec::new(),
        }
    }

    /// A packet from the game on this machine.
    pub fn deliver(&mut self, reliable: bool, bytes: &[u8]) {
        if let Link::Local { view, .. } = &mut self.link {
            if reliable {
                view.standings(bytes);
            } else {
                view.receive(bytes);
            }
        }
    }

    /// The frame to draw for this player.
    pub fn frame(&self) -> Option<Snapshot> {
        self.view().and_then(ClientView::frame)
    }

    /// Network upkeep, once per rendered frame. An error means the room is gone.
    pub fn poll(&mut self, dt: f32) -> Result<(), String> {
        if let Link::Searching(browse, addr) = &mut self.link {
            browse.refresh();
            let addr = *addr;
            if let Some(client) = browse.join(addr) {
                self.link = Link::Joined(
                    client
                        .with_character(peck_session::Appearance::unpack(self.livery).rider as u8),
                );
            }
            return Ok(());
        }
        if let Link::Local { view, .. } = &mut self.link {
            view.elapse(dt);
            return Ok(());
        }
        if let Link::Joined(c) = &mut self.link {
            if c.closed.is_none()
                && let Err(error) = c.poll()
            {
                if c.view.finished.is_none() {
                    return Err(error.to_string());
                }
                c.closed = Some(error.to_string());
            }
            c.view.elapse(dt);
        }
        Ok(())
    }

    /// Take this pad's sticks and button changes for the frame, read with
    /// this player's own controller settings.
    pub fn read_pad(&mut self, pad: &gamepad::Other, mine: &controls::PadControls, practice: bool) {
        self.pad_ready = true;
        self.drive = pad.drive;
        self.look = pad.look;
        let latches = mine.latches();
        for &(button, pressed) in &pad.buttons {
            if let Some(action) = mine.bindings.action(button, practice) {
                self.controls.press(action, pressed, latches);
            }
        }
    }

    /// Match P1 on the starting grid. Keep holds and discard completed taps.
    pub fn settle_grid(&mut self) {
        self.controls.settle();
    }

    /// Clear input when the pad disconnects or the controls sheet takes it.
    pub fn release_pad(&mut self) {
        self.pad_ready = false;
        self.neutral_tick = true;
        self.drive = Vec2::ZERO;
        self.look = Vec2::ZERO;
        self.controls = Default::default();
        self.steering = Default::default();
        self.assist.reset();
        self.held_forward = false;
    }

    /// Run one simulation tick: turn the look stick into aim, with this
    /// player's own controller settings, and send input.
    pub fn tick(&mut self, mine: &controls::PadControls, riding: bool, dt: f32) {
        self.held_forward = false;
        let c = match &mut self.link {
            Link::Joined(c) => &mut c.view,
            Link::Local { view, .. } => view,
            Link::Searching(..) => return,
        };
        align(
            c,
            &mut self.aligned,
            &mut self.spawn_tick,
            &mut self.last_seen,
            &mut self.yaw,
            &mut self.pitch,
        );
        if !self.aligned {
            return;
        }
        let neutral_tick = std::mem::take(&mut self.neutral_tick);
        let accepts_input = riding && (self.pad.is_none() || self.pad_ready);
        let riding = accepts_input && !neutral_tick;
        let charging = c.latest.as_ref().is_some_and(|s| s.charging());
        if riding && self.look != Vec2::ZERO && !charging {
            let targets = if mine.aim_assist {
                let scores: Vec<_> = c.scores.values().copied().collect();
                c.latest
                    .as_ref()
                    .map(|s| aim_assist::targets(s, &scores))
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            mine.aim(
                &mut self.assist,
                self.look,
                (&mut self.yaw, &mut self.pitch),
                &targets,
                dt,
            );
        } else {
            self.assist.reset();
        }
        let aim = Input {
            yaw: (self.yaw * 10430.378) as i32 as i16,
            pitch: (self.pitch * 20860.75) as i16,
            livery: self.livery,
            ..Default::default()
        };
        let mut actions = 0;
        let input = if riding {
            if let Some(own) = c.latest.as_ref().map(|s| s.own) {
                self.controls
                    .observe(own.spawn_tick, own.hp <= 0 || own.kit.foot_ticks > 0);
            }
            let latches = mine.latches();
            let drive = self.controls.cruise_stick(self.drive, latches);
            actions = self.controls.next_tick();
            controls::ride_input(actions, drive, false, aim)
        } else {
            // A quick reconnect may already have supplied a new button edge.
            if !accepts_input {
                self.controls.settle();
            }
            aim
        };
        let own = crate::breakaway_rider(Some(c));
        let pressed = |action: usize| actions & (1 << action) != 0;
        let input = self.steering.tick(
            own.as_ref(),
            pressed(crate::steering::LOOK_AROUND),
            pressed(crate::steering::RECENTRE),
            &mut self.yaw,
            &mut self.pitch,
            input,
        );
        let map = c.latest.as_ref().map(|s| s.arena.map);
        let input = match (own, map) {
            (Some(own), Some(map)) if charging => {
                crate::steering::charge(map, &own, &mut self.yaw, input)
            }
            _ => input,
        };
        self.held_forward = riding && input.forward > 0;
        match &mut self.link {
            Link::Joined(client) => client.step(input),
            Link::Local { view, outbox, .. } => outbox.push(view.packet(input)),
            Link::Searching(..) => {}
        }
        let (Link::Joined(Client { view: c, .. }) | Link::Local { view: c, .. }) = &mut self.link
        else {
            return;
        };
        align(
            c,
            &mut self.aligned,
            &mut self.spawn_tick,
            &mut self.last_seen,
            &mut self.yaw,
            &mut self.pitch,
        );
    }

    /// The aim the camera should show.
    pub fn aim(&self) -> Input {
        Input {
            yaw: (self.yaw * 10430.378) as i32 as i16,
            pitch: (self.pitch * 20860.75) as i16,
            ..Default::default()
        }
    }

    pub fn rumble(&mut self, frame: Option<&Snapshot>, live: bool) -> Option<rumble::Pulse> {
        match frame.filter(|_| live) {
            Some(s) => self.rumble.observe(s),
            None => {
                self.rumble.reset();
                None
            }
        }
    }
}

/// Face the way a new life or a new run starts, as the main player does.
fn align(
    c: &ClientView,
    aligned: &mut bool,
    spawn_tick: &mut u32,
    last_seen: &mut crate::LastSeen,
    yaw: &mut f32,
    pitch: &mut f32,
) {
    let Some(frame) = c.latest.as_ref() else {
        return;
    };
    let rider = frame.own;
    let remounted = last_seen.remounted(frame);
    if *aligned && rider.spawn_tick == *spawn_tick {
        return;
    }
    if *aligned && remounted {
        *spawn_tick = rider.spawn_tick;
        return;
    }
    (*yaw, *pitch) = if *aligned {
        (crate::respawn_yaw(frame), 0.)
    } else {
        (
            f32::from(rider.yaw) / 10430.378,
            f32::from(rider.pitch) / 20860.75,
        )
    };
    *spawn_tick = rider.spawn_tick;
    *aligned = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use gilrs::Button;
    use peck_session::{DT, Exhibition, FIRE, Inputs, JUMP, Twists, Vec3, decode};

    fn tick_input(guest: &mut Guest, mine: &controls::PadControls) -> Input {
        guest.tick(mine, true, DT);
        let packet = guest.view().unwrap().unacknowledged().unwrap();
        decode::<Inputs>(&packet, 1024).unwrap().frames[0]
    }

    fn assert_neutral(input: Input, movement: u8) {
        assert_eq!(
            (input.forward, input.side, input.buttons, input.slot),
            (0, 0, 0, movement)
        );
    }

    #[test]
    fn guest_grid_drops_completed_taps_but_keeps_holds_at_green() {
        let mine = controls::PadControls::default();
        let mut guest = Guest::join(&std::env::temp_dir(), None, &Door::Local(2), 0, 2).unwrap();
        let Link::Local { view, .. } = &mut guest.link else {
            unreachable!()
        };
        view.latest = Exhibition::new().frame();
        for action in [4, controls::USE_ACTION, controls::CYCLE_WEAPON] {
            guest.controls.set(action, true);
            guest.controls.set(action, false);
        }
        guest.controls.set(controls::PRIMARY_FIRE, true);
        guest.drive = Vec2::Y;
        guest.settle_grid();
        let first = tick_input(&mut guest, &mine);
        assert_eq!((first.forward, first.buttons), (127, FIRE));
    }

    #[test]
    fn guest_side_look_preserves_the_analog_drive_in_each_seat() {
        let dir = std::env::temp_dir().join(format!("peck-guest-arena-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mine = controls::PadControls::default();
        for (slot, side) in [(0, 1.), (1, -1.)] {
            let mut guest =
                Guest::join(&dir, None, &Door::Local(2 + slot as u64), 0, slot + 2).unwrap();
            let mut snapshot = Exhibition::new().frame().unwrap();
            snapshot.twists = Twists::STANDARD;
            snapshot.own.yaw = (-16384. * side) as i16;
            snapshot.own.vel = Vec3::Z * 24.;
            let Link::Local { view, .. } = &mut guest.link else {
                unreachable!()
            };
            view.latest = Some(snapshot);
            guest.drive = Vec2::new(side, 0.);
            let i = tick_input(&mut guest, &mine);
            assert_eq!((i.forward, i.side), (0, (127. * side) as i8));
            assert!(i.analog_movement() && i.slot & peck_session::ARENA_MOVEMENT != 0);
            let right = Vec3::new(i.yaw_rad().cos(), 0., -i.yaw_rad().sin());
            assert!((right * side - Vec3::Z).length() < 0.001);
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn identical_raw_sticks_produce_each_guests_own_drive_and_pitch() {
        let dir = std::env::temp_dir();
        for number in 2..=4 {
            let swapped = number == 3;
            let mine = controls::PadControls {
                invert_y: swapped,
                aim_assist: false,
                sticks: gamepad::Sticks {
                    swapped,
                    steering_deadzone: 0.,
                    aim_deadzone: 0.,
                    move_response: if swapped { 2. } else { 1. },
                    aim_response: 1.,
                    vertical_scale: if number == 4 { 2. } else { 0.5 },
                    rumble: if swapped { 0. } else { 1. },
                },
                ..Default::default()
            };
            let saved = serde_json::to_string(&mine).unwrap();
            let restored: controls::PadControls = serde_json::from_str(&saved).unwrap();
            assert_eq!(restored, mine);
            let id = serde_json::from_str::<GamepadId>(&number.to_string()).unwrap();
            let mut guest =
                Guest::join(&dir, Some(id), &Door::Local(number as u64), 0, number).unwrap();
            let mut snapshot = Exhibition::new().frame().unwrap();
            snapshot.twists = Twists::STANDARD;
            snapshot.own.yaw = 0;
            snapshot.own.pitch = 0;
            let Link::Local { view, .. } = &mut guest.link else {
                unreachable!()
            };
            view.latest = Some(snapshot);
            let (drive, look) = mine.sticks.apply(Vec2::Y * 0.5, -Vec2::Y * 0.5);
            guest.read_pad(
                &gamepad::Other {
                    id,
                    sample: Default::default(),
                    drive,
                    look,
                    buttons: vec![],
                },
                &mine,
                false,
            );
            let input = tick_input(&mut guest, &mine);
            assert_eq!(input.forward, if swapped { -32 } else { 64 });
            assert_eq!((input.side, input.yaw), (0, 0));
            let tilt = if number == 4 { -1. } else { -0.25 };
            assert_eq!(input.pitch, (tilt * 1.9 * DT * 20860.75) as i16);
            assert!(input.analog_movement() && input.slot & peck_session::ARENA_MOVEMENT != 0);
        }
    }

    #[test]
    fn disconnect_sends_neutral_input_and_clears_latches_on_both_links() {
        let dir = std::env::temp_dir().join(format!("peck-guest-input-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (lan, twists) in [false, true]
            .into_iter()
            .flat_map(|lan| [Twists::STANDARD, Twists(0)].map(|twists| (lan, twists)))
        {
            let door = if lan {
                Door::Dial("127.0.0.1:9".parse().unwrap(), String::new())
            } else {
                Door::Local(2)
            };
            let movement = if twists.breakaway() {
                peck_session::ARENA_MOVEMENT
            } else {
                0
            };
            let id = serde_json::from_str::<GamepadId>("1").unwrap();
            let mut guest = Guest::join(&dir, Some(id), &door, 0, 2).unwrap();
            let mut snapshot = Exhibition::new().frame().unwrap();
            snapshot.twists = twists;
            snapshot.own.pos = Vec3::new(52., 0.001, -22.);
            snapshot.own.yaw = 8192;
            snapshot.own.vel = Vec3::Z * 30.;
            let mut coasting = snapshot.own;
            match &mut guest.link {
                Link::Local { view, .. } => view.latest = Some(snapshot),
                Link::Joined(client) => {
                    client.id = Some(snapshot.id);
                    client.view.latest = Some(snapshot);
                }
                Link::Searching(..) => unreachable!(),
            }
            let mine = controls::PadControls {
                cruise: true,
                toggles: 1 << controls::PRIMARY_FIRE,
                ..Default::default()
            };
            let mut pad = gamepad::Other {
                id,
                sample: Default::default(),
                drive: Vec2::new(0.5, 1.),
                look: Vec2::new(0.5, 0.),
                buttons: vec![(Button::RightTrigger2, true)],
            };
            guest.read_pad(&pad, &mine, false);
            let held = tick_input(&mut guest, &mine);
            assert!(held.forward > 0 && held.side != 0);
            assert_eq!(held.buttons & FIRE, FIRE);
            assert!(guest.cruising());

            guest.release_pad();
            for _ in 0..2 {
                let input = tick_input(&mut guest, &mine);
                assert_neutral(input, movement);
                assert_eq!((input.yaw, input.pitch), (held.yaw, held.pitch));
                if twists.breakaway() {
                    peck_session::move_breakaway_on(
                        peck_session::ArenaId::Coop,
                        &mut coasting,
                        input,
                        false,
                    );
                }
            }
            if twists.breakaway() {
                assert!((29.7..30.).contains(&coasting.speed()));
            }
            assert!(!guest.cruising());

            // A fresh press can arrive before the tick that clears the old pad.
            guest.release_pad();
            pad.drive = Vec2::ZERO;
            pad.look = Vec2::ZERO;
            pad.buttons = vec![(Button::South, true), (Button::South, false)];
            guest.read_pad(&pad, &mine, false);
            assert_neutral(tick_input(&mut guest, &mine), movement);
            let returned = tick_input(&mut guest, &mine);
            assert_eq!(returned.forward, 0);
            assert_eq!(returned.buttons & (JUMP | FIRE), JUMP);
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
