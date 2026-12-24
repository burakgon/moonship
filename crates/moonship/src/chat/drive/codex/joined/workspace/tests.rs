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
        assert_eq!(j.sandbox("workspaceWrite").text(), r#"{"type":"workspaceWrite"}"#);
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

/// What the chat says above a message that begins a turn, and how often Codex
/// is told our words for it.
fn said_above(j: &mut Joined) -> (Vec<String>, usize) {
    j.out.went("u-1".to_owned(), J::obj().with("id", "m-1"), false, None);
    j.pending.clear();
    j.of_repositories("u-1");
    let above = |event| match event {
        crate::chat::drive::Event::Above(note, message) if message == "m-1" => note.str("text").map(str::to_owned),
        _ => None,
    };
    (std::mem::take(&mut j.events).into_iter().filter_map(above).collect(), j.pending.len())
}

#[test]
fn a_repository_that_joined_is_said_above_the_message_that_gives_it_and_codex_hears_what_it_is() {
    let mut j = joined(&["/dev/web"]);
    j.knows(&J::Null);
    assert_eq!(said_above(&mut j), (vec![], 0));
    has(&["/dev/web", "/dev/server"]);
    let server = (vec!["server was added. Codex has it from the next message on.".to_owned()], 1);
    assert_eq!(said_above(&mut j), server);
    assert_eq!(said_above(&mut j), (vec![], 0));
    // As the conversation tells, it lacks one that was there when its chat
    // was opened: so it is with the message, until Codex took that.
    told(&mut j, r#"["/dev/web"]"#, PLAIN);
    assert_eq!(said_above(&mut j), server);
    j.gave_roots(7, j.roots());
    assert_eq!(said_above(&mut j), (vec![], 0), "it is on its way");
    j.answered_roots(7, false);
    assert_eq!(said_above(&mut j), server, "it did not take it");
    told(&mut j, r#"["/dev/web","/dev/server"]"#, PLAIN);
    assert_eq!(said_above(&mut j), (vec![], 0));
    // One below its own folder needs no word to its server, but to it.
    has(&["/dev/web", "/dev/server", "/dev/web/engine"]);
    assert_eq!(said_above(&mut j), (vec!["engine was added. Codex has it from the next message on.".to_owned()], 1));
    // The next program of the chat's goes on from what the head has.
    j.knows(&J::parse(r#"{"repositories":["/dev/web","/dev/server"]}"#).unwrap());
    assert_eq!(said_above(&mut j).0, ["engine was added. Codex has it from the next message on."]);
    // A Codex that takes no folders hears where it is.
    has(&["/dev/web", "/dev/server", "/dev/web/engine", "/dev/docs"]);
    j.refuses_roots("turn/start.runtimeWorkspaceRoots requires experimentalApi capability");
    j.events.clear();
    assert_eq!(said_above(&mut j), (vec!["Codex was told where docs is. It may ask before it changes files there.".to_owned()], 1));
}

/// What a person's own settings add to the sandbox goes along with the
/// access they choose, and the other repositories do not: Codex has those by
/// themselves.
#[test]
fn what_the_persons_settings_add_to_codexs_sandbox_stays_when_they_choose_an_access() {
    let mut j = joined(&["/dev/web", "/dev/server"]);
    let asked = |j: &mut Joined, access: &str| {
        j.access_next = Some(access.to_owned());
        let mut params = J::obj();
        j.chosen_again(&mut params);
        params.get("sandboxPolicy").unwrap().text()
    };
    told(&mut j, r#"["/dev/web","/dev/server"]"#, r#"{"type":"workspaceWrite","writableRoots":["/dev/server","/srv/shared"],"networkAccess":true,"excludeTmpdirEnvVar":false,"excludeSlashTmp":true}"#);
    let own = r#"{"type":"workspaceWrite","writableRoots":["/srv/shared"],"networkAccess":true,"excludeSlashTmp":true}"#;
    assert_eq!((asked(&mut j, "edits"), asked(&mut j, "auto")), (own.to_owned(), own.to_owned()));
    // Another access has none of it, and it is there again after.
    assert_eq!((asked(&mut j, "ask").as_str(), asked(&mut j, "full").as_str()), (r#"{"type":"readOnly"}"#, r#"{"type":"dangerFullAccess"}"#));
    told(&mut j, r#"["/dev/web","/dev/server"]"#, r#"{"type":"readOnly"}"#);
    assert_eq!(asked(&mut j, "edits"), own);
    // Told of none in which it writes, the settings say it.
    let mut j = joined(&[]);
    told(&mut j, r#"["/dev/web"]"#, r#"{"type":"readOnly"}"#);
    assert_eq!(asked(&mut j, "edits"), r#"{"type":"workspaceWrite"}"#);
    j.workspace_set(&J::parse(r#"{"sandbox_mode":"read-only","sandbox_workspace_write":{"writable_roots":["/srv/shared","beside"],"network_access":true,"exclude_tmpdir_env_var":false,"exclude_slash_tmp":false}}"#).unwrap());
    assert_eq!(asked(&mut j, "edits"), r#"{"type":"workspaceWrite","writableRoots":["/srv/shared"],"networkAccess":true}"#);
    // What Codex tells of the conversation itself goes before them.
    told(&mut j, r#"["/dev/web"]"#, PLAIN);
    j.workspace_set(&J::parse(r#"{"sandbox_workspace_write":{"network_access":true}}"#).unwrap());
    assert_eq!(asked(&mut j, "edits"), r#"{"type":"workspaceWrite"}"#);
}
