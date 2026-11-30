//! The original preset codes are also valid settings in the expanded wardrobe.
pub const RIDERS: usize = 31;
pub const BREEDS: usize = 3;
pub const COATS: usize = 7;
pub const TRIMS: usize = 6;
const EXTENDED: u64 = 1 << 60;
const RGB_COUNT: u64 = 1 << 24;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub breed: usize,
    pub rider: usize,
    pub coat: usize,
    pub trim: usize,
    pub headwear: usize,
    pub eyewear: usize,
    pub neckwear: usize,
    pub coat_rgb: Option<[u8; 3]>,
    pub trim_rgb: Option<[u8; 3]>,
}

fn colour_code(preset: usize, rgb: Option<[u8; 3]>, count: usize) -> u64 {
    rgb.map_or(preset as u64, |[r, g, b]| {
        count as u64 + u32::from_be_bytes([0, r, g, b]) as u64
    })
}

fn read_colour(n: u64, count: usize) -> (usize, Option<[u8; 3]>) {
    if n < count as u64 {
        return (n as usize, None);
    }
    let [_, r, g, b] = ((n - count as u64) as u32).to_be_bytes();
    (0, Some([r, g, b]))
}

impl Appearance {
    pub fn unpack(code: u64) -> Self {
        if code < EXTENDED {
            if code >= (BREEDS * RIDERS * COATS * TRIMS) as u64 {
                return Self::default();
            }
            let n = code as usize;
            return Self {
                breed: n % BREEDS,
                rider: n / BREEDS % RIDERS,
                coat: n / (BREEDS * RIDERS) % COATS,
                trim: n / (BREEDS * RIDERS * COATS),
                ..Default::default()
            };
        }
        let mut n = code - EXTENDED;
        let mut take = |radix: u64| {
            let v = n % radix;
            n /= radix;
            v
        };
        let breed = take(BREEDS as u64) as usize;
        let rider = take(RIDERS as u64) as usize;
        let headwear = take(3) as usize;
        let eyewear = take(3) as usize;
        let neckwear = take(3) as usize;
        let (coat, coat_rgb) = read_colour(take(COATS as u64 + RGB_COUNT), COATS);
        if n >= TRIMS as u64 + RGB_COUNT {
            return Self::default();
        }
        let (trim, trim_rgb) = read_colour(n, TRIMS);
        Self {
            breed,
            rider,
            headwear,
            eyewear,
            neckwear,
            coat,
            coat_rgb,
            trim,
            trim_rgb,
        }
    }

    pub fn pack(self) -> u64 {
        if self.headwear == 0
            && self.eyewear == 0
            && self.neckwear == 0
            && self.coat_rgb.is_none()
            && self.trim_rgb.is_none()
        {
            return (self.breed + BREEDS * (self.rider + RIDERS * (self.coat + COATS * self.trim)))
                as u64;
        }
        let colours = colour_code(self.coat, self.coat_rgb, COATS)
            + (COATS as u64 + RGB_COUNT) * colour_code(self.trim, self.trim_rgb, TRIMS);
        let kit = self.headwear as u64
            + 3 * (self.eyewear as u64 + 3 * (self.neckwear as u64 + 3 * colours));
        EXTENDED + self.breed as u64 + BREEDS as u64 * (self.rider as u64 + RIDERS as u64 * kit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_garage_combination_round_trips() {
        for n in 0..(BREEDS * RIDERS * COATS * TRIMS) as u64 {
            assert_eq!(Appearance::unpack(n).pack(), n);
        }
        for h in 0..3 {
            for e in 0..3 {
                for n in 0..3 {
                    for rgb in [None, Some([0; 3]), Some([255; 3]), Some([14, 92, 173])] {
                        let a = Appearance {
                            breed: 2,
                            rider: 30,
                            headwear: h,
                            eyewear: e,
                            neckwear: n,
                            coat_rgb: rgb,
                            trim_rgb: Some([239, 41, 76]),
                            ..Default::default()
                        };
                        assert_eq!(Appearance::unpack(a.pack()), a);
                    }
                }
            }
        }
        for bad in [3906, 65535, u64::MAX] {
            assert_eq!(Appearance::unpack(bad), Appearance::default());
        }
    }
}
