//! The HTML pages of a Plugin, and of a project's reports, for Moonship's
//! browser (ADR-0082): served on this computer's loopback, read-only, under
//! a path no other program knows, and only from the folders a finding's
//! `page` may name. A page of this computer goes out from here (ADR-0073).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// The most a served file may be.
const LARGEST: u64 = 16 << 20;

struct Server {
    port: u16,
    token: String,
    /// The folders served, each by its key.
    folders: HashMap<String, PathBuf>,
}

static SERVER: OnceLock<Mutex<Option<Server>>> = OnceLock::new();

/// The address of `path` in `folder`, served from now on.
pub fn address(folder: &Path, path: &str) -> Result<String, String> {
    let folder = folder.canonicalize().map_err(|_| format!("{} is not here.", folder.display()))?;
    let file = within(&folder, path).ok_or_else(|| format!("{path} is not here."))?;
    if !file.extension().is_some_and(|ext| ext == "html") {
        return Err(format!("{path} is no HTML page."));
    }
    let mut server = SERVER.get_or_init(|| Mutex::new(None)).lock().map_err(|_| "The page server stopped.")?;
    if server.is_none() {
        *server = Some(start()?);
    }
    let server = server.as_mut().ok_or("The page server stopped.")?;
    // A key of its own for each folder, which no page of another can guess.
    let key = match server.folders.iter().find(|(_, was)| **was == folder) {
        Some((key, _)) => key.clone(),
        None => {
            let mut seed = [0u8; 8];
            crate::sys::random(&mut seed).map_err(|e| e.to_string())?;
            let key = super::store::hex(&seed);
            server.folders.insert(key.clone(), folder);
            key
        }
    };
    Ok(format!("http://127.0.0.1:{}/{}/{key}/{path}", server.port, server.token))
}

fn start() -> Result<Server, String> {
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let mut seed = [0u8; 16];
    crate::sys::random(&mut seed).map_err(|e| e.to_string())?;
    let token = super::store::hex(&seed);
    std::thread::Builder::new()
        .name("plugin-pages".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = std::thread::Builder::new().name("plugin-page".into()).spawn(move || serve(stream));
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Server { port, token, folders: HashMap::new() })
}

/// The file `path` names in `folder`, where it is one and stays inside it,
/// links followed.
fn within(folder: &Path, path: &str) -> Option<PathBuf> {
    let relative = Path::new(path);
    if path.is_empty() || !relative.components().all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let file = folder.join(relative).canonicalize().ok()?;
    (file.starts_with(folder) && file.is_file()).then_some(file)
}

fn serve(mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
    let mut line = String::new();
    if BufReader::new(std::io::Read::take(&stream, 8192)).read_line(&mut line).is_err() {
        return;
    }
    let mut words = line.split_whitespace();
    let (method, target) = (words.next().unwrap_or_default(), words.next().unwrap_or_default());
    let found = (method == "GET" || method == "HEAD").then(|| found(target)).flatten();
    let _ = match found.and_then(|file| Some((std::fs::read(&file).ok()?, file))) {
        Some((body, file)) => {
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
                kind(&file),
                body.len()
            );
            stream.write_all(head.as_bytes()).and_then(|()| if method == "GET" { stream.write_all(&body) } else { Ok(()) })
        }
        None => stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"),
    };
}

/// The file `target`, as asked, names: under the token, a folder's key and
/// a path in that folder; none where any of it is not so.
fn found(target: &str) -> Option<PathBuf> {
    let target = target.split(['?', '#']).next()?;
    let mut parts = target.strip_prefix('/')?.splitn(3, '/');
    let (token, key, path) = (parts.next()?, parts.next()?, parts.next()?);
    let server = SERVER.get()?.lock().ok()?;
    let server = server.as_ref()?;
    if token != server.token || path.contains('%') {
        return None;
    }
    let file = within(server.folders.get(key)?, path)?;
    std::fs::metadata(&file).ok().filter(|meta| meta.len() <= LARGEST)?;
    Some(file)
}

fn kind(file: &Path) -> &'static str {
    match file.extension().and_then(|ext| ext.to_str()).unwrap_or_default() {
        "html" => "text/html; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugins::store::tests::Lab;
    use std::io::Read;

    fn get(url: &str) -> (u16, Vec<u8>) {
        let rest = url.strip_prefix("http://127.0.0.1:").unwrap();
        let (port, path) = rest.split_once('/').unwrap();
        let mut stream = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        write!(stream, "GET /{path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut answer = Vec::new();
        stream.read_to_end(&mut answer).unwrap();
        let text = String::from_utf8_lossy(&answer);
        let status = text[9..12].parse().unwrap();
        let body = answer[text.find("\r\n\r\n").unwrap() + 4..].to_vec();
        (status, body)
    }

    #[test]
    fn a_page_and_what_it_loads_are_served_from_its_folder_and_nothing_else() {
        let lab = Lab::new("pages");
        lab.write("plugin/explainer/index.html", "<img src=\"icons/a.png\">");
        lab.write("plugin/explainer/icons/a.png", "png");
        lab.write("plugin/script.sh", "echo");
        lab.write("secret.txt", "secret");
        std::os::unix::fs::symlink(lab.at("secret.txt"), lab.at("plugin/explainer/out.html")).unwrap();
        let url = address(&lab.at("plugin"), "explainer/index.html").unwrap();
        assert_eq!(get(&url), (200, b"<img src=\"icons/a.png\">".to_vec()));
        assert_eq!(get(&url.replace("index.html", "icons/a.png")).0, 200);
        let (base, _) = url.rsplit_once("/explainer/").unwrap();
        for wrong in [format!("{base}/../secret.txt"), format!("{base}/explainer/%2e%2e/%2e%2e/secret.txt"), format!("{base}/explainer/out.html"), format!("{base}/nothing.html")] {
            assert_eq!(get(&wrong).0, 404, "{wrong}");
        }
        let (token, key) = (url.split('/').nth(3).unwrap(), url.split('/').nth(4).unwrap());
        assert_eq!(get(&url.replace(key, "0000000000000000")).0, 404);
        assert_eq!(get(&url.replace(token, &"0".repeat(32))).0, 404);
        assert_eq!(address(&lab.at("plugin"), "script.sh").unwrap_err(), "script.sh is no HTML page.");
        assert_eq!(address(&lab.at("plugin"), "../secret.txt").unwrap_err(), "../secret.txt is not here.");
    }
}
