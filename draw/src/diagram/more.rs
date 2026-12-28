//! The words of the kinds merman lays out and draws by itself, fitted as
//! those of the others are: what a web page would show of them, in lines
//! where the kind has room for more than one. What it could not draw is taken
//! out where the rest says the same without it: an icon that would have to be
//! fetched, a link, a color fading into another.
use super::{aside, relabel, relabel_line};
use merman_model::families::c4::C4Text;
use merman_model::families::timeline::TimelineDirection;
use merman_model::families::xy_chart::XyChartAxisModel;
use merman_model::presentation::RenderSemanticModel;
use serde_json::Value;

/// Whether `model` is of one of these kinds; its words are fitted then.
pub(super) fn fitted(model: &mut RenderSemanticModel) -> bool {
    match model {
        RenderSemanticModel::Timeline(m) => {
            // From the top down it says nothing else, and would not be drawn.
            m.direction = TimelineDirection::LeftToRight;
            m.title.iter_mut().for_each(relabel_line);
            m.sections.iter_mut().for_each(relabel);
            for task in &mut m.tasks {
                [&mut task.section, &mut task.task].into_iter().chain(&mut task.events).for_each(relabel);
            }
        }
        RenderSemanticModel::Journey(m) => {
            m.title.iter_mut().for_each(relabel_line);
            m.sections.iter_mut().chain(&mut m.actors).for_each(relabel);
            for task in &mut m.tasks {
                [&mut task.section, &mut task.task].into_iter().chain(&mut task.people).for_each(relabel);
            }
        }
        RenderSemanticModel::QuadrantChart(m) => {
            let (parts, axes) = (&mut m.quadrants, &mut m.axes);
            let parts = [&mut parts.quadrant1_text, &mut parts.quadrant2_text, &mut parts.quadrant3_text, &mut parts.quadrant4_text];
            let axes = [&mut axes.x_axis_left_text, &mut axes.x_axis_right_text, &mut axes.y_axis_bottom_text, &mut axes.y_axis_top_text];
            parts.into_iter().chain(axes).chain(&mut m.title).chain(m.points.iter_mut().map(|point| &mut point.text)).for_each(relabel_line);
        }
        RenderSemanticModel::Requirement(m) => {
            for node in &mut m.requirements {
                held(&mut node.name);
                [&mut node.requirement_id, &mut node.risk, &mut node.verify_method, &mut node.node_type].into_iter().for_each(relabel_line);
                relabel_line(&mut node.text);
            }
            for element in &mut m.elements {
                held(&mut element.name);
                [&mut element.element_type, &mut element.doc_ref].into_iter().for_each(relabel_line);
            }
            for relation in &mut m.relationships {
                held(&mut relation.src);
                held(&mut relation.dst);
            }
        }
        RenderSemanticModel::C4(m) => {
            let text = |text: &mut C4Text| match text {
                C4Text::String(text) | C4Text::Wrapped { text: Value::String(text) } | C4Text::Value(Value::String(text)) => relabel(text),
                _ => {}
            };
            m.title.iter_mut().for_each(relabel_line);
            for shape in &mut m.shapes {
                (shape.sprite, shape.link) = (None, None);
                [Some(&mut shape.label), shape.ty.as_mut(), shape.techn.as_mut(), shape.descr.as_mut()].into_iter().flatten().for_each(text);
            }
            for boundary in &mut m.boundaries {
                (boundary.sprite, boundary.link) = (None, None);
                [Some(&mut boundary.label), boundary.ty.as_mut(), boundary.descr.as_mut()].into_iter().flatten().for_each(text);
            }
            for relation in &mut m.rels {
                (relation.sprite, relation.link) = (None, None);
                [Some(&mut relation.label), relation.techn.as_mut(), relation.descr.as_mut()].into_iter().flatten().for_each(text);
            }
        }
        RenderSemanticModel::Sankey(m) => {
            // What flows is told by the names of what it flows between.
            let name = |name: &mut String| {
                *name = name.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&");
                held(name);
            };
            m.graph.nodes.iter_mut().map(|node| &mut node.id).for_each(name);
            m.graph.links.iter_mut().flat_map(|link| [&mut link.source, &mut link.target]).for_each(name);
        }
        RenderSemanticModel::XyChart(m) => {
            let m = &mut m.semantic;
            m.title.iter_mut().for_each(relabel_line);
            for axis in [&mut m.x_axis, &mut m.y_axis] {
                match axis {
                    XyChartAxisModel::Band { title, categories } => std::iter::once(title).chain(categories).for_each(relabel_line),
                    XyChartAxisModel::Linear { title, .. } => relabel_line(title),
                }
            }
            for plot in &mut m.plots {
                plot.title.iter_mut().chain(plot.data.iter_mut().map(|(name, _)| name)).chain(&mut plot.point_labels).for_each(relabel_line);
            }
        }
        RenderSemanticModel::Block(m) => {
            m.semantic.blocks_flat.iter_mut().map(|block| &mut block.label).chain(m.semantic.edges.iter_mut().map(|edge| &mut edge.label)).for_each(relabel_line);
        }
        RenderSemanticModel::Packet(m) => m.title.iter_mut().chain(m.packet.iter_mut().flatten().map(|block| &mut block.label)).for_each(relabel_line),
        RenderSemanticModel::Kanban(m) => {
            for node in &mut m.nodes {
                node.icon = None;
                relabel(&mut node.label);
                [&mut node.ticket, &mut node.assigned].into_iter().flatten().for_each(relabel_line);
            }
        }
        RenderSemanticModel::Architecture(m) => {
            m.title.iter_mut().for_each(relabel_line);
            m.nodes.iter_mut().filter_map(|node| node.title.as_mut()).chain(m.groups.iter_mut().filter_map(|group| group.title.as_mut())).chain(m.edges.iter_mut().filter_map(|edge| edge.title.as_mut())).for_each(relabel);
        }
        RenderSemanticModel::Radar(m) => {
            m.title.iter_mut().chain(m.axes.iter_mut().map(|axis| &mut axis.label)).chain(m.curves.iter_mut().map(|curve| &mut curve.label)).for_each(relabel_line);
        }
        RenderSemanticModel::Treemap(m) => {
            let m = &mut m.semantic;
            m.title.iter_mut().chain(std::iter::once(&mut m.root.name)).chain(m.nodes.iter_mut().map(|node| &mut node.name)).for_each(relabel_line);
        }
        _ => return false,
    }
    true
}

/// A name by which others find it: every letter of it stays.
fn held(text: &mut String) {
    *text = text.chars().map(aside).collect();
}
