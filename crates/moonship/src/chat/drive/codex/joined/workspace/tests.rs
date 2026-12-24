use super::*;
use crate::chat::drive::watch::Watch;
use crate::chat::several::tests::{place, tell};
use std::time::Instant;

/// A conversation in a Terminal, in `/dev/web` of a project that has these.
fn joined(repositories: &[&str]) -> Joined {
    let (core, _) = std::os::unix::net::UnixStream::pair().unwrap();
    has(repositories);
    Joined::with(Holder::Terminal { watch: Box::new(Watch::stand_in(1, core, Instant::now())), pid: 1 }, "root", "/dev/web")
}

fn has(repositories: &[&str]) {
    tell(&repositories.iter().map(|path| place(path, path.rsplit('/').next().unwrap(), Path::new(path))).collect::<Vec<_>>());
}

/// What Codex tells as a conversation is opened, with these folders of it
/// and what its sandbox has.
fn told(j: &mut Joined, roots: &str, sandbox: &str) {
    let settings = format!(r#"{{"runtimeWorkspaceRoots":{roots},"approvalPolicy":"on-request","approvalsReviewer":"user","sandbox":{sandbox}}}"#);
    j.chosen(&J::parse(&settings).unwrap(), None);
}

/// The folders that go with the next turn, as it is asked.
fn given(j: &Joined) -> String {
    let mut params = J::obj().with("threadId", "root");
    let roots = j.give_roots(&mut params);
    assert_eq!(roots.is_some(), params.get(ROOTS).is_some());
    params.text()
}

const PLAIN: &str = r#"{"type":"workspaceWrite","writableRoots":[],"networkAccess":false,"excludeTmpdirEnvVar":false,"excludeSlashTmp":false}"#;

#[test]
fn in_a_project_with_one_repository_nothing_is_said_of_its_folders() {
    let mut j = joined(&[]);
    for roots in ["[]", r#"["/dev/web"]"#] {
        told(&mut j, roots, PLAIN);
        assert_eq!(j.with_roots(J::obj().with("cwd", "/dev/web")).text(), r#"{"cwd":"/dev/web"}"#);
        assert_eq!(given(&j), r#"{"threadId":"root"}"#);
    }
    // Nor of a project whose others lie below where Codex works.
    has(&["/dev/web", "/dev/web/engine"]);
    assert_eq!((j.with_roots(J::obj()).text().as_str(), given(&j).as_str()), ("{}", r#"{"threadId":"root"}"#));
}

#[test]
fn a_conversation_begins_and_is_copied_with_every_repository_and_a_turn_says_them_where_it_lacks_one() {
    let mut j = joined(&["/dev/web", "/dev/server"]);
    let both = r#""runtimeWorkspaceRoots":["/dev/web","/dev/server"]"#;
    assert_eq!(j.with_roots(J::obj().with("cwd", "/dev/web")).text(), format!(r#"{{"cwd":"/dev/web",{both}}}"#));
    // It has them: as said at its start, or from Codex's record.
    told(&mut j, r#"["/dev/web","/dev/server"]"#, PLAIN);
    assert_eq!(given(&j), r#"{"threadId":"root"}"#);
    // Begun without: the next turn gives them, as often as it takes.
    told(&mut j, r#"["/dev/web"]"#, PLAIN);
    let turn = format!(r#"{{"threadId":"root",{both}}}"#);
    assert_eq!(given(&j), turn);
    j.gave_roots(7, j.roots());
    assert_eq!(given(&j), turn, "nobody knows yet that Codex took them");
    j.answered_roots(6, true);
    j.answered_roots(7, false);
    assert_eq!(given(&j), turn, "it did not");
    j.gave_roots(8, j.roots());
    j.answered_roots(8, true);
    assert_eq!(given(&j), r#"{"threadId":"root"}"#);
    // One that joins the project later, beside a folder of the person's own.
    told(&mut j, r#"["/dev/web","/srv/shared","/dev/server"]"#, PLAIN);
    assert_eq!(given(&j), r#"{"threadId":"root"}"#);
    has(&["/dev/web", "/dev/server", "/dev/docs"]);
    let all = r#""runtimeWorkspaceRoots":["/dev/web","/srv/shared","/dev/server","/dev/docs"]"#;
    assert_eq!(given(&j), format!(r#"{{"threadId":"root",{all}}}"#));
    // A copy has none but what is said, the person's own among them.
    assert_eq!(j.with_roots(J::obj()).text(), format!("{{{all}}}"));
    has(&[]);
    assert_eq!(j.with_roots(J::obj()).text(), r#"{"runtimeWorkspaceRoots":["/dev/web","/srv/shared","/dev/server"]}"#);
}

#[test]
fn a_codex_that_takes_no_folders_is_not_told_them_again_and_the_chat_says_so_once() {
    let mut j = joined(&["/dev/web", "/dev/server"]);
    assert!(!j.refuses_roots("The model is at capacity."));
    let why = "turn/start.runtimeWorkspaceRoots requires experimentalApi capability";
    assert!(j.refuses_roots(why) && !j.refuses_roots(why));
    assert_eq!((j.with_roots(J::obj()).text().as_str(), given(&j).as_str()), ("{}", r#"{"threadId":"root"}"#));
    let said: Vec<String> = std::mem::take(&mut j.events).into_iter().filter_map(|event| if let crate::chat::drive::Event::Set(item) = event { item.str("text").map(str::to_owned) } else { None }).collect();
    assert_eq!(said, ["This Codex works in one folder. It may ask before it changes files in server."]);
}
