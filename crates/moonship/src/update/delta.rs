//! Block deltas made by tools/update-delta.py. Apply only to a disposable
//! copy. A delta contains no paths, permissions, links or file creations.

use crate::sys;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Seek, SeekFrom, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const BLOCK: usize = 64 * 1024;
// tools/update-delta.py reads both here, in the version an update starts
// from. All of Moonship's own programs changed at once are some 45 MiB.
pub(super) const MAX_DOWNLOAD: usize = 48 * 1024 * 1024;
const MAX_UNPACKED: usize = 96 * 1024 * 1024;

type Files = HashMap<[u8; 32], PathBuf>;

fn files(root: &Path, dir: &Path, found: &mut Files) -> io::Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let kind = item.file_type()?;
        let path = item.path();
        if kind.is_dir() {
            files(root, &path, found)?;
        } else if kind.is_file() {
            let name = path.strip_prefix(root).map_err(io::Error::other)?;
            found.insert(sys::sha256(name.as_os_str().as_bytes()), path);
        }
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid or incompatible Moonship delta")
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> io::Result<&'a [u8]> {
    data.split_off(..n).ok_or_else(invalid)
}

fn number(data: &mut &[u8]) -> io::Result<usize> {
    Ok(u32::from_le_bytes(take(data, 4)?.try_into().unwrap()) as usize)
}

pub(super) fn apply(copy: &Path, packed: &[u8]) -> io::Result<()> {
    let raw = vt::inflate(packed, MAX_UNPACKED).ok_or_else(invalid)?;
    apply_raw(copy, &raw)
}

fn apply_raw(copy: &Path, raw: &[u8]) -> io::Result<()> {
    let mut data = raw.strip_prefix(b"MSD1").filter(|body| !body.is_empty()).ok_or_else(invalid)?;
    let mut found = Files::new();
    files(copy, copy, &mut found)?;
    while !data.is_empty() {
        let id: &[u8; 32] = take(&mut data, 32)?.try_into().unwrap();
        let path = found.remove(id).ok_or_else(invalid)?;
        let size = number(&mut data)?;
        let count = number(&mut data)?;
        const O_NOFOLLOW: i32 = 0x100; // sys/fcntl.h
        let mut file = fs::OpenOptions::new().write(true).custom_flags(O_NOFOLLOW).open(path)?;
        let meta = file.metadata()?;
        if !meta.is_file() || meta.nlink() != 1 {
            return Err(invalid());
        }
        // Each new byte must come from the bounded payload. A corrupt
        // offset or final length must never create a sparse file.
        let mut written = meta.len() as usize;
        let mut end = 0;
        for _ in 0..count {
            let offset = number(&mut data)?.checked_mul(BLOCK).ok_or_else(invalid)?;
            if offset < end || offset >= size || offset > written {
                return Err(invalid());
            }
            end = (offset + BLOCK).min(size);
            let chunk = take(&mut data, end - offset)?;
            file.seek(SeekFrom::Start(offset as u64))?;
            file.write_all(chunk)?;
            written = written.max(end);
        }
        if size > written {
            return Err(invalid());
        }
        file.set_len(size as u64)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_delta_cannot_name_a_link_grow_holes_or_repeat_a_file() {
        let root = std::env::temp_dir().join(format!("ms-delta-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let real = root.join("real");
        fs::write(&real, b"original").unwrap();
        std::os::unix::fs::symlink("real", root.join("link")).unwrap();
        let record = |name: &[u8], size: u32, blocks: u32, body: &[u8]| {
            [sys::sha256(name).as_slice(), &size.to_le_bytes(), &blocks.to_le_bytes(), body].concat()
        };
        let mut body = 0u32.to_le_bytes().to_vec();
        body.extend(b"changed");
        let good = record(b"real", 7, 1, &body);
        for bad in [
            Vec::new(),
            record(b"link", 7, 1, &body),
            record(b"real", u32::MAX, 0, &[]),
            record(b"real", 65537, 1, &[1, 0, 0, 0, 42]),
            record(b"real", 7, 1, &body[..8]),
            record(b"real", 7, 1, &u32::MAX.to_le_bytes()),
        ] {
            assert!(apply_raw(&root, &[b"MSD1".as_slice(), &bad].concat()).is_err());
            assert_eq!(fs::read(&real).unwrap(), b"original");
        }
        assert!(apply_raw(&root, &[b"MSD1".as_slice(), &good, &good].concat()).is_err());
        assert_eq!(fs::read(&real).unwrap(), b"changed");
        fs::remove_dir_all(root).unwrap();
    }
}
