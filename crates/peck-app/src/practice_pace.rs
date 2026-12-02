use glam::Vec3;
use peck_session::{Playback, Result, Trial};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, mpsc},
    thread,
};

#[derive(Clone, Copy)]
pub struct Marker {
    pub at: Vec3,
    pub direction: Vec3,
}

#[derive(Default)]
pub struct Pace {
    loaded_best: u32,
    loading: Option<(mpsc::Receiver<Vec<Vec3>>, Arc<()>)>,
    positions: Vec<Vec3>,
}

impl Pace {
    pub fn load_best(
        &mut self,
        directory: impl FnOnce() -> PathBuf,
        filename: Option<&str>,
        best: u32,
        splits: Option<[u32; 7]>,
    ) {
        if self.loaded_best == best {
            return;
        }
        self.loaded_best = best;
        self.positions.clear();
        self.loading = None;
        if best == 0 {
            return;
        }
        let folder = directory().join("records");
        let preferred = filename
            .and_then(|name| Path::new(name).file_name())
            .map(|name| folder.join(name));
        let (send, receive) = mpsc::channel();
        let active = Arc::new(());
        let worker = Arc::downgrade(&active);
        self.loading = thread::Builder::new()
            .name("practice-pace".into())
            .spawn(move || {
                let active = || worker.strong_count() != 0;
                let loaded = preferred
                    .as_ref()
                    .and_then(|path| load(path, best, splits, active).ok());
                let loaded = loaded.or_else(|| {
                    let mut files: Vec<_> = fs::read_dir(folder)
                        .ok()?
                        .flatten()
                        .take_while(|_| active())
                        .filter_map(|entry| {
                            let path = entry.path();
                            if path.extension().is_none_or(|ext| ext != "peck")
                                || preferred.as_ref() == Some(&path)
                            {
                                return None;
                            }
                            Some((
                                entry
                                    .metadata()
                                    .and_then(|metadata| metadata.modified())
                                    .ok(),
                                path,
                            ))
                        })
                        .collect();
                    files.sort_unstable_by(|a, b| b.cmp(a));
                    files
                        .into_iter()
                        .take_while(|_| active())
                        .find_map(|(_, path)| load(&path, best, splits, active).ok())
                });
                if let Some(positions) = loaded {
                    let _ = send.send(positions);
                }
            })
            .ok()
            .map(|_| (receive, active));
    }

    pub fn stop_loading(&mut self) {
        if self.loading.take().is_some() {
            self.loaded_best = 0;
        }
    }

    pub fn marker(&mut self, tick: u32, start: u32) -> Option<Marker> {
        if let Some((loading, _)) = &self.loading {
            match loading.try_recv() {
                Ok(positions) => {
                    self.positions = positions;
                    self.loading = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.loading = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
        if start == 0 {
            return None;
        }
        let elapsed = tick.checked_sub(start)? as usize;
        let at = *self.positions.get(elapsed)?;
        let next = self
            .positions
            .get(elapsed + 6)
            .or_else(|| self.positions.last())?;
        let direction = (*next - at).with_y(0.).try_normalize().unwrap_or(Vec3::Z);
        Some(Marker { at, direction })
    }
}

#[derive(Default)]
struct Lap {
    start: u32,
    positions: Vec<Vec3>,
}

impl Lap {
    fn observe(
        &mut self,
        tick: u32,
        trial: Trial,
        at: Vec3,
        best: u32,
        splits: Option<[u32; 7]>,
    ) -> bool {
        if trial.start == 0 {
            let finished = self.start > 0
                && tick.saturating_sub(self.start) == best
                && trial.splits.is_some_and(|times| {
                    times[6] == best && splits.is_none_or(|splits| times == splits)
                });
            if finished {
                self.positions.push(at);
                return true;
            }
            self.positions.clear();
        } else {
            if self.start != trial.start {
                self.positions.clear();
            }
            if tick.saturating_sub(trial.start) < best {
                self.positions.push(at);
            }
        }
        self.start = trial.start;
        false
    }
}

fn load(
    path: &Path,
    best: u32,
    splits: Option<[u32; 7]>,
    active: impl Fn() -> bool,
) -> Result<Vec<Vec3>> {
    let mut replay = Playback::open(path)?;
    if !replay.game.is_practice() || replay.game.is_target_practice() {
        return Err("The selected replay is not a movement lap".into());
    }
    let mut lap = Lap::default();
    loop {
        if (replay.game.tick_no.is_multiple_of(64) && !active()) || !replay.advance()? {
            break;
        }
        if let Some(id) = replay.rider
            && let Some(frame) = replay.game.snapshot(id)
            && lap.observe(frame.tick, frame.trial, frame.own.pos, best, splits)
        {
            return Ok(lap.positions);
        }
    }
    Err("The personal best lap was not found".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resets_drop_the_old_route_and_the_ending_tick_is_retained() {
        let mut lap = Lap::default();
        let start = |tick| Trial {
            start: tick,
            ..Trial::default()
        };
        lap.observe(1, start(1), Vec3::X, 2, None);
        lap.observe(2, Trial::default(), Vec3::ZERO, 2, None);
        lap.observe(3, start(3), Vec3::Z, 2, None);
        lap.observe(4, start(3), Vec3::Z * 2., 2, None);
        let finish = Trial {
            splits: Some([0, 0, 0, 0, 0, 0, 2]),
            best: 2,
            ..Trial::default()
        };
        assert!(lap.observe(5, finish, Vec3::Z * 3., 2, finish.splits));
        assert_eq!(lap.positions, [Vec3::Z, Vec3::Z * 2., Vec3::Z * 3.]);
    }

    #[test]
    fn a_slow_lap_only_keeps_samples_through_the_best_time() {
        let mut lap = Lap::default();
        let trial = Trial {
            start: 1,
            ..Trial::default()
        };
        for tick in 1..1000 {
            assert!(!lap.observe(tick, trial, Vec3::X, 5, None));
        }
        assert_eq!(lap.positions.len(), 5);
    }
}
