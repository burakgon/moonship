//! The password of a Chromium browser's cookie key. On macOS the login
//! keychain keeps it, and asks the person whether Moonship may have it: a
//! question of the system's, asked only on the person's press. On Linux the
//! desktop's key ring keeps it: that of GNOME and its like, or KDE's wallet;
//! without one Chromium seals with a known word, and nothing is asked.
//!
//! Under `--control` the keychain is never touched: a test gives the
//! passwords as files of a folder of its own, a file a service.
use super::{Engine, Failure};
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keys {
    System,
    Folder(PathBuf),
}

/// The password the browser's key is made from, where it has one; one
/// that must ask the system blocks while the question is up, so it is
/// asked off the window's thread.
pub fn password(keys: &Keys, engine: Engine) -> Result<Option<Vec<u8>>, Failure> {
    let Engine::Chromium { service, account, keyring } = engine else { return Ok(None) };
    match keys {
        Keys::Folder(folder) => {
            // A name of a service is a file's name: no folder in it.
            if service.contains('/') {
                return Err(Failure::KeychainMissing);
            }
            match std::fs::read(folder.join(service)) {
                Ok(bytes) => Ok(Some(bytes.strip_suffix(b"\n").map(<[u8]>::to_vec).unwrap_or(bytes))),
                Err(_) if cfg!(target_os = "macos") => Err(Failure::KeychainRefused),
                Err(_) => Ok(None),
            }
        }
        #[cfg(target_os = "macos")]
        Keys::System => {
            let _ = keyring;
            macos::find(service, account).map(Some)
        }
        #[cfg(not(target_os = "macos"))]
        Keys::System => {
            let _ = account;
            Ok(keyring.and_then(desktop::secret::of).or_else(|| wallet(service)))
        }
    }
}

/// What KDE's wallet keeps for a Chromium browser, by KDE's own tool: none
/// where that is not installed or the wallet has no such entry. A wallet that
/// is shut asks the person for its password first.
#[cfg(not(target_os = "macos"))]
fn wallet(service: &str) -> Option<Vec<u8>> {
    let folder = service.replace("Safe Storage", "Keys");
    let told = std::process::Command::new("kwallet-query").args(["--folder", &folder, "--read-password", service, "kdewallet"]).stdin(std::process::Stdio::null()).output().ok()?;
    // It says in words on the same line that it found nothing.
    let secret = told.stdout.strip_suffix(b"\n").unwrap_or(&told.stdout).to_vec();
    (told.status.success() && !secret.is_empty() && !secret.contains(&b' ')).then_some(secret)
}

#[cfg(target_os = "macos")]
mod macos {
    use super::Failure;

    /// The password of a generic item of the login keychain; the system
    /// asks the person first, naming Moonship.
    pub fn find(service: &str, account: &str) -> Result<Vec<u8>, Failure> {
        // errSecItemNotFound, errSecAuthFailed, userCanceledErr and
        // errSecInteractionNotAllowed.
        crate::sys::keychain_password(service, account).map_err(|status| match status {
            -25300 => Failure::KeychainMissing,
            -25293 | -128 | -25308 => Failure::KeychainRefused,
            other => Failure::Unreadable(format!("the keychain answered {other}")),
        })
    }
}
