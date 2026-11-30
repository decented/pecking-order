use egui::{Align2, Color32, FontFamily, FontId, Pos2, Rect, Stroke, TextureId, Ui, pos2, vec2};
use peck_session::{FRAG_LIMIT, GATES, MATCH_TICKS, ScoreEntry, Snapshot};
pub const PAPER: Color32 = Color32::from_rgb(250, 240, 213);
pub const INK: Color32 = Color32::from_rgb(23, 34, 39);
const ORANGE: Color32 = Color32::from_rgb(255, 150, 83);
const MINT: Color32 = Color32::from_rgb(110, 237, 206);
#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Lap,
    Cup,
    SkirmishSelect,
    HostSelect,
    Intro,
    Replay,
    Garage,
    Advanced,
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
    CupCard,
    Heat,
    Fullscreen,
    SelectSkirmish,
    SelectHost,
    Replay,
    ReplayToggle,
    ReplayNext,
    ReplayRewind,
    ReplaySpeed,
    ReplayCamera,
    RideCamera,
    Garage,
    Advanced,
    Controls,
    Bind(usize),
    Practice,
    Bots,
    Host,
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
#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Settings {
    pub cup: crate::cup::Cup,
    pub matches: u32,
    pub wins: u32,
    pub frags: u32,
    pub best_lap: u32,
    pub ride_camera: RideCamera,
    pub best_splits: Option<[u32; 7]>,
    pub fullscreen: bool,
    pub seen_opening: bool,
    pub hardware_preset: bool,
    pub outlines: bool,
    pub shake: f32,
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
    pub music: f32,
    pub ambience: f32,
    pub voice: f32,
    pub bindings: crate::controls::Bindings,
    pub difficulty: u8,
    pub volume: f32,
    pub sensitivity: f32,
    pub fov: f32,
    pub bots: u8,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            cup: Default::default(),
            matches: 0,
            wins: 0,
            frags: 0,
            best_lap: 0,
            ride_camera: RideCamera::default(),
            best_splits: None,
            fullscreen: false,
            seen_opening: false,
            hardware_preset: true,
            outlines: true,
            shake: 0.25,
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
            music: 0.32,
            ambience: 0.45,
            voice: 0.5,
            bindings: Default::default(),
            difficulty: 1,
            volume: 0.55,
            sensitivity: 1.,
            fov: 78.,
            bots: 7,
        }
    }
}
impl Settings {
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
        self.bindings.label(i)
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
        let r = self.rect(x, y, w, 41.);
        let resp = self
            .ui
            .interact(r, egui::Id::new(label), egui::Sense::click());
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
        resp.clicked()
    }
}
pub struct Menu<'a> {
    pub rooms: &'a [peck_session::LanRoom],
    pub page: Page,
    pub matrix: glam::Mat4,
    pub aim: glam::Vec3,
    pub frame: Option<&'a Snapshot>,
    pub crest: TextureId,
    pub plans: [TextureId; 3],
    pub poster: TextureId,
    pub portraits: TextureId,
    pub status: &'a str,
    pub binding: Option<usize>,
    pub pickup_label: Option<&'a str>,
    pub invite: Option<&'a (String, String)>,
    pub guest: bool,
    pub searching: bool,
    pub debug: Option<String>,
    pub frag_tick: Option<u32>,
    pub heat: bool,
    pub from_cup: bool,
    pub replay_available: bool,
    pub replay: Option<crate::viewer::Controls>,
    pub scoreboard: bool,
    pub scores: &'a [peck_session::ScoreEntry],
    pub started: Option<u32>,
    pub address: &'a mut String,
    pub settings: &'a mut Settings,
}
pub fn paint(ui: &mut Ui, m: Menu<'_>) -> Option<Choice> {
    let screen = ui.max_rect();
    let scale = (screen.height() / 680.)
        .min(screen.width() / 900.)
        .clamp(0.53, 1.7);
    let mut p = Panel {
        ui,
        origin: screen.min,
        scale,
    };
    let panel = |p: &Panel, x, y, w, h| {
        p.ui.painter().rect_filled(
            p.rect(x, y, w, h),
            2.,
            Color32::from_rgba_unmultiplied(20, 30, 35, 224),
        );
    };
    if m.page == Page::Replay {
        use crate::viewer::Transport;
        let replay = m.replay?;
        let state = replay.state;
        let follow = m.frame.map(|s| {
            &crate::garage::COUNCIL[peck_session::Appearance::unpack(s.own.livery).rider].name
        });
        let seconds = replay.tick / 60;
        let y = screen.height() / scale - 138.;
        panel(&p, 20., y - 6., 493., 121.);
        let status = if replay.seeking {
            "Rewinding"
        } else {
            match state {
                Transport::Playing => "Replay",
                Transport::Paused => "Paused",
                Transport::Finished => "Finish",
            }
        };
        p.text(
            32.,
            y - 1.,
            19.,
            &format!(
                "{status}   {}:{:02}   ·   {}",
                seconds / 60,
                seconds % 60,
                follow.map_or("Waiting for riders", String::as_str)
            ),
            PAPER,
            true,
        );
        let toggle = match state {
            Transport::Playing => "Pause",
            Transport::Paused => "Play",
            Transport::Finished => "Watch again",
        };
        if chip(&mut p, [32., y + 32., 125., 32.], toggle, false) {
            return Some(Choice::ReplayToggle);
        }
        if replay.can_switch && chip(&mut p, [165., y + 32., 139., 32.], "Next rider", false) {
            return Some(Choice::ReplayNext);
        }
        let (exit, back) = if m.from_cup {
            ("Return to Cup", Choice::CupCard)
        } else {
            ("Main menu", Choice::Home)
        };
        if chip(&mut p, [315., y + 32., 174., 32.], exit, false) {
            return Some(back);
        }
        if chip(&mut p, [32., y + 72., 125., 30.], "Back 5 s", false) {
            return Some(Choice::ReplayRewind);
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
            return Some(Choice::ReplaySpeed);
        }
        if chip(
            &mut p,
            [315., y + 72., 174., 30.],
            if replay.chase {
                "Camera   Chase"
            } else {
                "Camera   Saddle"
            },
            replay.chase,
        ) {
            return Some(Choice::ReplayCamera);
        }
        return None;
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
        if p.button(42., h - 60., 238., "Skip opening   [Space]", false) {
            return Some(Choice::Home);
        }
        return None;
    }
    if m.page == Page::Play {
        let s = m.frame?;
        if !s.practice {
            if s.own.hp > 0 {
                mark_rivals(&p, screen, s, m.matrix, m.aim);
            }
            for (i, (item, point)) in s.arena.map.pads().iter().enumerate() {
                let timer = s.arena.timers[i];
                let marker = *point + glam::Vec3::Y * 1.65;
                let power_weapon = item.weapon() == Some(peck_session::Weapon::Zap);
                if (timer == 0 && !power_weapon)
                    || s.own.pos.distance_squared(marker)
                        > if power_weapon { 52. * 52. } else { 36. * 36. }
                    || s.arena.map.occluded(s.own.eye(), marker)
                {
                    continue;
                }
                let pos = m.matrix * crate::scene::graphics(marker).extend(1.);
                if pos.w <= 0. || pos.x.abs() > pos.w * 0.91 || pos.y.abs() > pos.w * 0.86 {
                    continue;
                }
                let xy = screen.center()
                    + vec2(
                        pos.x / pos.w * screen.width(),
                        -pos.y / pos.w * screen.height(),
                    ) * 0.5;
                let label = if timer == 0 {
                    "ZAP READY".to_owned()
                } else {
                    format!(
                        "{}  {}s",
                        item.weapon().map_or("SEED POUCH", |v| v.label()),
                        timer.div_ceil(60)
                    )
                };
                let bg = Rect::from_center_size(xy, vec2(100., 19.) * scale);
                p.ui.painter().rect_filled(bg, 2., INK);
                p.ui.painter().text(
                    xy,
                    Align2::CENTER_CENTER,
                    label,
                    FontId::proportional(12. * scale),
                    PAPER,
                );
            }
        }
        let w = screen.width() / scale;
        let h = screen.height() / scale;
        if s.practice {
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
            let seconds = match_seconds(s.tick, m.started, m.heat);
            let show_invite = seconds.is_none() && !m.guest;
            panel(&p, 20., 17., 244., if show_invite { 107. } else { 84. });
            let closing = seconds.is_some_and(|n| n <= 10);
            p.text(
                32.,
                23.,
                14.,
                if closing {
                    "FINAL SECONDS"
                } else {
                    s.arena.map.title()
                },
                if closing { ORANGE } else { MINT },
                false,
            );
            if let Some(seconds) = seconds {
                let score = if m.heat {
                    format!("{} FRAGS", s.own.score)
                } else {
                    format!("{} / {FRAG_LIMIT} frags", s.own.score)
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
                let (line, point) = race_position(m.scores, s.id, s.own.score);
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
        }
        if m.heat && s.tick < 360 {
            panel(&p, w / 2. - 176., 18., 352., 53.);
            p.text(
                w / 2. - 164.,
                22.,
                18.,
                &format!(
                    "CUP HEAT {}   /   {}",
                    m.settings.cup.stage() % 3 + 1,
                    s.arena.map.title()
                ),
                MINT,
                true,
            );
            p.text(
                w / 2. - 164.,
                46.,
                15.,
                crate::cup::LINES[m.settings.cup.stage() % 3],
                PAPER,
                false,
            );
        }
        if m.heat && s.tick >= 360 && !m.scoreboard {
            let total = m.settings.cup.live_total(s.own.score);
            let x = w * 0.5 - 147.;
            panel(&p, x, 18., 294., 49.);
            p.text(
                x + 12.,
                21.,
                17.,
                &format!("CUP  {total}     /     {}", crate::cup::Cup::target(total)),
                PAPER,
                true,
            );
            let track = p.rect(x + 12., 49., 270., 5.);
            p.ui.painter()
                .rect_filled(track, 1., Color32::from_gray(84));
            let width = track.width() * f32::from(total.min(15)) / 15.;
            p.ui.painter().rect_filled(
                Rect::from_min_size(track.min, vec2(width, track.height())),
                1.,
                MINT,
            );
            for score in [3., 8.] {
                let marker = track.left() + track.width() * score / 15.;
                p.ui.painter().line_segment(
                    [
                        pos2(marker, track.top() - 2. * scale),
                        pos2(marker, track.bottom() + 2. * scale),
                    ],
                    Stroke::new(1.5 * scale, PAPER),
                );
            }
        }
        if !s.practice {
            let own = peck_session::Appearance::unpack(s.own.livery);
            let u = (own.rider % 8) as f32 / 8.;
            let v = (own.rider / 8) as f32 / 4.;
            panel(&p, 20., 104., 163., 32.);
            p.ui.painter().image(
                m.portraits,
                p.rect(22., 106., 28., 28.),
                Rect::from_min_max(pos2(u, v), pos2(u + 0.125, v + 0.25)),
                Color32::WHITE,
            );
            p.text(
                58.,
                107.,
                19.,
                &crate::garage::COUNCIL[own.rider].name,
                PAPER,
                true,
            );
            if m.debug.is_none() {
                circuit_map(&p, w, s, m.plans[s.arena.map as usize]);
            }
        }
        if s.practice {
            let elapsed = if s.trial.start == 0 {
                0
            } else {
                s.tick - s.trial.start
            };
            let (x, z, _) = GATES[s.trial.gate as usize];
            let gate = glam::Vec3::new(x, 0., z);
            let waypoint = s.trial.waypoint(s.own.pos);
            let (at, guide) = waypoint.unwrap_or((gate, "GATE"));
            let delta = at - s.own.pos;
            let bearing = delta.x.atan2(delta.z) - f32::from(s.own.yaw) / 10430.378;
            panel(&p, w * 0.5 - 115., 17., 230., 30.);
            p.text(
                w * 0.5 - 106.,
                20.,
                17.,
                &format!(
                    "{guide}  ·  {:.0} m {}",
                    delta.x.hypot(delta.z),
                    compass_word(bearing)
                ),
                MINT,
                true,
            );
            let b = if m.settings.best_lap > 0 {
                format!("   BEST {:.2}", m.settings.best_lap as f32 / 60.)
            } else {
                String::new()
            };
            panel(&p, 20., 87., 333., 57.);
            let s_keys = &m.settings;
            let help = match s.trial.gate {
                0 => format!(
                    "Hold {} to run and {} to hop.",
                    s_keys.key(0),
                    s_keys.key(4)
                ),
                1 => format!(
                    "Jump, hold {} or {} and turn that way.",
                    s_keys.key(2),
                    s_keys.key(3)
                ),
                2 if waypoint.is_some() => "Follow the amber markers up the west ramp.".into(),
                2 => "Strafe into the striped bank as you descend.".into(),
                3 => "Strafe, turn and jump through the gate.".into(),
                4 => format!("Press {} again in the air over the bridge.", s_keys.key(4)),
                5 => "Aim the egg launcher at your feet and fire.".into(),
                _ => format!("Hold {} while moving across the finish.", s_keys.key(5)),
            };
            let near_gate = s.own.pos.with_y(0.).distance_squared(gate) < 18.;
            let prior = s.trial.gate.checked_sub(1).map(usize::from);
            let split = prior.and_then(|i| s.trial.splits.map(|times| (i, times[i])));
            if near_gate && s.trial.start > 0 {
                let message = [
                    "Hop through while airborne",
                    "Turn toward your held strafe in the air",
                    "Keep strafe held against the steep face",
                    "Strafe and turn as you take off",
                    "Flap above the bridge",
                    "Blast off here with the egg launcher",
                    "Hold slide while moving",
                ][usize::from(s.trial.gate)];
                panel(&p, 20., 151., 333., 29.);
                p.text(31., 154., 16., message, ORANGE, true);
            } else if let Some((i, at)) = split
                && elapsed.saturating_sub(at) < 150
            {
                let diff = m.settings.best_splits.map_or(String::new(), |best| {
                    format!("   {:+.2} s vs best", (at as f32 - best[i] as f32) / 60.)
                });
                panel(&p, 20., 151., 333., 29.);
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
        p.text(32., h - 82., 13., "SPEED", MINT, true);
        let power = if let Some(speed) = armed.projectile_speed() {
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
                f32::from(peck_session::Weapon::charge_ticks(s.own.laser_power())) / 60.
            )
        } else if kit.foot_ticks > 0 {
            "ON FOOT".into()
        } else {
            format!("LASER  {} DMG", s.own.laser_damage())
        };
        p.text(85., h - 82., 13., &power, ORANGE, true);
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
            for (low, high, shade) in [
                (0., 8., PAPER),
                (8., 20., MINT),
                (20., peck_session::MAX_RIDE_SPEED, ORANGE),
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
            format!(
                "{}   /   {} rounds",
                armed.label(),
                kit.slots[(kit.selected - 1) as usize].ammo
            )
        } else if kit.foot_ticks > 0 {
            "SLINGSHOT   /   15 DMG".into()
        } else {
            "LASER EYES".into()
        };
        if !s.practice {
            let loadout = format!(
                "{} {}    {} {}    {} {}",
                m.settings.key(12),
                if kit.foot_ticks > 0 { "SLING" } else { "LASER" },
                m.settings.key(13),
                if kit.slots[0].ammo > 0 {
                    kit.slots[0].weapon.label()
                } else {
                    "—"
                },
                m.settings.key(14),
                if kit.slots[1].ammo > 0 {
                    kit.slots[1].weapon.label()
                } else {
                    "—"
                }
            );
            let loadout_text =
                p.ui.painter()
                    .layout_no_wrap(loadout, FontId::proportional(14. * scale), PAPER);
            let pos = p.xy(w - 22., h - 137.) - vec2(loadout_text.size().x, 0.);
            p.ui.painter().rect_filled(
                Rect::from_min_size(pos, loadout_text.size()).expand2(vec2(4., 2.) * scale),
                2.,
                INK,
            );
            p.ui.painter().galley(pos, loadout_text, PAPER);
            if kit.foot_ticks > 0 && s.own.hp > 0 {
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
                panel(&p, 20., h - 154., 248., 58.);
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
            let prompt = if let Some(collected) = m.pickup_label {
                Some(collected.to_owned())
            } else if let Some((i, _)) = s
                .arena
                .map
                .pads()
                .iter()
                .enumerate()
                .filter(|(_, (_, pos))| pos.distance_squared(s.own.pos) < 25.)
                .min_by_key(|(_, (_, pos))| (pos.distance_squared(s.own.pos) * 100.) as u32)
            {
                let t = s.arena.timers[i];
                let item = s.arena.map.pads()[i].0;
                let name = item.weapon().map_or("Seed pouch", |w| w.name());
                let action = if t > 0 {
                    format!("Returns in {} s", t.div_ceil(60))
                } else if let Some(weapon) = item.weapon() {
                    if let Some(slot) = kit.slots.iter().find(|s| s.weapon == weapon) {
                        if slot.ammo == weapon.ammo() {
                            "Ammo full".into()
                        } else {
                            "Ride through to refill".into()
                        }
                    } else if kit
                        .slots
                        .iter()
                        .any(|s| s.weapon == peck_session::Weapon::Laser)
                    {
                        "Ride through to equip".into()
                    } else {
                        let old = kit.slots[usize::from(kit.selected.saturating_sub(1))].weapon;
                        format!("[{}] Swap {}", m.settings.key(6), old.name())
                    }
                } else if s.own.hp == 100 {
                    "Health full".into()
                } else {
                    format!("Ride through for +{} HP", (100 - s.own.hp).min(25))
                };
                Some(format!("{name}   ·   {action}"))
            } else {
                None
            };
            if let Some(text) = prompt {
                let galley =
                    p.ui.painter()
                        .layout_no_wrap(text, FontId::proportional(15. * scale), PAPER);
                let rect = Rect::from_center_size(p.xy(w * 0.5, h - 74.), galley.size());
                p.ui.painter()
                    .rect_filled(rect.expand2(vec2(9., 4.) * scale), 3., INK);
                p.ui.painter().galley(rect.min, galley, PAPER);
            }
        }
        panel(&p, w - 254., h - 115., 234., 95.);
        let left = w - 241.;
        p.text(left, h - 111., 14., &weapon, PAPER, true);
        let (label, level, color) = match armed {
            peck_session::Weapon::Laser if s.own.overheat > 0 => (
                format!("COOLING  {:.1} s", f32::from(s.own.overheat) / 60.),
                f32::from(s.own.overheat) / 90.,
                ORANGE,
            ),
            peck_session::Weapon::Laser => ("HEAT".into(), s.own.heat / 100., ORANGE),
            peck_session::Weapon::Zap if kit.charge > 0 => (
                "CHARGING".into(),
                f32::from(kit.charge)
                    / f32::from(peck_session::Weapon::charge_ticks(s.own.laser_power())),
                MINT,
            ),
            _ if s.own.recharge > 0 => (
                format!("READY IN  {:.1} s", f32::from(s.own.recharge) / 60.),
                1. - f32::from(s.own.recharge) / f32::from(kit.last_weapon.refire_ticks()),
                ORANGE,
            ),
            _ => ("READY".into(), 1., MINT),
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
        let vitality = if s.own.hp <= 30 { ORANGE } else { MINT };
        p.text(left, h - 64., 24., &format!("{} HP", s.own.hp), PAPER, true);
        meter(
            w - 145.,
            h - 51.,
            110.,
            9.,
            f32::from(s.own.hp) / 100.,
            vitality,
        );
        let centre = if m.settings.ride_camera == RideCamera::Saddle {
            screen.center()
        } else {
            let eye = s.own.eye();
            let wall = s.arena.sight_limit(eye, m.aim, 140.);
            let distance = s
                .others
                .iter()
                .filter(|r| r.hp > 0 && r.id != s.id)
                .filter_map(|r| r.sight_intersection(eye, m.aim))
                .fold(wall, f32::min);
            let clip = m.matrix * crate::scene::graphics(eye + m.aim * distance).extend(1.);
            if clip.w > 0. {
                screen.center()
                    + vec2(
                        clip.x / clip.w * screen.width(),
                        -clip.y / clip.w * screen.height(),
                    ) * 0.5
            } else {
                screen.center()
            }
        };
        for dir in [vec2(1., 0.), vec2(-1., 0.), vec2(0., 1.), vec2(0., -1.)] {
            p.ui.painter().line_segment(
                [centre + dir * 4., centre + dir * 9.],
                Stroke::new(3.5_f32, INK),
            );
            p.ui.painter().line_segment(
                [centre + dir * 4., centre + dir * 9.],
                Stroke::new(1.5_f32, PAPER),
            );
        }
        if s.own.hurt_tick > 0 && s.tick.saturating_sub(s.own.hurt_tick) < 18 {
            let fade = 1. - s.tick.saturating_sub(s.own.hurt_tick) as f32 / 18.;
            let angle = f32::from(s.own.hurt_bearing.wrapping_sub(s.own.yaw)) / 10430.378;
            let radial = vec2(angle.sin(), -angle.cos());
            let across = vec2(-radial.y, radial.x);
            let cue = centre + radial * 47. * scale;
            let points = vec![
                cue - across * 11. * scale - radial * 4. * scale,
                cue,
                cue + across * 11. * scale - radial * 4. * scale,
            ];
            p.ui.painter().add(egui::Shape::line(
                points.clone(),
                Stroke::new(4. * scale, INK.gamma_multiply(fade)),
            ));
            p.ui.painter().add(egui::Shape::line(
                points,
                Stroke::new(2.3 * scale, ORANGE.gamma_multiply(fade)),
            ));
        }
        if s.own.confirmed_hit > 0 && s.tick.saturating_sub(s.own.confirmed_hit) < 13 {
            let t = s.tick.saturating_sub(s.own.confirmed_hit) as f32 / 13.;
            for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
                let line = [
                    centre + d * (6. + 3. * t) * scale,
                    centre + d * (12. + 3. * t) * scale,
                ];
                p.ui.painter()
                    .line_segment(line, Stroke::new(3.8 * scale, INK.gamma_multiply(1. - t)));
                p.ui.painter()
                    .line_segment(line, Stroke::new(2. * scale, PAPER.gamma_multiply(1. - t)));
            }
        }
        if let Some(tick) = m.frag_tick
            && s.tick >= tick
            && s.tick - tick < 75
            && !s.practice
        {
            let t = s.tick - tick;
            let ink = Color32::from_rgb(255, 211, 134);
            if t < 18 {
                for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
                    p.ui.painter().line_segment(
                        [centre + d * 6., centre + d * 12.],
                        Stroke::new(2.2_f32, ink),
                    );
                }
            }
            let label =
                Rect::from_center_size(centre + vec2(0., 35. * p.scale), vec2(87., 22.) * p.scale);
            p.ui.painter().rect_filled(label, 2., INK);
            p.ui.painter().text(
                label.center(),
                Align2::CENTER_CENTER,
                "FRAG  +1",
                FontId::proportional(14. * p.scale),
                ink,
            );
        }
        if s.own.dead > 0 {
            let x = w * 0.5 - 150.;
            let y = h * 0.30;
            panel(&p, x, y, 300., 78.);
            let cause = s
                .own
                .attacker_rider
                .and_then(|index| crate::garage::COUNCIL.get(usize::from(index)))
                .map_or_else(
                    || format!("Eliminated by {}", s.own.hit_by.name()),
                    |killer| format!("{}  ·  {}", killer.name, s.own.hit_by.name()),
                );
            p.text(x + 12., y + 7., 15., &cause, ORANGE, false);
            p.text(
                x + 12.,
                y + 29.,
                29.,
                &format!("Back on the grid in {:.1} s", f32::from(s.own.dead) / 60.),
                PAPER,
                true,
            );
        }
        if let Some(net) = m.debug {
            panel(&p, w - 444., 18., 424., 26.);
            p.text(w - 435., 23., 12., &net, PAPER, false);
        }
        if m.scoreboard {
            standings_board(
                &p,
                w / 2. - 157.,
                95.,
                (((h - 199.) / 22.) as usize).max(2),
                m.scores,
                s.id,
                "MATCH STANDINGS",
            );
        }
        return None;
    }
    let h = screen.height() / scale;
    let base = ((h - 640.) * 0.5).max(0.);
    if m.page == Page::Cup {
        return cup_card(&mut p, screen, base, m);
    }
    if m.page == Page::Home {
        return race_program(&mut p, screen, base, m);
    }
    if matches!(m.page, Page::SkirmishSelect | Page::HostSelect) {
        return arena_menu(&mut p, screen, base, m);
    }
    if m.page == Page::Garage {
        return garage_menu(&mut p, screen, base, m);
    }
    let width = 470.;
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
                Page::Garage => "RIDER GARAGE",
                Page::Advanced => "RACE SETUP",
                Page::Controls => "CONTROLS",
                Page::Pause => "PAUSED",
                Page::Settings => "SETTINGS",
                Page::Join => "LAN ROOMS",
                Page::Waiting => "LAN LOBBY",
                Page::Results if m.heat => "HEAT COMPLETE",
                Page::Results => "FINISH LINE",
                _ => "",
            };
            p.text(40., base + 72., 56., heading, PAPER, true);
            match other {
                Page::Pause => {
                    if p.fullscreen_button(screen, m.settings) {
                        return Some(Choice::Fullscreen);
                    }
                    for (j, (label, act)) in [
                        ("Resume", Choice::Resume),
                        ("Settings", Choice::Settings),
                        (
                            if m.heat || m.from_cup {
                                "Return to Cup"
                            } else {
                                "Main menu"
                            },
                            if m.heat || m.from_cup {
                                Choice::CupCard
                            } else {
                                Choice::Home
                            },
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        if p.button(40., base + 185. + j as f32 * 52., bw, label, j == 0) {
                            return Some(act);
                        }
                    }
                    if p.button(
                        40.,
                        base + 338.,
                        bw,
                        &format!("Camera   {}    [F5]", m.settings.ride_camera.label()),
                        false,
                    ) {
                        return Some(Choice::RideCamera);
                    }
                    p.text(40., base + 386., 19., "RIDER CONTROLS", MINT, true);
                    for (k, line) in [
                        format!(
                            "{} {} {} {}  •  Move and strafe",
                            m.settings.key(0),
                            m.settings.key(2),
                            m.settings.key(1),
                            m.settings.key(3)
                        ),
                        "Mouse  •  Aim       Left click  •  Fire".into(),
                        format!(
                            "{}  •  Hop / flap       {}  •  Slide",
                            m.settings.key(4),
                            m.settings.key(5)
                        ),
                        format!(
                            "Aim down and fire an egg       {}  •  Retry course",
                            m.settings.key(9)
                        ),
                        format!(
                            "{} / {} / {}  •  Equip      {}  •  Peck      {}  •  Use / mount",
                            m.settings.key(12),
                            m.settings.key(13),
                            m.settings.key(14),
                            m.settings.key(7),
                            m.settings.key(6)
                        ),
                        format!("{}  •  Standings       F3  •  Network", m.settings.key(15)),
                    ]
                    .iter()
                    .enumerate()
                    {
                        p.text(40., base + 415. + k as f32 * 22., 16., line, PAPER, false);
                    }
                    if let Some((address, invite)) = m.invite {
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
                        if p.button(40., base + 551., bw, label, false) {
                            ctx.copy_text(invite.clone());
                            ctx.data_mut(|d| d.insert_temp(id, now));
                        }
                        p.text(40., base + 598., 14., address, MINT, false);
                    }
                }
                Page::Advanced => {
                    let rect = p.rect(35., base + 150., 325., 448.);
                    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
                    egui::ScrollArea::vertical()
                        .max_height(rect.height())
                        .show(&mut body, |u| {
                            let s = &mut *m.settings;
                            u.label("Graphics preset");
                            if u.button("Ultra low").clicked() {
                                s.texture = 0;
                                s.detail = 0;
                                s.effects = 0;
                                s.shadows = 0;
                                s.scale = 0.52;
                                s.dynamic = false;
                            }
                            u.horizontal(|u| {
                                u.label("Window");
                                u.selectable_value(&mut s.output, 1, "720p");
                                u.selectable_value(&mut s.output, 2, "1080p");
                            });
                            u.horizontal(|u| {
                                for (i, name) in ["Low", "Medium", "High"].iter().enumerate() {
                                    if u.button(*name).clicked() {
                                        let v = i as u8;
                                        s.texture = v;
                                        s.shadows = v;
                                        s.detail = v;
                                        s.effects = v;
                                        s.scale = [0.8, 0.9, 1.][i];
                                    }
                                }
                            });
                            u.add(
                                egui::Slider::new(&mut s.scale, 0.4..=1.).text("3D render scale"),
                            );
                            u.checkbox(&mut s.dynamic, "Dynamic resolution");
                            u.add(
                                egui::Slider::new(&mut s.minimum, 0.4..=1.).text("Minimum scale"),
                            );
                            u.add(
                                egui::Slider::new(&mut s.target, 30..=144)
                                    .text("Dynamic target fps"),
                            );
                            u.add(egui::Slider::new(&mut s.cap, 30..=240).text("Frame cap"));
                            for (v, name) in [
                                (&mut s.texture, "Texture detail"),
                                (&mut s.shadows, "Shadows / lights"),
                                (&mut s.detail, "Models / scenery"),
                                (&mut s.effects, "Feathers / sparks"),
                            ] {
                                u.add(egui::Slider::new(v, 0..=2).text(name));
                            }
                            u.add(egui::Slider::new(&mut s.shake, 0.0..=1.).text("Camera shake"));
                            u.checkbox(&mut s.outlines, "Ink outlines");
                            u.checkbox(&mut s.invert_y, "Invert vertical aim");
                            u.checkbox(&mut s.speed_fov, "Widen field of view at speed");
                            u.add(
                                egui::Slider::new(&mut s.difficulty, 0..=2).text("Bot difficulty"),
                            );
                            for (v, name) in [
                                (&mut s.music, "Music"),
                                (&mut s.ambience, "Wind / crowd"),
                                (&mut s.voice, "Race calls"),
                            ] {
                                u.add(egui::Slider::new(v, 0.0..=1.).text(name));
                            }
                        });
                    if p.button(40., base + 606., bw, "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                }
                Page::Controls => {
                    let hint = if m.binding.is_some() {
                        "Press a key to assign it. Esc cancels."
                    } else {
                        "Select a binding to change it."
                    };
                    p.text(40., base + 143., 16., hint, MINT, false);
                    for (i, (action, _)) in crate::controls::KEYS.iter().enumerate() {
                        let y = base + 176. + i as f32 * 24.;
                        let rect = p.rect(40., y, 346., 23.);
                        let response = p.ui.interact(
                            rect,
                            egui::Id::new(("binding", i)),
                            egui::Sense::click(),
                        );
                        let selected = m.binding == Some(i);
                        let focus = selected || response.has_focus() || response.hovered();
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
                                "Press a key…"
                            } else {
                                m.settings.key(i)
                            },
                            if focus { INK } else { MINT },
                            true,
                        );
                        if response.clicked() {
                            return Some(Choice::Bind(i));
                        }
                    }
                    if p.button(40., base + 575., bw, "Back to settings", true) {
                        return Some(Choice::Settings);
                    }
                }
                Page::Settings => {
                    if p.fullscreen_button(screen, m.settings) {
                        return Some(Choice::Fullscreen);
                    }
                    let sliders = [
                        ("Field of view", &mut m.settings.fov, 55., 105.),
                        ("Mouse sensitivity", &mut m.settings.sensitivity, 0.2, 3.),
                        ("Sound level", &mut m.settings.volume, 0., 1.),
                    ];
                    for (k, (name, value, min, max)) in sliders.into_iter().enumerate() {
                        let y = base + 175. + k as f32 * 66.;
                        p.text(40., y, 15., name, MINT, false);
                        p.ui.put(
                            p.rect(40., y + 21., 305., 25.),
                            egui::Slider::new(value, min..=max),
                        );
                    }
                    p.text(40., base + 373., 15., "Skirmish bots", MINT, false);
                    p.ui.put(
                        p.rect(40., base + 394., 305., 25.),
                        egui::Slider::new(&mut m.settings.bots, 1..=15),
                    );
                    if p.button(40., base + 426., bw, "Graphics and audio", false) {
                        return Some(Choice::Advanced);
                    }
                    if p.button(40., base + 473., bw, "Controls", false) {
                        return Some(Choice::Controls);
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
                        "Get an invite from the host’s pause menu.",
                        PAPER,
                        false,
                    );
                    p.ui.put(
                        p.rect(40., base + 373., 330., 34.),
                        egui::TextEdit::singleline(m.address)
                            .hint_text("Paste address and access token"),
                    );
                    if p.button(40., base + 431., bw, "Join with invite", true) {
                        return Some(Choice::Address);
                    }
                    if p.button(40., base + 549., bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                }
                Page::Waiting => {
                    p.text(
                        40.,
                        base + 168.,
                        18.,
                        "Connecting to the room…",
                        MINT,
                        false,
                    );
                    if p.button(40., base + 324., bw, "Cancel", false) {
                        return Some(if m.guest {
                            Choice::Browse
                        } else {
                            Choice::Home
                        });
                    }
                }
                Page::Lap => {
                    let s = m.frame?;
                    p.text(40., base + 168., 24., "Seven gates cleared", MINT, true);
                    p.text(
                        40.,
                        base + 213.,
                        50.,
                        &format!("{:.2} s", s.trial.best as f32 / 60.),
                        PAPER,
                        true,
                    );
                    p.text(
                        40.,
                        base + 279.,
                        18.,
                        &format!("Personal best    {:.2} s", m.settings.best_lap as f32 / 60.),
                        PAPER,
                        false,
                    );
                    if let Some(times) = s.trial.splits {
                        let x = screen.width() / scale - 282.;
                        p.ui.painter()
                            .rect_filled(p.rect(x, base + 132., 260., 313.), 3., INK);
                        p.text(x + 14., base + 145., 21., "SECTOR TIMES", MINT, true);
                        let mut previous = 0;
                        for (i, time) in times.iter().enumerate() {
                            let y = base + 185. + i as f32 * 34.;
                            p.text(x + 14., y, 16., GATES[i].2, PAPER, true);
                            p.text(
                                x + 179.,
                                y,
                                16.,
                                &format!("{:.2} s", time.saturating_sub(previous) as f32 / 60.),
                                PAPER,
                                false,
                            );
                            previous = *time;
                        }
                    }
                    if p.button(40., base + 338., bw, "Enter the Cup programme", true) {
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
                    let cup = &m.settings.cup;
                    let stage = cup.stage();
                    if let Some(last) = stage.checked_sub(1).and_then(|i| cup.heats[i]) {
                        p.text(
                            40.,
                            base + 167.,
                            24.,
                            peck_session::ArenaId::ALL[stage - 1].title(),
                            MINT,
                            true,
                        );
                        p.text(
                            40.,
                            base + 213.,
                            53.,
                            &format!("{} FRAGS", last.frags),
                            PAPER,
                            true,
                        );
                        if let Some(standing) = last.standing {
                            p.text(41., base + 192., 16., &standing.label(), PAPER, false);
                        }
                        p.text(
                            41.,
                            base + 266.,
                            18.,
                            &format!(
                                "Peak speed  {:.1} m/s     Cup total  {}",
                                f32::from(last.peak_tenths) * 0.1,
                                cup.total()
                            ),
                            PAPER,
                            false,
                        );
                    }
                    let outcome = if stage == 3 {
                        format!(
                            "{}   /   Personal best  {}",
                            cup.medal(),
                            cup.best.unwrap_or_default()
                        )
                    } else {
                        cup.next_target()
                    };
                    p.text(41., base + 309., 17., &outcome, MINT, true);
                    if let Some(s) = m.frame {
                        standings_board(
                            &p,
                            screen.width() / scale - 339.,
                            base + 128.,
                            8,
                            m.scores,
                            s.id,
                            "HEAT STANDINGS",
                        );
                    }
                    if p.button(
                        40.,
                        base + 338.,
                        bw,
                        if stage == 3 {
                            "See Cup results"
                        } else {
                            "Next heat"
                        },
                        true,
                    ) {
                        return Some(if stage == 3 {
                            Choice::CupCard
                        } else {
                            Choice::Heat
                        });
                    }
                    if p.button(40., base + 397., bw, "Cup programme", false) {
                        return Some(Choice::CupCard);
                    }
                    if p.button(40., base + 454., bw, "Watch this heat", false) {
                        return Some(Choice::Replay);
                    }
                }
                Page::Results => {
                    if let Some(s) = m.frame
                        && let Some(own) = m.scores.iter().find(|row| row.id == s.id)
                    {
                        let standing = crate::cup::Standing::in_field(
                            s.id,
                            own.frags,
                            m.scores.iter().copied(),
                        );
                        let lead = m.scores[0];
                        let joint_lead =
                            m.scores.get(1).is_some_and(|next| next.frags == lead.frags);
                        let headline = if standing.won() {
                            "You won the match".into()
                        } else if joint_lead && standing.place == 1 {
                            "You tied for first".into()
                        } else if joint_lead {
                            "Joint first place".into()
                        } else {
                            format!(
                                "{} wins",
                                crate::garage::COUNCIL[usize::from(lead.rider)].name
                            )
                        };
                        p.text(40., base + 169., 29., &headline, MINT, true);
                        p.text(
                            40.,
                            base + 224.,
                            19.,
                            &format!("{}   ·   {} frags", standing.label(), own.frags),
                            PAPER,
                            false,
                        );
                        let left = screen.width() / scale - 339.;
                        standings_board(
                            &p,
                            left,
                            base + 128.,
                            (((h - base - 229.) / 22.) as usize).max(2),
                            m.scores,
                            s.id,
                            "FINAL STANDINGS",
                        );
                    }
                    let (again, action) = if m.replay_available {
                        ("Play again", Choice::Rematch)
                    } else {
                        ("Find another room", Choice::Browse)
                    };
                    if p.button(40., base + 338., bw, again, true) {
                        return Some(action);
                    }
                    if m.replay_available
                        && p.button(40., base + 454., bw, "Watch race replay", false)
                    {
                        return Some(Choice::Replay);
                    }
                    if p.button(40., base + 397., bw, "Main menu", false) {
                        return Some(Choice::Home);
                    }
                }
                _ => {}
            }
        }
    }
    if !m.status.is_empty() {
        let r = p.rect(38., h - 65., width - 70., 58.);
        let painter = p.ui.painter().with_clip_rect(r);
        let message = painter.layout(
            m.status.to_owned(),
            FontId::proportional(13. * scale),
            MINT,
            r.width(),
        );
        painter.galley(r.min, message, MINT);
    }
    None
}

/// The main menu is laid out as a printed race programme. Keep every control in
/// screen space so the print can be cropped independently on narrow displays.
fn race_program(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    let stock = Color32::from_rgb(239, 223, 184);
    let carbon = Color32::from_rgb(35, 44, 40);
    let red = Color32::from_rgb(164, 56, 34);
    let green = Color32::from_rgb(49, 95, 86);
    let rule = Color32::from_rgb(160, 151, 122);
    let left = p.xy(390., 0.).x;
    p.ui.painter().rect_filled(screen, 0., stock);
    let art = Rect::from_min_max(pos2(left, screen.top()), screen.max);
    let aspect = art.width() / art.height();
    let source_aspect = 1536. / 1024.;
    let half = vec2(
        (aspect / source_aspect).min(1.),
        (source_aspect / aspect).min(1.),
    ) * 0.5;
    let center = pos2(0.5, 0.50 + (1. - 2. * half.y) * 0.22);
    p.ui.painter().image(
        m.poster,
        art,
        Rect::from_min_max(center - half, center + half),
        Color32::WHITE,
    );
    if p.fullscreen_button(screen, m.settings) {
        return Some(Choice::Fullscreen);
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
    let stage = m.settings.cup.stage();
    let label = match stage {
        0 => "Enter the Salt Flats Cup",
        3 => "Your Cup results",
        _ => "Continue the Salt Flats Cup",
    };
    if p.button(40., base + 230., 309., label, true) {
        return Some(Choice::CupCard);
    }
    p.text(
        41.,
        base + 278.,
        14.,
        &match stage {
            0 => "SOLO  /  THREE 90-SECOND HEATS".to_owned(),
            3 => format!(
                "{}  /  {} CUP FRAGS",
                m.settings.cup.medal().to_uppercase(),
                m.settings.cup.total()
            ),
            _ => format!(
                "NEXT  /  HEAT {}  /  {}",
                stage + 1,
                m.settings.cup.next_map().title()
            ),
        },
        green,
        true,
    );
    let entries = [
        ("Arena skirmish", Choice::SelectSkirmish),
        ("Movement course", Choice::Practice),
        ("Rider garage", Choice::Garage),
        ("Host LAN match", Choice::SelectHost),
        ("Join LAN match", Choice::Browse),
        ("Settings", Choice::Settings),
        ("Quit", Choice::Quit),
    ];
    for (i, (label, choice)) in entries.into_iter().enumerate() {
        let y = base + 305. + i as f32 * 48.;
        let row = |x: f32, w: f32, title: &str, primary: bool| {
            let rect = p.rect(x, y, w, 40.);
            let action =
                p.ui.interact(rect, egui::Id::new(title), egui::Sense::click());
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
                y + 3.,
                24.,
                title,
                if active { stock } else { carbon },
                true,
            );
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
            action.clicked()
        };
        if choice == Choice::Quit && m.replay_available && row(156., 193., "Watch last race", false)
        {
            return Some(Choice::Replay);
        }
        if row(
            40.,
            if choice == Choice::Quit { 101. } else { 309. },
            label,
            false,
        ) {
            return Some(choice);
        }
    }
    if !m.status.is_empty() {
        p.text(40., base + 633., 13., m.status, red, false);
    }
    None
}

#[derive(Clone, Default)]
struct GarageShelf {
    mount: bool,
    kit: bool,
    saved: bool,
    hex: [String; 2],
    page: usize,
    search: String,
}

fn chip(p: &mut Panel<'_>, bounds: [f32; 4], label: &str, active: bool) -> bool {
    let [x, y, w, h] = bounds;
    let rect = p.rect(x, y, w, h);
    let response = p.ui.interact(
        rect,
        egui::Id::new(("garage", label, x.to_bits(), y.to_bits())),
        egui::Sense::click(),
    );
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
    response.clicked()
}

fn hex_colour([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn garage_menu(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    use crate::garage::{BREEDS, COATS, COUNCIL, TACK};
    use peck_session::Appearance;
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
            !shelf.saved && shelf.mount == mount && shelf.kit == kit,
        ) {
            shelf.saved = false;
            shelf.mount = mount;
            shelf.kit = kit;
            m.settings.inspection = if kit {
                Inspection::Bird
            } else {
                Inspection::Full
            };
        }
    }
    if shelf.saved {
        p.text(28., base + 145., 22., "Saved looks", INK, true);
        for (index, slot) in m.settings.saved_looks.iter_mut().enumerate() {
            let y = base + 187. + index as f32 * 97.;
            let name = slot.map_or_else(
                || "Empty".into(),
                |code| {
                    let a = Appearance::unpack(code);
                    format!("{}  /  {}", COUNCIL[a.rider].name, BREEDS[a.breed])
                },
            );
            p.text(28., y, 19., &format!("{}   {name}", index + 1), INK, true);
            if let Some(code) = *slot {
                if chip(
                    p,
                    [28., y + 30., 124., 33.],
                    "Wear look",
                    gear.pack() == code,
                ) {
                    gear = Appearance::unpack(code);
                    shelf.search.clear();
                    shelf.page = gear.rider / 8;
                    shelf.hex =
                        [gear.coat_rgb, gear.trim_rgb].map(|c| c.map_or(String::new(), hex_colour));
                }
                if gear.pack() != code && chip(p, [162., y + 30., 144., 33.], "Replace look", false)
                {
                    *slot = Some(gear.pack());
                }
            } else if chip(p, [28., y + 30., 167., 33.], "Store current look", false) {
                *slot = Some(gear.pack());
            }
        }
    } else if !shelf.mount {
        let search = p.rect(28., base + 140., 397., 31.);
        let edit = egui::TextEdit::singleline(&mut shelf.search)
            .hint_text("Find a rider…")
            .font(egui::TextStyle::Body)
            .margin(egui::Margin::symmetric(9, 5));
        if p.ui.put(search, edit).changed() {
            shelf.page = 0;
        }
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
                if custom.is_some() {
                    "Custom"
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
            if p.ui.put(p.rect(246., y - 5., 113., 27.), entry).changed() {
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
            let rect = p.rect(367., y - 5., 58., 27.);
            p.ui.scope_builder(
                egui::UiBuilder::new()
                    .id_salt(("paint", idx))
                    .max_rect(rect),
                |ui| {
                    ui.spacing_mut().interact_size = rect.size();
                    if ui
                        .color_edit_button_srgb(&mut colour)
                        .on_hover_text("Mix a custom colour")
                        .changed()
                    {
                        *hex = hex_colour(colour);
                        *custom = Some(colour);
                        *which = 0;
                    }
                },
            );
            let digits = hex.strip_prefix('#').unwrap_or(hex);
            if !hex.is_empty()
                && (digits.len() != 6 || !digits.bytes().all(|c| c.is_ascii_hexdigit()))
            {
                p.text(
                    28.,
                    y + 71.,
                    13.,
                    "Use six hex digits, e.g. #398E98. Previous paint is on the bird.",
                    INK,
                    false,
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
        [302., base + 510., 123., 33.],
        "Saved looks",
        shelf.saved,
    ) {
        shelf.saved = !shelf.saved;
        m.settings.inspection = Inspection::Full;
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

fn match_seconds(tick: u32, started: Option<u32>, heat: bool) -> Option<u32> {
    if heat {
        Some(crate::cup::HEAT_TICKS.saturating_sub(tick).div_ceil(60))
    } else {
        started.map(|start| {
            MATCH_TICKS
                .saturating_sub(tick.saturating_sub(start))
                .div_ceil(60)
        })
    }
}

// The local snapshot and the reliable score table can arrive on different frames.
fn race_position(scores: &[ScoreEntry], id: u64, own: i16) -> (String, bool) {
    let Some(rival) = scores.iter().find(|e| e.id != id) else {
        return ("Waiting for a rival".into(), false);
    };
    let point = own.max(rival.frags) >= FRAG_LIMIT - 1;
    let name = &crate::garage::COUNCIL[usize::from(rival.rider)].name;
    let label = match own.cmp(&rival.frags) {
        std::cmp::Ordering::Greater if point => "Match point · you".into(),
        std::cmp::Ordering::Greater => format!("You lead by {}", own - rival.frags),
        std::cmp::Ordering::Equal if point => "Joint match point".into(),
        std::cmp::Ordering::Equal if own == 0 => format!("Level on 0 · {} riders", scores.len()),
        std::cmp::Ordering::Equal => format!("Joint lead · {own} frags"),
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

fn standings_board(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[peck_session::ScoreEntry],
    rider: u64,
    title: &str,
) {
    let rows = scores.len().min(capacity);
    let own = scores.iter().position(|entry| entry.id == rider);
    p.ui.painter()
        .rect_filled(p.rect(left, top, 314., 58. + rows as f32 * 22.), 2., INK);
    p.text(left + 16., top + 9., 24., title, MINT, true);
    for line in 0..rows {
        let index = if line + 1 == rows {
            own.filter(|index| *index >= rows).unwrap_or(line)
        } else {
            line
        };
        let entry = scores[index];
        let y = top + 50. + line as f32 * 22.;
        let ink = if entry.id == rider { MINT } else { PAPER };
        let name = &crate::garage::COUNCIL[usize::from(entry.rider)].name;
        p.text(
            left + 18.,
            y,
            15.,
            &(scores.partition_point(|r| r.frags > entry.frags) + 1).to_string(),
            ink,
            false,
        );
        p.text(
            left + 58.,
            y,
            15.,
            &format!("{}{}", name, if entry.id == rider { "  (you)" } else { "" }),
            ink,
            false,
        );
        p.text(left + 267., y, 15., &entry.frags.to_string(), ink, true);
    }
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

/// Mark only living rivals in front of the rider and with a clear sightline.
fn mark_rivals(p: &Panel<'_>, screen: Rect, s: &Snapshot, vp: glam::Mat4, direction: glam::Vec3) {
    let wall = s.arena.sight_limit(s.own.eye(), direction, 64.);
    let mut aimed = None;
    for rival in &s.others {
        let pos = rival.position();
        let range = pos.distance(s.own.pos);
        if rival.hp == 0 || range > 64. {
            continue;
        }
        let height = if rival.motion.crouched() {
            1.18
        } else if rival.mounted {
            2.0
        } else {
            1.52
        };
        let head = pos + glam::Vec3::Y * height;
        let clip = vp * crate::scene::graphics(head).extend(1.);
        if clip.w <= 0.
            || clip.x.abs() > clip.w * 0.96
            || clip.y.abs() > clip.w * 0.90
            || s.arena.map.occluded(s.own.eye(), head)
        {
            continue;
        }
        let at = screen.center()
            + vec2(
                clip.x / clip.w * screen.width(),
                -clip.y / clip.w * screen.height(),
            ) * 0.5;
        let pin = at - vec2(0., 6. * p.scale);
        let size = p.scale * if range < 24. { 3.5 } else { 2.8 };
        let painter = p.ui.painter();
        let chevron = vec![pin + vec2(-size, -size), pin, pin + vec2(size, -size)];
        painter.add(egui::Shape::line(
            chevron.clone(),
            Stroke::new(3.7 * p.scale, INK),
        ));
        painter.add(egui::Shape::line(
            chevron,
            Stroke::new(1.8 * p.scale, ORANGE),
        ));
        if let Some(distance) = rival.sight_intersection(s.own.eye(), direction)
            && distance < wall
            && aimed.is_none_or(|(best, _, _)| distance < best)
        {
            aimed = Some((distance, pin, rival));
        }
    }
    if let Some((_, pin, rival)) = aimed {
        let name = rider_name(s, rival.id);
        let label =
            p.ui.painter()
                .layout_no_wrap(name, FontId::proportional(12. * p.scale), PAPER);
        let at = pin - vec2(label.size().x * 0.5, label.size().y + 11. * p.scale);
        let plate = Rect::from_min_size(at, label.size()).expand2(vec2(4., 1.) * p.scale);
        p.ui.painter().rect_filled(plate, 2., INK);
        p.ui.painter().galley(at, label, PAPER);
        let health = Rect::from_min_size(
            plate.left_bottom(),
            vec2(plate.width() * f32::from(rival.hp) / 100., 2. * p.scale),
        );
        p.ui.painter().rect_filled(health, 0., ORANGE);
    }
}

fn circuit_map(p: &Panel<'_>, width: f32, s: &Snapshot, plan: TextureId) {
    let centre = p.xy(width - 73., 91.);
    let plot = |x: f32, z: f32| centre + vec2(x, -z) * 0.63 * p.scale;
    let map = Rect::from_min_max(plot(-70., 111.), plot(70., -111.));
    let painter = p.ui.painter();
    painter.rect_filled(map.expand(3. * p.scale), 3., INK);
    painter.image(
        plan,
        map,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    for (i, (item, point)) in s.arena.map.pads().iter().enumerate() {
        let at = plot(point.x, point.z);
        let delta = 2.3 * p.scale;
        let shade = if s.arena.timers[i] > 0 {
            Color32::from_gray(95)
        } else {
            PAPER
        };
        if *item == peck_session::Item::Health {
            for axis in [vec2(delta, 0.), vec2(0., delta)] {
                painter.line_segment([at - axis, at + axis], Stroke::new(1.3 * p.scale, shade));
            }
        } else {
            let shape =
                [vec2(0., -1.), vec2(1., 0.), vec2(0., 1.), vec2(-1., 0.)].map(|d| at + d * delta);
            let fill = if *item == peck_session::Item::Zap && s.arena.timers[i] == 0 {
                Color32::from_rgb(214, 167, 255)
            } else {
                shade
            };
            painter.add(egui::Shape::convex_polygon(
                shape.to_vec(),
                fill,
                Stroke::new(0.6 * p.scale, INK),
            ));
        }
    }
    for rider in &s.others {
        let pos = peck_session::unpack(rider.xyz);
        if rider.hp > 0 && pos.distance_squared(s.own.pos) < 60. * 60. {
            p.ui.painter()
                .circle_filled(plot(pos.x, pos.z), 2.6 * p.scale, ORANGE);
        }
    }
    let here = plot(s.own.pos.x, s.own.pos.z);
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
}

fn rider_name(s: &Snapshot, id: u64) -> String {
    let code = if s.id == id {
        Some(s.own.livery)
    } else {
        s.others.iter().find(|r| r.id == id).map(|r| r.livery)
    };
    code.map(|l| {
        crate::garage::COUNCIL[peck_session::Appearance::unpack(l).rider]
            .name
            .clone()
    })
    .unwrap_or_else(|| format!("Rider {id}"))
}

fn cup_card(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    let cup = &m.settings.cup;
    let stage = cup.stage();
    p.ui.painter()
        .rect_filled(p.rect(0., 0., 415., screen.height() / p.scale), 0., PAPER);
    p.text(
        28.,
        base + 20.,
        16.,
        "SOLO   /   THREE-ARENA SERIES",
        INK,
        false,
    );
    p.text(25., base + 47., 51., "SALT FLATS CUP", INK, true);
    p.text(
        28.,
        base + 121.,
        18.,
        "Ride for 90 seconds. Every frag counts.",
        INK,
        true,
    );
    p.text(
        28.,
        base + 149.,
        15.,
        "Bronze   3 frags        Silver   8        Gold   15",
        INK,
        false,
    );
    for (i, arena) in peck_session::ArenaId::ALL.into_iter().enumerate() {
        let y = base + 201. + i as f32 * 74.;
        let selected = i == stage;
        let rect = p.rect(28., y, 357., 66.);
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
        p.text(40., y + 3., 26., arena.title(), ink, true);
        let sub = match cup.heats[i] {
            Some(h) => format!(
                "{}    /    {} frags    /    {:.1} m/s",
                h.standing.map_or_else(|| "Finished".into(), |v| v.label()),
                h.frags,
                f32::from(h.peak_tenths) * 0.1
            ),
            None => format!(
                "Heat {}    /    {} {} bots",
                i + 1,
                crate::cup::FIELD[i],
                if i == 0 { "rookie" } else { "club" }
            ),
        };
        p.text(
            41.,
            y + 40.,
            15.,
            &sub,
            if selected { MINT } else { INK },
            false,
        );
    }
    if stage == 3 {
        p.text(
            28.,
            base + 434.,
            24.,
            &format!("{}   /   {} frags", cup.medal(), cup.total()),
            INK,
            true,
        );
    } else {
        p.text(28., base + 434., 17., crate::cup::LINES[stage], INK, true);
    }
    let summary = match cup.best {
        Some(best) => format!("Cup total  {}     /     Personal best  {best}", cup.total()),
        None if stage > 0 => format!("{} cup frags    /    {}", cup.total(), cup.next_target()),
        _ => "Progress saves after each heat.".into(),
    };
    p.text(28., base + 470., 16., &summary, INK, false);
    if m.settings.matches > 0 {
        p.text(
            28.,
            base + 491.,
            14.,
            &format!(
                "Career   {} starts   /   {} wins   /   {} frags",
                m.settings.matches, m.settings.wins, m.settings.frags
            ),
            INK,
            false,
        );
    }
    let start = if stage == 3 {
        "Run a new Cup".to_owned()
    } else {
        format!("Start heat {}   /   {}", stage + 1, cup.next_map().title())
    };
    if p.button(28., base + 516., 357., &start, true) {
        return Some(Choice::Heat);
    }
    if chip(p, [28., base + 574., 125., 34.], "Warm-up", false) {
        return Some(Choice::Practice);
    }
    if chip(p, [157., base + 574., 121., 34.], "Rider garage", false) {
        return Some(Choice::Garage);
    }
    if chip(p, [282., base + 574., 103., 34.], "Back", false) {
        return Some(Choice::Home);
    }
    None
}

fn arena_menu(p: &mut Panel<'_>, screen: Rect, base: f32, m: Menu<'_>) -> Option<Choice> {
    use peck_session::ArenaId;
    let left = p.rect(0., 0., 391., screen.height() / p.scale);
    p.ui.painter().rect_filled(left, 0., PAPER);
    p.text(
        28.,
        base + 16.,
        15.,
        if m.page == Page::HostSelect {
            "HOST LAN MATCH"
        } else {
            "ARENA SKIRMISH"
        },
        INK,
        false,
    );
    p.text(25., base + 48., 48., "CHOOSE ARENA", INK, true);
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
        let hot = arena == m.settings.map;
        let rect = p.rect(27., y, 336., 70.);
        let response =
            p.ui.interact(rect, egui::Id::new(("arena-card", i)), egui::Sense::click());
        if response.clicked() {
            m.settings.map = arena;
        }
        let bg = if hot {
            INK
        } else if response.hovered() || response.has_focus() {
            Color32::WHITE
        } else {
            Color32::from_rgb(226, 213, 188)
        };
        p.ui.painter().rect_filled(rect, 2., bg);
        if hot {
            p.ui.painter()
                .rect_filled(p.rect(27., y, 5., 70.), 0., ORANGE);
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
    let index = ArenaId::ALL
        .iter()
        .position(|id| *id == m.settings.map)
        .unwrap_or(0);
    p.text(28., base + 402., 16., crate::cup::LINES[index], INK, true);
    if m.page == Page::SkirmishSelect {
        p.text(28., base + 435., 16., "Opponents", INK, true);
        p.ui.put(
            p.rect(131., base + 432., 227., 28.),
            egui::Slider::new(&mut m.settings.bots, 1..=15),
        );
        p.text(28., base + 481., 16., "Bot skill", INK, true);
        for (i, label) in ["Rookie", "Club", "Pro"].into_iter().enumerate() {
            if chip(
                p,
                [116. + i as f32 * 84., base + 473., 79., 33.],
                label,
                m.settings.difficulty == i as u8,
            ) {
                m.settings.difficulty = i as u8;
            }
        }
    } else {
        p.text(
            28.,
            base + 449.,
            17.,
            "Up to 16 riders on your local network.",
            INK,
            false,
        );
    }
    if p.button(
        28.,
        base + 524.,
        336.,
        if m.page == Page::HostSelect {
            "Open LAN room"
        } else {
            "Start skirmish"
        },
        true,
    ) {
        return Some(if m.page == Page::HostSelect {
            Choice::Host
        } else {
            Choice::Bots
        });
    }
    if chip(p, [28., base + 587., 116., 34.], "Back", false) {
        return Some(Choice::Home);
    }
    None
}

#[cfg(test)]
mod race_hud_tests {
    use super::*;

    #[test]
    fn clocks_and_match_point_follow_the_live_field() {
        assert_eq!(match_seconds(1200, None, false), None);
        assert_eq!(match_seconds(60, Some(0), false), Some(599));
        assert_eq!(match_seconds(1201, Some(1201), false), Some(600));
        assert_eq!(match_seconds(1202, Some(1201), false), Some(600));
        assert_eq!(
            match_seconds(1201 + MATCH_TICKS - 1, Some(1201), false),
            Some(1)
        );
        assert_eq!(
            match_seconds(crate::cup::HEAT_TICKS - 1, Some(1), true),
            Some(1)
        );
        let row = |id, frags| ScoreEntry {
            id,
            frags,
            rider: 2,
        };
        let field = [row(3, 24), row(2, 24), row(1, 19)];
        assert_eq!(
            race_position(&field, 1, 19),
            ("2 rivals on match point".into(), true)
        );
        assert_eq!(
            race_position(&field, 3, 24),
            ("Joint match point".into(), true)
        );
        assert_eq!(
            race_position(&[row(3, 23), row(1, 23)], 1, 24),
            ("Match point · you".into(), true)
        );
        assert_eq!(
            race_position(&[row(1, 6), row(3, 3)], 1, 6),
            ("You lead by 3".into(), false)
        );
    }
}
