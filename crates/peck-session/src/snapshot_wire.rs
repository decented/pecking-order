use lz4_flex::block;
use peck_core::HZ;
use std::collections::VecDeque;

mod packed;

const RAW: u8 = 0;
const COMPRESSED: u8 = 1;
const WITH_REFERENCE: u8 = 2;
// Live peers negotiate the same rules version before receiving snapshots.
// Rules 66 adds a bitmap followed by changed bytes in ascending order.
// Send it only against a confirmed basis, on the same frames that would
// already depend on that basis. Recordings store the unmodified game data.
const SPARSE_REFERENCE: u8 = 3;
// Rules 67 adds two-level masks for both confirmed bases and independent
// frames. Peers with earlier rules are refused at the room handshake.
const PACKED_REFERENCE: u8 = 4;
const PACKED_STANDALONE: u8 = 5;
const MAX_REFERENCE_AGE: u32 = 32;
pub(crate) const MAX_PAYLOAD: usize = 1023;
const MAX_SPARSE_BODY: usize = 2 + MAX_PAYLOAD.div_ceil(8) + MAX_PAYLOAD;

fn encode_sparse<'a>(
    bytes: &[u8],
    reference: &[u8],
    out: &'a mut [u8; MAX_SPARSE_BODY],
) -> Option<&'a [u8]> {
    if bytes.len() > MAX_PAYLOAD {
        return None;
    }
    let mask_end = 2 + bytes.len().div_ceil(8);
    out[..2].copy_from_slice(&(bytes.len() as u16).to_le_bytes());
    out[2..mask_end].fill(0);
    let mut written = mask_end;
    for (group, chunk) in bytes.chunks(8).enumerate() {
        let offset = group * 8;
        let base = reference.get(offset..offset + chunk.len());
        let mut mask = 0;
        if let Some(base) = base {
            if chunk == base {
                continue;
            }
            for (i, (&byte, &old)) in chunk.iter().zip(base).enumerate() {
                if byte != old {
                    mask |= 1 << i;
                    out[written] = byte;
                    written += 1;
                }
            }
        } else {
            for (i, &byte) in chunk.iter().enumerate() {
                if byte != reference.get(offset + i).copied().unwrap_or(0) {
                    mask |= 1 << i;
                    out[written] = byte;
                    written += 1;
                }
            }
        }
        out[group + 2] = mask;
    }
    Some(&out[..written])
}

fn decode_sparse(data: &[u8], reference: &[u8], out: &mut [u8; MAX_PAYLOAD]) -> Option<usize> {
    let (length, data) = data.split_at_checked(2)?;
    let length = u16::from_le_bytes(length.try_into().ok()?) as usize;
    let out = out.get_mut(..length)?;
    let (masks, mut values) = data.split_at_checked(length.div_ceil(8))?;
    let common = length.min(reference.len());
    out[..common].copy_from_slice(&reference[..common]);
    out[common..].fill(0);
    for (group, &mask) in masks.iter().enumerate() {
        let mut mask = mask;
        while mask != 0 {
            let bit = mask.trailing_zeros() as usize;
            let (value, tail) = values.split_first()?;
            *out.get_mut(group * 8 + bit)? = *value;
            values = tail;
            mask &= mask - 1;
        }
    }
    values.is_empty().then_some(length)
}

#[derive(Default)]
pub(crate) struct History {
    frames: VecDeque<(u32, Vec<u8>)>,
}

impl History {
    fn get(&self, tick: u32) -> Option<&[u8]> {
        self.frames
            .iter()
            .rev()
            .find(|(candidate, _)| *candidate == tick)
            .map(|(_, bytes)| bytes.as_slice())
    }

    pub(crate) fn remember(&mut self, tick: u32, bytes: Vec<u8>) {
        while self
            .frames
            .front()
            .is_some_and(|(old, _)| tick.saturating_sub(*old) > MAX_REFERENCE_AGE)
        {
            self.frames.pop_front();
        }
        self.frames.push_back((tick, bytes));
    }

    pub(crate) fn expand<'a>(
        &self,
        packet: &'a [u8],
        buffer: &'a mut [u8; MAX_PAYLOAD],
    ) -> Option<&'a [u8]> {
        if packet.len() > MAX_PAYLOAD + 1 {
            return None;
        }
        let (&tag, body) = packet.split_first()?;
        let size = match tag {
            RAW => return Some(body),
            COMPRESSED => block::decompress_into(body, buffer).ok()?,
            PACKED_STANDALONE => packed::decode(body, &[], buffer)?,
            WITH_REFERENCE | SPARSE_REFERENCE | PACKED_REFERENCE => {
                let (prefix, compressed) = body.split_at_checked(size_of::<u32>())?;
                let tick = u32::from_le_bytes(prefix.try_into().ok()?);
                let reference = self.get(tick)?;
                match tag {
                    SPARSE_REFERENCE => decode_sparse(compressed, reference, buffer)?,
                    WITH_REFERENCE => {
                        block::decompress_into_with_dict(compressed, buffer, reference).ok()?
                    }
                    PACKED_REFERENCE => packed::decode(compressed, reference, buffer)?,
                    _ => return None,
                }
            }
            _ => return None,
        };
        Some(&buffer[..size])
    }
}

#[derive(Default)]
pub(crate) struct Encoder {
    history: History,
    last_standalone: Option<u32>,
}

impl Encoder {
    pub(crate) fn packet(&mut self, tick: u32, echoed: Option<u32>, snapshot: Vec<u8>) -> Vec<u8> {
        let standalone = block::compress(&snapshot);
        let baseline = echoed
            .filter(|&ack| ack < tick && tick - ack <= MAX_REFERENCE_AGE)
            .zip(self.last_standalone)
            .filter(|&(_, last)| tick - last < HZ)
            .and_then(|(ack, _)| self.history.get(ack).map(|bytes| (ack, bytes)));
        if let Some((ack, reference)) = baseline {
            let compressed = block::compress_with_dict(&snapshot, reference);
            if size_of::<u32>() + compressed.len() < standalone.len().min(snapshot.len()) {
                // Keep the same independent frames as the existing encoder.
                let mut compact = [0; packed::LIMIT];
                let mut scratch = [0; MAX_SPARSE_BODY];
                let (mut tag, mut body) = (WITH_REFERENCE, compressed.as_slice());
                if 2 + snapshot.len().div_ceil(64) < body.len()
                    && let Some(candidate) = packed::encode(&snapshot, reference, &mut compact)
                    && candidate.len() < body.len()
                {
                    (tag, body) = (PACKED_REFERENCE, candidate);
                }
                if 2 + snapshot.len().div_ceil(8) < body.len()
                    && let Some(sparse) = encode_sparse(&snapshot, reference, &mut scratch)
                    && sparse.len() < body.len()
                {
                    (tag, body) = (SPARSE_REFERENCE, sparse);
                }
                let mut packet = Vec::with_capacity(1 + size_of::<u32>() + body.len());
                packet.push(tag);
                packet.extend_from_slice(&ack.to_le_bytes());
                packet.extend_from_slice(body);
                self.history.remember(tick, snapshot);
                return packet;
            }
        }
        self.last_standalone = Some(tick);
        let (mut tag, mut body) = if standalone.len() < snapshot.len() {
            (COMPRESSED, standalone.as_slice())
        } else {
            (RAW, snapshot.as_slice())
        };
        let mut compact = [0; packed::LIMIT];
        if 2 + snapshot.len().div_ceil(64) < body.len()
            && let Some(candidate) = packed::encode(&snapshot, &[], &mut compact)
            && candidate.len() < body.len()
        {
            (tag, body) = (PACKED_STANDALONE, candidate);
        }
        let mut packet = Vec::with_capacity(1 + body.len());
        packet.push(tag);
        packet.extend_from_slice(body);
        self.history.remember(tick, snapshot);
        packet
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn independent_and_confirmed_packets_keep_their_smallest_encoding() {
        let mut buffer = [0; MAX_PAYLOAD];
        let independent = History::default();
        let mut scattered = vec![0; 256];
        for (i, n) in scattered.iter_mut().step_by(41).enumerate() {
            *n = i as u8 + 1;
        }
        for (tag, payload) in [
            (RAW, vec![12]),
            (COMPRESSED, vec![19; 256]),
            (PACKED_STANDALONE, scattered),
        ] {
            let packet = Encoder::default().packet(1, None, payload.clone());
            assert_eq!(packet[0], tag);
            assert_eq!(
                independent.expand(&packet, &mut buffer),
                Some(payload.as_slice())
            );
        }

        let mut encoder = Encoder::default();
        let mut receiver = History::default();
        let mut state = 27_u32;
        let reference: Vec<_> = (0..MAX_PAYLOAD)
            .map(|_| {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                (state >> 24) as u8
            })
            .collect();
        encoder.packet(1, None, reference.clone());
        receiver.remember(1, reference.clone());
        for (tick, tag) in [
            (2, WITH_REFERENCE),
            (3, SPARSE_REFERENCE),
            (4, PACKED_REFERENCE),
        ] {
            let mut payload = reference.clone();
            match tag {
                WITH_REFERENCE => payload[..128].fill(0),
                SPARSE_REFERENCE => payload.iter_mut().step_by(8).for_each(|x| *x ^= 1),
                _ => payload.iter_mut().step_by(73).for_each(|x| *x ^= 42),
            }
            let packet = encoder.packet(tick, Some(1), payload.clone());
            assert_eq!(packet[0], tag);
            assert!(independent.expand(&packet, &mut buffer).is_none());
            assert_eq!(
                receiver.expand(&packet, &mut buffer),
                Some(payload.as_slice())
            );
        }
    }

    #[test]
    fn compact_packets_still_send_an_independent_snapshot_every_second() {
        let mut encoder = Encoder::default();
        let mut buffer = [0; MAX_PAYLOAD];
        let mut snapshot: Vec<_> = (0..512)
            .map(|i: u32| (i.wrapping_mul(328_971) >> 12) as u8)
            .collect();
        for tick in 1..=1 + 2 * HZ {
            snapshot[99] ^= 1;
            let packet = encoder.packet(tick, Some(tick - 1), snapshot.clone());
            let recovery = History::default().expand(&packet, &mut buffer);
            if (tick - 1).is_multiple_of(HZ) {
                assert_eq!(recovery, Some(snapshot.as_slice()));
            } else {
                assert_eq!(packet[0], PACKED_REFERENCE);
                assert_eq!(recovery, None);
            }
        }
    }

    #[test]
    fn masks_only_win_on_size_and_handle_new_lengths() {
        let mut encoder = Encoder::default();
        let mut receiver = History::default();
        let mut state = 0x71b3_c29fu32;
        let reference: Vec<u8> = (0..MAX_PAYLOAD - 4)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as u8
            })
            .collect();
        let first = encoder.packet(1, None, reference.clone());
        assert!(matches!(first[0], RAW | COMPRESSED | PACKED_STANDALONE));
        receiver.remember(1, reference.clone());

        let mut buffer = [0; MAX_PAYLOAD];
        for (tick, len) in [(5, MAX_PAYLOAD), (7, MAX_PAYLOAD - 10)] {
            let mut snapshot = reference.clone();
            snapshot.resize(len, 0);
            for (i, byte) in snapshot.iter_mut().enumerate().step_by(3) {
                if i % 64 < 48 {
                    *byte ^= 0x5a;
                }
            }
            let packet = encoder.packet(tick, Some(1), snapshot.clone());
            let lz4 = block::compress_with_dict(&snapshot, &reference);
            assert!(matches!(packet[0], SPARSE_REFERENCE | PACKED_REFERENCE));
            assert!(packet.len() < 1 + size_of::<u32>() + lz4.len());
            assert!(packet.len() <= MAX_PAYLOAD + 1);
            assert_eq!(
                receiver.expand(&packet, &mut buffer),
                Some(snapshot.as_slice())
            );
            assert!(History::default().expand(&packet, &mut buffer).is_none());
            assert!(
                receiver
                    .expand(&packet[..packet.len() - 1], &mut buffer)
                    .is_none()
            );
        }

        for (tick, ack) in [(33, Some(33)), (34, Some(1)), (70, Some(7))] {
            let packet = encoder.packet(tick, ack, reference.clone());
            assert!(matches!(packet[0], RAW | COMPRESSED | PACKED_STANDALONE));
            assert_eq!(
                receiver.expand(&packet, &mut buffer),
                Some(reference.as_slice())
            );
        }
    }

    #[test]
    fn sparse_reference_rejects_bad_lengths_masks_and_literals() {
        let mut out = [0; MAX_PAYLOAD];
        for body in [
            &[0, 4][..],      // Too large.
            &[9, 0, 0],       // Missing mask byte.
            &[1, 0, 0b10, 8], // Bit outside the last group.
            &[1, 0, 1],       // Missing literal.
            &[1, 0, 0, 8],    // Unexpected literal.
        ] {
            assert!(decode_sparse(body, &[5], &mut out).is_none());
        }
        assert_eq!(decode_sparse(&[9, 0, 0, 0], &[7], &mut out), Some(9));
        assert_eq!(&out[..9], &[7, 0, 0, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn packed_references_require_the_named_basis() {
        let mut dst = [0; MAX_PAYLOAD];
        let mut receiver = History::default();
        let packet = [PACKED_REFERENCE, 1, 0, 0, 0, 1, 0, 0];
        assert!(receiver.expand(&packet, &mut dst).is_none());
        receiver.remember(1, vec![123]);
        assert_eq!(receiver.expand(&packet, &mut dst), Some(&[123][..]));
        assert!(
            receiver
                .expand(&[PACKED_STANDALONE, 64, 4, 128, 0, 0], &mut dst)
                .is_none()
        );
    }

    #[test]
    fn full_field_snapshots_fit_the_payload_and_datagram_budgets() -> crate::Result<()> {
        use peck_core::{
            Game, Rules, Twists,
            authority::{Authority, Command, Delivery, Event, Player, PlayerId, Time},
            encode,
        };

        let rules = Rules {
            seats: 48,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let mut game = Game::new(rules, 42);
        let time = Time::at_tick(1, HZ)?;
        for id in 1..=u64::from(rules.seats) {
            game.on_event(
                time,
                Event::Joined(Player {
                    id: PlayerId(id),
                    identity: None,
                    metadata: vec![],
                }),
            )?;
        }

        let commands = game.tick(time)?;
        assert!(encode(&game.broadcast_frame(1).unwrap()).len() > MAX_PAYLOAD);
        let mut snapshots = 0;
        for command in commands {
            if let Command::Send {
                bytes,
                delivery: Delivery::Lossy,
                ..
            } = command
            {
                assert!(bytes.len() <= MAX_PAYLOAD);
                let packet = Encoder::default().packet(1, None, bytes.clone());
                assert!(packet.len() <= 1024);
                let mut buffer = [0; MAX_PAYLOAD];
                assert_eq!(
                    History::default().expand(&packet, &mut buffer),
                    Some(bytes.as_slice())
                );
                let mut client = crate::ClientView::default();
                client.receive_wire(&packet);
                assert_eq!(client.latest.unwrap().tick, 1);
                snapshots += 1;
            }
        }
        assert_eq!(snapshots, rules.seats);
        Ok(())
    }

    #[test]
    fn a_missing_packet_does_not_become_a_reference_and_stale_acknowledgements_recover() {
        let mut encoder = Encoder::default();
        let mut receiver = History::default();
        let mut buffer = [0; MAX_PAYLOAD];
        let mut snapshot = (0..712)
            .map(|i: u32| (i.wrapping_mul(328_971) >> 12) as u8)
            .collect::<Vec<_>>();
        let first = encoder.packet(1, None, snapshot.clone());
        assert!(matches!(first[0], RAW | COMPRESSED | PACKED_STANDALONE));
        assert_eq!(
            receiver.expand(&first, &mut buffer),
            Some(snapshot.as_slice())
        );
        receiver.remember(1, snapshot.clone());

        snapshot[44] ^= 11;
        let dropped = encoder.packet(2, Some(1), snapshot.clone());
        assert_eq!(dropped[0], PACKED_REFERENCE);
        snapshot[217] ^= 53;
        let next = encoder.packet(3, Some(1), snapshot.clone());
        assert_eq!(next[0], PACKED_REFERENCE);
        assert_eq!(
            receiver.expand(&next, &mut buffer),
            Some(snapshot.as_slice())
        );
        assert!(History::default().expand(&next, &mut buffer).is_none());

        let recovery = encoder.packet(1 + MAX_REFERENCE_AGE + 1, Some(1), snapshot.clone());
        assert!(matches!(recovery[0], RAW | COMPRESSED | PACKED_STANDALONE));
        assert_eq!(
            History::default().expand(&recovery, &mut buffer),
            Some(snapshot.as_slice())
        );
    }
}
