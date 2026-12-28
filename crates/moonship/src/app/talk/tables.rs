//! A table of an answer in the forms it is copied in: as it was written, as
//! values for a file or a spreadsheet, as a table for a mail or a document,
//! as text whose columns stand under each other for a chat app, and as a
//! picture of how it stands in the chat.

use super::drawn::List;
use super::markdown::{Align, Block, Span};
use super::rich::{self, Copied};
use super::text::{self, CODE_PAD, Deco, Ink, Laid};
use crate::app::{
    glyphs::{Size, Style},
    theme::{Rgb, Theme},
};

/// A table as it was read, and how wide its text is.
#[derive(Debug, Clone, PartialEq)]
pub struct Table {
    align: Vec<Align>,
    head: Vec<Vec<Span>>,
    rows: Vec<Vec<Vec<Span>>>,
    room: f64,
    /// As it was written, or would be; it alone among what a pointer can be
    /// over the copying of.
    pub markdown: String,
}

impl Table {
    pub fn new(align: &[Align], head: &[Vec<Span>], rows: &[Vec<Vec<Span>>], room: f64) -> Table {
        let mut table = Table { align: align.to_vec(), head: head.to_vec(), rows: rows.to_vec(), room, markdown: String::new() };
        table.markdown = table.as_markdown();
        table
    }

    /// The words of each cell, its head first, every row as long as the
    /// longest.
    fn words(&self) -> Vec<Vec<String>> {
        let columns = self.head.len().max(self.rows.iter().map(Vec::len).max().unwrap_or(0)).max(1);
        let words = |cells: &[Vec<Span>], c: usize| cells.get(c).map(|cell| cell.iter().map(|s| s.text.as_str()).collect::<String>()).unwrap_or_default();
        std::iter::once(&self.head).chain(&self.rows).map(|cells| (0..columns).map(|c| words(cells, c)).collect()).collect()
    }

    fn as_markdown(&self) -> String {
        let mut out = String::new();
        for (k, row) in self.words().iter().enumerate() {
            let cells: Vec<String> = row.iter().map(|w| w.replace('|', "\\|").replace('\n', "<br>")).collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
            if k == 0 {
                let marks: Vec<&str> = (0..row.len())
                    .map(|c| match self.align.get(c) {
                        Some(Align::Left) => ":---",
                        Some(Align::Center) => ":---:",
                        Some(Align::Right) => "---:",
                        _ => "---",
                    })
                    .collect();
                out.push_str(&format!("| {} |\n", marks.join(" | ")));
            }
        }
        out
    }

    pub fn csv(&self) -> String {
        let quoted = |w: &String| if w.contains([',', '"', '\n', '\r']) { format!("\"{}\"", w.replace('"', "\"\"")) } else { w.clone() };
        self.words().iter().map(|row| row.iter().map(quoted).collect::<Vec<_>>().join(",") + "\r\n").collect()
    }

    /// Its cells with a tab between them.
    pub fn tabs(&self) -> String {
        self.words().iter().map(|row| row.iter().map(|w| w.replace(['\t', '\n', '\r'], " ")).collect::<Vec<_>>().join("\t") + "\n").collect()
    }

    /// As a table, with the looks of its words and its links; what takes only
    /// text is given it as it was written.
    pub fn for_documents(&self) -> Copied {
        let mut html = rich::BEGINS.to_owned();
        rich::table(&self.align, &self.head, &self.rows, &mut html);
        Copied { text: self.markdown.clone(), html: Some(html) }
    }

    /// As lines whose columns are made even with blanks, in a fence, which
    /// chat apps show in letters that are all as wide.
    pub fn for_chats(&self) -> Copied {
        let rows: Vec<Vec<String>> = self.words().iter().map(|row| row.iter().map(|w| w.split_whitespace().collect::<Vec<_>>().join(" ")).collect()).collect();
        let columns = rows[0].len();
        let cells = |text: &str| vt::graphemes(text).map(|one| vt::cluster_width(one).max(1)).sum::<usize>();
        let widths: Vec<usize> = (0..columns).map(|c| rows.iter().map(|row| cells(&row[c])).max().unwrap_or(0).max(1)).collect();
        let line = |row: &[String]| {
            let even = row.iter().zip(&widths).enumerate().map(|(c, (text, width))| {
                let room = width - cells(text);
                let before = match self.align.get(c) {
                    Some(Align::Right) => room,
                    Some(Align::Center) => room / 2,
                    _ => 0,
                };
                format!("{}{text}{}", " ".repeat(before), " ".repeat(room - before))
            });
            even.collect::<Vec<_>>().join("  ").trim_end().to_owned()
        };
        let mut lines = vec![line(&rows[0]), widths.iter().map(|width| "-".repeat(*width)).collect::<Vec<_>>().join("  ")];
        lines.extend(rows[1..].iter().map(|row| line(row)));
        let even = lines.join("\n");
        let fence = "`".repeat(even.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
        Copied { html: rich::code(&even), text: format!("{fence}\n{even}\n{fence}") }
    }

    /// Its picture in the colours of `t`, as it stands in the chat, all of it
    /// where that moves sideways.
    pub fn picture(&self, t: &Theme) -> List {
        let _usual = Size::USUAL.hold();
        let table = Block::Table { align: self.align.clone(), head: self.head.clone(), rows: self.rows.clone() };
        picture_of(&text::blocks(&[table], self.room, Ink::Label), t)
    }
}

/// What is laid out as shapes and words: its lines, its boxes and the ground
/// of its code, without what is pressed.
fn picture_of(laid: &Laid, t: &Theme) -> List {
    let color = |[r, g, b]: Rgb, alpha: u8| u32::from_be_bytes([r, g, b, alpha]);
    let fills = || laid.decos.iter().filter_map(|deco| if let Deco::Fill { x, y, width, height, radius, alpha, ink, .. } = deco { Some(([*x, *y, *width, *height], *radius, *alpha, *ink)) } else { None });
    let (wide, high) = fills().fold((1f64, 1f64), |(wide, high), ([x, y, w, h], ..)| (wide.max(x + w), high.max(y + h)));
    let mut list = List::new("table", wide, high);
    for (place, radius, alpha, ink) in fills() {
        let ink = if alpha == 0xff && ink == Ink::Tertiary { color([t.chrome.edge[0], t.chrome.edge[1], t.chrome.edge[2]], t.chrome.edge[3]) } else { color(ink.rgb(t), alpha) };
        list.fill(place, radius, ink);
    }
    for line in &laid.lines {
        let middle = line.y + line.height / 2.;
        for run in &line.runs {
            let x = line.x + run.x;
            if run.code {
                list.fill([x - CODE_PAD, middle - 9.5, run.width + 2. * CODE_PAD, 19.], 5., color(t.chrome.label, 0x17));
            }
            let (size, weight) = run.style.font();
            let ink = color(run.ink.rgb(t), 0xff);
            let mono = matches!(run.style, Style::Diff | Style::Code | Style::Mono);
            list.word(&run.text, (x, middle + size * 0.34), (size, weight > 0., run.style == Style::Italic || run.style == Style::StrongItalic, mono), ink);
            if run.strike {
                list.fill([x, middle, run.width, 1.], 0., ink);
            }
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme;

    fn table(text: &str) -> Table {
        let blocks = super::super::markdown::parse(text, false);
        let [Block::Table { align, head, rows }] = &blocks[..] else { panic!("{blocks:?}") };
        Table::new(align, head, rows, 600.)
    }

    #[test]
    fn a_table_is_copied_whole_as_markdown_csv_and_for_a_spreadsheet() {
        let t = table("| Name | Kosten, € |\n| :--- | ---: |\n| **Ada** | 1,5 |\n| `a\\|b` | \"zwei\" |");
        assert_eq!(t.markdown, "| Name | Kosten, € |\n| :--- | ---: |\n| Ada | 1,5 |\n| a\\|b | \"zwei\" |\n");
        assert_eq!(t.csv(), "Name,\"Kosten, €\"\r\nAda,\"1,5\"\r\na|b,\"\"\"zwei\"\"\"\r\n");
        assert_eq!(t.tabs(), "Name\tKosten, €\nAda\t1,5\na|b\t\"zwei\"\n");
    }

    /// Its columns stand under each other in letters of one width, of which
    /// some take two.
    #[test]
    fn a_table_for_a_chat_app_has_even_columns_in_a_fence() {
        let t = table("| Şehir | Bugün | Not |\n|---|--:|:-:|\n| İstanbul | 9° | **açık** |\n| 東京 | -12° | a<br>b |\n| x | | |");
        let copied = t.for_chats();
        assert_eq!(copied.text, "```\nŞehir     Bugün  Not\n--------  -----  ----\nİstanbul     9°  açık\n東京       -12°  a b\nx\n```");
        assert_eq!(copied.html.as_deref(), Some("<meta charset=\"utf-8\"><pre>Şehir     Bugün  Not\n--------  -----  ----\nİstanbul     9°  açık\n東京       -12°  a b\nx</pre>"));
        // A fence is longer than any in it.
        assert!(table("|a|\n|-|\n| ````b |").for_chats().text.starts_with("`````\n"));
    }

    #[test]
    fn a_table_for_a_mail_has_its_looks_and_sides() {
        let copied = table("| a | b |\n|---|--:|\n| **x** & y | [z](https://x.com/?a=1&b=2) |").for_documents();
        assert!(copied.text.starts_with("| a | b |\n"));
        let html = copied.html.unwrap();
        for part in ["<table ", "<th style=\"", ">a</th>", "text-align:right\">b</th>", "<strong>x</strong> &amp; y</td>", "<a href=\"https://x.com/?a=1&amp;b=2\">z</a></td>"] {
            assert!(html.contains(part), "{part} in {html}");
        }
    }

    /// The picture has all of its words, its head in bold, and is as wide as
    /// the table is, also where that is wider than the chat.
    #[test]
    fn a_table_is_copied_as_a_picture_of_all_of_it() {
        let text = format!("| Name | {} |\n|---|---|\n| `a` | one |\n| b | **two** |", ["Wort"; 12].join(" | "));
        let text = text.replace("|---|---|", &format!("|{}", "---|".repeat(13)));
        let list = table(&text).picture(&theme::DARK);
        assert_eq!(list.words().split(' ').filter(|word| *word == "Wort").count(), 12);
        assert!(list.words().contains("two") && list.width > 600. && list.height > 80. && list.height < 160., "{} by {}", list.width, list.height);
        let (width, height, pixels) = list.paint(list.width as usize, Some((0x0b0b_0cff, 16.))).expect("a picture");
        assert_eq!(pixels.len(), width * height * 4);
        let ground = [0x0b, 0x0b, 0x0c, 0xff];
        assert_eq!(&pixels[..4], &ground);
        assert!(pixels.as_chunks::<4>().0.iter().filter(|pixel| **pixel != ground).count() > 1000);
    }
}
