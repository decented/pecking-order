//! The names riders type for themselves. A host that carries them sends every
//! guest the room's list; a guest sends its own only after it has had one, so
//! a host without this never sees a message it doesn't know.
use super::*;
use serde::Serialize;

/// Both ways. Host to guest: every named seat. Guest to host: its own name.
pub(super) const ROOM_NAMES: &[u8] = b"PECKNAM";
/// The longest name carried, in characters.
pub const RIDER_NAME_CHARS: usize = 24;

/// A name fit to show: trimmed, printable and short. Empty is no name.
pub fn clean_rider_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(RIDER_NAME_CHARS)
        .collect();
    kept.trim_end().to_owned()
}

fn message<T: Serialize>(body: &T) -> Vec<u8> {
    let mut bytes = ROOM_NAMES.to_vec();
    bytes.extend(encode(body));
    bytes
}

#[derive(Default)]
pub(super) struct HostNames {
    names: BTreeMap<u64, String>,
    /// What each seat was last told.
    told: BTreeMap<u64, Vec<u8>>,
}

impl Host {
    /// Forget what `id` was told, as for a new link to that seat.
    pub(super) fn names_renew(&mut self, id: u64) {
        self.names.told.remove(&id);
    }
    pub(super) fn name_left(&mut self, id: u64) {
        self.names.told.remove(&id);
        self.names.names.remove(&id);
        self.share_names();
    }
    pub(super) fn take_name(&mut self, id: u64, body: &[u8]) {
        let Some(name) = decode::<String>(body, 256) else {
            return;
        };
        let name = clean_rider_name(&name);
        if name.is_empty() {
            self.names.names.remove(&id);
        } else {
            self.names.names.insert(id, name);
        }
        self.share_names();
    }
    /// Send the list to each seat that hasn't had it as it now stands.
    pub(super) fn share_names(&mut self) {
        let list: Vec<(u64, String)> = self
            .names
            .names
            .iter()
            .map(|(&id, name)| (id, name.clone()))
            .take(MAX_ROOM_RIDERS)
            .collect();
        let bytes = message(&list);
        for (&id, &peer) in &self.players {
            if self.names.told.get(&id) != Some(&bytes) {
                self.handle.send_reliable(peer, bytes.clone().into());
                self.names.told.insert(id, bytes.clone());
            }
        }
    }
}

#[derive(Default)]
pub(super) struct GuestNames {
    own: String,
    heard: BTreeMap<u64, String>,
    /// The host has sent a list on this link.
    carried: bool,
    sent: Option<String>,
}

impl Client {
    /// The name this player typed, shown to the room. Empty for none.
    pub fn set_name(&mut self, name: &str) {
        let name = clean_rider_name(name);
        if self.names.own != name {
            self.names.own = name;
        }
        self.send_name();
    }
    /// The typed names the room knows, by rider id.
    pub fn names(&self) -> &BTreeMap<u64, String> {
        &self.names.heard
    }
    /// A new link: the host must show again that it carries names.
    pub(super) fn names_renew(&mut self) {
        self.names.carried = false;
        self.names.sent = None;
    }
    pub(super) fn take_names(&mut self, body: &[u8]) {
        let Some(list) = decode::<Vec<(u64, String)>>(body, RELIABLE_MAX as u64) else {
            return;
        };
        self.names.heard = list
            .into_iter()
            .take(MAX_ROOM_RIDERS)
            .map(|(id, name)| (id, clean_rider_name(&name)))
            .filter(|(_, name)| !name.is_empty())
            .collect();
        self.names.carried = true;
        self.send_name();
    }
    fn send_name(&mut self) {
        let told = self.names.sent.as_deref().unwrap_or_default();
        if self.names.carried && told != self.names.own {
            self.handle.send_reliable(message(&self.names.own).into());
            self.names.sent = Some(self.names.own.clone());
        }
    }
}
