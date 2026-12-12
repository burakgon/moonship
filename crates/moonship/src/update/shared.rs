use crate::sys;
use std::{fmt, path::Path};

/// A version, as three numbers.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(pub(super) [u32; 3]);

impl Version {
    /// `1.2.3`, or `v1.2.3` as a tag names it.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.strip_prefix('v').unwrap_or(text).split('.');
        let mut numbers = [0; 3];
        for number in &mut numbers {
            let part = parts
                .next()
                .filter(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))?;
            *number = part.parse().ok()?;
        }
        parts.next().is_none().then_some(Version(numbers))
    }

    /// This binary's.
    pub fn current() -> Version {
        Version::parse(env!("CARGO_PKG_VERSION")).expect("the crate's version is three numbers")
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// Holds the updates' cache for one update at a time.
pub struct Lock(#[allow(dead_code)] std::fs::File);

impl Lock {
    pub fn take(cache: &Path) -> Result<Lock, String> {
        std::fs::create_dir_all(cache).map_err(|e| format!("{}: {e}", cache.display()))?;
        let file = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(cache.join("lock"))
            .map_err(|e| e.to_string())?;
        match sys::try_lock(&file) {
            Ok(true) => Ok(Lock(file)),
            Ok(false) => Err("another update is under way".into()),
            Err(e) => Err(e.to_string()),
        }
    }
}
