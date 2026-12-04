use crate::controls::PRIMARY_FIRE;
use gilrs::{Axis, Button, EventType, GamepadId, Gilrs};
use glam::{Vec2, vec2};

pub struct Pad {
    gilrs: Gilrs,
    active: Option<GamepadId>,
    /// The pulse playing now. Dropping an effect stops it.
    rumble: Option<gilrs::ff::Effect>,
}

#[derive(Default)]
pub struct State {
    pub drive: Vec2,
    pub look: Vec2,
    pub buttons: Vec<(Button, bool)>,
    pub changed_device: bool,
    pub connected: bool,
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Sticks {
    pub steering_deadzone: f32,
    pub aim_deadzone: f32,
    pub swapped: bool,
    /// Rumble strength, 0 (off) to 1.
    pub rumble: f32,
}

impl Default for Sticks {
    fn default() -> Self {
        Self {
            steering_deadzone: 0.18,
            aim_deadzone: 0.16,
            swapped: false,
            rumble: 0.7,
        }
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

    fn apply(self, left: Vec2, right: Vec2) -> (Vec2, Vec2) {
        let (drive, look) = if self.swapped {
            (right, left)
        } else {
            (left, right)
        };
        (
            stick(drive, self.steering_deadzone.clamp(0., 0.5), 1.),
            stick(look, self.aim_deadzone.clamp(0., 0.5), 1.7),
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
            rumble: None,
        })
    }

    /// Play a pulse on the active pad at the given strength. Pads without
    /// motors, and failures to start one, are silently skipped.
    pub fn rumble(&mut self, pulse: crate::rumble::Pulse, strength: f32) {
        use gilrs::ff::{BaseEffect, BaseEffectType, EffectBuilder, Repeat, Replay, Ticks};
        let strength = strength.clamp(0., 1.);
        let Some(id) = self.active.filter(|_| strength > 0.) else {
            return;
        };
        if !self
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
            self.rumble = Some(effect);
        }
    }

    /// Stop any pulse that is still playing.
    pub fn stop_rumble(&mut self) {
        self.rumble = None;
    }

    pub fn poll(&mut self, sticks: Sticks) -> State {
        let mut state = State::default();
        while let Some(event) = self.gilrs.next_event() {
            if self.active == Some(event.id) && event.event == EventType::Disconnected {
                self.active = None;
                state.changed_device = true;
                state.buttons.clear();
            } else if self.active.is_none() && event.event == EventType::Connected {
                self.active = Some(event.id);
                state.changed_device = true;
            }
            if self.active != Some(event.id) {
                continue;
            }
            match event.event {
                EventType::ButtonPressed(button, _) => state.buttons.push((button, true)),
                EventType::ButtonReleased(button, _) => state.buttons.push((button, false)),
                _ => {}
            }
        }
        if self.active.is_none() {
            self.active = self.gilrs.gamepads().next().map(|(id, _)| id);
            state.changed_device |= self.active.is_some();
        }
        if let Some(id) = self.active {
            let gamepad = self.gilrs.gamepad(id);
            state.connected = gamepad.is_connected();
            (state.drive, state.look) = sticks.apply(
                vec2(
                    gamepad.value(Axis::LeftStickX),
                    gamepad.value(Axis::LeftStickY),
                ),
                vec2(
                    gamepad.value(Axis::RightStickX),
                    gamepad.value(Axis::RightStickY),
                ),
            );
        }
        state
    }
}

fn stick(value: Vec2, deadzone: f32, response: f32) -> Vec2 {
    let length = value.length();
    if !length.is_finite() || length <= deadzone {
        return Vec2::ZERO;
    }
    let scale = ((length.min(1.) - deadzone) / (1. - deadzone)).powf(response);
    value * (scale / length)
}

pub const ACTIONS: [usize; 12] = [PRIMARY_FIRE, 7, 4, 5, 6, 8, 12, 13, 14, 15, 11, 9];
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

#[derive(Clone, serde::Serialize)]
#[serde(transparent)]
pub struct Bindings([Button; ACTIONS.len()]);

impl Default for Bindings {
    fn default() -> Self {
        Self([
            Button::RightTrigger2,
            Button::RightTrigger,
            Button::South,
            Button::East,
            Button::West,
            Button::North,
            Button::DPadLeft,
            Button::DPadUp,
            Button::DPadRight,
            Button::Select,
            Button::LeftTrigger2,
            Button::DPadDown,
        ])
    }
}

impl<'de> serde::Deserialize<'de> for Bindings {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        let buttons: [Button; ACTIONS.len()] = serde::Deserialize::deserialize(de)?;
        let valid = buttons
            .iter()
            .enumerate()
            .all(|(i, button)| BUTTONS.contains(button) && !buttons[..i].contains(button));
        Ok(if valid {
            Self(buttons)
        } else {
            Self::default()
        })
    }
}

impl Bindings {
    pub fn action(&self, button: Button, practice: bool) -> Option<usize> {
        let index = self.0.iter().position(|&candidate| candidate == button)?;
        let action = ACTIONS[index];
        (practice || !matches!(action, 9 | 11)).then_some(action)
    }

    pub fn button(&self, action: usize) -> Option<Button> {
        ACTIONS
            .iter()
            .position(|&candidate| candidate == action)
            .map(|i| self.0[i])
    }

    pub fn assign(&mut self, action: usize, button: Button) {
        if let Some(i) = ACTIONS.iter().position(|&candidate| candidate == action)
            && BUTTONS.contains(&button)
        {
            if let Some(other) = self.0.iter().position(|&candidate| candidate == button) {
                self.0.swap(i, other);
            } else {
                self.0[i] = button;
            }
        }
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
