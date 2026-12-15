//! The passes this player's Keep has given out: who may come back into its
//! rooms, kept in `invites.json` in the data folder. A pass works in an
//! internet room from anywhere, and in a LAN room for someone on the same
//! network (their game finds the room by its beacon and proves the pass).
//!
//! The rules and the file are Stampede's Keep invites (`docs/api/race-session.md`,
//! "Invites", and `stampede-headless/invites.rs`), with the same JSON, so a
//! table moves between the two:
//!
//! - A **guest pass** lasts 24 hours and works for the first person who uses
//!   it: from then on it is theirs (they may come back any number of times
//!   until it expires) and anyone else is refused.
//! - A **personal pass** is for one persona (a friend from the played-with
//!   book): the joiner's verified My Signet persona must match. 30 days by
//!   default, 1 to 365.
//! - **Revoking** a pass stops it at once and drops the riders it let in. An
//!   expired pass does not drop anyone already in.
//! - A use is written to disk before the joiner gets a seat; a use that
//!   cannot be saved is refused.
//!
//! The file is written atomically (a temp file made 0600, synced, renamed,
//! then the folder synced). A file that cannot be read turns passes off and
//! is never replaced by an empty table. Secrets are never logged: a pass is
//! named by its id, the hash of its secret.
//!
//! Signed out, a joiner's "persona" is its runtime key, the install's own key
//! (kept in its data folder), so passes work without sign-in too.
//!
//! **Return passes** (Pecking Order's own; see [`Passes::give_back`]): at the
//! end of a match the Keep can hand each rider who has no way back a pass of
//! their own, over the room link. Such a pass carries `returned_to`, the
//! rider's runtime key then, so the same rider is never given a second one;
//! Stampede ignores the field. A signed-in rider gets a personal pass for
//! their verified persona (30 days), anyone else a guest pass (a day) that
//! becomes theirs when they use it. Each match they play here again moves
//! its end out; a pass the host cancelled is never replaced.

use fray_keep::{hex_encode, parse_hex32};
use peck_session::InviteId;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// File name in the data folder.
pub const FILE: &str = "invites.json";
/// A guest pass lasts a day.
pub const GUEST_TTL_SECS: u64 = 24 * 3600;
/// A personal pass lasts this many days unless told otherwise.
pub const PERSONAL_DEFAULT_DAYS: u32 = 30;
/// The longest a personal pass may last.
pub const MAX_DAYS: u32 = 365;
/// People remembered per pass.
pub const MAX_USED_BY: usize = 16;
/// Longest label, in characters.
pub const MAX_LABEL: usize = 40;
/// Entries kept, live or not.
pub const MAX_ENTRIES: usize = 512;
/// Live passes Fray can hold at once.
pub const MAX_LIVE: usize = 256;

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Guest,
    Personal,
}

/// Someone a pass let in.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct UsedBy {
    /// Persona public key, hex.
    pub persona: String,
    /// The name they came in under, when known.
    pub name: String,
}

/// One pass, as `invites.json` holds it. `Debug` is not derived: it would
/// print the secret.
#[derive(Serialize, Deserialize, Clone, PartialEq)]
pub struct Invite {
    /// `InviteId` of the secret, hex.
    pub id: String,
    pub kind: Kind,
    /// The secret, hex: needed to hold the pass again after a restart.
    pub secret: String,
    /// The persona (hex) the pass is for. Guest: empty until first used.
    pub holder: Option<String>,
    pub label: Option<String>,
    pub created_at: u64,
    pub expires_at: u64,
    /// `None` = as often as they like.
    pub max_uses: Option<u32>,
    pub uses: u32,
    pub last_used_at: Option<u64>,
    pub used_by: Vec<UsedBy>,
    pub revoked: bool,
    /// A return pass: the runtime key (hex) of the rider it was sent to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returned_to: Option<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Live,
    Used,
    Expired,
    Revoked,
}

impl Invite {
    pub fn status(&self, now: u64) -> Status {
        if self.revoked {
            Status::Revoked
        } else if self.max_uses.is_some_and(|max| self.uses >= max) {
            Status::Used
        } else if now >= self.expires_at {
            Status::Expired
        } else {
            Status::Live
        }
    }

    fn invite_id(&self) -> Option<InviteId> {
        parse_id(&self.id)
    }

    fn secret_bytes(&self) -> Option<[u8; 32]> {
        parse_hex32(&self.secret)
    }
}

/// Why a joiner holding a pass was turned away.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    Unknown,
    Revoked,
    Expired,
    Used,
    SomeoneElse,
    /// The use could not be written down.
    NotSaved,
}

impl Refusal {
    pub fn code(self) -> &'static str {
        match self {
            Refusal::Unknown => "unknown",
            Refusal::Revoked => "revoked",
            Refusal::Expired => "expired",
            Refusal::Used => "used",
            Refusal::SomeoneElse => "someone_else",
            Refusal::NotSaved => "not_saved",
        }
    }
}

pub fn id_hex(id: InviteId) -> String {
    hex_encode(&id.0)
}

pub fn parse_id(text: &str) -> Option<InviteId> {
    if text.len() != 32 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut id = [0u8; 16];
    for (i, pair) in text.as_bytes().chunks(2).enumerate() {
        id[i] = u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
    }
    Some(InviteId(id))
}

/// The passes and the rules, with no file and no clock of their own.
#[derive(Clone, Default, PartialEq)]
pub struct Table {
    pub invites: Vec<Invite>,
}

impl Table {
    /// Apply the rules to a joiner who proved pass `id` as `persona` (hex),
    /// and count the use.
    pub fn admit(
        &mut self,
        id: InviteId,
        persona: &str,
        name: &str,
        now: u64,
    ) -> Result<Kind, Refusal> {
        let invite = self
            .invites
            .iter_mut()
            .find(|i| i.invite_id() == Some(id))
            .ok_or(Refusal::Unknown)?;
        match invite.status(now) {
            Status::Revoked => return Err(Refusal::Revoked),
            Status::Used => return Err(Refusal::Used),
            Status::Expired => return Err(Refusal::Expired),
            Status::Live => {}
        }
        match (invite.kind, invite.holder.as_deref()) {
            // A guest pass belongs to the first persona that uses it.
            (Kind::Guest, None) => invite.holder = Some(persona.to_string()),
            (_, Some(holder)) if holder == persona => {}
            _ => return Err(Refusal::SomeoneElse),
        }
        invite.uses = invite.uses.saturating_add(1);
        invite.last_used_at = Some(now);
        match invite.used_by.iter_mut().find(|u| u.persona == persona) {
            Some(u) if !name.is_empty() => u.name = name.to_string(),
            Some(_) => {}
            None => {
                if invite.used_by.len() >= MAX_USED_BY {
                    invite.used_by.remove(0);
                }
                invite.used_by.push(UsedBy {
                    persona: persona.to_string(),
                    name: name.to_string(),
                });
            }
        }
        Ok(invite.kind)
    }

    /// A return pass for a rider who just played here, made with `secret`:
    /// `Some(secret)` when one was added (send it), `None` when they need
    /// none. `persona` is their verified persona (hex) when signed in,
    /// `rider` their runtime key (hex). A rider who already holds a live
    /// pass of theirs (made here, a friend's personal pass, a guest pass they
    /// used) needs none; a return pass they hold lasts longer instead. A rider
    /// whose pass the host cancelled is given nothing.
    pub fn give_back(
        &mut self,
        persona: Option<&str>,
        rider: &str,
        name: &str,
        now: u64,
        secret: [u8; 32],
    ) -> Result<Option<[u8; 32]>, String> {
        let who = persona.unwrap_or(rider);
        let theirs = |i: &Invite| {
            i.holder.as_deref() == Some(who) || i.returned_to.as_deref() == Some(rider)
        };
        if self.invites.iter().any(|i| i.revoked && theirs(i)) {
            return Ok(None);
        }
        if let Some(i) = self
            .invites
            .iter_mut()
            .find(|i| i.status(now) == Status::Live && theirs(i))
        {
            if i.returned_to.is_some() {
                i.expires_at = i.expires_at.max(now + return_ttl(i.kind));
            }
            return Ok(None);
        }
        let kind = if persona.is_some() {
            Kind::Personal
        } else {
            Kind::Guest
        };
        self.add(
            Invite {
                id: id_hex(InviteId::of(&secret)),
                kind,
                secret: hex_encode(&secret),
                holder: persona.map(str::to_owned),
                label: clean_label(name),
                created_at: now,
                expires_at: now + return_ttl(kind),
                max_uses: None,
                uses: 0,
                last_used_at: None,
                used_by: Vec::new(),
                revoked: false,
                returned_to: Some(rider.to_owned()),
            },
            now,
        )?;
        Ok(Some(secret))
    }

    /// The passes Fray should hold: not revoked, not expired, uses left.
    pub fn live(&self, now: u64) -> Vec<(InviteId, [u8; 32])> {
        self.invites
            .iter()
            .filter(|i| i.status(now) == Status::Live)
            .filter_map(|i| Some((i.invite_id()?, i.secret_bytes()?)))
            .collect()
    }

    /// The revoked passes (their riders are dropped).
    pub fn revoked(&self) -> BTreeSet<InviteId> {
        self.invites
            .iter()
            .filter(|i| i.revoked)
            .filter_map(Invite::invite_id)
            .collect()
    }

    /// Add a pass, making room by dropping the oldest dead ones.
    pub fn add(&mut self, invite: Invite, now: u64) -> Result<(), String> {
        let live = self
            .invites
            .iter()
            .filter(|i| i.status(now) == Status::Live)
            .count();
        if live >= MAX_LIVE {
            return Err(format!(
                "You have {MAX_LIVE} live passes. Cancel one first."
            ));
        }
        while self.invites.len() >= MAX_ENTRIES {
            let oldest_dead = self
                .invites
                .iter()
                .enumerate()
                .filter(|(_, i)| i.status(now) != Status::Live)
                .min_by_key(|(_, i)| i.created_at)
                .map(|(at, _)| at);
            match oldest_dead {
                Some(at) => {
                    self.invites.remove(at);
                }
                None => return Err("Too many passes".into()),
            }
        }
        self.invites.push(invite);
        Ok(())
    }

    /// Mark a pass revoked: `None` if there is no such pass, else whether it changed.
    pub fn revoke(&mut self, id: InviteId) -> Option<bool> {
        let invite = self
            .invites
            .iter_mut()
            .find(|i| i.invite_id() == Some(id))?;
        let changed = !invite.revoked;
        invite.revoked = true;
        Some(changed)
    }

    /// Drop the dead passes from the list (Clear).
    pub fn clear_dead(&mut self, now: u64) -> bool {
        let before = self.invites.len();
        self.invites.retain(|i| i.status(now) == Status::Live);
        before != self.invites.len()
    }

    fn parse(text: &str) -> Result<Table, String> {
        let file: File = serde_json::from_str(text).map_err(|e| format!("not valid JSON: {e}"))?;
        if file.version != 1 {
            return Err(format!("version {} is not understood", file.version));
        }
        let mut invites = file.invites;
        for invite in &mut invites {
            let secret = parse_hex32(&invite.secret).ok_or("a secret is bad")?;
            if parse_id(&invite.id) != Some(InviteId::of(&secret)) {
                return Err(format!("pass {} does not match its secret", invite.id));
            }
            match (invite.kind, &invite.holder) {
                (_, Some(holder)) if parse_hex32(holder).is_none() => {
                    return Err("a holder is bad".into());
                }
                (Kind::Personal, None) => {
                    return Err(format!("personal pass {} has no holder", invite.id));
                }
                _ => {}
            }
            let excess = invite.used_by.len().saturating_sub(MAX_USED_BY);
            invite.used_by.drain(..excess);
        }
        if invites.len() > MAX_ENTRIES {
            return Err("too many passes".into());
        }
        Ok(Table { invites })
    }

    fn render(&self) -> String {
        let file = File {
            version: 1,
            invites: self.invites.clone(),
        };
        serde_json::to_string_pretty(&file).unwrap_or_default() + "\n"
    }
}

/// How long a return pass lasts: a personal one as a friend's pass, a guest
/// one a day.
fn return_ttl(kind: Kind) -> u64 {
    match kind {
        Kind::Personal => u64::from(PERSONAL_DEFAULT_DAYS) * 86_400,
        Kind::Guest => GUEST_TTL_SECS,
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    invites: Vec<Invite>,
}

/// What Fray should add and remove to hold exactly `desired`, after `held`.
pub fn plan(
    held: &BTreeSet<InviteId>,
    desired: &[(InviteId, [u8; 32])],
) -> (Vec<(InviteId, [u8; 32])>, Vec<InviteId>) {
    let want: BTreeSet<InviteId> = desired.iter().map(|(id, _)| *id).collect();
    let add = desired
        .iter()
        .filter(|(id, _)| !held.contains(id))
        .copied()
        .collect();
    let remove = held
        .iter()
        .filter(|id| !want.contains(id))
        .copied()
        .collect();
    (add, remove)
}

/// A label as typed: no control characters, trimmed, at most [`MAX_LABEL`]
/// characters. Empty is no label.
pub fn clean_label(text: &str) -> Option<String> {
    let label: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .chars()
        .take(MAX_LABEL)
        .collect();
    let label = label.trim().to_string();
    (!label.is_empty()).then_some(label)
}

/// Write `text` to `path` privately and atomically: a fresh temp file in the
/// same folder made 0600, synced, renamed over, then the folder synced.
pub fn write_private_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    use std::io::Write;
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let tmp = path.with_extension("json.tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    #[cfg(unix)]
    if let Ok(d) = std::fs::File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(())
}

/// A pass, as the Passes page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct PassRow {
    pub id: String,
    pub kind: Kind,
    pub label: Option<String>,
    /// "unused", "used by Sam", "for Sam".
    pub who: String,
    /// "Live · 23 hours left", "Expired", "Cancelled".
    pub state: String,
    pub live: bool,
    /// The link, for a live pass only.
    pub link: Option<String>,
}

/// A pass just made, shown once with its link.
#[derive(Clone, Debug, PartialEq)]
pub struct Created {
    pub id: String,
    pub link: String,
}

struct Inner {
    path: PathBuf,
    table: Table,
    /// Why passes are off (the file could not be read), else `None`.
    problem: Option<String>,
    /// Bumped at every change, so a room knows to look again.
    generation: u64,
}

/// The table and its file, shared by the window and the room's thread.
#[derive(Clone)]
pub struct Passes(Arc<Mutex<Inner>>);

impl Passes {
    /// Read `invites.json` from `dir`. A missing file is an empty table; one
    /// that cannot be read turns passes off and is left exactly as it is.
    pub fn open(dir: &Path) -> Passes {
        let path = dir.join(FILE);
        let (table, problem) = match std::fs::read_to_string(&path) {
            Ok(text) => match Table::parse(&text) {
                Ok(t) => (t, None),
                Err(e) => (
                    Table::default(),
                    Some(format!("{FILE} couldn't be read: {e}")),
                ),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Table::default(), None),
            Err(e) => (
                Table::default(),
                Some(format!("{FILE} couldn't be read: {e}")),
            ),
        };
        if let Some(p) = &problem {
            crate::diag!("passes: off. {p}");
        }
        Passes(Arc::new(Mutex::new(Inner {
            path,
            table,
            problem,
            generation: 0,
        })))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Why passes are off, if they are.
    pub fn problem(&self) -> Option<String> {
        self.lock().problem.clone()
    }

    pub fn generation(&self) -> u64 {
        self.lock().generation
    }

    /// Change the table and save it; nothing changes if it cannot be saved.
    fn change<T>(&self, f: impl FnOnce(&mut Table) -> Result<T, String>) -> Result<T, String> {
        let mut inner = self.lock();
        if let Some(p) = &inner.problem {
            return Err(format!(
                "Passes are off: {p}. Fix or move the file and restart."
            ));
        }
        let mut table = inner.table.clone();
        let out = f(&mut table)?;
        if table != inner.table {
            write_private_atomic(&inner.path, &table.render())
                .map_err(|e| format!("Couldn't save {FILE}: {e}"))?;
            inner.table = table;
            inner.generation += 1;
        }
        Ok(out)
    }

    fn create(
        &self,
        kind: Kind,
        holder: Option<String>,
        label: Option<String>,
        ttl: u64,
        now: u64,
        host_key: &[u8; 32],
    ) -> Result<Created, String> {
        let secret = peck_session::generate_invite_secret();
        let id = id_hex(InviteId::of(&secret));
        let invite = Invite {
            id: id.clone(),
            kind,
            secret: hex_encode(&secret),
            holder,
            label,
            created_at: now,
            expires_at: now + ttl,
            max_uses: None,
            uses: 0,
            last_used_at: None,
            used_by: Vec::new(),
            revoked: false,
            returned_to: None,
        };
        self.change(|t| t.add(invite, now))?;
        Ok(Created {
            id,
            link: crate::keeps::link(host_key, &secret),
        })
    }

    /// A new guest pass: 24 hours, for the first person who uses it.
    pub fn new_guest(&self, label: &str, now: u64, host_key: &[u8; 32]) -> Result<Created, String> {
        self.create(
            Kind::Guest,
            None,
            clean_label(label),
            GUEST_TTL_SECS,
            now,
            host_key,
        )
    }

    /// A new personal pass for `persona` (hex), for `days` (1 to 365).
    pub fn new_personal(
        &self,
        persona: &str,
        label: &str,
        days: u32,
        now: u64,
        host_key: &[u8; 32],
    ) -> Result<Created, String> {
        let key = parse_hex32(persona).ok_or("That isn't a persona key.")?;
        let days = days.clamp(1, MAX_DAYS);
        self.create(
            Kind::Personal,
            Some(hex_encode(&key)),
            clean_label(label),
            u64::from(days) * 86_400,
            now,
            host_key,
        )
    }

    /// At the end of a match: a pass back to this Keep for a rider who has
    /// none (see [`Table::give_back`]). `Ok(Some(secret))` to send them;
    /// `Ok(None)` when they need none. `persona` and `rider` are hex keys.
    pub fn give_back(
        &self,
        persona: Option<&str>,
        rider: &str,
        name: &str,
        now: u64,
    ) -> Result<Option<[u8; 32]>, String> {
        let persona = match persona {
            Some(p) => Some(hex_encode(
                &parse_hex32(p).ok_or("That isn't a persona key.")?,
            )),
            None => None,
        };
        let rider = hex_encode(&parse_hex32(rider).ok_or("That isn't a rider key.")?);
        let secret = peck_session::generate_invite_secret();
        self.change(|t| t.give_back(persona.as_deref(), &rider, name, now, secret))
    }

    /// Cancel a pass (by id, hex). The riders it let in are dropped by the room.
    pub fn revoke(&self, id: &str) -> Result<bool, String> {
        let id = parse_id(id).ok_or("No such pass")?;
        self.change(|t| t.revoke(id).ok_or_else(|| "No such pass".to_string()))
    }

    /// Forget every pass that no longer works.
    pub fn clear_dead(&self, now: u64) -> Result<bool, String> {
        self.change(|t| Ok(t.clear_dead(now)))
    }

    /// A joiner proved pass `id` as `persona` (hex): let them in? The use is
    /// on disk before this says yes.
    pub fn admit(
        &self,
        id: InviteId,
        persona: &str,
        name: &str,
        now: u64,
    ) -> Result<Kind, Refusal> {
        let mut out = Err(Refusal::Unknown);
        let saved = self.change(|t| {
            out = t.admit(id, persona, name, now);
            Ok(())
        });
        match (out, saved) {
            (Ok(k), Ok(())) => Ok(k),
            (Ok(_), Err(_)) => Err(Refusal::NotSaved),
            (Err(r), _) => Err(r),
        }
    }

    /// What a room should hold now, and which passes were revoked.
    pub fn wanted(&self, now: u64) -> (Vec<(InviteId, [u8; 32])>, BTreeSet<InviteId>) {
        let inner = self.lock();
        if inner.problem.is_some() {
            return (Vec::new(), BTreeSet::new());
        }
        (inner.table.live(now), inner.table.revoked())
    }

    /// The passes, newest first, for the page. `name` names a persona (hex).
    pub fn rows(
        &self,
        now: u64,
        host_key: &[u8; 32],
        name: &dyn Fn(&str) -> String,
    ) -> Vec<PassRow> {
        let inner = self.lock();
        let mut rows: Vec<(u64, PassRow)> = inner
            .table
            .invites
            .iter()
            .map(|i| {
                let status = i.status(now);
                let who = match (i.kind, &i.holder) {
                    _ if i.returned_to.is_some() => format!(
                        "Return pass · {}",
                        i.label.clone().unwrap_or_else(|| match &i.holder {
                            Some(h) => used_name(i, h, name),
                            None => "a guest".into(),
                        })
                    ),
                    (Kind::Guest, None) => "Unused guest pass".to_string(),
                    (Kind::Guest, Some(h)) => {
                        format!("Guest pass · used by {}", used_name(i, h, name))
                    }
                    (Kind::Personal, Some(h)) => format!("For {}", used_name(i, h, name)),
                    (Kind::Personal, None) => "Personal pass".into(),
                };
                let state = match status {
                    Status::Live => format!("{} left", time_left(i.expires_at.saturating_sub(now))),
                    Status::Used => "Used".into(),
                    Status::Expired => "Expired".into(),
                    Status::Revoked => "Cancelled".into(),
                };
                let link = (status == Status::Live)
                    .then(|| i.secret_bytes().map(|s| crate::keeps::link(host_key, &s)))
                    .flatten();
                (
                    i.created_at,
                    PassRow {
                        id: i.id.clone(),
                        kind: i.kind,
                        // A return pass's label is its rider's name, in `who`.
                        label: i.label.clone().filter(|_| i.returned_to.is_none()),
                        who,
                        state,
                        live: status == Status::Live,
                        link,
                    },
                )
            })
            .collect();
        rows.sort_by(|a, b| b.0.cmp(&a.0));
        rows.into_iter().map(|(_, r)| r).collect()
    }
}

fn used_name(i: &Invite, holder: &str, name: &dyn Fn(&str) -> String) -> String {
    i.used_by
        .iter()
        .find(|u| u.persona == holder && !u.name.is_empty())
        .map(|u| u.name.clone())
        .unwrap_or_else(|| name(holder))
}

/// "23 hours", "6 days", "12 minutes".
pub fn time_left(secs: u64) -> String {
    let (n, unit) = match secs {
        0..=3_599 => ((secs / 60).max(1), "minute"),
        3_600..=86_399 => (secs / 3_600, "hour"),
        _ => (secs / 86_400, "day"),
    };
    format!("{n} {unit}{}", if n == 1 { "" } else { "s" })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: [u8; 32] = [0x42; 32];
    const NOW: u64 = 1_800_000_000;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-passes-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn id_of(link: &str) -> InviteId {
        match crate::keeps::pass_in_text(link) {
            Some(crate::keeps::Pass::Join { host_key, secret }) => {
                assert_eq!(host_key, HOST);
                InviteId::of(&secret)
            }
            other => panic!("not a pass: {other:?}"),
        }
    }

    #[test]
    fn a_guest_pass_is_the_first_users_until_it_expires() {
        let d = dir("guest");
        let p = Passes::open(&d);
        let c = p.new_guest("Cousin", NOW, &HOST).unwrap();
        let id = id_of(&c.link);
        assert_eq!(p.wanted(NOW).0.len(), 1);
        assert_eq!(p.admit(id, "aa", "Sam", NOW + 1), Ok(Kind::Guest));
        assert_eq!(
            p.admit(id, "aa", "Sam", NOW + 2),
            Ok(Kind::Guest),
            "the same person again"
        );
        assert_eq!(p.admit(id, "bb", "Lee", NOW + 3), Err(Refusal::SomeoneElse));
        assert_eq!(
            p.admit(id, "aa", "Sam", NOW + GUEST_TTL_SECS),
            Err(Refusal::Expired)
        );
        assert!(
            p.wanted(NOW + GUEST_TTL_SECS).0.is_empty(),
            "an expired pass is not held"
        );
        assert_eq!(
            p.admit(InviteId([9; 16]), "aa", "", NOW),
            Err(Refusal::Unknown)
        );
        let rows = p.rows(NOW + 5, &HOST, &|h| h.to_string());
        assert_eq!(rows[0].who, "Guest pass · used by Sam");
        assert_eq!(rows[0].label.as_deref(), Some("Cousin"));
        assert_eq!(rows[0].link.as_deref(), Some(c.link.as_str()));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_personal_pass_is_only_for_its_persona() {
        let d = dir("personal");
        let p = Passes::open(&d);
        let friend = "cd".repeat(32);
        let c = p.new_personal(&friend, "", 400, NOW, &HOST).unwrap();
        let id = id_of(&c.link);
        assert_eq!(
            p.admit(id, &"ef".repeat(32), "", NOW),
            Err(Refusal::SomeoneElse)
        );
        assert_eq!(p.admit(id, &friend, "Dee", NOW), Ok(Kind::Personal));
        assert_eq!(
            p.admit(id, &friend, "Dee", NOW + 364 * 86_400),
            Ok(Kind::Personal)
        );
        assert_eq!(
            p.admit(id, &friend, "Dee", NOW + 365 * 86_400),
            Err(Refusal::Expired),
            "at most 365 days"
        );
        assert!(p.new_personal("npub-ish", "", 3, NOW, &HOST).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn revoking_stops_a_pass_and_names_it_for_the_room() {
        let d = dir("revoke");
        let p = Passes::open(&d);
        let c = p.new_guest("", NOW, &HOST).unwrap();
        let id = id_of(&c.link);
        assert_eq!(p.admit(id, "aa", "", NOW), Ok(Kind::Guest));
        assert_eq!(p.revoke(&c.id), Ok(true));
        assert_eq!(p.revoke(&c.id), Ok(false));
        assert_eq!(p.admit(id, "aa", "", NOW), Err(Refusal::Revoked));
        let (live, revoked) = p.wanted(NOW);
        assert!(live.is_empty());
        assert!(revoked.contains(&id), "the room drops the riders it let in");
        let held = BTreeSet::from([id]);
        assert_eq!(plan(&held, &live), (vec![], vec![id]));
        assert!(p.revoke("nope").is_err());
        assert_eq!(p.clear_dead(NOW), Ok(true));
        assert!(p.rows(NOW, &HOST, &|h| h.into()).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_table_survives_a_restart_privately() {
        let d = dir("restart");
        let p = Passes::open(&d);
        let c = p.new_guest("", NOW, &HOST).unwrap();
        let (sam, lee) = ("aa".repeat(32), "bb".repeat(32));
        p.admit(id_of(&c.link), &sam, "Sam", NOW).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join(FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        let again = Passes::open(&d);
        assert_eq!(again.problem(), None);
        assert_eq!(again.wanted(NOW).0, p.wanted(NOW).0);
        assert_eq!(
            again.admit(id_of(&c.link), &lee, "", NOW),
            Err(Refusal::SomeoneElse)
        );
        assert_eq!(again.admit(id_of(&c.link), &sam, "", NOW), Ok(Kind::Guest));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unreadable_table_turns_passes_off_and_is_kept() {
        let d = dir("bad");
        std::fs::write(d.join(FILE), "{ broken").unwrap();
        let p = Passes::open(&d);
        assert!(p.problem().is_some());
        assert!(p.new_guest("", NOW, &HOST).is_err());
        assert_eq!(std::fs::read_to_string(d.join(FILE)).unwrap(), "{ broken");
        assert!(p.wanted(NOW).0.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn plan_adds_new_and_removes_dead() {
        let a = (InviteId([1; 16]), [1; 32]);
        let b = (InviteId([2; 16]), [2; 32]);
        let held = BTreeSet::from([a.0, InviteId([3; 16])]);
        let (add, remove) = plan(&held, &[a, b]);
        assert_eq!(add, vec![b]);
        assert_eq!(remove, vec![InviteId([3; 16])]);
    }

    #[test]
    fn a_return_pass_is_given_once_and_then_reused() {
        let d = dir("return");
        let p = Passes::open(&d);
        let (sam, sam_key, guest_key) = ("aa".repeat(32), "a1".repeat(32), "b1".repeat(32));
        // A signed-in rider: a personal pass for their persona, 30 days.
        let secret = p
            .give_back(Some(&sam), &sam_key, "Sam", NOW)
            .unwrap()
            .expect("a new pass");
        let id = InviteId::of(&secret);
        assert_eq!(p.wanted(NOW).0, vec![(id, secret)]);
        assert_eq!(
            p.admit(id, &"bb".repeat(32), "", NOW),
            Err(Refusal::SomeoneElse),
            "only Sam's"
        );
        assert_eq!(p.admit(id, &sam, "Sam", NOW), Ok(Kind::Personal));
        // The next match: nothing new, the same pass lasts longer.
        let later = NOW + 10 * 86_400;
        assert_eq!(p.give_back(Some(&sam), &sam_key, "Sam", later), Ok(None));
        assert_eq!(p.wanted(later).0.len(), 1, "no pile of passes");
        assert_eq!(
            p.admit(id, &sam, "", later + 29 * 86_400),
            Ok(Kind::Personal),
            "moved out"
        );
        let rows = p.rows(NOW, &HOST, &|h| h.into());
        assert_eq!(rows[0].who, "Return pass · Sam");
        assert_eq!(rows[0].label, None);

        // A signed-out rider: a guest pass, theirs once they use it.
        let guest = p
            .give_back(None, &guest_key, "", NOW)
            .unwrap()
            .expect("a guest pass");
        assert_eq!(
            p.give_back(None, &guest_key, "", NOW + 60),
            Ok(None),
            "the same rider again"
        );
        let gid = InviteId::of(&guest);
        assert!(
            p.rows(NOW + 60, &HOST, &|h| h.into())
                .iter()
                .any(|r| r.who == "Return pass · a guest")
        );
        assert_eq!(
            p.admit(gid, &"cc".repeat(32), "", NOW + 61),
            Ok(Kind::Guest)
        );
        assert_eq!(
            p.admit(gid, &"dd".repeat(32), "", NOW + 62),
            Err(Refusal::SomeoneElse)
        );

        // Survives a restart.
        let reopened = Passes::open(&d);
        assert_eq!(reopened.problem(), None);
        assert_eq!(
            reopened.give_back(Some(&sam), &sam_key, "Sam", later),
            Ok(None)
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_rider_who_can_come_back_or_was_cancelled_gets_no_return_pass() {
        let d = dir("return-no");
        let p = Passes::open(&d);
        let (dee, lee, key) = ("cd".repeat(32), "ce".repeat(32), "c1".repeat(32));
        // A friend with a personal pass already: nothing more.
        p.new_personal(&dee, "Dee", 30, NOW, &HOST).unwrap();
        assert_eq!(p.give_back(Some(&dee), &key, "Dee", NOW), Ok(None));
        assert_eq!(p.wanted(NOW).0.len(), 1);
        // A pass the host cancelled is never handed back.
        let secret = p
            .give_back(Some(&lee), &"c2".repeat(32), "Lee", NOW)
            .unwrap()
            .unwrap();
        p.revoke(&id_hex(InviteId::of(&secret))).unwrap();
        assert_eq!(
            p.give_back(Some(&lee), &"c3".repeat(32), "Lee", NOW + 5),
            Ok(None)
        );
        // Bad keys are refused.
        assert!(p.give_back(Some("nope"), &key, "", NOW).is_err());
        assert!(p.give_back(None, "nope", "", NOW).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn return_passes_respect_the_live_limit() {
        let mut t = Table::default();
        for n in 0..MAX_LIVE {
            let rider = format!("{:064x}", n + 1);
            let mut secret = [0u8; 32];
            secret[..8].copy_from_slice(&(n as u64).to_le_bytes());
            assert!(
                t.give_back(None, &rider, "", NOW, secret)
                    .unwrap()
                    .is_some()
            );
        }
        let refused = t.give_back(None, &"ff".repeat(32), "", NOW, [0xfe; 32]);
        assert!(refused.is_err(), "no more than {MAX_LIVE} live passes");
        assert_eq!(t.live(NOW).len(), MAX_LIVE);
    }

    #[test]
    fn a_table_from_before_return_passes_still_reads() {
        let secret = [3u8; 32];
        let text = format!(
            r#"{{"version":1,"invites":[{{"id":"{}","kind":"guest","secret":"{}","holder":null,"label":null,"created_at":1,"expires_at":2,"max_uses":null,"uses":0,"last_used_at":null,"used_by":[],"revoked":false,"source":"owner"}}]}}"#,
            id_hex(InviteId::of(&secret)),
            hex_encode(&secret)
        );
        let t = Table::parse(&text).unwrap();
        assert_eq!(t.invites[0].returned_to, None);
        assert!(
            !t.render().contains("returned_to"),
            "Stampede's format unless it is one"
        );
    }

    #[test]
    fn labels_are_cleaned() {
        assert_eq!(clean_label("  Cou\nsin  "), Some("Cou sin".into()));
        assert_eq!(clean_label("   "), None);
        assert_eq!(
            clean_label(&"x".repeat(90)).unwrap().chars().count(),
            MAX_LABEL
        );
    }
}
