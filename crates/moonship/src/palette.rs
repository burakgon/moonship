//! Terminal color palettes, read from Ghostty and iTerm2 theme files and
//! written as Ghostty theme files.

use std::collections::BTreeMap;
use std::fmt::Write;

use desktop::color::{ColorSpace, to_srgb};
use desktop::plist::{self, Value};

/// An opaque sRGB color: red, green, blue.
pub type Rgb = [u8; 3];

/// A terminal's colors as a theme file gives them; what it leaves out is
/// `None`, for Moonship's theme to fill in.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Palette {
    pub background: Option<Rgb>,
    pub foreground: Option<Rgb>,
    pub cursor: Option<Rgb>,
    pub cursor_text: Option<Rgb>,
    pub selection_background: Option<Rgb>,
    pub selection_foreground: Option<Rgb>,
    /// Indexed colors, 0 to 255, that the file sets.
    pub indexed: BTreeMap<u8, Rgb>,
}

impl Palette {
    /// A Ghostty theme file: each problem with its line, counted from 1.
    pub fn from_ghostty(text: &str) -> Result<Palette, Vec<(usize, String)>> {
        // Ghostty skips a leading UTF-8 BOM before reading lines.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut palette = Palette::default();
        let mut problems = Vec::new();
        for (index, raw_line) in text.lines().enumerate() {
            let line_no = index + 1;
            let line = raw_line.trim_matches([' ', '\t', '\r']);
            // Only lines whose first non-whitespace byte is `#` are comments;
            // `#` later on a line belongs to the value (such as `#rrggbb`).
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((raw_key, raw_value)) = line.split_once('=') else {
                problems.push((line_no, format!("not a setting: {line:?}; a setting is a name, =, and a value")));
                continue;
            };
            let key = raw_key.trim_matches([' ', '\t']);
            if key.is_empty() {
                problems.push((line_no, format!("missing key before `=` in {line:?}")));
                continue;
            }
            let mut value = raw_value.trim_matches([' ', '\t']);
            // Ghostty strips one matching pair of outer double quotes without
            // unescaping.
            if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
                value = &value[1..value.len() - 1];
            }
            // Empty values reset a key to its default (`None` here).
            if value.is_empty() {
                match key {
                    "background" => palette.background = None,
                    "foreground" => palette.foreground = None,
                    "cursor-color" => palette.cursor = None,
                    "cursor-text" => palette.cursor_text = None,
                    "selection-background" => palette.selection_background = None,
                    "selection-foreground" => palette.selection_foreground = None,
                    "palette" => palette.indexed.clear(),
                    _ => {}
                }
                continue;
            }
            let result = match key {
                "background" => parse_hex_color(value).map(|c| palette.background = Some(c)),
                "foreground" => parse_hex_color(value).map(|c| palette.foreground = Some(c)),
                "cursor-color" => parse_terminal_color(value).map(|c| palette.cursor = c),
                "cursor-text" => parse_terminal_color(value).map(|c| palette.cursor_text = c),
                "selection-background" => parse_terminal_color(value).map(|c| palette.selection_background = c),
                "selection-foreground" => parse_terminal_color(value).map(|c| palette.selection_foreground = c),
                "palette" => parse_palette_entry(value).map(|(i, c)| {
                    palette.indexed.insert(i, c);
                }),
                // A theme file may be a full Ghostty config; non-color keys are ignored.
                _ => Ok(()),
            };
            if let Err(problem) = result {
                problems.push((line_no, problem));
            }
        }
        if problems.is_empty() { Ok(palette) } else { Err(problems) }
    }

    /// An iTerm2 `.itermcolors` file.
    pub fn from_iterm(bytes: &[u8]) -> Result<Palette, String> {
        let root = plist::parse(bytes)?;
        let Value::Dict(entries) = root else {
            return Err("iTerm2 theme must be a property list dictionary".into());
        };
        Self::from_iterm_entries(&entries)
    }

    /// The colors of an iTerm2 theme or profile, as its dictionary has them.
    pub fn from_iterm_entries(entries: &[(String, Value)]) -> Result<Palette, String> {
        let mut palette = Palette::default();
        for (key, value) in entries {
            match key.as_str() {
                "Background Color" => palette.background = Some(parse_iterm_color(key, value)?),
                "Foreground Color" => palette.foreground = Some(parse_iterm_color(key, value)?),
                "Cursor Color" => palette.cursor = Some(parse_iterm_color(key, value)?),
                "Cursor Text Color" => palette.cursor_text = Some(parse_iterm_color(key, value)?),
                "Selection Color" => palette.selection_background = Some(parse_iterm_color(key, value)?),
                "Selected Text Color" => palette.selection_foreground = Some(parse_iterm_color(key, value)?),
                other => {
                    if let Some(index) = parse_iterm_ansi_index(other) {
                        palette.indexed.insert(index, parse_iterm_color(key, value)?);
                    }
                }
            }
        }
        Ok(palette)
    }

    /// The palette as a Ghostty theme file, which `from_ghostty` reads back
    /// to the same palette.
    pub fn to_ghostty(&self) -> String {
        let mut out = String::new();
        for (&index, &[r, g, b]) in &self.indexed {
            let _ = writeln!(out, "palette = {index}=#{r:02x}{g:02x}{b:02x}");
        }
        for (name, color) in [
            ("background", self.background),
            ("foreground", self.foreground),
            ("cursor-color", self.cursor),
            ("cursor-text", self.cursor_text),
            ("selection-background", self.selection_background),
            ("selection-foreground", self.selection_foreground),
        ] {
            if let Some([r, g, b]) = color {
                let _ = writeln!(out, "{name} = #{r:02x}{g:02x}{b:02x}");
            }
        }
        out
    }
}

/// Parses a Ghostty `TerminalColor`: `cell-foreground` and `cell-background`
/// leave the slot `None`, and anything else must be a hex color.
fn parse_terminal_color(value: &str) -> Result<Option<Rgb>, String> {
    if value == "cell-foreground" || value == "cell-background" {
        return Ok(None);
    }
    parse_hex_color(value).map(Some)
}

/// Parses Ghostty's `palette` entry `N=COLOR`.
fn parse_palette_entry(value: &str) -> Result<(u8, Rgb), String> {
    let Some((raw_index, raw_color)) = value.split_once('=') else {
        return Err(format!("palette entry {value:?} must be index=color, such as 0=#rrggbb"));
    };
    let index = parse_palette_index(raw_index)?;
    let color = parse_hex_color(raw_color)?;
    Ok((index, color))
}

/// Parses a palette index 0 to 255 following Zig's `std.fmt.parseInt(u8, s, 0)`,
/// which Ghostty uses: optional sign, `0b`/`0o`/`0x` base prefixes (case
/// insensitive), internal `_` separators, and decimal otherwise.
fn parse_palette_index(raw: &str) -> Result<u8, String> {
    let trimmed = raw.trim_matches([' ', '\t']);
    if trimmed.is_empty() {
        return Err("missing palette index before `=`".into());
    }
    let (negative, rest) = if let Some(rest) = trimmed.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = trimmed.strip_prefix('+') {
        (false, rest)
    } else {
        (false, trimmed)
    };
    if rest.is_empty() {
        return Err(format!("invalid palette index {trimmed:?}"));
    }
    let (base, digits) = if rest.len() > 2 && rest.starts_with('0') {
        match rest.as_bytes()[1] {
            b'b' | b'B' => (2u32, &rest[2..]),
            b'o' | b'O' => (8u32, &rest[2..]),
            b'x' | b'X' => (16u32, &rest[2..]),
            _ => (10u32, rest),
        }
    } else {
        (10u32, rest)
    };
    if digits.starts_with('_') || digits.ends_with('_') {
        return Err(format!("invalid palette index {trimmed:?}"));
    }
    let mut value: u8 = 0;
    let mut saw_digit = false;
    let mut overflow = false;
    for b in digits.bytes() {
        if b == b'_' {
            continue;
        }
        let Some(digit) = char::from(b).to_digit(base) else {
            return Err(format!("invalid palette index {trimmed:?}"));
        };
        saw_digit = true;
        if negative {
            if digit != 0 {
                overflow = true;
            }
            continue;
        }
        match value.checked_mul(base as u8).and_then(|v| v.checked_add(digit as u8)) {
            Some(next) => value = next,
            None => overflow = true,
        }
    }
    if !saw_digit {
        return Err(format!("invalid palette index {trimmed:?}"));
    }
    if overflow {
        return Err(format!("palette index {trimmed:?} is out of range (0 to 255)"));
    }
    Ok(value)
}

/// Parses every hex color form Ghostty accepts: `#rgb`, `#rrggbb`, `#rrrgggbbb`,
/// `#rrrrggggbbbb`, `rgb`, `rrggbb`, and `rgb:<r>/<g>/<b>` (1 to 4 hex digits
/// per channel). X11 color names are rejected.
fn parse_hex_color(value: &str) -> Result<Rgb, String> {
    let input = value.trim_matches([' ', '\t']);
    if let Some(hex) = input.strip_prefix('#') {
        if hex.is_ascii() {
            let parsed = match hex.len() {
                3 => parse_triplet(&hex[0..1], &hex[1..2], &hex[2..3]),
                6 => parse_triplet(&hex[0..2], &hex[2..4], &hex[4..6]),
                9 => parse_triplet(&hex[0..3], &hex[3..6], &hex[6..9]),
                12 => parse_triplet(&hex[0..4], &hex[4..8], &hex[8..12]),
                _ => None,
            };
            if let Some(rgb) = parsed {
                return Ok(rgb);
            }
        }
    } else {
        if input.is_ascii() {
            let parsed = match input.len() {
                3 => parse_triplet(&input[0..1], &input[1..2], &input[2..3]),
                6 => parse_triplet(&input[0..2], &input[2..4], &input[4..6]),
                _ => None,
            };
            if let Some(rgb) = parsed {
                return Ok(rgb);
            }
        }
        if let Some(rest) = input.strip_prefix("rgb:") {
            let mut parts = rest.split('/');
            if let (Some(r), Some(g), Some(b), None) = (parts.next(), parts.next(), parts.next(), parts.next())
                && let Some(rgb) = parse_triplet(r, g, b)
            {
                return Ok(rgb);
            }
        }
    }
    Err(format!("not a color: {input:?}; colors are written as #rrggbb"))
}

fn parse_triplet(r: &str, g: &str, b: &str) -> Option<Rgb> {
    Some([hex_channel(r)?, hex_channel(g)?, hex_channel(b)?])
}

/// Scales 1, 2, 3, or 4 hex digits to 8 bits, matching Ghostty's `RGB.fromHex`.
fn hex_channel(digits: &str) -> Option<u8> {
    let divisor: u32 = match digits.len() {
        1 => 0xf,
        2 => 0xff,
        3 => 0xfff,
        4 => 0xffff,
        _ => return None,
    };
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let raw = u32::from_str_radix(digits, 16).ok()?;
    Some((raw * 255 / divisor) as u8)
}

/// Parses an iTerm2 `"Ansi 0 Color"` .. `"Ansi 15 Color"` key name.
fn parse_iterm_ansi_index(key: &str) -> Option<u8> {
    let digits = key.strip_prefix("Ansi ")?.strip_suffix(" Color")?;
    let index: u8 = digits.parse().ok()?;
    (index < 16 && index.to_string() == digits).then_some(index)
}

/// Decodes one iTerm2 color dictionary into an 8-bit sRGB color.
///
/// Matches iTerm2 (`NSDictionary+iTerm.m`): missing `Color Space` defaults to
/// Calibrated (`NSColor colorWithCalibratedRed:`, which is Generic RGB),
/// component values may be numbers or numeric strings (as in iTerm2's own
/// `ColorPresets.plist`), and `Alpha Component` is dropped because terminal
/// palette colors are opaque.
fn parse_iterm_color(name: &str, value: &Value) -> Result<Rgb, String> {
    let Value::Dict(entries) = value else {
        return Err(format!("{name:?} is not a color dictionary"));
    };
    let r = iterm_component(name, entries, "Red Component")?;
    let g = iterm_component(name, entries, "Green Component")?;
    let b = iterm_component(name, entries, "Blue Component")?;
    let space = match lookup(entries, "Color Space") {
        None => ColorSpace::GenericRgb,
        Some(Value::String(s)) => match s.as_str() {
            "sRGB" => ColorSpace::Srgb,
            "Calibrated" => ColorSpace::GenericRgb,
            "P3" => ColorSpace::DisplayP3,
            "Device" => ColorSpace::DeviceRgb,
            other => return Err(format!("{name:?} has unknown color space {other:?}")),
        },
        Some(_) => return Err(format!("{name:?} color space is not a string")),
    };
    let srgb = to_srgb(space, [r, g, b])?;
    Ok([to_u8(srgb[0]), to_u8(srgb[1]), to_u8(srgb[2])])
}

fn iterm_component(name: &str, entries: &[(String, Value)], key: &str) -> Result<f64, String> {
    let number = match lookup(entries, key) {
        Some(Value::Number(n)) => *n,
        Some(Value::String(s)) => s.trim().parse::<f64>().map_err(|_| format!("{name:?} {key:?} is not a number: {s:?}"))?,
        Some(_) => return Err(format!("{name:?} {key:?} is not a number")),
        None => return Err(format!("{name:?} is missing {key:?}")),
    };
    if !number.is_finite() {
        return Err(format!("{name:?} {key:?} must be finite"));
    }
    Ok(number)
}

fn lookup<'a>(entries: &'a [(String, Value)], key: &str) -> Option<&'a Value> {
    entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

fn to_u8(component: f64) -> u8 {
    (component.clamp(0.0, 1.0) * 255.0).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iterm_xml(entries: &str) -> Vec<u8> {
        format!(
            concat!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n",
                "<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" ",
                "\"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n",
                "<plist version=\"1.0\">\n<dict>\n{}</dict>\n</plist>\n",
            ),
            entries,
        )
        .into_bytes()
    }

    fn iterm_color_entry(name: &str, r: f64, g: f64, b: f64, space: Option<&str>, alpha: Option<f64>) -> String {
        let mut body = format!(
            "  <key>Red Component</key><real>{r}</real>\n  <key>Green Component</key><real>{g}</real>\n  <key>Blue Component</key><real>{b}</real>\n"
        );
        if let Some(space) = space {
            body.push_str(&format!("  <key>Color Space</key><string>{space}</string>\n"));
        }
        if let Some(alpha) = alpha {
            body.push_str(&format!("  <key>Alpha Component</key><real>{alpha}</real>\n"));
        }
        format!("<key>{name}</key>\n<dict>\n{body}</dict>\n")
    }

    #[test]
    fn ghostty_line_syntax_comments_quoting_bom_and_crlf() {
        // UTF-8 BOM, blank lines, indented comments, CRLF, every spacing form
        // around '=', quoted values, and non-color keys from a full config.
        let text = concat!(
            "\u{feff}# Leading comment\r\n",
            "   # Indented comment\r\n",
            "\r\n",
            "  \t \r\n",
            "font-family = \"JetBrains Mono\"\r\n",
            "keybind = ctrl+a=new_split:right\r\n",
            "background=#102030\r\n",
            "foreground= #405060\r\n",
            "cursor-color =\"#708090\"\r\n",
            "cursor-text = \" #a0b0c0 \"\r\n",
            "selection-background\t=\t\"123\"\r\n",
            "selection-foreground = abcdef\r\n",
        );
        let palette = Palette::from_ghostty(text).unwrap();
        assert_eq!(palette.background, Some([0x10, 0x20, 0x30]));
        assert_eq!(palette.foreground, Some([0x40, 0x50, 0x60]));
        assert_eq!(palette.cursor, Some([0x70, 0x80, 0x90]));
        assert_eq!(palette.cursor_text, Some([0xa0, 0xb0, 0xc0]));
        assert_eq!(palette.selection_background, Some([0x11, 0x22, 0x33]));
        assert_eq!(palette.selection_foreground, Some([0xab, 0xcd, 0xef]));
        assert!(palette.indexed.is_empty());
    }

    #[test]
    fn ghostty_every_hex_color_form_and_palette_index_base() {
        let text = concat!(
            // Hex forms: #rgb, #rrggbb, #rrrgggbbb, #rrrrggggbbbb, rgb, rrggbb, rgb:h/hh/hhh/hhhh
            "palette = 0=#345\n",
            "palette = +1=#0A0B0C\n",
            "palette = -0x0=#345\n",
            "palette = 0b10=FFF\n",
            "palette = 0B1_1=0A0B0C\n",
            "palette = 0o7=#fffffffff\n",
            "palette = 0O10=#ffffffffffff\n",
            "palette = 0xF=rgb:7f/a0a0/0\n",
            "palette = 0X1_0=rgb:f/ff/fff\n",
            "palette = 08 = #112233\n",
            "palette =  255  =  #445566 \n",
            "palette = \" 20 = #778899 \"\n",
            "background = #000fff000\n",
            "foreground = #123456789abc\n",
        );
        let palette = Palette::from_ghostty(text).unwrap();
        // #345 -> (3*255/15, 4*255/15, 5*255/15) = (51, 68, 85)
        assert_eq!(palette.indexed.get(&0), Some(&[51, 68, 85]));
        assert_eq!(palette.indexed.get(&1), Some(&[10, 11, 12]));
        assert_eq!(palette.indexed.get(&2), Some(&[255, 255, 255]));
        assert_eq!(palette.indexed.get(&3), Some(&[10, 11, 12]));
        assert_eq!(palette.indexed.get(&7), Some(&[255, 255, 255]));
        assert_eq!(palette.indexed.get(&8), Some(&[0x11, 0x22, 0x33]));
        assert_eq!(palette.indexed.get(&15), Some(&[127, 160, 0]));
        assert_eq!(palette.indexed.get(&16), Some(&[255, 255, 255]));
        assert_eq!(palette.indexed.get(&20), Some(&[0x77, 0x88, 0x99]));
        assert_eq!(palette.indexed.get(&255), Some(&[0x44, 0x55, 0x66]));
        // #000fff000 -> (0, 255, 0)
        assert_eq!(palette.background, Some([0, 255, 0]));
        // #123456789abc -> (0x1234*255/65535, 0x5678*255/65535, 0x9abc*255/65535) = (18, 86, 154)
        assert_eq!(palette.foreground, Some([18, 86, 154]));
    }

    #[test]
    fn ghostty_special_values_empty_resets_and_later_line_wins() {
        let text = concat!(
            "background = #111111\n",
            "background = #222222\n",
            "foreground = #333333\n",
            "foreground = \n",
            "cursor-color = #444444\n",
            "cursor-color = cell-foreground\n",
            "cursor-text = #555555\n",
            "cursor-text = cell-background\n",
            "selection-background = #666666\n",
            "selection-background = \"cell-foreground\"\n",
            "selection-foreground = #777777\n",
            "selection-foreground = \"\"\n",
            "palette = 0=#aaaaaa\n",
            "palette = \n",
            "palette = 1=#bbbbbb\n",
            "palette = 1=#cccccc\n",
        );
        let palette = Palette::from_ghostty(text).unwrap();
        assert_eq!(palette.background, Some([0x22, 0x22, 0x22]));
        assert_eq!(palette.foreground, None);
        assert_eq!(palette.cursor, None);
        assert_eq!(palette.cursor_text, None);
        assert_eq!(palette.selection_background, None);
        assert_eq!(palette.selection_foreground, None);
        assert_eq!(palette.indexed.get(&0), None);
        assert_eq!(palette.indexed.get(&1), Some(&[0xcc, 0xcc, 0xcc]));
    }

    #[test]
    fn ghostty_problems_report_exact_one_based_line_numbers() {
        let text = concat!(
            "# line 1 comment\n",
            "background = red\n",
            "\n",
            "not a key value line\n",
            "= #112233\n",
            "foreground = cell-foreground\n",
            "palette = 256=#112233\n",
            "palette = -1=#112233\n",
            "palette = 0x=#112233\n",
            "palette = _1=#112233\n",
            "palette = noequals\n",
            "palette = 0=cornflowerblue\n",
            "cursor-color = #12345\n",
            "background = #112233 # inline comment is not allowed\n",
            "selection-background = rgb:1/2/3/\n",
            "selection-foreground = rgb:12345/0/0\n",
            "background = #ğğğ\n",
            "foreground = şşş\n",
            "palette = 0x100=#112233\n",
            "palette = =#112233\n",
            "palette = 0=\n",
            "cursor-color = \" cell-foreground \"\n",
        );
        let problems = Palette::from_ghostty(text).unwrap_err();
        let lines: Vec<usize> = problems.iter().map(|(line, _)| *line).collect();
        assert_eq!(lines, vec![2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22]);
        // X11 color names must explain that colors are written as #rrggbb.
        assert!(problems[0].1.contains("#rrggbb"), "got: {}", problems[0].1);
        assert!(problems[9].1.contains("#rrggbb"), "got: {}", problems[9].1);
    }

    #[test]
    fn to_ghostty_round_trips_empty_partial_and_full_palettes() {
        let empty = Palette::default();
        assert_eq!(empty.to_ghostty(), "");
        assert_eq!(Palette::from_ghostty(&empty.to_ghostty()).unwrap(), empty);

        let mut full = Palette {
            background: Some([0x1c, 0x1c, 0x1e]),
            foreground: Some([0xf2, 0xf2, 0xf7]),
            cursor: Some([0x0a, 0x84, 0xff]),
            cursor_text: Some([0x00, 0x00, 0x00]),
            selection_background: Some([0x3f, 0x63, 0x8b]),
            selection_foreground: Some([0xff, 0xff, 0xff]),
            indexed: BTreeMap::new(),
        };
        for i in 0..16u8 {
            full.indexed.insert(i, [i * 16, 255 - i * 16, i * 8]);
        }
        full.indexed.insert(200, [0x12, 0x34, 0x56]);
        full.indexed.insert(255, [0xee, 0xee, 0xee]);

        let written = full.to_ghostty();
        assert_eq!(Palette::from_ghostty(&written).unwrap(), full);

        let partial = Palette {
            background: Some([0x01, 0x02, 0x03]),
            indexed: BTreeMap::from([(5, [0xaa, 0xbb, 0xcc])]),
            ..Palette::default()
        };
        assert_eq!(Palette::from_ghostty(&partial.to_ghostty()).unwrap(), partial);
    }

    #[test]
    fn iterm_maps_all_keys_ignores_others_and_matches_color_spaces() {
        // Expected 8-bit sRGB values computed via Apple's NSColor in Swift:
        // [0.5, 0.25, 0.75] in sRGB -> [128, 64, 191]
        // [0.5, 0.25, 0.75] in Calibrated (Generic RGB) -> [147, 90, 203]
        // [0.5, 0.25, 0.75] in Display P3 -> [137, 59, 198]
        // [0.12, 0.34, 0.56] in Display P3 -> [0, 88, 147]
        // [0.12, 0.34, 0.56] in Calibrated (Generic RGB) -> [38, 107, 160]
        // [0.9, 0.8, 0.1] in Device -> [230, 204, 26]
        let mut entries = String::new();
        entries.push_str(&iterm_color_entry("Background Color", 0.5, 0.25, 0.75, Some("sRGB"), Some(0.4)));
        entries.push_str(&iterm_color_entry("Foreground Color", 0.5, 0.25, 0.75, Some("Calibrated"), None));
        entries.push_str(&iterm_color_entry("Cursor Color", 0.5, 0.25, 0.75, Some("P3"), Some(1.0)));
        // Omitted Color Space defaults to Calibrated (Generic RGB), matching iTerm2.
        entries.push_str(&iterm_color_entry("Cursor Text Color", 0.12, 0.34, 0.56, None, None));
        entries.push_str(&iterm_color_entry("Selection Color", 0.12, 0.34, 0.56, Some("P3"), Some(0.5)));
        entries.push_str(&iterm_color_entry("Selected Text Color", 0.9, 0.8, 0.1, Some("Device"), None));
        for i in 0..16u8 {
            let v = f64::from(i) / 15.0;
            entries.push_str(&iterm_color_entry(&format!("Ansi {i} Color"), v, 0.0, 1.0 - v, Some("sRGB"), Some(1.0)));
        }
        // Extra iTerm2 keys and light/dark variants are ignored.
        entries.push_str(&iterm_color_entry("Bold Color", 1.0, 1.0, 1.0, Some("sRGB"), Some(1.0)));
        entries.push_str(&iterm_color_entry("Link Color", 0.0, 0.0, 1.0, Some("sRGB"), Some(1.0)));
        entries.push_str(&iterm_color_entry("Badge Color", 1.0, 0.0, 0.0, Some("sRGB"), Some(0.5)));
        entries.push_str(&iterm_color_entry("Background Color (Dark)", 0.0, 0.0, 0.0, Some("sRGB"), Some(1.0)));
        entries.push_str("<key>Use Bright Bold</key><true/>\n");

        let palette = Palette::from_iterm(&iterm_xml(&entries)).unwrap();
        assert_eq!(palette.background, Some([128, 64, 191]));
        assert_eq!(palette.foreground, Some([147, 90, 203]));
        assert_eq!(palette.cursor, Some([137, 59, 198]));
        assert_eq!(palette.cursor_text, Some([38, 107, 160]));
        assert_eq!(palette.selection_background, Some([0, 88, 147]));
        assert_eq!(palette.selection_foreground, Some([230, 204, 26]));
        assert_eq!(palette.indexed.len(), 16);
        assert_eq!(palette.indexed.get(&0), Some(&[0, 0, 255]));
        assert_eq!(palette.indexed.get(&15), Some(&[255, 0, 0]));
        // Imported palette round-trips through Ghostty format cleanly.
        assert_eq!(Palette::from_ghostty(&palette.to_ghostty()).unwrap(), palette);
        // iTerm2 reads sixteen keys, each as it writes it: a seventeenth, or
        // one numbered with a leading zero, is no color of the palette.
        for key in ["Ansi 16 Color", "Ansi 01 Color"] {
            let odd = iterm_color_entry(key, 1.0, 1.0, 1.0, Some("sRGB"), Some(1.0));
            assert!(Palette::from_iterm(&iterm_xml(&odd)).unwrap().indexed.is_empty(), "{key}");
        }
    }

    #[test]
    fn iterm_accepts_string_components_and_binary_plists() {
        // iTerm2's own built-in ColorPresets.plist stores some components as
        // <string> decimal numbers and reads them via floatValue.
        let xml = iterm_xml(concat!(
            "<key>Background Color</key><dict>",
            "<key>Red Component</key><string>0.5</string>",
            "<key>Green Component</key><integer>0</integer>",
            "<key>Blue Component</key><real>1</real>",
            "<key>Color Space</key><string>sRGB</string>",
            "</dict>\n",
        ));
        let palette = Palette::from_iterm(&xml).unwrap();
        assert_eq!(palette.background, Some([128, 0, 255]));

        // Minimal binary plist: { "Background Color": { "Red Component": 1, "Green Component": 0, "Blue Component": 0, "Color Space": "sRGB" } }
        let bplist_bytes = {
            let objects: &[&[u8]] = &[
                &[0xd1, 1, 2],
                b"\x5f\x10\x10Background Color",
                &[0xd4, 3, 4, 5, 6, 7, 8, 8, 9],
                b"\x5dRed Component",
                b"\x5f\x10\x0fGreen Component",
                b"\x5eBlue Component",
                b"\x5bColor Space",
                &[0x10, 1],
                &[0x10, 0],
                b"\x54sRGB",
            ];
            let mut out = b"bplist00".to_vec();
            let mut offsets = Vec::new();
            for object in objects {
                offsets.push(out.len() as u8);
                out.extend_from_slice(object);
            }
            let table = out.len() as u64;
            out.extend_from_slice(&offsets);
            out.extend_from_slice(&[0u8; 6]);
            out.push(1);
            out.push(1);
            out.extend_from_slice(&(objects.len() as u64).to_be_bytes());
            out.extend_from_slice(&0u64.to_be_bytes());
            out.extend_from_slice(&table.to_be_bytes());
            out
        };
        let palette = Palette::from_iterm(&bplist_bytes).unwrap();
        assert_eq!(palette.background, Some([255, 0, 0]));

        // Empty dict plist produces an empty Palette; out-of-range finite
        // components clamp cleanly to [0, 255].
        assert_eq!(Palette::from_iterm(&iterm_xml("")).unwrap(), Palette::default());
        let clamped = iterm_xml(&iterm_color_entry("Background Color", -0.1, 0.5, 1.2, Some("sRGB"), None));
        assert_eq!(Palette::from_iterm(&clamped).unwrap().background, Some([0, 128, 255]));
    }

    #[test]
    fn iterm_rejects_malformed_plists_and_bad_color_dicts() {
        assert!(Palette::from_iterm(b"not a plist").is_err());
        // Root is an array, not a dictionary.
        let array_root = b"<?xml version=\"1.0\"?><plist version=\"1.0\"><array/></plist>";
        assert!(Palette::from_iterm(array_root).is_err());
        // Color entry is not a dictionary.
        let not_dict = iterm_xml("<key>Background Color</key><string>#112233</string>\n");
        assert!(Palette::from_iterm(&not_dict).is_err());
        // Missing Blue Component.
        let missing = iterm_xml("<key>Background Color</key><dict><key>Red Component</key><real>0</real><key>Green Component</key><real>0</real></dict>\n");
        assert!(Palette::from_iterm(&missing).is_err());
        // Non-numeric component.
        let bad_num = iterm_xml("<key>Background Color</key><dict><key>Red Component</key><string>nope</string><key>Green Component</key><real>0</real><key>Blue Component</key><real>0</real></dict>\n");
        assert!(Palette::from_iterm(&bad_num).is_err());
        // Non-finite component.
        let nan_num = iterm_xml("<key>Background Color</key><dict><key>Red Component</key><real>nan</real><key>Green Component</key><real>0</real><key>Blue Component</key><real>0</real></dict>\n");
        assert!(Palette::from_iterm(&nan_num).is_err());
        // Unknown Color Space.
        let bad_space = iterm_xml(&iterm_color_entry("Background Color", 0.5, 0.5, 0.5, Some("CMYK"), None));
        assert!(Palette::from_iterm(&bad_space).is_err());
        // Non-string Color Space.
        let non_str_space = iterm_xml("<key>Background Color</key><dict><key>Red Component</key><real>0</real><key>Green Component</key><real>0</real><key>Blue Component</key><real>0</real><key>Color Space</key><integer>1</integer></dict>\n");
        assert!(Palette::from_iterm(&non_str_space).is_err());
    }
}
