//! Google's own way to write a message, protobuf, as far as an emulator's
//! control channel has it: each field by its number.

#[derive(Debug, Default, Clone)]
pub struct Message(pub Vec<u8>);

impl Message {
    pub fn new() -> Self {
        Self::default()
    }

    fn number(&mut self, mut n: u64) {
        while n >= 0x80 {
            self.0.push(n as u8 | 0x80);
            n >>= 7;
        }
        self.0.push(n as u8);
    }

    fn head(&mut self, field: u32, kind: u8) {
        self.number(u64::from(field) << 3 | u64::from(kind));
    }

    /// One that is nothing is not written: it is that anyway.
    pub fn int(mut self, field: u32, n: i64) -> Self {
        if n != 0 {
            self.head(field, 0);
            self.number(n as u64);
        }
        self
    }

    pub fn double(mut self, field: u32, n: f64) -> Self {
        self.head(field, 1);
        self.0.extend(n.to_le_bytes());
        self
    }

    pub fn bytes(mut self, field: u32, bytes: &[u8]) -> Self {
        self.head(field, 2);
        self.number(bytes.len() as u64);
        self.0.extend(bytes);
        self
    }

    pub fn text(self, field: u32, text: &str) -> Self {
        self.bytes(field, text.as_bytes())
    }

    pub fn within(self, field: u32, message: &Self) -> Self {
        self.bytes(field, &message.0)
    }

    /// Several numbers in one field.
    pub fn floats(self, field: u32, all: &[f32]) -> Self {
        let bytes: Vec<u8> = all.iter().flat_map(|n| n.to_le_bytes()).collect();
        self.bytes(field, &bytes)
    }
}

/// What one that came holds. A field that is not there is nothing.
#[derive(Debug, Default)]
pub struct Read<'a>(Vec<(u32, Field<'a>)>);

#[derive(Debug, Clone, Copy)]
enum Field<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

impl<'a> Read<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        let mut all = Vec::new();
        let mut rest = bytes;
        while let Some((field, value, more)) = next(rest) {
            all.push((field, value));
            rest = more;
        }
        Self(all)
    }

    pub fn int(&self, field: u32) -> u64 {
        self.0.iter().rev().find_map(|&(one, value)| if let (true, Field::Int(n)) = (one == field, value) { Some(n) } else { None }).unwrap_or(0)
    }

    pub fn bytes(&self, field: u32) -> &'a [u8] {
        self.0.iter().rev().find_map(|&(one, value)| if let (true, Field::Bytes(bytes)) = (one == field, value) { Some(bytes) } else { None }).unwrap_or_default()
    }

    pub fn text(&self, field: u32) -> String {
        String::from_utf8_lossy(self.bytes(field)).into_owned()
    }

    pub fn within(&self, field: u32) -> Read<'a> {
        Read::new(self.bytes(field))
    }

    pub fn floats(&self, field: u32) -> Vec<f32> {
        self.bytes(field).as_chunks::<4>().0.iter().map(|&four| f32::from_le_bytes(four)).collect()
    }
}

fn number(bytes: &[u8]) -> Option<(u64, &[u8])> {
    let mut n = 0;
    for (k, &byte) in bytes.iter().enumerate().take(10) {
        n |= u64::from(byte & 0x7f) << (7 * k);
        if byte < 0x80 {
            return Some((n, &bytes[k + 1..]));
        }
    }
    None
}

fn next(bytes: &[u8]) -> Option<(u32, Field<'_>, &[u8])> {
    let (head, rest) = number(bytes)?;
    let field = (head >> 3) as u32;
    match head & 7 {
        0 => number(rest).map(|(n, rest)| (field, Field::Int(n), rest)),
        1 => rest.split_at_checked(8).map(|(eight, rest)| (field, Field::Bytes(eight), rest)),
        2 => {
            let (length, rest) = number(rest)?;
            rest.split_at_checked(usize::try_from(length).ok()?).map(|(bytes, rest)| (field, Field::Bytes(bytes), rest))
        }
        5 => rest.split_at_checked(4).map(|(four, rest)| (field, Field::Bytes(four), rest)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_is_written_as_protobuf_has_it_and_read_again() {
        // The first two from Google's own description of it.
        assert_eq!(Message::new().int(1, 150).0, [0x08, 0x96, 0x01]);
        assert_eq!(Message::new().text(2, "testing").0, [0x12, 0x07, 0x74, 0x65, 0x73, 0x74, 0x69, 0x6e, 0x67]);
        let inner = Message::new().int(3, 1080).int(4, 0).floats(1, &[0., 90.]);
        let whole = Message::new().within(1, &inner).int(5, 7).double(2, 41.01).int(9, -1);
        let read = Read::new(&whole.0);
        assert_eq!((read.within(1).int(3), read.within(1).int(4), read.int(5)), (1080, 0, 7));
        assert_eq!(read.within(1).floats(1), [0., 90.]);
        assert_eq!(read.int(9), u64::MAX);
        assert_eq!(read.bytes(2), 41.01_f64.to_le_bytes());
        // Half of one is as much as there is of it.
        assert_eq!(Read::new(&whole.0[..5]).int(5), 0);
    }
}
