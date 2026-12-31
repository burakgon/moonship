//! What there is of simulators and emulators on this computer, by a look at
//! files alone. A window looks every few seconds: nothing is begun for it,
//! and no program of the kits is asked.
use super::android::{emulator, sdk::Sdk};
use super::{SOCKET, apple};
use crate::chat::js::J;
use crate::runtime::Runtime;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Glance {
    /// Whether Xcode or an Android SDK is there.
    pub able: bool,
    /// The devices that run, by their ids.
    pub running: Vec<String>,
    /// Whether `moonship devices keep` runs, which knows more.
    pub kept: bool,
}

/// Whether Xcode or an Android SDK is there.
pub fn able() -> bool {
    apple::developer().is_some() || Sdk::find().is_some()
}

pub fn look() -> Glance {
    let developer = apple::developer();
    let sdk = Sdk::find();
    let mut running = if developer.is_some() { booted() } else { Vec::new() };
    running.extend(emulator::running(sdk.as_ref().map(|sdk| sdk.avds.as_path())).iter().map(|one| one.id()));
    running.sort();
    Glance { able: developer.is_some() || sdk.is_some(), running, kept: Runtime::locate().dir.join(SOCKET).exists() }
}

/// The simulators that CoreSimulator has written down as up.
fn booted() -> Vec<String> {
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else { return Vec::new() };
    let Ok(all) = std::fs::read_dir(home.join("Library/Developer/CoreSimulator/Devices")) else { return Vec::new() };
    let on = |told: &str| told.split_once("<key>state</key>").is_some_and(|(_, rest)| rest.trim_start().starts_with("<integer>3</integer>"));
    all.flatten()
        .filter(|entry| std::fs::read_to_string(entry.path().join("device.plist")).is_ok_and(|told| on(&told)))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .collect()
}

impl Glance {
    pub fn json(&self) -> J {
        let running = self.running.iter().map(|id| J::from(id.as_str())).collect();
        J::obj().with("able", self.able).with("running", J::Arr(running)).with("kept", self.kept)
    }

    pub fn read(told: &str) -> Option<Self> {
        let told = J::parse(told)?;
        let running = told.arr("running").iter().filter_map(J::as_str).map(str::to_owned).collect();
        Some(Self { able: told.flag("able"), running, kept: told.flag("kept") })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_look_goes_to_another_computer_as_it_is() {
        let one = Glance { able: true, running: vec!["658C7E8E".into(), "avd:Pixel_9".into()], kept: true };
        assert_eq!(Glance::read(&one.json().text()), Some(one));
        assert_eq!(Glance::read("no"), None);
    }
}
