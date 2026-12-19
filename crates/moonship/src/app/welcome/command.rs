//! The `moonship` command in every terminal: a link in `~/.local/bin`, the
//! folder Moonship's Linux package and its install on another computer
//! put it in, to the program that runs now; and the line a shell needs to
//! look in that folder, where its PATH does not.
use std::ffi::OsStr;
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
    /// The file a shell keeps its own setup in, as a person names it, and
    /// the line that adds the folder to its PATH.
    pub rc: PathBuf,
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
/// `login_path`, the PATH a login shell has.
pub fn look(exe: &Path, home: &Path, shell: &str, login_path: Option<&OsStr>) -> Command {
    let folder = home.join(".local").join("bin");
    let file = folder.join("moonship");
    let link = match std::fs::symlink_metadata(&file) {
        Err(_) => Link::None,
        Ok(_) if same(&file, exe) => Link::Ours,
        Ok(meta) if meta.file_type().is_symlink() => Link::Other(std::fs::read_link(&file).map(|to| to.display().to_string()).unwrap_or_default()),
        Ok(_) => Link::Other(String::new()),
    };
    let on_path = login_path.map(|path| std::env::split_paths(path).any(|dir| dir == folder));
    let (rc, line) = setup(home, shell);
    let added = std::fs::read_to_string(&rc).is_ok_and(|text| text.lines().any(|known| known.trim() == line));
    Command { folder, link, on_path, rc, line, added }
}

/// Whether two paths are one program.
fn same(one: &Path, other: &Path) -> bool {
    match (std::fs::canonicalize(one), std::fs::canonicalize(other)) {
        (Ok(one), Ok(other)) => one == other,
        _ => false,
    }
}

/// The file a shell reads its setup from, and the line that puts
/// `~/.local/bin` on its PATH, as T3 Code's `pathSetup` gives them
/// (`packages/shared/src/shell.ts`).
pub fn setup(home: &Path, shell: &str) -> (PathBuf, String) {
    let name = Path::new(shell).file_name().and_then(OsStr::to_str).unwrap_or_default();
    let posix = r#"export PATH="$HOME/.local/bin:$PATH""#.to_owned();
    match name {
        "zsh" => {
            let folder = std::env::var_os("ZDOTDIR").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home.to_owned());
            (folder.join(".zshrc"), posix)
        }
        "bash" if cfg!(target_os = "macos") => (home.join(".bash_profile"), posix),
        "bash" => (home.join(".bashrc"), posix),
        "fish" => {
            let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|dir| dir.is_absolute()).unwrap_or_else(|| home.join(".config"));
            (config.join("fish").join("config.fish"), "fish_add_path --append --path $HOME/.local/bin".to_owned())
        }
        _ => (home.join(".profile"), posix),
    }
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
/// says who put it there; every line that was there stays as it was.
pub fn add_line(rc: &Path, line: &str) -> Result<(), String> {
    use std::io::Write;
    let text = match std::fs::read_to_string(rc) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("Cannot read {}: {e}.", rc.display())),
    };
    if text.lines().any(|known| known.trim() == line) {
        return Ok(());
    }
    if let Some(folder) = rc.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("Cannot make {}: {e}.", folder.display()))?;
    }
    let gap = if text.is_empty() || text.ends_with("\n\n") { "" } else if text.ends_with('\n') { "\n" } else { "\n\n" };
    let added = format!("{gap}# The moonship command, as Moonship's Welcome page added it.\n{line}\n");
    // Added at its end, as a person would: a file a link points to, as
    // dotfiles kept elsewhere are, stays where it is.
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(rc).map_err(|e| format!("Cannot write {}: {e}.", rc.display()))?;
    file.write_all(added.as_bytes()).map_err(|e| format!("Cannot write {}: {e}.", rc.display()))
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
        assert_eq!(look(&exe, &home, "/bin/zsh", None).link, Link::None);
        let file = install(&exe, &bin).unwrap();
        assert_eq!(std::fs::canonicalize(&file).unwrap(), std::fs::canonicalize(&exe).unwrap());
        assert_eq!(look(&exe, &home, "/bin/zsh", Some(OsStr::new("/usr/bin:/nope"))), Command {
            folder: bin.clone(),
            link: Link::Ours,
            on_path: Some(false),
            rc: setup(&home, "/bin/zsh").0,
            line: r#"export PATH="$HOME/.local/bin:$PATH""#.into(),
            added: false
        });
        // Again: nothing changes.
        install(&exe, &bin).unwrap();
        // Another program's file stays, byte for byte.
        std::fs::remove_file(&file).unwrap();
        std::fs::write(&file, "theirs").unwrap();
        assert!(install(&exe, &bin).is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "theirs");
        assert_eq!(look(&exe, &home, "/bin/zsh", None).link, Link::Other(String::new()));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_path_line_is_added_once_at_the_end_and_what_was_there_stays() {
        let home = folder("rc");
        let rc = home.join(".zshrc");
        let line = r#"export PATH="$HOME/.local/bin:$PATH""#;
        std::fs::write(&rc, "alias ll='ls -l'\nexport EDITOR=vim").unwrap();
        add_line(&rc, line).unwrap();
        add_line(&rc, line).unwrap();
        let text = std::fs::read_to_string(&rc).unwrap();
        assert_eq!(text, format!("alias ll='ls -l'\nexport EDITOR=vim\n\n# The moonship command, as Moonship's Welcome page added it.\n{line}\n"));
        // A file that is not there yet is made with the line alone.
        let fish = home.join(".config/fish/config.fish");
        add_line(&fish, "fish_add_path --append --path $HOME/.local/bin").unwrap();
        assert!(std::fs::read_to_string(&fish).unwrap().ends_with("\nfish_add_path --append --path $HOME/.local/bin\n"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
