use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, TextureId, Ui, pos2, vec2};
use peck_session::{
    AimTarget, CRATE_WEAPONS_VERSION, GATES, INVENTORY_VERSION as LOADOUT_VERSION, Item,
    KillRecord, MATCH_TICKS, MedalAward, ScoreEntry, Snapshot, Team, Weapon, team_totals,
};
pub const PAPER: Color32 = Color32::from_rgb(250, 240, 213);
pub const INK: Color32 = Color32::from_rgb(23, 34, 39);
const ORANGE: Color32 = Color32::from_rgb(255, 150, 83);
const MINT: Color32 = Color32::from_rgb(110, 237, 206);
/// Team Frag's second side. Copper riders are also drawn as chevrons and Mint
/// riders as diamonds, so the sides never differ by colour alone.
const COPPER: Color32 = Color32::from_rgb(232, 133, 74);
const LOW_HEALTH: i16 = 30;
mod bird_compass;
mod breakaway_hud;
mod cake_hud;
mod gallery_hud;
mod guide;
use guide::field_guide;
mod guest_sheet;
mod hit_marks;
#[cfg(test)]
pub(crate) mod hud_audit;
mod hurt;
#[cfg(test)]
mod menu_audit;
mod notify;
#[cfg(test)]
mod one_highlight_tests;
mod options;
pub mod pad_keyboard;
pub(crate) mod play_hud;
mod progress;
mod replay_hud;
mod run_hud;
mod split_hud;
mod stick_meter;
pub use guest_sheet::{GuestSheet, paint_guest_sheets};
pub use notify::{AUDIO_SECONDS, SystemNotices};
pub use split_hud::{
    COUCH_CHIP_SIZE, COUCH_NOTE_SIZE, FULL_PART, GuestHud, couch_chip_line, couch_note_fade,
    couch_note_line, paint_couch_note, paint_guests, paint_in, paint_split_hint, sheet_parts,
    split_parts,
};
mod service;
mod stats;
pub mod training;
mod widgets;
use options::advanced_options;
use play_hud::play_hud;
use replay_hud::replay_hud;
mod race;
use race::race_program;
mod arena;
use arena::arena_menu;
mod replay_library;
use replay_library::replay_library;
mod cup;
use cup::cup_card;
pub mod courses;
use courses::courses_menu;
pub mod daily_board;
mod garage;
use garage::garage_menu;
pub mod account;
pub use account::{AccountView, ContactRow, InviteRow};
pub mod friends;
pub use friends::{
    FriendRow, KeepRow, MetRow, PlayedRow, PlayedStatus, RoomJoin, RoomRow, SocialView,
};
pub mod relays;
pub use relays::RelaysView;
mod public_rooms;
pub mod reconnect;
pub use public_rooms::{PublicRow, PublicView};
mod roster;
pub use roster::{LinkQuality, LossWindow, SeatPings};
mod rematch;
pub use rematch::RematchDials;
#[cfg(test)]
pub use rematch::step_arena as rematch_step_arena;
const PICKUP_MARKER_HEIGHT: f32 = 1.65;
/// How long a leave or restart button waits for its second press.
const CONFIRM_SECONDS: f64 = 3.;
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Lap,
    TargetResults,
    TrainingDone,
    Cup,
    FieldGuide,
    Courses,
    SkirmishSelect,
    HostSelect,
    Intro,
    Replay,
    ReplayLibrary,
    Garage,
    Advanced,
    Accessibility,
    Controls,
    Home,
    Play,
    Pause,
    Settings,
    Join,
    Waiting,
    Results,
    /// Sign in with My Signet, or who is signed in.
    Account,
    /// The contacts My Signet shares with this game.
    Contacts,
    /// The player's Nostr relays.
    Relays,
    /// Friends: the played-with book and friend links.
    Friends,
    /// A friend link opened here: send your details?
    FriendLink,
    /// Played with: riders shared a match with, each with Add friend.
    PlayedWith,
    /// My Keeps: Keeps this player can rejoin.
    Keeps,
    /// The passes this player's own Keep gives out.
    Passes,
    /// The service record: the rider's career and medal case.
    ServiceRecord,
}
#[derive(Copy, Clone, PartialEq)]
pub enum Choice {
    Opening,
    SkipFinale,
    CancelSceneLoad,
    CupCard,
    RetryHeat,
    FieldGuide,
    LeaveFieldGuide,
    /// Open the service record, and go back from it.
    ServiceRecord,
    LeaveServiceRecord,
    Heat,
    Fullscreen,
    SelectSkirmish,
    SelectHost,
    Replay,
    /// Results: open the match's replay 3 s before the local rider's last
    /// death, at this tick.
    ReplayDeath(u32),
    ReplayLibrary,
    WatchRecording(usize),
    /// Keep (star) a saved replay, or stop keeping it.
    KeepRecording(usize),
    /// Delete a saved replay (confirmed on the row).
    DeleteRecording(usize),
    /// Remove the recordings that don't open (confirmed).
    RemoveUnreadable,
    /// Replays' Clips and photos tab.
    Media(crate::saved_media::Act),
    OpenRecording,
    ReplayToggle,
    ReplayNext,
    ReplayRewind,
    ReplayFrame(bool),
    ReplaySeek(u32),
    ReplayFight(u32),
    ReplayScrub {
        tick: u32,
        held: bool,
    },
    ReplaySpeed,
    ReplayCamera,
    /// Fold the replay controls into a strip, or open them again.
    ReplayPanel,
    /// Killer's view in the replay viewer, on or off.
    ReplayKillerView,
    /// Enter or leave photo mode in the replay viewer.
    ReplayPhoto,
    /// Save the current photo-mode view as a picture.
    ReplayPhotoSave,
    /// Save a clip around the current replay frame.
    ReplayClip,
    RideCamera,
    CourseLevel,
    CourseTwist,
    CoursePair,
    DailyGorge,
    /// The Courses page.
    Courses,
    /// Choose a course on the Courses page; choosing it again rides it.
    PickCourse(u8),
    SetCourseLevel(u8),
    SetCourseTwist(u8),
    /// Ride the course chosen on the Courses page.
    RideCourse,
    /// Turn the daily gorge's friends board on or off.
    DailyBoard(bool),
    /// Ride today's daily gorge against the ghost in that row of the board.
    RideDailyAgainst(u8),
    ReconnectAudio,
    /// The crash notice: show the folder with the crash report.
    OpenCrashFolder,
    /// The crash notice has been read.
    DismissCrash,
    Garage,
    Advanced,
    Accessibility,
    Controls,
    Bind(usize),
    /// Listen for a gamepad button for this action (the Controls page).
    PadBind(usize),
    CancelPadBinding,
    BindMouse(usize, &'static str),
    ClearBinding(usize),
    CancelBinding,
    RestoreKeyboardDefaults,
    SwapBindings,
    CancelBindingSwap,
    Practice,
    BasicTraining,
    TrainingBegin,
    TrainingSkip,
    TrainingContinue,
    SkipTrainingStep,
    LeaveTraining,
    RetryCourse,
    TargetPractice,
    LeaveTargetPractice,
    /// The Gallop Gallery assault course.
    Gallery,
    /// The Gorge Run.
    GorgeRun,
    Narrows,
    /// The standard match from Home: speed kills against bots, whatever
    /// the house rules say.
    Ride,
    Bots,
    Host,
    StartGrid,
    Browse,
    QuickJoin,
    Room(std::net::SocketAddr),
    /// Back into the room whose link dropped, as the same rider.
    Rejoin,
    /// Stop dialling the room again (the reconnect card's Leave).
    StopReconnecting,
    /// Hosting: remove this rider from the room.
    RemoveRider(u64),
    /// Hosting: remove this rider and turn them away for the room's life.
    BlockRider(u64),
    Address,
    Settings,
    Back,
    Resume,
    Quit,
    /// The Account page (My Signet sign-in).
    Account,
    /// The Contacts page.
    Contacts,
    SignIn,
    SignInOtherWay,
    /// Sign in with the bunker:// link pasted on the My Signet page.
    SignInBunker,
    OpenSignInLink,
    CancelSignIn,
    SignOut,
    PairContacts,
    OpenPairLink,
    ConfirmPairing,
    CancelPairing,
    RefreshContacts,
    ForgetContacts,
    /// Open or close the lobby's contact picker.
    InvitePicker,
    /// Invite the contact at this place in the list into the hosted room.
    InviteContact(usize),
    /// Join the room of the invite at this place in the list.
    JoinInvite(usize),
    /// The "added you" news has been read.
    SeenAddedYou,
    /// The Relays page.
    Relays,
    /// Show the game or the sign-in list there.
    RelayTab(crate::relays::Which),
    /// Add what's typed in the relay field.
    RelayAdd,
    RelayRemove(usize),
    /// Move a relay up (`true`) or down the list.
    RelayMove(usize, bool),
    RelayRestore,
    RelayCheck,
    /// Send each relay a throwaway event of every kind the game uses.
    RelayTest,
    DismissInvite(usize),
    /// The Friends page.
    Friends,
    /// Make a friend link to copy.
    ShareFriendLink,
    /// Open the friend link in the paste field.
    OpenFriendLink,
    /// Send your details to the friend link's owner.
    SendFriendHello,
    AcceptHello(usize),
    DeclineHello(usize),
    /// Add the rider at this place on the "Riders you met" card.
    AddFriend(usize),
    /// Invite the friend at this place into the hosted internet room.
    InviteFriend(usize),
    /// Give the friend at this place a personal pass, and copy it.
    PassForFriend(usize),
    RemoveFriend(usize),
    /// The Played with page.
    PlayedWith,
    /// Add the rider at this place on Played with as a friend.
    AddPlayed(usize),
    /// Take the rider at this place off Played with.
    ForgetPlayed(usize),
    ClearPlayed,
    /// My Keeps.
    Keeps,
    JoinKeep(usize),
    ForgetKeep(usize),
    /// The passes page.
    Passes,
    NewGuestPass,
    RevokePass(usize),
    ClearPasses,
    /// Passes page: hand riders a pass back after a match, or not.
    GiveReturnPasses(bool),
    /// In the lobby: make a guest pass and copy its link.
    LobbyGuestPass,
    /// Public rooms: join the listed room at this place on Join a match.
    PublicRoom(usize),
    /// Join the fullest listed room.
    QuickPlay,
    /// Quick play found none: set up an internet room to list.
    HostPublic,
    /// In an internet room's lobby: list the room publicly, or stop.
    ListPublicly(bool),
    /// Home's update chip: open the release page.
    DownloadUpdate,
    Home,
    /// Results: start the next match at once (in a hosted room, with every
    /// rider in it), with the Rematch dials' bots and arena.
    Rematch,
    /// A host's Results: bring every rider back to the room's lobby.
    RoomLobby,
}
impl Choice {
    /// A practice course: the Gallop Gallery or the Gorge Run.
    pub fn is_course(self) -> bool {
        matches!(self, Self::Gallery | Self::GorgeRun | Self::Narrows)
    }
}
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Inspection {
    #[default]
    Full,
    Rider,
    Bird,
}
#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub enum RideCamera {
    #[default]
    Saddle,
    Chase,
    Wide,
}
impl RideCamera {
    pub fn next(self) -> Self {
        match self {
            Self::Saddle => Self::Chase,
            Self::Chase => Self::Wide,
            Self::Wide => Self::Saddle,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Saddle => "Saddle",
            Self::Chase => "Close chase",
            Self::Wide => "Wide chase",
        }
    }
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct VisualDetail {
    pub materials: bool,
    pub lighting: bool,
    pub atmosphere: bool,
    pub crowd: bool,
    pub riders: bool,
    pub disable_glow: bool,
}

/// Only the fields a preset owns. Controller, accessibility and profile data
/// stay live while an alternate quality is used for couch rendering.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    levels: [u8; 4],
    scale: f32,
    dynamic: bool,
    antialias: bool,
    visuals: VisualDetail,
}

impl Quality {
    pub fn read(s: &Settings) -> Self {
        Self {
            levels: [s.texture, s.shadows, s.effects, s.detail],
            scale: s.scale,
            dynamic: s.dynamic,
            antialias: s.antialias,
            visuals: s.visuals,
        }
    }

    pub fn restore(self, s: &mut Settings) {
        [s.texture, s.shadows, s.effects, s.detail] = self.levels;
        s.scale = self.scale;
        s.dynamic = self.dynamic;
        s.antialias = self.antialias;
        s.visuals = self.visuals;
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum GraphicsPreset {
    UltraLow,
    Low,
    Medium,
    High,
    Ultra,
}

impl GraphicsPreset {
    const ALL: [Self; 5] = [
        Self::UltraLow,
        Self::Low,
        Self::Medium,
        Self::High,
        Self::Ultra,
    ];

    pub fn recommended(device: wgpu::DeviceType) -> Self {
        match device {
            wgpu::DeviceType::DiscreteGpu => Self::High,
            wgpu::DeviceType::IntegratedGpu => Self::Medium,
            wgpu::DeviceType::Cpu => Self::UltraLow,
            _ => Self::Low,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::UltraLow => "Ultra low",
            Self::Low => "Low",
            Self::Medium => "Medium",
            Self::High => "High",
            Self::Ultra => "Ultra",
        }
    }

    fn detail_and_scale(self, output: u8) -> (u8, f32) {
        match self {
            Self::UltraLow => (0, 0.52),
            Self::Low => (0, 0.8),
            Self::Medium if output == 2 => (1, 0.75),
            Self::Medium => (1, 0.9),
            Self::High | Self::Ultra => (2, 1.),
        }
    }

    fn visuals(self) -> VisualDetail {
        let ultra = self == Self::Ultra;
        VisualDetail {
            materials: ultra,
            lighting: ultra,
            atmosphere: ultra,
            riders: ultra,
            crowd: ultra,
            disable_glow: false,
        }
    }

    pub fn apply(self, settings: &mut Settings) {
        settings.visuals = self.visuals();
        let (level, scale) = self.detail_and_scale(settings.output);
        settings.texture = level;
        settings.shadows = level;
        settings.effects = level;
        settings.detail = level;
        settings.antialias = level > 0;
        settings.scale = scale;
        if self == Self::UltraLow {
            settings.dynamic = false;
        }
    }

    /// The preset the settings match, or "Custom".
    pub fn name_of(settings: &Settings) -> &'static str {
        Self::ALL
            .into_iter()
            .find(|preset| preset.matches(settings))
            .map_or("Custom", Self::label)
    }

    fn matches(self, settings: &Settings) -> bool {
        let (level, scale) = self.detail_and_scale(settings.output);
        (settings.scale - scale).abs() < 0.001
            && [
                settings.texture,
                settings.shadows,
                settings.effects,
                settings.detail,
            ] == [level; 4]
            && settings.antialias == (level > 0)
            && settings.visuals == self.visuals()
            && (self != Self::UltraLow || !settings.dynamic)
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum ReticleStyle {
    #[default]
    Standard,
    Bold,
    Dot,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Accessibility {
    reticle: ReticleStyle,
    pub reduce_motion: bool,
    pub reduce_flashes: bool,
    pub directional_captions: bool,
    pub large_hud: bool,
    /// No numbers over the riders you hit.
    pub hide_damage_numbers: bool,
    /// The map leaves out rivals far away or out of sight.
    pub hide_far_riders: bool,
    /// No arrows round the sight to the birds while on foot.
    pub hide_bird_compass: bool,
    /// No name beside the speed for the ground underfoot (mud, ice...).
    pub hide_ground_name: bool,
    /// A bit per entry in [`KEYS`] for the actions set to toggle, not hold
    /// (only [`crate::controls::TOGGLEABLE`] count).
    pub toggles: u32,
    /// Cruise: a tap of Run forward keeps running until Run backward.
    pub cruise: bool,
    /// The menu pages' text size (the riding HUD has Larger match HUD).
    pub text_size: TextSize,
    /// The riding camera rolls a little as the bird leans into turns.
    pub camera_lean: bool,
}

impl Default for Accessibility {
    fn default() -> Self {
        Self {
            reticle: ReticleStyle::default(),
            reduce_motion: false,
            reduce_flashes: false,
            directional_captions: false,
            large_hud: false,
            hide_damage_numbers: false,
            hide_far_riders: false,
            hide_bird_compass: false,
            hide_ground_name: false,
            toggles: 0,
            cruise: false,
            text_size: TextSize::default(),
            camera_lean: true,
        }
    }
}

impl Accessibility {
    /// The hold-or-toggle choices the ride controls apply.
    pub fn latches(&self) -> crate::controls::Latches {
        let toggleable = crate::controls::TOGGLEABLE
            .iter()
            .fold(0, |mask, &index| mask | (1 << index));
        crate::controls::Latches {
            toggles: self.toggles & toggleable,
            cruise: self.cruise,
        }
    }
    fn toggles(&self, index: usize) -> bool {
        self.toggles & (1 << index) != 0
    }
    /// The text factor of the riding HUD's reading cards (the death recap,
    /// the notice and challenge chips): Larger match HUD sets them at the
    /// menu text size, and never below Large; otherwise they stand still.
    pub fn reading_factor(&self) -> f32 {
        if self.large_hud {
            self.text_size.factor().max(TextSize::Large.factor())
        } else {
            1.
        }
    }
}

/// The menu text size steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum TextSize {
    #[default]
    Standard,
    Large,
    Largest,
    /// Half as large again, for low vision.
    Huge,
}

impl TextSize {
    pub const ALL: [TextSize; 4] = [
        TextSize::Standard,
        TextSize::Large,
        TextSize::Largest,
        TextSize::Huge,
    ];
    pub fn factor(self) -> f32 {
        match self {
            TextSize::Standard => 1.,
            TextSize::Large => 1.12,
            TextSize::Largest => 1.25,
            TextSize::Huge => 1.5,
        }
    }
}

fn camera_notice(
    selected: RideCamera,
    first_person: bool,
    selection_left: f32,
) -> Option<(&'static str, f32)> {
    if first_person {
        match selected {
            RideCamera::Chase => return Some(("Close chase · First person near cover", 1.)),
            RideCamera::Wide => return Some(("Wide chase · First person near cover", 1.)),
            RideCamera::Saddle => {}
        }
    }
    (selection_left > 0.).then(|| (selected.label(), (selection_left / 0.25).min(1.)))
}

/// A newcomer's Ride field: three Rookie bots.
#[cfg(test)]
pub const NEWCOMER_FIELD: (u8, u8) = RIDE_FIELDS[0];
/// The Ride ramp, bottom to top, as (bots, difficulty): see
/// [`peck_session::RIDE_RAMP`], which `PROBE=ramp` checks. A win or a
/// top-two finish steps up a rung; two last places in a row step down.
pub const RIDE_FIELDS: [(u8, u8); peck_session::RIDE_RAMP.len()] = peck_session::RIDE_RAMP;

/// How a Ride moved the ramp, for the results card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RampMove {
    Up,
    Stay,
    Down,
}
/// Matches after which a rider who skipped training meets their own field.
pub const NEWCOMER_MATCHES: u32 = 3;

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cup: crate::cup::Cup,
    pub ladder: crate::cup::Ladder,
    pub matches: u32,
    pub wins: u32,
    pub frags: u32,
    pub best_lap: u32,
    pub best_range_ticks: u32,
    /// Finished Gallop Gallery runs, newest last.
    pub gallery_runs: Vec<crate::gallery_runs::Run>,
    /// Rider XP, titles and the week's challenges.
    pub progress: crate::progression::Progress,
    /// The service record: matches by arena and mode, weapons, medals,
    /// bests, nemeses and course bests.
    pub career: crate::career::Career,
    pub best_lap_recording: Option<String>,
    pub show_practice_pace: bool,
    pub ride_camera: RideCamera,
    pub best_splits: Option<[u32; 7]>,
    pub fullscreen: bool,
    /// The monitor the game opens on (by name), when more than one is
    /// connected and one was chosen in Graphics. `None`: where it opens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub monitor: Option<String>,
    pub seen_opening: bool,
    #[serde(default)]
    pub hardware_preset: bool,
    pub outlines: bool,
    pub antialias: bool,
    pub brightness: f32,
    pub shake: f32,
    pub accessibility: Accessibility,
    /// The mouse's vertical aim, inverted.
    pub invert_y: bool,
    /// Player 1's look stick's vertical aim, inverted: apart from the mouse's.
    pub pad_invert_y: bool,
    pub output: u8,
    pub map: peck_session::ArenaId,
    pub livery: u64,
    pub saved_looks: [Option<u64>; 3],
    #[serde(skip)]
    pub inspection_angle: f32,
    #[serde(skip)]
    pub inspection: Inspection,
    #[serde(skip)]
    pub stride_preview: u8,
    /// The garage's try-on: a locked reward shown on the turntable (or, for
    /// a plate, on the try-on card), never saved and never sent. Cleared on
    /// leaving the Rewards tab or the garage.
    #[serde(skip)]
    pub try_on: Option<crate::level_rewards::TryOn>,
    pub visuals: VisualDetail,
    pub split_preset: Option<GraphicsPreset>,
    pub texture: u8,
    pub shadows: u8,
    pub detail: u8,
    pub effects: u8,
    pub scale: f32,
    pub dynamic: bool,
    pub minimum: f32,
    pub target: u16,
    /// The frame limit. 0 until the display is known: a fresh profile then
    /// matches the monitor's refresh rate (see [`Settings::match_display`]).
    /// Left out of the saved profile while unset, so older builds read 60.
    #[serde(default, skip_serializing_if = "frame_cap_unset")]
    pub cap: u16,
    pub speed_fov: bool,
    /// Laser burns on walls and obstacles. Off saves the drawing.
    pub burn_marks: bool,
    pub master_volume: f32,
    pub music: f32,
    pub ambience: f32,
    pub voice: f32,
    pub bindings: crate::controls::Bindings,
    pub difficulty: u8,
    pub volume: f32,
    pub sensitivity: f32,
    /// Vertical multiplier on mouse sensitivity, from 0.25 to 2.
    pub mouse_vertical_scale: f32,
    pub controller_sensitivity: f32,
    pub controller_bindings: crate::gamepad::Bindings,
    pub controller_sticks: crate::gamepad::Sticks,
    /// Couch players 2 to 4's own controller settings, by slot. A profile
    /// from before them starts each as a copy of player 1's (see
    /// [`Settings::migrate`]).
    pub guest_controls: [crate::controls::PadControls; 3],
    /// 0 in a profile from before `pad_invert_y` and `guest_controls`.
    #[serde(default)]
    pub controls_version: u8,
    #[serde(skip)]
    pub controller_active: bool,
    pub fov: f32,
    pub bots: u8,
    /// Arena skirmish rules: free-for-all, Team Frag or King of the Cake.
    /// The Cup stays free-for-all.
    pub skirmish_mode: peck_session::Mode,
    /// Bots that fill a hosted LAN room, beside the people who join.
    pub lan_bots: u8,
    /// Gamepad aim: slowdown and follow on a visible rival. The full-tilt
    /// turn boost applies either way. Mouse aim is never assisted.
    pub aim_assist: bool,
    /// A hosted LAN room's rules: free-for-all or Team Frag. King of the
    /// Cake is local only, because the cake isn't sent to guests.
    pub lan_mode: peck_session::Mode,
    /// A hosted room is also an internet room, joined by its code.
    pub lan_online: bool,
    /// Where a hosted room goes after each match: the same arena, the next,
    /// or a random other one.
    pub room_rotation: crate::rotation::Rotation,
    /// After a match in a hosted room, each rider with no way back gets a
    /// pass to this Keep (a return pass).
    pub give_return_passes: bool,
    /// Whether Basic training has been offered and finished.
    pub training: crate::basic_training::Record,
    /// The rules for skirmishes and hosted rooms: the standard "speed kills"
    /// ([`peck_session::Twists::STANDARD`]) unless house rules are on.
    pub twists: peck_session::Twists,
    /// The rules version this profile's match setup was last brought up to.
    /// Profiles from before the standard mode (v57) read 0 and are moved
    /// onto it once; see [`Settings::migrate`].
    #[serde(default)]
    pub rules_version: u8,
    /// The practice courses' level and twist.
    pub course_setup: peck_session::gallery::Setup,
    /// The best medal on each course at each level, by "course/level".
    pub course_medals: std::collections::BTreeMap<String, peck_session::gallery::Medal>,
    /// The course last chosen on the Courses page.
    pub course_pick: u8,
    /// Where this rider is on the Ride ramp ([`RIDE_FIELDS`]). `None` until
    /// the first Ride ends: then a newcomer starts at the bottom and anyone
    /// with matches behind them at the top.
    #[serde(default)]
    pub ride_step: Option<u8>,
    /// Last places in a row on the current rung; two step the ramp down.
    #[serde(default)]
    pub ride_lasts: u8,
    /// While riding, a room invite or friend request shows a chip at the
    /// top of the screen and chimes. Off: they wait for Pause and the menus.
    pub alerts_in_play: bool,
    /// The replay viewer shows a thin strip in place of its full panel.
    pub replay_slim: bool,
    /// The name a player who isn't signed in rides under, on this machine:
    /// their name tag and the standings. Empty: the character's name.
    pub rider_name: String,
    /// Ask for the newest release once a session (Game options ›
    /// Gameplay). Off unless the player turns it on: see `crate::update`.
    pub check_updates: bool,
    /// The highest build this game has seen named, by a public listing or
    /// the update check, as `0.9.60`. Empty: none yet.
    pub newest_seen: String,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            cup: Default::default(),
            ladder: Default::default(),
            matches: 0,
            wins: 0,
            frags: 0,
            best_lap: 0,
            best_range_ticks: 0,
            gallery_runs: Vec::new(),
            progress: Default::default(),
            career: Default::default(),
            best_lap_recording: None,
            show_practice_pace: true,
            ride_camera: RideCamera::default(),
            best_splits: None,
            fullscreen: false,
            monitor: None,
            seen_opening: false,
            hardware_preset: true,
            outlines: true,
            antialias: false,
            brightness: 1.,
            shake: 0.25,
            accessibility: Accessibility::default(),
            invert_y: false,
            pad_invert_y: false,
            output: 0,
            map: peck_session::ArenaId::ALL[0],
            livery: 0,
            inspection_angle: 0.,
            inspection: Inspection::Full,
            saved_looks: [None; 3],
            stride_preview: 0,
            try_on: None,
            visuals: VisualDetail::default(),
            split_preset: None,
            texture: 0,
            shadows: 0,
            detail: 0,
            effects: 0,
            scale: 1.,
            dynamic: false,
            minimum: 0.6,
            target: 60,
            cap: 0,
            speed_fov: true,
            burn_marks: true,
            master_volume: 1.,
            music: 0.32,
            ambience: 0.45,
            voice: 0.5,
            bindings: Default::default(),
            difficulty: 1,
            volume: 0.55,
            sensitivity: 1.,
            mouse_vertical_scale: 1.,
            controller_sensitivity: 1.,
            controller_bindings: Default::default(),
            controller_sticks: Default::default(),
            guest_controls: Default::default(),
            controls_version: CONTROLS_VERSION,
            controller_active: false,
            fov: 78.,
            bots: 7,
            skirmish_mode: peck_session::Mode::FreeForAll,
            lan_bots: 0,
            aim_assist: true,
            lan_mode: peck_session::Mode::FreeForAll,
            lan_online: false,
            room_rotation: Default::default(),
            give_return_passes: true,
            training: Default::default(),
            twists: peck_session::Twists::STANDARD,
            rules_version: peck_session::ROUND_11_VERSION,
            course_setup: Default::default(),
            course_medals: Default::default(),
            course_pick: 0,
            ride_step: None,
            ride_lasts: 0,
            alerts_in_play: true,
            replay_slim: false,
            rider_name: String::new(),
            check_updates: false,
            newest_seen: String::new(),
        }
    }
}
/// The profile's controller settings layout: 1 split the pad's invert from
/// the mouse's and gave each couch guest their own controls. Version 2
/// gives each guest their own copy of the previously shared stick settings.
const CONTROLS_VERSION: u8 = 2;
fn frame_cap_unset(cap: &u16) -> bool {
    *cap == 0
}
/// The frame limit that matches a display refreshing at `refresh_millihertz`:
/// its rate in whole hertz within the slider's 30–240, or 60 when unknown.
pub fn display_cap(refresh_millihertz: Option<u32>) -> u16 {
    refresh_millihertz
        .filter(|&v| v > 0)
        .map_or(60, |v| (v.saturating_add(500) / 1000).clamp(30, 240) as u16)
}
impl Settings {
    /// On a fresh profile, set the frame limit to the display's refresh rate.
    /// A saved limit is kept as it is.
    pub fn match_display(&mut self, refresh_millihertz: Option<u32>) {
        if self.cap == 0 {
            self.cap = display_cap(refresh_millihertz);
        }
    }
    /// Player 1's controller settings, gathered as a guest's are kept.
    pub fn pad_controls(&self) -> crate::controls::PadControls {
        crate::controls::PadControls {
            invert_y: self.pad_invert_y,
            sensitivity: self.controller_sensitivity,
            aim_assist: self.aim_assist,
            sticks: self.controller_sticks,
            toggles: self.accessibility.toggles,
            cruise: self.accessibility.cruise,
            bindings: self.controller_bindings.clone(),
        }
    }
    /// Couch player `slot + 2`'s controller settings.
    pub fn guest_pad(&self, slot: usize) -> &crate::controls::PadControls {
        &self.guest_controls[slot.min(2)]
    }
    /// The local rider name, cleaned, when one is set.
    pub fn local_name(&self) -> Option<String> {
        let name = crate::account::clean(&self.rider_name);
        (!name.is_empty()).then_some(name)
    }
    pub fn effects_volume(&self) -> f32 {
        self.master_volume.clamp(0., 1.) * self.volume.clamp(0., 1.)
    }

    /// The music bed and the match and Results stings.
    pub fn music_volume(&self) -> f32 {
        self.master_volume.clamp(0., 1.) * self.music.clamp(0., 1.)
    }

    pub fn race_calls_volume(&self) -> f32 {
        self.master_volume.clamp(0., 1.) * self.voice.clamp(0., 1.)
    }

    pub fn cups(&self) -> [&crate::cup::Cup; 3] {
        [&self.cup, &self.ladder.later[0], &self.ladder.later[1]]
    }
    pub fn cup_at(&self, id: usize) -> &crate::cup::Cup {
        self.cups()[id.min(2)]
    }
    pub fn cup_mut(&mut self, id: usize) -> &mut crate::cup::Cup {
        match id {
            0 => &mut self.cup,
            n => &mut self.ladder.later[n.min(2) - 1],
        }
    }
    /// The cup shown in the programme. It may be a locked one.
    pub fn pick(&self) -> usize {
        usize::from(self.ladder.pick).min(2)
    }
    pub fn cup_unlocked(&self, id: usize) -> bool {
        crate::cup::unlocked(self.cups(), id)
    }
    /// The cup a heat would be ridden in: the pick if open, else the first.
    pub fn heat_cup(&self) -> usize {
        if self.cup_unlocked(self.pick()) {
            self.pick()
        } else {
            0
        }
    }
    /// The livery on the garage turntable: the rider's own, in a tried-on
    /// colourway's plumage and tack if one is on try.
    pub fn turntable_livery(&self) -> u64 {
        use crate::level_rewards::TryOn;
        let colours = match self.try_on {
            Some(TryOn::Cup(i)) => crate::cup::REWARDS.get(i),
            Some(TryOn::Colourway(i)) => crate::level_rewards::COLOURWAYS.get(i),
            _ => None,
        };
        colours.map_or(self.livery, |c| {
            peck_session::Appearance {
                coat_rgb: Some(c.plumage),
                trim_rgb: Some(c.tack),
                ..peck_session::Appearance::unpack(self.livery)
            }
            .pack()
        })
    }
    /// The light on the garage turntable: a tried-on stage light, else the
    /// one chosen, else paddock daylight.
    pub fn stage_light(&self) -> &'static crate::level_rewards::Light {
        use crate::level_rewards::{DAYLIGHT, LIGHTS, TryOn};
        match self.try_on {
            Some(TryOn::Light(i)) => Some(i),
            _ => self.progress.worn_light(),
        }
        .and_then(|i| LIGHTS.get(i))
        .unwrap_or(&DAYLIGHT)
    }
    /// Put away whatever the garage has on try.
    pub fn end_preview(&mut self) {
        self.try_on = None;
    }
    pub fn rewards_earned(&self) -> u16 {
        crate::cup::earned(self.cups())
    }
    pub fn rewards_unseen(&self) -> u16 {
        self.rewards_earned() & !self.ladder.seen
    }
    /// Bring an older profile up to date. Rewards and unlocks follow from the
    /// best completed total of each cup, so this only repairs what an older
    /// build left unrecorded. It never removes anything.
    pub fn migrate(&mut self) {
        for id in 0..3 {
            self.cup_mut(id).repair();
        }
        if !self.cup_unlocked(self.pick()) {
            self.ladder.pick = 0;
        }
        self.progress.migrate(self.matches, self.wins, self.frags);
        self.career.backfill(
            (self.matches, self.wins, self.frags),
            &self.gallery_runs,
            self.best_range_ticks,
            self.best_lap,
        );
        // Before each couch guest had their own controller settings, all of
        // them used player 1's, and one invert served mouse and pad: each
        // starts from what they had.
        if self.controls_version == 0 {
            self.pad_invert_y = self.invert_y;
            let p1 = self.pad_controls();
            self.guest_controls = std::array::from_fn(|_| p1.clone());
        } else if self.controls_version == 1 {
            for guest in &mut self.guest_controls {
                guest.sticks = self.controller_sticks;
            }
        }
        self.controls_version = self.controls_version.max(CONTROLS_VERSION);
        // An arena no longer offered (the first four, from 0.9.64) gives way
        // to the first that is.
        if !peck_session::ArenaId::ALL.contains(&self.map) {
            self.map = peck_session::ArenaId::ALL[0];
        }
        // A rider who already has matches behind them is not met with the offer.
        if self.matches > 0 {
            self.training.offered = true;
        }
        // From v57 every match starts on the standard rules, speed kills.
        // Older profiles kept whatever experiment was last picked, so they
        // are moved onto the standard once; the house rules stay reachable.
        if self.rules_version < peck_session::SPEED_KILLS_VERSION {
            self.standard_rules();
            self.rules_version = peck_session::SPEED_KILLS_VERSION;
        }
        // From v58 the standard has the joust: a profile on v57's standard
        // stays on the standard. A house rule picked since stays as it is.
        if self.rules_version < peck_session::ROUND_11_VERSION {
            if self.twists == peck_session::Twists::STANDARD_57 {
                self.twists = peck_session::Twists::STANDARD;
            }
            self.rules_version = peck_session::ROUND_11_VERSION;
        }
    }

    /// Put skirmishes and hosted rooms back on the standard rules: speed
    /// kills, every rider for themselves.
    pub fn standard_rules(&mut self) {
        self.twists = peck_session::Twists::STANDARD;
        self.skirmish_mode = peck_session::Mode::FreeForAll;
        self.lan_mode = peck_session::Mode::FreeForAll;
    }

    /// Move a hosted room's arena on by its rotation for the next match;
    /// `true` if it moved.
    pub fn rotate_room(&mut self, seed: u64) -> bool {
        let next = self.room_rotation.next(self.map, seed);
        std::mem::replace(&mut self.map, next) != next
    }

    /// Whether house rules are on for a skirmish (`false`) or a hosted room.
    pub fn house_rules(&self, hosting: bool) -> bool {
        let mode = if hosting {
            self.lan_mode
        } else {
            self.skirmish_mode
        };
        !self.twists.standard() || mode != peck_session::Mode::FreeForAll
    }

    /// Record that Basic training was finished. The first time pays its XP and
    /// returns what the rider had before and after; any later run pays nothing.
    pub fn complete_training(&mut self) -> Option<(u32, u32)> {
        self.training.offered = true;
        if std::mem::replace(&mut self.training.completed, true) {
            return None;
        }
        let before = self.progress.xp;
        self.progress.grant(crate::progression::TRAINING_XP);
        Some((before, self.progress.xp))
    }

    /// The field a Ride from Home meets: the rung of the Ride ramp this
    /// rider has reached ([`RIDE_FIELDS`]). Arena skirmish is where a player
    /// picks a field of their own; it never moves the ramp.
    pub fn ride_field(&self) -> (u8, u8) {
        RIDE_FIELDS[usize::from(self.ride_rung())]
    }

    /// This rider's rung on the Ride ramp ([`RIDE_FIELDS`]). Before a first
    /// Ride has ended: the bottom for a newcomer with fewer than
    /// [`NEWCOMER_MATCHES`] matches, else the top, the default field.
    /// Finishing Basic training doesn't move it: the ramp does.
    pub fn ride_rung(&self) -> u8 {
        let top = (RIDE_FIELDS.len() - 1) as u8;
        self.ride_step
            .unwrap_or(if self.matches < NEWCOMER_MATCHES {
                0
            } else {
                top
            })
            .min(top)
    }

    /// A Ride ended at `place` of `field` (1 is first): a win or a top-two
    /// finish steps the ramp up a rung, a second last place in a row steps
    /// it down. A tie counts as the place above it.
    pub fn record_ride(&mut self, place: u8, field: u8) -> RampMove {
        let top = (RIDE_FIELDS.len() - 1) as u8;
        let rung = self.ride_rung();
        let next = if place <= 2 {
            self.ride_lasts = 0;
            rung.saturating_add(1).min(top)
        } else if field > 2 && place >= field {
            self.ride_lasts += 1;
            if self.ride_lasts >= 2 {
                self.ride_lasts = 0;
                rung.saturating_sub(1)
            } else {
                rung
            }
        } else {
            self.ride_lasts = 0;
            rung
        };
        self.ride_step = Some(next);
        match next.cmp(&rung) {
            std::cmp::Ordering::Greater => RampMove::Up,
            std::cmp::Ordering::Less => RampMove::Down,
            std::cmp::Ordering::Equal => RampMove::Stay,
        }
    }

    /// The Ride field in words, for Home: "3 ROOKIE BOTS", "5 MIXED BOTS"
    /// (Rookie and Club in turn).
    pub fn ride_field_label(&self) -> String {
        let (bots, difficulty) = self.ride_field();
        field_label(bots, difficulty)
    }

    /// The results card's line on the ramp after a Ride: the next field and
    /// why, short enough for the button column ("Next Ride: 5 MIXED BOTS ·
    /// up a step").
    pub fn next_ride_line(&self, moved: RampMove) -> String {
        let next = self.ride_field_label();
        let rung = usize::from(self.ride_rung());
        let why = match moved {
            RampMove::Up => "up a step",
            RampMove::Down => "down a step",
            RampMove::Stay if rung == RIDE_FIELDS.len() - 1 => "top of the ramp",
            RampMove::Stay if rung == 0 && self.ride_lasts > 0 => "lowest rung",
            RampMove::Stay if self.ride_lasts > 0 => "last again steps down",
            RampMove::Stay => "top two steps up",
        };
        format!("Next Ride: {next} · {why}")
    }
}

/// `bots` of `difficulty` in words: "3 ROOKIE BOTS", "5 MIXED BOTS".
pub fn field_label(bots: u8, difficulty: u8) -> String {
    if difficulty == peck_session::MIXED_FIELD || difficulty == peck_session::MIXED_HEAVY {
        format!("{bots} MIXED BOTS")
    } else {
        let level = ["ROOKIE", "CLUB", "PRO"][usize::from(difficulty.min(2))];
        format!("{bots} {level} BOT{}", if bots == 1 { "" } else { "S" })
    }
}

impl Settings {
    /// Neither Basic training finished nor three matches played yet.
    pub fn newcomer(&self) -> bool {
        !self.training.completed && self.matches < NEWCOMER_MATCHES
    }

    pub fn record_match(&mut self, won: bool, frags: u32) {
        self.matches = self.matches.saturating_add(1);
        self.wins = self.wins.saturating_add(u32::from(won));
        self.frags = self.frags.saturating_add(frags);
    }

    fn screen_action(&self) -> &'static str {
        if self.fullscreen {
            "Exit fullscreen   F11"
        } else {
            "Enter fullscreen   F11"
        }
    }
    fn key(&self, i: usize) -> &str {
        self.bound_key(i).unwrap_or("Unbound")
    }
    fn action_name(&self, action: usize) -> &'static str {
        match action {
            2 => "Strafe left",
            3 => "Strafe right",
            _ => crate::controls::KEYS[action].0,
        }
    }
    fn bound_key(&self, i: usize) -> Option<&str> {
        if self.controller_active {
            if i < 4 {
                Some(self.controller_sticks.names().0)
            } else {
                self.controller_bindings.label(i)
            }
        } else {
            (!self.bindings.raw(i).is_empty()).then(|| self.bindings.label(i))
        }
    }
    fn gadget_binding(&self, version: u8) -> Option<&str> {
        let action = if version >= CRATE_WEAPONS_VERSION && !self.controller_active {
            crate::controls::GADGET
        } else {
            6
        };
        self.bound_key(action)
    }
    /// How the rider works `action` with these settings. The pad's stick
    /// runs by how far it is pushed, so only Cruise changes Run forward there.
    pub fn press(&self, action: usize) -> crate::controls::Press {
        use crate::controls::{Press, RUN_FORWARD};
        match self.accessibility.latches().press(action) {
            Press::Toggle if action == RUN_FORWARD && self.controller_active => Press::Hold,
            press => press,
        }
    }
    /// The instruction for working `action` on `key`, from the hold, toggle
    /// and Cruise settings: "Hold Q", "Tap Q (toggle)", or for Run forward
    /// with Cruise "Tap W to cruise, S to stop".
    pub fn verb(&self, action: usize, key: &str) -> String {
        use crate::controls::{Press, RUN_BACKWARD};
        match self.press(action) {
            Press::Hold => format!("Hold {key}"),
            Press::Toggle => format!("Tap {key} (toggle)"),
            Press::Cruise if self.controller_active => {
                format!("Push {key} all the way to cruise, pull back to stop")
            }
            Press::Cruise => format!("Tap {key} to cruise, {} to stop", self.key(RUN_BACKWARD)),
        }
    }
    /// The instruction to keep `action` going: "Keep W held", "Keep W
    /// toggled on", or "Keep cruising (S stops)".
    pub fn keep(&self, action: usize, key: &str) -> String {
        use crate::controls::{Press, RUN_BACKWARD};
        match self.press(action) {
            Press::Hold => format!("Keep {key} held"),
            Press::Toggle => format!("Keep {key} toggled on"),
            Press::Cruise if self.controller_active => "Keep cruising (pull back to stop)".into(),
            Press::Cruise => format!("Keep cruising ({} stops)", self.key(RUN_BACKWARD)),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// The Controls page's gamepad state in tests: connected, the action
    /// listening for a button, and the last binding's note.
    pub(super) static TEST_PAD: std::cell::Cell<(bool, Option<usize>, Option<&'static str>)> =
        const { std::cell::Cell::new((false, None, None)) };
    /// The monitors the Graphics tab is drawn with in tests.
    pub(super) static TEST_MONITORS: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// A Controls footer button width for the menu audit's own test.
    pub(super) static TEST_CONTROLS_FOOTER: std::cell::Cell<Option<f32>> =
        const { std::cell::Cell::new(None) };
    /// The Garage tab a capture opens on, in place of Progress.
    pub(super) static TEST_GARAGE_SHELF: std::cell::RefCell<Option<GarageShelf>> =
        const { std::cell::RefCell::new(None) };
}

/// The width of each of the Controls page's two footer buttons: together
/// they reach to just short of the gamepad card (which starts at 509 or
/// further right).
fn controls_footer() -> f32 {
    #[cfg(test)]
    if let Some(width) = TEST_CONTROLS_FOOTER.with(std::cell::Cell::get) {
        return width;
    }
    222.
}

/// What the Controls list adds after a binding that can hold or toggle:
/// " (hold)", " (toggle)" or, for Run forward with Cruise, " (cruise)".
fn press_note(settings: &Settings, action: usize) -> &'static str {
    use crate::controls::{Press, TOGGLEABLE};
    if !TOGGLEABLE.contains(&action) {
        return "";
    }
    match settings.accessibility.latches().press(action) {
        Press::Hold => " (hold)",
        Press::Toggle => " (toggle)",
        Press::Cruise => " (cruise)",
    }
}

/// `text` with its first letter lower case, for a [`Settings::verb`] or
/// [`Settings::keep`] in the middle of a sentence.
pub fn lower_first(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(chars).collect()
    })
}
/// What the riding HUD drew this frame: its panels (screen-fixed boxes) and
/// its world labels (plates pinned to things in the arena). Counted so tests
/// can hold the first-match HUD to a budget.
///
/// World labels never sit on a panel: each label's shapes are remembered,
/// and [`HudLoad::settle`], once the panels are all drawn, blanks any label
/// that lands on one.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct HudLoad {
    pub panels: u32,
    /// Counted world labels left showing.
    pub world_labels: u32,
    /// Labels blanked this frame for landing on a panel or card.
    pub hidden: u32,
    /// Labels still painted on a panel or card after [`HudLoad::settle`],
    /// read back from the painted shapes: kept at 0.
    pub overlaps: u32,
}
/// Where this frame's panels and world labels are, for [`HudLoad::settle`].
#[derive(Clone, Default)]
struct HudPlates {
    panels: Vec<Rect>,
    /// Each label: its layer, the range of shapes it painted, its rect, and
    /// whether it counts toward the label budget.
    labels: Vec<(egui::LayerId, usize, usize, Rect, bool)>,
}
impl HudLoad {
    fn id() -> egui::Id {
        egui::Id::new("hud load")
    }
    fn plates() -> egui::Id {
        egui::Id::new("hud plates")
    }
    pub(crate) fn reset(ctx: &egui::Context) {
        ctx.data_mut(|d| {
            d.insert_temp(Self::id(), Self::default());
            d.insert_temp(Self::plates(), HudPlates::default());
        });
    }
    /// Draw with `draw` and leave the main player's panel count and plates as
    /// they were: a couch guest's HUD is not the main HUD's budget.
    pub(crate) fn aside<R>(ctx: &egui::Context, draw: impl FnOnce() -> R) -> R {
        let kept = ctx.data(|d| {
            (
                d.get_temp::<Self>(Self::id()),
                d.get_temp::<HudPlates>(Self::plates()),
            )
        });
        let out = draw();
        ctx.data_mut(|d| {
            d.remove::<Self>(Self::id());
            d.remove::<HudPlates>(Self::plates());
            if let Some(load) = kept.0 {
                d.insert_temp(Self::id(), load);
            }
            if let Some(plates) = kept.1 {
                d.insert_temp(Self::plates(), plates);
            }
        });
        out
    }
    /// A screen-fixed panel at `rect`.
    pub(crate) fn panel(ctx: &egui::Context, rect: Rect) {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Self>(Self::id()).panels += 1);
        Self::card(ctx, rect);
    }
    /// A screen-fixed card that world labels keep off but that isn't counted
    /// in the panel budget (the training card, a step's cleared banner).
    pub(crate) fn card(ctx: &egui::Context, rect: Rect) {
        ctx.data_mut(|d| {
            if rect.is_positive() {
                d.get_temp_mut_or_default::<HudPlates>(Self::plates())
                    .panels
                    .push(rect);
            }
        });
    }
    /// A plate pinned to something in the arena, drawn by `draw` with
    /// `painter`; `draw` returns the rect it covers. `counted` labels count toward the
    /// first-match budget (a rival's name tag doesn't).
    pub(crate) fn world_label(painter: &egui::Painter, counted: bool, draw: impl FnOnce() -> Rect) {
        let ctx = painter.ctx();
        let layer = painter.layer_id();
        let start = ctx.graphics_mut(|g| g.entry(layer).next_idx().0);
        let rect = draw();
        let end = ctx.graphics_mut(|g| g.entry(layer).next_idx().0);
        ctx.data_mut(|d| {
            if counted {
                d.get_temp_mut_or_default::<Self>(Self::id()).world_labels += 1;
            }
            d.get_temp_mut_or_default::<HudPlates>(Self::plates())
                .labels
                .push((layer, start, end, rect, counted));
        });
    }
    /// Once the panels are drawn: blank every world label that lands on one.
    pub(crate) fn settle(ctx: &egui::Context) {
        let plates = ctx.data(|d| d.get_temp::<HudPlates>(Self::plates()).unwrap_or_default());
        let on_panel = |rect: Rect| plates.panels.iter().any(|panel| panel.intersects(rect));
        let mut hidden = 0;
        let mut hidden_counted = 0;
        for &(layer, start, end, rect, counted) in &plates.labels {
            if !on_panel(rect) {
                continue;
            }
            hidden += 1;
            hidden_counted += u32::from(counted);
            ctx.graphics_mut(|g| {
                let list = g.entry(layer);
                for idx in start..end {
                    list.reset_shape(egui::layers::ShapeIdx(idx));
                }
            });
        }
        // Read back what is still painted, so a test can trust it.
        let overlaps = plates
            .labels
            .iter()
            .filter(|&&(layer, start, end, rect, _)| {
                on_panel(rect)
                    && ctx.graphics_mut(|g| {
                        g.entry(layer)
                            .all_entries()
                            .skip(start)
                            .take(end - start)
                            .any(|clipped| !matches!(clipped.shape, egui::Shape::Noop))
                    })
            })
            .count() as u32;
        ctx.data_mut(|d| {
            let load = d.get_temp_mut_or_default::<Self>(Self::id());
            load.world_labels = load.world_labels.saturating_sub(hidden_counted);
            load.hidden = hidden;
            load.overlaps = overlaps;
        });
    }
    #[cfg(test)]
    pub(crate) fn get(ctx: &egui::Context) -> Self {
        ctx.data(|d| d.get_temp(Self::id()).unwrap_or_default())
    }
}

/// Where a menu button or chip under the pointer leaves its id each frame,
/// for the hover tick.
pub const HOVERED: &str = "ui hovered control";
fn note_hover(response: &egui::Response) {
    if response.hovered() {
        response
            .ctx
            .data_mut(|data| data.insert_temp(egui::Id::new(HOVERED), response.id));
        pointer_takes_focus(response);
    }
}

/// The pointer moving onto a control gives it focus, so the control under
/// the pointer and the one Enter or A fires are the same. Only actual
/// movement does: a mouse resting on the menu never takes focus back from
/// the keys or the pad, nor from a text field being typed in.
fn pointer_takes_focus(response: &egui::Response) {
    let ctx = &response.ctx;
    if !response.hovered()
        || !response.enabled()
        || !response.sense.is_focusable()
        || ctx.memory(|m| m.has_focus(response.id))
        || ctx.input(|i| i.pointer.delta() == egui::Vec2::ZERO)
        || ctx.text_edit_focused()
    {
        return;
    }
    ctx.memory_mut(|m| m.request_focus(response.id));
    // Controls drawn earlier this frame lit the old focus: draw again.
    ctx.request_repaint();
}

#[cfg(test)]
thread_local! {
    /// Every control painted lit, for the one-highlight tests.
    pub(crate) static LIT: std::cell::RefCell<Vec<egui::Id>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether a control wears the menus' pointer-and-focus highlight. It is
/// the focused control: the pointer moving onto one focuses it (see
/// [`pointer_takes_focus`]), so only one control is ever lit and Enter
/// fires the one that shows.
fn lit(response: &egui::Response) -> bool {
    pointer_takes_focus(response);
    let lit = response.ctx.memory(|m| m.has_focus(response.id));
    #[cfg(test)]
    if lit {
        LIT.with(|l| l.borrow_mut().push(response.id));
    }
    lit
}

pub struct Panel<'a> {
    ui: &'a mut Ui,
    origin: Pos2,
    scale: f32,
}

/// Draw a block of `height` panel units, laid out for the box at (`x`, `y`),
/// `w` wide and `room` high: as it is where it fits, and in a scroll area
/// filling that box where a larger menu text size makes it taller. Its bar
/// stands in the 14 units to the right of the box.
fn scrolled(
    p: &mut Panel<'_>,
    id: impl std::hash::Hash,
    (x, y, w, room): (f32, f32, f32, f32),
    height: f32,
    draw: impl FnOnce(&mut Panel<'_>),
) {
    if height <= room + 0.5 {
        draw(p);
        return;
    }
    let scale = p.scale;
    let view = p.rect(x, y, w + 14., room);
    let mut child = p.ui.new_child(egui::UiBuilder::new().max_rect(view));
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(view.height())
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(w, height) * scale, egui::Sense::hover());
            let mut inner = Panel {
                ui,
                origin: space.min - vec2(x, y) * scale,
                scale,
            };
            draw(&mut inner);
        });
}
impl Panel<'_> {
    fn xy(&self, x: f32, y: f32) -> Pos2 {
        self.origin + vec2(x, y) * self.scale
    }
    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(self.xy(x, y), vec2(w, h) * self.scale)
    }
    fn accessible_label(&self, bounds: Rect, id: egui::Id, label: &str) -> egui::Response {
        let response = self.ui.interact(bounds, id, egui::Sense::hover());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label));
        response
    }
    fn announce(&self, bounds: Rect, id: egui::Id, label: &str) {
        let response = self.accessible_label(bounds, id, label);
        response.ctx.accesskit_node_builder(response.id, |node| {
            node.set_live(egui::accesskit::Live::Polite)
        });
    }
    /// A line of text at the menu text size, a little smaller again (never
    /// below the standard size) if the larger size would run past `room`
    /// pixels, or by default the screen's right edge.
    fn line_galley(
        &self,
        x: f32,
        size: f32,
        text: &str,
        color: Color32,
        display: bool,
        room: Option<f32>,
    ) -> std::sync::Arc<egui::Galley> {
        let family = if display {
            FontFamily::Name("Display".into())
        } else {
            FontFamily::Proportional
        };
        let painter = self.ui.painter();
        let room = room.unwrap_or_else(|| self.ui.max_rect().right() - self.xy(x, 0.).x - 4.);
        // Page titles are large already: they stand still.
        let mut factor = if size >= 40. { 1. } else { fonts::factor() };
        let mut galley = painter.layout_no_wrap(
            text.to_owned(),
            FontId::new(size * self.scale * factor, family.clone()),
            color,
        );
        while factor > 1. && galley.size().x > room {
            factor = (factor - 0.03).max(1.);
            galley = painter.layout_no_wrap(
                text.to_owned(),
                FontId::new(size * self.scale * factor, family.clone()),
                color,
            );
        }
        galley
    }
    /// The height of a line of `size` text at the menu text size, in panel
    /// units: the pitch that keeps the next line down clear of this one's
    /// glyphs. Sizes of 40 and up stand still, as in [`Panel::text`].
    fn line_h(&self, size: f32, display: bool) -> f32 {
        let factor = if size >= 40. { 1. } else { fonts::factor() };
        let family = if display {
            FontFamily::Name("Display".into())
        } else {
            FontFamily::Proportional
        };
        let font = FontId::new(size * self.scale * factor, family);
        self.ui.painter().fonts_mut(|f| f.row_height(&font)) / self.scale
    }
    /// How much taller [`Panel::line_h`] stands at the menu text size than at
    /// the standard size: what a fixed row laid out for the standard size
    /// moves down by to keep clear of a line above it.
    fn line_grow(&self, size: f32, display: bool) -> f32 {
        let factor = if size >= 40. { 1. } else { fonts::factor() };
        let grown = self.line_h(size, display);
        grown - grown / factor
    }
    /// How far below a line of `above` text (size, display face) a line of
    /// `below` text starts, both at the menu text size, in panel units: the
    /// lower line's tallest glyphs clear the upper line's descenders by a
    /// point and a half.
    fn line_below(&self, above: (f32, bool), below: (f32, bool)) -> f32 {
        let (size, display) = below;
        let top = self
            .line_galley(0., size, "Hd", Color32::WHITE, display, Some(f32::INFINITY))
            .mesh_bounds
            .top()
            / self.scale;
        self.line_h(above.0, above.1) + 1.5 - top
    }
    fn text(&self, x: f32, y: f32, size: f32, text: &str, color: Color32, display: bool) {
        let galley = self.line_galley(x, size, text, color, display, None);
        self.ui.painter().galley(self.xy(x, y), galley, color);
    }
    /// [`Panel::text`] within `width` panel units where it can: a larger
    /// menu text size gives back its growth to fit.
    fn text_in(
        &self,
        (x, y, width): (f32, f32, f32),
        size: f32,
        text: &str,
        color: Color32,
        display: bool,
    ) {
        let galley = self.line_galley(x, size, text, color, display, Some(width * self.scale));
        self.ui.painter().galley(self.xy(x, y), galley, color);
    }
    /// [`Panel::text`] with its glyphs centred on `mid` (panel units), for a
    /// row too short to leave the face's line spacing around it.
    fn text_mid(&self, x: f32, mid: f32, size: f32, text: &str, color: Color32, display: bool) {
        self.text_mid_in((x, mid, None), size, text, color, display);
    }
    /// [`Panel::text_mid`] within `width` panel units where it can.
    fn text_mid_in(
        &self,
        (x, mid, width): (f32, f32, Option<f32>),
        size: f32,
        text: &str,
        color: Color32,
        display: bool,
    ) {
        let painter = self.ui.painter();
        let room = width.map(|w| w * self.scale);
        let galley = self.line_galley(x, size, text, color, display, room);
        let at = pos2(
            self.xy(x, 0.).x,
            self.xy(0., mid).y - galley.mesh_bounds.center().y,
        );
        painter.galley(at, galley, color);
    }
    /// [`Panel::text_mid_in`] by its glyph box (its font's capitals to its
    /// descenders) rather than its ink: level with a button's label on
    /// `mid`, whatever letters either uses. In a pressable row `row` panel
    /// units high, the text is also kept small enough that its glyph box
    /// stands clear of the row's top and foot. Returns its width in panel
    /// units.
    fn text_level(
        &self,
        (x, mid, width, row): (f32, f32, Option<f32>, Option<f32>),
        size: f32,
        text: &str,
        color: Color32,
        display: bool,
    ) -> f32 {
        let painter = self.ui.painter();
        let room = width.map(|w| w * self.scale);
        let mut galley = self.line_galley(x, size, text, color, display, room);
        let mut font = galley
            .job
            .sections
            .first()
            .map(|s| s.format.font_id.clone())
            .unwrap_or_default();
        if let Some(row) = row {
            let tallest = row * self.scale - 2. * widgets::label_clear(self.scale);
            while widgets::glyph_box(painter, &font).span() > tallest
                && font.size > size * self.scale * 0.6
            {
                font.size -= 0.5 * self.scale;
                galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
            }
        }
        let at = pos2(
            self.xy(x, 0.).x,
            self.xy(0., mid).y - widgets::glyph_box(painter, &font).center(),
        );
        let wide = galley.size().x / self.scale;
        painter.galley(at, galley, color);
        wide
    }
    /// Lines of text one under another, each [`Panel::line_below`] the
    /// last, the block of them centred on `mid` by their glyph boxes (the
    /// first line's capitals to the last line's descenders): a tile's or a
    /// row's title over its note. Each line is (x, size, text, colour,
    /// display face, width it may take in panel units). In a pressable
    /// tile `room` panel units high, a larger menu text size gives back
    /// its growth until the block stands clear of the tile's top and foot.
    #[allow(clippy::type_complexity)]
    fn text_stack(
        &self,
        (mid, room): (f32, Option<f32>),
        lines: &[(f32, f32, &str, Color32, bool, Option<f32>)],
    ) {
        let page = fonts::factor();
        loop {
            let fits = self.stack_at((mid, room), lines, false);
            if fits || fonts::factor() <= 1. {
                break;
            }
            fonts::set((fonts::factor() - 0.03).max(1.));
        }
        self.stack_at((mid, room), lines, true);
        fonts::set(page);
    }
    /// [`Panel::text_stack`] at this text size: paints it when `paint`,
    /// and says whether it fits its room.
    #[allow(clippy::type_complexity)]
    fn stack_at(
        &self,
        (mid, room): (f32, Option<f32>),
        lines: &[(f32, f32, &str, Color32, bool, Option<f32>)],
        paint: bool,
    ) -> bool {
        let painter = self.ui.painter();
        let mut placed = Vec::new();
        let mut below = 0.;
        let mut last: Option<(f32, bool)> = None;
        for &(x, size, text, color, display, width) in lines {
            if let Some(above) = last {
                below += self.line_below(above, (size, display));
            }
            last = Some((size, display));
            let galley =
                self.line_galley(x, size, text, color, display, width.map(|w| w * self.scale));
            let font = galley
                .job
                .sections
                .first()
                .map(|s| s.format.font_id.clone())
                .unwrap_or_default();
            placed.push((
                x,
                below * self.scale,
                widgets::glyph_box(painter, &font),
                galley,
                color,
            ));
        }
        let (Some(first), Some(end)) = (placed.first(), placed.last()) else {
            return true;
        };
        let (top, foot) = (first.1 + first.2.min, end.1 + end.2.max);
        let fits = room.is_none_or(|room| {
            foot - top <= room * self.scale - 2. * widgets::label_clear(self.scale)
        });
        if paint {
            let at = self.xy(0., mid).y - (top + foot) * 0.5;
            for (x, dy, _, galley, color) in placed {
                painter.galley(pos2(self.xy(x, 0.).x, at + dy), galley, color);
            }
        }
        fits
    }
    /// [`Panel::text`] shortened with an ellipsis to fit `width`, then
    /// `suffix` in full (such as "  (you)").
    #[allow(clippy::too_many_arguments)]
    fn fit_text(
        &self,
        x: f32,
        y: f32,
        size: f32,
        text: (&str, &str),
        color: Color32,
        display: bool,
        width: f32,
    ) {
        self.fit_text_at(x, Err(y), size, text, color, display, width);
    }
    /// [`Panel::fit_text`] with its glyph box centred on `mid`, as
    /// [`Panel::text_level`] places a line.
    #[allow(clippy::too_many_arguments)]
    fn fit_text_level(
        &self,
        x: f32,
        mid: f32,
        size: f32,
        text: (&str, &str),
        color: Color32,
        display: bool,
        width: f32,
    ) {
        self.fit_text_at(x, Ok(mid), size, text, color, display, width);
    }
    /// [`Panel::fit_text`] from its top (`Err(y)`) or centred on its glyph
    /// box (`Ok(mid)`).
    #[allow(clippy::too_many_arguments)]
    fn fit_text_at(
        &self,
        x: f32,
        place: Result<f32, f32>,
        size: f32,
        (text, suffix): (&str, &str),
        color: Color32,
        display: bool,
        width: f32,
    ) {
        let family = if display {
            FontFamily::Name("Display".into())
        } else {
            FontFamily::Proportional
        };
        let painter = self.ui.painter();
        // A larger text size gives back its growth before the text is cut,
        // as a label does.
        let mut factor = fonts::factor();
        let mut font = FontId::new(size * self.scale * factor, family.clone());
        while factor > 1.
            && painter
                .layout_no_wrap(format!("{text}{suffix}"), font.clone(), color)
                .size()
                .x
                > width * self.scale
        {
            factor = (factor - 0.03).max(1.);
            font = FontId::new(size * self.scale * factor, family.clone());
        }
        let tail = painter.layout_no_wrap(suffix.to_owned(), font.clone(), color);
        let tail_width = tail.size().x;
        let head = fitted(
            painter,
            text,
            &font,
            color,
            (width * self.scale - tail_width).max(size * self.scale),
        );
        let at = match place {
            Err(y) => self.xy(x, y),
            Ok(mid) => pos2(
                self.xy(x, 0.).x,
                self.xy(0., mid).y - widgets::glyph_box(painter, &font).center(),
            ),
        };
        let head_width = head.size().x;
        painter.galley(at, head, color);
        if !suffix.is_empty() {
            painter.galley(at + vec2(head_width, 0.), tail, color);
        }
    }
    fn fullscreen_button(&mut self, screen: Rect, settings: &Settings) -> bool {
        self.button(
            screen.width() / self.scale - 266.,
            18.,
            248.,
            settings.screen_action(),
            false,
        )
    }
    fn button(&mut self, x: f32, y: f32, w: f32, label: &str, hot: bool) -> bool {
        self.button_response(x, y, w, label, hot).clicked()
    }
    fn button_response(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        hot: bool,
    ) -> egui::Response {
        self.button_with_id(egui::Id::new(label), x, y, w, label, hot)
    }
    /// A two-press button for leaving or restarting a live match. The first
    /// press arms it for three seconds and the label asks again; keyboard and
    /// pad focus stay on it because its id doesn't change with the label.
    fn confirm_button(&mut self, x: f32, y: f32, w: f32, label: &str, again: &str) -> bool {
        let id = egui::Id::new(("confirm", label));
        let now = self.ui.input(|input| input.time);
        let armed = self
            .ui
            .data(|data| data.get_temp::<f64>(id))
            .is_some_and(|at| now - at < CONFIRM_SECONDS);
        if armed {
            self.ui
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        let shown = if armed { again } else { label };
        let clicked = self.button_with_id(id, x, y, w, shown, armed).clicked();
        if clicked && !armed {
            self.ui.data_mut(|data| data.insert_temp(id, now));
        } else if clicked {
            self.ui.data_mut(|data| data.remove::<f64>(id));
        } else if !armed {
            self.ui.data_mut(|data| data.remove::<f64>(id));
        }
        clicked && armed
    }
    fn button_with_id(
        &mut self,
        id: egui::Id,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        hot: bool,
    ) -> egui::Response {
        self.sized_button(id, x, y, w, 41., label, hot)
    }
    /// A 26-high button for the rows of a card, such as Add friend.
    fn small_button(
        &mut self,
        id: egui::Id,
        x: f32,
        y: f32,
        w: f32,
        label: &str,
        hot: bool,
    ) -> egui::Response {
        self.sized_button(id, x, y, w, 26., label, hot)
    }
    #[allow(clippy::too_many_arguments)]
    fn sized_button(
        &mut self,
        id: egui::Id,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        label: &str,
        hot: bool,
    ) -> egui::Response {
        // A smaller button scales its label and arrow with its height.
        let k = h / 41.;
        let r = self.rect(x, y, w, h);
        let resp = self.ui.interact(r, id, egui::Sense::click());
        accessible_button(&resp, label);
        note_hover(&resp);
        let lit = lit(&resp);
        let color = if lit {
            MINT
        } else if hot {
            ORANGE
        } else {
            Color32::from_rgb(49, 64, 69)
        };
        self.ui.painter().rect_filled(r, 2., color);
        let ink = if hot || lit { INK } else { PAPER };
        let (label_ink, arrow_ink) = (ink, ink);
        // Buttons of one width in one column share a label size: the
        // largest that fits every label there, as last frame measured.
        let column = (
            r.left().round() as i32,
            r.width().round() as i32,
            r.height().round() as i32,
        );
        let cap = self.ui.data(|data| {
            data.get_temp::<ButtonColumns>(button_columns(false))
                .and_then(|columns| columns.get(&column).copied())
        });
        let (_, _, own) = widgets::column_button_face(
            self.ui.painter(),
            r,
            self.scale,
            (k, cap),
            label,
            (label_ink, arrow_ink),
        );
        self.ui.data_mut(|data| {
            let size = data
                .get_temp_mut_or_default::<ButtonColumns>(button_columns(true))
                .entry(column)
                .or_insert(own);
            *size = size.min(own);
        });
        resp
    }
    fn primary_button(&mut self, x: f32, y: f32, w: f32, label: &str) -> bool {
        mark_primary(self.ui.ctx(), egui::Id::new(label));
        let confirm = unfocused_confirm(self.ui);
        self.button(x, y, w, label, true) || confirm
    }
}

/// Each button column's label size: (left, width, height) in pixels to the
/// largest size every label in it fits at.
type ButtonColumns = std::collections::HashMap<(i32, i32, i32), f32>;

/// Where the columns are kept: this frame's, being measured (`next`), or
/// last frame's, in use.
fn button_columns(next: bool) -> egui::Id {
    egui::Id::new(("menu button columns", next))
}

/// Start a frame's button columns from the last frame's measurements.
fn turn_button_columns(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        let measured = data
            .remove_temp::<ButtonColumns>(button_columns(true))
            .unwrap_or_default();
        data.insert_temp(button_columns(false), measured);
    });
}

fn accessible_button(response: &egui::Response, label: &str) {
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, response.enabled(), label)
    });
}

fn binding_mouse(events: &[egui::Event], menu_buttons: [Rect; 2]) -> Option<&'static str> {
    use egui::PointerButton;
    events.iter().find_map(|event| {
        let egui::Event::PointerButton {
            pos,
            button,
            pressed: true,
            ..
        } = event
        else {
            return None;
        };
        let name = match button {
            PointerButton::Primary if menu_buttons.iter().any(|rect| rect.contains(*pos)) => {
                return None;
            }
            PointerButton::Primary => "MouseLeft",
            PointerButton::Secondary => "MouseRight",
            PointerButton::Middle => "MouseMiddle",
            PointerButton::Extra1 => "MouseBack",
            PointerButton::Extra2 => "MouseForward",
        };
        Some(name)
    })
}

fn accessible_name(response: egui::Response, name: &str) {
    response
        .ctx
        .accesskit_node_builder(response.id, |node| node.set_label(name));
}

fn accessible_radio(response: egui::Response, name: &str, checked: bool) {
    use egui::accesskit::{Role, Toggled};
    response.ctx.accesskit_node_builder(response.id, |node| {
        node.set_label(name);
        node.set_role(Role::RadioButton);
        node.set_toggled(if checked {
            Toggled::True
        } else {
            Toggled::False
        });
    });
}

fn primary_key() -> egui::Id {
    egui::Id::new("menu primary button")
}

/// Remember this frame's primary button so the next arrow press can start from it.
fn mark_primary(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|data| data.insert_temp(primary_key(), id));
}

/// egui moves focus with the arrow keys only once something has it. With nothing
/// focused, an arrow press starts from the highlighted primary button, and the
/// first Down takes the next item in reading order (a Tab), so a full-width
/// primary over two columns leads to the left one. Enter is never sent.
pub fn arrow_focus(ctx: &egui::Context, events: &mut [egui::Event]) {
    let primary = ctx.data_mut(|data| {
        let id = data.get_temp::<egui::Id>(primary_key());
        data.remove::<egui::Id>(primary_key());
        id
    });
    let Some(primary) = primary else {
        return;
    };
    if ctx.memory(|memory| memory.focused().is_some()) {
        return;
    }
    let first = events.iter_mut().find_map(|event| match event {
        egui::Event::Key {
            key,
            physical_key,
            pressed: true,
            modifiers,
            ..
        } if !modifiers.any()
            && matches!(
                key,
                egui::Key::ArrowUp
                    | egui::Key::ArrowDown
                    | egui::Key::ArrowLeft
                    | egui::Key::ArrowRight
            ) =>
        {
            Some((key, physical_key))
        }
        _ => None,
    });
    if let Some((key, physical_key)) = first {
        ctx.memory_mut(|memory| memory.request_focus(primary));
        if *key == egui::Key::ArrowDown {
            *key = egui::Key::Tab;
            *physical_key = None;
        }
    }
}

fn unfocused_confirm(ui: &Ui) -> bool {
    if ui.memory(|memory| memory.focused().is_some()) || egui::Popup::is_any_open(ui.ctx()) {
        return false;
    }
    ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if !modifiers.any()
            )
        })
    })
}
#[derive(Clone, Copy, Default)]
pub struct CourseBest {
    pub ticks: u32,
    pub splits: Option<[u32; 7]>,
}
impl CourseBest {
    fn finish(self, ticks: u32) -> (&'static str, String) {
        if self.ticks == 0 {
            return ("First personal best", "Seven gates cleared".into());
        }
        let difference = ticks.abs_diff(self.ticks) as f64 / 60.;
        match ticks.cmp(&self.ticks) {
            std::cmp::Ordering::Less => (
                "New personal best",
                format!("{difference:.2} s faster than your previous best"),
            ),
            std::cmp::Ordering::Equal => {
                ("Matched personal best", "Equal to your fastest lap".into())
            }
            std::cmp::Ordering::Greater => (
                "Seven gates cleared",
                format!("{difference:.2} s off your personal best"),
            ),
        }
    }
}
fn sector_ticks(times: &[u32; 7], i: usize) -> u32 {
    times[i].saturating_sub(i.checked_sub(1).map_or(0, |previous| times[previous]))
}
fn countdown_seconds(ticks: u8) -> f32 {
    // Keep a positive countdown until the tick when play resumes or the round ends.
    f32::from(ticks.div_ceil(6)) / 10.
}

fn finish_during_knockout(s: &Snapshot, started: Option<u32>, heat: Option<u32>) -> Option<u8> {
    if s.outcome.is_some() {
        return Some(0);
    }
    if s.practice {
        return None;
    }
    let left = match_ticks_left(s.tick, started, heat)?;
    // A respawn on the closing tick goes straight to results.
    (left <= u32::from(s.own.dead)).then_some(left as u8)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LanRole {
    Host,
    Guest,
}

fn below_flap_gate(s: &Snapshot) -> bool {
    s.trial.gate == 4 && s.own.pos.y < 2.7
}

fn practice_waypoint(s: &Snapshot) -> Option<(glam::Vec3, &'static str)> {
    let pos = s.own.pos;
    if !below_flap_gate(s) {
        return s.trial.waypoint(pos);
    }
    let mut approach = s.trial;
    approach.approach = 0;
    let run_up = approach.waypoint(pos)?;
    let map = s.arena.map;
    let on_ramp = map.hulls().iter().any(|h| {
        matches!(h.name, "RAMP_WestBridge" | "RAMP_EastBridge")
            && (h.min.x..=h.max.x).contains(&pos.x)
            && (h.min.z..=h.max.z).contains(&pos.z)
            && pos.y + 0.6 >= crate::scene::course_surface(map, pos).y
    });
    let reached_run_up =
        s.trial.approach > 0 && pos.with_y(0.).distance_squared(run_up.0.with_y(0.)) <= 9.;
    (!on_ramp && !reached_run_up).then_some(run_up)
}

/// Remember the most recent visit so a missed technique is still explained after exit.
#[derive(Default)]
pub struct GateVisit(Option<(u32, u8, u32)>);

impl GateVisit {
    pub fn missed(&mut self, frame: Option<&Snapshot>) -> bool {
        let Some(s) = frame.filter(|s| s.practice && s.trial.start > 0) else {
            return false;
        };
        if below_flap_gate(s) {
            self.0 = None;
            return false;
        }
        let (x, z, _) = GATES[usize::from(s.trial.gate)];
        let distance = s
            .own
            .pos
            .with_y(0.)
            .distance_squared(glam::Vec3::new(x, 0., z));
        if distance < peck_session::GATE_RADIUS_SQUARED {
            self.0 = Some((s.trial.start, s.trial.gate, s.tick));
            return false;
        }
        // Allow a little room at the edge so a rider skimming the line doesn't flicker.
        distance > (peck_session::GATE_RADIUS_SQUARED.sqrt() + 0.35).powi(2)
            && self.0.is_some_and(|(start, gate, inside)| {
                start == s.trial.start
                    && gate == s.trial.gate
                    && s.tick.checked_sub(inside).is_some_and(|age| age <= 150)
            })
    }
}

pub struct Menu<'a> {
    pub prior_course_best: CourseBest,
    /// On a course: the ghost of your best run there.
    pub ghost: GhostLine,
    pub missed_gate: bool,
    /// After a Ride: the ramp's next field and why ("Next Ride: …").
    pub next_ride: Option<&'a str>,
    pub spring_cue: Option<crate::spring_return::SpringCue>,
    /// The rider is pinned against a wall holding forward (see `wall_wedge`).
    pub wall_wedged: bool,
    pub rooms: &'a [peck_session::LanRoom],
    pub page: Page,
    pub pending_scene: Option<Choice>,
    pub replay_path: &'a mut String,
    pub can_drop_recordings: bool,
    pub world_visible: bool,
    pub recommended_graphics: GraphicsPreset,
    /// The frame limit that matches this display.
    pub display_cap: u16,
    /// The connected monitors by name, and the one the window is on.
    pub monitors: (&'a [String], Option<usize>),
    pub audio_available: bool,
    pub textures_loading: bool,
    pub grid_ticks: u16,
    pub connection_stalled: bool,
    pub matrix: glam::Mat4,
    pub target_markers: &'a [crate::rival_marker::TargetMarker],
    pub viewpoint: crate::scene::Viewpoint,
    pub captions: &'a [crate::sound::Caption],
    pub first_person: bool,
    pub camera_notice_left: f32,
    pub empty_wheel: bool,
    pub aim: glam::Vec3,
    pub frame: Option<&'a Snapshot>,
    pub companion: Option<CompanionGuide>,
    pub circuit_crop: Rect,
    pub crest: TextureId,
    pub plans: [TextureId; PLANS],
    pub menu_art: &'a egui::TextureHandle,
    pub portraits: TextureId,
    pub status: &'a str,
    pub binding: Option<crate::controls::BindingEdit>,
    pub binding_note: Option<&'static str>,
    pub pad_sample: Option<crate::gamepad::StickSample>,
    /// The gamepad action waiting for a button press, and what the last
    /// press did.
    pub pad_binding: Option<usize>,
    pub pad_note: Option<&'a str>,
    pub pickup_label: Option<&'a str>,
    pub invite: Option<&'a (String, String)>,
    /// A hosted internet room's code, shown as two groups of three.
    pub room_code: Option<&'a str>,
    /// An internet room's relays: reached, of those tried.
    pub relays: Option<(usize, usize)>,
    pub lan_role: Option<LanRole>,
    /// Results offers the Rematch dials for this kind of match.
    pub rematch: Option<RematchDials>,
    pub lobby: Option<&'a peck_session::LobbyStatus>,
    pub lobby_rider: Option<u64>,
    /// The next match's rules as a 0.9.59+ host names them to its guests.
    pub room_rules: Option<&'a peck_session::RoomRules>,
    pub searching: bool,
    /// Seconds Join a match has searched this network, while searching.
    pub search_secs: f32,
    /// Home's chip: a newer build is out.
    pub update: Option<&'a crate::update::Notice>,
    pub debug: Option<String>,
    pub heat: bool,
    pub target_practice: bool,
    /// Basic training: the offer, the objective and the completion card.
    pub training: training::View,
    pub previous_range_best: u32,
    pub range_shots: u32,
    pub from_cup: bool,
    pub finale: crate::finale::Overlay,
    pub cup_rewards: u16,
    /// What the finished match did to the rider's XP, for the results card.
    pub award: Option<&'a crate::progression::Report>,
    /// Seconds the results card has been showing, which drives its bar.
    pub xp_seconds: f32,
    /// Unix time in seconds, for the week's challenges.
    pub now: u64,
    pub focus_pause: bool,
    pub replay_from_library: bool,
    pub saved_replays: &'a [crate::viewer::SavedReplay],
    /// The Clips and photos tab.
    pub media: &'a mut crate::saved_media::Gallery,
    pub replay_scan: bool,
    /// Recordings in the library's folder that don't open.
    pub replay_unreadable: Option<&'a crate::replay_files::Unreadable>,
    pub replay_available: bool,
    pub replay: Option<crate::viewer::Controls>,
    pub scoreboard: bool,
    /// Run forward is latched (a toggle or Cruise): the gauge says CRUISE.
    pub cruise: bool,
    pub scores: &'a [peck_session::ScoreEntry],
    /// Frags and unseats known this match, in sequence order.
    pub kills: &'a [KillRecord],
    /// Names for the riders in `kills`, including any who have left.
    pub roster: &'a [peck_session::ScoreEntry],
    pub started: Option<u32>,
    pub address: &'a mut String,
    pub settings: &'a mut Settings,
    /// My Signet: who is signed in, contacts, invites.
    pub account: &'a AccountView,
    pub relay_view: &'a RelaysView,
    /// What's typed in the Relays page's "Add a relay" field.
    pub relay_input: &'a mut String,
    /// What's pasted in the My Signet page's bunker:// field (a secret).
    pub bunker_input: &'a mut String,
    /// In a LAN or internet room: each seat's round trip, as the host
    /// measured it (empty elsewhere, and with a host older than 0.9.59).
    pub seat_pings: &'a SeatPings,
    /// A guest's own link to the host, for the connection glyph.
    pub link_quality: Option<LinkQuality>,
    /// The game's own notices: the last session crashed, sound moved.
    pub system: SystemNotices<'a>,
    /// Hosting: the riders the host may remove (never its own players).
    pub removable: &'a [u64],
    /// Hosting: the seats held for riders whose link dropped.
    pub held: &'a [u64],
    /// Hosting: the latest news of the room's seats ("Sam Jones is back").
    pub room_news: Option<&'a str>,
    /// After the link to a room dropped: seconds left to Rejoin it.
    pub rejoin: Option<u64>,
    /// The link to the room dropped mid-match and is being dialled again.
    pub reconnect: Option<reconnect::Reconnect>,
}
impl Menu<'_> {
    /// Rows that carry each rider's team: the live standings, or the replay roster.
    fn team_rows(&self) -> &[ScoreEntry] {
        if self.scores.is_empty() {
            self.roster
        } else {
            self.scores
        }
    }
    /// Length in ticks of the Cup heat being ridden, if this is one.
    fn heat_ticks(&self) -> Option<u32> {
        self.heat
            .then(|| crate::cup::def(self.settings.pick()).heat_ticks())
    }
}
/// The build's version for Home's corner: `0.9.67 · rules 73`.
pub fn version_corner() -> String {
    format!("{} · rules {}", crate::update::THIS, peck_session::VERSION)
}

/// The build's version for Settings: `Version 0.9.67 (rules 73)`.
pub fn version_row() -> String {
    format!(
        "Version {} (rules {})",
        crate::update::THIS,
        peck_session::VERSION
    )
}

/// Seconds Join a match searches with nothing heard before it says why.
pub const JOIN_HELP_SECONDS: f32 = 8.;

/// The lines Join a match adds when no room has turned up: the three usual
/// reasons, this build's version named.
pub fn join_help_lines() -> Vec<String> {
    let mut lines = vec![
        "No room yet? Check:".to_owned(),
        "· Same network: both on one Wi-Fi or router.".to_owned(),
        format!(
            "· Same version: you have {} (rules {}).",
            crate::update::THIS,
            peck_session::VERSION
        ),
    ];
    if windows_help() {
        lines.push(
            "· Windows: allow Pecking Order through Windows Firewall on Private networks."
                .to_owned(),
        );
    }
    lines
}

#[cfg(not(test))]
fn windows_help() -> bool {
    cfg!(windows)
}
#[cfg(test)]
fn windows_help() -> bool {
    cfg!(windows) || TEST_WINDOWS_HELP.with(std::cell::Cell::get)
}
#[cfg(test)]
thread_local! {
    /// A test's stand-in for Windows, for the firewall line.
    pub(crate) static TEST_WINDOWS_HELP: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Join a match's help under "Searching for local rooms…", from `top`. A
/// line that would pass `bottom` is left out.
fn join_help(p: &mut Panel<'_>, top: f32, bottom: f32) {
    let lines = join_help_lines();
    let mut y = top;
    for (i, line) in lines.iter().enumerate() {
        let (size, color) = if i == 0 { (15., MINT) } else { (14., PAPER) };
        let rows = if line.len() > 50 { 2. } else { 1. };
        if y + rows * size * 1.3 > bottom {
            break;
        }
        y += account::para(p, 40., y, 345., size, line, color) + 3.;
    }
    p.announce(
        p.rect(40., top, 345., 20.),
        egui::Id::new("join help"),
        &lines.join(" "),
    );
}

fn timeline_tick(pos: Pos2, span: Rect, duration: u32) -> u32 {
    let fraction = ((pos.x - span.left()) / span.width()).clamp(0., 1.);
    (f64::from(fraction) * f64::from(duration)).round() as u32
}

struct ReplayTimeline<'a> {
    bounds: Rect,
    span: Rect,
    duration: u32,
    scale: f32,
    fights: &'a [(u32, peck_session::CombatMoment)],
}

#[derive(Clone, Copy)]
struct FightPress {
    origin: Pos2,
    tick: u32,
}

#[derive(Debug, PartialEq)]
enum TimelineInput {
    Scrub { tick: u32, held: bool },
    Fight(u32),
}

impl ReplayTimeline<'_> {
    fn mark_x(&self, tick: u32) -> f32 {
        egui::lerp(self.span.x_range(), tick as f32 / self.duration as f32)
    }

    fn fight_at(&self, pos: Pos2) -> Option<(u32, peck_session::CombatMoment)> {
        let lane = pos.y - self.span.center().y;
        if !self.bounds.contains(pos) || lane.abs() < 2. * self.scale {
            return None;
        }
        self.fights
            .iter()
            .filter(|(_, result)| {
                if lane < 0. {
                    result.frags > 0
                } else {
                    result.knocked_out
                }
            })
            .map(|&(tick, result)| ((self.mark_x(tick) - pos.x).abs(), (tick, result)))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|(distance, _)| *distance <= 5. * self.scale)
            .map(|(_, event)| event)
    }

    // Use event coordinates in order, even if the cursor moves after release.
    fn input(
        &self,
        events: &[egui::Event],
        current_tick: u32,
        was_held: bool,
        press: &mut Option<FightPress>,
    ) -> Option<TimelineInput> {
        let mut claimed_button = false;
        let mut held = was_held;
        let mut tick = current_tick;
        let mut fight = None;
        if !held {
            *press = None;
        }
        let slop = (4. * self.scale).max(3.);
        let still_a_click = |start: FightPress, pos: Pos2| start.origin.distance(pos) <= slop;
        for event in events {
            match *event {
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    ..
                } if (pressed && self.bounds.contains(pos)) || (!pressed && held) => {
                    claimed_button = true;
                    held = pressed;
                    if pressed {
                        *press = self
                            .fight_at(pos)
                            .map(|(tick, _)| FightPress { origin: pos, tick });
                        fight = None;
                        tick = press.map_or_else(
                            || timeline_tick(pos, self.span, self.duration),
                            |m| m.tick,
                        );
                    } else {
                        fight = press
                            .take()
                            .filter(|m| still_a_click(*m, pos))
                            .map(|m| m.tick);
                        tick =
                            fight.unwrap_or_else(|| timeline_tick(pos, self.span, self.duration));
                    }
                }
                egui::Event::PointerMoved(pos) if held => {
                    *press = press.filter(|m| still_a_click(*m, pos));
                    tick = press
                        .map_or_else(|| timeline_tick(pos, self.span, self.duration), |m| m.tick);
                }
                egui::Event::PointerGone | egui::Event::WindowFocused(false) => {
                    held = false;
                    *press = None;
                }
                _ => {}
            }
        }
        fight.map(TimelineInput::Fight).or_else(|| {
            (claimed_button || tick != current_tick || held != was_held)
                .then_some(TimelineInput::Scrub { tick, held })
        })
    }
}

/// The smallest interface scale.
const MIN_INTERFACE_SCALE: f32 = 0.53;

/// The scale the interface draws at in `size`, or the one fixed for the
/// split-screen part being drawn.
pub(crate) fn interface_scale(size: egui::Vec2, large_hud: bool) -> f32 {
    split_hud::scale_override().unwrap_or_else(|| base_interface_scale(size, large_hud))
}

/// The interface scale for a window of `size`.
fn base_interface_scale(size: egui::Vec2, large_hud: bool) -> f32 {
    let standard = (size.y / 680.)
        .min(size.x / 900.)
        .clamp(MIN_INTERFACE_SCALE, 1.7);
    if large_hud {
        // Preserve room between the side panels, captions and aiming area.
        (standard * 1.2)
            .min(size.x / 850.)
            .min(size.y / 560.)
            .max(standard)
    } else {
        standard
    }
}

/// The experimental rules the screen is describing: the match on screen, or
/// on the setup pages the rules about to be played. Presentation only: it
/// picks words and targets ("knock-offs" under Nobody dies) and never feeds
/// the simulation.
mod wording {
    use peck_session::Twists;
    use std::cell::Cell;
    thread_local! {
        static TWISTS: Cell<Twists> = const { Cell::new(Twists(0)) };
        static LEVEL: Cell<Option<u8>> = const { Cell::new(None) };
    }
    pub fn set(twists: Twists) {
        TWISTS.with(|t| t.set(twists));
    }
    /// The bots' level, if the match has bots: it sizes the speed-kills
    /// target from v58.
    pub fn set_level(level: Option<u8>) {
        LEVEL.with(|l| l.set(level));
    }
    pub fn twists() -> Twists {
        TWISTS.with(Cell::get)
    }
    pub fn knock_offs() -> bool {
        twists().nobody_dies() && !furthest()
    }
    /// Furthest run: the score is metres.
    pub fn furthest() -> bool {
        twists().furthest_run()
    }
    /// "frag", "knock-off" or "metre", and its plural.
    pub fn point(count: i32) -> &'static str {
        crate::progression::ScoreUnit::for_twists(twists()).label(count == 1)
    }
    /// Free-for-all target for `riders` under rules `version`.
    pub fn target(version: u8, riders: usize) -> i16 {
        peck_session::score_target_at(version, twists(), riders, LEVEL.with(Cell::get))
    }
    pub fn team_target(riders: usize) -> i16 {
        peck_session::team_score_target(twists(), riders)
    }
}

/// Menu fonts at the rider's menu text size (Accessibility). The riding
/// HUD and the replay viewer draw at 1: they have Larger match HUD.
mod fonts {
    use egui::{FontFamily, FontId};
    use std::cell::Cell;
    thread_local! {
        static FACTOR: Cell<f32> = const { Cell::new(1.) };
    }
    /// This frame's factor; [`super::paint`] sets it and puts it back.
    pub fn set(factor: f32) {
        FACTOR.with(|f| f.set(factor));
    }
    pub fn factor() -> f32 {
        FACTOR.with(Cell::get)
    }
    pub fn new(size: f32, family: FontFamily) -> FontId {
        FontId::new(size * factor(), family)
    }
    pub fn proportional(size: f32) -> FontId {
        new(size, FontFamily::Proportional)
    }
}

/// `draw` with the menu text size held at Largest at most: for the few
/// fixed layouts whose rows cannot hold Huge (the standings boards' 22-high
/// rows under their title).
fn held_at_largest<T>(draw: impl FnOnce() -> T) -> T {
    let page = fonts::factor();
    fonts::set(page.min(TextSize::Largest.factor()));
    let out = draw();
    fonts::set(page);
    out
}

/// A wrapped paragraph in `font` (a [`fonts`] font, at the menu text size).
/// A larger size gives back its growth until the paragraph takes no more
/// lines than at the standard size, and stands no more than half a line
/// taller, so the pages' fixed rows keep their text.
fn fit_layout(
    painter: &egui::Painter,
    text: String,
    font: FontId,
    color: Color32,
    wrap: f32,
) -> std::sync::Arc<egui::Galley> {
    let factor = fonts::factor();
    let galley = painter.layout(text.clone(), font.clone(), color, wrap);
    if factor <= 1. {
        return galley;
    }
    let standard = font.size / factor;
    let lines = |g: &egui::Galley| g.rows.len();
    let before = painter.layout(
        text.clone(),
        FontId::new(standard, font.family.clone()),
        color,
        wrap,
    );
    // No more lines, and no taller than half a standard line more: a long
    // paragraph grows less than a label.
    let (want, tallest) = (lines(&before), before.size().y + standard * 0.5);
    let mut galley = galley;
    let mut grow = factor;
    while grow > 1. && (lines(&galley) > want || galley.size().y > tallest) {
        grow = (grow - 0.03).max(1.);
        galley = painter.layout(
            text.clone(),
            FontId::new(standard * grow, font.family.clone()),
            color,
            wrap,
        );
    }
    galley
}

pub fn paint(ui: &mut Ui, m: Menu<'_>) -> Option<Choice> {
    fonts::set(if matches!(m.page, Page::Play | Page::Replay) {
        1.
    } else {
        m.settings.accessibility.text_size.factor()
    });
    let choice = paint_menu(ui, m);
    fonts::set(1.);
    choice
}

fn paint_menu(ui: &mut Ui, m: Menu<'_>) -> Option<Choice> {
    // A shutter frame is the photo: nothing over it.
    let photo = m.page == Page::Replay && m.replay.as_ref().is_some_and(|r| r.photo && r.shutter);
    let frame = notify::Frame {
        page: m.page,
        account: m.account,
        in_play: m.settings.alerts_in_play,
        large_hud: m.settings.accessibility.large_hud,
        reading: m.settings.accessibility.reading_factor(),
        reduce_motion: m.settings.accessibility.reduce_motion,
        system: m.system,
    };
    roster::set(&own_names(&m), m.seat_pings, m.scores);
    // The riding HUD reports its panels afresh each frame it draws.
    HudLoad::reset(ui.ctx());
    pad_keyboard::begin(ui.ctx(), m.settings.controller_active);
    turn_button_columns(ui.ctx());
    let ctx = ui.ctx().clone();
    let choice = paint_page_body(ui, m);
    pad_keyboard::end(&ctx);
    let notice = if photo {
        None
    } else {
        notify::layer(ui, frame)
    };
    choice.or(notice)
}

/// The room roster's names, with this player's own name on their seat when
/// the roster has none for it: their My Signet name, else the one typed in
/// Settings. A replay keeps the names its card saved.
fn own_names<'a>(m: &'a Menu<'_>) -> std::borrow::Cow<'a, std::collections::BTreeMap<u64, String>> {
    let names = &m.account.roster_names;
    let watching = m.page == Page::Replay || m.replay.is_some();
    let own = m.frame.map(|s| s.id).or(m.lobby_rider);
    let own_name = m
        .account
        .name
        .as_deref()
        .map(crate::account::clean)
        .filter(|name| !name.is_empty())
        .or_else(|| m.settings.local_name());
    match (own, own_name) {
        (Some(id), Some(name)) if !watching && !names.contains_key(&id) => {
            let mut names = names.clone();
            names.insert(id, name);
            std::borrow::Cow::Owned(names)
        }
        _ => std::borrow::Cow::Borrowed(names),
    }
}

fn paint_page_body(ui: &mut Ui, m: Menu<'_>) -> Option<Choice> {
    wording::set(match (m.page, m.frame) {
        (Page::SkirmishSelect | Page::HostSelect, _) | (_, None) => {
            let ffa = m.settings.skirmish_mode == peck_session::Mode::FreeForAll;
            m.settings.twists.with(
                peck_session::Twists::FURTHEST_RUN,
                m.settings.twists.0 & peck_session::Twists::FURTHEST_RUN != 0 && ffa,
            )
        }
        (_, Some(frame)) => frame.twists,
    });
    wording::set_level(match (m.page, m.frame) {
        (Page::HostSelect, _) => (m.settings.lan_bots > 0).then_some(m.settings.difficulty),
        (Page::SkirmishSelect, _) | (_, None) => {
            (m.settings.bots > 0).then_some(m.settings.difficulty)
        }
        (_, Some(frame)) => frame.bot_level,
    });
    let screen = ui.max_rect();
    let scale = interface_scale(
        screen.size(),
        m.page == Page::Play && m.settings.accessibility.large_hud,
    );
    #[cfg(test)]
    TEST_LAST_SCALE.with(|s| s.set(scale));
    let mut p = Panel {
        ui,
        origin: screen.min,
        scale,
    };
    let panel = |p: &Panel, x, y, w, h| {
        let rect = p.rect(x, y, w, h);
        p.ui.painter()
            .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
        rect
    };
    if m.page == Page::Replay
        && let Some(replay) = m.replay.as_ref().filter(|r| r.photo)
    {
        // The shutter frame is the picture: nothing over it.
        if replay.shutter {
            return None;
        }
        let y = screen.height() / scale - 64.;
        panel(&p, 20., y, 860., 44.);
        p.text(
            32.,
            y + 10.,
            19.,
            "PHOTO   Arrows orbit · + − zoom · Enter saves · Esc leaves",
            PAPER,
            true,
        );
        let mut choice = None;
        if chip(&mut p, [672., y + 7., 96., 30.], "Save", false) {
            choice = Some(Choice::ReplayPhotoSave);
        }
        if chip(&mut p, [776., y + 7., 96., 30.], "Leave", false) {
            choice = Some(Choice::ReplayPhoto);
        }
        if !m.status.is_empty() {
            p.text(32., y - 26., 17., m.status, PAPER, false);
        }
        return choice;
    }
    if let Some(pending) = m.pending_scene {
        let x = screen.width() / scale * 0.5 - 215.;
        let y = screen.height() / scale * 0.5 - 127.;
        p.ui.painter().rect_filled(screen, 0., INK);
        p.ui.painter().image(
            m.crest,
            p.rect(x, y, 108., 73.),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::WHITE,
        );
        p.text(x - 3., y + 89., 56., "LOADING THE ARENA", PAPER, true);
        p.ui.put(
            p.rect(x, y + 180., 23., 23.),
            egui::Spinner::new().color(MINT),
        );
        let label = if pending == Choice::Opening {
            "Skip opening"
        } else {
            "Cancel"
        };
        return p
            .button(x + 41., y + 172., 192., label, false)
            .then_some(Choice::CancelSceneLoad);
    }
    if !m.world_visible && !matches!(m.page, Page::Home | Page::FieldGuide | Page::Courses) {
        let aspect = screen.width() / screen.height();
        let source = m.menu_art.aspect_ratio();
        let half = vec2((aspect / source).min(1.), (source / aspect).min(1.)) * 0.5;
        let centre = pos2(0.5, 0.5);
        p.ui.painter().image(
            m.menu_art.id(),
            screen,
            Rect::from_min_max(centre - half, centre + half),
            Color32::from_gray(170),
        );
    }
    // Couch guests draw from their own HUD, which has no settings to read.
    hit_marks::set_hidden(p.ui.ctx(), m.settings.accessibility.hide_damage_numbers);
    // The couch guests' sights follow the same choice of reticle.
    let reticle = m.settings.accessibility.reticle;
    p.ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(split_hud::RETICLE), reticle));
    if m.page == Page::Replay {
        return replay_hud(p, screen, scale, m);
    }
    if m.page == Page::Intro {
        if p.fullscreen_button(screen, m.settings) {
            return Some(Choice::Fullscreen);
        }
        let reduced = m.settings.accessibility.reduce_motion;
        let h = screen.height() / scale;
        if reduced || m.frame.is_none_or(crate::scene::opening_title_visible) {
            let name = m.frame.filter(|_| !reduced).map(|s| {
                roster::name(s.id).unwrap_or_else(|| {
                    crate::garage::COUNCIL[peck_session::Appearance::unpack(s.own.livery).rider]
                        .name
                        .clone()
                })
            });
            // Keep the lower third clear of the feet even in a 4:3 window.
            let width = (screen.width() / scale * 0.32 - 29.).clamp(120., 341.);
            panel(&p, 29., h - 176., width, 104.);
            p.ui.painter()
                .rect_filled(p.rect(29., h - 176., 4., 104.), 0., ORANGE);
            p.text_mid_in(
                (43., h - 155., Some(width - 26.)),
                15.,
                &format!("THE COOP    /    {}", name.as_deref().unwrap_or("RACE DAY")),
                MINT,
                false,
            );
            p.text_mid_in(
                (41., h - 109., Some(width - 24.)),
                51. * (width - 24.) / 317.,
                "PECKING ORDER",
                PAPER,
                true,
            );
        }
        let skip = if m.settings.controller_active {
            "Skip opening   [A]"
        } else {
            "Skip opening   [Space]"
        };
        if p.button(42., h - 60., 238., skip, false) {
            return Some(Choice::Home);
        }
        return None;
    }
    if m.page == Page::Play
        && let Some(r) = m.reconnect
    {
        return reconnect::overlay(&mut p, screen, r);
    }
    if m.page == Page::Play && m.grid_ticks > 0 {
        if let Some(frame) = m.frame {
            let x = (screen.width() / scale - 332.) * 0.5;
            let y = screen.height() / scale * 0.19;
            panel(&p, x, y, 332., 169.);
            let centre = p.xy(x + 166., y);
            let painter = p.ui.painter();
            let display = |top: f32, size: f32, label: &str, colour| {
                painter.text(
                    pos2(centre.x, centre.y + top * scale),
                    Align2::CENTER_TOP,
                    label,
                    fonts::new(size * scale, FontFamily::Name("Display".into())),
                    colour,
                );
            };
            let seconds = m.grid_ticks.div_ceil(peck_session::HZ as u16);
            let heat_banner = format!(
                "{} SECONDS  /  SCORE AS MANY FRAGS AS YOU CAN",
                crate::cup::def(m.settings.pick()).heat_secs
            );
            display(12., 25., frame.arena.map.title(), PAPER);
            for n in 0..3 {
                painter.circle_filled(
                    centre + vec2((n as f32 - 1.) * 28., 53.) * scale,
                    5. * scale,
                    if n < seconds {
                        ORANGE
                    } else {
                        Color32::from_gray(90)
                    },
                );
            }
            display(56., 69., &seconds.to_string(), ORANGE);
            let team_banner =
                team_target(m.scores).map(|target| format!("TEAMS  /  FIRST TEAM TO {target}"));
            // The same targets the HUD counts toward once the grid goes green.
            let riders = m.scores.len().max(1 + frame.others.len());
            let target_banner = match &frame.cake {
                Some(cake) => format!(
                    "KING OF THE CAKE  /  FIRST TO {} POINTS",
                    cake.target_points()
                ),
                None => format!(
                    "FIRST TO {} {}  /  10-MINUTE LIMIT",
                    wording::target(frame.version, riders),
                    wording::point(2).to_uppercase()
                ),
            };
            display(
                134.,
                17.,
                if m.heat {
                    &heat_banner
                } else if let Some(banner) = &team_banner {
                    banner
                } else {
                    &target_banner
                },
                PAPER,
            );
        }
        return None;
    }
    if m.page == Page::Play {
        return play_hud(p, screen, scale, m);
    }
    let h = screen.height() / scale;
    let base = ((h - 640.) * 0.5).max(0.);
    if m.page == Page::Results {
        finale_banner(&p, screen, &m.finale);
        if m.finale.beat {
            return finale_beat(&mut p, screen, h, m.settings.controller_active);
        }
    }
    if m.training.offer && training::shows_offer(m.page) {
        return training::offer(&mut p, screen, &m);
    }
    if m.page == Page::Cup {
        return cup_card(&mut p, screen, base, m);
    }
    if m.page == Page::Home {
        return race_program(&mut p, screen, base, m);
    }
    if m.page == Page::FieldGuide {
        return field_guide(&mut p, screen, base, m.settings);
    }
    if m.page == Page::Courses {
        return courses_menu(&mut p, screen, base, &m);
    }
    if m.page == Page::ReplayLibrary {
        return replay_library(&mut p, screen, base, m);
    }
    if matches!(m.page, Page::SkirmishSelect | Page::HostSelect) {
        return arena_menu(&mut p, screen, base, m);
    }
    if m.page == Page::Garage {
        return garage_menu(&mut p, screen, base, m);
    }
    let width = 470.;
    // The panel arrives from the left and the standings from the right.
    let slide = if m.page == Page::Results {
        m.finale.slide
    } else {
        1.
    };
    let panel_off = (1. - slide) * (width + 60.);
    let board_off = panel_off + (1. - slide) * 340.;
    p.origin.x -= panel_off * scale;
    let points = vec![
        p.xy(0., 0.),
        p.xy(width + 53., 0.),
        p.xy(width - 25., h),
        p.xy(0., h),
    ];
    p.ui.painter()
        .add(egui::Shape::convex_polygon(points, INK, Stroke::NONE));
    p.ui.painter().line_segment(
        [p.xy(width + 53., 0.), p.xy(width - 25., h)],
        Stroke::new(scale * 4., ORANGE),
    );
    let bw = 297.;
    match m.page {
        Page::Home => unreachable!(),
        Page::Play => {}
        other => {
            let heading = match other {
                Page::Lap => "LAP COMPLETE",
                Page::TargetResults => "RANGE COMPLETE",
                Page::TrainingDone => "TRAINING",
                Page::Garage => "RIDER GARAGE",
                Page::ServiceRecord => "SERVICE RECORD",
                Page::Advanced => "GAME OPTIONS",
                Page::Accessibility => "ACCESSIBILITY",
                Page::Controls => "CONTROLS",
                Page::Pause if m.lan_role.is_some() => "LIVE MATCH",
                Page::Pause => "PAUSED",
                Page::Settings => "SETTINGS",
                Page::Join => "JOIN A ROOM",
                Page::Account => "MY SIGNET",
                Page::Contacts => "CONTACTS",
                Page::Relays => "RELAYS",
                Page::Friends => "FRIENDS",
                Page::FriendLink => "FRIEND LINK",
                Page::PlayedWith => "PLAYED WITH",
                Page::Keeps => "MY KEEPS",
                Page::Passes => "KEEP PASSES",
                Page::Waiting => "ROOM LOBBY",
                Page::Results if m.heat => "HEAT COMPLETE",
                Page::Results => "MATCH COMPLETE",
                _ => "",
            };
            p.text(40., base + 72., 56., heading, PAPER, true);
            match other {
                Page::Pause => {
                    let mut selected = None;
                    let practice = m.frame.is_some_and(|s| s.practice) && !m.target_practice;
                    let gallery = m.frame.is_some_and(|s| s.gallery.is_some());
                    if m.lan_role.is_some() {
                        let seconds = m.frame.and_then(|s| match_seconds(s.tick, m.started, None));
                        let message = match (m.connection_stalled, seconds) {
                            (true, _) => "Waiting for host updates".into(),
                            (_, Some(s)) => format!(
                                "{}:{:02} remaining  ·  Your rider stays in play",
                                s / 60,
                                s % 60
                            ),
                            _ => "Room open  ·  Waiting for a rival".into(),
                        };
                        p.text_in(
                            (40., base + 147., side_room(h, 40., base + 147.)),
                            18.,
                            &message,
                            MINT,
                            false,
                        );
                        if m.focus_pause {
                            p.text(40., base + 165., 15., "Window lost focus", PAPER, false);
                        }
                    } else if m.focus_pause {
                        p.text(
                            40.,
                            base + 147.,
                            18.,
                            "Paused when the window lost focus.",
                            MINT,
                            false,
                        );
                    }
                    // Leaving or restarting a live match needs a second press.
                    let live = !m.training.active && !m.target_practice && !practice;
                    let guests = m
                        .scores
                        .iter()
                        .filter(|e| e.id < 1001)
                        .count()
                        .saturating_sub(1);
                    let leave_again = match m.lan_role {
                        Some(LanRole::Host) if guests == 1 => "Again: ends for 1 guest",
                        Some(LanRole::Host) if guests > 1 => "Again: ends for all guests",
                        _ if m.heat || m.from_cup => "Again to forfeit the heat",
                        _ => "Again to leave the match",
                    };
                    // A course's retry sits by Resume, where it's wanted most.
                    let retry = practice.then_some(("Retry course", Choice::RetryCourse));
                    let extra = if retry.is_some() { 52. } else { 0. };
                    for (j, (label, act)) in [
                        ("Resume", Choice::Resume),
                        ("Settings", Choice::Settings),
                        (
                            if m.training.active {
                                training::leave_label(m.training)
                            } else if gallery {
                                "Leave course"
                            } else if m.target_practice {
                                "Leave range"
                            } else if m.heat || m.from_cup {
                                "Return to Cup"
                            } else if m.lan_role == Some(LanRole::Host) {
                                "Close room and leave"
                            } else if m.lan_role == Some(LanRole::Guest) {
                                "Leave match"
                            } else {
                                "Main menu"
                            },
                            if m.training.active {
                                Choice::LeaveTraining
                            } else if m.target_practice || gallery {
                                Choice::LeaveTargetPractice
                            } else if m.heat || m.from_cup {
                                Choice::CupCard
                            } else {
                                Choice::Home
                            },
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    .flat_map(|(j, item)| {
                        // Retry goes second, then the rest move down.
                        let first = (j == 1).then_some(retry).flatten();
                        first.into_iter().chain(std::iter::once(item))
                    })
                    .enumerate()
                    {
                        let y = base + 185. + j as f32 * 52.;
                        let chosen = if act == Choice::Resume {
                            p.primary_button(40., y, bw, label)
                        } else if act != Choice::Settings && act != Choice::RetryCourse && live {
                            p.confirm_button(40., y, bw, label, leave_again)
                        } else {
                            p.button(40., y, bw, label, false)
                        };
                        if chosen {
                            selected = Some(act);
                        }
                    }
                    if p.button(
                        40.,
                        base + 338. + extra,
                        bw,
                        &format!(
                            "Camera   {}    [{}]",
                            m.settings.ride_camera.label(),
                            if m.settings.controller_active {
                                "RS"
                            } else {
                                "F5"
                            }
                        ),
                        false,
                    ) {
                        selected = Some(Choice::RideCamera);
                    }
                    let mut controls_top = base + 386. + extra;
                    if m.frame.is_some_and(|s| s.gallery.is_some()) {
                        let half = (bw - 8.) * 0.5;
                        let setup = m.settings.course_setup;
                        let level = format!("Level  {}", setup.level.label());
                        if p.button(40., controls_top, half, &level, false) {
                            selected = Some(Choice::CourseLevel);
                        }
                        if p.button(48. + half, controls_top, half, setup.twist.label(), false) {
                            selected = Some(Choice::CourseTwist);
                        }
                        controls_top += 52.;
                        // Riders sharing the screen: one team, or each for themselves.
                        if m.frame
                            .and_then(|s| s.gallery.as_ref())
                            .is_some_and(peck_session::GalleryView::shared)
                        {
                            let pair = format!("Ride as  {}", setup.pair.label());
                            if p.button(40., controls_top, bw, &pair, false) {
                                selected = Some(Choice::CoursePair);
                            }
                            controls_top += 52.;
                        }
                    }
                    if m.training.objective.is_some_and(|o| o.can_skip) {
                        if p.button(40., controls_top, bw, "Skip this step", false) {
                            selected = Some(Choice::SkipTrainingStep);
                        }
                        controls_top += 52.;
                    }
                    if m.target_practice {
                        if p.button(40., controls_top, bw, "Restart range", false) {
                            selected = Some(Choice::Rematch);
                        }
                        controls_top += 52.;
                    } else if live && m.lan_role.is_none() && !m.heat && !m.from_cup {
                        // A skirmish restarts on the same arena with the same rules.
                        if p.confirm_button(
                            40.,
                            controls_top,
                            bw,
                            "Restart match",
                            "Again to restart",
                        ) {
                            selected = Some(Choice::Rematch);
                        }
                        controls_top += 52.;
                    }
                    // Peck, Use and Look are worded by their hold or toggle
                    // setting ("Hold Q", "Tap Q (toggle)"). Each is one entry;
                    // the entries flow into lines that fit the panel.
                    let keys: Vec<String> = {
                        use crate::controls::{PECK, PRIMARY_FIRE};
                        use crate::steering::LOOK_AROUND;
                        let s = &*m.settings;
                        let twists = m.frame.map_or(s.twists, |s| s.twists);
                        let arena = twists.breakaway();
                        let key = |action| s.key(action);
                        let look = s.verb(LOOK_AROUND, key(LOOK_AROUND));
                        let look_action = if arena { "Look and coast" } else { "Look" };
                        let peck = format!("{}  •  Peck / beak down", s.verb(PECK, key(PECK)));
                        let version = m.frame.map_or(peck_session::VERSION, |f| f.version);
                        let equip = format!(
                            "{}  •  Equip weapon",
                            slots(&s.weapon_slot_keys()[..weapon_slot_count(version)])
                        );
                        let gadget_control =
                            version >= CRATE_WEAPONS_VERSION && !practice && twists.breakaway();
                        let use_action = if gadget_control && s.controller_active {
                            "Use gadget / remount"
                        } else if gadget_control {
                            "Remount on foot"
                        } else if (LOADOUT_VERSION..CRATE_WEAPONS_VERSION).contains(&version)
                            && twists.breakaway()
                        {
                            "Use / swap gadget"
                        } else {
                            "Use"
                        };
                        let jump_action = if gadget_control {
                            "Hop / flap / remount"
                        } else {
                            "Hop / flap"
                        };
                        // Cruise: Run forward is a tap, so the list says so.
                        let cruise =
                            s.press(crate::controls::RUN_FORWARD) == crate::controls::Press::Cruise;
                        let mut keys = if s.controller_active {
                            let (steer, aim) = s.controller_sticks.names();
                            let drive = movement_label(twists);
                            vec![
                                if cruise {
                                    format!("{steer}  •  {drive}, full push cruises")
                                } else {
                                    format!("{steer}  •  {drive}")
                                },
                                format!("{aim}  •  Aim"),
                                format!("{}  •  Fire / charge", key(PRIMARY_FIRE)),
                                format!("{}  •  Cycle weapon", key(crate::controls::CYCLE_WEAPON)),
                                peck,
                                format!("{}  •  {use_action}", key(6)),
                                format!("{}  •  {jump_action}", key(4)),
                                format!("{}  •  Slide", key(5)),
                                format!("{look}  •  {look_action}"),
                            ]
                        } else {
                            let mut keys = vec![
                                format!(
                                    "{} {} {} {}  •  {}",
                                    key(0),
                                    key(2),
                                    key(1),
                                    key(3),
                                    movement_label(twists)
                                ),
                                "Mouse  •  Aim".to_owned(),
                            ];
                            if cruise {
                                keys.push(s.verb(crate::controls::RUN_FORWARD, key(0)));
                            }
                            keys.extend([
                                format!("{}  •  Fire / charge", key(PRIMARY_FIRE)),
                                peck,
                                format!("{}  •  {use_action}", key(6)),
                                format!("{}  •  {jump_action}", key(4)),
                                format!("{}  •  Slide", key(5)),
                            ]);
                            if !practice {
                                let wheel = if version >= LOADOUT_VERSION {
                                    " / Mouse wheel"
                                } else {
                                    ""
                                };
                                keys.push(format!(
                                    "{}{wheel}  •  Cycle weapon",
                                    key(crate::controls::CYCLE_WEAPON)
                                ));
                            }
                            keys
                        };
                        if practice {
                            keys.push(format!("{}  •  Training blast", key(11)));
                            keys.push(if s.controller_active {
                                format!("{}  •  Retry", key(9))
                            } else {
                                format!("{}  •  Retry course", key(9))
                            });
                        } else {
                            keys.push(format!("{}  •  Standings", key(15)));
                        }
                        if gadget_control && !s.controller_active {
                            keys.push(s.gadget_binding(version).map_or_else(
                                || "Bind Use gadget in Controls".to_owned(),
                                |key| format!("{key}  •  Use gadget"),
                            ));
                        }
                        keys.push(equip);
                        if !s.controller_active {
                            keys.push(format!("{look}  •  {look_action}"));
                        }
                        if arena {
                            keys.push(format!("{}  •  Recentre", key(crate::steering::RECENTRE)));
                        }
                        keys.push("F3  •  Diagnostics".to_owned());
                        keys
                    };
                    if !practice {
                        p.text(40., controls_top, 19., "RIDER CONTROLS", MINT, true);
                        // Inside the slanted panel, whose edge runs from
                        // width + 53 at the top to width - 25 at the bottom.
                        let edge = |y: f32| width + 53. - 78. * (y / h) - 12.;
                        flow_keys(&p, (40., controls_top + 29.), &keys, &edge, h - 12.);
                    }
                    let origin = p.origin;
                    if split_hud::scale_override().is_some() {
                        p.origin += split_hud::pause_cards_offset(
                            screen.size(),
                            p.ui.clip_rect().size(),
                            scale,
                        );
                    }
                    if practice {
                        // On courses the controls take the Combat basics card.
                        rider_controls_card(&p, screen, &keys);
                    }
                    // Combat basics' card (or the course's controls card)
                    // stands 272 high, or taller at a larger text size.
                    let mut basics_top = h - 272.;
                    if !practice && !m.target_practice {
                        let legacy_training = m.training.objective.is_some()
                            && m.frame.is_some_and(|s| s.version < LOADOUT_VERSION);
                        let playing = m.frame.map(|s| (s.twists, s.version));
                        let top = combat_basics(&p, screen, m.settings, playing, legacy_training);
                        basics_top = basics_top.min(top);
                    }
                    // How you went down last, until the next death.
                    let last_death = hurt::kept_death(p.ui.ctx(), 0).filter(|last| {
                        live && m
                            .frame
                            .is_some_and(|s| s.id == last.id && s.tick >= last.tick)
                    });
                    let canvas = screen.width() / scale;
                    // The week's challenges, above Combat basics, and the last
                    // death above them. A host's room card has that side.
                    if m.lan_role != Some(LanRole::Host) {
                        let w = (canvas - 520.).min(424.);
                        let week_top = basics_top - 10. - progress::week_height(&p);
                        // Clear of the fullscreen button over them.
                        let ceiling = 70. + p.line_grow(20., true);
                        let last_h = last_death
                            .as_ref()
                            .map(|last| play_hud::last_death_panel_height(&p, last, w) + 10.);
                        // Where both don't fit, the week's challenges give
                        // way to the last death: it is about this match.
                        let week = match last_h {
                            Some(h) => week_top - h >= ceiling,
                            None => true,
                        };
                        if week {
                            progress::this_week(
                                &p,
                                canvas - w - 20.,
                                week_top,
                                w,
                                m.settings,
                                m.now,
                            );
                        }
                        if let (Some(last), Some(h)) = (&last_death, last_h) {
                            let top = if week { week_top } else { basics_top } - h;
                            if top >= ceiling {
                                let at = (canvas - w - 20., top, w);
                                let id = egui::Id::new("pause last death");
                                play_hud::last_death_panel(&p, at, last, id);
                            }
                        }
                    }
                    if m.lan_role == Some(LanRole::Host) {
                        // The room's invite sits under its riders, clear of
                        // the rider controls in the column.
                        let (c, bottom) = room_riders_card(&mut p, screen, &m);
                        if c.is_some() {
                            selected = c;
                        }
                        if let Some((address, invite)) = m.invite {
                            room_invite(
                                &mut p,
                                (canvas - 304., bottom + 14.),
                                280.,
                                address,
                                invite,
                            );
                        }
                        // Last death left of the room's cards, right of the
                        // panel's top edge.
                        if let Some(last) = &last_death {
                            let w = (canvas - 304. - 16. - (width + 53. + 16.)).min(300.);
                            let h = play_hud::last_death_panel_height(&p, last, w);
                            if w >= 200. && 100. + h <= basics_top - 10. {
                                let id = egui::Id::new("pause last death");
                                let at = (canvas - 304. - 16. - w, 100., w);
                                play_hud::last_death_panel(&p, at, last, id);
                            }
                        }
                        if let Some(news) = m.room_news {
                            let canvas = screen.width() / scale;
                            room_news_plate(&p, canvas - 164., 80., news);
                        }
                    }
                    if p.fullscreen_button(screen, m.settings) {
                        selected = Some(Choice::Fullscreen);
                    }
                    p.origin = origin;
                    if selected.is_some() {
                        return selected;
                    }
                }
                Page::ServiceRecord => {
                    if let Some(choice) = service::service_record(&mut p, screen, base, m.settings)
                    {
                        return Some(choice);
                    }
                }
                Page::Advanced => {
                    if advanced_options(
                        &mut p,
                        base,
                        m.settings,
                        m.recommended_graphics,
                        (m.display_cap, m.monitors),
                        m.textures_loading,
                        m.audio_available,
                    ) {
                        return Some(Choice::ReconnectAudio);
                    }
                    if let Some(sample) = m.pad_sample
                        && p.ui
                            .data(|data| data.get_temp::<options::Tab>(options::tab_id()))
                            == Some(options::Tab::Controller)
                    {
                        stick_meter::primary(&p, m.settings.controller_sticks, sample);
                    }
                    if p.button(40., base + 606., bw, "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                }
                Page::Controls => {
                    use crate::controls::{BindingEdit, KEYS};
                    let origin = p.origin;
                    let pad_choice =
                        p.ui.scope(|ui| {
                            if m.binding.is_some() {
                                ui.disable();
                            }
                            controller_reference(
                                &mut Panel { ui, origin, scale },
                                screen,
                                base,
                                (m.pad_sample.is_some(), m.pad_binding, m.pad_note),
                                m.settings,
                            )
                        })
                        .inner;
                    if pad_choice.is_some() {
                        return pad_choice;
                    }
                    let listening = matches!(m.binding, Some(BindingEdit::Listening(_)));
                    let conflict = matches!(m.binding, Some(BindingEdit::Conflict { .. }));
                    let hint = m.binding_note.unwrap_or(if listening {
                        "Press a key or mouse button. Esc cancels."
                    } else {
                        "Select a binding to change it. Delete clears it."
                    });
                    let tint = if listening && m.binding_note.is_some() {
                        ORANGE
                    } else {
                        MINT
                    };
                    p.text_in(
                        (40., base + 143., side_room(h, 40., base + 143.)),
                        16.,
                        hint,
                        tint,
                        false,
                    );
                    p.announce(
                        p.rect(40., base + 143., 346., 22.),
                        egui::Id::new("binding instructions"),
                        hint,
                    );
                    // The bindings list's compact rows hold Largest text at
                    // most; the rest of the page takes Huge.
                    let row_height = 19.;
                    let page_factor = fonts::factor();
                    fonts::set(page_factor.min(TextSize::Largest.factor()));
                    for i in 0..KEYS.len() {
                        let action = m.settings.action_name(i);
                        let y = base + 172. + i as f32 * row_height;
                        let mid = y + row_height * 0.5;
                        let rect = p.rect(40., y, 346., row_height);
                        let response = p.ui.interact(
                            rect,
                            egui::Id::new(("binding", i)),
                            if conflict || listening || m.pad_binding.is_some() {
                                egui::Sense::hover()
                            } else {
                                egui::Sense::click()
                            },
                        );
                        let selected = m.binding == Some(BindingEdit::Listening(i));
                        if selected {
                            let label = format!("Listening for {action}");
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label)
                            });
                        } else if m.binding.is_none() {
                            let label = format!(
                                "{action}, {}{}",
                                m.settings.bindings.label(i),
                                press_note(m.settings, i)
                            );
                            accessible_button(&response, &label);
                        }
                        let focus = selected || (m.binding.is_none() && lit(&response));
                        if focus {
                            p.ui.painter().rect_filled(rect, 2., MINT);
                        } else if i % 2 == 0 {
                            p.ui.painter()
                                .rect_filled(rect, 0., Color32::from_rgb(42, 54, 58));
                        }
                        // Each piece of the row stands in its middle by its
                        // glyph box, small enough to keep clear of its edges.
                        p.text_level(
                            (47., mid, None, Some(row_height)),
                            16.,
                            action,
                            if focus { INK } else { PAPER },
                            false,
                        );
                        // The binding, and after it in the body face its
                        // note, whose brackets would stand taller than the
                        // row in the display face.
                        let ink = if focus { INK } else { MINT };
                        let note = if selected {
                            ""
                        } else {
                            press_note(m.settings, i)
                        };
                        let label = if selected {
                            "Listening…".to_owned()
                        } else {
                            m.settings.bindings.label(i).to_string()
                        };
                        let key_w = p.text_level(
                            (236., mid, None, Some(row_height)),
                            17.,
                            &label,
                            ink,
                            true,
                        );
                        if !note.is_empty() {
                            p.text_level(
                                (236. + key_w, mid, None, Some(row_height)),
                                12.,
                                note,
                                ink,
                                false,
                            );
                        }
                        if m.binding.is_none() && response.clicked() {
                            fonts::set(page_factor);
                            return Some(Choice::Bind(i));
                        }
                        if m.binding.is_none()
                            && response.has_focus()
                            && p.ui.input_mut(|input| {
                                input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                            })
                        {
                            fonts::set(page_factor);
                            return Some(Choice::ClearBinding(i));
                        }
                    }
                    fonts::set(page_factor);
                    // The footer's two buttons, as wide as the room before
                    // the gamepad card allows, so no label is cut short.
                    let footer = controls_footer();
                    let second = 48. + footer;
                    if let Some(BindingEdit::Listening(action)) = m.binding {
                        let cancel = p.button_response(40., base + 575., footer, "Cancel", true);
                        let clear =
                            p.button_response(second, base + 575., footer, "Clear binding", false);
                        return if cancel.clicked() {
                            Some(Choice::CancelBinding)
                        } else if clear.clicked() {
                            Some(Choice::ClearBinding(action))
                        } else {
                            p.ui.input(|input| {
                                binding_mouse(&input.events, [cancel.rect, clear.rect])
                                    .map(|button| Choice::BindMouse(action, button))
                            })
                        };
                    }
                    if let Some(BindingEdit::Conflict { action, other }) = m.binding {
                        p.ui.painter()
                            .rect_filled(screen, 0., Color32::from_black_alpha(156));
                        let x = screen.width() / scale * 0.5 - 224.;
                        let y = h * 0.5 - 103.;
                        let card = p.rect(x, y, 448., 206.);
                        p.ui.painter().rect_filled(card, 4., INK);
                        p.ui.painter().rect_stroke(
                            card,
                            4.,
                            Stroke::new(2. * scale, ORANGE),
                            egui::StrokeKind::Inside,
                        );
                        p.text(x + 24., y + 12., 30., "SWAP CONTROLS?", PAPER, true);
                        for (line, (receiver, source)) in
                            [(action, other), (other, action)].into_iter().enumerate()
                        {
                            let row = y + 63. + line as f32 * 31.;
                            p.text(
                                x + 26.,
                                row,
                                19.,
                                m.settings.action_name(receiver),
                                PAPER,
                                false,
                            );
                            p.text(
                                x + 282.,
                                row,
                                22.,
                                m.settings.bindings.label(source),
                                MINT,
                                true,
                            );
                        }
                        let swap = p.button(x + 24., y + 142., 195., "Swap   [Enter]", true);
                        let cancel = p.button(x + 229., y + 142., 195., "Cancel   [Esc]", false);
                        return if cancel {
                            Some(Choice::CancelBindingSwap)
                        } else if swap || p.ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                            Some(Choice::SwapBindings)
                        } else {
                            None
                        };
                    }
                    if p.button(40., base + 575., footer, "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                    if p.button(second, base + 575., footer, "Keyboard defaults", false) {
                        return Some(Choice::RestoreKeyboardDefaults);
                    }
                    return None;
                }
                Page::Accessibility => {
                    return accessibility_menu(&mut p, screen, base, &mut m.settings.accessibility);
                }
                Page::Settings => {
                    if p.fullscreen_button(screen, m.settings) {
                        return Some(Choice::Fullscreen);
                    }
                    // Under the heading: which build this is.
                    let version = version_row();
                    p.text(40., base + 138., 14., &version, PAPER, false);
                    p.announce(
                        p.rect(40., base + 138., bw, 20.),
                        egui::Id::new("settings version"),
                        &version,
                    );
                    use widgets::{ON_INK, percent, slider_at};
                    type Row<'a> = (
                        &'a str,
                        &'a mut f32,
                        f32,
                        f32,
                        f64,
                        Box<dyn Fn(f64) -> String>,
                    );
                    let sliders: [Row<'_>; 3] = [
                        (
                            "Field of view",
                            &mut m.settings.fov,
                            55.,
                            105.,
                            1.,
                            Box::new(|v| format!("{v:.0}°")),
                        ),
                        (
                            "Mouse sensitivity",
                            &mut m.settings.sensitivity,
                            0.2,
                            3.,
                            0.05,
                            Box::new(|v| format!("{v:.2}×")),
                        ),
                        (
                            "Master volume",
                            &mut m.settings.master_volume,
                            0.,
                            1.,
                            0.01,
                            Box::new(percent("Muted")),
                        ),
                    ];
                    for (k, (name, value, min, max, step, format)) in
                        sliders.into_iter().enumerate()
                    {
                        let y = base + 175. + k as f32 * 64.;
                        slider_at(
                            &mut p,
                            [40., y, 305.],
                            name,
                            true,
                            value,
                            min..=max,
                            step,
                            format,
                            &ON_INK,
                        );
                    }
                    rider_name_field(&mut p, (base + 367., h), m.settings, m.account);
                    if p.button(40., base + 426., 166., "Game options", false) {
                        return Some(Choice::Advanced);
                    }
                    if p.button(215., base + 426., 122., "Relays", false) {
                        return Some(Choice::Relays);
                    }
                    if p.button(40., base + 473., 122., "Controls", false) {
                        return Some(Choice::Controls);
                    }
                    if p.button(171., base + 473., 166., "Accessibility", false) {
                        return Some(Choice::Accessibility);
                    }
                    if p.button(40., base + 570., bw, "Save and return", true) {
                        return Some(Choice::Back);
                    }
                    let opening_w = if m.frame.is_none() { 171. } else { bw };
                    if m.frame.is_none()
                        && p.button(40., base + 525., opening_w, "Watch opening", false)
                    {
                        return Some(Choice::Opening);
                    }
                    if m.frame.is_none() {
                        let who = match &m.account.name {
                            Some(name) => format!("My Signet: {}", crate::account::clean(name)),
                            None => "My Signet: not signed in".to_owned(),
                        };
                        p.text(40., base + 621., 14., &who, MINT, false);
                        if p.button(220., base + 525., 140., "My Signet", false) {
                            return Some(Choice::Account);
                        }
                    }
                }
                Page::Account => {
                    return account::account_menu(&mut p, screen, base, m.account, m.bunker_input);
                }
                Page::Contacts => return account::contacts_menu(&mut p, screen, base, m.account),
                Page::Relays => {
                    return relays::relays_menu(&mut p, screen, base, m.relay_view, m.relay_input);
                }
                Page::Friends => {
                    return friends::friends_menu(&mut p, screen, base, m.account, m.address);
                }
                Page::FriendLink => return friends::friend_link_menu(&mut p, base, m.account),
                Page::PlayedWith => return friends::played_menu(&mut p, screen, base, m.account),
                Page::Keeps => {
                    return friends::keeps_menu(&mut p, screen, base, m.account, m.address);
                }
                Page::Passes => return friends::passes_menu(&mut p, screen, base, m.account),
                Page::Join => {
                    if let Some(c) = friends::friends_rooms(&mut p, screen, base, m.account) {
                        return Some(c);
                    }
                    // The link to a room dropped: back to the same seat while it is held.
                    let list_top = if let Some(left) = m.rejoin {
                        let line = format!("Link to the room lost · Rejoin within {left} s");
                        p.announce(
                            p.rect(40., base + 151., bw, 20.),
                            egui::Id::new("rejoin offer"),
                            // Said once, not every second of the countdown.
                            "The link to the room was lost. Rejoin while the host holds your seat.",
                        );
                        p.text(40., base + 151., 16., &line, ORANGE, false);
                        if p.primary_button(40., base + 176., bw, "Rejoin") {
                            return Some(Choice::Rejoin);
                        }
                        p.ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(500));
                        base + 229.
                    } else {
                        base + 151.
                    };
                    if let Some(c) =
                        public_rooms::join_public(&mut p, screen, base, &m.account.social.public)
                    {
                        return Some(c);
                    }
                    if m.rooms.is_empty() {
                        p.text(
                            40.,
                            list_top + 11.,
                            17.,
                            if m.searching {
                                "Searching for local rooms…"
                            } else {
                                "Room discovery unavailable"
                            },
                            MINT,
                            false,
                        );
                        // Nothing heard for a while: say why that may be.
                        if m.searching && m.rejoin.is_none() && m.search_secs >= JOIN_HELP_SECONDS {
                            join_help(&mut p, list_top + 36., base + 298.);
                        } else if m.searching {
                            p.ui.ctx()
                                .request_repaint_after(std::time::Duration::from_secs(1));
                        }
                    } else {
                        let rect = p.rect(40., list_top, 357., base + 284. - list_top);
                        let mut list = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
                        let mut chosen = None;
                        egui::ScrollArea::vertical().max_height(rect.height()).show(
                            &mut list,
                            |u| {
                                for room in m.rooms {
                                    let full = room.player_count >= room.max_players;
                                    let label = format!(
                                        "{}     {} / {}     {}{}",
                                        room.name,
                                        room.player_count,
                                        room.max_players,
                                        room.code,
                                        if full { "    Full" } else { "" }
                                    );
                                    let control = widgets::row_button(
                                        u,
                                        scale,
                                        Some(342.),
                                        &label,
                                        &label,
                                        (!full, false),
                                    );
                                    if control.clicked() {
                                        chosen = Some(Choice::Room(room.addr));
                                    }
                                }
                            },
                        );
                        if chosen.is_some() {
                            return chosen;
                        }
                    }
                    p.text(40., base + 304., 19., "ROOM CODE OR INVITE", PAPER, true);
                    p.text_in(
                        (40., base + 341., side_room(h, 40., base + 341.)),
                        15.,
                        "Type a room code, or paste a pass link or LAN invite.",
                        PAPER,
                        false,
                    );
                    let invite = p.ui.put(
                        p.rect(40., base + 373., 330., 34.),
                        egui::TextEdit::singleline(m.address)
                            .hint_text("KMT RWX, or address and token"),
                    );
                    let left = invite.lost_focus();
                    let done = pad_keyboard::attach(
                        &mut p,
                        &invite,
                        m.address,
                        pad_keyboard::Field::code("ROOM CODE OR INVITE"),
                    );
                    accessible_name(invite, "Room code or invite");
                    let typed_code = peck_session::room_code(m.address).is_some();
                    let join = if typed_code {
                        "Join by code"
                    } else if crate::keeps::pass_in_text(m.address).is_some() {
                        "Join with pass"
                    } else {
                        "Join with invite"
                    };
                    let entered = (done || left && p.ui.input(|i| i.key_pressed(egui::Key::Enter)))
                        && !m.address.trim().is_empty();
                    if p.button(40., base + 431., bw, join, true) || entered {
                        return Some(Choice::Address);
                    }
                    if p.button(40., base + 528., 145., "Relays", false) {
                        return Some(Choice::Relays);
                    }
                    if p.button(192., base + 528., 145., "My Keeps", false) {
                        return Some(Choice::Keeps);
                    }
                    if p.button(40., base + 578., bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                }
                Page::Waiting => {
                    let hosting = m.lan_role == Some(LanRole::Host);
                    // The host sets the next match here until the countdown.
                    let editing = hosting
                        && !m.account.picker
                        && m.lobby.is_some_and(|lobby| lobby.countdown.is_none());
                    let rules_open_id = egui::Id::new("lobby house rules open");
                    let rules_open = editing
                        && p.ui
                            .data(|data| data.get_temp::<bool>(rules_open_id).unwrap_or(false));
                    if let Some(lobby) = m.lobby {
                        if m.account.picker
                            && let Some(code) = m.room_code
                        {
                            if let Some(c) =
                                account::lobby_picker(&mut p, screen, base, m.account, code)
                            {
                                return Some(c);
                            }
                        } else {
                            let (bottom, removed) = room_roster(
                                &mut p,
                                screen,
                                base,
                                &lobby.riders,
                                m.lobby_rider,
                                if hosting { m.removable } else { &[] },
                            );
                            if removed.is_some() {
                                return removed;
                            }
                            let left = screen.width() / p.scale - 304.;
                            let room = h - 14. - (bottom + 10.);
                            if let (_, Some(c)) =
                                friends::met_card(&mut p, left, bottom + 10., 280., room, m.account)
                            {
                                return Some(c);
                            }
                        }
                        p.announce(
                            p.rect(40., base + 151., bw, 92.),
                            egui::Id::new("lobby occupancy"),
                            &format!(
                                "{}, {} of {} riders",
                                lobby.arena.title(),
                                lobby.riders.len(),
                                lobby.seats
                            ),
                        );
                        if editing {
                            arena::lobby_arena(&mut p, base + 149., bw, m.settings);
                        } else {
                            held_at_largest(|| {
                                p.text(40., base + 151., 27., lobby.arena.title(), MINT, true)
                            });
                        }
                        // The count already stands large: it holds Largest
                        // text at most, clear of the rules line under it.
                        held_at_largest(|| {
                            p.text_mid(
                                40.,
                                base + 214.,
                                37.,
                                &format!("{} / {} riders", lobby.riders.len(), lobby.seats),
                                PAPER,
                                true,
                            )
                        });
                        if editing {
                            let s = &m.settings;
                            let label = arena::room_rules_label(
                                s.lan_mode,
                                s.twists,
                                s.lan_bots,
                                s.difficulty,
                                s.room_rotation,
                            );
                            let id = egui::Id::new("lobby house rules");
                            if p.small_button(id, 40., base + 238., bw, &label, rules_open)
                                .clicked()
                            {
                                p.ui.data_mut(|data| data.insert_temp(rules_open_id, !rules_open));
                            }
                        } else {
                            lobby_rules_line(&mut p, base + 240., bw, lobby, m.room_rules);
                        }
                        if rules_open {
                            arena::lobby_rules_panel(&mut p, base + 274., bw, 214., m.settings);
                        } else if let Some(seconds) = lobby.countdown {
                            let unit = if seconds == 1 { "second" } else { "seconds" };
                            p.announce(
                                p.rect(40., base + 272., bw, 45.),
                                egui::Id::new("lobby countdown"),
                                &format!("Starting in {seconds} {unit}"),
                            );
                            p.text(
                                40.,
                                base + 272.,
                                41.,
                                &format!("Starting in {seconds}"),
                                ORANGE,
                                true,
                            );
                        } else if hosting
                            && !lobby.riders.is_empty()
                            && lobby.riders.len() + usize::from(lobby.bots) >= 2
                        {
                            if p.primary_button(40., base + 269., bw, "Start match") {
                                return Some(Choice::StartGrid);
                            }
                        } else {
                            let hint = if hosting {
                                "The match opens with a second rider, or add bots."
                            } else {
                                "Waiting for the host to start."
                            };
                            p.text(40., base + 279., 17., hint, PAPER, false);
                        }
                    } else {
                        let progress = if hosting {
                            "Opening the room…"
                        } else {
                            "Connecting to the room…"
                        };
                        p.announce(
                            p.rect(40., base + 168., bw, 28.),
                            egui::Id::new("lobby progress"),
                            progress,
                        );
                        p.text(40., base + 168., 18., progress, MINT, false);
                    }
                    if rules_open {
                        if p.button(40., base + 497., bw, "Done", true) {
                            p.ui.data_mut(|data| data.insert_temp(rules_open_id, false));
                        }
                        return None;
                    }
                    if let Some(code) = m.room_code {
                        room_code_card(&p, base + 318., code, m.relays);
                    }
                    if let Some((address, invite)) = m.invite {
                        room_invite(&mut p, (40., base + 376.), bw, address, invite);
                    }
                    if hosting {
                        let half = (bw - 8.) / 2.;
                        // Friends are invited to an internet room's code.
                        let invite = m.account.name.is_some() && m.room_code.is_some();
                        if invite {
                            let label = if m.account.picker { "Roster" } else { "Invite" };
                            if p.button(40., base + 446., half, label, false) {
                                return Some(Choice::InvitePicker);
                            }
                        }
                        let ctx = p.ui.ctx().clone();
                        let id = egui::Id::new("lobby pass copied");
                        let now = ctx.input(|i| i.time);
                        let copied = ctx
                            .data(|d| d.get_temp::<f64>(id))
                            .is_some_and(|at| now - at < 2.);
                        let (x, w, label) = match (invite, copied) {
                            (true, false) => (48. + half, half, "Guest pass"),
                            (true, true) => (48. + half, half, "Copied"),
                            (false, false) => (40., bw, "Copy a guest pass"),
                            (false, true) => (40., bw, "Guest pass copied"),
                        };
                        if p.button(x, base + 446., w, label, false) {
                            ctx.data_mut(|d| d.insert_temp(id, now));
                            return Some(Choice::LobbyGuestPass);
                        }
                    }
                    if let Some(notice) = m
                        .account
                        .notice
                        .as_deref()
                        .filter(|_| hosting && m.account.picker)
                    {
                        p.text(40., base + 545., 14., notice, ORANGE, false);
                    } else if let Some(news) = m.room_news.filter(|_| hosting) {
                        room_news_plate(&p, 40. + bw / 2., base + 553., news);
                    } else if hosting {
                        let line = if m.settings.lan_online {
                            "Passes work in this room from anywhere."
                        } else {
                            "Passes work in this LAN room for riders on this network."
                        };
                        p.text_in((40., base + 545., 400.), 14., line, MINT, false);
                    }
                    if hosting
                        && let Some(c) = public_rooms::lobby_listing(
                            &mut p,
                            base + 566.,
                            &m.account.social.public,
                        )
                    {
                        return Some(c);
                    }
                    let back = if hosting {
                        "Close room"
                    } else if m.lobby.is_some() {
                        "Leave lobby"
                    } else {
                        "Cancel"
                    };
                    // The host can see and cancel its passes.
                    let passes = hosting;
                    let back_w = if passes { (bw - 8.) / 2. } else { bw };
                    if passes && p.button(48. + back_w, base + 497., back_w, "Passes", false) {
                        return Some(Choice::Passes);
                    }
                    if p.button(40., base + 497., back_w, back, false) {
                        return Some(if hosting {
                            Choice::Home
                        } else {
                            Choice::Browse
                        });
                    }
                }
                Page::TargetResults => {
                    let s = m.frame?;
                    let seconds = |ticks| f64::from(ticks) / f64::from(peck_session::HZ);
                    let time = format!("{:.2} seconds", seconds(s.tick));
                    p.text(40., base + 170., 26., "ALL TARGETS CLEARED", MINT, true);
                    // Each line keeps a line height under the one above at
                    // the menu text size, and the buttons under them.
                    let g1 = p.line_grow(26., true);
                    let g2 = g1 + p.line_grow(39., true);
                    let g3 = g2 + p.line_grow(17., false);
                    let g4 = g3 + p.line_grow(17., true);
                    p.text(40., base + 212. + g1, 39., &time, PAPER, true);
                    let unit = if m.range_shots == 1 {
                        "attack"
                    } else {
                        "attacks"
                    };
                    let attacks = format!("{} {unit}", m.range_shots);
                    p.text(41., base + 261. + g2, 17., &attacks, PAPER, false);
                    let (comparison, color) = match m.previous_range_best {
                        0 => ("First personal best".into(), MINT),
                        previous if s.tick < previous => (
                            format!("Personal best · {:.2} s faster", seconds(previous - s.tick)),
                            MINT,
                        ),
                        previous if s.tick == previous => ("Personal best matched".into(), MINT),
                        previous => (format!("Personal best {:.2} s", seconds(previous)), PAPER),
                    };
                    p.text(41., base + 286. + g3, 17., &comparison, color, true);
                    p.announce(
                        p.rect(40., base + 170., bw, 139. + g4),
                        egui::Id::new("range result"),
                        &format!("All targets cleared in {time}. {attacks}. {comparison}."),
                    );
                    if let Some(report) = m.award.filter(|r| r.course.is_some()) {
                        let left = screen.width() / scale - progress::CARD_WIDTH - 22.;
                        progress::xp_card(
                            &p,
                            left,
                            base + 132.,
                            h - 14. - (base + 132.),
                            report,
                            &m.settings.progress,
                            m.xp_seconds,
                            m.settings.accessibility.reduce_motion,
                        );
                    }
                    if p.primary_button(40., base + 322. + g4, bw, "Try again") {
                        return Some(Choice::TargetPractice);
                    }
                    if p.button(40., base + 377. + g4, bw, "Courses", false) {
                        return Some(Choice::LeaveTargetPractice);
                    }
                }
                Page::Lap => {
                    let s = m.frame?;
                    let (heading, comparison) = m.prior_course_best.finish(s.trial.best);
                    let time = f64::from(s.trial.best) / f64::from(peck_session::HZ);
                    p.text(40., base + 168., 24., heading, MINT, true);
                    p.text(40., base + 213., 50., &format!("{time:.2} s"), PAPER, true);
                    p.text(40., base + 279., 18., &comparison, PAPER, false);
                    p.announce(
                        p.rect(40., base + 168., bw, 136.),
                        egui::Id::new("course result"),
                        &format!("Course completed in {time:.2} seconds. {heading}. {comparison}."),
                    );
                    if let Some(times) = s.trial.splits {
                        let best = m.prior_course_best.splits;
                        let width = if best.is_some() { 348. } else { 258. };
                        let x = screen.width() / scale - width - 22.;
                        p.ui.painter()
                            .rect_filled(p.rect(x, base + 132., width, 313.), 3., INK);
                        p.text(x + 14., base + 145., 21., "SECTOR TIMES", MINT, true);
                        if best.is_some() {
                            p.text(x + 250., base + 150., 14., "VS BEST", PAPER, true);
                        }
                        for (i, (_, _, name)) in GATES.iter().enumerate() {
                            let y = base + 185. + i as f32 * 34.;
                            let sector = sector_ticks(&times, i);
                            let time = f64::from(sector) / f64::from(peck_session::HZ);
                            p.text(x + 14., y, 16., name, PAPER, true);
                            p.text(x + 163., y, 16., &format!("{time:.2} s"), PAPER, false);
                            let comparison = best.map_or_else(String::new, |reference| {
                                let delta =
                                    i64::from(sector) - i64::from(sector_ticks(&reference, i));
                                let amount =
                                    delta.unsigned_abs() as f64 / f64::from(peck_session::HZ);
                                let (label, color, difference) = match delta.cmp(&0) {
                                    std::cmp::Ordering::Less => (
                                        format!("−{amount:.2} s"),
                                        MINT,
                                        format!("{amount:.2} seconds faster"),
                                    ),
                                    std::cmp::Ordering::Greater => (
                                        format!("+{amount:.2} s"),
                                        ORANGE,
                                        format!("{amount:.2} seconds slower"),
                                    ),
                                    std::cmp::Ordering::Equal => {
                                        ("Even".into(), PAPER, "Equal to the best sector".into())
                                    }
                                };
                                p.text(x + 250., y, 16., &label, color, false);
                                format!(". {difference}")
                            });
                            p.accessible_label(
                                p.rect(x + 14., y, width - 28., 26.),
                                egui::Id::new(("course sector", i)),
                                &format!("{name}, {time:.2} seconds{comparison}"),
                            );
                        }
                    }
                    if let Some(report) = m.award.filter(|r| r.course.is_some()) {
                        let left = screen.width() / scale - progress::CARD_WIDTH - 22.;
                        let top = if s.trial.splits.is_some() {
                            base + 455.
                        } else {
                            base + 132.
                        };
                        progress::xp_card(
                            &p,
                            left,
                            top,
                            h - 10. - top,
                            report,
                            &m.settings.progress,
                            m.xp_seconds,
                            m.settings.accessibility.reduce_motion,
                        );
                    }
                    if p.primary_button(40., base + 338., bw, "Enter the Cup programme") {
                        return Some(Choice::CupCard);
                    }
                    if p.button(40., base + 397., bw, "Ride another lap", false) {
                        return Some(Choice::Practice);
                    }
                    if p.button(40., base + 454., bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                }
                Page::Results if m.heat => {
                    let id = m.settings.pick();
                    let def = crate::cup::def(id);
                    let cup = m.settings.cup_at(id);
                    let stage = cup.stage();
                    let total = cup.total();
                    let tiers = def.tiers(total);
                    let behind = cup.behind_pace(def);
                    let medal_line = if tiers == 0 {
                        "No medal yet".to_owned()
                    } else {
                        format!("{} medal", crate::cup::TIERS[tiers - 1])
                    };
                    let outcome = if tiers == 3 {
                        format!("{medal_line}   /   Gold secured")
                    } else {
                        format!("{medal_line}   /   {}", def.target(total))
                    };
                    let note = if stage == 3 && tiers == 0 {
                        "No medal. Retry the heat or the whole Cup.".to_owned()
                    } else if stage == 3 && id < 2 {
                        format!("{} is open.", crate::cup::def(id + 1).name)
                    } else if behind {
                        format!("Bronze pace is {}. Retry to catch up.", def.pace(stage))
                    } else {
                        String::new()
                    };
                    p.text(
                        40.,
                        base + 140.,
                        15.,
                        &format!("{}   /   Heat {} of 3", def.name, stage.max(1)),
                        MINT,
                        true,
                    );
                    let mut heard = String::new();
                    if let Some(last) = stage.checked_sub(1).and_then(|i| cup.heats[i]) {
                        let venue = def.arenas[stage - 1].title();
                        let peak = f32::from(last.peak_tenths) * 0.1;
                        p.text(40., base + 164., 24., venue, PAPER, true);
                        p.text(
                            40.,
                            base + 213.,
                            53.,
                            &format!("{} FRAGS", last.frags),
                            PAPER,
                            true,
                        );
                        let standing = last.standing.map(|standing| standing.label());
                        if let Some(standing) = &standing {
                            p.text(41., base + 192., 16., standing, PAPER, false);
                        }
                        p.text(
                            41.,
                            base + 266.,
                            17.,
                            &format!("Peak speed  {peak:.1} m/s     Cup total  {total}"),
                            PAPER,
                            false,
                        );
                        let placing =
                            standing.map_or_else(String::new, |label| format!(" {label}."));
                        heard = format!(
                            "{venue} heat completed.{placing} {}. Peak speed {peak:.1} metres per second. Cup total {total}. ",
                            frag_count(last.frags)
                        );
                    }
                    // Cup total against the three medal bars.
                    let track = p.rect(40., base + 297., 309., 8.);
                    let gold = f32::from(def.bars[2]);
                    {
                        let painter = p.ui.painter();
                        painter.rect_filled(track, 2., Color32::from_gray(84));
                        painter.rect_filled(
                            Rect::from_min_size(
                                track.min,
                                vec2(
                                    track.width() * f32::from(total).min(gold) / gold,
                                    track.height(),
                                ),
                            ),
                            2.,
                            if tiers > 0 { MINT } else { ORANGE },
                        );
                    }
                    for (tier, bar) in def.bars.into_iter().enumerate() {
                        let x = 40. + 309. * f32::from(bar) / gold;
                        let marker = p.xy(x, base + 293.).x;
                        p.ui.painter().line_segment(
                            [
                                pos2(marker, track.top() - 2. * p.scale),
                                pos2(marker, track.bottom() + 2. * p.scale),
                            ],
                            Stroke::new(1.5 * p.scale, PAPER),
                        );
                        let label = format!("{} {bar}", &crate::cup::TIERS[tier][..1]);
                        p.text(
                            (x - if tier == 2 { 22. } else { 6. }).max(40.),
                            base + 308.,
                            11.,
                            &label,
                            PAPER,
                            false,
                        );
                    }
                    p.text(41., base + 326., 17., &outcome, MINT, true);
                    if !note.is_empty() {
                        p.text(
                            41.,
                            base + 349.,
                            14.,
                            &note,
                            if behind || (stage == 3 && tiers == 0) {
                                ORANGE
                            } else {
                                PAPER
                            },
                            false,
                        );
                    }
                    let mut y = base + 372.;
                    let mut reward_note = String::new();
                    let medals = m
                        .frame
                        .map_or_else(Vec::new, |s| medal_items(m.kills, s.id));
                    // A new reward banner takes this room at the minimum window size.
                    if !medals.is_empty() && m.cup_rewards == 0 {
                        medal_list(&p, 41., y - 4., 309., 50., &medals);
                        reward_note = format!("Frag medals: {}. ", medals.join(", "));
                        y += 48.;
                    }
                    if m.cup_rewards != 0 {
                        let names = crate::cup::reward_names(m.cup_rewards).join(", ");
                        let banner = p.rect(40., y, 309., 54.);
                        p.ui.painter().rect_filled(banner, 2., ORANGE);
                        let heading = if m.cup_rewards.count_ones() > 1 {
                            "NEW REWARDS"
                        } else {
                            "NEW REWARD"
                        };
                        p.text(50., y + 3., 16., heading, INK, true);
                        p.text(50., y + 21., 15., &names, INK, true);
                        p.text(
                            50.,
                            y + 38.,
                            11.,
                            "Find them in Rider garage, Rewards",
                            INK,
                            false,
                        );
                        reward_note.push_str(&format!(
                            "{heading}. {names}. Find them in Rider garage, Rewards. "
                        ));
                        y += 62.;
                    }
                    p.announce(
                        p.rect(40., base + 140., bw, 230.),
                        egui::Id::new("cup heat result"),
                        &format!(
                            "{}. Heat {} of 3. {heard}{outcome}. {note} {reward_note}",
                            def.name,
                            stage.max(1)
                        ),
                    );
                    if let Some(s) = m.frame {
                        let left = screen.width() / scale - 339. + board_off;
                        let bottom = held_at_largest(|| {
                            standings_board(
                                &p,
                                left,
                                base + 128.,
                                8,
                                m.scores,
                                m.kills,
                                s.id,
                                "HEAT STANDINGS",
                                false,
                            )
                        });
                        if let Some(report) = m.award {
                            progress::xp_card(
                                &p,
                                left,
                                bottom + 10.,
                                h - 14. - (bottom + 10.),
                                report,
                                &m.settings.progress,
                                m.xp_seconds,
                                m.settings.accessibility.reduce_motion,
                            );
                        }
                    }
                    let mut actions: Vec<(&str, Choice)> = Vec::new();
                    if stage == 3 && tiers == 0 {
                        actions.push(("Retry heat", Choice::RetryHeat));
                        actions.push(("Retry Cup", Choice::Heat));
                        actions.push(("Cup programme", Choice::CupCard));
                    } else if stage == 3 {
                        actions.push(("See Cup results", Choice::CupCard));
                        actions.push(("Retry heat", Choice::RetryHeat));
                    } else if behind {
                        actions.push(("Retry heat", Choice::RetryHeat));
                        actions.push(("Next heat", Choice::Heat));
                        actions.push(("Cup programme", Choice::CupCard));
                    } else {
                        actions.push(("Next heat", Choice::Heat));
                        actions.push(("Retry heat", Choice::RetryHeat));
                        actions.push(("Cup programme", Choice::CupCard));
                    }
                    if m.replay_available {
                        actions.push(("Watch this heat", Choice::Replay));
                    }
                    for (i, (label, choice)) in actions.into_iter().enumerate() {
                        let y = y + i as f32 * 46.;
                        let hit = if i == 0 {
                            p.primary_button(40., y, bw, label)
                        } else {
                            p.button(40., y, bw, label, false)
                        };
                        if hit {
                            return Some(choice);
                        }
                    }
                }
                Page::Results => {
                    let medals = m
                        .frame
                        .filter(|s| cake_hud::result(m.scores, s).is_some())
                        .map_or_else(Vec::new, |s| medal_items(m.kills, s.id));
                    // The medal list takes room above the buttons when there is one.
                    let mut shift = if medals.is_empty() { 0. } else { 44. };
                    // Each line of the result keeps a line height under the
                    // one above at the menu text size; what follows them
                    // moves down as far.
                    let g1 = p.line_grow(18., false);
                    let g2 = g1 + p.line_grow(35., true);
                    let g3 = g2 + p.line_grow(19., false);
                    // The right column: standings, then the XP card, then
                    // free room the met card can take.
                    let right_x = screen.width() / scale - 339. + board_off;
                    let mut right_top = base + 128.;
                    if let Some(s) = m.frame
                        && let Some(result) = cake_hud::result(m.scores, s)
                    {
                        p.text(
                            40.,
                            base + 138.,
                            18.,
                            &format!("{}   ·   {}", s.arena.map.title(), result.reason),
                            PAPER,
                            false,
                        );
                        if let Some(team) = result.team {
                            team_glyph(
                                p.ui.painter(),
                                p.xy(54., base + 194. + g1),
                                26. * scale,
                                team,
                            );
                            p.text(
                                76.,
                                base + 172. + g1,
                                35.,
                                &result.headline,
                                team_ink(team),
                                true,
                            );
                        } else {
                            p.text(40., base + 172. + g1, 35., &result.headline, MINT, true);
                        }
                        p.text(40., base + 222. + g2, 19., &result.placement, PAPER, false);
                        if let Some(detail) = &result.detail {
                            p.text(40., base + 252. + g3, 18., detail, PAPER, false);
                        }
                        // Furthest run: your longest run and flight, and
                        // time in the saddle.
                        let run_line = s.furthest.as_ref().map(run_hud::result_line);
                        let below_detail = if result.detail.is_some() {
                            base + 280. + g3 + p.line_grow(18., false)
                        } else {
                            base + 254. + g3
                        };
                        shift +=
                            below_detail - base - if result.detail.is_some() { 280. } else { 254. };
                        if let Some(line) = &run_line {
                            p.text(40., below_detail - 2., 15., line, MINT, false);
                        }
                        if !medals.is_empty() {
                            let y = below_detail
                                + if run_line.is_some() {
                                    24. + p.line_grow(15., false)
                                } else {
                                    0.
                                };
                            medal_list(&p, 40., y, bw, base + 334. + shift - y, &medals);
                        }
                        let medals = if medals.is_empty() {
                            String::new()
                        } else {
                            format!(" Frag medals: {}.", medals.join(", "))
                        };
                        let detail = result
                            .detail
                            .into_iter()
                            .chain(run_line)
                            .map(|text| format!(" {text}."))
                            .collect::<String>();
                        p.announce(
                            p.rect(40., base + 138., bw, 136. + g3),
                            egui::Id::new("match result"),
                            &format!(
                                "{}. {}. {}. {}.{detail}{medals}",
                                s.arena.map.title(),
                                result.reason,
                                result.headline,
                                result.placement
                            ),
                        );
                        let left = screen.width() / scale - 339. + board_off;
                        // The XP card takes the room under the standings.
                        let award_room = if m.award.is_some() {
                            progress::CARD_RESERVE + 44.
                        } else {
                            0.
                        };
                        // The board stands taller at a larger text size.
                        let under = held_at_largest(|| board_drop(&p).1);
                        let capacity = (((h
                            - base
                            - 269.
                            - under
                            - award_room
                            // The match card's lines past the first.
                            - (match_line_height(
                                &p,
                                match_lines(m.scores, m.kills, s.id).len().max(1),
                            ) - match_line_height(&p, 1)))
                            / 22.) as usize)
                            .max(2);
                        let bottom = held_at_largest(|| {
                            cake_hud::standings(
                                &p,
                                left,
                                base + 128.,
                                capacity,
                                m.scores,
                                m.kills,
                                s,
                                "FINAL STANDINGS",
                                false,
                            )
                        });
                        // Above the notices waiting at the column's foot.
                        let floor = (h - 14.).min(h - notify::results_rows_height(m.account));
                        // The match card gives way to the XP card under it.
                        let mut most = 3;
                        if let Some(report) = m.award {
                            let room =
                                floor - 10. - progress::xp_card_want(&p, report) - (bottom + 6.);
                            while most > 1 && match_line_height(&p, most) > room {
                                most -= 1;
                            }
                        }
                        let bottom =
                            match_line(&p, left, bottom + 6., m.scores, m.kills, s.id, most);
                        right_top = bottom + 10.;
                        if let Some(report) = m.award {
                            right_top = progress::xp_card(
                                &p,
                                left,
                                bottom + 10.,
                                floor - (bottom + 10.),
                                report,
                                &m.settings.progress,
                                m.xp_seconds,
                                m.settings.accessibility.reduce_motion,
                            ) + 10.;
                        }
                    }
                    let (again, action) = match m.lan_role {
                        Some(LanRole::Guest) => ("Find another room", Choice::Browse),
                        Some(LanRole::Host) | None => ("Rematch", Choice::Rematch),
                    };
                    if m.lan_role == Some(LanRole::Guest) {
                        let note = if !m.status.is_empty() {
                            m.status
                        } else if let Some(saved) = &m.account.social.keep_saved {
                            saved
                        } else {
                            "Waiting for the host… stay here for their rematch."
                        };
                        p.text(40., base + 312. + shift, 15., note, MINT, false);
                    } else if let Some(line) = m.next_ride {
                        p.text(40., base + 312. + shift, 15., line, MINT, false);
                        p.announce(
                            p.rect(40., base + 304. + shift, bw, 24.),
                            egui::Id::new("next ride"),
                            line,
                        );
                    }
                    if p.primary_button(40., base + 338. + shift, bw, again) {
                        return Some(action);
                    }
                    // The next match's bots and arena, under Rematch; what
                    // follows moves down by their row.
                    if let Some(kind) = m.rematch {
                        rematch::dials(&mut p, (40., base + 388. + shift, bw), kind, m.settings);
                        shift += rematch::ROW;
                    }
                    // Only when you died: the replay from 3 s before it.
                    let died = results_death(p.ui.ctx(), m.frame, m.replay_available);
                    // Under the dials the two replays share a row, so the
                    // column ends no lower than without them.
                    let paired = m.rematch.is_some() && m.replay_available && died.is_some();
                    if paired {
                        let half = (bw - 9.) / 2.;
                        let y = base + 454. + shift;
                        if p.button(40., y, half, "Match replay", false) {
                            return Some(Choice::Replay);
                        }
                        if let Some(tick) = died
                            && p.button(49. + half, y, half, "How you died", false)
                        {
                            return Some(Choice::ReplayDeath(tick));
                        }
                    } else {
                        if m.replay_available
                            && p.button(40., base + 454. + shift, bw, "Watch match replay", false)
                        {
                            return Some(Choice::Replay);
                        }
                        if let Some(tick) = died
                            && p.button(40., base + 511. + shift, bw, "Watch how you died", false)
                        {
                            return Some(Choice::ReplayDeath(tick));
                        }
                    }
                    if m.lan_role == Some(LanRole::Host) {
                        // The room's lobby, to change more than the dials
                        // or let new riders in, beside Main menu.
                        let half = (bw - 9.) / 2.;
                        if p.button(40., base + 397. + shift, half, "Room lobby", false) {
                            return Some(Choice::RoomLobby);
                        }
                        if p.button(49. + half, base + 397. + shift, half, "Main menu", false) {
                            return Some(Choice::Home);
                        }
                    } else if p.button(40., base + 397. + shift, bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                    // Riders you met: under the XP card when it fits there
                    // in full, else under the buttons, where it collapses to
                    // one button if it must.
                    let need = friends::met_card_height(m.account);
                    // Notices waiting take the foot of the right column.
                    let right_floor = (h - 14.).min(h - notify::results_rows_height(m.account));
                    let right_room = right_floor - right_top;
                    let left_top =
                        base + match (m.replay_available, died.is_some()) {
                            (true, true) if !paired => 568.,
                            (true, _) => 511.,
                            (false, _) => 454.,
                        } + shift;
                    // The status line takes the foot of the left column.
                    let left_floor = if m.status.is_empty() {
                        h - 10.
                    } else {
                        h - 67.
                    };
                    let left_room = left_floor - left_top;
                    let (x, y, w, room) = if need <= right_room || left_room < 41. {
                        (right_x, right_top, progress::CARD_WIDTH, right_room)
                    } else {
                        (40., left_top, bw, left_room)
                    };
                    if let (_, Some(c)) = friends::met_card(&mut p, x, y, w, room, m.account) {
                        return Some(c);
                    }
                }
                Page::TrainingDone => {
                    if let Some(choice) = training::complete(&mut p, base, m.training, bw) {
                        return Some(choice);
                    }
                }
                _ => {}
            }
        }
    }
    if !m.status.is_empty() {
        let (r, size, color) = if m.page == Page::Join {
            (p.rect(40., base + 476., 400., 50.), 15., ORANGE)
        } else {
            (p.rect(38., h - 65., width - 70., 58.), 13., MINT)
        };
        let painter = p.ui.painter().with_clip_rect(r);
        let message = fit_layout(
            &painter,
            m.status.to_owned(),
            fonts::proportional(size * scale),
            color,
            r.width(),
        );
        painter.galley(r.min, message, color);
        p.announce(r, egui::Id::new("menu status"), m.status);
    }
    None
}

/// The title card for the match winner, over everything else, centred in the open part of
/// the screen.
fn finale_banner(p: &Panel<'_>, screen: Rect, overlay: &crate::finale::Overlay) {
    let Some((title, subtitle, alpha)) = &overlay.banner else {
        return;
    };
    let alpha = *alpha;
    let painter = p.ui.ctx().layer_painter(egui::LayerId::new(
        egui::Order::Tooltip,
        egui::Id::new("finale banner"),
    ));
    let big = painter.layout_no_wrap(
        title.clone(),
        fonts::new(46. * p.scale, FontFamily::Name("Display".into())),
        PAPER.gamma_multiply(alpha),
    );
    let small = painter.layout_no_wrap(
        subtitle.clone(),
        fonts::proportional(18. * p.scale),
        MINT.gamma_multiply(alpha),
    );
    let pad = vec2(26., 12.) * p.scale;
    let width = big.size().x.max(small.size().x) + pad.x * 2.;
    let height = big.size().y + small.size().y + pad.y * 2.;
    // Slide the title toward the open ground between the two panels as they arrive.
    let open = ((470. + 53. - 78.) + (screen.width() / p.scale - 339.)) * 0.5 * p.scale;
    let centre = screen.center().x + (open - screen.center().x) * overlay.slide;
    // Keep clear of the panel's slanted edge as it arrives.
    let edge = (470. + 53. - (1. - overlay.slide) * 530. + 14.) * p.scale;
    let rect = Rect::from_min_size(
        pos2(
            (centre - width * 0.5).max(screen.left() + edge),
            screen.top() + 14. * p.scale,
        ),
        vec2(width, height),
    );
    painter.rect_filled(rect, 2., INK.gamma_multiply(0.92 * alpha));
    painter.rect_filled(
        Rect::from_min_size(rect.min, vec2(5. * p.scale, rect.height())),
        0.,
        ORANGE.gamma_multiply(alpha),
    );
    painter.galley(rect.min + pad, big.clone(), PAPER);
    painter.galley(rect.min + pad + vec2(0., big.size().y), small, MINT);
    p.announce(
        rect,
        egui::Id::new("match winner"),
        &if subtitle.is_empty() {
            title.clone()
        } else {
            format!("{title}. {subtitle}")
        },
    );
}

/// The slow-motion replay: only a way to skip it.
fn finale_beat(p: &mut Panel<'_>, screen: Rect, h: f32, controller: bool) -> Option<Choice> {
    let label = if controller {
        "Skip replay   [A]"
    } else {
        "Skip replay   [Enter]"
    };
    let x = screen.width() / p.scale * 0.5 - 119.;
    p.button(x, h - 74., 238., label, false)
        .then_some(Choice::SkipFinale)
}

/// The room's rules in one line: mode, bot fill and, after the first, the round.
/// A guest's line on the next match: the rules a 0.9.59+ host names
/// ("Speed kills  ·  no bots"), else the mode and bots any host sends.
fn lobby_rules_line(
    p: &mut Panel<'_>,
    y: f32,
    width: f32,
    lobby: &peck_session::LobbyStatus,
    rules: Option<&peck_session::RoomRules>,
) {
    let Some(rules) = rules else {
        p.text(40., y, 17., &lobby_rules(lobby), MINT, false);
        return;
    };
    let mut line = arena::room_rules_label(
        lobby.mode,
        rules.twists,
        lobby.bots,
        lobby.difficulty,
        Default::default(),
    );
    if lobby.round > 1 {
        line = format!("{line}  ·  match {}", lobby.round);
    }
    let painter = p.ui.painter();
    let galley = painter.layout(
        line.clone(),
        FontId::proportional(15. * p.scale),
        MINT,
        width * p.scale,
    );
    painter.galley(p.xy(40., y), galley, MINT);
    p.accessible_label(
        p.rect(40., y, width, 24.),
        egui::Id::new("lobby rules line"),
        &format!("Next match: {line}"),
    );
}

fn lobby_rules(lobby: &peck_session::LobbyStatus) -> String {
    let mode = match lobby.mode {
        peck_session::Mode::Teams => "Team Frag",
        _ => "Free-for-all",
    };
    let bots = match lobby.bots {
        0 => "no bots".to_owned(),
        n => format!(
            "{n} {} bot{}",
            ["Rookie", "Club", "Pro"][usize::from(lobby.difficulty.min(2))],
            if n == 1 { "" } else { "s" }
        ),
    };
    if lobby.round > 1 {
        format!("{mode}   ·   {bots}   ·   match {}", lobby.round)
    } else {
        format!("{mode}   ·   {bots}")
    }
}

/// A host's "Remove" and "Remove and block" for one rider's row, at (`x`,
/// `y`). Each takes a second press within three seconds, as the Friends
/// page's rows do; a screen reader hears "Remove Sam Jones".
fn remove_actions(p: &mut Panel<'_>, x: f32, y: f32, id: u64, name: &str) -> Option<Choice> {
    let now = p.ui.input(|i| i.time);
    let mut chosen = None;
    for (dx, w, label, said, block) in [
        (0., 62., "Remove", "Remove", false),
        (66., 54., "Block", "Remove and block", true),
    ] {
        let key = egui::Id::new(("remove rider", id, block));
        let armed =
            p.ui.data(|d| d.get_temp::<f64>(key))
                .is_some_and(|at| now - at < CONFIRM_SECONDS)
                || test_remove_armed(id, block);
        if armed {
            p.ui.request_repaint_after(std::time::Duration::from_millis(250));
        }
        let (shown, said) = if armed {
            ("Again", format!("Again: {said} {name}"))
        } else {
            (label, format!("{said} {name}"))
        };
        // The menus' row button, its rows' 21 high: orange while armed.
        let rect = p.rect(x + dx, y, w, 21.);
        let scale = p.scale;
        let response =
            p.ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                widgets::sized_row_button(
                    ui,
                    scale,
                    (Some(w), rect.height()),
                    shown,
                    &said,
                    (true, armed),
                )
            })
            .inner;
        let pressed = response.clicked();
        if pressed && armed {
            p.ui.data_mut(|d| d.remove::<f64>(key));
            chosen = Some(if block {
                Choice::BlockRider(id)
            } else {
                Choice::RemoveRider(id)
            });
        } else if pressed {
            p.ui.data_mut(|d| d.insert_temp(key, now));
        }
    }
    chosen
}

/// A capture test's Remove (or Block) already pressed once.
#[cfg(not(test))]
fn test_remove_armed(_: u64, _: bool) -> bool {
    false
}
#[cfg(test)]
fn test_remove_armed(id: u64, block: bool) -> bool {
    TEST_REMOVE_ARMED.with(std::cell::Cell::get) == Some((id, block))
}

/// The news of a hosted room's seats ("Sam Jones is back"), on a plate
/// centred at (`x`, `y`), read out as it changes.
fn room_news_plate(p: &Panel<'_>, x: f32, y: f32, news: &str) {
    let painter = p.ui.painter();
    let label = painter.layout_no_wrap(news.to_owned(), fonts::proportional(15. * p.scale), PAPER);
    let bounds = Rect::from_center_size(p.xy(x, y), label.size());
    let plate = bounds.expand2(vec2(10., 4.) * p.scale);
    painter.rect_filled(plate, 3., INK);
    painter.rect_filled(
        Rect::from_min_size(plate.min, vec2(3. * p.scale, plate.height())),
        0.,
        ORANGE,
    );
    painter.galley(bounds.min, label, PAPER);
    p.announce(plate, egui::Id::new(("room news", news)), news);
}

/// The riders in a hosted match, on the Pause page, each with Remove and
/// Block: the Tab board's rows, where the pointer is free to press them.
/// Results: the tick the local rider last died this match, when they did and
/// the match's replay can be watched; "Watch how you died" opens it there.
fn results_death(
    ctx: &egui::Context,
    frame: Option<&Snapshot>,
    replay_available: bool,
) -> Option<u32> {
    let s = frame?;
    hurt::kept_death(ctx, 0)
        .filter(|last| replay_available && last.id == s.id && last.tick <= s.tick)
        .map(|last| last.tick)
}

fn room_riders_card(p: &mut Panel<'_>, screen: Rect, m: &Menu<'_>) -> (Option<Choice>, f32) {
    let rows: Vec<(u64, String)> = m
        .removable
        .iter()
        .map(|&id| {
            let name = match m.scores.iter().find(|e| e.id == id) {
                Some(entry) => race_name(m.scores, id, usize::from(entry.rider)).into_owned(),
                None => roster::name(id).unwrap_or_else(|| format!("Rider {id}")),
            };
            (id, name)
        })
        .collect();
    let top = 100.;
    if rows.is_empty() {
        return (None, top - 14.);
    }
    let canvas = screen.width() / p.scale;
    let left = canvas - 304.;
    // Above the combat basics card, and the room's invite under it.
    let invite = if m.invite.is_some() {
        ROOM_INVITE_HEIGHT
    } else {
        0.
    };
    let room = (screen.height() / p.scale - 272. - top - 50. - invite).max(23.);
    let shown = rows.len().min((room / 23.) as usize).max(1);
    let height = 50. + shown as f32 * 23.;
    p.ui.painter()
        .rect_filled(p.rect(left, top, 280., height), 3., INK);
    p.text(left + 15., top + 9., 21., "RIDERS IN THE ROOM", MINT, true);
    let mut chosen = None;
    for (row, (id, name)) in rows.iter().take(shown).enumerate() {
        let y = top + 42. + row as f32 * 23.;
        let held = m.held.contains(id);
        let note = if held { "  · dropped" } else { "" };
        p.accessible_label(
            p.rect(left + 15., y, 126., 23.),
            egui::Id::new(("room rider", *id)),
            &format!("{name}{}", if held { ", dropped, seat held" } else { "" }),
        );
        p.fit_text(
            left + 15.,
            y + 2.,
            15.,
            (name, note),
            if held { ORANGE } else { PAPER },
            false,
            126.,
        );
        if let Some(c) = remove_actions(p, left + 145., y, *id, name) {
            chosen = Some(c);
        }
    }
    (chosen, top + height)
}

fn room_roster(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    riders: &[peck_session::LobbyRider],
    local: Option<u64>,
    removable: &[u64],
) -> (f32, Option<Choice>) {
    let left = screen.width() / p.scale - 304.;
    let shown = riders.len().min(16);
    let extra = usize::from(riders.len() > shown);
    let height = 50. + (shown + extra) as f32 * 23.;
    p.ui.painter()
        .rect_filled(p.rect(left, base + 146., 280., height), 3., INK);
    p.text(left + 15., base + 155., 21., "ROOM ROSTER", MINT, true);
    let mut chosen = None;
    for (row, entry) in riders.iter().take(shown).enumerate() {
        let id = entry.id;
        let y = base + 188. + row as f32 * 23.;
        let you = Some(id) == local;
        let character = usize::from(entry.character).min(crate::garage::COUNCIL.len() - 1);
        let shared = riders
            .iter()
            .any(|other| other.id != id && other.character == entry.character);
        let rider = character_label(id, character, shared).into_owned();
        // Their own name, when the room knows it, in place of the character.
        let rider = roster::name(id).map_or(rider, |name| crate::account::clean(&name));
        // The host may remove any guest (never its own players).
        let actions = !you && removable.contains(&id);
        p.accessible_label(
            p.rect(left + 15., y, if actions { 126. } else { 249. }, 23.),
            egui::Id::new(("lobby rider", id)),
            &format!("{rider}{}", if you { ", you" } else { "" }),
        );
        if actions {
            p.fit_text(left + 15., y, 16., (&rider, ""), PAPER, false, 126.);
            // The person's name alone for the buttons: "Remove Sam Jones".
            let name = roster::name(id)
                .map(|n| crate::account::clean(&n))
                .unwrap_or_else(|| character_label(id, character, shared).into_owned());
            if let Some(c) = remove_actions(p, left + 145., y + 1., id, &name) {
                chosen = Some(c);
            }
        } else {
            p.text(
                left + 15.,
                y,
                16.,
                &rider,
                if you { MINT } else { PAPER },
                false,
            );
        }
        if you {
            p.text(left + 210., y, 16., "You", MINT, true);
        }
    }
    if extra != 0 {
        p.text(
            left + 15.,
            base + 188. + shown as f32 * 23.,
            16.,
            &format!("+ {} riders", riders.len() - shown),
            PAPER,
            false,
        );
    }
    (base + 146. + height, chosen)
}

/// An internet room's code, large, with how many relays carry it.
fn room_code_card(p: &Panel<'_>, y: f32, code: &str, relays: Option<(usize, usize)>) {
    let shown = peck_session::show_code(code);
    p.announce(
        p.rect(40., y, 330., 52.),
        egui::Id::new("internet room code"),
        &format!("Internet room code {shown}"),
    );
    p.text(40., y, 13., "INTERNET ROOM CODE", MINT, true);
    p.text(40., y + 15., 34., &shown, ORANGE, true);
    if let Some((up, of)) = relays {
        let line = if up == 0 {
            "Reaching the relays…".to_owned()
        } else {
            format!("On {up} of {of} relays")
        };
        p.text(214., y + 30., 13., &line, PAPER, false);
    }
}

fn room_invite(p: &mut Panel<'_>, (x, y): (f32, f32), width: f32, address: &str, invite: &str) {
    let ctx = p.ui.ctx().clone();
    let id = egui::Id::new("room invite copied");
    let now = ctx.input(|i| i.time);
    let copied = ctx
        .data(|d| d.get_temp::<f64>(id))
        .is_some_and(|at| now - at < 2.);
    let label = if copied {
        "Copied to clipboard"
    } else if invite.contains(' ') {
        "Copy room invite"
    } else {
        "Copy access token"
    };
    if p.button(x, y, width, label, false) {
        ctx.copy_text(invite.to_owned());
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
    p.text_in((x, y + 47., width), 14., address, MINT, false);
}

/// Say a shared prefix once, as in "D-pad left / up / right / down".
fn slots(keys: &[&str]) -> String {
    // The optional fourth controller action has no default binding.
    if let [a, b, c, "Unbound"] = keys {
        return slots(&[a, b, c]);
    }
    if let Some((prefix, _)) = keys.first().and_then(|key| key.split_once(' ')) {
        let tails: Option<Vec<_>> = keys
            .iter()
            .map(|key| {
                key.split_once(' ')
                    .filter(|(head, _)| *head == prefix)
                    .map(|(_, tail)| tail)
            })
            .collect();
        if let Some(tails) = tails {
            return format!("{prefix} {}", tails.join(" / "));
        }
    }
    keys.join(" / ")
}

/// Height the room invite takes under the riders card.
const ROOM_INVITE_HEIGHT: f32 = 84.;

/// `keys` in lines from (`x`, `top`) at text `size`, as many entries to a
/// line as fit before `edge(line's bottom)`: each line's top and text, the
/// line pitch, and the bottom of the last line.
fn key_lines(
    p: &Panel<'_>,
    (x, top): (f32, f32),
    size: f32,
    keys: &[String],
    edge: &dyn Fn(f32) -> f32,
) -> (Vec<(f32, String)>, f32, f32) {
    const GAP: &str = "      ";
    let measure = |text: &str| {
        p.line_galley(x, size, text, PAPER, false, Some(f32::INFINITY))
            .size()
    };
    let pitch = (measure("Mg").y / p.scale + 4.).max(size + 6.);
    let mut y = top;
    let mut line = String::new();
    let mut lines = Vec::new();
    for key in keys {
        let longer = if line.is_empty() {
            key.clone()
        } else {
            format!("{line}{GAP}{key}")
        };
        if line.is_empty() || measure(&longer).x / p.scale <= edge(y + pitch) - x {
            line = longer;
        } else {
            lines.push((y, std::mem::replace(&mut line, key.clone())));
            y += pitch;
        }
    }
    if !line.is_empty() {
        lines.push((y, line));
        y += pitch;
    }
    (lines, pitch, y)
}

/// The rider controls' text sizes, largest first: a smaller one where the
/// larger would run past the space they have.
const KEY_SIZES: [f32; 6] = [16., 15., 14., 13., 12., 11.];

/// The largest [`KEY_SIZES`] whose [`key_lines`] end by `bottom`, laid
/// out, with the menu text factor they take: where even the smallest runs
/// past at the menu text size, a larger text size gives back its growth
/// (else the smallest at the standard size).
fn fit_keys(
    p: &Panel<'_>,
    at: (f32, f32),
    keys: &[String],
    edge: &dyn Fn(f32) -> f32,
    bottom: f32,
) -> (f32, Vec<(f32, String)>, f32, f32, f32) {
    let page = fonts::factor();
    let mut factor = page;
    let mut out = None;
    'fit: loop {
        fonts::set(factor);
        for size in KEY_SIZES {
            let (lines, pitch, end) = key_lines(p, at, size, keys, edge);
            out = Some((size, lines, pitch, end, factor));
            if end <= bottom {
                break 'fit;
            }
        }
        if factor <= 1. {
            break;
        }
        factor = (factor - 0.05).max(1.);
    }
    fonts::set(page);
    out.expect("a key size")
}

/// Draw `keys` laid out by [`fit_keys`].
fn flow_keys(
    p: &Panel<'_>,
    at: (f32, f32),
    keys: &[String],
    edge: &dyn Fn(f32) -> f32,
    bottom: f32,
) {
    let (size, lines, pitch, _, factor) = fit_keys(p, at, keys, edge, bottom);
    let page = fonts::factor();
    fonts::set(factor);
    for (y, text) in &lines {
        // One entry alone that is still too long gives back its growth.
        p.text_in((at.0, *y, edge(y + pitch) - at.0), size, text, PAPER, false);
    }
    fonts::set(page);
}

/// A course's rider controls, in Combat basics' card at the bottom right.
fn rider_controls_card(p: &Panel<'_>, screen: Rect, keys: &[String]) {
    let canvas = screen.width() / p.scale;
    let w = (canvas - 520.).min(424.);
    let x = canvas - w - 20.;
    let bottom = screen.height() / p.scale - 20.;
    let edge = |_: f32| x + w - 16.;
    // Laid out once to learn its height (no taller than Combat basics'
    // 272), then drawn ending at the bottom.
    let (_, _, _, lines, _) = fit_keys(p, (x + 16., 0.), keys, &edge, 272. - 49.);
    let h = 43. + lines + 6.;
    let y = bottom - h;
    p.ui.painter().rect_filled(
        p.rect(x, y, w, h),
        2.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 240),
    );
    p.text(x + 16., y + 10., 21., "RIDER CONTROLS", MINT, true);
    flow_keys(p, (x + 16., y + 43.), keys, &edge, y + h);
}

/// Panel units from `x` to the menus' slanted side panel's right edge, less
/// a margin, along a line of text set at `y` on a page `h` units high: the
/// room that line has on the panel.
fn side_room(h: f32, x: f32, y: f32) -> f32 {
    // The edge runs from 523 at the top to 445 at the foot; a line's foot
    // is up to 30 below where it is set.
    523. - 78. * ((y + 30.) / h).min(1.) - x - 12.
}

/// The rider name of a player who isn't signed in: theirs to edit, kept in
/// settings, shown on this machine only. `h` is the page's height.
fn rider_name_field(
    p: &mut Panel<'_>,
    (y, h): (f32, f32),
    settings: &mut Settings,
    account: &AccountView,
) {
    p.text(40., y, 15., "Rider name", MINT, false);
    if account.name.is_some() {
        // After the label as the text size sets it, to the panel's edge.
        let label = p.line_galley(40., 15., "Rider name", MINT, false, None);
        let x = (40. + label.size().x / p.scale + 8.).max(125.);
        p.text_in(
            (x, y + 1., side_room(h, x, y)),
            13.,
            "· your My Signet name shows while signed in",
            PAPER,
            false,
        );
    }
    // A larger text size takes the field's margin first, and keeps to its
    // 30-high row.
    let mut font = fonts::proportional(17. * p.scale);
    let row = |font: &FontId| {
        p.ui.painter()
            .layout_no_wrap("Ag".into(), font.clone(), PAPER)
            .size()
            .y
    };
    while row(&font) > 28. * p.scale && font.size > 17. * p.scale {
        font.size = (font.size - 0.5 * p.scale).max(17. * p.scale);
    }
    let margin_y = if fonts::factor() > 1. {
        ((30. * p.scale - row(&font)) * 0.5).clamp(0., 5. * p.scale)
    } else {
        5. * p.scale
    };
    let field = p.ui.put(
        p.rect(40., y + 20., 305., 30.),
        egui::TextEdit::singleline(&mut settings.rider_name)
            .char_limit(RIDER_NAME_LIMIT)
            .font(font.clone())
            .background_color(widgets::SLATE)
            .text_color(PAPER)
            .margin(vec2(9. * p.scale, margin_y))
            // The hint at the field's size: egui's own would make the field
            // taller than its row at a small scale.
            .hint_text(egui::RichText::new("Name your rider").font(font.clone())),
    );
    pad_keyboard::attach(
        p,
        &field,
        &mut settings.rider_name,
        pad_keyboard::Field::name("RIDER NAME", RIDER_NAME_LIMIT),
    );
    accessible_name(field, "Rider name");
}

/// The longest local rider name, as long as a roster's.
const RIDER_NAME_LIMIT: usize = 24;

fn accessibility_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    options: &mut Accessibility,
) -> Option<Choice> {
    let scale = p.scale;
    p.text(40., base + 151., 24., "Aiming reticle", MINT, true);
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(40., base + 191., 325., 42.)),
        |ui| {
            widgets::choices(
                ui,
                scale,
                None,
                &mut options.reticle,
                &[
                    (ReticleStyle::Standard, "Standard"),
                    (ReticleStyle::Bold, "Bold"),
                    (ReticleStyle::Dot, "Dot"),
                ],
                |title| format!("{title} aiming reticle"),
                &widgets::ON_INK,
            );
        },
    );
    p.text(40., base + 266., 24., "Comfort", MINT, true);
    let comfort = [
        (
            &mut options.reduce_motion,
            "Reduce camera motion",
            "Disables camera shake, speed zoom and first-person weapon bob.",
        ),
        (
            &mut options.camera_lean,
            "Camera follows lean",
            "Tilts the riding camera a little as your bird leans into turns. Reduce camera motion keeps it level.",
        ),
        (
            &mut options.reduce_flashes,
            "Reduce combat flashes",
            "Dims blast and charge glows and turns off weapon lighting and bloom.",
        ),
        (
            &mut options.directional_captions,
            "Directional combat captions",
            "Shows the direction of nearby shots, egg blasts and jousts.",
        ),
        (
            &mut options.large_hud,
            "Larger match HUD",
            "Enlarges the speed, health, equipment and race information while riding; the death recap and riding notices take the menu text size.",
        ),
        (
            &mut options.hide_damage_numbers,
            "Hide damage numbers",
            "Turns off the numbers over the riders you hit.",
        ),
        (
            &mut options.hide_far_riders,
            "Hide distant riders on the map",
            "The map then shows only rivals in sight within 60 metres. Otherwise it shows everyone.",
        ),
        (
            &mut options.hide_bird_compass,
            "Hide the bird compass",
            "Turns off the arrows round the sight that point to your bird when you are thrown, and to loose birds under Any saddle.",
        ),
        (
            &mut options.hide_ground_name,
            "Hide the ground name",
            "Turns off the word beside your speed for the ground under you when it is not firm: mud, ice, gravel and the like.",
        ),
    ];
    // 73 a row; a larger menu text size takes what it needs, and the list
    // scrolls above the Back button when it no longer fits.
    // The room under it takes the "More" chevron.
    let list = p.rect(36., base + 302., 344., 278.);
    p.ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
        let scrolled = egui::ScrollArea::vertical()
            .id_salt("comfort options")
            .max_height(list.height())
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(0., 0.);
                for (enabled, title, detail) in comfort {
                    let top = ui.cursor().top();
                    // Inset 4 so the focus ring isn't clipped.
                    let toggle = ui
                        .horizontal(|ui| {
                            ui.add_space(4. * scale);
                            ui.allocate_ui(vec2(330., 28.) * scale, |ui| {
                                widgets::toggle(ui, scale, enabled, title, true, &widgets::ON_INK)
                            })
                            .inner
                        })
                        .inner;
                    toggle
                        .ctx
                        .accesskit_node_builder(toggle.id, |node| node.set_description(detail));
                    let paragraph = fit_layout(
                        ui.painter(),
                        detail.into(),
                        fonts::proportional(17. * scale),
                        PAPER,
                        327. * scale,
                    );
                    let at = pos2(ui.max_rect().left() + 5. * scale, top + 29. * scale);
                    let used = 29. * scale + paragraph.size().y;
                    ui.painter().galley(at, paragraph, PAPER);
                    let row = (73. * scale).max(used + 3. * scale);
                    let left = ui.cursor().top() - top;
                    ui.allocate_space(vec2(334. * scale, (row - left).max(0.)));
                }
            });
        options::scroll_hints(ui, scale, &scrolled);
    });
    let canvas = screen.width() / p.scale;
    let x = (canvas + 490.) * 0.5;
    let painter = p.ui.painter();
    let preview_width = ((canvas - 545.) * 0.5).min(166.);
    let left = x - preview_width;
    let top = base + 198.;
    painter.rect_filled(p.rect(left, top, 2. * preview_width, 125.), 3., INK);
    for (i, background) in [
        Color32::from_rgb(196, 152, 98),
        Color32::from_rgb(44, 53, 57),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = p.rect(
            left + i as f32 * preview_width + 4.,
            top + 4.,
            preview_width - 8.,
            95.,
        );
        painter.rect_filled(rect, 1., background);
        draw_reticle(
            painter,
            rect.center(),
            p.scale,
            options.reticle,
            PAPER,
            i == 1,
        );
        let label = if i == 0 { "Ranged" } else { "Peck" };
        painter.text(
            p.xy(left + (i as f32 + 0.5) * preview_width, top + 111.),
            Align2::CENTER_CENTER,
            label,
            fonts::proportional(16. * p.scale),
            PAPER,
        );
    }
    motor_options(p, left, 2. * preview_width, base, options);
    p.button(40., base + 606., 297., "Back to settings", true)
        .then_some(Choice::Settings)
}

/// The Accessibility page's right column: the menu text size beside the
/// reticle's heading, then under its preview hold or toggle for each
/// sustained action, and Cruise.
fn motor_options(
    p: &mut Panel<'_>,
    card_x: f32,
    card_w: f32,
    base: f32,
    options: &mut Accessibility,
) {
    let scale = p.scale;
    // Ink cards as wide as the reticle preview, so the column reads over
    // the backdrop; their contents inset 10.
    for (top, height) in [(150., 42.), (329., 282.)] {
        p.ui.painter()
            .rect_filled(p.rect(card_x, base + top, card_w, height), 3., INK);
    }
    let (x, width) = (card_x + 10., card_w - 20.);
    // This row already fills the card at Largest.
    held_at_largest(|| {
        p.ui.scope_builder(
            egui::UiBuilder::new().max_rect(p.rect(x, base + 156., width, 30.)),
            |ui| {
                widgets::choices(
                    ui,
                    scale,
                    Some(("Menu text", 84.)),
                    &mut options.text_size,
                    &[
                        (TextSize::Standard, "Standard"),
                        (TextSize::Large, "Large"),
                        (TextSize::Largest, "Largest"),
                        (TextSize::Huge, "Huge"),
                    ],
                    |title| format!("{title} menu text"),
                    &widgets::ON_INK,
                );
            },
        );
    });
    p.text_mid(x, base + 349., 24., "Hold or toggle", MINT, true);
    for (row, (index, name)) in [
        (crate::controls::RUN_FORWARD, "Run forward"),
        (crate::controls::PRIMARY_FIRE, "Fire / charge"),
        (crate::controls::PECK, "Peck"),
        (crate::steering::LOOK_AROUND, "Look around"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut toggled = options.toggles(index);
        p.ui.scope_builder(
            egui::UiBuilder::new().max_rect(p.rect(x, base + 369. + row as f32 * 33., width, 30.)),
            |ui| {
                widgets::choices(
                    ui,
                    scale,
                    Some((name, 126.)),
                    &mut toggled,
                    &[(false, "Hold"), (true, "Toggle")],
                    |title| format!("{name}: {title}"),
                    &widgets::ON_INK,
                );
            },
        );
        if toggled {
            options.toggles |= 1 << index;
        } else {
            options.toggles &= !(1 << index);
        }
    }
    let detail = "Tap Run forward, or push the movement stick all the way, to keep running until Run backward.";
    let cruise =
        p.ui.scope_builder(
            egui::UiBuilder::new().max_rect(p.rect(x, base + 512., width, 28.)),
            |ui| {
                widgets::toggle(
                    ui,
                    scale,
                    &mut options.cruise,
                    "Cruise",
                    true,
                    &widgets::ON_INK,
                )
            },
        )
        .inner;
    cruise
        .ctx
        .accesskit_node_builder(cruise.id, |node| node.set_description(detail));
    let painter = p.ui.painter();
    let paragraph = fit_layout(
        &painter,
        detail.into(),
        fonts::proportional(15. * p.scale),
        PAPER,
        width * p.scale,
    );
    painter.galley(p.xy(x + 1., base + 541.), paragraph, PAPER);
}

/// The Controls page's gamepad card: the sticks, then a press-to-bind row
/// per riding action, like the keyboard list. Select a row, then press the
/// pad button for it; the action that had that button takes the old one.
/// With no pad connected the rows show as a disabled preview.
fn controller_reference(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    (connected, listening, note): (bool, Option<usize>, Option<&str>),
    settings: &mut Settings,
) -> Option<Choice> {
    let right = screen.width() / p.scale - 23.;
    let width = (right - 509.).min(377.);
    let x = right - width;
    let y = base + 148.;
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, 452.), 3., INK);
    p.text(x + 17., y + 11., 24., "GAMEPAD", MINT, true);
    // The lines under the heading keep a line height apart at the menu text
    // size; the bindings list under them gives up the room they take.
    let line = 25. + p.line_grow(15., false);
    let first = y + 46. + p.line_grow(24., true);
    p.text_in(
        (x + 17., first, width - 30.),
        15.,
        if connected {
            "Controller connected"
        } else {
            "Connect a controller to use these controls."
        },
        PAPER,
        false,
    );
    let (steer, aim) = settings.controller_sticks.names();
    p.text_in(
        (x + 17., first + line, width - 30.),
        15.,
        &format!("{steer} moves · {aim} aims"),
        PAPER,
        false,
    );
    p.text_in(
        (x + 17., first + 2. * line, width - 30.),
        15.,
        "Menu pauses · Right stick click changes camera",
        PAPER,
        false,
    );
    // What to do, or what the last press did.
    let listening_for;
    let (hint, tint) = match (listening, note) {
        (Some(action), _) => {
            listening_for = format!(
                "Press a button for {}. Start cancels.",
                crate::controls::KEYS[action].0
            );
            (listening_for.as_str(), ORANGE)
        }
        (None, Some(note)) => (note, MINT),
        (None, None) if connected => (
            "Select an action, then press its button. Reusing a button swaps them.",
            MINT,
        ),
        (None, None) => ("Riding buttons", MINT),
    };
    let painter = p.ui.painter();
    let galley = fit_layout(
        &painter,
        hint.to_owned(),
        fonts::proportional(14. * p.scale),
        tint,
        (width - 34.) * p.scale,
    );
    let hint_h = galley.size().y / p.scale;
    let hint_top = (y + 150. - hint_h - 3.).max(first + 2. * line + p.line_h(15., false) + 1.5);
    painter.galley(p.xy(x + 17., hint_top), galley, tint);
    p.announce(
        p.rect(x + 17., hint_top, width - 34., hint_h + 3.),
        egui::Id::new("gamepad binding instructions"),
        hint,
    );
    let list_top = (hint_top + hint_h + 3.).max(y + 153.);
    let bounds = p.rect(x + 16., list_top, width - 32., y + 343. - list_top);
    let scale = p.scale;
    let mut chosen = None;
    let bindings = &settings.controller_bindings;
    p.ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("controller bindings")
            .max_height(bounds.height())
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.;
                let row_width = ui.available_width();
                for (i, action) in crate::gamepad::ACTIONS.into_iter().enumerate() {
                    let name = crate::controls::KEYS[action].0;
                    let button = bindings.label(action).unwrap_or("Unbound");
                    let selected = listening == Some(action);
                    let sense = if connected && listening.is_none() {
                        egui::Sense::click()
                    } else {
                        egui::Sense::hover()
                    };
                    // The row stands as tall as its name and button need,
                    // each centred in it by its glyph box.
                    let key_font = fonts::new(16. * scale, FontFamily::Name("Display".into()));
                    let name_font = fonts::proportional(15. * scale);
                    let pad = (2. * scale).max(2.5);
                    let height = widgets::label_height(ui.painter(), &key_font, 21. * scale, pad)
                        .max(widgets::label_height(ui.painter(), &name_font, 0., pad));
                    let (rect, response) = ui.allocate_exact_size(vec2(row_width, height), sense);
                    if selected {
                        let label = format!("Listening for {name}");
                        response.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &label)
                        });
                    } else {
                        accessible_button(&response, &format!("{name}, {button}"));
                        if !connected {
                            response
                                .ctx
                                .accesskit_node_builder(response.id, |node| node.set_disabled());
                        }
                    }
                    let focus = selected || (connected && listening.is_none() && lit(&response));
                    let painter = ui.painter();
                    if focus {
                        painter.rect_filled(rect, 2., MINT);
                    } else if i % 2 == 0 {
                        painter.rect_filled(rect, 0., Color32::from_rgb(42, 54, 58));
                    }
                    let dim = |c: Color32| if connected { c } else { c.gamma_multiply(0.55) };
                    let (name_ink, key_ink) = if focus {
                        (INK, INK)
                    } else {
                        (dim(PAPER), dim(MINT))
                    };
                    // The action's name keeps short of its button's column:
                    // a larger text size gives back its growth first.
                    let room = rect.width() * 0.58 - 11. * scale;
                    let mut font = name_font;
                    while font.size > 15. * scale
                        && painter
                            .layout_no_wrap(name.to_owned(), font.clone(), name_ink)
                            .size()
                            .x
                            > room
                    {
                        font.size = (font.size - 0.5 * scale).max(15. * scale);
                    }
                    let name_galley = fitted(&painter, name, &font, name_ink, room);
                    painter.galley(
                        pos2(
                            rect.left() + 7. * scale,
                            widgets::centred_top(&painter, &font, rect),
                        ),
                        name_galley,
                        name_ink,
                    );
                    let key_galley = painter.layout_no_wrap(
                        if selected {
                            "Listening…".to_owned()
                        } else {
                            button.to_owned()
                        },
                        key_font.clone(),
                        key_ink,
                    );
                    painter.galley(
                        pos2(
                            rect.left() + rect.width() * 0.58,
                            widgets::centred_top(&painter, &key_font, rect),
                        ),
                        key_galley,
                        key_ink,
                    );
                    if selected {
                        response.scroll_to_me(None);
                    }
                    if response.clicked() {
                        chosen = Some(Choice::PadBind(action));
                    }
                }
            });
    });
    p.text(x + 17., y + 352., 16., "Stick aim sensitivity", MINT, true);
    widgets::slider_at(
        p,
        [x + 16., y + 374., width - 32.],
        "Stick aim sensitivity",
        false,
        &mut settings.controller_sensitivity,
        0.2..=3.0,
        0.05,
        |v| format!("{v:.2}×"),
        &widgets::ON_INK,
    );
    if listening.is_some() {
        if p.button(x + 16., y + 408., 160., "Cancel", true) {
            chosen = Some(Choice::CancelPadBinding);
        }
    } else if p.button(x + 16., y + 408., 160., "Default buttons", false) {
        settings.controller_bindings = Default::default();
    }
    let assist = if settings.aim_assist {
        "Aim assist on"
    } else {
        "Aim assist off"
    };
    if p.button(x + 184., y + 408., width - 200., assist, false) {
        settings.aim_assist = !settings.aim_assist;
    }
    chosen
}

/// The ghost of your best run on this course, for the HUD.
#[derive(Clone, Default)]
pub struct GhostLine {
    /// Seconds behind the ghost; less than nothing is ahead of it.
    pub behind: Option<f32>,
    /// The ghost's score.
    pub best: Option<i32>,
    /// This run beat it and is the ghost now.
    pub beaten: bool,
    /// The daily gorge's day, when riding it.
    pub daily: Option<u64>,
    /// Whose ghost it is, when a friend's rides instead of yours.
    pub rival: Option<String>,
}

#[derive(Clone, Default)]
struct GarageShelf {
    mount: bool,
    kit: bool,
    saved: bool,
    rewards: bool,
    progress: bool,
    /// Rewards to flag as new during this visit to the Rewards tab.
    reveal: u16,
    /// The Rewards tab's shelf: Cup colourways, level colourways, plates or
    /// stage lights, and its page.
    reward_shelf: garage::RewardShelf,
    reward_page: usize,
    hex: [String; 2],
    page: usize,
    search: String,
}

fn chip(p: &mut Panel<'_>, bounds: [f32; 4], label: &str, active: bool) -> bool {
    let [x, y, _, _] = bounds;
    let id = egui::Id::new(("garage", label, x.to_bits(), y.to_bits()));
    let response = chip_response(p, bounds, id, label, active);
    accessible_button(&response, label);
    response.clicked()
}

fn chip_response(
    p: &mut Panel<'_>,
    bounds: [f32; 4],
    id: egui::Id,
    label: &str,
    active: bool,
) -> egui::Response {
    let [x, y, w, h] = bounds;
    let rect = p.rect(x, y, w, h);
    let response = p.ui.interact(rect, id, egui::Sense::click());
    note_hover(&response);
    let on = lit(&response) || active;
    p.ui.painter().rect_filled(
        rect,
        2.,
        if active {
            INK
        } else if on {
            Color32::WHITE
        } else {
            Color32::from_rgb(221, 209, 182)
        },
    );
    // The label sits in the middle of the chip, a size down if it would
    // otherwise run past an edge.
    let ink = if active { PAPER } else { INK };
    let painter = p.ui.painter();
    let font = |size: f32| fonts::new(size * p.scale, FontFamily::Name("Display".into()));
    let mut size = 19.;
    let mut galley = painter.layout_no_wrap(label.to_owned(), font(size), ink);
    let fits = |g: &egui::Galley, size: f32| {
        g.size().x <= (w - 14.) * p.scale
            && widgets::glyph_box(painter, &font(size)).span()
                <= h * p.scale - 2. * widgets::label_clear(p.scale)
    };
    while !fits(&galley, size) && size > 12. {
        size -= 0.5;
        galley = painter.layout_no_wrap(label.to_owned(), font(size), ink);
    }
    // Chips of one width in one column share a label size, as buttons do:
    // the largest every label there fits at, as last frame measured.
    let column = (
        rect.left().round() as i32,
        rect.width().round() as i32,
        rect.height().round() as i32,
    );
    let cap = p.ui.data(|data| {
        data.get_temp::<ButtonColumns>(button_columns(false))
            .and_then(|columns| columns.get(&column).copied())
    });
    let own = size;
    if let Some(cap) = cap.filter(|&cap| cap < size) {
        size = cap;
        galley = painter.layout_no_wrap(label.to_owned(), font(size), ink);
    }
    p.ui.data_mut(|data| {
        let shared = data
            .get_temp_mut_or_default::<ButtonColumns>(button_columns(true))
            .entry(column)
            .or_insert(own);
        *shared = shared.min(own);
    });
    let left = if w <= h {
        rect.center().x - galley.size().x * 0.5
    } else {
        p.xy(x + 9., y).x
    };
    // Centre the glyph box, not the line box: the display face sits high
    // in it.
    let top = widgets::centred_top(painter, &font(size), rect);
    painter.galley(pos2(left, top), galley, ink);
    response
}

fn match_ticks_left(tick: u32, started: Option<u32>, heat: Option<u32>) -> Option<u32> {
    if let Some(length) = heat {
        Some(length.saturating_sub(tick))
    } else {
        started.map(|start| MATCH_TICKS.saturating_sub(tick.saturating_sub(start)))
    }
}

fn match_seconds(tick: u32, started: Option<u32>, heat: Option<u32>) -> Option<u32> {
    match_ticks_left(tick, started, heat).map(|ticks| ticks.div_ceil(60))
}

// The local snapshot and the reliable score table can arrive on different frames.
/// A speed band's colour on the HUD, matching the bird's eyes.
fn band_shade(band: peck_session::SpeedBand) -> Color32 {
    match band {
        peck_session::SpeedBand::Walk => PAPER,
        peck_session::SpeedBand::Trot => Color32::from_rgb(255, 150, 40),
        peck_session::SpeedBand::Gallop => Color32::from_rgb(255, 214, 92),
        peck_session::SpeedBand::Redline => Color32::WHITE,
    }
}

fn race_position(scores: &[ScoreEntry], id: u64, own: i16, target: i16) -> (String, bool) {
    let Some(rival) = scores.iter().find(|e| e.id != id) else {
        return ("Waiting for a rival".into(), false);
    };
    let point = own.max(rival.frags) >= target - 1;
    let name = race_name(scores, rival.id, usize::from(rival.rider));
    let label = match own.cmp(&rival.frags) {
        std::cmp::Ordering::Greater if point => "Match point · you".into(),
        std::cmp::Ordering::Greater => format!("You lead by {}", own - rival.frags),
        std::cmp::Ordering::Equal if point => "Joint match point".into(),
        std::cmp::Ordering::Equal if own == 0 => format!("Tied at 0 · {} riders", scores.len()),
        std::cmp::Ordering::Equal => {
            format!("Joint lead · {own} {}", wording::point(i32::from(own)))
        }
        std::cmp::Ordering::Less if point => {
            let rivals = scores
                .iter()
                .filter(|e| e.id != id && e.frags == rival.frags)
                .count();
            if rivals == 1 {
                format!("Match point · {name}")
            } else {
                format!("{rivals} rivals on match point")
            }
        }
        std::cmp::Ordering::Less => format!("{} behind {name}", rival.frags - own),
    };
    (label, point)
}

struct MatchResult {
    headline: String,
    reason: &'static str,
    placement: String,
    detail: Option<String>,
    /// The winning side of a Team Frag match.
    team: Option<Team>,
}

/// Standings column headings: what a rider scores and what they suffer.
fn score_columns() -> (&'static str, &'static str) {
    if wording::furthest() {
        ("METRES", "THROWN")
    } else if wording::knock_offs() {
        ("K-OFFS", "THROWN")
    } else {
        ("FRAGS", "DEATHS")
    }
}

fn capitalised(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

fn frag_count(count: impl Into<i32>) -> String {
    let count = count.into();
    let unit = wording::point(count);
    format!("{count} {unit}")
}

/// The side that won, your side's result and your share of its frags.
fn team_result(scores: &[ScoreEntry], own: &ScoreEntry, team: Team) -> MatchResult {
    let (mint, copper) = team_totals(scores.iter().copied());
    let target = wording::team_target(scores.len());
    let winner = match mint.cmp(&copper) {
        std::cmp::Ordering::Greater => Some(Team::Mint),
        std::cmp::Ordering::Less => Some(Team::Copper),
        std::cmp::Ordering::Equal => None,
    };
    let headline = match winner {
        Some(side) if side == team => format!("{} wins  ·  you won", side.name()),
        Some(side) => format!("{} wins", side.name()),
        None => format!("Draw  ·  {mint} all"),
    };
    let side_total = if team == Team::Mint { mint } else { copper };
    let mates: Vec<_> = scores.iter().filter(|e| e.team() == Some(team)).collect();
    let rank = mates.iter().filter(|e| e.frags > own.frags).count() + 1;
    let share = if side_total > 0 {
        format!("  ·  {}%", i32::from(own.frags.max(0)) * 100 / side_total)
    } else {
        String::new()
    };
    MatchResult {
        headline,
        reason: if mint.max(copper) >= i32::from(target) {
            "Team target reached"
        } else {
            "Time expired"
        },
        placement: format!(
            "Your part: {} of {side_total}{share}  ·  #{rank} of {} on {}",
            frag_count(own.frags),
            mates.len(),
            team.name()
        ),
        detail: Some(format!(
            "Mint {mint} – {copper} Copper  ·  first to {target}"
        )),
        team: winner,
    }
}

/// "2nd", "3rd", "11th", "21st".
fn place_ordinal(place: u8) -> String {
    let suffix = match (place % 10, place % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{place}{suffix}")
}

fn match_result(scores: &[ScoreEntry], id: u64, version: u8) -> Option<MatchResult> {
    let own = scores.iter().find(|row| row.id == id)?;
    if let Some(team) = own.team() {
        return Some(team_result(scores, own, team));
    }
    let leader = scores.first()?;
    let leaders = scores.partition_point(|row| row.frags == leader.frags);
    let standing = crate::cup::Standing::in_field(id, own.frags, scores.iter().copied());
    let headline = if standing.won() {
        "You won the match".into()
    } else if leaders > 1 && standing.place == 1 {
        "You tied for first".into()
    } else if leaders > 1 {
        // The detail line names the tie at the top; the headline is your own place.
        format!(
            "You {} {}",
            if standing.tied {
                "tied for"
            } else {
                "finished"
            },
            place_ordinal(standing.place)
        )
    } else {
        format!(
            "{} wins",
            race_name(scores, leader.id, usize::from(leader.rider))
        )
    };
    let detail = if leaders > 1 {
        Some(format!(
            "{leaders} riders tied on {}",
            frag_count(leader.frags)
        ))
    } else if standing.won() {
        scores
            .get(1)
            .map(|second| format!("Won by {}", frag_count(leader.frags - second.frags)))
    } else {
        Some(format!("Winning score   ·   {}", frag_count(leader.frags)))
    };
    Some(MatchResult {
        headline,
        reason: if leader.frags >= wording::target(version, scores.len()) {
            if wording::furthest() {
                "Distance reached"
            } else if wording::knock_offs() {
                "Knock-off target reached"
            } else {
                "Frag limit reached"
            }
        } else {
            "Time expired"
        },
        placement: format!("{}   ·   {}", standing.label(), frag_count(own.frags)),
        detail,
        team: None,
    })
}

/// The standings boards' ping column: in a room whose host names its seats,
/// on the live board only. It widens the board, which stays centred.
fn ping_column(live: bool, left: f32) -> (bool, f32, f32) {
    if live && roster::has_pings() {
        (true, left - PING_WIDTH * 0.5, 314. + PING_WIDTH)
    } else {
        (false, left, 314.)
    }
}
const PING_WIDTH: f32 = 48.;
/// The ping header and one rider's cell, right of the board's last column.
fn ping_cells(p: &Panel<'_>, left: f32, top: f32, rows: &[(f32, u64, Color32)]) {
    p.text(left + 302., top, 12., "PING", PAPER, false);
    for &(y, id, ink) in rows {
        if let Some(cell) = roster::ping_cell(id) {
            let size = if cell == "HOST" { 11. } else { 15. };
            p.text(left + 304., y + (15. - size) * 0.5, size, &cell, ink, false);
        }
    }
}
/// How far a standings board's headings and its rows move down at the menu
/// text size: a line height under the 24-point title, and the headings' own
/// line height under them. The rows keep their 22 pitch, which holds the
/// 15-point names up to Largest (the boards on Results are held there).
fn board_drop(p: &Panel<'_>) -> (f32, f32) {
    let head = p.line_grow(24., true);
    (head, head + p.line_grow(12., false))
}
/// Width of the standings' rider column before the first score column.
const NAME_WIDTH: f32 = 136.;

#[allow(clippy::too_many_arguments)]
fn standings_board(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[peck_session::ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
    title: &str,
    live: bool,
) -> f32 {
    if scores.iter().any(|entry| entry.team().is_some()) {
        return team_standings(p, left, top, capacity, scores, kills, rider, title, live);
    }
    let (pings, left, width) = ping_column(live, left);
    let rows = scores.len().min(capacity);
    let own = scores.iter().position(|entry| entry.id == rider);
    let mut ping_rows = Vec::new();
    // The headings and rows sit a line height under the title.
    let (head, under) = board_drop(p);
    p.ui.painter().rect_filled(
        p.rect(left, top, width, 58. + under + rows as f32 * 22.),
        2.,
        INK,
    );
    p.text(left + 16., top + 9., 24., title, MINT, true);
    p.accessible_label(
        p.rect(left + 16., top + 9., 282., 25.),
        egui::Id::new(("standings title", title)),
        title,
    );
    p.text(left + 18., top + 35. + head, 12., "POS", PAPER, false);
    p.text(left + 58., top + 35. + head, 12., "RIDER", PAPER, false);
    let (scored, suffered) = score_columns();
    // Each heading keeps to its column, short of the ping's.
    p.text_in(
        (left + 200., top + 35. + head, 46.),
        12.,
        scored,
        PAPER,
        false,
    );
    p.text_in(
        (left + 250., top + 35. + head, 50.),
        12.,
        suffered,
        PAPER,
        false,
    );
    for line in 0..rows {
        let index = if line + 1 == rows {
            own.filter(|index| *index >= rows).unwrap_or(line)
        } else {
            line
        };
        let entry = scores[index];
        let y = top + 50. + under + line as f32 * 22.;
        let ink = if entry.id == rider { MINT } else { PAPER };
        let name = race_name(scores, entry.id, usize::from(entry.rider));
        let position = scores.partition_point(|r| r.frags > entry.frags) + 1;
        let you = if entry.id == rider { ", you" } else { "" };
        p.accessible_label(
            p.rect(left + 16., y, 282., 22.),
            egui::Id::new(("standings rider", title, entry.id)),
            &format!(
                "Place {position}, {name}{you}, {}, {} deaths",
                frag_count(entry.frags),
                stats::deaths(kills, entry.id)
            ),
        );
        p.text(left + 18., y, 15., &position.to_string(), ink, false);
        p.fit_text(
            left + 58.,
            y,
            15.,
            (&name, if entry.id == rider { "  (you)" } else { "" }),
            ink,
            false,
            NAME_WIDTH,
        );
        p.text(left + 212., y, 15., &entry.frags.to_string(), ink, true);
        let deaths = stats::deaths(kills, entry.id).to_string();
        p.text(left + 267., y, 15., &deaths, ink, false);
        ping_rows.push((y, entry.id, ink));
    }
    if pings {
        ping_cells(p, left, top + 35. + head, &ping_rows);
    }
    top + 58. + under + rows as f32 * 22.
}
/// The viewer's own match under the final standings, a line each: best
/// streak and unseats (whichever is above zero), the rival who fragged them
/// most, and how quickly throws were finished off. Lines with nothing to
/// say are left out; with none, no card. Returns the card's bottom edge.
/// Where the column is short (an XP card to fit under it, at a large text
/// size), it keeps no more than `most` lines: the nemesis first, then the
/// counts, then the throws.
#[allow(clippy::too_many_arguments)]
fn match_line(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
    most: usize,
) -> f32 {
    let mut lines = match_lines(scores, kills, rider);
    while lines.len() > most.max(1) {
        // The throws go first, then the counts; the nemesis stays.
        let drop = lines
            .iter()
            .rposition(|(head, ..)| !head.starts_with("Nemesis "))
            .unwrap_or(lines.len() - 1);
        lines.remove(drop);
    }
    if lines.is_empty() {
        return top - 6.;
    }
    let pitch = match_line_pitch(p);
    let height = match_line_height(p, lines.len());
    p.ui.painter()
        .rect_filled(p.rect(left, top, 314., height), 2., INK);
    for (i, (head, tail, ink)) in lines.iter().enumerate() {
        let y = top + 6. + i as f32 * pitch;
        // A rival's name (a person's, with their character) is the one
        // thing cut to the card rather than run past its edge; the count
        // after it always shows. It has the line to itself, so it is cut
        // only when it is longer than the card.
        p.fit_text(left + 16., y, 14., (head, tail), *ink, false, 282.);
        p.accessible_label(
            p.rect(left + 16., y - 2., 282., 22.),
            egui::Id::new(("your match line", i)),
            &format!("{}{head}{tail}", if i == 0 { "Your match: " } else { "" }),
        );
    }
    top + height
}

/// The lines of [`match_line`]: each a head, a tail that is never cut,
/// and its ink.
fn match_lines(
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
) -> Vec<(String, String, Color32)> {
    let line = stats::line(kills, rider);
    let mut out = Vec::new();
    let counts: Vec<String> = [("Best streak", line.best_streak), ("Unseats", line.unseats)]
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(name, n)| format!("{name} {n}"))
        .collect();
    if !counts.is_empty() {
        out.push((counts.join(" · "), String::new(), MINT));
    }
    if let Some((id, character, count)) = line.nemesis {
        let name = race_name(scores, id, usize::from(character));
        out.push((
            format!("Nemesis {name}"),
            format!(" · fragged you {count}×"),
            MINT,
        ));
    }
    if let Some(finishes) = finishes_line(kills) {
        out.push((finishes, String::new(), PAPER));
    }
    out
}

/// The pitch of [`match_line`]'s lines, in panel units: 22 at the
/// standard text size, more as the text grows.
fn match_line_pitch(p: &Panel<'_>) -> f32 {
    22. + p.line_grow(14., false)
}

/// The height of a [`match_line`] card of `lines` lines (none: no card).
fn match_line_height(p: &Panel<'_>, lines: usize) -> f32 {
    if lines == 0 {
        0.
    } else {
        8. + lines as f32 * match_line_pitch(p)
    }
}

/// The match's throws and how quickly they were finished off, for the
/// results card; None when nobody was thrown.
fn finishes_line(kills: &[KillRecord]) -> Option<String> {
    let f = stats::thrown_to_killed(kills);
    (f.thrown > 0).then(|| {
        let median = f.median_ticks.map_or_else(
            || "none killed".to_owned(),
            |ticks| format!("median {:.1} s", ticks as f32 / peck_session::HZ as f32),
        );
        format!(
            "Killed after a throw: {} of {} · {median}",
            f.killed, f.thrown
        )
    })
}
/// Team Frag standings: the team totals on top, then each side's riders under
/// its own heading, leading side first. `scores` is sorted by frags.
#[allow(clippy::too_many_arguments)]
fn team_standings(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
    title: &str,
    live: bool,
) -> f32 {
    let (pings, left, width) = ping_column(live, left);
    let mut ping_rows = Vec::new();
    let (mint, copper) = team_totals(scores.iter().copied());
    let order = if copper > mint {
        [Team::Copper, Team::Mint]
    } else {
        [Team::Mint, Team::Copper]
    };
    // Rider rows each side can show; the viewer's row always stays.
    let per_team = (capacity.saturating_sub(2) / 2).max(1);
    let mut lines: Vec<(Team, Option<(usize, ScoreEntry)>)> = Vec::new();
    for team in order {
        lines.push((team, None));
        let members: Vec<_> = scores.iter().filter(|e| e.team() == Some(team)).collect();
        let own = members.iter().position(|e| e.id == rider);
        for line in 0..members.len().min(per_team) {
            let index = if line + 1 == per_team.min(members.len()) {
                own.filter(|index| *index >= per_team).unwrap_or(line)
            } else {
                line
            };
            lines.push((team, Some((index + 1, *members[index]))));
        }
    }
    // The team score sits a line height under the title, the headings and
    // rows under it.
    let drop = p.line_grow(24., true);
    let (head, under) = (drop + p.line_grow(22., true), board_drop(p).1 + drop);
    let height = 92. + under + lines.len() as f32 * 22.;
    p.ui.painter()
        .rect_filled(p.rect(left, top, width, height), 2., INK);
    p.text(left + 16., top + 9., 24., title, MINT, true);
    p.accessible_label(
        p.rect(left + 16., top + 9., 282., 25.),
        egui::Id::new(("standings title", title)),
        title,
    );
    team_score_line(p, left + 16., top + 40. + drop, 22., mint, copper);
    p.accessible_label(
        p.rect(left + 16., top + 40. + drop, 282., 26.),
        egui::Id::new(("standings teams", title)),
        &format!("Team score: Mint {mint}, Copper {copper}"),
    );
    p.text(left + 18., top + 70. + head, 12., "POS", PAPER, false);
    p.text(left + 58., top + 70. + head, 12., "RIDER", PAPER, false);
    let (scored, suffered) = score_columns();
    // Each heading keeps to its column, short of the ping's.
    p.text_in(
        (left + 200., top + 70. + head, 46.),
        12.,
        scored,
        PAPER,
        false,
    );
    p.text_in(
        (left + 250., top + 70. + head, 50.),
        12.,
        suffered,
        PAPER,
        false,
    );
    for (line, (team, row)) in lines.iter().enumerate() {
        let y = top + 86. + under + line as f32 * 22.;
        let Some((position, entry)) = row else {
            let members = scores.iter().filter(|e| e.team() == Some(*team)).count();
            let total = if *team == Team::Mint { mint } else { copper };
            team_glyph(
                p.ui.painter(),
                p.xy(left + 24., y + 10.),
                13. * p.scale,
                *team,
            );
            p.text(
                left + 40.,
                y + 1.,
                15.,
                &format!("{}  ·  {members} riders", team.name().to_uppercase()),
                team_ink(*team),
                true,
            );
            p.text(
                left + 212.,
                y + 1.,
                15.,
                &total.to_string(),
                team_ink(*team),
                true,
            );
            continue;
        };
        let mine = entry.id == rider;
        let ink = if mine { Color32::WHITE } else { PAPER };
        let name = race_name(scores, entry.id, usize::from(entry.rider));
        let you = if mine { ", you" } else { "" };
        p.accessible_label(
            p.rect(left + 16., y, 282., 22.),
            egui::Id::new(("standings rider", title, entry.id)),
            &format!(
                "{}, place {position}, {name}{you}, {}, {} deaths",
                team.name(),
                frag_count(entry.frags),
                stats::deaths(kills, entry.id)
            ),
        );
        team_glyph(
            p.ui.painter(),
            p.xy(left + 24., y + 10.),
            9. * p.scale,
            *team,
        );
        p.text(left + 36., y, 15., &position.to_string(), ink, false);
        p.fit_text(
            left + 58.,
            y,
            15.,
            (&name, if mine { "  (you)" } else { "" }),
            ink,
            mine,
            NAME_WIDTH,
        );
        p.text(left + 212., y, 15., &entry.frags.to_string(), ink, true);
        let deaths = stats::deaths(kills, entry.id).to_string();
        p.text(left + 267., y, 15., &deaths, ink, false);
        ping_rows.push((y, entry.id, ink));
    }
    if pings {
        ping_cells(p, left, top + 70. + head, &ping_rows);
    }
    top + height
}
/// The disc round the sight, in points before scaling, that a world
/// marker's plate keeps out of (round 20): the aim point stays clear.
pub(super) const RETICLE_KEEP_OUT: f32 = 48.;

/// Lift the pin above the destination while measuring range to its base.
/// With a `reticle`, the plate keeps out of its disc, its pointer still on
/// the destination.
#[allow(clippy::too_many_arguments)]
fn world_marker(
    p: &Panel<'_>,
    screen: Rect,
    m: &Menu<'_>,
    (target, height, guide): (glam::Vec3, f32, &str),
    upper_panel: Rect,
    lower_panels: &[Rect],
    reticle: Option<Pos2>,
) -> Rect {
    let Some(frame) = m.frame else {
        return Rect::NOTHING;
    };
    let delta = target - frame.own.pos;
    let distance = delta.length();
    let clip = m.matrix * crate::scene::graphics(target + glam::Vec3::Y * height).extend(1.);
    let tint = if matches!(guide, "YOUR OSTRICH" | "GATE" | "SEED POUCH") {
        MINT
    } else {
        ORANGE
    };
    let painter = p.ui.painter();
    let text = painter.layout_no_wrap(
        if guide == "AROUND THE BANK" {
            // This steering point moves along the wall as the rider rounds the bend.
            guide.to_owned()
        } else if guide == "YOUR OSTRICH"
            && let Some(level) = m.companion.and_then(|bird| bird.height_relation(delta))
        {
            format!("OSTRICH {}   {distance:.0} m", level.to_ascii_uppercase())
        } else {
            format!("{guide}   {distance:.0} m")
        },
        fonts::new(15. * p.scale, FontFamily::Name("Display".into())),
        PAPER,
    );
    let offset = target - m.viewpoint.position;
    let (sin, cos) = (f32::from(m.viewpoint.yaw) * std::f32::consts::PI / 32768.).sin_cos();
    let bearing = vec2(
        cos * offset.x - sin * offset.z,
        sin * offset.x + cos * offset.z,
    )
    .normalized();
    let extent = clip.x.abs().max(clip.y.abs()).max(0.001);
    let offscreen = (1. - clip.w / extent).clamp(0., 1.);
    let behind = (-bearing.y).max(0.) * offscreen;
    // Make space for the second line before fading the lettering in.
    let extra = (behind / 0.24).min(1.) * 15. * p.scale;
    let cue = ((behind - 0.24) / 0.2).clamp(0., 1.);
    let size = text.size() + vec2(20., 7.) * p.scale + vec2(0., extra);
    let safe = Rect::from_min_max(
        screen.min + vec2(size.x * 0.5 + 28. * p.scale, 184. * p.scale),
        screen.max - vec2(size.x * 0.5 + 28. * p.scale, 122. * p.scale),
    );
    let gap = size.y * 0.5 + 9. * p.scale;
    let (preferred, edge_direction) = marker_anchor(screen, safe, clip, bearing, offscreen, gap);
    let center = marker_position(safe, preferred, size, p.scale, upper_panel, lower_panels);
    let center = reticle.map_or(center, |sight| {
        clear_of_reticle(safe, center, size, sight, RETICLE_KEEP_OUT * p.scale)
    });
    let pointer =
        edge_direction.unwrap_or_else(|| (preferred + vec2(0., gap) - center).normalized());
    let plate = Rect::from_center_size(center, size);
    let side = vec2(-pointer.y, pointer.x);
    let edge = center
        + pointer * 0.5
            / (pointer.x.abs() / size.x)
                .max(pointer.y.abs() / size.y)
                .max(f32::EPSILON);
    painter.add(egui::Shape::convex_polygon(
        vec![
            edge - side * 5. * p.scale,
            edge + side * 5. * p.scale,
            edge + pointer * 8. * p.scale,
        ],
        tint,
        Stroke::new(p.scale, INK),
    ));
    painter.rect_filled(plate, 2. * p.scale, INK);
    painter.galley(
        center - text.size() * 0.5 - vec2(0., extra * 0.5),
        text,
        PAPER,
    );
    if cue > 0. && frame.own.dead == 0 {
        painter.text(
            pos2(center.x, plate.bottom() - 2. * p.scale),
            Align2::CENTER_BOTTOM,
            "TURN BACK",
            fonts::new(12. * p.scale, FontFamily::Name("Display".into())),
            tint.gamma_multiply(cue),
        );
    }
    plate
}

/// Visible pins follow their world projection. Offscreen pins travel around the
/// sides and lower rim, meeting at bottom centre for a target directly behind.
fn marker_anchor(
    screen: Rect,
    safe: Rect,
    clip: glam::Vec4,
    bearing: egui::Vec2,
    offscreen: f32,
    gap: f32,
) -> (Pos2, Option<egui::Vec2>) {
    // Past the frustum edge, cap the projection before it reaches the near plane.
    let depth = clip.w.max(clip.x.abs()).max(clip.y.abs()).max(0.001);
    let projected =
        screen.center() + vec2(clip.x * screen.width(), -clip.y * screen.height()) / (2. * depth);
    let preferred = projected - vec2(0., gap);
    if offscreen == 0. {
        return (preferred, None);
    }

    // Keep a destination above or below the camera on its vertical edge when
    // it is straight ahead on the ground. Only sideways and rear bearings turn.
    let turn = offscreen * (1. - bearing.y.max(0.)).clamp(0., 1.);
    let direction = vec2(bearing.x, (-bearing.y).max(0.)).normalized();
    let horizon = screen.center().y;
    let rim = pos2(
        safe.center().x + direction.x * safe.width() * 0.5,
        horizon + direction.y * (safe.bottom() - horizon),
    );
    let edge = safe.clamp(preferred);
    let pointer = (projected - edge).normalized() * (1. - turn) + direction * turn;
    (edge.lerp(rim, turn), Some(pointer.normalized()))
}

/// Where a plate `size` big centred at `center` goes to keep out of the
/// disc of `radius` round the `sight`: slid straight out from the sight
/// (up when it sits dead on), or, when that leaves the `safe` area, the
/// nearest of up, down, left and right that stays in it.
fn clear_of_reticle(safe: Rect, center: Pos2, size: egui::Vec2, sight: Pos2, radius: f32) -> Pos2 {
    let clear = |at: Pos2| Rect::from_center_size(at, size).distance_to_pos(sight) >= radius;
    if clear(center) {
        return center;
    }
    let away = center - sight;
    let radial = if away.length() > 0.5 {
        away.normalized()
    } else {
        vec2(0., -1.)
    };
    // Far enough along `direction`, by halving: at `far` the plate is clear.
    let slide = |direction: egui::Vec2| {
        let (mut near, mut far) = (0., radius + size.length());
        for _ in 0..24 {
            let mid = (near + far) * 0.5;
            if clear(center + direction * mid) {
                far = mid;
            } else {
                near = mid;
            }
        }
        center + direction * far
    };
    let first = slide(radial);
    let inside = |at: Pos2| safe.expand(0.5).contains(at);
    if inside(first) {
        return first;
    }
    [vec2(0., -1.), vec2(0., 1.), vec2(-1., 0.), vec2(1., 0.)]
        .into_iter()
        .map(slide)
        .filter(|&at| inside(at))
        .min_by(|a, b| a.distance(center).total_cmp(&b.distance(center)))
        .unwrap_or(first)
}

/// Keep the plate and pointer clear of the HUD. The diagonal transition lets
/// a moving marker slide past a panel corner without jumping vertically.
fn marker_position(
    safe: Rect,
    preferred: Pos2,
    size: egui::Vec2,
    scale: f32,
    upper: Rect,
    lower: &[Rect],
) -> Pos2 {
    let mut center = safe.clamp(preferred);
    let padding = size * 0.5 + vec2(12., 12.) * scale;
    let beside =
        |panel: Rect| ((panel.left() - center.x).max(center.x - panel.right()) - padding.x).max(0.);
    let top = safe.top().max(upper.bottom() + padding.y - beside(upper));
    let bottom = lower.iter().fold(safe.bottom(), |edge, &panel| {
        edge.min(panel.top() - padding.y + beside(panel))
    });
    center.y = center.y.clamp(top.min(bottom), bottom);
    center
}

fn egg_gate_hint(s: &Snapshot, settings: &Settings) -> String {
    use peck_session::Weapon;
    let kit = s.own.kit;
    if kit.handheld() == Weapon::Egg {
        return format!(
            "Aim at your feet. Fire with {}.",
            settings.key(crate::controls::PRIMARY_FIRE)
        );
    }
    if let Some(index) = kit
        .slots
        .iter()
        .position(|slot| slot.weapon == Weapon::Egg && slot.ammo > 0)
    {
        let bind = if settings.bindings.raw(13 + index).is_empty() {
            8
        } else {
            13 + index
        };
        return format!("Equip the Egg Launcher with {}.", settings.key(bind));
    }
    if s.own.hp <= 20 {
        return format!(
            "Too little health to blast. {} restarts the lap.",
            settings.key(9)
        );
    }
    if settings.bindings.raw(11).is_empty() {
        return "Assign Training blast in Controls to finish.".into();
    }
    format!(
        "Out of eggs. Use {} for a grounded blast.",
        settings.key(11)
    )
}

fn compass_word(radians: f32) -> &'static str {
    let d =
        (radians + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
    if d.abs() < 0.55 {
        "ahead"
    } else if d.abs() > 2.59 {
        "behind"
    } else if d > 0. {
        "right"
    } else {
        "left"
    }
}

fn pickup_location(from: glam::Vec3, at: glam::Vec3, yaw: i16) -> String {
    let delta = at - from;
    let distance = delta.length();
    if distance < 1. {
        return "Here".into();
    }
    let direction = if delta.y.abs() >= 1. && delta.with_y(0.).length_squared() < 1. {
        if delta.y < 0. { "below" } else { "above" }
    } else {
        let bearing = delta.x.atan2(delta.z) - f32::from(yaw) * std::f32::consts::PI / 32768.;
        match (compass_word(bearing), bearing.cos() < -0.20) {
            ("left", true) => "back left",
            ("right", true) => "back right",
            (word, _) => word,
        }
    };
    format!("{distance:.0} m {direction}")
}

fn knocked_off(s: &Snapshot) -> bool {
    // Respawning also puts the jockey on foot, but starts a new life with no damage.
    const NOTICE_TICKS: u32 = 72;
    let r = &s.own;
    s.version >= 19
        && r.hp > 0
        && (1..=NOTICE_TICKS as u16 + 1).contains(&r.kit.foot_ticks)
        && r.hurt_tick > r.spawn_tick
        && s.tick
            .checked_sub(r.hurt_tick)
            .is_some_and(|age| age < NOTICE_TICKS)
}

#[derive(Clone, Copy)]
pub struct CompanionGuide {
    at: glam::Vec3,
    in_reach: bool,
    returning: bool,
    spooked: bool,
    /// Running toward the rider: whistled over (v45).
    coming: bool,
}

impl CompanionGuide {
    // A ledge matters when the height difference is outside saddle reach and
    // is a substantial part of the approach. A recalled bird comes to the rider.
    fn height_relation(self, delta: glam::Vec3) -> Option<&'static str> {
        let height = delta.y.abs();
        (!self.returning
            && height >= 2.5
            && delta.with_y(0.).length_squared() <= 9. * height * height)
            .then_some(if delta.y < 0. { "below" } else { "above" })
    }

    pub fn from_frames(s: &Snapshot, confirmed: &Snapshot) -> Option<Self> {
        if s.version < 19 || s.own.hp <= 0 || s.own.kit.foot_ticks == 0 {
            return None;
        }
        let bird = s
            .arena
            .objects
            .iter()
            .find(|o| o.id == s.arena.own_bird && o.kind.is_bird())?;
        let at = peck_session::unpack(bird.xyz);
        // The marker follows the visible model. The action uses the latest saddle position.
        let current = confirmed
            .arena
            .objects
            .iter()
            .find(|o| o.id == bird.id && o.kind.is_bird())?;
        Some(Self {
            at,
            in_reach: s
                .arena
                .map
                .can_mount(&s.own, peck_session::unpack(current.xyz)),
            spooked: current.spook_age(confirmed.version).is_some(),
            coming: current.spook_age(confirmed.version).is_some()
                && glam::Vec3::from(current.velocity.map(f32::from))
                    .dot(s.own.pos - peck_session::unpack(current.xyz))
                    > 0.,
            returning: bird.kind == peck_session::ObjectKind::ReturningBird,
        })
    }
}

fn remount_controls(settings: &Settings) -> String {
    match (settings.bound_key(4), settings.bound_key(6)) {
        (Some(jump), Some(use_key)) => format!("{jump} or {use_key}"),
        (Some(key), None) | (None, Some(key)) => key.into(),
        _ => "Bind Jump or Use in Controls".into(),
    }
}

fn remount_binding(settings: &Settings) -> Option<(&str, &'static str)> {
    settings
        .bound_key(4)
        .map(|key| (key, "Jump on"))
        .or_else(|| settings.bound_key(6).map(|key| (key, "Mount")))
}

fn remount_prompt(settings: &Settings, close: bool, recovering: bool) -> String {
    let Some((key, action)) = remount_binding(settings) else {
        return "Bind Jump or Use in Controls".into();
    };
    let when = if !close {
        " when close"
    } else if recovering {
        " when steady"
    } else {
        ""
    };
    format!("{key}  ·  {action}{when}")
}

struct CombatTip {
    title: &'static str,
    control: String,
    detail: String,
}

fn combat_tips(settings: &Settings) -> [CombatTip; 3] {
    combat_tips_for(settings, settings.twists, peck_session::VERSION, false)
}

/// The pause page's tips: for the match on screen (`playing`, its rules),
/// else the house rules. Basic training's pause then teaches the training
/// rules, not whatever the skirmish page was last set to.
fn pause_tips(
    settings: &Settings,
    playing: Option<(peck_session::Twists, u8)>,
    legacy_training: bool,
) -> [CombatTip; 3] {
    let (twists, version) = playing.unwrap_or((settings.twists, peck_session::VERSION));
    combat_tips_for(settings, twists, version, legacy_training)
}

/// How the movement keys move the bird under `twists`: the pause page's
/// controls list, which must agree with [`pause_tips`].
fn movement_label(twists: peck_session::Twists) -> &'static str {
    if twists.breakaway() {
        "Run and strafe"
    } else {
        "Move and strafe"
    }
}

/// [`combat_tips`] for a match on `twists`, such as Basic training's.
fn combat_tips_for(
    settings: &Settings,
    twists: peck_session::Twists,
    version: u8,
    legacy_training: bool,
) -> [CombatTip; 3] {
    let fire = settings.bound_key(crate::controls::PRIMARY_FIRE);
    let use_key = settings.bound_key(6);
    let joust = twists.joust_at(version);
    let peck_toggles = settings.press(crate::controls::PECK) == crate::controls::Press::Toggle;
    let charged = joust && version >= peck_session::WEAPONS_VERSION;
    let (peck_control, peck_detail) = if let Some(right) =
        settings.bound_key(crate::controls::GADGET)
        && charged
    {
        (
            format!("Tap or hold {right}"),
            format!(
                "With no gadget, tap to peck. Hold to charge: the head drops after a second, and a second more is full power, which takes out any rival you ride through.{}",
                settings
                    .bound_key(crate::controls::PECK)
                    .map_or(String::new(), |drop| format!(
                        " {drop} throws a gadget away."
                    ))
            ),
        )
    } else if let Some(peck) = settings.bound_key(7)
        && joust
        && peck_toggles
    {
        (
            settings.verb(crate::controls::PECK, peck),
            if twists.nobody_dies() {
                "Tap to lower the beak and peck a close rival, tap again to raise it. Beak down, ride through a rival at a trot or faster to joust them off."
            } else {
                "Tap to lower the beak and peck a close rival, tap again to raise it. Beak down, ride through a rival at a gallop to joust them: one blow, no shooting with the beak down."
            }
            .to_owned(),
        )
    } else if let Some(peck) = settings.bound_key(7)
        && joust
    {
        (
            format!("Tap or hold {peck}"),
            if twists.nobody_dies() {
                "Tap to peck a close rival. Hold to lower the beak, then ride through a rival at a trot or faster to joust them off."
            } else {
                "Tap to peck a close rival. Hold to lower the beak, then ride through a rival at a gallop to joust them: one blow, no shooting with the beak down."
            }
            .to_owned(),
        )
    } else if let Some(peck) = settings.bound_key(7) {
        let mut detail = "From the saddle, face a close rival with any weapon.".to_owned();
        if let Some(fire) = fire {
            detail.push_str(&format!(" {fire} also pecks with Laser Eyes."));
        }
        (peck.into(), detail)
    } else if let Some(fire) = fire {
        (
            fire.into(),
            "From the saddle, face a close rival with Laser Eyes selected. Bind Peck for other weapons.".into(),
        )
    } else {
        (
            "Bind Peck in Controls".into(),
            "From the saddle, face a close rival to peck.".into(),
        )
    };
    if twists.breakaway() {
        let keys = |i: usize| settings.bound_key(i).unwrap_or("?").to_owned();
        return [
            CombatTip {
                title: "Arena FPS",
                control: if settings.controller_active {
                    keys(0)
                } else {
                    format!("{} {} {} {}", keys(0), keys(2), keys(1), keys(3))
                },
                detail: format!(
                    "Strafe with momentum. Aim freely with the {}. {} to coast and look around. {} to recentre.",
                    if settings.controller_active { settings.controller_sticks.names().1 } else { "mouse" },
                    settings.verb(crate::steering::LOOK_AROUND, &keys(crate::steering::LOOK_AROUND)),
                    keys(crate::steering::RECENTRE)
                ),
            },
            CombatTip {
                title: "Speed kills",
                control: fire.map_or_else(|| "Bind Fire in Controls".into(), str::to_owned),
                detail: if twists.nobody_dies() {
                    "Below a trot nothing fires. At a trot the eyes fire in bursts, at a gallop they fire steadily, and running grows an egg until it glows."
                } else {
                    "Below a trot nothing fires. Ride at a gallop to fire steadily: the faster you ride, the harder every hit lands."
                }
                .into(),
            },
            CombatTip {
                title: "Crates and the EMP",
                control: if version >= CRATE_WEAPONS_VERSION && !legacy_training {
                    settings.gadget_binding(version).map_or_else(
                        || if settings.controller_active { "Bind Use in Controls" } else { "Bind Use gadget in Controls" }.into(),
                        str::to_owned,
                    )
                } else {
                    use_key.map_or_else(|| "Bind Use in Controls".into(), str::to_owned)
                },
                detail: if legacy_training {
                    format!(
                        "Gadgets drop far from the fight. Pick one up, then press {} to fire it. Crowd slowly and the EMP comes: ride out.",
                        use_key.map_or_else(|| "Use".to_owned(), |key| format!("{key} (Use)"))
                    )
                } else if version >= CRATE_WEAPONS_VERSION {
                    "Ride over landed parachute crates for weapons or gadgets. A gadget crate replaces or refills what you hold. Hold to hook a wall and tap for other gadgets. Ride out of EMP rings.".into()
                } else {
                    "Ride over a landed crate to collect a gadget. Press Use to activate it, or swap within 2.8 m of a landed crate. Ride out of EMP rings.".into()
                },
            },
        ];
    }
    let third = if twists.bunting() {
        CombatTip {
            title: "Bunting",
            control: use_key.map_or_else(|| "Bind Use in Controls".into(), str::to_owned),
            detail: "Any pad hands you a kit. Press Use in the saddle to string a line ahead. Slide under a line, or hop it."
                .into(),
        }
    } else if legacy_training {
        CombatTip {
            title: "Swap weapon",
            control: if let Some(use_key) = use_key {
                format!("Hold {use_key}")
            } else {
                "Bind Use in Controls".into()
            },
            detail: "When both slots are full, hold Use as you move over a different weapon."
                .into(),
        }
    } else {
        CombatTip {
            title: "Weapon pads",
            control: "Ride over a pad".into(),
            detail: "Egg, Seed and Zap pads equip or refill your pickup weapons.".into(),
        }
    };
    [
        CombatTip {
            title: if joust { "Peck and joust" } else { "Peck" },
            control: peck_control,
            detail: peck_detail,
        },
        CombatTip {
            title: "Remount",
            control: remount_controls(settings),
            detail: "Get beside your ostrich and remount for full health.".into(),
        },
        third,
    ]
}

/// Combat basics' card at the bottom right; returns its top.
fn combat_basics(
    p: &Panel<'_>,
    screen: Rect,
    settings: &Settings,
    playing: Option<(peck_session::Twists, u8)>,
    legacy_training: bool,
) -> f32 {
    let canvas_width = screen.width() / p.scale;
    let w = (canvas_width - 520.).min(424.);
    let painter = p.ui.painter();
    let tips = pause_tips(settings, playing, legacy_training);
    let paragraphs = tips.each_ref().map(|tip| {
        fit_layout(
            &painter,
            tip.detail.clone(),
            fonts::proportional(16. * p.scale),
            PAPER,
            (w - 32.) * p.scale,
        )
    });
    // A tip's paragraph sits under its title as the text size sets it.
    let title_room = tips
        .iter()
        .map(|tip| {
            p.line_galley(0., 20., tip.title, PAPER, true, None)
                .size()
                .y
                / p.scale
        })
        .fold(25f32, |room, title| room.max(title + 1.));
    // Each tip takes 68, or what a larger menu text size needs, its
    // paragraph clear of the rule above the next.
    let rows = paragraphs
        .each_ref()
        .map(|para| (title_room + para.size().y / p.scale + 6.).max(68.));
    // The first tip's rule keeps a line height under the heading.
    let head = 43. + p.line_grow(21., true);
    let h = head + 5. + rows.iter().sum::<f32>();
    let x = canvas_width - w - 20.;
    let y = screen.height() / p.scale - h - 20.;
    painter.rect_filled(
        p.rect(x, y, w, h),
        2.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 240),
    );
    p.text(x + 16., y + 10., 21., "COMBAT BASICS", MINT, true);
    let mut top = y + head;
    for ((tip, paragraph), row) in tips.into_iter().zip(paragraphs).zip(rows) {
        painter.line_segment(
            [p.xy(x + 16., top - 4.), p.xy(x + w - 16., top - 4.)],
            Stroke::new(p.scale, Color32::from_gray(78)),
        );
        p.text(x + 16., top, 20., tip.title, PAPER, true);
        painter.text(
            p.xy(x + w - 16., top + 2.),
            Align2::RIGHT_TOP,
            tip.control,
            fonts::proportional(16. * p.scale),
            MINT,
        );
        painter.galley(p.xy(x + 16., top + title_room), paragraph, PAPER);
        top += row;
    }
    y
}

/// Show visible rival chevrons and identify the first actor on the primary sightline.
fn mark_targets(
    p: &Panel<'_>,
    screen: Rect,
    s: &Snapshot,
    vp: glam::Mat4,
    sight: &peck_session::PrimarySight,
    markers: &[crate::rival_marker::TargetMarker],
    scores: &[ScoreEntry],
) -> Rect {
    let mut aimed = None;
    let mut bird_label = "Loose ostrich";
    for marker in markers {
        let selected = Some(marker.target) == sight.target;
        let (pos, height, rider) = match marker.target {
            AimTarget::Rider(id) => {
                let Some(r) = s
                    .others
                    .iter()
                    .find(|r| r.id == id && id != s.id && r.hp > 0)
                else {
                    continue;
                };
                // A chevron on the jockey behind a loose bird makes the bird look hostile.
                if !selected
                    && sight.target.is_some()
                    && r.sight_intersection(s.own.eye(), sight.direction).is_some()
                {
                    continue;
                }
                let height = if r.motion.crouched() {
                    1.18
                } else if r.mounted {
                    2.0
                } else {
                    1.52
                };
                (r.position(), height, Some(r))
            }
            AimTarget::LooseBird(id) => {
                if !selected || id == s.arena.own_bird {
                    continue;
                }
                let Some(o) = s
                    .arena
                    .objects
                    .iter()
                    .find(|o| o.id == id && o.kind.is_bird())
                else {
                    continue;
                };
                if o.spook_age(s.version).is_some() {
                    bird_label = "Spooked ostrich";
                }
                (peck_session::unpack(o.xyz), 1.65, None)
            }
        };
        let range = pos.distance(s.own.pos);
        if range > 64.
            || s.arena
                .map
                .occluded(s.own.eye(), pos + glam::Vec3::Y * height)
        {
            continue;
        }
        let Some(marker) = marker.pin(vp) else {
            continue;
        };
        let at =
            screen.center() + vec2(marker.x * screen.width(), -marker.y * screen.height()) * 0.5;
        let clearance = 6. + (12. - range).clamp(0., 8.);
        let pin = at - vec2(0., clearance * p.scale);
        let size = p.scale * if range < 24. { 3.5 } else { 2.8 };
        let painter = p.ui.painter();
        let tint = if rider.is_some() { ORANGE } else { MINT };
        let team = rider.and_then(|r| team_of(scores, r.id));
        let protected =
            selected && s.version >= 19 && rider.is_some_and(|r| r.motion.recovering_on_foot());
        if protected {
            let shield = [
                vec2(-1., -1.5),
                vec2(1., -1.5),
                vec2(1., -0.4),
                vec2(0., 0.5),
                vec2(-1., -0.4),
            ]
            .map(|offset| pin + offset * (size * 1.4));
            painter.add(egui::Shape::convex_polygon(
                shield.to_vec(),
                MINT,
                Stroke::new(1.5 * p.scale, INK),
            ));
        } else if let Some(team) = team {
            // Team Frag: a Mint diamond or a Copper chevron over every rider.
            team_glyph(painter, pin - vec2(0., size * 0.6), size * 2.6, team);
        } else {
            let chevron = vec![pin + vec2(-size, -size), pin, pin + vec2(size, -size)];
            painter.add(egui::Shape::line(
                chevron.clone(),
                Stroke::new(3.7 * p.scale, INK),
            ));
            painter.add(egui::Shape::line(chevron, Stroke::new(1.8 * p.scale, tint)));
        }
        if selected {
            aimed = Some((pin, rider, protected, team));
        }
    }
    if let Some((pin, rider, protected, team)) = aimed {
        let own_team = team_of(scores, s.id);
        let ally = team.is_some() && team == own_team;
        let name = rider.map_or_else(
            || bird_label.to_owned(),
            |r| {
                if s.practice {
                    return format!("Target {}", r.id.saturating_sub(1000));
                }
                let name = race_name(
                    scores,
                    r.id,
                    peck_session::Appearance::unpack(r.livery).rider,
                );
                if ally {
                    format!("{name}  ·  Teammate")
                } else if protected {
                    format!("{name}  ·  Protected")
                } else if !r.mounted && s.version >= 19 {
                    format!("{name}  ·  {} HP", r.hp)
                } else {
                    name.into_owned()
                }
            },
        );
        let label = p.ui.painter().layout_no_wrap(
            name,
            fonts::proportional((12. * p.scale).max(10.)),
            PAPER,
        );
        let pad = 4. * p.scale;
        // A team nameplate leads with the side's glyph and takes its colour.
        let lead = if team.is_some() {
            label.size().y + 3. * p.scale
        } else {
            0.
        };
        let x = (pin.x - (label.size().x + lead) * 0.5).clamp(
            screen.left() + pad,
            (screen.right() - label.size().x - lead - pad).max(screen.left() + pad),
        );
        let at = pos2(x + lead, pin.y - label.size().y - 11. * p.scale);
        let plate = Rect::from_min_size(pos2(x, at.y), label.size() + vec2(lead, 0.))
            .expand2(vec2(4., 1.) * p.scale);
        p.ui.painter().rect_filled(plate, 2., INK);
        if let Some(team) = team {
            p.ui.painter().rect_stroke(
                plate,
                2.,
                Stroke::new(1.5 * p.scale, team_ink(team)),
                egui::StrokeKind::Inside,
            );
            team_glyph(
                p.ui.painter(),
                pos2(x + lead * 0.5, at.y + label.size().y * 0.5),
                label.size().y * 0.9,
                team,
            );
        }
        p.ui.painter().galley(at, label, PAPER);
        if let Some(rival) = rider.filter(|r| r.mounted || s.version < 19) {
            let health_fraction = f32::from(rival.hp) / if s.practice { 25. } else { 100. };
            let health = Rect::from_min_size(
                plate.left_bottom(),
                vec2(plate.width() * health_fraction.clamp(0., 1.), 2. * p.scale),
            );
            p.ui.painter().rect_filled(health, 0., ORANGE);
        }
        return plate.expand(3. * p.scale);
    }
    Rect::NOTHING
}

// Keep the plate attached to its pad as the player aims past it. Moving it
// to the opposite side of the sight makes it jump as the camera bobs.
fn pickup_plate(anchor: Pos2, size: egui::Vec2, aim: Pos2, scale: f32) -> (Rect, f32) {
    let center = anchor - vec2(0., size.y * 0.5 + 24. * scale);
    let plate = Rect::from_center_size(center, size);
    let t = ((plate.distance_to_pos(aim) / scale - 15.) / 8.).clamp(0., 1.);
    (plate, t * t * (3. - 2. * t))
}

/// Connect the fixed camera aim to a peck that reaches off to one side.
fn draw_reticle(
    painter: &egui::Painter,
    centre: Pos2,
    scale: f32,
    style: ReticleStyle,
    tint: Color32,
    peck: bool,
) {
    if peck {
        let weight = if style == ReticleStyle::Bold {
            1.35
        } else {
            1.
        };
        for side in [-1., 1.] {
            let points = [
                vec2(13. * side, -5.),
                vec2(7. * side, 0.),
                vec2(13. * side, 5.),
            ]
            .map(|offset| centre + offset * scale * weight);
            for (width, colour) in [(4., INK), (2., tint)] {
                painter.add(egui::Shape::line(
                    points.to_vec(),
                    Stroke::new(width * scale * weight, colour),
                ));
            }
        }
        return;
    }
    if style == ReticleStyle::Dot {
        painter.circle_filled(centre, (3.5 * scale).max(2.5), INK);
        painter.circle_filled(centre, (1.9 * scale).max(1.2), Color32::WHITE);
        return;
    }
    let (inner, outer, outline, fill, colour) = if style == ReticleStyle::Bold {
        let scale = scale.max(0.75);
        (
            5. * scale,
            15. * scale,
            6. * scale,
            2.8 * scale,
            Color32::WHITE,
        )
    } else {
        (4., 9., 3.5, 1.5, tint)
    };
    for direction in [vec2(1., 0.), vec2(-1., 0.), vec2(0., 1.), vec2(0., -1.)] {
        let line = [centre + direction * inner, centre + direction * outer];
        painter.line_segment(line, Stroke::new(outline, INK));
        painter.line_segment(line, Stroke::new(fill, colour));
    }
}

fn draw_peck_assist(painter: &egui::Painter, aim: Pos2, contact: Pos2, scale: f32, ink: Color32) {
    let offset = contact - aim;
    let distance = offset.length() / scale;
    if distance <= 18. {
        return;
    }
    let fade = ((distance - 18.) / 12.).min(1.);
    painter.circle_filled(aim, 3.2 * scale, INK.gamma_multiply(fade));
    painter.circle_stroke(
        aim,
        2.5 * scale,
        Stroke::new(scale, PAPER.gamma_multiply(fade)),
    );
    let spacing = (distance / 9.).max(22.);
    let dot_scale = scale.max(0.9);
    for index in 1..=8 {
        let along = index as f32 * spacing;
        let opacity = ((distance - along - 20.) / 12.).clamp(0., 1.);
        if opacity == 0. {
            break;
        }
        let at = aim + offset * (along / distance);
        painter.circle_filled(at, 2.1 * dot_scale, INK.gamma_multiply(opacity * 0.78));
        painter.circle_filled(at, 1.05 * dot_scale, ink.gamma_multiply(opacity * 0.78));
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum WeaponReadiness {
    Ready,
    Recovering { left: u8, duration: u8 },
    Cooling(u8),
    Charging(f32),
}

impl WeaponReadiness {
    /// Readiness under `rules`, the rules being played or replayed.
    fn current(primary: Weapon, rider: &peck_session::Rider, rules: peck_session::Balance) -> Self {
        // The authority advances both timers before accepting the next shot.
        if primary == Weapon::Laser && rider.overheat > 1 && rider.overheat >= rider.recharge {
            Self::Cooling(rider.overheat)
        } else if rider.recharge > 1 {
            Self::Recovering {
                left: rider.recharge,
                duration: rider.kit.last_weapon.refire_ticks(),
            }
        } else if primary == Weapon::Zap && rider.kit.charge > 0 && !rules.zap_arcs() {
            Self::Charging(
                f32::from(rider.kit.charge)
                    / f32::from(rules.charge_ticks(rider.laser_power()).max(1)),
            )
        } else {
            Self::Ready
        }
    }

    fn progress(self) -> f32 {
        match self {
            Self::Ready => 1.,
            Self::Recovering { left, duration } => 1. - f32::from(left) / f32::from(duration),
            Self::Cooling(left) => 1. - f32::from(left) / 90.,
            Self::Charging(progress) => progress,
        }
        .clamp(0., 1.)
    }

    fn tint(self) -> Color32 {
        match self {
            Self::Ready => PAPER,
            Self::Charging(_) => MINT,
            Self::Cooling(_) | Self::Recovering { .. } => ORANGE,
        }
    }
}

fn weapon_meter(
    primary: Weapon,
    r: &peck_session::Rider,
    readiness: WeaponReadiness,
) -> (String, f32, Color32) {
    let countdown = |ticks: u8| f32::from(ticks.div_ceil(6)) / 10.;
    let label = match readiness {
        WeaponReadiness::Cooling(left) => format!("COOLING  {:.1} s", countdown(left)),
        WeaponReadiness::Charging(_) => "CHARGING".into(),
        _ if primary == Weapon::Laser && r.kit.last_weapon == Weapon::Laser => {
            return ("HEAT".into(), r.heat / 100., ORANGE);
        }
        WeaponReadiness::Recovering { left, .. } => format!("READY IN  {:.1} s", countdown(left)),
        WeaponReadiness::Ready if primary == Weapon::Laser => {
            return ("HEAT".into(), r.heat / 100., ORANGE);
        }
        WeaponReadiness::Ready => return ("READY".into(), 1., MINT),
    };
    (label, readiness.progress(), readiness.tint())
}

fn weapon_slot_count(version: u8) -> usize {
    if version >= LOADOUT_VERSION { 4 } else { 3 }
}

impl Settings {
    fn weapon_slot_keys(&self) -> [&str; 4] {
        crate::controls::WEAPON_SLOTS.map(|action| self.key(action))
    }
}

/// A direct shortcut is optional. In particular, the fourth slot on
/// a default pad is reached by cycling, even when no button selects it.
struct SlotHints<'a> {
    direct: [Option<&'a str>; 4],
    cycle: Option<&'a str>,
    count: usize,
}

impl<'a> SlotHints<'a> {
    fn new(version: u8, key: impl Fn(usize) -> Option<&'a str>) -> Self {
        Self {
            direct: crate::controls::WEAPON_SLOTS.map(&key),
            cycle: key(crate::controls::CYCLE_WEAPON),
            count: weapon_slot_count(version),
        }
    }

    fn label(&self, index: usize) -> String {
        let compact = |name| match name {
            "D-pad left" => "D-left",
            "D-pad up" => "D-up",
            "D-pad right" => "D-right",
            "D-pad down" => "D-down",
            name => name,
        };
        match (self.direct[index], self.cycle) {
            (Some(key), _) => compact(key).into(),
            (None, Some(key)) => format!("{} cycle", compact(key)),
            (None, None) => "Unbound".into(),
        }
    }
}

/// Keep the actual bound button intact in small couch views. The two
/// labels are separate galleys, so measure them as they will be painted.
fn equipment_line(p: &Panel<'_>, rect: Rect, size: f32, key: &str, detail: &str, ink: Color32) {
    let painter = p.ui.painter();
    let pad = 4. * p.scale;
    let room = (rect.width() - 2. * pad).max(1.);
    let mut height = size * p.scale;
    loop {
        let font = fonts::new(height, FontFamily::Name("Display".into()));
        let head = painter.layout_no_wrap(key.into(), font.clone(), ink);
        let tail = painter.layout_no_wrap(detail.into(), font, ink);
        let width = head.size().x + tail.size().x;
        if width <= room || height <= 6. {
            let at = pos2(rect.left() + pad, rect.center().y - head.size().y * 0.5);
            let next = at + vec2(head.size().x, 0.);
            painter.galley(at, head, ink);
            painter.galley(next, tail, ink);
            return;
        }
        height = (height * (room / width).min(0.95)).max(6.);
    }
}

/// The fill identifies the active slot. Widen slots for custom key bindings.
fn loadout_strip(
    p: &Panel<'_>,
    right: f32,
    y: f32,
    kit: peck_session::Loadout,
    primary: Weapon,
    hints: SlotHints<'_>,
    grid: bool,
) -> Rect {
    let mut bounds = Rect::NOTHING;
    let painter = p.ui.painter();
    let mut edge = p.xy(right, y);
    for index in (0..hints.count).rev() {
        let active = usize::from(kit.selected) == index
            || index == 0 && kit.selected == peck_session::Loadout::SLING_SLOT;
        let slot = index
            .checked_sub(1)
            .and_then(|i| kit.slots.get(i))
            .filter(|slot| slot.ammo > 0);
        // Thrown under Nobody dies: nothing in hand.
        let name = if index == 0 && wording::knock_offs() && kit.foot_ticks > 0 {
            "—"
        } else if index == 0 && active {
            primary.label()
        } else if index == 0 {
            if kit.foot_ticks > 0 { "SLING" } else { "LASER" }
        } else {
            slot.map_or("—", |slot| slot.weapon.label())
        };
        let ink = if active {
            INK
        } else if name == "—" {
            Color32::from_gray(184)
        } else {
            PAPER
        };
        let detail = match slot {
            Some(slot) if hints.count == 4 => format!("{name} {}", slot.ammo),
            _ => name.to_owned(),
        };
        let fill = if active { MINT } else { INK };
        if grid {
            // In a narrow guest view the gauge owns the first 196 units.
            // Two rows leave the centre of the screen clear at full load.
            let width = ((right - 204. - 3.) * 0.5).clamp(1., 144.);
            let x = right - width - if index % 2 == 0 { width + 3. } else { 0. };
            let top = y + (index / 2) as f32 * 30.;
            let rect = p.rect(x, top, width, 27.);
            bounds = bounds.union(rect);
            painter.rect_filled(rect, 2. * p.scale, fill);
            equipment_line(
                p,
                rect,
                14.,
                &hints.label(index),
                &format!("  ·  {detail}"),
                ink,
            );
            continue;
        }
        let key =
            painter.layout_no_wrap(hints.label(index), fonts::proportional(13. * p.scale), ink);
        let label = painter.layout_no_wrap(
            detail,
            fonts::new(16. * p.scale, FontFamily::Name("Display".into())),
            ink,
        );
        let width = (key.size().x + label.size().x + 25. * p.scale).max(76. * p.scale);
        let rect = Rect::from_min_size(edge - vec2(width, 0.), vec2(width, 27. * p.scale));
        bounds = bounds.union(rect);
        painter.rect_filled(rect, 2. * p.scale, fill);
        let center = rect.center().y;
        let left = rect.left() + 7. * p.scale;
        let divider = left + key.size().x + 5. * p.scale;
        painter.galley(pos2(left, center - key.size().y * 0.5), key, ink);
        painter.line_segment(
            [
                pos2(divider, center - 6. * p.scale),
                pos2(divider, center + 6. * p.scale),
            ],
            Stroke::new(p.scale, ink.gamma_multiply(0.5)),
        );
        painter.galley(
            pos2(divider + 5. * p.scale, center - label.size().y * 0.5),
            label,
            ink,
        );
        edge.x = rect.left() - 3. * p.scale;
    }
    bounds
}

fn low_health(s: &Snapshot) -> bool {
    !s.practice
        && (1..=LOW_HEALTH).contains(&s.own.hp)
        && (s.version < 19 || s.own.kit.foot_ticks == 0)
}

fn draw_low_health_edges(painter: &egui::Painter, screen: Rect, scale: f32) {
    let mut mesh = egui::Mesh::default();
    let width = 36. * scale;
    let tint = ORANGE.gamma_multiply(0.32);
    let clear = Color32::TRANSPARENT;
    for (edge, step) in [(screen.left(), width), (screen.right(), -width)] {
        let first = mesh.vertices.len() as u32;
        for (fraction, color) in [(0., clear), (0.23, tint), (0.77, tint), (1., clear)] {
            let y = egui::lerp(screen.y_range(), fraction);
            mesh.colored_vertex(pos2(edge, y), color);
            mesh.colored_vertex(pos2(edge + step, y), clear);
        }
        for start in (first..first + 6).step_by(2) {
            mesh.add_triangle(start, start + 1, start + 2);
            mesh.add_triangle(start + 1, start + 3, start + 2);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

fn recovery_pad(s: &Snapshot) -> Option<usize> {
    if !low_health(s) {
        return None;
    }
    s.arena
        .map
        .pads()
        .iter()
        .enumerate()
        .filter(|(i, (item, _))| *item == peck_session::Item::Health && s.arena.timers[*i] == 0)
        .min_by(|(_, (_, a)), (_, (_, b))| {
            a.distance_squared(s.own.pos)
                .total_cmp(&b.distance_squared(s.own.pos))
        })
        .map(|(i, _)| i)
}

fn in_pickup_view(clip: glam::Vec4) -> bool {
    clip.w > 0. && clip.x.abs() <= clip.w * 0.91 && clip.y.abs() <= clip.w * 0.86
}

#[derive(Clone, Copy)]
struct RecoveryGuide {
    point: glam::Vec3,
    offscreen: bool,
    covered: bool,
    bearing: &'static str,
}

impl RecoveryGuide {
    fn at(
        s: &Snapshot,
        matrix: glam::Mat4,
        view: crate::scene::Viewpoint,
        point: glam::Vec3,
    ) -> Self {
        let marker = point + glam::Vec3::Y * PICKUP_MARKER_HEIGHT;
        let clip = matrix * crate::scene::graphics(marker).extend(1.);
        let delta = point - view.position;
        let angle = delta.x.atan2(delta.z) - f32::from(view.yaw) * std::f32::consts::PI / 32768.;
        Self {
            point,
            offscreen: !in_pickup_view(clip),
            covered: s.arena.map.occluded(s.own.eye(), marker),
            bearing: compass_word(angle),
        }
    }

    fn edge_pointer(self) -> bool {
        self.offscreen && !self.covered
    }

    fn caption(self, position: glam::Vec3) -> String {
        let distance = self.point.distance(position);
        if self.covered {
            format!(
                "Seed pouch {:.0} m {} · Behind cover",
                distance, self.bearing
            )
        } else if self.offscreen {
            format!("Seed pouch {:.0} m {}", distance, self.bearing)
        } else {
            format!("Seed pouch   {distance:.0} m")
        }
    }
}

// XL shares the Coop's north-up plan, including its scaled two-metre border.
fn course_uv(arena: peck_session::ArenaId, x: f32, z: f32) -> Pos2 {
    if let Some(spec) = arena.spec() {
        // A data arena's plan is its own footprint and a two-metre border.
        return pos2(
            0.5 + x / (spec.half.0 * 2. + 4.),
            0.5 - z / (spec.half.1 * 2. + 4.),
        );
    }
    let span = arena.scale_xz(glam::Vec3::new(140., 0., 222.));
    pos2(0.5 + x / span.x, 0.5 - z / span.z)
}

/// The baked map plans, in the order `circuit_map` picks them.
pub const PLANS: usize = 12;

const FULL_COURSE_MAP: Rect = Rect {
    min: Pos2::ZERO,
    max: pos2(1., 1.),
};

pub struct CircuitMapView {
    crop: Rect,
}

impl Default for CircuitMapView {
    fn default() -> Self {
        Self {
            crop: FULL_COURSE_MAP,
        }
    }
}

impl CircuitMapView {
    pub fn crop(&self) -> Rect {
        self.crop
    }

    pub fn update(&mut self, frame: &Snapshot, bird: Option<CompanionGuide>, dt: f32) {
        if frame.own.dead > 0 {
            self.crop = FULL_COURSE_MAP;
            return;
        }

        let rider = course_uv(frame.arena.map, frame.own.pos.x, frame.own.pos.z);
        let bird = bird.map(|bird| course_uv(frame.arena.map, bird.at.x, bird.at.z));
        let target = bird.map_or(FULL_COURSE_MAP, |bird| companion_map_crop(rider, bird));
        let weight = 1. - (-12. * dt).exp();
        let mut crop = Rect::from_min_max(
            self.crop.min.lerp(target.min, weight),
            self.crop.max.lerp(target.max, weight),
        );
        if crop.min.distance(target.min) < 0.001 && crop.max.distance(target.max) < 0.001 {
            crop = target;
        }
        if let Some(bird) = bird {
            // Widen immediately if smoothing would leave either symbol beyond the frame.
            let pair = Rect::from_two_pos(rider, bird);
            let span = crop
                .width()
                .max(pair.width() / 0.80)
                .max(pair.height() / 0.86);
            let room = vec2(0.401, 0.431) * span;
            let center = Rect::from_min_max(pair.max - room, pair.min + room).clamp(crop.center());
            crop = Rect::from_center_size(center, vec2(span, span));
        }
        self.crop = crop;
    }
}

fn companion_map_crop(rider: Pos2, bird: Pos2) -> Rect {
    let delta = bird - rider;
    // At close range one atlas texel is about one screen pixel. Widen the view
    // continuously for a distant recall, keeping both symbols inside its edges.
    let span = (delta.x.abs() / 0.80)
        .max(delta.y.abs() / 0.86)
        .clamp(0.25, 1.25);
    let margin = (span * 0.40).min(0.5);
    // Anchor the close view on the jockey. A nearby fleeing bird should move
    // across the terrain without dragging the terrain along behind it.
    let room = vec2(0.40, 0.43) * span;
    let center = Rect::from_min_max(bird - room, bird + room).clamp(rider);
    let center = pos2(
        center.x.clamp(margin, 1. - margin),
        center.y.clamp(margin, 1. - margin),
    );
    Rect::from_center_size(center, vec2(span, span))
}

fn circuit_map(
    p: &Panel<'_>,
    width: f32,
    s: &Snapshot,
    m: &Menu<'_>,
    recovery: Option<RecoveryGuide>,
    companion: Option<CompanionGuide>,
) -> Rect {
    let map = Rect::from_center_size(p.xy(width - 73., 91.), vec2(140., 222.) * (0.63 * p.scale));
    // A data arena's plan takes its own shape, hung from the same top edge.
    let map = s.arena.map.spec().map_or(map, |spec| {
        let tall = (spec.half.1 * 2. + 4.) / (spec.half.0 * 2. + 4.) * 140.;
        let shrink = (222. / tall).min(1.);
        let size = vec2(140., tall) * (shrink * 0.63 * p.scale);
        Rect::from_center_size(pos2(map.center().x, map.top() + size.y * 0.5), size)
    });
    let crop = m.circuit_crop;
    let projection = egui::emath::RectTransform::from_to(crop, map);
    let plot = |x, z| projection * course_uv(s.arena.map, x, z);
    let painter = p.ui.painter().with_clip_rect(map);
    let mut bounds = map.expand(3. * p.scale);
    p.ui.painter().rect_filled(bounds, 3., INK);
    // Drawing just the intersection keeps empty space beyond the rails clear.
    let terrain = crop.intersect(FULL_COURSE_MAP);
    let plan = match s.arena.map {
        peck_session::ArenaId::Clover => 3,
        peck_session::ArenaId::Serpent => 4,
        peck_session::ArenaId::Quarry => 5,
        peck_session::ArenaId::Polder => 6,
        peck_session::ArenaId::Cinder => 7,
        peck_session::ArenaId::CoopOval => 8,
        peck_session::ArenaId::Glacier => 9,
        peck_session::ArenaId::Flyover => 10,
        peck_session::ArenaId::Mesa => 11,
        map => peck_session::ArenaId::ORIGINAL
            .iter()
            .position(|&arena| arena == map)
            .unwrap_or(0), // XL uses the Coop plan.
    };
    painter.image(
        m.plans[plan],
        projection.transform_rect(terrain),
        terrain,
        Color32::WHITE,
    );
    if s.arena.map == peck_session::ArenaId::CoopXl {
        // The two pit roof ramps are the additions to the baked Coop plan.
        for ramp in s
            .arena
            .map
            .hulls()
            .iter()
            .filter(|h| h.name.starts_with("RAMP_PitSpur_"))
        {
            let footprint =
                Rect::from_two_pos(plot(ramp.min.x, ramp.min.z), plot(ramp.max.x, ramp.max.z));
            painter.rect_filled(footprint, 0., Color32::from_rgb(182, 169, 146));
        }
    }
    // What moves: a boulder as a disc, a log, gate or sail as the bar it is.
    for mover in s.arena.map.movers() {
        use peck_session::movers::Shape;
        let pose = mover.pose(s.tick, 0.);
        let hazard = Color32::from_rgb(242, 189, 20);
        match mover.shape {
            Shape::Sphere { radius } | Shape::Cylinder { radius, .. } => {
                let at = plot(pose.pos.x, pose.pos.z);
                let reach = (plot(pose.pos.x + radius, pose.pos.z).x - at.x).abs();
                painter.circle(
                    at,
                    reach.max(2.2 * p.scale),
                    hazard,
                    Stroke::new(p.scale, INK),
                );
            }
            Shape::Block { half } => {
                let (long, yaw) = if half.z > half.x {
                    (half.z, pose.yaw + std::f32::consts::FRAC_PI_2)
                } else {
                    (half.x, pose.yaw)
                };
                let reach = glam::Vec3::new(yaw.cos(), 0., yaw.sin()) * long;
                let ends = [pose.pos - reach, pose.pos + reach].map(|at| plot(at.x, at.z));
                painter.line_segment(ends, Stroke::new(3.4 * p.scale, INK));
                painter.line_segment(ends, Stroke::new(2. * p.scale, hazard));
            }
        }
    }
    let deck_detail = ((0.65 - crop.width()) / 0.13).clamp(0., 1.);
    if matches!(
        s.arena.map,
        peck_session::ArenaId::Coop | peck_session::ArenaId::CoopXl
    ) && deck_detail > 0.
    {
        use peck_session::coop_return::{HALF_DEPTH, HALF_WIDTH, decks_on, half_depth, inward_on};
        let fill = ORANGE.gamma_multiply(deck_detail);
        let outline = Stroke::new(p.scale, INK.gamma_multiply(deck_detail));
        for deck in decks_on(s.arena.map) {
            let forward = inward_on(s.arena.map, deck);
            let across = forward.cross(glam::Vec3::Y) * HALF_WIDTH;
            let depth = forward
                * if s.version >= 29 {
                    half_depth(deck)
                } else {
                    HALF_DEPTH
                };
            let corners = [
                deck - across - depth,
                deck - across + depth,
                deck + across + depth,
                deck + across - depth,
            ];
            let corners = corners.map(|at| plot(at.x, at.z));
            if map.intersects(Rect::from_points(&corners)) {
                painter.add(egui::Shape::convex_polygon(corners.to_vec(), fill, outline));
                let chevron = [
                    deck - across * 0.5 - depth * 0.37,
                    deck + depth * 0.43,
                    deck + across * 0.5 - depth * 0.37,
                ]
                .map(|at| plot(at.x, at.z));
                painter.add(egui::Shape::line(chevron.to_vec(), outline));
            }
        }
    }
    let pads = s.arena.map.pads();
    let anchors = pads.map(|(item, point)| {
        if crate::pickups::pad_visible(s, item) {
            plot(point.x, point.z)
        } else {
            Pos2::new(f32::INFINITY, f32::INFINITY)
        }
    });
    let symbols = separate_map_pickups(anchors, map, p.scale);
    // Draw leaders beneath every symbol so a displaced pair keeps its bearings.
    for (anchor, symbol) in anchors.into_iter().zip(symbols) {
        if map.contains(anchor) && anchor.distance(symbol) > p.scale {
            painter.line_segment([anchor, symbol], Stroke::new(3. * p.scale, INK));
            painter.line_segment([anchor, symbol], Stroke::new(1.3 * p.scale, PAPER));
        }
    }
    for (i, &(item, point)) in pads.iter().enumerate() {
        if map.contains(anchors[i]) {
            let at = symbols[i];
            if recovery.is_some_and(|guide| guide.point == point) {
                painter.circle_filled(at, 6.1 * p.scale, INK);
                painter.circle_stroke(at, 6.1 * p.scale, Stroke::new(1.3 * p.scale, MINT));
            }
            draw_map_pickup(&painter, at, item, s.arena.timers[i] == 0, p.scale);
        }
    }
    if let Some(guide) = recovery {
        let caption = guide.caption(s.own.pos);
        let text = painter.layout_no_wrap(caption, fonts::proportional(13. * p.scale), MINT);
        let plate = Rect::from_min_size(
            map.right_bottom() + vec2(3. * p.scale - text.size().x - 12. * p.scale, 6. * p.scale),
            text.size() + vec2(12., 5.) * p.scale,
        );
        bounds = bounds.union(plate);
        p.ui.painter().rect_filled(plate, 2., INK);
        p.ui.painter()
            .galley(plate.center() - text.size() * 0.5, text, MINT);
    }
    if m.scoreboard {
        bounds = bounds.union(map_pickup_key(
            p,
            bounds.right_bottom(),
            crate::pickups::weapon_crate_rules(s),
        ));
    }
    let rows = m.team_rows();
    let everyone = !m.settings.accessibility.hide_far_riders;
    let seen = s
        .others
        .iter()
        .filter(|rider| rider.hp > 0)
        .map(|rider| (rider.id, peck_session::unpack(rider.xyz), true));
    // Riders behind a wall or too far to be sent in full still have a place.
    let unseen = s.spotted.iter().map(|spot| {
        let at = peck_session::unpack([spot.xz[0], 0, spot.xz[1]]);
        (spot.id, at, false)
    });
    for (id, pos, in_sight) in seen.chain(unseen) {
        let team = team_of(rows, id);
        // Teammates stay on the map at any range.
        let ally = team.is_some() && team == team_of(rows, s.id);
        let near = in_sight && pos.distance_squared(s.own.pos) < 60. * 60.;
        if id != s.id && (everyone || ally || near) {
            // A rider off the edge of a zoomed map waits on its rim.
            let at = map.shrink(3. * p.scale).clamp(plot(pos.x, pos.z));
            match team {
                Some(team) => team_glyph(&painter, at, 7.5 * p.scale, team),
                None => {
                    painter.circle_filled(at, 3.6 * p.scale, INK);
                    painter.circle_filled(at, 2.6 * p.scale, ORANGE);
                }
            }
        }
    }
    if let Some(cake) = &s.cake {
        cake_hud::map_icon(&painter, plot(cake.pos.x, cake.pos.z), p.scale);
    }
    // The Golden Goose's beacon (v71): a pulsing gold ring on the egg, or
    // on whoever carries it.
    if let Some(egg) = s
        .arena
        .objects
        .iter()
        .find_map(peck_session::GoldenEggView::from_object)
    {
        let at = map.shrink(4. * p.scale).clamp(plot(egg.pos.x, egg.pos.z));
        let pulse = 0.5 + 0.5 * (s.tick as f32 * 0.1).sin();
        painter.circle_filled(at, 4.2 * p.scale, INK);
        painter.circle_filled(at, 3.2 * p.scale, GOOSE_GOLD);
        painter.circle_stroke(
            at,
            (6. + 3. * pulse) * p.scale,
            Stroke::new(1.5 * p.scale, GOOSE_GOLD.gamma_multiply(1. - 0.6 * pulse)),
        );
    }
    let here = plot(s.own.pos.x, s.own.pos.z);
    if let Some(bird) = companion {
        let at = plot(bird.at.x, bird.at.z);
        // As the two centres meet, the ring surrounds the jockey's heading arrow.
        let radius = (7.5 - at.distance(here) / p.scale * 0.55).clamp(3.6, 7.5) * p.scale;
        painter.circle_stroke(at, radius, Stroke::new(3.4 * p.scale, INK));
        painter.circle_stroke(at, radius, Stroke::new(1.6 * p.scale, MINT));
    }
    let angle = s.own.yaw as f32 / 10430.378;
    let forward = vec2(angle.sin(), -angle.cos());
    let side = vec2(-forward.y, forward.x);
    p.ui.painter().add(egui::Shape::convex_polygon(
        vec![
            here + forward * 6. * p.scale,
            here + (-forward * 3. + side * 3.6) * p.scale,
            here + (-forward * 3. - side * 3.6) * p.scale,
        ],
        MINT,
        Stroke::NONE,
    ));
    bounds
}

fn separate_map_pickups<const N: usize>(anchors: [Pos2; N], map: Rect, scale: f32) -> [Pos2; N] {
    let safe = map.shrink(5.5 * scale);
    let visible = anchors.map(|at| map.contains(at));
    let mut symbols = std::array::from_fn(|i| {
        if visible[i] {
            safe.clamp(anchors[i])
        } else {
            anchors[i]
        }
    });
    let gap = 13. * scale;
    for _ in 0..4 {
        for i in 0..N {
            if !visible[i] {
                continue;
            }
            for j in i + 1..N {
                let delta = symbols[j] - symbols[i];
                let distance = delta.length();
                if !visible[j] || distance >= gap {
                    continue;
                }
                let axis = if distance > f32::EPSILON {
                    delta / distance
                } else {
                    vec2(1., 0.)
                };
                let push = axis * ((gap - distance) * 0.5);
                symbols[i] = safe.clamp(symbols[i] - push);
                symbols[j] = safe.clamp(symbols[j] + push);
            }
        }
    }
    symbols
}

fn draw_map_pickup(painter: &egui::Painter, at: Pos2, item: Item, ready: bool, scale: f32) {
    let [r, g, b] = crate::equipment::pit_color(item);
    let tint = if ready {
        Color32::from(egui::Rgba::from_rgb(r, g, b))
    } else {
        Color32::from_gray(156)
    };
    let (fill, edge) = if ready { (tint, INK) } else { (INK, tint) };
    let stroke = Stroke::new(1.35 * scale, edge);
    let radius = 4.6 * scale;
    match item {
        Item::Egg | Item::Seed => {
            let (size, rounding) = if item == Item::Egg {
                (vec2(1.62, 2.), 4.6 * scale)
            } else {
                (vec2(1.78, 1.78), scale)
            };
            painter.rect(
                Rect::from_center_size(at, size * radius),
                rounding,
                fill,
                stroke,
                egui::StrokeKind::Middle,
            );
        }
        Item::Zap => {
            let points = [vec2(0., -1.), vec2(1., 0.), vec2(0., 1.), vec2(-1., 0.)];
            painter.add(egui::Shape::convex_polygon(
                points.map(|point| at + point * radius).to_vec(),
                fill,
                stroke,
            ));
        }
        Item::Health => {
            for (length, width, ink) in [(radius + scale, 4.3, INK), (radius, 2.65, tint)] {
                for axis in [vec2(length, 0.), vec2(0., length)] {
                    painter.line_segment([at - axis, at + axis], Stroke::new(width * scale, ink));
                }
            }
            if !ready {
                painter.circle_filled(at, 1.55 * scale, INK);
            }
        }
    }
}

fn map_pickup_key(p: &Panel<'_>, corner: Pos2, weapon_crates: bool) -> Rect {
    let bounds = Rect::from_min_size(
        corner + vec2(-123., 4.) * p.scale,
        vec2(123., if weapon_crates { 44. } else { 63. }) * p.scale,
    );
    let painter = p.ui.painter();
    painter.rect_filled(bounds, 3., INK);
    let entries: &[_] = if weapon_crates {
        &[
            (Item::Health, "Health", vec2(12., 12.), true),
            (Item::Health, "Refilling", vec2(12., 30.), false),
        ]
    } else {
        &[
            (Item::Egg, "Egg", vec2(12., 12.), true),
            (Item::Seed, "Seed", vec2(61., 12.), true),
            (Item::Zap, "Zap", vec2(12., 30.), true),
            (Item::Health, "Health", vec2(61., 30.), true),
            (Item::Seed, "Refilling", vec2(12., 51.), false),
        ]
    };
    for &(item, label, offset, ready) in entries {
        let at = bounds.min + offset * p.scale;
        draw_map_pickup(painter, at, item, ready, p.scale);
        painter.text(
            at + vec2(9., 0.) * p.scale,
            Align2::LEFT_CENTER,
            label,
            fonts::proportional(15. * p.scale),
            PAPER,
        );
    }
    bounds
}

/// Match copies of a character to their race numbers, even when the other copy is off screen.
fn team_ink(team: Team) -> Color32 {
    match team {
        Team::Mint => MINT,
        Team::Copper => COPPER,
    }
}

fn team_of(rows: &[ScoreEntry], id: u64) -> Option<Team> {
    rows.iter()
        .find(|row| row.id == id)
        .and_then(ScoreEntry::team)
}

/// The Team Frag target for this field, if the standings show teams.
fn team_target(rows: &[ScoreEntry]) -> Option<i16> {
    rows.iter()
        .any(|row| row.team().is_some())
        .then(|| wording::team_target(rows.len()))
}

/// A Mint diamond or a Copper chevron, centred in a square of `size`.
fn team_glyph(painter: &egui::Painter, center: Pos2, size: f32, team: Team) {
    let s = size * 0.5;
    match team {
        Team::Mint => {
            painter.add(egui::Shape::convex_polygon(
                vec![
                    center + vec2(0., -s),
                    center + vec2(s * 0.78, 0.),
                    center + vec2(0., s),
                    center + vec2(-s * 0.78, 0.),
                ],
                MINT,
                Stroke::new((size * 0.13).max(1.), INK),
            ));
        }
        Team::Copper => {
            let chevron = vec![
                center + vec2(-s * 0.86, -s * 0.5),
                center + vec2(0., s * 0.45),
                center + vec2(s * 0.86, -s * 0.5),
            ];
            painter.add(egui::Shape::line(
                chevron.clone(),
                Stroke::new(size * 0.44, INK),
            ));
            painter.add(egui::Shape::line(chevron, Stroke::new(size * 0.24, COPPER)));
        }
    }
}

/// "Mint 23 – 19 Copper" with each side's glyph, laid out from `(x, y)`.
/// Returns the right edge in panel units.
fn team_score_line(p: &Panel<'_>, x: f32, y: f32, size: f32, mint: i32, copper: i32) -> f32 {
    let painter = p.ui.painter();
    let font = fonts::new(size * p.scale, FontFamily::Name("Display".into()));
    let glyph = size * 0.62;
    team_glyph(
        painter,
        p.xy(x + glyph * 0.5, y + size * 0.55),
        glyph * p.scale,
        Team::Mint,
    );
    let text = painter.text(
        p.xy(x + glyph + 6., y),
        Align2::LEFT_TOP,
        format!("Mint {mint} – {copper} Copper"),
        font,
        PAPER,
    );
    let end = (text.right() - p.origin.x) / p.scale + 6.;
    team_glyph(
        painter,
        p.xy(end + glyph * 0.5, y + size * 0.55),
        glyph * p.scale,
        Team::Copper,
    );
    end + glyph
}

/// A rider's name for the banner and the feed, with a number when a character is shared.
pub(crate) fn rider_name(scores: &[ScoreEntry], id: u64, rider: u8) -> String {
    let character = usize::from(rider);
    if character < crate::garage::COUNCIL.len() {
        race_name(scores, id, character).into_owned()
    } else {
        format!("Rider {id}")
    }
}

pub(crate) fn graphics_tab(ctx: &egui::Context) -> bool {
    ctx.data(|data| {
        data.get_temp::<options::Tab>(options::tab_id())
            .unwrap_or_default()
    }) == options::Tab::Graphics
}

/// Positive values shift a staged shot by a fraction of half the viewport width.
/// Home carries the negative screen fraction of its paper card so the scene can frame
/// the rider using both panel edges, even when the render scale differs from the UI scale.
pub(crate) fn backdrop_pan(page: Page, points: egui::Vec2) -> f32 {
    let scale = interface_scale(points, false);
    match page {
        // Between the slanted panel and the standings board.
        Page::Results => 145. * scale / points.x.max(1.),
        // Centre the rider in the space to the right of the Graphics panel.
        Page::Advanced => 500. * scale / points.x.max(1.),
        Page::Home => -race::CARD_WIDTH * scale / points.x.max(1.),
        _ => 0.,
    }
}

/// The horizontal interval between Home's cards, in fractions of the screen.
pub(crate) fn home_backdrop_gap(left: f32) -> (f32, f32) {
    let gutter = 12.;
    let width = race::CARD_WIDTH / left;
    (
        (left + gutter / width).min(0.95),
        (1. - (race::PROGRESS_WIDTH + race::PROGRESS_MARGIN + gutter) / width).max(0.05),
    )
}

/// A rider as the standings, the death card and the killer marker name
/// them: the person's own name when the room knows it, else the character
/// (numbered when two riders share it).
fn race_name(scores: &[ScoreEntry], id: u64, character: usize) -> std::borrow::Cow<'static, str> {
    if let Some(person) = roster::name(id) {
        return person.into();
    }
    let shared = scores
        .iter()
        .any(|entry| entry.id != id && usize::from(entry.rider) == character);
    character_label(id, character, shared)
}

fn character_label(id: u64, character: usize, shared: bool) -> std::borrow::Cow<'static, str> {
    let name = &crate::garage::COUNCIL[character].name;
    if shared {
        format!("{name} #{id}").into()
    } else {
        name.as_str().into()
    }
}

/// Feed entries stay up this long after the frag.
const FEED_TICKS: u32 = 5 * 60;
const FEED_ROWS: usize = 5;
const FEED_WIDTH: f32 = 231.;
const FEED_ROW: f32 = 20.;

/// A rider in the tight kill feed: the person's name when the room's roster
/// knows it, else as [`race_name`].
fn feed_name(roster: &[ScoreEntry], id: u64, rider: u8) -> std::borrow::Cow<'static, str> {
    if let Some(person) = roster::name(id) {
        return person.into();
    }
    let character = usize::from(rider);
    if character < crate::garage::COUNCIL.len() {
        race_name(roster, id, character)
    } else {
        format!("Rider #{id}").into()
    }
}

/// Recent frags by anyone, plus unseats that involve the viewer, oldest first.
#[cfg(test)]
fn feed_entries(records: &[KillRecord], me: u64, tick: u32) -> Vec<&KillRecord> {
    latest_feed_entries(records, me, tick, FEED_ROWS)
}

/// [`feed_entries`], at most `most` of the latest.
fn latest_feed_entries(
    records: &[KillRecord],
    me: u64,
    tick: u32,
    most: usize,
) -> Vec<&KillRecord> {
    let mut rows: Vec<_> = records
        .iter()
        .rev()
        .take_while(|r| tick.saturating_sub(r.tick) < FEED_TICKS)
        .filter(|r| r.is_frag() || r.killer == me || r.victim == me || r.notice())
        .take(most)
        .collect();
    rows.reverse();
    rows
}

fn medal_tag(awards: &[MedalAward], seq: u32) -> Option<String> {
    let mut earned = awards.iter().filter(|a| a.seq == seq);
    let first = earned.next()?.label().to_uppercase();
    let more = earned.count();
    Some(if more > 0 {
        format!("{first} +{more}")
    } else {
        first
    })
}

/// One-line description of a feed entry for screen readers.
fn feed_sentence(r: &KillRecord, roster: &[ScoreEntry], awards: &[MedalAward]) -> String {
    let side =
        |id| team_of(roster, id).map_or_else(String::new, |team| format!(" ({})", team.name()));
    let killer = format!(
        "{}{}",
        feed_name(roster, r.killer, r.killer_rider),
        side(r.killer)
    );
    let victim = format!(
        "{}{}",
        feed_name(roster, r.victim, r.victim_rider),
        side(r.victim)
    );
    if r.notice() {
        return notice_words(r, &feed_name(roster, r.victim, r.victim_rider));
    }
    let verb = match (r.is_frag(), wording::knock_offs()) {
        (true, true) => "knocked off",
        (true, false) => "fragged",
        (false, _) => "unseated",
    };
    let mut line = format!("{killer} {verb} {victim} with {}", r.weapon.name());
    for award in awards.iter().filter(|a| a.seq == r.seq) {
        line.push_str(". ");
        line.push_str(&award.label());
    }
    line
}

/// The feed's line for a record nobody scored ([`KillRecord::notice`]):
/// `name` is its rider's.
fn notice_words(r: &KillRecord, name: &str) -> String {
    if r.goose_landing() {
        "THE GOLDEN GOOSE HAS LANDED".to_owned()
    } else if r.backfired() {
        format!("{name}'s Zap Cannon went BANG")
    } else {
        format!("{name} {}", obstacle_words(r))
    }
}

/// The feed's gold for the Golden Goose.
const GOOSE_GOLD: Color32 = Color32::from_rgb(255, 205, 60);

/// What an obstacle did to the victim of its record: "was flattened by a
/// boulder".
fn obstacle_words(r: &KillRecord) -> &'static str {
    use peck_session::movers::MoverKind;
    match r.obstacle_kind() {
        Some(MoverKind::Boulder) => "was flattened by a boulder",
        Some(MoverKind::Log) => "was swatted by a log",
        Some(MoverKind::Gate) => "was shut out by the gate",
        Some(MoverKind::Sail) => "was swept off by a sail",
        Some(MoverKind::Snowball) => "was flattened by a snowball",
        Some(MoverKind::WreckingBall) => "was clocked by the wrecking ball",
        Some(MoverKind::Ice) => "spun out on the ice",
        Some(MoverKind::Oil) => "spun out on the oil",
        None => "was struck by the arena",
    }
}

/// A small pictogram for each weapon, drawn inside a square of `size`.
fn weapon_glyph(painter: &egui::Painter, center: Pos2, size: f32, weapon: Weapon, ink: Color32) {
    let s = size * 0.5;
    let stroke = Stroke::new((size * 0.13).max(1.), ink);
    let at = |x: f32, y: f32| center + vec2(x, y) * s;
    match weapon {
        Weapon::Laser => {
            painter.circle_filled(at(-0.65, 0.), s * 0.3, ink);
            painter.line_segment([at(-0.25, -0.3), at(0.95, -0.3)], stroke);
            painter.line_segment([at(-0.25, 0.3), at(0.95, 0.3)], stroke);
        }
        Weapon::Egg => {
            let points = (0..14)
                .map(|n| {
                    let a = n as f32 / 14. * std::f32::consts::TAU;
                    let (sin, cos) = a.sin_cos();
                    let squash = if sin < 0. { 0.95 } else { 0.75 };
                    at(cos * 0.62, sin * squash)
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
        }
        Weapon::Seed => {
            for (x, y) in [(-0.5, 0.35), (0.5, 0.35), (0., -0.45)] {
                painter.circle_filled(at(x, y), s * 0.27, ink);
            }
        }
        Weapon::Zap => {
            let bolt = [at(0.3, -0.95), at(-0.45, 0.1), at(0.2, 0.1), at(-0.3, 0.95)];
            painter.add(egui::Shape::line(bolt.to_vec(), stroke));
        }
        Weapon::Peck => {
            let beak = vec![at(-0.8, -0.6), at(0.95, 0.), at(-0.8, 0.6)];
            painter.add(egui::Shape::convex_polygon(beak, ink, Stroke::NONE));
        }
        Weapon::Sling => {
            painter.line_segment([at(0., 0.95), at(0., 0.1)], stroke);
            painter.line_segment([at(0., 0.1), at(-0.6, -0.85)], stroke);
            painter.line_segment([at(0., 0.1), at(0.6, -0.85)], stroke);
        }
        Weapon::Lasso => {
            painter.circle_stroke(at(0.25, -0.25), s * 0.55, stroke);
            painter.line_segment([at(-0.2, 0.2), at(-0.9, 0.9)], stroke);
        }
        Weapon::Hook => {
            painter.line_segment([at(0., -0.95), at(0., 0.5)], stroke);
            painter.line_segment([at(0., 0.5), at(-0.6, 0.)], stroke);
            painter.line_segment([at(0., 0.5), at(0.6, 0.)], stroke);
        }
        Weapon::HotEgg => {
            painter.circle_filled(at(0., 0.15), s * 0.6, ink);
            painter.line_segment([at(0.2, -0.5), at(0.5, -0.95)], stroke);
        }
        Weapon::Rod => {
            let bolt = [
                at(0.3, -0.95),
                at(-0.35, 0.05),
                at(0.25, 0.05),
                at(-0.3, 0.95),
            ];
            for pair in bolt.windows(2) {
                painter.line_segment([pair[0], pair[1]], stroke);
            }
        }
        // A golden egg.
        Weapon::Goose => {
            let points = (0..14)
                .map(|n| {
                    let a = n as f32 / 14. * std::f32::consts::TAU;
                    let (sin, cos) = a.sin_cos();
                    let squash = if sin < 0. { 0.95 } else { 0.75 };
                    at(cos * 0.62, sin * squash)
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(points, ink, Stroke::NONE));
            painter.circle_filled(at(0.55, -0.7), s * 0.14, ink);
            painter.circle_filled(at(-0.6, -0.55), s * 0.1, ink);
        }
        // A warning triangle.
        Weapon::Hazard => {
            let sign = [at(0., -0.9), at(0.95, 0.8), at(-0.95, 0.8)];
            painter.add(egui::Shape::closed_line(sign.to_vec(), stroke));
            painter.line_segment([at(0., -0.3), at(0., 0.25)], stroke);
            painter.circle_filled(at(0., 0.55), s * 0.1, ink);
        }
    }
}

/// Lay out `text`, shortening it with an ellipsis until it fits `width`.
fn fitted(
    painter: &egui::Painter,
    text: &str,
    font: &FontId,
    color: Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    let mut chars: Vec<char> = text.chars().collect();
    while galley.size().x > width && chars.len() > 1 {
        chars.pop();
        let short: String = chars.iter().collect::<String>().trim_end().to_owned() + "…";
        galley = painter.layout_no_wrap(short, font.clone(), color);
    }
    galley
}

/// The kill feed, right-aligned at `right` from `top`. `me` is the rider
/// whose perspective it shows. Returns the panel, or nothing when empty.
fn kill_feed(
    p: &Panel<'_>,
    right: f32,
    top: f32,
    tick: u32,
    me: u64,
    records: &[KillRecord],
    roster: &[ScoreEntry],
    awards: &[MedalAward],
) -> Rect {
    feed_panel(
        p,
        (right, top),
        (tick, me),
        (records, roster, awards),
        FEED_ROWS,
        egui::Id::new("kill feed"),
    )
}

/// [`kill_feed`] of at most `most` rows, announced under `id`: a couch
/// guest's compact feed.
fn feed_panel(
    p: &Panel<'_>,
    (right, top): (f32, f32),
    (tick, me): (u32, u64),
    (records, roster, awards): (&[KillRecord], &[ScoreEntry], &[MedalAward]),
    most: usize,
    id: egui::Id,
) -> Rect {
    let rows = latest_feed_entries(records, me, tick, most);
    if rows.is_empty() {
        return Rect::NOTHING;
    }
    // Sizes in pixels, with floors that keep names legible in a small window.
    let px = |size: f32, floor: f32| (size * p.scale).max(floor);
    let row_height = px(FEED_ROW, 16.);
    let pad = px(4., 3.);
    let corner = p.xy(right, top);
    // Stay right of the centred elimination card and standings board.
    let centre_column = p.ui.max_rect().center().x + 160. * p.scale + 6.;
    let width = px(FEED_WIDTH, 200.).min(corner.x - centre_column).max(120.);
    let bounds = Rect::from_min_size(
        pos2(corner.x - width, corner.y),
        vec2(width, 2. * pad + rows.len() as f32 * row_height),
    );
    let painter = p.ui.painter();
    painter.rect_filled(bounds, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    let font = fonts::proportional(px(13., 11.));
    let tag_font = fonts::new(px(10., 8.5), FontFamily::Name("Display".into()));
    let gap = px(5., 4.);
    let glyph = px(13., 11.);
    for (i, r) in rows.iter().enumerate() {
        let row = Rect::from_min_size(
            bounds.min + vec2(0., pad + i as f32 * row_height),
            vec2(bounds.width(), row_height),
        );
        let age = tick.saturating_sub(r.tick);
        // Fade out over the last second.
        let fade = ((FEED_TICKS - age.min(FEED_TICKS)) as f32 / 60.).clamp(0.25, 1.);
        let mine = r.killer == me;
        let against = r.victim == me;
        if against {
            painter.rect_filled(
                row.shrink2(vec2(px(2., 2.), 1.)),
                2.,
                ORANGE.gamma_multiply(0.3 * fade),
            );
        }
        if mine || against {
            let bar = Rect::from_min_size(
                row.min + vec2(px(2., 2.), 2.),
                vec2(px(3., 2.5), row_height - 4.),
            );
            painter.rect_filled(
                bar,
                1.,
                (if mine { MINT } else { ORANGE }).gamma_multiply(fade),
            );
        }
        if r.notice() {
            // Nobody scored: the victim, a warning sign and what struck; a
            // Zap Cannon gone bang; or the Golden Goose's landing, in gold.
            let ink = if r.goose_landing() {
                GOOSE_GOLD
            } else if against {
                ORANGE
            } else {
                PAPER
            }
            .gamma_multiply(fade);
            let centre = row.center().y;
            let left = row.left() + px(10., 8.);
            weapon_glyph(
                painter,
                pos2(left + glyph * 0.5, centre),
                glyph,
                r.weapon,
                ink,
            );
            let name = feed_name(roster, r.victim, r.victim_rider);
            let line = notice_words(r, &name);
            let room = row.width() - px(18., 14.) - glyph - gap;
            let line = fitted(painter, &line, &font, ink, room);
            let at = pos2(left + glyph + gap, centre - line.size().y * 0.5);
            painter.galley(at, line, PAPER);
            continue;
        }
        let dim = if r.is_frag() { 1. } else { 0.62 };
        // Team Frag tints each name by side, teammates and rivals alike, and
        // marks it with the side's glyph.
        let killer_team = team_of(roster, r.killer);
        let victim_team = team_of(roster, r.victim);
        let marks = killer_team.is_some() || victim_team.is_some();
        let mark = if marks { px(10., 8.) } else { 0. };
        let ink = |own: bool, team: Option<Team>| {
            team.map_or(if own { MINT } else { PAPER }, team_ink)
                .gamma_multiply(fade * dim)
        };
        // Cake Thief counts an unseat of the cake carrier too.
        let medalled = r.is_frag() || r.has(peck_session::kill_flags::CAKE);
        let tag = if mine && medalled {
            medal_tag(awards, r.seq).map(|text| (text, MINT, INK))
        } else if !r.is_frag() {
            Some(("UNSEAT".to_owned(), Color32::from_gray(104), PAPER))
        } else if r.has(peck_session::kill_flags::JOUST) {
            Some(("JOUST".to_owned(), run_hud::CROWN_GOLD, INK))
        } else if r.has(peck_session::kill_flags::TRAP) {
            Some(("BUNTING".to_owned(), run_hud::CROWN_GOLD, INK))
        } else if let Some(word) = speed_word(r.killer_speed()) {
            let band = if word == "REDLINE" {
                peck_session::SpeedBand::Redline
            } else {
                peck_session::SpeedBand::Gallop
            };
            Some((word.to_owned(), band_shade(band), INK))
        } else {
            None
        };
        let tag = tag.map(|(text, fill, color)| {
            (
                painter.layout_no_wrap(text, tag_font.clone(), color.gamma_multiply(fade)),
                fill,
            )
        });
        let tag_width = tag
            .as_ref()
            .map_or(0., |(g, _)| g.size().x + px(8., 6.) + gap);
        let names = row.width() - px(18., 14.) - glyph - 2. * gap - tag_width - 2. * mark;
        let killer = feed_name(roster, r.killer, r.killer_rider);
        let victim = feed_name(roster, r.victim, r.victim_rider);
        let killer = fitted(painter, &killer, &font, ink(mine, killer_team), names * 0.5);
        let victim = fitted(
            painter,
            &victim,
            &font,
            ink(against, victim_team),
            names - killer.size().x,
        );
        let centre = row.center().y;
        let mut cursor = row.left() + px(10., 8.);
        let height = killer.size().y;
        let width = killer.size().x;
        if let Some(team) = killer_team {
            team_glyph(
                painter,
                pos2(cursor + mark * 0.4, centre),
                mark * 0.85,
                team,
            );
        }
        cursor += mark;
        painter.galley(pos2(cursor, centre - height * 0.5), killer, PAPER);
        cursor += width + gap;
        let glyph_ink = if r.is_frag() {
            ORANGE
        } else {
            Color32::from_gray(184)
        };
        weapon_glyph(
            painter,
            pos2(cursor + glyph * 0.5, centre),
            glyph,
            r.weapon,
            glyph_ink.gamma_multiply(fade),
        );
        cursor += glyph + gap;
        if let Some(team) = victim_team {
            team_glyph(
                painter,
                pos2(cursor + mark * 0.4, centre),
                mark * 0.85,
                team,
            );
        }
        cursor += mark;
        painter.galley(pos2(cursor, centre - victim.size().y * 0.5), victim, PAPER);
        if let Some((galley, fill)) = tag {
            let size = galley.size() + vec2(px(8., 6.), px(3., 2.));
            let chip = Rect::from_min_size(
                pos2(row.right() - px(6., 4.) - size.x, centre - size.y * 0.5),
                size,
            );
            painter.rect_filled(chip, 2., fill.gamma_multiply(fade));
            painter.galley(chip.center() - galley.size() * 0.5, galley, PAPER);
        }
    }
    if let Some(newest) = rows.last() {
        p.announce(bounds, id, &feed_sentence(newest, roster, awards));
    }
    bounds
}

/// Whether this match's hits grow with the rider's speed: speed kills
/// (v57) and Nobody dies (v47).
fn speed_hits(s: &Snapshot) -> bool {
    !s.practice
        && ((s.version >= peck_session::SPEED_KILLS_VERSION && s.twists.speed_kills())
            || (s.version >= peck_session::SPEED_HITS_VERSION && s.twists.nobody_dies()))
}

/// The word for a scoring hit by a rider at `speed` m/s, when the speed
/// earns one: a gallop or the redline.
fn speed_word(speed: f32) -> Option<&'static str> {
    if speed >= peck_session::SpeedBand::REDLINE {
        Some("REDLINE")
    } else if speed >= peck_session::SpeedBand::GALLOP {
        Some("GALLOP")
    } else {
        None
    }
}

/// Banner text for a frag scored on `tick`, and the medals it earned.
/// The banner's word for a scoring hit.
fn banner_word() -> &'static str {
    if wording::knock_offs() {
        "KNOCK-OFF"
    } else {
        "FRAG"
    }
}

fn frag_banner_text(
    records: &[KillRecord],
    awards: &[MedalAward],
    me: u64,
    tick: u32,
    points: u8,
    roster: &[ScoreEntry],
) -> (String, Vec<String>) {
    let frags: Vec<_> = records
        .iter()
        .rev()
        .take_while(|r| r.tick >= tick)
        .filter(|r| r.tick == tick && r.killer == me && r.is_frag())
        .collect();
    let Some(last) = frags.first() else {
        // The reliable record can trail the snapshot by a moment.
        return (format!("{}  +{points}", banner_word()), Vec::new());
    };
    let victim = feed_name(roster, last.victim, last.victim_rider);
    let label = match frags.len() {
        1 => format!("{}  ·  {victim}  ·  {}", banner_word(), last.weapon.name()),
        n => format!(
            "{} ×{n}  ·  {victim} +{}  ·  {}",
            banner_word(),
            n - 1,
            last.weapon.name()
        ),
    };
    // Speed kills: a kill at a gallop or faster says so first.
    let fastest = frags.iter().map(|r| r.killer_speed()).fold(0., f32::max);
    let medals = speed_word(fastest)
        .map(|word| format!("{word}  ·  {fastest:.0} M/S"))
        .into_iter()
        .chain(
            awards
                .iter()
                .filter(|a| frags.iter().any(|r| r.seq == a.seq))
                .map(|a| a.label().to_uppercase()),
        )
        .collect();
    (label, medals)
}

/// The speed of `me`'s fastest scoring hit on `tick`, if any.
fn frag_speed(records: &[KillRecord], me: u64, tick: u32) -> Option<f32> {
    records
        .iter()
        .rev()
        .take_while(|r| r.tick >= tick)
        .filter(|r| r.tick == tick && r.killer == me && r.is_frag())
        .map(|r| r.killer_speed())
        .reduce(f32::max)
}

/// A dark label centred on `center`, with an optional medal strip below it.
fn banner_box(
    p: &Panel<'_>,
    center: Pos2,
    label: String,
    ink: Color32,
    medals: &[String],
    announce: bool,
) -> Rect {
    let painter = p.ui.painter();
    let px = |size: f32, floor: f32| (size * p.scale).max(floor);
    let text = painter.layout_no_wrap(label.clone(), fonts::proportional(px(14., 11.5)), ink);
    let size = vec2(text.size().x + px(22., 16.), px(22., 18.)).max(vec2(87., 22.) * p.scale);
    let mut bounds = Rect::from_center_size(center, size);
    painter.rect_filled(bounds, 2., INK);
    painter.galley(bounds.center() - text.size() * 0.5, text, ink);
    if !medals.is_empty() {
        let line = medals.join("  ·  ");
        let medal = painter.layout_no_wrap(
            line,
            fonts::new(px(13., 11.), FontFamily::Name("Display".into())),
            INK,
        );
        let size = medal.size() + vec2(px(14., 10.), px(5., 4.));
        let strip = Rect::from_center_size(
            pos2(center.x, bounds.bottom() + px(4., 3.) + size.y * 0.5),
            size,
        );
        painter.rect_filled(strip, 2., MINT);
        painter.galley(strip.center() - medal.size() * 0.5, medal, INK);
        bounds = bounds.union(strip);
    }
    if announce {
        let spoken = std::iter::once(label.replace('·', ","))
            .chain(medals.iter().cloned())
            .collect::<Vec<_>>()
            .join(". ");
        p.announce(bounds, egui::Id::new("frag banner"), &spoken);
    }
    bounds
}

/// "First Blood", "Double Frag ×2" … for the results card, in display order.
fn medal_items(records: &[KillRecord], me: u64) -> Vec<String> {
    // Speed kills: scoring hits at a gallop or faster lead the list.
    let fast = records
        .iter()
        .filter(|r| r.killer == me && r.is_frag() && speed_word(r.killer_speed()).is_some())
        .count();
    let fast = match fast {
        0 => None,
        1 => Some("Gallop Kill".to_owned()),
        n => Some(format!("Gallop Kill ×{n}")),
    };
    fast.into_iter()
        .chain(
            peck_session::medal_tally(&peck_session::medals(records, me))
                .into_iter()
                .map(|(medal, count)| {
                    if count > 1 {
                        format!("{} ×{count}", medal.name())
                    } else {
                        medal.name().to_owned()
                    }
                }),
        )
        .collect()
}

/// The medal list on a results card. Lines break between medals, and the
/// text shrinks, to a legible floor, until the list fits `height`.
fn medal_list(p: &Panel<'_>, x: f32, y: f32, width: f32, height: f32, items: &[String]) {
    p.ui.painter().text(
        p.xy(x, y),
        Align2::LEFT_TOP,
        "FRAG MEDALS",
        fonts::new((13. * p.scale).max(10.), FontFamily::Name("Display".into())),
        MINT,
    );
    let area = p.rect(x, y + 18., width, height - 18.);
    let painter = p.ui.painter().with_clip_rect(area);
    let separator = "  ·  ";
    let mut size = (15. * p.scale).max(12.);
    loop {
        let font = fonts::proportional(size);
        let measure = |text: &str| painter.layout_no_wrap(text.to_owned(), font.clone(), PAPER);
        let mut lines: Vec<String> = Vec::new();
        for item in items {
            match lines.last_mut() {
                Some(line)
                    if measure(&format!("{line}{separator}{item}")).size().x <= area.width() =>
                {
                    line.push_str(separator);
                    line.push_str(item);
                }
                _ => lines.push(item.clone()),
            }
        }
        let line_height = measure("Ag").size().y + 2.;
        if lines.len() as f32 * line_height <= area.height() || size <= 10. {
            let room = ((area.height() / line_height) as usize).max(1);
            if lines.len() > room {
                // Count what doesn't fit rather than clip it.
                let shown: usize = lines[..room]
                    .iter()
                    .map(|line| line.matches(separator).count() + 1)
                    .sum();
                lines.truncate(room);
                let last = lines.last_mut().unwrap();
                let mut kept: Vec<&str> = last.split(separator).collect();
                let mut hidden = items.len() - shown;
                loop {
                    let line = format!("{}{separator}+{hidden} more", kept.join(separator));
                    if kept.len() <= 1 || measure(&line).size().x <= area.width() {
                        *last = line;
                        break;
                    }
                    kept.pop();
                    hidden += 1;
                }
            }
            for (i, line) in lines.into_iter().enumerate() {
                painter.text(
                    area.min + vec2(0., i as f32 * line_height),
                    Align2::LEFT_TOP,
                    line,
                    font.clone(),
                    PAPER,
                );
            }
            return;
        }
        size -= 0.5;
    }
}

fn arena_briefing(map: peck_session::ArenaId) -> &'static str {
    if let Some(spec) = map.spec() {
        return spec.brief;
    }
    if map == peck_session::ArenaId::CoopXl {
        return "Build speed on the longer straights.";
    }
    let index = peck_session::ArenaId::ORIGINAL
        .iter()
        .position(|&arena| arena == map)
        .unwrap_or(0);
    crate::cup::LINES[index]
}

/// Arena cards to a column on the skirmish and host pages.
const ARENA_ROWS: usize = 5;

fn arena_keyboard(ui: &Ui, cards: &[egui::Id], selected: usize) -> (usize, bool) {
    let focus = ui.memory(|memory| memory.focused());
    let focused_card = cards.iter().position(|id| Some(*id) == focus);
    if focus.is_some() && focused_card.is_none() {
        return (selected, false);
    }

    let mut selected = selected;
    let mut cursor = focused_card.unwrap_or(selected);
    let mut moved = false;
    let mut launch = false;
    ui.input_mut(|input| {
        input.events.retain(|event| {
            let egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            if modifiers.any() {
                return true;
            }
            match key {
                egui::Key::ArrowUp | egui::Key::ArrowDown => {
                    if *key == egui::Key::ArrowDown {
                        cursor = (cursor + 1) % cards.len();
                    } else {
                        cursor = (cursor + cards.len() - 1) % cards.len();
                    }
                    selected = cursor;
                    moved = true;
                    false
                }
                // The cards stand in columns: across to the same row.
                egui::Key::ArrowLeft | egui::Key::ArrowRight => {
                    let across = if *key == egui::Key::ArrowRight {
                        cursor + ARENA_ROWS
                    } else {
                        cursor.wrapping_sub(ARENA_ROWS)
                    };
                    if across < cards.len() {
                        cursor = across;
                        selected = cursor;
                        moved = true;
                    }
                    false
                }
                egui::Key::Enter if cursor == selected => {
                    launch = true;
                    false
                }
                _ => true,
            }
        });
    });
    if moved {
        ui.memory_mut(|memory| {
            memory.request_focus(cards[selected]);
            memory.move_focus(egui::FocusDirection::None);
        });
    }
    (selected, launch)
}

/// Free-for-all, Team Frag or King of the Cake for an Arena skirmish, with
/// one line on the chosen mode below. Each option is a focusable radio
/// button: click it, or focus it with Tab (or the d-pad) and press Enter,
/// Space or the confirm button; Left and Right switch while focused.
/// The skirmish setup's line for `mode` with `bots` opponents: the same
/// targets the match will play to.
fn mode_description(mode: peck_session::Mode, bots: u8) -> String {
    use peck_session::{Mode, VERSION};
    let riders = usize::from(bots) + 1;
    match mode {
        Mode::FreeForAll => format!(
            "Every rider for themselves. First to {} {}.",
            wording::target(VERSION, riders),
            wording::point(2)
        ),
        Mode::Teams => format!(
            "Mint against Copper. First team to {} {}.",
            wording::team_target(riders),
            wording::point(2)
        ),
        Mode::Cake => format!(
            "Hold the cake to score a point a second. First to {}.",
            peck_session::cake_target_points(VERSION, riders)
        ),
    }
}

#[cfg(test)]
mod race_hud_tests {
    use super::*;

    fn kill(seq: u32, tick: u32, killer: u64, victim: u64) -> KillRecord {
        KillRecord {
            seq,
            tick,
            killer,
            victim,
            killer_rider: (killer % 8) as u8,
            victim_rider: (victim % 8) as u8,
            weapon: Weapon::Egg,
            flags: 0,
            speed: 140,
            distance: 120,
        }
    }

    #[test]
    fn the_feed_keeps_five_recent_frags_and_only_the_viewers_unseats() {
        let mut records: Vec<_> = (0..7).map(|n| kill(n, 100 + n, 1002, 1003)).collect();
        let mut theirs = kill(7, 107, 1004, 1005);
        theirs.flags = peck_session::kill_flags::UNSEAT;
        let mut mine = kill(8, 108, 1, 1005);
        mine.flags = peck_session::kill_flags::UNSEAT;
        records.extend([theirs, mine]);
        let rows: Vec<_> = feed_entries(&records, 1, 110)
            .iter()
            .map(|r| r.seq)
            .collect();
        assert_eq!(rows, [3, 4, 5, 6, 8]);
        // Entries leave five seconds after their frag.
        let rows: Vec<_> = feed_entries(&records, 1, 105 + FEED_TICKS)
            .iter()
            .map(|r| r.seq)
            .collect();
        assert_eq!(rows, [6, 8]);
        assert!(feed_entries(&records, 1, 108 + FEED_TICKS).is_empty());
    }

    #[test]
    fn the_frag_banner_names_the_victim_weapon_and_medals() {
        let records = [kill(0, 50, 1, 1003), kill(1, 90, 1, 1002)];
        let roster: Vec<_> = [1, 1002, 1003]
            .map(|id| ScoreEntry {
                team: 0,
                id,
                frags: 0,
                rider: (id % 8) as u8,
            })
            .to_vec();
        let awards = peck_session::medals(&records, 1);
        let (label, medals) = frag_banner_text(&records, &awards, 1, 90, 1, &roster);
        let victim = &crate::garage::COUNCIL[2].name;
        assert_eq!(label, format!("FRAG  ·  {victim}  ·  Egg Launcher"));
        assert_eq!(medals, ["DOUBLE FRAG"]);
        let (label, medals) = frag_banner_text(&records, &awards, 1, 50, 1, &roster);
        assert!(label.starts_with("FRAG  ·  "));
        assert_eq!(medals, ["FIRST BLOOD"]);
        // The snapshot can announce a frag before its record arrives.
        let (label, medals) = frag_banner_text(&records, &awards, 1, 120, 2, &roster);
        assert_eq!(label, "FRAG  +2");
        assert!(medals.is_empty());
        assert_eq!(medal_items(&records, 1), ["First Blood", "Double Frag"]);
        assert!(medal_items(&records, 1002).is_empty());
    }

    #[test]
    fn a_kill_at_a_gallop_says_so_on_the_banner_and_the_results() {
        let mut gallop = kill(0, 50, 1, 1003);
        gallop.speed = 246;
        let mut redline = kill(1, 90, 1, 1002);
        redline.speed = 315;
        let slow = kill(2, 130, 1, 1003);
        let records = [gallop, redline, slow];
        let roster: Vec<_> = [1, 1002, 1003]
            .map(|id| ScoreEntry {
                team: 0,
                id,
                frags: 0,
                rider: (id % 8) as u8,
            })
            .to_vec();
        let awards = peck_session::medals(&records, 1);
        let medals = |tick| frag_banner_text(&records, &awards, 1, tick, 1, &roster).1;
        assert_eq!(medals(50)[0], "GALLOP  ·  25 M/S");
        assert_eq!(medals(90)[0], "REDLINE  ·  32 M/S");
        assert!(!medals(130).iter().any(|m| m.contains("M/S")));
        assert_eq!(frag_speed(&records, 1, 90), Some(31.5));
        assert_eq!(medal_items(&records, 1)[0], "Gallop Kill ×2");
    }

    #[test]
    fn the_feed_fits_under_the_minimap_at_the_minimum_window_for_screen_readers() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        ctx.enable_accesskit();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(660., 440.));
        let records: Vec<_> = (0..5)
            .map(|n| {
                let mut r = kill(n, 100 + n, 1001 + u64::from(n), 1);
                r.killer_rider = 3;
                r.victim_rider = 3;
                r
            })
            .chain([kill(5, 106, 1, 1004)])
            .collect();
        let roster: Vec<_> = (1..=1008)
            .filter(|id| *id == 1 || *id > 1000)
            .map(|id| ScoreEntry {
                team: 0,
                id,
                frags: 0,
                rider: 3,
            })
            .collect();
        for large in [false, true] {
            let mut feed = Rect::NOTHING;
            let mut banner = Rect::NOTHING;
            let scale = interface_scale(screen.size(), large);
            let output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| {
                    let p = Panel {
                        ui,
                        origin: screen.min,
                        scale,
                    };
                    let w = screen.width() / scale;
                    // The minimap's lower edge, as `circuit_map` draws it.
                    let map_bottom = 91. + 222. * 0.63 * 0.5 + 3.;
                    let awards = peck_session::medals(&records, 1);
                    feed = kill_feed(
                        &p,
                        w - 20.,
                        map_bottom + 8.,
                        110,
                        1,
                        &records,
                        &roster,
                        &awards,
                    );
                    let (label, medals) = frag_banner_text(&records, &awards, 1, 106, 1, &roster);
                    banner = banner_box(
                        &p,
                        screen.center() + vec2(0., 35. * scale),
                        label,
                        PAPER,
                        &medals,
                        true,
                    );
                },
            );
            assert!(screen.contains_rect(feed), "{feed:?}");
            assert!(feed.width() <= (240. * scale).max(200.));
            // Clear of the centred elimination card and standings board.
            assert!(feed.left() > screen.center().x + 157. * scale, "{feed:?}");
            // Clear of the health and weapon readouts in the lower right.
            assert!(feed.bottom() < screen.bottom() - 110. * scale, "{feed:?}");
            assert!(screen.contains_rect(banner), "{banner:?}");
            assert!(!banner.intersects(feed));
            let nodes = output.platform_output.accesskit_update.unwrap().nodes;
            let spoken: Vec<_> = nodes
                .iter()
                .filter_map(|(_, node)| node.label().or(node.value()))
                .collect();
            assert!(
                spoken
                    .iter()
                    .any(|text| text.contains("fragged") && text.ends_with("with Egg Launcher")),
                "{spoken:?}"
            );
            assert!(
                spoken.iter().any(|text| text.starts_with("FRAG")),
                "{spoken:?}"
            );
        }
    }

    #[test]
    fn last_place_at_the_bottom_never_promises_an_easier_ride() {
        let mut s = Settings::default();
        for hint in ["lowest rung", "top two steps up"] {
            let moved = s.record_ride(4, 4);
            assert_eq!(
                s.next_ride_line(moved),
                format!("Next Ride: 3 ROOKIE BOTS · {hint}")
            );
        }
    }

    #[test]
    fn the_results_card_says_where_the_ride_ramp_goes_next() {
        use egui::accesskit::Role;
        let mut s = Settings::default();
        let moved = s.record_ride(2, 4);
        let mut shot = crate::ui::account::tests::shot(Page::Results, AccountView::default());
        shot.next_ride = Some(s.next_ride_line(moved));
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
        paint_page(&ctx, screen, &mut shot, &blank);
        let out = paint_page(&ctx, screen, &mut shot, &blank);
        let nodes = out.platform_output.accesskit_update.unwrap().nodes;
        let said = |text: &str| {
            nodes.iter().any(|(_, node)| {
                node.role() == Role::Label && node.value().is_some_and(|v| v.contains(text))
            })
        };
        assert!(said("Next Ride: 3 MIXED BOTS · up a step"));
        // Without a Ride behind it, no line.
        shot.next_ride = None;
        let out = paint_page(&ctx, screen, &mut shot, &blank);
        let nodes = out.platform_output.accesskit_update.unwrap().nodes;
        assert!(
            !nodes
                .iter()
                .any(|(_, node)| { node.value().is_some_and(|v| v.contains("Next Ride")) })
        );
    }

    #[test]
    fn the_field_guide_exposes_its_instructions_and_actions_to_screen_readers() {
        use egui::accesskit::Role;

        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        ctx.enable_accesskit();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(960., 660.));
        let output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let mut panel = Panel {
                    ui,
                    origin: screen.min,
                    scale: interface_scale(screen.size(), false),
                };
                let _ = field_guide(&mut panel, screen, 0., &Settings::default());
            },
        );
        let nodes = output.platform_output.accesskit_update.unwrap().nodes;
        assert!(nodes.iter().any(|(_, node)| {
            node.role() == Role::Label
                && node
                    .value()
                    .is_some_and(|value| value.contains("Move the mouse to look and aim."))
        }));
        assert!(
            nodes.iter().any(|(_, node)| {
                node.role() == Role::Button && node.label() == Some("Courses")
            })
        );
    }

    #[test]
    fn old_settings_keep_the_standard_reticle_and_comfort_preferences_round_trip() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"shake":0.8,"speed_fov":true}"#).unwrap();
        assert!(settings.accessibility.reticle == ReticleStyle::Standard);
        assert!(!settings.accessibility.reduce_motion);
        assert!(!settings.accessibility.reduce_flashes);
        // An older file, or one with an accessibility block from before the
        // lean, keeps the camera following the lean.
        assert!(settings.accessibility.camera_lean);
        let older: Settings =
            serde_json::from_str(r#"{"accessibility":{"reduce_motion":true}}"#).unwrap();
        assert!(older.accessibility.camera_lean && older.accessibility.reduce_motion);
        settings.accessibility.camera_lean = false;
        settings.accessibility.reticle = ReticleStyle::Dot;
        settings.accessibility.reduce_motion = true;
        settings.accessibility.reduce_flashes = true;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(restored.accessibility.reticle == ReticleStyle::Dot);
        assert!(restored.accessibility.reduce_motion);
        assert!(restored.accessibility.reduce_flashes);
        assert!(!restored.accessibility.camera_lean);
        assert_eq!(restored.shake, 0.8);
        assert!(restored.speed_fov);
    }

    #[test]
    fn close_coop_pickups_have_distinct_symbols_at_minimum_window_size() {
        use peck_session::ArenaId;

        let scale = 0.647;
        let map = Rect::from_min_size(Pos2::ZERO, vec2(140., 222.) * (0.63 * scale));
        let plot = egui::emath::RectTransform::from_to(FULL_COURSE_MAP, map);
        for arena in ArenaId::ALL {
            let anchors = arena
                .pads()
                .map(|(_, at)| plot * course_uv(arena, at.x, at.z));
            let symbols = separate_map_pickups(anchors, map, scale);
            for (i, &at) in symbols.iter().enumerate() {
                assert!(map.shrink(5. * scale).contains(at));
                assert!(at.distance(anchors[i]) < 6. * scale);
                for &other in &symbols[..i] {
                    assert!(at.distance(other) > 11. * scale, "{}", arena.title());
                }
            }
            if arena == ArenaId::Coop {
                assert!(anchors[0].distance(anchors[2]) < 5. * scale);
                assert_eq!(symbols[4], anchors[4]);
            }
        }
        let offscreen = map.right_bottom() + vec2(1., 1.);
        let inside = map.right_bottom() - vec2(1., 1.);
        let symbols = separate_map_pickups([inside, offscreen], map, scale);
        assert!(map.shrink(5. * scale).contains(symbols[0]));
        assert_eq!(symbols[1], offscreen);
    }

    #[test]
    fn flap_guidance_distinguishes_the_run_up_from_the_pass_under_the_bridge() {
        use glam::Vec3;

        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.arena.map = peck_session::ArenaId::Coop;
        frame.practice = true;
        frame.trial.start = 1;
        frame.trial.gate = 4;
        frame.trial.approach = 1;
        frame.tick = 50;
        frame.own.pos = Vec3::new(0.45, 0., 0.03);
        let mut visit = GateVisit::default();
        assert!(!visit.missed(Some(&frame)));
        frame.own.pos.z = 5.1;
        frame.tick += 35;
        assert!(!visit.missed(Some(&frame)));
        assert_eq!(
            practice_waypoint(&frame).map(|(_, label)| label),
            Some("BRIDGE RUN-UP")
        );
        frame.own.pos = Vec3::new(-19.6, 0., 0.5);
        assert_eq!(practice_waypoint(&frame), None);
        frame.own.pos = Vec3::new(-14.4, 1.30, 0.3);
        assert_eq!(practice_waypoint(&frame), None);

        frame.own.pos = Vec3::Y * 3.7;
        assert!(!visit.missed(Some(&frame)));
        assert_eq!(practice_waypoint(&frame), None);
        frame.own.pos.z = 6.;
        frame.tick += 20;
        assert!(visit.missed(Some(&frame)));
        frame.own.pos.y = 0.;
        assert!(!visit.missed(Some(&frame)));
        assert!(practice_waypoint(&frame).is_some());
    }

    #[test]
    fn pickup_direction_follows_view_yaw_and_names_vertical_offsets() {
        use glam::Vec3;

        let target = Vec3::Z * 3.;
        assert_eq!(pickup_location(Vec3::ZERO, target, 0), "3 m ahead");
        assert_eq!(pickup_location(Vec3::ZERO, target, 16384), "3 m left");
        assert_eq!(pickup_location(Vec3::ZERO, target, -16384), "3 m right");
        assert_eq!(pickup_location(Vec3::ZERO, target, 24576), "3 m back left");
        assert_eq!(
            pickup_location(Vec3::ZERO, target, -24576),
            "3 m back right"
        );
        assert_eq!(pickup_location(Vec3::ZERO, target, i16::MIN), "3 m behind");
        assert_eq!(
            pickup_location(Vec3::ZERO, Vec3::NEG_Y * 2., 0),
            "2 m below"
        );
        assert_eq!(pickup_location(Vec3::ZERO, Vec3::Y * 3., 0), "3 m above");
        assert_eq!(pickup_location(Vec3::ZERO, Vec3::Y * 0.5, 0), "Here");
    }

    #[test]
    fn a_fresh_profile_matches_the_display_and_a_saved_frame_limit_stays() {
        let mut fresh = Settings::default();
        fresh.match_display(Some(144_000));
        assert_eq!(fresh.cap, 144);
        // A profile from before this setting existed has no frame limit yet.
        let mut quiet: Settings = serde_json::from_str(r#"{"master_volume":0.0}"#).unwrap();
        quiet.match_display(Some(143_856));
        assert_eq!(quiet.cap, 144);
        let mut saved: Settings = serde_json::from_str(r#"{"cap":60}"#).unwrap();
        saved.match_display(Some(144_000));
        assert_eq!(saved.cap, 60);
        let mut unknown = Settings::default();
        unknown.match_display(None);
        assert_eq!(unknown.cap, 60);
        assert_eq!(display_cap(Some(59_940)), 60);
        assert_eq!(display_cap(Some(360_000)), 240);
        // An unset limit is not saved, so older builds keep their own default.
        let json = serde_json::to_string(&Settings::default()).unwrap();
        assert!(!json.contains("\"cap\""));
        assert!(
            serde_json::to_string(&fresh)
                .unwrap()
                .contains("\"cap\":144")
        );
    }

    #[test]
    fn an_existing_profile_keeps_its_graphics_quality_on_upgrade() {
        let previous: Settings =
            serde_json::from_str(r#"{"seen_opening":true,"texture":2,"shadows":0,"scale":0.65}"#)
                .unwrap();
        assert!(!previous.hardware_preset);
        assert_eq!(previous.texture, 2);
        assert_eq!(previous.shadows, 0);
        assert_eq!(previous.scale, 0.65);
        assert!(Settings::default().hardware_preset);
    }

    #[test]
    fn medium_caps_render_scale_at_the_1080p_window_size() {
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        GraphicsPreset::Medium.apply(&mut settings);
        assert_eq!(settings.scale, 0.9);
        assert!(GraphicsPreset::Medium.matches(&settings));

        settings.output = 2;
        GraphicsPreset::Medium.apply(&mut settings);
        assert_eq!(settings.scale, 0.75);
        assert_eq!(settings.texture, 1);
        assert!(settings.antialias);
        assert!(GraphicsPreset::Medium.matches(&settings));

        settings.scale = 0.9;
        assert!(!GraphicsPreset::Medium.matches(&settings));
    }

    #[test]
    fn ultra_round_trip_and_split_restore() {
        let mut settings = Settings::default();
        GraphicsPreset::Ultra.apply(&mut settings);
        settings.split_preset = Some(GraphicsPreset::Low);
        let mut settings: Settings =
            serde_json::from_str(&serde_json::to_string(&settings).unwrap()).unwrap();
        assert_eq!(GraphicsPreset::name_of(&settings), "Ultra");
        settings.visuals.materials = false;
        assert_eq!(GraphicsPreset::name_of(&settings), "Custom");
        let solo = Quality::read(&settings);
        settings.split_preset.unwrap().apply(&mut settings);
        assert_eq!(GraphicsPreset::name_of(&settings), "Low");
        solo.restore(&mut settings);
        assert_eq!(Quality::read(&settings), solo);
        assert_eq!(settings.split_preset, Some(GraphicsPreset::Low));
        assert_eq!(
            GraphicsPreset::recommended(wgpu::DeviceType::DiscreteGpu),
            GraphicsPreset::High
        );
    }

    #[test]
    fn larger_hud_reserves_room_for_controls_and_the_sight() {
        for size in [vec2(660., 440.), vec2(1280., 720.), vec2(1920., 1080.)] {
            let standard = interface_scale(size, false);
            let large = interface_scale(size, true);
            assert!(large > standard * 1.15);
            assert!(size.x / large >= 849.9);
            assert!(size.y / large >= 559.9);
        }
    }

    #[test]
    fn remap_pointer_buttons_leave_cancel_and_clear_clickable() {
        use egui::{Event, Modifiers, PointerButton};

        let button = |x| Rect::from_min_size(egui::pos2(x, 20.), egui::vec2(30., 20.));
        let menu = [button(0.), button(40.)];
        let event = |button, x, pressed| Event::PointerButton {
            pos: egui::pos2(x, 25.),
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        assert_eq!(
            binding_mouse(&[event(PointerButton::Primary, 10., true)], menu),
            None
        );
        assert_eq!(
            binding_mouse(&[event(PointerButton::Primary, 50., true)], menu),
            None
        );
        assert_eq!(
            binding_mouse(&[event(PointerButton::Primary, 90., false)], menu),
            None
        );
        assert_eq!(
            binding_mouse(&[event(PointerButton::Primary, 90., true)], menu),
            Some("MouseLeft")
        );
        assert_eq!(
            binding_mouse(&[event(PointerButton::Extra1, 90., true)], menu),
            Some("MouseBack")
        );
    }

    #[test]
    fn primary_menu_confirm_respects_keyboard_focus_and_modifiers() {
        use egui::{Event, Id, Key, Modifiers, RawInput};
        let check = |focus, modifiers, repeat| {
            let ctx = egui::Context::default();
            if focus {
                ctx.memory_mut(|memory| memory.request_focus(Id::new("focused control")));
            }
            let press = Event::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed: true,
                repeat: false,
                modifiers,
            };
            let mut accepted = false;
            let input = RawInput {
                events: vec![press],
                ..Default::default()
            };
            if repeat {
                let _ = ctx.run_ui(input.clone(), |_| {});
            }
            let _ = ctx.run_ui(input, |ui| {
                accepted = unfocused_confirm(ui);
            });
            accepted
        };
        assert!(check(false, Modifiers::NONE, false));
        assert!(!check(true, Modifiers::NONE, false));
        assert!(!check(false, Modifiers::ALT, false));
        assert!(!check(false, Modifiers::NONE, true));
    }

    #[test]
    fn arrows_move_menu_focus_starting_from_the_primary_button() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        let labels = ["Enter the Cup", "Arena skirmish", "Movement course"];
        let press = |key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let frame = |events: Vec<egui::Event>| {
            let mut events = events;
            arrow_focus(&ctx, &mut events);
            let mut chosen = None;
            let _ = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let mut p = Panel {
                        ui,
                        origin: egui::Pos2::ZERO,
                        scale: 1.,
                    };
                    if p.primary_button(0., 0., 200., labels[0]) {
                        chosen = Some(0);
                    }
                    for (i, label) in labels.iter().enumerate().skip(1) {
                        if p.button(0., 50. * i as f32, 200., label, false) {
                            chosen = Some(i);
                        }
                    }
                },
            );
            (ctx.memory(|m| m.focused()), chosen)
        };
        assert_eq!(frame(vec![]), (None, None));
        let down = || press(egui::Key::ArrowDown);
        assert_eq!(frame(vec![down()]).0, Some(egui::Id::new(labels[1])));
        assert_eq!(frame(vec![down()]).0, Some(egui::Id::new(labels[2])));
        assert_eq!(frame(vec![press(egui::Key::Enter)]).1, Some(2));
        assert_eq!(
            frame(vec![press(egui::Key::ArrowUp)]).0,
            Some(egui::Id::new(labels[1]))
        );
    }

    #[test]
    fn leaving_a_live_match_takes_two_presses_within_three_seconds() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        let at = egui::pos2(50., 20.);
        let frame = |time: f64, click: bool| {
            let mut events = vec![egui::Event::PointerMoved(at)];
            if click {
                for pressed in [true, false] {
                    events.push(egui::Event::PointerButton {
                        pos: at,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            let mut left = false;
            let _ = ctx.run_ui(
                egui::RawInput {
                    events,
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let mut p = Panel {
                        ui,
                        origin: egui::Pos2::ZERO,
                        scale: 1.,
                    };
                    left = p.confirm_button(0., 0., 200., "Main menu", "Again to leave");
                },
            );
            left
        };
        // egui hit-tests against the previous frame's layout.
        assert!(!frame(-0.5, false));
        assert!(!frame(0., true), "the first press only arms the button");
        assert!(frame(1., true), "a second press inside the window leaves");
        assert!(!frame(2., true));
        assert!(!frame(5.5, false));
        assert!(!frame(6., true), "an expired press has to be repeated");
        assert!(frame(6.5, true));
    }

    #[test]
    fn arena_keys_follow_the_cards_and_respect_other_controls() {
        let cards = peck_session::ArenaId::ALL.map(|arena| egui::Id::new(("card", arena as u8)));
        let keys = |selected, focus, presses: &[(egui::Key, egui::Modifiers)]| {
            let ctx = egui::Context::default();
            if let Some(id) = focus {
                ctx.memory_mut(|memory| memory.request_focus(id));
            }
            let event = |&(key, modifiers)| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers,
            };
            let mut result = None;
            let _ = ctx.run_ui(
                egui::RawInput {
                    events: presses.iter().map(event).collect(),
                    ..Default::default()
                },
                |ui| {
                    result = Some((
                        arena_keyboard(ui, &cards, selected),
                        ui.input(|input| input.events.len()),
                    ));
                },
            );
            result.unwrap()
        };
        use egui::{Key, Modifiers};
        let down = (Key::ArrowDown, Modifiers::NONE);
        let up = (Key::ArrowUp, Modifiers::NONE);
        let enter = (Key::Enter, Modifiers::NONE);
        assert_eq!(keys(0, None, &[down, down, enter]), ((2, true), 0));
        let last = cards.len() - 1;
        assert_eq!(keys(0, None, &[up, enter]), ((last, true), 0));
        assert_eq!(keys(last, Some(cards[last]), &[down]), ((0, false), 0));
        // Across to the second column and back; nothing beyond it.
        let right = (Key::ArrowRight, Modifiers::NONE);
        let left = (Key::ArrowLeft, Modifiers::NONE);
        assert_eq!(keys(0, None, &[right]), ((ARENA_ROWS, false), 0));
        assert_eq!(keys(ARENA_ROWS, None, &[left]), ((0, false), 0));
        let lone = cards.len() - ARENA_ROWS;
        assert_eq!(keys(lone, None, &[right]), ((lone, false), 0));
        assert_eq!(keys(0, Some(cards[1]), &[enter]), ((0, false), 1));
        assert_eq!(
            keys(1, Some(egui::Id::new("opponents")), &[down, enter]),
            ((1, false), 2)
        );
        assert_eq!(
            keys(0, None, &[(Key::Enter, Modifiers::ALT)]),
            ((0, false), 1)
        );
    }

    #[test]
    fn camera_notice_distinguishes_a_selection_from_the_cover_override() {
        assert_eq!(camera_notice(RideCamera::Saddle, true, 0.), None);
        assert_eq!(
            camera_notice(RideCamera::Chase, false, 1.),
            Some(("Close chase", 1.))
        );
        assert_eq!(
            camera_notice(RideCamera::Wide, false, 0.125),
            Some(("Wide chase", 0.5))
        );
        assert_eq!(
            camera_notice(RideCamera::Wide, true, -3.),
            Some(("Wide chase · First person near cover", 1.))
        );
        assert_eq!(camera_notice(RideCamera::Wide, false, -3.), None);
        assert_eq!(
            camera_notice(RideCamera::Saddle, true, 1.),
            Some(("Saddle", 1.))
        );
    }

    #[test]
    fn a_marker_tracks_a_full_turn_across_the_rear_seam() {
        for (width, height, fov) in [(1200., 720., 78_f32), (660., 440., 90.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            let safe = screen.shrink2(vec2(width * 0.08, height * 0.22));
            let lens = crate::scene::projection(fov, width / height);
            let mut last: Option<Pos2> = None;
            for degree in -180_i32..=180 {
                let (side, forward) = (degree as f32).to_radians().sin_cos();
                let clip = lens * glam::vec4(side * 12., 1.25, -forward * 12., 1.);
                let offscreen =
                    (1. - clip.w / clip.x.abs().max(clip.y.abs()).max(0.001)).clamp(0., 1.);
                let (at, pointer) =
                    marker_anchor(screen, safe, clip, vec2(side, forward), offscreen, 17.);
                let at = safe.clamp(at);
                if degree.abs() == 180 {
                    assert!(at.distance(safe.center_bottom()) < 0.01);
                    assert!(pointer.unwrap().y > 0.999);
                }
                if degree == 0 {
                    assert!(pointer.is_none());
                    assert!((at.x - screen.center().x).abs() < 0.01);
                }
                if let Some(last) = last {
                    assert!(last.distance(at) < width * 0.025, "{degree}° at {width} px");
                }
                last = Some(at);
            }
            // Looking up can put a lower destination behind the near plane,
            // even though a rider is already facing its ground position.
            for vertical in [-1., 1.] {
                let (at, arrow) = marker_anchor(
                    screen,
                    safe,
                    glam::vec4(0., vertical, 0., -0.1),
                    vec2(0., 1.),
                    1.,
                    17.,
                );
                assert!((at.x - safe.center().x).abs() < 0.01);
                assert_eq!(arrow.unwrap().y, -vertical);
            }
        }
    }

    #[test]
    fn marker_plate_and_arrow_clear_panels_as_the_target_crosses_a_panel_corner() {
        let size = vec2(124., 27.);
        let safe = Rect::from_min_max(pos2(90., 184.), pos2(810., 558.));
        let map = Rect::from_min_max(pos2(745., 18.), pos2(880., 198.));
        let remount = Rect::from_min_max(pos2(20., 502.), pos2(285., 584.));
        let slots = Rect::from_min_max(pos2(624., 536.), pos2(880., 563.));
        for y in [100., 340., 640.] {
            let mut previous: Option<Pos2> = None;
            for x in 0..=900 {
                let target = pos2(x as f32, y);
                let center = marker_position(safe, target, size, 1., map, &[remount, slots]);
                let bounds = Rect::from_center_size(center, size).expand(8.5);
                for panel in [map, remount, slots] {
                    assert!(!panel.intersects(bounds), "{center:?} against {panel:?}");
                }
                if let Some(last) = previous {
                    assert!((center.y - last.y).abs() <= 1.01);
                }
                if y == 340. {
                    assert_eq!(center, safe.clamp(target));
                }
                previous = Some(center);
            }
        }
    }

    #[test]
    fn replay_drag_uses_the_release_event_even_if_the_pointer_has_moved_on() {
        use egui::{Event, Modifiers, PointerButton};
        let rect = Rect::from_min_max(pos2(10., 10.), pos2(110., 35.));
        let button = |x, pressed| Event::PointerButton {
            pos: pos2(x, 20.),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let moved = |x| Event::PointerMoved(pos2(x, 20.));
        let rail = ReplayTimeline {
            bounds: rect,
            span: rect,
            duration: 200,
            scale: 1.,
            fights: &[],
        };
        let scan = |events: &[Event], tick, held| {
            rail.input(events, tick, held, &mut None)
                .map(|input| match input {
                    TimelineInput::Scrub { tick, held } => (tick, held),
                    TimelineInput::Fight(_) => unreachable!(),
                })
        };
        assert_eq!(
            scan(
                &[button(60., true), button(60., false), moved(200.)],
                100,
                false
            ),
            Some((100, false))
        );
        assert_eq!(
            scan(
                &[
                    button(22., true),
                    moved(43.),
                    button(65., false),
                    moved(200.)
                ],
                0,
                false
            ),
            Some((110, false))
        );
        assert_eq!(
            scan(&[button(25., true), moved(60.)], 0, false),
            Some((100, true))
        );
        assert_eq!(
            scan(&[moved(125.), button(170., false), moved(12.)], 100, true),
            Some((200, false))
        );
        assert_eq!(
            scan(
                &[button(0., true), moved(55.), button(55., false)],
                100,
                false
            ),
            None
        );
        assert_eq!(
            scan(&[Event::WindowFocused(false), moved(40.)], 100, true),
            Some((100, false))
        );
    }

    #[test]
    fn replay_marker_clicks_respect_lanes_and_drags_release_at_the_cursor() {
        use egui::{Event, Modifiers, PointerButton};
        use peck_session::CombatMoment;
        let rect = Rect::from_min_max(pos2(10., 7.), pos2(110., 33.));
        let rail = ReplayTimeline {
            bounds: rect,
            span: rect,
            duration: 200,
            scale: 1.,
            fights: &[
                (
                    100,
                    CombatMoment {
                        frags: 1,
                        knocked_out: false,
                    },
                ),
                (
                    101,
                    CombatMoment {
                        frags: 0,
                        knocked_out: true,
                    },
                ),
                (
                    108,
                    CombatMoment {
                        frags: 0,
                        knocked_out: true,
                    },
                ),
            ],
        };
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut press = None;
        let at = pos2(61., 26.);
        assert_eq!(rail.fight_at(at).map(|m| m.0), Some(101));
        assert_eq!(rail.fight_at(pos2(61., 14.)).map(|m| m.0), Some(100));
        assert_eq!(rail.fight_at(pos2(64., 26.)).map(|m| m.0), Some(108));
        assert!(rail.fight_at(pos2(61., 20.)).is_none());
        assert_eq!(
            rail.input(&[button(at, true)], 30, false, &mut press),
            Some(TimelineInput::Scrub {
                tick: 101,
                held: true
            })
        );
        assert_eq!(
            rail.input(
                &[
                    button(pos2(62., 26.), false),
                    Event::PointerMoved(pos2(102., 26.))
                ],
                101,
                true,
                &mut press
            ),
            Some(TimelineInput::Fight(101))
        );
        assert_eq!(
            rail.input(
                &[
                    button(at, true),
                    Event::PointerMoved(pos2(83., 20.)),
                    button(at, false)
                ],
                101,
                false,
                &mut press,
            ),
            Some(TimelineInput::Scrub {
                tick: 102,
                held: false
            })
        );
    }

    #[test]
    fn close_peck_meter_uses_the_attack_timer_even_with_hot_laser_eyes() {
        let meter = |weapon, rider: &peck_session::Rider| {
            weapon_meter(
                weapon,
                rider,
                WeaponReadiness::current(weapon, rider, peck_session::Balance::current()),
            )
        };
        let mut r = peck_session::Rider::spawn(1, 0);
        r.overheat = 66;
        assert_eq!(meter(Weapon::Peck, &r).0, "READY");
        assert_eq!(meter(Weapon::Laser, &r).0, "COOLING  1.1 s");
        r.kit.last_weapon = Weapon::Peck;
        r.recharge = 31;
        assert_eq!(meter(Weapon::Peck, &r).0, "READY IN  0.6 s");
        r.overheat = 4;
        assert_eq!(meter(Weapon::Laser, &r).0, "READY IN  0.6 s");
        r.recharge = 1;
        assert_eq!(meter(Weapon::Peck, &r).0, "READY");
    }

    #[test]
    fn combat_reference_tracks_bindings_and_fallback_actions() {
        use crate::controls::{GADGET, KEYS, PRIMARY_FIRE};
        use peck_session::Twists;
        let mut settings = Settings::default();
        let legacy = |settings: &Settings| {
            combat_tips_for(settings, Twists::default(), LOADOUT_VERSION - 1, true)
        };
        let standard = |version| Some((Twists::STANDARD, version));
        assert_eq!(
            pause_tips(&settings, standard(CRATE_WEAPONS_VERSION), false)[2].control,
            "Right click"
        );
        let [peck, mount, swap] = legacy(&settings);
        assert_eq!(peck.control, "Q");
        assert!(
            peck.detail
                .contains("Left click also pecks with Laser Eyes")
        );
        assert_eq!(mount.control, "Space or F");
        assert_eq!(swap.control, "Hold F");

        let mut keys = KEYS.map(|(_, key)| key);
        keys[4] = "";
        keys[6] = "KeyG";
        keys[7] = "";
        keys[PRIMARY_FIRE] = "MouseRight";
        keys[GADGET] = "KeyH";
        settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
        let [peck, mount, swap] = legacy(&settings);
        assert_eq!(peck.control, "Right click");
        assert!(peck.detail.contains("Laser Eyes selected"));
        assert_eq!(mount.control, "G");
        assert_eq!(swap.control, "Hold G");
        assert_eq!(remount_prompt(&settings, true, false), "G  ·  Mount");
        assert_eq!(
            pause_tips(&settings, standard(CRATE_WEAPONS_VERSION), false)[2].control,
            "H"
        );
        assert_eq!(
            pause_tips(&settings, standard(LOADOUT_VERSION), false)[2].control,
            "G"
        );

        keys[6] = "";
        keys[PRIMARY_FIRE] = "";
        settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
        let [peck, mount, swap] = legacy(&settings);
        assert_eq!(peck.control, "Bind Peck in Controls");
        assert_eq!(mount.control, "Bind Jump or Use in Controls");
        assert_eq!(swap.control, "Bind Use in Controls");

        settings.controller_active = true;
        let [peck, mount, swap] = legacy(&settings);
        assert_eq!(peck.control, "RB");
        assert!(peck.detail.contains("RT also pecks"));
        assert_eq!(mount.control, "A or X");
        assert_eq!(swap.control, "Hold X");
        assert_eq!(remount_prompt(&settings, true, false), "A  ·  Jump on");
        let live = pause_tips(
            &settings,
            Some((Twists::default(), CRATE_WEAPONS_VERSION)),
            false,
        );
        assert_eq!(live[2].title, "Weapon pads");
        assert!(!live[2].detail.contains("hold Use"));

        let live = pause_tips(&settings, standard(CRATE_WEAPONS_VERSION), false);
        assert_eq!(live[2].control, "X");
        assert!(
            live[2]
                .detail
                .contains("parachute crates for weapons or gadgets")
        );
        assert!(live[2].detail.contains("Hold to hook a wall"));
        assert!(live[2].detail.contains("replaces or refills"));
        let replay = pause_tips(&settings, standard(LOADOUT_VERSION), false);
        assert!(replay[2].detail.contains("swap within 2.8 m"));
    }

    #[test]
    fn ranged_sight_separates_refire_cooling_and_charge() {
        use WeaponReadiness::*;
        let mut rider = peck_session::Rider::spawn(1, 0);
        rider.kit.last_weapon = Weapon::Laser;
        rider.recharge = 12;
        rider.heat = 80.;
        let laser = |rider: &peck_session::Rider| {
            WeaponReadiness::current(Weapon::Laser, rider, peck_session::Balance::current())
        };
        assert_eq!(
            laser(&rider),
            Recovering {
                left: 12,
                duration: 24
            }
        );
        assert_eq!(laser(&rider).progress(), 0.5);
        assert_eq!(weapon_meter(Weapon::Laser, &rider, laser(&rider)).1, 0.8);

        rider.overheat = 90;
        assert_eq!(laser(&rider).progress(), 0.);
        rider.overheat = 45;
        assert_eq!(laser(&rider), Cooling(45));
        assert_eq!(laser(&rider).progress(), 0.5);
        rider.overheat = 1;
        rider.recharge = 1;
        assert_eq!(laser(&rider), Ready);

        // The charged Zap, before the arc of v68.
        let rules = peck_session::Balance::at(peck_session::WEAPONS_VERSION - 1);
        rider.kit.charge = rules.charge_ticks(rider.laser_power()) / 2;
        assert_eq!(
            WeaponReadiness::current(Weapon::Zap, &rider, rules),
            Charging(0.5)
        );
        rider.kit.last_weapon = Weapon::Zap;
        rider.kit.charge = 0;
        rider.recharge = 45;
        let zap = WeaponReadiness::current(Weapon::Zap, &rider, rules);
        assert_eq!(
            zap,
            Recovering {
                left: 45,
                duration: 90
            }
        );
        assert_eq!(weapon_meter(Weapon::Zap, &rider, zap).0, "READY IN  0.8 s");
    }

    #[test]
    fn looking_across_a_pickup_fades_the_timer_without_moving_it() {
        for scale in [0.65, 1., 1.7] {
            let anchor = pos2(300., 200.);
            let size = vec2(67., 19.) * scale;
            let (plate, opacity) = pickup_plate(anchor, size, anchor, scale);
            assert_eq!(opacity, 1.);
            for (gap, expected) in [(25., 1.), (19., 0.5), (12., 0.)] {
                let aim = plate.center_bottom() + vec2(0., gap * scale);
                let (next, opacity) = pickup_plate(anchor, size, aim, scale);
                assert_eq!(next, plate);
                assert!((opacity - expected).abs() < 0.001);
            }
        }
    }

    #[test]
    fn identical_characters_keep_their_numbers_as_standings_change() {
        let mut scores = [
            ScoreEntry {
                team: 0,
                id: 8,
                frags: 1,
                rider: 0,
            },
            ScoreEntry {
                team: 0,
                id: 3,
                frags: 0,
                rider: 0,
            },
            ScoreEntry {
                team: 0,
                id: 1001,
                frags: 0,
                rider: 1,
            },
        ];
        for _ in 0..2 {
            assert!(race_name(&scores, 3, 0).ends_with(" #3"));
            assert!(race_name(&scores, 8, 0).ends_with(" #8"));
            assert_eq!(race_name(&scores, 1001, 1), crate::garage::COUNCIL[1].name);
            scores.reverse();
        }
    }

    #[test]
    fn a_loose_bird_on_another_level_reports_its_height() {
        use glam::Vec3;
        let bird = CompanionGuide {
            at: Vec3::ZERO,
            in_reach: false,
            returning: false,
            spooked: false,
            coming: false,
        };
        let ledge = Vec3::new(8., -9., 0.5);
        assert_eq!(bird.height_relation(ledge), Some("below"));
        assert_eq!(bird.height_relation(-ledge), Some("above"));
        assert_eq!(bird.height_relation(Vec3::Y * 1.5), None);
        assert_eq!(bird.height_relation(Vec3::new(50., 3., 0.)), None);
        assert_eq!(
            CompanionGuide {
                returning: true,
                ..bird
            }
            .height_relation(ledge),
            None
        );
    }

    #[test]
    fn the_ejection_notice_expires_from_the_hit_and_stays_off_at_respawn() {
        use peck_session::{Game, Rules};
        let mut s = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            37,
        )
        .snapshot(1001)
        .unwrap();
        s.tick = 133;
        s.own.spawn_tick = 20;
        s.own.hurt_tick = 100;
        s.own.kit.foot_ticks = 35;
        s.own.hp = 1;
        assert!(knocked_off(&s));
        s.own.kit.foot_ticks = 0;
        assert!(!knocked_off(&s));
        s.own.kit.foot_ticks = 73;
        s.tick = 171;
        assert!(knocked_off(&s));
        s.tick = 172;
        assert!(!knocked_off(&s));
        s.own.kit.foot_ticks = 2;
        s.own.spawn_tick = 172;
        assert!(!knocked_off(&s));
        s.own.hurt_tick = 173;
        s.tick = 176;
        s.own.hp = 0;
        assert!(!knocked_off(&s));
    }

    #[test]
    fn guide_remount_controls_follow_both_input_families_and_rules() {
        for controller_active in [false, true] {
            for twists in [peck_session::Twists(0), peck_session::Twists::STANDARD] {
                let settings = Settings {
                    controller_active,
                    twists,
                    ..Default::default()
                };
                assert_eq!(
                    remount_controls(&settings),
                    format!("{} or {}", settings.key(4), settings.key(6))
                );
                assert_ne!(
                    remount_controls(&settings),
                    settings.key(crate::controls::PRIMARY_FIRE)
                );
            }
        }
    }

    #[test]
    fn remount_hint_uses_an_available_binding() {
        let mut keys = crate::controls::KEYS.map(|(_, key)| key);
        for (jump, use_key, hint) in [
            ("KeyG", "KeyV", "G  ·  Jump on"),
            ("", "KeyV", "V  ·  Mount"),
            ("", "", "Bind Jump or Use in Controls"),
        ] {
            keys[4] = jump;
            keys[6] = use_key;
            let settings = Settings {
                bindings: serde_json::from_value(serde_json::json!(keys)).unwrap(),
                ..Default::default()
            };
            assert_eq!(remount_prompt(&settings, true, false), hint);
            assert_eq!(
                remount_controls(&settings),
                match (jump, use_key) {
                    ("", "") => "Bind Jump or Use in Controls",
                    ("", _) => "V",
                    _ => "G or V",
                }
            );
            for (close, recovering, suffix) in [
                (false, false, " when close"),
                (false, true, " when close"),
                (true, true, " when steady"),
            ] {
                let expected = if jump.is_empty() && use_key.is_empty() {
                    hint.to_owned()
                } else {
                    format!("{hint}{suffix}")
                };
                assert_eq!(remount_prompt(&settings, close, recovering), expected);
            }
        }
    }

    #[test]
    fn companion_guidance_checks_reach_and_cover_for_the_owners_bird() {
        use peck_session::{ArenaId, Game, ObjectKind, ObjectView, Rules, Vec3};
        let mut s = Game::new(
            Rules {
                bots: 1,
                map: ArenaId::RedGorge,
                ..Default::default()
            },
            7,
        )
        .snapshot(1001)
        .unwrap();
        s.own.pos = Vec3::new(-14., 0., -18.);
        s.own.hp = 1;
        s.own.kit.foot_ticks = 30;
        let bird = ObjectView {
            velocity: [0; 3],
            life_left: 0,
            id: 17,
            kind: ObjectKind::Bird,
            livery: 0,
            xyz: [-14 * 128, 0, -18 * 128],
            yaw: 0,
        };
        s.arena.own_bird = 18;
        s.arena.objects = vec![bird];
        assert!(CompanionGuide::from_frames(&s, &s).is_none());
        s.arena.objects.push(ObjectView {
            id: 18,
            kind: ObjectKind::ReturningBird,
            ..bird
        });
        for (x, reachable) in [(-16.75, false), (-15.5, true), (-11.875, false)] {
            // The mine wall occupies x = -13 to -12 on this part of the course.
            s.arena.objects[1].xyz[0] = (x * 128.) as i16;
            let guide = CompanionGuide::from_frames(&s, &s).unwrap();
            assert_eq!(guide.at.x, x);
            assert_eq!(guide.in_reach, reachable);
            assert!(guide.returning);
        }
        let mut confirmed = s.clone();
        confirmed.arena.objects[1].xyz[0] = (-15.5 * 128.) as i16;
        let guide = CompanionGuide::from_frames(&s, &confirmed).unwrap();
        assert_eq!(guide.at.x, -11.875);
        assert!(guide.in_reach);
        s.own.hp = 0;
        assert!(CompanionGuide::from_frames(&s, &s).is_none());
        s.own.hp = 100;
        s.own.kit.foot_ticks = 0;
        assert!(CompanionGuide::from_frames(&s, &s).is_none());
    }

    #[test]
    fn completed_laps_compare_against_the_record_from_before_the_run() {
        assert_eq!(CourseBest::default().finish(120).0, "First personal best");
        let best = CourseBest {
            ticks: 120,
            splits: None,
        };
        assert_eq!(best.finish(90).1, "0.50 s faster than your previous best");
        assert_eq!(best.finish(120).0, "Matched personal best");
        assert_eq!(best.finish(150).1, "0.50 s off your personal best");
        let splits = [60, 150, 200, 210, 255, 370, 450];
        assert_eq!(sector_ticks(&splits, 0), 60);
        assert_eq!(sector_ticks(&splits, 1), 90);
        assert_eq!(sector_ticks(&splits, 6), 80);
    }

    #[test]
    fn coop_xl_rails_align_with_the_coop_plan() {
        use peck_session::ArenaId::{Coop, CoopXl};
        for side in [-1., 1.] {
            let original = course_uv(Coop, side * 68., side * 109.);
            let xl = course_uv(CoopXl, side * 85., side * 136.5);
            assert!(original.distance(xl) < 1e-6);
        }
    }

    #[test]
    fn on_foot_map_keeps_the_jockey_and_mount_clear_of_the_edges() {
        let map = Rect::from_min_size(Pos2::ZERO, vec2(140., 222.) * 0.63);
        let uv = |x, z| course_uv(peck_session::ArenaId::Coop, x, z);
        for x in [-68., -35., 0., 35., 68.] {
            for z in [-109., -55., 0., 55., 109.] {
                let rider = uv(x, z);
                for bx in [-68., -10., x, 10., 68.] {
                    for bz in [-109., -10., z, 10., 109.] {
                        let bird = uv(bx, bz);
                        let crop = companion_map_crop(rider, bird);
                        let project = egui::emath::RectTransform::from_to(crop, map);
                        for point in [rider, bird] {
                            assert!(map.shrink(8.).contains(project * point));
                        }
                    }
                }
            }
        }
        let rider = uv(1., 0.);
        assert_eq!(companion_map_crop(rider, uv(1., 1.)).center(), rider);
        assert_eq!(companion_map_crop(rider, uv(10., 10.)).center(), rider);
    }

    #[test]
    fn minimap_eases_both_ways_and_widens_for_a_distant_recall() {
        let rules = peck_session::Rules {
            bots: 1,
            ..Default::default()
        };
        let mut frame = peck_session::Game::new(rules, 10).snapshot(1001).unwrap();
        frame.own.pos = glam::Vec3::new(-53., 0., 68.);
        let mut bird = CompanionGuide {
            at: frame.own.pos + glam::Vec3::X * 3.,
            in_reach: false,
            returning: false,
            spooked: false,
            coming: false,
        };
        let mut view = CircuitMapView::default();
        view.update(&frame, Some(bird), 1. / 60.);
        assert!((0.80..0.93).contains(&view.crop().width()));
        for _ in 0..40 {
            view.update(&frame, Some(bird), 1. / 60.);
        }
        assert!((view.crop().width() - 0.25).abs() < 0.001);

        view.update(&frame, None, 1. / 60.);
        assert!((0.33..0.46).contains(&view.crop().width()));
        for _ in 0..40 {
            view.update(&frame, None, 1. / 60.);
        }
        assert_eq!(view.crop(), FULL_COURSE_MAP);

        for _ in 0..40 {
            view.update(&frame, Some(bird), 1. / 60.);
        }
        bird.at = glam::Vec3::new(68., 0., -109.);
        bird.returning = true;
        view.update(&frame, Some(bird), 1. / 60.);
        let map = Rect::from_min_size(Pos2::ZERO, vec2(140., 222.) * 0.63);
        let project = egui::emath::RectTransform::from_to(view.crop(), map);
        for point in [frame.own.pos, bird.at] {
            assert!(
                map.shrink(8.)
                    .contains(project * course_uv(frame.arena.map, point.x, point.z))
            );
        }
        frame.own.dead = 1;
        view.update(&frame, None, 1. / 60.);
        assert_eq!(view.crop(), FULL_COURSE_MAP);
    }

    #[test]
    fn recovery_cue_tracks_available_health_and_clears_after_healing() {
        for map in peck_session::ArenaId::ALL {
            let rules = peck_session::Rules {
                bots: 1,
                map,
                ..Default::default()
            };
            let mut s = peck_session::Game::new(rules, 10).snapshot(1001).unwrap();
            s.own.pos = map.pads()[5].1;
            s.own.hp = 30;
            assert_eq!(recovery_pad(&s), Some(5));
            s.arena.timers[5] = 1;
            assert!(recovery_pad(&s).is_some_and(|i| i != 5));
            s.arena.timers.fill(1);
            assert_eq!(recovery_pad(&s), None);
            assert!(low_health(&s));
            s.arena.timers.fill(0);
            for hp in [0, 31, 100] {
                s.own.hp = hp;
                assert_eq!(recovery_pad(&s), None);
                assert!(!low_health(&s));
            }
            s.own.hp = 1;
            s.own.kit.foot_ticks = 45;
            assert!(!low_health(&s));
            assert_eq!(recovery_pad(&s), None);
            s.own.kit.foot_ticks = 0;
            s.practice = true;
            assert!(!low_health(&s));
            assert_eq!(recovery_pad(&s), None);
        }
    }

    #[test]
    fn pouch_guidance_uses_the_camera_and_keeps_cover_off_the_world_view() {
        use glam::{Mat4, Vec3};
        let mut s = peck_session::Game::new(
            peck_session::Rules {
                bots: 1,
                map: peck_session::ArenaId::Coop,
                ..Default::default()
            },
            10,
        )
        .snapshot(1001)
        .unwrap();
        s.own.pos = Vec3::new(-14.6, 0., -18.);
        let mut point = Vec3::new(-9.8, 0., -18.);
        let projection = |point, x| {
            Mat4::from_translation(
                Vec3::X * x - crate::scene::graphics(point + Vec3::Y * PICKUP_MARKER_HEIGHT),
            )
        };
        let mut view = crate::scene::Viewpoint {
            position: s.own.eye(),
            yaw: 16_384,
        };
        let covered = RecoveryGuide::at(&s, projection(point, 2.), view, point);
        assert!(!covered.edge_pointer());
        assert_eq!(
            covered.caption(s.own.pos),
            "Seed pouch 5 m ahead · Behind cover"
        );

        s.own.pos.z = -25.;
        point.z = -25.;
        view.position = s.own.eye();
        let ahead = RecoveryGuide::at(&s, projection(point, 0.), view, point);
        assert!(!ahead.edge_pointer());
        assert_eq!(ahead.caption(s.own.pos), "Seed pouch   5 m");

        view.yaw = -16_384;
        let behind = RecoveryGuide::at(&s, projection(point, 2.), view, point);
        assert!(behind.edge_pointer());
        assert_eq!(behind.caption(s.own.pos), "Seed pouch 5 m behind");
    }

    #[test]
    fn closing_tick_takes_precedence_over_a_respawn_on_the_same_tick() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.practice = false;
        s.own.dead = 120;
        let start = 2400;
        let heat_end = crate::cup::def(2).heat_ticks();
        for (heat, end) in [(Some(heat_end), heat_end), (None, start + MATCH_TICKS)] {
            s.tick = end - 121;
            assert_eq!(finish_during_knockout(&s, Some(start), heat), None);
            for left in [120, 90, 1, 0] {
                s.tick = end - left;
                assert_eq!(
                    finish_during_knockout(&s, Some(start), heat),
                    Some(left as u8)
                );
            }
        }
        assert_eq!(finish_during_knockout(&s, None, None), None);
        s.practice = true;
        assert_eq!(finish_during_knockout(&s, Some(start), None), None);
        s.practice = false;
        s.tick = start + 1;
        s.outcome = Some(s.id);
        assert_eq!(finish_during_knockout(&s, Some(start), None), Some(0));
    }

    #[test]
    fn team_frag_results_name_the_side_and_your_share() {
        let row = |id, frags, team| ScoreEntry {
            id,
            frags,
            rider: (id % 8) as u8,
            team,
        };
        // Four a side: Mint 24, Copper 19. Sorted by frags as the desktop does.
        let mut scores = vec![
            row(1001, 9, 1),
            row(1002, 8, 2),
            row(1, 7, 1),
            row(1003, 5, 2),
            row(1004, 5, 1),
            row(1005, 4, 2),
            row(1006, 3, 1),
            row(1007, 2, 2),
        ];
        assert_eq!(team_target(&scores), Some(24));
        let result = match_result(&scores, 1, 41).unwrap();
        assert_eq!(result.headline, "Mint wins  ·  you won");
        assert_eq!(result.team, Some(Team::Mint));
        assert_eq!(result.reason, "Team target reached");
        assert_eq!(
            result.placement,
            "Your part: 7 frags of 24  ·  29%  ·  #2 of 4 on Mint"
        );
        assert_eq!(
            result.detail.as_deref(),
            Some("Mint 24 – 19 Copper  ·  first to 24")
        );
        assert_eq!(
            match_result(&scores, 1002, 41).unwrap().headline,
            "Mint wins"
        );
        scores[1].frags = 13;
        let draw = match_result(&scores, 1, 41).unwrap();
        assert_eq!(draw.headline, "Draw  ·  24 all");
        assert_eq!(draw.team, None);
        // A free-for-all field has no team target.
        assert_eq!(team_target(&[row(1, 3, 0), row(2, 1, 0)]), None);
    }

    #[test]
    fn old_profiles_keep_free_for_all_and_the_mode_choice_is_saved() {
        let mut settings: Settings = serde_json::from_str("{\"bots\": 5}").unwrap();
        assert_eq!(settings.skirmish_mode, peck_session::Mode::FreeForAll);
        settings.skirmish_mode = peck_session::Mode::Teams;
        let saved = serde_json::to_vec(&settings).unwrap();
        let loaded: Settings = serde_json::from_slice(&saved).unwrap();
        assert_eq!(loaded.skirmish_mode, peck_session::Mode::Teams);
    }

    #[test]
    fn a_profile_from_before_speed_kills_moves_onto_it_once_and_house_rules_stay() {
        use peck_session::{Mode, Twists};
        let fresh = Settings::default();
        assert!(fresh.twists.standard() && !fresh.house_rules(false) && !fresh.house_rules(true));
        // A 0.9.54 profile: Nobody dies with Breakaway, Team Frag rooms.
        let old = format!(
            "{{\"bots\": 5, \"twists\": {}, \"skirmish_mode\": \"Cake\", \"lan_mode\": \"Teams\"}}",
            Twists::NOBODY_DIES | Twists::BREAKAWAY
        );
        let mut settings: Settings = serde_json::from_str(&old).unwrap();
        assert_eq!(settings.rules_version, 0);
        settings.migrate();
        assert_eq!(settings.twists, Twists::STANDARD);
        assert_eq!(
            (settings.skirmish_mode, settings.lan_mode),
            (Mode::FreeForAll, Mode::FreeForAll)
        );
        assert_eq!(settings.bots, 5, "nothing else changes");
        // House rules picked on this build are kept.
        settings.twists = Twists(Twists::NOBODY_DIES);
        settings.skirmish_mode = Mode::Teams;
        let mut loaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        loaded.migrate();
        assert_eq!(loaded.twists, Twists(Twists::NOBODY_DIES));
        assert!(loaded.house_rules(false) && loaded.house_rules(true));
        loaded.standard_rules();
        assert!(!loaded.house_rules(false));
    }

    /// Round 18: P1 and P2 push the look stick the same way; P2 plays
    /// inverted and P1 doesn't, so their pitch goes opposite ways.
    #[test]
    fn p1_and_an_inverted_p2_pitch_opposite_ways_from_the_same_stick() {
        let mut settings = Settings::default();
        settings.guest_controls[0].invert_y = true;
        let stick = glam::vec2(0., 0.8);
        let pitch_of = |pad: &crate::controls::PadControls| {
            let (mut yaw, mut pitch) = (0., 0.);
            let mut assist = crate::aim_assist::Assist::default();
            for _ in 0..10 {
                pad.aim(&mut assist, stick, (&mut yaw, &mut pitch), &[], 1. / 60.);
            }
            pitch
        };
        let p1 = pitch_of(&settings.pad_controls());
        let p2 = pitch_of(settings.guest_pad(0));
        assert!(p1.abs() > 0.01, "the stick moved P1's aim: {p1}");
        assert!((p1 + p2).abs() < 1e-5, "P1 {p1}, P2 {p2}");
        // P3 was left alone: as P1.
        assert_eq!(pitch_of(settings.guest_pad(1)), p1);
        // The mouse's invert is apart from the pad's.
        settings.invert_y = true;
        assert_eq!(pitch_of(&settings.pad_controls()), p1);
        settings.pad_invert_y = true;
        assert_eq!(pitch_of(&settings.pad_controls()), p2);
    }

    #[test]
    fn a_veteran_keeps_the_club_field_and_can_step_back_to_mixed() {
        let mut profile: Settings = serde_json::from_str(r#"{"ride_step":6}"#).unwrap();
        profile.migrate();
        assert_eq!(profile.ride_field(), (7, 1));
        profile.record_ride(8, 8);
        profile.record_ride(8, 8);
        profile.migrate();
        assert_eq!(profile.ride_field(), (7, peck_session::MIXED_HEAVY));
    }

    #[test]
    fn shared_sticks_migrate_once_without_replacing_guest_controls_or_bindings() {
        let old = r#"{
            "controls_version": 1,
            "steering": "Keys", "drift": "Gentle",
            "bindings": ["KeyI", "KeyK", "MouseBack", "KeyL"],
            "controller_sticks": {
                "swapped": true, "rumble": 0.35,
                "steering_deadzone": 0.22, "aim_deadzone": 0.12
            },
            "guest_controls": [
                {"steering": "SteadyAim", "drift": "Off", "invert_y": true,
                 "bindings": ["RightTrigger", "RightTrigger2"]},
                {"sensitivity": 1.6, "aim_assist": false},
                {"toggles": 65536, "cruise": true}
            ]
        }"#;
        let mut settings: Settings = serde_json::from_str(old).unwrap();
        settings.migrate();
        assert_eq!(settings.mouse_vertical_scale, 1.);
        assert_eq!(settings.action_name(2), "Strafe left");
        assert_eq!(settings.action_name(3), "Strafe right");
        assert_eq!(settings.bindings.raw(0), "KeyI");
        assert_eq!(settings.bindings.raw(2), "MouseBack");
        let p1 = settings.pad_controls();
        assert!(p1.sticks.swapped);
        assert_eq!(p1.sticks.rumble, 0.35);
        assert_eq!(p1.sticks.steering_deadzone, 0.22);
        assert_eq!(p1.sticks.aim_deadzone, 0.12);
        assert_eq!(p1.sticks.vertical_scale, 1.);
        assert_eq!(p1.sticks.move_response, 1.);
        assert_eq!(p1.sticks.aim_response, 1.7);
        for guest in &settings.guest_controls {
            assert_eq!(guest.sticks, p1.sticks);
        }
        assert!(settings.guest_pad(0).invert_y && !p1.invert_y);
        assert_eq!(
            settings
                .guest_pad(0)
                .bindings
                .button(crate::controls::PRIMARY_FIRE),
            Some(gilrs::Button::RightTrigger)
        );
        assert_eq!(settings.guest_pad(1).sensitivity, 1.6);
        assert!(!settings.guest_pad(1).aim_assist);
        assert_eq!(settings.guest_pad(2).toggles, 65536);
        assert!(settings.guest_pad(2).cruise);

        settings.mouse_vertical_scale = 0.75;
        settings.controller_sticks.vertical_scale = 1.25;
        settings.guest_controls[0].sticks.swapped = false;
        settings.guest_controls[1].sticks.move_response = 1.5;
        settings.guest_controls[2].sticks.aim_response = 2.25;
        let saved = serde_json::to_value(&settings).unwrap();
        for key in ["steering", "drift"] {
            assert!(saved.get(key).is_none());
            assert!(saved["guest_controls"][0].get(key).is_none());
        }
        let mut loaded: Settings = serde_json::from_value(saved).unwrap();
        loaded.migrate();
        assert_eq!(loaded.mouse_vertical_scale, 0.75);
        assert_eq!(loaded.pad_controls(), settings.pad_controls());
        assert_eq!(loaded.guest_controls, settings.guest_controls);
    }

    /// Round 18: an older profile, from before each couch guest had their
    /// own controller settings, loads with every slot equal to player 1's,
    /// and the pad's invert as the one invert was. A new profile keeps its
    /// slots as they are saved.
    #[test]
    fn an_old_profile_gives_each_guest_player_1s_controls_and_new_ones_round_trip() {
        let old = r#"{"invert_y": true, "controller_sensitivity": 1.6, "aim_assist": false,
            "steering": "LookToSteer", "drift": "Firm",
            "accessibility": {"toggles": 65536, "cruise": true},
            "controller_bindings": ["RightTrigger", "RightTrigger2"]}"#;
        let mut settings: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.controls_version, 0);
        settings.migrate();
        let p1 = settings.pad_controls();
        assert!(p1.invert_y && !p1.aim_assist && p1.cruise);
        assert_eq!(p1.sensitivity, 1.6);
        assert_eq!(p1.sticks, crate::gamepad::Sticks::default());
        assert_eq!(
            p1.bindings.button(crate::controls::PRIMARY_FIRE),
            Some(gilrs::Button::RightTrigger)
        );
        for slot in 0..3 {
            assert_eq!(settings.guest_pad(slot), &p1, "slot {slot}");
        }
        // Changed on this build, each slot and the pad's invert stay apart.
        settings.guest_controls[1].invert_y = false;
        settings.guest_controls[1].toggles = 0;
        settings.pad_invert_y = false;
        let mut loaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        loaded.migrate();
        assert!(loaded.invert_y && !loaded.pad_invert_y);
        assert_eq!(loaded.guest_controls, settings.guest_controls);
        assert!(!loaded.guest_pad(1).invert_y && loaded.guest_pad(0).invert_y);
        // A fresh profile: every slot as a fresh player 1.
        let fresh = Settings::default();
        assert_eq!(fresh.guest_pad(2), &fresh.pad_controls());
    }

    #[test]
    fn a_v57_standard_profile_gains_the_joust_and_a_joust_off_pick_stays() {
        use peck_session::{ROUND_11_VERSION, SPEED_KILLS_VERSION, Twists};
        let profile = |twists: Twists| {
            format!(
                "{{\"twists\": {}, \"rules_version\": {SPEED_KILLS_VERSION}}}",
                twists.0
            )
        };
        let mut settings: Settings = serde_json::from_str(&profile(Twists::STANDARD_57)).unwrap();
        settings.migrate();
        assert_eq!(settings.twists, Twists::STANDARD);
        assert!(settings.twists.joust() && !settings.house_rules(false));
        assert_eq!(settings.rules_version, ROUND_11_VERSION);
        // Turned off on this build, the joust stays off: a house rule.
        settings.twists = settings.twists.with(Twists::JOUST, false);
        let mut loaded: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        loaded.migrate();
        assert!(!loaded.twists.joust() && loaded.house_rules(false));
        // A v57 house rule (classic, no Breakaway) is left alone.
        let mut classic: Settings = serde_json::from_str(&profile(Twists(0))).unwrap();
        classic.migrate();
        assert_eq!(classic.twists, Twists(0));
    }

    #[test]
    fn distance_results_show_the_place_and_margin_in_metres() {
        use peck_session::Twists;
        let scores: Vec<_> = [3100, 2900, 2800, 1500, 400, 300, 200, 0]
            .into_iter()
            .enumerate()
            .map(|(id, frags)| ScoreEntry {
                id: id as u64 + 1,
                frags,
                rider: 0,
                team: 0,
            })
            .collect();
        let previous = wording::twists();
        wording::set(Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN));
        let result = match_result(&scores, 1, peck_session::VERSION).unwrap();
        wording::set(previous);
        assert_eq!(result.reason, "Distance reached");
        assert_eq!(result.placement, "Place 1 of 8   ·   3100 metres");
        assert_eq!(result.detail.as_deref(), Some("Won by 200 metres"));
    }

    #[test]
    fn match_result_identifies_a_frag_limit_and_a_timed_draw_from_final_scores() {
        let mut scores = [
            ScoreEntry {
                team: 0,
                id: 1,
                frags: peck_session::FRAG_LIMIT,
                rider: 0,
            },
            ScoreEntry {
                team: 0,
                id: 2,
                frags: peck_session::FRAG_LIMIT - 1,
                rider: 1,
            },
            ScoreEntry {
                team: 0,
                id: 3,
                frags: 2,
                rider: 2,
            },
        ];
        let winner = match_result(&scores, 1, 41).unwrap();
        assert_eq!(winner.reason, "Frag limit reached");
        assert_eq!(winner.detail.as_deref(), Some("Won by 1 frag"));
        let loser = match_result(&scores, 3, 41).unwrap();
        assert!(loser.headline.ends_with(" wins"));
        assert_eq!(loser.placement, "Place 3 of 3   ·   2 frags");
        assert_eq!(
            loser.detail.as_deref(),
            Some("Winning score   ·   25 frags")
        );

        scores[0].frags = 12;
        scores[1].frags = 12;
        let joint_first = match_result(&scores, 2, 41).unwrap();
        assert_eq!(joint_first.reason, "Time expired");
        assert_eq!(joint_first.headline, "You tied for first");
        assert_eq!(
            joint_first.detail.as_deref(),
            Some("2 riders tied on 12 frags")
        );
        // Third behind a tie for first: the headline is the rider's own place.
        assert_eq!(
            match_result(&scores, 3, 41).unwrap().headline,
            "You finished 3rd"
        );
        let mut four = scores.to_vec();
        four.push(ScoreEntry { id: 4, ..scores[2] });
        assert_eq!(
            match_result(&four, 4, 41).unwrap().headline,
            "You tied for 3rd"
        );
        assert_eq!(
            [1, 2, 3, 4, 11, 12, 13, 21, 22, 103, 111].map(place_ordinal),
            [
                "1st", "2nd", "3rd", "4th", "11th", "12th", "13th", "21st", "22nd", "103rd",
                "111th"
            ]
        );
    }

    #[test]
    fn clocks_and_match_point_follow_the_live_field() {
        assert_eq!(match_seconds(1200, None, None), None);
        assert_eq!(match_seconds(60, Some(0), None), Some(599));
        assert_eq!(match_seconds(1201, Some(1201), None), Some(600));
        assert_eq!(match_seconds(1202, Some(1201), None), Some(600));
        assert_eq!(
            match_seconds(1201 + MATCH_TICKS - 1, Some(1201), None),
            Some(1)
        );
        assert_eq!(
            match_seconds(
                crate::cup::def(0).heat_ticks() - 1,
                Some(1),
                Some(crate::cup::def(0).heat_ticks())
            ),
            Some(1)
        );
        let row = |id, frags| ScoreEntry {
            team: 0,
            id,
            frags,
            rider: 2,
        };
        let field = [row(3, 24), row(2, 24), row(1, 19)];
        assert_eq!(
            race_position(&field, 1, 19, peck_session::FRAG_LIMIT),
            ("2 rivals on match point".into(), true)
        );
        assert_eq!(
            race_position(&field, 3, 24, peck_session::FRAG_LIMIT),
            ("Joint match point".into(), true)
        );
        assert_eq!(
            race_position(&[row(3, 23), row(1, 23)], 1, 24, peck_session::FRAG_LIMIT),
            ("Match point · you".into(), true)
        );
        assert_eq!(
            race_position(&[row(1, 6), row(3, 3)], 1, 6, peck_session::FRAG_LIMIT),
            ("You lead by 3".into(), false)
        );
    }
}

/// A desktop menu page drawn by `paint`, for the capture tests below.
#[cfg(test)]
struct MenuCapture<'a> {
    page: Page,
    frame: Option<&'a Snapshot>,
    scores: &'a [ScoreEntry],
    kills: &'a [KillRecord],
    settings: Settings,
    heat: bool,
    award: Option<crate::progression::Report>,
    xp_seconds: f32,
    now: u64,
    training: training::View,
    account: AccountView,
    relays: RelaysView,
    /// A hosted internet room's lobby, for the Waiting page.
    lobby: Option<(&'a peck_session::LobbyStatus, &'a str)>,
    /// After a Ride: the results card's "Next Ride" line.
    next_ride: Option<String>,
    /// Whether Results offers "Watch match replay".
    replay_available: bool,
    /// The room role, when there is no lobby to imply it.
    lan_role: Option<LanRole>,
    /// Results' Rematch dials.
    rematch: Option<RematchDials>,
}

/// The camera a test draws the riding HUD through, in place of the
/// identity a menu page needs.
#[cfg(test)]
#[derive(Clone, Copy)]
struct TestCamera {
    matrix: glam::Mat4,
    viewpoint: crate::scene::Viewpoint,
    aim: glam::Vec3,
}
#[cfg(test)]
thread_local! {
    static TEST_CAMERA: std::cell::Cell<Option<TestCamera>> = const { std::cell::Cell::new(None) };
    /// The Tab board held open, for a test of the riding HUD.
    static TEST_SCOREBOARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The gauge's CRUISE tag: Run forward latched.
    pub(crate) static TEST_CRUISE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The replay viewer's controls, for an audit of its HUD.
    pub(crate) static TEST_VIEWER: std::cell::Cell<Option<fn() -> crate::viewer::Controls>> = const { std::cell::Cell::new(None) };
    /// The replay library's list and its unreadable files, for a test.
    pub(crate) static TEST_REPLAYS: std::cell::RefCell<(
        Vec<crate::viewer::SavedReplay>,
        Option<crate::replay_files::Unreadable>,
    )> = const { std::cell::RefCell::new((Vec::new(), None)) };
    /// The Clips and photos tab, for a test.
    pub(crate) static TEST_MEDIA: std::cell::RefCell<crate::saved_media::Gallery> =
        std::cell::RefCell::new(Default::default());
    /// Sample files for a capture of that tab, and which of them is open.
    pub(crate) static TEST_MEDIA_FROM: std::cell::RefCell<Option<(std::path::PathBuf, Option<usize>)>> =
        const { std::cell::RefCell::new(None) };
    /// The pickup notice ("Egg Launcher  +1 ammo"), for a test of the riding HUD.
    static TEST_PICKUP: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
    static TEST_EMPTY_WHEEL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A death recap tally for a capture of the riding HUD.
    static TEST_TALLY: std::cell::RefCell<Option<hurt::Tally>> = const { std::cell::RefCell::new(None) };
    /// A last death for a capture of the riding HUD or a page.
    static TEST_LAST_DEATH: std::cell::RefCell<Option<hurt::LastDeath>> =
        const { std::cell::RefCell::new(None) };
    /// The room's seats and the guest's link, for a test of the riding HUD.
    static TEST_ROOM: std::cell::RefCell<(SeatPings, Option<LinkQuality>)> =
        std::cell::RefCell::new(Default::default());
    /// This player's seat in the lobby, for a test of the Waiting page.
    static TEST_LOBBY_RIDER: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    /// The challenge chip a test shot shows: its text and age.
    pub(crate) static TEST_CHALLENGE: std::cell::RefCell<Option<(String, f32)>> =
        const { std::cell::RefCell::new(None) };
    /// The game's own notices for a test: crashed, the audio notice and its age.
    static TEST_SYSTEM: std::cell::RefCell<(bool, Option<String>, f32)> =
        const { std::cell::RefCell::new((false, None, 0.)) };
    /// What's typed in the Join page's code field (and the other pages'
    /// paste fields), kept between a test's frames.
    static TEST_ADDRESS: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The choice the last test frame made.
    static TEST_CHOICE: std::cell::Cell<Option<Choice>> = const { std::cell::Cell::new(None) };
    /// Captures open the pad keyboard on the page's first text field.
    static TEST_PAD_KEYBOARD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Hosting: the riders the host may remove, the held seats and the
    /// room's news; and a guest's Rejoin offer (seconds left).
    static TEST_HOSTING: std::cell::RefCell<TestHosting> =
        std::cell::RefCell::new(Default::default());
    /// Draw the test page in this part of the window, as split-screen does.
    pub(crate) static TEST_SPLIT_PART: std::cell::Cell<Option<[f32; 4]>> =
        const { std::cell::Cell::new(None) };
    /// The scale the last page drew at.
    pub(crate) static TEST_LAST_SCALE: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// The hosted room's address and invite, for a test of the host's Pause.
    static TEST_INVITE: std::cell::RefCell<Option<(String, String)>> =
        const { std::cell::RefCell::new(None) };
    /// The next match's rules as a guest's host names them, for a test of
    /// the Waiting page.
    static TEST_ROOM_RULES: std::cell::Cell<Option<peck_session::RoomRules>> =
        const { std::cell::Cell::new(None) };
    /// A rider's Remove (false) or Block (true) pressed once, awaiting the second.
    static TEST_REMOVE_ARMED: std::cell::Cell<Option<(u64, bool)>> =
        const { std::cell::Cell::new(None) };
}
#[cfg(test)]
type TestHosting = (Vec<u64>, Vec<u64>, Option<String>, Option<u64>);

/// Render pages offscreen at each size and save them as PNG files.
#[cfg(test)]
fn capture_menus(
    shots: &mut [(std::path::PathBuf, u32, u32, MenuCapture<'_>)],
) -> Result<(), Box<dyn std::error::Error>> {
    let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(ins.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let format = wgpu::TextureFormat::Rgba8Unorm;
    let mut renderer = egui_wgpu::Renderer::new(&device, format, Default::default());
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "barlow".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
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
    let badge = image::load_from_memory(crate::scene::CREST)?.to_rgba8();
    let crest = ctx.load_texture(
        "Crest",
        egui::ColorImage::from_rgba_unmultiplied(
            [badge.width() as usize, badge.height() as usize],
            badge.as_raw(),
        ),
        Default::default(),
    );
    let mut backdrop = None;
    let mut loaded_quality = None;
    let mut finale = crate::finale::Finale::default();
    for (path, width, height, shot) in shots.iter_mut() {
        let (width, height) = (*width, *height);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
        if let Some((data, view)) = TEST_MEDIA_FROM.with(|m| m.borrow().clone()) {
            let gallery = crate::saved_media::tests::filled(&ctx, &data, view);
            TEST_MEDIA.with(|g| *g.borrow_mut() = gallery);
        }
        if path.to_string_lossy().contains("house-rules") {
            // Captured with the house rules panel open.
            ctx.data_mut(|data| data.insert_temp(egui::Id::new(("house rules open", false)), true));
        }
        // The lobby's house rules, open in a hosted room's lobby.
        let lobby_rules = path.to_string_lossy().contains("lobby-host-rules");
        ctx.data_mut(|data| data.insert_temp(egui::Id::new("lobby house rules open"), lobby_rules));
        if let Some(tally) = TEST_TALLY.with(|t| t.borrow().clone()) {
            ctx.data_mut(|data| data.insert_temp(hurt::tally_id(0), tally));
        }
        // Round 20: a last death, carried over from an audit or a fixture's.
        let death = TEST_LAST_DEATH
            .with(|d| d.borrow().clone())
            .or_else(|| menu_audit::last_death_for(&path.to_string_lossy(), shot.frame));
        ctx.data_mut(|data| match death {
            Some(death) => {
                data.insert_temp(hurt::last_death_id(0), death);
            }
            None => {
                data.remove::<hurt::LastDeath>(hurt::last_death_id(0));
            }
        });
        if shot.page == Page::Advanced {
            ctx.data_mut(|data| data.insert_temp(options::tab_id(), options::Tab::Graphics));
        }
        for (name, tab) in [
            ("-audio", options::Tab::Audio),
            ("-gameplay", options::Tab::Gameplay),
            ("-controller", options::Tab::Controller),
            ("-house", options::Tab::HouseRules),
        ] {
            if shot.page == Page::Advanced && path.to_string_lossy().contains(name) {
                ctx.data_mut(|data| data.insert_temp(options::tab_id(), tab));
            }
        }
        let file = path
            .file_stem()
            .map_or(String::new(), |f| f.to_string_lossy().into_owned());
        ctx.data_mut(|d| {
            let id = egui::Id::new("stick sample");
            if file.starts_with("game-options-controller-live") {
                d.insert_temp(
                    id,
                    crate::gamepad::StickSample {
                        left: glam::vec2(0.09, -0.07),
                        right: glam::vec2(0.49, 0.61),
                    },
                );
            } else {
                d.remove::<crate::gamepad::StickSample>(id);
            }
        });
        if let Some(shelf) = TEST_GARAGE_SHELF.with(|s| s.borrow().clone())
            && shot.page == Page::Garage
        {
            ctx.data_mut(|data| data.insert_temp(egui::Id::new("garage-shelf"), shelf));
        } else if let Some(shelf) = menu_audit::reward_shelf(&file) {
            // Round 19: a Rewards shelf.
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("garage-shelf"),
                    GarageShelf {
                        rewards: true,
                        mount: true,
                        reward_shelf: shelf,
                        ..Default::default()
                    },
                )
            });
        } else if shot.page == Page::Garage && !path.to_string_lossy().contains("garage-search") {
            // The garage opens on its Progress tab.
            ctx.data_mut(|data| {
                data.insert_temp(
                    egui::Id::new("garage-shelf"),
                    GarageShelf {
                        progress: true,
                        ..Default::default()
                    },
                )
            });
        }
        if TEST_PAD_KEYBOARD.with(std::cell::Cell::get) {
            // As a pad player sees it: D-pad Down to the first text field.
            pad_keyboard::close(&ctx);
            let tab: Vec<egui::Event> = [true, false]
                .map(|pressed| egui::Event::Key {
                    key: egui::Key::Tab,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                })
                .to_vec();
            let mut outputs = vec![paint_page(&ctx, screen, shot, &blank)];
            for _ in 0..40 {
                if pad_keyboard::is_open(&ctx) {
                    break;
                }
                outputs.push(paint_page_with(&ctx, screen, shot, &blank, tab.clone()));
            }
            // The font atlas went up in these frames.
            for output in &outputs {
                for (id, image) in &output.textures_delta.set {
                    renderer.update_texture(&device, &queue, *id, image);
                }
            }
        }
        let art = if shot.page == Page::Home {
            &crest
        } else {
            &blank
        };
        let mut run = |ctx: &egui::Context| paint_page(ctx, screen, shot, art);
        // The second pass lays out with the measurements of the first.
        let first = run(&ctx);
        let output = run(&ctx);
        for delta in [&first.textures_delta, &output.textures_delta] {
            for (id, image) in &delta.set {
                renderer.update_texture(&device, &queue, *id, image);
            }
        }
        let jobs = ctx.tessellate(output.shapes, 1.);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = target.create_view(&Default::default());
        let screen_descriptor = egui_wgpu::ScreenDescriptor {
            size_in_pixels: [width, height],
            pixels_per_point: 1.,
        };
        let mut encoder = device.create_command_encoder(&Default::default());
        // Exercise the actual menu camera and depth buffer beneath the cards.
        // This layout fixture uses the SDR path without post-processing.
        let mut load = wgpu::LoadOp::Clear(wgpu::Color {
            r: 0.67,
            g: 0.79,
            b: 0.79,
            a: 1.,
        });
        let pose = match shot.page {
            Page::Home => {
                let pose = finale
                    .lounge(shot.settings.livery, 3., false)
                    .ok_or("missing Home scene")?;
                Some((pose.frame, pose.clock, pose.camera))
            }
            Page::Advanced if shot.frame.is_none() && graphics_tab(&ctx) => {
                let pose = finale
                    .quality_preview(shot.settings.livery)
                    .ok_or("missing Graphics scene")?;
                Some((pose.frame, pose.clock, pose.camera))
            }
            Page::Intro => shot.frame.map(|s| {
                (
                    s.clone(),
                    s.tick as f32 / 60.,
                    crate::scene::Camera::Opening,
                )
            }),
            _ => None,
        };
        if let Some((frame, clock, camera)) = pose {
            // A preset changes GPU assets as well as the uniforms passed to prepare.
            let limit = 256 << shot.settings.texture.min(2);
            let filtering = crate::scene::anisotropy(&shot.settings);
            if loaded_quality != Some((limit, filtering)) {
                backdrop = Some(crate::scene::Scene::with_anisotropy(
                    &device, &queue, format, limit, filtering,
                )?);
                loaded_quality = Some((limit, filtering));
            }
            let scene = backdrop.as_mut().expect("menu scene loaded");
            scene.view_shift = backdrop_pan(shot.page, screen.size());
            scene.prepare(
                &queue,
                Some(&frame),
                (width, height),
                clock,
                camera,
                &shot.settings,
            );
            let depth = crate::gpu::depth(&device, width, height);
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("menu backdrop"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(crate::scene::DEPTH_CLEAR),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            scene.draw(&mut pass);
            load = wgpu::LoadOp::Load;
        }
        let extra =
            renderer.update_buffers(&device, &queue, &mut encoder, &jobs, &screen_descriptor);
        {
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("results"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            renderer.render(&mut pass.forget_lifetime(), &jobs, &screen_descriptor);
        }
        let row = (width * 4).div_ceil(256) * 256;
        let staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            target.size(),
        );
        queue.submit(extra.into_iter().chain([encoder.finish()]));
        staging.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        device.poll(wgpu::PollType::wait_indefinitely())?;
        let data = staging.slice(..).get_mapped_range();
        let pixels: Vec<u8> = data
            .chunks(row as usize)
            .flat_map(|line| &line[..width as usize * 4])
            .copied()
            .collect();
        image::save_buffer(path, &pixels, width, height, image::ColorType::Rgba8)?;
    }
    Ok(())
}

#[cfg(test)]
thread_local! {
    /// Join a match searching this many seconds (`None`: not searching).
    pub(crate) static TEST_SEARCH_SECS: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    /// A couch guest's controls sheet, drawn over the whole screen in place
    /// of the page (as in a player's part).
    pub(crate) static TEST_GUEST_SHEET: std::cell::RefCell<Option<(GuestSheet, crate::controls::PadControls)>> = const { std::cell::RefCell::new(None) };
    /// Render a single guest at the actual size of their split part.
    pub(crate) static TEST_GUEST_VIEW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Home's update chip.
    pub(crate) static TEST_UPDATE: std::cell::RefCell<Option<crate::update::Notice>> = const { std::cell::RefCell::new(None) };
}

/// One `paint` pass over a capture page.
#[cfg(test)]
fn paint_page(
    ctx: &egui::Context,
    screen: Rect,
    shot: &mut MenuCapture<'_>,
    blank: &egui::TextureHandle,
) -> egui::FullOutput {
    paint_page_with(ctx, screen, shot, blank, Vec::new())
}

/// One `paint` pass with input events, such as key presses.
#[cfg(test)]
fn paint_page_with(
    ctx: &egui::Context,
    screen: Rect,
    shot: &mut MenuCapture<'_>,
    blank: &egui::TextureHandle,
    events: Vec<egui::Event>,
) -> egui::FullOutput {
    paint_page_and_guests(ctx, screen, shot, blank, events, None)
}

#[cfg(test)]
fn paint_page_and_guests(
    ctx: &egui::Context,
    screen: Rect,
    shot: &mut MenuCapture<'_>,
    blank: &egui::TextureHandle,
    events: Vec<egui::Event>,
    guests: Option<(&[[f32; 4]], &[GuestHud])>,
) -> egui::FullOutput {
    if TEST_GUEST_VIEW.with(std::cell::Cell::get) {
        let hud = GuestHud {
            number: 4,
            frame: shot.frame.cloned(),
            scores: shot.scores.to_vec(),
            bindings: shot.settings.controller_bindings.clone(),
            still: shot.settings.accessibility.reduce_motion,
            peck_verb: "Hold RB".into(),
            ..Default::default()
        };
        let scale =
            split_hud::split_hud_scale(screen.size(), shot.settings.accessibility.large_hud);
        return ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| split_hud::guest_hud(ui, screen, &hud, scale),
        );
    }
    if let Some((mut sheet, mut mine)) = TEST_GUEST_SHEET.with(|s| s.borrow().clone()) {
        let p1 = shot.settings.pad_controls();
        let text_size = shot.settings.accessibility.text_size;
        return ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            },
            |ui| {
                guest_sheet::paint_sheet(ui, screen, 2, text_size, &mut sheet, &mut mine, &p1);
            },
        );
    }
    let (mut replay_path, mut relay_input, mut bunker_input) =
        (String::new(), String::new(), String::new());
    let mut address = TEST_ADDRESS.with(|a| a.borrow().clone());
    let camera = TEST_CAMERA.with(std::cell::Cell::get);
    let (seat_pings, link_quality) = TEST_ROOM.with(|r| r.borrow().clone());
    let system = TEST_SYSTEM.with(|s| s.borrow().clone());
    let challenge = TEST_CHALLENGE.with(|c| c.borrow().clone());
    let (removable, held, room_news, rejoin) = TEST_HOSTING.with(|r| r.borrow().clone());
    let room_rules = TEST_ROOM_RULES.with(std::cell::Cell::get);
    let replays = TEST_REPLAYS.with(|r| r.take());
    let mut media = TEST_MEDIA.with(|g| g.take());
    let update = TEST_UPDATE.with(|u| u.borrow().clone());
    let mut choice = None;
    let output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |ui| {
            choice = split_hud::paint_in(
                ui,
                TEST_SPLIT_PART.with(std::cell::Cell::get),
                Menu {
                    prior_course_best: CourseBest::default(),
                    ghost: GhostLine::default(),
                    missed_gate: false,
                    next_ride: shot.next_ride.as_deref(),
                    spring_cue: None,
                    wall_wedged: false,
                    rooms: &[],
                    page: shot.page,
                    pending_scene: None,
                    replay_path: &mut replay_path,
                    can_drop_recordings: false,
                    world_visible: true,
                    recommended_graphics: GraphicsPreset::Medium,
                    display_cap: 60,
                    monitors: TEST_MONITORS.with(|m| {
                        let names: &'static [String] =
                            Box::leak(m.borrow().clone().into_boxed_slice());
                        (names, (!names.is_empty()).then_some(0))
                    }),
                    audio_available: true,
                    textures_loading: false,
                    grid_ticks: 0,
                    connection_stalled: false,
                    matrix: camera.map_or(glam::Mat4::IDENTITY, |c| c.matrix),
                    target_markers: &[],
                    viewpoint: camera.map_or_else(Default::default, |c| c.viewpoint),
                    captions: &[],
                    first_person: camera.is_some(),
                    camera_notice_left: 0.,
                    empty_wheel: TEST_EMPTY_WHEEL.with(std::cell::Cell::get),
                    aim: camera.map_or(glam::Vec3::Z, |c| c.aim),
                    frame: shot.frame,
                    companion: None,
                    circuit_crop: FULL_COURSE_MAP,
                    crest: blank.id(),
                    plans: [blank.id(); PLANS],
                    menu_art: blank,
                    portraits: blank.id(),
                    status: "",
                    binding: None,
                    binding_note: None,
                    pad_sample: ctx
                        .data(|d| d.get_temp(egui::Id::new("stick sample")))
                        .or_else(|| {
                            TEST_PAD
                                .with(std::cell::Cell::get)
                                .0
                                .then_some(Default::default())
                        }),
                    pad_binding: TEST_PAD.with(std::cell::Cell::get).1,
                    pad_note: TEST_PAD.with(std::cell::Cell::get).2,
                    pickup_label: TEST_PICKUP.with(std::cell::Cell::get),
                    invite: TEST_INVITE.with(|i| {
                        i.borrow()
                            .clone()
                            .map(|invite| &*Box::leak(Box::new(invite)))
                    }),
                    // An empty code: a LAN room.
                    room_code: shot.lobby.map(|(_, code)| code).filter(|c| !c.is_empty()),
                    relays: None,
                    lan_role: shot.lan_role.or(shot.lobby.map(|_| LanRole::Host)),
                    rematch: shot.rematch,
                    lobby: shot.lobby.map(|(lobby, _)| lobby),
                    lobby_rider: TEST_LOBBY_RIDER.with(std::cell::Cell::get),
                    room_rules: room_rules.as_ref(),
                    searching: TEST_SEARCH_SECS.with(std::cell::Cell::get).is_some(),
                    search_secs: TEST_SEARCH_SECS.with(std::cell::Cell::get).unwrap_or(0.),
                    update: update.as_ref(),
                    debug: None,
                    heat: shot.heat,
                    target_practice: false,
                    training: shot.training,
                    previous_range_best: 0,
                    range_shots: 0,
                    from_cup: false,
                    finale: Default::default(),
                    cup_rewards: 0,
                    award: shot.award.as_ref(),
                    xp_seconds: shot.xp_seconds,
                    now: shot.now,
                    focus_pause: false,
                    replay_from_library: false,
                    saved_replays: &replays.0,
                    media: &mut media,
                    replay_scan: false,
                    replay_unreadable: replays.1.as_ref(),
                    replay_available: shot.replay_available,
                    replay: TEST_VIEWER
                        .with(std::cell::Cell::get)
                        .map(|controls| controls()),
                    scoreboard: TEST_SCOREBOARD.with(std::cell::Cell::get),
                    cruise: TEST_CRUISE.with(std::cell::Cell::get),
                    scores: shot.scores,
                    kills: shot.kills,
                    roster: shot.scores,
                    started: Some(0),
                    address: &mut address,
                    settings: &mut shot.settings,
                    account: &shot.account,
                    relay_view: &shot.relays,
                    relay_input: &mut relay_input,
                    bunker_input: &mut bunker_input,
                    seat_pings: &seat_pings,
                    link_quality,
                    system: SystemNotices {
                        crashed: system.0,
                        audio: system.1.as_deref().map(|text| (text, system.2)),
                        challenge: challenge.as_ref().map(|(text, age)| (text.as_str(), *age)),
                    },
                    removable: &removable,
                    held: &held,
                    room_news: room_news.as_deref(),
                    rejoin,
                    reconnect: reconnect::TEST_RECONNECT.with(std::cell::Cell::get),
                },
            );
            split_hud::test_couch_note(ui, shot.settings.accessibility.large_hud);
            if let Some((parts, guests)) = guests {
                paint_guests(ui, parts, guests, shot.settings.accessibility.large_hud);
            }
        },
    );
    TEST_ADDRESS.with(|a| *a.borrow_mut() = address);
    TEST_REPLAYS.with(|r| *r.borrow_mut() = replays);
    TEST_MEDIA.with(|g| *g.borrow_mut() = media);
    TEST_CHOICE.with(|c| c.set(choice));
    output
}

/// Draw a single HUD frame over the saddle views in the couch capture.
#[cfg(test)]
pub(crate) fn capture_couch_hud(
    ctx: &egui::Context,
    screen: Rect,
    (host, viewpoint): (&GuestHud, crate::scene::Viewpoint),
    guests: &[GuestHud],
    parts: &[[f32; 4]],
    settings: Settings,
) -> egui::FullOutput {
    let blank = ctx.load_texture(
        "capture HUD fallback",
        egui::ColorImage::new([1, 1], vec![INK]),
        Default::default(),
    );
    let mut shot = MenuCapture {
        page: Page::Play,
        frame: host.frame.as_ref(),
        scores: &host.scores,
        kills: &host.kills,
        settings,
        heat: false,
        award: None,
        xp_seconds: 0.,
        now: 0,
        training: Default::default(),
        account: Default::default(),
        relays: Default::default(),
        lobby: None,
        next_ride: None,
        replay_available: false,
        lan_role: None,
        rematch: None,
    };
    let camera = TestCamera {
        matrix: host.matrix,
        viewpoint,
        aim: host.frame.as_ref().map_or(glam::Vec3::Z, |frame| {
            peck_session::Input {
                yaw: frame.own.yaw,
                pitch: frame.own.pitch,
                ..Default::default()
            }
            .direction()
        }),
    };
    let previous_part = TEST_SPLIT_PART.with(|part| part.replace(Some(parts[0])));
    let previous_camera = TEST_CAMERA.with(|cam| cam.replace(Some(camera)));
    let output = paint_page_and_guests(
        ctx,
        screen,
        &mut shot,
        &blank,
        vec![],
        Some((parts, guests)),
    );
    TEST_CAMERA.with(|cam| cam.set(previous_camera));
    TEST_SPLIT_PART.with(|part| part.set(previous_part));
    output
}

/// A seeded bot match to its finish, with the standings sorted as the desktop sorts them.
#[cfg(test)]
fn finished_match(
    rules: peck_session::Rules,
    seed: u64,
) -> Result<(peck_session::Game, Vec<ScoreEntry>, peck_session::KillLog), Box<dyn std::error::Error>>
{
    use peck_session::{Game, KillLog, authority::*};
    let mut game = Game::new(rules, seed);
    let mut log = KillLog::default();
    while game.outcome().is_none() {
        game.tick(Time::at_tick(
            u64::from(game.tick_no) + 1,
            peck_session::HZ,
        )?)?;
        log.merge(game.kill_records().copied());
    }
    let mut scores: Vec<_> = game.scores().collect();
    scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
    Ok((game, scores, log))
}

/// Render the results card with the frag medal list, as the desktop draws it.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_results_medal_list -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_results_medal_list() -> Result<(), Box<dyn std::error::Error>> {
    use peck_session::Rules;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    // A seeded bot match to its finish; the first rider is the viewer.
    let rules = Rules {
        bots: 8,
        seats: 8,
        ..Rules::default()
    };
    let (game, scores, log) = finished_match(rules, 19)?;
    let frame = game.snapshot(1001).ok_or("rider")?;
    let mut shots: Vec<_> = [
        (1280u32, 720u32, false),
        (660, 440, false),
        (660, 440, true),
    ]
    .into_iter()
    .map(|(width, height, heat)| {
        (
            dir.join(format!(
                "results{}-{width}x{height}.png",
                if heat { "-heat" } else { "" }
            )),
            width,
            height,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page: Page::Results,
                frame: Some(&frame),
                scores: &scores,
                kills: log.records(),
                settings: Settings::default(),
                heat,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
            },
        )
    })
    .collect();
    capture_menus(&mut shots)
}

/// Team Frag pages: the skirmish mode selector and a finished 4v4 match's
/// results, seen by the Mint rider who joined first.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_team_frag_pages -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_team_frag_pages() -> Result<(), Box<dyn std::error::Error>> {
    use peck_session::{Mode, Rules};
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let rules = Rules {
        bots: 8,
        seats: 8,
        difficulty: 2,
        mode: Mode::Teams,
        ..Rules::default()
    };
    let (game, scores, log) = finished_match(rules, 19)?;
    // The viewer is the second Mint rider, so the card shows a teammate's share.
    let viewer = scores
        .iter()
        .filter(|row| row.team() == Some(Team::Mint))
        .nth(1)
        .ok_or("Mint rider")?
        .id;
    let frame = game.snapshot(viewer).ok_or("rider")?;
    let teams = Settings {
        skirmish_mode: Mode::Teams,
        ..Settings::default()
    };
    let mut shots = vec![
        (
            dir.join("teams-mode-selector.png"),
            1280,
            720,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page: Page::SkirmishSelect,
                frame: None,
                scores: &[],
                kills: &[],
                settings: teams.clone(),
                heat: false,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
            },
        ),
        (
            dir.join("teams-results.png"),
            1280,
            720,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page: Page::Results,
                frame: Some(&frame),
                scores: &scores,
                kills: log.records(),
                settings: teams.clone(),
                heat: false,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
            },
        ),
        (
            dir.join("teams-results-660x440.png"),
            660,
            440,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page: Page::Results,
                frame: Some(&frame),
                scores: &scores,
                kills: log.records(),
                settings: teams,
                heat: false,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
            },
        ),
    ];
    capture_menus(&mut shots)
}

/// A report from a real finished match: the rider is just short of level 15,
/// so the match levels them up and opens a title, one challenge completes
/// and others advance.
#[cfg(test)]
fn capture_award(
    settings: &mut Settings,
    frame: &Snapshot,
    scores: &[ScoreEntry],
    log: &peck_session::KillLog,
    heat: bool,
) -> (crate::progression::Report, u64) {
    use crate::progression::{
        MatchSummary, POOL, Progress, Rule, iso_week, selection, xp_for_level,
    };
    let (now, slot) = (0..300u64)
        .map(|week| 1_764_633_600 + week * 604_800)
        .find_map(|now| {
            let picks = selection(iso_week(now));
            let slot = picks.iter().position(|&i| POOL[i].rule == Rule::Matches)?;
            // The same week should have a second challenge the match advances.
            picks
                .iter()
                .any(|&i| matches!(POOL[i].rule, Rule::Frags | Rule::Medal(_)))
                .then_some((now, slot))
        })
        .expect("a suitable week");
    let mut summary = MatchSummary::from_standings(
        frame.arena.map,
        frame.id,
        scores,
        log.records(),
        36.4,
        frame.twists,
        frame.cake.as_ref(),
    )
    .expect("the viewer is in the standings");
    if heat {
        let frags = summary.frags;
        summary = summary.heat(true, frags);
    }
    let mut progress = Progress {
        xp: xp_for_level(15) - 260,
        week: iso_week(now),
        version: 1,
        ..Default::default()
    };
    progress.slots[slot].progress = POOL[selection(iso_week(now))[slot]].goal - 1;
    let report = progress.award(&summary, now);
    settings.progress = progress;
    (report, now)
}

/// Progression pages: the results XP card, the menu's weekly challenges and
/// the garage's Progress tab.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_progression_pages -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_progression_pages() -> Result<(), Box<dyn std::error::Error>> {
    use peck_session::{Mode, Rules};
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let ffa = Rules {
        bots: 7,
        seats: 8,
        ..Rules::default()
    };
    let (game, scores, log) = finished_match(ffa, 19)?;
    let frame = game.snapshot(1001).ok_or("rider")?;
    let crowd = Rules {
        bots: 15,
        seats: 16,
        ..Rules::default()
    };
    let (crowd_game, crowd_scores, crowd_log) = finished_match(crowd, 19)?;
    let crowd_frame = crowd_game.snapshot(1001).ok_or("rider")?;
    let teams = Rules {
        bots: 15,
        seats: 16,
        difficulty: 2,
        mode: Mode::Teams,
        ..Rules::default()
    };
    let (team_game, team_scores, team_log) = finished_match(teams, 19)?;
    let team_viewer = team_scores
        .iter()
        .filter(|row| row.team() == Some(Team::Mint))
        .nth(1)
        .ok_or("Mint rider")?
        .id;
    let team_frame = team_game.snapshot(team_viewer).ok_or("rider")?;
    let mut shots = Vec::new();
    for (name, width, height, page, heat, seconds, source) in [
        ("results", 1280, 720, Page::Results, false, 6., 0),
        ("results-filling", 1280, 720, Page::Results, false, 1.1, 0),
        ("results-660x440", 660, 440, Page::Results, false, 6., 0),
        ("results-heat-660x440", 660, 440, Page::Results, true, 6., 0),
        (
            "results-16-riders-660x440",
            660,
            440,
            Page::Results,
            false,
            6.,
            1,
        ),
        (
            "results-team-660x440",
            660,
            440,
            Page::Results,
            false,
            6.,
            2,
        ),
        ("menu-challenges", 1280, 720, Page::Home, false, 0., 0),
        (
            "menu-challenges-660x440",
            660,
            440,
            Page::Home,
            false,
            0.,
            0,
        ),
        ("garage-progress", 1280, 720, Page::Garage, false, 0., 0),
        (
            "garage-progress-660x440",
            660,
            440,
            Page::Garage,
            false,
            0.,
            0,
        ),
    ] {
        let (frame, scores, log) = match source {
            1 => (&crowd_frame, &crowd_scores, &crowd_log),
            2 => (&team_frame, &team_scores, &team_log),
            _ => (&frame, &scores, &log),
        };
        let mut settings = Settings::default();
        let (report, now) = capture_award(&mut settings, frame, scores, log, heat);
        if page == Page::Garage {
            settings.progress.title = Some(0);
        }
        shots.push((
            dir.join(format!("xp-{name}.png")),
            width,
            height,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page,
                frame: Some(frame),
                scores,
                kills: log.records(),
                settings,
                heat,
                award: (page == Page::Results).then_some(report),
                xp_seconds: seconds,
                now,
                training: Default::default(),
            },
        ));
    }
    capture_menus(&mut shots)
}

/// The skirmish mode selector is a pair of radio buttons that the keyboard
/// (and so the gamepad's d-pad and confirm) can drive. The LAN host page,
/// which shares the arena menu, shows no selector.
#[cfg(test)]
#[test]
fn the_mode_selector_is_a_keyboard_radio_set_in_the_skirmish_house_rules_only() {
    use egui::accesskit::Role;
    use peck_session::Mode;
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
    let mut shot = MenuCapture {
        next_ride: None,
        replay_available: true,
        lan_role: None,
        rematch: None,
        account: AccountView::default(),
        relays: RelaysView::default(),
        lobby: None,
        page: Page::SkirmishSelect,
        frame: None,
        scores: &[],
        kills: &[],
        settings: Settings::default(),
        heat: false,
        award: None,
        xp_seconds: 0.,
        now: 0,
        training: Default::default(),
    };
    let radios = |out: &egui::FullOutput| {
        out.platform_output
            .accesskit_update
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .filter(|(_, node)| {
                node.role() == Role::RadioButton
                    && node.label().is_some_and(|l| l.starts_with("Match mode"))
            })
            .count()
    };
    let key = |key, pressed| egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    };
    // The modes are house rules: hidden until the panel opens.
    let out = paint_page(&ctx, screen, &mut shot, &blank);
    assert_eq!(radios(&out), 0);
    ctx.data_mut(|data| data.insert_temp(egui::Id::new(("house rules open", false)), true));
    let out = paint_page(&ctx, screen, &mut shot, &blank);
    assert_eq!(radios(&out), 3);
    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new(("skirmish mode", "Team Frag"))));
    paint_page(&ctx, screen, &mut shot, &blank);
    paint_page_with(
        &ctx,
        screen,
        &mut shot,
        &blank,
        vec![key(egui::Key::Enter, true), key(egui::Key::Enter, false)],
    );
    assert_eq!(shot.settings.skirmish_mode, Mode::Teams);
    paint_page_with(
        &ctx,
        screen,
        &mut shot,
        &blank,
        vec![key(egui::Key::ArrowLeft, true)],
    );
    assert_eq!(shot.settings.skirmish_mode, Mode::FreeForAll);
    for _ in 0..3 {
        paint_page_with(
            &ctx,
            screen,
            &mut shot,
            &blank,
            vec![key(egui::Key::ArrowRight, true)],
        );
    }
    assert_eq!(shot.settings.skirmish_mode, Mode::Cake);
    shot.page = Page::HostSelect;
    let out = paint_page(&ctx, screen, &mut shot, &blank);
    assert_eq!(radios(&out), 0);
}

#[cfg(test)]
mod target_text_tests {
    use super::*;
    use peck_session::Mode;

    #[test]
    fn skirmish_setup_states_the_target_the_match_will_play_to() {
        assert_eq!(
            mode_description(Mode::FreeForAll, 2),
            "Every rider for themselves. First to 10 frags."
        );
        assert_eq!(
            mode_description(Mode::FreeForAll, 7),
            "Every rider for themselves. First to 25 frags."
        );
        assert_eq!(
            mode_description(Mode::Cake, 7),
            "Hold the cake to score a point a second. First to 35."
        );
        assert_eq!(
            mode_description(Mode::Teams, 7),
            "Mint against Copper. First team to 24 frags."
        );
    }
}

/// Round 16: Accessibility with hold or toggle, Cruise and the menu text
/// size; menu pages at each text size; the house rules' Joust chip; and the
/// pad keyboard on the Garage's search and hex fields.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_round16_access -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round16_access() -> Result<(), Box<dyn std::error::Error>> {
    use account::tests::shot;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut shots = Vec::new();
    for (page, name) in [
        (Page::Accessibility, "accessibility"),
        (Page::Home, "home"),
        (Page::Settings, "settings"),
        (Page::SkirmishSelect, "skirmish"),
        (Page::Controls, "controls"),
        (Page::FieldGuide, "field-guide"),
        (Page::Courses, "courses"),
        (Page::Advanced, "game-options"),
    ] {
        for text in TextSize::ALL {
            for (w, h) in [(1280, 720), (660, 440)] {
                let mut s = shot(page, AccountView::default());
                s.settings.accessibility.text_size = text;
                if page == Page::Accessibility {
                    s.settings.accessibility.toggles =
                        (1 << crate::controls::RUN_FORWARD) | (1 << crate::controls::PECK);
                    s.settings.accessibility.cruise = true;
                }
                let file = format!("{name}-{text:?}-{w}x{h}.png").to_lowercase();
                shots.push((dir.join(file), w, h, s));
            }
        }
    }
    capture_menus(&mut shots)?;
    let mut house = vec![(
        dir.join("skirmish-house-rules-joust.png"),
        1080,
        648,
        shot(Page::SkirmishSelect, AccountView::default()),
    )];
    capture_menus(&mut house)?;
    TEST_PAD_KEYBOARD.with(|k| k.set(true));
    let mut pad = shot(Page::Garage, AccountView::default());
    pad.settings.controller_active = true;
    let mut garage = vec![(dir.join("garage-search-pad-keyboard.png"), 1280, 720, pad)];
    let result = capture_menus(&mut garage);
    TEST_PAD_KEYBOARD.with(|k| k.set(false));
    result
}

/// Round 18: a room invite card and row and the pad keyboard at Standard
/// and Huge text; the Movement course and Gallop Gallery cards; Pause's
/// controls with Cruise on.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_round18_text -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round18_text() -> Result<(), Box<dyn std::error::Error>> {
    use account::tests::shot;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let invite = || AccountView {
        name: Some("Alex Rider".into()),
        invites: vec![InviteRow {
            from: "Sam".into(),
            code: "KMTRWX".into(),
        }],
        social: SocialView {
            hellos: vec!["Kit".into()],
            ..Default::default()
        },
        ..Default::default()
    };
    let mut shots = Vec::new();
    for text in [TextSize::Standard, TextSize::Huge] {
        for (w, h) in [(1280, 720), (660, 440)] {
            for (name, page) in [("invite-card", Page::Home), ("invite-row", Page::Garage)] {
                let mut s = shot(page, invite());
                s.settings.accessibility.text_size = text;
                let file = format!("{name}-{text:?}-{w}x{h}.png").to_lowercase();
                shots.push((dir.join(file), w, h, s));
            }
        }
        for (name, pick) in [("movement", 5), ("gallery", 3)] {
            let mut s = shot(Page::Courses, AccountView::default());
            s.settings.accessibility.text_size = text;
            s.settings.course_pick = pick;
            if name == "movement" {
                s.settings.best_lap = 41 * peck_session::HZ;
                s.settings.best_splits = Some([300, 700, 1150, 1500, 1800, 2160, 2460]);
            }
            let file = format!("course-{name}-{text:?}-1280x720.png").to_lowercase();
            shots.push((dir.join(file), 1280, 720, s));
        }
    }
    let (live, scores, ..) = menu_audit::matches();
    let mut pause = shot(Page::Pause, AccountView::default());
    pause.frame = Some(live);
    pause.scores = scores;
    pause.settings.accessibility.cruise = true;
    shots.push((dir.join("pause-cruise-1280x720.png"), 1280, 720, pause));
    capture_menus(&mut shots)?;
    TEST_PAD_KEYBOARD.with(|k| k.set(true));
    let mut pads = Vec::new();
    for text in [TextSize::Standard, TextSize::Huge] {
        for (w, h) in [(1280, 720), (660, 440)] {
            let mut s = shot(Page::Join, AccountView::default());
            s.settings.controller_active = true;
            s.settings.accessibility.text_size = text;
            let file = format!("pad-keyboard-{text:?}-{w}x{h}.png").to_lowercase();
            pads.push((dir.join(file), w, h, s));
        }
    }
    let result = capture_menus(&mut pads);
    TEST_PAD_KEYBOARD.with(|k| k.set(false));
    result
}

/// Round 17's version help: Join a match after 8 s with nothing heard, a
/// room listed on a newer version, Home's update chip, the host page's
/// version line and the Gameplay tab's "Check for new versions".
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_round17_version -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_round17_version() -> Result<(), Box<dyn std::error::Error>> {
    use account::tests::shot;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    for (name, page, account) in [
        ("join-empty-help", Page::Join, AccountView::default()),
        ("join-newer-room", Page::Join, menu_audit::newer_room()),
        ("home-update-chip", Page::Home, AccountView::default()),
        ("home-update-chip-apt", Page::Home, AccountView::default()),
        (
            "host-version-line",
            Page::HostSelect,
            AccountView::default(),
        ),
        (
            "game-options-gameplay",
            Page::Advanced,
            AccountView::default(),
        ),
    ] {
        menu_audit::version_help(name);
        let mut shots: Vec<_> = [(1280, 720), (1080, 648), (660, 440)]
            .into_iter()
            .map(|(w, h)| {
                (
                    dir.join(format!("{name}-{w}x{h}.png")),
                    w,
                    h,
                    shot(page, account.clone()),
                )
            })
            .collect();
        let result = capture_menus(&mut shots);
        menu_audit::version_help("");
        result?;
    }
    Ok(())
}

/// The front door: Home, the skirmish and host setup pages and Game options,
/// with default settings, so the standard mode's layout can be checked.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_front_door -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_front_door() -> Result<(), Box<dyn std::error::Error>> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut shots: Vec<_> = [
        ("home", Page::Home),
        ("skirmish", Page::SkirmishSelect),
        ("host", Page::HostSelect),
        ("game-options", Page::Advanced),
        ("game-options-audio", Page::Advanced),
        ("game-options-gameplay", Page::Advanced),
        ("game-options-controller", Page::Advanced),
        ("game-options-house", Page::Advanced),
        ("settings", Page::Settings),
        ("accessibility", Page::Accessibility),
    ]
    .into_iter()
    .map(|(name, page)| {
        (
            dir.join(format!("{name}.png")),
            1280,
            720,
            MenuCapture {
                next_ride: None,
                replay_available: true,
                lan_role: None,
                rematch: None,
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                page,
                frame: None,
                scores: &[],
                kills: &[],
                settings: Settings {
                    rider_name: if name == "settings" {
                        "Wren Tally".into()
                    } else {
                        String::new()
                    },
                    ..Settings::default()
                },
                heat: false,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
            },
        )
    })
    .collect();
    capture_menus(&mut shots)?;
    // The house rules panel, open on the skirmish page with experiments on.
    let mut house = Settings::default();
    house.skirmish_mode = peck_session::Mode::Teams;
    house.twists =
        peck_session::Twists(peck_session::Twists::NOBODY_DIES | peck_session::Twists::BREAKAWAY);
    let mut shots = vec![(
        dir.join("skirmish-house-rules.png"),
        1280,
        720,
        MenuCapture {
            next_ride: None,
            replay_available: true,
            lan_role: None,
            rematch: None,
            account: AccountView::default(),
            relays: RelaysView::default(),
            lobby: None,
            page: Page::SkirmishSelect,
            frame: None,
            scores: &[],
            kills: &[],
            settings: house,
            heat: false,
            award: None,
            xp_seconds: 0.,
            now: 0,
            training: Default::default(),
        },
    )];
    capture_menus(&mut shots)?;
    // Paused in a Breakaway match with the Arena FPS tips and rider controls.
    use peck_session::authority::*;
    let mut game = peck_session::Game::new(
        peck_session::Rules {
            bots: 4,
            seats: 8,
            twists: peck_session::Twists::STANDARD,
            ..Default::default()
        },
        5,
    );
    for tick in 1..=3 * peck_session::HZ {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ)?)?;
    }
    let scores: Vec<_> = game.scores().collect();
    let frame = game.snapshot(scores[0].id).ok_or("no frame")?;
    let mut shots = vec![(
        dir.join("pause-breakaway.png"),
        1280,
        720,
        MenuCapture {
            next_ride: None,
            replay_available: true,
            lan_role: None,
            rematch: None,
            account: AccountView::default(),
            relays: RelaysView::default(),
            lobby: None,
            page: Page::Pause,
            frame: Some(&frame),
            scores: &scores,
            kills: &[],
            settings: Settings::default(),
            heat: false,
            award: None,
            xp_seconds: 0.,
            now: 0,
            training: Default::default(),
        },
    )];
    capture_menus(&mut shots)
}
