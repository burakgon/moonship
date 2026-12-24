//! The try of a server as `moonship mcp try` asks for it: begun by what an
//! agent has of it in its settings, with a login shell's variables.
use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener};

const SERVER: &str = include_str!("../../src/mcp_list/client/server.pl");

/// A login shell that has a key, and a folder of programs, that nothing else
/// here knows of.
fn shell(ms: &Moonship, key: &str) {
    let script = format!("#!/bin/sh\nexport KEY_OF_THE_SHELL='{key}' PATH=\"$HOME/tools:$PATH\"\nBASH_SILENCE_DEPRECATION_WARNING=1 exec /bin/bash --noprofile --norc \"$@\"\n");
    write_program(&ms.dir.join("shell/sh"), script.as_bytes());
}

fn tried(ms: &Moonship, name: &str) -> String {
    let out = ms.command(&["mcp", "try", name]).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn a_try_begins_a_server_as_an_agent_does() {
    let ms = lab();
    shell(&ms, "shell-key-one");
    let (home, log) = (ms.dir.join("home"), ms.dir.join("log"));
    std::fs::create_dir_all(home.join("tools")).unwrap();
    std::fs::write(ms.dir.join("server.pl"), SERVER).unwrap();
    write_program(&home.join("tools/serve"), format!("#!/bin/sh\nexec perl '{}' \"$@\" '{}'\n", ms.dir.join("server.pl").display(), log.display()).as_bytes());
    let server = |name: &str, how: &str| format!(r#"{{"name":"{name}","command":["serve","{how}"],"variables":{{"THE_KEY":"${{KEY_OF_THE_SHELL}}","FOLDER":"~/notes"}},"revision":4}}"#);
    list(&ms, &[&server("new", "new"), &server("dies", "dies"), r#"{"name":"nobody","command":["serve"],"variables":{"KEY":"$NOBODY"}}"#, r#"{"name":"away","command":["no-such-program","word-one"]}"#]);
    assert_eq!(tried(&ms, "new"), "Works · 3 tools\n  search\tFinds things.\n  write\tWrites one\n  count\t\n");
    // It ended as the try did.
    let pid = std::fs::read_to_string(&log).unwrap().lines().find_map(|line| Some(line.strip_prefix("pid ")?.to_owned())).unwrap();
    assert!(!Command::new("kill").args(["-0", &pid]).stderr(Stdio::null()).status().unwrap().success());
    // The variable of the login shell was filled in, and is not told.
    assert_eq!(tried(&ms, "dies"), format!("Failed\nIt ended at once.\nError: no key like •••••••• in {}/notes\n", home.display()));
    assert_eq!(tried(&ms, "nobody"), "Failed\nThe variable NOBODY is not set.\n");
    assert_eq!(tried(&ms, "away"), format!("Failed\nno-such-program is not on this {}.\n", if cfg!(target_os = "macos") { "Mac" } else { "computer" }));
    // What a try found stands in the list, and no value beside it.
    let told = ms.ok(&["mcp", "list", "--json"]);
    assert!(told.contains("The variable NOBODY is not set.") && !told.contains("shell-key-one"), "{told}");
}

/// An address is asked with the headers an agent is told, as a shell opened
/// now has them.
#[test]
fn an_address_is_tried_with_the_headers_an_agent_is_told() {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let mut stream = BufReader::new(stream);
            let (mut head, mut line) = (String::new(), String::new());
            while stream.read_line(&mut line).is_ok_and(|read| read > 2) {
                head.push_str(&std::mem::take(&mut line));
            }
            let length = head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse().ok()).unwrap_or(0);
            let mut body = vec![0; length];
            stream.read_exact(&mut body).unwrap();
            let id = String::from_utf8(body).unwrap().split_once("\"id\":").map(|(_, rest)| rest.split([',', '}']).next().unwrap().to_owned()).unwrap_or_default();
            let (status, reply) = if !head.contains("Authorization: Bearer shell-key-two\r\n") {
                ("401 No", r#"{"error_description":"Not shell-key-one"}"#.to_owned())
            } else if head.contains("tools/list") {
                ("200 OK", format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{{"tools":[{{"name":"look","description":"Looks."}}]}}}}"#))
            } else {
                ("200 OK", format!(r#"{{"jsonrpc":"2.0","id":{id},"result":{{"supportedVersions":["2026-07-28"],"capabilities":{{"tools":{{}}}}}}}}"#))
            };
            let _ = write!(stream.get_mut(), "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len());
        }
    });
    let ms = lab();
    list(&ms, &[&format!(r#"{{"name":"there","url":"http://127.0.0.1:{port}/mcp","headers":{{"Authorization":"Bearer ${{KEY_OF_THE_SHELL}}"}},"revision":2}}"#)]);
    shell(&ms, "shell-key-one");
    assert_eq!(tried(&ms, "there"), "Failed\nThe server refused the token.\nNot ••••••••\n");
    shell(&ms, "shell-key-two");
    assert_eq!(tried(&ms, "there"), "Works · 1 tool\n  look\tLooks.\n");
}
