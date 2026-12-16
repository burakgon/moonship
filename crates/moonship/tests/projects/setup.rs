//! A project's setup: proposed from its main checkout, saved by a person,
//! shown in the list, and never changed by a program in a Terminal.
use super::*;
use std::fs;

#[test]
fn a_project_proposes_its_setup_and_only_a_person_saves_it() {
    let host = Host::new();
    let (repo, _id) = host.saved_repo();
    let root = repo.to_str().unwrap();
    let setup = |args: &[&str]| host.ok(&[&["projects", "setup", root][..], args].concat());
    // Nothing known: no line.
    assert_eq!(setup(&[]), "{}");
    assert!(!host.ok(&["projects", "list"]).contains(r#""setup""#));
    // The one lockfile at the root says how it installs.
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\n").unwrap();
    let proposed = r#"{"command":"pnpm install --frozen-lockfile","on":false,"from":"pnpm-lock.yaml"}"#;
    assert_eq!(setup(&[]), proposed);
    assert!(host.ok(&["projects", "list"]).contains(&format!(r#""setup":{proposed}"#)), "{}", host.ok(&["projects", "list"]));
    // Two of different tools: nothing proposed.
    fs::write(repo.join("package-lock.json"), "{}").unwrap();
    assert_eq!(setup(&[]), "{}");
    fs::remove_file(repo.join("package-lock.json")).unwrap();
    // A tick is the yes; a new dependency asks nothing anew.
    assert_eq!(setup(&["--on"]), proposed.replace("false", "true"));
    fs::write(repo.join("pnpm-lock.yaml"), "lockfileVersion: '9.0'\npackages: {}\n").unwrap();
    assert_eq!(setup(&[]), proposed.replace("false", "true"));
    // Another tool's file comes first; what it says is not yet saved.
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"pnpm i && cp \"$CONDUCTOR_ROOT_PATH/.env\" .env"}}"#).unwrap();
    assert_eq!(setup(&[]), r#"{"command":"pnpm i && cp \"$CONDUCTOR_ROOT_PATH/.env\" .env","on":false,"from":"conductor.json"}"#);
    // One's own words are ticked, and no file changes them.
    assert_eq!(setup(&["--set", "make deps"]), r#"{"command":"make deps","on":true,"from":""}"#);
    fs::write(repo.join("conductor.json"), r#"{"scripts":{"setup":"bun i"}}"#).unwrap();
    assert_eq!(setup(&["--off"]), r#"{"command":"make deps","on":false,"from":""}"#);
    // Cleared, it is what the project proposes, unticked.
    assert_eq!(setup(&["--clear"]), r#"{"command":"bun i","on":false,"from":"conductor.json"}"#);
    // A program in a Terminal cannot change it.
    let out = host.0.join("inside");
    let line = format!(
        "HOME='{home}' MOONSHIP_RUNTIME_DIR='{home}/r' MOONSHIP_RESTORE='{home}/state/restore' '{bin}' projects setup '{root}' --on > '{out}' 2>&1; echo \"exit $?\" >> '{out}'",
        home = host.0.display(), bin = env!("CARGO_BIN_EXE_moonship"), out = out.display()
    );
    host.ok(&["open", "--", "/bin/sh", "-c", &line]);
    until(|| fs::read_to_string(&out).is_ok_and(|t| t.contains("exit")));
    let said = fs::read_to_string(&out).unwrap();
    assert!(said.contains("cannot change a project's setup") && !said.contains("exit 0"), "{said}");
    assert_eq!(setup(&[]), r#"{"command":"bun i","on":false,"from":"conductor.json"}"#);
}

#[test]
fn over_a_bridge_the_setup_is_the_other_computers() {
    let (here, there) = (Host::new(), Host::new());
    let (repo, _id) = there.saved_repo();
    fs::write(repo.join("uv.lock"), "version = 1\n").unwrap();
    here.bridge_to(&there);
    let root = repo.to_str().unwrap();
    assert_eq!(here.ok(&["--on", "studio", "projects", "setup", root]), r#"{"command":"uv sync --frozen","on":false,"from":"uv.lock"}"#);
    assert_eq!(here.ok(&["--on", "studio", "projects", "setup", root, "--on"]), r#"{"command":"uv sync --frozen","on":true,"from":"uv.lock"}"#);
    assert_eq!(there.ok(&["projects", "setup", root]), r#"{"command":"uv sync --frozen","on":true,"from":"uv.lock"}"#);
    assert!(here.ok(&["--on", "studio", "projects", "list"]).contains(r#""setup":{"command":"uv sync --frozen","on":true"#));
}
