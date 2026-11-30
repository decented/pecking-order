//! Race programme swatches. The sRGB chips and the render material share the same source.
use peck_session::Appearance;
use std::sync::LazyLock;

#[derive(serde::Deserialize)]
pub struct CouncilMember {
    pub name: String,
    pub role: String,
}
pub static COUNCIL: LazyLock<Vec<CouncilMember>> = LazyLock::new(|| {
    let members: Vec<_> =
        serde_json::from_str(include_str!(concat!(env!("OUT_DIR"), "/roster.json"))).unwrap();
    assert_eq!(members.len(), peck_session::RIDERS);
    members
});
pub const BREEDS: [&str; 3] = ["Copper Kite", "Salt Heron", "Cinder Runner"];
pub const BREED_COATS: [[u8; 3]; 3] = [[147, 99, 72], [89, 189, 191], [216, 149, 115]];
pub const COATS: [(&str, [u8; 3]); 7] = [
    ("Breed colours", BREED_COATS[0]),
    ("Ivory", [232, 219, 187]),
    ("Kingfisher", [43, 161, 169]),
    ("Oxblood", [158, 51, 57]),
    ("Midnight", [51, 64, 98]),
    ("Saffron", [222, 159, 53]),
    ("Heather", [152, 110, 161]),
];
pub const TACK: [(&str, [u8; 3]); 6] = [
    ("Saddle leather", [133, 81, 56]),
    ("Racing red", [224, 73, 54]),
    ("Sea glass", [116, 202, 170]),
    ("Bone", [244, 225, 179]),
    ("Cobalt", [64, 117, 203]),
    ("Black", [48, 49, 46]),
];
fn linear(rgb: [u8; 3]) -> [f32; 3] {
    rgb.map(|c| {
        let value = f32::from(c) / 255.;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    })
}
pub fn paint(code: u64) -> [[f32; 3]; 2] {
    let a = Appearance::unpack(code);
    let plumage = if let Some(rgb) = a.coat_rgb {
        linear(rgb)
    } else if a.coat == 0 {
        linear(BREED_COATS[a.breed])
    } else {
        linear(COATS[a.coat].1)
    };
    [plumage, linear(a.trim_rgb.unwrap_or(TACK[a.trim].1))]
}
