//! A conversation as a page: one file that reads well in any browser, wide and
//! narrow, light and dark. There is no script in it and it asks for nothing:
//! its pictures are in it, and what it says of itself lets nothing else in. So
//! it may be opened by whoever gets it, whatever an agent wrote.

use super::{Clock, DEEP, Part, Told};
use crate::app::files::syntax::{self, Language, Tone};
use crate::app::talk::markdown::{self, Align, Block, Flags, Span};
use crate::app::talk::{footnotes, text};
use crate::chat::diff;
use crate::chat::js::J;
use crate::chat::{beside, brief, show};
use std::fmt::Write;

/// The most that goes in of what commands printed and changes changed, and of
/// pictures: past it a step is told in its line alone, and a picture by its
/// name. A page is opened on phones, too.
const WORDS: usize = 12 << 20;
const PICTURES: usize = 12 << 20;

const HEAD: &str = r#"<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="referrer" content="no-referrer">
<meta name="color-scheme" content="light dark">"#;

const STYLE: &str = r#":root{color-scheme:light dark;--back:#fff;--words:#1d1d1f;--dim:#65656b;--line:#dedee3;--tile:#f4f4f6;--asked:#e9effc;--link:#1f5fd0;--add:#e3f5e9;--took:#fce9e9;--value:#1b704b;--keyword:#8b3992;--number:#ac4c0f;--type:#1e57a4;--mark:#ffec99}
@media (prefers-color-scheme:dark){:root{--back:#1b1b1d;--words:#ececf0;--dim:#a2a2aa;--line:#3b3b40;--tile:#27272b;--asked:#26324b;--link:#86b2ff;--add:#17372a;--took:#472325;--value:#91d4a6;--keyword:#d7a1ed;--number:#efb679;--type:#85bef3;--mark:#6b5c12}}
*{box-sizing:border-box}
html{-webkit-text-size-adjust:100%}
body{margin:0 auto;max-width:47rem;padding:2rem 1rem 5rem;background:var(--back);color:var(--words);font:1rem/1.55 -apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,"Segoe UI",Roboto,"Noto Sans",sans-serif;overflow-wrap:anywhere}
h1{font-size:1.5rem;line-height:1.25;margin:0 0 .25rem}
h2{font-size:.8125rem;font-weight:600;margin:2rem 0 .5rem}
h3,h4,h5,h6{line-height:1.3;margin:1.5rem 0 .5rem}
h3{font-size:1.25rem}h4{font-size:1.125rem}h5,h6{font-size:1rem}
h2 time,.dim,figcaption{color:var(--dim);font-weight:400}
.dim,figcaption{font-size:.8125rem}
header{padding-bottom:1rem;border-bottom:1px solid var(--line)}
header p{margin:0}
p,ul,ol,pre,blockquote,table,figure{margin:0 0 .75rem}
ul,ol{padding-left:1.5rem}
li>p:last-child,li>ul,li>ol{margin-bottom:0}
li.box{list-style:none;margin-left:-1.4rem}
a{color:var(--link)}
hr{border:0;border-top:1px solid var(--line);margin:1.5rem 0}
.asked{background:var(--asked);border-radius:.875rem;padding:.75rem 1rem;width:fit-content;max-width:100%}
.asked>:last-child,blockquote>:last-child,.inside>:last-child{margin-bottom:0}
code,pre{font-family:ui-monospace,"SF Mono",SFMono-Regular,Menlo,"JetBrains Mono","Roboto Mono","DejaVu Sans Mono",monospace;font-size:.8125rem}
code{background:var(--tile);border-radius:.25rem;padding:.1rem .3rem}
pre{background:var(--tile);border-radius:.5rem;padding:.75rem;overflow-x:auto;overflow-wrap:normal;line-height:1.45}
pre code{background:none;padding:0}
figure pre{margin-top:.25rem}
.wide{overflow-x:auto;margin:0 0 .75rem}
.wide table{margin:0;overflow-wrap:normal}
table{border-collapse:collapse;font-size:.9375rem}
th,td{border-bottom:1px solid var(--line);padding:.35rem .75rem .35rem 0;text-align:left;vertical-align:top;min-width:4rem}
blockquote{border-left:3px solid var(--line);padding-left:.875rem;color:var(--dim)}
.remark{color:inherit}
.remark>.dim{font-weight:600;margin:0}
mark{background:var(--mark);color:inherit}
img{display:block;max-width:100%;max-height:32rem;height:auto;border-radius:.5rem}
details{margin:0 0 .75rem}
summary{cursor:pointer;color:var(--dim);font-size:.875rem;border-radius:.25rem}
summary:focus-visible,a:focus-visible{outline:2px solid var(--link);outline-offset:2px}
.done>.inside{border-left:1px solid var(--line);margin:.5rem 0 0 .3rem;padding-left:.9rem}
.done .inside{font-size:.9375rem}
.step{color:var(--dim);font-size:.875rem;margin:0 0 .375rem}
.step>.inside{color:var(--words);margin-top:.375rem}
.diff{padding:.5rem 0}
.diff>span{display:block;padding:0 .75rem;min-width:max-content}
.diff>span::before{content:attr(data-n);display:inline-block;width:2.75rem;margin-right:.5rem;text-align:right;color:var(--dim)}
.diff>.a{background:var(--add)}.diff>.t{background:var(--took)}
.c{color:var(--dim)}.v{color:var(--value)}.k{color:var(--keyword)}.n{color:var(--number)}.y{color:var(--type)}
@media print{body{max-width:none;padding:0}pre{white-space:pre-wrap;overflow-wrap:anywhere}}"#;

pub(super) fn page(told: &Told) -> String {
    let mut page = Page { told, out: String::new(), words: WORDS, pictures: PICTURES, notes: 0, short: false };
    page.all();
    let title = escaped(&told.title);
    let short = if page.short { "<p class=\"dim\">Of the later steps only what they were is told: there is too much of what they printed and changed for one page.</p>\n" } else { "" };
    format!(
        "<!doctype html>\n<html>\n<head>\n<meta charset=\"utf-8\">\n{HEAD}\n<title>{title}</title>\n<style>\n{STYLE}\n</style>\n</head>\n<body>\n<header>\n<h1 dir=\"auto\">{title}</h1>\n<p class=\"dim\">{}</p>\n</header>\n<main>\n{}{short}</main>\n</body>\n</html>\n",
        escaped(&told.about()),
        page.out
    )
}

/// Words as the page has them, in it and between quotes.
fn escaped(text: &str) -> String {
    let mut all = String::with_capacity(text.len() + text.len() / 16);
    for c in text.chars() {
        match c {
            '&' => all.push_str("&amp;"),
            '"' => all.push_str("&quot;"),
            '<' => all.push_str("&lt;"),
            '>' => all.push_str("&gt;"),
            c => all.push(c),
        }
    }
    all
}

struct Page<'a> {
    told: &'a Told<'a>,
    out: String,
    /// How much more goes in.
    words: usize,
    pictures: usize,
    /// How many answers have notes under them so far: a name of one is no
    /// other's.
    notes: usize,
    /// Something of a step was left out for want of room.
    short: bool,
}

impl Page<'_> {
    fn all(&mut self) {
        let told = self.told;
        let mut clock = Clock::default();
        // Whether the agent's head stands over what comes.
        let mut speaks = false;
        for part in &told.parts {
            let first = match part {
                Part::Said(item) if matches!(item.str("kind"), Some("text" | "ask")) => Some(*item),
                Part::Done(items, _) => items.first().copied(),
                _ => None,
            };
            if let Some(first) = first.filter(|_| !speaks) {
                self.head(told.agent(), clock.at(first));
                speaks = true;
            }
            match part {
                Part::Said(item) if item.str("kind") == Some("user") => {
                    self.head(&told.writer(item), clock.at(item));
                    self.asked(item);
                    speaks = false;
                }
                Part::Said(item) => self.said(item),
                Part::Done(items, turn) => {
                    let _ = write!(self.out, "<details class=\"done\"><summary>{}</summary>\n<div class=\"inside\">\n", escaped(&Told::folded(items, *turn)));
                    items.iter().for_each(|item| self.done(item, 0));
                    self.out.push_str("</div>\n</details>\n");
                }
                Part::Ended(turn) => {
                    if let Some(came) = told.came_to(turn) {
                        self.aside(&came);
                    }
                }
            }
        }
    }

    fn head(&mut self, who: &str, when: Option<String>) {
        let when = when.map(|when| format!(" <time>{}</time>", escaped(&when))).unwrap_or_default();
        let _ = writeln!(self.out, "<h2>{}{when}</h2>", escaped(who));
    }

    fn aside(&mut self, words: &str) {
        let _ = writeln!(self.out, "<p class=\"dim\" dir=\"auto\">{}</p>", escaped(words));
    }

    /// A message with its pictures and the names of its other files.
    fn asked(&mut self, item: &J) {
        let words = self.told.plain(item.str("text").unwrap_or_default());
        if !words.trim().is_empty() {
            self.out.push_str("<div class=\"asked\" dir=\"auto\">\n");
            self.blocks(&markdown::typed(&words, 0));
            self.out.push_str("</div>\n");
        }
        self.files(item, item.arr("files").iter());
        if item.str("state") == Some("failed") {
            self.aside("Not sent.");
        }
    }

    /// What else is in sight.
    fn said(&mut self, item: &J) {
        match item.str("kind").unwrap_or_default() {
            "text" => {
                self.answer(item);
                self.shown(item);
            }
            "ask" => {
                let title = if item.str("of") == Some("choose") { "Asked and answered".to_owned() } else { self.told.plain(&show::asked(item)) };
                self.aside(&title);
                self.out.push_str("<div class=\"asked\" dir=\"auto\">\n");
                self.blocks(&markdown::typed(&self.told.plain(&brief::decided(item).join("\n")), 0));
                self.out.push_str("</div>\n");
                self.files(item, beside::files(item).into_iter());
            }
            "step" => self.step(item, 0),
            _ => self.aside(&self.told.plain(item.str("text").unwrap_or_default())),
        }
    }

    fn answer(&mut self, item: &J) {
        let words = self.told.answer(item);
        self.out.push_str("<div dir=\"auto\">\n");
        self.blocks(&markdown::parse(&words, false));
        self.out.push_str("</div>\n");
        self.notes += 1;
    }

    /// The files that went with `item`: those that are pictures as such, all
    /// others by their names.
    fn files<'j>(&mut self, item: &J, files: impl Iterator<Item = &'j J>) {
        let mut names = Vec::new();
        for (n, file) in files.enumerate() {
            let name = self.told.plain(file.str("name").unwrap_or("A file"));
            if file.num("w").is_none() || !self.picture(item, n, file, &name) {
                names.push(name);
            }
        }
        if !names.is_empty() {
            self.aside(&format!("Attached: {}", names.join(", ")));
        }
    }

    /// The pictures an answer or a step shows.
    fn shown(&mut self, item: &J) {
        let mut names = Vec::new();
        for (n, picture) in item.arr("pictures").iter().enumerate().filter(|(_, picture)| picture.num("w").is_some()) {
            let name = picture.str("file").and_then(|path| path.rsplit('/').next()).unwrap_or("A picture").to_owned();
            if !self.picture(item, n, picture, &name) {
                names.push(name);
            }
        }
        if !names.is_empty() {
            self.aside(&format!("Not in this page: {}", names.join(", ")));
        }
    }

    /// Picture `n` of `item`, where there is room for it and it is still there.
    fn picture(&mut self, item: &J, n: usize, told: &J, name: &str) -> bool {
        if told.num("bytes").is_some_and(|bytes| bytes > self.pictures as f64) {
            return false;
        }
        let id = item.str("id").unwrap_or_default();
        let Some((bytes, facts)) = self.told.whole.pictures.all(id, n, told.str("path")).filter(|(bytes, _)| bytes.len() <= self.pictures) else { return false };
        self.pictures -= bytes.len();
        let _ = writeln!(self.out, "<p><img alt=\"{}\" width=\"{}\" height=\"{}\" src=\"data:{};base64,{}\"></p>", escaped(name), facts.width, facts.height, facts.kind, crate::resume::encoded(&bytes));
        true
    }

    /// One thing of what is folded.
    fn done(&mut self, item: &J, depth: usize) {
        let words = |told: &Told| told.plain(item.str("text").unwrap_or_default());
        match item.str("kind").unwrap_or_default() {
            "step" => self.step(item, depth),
            "text" => {
                self.answer(item);
                self.shown(item);
            }
            "thought" if self.told.thoughts => {
                self.aside("Thought");
                let words = words(self.told);
                self.out.push_str("<blockquote dir=\"auto\">\n");
                self.blocks(&markdown::parse(&words, false));
                self.out.push_str("</blockquote>\n");
                self.notes += 1;
            }
            "plan" => {
                self.out.push_str("<ul>\n");
                for step in item.arr("steps") {
                    let done = if step.str("state") == Some("done") { " checked" } else { "" };
                    let _ = writeln!(self.out, "<li class=\"box\"><input type=\"checkbox\" disabled{done}> {}</li>", escaped(&self.told.plain(step.str("text").unwrap_or_default())));
                }
                self.out.push_str("</ul>\n");
            }
            "ask" => self.aside(&self.told.plain(&show::asked(item))),
            "note" | "user" => self.aside(&words(self.told)),
            _ => {}
        }
    }

    /// Whether so much more of what a step printed or changed goes in.
    fn takes(&mut self, more: usize) -> bool {
        let takes = more <= self.words;
        self.words = self.words.saturating_sub(more);
        self.short |= !takes;
        takes
    }

    /// A step in its line, and behind that all there is to see of it.
    fn step(&mut self, item: &J, depth: usize) {
        let line = escaped(&self.told.step(item));
        let before = self.out.len();
        let _ = write!(self.out, "<details class=\"step\"><summary dir=\"auto\">{line}</summary>\n<div class=\"inside\">\n");
        let begun = self.out.len();
        self.within(item, depth);
        if self.out.len() > begun {
            self.out.push_str("</div>\n</details>\n");
            return;
        }
        // There is nothing to open.
        self.out.truncate(before);
        let _ = writeln!(self.out, "<p class=\"step\" dir=\"auto\">{line}</p>");
    }

    fn within(&mut self, item: &J, depth: usize) {
        let told = self.told;
        let what = told.plain(item.str("what").unwrap_or_default());
        // A command that its line does not say, or not whole.
        if item.str("verb") == Some("run") && !told.step(item).contains(&what) && self.takes(what.len()) {
            self.code("sh", &what, "");
        }
        if let Some(diff) = item.str("diff").filter(|diff| !diff.trim().is_empty()).map(|diff| told.plain(diff)).filter(|diff| self.takes(diff.len())) {
            self.change(&diff, &what);
        }
        let inside = item.str("id").and_then(|id| told.inside.get(id)).filter(|_| depth < DEEP);
        for item in inside.into_iter().flatten() {
            self.done(item, depth + 1);
        }
        // What a sub-agent came back with is the last of what it said.
        let printed = told.printed(item).filter(|_| inside.is_none() || item.str("verb") != Some("agent"));
        if let Some((printed, left)) = printed.filter(|(printed, _)| self.takes(printed.len())) {
            if item.str("verb") == Some("agent") {
                self.out.push_str("<div dir=\"auto\">\n");
                self.blocks(&markdown::parse(&printed, false));
                self.out.push_str("</div>\n");
                self.notes += 1;
            } else {
                if left > 0 {
                    self.aside(&format!("The end of it: {} before this", size(left)));
                }
                let _ = writeln!(self.out, "<pre>{}</pre>", escaped(&printed));
            }
        }
        self.shown(item);
    }

    /// A change, line by line, with the number of each and the colours of its
    /// language; the file is named where it is another than `path`.
    fn change(&mut self, text: &str, path: &str) {
        let mut language = syntax::language(path);
        self.out.push_str("<pre class=\"diff\">");
        for line in diff::read(text) {
            match line {
                diff::Line::File(name, gone) => {
                    language = syntax::language(name);
                    if name != path || gone {
                        let _ = write!(self.out, "<span class=\"c\">{}{}</span>", escaped(name), if gone { " (deleted)" } else { "" });
                    }
                }
                diff::Line::Place(place) => {
                    let _ = write!(self.out, "<span class=\"c\">{}</span>", escaped(place));
                }
                diff::Line::Of(sign, number, text) => {
                    let class = match sign {
                        '+' => " class=\"a\"",
                        '-' => " class=\"t\"",
                        _ => "",
                    };
                    let _ = write!(self.out, "<span{class} data-n=\"{number}\">{sign}");
                    self.lexed(language, text);
                    self.out.push_str("</span>");
                }
            }
        }
        self.out.push_str("</pre>\n");
    }

    /// A line of code in the colours of its language.
    fn lexed(&mut self, language: Language, line: &str) {
        for (range, tone) in syntax::lex(language, line) {
            let words = escaped(line.get(range).unwrap_or_default());
            let class = match tone {
                Tone::Plain => {
                    self.out.push_str(&words);
                    continue;
                }
                Tone::Comment => "c",
                Tone::Value => "v",
                Tone::Keyword => "k",
                Tone::Number => "n",
                Tone::Type => "y",
            };
            let _ = write!(self.out, "<span class=\"{class}\">{words}</span>");
        }
    }

    /// Code under the name of its file, or of its language.
    fn code(&mut self, lang: &str, code: &str, name: &str) {
        let called = if name.is_empty() && !lang.is_empty() { text::language_name(lang) } else { name.to_owned() };
        self.out.push_str("<figure>");
        if !called.is_empty() {
            let _ = write!(self.out, "<figcaption>{}</figcaption>", escaped(&called));
        }
        if matches!(lang.to_ascii_lowercase().as_str(), "diff" | "patch") {
            self.change(code, "");
        } else {
            let language = syntax::language(&if lang.is_empty() { name.to_owned() } else { format!("x.{}", text::extension(lang)) });
            self.out.push_str("<pre><code>");
            for (n, line) in code.split('\n').enumerate() {
                if n > 0 {
                    self.out.push('\n');
                }
                self.lexed(language, line);
            }
            self.out.push_str("</code></pre>");
        }
        self.out.push_str("</figure>\n");
    }

    fn blocks(&mut self, blocks: &[Block]) {
        for block in blocks {
            self.block(block);
        }
    }

    fn block(&mut self, block: &Block) {
        match block {
            Block::Paragraph(spans) => {
                self.out.push_str("<p>");
                self.spans(spans);
                self.out.push_str("</p>\n");
            }
            // The page's own heads stand over those of an answer.
            Block::Heading(level, spans) => {
                let level = (*level + 2).min(6);
                let _ = write!(self.out, "<h{level}>");
                self.spans(spans);
                let _ = writeln!(self.out, "</h{level}>");
            }
            Block::Code { lang, text, name, .. } => self.code(lang, text, name),
            Block::Formula { text, .. } => {
                let _ = writeln!(self.out, "<pre>{}</pre>", escaped(text));
            }
            Block::Quote(blocks) => {
                self.out.push_str("<blockquote>\n");
                self.blocks(blocks);
                self.out.push_str("</blockquote>\n");
            }
            Block::Callout { kind, blocks } => {
                let _ = writeln!(self.out, "<blockquote class=\"remark\"><p class=\"dim\">{}</p>", kind.word());
                self.blocks(blocks);
                self.out.push_str("</blockquote>\n");
            }
            Block::Folded { title, blocks, open, .. } => {
                let _ = write!(self.out, "<details{}><summary>", if *open { " open" } else { "" });
                if title.is_empty() { self.out.push_str("Details") } else { self.spans(title) }
                self.out.push_str("</summary>\n");
                self.blocks(blocks);
                self.out.push_str("</details>\n");
            }
            Block::List { ordered, start, items } => {
                let (tag, first) = if *ordered { ("ol", if *start == 1 { String::new() } else { format!(" start=\"{start}\"") }) } else { ("ul", String::new()) };
                let _ = writeln!(self.out, "<{tag}{first}>");
                for item in items {
                    // As a person numbered them, who may have answered so.
                    let number = item.mark.trim_end_matches(['.', ')']).parse::<u32>().ok().filter(|_| *ordered).map(|number| format!(" value=\"{number}\"")).unwrap_or_default();
                    match item.check {
                        Some(ticked) => {
                            let _ = write!(self.out, "<li class=\"box\"><input type=\"checkbox\" disabled{}> ", if ticked { " checked" } else { "" });
                        }
                        None => {
                            let _ = write!(self.out, "<li{number}>");
                        }
                    }
                    // One line of a list is no paragraph of its own.
                    match item.blocks.split_first() {
                        Some((Block::Paragraph(spans), rest)) if rest.iter().all(|block| matches!(block, Block::List { .. })) => {
                            self.spans(spans);
                            self.blocks(rest);
                        }
                        _ => self.blocks(&item.blocks),
                    }
                    self.out.push_str("</li>\n");
                }
                let _ = writeln!(self.out, "</{tag}>");
            }
            Block::Notes(notes) => {
                self.out.push_str("<hr>\n<ol class=\"dim\">\n");
                for note in notes {
                    let id = self.note(&note.name);
                    let _ = write!(self.out, "<li id=\"{id}\">");
                    self.blocks(&note.blocks);
                    self.out.push_str("</li>\n");
                }
                self.out.push_str("</ol>\n");
            }
            Block::Rule => self.out.push_str("<hr>\n"),
            Block::Table { align, head, rows } => {
                let side = |column: usize| match align.get(column) {
                    Some(Align::Center) => " style=\"text-align:center\"",
                    Some(Align::Right) => " style=\"text-align:right\"",
                    _ => "",
                };
                self.out.push_str("<div class=\"wide\"><table>\n");
                for (tag, row) in std::iter::once(("th", head)).filter(|(_, head)| !head.is_empty()).chain(rows.iter().map(|row| ("td", row))) {
                    self.out.push_str("<tr>");
                    for (column, cell) in row.iter().enumerate() {
                        let _ = write!(self.out, "<{tag}{}>", side(column));
                        self.spans(cell);
                        let _ = write!(self.out, "</{tag}>");
                    }
                    self.out.push_str("</tr>\n");
                }
                self.out.push_str("</table></div>\n");
            }
            // It is named in the words (`Told::answer`), and pictures stand
            // under them.
            Block::Page(_) | Block::Pictures(_) => {}
        }
    }

    /// What a note is known by in this page.
    fn note(&self, name: &str) -> String {
        format!("note-{}-{}", self.notes, escaped(name))
    }

    fn spans(&mut self, spans: &[Span]) {
        static TAGS: [(Flags, &str); 11] = [
            (markdown::NOTE, "sup"),
            (markdown::BOLD, "strong"),
            (markdown::ITALIC, "em"),
            (markdown::STRIKE, "s"),
            (markdown::UNDER, "u"),
            (markdown::SUB, "sub"),
            (markdown::SUP, "sup"),
            (markdown::MARK, "mark"),
            (markdown::SMALL, "small"),
            (markdown::CODE, "code"),
            (markdown::FORMULA, "code"),
        ];
        for span in spans {
            let style = span.style;
            let tags = || TAGS.iter().filter(move |(flag, _)| style & flag != 0);
            // Only what leads out of this computer leads anywhere for whoever
            // reads this.
            let link = match span.link.as_deref() {
                Some(link) if ["https://", "http://", "mailto:"].iter().any(|scheme| link.to_ascii_lowercase().starts_with(scheme)) => Some(format!("<a href=\"{}\" target=\"_blank\" rel=\"noopener noreferrer\">", escaped(link))),
                Some(link) => link.strip_prefix(footnotes::TO).map(|name| format!("<a href=\"#{}\">", self.note(name))),
                None => None,
            };
            if let Some(link) = &link {
                self.out.push_str(link);
            }
            tags().for_each(|(_, tag)| {
                let _ = write!(self.out, "<{tag}>");
            });
            self.out.push_str(&escaped(&span.text).replace('\n', "<br>"));
            tags().rev().for_each(|(_, tag)| {
                let _ = write!(self.out, "</{tag}>");
            });
            if link.is_some() {
                self.out.push_str("</a>");
            }
        }
    }
}

/// "812 bytes", "12 KB", "1.2 MB".
fn size(bytes: usize) -> String {
    match bytes {
        0..1024 => format!("{bytes} bytes"),
        1024..1_048_576 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}
