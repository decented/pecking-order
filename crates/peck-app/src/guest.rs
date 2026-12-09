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
    assist: aim_assist::Assist,
    rumble: rumble::Watch,
    /// This player's camera state in the shared scene.
    pub view: scene::ViewState,
    /// Run forward held (or latched) on the last riding tick.
    held_forward: bool,
    wall_wedge: crate::wall_wedge::WallWedge,
}

impl Guest {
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
        self.drive = pad.drive;
        self.look = pad.look;
        let latches = mine.latches();
        for &(button, pressed) in &pad.buttons {
            if let Some(action) = mine.bindings.action(button, practice) {
                self.controls.press(action, pressed, latches);
            }
        }
    }

    /// Let go of the sticks and every button, latches too: this player's
    /// controls sheet has the pad.
    pub fn release_pad(&mut self) {
        self.drive = Vec2::ZERO;
        self.look = Vec2::ZERO;
        self.controls = Default::default();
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
        if riding && self.look != Vec2::ZERO {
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
        let input = if riding {
            if let Some(own) = c.latest.as_ref().map(|s| s.own) {
                self.controls
                    .observe(own.spawn_tick, own.hp <= 0 || own.kit.foot_ticks > 0);
            }
            let latches = mine.latches();
            let drive = self.controls.cruise_stick(self.drive, latches);
            controls::ride_input(self.controls.next_tick(), drive, false, aim)
        } else {
            self.controls.settle();
            aim
        };
        if self.look != Vec2::ZERO {
            self.steering.looked();
        }
        let own = crate::breakaway_rider(Some(c)).filter(|_| riding);
        let look = self.controls.held(crate::steering::LOOK_AROUND);
        let recentre = self.controls.held(crate::steering::RECENTRE);
        let input = self.steering.tick(
            mine.steering,
            mine.drift,
            own.as_ref(),
            look,
            recentre,
            &mut self.yaw,
            &mut self.pitch,
            input,
        );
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
