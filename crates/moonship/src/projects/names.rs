//! Every client leaves the same decision to the computer that has the
//! project. Allow room for a number in both the Sidebar and Git's slug.
pub(crate) fn first_line(task: &str) -> String {
    let line = task.split(['\r', '\n', '\u{2028}', '\u{2029}']).find(|s| !s.trim().is_empty()).unwrap_or("");
    let text: String = unplaced(line).chars().filter(|&c| {
        c.is_whitespace() || !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }).collect();
    let mut title = String::new();
    let mut columns = 0;
    let mut words = text.split_whitespace().peekable();
    'words: while let Some(word) = words.next() {
        let before = title.len();
        if before > 0 {
            title.push(' ');
            columns += 1;
        }
        for cluster in vt::graphemes(word) {
            columns += vt::cluster_width(cluster);
            if columns > 36 || title.len() + cluster.len() > 58 {
                if before > 0 {
                    title.truncate(before);
                }
                // Nor does one end inside what stood in brackets.
                if let Some(open) = opened(&title).filter(|&at| title[..at].contains(' ')) {
                    title.truncate(open);
                }
                // A name cut after "for the" reads as if it went on.
                title.truncate(title.trim_end_matches(LEADS).len());
                while let Some((rest, _)) = title.rsplit_once(' ').filter(|(rest, last)| rest.contains(' ') && leads_on(last)) {
                    title.truncate(rest.trim_end_matches(LEADS).len());
                }
                break 'words;
            }
            title.push_str(cluster);
        }
        // The first sentence names the work, what follows explains it.
        if before > 0 && ends(word) && words.peek().is_some_and(|next| next.starts_with(char::is_uppercase)) {
            break;
        }
    }
    let mut title = unquoted(&title);
    title.truncate(title.trim_end_matches(LEADS).len());
    if ends(title.rsplit(' ').next().unwrap_or_default()) {
        title.truncate(title.trim_end_matches('.').len());
    }
    if title.chars().any(char::is_alphanumeric) { title } else { "Task".into() }
}

/// `line` as a name says it: a file or a quote that has its place among the
/// words, "[login.rs, lines 12 to 30]", is there by its name alone, and one
/// that was pasted, whose name says nothing, is left out.
pub(crate) fn unplaced(line: &str) -> std::borrow::Cow<'_, str> {
    if !line.contains('[') {
        return line.into();
    }
    let (mut out, mut rest) = (String::with_capacity(line.len()), line);
    while let Some((before, after)) = rest.split_once('[') {
        out.push_str(before);
        // What is behind a link's words is no file of the message.
        let place = after.split_once(']').filter(|(_, behind)| !behind.starts_with('('));
        match place.and_then(|(words, behind)| Some((placed(words)?, behind))) {
            Some((name, behind)) if name.starts_with("Pasted ") => {
                let apart = out.is_empty() || out.ends_with(char::is_whitespace);
                rest = if apart { behind.trim_start_matches(' ') } else { behind };
            }
            Some((name, behind)) => {
                out.push_str(name);
                rest = behind;
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out.into()
}

/// The name of the file whose place in a message has these words, if they are
/// that: "picture 2, before.png", "login.rs, lines 12 to 30", "notes.txt (2)".
fn placed(words: &str) -> Option<&str> {
    let number = |n: &str| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    let name = words.strip_prefix("picture ").and_then(|rest| rest.split_once(", ")).filter(|(n, _)| number(n)).map_or(words, |(_, name)| name);
    let lines = name.rsplit_once(", line").filter(|(_, lines)| lines.trim_start_matches('s').split(" to ").all(|n| number(n.trim_start())));
    let name = lines.map_or(name, |(name, _)| name);
    let single = name.rsplit_once(" (").filter(|(_, n)| n.strip_suffix(')').is_some_and(number)).map_or(name, |(single, _)| single);
    let kind = single.rsplit_once('.').is_some_and(|(stem, kind)| !stem.is_empty() && kind.len() <= 8 && !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_alphanumeric()));
    (kind || lines.is_some()).then_some(name)
}

/// What stands before something that is to come.
const LEADS: [char; 8] = [' ', ',', ';', ':', '-', '\u{2013}', '\u{2014}', '('];

/// Whether a word ends its sentence: not "e.g.", "v1.2." or an initial.
fn ends(word: &str) -> bool {
    word.strip_suffix(['.', '!', '?']).is_some_and(|word| !word.contains('.') && word.chars().count() > 2)
}

/// Where the outermost bracket is that never closes.
fn opened(text: &str) -> Option<usize> {
    let mut open = Vec::new();
    for (at, c) in text.char_indices() {
        match c {
            '(' | '[' | '{' => open.push(at),
            ')' | ']' | '}' => {
                open.pop();
            }
            _ => {}
        }
    }
    open.first().copied()
}

/// `title` without a quote that opens in it and closes only in what was cut
/// off, if at all: `"Fix the login, then` begins no quote for a reader.
pub(super) fn unquoted(title: &str) -> String {
    const PAIRS: [(char, char); 4] = [('\u{201c}', '\u{201d}'), ('\u{201e}', '\u{201c}'), ('\u{ab}', '\u{bb}'), ('\u{2018}', '\u{2019}')];
    let begins = |at: usize| title[..at].chars().next_back().is_none_or(|before| before.is_whitespace() || matches!(before, '(' | '[' | '{'));
    let straight = |mark: char| title.match_indices(mark).map(|(at, _)| at).rfind(|&at| begins(at)).filter(|_| title.matches(mark).count() % 2 == 1);
    // One is a closing one in another language's pair.
    let curly = |(open, close): (char, char)| title.rfind(open).filter(|&at| begins(at) && !title[at + open.len_utf8()..].contains(close));
    // An apostrophe stands inside of a word.
    let single = || title.starts_with('\'').then_some(0).filter(|_| title.matches('\'').count() == 1);
    let Some(at) = straight('"').or_else(|| straight('`')).or_else(|| PAIRS.into_iter().find_map(curly)).or_else(single) else { return title.to_owned() };
    let mark = title[at..].chars().next().map_or(0, char::len_utf8);
    format!("{}{}", &title[..at], title[at + mark..].trim_start()).trim().to_owned()
}

/// Whether a word only leads on to the next one.
fn leads_on(word: &str) -> bool {
    const WORDS: [&str; 26] = [
        "a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so", "that", "then", "is", "as", "if", "ve", "ile", "için",
        "bir", "bu",
    ];
    WORDS.iter().any(|known| word.eq_ignore_ascii_case(known))
}

/// A supplied name is never changed to get past a conflict.
pub(super) fn choices(title: &str, task: Option<&str>) -> impl Iterator<Item = String> {
    let generate = task.filter(|_| title.is_empty());
    let first = generate.map(|task| first_line(&crate::chat::secrets::start::plain(task))).unwrap_or_else(|| title.trim().to_owned());
    let count = if generate.is_some() { 4096 } else { 1 };
    (1..=count).map(move |n| if n == 1 { first.clone() } else { format!("{first} {n}") })
}

#[test]
fn a_task_names_its_workspace_by_what_is_to_be_done() {
    for (task, name) in [
        ("Fix the login", "Fix the login"),
        ("Fix the login.", "Fix the login"),
        ("Why is the build slow?", "Why is the build slow?"),
        ("Rename foo(bar) to baz", "Rename foo(bar) to baz"),
        ("Write a function refuel(fuel, liters) in orbit/math.py that never goes over 100, with a test", "Write a function refuel"),
        ("Fix the crash in the parser. It happens when a file is empty.", "Fix the crash in the parser"),
        ("Can you make it faster? The fans are loud.", "Can you make it faster?"),
        ("Support macOS e.g. Sonoma, then newer ones too please", "Support macOS e.g. Sonoma"),
        ("Update to v1.2. Then run everything once more again", "Update to v1.2. Then run everything"),
        ("Girişi düzelt. Boş parola kabul ediliyor.", "Girişi düzelt"),
        ("Bir dosyanın adını değiştirince açık sekme için uyarı ver", "Bir dosyanın adını değiştirince açık"),
        ("Add tests:\n- one\n- two", "Add tests"),
        ("...", "Task"),
        ("(wip", "(wip"),
        // What has its place among the words is there by its name.
        ("Fix the login [Pasted Picture 1.png] and the logout", "Fix the login and the logout"),
        ("Compare [picture 1, old.png] with [picture 2, new (2).png]", "Compare old.png with new (2).png"),
        ("Why does [login.rs, lines 12 to 30] panic?", "Why does login.rs panic?"),
        ("[wip] Read [a.md](b.md), [log.txt (2)]", "[wip] Read [a.md](b.md), log.txt (2)"),
        ("[Pasted text.txt]", "Task"),
        // A quote that closes in what was cut off, or never, opens none.
        ("\"Fix the login of orbit and of the notes, then tell me what it was\" is what they wrote", "Fix the login of orbit"),
        ("Say \"hello\" twice", "Say \"hello\" twice"),
        ("Why does \"moon", "Why does moon"),
        ("“Şimdi haritayı düzelt", "Şimdi haritayı düzelt"),
        ("Rename „alt“ to „neu“", "Rename „alt“ to „neu“"),
        ("'Fix it", "Fix it"),
        ("Don't stop at the moon's edge", "Don't stop at the moon's edge"),
        ("Make it 5\" wide", "Make it 5\" wide"),
        ("\"", "Task"),
    ] {
        assert_eq!(first_line(task), name, "{task}");
    }
}
