//! What the sites of a Chromium profile keep beside its cookies: their local
//! storage and their databases, where many keep who is signed in. It is
//! copied into the folder of a profile of Moonship's that Chromium has not
//! opened yet, and nothing in the browser's own is touched.
use crate::fall;
use std::io::ErrorKind;
use std::path::Path;

const KEPT: [&str; 2] = ["Local Storage", "IndexedDB"];
/// The most of each that is copied byte by byte, where the disk cannot share
/// what both have: more would take longer than a person waits for a page.
const MOST: u64 = 512 << 20;

/// Copies it from the profile's folder `from` into `to`. A part that is there
/// already, or could not be copied whole, is left out: its sites ask to sign in
/// then. It has its name once it is whole, so that one cut short is never taken
/// for it.
pub fn copy(from: &Path, to: &Path) {
    let _ = std::fs::create_dir_all(to);
    for part in KEPT {
        let (from, partial, to) = (from.join(part), to.join(format!(".{part}.partial")), to.join(part));
        if !from.is_dir() || to.symlink_metadata().is_ok() {
            continue;
        }
        let _ = std::fs::remove_dir_all(&partial);
        let whole = crate::sys::clone_tree(&from, &partial).is_ok() || plain(&from, &partial, &mut MOST.clone()).is_some();
        if !whole || fall::step("rename", &to).and_then(|()| std::fs::rename(&partial, &to)).is_err() {
            let _ = std::fs::remove_dir_all(&partial);
        }
    }
}

/// The same file by file, `left` being how much more may be; a link leads
/// nowhere here. None where one could not be copied.
fn plain(from: &Path, to: &Path, left: &mut u64) -> Option<()> {
    std::fs::create_dir(to).ok()?;
    for entry in std::fs::read_dir(from).ok()? {
        let entry = entry.ok()?;
        let (kind, to) = (entry.file_type().ok()?, to.join(entry.file_name()));
        if kind.is_dir() {
            plain(&entry.path(), &to, left)?;
        } else if kind.is_file() {
            let copied = entry.metadata().and_then(|file| {
                let size = file.len();
                *left = left.checked_sub(size).ok_or(ErrorKind::FileTooLarge)?;
                fall::step("copy", &to)?;
                std::fs::copy(entry.path(), &to)
            });
            // A browser that runs takes files of its own away meanwhile.
            if copied.is_err() && !crate::store::absent(&entry.path()).is_ok_and(|gone| gone) {
                return None;
            }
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

    const DATA: [(&str, &str); 2] = [("Local Storage/leveldb/CURRENT", "MANIFEST-000001\n"), ("Local Storage/leveldb/MANIFEST-000001", "data")];

    fn written(from: &Path) {
        std::fs::create_dir_all(from.join("Local Storage/leveldb")).unwrap();
        DATA.iter().for_each(|(file, holds)| std::fs::write(from.join(file), holds).unwrap());
    }

    fn whole(to: &Path) -> bool {
        DATA.iter().all(|(file, holds)| std::fs::read_to_string(to.join(file)).is_ok_and(|held| held == *holds))
    }

    #[test]
    fn what_sites_keep_is_there_whole_or_not_at_all_wherever_a_copy_ends() {
        crate::alone::at_every_step(
            |dir| written(&dir.join("source")),
            |dir| copy(&dir.join("source"), &dir.join("import")),
            |dir, how| {
                let (from, to) = (dir.join("source"), dir.join("import"));
                assert!(whole(&to) || !to.join("Local Storage").exists(), "{how}");
                copy(&from, &to);
                assert!(whole(&to) && std::fs::read_dir(&to).unwrap().count() == 1, "{how}");
            },
        );
    }

    #[test]
    fn what_a_site_keeps_in_part_is_not_brought_over_and_is_asked_for_again() {
        crate::alone::alone(|dir| {
            let (from, to) = (dir.join("source"), dir.join("import"));
            written(&from);
            let mode = |mode| std::fs::set_permissions(from.join(DATA[0].0), std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
            mode(0);
            assert!(plain(&from, &dir.join("plain"), &mut MOST.clone()).is_none() && dir.join("plain").exists());
            mode(0o600);
            copy(&from, &to);
            assert!(whole(&to));
        });
    }
}
