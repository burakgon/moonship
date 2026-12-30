//! What the sites of a Chromium profile keep beside its cookies: their local
//! storage and their databases, where many keep who is signed in. It is
//! copied into the folder of a profile of Moonship's that Chromium has not
//! opened yet, and nothing in the browser's own is touched.
use std::path::Path;

const KEPT: [&str; 2] = ["Local Storage", "IndexedDB"];
/// The most of each that is copied byte by byte, where the disk cannot share
/// what both have: more would take longer than a person waits for a page.
const MOST: u64 = 512 << 20;

/// Copies it from the profile's folder `from` into `to`. A part that is there
/// already, or could not be copied whole, is left out: its sites ask to sign in
/// then.
pub fn copy(from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    for part in KEPT {
        let (from, to) = (from.join(part), to.join(part));
        if !from.is_dir() || to.symlink_metadata().is_ok() || crate::sys::clone_tree(&from, &to).is_ok() {
            continue;
        }
        if plain(&from, &to, &mut MOST.clone()).is_none() {
            let _ = std::fs::remove_dir_all(&to);
        }
    }
}

/// The same file by file, `left` being how much more may be; a link leads
/// nowhere here.
fn plain(from: &Path, to: &Path, left: &mut u64) -> Option<()> {
    std::fs::create_dir(to).ok()?;
    for entry in std::fs::read_dir(from).ok()?.flatten() {
        let (kind, to) = (entry.file_type().ok()?, to.join(entry.file_name()));
        if kind.is_dir() {
            plain(&entry.path(), &to, left)?;
        } else if kind.is_file() {
            // A browser that runs takes files of its own away meanwhile.
            let Ok(size) = entry.metadata().map(|file| file.len()) else { continue };
            *left = left.checked_sub(size)?;
            let _ = std::fs::copy(entry.path(), to);
        }
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_sites_keep_goes_into_a_new_folder_and_nothing_else_does() {
        let home = std::env::temp_dir().join(format!("ms-storage-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let from = home.join("Default");
        let written = |path: &str| {
            let path = from.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, path.file_name().unwrap().as_encoded_bytes()).unwrap();
        };
        ["Local Storage/leveldb/000003.log", "IndexedDB/https_app.example_0.indexeddb.leveldb/CURRENT", "Login Data", "Cookies"].into_iter().for_each(written);
        let has = |to: &Path| ["Local Storage/leveldb/000003.log", "IndexedDB/https_app.example_0.indexeddb.leveldb/CURRENT", "Login Data", "Cookies"].map(|path| to.join(path).is_file());
        copy(&from, &home.join("new"));
        assert_eq!(has(&home.join("new")), [true, true, false, false]);
        // The same where the disk cannot share them, down to what is too much.
        std::os::unix::fs::symlink(&home, from.join("Local Storage/out")).unwrap();
        let (mut left, to) = (100, home.join("plain"));
        assert!(plain(&from.join("Local Storage"), &to, &mut left).is_some() && to.join("leveldb/000003.log").is_file() && !to.join("out").exists());
        assert_eq!(left, 100 - 10);
        assert!(plain(&from, &home.join("much"), &mut 5).is_none());
        let _ = std::fs::remove_dir_all(&home);
    }
}
