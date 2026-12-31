//! A film of a device's screen, written as its pictures come: the encoded
//! pictures one after the other, and at the end the table that says where
//! each lies and how long it stands (ISO 14496-12 and -15).
use super::wire::Encoded;
use std::fs::File;
use std::io::{self, BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

/// Times in it are in millionths of a second.
const SCALE: u32 = 1_000_000;

struct Sample {
    size: u32,
    micros: u64,
    whole: bool,
    /// Which of the looks below, from 1.
    look: u32,
}

/// What a decoder needs first, and how large its pictures are.
struct Look {
    setup: Vec<Vec<u8>>,
    width: u16,
    height: u16,
}

pub struct Film {
    out: BufWriter<File>,
    samples: Vec<Sample>,
    looks: Vec<Look>,
    size: (u16, u16),
    written: u64,
}

fn boxed(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let length = 8 + parts.iter().map(|part| part.len()).sum::<usize>();
    let mut out = Vec::with_capacity(length);
    out.extend((length as u32).to_be_bytes());
    out.extend(kind);
    parts.iter().for_each(|part| out.extend_from_slice(part));
    out
}

/// One whose first four bytes are its version and flags.
fn full(kind: &[u8; 4], flags: u32, words: &[u32], more: &[u8]) -> Vec<u8> {
    let mut body = flags.to_be_bytes().to_vec();
    words.iter().for_each(|word| body.extend(word.to_be_bytes()));
    boxed(kind, &[&body, more])
}

/// How a picture lies: as it is.
const PLAIN: [u32; 9] = [0x1_0000, 0, 0, 0, 0x1_0000, 0, 0, 0, 0x4000_0000];

impl Film {
    pub fn new(path: &Path, width: u32, height: u32) -> io::Result<Self> {
        let mut out = BufWriter::with_capacity(1 << 18, File::create(path)?);
        let kind = boxed(b"ftyp", &[b"isom", &512u32.to_be_bytes(), b"isomiso2avc1mp41"]);
        out.write_all(&kind)?;
        // How long the pictures are in all is written at the end.
        out.write_all(&1u32.to_be_bytes())?;
        out.write_all(b"mdat")?;
        out.write_all(&0u64.to_be_bytes())?;
        Ok(Self { out, samples: Vec::new(), looks: Vec::new(), size: (width as u16, height as u16), written: 0 })
    }

    /// From now on its pictures are of another size: it was turned.
    pub fn turned(&mut self, width: u32, height: u32) {
        self.size = (width as u16, height as u16);
    }

    pub fn add(&mut self, picture: &Encoded) -> io::Result<()> {
        if !picture.setup.is_empty() && self.looks.last().is_none_or(|look| look.setup != picture.setup) {
            self.looks.push(Look { setup: picture.setup.clone(), width: self.size.0, height: self.size.1 });
        }
        // Nothing can be made of one that goes on from another.
        if self.looks.is_empty() {
            return Ok(());
        }
        self.out.write_all(&picture.units)?;
        self.written += picture.units.len() as u64;
        let last = self.samples.last().map_or(0, |last| last.micros + 1);
        self.samples.push(Sample { size: picture.units.len() as u32, micros: picture.micros.max(last), whole: !picture.setup.is_empty(), look: self.looks.len() as u32 });
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        self.samples.is_empty()
    }

    /// The last picture stands until `micros`.
    pub fn end(mut self, micros: u64) -> io::Result<()> {
        let table = self.table(micros);
        self.out.write_all(&table)?;
        self.out.flush()?;
        let mut file = self.out.into_inner().map_err(|why| why.into_error())?;
        file.seek(SeekFrom::Start(24 + 8 + 8))?;
        file.write_all(&(self.written + 16).to_be_bytes())?;
        file.sync_all()
    }

    fn table(&self, end: u64) -> Vec<u8> {
        let count = self.samples.len();
        let lasts = |at: usize| {
            let next = self.samples.get(at + 1).map_or(end, |next| next.micros);
            next.saturating_sub(self.samples[at].micros).clamp(1, u32::MAX.into()) as u32
        };
        let whole: u64 = (0..count).map(|at| u64::from(lasts(at))).sum();
        // One that stands as long as the one before it goes with it.
        let mut times: Vec<[u32; 2]> = Vec::new();
        for lasts in (0..count).map(lasts) {
            match times.last_mut() {
                Some([many, each]) if *each == lasts => *many += 1,
                _ => times.push([1, lasts]),
            }
        }
        // One part of the file for each look.
        let (mut parts, mut places) = (Vec::new(), Vec::new());
        let mut at = 40 + 8;
        for (n, sample) in self.samples.iter().enumerate() {
            if n == 0 || self.samples[n - 1].look != sample.look {
                let many = self.samples[n..].iter().take_while(|next| next.look == sample.look).count() as u32;
                parts.push([parts.len() as u32 + 1, many, sample.look]);
                places.push(at);
            }
            at += u64::from(sample.size);
        }
        let numbers = |all: Vec<u32>| all.iter().flat_map(|n| n.to_be_bytes()).collect::<Vec<u8>>();
        let keys: Vec<u32> = self.samples.iter().enumerate().filter(|(_, sample)| sample.whole).map(|(n, _)| n as u32 + 1).collect();
        let looks: Vec<u8> = self.looks.iter().flat_map(Look::entry).collect();
        let table = boxed(
            b"stbl",
            &[
                &full(b"stsd", 0, &[self.looks.len() as u32], &looks),
                &full(b"stts", 0, &[times.len() as u32], &numbers(times.concat())),
                &full(b"stss", 0, &[keys.len() as u32], &numbers(keys)),
                &full(b"stsc", 0, &[parts.len() as u32], &numbers(parts.concat())),
                &full(b"stsz", 0, &[0, count as u32], &numbers(self.samples.iter().map(|sample| sample.size).collect())),
                &full(b"co64", 0, &[places.len() as u32], &places.iter().flat_map(|at| at.to_be_bytes()).collect::<Vec<u8>>()),
            ],
        );
        let here = boxed(b"dinf", &[&full(b"dref", 0, &[1], &full(b"url ", 1, &[], &[]))]);
        let media = boxed(b"minf", &[&full(b"vmhd", 1, &[0, 0], &[]), &here, &table]);
        let kind = [&b"\0\0\0\0vide"[..], &[0; 12], b"Moonship\0"].concat();
        // Longer than that many millionths of a second goes in 64 bits.
        let long = |kind: &[u8; 4], before: &[u8], after: &[u8]| {
            let mut body = vec![1, 0, 0, 0];
            body.extend([0; 16]);
            body.extend(before);
            body.extend(whole.to_be_bytes());
            body.extend(after);
            boxed(kind, &[&body])
        };
        let media = boxed(b"mdia", &[&long(b"mdhd", &SCALE.to_be_bytes(), &[0x55, 0xc4, 0, 0]), &full(b"hdlr", 0, &[], &kind), &media]);
        let (width, height) = self.looks.first().map_or(self.size, |look| (look.width, look.height));
        let lies = numbers(PLAIN.to_vec());
        let mut shown = [0; 16].to_vec();
        shown.extend(&lies);
        shown.extend((u32::from(width) << 16).to_be_bytes());
        shown.extend((u32::from(height) << 16).to_be_bytes());
        let mut track = long(b"tkhd", &[0, 0, 0, 1, 0, 0, 0, 0], &shown);
        track[11] = 3; // It is used, and shown.
        let mut rest = [&0x1_0000u32.to_be_bytes()[..], &[1, 0], &[0; 10], &lies, &[0; 24]].concat();
        rest.extend(2u32.to_be_bytes());
        boxed(b"moov", &[&long(b"mvhd", &SCALE.to_be_bytes(), &rest), &boxed(b"trak", &[&track, &media])])
    }
}

impl Look {
    fn entry(&self) -> Vec<u8> {
        let of = |kind: u8| self.setup.iter().filter(move |set| set.first().is_some_and(|head| head & 0x1f == kind));
        let listed = |all: Vec<&Vec<u8>>| all.iter().flat_map(|set| [&(set.len() as u16).to_be_bytes()[..], set].concat()).collect::<Vec<u8>>();
        let (first, second): (Vec<_>, Vec<_>) = (of(7).collect(), of(8).collect());
        let told = first.first().filter(|set| set.len() > 3).map_or([0x64, 0, 0x28], |set| [set[1], set[2], set[3]]);
        let mut config = vec![1, told[0], told[1], told[2], 0xff, 0xe0 | first.len() as u8];
        config.extend(listed(first));
        config.push(second.len() as u8);
        config.extend(listed(second));
        if matches!(told[0], 100 | 110 | 122 | 144) {
            config.extend([0xfd, 0xf8, 0xf8, 0]); // Eight bits, and colour at half the size.
        }
        let mut head = vec![0; 6];
        head.extend(1u16.to_be_bytes());
        head.extend([0; 16]);
        head.extend(self.width.to_be_bytes());
        head.extend(self.height.to_be_bytes());
        head.extend(0x48_0000u32.to_be_bytes());
        head.extend(0x48_0000u32.to_be_bytes());
        head.extend([0; 4]);
        head.extend(1u16.to_be_bytes());
        head.extend([0; 32]);
        head.extend([0, 0x18, 0xff, 0xff]);
        boxed(b"avc1", &[&head, &boxed(b"avcC", &[&config])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The boxes within some bytes, each with what it holds.
    fn boxes(mut bytes: &[u8]) -> Vec<(String, &[u8])> {
        let mut all = Vec::new();
        while bytes.len() >= 8 {
            let mut length = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
            let kind = String::from_utf8_lossy(&bytes[4..8]).into_owned();
            let mut head = 8;
            if length == 1 {
                (length, head) = (u64::from_be_bytes(bytes[8..16].try_into().unwrap()) as usize, 16);
            }
            all.push((kind, &bytes[head..length]));
            bytes = &bytes[length..];
        }
        all
    }

    fn within<'a>(bytes: &'a [u8], path: &[&str]) -> &'a [u8] {
        path.iter().fold(bytes, |bytes, name| boxes(bytes).into_iter().find(|(kind, _)| kind == name).unwrap_or_else(|| panic!("no {name}")).1)
    }

    #[test]
    fn a_film_says_where_each_picture_lies_and_how_long_it_stands() {
        let path = std::env::temp_dir().join(format!("ms-devices-film-{}.mp4", std::process::id()));
        let mut film = Film::new(&path, 400, 800).unwrap();
        let picture = |micros: u64, whole: u8, units: &[u8]| Encoded { number: 0, micros, setup: if whole > 0 { vec![vec![0x67, 100, 0, 40, whole], vec![0x68, 1]] } else { Vec::new() }, units: units.to_vec() };
        film.add(&picture(5, 0, b"lost")).unwrap();
        assert!(film.is_empty(), "nothing goes on from what is not there");
        film.add(&picture(1_000, 1, b"first")).unwrap();
        film.add(&picture(17_000, 0, b"two")).unwrap();
        film.add(&picture(33_000, 0, b"three")).unwrap();
        film.turned(800, 400);
        film.add(&picture(90_000, 2, b"turned")).unwrap();
        film.end(100_000).unwrap();
        let whole = std::fs::read(&path).unwrap();
        assert_eq!(boxes(&whole).iter().map(|(kind, _)| kind.as_str()).collect::<Vec<_>>(), ["ftyp", "mdat", "moov"]);
        assert_eq!(within(&whole, &["mdat"]), b"firsttwothreeturned");
        let words = |name: &str| within(&whole, &["moov", "trak", "mdia", "minf", "stbl", name]).as_chunks::<4>().0.iter().skip(1).map(|&four| u32::from_be_bytes(four)).collect::<Vec<_>>();
        assert_eq!(words("stts"), [3, 2, 16_000, 1, 57_000, 1, 10_000]);
        assert_eq!(words("stss"), [2, 1, 4]);
        assert_eq!(words("stsc"), [2, 1, 3, 1, 2, 1, 2]);
        assert_eq!(words("stsz"), [0, 4, 5, 3, 5, 6]);
        let places = words("co64");
        assert_eq!(&whole[places[2] as usize..][..5], b"first");
        assert_eq!(&whole[places[4] as usize..][..6], b"turned");
        std::fs::remove_file(&path).unwrap();
    }
}
