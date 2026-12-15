//! The saved photos and clips: listing them for Replays, their pictures,
//! and saving a copy somewhere the player chooses.
use egui::{ColorImage, TextureHandle};
use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, SyncSender, TryRecvError, channel, sync_channel},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Where photo mode saves its pictures, beside the replays.
pub const PHOTOS: &str = "photos";
/// Where the replay viewer saves its clips.
pub const CLIPS: &str = "clips";
/// The longest side of a thumbnail and of the large view, in pixels.
const THUMB: u32 = 320;
const LARGE: u32 = 1280;
/// The most pixels a picture may have to be opened at all.
const MOST_PIXELS: u64 = 64 << 20;
/// Thumbnails asked for and not yet made, at most.
const ASKED: usize = 12;
/// Thumbnails kept when they are scrolled out of view.
const KEPT: usize = 60;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Photo,
    Clip,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Photo => "Photo",
            Self::Clip => "Clip",
        }
    }
    fn extension(self) -> &'static str {
        match self {
            Self::Photo => "png",
            Self::Clip => "gif",
        }
    }
}

/// One saved photo or clip.
#[derive(Clone, PartialEq, Debug)]
pub struct Item {
    pub path: PathBuf,
    pub kind: Kind,
    pub modified: SystemTime,
    pub bytes: u64,
}

impl Item {
    /// "2026-12-14".
    pub fn date(&self) -> String {
        let secs = self
            .modified
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        crate::ghost::day_date(secs / 86_400)
    }
    /// "640 KB", "3.1 MB".
    pub fn size(&self) -> String {
        match self.bytes {
            b if b < 1 << 20 => format!("{} KB", b.div_ceil(1 << 10)),
            b => format!("{:.1} MB", b as f64 / f64::from(1 << 20)),
        }
    }
    /// The name a copy is offered under.
    fn copy_name(&self) -> String {
        format!(
            "Pecking Order {} {}.{}",
            self.kind.label().to_lowercase(),
            self.date(),
            self.kind.extension()
        )
    }
}

/// Every photo and clip saved under `data`, newest first.
pub fn list(data: &Path) -> Vec<Item> {
    let mut out = Vec::new();
    for (folder, kind) in [(PHOTOS, Kind::Photo), (CLIPS, Kind::Clip)] {
        let Ok(entries) = fs::read_dir(data.join(folder)) else {
            continue;
        };
        for path in entries.flatten().map(|e| e.path()) {
            let ours = path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(kind.extension()));
            let Some(file) = fs::metadata(&path).ok().filter(|f| ours && f.is_file()) else {
                continue;
            };
            out.push(Item {
                path,
                kind,
                modified: file.modified().unwrap_or(UNIX_EPOCH),
                bytes: file.len(),
            });
        }
    }
    out.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.path.cmp(&a.path))
    });
    out
}

/// What the player does on the Clips and photos tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    /// Show the photos and clips (or the recordings).
    Tab(bool),
    Refresh,
    /// Open one of the list, large.
    View(usize),
    Close,
    SaveAs,
    ShowFolder,
    /// Delete the open one (confirmed on the button).
    Delete,
    /// Play or pause the open clip.
    Play,
}

/// A thumbnail: being made, ready, or of a file that doesn't open.
pub enum Thumb {
    Asked,
    Ready(TextureHandle),
    Broken,
}

/// Makes thumbnails one at a time on a thread of its own, which ends when
/// this is dropped.
struct Loader {
    ask: Sender<(PathBuf, Kind)>,
    made: Receiver<(PathBuf, Option<ColorImage>)>,
}

impl Loader {
    fn start() -> Option<Self> {
        let (ask, asked) = channel::<(PathBuf, Kind)>();
        let (send, made) = channel();
        std::thread::Builder::new()
            .name("saved-thumbnails".into())
            .spawn(move || {
                for (path, kind) in asked {
                    let image = first_picture(&path, kind, THUMB);
                    if send.send((path, image)).is_err() {
                        break;
                    }
                }
            })
            .ok()?;
        Some(Self { ask, made })
    }
}

/// The photo or clip shown large.
pub struct View {
    pub item: Item,
    pub texture: Option<TextureHandle>,
    pub broken: bool,
    pub playing: bool,
    /// The next pictures, read a few ahead on a thread that ends when this
    /// is dropped. Each comes with the seconds it shows for.
    frames: Option<Receiver<(ColorImage, f64)>>,
    next_at: f64,
}

type Outcome = Result<String, String>;

/// The Clips and photos tab.
#[derive(Default)]
pub struct Gallery {
    /// Whether Replays shows this tab.
    pub open: bool,
    pub items: Vec<Item>,
    pub view: Option<View>,
    /// The tile to give focus back to, after the large view closes.
    pub refocus: Option<PathBuf>,
    scan: Option<Receiver<Vec<Item>>>,
    thumbs: HashMap<PathBuf, Thumb>,
    loader: Option<Loader>,
    /// The file being saved as, while its window is open or it is copied.
    saving: Option<(PathBuf, Receiver<Outcome>)>,
    showing: Option<Receiver<Outcome>>,
}

impl Gallery {
    /// Do `act`. Returns what to say about it.
    pub fn act(
        &mut self,
        act: Act,
        data: &Path,
        window: Option<&winit::window::Window>,
        still: bool,
    ) -> Outcome {
        match act {
            Act::Tab(open) => {
                self.leave();
                self.open = open;
                if open {
                    self.rescan(data);
                }
            }
            Act::Refresh => {
                self.thumbs.clear();
                self.rescan(data);
            }
            Act::View(index) => {
                let item = self.items.get(index).ok_or("That file is gone.")?.clone();
                self.view = Some(View::open(item, !still));
            }
            Act::Close => self.refocus = self.view.take().map(|view| view.item.path),
            Act::Play => {
                if let Some(view) = &mut self.view {
                    view.playing = !view.playing;
                }
            }
            Act::SaveAs => {
                let view = self.view.as_ref().ok_or("Choose a photo or clip first.")?;
                if self.saving.is_some() {
                    return Err("Finish the save that is already open first.".into());
                }
                let mut dialog = rfd::AsyncFileDialog::new();
                if let Some(window) = window {
                    dialog = dialog.set_parent(window);
                }
                let item = view.item.clone();
                let path = item.path.clone();
                self.saving = Some((path, save_as(item, dialog)?));
                return Ok("Choose where to save it.".into());
            }
            Act::ShowFolder => {
                let view = self.view.as_ref().ok_or("Choose a photo or clip first.")?;
                self.showing = Some(show_in_folder(view.item.path.clone())?);
            }
            Act::Delete => {
                let view = self.view.as_ref().ok_or("Choose a photo or clip first.")?;
                let item = view.item.clone();
                if self.saving.as_ref().is_some_and(|(p, _)| *p == item.path) {
                    return Err("Finish saving this one before you delete it.".into());
                }
                match fs::remove_file(&item.path) {
                    Err(error) if error.kind() != io::ErrorKind::NotFound => {
                        return Err(format!("Couldn’t delete it. {error}"));
                    }
                    _ => {}
                }
                self.view = None;
                self.thumbs.remove(&item.path);
                if let Some(at) = self.items.iter().position(|i| i.path == item.path) {
                    self.items.remove(at);
                    // Focus goes to the one that takes its place.
                    let next = self.items.get(at).or(self.items.last());
                    self.refocus = next.map(|i| i.path.clone());
                }
                return Ok(format!("{} deleted.", item.kind.label()));
            }
        }
        Ok(String::new())
    }

    /// A clip or photo was saved: list it if the list is showing.
    pub fn added(&mut self, data: &Path) {
        if self.open {
            self.rescan(data);
        }
    }

    fn rescan(&mut self, data: &Path) {
        let (send, receive) = channel();
        let data = data.to_owned();
        let started = std::thread::Builder::new()
            .name("saved-media".into())
            .spawn(move || send.send(list(&data)));
        self.scan = started.is_ok().then_some(receive);
    }

    /// Whether the list is still being read for the first time.
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Once a frame, whatever the page. Off Replays (`here` is false) the
    /// tab closes and its pictures are freed; a save carries on. Returns
    /// how a save or Show in folder went, when one ends.
    pub fn poll(&mut self, here: bool) -> Option<String> {
        if !here && self.open {
            self.leave();
        }
        let mut news = None;
        if let Some((_, job)) = &self.saving
            && let Some(outcome) = ended(job, "Couldn’t save it. The copy stopped early.")
        {
            self.saving = None;
            news = Some(outcome.unwrap_or_else(|error| error));
        }
        if let Some(job) = &self.showing
            && let Some(outcome) = ended(job, "Couldn’t open the folder.")
        {
            self.showing = None;
            news = outcome.err().or(news);
        }
        news
    }

    fn leave(&mut self) {
        let (saving, showing) = (self.saving.take(), self.showing.take());
        *self = Self {
            saving,
            showing,
            ..Self::default()
        };
    }

    /// Take in what the threads have ready, as the tab is drawn.
    pub fn tend(&mut self, ctx: &egui::Context) {
        if let Some(scan) = &self.scan {
            match scan.try_recv() {
                Ok(items) => {
                    self.items = items;
                    self.scan = None;
                }
                Err(TryRecvError::Disconnected) => self.scan = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(loader) = &self.loader {
            for (path, image) in loader.made.try_iter() {
                let thumb = image.map_or(Thumb::Broken, |image| {
                    Thumb::Ready(ctx.load_texture("saved thumbnail", image, Default::default()))
                });
                self.thumbs.insert(path, thumb);
            }
        }
        if let Some(view) = &mut self.view {
            view.tend(ctx);
        }
        let busy = self.scan.is_some()
            || self.saving.is_some()
            || self.showing.is_some()
            || self.asked() > 0;
        if busy {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }

    fn asked(&self) -> usize {
        self.thumbs
            .values()
            .filter(|t| matches!(t, Thumb::Asked))
            .count()
    }

    /// The thumbnail of the `index`th item, asked for if there is none yet.
    pub fn thumb(&mut self, index: usize) -> Option<&Thumb> {
        let item = self.items.get(index)?;
        if !self.thumbs.contains_key(&item.path) && self.asked() < ASKED {
            if self.loader.is_none() {
                self.loader = Loader::start();
            }
            let sent = self
                .loader
                .as_ref()
                .is_some_and(|l| l.ask.send((item.path.clone(), item.kind)).is_ok());
            let thumb = if sent { Thumb::Asked } else { Thumb::Broken };
            self.thumbs.insert(item.path.clone(), thumb);
        }
        self.thumbs.get(&item.path)
    }

    /// Free thumbnails far from the rows showing, `seen`.
    pub fn trim_thumbs(&mut self, seen: std::ops::Range<usize>) {
        if self.thumbs.len() <= KEPT {
            return;
        }
        let near = seen.start.saturating_sub(KEPT / 4)..seen.end + KEPT / 4;
        let keep: std::collections::HashSet<_> = self
            .items
            .iter()
            .enumerate()
            .filter(|(i, _)| near.contains(i))
            .map(|(_, item)| &item.path)
            .collect();
        self.thumbs
            .retain(|path, thumb| matches!(thumb, Thumb::Asked) || keep.contains(path));
    }
}

/// How a job ended, or `None` while it runs.
fn ended(job: &Receiver<Outcome>, lost: &str) -> Option<Outcome> {
    match job.try_recv() {
        Ok(outcome) => Some(outcome),
        Err(TryRecvError::Disconnected) => Some(Err(lost.to_owned())),
        Err(TryRecvError::Empty) => None,
    }
}

impl View {
    fn open(item: Item, playing: bool) -> Self {
        // Two pictures wait at most: a clip is never held whole.
        let (send, receive) = sync_channel(2);
        let (path, kind) = (item.path.clone(), item.kind);
        let started =
            std::thread::Builder::new()
                .name("saved-view".into())
                .spawn(move || match kind {
                    Kind::Photo => {
                        if let Some(image) = first_picture(&path, kind, LARGE) {
                            let _ = send.send((image, 0.));
                        }
                    }
                    Kind::Clip => play(&path, &send),
                });
        Self {
            item,
            texture: None,
            broken: started.is_err(),
            playing,
            frames: started.is_ok().then_some(receive),
            next_at: 0.,
        }
    }

    fn tend(&mut self, ctx: &egui::Context) {
        let Some(frames) = &self.frames else {
            return;
        };
        let now = ctx.input(|i| i.time);
        let first = self.texture.is_none();
        if first || self.playing && now >= self.next_at {
            match frames.try_recv() {
                Ok((image, seconds)) => {
                    match &mut self.texture {
                        Some(texture) => texture.set(image, Default::default()),
                        None => {
                            let name = "saved picture";
                            self.texture = Some(ctx.load_texture(name, image, Default::default()));
                        }
                    }
                    self.next_at = now + seconds;
                }
                Err(TryRecvError::Disconnected) => {
                    self.broken = first;
                    self.frames = None;
                    return;
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(20));
                    return;
                }
            }
        }
        if self.playing {
            let wait = (self.next_at - now).clamp(0., 1.);
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
    }
}

/// `image` no longer than `most` on its longest side.
fn shrunk(image: image::RgbaImage, most: u32) -> ColorImage {
    let (w, h) = image.dimensions();
    let long = w.max(h).max(1);
    let image = if long > most {
        let to = |side: u32| (u64::from(side) * u64::from(most) / u64::from(long)).max(1) as u32;
        image::imageops::thumbnail(&image, to(w), to(h))
    } else {
        image
    };
    let size = [image.width() as usize, image.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, image.as_raw())
}

fn first_picture(path: &Path, kind: Kind, most: u32) -> Option<ColorImage> {
    let image = match kind {
        Kind::Photo => {
            let (w, h) = image::image_dimensions(path).ok()?;
            if u64::from(w) * u64::from(h) > MOST_PIXELS {
                return None;
            }
            image::open(path).ok()?.to_rgba8()
        }
        Kind::Clip => Clip::open(path)?.next()?.0,
    };
    Some(shrunk(image, most))
}

/// Read the clip at `path` round and round into `send`, until nobody
/// wants more.
fn play(path: &Path, send: &SyncSender<(ColorImage, f64)>) {
    loop {
        let Some(clip) = Clip::open(path) else {
            return;
        };
        let mut shown = 0;
        for (image, seconds) in clip {
            shown += 1;
            if send.send((shrunk(image, LARGE), seconds)).is_err() {
                return;
            }
        }
        // One picture doesn't move, and none doesn't open.
        if shown < 2 {
            return;
        }
    }
}

/// A GIF's pictures in turn, each whole, with the seconds it shows for.
struct Clip {
    decoder: gif::Decoder<io::BufReader<fs::File>>,
    canvas: image::RgbaImage,
}

impl Clip {
    fn open(path: &Path) -> Option<Self> {
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let file = io::BufReader::new(fs::File::open(path).ok()?);
        let decoder = options.read_info(file).ok()?;
        let (w, h) = (u32::from(decoder.width()), u32::from(decoder.height()));
        if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MOST_PIXELS {
            return None;
        }
        Some(Self {
            decoder,
            canvas: image::RgbaImage::new(w, h),
        })
    }
}

impl Iterator for Clip {
    type Item = (image::RgbaImage, f64);
    fn next(&mut self) -> Option<Self::Item> {
        let frame = self.decoder.read_next_frame().ok()??;
        let (left, top) = (u32::from(frame.left), u32::from(frame.top));
        let width = usize::from(frame.width).max(1);
        let before = (frame.dispose == gif::DisposalMethod::Previous).then(|| self.canvas.clone());
        let mut covered = Vec::new();
        for (i, pixel) in frame.buffer.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (left + (i % width) as u32, top + (i / width) as u32);
            if x < self.canvas.width() && y < self.canvas.height() {
                if pixel[3] > 0 {
                    self.canvas.put_pixel(x, y, image::Rgba(*pixel));
                }
                if frame.dispose == gif::DisposalMethod::Background {
                    covered.push((x, y));
                }
            }
        }
        let shown = self.canvas.clone();
        if let Some(before) = before {
            self.canvas = before;
        }
        for (x, y) in covered {
            self.canvas.put_pixel(x, y, image::Rgba([0; 4]));
        }
        // Viewers show a frame with no time, or almost none, for a tenth.
        let delay = if frame.delay < 2 { 10 } else { frame.delay };
        Some((shown, f64::from(delay) / 100.))
    }
}

/// How the save window ended.
enum Answer {
    Picked(PathBuf),
    Cancelled,
    /// No window could open.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Unavailable,
}

/// Ask where to save a copy of `item` and make it, on a thread.
fn save_as(item: Item, dialog: rfd::AsyncFileDialog) -> Result<Receiver<Outcome>, String> {
    let folders = save_folders();
    let mut name = item.copy_name();
    if let Some(folder) = folders.first() {
        name = free_name(folder, &name);
    }
    let extension = item.kind.extension();
    let mut dialog = dialog
        .set_title(format!("Save the {} as", item.kind.label().to_lowercase()))
        .add_filter(extension.to_uppercase(), &[extension]);
    if let Some(folder) = folders.first() {
        dialog = dialog.set_directory(folder);
    }
    let ask = asking(dialog, folders.first().cloned(), name);
    let (send, receive) = channel();
    std::thread::Builder::new()
        .name("save-as".into())
        .spawn(move || send.send(finish(&item, ask(), &folders)))
        .map_err(|error| format!("Couldn’t save it. {error}"))?;
    Ok(receive)
}

/// Open the save window, through the desktop's portal or else zenity.
#[cfg(target_os = "linux")]
fn asking(
    dialog: rfd::AsyncFileDialog,
    folder: Option<PathBuf>,
    name: String,
) -> impl FnOnce() -> Answer + Send + 'static {
    move || {
        let dialog = if portal_answers(zbus::blocking::connection::Builder::session()) {
            dialog.set_file_name(name)
        } else if on_path("zenity") {
            // Zenity takes its folder from the name.
            let full = folder.map_or_else(|| name.clone().into(), |f| f.join(&name));
            dialog.set_file_name(full.to_string_lossy())
        } else {
            return Answer::Unavailable;
        };
        answer(pollster::block_on(dialog.save_file()))
    }
}

/// Open the save window.
#[cfg(not(target_os = "linux"))]
fn asking(
    dialog: rfd::AsyncFileDialog,
    _folder: Option<PathBuf>,
    name: String,
) -> impl FnOnce() -> Answer + Send + 'static {
    // macOS wants its window made on the main thread.
    let asked = dialog.set_file_name(name).save_file();
    move || answer(pollster::block_on(asked))
}

fn answer(picked: Option<rfd::FileHandle>) -> Answer {
    picked.map_or(Answer::Cancelled, |file| {
        Answer::Picked(file.path().to_owned())
    })
}

/// Whether the desktop portal can open file windows.
#[cfg(target_os = "linux")]
fn portal_answers(session: zbus::Result<zbus::blocking::connection::Builder<'_>>) -> bool {
    session
        .and_then(|s| s.method_timeout(Duration::from_secs(8)).build())
        .and_then(|bus| {
            bus.call_method(
                Some("org.freedesktop.portal.Desktop"),
                "/org/freedesktop/portal/desktop",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &("org.freedesktop.portal.FileChooser", "version"),
            )
        })
        .is_ok()
}

#[cfg(target_os = "linux")]
fn on_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(program).is_file()))
}

/// Make the copy the player asked for. With no save window to ask in, it
/// goes to the first of `folders` that takes it, under a name not in use.
fn finish(item: &Item, answer: Answer, folders: &[PathBuf]) -> Outcome {
    match answer {
        Answer::Cancelled => Ok("Nothing was saved.".into()),
        Answer::Picked(picked) => {
            let path = with_extension(picked, item.kind);
            let real = |p: &Path| fs::canonicalize(p).ok();
            if real(&path).is_some_and(|p| Some(p) == real(&item.path)) {
                return Err("That is the game’s own copy. Choose another name or folder.".into());
            }
            copy(&item.path, &path, true)
                .map(|()| format!("Saved to {}", path.display()))
                .map_err(|error| format!("Couldn’t save to {}. {error}", path.display()))
        }
        Answer::Unavailable => {
            let mut last = "There is no Desktop folder.".to_owned();
            for folder in folders {
                let path = folder.join(free_name(folder, &item.copy_name()));
                match copy(&item.path, &path, false) {
                    Ok(()) => {
                        return Ok(format!(
                            "No save window could open, so it was saved to {}",
                            path.display()
                        ));
                    }
                    Err(error) => last = error.to_string(),
                }
            }
            Err(format!("Couldn’t save it. {last}"))
        }
    }
}

/// `picked` with the file's own extension. A name the save window didn't
/// ask about never replaces a file.
fn with_extension(picked: PathBuf, kind: Kind) -> PathBuf {
    let right = |ext: &std::ffi::OsStr| ext.eq_ignore_ascii_case(kind.extension());
    if picked.extension().is_some_and(right) {
        return picked;
    }
    let mut name = picked.file_name().unwrap_or_default().to_owned();
    name.push(".");
    name.push(kind.extension());
    let folder = picked.parent().unwrap_or(Path::new(""));
    folder.join(free_name(folder, &name.to_string_lossy()))
}

/// Copy `from` to `to`, whole or not at all.
fn copy(from: &Path, to: &Path, replace: bool) -> io::Result<()> {
    let mut source = fs::File::open(from)?;
    crate::clip_export::write_export(to, replace, |file| io::copy(&mut source, file).map(drop))
}

/// `name`, or "name (2)" and so on if `folder` has one already.
fn free_name(folder: &Path, name: &str) -> String {
    let free = |name: &str| fs::symlink_metadata(folder.join(name)).is_err();
    if free(name) {
        return name.to_owned();
    }
    let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
    (2..)
        .map(|n| format!("{stem} ({n}).{extension}"))
        .find(|name| free(name))
        .unwrap_or_else(|| name.to_owned())
}

/// The Desktop, Pictures and home folders that exist, in that order.
fn save_folders() -> Vec<PathBuf> {
    user_folders()
        .into_iter()
        .filter(|folder| folder.is_dir())
        .collect()
}

#[cfg(not(windows))]
fn user_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        return Vec::new();
    };
    let config = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| home.join(".config"));
    let dirs = fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    named_folders(&dirs, home)
}

/// The folders as the desktop's `user-dirs.dirs` names them.
#[cfg(not(windows))]
fn named_folders(dirs: &str, home: PathBuf) -> Vec<PathBuf> {
    let named = |key: &str, usual: &str| {
        dirs.lines()
            .filter_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
            .map(|value| value.trim().trim_matches('"'))
            .find_map(|value| match value.strip_prefix("$HOME") {
                Some(rest) => Some(home.join(rest.trim_start_matches('/'))),
                None => Some(PathBuf::from(value)).filter(|p| p.is_absolute()),
            })
            .unwrap_or_else(|| home.join(usual))
    };
    vec![
        named("XDG_DESKTOP_DIR", "Desktop"),
        named("XDG_PICTURES_DIR", "Pictures"),
        home.clone(),
    ]
}

/// The folders as Windows names them: OneDrive may have moved them.
#[cfg(windows)]
fn user_folders() -> Vec<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell};
    [
        Shell::FOLDERID_Desktop,
        Shell::FOLDERID_Pictures,
        Shell::FOLDERID_Profile,
    ]
    .iter()
    .filter_map(|id| {
        let mut text = std::ptr::null_mut();
        // SAFETY: Windows writes a NUL-ended string, read before it is
        // freed. It is freed even when the call fails, as documented.
        unsafe {
            let found = Shell::SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut text);
            let path = (found >= 0 && !text.is_null()).then(|| {
                let length = (0..).take_while(|&i| *text.add(i) != 0).count();
                std::ffi::OsString::from_wide(std::slice::from_raw_parts(text, length)).into()
            });
            CoTaskMemFree(text.cast());
            path
        }
    })
    .collect()
}

/// Show `path` in the file manager, picked out where it can be.
fn show_in_folder(path: PathBuf) -> Result<Receiver<Outcome>, String> {
    let (send, receive) = channel();
    std::thread::Builder::new()
        .name("show-in-folder".into())
        .spawn(move || {
            let folder = path.parent().unwrap_or(Path::new(""));
            let shown = if path.exists() && picked_out(&path) {
                Ok(())
            } else {
                crate::crash::open_folder(folder)
            };
            let _ = send.send(shown.map(|()| String::new()).map_err(|error| {
                format!("Couldn’t open the folder {}. {error}", folder.display())
            }));
        })
        .map_err(|error| format!("Couldn’t open the folder. {error}"))?;
    Ok(receive)
}

/// Ask the file manager to open the folder with the file selected.
#[cfg(target_os = "linux")]
fn picked_out(path: &Path) -> bool {
    zbus::blocking::connection::Builder::session()
        .and_then(|s| s.method_timeout(Duration::from_secs(8)).build())
        .and_then(|bus| {
            bus.call_method(
                Some("org.freedesktop.FileManager1"),
                "/org/freedesktop/FileManager1",
                Some("org.freedesktop.FileManager1"),
                "ShowItems",
                &(vec![file_uri(path)], ""),
            )
        })
        .is_ok()
}

#[cfg(target_os = "linux")]
fn file_uri(path: &Path) -> String {
    use std::{fmt::Write, os::unix::ffi::OsStrExt};
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~".contains(&byte) {
            uri.push(byte.into());
        } else {
            let _ = write!(uri, "%{byte:02X}");
        }
    }
    uri
}

#[cfg(windows)]
fn picked_out(path: &Path) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .is_ok()
}

#[cfg(not(any(windows, target_os = "linux")))]
fn picked_out(_path: &Path) -> bool {
    false
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A folder of its own, removed afterwards.
    struct Folder(PathBuf);
    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("peck-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// A desert at dusk with a sun `at` across it, for samples.
    fn picture(w: u32, h: u32, at: f32) -> image::RgbaImage {
        image::RgbaImage::from_fn(w, h, |x, y| {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let far = ((u - at) * w as f32).hypot((v - 0.35) * h as f32);
            let c = if far < h as f32 * 0.12 {
                [255, 236, 190]
            } else if v > 0.7 + 0.05 * (u * 9.).sin() {
                [150, 74, 44]
            } else {
                [236, (200. - 90. * v) as u8, (150. - 60. * v) as u8]
            };
            image::Rgba([c[0], c[1], c[2], 255])
        })
    }

    /// Photos and clips under `data`, the last made the newest.
    pub(crate) fn samples(data: &Path) {
        let start = SystemTime::now() - Duration::from_secs(40_000);
        for n in 0..7u32 {
            let at = 0.15 + n as f32 * 0.1;
            let path = if n % 2 == 0 {
                let frames = (0..6).map(|f| picture(480, 270, at + f as f32 * 0.02));
                let path = data.join(CLIPS).join(format!("pecking-order-{n}.gif"));
                crate::clip_export::encode(frames.collect(), path).unwrap()
            } else {
                let path = data.join(PHOTOS).join(format!("pecking-order-{n}.png"));
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                picture(1600, 900, at).save(&path).unwrap();
                path
            };
            let file = fs::File::options().append(true).open(path).unwrap();
            let when = start + Duration::from_secs(u64::from(n) * 6_000);
            file.set_modified(when).unwrap();
        }
    }

    /// The tab with `data`'s files, every picture ready; `view` opens one.
    pub(crate) fn filled(ctx: &egui::Context, data: &Path, view: Option<usize>) -> Gallery {
        let mut gallery = Gallery {
            open: true,
            items: list(data),
            ..Default::default()
        };
        for item in gallery.items.clone() {
            let image = first_picture(&item.path, item.kind, THUMB).expect("a sample");
            let texture = ctx.load_texture("thumb", image, Default::default());
            gallery.thumbs.insert(item.path, Thumb::Ready(texture));
        }
        if let Some(item) = view.and_then(|i| gallery.items.get(i)).cloned() {
            gallery.view = Some(still(ctx, item));
        }
        gallery
    }

    /// Seven items that are on no disk, every picture ready.
    pub(crate) fn made_up(ctx: &egui::Context, view: Option<usize>) -> Gallery {
        let mut gallery = Gallery {
            open: true,
            ..Default::default()
        };
        for n in 0..7u64 {
            let (kind, name) = if n % 2 == 0 {
                (Kind::Clip, format!("/nowhere/clips/{n}.gif"))
            } else {
                (Kind::Photo, format!("/nowhere/photos/{n}.png"))
            };
            let path = PathBuf::from(name);
            let image = ColorImage::filled([16, 9], egui::Color32::BROWN);
            let texture = ctx.load_texture("thumb", image, Default::default());
            gallery.thumbs.insert(path.clone(), Thumb::Ready(texture));
            gallery.items.push(Item {
                path,
                kind,
                modified: SystemTime::now() - Duration::from_secs(90 + n * 50_000),
                bytes: 300_000 + n * 9_000_000,
            });
        }
        if let Some(item) = view.map(|i| gallery.items[i].clone()) {
            gallery.view = Some(View {
                item,
                texture: Some(ctx.load_texture(
                    "large",
                    ColorImage::filled([16, 9], egui::Color32::BROWN),
                    Default::default(),
                )),
                broken: false,
                playing: true,
                frames: None,
                next_at: 0.,
            });
        }
        gallery
    }

    fn still(ctx: &egui::Context, item: Item) -> View {
        let image = first_picture(&item.path, item.kind, LARGE).expect("a sample");
        View {
            item,
            texture: Some(ctx.load_texture("large", image, Default::default())),
            broken: false,
            playing: true,
            frames: None,
            next_at: 0.,
        }
    }

    fn wait<T>(mut ready: impl FnMut() -> Option<T>) -> T {
        for _ in 0..1_000 {
            if let Some(value) = ready() {
                return value;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("it never came");
    }

    #[test]
    fn the_list_has_both_folders_newest_first_and_nothing_else() {
        let data = Folder::new("media-list");
        assert!(list(&data.0).is_empty(), "no folders yet");
        samples(&data.0);
        fs::write(data.0.join(CLIPS).join("half.tmp"), b"x").unwrap();
        fs::write(data.0.join(PHOTOS).join("notes.txt"), b"x").unwrap();
        fs::create_dir(data.0.join(PHOTOS).join("folder.png")).unwrap();
        let items = list(&data.0);
        assert_eq!(items.len(), 7);
        assert!(items.windows(2).all(|w| w[0].modified >= w[1].modified));
        assert_eq!(items[0].kind, Kind::Clip);
        assert!(items[0].path.ends_with("clips/pecking-order-6.gif"));
        assert_eq!(items[1].kind, Kind::Photo);
        assert!(items.iter().all(|i| i.bytes > 0));
    }

    #[test]
    fn sizes_and_names_read_plainly() {
        let mut item = Item {
            path: "x.gif".into(),
            kind: Kind::Clip,
            modified: UNIX_EPOCH + Duration::from_secs(20_436 * 86_400),
            bytes: 900,
        };
        assert_eq!(item.size(), "1 KB");
        item.bytes = 3_250_000;
        assert_eq!(item.size(), "3.1 MB");
        assert_eq!(item.date(), "2025-12-14");
        assert_eq!(item.copy_name(), "Pecking Order clip 2025-12-14.gif");
    }

    #[test]
    fn a_taken_name_gets_the_next_number() {
        let folder = Folder::new("media-names");
        assert_eq!(free_name(&folder.0, "a.b.gif"), "a.b.gif");
        fs::write(folder.0.join("a.b.gif"), b"1").unwrap();
        assert_eq!(free_name(&folder.0, "a.b.gif"), "a.b (2).gif");
        fs::write(folder.0.join("a.b (2).gif"), b"2").unwrap();
        assert_eq!(free_name(&folder.0, "a.b.gif"), "a.b (3).gif");
    }

    #[test]
    fn with_no_window_the_copy_goes_to_the_first_folder_that_takes_it() {
        let data = Folder::new("media-fallback");
        samples(&data.0);
        let item = list(&data.0).remove(0);
        let desktop = data.0.join("Desktop");
        let pictures = data.0.join("Pictures");
        fs::create_dir(&pictures).unwrap();
        // The Desktop isn't there: Pictures takes it.
        let folders = [desktop.clone(), pictures.clone()];
        let said = finish(&item, Answer::Unavailable, &folders).unwrap();
        let first = pictures.join(item.copy_name());
        assert!(said.contains(&first.display().to_string()), "{said}");
        assert_eq!(fs::read(&first).unwrap(), fs::read(&item.path).unwrap());
        // Again: the first copy stays, beside a second.
        fs::write(&first, b"mine").unwrap();
        let said = finish(&item, Answer::Unavailable, &folders).unwrap();
        assert!(said.contains(" (2).gif"), "{said}");
        assert_eq!(fs::read(&first).unwrap(), b"mine");
        // With the Desktop there, it is first.
        fs::create_dir(&desktop).unwrap();
        let said = finish(&item, Answer::Unavailable, &folders).unwrap();
        assert!(said.contains("Desktop"), "{said}");
        assert!(finish(&item, Answer::Unavailable, &[]).is_err());
    }

    #[test]
    fn a_picked_name_keeps_its_kind_and_other_files() {
        let data = Folder::new("media-picked");
        samples(&data.0);
        let item = list(&data.0).remove(0);
        let source = fs::read(&item.path).unwrap();
        // The window asked about this one: it is replaced.
        let asked = data.0.join("mine.gif");
        fs::write(&asked, b"old").unwrap();
        finish(&item, Answer::Picked(asked.clone()), &[]).unwrap();
        assert_eq!(fs::read(&asked).unwrap(), source);
        // It didn't ask about "other.gif", only "other".
        let other = data.0.join("other.gif");
        fs::write(&other, b"old").unwrap();
        let said = finish(&item, Answer::Picked(data.0.join("other")), &[]).unwrap();
        assert!(said.ends_with("other (2).gif"), "{said}");
        assert_eq!(fs::read(&other).unwrap(), b"old");
        // Onto itself, or nowhere, is an error and the file stays.
        assert!(finish(&item, Answer::Picked(item.path.clone()), &[]).is_err());
        let lost = data.0.join("gone").join("x.gif");
        assert!(finish(&item, Answer::Picked(lost), &[]).is_err());
        assert_eq!(fs::read(&item.path).unwrap(), source);
        let said = finish(&item, Answer::Cancelled, &[]).unwrap();
        assert_eq!(said, "Nothing was saved.");
    }

    #[test]
    fn deleting_takes_the_file_and_its_row() {
        let data = Folder::new("media-delete");
        samples(&data.0);
        let mut gallery = Gallery {
            open: true,
            items: list(&data.0),
            ..Default::default()
        };
        let path = gallery.items[2].path.clone();
        let next = gallery.items[3].path.clone();
        assert!(gallery.act(Act::Delete, &data.0, None, false).is_err());
        gallery.act(Act::View(2), &data.0, None, false).unwrap();
        // Not while it is being saved.
        let (send, receive) = channel();
        gallery.saving = Some((path.clone(), receive));
        assert!(gallery.act(Act::Delete, &data.0, None, false).is_err());
        assert!(path.exists());
        drop(send);
        assert!(gallery.poll(true).expect("it ended").contains("Couldn’t"));
        let said = gallery.act(Act::Delete, &data.0, None, false).unwrap();
        assert_eq!(said, "Clip deleted.");
        assert!(!path.exists());
        assert_eq!(gallery.items.len(), 6);
        assert!(gallery.view.is_none());
        assert_eq!(gallery.refocus, Some(next));
    }

    #[test]
    fn pictures_load_off_the_main_thread_and_go_when_the_page_does() {
        let data = Folder::new("media-load");
        samples(&data.0);
        fs::write(data.0.join(PHOTOS).join("bad.png"), b"not a picture").unwrap();
        let ctx = egui::Context::default();
        let textures = |ctx: &egui::Context| ctx.tex_manager().read().num_allocated();
        let before = textures(&ctx);
        let mut gallery = Gallery::default();
        gallery.act(Act::Tab(true), &data.0, None, false).unwrap();
        wait(|| {
            gallery.tend(&ctx);
            (!gallery.scanning()).then_some(())
        });
        assert_eq!(gallery.items.len(), 8);
        wait(|| {
            gallery.tend(&ctx);
            (0..8)
                .all(|i| matches!(gallery.thumb(i), Some(Thumb::Ready(_) | Thumb::Broken)))
                .then_some(())
        });
        assert!(matches!(gallery.thumb(0), Some(Thumb::Broken)));
        assert!(matches!(gallery.thumb(1), Some(Thumb::Ready(_))));
        // The clip plays on past its six frames.
        gallery.act(Act::View(1), &data.0, None, false).unwrap();
        let view = gallery.view.as_mut().unwrap();
        for _ in 0..15 {
            wait(|| view.frames.as_ref().unwrap().try_recv().ok());
        }
        // Off the page, everything goes.
        assert!(textures(&ctx) > before);
        assert_eq!(gallery.poll(false), None);
        assert!(!gallery.open && gallery.view.is_none() && gallery.thumbs.is_empty());
        assert_eq!(textures(&ctx), before);
    }

    #[test]
    fn a_clip_holds_still_when_paused() {
        let data = Folder::new("media-still");
        samples(&data.0);
        let ctx = egui::Context::default();
        // Reduced motion opens it paused, on its first picture.
        let mut view = View::open(list(&data.0).remove(0), false);
        wait(|| {
            view.tend(&ctx);
            view.texture.is_some().then_some(())
        });
        let at = view.next_at;
        view.tend(&ctx);
        assert_eq!(view.next_at, at);
        assert!(!view.playing && !view.broken);
    }

    /// Opens the real save window on this desktop and says how it went.
    /// `cargo test --release -p pecking-order the_real_save_window -- --ignored --nocapture`
    #[test]
    #[ignore = "opens a window and waits for someone to answer it"]
    fn the_real_save_window() {
        let data = Folder::new("media-window");
        samples(&data.0);
        let job = save_as(list(&data.0).remove(0), rfd::AsyncFileDialog::new()).unwrap();
        println!("{:?}", job.recv().unwrap());
    }

    #[cfg(not(windows))]
    #[test]
    fn the_desktop_folder_is_the_one_the_desktop_names() {
        let home = PathBuf::from("/srv/players/rider");
        let dirs = "# a comment\nXDG_DESKTOP_DIR=\"$HOME/Schreibtisch\"\n";
        let folders = named_folders(dirs, home.clone());
        assert_eq!(folders[0], home.join("Schreibtisch"));
        assert_eq!(folders[1], home.join("Pictures"));
        assert_eq!(folders[2], home);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn no_session_bus_means_no_portal() {
        let nowhere = zbus::blocking::connection::Builder::address("unix:path=/nowhere/bus");
        assert!(!portal_answers(nowhere));
        assert_eq!(
            file_uri(Path::new("/a b/ü.png")),
            "file:///a%20b/%C3%BC.png"
        );
    }
}
