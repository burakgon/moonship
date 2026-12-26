//! A Plugin's icon: one SVG `path`, drawn in Moonship's colour as its
//! agents' marks are (ADR-0081).

/// The most numbers a path may have.
const LARGEST: usize = 2000;

/// The `d` of the one path of `svg`, each command and number apart by a
/// space, as Moonship's marks are read; refused where Moonship cannot draw
/// it.
pub fn path_of(svg: &str) -> Result<String, String> {
    let mut paths = svg.match_indices("<path").map(|(at, _)| &svg[at..]);
    let path = paths.next().ok_or("The icon has no path.")?;
    if paths.next().is_some() {
        return Err("The icon has more than one path.".into());
    }
    let tag = &path[..path.find('>').unwrap_or(path.len())];
    let start = tag.find(" d=\"").map(|at| at + 4).ok_or("The icon has no path.")?;
    let d = &tag[start..start + tag[start..].find('"').ok_or("The icon has no path.")?];
    let mut told: Vec<String> = Vec::new();
    let (mut numbers, mut since, mut command) = (0, 0, None::<char>);
    let mut chars = d.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c.is_ascii_alphabetic() && !matches!(c, 'e' | 'E') {
            complete(command, since)?;
            if !"MLHVCZmlhvcz".contains(c) {
                return Err(format!("The icon uses {}, which Moonship does not draw: only M, L, H, V, C and Z.", c.to_ascii_uppercase()));
            }
            told.push(c.to_string());
            (command, since) = (Some(c), 0);
        } else if c.is_ascii_digit() || matches!(c, '-' | '+' | '.') {
            let mut end = at + c.len_utf8();
            let (mut dot, mut exponent) = (c == '.', false);
            while let Some(&(next_at, next)) = chars.peek() {
                let goes_on = next.is_ascii_digit()
                    || next == '.' && !dot && !exponent
                    || matches!(next, 'e' | 'E') && !exponent
                    || matches!(next, '-' | '+') && matches!(d[..next_at].chars().last(), Some('e' | 'E'));
                if !goes_on {
                    break;
                }
                dot |= next == '.';
                exponent |= matches!(next, 'e' | 'E');
                end = next_at + next.len_utf8();
                chars.next();
            }
            let number: f64 = d[at..end].parse().map_err(|_| "The icon's path is not complete.".to_owned())?;
            if command.is_none() {
                return Err("The icon's path is not complete.".into());
            }
            numbers += 1;
            since += 1;
            if numbers > LARGEST {
                return Err(format!("The icon's path has more than {LARGEST} numbers."));
            }
            told.push(number.to_string());
        } else if !(c.is_whitespace() || c == ',') {
            return Err("The icon's path is not complete.".into());
        }
    }
    complete(command, since)?;
    Ok(told.join(" "))
}

/// Whether a command had numbers enough, in whole steps.
fn complete(command: Option<char>, numbers: usize) -> Result<(), String> {
    let step = match command.map(|c| c.to_ascii_uppercase()) {
        None | Some('Z') => return if numbers == 0 { Ok(()) } else { Err("The icon's path is not complete.".into()) },
        Some('H' | 'V') => 1,
        Some('C') => 6,
        _ => 2,
    };
    if numbers == 0 || numbers % step != 0 { Err("The icon's path is not complete.".into()) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_of_an_icon_is_told_with_every_number_apart() {
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="M12 2 4 5v6c0 5 3.4 9.3 8 11 4.6-1.7 8-6 8-11V5l-8-3Zm-1 5h2v2"/></svg>"#;
        assert_eq!(path_of(svg).unwrap(), "M 12 2 4 5 v 6 c 0 5 3.4 9.3 8 11 4.6 -1.7 8 -6 8 -11 V 5 l -8 -3 Z m -1 5 h 2 v 2");
    }

    #[test]
    fn numbers_written_close_are_read_apart() {
        assert_eq!(path_of(r#"<path d="M.5.5L1e1,-2.5e-1z"/>"#).unwrap(), "M 0.5 0.5 L 10 -0.25 z");
    }

    #[test]
    fn what_moonship_cannot_draw_is_refused() {
        assert_eq!(path_of(r#"<path d="M0 0A5 5 0 0 1 10 10Z"/>"#).unwrap_err(), "The icon uses A, which Moonship does not draw: only M, L, H, V, C and Z.");
        assert_eq!(path_of(r#"<svg><path d="M0 0Z"/><path d="M1 1Z"/></svg>"#).unwrap_err(), "The icon has more than one path.");
        assert_eq!(path_of(r#"<svg><circle r="4"/></svg>"#).unwrap_err(), "The icon has no path.");
        assert_eq!(path_of(r#"<path d="M0 0 L1"/>"#).unwrap_err(), "The icon's path is not complete.");
        let long = format!(r#"<path d="M0 0{}Z"/>"#, " L1 1".repeat(LARGEST));
        assert_eq!(path_of(&long).unwrap_err(), "The icon's path has more than 2000 numbers.");
    }
}
