//! Agents installed as each way installs them, which tell their version
//! and update themselves, and the files that stand in for the addresses
//! that tell the newest: for the tests of `moonship agents versions` and
//! of the window's Agents card alike. Each is a path of a test's own.
use std::path::Path;

/// A program at `file` with `script` in it, ready to run.
pub fn program(file: &Path, script: &str) {
    use std::io::Write;
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    // Written through a pipe on Linux, where a file still open for writing
    // cannot be run.
    if cfg!(target_os = "linux") {
        let mut child = std::process::Command::new("/bin/sh").args(["-c", "exec cat > \"$0\""]).arg(file).stdin(std::process::Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(script.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success());
    } else {
        std::fs::write(file, script).unwrap();
    }
    std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Makes the program just written at `file` one that runs. On Linux a file
/// still open for writing cannot be run, and the descriptor a test wrote
/// it through is also held by a child another test forked meanwhile until
/// that child runs its own program: there the file is made again by `cp`,
/// a child alone in writing it, as the one at `file`.
pub fn ready_to_run(file: &Path) {
    if cfg!(target_os = "linux") {
        let mut again = file.as_os_str().to_owned();
        again.push(".again");
        assert!(std::process::Command::new("/bin/cp").arg("-p").arg("--").arg(file).arg(&again).status().unwrap().success());
        std::fs::rename(&again, file).unwrap();
    }
}

/// A link at `link` to `to`, as written.
pub fn link(link: &Path, to: &Path) {
    std::fs::create_dir_all(link.parent().unwrap()).unwrap();
    let _ = std::fs::remove_file(link);
    std::os::unix::fs::symlink(to, link).unwrap();
}

/// What the address at `host_and_path` answers, in the folder `releases`
/// that stands in for the network.
pub fn release(releases: &Path, host_and_path: &str, body: &str) {
    let file = releases.join(host_and_path);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(file, body).unwrap();
}

/// An agent at `file` that says `says` when asked for its version, unless a
/// file in its home holds it until it goes, and that updates itself from
/// `version` to `next` with `update`, as Claude Code and Codex do: unless
/// a file in its home says it asks first, fails, or finds nothing to do.
/// Each run is written down in `versions.log` in its home. Anything else
/// it is asked runs `rest`.
pub fn updatable(file: &Path, says: &str, version: &str, next: &str, rest: &str) {
    let real = file.display();
    let pattern = version.replace('.', "\\.");
    program(
        file,
        &format!(
            r#"#!/bin/sh
echo "${{0##*/}} $* codex=${{CODEX_HOME-none}} note=${{NOTE-none}}" >> "$HOME/versions.log"
case $1 in
--version) while [ -e "$HOME/version-waits" ]; do sleep 0.1; done; echo '{says}' ;;
update)
  if [ -e "$HOME/update-asks" ]; then printf 'Update now? [y/N] '; read answer; [ "$answer" = y ] || exit 1; fi
  if [ -e "$HOME/update-fails" ]; then echo 'The download failed.'; exit 1; fi
  [ -e "$HOME/update-idle" ] && exit 0
  sed 's/{pattern}/{next}/' '{real}' > '{real}.new' && chmod 755 '{real}.new' && mv -f '{real}.new' '{real}' && echo 'Updated to {next}.' ;;
*) {rest} ;;
esac
"#
        ),
    );
}
