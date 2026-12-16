//! Projects through real CLI, Core, Keeper and Bridge processes. Use an
//! isolated home, PATH and runtime so no installed agents or accounts run.
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Host(PathBuf);

impl Host {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let dir =
            std::env::temp_dir().join(format!("mp-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(&dir).unwrap();
        Self(dir.canonicalize().unwrap())
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_moonship"));
        cmd.args(args)
            .current_dir(&self.0)
            .env_clear()
            .env("HOME", &self.0)
            .env("MOONSHIP_RUNTIME_DIR", self.0.join("r"))
            .env("MOONSHIP_RESTORE", self.0.join("state/restore"))
            .env("MOONSHIP_SETTINGS", self.0.join("config/settings"))
            .env("PATH", format!("{}/bin:/usr/bin:/bin", self.0.display()))
            .env("SHELL", "/bin/sh");
        cmd
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command(args).output().unwrap()
    }

    #[track_caller]
    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8(out.stdout).unwrap().trim_end().to_owned()
    }

    fn install(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }

    /// Replace only the SSH pipe. The two computers have different runtime,
    /// settings and home folders and use the real Bridge framing.
    fn bridge_to(&self, host: &Self) {
        self.bridge_with_shell(host, "/bin/sh", &format!("{}/bin:/usr/bin:/bin", host.0.display()));
    }

    fn bridge_with_shell(&self, host: &Self, shell: &str, path: &str) {
        self.install("bin/ssh", &format!(r#"#!/bin/sh
set -eu
cd '{dir}'
exec /usr/bin/env -i HOME='{dir}' SHELL='{shell}' PATH='{path}' MOONSHIP_RUNTIME_DIR='{dir}/r' MOONSHIP_RESTORE='{dir}/state/restore' MOONSHIP_SETTINGS='{dir}/config/settings' '{bin}' bridge serve
"#, dir = host.0.display(), bin = env!("CARGO_BIN_EXE_moonship")));
        self.ok(&["bridge", "add", "studio", "dev@studio"]);
        self.ok(&["bridge", "connect", "studio"]);
    }

    fn repo(&self) -> PathBuf {
        let folder = self.0.join("Orbit");
        std::fs::create_dir(&folder).unwrap();
        git(&folder, &["init", "--quiet", "-b", "main"]);
        git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
        folder
    }

    fn with_github(&self) -> (PathBuf, String) {
        let folder = self.repo();
        git(&folder, &["remote", "add", "origin", "https://github.com/team/Orbit.git"]);
        self.install("bin/gh", include_str!("projects/gh"));
        let card = self.ok(&["projects", "add", folder.to_str().unwrap()]);
        (folder, field(&card, "id").to_owned())
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.run(args);
        assert!(!out.status.success() && out.stdout.is_empty(), "{args:?}");
        String::from_utf8(out.stderr).unwrap()
    }

    fn with_bot(&self) -> (String, String) {
        let folder = self.0.join("Orbit");
        std::fs::create_dir(&folder).unwrap();
        self.install(".config/moonship/agents/local", include_str!("projects/local"));
        let list = self.ok(&["projects", "add", folder.to_str().unwrap()]);
        let workspace = field(&list, "id");
        let added = self.ok(&["projects", "bot-add", workspace, "Scout", "local", "Read the local notes."]);
        (workspace.to_owned(), bot_id(&added).to_owned())
    }

    fn wait_status(&self, status: &str) {
        until(|| self.ok(&["projects", "list"]).contains(&format!(r#""status":"{status}""#)));
    }

    fn client(&self, tag: u8, fields: &[u32]) -> Client {
        let mut data = vec![tag];
        for n in fields {
            data.extend(n.to_le_bytes());
        }
        self.frame(&data)
    }

    /// Over the Bridge of the only computer connected.
    fn frame(&self, data: &[u8]) -> Client {
        use std::os::unix::fs::FileTypeExt;
        let entry = std::fs::read_dir(self.0.join("r"))
            .unwrap()
            .flatten()
            .find(|e| e.file_type().unwrap().is_socket() && e.path().extension().is_some_and(|ext| ext.len() == 12))
            .unwrap();
        Self::send(&entry.path(), data)
    }

    /// As a window on this computer asks its Core.
    fn core(&self, args: &[&str]) -> Vec<u8> {
        self.worker(args).read()
    }

    /// The same, for as long as the connection is kept.
    fn worker(&self, args: &[&str]) -> Client {
        let mut call = vec![56];
        call.extend((args.len() as u32).to_le_bytes());
        for arg in args {
            call.extend((arg.len() as u32).to_le_bytes());
            call.extend(arg.as_bytes());
        }
        Self::send(&self.0.join("r/core.sock"), &call)
    }

    fn send(socket: &std::path::Path, data: &[u8]) -> Client {
        use std::io::Write;
        let mut stream = std::os::unix::net::UnixStream::connect(socket).unwrap();
        stream.set_read_timeout(Some(std::time::Duration::from_secs(4))).unwrap();
        stream.write_all(&(data.len() as u32).to_le_bytes()).unwrap();
        stream.write_all(data).unwrap();
        Client(stream)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.0.join("bin/ssh").exists() {
            let _ = self.run(&["bridge", "disconnect", "studio"]);
        }
        let _ = self.run(&["shutdown"]);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn field<'a>(text: &'a str, key: &str) -> &'a str {
    text.split_once(&format!(r#""{key}":""#)).unwrap().1.split_once('"').unwrap().0
}

fn until(mut ready: impl FnMut() -> bool) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(8);
    while !ready() {
        assert!(std::time::Instant::now() < end, "timed out");
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
}

fn git(folder: &std::path::Path, args: &[&str]) {
    let out = Command::new("/usr/bin/git")
        .env_clear()
        .env("HOME", folder)
        .env("PATH", "/usr/bin:/bin")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .current_dir(folder)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.invalid", "-c", "core.hooksPath=/dev/null"])
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn bot_id(list: &str) -> &str {
    field(list.split_once(r#""bots":["#).unwrap().1, "id")
}

#[track_caller]
fn assert_only_bot_revision_changed(before: &str, after: &str) {
    let (old, new) = (field(before, "revision"), field(after, "revision"));
    assert_ne!(old, new);
    assert_eq!(new.len(), 32);
    assert!(new.bytes().all(|b| b.is_ascii_hexdigit()));
    assert_eq!(after, before.replace(old, new));
}

fn unix_time() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

fn integer(list: &str, key: &str) -> u64 {
    list.split_once(&format!(r#""{key}":"#))
        .unwrap()
        .1
        .split(|c: char| !c.is_ascii_digit())
        .next()
        .unwrap()
        .parse()
        .unwrap()
}

fn clarifying_bot(host: &Host) -> String {
    let (_, bot) = host.with_bot();
    host.install(
        ".config/moonship/agents/local",
        r#"#!/bin/sh
set -eu
prompt=$(cat)
while [ -f "$HOME/busy" ]; do sleep 0.02; done
case "$prompt" in
    *"Which file?"*"notes.txt"*) echo "Checked the notes." ;;
    *)
        token=$(printf '%s' "$prompt" | sed -n 's/.*"moonship":"\([0-9a-f]*\)".*/\1/p' | head -1)
        printf '{"moonship":"%s","clarify":"Which file?"}\n' "$token"
        ;;
esac
"#,
    );
    bot
}

/// A mobile client can request a Split and follow revisions over the
/// same public Bridge used by the CLI on this pair of computers.
struct Client(std::os::unix::net::UnixStream);

impl Client {
    fn read(&mut self) -> Vec<u8> {
        use std::io::Read;
        let mut length = [0; 4];
        self.0.read_exact(&mut length).unwrap();
        let length = u32::from_le_bytes(length) as usize;
        assert!((1..1 << 20).contains(&length));
        let mut frame = vec![0; length];
        self.0.read_exact(&mut frame).unwrap();
        frame
    }

    fn projects_revision(&mut self) -> u64 {
        loop {
            let frame = self.read();
            if frame[0] == 14 {
                continue;
            } // Terminal facts
            assert_eq!(frame[0], 13);
            assert!(frame.len() >= 1 + 5 * 4 + 2 * 8, "missing Sidebar revisions");
            let revision = u64::from_le_bytes(*frame.last_chunk().unwrap());
            assert_ne!(revision, 0);
            return revision;
        }
    }
}

#[path = "projects/bots.rs"]
mod bots;

#[path = "projects/bridge.rs"]
mod bridge;

#[path = "projects/deletion.rs"]
mod deletion;

#[path = "projects/github.rs"]
mod github;

#[path = "projects/schedules.rs"]
mod schedules;

#[path = "projects/workspaces.rs"]
mod workspaces;

#[path = "agents/environment.rs"]
mod environment;
