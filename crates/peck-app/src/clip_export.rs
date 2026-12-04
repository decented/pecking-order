//! Clip export from the replay viewer: the grabbed frames become a looping
//! animated GIF, written on a worker thread so the viewer stays responsive.
use std::path::PathBuf;

/// Hundredths of a second each frame shows for: three ticks at 60 Hz.
const DELAY: u16 = 5;

/// Where the next clip goes: a "clips" folder beside the replays.
pub fn clip_path(data: &std::path::Path) -> PathBuf {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    data.join("clips").join(format!(
        "pecking-order-{}-{:03}.gif",
        now.as_secs(),
        now.subsec_millis()
    ))
}

/// Write `frames` to `path` as a looping GIF.
pub fn encode(frames: Vec<image::RgbaImage>, path: PathBuf) -> Result<PathBuf, String> {
    let first = frames.first().ok_or("The clip has no frames.")?;
    let (w, h) = first.dimensions();
    let (w16, h16) = (
        u16::try_from(w).map_err(|_| "The clip is too wide.")?,
        u16::try_from(h).map_err(|_| "The clip is too tall.")?,
    );
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(&path).map_err(|e| e.to_string())?);
    let mut encoder = gif::Encoder::new(file, w16, h16, &[]).map_err(|e| e.to_string())?;
    encoder
        .set_repeat(gif::Repeat::Infinite)
        .map_err(|e| e.to_string())?;
    for image in frames.into_iter().filter(|f| f.dimensions() == (w, h)) {
        let mut pixels = image.into_raw();
        let mut frame = gif::Frame::from_rgba_speed(w16, h16, &mut pixels, 10);
        frame.delay = DELAY;
        encoder.write_frame(&frame).map_err(|e| e.to_string())?;
    }
    Ok(path)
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

    #[test]
    fn frames_become_a_looping_gif() {
        let dir = std::env::temp_dir().join(format!("peck-clip-{}", std::process::id()));
        let frames: Vec<_> = (0..4u8)
            .map(|n| image::RgbaImage::from_pixel(32, 18, image::Rgba([n * 60, 90, 30, 255])))
            .collect();
        let path = encode(frames, dir.join("clip.gif")).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert!(bytes.starts_with(b"GIF89a"));
        let mut options = gif::DecodeOptions::new();
        options.set_color_output(gif::ColorOutput::RGBA);
        let mut decoder = options.read_info(bytes.as_slice()).unwrap();
        let mut count = 0;
        while let Some(frame) = decoder.read_next_frame().unwrap() {
            assert_eq!(frame.delay, DELAY);
            count += 1;
        }
        assert_eq!(count, 4);
        assert!(encode(Vec::new(), dir.join("none.gif")).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
