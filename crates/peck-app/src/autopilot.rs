//! QA only: `PECK_INPUT_SCRIPT=FILE` drives player 1 of a local match from
//! a script and saves pictures of the live game when things happen, so a
//! headless run can show a kill, a draft and a joust warning as a player
//! sees them. The game runs muted while a script drives it.
//!
//! One command a line, after the second of riding it runs at; `#` starts a
//! comment. Setup lines (`dir`, `on`) usually go at 0.
//!
//! ```text
//! 0    dir /tmp/shots              # where pictures go (default: the data folder's "shots")
//! 0    autopilot on                # ride as a Pro bot would (or: on rookie, on club)
//! 0    on kill live-kill-beat 3    # up to 3 pictures, each just after a knock-off of yours
//! 0    on draft live-slipstream    # one picture a second into riding a wake
//! 0    on joust live-joust         # one picture as a joust warning shows with the beak down
//! 30   autopilot off
//! 30   hold forward                # forward back left right fire melee jump use
//! 31.5 release forward
//! 32   turn 90                     # degrees, to the right
//! 33   shot look-right             # one picture now
//! 240  quit                        # quits once every picture is saved
//! 0    quit done                   # or: quits as soon as every `on` has its pictures
//! ```

use peck_session::{Input, Snapshot};
use std::path::PathBuf;

/// What a script may wait for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// A knock-off by this rider: the picture lands on the kill beat.
    Kill,
    /// Riding a wake (the authority's `drafting` bit) for a second.
    Draft,
    /// A joust warning with the rival's beak down.
    Joust,
}

#[derive(Debug, Clone, PartialEq)]
enum Command {
    Dir(PathBuf),
    Autopilot(Option<u8>),
    Hold(u16),
    Release(u16),
    Turn(f32),
    Shot(String),
    On(Event, String, u32),
    Quit,
    QuitDone,
}

/// Held directions. A held key is a `u16`: a direction in the low byte, an
/// input button in the high byte.
const FORWARD: u8 = 1;
const BACK: u8 = 2;
const LEFT: u8 = 4;
const RIGHT: u8 = 8;
const KEYS: [(&str, u8, bool); 9] = [
    ("forward", FORWARD, false),
    ("back", BACK, false),
    ("left", LEFT, false),
    ("right", RIGHT, false),
    ("fire", peck_session::FIRE, true),
    ("melee", peck_session::MELEE, true),
    ("jump", peck_session::JUMP, true),
    ("use", peck_session::USE, true),
    ("slide", peck_session::SLIDE, true),
];

/// Ticks after a knock-off the kill picture waits, so the punch and the
/// victim's hit-stop are on screen.
const KILL_DELAY: u32 = 5;
/// Ticks in a wake before the draft picture, for the air and ribbons to swell.
const DRAFT_TICKS: u32 = peck_session::HZ;
/// Ticks a beak-down warning holds before its picture, so it is still up
/// when the frame is drawn.
const JOUST_TICKS: u32 = 6;

struct Watch {
    event: Event,
    name: String,
    left: u32,
    taken: u32,
}

pub struct Script {
    lines: Vec<(u32, Command)>,
    next: usize,
    tick: u32,
    dir: PathBuf,
    /// The skill the autopilot rides at (0 Rookie, 1 Club, 2 Pro), if on.
    pub autopilot: Option<u8>,
    keys: u8,
    buttons: u8,
    turn: f32,
    watches: Vec<Watch>,
    shots: Vec<(u32, PathBuf)>,
    last_frag: Option<u32>,
    drafting: u32,
    jousting: u32,
    quit: bool,
    /// Quit once every watch has its pictures.
    quit_done: bool,
}

impl Script {
    /// The script named by `PECK_INPUT_SCRIPT`, if any. A script that can't
    /// be read or parsed stops the game with the reason.
    pub fn from_env(data: &std::path::Path) -> Option<Self> {
        let path = std::env::var_os("PECK_INPUT_SCRIPT")?;
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| {
            crate::diag!(
                "PECK_INPUT_SCRIPT: couldn't read {}: {e}",
                path.to_string_lossy()
            );
            std::process::exit(2)
        });
        match Self::parse(&text, data.join("shots")) {
            Ok(script) => Some(script),
            Err(e) => {
                crate::diag!("PECK_INPUT_SCRIPT: {e}");
                std::process::exit(2)
            }
        }
    }

    pub fn parse(text: &str, dir: PathBuf) -> Result<Self, String> {
        let mut lines = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let fail = |why: &str| format!("line {}: {why}: {line}", n + 1);
            let mut words = line.split_whitespace();
            let at: f32 = words
                .next()
                .and_then(|w| w.parse().ok())
                .filter(|s: &f32| *s >= 0.)
                .ok_or_else(|| fail("starts with the second it runs at"))?;
            let verb = words.next().ok_or_else(|| fail("no command"))?;
            let rest: Vec<&str> = words.collect();
            let key = |w: Option<&&str>| {
                KEYS.iter()
                    .find(|(name, ..)| Some(name) == w)
                    .map(|&(_, bit, button)| {
                        if button {
                            u16::from(bit) << 8
                        } else {
                            u16::from(bit)
                        }
                    })
                    .ok_or_else(|| fail("names no key"))
            };
            let command = match verb {
                "dir" => Command::Dir(PathBuf::from(rest.join(" "))),
                "autopilot" => Command::Autopilot(match rest.first() {
                    Some(&"on") => Some(match rest.get(1) {
                        None | Some(&"pro") => 2,
                        Some(&"club") => 1,
                        Some(&"rookie") => 0,
                        _ => return Err(fail("autopilot on rookie, club or pro")),
                    }),
                    Some(&"off") => None,
                    _ => return Err(fail("autopilot on or off")),
                }),
                "hold" => {
                    let k = key(rest.first())?;
                    Command::Hold(k)
                }
                "release" => {
                    let k = key(rest.first())?;
                    Command::Release(k)
                }
                "turn" => Command::Turn(
                    rest.first()
                        .and_then(|w| w.parse().ok())
                        .ok_or_else(|| fail("turn by degrees"))?,
                ),
                "shot" => Command::Shot(name(rest.first()).ok_or_else(|| fail("a picture name"))?),
                "on" => {
                    let event = match rest.first() {
                        Some(&"kill") => Event::Kill,
                        Some(&"draft") => Event::Draft,
                        Some(&"joust") => Event::Joust,
                        _ => return Err(fail("on kill, draft or joust")),
                    };
                    let picture = name(rest.get(1)).ok_or_else(|| fail("a picture name"))?;
                    let count = match rest.get(2) {
                        Some(w) => w.parse().map_err(|_| fail("a count"))?,
                        None => 1,
                    };
                    Command::On(event, picture, count)
                }
                "quit" => match rest.first() {
                    None => Command::Quit,
                    Some(&"done") => Command::QuitDone,
                    _ => return Err(fail("quit, or quit done")),
                },
                _ => return Err(fail("unknown command")),
            };
            lines.push(((at * peck_session::HZ as f32).round() as u32, command));
        }
        lines.sort_by_key(|(at, _)| *at);
        Ok(Self {
            lines,
            next: 0,
            tick: 0,
            dir,
            autopilot: None,
            keys: 0,
            buttons: 0,
            turn: 0.,
            watches: Vec::new(),
            shots: Vec::new(),
            last_frag: None,
            drafting: 0,
            jousting: 0,
            quit: false,
            quit_done: false,
        })
    }

    /// One riding tick: run the commands due, and turn the player's input
    /// into the script's. `bot` is what a bot would press in the saddle.
    /// The camera turns by the returned radians.
    pub fn drive(&mut self, mut i: Input, bot: Option<Input>) -> (Input, f32) {
        while let Some((_, command)) = self.lines.get(self.next).filter(|(at, _)| *at <= self.tick)
        {
            match command.clone() {
                Command::Dir(dir) => self.dir = dir,
                Command::Autopilot(on) => self.autopilot = on,
                Command::Hold(k) => {
                    self.keys |= k as u8;
                    self.buttons |= (k >> 8) as u8;
                }
                Command::Release(k) => {
                    self.keys &= !(k as u8);
                    self.buttons &= !((k >> 8) as u8);
                }
                Command::Turn(degrees) => self.turn += degrees.to_radians(),
                Command::Shot(name) => self.shoot(0, &name),
                Command::On(event, name, left) => self.watches.push(Watch {
                    event,
                    name,
                    left,
                    taken: 0,
                }),
                Command::Quit => self.quit = true,
                Command::QuitDone => self.quit_done = true,
            }
            self.next += 1;
        }
        self.tick += 1;
        let turn = std::mem::take(&mut self.turn);
        if self.autopilot.is_some()
            && let Some(bot) = bot
        {
            return (
                Input {
                    forward: bot.forward,
                    side: bot.side,
                    yaw: bot.yaw,
                    pitch: bot.pitch,
                    buttons: bot.buttons,
                    slot: bot.slot,
                    ..i
                },
                0.,
            );
        }
        let axis = |plus: u8, minus: u8| {
            (if self.keys & plus != 0 { 127 } else { 0 })
                - (if self.keys & minus != 0 { 127 } else { 0 })
        };
        if self.keys & (FORWARD | BACK) != 0 {
            i.forward = axis(FORWARD, BACK);
        }
        if self.keys & (LEFT | RIGHT) != 0 {
            i.side = axis(RIGHT, LEFT);
        }
        i.buttons |= self.buttons;
        (i, turn)
    }

    /// Watch the frame the player sees after the tick, for the events the
    /// script waits on.
    pub fn observe(&mut self, frame: &Snapshot) {
        let frag = frame.last_frag.tick;
        let killed = self.last_frag.is_some_and(|last| frag > last);
        self.last_frag = Some(frag);
        self.drafting = if crate::rider_cues::drafting(frame) {
            self.drafting + 1
        } else {
            0
        };
        let joust = crate::rider_cues::joust_threats(frame)
            .iter()
            .any(|t| t.down);
        self.jousting = if joust { self.jousting + 1 } else { 0 };
        let mut due = Vec::new();
        for w in &mut self.watches {
            let now = match w.event {
                Event::Kill => killed,
                Event::Draft => self.drafting == DRAFT_TICKS,
                Event::Joust => self.jousting == JOUST_TICKS,
            };
            if now && w.left > 0 {
                w.left -= 1;
                w.taken += 1;
                let name = if w.event == Event::Kill {
                    format!("{}-{}", w.name, w.taken)
                } else {
                    w.name.clone()
                };
                due.push((
                    if w.event == Event::Kill {
                        KILL_DELAY
                    } else {
                        0
                    },
                    name,
                ));
            }
        }
        for (delay, name) in due {
            self.shoot(delay, &name);
        }
    }

    fn shoot(&mut self, delay: u32, name: &str) {
        let path = self.dir.join(format!("{name}.png"));
        crate::diag!(
            "PECK_INPUT_SCRIPT: {:.2} s: picture {}",
            self.tick as f32 / peck_session::HZ as f32,
            path.display()
        );
        self.shots.push((self.tick + delay, path));
    }

    /// The picture due on this frame, if any.
    pub fn take_shot(&mut self) -> Option<PathBuf> {
        let at = self.shots.iter().position(|(due, _)| *due <= self.tick)?;
        Some(self.shots.remove(at).1)
    }

    /// The script asked to quit and every picture has been taken.
    pub fn done(&self) -> bool {
        let watched = self.quit_done && self.watches.iter().all(|w| w.left == 0);
        (self.quit || watched) && self.shots.is_empty()
    }
}

/// A picture name: letters, digits, `-` and `_` only.
fn name(word: Option<&&str>) -> Option<String> {
    word.filter(|w| {
        !w.is_empty()
            && w.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    })
    .map(|w| w.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Commands run on their second, held keys and buttons stay apart, a
    /// turn moves the camera once, and quit waits for the last picture.
    #[test]
    fn a_script_runs_its_commands_on_time() {
        let mut s = Script::parse(
            "# test\n0 hold forward\n0 hold jump\n0.5 release jump\n0.5 turn 90\n1 shot look\n1 quit\n",
            PathBuf::from("/shots"),
        )
        .unwrap();
        let (i, turn) = s.drive(Input::default(), None);
        assert_eq!((i.forward, i.buttons, turn), (127, peck_session::JUMP, 0.));
        for _ in 1..30 {
            s.drive(Input::default(), None);
        }
        let (i, turn) = s.drive(Input::default(), None);
        assert_eq!((i.forward, i.buttons), (127, 0));
        assert!((turn - std::f32::consts::FRAC_PI_2).abs() < 1e-5);
        assert!(s.take_shot().is_none());
        for _ in 31..61 {
            s.drive(Input::default(), None);
        }
        assert!(!s.done(), "a picture is still due");
        assert_eq!(s.take_shot(), Some(PathBuf::from("/shots/look.png")));
        assert!(s.done());
    }

    /// The autopilot takes the bot's controls and keeps the player's own
    /// sequence and livery.
    #[test]
    fn the_autopilot_rides_the_bots_input() {
        let mut s = Script::parse("0 autopilot on", PathBuf::new()).unwrap();
        let bot = Input {
            forward: 90,
            yaw: 1234,
            buttons: peck_session::FIRE,
            ..Default::default()
        };
        let mine = Input {
            seq: 7,
            livery: 3,
            ..Default::default()
        };
        let (i, _) = s.drive(mine, Some(bot));
        assert_eq!((i.seq, i.livery), (7, 3));
        assert_eq!(
            (i.forward, i.yaw, i.buttons),
            (90, 1234, peck_session::FIRE)
        );
    }

    #[test]
    fn a_bad_line_names_itself() {
        let error = Script::parse("0 dance", PathBuf::new()).err().unwrap();
        assert!(error.contains("line 1"), "{error}");
        assert!(Script::parse("x hold forward", PathBuf::new()).is_err());
        assert!(Script::parse("0 shot ../escape", PathBuf::new()).is_err());
    }
}
