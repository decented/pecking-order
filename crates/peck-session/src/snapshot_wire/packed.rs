//! Pack changed bytes in eight-byte groups. The flags skip empty groups.
//! Small, bounded shifts let the sender reuse a basis when a rider enters
//! or leaves view. No knowledge of the snapshot layout is needed to expand it.
use super::{MAX_PAYLOAD, MAX_SPARSE_BODY};

const _: () = assert!(MAX_PAYLOAD == 1023);
const MAX_SHIFTS: usize = 16;
pub(super) const LIMIT: usize = MAX_SPARSE_BODY + MAX_PAYLOAD.div_ceil(64) + 2 * MAX_SHIFTS;

// Count nonzero bytes without carry between lanes. Both slices have at least eight bytes.
fn differences(a: &[u8], b: &[u8]) -> u32 {
    let word = |s: &[u8]| u64::from_le_bytes(s[..8].try_into().unwrap());
    let x = word(a) ^ word(b);
    const LOW: u64 = 0x7f7f_7f7f_7f7f_7f7f;
    ((((x & LOW) + LOW) | x) & !LOW).count_ones()
}

// At most ten alignment probes per eight-byte group, with 24 bytes of
// lookahead. The sender may guess wrong. The mask always repairs every
// remaining mismatch and we compare actual sizes before selecting this tag.
fn find_shifts(raw: &[u8], base: &[u8], out: &mut [u8]) -> usize {
    let delta = base.len() as isize - raw.len() as isize;
    let mut shift = 0isize;
    let mut count = 0;
    let mut i = 0usize;
    while i + 24 <= raw.len() && count < MAX_SHIFTS {
        let x = &raw[i..];
        let at = |d: isize| {
            base.get(i.checked_add_signed(d)?..)
                .filter(|s| s.len() >= 24)
        };
        let cur = at(shift);
        if cur.is_some_and(|b| differences(x, b) < 4) {
            i += 8;
            continue;
        }
        let score = |b: &[u8]| {
            differences(x, b) + differences(&x[8..], &b[8..]) + differences(&x[16..], &b[16..])
        };
        let cost = cur.map_or(24, score);
        if cost >= 11 {
            let mut best = cost;
            let mut chosen = shift;
            // Likely changes in object and rider counts. Hints only.
            for d in [
                delta,
                0,
                shift - 28,
                shift + 28,
                shift - 57,
                shift + 57,
                delta - 28,
                delta + 28,
                delta - 57,
                delta + 57,
            ] {
                if d == shift || !(-256..=255).contains(&d) {
                    continue;
                }
                if let Some(b) = at(d) {
                    let trial = score(b);
                    if trial < best {
                        best = trial;
                        chosen = d;
                    }
                }
            }
            if best + 5 <= cost {
                let entry = ((chosen as u16) << 7) | (i / 8) as u16;
                out[2 * count..2 * count + 2].copy_from_slice(&entry.to_le_bytes());
                count += 1;
                shift = chosen;
            }
        }
        i += 8;
    }
    count
}

fn predict(base: &[u8], entries: &[u8], out: &mut [u8]) -> Option<()> {
    let mut from = 0;
    let mut shift = 0isize;
    let (entries, tail) = entries.as_chunks::<2>();
    if !tail.is_empty() {
        return None;
    }
    for (index, &entry) in entries.iter().enumerate() {
        let code = i16::from_le_bytes(entry);
        let end = (code as usize & 127) * 8;
        if end + 24 > out.len() || (index != 0 && end <= from) {
            return None;
        }
        copy_span(base, &mut out[from..end], from.checked_add_signed(shift)?)?;
        from = end;
        let next = (code >> 7) as isize;
        if next == shift || from.checked_add_signed(next)? + 24 > base.len() {
            return None;
        }
        shift = next;
    }
    copy_span(base, &mut out[from..], from.checked_add_signed(shift)?)
}

fn copy_span(base: &[u8], out: &mut [u8], at: usize) -> Option<()> {
    let b = base.get(at..)?;
    let n = b.len().min(out.len());
    out[..n].copy_from_slice(&b[..n]);
    out[n..].fill(0);
    Some(())
}

// Header (little endian): 10-bit output length and 6-bit shift count,
// then that many (7-bit group, signed 9-bit displacement) pairs. Next,
// one presence bit per group, then each nonzero mask and its literals.
pub(super) fn encode<'a>(raw: &[u8], base: &[u8], out: &'a mut [u8; LIMIT]) -> Option<&'a [u8]> {
    let len = raw.len();
    if len > MAX_PAYLOAD || base.len() > MAX_PAYLOAD {
        return None;
    }
    let n = if !base.is_empty() {
        find_shifts(raw, base, &mut out[2..])
    } else {
        0
    };
    out[..2].copy_from_slice(&((len | (n << 10)) as u16).to_le_bytes());
    let start = 2 + 2 * n;
    let mut prior = [0; MAX_PAYLOAD];
    predict(base, &out[2..start], &mut prior[..len])?;
    let mut pos = start + len.div_ceil(64);
    out[start..pos].fill(0);
    for (i, b) in raw.chunks(8).enumerate() {
        let p = &prior[8 * i..8 * i + b.len()];
        if b == p {
            continue;
        }
        out[start + i / 8] |= 1 << (i % 8);
        let mask_pos = pos;
        pos += 1;
        let mut mask = 0;
        for (k, (&x, &y)) in b.iter().zip(p).enumerate() {
            if x != y {
                mask |= 1 << k;
                out[pos] = x;
                pos += 1;
            }
        }
        out[mask_pos] = mask;
    }
    Some(&out[..pos])
}

pub(super) fn decode(data: &[u8], base: &[u8], out: &mut [u8; MAX_PAYLOAD]) -> Option<usize> {
    let (header, data) = data.split_at_checked(2)?;
    let code = u16::from_le_bytes(header.try_into().ok()?) as usize;
    let len = code & MAX_PAYLOAD;
    let count = code >> 10;
    if count > MAX_SHIFTS || base.len() > MAX_PAYLOAD {
        return None;
    }
    let (entries, data) = data.split_at_checked(count * 2)?;
    let (flags, mut rest) = data.split_at_checked(len.div_ceil(64))?;
    let dst = out.get_mut(..len)?;
    predict(base, entries, dst)?;
    for (group, &bits) in flags.iter().enumerate() {
        let mut bits = bits;
        while bits != 0 {
            let offset = 64 * group + 8 * bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let (&mask, tail) = rest.split_first()?;
            if mask == 0 {
                return None;
            }
            rest = tail;
            let mut mask = mask;
            while mask != 0 {
                let index = offset + mask.trailing_zeros() as usize;
                let (&value, tail) = rest.split_first()?;
                *dst.get_mut(index)? = value;
                rest = tail;
                mask &= mask - 1;
            }
        }
    }
    rest.is_empty().then_some(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_changes_round_trip_all_lengths_and_shifted_records() {
        let mut state = 0x76b2_19ffu32;
        let mut byte = || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as u8
        };
        let base: Vec<_> = (0..MAX_PAYLOAD).map(|_| byte()).collect();
        let mut scratch = [0; LIMIT];
        let mut dst = [0; MAX_PAYLOAD];
        for len in 0..=MAX_PAYLOAD {
            let prior = &base[..MAX_PAYLOAD - len];
            let target: Vec<_> = (0..len)
                .map(|i| if i % 3 == 0 { byte() } else { base[i] })
                .collect();
            let packed = encode(&target, prior, &mut scratch).unwrap();
            assert_eq!(decode(packed, prior, &mut dst), Some(len));
            assert_eq!(&dst[..len], &target);
            assert_eq!(decode(&packed[..packed.len() - 1], prior, &mut dst), None);
        }
        for width in [28, 57] {
            let mut shorter = base.clone();
            shorter.drain(101..101 + width);
            for (prior, target) in [(&shorter, &base), (&base, &shorter)] {
                let packed = encode(target, prior, &mut scratch).unwrap();
                assert!(packed[1] >> 2 > 0);
                assert_eq!(decode(packed, prior, &mut dst), Some(target.len()));
                assert_eq!(&dst[..target.len()], target);
                for n in 0..packed.len() {
                    assert_eq!(decode(&packed[..n], prior, &mut dst), None);
                }
                let mut extra = packed.to_vec();
                extra.push(1);
                assert_eq!(decode(&extra, prior, &mut dst), None);
            }
        }
        assert!(encode(&[0; MAX_PAYLOAD + 1], &[], &mut scratch).is_none());
    }

    #[test]
    fn packed_changes_reject_malformed_masks_and_shifts() {
        let mut dst = [0; MAX_PAYLOAD];
        for body in [
            &[1, 0][..],               // no presence byte
            &[1, 0, 2, 1, 9],          // group beyond output
            &[1, 0, 1, 2, 9],          // bit beyond output
            &[1, 0, 1, 0],             // empty mask
            &[1, 0, 1, 1],             // missing literal
            &[1, 0, 0, 9],             // extra literal
            &[64, 4, 128, 255, 0],     // negative source
            &[64, 4, 128, 127, 0],     // source beyond reference
            &[64, 4, 136, 0, 0],       // shift beyond output
            &[64, 8, 129, 0, 1, 0, 0], // repeated destination
            &[64, 8, 130, 0, 1, 0, 0], // reversed destinations
            &[64, 68, 0],              // too many shifts
        ] {
            assert_eq!(decode(body, &[0; 64], &mut dst), None);
        }
    }
}
