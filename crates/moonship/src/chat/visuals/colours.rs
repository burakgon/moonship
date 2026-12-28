//! The colours of Moonship's themes by the names a page knows them by: those
//! that pages everywhere use for a ground, words, a card and a chart's rows.
//! An agent writes `var(--card)`, and the page is as light or dark as all
//! around it.
use crate::app::theme::{Rgb, Rgba, Theme, between, readable};

/// The colours of a chart's rows, one after another: told apart on their
/// ground and beside each other also by who sees no red or green.
const LIGHT: [Rgb; 6] = [[0x2f, 0x62, 0xf0], [0xd9, 0x77, 0x06], [0x0f, 0x8f, 0x7e], [0xa3, 0x3f, 0xc4], [0xc8, 0x33, 0x4a], [0x6f, 0x74, 0x82]];
const DARK: [Rgb; 6] = [[0x6b, 0x91, 0xff], [0xf5, 0x9e, 0x0b], [0x2d, 0xbf, 0xa8], [0xc7, 0x8b, 0xf2], [0xf2, 0x71, 0x7f], [0xc6, 0xca, 0xd4]];

const WORDS: &str = r#"-apple-system,BlinkMacSystemFont,"SF Pro Text",system-ui,"Segoe UI",Roboto,"Noto Sans",sans-serif"#;
const CODE: &str = r#"ui-monospace,"SF Mono",SFMono-Regular,Menlo,"JetBrains Mono","Roboto Mono","DejaVu Sans Mono",monospace"#;

fn solid([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn faint([r, g, b, a]: Rgba) -> String {
    format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
}

/// `color` laid over `ground`.
fn over(ground: Rgb, [r, g, b, a]: Rgba) -> Rgb {
    between(ground, [r, g, b], f64::from(a) / 255.)
}

/// The names and their values in theme `t`, as a page has them in the style
/// with the id `moonship-theme`: whoever draws one writes them there again
/// when the theme changes.
pub fn of(t: &Theme) -> String {
    const WHITE: &str = "#ffffff";
    let c = &t.chrome;
    let ground = t.background;
    // As marks and as small words.
    let read = |color: Rgb| solid(readable(color, ground, c.label, 4.5));
    let label = solid(c.label);
    let card = solid(c.card);
    let quiet = solid(over(ground, c.tile));
    let mut all: Vec<(&str, String)> = vec![
        ("background", solid(ground)),
        ("foreground", label.clone()),
        ("card", card.clone()),
        ("card-foreground", label.clone()),
        ("popover", card),
        ("popover-foreground", label.clone()),
        ("primary", solid(t.blue())),
        ("primary-foreground", WHITE.into()),
        ("secondary", quiet),
        ("secondary-foreground", label.clone()),
        ("muted", solid(t.plane(1))),
        ("muted-foreground", solid(c.secondary)),
        ("accent", solid(c.chosen)),
        ("accent-foreground", label.clone()),
        ("destructive", read(c.status[4])),
        ("destructive-foreground", WHITE.into()),
        ("success", read(c.status[3])),
        ("warning", read(c.status[2])),
        ("info", read(t.accent())),
        ("border", faint(t.edge())),
        ("input", faint(t.strong_edge())),
        ("ring", solid(t.accent())),
        ("code-background", solid(over(ground, [c.label[0], c.label[1], c.label[2], 0x0d]))),
        ("radius", "10px".into()),
        ("font-sans", WORDS.into()),
        ("font-mono", CODE.into()),
    ];
    let rows = if t.is_dark() { DARK } else { LIGHT };
    let names = ["chart-1", "chart-2", "chart-3", "chart-4", "chart-5", "chart-6"];
    all.extend(names.into_iter().zip(rows).map(|(name, color)| (name, solid(readable(color, ground, c.label, 3.)))));
    let values: String = all.iter().map(|(name, value)| format!(";--{name}:{value}")).collect();
    format!(":root{{color-scheme:{}{values}}}", if t.is_dark() { "dark" } else { "light" })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::theme::{THEMES, contrast};

    fn value(of: &str, name: &str) -> String {
        let from = of.find(&format!(";--{name}:")).unwrap_or_else(|| panic!("no --{name}")) + name.len() + 4;
        of[from..].split([';', '}']).next().unwrap().to_owned()
    }

    fn color(of: &str, name: &str) -> Rgb {
        let value = value(of, name);
        std::array::from_fn(|i| u8::from_str_radix(&value[1 + 2 * i..3 + 2 * i], 16).unwrap())
    }

    /// The names its agent is told, in every theme.
    #[test]
    fn a_page_has_every_name_its_agent_knows_and_can_be_read_in_every_theme() {
        let skill = include_str!("../../../extensions/claude/skills/visuals/SKILL.md");
        let told: Vec<&str> = skill.split('`').filter_map(|word| word.strip_prefix("--")).filter(|name| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')).collect();
        assert!(told.len() > 25, "{told:?}");
        for theme in &THEMES {
            let all = of(theme);
            assert!(all.starts_with(if theme.is_dark() { ":root{color-scheme:dark;" } else { ":root{color-scheme:light;" }), "{all}");
            assert!(all.ends_with('}') && !all[6..all.len() - 1].contains(['{', '}', '<', '>', '\\']), "{all}");
            for name in &told {
                assert!(!value(&all, name).is_empty(), "{name}");
            }
            let ground = color(&all, "background");
            for (name, least) in [("foreground", 12.), ("muted-foreground", 4.5), ("success", 4.5), ("warning", 4.5), ("info", 4.5), ("destructive", 4.5), ("chart-1", 3.), ("chart-2", 3.), ("chart-3", 3.), ("chart-4", 3.), ("chart-5", 3.), ("chart-6", 3.)] {
                let has = contrast(color(&all, name), ground);
                assert!(has >= least, "{} --{name}: {has:.2}", theme.name);
            }
            for (name, on) in [("primary-foreground", "primary"), ("destructive-foreground", "destructive"), ("accent-foreground", "accent"), ("card-foreground", "card"), ("secondary-foreground", "secondary"), ("muted-foreground", "muted")] {
                let has = contrast(color(&all, name), color(&all, on));
                assert!(has >= 3., "{} --{name} on --{on}: {has:.2}", theme.name);
            }
        }
    }
}
