//! Read-only project views for local agents and CLI clients. Paths and Git
//! arguments always come from the same host catalog as the desktop app.
use super::*;
use crate::{
    cli,
    consult::ToolClient,
    json::quoted,
    wire::{Reply, Request},
};
use std::fmt::Write as _;
use std::path::PathBuf;

const HELP: &str = "moonship review [changes|revisions|worktrees] [--json]
moonship review changes [--revision KEY] [--json]
moonship review patch CHANGE [--revision KEY] [--json]

Run in the Terminal being reviewed. Start with changes for the working
tree, or pass a revision key from revisions to compare a commit or branch.
Use the change key from that list to read one patch. Pass the same
revision to both commands. Continue a page with --offset N --snapshot KEY.
Output is JSON. Review never stages files, changes branches or fetches.";
const DENIED: &str = "Open a live local Moonship Terminal in the project to review it.";
const MOVED: &str = "The project or review changed. Start again with the first page.";
const BAD_KEY: &str = "Use the complete 64-character lowercase key returned by Moonship.";
const BAD_PAGE: &str = "Use the next offset and snapshot from the preceding page.";
const PAGE: usize = 24 << 10;
const ROWS: usize = 50;
const MAX_OFFSET: usize = super::LIMIT;
#[cfg(test)]
mod tests;

fn folder(client: &ToolClient) -> Result<PathBuf> {
    if crate::bridge::selected().is_some() {
        return Err(DENIED);
    }
    let request = Request::ToolFolder {
        terminal: client.terminal,
        turn: client.turn.clone(),
    };
    match cli::ask_running(&request) {
        Ok(Some(Reply::Text { text })) if Path::new(&text).is_absolute() => Ok(PathBuf::from(text)),
        Ok(Some(Reply::Failed { reason })) if reason == "malformed request" => {
            Err("Update the running Moonship Core to use project review.")
        }
        Ok(Some(Reply::Failed { .. })) => Err(MOVED),
        _ => Err(DENIED),
    }
}

/// Bind a long-lived connection to the Terminal's original directory,
/// worktree and repository, including a linked checkout's private Git dir.
/// A new checkout under the same pathname is a different project.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Project(pub(super) [u8; 32]);

impl Project {
    pub fn open(client: &ToolClient) -> Result<Self> {
        Self::at(&folder(client)?)
    }

    pub(super) fn at(folder: &Path) -> Result<Self> {
        use std::os::unix::fs::MetadataExt;
        let data = git(
            folder,
            &[
                "rev-parse",
                "--show-toplevel",
                "--absolute-git-dir",
                "--path-format=absolute",
                "--git-common-dir",
            ],
            None,
            NOT_REPO,
        )?;
        let rows = std::str::from_utf8(&data)
            .map_err(|_| UNSUPPORTED)?
            .lines()
            .collect::<Vec<_>>();
        let [root, private, common] = rows.as_slice() else {
            return Err(UNSUPPORTED);
        };
        if !folder.starts_with(root) {
            return Err(MOVED);
        }
        let mut bytes = Vec::new();
        for path in [
            folder,
            Path::new(root),
            Path::new(private),
            Path::new(common),
        ] {
            if !path.is_absolute() {
                return Err(UNSUPPORTED);
            }
            let meta = fs::metadata(path).map_err(|_| MOVED)?;
            if !meta.is_dir() {
                return Err(MOVED);
            }
            bytes.extend_from_slice(path.as_os_str().as_encoded_bytes());
            bytes.push(0);
            bytes.extend_from_slice(&meta.dev().to_le_bytes());
            bytes.extend_from_slice(&meta.ino().to_le_bytes());
        }
        Ok(Self(sys::sha256(&bytes)))
    }
}

pub fn caller() -> Result<ToolClient> {
    let turn = std::env::var("MOONSHIP_TURN").unwrap_or_default();
    let snapshot = crate::capabilities::Snapshot::for_tools(&turn);
    let terminal = snapshot
        .context
        .filter(|c| c.active())
        .ok_or(DENIED)?
        .terminal;
    Ok(ToolClient { terminal, turn })
}

#[derive(Debug, Clone, Copy)]
enum View {
    Changes,
    Revisions,
    Worktrees,
    Patch([u8; 32]),
}

#[derive(Debug, Clone, Copy)]
pub struct Query {
    view: View,
    revision: Option<[u8; 32]>,
    offset: usize,
    snapshot: Option<[u8; 32]>,
}

pub fn decode(s: &str) -> Result<[u8; 32]> {
    if s.len() != 64
        || !s
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    {
        return Err(BAD_KEY);
    }
    let mut result = [0; 32];
    for (slot, pair) in result.iter_mut().zip(s.as_bytes().as_chunks::<2>().0) {
        *slot = u8::from_str_radix(std::str::from_utf8(pair).map_err(|_| BAD_KEY)?, 16)
            .map_err(|_| BAD_KEY)?;
    }
    Ok(result)
}

fn hex(key: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in key {
        write!(&mut out, "{b:02x}").unwrap()
    }
    out
}

impl Query {
    pub fn new(
        name: &str,
        change: Option<&str>,
        revision: Option<&str>,
        offset: Option<&str>,
        snapshot: Option<&str>,
    ) -> Result<Self> {
        let view = match (name, change) {
            ("changes", None) => View::Changes,
            ("revisions", None) if revision.is_none() => View::Revisions,
            ("worktrees", None) if revision.is_none() => View::Worktrees,
            ("patch", Some(id)) => View::Patch(decode(id)?),
            _ => return Err(HELP),
        };
        let revision = revision.map(decode).transpose()?;
        let offset = offset
            .unwrap_or("0")
            .parse::<usize>()
            .map_err(|_| BAD_PAGE)?;
        let snapshot = snapshot.map(decode).transpose()?;
        if offset > MAX_OFFSET || (offset != 0 && snapshot.is_none()) {
            return Err(BAD_PAGE);
        }
        Ok(Self {
            view,
            revision,
            offset,
            snapshot,
        })
    }

    pub fn read(&self, client: &ToolClient, project: Project) -> Result<String> {
        let here = folder(client)?;
        if Project::at(&here)? != project {
            return Err(MOVED);
        }
        let data = self.render(&here, project)?;
        // A slow file read can outlive the originating Terminal or a
        // checkout. Never publish into another turn or a new repository.
        if Project::open(client)? != project {
            return Err(MOVED);
        }
        Ok(data)
    }

    fn render(&self, folder: &Path, project: Project) -> Result<String> {
        match self.view {
            View::Revisions => {
                let root = repository(folder)?;
                let menu = history::catalog(&root)?;
                let rows = [("branch", menu.branches), ("commit", menu.commits)]
                    .into_iter()
                    .flat_map(|(kind, entries)| {
                        entries.into_iter().map(move |r| format!(
                        r#"{{"kind":"{kind}","revision":"{}","name":{},"detail":{},"short":{}}}"#,
                        hex(&r.key),quoted(&r.name),quoted(&r.detail),quoted(&r.short)
                    ))
                    });
                self.page(&root, "revisions", "", rows)
            }
            View::Worktrees => {
                let root = repository(folder)?;
                let (_, entries) =
                    workspaces::checkouts(&root).map_err(workspaces::Issue::message)?;
                let rows = entries.into_iter().map(|c| {
                    let name = Path::new(&c.path).file_name().and_then(|s| s.to_str()).unwrap_or("");
                    format!(r#"{{"worktree":"{}","name":{},"branch":{},"head":{},"current":{},"main":{},"locked":{},"missing":{}}}"#,
                        hex(&c.key),quoted(name),quoted(&c.branch),quoted(&c.head),c.current,c.main,c.locked,c.missing)
                });
                self.page(&root, "worktrees", "", rows)
            }
            View::Changes | View::Patch(_) => {
                let (working, historical);
                let (list, comparison) = match self.revision {
                    None => {
                        working = list(folder)?;
                        (&working, None)
                    }
                    Some(key) => {
                        historical = history::Comparison::resolve(&repository(folder)?, key)?;
                        (&historical.list, Some(&historical))
                    }
                };
                let id = |file: &File| {
                    let mut bytes = Vec::with_capacity(96);
                    bytes.extend_from_slice(&project.0);
                    if let Some(revision) = self.revision {
                        bytes.extend_from_slice(&revision)
                    }
                    bytes.extend_from_slice(&transport::key(list, file));
                    sys::sha256(&bytes)
                };
                let source = self
                    .revision
                    .as_ref()
                    .map_or("null".into(), |key| quoted(&hex(key)));
                let about = format!(
                    r#""comparison":{},"revision":{source},"#,
                    quoted(&list.branch)
                );
                if let View::Patch(key) = self.view {
                    let file = list.files.iter().find(|f| id(f) == key).ok_or(STALE)?;
                    let patch = if let Some(c) = comparison {
                        c.preview(file, 0)?
                    } else {
                        patch(Path::new(&list.root), file)?
                    };
                    let digest = sys::sha256(&[key, patch.digest].concat());
                    let text = &patch.text;
                    self.check(&digest, text.len())?;
                    if !text.is_char_boundary(self.offset) {
                        return Err(BAD_PAGE);
                    }
                    let mut end = (self.offset + PAGE).min(text.len());
                    while !text.is_char_boundary(end) {
                        end -= 1;
                    }
                    if end < text.len()
                        && let Some(at) = text[self.offset..end].rfind('\n')
                        && at > PAGE / 2
                    {
                        end = self.offset + at + 1;
                    }
                    return Ok(format!(
                        r#"{{{about}"change":"{}","path":{},"patch":{},{} }}"#,
                        hex(&key),
                        quoted(&file.path),
                        quoted(&text[self.offset..end]),
                        self.cursor(&digest, end, text.len())
                    ));
                }
                let rows = list.files.iter().map(|f| {
                    let part = if comparison.is_some() {
                        "revision"
                    } else if f.staged {
                        "index"
                    } else {
                        "worktree"
                    };
                    format!(
                        r#"{{"change":"{}","path":{},"from":{},"part":"{part}","status":{}}}"#,
                        hex(&id(f)),
                        quoted(&f.path),
                        f.from.as_deref().map_or("null".into(), quoted),
                        quoted(&f.status.to_string())
                    )
                });
                self.page(&list.root, "changes", &about, rows)
            }
        }
    }

    fn check(&self, digest: &[u8; 32], total: usize) -> Result<()> {
        if self.snapshot.as_ref().is_some_and(|prev| prev != digest) {
            return Err(MOVED);
        }
        if self.offset > 0 && self.offset >= total {
            return Err(BAD_PAGE);
        }
        Ok(())
    }

    fn cursor(&self, digest: &[u8; 32], end: usize, total: usize) -> String {
        let next = if end < total {
            end.to_string()
        } else {
            "null".into()
        };
        format!(
            r#""offset":{},"total":{total},"next":{next},"snapshot":"{}""#,
            self.offset,
            hex(digest)
        )
    }

    fn page(
        &self,
        root: &str,
        kind: &str,
        prefix: &str,
        rows: impl Iterator<Item = String>,
    ) -> Result<String> {
        let mut listing = root.as_bytes().to_vec();
        listing.push(0);
        listing.extend_from_slice(kind.as_bytes());
        listing.extend_from_slice(prefix.as_bytes());
        let mut page = String::new();
        let (mut total, mut end) = (0, self.offset);
        for row in rows {
            listing.push(0);
            listing.extend_from_slice(row.as_bytes());
            if total == end
                && end - self.offset < ROWS
                && (page.is_empty() || page.len() + row.len() < PAGE)
            {
                if !page.is_empty() {
                    page.push(',')
                }
                page.push_str(&row);
                end += 1;
            }
            total += 1;
        }
        let digest = sys::sha256(&listing);
        self.check(&digest, total)?;
        Ok(format!(
            r#"{{{prefix}"{kind}":[{page}],{}}}"#,
            self.cursor(&digest, end, total)
        ))
    }
}

fn parse(args: &[&str]) -> Result<Query> {
    let (name, rest) = match args {
        [] => ("changes", &[][..]),
        [s, ..] if s.starts_with('-') => ("changes", args),
        [s, rest @ ..] => (*s, rest),
    };
    let (change, mut args) = match (name, rest) {
        ("patch", [s, tail @ ..]) => (Some(*s), tail),
        _ => (None, rest),
    };
    let (mut revision, mut offset, mut snapshot, mut json) = (None, None, None, false);
    while !args.is_empty() {
        args = match args {
            ["--json", tail @ ..] if !json => {
                json = true;
                tail
            }
            ["--revision", id, tail @ ..] if revision.is_none() => {
                revision = Some(*id);
                tail
            }
            ["--offset", n, tail @ ..] if offset.is_none() => {
                offset = Some(*n);
                tail
            }
            ["--snapshot", key, tail @ ..] if snapshot.is_none() => {
                snapshot = Some(*key);
                tail
            }
            _ => return Err(HELP),
        };
    }
    Query::new(name, change, revision, offset, snapshot)
}

pub fn run(args: &[&str]) -> std::result::Result<(), String> {
    if matches!(args, ["--help"] | ["-h"]) {
        println!("{HELP}");
        return Ok(());
    }
    let query = parse(args)?;
    let client = caller()?;
    println!("{}", query.read(&client, Project::open(&client)?)?);
    Ok(())
}
