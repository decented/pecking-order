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
        };
        s.advance()?;
        Ok(s)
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
                bytes, delivery, ..
            } = command
            {
                match delivery {
                    authority::Delivery::Lossy => self.view.receive(&bytes),
                    authority::Delivery::Reliable => self.view.standings(&bytes),
                }
            }
        }
        Ok(())
    }
}
