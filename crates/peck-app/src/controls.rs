//! Append new actions to preserve their positions in older settings files.
use serde::{Deserialize, Deserializer};

pub const KEYS: [(&str, &str); 21] = [
    ("Run forward", "KeyW"),
    ("Run backward", "KeyS"),
    ("Steer left", "KeyA"),
    ("Steer right", "KeyD"),
    ("Jump / flap / mount", "Space"),
    ("Belly slide", "ControlLeft"),
    ("Use / mount", "KeyF"),
    ("Peck", "KeyQ"),
    ("Cycle weapon", "KeyX"),
    ("Retry course / honk", "KeyR"),
    ("Slide alternate", "KeyC"),
    ("Training blast", "KeyE"),
    ("Starter weapon", "Digit1"),
    ("First pickup", "Digit2"),
    ("Second pickup", "Digit3"),
    ("Show standings", "Tab"),
    ("Fire / charge", "MouseLeft"),
    ("Look around", "AltLeft"),
    ("Recentre view", "KeyV"),
    ("Third pickup", "Digit4"),
    ("Use gadget", "MouseRight"),
];

pub const USE_ACTION: usize = 6;
pub const CYCLE_WEAPON: usize = 8;
pub const PRIMARY_FIRE: usize = 16;
pub const THIRD_PICKUP: usize = 19;
pub const GADGET: usize = 20;
pub(crate) const WEAPON_SLOTS: [usize; 4] = [12, 13, 14, THIRD_PICKUP];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingEdit {
    Listening(usize),
    Conflict { action: usize, other: usize },
}

pub const RUN_FORWARD: usize = 0;
pub const RUN_BACKWARD: usize = 1;
pub const PECK: usize = 7;

/// The sustained actions a rider may set to toggle instead of hold
/// (Accessibility): a press latches them on, the next press lets go.
pub const TOGGLEABLE: [usize; 4] = [
    RUN_FORWARD,
    PRIMARY_FIRE,
    PECK,
    crate::steering::LOOK_AROUND,
];

/// How far forward the pad's steering stick must go to set Cruise, and how
/// far back to brake out of it.
const STICK_CRUISE: f32 = 0.9;
pub(crate) const STICK_BRAKE: f32 = 0.5;

/// The rider's hold-or-toggle choices, read from the settings on each press.
/// The default holds everything, exactly as before toggles existed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Latches {
    /// A bit per entry in [`KEYS`]: that action toggles.
    pub toggles: u32,
    /// Cruise: a tap of Run forward keeps the bird running until Run
    /// backward (a brake), a respawn or an unseat; a second tap doesn't stop it.
    pub cruise: bool,
}

impl Latches {
    fn latching(self, index: usize) -> bool {
        self.toggles & (1 << index) != 0 || (index == RUN_FORWARD && self.cruise)
    }
    /// How the rider works `index`: held, toggled, or (Run forward) cruised.
    pub fn press(self, index: usize) -> Press {
        if index == RUN_FORWARD && self.cruise {
            Press::Cruise
        } else if TOGGLEABLE.contains(&index) && self.toggles & (1 << index) != 0 {
            Press::Toggle
        } else {
            Press::Hold
        }
    }
}

/// One controller player's own settings: player 1's are spread over
/// [`crate::ui::Settings`] ([`crate::ui::Settings::pad_controls`]); each couch
/// guest's are one of these, in their slot of `guest_controls`. They change
/// only how this machine reads the pad: the input sent is the same kind.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PadControls {
    /// The look stick's vertical aim, inverted.
    pub invert_y: bool,
    /// Stick aim sensitivity, 0.2 to 3.
    pub sensitivity: f32,
    /// Aim assist: slowdown and follow on a visible rival.
    pub aim_assist: bool,
    /// This player's stick calibration, layout and rumble strength.
    pub sticks: crate::gamepad::Sticks,
    /// A bit per entry in [`KEYS`] for the actions set to toggle, not hold
    /// (only [`TOGGLEABLE`] count).
    pub toggles: u32,
    /// Cruise: a tap of Run forward keeps running until Run backward.
    pub cruise: bool,
    /// The pad's buttons.
    pub bindings: crate::gamepad::Bindings,
}

impl Default for PadControls {
    fn default() -> Self {
        Self {
            invert_y: false,
            sensitivity: 1.,
            aim_assist: true,
            sticks: Default::default(),
            toggles: 0,
            cruise: false,
            bindings: Default::default(),
        }
    }
}

impl PadControls {
    /// The hold-or-toggle choices this player's presses apply.
    pub fn latches(&self) -> Latches {
        let toggleable = TOGGLEABLE
            .iter()
            .fold(0, |mask, &index| mask | (1 << index));
        Latches {
            toggles: self.toggles & toggleable,
            cruise: self.cruise,
        }
    }
    /// 1 for the standard stick, -1 inverted.
    pub fn pitch_sign(&self) -> f32 {
        if self.invert_y { -1. } else { 1. }
    }
    /// Turn this player's look stick into aim for one tick of `dt`.
    pub fn aim(
        &self,
        assist: &mut crate::aim_assist::Assist,
        look: glam::Vec2,
        (yaw, pitch): (&mut f32, &mut f32),
        targets: &[crate::aim_assist::Target],
        dt: f32,
    ) {
        assist.step(
            look,
            yaw,
            pitch,
            targets,
            crate::gamepad::bounded(self.sensitivity, 0.2, 3., 1.),
            self.pitch_sign() * crate::gamepad::bounded(self.sticks.vertical_scale, 0.25, 2., 1.),
            self.aim_assist,
            dt,
        );
    }
}

/// How a sustained action is worked, for the words that teach it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Hold,
    Toggle,
    /// Run forward with Cruise on: a tap keeps running until Run backward.
    Cruise,
}

/// A press and release may both arrive before the next simulation tick.
/// Advance each action independently so chords still land on the same tick.
///
/// Toggled actions and Cruise latch here, before sampling, so `held` and the
/// sampled bits carry a latched action exactly as if its key were held: the
/// game receives the same input bits either way.
#[derive(Default)]
pub struct RideControls {
    held: u32,
    sampled: u32,
    transitions: [u32; KEYS.len()],
    /// Which latching actions' keys are physically down, so a key's repeat
    /// or release never flips its latch.
    pressed: u32,
    /// The actions held by a latch rather than a key.
    latched: u32,
    /// The pad's Cruise: its steering stick's forward, latched.
    stick_cruise: bool,
    /// The rider last seen: spawn tick and whether down (dead or unseated).
    rider: Option<(u32, bool)>,
}

impl RideControls {
    pub fn held(&self, index: usize) -> bool {
        self.held & (1 << index) != 0
    }
    /// A key or button for `index` went down or up, with the rider's
    /// hold-or-toggle choices applied.
    pub fn press(&mut self, index: usize, pressed: bool, latches: Latches) {
        if !latches.latching(index) {
            if index == RUN_BACKWARD && pressed {
                self.brake();
            }
            self.set(index, pressed);
            return;
        }
        let bit = 1 << index;
        if (self.pressed & bit != 0) == pressed {
            return;
        }
        self.pressed ^= bit;
        if !pressed {
            return;
        }
        let on = (index == RUN_FORWARD && latches.cruise) || !self.held(index);
        self.set(index, on);
        if on {
            self.latched |= bit;
        } else {
            self.latched &= !bit;
        }
    }
    /// Run backward: let go of a latched Run forward and the pad's Cruise.
    pub fn brake(&mut self) {
        if self.latched & (1 << RUN_FORWARD) != 0 {
            // A brake wins even when a Cruise tap is still queued for this tick.
            // Leave unrelated button transitions (jump, fire, etc.) untouched.
            let forward = 1 << RUN_FORWARD;
            self.latched &= !forward;
            self.held &= !forward;
            self.sampled &= !forward;
            self.transitions[RUN_FORWARD] = 0;
        }
        self.stick_cruise = false;
    }
    /// Let go of every latch: a respawn, an unseat or the match's end.
    pub fn unlatch(&mut self) {
        for index in 0..KEYS.len() {
            if self.latched & (1 << index) != 0 {
                self.set(index, false);
            }
        }
        self.latched = 0;
        self.stick_cruise = false;
    }
    /// Watch the rider: going down (killed or unseated), or a fresh spawn
    /// without going down first (a course retry), lets go of the latches.
    /// Getting back on your own bird after an unseat doesn't.
    pub fn observe(&mut self, spawn_tick: u32, down: bool) {
        if let Some((tick, was_down)) = self.rider.replace((spawn_tick, down))
            && ((down && !was_down) || (tick != spawn_tick && !was_down))
        {
            self.unlatch();
        }
    }
    /// The pad's steering stick under Cruise: pushed fully forward it
    /// latches a full run, which holds when the stick comes back to centre
    /// (steering stays on the stick); pulled back it brakes out.
    pub fn cruise_stick(&mut self, drive: glam::Vec2, latches: Latches) -> glam::Vec2 {
        if !latches.cruise {
            self.stick_cruise = false;
            return drive;
        }
        if drive.y <= -STICK_BRAKE {
            self.stick_cruise = false;
        } else if drive.y >= STICK_CRUISE {
            self.stick_cruise = true;
        }
        if self.stick_cruise {
            glam::vec2(drive.x, 1.)
        } else {
            drive
        }
    }
    /// Whether Run forward is latched, by a key or the pad's stick: the
    /// speed gauge shows CRUISE.
    pub fn cruising(&self) -> bool {
        self.stick_cruise || self.latched & (1 << RUN_FORWARD) != 0
    }
    pub fn set(&mut self, index: usize, pressed: bool) {
        if self.held(index) != pressed {
            self.held ^= 1 << index;
            self.transitions[index] += 1;
        }
    }
    pub fn next_tick(&mut self) -> u32 {
        for (index, count) in self.transitions.iter_mut().enumerate() {
            if *count > 0 {
                self.sampled ^= 1 << index;
                *count -= 1;
            }
        }
        self.sampled
    }

    pub fn settle(&mut self) {
        self.sampled = self.held;
        self.transitions.fill(0);
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(transparent)]
pub struct Bindings([String; KEYS.len()]);
impl Default for Bindings {
    fn default() -> Self {
        Self(KEYS.map(|(_, key)| key.to_owned()))
    }
}
impl<'de> Deserialize<'de> for Bindings {
    fn deserialize<D: Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let saved = Vec::<String>::deserialize(de)?;
        let mut keys: [String; KEYS.len()] = Default::default();
        for (i, (_, default)) in KEYS.iter().enumerate() {
            let candidate = saved.get(i).map_or(*default, String::as_str);
            if !reserved(candidate) && !keys[..i].iter().any(|k| k == candidate) {
                keys[i] = candidate.to_owned();
            }
        }
        Ok(Self(keys))
    }
}
pub fn reserved(key: &str) -> bool {
    matches!(key, "Escape" | "F3" | "F5" | "F11")
}
impl Bindings {
    pub fn action(&self, key: &str) -> Option<usize> {
        self.0
            .iter()
            .position(|binding| !binding.is_empty() && binding == key)
    }
    pub fn raw(&self, i: usize) -> &str {
        &self.0[i]
    }
    pub fn label(&self, i: usize) -> &str {
        match self.raw(i) {
            "" => "Unbound",
            "MouseLeft" => "Left click",
            "MouseRight" => "Right click",
            "MouseMiddle" => "Middle click",
            "MouseBack" => "Mouse back",
            "MouseForward" => "Mouse forward",
            "ControlLeft" => "Left Ctrl",
            "ControlRight" => "Right Ctrl",
            "ShiftLeft" => "Left Shift",
            "ShiftRight" => "Right Shift",
            "AltLeft" => "Left Alt",
            "AltRight" => "Right Alt",
            "ArrowUp" => "Up",
            "ArrowDown" => "Down",
            "ArrowLeft" => "Left",
            "ArrowRight" => "Right",
            k => k
                .strip_prefix("Key")
                .or_else(|| k.strip_prefix("Digit"))
                .unwrap_or(k),
        }
    }
    pub fn assign(&mut self, i: usize, key: String) {
        if let Some(other) = self.0.iter().position(|k| *k == key) {
            self.0.swap(i, other);
        } else {
            self.0[i] = key;
        }
    }
    pub fn clear(&mut self, i: usize) {
        self.0[i].clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_guest_profiles_keep_bindings_and_accessibility_and_drop_retired_fields() {
        let mut expected = PadControls {
            sensitivity: 1.6,
            invert_y: true,
            aim_assist: false,
            cruise: true,
            toggles: 1 << PRIMARY_FIRE,
            ..Default::default()
        };
        expected.bindings.assign(PRIMARY_FIRE, gilrs::Button::South);
        let mut old = serde_json::to_value(&expected).unwrap();
        old.as_object_mut().unwrap().remove("sticks");
        old["steering"] = "LookToSteer".into();
        old["drift"] = "Firm".into();
        let restored: PadControls = serde_json::from_value(old).unwrap();
        assert_eq!(restored, expected);
        let saved = serde_json::to_value(restored).unwrap();
        assert!(saved.get("steering").is_none() && saved.get("drift").is_none());
    }

    #[test]
    fn personal_pitch_scale_respects_inversion_and_leaves_yaw_alone() {
        let turn = |sensitivity, vertical_scale, invert_y| {
            let pad = PadControls {
                sensitivity,
                invert_y,
                sticks: crate::gamepad::Sticks {
                    vertical_scale,
                    ..Default::default()
                },
                ..Default::default()
            };
            let (mut yaw, mut pitch) = (0., 0.);
            pad.aim(
                &mut Default::default(),
                glam::Vec2::splat(0.5),
                (&mut yaw, &mut pitch),
                &[],
                peck_session::DT,
            );
            (yaw, pitch)
        };
        let (yaw, pitch) = turn(1., 1., false);
        assert_eq!(yaw, 1.4 * peck_session::DT);
        assert_eq!(pitch, 0.95 * peck_session::DT);
        assert_eq!(turn(1., 4., true), (yaw, -2. * pitch));
        assert_eq!(turn(2., 0., false), (2. * yaw, 0.5 * pitch));
        assert_eq!(turn(f32::NAN, f32::INFINITY, false), (yaw, pitch));
    }

    #[test]
    fn taps_chords_and_represses_survive_until_sampled() {
        let mut controls = RideControls::default();
        controls.set(4, true);
        controls.set(0, true);
        controls.set(PRIMARY_FIRE, true);
        controls.set(PRIMARY_FIRE, false);
        let jump_and_run = (1 << 4) | 1;
        assert_eq!(controls.next_tick(), jump_and_run | (1 << PRIMARY_FIRE));
        controls.set(4, false);
        controls.set(4, true);
        controls.set(4, true);
        assert_eq!(controls.next_tick(), 1);
        assert_eq!(controls.next_tick(), jump_and_run);
        assert_eq!(controls.next_tick(), jump_and_run);
    }

    fn toggle(index: usize) -> Latches {
        Latches {
            toggles: 1 << index,
            cruise: false,
        }
    }
    fn tap(controls: &mut RideControls, index: usize, latches: Latches) {
        controls.press(index, true, latches);
        controls.press(index, false, latches);
    }
    const FORWARD: u32 = 1 << RUN_FORWARD;

    #[test]
    fn a_toggled_run_forward_holds_until_a_second_press_s_or_a_respawn() {
        let latches = toggle(RUN_FORWARD);
        let mut controls = RideControls::default();
        controls.observe(10, false);
        tap(&mut controls, RUN_FORWARD, latches);
        for _ in 0..600 {
            assert_eq!(controls.next_tick() & FORWARD, FORWARD);
        }
        assert!(controls.cruising());
        // The second press lets go; its key repeats never flip it back.
        controls.press(RUN_FORWARD, true, latches);
        controls.press(RUN_FORWARD, true, latches);
        controls.press(RUN_FORWARD, true, latches);
        assert_eq!(controls.next_tick() & FORWARD, 0);
        controls.press(RUN_FORWARD, false, latches);
        assert_eq!(controls.next_tick() & FORWARD, 0);

        tap(&mut controls, RUN_FORWARD, latches);
        assert_eq!(controls.next_tick() & FORWARD, FORWARD);
        controls.press(RUN_BACKWARD, true, latches);
        let braking = controls.next_tick();
        assert_eq!(braking & FORWARD, 0);
        assert_ne!(braking & (1 << RUN_BACKWARD), 0);
        controls.press(RUN_BACKWARD, false, latches);
        assert_eq!(controls.next_tick(), 0);

        tap(&mut controls, RUN_FORWARD, latches);
        assert_eq!(controls.next_tick() & FORWARD, FORWARD);
        controls.observe(11, false);
        assert_eq!(controls.next_tick() & FORWARD, 0);
        assert!(!controls.cruising());
    }

    #[test]
    fn cruise_keeps_running_through_a_second_tap_and_stops_on_s_death_or_unseat() {
        let cruise = Latches {
            toggles: 0,
            cruise: true,
        };
        let mut controls = RideControls::default();
        controls.observe(5, false);
        tap(&mut controls, RUN_FORWARD, cruise);
        tap(&mut controls, RUN_FORWARD, cruise);
        for _ in 0..600 {
            assert_eq!(controls.next_tick() & FORWARD, FORWARD);
        }
        controls.press(RUN_BACKWARD, true, cruise);
        assert_eq!(controls.next_tick() & FORWARD, 0);
        controls.press(RUN_BACKWARD, false, cruise);
        tap(&mut controls, RUN_FORWARD, cruise);
        assert_eq!(controls.next_tick() & FORWARD, FORWARD);
        // Unseated: let go. Back on the bird (a new spawn tick, from down):
        // stays let go, and a tap latches again.
        controls.observe(5, true);
        assert_eq!(controls.next_tick() & FORWARD, 0);
        tap(&mut controls, RUN_FORWARD, cruise);
        controls.observe(9, false);
        assert_eq!(controls.next_tick() & FORWARD, FORWARD);
    }

    #[test]
    fn the_pad_stick_cruises_steers_and_brakes() {
        let cruise = Latches {
            toggles: 0,
            cruise: true,
        };
        let mut controls = RideControls::default();
        let half = glam::vec2(0., 0.6);
        assert_eq!(controls.cruise_stick(half, cruise), half);
        controls.cruise_stick(glam::vec2(0., 1.), cruise);
        let steer = glam::vec2(-0.7, 0.);
        assert_eq!(controls.cruise_stick(steer, cruise), glam::vec2(-0.7, 1.));
        assert!(controls.cruising());
        let input = ride_input(
            controls.next_tick(),
            controls.cruise_stick(glam::Vec2::ZERO, cruise),
            false,
            Default::default(),
        );
        assert_eq!(input.forward, 127);
        let back = glam::vec2(0., -0.8);
        assert_eq!(controls.cruise_stick(back, cruise), back);
        assert!(!controls.cruising());
        // Without Cruise the stick is untouched.
        let mut plain = RideControls::default();
        assert_eq!(
            plain.cruise_stick(glam::vec2(0., 1.), Latches::default()),
            glam::vec2(0., 1.)
        );
        assert_eq!(
            plain.cruise_stick(glam::Vec2::ZERO, Latches::default()),
            glam::Vec2::ZERO
        );
    }

    /// Ticks of (action, pressed) events and the frame bits sampled after.
    fn run(script: &[&[(usize, bool)]], latches: Latches, plain: bool) -> Vec<u32> {
        let mut controls = RideControls::default();
        script
            .iter()
            .map(|events| {
                for &(index, pressed) in *events {
                    if plain {
                        controls.set(index, pressed);
                    } else {
                        controls.press(index, pressed, latches);
                    }
                }
                controls.next_tick()
            })
            .collect()
    }

    #[test]
    fn toggled_fire_charges_and_releases_like_a_held_press() {
        let f = PRIMARY_FIRE;
        let held: &[&[(usize, bool)]] = &[&[(f, true)], &[], &[], &[], &[(f, false)], &[], &[]];
        let toggled: &[&[(usize, bool)]] = &[
            &[(f, true), (f, false)],
            &[],
            &[],
            &[],
            &[(f, true)],
            &[(f, false)],
            &[],
        ];
        assert_eq!(
            run(toggled, toggle(f), false),
            run(held, Latches::default(), false)
        );
        // Peck and Look around toggle the same way.
        for index in [PECK, crate::steering::LOOK_AROUND] {
            let mut controls = RideControls::default();
            tap(&mut controls, index, toggle(index));
            assert!(controls.held(index));
            assert_ne!(controls.next_tick() & (1 << index), 0);
            tap(&mut controls, index, toggle(index));
            assert!(!controls.held(index));
        }
    }

    #[test]
    fn with_toggles_off_frames_are_byte_identical_to_before() {
        // A recorded ride: run, steer, chord jump and fire, brake, taps
        // inside one tick, key repeats, a peck and a look.
        let script: &[&[(usize, bool)]] = &[
            &[(0, true)],
            &[(0, true), (3, true)],
            &[(4, true), (PRIMARY_FIRE, true)],
            &[(4, false)],
            &[
                (PRIMARY_FIRE, false),
                (PRIMARY_FIRE, true),
                (PRIMARY_FIRE, false),
            ],
            &[(0, false), (1, true)],
            &[(1, false), (0, true), (0, false)],
            &[(7, true), (17, true)],
            &[(7, false)],
            &[(17, false), (3, false), (2, true)],
            &[(2, false)],
            &[],
        ];
        let before = run(script, Latches::default(), true);
        let now = run(script, Latches::default(), false);
        assert_eq!(before, now);
        let frames = |bits: &[u32]| -> Vec<u8> {
            bits.iter()
                .flat_map(|&b| {
                    let input = ride_input(b, glam::Vec2::ZERO, false, Default::default());
                    serde_json::to_vec(&input).unwrap()
                })
                .collect()
        };
        assert_eq!(frames(&before), frames(&now));
        // And watching the rider changes nothing while nothing latches.
        let mut controls = RideControls::default();
        controls.press(0, true, Latches::default());
        controls.observe(1, false);
        controls.observe(2, true);
        controls.observe(3, false);
        assert_eq!(controls.next_tick(), 1);
    }

    #[test]
    fn old_profiles_keep_left_click_and_an_assigned_mouse_button_survives_restart() {
        let old: Vec<_> = KEYS[..16].iter().map(|(_, key)| *key).collect();
        let mut bindings: Bindings = serde_json::from_value(serde_json::json!(old)).unwrap();
        assert_eq!(bindings.action("MouseLeft"), Some(PRIMARY_FIRE));
        bindings.assign(PRIMARY_FIRE, "KeyQ".into());
        assert_eq!(bindings.action("MouseLeft"), Some(7));
        bindings.assign(PRIMARY_FIRE, "MouseRight".into());
        let saved = serde_json::to_string(&bindings).unwrap();
        let restored: Bindings = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.label(PRIMARY_FIRE), "Right click");
        assert_eq!(restored.action("MouseRight"), Some(PRIMARY_FIRE));
    }

    #[test]
    fn clearing_several_actions_preserves_the_other_bindings_on_reload() {
        let mut bindings = Bindings::default();
        bindings.clear(7);
        bindings.clear(9);
        let saved = serde_json::to_vec(&bindings).unwrap();
        let restored: Bindings = serde_json::from_slice(&saved).unwrap();
        assert_eq!(restored.label(7), "Unbound");
        assert_eq!(restored.label(9), "Unbound");
        assert_eq!(restored.action(""), None);
        assert_eq!(restored.action("MouseLeft"), Some(PRIMARY_FIRE));
    }

    #[test]
    fn legacy_choices_win_over_new_defaults_and_swaps_survive_reload() {
        let mut old: Vec<_> = KEYS[..10].iter().map(|(_, k)| *k).collect();
        old[0] = "KeyE";
        let mut b: Bindings = serde_json::from_value(serde_json::json!(old)).unwrap();
        assert_eq!(b.label(0), "E");
        assert_eq!(b.label(11), "Unbound");
        b.assign(0, "Digit1".into());
        assert_eq!(b.label(12), "E");
        let b: Bindings = serde_json::from_slice(&serde_json::to_vec(&b).unwrap()).unwrap();
        assert_eq!(b.label(0), "1");
        assert_eq!(b.label(11), "Unbound");
    }

    #[test]
    fn older_keyboard_settings_gain_digit_four_if_free() {
        let mut saved = Bindings::default().0[..THIRD_PICKUP].to_vec();
        let restored: Bindings = serde_json::from_value(serde_json::json!(saved)).unwrap();
        assert_eq!(restored.action("Digit4"), Some(THIRD_PICKUP));
        assert_eq!(restored.0[..THIRD_PICKUP], saved);

        saved[RUN_FORWARD] = "Digit4".into();
        let restored: Bindings = serde_json::from_value(serde_json::json!(saved)).unwrap();
        assert_eq!(restored.action("Digit4"), Some(RUN_FORWARD));
        assert_eq!(restored.label(THIRD_PICKUP), "Unbound");
    }

    #[test]
    fn older_keyboard_settings_gain_right_click_if_free() {
        let mut saved = Bindings::default().0[..GADGET].to_vec();
        let restored: Bindings = serde_json::from_value(serde_json::json!(saved)).unwrap();
        assert_eq!(restored.action("MouseRight"), Some(GADGET));
        assert_eq!(restored.0[..GADGET], saved);

        saved[PRIMARY_FIRE] = "MouseRight".into();
        let mut restored: Bindings = serde_json::from_value(serde_json::json!(saved)).unwrap();
        assert_eq!(restored.0[..GADGET], saved);
        assert_eq!(restored.label(GADGET), "Unbound");
        restored.assign(GADGET, "KeyG".into());
        let restored: Bindings = serde_json::from_value(serde_json::json!(restored)).unwrap();
        assert_eq!(restored.action("KeyG"), Some(GADGET));
        assert_eq!(restored.action("MouseRight"), Some(PRIMARY_FIRE));
    }

    #[test]
    fn direct_selection_uses_all_four_slots_with_analog_movement() {
        for slot in 1..=4 {
            let mut controls = RideControls::default();
            let binding = Bindings::default();
            let action = binding.action(&format!("Digit{slot}")).unwrap();
            tap(&mut controls, action, Latches::default());
            let actions = controls.next_tick();
            let drive = glam::Vec2::Y;
            let input = ride_input(actions, drive, false, Default::default());
            assert_eq!(input.equipment_slot(), slot);
            assert!(input.analog_movement());
            let carrying = ride_input(actions, drive, true, Default::default());
            assert_eq!(carrying.equipment_slot(), 1);
            assert_eq!(controls.next_tick(), 0);
        }
    }
}

/// One tick of riding input from the held actions (bit per entry in `KEYS`)
/// and the analog steering stick. Aim, livery and anything else come from `base`.
pub fn ride_input(
    actions: u32,
    drive: glam::Vec2,
    carrying: bool,
    base: peck_session::Input,
) -> peck_session::Input {
    use peck_session::{ANALOG_MOVEMENT, CYCLE, EGG_JUMP, FIRE, JUMP, MELEE, SLIDE, USE};
    let bound = |i: usize| actions & (1u32 << i) != 0;
    let axis = |a, b| 127 * (i8::from(bound(a)) - i8::from(bound(b)));
    let buttons = (u8::from(bound(4)) * JUMP)
        | (u8::from(bound(5) || bound(10)) * SLIDE)
        | (u8::from(bound(PRIMARY_FIRE)) * FIRE)
        | (u8::from(bound(11)) * EGG_JUMP)
        | (u8::from(bound(9)) * 16)
        | (u8::from(bound(USE_ACTION)) * USE)
        | (u8::from(bound(7)) * MELEE)
        | (u8::from(bound(CYCLE_WEAPON)) * CYCLE);
    let mut forward = axis(0, 1);
    let mut side = axis(3, 2);
    let analog = forward == 0 && side == 0 && drive != glam::Vec2::ZERO;
    if analog {
        forward = (drive.y * 127.).round() as i8;
        side = (drive.x * 127.).round() as i8;
    }
    let choice = if carrying {
        1
    } else {
        WEAPON_SLOTS
            .into_iter()
            .position(bound)
            .map_or(0, |n| n as u8 + 1)
    };
    peck_session::Input {
        slot: choice | (u8::from(analog) * ANALOG_MOVEMENT),
        forward,
        side,
        buttons: if carrying { buttons & !CYCLE } else { buttons },
        ..base
    }
}
