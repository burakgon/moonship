//! What a computer offers whoever starts work on it: where a project goes and
//! which folders there are, what stands at a folder, by which address a
//! project is the same on another computer, and what stays on this one.
use super::made_up::{claude, claude_conversation, codex_conversation};
use super::*;
use std::fs;
use std::path::Path;

const ONE: &str = "6f1d3c2a-8b4e-4f5a-9c7d-0e1f2a3b4c5d";
const TWO: &str = "7a2e4d3b-9c5f-4a6b-8d8e-1f2a3b4c5d6e";
const THREE: &str = "8b3f5e4c-ad60-4b7c-9e9f-2a3b4c5d6e7f";

/// A repository in a folder of the test's home, with these remotes.
fn repository(host: &Host, at: &str, remotes: &[(&str, &str)]) -> PathBuf {
    let folder = host.0.join(at);
    fs::create_dir_all(&folder).unwrap();
    git(&folder, &["init", "--quiet", "-b", "main"]);
    git(&folder, &["commit", "--quiet", "--allow-empty", "-m", "Initial"]);
    for (name, url) in remotes {
        git(&folder, &["remote", "add", name, url]);
    }
    folder
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

/// The value of `key` in an answer, as it stands there.
fn part<'a>(told: &'a str, key: &str, end: &str) -> &'a str {
    let from = told.split_once(&format!(r#""{key}":"#)).unwrap_or_else(|| panic!("{key}: {told}")).1;
    from.split_once(end).unwrap_or_else(|| panic!("{key}: {told}")).0
}

#[test]
fn a_computer_tells_where_projects_go_and_the_folders_that_are_none_yet_with_those_agents_worked_in_first() {
    let host = Host::new();
    let home = host.0.display().to_string();
    // Before anything is there.
    let bare = host.ok(&["projects", "places"]);
    let place = if cfg!(target_os = "macos") { "Developer" } else { "Projects" };
    fs::create_dir(host.0.join("Projects")).unwrap();
    assert_eq!(part(&host.ok(&["projects", "places"]), "usual", ","), format!(r#""{home}/{place}""#));
    assert!(bare.contains(&format!(r#""home":"{home}","usual":"{home}/Developer","usualThere":false,"last":[],"general":[],"git":true,"gitInstall":""#)) && bare.ends_with(r#""folders":[]}"#) && !bare.contains(r#""github""#), "{bare}");
    fs::remove_dir(host.0.join("Projects")).unwrap();

    claude(&host.0);
    for at in ["Developer/notes", "Developer/.cache", "Developer/shelf/atlas", "Desktop", "Downloads", ".tool/run"] {
        fs::create_dir_all(host.0.join(at)).unwrap();
    }
    let orbit = repository(&host, "Developer/orbit", &[]);
    fs::create_dir(orbit.join("server")).unwrap();
    let gum = repository(&host, "Developer/gum", &[("up", "https://github.com/charm/gum"), ("origin", "git@github.com:ada/gum.git"), ("same", "https://github.com/Ada/gum")]);
    fs::create_dir(gum.join("cmd")).unwrap();
    git(&gum, &["worktree", "add", "--quiet", text(&host.0.join("Developer/gum-fix"))]);
    let api = repository(&host, "Work/api", &[("company", "ssh://git@git.example.com:2222/team/app.git")]);
    host.ok(&["projects", "add", text(&orbit)]);
    host.ok(&["projects", "add", text(&host.0.join("Developer/shelf/atlas"))]);
    // One in a project, one in a folder of a repository, one where all kinds
    // of files are, one of a program's own, and one twice.
    claude_conversation(&host.0, text(&orbit.join("server")), ONE, "Orbit", "Orbit", 1_797_000_500_000);
    claude_conversation(&host.0, text(&gum.join("cmd")), TWO, "Gum", "Gum", 1_797_000_100_000);
    claude_conversation(&host.0, text(&host.0.join("Desktop")), THREE, "Desk", "Desk", 1_797_000_400_000);
    codex_conversation(&host.0, text(&api), "Api", 1_797_000_300_000, 1);
    codex_conversation(&host.0, text(&gum), "Gum again", 1_797_000_050_000, 2);
    codex_conversation(&host.0, text(&host.0.join(".tool/run")), "Tool", 1_797_000_600_000, 3);

    let told = host.ok(&["projects", "places"]);
    assert_eq!(part(&told, "general", "]"), format!(r#"["{home}/Developer","{home}/Downloads","{home}/Desktop""#), "{told}");
    let folders = [
        format!(r#"{{"folder":"{home}/Work/api","origin":"git.example.com/team/app","git":true,"agents":["codex"],"last":1797000300}}"#),
        format!(r#"{{"folder":"{home}/Developer/gum","origin":"github.com/ada/gum","remotes":["github.com/charm/gum"],"git":true,"agents":["claude","codex"],"last":1797000100}}"#),
        format!(r#"{{"folder":"{home}/Developer/notes","git":false}}"#),
    ];
    assert_eq!(told.split_once(r#""folders":"#).unwrap().1, format!("[{}]}}", folders.join(",")), "{told}");

    // Who is signed in to GitHub, as its own program has it written down.
    host.install("bin/gh", "#!/bin/sh\n[ \"$1 $2 $3\" = 'config get user' ] && [ -e \"$HOME/signed\" ] && echo ada && exit\nexit 1\n");
    assert_eq!(part(&host.ok(&["projects", "places"]), "github", ","), r#""""#);
    fs::write(host.0.join("signed"), "").unwrap();
    assert_eq!(part(&host.ok(&["projects", "places"]), "github", ","), r#""ada""#);

    // Without Git, how it comes here.
    let without = host.command(&["projects", "places"]).env("MOONSHIP_TEST_WITHOUT_GIT", "1").output().unwrap();
    let without = String::from_utf8(without.stdout).unwrap();
    assert!(without.contains(r#""git":false,"gitInstall":""#) && !cfg!(target_os = "macos") || without.contains("xcode-select --install"), "{without}");
}

/// A home with its dotfiles in Git is around all of them, and none is that one.
#[test]
fn a_folder_in_a_home_with_git_is_told_as_itself() {
    let host = Host::new();
    let home = host.0.display().to_string();
    claude(&host.0);
    let notes = host.0.join("Work/notes");
    fs::create_dir_all(&notes).unwrap();
    repository(&host, "", &[("origin", "https://github.com/ada/dotfiles")]);
    claude_conversation(&host.0, text(&notes), ONE, "Notes", "Notes", 1_797_000_100_000);
    let told = host.ok(&["projects", "places"]);
    assert!(told.ends_with(&format!(r#""folders":[{{"folder":"{home}/Work/notes","git":false,"agents":["claude"],"last":1797000100}}]}}"#)), "{told}");
}

#[test]
fn a_new_project_goes_beside_most_of_the_others_unless_the_settings_say_a_folder() {
    let host = Host::new();
    let usual = || part(&host.ok(&["projects", "places"]), "usual", ",").trim_matches('"').to_owned();
    for at in ["code/web", "Developer/orbit", "code/mono/one", "code/mono/two", "code/mono/three", "code/mono"] {
        fs::create_dir_all(host.0.join(at)).unwrap();
        host.ok(&["projects", "add", text(&host.0.join(at))]);
    }
    // Those in a project are its parts, and no place for others.
    assert_eq!(usual(), text(&host.0.join("code")));
    host.ok(&["projects", "settings", "all", "projects", "~/elsewhere"]);
    assert_eq!(usual(), text(&host.0.join("elsewhere")));
    assert!(host.ok(&["projects", "places"]).contains(r#""usualThere":false"#));
}

#[test]
fn what_stands_at_a_folder_is_told_before_anything_is_made_there() {
    let host = Host::new();
    let home = host.0.display().to_string();
    let (orbit, id) = host.saved_repo();
    let check = |folder: &str| host.ok(&["projects", "check", folder]);
    let answer = |folder: &str, rest: &str| format!(r#"{{"version":1,"folder":"{home}/{folder}",{rest}}}"#);
    assert_eq!(check("~/Developer/apps/hava-durumu/"), answer("Developer/apps/hava-durumu", &format!(r#""taken":"","makes":["{home}/Developer","{home}/Developer/apps"],"writes":true"#)));
    assert_eq!(check(text(&orbit)), answer("Orbit", &format!(r#""taken":"project","project":"{id}","makes":[],"writes":true,"empty":false"#)));
    // From the folder this is typed in, as every other command takes one.
    assert_eq!(check("Orbit/web"), answer("Orbit/web", &format!(r#""taken":"","makes":[],"writes":true,"inside":{{"root":"{home}/Orbit","name":"Orbit"}}"#)));
    fs::create_dir_all(host.0.join("notes/deep")).unwrap();
    fs::write(host.0.join("file"), "").unwrap();
    assert_eq!(check("~/notes"), answer("notes", r#""taken":"folder","makes":[],"writes":true,"empty":false"#));
    assert_eq!(check("~/notes/deep"), answer("notes/deep", r#""taken":"folder","makes":[],"writes":true,"empty":true"#));
    // A folder of a repository is added as that one.
    fs::create_dir(orbit.join("src")).unwrap();
    let around = format!(r#"{{"root":"{home}/Orbit","name":"Orbit"}}"#);
    assert_eq!(check("~/Orbit/src"), answer("Orbit/src", &format!(r#""taken":"folder","makes":[],"writes":true,"inside":{around},"adds":{around},"empty":true"#)));
    assert_eq!(check("~/file"), answer("file", r#""taken":"file","makes":[],"writes":false"#));
    assert_eq!(check("~/file/in-it"), answer("file/in-it", r#""taken":"","makes":[],"writes":false"#));
    // By its real path, whatever way leads there.
    std::os::unix::fs::symlink(&host.0, host.0.join("way")).unwrap();
    assert_eq!(check("~/way/Orbit"), answer("way/Orbit", &format!(r#""taken":"project","project":"{id}","makes":[],"writes":true,"empty":false"#)));
    use std::os::unix::fs::PermissionsExt;
    let shut = host.0.join("shut");
    fs::create_dir(&shut).unwrap();
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o500)).unwrap();
    assert_eq!(check("~/shut/one"), answer("shut/one", r#""taken":"","makes":[],"writes":false"#));
    // A project whose folder is gone still has the name.
    fs::remove_dir_all(&orbit).unwrap();
    assert_eq!(check("~/Orbit"), answer("Orbit", &format!(r#""taken":"project","project":"{id}","makes":[],"writes":true"#)));
    for odd in ["~/a/../b", "~someone/a"] {
        assert!(host.run(&["projects", "check", odd]).stdout.is_empty(), "{odd}");
    }
}

#[test]
fn a_project_is_known_by_the_address_of_its_origin_also_once_its_folder_is_gone() {
    let host = Host::new();
    let gum = repository(&host, "gum", &[("origin", "https://me:secret@github.com/ada/gum.git"), ("up", "git@github.com:charm/gum.git")]);
    let plain = repository(&host, "plain", &[]);
    for folder in [&gum, &plain] {
        host.ok(&["projects", "add", text(folder)]);
        // As its page is opened: the address is noted.
        host.ok(&["projects", "about", text(folder)]);
    }
    let row = |list: &str, folder: &Path| list.split(r#"{"id":"#).find(|row| row.contains(&format!(r#""folder":"{}""#, folder.display()))).unwrap().to_owned();
    let list = host.ok(&["projects", "list"]);
    assert!(list.contains(r#""begin":1"#) && !list.contains("secret"), "{list}");
    assert!(row(&list, &gum).contains(r#","origin":"github.com/ada/gum","remotes":["github.com/charm/gum"]"#) && !list.contains(r#""gone""#), "{list}");
    assert!(!row(&list, &plain).contains(r#""origin""#), "{list}");
    fs::rename(&gum, host.0.join("elsewhere")).unwrap();
    let list = host.ok(&["projects", "list"]);
    let gone = row(&list, &gum);
    assert!(gone.contains(r#""missing":true"#) && gone.contains(r#","origin":"github.com/ada/gum","gone":true"#), "{list}");
}

#[test]
fn what_another_computer_would_not_get_is_told_and_one_private_file_is_given_to_a_person_alone() {
    let host = Host::new();
    let bare = host.0.join("srv/orbit.git");
    git(&host.0, &["init", "--quiet", "--bare", text(&bare)]);
    let orbit = repository(&host, "orbit", &[("origin", text(&bare))]);
    fs::write(orbit.join(".gitignore"), ".env*\n!.env.example\nnode_modules/\nkept/\n").unwrap();
    fs::write(orbit.join(".env.example"), "KEY=\n").unwrap();
    git(&orbit, &["add", "."]);
    git(&orbit, &["commit", "--quiet", "-m", "Files"]);
    git(&orbit, &["push", "--quiet", "origin", "main"]);
    let left = || host.ok(&["projects", "left", text(&orbit)]);
    assert_eq!(left(), r#"{"version":1,"commits":0,"changed":0,"private":[]}"#);

    for (file, words) in [(".env", "KEY=1\n"), ("web/.env.local", "KEY=22\n"), ("node_modules/x/.env", "no"), ("kept/server.pem", "no"), (".env.sample", "KEY="), ("deploy.key", "key\n"), ("notes.md", "words")] {
        fs::create_dir_all(orbit.join(file).parent().unwrap()).unwrap();
        fs::write(orbit.join(file), words).unwrap();
    }
    fs::write(orbit.join("web/index.html"), "").unwrap();
    git(&orbit, &["add", "web/index.html"]);
    fs::write(orbit.join(".env.large"), vec![b'x'; (512 << 10) + 1]).unwrap();
    std::os::unix::fs::symlink("/etc/hosts", orbit.join(".env.link")).unwrap();
    git(&orbit, &["commit", "--quiet", "--allow-empty", "-m", "One"]);
    git(&orbit, &["branch", "side"]);
    git(&orbit, &["commit", "--quiet", "--allow-empty", "-m", "Two"]);
    // One that Git would take is told by its name, and is not counted again.
    assert_eq!(left(), r#"{"version":1,"commits":2,"changed":1,"private":[{"path":".env","size":6},{"path":"deploy.key","size":4},{"path":"web/.env.local","size":7}]}"#);

    let one = |path: &str| host.run(&["projects", "left-file", text(&orbit), path]);
    assert_eq!(String::from_utf8(one(".env").stdout).unwrap().trim(), r#"{"version":1,"data":"S0VZPTEK"}"#);
    for other in ["notes.md", ".env.large", ".env.link", "../orbit/.env", "/etc/hosts", ".git/config", "node_modules/x/.env"] {
        let told = one(other);
        assert!(told.stdout.is_empty() && String::from_utf8_lossy(&told.stderr).contains("none of those that stay behind"), "{other}");
    }
    // Never to a program in a Terminal.
    let out = host.0.join("asked");
    let line = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' MOONSHIP_SETTINGS='{home}/config/settings' '{bin}' projects left-file '{}' .env > '{}' 2>&1; echo end >> '{}'; exec cat",
        orbit.display(), out.display(), out.display(), home = host.0.display(), bin = env!("CARGO_BIN_EXE_moonship")
    );
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| fs::read_to_string(&out).is_ok_and(|text| text.ends_with("end\n")));
    let said = fs::read_to_string(&out).unwrap();
    assert!(said.contains("nothing there can send files to another computer") && !said.contains("S0VZ"), "{said}");

    // A project without Git is nowhere else.
    let plain = host.0.join("plain");
    fs::create_dir(&plain).unwrap();
    fs::write(plain.join(".env"), "KEY=1\n").unwrap();
    assert_eq!(host.ok(&["projects", "left", text(&plain)]), r#"{"version":1,"commits":0,"changed":0,"private":[]}"#);
}
