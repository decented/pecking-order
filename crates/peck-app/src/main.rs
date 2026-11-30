#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod assets;
mod benchmark;
mod bloom;
#[cfg(test)]
mod combat_capture;
mod controls;
mod cup;
mod equipment;
mod gait;
mod garage;
mod gpu;
mod pickups;
mod scene;
mod sound;
mod ui;
mod viewer;
use peck_session::*;
use std::{
    collections::HashSet,
    net::{Ipv4Addr, SocketAddr},
    sync::Arc,
    time::Instant,
};
use ui::{Choice, Page, Settings};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{KeyCode, PhysicalKey},
    window::{CursorGrabMode, Window, WindowId},
};
fn parse_invitation(text: &str) -> Result<(SocketAddr, &str)> {
    let mut parts = text.split_whitespace();
    let address = parts
        .next()
        .and_then(|addr| addr.parse::<SocketAddr>().ok())
        .filter(|addr| addr.port() != 0 && !addr.ip().is_unspecified())
        .ok_or("Paste the host’s room invite, starting with its IP address and port.")?;
    let token = parts
        .next()
        .filter(|token| token.len() == 64 && token.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("Include the 64-character access token after the host address.")?;
    if parts.next().is_some() {
        return Err("Paste one room invite at a time.".into());
    }
    Ok((address, token))
}

enum Link {
    Local(Offline),
    Playback(viewer::Viewer),
    Exhibition(Exhibition),
    Lan {
        host: Option<Box<Host>>,
        client: Option<Client>,
    },
    Search(Browse),
}
struct GameApp {
    display: Option<gpu::Display>,
    sound: Option<sound::Sound>,
    link: Option<Link>,
    page: Page,
    settings: Settings,
    alt_down: bool,
    lost_focus: Option<Instant>,
    before_settings: Page,
    keys: HashSet<String>,
    binding: Option<usize>,
    pickup_track: pickups::Track,
    firing: bool,
    yaw: f32,
    pitch: f32,
    status: String,
    address: String,
    host_invite: Option<(String, String)>,
    animation_clock: f32,
    last: Instant,
    accum: f64,
    last_gate: u8,
    debug: bool,
    mode: Choice,
    initial: Option<Choice>,
    exit: bool,
    aligned: bool,
    spawn_tick: u32,
    cup_peak: f32,
    last_score: i16,
    frag_tick: Option<u32>,
    from_cup: bool,
    last_record: Option<std::path::PathBuf>,
}
impl GameApp {
    fn new() -> Self {
        let settings = std::fs::read(data_dir().join("settings.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let args: Vec<_> = std::env::args().collect();
        let initial = match args.get(1).map(String::as_str) {
            Some("--practice") => Some(Choice::Practice),
            Some("--skirmish") => Some(Choice::Bots),
            Some("--host") => Some(Choice::Host),
            Some("--join") => Some(if args.len() >= 3 {
                Choice::Address
            } else {
                Choice::QuickJoin
            }),
            _ => None,
        };
        Self {
            display: None,
            sound: None,
            link: None,
            page: Page::Home,
            settings,
            alt_down: false,
            lost_focus: None,
            before_settings: Page::Home,
            keys: HashSet::new(),
            binding: None,
            pickup_track: Default::default(),
            firing: false,
            yaw: 0.,
            pitch: 0.,
            status: String::new(),
            address: args.get(2..).unwrap_or_default().join(" "),
            host_invite: None,
            animation_clock: 0.,
            last: Instant::now(),
            accum: 0.,
            last_gate: 0,
            debug: false,
            mode: Choice::Practice,
            initial,
            exit: false,
            aligned: false,
            spawn_tick: 0,
            cup_peak: 0.,
            last_score: 0,
            frag_tick: None,
            from_cup: false,
            last_record: None,
        }
    }
    fn set_page(&mut self, page: Page) {
        if self.page == Page::Garage && page != Page::Garage {
            self.settings.inspection = ui::Inspection::Full;
        }
        self.host_invite = match (&self.link, page) {
            (
                Some(Link::Lan {
                    host: Some(host), ..
                }),
                Page::Pause,
            ) => host.invitation(),
            _ => None,
        };
        self.binding = None;
        self.page = page;
        self.keys.clear();
        self.firing = false;
        if let Some(d) = &self.display {
            let w = &d.window;
            if page == Page::Play {
                let _ = w
                    .set_cursor_grab(CursorGrabMode::Locked)
                    .or_else(|_| w.set_cursor_grab(CursorGrabMode::Confined));
                w.set_cursor_visible(false);
            } else {
                let _ = w.set_cursor_grab(CursorGrabMode::None);
                w.set_cursor_visible(true);
            }
        }
    }
    fn save(&self) -> Result<()> {
        let dir = data_dir();
        std::fs::create_dir_all(&dir)?;
        let tmp = dir.join(format!("settings-{}.tmp", std::process::id()));
        std::fs::write(&tmp, serde_json::to_vec_pretty(&self.settings)?)?;
        std::fs::rename(tmp, dir.join("settings.json"))?;
        Ok(())
    }
    fn choose(&mut self, opt: Choice) -> Result<()> {
        self.status.clear();
        if let Some(sound) = &self.sound {
            sound.click(self.settings.volume);
        }
        match opt {
            Choice::Opening => {
                if self.page == Page::Settings {
                    self.save()?;
                }
                self.link = Some(Link::Exhibition(Exhibition::new()));
                self.reset();
                self.set_page(Page::Intro);
                if let Some(sound) = &self.sound {
                    sound.call(0, self.settings.voice);
                }
            }
            Choice::Fullscreen => {
                if let Some(display) = &self.display {
                    let enabled = display.window.fullscreen().is_none();
                    display.window.set_fullscreen(enabled.then(|| {
                        winit::window::Fullscreen::Borderless(display.window.current_monitor())
                    }));
                    self.settings.fullscreen = enabled;
                    self.save()?;
                }
            }
            Choice::CupCard => {
                if let Some(Link::Local(local)) = &mut self.link {
                    local.runner.flush()?;
                }
                self.link = None;
                self.from_cup = false;
                self.set_page(Page::Cup);
            }
            Choice::Heat => {
                let local = Offline::new(self.settings.cup.rules())?;
                self.link = Some(Link::Local(local));
                self.mode = opt;
                self.cup_peak = 0.;
                self.reset();
                self.set_page(Page::Play);
            }
            Choice::SelectSkirmish => self.set_page(Page::SkirmishSelect),
            Choice::SelectHost => self.set_page(Page::HostSelect),
            Choice::Practice | Choice::Bots => {
                self.from_cup = self.page == Page::Cup || (self.page == Page::Lap && self.from_cup);
                if opt == Choice::Bots {
                    self.save()?;
                }
                let rules = Rules {
                    map: self.settings.map,
                    difficulty: self.settings.difficulty,
                    practice: opt == Choice::Practice,
                    bots: if opt == Choice::Bots {
                        self.settings.bots
                    } else {
                        0
                    },
                    seats: 16,
                };
                self.link = Some(Link::Local(Offline::new(rules)?));
                self.mode = opt;
                self.reset();
                self.set_page(Page::Play);
            }
            Choice::Host => {
                self.save()?;
                let host = Host::open(
                    &data_dir(),
                    Rules {
                        map: self.settings.map,
                        ..Default::default()
                    },
                    true,
                    134,
                )?;
                self.link = Some(Link::Lan {
                    host: Some(Box::new(host)),
                    client: None,
                });
                self.mode = opt;
                self.reset();
                self.set_page(Page::Waiting);
            }
            Choice::Browse | Choice::QuickJoin => {
                self.set_page(Page::Join);
                self.link = None;
                self.link = Some(Link::Search(Browse::new(&data_dir())?));
                self.mode = opt;
                self.reset();
            }
            Choice::Room(addr) => {
                let Some(Link::Search(search)) = &self.link else {
                    return Ok(());
                };
                let client = search
                    .join(addr)
                    .ok_or("That room is full or has left the network")?;
                self.link = Some(Link::Lan {
                    host: None,
                    client: Some(client),
                });
                self.set_page(Page::Waiting);
            }
            Choice::Address => {
                let (addr, token) = parse_invitation(&self.address)?;
                self.link = Some(Link::Lan {
                    host: None,
                    client: Some(Client::dial(&data_dir(), addr, token)),
                });
                self.mode = opt;
                self.reset();
                self.set_page(Page::Waiting);
            }
            Choice::Replay => {
                self.from_cup = self.mode == Choice::Heat && self.page == Page::Results;
                let path = if self.page == Page::Results {
                    let runner = match self.link.as_mut() {
                        Some(Link::Local(local)) => &mut local.runner,
                        Some(Link::Lan {
                            host: Some(host), ..
                        }) => &mut host.runner,
                        _ => return Err("This match was recorded by its host".into()),
                    };
                    runner.flush()?;
                    runner.path.clone()
                } else {
                    latest_record(&data_dir().join("records"))
                        .ok_or("Play a match to record a race")?
                };
                self.link = Some(Link::Playback(viewer::Viewer::open(&path)?));
                self.reset();
                self.set_page(Page::Replay);
            }
            Choice::ReplayToggle => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.toggle()?;
                    self.accum = 0.;
                }
            }
            Choice::RideCamera => {
                self.settings.ride_camera = self.settings.ride_camera.next();
                self.save()?;
            }
            Choice::ReplayRewind | Choice::ReplaySpeed | Choice::ReplayCamera => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    match opt {
                        Choice::ReplaySpeed => viewer.half_speed = !viewer.half_speed,
                        Choice::ReplayCamera => viewer.chase = !viewer.chase,
                        _ => {
                            viewer.rewind()?;
                            self.pickup_track = Default::default();
                            if let Some(d) = &mut self.display {
                                d.scene.clear_motion_history();
                            }
                        }
                    }
                    self.accum = 0.;
                }
            }
            Choice::ReplayNext => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.next_rider();
                }
            }
            Choice::Bind(i) => {
                self.binding = Some(i);
            }
            Choice::Garage => {
                self.before_settings = self.page;
                self.set_page(Page::Garage);
            }
            Choice::Advanced => self.set_page(Page::Advanced),
            Choice::Controls => self.set_page(Page::Controls),
            Choice::Settings => {
                if !matches!(self.page, Page::Advanced | Page::Controls) {
                    self.before_settings = self.page;
                }
                self.set_page(Page::Settings);
            }
            Choice::Back => {
                self.save()?;
                self.set_page(self.before_settings);
            }
            Choice::Resume => self.set_page(Page::Play),
            Choice::Quit => self.exit = true,
            Choice::Home => {
                if self.page == Page::Intro && !self.settings.seen_opening {
                    self.settings.seen_opening = true;
                    self.save()?;
                }
                if let Some(Link::Local(l)) = &mut self.link {
                    l.runner.flush()?;
                }
                self.link = None;
                self.from_cup = false;
                self.last_record = latest_record(&data_dir().join("records"));
                self.set_page(Page::Home);
            }
            Choice::Rematch => {
                self.link = None;
                self.choose(self.mode)?;
            }
        }
        Ok(())
    }
    fn reset(&mut self) {
        if let Some(d) = &mut self.display {
            d.scene.clear_motion_history();
        }
        self.pickup_track = Default::default();
        self.yaw = 0.;
        self.pitch = 0.;
        self.last_gate = 0;
        self.last_score = 0;
        self.frag_tick = None;
        self.accum = 0.;
        self.aligned = false;
        self.spawn_tick = 0;
    }
    fn input(&self) -> Input {
        let bound = |i| self.keys.contains(self.settings.bindings.raw(i));
        let axis = |a, b| 127 * (i8::from(bound(a)) - i8::from(bound(b)));
        let buttons = if self.page == Page::Play {
            (u8::from(bound(4)) * JUMP)
                | (u8::from(bound(5) || bound(10)) * SLIDE)
                | (u8::from(self.firing) * FIRE)
                | (u8::from(bound(11)) * EGG_JUMP)
                | (u8::from(bound(9)) * 16)
                | (u8::from(bound(6)) * USE)
                | (u8::from(bound(7)) * MELEE)
                | (u8::from(bound(8)) * CYCLE)
        } else {
            0
        };
        Input {
            livery: self.settings.livery,
            slot: (12..15).position(bound).map_or(0, |n| n as u8 + 1),
            forward: axis(0, 1),
            side: axis(3, 2),
            yaw: (self.yaw * 10430.378) as i32 as i16,
            pitch: (self.pitch * 20860.75) as i16,
            buttons,
            ..Default::default()
        }
    }
    fn view(&self) -> Option<&ClientView> {
        match &self.link {
            Some(Link::Local(o)) => Some(&o.view),
            Some(Link::Lan {
                client: Some(c), ..
            }) => Some(&c.view),
            _ => None,
        }
    }
    fn advance(&mut self, dt: f32) -> Result<()> {
        let mut join = None;
        if let Some(Link::Search(b)) = &mut self.link {
            if self.mode == Choice::QuickJoin {
                join = b.poll();
            } else {
                b.refresh();
            }
        }
        if let Some(c) = join {
            self.link = Some(Link::Lan {
                host: None,
                client: Some(c),
            });
            self.set_page(Page::Waiting);
        }
        if let Some(Link::Lan { host, client }) = &mut self.link {
            if let Some(h) = host {
                h.poll()?;
                h.notices.clear();
                if client.is_none()
                    && let Some(addr) = h.handle.local_addr()
                {
                    let token = h.handle.lan_token();
                    if std::env::args().nth(1).as_deref() == Some("--host") {
                        println!("Manual LAN join: port {}, token {}", addr.port(), token);
                    }
                    *client = Some(Client::dial(
                        &data_dir(),
                        (Ipv4Addr::LOCALHOST, addr.port()).into(),
                        &token,
                    ));
                }
            }
            if let Some(c) = client {
                if c.view.finished.is_none()
                    && let Err(error) = c.poll()
                    && c.view.finished.is_none()
                {
                    return Err(error);
                }
                self.status = c.status.clone();
                c.view.elapse(dt);
            }
        }
        if self.page == Page::Waiting && self.view().is_some_and(|v| v.latest.is_some()) {
            self.set_page(Page::Play);
        }
        if let Some(r) = self.view().and_then(|v| v.latest.as_ref()).map(|s| s.own)
            && (!self.aligned || r.spawn_tick != self.spawn_tick)
        {
            let facing = if self.aligned { r.spawn_yaw } else { r.yaw };
            self.yaw = f32::from(facing) / 10430.378;
            self.pitch = if self.aligned {
                0.
            } else {
                f32::from(r.pitch) / 20860.75
            };
            self.spawn_tick = r.spawn_tick;
            self.aligned = true;
        }
        let i = self.input();
        let half_speed = matches!(&self.link, Some(Link::Playback(viewer)) if viewer.half_speed);
        self.accum += f64::from(dt) * if half_speed { 0.5 } else { 1. };
        let mut ended = false;
        while self.accum >= 1. / 60. {
            self.accum -= 1. / 60.;
            match &mut self.link {
                Some(Link::Playback(play)) => play.advance()?,
                Some(Link::Exhibition(demo)) => {
                    demo.step()?;
                    if demo.game.tick_no >= 312 {
                        ended = true;
                        break;
                    }
                }
                Some(Link::Local(o)) if self.page == Page::Play => {
                    o.step(i)?;
                    o.view.elapse(DT);
                    if self.mode == Choice::Heat {
                        if let Some(r) = o.runner.game.rider(1) {
                            self.cup_peak = self.cup_peak.max(r.speed());
                        }
                        if o.runner.game.tick_no >= cup::HEAT_TICKS
                            || o.view.latest.as_ref().is_some_and(|s| s.outcome.is_some())
                        {
                            let finish = cup::Finish::from_game(&o.runner.game, 1, self.cup_peak)
                                .ok_or("Cup rider missing")?;
                            let won = finish.standing.is_some_and(cup::Standing::won);
                            o.runner.flush()?;
                            self.settings.record_match(won, u32::from(finish.frags));
                            let map = o.view.latest.as_ref().ok_or("Cup frame missing")?.arena.map;
                            self.settings.cup.finish(map, finish);
                            self.save()?;
                            if let Some(sound) = &self.sound {
                                sound.call(2, self.settings.voice);
                            }
                            self.set_page(Page::Results);
                            break;
                        }
                    }
                }
                Some(Link::Lan { host, client }) => {
                    if let Some(c) = client
                        && c.view.finished.is_none()
                        && self.aligned
                    {
                        c.step(i);
                    }
                    if let Some(h) = host {
                        h.step()?;
                    }
                }
                _ => {}
            }
        }
        if ended {
            self.choose(Choice::Home)?;
        }
        if let Some(s) = self.view().and_then(|v| v.latest.as_ref()) {
            let gate = s.trial.gate;
            let done = self.view().and_then(|v| {
                v.finished?;
                let score = v.scores.get(&s.id)?.frags;
                let standing = cup::Standing::in_field(s.id, score, v.scores.values().copied());
                Some((standing.won(), score.max(0) as u32))
            });
            let lap = s.trial.best;
            let splits = s.trial.splits;
            let score = s.own.score;
            let tick = s.tick;
            if score > self.last_score {
                self.frag_tick = Some(tick);
            }
            self.last_score = score;
            if let Some(sound) = &self.sound
                && gate != self.last_gate
            {
                sound.click(self.settings.volume);
            }
            self.last_gate = gate;
            if lap > 0 && (self.settings.best_lap == 0 || lap < self.settings.best_lap) {
                self.settings.best_lap = lap;
                self.settings.best_splits = splits;
                self.save()?;
            }
            if lap > 0 && self.mode == Choice::Practice && self.page == Page::Play {
                if let Some(sound) = &self.sound {
                    sound.call(2, self.settings.voice);
                }
                self.set_page(Page::Lap);
            }
            if let Some((win, frags)) = done
                && matches!(
                    self.page,
                    Page::Play | Page::Pause | Page::Settings | Page::Advanced | Page::Controls
                )
            {
                self.settings.record_match(win, frags);
                self.save()?;
                if let Some(sound) = &self.sound {
                    sound.call(2, self.settings.voice);
                }
                self.set_page(Page::Results);
            }
        }
        Ok(())
    }
    fn frame(&mut self) {
        let now = Instant::now();
        if self.page == Page::Play
            && self
                .lost_focus
                .is_some_and(|at| now.duration_since(at).as_millis() >= 200)
        {
            self.set_page(Page::Pause);
        }
        let dt = (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        if self.page == Page::Play || !matches!(self.link, Some(Link::Local(_))) {
            self.animation_clock += dt;
        }
        if let Err(e) = self.advance(dt) {
            let guest = matches!(self.link, Some(Link::Lan { host: None, .. }));
            self.link = None;
            if guest {
                self.mode = Choice::Browse;
                self.set_page(Page::Join);
                self.link = Browse::new(&data_dir()).ok().map(Link::Search);
            } else {
                self.set_page(Page::Home);
            }
            self.status = e.to_string();
        }
        let frame = match &self.link {
            Some(Link::Exhibition(demo)) => demo.frame(),
            Some(Link::Playback(play)) => play.frame(),
            _ => self.view().and_then(ClientView::frame),
        };
        let active_audio = matches!(self.page, Page::Play | Page::Intro)
            || matches!(&self.link,Some(Link::Playback(v)) if v.audible());
        let inventory = if active_audio {
            self.view()
                .and_then(|v| v.latest.as_ref())
                .or(frame.as_ref())
                .map(pickups::Inventory::from)
        } else {
            None
        };
        let collected = self.pickup_track.observe(inventory);
        let pickup_label = self.pickup_track.label();
        let mut scores: Vec<_> = self
            .view()
            .map(|v| v.scores.values().copied().collect())
            .unwrap_or_default();
        scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
        let started = self.view().and_then(|v| v.started);
        let info = self
            .debug
            .then(|| {
                self.view().map(|v| {
                    format!(
                        "RTT {:.0}   jitter {:.1}   age {:.0} ms   lost {}   gaps {}   queue {} B",
                        v.rtt_ms,
                        v.jitter_ms,
                        v.age_ms(),
                        v.lost,
                        v.gaps,
                        v.queue
                    )
                })
            })
            .flatten();
        let aim = self.input();
        let live_chase = matches!(self.link, Some(Link::Local(_) | Link::Lan { .. }))
            && self.settings.ride_camera != ui::RideCamera::Saddle;
        let mut chase_frame = None;
        if live_chase && let Some(s) = &frame {
            let mut shot = s.clone();
            let mut own = s.own;
            own.yaw = aim.yaw;
            own.pitch = aim.pitch;
            shot.others.push(Remote::from_rider(s.id, own, s.tick));
            chase_frame = Some(shot);
        }
        let Some(d) = &mut self.display else { return };
        let draw_world = self.page != Page::Home;
        if draw_world {
            d.prepare(
                chase_frame.as_ref().or(frame.as_ref()),
                match &self.link {
                    Some(Link::Playback(v)) => v.tick() as f32 / 60.,
                    _ => self.animation_clock,
                },
                &self.settings,
                if self.page == Page::Cup {
                    scene::Camera::Preview(self.settings.cup.next_map())
                } else if matches!(self.page, Page::HostSelect | Page::SkirmishSelect) {
                    scene::Camera::Preview(self.settings.map)
                } else if self.page == Page::Intro {
                    scene::Camera::Opening
                } else if matches!(&self.link, Some(Link::Playback(v)) if v.chase) {
                    scene::Camera::Chase
                } else if live_chase {
                    scene::Camera::RideChase(aim, self.settings.ride_camera == ui::RideCamera::Wide)
                } else {
                    scene::Camera::Rider((self.page != Page::Replay).then_some(aim))
                },
                dt,
            );
        }
        if let Some(sound) = &mut self.sound {
            sound.update(
                frame.as_ref(),
                &self.settings,
                active_audio,
                collected,
                d.scene.planted_side,
            );
        }
        let raw = d.state.take_egui_input(&d.window);
        let mut choice = None;
        let output = d.ctx.run_ui(raw, |u| {
            choice = ui::paint(
                u,
                ui::Menu {
                    page: self.page,
                    rooms: match &self.link {
                        Some(Link::Search(search)) => &search.rooms,
                        _ => &[],
                    },
                    matrix: d.scene.matrix,
                    aim: aim.direction(),
                    frame: frame.as_ref(),
                    crest: d.crest.id(),
                    plans: d.plans.each_ref().map(|plan| plan.id()),
                    poster: d.poster.id(),
                    portraits: d.portraits.id(),
                    status: &self.status,
                    binding: self.binding,
                    pickup_label: pickup_label.as_deref(),
                    invite: self.host_invite.as_ref(),
                    guest: matches!(self.link, Some(Link::Lan { host: None, .. })),
                    searching: matches!(self.link, Some(Link::Search(_))),
                    debug: info.clone(),
                    scores: &scores,
                    started,
                    frag_tick: self.frag_tick,
                    heat: self.mode == Choice::Heat,
                    from_cup: self.from_cup,
                    replay: match &self.link {
                        Some(Link::Playback(v)) => Some(v.controls()),
                        _ => None,
                    },
                    replay_available: if self.page == Page::Results {
                        matches!(
                            self.link,
                            Some(Link::Local(_) | Link::Lan { host: Some(_), .. })
                        )
                    } else {
                        self.last_record.is_some()
                    },
                    scoreboard: self.keys.contains(self.settings.bindings.raw(15)),
                    address: &mut self.address,
                    settings: &mut self.settings,
                },
            );
        });
        d.draw(output, draw_world);
        if let Some(opt) = choice
            && let Err(e) = self.choose(opt)
        {
            self.status = e.to_string();
        }
    }
}
impl ApplicationHandler for GameApp {
    fn resumed(&mut self, ev: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        let init = (|| -> Result<_> {
            let w = Arc::new(
                ev.create_window(
                    Window::default_attributes()
                        .with_title("Pecking Order")
                        .with_fullscreen(
                            self.settings
                                .fullscreen
                                .then_some(winit::window::Fullscreen::Borderless(None)),
                        )
                        .with_inner_size(winit::dpi::LogicalSize::new(1200., 720.))
                        .with_min_inner_size(winit::dpi::LogicalSize::new(660., 440.)),
                )?,
            );
            gpu::Display::new(w, &mut self.settings)
        })();
        match init {
            Ok(d) => {
                self.display = Some(d);
                self.sound = sound::Sound::open();
                self.last = Instant::now();
                let start = self
                    .initial
                    .take()
                    .unwrap_or(if self.settings.seen_opening {
                        Choice::Home
                    } else {
                        Choice::Opening
                    });
                if let Err(e) = self.choose(start) {
                    self.status = e.to_string();
                }
            }
            Err(e) => {
                eprintln!("Startup failed: {e}");
                self.status = e.to_string();
                ev.exit();
            }
        }
    }
    fn window_event(&mut self, ev: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        // Capture the physical key before egui can also activate the focused row.
        if let Some(i) = self.binding
            && let WindowEvent::KeyboardInput { event, .. } = &e
            && let PhysicalKey::Code(k) = event.physical_key
        {
            if event.state.is_pressed() && !event.repeat {
                let name = format!("{k:?}");
                if k == KeyCode::Escape {
                    self.binding = None;
                    self.status.clear();
                } else if controls::reserved(&name) || (k == KeyCode::Enter && self.alt_down) {
                    self.status = "That shortcut is in use. Choose another key.".into();
                } else {
                    self.settings.bindings.assign(i, name);
                    self.binding = None;
                    self.status.clear();
                }
            }
            return;
        }
        if let Some(d) = &mut self.display {
            let _ = d.state.on_window_event(&d.window, &e);
        }
        match e {
            WindowEvent::ModifiersChanged(m) => self.alt_down = m.state().alt_key(),
            WindowEvent::CloseRequested => ev.exit(),
            WindowEvent::Resized(s) => {
                if let Some(d) = &mut self.display {
                    d.resize(s.width, s.height)
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if self.exit {
                    ev.exit();
                }
            }
            WindowEvent::Focused(focused) => {
                // Window managers briefly move focus while entering borderless fullscreen.
                self.lost_focus = (!focused).then(Instant::now);
                if !focused {
                    self.keys.clear();
                    self.firing = false;
                    self.alt_down = false;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } if self.page == Page::Play => self.firing = state.is_pressed(),
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(k) = event.physical_key {
                    if event.state == ElementState::Pressed {
                        if !event.repeat {
                            if k == KeyCode::F11 || (k == KeyCode::Enter && self.alt_down) {
                                if let Err(e) = self.choose(Choice::Fullscreen) {
                                    self.status = e.to_string();
                                }
                                return;
                            }
                            if k == KeyCode::F5 && matches!(self.page, Page::Play | Page::Pause) {
                                if let Err(e) = self.choose(Choice::RideCamera) {
                                    self.status = e.to_string();
                                }
                                return;
                            }
                            if self.page == Page::Replay
                                && matches!(
                                    k,
                                    KeyCode::Space | KeyCode::ArrowRight | KeyCode::ArrowLeft
                                )
                            {
                                let command = if k == KeyCode::Space {
                                    Choice::ReplayToggle
                                } else if k == KeyCode::ArrowLeft {
                                    Choice::ReplayRewind
                                } else {
                                    Choice::ReplayNext
                                };
                                if let Err(e) = self.choose(command) {
                                    self.status = e.to_string();
                                }
                                return;
                            }
                            if self.page == Page::Intro
                                && matches!(k, KeyCode::Space | KeyCode::Escape)
                            {
                                let _ = self.choose(Choice::Home);
                                return;
                            }

                            if k == KeyCode::Escape {
                                if self.page == Page::Garage
                                    && let Some(d) = &self.display
                                    && egui::Popup::is_any_open(&d.ctx)
                                {
                                    egui::Popup::close_all(&d.ctx);
                                    return;
                                }
                                match self.page {
                                    Page::Play => self.set_page(Page::Pause),
                                    Page::Pause => self.set_page(Page::Play),
                                    Page::Advanced | Page::Controls => {
                                        let _ = self.choose(Choice::Settings);
                                    }
                                    Page::Settings | Page::Garage => {
                                        if let Err(e) = self.choose(Choice::Back) {
                                            self.status = e.to_string();
                                        }
                                    }
                                    Page::Replay if self.from_cup => {
                                        let _ = self.choose(Choice::CupCard);
                                    }
                                    Page::Results if self.mode == Choice::Heat => {
                                        let _ = self.choose(Choice::CupCard);
                                    }
                                    Page::Waiting
                                        if matches!(
                                            self.link,
                                            Some(Link::Lan { host: None, .. })
                                        ) =>
                                    {
                                        if let Err(e) = self.choose(Choice::Browse) {
                                            self.status = e.to_string();
                                        }
                                    }
                                    Page::Home => {}
                                    _ => {
                                        let _ = self.choose(Choice::Home);
                                    }
                                }
                            }
                            if k == KeyCode::F3 {
                                self.debug = !self.debug;
                            }
                        }
                        if self.page == Page::Play {
                            self.keys.insert(format!("{k:?}"));
                        }
                    } else {
                        self.keys.remove(&format!("{k:?}"));
                    }
                }
            }
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, e: DeviceEvent) {
        if self.page == Page::Play
            && let DeviceEvent::MouseMotion { delta: (x, y) } = e
        {
            self.yaw = (self.yaw + x as f32 * 0.0023 * self.settings.sensitivity)
                .rem_euclid(std::f32::consts::TAU);
            self.pitch = (self.pitch
                - y as f32
                    * 0.0023
                    * self.settings.sensitivity
                    * if self.settings.invert_y { -1. } else { 1. })
            .clamp(-1.48, 1.48);
        }
    }
    fn about_to_wait(&mut self, ev: &ActiveEventLoop) {
        if let Some(d) = &self.display {
            let due = self.last
                + std::time::Duration::from_secs_f64(
                    1. / f64::from(self.settings.cap.clamp(30, 240)),
                );
            if Instant::now() >= due {
                d.window.request_redraw();
                ev.set_control_flow(ControlFlow::Wait);
            } else {
                ev.set_control_flow(ControlFlow::WaitUntil(due));
            }
        }
    }
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--benchmark") {
        return benchmark::run(
            args.get(2)
                .and_then(|s| s.parse().ok())
                .unwrap_or(600)
                .clamp(1, 600),
        );
    }
    if args.get(1).is_some_and(|s| s == "--asset-check") {
        return assets::check(
            args.get(2)
                .map(std::path::Path::new)
                .unwrap_or(std::path::Path::new("reports/art")),
        );
    }
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
    let mut app = GameApp::new();
    events.run_app(&mut app)?;
    if app.display.is_none() {
        return Err(app.status.into());
    }
    Ok(())
}
