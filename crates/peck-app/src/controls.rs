//! The first ten entries retain their positions in older settings files.
use serde::{Deserialize, Deserializer};

pub const KEYS: [(&str, &str); 19] = [
    ("Run forward", "KeyW"),
    ("Run backward", "KeyS"),
    ("Strafe left", "KeyA"),
    ("Strafe right", "KeyD"),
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
    ("Look around (hold)", "AltLeft"),
    ("Recentre view", "KeyV"),
];

pub const PRIMARY_FIRE: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BindingEdit {
    Listening(usize),
    Conflict { action: usize, other: usize },
}

/// A press and release may both arrive before the next simulation tick.
/// Advance each action independently so chords still land on the same tick.
#[derive(Default)]
pub struct RideControls {
    held: u32,
    sampled: u32,
    transitions: [u32; KEYS.len()],
}

impl RideControls {
    pub fn held(&self, index: usize) -> bool {
        self.held & (1 << index) != 0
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
        | (u8::from(bound(6)) * USE)
        | (u8::from(bound(7)) * MELEE)
        | (u8::from(bound(8)) * CYCLE);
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
        (12..15).position(bound).map_or(0, |n| n as u8 + 1)
    };
    peck_session::Input {
        slot: choice | (u8::from(analog) * ANALOG_MOVEMENT),
        forward,
        side,
        buttons: if carrying { buttons & !CYCLE } else { buttons },
        ..base
    }
}
