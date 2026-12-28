//! A page in an answer, as `moonship chat show` takes one over: for agents
//! whose own commands may not reach Moonship, or that write no files.
use super::{
    schema::{Args, Field, Tool, Type::*},
    tools::Output,
};
use crate::chat::visuals::taken;

pub const TOOL: Tool = Tool {
    name: "show_page",
    purpose: "Show an HTML page inside your answer: a chart, a diagram, a table to sort or a mock-up of a screen, which the user can point at and press in this chat. Use it where seeing something explains more than words. Returns a line: put it into your answer, alone on its line and outside any code block, list or quote.",
    fields: &[
        Field::new("html", Text, "The whole page, up to 512 KB, with its styles, scripts and data in it. Scripts, styles, fonts and images may also come from cdn.jsdelivr.net, unpkg.com, cdnjs.cloudflare.com, esm.sh, fonts.googleapis.com and fonts.gstatic.com, and from nowhere else. No side padding or height of its own. Colours that follow the user's theme: --background, --foreground, --muted-foreground, --border, --card, --primary, --chart-1 to --chart-6.").optional(),
        Field::new("file", Text, "Instead of html: the path of the page's file.").optional(),
        Field::new("title", Text, "What stands over the page, as: Latency by region.").optional(),
    ],
    read_only: false,
};

pub fn run(terminal: u32, a: &Args<'_>) -> Result<Output, String> {
    let taken = taken::shown(terminal, a.get("file"), a.get("html"), a.get("title"))?;
    Ok(Output::Object(taken.json().with("message", "Put line into your answer, alone on its line. To change the page, show it again and use the new line.").text()))
}
