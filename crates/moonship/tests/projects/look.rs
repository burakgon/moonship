//! What is told of a repository before it is cloned, and the repositories of
//! whoever is signed in to GitHub. Bare repositories on this disk stand in for
//! the servers, by the settings Git has for that, and small programs for `gh`
//! and `ssh`: nothing here goes to a network but to this computer itself.
use super::*;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;

/// A server's repository `at` below `srv`, with the branches `trunk`, which it
/// begins with, and `fix/login`, and pull request 812.
pub fn served(host: &Host, at: &str) -> PathBuf {
    let work = host.0.join("made").join(at.replace('/', "-"));
    fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "--quiet", "-b", "trunk"]);
    fs::write(work.join("README"), format!("{at}\n")).unwrap();
    git(&work, &["add", "."]);
    git(&work, &["commit", "--quiet", "-m", "Begin"]);
    git(&work, &["branch", "fix/login"]);
    git(&work, &["update-ref", "refs/pull/812/head", "HEAD"]);
    let bare = host.0.join("srv").join(at);
    fs::create_dir_all(bare.parent().unwrap()).unwrap();
    git(&host.0, &["clone", "--quiet", "--mirror", work.to_str().unwrap(), bare.to_str().unwrap()]);
    bare
}

/// Has Git find what is at `address` at `place` instead.
pub fn instead(host: &Host, address: &str, place: &str) {
    let path = host.0.join(".gitconfig");
    let was = fs::read_to_string(&path).unwrap_or_default();
    fs::write(&path, format!("{was}[url \"{place}\"]\n\tinsteadOf = {address}\n")).unwrap();
}

/// A web server of this computer that says `answer` to all that comes, or
/// nothing at all where that is empty: its address.
pub fn web(answer: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}/", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut silent = Vec::new();
        for stream in listener.incoming().flatten() {
            if answer.is_empty() {
                silent.push(stream);
                continue;
            }
            let mut stream = stream;
            let mut asked = [0; 4096];
            let _ = stream.read(&mut asked);
            let _ = stream.write_all(answer.as_bytes());
        }
    });
    at
}

pub const SIGN_IN: &str = "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"git\"\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
const NO_SUCH: &str = "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
/// An `ssh` that no key is known to.
pub const NO_KEY: &str = "#!/bin/sh\necho \"$*\" >> \"$HOME/ssh\"\necho 'git@github.com: Permission denied (publickey).' >&2\nexit 255\n";
/// One that lets in, to what is below `srv`.
pub const LETS_IN: &str = "#!/bin/sh\nfor last; do :; done\ncd \"$HOME/srv\" && exec /bin/sh -c \"$last\"\n";

fn look(host: &Host, args: &[&str]) -> String {
    host.ok(&[&["projects", "look"], args].concat())
}

/// `told` has each of `parts`.
fn says(told: &str, parts: &[&str]) {
    for part in parts {
        assert!(told.contains(part), "{part}: {told}");
    }
}

#[test]
fn a_repository_is_looked_at_before_it_is_cloned_and_its_address_leads_to_a_branch_or_a_pull_request() {
    let host = Host::new();
    let home = host.0.display().to_string();
    served(&host, "charm/gum.git");
    instead(&host, "https://github.com/", &format!("{home}/srv/"));
    host.install("bin/gh", "#!/bin/sh\ncase \"$*\" in\n*repos/charm/gum/pulls/812*) echo '{\"title\":\"Mend the sign-in\",\"branch\":\"fix/login\",\"from\":\"someone/gum\"}';;\n*) exit 1;;\nesac\n");
    let told = look(&host, &["https://github.com/charm/gum"]);
    assert_eq!(told, format!(r#"{{"version":1,"state":"open","origin":"github.com/charm/gum","server":"github.com","owner":"charm","name":"gum","shown":"https://github.com/charm/gum","default":"trunk","signIn":"","folder":"{home}/Developer/gum"}}"#));
    // The branch of a page may have a folder behind it.
    says(&look(&host, &["https://github.com/charm/gum/tree/fix/login/src"]), &[r#""branch":"fix/login""#, r#""default":"trunk""#, r#""state":"open""#]);
    says(&look(&host, &["https://github.com/charm/gum/tree/gone"]), &[r#""state":"open","why":"It has no branch gone.""#]);
    says(&look(&host, &["https://github.com/charm/gum/pull/812/files"]), &[r#""pull":{"number":812,"title":"Mend the sign-in","branch":"fix/login","from":"someone/gum"}"#]);
    let none = look(&host, &["https://github.com/charm/gum/pull/7"]);
    assert!(none.contains("It has no pull request #7") && !none.contains(r#""pull":"#), "{none}");

    // Where another has the name there it goes into a folder of its owner,
    // and one that is the same stays where it is.
    fs::create_dir_all(host.0.join("Developer/gum")).unwrap();
    says(&look(&host, &["charm/gum"]), &[&format!(r#""folder":"{home}/Developer/charm/gum","byOwner":true"#)]);
    says(&look(&host, &["charm/gum", "~/apps"]), &[&format!(r#""folder":"{home}/apps/gum"}}"#)]);
    git(&host.0.join("Developer/gum"), &["init", "--quiet"]);
    git(&host.0.join("Developer/gum"), &["remote", "add", "origin", "git@github.com:Charm/Gum.git"]);
    says(&look(&host, &["charm/gum"]), &[&format!(r#""folder":"{home}/Developer/gum"}}"#)]);

    // Nothing is in it yet.
    git(&host.0, &["init", "--quiet", "--bare", "srv/charm/new.git"]);
    says(&look(&host, &["charm/new"]), &[r#""state":"empty","#]);
    let without = host.command(&["projects", "look", "charm/gum"]).env("MOONSHIP_TEST_WITHOUT_GIT", "1").output().unwrap();
    says(&String::from_utf8(without.stdout).unwrap(), &[r#""state":"nogit","#]);
    assert!(host.fails(&["projects", "look", "hava durumu"]).contains("That is no repository address Git can clone"));
}

#[test]
fn only_a_plain_no_over_both_protocols_is_a_refusal_and_a_silent_server_refused_nothing() {
    let host = Host::new();
    let home = host.0.display().to_string();
    served(&host, "ada/orbit.git");
    host.install("bin/ssh", NO_KEY);
    instead(&host, "https://github.com/", &web(SIGN_IN));
    instead(&host, "https://me:secret@github.com/", &web(SIGN_IN));
    instead(&host, "https://git.example.com/", &web(SIGN_IN));
    instead(&host, "https://none.example.com/", &web(NO_SUCH));
    // The key is asked too, and neither is let in: what helps is said.
    let told = look(&host, &["https://me:secret@github.com/ada/orbit"]);
    assert!(told.contains(r#""state":"refused""#) && !told.contains("secret") && !host.0.join("ssh").exists(), "{told}");
    says(&look(&host, &["https://github.com/ada/orbit"]), &[r#""state":"refused","why":"#, "could not read Username", r#""signIn":"github""#]);
    assert!(fs::read_to_string(host.0.join("ssh")).unwrap().contains("-o BatchMode=yes"));
    says(&look(&host, &["https://git.example.com/ada/orbit"]), &[r#""state":"refused""#, r#""signIn":"""#]);
    says(&look(&host, &["git@git.example.com:ada/orbit.git"]), &[r#""state":"refused""#, r#""signIn":"key""#]);
    says(&look(&host, &["https://none.example.com/ada/orbit"]), &[r#""state":"missing""#, r#""signIn":"""#]);
    // Let in with a key, where the login was asked for.
    host.install("bin/ssh", LETS_IN);
    says(&look(&host, &["https://github.com/ada/orbit"]), &[r#""state":"open""#, r#""default":"trunk""#]);

    // Nobody there, and one that never says a word.
    host.install("bin/ssh", NO_KEY);
    let closed = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    instead(&host, "https://away.example.com/", &format!("http://{closed}/"));
    says(&look(&host, &["https://away.example.com/ada/orbit"]), &[r#""state":"silent","why":"#, r#""signIn":"""#]);
    instead(&host, "https://slow.example.com/", &web(""));
    let slow = host.command(&["projects", "look", "https://slow.example.com/ada/orbit"]).env("MOONSHIP_TEST_SILENCE_MS", "700").output().unwrap();
    says(&String::from_utf8(slow.stdout).unwrap(), &[r#""state":"silent","why":"slow.example.com did not answer.""#, &format!(r#""folder":"{home}/Developer/orbit""#)]);
}

#[test]
fn the_whole_list_of_one_s_repositories_is_kept_a_while_and_github_is_asked_only_where_that_is_said() {
    let host = Host::new();
    assert!(host.fails(&["projects", "repositories", "--all"]).contains("Install GitHub CLI"));
    // 230 of them, in pages of a hundred; every request is written down.
    host.install(
        "bin/gh",
        r#"#!/bin/sh
echo "$*" >> "$HOME/asked"
row() { printf '{"name":"%s","private":%s,"about":"%s","pushed":"2026-12-0%s"}' "$1" "$2" "$3" "$4"; }
page() { i=$1; printf '['; while [ $i -le $2 ]; do [ $i -gt $1 ] && printf ','; row "ada/r$i" true "" 1; i=$((i + 1)); done; echo ']'; }
case "$*" in
  "config get user"*) cat "$HOME/who";;
  *user/repos*"&page=1&"*) page 1 100;;
  *user/repos*"&page=2&"*) page 101 200;;
  *user/repos*"&page=3&"*) page 200 229;;
  *user/repos*) echo '[]';;
  *search/repositories*q=charm%20gum*) echo "[$(row charm/gum false 'Glamorous' 2),$(row other/gum false '' 3)]";;
  *repos/charm/gum*) echo "[$(row charm/gum false 'Glamorous' 2)]";;
  *search/repositories*) echo '[]';;
  *) exit 1;;
esac
"#,
    );
    fs::write(host.0.join("who"), "ada\n").unwrap();
    let asked = || fs::read_to_string(host.0.join("asked")).unwrap().matches("user/repos").count();
    let all = host.ok(&["projects", "repositories", "--all"]);
    assert!(all.starts_with(r#"{"version":1,"login":"ada","repositories":[{"name":"ada/r1","private":true,"about":"","pushed":"2026-12-01"},"#), "{all}");
    // One that came on two pages is there once.
    assert_eq!((all.matches(r#""name""#).count(), all.matches(r#""ada/r200""#).count()), (229, 1));
    let before = asked();
    assert_eq!(host.ok(&["projects", "repositories", "--all"]), all);
    assert_eq!(asked(), before);
    // Another account has others.
    fs::write(host.0.join("who"), "sera\n").unwrap();
    assert!(host.ok(&["projects", "repositories", "--all"]).contains(r#""login":"sera""#) && asked() > before);
    // The newest hundred, as windows and phones of before ask.
    let newest = host.ok(&["projects", "repositories"]);
    assert!(newest.starts_with(r#"{"version":1,"repositories":["#) && newest.matches(r#""name""#).count() == 100, "{newest}");

    let found = host.ok(&["projects", "repositories", "--find", "charm/gum"]);
    assert_eq!(found, r#"{"version":1,"login":"sera","repositories":[{"name":"charm/gum","private":false,"about":"Glamorous","pushed":"2026-12-02"},{"name":"other/gum","private":false,"about":"","pushed":"2026-12-03"}]}"#);
    assert!(host.ok(&["projects", "repositories", "--find", "nothing such"]).ends_with(r#""repositories":[]}"#));
}
