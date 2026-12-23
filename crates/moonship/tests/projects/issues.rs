//! The Issues page left in 0.37, and with it `moonship issues` and what
//! agents could read and draft there. The windows, phones and scripts of
//! before still ask for them, and for the open pull requests of a project by
//! the same word, which are there as they were.
use super::*;

const LEFT: &str = "The Issues page left Moonship in 0.37. A device that still shows it needs an update.";
const COMMAND_LEFT: &str = "moonship issues left Moonship in 0.37. Use gh issue list, gh issue view or gh issue create.";
const DRAFT: &str = "0123456789abcdef0123456789abcdef";

/// GitHub's CLI with one open pull request in shop-co/shop, which keeps
/// what it was asked.
const GH: &str = r#"#!/bin/sh
echo "$*" >> "$HOME/gh-asked"
[ "$1 $2" = "auth status" ] && exit 0
cat >> "$HOME/gh-asked"
echo '{"data":{"viewer":{"login":"mira"},"repository":{"pullRequests":{"totalCount":1,"nodes":[{"number":128,"title":"Draw only the rows","url":"https://github.com/shop-co/shop/pull/128","author":{"login":"dana"}}]}}}}'
"#;

/// What a phone sends over its Bridge.
fn request(args: &[&str]) -> Vec<u8> {
    let mut call = vec![56];
    call.extend((args.len() as u32).to_le_bytes());
    for arg in args {
        call.extend((arg.len() as u32).to_le_bytes());
        call.extend(arg.as_bytes());
    }
    call
}

#[test]
fn a_device_of_before_reads_that_the_issues_page_left_and_github_is_asked_nothing() {
    let (there, here) = (Host::new(), Host::new());
    let repo = there.repo();
    git(&repo, &["remote", "add", "origin", "https://github.com/shop-co/shop.git"]);
    there.install("bin/gh", GH);
    let folder = repo.to_str().unwrap();
    here.bridge_to(&there);
    for args in [
        &["list", folder][..],
        &["list", folder, "--state", "open", "--sort", "updated"],
        &["view", folder, "41"],
        &["comment", folder, "41", "Seen."],
        &["close", folder, "41", "not-planned"],
        &["reopen", folder, "41"],
        &["assign", folder, "41"],
        &["unassign", folder, "41"],
        &["assignee", folder, "41", "omar", "on"],
        &["label", folder, "41", "bug", "on"],
        &["milestone", folder, "41", ""],
        &["edit", folder, "41", "Crash on start", "It falls."],
        &["people", folder, ""],
        &["new", folder, "Crash on start", "It falls."],
        &["drafts"],
        &["drop-draft", DRAFT],
        &[],
    ] {
        for marked in [&[][..], &["--by-program"]] {
            let asked = [&["issues"], args, marked].concat();
            for reason in [there.fails(&[&["projects"], &asked[..]].concat()), here.fails(&[&["--on", "studio", "projects"], &asked[..]].concat())] {
                assert!(reason.contains(LEFT), "{asked:?} {reason}");
            }
            // A phone asks over its Bridge, a window of before its own Core.
            for reply in [here.frame(&request(&asked)).read(), there.core(&asked)] {
                assert!(reply[0] == 4 && &reply[5..] == LEFT.as_bytes(), "{asked:?} {}", String::from_utf8_lossy(&reply));
            }
        }
    }
    assert!(!there.0.join("gh-asked").exists() && !there.0.join("state/issue-drafts").exists());
    // The open pull requests, by the same word: theirs and this window's.
    let phone = String::from_utf8(here.frame(&request(&["issues", "pulls", folder])).read()[5..].to_vec()).unwrap();
    for told in [phone, there.ok(&["projects", "issues", "pulls", folder]), here.ok(&["--on", "studio", "projects", "issues", "pulls", folder, "--state", "merged"])] {
        assert!(told.contains(r#""repo":"shop-co/shop","viewer":"mira","total":1,"pulls":[{"number":128,"title":"Draw only the rows""#), "{told}");
    }
    let asked = std::fs::read_to_string(there.0.join("gh-asked")).unwrap();
    assert!(asked.contains(r#""states":["OPEN"]"#) && asked.contains(r#""states":["MERGED"]"#), "{asked}");
}

#[test]
fn who_types_the_command_reads_what_to_use_in_its_place() {
    let host = Host::new();
    for args in [&["issues"][..], &["issues", "list"], &["issues", "help"], &["issues", "--help"], &["issues", "view", "41"], &["issues", "new", "Crash on start", "--body", "-"], &["--on", "studio", "issues", "list", "--project", "/work/shop"]] {
        assert_eq!(host.fails(args), format!("moonship: {COMMAND_LEFT}\n"), "{args:?}");
    }
    assert!(!host.ok(&["help"]).contains("issue"));
}
