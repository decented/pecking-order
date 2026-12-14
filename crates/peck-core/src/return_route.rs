//! Sparse ground routes for a returning ostrich. A bridge deck and the floor
//! underneath it can both occupy the same horizontal cell.
use super::*;
use std::{cmp::Reverse, collections::BinaryHeap, sync::OnceLock};

const CELL: f32 = 4.;
const WIDTH: usize = 34;
const LENGTH: usize = 54;

struct Node {
    airborne: bool,
    pos: Vec3,
    edges: Vec<(usize, u32)>,
}
struct Routes(Vec<Node>);

fn clear(map: ArenaId, a: Vec3, b: Vec3) -> bool {
    map.trace(a + Vec3::Y * 0.025, b - a, RADIUS, HEIGHT)
        .is_none()
}
fn cost(a: Vec3, b: Vec3) -> u32 {
    (a.distance(b) * 100.).round() as u32
}
impl Routes {
    fn new(map: ArenaId) -> Self {
        let mut nodes = Vec::new();
        // A data arena's grid covers its own footprint.
        let (width, length, west, south) = match map.spec() {
            Some(spec) => (
                (spec.half.0 * 2. / CELL) as usize,
                (spec.half.1 * 2. / CELL) as usize,
                CELL * 0.5 - spec.half.0,
                CELL * 0.5 - spec.half.1,
            ),
            None => (WIDTH, LENGTH, -66., -106.),
        };
        let mut columns = vec![Vec::new(); width * length];
        for (index, column) in columns.iter_mut().enumerate() {
            let mut probe = map.scale_xz(Vec3::new(
                (index % width) as f32 * CELL + west,
                26.,
                (index / width) as f32 * CELL + south,
            ));
            for _ in 0..5 {
                let Some((f, n)) = map.trace(probe, Vec3::NEG_Y * 50., RADIUS, HEIGHT) else {
                    break;
                };
                let pos = probe - Vec3::Y * (f * 50. - 0.012);
                probe = pos - Vec3::Y * 0.10;
                if pos.y < -1. {
                    break;
                }
                if n.y < 0.49 {
                    continue;
                }
                let mut fixed = pos;
                let mut velocity = Vec3::ZERO;
                map.separate(&mut fixed, &mut velocity, RADIUS, HEIGHT);
                if fixed.distance_squared(pos) > 0.001 {
                    continue;
                }
                let ground = nodes.len();
                column.push(ground);
                nodes.push(Node {
                    airborne: false,
                    pos,
                    edges: Vec::new(),
                });
                // These extra links let the returning bird vault bridge lips
                // and land on platforms whose ramps are narrower than a cell.
                let high = pos + Vec3::Y * 5.;
                if clear(map, pos, high) {
                    let air = nodes.len();
                    column.push(air);
                    nodes.push(Node {
                        airborne: true,
                        pos: high,
                        edges: vec![(ground, 850)],
                    });
                    nodes[ground].edges.push((air, 850));
                }
            }
        }
        for z in 0..length {
            for x in 0..width {
                for (dx, dz) in [(1, 0), (-1, 1), (0, 1), (1, 1)] {
                    let (Some(nx), Some(nz)) = (x.checked_add_signed(dx), z.checked_add_signed(dz))
                    else {
                        continue;
                    };
                    if nx >= width || nz >= length {
                        continue;
                    }
                    for &a in &columns[z * width + x] {
                        for &b in &columns[nz * width + nx] {
                            let (start, end) = (nodes[a].pos, nodes[b].pos);
                            if clear(map, start, end) && clear(map, end, start) {
                                let length = cost(start, end)
                                    * if nodes[a].airborne || nodes[b].airborne {
                                        2
                                    } else {
                                        1
                                    };
                                nodes[a].edges.push((b, length));
                                nodes[b].edges.push((a, length));
                            }
                        }
                    }
                }
            }
        }
        Self(nodes)
    }

    fn waypoint(&self, map: ArenaId, start: Vec3, goal: Vec3) -> Option<Vec3> {
        let mut best = vec![u32::MAX; self.0.len()];
        let mut previous = vec![usize::MAX; self.0.len()];
        let mut queue = BinaryHeap::new();
        for (i, n) in self.0.iter().enumerate() {
            if n.pos.distance_squared(start) <= 9. * 9. && clear(map, start, n.pos) {
                let length = cost(start, n.pos);
                best[i] = length;
                queue.push(Reverse((length + cost(n.pos, goal), length, i)));
            }
        }
        while let Some(Reverse((_, length, i))) = queue.pop() {
            if length != best[i] {
                continue;
            }
            let node = &self.0[i];
            if node.pos.distance_squared(goal) < 12. * 12. && clear(map, node.pos, goal) {
                let mut next = i;
                while previous[next] != usize::MAX
                    && (self.0[next].pos.distance_squared(start) > 14. * 14.
                        || !clear(map, start, self.0[next].pos))
                {
                    next = previous[next];
                }
                return Some(self.0[next].pos);
            }
            for &(j, edge) in &node.edges {
                let alt = length + edge;
                if alt < best[j] {
                    best[j] = alt;
                    previous[j] = i;
                    queue.push(Reverse((alt + cost(self.0[j].pos, goal), alt, j)));
                }
            }
        }
        None
    }
}

// One slot per arena discriminant, the three courses included.
const SLOTS: usize = ArenaId::COUNT;
static ROUTES: [OnceLock<Routes>; SLOTS] = [const { OnceLock::new() }; SLOTS];

impl ArenaId {
    /// Prepare the approach directions off the render thread when a live match opens.
    pub fn preload_return_routes(self) {
        let grid = &ROUTES[self as usize];
        if grid.get().is_none() {
            let _ = std::thread::Builder::new()
                .name("bird-routes".into())
                .spawn(move || {
                    grid.get_or_init(|| Routes::new(self));
                });
        }
    }

    /// Look along the opening a hidden bird can approach through. The camera can
    /// use the bird's bearing immediately while the course grid is still loading.
    pub fn return_approach(self, rider: &Rider, bird: Vec3) -> Vec3 {
        if self.occluded(rider.eye(), bird + Vec3::Y)
            && let Some(grid) = ROUTES[self as usize].get()
            && let Some(at) = grid.waypoint(self, rider.pos, bird)
        {
            return at;
        }
        bird
    }
}

pub(super) fn waypoint(map: ArenaId, start: Vec3, goal: Vec3) -> Option<Vec3> {
    ROUTES[map as usize]
        .get_or_init(|| Routes::new(map))
        .waypoint(map, start, goal)
}
