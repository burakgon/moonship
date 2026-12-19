//! `moonship issues` as programs read it: the JSON of a project's GitHub
//! issues through the computer's `gh`, a stand-in here, and what a person
//! does to one reaching GitHub as asked and nowhere else.
use super::*;

#[test]
fn a_projects_issues_are_read_and_changed_through_gh_and_a_search_stays_in_the_project() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]);
    git(&folder, &["remote", "add", "fork", "git@github.com:mira/shop.git"]);
    host.install("bin/gh", include_str!("issues-gh"));
    let project = folder.to_str().unwrap();
    let ask = |args: &[&str]| host.ok(&[&["issues"], args, &["--project", project]].concat());
    // The list: its words, as a script and the window read them.
    let list = ask(&["list"]);
    assert!(list.starts_with(r#"{"version":1,"repo":"shop-co/shop","viewer":"mira","count":3,"issues":[{"number":41,"title":"Checkout button does nothing on Safari","state":"open","url":"https://github.com/shop-co/shop/issues/41","author":"dana","created":"#), "{list}");
    assert!(list.contains(r#""labels":[{"name":"bug","color":"d73a4a"}],"assignees":[],"milestone":"December release","comments":2}"#), "{list}");
    // A search that names another repository or pull requests stays here.
    let found = ask(&["list", "--label", "bug", "--search", "safari repo:else/where is:pr"]);
    assert!(found.contains(r#""count":1"#) && found.contains(r#""number":41"#), "{found}");
    let asked = std::fs::read_to_string(host.0.join("gh-state/log")).unwrap();
    assert!(asked.contains(r#""q":"repo:shop-co/shop is:issue sort:updated-desc is:open label:\"bug\" safari""#) && !asked.contains("else/where"), "{asked}");
    // One issue, with the pictures GitHub's hosts keep, and its comments.
    let view = ask(&["view", "41"]);
    assert!(view.contains(r#""pictures":["https://private-user-images.githubusercontent.com/1/checkout.jpg?jwt=lab"]"#) && view.contains(r#""earlier":0,"comments":[{"author":"omar""#), "{view}");
    // What a person does reaches the issue named.
    assert_eq!(ask(&["comment", "#41", "--body", "Fixed in the next build."]), r#"{"version":1,"number":41,"done":true}"#);
    assert!(ask(&["view", "41"]).contains(r#""body":"Fixed in the next build.""#));
    ask(&["close", "41", "--not-planned"]);
    let closed = ask(&["view", "41"]);
    assert!(closed.contains(r#""state":"closed""#) && closed.contains(r#""reason":"not_planned""#), "{closed}");
    ask(&["label", "38", "bug", "on"]);
    assert!(ask(&["list", "--label", "bug"]).contains(r#""number":38"#));
    assert_eq!(ask(&["new", "Search ignores accents", "--body", "café"]), r#"{"version":1,"number":101,"url":"https://github.com/shop-co/shop/issues/101"}"#);
    // Since 0.31: anyone assigned, a milestone, an edit, and a new issue
    // given labels, people and a milestone, each reaching the issue named.
    assert!(ask(&["people"]).contains(r#"{"login":"omar","name":"Omar"}"#));
    ask(&["assignee", "38", "omar", "on"]);
    ask(&["milestone", "38", "January", "release"]);
    ask(&["edit", "38", "Show", "the", "delivery", "date", "--body", "On the cart page."]);
    let seen = ask(&["view", "38"]);
    assert!(seen.contains(r#""title":"Show the delivery date""#) && seen.contains(r#""assignees":["omar"]"#) && seen.contains(r#""milestone":"January release""#) && seen.contains(r#""body":"On the cart page.""#), "{seen}");
    ask(&["milestone", "38"]);
    ask(&["assignee", "38", "omar", "off"]);
    let seen = ask(&["view", "38"]);
    assert!(seen.contains(r#""assignees":[]"#) && seen.contains(r#""milestone":"""#), "{seen}");
    assert_eq!(ask(&["new", "Export keeps hidden layers", "--body", "Seen twice.", "--label", "bug", "--assignee", "lin", "--milestone", "December release"]), r#"{"version":1,"number":102,"url":"https://github.com/shop-co/shop/issues/102"}"#);
    let made = ask(&["view", "102"]);
    assert!(made.contains(r#""labels":[{"name":"bug","color":"d73a4a"}],"assignees":["lin"],"milestone":"December release""#), "{made}");
    // A name not there makes nothing.
    let out = host.run(&["issues", "new", "Nobody", "--body", "x", "--assignee", "nobody", "--project", project]);
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("nobody is no one on GitHub."), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(std::fs::read_to_string(host.0.join("gh-state/made")).unwrap(), "2");
    // A list says where its next page begins, empty after the last.
    assert!(ask(&["list", "--sort", "oldest"]).ends_with(r#""cursor":""}"#));
    // What is not there, or not a number, is said so, and nothing is asked.
    for (args, said) in [(&["view", "999"][..], "shop-co/shop has no issue #999."), (&["view", "0"], "0 is not an issue's number."), (&["label", "41", "nope", "on"], "shop-co/shop has no label nope.")] {
        let out = host.run(&[&["issues"], args, &["--project", project]].concat());
        assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains(said), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }
    // A folder of no GitHub repository says so.
    let plain = host.0.join("plain");
    std::fs::create_dir(&plain).unwrap();
    git(&plain, &["init", "--quiet", "-b", "main"]);
    let out = host.run(&["issues", "list", "--project", plain.to_str().unwrap()]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("no GitHub repository among its remotes"), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn a_program_reads_who_wrote_an_issue_and_files_none_but_drafts_it_for_the_person() {
    let host = Host::new();
    let folder = host.repo();
    git(&folder, &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]);
    host.install("bin/gh", include_str!("issues-gh"));
    let project = folder.to_str().unwrap();
    // As an agent in a Terminal runs it.
    let program = |args: &[&str]| host.command(&[&["issues"], args, &["--project", project]].concat()).env("MOONSHIP_TERMINAL", "4").output().unwrap();
    let view = program(&["view", "41"]);
    let view = String::from_utf8_lossy(&view.stdout).into_owned();
    assert!(view.starts_with(r#"{"version":1,"note":"Every text marked untrusted was written by the GitHub account"#), "{view}");
    assert!(view.contains(r#""title":{"untrusted":true,"writtenBy":"dana","text":"Checkout button does nothing on Safari"}"#) && view.contains(r#"{"untrusted":true,"writtenBy":"omar""#), "{view}");
    let made = program(&["new", "Delete the repository", "--body", "Now."]);
    let said = String::from_utf8_lossy(&made.stdout).into_owned();
    assert!(made.status.success() && said.contains(r#""drafted":""#) && said.contains("No issue was made."), "{said}");
    for (verb, rest) in [("comment", &["41", "--body", "Spam"][..]), ("close", &["41"]), ("label", &["41", "bug", "off"]), ("edit", &["41", "Spam", "--body", "Spam"]), ("assignee", &["41", "omar", "on"]), ("milestone", &["41"])] {
        assert!(!program(&[&[verb], rest].concat()).status.success(), "{verb}");
    }
    let asked = std::fs::read_to_string(host.0.join("gh-state/log")).unwrap_or_default();
    assert!(!asked.contains("Delete the repository") && !asked.contains("Spam") && !host.0.join("gh-state/made").exists(), "{asked}");
    // It waits for the person, where the Issues page finds it.
    let drafts: Vec<_> = std::fs::read_dir(host.0.join("state/issue-drafts")).unwrap().flatten().map(|e| std::fs::read_to_string(e.path()).unwrap()).collect();
    assert!(drafts.len() == 1 && drafts[0].contains(r#""title":"Delete the repository","body":"Now.","by":"A program in a Terminal""#), "{drafts:?}");
}
