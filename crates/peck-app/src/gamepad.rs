use crate::controls::{PRIMARY_FIRE, THIRD_PICKUP, USE_ACTION};
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use glam::{Vec2, vec2};

pub struct Pad {
    gilrs: Gilrs,
    /// The pad that drives the main player and the menus.
    active: Option<GamepadId>,
    /// P1's pad can return while spare pads are reserved for missing guests.
    last_primary: Option<GamepadId>,
    /// Pads that belong to extra local players. The main player never takes one.
    guests: Vec<GamepadId>,
    /// The pulse playing on each pad. Dropping an effect stops it.
    rumble: Vec<(GamepadId, gilrs::ff::Effect)>,
}

#[derive(Default)]
pub struct State {
    pub drive: Vec2,
    pub look: Vec2,
    pub buttons: Vec<(Button, bool)>,
    pub changed_device: bool,
    pub sample: Option<StickSample>,
    /// Guest pads that disconnected during this poll, even if already back.
    pub disconnected_guests: Vec<GamepadId>,
    /// Every other connected pad, guest or not, so a free pad can ask to join.
    pub others: Vec<Other>,
}

/// A pad that is not the main player's.
pub struct Other {
    pub id: GamepadId,
    pub sample: StickSample,
    pub drive: Vec2,
    pub look: Vec2,
    pub buttons: Vec<(Button, bool)>,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sticks {
    pub steering_deadzone: f32,
    pub aim_deadzone: f32,
    /// Pitch multiplier applied after stick shaping and assist detection.
    pub vertical_scale: f32,
    /// Exponents on radial travel outside the respective deadzones.
    pub move_response: f32,
    pub aim_response: f32,
    pub swapped: bool,
    /// Rumble strength, 0 (off) to 1.
    pub rumble: f32,
}

impl Default for Sticks {
    fn default() -> Self {
        Self {
            steering_deadzone: 0.18,
            aim_deadzone: 0.16,
            vertical_scale: 1.,
            move_response: 1.,
            aim_response: 1.7,
            swapped: false,
            rumble: 0.7,
        }
    }
}

pub(crate) fn bounded(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

/// Live values reported by the controller, before the game's deadzones.
/// Never store this in a profile or use another seat's sample for tuning.
#[derive(Clone, Copy, Debug, Default)]
pub struct StickSample {
    pub left: Vec2,
    pub right: Vec2,
}

impl State {
    pub fn active_input(&self) -> bool {
        // Moving the reticle very slowly still works. Drift smaller than one
        // half movement unit shouldn't take over keyboard prompts.
        self.drive != Vec2::ZERO
            || self.look.abs().max_element() >= 0.5 / 127.
            || self.buttons.iter().any(|(_, pressed)| *pressed)
    }
}

impl Sticks {
    pub fn names(self) -> (&'static str, &'static str) {
        if self.swapped {
            ("Right stick", "Left stick")
        } else {
            ("Left stick", "Right stick")
        }
    }

    pub(crate) fn apply(self, left: Vec2, right: Vec2) -> (Vec2, Vec2) {
        let (drive, look) = if self.swapped {
            (right, left)
        } else {
            (left, right)
        };
        let drive = stick(
            drive,
            bounded(self.steering_deadzone, 0., 0.5, 0.18),
            bounded(self.move_response, 1., 2.5, 1.),
        );
        // An analog move is quantized to a pair of signed bytes in ride_input.
        // A deflection that sends (0, 0) should behave like a centred stick.
        let drive = if drive.abs().max_element() < 0.5 / 127. {
            Vec2::ZERO
        } else {
            drive
        };
        (
            drive,
            stick(
                look,
                bounded(self.aim_deadzone, 0., 0.5, 0.16),
                bounded(self.aim_response, 1., 2.5, 1.7),
            ),
        )
    }
}

impl Pad {
    pub fn open() -> Option<Self> {
        let gilrs = Gilrs::new().ok()?;
        let active = gilrs.gamepads().next().map(|(id, _)| id);
        Some(Self {
            gilrs,
            active,
            last_primary: active,
            guests: Vec::new(),
            rumble: Vec::new(),
        })
    }

    /// Give a pad to an extra local player. If it was the main player's pad,
    /// the next poll can assign another free pad after all seat changes.
    pub fn claim(&mut self, id: GamepadId) {
        if !self.guests.contains(&id) {
            self.guests.push(id);
        }
        if self.active == Some(id) {
            self.active = None;
        }
        if self.last_primary == Some(id) {
            self.last_primary = None;
        }
    }

    /// Hand a guest's pad back to the pool.
    pub fn release(&mut self, id: GamepadId) {
        self.guests.retain(|&g| g != id);
        self.rumble.retain(|(g, _)| *g != id);
    }

    /// The main player's pad, if one is free for it.
    pub fn active(&self) -> Option<GamepadId> {
        self.active
    }

    /// Play a pulse on the main player's pad.
    pub fn rumble(&mut self, pulse: crate::rumble::Pulse, strength: f32) {
        if let Some(id) = self.active {
            self.rumble_on(id, pulse, strength);
        }
    }

    /// Play a pulse on one pad at the given strength. Pads without motors,
    /// and failures to start one, are silently skipped.
    pub fn rumble_on(&mut self, id: GamepadId, pulse: crate::rumble::Pulse, strength: f32) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks};
        let strength = bounded(strength, 0., 1., 0.);
        if strength <= 0.
            || !self
                .gilrs
                .connected_gamepad(id)
                .is_some_and(|g| g.is_ff_supported())
        {
            return;
        }
        let length = Ticks::from_ms(pulse.ms.max(50));
        let scheduling = Replay {
            play_for: length,
            ..Default::default()
        };
        let magnitude = |level: f32| (level.clamp(0., 1.) * strength * f32::from(u16::MAX)) as u16;
        let mut builder = EffectBuilder::new();
        for kind in [
            BaseEffectType::Strong {
                magnitude: magnitude(pulse.strong),
            },
            BaseEffectType::Weak {
                magnitude: magnitude(pulse.weak),
            },
        ] {
            builder.add_effect(BaseEffect {
                kind,
                scheduling,
                ..Default::default()
            });
        }
        let effect = builder
            .gamepads(&[id])
            .repeat(Repeat::For(length))
            .finish(&mut self.gilrs);
        if let Ok(effect) = effect
            && effect.play().is_ok()
        {
            self.rumble.retain(|(g, _)| *g != id);
            self.rumble.push((id, effect));
        }
    }

    /// Stop the main player's pulse.
    pub fn stop_rumble(&mut self) {
        let active = self.active;
        self.rumble.retain(|(g, _)| Some(*g) != active);
    }

    fn sample(&self, id: GamepadId) -> StickSample {
        let gamepad = self.gilrs.gamepad(id);
        StickSample {
            left: vec2(
                gamepad.value(Axis::LeftStickX),
                gamepad.value(Axis::LeftStickY),
            ),
            right: vec2(
                gamepad.value(Axis::RightStickX),
                gamepad.value(Axis::RightStickY),
            ),
        }
    }

    pub fn poll(&mut self, sticks: Sticks, guest_sticks: impl Fn(GamepadId) -> Sticks) -> State {
        let mut state = State::default();
        let mut other_buttons: Vec<(GamepadId, Button, bool)> = Vec::new();
        while let Some(event) = self.gilrs.next_event() {
            if event.event == EventType::Disconnected {
                self.rumble.retain(|(g, _)| *g != event.id);
                other_buttons.retain(|(id, _, _)| *id != event.id);
                if self.guests.contains(&event.id) {
                    state.disconnected_guests.push(event.id);
                }
                if self.active == Some(event.id) {
                    self.active = None;
                    state.changed_device = true;
                    state.buttons.clear();
                }
            }
            let pressed = match event.event {
                EventType::ButtonPressed(button, _) => (button, true),
                EventType::ButtonReleased(button, _) => (button, false),
                _ => continue,
            };
            if self.active == Some(event.id) {
                state.buttons.push(pressed);
            } else {
                other_buttons.push((event.id, pressed.0, pressed.1));
            }
        }
        let ids: Vec<_> = self.gilrs.gamepads().map(|(id, _)| id).collect();
        if self.active.is_none() {
            self.active = primary_candidate(self.last_primary, &self.guests, &ids);
            state.changed_device |= self.active.is_some();
            if let Some(id) = self.active {
                self.last_primary = Some(id);
                state.buttons.extend(
                    other_buttons
                        .iter()
                        .filter(|(g, _, _)| *g == id)
                        .map(|&(_, b, p)| (b, p)),
                );
            }
        }
        if let Some(id) = self.active
            && self.gilrs.gamepad(id).is_connected()
        {
            let sample = self.sample(id);
            (state.drive, state.look) = sticks.apply(sample.left, sample.right);
            state.sample = Some(sample);
        }
        for id in ids.into_iter().filter(|&id| Some(id) != self.active) {
            let sample = self.sample(id);
            let (drive, look) = guest_sticks(id).apply(sample.left, sample.right);
            state.others.push(Other {
                id,
                sample,
                drive,
                look,
                buttons: other_buttons
                    .iter()
                    .filter(|(g, _, _)| *g == id)
                    .map(|&(_, b, p)| (b, p))
                    .collect(),
            });
        }
        state
    }
}

fn primary_candidate(
    last_primary: Option<GamepadId>,
    guests: &[GamepadId],
    connected: &[GamepadId],
) -> Option<GamepadId> {
    let spare = |id: &GamepadId| !guests.contains(id);
    if let Some(id) = last_primary.filter(|id| spare(id) && connected.contains(id)) {
        return Some(id);
    }
    // Unassigned pads can use Y to reclaim a missing guest seat.
    if guests.iter().any(|id| !connected.contains(id)) {
        return None;
    }
    connected.iter().copied().find(spare)
}

fn stick(value: Vec2, deadzone: f32, response: f32) -> Vec2 {
    let length = value.length();
    if !length.is_finite() || length <= deadzone {
        return Vec2::ZERO;
    }
    let scale = ((length.min(1.) - deadzone) / (1. - deadzone)).powf(response);
    value * (scale / length)
}

pub const ACTIONS: [usize; 15] = [
    PRIMARY_FIRE,
    7,
    4,
    5,
    USE_ACTION,
    crate::controls::CYCLE_WEAPON,
    12,
    13,
    14,
    15,
    11,
    9,
    crate::steering::LOOK_AROUND,
    crate::steering::RECENTRE,
    THIRD_PICKUP,
];
pub const BUTTONS: [Button; 14] = [
    Button::South,
    Button::East,
    Button::West,
    Button::North,
    Button::LeftTrigger,
    Button::RightTrigger,
    Button::LeftTrigger2,
    Button::RightTrigger2,
    Button::DPadLeft,
    Button::DPadUp,
    Button::DPadRight,
    Button::DPadDown,
    Button::LeftThumb,
    Button::Select,
];

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(transparent)]
pub struct Bindings([Option<Button>; ACTIONS.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Self([
            Some(Button::RightTrigger2),
            Some(Button::RightTrigger),
            Some(Button::South),
            Some(Button::East),
            Some(Button::West),
            Some(Button::North),
            Some(Button::DPadLeft),
            Some(Button::DPadUp),
            Some(Button::DPadRight),
            Some(Button::Select),
            Some(Button::LeftTrigger2),
            Some(Button::DPadDown),
            Some(Button::LeftTrigger),
            Some(Button::LeftThumb),
            None,
        ])
    }
}

impl<'de> serde::Deserialize<'de> for Bindings {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let mut buttons: Vec<Option<Button>> = serde::Deserialize::deserialize(de)?;
        let valid = buttons.len() <= ACTIONS.len()
            && buttons.iter().enumerate().all(|(i, &button)| {
                button.is_none_or(|b| BUTTONS.contains(&b) && !buttons[..i].contains(&button))
            });
        if !valid {
            return Ok(Self::default());
        }
        // Fill missing actions from older settings, keeping their saved buttons.
        let defaults = Self::default().0;
        for &default in &defaults[buttons.len()..] {
            let free = default.and_then(|button| {
                std::iter::once(button)
                    .chain(BUTTONS)
                    .find(|&b| !buttons.contains(&Some(b)))
            });
            buttons.push(free);
        }
        Ok(buttons.try_into().map_or_else(|_| Self::default(), Self))
    }
}

impl Bindings {
    pub fn action(&self, button: Button, practice: bool) -> Option<usize> {
        let index = self
            .0
            .iter()
            .position(|&candidate| candidate == Some(button))?;
        let action = ACTIONS[index];
        (practice || !matches!(action, 9 | 11)).then_some(action)
    }

    pub fn button(&self, action: usize) -> Option<Button> {
        ACTIONS
            .iter()
            .position(|&candidate| candidate == action)
            .and_then(|i| self.0[i])
    }

    pub fn assign(&mut self, action: usize, button: Button) {
        if let Some(i) = ACTIONS.iter().position(|&candidate| candidate == action)
            && BUTTONS.contains(&button)
        {
            if let Some(other) = self
                .0
                .iter()
                .position(|&candidate| candidate == Some(button))
            {
                self.0.swap(i, other);
            } else {
                self.0[i] = Some(button);
            }
        }
    }

    /// Bind `action` to `button` as the Controls page's press-to-bind does:
    /// the action that had `button` takes `action`'s old one. Returns that
    /// action, when one moved.
    pub fn press(&mut self, action: usize, button: Button) -> Option<usize> {
        let before = self.action(button, true).filter(|&other| other != action);
        self.assign(action, button);
        before.filter(|_| self.button(action) == Some(button))
    }

    pub fn label(&self, action: usize) -> Option<&'static str> {
        self.button(action).map(button_name)
    }
}

pub fn button_name(button: Button) -> &'static str {
    match button {
        Button::South => "A",
        Button::East => "B",
        Button::West => "X",
        Button::North => "Y",
        Button::LeftTrigger => "LB",
        Button::RightTrigger => "RB",
        Button::LeftTrigger2 => "LT",
        Button::RightTrigger2 => "RT",
        Button::DPadLeft => "D-pad left",
        Button::DPadUp => "D-pad up",
        Button::DPadRight => "D-pad right",
        Button::DPadDown => "D-pad down",
        Button::LeftThumb => "LS",
        Button::Select => "View",
        _ => "Unassigned",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn returning_primary_and_replacement_guest_keep_their_seats() {
        let [p1, p2, p3, spare] =
            [0, 1, 2, 3].map(|id| serde_json::from_value::<GamepadId>(id.into()).unwrap());
        let guests = [p2, p3];
        assert_eq!(primary_candidate(Some(p1), &guests, &[p3, spare]), None);
        assert_eq!(
            primary_candidate(Some(p1), &guests, &[spare, p3, p1]),
            Some(p1)
        );
        assert_eq!(primary_candidate(Some(p1), &guests, &[p3, p2]), None);
        assert_eq!(
            primary_candidate(Some(p1), &guests, &[p3, p2, p1]),
            Some(p1)
        );

        let guests = [spare, p3];
        assert_eq!(
            primary_candidate(Some(p1), &guests, &[spare, p3, p2, p1]),
            Some(p1)
        );
        assert_eq!(primary_candidate(Some(spare), &guests, &[spare, p3]), None);
        assert_eq!(primary_candidate(None, &guests, &[spare, p3, p2]), Some(p2));
    }

    /// Round 17: pressing RB for Peck on the Controls page takes RB from
    /// whatever had it, which gets Peck's old button.
    #[test]
    fn binding_peck_to_rb_by_press_swaps_rbs_previous_action() {
        use crate::controls::{PECK, PRIMARY_FIRE};
        let mut bindings = Bindings::default();
        assert_eq!(bindings.button(PECK), Some(Button::RightTrigger));
        // Fire takes RB; Peck moves to Fire's RT.
        assert_eq!(
            bindings.press(PRIMARY_FIRE, Button::RightTrigger),
            Some(PECK)
        );
        assert_eq!(bindings.button(PECK), Some(Button::RightTrigger2));
        // Now Peck by press: RB comes back, and Fire, its holder, gets RT.
        assert_eq!(
            bindings.press(PECK, Button::RightTrigger),
            Some(PRIMARY_FIRE)
        );
        assert_eq!(bindings.button(PECK), Some(Button::RightTrigger));
        assert_eq!(bindings.button(PRIMARY_FIRE), Some(Button::RightTrigger2));
        // A button no action has: nothing moves. Its own button: nothing moves.
        assert_eq!(bindings.press(PECK, Button::RightTrigger), None);
        // Buttons the game keeps (Start) are refused.
        assert_eq!(bindings.press(PECK, Button::Start), None);
        assert_eq!(bindings.button(PECK), Some(Button::RightTrigger));
    }

    #[test]
    fn controller_swaps_are_persistent_and_keep_practice_actions_scoped() {
        let mut bindings = Bindings::default();
        assert_eq!(bindings.label(PRIMARY_FIRE), Some("RT"));
        bindings.assign(PRIMARY_FIRE, Button::LeftTrigger2);
        assert_eq!(
            bindings.action(Button::LeftTrigger2, false),
            Some(PRIMARY_FIRE)
        );
        assert_eq!(bindings.action(Button::RightTrigger2, false), None);
        assert_eq!(bindings.action(Button::RightTrigger2, true), Some(11));
        bindings.assign(PRIMARY_FIRE, Button::Start);
        let saved = serde_json::to_string(&bindings).unwrap();
        let restored: Bindings = serde_json::from_str(&saved).unwrap();
        assert_eq!(restored.label(PRIMARY_FIRE), Some("LT"));
        assert_eq!(restored.action(Button::Start, true), None);
    }

    #[test]
    fn older_settings_gain_look_around_and_recentre_on_free_buttons() {
        let mut bindings = Bindings::default();
        bindings.assign(PRIMARY_FIRE, Button::LeftTrigger);
        let old: Vec<Button> = bindings.0[..12].iter().copied().flatten().collect();
        let restored: Bindings =
            serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(restored.label(PRIMARY_FIRE), Some("LB"));
        let look = restored.button(crate::steering::LOOK_AROUND).unwrap();
        assert!(!old.contains(&look), "{look:?}");
        assert_eq!(restored.label(crate::steering::RECENTRE), Some("LS"));
    }

    #[test]
    fn third_pickup_can_take_a_button_and_survives_reload() {
        let mut bindings = Bindings::default();
        bindings.assign(PRIMARY_FIRE, Button::DPadRight);
        let old: Vec<Button> = bindings.0.iter().copied().flatten().collect();
        let mut restored: Bindings =
            serde_json::from_str(&serde_json::to_string(&old).unwrap()).unwrap();
        assert_eq!(restored, bindings);
        assert_eq!(restored.button(THIRD_PICKUP), None);
        assert_eq!(
            restored.press(THIRD_PICKUP, Button::DPadRight),
            Some(PRIMARY_FIRE)
        );
        assert_eq!(restored.button(PRIMARY_FIRE), None);

        let saved = serde_json::to_string(&restored).unwrap();
        let restored: Bindings = serde_json::from_str(&saved).unwrap();
        let action = restored.action(Button::DPadRight, false).unwrap();
        assert_eq!(action, THIRD_PICKUP);
        let input = crate::controls::ride_input(1 << action, Vec2::ZERO, false, Default::default());
        assert_eq!(input.equipment_slot(), 4);
        assert_eq!(restored.button(PRIMARY_FIRE), None);
    }

    #[test]
    fn sub_unit_drift_cannot_switch_prompts_or_set_analog_run() {
        let sticks = Sticks::default();
        let (drive, look) = sticks.apply(Vec2::X * 0.181, Vec2::Y * 0.17);
        assert_eq!(drive, Vec2::ZERO);
        assert!(look.y > 0., "keep the fine aim movement");
        let mut state = State {
            drive,
            look,
            ..Default::default()
        };
        assert!(!state.active_input());
        state.drive = sticks.apply(Vec2::X * 0.184, Vec2::ZERO).0;
        assert!(state.active_input());
        state.drive = Vec2::ZERO;
        state.buttons.push((Button::South, true));
        assert!(state.active_input());
    }

    #[test]
    fn old_stick_settings_keep_the_original_radial_curves() {
        let defaults = Sticks::default();
        let old: Sticks = serde_json::from_str(
            r#"{"steering_deadzone":0.18,"aim_deadzone":0.16,"rumble":0.7,"swapped":false}"#,
        )
        .unwrap();
        assert_eq!(old, defaults);
        assert_eq!(defaults.vertical_scale, 1.);
        for raw in [Vec2::ZERO, vec2(0.17, 0.), vec2(0.4, -0.5), Vec2::ONE] {
            assert_eq!(
                old.apply(raw, raw),
                (stick(raw, 0.18, 1.), stick(raw, 0.16, 1.7))
            );
        }
    }

    #[test]
    fn swapped_curves_follow_roles_and_preserve_fine_aim_and_full_travel() {
        let sticks = Sticks {
            swapped: true,
            steering_deadzone: 0.2,
            aim_deadzone: 0.1,
            move_response: 2.,
            aim_response: 2.5,
            ..Default::default()
        };
        let (drive, look) = sticks.apply(Vec2::Y * 0.55, -Vec2::X * 0.6);
        assert!((drive.x + 0.25).abs() < 1e-6);
        assert!((look.y - 0.5f32.powf(2.5)).abs() < 1e-6);
        let (_, fine) = sticks.apply(Vec2::X * 0.101, Vec2::ZERO);
        assert!(fine.x > 0.);
        assert_eq!(sticks.apply(Vec2::X, Vec2::Y), (Vec2::Y, Vec2::X));
    }

    #[test]
    fn invalid_calibration_falls_back_or_clamps_before_shaping() {
        let raw = vec2(0.6, -0.1);
        let invalid = Sticks {
            steering_deadzone: f32::NAN,
            aim_deadzone: f32::INFINITY,
            move_response: f32::NEG_INFINITY,
            aim_response: f32::NAN,
            ..Default::default()
        };
        assert_eq!(invalid.apply(raw, raw), Sticks::default().apply(raw, raw));
        let extreme = Sticks {
            steering_deadzone: -2.,
            aim_deadzone: 3.,
            move_response: 0.,
            aim_response: 9.,
            ..Default::default()
        };
        assert_eq!(
            extreme.apply(raw, raw),
            (stick(raw, 0., 1.), stick(raw, 0.5, 2.5))
        );
    }

    #[test]
    fn swapping_sticks_applies_each_deadzone_to_its_assigned_role() {
        let sticks = Sticks {
            steering_deadzone: 0.4,
            aim_deadzone: 0.1,
            swapped: true,
            ..Default::default()
        };
        let (drive, look) = sticks.apply(vec2(0.25, 0.), vec2(0., 0.3));
        assert_eq!(drive, Vec2::ZERO);
        assert!(look.x > 0.);
        assert_eq!(look.y, 0.);
        assert_eq!(sticks.names(), ("Right stick", "Left stick"));
    }

    #[test]
    fn radial_deadzone_preserves_direction_and_slows_small_aim_corrections() {
        assert_eq!(stick(vec2(0.06, -0.12), 0.16, 1.7), Vec2::ZERO);
        assert_eq!(stick(vec2(f32::NAN, 1.), 0.16, 1.7), Vec2::ZERO);
        let diagonal = stick(vec2(1., 1.), 0.16, 1.7);
        assert!((diagonal.length() - 1.).abs() < 0.0001);
        assert_eq!(diagonal.x, diagonal.y);
        let middle = vec2(0.43, 0.13);
        assert!(stick(middle, 0.16, 1.7).length() < stick(middle, 0.16, 1.).length());
    }
}
