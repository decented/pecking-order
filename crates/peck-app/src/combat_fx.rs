//! Depth-tested emissive combat effects. Colours are HDR: values above 1.0 bloom.
//! Width includes a pixel footprint for distant shots.
use super::{Vertex, graphics};
use glam::Vec3;
use peck_session::{ArenaId, Balance, ObjectKind, ObjectView, Snapshot, SpeedBand, Weapon};

#[path = "zap_cannon.rs"]
pub(crate) mod zap_cannon;

#[path = "golden_goose.rs"]
pub(crate) mod golden_goose;

/// Ticks a laser beam stays live, then the ticks of its cooling afterglow.
const LASER_LIVE: u32 = 7;
const LASER_AFTERGLOW: u32 = 5;

/// The renderer for every ribbon, flash, decal and soft shadow in the effects range.
pub(super) fn pipeline(
    d: &wgpu::Device,
    course: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    attributes: &[wgpu::VertexAttribute],
) -> wgpu::RenderPipeline {
    let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("emissive combat effects"),
        source: wgpu::ShaderSource::Wgsl(include_str!("vfx.wgsl").into()),
    });
    d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("emissive combat effects"),
        layout: None,
        vertex: wgpu::VertexState {
            module: course,
            entry_point: Some("vs"),
            compilation_options: Default::default(),
            buffers: &[wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes,
            }],
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("energy"),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: super::DEPTH,
            depth_write_enabled: Some(false),
            depth_compare: Some(super::DEPTH_TEST),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        primitive: Default::default(),
        multisample: Default::default(),
        multiview_mask: None,
        cache: None,
    })
}

/// Laser Eyes' colour for the shooter's speed band: red to a trot, hotter at
/// a gallop, white-hot at the redline.
fn beam_colour(band: SpeedBand) -> [f32; 3] {
    match band {
        SpeedBand::Walk | SpeedBand::Trot => [1., 0.10, 0.03],
        SpeedBand::Gallop => [1., 0.30, 0.06],
        SpeedBand::Redline => [1., 0.78, 0.62],
    }
}

/// A bird's eyes in its speed band (v47), so rivals can read its speed:
/// amber at a trot, bright gold at a gallop, flickering white at the
/// redline, and dark at a walk. Not a combat flash: it stays with Reduced
/// combat flashes on. Far away each glow keeps a least angular size, larger
/// for faster bands, so the bands still read apart across the arena.
pub(super) fn band_eyes(
    flashes: &mut Vec<Flash>,
    eyes: [Vec3; 2],
    band: SpeedBand,
    clock: f32,
    camera: Vec3,
) {
    let (color, glow, radius, angle): ([f32; 3], f32, f32, f32) = match band {
        SpeedBand::Walk => return,
        SpeedBand::Trot => ([1., 0.50, 0.08], 2.2, 0.10, 0.006),
        SpeedBand::Gallop => ([1., 0.82, 0.32], 3.4, 0.17, 0.009),
        SpeedBand::Redline => (
            [1., 1., 1.],
            4.6 * (1. + 0.15 * (clock * 31.).sin()),
            0.26,
            0.013,
        ),
    };
    let distance = eyes[0].distance(camera);
    // Within a few metres the long-range marker covered the bird's face.
    // Keep the angular floor and the original cue at 15 m and beyond.
    let far = ((distance - 6.) / 9.).clamp(0., 1.);
    let radius = (radius * (0.31 + far * 0.69)).max(angle * distance);
    let glow = glow * (0.54 + far * 0.46);
    for centre in eyes {
        flashes.push(Flash {
            color,
            glow,
            centre,
            radius,
            strength: 1.,
            flare: false,
        });
    }
}

/// The simulation's laser power for a ground speed in m/s: 0 at a trot, 1 at full gallop.
pub(super) fn laser_power(speed: f32) -> f32 {
    ((speed - 8.) / 12.).clamp(0., 1.)
}

#[derive(Clone, Copy)]
pub(super) struct Shot {
    weapon: Weapon,
    age: u32,
    end: Vec3,
    power: f32,
    /// Laser power of the shooter when the shot was drawn.
    heat: f32,
    /// The shooter's speed band: the beam runs hotter and whiter with it.
    band: SpeedBand,
    fired: u32,
    /// Seen from the firer's own saddle: the glow is toned down a little.
    firer: bool,
    /// One steady beam (v69): no fading between bites, its strength in `heat`.
    steady: bool,
}

/// How much of the beam's glow the firer sees of their own Laser Eyes
/// (round 20). The beam runs from under the view to the aim point, so at
/// full glow its bloom washes over the sight; rivals see it at full glow.
const FIRER_GLOW: f32 = 0.6;

#[cfg(test)]
thread_local! {
    /// Draws the firer's own beam at a rival's full glow, to compare.
    pub(crate) static TEST_FULL_OWN_GLOW: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Shot {
    pub fn recent(weapon: Weapon, end: Vec3, fired: u32, now: u32, speed: f32) -> Option<Self> {
        let age = now.checked_sub(fired)?;
        let window = if weapon == Weapon::Laser {
            LASER_LIVE + LASER_AFTERGLOW
        } else {
            LASER_LIVE
        };
        (fired != 0 && age < window).then(|| Self {
            weapon,
            age,
            end: graphics(end),
            power: (1. - age.min(LASER_LIVE) as f32 / LASER_LIVE as f32).sqrt(),
            heat: laser_power(speed),
            band: SpeedBand::of(speed),
            fired,
            firer: false,
            steady: false,
        })
    }
    /// The v69 beam at `speed`: a thin red line at a trot that widens, brightens
    /// and whitens smoothly to the full burn, without pulsing.
    pub fn steady(self, on: bool, speed: f32) -> Self {
        if !on || self.weapon != Weapon::Laser {
            return self;
        }
        Self {
            heat: peck_session::beam_strength(speed),
            power: 1.,
            steady: true,
            ..self
        }
    }
    /// Keeps the beam on the sight between bites, at the last one's reach.
    pub fn held_on(self, eye: Vec3, aim: Vec3) -> Self {
        if !self.steady || self.age >= LASER_LIVE {
            return self;
        }
        Self {
            end: eye + aim * self.end.distance(eye),
            ..self
        }
    }
    /// The shot as its firer sees it, from their own saddle.
    pub fn seen_by_firer(self) -> Self {
        Self {
            firer: true,
            ..self
        }
    }
    /// The glow factor for this view of the shot.
    fn view_glow(self) -> f32 {
        #[cfg(test)]
        if TEST_FULL_OWN_GLOW.with(std::cell::Cell::get) {
            return 1.;
        }
        if self.firer { FIRER_GLOW } else { 1. }
    }
    /// Twin eye lasers with a white-hot core, a halo that widens and brightens with
    /// laser power, flares at the eyes and the far end, then a brief cooling afterglow.
    pub fn eyes(self, rays: &mut Vec<Ray>, flashes: &mut Vec<Flash>, eyes: [Vec3; 2]) {
        if self.weapon != Weapon::Laser {
            return;
        }
        if self.steady {
            self.steady_eyes(rays, flashes, eyes);
            return;
        }
        let heat = self.heat;
        let phase = self.age as f32 * 1.9 + (self.fired % 17) as f32;
        // The firer's own beam: its halo and flares a little softer, so the
        // bloom doesn't wash over the sight. Still above 1.0: still blooms.
        let soft = self.view_glow();
        if self.age < LASER_LIVE {
            let flicker =
                1. + 0.10 * (1. + heat) * (self.age as f32 * 2.7 + self.fired as f32).sin();
            for eye in eyes {
                rays.push(
                    Ray::new(
                        eye,
                        self.end,
                        beam_colour(self.band),
                        0.040 + 0.035 * heat,
                        self.power,
                    )
                    .glow((2.4 + 2.2 * heat) * flicker * soft)
                    .beam(3., 4.5 + 2. * heat, phase),
                );
            }
            if self.age < 3 {
                let strength = 1. - self.age as f32 / 3.;
                for eye in eyes {
                    flashes.push(Flash::flare(
                        eye,
                        [1., 0.34, 0.16],
                        (2.6 + 1.6 * heat) * soft,
                        0.045 + 0.030 * heat,
                        strength,
                    ));
                }
            }
            if self.age < 5 {
                let t = self.age as f32 / 5.;
                flashes.push(Flash::flare(
                    self.end,
                    [1., 0.42, 0.18],
                    (3. + 2.5 * heat) * soft,
                    (0.20 + 0.16 * heat + 0.10 * t) * soft.sqrt(),
                    (1. - t).powf(1.5),
                ));
                let toward = (eyes[0] - self.end).normalize_or_zero();
                splash(
                    rays,
                    self.end,
                    toward,
                    self.age,
                    5 + (3. * heat) as u32,
                    self.fired,
                    [1., 0.62, 0.26],
                );
            }
        } else {
            // Afterglow: the channel cools from red to ember and thins while its haze wavers.
            let t = (self.age - LASER_LIVE) as f32 / LASER_AFTERGLOW as f32;
            let fade = (1. - t).powi(2);
            for eye in eyes {
                rays.push(
                    Ray::new(
                        eye,
                        self.end,
                        [1., 0.07 + 0.05 * fade, 0.02],
                        (0.040 + 0.035 * heat) * (1. - 0.45 * t),
                        0.75 * fade,
                    )
                    .glow((1.2 + 0.8 * heat) * soft)
                    .beam(4., 3.5 + heat, phase),
                );
            }
        }
    }
    fn steady_eyes(self, rays: &mut Vec<Ray>, flashes: &mut Vec<Flash>, eyes: [Vec3; 2]) {
        let heat = self.heat;
        let soft = self.view_glow();
        // Cools over the afterglow once the trigger is let go.
        let left = if self.age < LASER_LIVE {
            1.
        } else {
            (1. - (self.age - LASER_LIVE) as f32 / LASER_AFTERGLOW as f32).powi(2)
        };
        let [from, to] = [[1., 0.03, 0.02], beam_colour(SpeedBand::Redline)];
        let colour: [f32; 3] = std::array::from_fn(|k| from[k] + (to[k] - from[k]) * heat * heat);
        let width = 0.003 + 0.072 * heat;
        let glow = 1. + 3.6 * heat;
        // The shader reads this as how white the core burns.
        let mode = 2.61 + 0.39 * heat;
        for eye in eyes {
            rays.push(
                Ray::new(eye, self.end, colour, width, (0.7 + 0.3 * heat) * left)
                    .glow(glow * soft)
                    .beam(mode, 1.3 + 5.2 * heat, 0.),
            );
            if heat > 0.15 {
                flashes.push(Flash::flare(
                    eye,
                    [1., 0.34, 0.16],
                    4.2 * heat * soft,
                    0.075 * heat,
                    0.6 * left,
                ));
            }
        }
        flashes.push(Flash::flare(
            self.end,
            [1., 0.12 + 0.30 * heat, 0.05 + 0.13 * heat],
            (1. + 4.5 * heat) * soft,
            (0.02 + 0.34 * heat) * soft.sqrt(),
            left,
        ));
        if heat > 0.3 && self.age < 5 {
            let toward = (eyes[0] - self.end).normalize_or_zero();
            splash(
                rays,
                self.end,
                toward,
                self.age,
                (8. * heat) as u32,
                self.fired,
                [1., 0.62, 0.26],
            );
        }
    }
    pub fn muzzle(self, rays: &mut Vec<Ray>, start: Vec3, forward: Vec3) {
        if self.age >= LASER_LIVE {
            return;
        }
        let (end, color, width, glow) = match self.weapon {
            Weapon::Seed => (start + forward * 0.27, [1., 0.58, 0.08], 0.065, 2.4),
            Weapon::Egg => (start + forward * 0.15, [1., 0.46, 0.06], 0.08, 2.4),
            Weapon::Zap => {
                let axis = self.end - start;
                let reach = axis.length();
                if reach < 0.015 {
                    return;
                }
                let side = axis.normalize().any_orthonormal_vector();
                let up = axis.normalize().cross(side);
                let count = ((reach / 2.6).ceil() as u32).clamp(3, 26);
                let mut last = start;
                for k in 1..=count {
                    let t = k as f32 / count as f32;
                    let phase = k as f32 * 11.31 + (self.age / 2) as f32 * 7.7;
                    let bend = (std::f32::consts::PI * t).sin() * reach.min(14.) * 0.035;
                    // It leaps up and comes down on its mark.
                    let leap = Vec3::Y * (std::f32::consts::PI * t).sin() * reach.min(24.) * 0.16;
                    let next = start
                        + axis * t
                        + leap
                        + (side * phase.sin() + up * (phase * 1.73).cos()) * bend;
                    rays.push(
                        Ray::new(last, next, [0.44, 0.20, 1.], 0.052, self.power)
                            .glow(3.4 + 1.6 * self.heat),
                    );
                    if k % 3 == 1 && k < count && self.age < 4 {
                        let spark = next + (next - last) * 0.40 + up * bend * 1.2;
                        rays.push(
                            Ray::new(next, spark, [0.30, 0.62, 1.], 0.016, 0.68 * self.power)
                                .glow(2.6),
                        );
                    }
                    last = next;
                }
                return;
            }
            Weapon::Sling => (self.end, [0.90, 0.66, 0.25], 0.009, 1.),
            _ => return,
        };
        rays.push(Ray::new(start, end, color, width, self.power).glow(glow));
    }
}

/// A short spray of hot sparks thrown back off a struck surface. Bounded per hit.
fn splash(
    rays: &mut Vec<Ray>,
    at: Vec3,
    toward: Vec3,
    age: u32,
    count: u32,
    seed: u32,
    color: [f32; 3],
) {
    let t = age as f32 / 60.;
    let side = toward.any_orthonormal_vector();
    let up = toward.cross(side);
    for k in 0..count.min(10) {
        let a = k as f32 * 2.399963 + (seed % 31) as f32 * 0.61;
        let spread = 0.55 + 0.35 * (a * 1.7).sin().abs();
        let dir = (toward + (side * a.cos() + up * a.sin()) * spread).normalize_or_zero();
        let speed = 4.5 + 2.5 * (a * 2.3).cos().abs();
        let head = at + dir * speed * t - Vec3::Y * (4.9 * t * t);
        let tail = head - dir * (0.10 + 0.6 * t);
        rays.push(
            Ray::new(tail, head, color, 0.010, 1. - age as f32 / 10.)
                .glow(2.8 * (1. - age as f32 / 10.)),
        );
    }
}

/// Bright sparks off a struck rider; `outward` points away from the body.
pub(super) fn hit_sparks(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    at: Vec3,
    outward: Vec3,
    age: u32,
    detail: u8,
    seed: u64,
) {
    if age >= 10 {
        return;
    }
    // Throw the spray up and out so it clears the silhouette from most viewpoints.
    splash(
        rays,
        at + outward * 0.08,
        (outward + Vec3::Y * 0.9).normalize_or_zero(),
        age,
        6 + u32::from(detail.min(2)) * 2,
        seed as u32,
        [1., 0.76, 0.38],
    );
    if age < 4 {
        flashes.push(Flash::flare(
            at + outward * 0.14,
            [1., 0.66, 0.32],
            2.4,
            0.16 + 0.03 * age as f32,
            1. - age as f32 / 4.,
        ));
    }
}

/// The finishing hit throws a wider, longer spray than any other: it is the reward beat.
/// The caller drops it entirely under Reduced combat flashes.
pub(super) fn kill_sparks(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    at: Vec3,
    outward: Vec3,
    age: u32,
    detail: u8,
    seed: u64,
) {
    if age >= 16 {
        return;
    }
    let t = age as f32 / 60.;
    let fade = 1. - age as f32 / 16.;
    let side = outward.any_orthonormal_vector();
    let up = outward.cross(side);
    for k in 0..8 + u32::from(detail.min(2)) * 2 {
        let a = k as f32 * 2.399963 + (seed % 37) as f32 * 0.43;
        let spread = 0.8 + 0.5 * (a * 1.3).sin().abs();
        let dir = (outward + Vec3::Y * 0.5 + (side * a.cos() + up * a.sin()) * spread)
            .normalize_or_zero();
        let speed = 6. + 4. * (a * 2.1).cos().abs();
        let head = at + dir * speed * t - Vec3::Y * (4.9 * t * t);
        let tail = head - dir * (0.14 + 0.9 * t);
        rays.push(Ray::new(tail, head, [1., 0.72, 0.34], 0.012, fade).glow(3.2 * fade));
    }
    if age < 5 {
        flashes.push(Flash::flare(
            at + outward * 0.1,
            [1., 0.7, 0.35],
            2.8,
            0.30 + 0.05 * age as f32,
            1. - age as f32 / 5.,
        ));
    }
}

pub(super) struct Ray {
    start: Vec3,
    end: Vec3,
    color: [f32; 3],
    glow: f32,
    width: f32,
    power: f32,
    mode: f32,
    /// Minimum half width in pixels, so distant shots stay readable.
    pixels: f32,
    phase: f32,
}
impl Ray {
    fn new(start: Vec3, end: Vec3, color: [f32; 3], width: f32, power: f32) -> Self {
        Self {
            start,
            end,
            color,
            glow: 1.,
            width,
            power,
            mode: 0.,
            pixels: 3.,
            phase: 0.,
        }
    }
    fn glow(self, glow: f32) -> Self {
        Self { glow, ..self }
    }
    fn beam(self, mode: f32, pixels: f32, phase: f32) -> Self {
        Self {
            mode,
            pixels,
            phase,
            ..self
        }
    }
    /// The introductory close-up is framed much tighter than a playable
    /// camera. Preserve the shot path while keeping the two eyes distinct.
    pub fn frame_opening(&mut self) {
        if self.mode > 2.5 {
            self.width *= 0.52;
            self.pixels *= 0.72;
        }
    }

    /// `cap` limits the HDR intensity; 1.0 keeps the effect out of the bloom chain.
    pub fn ribbon(&self, vertices: &mut Vec<Vertex>, eye: Vec3, units_per_pixel: f32, cap: f32) {
        let axis = self.end - self.start;
        if axis.length_squared() < 0.00001 || self.power <= 0. {
            return;
        }
        let side = axis
            .cross(eye - self.start)
            .try_normalize()
            .unwrap_or_else(|| axis.normalize().any_orthonormal_vector());
        let glow = self.glow.min(cap);
        let rgb = self.color.map(|c| c * glow);
        let length = axis.length();
        let point = |pos: Vec3, u: f32, along: f32| Vertex {
            crease: [255, 255, 255, 0],
            p: (pos
                + side
                    * u
                    * (self.width + pos.distance(eye) * units_per_pixel * self.pixels)
                    * self.power.max(0.35))
            .to_array(),
            n: [self.power, self.mode, self.phase + along],
            rgb,
            kind: u,
        };
        let a = point(self.start, -1., 0.);
        let b = point(self.start, 1., 0.);
        let c = point(self.end, 1., length);
        let d = point(self.end, -1., length);
        vertices.extend([a, b, c, a, c, d]);
    }
}

/// Bridge the two physical fork tips; the charge swells and flickers before discharge.
/// From v71 the charge byte is the cannon's heat and wear instead
/// ([`peck_session::ZapGauge`]): its knocks, its glow and, while it warms,
/// the forks crackling.
#[allow(clippy::too_many_arguments)]
pub(super) fn zap_charge(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    paint: &mut Vec<Vertex>,
    gun: glam::Mat4,
    charge: u8,
    tick: u32,
    speed: f32,
    rules: Balance,
) {
    let gauge = rules
        .zap_heats()
        .then(|| peck_session::ZapGauge::unpack(charge));
    if let Some(gauge) = gauge {
        zap_cannon::wear(paint, flashes, gun, gauge.wear, tick);
        zap_cannon::heat(rays, flashes, paint, gun, gauge, tick);
    }
    if charge == 0 || gauge.is_some_and(|g| g.heat == 0) {
        return;
    }
    // Full at the charge length of the rules being played or replayed.
    let max = f32::from(
        rules
            .charge_ticks(peck_session::laser_power_at(speed))
            .max(1),
    );
    // An arcing Zap (v68) has no charge to show, only that it has a mark.
    let t = if let Some(gauge) = gauge {
        0.3 + 0.5 * gauge.heat()
    } else if rules.zap_arcs() {
        0.6
    } else {
        (f32::from(charge) / max).min(1.)
    };
    let offset = |x: f32, y: f32, z: f32| gun.transform_point3(Vec3::new(x, y, z));
    let left = offset(-0.13, 0.44, 0.91);
    let right = offset(0.13, 0.44, 0.91);
    let pulse = (tick as f32 * 1.75).sin();
    let crown = offset(0., 0.46 + 0.06 * t + 0.022 * pulse, 0.91 + 0.08 * t);
    flashes.push(Flash {
        centre: crown,
        radius: 0.035 + t * 0.065,
        strength: 0.65 + t * 0.3,
        color: [0.35, 0.31, 1.],
        glow: 1.4 + 2.2 * t * t,
        flare: false,
    });
    for lamp in 0..(t * 3.).ceil() as u8 {
        flashes.push(Flash {
            centre: offset(0.094, 0.245 + f32::from(lamp) * 0.039, -0.219),
            radius: 0.024 * gun.x_axis.truncate().length(),
            strength: 0.95,
            color: [0.20, 0.76, 1.],
            glow: 1.6,
            flare: false,
        });
    }
    let rib = offset(-0.065, 0.428, 0.90 + 0.03 * pulse);
    let next = offset(0.067, 0.45 + 0.022 * pulse, 0.91);
    for (a, b) in [(left, rib), (rib, crown), (crown, next), (next, right)] {
        rays.push(
            Ray::new(a, b, [0.27, 0.21, 1.], 0.006 + 0.013 * t, 0.70 + 0.30 * t)
                .glow(1.5 + 1.8 * t),
        );
    }
}

pub(super) struct Flash {
    color: [f32; 3],
    glow: f32,
    pub centre: Vec3,
    pub radius: f32,
    pub strength: f32,
    /// A muzzle or impact flare, dropped entirely with Reduced combat flashes.
    pub flare: bool,
}
impl Flash {
    pub(super) fn flare(
        centre: Vec3,
        color: [f32; 3],
        glow: f32,
        radius: f32,
        strength: f32,
    ) -> Self {
        Self {
            color,
            glow,
            centre,
            radius,
            strength,
            flare: true,
        }
    }
    pub fn draw(&self, out: &mut Vec<Vertex>, eye: Vec3, cap: f32) {
        let dir = (eye - self.centre).normalize_or_zero();
        let right = Vec3::Y.cross(dir).try_normalize().unwrap_or(Vec3::X);
        let up = dir.cross(right);
        let glow = self.glow.min(cap);
        let v = |x: f32, y: f32| Vertex {
            crease: [255, 255, 255, 0],
            p: (self.centre + (right * x + up * y) * self.radius).to_array(),
            n: [self.strength, 1., y],
            rgb: self.color.map(|c| c * glow),
            kind: x,
        };
        let [a, b, c, d] = [v(-1., -1.), v(1., -1.), v(1., 1.), v(-1., 1.)];
        out.extend([a, b, c, a, c, d]);
    }
}

pub(super) fn projectile(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    object: &peck_session::ObjectView,
    eye: Vec3,
) {
    let pos = graphics(peck_session::unpack(object.xyz));
    let velocity = graphics(Vec3::from_array(object.velocity.map(f32::from)));
    let Some(direction) = velocity.try_normalize() else {
        return;
    };
    let right = direction
        .cross(eye - pos)
        .try_normalize()
        .unwrap_or_else(|| direction.any_orthonormal_vector());
    if object.kind == peck_session::ObjectKind::Seed {
        let tail = pos - velocity * 0.013;
        let width = (eye.distance(pos) * 0.0014).clamp(0.018, 0.05);
        super::quad(
            out,
            [
                tail,
                pos - right * width,
                pos + direction * width,
                pos + right * width,
            ],
            [0.95, 0.58, 0.19],
            4.,
        );
        super::tri(
            out,
            pos - right * width,
            pos + direction * width,
            pos + right * width,
            [1., 0.86, 0.55],
            4.,
        );
    } else {
        let age = 180_u8.saturating_sub(object.life_left) as f32;
        let extent = (age / 60.).min(0.089);
        for k in 0..4 {
            let trail = |j: u32| {
                let t = extent * j as f32 / 4.;
                pos - velocity * t - Vec3::Y * (6.5 * t * t)
            };
            let power = 0.55 - 0.10 * k as f32;
            rays.push(Ray::new(trail(k), trail(k + 1), [1., 0.58, 0.20], 0.028, power).glow(1.6));
        }
    }
}

/// A full Breakaway egg's glow, pulsing gold.
pub(super) fn egg_glow(flashes: &mut Vec<Flash>, centre: Vec3, tick: u32) {
    let pulse = 0.5 + 0.5 * (tick as f32 * 0.35).sin();
    flashes.push(Flash {
        centre,
        color: [1., 0.78, 0.22],
        radius: 0.10 + 0.05 * pulse,
        strength: 0.55 + 0.35 * pulse,
        glow: 2.5 + 1.5 * pulse,
        flare: false,
    });
}

/// Blue sparks spitting off a rider the Zap has hold of, or has just felled.
pub(super) fn zap_sparks(flashes: &mut Vec<Flash>, at: Vec3, tick: u32) {
    for i in 0..9_u32 {
        let t = (tick * 5 + i * 11) % 24;
        let turn = i as f32 * 2.4 + (tick / 2) as f32 * 1.9;
        let out = 0.25 + 0.75 * t as f32 / 24.;
        let lift = ((i * 7 + tick / 3) % 9) as f32 / 9. - 0.4;
        flashes.push(Flash {
            centre: at + Vec3::new(turn.sin() * out, lift, turn.cos() * out),
            color: [0.45, 0.7, 1.],
            radius: 0.22 * (1. - t as f32 / 24.) + 0.05,
            strength: 1.,
            glow: 3.5,
            flare: false,
        });
    }
}

/// Flames licking round the feet of a bird charging a joust (v68).
pub(super) fn charge_fire(flashes: &mut Vec<Flash>, feet: Vec3, tick: u32) {
    for i in 0..14_u32 {
        let t = (tick * 2 + i * 13) % 40;
        let turn = i as f32 * 1.9 + tick as f32 * 0.09;
        let rise = t as f32 / 40.;
        let out = 0.3 + 0.25 * (i % 3) as f32;
        flashes.push(Flash {
            centre: feet + Vec3::new(turn.sin() * out, 0.1 + rise * 1.3, turn.cos() * out),
            color: [1., 0.62 - 0.45 * rise, 0.05],
            radius: 0.34 * (1. - rise) + 0.08,
            strength: 1. - 0.7 * rise,
            glow: 3.,
            flare: false,
        });
    }
}

/// An egg's burst; `size` scales a charged Breakaway egg's ring and shell.
#[allow(clippy::too_many_arguments)]
pub(super) fn egg_burst(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    pos: Vec3,
    age: f32,
    seed: u32,
    detail: u8,
    size: f32,
) {
    use std::f32::consts::TAU;
    let t = age.clamp(0., 1.);
    let fade = 1. - t;
    let radius = 2. * size * (1. - (1. - t * 2.8).max(0.).powi(2));
    if t < 0.56 {
        let k = 1. - t / 0.56;
        flashes.push(Flash {
            centre: pos + Vec3::Y * 0.11,
            color: if size > 1.5 {
                [1., 0.72, 0.18]
            } else {
                [1., 0.39, 0.026]
            },
            radius: (0.16 + 0.83 * (t * 7.).min(1.)) * size,
            strength: k * k,
            glow: 1.5 + 3.5 * k,
            flare: false,
        });
        for j in 0..24 {
            let edge = |j: usize| {
                let a = j as f32 * TAU / 24.;
                pos + Vec3::new(a.cos() * radius, 0.055 + t * 0.18, a.sin() * radius)
            };
            rays.push(
                Ray::new(
                    edge(j),
                    edge(j + 1),
                    [1., 0.55, 0.16],
                    0.068 * (1. - t),
                    1. - t / 0.56,
                )
                .glow(1.4 + 1.6 * k),
            );
        }
    }
    for j in 0..(8 + usize::from(detail.min(2)) * 4) {
        let k = j as f32;
        let a = k * 2.399963 + ((seed % 29) as f32) * 0.73;
        let dir = Vec3::new(a.cos(), 0., a.sin());
        let lateral = Vec3::new(-dir.z, 0., dir.x);
        let c = pos
            + dir * t * (1.55 + 0.7 * (a * 3.).sin()) * size
            + Vec3::Y * (0.075 + (3.6 + 1.25 * (a * 2.).cos()) * t - 3.6 * t * t).max(0.);
        let r = 0.13 * fade.sqrt();
        let spin = a + t * (7. + k * 0.25);
        let wing = (lateral * spin.cos() + Vec3::Y * spin.sin()) * r;
        let ridge = dir * r * 0.55;
        super::tri(
            out,
            c - wing,
            c + wing,
            c + ridge + Vec3::Y * r,
            [0.97, 0.87, 0.63],
            4.,
        );
        super::tri(
            out,
            c + wing,
            c - wing,
            c - ridge - Vec3::Y * r * 0.65,
            [0.83, 0.61, 0.37],
            4.,
        );
    }
}

/// Client-side burn marks for the authoritative scorch points.
///
/// Snapshots carry neither age nor direction and drop distant scorches when their 18
/// object slots fill, so marks are cached by object id with their surface, the beam's
/// approach and the tick they were first seen. Up to `MARKS` stay after leaving the
/// snapshot; the oldest go first.
#[derive(Default)]
pub(super) struct Effects {
    marks: Vec<Mark>,
    map: Option<ArenaId>,
    tick: u32,
    /// Whether the last prepared frame holds light above display white.
    pub emissive: bool,
}

struct Mark {
    id: u32,
    centre: Vec3,
    normal: Vec3,
    along: Vec3,
    length: f32,
    width: f32,
    born: u32,
    /// The tick the burn is gone (v69), `None` for one that stays all match.
    ends: Option<u32>,
}

const MARKS: usize = 64;
const DECAL_RANGE: f32 = 60.;
const COOL_TICKS: u32 = 300;

impl Effects {
    /// Draw every cached burn within range. Returns whether any ember still glows.
    pub fn scorches(
        &mut self,
        map: ArenaId,
        s: &Snapshot,
        eye: Vec3,
        out: &mut Vec<Vertex>,
        cap: f32,
    ) -> bool {
        // A new arena or an earlier tick is a new match: start clean, and treat marks
        // already on the walls as cold.
        let rejoined = self.map != Some(map) || s.tick < self.tick;
        if rejoined {
            self.marks.clear();
            self.map = Some(map);
        }
        self.tick = s.tick;
        // A burn that has run its time (v69) is gone.
        self.marks
            .retain(|mark| mark.ends.is_none_or(|end| s.tick < end));
        for o in s
            .arena
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Scorch)
        {
            if self.marks.iter().any(|m| m.id == o.id) {
                continue;
            }
            let pos = graphics(peck_session::unpack(o.xyz));
            if self.marks.len() >= MARKS {
                self.marks.remove(0);
            }
            let mut mark = Mark::new(map, s, o.id, pos, eye, !rejoined);
            mark.ends = burn_end(s, o);
            if mark.ends.is_none_or(|end| s.tick < end) {
                self.marks.push(mark);
            }
        }
        let mut glowing = false;
        for mark in &self.marks {
            let range = mark.centre.distance(eye);
            if range > DECAL_RANGE || mark.length == 0. {
                continue;
            }
            // The last second of a burn's time it fades away.
            let ending = mark
                .ends
                .map_or(1., |end| (end.saturating_sub(s.tick) as f32 / 60.).min(1.));
            let fade = (1. - ((range - 46.) / (DECAL_RANGE - 46.)).clamp(0., 1.))
                * near_fade(range)
                * ending;
            let age = s.tick.saturating_sub(mark.born) as f32 / 60.;
            let ember = (-age / 1.15).exp() * (1. - ((age - 3.) / 2.).clamp(0., 1.));
            glowing |= ember * fade > 0.03;
            let cool = 1. - ember;
            let glow = (3.4 * ember).min(cap);
            let color = [1., 0.55 - 0.37 * cool, 0.20 - 0.16 * cool].map(|c| c * glow);
            let side = mark.normal.cross(mark.along);
            let lift = mark.normal * (0.006 + range * 0.00012);
            let corner = |u: f32, v: f32| Vertex {
                crease: [255, 255, 255, 0],
                p: (mark.centre
                    + lift
                    + side * (u * mark.width * 0.5)
                    + mark.along * (v * mark.length * 0.5))
                    .to_array(),
                n: [fade, 2., v],
                rgb: color,
                kind: u,
            };
            let [a, b, c, d] = [
                corner(-1., -1.),
                corner(1., -1.),
                corner(1., 1.),
                corner(-1., 1.),
            ];
            out.extend([a, b, c, a, c, d]);
        }
        glowing
    }
}

impl Mark {
    /// `watching` is false on the first frame of a match, when every burn is old.
    fn new(map: ArenaId, s: &Snapshot, id: u32, pos: Vec3, eye: Vec3, watching: bool) -> Self {
        // The shooter whose beam ended here, if the shot is still in the snapshot. Only a
        // burn matched to a shot this moment starts hot: an old scorch that first enters
        // the 18-object view as the rider approaches is already cold.
        let near = |end: Vec3| end.distance_squared(pos) < 0.5 * 0.5;
        let recent = |tick: u32| tick > 0 && s.tick.saturating_sub(tick) < 8;
        let shooter = if recent(s.own.shot) && near(graphics(s.own.beam)) {
            Some(graphics(s.own.eye()))
        } else {
            s.others
                .iter()
                .find(|r| recent(r.last_shot) && near(graphics(peck_session::unpack(r.end))))
                .map(|r| graphics(r.position()) + Vec3::Y * 1.6)
        };
        let born = if watching && shooter.is_some() {
            s.tick
        } else {
            s.tick.saturating_sub(COOL_TICKS)
        };
        let approach = (pos - shooter.unwrap_or(eye)).normalize_or_zero();
        // Lay the burn against the actual collision plane. Try the beam's own direction
        // first, then the six axes. Trace deltas are in simulation axes.
        let hit = std::iter::once(graphics(approach * 0.3))
            .chain(
                [
                    Vec3::X,
                    Vec3::NEG_X,
                    Vec3::Y,
                    Vec3::NEG_Y,
                    Vec3::Z,
                    Vec3::NEG_Z,
                ]
                .map(|ray| ray * 0.14),
            )
            .filter(|delta| delta.length_squared() > 0.)
            .filter_map(|delta| {
                map.trace(graphics(pos), delta, 0., 0.)
                    .map(|(t, n)| (t * delta.length(), pos + graphics(delta) * t, graphics(n)))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        // Cache a miss as an empty mark so it is not traced again every frame. The
        // perimeter net is a collision plane with nothing solid drawn on it, so a
        // burn there would hang in mid-air: the beam's sparks are enough.
        let Some((surface, normal)) = hit
            .and_then(|(_, at, n)| Some((at, n.try_normalize()?)))
            .filter(|(at, n)| !on_perimeter_net(map, *at, *n))
        else {
            return Self {
                id,
                centre: pos,
                normal: Vec3::Y,
                along: Vec3::X,
                length: 0.,
                width: 0.,
                born,
                ends: None,
            };
        };
        let graze = 1. - approach.dot(normal).abs();
        let along = (approach - normal * approach.dot(normal))
            .try_normalize()
            .unwrap_or_else(|| normal.any_orthonormal_vector());
        let jitter = ((id as f32) * 12.9898).sin().abs();
        Self {
            id,
            centre: surface,
            normal,
            along,
            length: 0.6 + 0.6 * graze.max(0.2 * jitter),
            width: 0.30 + 0.10 * jitter,
            born,
            ends: None,
        }
    }
}

/// When a scorch's burn is gone: from v69 it carries its last second in its
/// heading, 0 for one that stays all match.
fn burn_end(s: &Snapshot, o: &ObjectView) -> Option<u32> {
    (s.version >= peck_session::BEAM_VERSION && o.yaw > 0).then(|| o.yaw as u32 * 60)
}

/// Burns closer than 1.5 m vanish and reach full strength by 4 m, so a mark on close
/// cover never sits over the reticle as a glowing smear.
fn near_fade(range: f32) -> f32 {
    let t = ((range - 1.5) / 2.5).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// Whether a struck point lies on the arena's outer net: a vertical
/// boundary plane at the edge of the playfield.
fn on_perimeter_net(map: ArenaId, at: Vec3, normal: Vec3) -> bool {
    const EDGE: f32 = 0.25;
    normal.y.abs() < 0.3
        && (at.x.abs() >= map.half_width() - EDGE || at.z.abs() >= map.half_length() - EDGE)
}

/// Whether any of `points` may fall in the view: false only when all of them lie outside one
/// clip plane, which is widened by a margin so ribbons widened to a minimum pixel size stay in.
fn any_in_view(view: glam::Mat4, points: impl Iterator<Item = Vec3>) -> bool {
    let clip: Vec<_> = points.map(|p| view * p.extend(1.)).collect();
    let outside = |plane: fn(glam::Vec4) -> bool| clip.iter().all(|c| plane(*c));
    !(clip.is_empty()
        || outside(|c| c.x < -1.1 * c.w)
        || outside(|c| c.x > 1.1 * c.w)
        || outside(|c| c.y < -1.1 * c.w)
        || outside(|c| c.y > 1.1 * c.w)
        || outside(|c| c.z < 0.)
        || outside(|c| c.z > c.w))
}

/// Whether any triangle in `vertices` (a triangle list) may cover a pixel of the view.
pub(super) fn in_view(view: glam::Mat4, vertices: &[Vertex]) -> bool {
    vertices
        .chunks_exact(3)
        .any(|tri| any_in_view(view, tri.iter().map(|v| Vec3::from_array(v.p))))
}

/// Whether a burn in `vertices` that still glows may cover a pixel of the view. A burn's
/// colour is its ember glow, 3.4 times the ember, which `Effects::scorches` counts as glowing
/// from 0.03.
pub(super) fn ember_in_view(view: glam::Mat4, vertices: &[Vertex]) -> bool {
    vertices.chunks_exact(3).any(|tri| {
        tri.iter().any(|v| v.rgb[0] >= 0.1)
            && any_in_view(view, tri.iter().map(|v| Vec3::from_array(v.p)))
    })
}

/// Whether a point light may light anything in the view, tested by its bounding box.
pub(super) fn light_in_view(view: glam::Mat4, centre: Vec3, reach: f32) -> bool {
    let corner = |k: u32| {
        Vec3::new(
            [-1., 1.][(k & 1) as usize],
            [-1., 1.][(k >> 1 & 1) as usize],
            [-1., 1.][(k >> 2) as usize],
        )
    };
    any_in_view(view, (0..8).map(|k| centre + corner(k) * reach))
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Game, ObjectView, Rules};

    #[test]
    fn speed_eyes_keep_distant_cues_without_covering_a_nearby_head() {
        for (band, radius, glow, angle) in [
            (SpeedBand::Trot, 0.1, 2.2, 0.006),
            (SpeedBand::Gallop, 0.17, 3.4, 0.009),
            (SpeedBand::Redline, 0.26, 4.6, 0.013),
        ] {
            let mut last_radius = 0.;
            for metres in 1..=32 {
                let mut flashes = Vec::new();
                let d = metres as f32;
                band_eyes(&mut flashes, [Vec3::ZERO; 2], band, 0., Vec3::Z * d);
                assert_eq!(flashes.len(), 2);
                let f = &flashes[0];
                assert!(f.radius >= last_radius && f.radius >= d * angle);
                assert!(f.glow > 1.);
                if metres <= 6 {
                    assert!(f.radius < 0.09 && f.glow < glow);
                } else if metres >= 15 {
                    assert_eq!(f.glow, glow);
                    assert_eq!(f.radius, (d * angle).max(radius));
                }
                last_radius = f.radius;
            }
        }
    }

    #[test]
    fn weapon_cases_are_wider_and_lower_than_gadget_crates() {
        let colour = crate::equipment::weapon_color(Weapon::Egg);
        let dimensions = |weapon| {
            let mut vertices = Vec::new();
            crate_body(&mut vertices, Vec3::ZERO, Vec3::X, Vec3::Z, colour, weapon);
            assert!(vertices.iter().any(|vertex| vertex.rgb == colour));
            let (min, max) = vertices.iter().map(|v| Vec3::from_array(v.p)).fold(
                (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)),
                |(min, max), at| (min.min(at), max.max(at)),
            );
            max - min
        };
        let case = dimensions(true);
        let gadget = dimensions(false);
        assert!(case.x > gadget.x * 1.75);
        assert!(case.y < gadget.y * 0.75);
    }

    #[test]
    fn weapon_crate_beacon_stays_on_when_the_parachute_disappears() {
        let mut object = ObjectView {
            velocity: [0, -1, 0],
            life_left: 255,
            id: 1,
            kind: ObjectKind::Crate,
            livery: 0,
            xyz: peck_session::pack(Vec3::ZERO),
            yaw: 5, // The wire code for an Egg Launcher crate.
        };
        let colour = crate::equipment::weapon_color(Weapon::Egg);
        let mut falling = Vec::new();
        breakaway_object(&mut falling, &object, ArenaId::Coop, 0., false);
        object.velocity[1] = 0;
        let mut landed = Vec::new();
        breakaway_object(&mut landed, &object, ArenaId::Coop, 0., false);
        assert!(falling.len() > landed.len());
        for vertices in [falling, landed] {
            assert!(vertices.iter().any(|v| v.p[1] > 25. && v.rgb == colour));
        }
    }

    #[test]
    fn only_burns_matched_to_a_shot_start_hot() {
        let game = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            42,
        );
        let mut snap = game.snapshot(1001).unwrap();
        snap.arena.objects.clear();
        snap.own.shot = 0;
        snap.tick = 600;
        let eye = snap.own.eye();
        let (dir, range) = (0..72)
            .find_map(|k| {
                let a = k as f32 * 0.0873;
                let dir = Vec3::new(a.sin(), -0.02, a.cos()).normalize();
                let (t, n) = snap.arena.map.trace(eye, dir * 40., 0., 0.)?;
                (n.y.abs() < 0.5).then_some((dir, 40. * t))
            })
            .expect("a wall around the spawn");
        let end = eye + dir * range;
        let scorch = |id| ObjectView {
            velocity: [0; 3],
            id,
            kind: ObjectKind::Scorch,
            life_left: 255,
            livery: 0,
            xyz: (end - dir * 0.04).to_array().map(|c| (c * 128.) as i16),
            yaw: 0,
        };
        let map = snap.arena.map;
        let mut fx = Effects::default();
        let mut out = Vec::new();
        assert!(!fx.scorches(map, &snap, graphics(eye), &mut out, f32::INFINITY));
        snap.tick += 1;
        snap.arena.objects.push(scorch(7));
        assert!(
            !fx.scorches(map, &snap, graphics(eye), &mut out, f32::INFINITY),
            "an old burn entering the view stays cold"
        );
        assert_eq!(out.len(), 6, "the cold burn is still drawn");
        snap.tick += 1;
        snap.own.shot = snap.tick;
        snap.own.beam = end;
        snap.arena.objects.push(scorch(8));
        out.clear();
        assert!(
            fx.scorches(map, &snap, graphics(eye), &mut out, f32::INFINITY),
            "a burn from the shot just fired glows"
        );
        assert_eq!(out.len(), 12);
        // v69: a burn with an end second goes when it is reached; one
        // without stays. Neither comes back while it is still sent.
        snap.version = peck_session::BEAM_VERSION;
        let mut timed = scorch(9);
        timed.yaw = (snap.tick / 60 + 2) as i16;
        snap.arena.objects.push(timed);
        out.clear();
        fx.scorches(map, &snap, graphics(eye), &mut out, f32::INFINITY);
        assert_eq!(out.len(), 18, "the timed burn is drawn");
        snap.tick = timed.yaw as u32 * 60;
        out.clear();
        fx.scorches(map, &snap, graphics(eye), &mut out, f32::INFINITY);
        assert_eq!(out.len(), 12, "and gone at its end");
    }
}

#[cfg(test)]
mod perimeter_tests {
    use super::*;

    #[test]
    fn the_outer_net_is_the_playfield_edge_and_takes_no_burn() {
        for map in ArenaId::ALL {
            // A level shot outward along each axis from inside stops at the net.
            for (from, delta) in [
                (Vec3::new(map.half_width() - 6., 6., 0.), Vec3::X * 20.),
                (Vec3::new(-map.half_width() + 6., 6., 0.), Vec3::NEG_X * 20.),
                (Vec3::new(0., 6., map.half_length() - 6.), Vec3::Z * 20.),
                (
                    Vec3::new(0., 6., -map.half_length() + 6.),
                    Vec3::NEG_Z * 20.,
                ),
            ] {
                if let Some((t, n)) = map.trace(from, delta, 0., 0.) {
                    let at = from + delta * t;
                    let edge = at.x.abs() >= map.half_width() - 0.3
                        || at.z.abs() >= map.half_length() - 0.3;
                    if edge {
                        assert!(
                            on_perimeter_net(map, graphics(at), graphics(n)),
                            "{map:?} {at}"
                        );
                    }
                }
            }
            // Floors and inner walls keep their burns.
            assert!(!on_perimeter_net(map, Vec3::new(10., 0., 5.), Vec3::Y));
            assert!(!on_perimeter_net(map, Vec3::new(30., 2., 5.), Vec3::X));
            assert!(!on_perimeter_net(
                map,
                Vec3::new(map.half_width(), 0., 0.),
                Vec3::Y
            ));
        }
        assert!(!on_perimeter_net(
            ArenaId::CoopXl,
            Vec3::new(70., 2., 0.),
            Vec3::X
        ));
    }

    #[test]
    fn burns_on_close_cover_clear_the_reticle() {
        assert_eq!(near_fade(0.5), 0.);
        assert_eq!(near_fade(1.5), 0.);
        assert!(near_fade(2.5) < 0.4);
        assert_eq!(near_fade(4.), 1.);
        assert_eq!(near_fade(30.), 1.);
    }
}

/// A line of bunting (v49): two posts, a taut rope at rider height and a
/// row of bright pennants that flutter, readable from 30 m at speed.
pub(super) fn bunting(out: &mut Vec<Vertex>, object: &peck_session::ObjectView, clock: f32) {
    let centre = graphics(peck_session::unpack(object.xyz));
    let along = graphics(Vec3::new(
        (f32::from(object.yaw) / 10430.378).sin(),
        0.,
        (f32::from(object.yaw) / 10430.378).cos(),
    ))
    .normalize_or_zero();
    let up = Vec3::Y;
    let side = along.cross(up).normalize_or_zero();
    let half = peck_session::HALF_SPAN;
    let rope = peck_session::ROPE_HEIGHT;
    let (a, b) = (centre - along * half, centre + along * half);
    // Posts: striped poles with a cap.
    for base in [a, b] {
        for k in 0..3 {
            let (y0, y1) = (
                k as f32 * (rope + 0.3) / 3.,
                (k + 1) as f32 * (rope + 0.3) / 3.,
            );
            let colour = if k % 2 == 0 {
                [0.93, 0.89, 0.80]
            } else {
                [0.86, 0.18, 0.14]
            };
            for (u, w) in [(along, side), (side, -along)] {
                let (u, w) = (u * 0.07, w * 0.07);
                let foot = base + up * y0;
                let head = base + up * y1;
                super::quad(
                    out,
                    [foot - u + w, foot + u + w, head + u + w, head - u + w],
                    colour,
                    4.,
                );
                super::quad(
                    out,
                    [foot + u - w, foot - u - w, head - u - w, head + u - w],
                    colour,
                    4.,
                );
            }
        }
    }
    // The rope sags a little between the posts.
    let point = |t: f32| a.lerp(b, t) + up * (rope - 0.18 * (1. - (2. * t - 1.).powi(2)));
    const SEGMENTS: usize = 16;
    for i in 0..SEGMENTS {
        let (p, q) = (
            point(i as f32 / SEGMENTS as f32),
            point((i + 1) as f32 / SEGMENTS as f32),
        );
        for w in [up * 0.025, side * 0.025] {
            super::quad(out, [p - w, q - w, q + w, p + w], [0.18, 0.14, 0.10], 4.);
        }
    }
    // Pennants, alternating colours, hanging from the rope.
    const COLOURS: [[f32; 3]; 5] = [
        [0.95, 0.20, 0.16],
        [1.00, 0.80, 0.18],
        [0.16, 0.50, 0.95],
        [0.98, 0.97, 0.92],
        [0.22, 0.75, 0.38],
    ];
    const FLAGS: usize = 12;
    for i in 0..FLAGS {
        let t0 = (i as f32 + 0.04) / FLAGS as f32;
        let t1 = (i as f32 + 0.96) / FLAGS as f32;
        let (p, q) = (point(t0), point(t1));
        let sway = (clock * 7. + i as f32 * 1.3 + object.id as f32).sin() * 0.18;
        let tip = (p + q) * 0.5 - up * 0.62 + side * sway;
        let colour = COLOURS[(i + object.id as usize) % COLOURS.len()];
        super::tri(out, p, q, tip, colour, 4.);
        super::tri(out, q, p, tip, colour, 4.);
    }
}

/// The gold of a box that could hold anything.
pub(crate) const MYSTERY: [f32; 3] = [1., 0.82, 0.25];

/// Breakaway (v52): airdropped crates, the EMP's siren ring and ripple, the
/// lasso and hook lines and the Hot Potato Egg.
pub(super) fn breakaway_object(
    out: &mut Vec<Vertex>,
    object: &peck_session::ObjectView,
    map: peck_session::ArenaId,
    clock: f32,
    // From rules v68 a crate keeps quiet about what is in it.
    mystery: bool,
) {
    use peck_session::ObjectKind;
    let at = peck_session::unpack(object.xyz);
    let pos = graphics(at);
    let up = Vec3::Y;
    let to = |v: [i8; 3]| graphics(at + Vec3::from(v.map(f32::from)));
    match object.kind {
        ObjectKind::Crate => {
            let weapon = object.crate_weapon();
            let colour = weapon.map_or_else(
                || {
                    let gadget = peck_session::Gadget::from_code(object.yaw.clamp(0, 8) as u8);
                    crate::equipment::gadget_color(gadget)
                },
                crate::equipment::weapon_color,
            );
            let colour = if mystery { MYSTERY } else { colour };
            let falling = if weapon.is_some() {
                object.velocity[1] < 0
            } else {
                map.trace(at + Vec3::Y * 0.2, Vec3::NEG_Y * 40., 0., 0.)
                    .is_some_and(|(t, _)| 40. * t - 0.2 > 0.6)
            };
            let spin = clock * 0.6 + object.id as f32;
            let (s, c) = spin.sin_cos();
            let (x, z) = (Vec3::new(c, 0., s), Vec3::new(-s, 0., c));
            let base = pos + up * 0.02;
            let (x, z, lid) = crate_body(out, base, x, z, colour, mystery || weapon.is_some());
            // A beacon you can see from across the arena.
            let pulse = 0.5 + 0.5 * (clock * 4. + object.id as f32).sin();
            super::beam(out, lid, lid + up * 26., 0.06 + 0.04 * pulse, colour);
            if falling {
                // Falling: a striped parachute on four lines.
                let canopy = lid + up * 3.2;
                const PANELS: usize = 10;
                for i in 0..PANELS {
                    let a0 = i as f32 / PANELS as f32 * std::f32::consts::TAU;
                    let a1 = (i + 1) as f32 / PANELS as f32 * std::f32::consts::TAU;
                    let rim = |a: f32| canopy + Vec3::new(a.cos() * 2.6, -0.9, a.sin() * 2.6);
                    let col = if i % 2 == 0 {
                        [0.97, 0.95, 0.90]
                    } else {
                        colour
                    };
                    super::tri(out, canopy + up * 0.6, rim(a0), rim(a1), col, 4.);
                    super::tri(out, canopy + up * 0.6, rim(a1), rim(a0), col, 4.);
                }
                for corner in [x + z, x - z, -x + z, -x - z] {
                    let rim = canopy + Vec3::new(corner.x, 0., corner.z).normalize_or_zero() * 2.4
                        - up * 0.85;
                    super::beam(out, lid + corner * 0.5, rim, 0.015, [0.2, 0.18, 0.15]);
                }
            }
        }
        ObjectKind::EmpWarning => {
            let left = f32::from(object.life_left) / peck_session::EMP_WARNING_TICKS as f32;
            let radius = peck_session::EMP_BLAST_RADIUS;
            let flash = if (clock * 6.).fract() < 0.5 { 1. } else { 0.55 };
            // A flashing fence of light marks the edge of the blast, so it
            // reads on banked track and from inside it.
            fence(out, map, at, radius, 2.4, [1., 0.16 * flash, 0.1 * flash]);
            // An inner ring closes in as the blast comes.
            fence(
                out,
                map,
                at,
                radius * left.clamp(0.05, 1.),
                0.5,
                [1., 0.85, 0.2],
            );
            super::beam(out, pos, pos + up * 30., 0.25 * flash, [1., 0.2, 0.1]);
        }
        ObjectKind::EmpBlast => {
            let age = 1. - f32::from(object.life_left) / 40.;
            let radius = 2. + age * (peck_session::EMP_BLAST_RADIUS + 10.);
            let fade = 1. - age;
            ring(
                out,
                pos + up * 0.3,
                radius,
                1.4 * fade + 0.1,
                [0.55 * fade + 0.3, 0.9, 1.],
            );
            ring(
                out,
                pos + up * (1.5 + age * 4.),
                radius * 0.8,
                0.6 * fade + 0.05,
                [0.85, 0.95, 1.],
            );
        }
        ObjectKind::Lasso => {
            let start = pos + up * 1.5;
            // End at the thrower's hands, short of their eyes.
            let hands = to(object.velocity) + up * 1.1;
            let end = hands + (start - hands).normalize_or_zero() * 1.2;
            let col = [0.98, 0.45, 0.62];
            const SEGMENTS: usize = 12;
            let point = |t: f32| {
                start.lerp(end, t)
                    + up * ((t * std::f32::consts::PI * 3. + clock * 20.).sin()
                        * 0.25
                        * (1. - t)
                        * t
                        * 4.)
            };
            for i in 0..SEGMENTS {
                let (a, b) = (
                    point(i as f32 / SEGMENTS as f32),
                    point((i + 1) as f32 / SEGMENTS as f32),
                );
                super::beam(out, a, b, 0.07, col);
            }
            ring(out, start, 0.9, 0.1, col);
        }
        ObjectKind::Hook => {
            let hands = to(object.velocity) + up * 1.1;
            let rider = hands + (pos - hands).normalize_or_zero() * 1.2;
            super::beam(out, pos, rider, 0.04, [0.82, 0.84, 0.88]);
            for a in [0_f32, 2.1, 4.2] {
                let claw = pos + Vec3::new(a.cos(), -0.3, a.sin()) * 0.5;
                super::beam(out, pos, claw, 0.05, [0.6, 0.62, 0.66]);
            }
        }
        ObjectKind::HotEgg => {
            let urgency = 1. - f32::from(object.life_left) / (5. * 60.);
            let rate = 3. + 14. * urgency.clamp(0., 1.);
            let hot = (clock * rate).sin() > 0.;
            let col = if hot {
                [1., 0.32, 0.05]
            } else {
                [1., 0.86, 0.35]
            };
            let centre = pos + up * (0.15 * (clock * 5.).sin());
            // An egg from two stretched pyramids.
            let top = centre + up * 0.55;
            let bottom = centre - up * 0.4;
            const SIDES: usize = 8;
            for i in 0..SIDES {
                let a0 = i as f32 / SIDES as f32 * std::f32::consts::TAU;
                let a1 = (i + 1) as f32 / SIDES as f32 * std::f32::consts::TAU;
                let rim = |a: f32| centre + Vec3::new(a.cos(), 0.05, a.sin()) * 0.36;
                super::tri(out, top, rim(a1), rim(a0), col, 4.);
                super::tri(out, bottom, rim(a0), rim(a1), col, 4.);
            }
            super::beam(out, top, top + up * 0.35, 0.03, [0.25, 0.2, 0.15]);
        }
        _ => {}
    }
}

fn crate_body(
    out: &mut Vec<Vertex>,
    base: Vec3,
    x: Vec3,
    z: Vec3,
    colour: [f32; 3],
    weapon: bool,
) -> (Vec3, Vec3, Vec3) {
    let up = Vec3::Y;
    if weapon {
        // A low, wide equipment case with raised end guards.
        let shell = colour.map(|c| c * 0.76);
        let guard = [0.16, 0.19, 0.23];
        cube(out, base + up * 0.10, x * 1.47, z * 0.60, up * 0.74, shell);
        cube(out, base + up * 0.68, x * 1.52, z * 0.63, up * 0.20, colour);
        for side in [-1., 1.] {
            let end = base + x * (side * 1.32);
            cube(out, end, x * 0.26, z * 0.76, up * 1.05, guard);
            cube(out, end + up * 1.05, x * 0.26, z * 0.76, up * 0.10, colour);
        }
        return (x * 1.32, z * 0.76, base + up * 0.89);
    }

    let (x, z) = (x * 0.8, z * 0.8);
    cube(out, base, x, z, up * 1.6, [0.55, 0.40, 0.24]);
    cube(out, base + up * 0.6, x * 1.04, z * 1.04, up * 0.4, colour);
    let lid = base + up * 1.61;
    super::quad(
        out,
        [
            lid - x * 0.5 - z * 0.5,
            lid + x * 0.5 - z * 0.5,
            lid + x * 0.5 + z * 0.5,
            lid - x * 0.5 + z * 0.5,
        ],
        colour,
        4.,
    );
    (x, z, lid)
}

/// A ring of upright light following the ground round `centre`.
fn fence(
    out: &mut Vec<Vertex>,
    map: peck_session::ArenaId,
    centre: Vec3,
    radius: f32,
    height: f32,
    colour: [f32; 3],
) {
    const SEGMENTS: usize = 40;
    let ground = |a: f32| {
        let p = centre + Vec3::new(a.cos(), 0., a.sin()) * radius;
        let y = map
            .trace(p + Vec3::Y * 6., Vec3::NEG_Y * 14., 0., 0.)
            .map_or(p.y, |(t, _)| p.y + 6. - 14. * t);
        graphics(p.with_y(y))
    };
    for i in 0..SEGMENTS {
        let a0 = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let (p, q) = (ground(a0), ground(a1));
        let up = Vec3::Y * height;
        // Dashed: every other panel, so it reads as a warning.
        if i % 2 == 0 {
            super::quad(out, [p, q, q + up, p + up], colour, 4.);
            super::quad(out, [q, p, p + up, q + up], colour, 4.);
        } else {
            let low = Vec3::Y * 0.25;
            super::quad(out, [p, q, q + low, p + low], colour, 4.);
            super::quad(out, [q, p, p + low, q + low], colour, 4.);
        }
    }
}

/// A flat ring on the ground.
fn ring(out: &mut Vec<Vertex>, centre: Vec3, radius: f32, width: f32, colour: [f32; 3]) {
    const SEGMENTS: usize = 48;
    for i in 0..SEGMENTS {
        let a0 = i as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let dir = |a: f32| Vec3::new(a.cos(), 0., a.sin());
        let (inner, outer) = ((radius - width * 0.5).max(0.), radius + width * 0.5);
        let q = [
            centre + dir(a0) * inner,
            centre + dir(a1) * inner,
            centre + dir(a1) * outer,
            centre + dir(a0) * outer,
        ];
        super::quad(out, q, colour, 4.);
        super::quad(out, [q[3], q[2], q[1], q[0]], colour, 4.);
    }
}

/// A box from its base centre and half-extents along x and z, and height.
fn cube(out: &mut Vec<Vertex>, base: Vec3, x: Vec3, z: Vec3, height: Vec3, colour: [f32; 3]) {
    let top = base + height;
    let corners = |c: Vec3| [c - x - z, c + x - z, c + x + z, c - x + z];
    let (b, t) = (corners(base), corners(top));
    for i in 0..4 {
        let j = (i + 1) % 4;
        super::quad(out, [b[i], b[j], t[j], t[i]], colour, 4.);
        super::quad(out, [t[i], t[j], b[j], b[i]], colour, 4.);
    }
    super::quad(out, [t[0], t[1], t[2], t[3]], colour, 4.);
    super::quad(out, [t[3], t[2], t[1], t[0]], colour, 4.);
}

/// The slipstream (v58) from the saddle: streaks of air rushing past the
/// eye, kept out of the middle of the view. `forward`, `right` and `up` are
/// the view's axes in graphics space; `strength` fades them in and out.
pub(super) fn slipstream_air(
    rays: &mut Vec<Ray>,
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    clock: f32,
    strength: f32,
) {
    if strength <= 0.01 {
        return;
    }
    for k in 0..22 {
        let seed = k as f32 * 2.399_963;
        let around = seed * 1.7;
        let radius = 1.3 + 1.2 * (seed * 0.61).sin().abs();
        let cycle = (clock * (2.6 + 0.9 * (seed * 1.3).cos().abs()) + k as f32 * 0.371).fract();
        let along = 9. - cycle * 11.;
        let head =
            eye + forward * along + (right * around.cos() + up * around.sin() * 0.7) * radius;
        let tail = head - forward * (1.1 + 0.8 * (seed * 0.9).sin().abs());
        let fade = (cycle * std::f32::consts::PI).sin() * strength;
        rays.push(Ray::new(tail, head, [0.86, 0.95, 1.], 0.008, fade * 0.8));
    }
}

/// The wake you ride: two mint ribbons trailing behind the rival, dashes
/// running back along them. `at` is the rival's position and `dir` its
/// flat line of travel, both in graphics space.
pub(super) fn wake_ribbons(rays: &mut Vec<Ray>, at: Vec3, dir: Vec3, clock: f32, strength: f32) {
    let side = dir.cross(Vec3::Y).normalize_or_zero();
    for flank in [-1., 1.] {
        for k in 0..8 {
            let start = (k as f32 + (clock * 2.4).fract()) * 1.6;
            let end = start + 1.3;
            let wave = |d: f32| (d * 0.7 + clock * 5. + flank).sin() * 0.12;
            // The ribbons fan out and sink as they trail back, so the rider
            // drafting straight behind sees a V on the track, not two dots
            // end on (round 13: they covered 0.01% of the view from 12 m).
            let point = |d: f32| {
                at + Vec3::Y * (1.15 - d * 0.06 + wave(d)).max(0.25)
                    + side * flank * (0.55 + d * 0.16)
                    - dir * (0.8 + d)
            };
            let fade = (1. - start / 14.).max(0.) * strength;
            rays.push(
                // Under 1, so the ribbons keep their mint and stay out of
                // the bloom chain (it whitens their core).
                Ray::new(point(start), point(end), [0.43, 0.93, 0.81], 0.16, fade).glow(0.9),
            );
        }
    }
}
