//! What every process a test starts is given, whatever it loses on its
//! way: a temporary folder and a home and, on Linux, the folders of the XDG
//! base directories, each inside the test's own folder. Moonship takes its
//! own variables (`MOONSHIP_*`) away before it starts gh, a login shell or
//! a program for another: a stand-in of those that runs `moonship` again
//! finds by these only the test's folders, never the runtime folder of the
//! person who runs the tests, nor a Core of theirs that runs there.
use std::path::{Path, PathBuf};
use std::process::Command;

/// The deepest socket under the temporary folder: a chat's, in the runtime
/// folder a Mac makes of it, or in the one given on Linux.
const DEEPEST: &str = "run/moonship/chat/4294967295.sock";

/// The longest path a Unix socket may have on a Mac, its last byte left
/// for the end of the string.
const SOCKET_MOST: usize = 103;

/// The variables, with their values, for a test whose own folder is `own`
/// and whose made-up home is `home`.
pub fn sealed(own: &Path, home: &Path) -> Vec<(&'static str, PathBuf)> {
    let temporary = temporary(own);
    // Read only where it is a folder of this user's that is there.
    let trash = own.join("trash");
    made(&trash);
    let mut all = vec![
        ("TMPDIR", temporary.clone()),
        ("HOME", home.to_owned()),
        // What stands in for each agent maker's install line (Welcome), so
        // that no install a test presses reaches the network; the folder
        // the harnesses named before, now also for Cores over ssh.
        ("MOONSHIP_AGENT_INSTALLS", own.join("installs")),
        // The trash of the files a test's App moves there (Files, 0.29):
        // a folder of the test's, never the person's Trash.
        ("MOONSHIP_TRASH", trash),
        // A test ends its Core as often as it likes, and none that served
        // has fallen by that (ADR-0092). Else a Core has a minute to serve,
        // and its Keeper rests half a minute where nothing helps, as ever.
        ("MOONSHIP_TEST_RISE", "60000 0 30000".into()),
    ];
    if cfg!(target_os = "linux") {
        let run = temporary.join("run");
        made(&run);
        all.extend([
            ("XDG_RUNTIME_DIR", run),
            // Where Moonship looks when they are not given: the home's.
            ("XDG_CONFIG_HOME", home.join(".config")),
            ("XDG_STATE_HOME", home.join(".local/state")),
            ("XDG_DATA_HOME", home.join(".local/share")),
            ("XDG_CACHE_HOME", home.join(".cache")),
            // Where the processors draw the windows, each draws by itself:
            // Mesa gives a window as many threads as there are processors,
            // and with dozens of windows they only wait for each other.
            ("LP_NUM_THREADS", "0".into()),
        ]);
    }
    all
}

/// Gives `command` those variables.
pub fn seal<'a>(command: &'a mut Command, own: &Path, home: &Path) -> &'a mut Command {
    command.envs(sealed(own, home))
}

/// The same as words of `env`, `NAME='value'` each, for a stand-in's
/// script that starts its program with `env -i`.
pub fn words(own: &Path, home: &Path) -> String {
    sealed(own, home).iter().map(|(name, value)| format!("{name}='{}'", value.display())).collect::<Vec<_>>().join(" ")
}

/// Removes what `sealed` made outside the test's own folder, if anything.
pub fn end(own: &Path) {
    let _ = std::fs::remove_dir_all(short(own));
}

/// The test's temporary folder: inside its own, unless a socket there
/// would be too long for a Mac, then the short one of its own.
pub fn temporary(own: &Path) -> PathBuf {
    let inside = own.join("tmp");
    let folder = if inside.join(DEEPEST).as_os_str().len() <= SOCKET_MOST { inside } else { short(own) };
    made(&folder);
    folder
}

/// A short folder for `own` alone, named by its path.
fn short(own: &Path) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    let hash = own.as_os_str().as_bytes().iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3));
    PathBuf::from(if cfg!(target_os = "macos") { "/private/tmp" } else { "/tmp" }).join(format!("mst-{hash:016x}"))
}

fn made(folder: &Path) {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder).unwrap();
}

/// Where `moonship settings`, started by `command` with every `MOONSHIP_*`
/// variable taken away, says that its runtime folder is: never a Core's to
/// reach, the command asks none.
pub fn runtime_without_ours(command: &mut Command) -> PathBuf {
    let set: Vec<_> = command.get_envs().map(|(name, _)| name.to_owned()).collect();
    for name in set.into_iter().chain(std::env::vars_os().map(|(name, _)| name)) {
        if name.to_string_lossy().starts_with("MOONSHIP_") {
            command.env_remove(name);
        }
    }
    let out = command.output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    let told = stdout.lines().find_map(|line| line.strip_prefix(RUNTIME_SAID)).unwrap_or_else(|| panic!("no runtime folder in {stdout}"));
    PathBuf::from(told)
}

/// How `moonship settings` begins the line of its runtime folder.
pub const RUNTIME_SAID: &str = "# Moonship's runtime folder is ";

/// Whether `folder` is the test's own: inside `own`, or the short one.
pub fn is_own(folder: &Path, own: &Path) -> bool {
    folder.starts_with(own) || folder.starts_with(short(own))
}
