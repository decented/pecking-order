//! The first ten entries retain their positions in older settings files.
use serde::{Deserialize, Deserializer};

pub const KEYS: [(&str, &str); 16] = [
    ("Run forward", "KeyW"),
    ("Run backward", "KeyS"),
    ("Strafe left", "KeyA"),
    ("Strafe right", "KeyD"),
    ("Jump / flap", "Space"),
    ("Belly slide", "ControlLeft"),
    ("Use / mount", "KeyF"),
    ("Peck", "KeyQ"),
    ("Cycle weapon", "KeyX"),
    ("Retry course", "KeyR"),
    ("Slide alternate", "KeyC"),
    ("Training blast", "KeyE"),
    ("Starter weapon", "Digit1"),
    ("First pickup", "Digit2"),
    ("Second pickup", "Digit3"),
    ("Show standings", "Tab"),
];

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
    pub fn raw(&self, i: usize) -> &str {
        &self.0[i]
    }
    pub fn label(&self, i: usize) -> &str {
        match self.raw(i) {
            "" => "Unbound",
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
}

#[cfg(test)]
mod tests {
    use super::*;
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
