//! The cookies of Firefox and of browsers made of it, as T3 Code's
//! `FirefoxCookies.ts` reads them: `cookies.sqlite`, values unsealed,
//! cookies of containers and partitions left out.
use super::sqlite::{Database, Value};
use super::{Cookie, Failure, SameSite, snapshot};
use std::path::{Path, PathBuf};

/// The profiles `profiles.ini` names that have a cookie database, or the
/// folders under `Profiles` that have one.
pub fn profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let ini = std::fs::read_to_string(root.join("profiles.ini")).unwrap_or_default();
    let (mut name, mut path, mut relative, mut in_profile) = (None::<String>, None::<String>, true, false);
    let take = |name: &mut Option<String>, path: &mut Option<String>, relative: bool, found: &mut Vec<(String, PathBuf)>| {
        if let Some(folder) = path.take() {
            // A path from a file anyone may write: inside the root where it
            // says it is relative to it.
            let folder = PathBuf::from(folder);
            let safe = !relative || folder.components().all(|part| matches!(part, std::path::Component::Normal(_)));
            let at = if relative { root.join(&folder) } else { folder };
            let file = at.join("cookies.sqlite");
            if safe && file.is_file() && !found.iter().any(|(_, known)| *known == file) {
                let title = name.take().unwrap_or_else(|| at.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
                found.push((title, file));
            }
        }
        *name = None;
    };
    for line in ini.lines().map(str::trim) {
        if line.starts_with('[') {
            take(&mut name, &mut path, relative, &mut found);
            in_profile = line.to_ascii_lowercase().starts_with("[profile");
            relative = true;
            continue;
        }
        if !in_profile {
            continue;
        }
        match line.split_once('=') {
            Some(("Name", value)) => name = Some(value.trim().to_owned()),
            Some(("Path", value)) => path = Some(value.trim().to_owned()),
            Some(("IsRelative", value)) => relative = value.trim() != "0",
            _ => {}
        }
    }
    take(&mut name, &mut path, relative, &mut found);
    if found.is_empty() {
        let folder = if cfg!(target_os = "macos") { root.join("Profiles") } else { root.to_path_buf() };
        let mut names: Vec<String> = std::fs::read_dir(&folder).into_iter().flatten().flatten().filter_map(|entry| entry.file_name().into_string().ok()).collect();
        names.sort();
        for entry in names {
            let file = folder.join(&entry).join("cookies.sqlite");
            if file.is_file() {
                found.push((entry, file));
            }
        }
    }
    found
}

/// Whether Firefox holds the profile of `folder` now: its `lock` link names
/// a process of this computer that is alive.
pub fn running(folder: &Path) -> bool {
    let Ok(target) = std::fs::read_link(folder.join("lock")) else { return false };
    let target = target.to_string_lossy().into_owned();
    let Some((_, pid)) = target.rsplit_once('+') else { return false };
    pid.parse::<i32>().is_ok_and(|pid| pid > 0 && crate::sys::signal_process(pid, 0).is_ok())
}

struct Columns {
    host: usize,
    name: usize,
    value: usize,
    path: usize,
    expiry: usize,
    secure: usize,
    http_only: usize,
    same_site: Option<usize>,
    raw_same_site: Option<usize>,
    origin: Option<usize>,
}

fn open(file: &Path) -> Result<(Database, super::sqlite::Table, Columns), Failure> {
    let (bytes, log) = snapshot(file)?;
    let db = Database::read(bytes, log.as_deref()).map_err(Failure::Unreadable)?;
    let table = db.table("moz_cookies").map_err(Failure::Unreadable)?;
    let need = |name: &str| table.column(name).ok_or_else(|| Failure::Unreadable(format!("its cookies have no {name}")));
    let columns = Columns {
        host: need("host")?,
        name: need("name")?,
        value: need("value")?,
        path: need("path")?,
        expiry: need("expiry")?,
        secure: need("isSecure")?,
        http_only: need("isHttpOnly")?,
        same_site: table.column("sameSite"),
        raw_same_site: table.column("rawSameSite"),
        origin: table.column("originAttributes"),
    };
    Ok((db, table, columns))
}

/// Whether a row is of the person's own jar: not of a container, a private
/// window or a partition.
fn own(row: &[Value], c: &Columns) -> bool {
    c.origin.is_none_or(|at| row[at].text().is_empty())
}

pub fn hosts(file: &Path) -> Result<Vec<String>, Failure> {
    let (db, table, c) = open(file)?;
    let mut hosts = Vec::new();
    db.rows(&table, &mut |row| {
        if own(row, &c) {
            hosts.push(row[c.host].text().to_owned());
        }
    })
    .map_err(Failure::Unreadable)?;
    Ok(hosts)
}

pub fn read(file: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<Vec<Cookie>, Failure> {
    let (db, table, c) = open(file)?;
    // Since schema 16 the expiry is kept in milliseconds.
    let milliseconds = db.user_version >= 16;
    let raw_kept = (10..=14).contains(&db.user_version);
    let mut cookies = Vec::new();
    db.rows(&table, &mut |row| {
        let host = row[c.host].text();
        if !own(row, &c) || !wanted(host) {
            return;
        }
        let expiry = row[c.expiry].int();
        let same_site = match c.same_site.map(|at| &row[at]) {
            None | Some(Value::Null) => SameSite::Unspecified,
            Some(value) => {
                let raw = c.raw_same_site.filter(|_| raw_kept).map(|at| row[at].int());
                // Schemas 10 to 14 wrote Lax where nothing was said.
                if value.int() == 1 && raw == Some(0) { SameSite::Unspecified } else { SameSite::numbered(value.int()) }
            }
        };
        cookies.push(Cookie {
            host: host.to_owned(),
            name: row[c.name].text().to_owned(),
            value: row[c.value].text().to_owned(),
            path: row[c.path].text().to_owned(),
            expires: (expiry > 0).then_some(if milliseconds { expiry / 1000 } else { expiry }),
            secure: row[c.secure].int() != 0,
            http_only: row[c.http_only].int() != 0,
            same_site,
        });
    })
    .map_err(Failure::Unreadable)?;
    Ok(cookies)
}
