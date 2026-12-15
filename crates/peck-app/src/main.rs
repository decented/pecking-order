#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod account;
mod added_me;
mod aim_assist;
mod assets;
mod audio_follow;
mod autopilot;
mod basic_training;
mod benchmark;
mod career;
mod challenge_live;
mod clip_export;
#[cfg(test)]
mod combat_capture;
mod composite;
mod controls;
mod crash;
mod cup;
mod daily_board;
mod desktop_host;
mod equipment;
mod finale;
mod gait;
#[cfg(test)]
mod gallery_capture;
mod gallery_runs;
mod gamepad;
mod garage;
mod ghost;
mod gpu;
mod guest;
mod joystick;
mod keeps;
mod level_rewards;
#[cfg(test)]
mod menu_art;
mod passes;
mod pickups;
mod played;
mod practice_pace;
mod presence;
mod profile;
mod progression;
mod public;
mod rejoin;
mod relay_test;
mod relays;
mod replay_files;
mod rider_cues;
mod rival_marker;
mod rotation;
mod rumble;
mod saved_media;
mod scene;
mod settlement;
mod social;
mod sound;
mod sound_cues;
mod spring_return;
mod steering;
mod ui;
mod ui_sound;
mod update;
mod viewer;
mod wall_wedge;
use controls::BindingEdit;
use desktop_host::DesktopHost;
use egui_winit::accesskit_winit::{
    Event as AccessibilityEvent, WindowEvent as AccessibilityWindowEvent,
};
use peck_session::*;
use std::{
    net::SocketAddr,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};
use ui::{Choice, Page, Settings};
use winit::{
    application::ApplicationHandler,
    event::{DeviceEvent, DeviceId, ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    raw_window_handle::{HasWindowHandle, RawWindowHandle},
    window::{CursorGrabMode, Window, WindowId},
};
/// Extra local players beside the main one: four to a screen.
const MAX_GUESTS: usize = 3;
/// Seat ids from here up are a course's pop-up targets, never riders.
const POOL_FIRST: u64 = peck_session::gallery::POOL_FIRST;
const GRID_TICKS: u16 = 3 * HZ as u16;

/// Under Nobody dies, getting back on your bird restarts the shield, which
/// looks like a new life. It isn't one, so the view must not turn.
///
/// A course shows as Nobody dies too, and a run restarted there (Retry, a
/// couch rider joining) starts a new life in the saddle as well, so a new
/// spawn alone can't tell them apart: a remount is only one where the last
/// frame had the rider on foot, close by.
#[derive(Clone, Copy, Default)]
pub(crate) struct LastSeen(Option<(bool, Vec3)>);

impl LastSeen {
    /// Note `frame`'s rider, and say whether it has just got back on its
    /// bird where it was on foot.
    pub(crate) fn remounted(&mut self, frame: &Snapshot) -> bool {
        let rider = &frame.own;
        let alive = rider.hp > 0;
        let before = self
            .0
            .replace((alive && rider.kit.foot_ticks > 0, rider.pos));
        frame.twists.nobody_dies()
            && alive
            && rider.kit.foot_ticks == 0
            && before.is_some_and(|(afoot, at)| afoot && at.distance(rider.pos) < REMOUNT_REACH)
    }
}

/// How far a rider's mount can carry them as they get back on; a restarted
/// run puts them farther away than this, at the start.
const REMOUNT_REACH: f32 = 6.;

/// Apply the saved stick response for the rider occupying this seat. A
/// newly connected pad has no owner until it joins or reclaims a seat.
fn guest_sticks(
    guests: &[guest::Guest],
    settings: &ui::Settings,
    id: gilrs::GamepadId,
) -> gamepad::Sticks {
    guests
        .iter()
        .find(|g| g.pad == Some(id))
        .map(|g| settings.guest_pad(g.slot()).sticks)
        .unwrap_or_default()
}

fn mouse_look(settings: &ui::Settings, yaw: f32, pitch: f32, x: f64, y: f64) -> (f32, f32) {
    let (x, y) = (x as f32, y as f32);
    if !x.is_finite() || !y.is_finite() {
        return (yaw, pitch);
    }
    let speed = gamepad::bounded(settings.sensitivity, 0.2, 3., 1.);
    let vertical = gamepad::bounded(settings.mouse_vertical_scale, 0.25, 2., 1.);
    let sign = if settings.invert_y { -1. } else { 1. };
    (
        (yaw + x * 0.0023 * speed).rem_euclid(std::f32::consts::TAU),
        (pitch - y * 0.0023 * speed * vertical * sign).clamp(-1.48, 1.48),
    )
}

/// Laser Eyes are one steady beam in this match (v69 under Breakaway), its
/// strength rising with speed.
pub(crate) fn steady_beam(s: &Snapshot) -> bool {
    s.version >= peck_session::BEAM_VERSION && s.twists.breakaway()
}

/// Arena movement uses our predicted rider on the speed circuit.
pub(crate) fn breakaway_rider(view: Option<&peck_session::ClientView>) -> Option<Rider> {
    let v = view?;
    let s = v.latest.as_ref().filter(|s| s.twists.breakaway())?;
    Some(v.predicted.unwrap_or(s.own))
}

/// The previous usable weapon as a selection index, with the starter at zero.
pub(crate) fn previous_weapon(kit: &peck_session::Loadout, sling: bool) -> Option<u8> {
    let slot_count = kit.slots.len() as u8 + 1 + u8::from(sling);
    (1..slot_count)
        .map(|i| (kit.selected + slot_count - i) % slot_count)
        .find(|s| {
            *s == 0
                || sling && *s == peck_session::Loadout::SLING_SLOT
                || kit
                    .slots
                    .get(usize::from(*s) - 1)
                    .is_some_and(|x| x.ammo > 0)
        })
}

/// One-based direct selection. None means there is no alternative.
fn wheel_slot(mut kit: peck_session::Loadout, steps: i32, sling: bool) -> Option<u8> {
    previous_weapon(&kit, sling)?;
    for _ in 0..steps.unsigned_abs() {
        if steps < 0 {
            kit.selected = previous_weapon(&kit, sling)?;
        } else {
            kit.choose(0, true, sling);
        }
    }
    Some(kit.selected + 1)
}

/// QA only (`PECK_QA_GALLERY=1`): carry the rider down a practice
/// course's line at 23 m/s, aiming at the nearest target up with the laser,
/// and on the Gorge Run taking the egg for each rockfall and lobbing it once
/// full, so a headless run reaches the results.
fn gallery_autopilot(o: &mut peck_session::Offline, i: peck_session::Input) -> peck_session::Input {
    let Some((id, charge)) = o
        .view
        .latest
        .as_ref()
        .map(|frame| (frame.id, frame.own.kit.charge))
    else {
        return i;
    };
    gallery_autopilot_for(o, id, charge, 0., i)
}

/// The QA autopilot for rider `id`, riding `side` metres across the line.
fn gallery_autopilot_for(
    o: &mut peck_session::Offline,
    id: u64,
    charge: u8,
    side: f32,
    mut i: peck_session::Input,
) -> peck_session::Input {
    use peck_session::gallery::{BoulderState, FALL_TICKS};
    let Some(view) = o
        .runner
        .game
        .gallery_view_for(id)
        .filter(|v| v.finished.is_none())
    else {
        return i;
    };
    let l = view.layout();
    // `PECK_QA_GALLERY=15` rides slower: too slow to break a rockfall.
    let speed = std::env::var("PECK_QA_GALLERY")
        .ok()
        .and_then(|v| v.parse::<f32>().ok())
        .filter(|v| *v > 1.)
        .unwrap_or(23.);
    let (pos, dir) = l.on_line(view.along + speed * peck_session::DT);
    let pos = pos + glam::Vec3::new(dir.z, 0., -dir.x) * side;
    o.runner
        .game
        .place_for_capture(id, pos + glam::Vec3::Y * 0.004, dir * speed);
    let eye = pos + glam::Vec3::Y * 1.8;
    // A rockfall within reach of a charge: the egg in hand, thrown when full.
    let rock = view.next_boulder().and_then(|(_, b, state)| match state {
        BoulderState::Down { since, .. } if b.along - view.along < 150. => Some((
            b,
            view.tick >= since + FALL_TICKS && b.at.distance(eye) < 32.,
        )),
        _ => None,
    });
    let target = l
        .targets
        .iter()
        .zip(&view.targets)
        .filter(|(t, s)| {
            !t.egg && !t.kind.innocent() && matches!(s, peck_session::TargetState::Up { .. })
        })
        .map(|(t, _)| t.place(0) + glam::Vec3::Y * 0.55)
        .filter(|at| at.distance(eye) < 45.)
        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)));
    // A fuse up comes first: hold the beam on it.
    let fuse = l
        .targets
        .iter()
        .zip(&view.targets)
        .filter(|(t, s)| {
            t.kind == peck_session::gallery::TargetKind::Fuse
                && matches!(s, peck_session::TargetState::Up { .. })
        })
        .map(|(t, _)| t.place(0) + glam::Vec3::Y * 0.5)
        .find(|at| at.distance(eye) < 50.);
    let target = fuse.or(target);
    let (aim, fire) = match rock {
        Some((b, in_reach)) => {
            i.slot = 2;
            let at = b.at + glam::Vec3::Y * 5.;
            (
                (at - eye).normalize(),
                in_reach && (charge >= view.egg_need(b) || speed < 20.) && i.seq % 20 == 0,
            )
        }
        None => {
            i.slot = 1;
            (
                target.map_or(dir, |at| (at - eye).normalize()),
                target.is_some() && i.seq % 2 == 0,
            )
        }
    };
    i.yaw = (aim.x.atan2(aim.z) * 10430.378) as i32 as i16;
    i.pitch = (aim.y.asin() * 20860.75) as i16;
    i.forward = 127;
    i.side = 0;
    // Keep Retry, so the run can be restarted by hand.
    i.buttons = (i.buttons & 16) | if fire { peck_session::FIRE } else { 0 };
    i
}

pub(crate) fn respawn_yaw(frame: &Snapshot) -> f32 {
    let rider = &frame.own;
    let fallback = f32::from(rider.spawn_yaw) / 10430.378;
    if rider.hp <= 0 || rider.kit.foot_ticks == 0 || frame.version < 19 {
        return fallback;
    }
    let Some(bird) = frame
        .arena
        .objects
        .iter()
        .find(|o| o.id == frame.arena.own_bird && o.kind.is_bird())
    else {
        return fallback;
    };
    let at = unpack(bird.xyz);
    let map = frame.arena.map;
    let approach = map.return_approach(rider, at);
    let offset = (approach - rider.pos).with_y(0.);
    let Some(direction) = offset.try_normalize() else {
        return fallback;
    };
    // A jockey in cover should see the opening rather than a wall at arm's length.
    if map
        .trace(rider.eye(), direction * offset.length().min(3.), 0., 0.)
        .is_some()
    {
        return fallback;
    }
    direction.x.atan2(direction.z)
}

/// The pages that say whose Keep is open now: presence is looked for only
/// while one of them is open.
fn presence_page(page: Page) -> bool {
    matches!(page, Page::Join | Page::Keeps | Page::Friends)
}

fn mouse_binding(button: MouseButton) -> Option<&'static str> {
    match button {
        MouseButton::Left => Some("MouseLeft"),
        MouseButton::Right => Some("MouseRight"),
        MouseButton::Middle => Some("MouseMiddle"),
        MouseButton::Back => Some("MouseBack"),
        MouseButton::Forward => Some("MouseForward"),
        MouseButton::Other(_) => None,
    }
}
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
    Local(Box<Offline>),
    Playback(viewer::Viewer),
    Exhibition(scene::Opening),
    Lan {
        host: Option<Box<DesktopHost>>,
        client: Option<Client>,
    },
    Search(Browse),
}
impl Link {
    fn recording(&self) -> Option<(&std::path::Path, Option<&str>)> {
        match self {
            Self::Local(local) => Some((&local.runner.path, local.runner.recording_error())),
            Self::Lan {
                host: Some(host), ..
            } => Some((&host.recording_path, host.recording_error.as_deref())),
            _ => None,
        }
    }
    fn recorder(&mut self) -> Option<&mut peck_session::Runner> {
        match self {
            Self::Local(local) => Some(&mut local.runner),
            _ => None,
        }
    }
    /// The recording this link is making, with the card it starts with: a
    /// hosted room's is a LAN match whatever its bots.
    fn start_card(&self) -> Option<(PathBuf, replay_files::ReplayMeta)> {
        let (path, error) = self.recording()?;
        if error.is_some() {
            return None;
        }
        let meta = match self {
            Self::Local(local) => local_card(&local.runner.game),
            Self::Lan {
                host: Some(host), ..
            } => replay_files::ReplayMeta {
                kind: Some(viewer::ReplayKind::Lan),
                mode: Some(peck_session::public_rooms::mode_label(&host.rules).to_owned()),
                arena: Some(host.rules.map.title().to_owned()),
                date: replay_files::unix_now(),
                ..Default::default()
            },
            _ => return None,
        };
        Some((path.to_owned(), meta))
    }
}

/// The card a recording on this machine starts with.
fn local_card(game: &peck_session::Game) -> replay_files::ReplayMeta {
    use viewer::ReplayKind;
    replay_files::ReplayMeta {
        kind: Some(if game.is_target_practice() {
            ReplayKind::TargetPractice
        } else if game.is_practice() {
            ReplayKind::Practice
        } else {
            ReplayKind::Solo
        }),
        mode: viewer::mode_name(game),
        arena: Some(game.arena().title().to_owned()),
        date: replay_files::unix_now(),
        ..Default::default()
    }
}

/// Note how a match went on its recording's card.
fn save_result(
    card: Option<(PathBuf, replay_files::ReplayMeta)>,
    result: replay_files::ReplayResult,
    names: std::collections::BTreeMap<u64, String>,
) {
    let Some((path, fallback)) = card else {
        return;
    };
    if let Err(error) = replay_files::update_meta(
        &path,
        || fallback,
        |meta| {
            meta.result = Some(result);
            meta.names.extend(names);
        },
    ) {
        crate::diag!("replays: couldn’t note the result: {error}");
    }
}
struct GameApp {
    display: Option<gpu::Display>,
    accessibility_events: Option<EventLoopProxy<AccessibilityEvent>>,
    sound: Option<sound::Sound>,
    /// Inside a `choose`: nested and automatic choices make no menu sound.
    choosing: bool,
    ui_sounds: ui_sound::UiSounds,
    captions: sound::Captions,
    link: Option<Link>,
    page: Page,
    settings: Settings,
    alt_down: bool,
    lost_focus: Option<Instant>,
    focus_pause: bool,
    occluded: bool,
    zero_window_size: bool,
    before_settings: Page,
    controls: controls::RideControls,
    gamepad: Option<gamepad::Pad>,
    phone_active: bool,
    pad_controls: controls::RideControls,
    pad_drive: glam::Vec2,
    pad_look: glam::Vec2,
    aim_assist: aim_assist::Assist,
    steering: steering::Steering,
    /// Mouse wheel travel toward the next weapon cycle.
    wheel: f32,
    empty_wheel_until: f32,
    /// The Gallery run last saved, as (retries, finish tick).
    gallery_recorded: Option<(u16, u32)>,
    /// Runs, hits and rockfalls broken last frame, to ring for new ones.
    gallery_heard: Option<(u16, u16, u8)>,
    pad_sample: Option<gamepad::StickSample>,
    pad_navigation: Vec<egui::Event>,
    /// Pad presses for the on-screen keyboard, for the next frame.
    pad_keys: Vec<ui::pad_keyboard::PadPress>,
    binding: Option<BindingEdit>,
    binding_note: Option<&'static str>,
    /// The gamepad action waiting for a button on the Controls page.
    pad_binding: Option<usize>,
    /// What the last gamepad binding did.
    pad_note: Option<String>,
    guide_return: Page,
    /// Where the service record goes back to.
    record_return: Page,
    /// The opening was started from Settings, so leaving it goes back there.
    opening_from_settings: bool,
    grid_ticks: u16,
    pending_scene: Option<Choice>,
    pickup_track: pickups::Track,
    yaw: f32,
    pitch: f32,
    status: String,
    profile_warning: String,
    result_save_pending: bool,
    address: String,
    host_invite: Option<(String, String)>,
    animation_clock: f32,
    /// Invites, friend requests and "added you" already chimed for, and
    /// when the newest came (seconds since `notice_clock`).
    notice_chimes: sound::NoticeChimes,
    notice_clock: Instant,
    camera_notice_until: f32,
    lan_shot: Option<(Weapon, f32)>,
    last: Instant,
    ui_repaint_at: Option<Instant>,
    accum: f64,
    last_gate: u8,
    gate_visit: ui::GateVisit,
    spring_return: spring_return::SpringReturn,
    wall_wedge: wall_wedge::WallWedge,
    /// Whether the last riding tick held forward (for the wall-wedge cue).
    held_forward: bool,
    rumble: rumble::Watch,
    /// Extra local players (split-screen), each a guest in the LAN room.
    guests: Vec<guest::Guest>,
    /// Open controls sheets, indexed by the guest's stable seat.
    guest_sheets: [Option<ui::GuestSheet>; MAX_GUESTS],
    guest_controls_dirty: bool,
    /// When a couch rider last joined mid-match to wait for the next one:
    /// player 1's part says so for a few seconds.
    couch_note: Option<Instant>,
    /// How this window reached its LAN room, so extra players can follow.
    lan_door: Option<guest::Door>,
    /// The room this window last joined as a guest, and the key it used.
    last_room: Option<rejoin::LastRoom>,
    /// After the link to it dropped: the Join page's Rejoin, for a minute.
    rejoin: Option<rejoin::Rejoin>,
    /// Hosting: the latest news of the room's seats, and when it came.
    room_news: Option<(String, Instant)>,
    circuit_map: ui::CircuitMapView,
    prior_course_best: ui::CourseBest,
    /// The ghost of your best run on the course you're riding.
    ghosts: ghost::Ghosts,
    ghost_line: ui::GhostLine,
    /// Riding the daily gorge of this day.
    daily: Option<u64>,
    previous_range_best: u32,
    practice_pace: practice_pace::Pace,
    debug: bool,
    mode: Choice,
    initial: Option<Choice>,
    exit: bool,
    aligned: bool,
    spawn_tick: u32,
    last_seen: LastSeen,
    cup_peak: f32,
    cup_rewards: u16,
    /// Fastest ground speed this match, from the rider's own snapshots.
    match_peak: f32,
    /// What the finished match did to the rider's XP.
    xp_report: Option<progression::Report>,
    /// The course run last paid, as (run number, finish tick).
    course_awarded: Option<(u16, u32)>,
    /// The week's challenges previewed while riding, and their chips.
    live_challenges: challenge_live::LiveChallenges,
    xp_shown: Option<Instant>,
    from_cup: bool,
    saved_replays: Vec<viewer::SavedReplay>,
    replay_scan: Option<std::sync::mpsc::Receiver<viewer::ScanItem>>,
    /// Recordings in the library's folder that don't open.
    replay_unreadable: Option<replay_files::Unreadable>,
    /// The scan has listed every recording; it may still be working out
    /// older recordings' cards.
    replay_listed: bool,
    /// The recording whose replay card has been written.
    noted_recording: Option<PathBuf>,
    /// Replays' Clips and photos tab.
    media: saved_media::Gallery,
    /// A clip being written on a worker thread.
    clip_saving: Option<std::sync::mpsc::Receiver<std::result::Result<PathBuf, String>>>,
    replay_path: String,
    pending_recording: Option<PathBuf>,
    replay_from_library: bool,
    finale: finale::Finale,
    /// `PECK_QA_SPEED=<n>` runs the simulation n times faster, to reach a match ending in a
    /// capture session. Unset, the game runs at its own pace.
    qa_speed: f64,
    /// Runs while a living menu backdrop is on screen.
    backdrop_clock: f32,
    /// The Basic training session being ridden, if any.
    training: Option<basic_training::Training>,
    /// A heat or skirmish waiting on the training offer.
    training_offer: Option<Choice>,
    /// The skirmish under way came from Home's Ride: the standard rules,
    /// speed kills, whatever the house rules say. A rematch keeps it.
    standard_ride: bool,
    /// After a Ride: the results card's line on where the ramp goes next.
    next_ride: Option<String>,
    /// Where training leads when it ends: the heat or skirmish it was offered before.
    training_after: Option<Choice>,
    /// The XP a first finish paid, for the completion card.
    training_award: Option<(u32, u32)>,
    /// The optional My Signet account: sign-in, contacts, invites.
    account: account::Account,
    /// The player's relays (Settings → Relays), and what's typed to add one.
    relays: relays::Relays,
    relay_input: String,
    /// The bunker:// link being pasted on the My Signet page. It holds a
    /// secret: cleared as soon as it is used or the page is left.
    bunker_input: String,
    /// Where Back goes from the Relays page.
    before_relays: Page,
    /// Where Back goes from the Account and Contacts pages.
    before_account: Page,
    /// The lobby's contact picker is open.
    invite_picker: bool,
    /// Verified persona names of the room's riders, by rider id (this
    /// player's own among them), and the personas they were checked from.
    roster_names: std::collections::BTreeMap<u64, String>,
    /// The names guests of this room typed for themselves, by rider id.
    typed_names: std::collections::BTreeMap<u64, String>,
    roster_checked: std::collections::BTreeMap<u64, peck_session::PeerPersona>,
    roster_at: Option<Instant>,
    /// A guest's packets lost lately, for the connection glyph.
    loss_window: ui::LossWindow,
    /// This match's riders went in the played-with book.
    played_recorded: bool,
    /// Friends, My Keeps and this player's own Keep passes.
    social: social::Social,
    /// "Check for new versions": once a session, only while it is on.
    update_check: update::Check,
    /// QA: `PECK_INPUT_SCRIPT` drives player 1 and takes pictures on events.
    script: Option<autopilot::Script>,
    /// Sound follows the output device (see `audio_follow`).
    audio_follow: audio_follow::Follow<sound::Sound>,
    /// "Audio moved to …", and when it came (seconds on `notice_clock`).
    audio_notice: Option<(String, f32)>,
    /// The last session crashed: its report, until the notice is dismissed.
    crash_notice: Option<PathBuf>,
    /// When the graphics device was last rebuilt after a fault.
    gpu_restarted: Option<Instant>,
    /// The status line last kept for a crash report.
    status_kept: String,
}
impl GameApp {
    fn new() -> Self {
        let (mut settings, profile_warning) = profile::load(&data_dir());
        let script = autopilot::Script::from_env(&data_dir());
        if script.is_some() {
            // A scripted run is a test run: always muted.
            settings.master_volume = 0.;
        }
        let relay_lists = relays::Relays::load(&data_dir());
        let args: Vec<_> = std::env::args_os().collect();
        let initial = match args.get(1).and_then(|arg| arg.to_str()) {
            Some("--practice") => Some(Choice::Practice),
            Some("--target-practice") => Some(Choice::TargetPractice),
            Some("--gallery") => Some(Choice::Gallery),
            Some("--gorge") => Some(Choice::GorgeRun),
            Some("--narrows") => Some(Choice::Narrows),
            Some("--daily") => Some(Choice::DailyGorge),
            Some("--skirmish") => Some(Choice::Bots),
            Some("--ride") => Some(Choice::Ride),
            // The old switch for the big Coop now rides the Coop that
            // replaced it.
            Some("--ride-xl") => {
                settings.map = ArenaId::CoopOval;
                Some(Choice::Ride)
            }
            Some("--host") => Some(Choice::Host),
            Some("--replay") => Some(Choice::OpenRecording),
            // My Signet's sign-in callback: open on the Account page.
            Some(link) if account::is_signin_link(link) => Some(Choice::Account),
            // A pass to a friend's Keep, or a friend link.
            Some(link) if keeps::is_pass_link(link) => Some(Choice::Address),
            Some(link) if account::is_friend_link(link) => Some(Choice::OpenFriendLink),
            Some("--join") => Some(if args.len() >= 3 {
                Choice::Address
            } else {
                Choice::QuickJoin
            }),
            _ => None,
        };
        let launched_link = matches!(initial, Some(Choice::Address | Choice::OpenFriendLink))
            && args.len() == 2
            && args[1]
                .to_str()
                .is_some_and(|a| keeps::is_pass_link(a) || account::is_friend_link(a));
        let address = if launched_link {
            args[1].to_string_lossy().into_owned()
        } else if initial == Some(Choice::Address) {
            args.iter()
                .skip(2)
                .map(|arg| arg.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            String::new()
        };
        let pending_recording = if initial == Some(Choice::OpenRecording) {
            args.get(2).map(PathBuf::from)
        } else {
            None
        };
        Self {
            display: None,
            accessibility_events: None,
            sound: None,
            choosing: false,
            ui_sounds: Default::default(),
            captions: Default::default(),
            link: None,
            page: Page::Home,
            settings,
            alt_down: false,
            lost_focus: None,
            focus_pause: false,
            occluded: false,
            zero_window_size: false,
            before_settings: Page::Home,
            controls: Default::default(),
            gamepad: None,
            phone_active: false,
            pad_controls: Default::default(),
            pad_drive: glam::Vec2::ZERO,
            pad_look: glam::Vec2::ZERO,
            aim_assist: Default::default(),
            steering: Default::default(),
            wheel: 0.,
            empty_wheel_until: 0.,
            gallery_recorded: None,
            gallery_heard: None,
            pad_sample: None,
            pad_navigation: Vec::new(),
            pad_keys: Vec::new(),
            binding: None,
            binding_note: None,
            pad_binding: None,
            pad_note: None,
            guide_return: Page::Home,
            record_return: Page::Home,
            opening_from_settings: false,
            grid_ticks: 0,
            pending_scene: None,
            pickup_track: Default::default(),
            yaw: 0.,
            pitch: 0.,
            status: String::new(),
            profile_warning,
            result_save_pending: false,
            address,
            host_invite: None,
            animation_clock: 0.,
            notice_chimes: Default::default(),
            notice_clock: Instant::now(),
            camera_notice_until: 0.,
            lan_shot: None,
            last: Instant::now(),
            ui_repaint_at: None,
            accum: 0.,
            last_gate: 0,
            gate_visit: Default::default(),
            spring_return: Default::default(),
            wall_wedge: Default::default(),
            held_forward: false,
            rumble: Default::default(),
            guests: Vec::new(),
            guest_sheets: Default::default(),
            guest_controls_dirty: false,
            couch_note: None,
            lan_door: None,
            last_room: None,
            rejoin: None,
            room_news: None,
            circuit_map: Default::default(),
            prior_course_best: Default::default(),
            ghosts: Default::default(),
            ghost_line: Default::default(),
            daily: None,
            previous_range_best: 0,
            practice_pace: Default::default(),
            debug: false,
            mode: Choice::Practice,
            initial,
            exit: false,
            aligned: false,
            spawn_tick: 0,
            last_seen: LastSeen::default(),
            cup_peak: 0.,
            cup_rewards: 0,
            match_peak: 0.,
            xp_report: None,
            course_awarded: None,
            live_challenges: Default::default(),
            xp_shown: None,
            from_cup: false,
            saved_replays: Vec::new(),
            replay_scan: None,
            replay_unreadable: None,
            replay_listed: false,
            noted_recording: None,
            media: Default::default(),
            clip_saving: None,
            replay_path: String::new(),
            pending_recording,
            replay_from_library: false,
            finale: Default::default(),
            qa_speed: std::env::var("PECK_QA_SPEED")
                .ok()
                .and_then(|text| text.parse().ok())
                .map_or(1., |speed: f64| speed.clamp(1., 60.)),
            backdrop_clock: 0.,
            training: None,
            training_offer: None,
            standard_ride: false,
            next_ride: None,
            training_after: None,
            training_award: None,
            account: open_account(&relay_lists),
            relays: relay_lists,
            relay_input: String::new(),
            bunker_input: String::new(),
            before_relays: Page::Home,
            before_account: Page::Home,
            invite_picker: false,
            roster_names: Default::default(),
            typed_names: Default::default(),
            roster_checked: Default::default(),
            roster_at: None,
            loss_window: Default::default(),
            played_recorded: false,
            social: social::Social::open(&data_dir()),
            update_check: Default::default(),
            script,
            audio_follow: Default::default(),
            audio_notice: None,
            crash_notice: crash::unclean_exit(&data_dir()),
            gpu_restarted: None,
            status_kept: String::new(),
        }
    }
    /// Sound follows the output device: reopen it on a stream error, a new
    /// default device, or a device where there was none, with a quiet notice.
    fn follow_audio(&mut self) {
        let now = self.notice_clock.elapsed().as_secs_f64();
        let riding = self.page == Page::Play;
        let mut probe = || {
            use cpal::traits::{DeviceTrait, HostTrait};
            cpal::default_host()
                .default_output_device()
                .map(|d| d.name().unwrap_or_default())
        };
        let moved = self.audio_follow.step(
            now,
            riding,
            &mut self.sound,
            &mut probe,
            &mut sound::Sound::open,
        );
        if let Some(moved) = moved {
            let notice = moved.notice();
            crate::diag!("audio: {notice}");
            self.audio_notice = Some((notice, now as f32));
            self.request_redraw();
        }
    }
    /// What a crash report says about where the game is: the page, the kind
    /// of link (never its code or pass), the graphics settings, and the
    /// status line when it changes.
    fn keep_crash_context(&mut self) {
        let link = match &self.link {
            None => "none",
            Some(Link::Local(_)) => "local",
            Some(Link::Playback(_)) => "replay",
            Some(Link::Lan { host: Some(h), .. }) if h.online.is_some() => "internet room, hosting",
            Some(Link::Lan { host: Some(_), .. }) => "LAN room, hosting",
            Some(Link::Lan { .. }) => "room, guest",
            Some(Link::Exhibition(_)) => "exhibition",
            Some(Link::Search(_)) => "room search",
        };
        crash::set_place(&format!("{:?}", self.page), link);
        let s = &self.settings;
        crash::set_graphics(format!(
            "{} · texture {} · shadows {} · effects {} · detail {} · scale {:.2}{} · antialias {} · cap {}",
            ui::GraphicsPreset::name_of(s),
            s.texture,
            s.shadows,
            s.effects,
            s.detail,
            s.scale,
            if s.dynamic { " dynamic" } else { "" },
            s.antialias,
            s.cap
        ));
        if self.status != self.status_kept {
            self.status_kept.clone_from(&self.status);
            if !self.status.is_empty() {
                crash::keep(&format!("status: {}", self.status));
            }
        }
    }
    /// The graphics device was lost, or reported an error nothing caught:
    /// write the report, then offer Restart (a new device, the match carries
    /// on) or Quit.
    fn gpu_fault(&mut self, ev: &ActiveEventLoop, fault: String) {
        crate::diag!("graphics: {fault}");
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let written = crash::write(&data_dir(), "graphics device", &fault, &backtrace);
        let file = match &written {
            Ok(path) => format!("A report was saved to\n{}", path.display()),
            Err(e) => format!("The report couldn’t be saved: {e}"),
        };
        // A second fault soon after a restart: restarting didn't help.
        let again = self
            .gpu_restarted
            .is_some_and(|at| at.elapsed() < std::time::Duration::from_secs(60));
        let restart = crash::ask_restart(
            "Pecking Order: the graphics device was reset",
            &format!(
                "The graphics device was reset or stopped responding.\n\nRestart the graphics to carry on, or quit.\n\n{file}"
            ),
        )
        .unwrap_or(!again);
        if !restart {
            self.save();
            self.exit = true;
            ev.exit();
            return;
        }
        let Some(old) = self.display.take() else {
            return;
        };
        let window = old.window.clone();
        // The old device and surface go before the new ones are made.
        drop(old);
        match gpu::Display::new(window, &mut self.settings) {
            Ok(mut d) => {
                if let Some(proxy) = self.accessibility_events.clone() {
                    d.state.init_accesskit(ev, &d.window, proxy);
                }
                self.display = Some(d);
                self.gpu_restarted = Some(Instant::now());
                self.status =
                    "The graphics device was reset. The game restarted its graphics.".into();
                self.request_redraw();
            }
            Err(e) => {
                crate::diag!("graphics: couldn’t restart ({e})");
                self.status = format!("The graphics couldn’t restart. {e}");
                self.save();
                ev.exit();
            }
        }
    }
    fn set_page(&mut self, page: Page) {
        let changed = self.page != page;
        if changed && self.page == Page::Account {
            // A pasted bunker:// holds a secret: it doesn't outlive the page.
            self.bunker_input.clear();
        }
        if self.page == Page::Garage && page != Page::Garage {
            self.settings.inspection = ui::Inspection::Full;
            self.settings.end_preview();
        }
        if changed && let Some(d) = &self.display {
            egui::Popup::close_all(&d.ctx);
            d.ctx.memory_mut(|memory| {
                if let Some(id) = memory.focused() {
                    memory.surrender_focus(id);
                }
            });
        }
        self.host_invite = match (&self.link, page) {
            (
                Some(Link::Lan {
                    host: Some(host), ..
                }),
                Page::Pause | Page::Waiting,
            ) => host.invitation(),
            _ => None,
        };
        self.binding = None;
        self.binding_note = None;
        self.pad_binding = None;
        self.pad_note = None;
        if page != Page::HostSelect {
            // "Host a public room" lists only the room set up from it.
            self.social.public.list_next = false;
        }
        if changed && presence_page(page) && !presence_page(self.page) {
            // Their rows say whose Keep is open: the list as saved now.
            self.social.keeps = keeps::load(&data_dir());
        }
        self.page = page;
        if page != Page::Results {
            self.finale.clear();
        }
        if page == Page::Play {
            self.focus_pause = false;
        }
        self.controls = Default::default();
        self.clear_pad_controls();
        self.sync_cursor();
        if changed {
            self.request_redraw();
        }
    }
    /// Cut from the last tick of a match to the replay of its deciding frag and the podium,
    /// or straight to the results when there is nothing to stage.
    fn begin_finale(&mut self) {
        let standings: Vec<_> = {
            let mut rows: Vec<_> = self
                .view()
                .map(|v| v.scores.values().copied().collect())
                .unwrap_or_default();
            rows.sort_by_key(|row: &ScoreEntry| (std::cmp::Reverse(row.frags), row.id));
            rows
        };
        let mut latest = self.view().and_then(|v| v.latest.clone());
        if let (Some(Link::Local(o)), Some(frame)) = (&self.link, &mut latest) {
            frame.cake = o.runner.game.cake_view();
        }
        let name = |id: u64, rider: u8| ui::rider_name(&standings, id, rider);
        self.finale.begin(&finale::End {
            standings: &standings,
            latest: latest.as_ref(),
            own: latest.as_ref().map_or(0, |s| s.id),
            heat: self.mode == Choice::Heat,
            reduced: self.settings.accessibility.reduce_motion,
            name: &name,
        });
        self.set_page(Page::Results);
    }
    fn riding_input(&self) -> bool {
        self.page == Page::Play && self.lost_focus.is_none()
    }
    fn drawable(&self) -> bool {
        !self.occluded && !self.zero_window_size
    }
    fn request_redraw(&self) {
        if self.drawable()
            && let Some(display) = &self.display
        {
            display.window.request_redraw();
        }
    }
    /// Medium and above keep the Home and Results backdrops running; Low and below hold a
    /// still frame to save power. Reduced camera motion also holds it still.
    fn living_backdrop(&self) -> bool {
        self.settings.detail >= 1
            && !self.settings.accessibility.reduce_motion
            && self.display.as_ref().is_some_and(|d| d.scene.is_some())
            && self.pending_scene.is_none()
            && match self.page {
                Page::Home => true,
                Page::Results => self.finale.stage() != finale::Stage::Idle,
                _ => false,
            }
    }
    fn still_menu(&self) -> bool {
        if self.living_backdrop() || (self.page == Page::Results && self.finale.animating(false)) {
            return false;
        }
        self.pending_scene.is_none()
            && (matches!(
                self.page,
                Page::Home | Page::FieldGuide | Page::Courses | Page::Join | Page::ServiceRecord
            ) || (self.page == Page::ReplayLibrary && self.replay_scan.is_none())
                || matches!(&self.link, Some(Link::Playback(viewer)) if viewer.resting())
                || (matches!(self.link, None | Some(Link::Local(_)))
                    && matches!(
                        self.page,
                        Page::Pause
                            | Page::Settings
                            | Page::Controls
                            | Page::Accessibility
                            | Page::Advanced
                            | Page::Results
                            | Page::TargetResults
                            | Page::TrainingDone
                            | Page::Lap
                    )))
    }
    fn sync_cursor(&self) {
        if let Some(d) = &self.display {
            let w = &d.window;
            if self.riding_input() {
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
    /// Chime once for each new invite, friend request or "added you", and
    /// say how long ago the newest came, for the in-play chip. While riding with
    /// Settings › Gameplay's pop-ups off, nothing chimes.
    fn notify(&mut self) -> f32 {
        let now = self.notice_clock.elapsed().as_secs_f32();
        let keys: Vec<String> = self
            .account
            .invites
            .iter()
            .map(|i| format!("invite:{}", i.id))
            .chain(
                self.account
                    .friend_hellos()
                    .into_iter()
                    .map(|h| format!("hello:{}", h.id)),
            )
            .chain(
                self.account
                    .added_you
                    .iter()
                    .map(|(persona, _)| format!("added:{persona}")),
            )
            .collect();
        let riding = matches!(self.page, Page::Play | Page::Intro | Page::Replay);
        let chime = !riding || self.settings.alerts_in_play;
        self.notice_chimes
            .note(keys.iter().map(String::as_str), now, chime);
        if self.notice_chimes.due(now)
            && let Some(sound) = &self.sound
        {
            sound.notice_chime(self.settings.effects_volume());
        }
        self.notice_chimes.age(now)
    }

    fn pause_after_focus_loss(&mut self, now: Instant) {
        if self.page == Page::Play
            && self
                .lost_focus
                .is_some_and(|at| now.saturating_duration_since(at).as_millis() >= 200)
        {
            self.set_page(Page::Pause);
            self.focus_pause = true;
        }
    }
    fn change_focus(&mut self, focused: bool, now: Instant) {
        // A script rides on whatever has the focus (a headless display
        // has no window manager to give it).
        if self.script.is_some() {
            return;
        }
        let was_focused = self.lost_focus.is_none();
        if focused {
            self.pause_after_focus_loss(now);
            self.lost_focus = None;
        } else {
            // Borderless fullscreen can cause a brief focus change.
            self.lost_focus.get_or_insert(now);
            self.controls = Default::default();
            self.clear_pad_controls();
            self.alt_down = false;
        }
        if focused != was_focused && matches!(self.link, Some(Link::Local(_))) {
            self.accum = 0.;
            self.last = now;
        }
        self.sync_cursor();
    }
    fn save(&mut self) {
        self.save_at(&data_dir());
    }

    fn save_at(&mut self, dir: &Path) {
        self.profile_warning = match profile::save(dir, &self.settings) {
            Ok(()) => {
                self.guest_controls_dirty = false;
                self.result_save_pending = false;
                String::new()
            }
            Err(error) => {
                // Keep the settled result pending even if replay clears the report.
                self.result_save_pending |= self.xp_report.is_some();
                format!("Couldn’t save your profile. {error}")
            }
        };
    }
    /// Act on a menu choice, with its cue: the start bell only for starting
    /// a match, an error cue if it can't be done. Choices made from inside
    /// another make no sound of their own.
    fn choose(&mut self, opt: Choice) -> Result<()> {
        if self.choosing {
            return self.choose_now(opt);
        }
        if let (Some(sound), Some(cue)) = (&self.sound, ui_sound::choice_cue(opt)) {
            sound.ui(cue, self.settings.effects_volume());
        }
        self.choosing = true;
        let result = self.choose_now(opt);
        self.choosing = false;
        if result.is_err()
            && let Some(sound) = &self.sound
        {
            sound.ui(sound_cues::UiCue::Error, self.settings.effects_volume());
        }
        result
    }
    /// A choice the game makes itself (a deferred start, the end of a
    /// match): no menu sound.
    fn choose_quietly(&mut self, opt: Choice) -> Result<()> {
        let was = std::mem::replace(&mut self.choosing, true);
        let result = self.choose_now(opt);
        self.choosing = was;
        result
    }
    fn choose_now(&mut self, opt: Choice) -> Result<()> {
        if opt == Choice::RetryHeat {
            // Ride the latest heat again from the total that preceded it.
            let id = self.settings.pick();
            if !self.settings.cup_unlocked(id) || !self.settings.cup_mut(id).retry_last() {
                return Ok(());
            }
            return self.choose(Choice::Heat);
        }
        self.status.clear();
        // A first heat or skirmish is met with the Basic training offer, once.
        if self.training_offer_due(opt) {
            self.training_offer = Some(opt);
            self.request_redraw();
            return Ok(());
        }
        if opt == Choice::OpenRecording && self.pending_recording.is_none() {
            let entry = self.replay_path.trim();
            let path = entry
                .strip_prefix('"')
                .and_then(|s| s.strip_suffix('"'))
                .unwrap_or(entry);
            if path.is_empty() {
                return Err("Enter a path to a .peck recording.".into());
            }
            self.pending_recording = Some(PathBuf::from(path));
        }
        if matches!(
            opt,
            Choice::Opening
                | Choice::Heat
                | Choice::BasicTraining
                | Choice::TrainingBegin
                | Choice::Practice
                | Choice::TargetPractice
                | Choice::Gallery
                | Choice::GorgeRun
                | Choice::Narrows
                | Choice::Ride
                | Choice::Bots
                | Choice::Host
                | Choice::Room(_)
                | Choice::Address
                | Choice::QuickJoin
                | Choice::Replay
                | Choice::ReplayDeath(_)
                | Choice::WatchRecording(_)
                | Choice::OpenRecording
        ) && let Some(display) = &mut self.display
            && display.scene.is_none()
        {
            display.retry_scene();
            self.pending_scene = Some(opt);
            return Ok(());
        }
        match opt {
            Choice::SkipFinale => self.finale.skip(),
            Choice::CancelSceneLoad => {
                self.pending_recording = None;
                if self.pending_scene.take() == Some(Choice::Opening)
                    && self.page == Page::Home
                    && !self.settings.seen_opening
                {
                    self.settings.seen_opening = true;
                    self.save();
                }
                self.request_redraw();
            }
            Choice::Opening => {
                self.opening_from_settings = self.page == Page::Settings;
                if self.page == Page::Settings {
                    self.save();
                }
                self.link = Some(Link::Exhibition(scene::Opening::new()?));
                self.reset();
                self.set_page(Page::Intro);
                if let Some(sound) = &self.sound {
                    sound.call(0, self.settings.race_calls_volume());
                }
            }
            Choice::Fullscreen => {
                if let Some(display) = &mut self.display {
                    let enabled = display.window.fullscreen().is_none();
                    display.set_display_mode(enabled, self.settings.monitor.as_deref());
                    self.settings.fullscreen = enabled;
                    self.save();
                }
            }
            Choice::CupCard => {
                if let Some(Link::Local(local)) = &mut self.link {
                    local.runner.flush()?;
                }
                self.link = None;
                self.from_cup = false;
                if self.page != Page::Cup && !self.settings.cup_unlocked(self.settings.pick()) {
                    self.settings.ladder.pick = 0;
                }
                self.set_page(Page::Cup);
            }
            // Rewritten to `Heat` at the top of `choose`.
            Choice::RetryHeat => {}
            Choice::FieldGuide => {
                self.guide_return = self.page;
                self.set_page(Page::FieldGuide);
            }
            Choice::LeaveFieldGuide => self.set_page(self.guide_return),
            Choice::ServiceRecord => {
                self.record_return = self.page;
                self.set_page(Page::ServiceRecord);
            }
            Choice::LeaveServiceRecord => self.set_page(self.record_return),
            Choice::Courses => self.set_page(Page::Courses),
            Choice::PickCourse(pick) => {
                if pick == self.settings.course_pick && self.page == Page::Courses {
                    return self.choose(Choice::RideCourse);
                }
                self.settings.course_pick = pick;
                self.save();
            }
            Choice::RideCourse => {
                let course = ui::courses::Course::from_pick(self.settings.course_pick);
                return self.choose(course.choice());
            }
            Choice::DailyBoard(on) => self.account.set_daily_board(on),
            Choice::RideDailyAgainst(row) => {
                let day = ghost::today();
                let Some((name, rival)) = self.account.daily_ghost(day, usize::from(row)) else {
                    self.status = "That ghost isn't here any more.".into();
                    return Ok(());
                };
                self.choose(Choice::DailyGorge)?;
                self.ghosts.set_rival(ghost::daily_key(day), name, rival);
            }
            Choice::SetCourseLevel(k) | Choice::SetCourseTwist(k) => {
                use peck_session::gallery::{Level, RunTwist};
                let setup = &mut self.settings.course_setup;
                if matches!(opt, Choice::SetCourseLevel(_)) {
                    setup.level = Level::ALL[usize::from(k).min(Level::ALL.len() - 1)];
                } else {
                    setup.twist = RunTwist::ALL[usize::from(k).min(RunTwist::ALL.len() - 1)];
                }
                self.save();
            }
            Choice::Heat => {
                let id = self.settings.pick();
                if !self.settings.cup_unlocked(id) {
                    return Err("Earn bronze in the previous Cup to open this one.".into());
                }
                let local = Offline::new(self.settings.cup_at(id).rules(cup::def(id)))?;
                self.link = Some(Link::Local(Box::new(local)));
                self.mode = opt;
                self.cup_rewards = 0;
                self.reset();
                self.grid_ticks = GRID_TICKS;
                self.set_page(Page::Play);
            }
            Choice::SelectSkirmish => {
                self.standard_ride = false;
                self.set_page(Page::SkirmishSelect)
            }
            Choice::Ride => {
                self.standard_ride = true;
                self.choose(Choice::Bots)?;
            }
            Choice::SelectHost => self.set_page(Page::HostSelect),
            Choice::Practice | Choice::Bots => {
                self.from_cup = self.page == Page::Cup
                    || (self.page == Page::FieldGuide && self.guide_return == Page::Cup)
                    || (self.page == Page::Lap && self.from_cup);
                if opt == Choice::Bots {
                    self.save();
                }
                self.next_ride = None;
                // Ride from Home: a newcomer meets a few Rookies first.
                let (field_bots, difficulty) = if self.standard_ride {
                    self.settings.ride_field()
                } else {
                    (self.settings.bots, self.settings.difficulty)
                };
                // Couch riders on this machine take a bot's place each.
                let couch = if opt == Choice::Bots {
                    self.guests
                        .iter()
                        .filter(|g| g.local_id().is_some())
                        .count() as u8
                } else {
                    0
                };
                let rules = Rules {
                    map: self.settings.map,
                    difficulty,
                    practice: opt == Choice::Practice,
                    bots: if opt == Choice::Bots {
                        field_bots.saturating_sub(couch)
                    } else {
                        0
                    },
                    seats: 16,
                    // Team Frag is an Arena skirmish mode; practice stays solo.
                    // Ride from Home is always the standard: speed kills.
                    mode: if opt == Choice::Bots && !self.standard_ride {
                        self.settings.skirmish_mode
                    } else {
                        peck_session::Mode::FreeForAll
                    },
                    twists: if opt == Choice::Bots && self.standard_ride {
                        peck_session::Twists::STANDARD
                    } else if opt == Choice::Bots {
                        self.settings.twists
                    } else {
                        Default::default()
                    },
                };
                let mut offline = Offline::new(rules)?;
                if opt == Choice::Bots {
                    // Couch riders come along to the new match.
                    for g in &mut self.guests {
                        if let Some(rider) = g.local_id() {
                            g.reset_local();
                            offline.join(rider)?;
                        }
                    }
                }
                self.link = Some(Link::Local(Box::new(offline)));
                if opt == Choice::Practice {
                    self.prior_course_best = ui::CourseBest {
                        ticks: self.settings.best_lap,
                        splits: self.settings.best_splits,
                    };
                }
                self.mode = opt;
                self.reset();
                if opt == Choice::Bots {
                    self.grid_ticks = GRID_TICKS;
                }
                self.set_page(Page::Play);
            }
            Choice::BasicTraining | Choice::TrainingBegin => {
                self.training_after = if opt == Choice::TrainingBegin {
                    self.settings.training.offered = true;
                    self.save();
                    self.training_offer.take()
                } else if self.page == Page::TrainingDone {
                    self.training_after
                } else {
                    None
                };
                self.training_offer = None;
                self.start_training_match()?;
                self.training = Some(basic_training::Training::new());
                self.training_award = None;
                self.from_cup = false;
                self.mode = Choice::BasicTraining;
                self.reset();
                self.set_page(Page::Play);
            }
            Choice::TrainingSkip => {
                self.settings.training.offered = true;
                self.save();
                if let Some(pending) = self.training_offer.take() {
                    self.choose(pending)?;
                }
            }
            Choice::SkipTrainingStep => {
                let frame = self.view().and_then(|v| v.latest.clone());
                if let (Some(frame), Some(training)) = (frame, self.training.as_mut())
                    && training.skip(&frame)
                {
                    if training.is_complete() {
                        self.finish_training();
                    } else {
                        self.set_page(Page::Play);
                    }
                }
            }
            Choice::TrainingContinue => {
                let after = self.training_after.take();
                self.training = None;
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                self.choose(after.unwrap_or(Choice::CupCard))?;
            }
            Choice::LeaveTraining => {
                let after = self.training_after.take();
                self.training = None;
                // Left mid-session from the Ride's offer: on to that Ride,
                // which the pause button names. The finished card's Escape
                // still goes Home; its Start button is the way on.
                let ride = after == Some(Choice::Bots)
                    && self.standard_ride
                    && self.page != Page::TrainingDone;
                if ride && let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                self.choose(match after {
                    Some(Choice::Heat) => Choice::CupCard,
                    Some(Choice::Bots) if ride => Choice::Bots,
                    Some(Choice::Bots) if self.standard_ride => Choice::Home,
                    Some(Choice::Bots) => Choice::SelectSkirmish,
                    _ => Choice::Home,
                })?;
            }
            Choice::TargetPractice => {
                self.link = Some(Link::Local(Box::new(Offline::new(
                    Rules::target_practice(),
                )?)));
                self.mode = opt;
                self.previous_range_best = self.settings.best_range_ticks;
                self.reset();
                self.set_page(Page::Play);
            }
            Choice::DailyGorge => {
                let day = ghost::today();
                self.daily = Some(day);
                // Your own ghost, unless Ride against puts a friend's in.
                self.ghosts.clear_rival();
                let (map, _) = ghost::daily(day);
                return self.choose(if map == peck_session::ArenaId::Narrows {
                    Choice::Narrows
                } else {
                    Choice::GorgeRun
                });
            }
            Choice::Gallery | Choice::GorgeRun | Choice::Narrows => {
                let map = match opt {
                    Choice::GorgeRun => peck_session::ArenaId::GorgeRun,
                    Choice::Narrows => peck_session::ArenaId::Narrows,
                    _ => peck_session::ArenaId::Gallery,
                };
                // The daily gorge holds only on its own course.
                let daily = self
                    .daily
                    .map(ghost::daily)
                    .filter(|(daily_map, _)| *daily_map == map);
                if daily.is_none() {
                    self.daily = None;
                }
                let mut rules = Rules::course(map);
                rules.difficulty = daily.map_or(self.settings.course_setup, |(_, s)| s).byte();
                let mut offline = Offline::new(rules)?;
                // Couch riders come along to the new run.
                for g in &mut self.guests {
                    if let Some(rider) = g.local_id() {
                        g.reset_local();
                        offline.join(rider)?;
                    }
                }
                self.link = Some(Link::Local(Box::new(offline)));
                self.mode = opt;
                self.gallery_recorded = None;
                self.reset();
                self.set_page(Page::Play);
            }
            Choice::RetryCourse => {
                self.set_page(Page::Play);
                self.reset_training_aim();
                self.controls.set(9, true);
                self.controls.set(9, false);
            }
            Choice::LeaveTargetPractice => {
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                // Couch riders wait on the Courses page for the next run.
                self.daily = None;
                self.link = None;
                self.set_page(Page::Courses);
            }
            Choice::Host => {
                self.save();
                if self.settings.lan_online && !self.account.online_allowed() {
                    self.status = "Sign in with My Signet to open an internet room.".into();
                    return self.choose(Choice::Account);
                }
                self.invite_picker = false;
                self.played_recorded = false;
                self.social.new_room();
                // Hosting: no room of someone else's to go back to.
                self.last_room = None;
                self.rejoin = None;
                self.room_news = None;
                let mut host = DesktopHost::open_as(
                    &data_dir(),
                    self.room_rules(),
                    134,
                    self.settings.lan_online,
                    self.account.identity_for_play(),
                    Some(self.social.passes.clone()),
                )?;
                // "Host a public room" from Quick play: list it at once.
                if std::mem::take(&mut self.social.public.list_next) {
                    host.list_publicly(true);
                }
                self.link = Some(Link::Lan {
                    host: Some(Box::new(host)),
                    client: None,
                });
                self.mode = opt;
                self.reset();
                self.set_page(Page::Waiting);
            }
            Choice::StartGrid => {
                if let Some(Link::Lan {
                    host: Some(host), ..
                }) = &mut self.link
                {
                    host.start_grid();
                }
            }
            Choice::RemoveRider(id) | Choice::BlockRider(id) => {
                if let Some(Link::Lan { host: Some(h), .. }) = &self.link
                    && !self.own_seats().contains(&id)
                {
                    h.remove(id, matches!(opt, Choice::BlockRider(_)));
                }
            }
            Choice::Browse | Choice::QuickJoin => {
                self.set_page(Page::Join);
                self.link = None;
                self.link = Some(Link::Search(self.browse()?));
                self.mode = opt;
                self.reset();
            }
            Choice::Room(addr) => {
                let (client, last) =
                    match &self.link {
                        Some(Link::Search(search)) => (
                            search.join(addr),
                            search.rooms.iter().find(|r| r.addr == addr).map(|r| {
                                rejoin::LastRoom {
                                    door: rejoin::Door::Dial(r.addr, r.token.clone()),
                                    identity: Some(search.identity().clone()),
                                }
                            }),
                        ),
                        // A friend's room on this network, from the Friends page:
                        // as heard by the presence look.
                        _ => self
                            .social
                            .presence
                            .lan_rooms()
                            .into_iter()
                            .find(|(_, r)| r.addr == addr && r.player_count < r.max_players)
                            .map(|(_, r)| {
                                let me = self.play_identity();
                                let client = peck_session::Client::dial_as(
                                    &data_dir(),
                                    r.addr,
                                    &r.token,
                                    Some(&me),
                                );
                                let last = rejoin::LastRoom {
                                    door: rejoin::Door::Dial(r.addr, r.token.clone()),
                                    identity: Some(me),
                                };
                                (Some(client), Some(last))
                            })
                            .unwrap_or((None, None)),
                    };
                let client = client
                    .ok_or("That room is full or has left the network")?
                    .with_character(self.character())
                    .with_reconnect();
                self.last_room = last;
                if !matches!(self.link, Some(Link::Search(_))) {
                    self.played_recorded = false;
                    self.social.new_room();
                    self.mode = Choice::Browse;
                    self.reset();
                }
                self.lan_door = Some(guest::Door::Room(addr));
                self.link = Some(Link::Lan {
                    host: None,
                    client: Some(client),
                });
                self.set_page(Page::Waiting);
            }
            Choice::Address if keeps::pass_in_text(&self.address).is_some() => {
                match keeps::pass_in_text(&self.address) {
                    Some(keeps::Pass::Join { host_key, secret }) => {
                        self.address.clear();
                        self.join_keep(host_key, secret)?;
                    }
                    _ => return Err(keeps::NOT_A_PASS.into()),
                }
            }
            Choice::Address if peck_session::room_code(&self.address).is_some() => {
                if !self.account.online_allowed() {
                    self.status = "Sign in with My Signet to join an internet room.".into();
                    return self.choose(Choice::Account);
                }
                let code = peck_session::room_code(&self.address).unwrap_or_default();
                let me = self.play_identity();
                self.join_room(rejoin::Door::Code(code), me, opt);
            }
            Choice::Address => {
                let (addr, token) = parse_invitation(&self.address)?;
                let door = rejoin::Door::Dial(addr, token.to_owned());
                let me = self.play_identity();
                self.join_room(door, me, opt);
            }
            Choice::StopReconnecting => {
                // Leave the reconnect: the Join page offers Rejoin while the
                // host still holds the seat.
                if let Some(Link::Lan {
                    host: None,
                    client: Some(c),
                }) = &mut self.link
                    && let Some(back) = c.reconnecting()
                    && let Some(mut room) = self.last_room.clone()
                {
                    // A LAN room's token as the beacon last told it.
                    if let (rejoin::Door::Dial(_, old), Some(token)) =
                        (&mut room.door, c.lan_token())
                    {
                        token.clone_into(old);
                    }
                    self.rejoin = Some(rejoin::Rejoin::after_drop(
                        room,
                        back.dropped,
                        &mut c.view,
                        self.match_peak,
                        self.rejoin.take().filter(|_| self.mode == Choice::Rejoin),
                    ));
                }
                self.link = None;
                self.mode = Choice::Browse;
                self.set_page(Page::Join);
                self.link = self.browse().ok().map(Link::Search);
                self.status.clear();
            }
            Choice::Rejoin => {
                let now = Instant::now();
                let Some(room) = self
                    .rejoin
                    .as_ref()
                    .filter(|r| r.seconds_left(now).is_some())
                    .map(|r| r.room.clone())
                else {
                    self.rejoin = None;
                    return Err("Too late to rejoin. Join the room again from here.".into());
                };
                match (room.door, room.identity) {
                    (rejoin::Door::Keep(host_key, secret), _) => {
                        self.join_keep(host_key, secret)?;
                    }
                    (rejoin::Door::Code(_), _) if !self.account.online_allowed() => {
                        self.status = "Sign in with My Signet to join an internet room.".into();
                        return self.choose(Choice::Account);
                    }
                    (door, identity) => {
                        // The same key as before: signed in, with a fresh
                        // persona note if there is one.
                        let now = self.account.identity_for_play();
                        let me = match (identity, now) {
                            (Some(old), Some(now)) if old.pubkey() == now.pubkey() => now,
                            (Some(old), _) => old,
                            (None, _) => self.play_identity(),
                        };
                        self.join_room(door, me, Choice::Address);
                    }
                }
                // Only the explicit Rejoin may use this offer's old combat log.
                self.mode = Choice::Rejoin;
            }
            Choice::Replay | Choice::ReplayDeath(_) => {
                self.from_cup = self.mode == Choice::Heat && self.page == Page::Results;
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                let (path, error) = self
                    .link
                    .as_ref()
                    .and_then(Link::recording)
                    .ok_or("This match was recorded by its host")?;
                if let Some(error) = error {
                    return Err(format!("This replay couldn’t be saved. {error}").into());
                }
                let mut viewer = viewer::Viewer::open(path)?;
                if let Choice::ReplayDeath(tick) = opt {
                    // How you died: from 3 s before, playing.
                    viewer.seek_fight(tick)?;
                }
                self.link = Some(Link::Playback(viewer));
                self.replay_from_library = false;
                self.reset();
                self.set_page(Page::Replay);
            }
            Choice::ReplayLibrary => {
                // Back from a replay the list stands; otherwise (or on
                // Refresh) a fresh scan replaces any still running.
                if !(self.page == Page::Replay && self.replay_from_library)
                    && (self.replay_scan.is_none() || self.replay_listed)
                {
                    let (send, receive) = std::sync::mpsc::sync_channel(16);
                    let folder = data_dir().join("records");
                    std::thread::Builder::new()
                        .name("replay-library".into())
                        .spawn(move || {
                            viewer::scan_saved_replays(&folder, |entry| send.send(entry).is_ok());
                        })?;
                    self.replay_scan = Some(receive);
                    self.replay_listed = false;
                    self.saved_replays.clear();
                    self.replay_unreadable = None;
                }
                self.link = None;
                self.from_cup = false;
                self.replay_from_library = false;
                self.set_page(Page::ReplayLibrary);
            }
            Choice::KeepRecording(index) => {
                let entry = self
                    .saved_replays
                    .get_mut(index)
                    .ok_or("Recording is unavailable")?;
                let fallback = entry.fallback_meta();
                let meta = replay_files::update_meta(
                    &entry.path,
                    || fallback,
                    |meta| meta.starred = !meta.starred,
                )
                .map_err(|error| format!("Couldn’t keep this replay. {error}"))?;
                entry.meta = Some(meta);
            }
            Choice::DeleteRecording(index) => {
                let entry = self
                    .saved_replays
                    .get(index)
                    .ok_or("Recording is unavailable")?;
                replay_files::delete_recording(&entry.path)
                    .map_err(|error| format!("Couldn’t delete this replay. {error}"))?;
                self.saved_replays.remove(index);
                self.status = "Replay deleted.".into();
            }
            Choice::Media(act) => {
                let window = self.display.as_ref().map(|d| &*d.window);
                let still = self.settings.accessibility.reduce_motion;
                self.status = self.media.act(act, &data_dir(), window, still)?;
            }
            Choice::RemoveUnreadable => {
                if let Some(unreadable) = self.replay_unreadable.take() {
                    let removed =
                        replay_files::remove_unreadable(&data_dir().join("records"), &unreadable);
                    self.status = match removed {
                        1 => "Removed 1 recording that wouldn’t open.".into(),
                        n => format!("Removed {n} recordings that wouldn’t open."),
                    };
                }
            }
            Choice::WatchRecording(_) | Choice::OpenRecording => {
                let external = self.pending_recording.take();
                let path = if let Choice::WatchRecording(index) = opt {
                    self.saved_replays
                        .get(index)
                        .ok_or("Recording is unavailable")?
                        .path
                        .as_path()
                } else {
                    external.as_deref().ok_or("Choose a .peck recording")?
                };
                let replay = viewer::Viewer::open(path).map_err(|error| {
                    format!(
                        "Couldn’t open {}. {error}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    )
                })?;
                self.link = Some(Link::Playback(replay));
                self.from_cup = false;
                self.replay_from_library = true;
                self.reset();
                self.set_page(Page::Replay);
            }
            Choice::ReplayPanel => {
                self.settings.replay_slim = !self.settings.replay_slim;
                self.save();
            }
            Choice::ReplayPhoto => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.toggle_photo();
                    self.accum = 0.;
                }
            }
            Choice::ReplayClip => {
                if self.clip_saving.is_some() {
                    self.status = "Still saving the last clip.".into();
                } else if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.start_export()?;
                    self.status = String::new();
                    self.accum = 0.;
                    self.request_redraw();
                }
            }
            Choice::ReplayPhotoSave => {
                if let Some(Link::Playback(viewer)) = &mut self.link
                    && viewer.photo.is_some()
                {
                    viewer.shutter = true;
                    self.request_redraw();
                }
            }
            Choice::ReplayToggle => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.toggle()?;
                    self.accum = 0.;
                }
            }
            Choice::CourseLevel | Choice::CourseTwist | Choice::CoursePair => {
                use peck_session::gallery::{Level, Pair, RunTwist};
                let setup = &mut self.settings.course_setup;
                if opt == Choice::CoursePair {
                    setup.pair = match setup.pair {
                        Pair::Coop => Pair::Versus,
                        Pair::Versus => Pair::Coop,
                    };
                } else if opt == Choice::CourseLevel {
                    let at = Level::ALL
                        .iter()
                        .position(|l| *l == setup.level)
                        .unwrap_or(1);
                    setup.level = Level::ALL[(at + 1) % Level::ALL.len()];
                } else {
                    let at = RunTwist::ALL
                        .iter()
                        .position(|t| *t == setup.twist)
                        .unwrap_or(0);
                    setup.twist = RunTwist::ALL[(at + 1) % RunTwist::ALL.len()];
                }
                self.save();
                // A new setup is a new run, and no longer the daily one.
                self.daily = None;
                if self.mode.is_course() {
                    return self.choose(self.mode);
                }
            }
            Choice::RideCamera => {
                self.settings.ride_camera = self.settings.ride_camera.next();
                self.camera_notice_until = self.animation_clock + 1.4;
                self.save();
            }
            Choice::OpenCrashFolder => {
                if let Err(e) = crash::open_folder(&data_dir()) {
                    self.status = format!(
                        "Couldn’t open the folder. The crash report is in {}. {e}",
                        data_dir().display()
                    );
                }
                self.crash_notice = None;
                crash::mark_clean_exit(&data_dir());
            }
            Choice::DismissCrash => {
                self.crash_notice = None;
                crash::mark_clean_exit(&data_dir());
            }
            Choice::ReconnectAudio => {
                let now = self.notice_clock.elapsed().as_secs_f64();
                self.audio_follow
                    .reconnect(now, &mut self.sound, &mut sound::Sound::open);
                self.status = if let Some(sound) = &self.sound {
                    sound.ui(sound_cues::UiCue::Confirm, self.settings.effects_volume());
                    "Audio output reconnected.".into()
                } else {
                    "Couldn’t open the default audio output.".into()
                };
                self.request_redraw();
            }
            Choice::ReplayRewind
            | Choice::ReplayScrub { .. }
            | Choice::ReplaySeek(_)
            | Choice::ReplayFight(_)
            | Choice::ReplayFrame(_)
            | Choice::ReplaySpeed
            | Choice::ReplayCamera => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.export = None;
                    match opt {
                        Choice::ReplaySpeed => viewer.half_speed = !viewer.half_speed,
                        Choice::ReplayCamera => viewer.chase = !viewer.chase,
                        Choice::ReplayFrame(true) => viewer.step_frame(true)?,
                        _ => {
                            match opt {
                                Choice::ReplayScrub { tick, held } => {
                                    if !viewer.scrub(tick, held)? {
                                        return Ok(());
                                    }
                                }
                                Choice::ReplaySeek(target) => viewer.seek(target)?,
                                Choice::ReplayFight(target) => viewer.seek_fight(target)?,
                                Choice::ReplayFrame(false) => viewer.step_frame(false)?,
                                _ => viewer.rewind()?,
                            }
                            self.pickup_track = Default::default();
                            // A seek can cross a checkpoint between two audio updates.
                            if let Some(sound) = &mut self.sound {
                                sound.rebase();
                            }
                            if let Some(scene) =
                                self.display.as_mut().and_then(|d| d.scene.as_mut())
                            {
                                scene.clear_motion_history();
                            }
                        }
                    }
                    // Continuous pointer input can arrive faster than the replay ticks.
                    if !matches!(opt, Choice::ReplayScrub { .. }) {
                        self.accum = 0.;
                    }
                }
            }
            Choice::ReplayNext => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.next_rider();
                }
            }
            Choice::ReplayKillerView => {
                if let Some(Link::Playback(viewer)) = &mut self.link {
                    viewer.killer_view = !viewer.killer_view;
                }
            }
            Choice::Bind(i) => {
                self.binding = Some(BindingEdit::Listening(i));
                self.binding_note = None;
                self.pad_binding = None;
            }
            Choice::PadBind(i) => {
                self.pad_binding = Some(i);
                self.pad_note = None;
                self.binding = None;
            }
            Choice::CancelPadBinding => {
                self.pad_binding = None;
                self.pad_note = None;
            }
            Choice::BindMouse(i, button) => self.propose_binding(i, button.to_owned()),
            Choice::ClearBinding(i) => {
                self.settings.bindings.clear(i);
                self.binding = None;
                self.binding_note = Some("Binding cleared.");
            }
            Choice::CancelBinding => {
                self.binding = None;
                self.binding_note = None;
            }
            Choice::RestoreKeyboardDefaults => {
                self.settings.bindings = Default::default();
                self.binding = None;
                self.binding_note = Some("Default keyboard controls restored.");
            }
            Choice::SwapBindings => {
                if let Some(BindingEdit::Conflict { action, other }) = self.binding.take() {
                    let key = self.settings.bindings.raw(other).to_owned();
                    self.settings.bindings.assign(action, key);
                    self.binding_note = Some("Bindings swapped.");
                }
            }
            Choice::CancelBindingSwap => {
                self.binding = None;
                self.binding_note = Some("Swap cancelled.");
            }
            Choice::Garage => {
                self.before_settings = self.page;
                self.set_page(Page::Garage);
            }
            Choice::Advanced => self.set_page(Page::Advanced),
            Choice::Accessibility => self.set_page(Page::Accessibility),
            Choice::Controls => self.set_page(Page::Controls),
            Choice::Settings => {
                if !matches!(
                    self.page,
                    Page::Advanced | Page::Accessibility | Page::Controls
                ) {
                    self.before_settings = self.page;
                }
                self.set_page(Page::Settings);
            }
            Choice::Back
                if matches!(
                    self.page,
                    Page::Account
                        | Page::Contacts
                        | Page::Relays
                        | Page::Friends
                        | Page::FriendLink
                        | Page::PlayedWith
                        | Page::Keeps
                        | Page::Passes
                ) =>
            {
                return self.go_back();
            }
            Choice::Back => {
                self.save();
                self.set_page(self.before_settings);
            }
            Choice::Relays => {
                if self.page != Page::Relays {
                    self.before_relays = self.page;
                }
                self.relays.notice = None;
                self.relays.check_all(self.relays.tab);
                self.set_page(Page::Relays);
            }
            Choice::RelayTab(which) => {
                self.relays.tab = which;
                self.relays.notice = None;
                self.relays.check_all(which);
            }
            Choice::RelayCheck => {
                self.relays.notice = None;
                self.relays.check_all(self.relays.tab);
            }
            Choice::RelayTest => {
                self.relays.test_relays(self.relays.tab);
            }
            Choice::RelayAdd
            | Choice::RelayRemove(_)
            | Choice::RelayMove(..)
            | Choice::RelayRestore => {
                let tab = self.relays.tab;
                let done = match opt {
                    Choice::RelayAdd => self.relays.add(tab, &self.relay_input).map(|url| {
                        self.relay_input.clear();
                        Some(format!("Added {}.", url.trim_start_matches("wss://")))
                    }),
                    Choice::RelayRemove(i) => self.relays.remove(tab, i).map(|()| None),
                    Choice::RelayMove(i, up) => self.relays.move_relay(tab, i, up).map(|()| None),
                    _ => self
                        .relays
                        .restore(tab)
                        .map(|()| Some("Default relays restored.".to_owned())),
                };
                self.relays.notice = match done {
                    Ok(line) => line.map(|l| (l, false)),
                    Err(e) => Some((e, true)),
                };
                self.account
                    .use_relays(self.relays.game(), self.relays.signin());
            }
            Choice::Resume => self.set_page(Page::Play),
            Choice::Quit => self.exit = true,
            Choice::Account | Choice::Contacts => {
                if !matches!(self.page, Page::Account | Page::Contacts) {
                    self.before_account = self.page;
                }
                if opt == Choice::Contacts {
                    self.account.refresh_contacts();
                }
                self.set_page(if opt == Choice::Account {
                    Page::Account
                } else {
                    Page::Contacts
                });
            }
            Choice::SignIn => self.account.begin_sign_in(false),
            Choice::SignInOtherWay => self.account.begin_sign_in(true),
            Choice::SignInBunker => {
                let uri = std::mem::take(&mut self.bunker_input);
                if !uri.trim().is_empty() {
                    self.account.begin_sign_in_bunker(&uri);
                }
            }
            Choice::OpenSignInLink => {
                if let Some(link) = self.account.app_link()
                    && let Err(e) = account::open_url(&link)
                {
                    self.account.notice = Some(e);
                }
                self.account.fake_approve();
            }
            Choice::CancelSignIn => self.account.cancel_sign_in(),
            Choice::SignOut => self.account.sign_out(),
            Choice::PairContacts => self.account.pair_contacts(),
            Choice::OpenPairLink => {
                if let Some((web, _)) = self.account.pairing_links()
                    && let Err(e) = account::open_url(&web)
                {
                    self.account.notice = Some(e);
                }
            }
            Choice::ConfirmPairing => self.account.confirm_pairing(),
            Choice::CancelPairing => self.account.cancel_pairing(),
            Choice::RefreshContacts => self.account.refresh_contacts(),
            Choice::ForgetContacts => self.account.forget_contacts(),
            Choice::InvitePicker => {
                self.invite_picker = !self.invite_picker;
                if self.invite_picker {
                    self.account.refresh_contacts();
                }
            }
            Choice::InviteContact(index) => {
                let code = match &self.link {
                    Some(Link::Lan { host: Some(h), .. }) => {
                        h.online.as_ref().and_then(|o| o.code.clone())
                    }
                    _ => None,
                };
                let contact = self.account.contacts().get(index).cloned();
                if let (Some(code), Some(contact)) = (code, contact) {
                    let host_name = self
                        .account
                        .display_name()
                        .unwrap_or_else(|| "A rider".into());
                    if let Err(e) = self.account.invite(&contact, &host_name, &code) {
                        self.account.notice = Some(e);
                    }
                }
            }
            Choice::JoinInvite(index) => {
                if let Some(invite) = self.account.invites.get(index) {
                    self.address = invite.payload.code.clone();
                    self.account.dismiss_invite(index);
                    self.link = None;
                    self.mode = Choice::Browse;
                    return self.choose(Choice::Address);
                }
            }
            Choice::DismissInvite(index) => self.account.dismiss_invite(index),
            Choice::SeenAddedYou => self.account.added_you.clear(),
            Choice::Friends | Choice::Keeps => {
                if opt == Choice::Friends {
                    // The page itself shows who added you.
                    self.account.added_you.clear();
                }
                if !Self::social_page(self.page) {
                    self.social.before = self.page;
                }
                self.account.notice = None;
                self.social.keep_notice = None;
                if opt == Choice::Keeps {
                    self.social.keeps = keeps::load(&data_dir());
                    self.set_page(Page::Keeps);
                } else {
                    self.set_page(Page::Friends);
                }
            }
            Choice::Passes => {
                if self.page != Page::Passes {
                    self.social.before_passes = self.page;
                    if !Self::social_page(self.page) {
                        self.social.before = self.page;
                    }
                }
                self.social.pass_made = None;
                self.social.keep_notice = None;
                self.set_page(Page::Passes);
            }
            Choice::ShareFriendLink => match self.account.create_friend_link() {
                Ok(line) => {
                    if let Some(d) = &self.display {
                        d.ctx.copy_text(line.clone());
                    }
                    self.account.notice = Some("Friend link copied. Send it to them.".into());
                    self.social.friend_link = Some(line);
                }
                Err(e) => self.account.notice = Some(e),
            },
            Choice::OpenFriendLink => {
                match account::friend_link_in(&self.address, account::unix_now()) {
                    Ok(link) => {
                        self.address.clear();
                        if !self.account.attested() {
                            self.account.notice = Some(
                                "Sign in with My Signet, then open the friend link again.".into(),
                            );
                            return self.choose(Choice::Account);
                        }
                        if link.to
                            == nostr::PublicKey::from_slice(&self.account.runtime_key())
                                .map_err(|e| e.to_string())?
                        {
                            self.account.notice = Some("That's your own friend link.".into());
                            return Ok(());
                        }
                        self.social.link_opened = Some(link);
                        self.set_page(Page::FriendLink);
                    }
                    Err(e) => self.account.notice = Some(e.into()),
                }
            }
            Choice::SendFriendHello => {
                if let Some(link) = self.social.link_opened.take()
                    && let Err(e) = self.account.use_friend_link(&link)
                {
                    self.account.notice = Some(e);
                }
                self.set_page(Page::Friends);
            }
            Choice::AcceptHello(i) | Choice::DeclineHello(i) => {
                if let Some(h) = self.account.friend_hellos().get(i) {
                    if matches!(opt, Choice::AcceptHello(_)) {
                        self.social.added_at = None;
                        self.account.accept_hello(&h.id);
                    } else {
                        self.account.decline_hello(&h.id);
                    }
                }
            }
            Choice::AddFriend(i) => {
                let met: Vec<_> = self
                    .social
                    .met
                    .iter()
                    .filter(|p| self.account.check(p).is_some())
                    .cloned()
                    .collect();
                if let Some(peer) = met.get(i)
                    && let Err(e) = self.account.add_friend(peer)
                {
                    self.account.notice = Some(e);
                }
                self.social.added_at = None;
            }
            Choice::InviteFriend(i) => {
                let code = match &self.link {
                    Some(Link::Lan { host: Some(h), .. }) => {
                        h.online.as_ref().and_then(|o| o.code.clone())
                    }
                    _ => None,
                };
                let friend = social::friends(&self.account).get(i).cloned();
                match (code, friend) {
                    (Some(code), Some(friend)) => {
                        let host_name = self
                            .account
                            .display_name()
                            .unwrap_or_else(|| "A rider".into());
                        if let Err(e) = self.account.invite_friend(&friend, &host_name, &code) {
                            self.account.notice = Some(e);
                        }
                    }
                    _ => {
                        self.account.notice =
                            Some("Open an internet room first, then invite friends to it.".into())
                    }
                }
            }
            Choice::PassForFriend(i) => {
                if let Some(friend) = social::friends(&self.account).get(i).cloned() {
                    let name = account::friend_label(&friend);
                    match self.social.passes.new_personal(
                        &friend.persona,
                        &name,
                        passes::PERSONAL_DEFAULT_DAYS,
                        account::unix_now(),
                        &self.account.runtime_key(),
                    ) {
                        Ok(made) => {
                            if let Some(d) = &self.display {
                                d.ctx.copy_text(made.link);
                            }
                            self.account.notice = Some(format!(
                                "A pass for {name} is copied. Send it to them: it lets them into your internet rooms for {} days.",
                                passes::PERSONAL_DEFAULT_DAYS
                            ));
                        }
                        Err(e) => self.account.notice = Some(e),
                    }
                }
            }
            Choice::PlayedWith => {
                if self.page != Page::PlayedWith {
                    self.social.before_played = self.page;
                    if !Self::social_page(self.page) {
                        self.social.before = self.page;
                    }
                }
                self.account.notice = None;
                self.set_page(Page::PlayedWith);
            }
            Choice::AddPlayed(i) => {
                let rider = self.account.played_riders().get(i).cloned();
                if let Some(r) = rider
                    && let Err(e) = self.account.add_played(&r.persona)
                {
                    self.account.notice = Some(e);
                }
                self.social.added_at = None;
            }
            Choice::ForgetPlayed(i) => {
                let rider = self.account.played_riders().get(i).cloned();
                if let Some(r) = rider {
                    self.account.forget_played(&r.persona);
                }
            }
            Choice::ClearPlayed => {
                self.account.clear_played();
                self.account.notice = Some("Played with is cleared.".into());
            }
            Choice::RemoveFriend(i) => {
                if let Some(friend) = social::friends(&self.account).get(i) {
                    let name = account::friend_label(friend);
                    self.account.remove_friend(&friend.persona);
                    self.account.notice = Some(format!("{name} is no longer a friend here."));
                }
            }
            Choice::JoinKeep(i) => {
                let keys = self.social.keeps.get(i).and_then(|k| k.keys());
                if let Some((host_key, secret)) = keys {
                    self.join_keep(host_key, secret)?;
                }
            }
            Choice::ForgetKeep(i) => {
                if let Some(k) = self.social.keeps.get(i) {
                    let name = k.name.clone();
                    match keeps::forget(&data_dir(), &k.host_key) {
                        Ok(()) => self.social.keep_notice = Some(format!("Forgot {name}.")),
                        Err(e) => self.social.keep_notice = Some(e),
                    }
                }
                self.social.keeps = keeps::load(&data_dir());
            }
            Choice::PublicRoom(_)
            | Choice::QuickPlay
            | Choice::HostPublic
            | Choice::ListPublicly(_) => {
                return self.choose_public(opt);
            }
            Choice::DownloadUpdate => {
                if let Err(e) = account::open_url(update::RELEASE_PAGE) {
                    self.status = e;
                }
            }
            Choice::NewGuestPass | Choice::LobbyGuestPass => {
                match self.social.passes.new_guest(
                    "",
                    account::unix_now(),
                    &self.account.runtime_key(),
                ) {
                    Ok(made) => {
                        if let Some(d) = &self.display {
                            d.ctx.copy_text(made.link.clone());
                        }
                        if opt == Choice::NewGuestPass {
                            self.social.keep_notice = Some(
                                "Guest pass copied. Send it to one person: it's theirs for a day."
                                    .into(),
                            );
                            self.social.pass_made = Some(made.link);
                        } else {
                            self.account.notice = Some(
                                "Guest pass copied. Send it to one person: it's theirs for a day."
                                    .into(),
                            );
                        }
                    }
                    Err(e) => {
                        self.social.keep_notice = Some(e.clone());
                        self.account.notice = Some(e);
                    }
                }
            }
            Choice::RevokePass(i) => {
                let rows = self.social.passes.rows(
                    account::unix_now(),
                    &self.account.runtime_key(),
                    &|h| h.to_owned(),
                );
                if let Some(row) = rows.get(i) {
                    self.social.keep_notice = Some(match self.social.passes.revoke(&row.id) {
                        Ok(_) => "Pass cancelled. Anyone it let in has left your room.".into(),
                        Err(e) => e,
                    });
                }
            }
            Choice::GiveReturnPasses(on) => {
                self.settings.give_return_passes = on;
                self.save();
                self.social.keep_notice = Some(if on {
                    "After each match, riders with no way back get a pass to your Keep.".into()
                } else {
                    "Riders no longer get a pass back after a match.".into()
                });
            }
            Choice::ClearPasses => {
                if let Err(e) = self.social.passes.clear_dead(account::unix_now()) {
                    self.social.keep_notice = Some(e);
                }
            }
            Choice::Home => {
                self.training = None;
                self.training_after = None;
                self.training_offer = None;
                if self.page == Page::Intro && !self.settings.seen_opening {
                    self.settings.seen_opening = true;
                    self.save();
                }
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                self.link = None;
                self.replay_scan = None;
                self.from_cup = false;
                self.replay_from_library = false;
                let from_intro = self.page == Page::Intro;
                self.set_page(Page::Home);
                if from_intro && std::mem::take(&mut self.opening_from_settings) {
                    self.before_settings = Page::Home;
                    self.set_page(Page::Settings);
                }
            }
            Choice::Rematch | Choice::RoomLobby
                if let Some(Link::Lan { host: Some(_), .. }) = &self.link =>
            {
                // The same room, the same riders. Rematch starts the next
                // match at once and every rider in the room is carried into
                // it; Room lobby brings everyone back to the lobby first.
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(135, |t| t.as_secs());
                let rules = self.next_room_rules(seed);
                if let Some(Link::Lan {
                    host: Some(host), ..
                }) = &mut self.link
                {
                    // Taken on the results, before the rematch deals the
                    // match; the room runs these in order.
                    host.set_rules(rules);
                    host.rematch(seed);
                    if opt == Choice::Rematch {
                        host.start_grid();
                    }
                }
            }
            // Only a host's Results offers it.
            Choice::RoomLobby => {}
            Choice::Rematch => {
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                self.link = None;
                self.choose(self.mode)?;
            }
        }
        if matches!(self.page, Page::Replay | Page::Controls) {
            self.request_redraw();
        }
        Ok(())
    }
    /// Whether starting `opt` from the current page should first show the
    /// Basic training offer: a heat or skirmish started from its own page, on a
    /// profile that has neither answered the offer nor finished training.
    /// The rules a hosted room plays, from the host page's and the lobby's
    /// choices.
    fn room_rules(&self) -> Rules {
        Rules {
            map: self.settings.map,
            bots: self.settings.lan_bots.min(15),
            difficulty: self.settings.difficulty,
            mode: self.settings.lan_mode,
            twists: self.settings.twists,
            ..Default::default()
        }
    }
    /// The rules a hosted room's next match uses, from Results: the Rematch
    /// dials' bots and arena. Left on the arena just played, the arena moves
    /// on by the room's rotation.
    fn next_room_rules(&mut self, seed: u64) -> Rules {
        let played = self
            .view()
            .and_then(|v| v.latest.as_ref())
            .map(|s| s.arena.map);
        if played.is_none_or(|map| map == self.settings.map) {
            self.settings.rotate_room(seed);
        }
        // The dials' choices stay for the next room too.
        self.save();
        self.room_rules()
    }
    /// The Rematch dials Results offers: a hosted room's, or a skirmish's
    /// (not a Ride from Home, whose field the ramp sets).
    fn rematch_dials(&self) -> Option<ui::RematchDials> {
        match &self.link {
            Some(Link::Lan { host: Some(_), .. }) => Some(ui::RematchDials::Room),
            Some(Link::Local(_)) if self.mode == Choice::Bots && !self.standard_ride => {
                Some(ui::RematchDials::Skirmish)
            }
            _ => None,
        }
    }
    /// In a hosted room's lobby, before the countdown: the room plays what
    /// the host's chips now say.
    fn sync_room_rules(&mut self) {
        if self.page != Page::Waiting {
            return;
        }
        let rules = self.room_rules();
        if let Some(Link::Lan {
            host: Some(host),
            client: Some(client),
        }) = &mut self.link
            && client.view.latest.is_none()
            && client
                .lobby
                .as_ref()
                .is_some_and(|lobby| lobby.countdown.is_none())
            && host.set_rules(rules)
        {
            // The host's choices are its defaults for the next room too.
            self.save();
        }
    }
    /// The garage character this player rides, for the LAN room roster.
    fn character(&self) -> u8 {
        peck_session::Appearance::unpack(self.settings.livery).rider as u8
    }
    /// The Basic training card is drawn: an offer is pending on a page that
    /// shows it. Every page an offer can start from must show it, or the
    /// press that raised it looks swallowed.
    fn offer_on_screen(&self) -> bool {
        self.training_offer.is_some() && ui::training::shows_offer(self.page)
    }
    fn training_offer_due(&self, opt: Choice) -> bool {
        matches!(opt, Choice::Heat | Choice::Bots)
            && (matches!(self.page, Page::Cup | Page::SkirmishSelect)
                || (self.page == Page::Home && self.standard_ride))
            && self.settings.training.should_offer()
            && self.training_offer.is_none()
    }
    /// A fresh match for Basic training: one Rookie on The Coop, whatever the skirmish settings say.
    fn start_training_match(&mut self) -> Result<()> {
        self.link = Some(Link::Local(Box::new(
            Offline::new(basic_training::rules())?,
        )));
        Ok(())
    }
    /// All five steps are done: save it, pay the XP once and show the completion card.
    fn finish_training(&mut self) {
        self.training_award = self.settings.complete_training();
        self.save();
        if let Some(sound) = &self.sound {
            sound.call(2, self.settings.race_calls_volume());
        }
        self.set_page(Page::TrainingDone);
    }
    fn reset(&mut self) {
        if let Some(scene) = self.display.as_mut().and_then(|d| d.scene.as_mut()) {
            scene.clear_motion_history();
        }
        self.pickup_track = Default::default();
        self.finale.recorder.clear();
        self.finale.clear();
        self.grid_ticks = 0;
        self.camera_notice_until = 0.;
        self.empty_wheel_until = 0.;
        self.wheel = 0.;
        self.lan_shot = None;
        self.yaw = 0.;
        self.pitch = 0.;
        self.last_gate = 0;
        self.gate_visit = Default::default();
        self.spring_return = Default::default();
        self.wall_wedge = Default::default();
        self.rumble.reset();
        self.circuit_map = Default::default();
        self.accum = 0.;
        self.aligned = false;
        self.spawn_tick = 0;
        self.last_seen = LastSeen::default();
        self.match_peak = 0.;
        self.cup_peak = 0.;
        self.xp_report = None;
        self.xp_shown = None;
        self.live_challenges.reset();
    }
    /// Preview challenges as the log, eligible frags or peak speed change.
    /// Move the chips on by `dt` and play the confirm cue on completion.
    fn track_challenges(&mut self, dt: f32) {
        let riding_match = self.page == Page::Play
            && !matches!(self.link, Some(Link::Playback(_)) | None)
            && !matches!(
                self.mode,
                Choice::Practice
                    | Choice::TargetPractice
                    | Choice::Gallery
                    | Choice::GorgeRun
                    | Choice::Narrows
                    | Choice::BasicTraining
            );
        if riding_match {
            let heat = (self.mode == Choice::Heat).then(|| {
                let cup = self.settings.cup_at(self.settings.pick());
                let stage = cup.stage();
                u32::from(if stage < 3 { cup.credited[stage] } else { 0 })
            });
            let peak = self.match_peak.max(self.cup_peak);
            let live = self.view().and_then(|v| {
                if v.finished.is_some() {
                    return None;
                }
                v.latest
                    .as_ref()
                    .filter(|s| !s.practice && s.gallery.is_none())?;
                let summary = progression::MatchSummary::from_view(v, peak, None)?;
                let summary = match heat {
                    Some(credited) => {
                        let fresh = summary.frags.saturating_sub(credited);
                        summary.heat(false, fresh)
                    }
                    None => summary,
                };
                Some((summary.live(), v.kills.records().len()))
            });
            if let Some((summary, records)) = live {
                self.live_challenges.observe(
                    &self.settings.progress,
                    &summary,
                    records,
                    progression::now(),
                );
            }
        }
        if let Some(chip) = self.live_challenges.advance(dt)
            && chip.completed
            && riding_match
            && self.settings.alerts_in_play
            && let Some(sound) = &self.sound
        {
            sound.ui(sound_cues::UiCue::Confirm, self.settings.effects_volume());
        }
    }
    /// Pay a finished course run's XP and file it in the service record. The
    /// results show the card from now.
    fn award_course(&mut self, run: &progression::CourseSummary) {
        self.xp_report = Some(settlement::course(
            &mut self.settings,
            run,
            progression::now(),
        ));
        self.xp_shown = Some(Instant::now());
    }
    fn charging(&self) -> bool {
        self.view()
            .and_then(|v| v.latest.as_ref())
            .is_some_and(|s| s.charging())
    }
    fn aim(&self) -> Input {
        Input {
            yaw: (self.yaw * 10430.378) as i32 as i16,
            pitch: (self.pitch * 20860.75) as i16,
            livery: self.settings.livery,
            ..Default::default()
        }
    }
    fn propose_binding(&mut self, action: usize, key: String) {
        if controls::reserved(&key) || (key == "Enter" && self.alt_down) {
            self.binding_note = Some("Reserved shortcut. Try another control or press Esc.");
            return;
        }
        if let Some(other) = self.settings.bindings.action(&key).filter(|&i| i != action) {
            self.binding = Some(BindingEdit::Conflict { action, other });
            self.binding_note = None;
        } else {
            self.settings.bindings.assign(action, key);
            self.binding = None;
            self.binding_note = Some("Binding updated.");
        }
    }
    fn go_back(&mut self) -> Result<()> {
        if self.finale.in_beat() {
            self.finale.skip();
            return Ok(());
        }
        if self.pending_scene.is_some() {
            return self.choose(Choice::CancelSceneLoad);
        }
        if let Some(d) = &self.display
            && egui::Popup::is_any_open(&d.ctx)
        {
            egui::Popup::close_all(&d.ctx);
            return Ok(());
        }
        if self.training_offer.take().is_some() {
            // Closing the offer answers nothing: it comes back next time.
            return Ok(());
        }
        let choice = match self.page {
            Page::Play => {
                self.set_page(Page::Pause);
                return Ok(());
            }
            Page::TrainingDone => Choice::LeaveTraining,
            Page::Pause => {
                self.set_page(Page::Play);
                return Ok(());
            }
            Page::Controls if matches!(self.binding, Some(BindingEdit::Listening(_))) => {
                Choice::CancelBinding
            }
            Page::Controls if self.pad_binding.is_some() => Choice::CancelPadBinding,
            Page::Controls if matches!(self.binding, Some(BindingEdit::Conflict { .. })) => {
                Choice::CancelBindingSwap
            }
            Page::Advanced | Page::Accessibility | Page::Controls => Choice::Settings,
            Page::Settings | Page::Garage => Choice::Back,
            Page::FieldGuide => Choice::LeaveFieldGuide,
            Page::ServiceRecord => Choice::LeaveServiceRecord,
            Page::Courses => Choice::Home,
            Page::Lap if self.from_cup => Choice::CupCard,
            Page::TargetResults => Choice::LeaveTargetPractice,
            Page::Replay if matches!(&self.link, Some(Link::Playback(viewer)) if viewer.photo.is_some()) => {
                Choice::ReplayPhoto
            }
            Page::ReplayLibrary if self.media.view.is_some() => {
                Choice::Media(saved_media::Act::Close)
            }
            Page::Replay if self.from_cup => Choice::CupCard,
            Page::Replay if self.replay_from_library => Choice::ReplayLibrary,
            Page::Results if self.mode == Choice::Heat => Choice::CupCard,
            Page::Waiting if matches!(self.link, Some(Link::Lan { host: None, .. })) => {
                Choice::Browse
            }
            Page::Relays => {
                self.relays.notice = None;
                self.set_page(self.before_relays);
                return Ok(());
            }
            Page::FriendLink => {
                self.social.link_opened = None;
                self.set_page(Page::Friends);
                return Ok(());
            }
            Page::Passes => {
                self.social.pass_made = None;
                self.social.keep_notice = None;
                let back = if self.social.before_passes == Page::Passes {
                    self.social.before
                } else {
                    self.social.before_passes
                };
                self.set_page(back);
                return Ok(());
            }
            Page::PlayedWith => {
                self.account.notice = None;
                let back = if self.social.before_played == Page::PlayedWith {
                    self.social.before
                } else {
                    self.social.before_played
                };
                self.set_page(back);
                return Ok(());
            }
            Page::Friends | Page::Keeps => {
                self.account.notice = None;
                self.social.keep_notice = None;
                self.social.friend_link = None;
                self.set_page(self.social.before);
                return Ok(());
            }
            Page::Account | Page::Contacts => {
                if self.page == Page::Account {
                    self.account.cancel_sign_in();
                } else {
                    self.account.cancel_pairing();
                }
                self.account.notice = None;
                self.set_page(self.before_account);
                return Ok(());
            }
            Page::Home => return Ok(()),
            _ => Choice::Home,
        };
        self.choose(choice)
    }

    fn clear_pad_controls(&mut self) {
        self.pad_controls = Default::default();
        self.pad_drive = glam::Vec2::ZERO;
        self.pad_look = glam::Vec2::ZERO;
        self.pad_navigation.clear();
        self.pad_keys.clear();
    }

    /// Rumble the pad for the local rider's hits, falls and shots. Only in a
    /// live match, while the pad is the device in use and the window has focus.
    fn update_rumble(&mut self, frame: Option<&peck_session::Snapshot>) {
        let live = self.page == Page::Play
            && matches!(self.link, Some(Link::Local(_) | Link::Lan { .. }))
            && self.settings.controller_active
            && self.lost_focus.is_none();
        let Some(pad) = &mut self.gamepad else {
            return;
        };
        match frame.filter(|_| live) {
            Some(s) => {
                if let Some(pulse) = self.rumble.observe(s) {
                    pad.rumble(pulse, self.settings.controller_sticks.rumble);
                }
            }
            None => {
                self.rumble.reset();
                pad.stop_rumble();
            }
        }
    }

    /// Couch guests are riding in a live room or course, and player 1 is
    /// riding or on a page reached from Pause: the split views stay up and
    /// the guests keep their input and rumble.
    fn couch_live(&self) -> bool {
        !self.guests.is_empty()
            && matches!(self.link, Some(Link::Local(_) | Link::Lan { .. }))
            && split_page(self.page)
    }

    /// QA: PECK_QA_GUEST=1 seats one padless rider beside player 1 on a
    /// course or in an offline arena match, for headless checks.
    /// PECK_QA_GUEST=late waits until the match is five seconds under way,
    /// so the rider joins the way a pad's Y does mid-match.
    fn qa_couch_guest(&mut self) -> Result<()> {
        let late = std::env::var_os("PECK_QA_GUEST").is_some_and(|v| v == "late");
        let under_way = match &self.link {
            Some(Link::Local(o)) => self.grid_ticks == 0 && o.runner.game.tick_no > 5 * HZ,
            _ => false,
        };
        if self.couch_game()
            && matches!(self.page, Page::Play | Page::Pause)
            && self.guests.is_empty()
            && std::env::var_os("PECK_QA_GUEST").is_some()
            && (!late || under_way)
        {
            self.join_couch(None)?;
        }
        Ok(())
    }

    fn free_guest_number(&self) -> Option<usize> {
        (2..=MAX_GUESTS + 1).find(|&n| self.guests.iter().all(|g| g.number != n))
    }

    /// A spare pad's Y (`pad`; `None` for a padless QA rider) in a couch
    /// game or on a page that starts one: the next free rider, 2 to 4,
    /// sits beside player 1. False when the screen is full.
    fn join_couch(&mut self, pad: Option<gilrs::GamepadId>) -> Result<bool> {
        let menu = !matches!(self.page, Page::Play | Page::Pause);
        let Some(number) = self.free_guest_number() else {
            self.status = format!("Up to {} players can share this screen.", MAX_GUESTS + 1);
            return Ok(false);
        };
        let guest = guest::Guest::join(
            &data_dir(),
            pad,
            &guest::Door::Local(number as u64),
            self.settings.livery,
            number,
        )?;
        if let (Some(gamepad), Some(id)) = (&mut self.gamepad, pad) {
            gamepad.claim(id);
        }
        self.guests.push(guest);
        self.guests.sort_by_key(|g| g.number);
        if menu {
            self.status = format!("Player {number} joined: they ride in your next match.");
        } else {
            // Riding: the new rider's part and player 1's note say it (the
            // status line would land on Pause's Rider controls).
            self.status.clear();
            self.seat_couch()?;
        }
        Ok(true)
    }

    /// A game on this machine that couch riders can share: a course, or an
    /// arena match against bots (Ride and Arena skirmish).
    fn couch_game(&self) -> bool {
        matches!(self.link, Some(Link::Local(_)))
            && (self.mode.is_course() || self.mode == Choice::Bots)
    }

    /// Couch riders stay seated in a couch game, and on the pages that
    /// start one, to ride in the next.
    fn couch_keeps(&self) -> bool {
        match &self.link {
            Some(Link::Local(_)) => self.couch_game(),
            Some(Link::Lan { .. }) => false,
            _ => matches!(self.page, Page::Home | Page::SkirmishSelect | Page::Courses),
        }
    }

    /// Where Y on a spare pad seats a couch rider.
    fn couch_open(&self) -> bool {
        if matches!(self.link, Some(Link::Local(_))) {
            self.couch_game() && matches!(self.page, Page::Play | Page::Pause)
        } else {
            self.couch_keeps()
        }
    }

    /// Seat the couch riders not yet in the game on this machine. A course
    /// run, or an arena match still on the grid, starts over so everyone
    /// sets off together. An arena match under way goes on: player 1 keeps
    /// their frags, the clock and the recording, and the new riders wait
    /// for the next match (Rematch, Next Ride, or Restart match in Pause).
    /// True when someone waits.
    fn seat_couch(&mut self) -> Result<bool> {
        if !self.couch_game() {
            return Ok(false);
        }
        if self.mode.is_course() {
            // A run is short and a retry cheap: courses start over at once.
            if let Some(Link::Local(o)) = &mut self.link {
                for rider in self.guests.iter().filter_map(guest::Guest::local_id) {
                    o.join(rider)?;
                }
            }
            self.choose_quietly(Choice::RetryCourse)?;
            Ok(false)
        } else if self.grid_ticks > 0 {
            // A new match with them seated, a bot fewer for each.
            self.choose_quietly(Choice::Bots)?;
            Ok(false)
        } else {
            let waiting = !self.couch_waiting().is_empty();
            if waiting {
                self.couch_note = Some(Instant::now());
            }
            Ok(waiting)
        }
    }

    /// Couch riders (their numbers, 2 to 4) who joined an arena match
    /// under way: on this screen, not yet in the game, riding from the next.
    fn couch_waiting(&self) -> Vec<usize> {
        couch_waiting_in(&self.link, self.mode, &self.guests)
    }

    /// A pad button pressed while the Controls page listens for `action`'s.
    fn press_pad_binding(&mut self, action: usize, button: gilrs::Button) {
        if !gamepad::BUTTONS.contains(&button) {
            if button == gilrs::Button::Start {
                self.pad_binding = None;
                self.pad_note = Some("Cancelled.".into());
            } else {
                self.pad_note =
                    Some("That button stays with the game. Try another, or Start.".into());
            }
            return;
        }
        let bindings = &mut self.settings.controller_bindings;
        let moved = bindings.press(action, button);
        let name = gamepad::button_name(button);
        self.pad_note = Some(match moved {
            Some(other) => format!(
                "{} on {name}. {} moved to {}.",
                controls::KEYS[action].0,
                controls::KEYS[other].0,
                bindings.label(other).unwrap_or("nothing")
            ),
            None => format!("{} on {name}.", controls::KEYS[action].0),
        });
        self.pad_binding = None;
    }

    fn update_gamepad(&mut self) -> Result<()> {
        use gilrs::Button;
        let phone = joystick::poll();
        // Poll physical controllers even while the phone drives. Each guest
        // keeps their own input, disconnect notices and controller settings.
        let mut pad = if let Some(gamepad) = &mut self.gamepad {
            let mut pad = gamepad.poll(self.settings.controller_sticks, |id| {
                guest_sticks(&self.guests, &self.settings, id)
            });
            let main_pad = gamepad.active();
            self.pad_sample = pad.sample;
            self.update_guest_pads(main_pad, &mut pad)?;
            pad
        } else {
            gamepad::State::default()
        };
        // Only the main rider can use the phone. Menus stay on the desktop.
        let use_phone = phone.connected && self.riding_input();
        if self.phone_active != use_phone || (pad.changed_device && !use_phone) {
            self.clear_pad_controls();
            self.settings.controller_active = false;
            self.phone_active = use_phone;
        }
        if use_phone {
            pad.drive = glam::vec2(phone.axes[0] as f32, -(phone.axes[1] as f32)) / 127.;
            pad.look = glam::vec2(phone.axes[2] as f32, -(phone.axes[3] as f32)) / 127.;
            let pause = pad.buttons.contains(&(Button::Start, true));
            pad.buttons.clear();
            for (mask, button) in [
                (16, Button::South),
                (32, Button::RightTrigger2),
                (64, Button::East),
                (128, Button::RightTrigger),
            ] {
                if phone.pressed & mask != 0 {
                    pad.buttons.push((button, true));
                }
                if phone.released & mask != 0 && phone.held & mask == 0 {
                    pad.buttons.push((button, false));
                }
            }
            // A physical pause must never turn a phone tap into a menu press.
            if pause {
                pad.buttons.push((Button::Start, true));
            }
        } else if self.gamepad.is_none() {
            return Ok(());
        }
        if self.lost_focus.is_some() {
            return Ok(());
        }
        if pad.active_input() {
            self.settings.controller_active = true;
        }
        if self.riding_input() {
            self.pad_drive = pad.drive;
            self.pad_look = pad.look;
        }
        for (button, pressed) in pad.buttons {
            if self.riding_input() {
                if button == Button::Start && pressed {
                    self.set_page(Page::Pause);
                } else if button == Button::RightThumb && pressed {
                    self.choose(Choice::RideCamera)?;
                } else if let Some(action) = self.settings.controller_bindings.action(
                    button,
                    matches!(
                        self.mode,
                        Choice::Practice | Choice::Gallery | Choice::GorgeRun | Choice::Narrows
                    ),
                ) {
                    if action == 9 && pressed {
                        self.reset_training_aim();
                    }
                    let latches = self.settings.accessibility.latches();
                    if action == controls::RUN_BACKWARD && pressed {
                        self.controls.brake();
                    }
                    self.pad_controls.press(action, pressed, latches);
                }
                continue;
            }
            if !pressed {
                continue;
            }
            // The Controls page is listening for a button: it binds, and
            // Start cancels. Nothing else sees the press.
            if let Some(action) = self.pad_binding {
                self.press_pad_binding(action, button);
                self.request_redraw();
                continue;
            }
            if self.finale.in_beat()
                && matches!(button, Button::South | Button::East | Button::Start)
            {
                self.finale.skip();
                continue;
            }
            // The on-screen keyboard takes the pad while it is open, and A
            // on a text field opens it.
            let (keyboard, typing) = self.display.as_ref().map_or((false, false), |d| {
                (
                    ui::pad_keyboard::is_open(&d.ctx),
                    d.ctx.egui_wants_keyboard_input(),
                )
            });
            if keyboard || (typing && button == Button::South) {
                use ui::pad_keyboard::PadPress;
                let press = match button {
                    Button::DPadUp => Some(PadPress::Up),
                    Button::DPadDown => Some(PadPress::Down),
                    Button::DPadLeft => Some(PadPress::Left),
                    Button::DPadRight => Some(PadPress::Right),
                    Button::South => Some(PadPress::A),
                    Button::East => Some(PadPress::B),
                    Button::West => Some(PadPress::X),
                    Button::North => Some(PadPress::Y),
                    Button::Start => Some(PadPress::Start),
                    _ => None,
                };
                self.pad_keys.extend(press);
                self.request_redraw();
                continue;
            }
            if button == Button::East || (button == Button::Start && self.page == Page::Pause) {
                self.go_back()?;
                continue;
            }
            if button == Button::South
                && (self.page == Page::Intro || self.pending_scene == Some(Choice::Opening))
            {
                self.go_back()?;
                continue;
            }
            if self.page == Page::Replay {
                // A presses the focused button, when there is one; X always
                // plays and pauses.
                let focused = self
                    .display
                    .as_ref()
                    .is_some_and(|d| d.ctx.memory(|m| m.focused().is_some()));
                // In photo mode the D-pad turns the camera.
                if let Some(Link::Playback(viewer)) = &mut self.link
                    && let Some(rig) = &mut viewer.photo
                {
                    let moved = match button {
                        Button::DPadLeft => Some((-0.12, 0., 1.)),
                        Button::DPadRight => Some((0.12, 0., 1.)),
                        Button::DPadUp => Some((0., 0.12, 1.)),
                        Button::DPadDown => Some((0., -0.12, 1.)),
                        Button::LeftTrigger => Some((0., 0., 1.15)),
                        Button::RightTrigger => Some((0., 0., 1. / 1.15)),
                        _ => None,
                    };
                    if let Some((yaw, pitch, zoom)) = moved {
                        rig.nudge(yaw, pitch, zoom);
                        self.request_redraw();
                        continue;
                    }
                }
                let choice = match button {
                    Button::West => Some(Choice::ReplayToggle),
                    Button::South if !focused => Some(Choice::ReplayToggle),
                    Button::DPadLeft => Some(Choice::ReplayRewind),
                    Button::DPadRight => Some(Choice::ReplayNext),
                    Button::North => Some(Choice::ReplayPanel),
                    _ => None,
                };
                if let Some(choice) = choice {
                    self.choose(choice)?;
                    continue;
                }
            }
            let key = match button {
                Button::South | Button::Start => egui::Key::Enter,
                Button::DPadDown | Button::DPadUp => egui::Key::Tab,
                Button::DPadLeft => egui::Key::ArrowLeft,
                Button::DPadRight => egui::Key::ArrowRight,
                _ => continue,
            };
            for pressed in [true, false] {
                self.pad_navigation.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers {
                        shift: button == Button::DPadUp,
                        ..Default::default()
                    },
                });
            }
        }
        Ok(())
    }

    /// Y on a spare pad reclaims a missing guest seat or joins where allowed.
    /// B leaves in the lobby or couch pause menu.
    fn update_guest_pads(
        &mut self,
        main_pad: Option<gilrs::GamepadId>,
        pad: &mut gamepad::State,
    ) -> Result<()> {
        use gilrs::Button;
        // On a course or in an arena match on this machine, or on the pages
        // that start one, a spare pad can join the ride.
        let couch = self.couch_open();
        let menu = couch && !matches!(self.page, Page::Play | Page::Pause);
        if self.guests.is_empty() && self.lan_door.is_none() && !couch {
            return Ok(());
        }
        let lobby = self.page == Page::Waiting;
        let practice = self.mode == Choice::Practice;
        let local_riding = self.riding_input();
        let mut join = Vec::new();
        let mut leave = Vec::new();
        let mut sheet_closed = false;
        let missing = |guest: &guest::Guest, others: &[gamepad::Other]| {
            guest
                .pad
                .is_some_and(|id| others.iter().all(|other| other.id != id))
        };
        let recovering = self.guests.iter().any(|g| missing(g, &pad.others));
        for guest in &mut self.guests {
            if missing(guest, &pad.others)
                || guest
                    .pad
                    .is_some_and(|id| pad.disconnected_guests.contains(&id))
            {
                guest.release_pad();
                if let Some(sheet) = &mut self.guest_sheets[guest.slot()] {
                    sheet.wait_for_neutral();
                }
            }
        }
        let keyboard = self
            .display
            .as_ref()
            .is_some_and(|d| ui::pad_keyboard::is_open(&d.ctx));
        if lobby
            && !recovering
            && pad.disconnected_guests.is_empty()
            && !keyboard
            && let Some(id) = main_pad
            && pad.buttons.iter().any(|&(b, p)| b == Button::North && p)
        {
            join.push(id);
            pad.buttons.clear();
        }
        for other in &pad.others {
            // The poll already discarded button changes before the disconnect.
            // A returning guest can queue fresh changes through the neutral tick.
            let pressed = |button| other.buttons.iter().any(|&(b, p)| b == button && p);
            let guest = self.guests.iter_mut().find(|g| g.pad == Some(other.id));
            match guest.map(|g| (g.slot(), g)) {
                // The guest's own controls sheet has their pad: Start opens it.
                Some((slot, guest))
                    if self.guest_sheets[slot].is_some() || pressed(Button::Start) =>
                {
                    let p1 = self.settings.pad_controls();
                    let mine = &mut self.settings.guest_controls[slot];
                    let fresh = self.guest_sheets[slot].is_none();
                    let sheet = self.guest_sheets[slot].get_or_insert_with(|| {
                        guest.release_pad();
                        let mut sheet = ui::GuestSheet::open();
                        sheet.enter_from(other.drive);
                        sheet
                    });
                    sheet.sample = Some(other.sample);
                    // The Start that opened it doesn't also close it.
                    if !fresh {
                        let before = mine.clone();
                        if !sheet.pad(&other.buttons, other.drive, mine, &p1) {
                            self.guest_sheets[slot] = None;
                            sheet_closed = true;
                        }
                        self.guest_controls_dirty |= *mine != before;
                    }
                }
                Some((slot, guest)) => {
                    if (lobby || menu || (couch && self.page == Page::Pause))
                        && pressed(Button::East)
                    {
                        leave.push(guest.number);
                    } else if guest.local_id().is_some() && !local_riding {
                        // No local ticks consume button edges while paused. Drop
                        // them here. LAN guests keep riding through P1's menus.
                        guest.release_pad();
                    } else {
                        guest.read_pad(other, self.settings.guest_pad(slot), practice);
                    }
                }
                None if (recovering || lobby || couch) && pressed(Button::North) => {
                    join.push(other.id);
                }
                None => {}
            }
        }
        if sheet_closed && self.guest_controls_dirty {
            self.save();
        }
        for number in leave {
            self.drop_guest(number);
        }
        // QA: PECK_QA_GUEST=1 adds one padless guest in the lobby, for headless checks.
        if lobby
            && self.guests.is_empty()
            && std::env::var_os("PECK_QA_GUEST").is_some()
            && let Some(door) = self.lan_door.clone()
        {
            self.guests.push(guest::Guest::join(
                &data_dir(),
                None,
                &door,
                self.settings.livery,
                2,
            )?);
        }
        for id in join {
            if let Some(guest) = self.guests.iter_mut().find(|g| missing(g, &pad.others)) {
                let old = guest.pad.replace(id).expect("missing guest pad");
                if let Some(gamepad) = &mut self.gamepad {
                    gamepad.claim(id);
                    gamepad.release(old);
                }
                continue;
            }
            if couch {
                // Riders 2 to 4, beside player 1 in the game on this machine.
                if !self.join_couch(Some(id))? {
                    break;
                }
                continue;
            }
            let Some(door) = self.lan_door.clone().filter(|_| lobby) else {
                break;
            };
            let Some(number) = self.free_guest_number() else {
                self.status = format!("Up to {} players can share this screen.", MAX_GUESTS + 1);
                break;
            };
            let guest =
                guest::Guest::join(&data_dir(), Some(id), &door, self.settings.livery, number)?;
            if let Some(gamepad) = &mut self.gamepad {
                gamepad.claim(id);
            }
            if Some(id) == main_pad {
                // Player 1 is on keyboard and mouse now: show those prompts.
                self.clear_pad_controls();
                self.settings.controller_active = false;
            }
            self.guests.push(guest);
            self.guests.sort_by_key(|g| g.number);
            self.status = format!("Player {number} joined.");
        }
        Ok(())
    }

    fn drop_guest(&mut self, number: usize) {
        let Some(index) = self.guests.iter().position(|g| g.number == number) else {
            return;
        };
        let guest = self.guests.remove(index);
        if self.guest_sheets[guest.slot()].take().is_some() && self.guest_controls_dirty {
            self.save();
        }
        if let (Some(Link::Local(o)), Some(rider)) = (&mut self.link, guest.local_id()) {
            o.leave(rider);
        }
        if let (Some(gamepad), Some(id)) = (&mut self.gamepad, guest.pad) {
            gamepad.release(id);
        }
    }

    fn reset_training_aim(&mut self) {
        if self.mode == Choice::Practice {
            let start = Rider::spawn(1, 0);
            self.yaw = f32::from(start.yaw) / 10430.378;
            self.pitch = f32::from(start.pitch) / 20860.75;
            if let Some(scene) = self.display.as_mut().and_then(|d| d.scene.as_mut()) {
                scene.clear_motion_history();
            }
        }
    }

    fn ride_button(&mut self, binding: &str, pressed: bool) {
        if let Some(action) = self.settings.bindings.action(binding) {
            if action == 9 && pressed {
                self.reset_training_aim();
            }
            let latches = self.settings.accessibility.latches();
            if action == controls::RUN_BACKWARD && pressed {
                self.pad_controls.brake();
            }
            self.controls.press(action, pressed, latches);
        }
    }
    fn tick_input(&mut self) -> Input {
        if !self.riding_input() {
            self.wheel = 0.;
            return self.steered_input(self.aim(), 0);
        }
        if let Some(own) = self.view().and_then(|v| v.latest.as_ref()).map(|s| s.own) {
            // A death, an unseat or a course retry lets go of toggles and Cruise.
            let down = own.hp <= 0 || own.kit.foot_ticks > 0;
            self.controls.observe(own.spawn_tick, down);
            self.pad_controls.observe(own.spawn_tick, down);
        }
        // Stick reverse also releases a keyboard-latched run before sampling.
        if self.pad_drive.y <= -controls::STICK_BRAKE {
            self.controls.brake();
        }
        let mut keyboard = self.controls.next_tick();
        let mounted_gadgets = self.view().is_some_and(|v| {
            v.latest.as_ref().is_some_and(|frame| {
                let rider = v.predicted.unwrap_or(frame.own);
                // From v68 right click pecks in every mode, crates or not.
                (pickups::weapon_crate_rules(frame)
                    || (frame.version >= peck_session::WEAPONS_VERSION && !frame.practice))
                    && rider.hp > 0
                    && rider.dead == 0
                    && rider.kit.foot_ticks == 0
            })
        });
        if mounted_gadgets {
            // The keyboard's mount backup yields to the gadget binding in the saddle.
            // Sample the pad separately so its Use button keeps both jobs.
            keyboard &= !(1 << controls::USE_ACTION);
            if keyboard & (1 << controls::GADGET) != 0 {
                keyboard |= 1 << controls::USE_ACTION;
            }
        }
        let actions = keyboard | self.pad_controls.next_tick();
        let latches = self.settings.accessibility.latches();
        let drive = self.pad_controls.cruise_stick(self.pad_drive, latches);
        // The cake carrier fires only the starter: predict what the authority allows.
        let carrying = matches!(&self.link, Some(Link::Local(o))
            if o.runner.game.cake_carrier().is_some()
                && o.runner.game.cake_carrier() == o.view.latest.as_ref().map(|s| s.id));
        let mut input = controls::ride_input(actions, drive, carrying, self.aim());
        let steps = self.wheel.trunc() as i32;
        self.wheel -= steps as f32;
        if steps != 0
            && !carrying
            && input.equipment_slot() == 0
            && input.buttons & peck_session::CYCLE == 0
            && let Some(r) = self
                .view()
                .and_then(|v| v.predicted.or_else(|| v.latest.as_ref().map(|s| s.own)))
            && r.hp > 0
        {
            let sling = self
                .view()
                .and_then(|v| v.latest.as_ref())
                .is_some_and(|s| s.version >= peck_session::WEAPONS_VERSION);
            if let Some(slot) = wheel_slot(r.kit, steps, sling) {
                input.slot |= slot;
                self.empty_wheel_until = 0.;
            } else {
                self.empty_wheel_until = self.animation_clock + 2.;
            }
        }
        self.steered_input(input, actions)
    }
    fn steered_input(&mut self, input: Input, actions: u32) -> Input {
        let own = breakaway_rider(self.view());
        let pressed = |action: usize| actions & (1 << action) != 0;
        let input = self.steering.tick(
            own.as_ref(),
            pressed(steering::LOOK_AROUND),
            pressed(steering::RECENTRE),
            &mut self.yaw,
            &mut self.pitch,
            input,
        );
        let input = match own.filter(|_| self.charging()) {
            Some(own) => steering::charge(self.charge_map(), &own, &mut self.yaw, input),
            None => input,
        };
        self.held_forward = input.forward > 0;
        input
    }
    fn charge_map(&self) -> peck_session::ArenaId {
        self.view()
            .and_then(|v| v.latest.as_ref())
            .map_or_else(Default::default, |s| s.arena.map)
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
    fn align_spawn_view(&mut self) {
        let Some(frame) = self.view().and_then(|v| v.latest.as_ref()) else {
            return;
        };
        let rider = frame.own;
        let mut last_seen = self.last_seen;
        let remounted = last_seen.remounted(frame);
        let new_life = !self.aligned || rider.spawn_tick != self.spawn_tick;
        let (yaw, pitch) = if new_life && !(self.aligned && remounted) {
            if !self.aligned && !frame.practice {
                frame.arena.map.preload_return_routes();
            }
            if self.aligned {
                (respawn_yaw(frame), 0.)
            } else {
                (
                    f32::from(rider.yaw) / 10430.378,
                    f32::from(rider.pitch) / 20860.75,
                )
            }
        } else {
            // The same life, or back in the saddle: keep looking where
            // you were looking.
            (self.yaw, self.pitch)
        };
        self.last_seen = last_seen;
        self.yaw = yaw;
        self.pitch = pitch;
        self.spawn_tick = rider.spawn_tick;
        self.aligned = true;
    }
    /// LAN room discovery, as the signed-in player when there is one.
    fn browse(&self) -> Result<Browse> {
        let browse = Browse::new(&data_dir())?;
        Ok(match self.account.identity_for_play() {
            Some(me) => browse.with_identity(me),
            None => browse,
        })
    }
    fn social_page(page: Page) -> bool {
        matches!(
            page,
            Page::Friends | Page::FriendLink | Page::PlayedWith | Page::Keeps | Page::Passes
        )
    }
    /// The key to join a room with: the signed-in player's, else a new
    /// throwaway one (kept for a Rejoin, never written down).
    fn play_identity(&self) -> Identity {
        self.account
            .identity_for_play()
            .unwrap_or_else(Identity::ephemeral)
    }
    /// Join a room as a guest through `door` (a LAN invite or an internet
    /// room's code), as `me`, remembering both so the Join page can offer
    /// Rejoin if the link drops.
    fn join_room(&mut self, door: rejoin::Door, me: Identity, mode: Choice) {
        let client = match &door {
            rejoin::Door::Dial(addr, token) => {
                self.lan_door = Some(guest::Door::Dial(*addr, token.clone()));
                Client::dial_as(&data_dir(), *addr, token, Some(&me))
            }
            rejoin::Door::Code(code) => {
                self.lan_door = Some(guest::Door::Code(code.clone()));
                Client::code_as(&data_dir(), code, Some(&me))
            }
            // A Keep is joined by its own search ([`Self::join_keep`]).
            rejoin::Door::Keep(..) => return,
        }
        .with_character(self.character())
        .with_reconnect();
        self.played_recorded = false;
        self.social.new_room();
        self.last_room = Some(rejoin::LastRoom {
            door,
            identity: Some(me),
        });
        self.link = Some(Link::Lan {
            host: None,
            client: Some(client),
        });
        self.mode = mode;
        self.reset();
        self.set_page(Page::Waiting);
    }
    /// Join a Keep with a pass, as this install's own key (signed in or not):
    /// a pass belongs to the first player who uses it. The Keep's room is
    /// looked for on this network first, then (when this player may go
    /// online) on the relays: see [`keeps::Search`].
    fn join_keep(&mut self, host_key: [u8; 32], secret: [u8; 32]) -> Result<()> {
        crate::diag!("keeps: joining {}", keeps::describe(&host_key));
        // Split-screen players can't follow: a pass is for one player.
        self.lan_door = None;
        self.last_room = Some(rejoin::LastRoom {
            door: rejoin::Door::Keep(host_key, secret),
            identity: None,
        });
        self.played_recorded = false;
        self.social.new_room();
        self.social.joining = Some((host_key, secret));
        self.social.keep_search = Some(keeps::Search::new(
            &data_dir(),
            host_key,
            secret,
            self.account.online_allowed(),
        ));
        self.link = Some(Link::Lan {
            host: None,
            client: None,
        });
        self.mode = Choice::Address;
        self.reset();
        self.set_page(Page::Waiting);
        self.status = "Looking for the Keep on this network…".into();
        Ok(())
    }
    /// A pass join under way: once the LAN has been listened to, start its
    /// next attempt whenever the last one failed before a seat; stop once
    /// seated or gone.
    fn drive_keep_search(&mut self) -> Result<()> {
        let character = self.character();
        let Some(search) = &mut self.social.keep_search else {
            return Ok(());
        };
        let Some(Link::Lan { host: None, client }) = &mut self.link else {
            self.social.keep_search = None;
            return Ok(());
        };
        if let Some(c) = client {
            if c.id.is_some() {
                self.social.keep_search = None;
            }
            return Ok(());
        }
        if !search.ready() {
            self.status = "Looking for the Keep on this network…".into();
            return Ok(());
        }
        match search.next(account::unix_now()) {
            Some(attempt) => {
                let me = self.account.identity_for_keep();
                *client = Some(
                    search
                        .client(attempt, &data_dir(), &me)
                        .with_character(character)
                        .with_reconnect(),
                );
                Ok(())
            }
            None => {
                let why = search.failure(self.social.keep_failed.take().as_deref());
                self.social.keep_search = None;
                self.social.joining = None;
                Err(why.into())
            }
        }
    }
    /// Public rooms: join a listed room (by its code, as any code is
    /// joined), Quick play, and the host's "List publicly".
    fn choose_public(&mut self, opt: Choice) -> Result<()> {
        let unix = account::unix_now();
        match opt {
            Choice::PublicRoom(i) => {
                self.address = self
                    .social
                    .public
                    .code(Some(i), unix)
                    .ok_or("That room is no longer listed")?;
                self.choose_quietly(Choice::Address)
            }
            Choice::QuickPlay => match self.social.public.code(None, unix) {
                Some(code) => {
                    self.address = code;
                    self.choose_quietly(Choice::Address)
                }
                None => self.choose_quietly(Choice::HostPublic),
            },
            Choice::HostPublic => {
                self.settings.lan_online = true;
                self.social.public.list_next = true;
                self.choose_quietly(Choice::SelectHost)
            }
            Choice::ListPublicly(on) => {
                if let Some(Link::Lan {
                    host: Some(host), ..
                }) = &mut self.link
                {
                    host.list_publicly(on);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }
    /// Whose Keep is open now: looked for while Join a match, My Keeps or
    /// Friends is open, and stopped as soon as none is.
    fn drive_presence(&mut self) {
        if !presence_page(self.page) {
            if self.social.presence.active() {
                self.social.presence.stop();
            }
            return;
        }
        let keeps: Vec<([u8; 32], [u8; 32])> =
            self.social.keeps.iter().filter_map(|k| k.keys()).collect();
        // The Join page hears the LAN already: share it.
        let lan = match &self.link {
            Some(Link::Search(b)) => Some(b.rooms.as_slice()),
            _ => None,
        };
        let online = self.account.online_allowed();
        self.social
            .presence
            .tick(Instant::now(), &keeps, online, lan);
    }
    /// A Keep sent this rider a pass back: save it to My Keeps, once.
    fn save_keep_passes(&mut self) {
        let (passes, host) = match &mut self.link {
            Some(Link::Lan {
                client: Some(c), ..
            }) if !c.keep_passes.is_empty() => (std::mem::take(&mut c.keep_passes), c.host.clone()),
            _ => return,
        };
        let keep = host
            .as_ref()
            .and_then(|h| self.account.check(h))
            .map(|c| format!("{}'s Keep", account::clean(&c.name)));
        for (host_key, secret) in passes {
            let known = keeps::load(&data_dir())
                .iter()
                .any(|k| k.keys() == Some((host_key, secret)));
            match keeps::record_join(
                &data_dir(),
                &host_key,
                &secret,
                keep.as_deref(),
                account::unix_now(),
            ) {
                Ok(_) => {
                    crate::diag!(
                        "keeps: saved {} from its pass back",
                        keeps::describe(&host_key)
                    );
                    self.social.keeps = keeps::load(&data_dir());
                    if !known {
                        // A signed-out host has no name, only a key: say what it is.
                        self.social.keep_saved = Some(match &keep {
                            Some(name) => format!("{name} is in My Keeps"),
                            None => "A pass back to this room is in My Keeps".to_owned(),
                        });
                    }
                }
                Err(e) => crate::diag!("keeps: couldn't save {}: {e}", keeps::describe(&host_key)),
            }
        }
    }
    /// The match in this hosted room ended: hand each rider who has no way
    /// back a pass to this Keep (Passes → Give riders a pass back).
    fn give_return_passes(&mut self) {
        if !self.settings.give_return_passes {
            return;
        }
        let Some(Link::Lan {
            host: Some(h),
            client,
        }) = &self.link
        else {
            return;
        };
        // This window's own riders are the host, not guests.
        let own: Vec<u64> = client
            .iter()
            .filter_map(|c| c.id)
            .chain(
                self.guests
                    .iter()
                    .filter_map(|g| g.client().and_then(|c| c.id)),
            )
            .collect();
        let now = account::unix_now();
        for (&id, persona) in &h.personas {
            if own.contains(&id) || h.admitted.contains_key(&id) {
                continue;
            }
            let (who, name) = match self.account.check(persona) {
                Some(c) => (Some(c.info.persona.to_hex()), account::clean(&c.name)),
                None => (None, String::new()),
            };
            match self.social.passes.give_back(
                who.as_deref(),
                &keeps::hex(&persona.pubkey),
                &name,
                now,
            ) {
                Ok(Some(secret)) => h.send_keep_pass(id, secret),
                Ok(None) => {}
                Err(e) => crate::diag!("passes: no pass back for rider {id}: {e}"),
            }
        }
    }
    /// Seated in a Keep joined with a pass: save it to My Keeps.
    fn save_keep(&mut self) {
        let Some((host_key, secret)) = self.social.joining else {
            return;
        };
        let host = match &self.link {
            Some(Link::Lan {
                client: Some(c), ..
            }) if c.id.is_some() => c.host.clone(),
            _ => return,
        };
        self.social.joining = None;
        let name = host
            .as_ref()
            .and_then(|h| self.account.check(h))
            .map(|c| format!("{}'s Keep", account::clean(&c.name)));
        match keeps::record_join(
            &data_dir(),
            &host_key,
            &secret,
            name.as_deref(),
            account::unix_now(),
        ) {
            Ok(_) => crate::diag!("keeps: saved {}", keeps::describe(&host_key)),
            Err(e) => crate::diag!("keeps: couldn't save {}: {e}", keeps::describe(&host_key)),
        }
    }
    /// Keep the highest build seen: named by a room listed on newer rules,
    /// or by the opt-in update check. Home's chip follows it.
    fn note_newer_builds(&mut self) {
        let mut heard = self.social.public.newer_builds(account::unix_now());
        if let Some(latest) = self
            .update_check
            .tick(self.settings.check_updates, || update::GitHub)
        {
            heard.push(latest);
        }
        let mut changed = false;
        for build in heard {
            let seen = &self.settings.newest_seen;
            if update::newer(update::THIS, &build)
                && (update::parse(seen).is_none() || update::newer(seen, &build))
            {
                self.settings.newest_seen = build;
                changed = true;
            }
        }
        if changed {
            self.save();
        }
    }
    /// Another launch asked for this window: bring it to the front.
    fn raise_window(&self) {
        if let Some(d) = &self.display {
            d.window.set_minimized(false);
            d.window.set_visible(true);
            d.window.focus_window();
            d.window
                .request_user_attention(Some(winit::window::UserAttentionType::Informational));
        }
        self.request_redraw();
    }
    /// A link another launch handed over, or one that waited for a match to end.
    fn open_forwarded_link(&mut self) {
        if self.social.inbox_at.elapsed() >= std::time::Duration::from_secs(1) {
            self.social.inbox_at = Instant::now();
            match social::take_forwarded(&data_dir()) {
                Some(social::Forwarded::Link(link)) => {
                    self.social.pending_link = Some(link);
                    self.raise_window();
                }
                Some(social::Forwarded::Raise) => self.raise_window(),
                None => {}
            }
        }
        if matches!(
            self.page,
            Page::Play | Page::Pause | Page::Waiting | Page::Replay
        ) || self.pending_scene.is_some()
        {
            return;
        }
        let Some(link) = self.social.pending_link.take() else {
            return;
        };
        self.address = link;
        self.choosing = true;
        let result = if keeps::is_pass_link(&self.address) {
            self.choose(Choice::Keeps)
                .and_then(|()| self.choose(Choice::Address))
        } else {
            self.choose(Choice::Friends)
                .and_then(|()| self.choose(Choice::OpenFriendLink))
        };
        self.choosing = false;
        if let Err(e) = result {
            self.status = e.to_string();
        }
    }
    /// Check the hosted room's riders' attestations when they change. A
    /// guest meets the host and the other signed-in riders the host passed
    /// on (each attestation checked here: a host can't make one up).
    fn check_roster(&mut self) {
        // Tell the room this player's own name; a My Signet name travels
        // with its persona instead.
        let typed = if self.account.signed_in() {
            None
        } else {
            self.settings.local_name()
        };
        match &mut self.link {
            Some(Link::Lan {
                client: Some(c), ..
            }) => {
                c.set_name(typed.as_deref().unwrap_or_default());
                self.typed_names = c
                    .names()
                    .iter()
                    .map(|(&id, name)| (id, account::clean(name)))
                    .collect();
            }
            _ => self.typed_names.clear(),
        }
        if let Some(Link::Lan {
            host: None,
            client: Some(c),
        }) = &self.link
        {
            let new: Vec<peck_session::PeerPersona> = c
                .host
                .iter()
                .cloned()
                .chain(c.riders())
                .filter(|p| !self.social.met.iter().any(|m| m.pubkey == p.pubkey))
                .collect();
            if !new.is_empty() {
                self.social.meet(new);
            }
        }
        // Each seat's persona: at the host, what each seat showed; at a
        // guest, the persona the host passed on for the key it names a seat
        // by (the host's own player carries the room's key).
        if let Some(Link::Lan {
            host: Some(h),
            client: Some(c),
        }) = &mut self.link
            && let Some(id) = c.id
        {
            h.set_own_seat(id);
        }
        let hosting = matches!(self.link, Some(Link::Lan { host: Some(_), .. }));
        let (personas, own) = match &self.link {
            Some(Link::Lan {
                host: Some(h),
                client,
            }) => (
                std::borrow::Cow::Borrowed(&h.personas),
                client.as_ref().and_then(|c| c.id),
            ),
            Some(Link::Lan {
                host: None,
                client: Some(c),
            }) => {
                let known: Vec<peck_session::PeerPersona> =
                    c.host.iter().cloned().chain(c.riders()).collect();
                let seated = c
                    .seats()
                    .iter()
                    .filter(|s| Some(s.id) != c.id)
                    .filter_map(|s| {
                        let key = s.key?;
                        let persona = known.iter().find(|p| p.pubkey == key)?;
                        Some((s.id, persona.clone()))
                    })
                    .collect();
                (std::borrow::Cow::Owned(seated), c.id)
            }
            _ => {
                self.roster_checked.clear();
                self.roster_names.clear();
                return;
            }
        };
        // Again each second: attestations expire, and names looked up since show.
        let due = self
            .roster_at
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(1));
        if *personas != self.roster_checked || (due && !personas.is_empty()) {
            if hosting {
                self.social.meet(personas.values().cloned());
            }
            self.roster_checked = personas.into_owned();
            self.roster_names = account::roster_names(&mut self.account, &self.roster_checked);
            self.roster_at = Some(Instant::now());
        }
        // This player's own seat: their own name, while signed in.
        if let Some(id) = own {
            match self
                .account
                .signed_in()
                .then(|| self.account.display_name())
                .flatten()
                .map(|n| account::clean(&n))
                .filter(|n| !n.is_empty())
            {
                Some(name) => {
                    self.roster_names.insert(id, name);
                }
                None => {
                    self.roster_names.remove(&id);
                }
            }
        }
    }
    /// The names to show in place of characters: a saved replay's, else
    /// what the room's riders typed, with checked My Signet names on top.
    fn shown_names(&self) -> std::collections::BTreeMap<u64, String> {
        if let Some(Link::Playback(viewer)) = &self.link {
            return viewer.names.clone();
        }
        let mut names = self.typed_names.clone();
        names.extend(self.roster_names.clone());
        names
    }
    /// The names a replay card keeps: the room's, and this player's own.
    fn card_names(&self) -> std::collections::BTreeMap<u64, String> {
        let mut names = self.shown_names();
        let own = self
            .account
            .signed_in()
            .then(|| self.account.display_name())
            .flatten()
            .map(|n| account::clean(&n))
            .or_else(|| self.settings.local_name());
        if let (Some(snapshot), Some(name)) = (self.view().and_then(|v| v.latest.as_ref()), own) {
            names.entry(snapshot.id).or_insert(name);
        }
        names
    }
    /// The seats of this window's own players: its own client and its
    /// split-screen guests.
    fn own_seats(&self) -> Vec<u64> {
        let own = match &self.link {
            Some(Link::Lan {
                client: Some(c), ..
            }) => c.id,
            _ => None,
        };
        own.into_iter()
            .chain(
                self.guests
                    .iter()
                    .filter_map(|g| g.client().and_then(|c| c.id)),
            )
            .collect()
    }
    /// Hosting: the riders the host may remove (every guest's seat, held
    /// ones too; never this window's own players).
    fn removable_riders(&self) -> Vec<u64> {
        let Some(Link::Lan { host: Some(h), .. }) = &self.link else {
            return Vec::new();
        };
        let own = self.own_seats();
        h.personas
            .keys()
            .copied()
            .filter(|id| !own.contains(id))
            .collect()
    }
    /// A rider as the host's notices name them: the person, when their My
    /// Signet note checks out, else their character.
    fn seat_name(&mut self, event: &SeatEvent) -> String {
        let checked = event.persona.as_ref().and_then(|p| {
            account::roster_names(
                &mut self.account,
                &std::collections::BTreeMap::from([(event.id, p.clone())]),
            )
            .remove(&event.id)
        });
        checked
            .or_else(|| self.shown_names().remove(&event.id))
            .map(|n| account::clean(&n))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| {
                let character = usize::from(event.character).min(garage::COUNCIL.len() - 1);
                garage::COUNCIL[character].name.clone()
            })
    }
    /// Hosting: the room's seat news as a notice, by the riders' names.
    fn seat_news(&mut self, events: Vec<SeatEvent>) {
        if !matches!(self.link, Some(Link::Lan { host: Some(_), .. })) {
            self.room_news = None;
            return;
        }
        let own = self.own_seats();
        for event in events.iter().filter(|e| !own.contains(&e.id)) {
            let name = self.seat_name(event);
            let line = rejoin::seat_notice(&name, event.change, SEAT_HOLD);
            self.room_news = Some((line, Instant::now()));
        }
        if self
            .room_news
            .as_ref()
            .is_some_and(|(_, at)| at.elapsed() >= rejoin::NEWS_FOR)
        {
            self.room_news = None;
        }
    }
    /// A match started: the signed-in riders in it go in the played-with book.
    fn record_played_with(&mut self) {
        if self.played_recorded || !self.account.signed_in() {
            return;
        }
        self.played_recorded = true;
        let peers: Vec<peck_session::PeerPersona> = match &self.link {
            Some(Link::Lan { host: Some(h), .. }) => h.personas.values().cloned().collect(),
            Some(Link::Lan {
                client: Some(c), ..
            }) => c.host.iter().cloned().chain(c.riders()).collect(),
            _ => Vec::new(),
        };
        self.account.record_played_with(&peers);
        self.account.record_played(&peers);
    }
    /// "I have added you", both ways, while signed-in riders share a room:
    /// check what the host passed on, and tell each rider in the room you
    /// have added (once per room; at once after Add friend). Nothing goes to
    /// a host that hasn't shown it takes it.
    fn exchange_added_you(&mut self) {
        let (room, riders, incoming) = match &mut self.link {
            Some(Link::Lan { host: Some(h), .. }) => (
                h.host_key,
                h.personas.values().cloned().collect::<Vec<_>>(),
                std::mem::take(&mut h.added_you),
            ),
            Some(Link::Lan {
                host: None,
                client: Some(c),
            }) if c.id.is_some() && c.host_shares_riders => {
                let Some(host) = c.host.clone() else { return };
                let mut riders = c.riders();
                riders.push(host.clone());
                (host.pubkey, riders, std::mem::take(&mut c.added_you))
            }
            _ => return,
        };
        for statement in incoming {
            self.account.take_added_you(&statement, &riders, &room);
        }
        let due = self
            .social
            .added_at
            .is_none_or(|at| at.elapsed() >= std::time::Duration::from_secs(1));
        if !due || !self.account.attested() {
            return;
        }
        self.social.added_at = Some(Instant::now());
        for peer in &riders {
            if self.social.told.contains(&(room, peer.pubkey)) {
                continue;
            }
            let Some((to, statement)) = self.account.added_you_for(peer, &room) else {
                continue;
            };
            let sent = match &mut self.link {
                Some(Link::Lan { host: Some(h), .. }) => {
                    h.send_added_you(to, statement);
                    true
                }
                Some(Link::Lan {
                    client: Some(c), ..
                }) => c.send_added_you(to, &statement),
                _ => false,
            };
            if sent {
                if self.social.told.len() >= 256 {
                    self.social.told.clear();
                }
                self.social.told.insert((room, peer.pubkey));
            }
        }
    }
    /// Write the card for a recording as it starts (once per recording; a
    /// rematch starts a new one).
    fn note_recording(&mut self) {
        let Some((path, None)) = self.link.as_ref().and_then(Link::recording) else {
            return;
        };
        if self.noted_recording.as_deref() == Some(path) {
            return;
        }
        let path = path.to_owned();
        let names = self.card_names();
        if let Some((recording, mut meta)) = self.link.as_ref().and_then(Link::start_card)
            && recording.is_file()
            && replay_files::read_meta(&recording).is_none()
            && let Err(error) = {
                meta.names = names;
                replay_files::write_meta(&recording, &meta)
            }
        {
            crate::diag!("replays: couldn’t write a replay card: {error}");
        }
        self.noted_recording = Some(path);
    }
    fn finish_match_result(&mut self, summary: &progression::MatchSummary) {
        if let (Some(card), Some(view)) =
            (self.link.as_ref().and_then(Link::start_card), self.view())
        {
            let result =
                replay_files::ReplayResult::from_standings(summary, view.scores.values().copied());
            save_result(Some(card), result, self.card_names());
        }
        if self.mode != Choice::Practice {
            let settled = settlement::finish(
                &mut self.settings,
                summary,
                self.standard_ride && self.mode == Choice::Bots,
                progression::now(),
            );
            self.next_ride = settled.next_ride;
            self.xp_report = Some(settled.report);
        }
        self.save();
    }
    fn finish_lan_match(&mut self) {
        let Some(Link::Lan {
            client: Some(client),
            ..
        }) = &self.link
        else {
            return;
        };
        // The report lasts until the next match. A rider can be in a pause
        // submenu when the room finishes, and the next lobby clears the view.
        if self.xp_report.is_none()
            && client.view.finished.is_some()
            && let Some(summary) = progression::MatchSummary::from_view(
                &client.view,
                self.match_peak
                    .max(client.view.latest.as_ref().map_or(0., |s| s.own.speed())),
                None,
            )
        {
            self.finish_match_result(&summary);
            if let Some(sound) = &self.sound {
                sound.call(2, self.settings.race_calls_volume());
                sound.result_sting(summary.won, self.settings.music_volume());
            }
            self.begin_finale();
        }
    }
    fn advance(&mut self, dt: f32) -> Result<()> {
        // Split-screen players belong to a LAN room or a couch game on this
        // machine (and the menus that start one): leaving it lets them go.
        let lan = matches!(self.link, Some(Link::Lan { .. }));
        if !lan {
            self.lan_door = None;
        }
        let couch = self.couch_keeps();
        let leaving: Vec<_> = self
            .guests
            .iter()
            .filter(|g| if g.local_id().is_some() { !couch } else { !lan })
            .map(|g| g.number)
            .collect();
        for number in leaving {
            self.drop_guest(number);
        }
        if let Some(news) = self.media.poll(self.page == Page::ReplayLibrary) {
            self.status = news;
        }
        if let Some(scan) = &self.replay_scan {
            use std::sync::mpsc::TryRecvError;
            for _ in 0..16 {
                match scan.try_recv() {
                    Ok(viewer::ScanItem::Replay(entry)) => self.saved_replays.push(entry),
                    Ok(viewer::ScanItem::Unreadable(found)) => {
                        self.replay_unreadable = Some(found);
                    }
                    Ok(viewer::ScanItem::Listed) => self.replay_listed = true,
                    Ok(viewer::ScanItem::Meta(path, meta)) => {
                        if let Some(entry) = self.saved_replays.iter_mut().find(|e| e.path == path)
                        {
                            entry.kind = meta.kind.unwrap_or(entry.kind);
                            entry.meta = Some(meta);
                        }
                    }
                    Err(TryRecvError::Disconnected) => {
                        self.replay_scan = None;
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                }
            }
        }
        self.note_recording();
        let mut join = None;
        if let Some(Link::Search(b)) = &mut self.link {
            if self.mode == Choice::QuickJoin {
                if let Some((addr, client)) = b.poll_room() {
                    self.lan_door = Some(guest::Door::Room(addr));
                    self.last_room =
                        b.rooms
                            .iter()
                            .find(|r| r.addr == addr)
                            .map(|r| rejoin::LastRoom {
                                door: rejoin::Door::Dial(r.addr, r.token.clone()),
                                identity: Some(b.identity().clone()),
                            });
                    join = Some(client.with_character(self.character()).with_reconnect());
                }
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
        let character = self.character();
        let mut back_to_lobby = false;
        let mut match_ended = false;
        let mut seat_news = Vec::new();
        let mut lost_guests = Vec::new();
        if let Some(Link::Lan { host, client }) = &mut self.link {
            if let Some(h) = host {
                h.poll()?;
                seat_news.append(&mut h.seat_events);
                if let Some(address) = &h.address {
                    if self.page == Page::Waiting {
                        // An internet room's code arrives after its LAN address.
                        self.host_invite = h.invitation();
                    }
                    if client.is_none() {
                        if std::env::args().nth(1).as_deref() == Some("--host") {
                            println!(
                                "Manual LAN join: port {}, token {}",
                                address.socket.port(),
                                address.token
                            );
                        }
                        *client = h
                            .window_client(&data_dir())
                            .map(|c| c.with_character(character));
                        self.lan_door =
                            Some(guest::Door::Dial(address.socket, address.token.clone()));
                    }
                    // The token changes between matches: a redial uses today's.
                    if let Some(c) = client {
                        c.set_lan_token(&address.token);
                    }
                }
            }
            for g in &mut self.guests {
                if let Err(error) = g.poll(dt) {
                    lost_guests.push((g.number, error));
                }
            }
            let mut pass_try_failed = false;
            if let Some(c) = client {
                let old_countdown = c.lobby.as_ref().and_then(|lobby| lobby.countdown);
                let was_finished = c.view.finished.is_some();
                if c.closed.is_none()
                    && let Err(error) = c.poll()
                {
                    if c.id.is_none() && self.social.joining.is_some() {
                        if self.social.keep_search.is_some() {
                            // On to the next room, or the relays.
                            self.social.keep_failed = Some(error.to_string());
                            pass_try_failed = true;
                        } else {
                            self.social.joining = None;
                            return Err(keeps::failure_text(&error.to_string()).into());
                        }
                    } else if c.view.finished.is_none() {
                        // A client dials back on its own while the seat is
                        // held (see `peck_session::Reconnecting`): this is the
                        // end of the link. A guest that didn't reconnect is
                        // offered a Rejoin while the host holds the seat.
                        if host.is_some() {
                            // This window's link to its own room: it closes
                            // with the window. Never "join again" to a host.
                            return Err(rejoin::host_lost(&error.to_string()).into());
                        }
                        if c.link_lost
                            && c.id.is_some()
                            && let Some(room) = self.last_room.clone()
                        {
                            self.rejoin = Some(rejoin::Rejoin::after_drop(
                                room,
                                Instant::now(),
                                &mut c.view,
                                self.match_peak,
                                self.rejoin.take().filter(|_| self.mode == Choice::Rejoin),
                            ));
                        }
                        return Err(error);
                    } else {
                        // The results stay up; the room is gone.
                        c.status = error.to_string();
                        c.closed = Some(error.to_string());
                    }
                }
                match_ended = host.is_some() && !was_finished && c.view.finished.is_some();
                // The first frame of the next match may arrive in the same poll
                // as its lobby and clear the lobby again.
                back_to_lobby = was_finished && c.view.finished.is_none();
                let countdown = c.lobby.as_ref().and_then(|lobby| lobby.countdown);
                if countdown != old_countdown
                    && let Some(sound) = &self.sound
                {
                    if countdown.is_some() {
                        sound.grid_signal(self.settings.effects_volume());
                    } else if c.view.latest.is_some() {
                        sound.call(0, self.settings.race_calls_volume());
                    }
                }
                self.status = match c.reconnecting() {
                    Some(r) if host.is_some() => format!(
                        "Reconnecting to your room… {} s",
                        r.seconds_left(Instant::now())
                    ),
                    Some(r) => format!("Reconnecting… {} s", r.seconds_left(Instant::now())),
                    None => c.status.clone(),
                };
                // Back from a reconnect into the room's lobby: the match
                // ended and the room opened again meanwhile.
                back_to_lobby |= (self.page == Page::Play
                    || (self.aligned && split_page(self.page)))
                    && c.reconnecting().is_none()
                    && c.view.latest.is_none()
                    && c.lobby.is_some();
                // The seat reply, first snapshot and catch-up feed can arrive
                // in separate polls, even on the finishing tick.
                if host.is_none()
                    && c.id.is_some()
                    && let Some(offer) = &self.rejoin
                    && (self.mode != Choice::Rejoin
                        || c.lobby.is_some()
                        || offer.resume(&mut c.view, &mut self.match_peak))
                {
                    if self.mode == Choice::Rejoin {
                        self.mode = Choice::Address;
                    }
                    self.rejoin = None;
                }
                c.view.elapse(dt);
                self.finale
                    .recorder
                    .observe(c.view.latest.as_ref(), c.view.kills.records());
            }
            if pass_try_failed {
                *client = None;
            }
        }
        for (number, error) in lost_guests {
            self.drop_guest(number);
            self.status = format!("Player {number} lost the room: {error}");
        }
        self.finish_lan_match();
        if back_to_lobby {
            self.reset();
            self.played_recorded = false;
            self.social.keep_saved = None;
            self.set_page(Page::Waiting);
        }
        self.account.poll();
        // The Daily gorge card is open: friends' times now and then.
        if self.page == Page::Courses
            && ui::courses::Course::from_pick(self.settings.course_pick)
                == ui::courses::Course::Daily
        {
            self.account.daily_look(ghost::today());
        }
        self.check_roster();
        self.seat_news(seat_news);
        self.sync_room_rules();
        self.exchange_added_you();
        self.save_keep();
        self.save_keep_passes();
        if match_ended {
            self.give_return_passes();
        }
        self.drive_keep_search()?;
        self.drive_presence();
        let listing = self.page == Page::Join && self.account.online_allowed();
        self.social
            .public
            .tick(listing, Instant::now(), account::unix_now());
        self.note_newer_builds();
        self.open_forwarded_link();
        if self.page == Page::Waiting && self.view().is_some_and(|v| v.latest.is_some()) {
            self.set_page(Page::Play);
            self.invite_picker = false;
            self.record_played_with();
        }
        self.align_spawn_view();
        let (half_speed, seeking) = if let Some(Link::Playback(viewer)) = &mut self.link {
            let seeking = viewer.seeking();
            if seeking {
                // Seeking verifies a batch of ticks. Run at most one batch per frame.
                viewer.advance()?;
            }
            (viewer.half_speed, seeking)
        } else {
            (false, false)
        };
        self.accum += f64::from(dt) * if half_speed { 0.5 } else { 1. } * self.qa_speed;
        let mut ended = false;
        let mut finish_heat = false;
        let mut training_done = false;
        let mut training_restart = false;
        while self.accum >= 1. / 60. {
            self.accum -= 1. / 60.;
            // A tick that doesn't step a view leaves its rider where it is.
            match &mut self.link {
                Some(Link::Local(o)) => o.view.hold_own(),
                Some(Link::Lan {
                    client: Some(c), ..
                }) => c.view.hold_own(),
                _ => {}
            }
            for g in &mut self.guests {
                g.hold_own();
            }
            let riding = self.riding_input();
            if riding && self.pad_look != glam::Vec2::ZERO {
                let pad = self.settings.pad_controls();
                let assist = pad.aim_assist;
                let targets = self
                    .view()
                    .filter(|_| assist)
                    .and_then(|v| {
                        let scores: Vec<_> = v.scores.values().copied().collect();
                        v.latest.as_ref().map(|s| aim_assist::targets(s, &scores))
                    })
                    .unwrap_or_default();
                let held = self.charging().then_some((self.yaw, self.pitch));
                let (mut yaw, mut pitch) = (self.yaw, self.pitch);
                pad.aim(
                    &mut self.aim_assist,
                    self.pad_look,
                    (&mut yaw, &mut pitch),
                    &targets,
                    DT,
                );
                (self.yaw, self.pitch) = held.unwrap_or((yaw, pitch));
            } else {
                self.aim_assist.reset();
            }
            if self.grid_ticks != 0 && matches!(self.link, Some(Link::Local(_))) {
                if riding {
                    self.grid_ticks -= 1;
                    self.controls.settle();
                    self.pad_controls.settle();
                    for guest in &mut self.guests {
                        guest.settle_grid();
                    }
                    if let Some(sound) = &self.sound {
                        if self.grid_ticks == 0 {
                            sound.call(0, self.settings.race_calls_volume());
                        } else if self.grid_ticks.is_multiple_of(HZ as u16) {
                            sound.grid_signal(self.settings.effects_volume());
                        }
                    }
                }
                continue;
            }
            let i = self.tick_input();
            let couch_live = self.couch_live();
            match &mut self.link {
                Some(Link::Playback(play)) if !seeking => play.advance()?,
                Some(Link::Exhibition(demo)) => {
                    if demo.step()? {
                        ended = true;
                        break;
                    }
                }
                Some(Link::Local(o)) if riding => {
                    let i =
                        if self.mode.is_course() && std::env::var_os("PECK_QA_GALLERY").is_some() {
                            gallery_autopilot(o, i)
                        } else {
                            i
                        };
                    // QA: a script drives player 1, and the camera follows.
                    let i = match &mut self.script {
                        Some(script) => {
                            let bot = script.autopilot.and_then(|skill| {
                                let id = o.view.latest.as_ref()?.id;
                                o.runner.game.autopilot_input(id, skill)
                            });
                            let (mut i, turn) = script.drive(i, bot);
                            if bot.is_some() {
                                self.yaw = f32::from(i.yaw) / 10430.378;
                                self.pitch = f32::from(i.pitch) / 20860.75;
                            } else if turn != 0. {
                                self.yaw += turn;
                                i.yaw = (self.yaw * 10430.378) as i32 as i16;
                            }
                            i
                        }
                        None => i,
                    };
                    // Couch riders' inputs go into the same step.
                    let qa = std::env::var_os("PECK_QA_GALLERY").is_some();
                    for g in &mut self.guests {
                        let Some(rider) = g.local_id() else {
                            continue;
                        };
                        if qa && g.pad.is_none() {
                            // The QA guest rides the autopilot, a lane over.
                            let charge = g
                                .view()
                                .and_then(|v| v.latest.as_ref())
                                .map_or(0, |f| f.own.kit.charge);
                            let input = gallery_autopilot_for(
                                o,
                                rider,
                                charge,
                                3.,
                                peck_session::Input {
                                    seq: i.seq,
                                    livery: g.livery,
                                    ..Default::default()
                                },
                            );
                            g.send(input);
                        } else {
                            g.tick(self.settings.guest_pad(g.slot()), true, DT);
                        }
                        for bytes in g.take_outbox() {
                            o.queue(rider, bytes);
                        }
                    }
                    o.step(i)?;
                    o.view.elapse(DT);
                    if let (Some(script), Some(frame)) = (&mut self.script, &o.view.latest) {
                        script.observe(frame);
                    }
                    for (rider, reliable, bytes) in std::mem::take(&mut o.mail) {
                        if let Some(g) =
                            self.guests.iter_mut().find(|g| g.local_id() == Some(rider))
                        {
                            g.deliver(reliable, &bytes);
                        }
                    }
                    if self.mode == Choice::BasicTraining
                        && let (Some(training), Some(frame)) =
                            (self.training.as_mut(), o.view.latest.as_ref())
                    {
                        if training.observe(frame, o.view.kills.records()).is_some() {
                            if let Some(sound) = &self.sound {
                                sound.grid_signal(self.settings.effects_volume());
                            }
                            if training.is_complete() {
                                training_done = true;
                                break;
                            }
                        }
                        if o.view.finished.is_some() {
                            // The ten-minute limit: begin a new match and keep the step.
                            training_restart = true;
                            break;
                        }
                    }
                    if !matches!(
                        self.mode,
                        Choice::Practice
                            | Choice::TargetPractice
                            | Choice::Gallery
                            | Choice::GorgeRun
                            | Choice::Narrows
                    ) && let Some(id) = o.view.latest.as_ref().map(|s| s.id)
                    {
                        // The in-process authority knows the whole field, where a client's
                        // snapshot leaves out riders it cannot see.
                        let field = o.runner.game.broadcast_frame(id);
                        self.finale
                            .recorder
                            .observe(field.as_ref(), o.view.kills.records());
                    }
                    if self.mode == Choice::Heat {
                        let id = self.settings.pick();
                        let def = cup::def(id);
                        if let Some(r) = o.runner.game.rider(1) {
                            self.cup_peak = self.cup_peak.max(r.speed());
                        }
                        if o.runner.game.tick_no >= def.heat_ticks()
                            || o.view.latest.as_ref().is_some_and(|s| s.outcome.is_some())
                        {
                            o.runner.flush()?;
                            let heat = settlement::heat(
                                &mut self.settings,
                                &o.runner.game,
                                o.view.kills.records(),
                                self.cup_peak,
                                self.match_peak,
                                progression::now(),
                            )
                            .ok_or("Cup rider missing")?;
                            self.cup_rewards = heat.rewards;
                            let card = o
                                .runner
                                .recording_error()
                                .is_none()
                                .then(|| (o.runner.path.clone(), local_card(&o.runner.game)));
                            let name = self.settings.local_name();
                            let names = o.view.latest.as_ref().map(|s| s.id).zip(name);
                            save_result(
                                card,
                                replay_files::ReplayResult::from_summary(&heat.summary),
                                names.into_iter().collect(),
                            );
                            self.xp_report = Some(heat.report);
                            self.save();
                            if let Some(sound) = &self.sound {
                                sound.call(2, self.settings.race_calls_volume());
                            }
                            finish_heat = true;
                            break;
                        }
                    }
                    if o.view.finished.is_some() {
                        break;
                    }
                }
                Some(Link::Lan {
                    client: Some(client),
                    ..
                }) if self.aligned => {
                    client.step(i);
                    // Player 1's pause menu, the pages behind it or a lost window
                    // focus don't stop the others.
                    let guests_riding = couch_live;
                    for g in &mut self.guests {
                        g.tick(self.settings.guest_pad(g.slot()), guests_riding, DT);
                    }
                    if let Some(weapon) = client.view.take_fired_weapon()
                        && riding
                        && !self.occluded
                        && !self.zero_window_size
                    {
                        self.lan_shot = Some((weapon, self.animation_clock));
                        if let (Some(rider), Some(sound)) = (&client.view.predicted, &self.sound) {
                            // The arc's crackle repeats, so it plays softly.
                            let arc = weapon == peck_session::Weapon::Zap;
                            let volume =
                                self.settings.effects_volume() * if arc { 0.35 } else { 1. };
                            let steady = weapon == peck_session::Weapon::Laser
                                && client.view.latest.as_ref().is_some_and(steady_beam);
                            if steady {
                                sound.beam_bite(rider.speed(), volume);
                            } else {
                                sound.fire(weapon, rider.laser_power(), volume);
                            }
                        }
                    }
                }
                _ => {}
            }
            // A local step can deliver the first frame of the next life immediately.
            self.align_spawn_view();
        }
        if training_done {
            self.finish_training();
        }
        if training_restart {
            self.start_training_match()?;
            self.reset();
        }
        if ended {
            self.choose_quietly(Choice::Home)?;
        }
        if finish_heat {
            self.begin_finale();
        }
        if let Some(s) = self.view().and_then(|v| v.latest.as_ref()) {
            let gate = s.trial.gate;
            let tick = s.tick;
            let lap = s.trial.best;
            let splits = s.trial.splits;
            let speed = s.own.speed();
            if let Some(sound) = &self.sound
                && gate != self.last_gate
                && (gate > 0 || lap > 0)
            {
                sound.gate(self.settings.effects_volume());
            }
            self.last_gate = gate;
            if self.page == Page::Play {
                self.match_peak = self.match_peak.max(speed);
            }
            let previous_lap = self.settings.best_lap;
            if lap > 0 && (self.settings.best_lap == 0 || lap < self.settings.best_lap) {
                self.settings.best_lap = lap;
                self.settings.best_splits = splits;
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                    self.settings.best_lap_recording = runner
                        .path
                        .file_name()
                        .filter(|_| runner.recording_error().is_none())
                        .map(|name| name.to_string_lossy().into_owned());
                }
                self.save();
            }
            if lap > 0 && self.mode == Choice::Practice && self.page == Page::Play {
                self.award_course(&progression::CourseSummary::lap(lap, previous_lap));
                self.save();
                if let Some(sound) = &self.sound {
                    sound.call(2, self.settings.race_calls_volume());
                }
                self.set_page(Page::Lap);
            }
            if matches!(self.link, Some(Link::Local(_)))
                && !matches!(self.mode, Choice::BasicTraining | Choice::Heat)
                && matches!(
                    self.page,
                    Page::Play
                        | Page::Pause
                        | Page::Settings
                        | Page::Advanced
                        | Page::Accessibility
                        | Page::Controls
                )
                && let Some(summary) = self.view().and_then(|v| {
                    v.finished?;
                    let cake = match &self.link {
                        Some(Link::Local(o)) => o.runner.game.cake_view(),
                        _ => None,
                    };
                    progression::MatchSummary::from_view(v, self.match_peak, cake.as_ref())
                })
            {
                if let Some(runner) = self.link.as_mut().and_then(Link::recorder) {
                    runner.flush()?;
                }
                if self.mode == Choice::TargetPractice {
                    let run =
                        progression::CourseSummary::range(tick, self.settings.best_range_ticks);
                    if self.settings.best_range_ticks == 0 || tick < self.settings.best_range_ticks
                    {
                        self.settings.best_range_ticks = tick;
                    }
                    self.award_course(&run);
                    self.save();
                } else {
                    self.finish_match_result(&summary);
                }
                if let Some(sound) = &self.sound {
                    sound.call(2, self.settings.race_calls_volume());
                    if self.mode != Choice::TargetPractice {
                        sound.result_sting(summary.won, self.settings.music_volume());
                    }
                }
                if self.mode == Choice::TargetPractice {
                    self.set_page(Page::TargetResults);
                } else {
                    self.begin_finale();
                }
            }
        }
        Ok(())
    }
    fn frame(&mut self) {
        let now = Instant::now();
        self.pause_after_focus_loss(now);
        let dt = (now - self.last).as_secs_f32().min(0.25);
        self.last = now;
        if let Some(display) = &mut self.display {
            display.apply_display_mode(self.settings.fullscreen, self.settings.monitor.as_deref());
            display.apply_window_size(self.settings.output);
            let quality = ui::Quality::read(&self.settings);
            if display.split_active
                && let Some(preset) = self.settings.split_preset
            {
                preset.apply(&mut self.settings);
            }
            let material = (self.settings.texture, scene::anisotropy(&self.settings));
            quality.restore(&mut self.settings);
            if let Err(e) = display.load_scene(material.0, material.1) {
                self.pending_scene = None;
                self.pending_recording = None;
                self.status = format!("Couldn’t prepare the arena. {e}");
            } else if display.scene.is_some()
                && let Some(choice) = self.pending_scene.take()
                && let Err(e) = self.choose_quietly(choice)
            {
                self.status = e.to_string();
            }
        }
        if self.riding_input() || !matches!(self.link, Some(Link::Local(_))) {
            self.animation_clock += dt;
        }
        self.follow_audio();
        self.keep_crash_context();
        if let Err(e) = self.update_gamepad() {
            self.status = e.to_string();
        }
        if std::env::var_os("PECK_QA_GUEST").is_some()
            && let Err(e) = self.qa_couch_guest()
        {
            self.status = e.to_string();
        }
        // QA: PECK_QA_GUEST_SHEET=1 keeps player 2's controls sheet open.
        if std::env::var_os("PECK_QA_GUEST_SHEET").is_some()
            && self.guest_sheets[0].is_none()
            && let Some(guest) = self.guests.iter_mut().find(|g| g.number == 2)
        {
            guest.release_pad();
            self.guest_sheets[0] = Some(ui::GuestSheet::open());
        }
        let notice_age = self.notify();
        let living = self.living_backdrop();
        if living {
            self.backdrop_clock += dt;
            if self.page == Page::Results {
                // Keep the crowd and the idling riders moving behind the results.
                self.animation_clock += dt;
            }
        }
        self.finale.advance(dt);
        if let Err(e) = self.advance(dt) {
            let guest = matches!(self.link, Some(Link::Lan { host: None, .. }));
            let library = self.replay_from_library && matches!(self.link, Some(Link::Playback(_)));
            self.link = None;
            if guest {
                self.mode = Choice::Browse;
                self.set_page(Page::Join);
                self.link = self.browse().ok().map(Link::Search);
            } else if library {
                self.replay_from_library = false;
                self.set_page(Page::ReplayLibrary);
            } else {
                self.set_page(Page::Home);
            }
            self.status = e.to_string();
        }
        // A new shot starts from a clean motion history, in the frame it begins.
        if self.finale.take_changed()
            && let Some(scene) = self.display.as_mut().and_then(|d| d.scene.as_mut())
        {
            scene.clear_motion_history();
        }
        if !self.drawable() {
            self.pad_navigation.clear();
            if let Some(sound) = &mut self.sound {
                sound.suspend();
            }
            self.captions.update(None, Default::default(), &[]);
            return;
        }
        let mut frame = match &self.link {
            Some(Link::Exhibition(demo)) => demo.frame(),
            Some(Link::Playback(play)) => play.frame(),
            _ if matches!(
                self.page,
                Page::Results | Page::Lap | Page::TargetResults | Page::TrainingDone
            ) =>
            {
                self.view().and_then(|v| v.latest.clone())
            }
            _ => self.view().and_then(ClientView::frame),
        };
        // Draw the own rider and the camera between the last two predicted
        // ticks, by the part of a tick left over. Everything else in `frame`
        // stays on whole ticks.
        let tick_fraction = (self.accum * 60.) as f32;
        let own_shift = match &self.link {
            Some(Link::Local(_) | Link::Lan { .. })
                if !matches!(
                    self.page,
                    Page::Results | Page::Lap | Page::TargetResults | Page::TrainingDone
                ) =>
            {
                self.view()
                    .map_or(glam::Vec3::ZERO, |v| v.own_shift_at(tick_fraction))
            }
            _ => glam::Vec3::ZERO,
        };
        if matches!(self.link, Some(Link::Local(_) | Link::Lan { .. }))
            && let Some(frame) = &mut frame
            && frame.own.ack == 0
        {
            // Show the chosen outfit while the first rider input is in flight.
            frame.own.livery = self.settings.livery;
        }
        // King of the Cake is a local mode: the cake comes from the authority.
        if let (Some(Link::Local(o)), Some(frame)) = (&self.link, &mut frame) {
            frame.cake = o.runner.game.cake_view();
            // So is the Gallery. Its targets are pool seats drawn as boards,
            // never as riders.
            frame.gallery = o.runner.game.gallery_view_for(frame.id);
            if frame.gallery.is_some() {
                frame.others.retain(|r| r.id < POOL_FIRST);
            }
        }
        // Keep each finished Gallery run once.
        if let Some(g) = frame.as_ref().and_then(|f| f.gallery.as_ref())
            && let Some(finished) = g.finished
            && self.gallery_recorded != Some((g.runs, finished))
        {
            self.gallery_recorded = Some((g.runs, finished));
            let run = gallery_runs::Run::from_view(g, self.settings.controller_active);
            if let Err(error) =
                gallery_runs::record(&mut self.settings.gallery_runs, run, &data_dir())
            {
                self.status = format!("Couldn’t export this Gallery run. {error}");
            }
            // Keep the best medal at this course and level.
            if let Some(medal) = g.medal() {
                let best = self
                    .settings
                    .course_medals
                    .entry(gallery_runs::medal_key(g))
                    .or_insert(medal);
                *best = (*best).max(medal);
            }
            self.save();
        }
        // The ghost of the best run here rides along, and this run may
        // become it.
        self.ghost_line = ui::GhostLine {
            daily: self.daily,
            ..Default::default()
        };
        if let Some(f) = frame.as_mut()
            && let Some(key) = f.gallery.as_ref().map(|g| ghost::key(g, self.daily))
        {
            self.ghost_line.behind = self.ghosts.observe(f, &key, &data_dir());
            self.ghost_line.best = self.ghosts.best_score();
            self.ghost_line.beaten = self.ghosts.beaten;
            self.ghost_line.rival = self.ghosts.rival_name().map(str::to_owned);
            // A new daily best goes to the friends board (when it is on).
            let fresh = self.ghosts.take_new_best();
            if let Some(day) = self.daily
                && let Some(best) = fresh
            {
                self.account.daily_publish(day, &best);
            }
        }
        // A finished course run pays its XP once, after the ghost has seen it.
        if let Some(g) = frame.as_ref().and_then(|f| f.gallery.as_ref())
            && let Some(finished) = g.finished
            && self.course_awarded != Some((g.runs, finished))
            && g.started.is_some()
        {
            self.course_awarded = Some((g.runs, finished));
            let beat = !g.shared() && self.ghosts.beat_previous;
            let daily = self.daily == Some(ghost::today());
            let run = progression::CourseSummary::run(g, beat, daily);
            self.award_course(&run);
            self.save();
        }
        self.track_challenges(dt);
        // A bell for each hit, a deep one for each rockfall broken.
        if let Some(g) = frame.as_ref().and_then(|f| f.gallery.as_ref()) {
            let now = (g.runs, g.stats.hits, g.stats.smashed);
            if let Some(before) = self.gallery_heard
                && before.0 == now.0
                && let Some(sound) = &self.sound
            {
                let volume = self.settings.effects_volume();
                if now.1 > before.1 {
                    sound.hit_bell(volume);
                }
                if now.2 > before.2 {
                    sound.rock_smash(volume);
                }
            }
            self.gallery_heard = Some(now);
        } else {
            self.gallery_heard = None;
        }
        let missed_gate = self
            .gate_visit
            .missed(frame.as_ref().filter(|_| self.page == Page::Play));
        let spring_cue = self
            .spring_return
            .observe(frame.as_ref().filter(|_| self.page == Page::Play));
        let wall_wedged = self.wall_wedge.observe(
            frame.as_ref().filter(|_| self.page == Page::Play),
            self.held_forward && self.riding_input() && self.grid_ticks == 0,
        );
        self.update_rumble(frame.as_ref());
        let companion = frame.as_ref().and_then(|s| {
            let confirmed = self.view().and_then(|v| v.latest.as_ref()).unwrap_or(s);
            ui::CompanionGuide::from_frames(s, confirmed)
        });
        if let Some(s) = frame
            .as_ref()
            .filter(|s| self.page == Page::Play && !s.practice)
        {
            self.circuit_map.update(s, companion, dt);
        }
        let active_audio = (self.riding_input() && self.grid_ticks == 0
            || self.page == Page::Intro)
            || matches!(&self.link,Some(Link::Playback(v)) if v.audible());
        let audio_mode = if !active_audio {
            sound::AudioMode::Menu
        } else if matches!(self.link, Some(Link::Lan { .. })) {
            sound::AudioMode::LanMatch
        } else {
            sound::AudioMode::Match
        };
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
        let (kills, roster) = match &self.link {
            Some(Link::Playback(play)) => (play.kill_records(), play.roster()),
            _ => (
                self.view()
                    .map(|v| v.kills.records().to_vec())
                    .unwrap_or_default(),
                scores.clone(),
            ),
        };
        scene::note_kills(&kills);
        let started = self.view().and_then(|v| v.started);
        let connection_stalled = matches!(self.link, Some(Link::Lan { .. }))
            && self.view().is_some_and(ClientView::snapshot_delayed);
        let net_info = (self.debug && matches!(self.link, Some(Link::Lan { .. })))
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
        let aim = self.aim();
        let pace_marker = if self.mode == Choice::Practice
            && self.settings.show_practice_pace
            && matches!(self.link, Some(Link::Local(_)))
        {
            self.practice_pace.load_best(
                data_dir,
                self.settings.best_lap_recording.as_deref(),
                self.settings.best_lap,
                self.settings.best_splits,
            );
            frame.as_ref().filter(|s| s.practice).and_then(|s| {
                self.practice_pace
                    .marker(s.tick, s.trial.start)
                    .filter(|marker| s.own.pos.distance_squared(marker.at) > 9.)
            })
        } else {
            self.practice_pace.stop_loading();
            None
        };
        let target_practice = match &self.link {
            Some(Link::Local(game)) => game.runner.game.is_target_practice(),
            Some(Link::Playback(viewer)) => viewer.target_practice(),
            _ => false,
        };
        let range_shots = match &self.link {
            Some(Link::Local(game)) if target_practice => game.runner.game.shots.iter().sum(),
            _ => 0,
        };
        let training_active = self.mode == Choice::BasicTraining
            && self.training.is_some()
            && matches!(self.link, Some(Link::Local(_)));
        let training_view = ui::training::View {
            offer: self.offer_on_screen(),
            active: training_active,
            objective: frame
                .as_ref()
                .filter(|_| training_active && matches!(self.page, Page::Play | Page::Pause))
                .and_then(|s| self.training.as_ref()?.objective(s)),
            after: self.training_after,
            ride: self.standard_ride,
            award: self.training_award,
        };
        let recording = self.link.as_ref().and_then(Link::recording);
        let replay_available =
            self.page == Page::Results && recording.is_some_and(|(_, error)| error.is_none());
        let status = if self.status.is_empty() {
            self.profile_warning.as_str()
        } else {
            self.status.as_str()
        };
        let status = if recording.is_some_and(|(_, error)| error.is_some()) {
            if status.is_empty() {
                "Replay recording is unavailable.".into()
            } else {
                std::borrow::Cow::Owned(format!("{status}\nReplay recording is unavailable."))
            }
        } else {
            std::borrow::Cow::Borrowed(status)
        };
        let (lobby, lobby_rider, room_rules) = match &self.link {
            Some(Link::Lan {
                client: Some(client),
                ..
            }) => (client.lobby.as_ref(), client.id, client.room_rules()),
            _ => (None, None, None),
        };
        let live_chase = matches!(self.link, Some(Link::Local(_) | Link::Lan { .. }))
            && self.settings.ride_camera != ui::RideCamera::Saddle;
        let finished = matches!(
            self.page,
            Page::Results | Page::Lap | Page::TargetResults | Page::TrainingDone
        );
        let fallen = matches!(self.page, Page::Play | Page::Pause | Page::Replay)
            && frame.as_ref().is_some_and(|s| s.own.dead > 0);
        let venue = frame
            .as_ref()
            .filter(|s| finished && s.own.hp <= 0)
            .map(|s| s.arena.map)
            .or_else(|| match &self.link {
                Some(Link::Playback(v)) if frame.is_none() => Some(v.arena()),
                _ => None,
            });
        let staged = match self.page {
            Page::Results => self.finale.shot(living),
            // A paused match keeps its own view, including every couch viewport.
            Page::Advanced
                if self.link.is_none()
                    && self
                        .display
                        .as_ref()
                        .is_some_and(|d| d.scene.is_some() && ui::graphics_tab(&d.ctx)) =>
            {
                self.finale.quality_preview(self.settings.livery)
            }
            Page::Home if living => self.finale.lounge(
                self.settings.livery,
                self.backdrop_clock,
                self.settings.accessibility.reduce_motion,
            ),
            _ => None,
        };
        let shifted_frame = frame
            .as_ref()
            .filter(|_| own_shift != glam::Vec3::ZERO)
            .map(|f| {
                let mut f = f.clone();
                f.own.pos += own_shift;
                f
            });
        let drawn_frame = shifted_frame.as_ref().or(frame.as_ref());
        let mut chase_frame = None;
        if (live_chase || finished || fallen)
            && venue.is_none()
            && staged.is_none()
            && let Some(s) = drawn_frame
            && (finished || !s.others.iter().any(|r| r.id == s.id))
        {
            let mut shot = s.clone();
            if !shot.others.iter().any(|r| r.id == s.id) {
                let mut own = s.own;
                if !finished && !fallen {
                    own.yaw = aim.yaw;
                    own.pitch = aim.pitch;
                }
                shot.others.push(Remote::from_rider(s.id, own, s.tick));
            }
            if finished {
                // Present the podium pose without holding the last attack's flash.
                shot.own.shot = 0;
                shot.own.hurt_tick = 0;
                shot.own.kit.charge = 0;
                for rider in &mut shot.others {
                    rider.last_shot = 0;
                    rider.hurt_age = u8::MAX;
                    rider.charge = 0;
                }
                shot.arena.objects.retain(|object| {
                    !matches!(
                        object.kind,
                        ObjectKind::Egg
                            | ObjectKind::Seed
                            | ObjectKind::Zap
                            | ObjectKind::Explosion
                    )
                });
            }
            chase_frame = Some(shot);
        }
        let frame_time = (!self.still_menu()).then_some(dt);
        // Hosting: who may be removed, the held seats, the room's news. A
        // guest whose link dropped: how long Rejoin is offered.
        let removable = self.removable_riders();
        let held = match &self.link {
            Some(Link::Lan { host: Some(h), .. }) => h.held.clone(),
            _ => Vec::new(),
        };
        let room_news = self
            .room_news
            .as_ref()
            .filter(|(_, at)| at.elapsed() < rejoin::NEWS_FOR)
            .map(|(line, _)| line.clone());
        let rejoin_left = self
            .rejoin
            .as_ref()
            .and_then(|r| r.seconds_left(Instant::now()));
        let reconnect = match &self.link {
            Some(Link::Lan {
                host,
                client: Some(c),
            }) => c.reconnecting().map(|r| ui::reconnect::Reconnect {
                hosting: host.is_some(),
                held: c.host_holds_seats(),
                seconds: r.seconds_left(Instant::now()),
            }),
            _ => None,
        };
        let couch_live = self.couch_live();
        let shown_names = self.shown_names();
        let rematch = self.rematch_dials();
        let Some(d) = &mut self.display else { return };
        // The Graphics tab's Monitor row: asked for only while it can show.
        let monitors = if self.page == Page::Advanced {
            d.monitors()
        } else {
            Default::default()
        };
        if let Some(scene) = &mut d.scene {
            scene.show_course_gates = !target_practice && !self.mode.is_course();
            scene.pace_marker = pace_marker;
            scene.shot_pose =
                if self.page == Page::Play && matches!(self.link, Some(Link::Lan { .. })) {
                    scene::ShotPoseSource::Local(self.lan_shot)
                } else {
                    scene::ShotPoseSource::Recorded
                };
        }
        let menu_backdrop = matches!(
            self.page,
            Page::FieldGuide
                | Page::Courses
                | Page::ReplayLibrary
                | Page::Join
                | Page::ServiceRecord
        ) || (self.page == Page::Home && staged.is_none())
            || (self.link.is_none()
                && matches!(
                    self.page,
                    Page::Settings | Page::Controls | Page::Accessibility
                ));
        let draw_world = d.scene.is_some() && !menu_backdrop;
        let pan = {
            let size = d.window.inner_size();
            let points =
                egui::vec2(size.width as f32, size.height as f32) / d.window.scale_factor() as f32;
            ui::backdrop_pan(self.page, points)
        };
        if let Some(scene) = &mut d.scene {
            scene.view_shift = staged.as_ref().map_or(0., |shot| shot.shift * pan);
        }
        // Split-screen: each local player gets a part of the window while riding.
        // A couch rider who joined an arena match under way has none till the
        // next: player 1 keeps the window, with a chip saying who waits.
        let waiting = couch_waiting_in(&self.link, self.mode, &self.guests);
        let seated: Vec<_> = self
            .guests
            .iter()
            .map(|g| !waiting.contains(&g.number))
            .collect();
        let guest_frames: Vec<Option<Snapshot>> = self
            .guests
            .iter()
            .zip(&seated)
            .map(|(g, &seated)| {
                if !seated {
                    return None;
                }
                let mut frame = g.frame()?;
                // A couch rider on a course sees their own lane of it.
                if let (Some(rider), Some(Link::Local(o))) = (g.local_id(), &self.link) {
                    frame.gallery = o.runner.game.gallery_view_for(rider);
                    if frame.gallery.is_some() {
                        frame.others.retain(|r| r.id < POOL_FIRST);
                    }
                }
                Some(frame)
            })
            .collect();
        let split = draw_world
            && staged.is_none()
            && venue.is_none()
            && couch_live
            && guest_frames.iter().any(Option::is_some);
        let parts = if split {
            ui::split_parts(1 + seated.iter().filter(|&&s| s).count())
        } else {
            vec![ui::FULL_PART]
        };
        d.split_active = split;
        let solo = ui::Quality::read(&self.settings);
        if split && let Some(preset) = self.settings.split_preset {
            preset.apply(&mut self.settings);
            // Use the selected scale even when solo uses dynamic resolution.
            self.settings.dynamic = false;
        }
        d.viewport = parts[0];
        if draw_world && let Some(shot) = &staged {
            d.prepare(
                Some(&shot.frame),
                shot.clock,
                &self.settings,
                shot.camera,
                frame_time,
            );
        } else if draw_world {
            d.prepare(
                if venue.is_some() {
                    None
                } else {
                    chase_frame.as_ref().or(drawn_frame)
                },
                match &self.link {
                    Some(Link::Playback(v)) => {
                        frame.as_ref().map_or(v.tick(), |s| s.tick) as f32 / 60.
                    }
                    _ => self.animation_clock,
                },
                &self.settings,
                if let Some(map) = venue {
                    scene::Camera::Preview(map)
                } else if fallen {
                    scene::Camera::Fallen
                } else if finished {
                    scene::Camera::Finish
                } else if self.page == Page::Cup {
                    scene::Camera::Preview(
                        self.settings
                            .cup_at(self.settings.pick())
                            .next_map(cup::def(self.settings.pick())),
                    )
                } else if let Some(lobby) = lobby {
                    scene::Camera::Preview(lobby.arena)
                } else if matches!(self.page, Page::HostSelect | Page::SkirmishSelect) {
                    scene::Camera::Preview(self.settings.map)
                } else if self.page == Page::Intro {
                    scene::Camera::Opening
                } else if let (Some(Link::Playback(v)), Some(s)) = (&self.link, frame.as_ref())
                    && let Some(rig) = v.photo
                {
                    let heading = f32::from(s.own.yaw) / 10430.378;
                    let height = if s.own.kit.foot_ticks > 0 { 0.95 } else { 1.38 };
                    scene::vantage(
                        s,
                        s.own.pos + glam::Vec3::Y * height,
                        rig.offset(heading),
                        50.,
                    )
                } else if matches!(&self.link, Some(Link::Playback(v)) if v.chase) {
                    scene::Camera::Chase
                } else if live_chase {
                    scene::Camera::RideChase(aim, self.settings.ride_camera == ui::RideCamera::Wide)
                } else {
                    scene::Camera::Rider((self.page != Page::Replay).then_some(aim))
                },
                frame_time,
            );
        }
        if split {
            d.draw_view();
            let wide = self.settings.ride_camera == ui::RideCamera::Wide;
            let riding = self
                .guests
                .iter_mut()
                .zip(&guest_frames)
                .zip(&seated)
                .filter_map(|(g, &seated)| seated.then_some(g));
            for ((g, f), part) in riding.zip(&parts[1..]) {
                let (Some(f), Some(scene)) = (f, &mut d.scene) else {
                    continue;
                };
                let shift = g
                    .view()
                    .map_or(glam::Vec3::ZERO, |v| v.own_shift_at(tick_fraction));
                let shifted;
                let f = if shift == glam::Vec3::ZERO {
                    f
                } else {
                    let mut moved = f.clone();
                    moved.own.pos += shift;
                    shifted = moved;
                    &shifted
                };
                scene.swap_view(&mut g.view);
                d.viewport = *part;
                let aim = g.aim();
                let camera = if f.own.dead > 0 {
                    scene::Camera::Fallen
                } else if live_chase {
                    scene::Camera::RideChase(aim, wide)
                } else {
                    scene::Camera::Rider(Some(aim))
                };
                d.prepare_view(Some(f), self.animation_clock, &self.settings, camera);
                d.draw_view();
                if let Some(scene) = &mut d.scene {
                    scene.swap_view(&mut g.view);
                }
            }
            d.viewport = [0., 0., 1., 1.];
        }
        solo.restore(&mut self.settings);
        // Each guest's pad rumbles for its own rider.
        let guests_live = couch_live;
        for (g, f) in self.guests.iter_mut().zip(&guest_frames) {
            if let Some(pulse) = g.rumble(f.as_ref(), guests_live)
                && let Some(pad) = &mut self.gamepad
                && let Some(id) = g.pad
            {
                pad.rumble_on(id, pulse, self.settings.guest_pad(g.slot()).sticks.rumble);
            }
        }
        if let (Some(sound), None) = (&mut self.sound, &d.scene) {
            // Home before any arena has loaded: the menu bed alone.
            sound.idle(&self.settings);
        }
        if let (Some(sound), Some(scene)) = (&mut self.sound, &d.scene) {
            sound.update(
                &self.settings,
                sound::AudioFrame {
                    snapshot: frame.as_ref(),
                    mode: audio_mode,
                    collected,
                    strides: &scene.strides,
                    view: scene.viewpoint,
                    feed: sound::CrowdFeed {
                        kills: &kills,
                        started,
                        heat_ticks: (self.mode == Choice::Heat)
                            .then(|| cup::def(self.settings.pick()).heat_ticks()),
                        scores: &scores,
                    },
                },
            );
        }
        let viewpoint = d
            .scene
            .as_ref()
            .map_or_else(Default::default, |scene| scene.viewpoint);
        let info = self.debug.then(|| {
            let renderer = d.render_status();
            match net_info {
                Some(network) => format!("{renderer}\n{network}"),
                None => renderer,
            }
        });
        self.captions.update(
            frame.as_ref().filter(|s| {
                self.settings.accessibility.directional_captions
                    && self.page == Page::Play
                    && active_audio
                    && s.own.hp > 0
            }),
            viewpoint,
            &kills,
        );
        let xp_seconds = {
            let overlay = self.finale.overlay();
            if self.page == Page::Results
                && self.xp_report.is_some()
                && !overlay.beat
                && overlay.slide >= 1.
            {
                self.xp_shown
                    .get_or_insert_with(Instant::now)
                    .elapsed()
                    .as_secs_f32()
            } else if matches!(self.page, Page::Play | Page::Lap | Page::TargetResults)
                && self.xp_report.as_ref().is_some_and(|r| r.course.is_some())
            {
                // A course run's card fills from the finish.
                self.xp_shown
                    .map_or(0., |shown| shown.elapsed().as_secs_f32())
            } else {
                0.
            }
        };
        let mut raw = d.state.take_egui_input(&d.window);
        // The arena list, replays, rebinding and riding keep the arrow keys.
        if !matches!(
            self.page,
            Page::Play
                | Page::Replay
                | Page::Intro
                | Page::SkirmishSelect
                | Page::HostSelect
                | Page::Controls
        ) && !d.ctx.egui_wants_keyboard_input()
        {
            ui::arrow_focus(&d.ctx, &mut raw.events);
        }
        // Keep the origin of simulated menu keys until the guest sheets
        // have painted. They share this context but use their own pads.
        let pad_navigation = std::mem::take(&mut self.pad_navigation);
        raw.events.extend_from_slice(&pad_navigation);
        ui::pad_keyboard::feed(&d.ctx, self.pad_keys.drain(..));
        let guest_huds: Vec<ui::GuestHud> = if split {
            let settings = &self.settings;
            let (page, grid_ticks) = (self.page, self.grid_ticks);
            self.guests
                .iter_mut()
                .zip(guest_frames)
                .enumerate()
                .filter(|(i, _)| seated[*i])
                .map(|(_, (g, frame))| ui::GuestHud {
                    number: g.number,
                    wall_wedged: g.wall_wedged(
                        frame.as_ref().filter(|_| page == Page::Play),
                        grid_ticks == 0,
                    ),
                    frame,
                    bindings: settings.guest_pad(g.slot()).bindings.clone(),
                    peck_verb: {
                        let mine = settings.guest_pad(g.slot());
                        let key = mine.bindings.label(controls::PECK).unwrap_or("Peck");
                        match mine.latches().press(controls::PECK) {
                            controls::Press::Toggle => format!("Tap {key} (toggle)"),
                            _ => format!("Hold {key}"),
                        }
                    },
                    cruise: g.cruising(),
                    scores: g
                        .view()
                        .map(|v| v.scores.values().copied().collect())
                        .unwrap_or_default(),
                    kills: g
                        .view()
                        .map(|v| v.kills.records().to_vec())
                        .unwrap_or_default(),
                    matrix: g.view.matrix(),
                    camera_yaw: g.view.viewpoint().yaw,
                    calm: settings.accessibility.reduce_flashes,
                    still: settings.accessibility.reduce_motion,
                    hide_ground: settings.accessibility.hide_ground_name,
                })
                .collect()
        } else {
            Vec::new()
        };
        // Player 1's word on a rider who joined mid-match, for a few seconds,
        // then a smaller chip until the next match seats them.
        let couch_note =
            (couch_live && self.page == Page::Play && !waiting.is_empty()).then(|| {
                self.couch_note
                    .map(|at| at.elapsed().as_secs_f32())
                    .and_then(|age| {
                        ui::couch_note_fade(age, self.settings.accessibility.reduce_motion)
                    })
                    .map_or(
                        (ui::couch_chip_line(&waiting), ui::COUCH_CHIP_SIZE, 1.),
                        |fade| (ui::couch_note_line(&waiting), ui::COUCH_NOTE_SIZE, fade),
                    )
            });
        let lobby_players =
            (self.page == Page::Waiting && self.lan_door.is_some()).then(|| 1 + self.guests.len());
        let hosted_online = match &self.link {
            Some(Link::Lan { host: Some(h), .. }) => h.online.clone(),
            _ => None,
        };
        let hosted_online = hosted_online.as_ref();
        let large_hud = self.settings.accessibility.large_hud;
        let mut account_view = account_view(&mut self.account, &shown_names, self.invite_picker);
        account_view.social = social::view(
            &mut self.account,
            &self.social,
            hosted_online.and_then(|o| o.code.as_deref()),
            self.settings.give_return_passes,
        );
        account_view.social.public = self.social.public.view(
            account::unix_now(),
            self.account.online_allowed(),
            match &self.link {
                Some(Link::Lan { host: Some(h), .. }) if h.online.is_some() => Some(h.listed),
                _ => None,
            },
        );
        account_view.notice_age = notice_age;
        self.relays.poll_tests();
        let relays_view = ui::RelaysView::of(&self.relays);
        // The room's seats for the standings' ping column, and a guest's own
        // link for the connection glyph.
        let seat_pings = match &self.link {
            Some(Link::Lan {
                client: Some(c), ..
            }) => ui::SeatPings::from_seats(c.seats()),
            _ => ui::SeatPings::default(),
        };
        let link_quality = match &self.link {
            Some(Link::Lan {
                host: None,
                client: Some(c),
            }) if c.view.latest.is_some() && c.closed.is_none() => Some(ui::LinkQuality {
                rtt_ms: c.view.rtt_ms,
                jitter_ms: c.view.jitter_ms,
                lost_recently: self.loss_window.observe(Instant::now(), c.view.lost),
            }),
            _ => {
                self.loss_window.clear();
                None
            }
        };
        let audio_age = self.notice_clock.elapsed().as_secs_f32();
        let system = ui::SystemNotices {
            challenge: self
                .live_challenges
                .showing()
                .filter(|_| self.page == Page::Play),
            crashed: self.crash_notice.is_some(),
            audio: self
                .audio_notice
                .as_ref()
                .map(|(text, at)| (text.as_str(), audio_age - at))
                .filter(|(_, age)| *age < ui::AUDIO_SECONDS),
        };
        let update_notice = update::notice(&self.settings.newest_seen);
        let search_secs = match &self.link {
            Some(Link::Search(search)) => search.searching_for().as_secs_f32(),
            _ => 0.,
        };
        let mut choice = None;
        let guest_sheets_before: [bool; MAX_GUESTS] =
            std::array::from_fn(|slot| self.guest_sheets[slot].is_some());
        let guest_controls_before = guest_sheets_before
            .contains(&true)
            .then(|| self.settings.guest_controls.clone());
        let output = d.ctx.run_ui(raw, |u| {
            choice = ui::paint_in(
                u,
                split.then_some(parts[0]),
                ui::Menu {
                    page: self.page,
                    pending_scene: self.pending_scene,
                    world_visible: draw_world,
                    recommended_graphics: d.recommended_graphics,
                    display_cap: d.display_cap(),
                    monitors: (&monitors.0, monitors.1),
                    audio_available: self.sound.is_some(),
                    textures_loading: d.textures_loading(),
                    grid_ticks: self.grid_ticks,
                    connection_stalled,
                    rooms: match &self.link {
                        Some(Link::Search(search)) => &search.rooms,
                        _ => &[],
                    },
                    matrix: d
                        .scene
                        .as_ref()
                        .map_or(glam::Mat4::IDENTITY, |scene| scene.matrix),
                    target_markers: d
                        .scene
                        .as_ref()
                        .map_or(&[], |scene| scene.target_markers.as_slice()),
                    viewpoint,
                    captions: self.captions.active(),
                    first_person: d.scene.as_ref().is_none_or(|scene| scene.first_person),
                    camera_notice_left: self.camera_notice_until - self.animation_clock,
                    empty_wheel: self.empty_wheel_until > self.animation_clock,
                    aim: aim.direction(),
                    frame: frame.as_ref(),
                    companion,
                    circuit_crop: self.circuit_map.crop(),
                    prior_course_best: self.prior_course_best,
                    ghost: self.ghost_line.clone(),
                    missed_gate,
                    next_ride: self.next_ride.as_deref(),
                    spring_cue,
                    wall_wedged,
                    crest: d.crest.id(),
                    plans: d.plans.each_ref().map(|plan| plan.id()),
                    menu_art: &d.menu_art,
                    portraits: d.portraits.id(),
                    status: &status,
                    binding: self.binding,
                    binding_note: self.binding_note,
                    pad_sample: self.pad_sample,
                    pad_binding: self.pad_binding,
                    pad_note: self.pad_note.as_deref(),
                    pickup_label: pickup_label.as_deref(),
                    invite: self.host_invite.as_ref(),
                    room_code: hosted_online.and_then(|o| o.code.as_deref()),
                    relays: hosted_online.map(|o| o.relays),
                    lan_role: match &self.link {
                        Some(Link::Lan { host: Some(_), .. }) => Some(ui::LanRole::Host),
                        Some(Link::Lan { host: None, .. }) => Some(ui::LanRole::Guest),
                        _ => None,
                    },
                    rematch,
                    lobby,
                    lobby_rider,
                    room_rules,
                    searching: matches!(self.link, Some(Link::Search(_))),
                    search_secs,
                    update: update_notice.as_ref(),
                    debug: info.clone(),
                    scores: &scores,
                    kills: &kills,
                    roster: &roster,
                    started,
                    heat: self.mode == Choice::Heat,
                    target_practice,
                    training: training_view,
                    previous_range_best: self.previous_range_best,
                    range_shots,
                    from_cup: self.from_cup,
                    finale: self.finale.overlay(),
                    cup_rewards: self.cup_rewards,
                    award: self.xp_report.as_ref(),
                    xp_seconds,
                    now: progression::now(),
                    focus_pause: self.focus_pause,
                    replay_from_library: self.replay_from_library,
                    saved_replays: &self.saved_replays,
                    media: &mut self.media,
                    replay_scan: self.replay_scan.is_some() && !self.replay_listed,
                    replay_unreadable: self.replay_unreadable.as_ref(),
                    replay_path: &mut self.replay_path,
                    can_drop_recordings: d.window.window_handle().is_ok_and(|handle| {
                        matches!(
                            handle.as_raw(),
                            RawWindowHandle::Xlib(_)
                                | RawWindowHandle::Xcb(_)
                                | RawWindowHandle::Win32(_)
                                | RawWindowHandle::AppKit(_)
                        )
                    }),
                    replay: match &self.link {
                        Some(Link::Playback(v)) => Some(v.controls()),
                        _ => None,
                    },
                    replay_available,
                    scoreboard: self.controls.held(15) || self.pad_controls.held(15),
                    cruise: self.controls.cruising() || self.pad_controls.cruising(),
                    address: &mut self.address,
                    settings: &mut self.settings,
                    account: &account_view,
                    relay_view: &relays_view,
                    relay_input: &mut self.relay_input,
                    bunker_input: &mut self.bunker_input,
                    seat_pings: &seat_pings,
                    link_quality,
                    system,
                    removable: &removable,
                    held: &held,
                    room_news: room_news.as_deref(),
                    rejoin: rejoin_left,
                    reconnect,
                },
            );
            if split {
                ui::paint_guests(u, &parts, &guest_huds, large_hud);
            }
            if let Some((line, size, fade)) = &couch_note {
                ui::paint_couch_note(u, parts[0], line, *size, large_hud, *fade);
            }
            if let Some(players) = lobby_players {
                ui::paint_split_hint(u, players);
            }
            // A guest's controls sheet, in their part (in the lobby, or
            // waiting for the next match, the part they will ride in).
            if self.guest_sheets.iter().any(Option::is_some) {
                let sheet_parts = guest_sheet_parts(&self.guests, &seated);
                ui::paint_guest_sheets(
                    u,
                    &sheet_parts,
                    &mut self.guest_sheets,
                    &mut self.settings,
                    &pad_navigation,
                );
            }
        });
        if let Some(before) = guest_controls_before {
            self.guest_controls_dirty |= self.settings.guest_controls != before;
        }
        let guest_sheet_closed = guest_sheets_before
            .into_iter()
            .zip(&self.guest_sheets)
            .any(|(was_open, sheet)| was_open && sheet.is_none());
        // The pad keyboard's Paste: the clipboard goes into the field next frame.
        if ui::pad_keyboard::take_paste(&d.ctx) {
            if let Some(text) = d.state.clipboard_text() {
                self.pad_navigation.push(egui::Event::Paste(text));
            }
            d.window.request_redraw();
        }
        // Hover, focus, toggles and slider detents: one throttled cue a frame.
        let hovered = d.ctx.data_mut(|data| {
            let id = egui::Id::new(ui::HOVERED);
            let hovered = data.get_temp::<egui::Id>(id);
            data.remove::<egui::Id>(id);
            hovered
        });
        if let Some(cue) = self.ui_sounds.frame(
            &output.platform_output.events,
            hovered,
            choice.is_some(),
            d.ctx.input(|input| input.time),
        ) && let Some(sound) = &self.sound
        {
            sound.ui(cue, self.settings.effects_volume());
        }
        self.ui_repaint_at = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .and_then(|viewport| Instant::now().checked_add(viewport.repaint_delay));
        if let Some(Link::Playback(viewer)) = &mut self.link {
            if std::mem::take(&mut viewer.shutter) {
                d.photo_to = Some(photo_path());
            }
            if viewer.export.is_some() && !viewer.seeking() {
                d.grab_world = Some(CLIP_WIDTH);
            }
        }
        if d.photo_to.is_none()
            && draw_world
            && let Some(path) = self.script.as_mut().and_then(autopilot::Script::take_shot)
        {
            d.photo_to = Some(path);
        }
        d.draw(output, draw_world);
        if let Some(grab) = d.grabbed.take()
            && let Some(Link::Playback(viewer)) = &mut self.link
            && let Some(clip) = &mut viewer.export
        {
            let next = match grab {
                Ok(image) => {
                    clip.frames.push(image);
                    viewer.step_export()
                }
                Err(error) => {
                    viewer.export = None;
                    Err(error.into())
                }
            };
            match next {
                Ok(Some(frames)) => {
                    self.status = "Saving the clip…".into();
                    self.clip_saving = Some(clip_export::spawn(
                        frames,
                        clip_export::clip_path(&data_dir()),
                    ));
                }
                Ok(None) => {}
                Err(error) => {
                    viewer.export = None;
                    self.status = format!("Couldn’t save the clip. {error}");
                }
            }
        }
        if let Some(saving) = &self.clip_saving {
            let status = match saving.try_recv() {
                Ok(Ok(_)) => {
                    self.media.added(&data_dir());
                    Some("Clip saved. It’s in Replays, under Clips and photos.".into())
                }
                Ok(Err(error)) => Some(format!("Couldn’t save the clip. {error}")),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some("Couldn’t save the clip. The export stopped early.".into())
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            };
            if let Some(status) = status {
                self.clip_saving = None;
                self.status = status;
            }
        }
        if self.clip_saving.is_some()
            || matches!(&self.link, Some(Link::Playback(v)) if v.export.is_some())
        {
            d.window.request_redraw();
        }
        if let Some(saved) = d.photo_saved.take() {
            self.status = match saved {
                // A scripted shot goes to a path of its own.
                Ok(path) if self.script.is_some() => format!("Photo saved to {}", path.display()),
                Ok(_) => "Photo saved. It’s in Replays, under Clips and photos.".into(),
                Err(error) => format!("Couldn’t save the photo. {error}"),
            };
            if self.script.is_some() {
                crate::diag!("PECK_INPUT_SCRIPT: {}", self.status);
            }
        }
        if self.script.as_ref().is_some_and(autopilot::Script::done) {
            self.exit = true;
        }
        self.finale.apply_queued_skip();
        if guest_sheet_closed && self.guest_controls_dirty {
            self.save();
        }
        if let Some(opt) = choice
            && let Err(e) = self.choose(opt)
        {
            self.status = e.to_string();
        }
    }
}
impl ApplicationHandler<AccessibilityEvent> for GameApp {
    fn resumed(&mut self, ev: &ActiveEventLoop) {
        if self.display.is_some() {
            return;
        }
        let init = (|| -> Result<_> {
            let requested_size = gpu::DEFAULT_WINDOW_SIZE;
            let inner_size =
                ev.primary_monitor()
                    .map_or(winit::dpi::Size::Logical(requested_size), |monitor| {
                        let physical = requested_size.to_physical(monitor.scale_factor());
                        winit::dpi::Size::Physical(gpu::fit_window(physical, monitor.size()))
                    });
            // The chosen monitor, if it is still connected: fullscreen on
            // it, or the window centred on it.
            let monitor =
                gpu::find_monitor(ev.available_monitors(), self.settings.monitor.as_deref());
            let mut attributes = Window::default_attributes()
                .with_title("Pecking Order")
                .with_visible(false)
                .with_fullscreen(
                    self.settings
                        .fullscreen
                        .then(|| winit::window::Fullscreen::Borderless(monitor.clone())),
                )
                .with_inner_size(inner_size)
                .with_min_inner_size(winit::dpi::LogicalSize::new(660., 440.));
            if let Some(m) = monitor.filter(|_| !self.settings.fullscreen) {
                let size = gpu::fit_window(requested_size.to_physical(m.scale_factor()), m.size());
                attributes =
                    attributes.with_position(gpu::centred_on(m.position(), m.size(), size));
            }
            #[cfg(target_os = "linux")]
            let attributes = winit::platform::x11::WindowAttributesExtX11::with_name(
                attributes,
                "org.peckingorder.Game",
                "pecking-order",
            );
            let w = Arc::new(ev.create_window(attributes)?);
            gpu::Display::new(w, &mut self.settings)
        })();
        match init {
            Ok(mut d) => {
                if let Some(proxy) = self.accessibility_events.clone() {
                    d.state.init_accesskit(ev, &d.window, proxy);
                }
                d.window.set_visible(true);
                self.display = Some(d);
                self.sound = sound::Sound::open();
                self.gamepad = gamepad::Pad::open();
                self.last = Instant::now();
                let start = self
                    .initial
                    .take()
                    .unwrap_or(if self.settings.seen_opening {
                        Choice::Home
                    } else {
                        Choice::Opening
                    });
                // Opening the game makes no menu sound.
                self.choosing = true;
                let result = if start == Choice::OpenRecording {
                    self.choose(Choice::ReplayLibrary)
                        .and_then(|()| self.choose(start))
                } else if start == Choice::Address && keeps::pass_in_text(&self.address).is_some() {
                    // A pass link: join from My Keeps, where a failure shows.
                    self.choose(Choice::Keeps).and_then(|()| self.choose(start))
                } else if start == Choice::OpenFriendLink {
                    self.choose(Choice::Home)
                        .and_then(|()| self.choose(Choice::Friends))
                        .and_then(|()| self.choose(start))
                } else {
                    self.choose(start)
                };
                self.choosing = false;
                if let Err(e) = result {
                    self.status = e.to_string();
                }
            }
            Err(e) => {
                self.status = e.to_string();
                ev.exit();
            }
        }
    }
    fn user_event(&mut self, _: &ActiveEventLoop, event: AccessibilityEvent) {
        let Some(display) = &mut self.display else {
            return;
        };
        if event.window_id != display.window.id() {
            return;
        }
        match event.window_event {
            AccessibilityWindowEvent::InitialTreeRequested => display.ctx.enable_accesskit(),
            AccessibilityWindowEvent::ActionRequested(request) => {
                display.state.on_accesskit_action_request(request);
            }
            AccessibilityWindowEvent::AccessibilityDeactivated => {
                display.ctx.disable_accesskit();
                return;
            }
        }
        self.request_redraw();
    }
    fn window_event(&mut self, ev: &ActiveEventLoop, _: WindowId, e: WindowEvent) {
        if matches!(e, WindowEvent::KeyboardInput { ref event, .. } if event.state.is_pressed())
            || matches!(
                e,
                WindowEvent::MouseInput {
                    state: ElementState::Pressed,
                    ..
                }
            )
        {
            self.settings.controller_active = false;
        }
        // Capture the binding before egui can also activate the focused row.
        if let Some(BindingEdit::Listening(i)) = self.binding
            && let WindowEvent::KeyboardInput { event, .. } = &e
        {
            let PhysicalKey::Code(key) = event.physical_key else {
                return;
            };
            if event.state.is_pressed() && !event.repeat {
                if key == KeyCode::Escape {
                    if let Err(error) = self.choose(Choice::CancelBinding) {
                        self.status = error.to_string();
                    }
                } else {
                    self.propose_binding(i, format!("{key:?}"));
                }
                self.request_redraw();
            }
            return;
        }
        if self.page != Page::Play
            && let WindowEvent::KeyboardInput { event, .. } = &e
            && event.repeat
            && matches!(
                event.physical_key,
                PhysicalKey::Code(KeyCode::Enter | KeyCode::NumpadEnter)
            )
        {
            return;
        }
        if let WindowEvent::KeyboardInput { event, .. } = &e
            && (event.physical_key == PhysicalKey::Code(KeyCode::F11)
                || (event.physical_key == PhysicalKey::Code(KeyCode::Enter)
                    && self.alt_down
                    && (event.state.is_pressed() || self.page != Page::Play)))
        {
            // Keep a fullscreen shortcut from also activating a focused menu button.
            // Let Enter releases through during a ride so remapped actions can stop.
            if event.state.is_pressed()
                && !event.repeat
                && (self.page != Page::Play || self.riding_input())
                && let Err(error) = self.choose(Choice::Fullscreen)
            {
                self.status = error.to_string();
            }
            return;
        }
        if let Some(pending) = self.pending_scene
            && let WindowEvent::KeyboardInput { event, .. } = &e
            && event.state.is_pressed()
            && !event.repeat
            && (event.physical_key == PhysicalKey::Code(KeyCode::Escape)
                || pending == Choice::Opening
                    && event.physical_key == PhysicalKey::Code(KeyCode::Space))
        {
            if let Err(e) = self.choose(Choice::CancelSceneLoad) {
                self.status = e.to_string();
            }
            return;
        }
        let still_menu = self.still_menu();
        if let Some(d) = &mut self.display {
            let response = d.state.on_window_event(&d.window, &e);
            if still_menu && response.repaint && !matches!(e, WindowEvent::RedrawRequested) {
                d.window.request_redraw();
            }
        }
        match e {
            WindowEvent::ModifiersChanged(m) => self.alt_down = m.state().alt_key(),
            WindowEvent::CloseRequested => ev.exit(),
            WindowEvent::DroppedFile(path)
                if self.page == Page::ReplayLibrary && self.pending_scene.is_none() =>
            {
                if path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("peck"))
                {
                    self.pending_recording = Some(path);
                    if let Err(error) = self.choose(Choice::OpenRecording) {
                        self.status = error.to_string();
                    }
                } else {
                    self.status = "Drop a .peck recording to watch it.".into();
                }
                self.request_redraw();
            }
            WindowEvent::Moved(_) => {
                if let Some(d) = &mut self.display {
                    d.check_monitor();
                }
            }
            WindowEvent::Resized(s) => {
                self.zero_window_size = s.width == 0 || s.height == 0;
                let drawable = self.drawable();
                if let Some(d) = &mut self.display {
                    d.check_monitor();
                    d.resize(s.width, s.height);
                    if drawable {
                        d.window.request_redraw();
                    }
                }
            }
            WindowEvent::Occluded(occluded) => {
                self.occluded = occluded;
                self.request_redraw();
            }
            WindowEvent::RedrawRequested => {
                if self.drawable() {
                    self.frame();
                    if self.exit {
                        ev.exit();
                    }
                }
            }
            WindowEvent::Focused(focused) => {
                self.change_focus(focused, Instant::now());
            }
            WindowEvent::MouseWheel { delta, .. } if self.riding_input() => {
                // Up advances through usable slots. Down goes back.
                self.wheel += match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                    winit::event::MouseScrollDelta::PixelDelta(p) => p.y as f32 / 40.,
                };
                // Resolve all complete notches against one loadout next tick.
                self.wheel = self.wheel.clamp(-32., 32.);
            }
            WindowEvent::MouseInput { button, state, .. } if self.riding_input() => {
                if let Some(binding) = mouse_binding(button) {
                    self.ride_button(binding, state.is_pressed());
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if self.page == Page::Play && !self.riding_input() {
                    return;
                }
                if let PhysicalKey::Code(k) = event.physical_key {
                    if self.page == Page::Replay
                        && event.state == ElementState::Pressed
                        && let Some(Link::Playback(viewer)) = &mut self.link
                    {
                        if k == KeyCode::KeyH && !event.repeat && viewer.photo.is_none() {
                            if let Err(e) = self.choose(Choice::ReplayPanel) {
                                self.status = e.to_string();
                            }
                            return;
                        }
                        if k == KeyCode::KeyP && !event.repeat {
                            if let Err(e) = self.choose(Choice::ReplayPhoto) {
                                self.status = e.to_string();
                            }
                            return;
                        }
                        if let Some(rig) = &mut viewer.photo {
                            // Held keys repeat, so the camera keeps moving.
                            let step = 0.06;
                            let moved = match k {
                                KeyCode::ArrowLeft | KeyCode::KeyA => Some((-step, 0., 1.)),
                                KeyCode::ArrowRight | KeyCode::KeyD => Some((step, 0., 1.)),
                                KeyCode::ArrowUp | KeyCode::KeyW => Some((0., step, 1.)),
                                KeyCode::ArrowDown | KeyCode::KeyS => Some((0., -step, 1.)),
                                KeyCode::Minus | KeyCode::PageDown => Some((0., 0., 1.08)),
                                KeyCode::Equal | KeyCode::PageUp => Some((0., 0., 1. / 1.08)),
                                _ => None,
                            };
                            if let Some((yaw, pitch, zoom)) = moved {
                                rig.nudge(yaw, pitch, zoom);
                                self.request_redraw();
                                return;
                            }
                            let command = match k {
                                KeyCode::Enter | KeyCode::NumpadEnter if !event.repeat => {
                                    Some(Choice::ReplayPhotoSave)
                                }
                                KeyCode::Escape if !event.repeat => Some(Choice::ReplayPhoto),
                                _ => None,
                            };
                            if let Some(command) = command {
                                if let Err(e) = self.choose(command) {
                                    self.status = e.to_string();
                                }
                                return;
                            }
                        }
                    }
                    if event.state == ElementState::Pressed && !event.repeat {
                        if k == KeyCode::F5 && matches!(self.page, Page::Play | Page::Pause) {
                            if let Err(e) = self.choose(Choice::RideCamera) {
                                self.status = e.to_string();
                            }
                            return;
                        }
                        if self.page == Page::Replay
                            && matches!(
                                k,
                                KeyCode::Space
                                    | KeyCode::ArrowRight
                                    | KeyCode::ArrowLeft
                                    | KeyCode::Home
                                    | KeyCode::End
                                    | KeyCode::PageDown
                                    | KeyCode::PageUp
                                    | KeyCode::Comma
                                    | KeyCode::Period
                                    | KeyCode::BracketLeft
                                    | KeyCode::BracketRight
                                    | KeyCode::KeyC
                            )
                        {
                            let Some(Link::Playback(viewer)) = &self.link else {
                                return;
                            };
                            let transport = viewer.controls();
                            let command = match k {
                                KeyCode::Space => Choice::ReplayToggle,
                                KeyCode::KeyC => Choice::ReplayClip,
                                KeyCode::Comma => Choice::ReplayFrame(false),
                                KeyCode::Period => Choice::ReplayFrame(true),
                                KeyCode::ArrowLeft | KeyCode::PageUp => Choice::ReplayRewind,
                                KeyCode::Home => Choice::ReplaySeek(0),
                                KeyCode::End => {
                                    let Some(end) = transport.duration else {
                                        return;
                                    };
                                    Choice::ReplaySeek(end)
                                }
                                KeyCode::PageDown => {
                                    Choice::ReplaySeek(transport.tick.saturating_add(300))
                                }
                                KeyCode::BracketLeft | KeyCode::BracketRight => {
                                    let Some(tick) =
                                        transport.adjacent_fight(k == KeyCode::BracketRight)
                                    else {
                                        return;
                                    };
                                    Choice::ReplayFight(tick)
                                }
                                _ => Choice::ReplayNext,
                            };
                            if let Err(e) = self.choose(command) {
                                self.status = e.to_string();
                            }
                            return;
                        }
                        if self.finale.in_beat()
                            && matches!(
                                k,
                                KeyCode::Space
                                    | KeyCode::Enter
                                    | KeyCode::NumpadEnter
                                    | KeyCode::Escape
                            )
                        {
                            self.finale.queue_skip();
                            return;
                        }
                        if self.page == Page::Intro && matches!(k, KeyCode::Space | KeyCode::Escape)
                        {
                            let _ = self.choose(Choice::Home);
                            return;
                        }

                        if k == KeyCode::Escape
                            && let Err(e) = self.go_back()
                        {
                            self.status = e.to_string();
                        }
                        if k == KeyCode::F3 {
                            self.debug = !self.debug;
                        }
                    }
                    if self.riding_input() && !event.repeat {
                        self.ride_button(&format!("{k:?}"), event.state.is_pressed());
                    }
                }
            }
            _ => {}
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, e: DeviceEvent) {
        if self.riding_input()
            && let DeviceEvent::MouseMotion { delta: (x, y) } = e
        {
            if x.abs() + y.abs() > 0.2 {
                self.settings.controller_active = false;
            }
            // A charging rider has eyes only for what is ahead (v68).
            if !self.charging() {
                (self.yaw, self.pitch) = mouse_look(&self.settings, self.yaw, self.pitch, x, y);
            }
        }
    }
    fn about_to_wait(&mut self, ev: &ActiveEventLoop) {
        if let Some(fault) = crash::take_gpu_fault() {
            self.gpu_fault(ev, fault);
            return;
        }
        if let Some(d) = &self.display {
            let still_menu = self.still_menu();
            let cap = if d.scene.is_none() {
                30
            } else if !still_menu && self.living_backdrop() && !self.finale.animating(false) {
                // A running backdrop behind a menu does not need the full frame rate.
                self.settings.cap.clamp(30, 240).min(30)
            } else if still_menu {
                if self.pad_sample.is_some() {
                    30
                } else if self.page == Page::Join {
                    5 // Keep pace with the browser's 200 ms discovery refresh.
                } else {
                    2
                }
            } else {
                let cap = self.settings.cap.clamp(30, 240);
                match d.refresh_hz() {
                    // At or above the display's rate, vsync paces the frames
                    // (the surface presents FIFO). A software timer on top
                    // would beat against it. The timer stays only as a net,
                    // a quarter above the refresh rate.
                    Some(hz) if cap >= hz => hz.saturating_add(hz / 4).max(30),
                    _ => cap,
                }
            };
            let interval = std::time::Duration::from_secs_f64(1. / f64::from(cap));
            let mut due = self.last + interval;
            if still_menu
                && self.drawable()
                && let Some(repaint) = self.ui_repaint_at
            {
                let next_frame = self.last + std::time::Duration::from_secs_f64(1. / 60.);
                due = due.min(repaint.max(next_frame));
            }
            if Instant::now() >= due {
                if self.drawable() {
                    d.window.request_redraw();
                    ev.set_control_flow(ControlFlow::Wait);
                } else {
                    // LAN input and the match clock continue when there is no surface to paint.
                    self.frame();
                    ev.set_control_flow(ControlFlow::WaitUntil(self.last + interval));
                    if self.exit {
                        ev.exit();
                    }
                }
            } else {
                ev.set_control_flow(ControlFlow::WaitUntil(due));
            }
        }
    }
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.save_unsaved(&data_dir());
        if let Some(runner) = self.link.as_mut().and_then(Link::recorder)
            && let Err(error) = runner.flush()
        {
            crate::diag!("Couldn’t finish writing the recording. {error}");
        }
        crash::mark_clean_exit(&data_dir());
    }
}
impl GameApp {
    /// Retry unsaved results and save pending edits on exit.
    fn save_unsaved(&mut self, dir: &Path) {
        if self.result_save_pending
            || self.guest_controls_dirty
            || matches!(
                self.page,
                Page::Settings
                    | Page::Advanced
                    | Page::Accessibility
                    | Page::Controls
                    | Page::Garage
                    // A match set up but not started keeps its bots, mode and arena.
                    | Page::SkirmishSelect
                    | Page::HostSelect
                    | Page::Courses
                    | Page::Home
            )
        {
            self.save_at(dir);
            if !self.profile_warning.is_empty() {
                crate::diag!("{}", self.profile_warning);
            }
        }
    }
}
/// Width in pixels of exported clips.
const CLIP_WIDTH: u32 = 480;

/// Where photo mode saves the next picture: a "photos" folder beside the
/// replays, named by the time it was taken.
fn photo_path() -> std::path::PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    data_dir().join(saved_media::PHOTOS).join(format!(
        "pecking-order-{}-{:03}.png",
        now.as_secs(),
        now.subsec_millis()
    ))
}

/// `--version`: the build and the rules it plays, for a bug report or to
/// match a friend's room.
fn version_line() -> String {
    format!(
        "pecking-order {} (rules {})",
        env!("CARGO_PKG_VERSION"),
        peck_session::VERSION
    )
}

/// `--help`: every launch option on a line of its own, the environment
/// variables, and where the data folder is.
fn help_text() -> String {
    let rows: &[(&str, &str)] = &[
        (
            "(no option)",
            "Open the game at Home; a second launch raises the open window",
        ),
        (
            "--ride",
            "Start a standard Ride with automatic bot difficulty",
        ),
        (
            "--ride-xl",
            "Start a Ride on The Coop with automatic difficulty",
        ),
        (
            "--skirmish",
            "Use the bot count and skill you set in Arena skirmish",
        ),
        ("--practice", "Ride the Movement course"),
        ("--target-practice", "Ride the Firing range"),
        ("--gallery", "Ride the Gallop Gallery"),
        ("--gorge", "Ride Gorge Run"),
        ("--narrows", "Ride The Narrows"),
        ("--daily", "Ride today's Daily gorge"),
        ("--host", "Host a room on your saved host setup"),
        ("--join", "Open Join a match and search for rooms"),
        (
            "--join CODE",
            "Join an internet room by its six-letter code (--join KMTRWX)",
        ),
        (
            "--join ADDRESS:PORT TOKEN",
            "Join a room from a pasted room invite",
        ),
        ("--replay FILE.peck", "Watch a recording"),
        (
            "pecking-order://...",
            "Open a friend link, a Keep pass or a sign-in callback",
        ),
        (
            "--benchmark [SECONDS]",
            "Time a bot match without a window (1-600 s, default 600)",
        ),
        ("  --rules PROFILE", "  standard (default) or classic"),
        (
            "  --arena NAME",
            "  coop-oval, clover, polder, quarry, cinder, glacier, flyover or mesa",
        ),
        ("  --bots N", "  1-16 bots (default 8)"),
        ("  --views N", "  Follow 1-4 riders using the couch layouts"),
        ("  --preset NAME", "  ultra-low, low, medium, high or ultra"),
        (
            "  --warmup SECONDS",
            "  Unmeasured warm-up before both windows (0-600)",
        ),
        ("  --1080p", "  Render at 1920x1080 instead of 1280x720"),
        ("  --scale PERCENT", "  Render scale, 40-100"),
        (
            "  --recommended",
            "  The graphics preset recommended for this GPU",
        ),
        ("  --high-shadows", "  High shadow quality"),
        ("  --antialias", "  Turn antialiasing on"),
        ("  --software", "  Use the software renderer"),
        (
            "--asset-check [DIR]",
            "Write the art check report (default reports/art)",
        ),
        ("-V, --version", "Print the version and rules version"),
        ("-h, --help", "Print this help"),
    ];
    let mut out = format!("{}\n\nUsage: pecking-order [OPTION]\n\n", version_line());
    for (flag, what) in rows {
        out.push_str(&format!("  {flag:<27} {what}\n"));
    }
    out.push_str(
        "\nEnvironment:\n  \
         PECK_DATA_DIR               Use this folder for settings, recordings and saves\n  \
         PECK_RELAYS                 Nostr relays for this run, comma separated (wss://...)\n\n\
         Data folder (settings, recordings, crash reports):\n  ",
    );
    out.push_str(&data_dir().display().to_string());
    out.push_str(
        "\n  Linux: $XDG_DATA_HOME/pecking-order, else ~/.local/share/pecking-order\n  \
         Windows: %LOCALAPPDATA%\\pecking-order\n",
    );
    out
}

/// A launch argument the game can't use: printed as a plain line, and the
/// process exits with status 2.
#[derive(Debug)]
struct Usage(String);
impl std::fmt::Display for Usage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for Usage {}
fn usage(line: impl Into<String>) -> Box<dyn std::error::Error + Send + Sync> {
    Box::new(Usage(line.into()))
}

/// An error leaves one plain `Error: …` line on stderr: status 2 for a bad
/// launch argument, 1 for anything else.
fn main() -> std::process::ExitCode {
    match launch() {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Error: {e}");
            std::process::ExitCode::from(if e.is::<Usage>() { 2 } else { 1 })
        }
    }
}

fn launch() -> Result<()> {
    // Help and the version touch nothing: no data folder, no crash hook.
    match std::env::args().nth(1).as_deref() {
        Some("-h" | "--help") => {
            print!("{}", help_text());
            return Ok(());
        }
        Some("-V" | "--version") => {
            println!("{}", version_line());
            return Ok(());
        }
        _ => {}
    }
    // A panic anywhere writes crash-<time>.txt to the data folder. The
    // benchmark runs from a terminal or CI, where a modal dialog would hang.
    let benchmark = std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == "--benchmark");
    crash::install(data_dir(), !benchmark);
    let mut launch = std::env::args_os().skip(1);
    if launch.next().is_some_and(|arg| arg == "--replay") {
        if launch.next().is_none() || launch.next().is_some() {
            return Err(usage(
                "Provide one recording path for --replay. See --help.",
            ));
        }
        return run_desktop();
    }
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|s| s == "--benchmark") {
        return benchmark::run(&args[2..]);
    }
    if args.get(1).is_some_and(|s| s == "--asset-check") {
        if args.len() > 3 || args.get(2).is_some_and(|path| path.starts_with("--")) {
            return Err(usage(
                "Provide one output directory for --asset-check. See --help.",
            ));
        }
        return assets::check(
            args.get(2)
                .map(std::path::Path::new)
                .unwrap_or(std::path::Path::new("reports/art")),
        );
    }
    match args.get(1).map(String::as_str) {
        None => {
            // A second plain launch (a double-clicked icon, a pinned entry
            // clicked again): bring the open window forward instead.
            if !first_instance() {
                social::forward_raise(&data_dir())?;
                println!("Pecking Order is already open");
                return Ok(());
            }
        }
        Some(
            "--practice" | "--target-practice" | "--gallery" | "--gorge" | "--narrows" | "--daily"
            | "--skirmish" | "--ride" | "--ride-xl" | "--host" | "--join",
        ) if args.len() == 2 => {}
        Some("--join") => {
            let typed = args[2..].join(" ");
            if peck_session::room_code(&typed).is_none() {
                parse_invitation(&typed).map_err(|e| usage(e.to_string()))?;
            }
        }
        Some(link)
            if (keeps::is_pass_link(link) || account::is_friend_link(link)) && args.len() == 2 =>
        {
            // The game is already open: hand it the link and go.
            if !first_instance() {
                social::forward(&data_dir(), link)?;
                println!("Pecking Order is already open; the link is opening there.");
                return Ok(());
            }
        }
        Some(link) if account::is_signin_link(link) && args.len() == 2 => {
            // My Signet's callback while the game is open: that window
            // finishes the sign-in over the relay by itself.
            if !first_instance() {
                println!("Pecking Order is already open; it finishes the sign-in by itself.");
                return Ok(());
            }
        }
        Some(option) => {
            return Err(usage(format!(
                "Invalid launch arguments for {option}. See --help."
            )));
        }
    }
    // Every window holds the lock if it's free, whatever it was launched
    // with (a --skirmish or --ride launch too), so a later plain launch
    // finds it and raises it rather than opening a second game.
    let _ = first_instance();
    run_desktop()
}

/// Whether no other Pecking Order window holds this data folder. The first
/// one keeps a lock on `instance.lock` until it quits.
fn first_instance() -> bool {
    static LOCK: std::sync::OnceLock<Option<std::fs::File>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| {
        let _ = std::fs::create_dir_all(data_dir());
        let file = std::fs::File::create(data_dir().join("instance.lock")).ok()?;
        file.try_lock().ok().map(|()| file)
    })
    .is_some()
}

/// What the My Signet pages show this frame.
fn account_view(
    a: &mut account::Account,
    roster_names: &std::collections::BTreeMap<u64, String>,
    picker: bool,
) -> ui::AccountView {
    let book = a.played_with();
    let contacts = a
        .contacts()
        .iter()
        .map(|c| ui::ContactRow {
            name: c.display_name.clone(),
            tier: match c.tier {
                Some(decented_signet::Tier::Kin) => "Kin",
                Some(decented_signet::Tier::Kith) => "Kith",
                Some(decented_signet::Tier::Ken) => "Ken",
                None => "",
            },
            may_invite: c.tier.is_some_and(|t| t.may_invite()) && !c.blocked,
            played: c
                .identities
                .iter()
                .any(|k| book.iter().any(|e| e.persona_key() == Some(*k))),
        })
        .collect();
    ui::AccountView {
        name: a.signed_in().then(|| a.display_name()).flatten(),
        attested: a.attested(),
        stage: a.stage.clone(),
        app_link: a.app_link(),
        qr: a.nostrconnect_uri(),
        bunker: a.signing_in_with_bunker(),
        pair: a.pair.clone(),
        pair_links: a.pairing_links(),
        has_grant: a.has_contacts_grant(),
        stale: a.contacts_stale(),
        refreshing: a.refreshing_contacts(),
        contacts,
        played_with: book.len(),
        invites: a
            .invites
            .iter()
            .map(|i| ui::InviteRow {
                from: i.display_sender(),
                code: i.payload.code.clone(),
            })
            .collect(),
        notice: a.notice.clone(),
        roster_names: roster_names.clone(),
        picker,
        social: Default::default(),
        added_you: a.added_you.iter().map(|(_, name)| name.clone()).collect(),
        notice_age: f32::INFINITY,
        daily: a.daily_board_view(ghost::today()),
    }
}

/// The My Signet account. Debug builds can stand in a fake My Signet with
/// `PECK_FAKE_SIGNET=NAME` (an in-memory relay, nothing goes online).
fn open_account(relays: &relays::Relays) -> account::Account {
    #[cfg(debug_assertions)]
    if let Ok(name) = std::env::var("PECK_FAKE_SIGNET") {
        let net = decented_signet::relay::FakeNetwork::new();
        return account::Account::with_fake_network(&data_dir(), net, Some(&name));
    }
    account::Account::open(&data_dir(), relays)
}

fn run_desktop() -> Result<()> {
    // Drain the optional controller pipe even while a menu is open.
    let _ = joystick::poll();
    let result = (|| {
        let events = EventLoop::<AccessibilityEvent>::with_user_event().build()?;
        events.set_control_flow(ControlFlow::Poll);
        let mut app = GameApp::new();
        app.accessibility_events = Some(events.create_proxy());
        // Keep the replay library within its limits: the oldest unkept
        // replays go first, never the movement course's best lap.
        let best_lap = app.settings.best_lap_recording.clone();
        let records = data_dir().join("records");
        // Only the game holding the data folder sweeps empty recordings:
        // another game open on it may be writing one.
        let sole = first_instance();
        let _ = std::thread::Builder::new()
            .name("replay-trim".into())
            .spawn(move || {
                let keep: Vec<&str> = best_lap.iter().map(String::as_str).collect();
                if sole {
                    let swept = replay_files::sweep_empty(&records, &keep);
                    if swept > 0 {
                        crate::diag!("replays: removed {swept} empty recordings");
                    }
                }
                let removed = replay_files::trim(&records, &keep);
                if removed > 0 {
                    crate::diag!("replays: trimmed {removed} old replays");
                }
            });
        // The panic hook has written the report and shown the dialog; what
        // the settings pages changed is saved before the game closes.
        let run =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| events.run_app(&mut app)));
        let run = match run {
            Ok(run) => run,
            Err(panic) => {
                app.save_unsaved(&data_dir());
                std::panic::resume_unwind(panic);
            }
        };
        run?;
        if app.display.is_none() {
            return Err(app.status.into());
        }
        Ok(())
    })();
    if let Err(error) = &result {
        show_startup_error(&format!(
            "The game could not open its window or graphics device. Launch it from a desktop session with an up-to-date graphics driver.\n\n{error}"
        ));
    }
    result
}

fn show_startup_error(error: &str) {
    crash::show_error("Pecking Order could not start", error);
}

#[cfg(test)]
mod couch_tests;
#[cfg(test)]
mod reconnect_tests;
#[cfg(test)]
mod settlement_tests;

#[cfg(test)]
mod binding_edit_tests {
    use super::*;

    #[test]
    fn wheel_steps_combine_in_both_directions_and_skip_empty_slots() {
        let mut kit = peck_session::Loadout::default();
        assert_eq!(wheel_slot(kit, 1, false), None);
        assert_eq!(wheel_slot(kit, -1, false), None);
        kit.slots[2].ammo = 2;
        for direction in [1, -1] {
            let choice = wheel_slot(kit, direction, false).unwrap();
            let i = Input {
                slot: peck_session::ARENA_MOVEMENT | peck_session::ANALOG_MOVEMENT | choice,
                ..Default::default()
            };
            assert_eq!(i.equipment_slot(), 4);
            assert_eq!(wheel_slot(kit, 2 * direction, false), Some(1));
        }
        kit.slots[0].ammo = 1;
        assert_eq!(wheel_slot(kit, -2, false), Some(2));
        assert_eq!(wheel_slot(kit, 2, false), Some(4));
        assert_eq!(wheel_slot(kit, -3, false), Some(1));
    }

    #[test]
    fn the_wheel_wraps_through_all_four_slots() {
        let mut kit = peck_session::Loadout::default();
        for slot in &mut kit.slots {
            slot.ammo = 1;
        }
        assert_eq!(
            [1, 2, 3, 4].map(|step| wheel_slot(kit, step, false)),
            [Some(2), Some(3), Some(4), Some(1)]
        );
        assert_eq!(
            [-1, -2, -3, -4].map(|step| wheel_slot(kit, step, false)),
            [Some(4), Some(3), Some(2), Some(1)]
        );
    }

    #[test]
    fn the_wheel_steps_back_past_empty_slots() {
        let mut kit = peck_session::Loadout::default();
        assert_eq!(previous_weapon(&kit, false), None, "only the beak");
        kit.slots[1].ammo = 3;
        assert_eq!(previous_weapon(&kit, false), Some(2));
        kit.selected = 2;
        assert_eq!(previous_weapon(&kit, false), Some(0));
        kit.slots[0].ammo = 1;
        assert_eq!(previous_weapon(&kit, false), Some(1));
    }

    #[test]
    fn a_binding_conflict_changes_both_controls_only_after_confirmation() {
        let mut app = GameApp::new();
        app.settings.bindings = Default::default();
        app.set_page(Page::Controls);
        app.choose(Choice::Bind(7)).unwrap();
        app.propose_binding(7, "F11".into());
        assert_eq!(app.binding, Some(BindingEdit::Listening(7)));
        assert!(app.binding_note.unwrap().starts_with("Reserved shortcut"));
        app.propose_binding(7, "KeyW".into());
        assert_eq!(
            app.binding,
            Some(BindingEdit::Conflict {
                action: 7,
                other: 0
            })
        );
        assert_eq!(app.settings.bindings.raw(0), "KeyW");
        assert_eq!(app.settings.bindings.raw(7), "KeyQ");
        app.choose(Choice::CancelBindingSwap).unwrap();
        assert_eq!(app.settings.bindings.raw(0), "KeyW");
        assert_eq!(app.settings.bindings.raw(7), "KeyQ");

        app.choose(Choice::Bind(7)).unwrap();
        app.propose_binding(7, "KeyW".into());
        app.choose(Choice::SwapBindings).unwrap();
        assert_eq!(app.settings.bindings.raw(0), "KeyQ");
        assert_eq!(app.settings.bindings.raw(7), "KeyW");
        assert_eq!(app.binding, None);

        app.choose(Choice::Bind(7)).unwrap();
        app.propose_binding(7, "KeyK".into());
        assert_eq!(app.binding, None);
        assert_eq!(app.settings.bindings.raw(7), "KeyK");
    }
}

/// The pages that keep the split views up while couch guests ride: riding,
/// Pause, and every page reached from Pause.
/// [`GameApp::couch_waiting`] from the parts it reads.
fn couch_waiting_in(link: &Option<Link>, mode: Choice, guests: &[guest::Guest]) -> Vec<usize> {
    let Some(Link::Local(o)) = link else {
        return Vec::new();
    };
    if mode != Choice::Bots {
        return Vec::new();
    }
    guests
        .iter()
        .filter(|g| g.local_id().is_some_and(|id| !o.locals.contains(&id)))
        .map(|g| g.number)
        .collect()
}

fn guest_sheet_parts(guests: &[guest::Guest], seated: &[bool]) -> [[f32; 4]; MAX_GUESTS + 1] {
    // Viewports pack together while settings and sheets keep their seat index.
    let layout_waiting: Vec<_> = seated
        .iter()
        .enumerate()
        .filter_map(|(i, &seated)| (!seated).then_some(i + 2))
        .collect();
    let layout = ui::sheet_parts(guests.len(), &layout_waiting);
    let mut parts = [ui::FULL_PART; MAX_GUESTS + 1];
    for (g, part) in guests.iter().zip(layout.into_iter().skip(1)) {
        parts[g.slot() + 1] = part;
    }
    parts
}

#[cfg(test)]
mod guest_seat_tests {
    use super::*;
    use gilrs::{Button, GamepadId};

    fn id(n: usize) -> GamepadId {
        serde_json::from_value(n.into()).unwrap()
    }

    fn sample(n: usize, buttons: &[Button]) -> gamepad::Other {
        gamepad::Other {
            id: id(n),
            sample: Default::default(),
            drive: glam::Vec2::ZERO,
            look: glam::Vec2::ZERO,
            buttons: buttons.iter().map(|&button| (button, true)).collect(),
        }
    }

    fn three_guests() -> Result<GameApp> {
        let mut app = GameApp::new();
        app.page = Page::Home;
        for n in 1..=3 {
            assert!(app.join_couch(Some(id(n)))?);
        }
        Ok(app)
    }

    #[test]
    fn guest_calibration_follows_the_seat_across_pad_changes() -> Result<()> {
        let mut app = three_guests()?;
        app.settings.controller_sticks.aim_response = 2.5;
        app.settings.guest_controls[1].sticks.aim_response = 1.1;
        app.settings.guest_controls[2].sticks.aim_response = 1.3;
        app.guests[1].pad = Some(id(9));
        app.guests.swap(0, 2);
        let curve = |n| guest_sticks(&app.guests, &app.settings, id(n)).aim_response;
        assert_eq!(curve(9), 1.1);
        assert_eq!(curve(3), 1.3);
        assert_eq!(curve(2), gamepad::Sticks::default().aim_response);
        Ok(())
    }

    #[test]
    fn guest_pad_returns_to_the_same_seat_or_is_replaced_by_a_spare() -> Result<()> {
        let mut app = three_guests()?;
        app.page = Page::Waiting;
        let mut pad = gamepad::State {
            buttons: vec![(Button::North, true)],
            others: vec![sample(2, &[]), sample(3, &[])],
            ..Default::default()
        };
        let main = Some(id(0));
        app.update_guest_pads(main, &mut pad)?;
        assert_eq!(pad.buttons, [(Button::North, true)]);
        assert_eq!(app.guests[0].pad, Some(id(1)));

        pad.buttons.clear();
        pad.others.push(sample(1, &[Button::Start]));
        pad.disconnected_guests.push(id(1));
        app.update_guest_pads(main, &mut pad)?;
        assert!(app.guest_sheets[0].is_some());

        app.page = Page::Play;
        pad.disconnected_guests.clear();
        pad.others.pop();
        pad.others.push(sample(4, &[Button::North]));
        app.update_guest_pads(main, &mut pad)?;
        assert_eq!(app.guests.len(), 3);
        assert_eq!(app.guests[0].pad, Some(id(4)));
        assert_eq!(app.guests[0].local_id(), Some(2));
        assert_eq!(app.guests[1].pad, Some(id(2)));
        assert_eq!(app.guests[2].pad, Some(id(3)));
        assert!(app.guest_sheets[0].is_some());

        // The original controller is now free and can occupy a different seat.
        app.drop_guest(3);
        app.page = Page::Home;
        pad.others = vec![sample(1, &[Button::North]), sample(3, &[]), sample(4, &[])];
        app.update_guest_pads(main, &mut pad)?;
        assert_eq!(app.guests[0].pad, Some(id(4)));
        assert_eq!(app.guests[0].local_id(), Some(2));
        assert_eq!(app.guests[1].pad, Some(id(1)));
        assert_eq!(app.guests[1].local_id(), Some(3));
        Ok(())
    }

    #[test]
    fn local_pause_drops_guest_taps_and_latched_fire_but_accepts_a_fresh_jump() -> Result<()> {
        let mut app = three_guests()?;
        app.settings.guest_controls[0] = Default::default();
        app.settings.guest_controls[0].toggles = 1 << controls::PRIMARY_FIRE;
        let mine = app.settings.guest_pad(0).clone();
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.tick = 1;
        frame.id = 2;
        frame.own.spawn_tick = 0;
        frame.own.ack = 0;
        frame.others.clear();
        app.guests[0].deliver(false, &peck_session::encode(&frame));
        let tick = |guest: &mut guest::Guest| {
            guest.tick(&mine, true, DT);
            let packets = guest.take_outbox();
            peck_session::decode::<peck_session::Inputs>(&packets[0], 1024)
                .unwrap()
                .frames[0]
        };
        let mut pad = gamepad::State {
            others: vec![sample(1, &[]), sample(2, &[]), sample(3, &[])],
            ..Default::default()
        };
        let fire = mine.bindings.button(controls::PRIMARY_FIRE).unwrap();
        app.page = Page::Pause;
        for pressed in [true, false] {
            pad.others[0].buttons = vec![(Button::South, pressed), (fire, pressed)];
            app.update_guest_pads(Some(id(0)), &mut pad)?;
        }
        app.page = Page::Play;
        pad.others[0].buttons.clear();
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        for _ in 0..3 {
            assert_eq!(tick(&mut app.guests[0]).buttons, 0);
        }
        pad.others[0].buttons = vec![(Button::South, true), (Button::South, false)];
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        assert_eq!(tick(&mut app.guests[0]).buttons, peck_session::JUMP);
        assert_eq!(tick(&mut app.guests[0]).buttons, 0);
        Ok(())
    }

    #[test]
    fn guest_stick_must_centre_on_entry_and_pad_handover() -> Result<()> {
        for swapped in [false, true] {
            let mut app = three_guests()?;
            app.page = Page::Play;
            app.settings.guest_controls[0] = Default::default();
            app.settings.guest_controls[0].sticks.swapped = swapped;
            let mut pad = gamepad::State {
                others: vec![sample(1, &[Button::Start]), sample(2, &[]), sample(3, &[])],
                ..Default::default()
            };
            let before = app.settings.guest_controls[0].clone();
            let right = glam::Vec2::X;
            let zero = glam::Vec2::ZERO;
            let sticks = before.sticks;
            let (move_stick, _) = if swapped {
                sticks.apply(zero, right)
            } else {
                sticks.apply(right, zero)
            };
            assert!(move_stick.x > 0.9);
            for n in [1, 4] {
                if n == 4 {
                    pad.others[0] = sample(4, &[Button::North]);
                }
                pad.others[0].drive = move_stick;
                app.update_guest_pads(Some(id(0)), &mut pad)?;
                pad.others[0].buttons.clear();
                for _ in 0..3 {
                    app.update_guest_pads(Some(id(0)), &mut pad)?;
                }
                assert_eq!(app.guests[0].pad, Some(id(n)));
                assert_eq!(app.settings.guest_controls[0], before);
            }
            pad.others[0].drive = zero;
            app.update_guest_pads(Some(id(0)), &mut pad)?;
            pad.others[0].drive = move_stick;
            app.update_guest_pads(Some(id(0)), &mut pad)?;
            assert!(app.settings.guest_controls[0].invert_y);
        }
        Ok(())
    }

    #[test]
    fn reconnect_routes_fresh_taps_after_the_neutral_tick() -> Result<()> {
        let mut app = three_guests()?;
        app.page = Page::Play;
        app.settings.guest_controls[0] = Default::default();
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.tick = 1;
        frame.id = 2;
        frame.twists = peck_session::Twists::STANDARD;
        frame.others.clear();
        frame.own.ack = 0;
        frame.own.spawn_tick = 0;
        frame.own.pos = peck_session::Vec3::new(52., 0.001, -22.);
        frame.own.vel = peck_session::Vec3::Z * 30.;
        frame.own.yaw = 8192;
        frame.own.pitch = 2048;
        app.guests[0].deliver(false, &peck_session::encode(&frame));
        let mut returning = sample(1, &[]);
        returning.buttons = vec![
            (Button::South, true),
            (Button::South, false),
            (Button::LeftThumb, true),
            (Button::LeftThumb, false),
        ];
        let mut pad = gamepad::State {
            disconnected_guests: vec![id(1)],
            others: vec![returning, sample(2, &[]), sample(3, &[])],
            ..Default::default()
        };
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        let mine = app.settings.guest_pad(0).clone();
        let guest = &mut app.guests[0];
        let tick = |guest: &mut guest::Guest| {
            guest.tick(&mine, true, DT);
            let packets = guest.take_outbox();
            peck_session::decode::<peck_session::Inputs>(&packets[0], 1024)
                .unwrap()
                .frames[0]
        };
        let neutral = tick(guest);
        assert_eq!((neutral.forward, neutral.side, neutral.buttons), (0, 0, 0));
        assert_eq!(neutral.slot, peck_session::ARENA_MOVEMENT);
        assert_eq!((neutral.yaw, neutral.pitch), (8192, 2048));
        let fresh = tick(guest);
        assert_eq!(fresh.buttons, peck_session::JUMP);
        assert_eq!((fresh.yaw, fresh.pitch), (0, 0));
        assert_eq!(tick(guest).buttons, 0);
        Ok(())
    }

    #[test]
    fn exiting_play_saves_guest_tuning_from_an_open_sheet() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-guest-tuning-{}", std::process::id()));
        let mut app = three_guests()?;
        app.settings = ui::Settings::default();
        app.settings.migrate();
        app.page = Page::Play;
        let mut pad = gamepad::State {
            others: vec![sample(1, &[]), sample(2, &[Button::Start]), sample(3, &[])],
            ..Default::default()
        };
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        assert!(!app.guest_controls_dirty);
        let mut edits = vec![Button::DPadDown; 5];
        edits.push(Button::DPadRight);
        edits.extend([Button::DPadDown; 4]);
        edits.push(Button::South);
        pad.others[1] = sample(2, &edits);
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        assert!(app.guest_controls_dirty);
        assert!(app.guest_sheets[1].is_some());
        app.save_unsaved(&dir);
        assert!(!app.guest_controls_dirty);
        let (loaded, warning) = profile::load(&dir);
        assert!(warning.is_empty());
        assert_eq!(loaded.guest_pad(1).sticks.aim_response, 1.75);
        assert!(loaded.guest_pad(1).sticks.swapped);
        assert_eq!(loaded.guest_pad(0).sticks, gamepad::Sticks::default());
        assert_eq!(loaded.guest_pad(2).sticks, gamepad::Sticks::default());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn removing_a_middle_guest_keeps_the_survivors_sheet_and_settings() -> Result<()> {
        let mut app = three_guests()?;
        app.page = Page::Waiting;
        app.settings.guest_controls[1].invert_y = true;
        app.settings.guest_controls[2].invert_y = false;
        app.guest_sheets[2] = Some(ui::GuestSheet::open());
        let mut pad = gamepad::State {
            others: vec![sample(1, &[]), sample(2, &[Button::East]), sample(3, &[])],
            ..Default::default()
        };
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        assert_eq!(
            app.guests.iter().map(|g| g.number).collect::<Vec<_>>(),
            [2, 4]
        );
        assert!(app.guest_sheets[1].is_none());
        assert!(app.guest_sheets[2].is_some());
        let parts = guest_sheet_parts(&app.guests, &[true, true]);
        assert_eq!(parts[3], ui::split_parts(3)[2]);

        pad.others = vec![sample(1, &[]), sample(3, &[Button::South])];
        app.update_guest_pads(Some(id(0)), &mut pad)?;
        assert!(app.settings.guest_pad(2).invert_y);
        assert!(app.settings.guest_pad(1).invert_y);
        assert_eq!(app.free_guest_number(), Some(3));

        app.page = Page::Home;
        assert!(app.join_couch(Some(id(4)))?);
        assert_eq!(app.guests[1].local_id(), Some(3));
        app.guest_sheets[1] = Some(ui::GuestSheet::open());
        app.drop_guest(3);
        assert!(app.guest_sheets[1].is_none());
        assert!(app.guest_sheets[2].is_some());
        Ok(())
    }
}

fn split_page(page: Page) -> bool {
    matches!(
        page,
        Page::Play
            | Page::Pause
            | Page::Settings
            | Page::Advanced
            | Page::Accessibility
            | Page::Controls
            | Page::Relays
            | Page::Account
            | Page::Contacts
            | Page::Friends
            | Page::FriendLink
            | Page::PlayedWith
            | Page::Keeps
            | Page::Passes
    )
}

#[cfg(test)]
mod split_page_tests {
    use super::*;

    /// Round 18: with a couch guest in a LAN match, player 1 opening any
    /// page from Pause keeps the split views up and the guest riding.
    #[test]
    fn pages_from_pause_keep_the_split_and_the_guests_riding() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-split-pages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let host = DesktopHost::open(&dir, Rules::default(), 42, false)?;
        let mut app = GameApp::new();
        app.link = Some(Link::Lan {
            host: Some(Box::new(host)),
            client: None,
        });
        app.set_page(Page::Pause);
        assert!(!app.couch_live(), "no guest, no split");
        app.guests.push(guest::Guest::join(
            &dir,
            None,
            &guest::Door::Local(2),
            app.settings.livery,
            2,
        )?);
        for page in [
            Page::Play,
            Page::Pause,
            Page::Settings,
            Page::Advanced,
            Page::Accessibility,
            Page::Controls,
            Page::Relays,
            Page::Friends,
            Page::Passes,
        ] {
            app.set_page(page);
            assert!(
                app.couch_live(),
                "{page:?} keeps the split and the guests riding"
            );
        }
        // The lobby and the results are the whole window's, as before.
        for page in [Page::Waiting, Page::Results, Page::Home] {
            app.set_page(page);
            assert!(!app.couch_live(), "{page:?}");
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}

#[cfg(test)]
mod rematch_tests {
    use super::*;
    use peck_session::{ArenaId, Client};
    use std::time::Duration;

    fn until(what: &str, mut check: impl FnMut() -> Result<bool>) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !check()? {
            if Instant::now() >= deadline {
                return Err(format!("never reached: {what}").into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }

    fn room(app: &mut GameApp) -> &mut DesktopHost {
        match &mut app.link {
            Some(Link::Lan {
                host: Some(host), ..
            }) => host,
            _ => panic!("not hosting"),
        }
    }

    /// Results' Rematch in a hosted room: one press starts the next match
    /// in the same room, on the dials' arena with the dials' bots, and both
    /// guests keep their seats and are carried into it.
    #[test]
    fn a_host_rematch_keeps_the_guests_and_takes_the_dials() -> Result<()> {
        let dir = crate::couch_tests::scratch().join("rematch-room");
        let _ = std::fs::remove_dir_all(&dir);
        let start = Rules {
            map: ArenaId::ALL[0],
            ..Rules::default()
        };
        let mut app = GameApp::new();
        app.settings = ui::Settings::default();
        app.settings.map = start.map;
        app.settings.lan_bots = 0;
        app.link = Some(Link::Lan {
            host: Some(Box::new(DesktopHost::open(&dir, start, 42, false)?)),
            client: None,
        });
        assert_eq!(app.rematch_dials(), Some(ui::RematchDials::Room));
        until("the room opens", || {
            room(&mut app).poll()?;
            Ok(room(&mut app).address.is_some())
        })?;
        let address = room(&mut app).address.as_ref().unwrap();
        let (socket, token) = (address.socket, address.token.clone());
        let mut riders: [Client; 2] = std::array::from_fn(|_| Client::dial(&dir, socket, &token));
        let poll = |riders: &mut [Client; 2], app: &mut GameApp| -> Result<()> {
            room(app).poll()?;
            for rider in riders.iter_mut() {
                rider.poll()?;
            }
            Ok(())
        };
        until("both guests seated", || {
            poll(&mut riders, &mut app)?;
            Ok(riders
                .iter()
                .all(|r| r.id.is_some() && r.lobby.as_ref().is_some_and(|l| l.riders.len() == 2)))
        })?;
        let seats = riders.each_ref().map(|r| r.id);
        room(&mut app).start_grid();
        until("the first match", || {
            poll(&mut riders, &mut app)?;
            Ok(riders.iter().all(|r| {
                r.view
                    .latest
                    .as_ref()
                    .is_some_and(|s| s.arena.map == start.map)
            }))
        })?;
        room(&mut app).finish_match();
        until("the results", || {
            poll(&mut riders, &mut app)?;
            Ok(riders.iter().all(|r| r.view.finished.is_some()))
        })?;
        // The dials: two bots, and the last arena.
        let kind = ui::RematchDials::Room;
        for _ in 0..2 {
            app.settings.lan_bots = kind.step_bots(app.settings.lan_bots, true);
        }
        app.settings.map = ui::rematch_step_arena(app.settings.map, false);
        let next = *ArenaId::ALL.last().unwrap();
        assert_eq!((app.settings.lan_bots, app.settings.map), (2, next));
        app.choose(Choice::Rematch)?;
        // Straight into the countdown: no lobby wait for a host's start.
        until("the rematch's countdown, with the dials' bots", || {
            poll(&mut riders, &mut app)?;
            Ok(riders.iter().all(|r| {
                r.lobby.as_ref().is_some_and(|l| {
                    (l.arena, l.bots, l.riders.len()) == (next, 2, 2) && l.countdown.is_some()
                })
            }))
        })?;
        until("the rematch, with every guest in it", || {
            poll(&mut riders, &mut app)?;
            Ok(room(&mut app).rules.bots == 2
                && riders.iter().all(|r| {
                    r.view.finished.is_none()
                        && r.view
                            .latest
                            .as_ref()
                            .is_some_and(|s| s.arena.map == next && s.own.hp > 0)
                }))
        })?;
        assert_eq!(room(&mut app).rules.map, next);
        assert_eq!(riders.each_ref().map(|r| r.id), seats, "the same seats");
        assert!(riders.iter().all(|r| r.closed.is_none()));
        drop(riders);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// A skirmish's Rematch plays the dials' bots and arena; a Ride from
    /// Home, whose field the ramp sets, has no dials.
    #[test]
    fn a_skirmish_rematch_takes_the_dials() -> Result<()> {
        let _ = crate::couch_tests::scratch();
        let mut app = GameApp::new();
        app.settings = ui::Settings::default();
        app.settings.training.offered = true;
        app.training_offer = None;
        app.settings.map = ArenaId::ALL[0];
        app.settings.bots = 3;
        app.choose(Choice::SelectSkirmish)?;
        app.choose(Choice::Bots)?;
        let kind = app.rematch_dials().expect("a skirmish has dials");
        assert_eq!(kind, ui::RematchDials::Skirmish);
        app.settings.bots = kind.step_bots(app.settings.bots, true);
        app.settings.map = ui::rematch_step_arena(app.settings.map, true);
        app.choose(Choice::Rematch)?;
        let Some(Link::Local(local)) = &app.link else {
            panic!("no local match");
        };
        let rules = local.runner.game.rules();
        assert_eq!((rules.bots, rules.map), (4, ArenaId::ALL[1]));
        assert_eq!(app.rematch_dials(), Some(ui::RematchDials::Skirmish));
        // Down to the fewest bots a skirmish takes, and no further.
        for _ in 0..20 {
            app.settings.bots = kind.step_bots(app.settings.bots, false);
        }
        app.choose(Choice::Rematch)?;
        let Some(Link::Local(local)) = &app.link else {
            panic!("no local match");
        };
        assert_eq!(local.runner.game.rules().bots, 1);
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        assert_eq!(app.rematch_dials(), None);
        Ok(())
    }
}

#[cfg(test)]
mod training_flow_tests {
    use super::*;

    fn app() -> GameApp {
        let mut app = GameApp::new();
        app.settings = Settings::default();
        app.training_offer = None;
        app
    }

    #[test]
    fn a_first_heat_or_skirmish_is_offered_training_once() {
        let mut app = app();
        for (page, opt) in [
            (Page::Cup, Choice::Heat),
            (Page::SkirmishSelect, Choice::Bots),
        ] {
            app.set_page(page);
            assert!(app.training_offer_due(opt));
        }
        // Other starts are never held up: the launch flags, practice, LAN.
        app.set_page(Page::Home);
        assert!(!app.training_offer_due(Choice::Bots));
        app.set_page(Page::Cup);
        for opt in [
            Choice::Practice,
            Choice::TargetPractice,
            Choice::Host,
            Choice::BasicTraining,
        ] {
            assert!(!app.training_offer_due(opt));
        }
        // While the offer is open, a second press does not stack another.
        app.training_offer = Some(Choice::Heat);
        assert!(!app.training_offer_due(Choice::Heat));
    }

    #[test]
    fn the_offer_never_returns_after_a_skip_or_a_finish() {
        let mut app = app();
        app.set_page(Page::Cup);
        app.settings.training.offered = true;
        assert!(!app.training_offer_due(Choice::Heat));
        let mut finished = self::app();
        finished.set_page(Page::Cup);
        finished.settings.complete_training();
        finished.settings.training.offered = false;
        assert!(!finished.training_offer_due(Choice::Heat));
    }

    #[test]
    fn escape_leaves_the_my_signet_pages_for_where_they_were_opened() -> Result<()> {
        let mut app = app();
        app.set_page(Page::Settings);
        app.choose(Choice::Account)?;
        assert!(app.page == Page::Account);
        app.choose(Choice::Contacts)?;
        assert!(app.page == Page::Contacts);
        app.go_back()?;
        assert!(app.page == Page::Settings, "Back returns past both pages");
        app.set_page(Page::Home);
        app.choose(Choice::Account)?;
        app.go_back()?;
        assert!(app.page == Page::Home);
        Ok(())
    }

    #[test]
    fn the_relays_page_goes_back_to_where_it_was_opened() -> Result<()> {
        let mut app = app();
        app.set_page(Page::Settings);
        app.choose(Choice::Relays)?;
        assert!(app.page == Page::Relays);
        app.choose(Choice::RelayTab(relays::Which::SignIn))?;
        assert!(app.relays.tab == relays::Which::SignIn);
        app.choose(Choice::Back)?;
        assert!(app.page == Page::Settings, "the Back button");
        app.choose(Choice::Account)?;
        app.choose(Choice::Relays)?;
        app.go_back()?;
        assert!(app.page == Page::Account, "Escape");
        app.choose(Choice::Back)?;
        assert!(
            app.page == Page::Settings,
            "My Signet's Back button returns to Settings"
        );
        Ok(())
    }

    #[test]
    fn asking_for_a_heat_opens_the_offer_and_escape_closes_it_unanswered() -> Result<()> {
        let mut app = app();
        app.set_page(Page::Cup);
        app.choose(Choice::Heat)?;
        assert!(app.training_offer == Some(Choice::Heat));
        assert!(app.link.is_none(), "no match starts behind the offer");
        app.go_back()?;
        assert!(app.training_offer.is_none());
        assert!(app.page == Page::Cup);
        assert!(app.settings.training.should_offer());
        Ok(())
    }

    #[test]
    fn ride_plays_speed_kills_whatever_the_house_rules_and_a_rematch_keeps_it() -> Result<()> {
        use peck_session::{Mode, Twists};
        let local = |app: &GameApp| match &app.link {
            Some(Link::Local(o)) => {
                let game = &o.runner.game;
                assert_eq!(game.rules().map, ArenaId::CoopXl);
                (game.mode(), game.twists())
            }
            _ => panic!("no local match"),
        };
        let mut app = app();
        app.settings.training.offered = true;
        app.settings.map = ArenaId::CoopXl;
        app.settings.skirmish_mode = Mode::Teams;
        app.settings.twists = Twists(Twists::NOBODY_DIES | Twists::ANY_SADDLE);
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        assert_eq!(local(&app), (Mode::FreeForAll, Twists::STANDARD));
        app.choose(Choice::Rematch)?;
        assert_eq!(local(&app), (Mode::FreeForAll, Twists::STANDARD));
        // Arena skirmish plays the house rules.
        app.choose(Choice::SelectSkirmish)?;
        app.choose(Choice::Bots)?;
        assert_eq!(local(&app), (Mode::Teams, app.settings.twists));
        Ok(())
    }

    #[test]
    fn a_rotating_room_visits_each_arena_in_turn() {
        use peck_session::{ArenaId, Mode, Twists};
        let mut app = app();
        app.settings.room_rotation = rotation::Rotation::Cycle;
        app.settings.lan_mode = Mode::Teams;
        app.settings.twists = Twists(Twists::NOBODY_DIES);
        app.settings.lan_bots = 3;
        let mut visited = vec![app.room_rules()];
        for seed in 1..ArenaId::ALL.len() {
            assert!(app.settings.rotate_room(seed as u64));
            visited.push(app.room_rules());
        }
        assert_eq!(
            visited.iter().map(|r| r.map).collect::<Vec<_>>(),
            ArenaId::ALL
        );
        // Only the arena moves: the house rules and bots ride along.
        assert!(
            visited.iter().all(
                |r| (r.mode, r.twists, r.bots) == (Mode::Teams, Twists(Twists::NOBODY_DIES), 3)
            )
        );
        app.settings.room_rotation = rotation::Rotation::Off;
        assert!(!app.settings.rotate_room(9));
        assert_eq!(Some(&app.room_rules().map), ArenaId::ALL.last());
    }

    #[test]
    fn a_first_ride_from_home_is_offered_training_too() {
        let mut app = app();
        app.set_page(Page::Home);
        app.standard_ride = true;
        assert!(app.training_offer_due(Choice::Bots));
    }

    fn field(app: &GameApp) -> (u8, u8) {
        match &app.link {
            Some(Link::Local(o)) => (o.runner.game.rules().bots, o.runner.game.rules().difficulty),
            _ => panic!("no local match"),
        }
    }

    /// One press of Ride on a fresh profile puts the card on screen; each
    /// answer then takes exactly one more press.
    #[test]
    fn one_press_of_ride_shows_the_offer_and_each_answer_takes_one_more() -> Result<()> {
        // Skip: straight into the Ride, on a newcomer's field.
        let mut app = app();
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        assert!(app.offer_on_screen(), "the first press shows the card");
        assert!(app.link.is_none());
        app.choose(Choice::TrainingSkip)?;
        assert!(app.page == Page::Play && app.mode == Choice::Bots);
        assert_eq!(field(&app), ui::NEWCOMER_FIELD);
        assert!(!app.offer_on_screen());

        // Begin: straight into Basic training, with the Ride to follow.
        let mut app = self::app();
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        app.choose(Choice::TrainingBegin)?;
        assert!(app.page == Page::Play && app.mode == Choice::BasicTraining);
        assert!(app.training_after == Some(Choice::Bots));

        // Escape: closes the card, unanswered; the next Ride shows it again.
        let mut app = self::app();
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        app.go_back()?;
        assert!(!app.offer_on_screen() && app.page == Page::Home);
        assert!(app.link.is_none());
        app.choose(Choice::Ride)?;
        assert!(app.offer_on_screen(), "one press again");
        Ok(())
    }

    /// Training begun from Ride's offer and left from Pause goes on to the
    /// Ride the player asked for, not Home. Begun from Home's Basic
    /// training, leaving still goes Home.
    #[test]
    fn leaving_training_begun_from_ride_lands_in_the_ride() -> Result<()> {
        let mut app = app();
        app.set_page(Page::Home);
        app.choose(Choice::Ride)?;
        app.choose(Choice::TrainingBegin)?;
        assert!(app.page == Page::Play && app.mode == Choice::BasicTraining);
        app.go_back()?;
        assert!(app.page == Page::Pause);
        app.choose(Choice::LeaveTraining)?;
        assert!(app.page == Page::Play, "in a match, not on {:?}", app.page);
        assert!(app.mode == Choice::Bots && app.standard_ride);
        assert!(app.training.is_none() && app.training_after.is_none());
        assert_eq!(field(&app), ui::NEWCOMER_FIELD);

        let mut app = self::app();
        app.set_page(Page::Home);
        app.choose(Choice::BasicTraining)?;
        app.go_back()?;
        app.choose(Choice::LeaveTraining)?;
        assert!(app.page == Page::Home);
        Ok(())
    }

    #[test]
    fn a_newcomer_starts_at_the_bottom_of_the_ride_ramp_and_a_veteran_at_the_top() -> Result<()> {
        let ride = |settings: Settings| -> Result<(u8, u8)> {
            let mut app = app();
            app.settings = settings;
            app.settings.training.offered = true;
            app.set_page(Page::Home);
            app.choose(Choice::Ride)?;
            Ok(field(&app))
        };
        let fresh = Settings::default();
        assert_eq!(ride(fresh.clone())?, ui::NEWCOMER_FIELD);
        // Finishing training no longer jumps straight to seven Club bots.
        let mut trained = fresh.clone();
        trained.complete_training();
        assert_eq!(ride(trained)?, ui::NEWCOMER_FIELD);
        // A profile with matches behind it, from before the ramp: the top.
        let mut played = fresh.clone();
        played.matches = ui::NEWCOMER_MATCHES;
        assert_eq!(ride(played)?, (fresh.bots, fresh.difficulty));
        // Each rung, as Home names it.
        for (rung, field) in ui::RIDE_FIELDS.into_iter().enumerate() {
            let mut on = fresh.clone();
            on.ride_step = Some(rung as u8);
            assert_eq!(ride(on)?, field);
        }
        // A field picked for Arena skirmish leaves the Ride on the ramp.
        let mut picked = fresh.clone();
        picked.bots = 11;
        picked.difficulty = 2;
        assert_eq!(ride(picked)?, ui::NEWCOMER_FIELD);
        // Arena skirmish always plays the field on its page.
        let mut app = app();
        app.settings.training.offered = true;
        app.choose(Choice::SelectSkirmish)?;
        app.choose(Choice::Bots)?;
        assert_eq!(field(&app), (fresh.bots, fresh.difficulty));
        Ok(())
    }

    #[test]
    fn the_ride_ramp_steps_up_on_a_top_two_finish_and_down_after_two_last_places() {
        let mut s = Settings::default();
        assert_eq!(s.ride_rung(), 0);
        assert_eq!(s.ride_field_label(), "3 ROOKIE BOTS");
        // Third of four: stays.
        s.record_ride(3, 4);
        assert_eq!(s.ride_rung(), 0);
        // Second: up, and the results card says so.
        assert_eq!(s.record_ride(2, 4), ui::RampMove::Up);
        assert_eq!(s.ride_rung(), 1);
        assert_eq!(s.ride_field_label(), "3 MIXED BOTS");
        assert_eq!(
            s.next_ride_line(ui::RampMove::Up),
            "Next Ride: 3 MIXED BOTS · up a step"
        );
        // One last place: stays; a middling finish resets the count.
        s.record_ride(6, 6);
        s.record_ride(4, 6);
        s.record_ride(6, 6);
        assert_eq!(s.ride_rung(), 1);
        assert_eq!(
            s.next_ride_line(ui::RampMove::Stay),
            "Next Ride: 3 MIXED BOTS · last again steps down"
        );
        // Two last places in a row: down.
        assert_eq!(s.record_ride(6, 6), ui::RampMove::Down);
        assert_eq!(s.ride_rung(), 0);
        // Wins climb to the top and stay there.
        for _ in 0..8 {
            s.record_ride(1, 8);
        }
        assert_eq!(s.ride_rung(), (ui::RIDE_FIELDS.len() - 1) as u8);
        assert_eq!(s.ride_field(), (7, 1));
        assert_eq!(s.ride_field_label(), "7 CLUB BOTS");
        assert_eq!(s.record_ride(1, 8), ui::RampMove::Stay);
        assert_eq!(
            s.next_ride_line(ui::RampMove::Stay),
            "Next Ride: 7 CLUB BOTS · top of the ramp"
        );
        // A ramp step survives a save.
        let saved: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(saved.ride_rung(), (ui::RIDE_FIELDS.len() - 1) as u8);
    }

    #[test]
    fn the_session_never_borrows_the_skirmish_settings() {
        let mut app = app();
        app.settings.bots = 15;
        app.settings.difficulty = 2;
        app.settings.map = peck_session::ArenaId::RedGorge;
        app.settings.skirmish_mode = peck_session::Mode::Teams;
        let rules = basic_training::rules();
        assert_eq!((rules.bots, rules.difficulty), (1, peck_session::TRAINER));
        assert_eq!(
            rules.twists.0 & !peck_session::Twists::JOUST,
            peck_session::Twists::STANDARD.0 & !peck_session::Twists::JOUST
        );
        assert_eq!(rules.map, peck_session::ArenaId::Coop);
        assert_eq!(rules.mode, peck_session::Mode::FreeForAll);
    }
}

#[cfg(test)]
mod focus_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn pausing_lan_neutralizes_commands_and_preserves_arena_coasting() {
        let mut app = GameApp::new();
        let mut client = Client::dial(&std::env::temp_dir(), "127.0.0.1:9".parse().unwrap(), "");
        let mut frame = Exhibition::new().frame().unwrap();
        frame.twists = Twists::STANDARD;
        client.view.latest = Some(frame);
        app.link = Some(Link::Lan {
            host: None,
            client: Some(client),
        });
        app.page = Page::Pause;
        app.yaw = 1.;
        app.pitch = 0.25;
        app.pad_drive = glam::Vec2::Y;
        app.controls.set(controls::PRIMARY_FIRE, true);
        app.controls.set(steering::RECENTRE, true);
        let aim = app.aim();
        assert_eq!(
            app.tick_input(),
            Input {
                slot: ARENA_MOVEMENT,
                ..aim
            }
        );

        let Some(Link::Lan {
            client: Some(c), ..
        }) = &mut app.link
        else {
            unreachable!();
        };
        c.view.latest.as_mut().unwrap().twists = Twists(0);
        assert_eq!(app.tick_input(), aim);
    }

    #[test]
    fn mouse_tuning_preserves_the_default_and_only_scales_vertical_motion() {
        let mut s = ui::Settings::default();
        let standard = mouse_look(&s, 0., 0., 50., 25.);
        assert_eq!(standard, (50. * 0.0023, -25. * 0.0023));
        s.mouse_vertical_scale = 0.5;
        s.invert_y = true;
        assert_eq!(
            mouse_look(&s, 0., 0., 50., 25.),
            (standard.0, -standard.1 * 0.5)
        );
        assert_eq!(mouse_look(&s, 0., 0., 0., 5000.).1, 1.48);
        assert_eq!(mouse_look(&s, 1., 0.2, f64::NAN, 1.), (1., 0.2));
    }

    #[test]
    fn gadget_taps_and_holds_use_the_mounted_binding_independently_of_the_pad() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "peck-gadget-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos(),
        ));
        let runner = Runner::new(
            &directory,
            Rules {
                bots: 1,
                twists: Twists::STANDARD,
                ..Default::default()
            },
            42,
        )?;
        let mounted = runner.game.snapshot(1001).unwrap();
        let mut view = ClientView::default();
        view.latest = Some(mounted.clone());
        let mut app = GameApp::new();
        app.settings = Settings::default();
        app.link = Some(Link::Local(Box::new(Offline {
            runner,
            view,
            locals: Vec::new(),
            mail: Vec::new(),
        })));
        app.set_page(Page::Play);
        app.ride_button("KeyF", true);
        assert_eq!(app.tick_input().buttons & USE, 0);

        app.ride_button("MouseRight", true);
        app.ride_button("MouseRight", false);
        app.settings.controller_active = true;
        assert_eq!(app.tick_input().buttons & USE, USE);
        assert_eq!(app.tick_input().buttons & USE, 0);

        app.ride_button("MouseRight", true);
        assert_eq!(app.tick_input().buttons & USE, USE);
        app.settings.controller_active = false;
        assert_eq!(app.tick_input().buttons & USE, USE);
        app.ride_button("MouseRight", false);
        assert_eq!(app.tick_input().buttons & USE, 0);

        let pad_use = app
            .settings
            .controller_bindings
            .action(gilrs::Button::West, false)
            .unwrap();
        assert_eq!(pad_use, 6);
        app.pad_controls.set(pad_use, true);
        app.pad_controls.set(pad_use, false);
        assert_eq!(app.tick_input().buttons & USE, USE);
        assert_eq!(app.tick_input().buttons & USE, 0);

        let mut foot = mounted.clone();
        foot.own.kit.foot_ticks = 1;
        let mut legacy = mounted.clone();
        legacy.version = CRATE_WEAPONS_VERSION - 1;
        let mut classic = mounted.clone();
        classic.twists = Twists::default();
        classic.breakaway = None;
        let mut practice = mounted;
        practice.practice = true;
        app.ride_button("KeyF", false);
        // From v68 right click pecks in the modes without crates too.
        {
            let Some(Link::Local(o)) = &mut app.link else {
                unreachable!();
            };
            o.view.latest = Some(classic);
            app.ride_button("MouseRight", true);
            assert_eq!(app.tick_input().buttons & USE, USE);
            app.ride_button("MouseRight", false);
            assert_eq!(app.tick_input().buttons & USE, 0);
        }
        for frame in [foot, legacy, practice] {
            let Some(Link::Local(o)) = &mut app.link else {
                unreachable!();
            };
            o.view.latest = Some(frame);
            app.ride_button("MouseRight", true);
            app.ride_button("Space", true);
            assert_eq!(app.tick_input().buttons & (USE | JUMP), JUMP);
            app.ride_button("MouseRight", false);
            app.ride_button("Space", false);
            app.ride_button("KeyF", true);
            app.ride_button("KeyF", false);
            assert_eq!(app.tick_input().buttons & (USE | JUMP), USE);
            assert_eq!(app.tick_input().buttons & USE, 0);
        }
        app.link = None;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn pad_reverse_cancels_keyboard_cruise_even_during_the_first_tick() {
        for already_moving in [false, true] {
            let mut app = GameApp::new();
            app.settings = Settings::default();
            app.set_page(Page::Play);
            app.settings.accessibility.cruise = true;
            app.ride_button("KeyW", true);
            app.ride_button("KeyW", false);
            if already_moving {
                assert_eq!(app.tick_input().forward, 127);
                app.pad_drive = glam::vec2(0., -0.49);
                assert_eq!(app.tick_input().forward, 127);
            }
            assert!(app.controls.cruising());
            app.ride_button("Space", true);
            app.ride_button("Space", false);
            app.pad_drive = -glam::Vec2::Y;
            let reverse = app.tick_input();
            assert_eq!(reverse.forward, -127);
            assert!(reverse.analog_movement());
            assert_ne!(reverse.buttons & JUMP, 0);
            assert!(!app.controls.cruising());
            app.pad_drive = glam::Vec2::ZERO;
            let neutral = app.tick_input();
            assert_eq!((neutral.forward, neutral.buttons & JUMP), (0, 0));
        }
    }

    #[test]
    fn a_gamepad_tap_survives_until_the_tick_and_focus_loss_clears_the_pad() {
        let mut app = GameApp::new();
        app.set_page(Page::Play);
        app.pad_drive = glam::vec2(0.4, 0.7);
        app.pad_controls.set(4, true);
        app.pad_controls.set(4, false);
        app.controls.set(controls::PRIMARY_FIRE, true);
        let combined = app.tick_input();
        assert_eq!((combined.side, combined.forward), (51, 89));
        assert!(combined.analog_movement());
        assert_eq!(combined.buttons & (JUMP | FIRE), JUMP | FIRE);
        assert_eq!(app.tick_input().buttons & JUMP, 0);

        app.controls.set(0, true);
        let keyboard = app.tick_input();
        assert_eq!((keyboard.side, keyboard.forward), (0, 127));
        assert!(!keyboard.analog_movement());
        app.pad_controls.set(6, true);
        app.change_focus(false, Instant::now());
        assert_eq!(app.pad_drive, glam::Vec2::ZERO);
        assert!(!app.pad_controls.held(6));
        assert_eq!(app.tick_input().buttons, 0);
    }

    #[test]
    fn solo_grid_freezes_the_match_and_drops_taps_before_green() -> Result<()> {
        let directory = std::env::temp_dir().join(format!(
            "peck-grid-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos(),
        ));
        let mut runner = Runner::new(
            &directory,
            Rules {
                bots: 1,
                ..Default::default()
            },
            42,
        )?;
        runner.events.push(Action::Join(1));
        let mut app = GameApp::new();
        app.link = Some(Link::Local(Box::new(Offline {
            runner,
            view: ClientView::default(),
            locals: Vec::new(),
            mail: Vec::new(),
        })));
        app.mode = Choice::Bots;
        app.grid_ticks = GRID_TICKS;
        app.set_page(Page::Play);
        app.controls.set(0, true);
        app.controls.set(controls::PRIMARY_FIRE, true);
        app.controls.set(controls::PRIMARY_FIRE, false);
        app.advance(0.25)?;
        assert_eq!(app.grid_ticks, GRID_TICKS - 15);

        app.set_page(Page::Pause);
        app.advance(0.25)?;
        assert_eq!(app.grid_ticks, GRID_TICKS - 15);
        assert_eq!(
            app.link.as_mut().unwrap().recorder().unwrap().game.tick_no,
            0
        );

        app.set_page(Page::Play);
        app.controls.set(0, true);
        for _ in 0..11 {
            app.advance(0.25)?;
        }
        assert_eq!(app.grid_ticks, 0);
        assert_eq!(
            app.link.as_mut().unwrap().recorder().unwrap().game.tick_no,
            0
        );
        let launch = app.tick_input();
        assert_eq!(launch.forward, 127);
        assert_eq!(launch.buttons & FIRE, 0);
        app.link = None;
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    #[test]
    fn focus_loss_neutralizes_input_and_only_opens_pause_after_the_grace_period() {
        let mut app = GameApp::new();
        app.set_page(Page::Play);
        app.yaw = 0.45;
        app.controls.set(0, true);
        app.controls.set(controls::PRIMARY_FIRE, true);
        app.controls.set(12, true);
        let riding = app.tick_input();
        assert_eq!(riding.forward, 127);
        assert_eq!(riding.buttons & FIRE, FIRE);
        assert_eq!(riding.slot, 1);

        let now = Instant::now();
        app.change_focus(false, now);
        assert!(app.page == Page::Play);
        assert!(!app.riding_input());
        let inactive = app.tick_input();
        assert_eq!(inactive.yaw, riding.yaw);
        assert_eq!(
            (
                inactive.forward,
                inactive.side,
                inactive.buttons,
                inactive.slot
            ),
            (0, 0, 0, 0)
        );

        app.change_focus(true, now + Duration::from_millis(90));
        assert!(app.riding_input());
        assert_eq!(app.tick_input().forward, 0);

        app.change_focus(false, now + Duration::from_millis(100));
        app.change_focus(false, now + Duration::from_millis(250));
        app.change_focus(true, now + Duration::from_millis(300));
        assert!(app.page == Page::Pause);
        assert!(app.focus_pause);

        app.set_page(Page::Play);
        assert!(!app.focus_pause);
        assert!(app.riding_input());
    }
}

#[cfg(test)]
mod respawn_view_tests {
    use super::*;

    #[test]
    fn find_the_owners_mount_without_turning_into_the_gorge_wall() {
        let mut frame = Game::new(
            Rules {
                map: ArenaId::RedGorge,
                bots: 1,
                ..Default::default()
            },
            7,
        )
        .snapshot(1001)
        .unwrap();
        frame.own.pos = Vec3::new(-14., 0., -18.);
        frame.own.spawn_yaw = 0;
        frame.own.kit.foot_ticks = 1;
        let bird = ObjectView {
            id: 9,
            kind: ObjectKind::ReturningBird,
            xyz: pack(frame.own.pos - Vec3::X * 5.),
            velocity: [0; 3],
            yaw: 0,
            life_left: 0,
            livery: 0,
        };
        frame.arena.objects.push(bird);
        frame.arena.own_bird = 10;
        assert_eq!(respawn_yaw(&frame), 0.);
        frame.arena.own_bird = bird.id;
        assert!((respawn_yaw(&frame) + std::f32::consts::FRAC_PI_2).abs() < 0.001);
        // The wall just east of the rider hides the same bird.
        frame.arena.objects.last_mut().unwrap().xyz = pack(frame.own.pos + Vec3::X * 5.);
        let yaw = respawn_yaw(&frame);
        let view = Vec3::new(yaw.sin(), 0., yaw.cos());
        assert!(
            frame
                .arena
                .map
                .trace(frame.own.eye(), view * 3., 0., 0.)
                .is_none()
        );
        frame.arena.objects.last_mut().unwrap().xyz = pack(frame.own.pos);
        assert_eq!(respawn_yaw(&frame), 0.);
    }
}

#[cfg(test)]
mod replay_card_tests {
    use super::*;
    use peck_session::{Action, Runner};

    /// Round 16: a room hosted with two bots and no guest yet looks like a
    /// solo match from its first tick; its card, written as it starts,
    /// says it is a LAN match, and the library labels it so.
    #[test]
    fn a_lan_host_with_two_bots_is_labelled_a_lan_match() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-lan-card-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rules = Rules {
            bots: 2,
            ..Default::default()
        };
        let host = DesktopHost::open(&dir, rules, 42, false)?;
        let hosted = host.recording_path.clone();
        let link = Link::Lan {
            host: Some(Box::new(host)),
            client: None,
        };
        let (path, card) = link.start_card().expect("a hosted room records");
        drop(link);
        assert_eq!(path, hosted);
        assert_eq!(card.kind, Some(viewer::ReplayKind::Lan));
        // The same match as the library meets it: the host alone with bots.
        let mut runner = Runner::new(&dir, rules, 42)?;
        runner.events.push(Action::Join(1));
        for _ in 0..30 {
            runner.step()?;
        }
        runner.flush()?;
        let recording = runner.path.clone();
        drop(runner);
        let read = |recording: &std::path::Path| {
            let mut kind = None;
            viewer::scan_saved_replays(&dir.join("records"), |item| {
                if let viewer::ScanItem::Replay(entry) = item
                    && entry.path == recording
                {
                    kind = Some((entry.kind, entry.summary()));
                }
                true
            });
            kind.expect("listed")
        };
        let mut track = peck_session::Playback::open(&recording)?;
        track.advance()?;
        assert_eq!(viewer::kind_at_start(&track.game), viewer::ReplayKind::Solo);
        replay_files::write_meta(&recording, &card)?;
        let (kind, summary) = read(&recording);
        assert_eq!(kind, viewer::ReplayKind::Lan);
        assert!(summary.starts_with("LAN match"), "{summary}");
        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }

    /// A solo skirmish's card says solo, with its rules' name.
    #[test]
    fn a_skirmish_card_says_solo_and_names_the_rules() {
        let game = peck_session::Game::new(
            Rules {
                bots: 3,
                twists: peck_session::Twists::STANDARD,
                ..Default::default()
            },
            3,
        );
        let card = local_card(&game);
        assert_eq!(card.kind, Some(viewer::ReplayKind::Solo));
        assert_eq!(card.mode.as_deref(), Some("Speed kills"));
    }
}
