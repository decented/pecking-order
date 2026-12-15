use std::{env, fs, path::PathBuf};
fn main() {
    for name in ["course", "red-gorge", "thornwatch"] {
        course_plan(name);
    }
    // A data arena's plan is its own footprint, stretched over the same sheet.
    for name in [
        "arenas/clover",
        "arenas/serpent",
        "arenas/quarry",
        "arenas/polder",
        "arenas/cinder",
        "arenas/coop-oval",
        "arenas/glacier",
        "arenas/flyover",
        "arenas/mesa",
    ] {
        course_plan(name);
    }
    rider_assets();
    raster_artwork("crest");
    raster_artwork("marshal-boards");
}

// The open checkout uses original club silks. Release builds can embed a separately supplied roster.
fn rider_assets() {
    use std::fmt::Write;
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap()).join("../..");
    println!("cargo:rerun-if-env-changed=PECK_RIDER_PACK");
    // The 600B council characters come from the `characters` submodule when it is checked out,
    // or from any pack that PECK_RIDER_PACK names. Without either, the build uses the club riders.
    let characters = root.join("characters");
    println!(
        "cargo:rerun-if-changed={}",
        characters.join("roster.json").display()
    );
    let pack = env::var_os("PECK_RIDER_PACK")
        .map(PathBuf::from)
        .or_else(|| {
            characters
                .join("roster.json")
                .is_file()
                .then_some(characters)
        });
    if pack.is_some() {
        println!(
            "cargo:rustc-env=PECK_COUNCIL_CREDIT=600B council characters · join.600.wtf · 600B Character Licence"
        );
    }
    let club = root.join("assets/club-rider");
    let members: Vec<serde_json::Value> = if let Some(pack) = &pack {
        let path = pack.join("roster.json");
        println!("cargo:rerun-if-changed={}", path.display());
        serde_json::from_slice(&fs::read(&path).expect("Read rider pack roster.json")).unwrap()
    } else {
        (1..=31).map(|n| serde_json::json!({"id": format!("club{n:02}"), "name":format!("Club {n:02}"),"role":"Circuit jockey"})).collect()
    };
    assert_eq!(
        members.len(),
        31,
        "Expected a full grid of 31 roster entries"
    );
    fs::write(
        out.join("roster.json"),
        serde_json::to_vec(&members).unwrap(),
    )
    .unwrap();
    let atlas = pack
        .as_ref()
        .map_or_else(|| club.join("numbers.png"), |p| p.join("portraits.jpg"));
    println!("cargo:rerun-if-changed={}", atlas.display());
    println!("cargo:rustc-env=PECK_PORTRAITS={}", atlas.display());
    let mut models = String::from("&[");
    for (i, member) in members.iter().enumerate() {
        let id = member["id"].as_str().unwrap();
        assert!(!id.is_empty() && id.bytes().all(|c| c.is_ascii_alphanumeric()));
        let path = pack.as_ref().map_or_else(
            || club.join("club.glb"),
            |p| p.join("riders").join(format!("{id}.glb")),
        );
        println!("cargo:rerun-if-changed={}", path.display());
        if i < 2 {
            println!("cargo:rustc-env=PECK_RIDER_{i}={}", path.display());
        } else {
            write!(models, "({id:?}, include_bytes!({:?}) as &[u8]),", path).unwrap();
        }
    }
    models.push(']');
    fs::write(out.join("council.rs"), models).unwrap();
}

fn raster_artwork(name: &str) {
    let path = format!("../../assets/source/{name}.svg");
    println!("cargo:rerun-if-changed={path}");
    let tree = resvg::usvg::Tree::from_data(&fs::read(path).unwrap(), &Default::default()).unwrap();
    let size = tree.size().to_int_size();
    let mut pix = resvg::tiny_skia::Pixmap::new(size.width(), size.height()).unwrap();
    resvg::render(&tree, Default::default(), &mut pix.as_mut());
    pix.save_png(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{name}.png")))
        .unwrap();
}

/// Bake a north-up course plan from the same hulls the rider can collide with.
fn course_plan(name: &str) {
    use std::fmt::Write;
    let path = format!("../../assets/runtime/{name}.json");
    println!("cargo:rerun-if-changed={path}");
    let file: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let half = file.get("spec").map(|spec| {
        let side = |i: usize| spec["half"][i].as_f64().unwrap() as f32;
        (side(0), side(1))
    });
    let hulls: Vec<serde_json::Value> = match file.get("hulls") {
        Some(hulls) => serde_json::from_value(hulls.clone()).unwrap(),
        None => serde_json::from_value(file).unwrap(),
    };
    let mut faces = Vec::new();
    for hull in hulls {
        let fill = match hull["kind"].as_str().unwrap() {
            "floor" | "canyon_floor" | "savanna_floor" | "rail" | "net" | "turf" | "salt"
            | "slate" | "polder" | "cinder" | "dirt" | "snow" | "tarmac" | "sand" => {
                continue;
            }
            // Surfaces a rider must read on the map (v69).
            "ice" => "#a8d4ee",
            "oil" => "#2a2a30",
            "mud" => "#6b5a45",
            "gravel" | "scree" => "#9a9a96",
            "puddle" | "wet_slate" => "#6f8796",
            "ash" | "sawdust" | "powder" => "#c9c2b4",
            "salt_pan" => "#e9e4d6",
            "boards_line" | "snow_line" | "tarmac_line" | "mesa_line" => "#a9c49a",
            "boards" | "snow_deck" | "concrete" | "mesa_top" => "#8fa58c",
            "boards_bank" | "boards_wall" | "snow_bank" | "snow_wall" | "tarmac_bank" => "#779781",
            "tin_roof" | "mesa_rock" | "straw" => "#b6a988",
            "turf_line" | "salt_line" | "dike_line" | "slate_top" | "cinder_line" => "#a9c49a",
            "cinder_road" => "#8fa58c",
            "cinder_bank" => "#779781",
            "flowers" | "hay" | "salt_rock" => "#b6a988",
            "salt_bank" | "dike_bank" | "slate_face" => "#779781",
            "dike" | "island" | "slate_mid" => "#8fa58c",
            "granite" | "mill_stone" | "brick" | "steel" => "#b6a988",
            "oval" => "#52695f",
            "bank" | "dune" | "launch" | "turf_bank" => "#779781",
            "turf_mound" => "#8fa58c",
            "walkway" | "shale" | "deck" => "#9aaa92",
            "tin" | "enamel" | "timber" => "#b6a988",
            _ => "#68726a",
        };
        let vertices: Vec<[f32; 3]> = serde_json::from_value(hull["vertices"].clone()).unwrap();
        let triangles: Vec<[usize; 3]> = serde_json::from_value(hull["triangles"].clone()).unwrap();
        for tri in triangles {
            let [a, b, c] = tri.map(|i| vertices[i]);
            let ny = (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2]);
            if ny > 0.01 {
                faces.push(((a[1] + b[1] + c[1]) / 3., fill, [a, b, c]));
            }
        }
    }
    faces.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut svg = match half {
        // The same two-metre border round the footprint, filling the sheet.
        Some((hx, hz)) => {
            let (w, h) = (hx * 2. + 4., hz * 2. + 4.);
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" width="280" height="444" preserveAspectRatio="none" viewBox="{} {} {w} {h}"><rect x="{}" y="{}" width="{}" height="{}" fill="#293d3b" stroke="#607871" stroke-width="1.6"/>"##,
                -w / 2.,
                -h / 2.,
                -hx,
                -hz,
                hx * 2.,
                hz * 2.
            )
        }
        None => String::from(
            r##"<svg xmlns="http://www.w3.org/2000/svg" width="280" height="444" viewBox="-70 -111 140 222"><rect x="-68" y="-109" width="136" height="218" fill="#293d3b" stroke="#607871" stroke-width="1"/>"##,
        ),
    };
    for (_, fill, [a, b, c]) in faces {
        write!(svg,r#"<path d="M{:.2} {:.2}L{:.2} {:.2}L{:.2} {:.2}Z" fill="{fill}" stroke="{fill}" stroke-width=".18"/>"#,a[0],-a[2],b[0],-b[2],c[0],-c[2]).unwrap();
    }
    svg.push_str("</svg>");
    let tree = resvg::usvg::Tree::from_data(svg.as_bytes(), &Default::default()).unwrap();
    let mut pix = resvg::tiny_skia::Pixmap::new(280, 444).unwrap();
    resvg::render(&tree, Default::default(), &mut pix.as_mut());
    let name = name.rsplit('/').next().unwrap();
    pix.save_png(PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{name}-plan.png")))
        .unwrap();
}
