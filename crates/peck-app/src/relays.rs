//! The player's Nostr relays, chosen in the game (Settings → Relays).
//!
//! Two lists, each saved in the data folder and applied at once:
//! - **Game relays** (`relays.txt`): internet room codes, My Signet's
//!   messages once signed in, contact names and invites.
//! - **Sign-in relays** (`signin-relays.txt`): where Sign in with My Signet
//!   looks first. The game relays follow them, so an empty list means "sign
//!   in through my game relays only".
//!
//! A list equal to its defaults is saved by deleting its file, so a later
//! release's defaults apply. `PECK_RELAYS` still overrides the game list for
//! one run; the page then shows the list but won't change it.
//!
//! "Check" opens a websocket to each relay and asks it one small question
//! (a REQ that it should answer with EOSE), so a dot says whether the relay
//! really answers, not just whether its host resolves.
//!
//! "Test relays" goes further, and only when pressed: it sends one
//! short-lived throwaway event of each kind the game uses to each relay and
//! reads it back ([`crate::relay_test`]). What it finds is saved, shown on
//! each row, and public rooms and the daily board skip a relay that refuses
//! their kind.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::relay_test::{RelayReport, test_all};
use decented_signet::relay::{Connector, Task};
use peck_session::{KindResult, KindVerdict};

pub use peck_session::RELAY_FILE;
/// The sign-in list's file in the data folder.
pub const SIGNIN_FILE: &str = "signin-relays.txt";
/// The most relays one list takes.
pub const MAX_RELAYS: usize = 16;
/// Where Sign in with My Signet looks first by default (relay.primal.net is
/// My Signet's own), as Twang Thang and Stampede do.
pub const DEFAULT_SIGNIN: [&str; 3] = [
    "wss://relay.primal.net",
    "wss://relay.nostrcheck.me",
    "wss://relay.ditto.pub",
];
/// Relays that must never carry game traffic: the owner's private signer
/// relay only takes the signer's own kinds and would refuse everything else.
const PRIVATE: [&str; 1] = ["relay.decented.org"];
/// How long one check may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(6);

/// Which list.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Which {
    Game,
    SignIn,
}

impl Which {
    fn file(self) -> &'static str {
        match self {
            Which::Game => RELAY_FILE,
            Which::SignIn => SIGNIN_FILE,
        }
    }

    pub fn defaults(self) -> Vec<String> {
        match self {
            Which::Game => peck_session::DEFAULT_RELAYS.map(String::from).to_vec(),
            Which::SignIn => DEFAULT_SIGNIN.map(String::from).to_vec(),
        }
    }

    /// The fewest relays the list may hold.
    fn min(self) -> usize {
        match self {
            Which::Game => 1,
            Which::SignIn => 0,
        }
    }
}

/// What the last check of a relay found.
#[derive(Clone, Debug, PartialEq)]
pub enum Probe {
    Checking,
    /// It answered, after this many milliseconds.
    Answered(u32),
    /// It didn't; why, in a few words.
    Failed(String),
}

pub struct Relays {
    dir: PathBuf,
    game: Vec<String>,
    signin: Vec<String>,
    /// `PECK_RELAYS` is set: the game list comes from it this run.
    env_locked: bool,
    probes: Arc<Mutex<HashMap<String, Probe>>>,
    /// The list the page shows.
    pub tab: Which,
    /// One line for the player: what the last action came to, and whether
    /// it went wrong.
    pub notice: Option<(String, bool)>,
    /// Bumped on every change, so the account knows to re-open on the new lists.
    pub generation: u64,
    /// What the last "Test relays" found, as saved.
    tested: Vec<KindResult>,
    /// A "Test relays" under way.
    testing: Option<Task<Vec<RelayReport>>>,
}

impl Relays {
    pub fn load(dir: &Path) -> Relays {
        Relays {
            dir: dir.to_owned(),
            game: peck_session::relays(dir),
            signin: signin_relays(dir),
            env_locked: std::env::var("PECK_RELAYS")
                .is_ok_and(|v| !peck_session::parse_relays(&v).is_empty()),
            probes: Arc::default(),
            tab: Which::Game,
            notice: None,
            generation: 0,
            tested: peck_session::load_relay_tests(dir),
            testing: None,
        }
    }

    pub fn list(&self, which: Which) -> &[String] {
        match which {
            Which::Game => &self.game,
            Which::SignIn => &self.signin,
        }
    }

    pub fn game(&self) -> &[String] {
        &self.game
    }

    pub fn signin(&self) -> &[String] {
        &self.signin
    }

    /// The game list can't be changed here this run (`PECK_RELAYS` is set).
    pub fn locked(&self, which: Which) -> bool {
        which == Which::Game && self.env_locked
    }

    pub fn is_default(&self, which: Which) -> bool {
        self.list(which) == which.defaults().as_slice()
    }

    /// What the last check of `url` found, if it was checked.
    pub fn probe(&self, url: &str) -> Option<Probe> {
        self.probes.lock().ok()?.get(url).cloned()
    }

    /// Add what the player typed to the list. Returns the relay as stored.
    pub fn add(&mut self, which: Which, input: &str) -> Result<String, String> {
        self.editable(which)?;
        let url = parse_relay_input(input)?;
        let list = self.list(which);
        if list.iter().any(|r| same_relay(r, &url)) {
            return Err("That relay is already in the list.".into());
        }
        if list.len() >= MAX_RELAYS {
            return Err(format!(
                "{MAX_RELAYS} relays is the most. Remove one first."
            ));
        }
        let mut next = list.to_vec();
        next.push(url.clone());
        self.set(which, next)?;
        self.check(&url);
        Ok(url)
    }

    pub fn remove(&mut self, which: Which, i: usize) -> Result<(), String> {
        self.editable(which)?;
        let list = self.list(which);
        if i >= list.len() {
            return Ok(());
        }
        if list.len() <= which.min() {
            return Err("Keep at least one relay.".into());
        }
        let mut next = list.to_vec();
        next.remove(i);
        self.set(which, next)
    }

    /// Move relay `i` one place up or down: the top is tried first.
    pub fn move_relay(&mut self, which: Which, i: usize, up: bool) -> Result<(), String> {
        self.editable(which)?;
        let mut next = self.list(which).to_vec();
        let j = if up {
            i.checked_sub(1)
        } else {
            i.checked_add(1)
        };
        match j {
            Some(j) if i < next.len() && j < next.len() => {
                next.swap(i, j);
                self.set(which, next)
            }
            _ => Ok(()),
        }
    }

    pub fn restore(&mut self, which: Which) -> Result<(), String> {
        self.editable(which)?;
        self.set(which, which.defaults())?;
        self.check_all(which);
        Ok(())
    }

    fn editable(&self, which: Which) -> Result<(), String> {
        if self.locked(which) {
            Err("PECK_RELAYS chooses these relays this run. Start the game without it to change them here.".into())
        } else {
            Ok(())
        }
    }

    /// Store and save a list.
    fn set(&mut self, which: Which, list: Vec<String>) -> Result<(), String> {
        save(&self.dir, which, &list)?;
        match which {
            Which::Game => self.game = list,
            Which::SignIn => self.signin = list,
        }
        self.generation += 1;
        Ok(())
    }

    /// Check every relay in the list that isn't being checked already.
    pub fn check_all(&mut self, which: Which) {
        for url in self.list(which).to_vec() {
            self.check(&url);
        }
    }

    /// Check one relay in the background. Unit tests never go online.
    pub fn check(&self, url: &str) {
        if cfg!(test) {
            return;
        }
        {
            let Ok(mut probes) = self.probes.lock() else {
                return;
            };
            if probes.get(url) == Some(&Probe::Checking) {
                return;
            }
            probes.insert(url.to_owned(), Probe::Checking);
        }
        let probes = self.probes.clone();
        let url = url.to_owned();
        let spawned = std::thread::Builder::new()
            .name("relay-check".into())
            .spawn({
                let probes = probes.clone();
                let url = url.clone();
                move || {
                    let found = probe(&url);
                    if let Ok(mut p) = probes.lock() {
                        p.insert(url, found);
                    }
                }
            });
        if spawned.is_err()
            && let Ok(mut p) = probes.lock()
        {
            p.insert(url, Probe::Failed("couldn't start the check".into()));
        }
    }

    /// "Test relays": send each relay in the list a throwaway event of every
    /// kind the game uses and read it back. Only ever on the player's press;
    /// unit tests never go online.
    pub fn test_relays(&mut self, which: Which) {
        if cfg!(test) {
            return;
        }
        self.test_with(which, Arc::new(decented_signet::relay::WsConnector));
    }

    /// [`Relays::test_relays`] through `connector`.
    pub fn test_with(&mut self, which: Which, connector: Arc<dyn Connector>) {
        let urls = self.list(which).to_vec();
        if self.testing.is_some() || urls.is_empty() {
            return;
        }
        self.notice = None;
        self.testing = Some(test_all(connector, urls, crate::account::unix_now()));
    }

    /// A test is under way.
    pub fn testing(&self) -> bool {
        self.testing.is_some()
    }

    /// Take in a finished test: save it, and say what it found.
    pub fn poll_tests(&mut self) {
        let Some(reports) = self.testing.as_ref().and_then(Task::poll) else {
            return;
        };
        self.testing = None;
        let records: Vec<KindResult> = reports.iter().flat_map(RelayReport::records).collect();
        if let Err(e) = peck_session::save_relay_tests(&self.dir, &records) {
            self.notice = Some((format!("Tested, but couldn't save the results: {e}"), true));
            self.tested
                .retain(|r| !records.iter().any(|n| same_relay(&n.url, &r.url)));
            self.tested.extend(records);
            return;
        }
        self.tested = peck_session::load_relay_tests(&self.dir);
        self.notice = Some(test_notice(&reports));
    }

    /// The kinds `url` carried at its last test, newest first per kind.
    pub fn tested(&self, url: &str) -> Vec<(u16, KindVerdict)> {
        let now = crate::account::unix_now();
        let mut out: Vec<(u16, KindVerdict, u64)> = Vec::new();
        for r in self
            .tested
            .iter()
            .filter(|r| same_relay(&r.url, url) && r.at + peck_session::TEST_FRESH > now)
        {
            match out.iter_mut().find(|(k, _, _)| *k == r.kind) {
                Some(o) if o.2 <= r.at => *o = (r.kind, r.verdict, r.at),
                Some(_) => {}
                None => out.push((r.kind, r.verdict, r.at)),
            }
        }
        out.into_iter().map(|(k, v, _)| (k, v)).collect()
    }

    /// Some check is still running.
    pub fn checking(&self) -> bool {
        self.probes
            .lock()
            .is_ok_and(|p| p.values().any(|v| *v == Probe::Checking))
    }
}

/// What a finished test says on the page.
fn test_notice(reports: &[RelayReport]) -> (String, bool) {
    let n = reports.len();
    let relays = |n: usize| if n == 1 { "relay" } else { "relays" };
    let down = reports.iter().filter(|r| !r.reached).count();
    let picky = reports
        .iter()
        .filter(|r| r.reached && r.kinds.iter().any(|(_, v)| v.refuses()))
        .count();
    let mut text = format!("Tested {n} {}.", relays(n));
    if picky == 0 && down == 0 {
        text.push_str(" Each carries every kind of message the game sends.");
        return (text, false);
    }
    if picky > 0 {
        text.push_str(&format!(
            " {picky} {} turned some kinds away (marked in the list); public rooms and the daily board skip a relay that refuses theirs.",
            relays(picky)
        ));
    }
    if down > 0 {
        text.push_str(&format!(" {down} couldn't be reached."));
    }
    (text, true)
}

/// The sign-in list: `signin-relays.txt`, else the defaults. A file holding no
/// relay (only comments) is an empty list: sign in through the game relays.
pub fn signin_relays(dir: &Path) -> Vec<String> {
    match std::fs::read_to_string(dir.join(SIGNIN_FILE)) {
        Ok(text) => peck_session::parse_relays(&text)
            .into_iter()
            .filter(|r| !is_private(r))
            .collect(),
        Err(_) => Which::SignIn.defaults(),
    }
}

fn save(dir: &Path, which: Which, list: &[String]) -> Result<(), String> {
    let path = dir.join(which.file());
    let failed = |e: std::io::Error| format!("Couldn't save the relays: {e}");
    if list == which.defaults().as_slice() {
        return match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(failed(e)),
            _ => Ok(()),
        };
    }
    let what = match which {
        Which::Game => "Game relays: internet rooms, My Signet, contact names and invites.",
        Which::SignIn => {
            "Sign-in relays: Sign in with My Signet tries these first, then the game relays."
        }
    };
    let mut text = format!(
        "# Pecking Order writes this file from Settings → Relays.\n# {what}\n# One wss:// address per line, the first tried first.\n"
    );
    for r in list {
        text.push_str(r);
        text.push('\n');
    }
    std::fs::create_dir_all(dir).map_err(failed)?;
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, text).map_err(failed)?;
    std::fs::rename(&tmp, &path).map_err(failed)
}

fn host_of(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    authority.rsplit_once(':').map_or(authority, |(h, _)| h)
}

fn is_private(url: &str) -> bool {
    let host = host_of(url).to_ascii_lowercase();
    PRIVATE
        .iter()
        .any(|p| host == *p || host.ends_with(&format!(".{p}")))
}

fn same_relay(a: &str, b: &str) -> bool {
    normalize(a) == normalize(b)
}

/// Lower-case scheme and host, no trailing slash, no default port.
fn normalize(url: &str) -> String {
    let url = url.trim().trim_end_matches('/');
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_owned();
    };
    let (authority, path) = rest.split_once('/').map_or((rest, ""), |(a, p)| (a, p));
    let scheme = scheme.to_ascii_lowercase();
    let mut authority = authority.to_ascii_lowercase();
    if scheme == "wss" && authority.ends_with(":443") {
        authority.truncate(authority.len() - 4);
    }
    if path.is_empty() {
        format!("{scheme}://{authority}")
    } else {
        format!("{scheme}://{authority}/{path}")
    }
}

/// What the player typed, as a relay address: `wss://host[:port][/path]` or a
/// bare host (`wss://` is added), normalised. Plain `ws://` is refused: it
/// would send room codes in the clear.
pub fn parse_relay_input(input: &str) -> Result<String, String> {
    const BAD: &str = "That doesn't look like a relay address. Try wss://relay.example.com";
    let t = input.trim();
    if t.is_empty() {
        return Err("Type a relay address first, such as wss://relay.example.com".into());
    }
    if t.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(BAD.into());
    }
    let full = match t.split_once("://") {
        Some((scheme, _)) if scheme.eq_ignore_ascii_case("wss") => t.to_owned(),
        Some(_) => return Err("Relays must use wss:// (encrypted).".into()),
        None => format!("wss://{t}"),
    };
    let rest = &full[full.find("://").map_or(0, |i| i + 3)..];
    if rest.contains(['?', '#', '\\', '@']) {
        return Err(BAD.into());
    }
    let authority = rest.split('/').next().unwrap_or(rest);
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port
        && !p.parse::<u32>().is_ok_and(|n| (1..=65535).contains(&n))
    {
        return Err(BAD.into());
    }
    let label_ok = |l: &str| {
        !l.is_empty()
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    if !(host.split('.').all(label_ok)
        && (host.contains('.') || host.eq_ignore_ascii_case("localhost")))
    {
        return Err(BAD.into());
    }
    let url = normalize(&full);
    if is_private(&url) {
        return Err(
            "That relay is private to its owner's signer: it won't carry game messages.".into(),
        );
    }
    Ok(url)
}

/// Open a websocket to `url`, ask for one event, and wait for an answer.
fn probe(url: &str) -> Probe {
    let rt = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(_) => return Probe::Failed("couldn't start the check".into()),
    };
    let _ = rustls::crypto::ring::default_provider().install_default();
    rt.block_on(async {
        match tokio::time::timeout(CHECK_TIMEOUT, ask(url)).await {
            Ok(Ok(ms)) => Probe::Answered(ms),
            Ok(Err(why)) => Probe::Failed(why),
            Err(_) => Probe::Failed("no answer".into()),
        }
    })
}

async fn ask(url: &str) -> Result<u32, String> {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message;
    let started = Instant::now();
    let (mut ws, _) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(|e| failure_text(&e.to_string()))?;
    let req = r#"["REQ","peck-check",{"kinds":[0],"limit":1}]"#;
    ws.send(Message::text(req))
        .await
        .map_err(|_| "closed the connection".to_owned())?;
    while let Some(msg) = ws.next().await {
        let msg = msg.map_err(|_| "closed the connection".to_owned())?;
        if let Message::Text(text) = msg {
            let text = text.as_str();
            if text.starts_with("[\"EOSE\"") || text.starts_with("[\"EVENT\"") {
                let ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
                let _ = ws.send(Message::text(r#"["CLOSE","peck-check"]"#)).await;
                let _ = ws.close(None).await;
                return Ok(ms);
            }
            if text.starts_with("[\"CLOSED\"") || text.starts_with("[\"NOTICE\"") {
                return Err("refused the request".into());
            }
        }
    }
    Err("closed the connection".into())
}

/// A websocket error, in a few words a player can act on.
fn failure_text(e: &str) -> String {
    let e = e.to_ascii_lowercase();
    if let Some(i) = e.find("http error: ") {
        let code: String = e[i + 12..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        return match code.chars().next() {
            Some('5') => format!("down ({code})"),
            Some('4') => format!("refused ({code})"),
            _ => "not a relay".into(),
        };
    }
    if e.contains("dns")
        || e.contains("resolve")
        || e.contains("lookup")
        || e.contains("name or service")
    {
        "no such address".into()
    } else if e.contains("refused") {
        "refused the connection".into()
    } else if e.contains("certificate") || e.contains("tls") {
        "secure connection failed".into()
    } else if e.contains("http") || e.contains("status") {
        "not a relay".into()
    } else if e.contains("unreachable") || e.contains("network") {
        "network unreachable".into()
    } else {
        "couldn't connect".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-relays-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn typed_addresses_are_cleaned_and_bad_ones_refused() {
        assert_eq!(
            parse_relay_input(" relay.example.com ").unwrap(),
            "wss://relay.example.com"
        );
        assert_eq!(
            parse_relay_input("WSS://Relay.Example.com:443/").unwrap(),
            "wss://relay.example.com"
        );
        assert_eq!(
            parse_relay_input("wss://r.example.com:7777/nostr").unwrap(),
            "wss://r.example.com:7777/nostr"
        );
        assert!(
            parse_relay_input("ws://relay.example.com")
                .unwrap_err()
                .contains("wss://")
        );
        for bad in [
            "",
            "relay",
            "wss://",
            "https://x.com",
            "wss://a b.com",
            "wss://x.com?y",
            "wss://-x.com",
            "wss://x.com:99999",
        ] {
            assert!(parse_relay_input(bad).is_err(), "{bad}");
        }
        assert!(
            parse_relay_input("wss://relay.decented.org")
                .unwrap_err()
                .contains("private")
        );
        assert!(parse_relay_input("RELAY.DECENTED.ORG").is_err());
    }

    #[test]
    fn lists_save_load_and_return_to_defaults() {
        let d = dir("save");
        let mut r = Relays::load(&d);
        if r.locked(Which::Game) {
            return; // PECK_RELAYS set in this environment
        }
        assert!(r.is_default(Which::Game) && r.is_default(Which::SignIn));
        assert!(r.add(Which::Game, "relay.example.com").is_ok());
        assert_eq!(
            r.add(Which::Game, "wss://RELAY.example.com/").unwrap_err(),
            "That relay is already in the list."
        );
        r.move_relay(Which::Game, r.game().len() - 1, true).unwrap();
        let saved = r.game().to_vec();
        assert_eq!(Relays::load(&d).game(), saved.as_slice());
        assert_eq!(peck_session::relays(&d), saved, "rooms read the same file");
        r.restore(Which::Game).unwrap();
        assert!(
            !d.join(RELAY_FILE).exists(),
            "defaults are saved by deleting the file"
        );
        assert!(Relays::load(&d).is_default(Which::Game));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_sign_in_list_may_be_emptied_but_the_game_list_may_not() {
        let d = dir("min");
        let mut r = Relays::load(&d);
        while !r.signin().is_empty() {
            r.remove(Which::SignIn, 0).unwrap();
        }
        assert!(d.join(SIGNIN_FILE).exists());
        assert!(
            signin_relays(&d).is_empty(),
            "an empty file is an empty list"
        );
        if !r.locked(Which::Game) {
            while r.game().len() > 1 {
                r.remove(Which::Game, 0).unwrap();
            }
            assert!(r.remove(Which::Game, 0).is_err());
        }
        r.restore(Which::SignIn).unwrap();
        assert_eq!(signin_relays(&d), Which::SignIn.defaults());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_hand_edited_private_relay_never_reaches_sign_in() {
        let d = dir("private");
        std::fs::write(
            d.join(SIGNIN_FILE),
            "wss://relay.decented.org\nwss://nos.lol\n",
        )
        .unwrap();
        assert_eq!(signin_relays(&d), vec!["wss://nos.lol".to_owned()]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn check_failures_read_plainly() {
        assert_eq!(
            failure_text("HTTP error: 503 Service Unavailable"),
            "down (503)"
        );
        assert_eq!(failure_text("HTTP error: 403 Forbidden"), "refused (403)");
        assert_eq!(
            failure_text("IO error: failed to lookup address information"),
            "no such address"
        );
        assert_eq!(
            failure_text("IO error: Connection refused (os error 111)"),
            "refused the connection"
        );
    }

    #[test]
    fn a_relay_that_is_not_there_fails_its_check() {
        assert!(matches!(
            probe("wss://no-such-relay.invalid"),
            Probe::Failed(_)
        ));
    }

    /// Needs the internet: `cargo test -p pecking-order relays_answer -- --ignored`.
    #[test]
    #[ignore]
    fn the_default_relays_answer() {
        for r in Which::Game.defaults() {
            println!("{r}: {:?}", probe(&r));
        }
    }
}
