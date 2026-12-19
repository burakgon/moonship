//! Safari's cookies, as T3 Code's `SafariCookies.ts` reads them: one
//! `Cookies.binarycookies` file of pages of records, behind macOS's privacy
//! until Moonship has Full Disk Access.
use super::{Cookie, Failure, SameSite, denied};
use std::path::{Path, PathBuf};

/// Seconds from 1970 to 2001, where Safari counts from.
const APPLE_EPOCH: i64 = 978_307_200;
const RECORD: usize = 56;

/// Safari's own jar: its other profiles keep theirs under WebKit's data
/// stores, named in a database of their own, and are not offered.
pub fn profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let file = root.join("Cookies.binarycookies");
    // A stat needs no Full Disk Access; reading it does.
    if std::fs::symlink_metadata(&file).is_ok() { vec![("Safari".to_owned(), file)] } else { Vec::new() }
}

pub fn read(file: &Path) -> Result<Vec<Cookie>, Failure> {
    let bytes = std::fs::read(file).map_err(|error| denied(&error))?;
    parse(&bytes).ok_or_else(|| Failure::Unreadable("its file is not as Safari writes it".into()))
}

/// The cookies of a file, or none where any of it is not as Safari writes
/// it: every length and place is checked before it is read.
pub fn parse(bytes: &[u8]) -> Option<Vec<Cookie>> {
    let be = |at: usize| bytes.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if bytes.get(..4)? != b"cook" {
        return None;
    }
    let pages = be(4)?;
    if pages.checked_mul(4)?.checked_add(8)? > bytes.len() {
        return None;
    }
    let mut start = 8 + pages * 4;
    let mut cookies = Vec::new();
    for index in 0..pages {
        let size = be(8 + index * 4)?;
        let end = start.checked_add(size)?;
        if size < 12 || end > bytes.len() {
            return None;
        }
        let page = &bytes[start..end];
        start = end;
        let le = |at: usize| page.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let count = le(4)?;
        let table_end = count.checked_mul(4)?.checked_add(12)?;
        if table_end > page.len() {
            return None;
        }
        if super::stopped() {
            return None;
        }
        // Where each record lies: inside its page, and over no other, as
        // its neighbours in order of place tell.
        let mut taken: Vec<(usize, usize)> = Vec::with_capacity(count.min(page.len() / RECORD));
        for i in 0..count {
            let at = le(8 + i * 4)?;
            if at < table_end || at.checked_add(RECORD)? > page.len() {
                return None;
            }
            let length = le(at)?;
            let end = at.checked_add(length)?;
            if length < RECORD || end > page.len() {
                return None;
            }
            taken.push((at, end));
        }
        let mut placed = taken.clone();
        placed.sort_unstable();
        if placed.windows(2).any(|pair| pair[0].1 > pair[1].0) {
            return None;
        }
        for (at, end) in taken {
            let record = &page[at..end];
            let field = |at: usize| record.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
            let flags = field(8)?;
            let offsets = [field(16)?, field(20)?, field(24)?, field(28)?];
            if offsets.iter().any(|&offset| offset < RECORD || offset >= record.len()) {
                return None;
            }
            let text = |offset: usize| {
                let rest = &record[offset..];
                let end = rest.iter().position(|&b| b == 0).unwrap_or(rest.len());
                String::from_utf8_lossy(&rest[..end]).into_owned()
            };
            let expiry = f64::from_le_bytes(record.get(40..48)?.try_into().ok()?);
            let (host, name, path, value) = (text(offsets[0]), text(offsets[1]), text(offsets[2]), text(offsets[3]));
            if host.is_empty() || name.is_empty() {
                continue;
            }
            cookies.push(Cookie {
                host,
                name,
                value,
                path: if path.is_empty() { "/".into() } else { path },
                expires: (expiry.is_finite() && expiry > 0.).then(|| expiry as i64 + APPLE_EPOCH),
                secure: flags & 1 != 0,
                http_only: flags & 4 != 0,
                // How Safari keeps SameSite is not written anywhere: Lax
                // never widens where a cookie goes.
                same_site: SameSite::Lax,
            });
        }
    }
    // Pages end with a checksum of eight bytes and a plist with its length.
    let trailer = bytes.len() - start;
    let whole = trailer == 0 || trailer == 8 || trailer >= 12 && be(start + 8).is_some_and(|n| trailer == 12 + n);
    whole.then_some(cookies)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file of one page with one cookie, as Safari writes one.
    fn file() -> Vec<u8> {
        let mut record = vec![0u8; RECORD];
        let strings: [&[u8]; 4] = [b".example.com\0", b"sid\0", b"/\0", b"abc\0"];
        let mut offsets = Vec::new();
        for s in strings {
            offsets.push(record.len() as u32);
            record.extend_from_slice(s);
        }
        let length = record.len() as u32;
        record[..4].copy_from_slice(&length.to_le_bytes());
        record[8..12].copy_from_slice(&5u32.to_le_bytes());
        for (i, offset) in offsets.iter().enumerate() {
            record[16 + i * 4..20 + i * 4].copy_from_slice(&offset.to_le_bytes());
        }
        record[40..48].copy_from_slice(&1_000_000_000f64.to_le_bytes());
        let mut page = vec![0, 0, 1, 0];
        page.extend_from_slice(&1u32.to_le_bytes());
        page.extend_from_slice(&16u32.to_le_bytes());
        page.extend_from_slice(&[0; 4]);
        page.extend_from_slice(&record);
        let mut bytes = b"cook".to_vec();
        bytes.extend_from_slice(&1u32.to_be_bytes());
        bytes.extend_from_slice(&(page.len() as u32).to_be_bytes());
        bytes.extend_from_slice(&page);
        bytes.extend_from_slice(&[0; 8]);
        bytes
    }

    #[test]
    fn a_file_reads_whole_and_every_cut_of_it_is_refused() {
        let bytes = file();
        let cookies = parse(&bytes).unwrap();
        assert_eq!(cookies.len(), 1);
        let cookie = &cookies[0];
        assert_eq!((cookie.host.as_str(), cookie.name.as_str(), cookie.value.as_str()), (".example.com", "sid", "abc"));
        assert!(cookie.secure && cookie.http_only);
        assert_eq!(cookie.expires, Some(1_000_000_000 + APPLE_EPOCH));
        // Only the cut that leaves out the whole checksum is a file still.
        for cut in 0..bytes.len() {
            assert_eq!(parse(&bytes[..cut]).is_some(), cut == bytes.len() - 8, "cut at {cut}");
        }
        for at in 0..bytes.len() {
            let mut bent = bytes.clone();
            bent[at] ^= 0xff;
            let _ = parse(&bent);
        }
    }
}
