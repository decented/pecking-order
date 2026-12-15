use peck_session::public_rooms::{Listed, Lister};
use peck_session::{HZ, Host, InviteId, PeerPersona, Result, Rules, SeatEvent};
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
    /// The room's address and LAN token: when it opens, and again whenever
    /// the token changes (it does between matches).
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
    /// The pass that let each seated rider in, by rider id.
    Admitted(BTreeMap<u64, InviteId>),
    /// Whether the room is listed publicly now.
    Listed(Listed),
    /// Riders joined, dropped (seat held), back, left or removed.
    Seats(Vec<SeatEvent>),
    /// The seats held now for riders whose link dropped.
    Held(Vec<u64>),
    /// The room took new rules for its next match (as cut to fit).
    Rules(Rules),
    /// The room kept its rules, and why.
    RulesRefused(String),
}

/// What the window asks of the authority thread.
enum Command {
    StartGrid,
    /// Bring the room back to its lobby after the match, with this seed.
    Rematch(u64),
    /// Pass this player's "I have added you" to the seated rider with this key.
    AddedYou([u8; 32], String),
    /// Send rider `.0` a pass back to this Keep (its secret).
    KeepPass(u64, [u8; 32]),
    /// The window's own client sits in this seat.
    OwnSeat(u64),
    /// List the room publicly, or stop.
    ListPublicly(bool),
    /// Remove this rider from the room; `true` blocks them too.
    Remove(u64, bool),
    /// New rules for the next match (between matches only).
    SetRules(Rules),
    /// Tests: run the match on past its clock.
    #[cfg(test)]
    FinishMatch,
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
    /// The pass that let each seated rider in, by rider id.
    pub admitted: BTreeMap<u64, InviteId>,
    /// The seat of the window's own client, once told to the room.
    own_seat: Option<u64>,
    /// The room's public listing (off until the host turns it on).
    pub listed: Listed,
    /// Seat news not yet shown, oldest first.
    pub seat_events: Vec<SeatEvent>,
    /// Seats held for riders whose link dropped.
    pub held: Vec<u64>,
    /// The rules last asked of the room.
    asked: Rules,
    /// The rules the room has for its next match, as it last said.
    pub rules: Rules,
    /// Why the room last kept its rules, until it next takes new ones.
    pub rules_refused: Option<String>,
    /// The key this window's own client joins with, the same each time:
    /// after a stall it dials back into the seat the room holds for it.
    /// Never logged.
    own_key: fray_net::Identity,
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
        // Every room holds this Keep's live passes: an internet room for
        // joiners anywhere, a LAN room for joiners on this network.
        let mut host =
            Host::open_desktop_keep(directory, rules, seed, online, identity, passes.is_some())?;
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
                        crate::diag!(
                            "passes: let a rider in with pass {}",
                            crate::passes::id_hex(id)
                        );
                        true
                    }
                    Err(r) => {
                        crate::diag!(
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
        let (start, commands) = mpsc::sync_channel(64);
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
            admitted: BTreeMap::new(),
            own_seat: None,
            listed: Listed::Off,
            seat_events: Vec::new(),
            held: Vec::new(),
            asked: rules,
            rules,
            rules_refused: None,
            own_key: fray_net::Identity::ephemeral(),
        })
    }

    /// This window's own client, once the room has its address: it joins
    /// over loopback as this room's own key and, should the window stall
    /// past the link's timeout, dials back into its held seat on its own
    /// (see `peck_session::Reconnecting`). The room keeps running meanwhile.
    pub fn window_client(&self, directory: &Path) -> Option<peck_session::Client> {
        let address = self.address.as_ref()?;
        Some(self.own_client(directory, address.socket, &address.token))
    }
    /// This room's own client, dialling `socket` (the room's own address,
    /// or in a test a link that can be cut).
    fn own_client(
        &self,
        directory: &Path,
        socket: SocketAddr,
        token: &str,
    ) -> peck_session::Client {
        peck_session::Client::dial_as(directory, socket, token, Some(&self.own_key))
            .with_reconnect()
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
    /// Hand rider `id` a pass back to this Keep, over the room link.
    pub fn send_keep_pass(&self, id: u64, secret: [u8; 32]) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::KeepPass(id, secret));
        }
    }
    /// Ask the room to play its next match with `rules`: taken in its lobby
    /// before the countdown or on the results, refused mid-match (see
    /// `Host::set_rules`). Nothing is sent when they are what was last asked;
    /// `true` when they were sent.
    pub fn set_rules(&mut self, rules: Rules) -> bool {
        if rules != self.asked
            && let Some(start) = &self.start
            && start.try_send(Command::SetRules(rules)).is_ok()
        {
            self.asked = rules;
            return true;
        }
        false
    }
    /// Return every rider to this room's lobby once the match has finished.
    pub fn rematch(&self, seed: u64) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::Rematch(seed));
        }
    }

    /// Tests: run the match on past its clock, to its result.
    #[cfg(test)]
    pub fn finish_match(&self) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::FinishMatch);
        }
    }

    /// The window's own client sits in seat `id`: guests see it as the
    /// host's player, under the room's key.
    pub fn set_own_seat(&mut self, id: u64) {
        if self.own_seat != Some(id)
            && let Some(start) = &self.start
            && start.try_send(Command::OwnSeat(id)).is_ok()
        {
            self.own_seat = Some(id);
        }
    }

    /// Remove rider `id` from the room ("The host removed you from this
    /// room."); with `block`, turn them away for the room's life. Never the
    /// window's own seat.
    pub fn remove(&self, id: u64, block: bool) {
        if self.own_seat != Some(id)
            && let Some(start) = &self.start
        {
            let _ = start.try_send(Command::Remove(id, block));
        }
    }

    /// Pass this player's "I have added you" to the seated rider whose
    /// runtime key is `to`.
    pub fn send_added_you(&self, to: [u8; 32], statement: String) {
        if let Some(start) = &self.start {
            let _ = start.try_send(Command::AddedYou(to, statement));
        }
    }

    /// List this internet room publicly (see `peck_session::public_rooms`),
    /// or take the listing down.
    pub fn list_publicly(&mut self, on: bool) {
        if self.online.is_some()
            && let Some(start) = &self.start
            && start.try_send(Command::ListPublicly(on)).is_ok()
        {
            // Shown at once; the room's own answer follows.
            self.listed = if on { Listed::Waiting } else { Listed::Off };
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
                Ok(Update::Admitted(admitted)) => self.admitted = admitted,
                Ok(Update::Listed(listed)) => self.listed = listed,
                Ok(Update::Seats(events)) => {
                    self.seat_events.extend(events);
                    let excess = self.seat_events.len().saturating_sub(64);
                    self.seat_events.drain(..excess);
                }
                Ok(Update::Held(held)) => self.held = held,
                Ok(Update::Rules(rules)) => {
                    self.rules = rules;
                    self.rules_refused = None;
                }
                Ok(Update::RulesRefused(why)) => self.rules_refused = Some(why),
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
    let mut announced: Option<String> = None;
    let mut online = Online::default();
    let mut relays_checked = Instant::now();
    let mut recording_failed = host.runner.recording_error().is_some();
    let mut personas = BTreeMap::new();
    let mut public = Public::default();
    let mut held_seats: Vec<u64> = Vec::new();
    loop {
        match commands.recv_timeout(next.saturating_duration_since(Instant::now())) {
            Ok(Command::StartGrid) => host.start_grid(),
            Ok(Command::OwnSeat(id)) => host.set_own_seat(id),
            Ok(Command::ListPublicly(on)) => public.switch(on, directory, updates),
            Ok(Command::Remove(id, block)) => {
                if host.remove(id, block) {
                    eprintln!(
                        "room: removed rider {id}{}",
                        if block { " and blocked them" } else { "" }
                    );
                }
            }
            Ok(Command::AddedYou(to, statement)) => {
                host.send_added_you(to, &statement);
            }
            Ok(Command::KeepPass(id, secret)) => {
                if host.send_keep_pass(id, &secret) {
                    crate::diag!("passes: sent rider {id} a pass back");
                }
            }
            Ok(Command::SetRules(rules)) => {
                let path = host.runner.path.clone();
                match host.set_rules(rules) {
                    Ok(applied) => {
                        let _ = updates.send(Update::Rules(applied));
                        // In the lobby the waiting match was dealt again.
                        if host.runner.path != path {
                            let error = host.runner.recording_error().map(str::to_owned);
                            recording_failed = error.is_some();
                            let _ =
                                updates.send(Update::Recording(host.runner.path.clone(), error));
                        }
                    }
                    Err(why) => {
                        let _ = updates.send(Update::RulesRefused(why.to_string()));
                    }
                }
            }
            Ok(Command::Rematch(seed)) => {
                if host.rematch(directory, seed)? {
                    let error = host.runner.recording_error().map(str::to_owned);
                    recording_failed = error.is_some();
                    let _ = updates.send(Update::Recording(host.runner.path.clone(), error));
                }
            }
            #[cfg(test)]
            Ok(Command::FinishMatch) => host.runner.game.tick_no += peck_session::MATCH_TICKS,
            Err(mpsc::RecvTimeoutError::Disconnected) => return host.runner.flush(),
            Err(mpsc::RecvTimeoutError::Timeout) => {
                host.poll()?;
                host.notices.clear();
                let events = host.take_seat_events();
                if !events.is_empty() {
                    let _ = updates.send(Update::Seats(events));
                }
                let now_held: Vec<u64> = host.held_seats().into_iter().map(|(id, _)| id).collect();
                if now_held != held_seats {
                    held_seats.clone_from(&now_held);
                    let _ = updates.send(Update::Held(now_held));
                }
                let token = host.handle.lan_token();
                if announced.as_ref() != Some(&token)
                    && let Some(address) = host.handle.local_addr()
                {
                    announced = Some(token);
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
                    let admitted: BTreeMap<u64, InviteId> = personas
                        .keys()
                        .filter_map(|&id| Some((id, host.admitted_by(id)?)))
                        .collect();
                    let _ = updates.send(Update::Admitted(admitted));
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
                public.tick(host, updates);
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

/// The room's public listing, on the authority thread. Dropped with the
/// thread, which takes the listing down.
#[derive(Default)]
struct Public {
    lister: Option<Lister>,
    at: Option<Instant>,
    told: Option<Listed>,
}

impl Public {
    fn switch(&mut self, on: bool, directory: &Path, updates: &mpsc::Sender<Update>) {
        match (on, self.lister.is_some()) {
            (true, false) => self.lister = Some(Lister::on_relays(directory)),
            // Dropping it retracts the listing.
            (false, true) => self.lister = None,
            _ => {}
        }
        self.at = None;
        if !on {
            self.told = Some(Listed::Off);
            let _ = updates.send(Update::Listed(Listed::Off));
        }
    }

    /// Four times a second: keep the listing in step with the room.
    fn tick(&mut self, host: &Host, updates: &mpsc::Sender<Update>) {
        let Some(lister) = &mut self.lister else {
            return;
        };
        let now = Instant::now();
        if self
            .at
            .is_some_and(|at| now.duration_since(at) < Duration::from_millis(250))
        {
            return;
        }
        self.at = Some(now);
        lister.tick(now, crate::account::unix_now(), host.public_ad().as_ref());
        if self.told != Some(lister.state()) {
            self.told = Some(lister.state());
            let _ = updates.send(Update::Listed(lister.state()));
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
            Err(e) => crate::diag!(
                "passes: couldn't hold pass {}: {e}",
                crate::passes::id_hex(id)
            ),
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

    /// A Keep's LAN room: a guest pass gets someone on this network in, the
    /// use is written down before the seat, and the room can hand a rider a
    /// pass back.
    #[test]
    fn a_lan_keep_takes_passes_and_hands_one_back() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("peck-host-keep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory)?;
        let passes = crate::passes::Passes::open(&directory);
        let host_key = fray_net::Identity::load_or_create(&directory)?
            .pubkey()
            .to_bytes();
        let now = crate::account::unix_now();
        let made = passes.new_guest("Cousin", now, &host_key)?;
        let Some(crate::keeps::Pass::Join { secret, .. }) = crate::keeps::pass_in_text(&made.link)
        else {
            panic!("a pass link");
        };
        let mut host = DesktopHost::open_as(
            &directory,
            Rules::default(),
            42,
            false,
            None,
            Some(passes.clone()),
        )?;
        until(|| {
            host.poll()?;
            Ok(host.address.is_some())
        })?;
        // The room takes a moment to hold the pass.
        thread::sleep(Duration::from_millis(300));
        let address = host.address.as_ref().unwrap().socket;
        let cousin = fray_net::Identity::ephemeral();
        let mut rider = Client::invite_lan_as(
            &directory,
            address,
            host_key,
            &secret,
            peck_session::utc_day(),
            &cousin,
        );
        until(|| {
            rider.poll()?;
            host.poll()?;
            Ok(rider.id.is_some() && !host.admitted.is_empty())
        })?;
        let id = rider.id.unwrap();
        assert_eq!(host.admitted.get(&id).copied(), Some(made_id(&made.id)));
        let rows = passes.rows(now, &host_key, &|h| h.into());
        assert_eq!(
            rows[0].who,
            format!(
                "Guest pass · used by {}",
                crate::keeps::hex(&cousin.pubkey().to_bytes())
            )
        );

        // A plain LAN join still works beside it.
        let token = host.address.as_ref().unwrap().token.clone();
        let mut walk_in = Client::dial(&directory, address, &token);
        until(|| {
            walk_in.poll()?;
            host.poll()?;
            Ok(walk_in.id.is_some())
        })?;
        let walk_in_id = walk_in.id.unwrap();
        assert!(!host.admitted.contains_key(&walk_in_id));

        // A pass back, over the room link.
        let back = passes
            .give_back(
                None,
                &crate::keeps::hex(&host.personas[&walk_in_id].pubkey),
                "",
                now,
            )?
            .expect("a new pass");
        host.send_keep_pass(walk_in_id, back);
        until(|| {
            walk_in.poll()?;
            rider.poll()?;
            Ok(!walk_in.keep_passes.is_empty())
        })?;
        assert_eq!(walk_in.keep_passes, vec![(host_key, back)]);
        assert!(rider.keep_passes.is_empty(), "only to its rider");
        drop((rider, walk_in));
        drop(host);
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
    }

    fn made_id(hex: &str) -> peck_session::InviteId {
        crate::passes::parse_id(hex).unwrap()
    }

    /// The lobby's rules reach the room: its own player and a guest see
    /// the new arena and twists, the waiting match is dealt again (its empty
    /// recording goes), and the same rules again send nothing.
    #[test]
    fn the_lobby_changes_the_next_match() -> Result<()> {
        use peck_session::{ArenaId, Mode, Twists};
        let directory =
            std::env::temp_dir().join(format!("peck-host-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        let start = Rules {
            map: ArenaId::ALL[0],
            ..Rules::default()
        };
        let mut host = DesktopHost::open(&directory, start, 42, false)?;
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
            Ok(riders
                .iter()
                .all(|rider| rider.room_rules().is_some_and(|r| r == &start.into())))
        })?;
        let first = host.recording_path.clone();
        assert!(first.exists());
        let rules = Rules {
            map: ArenaId::Mesa,
            mode: Mode::Teams,
            twists: Twists(Twists::NOBODY_DIES),
            bots: 2,
            difficulty: 2,
            ..start
        };
        host.set_rules(rules);
        until(|| {
            host.poll()?;
            for rider in &mut riders {
                rider.poll()?;
            }
            Ok(host.rules == rules
                && host.recording_path != first
                && riders.iter().all(|rider| {
                    rider.room_rules() == Some(&rules.into())
                        && rider.lobby.as_ref().is_some_and(|l| {
                            (l.arena, l.mode, l.bots, l.seats)
                                == (ArenaId::Mesa, Mode::Teams, 2, 14)
                        })
                }))
        })?;
        assert!(!first.exists(), "the empty recording went");
        assert!(host.rules_refused.is_none());
        // Started, the room keeps its rules until the next lobby.
        host.start_grid();
        until(|| {
            for rider in &mut riders {
                rider.poll()?;
            }
            Ok(riders.iter().all(|rider| {
                rider
                    .view
                    .latest
                    .as_ref()
                    .is_some_and(|s| s.arena.map == ArenaId::Mesa)
            }))
        })?;
        host.set_rules(Rules::default());
        until(|| {
            host.poll()?;
            Ok(host.rules_refused.is_some())
        })?;
        assert_eq!(host.rules, rules);
        drop(riders);
        drop(host);
        let _ = std::fs::remove_dir_all(&directory);
        Ok(())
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

    /// Round 20: the host's whole process stalls ~8 s (a laptop lid, a swap
    /// storm). Its window's link to its own room times out. The room keeps
    /// running, the other guest keeps its seat, and the window's client dials
    /// back into the seat the room held for it, frags and all.
    ///
    /// The window client is not polled for 8 s, past the 6 s link timeout.
    /// Its link runs on the network threads, which a real stall stops too:
    /// here a shaper cuts it for those 8 s instead.
    #[test]
    fn the_room_survives_its_own_window_stalling_past_the_link_timeout() -> Result<()> {
        use fray_netlab::shaper::{DirProfile, Profile, Shaper};
        use peck_session::{Input, SeatChange, Twists};
        let directory =
            std::env::temp_dir().join(format!("peck-host-stall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&directory);
        // Furthest run scores the metres ridden: riding forward scores frags.
        let rules = Rules {
            bots: 0,
            seats: 4,
            twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
            ..Rules::default()
        };
        let mut host = DesktopHost::open(&directory, rules, 9, false)?;
        until(|| {
            host.poll()?;
            Ok(host.address.is_some())
        })?;
        let (socket, token) = {
            let a = host.address.as_ref().unwrap();
            (a.socket, a.token.clone())
        };
        let shaper = Shaper::spawn(socket, Profile::both(DirProfile::CLEAN), 5)?;
        let mut window = host.own_client(&directory, shaper.front_addr(), &token);
        let mut guest = Client::dial(&directory, socket, &token);
        // Riding a wide circle: never pinned on a wall, always scoring.
        let mut heading: i16 = 0;
        // One pass of the window's frame: the room, then each client.
        let mut seat_news = Vec::new();
        let mut pass = |host: &mut DesktopHost,
                        window: Option<&mut Client>,
                        guest: &mut Client|
         -> Result<()> {
            host.poll()?;
            seat_news.append(&mut host.seat_events);
            if let Some(w) = window {
                w.poll()?;
                if let Some(id) = w.id {
                    host.set_own_seat(id);
                }
                heading = heading.wrapping_add(40);
                w.step(Input {
                    forward: 1,
                    yaw: heading,
                    ..Input::default()
                });
            }
            guest.poll()?;
            guest.step(Input::default());
            Ok(())
        };
        until(|| {
            pass(&mut host, Some(&mut window), &mut guest)?;
            Ok([&window, &guest].iter().all(|c| {
                c.lobby
                    .as_ref()
                    .is_some_and(|lobby| lobby.riders.len() == 2)
            }))
        })?;
        host.start_grid();
        let own = window.id.expect("seated");
        let other = guest.id.expect("seated");
        let frags = |c: &Client, id| c.view.scores.get(&id).map_or(0, |s| s.frags);
        let deadline = Instant::now() + Duration::from_secs(60);
        while frags(&window, own) < 2 {
            assert!(
                Instant::now() < deadline,
                "the host's rider never scored: {:?} {:?}",
                window.view.scores,
                window.view.latest.as_ref().map(|s| (s.tick, s.own.pos))
            );
            pass(&mut host, Some(&mut window), &mut guest)?;
            thread::sleep(Duration::from_millis(15));
        }
        let before = frags(&window, own);
        // The stall: 8 s with the window's link cut and its client unpolled.
        shaper.set_offline(true);
        let stall = Instant::now() + Duration::from_secs(8);
        let guest_tick = guest.view.latest.as_ref().map_or(0, |s| s.tick);
        while Instant::now() < stall {
            pass(&mut host, None, &mut guest)?;
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            host.held.contains(&own),
            "the room holds its own window's seat: {:?}",
            host.held
        );
        assert!(
            guest.view.latest.as_ref().map_or(0, |s| s.tick) > guest_tick + 300,
            "the match ran on for the other guest"
        );
        shaper.set_offline(false);
        // The window wakes: its client sees the link gone and dials back,
        // with no press from anyone.
        let mut reconnected = false;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            pass(&mut host, Some(&mut window), &mut guest)?;
            reconnected |= window.reconnecting().is_some();
            if reconnected && window.reconnecting().is_none() {
                break;
            }
            assert!(Instant::now() < deadline, "the window never got back in");
            thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(window.id, Some(own), "the same seat");
        assert_eq!(guest.id, Some(other), "the other guest kept its seat");
        // The frags come back with the standings, and the match goes on.
        let back_at = window.view.latest.as_ref().map_or(0, |s| s.tick);
        let deadline = Instant::now() + Duration::from_secs(20);
        while !window.view.scores.contains_key(&own)
            || window.view.latest.as_ref().map_or(0, |s| s.tick) < back_at + 60
        {
            assert!(Instant::now() < deadline, "no match after the reconnect");
            pass(&mut host, Some(&mut window), &mut guest)?;
            thread::sleep(Duration::from_millis(15));
        }
        assert!(
            frags(&window, own) >= before,
            "frags: {before} before the stall, {} after",
            frags(&window, own)
        );
        assert!(
            seat_news
                .iter()
                .any(|e| e.id == own && e.change == SeatChange::Dropped)
        );
        assert!(
            seat_news
                .iter()
                .any(|e| e.id == own && e.change == SeatChange::Back)
        );
        assert!(
            !seat_news
                .iter()
                .any(|e| e.id == other && e.change != SeatChange::Joined),
            "nothing happened to the other guest's seat: {seat_news:?}"
        );
        drop((window, guest, shaper));
        drop(host);
        let _ = std::fs::remove_dir_all(directory);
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
            Ok(guests
                .iter()
                .all(|g| g.riders().len() == 1 && g.host_shares_riders))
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
