//! The pull request that a turn of a chat opened, in a line under it: how it
//! stands, and the one step that is next. What the agent is to do is written
//! into the field and sent by nobody; a merge is asked about in the line and
//! done at the commit that was seen. And the numbers an answer names lead to
//! what they are.
use super::pull_page::{GH, at_github};
use super::*;

const URL: &str = "https://github.com/team/Orbit/pull/128";

/// GitHub's program as in the tests of a pull request's page. It also tells
/// how several stand at once, and a merge changes what it says.
fn gh() -> String {
    let several = "case \"$input\" in\n    *issueOrPullRequest*) echo asked >> \"$HOME/asked\"; cat \"$HOME/issue\" ;;\n    *\"r0: repository\"*) echo look >> \"$HOME/looks\"; sed -e 's/\"repository\":{/\"r0\":{/' -e 's/\"pullRequest\":{/\"p128\":{/' \"$HOME/page\" ;;\n    *mergePullRequest*) printf '%s\\n' \"$input\" >> \"$HOME/writes\"; mv \"$HOME/merged\" \"$HOME/page\"; echo '{\"data\":{}}' ;;";
    GH.replacen("case \"$input\" in", several, 1)
}

/// A conversation in Orbit of `host`, whose one turn opened the pull request.
fn opened(host: &Client) {
    // For the chat, and where the program of another computer looks for it.
    for place in ["gh", ".local/bin/gh"] {
        install_in(host, place, &gh());
    }
    at_github(host);
    let folder = host.0.join("Orbit");
    let script = format!(
        concat!(
            r#"{{"agent":"claude","name":"Claude Code","folder":"{folder}"}}"#,
            "\n",
            r#"{{"after":0,"state":{{"can":["stop","queue","steer"],"form":"chat"}}}}"#,
            "\n",
            r#"{{"after":0,"set":[{{"id":"i1","kind":"user","text":"Open it","mine":true}},{{"id":"t1","kind":"turn","began":-80000,"ms":72000,"end":"done"}},"#,
            r#"{{"id":"s1","kind":"step","turn":"t1","verb":"run","title":"Ran","what":"git push -u origin topic && gh pr create --fill","out":"{url}\n","state":"done","exit":0}},"#,
            r##"{{"id":"n1","kind":"text","turn":"t1","text":"It is open as #128, for #12. `#12` is code."}}]}}"##,
            "\n"
        ),
        folder = folder.display(),
        url = URL
    );
    let path = host.0.join("chat.jsonl");
    std::fs::write(&path, script).unwrap();
    let with = format!("PATH={}:/usr/bin:/bin", host.0.display());
    let begun = host.command(&["open", "--", "/usr/bin/env", &with, env!("CARGO_BIN_EXE_moonship"), "chat", "--play", path.to_str().unwrap()]).current_dir(&folder).env("PATH", format!("{}:/usr/bin:/bin", host.0.display())).output().unwrap();
    assert!(begun.status.success(), "{begun:?}");
}

fn says(host: &Client, from: &str, to: &str) {
    let page = std::fs::read_to_string(host.0.join("page")).unwrap();
    assert!(page.contains(from), "{page}");
    std::fs::write(host.0.join("page"), page.replace(from, to)).unwrap();
}

/// The line of the pull request, once it has `words`.
#[track_caller]
fn line(app: &mut App, words: &str) {
    see(app, &format!("\ntalk-pull {URL} "));
    let mut last = String::new();
    let now = |app: &mut App| app.scene().lines().find_map(|line| Some(line.strip_prefix(&format!("talk-pull {URL} "))?.splitn(5, ' ').nth(4)?.to_owned())).unwrap_or_default();
    assert!(
        comes(|| {
            last = now(app);
            last == words
        }),
        "{last}"
    );
}

/// A press on something of the line, by a hand that has read what stands
/// there: one right after another is the second of a double click.
fn press_on(app: &mut App, what: &str) {
    std::thread::sleep(std::time::Duration::from_millis(400));
    app.click(what);
}

fn steps(there: &Client, mut app: App) {
    app.ask("resize 1280 800");
    app.ask("focus in");
    line(&mut app, "[open] #128 Draw less [failed] 0 of 1 +1 −1 (Fix)");
    let looks = || std::fs::read_to_string(there.0.join("looks")).unwrap_or_default().lines().count();
    assert_eq!(looks(), 1);
    // Its task stands in the field after what was there, and nothing is sent.
    app.click("talk-composer");
    app.ask("paste Be quick.");
    press_on(&mut app, &format!("talk-pull-button {URL}/fix"));
    see(&mut app, "Checks failed on pull request #128");
    let field = |app: &mut App| app.scene().lines().find(|line| line.starts_with("talk-composer ")).unwrap().to_owned();
    assert!(field(&mut app).contains("Be quick.") && field(&mut app).contains("Checks failed on pull request #128"), "{}", field(&mut app));
    line(&mut app, "[open] #128 Draw less [failed] 0 of 1 +1 −1 (Fix)");
    // They passed meanwhile: it says that none failed, and offers the merge.
    says(there, r#""conclusion":"FAILURE""#, r#""conclusion":"SUCCESS""#);
    says(there, r#""state":"FAILURE""#, r#""state":"SUCCESS""#);
    says(there, r#""mergeStateStatus":"UNSTABLE","reviewDecision":"REVIEW_REQUIRED""#, r#""mergeStateStatus":"CLEAN","reviewDecision":null"#);
    press_on(&mut app, &format!("talk-pull-button {URL}/fix"));
    line(&mut app, "[open] #128 Draw less [passed] 1 of 1 +1 −1 (Merge) No check of it failed.");
    // The chat says so too, and which commit that was.
    see(&mut app, " Checks passed on #128 at ");
    let commit = app.scene().lines().find(|line| line.starts_with("talk-link ") && line.contains("/commit/")).map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).unwrap();
    app.click(&commit);
    until(|| app.ask("links").trim() == format!("ok {}", commit.split_once('/').unwrap().1));
    let page = std::fs::read_to_string(there.0.join("page")).unwrap();
    std::fs::write(there.0.join("merged"), page.replace(r#""state":"OPEN""#, r#""state":"MERGED""#)).unwrap();
    press_on(&mut app, &format!("talk-pull-button {URL}/merge"));
    line(&mut app, "[open] Merge #128 into main? (Cancel) (Squash and Merge)");
    press_on(&mut app, &format!("talk-pull-button {URL}/cancel"));
    line(&mut app, "[open] #128 Draw less [passed] 1 of 1 +1 −1 (Merge)");
    let writes = || std::fs::read_to_string(there.0.join("writes")).unwrap_or_default();
    assert_eq!(writes(), "");
    // Another way to do it is in its menu, beside its page and its address.
    let menu = app.menu_of(&format!("talk-pull {URL}"));
    assert_eq!(menu[..3], ["Open Pull Request", "Squash and Merge…", "Merge…"], "{menu:?}");
    assert!(menu.iter().any(|item| item == "Copy Link"), "{menu:?}");
    app.choose("Squash and Merge…");
    press_on(&mut app, &format!("talk-pull-button {URL}/squash-and-merge"));
    line(&mut app, "[merged] #128 Draw less Merged +1 −1");
    assert!(writes().contains(r#""mergeMethod":"SQUASH""#) && writes().contains(r#""expectedHeadOid""#), "{}", writes());
    see(&mut app, " #128 was merged into main.");
    // The rest of the line leads to its page.
    press_on(&mut app, &format!("talk-pull {URL}"));
    see(&mut app, "\npr tab-conversation ");
    assert_eq!(app.ask("links").lines().count(), 1);
}

#[test]
fn the_pull_request_a_turn_opened_stands_under_it_with_the_one_step_that_is_next() {
    let host = Client::new();
    opened(&host);
    let app = App::start(&host, &["app", "--control"]);
    steps(&host, app);
}

#[test]
fn a_pull_request_of_a_chat_on_another_computer_is_read_and_merged_there() {
    let pair = Pair::new();
    opened(&pair.there);
    let app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    steps(&pair.there, app);
}

/// Rests the pointer on the number that leads to `url`, until all is said
/// there that `says` has.
#[track_caller]
fn rest(app: &mut App, url: &str, says: &str) {
    let [x, y, width, height] = rect_of(&app.scene(), &format!("talk-number n1/{url} "));
    app.ask("mouse move 0 2 2");
    app.ask(&format!("mouse move 0 {} {}", x + width / 2, y + height / 2));
    let mut last = String::new();
    assert!(
        comes(|| {
            last = app.ask("tip").trim().to_owned();
            last == format!("ok {says}")
        }),
        "{last}"
    );
}

#[test]
fn a_number_in_an_answer_says_what_it_is_and_leads_there() {
    let host = Client::new();
    opened(&host);
    let issue = r#"{"data":{"viewer":{"login":"alex"},"r0":{"nameWithOwner":"team/Orbit","viewerPermission":"WRITE","of":{"__typename":"Issue","number":12,"title":"Drawing is slow","url":"https://github.com/team/Orbit/issues/12","state":"OPEN","updatedAt":"2026-12-19T10:00:00Z","author":{"login":"sam"},"comments":{"totalCount":2},"labels":{"nodes":[{"name":"bug"}]}}}}}"#;
    std::fs::write(host.0.join("issue"), issue).unwrap();
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    app.ask("focus in");
    line(&mut app, "[open] #128 Draw less [failed] 0 of 1 +1 −1 (Fix)");
    see(&mut app, "\ntalk-number n1/");
    // The code is no link.
    let links: Vec<String> = app.scene().lines().filter_map(|line| line.strip_prefix("talk-number n1/")).map(|line| line.split(' ').step_by(5).collect::<Vec<_>>().join(" ")).collect();
    const ISSUE: &str = "https://github.com/team/Orbit/issues/12";
    assert_eq!(links, [format!("{URL} #128"), format!("{ISSUE} #12")]);
    // The conversation's own is known; the other is asked for once.
    rest(&mut app, URL, "team/Orbit #128 by alex · Open · 0 of 1 checks passed, 1 failed\\nDraw less");
    let asked = || std::fs::read_to_string(host.0.join("asked")).unwrap_or_default().lines().count();
    assert_eq!(asked(), 0);
    for _ in 0..2 {
        rest(&mut app, ISSUE, "team/Orbit #12 by sam · Open · 2 comments · bug\\nDrawing is slow");
    }
    assert_eq!(asked(), 1);
    // The issue is GitHub's to show, the pull request has a page here.
    app.click(&format!("talk-number n1/{ISSUE}"));
    until(|| app.ask("links").trim() == format!("ok {ISSUE}"));
    let menu = app.menu_of(&format!("talk-number n1/{URL}"));
    assert_eq!(menu.first().map(String::as_str), Some("Open Pull Request"), "{menu:?}");
    app.choose("Open Pull Request");
    see(&mut app, "\npr tab-conversation ");
    assert_eq!(app.ask("links").trim(), format!("ok {ISSUE}"));
}
