//! Which language the words of an answer are in, for the voice that reads
//! them, and what is said in it in place of what is shown and not read. By the
//! script of its letters, or by the small words of the languages of Latin
//! letters that voices are most asked for: enough to read a Turkish answer
//! with a Turkish voice and the English sentence in it with an English one.

/// What is said in place of something shown: `{a}` and `{b}` stand for what
/// it names.
#[derive(Debug, PartialEq)]
pub(super) struct Words {
    pub code: &'static str,
    pub line_of_code: &'static str,
    pub diagram: &'static str,
    pub formula: &'static str,
    pub line: &'static str,
    pub lines: &'static str,
    /// Of an address: what it is of a repository, a file in one, and a
    /// repository at a site.
    pub pull: &'static str,
    pub merge: &'static str,
    pub issue: &'static str,
    pub commit: &'static str,
    pub within: &'static str,
    pub site: &'static str,
    /// The arrows of a keyboard: up, down, left, right.
    pub arrows: [&'static str; 4],
}

static ENGLISH: Words = Words {
    code: "Code, {a} lines",
    line_of_code: "Code, 1 line",
    diagram: "Diagram",
    formula: "formula",
    line: "line {a}",
    lines: "lines {a} to {b}",
    pull: "{a} pull request {b}",
    merge: "{a} merge request {b}",
    issue: "{a} issue {b}",
    commit: "{a} commit {b}",
    within: "{a} in {b}",
    site: "{a} on {b}",
    arrows: ["Up", "Down", "Left", "Right"],
};

static TURKISH: Words = Words {
    code: "Kod, {a} satır",
    line_of_code: "Kod, 1 satır",
    diagram: "Diyagram",
    formula: "formül",
    line: "satır {a}",
    lines: "satır {a} ile {b} arası",
    pull: "{a} pull request {b}",
    merge: "{a} merge request {b}",
    issue: "{a} issue {b}",
    commit: "{a} commit {b}",
    within: "{b} içindeki {a}",
    site: "{b}’daki {a}",
    arrows: ["Yukarı", "Aşağı", "Sol", "Sağ"],
};

/// What is said in an answer in `language`: in English where it has no words
/// of its own here.
pub(super) fn words_of(language: Option<&str>) -> &'static Words {
    if language == Some("tr") { &TURKISH } else { &ENGLISH }
}

/// The small words of a language, those that hardly another has first, which
/// count twice.
const SMALL: [(&str, &str, &str); 8] = [
    ("en", "the and are this that with for it was were be not you now from have has will which when all their your should would", "is to of in on a an as by or at can no me do so"),
    ("tr", "ve bir bu için ile değil olarak gibi daha çok ama yok sonra şimdi kadar artık ise her şu bunu bunun olan oldu yeni içinde üzerinde", "de da mi ne ki var hem o en son iki"),
    ("de", "und der das ist nicht ein eine einen mit auf für werden wird wurde auch sich noch oder jetzt von dem zum zur", "die den des im zu so an in es"),
    ("fr", "les est et une dans qui pas sur avec sont cette du au aux ce mais ou nous vous", "le la un des que pour plus par en on ne se"),
    ("es", "el los las una está son pero como más ya también del al ahora hay", "la un que para por con es y se no en de lo"),
    ("it", "il che di è non sono della dei delle gli nel nella alla più anche questo questa ora", "per una un con del si la le e come i"),
    ("pt", "não os um uma são está também ao dos das em foi mais ou isso agora pelo pela", "o a as que para com do da no na e por se"),
    ("nl", "het een van niet voor met zijn wordt dat ook nog aan naar deze maar", "de en is op te in er om bij of was"),
];

/// The letters of Turkish that English and its neighbours do not have.
const TURKISH_LETTERS: [char; 6] = ['ı', 'ğ', 'ş', 'İ', 'Ğ', 'Ş'];

/// How much speaks for each language of Latin letters.
fn scores(text: &str) -> [usize; SMALL.len()] {
    let mut scores = [0; SMALL.len()];
    for word in text.split(|c: char| !c.is_alphabetic()).filter(|word| !word.is_empty()) {
        // "IŞIK" has no small letters here that Turkish would give it, which
        // its letters make up for.
        let small = word.replace('İ', "i").to_lowercase();
        for (n, (language, own, shared)) in SMALL.iter().enumerate() {
            if own.split(' ').any(|known| known == small) || (*language == "tr" && word.contains(TURKISH_LETTERS)) {
                scores[n] += 2;
            } else if shared.split(' ').any(|known| known == small) {
                scores[n] += 1;
            }
        }
    }
    scores
}

/// The language that all of `text` is written in by its letters: of those
/// with a script of their own.
fn by_script(text: &str) -> Option<&'static str> {
    let (mut latin, mut counts) = (0usize, [0usize; 11]);
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        let script = match c {
            '\u{3040}'..='\u{30ff}' => 0,
            '\u{1100}'..='\u{11ff}' | '\u{ac00}'..='\u{d7af}' => 1,
            '\u{4e00}'..='\u{9fff}' | '\u{3400}'..='\u{4dbf}' => 2,
            '\u{0600}'..='\u{06ff}' | '\u{0750}'..='\u{077f}' => 3,
            '\u{0590}'..='\u{05ff}' => 4,
            '\u{0400}'..='\u{04ff}' => 5,
            '\u{0370}'..='\u{03ff}' | '\u{1f00}'..='\u{1fff}' => 6,
            '\u{0900}'..='\u{097f}' => 7,
            '\u{0980}'..='\u{09ff}' => 8,
            '\u{0e00}'..='\u{0e7f}' => 9,
            _ => {
                latin += 1;
                continue;
            }
        };
        counts[script] += 1;
    }
    // Japanese is known by its own letters among those it has of China.
    if counts[0] > 0 {
        counts[0] += std::mem::take(&mut counts[2]);
    }
    let (script, most) = counts.iter().enumerate().max_by_key(|(_, count)| **count)?;
    let has = |letters: &str| text.contains(|c| letters.contains(c));
    // Names of programs in Latin letters are among the words of any.
    (*most > 0 && most * 2 >= latin).then(|| match script {
        0 => "ja",
        1 => "ko",
        2 => "zh",
        3 if has("ٹڈڑےں") => "ur",
        3 if has("پچژگ") => "fa",
        3 => "ar",
        4 => "he",
        5 if has("іїєґІЇЄҐ") => "uk",
        5 => "ru",
        6 => "el",
        7 => "hi",
        8 => "bn",
        _ => "th",
    })
}

/// The language of `text`, where enough in it tells.
pub(super) fn of(text: &str) -> Option<&'static str> {
    if let Some(language) = by_script(text) {
        return Some(language);
    }
    let scores = scores(text);
    let (first, most) = scores.iter().enumerate().max_by_key(|(n, score)| (**score, std::cmp::Reverse(*n)))?;
    let second = scores.iter().enumerate().filter(|(n, _)| *n != first).map(|(_, score)| *score).max().unwrap_or(0);
    (*most >= 2 && *most > second).then_some(SMALL[first].0)
}

/// The language of one sentence of a text that is in `most`: another only
/// where more speaks for that.
pub(super) fn of_sentence(sentence: &str, most: Option<&'static str>) -> Option<&'static str> {
    if let Some(language) = by_script(sentence) {
        return Some(language);
    }
    let Some(own) = most.and_then(|most| SMALL.iter().position(|(language, ..)| *language == most)) else { return of(sentence).or(most) };
    let scores = scores(sentence);
    let other = (0..SMALL.len()).filter(|n| *n != own).max_by_key(|n| (scores[*n], std::cmp::Reverse(*n)));
    match other {
        Some(other) if scores[other] >= scores[own] + 2 => Some(SMALL[other].0),
        _ => most,
    }
}
