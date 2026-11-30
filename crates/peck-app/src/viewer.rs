//! Desktop controls around a hash-verified match recording.
use peck_session::{Playback, PlaybackMark, Result, Snapshot};
use std::path::Path;

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Transport {
    Playing,
    Paused,
    Finished,
}

pub struct Controls {
    pub state: Transport,
    pub tick: u32,
    pub can_switch: bool,
    pub half_speed: bool,
    pub chase: bool,
    pub seeking: bool,
}
pub struct Viewer {
    marks: Vec<PlaybackMark>,
    spacing: u32,
    seek_to: Option<u32>,
    held_frame: Option<Snapshot>,
    pub half_speed: bool,
    pub chase: bool,
    track: Playback,
    followed: Option<u64>,
    pub transport: Transport,
}
impl Viewer {
    pub fn open(path: &Path) -> Result<Self> {
        let mut track = Playback::open(path)?;
        let marks = vec![track.mark()?];
        Ok(Self {
            track,
            marks,
            spacing: 60,
            seek_to: None,
            held_frame: None,
            half_speed: false,
            chase: false,
            followed: None,
            transport: Transport::Playing,
        })
    }
    pub fn tick(&self) -> u32 {
        self.track.game.tick_no
    }
    pub fn advance(&mut self) -> Result<()> {
        if let Some(target) = self.seek_to {
            // Long recordings thin their checkpoints. Keep the desktop responsive during a seek.
            for _ in 0..32 {
                if self.tick() >= target {
                    self.seek_to = None;
                    self.held_frame = None;
                    break;
                }
                if !self.track.advance()? {
                    return Err("Recording ended while rewinding".into());
                }
            }
        } else if self.transport == Transport::Playing {
            if !self.track.advance()? {
                self.transport = Transport::Finished;
            } else if self.tick().is_multiple_of(self.spacing)
                && self
                    .marks
                    .last()
                    .is_none_or(|mark| self.tick() > mark.tick())
            {
                self.marks.push(self.track.mark()?);
                if self.marks.len() >= 128 {
                    self.spacing = self.spacing.saturating_mul(2);
                    self.marks
                        .retain(|mark| mark.tick().is_multiple_of(self.spacing));
                }
            }
        }
        Ok(())
    }
    pub fn rewind(&mut self) -> Result<()> {
        let target = self
            .seek_to
            .unwrap_or_else(|| self.tick())
            .saturating_sub(300);
        let held = self.frame();
        let mark = self
            .marks
            .iter()
            .rev()
            .find(|mark| mark.tick() <= target)
            .expect("initial playback mark");
        self.track.restore(mark)?;
        self.seek_to = (mark.tick() < target).then_some(target);
        self.held_frame = held.filter(|_| self.seek_to.is_some());
        if self.transport == Transport::Finished {
            self.transport = Transport::Playing;
        }
        Ok(())
    }
    pub fn audible(&self) -> bool {
        self.transport == Transport::Playing && self.seek_to.is_none()
    }
    pub fn controls(&self) -> Controls {
        Controls {
            state: self.transport,
            tick: self.seek_to.unwrap_or_else(|| self.tick()),
            can_switch: self.has_other_riders(),
            half_speed: self.half_speed,
            chase: self.chase,
            seeking: self.seek_to.is_some(),
        }
    }
    pub fn toggle(&mut self) -> Result<()> {
        self.transport = match self.transport {
            Transport::Playing => Transport::Paused,
            Transport::Paused => Transport::Playing,
            Transport::Finished => {
                self.track.restore(&self.marks[0])?;
                self.seek_to = None;
                self.held_frame = None;
                Transport::Playing
            }
        };
        Ok(())
    }
    fn current(&self) -> Option<u64> {
        let game = &self.track.game;
        self.followed
            .filter(|id| game.rider(*id).is_some())
            .or_else(|| self.track.rider.filter(|id| game.rider(*id).is_some()))
            .or_else(|| game.scores().next().map(|r| r.id))
    }
    pub fn next_rider(&mut self) {
        if let Some(current) = self.current() {
            let mut seats = self.track.game.scores().map(|row| row.id);
            self.followed = seats
                .find(|id| *id > current)
                .or_else(|| self.track.game.scores().next().map(|r| r.id));
        }
    }
    pub fn frame(&self) -> Option<Snapshot> {
        if let Some(frame) = &self.held_frame {
            return Some(frame.clone());
        }
        if self.chase {
            self.track.game.broadcast_frame(self.current()?)
        } else {
            self.track.game.snapshot(self.current()?)
        }
    }
    pub fn has_other_riders(&self) -> bool {
        self.track.game.scores().nth(1).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Action, Rules, Runner};

    #[test]
    fn rewind_restores_the_exact_paused_tick_and_full_chase_field() -> Result<()> {
        use peck_session::authority::Authority;
        let dir = std::env::temp_dir().join(format!("peck-viewer-rewind-{}", std::process::id()));
        let mut runner = Runner::new(
            &dir,
            Rules {
                bots: 5,
                ..Default::default()
            },
            86,
        )?;
        runner.events.push(Action::Join(7));
        let mut expected = [0; 32];
        for tick in 1..=637 {
            runner.step()?;
            if tick == 337 {
                expected = runner.game.state_hash()?;
            }
        }
        runner.flush()?;
        let mut viewer = Viewer::open(&runner.path)?;
        for _ in 0..637 {
            viewer.advance()?;
        }
        viewer.toggle()?;
        viewer.chase = true;
        viewer.rewind()?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), 337);
        assert_eq!(viewer.track.game.state_hash()?, expected);
        assert!(viewer.transport == Transport::Paused);
        let shot = viewer.frame().unwrap();
        assert_eq!(shot.others.len(), 6);
        assert!(shot.others.iter().any(|r| r.id == shot.id));
        viewer.rewind()?;
        viewer.rewind()?;
        assert_eq!(viewer.tick(), 0);
        drop(runner);
        drop(viewer);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn pause_switch_disconnect_finish_and_rewatch_the_same_file() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-viewer-test-{}", std::process::id()));
        let mut runner = Runner::new(&dir, Rules::default(), 42)?;
        runner.events.extend([Action::Join(14), Action::Join(27)]);
        runner.step()?;
        runner.events.push(Action::Leave(14, "Left".into()));
        runner.step()?;
        runner.flush()?;
        let mut viewer = Viewer::open(&runner.path)?;
        viewer.advance()?;
        assert_eq!(viewer.frame().unwrap().id, 14);
        viewer.toggle()?;
        viewer.next_rider();
        viewer.advance()?;
        assert_eq!((viewer.tick(), viewer.frame().unwrap().id), (1, 27));
        viewer.next_rider();
        assert_eq!(viewer.frame().unwrap().id, 14);
        viewer.toggle()?;
        viewer.advance()?;
        assert_eq!(viewer.frame().unwrap().id, 27);
        viewer.advance()?;
        assert!(viewer.transport == Transport::Finished);
        let _newer = Runner::new(&dir, Rules::default(), 66)?;
        viewer.toggle()?;
        viewer.advance()?;
        assert_eq!((viewer.tick(), viewer.frame().unwrap().id), (1, 14));
        std::fs::remove_file(&runner.path)?;
        std::fs::remove_file(&_newer.path)?;
        Ok(())
    }
}
