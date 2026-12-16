//! Every client leaves the same decision to the computer that has the
//! project. Allow room for a number in both the Sidebar and Git's slug.
pub(crate) fn first_line(task: &str) -> String {
    let line = task.split(['\r', '\n', '\u{2028}', '\u{2029}']).find(|s| !s.trim().is_empty()).unwrap_or("");
    let text: String = line.chars().filter(|&c| {
        c.is_whitespace() || !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    }).collect();
    let mut title = String::new();
    let mut columns = 0;
    'words: for word in text.split_whitespace() {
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
                // A name cut after "for the" reads as if it went on.
                while let Some((rest, _)) = title.rsplit_once(' ').filter(|(rest, last)| rest.contains(' ') && leads_on(last)) {
                    title.truncate(rest.len());
                }
                break 'words;
            }
            title.push_str(cluster);
        }
    }
    if title.chars().any(char::is_alphanumeric) { title } else { "Task".into() }
}

/// Whether a word only leads on to the next one.
fn leads_on(word: &str) -> bool {
    const WORDS: [&str; 25] = [
        "a", "an", "the", "of", "for", "to", "in", "on", "at", "by", "and", "or", "with", "from", "into", "so", "that", "is", "as", "if", "ve", "ile", "için",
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
