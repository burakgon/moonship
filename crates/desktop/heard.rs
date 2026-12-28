//! What a window tells the system of what is in it, for a screen reader.
//! The window draws all it shows itself, so the system knows of none of it
//! but by this: each thing by its name, what it is, where it is and how it
//! stands. Only while somebody hears (`View::is_heard`).

/// What a thing is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Words to be read.
    Words,
    Heading,
    Button,
    Link,
    Picture,
    /// Where one writes: its words are its value.
    Field,
}

/// One thing in the window.
#[derive(Clone, Debug, PartialEq)]
pub struct Heard {
    /// By which it is known again as the window tells of it anew, and by
    /// which a press on it is told ([`super::Event::Heard`]).
    pub key: String,
    pub part: Part,
    pub name: String,
    pub value: String,
    /// Where it is: from the window's top left, its width and its height, in
    /// pixels.
    pub place: [i32; 4],
    /// Of what opens and shuts, whether it stands open.
    pub open: Option<bool>,
    /// It is the one that is chosen, as the row of what is in front.
    pub chosen: bool,
    /// It has the keyboard.
    pub keys: bool,
    /// Of a field, where its caret is, and how much is chosen from there on,
    /// both in characters.
    pub caret: (usize, usize),
}

impl Heard {
    pub fn new(key: impl Into<String>, part: Part, name: impl Into<String>, place: [i32; 4]) -> Heard {
        Heard { key: key.into(), part, name: name.into(), value: String::new(), place, open: None, chosen: false, keys: false, caret: (0, 0) }
    }
}

impl std::fmt::Display for Heard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [x, y, wide, high] = self.place;
        write!(f, "{:?} {x} {y} {wide} {high}", self.part)?;
        if let Some(open) = self.open {
            f.write_str(if open { " open" } else { " shut" })?;
        }
        for (is, word) in [(self.chosen, " chosen"), (self.keys, " keys")] {
            f.write_str(if is { word } else { "" })?;
        }
        write!(f, " {}", self.name.replace('\n', "⏎"))?;
        if self.part == Part::Field { write!(f, " | {}", self.value.replace('\n', "⏎")) } else { Ok(()) }
    }
}

/// How often at most what stands in a window is told anew, but for the
/// keyboard, which is told at once.
pub const TOLD: std::time::Duration = std::time::Duration::from_millis(250);
