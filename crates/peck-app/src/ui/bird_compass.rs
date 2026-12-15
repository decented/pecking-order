//! The bird compass: on foot, arrows round the sight that point the way to
//! birds, read like a map with straight ahead at the top.
//!
//! A thrown jockey can lose their bearings in the tumble. The big mint arrow
//! always points to their own bird. Under Any saddle, every loose bird can be
//! taken, so the nearest few get a smaller arrow each, named for whose bird it
//! is and its breed: "Jedai's Cinder Runner".
use super::*;
use glam::Vec3;

/// How many rivals' loose birds get an arrow at once.
const OTHERS: usize = 3;
/// Loose birds further away than this get no arrow.
const REACH: f32 = 90.;
/// The ring's radius round the sight, in unscaled pixels: clear of the
/// reticle's keep-out disc and the marker plates beside it.
const RING: f32 = 112.;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pointer {
    pub at: Vec3,
    pub label: String,
    pub own: bool,
}

/// The breed's name, from a bird's livery.
pub(super) fn breed(livery: u64) -> &'static str {
    crate::garage::BREEDS
        [peck_session::Appearance::unpack(livery).breed % crate::garage::BREEDS.len()]
}

/// "Jedai's Cinder Runner", or the breed alone when no rider on the field
/// wears the bird's colours, or more than one does.
pub(super) fn bird_label(
    livery: u64,
    owners: &[(u64, u64)],
    name: impl Fn(u64) -> String,
) -> String {
    let breed = breed(livery);
    let mut matches = owners.iter().filter(|(_, l)| *l == livery);
    match (matches.next(), matches.next()) {
        (Some(&(id, _)), None) => format!("{}'s {breed}", name(id)),
        _ => breed.to_owned(),
    }
}

/// The arrows to draw: the own bird first, then under Any saddle the nearest
/// loose birds of others. Nothing while mounted or down.
pub(super) fn pointers(
    s: &Snapshot,
    own_bird: Option<Vec3>,
    name: impl Fn(u64) -> String,
) -> Vec<Pointer> {
    if s.own.hp <= 0 || s.own.kit.foot_ticks == 0 || s.practice {
        return Vec::new();
    }
    let mut out: Vec<Pointer> = own_bird
        .map(|at| Pointer {
            at,
            label: "YOUR BIRD".into(),
            own: true,
        })
        .into_iter()
        .collect();
    if !s.twists.any_saddle() {
        return out;
    }
    // Who wears which colours: a bird is in its owner's.
    let owners: Vec<(u64, u64)> = s
        .others
        .iter()
        .map(|o| (o.id, o.livery))
        .chain(std::iter::once((s.id, s.own.livery)))
        .collect();
    let mut loose: Vec<(f32, &peck_session::ObjectView)> = s
        .arena
        .objects
        .iter()
        .filter(|o| o.kind == peck_session::ObjectKind::Bird && o.id != s.arena.own_bird)
        .map(|o| (peck_session::unpack(o.xyz).distance(s.own.pos), o))
        .filter(|(d, _)| *d <= REACH)
        .collect();
    loose.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.extend(loose.into_iter().take(OTHERS).map(|(_, o)| Pointer {
        at: peck_session::unpack(o.xyz),
        label: bird_label(o.livery, &owners, &name),
        own: false,
    }));
    out
}

/// Which way `to` lies on screen seen from `from` facing `yaw`: up is ahead,
/// right is to the right, as on a map turned to the view.
pub(super) fn screen_bearing(from: Vec3, yaw: i16, to: Vec3) -> Option<egui::Vec2> {
    let offset = to - from;
    let (sin, cos) = (f32::from(yaw) * std::f32::consts::PI / 32768.).sin_cos();
    let side = cos * offset.x - sin * offset.z;
    let ahead = sin * offset.x + cos * offset.z;
    let v = vec2(side, -ahead);
    (v.length_sq() > 1e-4).then(|| v.normalized())
}

/// Draw the arrows round `centre`.
pub(super) fn draw(
    painter: &egui::Painter,
    centre: Pos2,
    scale: f32,
    from: Vec3,
    yaw: i16,
    pointers: &[Pointer],
) {
    let ring = RING * scale;
    for pointer in pointers.iter().rev() {
        let Some(direction) = screen_bearing(from, yaw, pointer.at) else {
            continue;
        };
        let (tint, size, font) = if pointer.own {
            (MINT, 17. * scale, 15. * scale)
        } else {
            (ORANGE, 11. * scale, 13. * scale)
        };
        let side = vec2(-direction.y, direction.x);
        let base = centre + direction * ring;
        let tip = base + direction * size * 1.5;
        painter.add(egui::Shape::convex_polygon(
            vec![
                base - side * size,
                tip,
                base + side * size,
                base + direction * size * 0.45,
            ],
            tint,
            Stroke::new(1.5 * scale, INK),
        ));
        let distance = pointer.at.distance(from);
        let text = format!("{}  {distance:.0} m", pointer.label);
        let galley = painter.layout_no_wrap(
            text,
            fonts::new(font, FontFamily::Name("Display".into())),
            tint,
        );
        // The plate sits just past the tip, its near edge toward the arrow.
        let reach =
            (galley.size().x * direction.x.abs()).max(galley.size().y * direction.y.abs()) * 0.5;
        let middle = tip + direction * (reach + 6. * scale);
        let plate = Rect::from_center_size(middle, galley.size() + vec2(10., 4.) * scale);
        painter.rect_filled(plate, 2. * scale, INK.gamma_multiply(0.85));
        painter.galley(middle - galley.size() * 0.5, galley, tint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ahead_points_up_and_right_points_right() {
        let from = Vec3::ZERO;
        // Yaw 0 faces +Z.
        let up = screen_bearing(from, 0, Vec3::Z * 10.).unwrap();
        assert!(up.y < -0.99, "{up:?}");
        let behind = screen_bearing(from, 0, -Vec3::Z * 10.).unwrap();
        assert!(behind.y > 0.99, "{behind:?}");
        // The same sense as the world markers' bearing: +X is to one side,
        // -X to the other.
        let a = screen_bearing(from, 0, Vec3::X * 10.).unwrap();
        let b = screen_bearing(from, 0, -Vec3::X * 10.).unwrap();
        assert!(a.x * b.x < 0. && a.x.abs() > 0.99);
        assert!(screen_bearing(from, 0, from).is_none());
    }

    #[test]
    fn a_bird_is_named_for_its_one_owner_and_breed() {
        let owners = [(4, 77), (5, 78), (6, 78)];
        let name = |id: u64| format!("Rider{id}");
        let breed = breed(77);
        assert_eq!(bird_label(77, &owners, name), format!("Rider4's {breed}"));
        // Two in the same colours: the breed alone, never the wrong name.
        assert_eq!(bird_label(78, &owners, name), self::breed(78));
        assert_eq!(bird_label(79, &owners, name), self::breed(79));
    }
}
