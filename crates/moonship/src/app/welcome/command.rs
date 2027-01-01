//! The `moonship` command in every terminal: a link in `~/.local/bin`, the
//! folder Moonship's Linux package and its install on another computer
//! put it in, to the program that runs now; and the line a shell needs to
//! look in that folder, where its PATH does not.
use crate::store::{New, Store};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What there is of the command, read beside the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    /// `~/.local/bin`.
    pub folder: PathBuf,
    pub link: Link,
    /// Whether a new login shell looks in the folder; None where that could
    /// not be read.
    pub on_path: Option<bool>,
    /// The file the login shell keeps its own setup in, and the line that
    /// adds the folder to its PATH; no file for a shell whose setup Moonship
    /// does not know, where the line is the folder alone.
    pub rc: Option<PathBuf>,
    pub line: String,
    /// The line is in that file already.
    pub added: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Link {
    None,
    /// A link to this Moonship, or to the same program.
    Ours,
    /// Another `moonship` there, which Moonship never replaces.
    Other(String),
}

/// Reads what there is, for the program `exe`, in `home`, for `shell`; and
/// `login_path`, the PATH a login shell has; `variable`, one of the login
/// shell's environment.
pub fn look(exe: &Path, home: &Path, shell: &str, login_path: Option<&OsStr>, variable: &dyn Fn(&str) -> Option<OsString>) -> Command {
    let folder = home.join(".local").join("bin");
    let file = folder.join("moonship");
    let link = match std::fs::symlink_metadata(&file) {
        Err(_) => Link::None,
        Ok(_) if same(&file, exe) => Link::Ours,
        Ok(meta) if meta.file_type().is_symlink() => Link::Other(std::fs::read_link(&file).map(|to| to.display().to_string()).unwrap_or_default()),
        Ok(_) => Link::Other(String::new()),
    };
    let on_path = login_path.map(|path| std::env::split_paths(path).any(|dir| dir == folder));
    let (rc, line) = setup(home, shell, variable).map_or((None, "$HOME/.local/bin".to_owned()), |(rc, line)| (Some(rc), line));
    let added = rc.as_deref().is_some_and(|rc| read_setup(rc).ok().flatten().is_some_and(|text| text.lines().any(|known| known.trim() == line)));
    Command { folder, link, on_path, rc, line, added }
}

/// Whether two paths are one program.
fn same(one: &Path, other: &Path) -> bool {
    match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}

/// The file a login shell reads its setup from, which every Terminal of
/// Moonship's is, and the line that puts `~/.local/bin` last on its PATH,
/// so that it never goes before another program of the same name, as T3
/// Code's `pathSetup` (`packages/shared/src/shell.ts`) does. `variable` is
/// one of the login shell's environment. Never a file whose being there
/// would keep the shell from reading one the person has; none for a shell
/// whose setup Moonship does not know.
pub fn setup(home: &Path, shell: &str, variable: &dyn Fn(&str) -> Option<OsString>) -> Option<(PathBuf, String)> {
    let name = Path::new(shell).file_name().and_then(OsStr::to_str).unwrap_or_default();
    let posix = r#"export PATH="$PATH:$HOME/.local/bin""#.to_owned();
    // The folder a variable names; the usual one where it is not set; none
    // where it is not a plain folder, as the usual one is not read then.
    let named = |name: &str, usual: PathBuf| match variable(name).filter(|value| !value.is_empty()) {
        None => Some(usual),
        Some(value) => Some(PathBuf::from(value)).filter(|folder| folder.is_absolute()),
    };
    match name {
        // zsh reads each of its files there is, `.zshrc` in ZDOTDIR. One
        // set in ~/.zshenv without `export` is not seen from outside: no
        // file then, rather than one zsh never reads.
        "zsh" if variable("ZDOTDIR").is_none() && sets_zdotdir(&home.join(".zshenv")) => None,
        "zsh" => Some((named("ZDOTDIR", home.to_owned())?.join(".zshrc"), posix)),
        // A login bash reads only the first of these there is: that one,
        // and `.bash_profile` made only where there is none.
        "bash" => {
            let first = [".bash_profile", ".bash_login", ".profile"].into_iter().map(|file| home.join(file)).find(|file| file.exists());
            Some((first.unwrap_or_else(|| home.join(".bash_profile")), posix))
        }
        // fish reads `config.fish` after its `conf.d`, both.
        "fish" => Some((named("XDG_CONFIG_HOME", home.join(".config"))?.join("fish").join("config.fish"), "fish_add_path --append --path $HOME/.local/bin".to_owned())),
        // A login sh, dash or ksh reads `~/.profile` alone.
        "sh" | "dash" | "ksh" | "mksh" => Some((home.join(".profile"), posix)),
        _ => None,
    }
}

/// Whether a zsh file sets ZDOTDIR.
fn sets_zdotdir(file: &Path) -> bool {
    read_setup(file).ok().flatten().is_some_and(|text| text.lines().any(|line| {
        let line = line.trim_start();
        let line = line.strip_prefix("export ").map_or(line, str::trim_start);
        line.starts_with("ZDOTDIR=")
    }))
}

/// The most of a shell's file that is read.
const MOST: u64 = 1 << 20;

/// A shell's file: its words, None where there is none. Only a file, or a
/// link to one, of 1 MB at most.
fn read_setup(file: &Path) -> Result<Option<String>, String> {
    use std::io::Read;
    let shown = file.display();
    let meta = match std::fs::metadata(file) {
        Ok(meta) => meta,
        // A link to nothing is not a file to make where it points.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && std::fs::symlink_metadata(file).is_err() => return Ok(None),
        Err(e) => return Err(format!("Cannot read {shown}: {e}.")),
    };
    if !meta.is_file() {
        return Err(format!("{shown} is not a file, which Moonship leaves as it is."));
    }
    if meta.len() > MOST {
        return Err(format!("{shown} is larger than 1 MB, so Moonship leaves it to you: add the line yourself."));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file).and_then(|opened| opened.take(MOST + 1).read_to_end(&mut bytes)).map_err(|e| format!("Cannot read {shown}: {e}."))?;
    if bytes.len() as u64 > MOST {
        return Err(format!("{shown} is larger than 1 MB, so Moonship leaves it to you: add the line yourself."));
    }
    // A comment in other letters than UTF-8 is none of this.
    Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
}

/// Puts the link in the folder, making the folder; never over a file of
/// another program.
pub fn install(exe: &Path, folder: &Path) -> Result<PathBuf, String> {
    let file = folder.join("moonship");
    let target = std::fs::canonicalize(exe).map_err(|e| format!("Cannot find this Moonship's program: {e}."))?;
    match std::fs::symlink_metadata(&file) {
        Ok(_) if same(&file, &target) => return Ok(file),
        Ok(_) => return Err(format!("{} is another program, which Moonship leaves as it is.", file.display())),
        Err(_) => {}
    }
    std::fs::create_dir_all(folder).map_err(|e| format!("Cannot make {}: {e}.", folder.display()))?;
    // Made beside it and renamed over nothing: never half a link.
    let new = folder.join(format!(".moonship.{}", std::process::id()));
    let _ = std::fs::remove_file(&new);
    std::os::unix::fs::symlink(&target, &new).map_err(|e| format!("Cannot make a link in {}: {e}.", folder.display()))?;
    if std::fs::symlink_metadata(&file).is_ok() {
        let _ = std::fs::remove_file(&new);
        return Err(format!("{} is another program, which Moonship leaves as it is.", file.display()));
    }
    std::fs::rename(&new, &file).map_err(|e| {
        let _ = std::fs::remove_file(&new);
        format!("Cannot make {}: {e}.", file.display())
    })?;
    Ok(file)
}

/// Adds the line at the end of the shell's file, once, after a comment that
/// says who put it there; every line that was there stays as it was. It is
/// there whole or not at all: a part of it, as of a full disk, would be an
/// error in each login shell. A file that a link points to, as dotfiles kept
/// elsewhere are, stays where it is.
pub fn add_line(rc: &Path, line: &str) -> Result<(), String> {
    read_setup(rc)?;
    let has = |bytes: &[u8]| bytes.split(|byte| *byte == b'\n').any(|known| known.trim_ascii() == line.as_bytes());
    Store::new(rc).at_most(MOST).theirs().change(has, |held| {
        let held = held.unwrap_or_default();
        if has(held) {
            return Ok((New::Same, ()));
        }
        let gap = if held.is_empty() || held.ends_with(b"\n\n") { "" } else if held.ends_with(b"\n") { "\n" } else { "\n\n" };
        let added = format!("{gap}# The moonship command, as Moonship's Welcome page added it.\n{line}\n");
        Ok((New::Bytes([held, added.as_bytes()].concat()), ()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ms-welcome-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn the_link_goes_to_this_program_and_never_over_another() {
        let home = folder("link");
        let exe = home.join("Moonship");
        std::fs::write(&exe, "#!/bin/sh\n").unwrap();
        let bin = home.join(".local/bin");
        let none = |_: &str| None;
        assert_eq!(look(&exe, &home, "/bin/zsh", None, &none).link, Link::None);
        let file = install(&exe, &bin).unwrap();
        assert_eq!(std::fs::canonicalize(&file).unwrap(), std::fs::canonicalize(&exe).unwrap());
        assert_eq!(look(&exe, &home, "/bin/zsh", Some(OsStr::new("/usr/bin:/nope")), &none), Command {
            folder: bin.clone(),
            link: Link::Ours,
            on_path: Some(false),
            rc: Some(home.join(".zshrc")),
            line: r#"export PATH="$PATH:$HOME/.local/bin""#.into(),
            added: false
        });
        // Again: nothing changes.
        install(&exe, &bin).unwrap();
        // Another program's file stays, byte for byte.
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "theirs").unwrap();
        assert!(install(&exe, &bin).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs");
        assert_eq!(look(&exe, &home, "/bin/zsh", None, &none).link, Link::Other(String::new()));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_path_line_is_added_once_at_the_end_and_what_was_there_stays() {
        let home = folder("rc");
        let rc = home.join(".zshrc");
        let line = r#"export PATH="$PATH:$HOME/.local/bin""#;
        std::fs::write(&rc, "alias ll='ls -l'\nexport EDITOR=vim").unwrap();
        add_line(&rc, line).unwrap();
        add_line(&rc, line).unwrap();
        let text = std::fs::read_to_string(&rc).unwrap();
        assert_eq!(text, format!("alias ll='ls -l'\nexport EDITOR=vim\n\n# The moonship command, as Moonship's Welcome page added it.\n{line}\n"));
        // A file that is not there yet is made with the line alone.
        let fish = home.join(".config/fish/config.fish");
        add_line(&fish, "fish_add_path --append --path $HOME/.local/bin").unwrap();
        assert!(std::fs::read_to_string(&fish).unwrap().ends_with("\nfish_add_path --append --path $HOME/.local/bin\n"));
        // Neither a folder nor a file too large to read is written to.
        assert!(add_line(&home.join(".config"), line).is_err());
        let large = home.join(".large");
        std::fs::write(&large, vec![b'#'; MOST as usize + 1]).unwrap();
        assert!(add_line(&large, line).is_err() && std::fs::metadata(&large).unwrap().len() == MOST + 1);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_login_shell_gets_its_line_in_the_file_it_reads_and_no_file_that_would_hide_one() {
        let home = folder("shells");
        let none = |_: &str| None;
        let file = |shell: &str| setup(&home, shell, &none).map(|(rc, _)| rc);
        // bash reads the first there is of three: a home with `.profile`
        // alone gets its line there, never a new `.bash_profile` that would
        // keep bash from reading it.
        std::fs::write(home.join(".profile"), "export EDITOR=vim\n").unwrap();
        assert_eq!(file("/bin/bash"), Some(home.join(".profile")));
        let (rc, line) = setup(&home, "/bin/bash", &none).unwrap();
        add_line(&rc, &line).unwrap();
        assert!(!home.join(".bash_profile").exists() && std::fs::read_to_string(home.join(".profile")).unwrap().starts_with("export EDITOR=vim\n"));
        std::fs::write(home.join(".bash_login"), "").unwrap();
        assert_eq!(file("/usr/local/bin/bash"), Some(home.join(".bash_login")));
        std::fs::remove_file(home.join(".bash_login")).unwrap();
        std::fs::remove_file(home.join(".profile")).unwrap();
        assert_eq!(file("/bin/bash"), Some(home.join(".bash_profile")));
        assert_eq!(file("/bin/sh"), Some(home.join(".profile")));
        // zsh and fish in the folders the login shell names.
        let zdotdir = |name: &str| (name == "ZDOTDIR").then(|| OsString::from("/z/dot"));
        assert_eq!(setup(&home, "/bin/zsh", &zdotdir).map(|(rc, _)| rc), Some(PathBuf::from("/z/dot/.zshrc")));
        assert_eq!(setup(&home, "/bin/zsh", &|_: &str| Some(OsString::from("z/dot"))), None);
        assert_eq!(file("/opt/homebrew/bin/fish"), Some(home.join(".config/fish/config.fish")));
        // A ZDOTDIR that only zsh sees: no file rather than one never read.
        std::fs::write(home.join(".zshenv"), "  export ZDOTDIR=\"$HOME/.config/zsh\"\n").unwrap();
        assert_eq!(file("/bin/zsh"), None);
        // A shell Moonship does not know the setup of.
        assert_eq!(file("/bin/tcsh"), None);
        let _ = std::fs::remove_dir_all(&home);
    }
}

/// Bash itself is asked whether it reads what is left.
#[test]
fn a_line_that_the_disk_has_no_room_for_breaks_no_login_shell() {
    let mine = format!("#{}\n", "a".repeat(947));
    let bash = |dir: &Path| {
        let out = std::process::Command::new("/bin/bash").args(["--noprofile", "--norc", "-n"]).arg(dir.join(".bash_profile")).env_remove("BASH_ENV").output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty(), "{}", String::from_utf8_lossy(&out.stderr));
    };
    let adds = |dir: &Path| {
        let (rc, line) = setup(dir, "/bin/bash", &|_| None).unwrap();
        add_line(&rc, &line).map(|()| line)
    };
    crate::alone::at_every_step(
        |dir| std::fs::write(dir.join(".bash_profile"), &mine).unwrap(),
        |dir| drop(adds(dir)),
        |dir, how| {
            let held = || std::fs::read_to_string(dir.join(".bash_profile")).unwrap();
            bash(dir);
            assert!(held().starts_with(&mine), "{how}");
            let line = adds(dir).unwrap();
            bash(dir);
            assert_eq!(held().matches(&line).count(), 1, "{how}: {}", held());
        },
    );
}
