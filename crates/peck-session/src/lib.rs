pub use peck_core::*;
mod record;
pub use record::*;
mod prediction;
pub use prediction::*;
mod net;
pub use net::*;
mod snapshot_wire;
pub struct Offline {
    pub runner: Runner,
    pub view: ClientView,
    /// Riders beside player 1 on this machine, seated in the same game.
    pub locals: Vec<u64>,
    /// What the game sent them since the last look: (rider, reliable, bytes).
    pub mail: Vec<(u64, bool, Vec<u8>)>,
}
impl Offline {
    pub fn new(rules: Rules) -> Result<Self> {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos() as u64;
        let mut runner = Runner::new_optional(&data_dir(), rules, seed)?;
        runner.events.push(Action::Join(1));
        let mut s = Self {
            runner,
            view: ClientView::default(),
            locals: Vec::new(),
            mail: Vec::new(),
        };
        s.advance()?;
        Ok(s)
    }
    /// Seat another rider on this machine, as `id`.
    pub fn join(&mut self, id: u64) -> Result<()> {
        if id != 1 && !self.locals.contains(&id) {
            self.locals.push(id);
            self.runner.events.push(Action::Join(id));
        }
        Ok(())
    }
    /// Unseat a rider who joined on this machine.
    pub fn leave(&mut self, id: u64) {
        if let Some(i) = self.locals.iter().position(|&l| l == id) {
            self.locals.remove(i);
            self.runner.events.push(Action::Leave(id, "left".into()));
        }
    }
    /// A local rider's input packet for the next step.
    pub fn queue(&mut self, id: u64, bytes: Vec<u8>) {
        if self.locals.contains(&id) {
            self.runner.events.push(Action::Input(id, bytes));
        }
    }
    pub fn step(&mut self, i: Input) -> Result<()> {
        self.runner
            .events
            .push(Action::Input(1, self.view.packet(i)));
        self.advance()
    }
    fn advance(&mut self) -> Result<()> {
        for command in self.runner.step()? {
            if let authority::Command::Send {
                bytes,
                delivery,
                target,
            } = command
            {
                let reliable = delivery == authority::Delivery::Reliable;
                let to: Vec<u64> = match target {
                    authority::Target::Player(p) if p.0 != 1 => vec![p.0],
                    authority::Target::Player(_) => Vec::new(),
                    authority::Target::Broadcast => self.locals.clone(),
                };
                for id in to.into_iter().filter(|id| self.locals.contains(id)) {
                    self.mail.push((id, reliable, bytes.clone()));
                }
                if matches!(target, authority::Target::Player(p) if p.0 != 1) {
                    continue;
                }
                if reliable {
                    self.view.standings(&bytes);
                } else {
                    self.view.receive(&bytes);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod couch_tests {
    use super::*;

    #[test]
    fn a_couch_rider_shares_the_course_and_gets_their_own_frames() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-couch-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        // SAFETY: set before any thread reads it, in this test only.
        unsafe { std::env::set_var("PECK_DATA_DIR", &dir) };
        let mut o = Offline::new(Rules::course(ArenaId::GorgeRun))?;
        o.join(2)?;
        let mut guest = ClientView::default();
        for _ in 0..30 {
            o.queue(2, guest.packet(Input::default()));
            o.step(Input::default())?;
            for (id, reliable, bytes) in std::mem::take(&mut o.mail) {
                assert_eq!(id, 2);
                if reliable {
                    guest.standings(&bytes);
                } else {
                    guest.receive(&bytes);
                }
            }
            guest.elapse(DT);
        }
        let frame = guest.frame().expect("the couch rider has a frame");
        assert_eq!(frame.id, 2);
        let view = o.runner.game.gallery_view_for(2).expect("a course view");
        assert!(view.shared(), "two riders share the course");
        o.leave(2);
        o.step(Input::default())?;
        assert!(!o.runner.game.gallery_view_for(1).unwrap().shared());
        Ok(())
    }
}
