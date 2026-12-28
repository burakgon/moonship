use super::*;
use crate::chat::pictures::Shelf;

const HEAD: &str = r#"{"chat":"0000000000000000000000000000000a","agent":"claude","name":"Claude Code","folder":"/dev/orbit","session":"s1","title":"Mend the parser"}"#;

/// A turn with something of each kind, and a message that waits.
const TURN: [&str; 10] = [
    r#"{"id":"i1","kind":"user","at":1,"text":"The parser drops the last line.","files":[{"name":"shot.png","path":"/up/1/shot.png"}],"state":"sent"}"#,
    r#"{"id":"t1","kind":"turn","at":2,"end":"done","ms":723000,"keeps":["i9"],"files":1,"add":3,"del":1,"named":[{"path":"src/parse.rs"}],"ran":{"line":"passed","about":"tests","n":14}}"#,
    r#"{"id":"i3","kind":"thought","at":3,"turn":"t1","text":"Where is it read?"}"#,
    r#"{"id":"i4","kind":"text","at":4,"turn":"t1","text":"I look at the parser first."}"#,
    r#"{"id":"i5","kind":"step","at":5,"turn":"t1","verb":"run","title":"Ran","what":"cargo test","state":"done","out":"14 passed\n","exit":0}"#,
    r#"{"id":"i6","kind":"step","at":6,"turn":"t1","verb":"edit","title":"Edited","what":"src/parse.rs","state":"done","add":1,"del":1,"diff":"@@ -1,2 +1,2 @@\n-let a = 1;\n+let a = 2;\n b\n"}"#,
    r#"{"id":"i7","kind":"step","at":7,"turn":"t1","verb":"agent","title":"Sub-agent","what":"Look at the lexer","state":"done","out":"It is fine."}"#,
    r#"{"id":"i8","kind":"step","at":8,"in":"i7","verb":"read","title":"Read","what":"src/lex.rs","state":"done"}"#,
    r#"{"id":"i9","kind":"text","at":9,"turn":"t1","text":"It **keeps** it now."}"#,
    r#"{"id":"i10","kind":"user","at":10,"text":"And then?","state":"waiting"}"#,
];

fn of(head: &str, lines: &[&str]) -> Whole {
    let text: String = std::iter::once(&head).chain(lines).map(|line| format!("{line}\n")).collect();
    Whole::of(text.as_bytes(), Shelf::default()).unwrap()
}

fn whole(lines: &[&str]) -> Whole {
    of(HEAD, lines)
}

/// What is in sight by its name, what is folded in brackets, and where a turn
/// ends.
fn shape(items: &[J], thoughts: bool) -> String {
    let name = |item: &J| item.str("id").unwrap_or("-").to_owned();
    let part = |part: &Part| match part {
        Part::Said(item) => name(item),
        Part::Done(items, turn) => format!("({}{})", items.iter().map(|item| name(item)).collect::<Vec<_>>().join(" "), turn.map(|turn| format!(" of {}", name(turn))).unwrap_or_default()),
        Part::Ended(turn) => format!("/{}", name(turn)),
    };
    parts(items, thoughts).iter().map(part).collect::<Vec<_>>().join(" ")
}

#[test]
fn what_was_done_is_folded_between_what_was_said() {
    assert_eq!(shape(&whole(&TURN).items, false), "i1 (i4 i5 i6 i7 of t1) i9 /t1");
    assert_eq!(shape(&whole(&TURN).items, true), "i1 (i3 i4 i5 i6 i7 of t1) i9 /t1");
    // A turn of before, which does not say what stays in sight, has all that
    // was said in it there.
    let before = TURN.map(|line| line.replace(r#""keeps":["i9"],"#, ""));
    let before: Vec<&str> = before.iter().map(String::as_str).collect();
    assert_eq!(shape(&whole(&before).items, false), "i1 i4 (i5 i6 i7 of t1) i9 /t1");
    // A message written into it, a question that was answered and what went
    // wrong are in sight; a yes to a command and a plain note are not. What the
    // person ran by themselves is, and what still goes on is told as far as it
    // is.
    let more = whole(&[
        r#"{"id":"u1","kind":"user","at":1,"text":"Go on","state":"sent"}"#,
        r#"{"id":"t1","kind":"turn","at":2,"end":"done","ms":4000,"keeps":["a2"]}"#,
        r#"{"id":"a1","kind":"text","at":3,"turn":"t1","text":"First this."}"#,
        r#"{"id":"u2","kind":"user","at":4,"turn":"t1","text":"And that","state":"sent"}"#,
        r#"{"id":"k1","kind":"ask","at":5,"turn":"t1","of":"allow","title":"Run this command?","code":"cargo bench","state":"answered","answer":{"by":"Ada","choice":"allow"}}"#,
        r#"{"id":"k2","kind":"ask","at":6,"turn":"t1","of":"choose","title":"Which one?","questions":[{"id":"q1","title":"Which one?","choices":[{"id":"a","name":"The lexer"},{"id":"b","name":"The parser"}]}],"state":"answered","answer":{"by":"Ada","answers":{"q1":["b"]}}}"#,
        r#"{"id":"n1","kind":"note","at":7,"turn":"t1","text":"The conversation was compacted.","tone":"plain"}"#,
        r#"{"id":"n2","kind":"note","at":8,"turn":"t1","text":"The model is at capacity.","tone":"bad"}"#,
        r#"{"id":"a2","kind":"text","at":9,"turn":"t1","text":"Both are done."}"#,
        r#"{"id":"s1","kind":"step","at":10,"verb":"run","title":"Ran","what":"git log -1","state":"done"}"#,
        r#"{"id":"u3","kind":"user","at":11,"text":"More","state":"sent"}"#,
        r#"{"id":"t2","kind":"turn","at":12}"#,
        r#"{"id":"s2","kind":"step","at":13,"turn":"t2","verb":"run","title":"Running","what":"cargo bench","state":"doing"}"#,
    ]);
    assert_eq!(shape(&more.items, false), "u1 (a1 of t1) u2 (k1) k2 (n1) n2 a2 /t1 s1 u3 (s2 of t2) /t2");
}

#[test]
fn as_markdown_it_reads_from_above_with_what_was_done_folded() {
    let told = "# Mend the parser\n\nClaude Code · /dev/orbit\n\n## You\n\nThe parser drops the last line.\n\nAttached: shot.png\n\n## Claude Code\n\n<details>\n<summary>Worked for 12 m 3 s · 3 steps</summary>\n\n- I look at the parser first.\n- Ran cargo test\n\n  ```\n  14 passed\n  ```\n\n- Edited src/parse.rs (+1 −1)\n\n  ```diff\n  @@ -1,2 +1,2 @@\n  -let a = 1;\n  +let a = 2;\n   b\n  ```\n\n- Sub-agent Look at the lexer\n  - Read src/lex.rs\n\n</details>\n\nIt **keeps** it now.\n\n*Changed src/parse.rs (+3 −1) · 14 tests passed*\n";
    let (name, words) = made(&whole(&TURN), As::Markdown, false).unwrap();
    assert_eq!((name.as_str(), words.as_str()), ("Mend the parser.md", told));
    let with = made(&whole(&TURN), As::Markdown, true).unwrap().1;
    assert_eq!(with, told.replace("- I look at", "- *Thought:* Where is it read?\n- I look at"));

    // Who else wrote, what did not go, what was decided and how a turn ended.
    let (_, words) = made(
        &whole(&[
            r#"{"id":"u1","kind":"user","at":1,"text":"Check it","task":{"id":"t","name":"Nightly"},"state":"sent"}"#,
            r#"{"id":"t1","kind":"turn","at":2,"end":"stopped","ms":4000,"keeps":[]}"#,
            r#"{"id":"k1","kind":"ask","at":3,"turn":"t1","of":"choose","title":"Which one?","questions":[{"id":"q1","title":"Which one?","choices":[{"id":"b","name":"The parser"}]}],"state":"answered","answer":{"by":"Ada","answers":{"q1":["b"]},"notes":{"q1":"it is smaller"}}}"#,
            r#"{"id":"s1","kind":"step","at":4,"turn":"t1","verb":"run","about":"Waits a while","title":"Ran","what":"sleep 60","state":"stopped"}"#,
            r#"{"id":"u2","kind":"user","at":5,"text":"Not that","state":"failed","why":"Claude Code is not there."}"#,
        ]),
        As::Markdown,
        false,
    )
    .unwrap();
    assert!(words.ends_with("\n## Scheduled task “Nightly”\n\nCheck it\n\n## Claude Code\n\nAsked and answered:\n\n- Which one? The parser (it is smaller)\n\n<details>\n<summary>Worked for 4 s · 1 step</summary>\n\n- Waits a while (stopped)\n\n  ```sh\n  sleep 60\n  ```\n\n</details>\n\n*Stopped*\n\n## You\n\nNot that\n\n*Not sent.*\n"), "{words}");
    // What a person or an agent fenced stays in its own.
    let fenced = made(&whole(&[r#"{"id":"s1","kind":"step","at":1,"verb":"run","title":"Ran","what":"cat a.md","state":"done","out":"```\nlet a = 1;\n```\n"}"#]), As::Markdown, false).unwrap().1;
    assert!(fenced.ends_with("\n- Ran cat a.md\n\n  ````\n  ```\n  let a = 1;\n  ```\n  ````\n"), "{fenced}");
}

#[test]
fn as_a_page_it_is_one_file_that_runs_nothing_and_asks_for_nothing() {
    let head = HEAD.replace("Mend the parser", "Mend <the> parser");
    let (name, page) = made(&of(&head, &TURN), As::Page, false).unwrap();
    assert_eq!(name, "Mend the parser.html");
    for part in [
        "<!doctype html>\n",
        "content=\"default-src 'none'; img-src data:;",
        "<title>Mend &lt;the&gt; parser</title>",
        "<p class=\"dim\">Claude Code · /dev/orbit</p>",
        "<h2>You</h2>\n<div class=\"asked\" dir=\"auto\">\n<p>The parser drops the last line.</p>\n</div>\n<p class=\"dim\" dir=\"auto\">Attached: shot.png</p>\n<h2>Claude Code</h2>\n<details class=\"done\"><summary>Worked for 12 m 3 s · 3 steps</summary>",
        "<summary dir=\"auto\">Ran cargo test</summary>\n<div class=\"inside\">\n<pre>14 passed</pre>\n</div>",
        "<span class=\"t\" data-n=\"1\">-<span class=\"k\">let</span> a = <span class=\"n\">1</span>;</span><span class=\"a\" data-n=\"1\">+",
        "<summary dir=\"auto\">Sub-agent Look at the lexer</summary>\n<div class=\"inside\">\n<p class=\"step\" dir=\"auto\">Read src/lex.rs</p>\n</div>",
        "<p>It <strong>keeps</strong> it now.</p>",
        "<p class=\"dim\" dir=\"auto\">Changed src/parse.rs (+3 −1) · 14 tests passed</p>",
        "prefers-color-scheme:dark",
    ] {
        assert!(page.contains(part), "no {part} in\n{page}");
    }
    assert!(!page.contains("<script") && !page.contains("And then?") && !page.contains("Where is it read?"), "{page}");

    // Whatever was written in it is words, and leads nowhere but out.
    let folder = std::env::temp_dir().join(format!("ms-export-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let picture = folder.join("shot.png");
    std::fs::write(&picture, b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x04\0\0\0\x02\x08\x02\0\0\0").unwrap();
    let asked = J::obj().with("id", "u1").with("kind", "user").with("at", 1.0).with("text", "Is a < b & <img src=x onerror=alert(1)>?").with(
        "files",
        vec![J::obj().with("name", "\"my\" shot.png").with("type", "image/png").with("w", 4.0).with("h", 2.0).with("bytes", 29.0).with("path", picture.display().to_string()), J::obj().with("name", "gone.png").with("type", "image/png").with("w", 4.0).with("h", 2.0).with("path", folder.join("gone.png").display().to_string())],
    );
    let words = "Look: <script>alert(1)</script> and <img src=x onerror=alert(1)>.\n\n[out](https://example.com/a?b=1&c=2), [run](javascript:alert(1)), [here](src/parse.rs) and a note[^1].\n\n```rust\nlet a = \"</code><b>\";\n```\n\n[^1]: It *is* so.\n";
    let answer = J::obj().with("id", "a1").with("kind", "text").with("at", 2.0).with("text", words);
    let (_, page) = made(&whole(&[&asked.text(), &answer.text()]), As::Page, false).unwrap();
    let _ = std::fs::remove_dir_all(&folder);
    for part in [
        "Is a &lt; b &amp; &lt;img src=x onerror=alert(1)&gt;?",
        "<img alt=\"&quot;my&quot; shot.png\" width=\"4\" height=\"2\" src=\"data:image/png;base64,iVBORw0KGgo",
        "Attached: gone.png",
        "<a href=\"https://example.com/a?b=1&amp;c=2\" target=\"_blank\" rel=\"noopener noreferrer\">out</a>",
        "<figcaption>Rust</figcaption>",
        "<span class=\"k\">let</span> a = <span class=\"v\">&quot;&lt;/code&gt;&lt;b&gt;&quot;</span>;",
        "<a href=\"#note-0-1\">",
        "<li id=\"note-0-1\"><p>It <em>is</em> so.</p>",
    ] {
        assert!(page.contains(part), "no {part} in\n{page}");
    }
    for never in ["<script", "<img src", "href=\"javascript", "href=\"src/"] {
        assert!(!page.contains(never), "{never} in\n{page}");
    }
}

#[test]
fn whose_computer_it_was_and_their_keys_stay_out_of_it() {
    let homely = |text: &str| super::homely(text, "/Users/ada");
    assert_eq!(homely("cd /Users/ada && cat \"/Users/ada/dev/orbit/a.rs\" file:///Users/ada/b"), "cd ~ && cat \"~/dev/orbit/a.rs\" file://~/b");
    for other in ["/Users/adam/a.rs", "/Volumes/old/Users/ada/a.rs", "/Users/ada-old", "../Users/ada"] {
        assert_eq!(homely(other), other);
    }
    assert_eq!(keyless("OPENAI=sk-abcdefghijklmnop1234, and ghp_0123456789abcdefghij."), "OPENAI=[hidden], and [hidden].");
    // Words that only look like one, or stand beside one.
    for word in ["let token = words[1];", "sk-learn-and-everything-else", "the sk- prefix", "npm_config_cache=1", "It looks for -----BEGIN PRIVATE KEY----- first.\nThen it reads on.\n"] {
        assert_eq!(keyless(word), word);
    }
    assert_eq!(keyless("-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAx\nq83vEjRWeJCr/e8S==\n-----END RSA PRIVATE KEY-----\nand on\n"), "-----BEGIN RSA PRIVATE KEY-----\n[hidden]\n-----END RSA PRIVATE KEY-----\nand on\n");
    assert_eq!(keyless(r#"KEY="-----BEGIN PRIVATE KEY-----\nMIIEow\n-----END PRIVATE KEY-----""#), r#"KEY="-----BEGIN PRIVATE KEY-----[hidden]-----END PRIVATE KEY-----""#);
}

#[test]
fn its_time_stands_over_what_was_said_and_its_day_where_that_changes() {
    let at = |when: f64| J::obj().with("when", when);
    let (first, later, other) = (1_735_000_000_000.0, 1_735_000_060_000.0, 1_735_100_000_000.0);
    let [(day, time), (_, minute), (next, time_of_next)] = [first, later, other].map(|when| moment(when).unwrap());
    assert!(day.ends_with(" December 2024") && day != next, "{day}, {next}");
    let mut clock = Clock::default();
    let told: Vec<_> = [at(first), at(later), J::obj(), at(other)].iter().map(|item| clock.at(item)).collect();
    assert_eq!(told, [Some(format!("{day}, {time}")), Some(minute), None, Some(format!("{next}, {time_of_next}"))]);
}

#[test]
fn it_goes_in_parts_for_as_long_as_they_are_asked_for() {
    fn answered(later: &mut Later) -> J {
        let until = Instant::now() + Duration::from_secs(20);
        loop {
            later.tick(Instant::now(), "Claude Code");
            if let Some((_, line, _)) = later.take().pop() {
                return J::parse(&line).unwrap();
            }
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    let long = J::obj().with("id", "a1").with("kind", "text").with("at", 1.0).with("text", "word ".repeat(60_000)).text();
    let request = |text: &str| J::parse(text).unwrap();
    let mut later = Later::default();
    assert!(ask(&mut later, "k1", &request(r#"{"as":"markdown"}"#), { let long = long.clone(); move || Ok(whole(&[&long])) }).is_none());
    let first = answered(&mut later);
    let (bytes, stamp) = (first.num("bytes").unwrap() as usize, first.str("stamp").unwrap().to_owned());
    assert_eq!((first.str("re"), first.str("name"), first.str("type"), first.num("from")), (Some("k1"), Some("Mend the parser.md"), Some("text/markdown"), Some(0.0)));
    let data = |part: &J| crate::resume::base64(part.str("data").unwrap().as_bytes()).unwrap();
    let mut all = data(&first);
    assert_eq!(all.len(), PART);
    while all.len() < bytes {
        let next = request(&format!(r#"{{"as":"markdown","from":{},"stamp":"{stamp}"}}"#, all.len()));
        let part = data(&ask(&mut later, "k2", &next, || unreachable!()).unwrap().unwrap());
        assert!(!part.is_empty());
        all.extend(part);
    }
    assert_eq!(String::from_utf8(all).unwrap(), made(&whole(&[&long]), As::Markdown, false).unwrap().1);
    // Another that is not held any more, one of no kind, and an empty one.
    assert_eq!(ask(&mut later, "k3", &request(r#"{"as":"page","from":9,"stamp":"other"}"#), || unreachable!()), Some(Err(GONE.to_owned())));
    assert!(ask(&mut later, "k4", &request(r#"{"as":"word"}"#), || unreachable!()).unwrap().is_err());
    assert!(ask(&mut later, "k5", &request("{}"), || Ok(whole(&[r#"{"id":"n1","kind":"note","at":1,"text":"The setup is done."}"#]))).is_none());
    assert_eq!(answered(&mut later).str("error"), Some("Nothing was said in it yet."));
}

#[test]
fn it_is_written_beside_another_of_its_name_and_never_over_it() {
    for (title, name) in [("Mend: the/parser?", "Mend the parser"), ("  ..  ", "Conversation"), ("a\u{7}b", "a b")] {
        assert_eq!(file_name(title), name);
    }
    assert_eq!(file_name(&"é".repeat(200)).chars().count(), 80);
    assert_eq!(["a.md", "b/a.HTML", "a.pdf", "page"].map(As::of_file), [Some(As::Markdown), Some(As::Page), None, None]);
    let folder = std::env::temp_dir().join(format!("ms-export-place-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let written: Vec<_> = [("Mend the parser.html", "one"), ("Mend the parser.html", "two"), ("../up.md", "three")].iter().map(|(name, words)| place(&folder, name, words.as_bytes()).unwrap()).collect();
    let read: Vec<_> = written.iter().map(|path| (path.parent() == Some(&folder), path.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(path).unwrap())).collect();
    let _ = std::fs::remove_dir_all(&folder);
    assert_eq!(read, [("Mend the parser.html", "one"), ("Mend the parser 2.html", "two"), (".._up.md", "three")].map(|(name, words)| (true, name.to_owned(), words.to_owned())));
}
