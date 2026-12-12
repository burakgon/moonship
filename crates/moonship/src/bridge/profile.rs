//! Profiles are data, never shell commands. Network addresses stay
//! separate from names so two routes can lead to the same machine.
use std::fs;
use std::io::{self, Write};
use std::net::Ipv6Addr;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct Host {
    pub name: String,
    pub address: String,
    pub port: Option<u16>,
    pub key: Option<String>,
    pub binary: Option<String>,
    pub identity: Option<String>,
}

fn valid(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= 253
        && label.as_bytes()[0].is_ascii_alphanumeric()
        && label.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
fn directory() -> Result<PathBuf, String> {
    let settings = crate::settings::path().ok_or("no configuration folder")?;
    Ok(settings.parent().ok_or("no configuration folder")?.join("bridges"))
}
fn path(name: &str) -> Result<PathBuf, String> {
    if !valid(name) || name.len() > 48 || name.eq_ignore_ascii_case("local") {
        return Err("use a bridge name of up to 48 letters, digits, dots, dashes or underscores, starting with a letter or digit".into());
    }
    Ok(directory()?.join(name))
}

impl Host {
    pub fn parse(name: &str, address: &str, options: &[&str]) -> Result<Self, String> {
        path(name)?;
        let (user, host) = address.split_once('@').map_or((None, address), |(u, h)| (Some(u), h));
        if user.is_some_and(|s| !valid(s)) || !(valid(host) || host.parse::<Ipv6Addr>().is_ok()) {
            return Err("expected [user@]SSH-alias, DNS name or IP address. Use --port for the port".into());
        }
        let mut result = Self {
            name: name.into(),
            address: address.into(),
            port: None,
            key: None,
            binary: None,
            identity: None,
        };
        for option in options.chunks(2) {
            match option {
                ["--port", n] if result.port.is_none() => {
                    result.port = Some(
                        n.parse::<u16>()
                            .ok()
                            .filter(|n| *n != 0)
                            .ok_or("port must be 1 to 65535")?,
                    )
                }
                ["--host-key-alias", value] if result.key.is_none() && valid(value) => {
                    result.key = Some((*value).into())
                }
                ["--identity", value]
                    if result.identity.is_none()
                        && value.starts_with('/')
                        && value.len() <= 1024
                        && !value
                            .chars()
                            .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '%' | '$')) =>
                {
                    result.identity = Some((*value).into())
                }
                ["--bin", value]
                    if result.binary.is_none()
                        && value.starts_with('/')
                        && value.len() <= 1024
                        && value
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || b"_./+-".contains(&b)) =>
                {
                    result.binary = Some((*value).into())
                }
                _ => {
                    return Err(format!(
                        "invalid or duplicate option {}. See moonship bridge help",
                        option[0]
                    ));
                }
            }
        }
        Ok(result)
    }
    pub fn route(&self) -> String {
        let mut route = self.address.clone();
        if let Some(port) = self.port {
            route.push_str(&format!(" --port {port}"));
        }
        if let Some(alias) = &self.key {
            route.push_str(&format!(" --host-key-alias {alias}"));
        }
        if let Some(identity) = &self.identity {
            route.push_str(&format!(" --identity {identity}"));
        }
        if let Some(binary) = &self.binary {
            route.push_str(&format!(" --bin {binary}"));
        }
        route
    }
    /// Install a whole profile in one step. Replacing a route leaves
    /// the persisted peer pin in place, even if the new route fails.
    pub fn save(&self, replace: bool) -> Result<(), String> {
        let path = path(&self.name)?;
        let dir = directory()?;
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&dir)
            .map_err(|e| e.to_string())?;
        let temp = dir.join(format!(".new-{}-{}", self.name, std::process::id()));
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)
            .map_err(|e| e.to_string())?;
        let write = || -> io::Result<()> {
            writeln!(&mut &file, "{}", self.route())?;
            file.sync_all()?;
            if replace {
                fs::rename(&temp, &path)
            } else {
                fs::hard_link(&temp, &path)
            }
        };
        let result = write();
        let _ = fs::remove_file(temp);
        result.map_err(|e| {
            if e.kind() == io::ErrorKind::AlreadyExists {
                format!("bridge {} already exists", self.name)
            } else {
                e.to_string()
            }
        })
    }
    pub fn load(name: &str) -> Result<Self, String> {
        let file = path(name)?;
        if !file.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() <= 4096) {
            return Err(format!("missing or invalid bridge {name}"));
        }
        let data = fs::read_to_string(&file).map_err(|e| e.to_string())?;
        let fields: Vec<&str> = data.split_ascii_whitespace().collect();
        let (address, options) = fields.split_first().ok_or("empty bridge profile")?;
        Self::parse(name, address, options)
    }
    pub fn pin(&self) -> Result<PathBuf, String> {
        Ok(directory()?.join(format!(".{}.peer", self.name)))
    }
    pub fn remove(&self) -> Result<(), String> {
        fs::remove_file(path(&self.name)?).map_err(|e| e.to_string())
    }
}

pub fn all() -> Result<Vec<Host>, String> {
    let entries = match fs::read_dir(directory()?) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.to_string()),
    };
    let mut hosts = Vec::new();
    for entry in entries {
        let name = entry.map_err(|e| e.to_string())?.file_name();
        if let Some(name) = name.to_str().filter(|n| valid(n)) {
            hosts.push(Host::load(name)?);
        }
    }
    hosts.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(hosts)
}
