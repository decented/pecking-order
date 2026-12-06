//! The gorges' baddies as animated 3D characters: coyotes that gallop out
//! of the side canyons, feds who pop up from cover to aim and fire, and the
//! prospector who wanders onto the course waving his arms. The Gallop
//! Gallery keeps its plywood cut-outs: a fairground should look like one.
//!
//! The models are built in Blender by `tools/gorge_npcs.py`. Each is one
//! skinned mesh with named clips; the rules don't know about them, so the
//! hit boxes are the targets' own.
use super::graphics;
use character_render::{CharDraw, CharacterAsset, CharacterRenderer};
use glam::{Mat4, Vec3};
use peck_session::gallery::{SHOT_AFTER, Target, TargetKind};
use peck_session::{ArenaId, GalleryView, HZ, TargetState};

const MODELS: [(&str, &[u8]); 3] = [
    (
        "coyote",
        include_bytes!("../../../assets/runtime/coyote.glb"),
    ),
    ("fed", include_bytes!("../../../assets/runtime/fed.glb")),
    (
        "prospector",
        include_bytes!("../../../assets/runtime/prospector.glb"),
    ),
];
/// How tall each stands, in metres. The coyote is cut a size up, as the
/// cut-out was, to read against the sand at range.
const HEIGHT: [f32; 3] = [1.15, 1.9, 1.75];
/// How long a downed baddie stays down, in seconds.
const DOWN_FOR: f32 = 2.5;
/// How long a missed one takes to slip away, in seconds.
const GONE_IN: f32 = 0.6;

struct Model {
    asset: CharacterAsset,
    handle: usize,
    /// Clip indices by name, in [`Clip`] order.
    clips: [Option<usize>; CLIPS.len()],
}

#[derive(Clone, Copy)]
enum Clip {
    Run,
    Leap,
    Hit,
    Idle,
    Aim,
    Shoot,
    Pop,
    Wave,
    Walk,
}
const CLIPS: [&str; 9] = [
    "run", "leap", "hit", "idle", "aim", "shoot", "pop", "wave", "walk",
];

/// One posed character this frame.
struct Posed {
    model: usize,
    at: Mat4,
    palette: Vec<Mat4>,
}

pub struct Npcs {
    models: Vec<Model>,
    posed: Vec<Posed>,
}

impl Npcs {
    pub fn load(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        renderer: &mut CharacterRenderer,
    ) -> Result<Self, String> {
        let mut models = Vec::new();
        for (name, bytes) in MODELS {
            crate::assets::document(bytes)?;
            let (asset, _) = CharacterAsset::load_bytes(bytes, 256)
                .map_err(|e| format!("{name}: {e}"))?;
            let clips = CLIPS.map(|clip| asset.clip_index(clip));
            let handle = renderer.load(d, q, &asset);
            models.push(Model {
                asset,
                handle,
                clips,
            });
        }
        Ok(Self {
            models,
            posed: Vec::new(),
        })
    }

    /// Pose every baddie on a gorge for this frame.
    pub fn pose(&mut self, view: Option<&GalleryView>, eye: Vec3) {
        self.posed.clear();
        let Some(view) = view.filter(|v| drawn(v.map)) else {
            return;
        };
        let tick = view.tick;
        let seconds = |ticks: u32| ticks as f32 / HZ as f32;
        for (t, state) in view.layout().targets.iter().zip(&view.targets) {
            let model = match t.kind {
                TargetKind::Coyote => 0,
                TargetKind::Fed => 1,
                TargetKind::Miner => 2,
                _ => continue,
            };
            let moving = t.speed > 0.;
            // Where it stands, its clip and the time into it, and whether
            // the clip holds its last frame.
            let (place, age, clip, time, hold, sink) = match *state {
                TargetState::Waiting => continue,
                TargetState::Up { since, .. } => {
                    let age = tick.saturating_sub(since);
                    let (clip, time) = up_clip(t, age);
                    (t.place(age), age, clip, time, false, 0.)
                }
                TargetState::Hit { at, after } => {
                    let gone = seconds(tick.saturating_sub(at));
                    if gone > DOWN_FOR + 0.5 {
                        continue;
                    }
                    // Down, then sinking out of sight.
                    let sink = ((gone - DOWN_FOR) / 0.5).clamp(0., 1.);
                    (t.place(after), after, Clip::Hit, gone, true, sink)
                }
                TargetState::Missed { at } => {
                    let gone = seconds(tick.saturating_sub(at));
                    if gone > GONE_IN {
                        continue;
                    }
                    // A coyote runs on; the others duck back down.
                    let since_up = tick.saturating_sub(at);
                    let (clip, time) = match t.kind {
                        TargetKind::Coyote => (Clip::Run, gone),
                        TargetKind::Fed => (Clip::Pop, (0.5 - gone).max(0.)),
                        _ => (Clip::Walk, gone),
                    };
                    let place = if moving { t.place(since_up) } else { t.at };
                    (place, since_up, clip, time, true, gone / GONE_IN)
                }
            };
            let m = &self.models[model];
            let base = graphics(place) - Vec3::Y * sink * HEIGHT[model];
            // A coyote faces the way it runs; the others face the rider.
            let facing = if t.kind == TargetKind::Coyote && moving {
                graphics(t.place(age + 1)) - graphics(t.place(age))
            } else {
                eye - base
            }
            .with_y(0.);
            let yaw = if facing.length_squared() > 1e-6 {
                facing.x.atan2(facing.z)
            } else {
                0.
            };
            let at = Mat4::from_translation(base)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::splat(HEIGHT[model]))
                * m.asset.fit;
            let index = m.clips[clip as usize].or(m.clips[Clip::Idle as usize]);
            let duration = index
                .and_then(|i| m.asset.clips.get(i))
                .map_or(1., |c| c.duration);
            let time = if hold {
                time.min(duration * 0.999)
            } else {
                time
            };
            let mut palette = Vec::new();
            m.asset.pose(index, time, &mut palette);
            self.posed.push(Posed {
                model,
                at,
                palette,
            });
        }
    }

    /// This frame's draws, after [`Self::pose`].
    pub fn draws(&self) -> impl Iterator<Item = CharDraw<'_>> {
        self.posed.iter().map(|p| {
            CharDraw::new(self.models[p.model].handle, p.at, &p.palette)
        })
    }
}

/// The gorges draw 3D baddies; the Gallery its cut-outs.
pub fn drawn(map: ArenaId) -> bool {
    map != ArenaId::Gallery
}

/// A standing target's clip and the time into it, `age` ticks after it
/// came up.
fn up_clip(t: &Target, age: u32) -> (Clip, f32) {
    let s = age as f32 / HZ as f32;
    match t.kind {
        TargetKind::Coyote if t.speed > 0. => {
            // A pounce out of cover, then the gallop, quicker the faster
            // it goes.
            if s < 0.6 {
                (Clip::Leap, s)
            } else {
                (Clip::Run, (s - 0.6) * (t.speed / 9.).clamp(0.7, 1.6))
            }
        }
        TargetKind::Coyote => (Clip::Idle, s),
        TargetKind::Fed => {
            let fire = SHOT_AFTER as f32 / HZ as f32;
            if s < 0.5 {
                (Clip::Pop, s)
            } else if t.shoots && s >= fire {
                // He fires once, then holds his aim.
                let since = s - fire;
                if since < 0.4 {
                    (Clip::Shoot, since)
                } else {
                    (Clip::Aim, since)
                }
            } else {
                (Clip::Aim, s - 0.5)
            }
        }
        _ if t.speed > 0. => (Clip::Walk, s),
        _ => (Clip::Wave, s),
    }
}
