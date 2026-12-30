//! What a computer sends is packed as one stream of raw DEFLATE (RFC 1951)
//! that remembers the last 32 KB: what a phone is told again and again, as a
//! chat's list or the same screen a line further down, is said once and then
//! pointed at. Every piece ends on a whole byte (a sync flush), so whoever
//! reads has all of it as soon as it is there.

use flate2::{Compress, Compression, Decompress, FlushCompress, FlushDecompress, Status};
use std::io;

/// Beyond this it saves little and takes longer than the line does.
const LEVEL: u32 = 6;

/// The most that one step takes in, so that nothing else waits for long.
pub const PIECE: usize = 64 << 10;

pub struct Packer(Compress);

impl std::fmt::Debug for Packer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Packer")
    }
}

impl Default for Packer {
    fn default() -> Self {
        Self(Compress::new(Compression::new(LEVEL), false))
    }
}

impl Packer {
    /// Packs all of `plain`, behind what stands in `packed`.
    pub fn pack(&mut self, mut plain: &[u8], packed: &mut Vec<u8>) -> io::Result<()> {
        if plain.is_empty() {
            return Ok(());
        }
        loop {
            // More than it can come to: then one round is all.
            packed.reserve(plain.len() + plain.len() / 8 + 256);
            let before = self.0.total_in();
            self.0.compress_vec(plain, packed, FlushCompress::Sync).map_err(io::Error::other)?;
            plain = &plain[(self.0.total_in() - before) as usize..];
            if plain.is_empty() && packed.len() < packed.capacity() {
                return Ok(());
            }
        }
    }
}

pub struct Unpacker {
    from: Decompress,
    over: bool,
}

impl std::fmt::Debug for Unpacker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Unpacker")
    }
}

impl Default for Unpacker {
    fn default() -> Self {
        Self { from: Decompress::new(false), over: false }
    }
}

impl Unpacker {
    /// Unpacks some of `packed` into `plain`, which has room: how many bytes
    /// it took, and how many it gave. It gave none and took all where more
    /// has to come first.
    pub fn unpack(&mut self, packed: &[u8], plain: &mut [u8]) -> io::Result<(usize, usize)> {
        let broken = || io::Error::new(io::ErrorKind::InvalidData, "what came cannot be unpacked");
        if self.over && !packed.is_empty() {
            return Err(broken());
        }
        let (took, gave) = (self.from.total_in(), self.from.total_out());
        let status = self.from.decompress(packed, plain, FlushDecompress::Sync).map_err(|_| broken())?;
        self.over |= status == Status::StreamEnd;
        Ok(((self.from.total_in() - took) as usize, (self.from.total_out() - gave) as usize))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unpacked(from: &mut Unpacker, packed: &[u8], room: usize) -> Vec<u8> {
        let (mut all, mut rest, mut plain) = (Vec::new(), packed, vec![0; room]);
        loop {
            let (took, gave) = from.unpack(rest, &mut plain).unwrap();
            rest = &rest[took..];
            all.extend_from_slice(&plain[..gave]);
            if rest.is_empty() && gave < room {
                return all;
            }
        }
    }

    /// Bytes that do not repeat, the same each time.
    fn noise(seed: u64, count: usize) -> Vec<u8> {
        let mut at = seed;
        std::iter::repeat_with(|| {
            at = at.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (at >> 33) as u8
        })
        .take(count)
        .collect()
    }

    #[test]
    fn each_piece_is_whole_as_soon_as_it_is_there_whatever_it_is() {
        let (mut to, mut from) = (Packer::default(), Unpacker::default());
        let pieces = [vec![1], vec![], b"hava-durumu".repeat(400), noise(7, PIECE), vec![0; PIECE], noise(9, 3), noise(11, PIECE * 3 + 5)];
        for piece in &pieces {
            for room in [1 << 10, PIECE] {
                let mut packed = Vec::new();
                to.pack(piece, &mut packed).unwrap();
                assert!(packed.len() <= piece.len() + piece.len() / 500 + 32, "{} as {}", piece.len(), packed.len());
                assert_eq!(unpacked(&mut from, &packed, room), *piece);
            }
        }
    }

    #[test]
    fn what_was_said_before_costs_next_to_nothing() {
        let mut to = Packer::default();
        let list = noise(3, 20 << 10);
        let size = |to: &mut Packer, piece: &[u8]| {
            let mut packed = Vec::new();
            to.pack(piece, &mut packed).unwrap();
            packed.len()
        };
        let first = size(&mut to, &list);
        let again = size(&mut to, &list);
        assert!(first > 20 << 10 && again < 400, "{first} and {again}");
    }

    #[test]
    fn what_is_not_packed_is_an_error_and_never_an_endless_wait() {
        let mut from = Unpacker::default();
        assert!(from.unpack(&[0xff; 64], &mut [0; 64]).is_err());
    }
}
