//! Whether something is signed with a key of Ed25519, as RFC 8032 tells it.
//! A Moonship that is one program alone has to know that of what it is to
//! become (`update::alone`), on a server too whose OpenSSL is of before 3.0
//! or is not there: so it needs nothing of the system for it. All that is
//! read here is public, and nothing here takes care to hide it.

/// A number modulo 2²⁵⁵ − 19, in five parts of 51 bits, each with a little
/// room above.
#[derive(Clone, Copy)]
struct Number([u64; 5]);

const PART: u64 = (1 << 51) - 1;

impl Number {
    const ZERO: Number = Number([0; 5]);
    const ONE: Number = Number([1, 0, 0, 0, 0]);

    const fn small(n: u64) -> Number {
        Number([n, 0, 0, 0, 0])
    }

    /// Of 32 bytes, the lowest first; the highest bit is not of it.
    fn read(bytes: &[u8; 32]) -> Number {
        let word = |at: usize| u64::from_le_bytes(bytes[at..at + 8].try_into().expect("eight bytes"));
        Number([word(0) & PART, word(6) >> 3 & PART, word(12) >> 6 & PART, word(19) >> 1 & PART, word(24) >> 12 & PART])
    }

    /// What goes over 51 bits in one part is of the next, and over the last
    /// one nineteen times of the first.
    fn carried(mut self) -> Number {
        let mut over = 0;
        for part in &mut self.0 {
            *part += over;
            over = *part >> 51;
            *part &= PART;
        }
        self.0[0] += over * 19;
        self.0[1] += self.0[0] >> 51;
        self.0[0] &= PART;
        self
    }

    fn plus(self, other: Number) -> Number {
        Number(std::array::from_fn(|at| self.0[at] + other.0[at])).carried()
    }

    fn minus(self, other: Number) -> Number {
        // Four times the modulus first, so that no part falls under nothing.
        const FOUR: [u64; 5] = [4 * (PART - 18), 4 * PART, 4 * PART, 4 * PART, 4 * PART];
        Number(std::array::from_fn(|at| self.0[at] + FOUR[at] - other.0[at])).carried()
    }

    fn times(self, other: Number) -> Number {
        let (a, b) = (self.0.map(u128::from), other.0.map(u128::from));
        let mut whole: [u128; 5] = std::array::from_fn(|at| (0..5).map(|i| if i <= at { a[i] * b[at - i] } else { 19 * a[i] * b[at + 5 - i] }).sum());
        let mut over = 0;
        for part in &mut whole {
            *part += over;
            over = *part >> 51;
            *part &= u128::from(PART);
        }
        whole[0] += over * 19;
        whole[1] += whole[0] >> 51;
        whole[0] &= u128::from(PART);
        Number(whole.map(|part| part as u64))
    }

    /// To the power of `exponent`, its lowest byte first.
    fn power(self, exponent: &[u8; 32]) -> Number {
        (0..256).rev().fold(Number::ONE, |all, bit| {
            let all = all.times(all);
            if bit_of(exponent, bit) { all.times(self) } else { all }
        })
    }

    fn inverse(self) -> Number {
        self.power(&exponent(0xeb, 0x7f))
    }

    /// The one way to write it.
    fn bytes(self) -> [u8; 32] {
        let mut parts = self.carried().carried().0;
        // It is below twice the modulus now: once less, where it is not
        // below that.
        let over = parts.iter().fold(19, |over, part| (part + over) >> 51);
        let mut add = 19 * over;
        for part in &mut parts {
            *part += add;
            add = *part >> 51;
            *part &= PART;
        }
        let mut bytes = [0; 32];
        for (at, part) in parts.into_iter().enumerate() {
            for bit in (0..51).filter(|bit| part >> bit & 1 == 1) {
                bytes[(at * 51 + bit) / 8] |= 1 << ((at * 51 + bit) % 8);
            }
        }
        bytes
    }

    fn same(self, other: Number) -> bool {
        self.bytes() == other.bytes()
    }

    fn odd(self) -> bool {
        self.bytes()[0] & 1 == 1
    }
}

/// A number with all bits set between its lowest byte and its highest one.
const fn exponent(lowest: u8, highest: u8) -> [u8; 32] {
    let mut bytes = [0xff; 32];
    bytes[0] = lowest;
    bytes[31] = highest;
    bytes
}

fn bit_of(bytes: &[u8; 32], bit: usize) -> bool {
    bytes[bit / 8] >> (bit % 8) & 1 == 1
}

/// The curve's own number, −121665 ∕ 121666.
fn curve() -> Number {
    Number::ZERO.minus(Number::small(121_665)).times(Number::small(121_666).inverse())
}

/// A point of the curve −x² + y² = 1 + dx²y², as (X : Y : Z : T) with
/// x = X∕Z, y = Y∕Z and xy = T∕Z.
#[derive(Clone, Copy)]
struct Point(Number, Number, Number, Number);

impl Point {
    const NONE: Point = Point(Number::ZERO, Number::ONE, Number::ONE, Number::ZERO);

    /// The point that 32 bytes name, its y and whether its x is odd: none
    /// where there is no such point, or where it is written another way than
    /// the one there is.
    fn read(bytes: &[u8; 32], curve: Number) -> Option<Point> {
        let (odd, y) = (bytes[31] >> 7 == 1, Number::read(bytes));
        let mut written = y.bytes();
        written[31] |= u8::from(odd) << 7;
        if written != *bytes {
            return None;
        }
        let square = y.times(y);
        let (u, v) = (square.minus(Number::ONE), square.times(curve).plus(Number::ONE));
        let cube = v.times(v).times(v);
        let mut x = u.times(cube).times(u.times(cube.times(cube).times(v)).power(&exponent(0xfd, 0x0f)));
        let is = v.times(x).times(x);
        if !is.same(u) {
            if !is.same(Number::ZERO.minus(u)) {
                return None;
            }
            // A root of −1.
            x = x.times(Number::small(2).power(&exponent(0xfb, 0x1f)));
        }
        if x.same(Number::ZERO) && odd {
            return None;
        }
        if x.odd() != odd {
            x = Number::ZERO.minus(x);
        }
        Some(Point(x, y, Number::ONE, x.times(y)))
    }

    fn plus(self, other: Point, curve: Number) -> Point {
        let a = self.1.minus(self.0).times(other.1.minus(other.0));
        let b = self.1.plus(self.0).times(other.1.plus(other.0));
        let c = self.3.times(other.3).times(curve);
        let d = self.2.times(other.2);
        let (e, f, g, h) = (b.minus(a), d.plus(d).minus(c.plus(c)), d.plus(d).plus(c.plus(c)), b.plus(a));
        Point(e.times(f), g.times(h), f.times(g), e.times(h))
    }

    fn turned(self) -> Point {
        Point(Number::ZERO.minus(self.0), self.1, self.2, Number::ZERO.minus(self.3))
    }

    fn bytes(self) -> [u8; 32] {
        let one = self.2.inverse();
        let mut bytes = self.1.times(one).bytes();
        bytes[31] |= u8::from(self.0.times(one).odd()) << 7;
        bytes
    }
}

/// How many points there are that the base leads to, its lowest bits first:
/// 2²⁵² + 27742317777372353535851937790883648493.
const ORDER: [u64; 4] = [0x5812_631a_5cf5_d3ed, 0x14de_f9de_a2f7_9cd6, 0, 0x1000_0000_0000_0000];

fn words(bytes: &[u8; 32]) -> [u64; 4] {
    std::array::from_fn(|at| u64::from_le_bytes(bytes[at * 8..at * 8 + 8].try_into().expect("eight bytes")))
}

fn below_order(words: &[u64; 4]) -> bool {
    words.iter().rev().lt(ORDER.iter().rev())
}

/// What is left of 64 bytes, the lowest first, once `ORDER` is taken from
/// them as often as it can be.
fn rest(bytes: &[u8; 64]) -> [u8; 32] {
    let mut rest = [0u64; 4];
    for bit in (0..512).rev() {
        let mut low = u64::from(bytes[bit / 8] >> (bit % 8) & 1);
        for word in &mut rest {
            (*word, low) = (*word << 1 | low, *word >> 63);
        }
        if !below_order(&rest) {
            let mut less = false;
            for (word, take) in rest.iter_mut().zip(ORDER) {
                let (once, under) = word.overflowing_sub(take);
                let (twice, again) = once.overflowing_sub(u64::from(less));
                (*word, less) = (twice, under | again);
            }
        }
    }
    let mut out = [0; 32];
    out.as_chunks_mut().0.iter_mut().zip(rest).for_each(|(bytes, word): (&mut [u8; 8], u64)| *bytes = word.to_le_bytes());
    out
}

/// Whether `signature` is one of `message` by `key`.
pub fn holds(key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let (Some(first), Some(last)) = (signature.first_chunk::<32>(), signature.last_chunk::<32>()) else { return false };
    // A second one could be made of the first otherwise.
    if !below_order(&words(last)) {
        return false;
    }
    let curve = curve();
    // Four fifths, with an even x.
    const BASE: [u8; 32] = {
        let mut bytes = [0x66; 32];
        bytes[0] = 0x58;
        bytes
    };
    let (Some(base), Some(by)) = (Point::read(&BASE, curve), Point::read(key, curve)) else { return false };
    let said = rest(&sha512(&[first.as_slice(), key, message].concat()));
    let by = by.turned();
    let point = (0..256).rev().fold(Point::NONE, |mut all, bit| {
        all = all.plus(all, curve);
        if bit_of(last, bit) {
            all = all.plus(base, curve);
        }
        if bit_of(&said, bit) { all.plus(by, curve) } else { all }
    });
    point.bytes() == *first
}

/// The 32 bytes of a public key as `openssl` writes it to a file: the last
/// of those that its one line holds.
pub fn key(pem: &str) -> Option<[u8; 32]> {
    let line = pem.lines().find(|line| !line.starts_with('-') && !line.is_empty())?;
    crate::resume::base64(line.as_bytes()).filter(|bytes| bytes.len() == 44)?.last_chunk().copied()
}

const ROUNDS: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4, 0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

/// SHA-512, as FIPS 180-4 tells it.
fn sha512(data: &[u8]) -> [u8; 64] {
    let mut state: [u64; 8] = [
        0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
    ];
    // A bit that ends it, and how many bits there were.
    let mut whole = data.to_vec();
    whole.push(0x80);
    whole.resize((data.len() + 17).next_multiple_of(128) - 16, 0);
    whole.extend((data.len() as u128 * 8).to_be_bytes());
    for block in whole.as_chunks::<128>().0 {
        let mut w = [0u64; 80];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks().0) {
            *word = u64::from_be_bytes(*bytes);
        }
        for i in 16..80 {
            let (a, b) = (w[i - 15], w[i - 2]);
            let a = a.rotate_right(1) ^ a.rotate_right(8) ^ (a >> 7);
            let b = b.rotate_right(19) ^ b.rotate_right(61) ^ (b >> 6);
            w[i] = w[i - 16].wrapping_add(a).wrapping_add(w[i - 7]).wrapping_add(b);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for (word, round) in w.into_iter().zip(ROUNDS) {
            let one = (e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41)).wrapping_add((e & f) ^ (!e & g));
            let one = one.wrapping_add(h).wrapping_add(round).wrapping_add(word);
            let two = (a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39)).wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (h, g, f, e, d, c, b, a) = (g, f, e, d.wrapping_add(one), c, b, a, one.wrapping_add(two));
        }
        for (word, more) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *word = word.wrapping_add(more);
        }
    }
    let mut digest = [0; 64];
    digest.as_chunks_mut().0.iter_mut().zip(state).for_each(|(bytes, word): (&mut [u8; 8], u64)| *bytes = word.to_be_bytes());
    digest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes<const N: usize>(hex: &str) -> [u8; N] {
        let read: Vec<u8> = (0..hex.len()).step_by(2).map(|at| u8::from_str_radix(&hex[at..at + 2], 16).unwrap()).collect();
        read.try_into().unwrap()
    }

    #[test]
    fn sha_512_is_that_of_fips_180_4() {
        assert_eq!(sha512(b"abc"), bytes("ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"));
        assert_eq!(sha512(b""), bytes("cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"));
        // One that needs a second block for its end alone.
        assert_eq!(sha512(b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"), bytes("8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"));
    }

    /// The first three of RFC 8032, 7.1.
    const KNOWN: [(&str, &str, &str); 3] = [
        ("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a", "", "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"),
        ("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c", "72", "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"),
        ("fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025", "af82", "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a"),
    ];

    #[test]
    fn a_signature_holds_for_its_key_and_its_message_alone() {
        for (key, message, signature) in KNOWN {
            let message: Vec<u8> = (0..message.len()).step_by(2).map(|at| u8::from_str_radix(&message[at..at + 2], 16).unwrap()).collect();
            let (key, signature) = (bytes::<32>(key), bytes::<64>(signature));
            assert!(holds(&key, &message, &signature));
            assert!(!holds(&key, &[message.as_slice(), b"x"].concat(), &signature));
            for bit in (0..512).step_by(7) {
                let mut other = signature;
                other[bit / 8] ^= 1 << (bit % 8);
                assert!(!holds(&key, &message, &other), "bit {bit}");
            }
            for bit in (0..256).step_by(5) {
                let mut other = key;
                other[bit / 8] ^= 1 << (bit % 8);
                assert!(!holds(&other, &message, &signature), "key bit {bit}");
            }
            // The same once more with the order added to its second half.
            let mut again = signature;
            let mut over = 0u128;
            for (at, add) in ORDER.into_iter().enumerate() {
                let word = &mut again[32 + at * 8..40 + at * 8];
                over += u128::from(u64::from_le_bytes((&*word).try_into().unwrap())) + u128::from(add);
                word.copy_from_slice(&(over as u64).to_le_bytes());
                over >>= 64;
            }
            assert!(!holds(&key, &message, &again));
        }
    }

    #[test]
    fn a_release_that_was_published_is_signed_with_the_key_of_this_repository() {
        let key = key(include_str!("../../../tools/linux-release.pem")).unwrap();
        let told = b"moonship-linux-x86_64-v1 0.46.0 141348460 e217915f74f783d4f58cc1378f20e1e5e77c22b191c3e603464348352097db98\n";
        let signature = bytes("e9f9f1b8ece3ef7d9ea449dce51f49d421b2b418b227ccc6858ecd2898156e2f020e6755d21529b19b8c3a5a4b79e1b027fbaaeddb6dce8503ced2a2aa40640b");
        assert!(holds(&key, told, &signature));
        assert!(!holds(&key, &told[..told.len() - 1], &signature));
        assert_eq!(super::key("-----BEGIN PUBLIC KEY-----\nMCow\n"), None);
    }
}
