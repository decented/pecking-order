use glam::Vec3;
pub const HALF_WIDTH: f32 = 68.;
pub const HALF_LENGTH: f32 = 109.;
pub struct Hull {
    pub min: Vec3,
    pub max: Vec3,
    pub name: &'static str,
    pub kind: &'static str,
    pub planes: &'static [[f32; 4]],
    /// The height of a flat top plane for a hull with no face looking
    /// straight up. Movement meets it from [`crate::HULL_BEVEL_VERSION`].
    pub bevel: Option<f32>,
    pub vertices: &'static [Vec3],
    pub triangles: &'static [[usize; 3]],
}
include!(concat!(env!("OUT_DIR"), "/course.rs"));
/// Which hulls stand over each square of an arena, one bit a hull.
struct Grid {
    low: (f32, f32),
    cols: usize,
    rows: usize,
    cells: Vec<Near>,
}
type Near = [u64; Grid::WORDS];
impl Grid {
    const WORDS: usize = 16;
    const CELL: f32 = 16.;
    /// A sweep over more squares than this looks at every hull.
    const MOST: usize = 12;
    fn new(hulls: &[Hull]) -> Option<Self> {
        if hulls.is_empty() || hulls.len() > Self::WORDS * 64 {
            return None;
        }
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for hull in hulls {
            low = low.min(hull.min);
            high = high.max(hull.max);
        }
        let count = |span: f32| ((span / Self::CELL).ceil() as usize).clamp(1, 64);
        let mut grid = Self {
            low: (low.x, low.z),
            cols: count(high.x - low.x),
            rows: count(high.z - low.z),
            cells: Vec::new(),
        };
        grid.cells = vec![[0; Self::WORDS]; grid.cols * grid.rows];
        for (index, hull) in hulls.iter().enumerate() {
            let (xs, zs) = grid.span(hull.min, hull.max);
            for z in zs {
                for x in xs.clone() {
                    grid.cells[z * grid.cols + x][index / 64] |= 1 << (index % 64);
                }
            }
        }
        Some(grid)
    }
    /// The columns and rows a box touches; one outside the grid counts
    /// as on its edge.
    fn span(
        &self,
        low: Vec3,
        high: Vec3,
    ) -> (
        std::ops::RangeInclusive<usize>,
        std::ops::RangeInclusive<usize>,
    ) {
        let cell = |at: f32, from: f32, count: usize| {
            (((at - from) / Self::CELL).floor().max(0.) as usize).min(count - 1)
        };
        (
            cell(low.x, self.low.0, self.cols)..=cell(high.x, self.low.0, self.cols),
            cell(low.z, self.low.1, self.rows)..=cell(high.z, self.low.1, self.rows),
        )
    }
    /// Every hull that could touch a box, or `None` for a box too wide to
    /// be worth narrowing.
    fn near(&self, low: Vec3, high: Vec3) -> Option<Near> {
        let (xs, zs) = self.span(low, high);
        if xs.clone().count() * zs.clone().count() > Self::MOST {
            return None;
        }
        let mut near = [0; Self::WORDS];
        for z in zs {
            for x in xs.clone() {
                for (all, here) in near.iter_mut().zip(&self.cells[z * self.cols + x]) {
                    *all |= here;
                }
            }
        }
        Some(near)
    }
}
/// Sweep a vertical capsule whose origin is the bottom of its feet. Clip its
/// segment against the outward planes expanded by the capsule support radius.
pub fn trace(origin: Vec3, delta: Vec3, radius: f32, height: f32) -> Option<(f32, Vec3)> {
    crate::ArenaId::Coop.trace(origin, delta, radius, height)
}
pub fn occluded(from: Vec3, to: Vec3) -> bool {
    crate::ArenaId::Coop.occluded(from, to)
}
impl crate::ArenaId {
    pub fn trace(self, origin: Vec3, delta: Vec3, radius: f32, height: f32) -> Option<(f32, Vec3)> {
        self.first_hull(origin, delta, radius, height)
            .map(|(t, n, _)| (t, n))
    }
    /// [`Self::trace`], meeting the top bevels too when `bevel` is set.
    pub fn sweep(
        self,
        bevel: bool,
        origin: Vec3,
        delta: Vec3,
        radius: f32,
        height: f32,
    ) -> Option<(f32, Vec3)> {
        self.first_hull_with(bevel, origin, delta, radius, height)
            .map(|(t, n, _)| (t, n))
    }
    pub(crate) fn first_hull(
        self,
        origin: Vec3,
        delta: Vec3,
        radius: f32,
        height: f32,
    ) -> Option<(f32, Vec3, &'static Hull)> {
        self.first_hull_with(false, origin, delta, radius, height)
    }
    fn first_hull_with(
        self,
        bevel: bool,
        origin: Vec3,
        delta: Vec3,
        radius: f32,
        height: f32,
    ) -> Option<(f32, Vec3, &'static Hull)> {
        let mut closest = None;
        let end = origin + delta;
        let margin = Vec3::splat(radius + 0.002);
        let low = origin.min(end) - margin;
        let high = origin.max(end) + margin + Vec3::Y * height;
        // A data arena has several hundred hulls: visit only those in the
        // squares the sweep crosses, still in index order.
        let near = self.grid().and_then(|grid| grid.near(low, high));
        let hulls = self.hulls();
        let mut word = 0;
        let mut bits = near.map_or(0, |near| near[0]);
        let mut next = 0;
        loop {
            let solid = if let Some(near) = &near {
                while bits == 0 && word + 1 < near.len() {
                    word += 1;
                    bits = near[word];
                }
                if bits == 0 {
                    break;
                }
                let index = word * 64 + bits.trailing_zeros() as usize;
                bits &= bits - 1;
                &hulls[index]
            } else {
                let Some(solid) = hulls.get(next) else { break };
                next += 1;
                solid
            };
            if low.cmpgt(solid.max).any() || high.cmplt(solid.min).any() {
                continue;
            }
            let mut enter = -1.0f32;
            let mut leave = 1.0f32;
            let mut normal = Vec3::ZERO;
            for [x, y, z, d] in planes(solid, bevel) {
                let n = Vec3::new(x, y, z);
                let support = radius - y * if y >= 0. { radius } else { height - radius };
                let dist = n.dot(origin) - d - support;
                let dot = n.dot(delta);
                if dot.abs() < 0.000001 {
                    if dist > 0.00001 {
                        leave = -2.;
                        break;
                    }
                } else {
                    let t = if dist.abs() < 0.00002 {
                        0.
                    } else {
                        -dist / dot
                    };
                    if dot < 0. && t > enter {
                        enter = t;
                        normal = n;
                    }
                    if dot > 0. {
                        leave = leave.min(t);
                    }
                    if enter > leave {
                        break;
                    }
                }
            }
            if enter >= -0.0001
                && enter <= leave
                && enter <= 1.
                && closest.is_none_or(|(t, _, _)| enter < t)
            {
                closest = Some((enter.max(0.), normal, solid));
            }
        }
        closest
    }
    /// The squares of a data arena and the hulls over each.
    fn grid(self) -> Option<&'static Grid> {
        static GRIDS: [std::sync::OnceLock<Option<Grid>>; crate::ArenaId::COUNT] =
            [const { std::sync::OnceLock::new() }; crate::ArenaId::COUNT];
        self.spec()?;
        GRIDS[self as usize]
            .get_or_init(|| Grid::new(self.hulls()))
            .as_ref()
    }
    pub fn on_surf_bank(self, pos: Vec3) -> bool {
        self.trace(pos, Vec3::NEG_Y * 0.24, crate::RADIUS, crate::HEIGHT)
            .is_some_and(|(_, n)| n.y > 0.49 && n.y < 0.65)
    }
    pub fn can_mount(self, rider: &crate::Rider, bird: Vec3) -> bool {
        bird.distance_squared(rider.pos) < 5. && !self.occluded(rider.eye(), bird + Vec3::Y)
    }
    pub fn occluded(self, from: Vec3, to: Vec3) -> bool {
        self.trace(from, to - from, 0., 0.).is_some()
    }

    /// At a corner two planes can be reached at the same instant. Roundoff in the
    /// first slide can put the capsule just inside the other hull. Recover using
    /// the least penetrating face before the next sweep starts.
    pub fn separate(self, pos: &mut Vec3, velocity: &mut Vec3, radius: f32, height: f32) {
        self.separate_with(false, pos, velocity, radius, height);
    }
    /// [`Self::separate`], meeting the top bevels too when `bevel` is set.
    pub fn separate_with(
        self,
        bevel: bool,
        pos: &mut Vec3,
        velocity: &mut Vec3,
        radius: f32,
        height: f32,
    ) {
        for _ in 0..4 {
            let mut repaired = false;
            for hull in self.hulls() {
                let margin = Vec3::splat(radius + 0.002);
                if (*pos - margin).cmpgt(hull.max).any()
                    || (*pos + margin + Vec3::Y * height).cmplt(hull.min).any()
                {
                    continue;
                }
                let mut face = Vec3::ZERO;
                let mut gap = f32::NEG_INFINITY;
                for [x, y, z, d] in planes(hull, bevel) {
                    let n = Vec3::new(x, y, z);
                    let support = radius - y * if y >= 0. { radius } else { height - radius };
                    let signed = n.dot(*pos) - d - support;
                    if signed >= 0. {
                        gap = signed;
                        break;
                    }
                    if signed > gap {
                        gap = signed;
                        face = n;
                    }
                }
                if gap < 0. {
                    *pos += face * (0.001 - gap);
                    *velocity -= face * velocity.dot(face).min(0.);
                    repaired = true;
                }
            }
            if !repaired {
                break;
            }
        }
    }
}

/// A hull's faces, then its top bevel when `bevel` is set and it has one.
fn planes(hull: &Hull, bevel: bool) -> impl Iterator<Item = [f32; 4]> + '_ {
    let top = hull.bevel.filter(|_| bevel).map(|top| [0., 1., 0., top]);
    hull.planes.iter().copied().chain(top)
}
