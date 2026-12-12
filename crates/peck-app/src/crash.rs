//! The crash net. A panic, or a graphics device that is lost or reports an
//! error no one caught, writes `crash-<unix time>.txt` to the data folder:
//! the version and rules, the OS, the graphics adapter, the page, a
//! backtrace and the last [`RING_LINES`] diagnostic lines. Then the player
//! sees a native dialog, and the next launch offers the crash folder.
//!
//! The report never holds a room code, pass, invite, bunker or sign-in link,
//! key or verification code: [`scrub`] takes them out of the whole text, so
//! a line that slipped one into the ring is cleaned on the way to disk.
//!
//! Diagnostics go through [`diag!`](crate::diag), which prints to stderr as
//! before and keeps the line in the ring (a Windows build has no stderr).
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, TryLockError},
    time::SystemTime,
};

/// Diagnostic lines kept for a report.
pub const RING_LINES: usize = 300;
/// Touched when the game closes normally; a crash file newer than it means
/// the last session ended in a crash.
const CLEAN_EXIT: &str = "clean-exit";

static RING: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static CONTEXT: Mutex<Context> = Mutex::new(Context::new());
static GPU_FAULT: Mutex<Option<String>> = Mutex::new(None);

/// A diagnostic line: printed to stderr and kept for the crash report.
#[macro_export]
macro_rules! diag {
    ($($arg:tt)*) => {
        $crate::crash::note(format!($($arg)*))
    };
}

/// What the report says about where the game was.
struct Context {
    system: String,
    adapter: String,
    graphics: String,
    page: String,
    link: &'static str,
}
impl Context {
    const fn new() -> Self {
        Self {
            system: String::new(),
            adapter: String::new(),
            graphics: String::new(),
            page: String::new(),
            link: "none",
        }
    }
}

/// The lock, even if a panic poisoned it, or `None` if this thread may hold it
/// (a panic inside [`note`]) so a report never deadlocks.
fn grab<T>(lock: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    match lock.try_lock() {
        Ok(guard) => Some(guard),
        Err(TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(TryLockError::WouldBlock) => None,
    }
}
fn wait<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|p| p.into_inner())
}

/// Print a diagnostic line and keep it for a crash report.
pub fn note(line: String) {
    eprintln!("{line}");
    keep(&line);
}

/// Keep a line (or several) for a crash report without printing it.
pub fn keep(text: &str) {
    push_lines(&mut wait(&RING), text);
}
fn push_lines(ring: &mut VecDeque<String>, text: &str) {
    for line in text.lines() {
        if ring.len() == RING_LINES {
            ring.pop_front();
        }
        ring.push_back(line.to_owned());
    }
}

/// The graphics adapter: its name, backend and driver.
pub fn set_adapter(info: &wgpu::AdapterInfo) {
    let mut text = format!("{} ({:?}, {:?})", info.name, info.backend, info.device_type);
    let driver = format!("{} {}", info.driver, info.driver_info);
    if !driver.trim().is_empty() {
        text.push_str(&format!(", driver {}", driver.trim()));
    }
    wait(&CONTEXT).adapter = text;
}

/// The graphics settings, as one line.
pub fn set_graphics(text: String) {
    let mut context = wait(&CONTEXT);
    if context.graphics != text {
        context.graphics = text;
    }
}

/// The page on screen and the kind of link (local, LAN, internet; never its
/// code or pass).
pub fn set_place(page: &str, link: &'static str) {
    let mut context = wait(&CONTEXT);
    if context.page != page {
        context.page = page.to_owned();
    }
    context.link = link;
}

/// The whole report, scrubbed.
pub fn report(kind: &str, message: &str, backtrace: &str) -> String {
    let when = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (system, adapter, graphics, page, link) = match grab(&CONTEXT) {
        Some(c) => (
            if c.system.is_empty() {
                system()
            } else {
                c.system.clone()
            },
            c.adapter.clone(),
            c.graphics.clone(),
            c.page.clone(),
            c.link,
        ),
        None => (system(), String::new(), String::new(), String::new(), "?"),
    };
    let lines: Vec<String> = grab(&RING)
        .map(|ring| ring.iter().cloned().collect())
        .unwrap_or_default();
    let or_unknown = |s: String| if s.is_empty() { "unknown".into() } else { s };
    let text = format!(
        "Pecking Order {version} · rules {rules}\n\
         What happened: {kind}\n\
         When: unix time {when}\n\
         System: {system}\n\
         Graphics adapter: {adapter}\n\
         Graphics settings: {graphics}\n\
         Page: {page} · link: {link}\n\
         \n\
         Message:\n{message}\n\
         \n\
         Backtrace:\n{backtrace}\n\
         \n\
         Last {count} diagnostic lines:\n{lines}\n",
        version = env!("CARGO_PKG_VERSION"),
        rules = peck_session::VERSION,
        adapter = or_unknown(adapter),
        graphics = or_unknown(graphics),
        page = or_unknown(page),
        count = lines.len(),
        lines = lines.join("\n"),
    );
    scrub(&text)
}

/// Write a report to `dir` as `crash-<unix time>.txt`.
pub fn write(dir: &Path, kind: &str, message: &str, backtrace: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let secs = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut path = dir.join(format!("crash-{secs}.txt"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("crash-{secs}-{n}.txt"));
        n += 1;
    }
    std::fs::write(&path, report(kind, message, backtrace))?;
    Ok(path)
}

/// Install the panic hook: the default message on stderr, then a report in
/// `dir`, then (with `dialog`, and only for a panic on the main thread, which
/// closes the game) the native error dialog naming the file.
pub fn install(dir: PathBuf, dialog: bool) {
    {
        let mut context = wait(&CONTEXT);
        if context.system.is_empty() {
            context.system = system();
        }
    }
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        previous(info);
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_owned())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "(no message)".into());
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("unnamed");
        let place = info
            .location()
            .map(|l| format!(" at {}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let backtrace = std::backtrace::Backtrace::force_capture().to_string();
        let written = write(
            &dir,
            "panic",
            &format!("thread '{name}' panicked{place}:\n{message}"),
            &backtrace,
        );
        match &written {
            Ok(path) => eprintln!("Crash report written to {}", path.display()),
            Err(e) => eprintln!("Couldn’t write the crash report: {e}"),
        }
        if dialog && name == "main" {
            let file = match &written {
                Ok(path) => format!("A crash report was saved to\n{}", path.display()),
                Err(e) => format!("The crash report couldn’t be saved: {e}"),
            };
            show_error(
                "Pecking Order closed unexpectedly",
                &format!(
                    "Sorry, Pecking Order hit a problem and has to close.\n\n{file}\n\nSending that file to the developers helps fix it. It holds no codes, passes or keys."
                ),
            );
        }
    }));
}

/// When the graphics device was lost or reported an error no one caught: the
/// first message since the last [`take_gpu_fault`].
pub fn gpu_fault(message: String) {
    let mut fault = wait(&GPU_FAULT);
    if fault.is_none() {
        *fault = Some(message);
    }
}
pub fn take_gpu_fault() -> Option<String> {
    wait(&GPU_FAULT).take()
}

/// The game is closing normally.
pub fn mark_clean_exit(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    // The time as its contents: Windows keeps an empty file's modified time
    // when it is rewritten empty, so an empty marker would never move past
    // a crash report and the crash notice would come back every session.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |t| t.as_nanos());
    let _ = std::fs::write(dir.join(CLEAN_EXIT), now.to_string());
}

/// The newest crash report, if it is newer than the last clean exit: the
/// last session ended in a crash.
pub fn unclean_exit(dir: &Path) -> Option<PathBuf> {
    let modified = |path: &Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let clean = modified(&dir.join(CLEAN_EXIT));
    std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name.starts_with("crash-") && name.ends_with(".txt")
        })
        .filter_map(|e| Some((modified(&e.path())?, e.path())))
        .filter(|(at, _)| clean.is_none_or(|clean| *at > clean))
        .max_by_key(|(at, _)| *at)
        .map(|(_, path)| path)
}

/// Show a folder in the system's file manager.
pub fn open_folder(dir: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "macos")]
    let program = "open";
    #[cfg(not(any(windows, target_os = "macos")))]
    let program = "xdg-open";
    std::process::Command::new(program)
        .arg(dir)
        .spawn()
        .map(drop)
}

/// The OS, as one line.
fn system() -> String {
    let text = format!("{} {}", std::env::consts::OS, std::env::consts::ARCH);
    #[cfg(target_os = "linux")]
    if let Ok(release) = std::fs::read_to_string("/etc/os-release")
        && let Some(name) = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME="))
    {
        return format!("{text} ({})", name.trim_matches('"'));
    }
    text
}

/// Whether a native dialog can be shown: a desktop session, not a terminal
/// (where stderr already says it).
#[cfg(target_os = "linux")]
fn dialog_possible() -> bool {
    use std::io::IsTerminal;
    !std::io::stderr().is_terminal()
        && ["DISPLAY", "WAYLAND_DISPLAY"]
            .into_iter()
            .any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
}

/// The native error dialog (zenity on Linux, a message box on Windows).
#[cfg(target_os = "linux")]
pub fn show_error(title: &str, text: &str) {
    if !dialog_possible() {
        return;
    }
    let _ = std::process::Command::new("zenity")
        .args(["--error", "--width=500", "--no-markup"])
        .arg(format!("--title={title}"))
        .arg(format!("--text={text}"))
        .status();
}
#[cfg(windows)]
pub fn show_error(title: &str, text: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK};
    message_box(title, text, MB_OK | MB_ICONERROR);
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn show_error(_: &str, _: &str) {}

/// Ask Restart or Quit. `None` when no dialog can be shown.
#[cfg(target_os = "linux")]
pub fn ask_restart(title: &str, text: &str) -> Option<bool> {
    if !dialog_possible() {
        return None;
    }
    let status = std::process::Command::new("zenity")
        .args([
            "--question",
            "--width=500",
            "--no-markup",
            "--ok-label=Restart",
            "--cancel-label=Quit",
        ])
        .arg(format!("--title={title}"))
        .arg(format!("--text={text}"))
        .status()
        .ok()?;
    // 0 is Restart, 1 is Quit (or the window closed); anything else means
    // zenity itself failed.
    match status.code() {
        Some(0) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}
#[cfg(windows)]
pub fn ask_restart(title: &str, text: &str) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{IDRETRY, MB_ICONERROR, MB_RETRYCANCEL};
    let text = format!("{text}\n\nRetry restarts the graphics. Cancel quits.");
    Some(message_box(title, &text, MB_RETRYCANCEL | MB_ICONERROR) == IDRETRY)
}
#[cfg(not(any(windows, target_os = "linux")))]
pub fn ask_restart(_: &str, _: &str) -> Option<bool> {
    None
}

#[cfg(windows)]
fn message_box(
    title: &str,
    text: &str,
    style: windows_sys::Win32::UI::WindowsAndMessaging::MESSAGEBOX_STYLE,
) -> windows_sys::Win32::UI::WindowsAndMessaging::MESSAGEBOX_RESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;
    let wide = |s: &str| -> Vec<u16> {
        s.encode_utf16()
            .filter(|&unit| unit != 0)
            .chain([0])
            .collect()
    };
    let (caption, body) = (wide(title), wide(text));
    // Both strings remain valid and NUL-terminated until the dialog closes.
    unsafe { MessageBoxW(std::ptr::null_mut(), body.as_ptr(), caption.as_ptr(), style) }
}

/// Take secrets out of a report: links with a secret in them (bunker://,
/// nostrconnect://, pecking-order:// passes, friend and sign-in links),
/// nsec and other bech32 keys, hex keys and tokens, long random tokens, room
/// codes (`KMT RWX`) and verification codes (`123 456`).
pub fn scrub(text: &str) -> String {
    text.lines().map(scrub_line).collect::<Vec<_>>().join("\n")
        + if text.ends_with('\n') { "\n" } else { "" }
}

const REMOVED: &str = "[removed]";
/// Link schemes whose rest is a secret, or may hold one.
const LINK_SCHEMES: [&str; 5] = [
    "bunker://",
    "nostrconnect://",
    "pecking-order://",
    "nostr:",
    "web+nostr:",
];
/// Bech32 prefixes of keys and secrets.
const KEY_PREFIXES: [&str; 6] = [
    "nsec1",
    "ncryptsec1",
    "npub1",
    "nprofile1",
    "naddr1",
    "nevent1",
];
/// The letters a room code may use.
const CODE_LETTERS: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";

fn scrub_line(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let lower = line.to_ascii_lowercase();
    let bytes = line.as_bytes();
    let mut i = 0;
    'scan: while i < line.len() {
        if !line.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let word_start = i == 0 || !is_token(bytes[i - 1]);
        // A link: the scheme stays, the rest up to a space or quote goes.
        for scheme in LINK_SCHEMES {
            if lower[i..].starts_with(scheme) && (word_start || scheme.ends_with("://")) {
                out.push_str(&line[i..i + scheme.len()]);
                out.push_str(REMOVED);
                i += scheme.len();
                while i < line.len() && !is_link_end(bytes[i]) {
                    i += 1;
                }
                continue 'scan;
            }
        }
        if word_start && is_token(bytes[i]) {
            let end = (i..line.len())
                .find(|&j| !is_token(bytes[j]))
                .unwrap_or(line.len());
            let word = &line[i..end];
            let lower_word = &lower[i..end];
            if KEY_PREFIXES.iter().any(|p| lower_word.starts_with(p)) && word.len() > 12 {
                out.push_str(REMOVED);
                i = end;
                continue;
            }
            if let Some(len) = room_code_at(line, i) {
                out.push_str("[code]");
                i += len;
                continue;
            }
            if let Some(len) = digit_code_at(line, i) {
                out.push_str("[code]");
                i += len;
                continue;
            }
            if secret_token(word) {
                out.push_str(REMOVED);
                i = end;
                continue;
            }
        }
        // A run of 16 or more hex digits anywhere: a key, token or pass id.
        if bytes[i].is_ascii_hexdigit() && (i == 0 || !bytes[i - 1].is_ascii_hexdigit()) {
            let end = (i..line.len())
                .find(|&j| !bytes[j].is_ascii_hexdigit())
                .unwrap_or(line.len());
            if end - i >= 16 {
                out.push_str("[hex]");
                i = end;
                continue;
            }
        }
        let c = line[i..].chars().next().expect("on a char boundary");
        out.push(c);
        i += c.len_utf8();
    }
    out
}

/// Part of a word or token.
fn is_token(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'+' | b'/' | b'=')
}
fn is_link_end(b: u8) -> bool {
    b.is_ascii_whitespace() || matches!(b, b'"' | b'\'' | b'<' | b'>' | b'`' | b')')
}

/// A room code at `i`: six code letters, or two groups of three split by
/// one space or dash, standing alone. Its length.
fn room_code_at(line: &str, i: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let letter = |j: usize| {
        bytes
            .get(j)
            .is_some_and(|&b| CODE_LETTERS.as_bytes().contains(&b))
    };
    let alone = |j: usize| bytes.get(j).is_none_or(|b| !b.is_ascii_alphanumeric());
    if (i..i + 6).all(letter) && alone(i + 6) {
        return Some(6);
    }
    if (i..i + 3).all(letter)
        && matches!(bytes.get(i + 3), Some(b' ' | b'-'))
        && (i + 4..i + 7).all(letter)
        && alone(i + 7)
    {
        return Some(7);
    }
    None
}

/// A verification code at `i`: six digits, or `123 456`, standing alone.
fn digit_code_at(line: &str, i: usize) -> Option<usize> {
    let bytes = line.as_bytes();
    let digit = |j: usize| bytes.get(j).is_some_and(u8::is_ascii_digit);
    let alone = |j: usize| {
        bytes
            .get(j)
            .is_none_or(|b| !b.is_ascii_alphanumeric() && *b != b'.')
    };
    let after_ok = i == 0 || bytes[i - 1] != b'.';
    if !after_ok {
        return None;
    }
    if (i..i + 6).all(digit) && alone(i + 6) {
        return Some(6);
    }
    if (i..i + 3).all(digit)
        && matches!(bytes.get(i + 3), Some(b' ' | b'-'))
        && (i + 4..i + 7).all(digit)
        && alone(i + 7)
    {
        return Some(7);
    }
    None
}

/// A long random-looking token (base64 and the like): 24 characters or more
/// with digits, capitals and small letters all in it.
fn secret_token(word: &str) -> bool {
    word.len() >= 24
        && word.bytes().any(|b| b.is_ascii_digit())
        && word.bytes().any(|b| b.is_ascii_uppercase())
        && word.bytes().any(|b| b.is_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Everything the report must never hold, as it might reach a log line.
    const SECRETS: [&str; 12] = [
        "bunker://3bf0c63fcb93463407af97a5e5ee64fa883d107ef9e558472c4eb9aaaefa459d?relay=wss://relay.example&secret=hunter2",
        "nostrconnect://79be667ef9dcbbac55a06295ce870b07029bfcdb2dce28d959f2815b16f81798?secret=abc",
        "nsec1vl029mgpspedva04g90vltkh6fvh240zqtv9k0t9af8935ke9laqsnlfe5",
        "npub180cvv07tjdrrgpa0j7j7tmnyl2yr6yr7l8j4s3evf6u64th6gkwsyjh6w6",
        "pecking-order://keep/0123456789abcdef0123456789abcdef/s3cr3tPassWord",
        "pecking-order://friend?k=abcdefABCDEF0123456789zzzz",
        "KMT RWX",
        "KMTRWX",
        "123 456",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        "QmFzZTY0VG9rZW5XaXRoTWl4ZWRDYXNlMTIz",
        "ncryptsec1qgg9947rlpvqu76pj5ecreduf9jxhselq2nae2kghhvd5g7dgjtcxfqtd67p9m0w57lspw8gsq6yphnm8623nsl8xn9j4jdzz84zm3frztj3z7s35vpzmqf6ksu8r89qk5z2zxfmu5gv8th8wclt0h4p",
    ];

    #[test]
    fn scrub_takes_every_secret_out() {
        for secret in SECRETS {
            let line = format!("joining with \"{secret}\" now");
            let clean = scrub(&line);
            assert!(!clean.contains(secret), "{secret} survived: {clean}");
            assert!(clean.starts_with("joining with \""), "{clean}");
            assert!(clean.ends_with("\" now"), "{clean}");
        }
        // Room codes as typed into the code box, after a label.
        assert_eq!(scrub("code: KMT-RWX."), "code: [code].");
        // The rest of a line is left alone.
        let kept =
            "Pecking Order 0.9.58 · rules 60 · Vulkan · NVIDIA GeForce RTX 3060 at main.rs:4400:12";
        assert_eq!(scrub(kept), kept);
        assert_eq!(
            scrub("   7: pecking_order::GameApp::frame_with_a_long_function_name"),
            "   7: pecking_order::GameApp::frame_with_a_long_function_name"
        );
    }

    #[test]
    fn the_ring_keeps_the_last_lines() {
        let mut ring = VecDeque::new();
        for n in 0..RING_LINES + 20 {
            push_lines(&mut ring, &format!("ring test line {n}"));
        }
        assert_eq!(ring.len(), RING_LINES);
        assert!(!ring.iter().any(|l| l == "ring test line 19"));
        assert!(
            ring.iter()
                .any(|l| l == &format!("ring test line {}", RING_LINES + 19))
        );
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "peck-crash-{name}-{}-{:?}",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    /// The hook writes a report for a panic in a thread: the version, rules
    /// 60, a backtrace frame, and none of the secrets in the ring or message.
    #[test]
    fn a_panic_writes_a_scrubbed_report() {
        let dir = temp_dir("panic");
        for secret in SECRETS {
            note(format!("about to join {secret}"));
        }
        set_place("Join", "internet");
        let previous = std::panic::take_hook();
        install(dir.clone(), false);
        let joined = std::thread::Builder::new()
            .name("crash-test".into())
            .spawn(|| panic!("test crash with room code KMT RWX and {}", SECRETS[2]))
            .expect("thread")
            .join();
        std::panic::set_hook(previous);
        assert!(joined.is_err());
        // Other tests may panic while the hook is in: find this one's report.
        let text = std::fs::read_dir(&dir)
            .expect("dir")
            .flatten()
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("crash-") && name.ends_with(".txt")
            })
            .filter_map(|e| std::fs::read_to_string(e.path()).ok())
            .find(|text| text.contains("thread 'crash-test' panicked"))
            .expect("a crash-<time>.txt report");
        assert!(text.contains(env!("CARGO_PKG_VERSION")), "{text}");
        let rules = format!("rules {}", peck_session::VERSION);
        assert!(text.contains(&rules), "{text}");
        assert!(text.contains("test crash with room code"), "{text}");
        assert!(text.contains("Page: Join · link: internet"), "{text}");
        let backtrace = text
            .split("Backtrace:\n")
            .nth(1)
            .and_then(|rest| rest.split("\n\nLast ").next())
            .expect("a backtrace section");
        assert!(
            backtrace.lines().any(|l| {
                let l = l.trim_start();
                l.split(':')
                    .next()
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            }),
            "no backtrace frame in {backtrace}"
        );
        assert!(text.contains("about to join bunker://[removed]"), "{text}");
        for secret in SECRETS {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
        for pattern in ["KMT RWX", "KMTRWX", "nsec1", "secret="] {
            assert!(!text.contains(pattern), "{pattern} in {text}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A crash file newer than the last clean exit means the last session
    /// crashed; a clean exit after it clears that.
    #[test]
    fn a_crash_is_noticed_until_a_clean_exit() {
        let dir = temp_dir("notice");
        assert_eq!(unclean_exit(&dir), None);
        mark_clean_exit(&dir);
        std::thread::sleep(std::time::Duration::from_millis(20));
        let crash = write(&dir, "panic", "test", "").expect("report");
        assert_eq!(unclean_exit(&dir), Some(crash.clone()));
        std::thread::sleep(std::time::Duration::from_millis(20));
        mark_clean_exit(&dir);
        assert_eq!(unclean_exit(&dir), None);
        // No marker at all: the crash shows.
        std::fs::remove_file(dir.join(CLEAN_EXIT)).expect("marker");
        assert_eq!(unclean_exit(&dir), Some(crash));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_gpu_fault_is_kept_once() {
        let _ = take_gpu_fault();
        gpu_fault("device lost: first".into());
        gpu_fault("validation: second".into());
        assert_eq!(take_gpu_fault().as_deref(), Some("device lost: first"));
        assert_eq!(take_gpu_fault(), None);
    }
}
