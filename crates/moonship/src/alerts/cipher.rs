//! ChaCha20-Poly1305 as RFC 8439 has it, for the box an alert to a phone
//! travels in. Written here as `sys/sha256.rs` is, for the same reason:
//! Linux has no library every system shares. The phones open with their
//! system's own. Its tests are the RFC's examples, all of them
//! (`tests/alerts/rfc8439.json`).
//!
//! Neither a branch nor an index depends on the key or on what is locked:
//! additions, exclusive ors, turns by a fixed count and products of numbers
//! that fit their words, so that its time tells nothing.

/// What a key is long, and what makes a box differ from every other under
/// the same key: never twice the same for one key.
pub const KEY: usize = 32;
pub const NONCE: usize = 12;
/// What proves a box whole and by whoever has the key: never cut shorter.
pub const TAG: usize = 16;

/// A quarter round on the words `at` names (section 2.1).
fn quarter(state: &mut [u32; 16], at: [usize; 4]) {
    let [a, b, c, d] = at;
    for (turn, other) in [(16, 12), (8, 7)] {
        state[a] = state[a].wrapping_add(state[b]);
        state[d] = (state[d] ^ state[a]).rotate_left(turn);
        state[c] = state[c].wrapping_add(state[d]);
        state[b] = (state[b] ^ state[c]).rotate_left(other);
    }
}

/// The four little-endian bytes of `bytes` from `at`.
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The block of the key's stream with this number (section 2.3).
fn block(key: &[u8; KEY], nonce: &[u8; NONCE], number: u32) -> [u8; 64] {
    let mut first = [0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574, 0, 0, 0, 0, 0, 0, 0, 0, number, 0, 0, 0];
    for i in 0..8 {
        first[4 + i] = word(key, i * 4);
    }
    for i in 0..3 {
        first[13 + i] = word(nonce, i * 4);
    }
    let mut state = first;
    for _ in 0..10 {
        for column in 0..4 {
            quarter(&mut state, [column, column + 4, column + 8, column + 12]);
        }
        for diagonal in 0..4 {
            quarter(&mut state, [diagonal, (diagonal + 1) % 4 + 4, (diagonal + 2) % 4 + 8, (diagonal + 3) % 4 + 12]);
        }
    }
    let mut out = [0; 64];
    for (i, bytes) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        *bytes = state[i].wrapping_add(first[i]).to_le_bytes();
    }
    out
}

/// Turns `text` into its cipher, or back, with the key's stream from the
/// block with this number on (section 2.4).
fn turn(key: &[u8; KEY], nonce: &[u8; NONCE], number: u32, text: &mut [u8]) {
    for (number, chunk) in (number..).zip(text.chunks_mut(64)) {
        for (byte, stream) in chunk.iter_mut().zip(block(key, nonce, number)) {
            *byte ^= stream;
        }
    }
}

/// The tag of `text` under a key used once (section 2.5): the text's
/// blocks as the figures of a number, evaluated at `r` modulo 2^130 - 5,
/// and `s` added. The number is kept in five parts of 26 bits, whose
/// products and their sums fit 64.
fn tag(once: &[u8; KEY], text: &[u8]) -> [u8; TAG] {
    const PART: u32 = (1 << 26) - 1;
    // The 128 bits from `at`, as five parts.
    let parts = |bytes: &[u8]| [word(bytes, 0) & PART, word(bytes, 3) >> 2 & PART, word(bytes, 6) >> 4 & PART, word(bytes, 9) >> 6 & PART, word(bytes, 12) >> 8];
    // Some bits of `r` are always clear, which its products count on.
    let clear = [0x3ff_ffff, 0x3ff_ff03, 0x3ff_c0ff, 0x3f0_3fff, 0x00f_ffff];
    let r: [u32; 5] = std::array::from_fn(|i| parts(once)[i] & clear[i]);
    let mut sum = [0u32; 5];
    for chunk in text.chunks(16) {
        let mut whole = [0; 17];
        whole[..chunk.len()].copy_from_slice(chunk);
        whole[chunk.len()] = 1;
        let mut more = parts(&whole);
        more[4] |= u32::from(whole[16]) << 24;
        sum = std::array::from_fn(|i| sum[i] + more[i]);
        // Times `r`: what stands above 2^130 counts five times below it.
        let mut product: [u64; 5] = std::array::from_fn(|to| {
            (0..5).map(|i| if i <= to { u64::from(sum[i]) * u64::from(r[to - i]) } else { u64::from(sum[i]) * u64::from(r[to + 5 - i] * 5) }).sum()
        });
        for i in 0..4 {
            product[i + 1] += product[i] >> 26;
        }
        let over = product[4] >> 26;
        sum = std::array::from_fn(|i| product[i] as u32 & PART);
        sum[0] += over as u32 * 5;
        sum[1] += sum[0] >> 26;
        sum[0] &= PART;
    }
    // Each part under 2^26, and so the number under 2^130: a second time
    // for what the first brought around from its end.
    for _ in 0..2 {
        for i in 0..4 {
            sum[i + 1] += sum[i] >> 26;
            sum[i] &= PART;
        }
        sum[0] += (sum[4] >> 26) * 5;
        sum[4] &= PART;
    }
    // Less 2^130 - 5 where it is that or more: both are made, and a mask
    // of all ones or none takes one.
    let mut less = sum;
    less[0] += 5;
    for i in 0..4 {
        less[i + 1] += less[i] >> 26;
        less[i] &= PART;
    }
    let takes = (less[4] >> 26).wrapping_neg();
    less[4] &= PART;
    let sum: [u32; 5] = std::array::from_fn(|i| sum[i] & !takes | less[i] & takes);
    let words = [sum[0] | sum[1] << 26, sum[1] >> 6 | sum[2] << 20, sum[2] >> 12 | sum[3] << 14, sum[3] >> 18 | sum[4] << 8];
    let mut out = [0; TAG];
    let mut carry = 0;
    for (i, bytes) in out.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        carry = (carry >> 32) + u64::from(words[i]) + u64::from(word(once, 16 + i * 4));
        *bytes = (carry as u32).to_le_bytes();
    }
    out
}

/// The key a box's tag is made with, once: the start of the stream's first
/// block (section 2.6).
fn once(key: &[u8; KEY], nonce: &[u8; NONCE]) -> [u8; KEY] {
    let block = block(key, nonce, 0);
    std::array::from_fn(|i| block[i])
}

/// What the tag of a box is of (section 2.8): what stands beside it, the
/// cipher, each filled to sixteen bytes, and how long both are.
fn proven(beside: &[u8], cipher: &[u8]) -> Vec<u8> {
    let mut all = Vec::with_capacity(beside.len() + cipher.len() + 48);
    for part in [beside, cipher] {
        all.extend_from_slice(part);
        all.resize(all.len().next_multiple_of(16), 0);
    }
    all.extend_from_slice(&(beside.len() as u64).to_le_bytes());
    all.extend_from_slice(&(cipher.len() as u64).to_le_bytes());
    all
}

/// Locks `text`: its cipher and then its tag, which also proves `beside`,
/// sent in the open. A `nonce` is used once for a key, ever.
pub fn seal(key: &[u8; KEY], nonce: &[u8; NONCE], beside: &[u8], text: &[u8]) -> Vec<u8> {
    let mut sealed = text.to_vec();
    turn(key, nonce, 1, &mut sealed);
    let tag = tag(&once(key, nonce), &proven(beside, &sealed));
    sealed.extend_from_slice(&tag);
    sealed
}

/// Opens what `seal` locked: nothing where a byte of it, of `beside` or of
/// the key is another. A Core only locks; the phones open.
#[cfg(test)]
pub fn open(key: &[u8; KEY], nonce: &[u8; NONCE], beside: &[u8], sealed: &[u8]) -> Option<Vec<u8>> {
    let (cipher, told) = sealed.split_last_chunk::<TAG>()?;
    if !same(&tag(&once(key, nonce), &proven(beside, cipher)), told) {
        return None;
    }
    let mut text = cipher.to_vec();
    turn(key, nonce, 1, &mut text);
    Some(text)
}

/// Whether two tags are the same, in a time that does not tell how far
/// they are: every byte is looked at, whatever the ones before were.
#[cfg(test)]
fn same(a: &[u8; TAG], b: &[u8; TAG]) -> bool {
    std::hint::black_box(a.iter().zip(b).fold(0, |other, (a, b)| other | (a ^ b))) == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::js::J;

    fn bytes(case: &J, name: &str) -> Vec<u8> {
        let hex = case.str(name).unwrap_or_else(|| panic!("{case:?} has no {name}"));
        (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect()
    }

    fn fixed<const N: usize>(case: &J, name: &str) -> [u8; N] {
        bytes(case, name).try_into().unwrap()
    }

    /// Every example of the RFC, of each part by itself and of the whole:
    /// a cipher that is wrong anywhere locks boxes no phone opens, or that
    /// others do.
    #[test]
    fn every_example_of_the_rfc_comes_out_as_it_says() {
        let all = J::parse(include_str!("../../tests/alerts/rfc8439.json")).unwrap();
        let of = |case: &J| case.str("of").unwrap().to_owned();
        assert_eq!(["blocks", "texts", "tags", "once", "whole"].map(|part| all.arr(part).len()), [6, 4, 12, 4, 2]);
        for case in all.arr("blocks") {
            let number = case.num("counter").unwrap() as u32;
            assert_eq!(block(&fixed(case, "key"), &fixed(case, "nonce"), number).to_vec(), bytes(case, "stream"), "{}", of(case));
        }
        for case in all.arr("texts") {
            let mut text = bytes(case, "text");
            turn(&fixed(case, "key"), &fixed(case, "nonce"), case.num("counter").unwrap() as u32, &mut text);
            assert_eq!(text, bytes(case, "sealed"), "{}", of(case));
        }
        for case in all.arr("tags") {
            assert_eq!(tag(&fixed(case, "key"), &bytes(case, "text")).to_vec(), bytes(case, "tag"), "{}", of(case));
        }
        for case in all.arr("once") {
            assert_eq!(once(&fixed(case, "key"), &fixed(case, "nonce")).to_vec(), bytes(case, "once"), "{}", of(case));
        }
        for case in all.arr("whole") {
            let (key, nonce, beside, text) = (fixed(case, "key"), fixed(case, "nonce"), bytes(case, "beside"), bytes(case, "text"));
            let whole = [bytes(case, "sealed"), bytes(case, "tag")].concat();
            assert_eq!(seal(&key, &nonce, &beside, &text), whole, "{}", of(case));
            assert_eq!(open(&key, &nonce, &beside, &whole), Some(text), "{}", of(case));
        }
    }

    /// Whatever of a box is another, even one bit, it does not open: a
    /// relay, or anyone on the way, changes nothing of what a phone shows.
    #[test]
    fn a_box_with_one_bit_changed_anywhere_does_not_open() {
        let (key, nonce) = ([7; KEY], [9; NONCE]);
        let sealed = seal(&key, &nonce, &[1], b"An agent asks you");
        assert_eq!(open(&key, &nonce, &[1], &sealed).as_deref(), Some(&b"An agent asks you"[..]));
        for bit in 0..sealed.len() * 8 {
            let mut other = sealed.clone();
            other[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(open(&key, &nonce, &[1], &other), None, "bit {bit}");
        }
        for bit in 0..KEY * 8 {
            let mut other = key;
            other[bit / 8] ^= 1 << (bit % 8);
            assert_eq!(open(&other, &nonce, &[1], &sealed), None, "bit {bit} of the key");
        }
        assert_eq!(open(&key, &[8; NONCE], &[1], &sealed), None);
        assert_eq!(open(&key, &nonce, &[2], &sealed), None, "what stands beside it is proven too");
        assert_eq!(open(&key, &nonce, &[], &sealed), None);
        // Cut short, even to nothing, and with more at its end.
        for end in 0..sealed.len() {
            assert_eq!(open(&key, &nonce, &[1], &sealed[..end]), None, "{end}");
        }
        assert_eq!(open(&key, &nonce, &[1], &[sealed.as_slice(), &[0]].concat()), None);
    }
}
