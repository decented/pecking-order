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
        ("red-gorge", "GORGE"),
        ("thornwatch", "OUTPOST"),
        ("gallery", "GALLERY"),
        ("gorge", "GORGE_RUN"),
        ("narrows", "NARROWS_RUN"),
    ] {
        let path = format!("../../assets/runtime/{file}.json");
        println!("cargo:rerun-if-changed={path}");
        let data: Vec<Value> = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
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
