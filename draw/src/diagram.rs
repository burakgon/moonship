//! A Mermaid diagram as a list. merman reads it and lays it out; what its
//! drawing does not know of a diagram's own words is fitted here first, on
//! what it read, so that every word a person wrote still shows.
use crate::list::{arc, boxed, oval, Anchor, Color, Item, List, Paint, Rect, Step, Stroke};
use crate::{contrast, toward, Theme, Widths, Why};
use merman_core::{Error as ReadError, MermaidEngine, ParseOptions};
use merman_model::families::class::{ClassDiagram, ClassDiagramModel};
use merman_model::families::er::ErDiagramModel;
use merman_model::families::flowchart::{FlowEdge, FlowEdgeMarker, FlowEdgeStroke, FlowEdgeVisibility, FlowNode, FlowchartModel};
use merman_model::families::gantt::{GanttDiagramModel, GanttRenderTask};
use merman_model::families::git_graph::GitGraphDiagramModel;
use merman_model::families::sequence::{
    SequenceDiagramModel, SequenceMessageKind, SequenceMessageMarker, SequenceMessagePayload, SequenceMessageStroke, LINETYPE_DOTTED_OPEN, LINETYPE_SOLID_OPEN,
};
use merman_model::families::state::StateDiagramRenderModel;
use merman_model::family::DiagramFamilyId;
use merman_model::presentation::{FrozenPresentationConfigParts, PresentationConfig, PresentationDiagram, RenderSemanticModel};
use merman_model::resources::{InputResourcePolicy, ResourceProfile};
use merman_model::runtime::RuntimePolicy;
use merman_model::text::decode_mermaid_entities_to_unicode;
use merman_model::OperationControl;
use merman_render::draw_list::{
    DrawColor, DrawGroup, DrawItem, DrawList, DrawListOptions, DrawPaint, DrawPath, DrawPathCommand, DrawRole, DrawTextAnchor,
    DrawTextBaseline, DrawTextStyle, DrawFontStyle,
};
use merman_render::environment::{RenderEnvironment, TextMeasurementPolicy};
use merman_render::theme::NativeTheme;
use merman_render::svg::SvgRenderOptions;
use merman_render::LayoutOptions;
use merman_theme_contract::v2::ThemeCompiler;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

mod edges;
mod more;
mod pie;

/// The size its words have, in points: a client shows the picture larger
/// or smaller as a whole.
pub const SIZE: f64 = 14.0;
/// Colours no one asks for, by which a line and a dot are found again in
/// what merman draws.
const MARK: u32 = 0x01_0000;
const DOT: u32 = 0x02_0102;

/// A line whose end merman does not draw, by the colour it is given.
struct Line {
    mark: u32,
    start: FlowEdgeMarker,
    end: FlowEdgeMarker,
    color: Option<Color>,
    shown: bool,
    /// One that goes back to where it starts, in two halves: there, and
    /// back.
    half: Option<Half>,
}

struct Boxed {
    actors: Vec<String>,
    name: Option<String>,
    color: Option<Color>,
}

#[derive(Clone, Copy, PartialEq)]
enum Half {
    There,
    Back,
}

#[derive(Default)]
struct Fitted {
    title: Option<String>,
    /// How wide a flowchart's boxes may grow.
    wrap: Option<f64>,
    /// Whether it is a plan over which no title stands.
    bare: bool,
    lines: Vec<Line>,
    /// The ends of a sequence's messages, one for each.
    messages: Vec<SequenceMessageMarker>,
    /// Who takes part in a sequence, from the left, and the boxes drawn
    /// round some of them.
    actors: Vec<String>,
    boxes: Vec<Boxed>,
    /// Names no one gave, which merman made up for commits without one.
    unsaid: Vec<String>,
}

pub fn draw(text: &str, now: Option<i64>, theme: &Theme, widths: Arc<Widths>, within: Duration) -> Result<List, Why> {
    let control = OperationControl::new().with_deadline(within);
    let engine = MermaidEngine::new();
    let clock = RuntimePolicy::deterministic();
    let clock = if let Some(now) = now { clock.with_fixed_unix_millis(now) } else { clock };
    let context = clock.begin_operation().map_err(|_| Why::Broken)?;
    let read = engine
        .parse_detected_render_model_in_context_sync(text, ParseOptions::default(), &control, &context)
        .map_err(|_| Why::Slow)?
        .map_err(|e| unread(&e, text))?
        .ok_or_else(|| unknown(text))?;
    let (mut metadata, mut model, facts) = read.into_presentation().into_parts();
    let family = merman_model::family::diagram_type_presentation_family_id(&metadata.diagram_type, metadata.effective_config.get_str("layout"))
        .ok_or(Why::Kind)?;
    let title = metadata.title.take().map(|t| words(&t, " ")).filter(|t| !t.trim().is_empty());
    let mut fitted = Fitted { title, ..Fitted::default() };
    match &mut model {
        RenderSemanticModel::Flowchart(m) => flowchart(m, &widths, &mut fitted),
        RenderSemanticModel::Sequence(m) => sequence(m, &mut fitted),
        RenderSemanticModel::Class(m) => {
            let mut read = m.clone().into_model();
            class(&mut read);
            *m = ClassDiagram::new(read, metadata.effective_config.as_config());
        }
        RenderSemanticModel::State(m) => state(m),
        RenderSemanticModel::Er(m) => entities(m),
        RenderSemanticModel::Gantt(m) => {
            gantt(&mut m.model);
            fitted.bare = m.model.title.as_deref().unwrap_or_default().trim().is_empty();
        }
        RenderSemanticModel::Pie(m) => {
            m.title.iter_mut().chain(m.sections.iter_mut().map(|s| &mut s.label)).for_each(relabel_line);
        }
        RenderSemanticModel::GitGraph(m) => {
            commits(m);
            fitted.unsaid = m.commits.iter().filter(|c| c.custom_id != Some(true) && !text.contains(&said(&c.id))).map(|c| c.id.clone()).collect();
        }
        RenderSemanticModel::Mindmap(m) => {
            for node in &mut m.nodes {
                node.icon = None;
                node.css_styles.clear();
                node.label = words(&if node.label_type == "markdown" { unmarked(&node.label) } else { std::mem::take(&mut node.label) }, "\n");
                node.label_type = "text".into();
                if node.shape == "defaultMindmapNode" {
                    node.shape = "rounded".into();
                }
            }
        }
        model => {
            if !more::fitted(model) {
                return Err(Why::Kind);
            }
        }
    }
    metadata.effective_config = config(&metadata.effective_config, &metadata.diagram_type, family, &fitted, theme, &control)?;
    let open = InputResourcePolicy::for_profile(ResourceProfile::Interactive);
    let facts = if matches!(model, RenderSemanticModel::Flowchart(_)) { merman_model::presentation::PresentationContext::None } else { facts };
    let diagram = PresentationDiagram::try_from_frozen(metadata, model, facts, &open, &control)
        .map_err(|_| Why::Slow)?
        .map_err(|_| Why::Kind)?;
    // The words on a line of these two have the ground under them: the list
    // cannot leave the line out behind them.
    let under = family == DiagramFamilyId::REQUIREMENT || family == DiagramFamilyId::BLOCK;
    let native = ThemeCompiler::new().compile_json(theme.document(under).to_string().as_bytes(), None).map_err(|_| Why::Broken)?;
    let measures = widths.clone();
    let measure = move |text: &str, style: &merman_render::text::TextStyle| {
        let bold = style.font_weight.as_deref().is_some_and(heavy);
        Some(measures.of(text, bold) * style.font_size)
    };
    let session = RenderEnvironment::deterministic()
        .with_text_measurement_policy(TextMeasurementPolicy::line_width_fn(measure))
        .begin_session_with_native_theme_in_context(NativeTheme::new(native), context, control)
        .map_err(|_| Why::Large)?;
    let made = merman_render::family::prepare_with_config(&diagram, &LayoutOptions::headless_svg_defaults(), session, None)
        .and_then(|a| a.render_draw_list_with_options(&SvgRenderOptions::default(), &DrawListOptions { expand_markers: true }))
        .map_err(|e| undrawn(&e))?;
    listed(&made, family, &fitted, theme, &widths)
}

fn heavy(weight: &str) -> bool {
    weight == "bold" || weight == "bolder" || weight.parse::<u16>().is_ok_and(|w| w >= 600)
}

/// The longest that is told of what is wrong in a text, in letters.
const TOLD: usize = 200;

/// Why it was not read: at which line and what is wrong there, where merman
/// says so.
fn unread(error: &ReadError, text: &str) -> Why {
    let (span, said) = match error {
        ReadError::OperationCancelled(_) => return Why::Slow,
        ReadError::OperationResourceTerminal(_) => return Why::Large,
        ReadError::UnsupportedDiagram { .. } | ReadError::UnsupportedCapability { .. } => return Why::Kind,
        ReadError::DetectType(_) => return unknown(text),
        ReadError::DiagramParse { diagnostic, .. } | ReadError::SourceConfig { diagnostic } => (diagnostic.span(), diagnostic.message()),
        ReadError::MalformedFrontMatter { span } | ReadError::InvalidFrontMatterYaml { span, .. } => (*span, ""),
        _ => (None, ""),
    };
    let line = span.map(|s| 1 + text.as_bytes()[..s.start.min(text.len())].iter().filter(|b| **b == b'\n').count());
    let said = said.lines().next().unwrap_or_default().trim();
    let mut told: String = said.chars().filter(|c| !c.is_control()).take(TOLD).collect();
    if said.chars().count() > TOLD {
        told.push('…');
    }
    Why::Line(line, told)
}

/// Mermaid's kinds that are not drawn, by their first word; anything else is
/// no diagram.
fn unknown(text: &str) -> Why {
    const OTHERS: [&str; 11] = ["zenuml", "swimlane", "usecase", "venn", "wardley", "ishikawa", "cynefin", "treeview", "eventmodeling", "railroad", "info"];
    let mut front = false;
    let first = text.lines().map(str::trim).enumerate().find(|(n, line)| {
        if *line == "---" && (*n == 0 || front) {
            front = !front;
            return false;
        }
        !front && !line.is_empty() && !line.starts_with("%%")
    });
    let word = first.map(|(_, line)| line.to_ascii_lowercase()).unwrap_or_default();
    if OTHERS.iter().any(|kind| word.starts_with(kind)) { Why::Kind } else { Why::Line(first.map(|(n, _)| n + 1), String::new()) }
}

fn undrawn(error: &merman_render::Error) -> Why {
    use merman_render::Error as E;
    match error {
        E::Cancelled(_) => Why::Slow,
        E::ResourceLimitExceeded(_) | E::OperationResourceTerminal(_) | E::LayoutAllocationFailed { .. } => Why::Large,
        _ => Why::Kind,
    }
}

/// How large a kind is that takes the room it is given whatever is in it: as
/// wide as a chat has room for, its words as large as those of the others,
/// and all of it to be seen at once. A diagram may say otherwise.
const SIZES: [(&str, u32); 13] = [
    ("quadrantChart.chartWidth", 420),
    ("quadrantChart.chartHeight", 420),
    ("xyChart.width", 640),
    ("xyChart.height", 380),
    ("sankey.width", 640),
    ("sankey.height", 380),
    ("radar.width", 340),
    ("radar.height", 340),
    // Room for the names beside it: what they leave of it is cut off.
    ("radar.marginLeft", 160),
    ("radar.marginRight", 160),
    ("treemap.nodeWidth", 64),
    ("treemap.nodeHeight", 36),
    ("packet.bitWidth", 19),
];

/// The settings its layout and its lines need, over those the diagram asks
/// for; its colours are the theme's in any case.
fn config(asked: &PresentationConfig, kind: &str, family: DiagramFamilyId, fitted: &Fitted, theme: &Theme, control: &OperationControl) -> Result<PresentationConfig, Why> {
    let mut values = asked.as_config().clone();
    let owns = |path: &str| asked.explicit_config_owns_path(path);
    if !owns("look") {
        values.set_value("look", "classic".into());
    }
    values.set_value("theme", "default".into());
    values.set_value("htmlLabels", false.into());
    values.set_value("flowchart.htmlLabels", false.into());
    values.set_value("flowchart.curve", "basis".into());
    if let Some(wrap) = fitted.wrap {
        values.set_value("flowchart.wrappingWidth", wrap.into());
    }
    // Its links fade from one color into the other, which a list has not, also
    // where they are to have the color of what they come from or go to.
    if values.get_str("sankey.linkColor").is_none_or(|color| ["gradient", "source", "target"].contains(&color)) {
        values.set_value("sankey.linkColor", format!("#{:06x}", theme.edge() >> 8).into());
    }
    for (path, size) in SIZES.into_iter().filter(|(path, _)| !owns(path)) {
        values.set_value(path, size.into());
    }
    // Its lines begin where a title would end; without one, with its bars.
    if fitted.bare && !owns("gantt.gridLineStartPadding") {
        values.set_value("gantt.gridLineStartPadding", 44.into());
    }
    if !owns("layout") {
        if family == DiagramFamilyId::MINDMAP {
            values.set_value("layout", "tidy-tree".into());
        } else if merman_render::family::supports_shoal_layout(family, kind) {
            values.set_value("layout", "shoal".into());
        }
    }
    let parts = FrozenPresentationConfigParts::new(values)
        .with_explicit_config_paths(asked.shared_explicit_config_paths().clone())
        .with_compatibility_policy(asked.compatibility_policy());
    PresentationConfig::try_from_frozen_parts_controlled(parts, &InputResourcePolicy::for_profile(ResourceProfile::Interactive), control)
        .map_err(|_| Why::Large)?
        .map_err(|_| Why::Large)
}

/// Letters that mean more than themselves to merman, as HTML, Markdown and
/// formulas write them. A label holds them aside, in a place of Unicode no
/// one writes in, and the list has them back.
const ASIDE: &str = "<>&#$*_`\\~";
const PLACE: u32 = 0xf_0000;

fn aside(c: char) -> char {
    if ASIDE.contains(c) || c.is_ascii_control() { char::from_u32(PLACE + c as u32).unwrap_or(c) } else { c }
}

/// The letter that was held aside, or the one that is there.
pub(crate) fn letter(c: char) -> char {
    match (c as u32).checked_sub(PLACE).and_then(char::from_u32) {
        Some(c) if ASIDE.contains(c) => c,
        Some(c) if c.is_ascii_control() => ' ',
        _ => c,
    }
}

fn said(text: &str) -> String {
    text.chars().map(letter).collect()
}

/// What a web page would show of a label: HTML's marks taken out, each
/// break of a line as `between`, entities as the letters they stand for.
fn words(text: &str, between: &str) -> String {
    const MARKS: [&str; 26] = [
        "a", "b", "strong", "i", "em", "u", "s", "small", "big", "sub", "sup", "code", "span", "font", "p", "div", "center", "tt", "pre",
        "mark", "kbd", "del", "ins", "h1", "h2", "h3",
    ];
    const ICONS: [&str; 7] = ["fa:fa-", "fab:fa-", "fas:fa-", "far:fa-", "fal:fa-", "fak:fa-", "mdi:mdi-"];
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let put = |out: &mut String, text: &str| {
        let mut text = decode_mermaid_entities_to_unicode(text).into_owned();
        // The names of a web font's icons.
        for set in ICONS {
            while let Some(at) = text.find(set) {
                let end = text[at..].find(char::is_whitespace).map_or(text.len(), |n| at + n + 1);
                text.replace_range(at..end, "");
            }
        }
        out.extend(text.chars().filter(|c| !c.is_control()).map(aside));
    };
    while let Some(at) = rest.find(['<', '\n', '\\']) {
        let tail = &rest[at + 1..];
        let (skip, broken) = match rest.as_bytes()[at] {
            b'\n' => (tail.len() - tail.trim_start().len(), true),
            // As a person writes a break who thinks of a program's text;
            // a folder's name after one of Windows' strokes stays.
            b'\\' => match tail.strip_prefix('n').filter(|after| !after.starts_with(|c: char| c.is_ascii_lowercase()) || !rest[..at].contains([':', '\\'])) {
                Some(_) => (1, true),
                None => (0, false),
            },
            _ => {
                let name: String = tail.trim_start_matches('/').chars().take_while(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
                match tail.find('>') {
                    Some(end) if name == "br" => (end + 1, true),
                    Some(end) if MARKS.contains(&name.as_str()) => (end + 1, false),
                    _ => (0, false),
                }
            }
        };
        if skip == 0 && !broken {
            put(&mut out, &rest[..=at]);
        } else {
            put(&mut out, &rest[..at]);
        }
        if broken {
            out.truncate(out.trim_end().len());
            out.push_str(between);
        }
        rest = &tail[skip..];
    }
    put(&mut out, rest);
    out
}

/// A label written as Markdown, without its marks.
fn unmarked(text: &str) -> String {
    let mut out = text.replace("**", "").replace("__", "").replace(['*', '`'], "");
    for (from, to) in [(" _", " "), ("_ ", " "), ("\n_", "\n"), ("_\n", "\n")] {
        out = out.replace(from, to);
    }
    out.trim_matches('_').to_owned()
}

const BREAK: &str = "<br/>";
/// How wide a box of a flowchart grows before its words go on in the next
/// line, and how wide one word may make it.
const WIDE: f64 = 200.0;
const WIDEST: f64 = 340.0;
/// The same for the words on a line, whose room does not grow.
const WIDEST_ON_LINE: f64 = 196.0;

/// A label whose longest words, a folder's or an address's, are parted
/// where they have a sign; and how wide the widest then is.
fn parted(text: &str, most: f64, widths: &Widths) -> (String, f64) {
    let (mut out, mut widest) = (String::with_capacity(text.len()), 0.0f64);
    let lines = text.split(BREAK).map(|line| {
        let mut made = String::new();
        for word in line.split(' ').filter(|w| !w.is_empty()) {
            if !made.is_empty() {
                made.push(' ');
            }
            // Where the part began, and the last sign in it.
            let (mut wide, mut sign) = (0.0, None);
            for c in word.chars() {
                let more = widths.letter(c, false) * SIZE;
                if wide + more > most {
                    let at = sign.take().unwrap_or(made.len());
                    wide = widths.of(&made[at..], false) * SIZE;
                    made.insert_str(at, BREAK);
                }
                made.push(c);
                wide += more;
                widest = widest.max(wide);
                if letter(c).is_ascii_punctuation() {
                    sign = Some(made.len());
                }
            }
        }
        made
    });
    for (n, line) in lines.collect::<Vec<_>>().into_iter().enumerate() {
        if n > 0 {
            out.push_str(BREAK);
        }
        out.push_str(&line);
    }
    (out, widest)
}

fn relabel(text: &mut String) {
    *text = words(text, BREAK);
}

fn relabel_line(text: &mut String) {
    *text = words(text, " ");
}

fn flowchart(m: &mut FlowchartModel, widths: &Widths, fitted: &mut Fitted) {
    m.tooltips.clear();
    m.label_sources = Default::default();
    let mut widest = WIDE;
    let mut label = |text: &mut String, kind: &mut Option<String>, most: f64| {
        let read = words(&if kind.as_deref() == Some("markdown") { unmarked(text) } else { std::mem::take(text) }, BREAK);
        let wide;
        (*text, wide) = parted(&read, most, widths);
        widest = widest.max(wide.ceil() + 1.0);
        *kind = Some("text".into());
    };
    for node in &mut m.nodes {
        if let Some(text) = &mut node.label {
            label(text, &mut node.label_type, WIDEST);
        }
        node.link = None;
        node.link_target = None;
        node.have_callback = false;
        node.icon = None;
        node.img = None;
        node.classes.retain(|c| c != "clickable");
    }
    for group in &mut m.subgraphs {
        label(&mut group.title, &mut group.label_type, WIDEST);
    }
    // One that goes back to where it starts passes through a dot of its
    // own, which gives it room beside its box.
    let mut looped = Vec::new();
    let mut n = 0;
    while n < m.edges.len() {
        if m.edges[n].from == m.edges[n].to {
            let dot = format!("{LOOP}{n}");
            let mut back = m.edges[n].clone();
            back.id = format!("{}{LOOP}", back.id);
            back.from.clone_from(&dot);
            back.label = None;
            back.start_marker = FlowEdgeMarker::None;
            let there = &mut m.edges[n];
            there.to.clone_from(&dot);
            there.end_marker = FlowEdgeMarker::None;
            looped.push((dot, there.from.clone()));
            m.edges.insert(n + 1, back);
            n += 1;
        }
        n += 1;
    }
    for (dot, beside) in looped {
        for group in m.subgraphs.iter_mut().filter(|g| g.nodes.contains(&beside)) {
            group.nodes.push(dot.clone());
        }
        m.nodes.push(point(dot));
    }
    for (n, edge) in m.edges.iter_mut().enumerate() {
        if let Some(text) = &mut edge.label {
            label(text, &mut edge.label_type, WIDEST_ON_LINE);
        }
        edge.is_user_defined_id = false;
        edge.classes.clear();
        edge.animate = None;
        edge.animation = None;
        edge.step = None;
        edge.interpolate = None;
        let half = |at: bool, half| at.then_some(half);
        let half = half(edge.to.starts_with(LOOP), Half::There).or(half(edge.from.starts_with(LOOP), Half::Back));
        ends(edge, n, half, fitted);
    }
    fitted.wrap = Some(widest);
}

const LOOP: &str = "\u{1}loop";

/// The dot a line turns back at, which is not drawn.
fn point(id: String) -> FlowNode {
    FlowNode {
        id,
        provenance: Default::default(),
        label: Some(String::new()),
        label_type: Some("text".into()),
        layout_shape: Some("f-circ".into()),
        shape: Some("f-circ".into()),
        icon: None,
        form: None,
        pos: None,
        img: None,
        constraint: None,
        asset_width: None,
        asset_height: None,
        classes: Vec::new(),
        styles: vec![format!("fill:#{DOT:06x}"), format!("stroke:#{DOT:06x}")],
        link: None,
        link_target: None,
        have_callback: false,
    }
}

/// merman draws a line's arrow at its end, or at both. Any other end is
/// drawn here: the line goes plain and in a colour of its own, by which it
/// is found.
fn ends(edge: &mut FlowEdge, n: usize, half: Option<Half>, fitted: &mut Fitted) {
    let known = matches!((edge.start_marker, edge.end_marker), (FlowEdgeMarker::None, FlowEdgeMarker::None | FlowEdgeMarker::Point) | (FlowEdgeMarker::Point, FlowEdgeMarker::Point));
    let shown = edge.visibility == FlowEdgeVisibility::Visible;
    edge.stroke = Some(match edge.stroke_kind {
        FlowEdgeStroke::Normal => "normal",
        FlowEdgeStroke::Dotted => "dotted",
        FlowEdgeStroke::Thick => "thick",
    }
    .into());
    if known && shown && half.is_none() {
        edge.edge_type = Some(
            match (edge.start_marker, edge.end_marker) {
                (FlowEdgeMarker::None, FlowEdgeMarker::None) => "arrow_open",
                (FlowEdgeMarker::None, _) => "arrow_point",
                _ => "double_arrow_point",
            }
            .into(),
        );
        return;
    }
    let mark = MARK | (n as u32 & 0xffff);
    let color = edge.style.iter().filter_map(|s| s.trim().strip_prefix("stroke:")).next_back().and_then(named);
    edge.style.retain(|s| !s.trim().starts_with("stroke:"));
    edge.style.push(format!("stroke:#{mark:06x}"));
    fitted.lines.push(Line { mark, start: edge.start_marker, end: edge.end_marker, color, shown, half });
    edge.visibility = FlowEdgeVisibility::Visible;
    edge.start_marker = FlowEdgeMarker::None;
    edge.end_marker = FlowEdgeMarker::None;
    edge.edge_type = Some("arrow_open".into());
}

/// A colour as a style sheet names one.
fn named(text: &str) -> Option<Color> {
    merman_model::css_color::parse_rgba8(text.trim()).map(u32::from_be_bytes).filter(|c| c & 0xff != 0)
}

fn sequence(m: &mut SequenceDiagramModel, fitted: &mut Fitted) {
    for actor in m.actors.values_mut() {
        actor.actor_type = "participant".into();
        actor.links.clear();
        actor.properties.clear();
        relabel(&mut actor.description);
    }
    m.notes.iter_mut().for_each(|n| relabel(&mut n.message));
    // Drawn here, over the boxes' names and not on them.
    let title = m.title.take().map(|t| words(&t, " ")).filter(|t| !t.trim().is_empty());
    fitted.title = fitted.title.take().or(title);
    fitted.actors.clone_from(&m.actor_order);
    fitted.boxes = std::mem::take(&mut m.boxes)
        .into_iter()
        .map(|b| Boxed { actors: b.actor_keys, name: b.name.map(|n| words(&n, " ")).filter(|n| !n.trim().is_empty()), color: named(&b.fill) })
        .collect();
    m.created_actors.clear();
    m.destroyed_actors.clear();
    m.actor_lifecycles = None;
    for message in &mut m.messages {
        if let SequenceMessagePayload::Text(text) = &mut message.message {
            relabel(text);
        }
        if message.semantic_kind() != SequenceMessageKind::Signal {
            continue;
        }
        let Some(said) = message.signal_semantics() else { continue };
        let known = |marker| matches!(marker, SequenceMessageMarker::None | SequenceMessageMarker::Filled);
        if known(said.source_marker) && known(said.target_marker) {
            fitted.messages.push(SequenceMessageMarker::None);
            continue;
        }
        fitted.messages.push(said.target_marker);
        message.message_type = if said.stroke == SequenceMessageStroke::Dotted { LINETYPE_DOTTED_OPEN } else { LINETYPE_SOLID_OPEN };
    }
}

fn class(m: &mut ClassDiagramModel) {
    for class in m.classes.values_mut() {
        relabel_line(&mut class.label);
        relabel_line(&mut class.text);
        class.annotations.iter_mut().for_each(relabel_line);
        class.link = None;
        class.link_target = None;
        class.tooltip = None;
        class.have_callback = false;
        class.callback = None;
        class.callback_effective = false;
        for member in class.members.iter_mut().chain(&mut class.methods) {
            [&mut member.display_text, &mut member.id, &mut member.parameters, &mut member.return_type].into_iter().for_each(relabel_line);
            member.css_style = if member.css_style.contains("italic") { "font-style:italic;".into() } else { String::new() };
        }
    }
    for relation in &mut m.relations {
        relabel_line(&mut relation.title);
        relation.relation_title_1.iter_mut().chain(&mut relation.relation_title_2).for_each(relabel_line);
    }
    m.notes.iter_mut().for_each(|n| relabel(&mut n.text));
    m.interfaces.iter_mut().for_each(|i| relabel_line(&mut i.label));
    m.namespaces.values_mut().for_each(|n| relabel_line(&mut n.label));
}

fn state(m: &mut StateDiagramRenderModel) {
    m.links.clear();
    for node in &mut m.nodes {
        match &mut node.label {
            Some(Value::String(text)) => relabel(text),
            Some(Value::Array(lines)) => lines.iter_mut().for_each(|l| {
                if let Value::String(text) = l {
                    relabel(text);
                }
            }),
            _ => {}
        }
        node.description.iter_mut().flatten().for_each(relabel);
    }
    m.edges.iter_mut().for_each(|e| relabel(&mut e.label));
}

fn entities(m: &mut ErDiagramModel) {
    for entity in m.entities.values_mut() {
        relabel_line(&mut entity.label);
        relabel_line(&mut entity.alias);
        for a in &mut entity.attributes {
            [&mut a.ty, &mut a.name, &mut a.comment].into_iter().for_each(relabel_line);
        }
    }
    m.relationships.iter_mut().for_each(|r| relabel(&mut r.role_a));
    m.subgraphs.iter_mut().for_each(|g| relabel_line(&mut g.title));
}

fn gantt(m: &mut GanttDiagramModel<GanttRenderTask>) {
    m.links.clear();
    m.click_events.clear();
    m.title.iter_mut().for_each(relabel_line);
    // A task knows its section by its name.
    m.sections.iter_mut().for_each(relabel_line);
    for task in &mut m.tasks {
        let task = &mut task.semantic;
        [&mut task.task, &mut task.section, &mut task.task_type].into_iter().for_each(relabel_line);
    }
}

fn commits(m: &mut GitGraphDiagramModel) {
    // A commit is known by its name, and a branch by its own.
    let held = |text: &mut String| *text = text.chars().map(aside).collect();
    m.title.iter_mut().for_each(relabel_line);
    for commit in &mut m.commits {
        held(&mut commit.id);
        held(&mut commit.branch);
        commit.parents.iter_mut().for_each(held);
        commit.tags.iter_mut().for_each(relabel_line);
        relabel_line(&mut commit.message);
    }
    m.branches.iter_mut().for_each(|b| held(&mut b.name));
    held(&mut m.current_branch);
}

fn hex(c: DrawColor) -> Color {
    let part = |v: f64| v.round().clamp(0.0, 255.0) as u32;
    part(c.red) << 24 | part(c.green) << 16 | part(c.blue) << 8 | part(c.alpha * 255.0)
}

fn painted(p: &DrawPaint) -> Paint {
    Paint {
        fill: p.fill.map(hex).filter(|c| c & 0xff != 0),
        stroke: p.stroke.filter(|s| s.width > 0.0 && s.color.alpha > 0.0).map(|s| Stroke {
            color: hex(s.color),
            width: s.width,
            // A line of dashes finer than anyone sees is a whole one.
            dash: s.dash.filter(|d| d[0] >= 0.5 && d[1] >= 0.5).map(|d| (d[0], d[1])),
            round: false,
        }),
    }
}

/// Moves and turns what a group moves and turns.
#[derive(Clone, Copy)]
struct Place([[f64; 2]; 2], [f64; 2]);

impl Place {
    const HOME: Self = Self([[1.0, 0.0], [0.0, 1.0]], [0.0, 0.0]);

    fn of(&self, p: [f64; 2]) -> (f64, f64) {
        let Self([a, b], t) = *self;
        (a[0] * p[0] + b[0] * p[1] + t[0], a[1] * p[0] + b[1] * p[1] + t[1])
    }

    fn turn(&self) -> f64 {
        self.0[0][1].atan2(self.0[0][0]).to_degrees()
    }

    fn steps(&self, steps: Vec<Step>) -> Vec<Step> {
        if self.0 == Self::HOME.0 && self.1 == Self::HOME.1 {
            return steps;
        }
        let at = |x, y| self.of([x, y]);
        steps
            .into_iter()
            .map(|s| match s {
                Step::Move(x, y) => {
                    let (x, y) = at(x, y);
                    Step::Move(x, y)
                }
                Step::Line(x, y) => {
                    let (x, y) = at(x, y);
                    Step::Line(x, y)
                }
                Step::Curve(a, b, c, d, x, y) => {
                    let ((a, b), (c, d), (x, y)) = (at(a, b), at(c, d), at(x, y));
                    Step::Curve(a, b, c, d, x, y)
                }
                Step::Close => Step::Close,
            })
            .collect()
    }
}

fn steps(commands: &[DrawPathCommand]) -> Vec<Step> {
    let mut out = Vec::with_capacity(commands.len());
    let (mut now, mut first) = ((0.0, 0.0), (0.0, 0.0));
    for command in commands {
        match *command {
            DrawPathCommand::MoveTo { end: [x, y] } => {
                out.push(Step::Move(x, y));
                now = (x, y);
                first = now;
            }
            DrawPathCommand::LineTo { end: [x, y] } => {
                out.push(Step::Line(x, y));
                now = (x, y);
            }
            DrawPathCommand::QuadTo { control: [a, b], end: [x, y] } => {
                let third = |from: f64, by: f64| from + (by - from) * 2.0 / 3.0;
                out.push(Step::Curve(third(now.0, a), third(now.1, b), third(x, a), third(y, b), x, y));
                now = (x, y);
            }
            DrawPathCommand::CubicTo { control1: [a, b], control2: [c, d], end: [x, y] } => {
                out.push(Step::Curve(a, b, c, d, x, y));
                now = (x, y);
            }
            DrawPathCommand::ArcTo { radii, x_axis_rotation_deg, large_arc, clockwise, end } => {
                arc(&mut out, now, radii[0], radii[1], x_axis_rotation_deg, large_arc, clockwise, (end[0], end[1]));
                now = (end[0], end[1]);
            }
            DrawPathCommand::Close => {
                out.push(Step::Close);
                now = first;
            }
        }
    }
    out
}

/// Where a line ends and the way it goes there, from its last steps; or
/// where it starts and the way it comes from.
fn tip(steps: &[Step], start: bool) -> Option<((f64, f64), (f64, f64))> {
    let mut points = Vec::new();
    for s in steps {
        match *s {
            Step::Move(x, y) | Step::Line(x, y) => points.push((x, y)),
            Step::Curve(a, b, c, d, x, y) => points.extend([(a, b), (c, d), (x, y)]),
            Step::Close => {}
        }
    }
    if start {
        points.reverse();
    }
    let end = points.pop()?;
    let from = points.into_iter().rev().find(|p| (p.0 - end.0).hypot(p.1 - end.1) > 0.01)?;
    let far = (end.0 - from.0).hypot(end.1 - from.1);
    Some((end, ((end.0 - from.0) / far, (end.1 - from.1) / far)))
}

/// One line from the two halves of a loop, round where they meet: no
/// further out than it must be, unless words stand on it.
fn around(there: &[Step], back: &[Step], words: bool) -> Option<Vec<Step>> {
    let point = |steps: &[Step], first| tip(steps, first).map(|(at, _)| at);
    let (start, turn, end) = (point(there, true)?, point(there, false)?, point(back, false)?);
    let middle = ((start.0 + end.0) / 2.0, (start.1 + end.1) / 2.0);
    let far = (turn.0 - middle.0).hypot(turn.1 - middle.1);
    if far < 1.0 {
        return None;
    }
    let (ox, oy) = ((turn.0 - middle.0) / far, (turn.1 - middle.1) / far);
    let far = if words { far } else { far.min(44.0) };
    // The side the line sets out on.
    let side = if (start.0 - middle.0) * -oy + (start.1 - middle.1) * ox < 0.0 { -1.0 } else { 1.0 };
    let at = |from: (f64, f64), out: f64, aside: f64| (from.0 + ox * out - oy * aside * side, from.1 + oy * out + ox * aside * side);
    let (tip, wide) = (at(middle, far, 0.0), 13.0);
    let (a, b) = (at(start, far * 0.5, wide), at(tip, 0.0, wide));
    let (c, d) = (at(tip, 0.0, -wide), at(end, far * 0.5, -wide));
    Some(vec![Step::Move(start.0, start.1), Step::Curve(a.0, a.1, b.0, b.1, tip.0, tip.1), Step::Curve(c.0, c.1, d.0, d.1, end.0, end.1)])
}

/// The end of a line merman leaves plain.
enum End {
    Arrow,
    Open,
    Circle,
    Cross,
}

fn ending(end: End, steps: &[Step], start: bool, color: Color, paper: Color, out: &mut Vec<Item>) {
    let Some(((x, y), (dx, dy))) = tip(steps, start) else { return };
    let at = |along: f64, aside: f64| (x + dx * along - dy * aside, y + dy * along + dx * aside);
    let line = |points: &[(f64, f64)]| -> Vec<Step> {
        points.iter().enumerate().map(|(n, p)| if n == 0 { Step::Move(p.0, p.1) } else { Step::Line(p.0, p.1) }).collect()
    };
    let stroke = Stroke { color, width: 1.5, dash: None, round: true };
    let (steps, paint) = match end {
        End::Arrow => {
            let mut head = line(&[at(-8.0, -3.4), at(0.0, 0.0), at(-8.0, 3.4)]);
            head.push(Step::Close);
            (head, Paint { fill: Some(color), stroke: None })
        }
        End::Open => (line(&[at(-8.0, -4.5), at(0.0, 0.0), at(-8.0, 4.5)]), Paint { fill: None, stroke: Some(stroke) }),
        End::Circle => {
            let c = at(-4.0, 0.0);
            (oval(c.0, c.1, 4.0, 4.0), Paint { fill: Some(paper), stroke: Some(stroke) })
        }
        End::Cross => {
            let mut both = line(&[at(-9.0, -4.0), at(-1.0, 4.0)]);
            both.extend(line(&[at(-9.0, 4.0), at(-1.0, -4.0)]));
            (both, Paint { fill: None, stroke: Some(stroke) })
        }
    };
    out.push(Item::Shape { steps, paint, holes: Vec::new() });
}

struct Making<'a> {
    items: Vec<Item>,
    fitted: &'a Fitted,
    theme: &'a Theme,
    states: bool,
    /// Where those who take part in a sequence stand.
    actors: Vec<Rect>,
    /// How many of a sequence's messages were met.
    message: usize,
    /// Where the frame of a state that holds others begins, and which item
    /// it is.
    band: Option<(f64, usize)>,
    /// The way there of a line that comes back, until its way back.
    there: Option<(Vec<Step>, Vec<Rect>)>,
}

fn listed(made: &DrawList, family: DiagramFamilyId, fitted: &Fitted, theme: &Theme, widths: &Widths) -> Result<List, Why> {
    let view = made.viewport().view_box;
    let mut making = Making { items: Vec::new(), fitted, theme, states: family == DiagramFamilyId::STATE, actors: Vec::new(), message: 0, band: None, there: None };
    for group in made.groups() {
        making.group(group);
    }
    if family == DiagramFamilyId::SEQUENCE && making.message != fitted.messages.len() && fitted.messages.iter().any(|m| *m != SequenceMessageMarker::None) {
        return Err(Why::Kind);
    }
    let (mut above, mut below) = (0.0, 0.0);
    if !fitted.boxes.is_empty() {
        making.boxed()?;
        (above, below) = (Making::NAMED, 6.0);
    }
    let mut list = List { kind: family.as_str().replace("-", " "), width: view.width, height: view.height + above + below, base: None, items: making.items };
    shifted(&mut list.items, -view.x, above - view.y);
    list.items.retain(|item| seen(item, list.width, list.height));
    legible(&mut list.items, theme.paper);
    if family == DiagramFamilyId::PIE {
        pie::smaller(&mut list, widths);
    }
    edges::cropped(&mut list, theme.paper, widths);
    if let Some(title) = &fitted.title {
        let (room, size) = (SIZE * 2.4, SIZE * 1.15);
        // A narrow picture is made as wide as its title.
        let wider = ((widths.of(title, true) * size + 8.0).min(800.0) - list.width).max(0.0);
        shifted(&mut list.items, wider / 2.0, room);
        list.width += wider;
        list.height += room;
        list.items.push(Item::Word {
            text: said(title),
            x: list.width / 2.0,
            y: SIZE * 1.5,
            anchor: Anchor::Middle,
            size,
            bold: true,
            italic: false,
            color: theme.ink,
            turn: 0.0,
            room: Some(list.width),
        });
    }
    Ok(list)
}

/// Keeps words legible on a colour a person chose with another look in
/// mind: each on the last thing filled under it.
fn legible(items: &mut [Item], paper: Color) {
    let mut grounds: Vec<([f64; 4], Color)> = Vec::new();
    for item in items {
        match item {
            Item::Shape { steps, paint: Paint { fill: Some(fill), .. }, .. } if *fill & 0xff > 0x7f => {
                let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for s in steps {
                    if let Step::Move(x, y) | Step::Line(x, y) | Step::Curve(_, _, _, _, x, y) = *s {
                        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
                    }
                }
                grounds.push((b, *fill));
            }
            Item::Shape { .. } => {}
            Item::Word { x, y, size, anchor, color, .. } => {
                let at = match anchor {
                    Anchor::Start => *x + 1.0,
                    Anchor::Middle => *x,
                    Anchor::End => *x - 1.0,
                };
                let middle = *y - *size * 0.35;
                let under = |b: &[f64; 4]| (b[0]..=b[2]).contains(&at) && (b[1]..=b[3]).contains(&middle);
                let ground = grounds.iter().rev().find(|(b, _)| under(b)).map_or(paper, |(_, fill)| *fill);
                if contrast(*color, ground) < 3.0 {
                    let (dark, light) = (0x1d1d_1fff, 0xf2f2_f5ff);
                    *color = if contrast(dark, ground) > contrast(light, ground) { dark } else { light };
                }
            }
        }
    }
}

/// Whether any of it is in the picture: today's line in a plan of last
/// year is not.
fn seen(item: &Item, width: f64, height: f64) -> bool {
    let within = |(x, y): (f64, f64)| (-WIDE..width + WIDE).contains(&x) && (-WIDE..height + WIDE).contains(&y);
    match item {
        Item::Shape { steps, .. } => steps.iter().any(|s| match *s {
            Step::Move(x, y) | Step::Line(x, y) | Step::Curve(_, _, _, _, x, y) => within((x, y)),
            Step::Close => false,
        }),
        Item::Word { x, y, .. } => within((*x, *y)),
    }
}

fn shifted(items: &mut [Item], dx: f64, dy: f64) {
    let by = Place(Place::HOME.0, [dx, dy]);
    for item in items {
        match item {
            Item::Shape { steps, holes, .. } => {
                *steps = by.steps(std::mem::take(steps));
                for h in holes {
                    h.x += dx;
                    h.y += dy;
                }
            }
            Item::Word { x, y, .. } => {
                *x += dx;
                *y += dy;
            }
        }
    }
}

impl Making<'_> {
    /// The room over a box for its name.
    const NAMED: f64 = 24.0;

    /// The boxes round some of those who take part, behind everything.
    fn boxed(&mut self) -> Result<(), Why> {
        let mut columns: Vec<Rect> = Vec::new();
        self.actors.sort_by(|a, b| a.x.total_cmp(&b.x));
        for r in &self.actors {
            match columns.last_mut().filter(|c| (c.x - r.x).abs() < 1.0) {
                Some(c) => {
                    let end = (c.y + c.height).max(r.y + r.height);
                    c.y = c.y.min(r.y);
                    c.height = end - c.y;
                }
                None => columns.push(*r),
            }
        }
        if columns.len() != self.fitted.actors.len() {
            return Err(Why::Kind);
        }
        let mut behind = Vec::new();
        for b in &self.fitted.boxes {
            let of = |key: &String| self.fitted.actors.iter().position(|a| a == key).map(|n| columns[n]);
            let held: Vec<Rect> = b.actors.iter().filter_map(of).collect();
            let edge = |f: fn(f64, f64) -> f64, from: f64, side: fn(&Rect) -> f64| held.iter().map(side).fold(from, f);
            if held.is_empty() {
                continue;
            }
            let (left, right) = (edge(f64::min, f64::MAX, |r| r.x) - 10.0, edge(f64::max, f64::MIN, |r| r.x + r.width) + 10.0);
            let (top, foot) = (edge(f64::min, f64::MAX, |r| r.y) - 10.0 - Self::NAMED, edge(f64::max, f64::MIN, |r| r.y + r.height) + 10.0);
            let fill = b.color.map_or(self.theme.around(), |c| toward(self.theme.paper, c | 0xff, 0.14));
            behind.push(Item::Shape {
                steps: boxed(Rect { x: left, y: top, width: right - left, height: foot - top }, 10.0),
                paint: Paint { fill: Some(fill), stroke: None },
                holes: Vec::new(),
            });
            if let Some(name) = &b.name {
                behind.push(Item::Word {
                    text: said(name),
                    x: (left + right) / 2.0,
                    y: top + SIZE * 1.4,
                    anchor: Anchor::Middle,
                    size: SIZE,
                    bold: false,
                    italic: false,
                    color: self.theme.quiet(),
                    turn: 0.0,
                    room: Some(right - left - 12.0),
                });
            }
        }
        self.items.splice(0..0, behind);
        Ok(())
    }

    fn group(&mut self, group: &DrawGroup) {
        let unsaid = |item: &DrawItem| matches!(item, DrawItem::Text(t) if self.fitted.unsaid.contains(&t.text));
        if group.items.iter().any(unsaid) {
            return;
        }
        let place = group.effects.and_then(|e| e.transform).map_or(Place::HOME, |t| Place(t.columns, t.translation));
        let from = self.items.len();
        for item in &group.items {
            self.item(item, &place);
        }
        self.quieter(group.role, from);
        if group.role == DrawRole::Node && !self.fitted.boxes.is_empty() {
            self.actors.extend(group.items.iter().filter_map(|item| match item {
                DrawItem::Rect { bounds: b, .. } => Some(Rect { x: b.x, y: b.y, width: b.width, height: b.height }),
                _ => None,
            }));
        }
        if let (true, DrawRole::Cluster, [DrawItem::Rect { bounds, .. }]) = (self.states, group.role, group.items.as_slice()) {
            // Its name stands in the band over what it holds; merman sets
            // it on the band's lower edge.
            let top = place.of([bounds.x, bounds.y]).1;
            if let Some((over, _)) = self.band.take().filter(|(_, at)| at + 2 == from)
                && let Some(Item::Word { y, size, .. }) = self.items.get_mut(from - 1)
            {
                *y = (over + top) / 2.0 + *size * 0.35;
            }
            self.band = Some((top, from));
        }
        if group.role == DrawRole::Edge {
            self.message(from);
        }
        if let Some(opacity) = group.effects.and_then(|e| e.opacity).filter(|o| *o < 1.0) {
            let thin = |c: &mut Color| *c = *c & !0xff | ((*c & 0xff) as f64 * opacity).round() as u32;
            for item in &mut self.items[from..] {
                match item {
                    Item::Shape { paint, .. } => {
                        paint.fill.iter_mut().for_each(thin);
                        paint.stroke.iter_mut().for_each(|s| thin(&mut s.color));
                    }
                    Item::Word { color, .. } => thin(color),
                }
            }
        }
    }

    /// What holds others is drawn quieter than they are, and what lies
    /// under words of others as a tint of its colour, where they would not
    /// be read on it.
    fn quieter(&mut self, role: DrawRole, from: usize) {
        let (paper, ink, border) = (self.theme.paper, self.theme.ink, self.theme.border());
        for item in &mut self.items[from..] {
            let Item::Shape { paint, .. } = item else { continue };
            if let (DrawRole::Depth, Some(fill)) = (role, &mut paint.fill)
                && contrast(ink, *fill | 0xff) < 4.5
            {
                *fill = toward(paper, *fill | 0xff, 0.16);
            }
            if let (DrawRole::Cluster, Some(s)) = (role, &mut paint.stroke)
                && s.color == border
            {
                s.color = toward(paper, border, 0.6);
            }
        }
    }

    /// The end of a message that merman left plain, on the line just met.
    fn message(&mut self, from: usize) {
        if self.fitted.messages.is_empty() {
            return;
        }
        let end = match self.fitted.messages.get(self.message) {
            Some(SequenceMessageMarker::Cross) => Some(End::Cross),
            Some(SequenceMessageMarker::Point | SequenceMessageMarker::OpenHalfTop | SequenceMessageMarker::OpenHalfBottom) => Some(End::Open),
            Some(SequenceMessageMarker::FilledHalfTop | SequenceMessageMarker::FilledHalfBottom) => Some(End::Arrow),
            _ => None,
        };
        self.message += 1;
        let Some(end) = end else { return };
        if let Some(Item::Shape { steps, paint: Paint { stroke: Some(s), .. }, .. }) = self.items[from..].iter().rev().find(|i| matches!(i, Item::Shape { paint: Paint { stroke: Some(_), .. }, .. })).cloned() {
            ending(end, &steps, false, s.color, self.theme.paper, &mut self.items);
        }
    }

    fn path(&mut self, path: &DrawPath, holes: Vec<Rect>, place: &Place) {
        let mut paint = painted(&path.paint);
        let mut steps = place.steps(steps(&path.commands));
        if paint.fill.is_none() && paint.stroke.is_none() {
            return;
        }
        let marked = paint.stroke.and_then(|s| self.fitted.lines.iter().find(|l| l.mark == s.color >> 8));
        if let Some(line) = marked {
            if !line.shown {
                return;
            }
            let mut holes = holes;
            match (line.half, self.there.take()) {
                (Some(Half::There), _) => {
                    self.there = Some((steps, holes));
                    return;
                }
                (Some(Half::Back), Some((there, more))) => {
                    holes.extend(more);
                    let Some(round) = around(&there, &steps, !holes.is_empty()) else { return };
                    steps = round;
                }
                _ => {}
            }
            let color = line.color.unwrap_or(self.theme.edge());
            if let Some(s) = &mut paint.stroke {
                s.color = color;
            }
            let end = |m: FlowEdgeMarker| match m {
                FlowEdgeMarker::None => None,
                FlowEdgeMarker::Point => Some(End::Arrow),
                FlowEdgeMarker::Circle => Some(End::Circle),
                FlowEdgeMarker::Cross => Some(End::Cross),
            };
            let (start, stop) = (end(line.start), end(line.end));
            self.items.push(Item::Shape { steps: steps.clone(), paint, holes });
            if let Some(start) = start {
                ending(start, &steps, true, color, self.theme.paper, &mut self.items);
            }
            if let Some(stop) = stop {
                ending(stop, &steps, false, color, self.theme.paper, &mut self.items);
            }
            return;
        }
        steps.shrink_to_fit();
        self.items.push(Item::Shape { steps, paint, holes });
    }

    fn item(&mut self, item: &DrawItem, place: &Place) {
        let mut shape = |steps, paint: &DrawPaint| {
            let paint = painted(paint);
            let dot = |c: Color| c >> 8 == DOT;
            if !paint.fill.is_some_and(dot) && !paint.stroke.is_some_and(|s| dot(s.color)) {
                self.items.push(Item::Shape { steps: place.steps(steps), paint, holes: Vec::new() });
            }
        };
        match item {
            DrawItem::Rect { bounds: b, radius, paint } => shape(boxed(Rect { x: b.x, y: b.y, width: b.width, height: b.height }, *radius), paint),
            DrawItem::Circle { center, radius, paint } => shape(oval(center[0], center[1], *radius, *radius), paint),
            DrawItem::Ellipse { center, radii, paint } => shape(oval(center[0], center[1], radii[0], radii[1]), paint),
            DrawItem::Polygon { points, paint } => {
                let mut steps: Vec<Step> = points.iter().enumerate().map(|(n, p)| if n == 0 { Step::Move(p[0], p[1]) } else { Step::Line(p[0], p[1]) }).collect();
                steps.push(Step::Close);
                shape(steps, paint);
            }
            DrawItem::Path(path) => self.path(path, Vec::new(), place),
            DrawItem::WindowedPath { path, window } => {
                // A little lower than a line of words is: a label that only
                // touches a line leaves the line whole.
                let holes = window
                    .cutouts
                    .iter()
                    .map(|c| {
                        let (a, b) = (place.of(c.min), place.of(c.max));
                        let height = (a.1 - b.1).abs();
                        let less = 1.5f64.min(height / 4.0);
                        Rect { x: a.0.min(b.0), y: a.1.min(b.1) + less, width: (a.0 - b.0).abs(), height: height - 2.0 * less }
                    })
                    .collect();
                self.path(path, holes, place);
            }
            DrawItem::Text(t) => {
                self.word(&t.text, [t.position[0], t.position[1] + t.dy], t.anchor, t.baseline, &t.style, t.reserved_bounds.map(|b| b.width), place);
            }
            DrawItem::TextRuns(t) => {
                for run in &t.runs {
                    let at = [run.position[0], run.position[1] + run.dy];
                    self.word(&run.text, at, t.anchor, t.baseline, &t.style, t.reserved_bounds.map(|b| b.width), place);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn word(&mut self, text: &str, at: [f64; 2], anchor: DrawTextAnchor, baseline: DrawTextBaseline, style: &DrawTextStyle, room: Option<f64>, place: &Place) {
        // What is written under a name stands beside it here: a word is one line.
        let text = said(text).replace('\n', " ");
        if text.trim().is_empty() {
            return;
        }
        // The other two ways to place words, from the baseline: by the
        // middle of a capital, and by the middle of an x.
        let down = match baseline {
            DrawTextBaseline::Alphabetic => 0.0,
            DrawTextBaseline::Central => style.size * 0.35,
            DrawTextBaseline::Middle => style.size * 0.26,
        };
        let (x, y) = place.of([at[0], at[1] + down]);
        self.items.push(Item::Word {
            text,
            x,
            y,
            anchor: match anchor {
                DrawTextAnchor::Start => Anchor::Start,
                DrawTextAnchor::Middle => Anchor::Middle,
                DrawTextAnchor::End => Anchor::End,
            },
            size: style.size,
            bold: style.weight.is_some_and(|w| w >= 600),
            italic: style.style != DrawFontStyle::Normal,
            color: hex(style.fill),
            turn: place.turn(),
            room: room.filter(|r| *r > 0.0),
        });
    }
}
