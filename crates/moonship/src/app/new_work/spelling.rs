//! How the folder of a new project is spelled from the name a person types:
//! as tools accept it. `docs/cases/folders.txt` has the rules, and the iPhone
//! and Android do the same. The project keeps the name as it was typed.

/// So many characters at most.
const LONGEST: usize = 64;

/// The letters from a to z with marks, by the letter they are without them.
const MARKED: [(char, &str); 25] = [
    ('a', "àáâãäåāăąǎǟǡǻȁȃȧḁạảấầẩẫậắằẳẵặ"),
    ('b', "ḃḅḇ"),
    ('c', "çćĉċčḉ"),
    ('d', "ďḋḍḏḑḓ"),
    ('e', "èéêëēĕėęěȅȇȩḕḗḙḛḝẹẻẽếềểễệ"),
    ('f', "ḟ"),
    ('g', "ĝğġģǧǵḡ"),
    ('h', "ĥȟḣḥḧḩḫẖ"),
    ('i', "ìíîïĩīĭįǐȉȋḭḯỉị"),
    ('j', "ĵǰ"),
    ('k', "ķǩḱḳḵ"),
    ('l', "ĺļľḷḹḻḽ"),
    ('m', "ḿṁṃ"),
    ('n', "ñńņňǹṅṇṉṋ"),
    ('o', "òóôõöōŏőơǒǫǭȍȏȫȭȯȱṍṏṑṓọỏốồổỗộớờởỡợ"),
    ('p', "ṕṗ"),
    ('r', "ŕŗřȑȓṙṛṝṟ"),
    ('s', "śŝşšșṡṣṥṧṩ"),
    ('t', "ţťțṫṭṯṱẗ"),
    ('u', "ùúûüũūŭůűųưǔǖǘǚǜȕȗṳṵṷṹṻụủứừửữự"),
    ('v', "ṽṿ"),
    ('w', "ŵẁẃẅẇẉẘ"),
    ('x', "ẋẍ"),
    ('y', "ýÿŷȳẏẙỳỵỷỹ"),
    ('z', "źżžẑẓẕ"),
];

/// Letters that are others, or two.
const OTHERS: [(char, &str); 10] = [('ß', "ss"), ('æ', "ae"), ('œ', "oe"), ('ø', "o"), ('đ', "d"), ('ð', "d"), ('ł', "l"), ('þ', "th"), ('ı', "i"), ('ǿ', "o")];

/// Spaces, punctuation and pictures from U+00C0 on.
fn between(c: char) -> bool {
    matches!(c, '×' | '÷' | '\u{2000}'..='\u{2bff}' | '\u{3000}'..='\u{3004}' | '\u{3008}'..='\u{3020}' | '\u{3030}' | '\u{e000}'..='\u{f8ff}' | '\u{fe00}'..='\u{fe1f}' | '\u{fe30}'..='\u{fe4f}'
        | '\u{feff}' | '\u{ff00}'..='\u{ff0f}' | '\u{ff1a}'..='\u{ff20}' | '\u{ff3b}'..='\u{ff40}' | '\u{ff5b}'..='\u{ff65}' | '\u{1f000}'..='\u{1faff}' | '\u{e0000}'..)
}

/// The folder of a project called `name`; none where nothing of it is a
/// letter or a digit.
pub fn folder(name: &str) -> Option<String> {
    let mut out: Vec<char> = Vec::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if matches!(c, '\u{300}'..='\u{36f}') && out.last().is_some_and(char::is_ascii_lowercase) {
            continue;
        }
        if let Some((_, letters)) = OTHERS.iter().find(|(other, _)| *other == c) {
            out.extend(letters.chars());
        } else if let Some((letter, _)) = MARKED.iter().find(|(_, all)| all.contains(c)) {
            out.push(*letter);
        } else if c.is_ascii_alphanumeric() || c >= '\u{c0}' && !between(c) {
            out.push(c);
        } else if out.last().is_some_and(|last| *last != '-') {
            out.push('-');
        }
    }
    out.truncate(LONGEST);
    while out.last() == Some(&'-') {
        out.pop();
    }
    (!out.is_empty()).then(|| out.into_iter().collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_folder_is_spelled_as_the_shared_cases_say() {
        let file = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/cases/folders.txt"));
        let mut seen = 0;
        for line in file.lines().filter(|line| line.starts_with("name\t")) {
            let words: Vec<&str> = line.split('\t').collect();
            assert_eq!(super::folder(words[1]).as_deref().unwrap_or("-"), words[2], "{:?}", words[1]);
            seen += 1;
        }
        assert!(seen > 20, "{seen}");
    }
}
