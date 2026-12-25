//! Which web servers of this account run on another computer, asked of its
//! shell alone: whatever Moonship is there, or none that knows how to say it.
//! A phone that reaches that computer through this one lists them by it
//! (`through`), with the same names as those of a computer it reaches itself
//! (`preview`).
use super::preview;
use crate::network::message::Server;
use std::collections::{BTreeMap, HashMap};

/// Prints who listens there: as `ss` tells it, with the program of each
/// process beside, or as `lsof` does where that is not there. No quote like
/// this one: ' is in it, as it stands between two of them.
pub(super) const ASKS: &str = r#"r=$(ss -ltnp 2>/dev/null) && { echo "Listens by ss"; echo "$r"; for p in $(echo "$r" | grep -o "pid=[0-9]*" | cut -d= -f2 | sort -u); do echo "Runs $p $(readlink "/proc/$p/exe" 2>/dev/null)"; done; exit 0; }; for p in /usr/sbin/lsof /usr/bin/lsof /sbin/lsof; do if test -x "$p"; then echo "Listens by lsof"; "$p" -nP -a -u "$(id -u)" -iTCP -sTCP:LISTEN -Fpcnt 2>/dev/null; exit 0; fi; done; exit 1"#;

/// The most that is read of an answer.
pub(super) const MOST: usize = 256 << 10;

/// The servers in an answer, by their ports; none where it is none.
pub(super) fn read(answer: &str) -> Option<Vec<Server>> {
    // An account's shell may greet before it runs anything.
    let (_, listed) = answer.split_once("Listens by ")?;
    let (by, rows) = listed.split_once('\n')?;
    match by.trim() {
        "ss" => Some(by_ss(rows)),
        "lsof" => Some(preview::told(rows.as_bytes()).into_iter().map(|server| Server { port: server.port, runtime: server.runtime, ipv6: server.ipv6 }).collect()),
        _ => None,
    }
}

/// Rows as `LISTEN 0 511 127.0.0.1:5173 0.0.0.0:* users:(("node",pid=7,fd=20))`:
/// of another account's nobody is named, and those are left out.
fn by_ss(rows: &str) -> Vec<Server> {
    let runs: HashMap<&str, &str> = rows.lines().filter_map(|row| row.strip_prefix("Runs ")?.split_once(' ')).collect();
    let mut servers = BTreeMap::new();
    for row in rows.lines() {
        let Some((sockets, users)) = row.split_once("users:((\"") else { continue };
        let words: Vec<&str> = sockets.split_ascii_whitespace().collect();
        let ["LISTEN", _, _, at, ..] = words[..] else { continue };
        let Some((address, port)) = at.rsplit_once(':') else { continue };
        let Some(port) = port.parse::<u16>().ok().filter(|port| *port >= 1024) else { continue };
        // `*` is every address, of both kinds.
        let ipv6 = match address {
            "127.0.0.1" | "0.0.0.0" | "*" | "[::ffff:127.0.0.1]" | "[::ffff:0.0.0.0]" => false,
            "[::1]" | "[::]" => true,
            _ => continue,
        };
        let Some((name, process)) = users.split_once("\",pid=") else { continue };
        // Its own name first: "next-server (v15.1.0)", "gunicorn: master". One
        // that has none, as Node.js calls itself MainThread, by its program.
        let name = name.split([' ', ':']).next().unwrap_or(name);
        let program = || runs.get(process.split(',').next()?)?.rsplit('/').next()?.split(' ').next();
        let Some(runtime) = preview::runtime(name).or_else(|| preview::runtime(program()?)) else { continue };
        if !ipv6 || !servers.contains_key(&port) {
            servers.insert(port, Server { port, runtime, ipv6 });
        }
    }
    servers.into_values().take(128).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(answer: &str) -> Vec<(u16, &'static str, bool)> {
        read(answer).unwrap().into_iter().map(|server| (server.port, server.runtime, server.ipv6)).collect()
    }

    #[test]
    fn servers_are_told_by_the_name_a_person_knows_them_by() {
        let answer = r#"Welcome to studio
Listens by ss
State  Recv-Q Send-Q      Local Address:Port    Peer Address:PortProcess
LISTEN 0      4096        127.0.0.53%lo:53           0.0.0.0:*
LISTEN 0      128               0.0.0.0:22           0.0.0.0:*
LISTEN 0      511             127.0.0.1:5173         0.0.0.0:*    users:(("MainThread",pid=71,fd=23))
LISTEN 0      511                 [::1]:5173            [::]:*    users:(("MainThread",pid=71,fd=24))
LISTEN 0      511                     *:3000               *:*    users:(("next-server (v1",pid=72,fd=19))
LISTEN 0      5                    [::]:8000            [::]:*    users:(("python3.12",pid=73,fd=3))
LISTEN 0      2048            127.0.0.1:8001         0.0.0.0:*    users:(("gunicorn: maste",pid=75,fd=5),("gunicorn: worke",pid=74,fd=5))
LISTEN 0      100    [::ffff:127.0.0.1]:8080               *:*    users:(("java",pid=76,fd=44))
LISTEN 0      128          192.168.1.20:9000         0.0.0.0:*    users:(("node",pid=77,fd=20))
LISTEN 0      128             127.0.0.1:9001         0.0.0.0:*    users:(("sshd",pid=78,fd=9))
LISTEN 0      128             127.0.0.1:80           0.0.0.0:*    users:(("node",pid=79,fd=20))
Runs 71 /home/alex/.nvm/versions/node/v24.1.0/bin/node
Runs 72 /usr/bin/node
Runs 73 /usr/bin/python3.12
Runs 78 
"#;
        assert_eq!(told(answer), [(3000, "Next.js", false), (5173, "Node.js", false), (8000, "Python", true), (8001, "Gunicorn", false), (8080, "Java", false)]);
        assert_eq!(told("Listens by lsof\np71\ncnode\ntIPv4\nn127.0.0.1:5173\np72\ncPython\ntIPv6\nn[::1]:8000\n"), [(5173, "Node.js", false), (8000, "Python", true)]);
        assert_eq!(told("Listens by ss\n"), []);
        // Nothing there that can tell is another thing than no server.
        for none in ["", "Welcome to studio\n", "Listens by "] {
            assert!(read(none).is_none(), "{none:?}");
        }
    }

    /// The shell of the computer the test runs on finds a server that the
    /// test begins, through the quotes it stands between on its way.
    #[test]
    fn the_shell_of_this_computer_says_who_listens() {
        assert!(!ASKS.contains('\''));
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let out = std::process::Command::new("/bin/sh").args(["-c", &format!("exec /bin/sh -c '{ASKS}'")]).output().unwrap();
        let said = String::from_utf8_lossy(&out.stdout).into_owned();
        // A computer that has neither of the two says so.
        if out.status.success() {
            assert!(said.contains(&format!(":{}", server.local_addr().unwrap().port())), "{said}");
            assert!(read(&said).is_some(), "{said}");
        } else {
            assert_eq!(said, "");
        }
    }
}
