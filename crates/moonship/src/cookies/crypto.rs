//! What reading another browser's cookies takes of cryptography: SHA-1
//! and its HMAC for the key Chromium derives (PBKDF2, RFC 8018), and AES-128
//! in CBC mode (FIPS 197) for its values. Written here as `sys/sha256.rs`
//! is, for the same reason: Linux has no library every system shares.
//! Nothing here keeps a secret: it reads what the person's own browser keeps.

/// SHA-1, FIPS 180-4.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state: [u32; 5] = [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    let (blocks, rest) = data.as_chunks::<64>();
    blocks.iter().for_each(|block| sha1_block(&mut state, block));
    let mut last = [0u8; 128];
    last[..rest.len()].copy_from_slice(rest);
    last[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    last[end - 8..end].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    last[..end].as_chunks::<64>().0.iter().for_each(|block| sha1_block(&mut state, block));
    let mut digest = [0u8; 20];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    digest
}

fn sha1_block(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut w = [0u32; 80];
    for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for i in 16..80 {
        w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, word) in w.into_iter().enumerate() {
        let (f, k) = match i {
            0..20 => ((b & c) | (!b & d), 0x5a827999),
            20..40 => (b ^ c ^ d, 0x6ed9eba1),
            40..60 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
            _ => (b ^ c ^ d, 0xca62c1d6),
        };
        let next = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(word);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
    }
    for (word, more) in state.iter_mut().zip([a, b, c, d, e]) {
        *word = word.wrapping_add(more);
    }
}

/// HMAC-SHA1, RFC 2104.
fn hmac_sha1(key: &[u8], message: &[&[u8]]) -> [u8; 20] {
    let mut block = [0u8; 64];
    if key.len() > 64 {
        block[..20].copy_from_slice(&sha1(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let mut inner: Vec<u8> = block.iter().map(|b| b ^ 0x36).collect();
    message.iter().for_each(|part| inner.extend_from_slice(part));
    let mut outer: Vec<u8> = block.iter().map(|b| b ^ 0x5c).collect();
    outer.extend_from_slice(&sha1(&inner));
    sha1(&outer)
}

/// PBKDF2 with HMAC-SHA1, as Chromium derives the key of its cookies:
/// at most 20 bytes, which is all it ever asks.
pub fn pbkdf2_sha1(password: &[u8], salt: &[u8], rounds: u32, out: &mut [u8]) {
    for (block, chunk) in (1u32..).zip(out.chunks_mut(20)) {
        let mut u = hmac_sha1(password, &[salt, &block.to_be_bytes()]);
        let mut t = u;
        for _ in 1..rounds.max(1) {
            u = hmac_sha1(password, &[&u]);
            t.iter_mut().zip(u).for_each(|(a, b)| *a ^= b);
        }
        chunk.copy_from_slice(&t[..chunk.len()]);
    }
}

const SBOX: [u8; 256] = {
    // The S-box from its definition: the multiplicative inverse in GF(2^8)
    // and the affine map, as FIPS 197 section 5.1.1 gives it.
    let mut sbox = [0u8; 256];
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        // p times 3, q divided by 3.
        p ^= (p << 1) ^ if p & 0x80 != 0 { 0x1b } else { 0 };
        q ^= q << 1;
        q ^= q << 2;
        q ^= q << 4;
        if q & 0x80 != 0 {
            q ^= 0x09;
        }
        let x = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        sbox[p as usize] = x ^ 0x63;
        if p == 1 {
            break;
        }
    }
    sbox[0] = 0x63;
    sbox
};

const INVERSE: [u8; 256] = {
    let mut inverse = [0u8; 256];
    let mut i = 0;
    while i < 256 {
        inverse[SBOX[i] as usize] = i as u8;
        i += 1;
    }
    inverse
};

fn times(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut product) = (a, b, 0u8);
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = (a << 1) ^ if a & 0x80 != 0 { 0x1b } else { 0 };
        b >>= 1;
    }
    product
}

/// AES-128 with its round keys expanded.
pub struct Aes128 {
    rounds: [[u8; 16]; 11],
}

impl Aes128 {
    pub fn new(key: &[u8; 16]) -> Self {
        let mut words = [[0u8; 4]; 44];
        for (word, bytes) in words.iter_mut().zip(key.as_chunks::<4>().0) {
            *word = *bytes;
        }
        let mut rcon = 1u8;
        for i in 4..44 {
            let mut t = words[i - 1];
            if i % 4 == 0 {
                t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
                rcon = times(rcon, 2);
            }
            words[i] = [words[i - 4][0] ^ t[0], words[i - 4][1] ^ t[1], words[i - 4][2] ^ t[2], words[i - 4][3] ^ t[3]];
        }
        let mut rounds = [[0u8; 16]; 11];
        for (round, four) in rounds.iter_mut().zip(words.as_chunks::<4>().0) {
            for (bytes, word) in round.as_chunks_mut::<4>().0.iter_mut().zip(four) {
                *bytes = *word;
            }
        }
        Aes128 { rounds }
    }

    #[cfg(test)]
    pub fn encrypt(&self, block: &mut [u8; 16]) {
        let add = |block: &mut [u8; 16], key: &[u8; 16]| block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        add(block, &self.rounds[0]);
        for (round, key) in self.rounds.iter().enumerate().skip(1) {
            block.iter_mut().for_each(|b| *b = SBOX[*b as usize]);
            shift(block, false);
            if round < 10 {
                mix(block, [2, 3, 1, 1]);
            }
            add(block, key);
        }
    }

    pub fn decrypt(&self, block: &mut [u8; 16]) {
        let add = |block: &mut [u8; 16], key: &[u8; 16]| block.iter_mut().zip(key).for_each(|(b, k)| *b ^= k);
        add(block, &self.rounds[10]);
        for round in (0..10).rev() {
            shift(block, true);
            block.iter_mut().for_each(|b| *b = INVERSE[*b as usize]);
            add(block, &self.rounds[round]);
            if round > 0 {
                mix(block, [14, 11, 13, 9]);
            }
        }
    }
}

/// Rows shifted left, or right where `back`; the state is column-major.
fn shift(block: &mut [u8; 16], back: bool) {
    let before = *block;
    for row in 1..4 {
        for column in 0..4 {
            let from = if back { (column + 4 - row) % 4 } else { (column + row) % 4 };
            block[column * 4 + row] = before[from * 4 + row];
        }
    }
}

fn mix(block: &mut [u8; 16], [a, b, c, d]: [u8; 4]) {
    for column in block.as_chunks_mut::<4>().0 {
        let s = *column;
        for (row, out) in column.iter_mut().enumerate() {
            let k = |i: usize| s[(row + i) % 4];
            *out = times(k(0), a) ^ times(k(1), b) ^ times(k(2), c) ^ times(k(3), d);
        }
    }
}

/// AES-128-CBC decryption with PKCS#7 padding: the plaintext, or none
/// where the data is not whole blocks or its padding is wrong, as a wrong
/// key nearly always makes it.
pub fn decrypt_cbc(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
    if data.is_empty() || !data.len().is_multiple_of(16) {
        return None;
    }
    let aes = Aes128::new(key);
    let mut out = Vec::with_capacity(data.len());
    let mut previous = *iv;
    for chunk in data.as_chunks::<16>().0 {
        let mut block = *chunk;
        aes.decrypt(&mut block);
        block.iter_mut().zip(previous).for_each(|(b, p)| *b ^= p);
        out.extend_from_slice(&block);
        previous = *chunk;
    }
    let pad = *out.last()? as usize;
    if !(1..=16).contains(&pad) || out.len() < pad || !out[out.len() - pad..].iter().all(|&b| b as usize == pad) {
        return None;
    }
    out.truncate(out.len() - pad);
    Some(out)
}

/// AES-128-CBC encryption with PKCS#7 padding, for tests that make the
/// files a browser would.
#[cfg(test)]
pub fn encrypt_cbc(key: &[u8; 16], iv: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let aes = Aes128::new(key);
    let pad = 16 - data.len() % 16;
    let mut padded = data.to_vec();
    padded.extend(std::iter::repeat_n(pad as u8, pad));
    let mut previous = *iv;
    let mut out = Vec::new();
    for chunk in padded.as_chunks::<16>().0 {
        let mut block = *chunk;
        block.iter_mut().zip(previous).for_each(|(b, p)| *b ^= p);
        aes.encrypt(&mut block);
        out.extend_from_slice(&block);
        previous = block;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn digests_keys_and_blocks_are_those_the_standards_give() {
        assert_eq!(hex(&sha1(b"abc")), "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(hex(&sha1(b"")), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(&sha1(&[b'a'; 1_000_000])), "34aa973cd4c4daa4f61eeb2bdbad27316534016f");
        // RFC 6070.
        let mut key = [0u8; 20];
        pbkdf2_sha1(b"password", b"salt", 1, &mut key);
        assert_eq!(hex(&key), "0c60c80f961f0e71f3a9b524af6012062fe037a6");
        pbkdf2_sha1(b"password", b"salt", 4096, &mut key);
        assert_eq!(hex(&key), "4b007901b765489abead49d926f721d065a429c1");
        let mut long = [0u8; 25];
        pbkdf2_sha1(b"passwordPASSWORDpassword", b"saltSALTsaltSALTsaltSALTsaltSALTsalt", 4096, &mut long);
        assert_eq!(hex(&long), "3d2eec4fe41c849b80c8d83662c0e44a8b291a964cf2f07038");
        // FIPS 197, appendix C.1.
        let key: [u8; 16] = std::array::from_fn(|i| i as u8);
        let aes = Aes128::new(&key);
        let mut block: [u8; 16] = std::array::from_fn(|i| (i as u8) * 0x11);
        aes.encrypt(&mut block);
        assert_eq!(hex(&block), "69c4e0d86a7b0430d8cdb78070b4c55a");
        aes.decrypt(&mut block);
        assert_eq!(hex(&block), "00112233445566778899aabbccddeeff");
        // Round trips of every length around a block, and a wrong key.
        let iv = [b' '; 16];
        for n in 0..40 {
            let text: Vec<u8> = (0..n).map(|i| (i * 13 + 7) as u8).collect();
            let sealed = encrypt_cbc(&key, &iv, &text);
            assert_eq!(decrypt_cbc(&key, &iv, &sealed).as_deref(), Some(&text[..]));
        }
        let sealed = encrypt_cbc(&key, &iv, b"session=1234");
        let wrong = [9u8; 16];
        assert_ne!(decrypt_cbc(&wrong, &iv, &sealed).as_deref(), Some(&b"session=1234"[..]));
        assert_eq!(decrypt_cbc(&key, &iv, &sealed[..15]), None);
    }
}
