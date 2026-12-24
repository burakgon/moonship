//! How the windows stand, kept on the disk: at the next start each of a
//! project or of a workspace is there again as it was.
use crate::app::sidebar::{Holds, Shape, parts::TabPlace};
use crate::json::{self, Kind};

/// How one of them stands.
#[derive(Debug, Clone, PartialEq)]
pub struct Stands {
    /// The computer it shows, by its name.
    pub computer: String,
    pub holds: Holds,
    /// What that is called in the list: to say what is gone by then.
    pub name: String,
    pub shape: Shape,
    pub front: Option<InFront>,
}

/// What a window has in front, as the next start finds it again.
#[derive(Debug, Clone, PartialEq)]
pub struct InFront {
    /// The Terminal by its number, and the Keeper that gave it that.
    pub terminal: u32,
    pub keeper: String,
    /// Where it stands: under another Keeper, as after the computer was
    /// restarted, the number is another one's.
    pub place: Option<TabPlace>,
}

impl Stands {
    pub fn is(&self, computer: &str, holds: &Holds) -> bool {
        self.computer == computer && self.holds == *holds
    }

    fn line(&self) -> String {
        let (kind, of) = match &self.holds {
            Holds::Everything => ("everything", ""),
            Holds::Project(root) => ("project", root.as_str()),
            Holds::Workspace(id) => ("workspace", id.as_str()),
        };
        let Shape { hidden, width, panel, panel_width } = self.shape;
        let (keeper, place) = self.front.as_ref().map_or(("", None), |front| (&front.keeper, front.place.as_ref()));
        let number = |at: Option<usize>| at.map(|at| at.to_string()).unwrap_or_default();
        let words: [&str; 13] = [
            &self.computer,
            kind,
            of,
            if hidden { "away" } else { "list" },
            &width.to_string(),
            panel.map_or("by width", |open| if open { "panel" } else { "away" }),
            &panel_width.to_string(),
            &number(self.front.as_ref().map(|front| front.terminal as usize)),
            &self.name,
            keeper,
            place.map_or("", |(workspace, ..)| workspace),
            &number(place.map(|(_, tab, _)| *tab)),
            &number(place.map(|(.., pane)| *pane)),
        ];
        format!("[{}]\n", words.map(json::quoted).join(","))
    }

    /// What a later version adds at the end is left unread.
    fn of_line(line: &str) -> Option<Stands> {
        let Kind::Array(words) = json::parse(line)?.kind else { return None };
        let words: Vec<&str> = words.iter().map(|word| word.as_str()).collect::<Option<_>>()?;
        let [computer, kind, of, list, width, panel, panel_width, front, name, keeper, workspace, tab, pane, ..] = words[..] else { return None };
        let holds = match kind {
            "everything" => Holds::Everything,
            "project" => Holds::Project(of.to_owned()),
            "workspace" => Holds::Workspace(of.to_owned()),
            _ => return None,
        };
        let points = |said: &str| said.parse::<f64>().ok().filter(|points| points.is_finite());
        let panel = match panel {
            "panel" => Some(true),
            "away" => Some(false),
            _ => None,
        };
        let shape = Shape { hidden: list == "away", width: points(width)?, panel, panel_width: points(panel_width)? };
        let place = || Some((workspace.to_owned(), tab.parse().ok()?, pane.parse().ok()?));
        let front = front.parse().ok().map(|terminal| InFront { terminal, keeper: keeper.to_owned(), place: place() });
        Some(Stands { computer: computer.to_owned(), holds, name: name.to_owned(), shape, front })
    }
}

/// The main window first, and nothing where there is no other: a line each.
pub fn text(windows: &[Stands]) -> String {
    match windows.iter().any(|stands| stands.holds != Holds::Everything) {
        true => windows.iter().map(Stands::line).collect(),
        false => String::new(),
    }
}

/// What the text tells. A line that says nothing is left out.
pub fn read(text: &str) -> Vec<Stands> {
    text.lines().filter_map(Stands::of_line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stands(computer: &str, holds: Holds, name: &str) -> Stands {
        let shape = Shape { hidden: true, width: 246., panel: None, panel_width: 320.5 };
        Stands { computer: computer.into(), holds, name: name.into(), shape, front: None }
    }

    #[test]
    fn what_is_kept_of_the_windows_is_read_again_as_it_was() {
        let front = |terminal, place| Some(InFront { terminal, keeper: "7 1766600000000001".into(), place });
        let main = Stands { front: front(12, Some(("w-2".into(), 3, 1))), ..stands("local", Holds::Everything, "") };
        // A folder and a name can have anything in them.
        let odd = stands("local", Holds::Project("/code/a\tb\n“c” \"d\"\\".into()), "a\tb\n“c”");
        let far = Stands { shape: Shape { hidden: false, width: 300., panel: Some(false), panel_width: 280. }, front: front(4_000_000_000, None), ..stands("studio", Holds::Workspace("w-1".into()), "Fix login") };
        let open = Stands { shape: Shape { panel: Some(true), ..far.shape }, ..odd.clone() };
        let all = [main.clone(), odd, far, open];
        let text = text(&all);
        assert_eq!(text.lines().count(), all.len());
        assert_eq!(read(&text), all);
        // A later version can have more to say of each.
        assert_eq!(read(&text.replace("]\n", ",\"more\"]\n")), all);
        // Nothing is kept of the main window alone, as for who has no other.
        assert_eq!(super::text(&[main]), "");
        assert_eq!(read(""), []);
    }

    #[test]
    fn a_line_that_says_nothing_is_no_window() {
        let good = text(&[stands("local", Holds::Workspace("w".into()), "Fix")]);
        for bad in ["", "[]", "{}", "[\"local\"]", &good.replace("workspace", "screen"), &good.replace("246", "NaN"), &good.replace("246", "wide"), &good[..good.len() / 2]] {
            assert_eq!(read(bad), [], "{bad}");
        }
        // And holds up none after it.
        assert_eq!(read(&format!("half a li\n{good}")).len(), 1);
    }
}
