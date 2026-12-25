//! QR Model 2, byte mode, error correction M. A public connection
//! card fits version 11 or 13. Both use three alignment centers on
//! each axis and a 16-bit length. No image file or network is needed.

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Code {
    pub side: usize,
    pub modules: Vec<bool>,
}

#[derive(Clone, Copy)]
struct Spec {
    version: usize,
    data: usize,
    blocks: usize,
    parity: usize,
}

const SMALL: Spec = Spec {
    version: 11,
    data: 254,
    blocks: 5,
    parity: 30,
};
const LARGE: Spec = Spec {
    version: 13,
    data: 334,
    blocks: 9,
    parity: 22,
};

impl Code {
    pub fn fits(bytes: usize) -> bool {
        bytes <= LARGE.data - 3
    }

    pub fn encode(payload: &[u8]) -> Option<Self> {
        let spec = [SMALL, LARGE]
            .into_iter()
            .find(|s| payload.len() <= s.data - 3)?;
        let layout = Layout::new(spec, payload);
        (0..8)
            .map(|mask| layout.masked(mask))
            .min_by_key(Code::penalty)
    }

    fn penalty(&self) -> usize {
        let n = self.side;
        let at = |x: usize, y: usize| self.modules[y * n + x];
        let mut total = 0;
        for i in 0..n {
            for vertical in [false, true] {
                let mut last = false;
                let mut run = 0;
                let mut pattern = 0;
                for j in 0..n {
                    let dark = if vertical { at(i, j) } else { at(j, i) };
                    run = if dark == last { run + 1 } else { 1 };
                    last = dark;
                    total += match run {
                        5 => 3,
                        6.. => 1,
                        _ => 0,
                    };
                    pattern = ((pattern << 1) | usize::from(dark)) & 0x7ff;
                    // Finder-like stripes preceded or followed by four light modules.
                    if j >= 10 && matches!(pattern, 0b10111010000 | 0b00001011101) {
                        total += 40;
                    }
                }
            }
        }
        for y in 1..n {
            for x in 1..n {
                let a = at(x, y);
                if a == at(x - 1, y) && a == at(x, y - 1) && a == at(x - 1, y - 1) {
                    total += 3;
                }
            }
        }
        let dark = self.modules.iter().filter(|&&m| m).count();
        total + (dark * 20).abs_diff(n * n * 10) / (n * n) * 10
    }
}

/// Multiply in GF(256), reducing by x⁸ + x⁴ + x³ + x² + 1.
fn multiply(mut a: u8, mut b: u8) -> u8 {
    let mut product = 0;
    while b != 0 {
        if b & 1 != 0 {
            product ^= a;
        }
        a = (a << 1) ^ if a & 128 != 0 { 0x1d } else { 0 };
        b >>= 1;
    }
    product
}

fn interleave(s: Spec, payload: &[u8]) -> Vec<u8> {
    // 0100, big-endian byte count, data, 0000, alternating fill bytes.
    let len = payload.len();
    let mut data = vec![0x40 | (len >> 12) as u8, (len >> 4) as u8];
    let mut tail = (len as u8) << 4;
    for byte in payload {
        data.push(tail | (byte >> 4));
        tail = byte << 4;
    }
    data.push(tail);
    data.extend([0xec, 0x11].into_iter().cycle().take(s.data - data.len()));

    // Reed–Solomon generator with consecutive powers of 2 as roots.
    let mut generator = vec![1];
    let mut root = 1;
    for _ in 0..s.parity {
        generator.push(0);
        for j in (1..generator.len()).rev() {
            generator[j] ^= multiply(generator[j - 1], root);
        }
        root = multiply(root, 2);
    }
    // The last blocks have one more data byte. Interleave data columns
    // first, followed by the parity columns of every block.
    let short = s.data / s.blocks;
    let mut result = vec![0; s.data + s.parity * s.blocks];
    let mut start = 0;
    for block in 0..s.blocks {
        let count = short + usize::from(block >= s.blocks - s.data % s.blocks);
        let mut parity = vec![0; s.parity];
        for (column, &byte) in data[start..start + count].iter().enumerate() {
            let target = if column == short {
                s.data - s.blocks + block
            } else {
                column * s.blocks + block
            };
            result[target] = byte;
            let factor = byte ^ parity[0];
            parity.rotate_left(1);
            parity[s.parity - 1] = 0;
            for (dest, &coef) in parity.iter_mut().zip(&generator[1..]) {
                *dest ^= multiply(factor, coef);
            }
        }
        for (column, &byte) in parity.iter().enumerate() {
            result[s.data + column * s.blocks + block] = byte;
        }
        start += count;
    }
    result
}

fn protected(value: usize, bits: usize, polynomial: usize) -> usize {
    let mut remainder = value;
    for _ in 0..bits {
        remainder <<= 1;
        if remainder & (1 << bits) != 0 {
            remainder ^= polynomial;
        }
    }
    (value << bits) | remainder
}

struct Layout {
    side: usize,
    base: Vec<bool>,
    data: Vec<(usize, usize, bool)>,
}

impl Layout {
    fn new(spec: Spec, payload: &[u8]) -> Self {
        let n = 17 + 4 * spec.version;
        let mut cells = vec![None; n * n];
        let mut set = |x: usize, y: usize, dark| cells[y * n + x] = Some(dark);
        for i in 0..n {
            set(6, i, i % 2 == 0);
            set(i, 6, i % 2 == 0);
        }
        for (cx, cy) in [(3, 3), (n - 4, 3), (3, n - 4)] {
            for y in cy.saturating_sub(4)..=(cy + 4).min(n - 1) {
                for x in cx.saturating_sub(4)..=(cx + 4).min(n - 1) {
                    set(
                        x,
                        y,
                        matches!(x.abs_diff(cx).max(y.abs_diff(cy)), 0..=1 | 3),
                    );
                }
            }
        }
        let centers = [6, n / 2, n - 7];
        for cy in centers {
            for cx in centers {
                if (cx == 6 && cy != n / 2) || (cy == 6 && cx == n - 7) {
                    continue;
                }
                for y in cy - 2..=cy + 2 {
                    for x in cx - 2..=cx + 2 {
                        set(x, y, x.abs_diff(cx).max(y.abs_diff(cy)) != 1);
                    }
                }
            }
        }
        let version = protected(spec.version, 12, 0x1f25);
        for i in 0..18 {
            let (a, b) = (n - 11 + i % 3, i / 3);
            let dark = version & (1 << i) != 0;
            set(a, b, dark);
            set(b, a, dark);
        }
        Self::format(n, 0, set);
        let bytes = interleave(spec, payload);
        let mut data = Vec::with_capacity(bytes.len() * 8);
        let mut right = n - 1;
        let mut upwards = true;
        while right > 0 {
            if right == 6 {
                right -= 1;
            }
            for row in 0..n {
                let y = if upwards { n - 1 - row } else { row };
                for x in [right, right - 1] {
                    if cells[y * n + x].is_none() {
                        let bit = data.len();
                        let dark = bytes[bit / 8] & (0x80 >> (bit % 8)) != 0;
                        data.push((x, y, dark));
                    }
                }
            }
            upwards = !upwards;
            right = right.saturating_sub(2);
        }
        debug_assert_eq!(data.len(), bytes.len() * 8);
        Self {
            side: n,
            base: cells.into_iter().map(Option::unwrap_or_default).collect(),
            data,
        }
    }

    fn format(n: usize, mask: usize, mut set: impl FnMut(usize, usize, bool)) {
        // Error correction M is 00 in the two high format bits.
        let info = protected(mask, 10, 0x537) ^ 0x5412;
        for i in 0..15 {
            let bit = info & (1 << i) != 0;
            match i {
                0..=5 => set(8, i, bit),
                6..=7 => set(8, i + 1, bit),
                8 => set(7, 8, bit),
                _ => set(14 - i, 8, bit),
            }
            if i < 8 {
                set(n - 1 - i, 8, bit);
            } else {
                set(8, n - 15 + i, bit);
            }
        }
        set(8, n - 8, true);
    }

    fn masked(&self, mask: usize) -> Code {
        let side = self.side;
        let mut modules = self.base.clone();
        Self::format(side, mask, |x, y, dark| modules[y * side + x] = dark);
        for &(x, y, dark) in &self.data {
            let flip = match mask {
                0 => (x + y) % 2 == 0,
                1 => y % 2 == 0,
                2 => x % 3 == 0,
                3 => (x + y) % 3 == 0,
                4 => (y / 2 + x / 3) % 2 == 0,
                5 => x * y % 2 + x * y % 3 == 0,
                6 => (x * y % 2 + x * y % 3) % 2 == 0,
                _ => ((x + y) % 2 + x * y % 3) % 2 == 0,
            };
            modules[y * side + x] = dark ^ flip;
        }
        Code { side, modules }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn byte_mode_matches_independent_matrices_even_at_capacity() {
        // SHA-256 of row-major 0/1 bytes from python-qrcode 8.2, M, mask 3,
        // no border or segmentation. Tests the actual pixels we present.
        for (spec, data, expected) in [
            (
                SMALL,
                b"Moonship".to_vec(),
                "fe1a3451f48582835bff2d9ab9b15a6c88dea9f0514c735bfa1ea524aa9c45f0",
            ),
            (
                SMALL,
                (0u8..251).collect(),
                "37eb0d04b929efd03e2db41a15e45831d11d19275268eb6d49bbbeed89f3296c",
            ),
            (
                LARGE,
                b"Moonship".to_vec(),
                "016eb1982cc9f14ed53cd90b7f096dbb72bb94561abd9aecb03147456fd87de8",
            ),
            (
                LARGE,
                (0..331).map(|n| (n * 19 + 41) as u8).collect(),
                "41d2b56e8c887118b513a26ad951b744096f0105a4b9727cd77485464e02cd44",
            ),
        ] {
            let code = Layout::new(spec, &data).masked(3);
            let bytes: Vec<_> = code.modules.into_iter().map(u8::from).collect();
            let digest = crate::sys::sha256(&bytes);
            let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, expected);
        }
    }

    #[test]
    fn chooses_the_smallest_supported_code_and_never_truncates() {
        assert_eq!(Code::encode(&[0; 251]).unwrap().side, 61);
        assert_eq!(Code::encode(&[0; 252]).unwrap().side, 69);
        assert_eq!(Code::encode(&[0; 331]).unwrap().side, 69);
        assert!(Code::encode(&[0; 332]).is_none());
    }
}
