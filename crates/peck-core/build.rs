mod coop_xl;
use serde_json::Value;
use std::{env, fs, path::PathBuf};
fn floats(list: &Value) -> String {
    list.as_array()
        .unwrap()
        .iter()
        .map(|v| format!("{:?}", v.as_f64().unwrap() as f32))
        .collect::<Vec<_>>()
        .join(",")
}
fn main() {
    let mut output = String::new();
    for (file, symbol) in [
        ("course", "COURSE"),
        ("course", "COOP_XL"),
        ("red-gorge", "GORGE"),
        ("thornwatch", "OUTPOST"),
        ("gallery", "GALLERY"),
        ("gorge", "GORGE_RUN"),
        ("narrows", "NARROWS_RUN"),
    ] {
        let path = format!("../../assets/runtime/{file}.json");
        println!("cargo:rerun-if-changed={path}");
        let mut data: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        if symbol == "COOP_XL" {
            expand_coop(&mut data);
        }
        hulls(&mut output, symbol, &data);
    }
    // Arenas built wholly from data: their hulls and their spec.
    let folder = "../../assets/runtime/arenas";
    println!("cargo:rerun-if-changed={folder}");
    let mut files: Vec<_> = fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let mut specs = String::new();
    for path in files {
        println!("cargo:rerun-if-changed={}", path.display());
        let file: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        let spec = &file["spec"];
        let symbol = spec["slug"]
            .as_str()
            .unwrap()
            .replace('-', "_")
            .to_uppercase();
        hulls(&mut output, &symbol, file["hulls"].as_array().unwrap());
        let points = |key: &str| {
            spec[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| format!("[{}]", floats(p)))
                .collect::<Vec<_>>()
                .join(",")
        };
        let vectors = |key: &str| {
            spec[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|p| format!("Vec3::from_array([{}])", floats(p)))
                .collect::<Vec<_>>()
                .join(",")
        };
        let starts = spec["starts"]
            .as_array()
            .unwrap()
            .iter()
            .map(|s| {
                let f = |i: usize| s[i].as_f64().unwrap() as f32;
                format!(
                    "Start{{at:Vec3::from_array([{:?},{:?},{:?}]),yaw:{:?}}}",
                    f(0),
                    f(1),
                    f(2),
                    f(3)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let rounds = spec["rounds"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let f = |i: usize| r[i].as_f64().unwrap() as f32;
                format!(
                    "Round{{centre:Vec3::from_array([{:?},0.,{:?}]),radius:{:?}}}",
                    f(0),
                    f(1),
                    f(2)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let ramps = spec["ramps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| {
                let f = |i: usize| r[i].as_f64().unwrap() as f32;
                format!(
                    "Ramp{{foot:Vec3::from_array([{:?},{:?},{:?}]),top:Vec3::from_array([{:?},{:?},{:?}]),half:{:?}}}",
                    f(0),
                    f(1),
                    f(2),
                    f(3),
                    f(4),
                    f(5),
                    f(6)
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        let lanes = spec["lanes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|lane| {
                let points = lane
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| format!("Vec3::from_array([{}])", floats(p)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("&[{points}]")
            })
            .collect::<Vec<_>>()
            .join(",");
        let roads = spec["roads"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|road| {
                        let points = road
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|p| format!("Vec3::from_array([{}])", floats(p)))
                            .collect::<Vec<_>>()
                            .join(",");
                        format!("&[{points}]")
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        let v3 = |p: &Value| format!("Vec3::from_array([{}])", floats(p));
        let num = |v: &Value| format!("{:?}", v.as_f64().unwrap() as f32);
        let movers = spec["movers"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|m| {
                        let kind = match m["kind"].as_str().unwrap() {
                            "boulder" => "Boulder",
                            "log" => "Log",
                            "gate" => "Gate",
                            "sail" => "Sail",
                            "snowball" => "Snowball",
                            "wrecking_ball" => "WreckingBall",
                            other => panic!("unknown mover kind {other}"),
                        };
                        let s = &m["shape"];
                        let shape = match s[0].as_str().unwrap() {
                            "sphere" => format!("Shape::Sphere{{radius:{}}}", num(&s[1])),
                            "cylinder" => format!(
                                "Shape::Cylinder{{radius:{},height:{}}}",
                                num(&s[1]),
                                num(&s[2])
                            ),
                            "block" => format!("Shape::Block{{half:{}}}", v3(&s[1])),
                            other => panic!("unknown mover shape {other}"),
                        };
                        let p = &m["path"];
                        let path = match p[0].as_str().unwrap() {
                            "slide" => format!(
                                "Path::Slide{{a:{},b:{},travel:{},dwell_a:{},dwell_b:{}}}",
                                v3(&p[1]),
                                v3(&p[2]),
                                p[3],
                                p[4],
                                p[5]
                            ),
                            "orbit" => format!(
                                "Path::Orbit{{centre:{},radius:{},period:{}}}",
                                v3(&p[1]),
                                num(&p[2]),
                                p[3]
                            ),
                            "spin" => format!(
                                "Path::Spin{{pivot:{},arm:{},period:{}}}",
                                v3(&p[1]),
                                num(&p[2]),
                                p[3]
                            ),
                            "swing" => format!(
                                "Path::Swing{{pivot:{},length:{},reach:{},heading:{},period:{}}}",
                                v3(&p[1]),
                                num(&p[2]),
                                num(&p[3]),
                                num(&p[4]),
                                p[5]
                            ),
                            other => panic!("unknown mover path {other}"),
                        };
                        format!(
                            "Mover{{kind:MoverKind::{kind},shape:{shape},path:{path},phase:{},yaw:{}}}",
                            m["phase"],
                            num(&m["yaw"])
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        // Lifts (v69): pads that throw a rider up, and the plume they glide in.
        let lifts = spec["lifts"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|l| {
                        let kind = match l["kind"].as_str().unwrap() {
                            "blower" => "Blower",
                            "geyser" => "Geyser",
                            "thermal" => "Thermal",
                            "fan" => "Fan",
                            other => panic!("unknown lift kind {other}"),
                        };
                        let to = l["to"]
                            .as_array()
                            .map(|t| t.iter().map(v3).collect::<Vec<_>>().join(","))
                            .unwrap_or_default();
                        format!(
                            "Lift{{kind:LiftKind::{kind},at:{},radius:{},launch:{},plume:({},{}),period:{},on:{},phase:{},to:&[{to}]}}",
                            v3(&l["at"]),
                            num(&l["radius"]),
                            num(&l["launch"]),
                            num(&l["plume"][0]),
                            num(&l["plume"][1]),
                            l["cycle"][0],
                            l["cycle"][1],
                            l["cycle"][2],
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        // Surface zones (v69): flat polygons whose ground drives differently.
        // They change no hull, so an older recording of the arena still plays.
        let patches = spec["surfaces"]
            .as_array()
            .map(|list| {
                list.iter()
                    .map(|z| {
                        let surface = match z["kind"].as_str().unwrap() {
                            "boards" | "tin" => "Boards",
                            "salt_pan" | "clay_pan" => "Hardpan",
                            "gravel" | "scree" => "Gravel",
                            "sand" | "ash" | "powder" | "sawdust" => "Soft",
                            "mud" => "Mud",
                            "puddle" | "wet_slate" => "Wet",
                            "ice" | "oil" => "Slick",
                            other => panic!("unknown surface kind {other}"),
                        };
                        let corners = z["poly"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .map(|p| format!("({:?},{:?})", p[0].as_f64().unwrap() as f32, p[1].as_f64().unwrap() as f32))
                            .collect::<Vec<_>>()
                            .join(",");
                        format!(
                            "Patch{{kind:{},surface:Surface::{surface},corners:&[{corners}],low:{},high:{}}}",
                            z["kind"],
                            num(&z["y"][0]),
                            num(&z["y"][1]),
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .unwrap_or_default();
        specs += &format!(
            "pub const {symbol}_HALF: (f32, f32) = ({:?}, {:?});\n\
             pub static {symbol}: ArenaSpec = ArenaSpec{{slug:{},title:{},brief:{},description:{},\
             half:{symbol}_HALF,pads:crate::maps::layout([{}]),\
             signs:[{}],starts:[{starts}],cake:[{}],crates:&[{}],rounds:&[{rounds}],ramps:&[{ramps}],lanes:&[{lanes}],roads:&[{roads}],movers:&[{movers}],lifts:&[{lifts}],patches:&[{patches}]}};\n",
            spec["half"][0].as_f64().unwrap() as f32,
            spec["half"][1].as_f64().unwrap() as f32,
            spec["slug"],
            spec["title"],
            spec["brief"],
            spec["description"],
            points("pads"),
            vectors("signs"),
            vectors("cake"),
            vectors("crates"),
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("course.rs"), output).unwrap();
    fs::write(out.join("arenas.rs"), specs).unwrap();
}

/// One arena's hulls as a static slice.
fn hulls(output: &mut String, symbol: &str, data: &[Value]) {
    output.push_str(&format!(
        "#[allow(clippy::approx_constant)]\npub static {symbol}: &[Hull] = &[\n"
    ));
    for (index, h) in data.iter().enumerate() {
        let planes = h["planes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| format!("[{}]", floats(p)))
            .collect::<Vec<_>>()
            .join(",");
        let vertices = h["vertices"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| format!("Vec3::from_array([{}])", floats(p)))
            .collect::<Vec<_>>()
            .join(",");
        let bounds = |minimum: bool| {
            std::array::from_fn::<f32, 3, _>(|axis| {
                h["vertices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| v[axis].as_f64().unwrap() as f32)
                    .reduce(if minimum { f32::min } else { f32::max })
                    .unwrap()
            })
        };
        let (lo, hi) = (bounds(true), bounds(false));
        let bevel = match seam_top(data, index) {
            Some(top) => format!("Some({top:?})"),
            None => "None".to_string(),
        };
        *output += &format!(
            "Hull{{min:Vec3::from_array({lo:?}),max:Vec3::from_array({hi:?}),name:{},kind:{},planes:&[{planes}],bevel:{bevel},vertices:&[{vertices}],triangles:&{}}},\n",
            h["name"], h["kind"], h["triangles"]
        );
    }
    *output += "];";
}

/// The flat top bevel a hull meets a rider with from rules v73 (see
/// `HULL_BEVEL_VERSION`): at its highest vertex, for a hull with no face
/// looking straight up whose top edge meets a walkable neighbour at the same
/// height. There, pushed out by the rider's shape, its side face stood as a
/// low wall across the seam. A free-standing crest keeps its old shape.
fn seam_top(data: &[Value], index: usize) -> Option<f32> {
    type Plane = [f64; 4];
    let planes = |h: &Value| -> Vec<Plane> { serde_json::from_value(h["planes"].clone()).unwrap() };
    let bounds = |h: &Value| {
        let vertices: Vec<[f64; 3]> = serde_json::from_value(h["vertices"].clone()).unwrap();
        let lo = std::array::from_fn::<f64, 3, _>(|a| {
            vertices.iter().map(|v| v[a]).fold(f64::MAX, f64::min)
        });
        let hi = std::array::from_fn::<f64, 3, _>(|a| {
            vertices.iter().map(|v| v[a]).fold(f64::MIN, f64::max)
        });
        (lo, hi)
    };
    const TOUCH: f64 = 0.1;
    const LEVEL: f64 = 0.05;
    let hull = &data[index];
    let flat_top = planes(hull)
        .iter()
        .any(|n| n[1] > 0.9999 && n[0].abs() < 0.0001 && n[2].abs() < 0.0001);
    if flat_top {
        return None;
    }
    let (_, hi) = bounds(hull);
    let top = hi[1];
    let vertices: Vec<[f64; 3]> = serde_json::from_value(hull["vertices"].clone()).unwrap();
    // Each side face whose top edge runs level at the hull's top, and that
    // edge's ends.
    let edges = planes(hull).into_iter().filter_map(|n| {
        let ends: Vec<_> = vertices
            .iter()
            .filter(|v| {
                (n[0] * v[0] + n[1] * v[1] + n[2] * v[2] - n[3]).abs() < 0.001
                    && (v[1] - top).abs() <= LEVEL
            })
            .copied()
            .collect();
        let long = ends.iter().any(|a| {
            ends.iter()
                .any(|b| (a[0] - b[0]).hypot(a[2] - b[2]) > TOUCH)
        });
        (n[1] <= 0.68 && long).then_some((n, ends))
    });
    let edges: Vec<_> = edges.collect();
    // A walkable face across that edge, level with it along its length.
    let seam = edges.iter().any(|(face, ends)| {
        data.iter().enumerate().any(|(other, h)| {
            if other == index {
                return false;
            }
            let (olo, ohi) = bounds(h);
            let centre = [0, 1, 2].map(|a| (olo[a] + ohi[a]) / 2.);
            let across = face[0] * centre[0] + face[1] * centre[1] + face[2] * centre[2] > face[3];
            let near = ends.iter().all(|v| {
                v[0] >= olo[0] - TOUCH
                    && v[0] <= ohi[0] + TOUCH
                    && v[2] >= olo[2] - TOUCH
                    && v[2] <= ohi[2] + TOUCH
            });
            across
                && near
                && planes(h).iter().filter(|n| n[1] > 0.68).any(|n| {
                    ends.iter()
                        .all(|v| ((n[3] - n[0] * v[0] - n[2] * v[2]) / n[1] - top).abs() <= LEVEL)
                })
        })
    });
    seam.then_some(top as f32)
}

// Use the authored loading ramp, including its capsule bevel planes. Turn it
// a quarter turn to meet each roof from midfield, then expand the whole arena.
fn expand_coop(data: &mut Vec<Value>) {
    let template = data
        .iter()
        .find(|h| h["name"] == "PIT_LoadingRamp_1")
        .unwrap()
        .clone();
    for side in [-1, 1] {
        let mut ramp = template.clone();
        ramp["name"] = format!("RAMP_PitSpur_{side}").into();
        let sign = f64::from(side);
        let (center, width) = coop_xl::pit_spur(side > 0);
        let scale = f64::from(width) / 8.;
        let offset = f64::from(center.abs()) - 59. * scale;
        for v in ramp["vertices"].as_array_mut().unwrap() {
            let (x, z) = (v[0].as_f64().unwrap(), v[2].as_f64().unwrap());
            v[0] = (sign * (z * scale + offset)).into();
            v[2] = (sign * (76. - x)).into();
        }
        for p in ramp["planes"].as_array_mut().unwrap() {
            let (x, z, d) = (
                p[0].as_f64().unwrap(),
                p[2].as_f64().unwrap(),
                p[3].as_f64().unwrap(),
            );
            p[0] = (sign * z / scale).into();
            p[2] = (-sign * x).into();
            p[3] = (d + offset * z / scale - 76. * x).into();
        }
        data.push(ramp);
    }
    let sx = f64::from(coop_xl::WIDTH_FACTOR);
    let sz = f64::from(coop_xl::LENGTH_FACTOR);
    for hull in data {
        for v in hull["vertices"].as_array_mut().unwrap() {
            v[0] = (v[0].as_f64().unwrap() * sx).into();
            v[2] = (v[2].as_f64().unwrap() * sz).into();
        }
        // Inverse transpose, then normalize both the normal and its offset.
        for plane in hull["planes"].as_array_mut().unwrap() {
            let [x, y, z, d]: [f64; 4] = serde_json::from_value(plane.clone()).unwrap();
            let (x, z) = (x / sx, z / sz);
            let length = (x * x + y * y + z * z).sqrt();
            *plane = serde_json::json!([x / length, y / length, z / length, d / length]);
        }
    }
}
