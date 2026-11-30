use peck_session::*;

#[test]
fn every_arena_has_clear_spawns_and_supported_power_weapon() {
    for map in ArenaId::ALL {
        for id in 1..=16 {
            let p = Rider::spawn_for(map, id, 0).pos;
            assert!(
                map.trace(p + Vec3::Y * 0.1, Vec3::NEG_Y * 0.5, 0., 0.)
                    .is_some(),
                "unsupported spawn {map:?} {id}"
            );
            let mut resolved = p;
            let mut velocity = Vec3::ZERO;
            map.separate(
                &mut resolved,
                &mut velocity,
                movement::RADIUS,
                movement::HEIGHT,
            );
            assert!(
                resolved.distance(p) < 0.08,
                "{map:?} spawn {id} at {p:?} resolved to {resolved:?}"
            );
        }
        for &(kind, pad) in map.pads() {
            let p = pad + Vec3::Y * 0.2;
            assert!(
                map.trace(p, -Vec3::Y * 0.6, 0., 0.).is_some(),
                "{map:?} {kind:?} floats at {pad:?}"
            );
            let mut resolved = p;
            let mut velocity = Vec3::ZERO;
            map.separate(
                &mut resolved,
                &mut velocity,
                movement::RADIUS,
                movement::HEIGHT,
            );
            assert!(
                resolved.distance(p) < 0.08,
                "{map:?} {kind:?} inside geometry at {pad:?}"
            );
        }
    }
}

#[test]
fn arena_selection_survives_snapshot_and_replay() {
    for map in ArenaId::ALL {
        let dir = std::env::temp_dir().join(format!("peck-arena-{map:?}-{}", std::process::id()));
        let mut run = Runner::new(
            &dir,
            Rules {
                map,
                bots: 4,
                ..Default::default()
            },
            911,
        )
        .unwrap();
        run.events.push(Action::Join(1));
        let mut client = ClientView::default();
        for _ in 0..144 {
            for c in run.step().unwrap() {
                if let authority::Command::Send { bytes, .. } = c {
                    client.receive(&bytes);
                }
            }
        }
        assert_eq!(client.latest.unwrap().arena.map, map);
        run.flush().unwrap();
        assert_eq!(replay(&run.path).unwrap(), 144);
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn coop_upper_and_pit_roof_circuits_are_continuous() {
    let check = |x: f32, y: f32, z: f32| {
        let p = Vec3::new(x, y + 0.3, z);
        assert!(
            ArenaId::Coop.trace(p, Vec3::NEG_Y * 0.6, 0., 0.).is_some(),
            "gap at {p:?}"
        );
    };
    for (radius, depth, south, north, height) in
        [(31., 51., -10., 10., 10.06), (13., 13., 56., 64., 4.25)]
    {
        for side in [-1., 1.] {
            for i in 0..=100 {
                let t = i as f32 / 100.;
                check(side * radius, height, south + (north - south) * t);
                let a = t * std::f32::consts::PI;
                check(
                    radius * a.cos(),
                    height,
                    if side > 0. {
                        north + depth * a.sin()
                    } else {
                        south - depth * a.sin()
                    },
                );
            }
        }
    }
}

#[test]
fn coop_oval_has_reachable_trackside_cover() {
    let screens: Vec<_> = ArenaId::Coop
        .hulls()
        .iter()
        .filter(|h| h.name.starts_with("COOP_Screen") || h.name.starts_with("COOP_BendScreen"))
        .collect();
    let near_cover = |x: f32, z: f32| {
        let pos = Vec3::new(x, 1.6, z);
        let distance = screens
            .iter()
            .map(|h| pos.distance(pos.clamp(h.min, h.max)))
            .fold(f32::INFINITY, f32::min);
        assert!(
            distance < 25.,
            "no screen within 25 m at {pos:?} (nearest {distance})"
        );
    };
    for i in 0..=120 {
        let t = i as f32 / 120.;
        let a = std::f32::consts::PI * t;
        for side in [-1., 1.] {
            near_cover(side * 54., -43. + 86. * t);
            near_cover(54. * a.cos(), side * (43. + 54. * a.sin()));
        }
    }
}
