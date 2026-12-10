//! Inflating zlib streams (RFC 1950 around RFC 1951's deflate), as programs
//! send images compressed (`o=z`): never more bytes than a limit, and none
//! for a stream that is not one whole, its checksum right. Every read is
//! checked, so a stream cut short or spoiled ends in nothing, never in a
//! panic, and every loop consumes input or stops at the limit.
//!
//! Codes are read a bit at a time against counts of codes of each length,
//! as zlib's own `puff` reads them: slower than tables, and small.

/// The bytes a zlib stream holds, if it is one whole, its checksum right,
/// and they are no more than `max`.
pub fn inflate(data: &[u8], max: usize) -> Option<Vec<u8>> {
    let (&method, rest) = data.split_first()?;
    let (&flags, deflated) = rest.split_first()?;
    // Deflate with a window of at most 32 KiB, no dictionary, and a header
    // whose check holds.
    if method & 0x0f != 8 || method >> 4 > 7 || flags & 0x20 != 0 || (u16::from(method) << 8 | u16::from(flags)) % 31 != 0 {
        return None;
    }
    let mut input = Bits { data: deflated, at: 0, held: 0, count: 0 };
    let mut out = Vec::new();
    loop {
        let last = input.bits(1)? == 1;
        match input.bits(2)? {
            0 => stored(&mut input, &mut out, max)?,
            1 => codes(&mut input, &mut out, max, &FIXED.0, &FIXED.1)?,
            2 => {
                let (lengths, distances) = dynamic(&mut input)?;
                codes(&mut input, &mut out, max, &lengths, &distances)?;
            }
            _ => return None,
        }
        if last {
            break;
        }
    }
    // The checksum, whole bytes after the last block, and nothing after it.
    let at = input.at;
    let sum = deflated.get(at..at + 4)?;
    (at + 4 == deflated.len() && u32::from_be_bytes([sum[0], sum[1], sum[2], sum[3]]) == adler32(&out)).then_some(out)
}

/// Bits read from the least significant of each byte on.
struct Bits<'a> {
    data: &'a [u8],
    /// The next byte not yet read into `held`.
    at: usize,
    held: u64,
    count: u32,
}

impl Bits<'_> {
    /// The next `need` bits, at most 16, as a number; none past the end.
    fn bits(&mut self, need: u32) -> Option<u32> {
        while self.count < need {
            let byte = *self.data.get(self.at)?;
            self.at += 1;
            self.held |= u64::from(byte) << self.count;
            self.count += 8;
        }
        let value = (self.held & ((1 << need) - 1)) as u32;
        (self.held, self.count) = (self.held >> need, self.count - need);
        Some(value)
    }
}

/// A stored block: what is left of the byte is skipped, then a length, its
/// complement, and as many bytes.
fn stored(input: &mut Bits, out: &mut Vec<u8>, max: usize) -> Option<()> {
    // Fewer than eight bits are ever held past the byte being read.
    (input.held, input.count) = (0, 0);
    let header = input.data.get(input.at..input.at + 4)?;
    let (len, complement) = (u16::from_le_bytes([header[0], header[1]]), u16::from_le_bytes([header[2], header[3]]));
    if len != !complement || out.len() + usize::from(len) > max {
        return None;
    }
    let start = input.at + 4;
    out.extend_from_slice(input.data.get(start..start + usize::from(len))?);
    input.at = start + usize::from(len);
    Some(())
}

/// A canonical Huffman code, by how many codes each length has and the
/// symbols in the order of their codes.
struct Huffman {
    count: [u16; 16],
    symbol: Vec<u16>,
}

impl Huffman {
    /// The code these lengths make, and how many codes it leaves unused;
    /// none if it would need more codes than there are. With no lengths at
    /// all it is whole, and decodes nothing.
    fn new(lengths: &[u8]) -> Option<(Huffman, i32)> {
        let mut count = [0u16; 16];
        for &len in lengths {
            count[usize::from(len)] += 1;
        }
        let mut left: i32 = 1;
        for &n in &count[1..] {
            left = (left << 1) - i32::from(n);
            if left < 0 {
                return None;
            }
        }
        if usize::from(count[0]) == lengths.len() {
            left = 0;
        }
        let mut offsets = [0u16; 16];
        for len in 1..15 {
            offsets[len + 1] = offsets[len] + count[len];
        }
        let mut symbol = vec![0u16; lengths.len()];
        for (sym, &len) in lengths.iter().enumerate() {
            if len != 0 {
                symbol[usize::from(offsets[usize::from(len)])] = sym as u16;
                offsets[usize::from(len)] += 1;
            }
        }
        Some((Huffman { count, symbol }, left))
    }

    /// The code of a block's lengths or distances: whole, or a single code
    /// of one bit, as RFC 1951 allows for a block of one distance.
    fn of_block(lengths: &[u8]) -> Option<Huffman> {
        let (code, left) = Huffman::new(lengths)?;
        (left == 0 || usize::from(code.count[0] + code.count[1]) == lengths.len()).then_some(code)
    }

    /// The next symbol in `input`; none for a code no symbol has.
    fn decode(&self, input: &mut Bits) -> Option<u16> {
        let (mut code, mut first, mut index) = (0i32, 0i32, 0i32);
        for len in 1..16 {
            code |= input.bits(1)? as i32;
            let count = i32::from(self.count[len]);
            if code - count < first {
                return self.symbol.get(usize::try_from(index + code - first).ok()?).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

/// Lengths 257 to 285: the least each stands for, and its extra bits.
const LENGTH_BASE: [u16; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LENGTH_EXTRA: [u8; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
/// Distances 0 to 29: the least each stands for, and its extra bits.
const DISTANCE_BASE: [u16; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DISTANCE_EXTRA: [u8; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

/// The fixed codes of RFC 1951, 3.2.6.
static FIXED: std::sync::LazyLock<(Huffman, Huffman)> = std::sync::LazyLock::new(|| {
    let mut lengths = [8u8; 288];
    lengths[144..256].fill(9);
    lengths[256..280].fill(7);
    // The fixed distances leave two codes unused, which no block uses.
    let (lengths, _) = Huffman::new(&lengths).expect("the fixed code is one");
    let (distances, _) = Huffman::new(&[5; 30]).expect("the fixed code is one");
    (lengths, distances)
});

/// The codes a dynamic block begins with.
fn dynamic(input: &mut Bits) -> Option<(Huffman, Huffman)> {
    const ORDER: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
    let lengths = input.bits(5)? as usize + 257;
    let distances = input.bits(5)? as usize + 1;
    let codes = input.bits(4)? as usize + 4;
    if lengths > 286 || distances > 30 {
        return None;
    }
    let mut code_lengths = [0u8; 19];
    for &at in &ORDER[..codes] {
        code_lengths[at] = input.bits(3)? as u8;
    }
    // The code of the code lengths must be whole.
    let code = Huffman::new(&code_lengths).and_then(|(code, left)| (left == 0).then_some(code))?;
    let mut all = vec![0u8; lengths + distances];
    let mut at = 0;
    while at < all.len() {
        let symbol = code.decode(input)?;
        let (value, times) = match symbol {
            0..=15 => (symbol as u8, 1),
            16 => (*all.get(at.checked_sub(1)?)?, 3 + input.bits(2)? as usize),
            17 => (0, 3 + input.bits(3)? as usize),
            18 => (0, 11 + input.bits(7)? as usize),
            _ => return None,
        };
        all.get_mut(at..at + times)?.fill(value);
        at += times;
    }
    // A block must be able to end.
    if all[256] == 0 {
        return None;
    }
    Some((Huffman::of_block(&all[..lengths])?, Huffman::of_block(&all[lengths..])?))
}

/// A block of codes: bytes, and copies of what came before, to its end.
fn codes(input: &mut Bits, out: &mut Vec<u8>, max: usize, lengths: &Huffman, distances: &Huffman) -> Option<()> {
    loop {
        let symbol = lengths.decode(input)?;
        match symbol {
            0..=255 => {
                if out.len() >= max {
                    return None;
                }
                out.push(symbol as u8);
            }
            256 => return Some(()),
            257..=285 => {
                let i = usize::from(symbol - 257);
                let len = usize::from(LENGTH_BASE[i]) + input.bits(u32::from(LENGTH_EXTRA[i]))? as usize;
                let d = usize::from(distances.decode(input)?);
                let distance = usize::from(*DISTANCE_BASE.get(d)?) + input.bits(u32::from(DISTANCE_EXTRA[d]))? as usize;
                if distance > out.len() || out.len() + len > max {
                    return None;
                }
                let from = out.len() - distance;
                // Byte by byte: a copy may read what it writes.
                for k in 0..len {
                    out.push(out[from + k]);
                }
            }
            _ => return None,
        }
    }
}

/// Adler-32 of `data`, as RFC 1950 checks a stream by.
fn adler32(data: &[u8]) -> u32 {
    const BASE: u32 = 65521;
    let (mut a, mut b) = (1u32, 0u32);
    // The most bytes summed before the sums could overflow.
    for chunk in data.chunks(5552) {
        for &byte in chunk {
            a += u32::from(byte);
            b += a;
        }
        (a, b) = (a % BASE, b % BASE);
    }
    b << 16 | a
}
