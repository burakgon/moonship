//! How the windows stand, kept on the disk: at the next start each of a
//! project or of a workspace is there again as it was.
use crate::app::sidebar::{Holds, Shape};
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
    /// The Terminal in front in it.
    pub front: Option<u32>,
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
        let words: [&str; 9] = [
            &self.computer,
            kind,
            of,
            if hidden { "away" } else { "list" },
            &width.to_string(),
            panel.map_or("by width", |open| if open { "panel" } else { "away" }),
            &panel_width.to_string(),
            &self.front.map(|id| id.to_string()).unwrap_or_default(),
            &self.name,
        ];
        format!("[{}]\n", words.map(json::quoted).join(","))
    }

    fn of_line(line: &str) -> Option<Stands> {
        let Kind::Array(words) = json::parse(line)?.kind else { return None };
        let words: Vec<&str> = words.iter().map(|word| word.as_str()).collect::<Option<_>>()?;
        let [computer, kind, of, list, width, panel, panel_width, front, name] = words[..] else { return None };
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
        Some(Stands { computer: computer.to_owned(), holds, name: name.to_owned(), shape, front: front.parse().ok() })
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
        let main = Stands { front: Some(12), ..stands("local", Holds::Everything, "") };
        // A folder and a name can have anything in them.
        let odd = stands("local", Holds::Project("/code/a\tb\n“c” \"d\"\\".into()), "a\tb\n“c”");
        let far = Stands { shape: Shape { hidden: false, width: 300., panel: Some(false), panel_width: 280. }, front: Some(4_000_000_000), ..stands("studio", Holds::Workspace("w-1".into()), "Fix login") };
        let open = Stands { shape: Shape { panel: Some(true), ..far.shape }, ..odd.clone() };
        let all = [main.clone(), odd, far, open];
        let text = text(&all);
        assert_eq!(text.lines().count(), all.len());
        assert_eq!(read(&text), all);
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
