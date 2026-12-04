use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, TextureId, Ui, pos2, vec2};
use peck_session::{
    AimTarget, GATES, Item, KillRecord, MATCH_TICKS, MedalAward, ScoreEntry, Snapshot, Team,
    Weapon, team_totals,
};
pub const PAPER: Color32 = Color32::from_rgb(250, 240, 213);
pub const INK: Color32 = Color32::from_rgb(23, 34, 39);
const ORANGE: Color32 = Color32::from_rgb(255, 150, 83);
const MINT: Color32 = Color32::from_rgb(110, 237, 206);
/// Team Frag's second side. Copper riders are also drawn as chevrons and Mint
/// riders as diamonds, so the sides never differ by colour alone.
const COPPER: Color32 = Color32::from_rgb(232, 133, 74);
const LOW_HEALTH: i16 = 30;
mod cake_hud;
mod hurt;
mod progress;
mod run_hud;
mod stats;
pub mod training;
const PICKUP_MARKER_HEIGHT: f32 = 1.65;
/// How long a leave or restart button waits for its second press.
const CONFIRM_SECONDS: f64 = 3.;
#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Lap,
    TargetResults,
    TrainingDone,
    Cup,
    FieldGuide,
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
    Heat,
    Fullscreen,
    SelectSkirmish,
    SelectHost,
    Replay,
    ReplayLibrary,
    WatchRecording(usize),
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
    /// Enter or leave photo mode in the replay viewer.
    ReplayPhoto,
    /// Save the current photo-mode view as a picture.
    ReplayPhotoSave,
    /// Save a clip around the current replay frame.
    ReplayClip,
    RideCamera,
    ReconnectAudio,
    Garage,
    Advanced,
    Accessibility,
    Controls,
    Bind(usize),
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
    Bots,
    Host,
    StartGrid,
    Browse,
    QuickJoin,
    Room(std::net::SocketAddr),
    Address,
    Settings,
    Back,
    Resume,
    Quit,
    Home,
    Rematch,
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

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum GraphicsPreset {
    UltraLow,
    Low,
    Medium,
    High,
}

impl GraphicsPreset {
    const ALL: [Self; 4] = [Self::UltraLow, Self::Low, Self::Medium, Self::High];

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
        }
    }

    fn detail_and_scale(self, output: u8) -> (u8, f32) {
        match self {
            Self::UltraLow => (0, 0.52),
            Self::Low => (0, 0.8),
            Self::Medium if output == 2 => (1, 0.75),
            Self::Medium => (1, 0.9),
            Self::High => (2, 1.),
        }
    }

    pub fn apply(self, settings: &mut Settings) {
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

#[derive(Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Accessibility {
    reticle: ReticleStyle,
    pub reduce_motion: bool,
    pub reduce_flashes: bool,
    pub directional_captions: bool,
    large_hud: bool,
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
    /// Rider XP, titles and the week's challenges.
    pub progress: crate::progression::Progress,
    pub best_lap_recording: Option<String>,
    pub show_practice_pace: bool,
    pub ride_camera: RideCamera,
    pub best_splits: Option<[u32; 7]>,
    pub fullscreen: bool,
    pub seen_opening: bool,
    #[serde(default)]
    pub hardware_preset: bool,
    pub outlines: bool,
    pub antialias: bool,
    pub brightness: f32,
    pub shake: f32,
    pub accessibility: Accessibility,
    pub invert_y: bool,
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
    pub texture: u8,
    pub shadows: u8,
    pub detail: u8,
    pub effects: u8,
    pub scale: f32,
    pub dynamic: bool,
    pub minimum: f32,
    pub target: u16,
    pub cap: u16,
    pub speed_fov: bool,
    pub master_volume: f32,
    pub music: f32,
    pub ambience: f32,
    pub voice: f32,
    pub bindings: crate::controls::Bindings,
    pub difficulty: u8,
    pub volume: f32,
    pub sensitivity: f32,
    pub controller_sensitivity: f32,
    pub controller_bindings: crate::gamepad::Bindings,
    pub controller_sticks: crate::gamepad::Sticks,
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
    /// Whether Basic training has been offered and finished.
    pub training: crate::basic_training::Record,
    /// Experimental rules for skirmishes and hosted LAN rooms (v44).
    pub twists: peck_session::Twists,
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
            progress: Default::default(),
            best_lap_recording: None,
            show_practice_pace: true,
            ride_camera: RideCamera::default(),
            best_splits: None,
            fullscreen: false,
            seen_opening: false,
            hardware_preset: true,
            outlines: true,
            antialias: false,
            brightness: 1.,
            shake: 0.25,
            accessibility: Accessibility::default(),
            invert_y: false,
            output: 0,
            map: Default::default(),
            livery: 0,
            inspection_angle: 0.,
            inspection: Inspection::Full,
            saved_looks: [None; 3],
            stride_preview: 0,
            texture: 0,
            shadows: 0,
            detail: 0,
            effects: 0,
            scale: 1.,
            dynamic: false,
            minimum: 0.6,
            target: 60,
            cap: 60,
            speed_fov: true,
            master_volume: 1.,
            music: 0.32,
            ambience: 0.45,
            voice: 0.5,
            bindings: Default::default(),
            difficulty: 1,
            volume: 0.55,
            sensitivity: 1.,
            controller_sensitivity: 1.,
            controller_bindings: Default::default(),
            controller_sticks: Default::default(),
            controller_active: false,
            fov: 78.,
            bots: 7,
            skirmish_mode: peck_session::Mode::FreeForAll,
            lan_bots: 0,
            aim_assist: true,
            lan_mode: peck_session::Mode::FreeForAll,
            training: Default::default(),
            twists: Default::default(),
        }
    }
}
impl Settings {
    pub fn effects_volume(&self) -> f32 {
        self.master_volume.clamp(0., 1.) * self.volume.clamp(0., 1.)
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
        // A rider who already has matches behind them is not met with the offer.
        if self.matches > 0 {
            self.training.offered = true;
        }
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
}
pub struct Panel<'a> {
    ui: &'a mut Ui,
    origin: Pos2,
    scale: f32,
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
    fn text(&self, x: f32, y: f32, size: f32, text: &str, color: Color32, display: bool) {
        self.ui.painter().text(
            self.xy(x, y),
            Align2::LEFT_TOP,
            text,
            FontId::new(
                size * self.scale,
                if display {
                    FontFamily::Name("Display".into())
                } else {
                    FontFamily::Proportional
                },
            ),
            color,
        );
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
        let r = self.rect(x, y, w, 41.);
        let resp = self.ui.interact(r, id, egui::Sense::click());
        accessible_button(&resp, label);
        let color = if resp.hovered() || resp.has_focus() {
            MINT
        } else if hot {
            ORANGE
        } else {
            Color32::from_rgb(49, 64, 69)
        };
        self.ui.painter().rect_filled(r, 2., color);
        self.text(
            x + 13.,
            y + 4.,
            24.,
            label,
            if hot || resp.hovered() || resp.has_focus() {
                INK
            } else {
                PAPER
            },
            true,
        );
        self.text(
            x + w - 26.,
            y + 9.,
            16.,
            ">",
            if hot || resp.hovered() { INK } else { PAPER },
            false,
        );
        resp
    }
    fn primary_button(&mut self, x: f32, y: f32, w: f32, label: &str) -> bool {
        mark_primary(self.ui.ctx(), egui::Id::new(label));
        let confirm = unfocused_confirm(self.ui);
        self.button(x, y, w, label, true) || confirm
    }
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
#[derive(Clone, Copy, PartialEq, Eq)]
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
    pub missed_gate: bool,
    pub spring_cue: Option<crate::spring_return::SpringCue>,
    pub rooms: &'a [peck_session::LanRoom],
    pub page: Page,
    pub pending_scene: Option<Choice>,
    pub replay_path: &'a mut String,
    pub can_drop_recordings: bool,
    pub world_visible: bool,
    pub recommended_graphics: GraphicsPreset,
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
    pub aim: glam::Vec3,
    pub frame: Option<&'a Snapshot>,
    pub companion: Option<CompanionGuide>,
    pub circuit_crop: Rect,
    pub crest: TextureId,
    pub plans: [TextureId; 3],
    pub menu_art: &'a egui::TextureHandle,
    pub portraits: TextureId,
    pub status: &'a str,
    pub binding: Option<crate::controls::BindingEdit>,
    pub binding_note: Option<&'static str>,
    pub pad_connected: bool,
    pub pickup_label: Option<&'a str>,
    pub invite: Option<&'a (String, String)>,
    pub lan_role: Option<LanRole>,
    pub lobby: Option<&'a peck_session::LobbyStatus>,
    pub lobby_rider: Option<u64>,
    pub searching: bool,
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
    pub replay_scan: bool,
    pub replay_available: bool,
    pub replay: Option<crate::viewer::Controls>,
    pub scoreboard: bool,
    pub scores: &'a [peck_session::ScoreEntry],
    /// Frags and unseats known this match, in sequence order.
    pub kills: &'a [KillRecord],
    /// Names for the riders in `kills`, including any who have left.
    pub roster: &'a [peck_session::ScoreEntry],
    pub started: Option<u32>,
    pub address: &'a mut String,
    pub settings: &'a mut Settings,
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

pub(crate) fn interface_scale(size: egui::Vec2, large_hud: bool) -> f32 {
    let standard = (size.y / 680.).min(size.x / 900.).clamp(0.53, 1.7);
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
    }
    pub fn set(twists: Twists) {
        TWISTS.with(|t| t.set(twists));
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
        if furthest() {
            return if count == 1 { "metre" } else { "metres" };
        }
        match (knock_offs(), count == 1) {
            (false, true) => "frag",
            (false, false) => "frags",
            (true, true) => "knock-off",
            (true, false) => "knock-offs",
        }
    }
    /// Free-for-all target for `riders` under rules `version`.
    pub fn target(version: u8, riders: usize) -> i16 {
        peck_session::score_target(version, twists(), riders)
    }
    pub fn team_target(riders: usize) -> i16 {
        peck_session::team_score_target(twists(), riders)
    }
}

pub fn paint(ui: &mut Ui, m: Menu<'_>) -> Option<Choice> {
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
    let screen = ui.max_rect();
    let scale = interface_scale(
        screen.size(),
        m.page == Page::Play && m.settings.accessibility.large_hud,
    );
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
    if !m.world_visible && !matches!(m.page, Page::Home | Page::FieldGuide) {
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
    if m.page == Page::Replay {
        use crate::viewer::Transport;
        let replay = m.replay?;
        let state = replay.state;
        let timestamp = |tick: u32, precise: bool| {
            let base = format!("{}:{:02}", tick / 3600, tick / 60 % 60);
            if !precise {
                base
            } else {
                format!("{base}.{:03}", (tick % 60) * 1000 / 60)
            }
        };
        let y = screen.height() / scale - 216.;
        let extra = if replay.interrupted { 25. } else { 0. };
        panel(&p, 20., y - 74. - extra, 493., 267. + extra);
        if replay.interrupted {
            p.text(
                32.,
                y - 93.,
                16.,
                "Recording interrupted · Showing saved portion",
                ORANGE,
                false,
            );
        }
        let mut displayed_tick = replay.tick;
        let mut dragging = replay.scrubbing;
        let mut timeline_action = None;
        if let Some(duration) = replay.duration.filter(|end| *end > 0) {
            let bounds = p.rect(32., y - 3., 457., 26.);
            let span = bounds.shrink2(vec2(5. * scale, 0.));
            let rail = ReplayTimeline {
                bounds,
                span,
                duration,
                scale,
                fights: &replay.fights,
            };
            let id = egui::Id::new("replay-timeline");
            let mut press = p.ui.data(|data| data.get_temp::<FightPress>(id));
            let input = p.ui.input(|input| {
                rail.input(&input.events, replay.tick, replay.scrubbing, &mut press)
            });
            p.ui.data_mut(|data| {
                if let Some(press) = press {
                    data.insert_temp(id, press);
                } else {
                    data.remove::<FightPress>(id);
                }
            });
            if let Some(input) = input {
                timeline_action = Some(match input {
                    TimelineInput::Scrub { tick, held } => {
                        displayed_tick = tick;
                        dragging = held;
                        Choice::ReplayScrub { tick, held }
                    }
                    TimelineInput::Fight(tick) => {
                        displayed_tick = tick;
                        dragging = false;
                        Choice::ReplayFight(tick)
                    }
                });
            }
            let timeline = p.ui.interact(bounds, id, egui::Sense::hover());
            if let Some(pos) = timeline.hover_pos() {
                let tick = timeline_tick(pos, span, duration);
                let hint = if let Some((at, result)) = rail.fight_at(pos) {
                    let event = match (result.frags, result.knocked_out) {
                        (0, _) => "Knockout".into(),
                        (1, false) => format!("{} scored", capitalised(wording::point(1))),
                        (count, true) => format!("Knockout and {}", frag_count(i16::from(count))),
                        (count, false) => format!("{count} frags scored"),
                    };
                    format!("{event}   ·   Click to pause at {}", timestamp(at, true))
                } else {
                    format!("Seek to {}", timestamp(tick, true))
                };
                timeline
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(hint);
            }
            if dragging {
                p.ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            let track = Rect::from_center_size(span.center(), vec2(span.width(), 4. * scale));
            let head = egui::lerp(track.x_range(), displayed_tick as f32 / duration as f32);
            p.ui.painter()
                .rect_filled(track, 2., Color32::from_gray(104));
            p.ui.painter().rect_filled(
                Rect::from_min_max(track.min, pos2(head, track.bottom())),
                2.,
                MINT,
            );
            for (at, result) in &replay.fights {
                let x = rail.mark_x(*at);
                for (visible, sign, color) in [
                    (result.frags > 0, -1., MINT),
                    (result.knocked_out, 1., ORANGE),
                ] {
                    if visible {
                        p.ui.painter().line_segment(
                            [
                                pos2(x, track.center().y + sign * 3. * scale),
                                pos2(x, track.center().y + sign * 9. * scale),
                            ],
                            Stroke::new(2. * scale, color),
                        );
                    }
                }
            }
            p.ui.painter()
                .circle_filled(pos2(head, track.center().y), 5. * scale, PAPER);
        }
        let precise = dragging || state != Transport::Playing;
        let elapsed = timestamp(displayed_tick, precise);
        let time = replay.duration.map_or_else(
            || elapsed.clone(),
            |d| format!("{elapsed} / {}", timestamp(d, precise)),
        );
        let status = if replay.seeking || displayed_tick != replay.tick {
            "Seeking"
        } else if dragging {
            "Scrubbing"
        } else {
            match state {
                Transport::Playing => "Replay",
                Transport::Paused => "Paused",
                Transport::Finished => "Finish",
            }
        };
        p.text(
            32.,
            y - 66.,
            20.,
            &format!("{status}   {time}"),
            PAPER,
            true,
        );
        let mut control = None;
        for (x, forward, label) in [(289., false, "‹ Frame"), (394., true, "Frame ›")] {
            let available = if forward {
                replay.duration.is_none_or(|end| replay.tick < end)
            } else {
                replay.tick > 0
            };
            if !available {
                p.text(x + 9., y - 64., 19., label, Color32::from_gray(165), true);
            } else if chip(&mut p, [x, y - 68., 95., 28.], label, false) {
                control = Some(Choice::ReplayFrame(forward));
            }
        }
        let follow = m.frame.zip(replay.rider_number).map_or_else(
            || "Waiting for riders".to_owned(),
            |(s, number)| {
                let character = peck_session::Appearance::unpack(s.own.livery).rider;
                let name = character_label(s.id, character, number.shared_character);
                format!("Rider {}/{}   ·   {name}", number.index, number.count)
            },
        );
        p.text(32., y - 32., 18., &follow, PAPER, true);
        if let Some(s) = m.frame {
            let condition = if s.own.dead > 0 {
                let respawn = s.tick.saturating_add(u32::from(s.own.dead));
                if s.outcome.is_some() {
                    "Eliminated".into()
                } else if let Some(finish) = replay.next_match_finish.filter(|&end| end <= respawn)
                {
                    let ticks = finish.saturating_sub(s.tick) as u8;
                    format!("Match ends in {:.1} s", countdown_seconds(ticks))
                } else if respawn <= replay.verified_through {
                    format!("Respawn in {:.1} s", countdown_seconds(s.own.dead))
                } else {
                    "Knocked out".into()
                }
            } else if m.companion.is_some_and(|bird| bird.spooked) {
                "Ostrich spooked".into()
            } else if m.companion.is_some_and(|bird| bird.returning) {
                "Ostrich returning".into()
            } else if s.own.kit.foot_ticks > 0 {
                "On foot".into()
            } else if s.spawn_shield().is_some() {
                "Back in the saddle".into()
            } else {
                "Mounted".into()
            };
            p.ui.painter().text(
                p.xy(489., y - 32.),
                Align2::RIGHT_TOP,
                condition,
                FontId::new(18. * scale, FontFamily::Name("Display".into())),
                if s.own.dead > 0 { ORANGE } else { MINT },
            );
        }
        let toggle = match state {
            Transport::Playing => "Pause",
            Transport::Paused => "Play",
            Transport::Finished => "Watch again",
        };
        if chip(&mut p, [32., y + 32., 125., 32.], toggle, false) {
            control = Some(Choice::ReplayToggle);
        }
        if replay.rider_number.is_some_and(|number| number.count > 1)
            && chip(&mut p, [165., y + 32., 139., 32.], "Next rider", false)
        {
            control = Some(Choice::ReplayNext);
        }
        let (exit, back) = if m.from_cup {
            ("Return to Cup", Choice::CupCard)
        } else if m.replay_from_library {
            ("Replays", Choice::ReplayLibrary)
        } else {
            ("Main menu", Choice::Home)
        };
        if chip(&mut p, [315., y + 32., 174., 32.], exit, false) {
            control = Some(back);
        }
        if chip(&mut p, [32., y + 72., 125., 30.], "Back 5 s", false) {
            control = Some(Choice::ReplayRewind);
        }
        if chip(
            &mut p,
            [165., y + 72., 139., 30.],
            if replay.half_speed {
                "Speed   ½×"
            } else {
                "Speed   1×"
            },
            replay.half_speed,
        ) {
            control = Some(Choice::ReplaySpeed);
        }
        if m.frame.is_none_or(|s| s.own.dead > 0) {
            let camera = if m.frame.is_some() {
                "Fallen camera"
            } else {
                "Arena camera"
            };
            p.text(324., y + 76., 19., camera, PAPER, true);
        } else if chip(
            &mut p,
            [315., y + 72., 174., 30.],
            if replay.chase {
                "Camera   Chase"
            } else if m.frame.is_some_and(|s| s.own.kit.foot_ticks > 0) {
                "Camera   First person"
            } else {
                "Camera   Saddle"
            },
            replay.chase,
        ) {
            control = Some(Choice::ReplayCamera);
        }
        for (x, width, forward, label) in [
            (32., 137., false, "Previous fight"),
            (176., 139., true, "Next fight"),
        ] {
            if let Some(tick) = replay.adjacent_fight(forward) {
                if chip(&mut p, [x, y + 112., width, 30.], label, false) {
                    control = Some(Choice::ReplayFight(tick));
                }
            } else {
                p.text(x + 9., y + 117., 18., label, Color32::from_gray(165), true);
            }
        }
        for (x, direction, color, label) in
            [(327., -1., MINT, "Frag"), (390., 1., ORANGE, "Knockout")]
        {
            let center = y + 127.;
            p.ui.painter().line_segment(
                [p.xy(x - 3., center), p.xy(x + 9., center)],
                Stroke::new(scale, Color32::from_gray(140)),
            );
            p.ui.painter().line_segment(
                [
                    p.xy(x + 3., center + 2. * direction),
                    p.xy(x + 3., center + 7. * direction),
                ],
                Stroke::new(2. * scale, color),
            );
            p.text(x + 14., y + 118., 15., label, PAPER, false);
        }
        if m.frame.is_some() && chip(&mut p, [32., y + 152., 157., 30.], "Photo mode   P", false) {
            control = Some(Choice::ReplayPhoto);
        }
        // Photo and clip outcomes, and replay errors.
        if !m.status.is_empty() {
            let top = y - 104. - extra;
            p.text(32., top, 16., m.status, PAPER, false);
            p.announce(
                p.rect(32., top, 460., 22.),
                egui::Id::new("replay status"),
                m.status,
            );
        }
        if let Some(done) = replay.exporting {
            let label = format!("Saving clip   {:.0}%", done * 100.);
            p.text(206., y + 157., 18., &label, MINT, true);
        } else if m.frame.is_some()
            && chip(&mut p, [197., y + 152., 157., 30.], "Save clip   C", false)
        {
            control = Some(Choice::ReplayClip);
        }
        // Team Frag recordings carry the same score line as the live HUD.
        let rows = if m.scores.is_empty() {
            m.roster
        } else {
            m.scores
        };
        if team_target(rows).is_some() {
            let (mint, copper) = team_totals(rows.iter().copied());
            panel(&p, 20., 17., 282., 54.);
            team_score_line(&p, 31., 26., 25., mint, copper);
            p.accessible_label(
                p.rect(31., 25., 250., 38.),
                egui::Id::new("replay team score"),
                &format!("Mint {mint}, Copper {copper}"),
            );
        }
        // The feed and frag banner from the followed rider's point of view.
        if let Some(s) = m.frame.filter(|s| !s.practice) {
            let awards = peck_session::medals(m.kills, s.id);
            let w = screen.width() / scale;
            let feed = kill_feed(&p, w - 20., 20., s.tick, s.id, m.kills, m.roster, &awards);
            if let Some(cake) = &s.cake {
                let top = if feed.is_finite() {
                    (feed.bottom() - screen.top()) / scale + 6.
                } else {
                    20.
                };
                cake_hud::feed(&p, w - 20., top, s.tick, cake, m.roster);
            }
            let frag_tick = s.last_frag.tick;
            if frag_tick > 0
                && let Some(age) = s.tick.checked_sub(frag_tick)
                && age < 75
            {
                let (label, medals) = frag_banner_text(
                    m.kills,
                    &awards,
                    s.id,
                    frag_tick,
                    s.last_frag.points,
                    m.roster,
                );
                banner_box(
                    &p,
                    screen.center() + vec2(0., 35. * scale),
                    label,
                    Color32::from_rgb(255, 211, 134),
                    &medals,
                    false,
                );
            }
        }
        return timeline_action.or(control);
    }
    if m.page == Page::Intro {
        if p.fullscreen_button(screen, m.settings) {
            return Some(Choice::Fullscreen);
        }
        let name = m.frame.map(|s| {
            &crate::garage::COUNCIL[peck_session::Appearance::unpack(s.own.livery).rider].name
        });
        let h = screen.height() / scale;
        panel(&p, 29., h - 180., 341., 107.);
        p.text(
            42.,
            h - 171.,
            17.,
            &format!(
                "THE COOP    /    {}",
                name.map_or("RACE DAY", String::as_str)
            ),
            MINT,
            true,
        );
        p.text(40., h - 143., 51., "PECKING ORDER", PAPER, true);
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
                    FontId::new(size * scale, FontFamily::Name("Display".into())),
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
        let s = m.frame?;
        if s.own.dead > 0 {
            let w = screen.width() / scale;
            let x = w * 0.5 - 150.;
            let y = 24.;
            let finish = finish_during_knockout(s, m.started, m.heat_ticks());
            // How the next life starts depends on the recording's rules.
            let respawn_note = (finish.is_none() && s.version >= 19 && !s.practice).then_some(
                if s.version >= peck_session::SADDLE_RESPAWN_VERSION {
                    "Back in the saddle, shielded until you fire."
                } else {
                    "Your ostrich will run to your new spawn."
                },
            );
            let recall = respawn_note.is_some();
            panel(&p, x, y, 300., if recall { 98. } else { 78. });
            let weapon = s.own.hit_by.name();
            let cause = match s
                .own
                .attacker_rider
                .map(usize::from)
                .filter(|&r| r < crate::garage::COUNCIL.len())
            {
                Some(rider) => match s.eliminated_by {
                    Some(id) => format!("{}  ·  {weapon}", race_name(m.scores, id, rider)),
                    None => format!("Rival {}  ·  {weapon}", crate::garage::COUNCIL[rider].name),
                },
                None => format!("Eliminated by {weapon}"),
            };
            p.text(x + 12., y + 7., 15., &cause, ORANGE, false);
            let event = if m.heat { "Heat" } else { "Match" };
            let headline = match (m.connection_stalled, finish) {
                (true, _) => "Waiting for host updates".into(),
                (_, Some(0)) => format!("{event} complete"),
                (_, Some(ticks)) => format!("{event} ends in {:.1} s", countdown_seconds(ticks)),
                (_, None) => format!("Back on the grid in {:.1} s", countdown_seconds(s.own.dead)),
            };
            p.text(x + 12., y + 29., 29., &headline, PAPER, true);
            if !s.practice {
                let awards = peck_session::medals(m.kills, s.id);
                let feed = kill_feed(&p, w - 20., 20., s.tick, s.id, m.kills, m.roster, &awards);
                if let Some(cake) = &s.cake {
                    let top = if feed.is_finite() {
                        (feed.bottom() - screen.top()) / scale + 6.
                    } else {
                        20.
                    };
                    cake_hud::feed(&p, w - 20., top, s.tick, cake, m.roster);
                }
            }
            if let Some(note) = respawn_note {
                p.text(x + 12., y + 67., 15., note, MINT, false);
            }
            // Show who got you: a marker through walls with their health and range.
            if finish.is_none()
                && !m.scoreboard
                && let Some(rival) = crate::scene::killer(s)
            {
                let rider = s.own.attacker_rider.map_or(0, usize::from);
                let label = format!(
                    "{}  ·  {} HP",
                    race_name(m.scores, rival.id, rider).to_uppercase(),
                    rival.hp
                );
                world_marker(
                    &p,
                    screen,
                    &m,
                    (peck_session::unpack(rival.xyz), 2.4, &label),
                    p.rect(x, y, 300., if recall { 98. } else { 78. }),
                    &[],
                );
            }
            if m.scoreboard {
                cake_hud::standings(
                    &p,
                    w / 2. - 157.,
                    if recall { 134. } else { 122. },
                    16,
                    m.scores,
                    m.kills,
                    s,
                    "MATCH STANDINGS",
                );
            }
            return None;
        }
        let low_health = low_health(s);
        if low_health {
            // A steady edge, not a flash: it stays with Reduce combat flashes.
            draw_low_health_edges(p.ui.painter(), screen, scale);
        }
        let sight = s.primary_sight(m.aim);
        let primary = sight.weapon;
        let readiness =
            WeaponReadiness::current(primary, &s.own, peck_session::Balance::at(s.version));
        let saddle = m.first_person;
        let project = |world| {
            let clip = m.matrix * crate::scene::graphics(world).extend(1.);
            (clip.w > 0.001).then(|| {
                screen.center()
                    + vec2(clip.x * screen.width(), -clip.y * screen.height()) / (2. * clip.w)
            })
        };
        let centre = if saddle && primary != Weapon::Peck {
            screen.center()
        } else {
            let point = project(sight.point).unwrap_or(screen.center());
            if saddle {
                screen.shrink(16. * scale).clamp(point)
            } else {
                point
            }
        };
        let recovery = recovery_pad(s);
        let recovery_guide =
            recovery.map(|i| RecoveryGuide::at(s, m.matrix, m.viewpoint, s.arena.map.pads()[i].1));
        let companion = m.companion;
        let nearby_pickup = if !s.practice && s.own.hp > 0 {
            let use_key = m.settings.bound_key(6);
            crate::pickups::nearby_prompt(s, use_key)
                .filter(|pickup| m.pickup_label.is_none() || pickup.pending_reclaim)
        } else {
            None
        };
        if !s.practice || m.target_practice {
            let target_label = if s.own.hp > 0 {
                mark_targets(
                    &p,
                    screen,
                    s,
                    m.matrix,
                    &sight,
                    m.target_markers,
                    m.team_rows(),
                )
            } else {
                Rect::NOTHING
            };
            for (i, (item, point)) in s.arena.map.pads().iter().enumerate() {
                let timer = s.arena.timers[i];
                let marker = *point + glam::Vec3::Y * PICKUP_MARKER_HEIGHT;
                let power_weapon = item.weapon() == Some(peck_session::Weapon::Zap);
                if (timer == 0 && !power_weapon && recovery != Some(i))
                    || s.own.pos.distance_squared(marker)
                        > if power_weapon { 52. * 52. } else { 36. * 36. }
                    || s.arena.map.occluded(s.own.eye(), marker)
                {
                    continue;
                }
                let pos = m.matrix * crate::scene::graphics(marker).extend(1.);
                if !in_pickup_view(pos) {
                    continue;
                }
                let xy = screen.center()
                    + vec2(
                        pos.x / pos.w * screen.width(),
                        -pos.y / pos.w * screen.height(),
                    ) * 0.5;
                if s.actor_blocks_view(m.viewpoint.position, marker) {
                    continue;
                }
                let label = if recovery == Some(i) {
                    "SEED POUCH".to_owned()
                } else if timer == 0 {
                    "ZAP READY".to_owned()
                } else {
                    format!(
                        "{}  {}s",
                        item.weapon().map_or("SEED POUCH", |v| v.label()),
                        timer.div_ceil(60)
                    )
                };
                let mut painter = p.ui.painter().clone();
                let text = painter.layout_no_wrap(
                    label,
                    FontId::proportional((12. * scale).max(10.)),
                    PAPER,
                );
                let (plate, opacity) =
                    pickup_plate(xy, text.size() + vec2(12., 4.) * scale, centre, scale);
                if opacity <= 0. || plate.intersects(target_label) {
                    continue;
                }
                painter.multiply_opacity(opacity);
                painter.rect_filled(plate, 2., INK);
                painter.galley(plate.center() - text.size() * 0.5, text, PAPER);
            }
            if let Some(pickup) = nearby_pickup
                .as_ref()
                .filter(|p| p.actionable && !m.scoreboard)
                && recovery_guide.is_none_or(|guide| pickup.at != guide.point)
            {
                let marker = pickup.at + glam::Vec3::Y;
                if let Some(point) = project(marker)
                    && screen.shrink(12. * scale).contains(point)
                    && point.distance(centre) > 18. * scale
                    && !target_label.expand(8. * scale).contains(point)
                    && !s.arena.map.occluded(m.viewpoint.position, marker)
                    && !s.actor_blocks_view(m.viewpoint.position, marker)
                {
                    let pin = [vec2(0., -5.5), vec2(5.5, 0.), vec2(0., 5.5), vec2(-5.5, 0.)]
                        .map(|offset| point + offset * scale);
                    p.ui.painter().add(egui::Shape::convex_polygon(
                        pin.to_vec(),
                        MINT,
                        Stroke::new(1.5 * scale, INK),
                    ));
                }
            }
        }
        // The joust (v48): riding at a rival ahead, a reminder of the beak.
        let (x, z) = (f32::from(s.own.yaw) / 10430.378).sin_cos();
        let nose = glam::Vec3::new(x, 0., z);
        let joust_rules =
            s.twists.nobody_dies() && s.version >= peck_session::JOUST_VERSION && !s.practice;
        let rival_ahead = s.others.iter().any(|o| {
            let gap = (o.position() - s.own.pos).with_y(0.);
            o.mounted && gap.length() < 25. && nose.dot(gap.normalize_or_zero()) > 0.85
        });
        if joust_rules
            && !s.couched
            && s.own.kit.foot_ticks == 0
            && s.own.speed() >= peck_session::SpeedBand::TROT + 2.
            && rival_ahead
        {
            let hint = format!("Hold {}  ·  Lower the beak", m.settings.key(7));
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                hint,
                FontId::proportional(13. * scale),
                PAPER.gamma_multiply(0.85),
            );
            let plate = Rect::from_center_size(
                centre + vec2(0., 44. * scale),
                text.size() + vec2(12., 4.) * scale,
            );
            painter.rect_filled(plate, 3., INK.gamma_multiply(0.7));
            painter.galley(plate.center() - text.size() * 0.5, text, PAPER);
        }
        // Bunting (v49): carrying a kit.
        if s.bunting > 0 && s.own.kit.foot_ticks == 0 && !s.couched {
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                format!("{}  ·  String bunting", m.settings.key(6)),
                FontId::proportional(13. * scale),
                PAPER,
            );
            let plate = Rect::from_center_size(
                centre + vec2(0., 70. * scale),
                text.size() + vec2(12., 4.) * scale,
            );
            painter.rect_filled(plate, 3., INK.gamma_multiply(0.7));
            painter.galley(plate.center() - text.size() * 0.5, text, PAPER);
        }
        // The joust (v48): your beak is down. No shooting until it's up.
        if s.couched {
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                "BEAK DOWN".into(),
                FontId::new(15. * scale, FontFamily::Name("Display".into())),
                INK,
            );
            let plate = Rect::from_center_size(
                centre + vec2(0., 44. * scale),
                text.size() + vec2(14., 5.) * scale,
            );
            painter.rect_filled(plate, 3., run_hud::CROWN_GOLD);
            painter.galley(plate.center() - text.size() * 0.5, text, INK);
        }
        // Bunting (v49): every line within 45 m is marked, so a rider at
        // full speed has a fair second's warning.
        for line in s
            .arena
            .objects
            .iter()
            .filter(|o| o.kind == peck_session::ObjectKind::Bunting)
        {
            let at =
                peck_session::unpack(line.xyz) + glam::Vec3::Y * (peck_session::ROPE_HEIGHT + 0.9);
            let distance = (at - s.own.pos).with_y(0.).length();
            if distance > 45. {
                continue;
            }
            if let Some(point) = project(at)
                && screen.shrink(12. * scale).contains(point)
                && !s.arena.map.occluded(m.viewpoint.position, at)
            {
                let painter = p.ui.painter();
                let text = painter.layout_no_wrap(
                    format!("BUNTING  {distance:.0} m"),
                    FontId::new(14. * scale, FontFamily::Name("Display".into())),
                    INK,
                );
                let plate = Rect::from_center_size(point, text.size() + vec2(12., 4.) * scale);
                painter.rect_filled(plate, 3., run_hud::CROWN_GOLD);
                painter.galley(plate.center() - text.size() * 0.5, text, INK);
                let tip = plate.center_bottom() + vec2(0., 7. * scale);
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        plate.center_bottom() - vec2(6. * scale, 0.),
                        plate.center_bottom() + vec2(6. * scale, 0.),
                        tip,
                    ],
                    run_hud::CROWN_GOLD,
                    Stroke::NONE,
                ));
            }
        }
        // A rival's honk or whistle (v45): a word above them while it lasts.
        for rival in s.others.iter().filter(|o| o.motion.honking()) {
            let at = peck_session::unpack(rival.xyz)
                + glam::Vec3::Y * if rival.mounted { 3.1 } else { 2.3 };
            if let Some(point) = project(at)
                && screen.shrink(12. * scale).contains(point)
                && !s.arena.map.occluded(m.viewpoint.position, at)
            {
                let word = if rival.mounted { "HONK!" } else { "WHEEP!" };
                let painter = p.ui.painter();
                let text = painter.layout_no_wrap(
                    word.into(),
                    FontId::new(17. * scale, FontFamily::Name("Display".into())),
                    PAPER,
                );
                let plate = Rect::from_center_size(point, text.size() + vec2(10., 4.) * scale);
                painter.rect_filled(plate, 3., ORANGE);
                painter.galley(plate.center() - text.size() * 0.5, text, INK);
            }
        }
        let w = screen.width() / scale;
        let h = screen.height() / scale;
        // Furthest run: each rival's place and run, and the crown.
        if let Some(view) = s.furthest.as_ref().filter(|_| !m.heat) {
            run_hud::overheads(&p, screen, s, view, m.scores, project, m.viewpoint.position);
            run_hud::crown_marker(&p, screen, s, view, m.matrix, m.scores);
        }
        // King of the Cake: the cake or its carrier, marked through walls.
        let cake = s.cake.as_ref().filter(|_| !s.practice && !m.heat);
        if let Some(cake) = cake {
            cake_hud::marker(&p, screen, s, cake, m.matrix, m.team_rows());
        }
        let heat_cup = m.settings.pick();
        let heat_def = crate::cup::def(heat_cup);
        let heat_stage = m.heat.then(|| m.settings.cup_at(heat_cup).stage() % 3);
        let awards = if s.practice {
            Vec::new()
        } else {
            peck_session::medals(m.kills, s.id)
        };
        let mut upper_panel = Rect::NOTHING;
        if m.target_practice {
            panel(&p, 20., 17., 328., 89.);
            p.text(32., 23., 14., "FIRING RANGE   /   THE COOP", MINT, false);
            p.text(
                31.,
                41.,
                26.,
                &format!(
                    "{} / {} TARGETS",
                    s.own.score,
                    peck_session::PRACTICE_TARGETS
                ),
                PAPER,
                true,
            );
            p.text(
                32.,
                78.,
                15.,
                &format!(
                    "Aim at a target and fire with {}.",
                    m.settings.key(crate::controls::PRIMARY_FIRE)
                ),
                PAPER,
                false,
            );
        } else if s.practice {
            panel(&p, 20., 17., 275., 66.);
            p.text(32., 23., 14., "TRAINING   /   THE COOP", MINT, false);
            p.text(
                31.,
                40.,
                27.,
                &format!(
                    "{:02}   {}",
                    s.trial.gate + 1,
                    GATES[s.trial.gate as usize].2
                ),
                PAPER,
                true,
            );
        } else {
            let seconds = match_seconds(s.tick, m.started, m.heat_ticks());
            let show_invite = seconds.is_none() && m.lan_role != Some(LanRole::Guest);
            let cake = s.cake.as_ref().filter(|_| !m.heat);
            let status_height = if m.heat {
                128.
            } else if cake.is_some() && seconds.is_some() {
                116.
            } else if show_invite {
                107.
            } else {
                84.
            };
            let teams = team_target(m.scores).filter(|_| !m.heat);
            panel(
                &p,
                20.,
                17.,
                if teams.is_some() || cake.is_some() {
                    282.
                } else {
                    244.
                },
                status_height,
            );
            let closing = seconds.is_some_and(|n| n <= 10);
            let title: std::borrow::Cow<'_, str> = match (closing, heat_stage) {
                (true, _) => "FINAL SECONDS".into(),
                (false, Some(heat)) => {
                    format!("Heat {}  ·  {}", heat + 1, s.arena.map.title()).into()
                }
                _ => s.arena.map.title().into(),
            };
            p.text(
                32.,
                23.,
                14.,
                &title,
                if closing { ORANGE } else { MINT },
                false,
            );
            if let (Some(seconds), Some(cake)) = (seconds, cake) {
                cake_hud::status(&p, s, cake, m.scores, seconds, closing);
            } else if let (Some(seconds), Some(target)) = (seconds, teams) {
                let (mint, copper) = team_totals(m.scores.iter().copied());
                team_score_line(&p, 31., 40., 25., mint, copper);
                let point = mint.max(copper) >= i32::from(target) - 3;
                let line = format!(
                    "{}:{:02}   ·   First to {target}   ·   You {}",
                    seconds / 60,
                    seconds % 60,
                    s.own.score
                );
                p.text(
                    32.,
                    75.,
                    15.,
                    &line,
                    if point || closing { ORANGE } else { PAPER },
                    point,
                );
                p.accessible_label(
                    p.rect(31., 39., 250., 54.),
                    egui::Id::new("team score"),
                    &format!(
                        "Mint {mint}, Copper {copper}. First to {target}. {} seconds left. You have {}.",
                        seconds,
                        frag_count(s.own.score)
                    ),
                );
            } else if let Some(seconds) = seconds {
                let score = if m.heat {
                    format!("{} FRAGS", s.own.score)
                } else {
                    format!(
                        "{} / {} {}",
                        s.own.score,
                        wording::target(s.version, m.scores.len()),
                        // The clock sits beside this line: keep it short.
                        if wording::furthest() {
                            "m"
                        } else if wording::knock_offs() {
                            "KOs"
                        } else {
                            "frags"
                        }
                    )
                };
                p.text(31., 39., 27., &score, PAPER, true);
                p.text(
                    172.,
                    39.,
                    27.,
                    &format!("{}:{:02}", seconds / 60, seconds % 60),
                    if closing { ORANGE } else { PAPER },
                    true,
                );
                let target = wording::target(s.version, m.scores.len());
                let (line, point) = match (&s.furthest, m.heat) {
                    (Some(view), false) => run_hud::status_line(m.scores, s.id, view),
                    _ => race_position(m.scores, s.id, s.own.score, target),
                };
                p.text(
                    32.,
                    75.,
                    15.,
                    &line,
                    if point { ORANGE } else { PAPER },
                    point,
                );
            } else {
                p.text(31., 39., 27., "Warm-up", PAPER, true);
                p.text(32., 75., 15., "Waiting for a second rider", PAPER, false);
                if show_invite {
                    p.text(32., 97., 14., "Esc  ·  Invite a rider", MINT, false);
                }
            }
            if m.heat {
                let total = m.settings.cup_at(heat_cup).live_total(s.own.score);
                p.text(
                    32.,
                    100.,
                    16.,
                    &format!("CUP {total}  ·  {}", heat_def.target(total)),
                    MINT,
                    true,
                );
                let track = p.rect(32., 126., 220., 5.);
                let painter = p.ui.painter();
                painter.rect_filled(track, 1., Color32::from_gray(84));
                let gold = f32::from(heat_def.bars[2]);
                let width = track.width() * f32::from(total).min(gold) / gold;
                painter.rect_filled(
                    Rect::from_min_size(track.min, vec2(width, track.height())),
                    1.,
                    MINT,
                );
                for score in [heat_def.bars[0], heat_def.bars[1]] {
                    let marker = track.left() + track.width() * f32::from(score) / gold;
                    painter.line_segment(
                        [
                            pos2(marker, track.top() - 2. * scale),
                            pos2(marker, track.bottom() + 2. * scale),
                        ],
                        Stroke::new(1.5 * scale, PAPER),
                    );
                }
            }
            let portrait_y = 20. + status_height;
            let own = peck_session::Appearance::unpack(s.own.livery);
            let u = (own.rider % 8) as f32 / 8.;
            let v = (own.rider / 8) as f32 / 4.;
            panel(&p, 20., portrait_y, 163., 32.);
            p.ui.painter().image(
                m.portraits,
                p.rect(22., portrait_y + 2., 28., 28.),
                Rect::from_min_max(pos2(u, v), pos2(u + 0.125, v + 0.25)),
                Color32::WHITE,
            );
            p.text(
                58.,
                portrait_y + 3.,
                19.,
                &race_name(m.scores, s.id, own.rider),
                PAPER,
                true,
            );
            if m.debug.is_none() {
                upper_panel = circuit_map(&p, w, s, &m, recovery_guide, companion);
            }
            let top = if upper_panel.is_finite() {
                (upper_panel.bottom() - screen.top()) / scale + 8.
            } else {
                53.
            };
            let feed = kill_feed(&p, w - 20., top, s.tick, s.id, m.kills, m.roster, &awards);
            upper_panel = upper_panel.union(feed);
            if let Some(cake) = cake {
                let below = if upper_panel.is_finite() {
                    (upper_panel.bottom() - screen.top()) / scale + 6.
                } else {
                    20.
                };
                let cake_feed = cake_hud::feed(&p, w - 20., below, s.tick, cake, m.roster);
                upper_panel = upper_panel.union(cake_feed);
                cake_hud::banner(&p, w, s, cake, m.scores);
            }
            // Furthest run: the pecking order under the feed.
            if let Some(view) = s.furthest.as_ref().filter(|_| !m.heat && !m.scoreboard) {
                let below = if upper_panel.is_finite() {
                    (upper_panel.bottom() - screen.top()) / scale + 6.
                } else {
                    20.
                };
                let bottom = run_hud::ladder_board(&p, w - 220., below, m.scores, s.id, view);
                upper_panel = upper_panel.union(p.rect(w - 220., below, 200., bottom - below));
            }
        }
        if let Some(objective) = m.training.objective {
            training::objective(&p, m.settings, &objective, 172.);
            if let Some((step, age)) = objective.cleared {
                training::cleared(&p, w, step, age, m.settings.accessibility.reduce_motion);
            }
        }
        let crossing = m.spring_cue == Some(crate::spring_return::SpringCue::Airborne);
        if !m.scoreboard && !m.captions.is_empty() {
            let y = if upper_panel.is_finite() {
                (upper_panel.bottom() - screen.top()) / scale + 11.
            } else if m.debug.is_some() {
                53.
            } else {
                20.
            };
            let x = w - 251.;
            let mut lines: Vec<(&str, &str, u8)> = Vec::with_capacity(m.captions.len());
            for cue in m.captions {
                let relative = cue.source - m.viewpoint.position;
                let direction = if relative.with_y(0.).length_squared() < 4. {
                    "close"
                } else {
                    compass_word(
                        relative.x.atan2(relative.z) - f32::from(m.viewpoint.yaw) / 10430.378,
                    )
                };
                if let Some((_, _, count)) = lines
                    .iter_mut()
                    .find(|(label, at, _)| *label == cue.label && *at == direction)
                {
                    *count += 1;
                } else {
                    lines.push((cue.label, direction, 1));
                }
            }
            let captions = panel(&p, x, y, 231., 35. + lines.len() as f32 * 22.);
            upper_panel = upper_panel.union(captions);
            p.text(x + 11., y + 7., 14., "COMBAT SOUNDS", MINT, true);
            for (row, (label, direction, count)) in lines.into_iter().enumerate() {
                let text = if count > 1 {
                    format!("{label}  ·  {direction}  ×{count}")
                } else {
                    format!("{label}  ·  {direction}")
                };
                p.text(
                    x + 11.,
                    y + 27. + row as f32 * 22.,
                    15.,
                    &text,
                    PAPER,
                    false,
                );
            }
        }
        // From v45 under Nobody dies: a rival's loose bird is in honking range.
        let shoo = (s.twists.nobody_dies()
            && s.version >= peck_session::MISCHIEF_VERSION
            && s.own.kit.foot_ticks == 0
            && s.arena.objects.iter().any(|o| {
                o.kind == peck_session::ObjectKind::Bird
                    && o.id != s.arena.own_bird
                    && peck_session::unpack(o.xyz).distance(s.own.pos) < peck_session::HONK_RANGE
            }))
        .then(|| format!("Loose bird nearby · {} to honk it away", m.settings.key(9)));
        let rider_notice = if m.connection_stalled {
            Some(("Waiting for host updates", ORANGE))
        } else if knocked_off(s) && s.twists.nobody_dies() {
            Some(("Thrown · Run back to your bird", ORANGE))
        } else if knocked_off(s) {
            Some(("Knocked off · Remount for full health", ORANGE))
        } else if s.spawn_shield().is_some() && s.own.spawn_tick == 0 {
            // The v43 opening shield at green.
            Some(("Opening shield · Held until you fire", MINT))
        } else if s.spawn_shield().is_some() {
            Some(("Back in the saddle · Shielded until you fire", MINT))
        } else if let Some(shoo) = &shoo {
            Some((shoo.as_str(), MINT))
        } else {
            m.spring_cue.map(|cue| match cue {
                crate::spring_return::SpringCue::Airborne => {
                    ("Spring launch · Over the bank", ORANGE)
                }
                crate::spring_return::SpringCue::Landed => ("Back in the arena", MINT),
            })
        };
        let briefing = heat_stage
            .filter(|_| s.tick < 360 && m.debug.is_none())
            .map(|_| {
                let arena = peck_session::ArenaId::ALL
                    .iter()
                    .position(|&a| a == s.arena.map)
                    .unwrap_or(0);
                crate::cup::LINES[arena]
            });
        let grid_go = !s.practice && s.tick <= 42 && (m.lan_role.is_none() || m.started == Some(1));
        let top_notice = rider_notice
            .map(|(text, tint)| {
                (
                    text,
                    tint,
                    FontId::new(19. * scale, FontFamily::Name("Display".into())),
                )
            })
            .or_else(|| {
                grid_go.then(|| {
                    (
                        "GO!",
                        MINT,
                        FontId::new(38. * scale, FontFamily::Name("Display".into())),
                    )
                })
            })
            .or_else(|| briefing.map(|text| (text, PAPER, FontId::proportional(16. * scale))));
        if let Some((text, tint, font)) = top_notice.filter(|_| !m.scoreboard) {
            let painter = p.ui.painter();
            let label = painter.layout_no_wrap(text.to_owned(), font, tint);
            let bounds = Rect::from_center_size(p.xy(w * 0.5, 34.), label.size());
            painter.rect_filled(bounds.expand2(vec2(10., 5.) * scale), 3., INK);
            painter.galley(bounds.min, label, tint);
        }
        let outside = (s.arena.map == peck_session::ArenaId::Coop && s.own.hp > 0 && !crossing)
            .then(|| peck_session::coop_return::guided_return_deck(&s.own))
            .flatten()
            .filter(|deck| {
                // Once the spring has fired, resume guidance to the rider's next destination.
                s.own.vel.y < 9. || deck.distance_squared(s.own.pos.with_y(0.)) > 14.
            });
        let mut markers = [None; 2];
        if !m.scoreboard {
            let bird_target = companion.filter(|bird| {
                (!bird.in_reach || !s.arena.map.can_mount(&s.own, bird.at))
                    && (outside.is_none()
                        || peck_session::coop_return::return_deck(bird.at).is_some())
            });
            if let Some(bird) = bird_target {
                markers[0] = Some(
                    outside
                        .and_then(|_| peck_session::coop_return::chase_waypoint(&s.own, bird.at))
                        .map_or((bird.at, 2.5, "YOUR OSTRICH"), |turn| {
                            (turn, 0.5, "AROUND THE SPRING")
                        }),
                );
            } else if let Some(deck) = outside.filter(|_| !companion.is_some_and(|b| b.in_reach)) {
                if let Some(turn) = peck_session::coop_return::approach_waypoint(s.own.pos, deck) {
                    markers[0] = Some((turn, 0.55, "AROUND THE BANK"));
                } else {
                    let cue = if peck_session::coop_return::ease_onto_deck(&s.own, m.aim, deck) {
                        "EASE OFF & TURN"
                    } else {
                        "SPRING TO ARENA"
                    };
                    markers[0] = Some((deck, 0.4, cue));
                }
            } else if outside.is_none()
                && s.arena.map == peck_session::ArenaId::Coop
                && s.own.hp > 0
                && !crossing
                && let Some(turn) = peck_session::coop_return::turn_in_point(&s.own)
            {
                // Warn while the rider can still hold the bank, not after the lip.
                markers[0] = Some((turn, 0.6, "TURN IN"));
                let to_turn = turn - s.own.pos;
                let left = m.aim.x * to_turn.z - m.aim.z * to_turn.x > 0.;
                let text = if left { "<  TURN IN" } else { "TURN IN  >" };
                let painter = p.ui.painter();
                let font = FontId::new(26. * scale, FontFamily::Name("Display".into()));
                let label = painter.layout_no_wrap(text.to_owned(), font, ORANGE);
                let bounds = Rect::from_center_size(p.xy(w * 0.5, h * 0.5 + 64.), label.size());
                painter.rect_filled(bounds.expand2(vec2(10., 4.) * scale), 3., INK);
                painter.galley(bounds.min, label, ORANGE);
            }
            if markers[0].is_none()
                && !crossing
                && let Some(guide) = recovery_guide.filter(|guide| guide.edge_pointer())
            {
                markers[1] = Some((guide.point, PICKUP_MARKER_HEIGHT, "SEED POUCH"));
            }
        }
        if let Some(pad) = m.training.objective.and_then(|o| o.marker)
            && !m.scoreboard
            && markers[1].is_none()
        {
            markers[1] = Some((pad, PICKUP_MARKER_HEIGHT, "WEAPON PAD"));
        }
        if s.practice && !m.target_practice {
            let elapsed = if s.trial.start == 0 {
                0
            } else {
                s.tick - s.trial.start
            };
            let (x, z, _) = GATES[s.trial.gate as usize];
            let gate = glam::Vec3::new(x, 0., z);
            let waypoint = practice_waypoint(s);
            let (at, guide) = waypoint.unwrap_or((gate, "GATE"));
            if !m.scoreboard && outside.is_none() {
                let target = crate::scene::course_surface(s.arena.map, at);
                markers[1] = Some((target, if waypoint.is_some() { 1.1 } else { 3.1 }, guide));
            }
            let b = if m.settings.best_lap > 0 {
                format!("   BEST {:.2}", m.settings.best_lap as f32 / 60.)
            } else {
                String::new()
            };
            panel(&p, 20., 87., 333., 57.);
            let s_keys = &m.settings;
            let help = match s.trial.gate {
                _ if outside.is_some() => "Step onto the marked spring to rejoin the track.".into(),
                0 if s_keys.controller_active => {
                    format!(
                        "{} to run. Tap {} before the ring.",
                        s_keys.key(0),
                        s_keys.key(4)
                    )
                }
                0 => format!(
                    "Run with {}. Tap {} before the ring.",
                    s_keys.key(0),
                    s_keys.key(4)
                ),
                1 if s_keys.controller_active => {
                    "Jump, then push both sticks left or both right.".into()
                }
                1 => format!(
                    "Jump, hold {} or {} and turn that way.",
                    s_keys.key(2),
                    s_keys.key(3)
                ),
                2 if waypoint.is_some() => "Follow the amber markers up the west ramp.".into(),
                2 => "Strafe into the striped bank as you descend.".into(),
                3 => "Strafe and turn as you jump toward the ring.".into(),
                4 if waypoint.is_some() => "Take the bridge ramp up to the ring.".into(),
                4 => format!("Press {} again in the air over the bridge.", s_keys.key(4)),
                5 => egg_gate_hint(s, s_keys),
                _ if s.own.crouched && s.own.slide == 0 => {
                    format!("Release {} and press it again at the gate.", s_keys.key(5))
                }
                _ => format!(
                    "Build speed. Press {} as you enter the gate.",
                    s_keys.key(5)
                ),
            };
            let near_gate = !below_flap_gate(s)
                && s.own.pos.with_y(0.).distance_squared(gate) < peck_session::GATE_RADIUS_SQUARED;
            let prior = s.trial.gate.checked_sub(1).map(usize::from);
            let split = prior.and_then(|i| s.trial.splits.map(|times| (i, times[i])));
            if near_gate && s.trial.start > 0 {
                let message = [
                    "Hop through while airborne",
                    "Turn toward your held strafe in the air",
                    "Keep strafe held against the steep face",
                    "Strafe and turn as you take off",
                    "Flap above the bridge",
                    "Blast off inside the gate",
                    "Slide through while moving",
                ][usize::from(s.trial.gate)];
                upper_panel = panel(&p, 20., 151., 333., 29.);
                p.text(31., 154., 16., message, ORANGE, true);
            } else if m.missed_gate {
                upper_panel = panel(&p, 20., 151., 333., 29.);
                p.text(
                    31.,
                    154.,
                    16.,
                    "Gate missed  ·  Circle back to the ring",
                    ORANGE,
                    true,
                );
            } else if let Some((i, at)) = split
                && elapsed.saturating_sub(at) < 150
            {
                let diff = m.settings.best_splits.map_or(String::new(), |best| {
                    format!("   {:+.2} s vs best", (at as f32 - best[i] as f32) / 60.)
                });
                upper_panel = panel(&p, 20., 151., 333., 29.);
                p.text(
                    31.,
                    154.,
                    16.,
                    &format!("Gate {} clear   {:.2} s{diff}", i + 1, at as f32 / 60.),
                    MINT,
                    true,
                );
            }
            p.text(31., 117., 14., &help, MINT, false);
            p.text(
                31.,
                92.,
                15.,
                &format!(
                    "{:.2} s{b}   ·   {} to retry",
                    elapsed as f32 / 60.,
                    m.settings.key(9)
                ),
                PAPER,
                false,
            );
        }
        let kit = s.own.kit;
        let armed = kit.handheld();
        panel(&p, 20., h - 88., 176., 68.);
        // The gauge names the speed band rivals read from your bird's eyes.
        let band = peck_session::SpeedBand::of(s.own.speed());
        let (movement, shade) = if s.own.belly_sliding() {
            ("SLIDING", MINT)
        } else if s.own.crouched && s.own.grounded {
            ("CROUCHED", MINT)
        } else if s.own.kit.foot_ticks > 0 || band == peck_session::SpeedBand::Walk {
            ("SPEED", MINT)
        } else {
            (band.name(), band_shade(band))
        };
        p.text(32., h - 82., 13., movement, shade, true);
        let power = if primary == Weapon::Peck {
            "PECK".into()
        } else if let Some(speed) = armed.projectile_speed() {
            let direction = peck_session::Input {
                yaw: s.own.yaw,
                pitch: s.own.pitch,
                ..Default::default()
            }
            .direction();
            let launch = (s.own.vel + direction * speed).length();
            format!("SHOT  {launch:.0} m/s")
        } else if armed == peck_session::Weapon::Zap {
            format!(
                "CHARGE  {:.1} s",
                f32::from(peck_session::Balance::at(s.version).charge_ticks(s.own.laser_power()))
                    / 60.
            )
        } else if kit.foot_ticks > 0 {
            "ON FOOT".into()
        } else {
            format!("LASER  {} DMG", s.own.laser_damage())
        };
        p.text(94., h - 82., 13., &power, ORANGE, true);
        p.text(
            31.,
            h - 69.,
            36.,
            &format!("{:.1}", s.own.speed()),
            PAPER,
            true,
        );
        p.text(112., h - 52., 13., "m/s", PAPER, false);
        if s.own.kit.foot_ticks == 0 {
            let rail = p.rect(31., h - 32., 127., 5.);
            p.ui.painter().rect_filled(rail, 1., Color32::from_gray(77));
            let speed = s.own.speed();
            use peck_session::SpeedBand;
            for (low, high, shade) in [
                (0., SpeedBand::TROT, PAPER),
                (
                    SpeedBand::TROT,
                    SpeedBand::GALLOP,
                    band_shade(SpeedBand::Trot),
                ),
                (
                    SpeedBand::GALLOP,
                    SpeedBand::REDLINE,
                    band_shade(SpeedBand::Gallop),
                ),
                (
                    SpeedBand::REDLINE,
                    peck_session::MAX_RIDE_SPEED,
                    band_shade(SpeedBand::Redline),
                ),
            ] {
                if speed > low {
                    let start = rail.left() + rail.width() * low / peck_session::MAX_RIDE_SPEED;
                    let end =
                        rail.left() + rail.width() * speed.min(high) / peck_session::MAX_RIDE_SPEED;
                    p.ui.painter().rect_filled(
                        Rect::from_min_max(pos2(start, rail.top()), pos2(end, rail.bottom())),
                        0.,
                        shade,
                    );
                }
            }
        }
        let weapon = if kit.selected > 0 {
            let ammo = kit.slots[(kit.selected - 1) as usize].ammo;
            format!(
                "{}   /   {ammo} {}",
                armed.name(),
                if ammo == 1 { "round" } else { "rounds" }
            )
        } else if kit.foot_ticks > 0 && s.twists.nobody_dies() {
            "UNARMED   /   RUN BACK".into()
        } else if kit.foot_ticks > 0 {
            "SLINGSHOT   /   15 DMG".into()
        } else if primary == Weapon::Peck {
            "PECK   /   CLOSE RANGE".into()
        } else {
            "LASER EYES".into()
        };
        let mut slots = Rect::NOTHING;
        let mut remount = Rect::NOTHING;
        if !s.practice && s.own.hp > 0 {
            slots = loadout_strip(&p, w - 20., h - 144., kit, primary, m.settings);
            if kit.foot_ticks > 0 && s.version >= 19 {
                let close = companion.is_some_and(|bird| bird.in_reach);
                let recovering = kit.recovering_on_foot();
                let title = companion.map_or_else(
                    || "Find your ostrich".to_owned(),
                    |bird| {
                        if bird.in_reach {
                            if recovering {
                                "Getting your footing".to_owned()
                            } else {
                                "Your ostrich  ·  Within reach".to_owned()
                            }
                        } else {
                            let delta = bird.at - s.own.pos;
                            let angle = delta.x.atan2(delta.z) - m.aim.x.atan2(m.aim.z);
                            if let Some(level) = bird.height_relation(delta)
                                && !bird.spooked
                            {
                                let horizontal = delta.with_y(0.).length();
                                let height = delta.y.abs();
                                return if horizontal < 1. {
                                    format!("Your ostrich  ·  {height:.0} m {level}")
                                } else {
                                    format!(
                                        "{horizontal:.0} m {}  ·  {height:.0} m {level}",
                                        compass_word(angle)
                                    )
                                };
                            }
                            let state = if bird.coming {
                                "Coming"
                            } else if bird.spooked {
                                "Spooked"
                            } else if bird.returning {
                                "Returning"
                            } else if delta.length_squared() < 6. * 6.
                                && s.arena.map.occluded(s.own.eye(), bird.at + glam::Vec3::Y)
                            {
                                "Behind cover"
                            } else {
                                "Your ostrich"
                            };
                            format!(
                                "{state}  ·  {:.0} m {}",
                                delta.length(),
                                compass_word(angle)
                            )
                        }
                    },
                );
                // From v45 under Nobody dies, a line for the whistle and dive.
                let mischief =
                    s.twists.nobody_dies() && s.version >= peck_session::MISCHIEF_VERSION;
                let lift = if mischief { 22. } else { 0. };
                remount = panel(&p, 20., h - 178. - lift, 265., 82. + lift);
                p.text(30., h - 174. - lift, 19., &title, PAPER, true);
                let prompt = remount_prompt(m.settings, close, recovering);
                p.text(
                    30.,
                    h - 149. - lift,
                    19.,
                    &prompt,
                    if close && !recovering { MINT } else { PAPER },
                    true,
                );
                let cap = peck_session::RUN_BACK_CAP_TICKS;
                let (status, tint) = if s.twists.nobody_dies() {
                    let left = cap.saturating_sub(kit.foot_ticks) / peck_session::HZ as u16;
                    if kit.foot_ticks >= cap {
                        ("Can't be hit  ·  Your bird is coming".to_owned(), MINT)
                    } else {
                        (
                            format!("Can't be hit  ·  Bird comes to you in {}", left + 1),
                            MINT,
                        )
                    }
                } else if recovering {
                    ("On foot  ·  Briefly protected".to_owned(), MINT)
                } else {
                    ("On foot  ·  One hit left".to_owned(), ORANGE)
                };
                p.text(30., h - 124. - lift, 15., &status, tint, false);
                if mischief {
                    let hint = format!(
                        "{}  ·  Whistle      {}  ·  Dive",
                        m.settings.key(9),
                        m.settings.key(5)
                    );
                    p.text(30., h - 124., 15., &hint, PAPER, false);
                }
            } else if kit.foot_ticks > 0 && s.own.hp > 0 {
                let nearest = s
                    .arena
                    .objects
                    .iter()
                    .filter(|o| o.kind == peck_session::ObjectKind::Bird)
                    .map(|o| peck_session::unpack(o.xyz))
                    .filter(|pos| !s.arena.map.occluded(s.own.eye(), *pos + glam::Vec3::Y))
                    .min_by(|a, b| {
                        a.distance_squared(s.own.pos)
                            .total_cmp(&b.distance_squared(s.own.pos))
                    });
                let close = nearest.is_some_and(|at| s.arena.map.can_mount(&s.own, at));
                let title = if close {
                    format!("Hold {} to mount", m.settings.key(6))
                } else if let Some(at) = nearest {
                    let delta = at - s.own.pos;
                    let angle = delta.x.atan2(delta.z) - f32::from(s.own.yaw) / 10430.378;
                    format!(
                        "Loose bird  ·  {:.0} m {}",
                        delta.length(),
                        compass_word(angle)
                    )
                } else {
                    "On foot".into()
                };
                remount = panel(&p, 20., h - 154., 248., 58.);
                p.text(30., h - 150., 19., &title, PAPER, true);
                if close && kit.mounting > 0 {
                    let track = p.rect(30., h - 119., 220., 5.);
                    p.ui.painter().rect_filled(track, 2., INK);
                    p.ui.painter().rect_filled(
                        Rect::from_min_size(
                            track.min,
                            vec2(
                                track.width() * f32::from(kit.mounting) / 30.,
                                track.height(),
                            ),
                        ),
                        2.,
                        MINT,
                    );
                } else {
                    let left = (480u16.saturating_sub(kit.foot_ticks)).div_ceil(60);
                    let line = if left > 0 {
                        format!("Replacement in {left} s")
                    } else {
                        "Replacement approaching".into()
                    };
                    p.text(30., h - 124., 15., &line, MINT, false);
                }
            }
            let painter = p.ui.painter();
            let anchor = p.xy(w * 0.5, h - 74.);
            let two_lines = match (nearby_pickup.as_ref(), m.pickup_label) {
                (Some(pickup), Some(result)) if pickup.pending_reclaim => Some((
                    result.to_owned(),
                    format!("{}  ·  {}", pickup.name, pickup.instruction),
                    PAPER,
                )),
                (Some(pickup), _) if pickup.actionable => {
                    let title = format!(
                        "{}  ·  {}",
                        pickup.name,
                        pickup_location(s.own.pos, pickup.at, m.viewpoint.yaw)
                    );
                    Some((title, pickup.instruction.clone(), MINT))
                }
                _ => None,
            };
            if let Some((title, detail, tint)) = two_lines {
                let name = painter.layout_no_wrap(
                    title,
                    FontId::new(18. * scale, FontFamily::Name("Display".into())),
                    tint,
                );
                let instruction =
                    painter.layout_no_wrap(detail, FontId::proportional(15. * scale), PAPER);
                let size = vec2(
                    name.size().x.max(instruction.size().x),
                    name.size().y + instruction.size().y,
                ) + vec2(18., 9.) * scale;
                let rect = Rect::from_center_size(anchor, size);
                painter.rect_filled(rect, 3., INK);
                let y = rect.top() + 4. * scale;
                let next_y = y + name.size().y;
                painter.galley(pos2(anchor.x - name.size().x * 0.5, y), name, tint);
                painter.galley(
                    pos2(anchor.x - instruction.size().x * 0.5, next_y),
                    instruction,
                    PAPER,
                );
            } else if let Some(text) = m.pickup_label.map(str::to_owned).or_else(|| {
                nearby_pickup.map(|pickup| format!("{}  ·  {}", pickup.name, pickup.instruction))
            }) {
                let galley = painter.layout_no_wrap(text, FontId::proportional(15. * scale), PAPER);
                let rect = Rect::from_center_size(anchor, galley.size());
                painter.rect_filled(rect.expand2(vec2(9., 4.) * scale), 3., INK);
                painter.galley(rect.min, galley, PAPER);
            }
        }
        let equipment = panel(&p, w - 254., h - 115., 234., 95.);
        let left = w - 241.;
        p.text(left, h - 111., 14., &weapon, PAPER, true);
        let thrown = s.twists.nobody_dies() && s.own.kit.foot_ticks > 0;
        let (label, level, color) = if thrown {
            // The meter fills toward the bird coming to you.
            let cap = peck_session::RUN_BACK_CAP_TICKS;
            (
                "BIRD RECALL".to_owned(),
                f32::from(s.own.kit.foot_ticks.min(cap)) / f32::from(cap),
                MINT,
            )
        } else {
            weapon_meter(primary, &s.own, readiness)
        };
        let meter = |x, y, width, height, fraction: f32, tint| {
            let r = p.rect(x, y, width, height);
            p.ui.painter().rect_filled(r, 1., Color32::from_gray(73));
            if fraction > 0. {
                p.ui.painter().rect_filled(
                    Rect::from_min_size(
                        r.min,
                        vec2(r.width() * fraction.clamp(0., 1.), r.height()),
                    ),
                    1.,
                    tint,
                );
            }
        };
        p.text(left, h - 88., 13., &label, color, false);
        meter(w - 130., h - 82., 95., 5., level, color);
        let health_in_danger = s.own.hp <= LOW_HEALTH;
        let vitality = if health_in_danger { ORANGE } else { MINT };
        p.text(
            left,
            h - 64.,
            24.,
            &if thrown {
                "THROWN".to_owned()
            } else if wording::knock_offs() {
                format!("{} GRIP", s.own.hp)
            } else {
                format!("{} HP", s.own.hp)
            },
            if health_in_danger { ORANGE } else { PAPER },
            true,
        );
        if low_health {
            p.text(w - 145., h - 70., 14., "LOW HEALTH", ORANGE, true);
        }
        meter(
            w - 145.,
            h - 51.,
            110.,
            9.,
            f32::from(s.own.hp) / 100.,
            vitality,
        );
        if let Some(shield) = s.spawn_shield() {
            // Spawn protection: a ring round the health readout and a bar
            // that drains over the two seconds.
            p.ui.painter().rect_stroke(
                p.rect(w - 248., h - 73., 222., 40.),
                4.,
                Stroke::new(2. * scale, MINT),
                egui::StrokeKind::Inside,
            );
            p.text(w - 145., h - 70., 14., "SHIELD", MINT, true);
            meter(w - 145., h - 40., 110., 3., shield, MINT);
        }
        for marker in markers.into_iter().flatten() {
            world_marker(
                &p,
                screen,
                &m,
                marker,
                upper_panel,
                &[slots, remount, equipment],
            );
        }
        let hit_centre = if s.confirmed_peck {
            project(s.own.beam)
                .filter(|p| screen.shrink(13. * scale).contains(*p))
                .unwrap_or(centre)
        } else {
            centre
        };
        if primary == Weapon::Peck {
            let tint = if readiness == WeaponReadiness::Ready {
                MINT
            } else {
                PAPER
            };
            if saddle {
                draw_peck_assist(p.ui.painter(), screen.center(), centre, scale, tint);
            }
            draw_reticle(
                p.ui.painter(),
                centre,
                scale,
                m.settings.accessibility.reticle,
                tint,
                true,
            );
        } else {
            let ink = readiness.tint();
            let style = m.settings.accessibility.reticle;
            draw_reticle(p.ui.painter(), centre, scale, style, ink, false);
            if readiness != WeaponReadiness::Ready {
                // Alongside the sight, away from the target label and the frag banner.
                let distance = if style == ReticleStyle::Bold {
                    23.
                } else {
                    17.
                };
                let center = centre + vec2((distance * scale).max(14.), 0.);
                let track =
                    Rect::from_center_size(center, vec2((3.6 * scale).max(2.), 20. * scale));
                let painter = p.ui.painter();
                painter.rect_filled(track.expand(scale.max(0.65)), 2., INK);
                painter.rect_filled(track, 1., Color32::from_gray(104));
                let fill = track.height() * readiness.progress();
                if fill > 0. {
                    painter.rect_filled(
                        Rect::from_min_max(
                            pos2(track.left(), track.bottom() - fill),
                            track.right_bottom(),
                        ),
                        1.,
                        ink,
                    );
                }
            }
        }
        let hits = hurt::ledger(p.ui.ctx(), &s.own, s.tick);
        hurt::draw(
            p.ui.painter(),
            &hits,
            s.tick,
            m.viewpoint.yaw,
            screen,
            screen.center(),
            scale,
            m.settings.accessibility.reduce_flashes,
        );
        if s.own.confirmed_hit > 0 && s.tick.saturating_sub(s.own.confirmed_hit) < 13 {
            let t = s.tick.saturating_sub(s.own.confirmed_hit) as f32 / 13.;
            for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
                let line = [
                    hit_centre + d * (6. + 3. * t) * scale,
                    hit_centre + d * (12. + 3. * t) * scale,
                ];
                p.ui.painter()
                    .line_segment(line, Stroke::new(3.8 * scale, INK.gamma_multiply(1. - t)));
                p.ui.painter()
                    .line_segment(line, Stroke::new(2. * scale, PAPER.gamma_multiply(1. - t)));
            }
        }
        let frag_tick = s.last_frag.tick;
        let frag = frag_tick >= s.last_unseat;
        let tick = frag_tick.max(s.last_unseat);
        let duration = if frag { 75 } else { 54 };
        if (!s.practice || m.target_practice)
            && tick > 0
            && let Some(age) = s.tick.checked_sub(tick)
            && age < duration
        {
            let ink = if frag {
                Color32::from_rgb(255, 211, 134)
            } else {
                MINT
            };
            if frag && age < 18 {
                let at = if s.own.confirmed_hit <= frag_tick {
                    hit_centre
                } else {
                    centre
                };
                for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
                    p.ui.painter()
                        .line_segment([at + d * 6., at + d * 12.], Stroke::new(2.2_f32, ink));
                }
            }
            let (label, medals) = if m.target_practice && frag {
                ("TARGET DOWN".into(), Vec::new())
            } else if frag {
                frag_banner_text(
                    m.kills,
                    &awards,
                    s.id,
                    frag_tick,
                    s.last_frag.points,
                    m.roster,
                )
            } else {
                ("UNSEATED".into(), Vec::new())
            };
            banner_box(
                &p,
                screen.center() + vec2(0., 35. * p.scale),
                label,
                ink,
                &medals,
                frag && !m.target_practice,
            );
        }
        if let Some(info) = m.debug {
            let height = if info.contains('\n') { 41. } else { 26. };
            panel(&p, w - 444., 18., 424., height);
            p.text(w - 435., 23., 12., &info, PAPER, false);
        }
        if m.scoreboard {
            cake_hud::standings(
                &p,
                w / 2. - 157.,
                95.,
                (((h - 199.) / 22.) as usize).max(2),
                m.scores,
                m.kills,
                s,
                "MATCH STANDINGS",
            );
        } else if let Some((label, opacity)) =
            camera_notice(m.settings.ride_camera, m.first_person, m.camera_notice_left)
        {
            let painter = p.ui.painter();
            let text = painter.layout_no_wrap(
                label.to_owned(),
                FontId::proportional(16. * scale),
                PAPER.gamma_multiply(opacity),
            );
            let bounds = Rect::from_center_size(p.xy(w * 0.5, h - 39.), text.size());
            painter.rect_filled(
                bounds.expand2(vec2(10., 4.) * scale),
                3.,
                INK.gamma_multiply(opacity),
            );
            painter.galley(bounds.min, text, PAPER.gamma_multiply(opacity));
        }
        return None;
    }
    let h = screen.height() / scale;
    let base = ((h - 640.) * 0.5).max(0.);
    if m.page == Page::Results {
        finale_banner(&p, screen, &m.finale);
        if m.finale.beat {
            return finale_beat(&mut p, screen, h, m.settings.controller_active);
        }
    }
    if m.training.offer && matches!(m.page, Page::Cup | Page::SkirmishSelect) {
        return training::offer(&mut p, screen);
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
                Page::Advanced => "GAME OPTIONS",
                Page::Accessibility => "ACCESSIBILITY",
                Page::Controls => "CONTROLS",
                Page::Pause if m.lan_role.is_some() => "LIVE LAN MATCH",
                Page::Pause => "PAUSED",
                Page::Settings => "SETTINGS",
                Page::Join => "LAN ROOMS",
                Page::Waiting => "LAN LOBBY",
                Page::Results if m.heat => "HEAT COMPLETE",
                Page::Results => "MATCH COMPLETE",
                _ => "",
            };
            p.text(40., base + 72., 56., heading, PAPER, true);
            match other {
                Page::Pause => {
                    let mut selected = None;
                    let practice = m.frame.is_some_and(|s| s.practice) && !m.target_practice;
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
                        p.text(40., base + 147., 18., &message, MINT, false);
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
                    for (j, (label, act)) in [
                        ("Resume", Choice::Resume),
                        ("Settings", Choice::Settings),
                        (
                            if m.training.active {
                                "Leave training"
                            } else if m.target_practice {
                                "Field guide"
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
                            } else if m.target_practice {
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
                    {
                        let y = base + 185. + j as f32 * 52.;
                        let chosen = if act == Choice::Resume {
                            p.primary_button(40., y, bw, label)
                        } else if j == 2 && live {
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
                        base + 338.,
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
                    let mut controls_top = base + 386.;
                    if m.training.objective.is_some_and(|o| o.can_skip) {
                        if p.button(40., base + 386., bw, "Skip this step", false) {
                            selected = Some(Choice::SkipTrainingStep);
                        }
                        controls_top += 52.;
                    }
                    if practice || m.target_practice {
                        let (label, action) = if practice {
                            ("Retry course", Choice::RetryCourse)
                        } else {
                            ("Restart range", Choice::Rematch)
                        };
                        if p.button(40., base + 386., bw, label, false) {
                            selected = Some(action);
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
                    p.text(40., controls_top, 19., "RIDER CONTROLS", MINT, true);
                    let keys = if m.settings.controller_active {
                        let key = |action| m.settings.key(action);
                        let (steer, aim) = m.settings.controller_sticks.names();
                        [
                            format!("{steer}  •  Steer     {aim}  •  Aim"),
                            format!(
                                "{}  •  Fire / charge     {}  •  Cycle weapon",
                                key(crate::controls::PRIMARY_FIRE),
                                key(8),
                            ),
                            format!("{}  •  Hop / flap     {}  •  Slide", key(4), key(5)),
                            if practice {
                                format!("{}  •  Training blast     {}  •  Retry", key(11), key(9))
                            } else {
                                format!("{}  •  Standings", key(15))
                            },
                            format!("{} / {} / {}  •  Equip weapon", key(12), key(13), key(14)),
                            "F3  •  Diagnostics".into(),
                        ]
                    } else {
                        [
                            format!(
                                "{} {} {} {}  •  Move and strafe",
                                m.settings.key(0),
                                m.settings.key(2),
                                m.settings.key(1),
                                m.settings.key(3)
                            ),
                            format!(
                                "Mouse  •  Aim       {}  •  Fire / charge",
                                m.settings.key(crate::controls::PRIMARY_FIRE)
                            ),
                            format!(
                                "{}  •  Hop / flap       {}  •  Slide",
                                m.settings.key(4),
                                m.settings.key(5)
                            ),
                            if practice {
                                format!(
                                    "{}  •  Training blast       {}  •  Retry course",
                                    m.settings.key(11),
                                    m.settings.key(9)
                                )
                            } else {
                                format!(
                                    "{}  •  Cycle weapon       {}  •  Standings",
                                    m.settings.key(8),
                                    m.settings.key(15)
                                )
                            },
                            format!(
                                "{} / {} / {}  •  Equip weapon",
                                m.settings.key(12),
                                m.settings.key(13),
                                m.settings.key(14)
                            ),
                            "F3  •  Diagnostics".into(),
                        ]
                    };
                    for (k, line) in keys.iter().enumerate() {
                        p.text(
                            40.,
                            controls_top + 29. + k as f32 * 22.,
                            16.,
                            line,
                            PAPER,
                            false,
                        );
                    }
                    if !practice && !m.target_practice {
                        combat_basics(&p, screen, m.settings);
                    }
                    if let Some((address, invite)) = m.invite {
                        room_invite(&mut p, base + 551., bw, address, invite);
                    }
                    if p.fullscreen_button(screen, m.settings) {
                        selected = Some(Choice::Fullscreen);
                    }
                    if selected.is_some() {
                        return selected;
                    }
                }
                Page::Advanced => {
                    if advanced_options(
                        &mut p,
                        base,
                        m.settings,
                        m.recommended_graphics,
                        m.textures_loading,
                        m.audio_available,
                    ) {
                        return Some(Choice::ReconnectAudio);
                    }
                    if p.button(40., base + 606., bw, "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                }
                Page::Controls => {
                    use crate::controls::{BindingEdit, KEYS};
                    let origin = p.origin;
                    p.ui.scope(|ui| {
                        if m.binding.is_some() {
                            ui.disable();
                        }
                        controller_reference(
                            &mut Panel { ui, origin, scale },
                            screen,
                            base,
                            m.pad_connected,
                            m.settings,
                        );
                    });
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
                    p.text(40., base + 143., 16., hint, tint, false);
                    p.announce(
                        p.rect(40., base + 143., 346., 22.),
                        egui::Id::new("binding instructions"),
                        hint,
                    );
                    for (i, (action, _)) in KEYS.iter().enumerate() {
                        let y = base + 172. + i as f32 * 23.;
                        let rect = p.rect(40., y, 346., 23.);
                        let response = p.ui.interact(
                            rect,
                            egui::Id::new(("binding", i)),
                            if conflict || listening {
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
                            let label = format!("{action}, {}", m.settings.bindings.label(i));
                            accessible_button(&response, &label);
                        }
                        let focus = selected
                            || (m.binding.is_none()
                                && (response.has_focus() || response.hovered()));
                        if focus {
                            p.ui.painter().rect_filled(rect, 2., MINT);
                        } else if i % 2 == 0 {
                            p.ui.painter()
                                .rect_filled(rect, 0., Color32::from_rgb(42, 54, 58));
                        }
                        p.text(
                            47.,
                            y + 1.,
                            16.,
                            action,
                            if focus { INK } else { PAPER },
                            false,
                        );
                        p.text(
                            236.,
                            y,
                            18.,
                            if selected {
                                "Listening…"
                            } else {
                                m.settings.bindings.label(i)
                            },
                            if focus { INK } else { MINT },
                            true,
                        );
                        if m.binding.is_none() && response.clicked() {
                            return Some(Choice::Bind(i));
                        }
                        if m.binding.is_none()
                            && response.has_focus()
                            && p.ui.input_mut(|input| {
                                input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                            })
                        {
                            return Some(Choice::ClearBinding(i));
                        }
                    }
                    if let Some(BindingEdit::Listening(action)) = m.binding {
                        let cancel = p.button_response(40., base + 575., 151., "Cancel", true);
                        let clear =
                            p.button_response(199., base + 575., 187., "Clear binding", false);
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
                            p.text(x + 26., row, 19., KEYS[receiver].0, PAPER, false);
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
                    if p.button(40., base + 575., 151., "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                    if p.button(199., base + 575., 187., "Keyboard defaults", false) {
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
                    let sliders = [
                        ("Field of view", &mut m.settings.fov, 55., 105.),
                        ("Mouse sensitivity", &mut m.settings.sensitivity, 0.2, 3.),
                        ("Master volume", &mut m.settings.master_volume, 0., 1.),
                    ];
                    for (k, (name, value, min, max)) in sliders.into_iter().enumerate() {
                        let y = base + 175. + k as f32 * 66.;
                        p.text(40., y, 15., name, MINT, false);
                        let slider = p.ui.put(
                            p.rect(40., y + 21., 305., 25.),
                            egui::Slider::new(value, min..=max),
                        );
                        accessible_name(slider, name);
                    }
                    p.text(40., base + 373., 15., "Skirmish bots", MINT, false);
                    let bots = p.ui.put(
                        p.rect(40., base + 394., 305., 25.),
                        egui::Slider::new(&mut m.settings.bots, 1..=15),
                    );
                    accessible_name(bots, "Skirmish bots");
                    if p.button(40., base + 426., bw, "Graphics and audio", false) {
                        return Some(Choice::Advanced);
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
                    if m.frame.is_none() && p.button(40., base + 525., bw, "Watch opening", false) {
                        return Some(Choice::Opening);
                    }
                }
                Page::Join => {
                    if m.rooms.is_empty() {
                        p.text(
                            40.,
                            base + 162.,
                            17.,
                            if m.searching {
                                "Searching for local rooms…"
                            } else {
                                "Room discovery unavailable"
                            },
                            MINT,
                            false,
                        );
                    } else {
                        let rect = p.rect(40., base + 151., 357., 133.);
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
                                    let control = egui::Button::new(
                                        egui::RichText::new(label).size(17. * scale),
                                    )
                                    .min_size(vec2(342., 34.) * scale);
                                    if u.add_enabled(!full, control).clicked() {
                                        chosen = Some(Choice::Room(room.addr));
                                    }
                                }
                            },
                        );
                        if chosen.is_some() {
                            return chosen;
                        }
                    }
                    p.text(40., base + 304., 19., "ROOM INVITE", PAPER, true);
                    p.text(
                        40.,
                        base + 341.,
                        15.,
                        "Ask the host to copy an invite from their room.",
                        PAPER,
                        false,
                    );
                    let invite = p.ui.put(
                        p.rect(40., base + 373., 330., 34.),
                        egui::TextEdit::singleline(m.address)
                            .hint_text("Paste address and access token"),
                    );
                    accessible_name(invite, "Room invite");
                    if p.button(40., base + 431., bw, "Join with invite", true) {
                        return Some(Choice::Address);
                    }
                    if p.button(40., base + 549., bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                }
                Page::Waiting => {
                    let hosting = m.lan_role == Some(LanRole::Host);
                    if let Some(lobby) = m.lobby {
                        room_roster(&p, screen, base, &lobby.riders, m.lobby_rider);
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
                        p.text(40., base + 151., 27., lobby.arena.title(), MINT, true);
                        p.text(
                            40.,
                            base + 195.,
                            37.,
                            &format!("{} / {} riders", lobby.riders.len(), lobby.seats),
                            PAPER,
                            true,
                        );
                        p.text(40., base + 240., 17., &lobby_rules(lobby), MINT, false);
                        if let Some(seconds) = lobby.countdown {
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
                    if let Some((address, invite)) = m.invite {
                        room_invite(&mut p, base + 376., bw, address, invite);
                    }
                    let back = if hosting {
                        "Close room"
                    } else if m.lobby.is_some() {
                        "Leave lobby"
                    } else {
                        "Cancel"
                    };
                    if p.button(40., base + 497., bw, back, false) {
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
                    p.text(40., base + 212., 39., &time, PAPER, true);
                    let unit = if m.range_shots == 1 {
                        "attack"
                    } else {
                        "attacks"
                    };
                    let attacks = format!("{} {unit}", m.range_shots);
                    p.text(41., base + 261., 17., &attacks, PAPER, false);
                    let (comparison, color) = match m.previous_range_best {
                        0 => ("First personal best".into(), MINT),
                        previous if s.tick < previous => (
                            format!("Personal best · {:.2} s faster", seconds(previous - s.tick)),
                            MINT,
                        ),
                        previous if s.tick == previous => ("Personal best matched".into(), MINT),
                        previous => (format!("Personal best {:.2} s", seconds(previous)), PAPER),
                    };
                    p.text(41., base + 286., 17., &comparison, color, true);
                    p.announce(
                        p.rect(40., base + 170., bw, 139.),
                        egui::Id::new("range result"),
                        &format!("All targets cleared in {time}. {attacks}. {comparison}."),
                    );
                    if p.primary_button(40., base + 322., bw, "Try again") {
                        return Some(Choice::TargetPractice);
                    }
                    if p.button(40., base + 377., bw, "Field guide", false) {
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
                        let bottom = standings_board(
                            &p,
                            left,
                            base + 128.,
                            8,
                            m.scores,
                            m.kills,
                            s.id,
                            "HEAT STANDINGS",
                        );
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
                    let shift = if medals.is_empty() { 0. } else { 44. };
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
                            team_glyph(p.ui.painter(), p.xy(54., base + 194.), 26. * scale, team);
                            p.text(
                                76.,
                                base + 172.,
                                35.,
                                &result.headline,
                                team_ink(team),
                                true,
                            );
                        } else {
                            p.text(40., base + 172., 35., &result.headline, MINT, true);
                        }
                        p.text(40., base + 222., 19., &result.placement, PAPER, false);
                        if let Some(detail) = &result.detail {
                            p.text(40., base + 252., 18., detail, PAPER, false);
                        }
                        // Furthest run: your longest run and flight, and
                        // time in the saddle.
                        let run_line = s.furthest.as_ref().map(run_hud::result_line);
                        let below_detail = if result.detail.is_some() {
                            base + 280.
                        } else {
                            base + 254.
                        };
                        if let Some(line) = &run_line {
                            p.text(40., below_detail - 2., 15., line, MINT, false);
                        }
                        if !medals.is_empty() {
                            let y = below_detail + if run_line.is_some() { 24. } else { 0. };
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
                            p.rect(40., base + 138., bw, 136.),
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
                        let bottom = cake_hud::standings(
                            &p,
                            left,
                            base + 128.,
                            (((h - base - 269. - award_room) / 22.) as usize).max(2),
                            m.scores,
                            m.kills,
                            s,
                            "FINAL STANDINGS",
                        );
                        let bottom = match_line(&p, left, bottom + 6., m.scores, m.kills, s.id);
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
                    let (again, action) = match m.lan_role {
                        Some(LanRole::Guest) => ("Find another room", Choice::Browse),
                        Some(LanRole::Host) => ("Back to the room", Choice::Rematch),
                        None => ("Rematch", Choice::Rematch),
                    };
                    if m.lan_role == Some(LanRole::Guest) {
                        let note = if m.status.is_empty() {
                            "Stay here: the host can bring everyone back to the room."
                        } else {
                            m.status
                        };
                        p.text(40., base + 312. + shift, 15., note, MINT, false);
                    }
                    if p.primary_button(40., base + 338. + shift, bw, again) {
                        return Some(action);
                    }
                    if m.replay_available
                        && p.button(40., base + 454. + shift, bw, "Watch match replay", false)
                    {
                        return Some(Choice::Replay);
                    }
                    if p.button(40., base + 397. + shift, bw, "Main menu", false) {
                        return Some(Choice::Home);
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
            (p.rect(40., base + 482., 385., 64.), 16., ORANGE)
        } else {
            (p.rect(38., h - 65., width - 70., 58.), 13., MINT)
        };
        let painter = p.ui.painter().with_clip_rect(r);
        let message = painter.layout(
            m.status.to_owned(),
            FontId::proportional(size * scale),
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
        FontId::new(46. * p.scale, FontFamily::Name("Display".into())),
        PAPER.gamma_multiply(alpha),
    );
    let small = painter.layout_no_wrap(
        subtitle.clone(),
        FontId::proportional(18. * p.scale),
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

fn room_roster(
    p: &Panel<'_>,
    screen: Rect,
    base: f32,
    riders: &[peck_session::LobbyRider],
    local: Option<u64>,
) {
    let left = screen.width() / p.scale - 304.;
    let shown = riders.len().min(16);
    let extra = usize::from(riders.len() > shown);
    let height = 50. + (shown + extra) as f32 * 23.;
    p.ui.painter()
        .rect_filled(p.rect(left, base + 146., 280., height), 3., INK);
    p.text(left + 15., base + 155., 21., "ROOM ROSTER", MINT, true);
    for (row, entry) in riders.iter().take(shown).enumerate() {
        let id = entry.id;
        let y = base + 188. + row as f32 * 23.;
        let you = Some(id) == local;
        let character = usize::from(entry.character).min(crate::garage::COUNCIL.len() - 1);
        let shared = riders
            .iter()
            .any(|other| other.id != id && other.character == entry.character);
        let rider = character_label(id, character, shared).into_owned();
        p.accessible_label(
            p.rect(left + 15., y, 249., 23.),
            egui::Id::new(("lobby rider", id)),
            &format!("{rider}{}", if you { ", you" } else { "" }),
        );
        p.text(
            left + 15.,
            y,
            16.,
            &rider,
            if you { MINT } else { PAPER },
            false,
        );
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
}

fn room_invite(p: &mut Panel<'_>, y: f32, width: f32, address: &str, invite: &str) {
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
    if p.button(40., y, width, label, false) {
        ctx.copy_text(invite.to_owned());
        ctx.data_mut(|d| d.insert_temp(id, now));
    }
    p.text(40., y + 47., 14., address, MINT, false);
}

/// Keep the race programme controls in screen space and crop the match still independently.
fn race_program(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    let stock = Color32::from_rgb(239, 223, 184);
    let carbon = Color32::from_rgb(35, 44, 40);
    let red = Color32::from_rgb(164, 56, 34);
    let green = Color32::from_rgb(49, 95, 86);
    let rule = Color32::from_rgb(160, 151, 122);
    let left = p.xy(390., 0.).x;
    if m.world_visible {
        // The arena shows through to the right of the card.
        p.ui.painter().rect_filled(
            Rect::from_min_max(screen.min, pos2(left, screen.bottom())),
            0.,
            stock,
        );
    } else {
        p.ui.painter().rect_filled(screen, 0., stock);
    }
    let art = Rect::from_min_max(pos2(left, screen.top()), screen.max);
    let aspect = art.width() / art.height();
    let source_aspect = m.menu_art.aspect_ratio();
    let half = vec2(
        (aspect / source_aspect).min(1.),
        (source_aspect / aspect).min(1.),
    ) * 0.5;
    // Keep the racing line and riders' feet in the wider crops.
    let center = pos2(0.5, 0.50 + (1. - 2. * half.y) * 0.15);
    if !m.world_visible {
        p.ui.painter().image(
            m.menu_art.id(),
            art,
            Rect::from_min_max(center - half, center + half),
            Color32::WHITE,
        );
    }
    let top = base + 30.;
    p.ui.painter().image(
        m.crest,
        p.rect(37., top, 65., 44.),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    p.text(112., top + 8., 17., "THE COOP", carbon, true);
    p.text(112., top + 27., 12., "SALT FLATS CIRCUIT", green, false);
    let line = |p: &Panel<'_>, y: f32, color: Color32, w: f32| {
        p.ui.painter().line_segment(
            [p.xy(40., y), p.xy(349., y)],
            Stroke::new(w * p.scale, color),
        )
    };
    line(p, top + 53., carbon, 2.);
    p.text(35., base + 79., 75., "PECKING", carbon, true);
    p.text(35., base + 136., 80., "ORDER", red, true);
    let cup_id = m.settings.heat_cup();
    let cup_def = crate::cup::def(cup_id);
    let cup = m.settings.cup_at(cup_id);
    let stage = cup.stage();
    let label = match stage {
        0 => format!("Enter the {}", cup_def.name),
        3 => "Your Cup results".to_owned(),
        _ => format!("Continue the {}", cup_def.name),
    };
    let new_rewards = m.settings.rewards_unseen() != 0;
    let mut selected = p
        .primary_button(40., base + 230., 309., &label)
        .then_some(Choice::CupCard);
    p.text(
        41.,
        base + 278.,
        14.,
        &match stage {
            0 => format!("SOLO  /  THREE {}-SECOND HEATS", cup_def.heat_secs),
            3 => format!(
                "{}  /  {} CUP FRAGS",
                cup.medal(cup_def).to_uppercase(),
                cup.total()
            ),
            _ => format!(
                "NEXT  /  HEAT {}  /  {}",
                stage + 1,
                cup.next_map(cup_def).title()
            ),
        },
        green,
        true,
    );
    if new_rewards {
        p.text(262., base + 278., 14., "NEW REWARD", red, true);
    }
    let entries = [
        ("Arena skirmish", Choice::SelectSkirmish),
        ("Movement course", Choice::Practice),
        ("Rider garage", Choice::Garage),
        ("Host LAN match", Choice::SelectHost),
        ("Join LAN match", Choice::Browse),
        ("Settings", Choice::Settings),
        ("Quit", Choice::Quit),
    ];
    let row_step = if m.status.is_empty() { 48. } else { 42. };
    for (i, (label, choice)) in entries.into_iter().enumerate() {
        let y = base + 305. + i as f32 * row_step;
        let row = |x: f32, w: f32, title: &str, primary: bool| {
            let rect = p.rect(x, y, w, 40.);
            let action =
                p.ui.interact(rect, egui::Id::new(title), egui::Sense::click());
            accessible_button(&action, title);
            let active = primary || action.hovered() || action.has_focus();
            if active {
                p.ui.painter()
                    .rect_filled(rect, 0., if primary { red } else { green });
            } else {
                p.ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(p.scale, rule),
                );
            }
            p.text(
                x + 8.,
                y + if w < 140. && title.len() > 11 { 5. } else { 3. },
                if w < 140. && title.len() > 11 {
                    19.
                } else {
                    24.
                },
                title,
                if active { stock } else { carbon },
                true,
            );
            if choice != Choice::Practice && !(choice == Choice::SelectSkirmish && w < 200.) {
                let right = p.xy(x + w - 18., y + 21.);
                let pen = Stroke::new(p.scale * 1.7, if active { stock } else { green });
                for (a, b) in [
                    (vec2(-10., 0.), vec2(2., 0.)),
                    (vec2(-3., -5.), vec2(2., 0.)),
                    (vec2(-3., 5.), vec2(2., 0.)),
                ] {
                    p.ui.painter()
                        .line_segment([right + a * p.scale, right + b * p.scale], pen);
                }
            }
            action.clicked()
        };
        // Make the left item first so Tab and the D-pad read each row left to right.
        let (width, beside) = match choice {
            Choice::Quit => (101., Some((156., 193., "Replays", Choice::ReplayLibrary))),
            Choice::Practice => (171., Some((220., 129., "Field guide", Choice::FieldGuide))),
            Choice::SelectSkirmish => (
                171.,
                Some((220., 129., "Basic training", Choice::BasicTraining)),
            ),
            _ => (309., None),
        };
        if row(40., width, label, false) {
            selected = Some(choice);
        }
        if let Some((x, w, title, action)) = beside
            && row(x, w, title, false)
        {
            selected = Some(action);
        }
    }
    progress::challenges_panel(p, screen, m.settings, m.now);
    if p.fullscreen_button(screen, m.settings) {
        selected = Some(Choice::Fullscreen);
    }
    if !m.status.is_empty() {
        let bounds = p.rect(40., base + 607., 309., 55.);
        let painter = p.ui.painter().with_clip_rect(bounds);
        let message = painter.layout(
            m.status.to_owned(),
            FontId::proportional(14. * p.scale),
            red,
            bounds.width(),
        );
        painter.galley(bounds.min, message, red);
        p.announce(bounds, egui::Id::new("programme status"), m.status);
    }
    selected
}

fn advanced_options(
    p: &mut Panel<'_>,
    base: f32,
    settings: &mut Settings,
    recommended: GraphicsPreset,
    loading: bool,
    audio_available: bool,
) -> bool {
    #[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
    enum Tab {
        #[default]
        Graphics,
        Audio,
        Gameplay,
    }
    let id = egui::Id::new("game options tab");
    let mut tab =
        p.ui.data(|data| data.get_temp::<Tab>(id).unwrap_or_default());
    let mut reconnect = false;
    let rect = p.rect(40., base + 146., 354., 436.);
    let scale = p.scale;
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.spacing_mut().item_spacing = vec2(9., 9.) * scale;
    body.style_mut().override_font_id = Some(FontId::proportional(16. * scale));
    body.horizontal(|u| {
        for (value, title) in [
            (Tab::Graphics, "Graphics"),
            (Tab::Audio, "Audio"),
            (Tab::Gameplay, "Gameplay"),
        ] {
            u.selectable_value(&mut tab, value, title);
        }
    });
    body.separator();

    egui::ScrollArea::vertical()
        .id_salt(tab)
        .max_height(rect.height() - 38. * scale)
        .show(&mut body, |u| match tab {
            Tab::Graphics => {
                u.label("Graphics quality");
                u.horizontal(|u| {
                    for preset in GraphicsPreset::ALL {
                        let control = u.selectable_label(preset.matches(settings), preset.label());
                        if control.clicked() {
                            preset.apply(settings);
                        }
                        accessible_radio(
                            control,
                            &format!("{} graphics preset", preset.label()),
                            preset.matches(settings),
                        );
                    }
                });
                if u.button(format!("Use recommended  ·  {}", recommended.label()))
                    .clicked()
                {
                    recommended.apply(settings);
                }
                let previous_output = settings.output;
                let medium_scale = !settings.dynamic && GraphicsPreset::Medium.matches(settings);
                u.horizontal(|u| {
                    u.label("Window size");
                    for (value, label) in [(0, "Default"), (1, "720p"), (2, "1080p")] {
                        let control = u.selectable_value(&mut settings.output, value, label);
                        accessible_radio(
                            control,
                            &format!("Window size, {label}"),
                            settings.output == value,
                        );
                    }
                });
                if previous_output != settings.output && medium_scale {
                    settings.scale = GraphicsPreset::Medium.detail_and_scale(settings.output).1;
                }
                u.add(egui::Slider::new(&mut settings.cap, 30..=240).text("Frame limit"));
                u.add(
                    egui::Slider::new(&mut settings.brightness, 0.7..=1.5)
                        .text("Arena brightness")
                        .fixed_decimals(2),
                );
                u.checkbox(&mut settings.dynamic, "Dynamic resolution");
                if settings.dynamic {
                    u.add(egui::Slider::new(&mut settings.minimum, 0.4..=1.).text("Minimum scale"));
                    u.add(egui::Slider::new(&mut settings.target, 30..=144).text("Target FPS"));
                } else {
                    u.add(egui::Slider::new(&mut settings.scale, 0.4..=1.).text("3D render scale"));
                }
                u.separator();
                for (value, label, name) in [
                    (&mut settings.texture, "Texture detail", "Texture detail"),
                    (
                        &mut settings.shadows,
                        "Shadows / lights",
                        "Shadows and lights",
                    ),
                    (
                        &mut settings.detail,
                        "Models / scenery",
                        "Models and scenery",
                    ),
                    (
                        &mut settings.effects,
                        "Feathers / sparks",
                        "Feathers and sparks",
                    ),
                ] {
                    u.horizontal(|u| {
                        u.label(label);
                        for (index, (short, quality)) in
                            [("Low", "Low"), ("Med", "Medium"), ("High", "High")]
                                .into_iter()
                                .enumerate()
                        {
                            let control = u.selectable_value(value, index as u8, short);
                            accessible_radio(
                                control,
                                &format!("{name}, {quality}"),
                                *value == index as u8,
                            );
                        }
                    });
                }
                u.checkbox(&mut settings.antialias, "Smooth 3D edges");
                u.checkbox(&mut settings.outlines, "Ink outlines");
            }
            Tab::Audio => {
                if !audio_available {
                    u.label("No audio output available.");
                }
                reconnect = u.button("Reconnect audio output").clicked();
                u.separator();
                for (value, label) in [
                    (&mut settings.master_volume, "Master volume"),
                    (&mut settings.volume, "Sound effects"),
                    (&mut settings.music, "Music"),
                    (&mut settings.ambience, "Wind / crowd"),
                    (&mut settings.voice, "Race calls"),
                ] {
                    u.add(egui::Slider::new(value, 0.0..=1.).text(label));
                }
                if u.button("Restore default mix").clicked() {
                    let defaults = Settings::default();
                    settings.master_volume = defaults.master_volume;
                    settings.volume = defaults.volume;
                    settings.music = defaults.music;
                    settings.ambience = defaults.ambience;
                    settings.voice = defaults.voice;
                }
            }
            Tab::Gameplay => {
                u.add(egui::Slider::new(&mut settings.shake, 0.0..=1.).text("Camera shake"));
                u.checkbox(&mut settings.invert_y, "Invert vertical aim");
                u.checkbox(&mut settings.speed_fov, "Widen field of view at speed");
                u.checkbox(
                    &mut settings.show_practice_pace,
                    "Show personal best pace marker",
                );
                u.separator();
                u.label("Skirmish bot difficulty");
                u.horizontal(|u| {
                    for (value, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
                        let control =
                            u.selectable_value(&mut settings.difficulty, value as u8, label);
                        accessible_radio(
                            control,
                            &format!("Skirmish bot difficulty, {label}"),
                            settings.difficulty == value as u8,
                        );
                    }
                });
                u.separator();
                u.label("Controller sticks");
                u.checkbox(
                    &mut settings.controller_sticks.swapped,
                    "Swap steering and aim sticks",
                );
                for (value, label) in [
                    (
                        &mut settings.controller_sticks.steering_deadzone,
                        "Steering deadzone",
                    ),
                    (&mut settings.controller_sticks.aim_deadzone, "Aim deadzone"),
                ] {
                    u.add(
                        egui::Slider::new(value, 0.0..=0.5)
                            .text(label)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.))
                            .custom_parser(|s| {
                                s.trim()
                                    .trim_end_matches('%')
                                    .parse::<f64>()
                                    .ok()
                                    .map(|v| v / 100.)
                            }),
                    )
                    .on_hover_text("Raise the deadzone if the stick drifts when released.");
                }
                if u.button("Restore default stick settings").clicked() {
                    settings.controller_sticks = Default::default();
                }
            }
        });
    p.ui.data_mut(|data| data.insert_temp(id, tab));
    if loading && tab == Tab::Graphics {
        p.ui.put(
            p.rect(355., base + 609., 25., 25.),
            egui::Spinner::new().color(MINT),
        )
        .on_hover_text("Loading arena textures");
    }
    reconnect
}

fn accessibility_menu(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    options: &mut Accessibility,
) -> Option<Choice> {
    p.text(40., base + 151., 24., "Aiming reticle", MINT, true);
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(40., base + 191., 325., 42.)),
        |ui| {
            ui.horizontal(|ui| {
                for (value, title) in [
                    (ReticleStyle::Standard, "Standard"),
                    (ReticleStyle::Bold, "Bold"),
                    (ReticleStyle::Dot, "Dot"),
                ] {
                    let style = ui.selectable_value(&mut options.reticle, value, title);
                    accessible_name(style, &format!("{title} aiming reticle"));
                }
            });
        },
    );
    p.text(40., base + 266., 24., "Comfort", MINT, true);
    for (index, (enabled, title, detail)) in [
        (
            &mut options.reduce_motion,
            "Reduce camera motion",
            "Disables camera shake, speed zoom and first-person weapon bob.",
        ),
        (
            &mut options.reduce_flashes,
            "Reduce combat flashes",
            "Dims blast and charge glows and turns off weapon lighting and bloom.",
        ),
        (
            &mut options.directional_captions,
            "Directional combat captions",
            "Shows the direction of nearby shots and egg blasts.",
        ),
        (
            &mut options.large_hud,
            "Larger match HUD",
            "Enlarges the speed, health, equipment and race information while riding.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let y = base + 302. + index as f32 * 73.;
        let toggle = p.ui.put(
            p.rect(40., y, 330., 26.),
            egui::Checkbox::new(enabled, egui::RichText::new(title).size(17. * p.scale)),
        );
        toggle
            .ctx
            .accesskit_node_builder(toggle.id, |node| node.set_description(detail));
        let painter = p.ui.painter();
        let paragraph = painter.layout(
            detail.into(),
            FontId::proportional(17. * p.scale),
            PAPER,
            327. * p.scale,
        );
        painter.galley(p.xy(41., y + 27.), paragraph, PAPER);
    }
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
            FontId::proportional(16. * p.scale),
            PAPER,
        );
    }
    p.button(40., base + 606., 297., "Back to settings", true)
        .then_some(Choice::Settings)
}

fn controller_reference(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    connected: bool,
    settings: &mut Settings,
) {
    let right = screen.width() / p.scale - 23.;
    let width = (right - 509.).min(377.);
    let x = right - width;
    let y = base + 148.;
    p.ui.painter()
        .rect_filled(p.rect(x, y, width, 452.), 3., INK);
    p.text(x + 17., y + 11., 24., "GAMEPAD", MINT, true);
    p.text(
        x + 17.,
        y + 46.,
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
    p.text(
        x + 17.,
        y + 71.,
        15.,
        &format!("{steer} steers · {aim} aims"),
        PAPER,
        false,
    );
    p.text(
        x + 17.,
        y + 96.,
        15.,
        "Menu pauses · Right stick click changes camera",
        PAPER,
        false,
    );
    p.text(
        x + 17.,
        y + 125.,
        16.,
        "Riding buttons · Reusing a button swaps its actions",
        MINT,
        true,
    );
    let bounds = p.rect(x + 16., y + 153., width - 32., 198.);
    let scale = p.scale;
    let bindings = &mut settings.controller_bindings;
    p.ui.scope_builder(egui::UiBuilder::new().max_rect(bounds), |ui| {
        egui::ScrollArea::vertical()
            .id_salt("controller bindings")
            .max_height(bounds.height())
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .show(ui, |ui| {
                egui::Grid::new("Riding buttons")
                    .num_columns(2)
                    .striped(true)
                    .min_col_width(117. * scale)
                    .spacing(vec2(13., 6.) * scale)
                    .show(ui, |ui| {
                        for action in crate::gamepad::ACTIONS {
                            let current =
                                bindings.button(action).expect("listed controller action");
                            let mut selected = current;
                            let name = |button| {
                                egui::RichText::new(crate::gamepad::button_name(button))
                                    .size(15. * scale)
                            };
                            let action_name = ui.label(
                                egui::RichText::new(crate::controls::KEYS[action].0)
                                    .size(15. * scale),
                            );
                            egui::ComboBox::from_id_salt(("gamepad action", action))
                                .width(106. * scale)
                                .selected_text(name(current))
                                .show_ui(ui, |ui| {
                                    for button in crate::gamepad::BUTTONS {
                                        ui.selectable_value(&mut selected, button, name(button));
                                    }
                                })
                                .response
                                .labelled_by(action_name.id);
                            if selected != current {
                                bindings.assign(action, selected);
                            }
                            ui.end_row();
                        }
                    });
            });
    });
    p.text(x + 17., y + 365., 16., "Stick aim sensitivity", MINT, true);
    let sensitivity = p.ui.put(
        p.rect(x + 16., y + 387., width - 32., 24.),
        egui::Slider::new(&mut settings.controller_sensitivity, 0.2..=3.0).fixed_decimals(2),
    );
    accessible_name(sensitivity, "Stick aim sensitivity");
    if p.button(x + 16., y + 412., 160., "Default buttons", false) {
        *bindings = Default::default();
    }
    let assist = if settings.aim_assist {
        "Aim assist on"
    } else {
        "Aim assist off"
    };
    if p.button(x + 184., y + 412., width - 200., assist, false) {
        settings.aim_assist = !settings.aim_assist;
    }
}

fn field_guide(p: &mut Panel<'_>, screen: Rect, base: f32, settings: &Settings) -> Option<Choice> {
    let stock = Color32::from_rgb(239, 223, 184);
    let carbon = Color32::from_rgb(35, 44, 40);
    let rule = Color32::from_rgb(160, 151, 122);
    let green = Color32::from_rgb(49, 95, 86);
    let red = Color32::from_rgb(164, 56, 34);
    let canvas = screen.width() / p.scale;
    let width = canvas.min(1030.);
    let x = (canvas - width) * 0.5;
    let painter = p.ui.painter();
    painter.rect_filled(screen, 0., stock);
    let line = |x: f32, y: f32, w: f32| {
        painter.line_segment([p.xy(x, y), p.xy(x + w, y)], Stroke::new(p.scale, rule));
    };
    p.text(x + 38., base + 41., 19., "PECKING ORDER", green, true);
    p.text(x + 35., base + 62., 71., "FIELD GUIDE", carbon, true);
    line(x + 39., base + 154., width - 78.);

    let keys = |actions: &[usize]| {
        actions
            .iter()
            .map(|&action| settings.key(action))
            .collect::<Vec<_>>()
            .join(" / ")
    };
    let (steer, camera) = settings.controller_sticks.names();
    let movement = if settings.controller_active {
        format!("{steer} / {camera}")
    } else {
        keys(&[0, 2, 1, 3])
    };
    let aim = if settings.controller_active {
        format!("{steer} steers. {camera} aims.")
    } else {
        "Run and strafe. Move the mouse to aim.".into()
    };
    let jump = settings.key(4);
    let fire = settings.key(crate::controls::PRIMARY_FIRE);
    let tips = combat_tips(settings);
    let sections = [
        (
            "Build speed",
            [
                (movement.as_str(), aim.as_str()),
                (
                    jump,
                    "Jump, then release and press again in the air to flap.",
                ),
            ],
        ),
        (
            "Take the shot",
            [
                (
                    fire,
                    "Fire Laser Eyes. The faster you ride, the harder they hit.",
                ),
                (tips[0].control.as_str(), tips[0].detail.as_str()),
            ],
        ),
        (
            "Stay in the fight",
            [
                (
                    tips[1].control.as_str(),
                    "If you are unseated, get beside your bird to remount at full health.",
                ),
                (
                    tips[2].control.as_str(),
                    "Ride over weapons to collect them. Hold Use to swap when both slots are full.",
                ),
            ],
        ),
    ];
    let inset = x + 39.;
    let card_width = (width - 110.) / 3.;
    for (index, (title, rows)) in sections.into_iter().enumerate() {
        let left = inset + index as f32 * (card_width + 16.);
        let top = base + 179.;
        painter.rect_filled(p.rect(left, top, card_width, 281.), 2., PAPER);
        painter.rect_filled(p.rect(left, top, card_width, 5.), 0., green);
        p.text(left + 15., top + 15., 32., title, carbon, true);
        for (i, (binding, detail)) in rows.into_iter().enumerate() {
            let y = top + 70. + i as f32 * 105.;
            line(left + 15., y - 8., card_width - 30.);
            p.accessible_label(
                p.rect(left + 15., y, card_width - 30., 97.),
                egui::Id::new(("field guide instruction", index, i)),
                &format!("{binding}. {detail}"),
            );
            let paragraph = |value: &str, size: f32, colour| {
                painter.layout(
                    value.to_owned(),
                    FontId::proportional(size * p.scale),
                    colour,
                    (card_width - 30.) * p.scale,
                )
            };
            let label = paragraph(binding, 17., red);
            let label_height = label.size().y;
            painter.galley(p.xy(left + 15., y), label, red);
            painter.galley(
                p.xy(left + 15., y + 6.) + vec2(0., label_height),
                paragraph(detail, 18., carbon),
                carbon,
            );
        }
    }
    p.text(
        inset,
        base + 485.,
        19.,
        "Ride the movement course, practise on the firing range or learn combat in Basic training.",
        carbon,
        false,
    );
    if p.primary_button(inset, base + 531., 284., "Ride the movement course") {
        return Some(Choice::Practice);
    }
    if p.button(inset + 300., base + 531., 176., "Firing range", false) {
        return Some(Choice::TargetPractice);
    }
    if p.button(inset + 626., base + 531., 186., "Basic training", false) {
        return Some(Choice::BasicTraining);
    }
    p.button(inset + 491., base + 531., 121., "Back", false)
        .then_some(Choice::LeaveFieldGuide)
}

fn replay_library(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    use crate::viewer::ReplayKind;
    let height = screen.height() / p.scale;
    p.ui.painter()
        .rect_filled(p.rect(0., 0., 687., height), 0., PAPER);
    p.text(26., base + 32., 52., "REPLAYS", INK, true);
    let path_field = p.ui.put(
        p.rect(264., base + 60., 252., 31.),
        egui::TextEdit::singleline(m.replay_path).hint_text("Path to a .peck recording"),
    );
    let submitted =
        path_field.lost_focus() && p.ui.input(|inbox| inbox.key_pressed(egui::Key::Enter));
    accessible_name(path_field, "Recording file path");
    if p.button(527., base + 55., 129., "Open file", false) || submitted {
        return Some(Choice::OpenRecording);
    }
    if m.can_drop_recordings {
        let drop_hint = "Drop a .peck recording here to watch it.";
        p.text(346., base + 113., 15., drop_hint, INK, false);
        p.accessible_label(
            p.rect(346., base + 113., 310., 22.),
            egui::Id::new("replay drop hint"),
            drop_hint,
        );
    }
    let filter_id = egui::Id::new("replay filters");
    let (mut mode, mut arena) = p.ui.data(|data| {
        data.get_temp::<(Option<ReplayKind>, Option<peck_session::ArenaId>)>(filter_id)
            .unwrap_or_default()
    });
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(28., base + 105., 628., 31.)),
        |ui| {
            ui.visuals_mut().override_text_color = Some(PAPER);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("replay mode")
                    .selected_text(mode.map_or("All modes", ReplayKind::label))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut mode, None, "All modes");
                        for kind in [
                            ReplayKind::Solo,
                            ReplayKind::Lan,
                            ReplayKind::Practice,
                            ReplayKind::TargetPractice,
                        ] {
                            ui.selectable_value(&mut mode, Some(kind), kind.label());
                        }
                    });
                egui::ComboBox::from_id_salt("replay arena")
                    .selected_text(arena.map_or("All arenas", peck_session::ArenaId::title))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut arena, None, "All arenas");
                        for map in peck_session::ArenaId::ALL {
                            ui.selectable_value(&mut arena, Some(map), map.title());
                        }
                    });
            });
        },
    );
    p.ui.data_mut(|data| data.insert_temp(filter_id, (mode, arena)));
    let bounds = p.rect(28., base + 151., 628., 422.);
    let scale = p.scale;
    let mut choice = None;
    let visible_entries: Vec<_> = m
        .saved_replays
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            mode.is_none_or(|kind| entry.kind == kind) && arena.is_none_or(|map| entry.arena == map)
        })
        .collect();
    if visible_entries.is_empty() {
        p.text(
            28.,
            base + 153.,
            19.,
            if m.replay_scan {
                "Loading recordings…"
            } else if mode.is_some() || arena.is_some() {
                "No recordings match these filters."
            } else {
                "Play a match to save a replay."
            },
            INK,
            false,
        );
    } else {
        let now = std::time::SystemTime::now();
        let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(bounds));
        body.spacing_mut().item_spacing.y = 5. * scale;
        choice = egui::ScrollArea::vertical()
            .id_salt((
                "saved-replays",
                mode.map(|kind| kind as u8),
                arena.map(|map| map as u8),
            ))
            .max_height(bounds.height())
            .show_rows(
                &mut body,
                54. * scale,
                visible_entries.len(),
                |ui, visible| {
                    let mut choice = None;
                    for row_index in visible {
                        let (index, entry) = visible_entries[row_index];
                        let (row, response) = ui.allocate_exact_size(
                            vec2(610. * scale, 54. * scale),
                            egui::Sense::click(),
                        );
                        let selected = response.hovered() || response.has_focus();
                        let foreground = if selected { PAPER } else { INK };
                        let fill = if selected {
                            INK
                        } else {
                            Color32::from_rgb(226, 213, 188)
                        };
                        let painter = ui.painter().with_clip_rect(row);
                        painter.rect_filled(row, 2., fill);
                        painter.text(
                            row.min + vec2(12., 3.) * scale,
                            Align2::LEFT_TOP,
                            entry.arena.title(),
                            FontId::new(22. * scale, FontFamily::Name("Display".into())),
                            foreground,
                        );
                        let age = entry.age(now);
                        painter.text(
                            row.right_top() + vec2(-12., 8.) * scale,
                            Align2::RIGHT_TOP,
                            &age,
                            FontId::proportional(15. * scale),
                            if selected { MINT } else { INK },
                        );
                        let name = entry.path.file_stem().unwrap_or_default().to_string_lossy();
                        let duration = entry.duration.map_or_else(String::new, |ticks| {
                            let secs = ticks / peck_session::HZ;
                            if secs == 0 {
                                "  ·  <1 s".into()
                            } else if secs < 3600 {
                                format!("  ·  {}:{:02}", secs / 60, secs % 60)
                            } else {
                                format!(
                                    "  ·  {}:{:02}:{:02}",
                                    secs / 3600,
                                    secs / 60 % 60,
                                    secs % 60
                                )
                            }
                        });
                        let status = if entry.interrupted {
                            "  ·  Partial file"
                        } else {
                            ""
                        };
                        accessible_button(
                            &response,
                            &format!(
                                "{}, {}{duration}{status} {age}",
                                entry.arena.title(),
                                entry.kind.label()
                            ),
                        );
                        painter.text(
                            row.min + vec2(12., 31.) * scale,
                            Align2::LEFT_TOP,
                            format!("{}{duration}{status}", entry.kind.label()),
                            FontId::proportional(15. * scale),
                            foreground,
                        );
                        if response.on_hover_text(name).clicked() {
                            choice = Some(Choice::WatchRecording(index));
                        }
                    }
                    choice
                },
            )
            .inner;
    }
    if !m.status.is_empty() {
        let bounds = p.rect(302., base + 577., 354., 56.);
        let message = p.ui.painter().layout(
            m.status.to_owned(),
            FontId::proportional(15. * p.scale),
            INK,
            bounds.width(),
        );
        p.ui.painter()
            .with_clip_rect(bounds)
            .galley(bounds.min, message, INK);
        p.announce(bounds, egui::Id::new("replay library error"), m.status);
    }
    if chip(p, [28., base + 587., 126., 34.], "Main menu", false) {
        return Some(Choice::Home);
    }
    if !m.replay_scan && chip(p, [162., base + 587., 128., 34.], "Refresh list", false) {
        return Some(Choice::ReplayLibrary);
    }
    choice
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
    let on = response.hovered() || response.has_focus() || active;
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
    p.text(
        x + 9.,
        y + 4.,
        19.,
        label,
        if active { PAPER } else { INK },
        true,
    );
    response
}

fn hex_colour([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn garage_menu(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    use crate::garage::{BREEDS, COATS, COUNCIL, TACK};
    use peck_session::Appearance;
    let earned = m.settings.rewards_earned();
    let mut gear = Appearance::unpack(m.settings.livery);
    let state_id = egui::Id::new("garage-shelf");
    let mut shelf =
        p.ui.data_mut(|data| data.get_temp::<GarageShelf>(state_id))
            .unwrap_or_else(|| GarageShelf {
                page: gear.rider / 8,
                hex: [gear.coat_rgb, gear.trim_rgb].map(|c| c.map_or(String::new(), hex_colour)),
                ..Default::default()
            });
    let left = p.rect(0., 0., 454., screen.height() / p.scale);
    p.ui.painter().rect_filled(left, 0., PAPER);
    p.ui.painter()
        .rect_filled(p.rect(450., 0., 4., left.height() / p.scale), 0., ORANGE);
    p.text(
        28.,
        base + 4.,
        14.,
        "SALT FLATS    /    ENTRIES",
        INK,
        false,
    );
    p.text(25., base + 20., 52., "THE PADDOCK", INK, true);
    for (x, w, label, mount, kit) in [
        (28., 144., "Council riders", false, false),
        (178., 122., "My ostrich", true, false),
        (306., 119., "Race kit", true, true),
    ] {
        if chip(
            p,
            [x, base + 92., w, 33.],
            label,
            !shelf.saved
                && !shelf.rewards
                && !shelf.progress
                && shelf.mount == mount
                && shelf.kit == kit,
        ) {
            shelf.saved = false;
            shelf.rewards = false;
            shelf.progress = false;
            shelf.mount = mount;
            shelf.kit = kit;
            m.settings.inspection = if kit {
                Inspection::Bird
            } else {
                Inspection::Full
            };
        }
    }
    if shelf.progress {
        progress::garage_tab(p, base, m.settings);
    } else if shelf.saved {
        p.text(28., base + 145., 22., "Saved looks", INK, true);
        for (index, slot) in m.settings.saved_looks.iter_mut().enumerate() {
            let y = base + 187. + index as f32 * 97.;
            let slot_number = index + 1;
            let id = egui::Id::new(("saved look", index));
            let name = slot.map_or_else(
                || "Empty".into(),
                |code| {
                    let a = Appearance::unpack(code);
                    format!("{}  /  {}", COUNCIL[a.rider].name, BREEDS[a.breed])
                },
            );
            p.text(28., y, 19., &format!("{slot_number}   {name}"), INK, true);
            p.accessible_label(
                p.rect(28., y, 397., 25.),
                id,
                &format!("Saved look {slot_number}, {name}"),
            );
            if let Some(code) = *slot {
                let wear = chip_response(
                    p,
                    [28., y + 30., 124., 33.],
                    id.with("wear"),
                    "Wear look",
                    gear.pack() == code,
                );
                accessible_button(&wear, &format!("Wear look in slot {slot_number}"));
                if wear.clicked() {
                    gear = Appearance::unpack(code);
                    shelf.search.clear();
                    shelf.page = gear.rider / 8;
                    shelf.hex =
                        [gear.coat_rgb, gear.trim_rgb].map(|c| c.map_or(String::new(), hex_colour));
                }
                if gear.pack() != code {
                    let replace = chip_response(
                        p,
                        [162., y + 30., 144., 33.],
                        id.with("replace"),
                        "Replace look",
                        false,
                    );
                    accessible_button(&replace, &format!("Replace look in slot {slot_number}"));
                    if replace.clicked() {
                        *slot = Some(gear.pack());
                    }
                }
            } else {
                let store = chip_response(
                    p,
                    [28., y + 30., 167., 33.],
                    id.with("store"),
                    "Store current look",
                    false,
                );
                accessible_button(&store, &format!("Store current look in slot {slot_number}"));
                if store.clicked() {
                    *slot = Some(gear.pack());
                }
            }
        }
    } else if shelf.rewards {
        p.text(28., base + 141., 22., "Cup rewards", INK, true);
        let wearing = (gear.coat_rgb, gear.trim_rgb);
        for (i, reward) in crate::cup::REWARDS.iter().enumerate() {
            let y = base + 176. + i as f32 * 33.;
            let held = earned >> i & 1 == 1;
            let (plumage, tack) = if held {
                (reward.plumage, reward.tack)
            } else {
                ([185, 176, 154], [160, 152, 132])
            };
            let [r, g, b] = plumage;
            let [tr, tg, tb] = tack;
            p.ui.painter().rect_filled(
                p.rect(28., y + 2., 20., 26.),
                1.,
                Color32::from_rgb(r, g, b),
            );
            p.ui.painter().rect_filled(
                p.rect(48., y + 2., 10., 26.),
                1.,
                Color32::from_rgb(tr, tg, tb),
            );
            p.text(
                68.,
                y,
                16.,
                reward.name,
                if held { INK } else { Color32::from_gray(110) },
                true,
            );
            let unlock = format!(
                "{} · {}",
                crate::cup::def(i / 3).name,
                crate::cup::TIERS[i % 3]
            );
            p.text(68., y + 17., 11., &unlock, INK, false);
            let label = crate::cup::reward_label(i);
            if shelf.reveal >> i & 1 == 1 {
                p.ui.painter()
                    .rect_filled(p.rect(283., y + 6., 36., 15.), 7., ORANGE);
                p.text(290., y + 7., 11., "NEW", INK, true);
            }
            if held {
                let on = wearing == (Some(reward.plumage), Some(reward.tack));
                let id = egui::Id::new(("reward wear", i));
                let button = chip_response(
                    p,
                    [327., y, 98., 29.],
                    id,
                    if on { "Wearing" } else { "Wear" },
                    on,
                );
                accessible_button(&button, &format!("Wear {} colourway, {label}", reward.name));
                if button.clicked() {
                    gear.coat_rgb = Some(reward.plumage);
                    gear.trim_rgb = Some(reward.tack);
                    shelf.hex = [reward.plumage, reward.tack]
                        .map(hex_colour)
                        .map(Into::into);
                }
            } else {
                p.text(327., y + 5., 13., "Locked", Color32::from_gray(110), true);
                p.accessible_label(
                    p.rect(28., y, 397., 30.),
                    egui::Id::new(("reward locked", i)),
                    &format!(
                        "{}, locked. Earn {} in the {}.",
                        reward.name,
                        crate::cup::TIERS[i % 3],
                        crate::cup::def(i / 3).name
                    ),
                );
            }
        }
    } else if !shelf.mount {
        let search = p.rect(28., base + 140., 397., 31.);
        let edit = egui::TextEdit::singleline(&mut shelf.search)
            .hint_text("Find a rider…")
            .font(egui::TextStyle::Body)
            .margin(egui::Margin::symmetric(9, 5));
        let search_field = p.ui.put(search, edit);
        if search_field.changed() {
            shelf.page = 0;
        }
        accessible_name(search_field, "Find a council rider");
        let search = shelf.search.trim().to_lowercase();
        let matches: Vec<_> = COUNCIL
            .iter()
            .enumerate()
            .filter(|(_, c)| c.name.to_lowercase().contains(&search))
            .collect();
        let pages = matches.len().div_ceil(8).max(1);
        shelf.page = shelf.page.min(pages - 1);
        if matches.is_empty() {
            p.text(
                28.,
                base + 215.,
                21.,
                "No riders match your search.",
                INK,
                false,
            );
        }
        for (slot, (idx, member)) in matches.iter().skip(shelf.page * 8).take(8).enumerate() {
            let x = 28. + (slot % 4) as f32 * 101.;
            let y = base + 185. + (slot / 4) as f32 * 126.;
            let tile = p.rect(x, y, 94., 116.);
            let res =
                p.ui.interact(tile, egui::Id::new(("rider", idx)), egui::Sense::click())
                    .on_hover_text(&member.name);
            if res.clicked() {
                gear.rider = *idx;
            }
            let selected = gear.rider == *idx;
            res.widget_info(|| {
                egui::WidgetInfo::selected(
                    egui::WidgetType::SelectableLabel,
                    res.enabled(),
                    selected,
                    &member.name,
                )
            });
            p.ui.painter()
                .rect_filled(tile, 1., if selected { ORANGE } else { INK });
            let u = (*idx % 8) as f32 / 8.;
            let v = (*idx / 8) as f32 / 4.;
            p.ui.painter().image(
                m.portraits,
                p.rect(x + 2., y + 2., 90., 88.),
                Rect::from_min_max(pos2(u, v), pos2(u + 0.125, v + 0.25)),
                Color32::WHITE,
            );
            p.text(
                x + 4.,
                y + 92.,
                if member.name.len() > 8 { 15. } else { 18. },
                &member.name,
                if selected { INK } else { PAPER },
                true,
            );
            if selected || res.hovered() || res.has_focus() {
                p.ui.painter().rect_stroke(
                    tile,
                    1.,
                    Stroke::new(2. * p.scale, if selected { ORANGE } else { MINT }),
                    egui::StrokeKind::Inside,
                );
            }
        }
        if chip(p, [28., base + 441., 80., 31.], "Prev", false) {
            shelf.page = (shelf.page + pages - 1) % pages;
        }
        p.text(
            132.,
            base + 446.,
            16.,
            &format!(
                "{} of {}   ·   {} riders",
                shelf.page + 1,
                pages,
                matches.len()
            ),
            INK,
            false,
        );
        if chip(p, [345., base + 441., 80., 31.], "Next", false) {
            shelf.page = (shelf.page + 1) % pages;
        }
        if let Some(credit) = option_env!("PECK_COUNCIL_CREDIT") {
            p.text(28., base + 475., 12., credit, INK, false);
        }
    } else if shelf.kit {
        for (j, (label, choices, selected)) in [
            (
                "HEADWEAR",
                ["Bare head", "Racing cap", "Ridge helmet"],
                &mut gear.headwear,
            ),
            (
                "EYEWEAR",
                ["Bare eyes", "Amber goggles", "Smoke visor"],
                &mut gear.eyewear,
            ),
            (
                "NECKWEAR",
                ["Bare neck", "Rally scarf", "Check kerchief"],
                &mut gear.neckwear,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let y = base + 147. + j as f32 * 96.;
            p.text(28., y, 15., label, INK, false);
            for (i, name) in choices.iter().enumerate() {
                if chip(
                    p,
                    [28. + 134. * i as f32, y + 29., 128., 36.],
                    name,
                    *selected == i,
                ) {
                    *selected = i;
                }
            }
        }
        if chip(p, [28., base + 441., 161., 31.], "Remove all kit", false) {
            gear.headwear = 0;
            gear.eyewear = 0;
            gear.neckwear = 0;
        }
    } else {
        p.text(28., base + 148., 15., "BIRD", INK, false);
        for (idx, name) in BREEDS.iter().enumerate() {
            if chip(
                p,
                [28. + idx as f32 * 134., base + 176., 128., 34.],
                name,
                gear.breed == idx,
            ) {
                gear.breed = idx;
            }
        }
        for (idx, (y, title, items, which, custom)) in [
            (
                base + 240.,
                "PLUMAGE",
                &COATS[..],
                &mut gear.coat,
                &mut gear.coat_rgb,
            ),
            (
                base + 336.,
                "TACK",
                &TACK[..],
                &mut gear.trim,
                &mut gear.trim_rgb,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            p.text(28., y, 15., title, INK, false);
            p.text(
                107.,
                y - 3.,
                19.,
                if let Some(rgb) = *custom {
                    crate::cup::REWARDS
                        .iter()
                        .enumerate()
                        .find(|(i, r)| earned >> i & 1 == 1 && [r.plumage, r.tack][idx] == rgb)
                        .map_or("Custom", |(_, r)| r.name)
                } else {
                    items[*which].0
                },
                INK,
                true,
            );
            let swatch = |i: usize| {
                if idx == 0 && i == 0 {
                    crate::garage::BREED_COATS[gear.breed]
                } else {
                    items[i].1
                }
            };
            let mut colour = custom.unwrap_or_else(|| swatch(*which));
            let hex = &mut shelf.hex[idx];
            let entry = egui::TextEdit::singleline(hex)
                .char_limit(7)
                .hint_text("#RRGGBB");
            let hex_field = p.ui.put(p.rect(246., y - 5., 113., 27.), entry);
            if hex_field.changed() {
                let text = hex.strip_prefix('#').unwrap_or(hex);
                if text.len() == 6
                    && let Ok(rgb) = u32::from_str_radix(text, 16)
                {
                    let [_, r, g, b] = rgb.to_be_bytes();
                    colour = [r, g, b];
                    *custom = Some(colour);
                    *which = 0;
                }
            }
            let colour_name = if idx == 0 { "Plumage" } else { "Tack" };
            accessible_name(hex_field, &format!("{colour_name} hex colour"));
            let rect = p.rect(367., y - 5., 58., 27.);
            p.ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("paint", idx))
                    .max_rect(rect),
                |ui| {
                    ui.spacing_mut().interact_size = rect.size();
                    let picker = ui
                        .color_edit_button_srgb(&mut colour)
                        .on_hover_text("Mix a custom colour");
                    if picker.changed() {
                        *hex = hex_colour(colour);
                        *custom = Some(colour);
                        *which = 0;
                    }
                    accessible_name(picker, &format!("{colour_name} colour picker"));
                },
            );
            let digits = hex.strip_prefix('#').unwrap_or(hex);
            if !hex.is_empty()
                && (digits.len() != 6 || !digits.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                let hint = "Use six hex digits, e.g. #398E98. Previous paint is on the bird.";
                p.text(28., y + 71., 13., hint, INK, false);
                p.announce(
                    p.rect(28., y + 71., 397., 20.),
                    egui::Id::new(("colour entry warning", idx)),
                    &format!("{colour_name}. {hint}"),
                );
            }
            for (i, (label, _)) in items.iter().enumerate() {
                let c = swatch(i);
                let rect = p.rect(28. + i as f32 * 57., y + 29., 48., 39.);
                let response =
                    p.ui.interact(
                        rect,
                        egui::Id::new(("swatch", title, i)),
                        egui::Sense::click(),
                    )
                    .on_hover_text(*label);
                accessible_button(&response, &format!("{title}, {label}"));
                if response.clicked() {
                    *which = i;
                    *custom = None;
                    hex.clear();
                }
                p.ui.painter()
                    .rect_filled(rect, 2., Color32::from_rgb(c[0], c[1], c[2]));
                if (custom.is_none() && *which == i) || response.hovered() || response.has_focus() {
                    p.ui.painter().rect_stroke(
                        rect.expand(2. * p.scale),
                        3.,
                        Stroke::new(2. * p.scale, INK),
                        egui::StrokeKind::Outside,
                    );
                }
            }
        }
        if chip(p, [28., base + 441., 161., 31.], "Breed defaults", false) {
            gear.coat = 0;
            gear.trim = 0;
            gear.trim_rgb = None;
            gear.coat_rgb = None;
            shelf.hex = Default::default();
        }
    }
    p.ui.painter().line_segment(
        [p.xy(28., base + 488.), p.xy(425., base + 488.)],
        Stroke::new(p.scale, INK),
    );
    p.text(28., base + 499., 28., &COUNCIL[gear.rider].name, INK, true);
    p.text(
        28.,
        base + 539.,
        17.,
        &format!(
            "{}    /    {}",
            COUNCIL[gear.rider].role, BREEDS[gear.breed]
        ),
        INK,
        false,
    );
    if chip(
        p,
        [302., base + 503., 123., 33.],
        "Saved looks",
        shelf.saved,
    ) {
        shelf.saved = !shelf.saved;
        shelf.rewards = false;
        shelf.progress = false;
        m.settings.inspection = Inspection::Full;
    }
    let unseen = m.settings.rewards_unseen();
    let reward_chip = chip(
        p,
        [302., base + 541., 123., 33.],
        "Rewards",
        shelf.rewards && !shelf.saved,
    );
    if unseen != 0 || shelf.reveal != 0 {
        let badge = p.rect(392., base + 535., 40., 15.);
        p.ui.painter().rect_filled(badge, 7., ORANGE);
        p.text(399., base + 536., 11., "NEW", INK, true);
    }
    if reward_chip {
        shelf.rewards = !shelf.rewards || shelf.saved;
        shelf.saved = false;
        shelf.progress = false;
        if shelf.rewards {
            shelf.mount = true;
            shelf.kit = false;
            // Flag what has not been seen, then count it as seen.
            shelf.reveal = unseen;
            m.settings.ladder.seen |= earned;
            m.settings.inspection = Inspection::Bird;
        } else {
            shelf.reveal = 0;
        }
    }
    if chip(p, [302., base + 30., 123., 33.], "Progress", shelf.progress) {
        shelf.progress = !shelf.progress;
        shelf.saved = false;
        shelf.rewards = false;
        shelf.reveal = 0;
        if shelf.progress {
            shelf.mount = false;
            shelf.kit = false;
            m.settings.inspection = Inspection::Full;
        }
    }
    m.settings.livery = gear.pack();
    let preview = Rect::from_min_max(p.xy(455., 0.), pos2(screen.max.x, p.xy(0., base + 577.).y));
    let turn =
        p.ui.interact(preview, egui::Id::new("turntable"), egui::Sense::drag());
    if turn.dragged() {
        m.settings.inspection_angle += turn.drag_motion().x * 0.009 / p.scale;
    }
    let detail = if shelf.mount && !shelf.saved {
        Inspection::Bird
    } else {
        Inspection::Rider
    };
    let label = match m.settings.inspection {
        Inspection::Full if detail == Inspection::Bird => "Bird close-up",
        Inspection::Full => "Rider close-up",
        _ => "Full mount",
    };
    if chip(p, [474., base + 578., 146., 38.], label, true) {
        m.settings.inspection = if m.settings.inspection == Inspection::Full {
            detail
        } else {
            Inspection::Full
        };
    }
    let gait = ["Pose: standing", "Pose: jogging", "Pose: sprinting"]
        [usize::from(m.settings.stride_preview.min(2))];
    if chip(p, [628., base + 578., 159., 38.], gait, true) {
        m.settings.stride_preview = (m.settings.stride_preview + 1) % 3;
    }
    if screen.width() / p.scale > 910. {
        let plaque = p.rect(795., base + 578., 125., 38.);
        p.ui.painter().rect_filled(plaque, 2., INK);
        p.text(804., base + 586., 14., "Drag to rotate", PAPER, false);
    }
    p.ui.data_mut(|data| data.insert_temp(state_id, shelf));
    p.button(28., base + 578., 397., "Save and return", true)
        .then_some(Choice::Back)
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
        std::cmp::Ordering::Equal if own == 0 => format!("Level on 0 · {} riders", scores.len()),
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

fn standings_board(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[peck_session::ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
    title: &str,
) -> f32 {
    if scores.iter().any(|entry| entry.team().is_some()) {
        return team_standings(p, left, top, capacity, scores, kills, rider, title);
    }
    let rows = scores.len().min(capacity);
    let own = scores.iter().position(|entry| entry.id == rider);
    p.ui.painter()
        .rect_filled(p.rect(left, top, 314., 58. + rows as f32 * 22.), 2., INK);
    p.text(left + 16., top + 9., 24., title, MINT, true);
    p.accessible_label(
        p.rect(left + 16., top + 9., 282., 25.),
        egui::Id::new(("standings title", title)),
        title,
    );
    p.text(left + 18., top + 35., 12., "POS", PAPER, false);
    p.text(left + 58., top + 35., 12., "RIDER", PAPER, false);
    let (scored, suffered) = score_columns();
    p.text(left + 200., top + 35., 12., scored, PAPER, false);
    p.text(left + 250., top + 35., 12., suffered, PAPER, false);
    for line in 0..rows {
        let index = if line + 1 == rows {
            own.filter(|index| *index >= rows).unwrap_or(line)
        } else {
            line
        };
        let entry = scores[index];
        let y = top + 50. + line as f32 * 22.;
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
        p.text(
            left + 58.,
            y,
            15.,
            &format!("{}{}", name, if entry.id == rider { "  (you)" } else { "" }),
            ink,
            false,
        );
        p.text(left + 212., y, 15., &entry.frags.to_string(), ink, true);
        let deaths = stats::deaths(kills, entry.id).to_string();
        p.text(left + 267., y, 15., &deaths, ink, false);
    }
    top + 58. + rows as f32 * 22.
}
/// The viewer's own match under the final standings: best streak, unseats
/// and the rival who fragged them most. Returns the strip's bottom edge.
fn match_line(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
) -> f32 {
    let line = stats::line(kills, rider);
    let mut parts = vec![
        format!("Best streak {}", line.best_streak),
        format!("Unseats {}", line.unseats),
    ];
    if let Some((id, character, count)) = line.nemesis {
        let name = race_name(scores, id, usize::from(character));
        parts.push(format!("Nemesis {name} ×{count}"));
    }
    let text = parts.join("   ·   ");
    p.ui.painter()
        .rect_filled(p.rect(left, top, 314., 30.), 2., INK);
    p.text(left + 16., top + 6., 14., &text, MINT, false);
    p.accessible_label(
        p.rect(left + 16., top + 4., 282., 22.),
        egui::Id::new("your match line"),
        &format!("Your match: {text}"),
    );
    top + 30.
}
/// Team Frag standings: the team totals on top, then each side's riders under
/// its own heading, leading side first. `scores` is sorted by frags.
fn team_standings(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    rider: u64,
    title: &str,
) -> f32 {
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
    let height = 92. + lines.len() as f32 * 22.;
    p.ui.painter()
        .rect_filled(p.rect(left, top, 314., height), 2., INK);
    p.text(left + 16., top + 9., 24., title, MINT, true);
    p.accessible_label(
        p.rect(left + 16., top + 9., 282., 25.),
        egui::Id::new(("standings title", title)),
        title,
    );
    team_score_line(p, left + 16., top + 40., 22., mint, copper);
    p.accessible_label(
        p.rect(left + 16., top + 40., 282., 26.),
        egui::Id::new(("standings teams", title)),
        &format!("Team score: Mint {mint}, Copper {copper}"),
    );
    p.text(left + 18., top + 70., 12., "POS", PAPER, false);
    p.text(left + 58., top + 70., 12., "RIDER", PAPER, false);
    let (scored, suffered) = score_columns();
    p.text(left + 200., top + 70., 12., scored, PAPER, false);
    p.text(left + 250., top + 70., 12., suffered, PAPER, false);
    for (line, (team, row)) in lines.iter().enumerate() {
        let y = top + 86. + line as f32 * 22.;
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
        p.text(
            left + 58.,
            y,
            15.,
            &format!("{}{}", name, if mine { "  (you)" } else { "" }),
            ink,
            mine,
        );
        p.text(left + 212., y, 15., &entry.frags.to_string(), ink, true);
        let deaths = stats::deaths(kills, entry.id).to_string();
        p.text(left + 267., y, 15., &deaths, ink, false);
    }
    top + height
}
/// Lift the pin above the destination while measuring range to its base.
fn world_marker(
    p: &Panel<'_>,
    screen: Rect,
    m: &Menu<'_>,
    (target, height, guide): (glam::Vec3, f32, &str),
    upper_panel: Rect,
    lower_panels: &[Rect],
) {
    let Some(frame) = m.frame else { return };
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
        FontId::new(15. * p.scale, FontFamily::Name("Display".into())),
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
            FontId::new(12. * p.scale, FontFamily::Name("Display".into())),
            tint.gamma_multiply(cue),
        );
    }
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
    let fire = settings.bound_key(crate::controls::PRIMARY_FIRE);
    let use_key = settings.bound_key(6);
    let joust = settings.twists.nobody_dies();
    let (peck_control, peck_detail) = if let Some(peck) = settings.bound_key(7)
        && joust
    {
        (
            format!("Tap or hold {peck}"),
            "Tap to peck a close rival. Hold to lower the beak, then ride through a rival at a trot or faster to joust them off.".to_owned(),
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
    let third = if settings.twists.bunting() {
        CombatTip {
            title: "Bunting",
            control: use_key.map_or_else(|| "Bind Use in Controls".into(), str::to_owned),
            detail: "Any pad hands you a kit. Press Use in the saddle to string a line ahead. Slide under a line, or hop it."
                .into(),
        }
    } else {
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
    };
    [
        CombatTip {
            title: if joust { "Peck and joust" } else { "Peck" },
            control: peck_control,
            detail: peck_detail,
        },
        CombatTip {
            title: "Remount",
            control: remount_binding(settings).map_or_else(
                || "Bind Jump or Use in Controls".into(),
                |(key, _)| {
                    if let Some(use_key) = use_key.filter(|_| settings.bound_key(4).is_some()) {
                        format!("{key} or {use_key}")
                    } else {
                        key.into()
                    }
                },
            ),
            detail: "Get beside your ostrich and remount for full health.".into(),
        },
        third,
    ]
}

fn combat_basics(p: &Panel<'_>, screen: Rect, settings: &Settings) {
    let canvas_width = screen.width() / p.scale;
    let w = (canvas_width - 520.).min(424.);
    let h = 252.;
    let x = canvas_width - w - 20.;
    let y = screen.height() / p.scale - h - 20.;
    let painter = p.ui.painter();
    painter.rect_filled(
        p.rect(x, y, w, h),
        2.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 240),
    );
    p.text(x + 16., y + 10., 21., "COMBAT BASICS", MINT, true);
    for (i, tip) in combat_tips(settings).into_iter().enumerate() {
        let top = y + 43. + i as f32 * 68.;
        painter.line_segment(
            [p.xy(x + 16., top - 4.), p.xy(x + w - 16., top - 4.)],
            Stroke::new(p.scale, Color32::from_gray(78)),
        );
        p.text(x + 16., top, 20., tip.title, PAPER, true);
        painter.text(
            p.xy(x + w - 16., top + 2.),
            Align2::RIGHT_TOP,
            tip.control,
            FontId::proportional(16. * p.scale),
            MINT,
        );
        let paragraph = painter.layout(
            tip.detail,
            FontId::proportional(16. * p.scale),
            PAPER,
            (w - 32.) * p.scale,
        );
        painter.galley(p.xy(x + 16., top + 25.), paragraph, PAPER);
    }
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
            FontId::proportional((12. * p.scale).max(10.)),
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
        } else if primary == Weapon::Zap && rider.kit.charge > 0 {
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

/// The edge and fill identify the active slot even when adjacent weapon names
/// are similar. Widen individual slots to accommodate custom key bindings.
fn loadout_strip(
    p: &Panel<'_>,
    right: f32,
    y: f32,
    kit: peck_session::Loadout,
    primary: Weapon,
    settings: &Settings,
) -> Rect {
    let mut bounds = Rect::NOTHING;
    let painter = p.ui.painter();
    let mut edge = p.xy(right, y);
    for index in (0..3).rev() {
        let active = usize::from(kit.selected) == index;
        // Thrown under Nobody dies: nothing in hand.
        let name = if index == 0 && wording::knock_offs() && kit.foot_ticks > 0 {
            "—"
        } else if index == 0 && active {
            primary.label()
        } else if index == 0 {
            if kit.foot_ticks > 0 { "SLING" } else { "LASER" }
        } else if kit.slots[index - 1].ammo > 0 {
            kit.slots[index - 1].weapon.label()
        } else {
            "—"
        };
        let ink = if active {
            INK
        } else if name == "—" {
            Color32::from_gray(184)
        } else {
            PAPER
        };
        let key = painter.layout_no_wrap(
            settings.key(12 + index).to_owned(),
            FontId::proportional(13. * p.scale),
            ink,
        );
        let label = painter.layout_no_wrap(
            name.to_owned(),
            FontId::new(16. * p.scale, FontFamily::Name("Display".into())),
            ink,
        );
        let width = (key.size().x + label.size().x + 25. * p.scale).max(76. * p.scale);
        let rect = Rect::from_min_size(edge - vec2(width, 0.), vec2(width, 27. * p.scale));
        bounds = bounds.union(rect);
        painter.rect_filled(rect, 2. * p.scale, if active { MINT } else { INK });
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

/// The north-up atlas spans 140 by 222 metres in all three arenas.
fn course_uv(x: f32, z: f32) -> Pos2 {
    pos2(0.5 + x / 140., 0.5 - z / 222.)
}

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

        let rider = course_uv(frame.own.pos.x, frame.own.pos.z);
        let bird = bird.map(|bird| course_uv(bird.at.x, bird.at.z));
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
    let crop = m.circuit_crop;
    let projection = egui::emath::RectTransform::from_to(crop, map);
    let plot = |x, z| projection * course_uv(x, z);
    let painter = p.ui.painter().with_clip_rect(map);
    let mut bounds = map.expand(3. * p.scale);
    p.ui.painter().rect_filled(bounds, 3., INK);
    // Drawing just the intersection keeps empty space beyond the rails clear.
    let terrain = crop.intersect(FULL_COURSE_MAP);
    painter.image(
        m.plans[s.arena.map as usize],
        projection.transform_rect(terrain),
        terrain,
        Color32::WHITE,
    );
    let deck_detail = ((0.65 - crop.width()) / 0.13).clamp(0., 1.);
    if s.arena.map == peck_session::ArenaId::Coop && deck_detail > 0. {
        use peck_session::coop_return::{DECKS, HALF_DEPTH, HALF_WIDTH, half_depth, inward};
        let fill = ORANGE.gamma_multiply(deck_detail);
        let outline = Stroke::new(p.scale, INK.gamma_multiply(deck_detail));
        for deck in DECKS {
            let forward = inward(deck);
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
    let anchors = pads.map(|(_, point)| plot(point.x, point.z));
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
        let text = painter.layout_no_wrap(caption, FontId::proportional(13. * p.scale), MINT);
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
        bounds = bounds.union(map_pickup_key(p, bounds.right_bottom()));
    }
    let rows = m.team_rows();
    for rider in &s.others {
        let pos = peck_session::unpack(rider.xyz);
        let team = team_of(rows, rider.id);
        // Teammates stay on the map at any range the snapshot carries.
        let ally = team.is_some() && team == team_of(rows, s.id);
        if rider.id != s.id && rider.hp > 0 && (ally || pos.distance_squared(s.own.pos) < 60. * 60.)
        {
            match team {
                Some(team) => team_glyph(&painter, plot(pos.x, pos.z), 7.5 * p.scale, team),
                None => {
                    painter.circle_filled(plot(pos.x, pos.z), 2.6 * p.scale, ORANGE);
                }
            }
        }
    }
    if let Some(cake) = &s.cake {
        cake_hud::map_icon(&painter, plot(cake.pos.x, cake.pos.z), p.scale);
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

fn map_pickup_key(p: &Panel<'_>, corner: Pos2) -> Rect {
    let bounds = Rect::from_min_size(
        corner + vec2(-123., 4.) * p.scale,
        vec2(123., 63.) * p.scale,
    );
    let painter = p.ui.painter();
    painter.rect_filled(bounds, 3., INK);
    for (item, label, offset, ready) in [
        (Item::Egg, "Egg", vec2(12., 12.), true),
        (Item::Seed, "Seed", vec2(61., 12.), true),
        (Item::Zap, "Zap", vec2(12., 30.), true),
        (Item::Health, "Health", vec2(61., 30.), true),
        (Item::Seed, "Refilling", vec2(12., 51.), false),
    ] {
        let at = bounds.min + offset * p.scale;
        draw_map_pickup(painter, at, item, ready, p.scale);
        painter.text(
            at + vec2(9., 0.) * p.scale,
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(15. * p.scale),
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
    let font = FontId::new(size * p.scale, FontFamily::Name("Display".into()));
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

/// How far the 3D backdrop slides toward the open part of the page, as a fraction of half the
/// screen width at full effect: out from behind the Results panel, or the Home card.
pub(crate) fn backdrop_pan(page: Page, points: egui::Vec2) -> f32 {
    let scale = interface_scale(points, false);
    match page {
        // Between the slanted panel and the standings board.
        Page::Results => 145. * scale / points.x.max(1.),
        Page::Home => 390. * scale / points.x.max(1.),
        _ => 0.,
    }
}

fn race_name(scores: &[ScoreEntry], id: u64, character: usize) -> std::borrow::Cow<'static, str> {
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

fn feed_name(roster: &[ScoreEntry], id: u64, rider: u8) -> std::borrow::Cow<'static, str> {
    let character = usize::from(rider);
    if character < crate::garage::COUNCIL.len() {
        race_name(roster, id, character)
    } else {
        format!("Rider #{id}").into()
    }
}

/// Recent frags by anyone, plus unseats that involve the viewer, oldest first.
fn feed_entries(records: &[KillRecord], me: u64, tick: u32) -> Vec<&KillRecord> {
    let mut rows: Vec<_> = records
        .iter()
        .rev()
        .take_while(|r| tick.saturating_sub(r.tick) < FEED_TICKS)
        .filter(|r| r.is_frag() || r.killer == me || r.victim == me)
        .take(FEED_ROWS)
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
    let rows = feed_entries(records, me, tick);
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
    let font = FontId::proportional(px(13., 11.));
    let tag_font = FontId::new(px(10., 8.5), FontFamily::Name("Display".into()));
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
        p.announce(
            bounds,
            egui::Id::new("kill feed"),
            &feed_sentence(newest, roster, awards),
        );
    }
    bounds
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
    let medals = awards
        .iter()
        .filter(|a| frags.iter().any(|r| r.seq == a.seq))
        .map(|a| a.label().to_uppercase())
        .collect();
    (label, medals)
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
    let text = painter.layout_no_wrap(label.clone(), FontId::proportional(px(14., 11.5)), ink);
    let size = vec2(text.size().x + px(22., 16.), px(22., 18.)).max(vec2(87., 22.) * p.scale);
    let mut bounds = Rect::from_center_size(center, size);
    painter.rect_filled(bounds, 2., INK);
    painter.galley(bounds.center() - text.size() * 0.5, text, ink);
    if !medals.is_empty() {
        let line = medals.join("  ·  ");
        let medal = painter.layout_no_wrap(
            line,
            FontId::new(px(13., 11.), FontFamily::Name("Display".into())),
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
    peck_session::medal_tally(&peck_session::medals(records, me))
        .into_iter()
        .map(|(medal, count)| {
            if count > 1 {
                format!("{} ×{count}", medal.name())
            } else {
                medal.name().to_owned()
            }
        })
        .collect()
}

/// The medal list on a results card. Lines break between medals, and the
/// text shrinks, to a legible floor, until the list fits `height`.
fn medal_list(p: &Panel<'_>, x: f32, y: f32, width: f32, height: f32, items: &[String]) {
    p.ui.painter().text(
        p.xy(x, y),
        Align2::LEFT_TOP,
        "FRAG MEDALS",
        FontId::new((13. * p.scale).max(10.), FontFamily::Name("Display".into())),
        MINT,
    );
    let area = p.rect(x, y + 18., width, height - 18.);
    let painter = p.ui.painter().with_clip_rect(area);
    let separator = "  ·  ";
    let mut size = (15. * p.scale).max(12.);
    loop {
        let font = FontId::proportional(size);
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

fn cup_card(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    let id = m.settings.pick();
    let def = crate::cup::def(id);
    let unlocked = m.settings.cup_unlocked(id);
    let earned = m.settings.rewards_earned();
    let unseen = m.settings.rewards_unseen();
    p.ui.painter()
        .rect_filled(p.rect(0., 0., 415., screen.height() / p.scale), 0., PAPER);
    for (i, short) in ["Salt Flats", "Red Rock", "Crown"].into_iter().enumerate() {
        let cup = m.settings.cup_at(i);
        let open = m.settings.cup_unlocked(i);
        let bounds = [28. + i as f32 * 122., base + 6., 113., 42.];
        let name = crate::cup::def(i).name;
        let chip_id = egui::Id::new(("cup tab", i));
        let response = chip_response(p, bounds, chip_id, short, id == i);
        let held = cup.tier_count(crate::cup::def(i));
        let tag = if !open {
            "LOCKED".to_owned()
        } else if held > 0 {
            crate::cup::TIERS[held - 1].to_uppercase()
        } else {
            "OPEN".to_owned()
        };
        p.text(
            bounds[0] + 9.,
            bounds[1] + 26.,
            11.,
            &tag,
            if !open {
                ORANGE
            } else if id == i {
                MINT
            } else {
                INK
            },
            true,
        );
        let description = if open {
            format!("{name}, open. {}", crate::cup::def(i).summary())
        } else {
            format!(
                "{name}, locked. Earn bronze in the {} to open it.",
                crate::cup::def(i - 1).name
            )
        };
        accessible_button(&response, &description);
        if response.clicked() {
            m.settings.ladder.pick = i as u8;
        }
    }
    let cup = m.settings.cup_at(id);
    let stage = cup.stage();
    p.text(
        28.,
        base + 56.,
        14.,
        &format!("CUP {} OF 3   /   SOLO THREE-ARENA SERIES", id + 1),
        INK,
        false,
    );
    p.text(25., base + 70., 42., &def.name.to_uppercase(), INK, true);
    p.accessible_label(
        p.rect(28., base + 70., 357., 56.),
        egui::Id::new("cup programme"),
        &format!(
            "{}. Three {}-second heats. {}.",
            def.name,
            def.heat_secs,
            def.summary()
        ),
    );
    p.text(
        28.,
        base + 124.,
        17.,
        &format!("Ride for {} seconds. Every frag counts.", def.heat_secs),
        INK,
        true,
    );
    p.text(28., base + 149., 15., &def.bars_line(), INK, false);
    for (i, arena) in def.arenas.into_iter().enumerate() {
        let y = base + 176. + i as f32 * 70.;
        let selected = unlocked && i == stage;
        let rect = p.rect(28., y, 357., 62.);
        p.ui.painter().rect_filled(
            rect,
            2.,
            if selected {
                INK
            } else {
                Color32::from_rgb(231, 220, 194)
            },
        );
        let ink = if selected { PAPER } else { INK };
        p.text(40., y + 2., 25., arena.title(), ink, true);
        let (sub, description) = match cup.heats[i].filter(|_| unlocked) {
            Some(h) => {
                let standing = h.standing.map_or_else(|| "Finished".into(), |v| v.label());
                let frags = frag_count(h.frags);
                let speed = f32::from(h.peak_tenths) * 0.1;
                (
                    format!("{standing}    /    {frags}    /    {speed:.1} m/s"),
                    format!(
                        "{}. {standing}. {frags}. Peak speed {speed:.1} metres per second.",
                        arena.title()
                    ),
                )
            }
            None => {
                let heat = i + 1;
                let field = def.field_label(i);
                (
                    format!("Heat {heat}    /    {field}"),
                    format!("Heat {heat}, {}. {field}.", arena.title()),
                )
            }
        };
        p.accessible_label(rect, egui::Id::new(("cup heat", id, i)), &description);
        p.text(
            41.,
            y + 38.,
            15.,
            &sub,
            if selected { MINT } else { INK },
            false,
        );
    }
    // The three colourways this cup can award.
    p.text(28., base + 392., 13., "REWARDS", INK, true);
    for tier in 0..3 {
        let index = id * 3 + tier;
        let reward = &crate::cup::REWARDS[index];
        let x = 92. + tier as f32 * 101.;
        let y = base + 389.;
        let held = earned >> index & 1 == 1;
        let [r, g, b] = if held {
            reward.plumage
        } else {
            [185, 176, 154]
        };
        let [tr, tg, tb] = if held { reward.tack } else { [160, 152, 132] };
        p.ui.painter()
            .rect_filled(p.rect(x, y, 16., 22.), 1., Color32::from_rgb(r, g, b));
        p.ui.painter().rect_filled(
            p.rect(x + 16., y, 8., 22.),
            1.,
            Color32::from_rgb(tr, tg, tb),
        );
        p.text(
            x + 29.,
            y + 1.,
            12.,
            if held {
                reward.name
            } else {
                crate::cup::TIERS[tier]
            },
            INK,
            held,
        );
        if unseen >> index & 1 == 1 {
            p.text(x + 29., y + 12., 9., "NEW", ORANGE, true);
        }
        p.accessible_label(
            p.rect(x, y, 99., 22.),
            egui::Id::new(("cup reward", index)),
            &if held {
                format!(
                    "{} reward, {}, earned.",
                    crate::cup::TIERS[tier],
                    reward.name
                )
            } else {
                format!(
                    "{} reward, locked. Earn {} in this Cup.",
                    crate::cup::TIERS[tier],
                    crate::cup::TIERS[tier]
                )
            },
        );
    }
    if !unlocked {
        let need = crate::cup::def(id - 1);
        p.text(28., base + 426., 17., "LOCKED", ORANGE, true);
        let first = format!("Earn bronze ({} frags) in the {}", need.bars[0], need.name);
        p.text(28., base + 447., 15., &first, INK, false);
        p.text(28., base + 464., 15., "to open this Cup.", INK, false);
        let requirement = format!("{first} to open this Cup.");
        p.announce(
            p.rect(28., base + 426., 357., 56.),
            egui::Id::new("cup locked"),
            &format!("{} is locked. {requirement}", def.name),
        );
    } else {
        if stage == 3 {
            p.text(
                28.,
                base + 424.,
                24.,
                &format!("{}   /   {}", cup.medal(def), frag_count(cup.total())),
                INK,
                true,
            );
        } else {
            let arena = peck_session::ArenaId::ALL
                .iter()
                .position(|&a| a == cup.next_map(def))
                .unwrap_or(0);
            p.text(28., base + 424., 17., crate::cup::LINES[arena], INK, true);
        }
        let summary = match cup.best {
            Some(best) => format!("Cup total  {}     /     Personal best  {best}", cup.total()),
            None if stage > 0 => {
                format!("{} cup frags    /    {}", cup.total(), cup.next_target(def))
            }
            _ => "Progress saves after each heat.".into(),
        };
        p.text(28., base + 458., 16., &summary, INK, false);
        let total = frag_count(cup.total());
        let progress = match (stage, cup.best) {
            (3, Some(best)) => format!(
                "Cup complete. {}. {total}. Personal best {}.",
                cup.medal(def),
                frag_count(best)
            ),
            (3, None) => format!("Cup complete. {}. {total}.", cup.medal(def)),
            (_, Some(best)) => format!(
                "Cup total {total}. Personal best {}. {}.",
                frag_count(best),
                cup.next_target(def)
            ),
            (1.., None) => format!("Cup total {total}. {}.", cup.next_target(def)),
            _ => "Progress saves after each heat.".into(),
        };
        p.announce(
            p.rect(28., base + 422., 357., 56.),
            egui::Id::new("cup progress"),
            &progress,
        );
    }
    if m.settings.matches > 0 {
        p.text(
            28.,
            base + 492.,
            14.,
            &format!(
                "Career   {} starts   /   {} wins   /   {} frags",
                m.settings.matches, m.settings.wins, m.settings.frags
            ),
            INK,
            false,
        );
    }
    if unlocked {
        let start = if stage == 3 {
            "Run a new Cup".to_owned()
        } else {
            format!(
                "Start heat {}   /   {}",
                stage + 1,
                cup.next_map(def).title()
            )
        };
        if p.primary_button(28., base + 516., 357., &start) {
            return Some(Choice::Heat);
        }
    } else {
        let rect = p.rect(28., base + 516., 357., 41.);
        p.ui.painter()
            .rect_filled(rect, 2., Color32::from_rgb(201, 189, 162));
        p.text(41., base + 520., 24., "Cup locked", INK, true);
    }
    if chip(p, [28., base + 574., 89., 34.], "Warm-up", false) {
        return Some(Choice::Practice);
    }
    if chip(p, [121., base + 574., 97., 34.], "Field guide", false) {
        return Some(Choice::FieldGuide);
    }
    if chip(p, [222., base + 574., 105., 34.], "Rider garage", false) {
        return Some(Choice::Garage);
    }
    if chip(p, [331., base + 574., 54., 34.], "Back", false) {
        return Some(Choice::Home);
    }
    None
}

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

fn mode_selector(p: &mut Panel<'_>, y: f32, settings: &mut Settings) {
    use peck_session::Mode;
    const MODES: [(Mode, &str); 3] = [
        (Mode::FreeForAll, "Free-for-all"),
        (Mode::Teams, "Team Frag"),
        (Mode::Cake, "King of the Cake"),
    ];
    // Size the three chips to their labels across the panel.
    let (left, room, gap, pad) = (28., 335., 6., 18.);
    let font = |size: f32| FontId::new(size * p.scale, FontFamily::Name("Display".into()));
    let widths = |size: f32| {
        MODES.map(|(_, label)| {
            p.ui.painter()
                .layout_no_wrap(label.to_owned(), font(size), INK)
                .size()
                .x
                / p.scale
                + pad
        })
    };
    let mut size = 17.;
    while size > 12. && widths(size).iter().sum::<f32>() + 2. * gap > room {
        size -= 0.5;
    }
    let widths = widths(size);
    let spare = (room - widths.iter().sum::<f32>() - 2. * gap).max(0.) / 3.;
    let mut x = left;
    let mut focused = false;
    for ((mode, label), width) in MODES.into_iter().zip(widths) {
        let width = width + spare;
        let id = egui::Id::new(("skirmish mode", label));
        let active = settings.skirmish_mode == mode;
        let rect = p.rect(x, y, width, 30.);
        let response = p.ui.interact(rect, id, egui::Sense::click());
        let hot = response.hovered() || response.has_focus();
        p.ui.painter().rect_filled(
            rect,
            2.,
            if active {
                INK
            } else if hot {
                Color32::WHITE
            } else {
                Color32::from_rgb(221, 209, 182)
            },
        );
        p.ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            font(size),
            if active { PAPER } else { INK },
        );
        if mode == Mode::Teams && active {
            team_glyph(
                p.ui.painter(),
                p.xy(x + width - 9., y + 15.),
                9. * p.scale,
                Team::Mint,
            );
        }
        accessible_radio(response.clone(), &format!("Match mode: {label}"), active);
        if response.clicked() {
            settings.skirmish_mode = mode;
        }
        focused |= response.has_focus();
        x += width + gap;
    }
    let description = mode_description(settings.skirmish_mode, settings.bots);
    p.text(left, y + 35., 14., &description, INK, false);
    if focused {
        let index = MODES
            .iter()
            .position(|(mode, _)| *mode == settings.skirmish_mode)
            .unwrap_or(0);
        let step = p.ui.input_mut(|input| {
            if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                Some(index.saturating_sub(1))
            } else if input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                Some((index + 1).min(MODES.len() - 1))
            } else {
                None
            }
        });
        if let Some(next) = step {
            let (mode, label) = MODES[next];
            settings.skirmish_mode = mode;
            p.ui.memory_mut(|memory| memory.request_focus(egui::Id::new(("skirmish mode", label))));
        }
    }
}

fn arena_menu(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    use peck_session::ArenaId;
    let hosting = m.page == Page::HostSelect;
    let launch = if hosting { Choice::Host } else { Choice::Bots };
    let left = p.rect(0., 0., 391., screen.height() / p.scale);
    p.ui.painter().rect_filled(left, 0., PAPER);
    p.text(
        28.,
        base + 16.,
        15.,
        if hosting {
            "HOST LAN MATCH"
        } else {
            "ARENA SKIRMISH"
        },
        INK,
        false,
    );
    p.text(25., base + 48., 48., "CHOOSE ARENA", INK, true);
    p.text(
        28.,
        base + 109.,
        15.,
        if hosting {
            "Up / Down to choose   ·   Enter to host"
        } else {
            "Up / Down to choose   ·   Enter to start"
        },
        INK,
        false,
    );
    let ids = ArenaId::ALL.map(|arena| egui::Id::new(("arena-card", arena as u8)));
    let (mut selected, launch_key) = arena_keyboard(p.ui, &ids, m.settings.map as usize);
    let cards = ArenaId::ALL.map(|arena| {
        let i = arena as usize;
        let rect = p.rect(27., base + 146. + i as f32 * 83., 336., 70.);
        let response = p.ui.interact(rect, ids[i], egui::Sense::click());
        if response.clicked() {
            selected = i;
        }
        (rect, response)
    });
    m.settings.map = ArenaId::ALL[selected];
    for (i, (arena, subtitle)) in ArenaId::ALL
        .into_iter()
        .zip([
            "Banked stadium",
            "Canyon riverbed",
            "Savannah relay station",
        ])
        .enumerate()
    {
        let y = base + 146. + i as f32 * 83.;
        let hot = i == selected;
        let (rect, response) = &cards[i];
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::WidgetType::SelectableLabel,
                response.enabled(),
                hot,
                arena.title(),
            )
        });
        let bg = if hot {
            INK
        } else if response.hovered() || response.has_focus() {
            Color32::WHITE
        } else {
            Color32::from_rgb(226, 213, 188)
        };
        p.ui.painter().rect_filled(*rect, 2., bg);
        if hot {
            p.ui.painter()
                .rect_filled(p.rect(27., y, 5., 70.), 0., ORANGE);
        }
        if response.has_focus() {
            p.ui.painter().rect_stroke(
                rect.shrink(3. * p.scale),
                2.,
                Stroke::new(2. * p.scale, if hot { MINT } else { INK }),
                egui::StrokeKind::Inside,
            );
        }
        p.text(
            41.,
            y + 4.,
            30.,
            arena.title(),
            if hot { PAPER } else { INK },
            true,
        );
        p.text(
            43.,
            y + 43.,
            16.,
            subtitle,
            if hot { MINT } else { INK },
            false,
        );
    }
    p.text(
        28.,
        base + 402.,
        16.,
        crate::cup::LINES[selected],
        INK,
        true,
    );
    // The LAN host shares this page. Its rooms offer free-for-all and Team
    // Frag with an optional bot fill; King of the Cake stays local.
    let (button_y, back_y) = (base + 550., base + 600.);
    if m.page == Page::SkirmishSelect {
        combat_basics(p, screen, m.settings);
        mode_selector(p, base + 426., m.settings);
        p.text(28., base + 482., 16., "Opponents", INK, true);
        p.ui.put(
            p.rect(131., base + 479., 227., 28.),
            egui::Slider::new(&mut m.settings.bots, 1..=15),
        );
        p.text(28., base + 515., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 508., 79., 33.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
    } else {
        use peck_session::Mode;
        if m.settings.lan_mode == Mode::Cake {
            m.settings.lan_mode = Mode::FreeForAll;
        }
        for (i, (mode, label)) in [
            (Mode::FreeForAll, "Free-for-all"),
            (Mode::Teams, "Team Frag"),
        ]
        .into_iter()
        .enumerate()
        {
            if chip(
                p,
                [28. + i as f32 * 168., base + 426., 162., 30.],
                label,
                m.settings.lan_mode == mode,
            ) {
                m.settings.lan_mode = mode;
            }
        }
        p.text(28., base + 470., 16., "Bot fill", INK, true);
        p.ui.put(
            p.rect(131., base + 467., 227., 28.),
            egui::Slider::new(&mut m.settings.lan_bots, 0..=14),
        );
        p.text(28., base + 503., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 496., 79., 33.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
        let people = 16 - m.settings.lan_bots.min(14);
        p.text(
            28.,
            base + 532.,
            14.,
            &format!("Up to {people} people on your local network."),
            INK,
            false,
        );
    }
    let action = if hosting {
        "Open LAN room"
    } else if m.settings.skirmish_mode == peck_session::Mode::Teams {
        "Start Team Frag"
    } else if m.settings.skirmish_mode == peck_session::Mode::Cake {
        "Start cake match"
    } else {
        "Start skirmish"
    };
    let action_label = format!("{action}  ·  {}", m.settings.map.title());
    if p.button(28., button_y, 336., &action_label, true) || launch_key {
        return Some(launch);
    }
    // Back is a narrow chip so the four rules switches fit beside it.
    let back = chip_response(
        p,
        [28., back_y, 34., 34.],
        egui::Id::new("skirmish-back"),
        "‹",
        false,
    );
    accessible_button(&back, "Back");
    if back.clicked() {
        return Some(Choice::Home);
    }
    twist_switch(p, [68., back_y, 278., 34.], m.settings);
    None
}

/// The experimental rules, shared by the skirmish and LAN host pages. The
/// first chip picks the scoring: off, Nobody dies (knock-offs), or Furthest
/// run (metres, free-for-all only). Any saddle and Bunting need Nobody dies
/// and so turn it on.
fn twist_switch(p: &mut Panel<'_>, bounds: [f32; 4], settings: &mut Settings) {
    use peck_session::Twists;
    let [x, y, width, height] = bounds;
    let first = (width - 12.) * 0.376;
    let second = (width - 12.) * 0.346;
    let third = width - 12. - first - second;
    // Furthest run scores a free-for-all only.
    let ffa = settings.skirmish_mode == peck_session::Mode::FreeForAll;
    let on = settings.twists.nobody_dies();
    let furthest = ffa && settings.twists.furthest_run();
    let label = if furthest {
        "Furthest run"
    } else {
        "Nobody dies"
    };
    // One chip for the scoring: off, Nobody dies (knock-offs), Furthest run
    // (metres), then off again.
    if chip(p, [x, y, first, height], label, on) {
        settings.twists = if !on {
            settings
                .twists
                .with(Twists::NOBODY_DIES, true)
                .with(Twists::FURTHEST_RUN, false)
        } else if !furthest && ffa {
            settings.twists.with(Twists::FURTHEST_RUN, true)
        } else {
            settings.twists.with(
                Twists::NOBODY_DIES | Twists::ANY_SADDLE | Twists::FURTHEST_RUN | Twists::BUNTING,
                false,
            )
        };
    }
    let saddle = settings.twists.any_saddle();
    if chip(p, [x + first + 6., y, second, height], "Any saddle", saddle) {
        settings.twists = if saddle {
            settings.twists.with(Twists::ANY_SADDLE, false)
        } else {
            settings
                .twists
                .with(Twists::NOBODY_DIES | Twists::ANY_SADDLE, true)
        };
    }
    let bunting = settings.twists.bunting();
    if chip(
        p,
        [x + first + second + 12., y, third, height],
        "Bunting",
        bunting,
    ) {
        settings.twists = if bunting {
            settings.twists.with(Twists::BUNTING, false)
        } else {
            settings
                .twists
                .with(Twists::NOBODY_DIES | Twists::BUNTING, true)
        };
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
                    .is_some_and(|value| value.contains("Move the mouse to aim."))
        }));
        assert!(nodes.iter().any(|(_, node)| {
            node.role() == Role::Button && node.label() == Some("Firing range")
        }));
    }

    #[test]
    fn old_settings_keep_the_standard_reticle_and_comfort_preferences_round_trip() {
        let mut settings: Settings =
            serde_json::from_str(r#"{"shake":0.8,"speed_fov":true}"#).unwrap();
        assert!(settings.accessibility.reticle == ReticleStyle::Standard);
        assert!(!settings.accessibility.reduce_motion);
        assert!(!settings.accessibility.reduce_flashes);
        settings.accessibility.reticle = ReticleStyle::Dot;
        settings.accessibility.reduce_motion = true;
        settings.accessibility.reduce_flashes = true;
        let restored: Settings =
            serde_json::from_slice(&serde_json::to_vec(&settings).unwrap()).unwrap();
        assert!(restored.accessibility.reticle == ReticleStyle::Dot);
        assert!(restored.accessibility.reduce_motion);
        assert!(restored.accessibility.reduce_flashes);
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
            let anchors = arena.pads().map(|(_, at)| plot * course_uv(at.x, at.z));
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
        let cards = [0, 1, 2].map(|i| egui::Id::new(("card", i)));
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
        assert_eq!(keys(0, None, &[up]), ((2, false), 0));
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
            let lens = glam::Mat4::perspective_rh(fov.to_radians(), width / height, 0.055, 950.);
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
        use crate::controls::{KEYS, PRIMARY_FIRE};
        let mut settings = Settings::default();
        let [peck, mount, swap] = combat_tips(&settings);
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
        settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
        let [peck, mount, swap] = combat_tips(&settings);
        assert_eq!(peck.control, "Right click");
        assert!(peck.detail.contains("Laser Eyes selected"));
        assert_eq!(mount.control, "G");
        assert_eq!(swap.control, "Hold G");
        assert_eq!(remount_prompt(&settings, true, false), "G  ·  Mount");

        keys[6] = "";
        keys[PRIMARY_FIRE] = "";
        settings.bindings = serde_json::from_value(serde_json::json!(keys)).unwrap();
        let [peck, mount, swap] = combat_tips(&settings);
        assert_eq!(peck.control, "Bind Peck in Controls");
        assert_eq!(mount.control, "Bind Jump or Use in Controls");
        assert_eq!(swap.control, "Bind Use in Controls");

        settings.controller_active = true;
        let [peck, mount, swap] = combat_tips(&settings);
        assert_eq!(peck.control, "RB");
        assert!(peck.detail.contains("RT also pecks"));
        assert_eq!(mount.control, "A or X");
        assert_eq!(swap.control, "Hold X");
        assert_eq!(remount_prompt(&settings, true, false), "A  ·  Jump on");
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

        let rules = peck_session::Balance::current();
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
    fn on_foot_map_keeps_the_jockey_and_mount_clear_of_the_edges() {
        let map = Rect::from_min_size(Pos2::ZERO, vec2(140., 222.) * 0.63);
        for x in [-68., -35., 0., 35., 68.] {
            for z in [-109., -55., 0., 55., 109.] {
                let rider = course_uv(x, z);
                for bx in [-68., -10., x, 10., 68.] {
                    for bz in [-109., -10., z, 10., 109.] {
                        let bird = course_uv(bx, bz);
                        let crop = companion_map_crop(rider, bird);
                        let project = egui::emath::RectTransform::from_to(crop, map);
                        for point in [rider, bird] {
                            assert!(map.shrink(8.).contains(project * point));
                        }
                    }
                }
            }
        }
        let rider = course_uv(1., 0.);
        assert_eq!(companion_map_crop(rider, course_uv(1., 1.)).center(), rider);
        assert_eq!(
            companion_map_crop(rider, course_uv(10., 10.)).center(),
            rider
        );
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
                    .contains(project * course_uv(point.x, point.z))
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
}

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
    for (path, width, height, shot) in shots.iter_mut() {
        let (width, height) = (*width, *height);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(width as f32, height as f32));
        if shot.page == Page::Garage {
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
        let mut run = |ctx: &egui::Context| paint_page(ctx, screen, shot, &blank);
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
                        // The arena sky colour stands in for the world behind the card.
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.67,
                            g: 0.79,
                            b: 0.79,
                            a: 1.,
                        }),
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
    let (mut replay_path, mut address) = (String::new(), String::new());
    ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        },
        |ui| {
            paint(
                ui,
                Menu {
                    prior_course_best: CourseBest::default(),
                    missed_gate: false,
                    spring_cue: None,
                    rooms: &[],
                    page: shot.page,
                    pending_scene: None,
                    replay_path: &mut replay_path,
                    can_drop_recordings: false,
                    world_visible: true,
                    recommended_graphics: GraphicsPreset::Medium,
                    audio_available: true,
                    textures_loading: false,
                    grid_ticks: 0,
                    connection_stalled: false,
                    matrix: glam::Mat4::IDENTITY,
                    target_markers: &[],
                    viewpoint: Default::default(),
                    captions: &[],
                    first_person: false,
                    camera_notice_left: 0.,
                    aim: glam::Vec3::Z,
                    frame: shot.frame,
                    companion: None,
                    circuit_crop: FULL_COURSE_MAP,
                    crest: blank.id(),
                    plans: [blank.id(); 3],
                    menu_art: blank,
                    portraits: blank.id(),
                    status: "",
                    binding: None,
                    binding_note: None,
                    pad_connected: false,
                    pickup_label: None,
                    invite: None,
                    lan_role: None,
                    lobby: None,
                    lobby_rider: None,
                    searching: false,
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
                    saved_replays: &[],
                    replay_scan: false,
                    replay_available: true,
                    replay: None,
                    scoreboard: false,
                    scores: shot.scores,
                    kills: shot.kills,
                    roster: shot.scores,
                    started: Some(0),
                    address: &mut address,
                    settings: &mut shot.settings,
                },
            );
        },
    )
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
    let mut summary = MatchSummary::new(frame.arena.map, frame.id, scores, log.records(), 36.4)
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
fn the_mode_selector_is_a_keyboard_radio_pair_on_the_skirmish_page_only() {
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
