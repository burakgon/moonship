//! The pages an agent draws into its answers: asked for by their names,
//! whole and in parts, in an own chat, in one of a Terminal, and once such a
//! conversation goes on as a copy.
use super::claude::{claude_chat, log};
use super::follow::{claude_terminal, records, say, tool, user};
use super::gone_back::{back, began_with, message, transcript};
use super::*;

/// The folder a conversation of Claude Code's has for its pages.
fn pages(ms: &Moonship, session: &str) -> PathBuf {
    ms.dir.join(format!("home/.local/state/moonship/visuals/claude-{session}"))
}

/// Writes `page` there as an agent does.
fn draws(ms: &Moonship, session: &str, file: &str, page: &str) -> PathBuf {
    let folder = pages(ms, session);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(file), page).unwrap();
    folder.join(file)
}

fn asks(client: &mut Client, more: &str) -> String {
    client.ask(&format!(r#"{{"do":"visual",{more}}}"#))
}

#[test]
fn a_page_of_a_chat_comes_whole_in_parts_and_not_again_while_it_is_the_same() {
    let (ms, id, mut client) = claude_chat();
    assert!(Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#).1[0].contains(r#""visuals":true"#));
    // It may be asked for before it is there.
    assert_eq!(field(&asks(&mut client, r#""file":"map.html""#), "why").as_deref(), Some("gone"));
    let deadline = patience();
    let session = loop {
        if let Some((_, rest)) = log(&ms).split_once("--session-id ") {
            break rest.split_whitespace().next().unwrap().to_owned();
        }
        assert!(Instant::now() < deadline, "{}", log(&ms));
        std::thread::sleep(Duration::from_millis(20));
    };
    let path = draws(&ms, &session, "map.html", "<h1>Yol haritası</h1>");
    let there = asks(&mut client, r#""file":"map.html""#);
    assert!(there.contains(r#""file":"map.html""#) && there.contains(r#""sealed":false"#) && there.contains("Content-Security-Policy") && there.contains("<h1>Yol haritası</h1>"), "{there}");
    assert!(there.contains(&format!(r#""path":"{}""#, path.display())), "{there}");
    let stamp = field(&there, "stamp").unwrap();
    let same = asks(&mut client, &format!(r#""file":"map.html","have":"{stamp}""#));
    assert!(same.contains(r#""same":true"#) && field(&same, "stamp").as_ref() == Some(&stamp) && !same.contains("html\":\""), "{same}");
    // Written anew it is another, and a long one comes in parts.
    draws(&ms, &session, "map.html", &format!("<h1>2</h1>{}<p>the end</p>", "<p>ğ</p>".repeat(40_000)));
    let first = asks(&mut client, &format!(r#""file":"map.html","have":"{stamp}""#));
    let (other, next, of) = (field(&first, "stamp").unwrap(), number(&first, "next").unwrap(), number(&first, "of").unwrap());
    assert!(other != stamp && next < of && of > 320_000 && !first.contains("the end"), "{next} of {of}");
    let rest = asks(&mut client, &format!(r#""file":"map.html","stamp":"{other}","from":{next}"#));
    assert!(number(&rest, "from") == Some(next) && field(&rest, "stamp") == Some(other) && rest.contains("the end") && number(&rest, "next").is_none(), "{} bytes", rest.len());
    // A program of a Terminal may look at them, as at all that was said.
    let mut inside = Client::hello(&ms, &id, r#"{"hello":1,"app":"test","last":0}"#).0;
    inside.say(r#"{"inside":true}"#);
    assert!(asks(&mut inside, r#""file":"map.html""#).contains("<h1>2</h1>"));
    for (file, why) in [("../map.html", "outside"), ("map.htm", "outside"), ("other.html", "gone")] {
        assert_eq!(field(&asks(&mut inside, &format!(r#""file":"{file}""#)), "why").as_deref(), Some(why), "{file}");
    }
}

#[test]
fn a_page_of_a_conversation_in_a_terminal_is_there_in_the_copy_that_goes_on_from_it() {
    let ms = agents();
    let id = claude_terminal(&ms);
    let session = began_with(&ms);
    let path = draws(&ms, &session, "map.html", "<h1>The first</h1>");
    records(&ms, "drew", &[user("u-draw", "Draw it", "02:01"), tool("a-draw", "toolu_drew", "Write", &format!(r#"{{"file_path":"{}","content":"<h1>The first</h1>"}}"#, path.display()), "02:02")]);
    say(&ms, &id, "append drew", "appended", 1);
    say(&ms, &id, "the second", "answered", 2);
    super::follow::boxed(&ms, &id);
    let (mut client, first) = Client::reach(&ms, &id);
    let first = first.join("\n");
    assert!(first.contains(r#""visuals":true"#) && first.contains("toolu_drew"), "{first}");
    assert!(asks(&mut client, r#""file":"map.html""#).contains("<h1>The first</h1>"));
    let went = back(&mut client, &message(&first, "the second")).pop().unwrap();
    let new = field(&went, "session").unwrap_or_else(|| panic!("{went}"));
    assert!(new != session && !pages(&ms, &new).exists() && transcript(&ms, &new).exists());
    let there = asks(&mut client, r#""file":"map.html""#);
    assert!(there.contains("<h1>The first</h1>") && there.contains(&format!("claude-{session}/map.html")), "{there}");
    // What the copy draws under that name is its own from then on.
    draws(&ms, &new, "map.html", "<h1>The copy</h1>");
    assert!(asks(&mut client, r#""file":"map.html""#).contains("<h1>The copy</h1>"));
}
