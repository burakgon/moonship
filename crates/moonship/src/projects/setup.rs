//! A project's setup: the one command that runs where a new workspace is
//! made, before its agent, such as installing its packages. Moonship
//! proposes it from the project's main checkout, never from a branch; a
//! person's tick is the yes, kept on the computer that has the folder,
//! beside the projects' own file. Only the saved text runs, never the file:
//! when the file it came from says something else, the yes is gone.

use super::repositories::{follow, holds};
use super::small;
use crate::json::{self, Kind, Value, quoted};
use std::collections::BTreeMap;
use std::path::Path;

/// The most of a file read to propose from.
const READ_MOST: usize = 256 << 10;
/// The longest command kept.
pub const COMMAND_MOST: usize = 16 << 10;

/// What the project proposes: the command, the file it came from, and the
/// SHA-256 of what it was proposed from.
#[derive(Debug, Clone, PartialEq)]
pub struct Proposal {
    pub command: String,
    pub from: String,
    pub hash: String,
}

/// What a person saved for a project: the command, whether it runs, and
/// the hash of what it was proposed from; empty for their own words.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub command: String,
    pub on: bool,
    pub hash: String,
}

/// What a project's line says now, and whether its command runs.
#[derive(Debug, Clone, PartialEq)]
pub struct State {
    pub command: String,
    pub on: bool,
    /// The file it was proposed from; empty for one's own words.
    pub from: String,
}

impl State {
    pub fn json(&self) -> String {
        format!(r#"{{"command":{},"on":{},"from":{}}}"#, quoted(&self.command), self.on, quoted(&self.from))
    }
}

fn hex(bytes: &[u8]) -> String {
    crate::sys::sha256(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn read(root: &Path, name: &str) -> Option<String> {
    let path = root.join(name);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() as usize > READ_MOST {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// A command as a file says it: one that is not empty, not too long, and
/// without a byte that is not text.
fn command(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text.len() <= COMMAND_MOST && !text.contains('\0')).then(|| text.to_owned())
}

/// What the project's main checkout at `root` proposes: the first of the
/// other tools' files that says a setup, else the install its one lockfile
/// implies. A file that is not read cleanly proposes nothing.
pub fn propose(root: &Path) -> Option<Proposal> {
    type Reader = fn(&str) -> Option<String>;
    let files: [(&str, Reader); 6] = [
        (".conductor/settings.toml", |text| toml(text, &["scripts", "setup"])),
        ("conductor.json", |text| json_str(text, &["scripts", "setup"])),
        ("orca.yaml", |text| yaml(text, "scripts", "setup")),
        (".cursor/worktrees.json", cursor),
        ("t3.json", t3),
        (".codex/environments/environment.toml", |text| toml(text, &["setup", "script"])),
    ];
    for (name, reader) in files {
        if let Some(text) = read(root, name) {
            // A file there that says no setup leaves it to the next.
            if let Some(command) = reader(&text).and_then(|c| command(&c)) {
                return Some(Proposal { command, from: name.to_owned(), hash: hex(text.as_bytes()) });
            }
        }
    }
    lockfile(root)
}

/// The install the one lockfile at the root implies; none for two of
/// different tools. Cargo and Go need none.
fn lockfile(root: &Path) -> Option<Proposal> {
    let has = |name: &str| root.join(name).is_file();
    let mut found: Vec<(&str, String)> = vec![];
    if has("pnpm-lock.yaml") {
        found.push(("pnpm-lock.yaml", "pnpm install --frozen-lockfile".into()));
    }
    for name in ["bun.lock", "bun.lockb"] {
        if has(name) {
            found.push((name, "bun install --frozen-lockfile".into()));
            break;
        }
    }
    if has("package-lock.json") {
        found.push(("package-lock.json", "npm ci".into()));
    }
    if has("yarn.lock") {
        let berry = has(".yarnrc.yml");
        found.push(("yarn.lock", if berry { "yarn install --immutable" } else { "yarn install --frozen-lockfile" }.into()));
    }
    if has("uv.lock") {
        found.push(("uv.lock", "uv sync --frozen".into()));
    }
    if has("Gemfile.lock") {
        found.push(("Gemfile.lock", "bundle install".into()));
    }
    if has("composer.lock") {
        found.push(("composer.lock", "composer install".into()));
    }
    match found.as_slice() {
        // What it was proposed from is the lockfile's kind, not its text:
        // a new dependency asks nothing anew, another tool does.
        [(name, command)] => Some(Proposal { command: command.clone(), from: (*name).to_owned(), hash: hex(format!("lockfile {name} {command}").as_bytes()) }),
        _ => None,
    }
}

fn json_str(text: &str, keys: &[&str]) -> Option<String> {
    let value = json::parse(text)?;
    let mut at = &value;
    for key in keys {
        at = at.get(key)?;
    }
    at.as_str().map(str::to_owned)
}

/// Cursor's `setup-worktree-unix`, else `setup-worktree`: commands joined
/// by `&&`, or a script's path.
fn cursor(text: &str) -> Option<String> {
    let value = json::parse(text)?;
    let setup = value.get("setup-worktree-unix").or_else(|| value.get("setup-worktree"))?;
    match &setup.kind {
        Kind::String(path) => Some(path.clone()),
        Kind::Array(items) => {
            let commands: Option<Vec<&str>> = items.iter().map(Value::as_str).collect();
            let commands: Vec<&str> = commands?.into_iter().map(str::trim).filter(|c| !c.is_empty()).collect();
            (!commands.is_empty()).then(|| commands.join(" && "))
        }
        _ => None,
    }
}

/// T3 Code's script that runs when a worktree is made.
fn t3(text: &str) -> Option<String> {
    let value = json::parse(text)?;
    let Kind::Array(scripts) = &value.get("scripts")?.kind else { return None };
    scripts
        .iter()
        .find(|s| matches!(s.get("runOnWorktreeCreate").map(|v| &text[v.start..v.end]), Some("true")))
        .and_then(|s| s.get("command"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

/// The string at `keys` of a TOML file: in a table `[a]` with `b = …`, or
/// as `a.b = …`. Basic and literal strings, on one line or many; anything
/// else is not read.
pub fn toml(text: &str, keys: &[&str; 2]) -> Option<String> {
    toml_string(toml_value(text, keys)?)
}

/// The same, whatever it is: the text from where the value starts.
pub(crate) fn toml_value<'a>(text: &'a str, keys: &[&str; 2]) -> Option<&'a str> {
    let [table, key] = keys;
    let mut current = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        let (line, next) = rest.split_once('\n').unwrap_or((rest, ""));
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            current = trimmed.trim_start_matches('[').split(']').next().unwrap_or("").trim().to_owned();
            rest = next;
            continue;
        }
        if let Some((name, value)) = trimmed.split_once('=') {
            let name = name.trim().trim_matches('"');
            let wanted = (current == *table && name == *key) || (current.is_empty() && name == format!("{table}.{key}"));
            if wanted {
                // The value starts after the `=` in the text, and may go on
                // past this line.
                let at = line.len() - line.trim_start().len() + trimmed.len() - value.len();
                let offset = text.len() - rest.len() + at;
                return Some(text[offset..].trim_start());
            }
        }
        rest = next;
    }
    None
}

fn toml_string(text: &str) -> Option<String> {
    if let Some(body) = text.strip_prefix("\"\"\"") {
        let body = body.strip_prefix('\n').unwrap_or(body);
        let end = body.find("\"\"\"")?;
        return unescape(&body[..end]);
    }
    if let Some(body) = text.strip_prefix("'''") {
        let body = body.strip_prefix('\n').unwrap_or(body);
        return Some(body[..body.find("'''")?].to_owned());
    }
    if let Some(body) = text.strip_prefix('"') {
        let mut end = None;
        let mut escaped = false;
        for (i, c) in body.char_indices() {
            match c {
                '\n' => return None,
                '\\' if !escaped => escaped = true,
                '"' if !escaped => {
                    end = Some(i);
                    break;
                }
                _ => escaped = false,
            }
        }
        return unescape(&body[..end?]);
    }
    if let Some(body) = text.strip_prefix('\'') {
        let line = body.split('\n').next()?;
        return Some(line[..line.find('\'')?].to_owned());
    }
    None
}

fn unescape(text: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            '"' => out.push('"'),
            '\\' => out.push('\\'),
            // A line ending after a backslash is dropped with the space
            // that follows, as TOML has it.
            '\n' => {
                let rest: String = chars.collect();
                out.push_str(&unescape(rest.trim_start())?);
                return Some(out);
            }
            _ => return None,
        }
    }
    Some(out)
}

/// The string at `section`'s `key` of a YAML file: a plain or quoted
/// scalar, or a block (`|`, `>`) of the lines under it. Anything else is
/// not read.
pub fn yaml(text: &str, section: &str, key: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.trim_end() == format!("{section}:"))?;
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut at = start + 1;
    let mut child = None;
    while at < lines.len() {
        let line = lines[at];
        if line.trim().is_empty() || line.trim_start().starts_with('#') {
            at += 1;
            continue;
        }
        let i = indent(line);
        if i == 0 {
            return None;
        }
        let level = *child.get_or_insert(i);
        if i == level && let Some(value) = line.trim().strip_prefix(&format!("{key}:")) {
            let value = value.trim();
            if value.starts_with('|') || value.starts_with('>') {
                let folded = value.starts_with('>');
                let body: Vec<&str> = lines[at + 1..].iter().copied().take_while(|l| l.trim().is_empty() || indent(l) > level).collect();
                let inner = body.iter().filter(|l| !l.trim().is_empty()).map(|l| indent(l)).min()?;
                let rows: Vec<&str> = body.iter().map(|l| if l.len() >= inner { &l[inner..] } else { "" }).collect();
                let joined = if folded { rows.join(" ") } else { rows.join("\n") };
                return Some(joined.trim_end().to_owned());
            }
            if let Some(body) = value.strip_prefix('"') {
                let json_text = format!("\"{}", body);
                return json::parse(json_text.split(" #").next()?.trim_end()).and_then(|v| v.as_str().map(str::to_owned));
            }
            if let Some(body) = value.strip_prefix('\'') {
                return Some(body.strip_suffix('\'')?.replace("''", "'"));
            }
            let plain = value.split(" #").next()?.trim();
            return (!plain.is_empty()).then(|| plain.to_owned());
        }
        at += 1;
    }
    None
}

/// The file the saved setups are in, beside the projects' own.
pub(super) const FILE: &str = ".setup";

/// The setups saved on this computer, by the project's root.
pub fn load() -> BTreeMap<String, Saved> {
    decode(&small::load(FILE))
}

fn decode(text: &str) -> BTreeMap<String, Saved> {
    let mut out = BTreeMap::new();
    let Some(value) = json::parse(text) else { return out };
    let Some(Value { kind: Kind::Object(members), .. }) = value.get("projects") else { return out };
    for member in members {
        let saved = &member.value;
        let (Some(command), Some(hash)) = (saved.get("command").and_then(Value::as_str), saved.get("from").and_then(Value::as_str)) else { continue };
        let on = saved.get("on").is_some_and(|v| matches!(v.kind, Kind::Bool) && &text[v.start..v.end] == "true");
        out.insert(member.name.clone(), Saved { command: command.to_owned(), on, hash: hash.to_owned() });
    }
    out
}

fn encode(all: &BTreeMap<String, Saved>) -> String {
    let rows: Vec<String> = all
        .iter()
        .map(|(root, s)| format!(r#"{}:{{"command":{},"on":{},"from":{}}}"#, quoted(root), quoted(&s.command), s.on, quoted(&s.hash)))
        .collect();
    format!("{{\"version\":1,\"projects\":{{{}}}}}\n", rows.join(","))
}

/// The folder of the project at `from` is at `to` now, and so are those in
/// it: what was said there since stays.
pub(super) fn moved(from: &str, to: &str) -> Result<(), String> {
    small::change(FILE, Some((from, to)), decode, encode, |all| {
        let (came, own): (BTreeMap<_, _>, BTreeMap<_, _>) = std::mem::take(all).into_iter().partition(|(root, _)| holds(from, root));
        *all = own;
        for (mut root, saved) in came {
            follow(&mut root, from, to);
            all.entry(root).or_insert(saved);
        }
        Ok(())
    })
}

/// What the line of the project at `root` says: the saved command while
/// what it came from still says so, else what the project proposes,
/// unticked. None where nothing is known.
pub fn state(root: &str, saved: Option<&Saved>) -> Option<State> {
    let proposal = propose(Path::new(root));
    match (saved, proposal) {
        (Some(s), _) if s.hash.is_empty() => Some(State { command: s.command.clone(), on: s.on, from: String::new() }),
        (Some(s), Some(p)) if s.hash == p.hash => Some(State { command: s.command.clone(), on: s.on, from: p.from }),
        // The file says something else now: unticked, the new command.
        (_, Some(p)) => Some(State { command: p.command, on: false, from: p.from }),
        (_, None) => None,
    }
}

/// The command that runs where a workspace of the project at `root` is
/// made: the saved one, ticked, while its source says the same.
pub fn runs(root: &str) -> Option<String> {
    let all = load();
    let state = state(root, all.get(root))?;
    state.on.then_some(state.command)
}

/// What a command is called in a line: its first words, before a flag or
/// what follows them: "pnpm install" of `pnpm install --frozen-lockfile`.
pub fn short(command: &str) -> String {
    let line = command.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
    let mut words = vec![];
    for word in line.split_whitespace() {
        if word.starts_with('-') || matches!(word, "&&" | "||" | ";" | "|" | "&") || words.len() == 4 {
            break;
        }
        words.push(word.trim_end_matches(';'));
        if word.ends_with(';') {
            break;
        }
    }
    let short = words.join(" ");
    if short.is_empty() { line.chars().take(40).collect() } else { short }
}

/// What a POSIX shell runs to be the person's own: as a login, interactive
/// shell it reads every startup file, so that what they put on the PATH
/// (pnpm's, bun's, nvm's, mise's in .zshrc) and their functions (`nvm`)
/// are there, with what the files print put aside: the output waits on
/// input's place, which no shell closes, as bash 3.2 closes all above.
/// Then without job control, so that the setup and all it starts are one
/// group that Control-C or Stop ends, and the shell with them, by 130.
/// The setup in a subshell, so that its `exit` is said by no "logout".
const AS_THEIRS: &str = r#"exec 0>&1 1>/dev/null 2>&1
exec "$0" -l -i -c 'exec 1>&0 2>&0 0</dev/null; set +m; trap "exit 130" INT; (eval "$1")' "$0" "$1""#;

/// How a setup runs, in the Terminal and in a chat alike: with the person's
/// shell, as their own Terminal finds what is typed in it; in the
/// workspace, input nothing, with where it is said in the environment as
/// the other tools say it. fish reads its files itself; a shell whose words
/// Moonship does not know is not asked: `/bin/sh` runs it.
pub fn runner(command: &str, root: &str, path: &str, name: &str) -> std::process::Command {
    use std::process::{Command, Stdio};
    let shell = std::env::var("SHELL").ok().filter(|s| s.starts_with('/'));
    let mut run = match shell {
        Some(shell) if crate::resume::posix(&shell) => {
            let mut run = Command::new("/bin/sh");
            run.args(["-c", AS_THEIRS, &shell, command]);
            run
        }
        Some(shell) if shell.ends_with("/fish") => {
            let mut run = Command::new(shell);
            run.args(["-l", "-i", "-c", command]);
            run
        }
        _ => {
            let mut run = Command::new("/bin/sh");
            run.args(["-c", command]);
            run
        }
    };
    run.stdin(Stdio::null());
    // Control-C and Stop end it, whatever the one that runs it ignores.
    crate::sys::interrupt_in_child(&mut run);
    if !path.is_empty() {
        run.current_dir(path);
    }
    for (key, value) in [
        ("MOONSHIP_PROJECT_ROOT", root),
        ("MOONSHIP_WORKSPACE_PATH", path),
        ("MOONSHIP_WORKSPACE_NAME", name),
        ("CONDUCTOR_ROOT_PATH", root),
        ("CONDUCTOR_WORKSPACE_PATH", path),
        ("CONDUCTOR_WORKSPACE_NAME", name),
        ("ORCA_ROOT_PATH", root),
        ("ORCA_WORKTREE_PATH", path),
        ("ROOT_WORKTREE_PATH", root),
        ("T3CODE_PROJECT_ROOT", root),
        ("T3CODE_WORKTREE_PATH", path),
    ] {
        run.env(key, value);
    }
    run
}

/// Whether a setup that ended so was stopped, by Control-C or Stop, rather
/// than failed: by a signal, or by the shell's 130 after one.
pub fn stopped(status: std::process::ExitStatus) -> bool {
    status.code().is_none_or(|code| code == 130)
}

/// The folder of the project a workspace's folder is of: none for a folder
/// without Git that is no workspace's.
pub fn root_of(folder: &str) -> Option<String> {
    super::repositories::root_of(folder)
}

/// Changes the setup of the project at `root`: `--on`, `--off`, `--set
/// COMMAND` (one's own words, ticked) or `--clear` (back to what the
/// project proposes). What the line says then.
pub fn change(root: &str, args: &[&str]) -> Result<String, String> {
    small::change(FILE, None, decode, encode, |all| changed(all, root, args))
}

fn changed(all: &mut BTreeMap<String, Saved>, root: &str, args: &[&str]) -> Result<String, String> {
    let now = state(root, all.get(root));
    let proposal = || propose(Path::new(root));
    match args {
        // With the command it was shown for, only that one: a file that
        // says something else since leaves it unticked, as it is now.
        ["--on", shown] if now.as_ref().is_some_and(|now| now.command != *shown) => {}
        ["--on"] | ["--on", _] => {
            let Some(now) = now else { return Err("This project proposes no setup. Set one with --set.".into()) };
            let hash = if now.from.is_empty() { String::new() } else { proposal().map(|p| p.hash).unwrap_or_default() };
            all.insert(root.to_owned(), Saved { command: now.command, on: true, hash });
        }
        ["--off"] => {
            if let Some(saved) = all.get_mut(root) {
                saved.on = false;
            }
        }
        ["--set", command] => {
            let text = command.trim();
            if text.is_empty() {
                all.remove(root);
            } else {
                if text.len() > COMMAND_MOST || text.contains('\0') {
                    return Err("Shorten the setup command to 16 KB.".into());
                }
                all.insert(root.to_owned(), Saved { command: text.to_owned(), on: true, hash: String::new() });
            }
        }
        ["--clear"] => {
            all.remove(root);
        }
        _ => return Err("Use --on [COMMAND], --off, --set COMMAND or --clear.".into()),
    }
    Ok(state(root, all.get(root)).map_or_else(|| "{}".to_owned(), |s| s.json()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_tools_files_are_read_for_exactly_their_keys() {
        assert_eq!(toml("[scripts]\nsetup = \"pnpm i && cp .env.example .env\"\n", &["scripts", "setup"]).as_deref(), Some("pnpm i && cp .env.example .env"));
        assert_eq!(toml("scripts.setup = 'bun install'\n", &["scripts", "setup"]).as_deref(), Some("bun install"));
        assert_eq!(toml("[setup]\nscript = \"\"\"\nnpm ci\nnpm run build\n\"\"\"\n", &["setup", "script"]).as_deref(), Some("npm ci\nnpm run build\n"));
        assert_eq!(toml("[other]\nsetup = \"no\"\n", &["scripts", "setup"]), None);
        assert_eq!(toml("[scripts]\nsetup = [1, 2]\n", &["scripts", "setup"]), None);
        assert_eq!(yaml("scripts:\n  setup: pnpm install # deps\n  archive: x\n", "scripts", "setup").as_deref(), Some("pnpm install"));
        assert_eq!(yaml("scripts:\n  setup: |\n    pnpm install\n    pnpm build\nother: 1\n", "scripts", "setup").as_deref(), Some("pnpm install\npnpm build"));
        assert_eq!(yaml("scripts:\n  setup: \"echo \\\"hi\\\"\"\n", "scripts", "setup").as_deref(), Some("echo \"hi\""));
        assert_eq!(yaml("name: x\nsetup: no\n", "scripts", "setup"), None);
        assert_eq!(cursor(r#"{"setup-worktree":["npm ci","cp $ROOT_WORKTREE_PATH/.env .env"]}"#).as_deref(), Some("npm ci && cp $ROOT_WORKTREE_PATH/.env .env"));
        assert_eq!(cursor(r#"{"setup-worktree-unix":"./setup.sh","setup-worktree":["x"]}"#).as_deref(), Some("./setup.sh"));
        assert_eq!(t3(r#"{"scripts":[{"name":"dev","command":"pnpm dev"},{"name":"setup","command":"pnpm i","runOnWorktreeCreate":true}]}"#).as_deref(), Some("pnpm i"));
        assert_eq!(json_str(r#"{"scripts":{"setup":"bun i"}}"#, &["scripts", "setup"]).as_deref(), Some("bun i"));
    }

    #[test]
    fn a_command_is_called_by_its_first_words() {
        assert_eq!(short("pnpm install --frozen-lockfile"), "pnpm install");
        assert_eq!(short("pnpm i && cp .env.example .env"), "pnpm i");
        assert_eq!(short("\n  ./scripts/setup.sh\nmore"), "./scripts/setup.sh");
        assert_eq!(short("uv sync --frozen"), "uv sync");
    }
}
