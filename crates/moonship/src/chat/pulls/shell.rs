//! The commands of a script, as far as its words tell them: each with what it
//! is called with and with what is written for it, also where it stands in
//! the words of another, in `$(…)`, in a loop or behind `sh -c`; and never
//! what is only text, as quotes, comments and the lines of a here-document.
//! Nothing is run and nothing refused: a script that no shell would take is
//! read as far as it goes.

use std::ops::Range;

/// A command of a script.
#[derive(Debug, Default)]
pub struct Command {
    /// What it is called with, without quotes, from its program on: not what
    /// only stands before that (`FAST=1`, `env`, `timeout 60`, `if`).
    pub words: Vec<String>,
    /// All that is written for it, with the lines it is given (`<<EOF`), but
    /// not the commands in its words, which are among all by themselves.
    pub text: String,
    /// It stands in a loop, and may run more than once.
    pub again: bool,
    /// The one in whose words it stands, by its place among all.
    pub within: Option<usize>,
}

/// How deep commands stand in each other's words at most.
const DEEPEST: usize = 12;
/// A script longer than this is no work of an agent's hand.
const LONGEST: usize = 256 << 10;

/// The commands of `script`, one in the words of another after that one.
pub fn commands(script: &str) -> Vec<Command> {
    read(script, 0)
}

fn read(script: &str, deep: usize) -> Vec<Command> {
    if script.len() > LONGEST || deep > DEEPEST {
        return Vec::new();
    }
    let mut reader = Reader { all: script, at: 0, commands: Vec::new(), given: Vec::new(), loops: 0, ticks: false, deep };
    reader.lines(None, None);
    let mut commands = reader.commands;
    // What `sh -c` is given is a script of its own.
    for of in 0..commands.len() {
        let Some(own) = script_of(&commands[of].words).map(str::to_owned) else { continue };
        commands[of].text.clear();
        let (from, again) = (commands.len(), commands[of].again);
        let inner = read(&own, deep + 1);
        commands.extend(inner.into_iter().map(|one| Command { within: Some(one.within.map_or(of, |n| n + from)), again: one.again || again, ..one }));
    }
    commands
}

/// The program a command calls, without the way to it.
pub fn program(words: &[String]) -> &str {
    words.first().map_or("", |word| word.rsplit('/').next().unwrap_or(word))
}

/// The script that a shell is given with its `-c`.
fn script_of(words: &[String]) -> Option<&str> {
    if !matches!(program(words), "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish") {
        return None;
    }
    let flag = words.iter().skip(1).position(|word| word.starts_with('-') && !word.starts_with("--") && word.contains('c'))?;
    // Options of its own may stand between: `bash -c -e 'make'`.
    words[flag + 2..].iter().find(|word| !word.starts_with('-')).map(String::as_str)
}

struct Reader<'a> {
    all: &'a str,
    at: usize,
    commands: Vec<Command>,
    /// The here-documents that this line names and the next ones hold: whose
    /// each is, the line it ends with, and whether tabs before that count.
    given: Vec<(usize, String, bool)>,
    loops: usize,
    /// Within back quotes, one of which ends it.
    ticks: bool,
    deep: usize,
}

impl Reader<'_> {
    fn peek(&self, n: usize) -> Option<u8> {
        self.all.as_bytes().get(self.at + n).copied()
    }

    fn sees(&self, what: &str) -> bool {
        self.all.as_bytes()[self.at.min(self.all.len())..].starts_with(what.as_bytes())
    }

    /// The commands up to what closes them, `end`, or to the end.
    fn lines(&mut self, end: Option<u8>, within: Option<usize>) {
        while let Some(byte) = self.peek(0) {
            match byte {
                _ if Some(byte) == end => {
                    self.at += 1;
                    return;
                }
                // A shell of its own left open within back quotes.
                b'`' if self.ticks => return,
                b'\n' => {
                    self.at += 1;
                    self.given();
                }
                b'(' if self.peek(1) == Some(b'(') => self.arithmetic(2),
                b'(' if self.deep < DEEPEST => {
                    self.at += 1;
                    self.deep += 1;
                    self.lines(Some(b')'), within);
                    self.deep -= 1;
                }
                b';' | b'&' | b'|' | b'(' | b')' | b' ' | b'\t' | b'\r' => self.at += 1,
                _ => self.command(within),
            }
        }
    }

    /// One command, up to the sign that ends it.
    fn command(&mut self, within: Option<usize>) {
        let own = self.commands.len();
        self.commands.push(Command { within, again: self.loops > 0, ..Command::default() });
        let mut words: Vec<String> = Vec::new();
        // What is written for it, without the commands in its words.
        let mut pieces: Vec<Range<usize>> = Vec::new();
        let mut from = self.at;
        loop {
            self.blanks();
            let Some(byte) = self.peek(0) else { break };
            let next = self.peek(1);
            match byte {
                b'&' if next == Some(b'>') => self.redirected(own, &mut pieces, &mut from),
                b'\n' | b';' | b'&' | b'|' | b'(' | b')' => break,
                b'`' if self.ticks => break,
                b'#' => self.at = self.all[self.at..].find('\n').map_or(self.all.len(), |n| self.at + n),
                b'<' | b'>' => self.redirected(own, &mut pieces, &mut from),
                b'0'..=b'9' if self.all[self.at..].trim_start_matches(|c: char| c.is_ascii_digit()).starts_with(['<', '>']) => self.redirected(own, &mut pieces, &mut from),
                _ => {
                    let word = self.word(own, &mut pieces, &mut from);
                    if words.is_empty() && matches!(word.as_str(), "if" | "then" | "elif" | "else" | "while" | "until" | "do" | "!" | "{") {
                        if word == "do" {
                            self.loops += 1;
                            self.commands[own].again = true;
                        }
                        continue;
                    }
                    if words.is_empty() && word == "done" {
                        self.loops = self.loops.saturating_sub(1);
                        self.commands[own].again = self.loops > 0;
                    }
                    words.push(word);
                }
            }
        }
        pieces.push(from..self.at);
        let text = pieces.into_iter().map(|piece| &self.all[piece]).collect::<Vec<_>>().join(" ");
        let command = &mut self.commands[own];
        command.text.insert_str(0, &text);
        command.words = called(words);
        // What nothing here knows is passed by, never waited at.
        if self.at == from && self.peek(0).is_some_and(|byte| !b"\n;&|()`".contains(&byte)) {
            self.at += 1;
        }
    }

    /// Blanks, and where a line only goes on in the next.
    fn blanks(&mut self) {
        loop {
            match self.peek(0) {
                Some(b' ' | b'\t' | b'\r') => self.at += 1,
                Some(b'\\') if self.sees("\\\n") => self.at += 2,
                Some(b'\\') if self.sees("\\\r\n") => self.at += 3,
                _ => return,
            }
        }
    }

    /// One word of command `own`, without its quotes; the commands in it are
    /// read, and left out of what is written for that one.
    fn word(&mut self, own: usize, pieces: &mut Vec<Range<usize>>, from: &mut usize) -> String {
        let mut word = String::new();
        while let Some(byte) = self.peek(0) {
            match byte {
                b' ' | b'\t' | b'\r' | b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>' => break,
                b'`' if self.ticks => break,
                b'\\' if self.sees("\\\n") => self.at += 2,
                b'\\' => {
                    self.at += 1;
                    self.letter(&mut word);
                }
                b'\'' => {
                    self.at += 1;
                    let end = self.all[self.at..].find('\'').map_or(self.all.len(), |n| self.at + n);
                    word += &self.all[self.at..end];
                    self.at = (end + 1).min(self.all.len());
                }
                b'"' => {
                    self.at += 1;
                    while let Some(byte) = self.peek(0) {
                        match byte {
                            b'"' => {
                                self.at += 1;
                                break;
                            }
                            b'\\' if self.sees("\\\n") => self.at += 2,
                            b'\\' => {
                                // Only before these is it no letter of its own.
                                if !matches!(self.peek(1), Some(b'"' | b'\\' | b'$' | b'`')) {
                                    word.push('\\');
                                }
                                self.at += 1;
                                self.letter(&mut word);
                            }
                            b'$' | b'`' => self.put_in(own, &mut word, pieces, from),
                            _ => self.letter(&mut word),
                        }
                    }
                }
                b'$' if self.sees("$'") => {
                    self.at += 2;
                    while let Some(byte) = self.peek(0) {
                        self.at += usize::from(byte == b'\\');
                        if byte == b'\'' {
                            self.at += 1;
                            break;
                        }
                        self.letter(&mut word);
                    }
                }
                b'$' | b'`' => self.put_in(own, &mut word, pieces, from),
                _ => self.letter(&mut word),
            }
        }
        word
    }

    fn letter(&mut self, word: &mut String) {
        if let Some(letter) = self.all[self.at..].chars().next() {
            word.push(letter);
            self.at += letter.len_utf8();
        }
    }

    /// What a shell puts in a word's place: a command's output, a sum, or
    /// what a name stands for.
    fn put_in(&mut self, own: usize, word: &mut String, pieces: &mut Vec<Range<usize>>, from: &mut usize) {
        if self.sees("$((") {
            return self.arithmetic(3);
        }
        if self.sees("$[") || self.sees("${") {
            let close = if self.sees("$[") { ']' } else { '}' };
            let end = self.all[self.at..].find(close).map_or(self.all.len(), |n| self.at + n + 1);
            word.push_str(&self.all[self.at..end]);
            self.at = end;
            return;
        }
        let ticks = self.peek(0) == Some(b'`');
        if !ticks && !self.sees("$(") || self.deep >= DEEPEST {
            return self.letter(word);
        }
        pieces.push(*from..self.at);
        self.at += if ticks { 1 } else { 2 };
        let before = std::mem::replace(&mut self.ticks, ticks);
        self.deep += 1;
        self.lines(Some(if ticks { b'`' } else { b')' }), Some(own));
        self.deep -= 1;
        self.ticks = before;
        *from = self.at;
    }

    /// Past a sum, whose `<<` is no here-document; `open` is how long the
    /// signs are that begin it.
    fn arithmetic(&mut self, open: usize) {
        self.at += open;
        let mut deep = 2;
        while let Some(byte) = self.peek(0) {
            self.at += 1;
            match byte {
                b'(' => deep += 1,
                b')' => deep -= 1,
                _ => {}
            }
            if deep == 0 {
                return;
            }
        }
    }

    /// Where a command's output goes or its input comes from: none of its
    /// words. The lines that a here-document holds are taken in as the line
    /// ends.
    fn redirected(&mut self, own: usize, pieces: &mut Vec<Range<usize>>, from: &mut usize) {
        while self.peek(0).is_some_and(|byte| byte.is_ascii_digit()) {
            self.at += 1;
        }
        if self.sees("<<<") {
            self.at += 3;
        } else if self.sees("<<") {
            self.at += 2;
            let tabs = self.peek(0) == Some(b'-');
            self.at += usize::from(tabs);
            self.blanks();
            let end = self.word(own, pieces, from);
            if !end.is_empty() {
                self.given.push((own, end, tabs));
            }
            return;
        } else {
            while self.peek(0).is_some_and(|byte| b"<>&|".contains(&byte)) {
                self.at += 1;
            }
        }
        self.blanks();
        self.word(own, pieces, from);
    }

    /// The lines of the here-documents that the line before named, each to
    /// its own command.
    fn given(&mut self) {
        for (own, end, tabs) in std::mem::take(&mut self.given) {
            let from = self.at;
            let mut to = self.all.len();
            while self.at < self.all.len() {
                let begins = self.at;
                let line = self.all[begins..].split('\n').next().unwrap_or_default();
                self.at = (begins + line.len() + 1).min(self.all.len());
                let line = line.strip_suffix('\r').unwrap_or(line);
                if (if tabs { line.trim_start_matches('\t') } else { line }) == end {
                    to = begins;
                    break;
                }
            }
            let text = &mut self.commands[own].text;
            text.push('\n');
            text.push_str(&self.all[from..to]);
        }
    }
}

/// Programs that only run the command after them: those of their options that
/// take a word along, and how many words of their own come before it.
const BEFORE: [(&str, &[&str], usize); 12] = [
    ("env", &["-u", "-C", "-S"], 0),
    ("time", &["-f", "-o"], 0),
    ("timeout", &["-k", "-s"], 1),
    ("gtimeout", &["-k", "-s"], 1),
    ("nohup", &[], 0),
    ("nice", &["-n"], 0),
    ("sudo", &["-u", "-g", "-h", "-p", "-C"], 0),
    ("exec", &["-a"], 0),
    ("command", &[], 0),
    ("builtin", &[], 0),
    ("caffeinate", &["-t", "-w"], 0),
    ("stdbuf", &["-i", "-o", "-e"], 0),
];

/// What a command is called with, without what only stands before it.
fn called(mut words: Vec<String>) -> Vec<String> {
    let sets = |word: &str| word.split_once('=').is_some_and(|(name, _)| !name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let mut at = 0;
    while let Some(word) = words.get(at) {
        if sets(word) {
            at += 1;
            continue;
        }
        let Some((_, with, own)) = BEFORE.iter().find(|(name, ..)| name == word) else { break };
        at += 1;
        while let Some(option) = words.get(at).filter(|word| word.starts_with('-')) {
            at += if with.contains(&option.as_str()) { 2 } else { 1 };
        }
        at += own;
    }
    words.drain(..at.min(words.len()));
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(script: &str) -> Vec<String> {
        commands(script).iter().map(|one| format!("{}{}{}", one.within.map_or(String::new(), |of| format!("{of}> ")), if one.again { "↻ " } else { "" }, one.words.join("·"))).collect()
    }

    #[test]
    fn the_commands_of_a_script_are_read_and_never_what_is_text() {
        for (script, want) in [
            ("ls -la", &["ls·-la"][..]),
            ("cd web && FAST=1 cargo test 2>&1 | tail -5; echo 'a && b'", &["cd·web", "cargo·test", "tail·-5", "echo·a && b"]),
            ("env -i A=b timeout -k 5 60 make all >out.txt", &["make·all"]),
            ("# gh pr create\necho \\; gh # not this", &["", "echo·;·gh"]),
            ("if true; then git push; else echo no; fi", &["true", "git·push", "echo·no", "fi"]),
            ("for b in a b; do git push origin $b; done; ls", &["for·b·in·a·b", "↻ git·push·origin·$b", "done", "ls"]),
            ("(cd web && ls) && x=$(date +%s)", &["cd·web", "ls", "", "2> date·+%s"]),
            ("git commit -m \"$(cat <<'EOF'\nOne; two\nEOF\n)\" && git push", &["git·commit·-m·", "0> cat", "git·push"]),
            ("bash -lc 'cd web && gh pr list'", &["bash·-lc·cd web && gh pr list", "0> cd·web", "0> gh·pr·list"]),
            ("echo $((1 << 3)) ${A:-b c} `date`; ls", &["echo··${A:-b c}·", "0> date", "ls"]),
            ("git \\\n  push", &["git·push"]),
            ("printf \"a\\\"b\\n\" $'c\\'d' &> x", &["printf·a\"b\\n·c'd"]),
            ("echo merhaba dünya > çıktı.txt && ls", &["echo·merhaba·dünya", "ls"]),
        ] {
            assert_eq!(read(script), want, "{script}");
        }
    }

    #[test]
    fn what_is_written_for_a_command_is_its_own_with_the_lines_it_is_given() {
        let all = commands("cat <<A - <<-B | wc -l # end\none\nA\n\ttwo\n\tB\necho \"3 $(echo 4) 5\"");
        assert_eq!(all[0].text, "cat <<A - <<-B \none\n\n\ttwo\n");
        assert_eq!((all[1].text.as_str(), all[2].text.as_str(), all[3].text.as_str()), ("wc -l # end", "echo \"3   5\"", "echo 4"));
    }

    #[test]
    fn no_script_is_too_odd_to_be_read_to_its_end() {
        for script in ["", "\"", "'", "`", "$(", "$((", "((", "<<", "<<EOF", "cat <<EOF\n", "cat <<EOF\nEO", "a <", "&", "&>", "1>", "\\", "echo \\", ")", "a)b", "}", "${", "$[", "$'", "$'\\", "\"\\", "\"$(", "\"`", "é`ü$(ş"] {
            commands(script);
        }
        commands(&"$(".repeat(5_000));
        commands(&"(".repeat(5_000));
        commands(&"\"$(a ".repeat(5_000));
        let many = "gh pr view 1 && ".repeat(10_000);
        let begun = std::time::Instant::now();
        assert_eq!(commands(&many).len(), 10_000);
        assert!(begun.elapsed().as_millis() < 500, "{:?}", begun.elapsed());
    }
}
