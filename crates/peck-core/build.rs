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
        output.push_str(&format!(
            "#[allow(clippy::approx_constant)]\npub static {symbol}: &[Hull] = &[\n"
        ));
        for h in &data {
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
            output += &format!(
                "Hull{{min:Vec3::from_array({lo:?}),max:Vec3::from_array({hi:?}),name:{},kind:{},planes:&[{planes}],vertices:&[{vertices}],triangles:&{}}},\n",
                h["name"], h["kind"], h["triangles"]
            );
        }
        output += "];";
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("course.rs"),
        output,
    )
    .unwrap();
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
