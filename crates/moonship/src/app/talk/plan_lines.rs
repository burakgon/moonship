//! Which lines of its Markdown each row of a laid out plan shows, and the
//! room under some of them for the cards of its notes. A plan is written
//! first and gets its notes after: it is laid out as any answer is, and then
//! cut under a line and moved apart, so that a note opened and closed again
//! leaves every row as it was.

use super::markdown::{self, Block, Place};
use super::text::{Deco, Laid};

/// The room a table's cells keep over their words and under them.
const CELL: f64 = 6.;
/// How near two edges are one.
const NEAR: f64 = 0.01;

/// Where lines of the source stand, counted from 0, in points from the top
/// of the text: most often one line, on as many rows as it has.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Strip {
    pub from: usize,
    pub to: usize,
    pub y: f64,
    pub height: f64,
}

impl Strip {
    pub fn foot(&self) -> f64 {
        self.y + self.height
    }
}

/// Room for the card of note `id`, under line `under` of the source.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    pub id: u64,
    pub under: usize,
    pub height: f64,
}

/// The lines of a plan that is laid out, and the room under them with where
/// each begins.
#[derive(Debug, Clone, Default)]
pub struct Lines {
    pub strips: Vec<Strip>,
    pub rooms: Vec<(Room, f64)>,
}

impl Lines {
    /// The lines nearest to `y`.
    pub fn at(&self, y: f64) -> Option<&Strip> {
        let far = |strip: &Strip| (strip.y - y).max(y - strip.foot()).max(0.);
        self.strips.iter().min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// Whether `y` is where a card is.
    pub fn in_room(&self, y: f64) -> bool {
        self.rooms.iter().any(|(room, top)| (*top..top + room.height).contains(&y))
    }
}

/// The tables among `blocks`, each by its first and last line.
fn tables(blocks: &[Block], places: &[Place], out: &mut Vec<(usize, usize)>) {
    for (block, place) in blocks.iter().zip(places) {
        match block {
            Block::Table { .. } => out.push((place.from, place.to)),
            Block::Quote(inner) | Block::Callout { blocks: inner, .. } | Block::Folded { blocks: inner, .. } => tables(inner, &place.within, out),
            Block::List { items, .. } => items.iter().zip(&place.within).for_each(|(item, place)| tables(&item.blocks, &place.within, out)),
            Block::Notes(notes) => notes.iter().zip(&place.within).for_each(|(note, place)| tables(&note.blocks, &place.within, out)),
            _ => {}
        }
    }
}

/// The innermost of `places` that line `line` is in, by its first and last.
fn innermost(places: &[Place], line: usize) -> Option<(usize, usize)> {
    let place = places.iter().find(|place| (place.from..=place.to).contains(&line))?;
    innermost(&place.within, line).or(Some((place.from, place.to)))
}

/// The lines of `text` as `laid` shows them, from the top. A line without
/// words has none: a blank one, a rule, a fence. What is drawn on lines of
/// its own stands for all those it was written on.
pub fn strips(laid: &Laid, text: &str) -> Vec<Strip> {
    let (blocks, places) = markdown::placed(text, false);
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(at, _)| at + 1)).collect();
    let line_at = |at: usize| starts.partition_point(|start| *start <= at).saturating_sub(1);
    let mut within = Vec::new();
    tables(&blocks, &places, &mut within);
    let mut out: Vec<Strip> = Vec::new();
    for line in &laid.lines {
        let (Some(first), Some(last)) = (line.runs.first(), line.runs.last()) else { continue };
        let (mut from, mut to) = (line_at(first.src), line_at(last.src));
        let (mut top, mut foot) = (line.y, line.y + line.height);
        if first.drawn.as_ref().is_some_and(|drawn| drawn.alone()) {
            (from, to) = innermost(&places, from).unwrap_or((from, to));
            // A diagram with the box it stands in.
            for deco in &laid.decos {
                if let Deco::Fill { y, height, radius, .. } = deco
                    && *radius > 1.
                    && *y <= top
                    && y + height >= foot
                {
                    (top, foot) = (*y, y + height);
                }
            }
        } else if within.iter().any(|(first, last)| (*first..=*last).contains(&from)) {
            (top, foot) = (top - CELL, foot + CELL);
        }
        match out.last_mut().filter(|before| before.from == from) {
            // It goes on in another row, or in the table's next cell.
            Some(before) => {
                let (y, foot) = (before.y.min(top), before.foot().max(foot));
                (before.y, before.height, before.to) = (y, foot - y, before.to.max(to));
            }
            None => out.push(Strip { from, to: to.max(from), y: top, height: foot - top }),
        }
    }
    out
}

/// `laid`, whose lines are `strips`, with `rooms` under them. Those under one
/// line stand in their order.
pub fn with_rooms(laid: &Laid, strips: &[Strip], rooms: &[Room]) -> Laid {
    let foot = |under: usize| strips[..strips.partition_point(|strip| strip.from <= under)].last().map_or(0., Strip::foot);
    let mut cuts: Vec<(f64, Room)> = rooms.iter().map(|room| (foot(room.under), *room)).collect();
    cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
    // How far down goes what begins at `y`, and how much higher is what
    // reaches over a cut.
    let down = |y: f64| cuts.iter().filter(|(cut, _)| *cut <= y + NEAR).map(|(_, room)| room.height).sum::<f64>();
    let more = |y: f64, height: f64| cuts.iter().filter(|(cut, _)| *cut > y + NEAR && *cut < y + height - NEAR).map(|(_, room)| room.height).sum::<f64>();
    let mut out = laid.clone();
    for line in &mut out.lines {
        line.y += down(line.y);
    }
    for deco in &mut out.decos {
        match deco {
            Deco::Fill { y, height, .. } => (*y, *height) = (*y + down(*y), *height + more(*y, *height)),
            Deco::Word { y, .. } | Deco::Check { y, .. } | Deco::Copy { y, .. } | Deco::Named { y, .. } | Deco::Does { y, .. } | Deco::Table { y, .. } | Deco::Page { y, .. } | Deco::Part { y, .. } | Deco::Sign { y, .. } => *y += down(*y),
            Deco::Drawn { y, page, .. } => (*y, *page) = (*y + down(*y), *page + down(*page)),
        }
    }
    for pan in &mut out.pans {
        (pan.y, pan.height) = (pan.y + down(pan.y), pan.height + more(pan.y, pan.height));
    }
    for head in &mut out.heads {
        head.moved(&down, &more);
    }
    for ([_, y, ..], _) in &mut out.drawings.copies {
        *y += down(*y);
    }
    let all: f64 = rooms.iter().map(|room| room.height).sum();
    out.height += all;
    // Never folded for its notes: they are no part of how long it is.
    out.drawings.taller += all;
    let mut before = 0.;
    let placed = cuts.iter().map(|(cut, room)| {
        let y = cut + before;
        before += room.height;
        (*room, y)
    });
    out.plan = Some(Box::new(Lines { rooms: placed.collect(), strips: strips.iter().map(|strip| Strip { y: strip.y + down(strip.y), ..*strip }).collect() }));
    out
}

#[cfg(test)]
mod tests {
    use super::super::drawing::{self, What, tests::said};
    use super::super::text::{Ink, Line, markdown as laid_out};
    use super::*;

    fn lines(text: &str, room: f64) -> (Laid, Vec<Strip>) {
        let laid = laid_out(text, false, room, Ink::Label);
        let strips = strips(&laid, text);
        (laid, strips)
    }

    fn words(line: &Line) -> String {
        line.runs.iter().map(|run| run.text.as_str()).collect()
    }

    /// What stands in a strip, as it is read.
    fn within(laid: &Laid, strip: &Strip) -> String {
        laid.lines.iter().filter(|line| line.y >= strip.y - NEAR && line.y + line.height <= strip.foot() + NEAR).map(words).collect::<Vec<_>>().join("|")
    }

    #[test]
    fn a_line_of_a_plan_stands_where_its_words_are_in_a_block_of_any_kind() {
        let text = "# Plan\n\nRead it\nthen **change** it.\n\n1. One\n2. Two\n   goes on\n\n> Quoted\n\n---\n\n```sh\n\tls\n\nrm\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- [ ] Last";
        for text in [text.to_owned(), text.replace('\n', "\r\n")] {
            let (laid, strips) = lines(&text, 600.);
            let read: Vec<(usize, String)> = strips.iter().map(|strip| (strip.from, within(&laid, strip))).collect();
            let read: Vec<(usize, &str)> = read.iter().map(|(from, words)| (*from, words.as_str())).collect();
            // Each by the line it is on in the source, whatever is before it
            // there: the blank ones, the rule and the fences have none.
            assert_eq!(
                read,
                [(0, "Plan"), (2, "Read it"), (3, "then change it."), (5, "One"), (6, "Two"), (7, "goes on"), (9, "Quoted"), (14, "    ls"), (16, "rm"), (19, "a|b"), (21, "1|2"), (23, "Last")]
            );
            assert!(strips.iter().all(|strip| strip.from == strip.to));
            assert!(strips.windows(2).all(|two| two[0].foot() <= two[1].y + NEAR), "{strips:?}");
            // A row of a table with the room its cells have.
            assert_eq!(strips[10].height, 20. + 2. * CELL);
        }
    }

    #[test]
    fn a_line_on_several_rows_is_one_and_the_pointer_finds_the_nearest() {
        let text = "A line that is much longer than the column is wide\n\nand another";
        let (laid, strips) = lines(text, 120.);
        assert!(laid.lines.len() > 3 && strips.len() == 2, "{strips:?}");
        assert_eq!((strips[0].y, strips[0].height), (0., 22. * (laid.lines.len() - 1) as f64));
        let lines = Lines { strips: strips.clone(), rooms: vec![] };
        let at = |y: f64| lines.at(y).unwrap().from;
        let gap = (strips[0].foot(), strips[1].y);
        assert_eq!([at(-40.), at(30.), at(gap.0 + 1.), at(gap.1 - 1.), at(gap.1 + 3.), at(9000.)], [0, 0, 0, 2, 2, 2]);
        assert!(Lines::default().at(3.).is_none());
    }

    #[test]
    fn what_is_drawn_on_lines_of_its_own_stands_for_all_it_was_written_on() {
        said(What::Diagram, "gantt\n  plan :1d", Ok((300., 120.)));
        said(What::Block, "p = q", Ok((80., 24.)));
        let text = "Before\n\n```mermaid\ngantt\n  plan :1d\n```\n\n$$\np = q\n$$\n\nAfter";
        let laid = drawing::markdown(text, false, 600., Ink::Label, &Default::default());
        let strips = strips(&laid, text);
        assert_eq!(strips.iter().map(|strip| (strip.from, strip.to)).collect::<Vec<_>>(), [(0, 0), (2, 5), (7, 9), (11, 11)]);
        // The diagram with the box around it, so that a card stands under
        // the box and not in it.
        let boxed = laid.decos.iter().find_map(|deco| match deco {
            Deco::Fill { y, height, radius, .. } if *radius > 1. => Some((*y, y + height)),
            _ => None,
        });
        assert_eq!(boxed, Some((strips[1].y, strips[1].foot())));
    }

    /// Where everything is that is drawn.
    fn places(laid: &Laid) -> Vec<(f64, f64)> {
        let lines = laid.lines.iter().map(|line| (line.y, line.height));
        let decos = laid.decos.iter().map(|deco| match deco {
            Deco::Fill { y, height, .. } | Deco::Word { y, height, .. } | Deco::Copy { y, height, .. } | Deco::Named { y, height, .. } | Deco::Does { y, height, .. } | Deco::Table { y, height, .. } | Deco::Page { y, height, .. } | Deco::Part { y, height, .. } => (*y, *height),
            Deco::Check { y, .. } | Deco::Sign { y, .. } => (*y, 0.),
            Deco::Drawn { y, page, high, .. } => (*y, page + high - y),
        });
        lines.chain(decos).chain(laid.pans.iter().map(|pan| (pan.y, pan.height))).collect()
    }

    #[test]
    fn room_under_a_line_moves_what_is_under_it_and_nothing_else() {
        let text = "One\nTwo\n\n> Three\n> Four\n\n```\nfive\nsix\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\nSeven";
        let (laid, strips) = lines(text, 600.);
        let of = |from: usize| strips.iter().find(|strip| strip.from == from).copied().unwrap();
        let room = |id: u64, under: usize, height: f64| Room { id, under, height };
        // None: all as it was.
        let none = with_rooms(&laid, &strips, &[]);
        assert_eq!((places(&none), none.height), (places(&laid), laid.height));
        assert_eq!(none.plan.as_ref().unwrap().strips, strips);

        // Under a line of a quote and of a block of code: its bar and its box
        // go on beside the card, and all under them goes down.
        for (under, name) in [(3, "quote"), (7, "code")] {
            let cut = of(under).foot();
            let apart = with_rooms(&laid, &strips, &[room(1, under, 50.)]);
            for ((was, high), (now, higher)) in places(&laid).into_iter().zip(places(&apart)) {
                let over = was < cut - NEAR;
                assert_eq!(now, if over { was } else { was + 50. }, "{name} at {was}");
                assert_eq!(higher, if over && was + high > cut + NEAR { high + 50. } else { high }, "{name} at {was}");
            }
            assert!(places(&laid).iter().any(|(y, height)| *y < cut && y + height > cut + NEAR), "{name}: something reaches over the card");
            assert_eq!((apart.height, apart.drawings.taller), (laid.height + 50., laid.drawings.taller + 50.));
        }

        // Two under one line stand in their order, one of a line without
        // words under the line before it, and one after the last at the end.
        let rooms = [room(4, 99, 5.), room(1, 1, 10.), room(2, 1, 20.), room(3, 2, 40.)];
        let apart = with_rooms(&laid, &strips, &rooms);
        let lines = apart.plan.as_ref().unwrap();
        let (two, seven) = (of(1).foot(), of(15).foot());
        assert_eq!(lines.rooms, [(rooms[1], two), (rooms[2], two + 10.), (rooms[3], two + 30.), (rooms[0], seven + 70.)]);
        assert!([two, two + 69., seven + 74.].iter().all(|y| lines.in_room(*y)) && !lines.in_room(two - 1.) && !lines.in_room(two + 70.));
        // What is in sight says itself which lines it shows.
        assert_eq!(lines.at(of(3).y + 71.).map(|strip| strip.from), Some(3));
        assert_eq!(lines.strips.iter().map(|strip| within(&apart, strip)).collect::<Vec<_>>(), strips.iter().map(|strip| within(&laid, strip)).collect::<Vec<_>>());
    }
}
