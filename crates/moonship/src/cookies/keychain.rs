//! The password of a Chromium browser's cookie key. On macOS the login
//! keychain keeps it, and asks the person whether Moonship may have it: a
//! question of the system's, asked only on the person's press. On Linux a
//! keyring may keep one, read with `secret-tool` where that is installed;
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
            let _ = (service, account);
            Ok(keyring.and_then(linux_secret))
        }
    }
}

/// The secret a Linux keyring keeps for Chromium's application name, by
/// `secret-tool`, given ten seconds: none where there is no tool, no
/// keyring or no secret, and Chromium's `v10` values open without it.
#[cfg(not(target_os = "macos"))]
fn linux_secret(application: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut child = std::process::Command::new("secret-tool")
        .args(["lookup", "application", application])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .ok()?;
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return None,
            Ok(None) if started.elapsed() > std::time::Duration::from_secs(10) => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
        }
    }
    let mut secret = Vec::new();
    child.stdout.take()?.read_to_end(&mut secret).ok()?;
    (!secret.is_empty()).then_some(secret)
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
