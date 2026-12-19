//! Lex just the visible row. Keep byte boundaries and the original
//! source, including whitespace, so selections follow what's drawn.
use crate::app::theme::{Rgb, Theme};
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::app) enum Tone {
    Plain,
    Comment,
    Value,
    Keyword,
    Number,
    Type,
}
impl Tone {
    pub fn ink(self, t: &Theme) -> Rgb {
        let pair = match self {
            Self::Comment => return t.chrome.secondary,
            Self::Plain => return t.chrome.label,
            Self::Value => ([27, 112, 75], [145, 212, 166]),
            Self::Keyword => ([139, 57, 146], [215, 161, 237]),
            Self::Number => ([172, 76, 15], [239, 182, 121]),
            Self::Type => ([30, 87, 164], [133, 190, 243]),
        };
        if t.is_dark() { pair.1 } else { pair.0 }
    }
}
#[derive(Clone, Copy)]
pub(in crate::app) enum Language {
    Plain,
    Hash,
    Slash,
    Data,
    Markdown,
}
pub(in crate::app) fn language(path: &str) -> Language {
    use Language::*;
    match path
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "rs" | "ts" | "tsx" | "js" | "jsx" | "go" | "c" | "cc" | "h" | "hpp" | "swift" | "m"
        | "mm" | "java" | "kt" | "kts" | "cpp" | "cs" | "php" | "dart" | "css" | "scala"
        | "zig" | "vue" | "svelte" | "mjs" | "cjs" => Slash,
        "sh" | "yaml" | "yml" | "py" | "rb" | "toml" | "pl" | "r" | "bash" | "zsh" | "makefile"
        | "dockerfile" | "env" => Hash,
        "md" | "markdown" | "mdx" => Markdown,
        "html" | "xml" | "json" | "jsonc" | "sql" | "plist" => Data,
        _ => Plain,
    }
}
fn word(token: &str) -> Tone {
    use Tone::*;
    match token {
        "fn" | "def" | "func" | "function" | "struct" | "const" | "var" | "private" | "public"
        | "pub" | "return" | "let" | "in" | "if" | "else" | "guard" | "enum" | "import"
        | "type" | "export" | "from" | "true" | "false" | "trueValue" | "class" | "as"
        | "match" | "switch" | "case" | "break" | "try" | "val" | "fun" | "use" | "impl"
        | "async" | "await" | "for" | "while" | "null" | "none" | "nil" | "self" | "super"
        | "mod" | "mut" | "this" | "new" | "static" | "do" | "interface" | "extends" | "throw"
        | "yield" | "with" | "pass" | "catch" | "default" | "where" | "trait" | "move"
        | "override" | "protected" | "final" | "internal" | "package" | "select" | "SELECT"
        | "FROM" | "WHERE" => Keyword,
        _ if token.as_bytes()[0].is_ascii_digit() => Number,
        _ if token.as_bytes()[0].is_ascii_uppercase() => Type,
        _ => Plain,
    }
}
pub(in crate::app) fn lex(lang: Language, s: &str) -> Vec<(Range<usize>, Tone)> {
    use Tone::*;
    if matches!(lang, Language::Plain) {
        return vec![(0..s.len(), Plain)];
    }
    if matches!(lang, Language::Markdown) && s.starts_with("#") {
        return vec![(0..s.len(), Type)];
    }
    let mut chunks: Vec<(Range<usize>, Tone)> = vec![];
    let mut i = 0;
    while i < s.len() {
        let start = i;
        let rest = &s[i..];
        let c = rest.chars().next().unwrap();
        i += c.len_utf8();
        let tone = if matches!(lang, Language::Hash) && c == '#'
            || matches!(lang, Language::Slash) && (rest.starts_with("//") || rest.starts_with("/*"))
            || matches!(lang, Language::Data) && rest.starts_with("--")
        {
            i = s.len();
            Comment
        } else if matches!(c, '\'' | '"' | '\u{0060}') {
            let mut escaped = false;
            for next in s[i..].chars() {
                i += next.len_utf8();
                if next == c && !escaped {
                    break;
                }
                escaped = next == '\\' && !escaped;
            }
            Value
        } else if c.is_alphanumeric() || c == '_' {
            for next in s[i..].chars() {
                if !next.is_alphanumeric() && next != '_' {
                    break;
                }
                i += next.len_utf8()
            }
            word(&s[start..i])
        } else {
            Plain
        };
        if let Some((last, t)) = chunks.last_mut()
            && *t == tone
        {
            last.end = i
        } else {
            chunks.push((start..i, tone))
        }
    }
    chunks
}

/// The editor and the review use the same monospaced runs. Only
/// visible source rows are lexed, including escaped control characters.
pub(in crate::app) fn draw(
    p:&mut crate::app::card::Paint<'_, '_>,
    theme:&Theme,
    room:crate::app::sidebar::Rect,
    text:&str,
    lang:Language,
) {
    draw_row(p, theme, room, text, 0, lang)
}

/// As `draw`, for what of `text` is from its byte `from`: `text` is the
/// line up to the end of a row that starts there, so that a row a comment
/// or a string goes on into has its colour.
pub(in crate::app) fn draw_row(
    p:&mut crate::app::card::Paint<'_, '_>,
    theme:&Theme,
    room:crate::app::sidebar::Rect,
    text:&str,
    from:usize,
    lang:Language,
) {
    use crate::app::{glyphs::Style,renderer::Align,sidebar::Rect,text_field::{visible,measure}};
    let end = room.x+room.width;
    let mut x = room.x;
    let line=visible(text);
    // Each character is made visible alone: what is before the row is the
    // start of the line made visible.
    let skip = text.get(..from).map_or(0, |before| visible(before).len());
    let cell = if line.is_ascii() {measure("0000000000000000",p.scale) as f64 / 16.}else{0.};
    for (span,tone) in lex(lang,&line) {
        if span.end <= skip {continue;}
        if x>=end {break;}
        let span = span.start.max(skip)..span.end;
        let token=&line[span.clone()];
        if !token.trim().is_empty() {
            p.text(Rect { x, width: end - x + p.px(48.), ..room },token,Style::Diff, Align::Start, tone.ink(theme));
        }
        x=room.x+if cell>0. { ((span.end - skip) as f64*cell).round() as i32 } else {measure(&line[skip..span.end],p.scale)};
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn color_never_drops_source() {
        let s = "let renk: Renk = \"a\\\"//😄\" // Açıklama";
        let spans = lex(language("input.swift"), s);
        assert_eq!(
            spans.iter().map(|(r, _)| &s[r.clone()]).collect::<String>(),
            s
        );
        assert_eq!(spans.first().unwrap().1, Tone::Keyword);
        assert_eq!(&s[spans.last().unwrap().0.clone()], "// Açıklama");
        assert_eq!(spans.last().unwrap().1, Tone::Comment);
    }
}
