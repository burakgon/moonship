//! Files that go over to another computer before their paths are written
//! there: with the first words of a new workspace, or dropped into one of
//! its Terminals. The computer that has the folder takes each in parts and
//! answers with its path there.

use super::{connection::Connection, projects};
use crate::uploads::PART;
use std::io::Read;

/// Sends each file at `paths` to the computer of `connection`, in parts:
/// their paths there, in their order. `went` hears how many bytes of all of
/// them went, and of how many. A file that was cut off is begun anew the
/// next time. [`crate::projects::UNKNOWN`] from one before 0.19, which takes
/// none.
pub fn over(connection: &Connection, paths: &[String], went: &dyn Fn(u64, u64)) -> Result<Vec<String>, String> {
    let sizes: Vec<u64> = paths.iter().map(|path| std::fs::metadata(path).map_or(0, |m| m.len())).collect();
    let all: u64 = sizes.iter().sum();
    let mut sent = 0;
    let mut there = vec![];
    for path in paths {
        let name = std::path::Path::new(path).file_name().map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
        let lost = |why: String| if why == crate::projects::UNKNOWN { why } else { format!("{name} did not reach {}: {}", connection.name(), plain(why)) };
        let mut file = std::fs::File::open(path).map_err(|e| lost(e.to_string()))?;
        let bytes = file.metadata().map_err(|e| lost(e.to_string()))?.len();
        let id = projects::request(connection, &["upload", &name, &bytes.to_string()]).map_err(lost)?;
        let mut offset = 0u64;
        let mut buffer = vec![0; PART];
        loop {
            let n = read_part(&mut file, &mut buffer).map_err(|e| lost(e.to_string()))?;
            let data = crate::resume::encoded(&buffer[..n]);
            let answer = projects::request(connection, &["upload-part", &id, &offset.to_string(), &data]).map_err(lost)?;
            offset += n as u64;
            sent += n as u64;
            went(sent, all);
            match answer.split_once(' ') {
                Some(("got", got)) if got == offset.to_string() && offset < bytes => {}
                Some(("done", at)) if offset == bytes && at.starts_with('/') => {
                    there.push(at.to_owned());
                    break;
                }
                _ => return Err(lost("it changed on its way".into())),
            }
        }
    }
    Ok(there)
}

/// Fills as much of `buffer` as the file still has.
fn read_part(file: &mut std::fs::File, buffer: &mut [u8]) -> std::io::Result<usize> {
    let mut n = 0;
    while n < buffer.len() {
        match file.read(&mut buffer[n..])? {
            0 => break,
            got => n += got,
        }
    }
    Ok(n)
}

/// Why, as a person says it: a connection that went is said so.
fn plain(why: String) -> String {
    if why == crate::projects::CHECK || why.starts_with("Check the connection") || why.starts_with("Cannot reach") || why.starts_with("Reconnect") {
        "the connection was lost.".into()
    } else {
        why
    }
}
