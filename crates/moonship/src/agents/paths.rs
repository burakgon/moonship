//! An agent list does no shell work. Share the directory walks within a
//! listing, but let the next one see newly installed and removed versions.
use super::variable;
use crate::sys;
use std::cell::OnceCell;
use std::path::{Path, PathBuf};

#[derive(Default)]
pub struct Paths {
    extra: OnceCell<Vec<PathBuf>>,
}

impl Paths {
    pub fn find(&self, name: &str) -> Option<PathBuf> {
        // A CLI caller's explicit PATH wins. In particular never interpret
        // an empty or relative entry in the project we are about to open.
        let path = std::env::var_os("PATH").unwrap_or_default();
        std::env::split_paths(&path)
            .filter(|dir| dir.is_absolute())
            .map(|dir| dir.join(name))
            .find(|file| sys::executable(file))
            .or_else(|| self.extra().iter().map(|dir| dir.join(name)).find(|file| sys::executable(file)))
    }

    pub(super) fn extra(&self) -> &[PathBuf] {
        self.extra.get_or_init(folders)
    }
}

fn absolute(name: &str) -> Option<PathBuf> {
    variable(name).filter(|p| p.is_absolute())
}

fn folders() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut add = |dir: PathBuf| {
        if !dir.as_os_str().as_encoded_bytes().contains(&b':') && !dirs.contains(&dir) && dir.is_dir() {
            dirs.push(dir);
        }
    };
    for (name, suffix) in [
        ("NVM_BIN", ""), ("FNM_MULTISHELL_PATH", "bin"), ("VOLTA_HOME", "bin"),
        ("MISE_DATA_DIR", "shims"), ("ASDF_DATA_DIR", "shims"), ("PNPM_HOME", ""), ("PNPM_HOME", "bin"),
        ("NPM_CONFIG_PREFIX", "bin"), ("npm_config_prefix", "bin"), ("YARN_PREFIX", "bin"),
        ("BUN_INSTALL", "bin"), ("DENO_INSTALL", "bin"), ("CARGO_HOME", "bin"),
        ("HOMEBREW_PREFIX", "bin"),
    ] {
        if let Some(root) = absolute(name) {
            add(root.join(suffix));
        }
    }
    if let Some(home) = absolute("HOME") {
        for dir in [
            ".local/bin", ".opencode/bin", ".bun/bin", ".cargo/bin", ".deno/bin",
            ".volta/bin", ".asdf/shims", ".local/share/mise/shims",
            "Library/pnpm", "Library/pnpm/bin", ".pnpm", ".pnpm/bin",
            ".npm-global/bin", ".npm-packages/bin", ".npm/bin", ".npm-prefix/bin", ".yarn/bin",
            ".config/yarn/global/node_modules/.bin", ".nix-profile/bin",
            ".local/state/nix/profile/bin", ".linuxbrew/bin",
        ] {
            add(home.join(dir));
        }
        if let Some(prefix) = npm_prefix(&home) {
            add(prefix.join("bin"));
        }
        let data = absolute("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share"));
        add(data.join("pnpm"));
        add(data.join("pnpm/bin"));
        if let Some(state) = absolute("XDG_STATE_HOME") {
            add(state.join("nix/profile/bin"));
        }
        let config = absolute("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config"));
        for nvm in [absolute("NVM_DIR").unwrap_or_else(|| home.join(".nvm")), config.join("nvm")] {
            let default = sys::small_text(&nvm.join("alias/default"), 128);
            versions(&nvm.join("versions/node"), "bin", default.as_deref(), &mut add);
        }
        for root in [
            absolute("FNM_DIR").unwrap_or_else(|| data.join("fnm")), home.join("Library/Application Support/fnm"), home.join(".fnm"),
        ] {
            add(root.join("aliases/default/bin"));
            versions(&root.join("node-versions"), "installation/bin", None, &mut add);
        }
        for (root, node) in [
            (absolute("MISE_DATA_DIR").unwrap_or_else(|| data.join("mise")), "node"),
            (absolute("ASDF_DATA_DIR").unwrap_or_else(|| home.join(".asdf")), "nodejs"),
        ] {
            add(root.join("shims"));
            versions(&root.join("installs").join(node), "bin", None, &mut add);
        }
    }
    // Finder, sshd and Linux launchers. Do not expand a restricted PATH
    // with system-wide installations on an unrelated CLI invocation.
    if system_path() {
        for dir in system_folders() {
            add(dir);
        }
    }
    dirs
}

/// For tests only: the folders a launch with the system's PATH looks in
/// besides, in place of the system-wide installations (a list as PATH is
/// written; empty, none). The tests set it to a folder of their own, so
/// that no window or command of theirs finds this computer's real agents.
pub const SYSTEM_FOLDERS_STAND_IN: &str = "MOONSHIP_TEST_SYSTEM_BIN";

/// The system-wide installations a launch with the system's PATH looks in.
fn system_folders() -> Vec<PathBuf> {
    if let Some(list) = std::env::var_os(SYSTEM_FOLDERS_STAND_IN) {
        return std::env::split_paths(&list).filter(|dir| dir.is_absolute()).collect();
    }
    // /home on macOS is an automount. Even a failed stat can take longer
    // than a frame.
    let linux: &[&str] = if cfg!(target_os = "linux") { &["/home/linuxbrew/.linuxbrew/bin", "/run/current-system/sw/bin"] } else { &[] };
    ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin", "/nix/var/nix/profiles/default/bin"].iter().chain(linux).map(PathBuf::from).collect()
}

fn system_path() -> bool {
    let Some(path) = std::env::var_os("PATH") else { return true };
    let exe = std::env::current_exe().ok();
    let dirs = std::env::split_paths(&path).filter(|p| Some(p.as_path()) != exe.as_deref().and_then(Path::parent));
    let mut standard = false;
    for dir in dirs {
        match dir.to_str() {
            Some("/bin" | "/usr/bin" | "/snap/bin" | "/usr/games" | "/usr/local/games") => {}
            Some("/sbin" | "/usr/sbin" | "/usr/local/bin" | "/usr/local/sbin") => standard = true,
            _ => return false,
        }
    }
    standard
}

// Read only a literal global prefix. No project .npmrc, substitutions,
// execution or diagnostics (other lines can contain credentials).
fn npm_prefix(home: &Path) -> Option<PathBuf> {
    let text = sys::small_text(&home.join(".npmrc"), 64 << 10)?;
    let value = text.lines().rev().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "prefix").then(|| value.trim().trim_matches(['"', '\'']))
    })?;
    for start in ["~/", "$HOME/", "${HOME}/"] {
        if let Some(relative) = value.strip_prefix(start) {
            return Some(home.join(relative));
        }
    }
    Path::new(value).is_absolute().then(|| value.into())
}

// One level only. A default like v20 or 20.11 takes precedence, then
// newest first numerically (22.10 before 22.9), independent of readdir.
fn versions(root: &Path, bin: &str, default: Option<&str>, add: &mut impl FnMut(PathBuf)) {
    let Ok(entries) = root.read_dir() else { return };
    let default = default.unwrap_or_default().trim().trim_start_matches('v');
    let mut found = Vec::new();
    for entry in entries.take(256).flatten() {
        let name = entry.file_name();
        let Some(version) = name.to_str() else { continue };
        let version = version.trim_start_matches('v');
        let Some(parts) = version.split('.').map(|n| n.parse::<u32>().ok()).collect::<Option<Vec<_>>>() else { continue };
        let preferred = version.strip_prefix(default).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
        found.push((preferred, parts, entry.path()));
    }
    found.sort_unstable();
    for (_, _, dir) in found.into_iter().rev() {
        add(dir.join(bin));
    }
}
