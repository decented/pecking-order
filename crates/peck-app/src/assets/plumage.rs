//! Breed markings on the authored feather cards, applied once at load time.
//! Keep the skin, fit, eyes, saddle anchors and selectable coat untouched.
use character_render::CharacterAsset;
use glam::Vec3;

#[derive(Clone, Copy)]
enum Crest {
    Pennant,
    Sickle,
    Spines,
}

pub(super) fn finish(bird: &mut CharacterAsset, doc: &gltf::Gltf) {
    // The crest names identify the three source meshes in both levels of
    // detail. Leave unknown birds alone, even if they use the same material.
    let Some(crest) = doc.meshes().find_map(|mesh| match mesh.name()? {
        "Copper pennant" => Some(Crest::Pennant),
        "Sickle crest" => Some(Crest::Sickle),
        "Spine fan" => Some(Crest::Spines),
        _ => None,
    }) else {
        return;
    };
    let Some(skin) = doc.skins().next() else {
        return;
    };
    let tail: Vec<_> = skin
        .joints()
        .map(|joint| joint.name().is_some_and(|n| n.starts_with("tail_")))
        .collect();
    let mut visited = vec![false; bird.vertices.len()];
    for prim in &bird.prims {
        if bird.materials[prim.material].name.as_deref() != Some("plume") {
            continue;
        }
        let crown = match bird.parts[prim.part].name.as_str() {
            "Copper Kite plumage" => false,
            "crown_plumes" => true,
            _ => continue,
        };
        for &index in &bird.indices[prim.first as usize..(prim.first + prim.count) as usize] {
            let i = index as usize;
            if std::mem::replace(&mut visited[i], true) {
                continue;
            }
            let v = &mut bird.vertices[i];
            // Each feather runs from v=1 at the root to v=0 at its tip.
            let reach = (1. - v.uv[1]).clamp(0., 1.);
            if crown {
                match crest {
                    Crest::Pennant => {}
                    Crest::Sickle => {
                        v.pos[1] += 0.055 * reach;
                        v.pos[2] -= 0.145 * reach;
                    }
                    Crest::Spines => {
                        v.pos[0] *= 1. + 0.34 * reach;
                        v.pos[1] += 0.065 * reach;
                    }
                }
                continue;
            }
            if tail.get(usize::from(v.joints[0])) == Some(&true) {
                match crest {
                    Crest::Pennant => {}
                    Crest::Sickle => {
                        v.pos[1] += 0.07 * reach;
                        v.pos[2] -= 0.14 * reach;
                    }
                    Crest::Spines => {
                        v.pos[0] *= 1. + 0.18 * reach;
                        v.pos[2] += 0.07 * reach;
                    }
                }
            }
            // Preserve detail in the sunlit whites. A broad band survives
            // the coarser distant mesh and remains legible on a custom coat.
            let tint = match crest {
                Crest::Pennant => Vec3::new(0.84, 0.78, 0.68),
                Crest::Sickle => {
                    let band = (1. - (reach - 0.71).abs() / 0.31).clamp(0., 1.);
                    Vec3::new(0.71, 0.87, 0.94).lerp(Vec3::new(0.025, 0.19, 0.26), band)
                }
                Crest::Spines => {
                    let edge = ((reach - 0.65) / 0.27).clamp(0., 1.);
                    Vec3::new(0.13, 0.08, 0.10).lerp(Vec3::new(0.96, 0.32, 0.055), edge)
                }
            };
            for (c, t) in v.color.iter_mut().zip(tint.to_array()) {
                *c *= t;
            }
        }
    }
}
