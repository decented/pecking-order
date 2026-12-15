//! Clip export from the replay viewer: the grabbed frames become a looping
//! animated GIF, written on a worker thread so the viewer stays responsive.
use std::{
    fs::{self, File},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

/// Hundredths of a second each frame shows for: three ticks at 60 Hz.
const DELAY: u16 = 5;

/// Where the next clip goes: a "clips" folder beside the replays.
pub fn clip_path(data: &Path) -> PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    data.join(crate::saved_media::CLIPS).join(format!(
        "pecking-order-{}-{:09}-{}.gif",
        now.as_secs(),
        now.subsec_nanos(),
        std::process::id()
    ))
}

/// Write `frames` to `path` as a looping GIF.
pub fn encode(frames: Vec<image::RgbaImage>, path: PathBuf) -> Result<PathBuf, String> {
    if let Some(folder) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    write_export(&path, false, |file| write_gif(frames, file)).map_err(|e| e.to_string())?;
    Ok(path)
}

fn write_gif(frames: Vec<image::RgbaImage>, writer: impl Write) -> io::Result<()> {
    let first = frames
        .first()
        .ok_or_else(|| io::Error::other("The clip has no frames."))?;
    let (w, h) = first.dimensions();
    let (w16, h16) = (
        u16::try_from(w).map_err(|_| io::Error::other("The clip is too wide."))?,
        u16::try_from(h).map_err(|_| io::Error::other("The clip is too tall."))?,
    );
    let mut encoder =
        gif::Encoder::new(BufWriter::new(writer), w16, h16, &[]).map_err(io::Error::other)?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(io::Error::other)?;
    for image in frames.into_iter().filter(|f| f.dimensions() == (w, h)) {
        let mut pixels = image.into_raw();
        let mut frame = gif::Frame::from_rgba_speed(w16, h16, &mut pixels, 10);
        frame.delay = DELAY;
        encoder.write_frame(&frame).map_err(io::Error::other)?;
    }
    encoder.into_inner().map_err(io::Error::other)?.flush()
}

/// Publish a completed export from a temporary sibling. Gallery migration
/// replaces its previous CSV, while clips use a fresh filename.
pub(crate) fn write_export(
    path: &Path,
    replace: bool,
    write: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
    let when = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let temporary = path.with_extension(format!("{}-{when}-{sequence}.tmp", std::process::id()));
    let mut file = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = write(&mut file).and_then(|()| file.sync_all());
    drop(file);
    let published = written.and_then(|()| {
        if !replace {
            match fs::symlink_metadata(path) {
                Ok(_) => return Err(io::ErrorKind::AlreadyExists.into()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        fs::rename(&temporary, path)
    });
    if published.is_err() {
        let _ = fs::remove_file(temporary);
    }
    published
}

/// Encode on a worker thread; the receiver gets the outcome.
pub fn spawn(
    frames: Vec<image::RgbaImage>,
    path: PathBuf,
) -> std::sync::mpsc::Receiver<Result<PathBuf, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(encode(frames, path));
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FullAfter<'a> {
        file: &'a mut File,
        remaining: usize,
    }

    impl Write for FullAfter<'_> {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.remaining == 0 {
                return Err(io::ErrorKind::StorageFull.into());
            }
            let count = self.file.write(&bytes[..bytes.len().min(self.remaining)])?;
            self.remaining -= count;
            Ok(count)
        }

        fn flush(&mut self) -> io::Result<()> {
            self.file.flush()
        }
    }

    #[test]
    fn final_buffer_failure_does_not_publish_a_clip() {
        let dir = std::env::temp_dir().join(format!("peck-clip-flush-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clip.gif");
        let frames = vec![image::RgbaImage::from_pixel(32, 18, image::Rgba([1, 2, 3, 255])); 4];
        let error = write_export(&path, false, |file| {
            write_gif(frames, FullAfter { file, remaining: 0 })
        })
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn midway_write_failure_cleans_up_and_preserves_a_prior_clip() {
        let dir = std::env::temp_dir().join(format!("peck-clip-midway-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("clip.gif");
        let prior = image::RgbaImage::from_pixel(32, 18, image::Rgba([1, 2, 3, 255]));
        encode(vec![prior], path.clone()).unwrap();
        let previous = fs::read(&path).unwrap();

        let detailed = image::RgbaImage::from_fn(128, 128, |x, y| {
            let color = (x + y * 128).wrapping_mul(0x9e37_79b9).to_le_bytes();
            image::Rgba([color[1], color[2], color[3], 255])
        });
        let frames = vec![detailed; 8];
        let mut written = 0;
        let result = write_export(&path, false, |file| {
            let writer = FullAfter {
                file,
                remaining: 9_000,
            };
            let result = write_gif(frames, writer);
            written = file.metadata().unwrap().len();
            result
        });
        assert!(result.is_err());
        assert_eq!(written, 9_000);
        assert_eq!(fs::read(&path).unwrap(), previous);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn frames_become_a_looping_gif() {
        let dir = std::env::temp_dir().join(format!("peck-clip-{}", std::process::id()));
        let frames: Vec<_> = (0..4u8)
            .map(|n| image::RgbaImage::from_pixel(32, 18, image::Rgba([n * 60, 90, 30, 255])))
            .collect();
        let path = encode(frames, dir.join("clip.gif")).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"GIF89a"));
        assert_eq!(bytes.last(), Some(&0x3b));
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(bytes.as_slice()).unwrap();
        let mut count = 0;
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            assert_eq!(frame.delay, DELAY);
            count += 1;
        }
        assert_eq!(count, 4);
        assert_eq!(decoder.repeat(), gif::Repeat::Infinite);
        assert!(encode(Vec::new(), dir.join("none.gif")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
