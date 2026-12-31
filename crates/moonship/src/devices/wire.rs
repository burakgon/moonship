//! What goes between `moonship devices keep` and whoever looks at a device or
//! uses it: a window here or on another computer, a phone, a command. It is
//! the same to all of them, and the same that the program for Apple's
//! simulators says (`simulator/Host.m`): a length of four bytes, one byte for
//! what it is, and that.
use crate::chat::js::J;
use std::io::{self, Read, Write};

/// The most that one frame holds: a picture of the largest screen, whole, as
/// text.
const LONGEST: usize = 24 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Json(J),
    /// The picture of one watch, encoded: the number of the watch, then as
    /// the phones have read a Mac's screen since there is that.
    Picture(u32, Vec<u8>),
}

/// The next frame, or none where the other side has ended.
pub fn read(from: &mut impl Read) -> io::Result<Option<Said>> {
    let mut head = [0; 5];
    let mut at = 0;
    while at < head.len() {
        match from.read(&mut head[at..]) {
            Ok(0) if at == 0 => return Ok(None),
            Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
            Ok(n) => at += n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    let length = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
    if length > LONGEST {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut body = vec![0; length];
    from.read_exact(&mut body)?;
    match head[4] {
        1 => {
            let told = std::str::from_utf8(&body).ok().and_then(J::parse).ok_or(io::ErrorKind::InvalidData)?;
            Ok(Some(Said::Json(told)))
        }
        2 if length > 4 => {
            let watch = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
            body.drain(..4);
            Ok(Some(Said::Picture(watch, body)))
        }
        // What a later one says besides.
        _ => Ok(Some(Said::Json(J::Null))),
    }
}

fn framed(kind: u8, parts: &[&[u8]]) -> Vec<u8> {
    let length: usize = parts.iter().map(|part| part.len()).sum();
    let mut out = Vec::with_capacity(length + 5);
    out.extend((length as u32).to_be_bytes());
    out.push(kind);
    parts.iter().for_each(|part| out.extend_from_slice(part));
    out
}

pub fn json(told: &J) -> Vec<u8> {
    framed(1, &[told.text().as_bytes()])
}

pub fn picture(watch: u32, picture: &[u8]) -> Vec<u8> {
    framed(2, &[&watch.to_be_bytes(), picture])
}

pub fn say(to: &mut impl Write, told: &J) -> io::Result<()> {
    to.write_all(&json(told))?;
    to.flush()
}

/// One encoded picture: its number, when it was taken, what a decoder needs
/// first where it begins anew, and its units, each with its length before it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encoded {
    pub number: u64,
    pub micros: u64,
    pub setup: Vec<Vec<u8>>,
    pub units: Vec<u8>,
}

impl Encoded {
    pub fn pack(&self) -> Vec<u8> {
        let size = 17 + self.setup.iter().map(|one| one.len() + 2).sum::<usize>() + self.units.len();
        let mut out = Vec::with_capacity(size + 4);
        out.extend((size as u32).to_be_bytes());
        out.extend(self.number.to_be_bytes());
        out.extend(self.micros.to_be_bytes());
        out.push(self.setup.len() as u8);
        for one in &self.setup {
            out.extend((one.len() as u16).to_be_bytes());
            out.extend(one);
        }
        out.extend(&self.units);
        out
    }

    pub fn unpack(bytes: &[u8]) -> Option<Self> {
        let size = u32::from_be_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
        let mut rest = bytes.get(4..4 + size)?;
        let mut take = |n: usize| {
            let (taken, more) = rest.split_at_checked(n)?;
            rest = more;
            Some(taken)
        };
        let number = u64::from_be_bytes(take(8)?.try_into().ok()?);
        let micros = u64::from_be_bytes(take(8)?.try_into().ok()?);
        let count = take(1)?[0];
        let mut setup = Vec::new();
        for _ in 0..count {
            let length = u16::from_be_bytes(take(2)?.try_into().ok()?);
            setup.push(take(length.into())?.to_vec());
        }
        Some(Self { number, micros, setup, units: rest.to_vec() })
    }
}

/// The number of an encoded picture, for whoever only counts them.
pub fn number(picture: &[u8]) -> Option<u64> {
    Some(u64::from_be_bytes(picture.get(4..12)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_is_read_as_it_was_and_what_a_later_one_says_besides_is_passed_over() {
        let told = J::obj().with("do", "follow").with("ask", 7u64);
        let one = Encoded { number: 9, micros: 11, setup: vec![vec![1, 2, 3], vec![4]], units: vec![0, 0, 0, 1, 0x65] };
        let mut all = json(&told);
        all.extend(picture(3, &one.pack()));
        all.extend(framed(9, &[b"later"]));
        let mut from = all.as_slice();
        assert_eq!(read(&mut from).unwrap(), Some(Said::Json(told)));
        let Some(Said::Picture(3, bytes)) = read(&mut from).unwrap() else { panic!("a picture") };
        assert_eq!(number(&bytes), Some(9));
        assert_eq!(Encoded::unpack(&bytes), Some(one));
        assert_eq!(read(&mut from).unwrap(), Some(Said::Json(J::Null)));
        assert_eq!(read(&mut from).unwrap(), None);
    }

    #[test]
    fn half_a_frame_and_one_without_end_are_refused() {
        assert!(read(&mut json(&J::obj())[..4].as_ref()).is_err());
        assert!(read(&mut [0xff, 0xff, 0xff, 0xff, 1].as_ref()).is_err());
        assert_eq!(Encoded::unpack(&[0, 0, 0, 9, 1, 2]), None);
    }
}
