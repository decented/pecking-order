use lz4_flex::block;
use peck_core::HZ;
use std::collections::VecDeque;

const RAW: u8 = 0;
const COMPRESSED: u8 = 1;
const WITH_REFERENCE: u8 = 2;
const MAX_REFERENCE_AGE: u32 = 32;
pub(crate) const MAX_PAYLOAD: usize = 1023;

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
            WITH_REFERENCE => {
                let (prefix, compressed) = body.split_at_checked(size_of::<u32>())?;
                let tick = u32::from_le_bytes(prefix.try_into().ok()?);
                block::decompress_into_with_dict(compressed, buffer, self.get(tick)?).ok()?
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
                let mut packet = Vec::with_capacity(1 + size_of::<u32>() + compressed.len());
                packet.push(WITH_REFERENCE);
                packet.extend_from_slice(&ack.to_le_bytes());
                packet.extend_from_slice(&compressed);
                self.history.remember(tick, snapshot);
                return packet;
            }
        }
        self.last_standalone = Some(tick);
        let (tag, body) = if standalone.len() < snapshot.len() {
            (COMPRESSED, standalone.as_slice())
        } else {
            (RAW, snapshot.as_slice())
        };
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
    fn a_missing_packet_does_not_become_a_reference_and_stale_acknowledgements_recover() {
        let mut encoder = Encoder::default();
        let mut receiver = History::default();
        let mut buffer = [0; MAX_PAYLOAD];
        let mut snapshot = (0..712)
            .map(|i: u32| (i.wrapping_mul(328_971) >> 12) as u8)
            .collect::<Vec<_>>();
        let first = encoder.packet(1, None, snapshot.clone());
        assert_ne!(first[0], WITH_REFERENCE);
        assert_eq!(
            receiver.expand(&first, &mut buffer),
            Some(snapshot.as_slice())
        );
        receiver.remember(1, snapshot.clone());

        snapshot[44] ^= 11;
        let dropped = encoder.packet(2, Some(1), snapshot.clone());
        assert_eq!(dropped[0], WITH_REFERENCE);
        snapshot[217] ^= 53;
        let next = encoder.packet(3, Some(1), snapshot.clone());
        assert_eq!(next[0], WITH_REFERENCE);
        assert_eq!(
            receiver.expand(&next, &mut buffer),
            Some(snapshot.as_slice())
        );
        assert!(History::default().expand(&next, &mut buffer).is_none());

        let recovery = encoder.packet(1 + MAX_REFERENCE_AGE + 1, Some(1), snapshot.clone());
        assert_ne!(recovery[0], WITH_REFERENCE);
        assert_eq!(
            History::default().expand(&recovery, &mut buffer),
            Some(snapshot.as_slice())
        );
    }
}
