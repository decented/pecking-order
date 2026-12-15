//! The optional My Signet account, copied from Twang Thang: sign-in (the
//! `?auth=1` App Link, or a `nostrconnect://` QR), the persona attestation
//! for this install's key, the contacts My Signet grants this game, the
//! played-with book and game invites.
//!
//! Everything here runs on `decented-signet`'s own runtime; nothing blocks the
//! frame. Nothing is logged that names a key, an invite secret or a
//! verification code.

#[cfg(any(test, debug_assertions))]
pub mod fake_signer;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use decented_signet::relay::FakeNetwork;
use decented_signet::{
    Contact, ContactsPairing, ContactsSync, FriendEvent, FriendHello, FriendLink, Invite,
    InviteInbox, InvitePayload, PairingEvent, PersonaInfo, PlayedWithEntry, RUNTIME_KEY_USED,
    SignIn, SignInEvent, Signet, SignetConfig, Task, verify_attestation,
};
use fray_net::Identity;
use nostr::PublicKey;
use peck_session::PeerPersona;

/// The attestation's `d` tag: which game a persona-to-install link is for.
pub const APP_ID: &str = "pecking-order";
/// The name My Signet shows when asking for approval.
pub const APP_NAME: &str = "Pecking Order";
/// The `origin` of Sign in with Signet, as Twang Thang's: signed into the
/// challenge and compared exactly. Nothing is hosted there.
pub const SIGNIN_ORIGIN: &str = "https://decented.org";
/// Where My Signet would send the player back after approving. My Signet
/// follows only `https://` callbacks today, so this one is dropped and the
/// player comes back by hand; the sign-in completes over the relay anyway.
pub const SIGNIN_CALLBACK: &str = "pecking-order://signin";
/// Sign in with Signet tries these first by default, then the player's game
/// relays. The player chooses both on Settings → Relays.
pub use crate::relays::DEFAULT_SIGNIN as SIGNIN_RELAYS;
/// Internet rooms need a signed-in, attested player. Off: anyone with the
/// code may host or join, as before. Turn on to match Twang Thang and
/// Stampede, which both require it.
pub const REQUIRE_SIGN_IN_ONLINE: bool = false;
/// How long a lobby invite stays good.
pub const INVITE_LIFETIME_SECS: u64 = 2 * 60 * 60;

pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where the sign-in stands, as the Account page shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum SignInStage {
    Idle,
    /// Finding a relay.
    Preparing,
    /// Waiting for the player to approve in My Signet.
    Approve,
    /// Approved; My Signet is signing this install's attestation.
    Signing,
    Done {
        warning: Option<String>,
    },
    Failed(String),
}

/// Contacts pairing, as the Contacts page shows it.
#[derive(Clone, Debug, PartialEq)]
pub enum PairStage {
    Idle,
    /// Links are out; waiting for My Signet.
    Waiting,
    /// Type this code into My Signet, then press Continue here.
    Code(String),
    Confirming,
    Failed(String),
}

/// A peer's persona as this install checked it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checked {
    pub info: PersonaInfo,
    pub name: String,
}

pub struct Account {
    data_dir: PathBuf,
    relays: Vec<String>,
    /// Where Sign in with My Signet looks first (Settings → Relays).
    signin_relays: Vec<String>,
    /// The relay lists changed while a sign-in or pairing was under way:
    /// re-open on them once it ends.
    relays_pending: bool,
    identity: Identity,
    signet: Signet,
    fake_net: Option<FakeNetwork>,
    #[cfg(any(test, debug_assertions))]
    fake: Option<fake_signer::FakeSigner>,
    sign_in: Option<SignIn>,
    other_way: bool,
    /// A pasted `bunker://` being signed in with: kept in memory only while
    /// that sign-in runs (a key retry needs it again), never logged or saved.
    bunker: Option<String>,
    key_retried: bool,
    pub stage: SignInStage,
    profile_task: Option<Task<Option<String>>>,
    pairing: Option<ContactsPairing>,
    pub pair: PairStage,
    contacts_task: Option<Task<Result<ContactsSync, String>>>,
    inbox: Option<InviteInbox>,
    /// Invites received while the game is open, newest last.
    pub invites: Vec<Invite>,
    sends: Vec<(String, Task<Result<(), String>>)>,
    /// One line for the player: what the last action came to.
    pub notice: Option<String>,
    /// Persona names: our contacts', the book's, else looked up (kind 0).
    names: HashMap<PublicKey, String>,
    lookups: Vec<PublicKey>,
    lookup: Option<(PublicKey, Task<Option<String>>)>,
    /// Friend-link work under way: adding a hello's sender, sending ours.
    friend_tasks: Vec<FriendTask>,
    /// Played with: riders shared a match with, on this computer only. A
    /// shortcut to Add friend; it grants nothing.
    played: crate::played::PlayedWith,
    /// Friends known to have added this player too, on this computer only.
    added_me: crate::added_me::AddedMe,
    /// "Added you" news not yet seen on the Friends page, as (persona hex,
    /// name), newest last.
    pub added_you: Vec<(String, String)>,
    /// The daily gorge's friends board, for one signed-in persona.
    daily: crate::daily_board::Board,
}

enum FriendTask {
    Accept(Task<Result<PlayedWithEntry, String>>),
    Send(Task<Result<(), String>>),
}

/// The scheme and host of a friend link this game shares.
pub const FRIEND_LINK_PREFIX: &str = "pecking-order://friend";

/// The line a copied friend link carries.
pub fn friend_copy_line(link: &FriendLink) -> String {
    format!(
        "Ride with me in Pecking Order: {}",
        link.encode(FRIEND_LINK_PREFIX)
    )
}

/// A friend link in pasted text (the link alone or the whole line), or why not.
pub fn friend_link_in(text: &str, now: u64) -> Result<FriendLink, &'static str> {
    use decented_signet::FriendLinkError as E;
    if text.len() > 8192 {
        return Err("That doesn't look like a friend link.");
    }
    FriendLink::find_in(text, now).map_err(|e| match e {
        E::NotFound => "No friend link found there.",
        E::Expired => "That friend link has expired.",
        _ => "That friend link isn't valid.",
    })
}

/// Is this launch argument a friend link (good or not)?
pub fn is_friend_link(arg: &str) -> bool {
    arg.trim()
        .to_ascii_lowercase()
        .starts_with(FRIEND_LINK_PREFIX)
}

fn signet_config(dir: &Path, relays: &[String], signin_relays: &[String]) -> SignetConfig {
    let mut c = SignetConfig::new(
        dir.join("signet"),
        APP_ID,
        APP_NAME,
        Some(SIGNIN_CALLBACK.to_string()),
    );
    c.signin_origin = Some(SIGNIN_ORIGIN.to_string());
    c.signin_relays = signin_relays.to_vec();
    if !relays.is_empty() {
        c.relays = relays.to_vec();
    }
    c
}

fn load_identity(dir: &Path) -> Identity {
    Identity::load_or_create(dir).unwrap_or_else(|e| {
        crate::diag!("identity: {e}; using a throwaway key");
        Identity::ephemeral()
    })
}

impl Account {
    /// Live, on the player's relays (Settings → Relays).
    pub fn open(data_dir: &Path, relays: &crate::relays::Relays) -> Account {
        let identity = load_identity(data_dir);
        let signet = Signet::open(
            signet_config(data_dir, relays.game(), relays.signin()),
            identity.keys().clone(),
        );
        let mut a = Self::assemble(data_dir, relays.game().to_vec(), identity, signet, None);
        a.signin_relays = relays.signin().to_vec();
        a
    }

    /// The player changed the relay lists: use them from now on. Re-opens the
    /// My Signet connection on them (the session resumes), or waits until a
    /// sign-in or contacts pairing under way has ended.
    pub fn use_relays(&mut self, game: &[String], signin: &[String]) {
        if self.relays == game && self.signin_relays == signin {
            return;
        }
        self.relays = game.to_vec();
        self.signin_relays = signin.to_vec();
        self.relays_pending = true;
        self.reopen_if_idle();
    }

    fn reopen_if_idle(&mut self) {
        if !self.relays_pending || self.sign_in.is_some() || self.pairing.is_some() {
            return;
        }
        self.relays_pending = false;
        let keys = self.identity.keys().clone();
        self.signet = match &self.fake_net {
            // The stand-in network has only its own relay.
            Some(net) => {
                Signet::with_connector(fake_config(&self.data_dir), keys, Arc::new(net.clone()))
            }
            None => Signet::open(
                signet_config(&self.data_dir, &self.relays, &self.signin_relays),
                keys,
            ),
        };
        self.inbox = None;
        self.profile_task = None;
        self.contacts_task = None;
        self.sends.clear();
        self.lookup = None;
        if self.signed_in() {
            self.signed_in_now();
        } else {
            self.publish_inbox_relays();
        }
    }

    /// On an in-memory relay network, with a stand-in My Signet serving
    /// `persona` when given (tests, and debug builds with
    /// `PECK_FAKE_SIGNET=NAME`). Release builds have no stand-in.
    #[cfg(any(test, debug_assertions))]
    pub fn with_fake_network(data_dir: &Path, net: FakeNetwork, persona: Option<&str>) -> Account {
        let identity = load_identity(data_dir);
        let signet = Signet::with_connector(
            fake_config(data_dir),
            identity.keys().clone(),
            Arc::new(net.clone()),
        );
        let mut a = Self::assemble(
            data_dir,
            vec![FAKE_RELAY.into()],
            identity,
            signet,
            Some(net.clone()),
        );
        a.fake = persona
            .filter(|p| !p.trim().is_empty())
            .map(|p| fake_signer::FakeSigner::start(&net, p));
        a
    }

    fn assemble(
        data_dir: &Path,
        relays: Vec<String>,
        identity: Identity,
        signet: Signet,
        fake_net: Option<FakeNetwork>,
    ) -> Account {
        let mut a = Account {
            data_dir: data_dir.to_owned(),
            relays,
            signin_relays: SIGNIN_RELAYS.map(String::from).to_vec(),
            relays_pending: false,
            identity,
            signet,
            fake_net,
            #[cfg(any(test, debug_assertions))]
            fake: None,
            sign_in: None,
            other_way: false,
            bunker: None,
            key_retried: false,
            stage: SignInStage::Idle,
            profile_task: None,
            pairing: None,
            pair: PairStage::Idle,
            contacts_task: None,
            inbox: None,
            invites: Vec::new(),
            sends: Vec::new(),
            notice: None,
            names: HashMap::new(),
            lookups: Vec::new(),
            lookup: None,
            friend_tasks: Vec::new(),
            played: crate::played::PlayedWith::open(data_dir, None),
            added_me: crate::added_me::AddedMe::open(data_dir, None),
            added_you: Vec::new(),
            daily: Default::default(),
        };
        a.publish_inbox_relays();
        if a.signed_in() {
            a.signed_in_now();
        }
        a
    }

    // ── Identity ──

    pub fn signed_in(&self) -> bool {
        self.signet.is_signed_in()
    }

    /// Signed in, and this install holds a live attestation.
    pub fn attested(&self) -> bool {
        self.signed_in() && self.signet.attestation_json().is_some()
    }

    /// May this player host or join an internet room? Always, unless
    /// [`REQUIRE_SIGN_IN_ONLINE`] is on.
    pub fn online_allowed(&self) -> bool {
        !REQUIRE_SIGN_IN_ONLINE || self.attested()
    }

    /// The persona's name (kind 0), else its short npub.
    pub fn display_name(&self) -> Option<String> {
        self.signet.display_name()
    }

    /// The key to play as, carrying the attestation: `None` while signed out
    /// (play then uses a throwaway key, as before).
    pub fn identity_for_play(&self) -> Option<Identity> {
        let att = self.signet.attestation_json()?;
        self.signed_in()
            .then(|| self.identity.clone().with_attestation(att))
    }

    fn publish_inbox_relays(&self) {
        let relays = if self.attested() {
            self.signet.inbox_relays()
        } else {
            Vec::new()
        };
        peck_session::set_inbox_relays(relays);
    }

    // ── Sign-in ──

    /// Start Sign in with Signet (`other_way` false: the `?auth=1` link) or
    /// the `nostrconnect://` QR (`other_way` true).
    pub fn begin_sign_in(&mut self, other_way: bool) {
        self.cancel_sign_in();
        self.other_way = other_way;
        self.bunker = None;
        self.key_retried = false;
        if !self.signed_in() && self.signet.sign_in_refusal().is_some() {
            self.rotate_identity();
        }
        self.sign_in = Some(self.start());
        self.stage = SignInStage::Preparing;
    }

    /// Sign in with a `bunker://` link the player pasted: their signer's own
    /// address. The signer may ask its person first; then it carries on as
    /// the other ways do.
    pub fn begin_sign_in_bunker(&mut self, uri: &str) {
        self.cancel_sign_in();
        self.other_way = false;
        self.bunker = Some(uri.trim().to_owned());
        self.key_retried = false;
        if !self.signed_in() && self.signet.sign_in_refusal().is_some() {
            self.rotate_identity();
        }
        self.sign_in = Some(self.start());
        self.stage = SignInStage::Preparing;
    }

    /// Signing in with a pasted `bunker://` (no link to open, no QR).
    pub fn signing_in_with_bunker(&self) -> bool {
        self.bunker.is_some()
    }

    fn start(&self) -> SignIn {
        if let Some(uri) = &self.bunker {
            return self.signet.sign_in_with_bunker(uri);
        }
        if self.other_way {
            self.signet.sign_in()
        } else {
            self.signet.sign_in_with_signet()
        }
    }

    pub fn cancel_sign_in(&mut self) {
        self.bunker = None;
        if let Some(si) = self.sign_in.take() {
            si.cancel();
        }
        if !matches!(self.stage, SignInStage::Done { .. }) {
            self.stage = SignInStage::Idle;
        }
    }

    /// The `https://mysignet.app/…` link to open (empty until a relay opened).
    pub fn app_link(&self) -> Option<String> {
        self.sign_in
            .as_ref()
            .map(|s| s.app_link().to_string())
            .filter(|l| !l.is_empty())
    }

    /// The `nostrconnect://` URI for the QR ("Sign in another way").
    pub fn nostrconnect_uri(&self) -> Option<String> {
        self.sign_in
            .as_ref()
            .filter(|s| s.has_qr())
            .map(|s| s.nostrconnect_uri().to_string())
    }

    /// The stand-in My Signet approves what is on screen (tests, debug builds).
    pub fn fake_approve(&self) -> bool {
        #[cfg(any(test, debug_assertions))]
        if let (Some(fake), Some(si)) = (&self.fake, &self.sign_in) {
            let link = if si.has_qr() {
                si.nostrconnect_uri()
            } else {
                si.app_link()
            };
            if !link.is_empty() {
                fake.approve(link);
                return true;
            }
        }
        false
    }

    fn poll_sign_in(&mut self) {
        let mut events = Vec::new();
        if let Some(si) = &self.sign_in {
            while let Some(ev) = si.poll() {
                events.push(ev);
            }
        }
        for ev in events {
            crate::diag!("sign-in: {}", event_kind(&ev));
            match ev {
                SignInEvent::AwaitingApproval => self.stage = SignInStage::Approve,
                SignInEvent::Connected { .. } | SignInEvent::AwaitingSignature => {
                    self.stage = SignInStage::Signing
                }
                SignInEvent::Attested { .. } => {
                    self.sign_in = None;
                    self.bunker = None;
                    self.stage = SignInStage::Done { warning: None };
                    self.signed_in_now();
                }
                SignInEvent::NoBunker { .. } => {
                    self.sign_in = None;
                    self.bunker = None;
                    self.stage = SignInStage::Done {
                        warning: Some("Signed in by name only: My Signet gave this persona no signer, so other riders can't confirm it's you.".into()),
                    };
                    self.signed_in_now();
                }
                SignInEvent::AttestationFailed { reason } => {
                    self.sign_in = None;
                    self.bunker = None;
                    self.stage = SignInStage::Done {
                        warning: Some(friendly(&reason)),
                    };
                    self.signed_in_now();
                }
                SignInEvent::Failed { reason } => {
                    // A key an earlier sign-in used: a new one, once.
                    if reason == RUNTIME_KEY_USED && !self.key_retried && !self.signed_in() {
                        self.key_retried = true;
                        self.rotate_identity();
                        self.sign_in = Some(self.start());
                        self.stage = SignInStage::Preparing;
                        break;
                    }
                    self.sign_in = None;
                    self.bunker = None;
                    self.stage = SignInStage::Failed(friendly(&reason));
                }
            }
        }
    }

    fn signed_in_now(&mut self) {
        self.profile_task = Some(self.signet.refresh_profile());
        if self.signet.has_contacts_grant() {
            self.contacts_task = Some(self.signet.refresh_contacts());
        }
        if self.signet.accepting_invites() {
            self.inbox = Some(self.signet.inbox());
        }
        self.publish_inbox_relays();
    }

    /// Sign out: forget the persona, its contacts grant and its session, and
    /// play on a new key, so nothing links this persona to the next one. The
    /// played-with book stays on this computer (it is theirs).
    pub fn sign_out(&mut self) {
        self.cancel_sign_in();
        self.cancel_pairing();
        let task = self.signet.sign_out();
        let _ = task.wait(std::time::Duration::from_secs(2));
        self.inbox = None;
        self.invites.clear();
        self.added_you.clear();
        self.sends.clear();
        self.profile_task = None;
        self.contacts_task = None;
        self.names.clear();
        self.lookups.clear();
        self.lookup = None;
        self.stage = SignInStage::Idle;
        self.notice = Some("Signed out.".into());
        self.rotate_identity();
        self.publish_inbox_relays();
    }

    /// A new install key, and the signet re-opened on it.
    fn rotate_identity(&mut self) {
        let key = self.data_dir.join("identity.key");
        if let Err(e) = std::fs::remove_file(&key)
            && e.kind() != std::io::ErrorKind::NotFound
        {
            crate::diag!("could not retire the install key: {e}");
        }
        self.identity = load_identity(&self.data_dir);
        let keys = self.identity.keys().clone();
        self.signet = match &self.fake_net {
            Some(net) => {
                Signet::with_connector(fake_config(&self.data_dir), keys, Arc::new(net.clone()))
            }
            None => Signet::open(
                signet_config(&self.data_dir, &self.relays, &self.signin_relays),
                keys,
            ),
        };
    }

    // ── Contacts ──

    pub fn has_contacts_grant(&self) -> bool {
        self.signet.has_contacts_grant()
    }

    /// The picker list: Kin, Kith, Ken, then untiered. Blocked contacts are
    /// never shown.
    pub fn contacts(&self) -> Vec<Contact> {
        self.signet.contacts()
    }

    /// The list is past My Signet's expiry: nobody is admitted by tier until
    /// it is refreshed (blocks still apply).
    pub fn contacts_stale(&self) -> bool {
        self.signet.contacts_stale(unix_now())
    }

    pub fn refreshing_contacts(&self) -> bool {
        self.contacts_task.is_some()
    }

    pub fn refresh_contacts(&mut self) {
        if self.signet.has_contacts_grant() && self.contacts_task.is_none() {
            self.contacts_task = Some(self.signet.refresh_contacts());
        }
    }

    /// Start pairing with My Signet's contacts. The link opens My Signet on
    /// the web; the QR is for My Signet on a phone.
    pub fn pair_contacts(&mut self) {
        self.cancel_pairing();
        match self.signet.pair_contacts() {
            Ok(p) => {
                self.pairing = Some(p);
                self.pair = PairStage::Waiting;
            }
            Err(e) => self.pair = PairStage::Failed(e),
        }
    }

    /// The pairing links, rebuilt first when they are getting old (My Signet
    /// refuses an old one): (web link, `signet-grant://` for the QR).
    pub fn pairing_links(&mut self) -> Option<(String, String)> {
        let p = self.pairing.as_mut()?;
        let _ = p.refresh_links_if_stale(unix_now());
        Some((p.links().web.clone(), p.links().uri.clone()))
    }

    /// My Signet said the code matched.
    pub fn confirm_pairing(&mut self) {
        if let Some(p) = &self.pairing {
            p.confirm();
            self.pair = PairStage::Confirming;
        }
    }

    pub fn cancel_pairing(&mut self) {
        if let Some(p) = self.pairing.take() {
            p.cancel();
        }
        self.pair = PairStage::Idle;
    }

    /// Drop the grant and the list here (revoke it in My Signet too).
    pub fn forget_contacts(&mut self) {
        self.signet.forget_contacts();
        self.notice = Some("Contacts forgotten here. Revoke the grant in My Signet too.".into());
    }

    fn poll_pairing(&mut self) {
        let mut events = Vec::new();
        if let Some(p) = &self.pairing {
            while let Some(ev) = p.poll() {
                events.push(ev);
            }
        }
        for ev in events {
            match ev {
                PairingEvent::AwaitingApproval => {
                    crate::diag!("contacts pairing: awaiting approval");
                    self.pair = PairStage::Waiting;
                }
                PairingEvent::VerificationCode { code } => {
                    crate::diag!("contacts pairing: verification code (not logged)");
                    self.pair = PairStage::Code(code);
                }
                PairingEvent::Paired { sync } => {
                    crate::diag!("contacts pairing: paired");
                    self.pairing = None;
                    self.pair = PairStage::Idle;
                    self.notice = Some(sync_text(&sync));
                }
                PairingEvent::Failed { reason } => {
                    crate::diag!("contacts pairing: failed");
                    self.pairing = None;
                    self.pair = PairStage::Failed(reason);
                }
            }
        }
    }

    // ── Riders met in rooms ──

    /// Check what a peer showed: its attestation must verify for the key its
    /// handshake proved, for this game, in date. Fray does not check it.
    pub fn check(&mut self, peer: &PeerPersona) -> Option<Checked> {
        let info = verify_peer(peer)?;
        let name = self.name_of(&info.persona);
        Some(Checked { info, name })
    }

    /// The name to show for a persona: our contact's, the book's, else a
    /// kind 0 lookup (queued; the short npub until it answers).
    pub fn name_of(&mut self, persona: &PublicKey) -> String {
        if let Some(c) = self.signet.contact_book().and_then(|b| {
            b.all()
                .iter()
                .find(|c| c.identities.contains(persona))
                .cloned()
        }) {
            return c.display_name;
        }
        if let Some(n) = self.names.get(persona) {
            return n.clone();
        }
        if let Some(e) = self
            .signet
            .played_with()
            .and_then(|b| b.by_persona(persona))
            .filter(|e| !e.name.is_empty())
        {
            return e.name;
        }
        if self.signed_in()
            && !self.lookups.contains(persona)
            && self.lookup.as_ref().is_none_or(|(k, _)| k != persona)
        {
            self.lookups.push(*persona);
        }
        decented_signet::contacts::short_npub(persona)
    }

    /// This install's runtime public key: what a Keep pass names when this
    /// player hosts. Kept in the data folder; signing out makes a new one.
    pub fn runtime_key(&self) -> [u8; 32] {
        self.identity.pubkey().to_bytes()
    }

    /// The key to join a Keep as: the signed-in one with its attestation, else
    /// this install's own (never a throwaway: a pass belongs to the first
    /// player who uses it, and they must be the same player next time).
    pub fn identity_for_keep(&self) -> Identity {
        self.identity_for_play()
            .unwrap_or_else(|| self.identity.clone())
    }

    /// Note a shared match with each signed-in rider who is already a friend
    /// (in the played-with book) or a My Signet contact. Everyone else is
    /// added only with Add friend.
    pub fn record_played_with(&mut self, peers: &[PeerPersona]) {
        let known: Vec<PeerPersona> = peers
            .iter()
            .filter(|p| {
                verify_peer(p).is_some_and(|info| {
                    self.is_friend(&info.persona) || self.is_contact(&info.persona)
                })
            })
            .cloned()
            .collect();
        self.record(&known);
    }

    // ── Played with (this computer only; grants nothing) ──

    fn played_list(&mut self) -> &mut crate::played::PlayedWith {
        let owner = self.signet.persona().map(|k| k.to_hex());
        if !self.played.is_open_for(&self.data_dir, owner.as_deref()) {
            self.played = crate::played::PlayedWith::open(&self.data_dir, owner.as_deref());
        }
        &mut self.played
    }

    /// Note one shared match with every signed-in rider in it (attestation
    /// verified, not this player). Friends or not: this list grants nothing.
    pub fn record_played(&mut self, peers: &[PeerPersona]) {
        if !self.signed_in() {
            return;
        }
        let me = self.signet.persona();
        let now = unix_now();
        for peer in peers {
            let Some(info) = verify_peer(peer) else {
                continue;
            };
            if me == Some(info.persona) {
                continue;
            }
            let name = self.name_of(&info.persona);
            let name = if name.starts_with("npub") {
                String::new()
            } else {
                name
            };
            self.played_list()
                .record(&info.persona.to_hex(), peer, &name, now);
        }
    }

    /// Played with, newest first, with names brought up to date.
    pub fn played_riders(&mut self) -> Vec<crate::played::Rider> {
        if !self.signed_in() {
            return Vec::new();
        }
        let riders = self.played_list().riders().to_vec();
        for r in &riders {
            if let Ok(pk) = PublicKey::from_hex(&r.persona) {
                let name = self.name_of(&pk);
                if !name.starts_with("npub") && name != r.name {
                    self.played_list().set_name(&r.persona, &name);
                }
            }
        }
        self.played_list().riders().to_vec()
    }

    /// Add friend from Played with: the same as from a room, while their
    /// sign-in (attestation) still holds.
    pub fn add_played(&mut self, persona_hex: &str) -> Result<String, String> {
        let rider = self
            .played_list()
            .riders()
            .iter()
            .find(|r| r.persona == persona_hex)
            .cloned()
            .ok_or("They're not on the list any more.")?;
        let peer = rider.peer().ok_or("Couldn't read their details.")?;
        if verify_peer(&peer).is_none() {
            return Err(
                "Their sign-in from that match has run out. Play them again, or send them a friend link."
                    .into(),
            );
        }
        self.add_friend(&peer)
    }

    // ── Added me: who has this player in their book (this computer only) ──

    fn added_list(&mut self) -> &mut crate::added_me::AddedMe {
        let owner = self.signet.persona().map(|k| k.to_hex());
        if !self.added_me.is_open_for(&self.data_dir, owner.as_deref()) {
            self.added_me = crate::added_me::AddedMe::open(&self.data_dir, owner.as_deref());
        }
        &mut self.added_me
    }

    /// Has this rider added you (said so in a room, sent you an invite, or
    /// added you from your friend link)?
    pub fn has_added_me(&mut self, persona: &PublicKey) -> bool {
        self.signed_in() && self.added_list().contains(&persona.to_hex())
    }

    /// Note that `persona` has added you; `true` when that is news.
    fn note_added_me(&mut self, persona: &PublicKey, how: crate::added_me::How) -> bool {
        if !self.signed_in() || self.signet.persona() == Some(*persona) {
            return false;
        }
        self.added_list().insert(&persona.to_hex(), how, unix_now())
    }

    /// "`name` added you", for the notices until the Friends page is seen.
    fn added_you_news(&mut self, persona: &PublicKey, name: String) {
        let hex = persona.to_hex();
        self.added_you.retain(|(k, _)| *k != hex);
        self.added_you.push((hex, name));
        if self.added_you.len() > 20 {
            self.added_you.remove(0);
        }
    }

    /// "I have added you", for a rider in this room whose host key is
    /// `room`: only for a signed-in rider you have added, and only while you
    /// are signed in with a live attestation (the statement is signed with
    /// the key it vouches for). The rider's runtime key and the statement.
    pub fn added_you_for(&self, peer: &PeerPersona, room: &[u8; 32]) -> Option<([u8; 32], String)> {
        if !self.attested() {
            return None;
        }
        let info = verify_peer(peer)?;
        if self.signet.persona() == Some(info.persona) || !self.is_friend(&info.persona) {
            return None;
        }
        let statement = crate::added_me::statement(
            self.identity.keys(),
            APP_ID,
            &info.persona,
            room,
            unix_now(),
        )?;
        Some((peer.pubkey, statement))
    }

    /// A statement the host passed on: if one of `riders` (the signed-in
    /// riders in this room, whose host key is `room`) really signed it for
    /// you, note that they have added you.
    pub fn take_added_you(&mut self, statement: &str, riders: &[PeerPersona], room: &[u8; 32]) {
        let Some(me) = self.signet.persona() else {
            return;
        };
        let Some(them) = crate::added_me::check(statement, riders, APP_ID, &me, room, unix_now())
        else {
            return;
        };
        if self.note_added_me(&them, crate::added_me::How::Room) {
            let name = clean(&self.name_of(&them));
            self.added_you_news(&them, name.clone());
            self.notice = Some(if self.is_friend(&them) {
                format!("{name} has added you too. You're friends both ways.")
            } else {
                format!("{name} has added you as a friend. Add them back to invite each other.")
            });
        }
    }

    pub fn forget_played(&mut self, persona_hex: &str) {
        self.played_list().remove(persona_hex);
    }

    pub fn clear_played(&mut self) {
        self.played_list().clear();
    }

    fn is_contact(&self, persona: &PublicKey) -> bool {
        self.signet.contact_book().is_some_and(|b| {
            b.all()
                .iter()
                .any(|c| !c.blocked && c.identities.contains(persona))
        })
    }

    /// In the played-with book: a friend this game can invite.
    pub fn is_friend(&self, persona: &PublicKey) -> bool {
        self.signet
            .played_with()
            .is_some_and(|b| b.by_persona(persona).is_some())
    }

    /// Add a rider met in a room as a friend: they go in the played-with
    /// book, so you can invite them. Their game lets your invites in once
    /// they have added you too.
    pub fn add_friend(&mut self, peer: &PeerPersona) -> Result<String, String> {
        if !self.signed_in() {
            return Err("Sign in with My Signet to add friends.".into());
        }
        let info = verify_peer(peer).ok_or("That rider isn't signed in with My Signet.")?;
        if self.signet.persona() == Some(info.persona) {
            return Err("That's you.".into());
        }
        self.record(std::slice::from_ref(peer));
        if !self.is_friend(&info.persona) {
            return Err("Couldn't add them. Try again after the next match.".into());
        }
        let name = self.name_of(&info.persona);
        self.notice = Some(format!(
            "{} added. Invites reach them once they've added you too.",
            clean(&name)
        ));
        Ok(name)
    }

    /// Take a friend out of the played-with book.
    pub fn remove_friend(&mut self, persona_hex: &str) {
        if let (Some(book), Ok(pk)) = (self.signet.played_with(), PublicKey::from_hex(persona_hex))
        {
            let _ = book.forget(&pk);
        }
        self.added_list().remove(persona_hex);
    }

    /// Invite a friend from the book into this internet room, by its code.
    pub fn invite_friend(
        &mut self,
        entry: &PlayedWithEntry,
        host_name: &str,
        code: &str,
    ) -> Result<(), String> {
        if entry.persona_key().is_some_and(|k| self.is_blocked(&k)) {
            return Err("My Signet doesn't let this game invite them.".into());
        }
        let name = friend_label(entry);
        let payload = InvitePayload {
            host_name: host_name.into(),
            code: code.into(),
            expires_at: unix_now() + INVITE_LIFETIME_SECS,
        };
        self.sends
            .push((name.clone(), self.signet.send_invite(entry, payload)));
        self.notice = Some(format!("Sending the invite to {name}…"));
        Ok(())
    }

    fn is_blocked(&self, persona: &PublicKey) -> bool {
        self.signet.contact_book().is_some_and(|b| {
            b.all()
                .iter()
                .any(|c| c.blocked && c.identities.contains(persona))
        })
    }

    // ── Friend links (friend-link-kit, as Twang Thang) ──

    /// A new friend link to this install, as the line to copy.
    pub fn create_friend_link(&mut self) -> Result<String, String> {
        let link = self.signet.create_friend_link()?;
        Ok(friend_copy_line(&link))
    }

    /// The name a friend link's hello carries for you.
    pub fn friend_name(&self) -> Option<String> {
        self.signet.friend_name()
    }

    /// Send your details to the owner of `link`.
    pub fn use_friend_link(&mut self, link: &FriendLink) -> Result<(), String> {
        if link.to == self.identity.pubkey() {
            return Err("That's your own friend link.".into());
        }
        if !self.attested() {
            return Err("Sign in with My Signet first.".into());
        }
        self.friend_tasks
            .push(FriendTask::Send(self.signet.use_friend_link(link)));
        self.notice = Some("Sending…".into());
        Ok(())
    }

    /// People who used one of your friend links and wait for Add or Decline.
    pub fn friend_hellos(&self) -> Vec<FriendHello> {
        self.signet.friend_hellos()
    }

    pub fn accept_hello(&mut self, id: &str) {
        self.friend_tasks
            .push(FriendTask::Accept(self.signet.accept_hello(id)));
    }

    pub fn decline_hello(&mut self, id: &str) {
        self.signet.decline_hello(id);
    }

    fn poll_friends(&mut self) {
        let mut i = 0;
        while i < self.friend_tasks.len() {
            let line = match &self.friend_tasks[i] {
                FriendTask::Accept(t) => t.poll().map(|r| match r {
                    Ok(e) => format!("{} added.", friend_label(&e)),
                    Err(e) => e,
                }),
                FriendTask::Send(t) => t.poll().map(|r| match r {
                    Ok(()) => "Sent. You'll be friends once they add you.".to_string(),
                    Err(e) => format!("Couldn't send: {e}"),
                }),
            };
            match line {
                Some(l) => {
                    self.friend_tasks.remove(i);
                    self.notice = Some(l);
                }
                None => i += 1,
            }
        }
        for ev in self.signet.take_friend_events() {
            match ev {
                FriendEvent::Added { name, persona } => {
                    self.note_added_me(&persona, crate::added_me::How::Link);
                    let who = if name.is_empty() {
                        decented_signet::contacts::short_npub(&persona)
                    } else {
                        clean(&name)
                    };
                    self.added_you_news(&persona, who.clone());
                    self.notice = Some(format!("{who} added you. You're friends now."));
                }
            }
        }
    }

    fn record(&mut self, peers: &[PeerPersona]) {
        let Some(book) = self.signet.played_with() else {
            return;
        };
        let now = unix_now();
        for peer in peers {
            let (Some(att), Ok(runtime)) = (
                peer.attestation.as_deref(),
                PublicKey::from_slice(&peer.pubkey),
            ) else {
                continue;
            };
            let Some(info) = verify_peer(peer) else {
                continue;
            };
            if self.signet.persona() == Some(info.persona) {
                continue;
            }
            let name = self.name_of(&info.persona);
            let name = if name.starts_with("npub") {
                String::new()
            } else {
                name
            };
            if let Err(e) = book.record(att, &runtime, &name, &peer.inbox_relays, now) {
                crate::diag!("played-with: not recorded ({e:?})");
            }
        }
    }

    /// Everyone in the played-with book.
    pub fn played_with(&self) -> Vec<PlayedWithEntry> {
        self.signet
            .played_with()
            .map(|b| b.list())
            .unwrap_or_default()
    }

    // ── The daily gorge's friends board (see `daily_board`) ──

    fn board(&mut self) -> &mut crate::daily_board::Board {
        let owner = self.signet.persona().map(|k| k.to_hex());
        if !self.daily.is_open_for(&self.data_dir, owner.as_deref()) {
            self.daily = crate::daily_board::Board::open(&self.data_dir, owner.as_deref());
        }
        &mut self.daily
    }

    /// Where the board sends and reads: this player's relays, as My Signet
    /// uses them (the in-memory network in tests).
    fn board_net(&self) -> crate::daily_board::Net {
        let connector: Arc<dyn decented_signet::relay::Connector> = match &self.fake_net {
            Some(net) => Arc::new(net.clone()),
            None => Arc::new(decented_signet::relay::WsConnector),
        };
        crate::daily_board::Net {
            connector,
            // Less any relay the player's last relay test found refusing the board.
            relays: peck_session::skip_refusing(
                &self.data_dir,
                crate::daily_board::KIND,
                self.signet.config().relays.clone(),
            ),
            timeout: self.signet.config().fetch_timeout,
        }
    }

    /// Turn the friends board on or off for the signed-in persona. On needs
    /// a live sign-in and sends today's best if there is one; off takes
    /// back what this install sent.
    pub fn set_daily_board(&mut self, on: bool) {
        if on && !self.attested() {
            self.notice = Some("Sign in with My Signet to share daily times with friends.".into());
            return;
        }
        let net = self.board_net();
        let keys = self.identity.keys().clone();
        let now = unix_now();
        self.board().set_on(on, &keys, &net, now);
        if on {
            let day = crate::ghost::today();
            if let Some(best) = crate::ghost::load_daily(&self.data_dir, day) {
                self.daily_publish(day, &best);
            }
        }
    }

    /// A new best on `day`'s daily gorge: shared with friends when the
    /// board is on, else only noted for the card.
    pub fn daily_publish(&mut self, day: u64, best: &crate::ghost::Ghost) {
        let net = self.board_net();
        let keys = self.identity.keys().clone();
        // Without a live attestation there is nothing to sign with.
        if self.attested() {
            self.board().publish(day, best, &keys, &net, unix_now());
        }
    }

    /// The Daily gorge card is showing `day`.
    pub fn daily_look(&mut self, day: u64) {
        if !self.attested() {
            return;
        }
        let net = self.board_net();
        let dir = self.data_dir.clone();
        self.board().look(day, &dir, &net);
    }

    /// Look again at the next [`Account::daily_look`].
    #[cfg(test)]
    pub fn daily_look_again(&mut self) {
        self.board().look_again();
    }

    /// What the Daily gorge card shows for `day`.
    pub fn daily_board_view(&mut self, day: u64) -> crate::daily_board::View {
        let available = self.attested();
        let personas: Vec<PublicKey> = self
            .board()
            .entries(day)
            .iter()
            .take(crate::daily_board::SHOWN)
            .map(|e| e.persona)
            .collect();
        let names: HashMap<PublicKey, String> = personas
            .into_iter()
            .map(|p| {
                let name = clean(&self.name_of(&p));
                (p, name)
            })
            .collect();
        self.board().view(day, available, |p| {
            names.get(p).cloned().unwrap_or_default()
        })
    }

    /// "Ride against": the ghost of the friend in that row of the card,
    /// with their name.
    pub fn daily_ghost(&mut self, day: u64, row: usize) -> Option<(String, crate::ghost::Ghost)> {
        if !self.attested() {
            return None;
        }
        let (persona, ghost) = self.board().ghost(day, row)?;
        Some((clean(&self.name_of(&persona)), ghost))
    }

    fn poll_daily(&mut self) {
        let owner = self.signet.persona().map(|k| k.to_hex());
        if !self.daily.is_open_for(&self.data_dir, owner.as_deref()) {
            return;
        }
        self.played_list();
        let net = self.board_net();
        let me = self.signet.persona();
        let (signet, played, keys) = (&self.signet, &self.played, self.identity.keys());
        self.daily
            .poll(unix_now(), || daily_known(signet, played, me), keys, &net);
    }

    // ── Invites ──

    /// The played-with entry an invite to `contact` would go to: the crate
    /// invites only people in the book, and the book is keyed by persona.
    pub fn entry_for(&self, contact: &Contact) -> Option<PlayedWithEntry> {
        let book = self.signet.played_with()?;
        contact.identities.iter().find_map(|k| book.by_persona(k))
    }

    /// Gift-wrap the room code to `contact`'s install (NIP-59, to their inbox
    /// relays only). Only contacts whose tier may be invited, and only those
    /// in the played-with book; for the rest, share the code by hand.
    pub fn invite(&mut self, contact: &Contact, host_name: &str, code: &str) -> Result<(), String> {
        if contact.blocked || !contact.tier.is_some_and(|t| t.may_invite()) {
            return Err("My Signet doesn't let this game invite them.".into());
        }
        if self.contacts_stale() {
            return Err("Your contacts are out of date. Refresh them first.".into());
        }
        let Some(entry) = self.entry_for(contact) else {
            return Err(format!(
                "{} hasn't played with you yet. Send them the room code instead.",
                contact.display_name
            ));
        };
        let payload = InvitePayload {
            host_name: host_name.into(),
            code: code.into(),
            expires_at: unix_now() + INVITE_LIFETIME_SECS,
        };
        self.sends.push((
            contact.display_name.clone(),
            self.signet.send_invite(&entry, payload),
        ));
        self.notice = Some(format!("Sending the invite to {}…", contact.display_name));
        Ok(())
    }

    /// Drop an invite from the list (joined or dismissed).
    pub fn dismiss_invite(&mut self, index: usize) {
        if index < self.invites.len() {
            self.invites.remove(index);
        }
    }

    // ── Frame ──

    /// Drive every flow one step. Call once a frame.
    pub fn poll(&mut self) {
        self.poll_sign_in();
        self.poll_pairing();
        self.poll_friends();
        self.poll_daily();
        self.reopen_if_idle();
        if let Some(t) = &self.profile_task
            && t.poll().is_some()
        {
            self.profile_task = None;
        }
        if let Some(t) = &self.contacts_task
            && let Some(r) = t.poll()
        {
            self.contacts_task = None;
            match r {
                Ok(sync) => {
                    if sync != ContactsSync::Unchanged {
                        self.notice = Some(sync_text(&sync));
                    }
                }
                Err(_) => {
                    self.notice = Some(
                        "Couldn't refresh your contacts. Open My Signet, then try again.".into(),
                    )
                }
            }
        }
        let mut invited_by = Vec::new();
        if let Some(inbox) = &self.inbox {
            let now = unix_now();
            while let Some(inv) = inbox.poll() {
                if let Some(book) = self.signet.played_with()
                    && let Some(runtime) = inv.new_runtime
                {
                    let _ = book.rekey(&inv.persona, &runtime, &inv.attestation, now);
                }
                // Only riders who have you in their book can invite you.
                if self.signet.still_admits(&inv) {
                    invited_by.push(inv.persona);
                }
                self.invites
                    .retain(|i| i.id != inv.id && i.persona != inv.persona);
                self.invites.push(inv);
            }
            self.invites
                .retain(|i| !i.is_expired(now) && self.signet.still_admits(i));
        }
        for persona in invited_by {
            self.note_added_me(&persona, crate::added_me::How::Invite);
        }
        let mut done = Vec::new();
        for (k, (name, t)) in self.sends.iter().enumerate() {
            if let Some(r) = t.poll() {
                done.push(k);
                self.notice = Some(match r {
                    Ok(()) => format!("Invite sent to {name}."),
                    Err(e) => format!("Couldn't invite {name}: {e}"),
                });
            }
        }
        for k in done.into_iter().rev() {
            self.sends.remove(k);
        }
        // Name lookups, one at a time on the persona connection.
        if let Some((k, t)) = &self.lookup
            && let Some(name) = t.poll()
        {
            if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
                self.names.insert(*k, n);
            }
            self.lookup = None;
        }
        if self.lookup.is_none() && !self.lookups.is_empty() {
            let k = self.lookups.remove(0);
            self.lookup = Some((k, self.signet.lookup_name(k)));
        }
    }
}

#[cfg(any(test, debug_assertions))]
const FAKE_RELAY: &str = fake_signer::FAKE_RELAY;
#[cfg(not(any(test, debug_assertions)))]
const FAKE_RELAY: &str = "wss://fake-signet.invalid";

fn fake_config(dir: &Path) -> SignetConfig {
    let mut cfg = signet_config(dir, &[FAKE_RELAY.to_string()], &[]);
    cfg.fetch_timeout = std::time::Duration::from_millis(400);
    // The fake network has only its own relay.
    cfg.signin_relays = Vec::new();
    cfg
}

/// The riders whose daily times count, with the runtime keys and
/// attestations this player holds for them: friends in the book, and My
/// Signet contacts met in a room. Blocked contacts and yourself never.
fn daily_known(
    signet: &Signet,
    played: &crate::played::PlayedWith,
    me: Option<PublicKey>,
) -> Vec<crate::daily_board::Known> {
    let book = signet.contact_book();
    let blocked = |p: &PublicKey| {
        book.as_ref().is_some_and(|b| {
            b.all()
                .iter()
                .any(|c| c.blocked && c.identities.contains(p))
        })
    };
    let contact = |p: &PublicKey| {
        book.as_ref().is_some_and(|b| {
            b.all()
                .iter()
                .any(|c| !c.blocked && c.identities.contains(p))
        })
    };
    let mut known = Vec::new();
    let mut add = |persona: &str, runtime: &str, attestation: &str, friend: bool| {
        let (Ok(persona), Ok(runtime)) =
            (PublicKey::from_hex(persona), PublicKey::from_hex(runtime))
        else {
            return;
        };
        if Some(persona) == me || blocked(&persona) || !(friend || contact(&persona)) {
            return;
        }
        known.push(crate::daily_board::Known {
            runtime,
            persona,
            attestation: attestation.to_owned(),
        });
    };
    if let Some(friends) = signet.played_with() {
        for e in friends.list() {
            add(&e.persona, &e.runtime, &e.attestation, true);
        }
    }
    for r in played.riders() {
        add(&r.persona, &r.runtime, &r.attestation, false);
    }
    known
}

/// A peer's attestation, checked for the key its handshake proved.
pub fn verify_peer(peer: &PeerPersona) -> Option<PersonaInfo> {
    let att = peer.attestation.as_deref()?;
    let runtime = PublicKey::from_slice(&peer.pubkey).ok()?;
    verify_attestation(APP_ID, att.as_bytes(), &runtime, unix_now()).ok()
}

/// A friend's name as the game shows it: the name they gave, else the short npub.
pub fn friend_label(entry: &PlayedWithEntry) -> String {
    if !entry.name.trim().is_empty() {
        return clean(&entry.name);
    }
    entry
        .persona_key()
        .map(|k| decented_signet::contacts::short_npub(&k))
        .unwrap_or_else(|| "A friend".into())
}

/// The verified persona names of a room's riders, by rider id.
pub fn roster_names(
    account: &mut Account,
    personas: &BTreeMap<u64, PeerPersona>,
) -> BTreeMap<u64, String> {
    personas
        .iter()
        .filter_map(|(&id, p)| account.check(p).map(|c| (id, c.name)))
        .collect()
}

/// A persona name for a menu line: no control characters, at most 24 characters.
pub fn clean(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let name = name.trim();
    if name.chars().count() <= 24 {
        name.to_string()
    } else {
        format!("{}…", name.chars().take(23).collect::<String>())
    }
}

fn sync_text(sync: &ContactsSync) -> String {
    match sync {
        ContactsSync::Unchanged => {
            "Contacts linked. My Signet hasn't shared the list yet; refresh in a moment.".into()
        }
        ContactsSync::Updated { contacts: 1 } => "1 contact from My Signet.".into(),
        ContactsSync::Updated { contacts } => format!("{contacts} contacts from My Signet."),
        ContactsSync::Revoked => "My Signet withdrew this game's access to your contacts.".into(),
    }
}

/// What to write in the log for an event: the kind only. Events carry keys,
/// and failure reasons can name a relay.
fn event_kind(ev: &SignInEvent) -> &'static str {
    match ev {
        SignInEvent::AwaitingApproval => "awaiting approval",
        SignInEvent::Connected { .. } => "connected",
        SignInEvent::AwaitingSignature => "awaiting signature",
        SignInEvent::Attested { .. } => "attested",
        SignInEvent::AttestationFailed { .. } => "attestation failed",
        SignInEvent::NoBunker { .. } => "no bunker",
        SignInEvent::Failed { .. } => "failed",
    }
}

/// A sign-in failure in the player's words (Twang Thang's wording).
fn friendly(reason: &str) -> String {
    if reason.starts_with(decented_signet::signin::ALL_RELAYS_FAILED) {
        return reason.replace(" \u{b7} ", "\n");
    }
    if reason.contains("closed the sign-in request") {
        return reason.to_string();
    }
    if reason.contains("didn't answer") || reason.to_lowercase().contains("timeout") {
        let base = "No answer from My Signet. If you pressed Deny or closed it, start again.";
        match reason.find("It was listening on") {
            Some(i) => format!("{base}\n{}", &reason[i..]),
            None => base.into(),
        }
    } else if reason.contains("said no") {
        "My Signet said no. You can try again any time.".into()
    } else if reason.contains("install's key") || reason.contains("install key") {
        "Couldn't start the sign-in on this computer. Try again.".into()
    } else if reason.contains("relays") {
        "Couldn't reach the relays. Check your connection, or choose other relays in Settings, under Relays.".into()
    } else {
        reason.to_string()
    }
}

/// Open a link in the system browser.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let r = std::process::Command::new("open").arg(url).spawn();
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let r = std::process::Command::new("xdg-open").arg(url).spawn();
    r.map(|_| ())
        .map_err(|_| "Couldn't open the browser. Copy the link instead.".into())
}

/// The deep link My Signet would call back on, or a launch argument naming it.
pub fn is_signin_link(arg: &str) -> bool {
    arg.get(..SIGNIN_CALLBACK.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(SIGNIN_CALLBACK))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-account-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sign_in(a: &mut Account, other_way: bool) {
        a.begin_sign_in(other_way);
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut approved = false;
        while !matches!(a.stage, SignInStage::Done { .. } | SignInStage::Failed(_)) {
            a.poll();
            if a.stage == SignInStage::Approve && !approved {
                approved = a.fake_approve();
            }
            assert!(Instant::now() < deadline, "sign-in stuck at {:?}", a.stage);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(a.stage, SignInStage::Done { warning: None });
    }

    #[test]
    fn signing_in_attests_the_play_key_and_signing_out_replaces_it() {
        let d = dir("signin");
        let net = FakeNetwork::new();
        let mut a = Account::with_fake_network(&d, net.clone(), Some("Alex"));
        assert!(!a.signed_in() && a.identity_for_play().is_none());
        assert!(
            a.online_allowed(),
            "internet rooms stay open to everyone by default"
        );
        sign_in(&mut a, false);
        assert!(a.attested());
        let id = a.identity_for_play().expect("an attested key");
        // A peer checking what this key showed sees the persona.
        let shown = PeerPersona {
            pubkey: id.pubkey().to_bytes(),
            attestation: id.attestation().map(str::to_owned),
            inbox_relays: vec![],
        };
        let info = verify_peer(&shown).expect("the attestation verifies");
        assert_eq!(info.persona, fake_signer::persona_keys("Alex").public_key());
        // Another key presenting it is refused.
        let stolen = PeerPersona {
            pubkey: Identity::ephemeral().pubkey().to_bytes(),
            ..shown.clone()
        };
        assert!(verify_peer(&stolen).is_none());
        // The session survives a restart.
        drop(a);
        let mut a = Account::with_fake_network(&d, net.clone(), Some("Alex"));
        assert!(a.attested());
        a.sign_out();
        assert!(!a.signed_in());
        assert_ne!(
            Identity::load_or_create(&d).unwrap().pubkey(),
            id.pubkey(),
            "a new key after sign-out"
        );
        // And a sign-in after that works on the new key, the QR way too.
        sign_in(&mut a, true);
        assert!(a.attested());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn new_relays_apply_at_once_and_keep_the_player_signed_in() {
        let d = dir("relays");
        let net = FakeNetwork::new();
        let mut a = Account::with_fake_network(&d, net.clone(), Some("Alex"));
        sign_in(&mut a, false);
        let id = a.identity_for_play().expect("attested").pubkey();
        let game = vec!["wss://relay.example.com".to_owned()];
        a.use_relays(&game, &[]);
        assert!(!a.relays_pending, "re-opened at once while idle");
        assert!(a.attested(), "the session resumes on the new relays");
        assert_eq!(a.identity_for_play().unwrap().pubkey(), id, "same key");
        // During a sign-in, the change waits for it to end.
        a.sign_out();
        a.begin_sign_in(false);
        a.use_relays(&["wss://other.example.com".to_owned()], &[]);
        assert!(a.relays_pending);
        a.cancel_sign_in();
        a.poll();
        assert!(!a.relays_pending, "applied once the sign-in ended");
        let _ = std::fs::remove_dir_all(&d);
    }

    fn shown(a: &Account) -> PeerPersona {
        let id = a.identity_for_play().unwrap();
        PeerPersona {
            pubkey: id.pubkey().to_bytes(),
            attestation: id.attestation().map(str::to_owned),
            inbox_relays: vec![FAKE_RELAY.into()],
        }
    }

    #[test]
    fn played_with_lists_everyone_and_grants_nothing() {
        let net = FakeNetwork::new();
        let (d1, d2) = (dir("played-a"), dir("played-b"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        let anon = PeerPersona {
            pubkey: Identity::ephemeral().pubkey().to_bytes(),
            ..Default::default()
        };
        // Signed out, nothing is kept.
        sign_in(&mut sam, false);
        let peer = shown(&sam);
        alex.record_played(&[peer.clone()]);
        sign_in(&mut alex, false);
        assert!(alex.played_riders().is_empty());
        // A shared match lists the signed-in rider (not anon, not yourself)…
        alex.record_played(&[peer.clone(), anon, shown(&alex)]);
        alex.record_played(&[peer.clone()]);
        let list = alex.played_riders();
        let sam_persona = fake_signer::persona_keys("Sam").public_key();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].persona, sam_persona.to_hex());
        assert_eq!(list[0].games, 2);
        // …and grants nothing: not a friend, not in the book.
        assert!(!alex.is_friend(&sam_persona));
        assert!(alex.played_with().is_empty());
        // One tap: Add friend from the list.
        alex.add_played(&sam_persona.to_hex()).expect("added");
        assert!(alex.is_friend(&sam_persona));
        assert_eq!(alex.played_riders().len(), 1, "still listed");
        // Remove and clear touch only the list.
        alex.forget_played(&sam_persona.to_hex());
        assert!(alex.played_riders().is_empty());
        assert!(
            alex.is_friend(&sam_persona),
            "removing from the list keeps the friend"
        );
        alex.record_played(&[peer]);
        alex.clear_played();
        assert!(alex.played_riders().is_empty());
        // Another player signing in here has their own list.
        alex.sign_out();
        assert!(alex.played_riders().is_empty());
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn add_friend_puts_a_rider_in_the_book_and_only_friends_count_matches() {
        let net = FakeNetwork::new();
        let (d1, d2) = (dir("book-a"), dir("book-b"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        sign_in(&mut alex, false);
        sign_in(&mut sam, false);
        let peer = shown(&sam);
        let anon = PeerPersona {
            pubkey: Identity::ephemeral().pubkey().to_bytes(),
            ..Default::default()
        };
        // A shared match alone adds nobody: friends are added with a tap.
        alex.record_played_with(&[peer.clone(), anon.clone()]);
        assert!(alex.played_with().is_empty());
        // A rider with no My Signet note, or yourself, can't be added.
        assert!(alex.add_friend(&anon).is_err());
        assert_eq!(alex.add_friend(&shown(&alex)), Err("That's you.".into()));
        // Add friend: in the book, so an invite can reach them.
        alex.add_friend(&peer).expect("added");
        let book = alex.played_with();
        assert_eq!(book.len(), 1);
        let sam_persona = fake_signer::persona_keys("Sam").public_key();
        assert_eq!(book[0].persona_key(), Some(sam_persona));
        assert!(alex.is_friend(&sam_persona));
        let games = book[0].games;
        // From now on each shared match counts.
        alex.record_played_with(&[peer.clone()]);
        assert_eq!(alex.played_with()[0].games, games + 1);
        let names = roster_names(&mut alex, &BTreeMap::from([(3, peer)]));
        assert!(names.contains_key(&3));
        // Remove takes them out again.
        alex.remove_friend(&sam_persona.to_hex());
        assert!(alex.played_with().is_empty());
        // Signed out, nobody can be added.
        sam.sign_out();
        assert!(sam.add_friend(&shown(&alex)).is_err());
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn friends_who_added_each_other_can_invite_each_other() {
        let net = FakeNetwork::new();
        let (d1, d2) = (dir("inv-a"), dir("inv-b"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        sign_in(&mut alex, false);
        sign_in(&mut sam, false);
        alex.add_friend(&shown(&sam)).unwrap();
        sam.add_friend(&shown(&alex)).unwrap();
        let entry = alex.played_with().remove(0);
        alex.invite_friend(&entry, "Alex", "KMTRWX").unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while sam.invites.is_empty() {
            alex.poll();
            sam.poll();
            assert!(Instant::now() < deadline, "the invite never came");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(sam.invites[0].payload.code, "KMTRWX");
        // Only someone with you in their book can invite you: Sam now knows
        // Alex added them.
        let alex_persona = fake_signer::persona_keys("Alex").public_key();
        assert!(sam.has_added_me(&alex_persona));
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_rider_who_added_you_says_so_in_the_room_and_nobody_else_can() {
        let net = FakeNetwork::new();
        let (d1, d2, d3) = (dir("ay-a"), dir("ay-b"), dir("ay-c"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        let mut kim = Account::with_fake_network(&d3, net.clone(), Some("Kim"));
        sign_in(&mut alex, false);
        sign_in(&mut sam, false);
        sign_in(&mut kim, false);
        let room = [7; 32];
        let alex_persona = fake_signer::persona_keys("Alex").public_key();
        let sam_persona = fake_signer::persona_keys("Sam").public_key();
        // Nothing to say to a rider you haven't added.
        assert!(alex.added_you_for(&shown(&sam), &room).is_none());
        alex.add_friend(&shown(&sam)).unwrap();
        let (to, statement) = alex
            .added_you_for(&shown(&sam), &room)
            .expect("a statement");
        assert_eq!(to, shown(&sam).pubkey);
        // Kim, in the same room, can't use it: it names Sam.
        kim.take_added_you(&statement, &[shown(&alex)], &room);
        assert!(!kim.has_added_me(&alex_persona));
        // From another room, or from a rider who isn't in this one, it's nothing.
        sam.take_added_you(&statement, &[shown(&alex)], &[8; 32]);
        sam.take_added_you(&statement, &[shown(&kim)], &room);
        assert!(!sam.has_added_me(&alex_persona));
        // Kim (the host, say) signs one for Alex herself: it isn't Alex's.
        let (_, forged) = {
            kim.add_friend(&shown(&sam)).unwrap();
            kim.added_you_for(&shown(&sam), &room).unwrap()
        };
        let alex_as_kim = PeerPersona {
            pubkey: shown(&kim).pubkey,
            ..shown(&alex)
        };
        sam.take_added_you(&forged, &[alex_as_kim], &room);
        assert!(!sam.has_added_me(&alex_persona));
        // The real one counts, once.
        sam.take_added_you(&statement, &[shown(&kim), shown(&alex)], &room);
        assert!(sam.has_added_me(&alex_persona));
        assert!(sam.notice.as_deref().unwrap().contains("Add them back"));
        sam.notice = None;
        sam.take_added_you(&statement, &[shown(&alex)], &room);
        assert!(sam.notice.is_none(), "no news the second time");
        // Sam adds back; Alex hears it and the pair are friends both ways.
        sam.add_friend(&shown(&alex)).unwrap();
        let (_, back) = sam.added_you_for(&shown(&alex), &room).unwrap();
        alex.take_added_you(&back, &[shown(&sam)], &room);
        assert!(alex.has_added_me(&sam_persona));
        assert!(alex.notice.as_deref().unwrap().contains("both ways"));
        // Removing a friend forgets that they added you.
        alex.remove_friend(&sam_persona.to_hex());
        assert!(!alex.has_added_me(&sam_persona));
        // Signed out, nothing is said or kept.
        sam.sign_out();
        assert!(!sam.has_added_me(&alex_persona));
        assert!(sam.added_you_for(&shown(&alex), &room).is_none());
        for d in [d1, d2, d3] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_friend_link_makes_two_strangers_friends_after_a_tap_each() {
        let net = FakeNetwork::new();
        let (d1, d2) = (dir("fl-a"), dir("fl-b"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        sign_in(&mut alex, false);
        sign_in(&mut sam, false);
        let line = alex.create_friend_link().expect("a link");
        let link = friend_link_in(&line, unix_now()).unwrap();
        // Your own link is refused.
        assert!(alex.use_friend_link(&link).is_err());
        sam.use_friend_link(&link).unwrap();
        let deadline = Instant::now() + Duration::from_secs(20);
        while alex.friend_hellos().is_empty() {
            alex.poll();
            sam.poll();
            assert!(Instant::now() < deadline, "the hello never came");
            std::thread::sleep(Duration::from_millis(10));
        }
        // Nothing is added before the tap.
        assert!(alex.played_with().is_empty());
        let id = alex.friend_hellos()[0].id.clone();
        alex.accept_hello(&id);
        let sam_persona = fake_signer::persona_keys("Sam").public_key();
        let alex_persona = fake_signer::persona_keys("Alex").public_key();
        while !(alex.is_friend(&sam_persona) && sam.is_friend(&alex_persona)) {
            alex.poll();
            sam.poll();
            assert!(Instant::now() < deadline, "not friends both ways");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            alex.played_with()[0].games,
            0,
            "added by link, not played yet"
        );
        // The answer to Sam's hello says Alex added Sam.
        while !sam.has_added_me(&alex_persona) {
            sam.poll();
            assert!(Instant::now() < deadline, "Alex added Sam from the link");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!alex.has_added_me(&sam_persona), "a hello is not an add");
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    #[test]
    fn a_keep_is_joined_as_the_installs_own_key_signed_in_or_not() {
        let d = dir("keepkey");
        let net = FakeNetwork::new();
        let a = Account::with_fake_network(&d, net, Some("Alex"));
        let before = a.identity_for_keep().pubkey();
        assert_eq!(before.to_bytes(), a.runtime_key(), "not a throwaway key");
        drop(a);
        let a = Account::with_fake_network(&d, FakeNetwork::new(), Some("Alex"));
        assert_eq!(
            a.runtime_key(),
            before.to_bytes(),
            "the same key after a restart"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn friend_links_are_found_and_named() {
        let now = unix_now();
        let link = FriendLink::new(
            nostr::Keys::generate().public_key(),
            vec!["wss://r.example".into()],
            APP_ID,
            now,
            7 * 86_400,
        )
        .unwrap();
        let line = friend_copy_line(&link);
        assert!(line.starts_with("Ride with me in Pecking Order: pecking-order://friend#"));
        assert_eq!(friend_link_in(&line, now).unwrap(), link);
        assert!(is_friend_link(&link.encode(FRIEND_LINK_PREFIX)));
        assert!(!is_friend_link("pecking-order://keep/ab"));
        assert_eq!(
            friend_link_in("nothing", now),
            Err("No friend link found there.")
        );
        assert_eq!(
            friend_link_in(&line, link.exp),
            Err("That friend link has expired.")
        );
    }

    #[test]
    fn sign_in_links_and_names_are_recognised_and_cleaned() {
        assert!(is_signin_link("pecking-order://signin"));
        assert!(is_signin_link("PECKING-ORDER://SIGNIN?x=1"));
        assert!(!is_signin_link("pecking-order://join#ABC"));
        assert!(!is_signin_link("--join"));
        assert_eq!(clean("  Alex\u{7}  "), "Alex");
        assert_eq!(clean(&"x".repeat(40)).chars().count(), 24);
        assert_eq!(
            friendly("My Signet said no (denied)."),
            "My Signet said no. You can try again any time."
        );
    }
}
