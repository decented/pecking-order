use peck_session::{HZ, Host, PeerPersona, Result, Rules};
use std::collections::BTreeMap;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, SyncSender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

pub struct Address {
    pub socket: SocketAddr,
    pub token: String,
    pub invitation: Option<(String, String)>,
}

/// An internet room's code and its relays, as the window shows them.
#[derive(Clone, Default)]
pub struct Online {
    pub code: Option<String>,
    /// Relays reached, of those tried.
    pub relays: (usize, usize),
}

enum Update {
    Ready(Address),
    Online(Online),
    /// A rematch opened a new recording.
    Recording(PathBuf, Option<String>),
    RecordingFailed(String),
    HostFailed(String),
    /// What each seated rider showed of itself, by rider id.
    Personas(BTreeMap<u64, PeerPersona>),
    /// A guest's "I have added you" for this room's own player (unchecked).
    AddedYou(String),
}

/// What the window asks of the authority thread.
enum Command {
    StartGrid,
    /// Bring the room back to its lobby after the match, with this seed.
    Rematch(u64),
    /// Pass this player's "I have added you" to the seated rider with this key.
    AddedYou([u8; 32], String),
}

pub struct DesktopHost {
    start: Option<SyncSender<Command>>,
    worker: Option<JoinHandle<()>>,
    updates: Receiver<Update>,
    pub address: Option<Address>,
    /// Set for an internet room.
    pub online: Option<Online>,
    pub recording_path: PathBuf,
    pub recording_error: Option<String>,
    /// What each seated rider showed of itself (key, persona attestation,
    /// inbox relays), by rider id. Unchecked: the account checks it.
    pub personas: BTreeMap<u64, PeerPersona>,
    /// The room's runtime key: what an "I have added you" names as the room.
    pub host_key: [u8; 32],
    /// Guests' "I have added you" statements for this player, unchecked:
    /// the account checks them.
    pub added_you: Vec<String>,
}

impl DesktopHost {
    #[cfg(test)]
    pub fn open(directory: &Path, rules: Rules, seed: u64, online: bool) -> Result<Self> {
        Self::open_as(directory, rules, seed, online, None, None)
    }
    /// Host as `identity` (a signed-in player's key and attestation), else
    /// this install's own key.
    pub fn open_as(
        directory: &Path,
        rules: Rules,
        seed: u64,
        online: bool,
        identity: Option<fray_net::Identity>,
        passes: Option<crate::passes::Passes>,
    ) -> Result<Self> {
        let mut host = Host::open_desktop_as(directory, rules, seed, online, identity)?;
        // An internet room holds this Keep's live passes; a LAN room has no
        // relays to be found on, so it holds none.
        let passes = passes.filter(|_| online);
        if let Some(passes) = &passes {
            let table = passes.clone();
            host.set_invite_gate(Box::new(move |id, persona| {
                // Signed in: the persona My Signet vouches for. Signed out:
                // the install's own key.
                let who = crate::account::verify_peer(persona).map_or_else(
                    || crate::keeps::hex(&persona.pubkey),
                    |info| info.persona.to_hex(),
                );
                match table.admit(id, &who, "", crate::account::unix_now()) {
                    Ok(_) => {
                        eprintln!("passes: let a rider in with pass {}", crate::passes::id_hex(id));
                        true
                    }
                    Err(r) => {
                        eprintln!(
                            "passes: turned a rider away ({}) at pass {}",
                            r.code(),
                            crate::passes::id_hex(id)
                        );
                        false
                    }
                }
            }));
        }
        let directory = directory.to_owned();
        let recording_path = host.runner.path.clone();
        let recording_error = host.runner.recording_error().map(str::to_owned);
        let host_key = host.host_key();
        let (start, commands) = mpsc::sync_channel(16);
        let (send, updates) = mpsc::channel();
        let worker = thread::Builder::new()
            .name("lan-authority".into())
            .spawn(move || {
                if let Err(error) = drive(&mut host, &directory, commands, &send, passes) {
                    let _ = send.send(Update::HostFailed(error.to_string()));
                }
            })?;
        Ok(Self {
            start: Some(start),
            worker: Some(worker),
            updates,
            address: None,
            online: online.then(Online::default),
            recording_path,
            recording_error,
            personas: BTreeMap::new(),
            host_key,
            added_you: Vec::new(),
        })
    }

    /// What the lobby offers to copy: an internet room's code once it is
    /// live, else the LAN invite.
    pub fn invitation(&self) -> Option<(String, String)> {
        let lan = self.address.as_ref().and_then(|a| a.invitation.clone());
        match self.online.as_ref().and_then(|o| o.code.as_deref()) {
            Some(code) => Some((
                lan.map_or_else(
                    || "Also open on this LAN".to_owned(),
                    |(address, _)| format!("Also on this LAN at {address}"),
                ),
                peck_session::show_code(code),
            )),
            None => lan,
        }
    }

    pub fn start_grid(&self) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::StartGrid);
        }
    }
    /// Return every rider to this room's lobby once the match has finished.
    pub fn rematch(&self, seed: u64) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::Rematch(seed));
        }
    }

    /// Pass this player's "I have added you" to the seated rider whose
    /// runtime key is `to`.
    pub fn send_added_you(&self, to: [u8; 32], statement: String) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::AddedYou(to, statement));
        }
    }

    pub fn poll(&mut self) -> Result<()> {
        loop {
            match self.updates.try_recv() {
                Ok(Update::Ready(address)) => self.address = Some(address),
                Ok(Update::Online(online)) => self.online = Some(online),
                Ok(Update::RecordingFailed(error)) => self.recording_error = Some(error),
                Ok(Update::Recording(path, error)) => {
                    self.recording_path = path;
                    self.recording_error = error;
                }
                Ok(Update::HostFailed(error)) => return Err(error.into()),
                Ok(Update::Personas(personas)) => self.personas = personas,
                Ok(Update::AddedYou(statement)) => {
                    if self.added_you.len() < 32 {
                        self.added_you.push(statement);
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => return Err("The LAN host stopped.".into()),
            }
        }
    }
}

impl Drop for DesktopHost {
    fn drop(&mut self) {
        drop(self.start.take());
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

fn drive(
    host: &mut Host,
    directory: &Path,
    commands: Receiver<Command>,
    updates: &mpsc::Sender<Update>,
    passes: Option<crate::passes::Passes>,
) -> Result<()> {
    let mut held = std::collections::BTreeSet::new();
    let mut passes_seen = None;
    let mut passes_at = Instant::now();
    let period = Duration::from_secs_f64(1.0 / f64::from(HZ));
    let mut next = Instant::now();
    let mut announced = false;
    let mut online = Online::default();
    let mut relays_checked = Instant::now();
    let mut recording_failed = host.runner.recording_error().is_some();
    let mut personas = BTreeMap::new();
    loop {
        match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Command::StartGrid) => host.start_grid(),
            Ok(Command::AddedYou(to, statement)) => {
                host.send_added_you(to, &statement);
            }
            Ok(Command::Rematch(seed)) => {
                if host.rematch(directory, seed)? {
                    let error = host.runner.recording_error().map(str::to_owned);
                    recording_failed = error.is_some();
                    let _ = updates.send(Update::Recording(host.runner.path.clone(), error));
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return host.runner.flush(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                host.poll()?;
                host.notices.clear();
                if !announced && let Some(address) = host.handle.local_addr() {
                    announced = true;
                    let _ = updates.send(Update::Ready(Address {
                        socket: (Ipv4Addr::LOCALHOST, address.port()).into(),
                        token: host.handle.lan_token(),
                        invitation: host.invitation(),
                    }));
                }
                if host.relays_connected().is_some()
                    && (online.code.is_none() || relays_checked.elapsed() >= Duration::from_secs(1))
                {
                    relays_checked = Instant::now();
                    let now = Online {
                        code: host.room_code().map(str::to_owned),
                        relays: host.relays_connected().unwrap_or_default(),
                    };
                    if now.code != online.code || now.relays != online.relays {
                        online = now;
                        let _ = updates.send(Update::Online(online.clone()));
                    }
                }
                for statement in std::mem::take(&mut host.added_you) {
                    let _ = updates.send(Update::AddedYou(statement));
                }
                if host.personas() != &personas {
                    personas = host.personas().clone();
                    let _ = updates.send(Update::Personas(personas.clone()));
                }
                if let Some(passes) = &passes {
                    let generation = passes.generation();
                    if passes_seen != Some(generation)
                        || passes_at.elapsed() >= Duration::from_secs(30)
                    {
                        let changed = passes_seen != Some(generation);
                        passes_seen = Some(generation);
                        passes_at = Instant::now();
                        hold_passes(host, passes, &mut held, changed);
                    }
                }
                host.step()?;
                if !recording_failed && let Some(error) = host.runner.recording_error() {
                    recording_failed = true;
                    let _ = updates.send(Update::RecordingFailed(error.to_owned()));
                }
                next += period;
                if next.elapsed() > Duration::from_millis(250) {
                    next = Instant::now();
                }
            }
        }
    }
}

/// Hold exactly the live passes; after a change, drop the riders that a
/// revoked pass let in. Runs at open, at every change and every 30 s (expiry).
fn hold_passes(
    host: &mut Host,
    passes: &crate::passes::Passes,
    held: &mut std::collections::BTreeSet<peck_session::InviteId>,
    changed: bool,
) {
    let (live, revoked) = passes.wanted(crate::account::unix_now());
    let (add, remove) = crate::passes::plan(held, &live);
    for (id, secret) in add {
        match host.hold_invite(secret) {
            Ok(_) => {
                held.insert(id);
            }
            Err(e) => eprintln!("passes: couldn't hold pass {}: {e}", crate::passes::id_hex(id)),
        }
    }
    for id in remove {
        held.remove(&id);
        host.drop_invite(id, revoked.contains(&id));
    }
    if changed {
        for id in revoked {
            host.drop_invite(id, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Client, replay};

    fn until(mut check: impl FnMut() -> Result<bool>) -> Result<()> {
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            if check()? {
                return Ok(());
            }
            if Instant::now() >= deadline {
                return Err("Desktop LAN host did not reach the expected state".into());
            }
            thread::sleep(Duration::from_millis(15));
        }
    }

    #[test]
    fn a_desktop_room_keeps_stepping_while_the_window_is_idle() -> Result<()> {
        let directory =
            std::env::temp_dir().join(format!("peck-host-clock-{}", std::process::id()));
        let mut host = DesktopHost::open(&directory, Rules::default(), 42, false)?;
        until(|| {
            host.poll()?;
            Ok(host.address.is_some())
        })?;
        let address = host.address.as_ref().unwrap();
        let mut riders = std::array::from_fn::<_, 2, _>(|_| {
            Client::dial(&directory, address.socket, &address.token)
        });
        until(|| {
            for rider in &mut riders {
                rider.poll()?;
            }
            Ok(riders.iter().all(|rider| {
                rider
                    .lobby
                    .as_ref()
                    .is_some_and(|lobby| lobby.riders.len() == 2)
            }))
        })?;
        host.start_grid();
        until(|| {
            for rider in &mut riders {
                rider.poll()?;
            }
            Ok(riders.iter().all(|rider| rider.view.latest.is_some()))
        })?;
        let before = riders[0].view.latest.as_ref().unwrap().tick;
        thread::sleep(Duration::from_millis(280));
        riders[0].poll()?;
        let after = riders[0].view.latest.as_ref().unwrap().tick;
        assert!(
            after >= before + 8,
            "Authority only stepped from {before} to {after}"
        );

        let record = host.recording_path.clone();
        drop(host);
        assert!(replay(&record)? >= after);
        drop(riders);
        std::fs::remove_dir_all(directory)?;
        Ok(())
    }

    /// A signed-in player's key, with a real My Signet note for it.
    fn attested(persona: &nostr::Keys) -> fray_net::Identity {
        use nostr::JsonUtil;
        let id = fray_net::Identity::ephemeral();
        let att = decented_signet::attestation::unsigned_attestation(
            crate::account::APP_ID,
            &persona.public_key(),
            &id.pubkey(),
            crate::account::unix_now(),
        )
        .sign_with_keys(persona)
        .unwrap();
        id.with_attestation(att.as_json())
    }

    /// Guests in a desktop room see each other's checked sign-ins, and "I
    /// have added you" goes guest to host and host to guest, checkable at
    /// the far end.
    #[test]
    fn guests_meet_each_other_and_added_you_crosses_the_room() -> Result<()> {
        let directory =
            std::env::temp_dir().join(format!("peck-host-added-{}", std::process::id()));
        let personas: [nostr::Keys; 3] = std::array::from_fn(|_| nostr::Keys::generate());
        let ids: Vec<_> = personas.iter().map(attested).collect();
        let mut host = DesktopHost::open_as(
            &directory,
            Rules::default(),
            42,
            false,
            Some(ids[0].clone()),
            None,
        )?;
        until(|| {
            host.poll()?;
            Ok(host.address.is_some())
        })?;
        let address = host.address.as_ref().unwrap();
        let mut guests: Vec<Client> = ids[1..]
            .iter()
            .map(|id| Client::dial_as(&directory, address.socket, &address.token, Some(id)))
            .collect();
        until(|| {
            host.poll()?;
            for g in &mut guests {
                g.poll()?;
            }
            Ok(guests.iter().all(|g| g.riders().len() == 1 && g.host_shares_riders))
        })?;
        let other = guests[0].riders()[0].clone();
        let checked = crate::account::verify_peer(&other).expect("the guest checks the note");
        assert_eq!(checked.persona, personas[2].public_key());
        let room = host.host_key;
        assert_eq!(room, ids[0].pubkey().to_bytes());
        // Guest 1 tells the host; the host tells guest 2.
        let now = crate::account::unix_now();
        let to_host = crate::added_me::statement(
            ids[1].keys(),
            crate::account::APP_ID,
            &personas[0].public_key(),
            &room,
            now,
        )
        .unwrap();
        assert!(guests[0].send_added_you(room, &to_host));
        let to_guest = crate::added_me::statement(
            ids[0].keys(),
            crate::account::APP_ID,
            &personas[2].public_key(),
            &room,
            now,
        )
        .unwrap();
        host.send_added_you(ids[2].pubkey().to_bytes(), to_guest);
        until(|| {
            host.poll()?;
            for g in &mut guests {
                g.poll()?;
            }
            Ok(!host.added_you.is_empty() && !guests[1].added_you.is_empty())
        })?;
        let seen: Vec<_> = host.personas.values().cloned().collect();
        assert_eq!(
            crate::added_me::check(
                &host.added_you[0],
                &seen,
                crate::account::APP_ID,
                &personas[0].public_key(),
                &room,
                now
            ),
            Some(personas[1].public_key())
        );
        let host_seen = guests[1].host.clone().into_iter().collect::<Vec<_>>();
        assert_eq!(
            crate::added_me::check(
                &guests[1].added_you[0],
                &host_seen,
                crate::account::APP_ID,
                &personas[2].public_key(),
                &room,
                now
            ),
            Some(personas[0].public_key())
        );
        drop(guests);
        drop(host);
        let _ = std::fs::remove_dir_all(directory);
        Ok(())
    }
}
