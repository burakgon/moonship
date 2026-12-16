//! Every client leaves the same decision to the computer that has the
//! project. Allow room for a number in both the Sidebar and Git's slug.
pub(crate) fn first_line(task: &str) -> String {
    let line = task.split(['\r', '\n', '\u{2028}', '\u{2029}']).find(|s| !s.trim().is_empty()).unwrap_or("");
    let text: String = line.chars().filter(|&c| {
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
    title.truncate(title.trim_end_matches(LEADS).len());
    if ends(title.rsplit(' ').next().unwrap_or_default()) {
        title.truncate(title.trim_end_matches('.').len());
    }
    if title.chars().any(char::is_alphanumeric) { title } else { "Task".into() }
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
    let first = generate.map(first_line).unwrap_or_else(|| title.trim().to_owned());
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
    ] {
        assert_eq!(first_line(task), name, "{task}");
    }
}
