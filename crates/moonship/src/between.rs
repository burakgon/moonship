//! A number held between two others that are reckoned: the height of what is
//! scrolled less that of its pane, the first and the last line of a list.
//!
//! In a pane that is low enough, or with nothing in it, the upper of the two
//! comes to lie under the lower one, and `clamp` ends the whole program there:
//! a click beside the field of a low chat closed the App, each time, with
//! everything that was open in it. So `clamp` is for two that are written down,
//! and this is for all others.

/// `v`, and no less than `low` nor more than `high`. Where `high` is under
/// `low` it is `low`: the top of a list, the edge of a window.
pub fn between<T: PartialOrd>(v: T, low: T, high: T) -> T {
    let v = if v > high { high } else { v };
    if v < low { low } else { v }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn no_two_bounds_end_the_program() {
        assert_eq!([-1, 0, 3, 7, 9].map(|v| between(v, 0, 7)), [0, 0, 3, 7, 7]);
        // The feed of a low chat: from its top to a pixel over its top.
        assert_eq!([100., 171.5, 400.].map(|y| between(y, 172., 171.)), [172.; 3]);
        assert_eq!(between(4, 5, 5), 5);
        // What is no number holds nothing back.
        assert_eq!((between(4., f64::NAN, 3.), between(4., 5., f64::NAN), between(4., f64::NAN, f64::NAN)), (3., 5., 4.));
        assert!(between(f64::NAN, 0., 1.).is_nan());
        assert_eq!(between(f64::INFINITY, 0., 1.), 1.);
    }

    /// Whether a bound is written down: a number, a name in capitals, or a
    /// sum of these. Everything else is reckoned as the program runs.
    fn written(bound: &str) -> bool {
        let bound = bound.replace(".into()", "").replace("Duration::from_secs", "").replace("Duration::from_millis", "");
        let mut words = bound.split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':'))).filter(|word| !word.is_empty());
        let mut of_type = false;
        words.all(|word| {
            let last = word.rsplit("::").next().unwrap_or_default();
            let capitals = last.starts_with(|c: char| c.is_ascii_uppercase()) && !last.contains(|c: char| c.is_ascii_lowercase());
            let fits = of_type || word == "as" || last.starts_with(|c: char| c.is_ascii_digit()) || capitals;
            of_type = word == "as";
            fits
        })
    }

    /// What is between the brackets that `text` goes on from, by its commas.
    fn bounds(text: &str) -> Vec<&str> {
        let (mut deep, mut from, mut all) = (0, 0, Vec::new());
        for (at, c) in text.char_indices() {
            match c {
                '(' | '[' | '{' => deep += 1,
                ')' | ']' | '}' if deep == 0 => {
                    all.push(text[from..at].trim());
                    break;
                }
                ')' | ']' | '}' => deep -= 1,
                ',' if deep == 0 => {
                    all.push(text[from..at].trim());
                    from = at + 1;
                }
                _ => {}
            }
        }
        all.retain(|bound| !bound.is_empty());
        all
    }

    /// Every `clamp` of what Moonship is made of has two bounds that are
    /// written down. One that is reckoned has to go through `between`.
    #[test]
    fn nothing_is_clamped_between_two_bounds_that_are_reckoned() {
        fn walk(folder: &Path, seen: &mut usize, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).unwrap().flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if path.is_dir() {
                    if !["tests", "examples"].contains(&name.as_str()) {
                        walk(&path, seen, found);
                    }
                    continue;
                }
                if !name.ends_with(".rs") || name == "between.rs" {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                // What a file's own tests do is theirs.
                let code = text.split("\n#[cfg(test)]\nmod tests").next().unwrap_or_default();
                for (at, _) in code.match_indices(".clamp(") {
                    let (line, number) = (code[..at].rsplit('\n').next().unwrap_or_default(), code[..at].matches('\n').count() + 1);
                    let bounds = bounds(&code[at + ".clamp(".len()..]);
                    // One of another kind, as the place of a cursor has, takes one.
                    if line.trim_start().starts_with("//") || bounds.len() != 2 {
                        continue;
                    }
                    *seen += 1;
                    if !bounds.iter().all(|bound| written(bound)) {
                        found.push(format!("{}:{number}: clamp({})", path.display(), bounds.join(", ")));
                    }
                }
            }
        }
        assert!(written("0.") && written("size::LEAST") && written("i16::MIN.into()") && written("3 * CHUNK") && written("u32::MAX as i64") && written("Duration::from_secs(5)") && written("WORDS.0"));
        assert!(!written("most") && !written("px(LEAST)") && !written("layout.most") && !written("*FONT_SIZES.start()") && !written("self.px(8.)"));
        assert_eq!(bounds("0., (high - f(a, b)).max(0.)) + 1"), ["0.", "(high - f(a, b)).max(0.)"]);
        let (mut seen, mut found) = (0, Vec::new());
        walk(&Path::new(env!("CARGO_MANIFEST_DIR")).join(".."), &mut seen, &mut found);
        assert!(seen > 20, "only {seen} were looked at: this shows nothing");
        assert!(found.is_empty(), "these end the program where their bounds come to lie the wrong way round, and have to go through crate::between:\n{}", found.join("\n"));
    }
}
