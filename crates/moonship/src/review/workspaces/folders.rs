//! A folder chooser on the computer that owns the terminal. The peer
//! sends visible folder names, one component at a time, under Home or
//! the opening terminal. A new shell requires a separate, pinned choice.
use super::{Issue, Key, Result, id};
use crate::wire::{Reader, Writer};
use std::{fs, os::unix::fs::MetadataExt, path::Path};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Browse {
    pub here: bool,
    pub steps: Vec<String>,
    pub open: Option<Key>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folders {
    pub key: Key,
    pub path: String,
    pub git: bool,
    pub items: Vec<(String, bool)>,
    pub limited: bool,
}

fn visible_component(name: &str) -> bool {
    !name.is_empty() && name.len() <= 255 && !name.starts_with('.') && !name.contains(['/', '\0'])
}
impl Browse {
    fn valid(&self) -> bool {
        self.steps.len() <= 64
            && self.steps.iter().map(|s| s.len() + 1).sum::<usize>() <= 4096
            && self.steps.iter().all(|s| visible_component(s))
    }
    pub(super) fn read(r: &mut Reader) -> Option<Self> {
        let flags = r.u32()?;
        let count = r.u32()?;
        if count > 64 || flags > 3 {
            return None;
        }
        let mut steps = vec![];
        for _ in 0..count {
            steps.push(r.str()?)
        }
        let open = if flags & 2 != 0 {
            Some(r.bytes()?.try_into().ok()?)
        } else {
            None
        };
        let req = Self {
            here: flags & 1 != 0,
            steps,
            open,
        };
        req.valid().then_some(req)
    }
    pub(super) fn write(&self, w: &mut Writer) {
        w.u32((self.here as u32) | ((self.open.is_some() as u32) << 1))
            .strs(&self.steps);
        if let Some(key) = self.open {
            w.bytes(&key);
        }
    }
    pub(super) fn resolve(&self, home: &Path, folder: &str) -> Result<Folders> {
        if !self.valid() {
            return Err(Issue::Missing);
        }
        let root = if self.here { Path::new(folder) } else { home };
        if !root.is_absolute() {
            return Err(Issue::Missing);
        }
        let mut path = root.canonicalize().map_err(|_| Issue::Missing)?;
        for step in &self.steps {
            path.push(step);
            if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
                return Err(Issue::Missing);
            }
        }
        let meta = path.symlink_metadata().map_err(|_| Issue::Missing)?;
        if !meta.is_dir() || path.canonicalize().as_ref().ok() != Some(&path) {
            return Err(Issue::Missing);
        }
        let name = path
            .to_str()
            .filter(|s| s.len() <= 4096)
            .ok_or(Issue::Missing)?;
        let key = id(&[
            "open-folder",
            name,
            &meta.dev().to_string(),
            &meta.ino().to_string(),
        ]);
        if self.open.is_some_and(|other| other != key) {
            return Err(Issue::Changed);
        }
        let mut rows = Folders {
            key,
            path: name.into(),
            git: is_project(&path),
            items: vec![],
            limited: false,
        };
        let files = fs::read_dir(&path).map_err(|_| Issue::Access)?;
        if self.open.is_none() {
            // Directory contents are never copied. Symlinks, packages and
            // hidden metadata are omitted, including the Git database.
            for (i, entry) in files.enumerate() {
                if i >= 32_768 || rows.items.len() >= 2048 {
                    rows.limited = true;
                    break;
                }
                let Some(e) = entry.ok() else { continue };
                let Some(part) = e.file_name().to_str().map(str::to_owned) else {
                    continue;
                };
                if !visible_component(&part) || !e.file_type().is_ok_and(|t| t.is_dir()) {
                    continue;
                }
                if cfg!(target_os = "macos")
                    && [".app", ".photoslibrary", ".framework", ".bundle"]
                        .iter()
                        .any(|suffix| part.ends_with(suffix))
                {
                    continue;
                }
                let project = rows.items.len() < 256 && is_project(&e.path());
                rows.items.push((part, project));
            }
            rows.items
                .sort_by_cached_key(|(name, project)| (!project, name.to_lowercase()));
        }
        Ok(rows)
    }
}
fn is_project(path: &Path) -> bool {
    path.join(".git")
        .symlink_metadata()
        .is_ok_and(|m| m.is_dir() || m.is_file())
}
impl Folders {
    pub(super) fn write(&self, w: &mut Writer) {
        w.bytes(&self.key)
            .str(&self.path)
            .u32((self.git as u32) | ((self.limited as u32) << 1))
            .u32(self.items.len() as u32);
        for (name, project) in &self.items {
            w.str(name).u32(*project as u32);
        }
    }
    pub(super) fn read(r: &mut Reader) -> Option<Self> {
        let key = r.bytes()?.try_into().ok()?;
        let path = r.str()?;
        let flags = r.u32()?;
        let n = r.u32()?;
        if flags > 3
            || !path.starts_with('/')
            || path.contains('\0')
            || path.len() > 4096
            || n > 2048
        {
            return None;
        }
        let mut items = vec![];
        let mut names = std::collections::HashSet::new();
        for _ in 0..n {
            let name = r.str()?;
            if !visible_component(&name) || !names.insert(name.clone()) {
                return None;
            }
            let project = match r.u32()? {
                0 => false,
                1 => true,
                _ => return None,
            };
            items.push((name, project));
        }
        Some(Self {
            key,
            path,
            git: flags & 1 != 0,
            items,
            limited: flags & 2 != 0,
        })
    }
}
