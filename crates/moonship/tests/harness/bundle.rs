//! An app bundle of the program under test, on a Mac: only from one does it
//! update itself or have the notifications of the system.
use std::path::Path;
use std::process::Command;

/// What a Moonship.app is made as, in the tests: BGN Research's
/// identifier, signed ad hoc.
pub const BUNDLE_ID: &str = "com.bgnresearch.moonship";

/// Makes a Moonship.app at `app` from the binary cargo built, telling
/// `version`, and signs it ad hoc as `identifier`.
pub fn make_bundle(app: &Path, version: &str, identifier: &str) {
    let _ = std::fs::remove_dir_all(app);
    let macos = app.join("Contents/MacOS");
    std::fs::create_dir_all(&macos).unwrap();
    std::fs::copy(env!("CARGO_BIN_EXE_moonship"), macos.join("moonship")).unwrap();
    let plist = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\">\n<dict>\n\t<key>CFBundleExecutable</key>\n\t<string>moonship</string>\n\t<key>CFBundleIdentifier</key>\n\t<string>{identifier}</string>\n\t<key>CFBundlePackageType</key>\n\t<string>APPL</string>\n\t<key>CFBundleShortVersionString</key>\n\t<string>{version}</string>\n</dict>\n</plist>\n"
    );
    std::fs::write(app.join("Contents/Info.plist"), plist).unwrap();
    let signed = Command::new("codesign").args(["--force", "--sign", "-", "--identifier", identifier]).arg(app).output().unwrap();
    assert!(signed.status.success(), "{}", String::from_utf8_lossy(&signed.stderr));
}
