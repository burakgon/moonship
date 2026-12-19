//! Files a person sends to another computer for an agent there: taken in
//! parts, kept private, and never sent by a program in a Terminal.
use super::*;
use std::fs;
use std::os::unix::fs::PermissionsExt;

#[test]
fn another_computer_takes_a_file_in_parts_and_answers_its_path_there() {
    let (here, there) = (Host::new(), Host::new());
    here.bridge_to(&there);
    assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(r#""uploads":true"#));
    let id = here.ok(&["--on", "studio", "projects", "upload", "notes/of today.txt", "11"]);
    assert_eq!(here.ok(&["--on", "studio", "projects", "upload-part", &id, "0", "aGVsbG8g"]), "got 6");
    // From where it got to only.
    assert!(!here.run(&["--on", "studio", "projects", "upload-part", &id, "0", "aGVsbG8g"]).status.success());
    let done = here.ok(&["--on", "studio", "projects", "upload-part", &id, "6", "dGhlcmU="]);
    let path = PathBuf::from(done.strip_prefix("done ").unwrap_or_else(|| panic!("{done}")));
    assert!(path.starts_with(there.0.join("state/files")) && path.ends_with("notes_of today.txt"), "{path:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "hello there");
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
    assert_eq!(fs::metadata(path.parent().unwrap()).unwrap().permissions().mode() & 0o777, 0o700);
    // Larger than 50 MB it is not taken.
    let big = here.run(&["--on", "studio", "projects", "upload", "big.bin", &(51u64 << 20).to_string()]);
    assert!(!big.status.success() && String::from_utf8_lossy(&big.stderr).contains("at most 50 MB"));
    // A program in a Terminal here sends none.
    let out = here.0.join("inside");
    let line = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' PATH='{home}/bin:/usr/bin:/bin' '{bin}' --on studio projects upload x.txt 1 > '{out}' 2>&1; echo \"exit $?\" >> '{out}'",
        home = here.0.display(), bin = env!("CARGO_BIN_EXE_moonship"), out = out.display()
    );
    here.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| fs::read_to_string(&out).is_ok_and(|t| t.contains("exit")));
    let said = fs::read_to_string(&out).unwrap();
    assert!(said.contains("nothing there can send files to another computer") && !said.contains("exit 0"), "{said}");
    assert_eq!(fs::read_dir(there.0.join("state/files")).unwrap().count(), 1);
}
