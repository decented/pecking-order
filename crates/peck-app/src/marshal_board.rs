//! Double-sided track marshal boards use fixed pickup locations as their destinations.
use super::{Vertex, beam, graphics, quad, tri};
use glam::{Vec2, Vec3};
use peck_session::{ArenaId, Item};

const INK: [f32; 3] = [0.10, 0.13, 0.12];
const CREAM: [f32; 3] = [0.99, 0.94, 0.77];

pub(super) fn draw(out: &mut Vec<Vertex>, map: ArenaId, index: usize, sign: Vec3, damage: u8) {
    let (pads, enamel, trim) = match map {
        ArenaId::Coop => ([0, 1, 7, 4, 2, 3], [0.10, 0.36, 0.35], [0.88, 0.45, 0.17]),
        ArenaId::RedGorge => ([0, 3, 7, 8, 4, 2], [0.55, 0.21, 0.105], [0.86, 0.65, 0.34]),
        ArenaId::Thornwatch => ([2, 3, 4, 7, 6, 0], [0.21, 0.29, 0.17], [0.83, 0.69, 0.32]),
        // The Gallery's own boards name its sections instead.
        ArenaId::Gallery | ArenaId::GorgeRun | ArenaId::Narrows => return,
    };
    let (item, target) = map.pads()[pads[index]];
    let centre = graphics(sign);
    let foot = centre - Vec3::Y * 1.89;
    let posts = [-0.99, 0.99];
    if damage >= 90 {
        for x in posts {
            let base = foot + Vec3::X * x;
            beam(
                out,
                base,
                base + Vec3::new(x * 0.13, 0.40, -0.08),
                0.075,
                INK,
            );
        }
        // Broad sheets settle face up at the base, leaving the former shot line clear.
        for (x, z, angle, w, h, paint) in [
            (-0.76, 0.52, -0.34, 0.68, 0.42, enamel),
            (0.54, -0.23, 0.36, 0.83, 0.46, enamel),
            (0.30, 0.75, -0.83, 0.62, 0.13, trim),
        ] {
            let a = Vec3::new(f32::cos(angle), 0., f32::sin(angle)) * w;
            let b = Vec3::new(-f32::sin(angle), 0.07, f32::cos(angle)) * h;
            let p = foot + Vec3::new(x, 0.085, z);
            let chipped = p + a * 0.74 + b;
            quad(out, [p - a - b, p - a + b, chipped, p + a - b], paint, 4.);
            let lip = Vec3::Y * 0.046;
            quad(
                out,
                [chipped, p + a - b, p + a - b - lip, chipped - lip],
                trim,
                4.,
            );
            quad(
                out,
                [p - a - b, p - a + b, p - a + b - lip, p - a - b - lip],
                INK,
                4.,
            );
            if x < 0. {
                let arrow = |u: f32, v: f32| p + a * u + b * v + Vec3::Y * 0.008;
                quad(
                    out,
                    [
                        arrow(-0.85, -0.17),
                        arrow(0.17, -0.17),
                        arrow(0.17, 0.17),
                        arrow(-0.85, 0.17),
                    ],
                    CREAM,
                    4.,
                );
                tri(
                    out,
                    arrow(0.04, -0.53),
                    arrow(0.76, 0.),
                    arrow(0.04, 0.53),
                    CREAM,
                    4.,
                );
            }
        }
        return;
    }
    for x in posts {
        let base = foot + Vec3::X * x;
        beam(out, base, base + Vec3::Y * 2.42, 0.060, INK);
    }
    let bend = if damage >= 45 { 0.12 } else { 0. };
    let at =
        |x: f32, y: f32, z: f32| centre + Vec3::new(x, y - bend * x.max(0.), z + bend * x.max(0.));
    let outline = [
        (-1.55, -0.53),
        (-1.44, -0.64),
        (0., -0.64),
        (1.44, -0.64),
        (1.55, -0.53),
        (1.55, 0.53),
        (1.44, 0.64),
        (0., 0.64),
        (-1.44, 0.64),
        (-1.55, 0.53),
    ];
    for n in 0..outline.len() {
        let (x, y) = outline[n];
        let (a, b) = outline[(n + 1) % outline.len()];
        quad(
            out,
            [
                at(x, y, -0.055),
                at(a, b, -0.055),
                at(a, b, 0.055),
                at(x, y, 0.055),
            ],
            trim,
            4.,
        );
    }
    for face in [-1., 1.] {
        let p = |x, y, z| at(face * x, y, face * z);
        for n in 0..outline.len() {
            let (x, y) = outline[n];
            let (a, b) = outline[(n + 1) % outline.len()];
            tri(
                out,
                p(0., 0., 0.055),
                p(x, y, 0.055),
                p(a, b, 0.055),
                enamel,
                4.,
            );
        }
        let stripe = |out: &mut Vec<Vertex>, y: f32, color| {
            for (left, right) in [(-1.43, 0.), (0., 1.43)] {
                quad(
                    out,
                    [
                        p(left, y, 0.065),
                        p(right, y, 0.065),
                        p(right, y + 0.041, 0.065),
                        p(left, y + 0.041, 0.065),
                    ],
                    color,
                    4.,
                );
            }
        };
        stripe(out, -0.56, trim);
        stripe(out, 0.51, CREAM);
        // The right edge can buckle. Split the stencil at the same crease as the sheet.
        let index = match item {
            Item::Egg => 0,
            Item::Seed => 1,
            Item::Zap => 2,
            Item::Health => 3,
        };
        let uv = Vec2::new((index % 2) as f32, (index / 2) as f32) * 0.5;
        for (left, right) in [(-1.42, 0.), (0., 0.54)] {
            let corners = [(left, -0.47), (right, -0.47), (right, 0.48), (left, 0.48)];
            for k in [0, 1, 2, 2, 3, 0] {
                let (x, y) = corners[k];
                let tex = uv + Vec2::new((x + 1.42) / 1.96, (0.48 - y) / 0.95) * 0.499;
                out.push(Vertex {
                    crease: [255, 255, 255, 0],
                    p: p(x, y, 0.074).to_array(),
                    n: [0., 0., face],
                    rgb: [tex.x, tex.y, 0.],
                    kind: 64.,
                });
            }
        }
        // Across the board follows world X. Up the board means away from this face.
        let bearing = (graphics(target) - centre) * face;
        let dir = Vec2::new(bearing.x, -bearing.z).normalize_or_zero();
        let side = Vec2::new(-dir.y, dir.x);
        let arrow = |along, cross| {
            let q: Vec2 = Vec2::new(1.00, 0.) + dir * along + side * cross;
            p(q.x, q.y, 0.076)
        };
        quad(
            out,
            [
                arrow(-0.40, -0.085),
                arrow(0.08, -0.085),
                arrow(0.08, 0.085),
                arrow(-0.40, 0.085),
            ],
            CREAM,
            4.,
        );
        tri(
            out,
            arrow(0.02, -0.23),
            arrow(0.43, 0.),
            arrow(0.02, 0.23),
            CREAM,
            4.,
        );
        if damage >= 45 {
            for (a, b) in [
                ((0.29, 0.55), (0.16, 0.28)),
                ((0.16, 0.28), (0.28, 0.09)),
                ((0.28, 0.09), (0.19, -0.12)),
            ] {
                beam(out, p(a.0, a.1, 0.081), p(b.0, b.1, 0.081), 0.019, INK);
            }
        }
    }
}

pub(super) struct Boards {
    device: wgpu::Device,
    shape: Option<(ArenaId, [u8; 6])>,
    mesh: Option<(wgpu::Buffer, u32)>,
}
impl Boards {
    pub fn new(device: &wgpu::Device) -> Self {
        Self {
            device: device.clone(),
            shape: None,
            mesh: None,
        }
    }
    pub fn update(&mut self, map: ArenaId, damage: [u8; 6]) {
        use wgpu::util::DeviceExt;
        let levels = damage.map(|d| {
            if d >= 90 {
                90
            } else if d >= 45 {
                45
            } else {
                0
            }
        });
        if self.shape == Some((map, levels)) {
            return;
        }
        let mut vertices = Vec::new();
        for (i, sign) in map.signs().iter().enumerate() {
            draw(&mut vertices, map, i, *sign, levels[i]);
        }
        // The Gallery has no marshal boards.
        if vertices.is_empty() {
            self.shape = Some((map, levels));
            self.mesh = None;
            return;
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Trackside boards"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
        self.shape = Some((map, levels));
        self.mesh = Some((buffer, vertices.len() as u32));
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if let Some((mesh, count)) = &self.mesh {
            pass.set_vertex_buffer(0, mesh.slice(..));
            pass.draw(0..*count, 0..1);
        }
    }
}
