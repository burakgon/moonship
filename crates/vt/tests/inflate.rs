//! Inflating zlib streams, as programs send images compressed: checked
//! against the operating system's own zlib.

use std::ffi::{c_int, c_ulong};

#[link(name = "z")]
unsafe extern "C" {
    fn compress2(dest: *mut u8, dest_len: *mut c_ulong, source: *const u8, source_len: c_ulong, level: c_int) -> c_int;
    fn compressBound(source_len: c_ulong) -> c_ulong;
}

/// `data` compressed by the system's zlib, at `level` (0 stores it).
fn compress(data: &[u8], level: i32) -> Vec<u8> {
    // SAFETY: a buffer of the bound zlib gives, and the length it holds.
    unsafe {
        let mut len = compressBound(data.len() as c_ulong);
        let mut out = vec![0u8; len as usize];
        assert_eq!(compress2(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as c_ulong, level), 0);
        out.truncate(len as usize);
        out
    }
}

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Bytes of every kind zlib codes differently: noise, a few letters
/// repeated near and far, long runs.
fn sample(random: &mut Random) -> Vec<u8> {
    let len = match random.below(4) {
        0 => random.below(16),
        1 => random.below(300),
        _ => random.below(70_000),
    };
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        match random.below(4) {
            0 => out.push(random.next() as u8),
            1 => out.extend(std::iter::repeat_n(random.next() as u8, 1 + random.below(300))),
            2 if out.len() > 4 => {
                let from = random.below(out.len());
                let take = (1 + random.below(258)).min(out.len() - from);
                out.extend_from_slice(&out[from..from + take].to_vec());
            }
            _ => out.push(b"abcde"[random.below(5)]),
        }
    }
    out.truncate(len);
    out
}

#[test]
fn a_stream_inflates_to_what_zlib_compressed() {
    let mut random = Random(7);
    for case in 0..400 {
        let data = sample(&mut random);
        let level = (case % 10) as i32;
        let compressed = compress(&data, level);
        assert_eq!(vt::inflate(&compressed, data.len()).as_deref(), Some(&data[..]), "case {case}, {} bytes at level {level}", data.len());
        // Not one byte more than allowed; nothing after the stream.
        if !data.is_empty() {
            assert_eq!(vt::inflate(&compressed, data.len() - 1), None, "case {case}");
        }
        assert_eq!(vt::inflate(&[&compressed[..], b"x"].concat(), data.len()), None, "case {case}");
    }
}

#[test]
fn a_stream_cut_short_or_spoiled_inflates_to_nothing_and_never_hangs() {
    let mut random = Random(11);
    for case in 0..60 {
        let data = sample(&mut random);
        let compressed = compress(&data, (case % 10) as i32);
        // Every stream cut short is none.
        for cut in 0..compressed.len() {
            assert_eq!(vt::inflate(&compressed[..cut], 1 << 20), None, "case {case} cut at {cut}");
        }
        // Spoiled anywhere, it is none, or at most what is allowed: the
        // checksum catches most, and nothing panics or runs away.
        for _ in 0..50 {
            let mut spoiled = compressed.clone();
            let at = random.below(spoiled.len());
            spoiled[at] ^= 1 << random.below(8);
            if let Some(out) = vt::inflate(&spoiled, 1 << 20) {
                assert!(out.len() <= 1 << 20);
            }
        }
    }
    // Bytes that are no stream at all: too short; a header whose check
    // fails; another method than deflate; a dictionary asked for.
    for bytes in [&b""[..], b"x", b"\x78", b"\x78\x9c", b"\x78\x9c\x03", b"\x78\x9d\x03\x00\x00\x00\x00\x01", b"\x79\x18\x03\x00\x00\x00\x00\x01", b"\x78\xbb\x03\x00\x00\x00\x00\x01"] {
        assert_eq!(vt::inflate(bytes, 1 << 20), None, "{bytes:?}");
    }
    // A checksum that does not hold, though every block reads.
    let data = b"some text, some text, some more text";
    let mut wrong = compress(data, 6);
    let last = wrong.len() - 1;
    wrong[last] ^= 1;
    assert_eq!(vt::inflate(&wrong, 1 << 20), None);
    // A stored block whose length's complement does not hold: the header,
    // the block's first byte, its length, then the complement.
    let mut stored = compress(data, 0);
    assert_eq!((stored[2], u16::from_le_bytes([stored[3], stored[4]])), (1, data.len() as u16));
    stored[5] ^= 1;
    assert_eq!(vt::inflate(&stored, 1 << 20), None);
    // Nothing, compressed, is nothing.
    assert_eq!(vt::inflate(b"\x78\x9c\x03\x00\x00\x00\x00\x01", 0), Some(Vec::new()));
}
