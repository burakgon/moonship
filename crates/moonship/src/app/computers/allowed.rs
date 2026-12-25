//! The page's end on a Mac: what a phone may do on it, a switch each; and
//! under Details, folded away, how a phone gets in here. All of it is as
//! Moonship's own way for phones has it (`network::joining`), and a press
//! holds at once. Where there is no such way the page has neither.

use super::{GROUP, Spot, visible, wrap};
use crate::app::{
    card::Paint,
    glyphs::Style,
    icons::Icon,
    look::{self, Kind, State},
    renderer::Align,
    sidebar::Rect,
    text_field::TextField,
    theme::Theme,
};
use crate::network::joining::{self, Access, Network, Set, Settings};
use std::fmt::Write as _;

/// The lowest and the highest number a port can have here.
const PORTS: std::ops::RangeInclusive<u16> = 1024..=65535;

/// What can be pressed here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum May {
    Screens,
    Input,
    Links,
    Web,
    /// macOS is to let Moonship see the screens, or control them.
    Allow(Access),
    /// Folds the details out and in, and the single addresses in them.
    Details,
    Addresses,
    On,
    /// The network with this address.
    Network(String),
    Port,
    Announce,
    TailscaleList,
}

impl May {
    /// The word a test finds it by.
    fn word(&self) -> String {
        match self {
            Self::Screens => "screens",
            Self::Input => "input",
            Self::Links => "links",
            Self::Web => "web",
            Self::Allow(Access::Screens) => "allow-screens",
            Self::Allow(Access::Input) => "allow-input",
            Self::Details => "details",
            Self::Addresses => "addresses",
            Self::On => "on",
            Self::Network(address) => return format!("network:{address}"),
            Self::Port => "port",
            Self::Announce => "announce",
            Self::TailscaleList => "tailscale-list",
        }
        .to_owned()
    }
}

/// What the window is to do after a press: nothing, or show the place in
/// System Settings where macOS keeps what it was asked for before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Nothing,
    SystemSettings(&'static str),
}

#[derive(Default)]
pub struct Allowed {
    settings: Option<Settings>,
    /// The details are folded out, and the single addresses in them.
    details: bool,
    addresses: bool,
    /// The port as it is written, and whether what is written is none.
    port: Option<TextField>,
    wrong: bool,
    /// What was pressed last, where it was not kept, and why.
    failed: Option<(May, &'static str)>,
}

/// What stands at a row's end.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Control {
    Switch(bool),
    Fold(bool),
    Field,
}

/// One row, before it has its place.
struct Row {
    spot: May,
    label: String,
    line: String,
    control: Control,
    off: bool,
    /// The line says why a press was not kept.
    wrong: bool,
    /// A button before the switch.
    allow: Option<(May, &'static str)>,
}

impl Row {
    fn new(spot: May, label: impl Into<String>, line: impl Into<String>, control: Control) -> Self {
        Self { spot, label: label.into(), line: line.into(), control, off: false, wrong: false, allow: None }
    }

    fn off(self, off: bool) -> Self {
        Self { off: self.off || off, ..self }
    }
}

struct Placed {
    row: Row,
    whole: Rect,
    label: Rect,
    lines: Vec<(String, Rect)>,
    control: Rect,
    allow: Option<Rect>,
}

/// Both boxes in their places, scrolled with the page.
#[derive(Default)]
pub struct Block {
    captions: Vec<(&'static str, Rect)>,
    frames: Vec<Rect>,
    rows: Vec<Placed>,
    /// What is said under the first box.
    foot: Vec<(String, Rect)>,
    /// Where the page goes on.
    pub end: i32,
}

/// Names after each other, as in "Wi-Fi and Ethernet, Tailscale".
fn listed<'a>(networks: impl Iterator<Item = &'a Network>) -> String {
    networks.map(|network| if network.name.is_empty() { network.address.as_str() } else { network.name.as_str() }).collect::<Vec<_>>().join(", ")
}

/// Whether it is one address, not a kind of network.
fn single(network: &Network) -> bool {
    !["local", "tailscale"].contains(&network.address.as_str())
}

impl Allowed {
    /// Asks how it stands: as the page opens, after a press, and when the
    /// window is in front again, as after a visit to System Settings.
    pub fn look(&mut self) {
        self.settings = joining::settings();
        self.failed = None;
    }

    /// Why no phone may do anything here now.
    fn shut(settings: &Settings) -> Option<&'static str> {
        match settings {
            Settings { elsewhere: true, .. } => Some("Another Moonship is open on this Mac and has the phones."),
            Settings { on: false, .. } => Some("Phones cannot connect to this Mac now. That is turned off under Details."),
            _ => None,
        }
    }

    /// The rows of the first box.
    fn may(&self, settings: &Settings) -> Vec<Row> {
        let shut = Self::shut(settings).is_some();
        // What macOS has not allowed, with the way to it.
        let wants = |access: Access, line: &'static str| {
            let (on, allowed) = match access {
                Access::Screens => (settings.screens, settings.screens_allowed),
                Access::Input => (settings.input, settings.input_allowed),
            };
            if !on || allowed == joining::Allowed::Yes || shut {
                return (line.to_owned(), None);
            }
            // What it would be let do, and the list in which it stands then.
            let (what, list) = match access {
                Access::Screens => ("see the screens", "Screen & System Audio Recording"),
                Access::Input => ("use the keyboard and pointer", "Accessibility"),
            };
            if allowed == joining::Allowed::Unasked {
                return (format!("macOS asks you once whether Moonship may {what}."), Some((May::Allow(access), "Allow…")));
            }
            let then = if access.after_reopening() { " Then open Moonship again." } else { "" };
            (format!("Turn Moonship on in System Settings, under {list}.{then}"), Some((May::Allow(access), "System Settings…")))
        };
        let (screens, sees) = wants(Access::Screens, "Only a screen or window that you pick on the phone, without sound.");
        let (input, controls) = wants(Access::Input, "The phone can click and type in what it sees.");
        vec![
            Row { allow: sees, ..Row::new(May::Screens, "See this Mac’s screens", screens, Control::Switch(settings.screens)) }.off(shut),
            Row { allow: controls, ..Row::new(May::Input, "Use its keyboard and pointer", input, Control::Switch(settings.input)) }.off(shut || !settings.screens),
            Row::new(May::Links, "Open links from the phone here", "A link that you share on the phone opens in the browser of this Mac.", Control::Switch(settings.links)).off(shut),
            Row::new(May::Web, "Reach its web servers", "A page that you are building here opens on the phone.", Control::Switch(settings.web)).off(shut),
        ]
    }

    /// The rows of the second.
    fn details(&self, settings: &Settings) -> Vec<Row> {
        let closed = if self.details { String::new() } else { listed(settings.networks.iter().filter(|network| network.on)) };
        let mut rows = vec![Row::new(May::Details, "Details", closed, Control::Fold(self.details))];
        if !self.details {
            return rows;
        }
        let off = settings.elsewhere;
        let stands = match settings {
            Settings { elsewhere: true, .. } => "Another Moonship is open on this Mac and has the phones.".to_owned(),
            Settings { on: false, .. } => "Those that are connected keep their place here, and wait.".to_owned(),
            Settings { networks, .. } if !networks.iter().any(|network| network.on && network.here) => "This Mac is on none of the networks below now, and waits for one.".to_owned(),
            Settings { networks, .. } => format!("They reach it over {} now.", listed(networks.iter().filter(|network| network.on && network.here))),
        };
        rows.push(Row::new(May::On, "Phones can connect to this Mac", stands, Control::Switch(settings.on)).off(off));
        let network = |network: &Network| {
            let (label, line) = match (network.name.is_empty(), single(network)) {
                (true, _) => (network.address.clone(), "Not here now".to_owned()),
                (_, true) => (network.name.clone(), network.address.clone()),
                (_, false) => (network.name.clone(), if network.here { String::new() } else { "Not connected now".to_owned() }),
            };
            Row::new(May::Network(network.address.clone()), label, line, Control::Switch(network.on)).off(off)
        };
        let (ones, kinds): (Vec<&Network>, Vec<&Network>) = settings.networks.iter().partition(|network| single(network));
        rows.extend(kinds.into_iter().map(network));
        let more = ones.iter().any(|one| !one.on);
        rows.extend(ones.iter().filter(|one| one.on || self.addresses).map(|one| network(one)));
        if more {
            rows.push(Row::new(May::Addresses, if self.addresses { "Fewer Addresses" } else { "Single Addresses" }, "", Control::Fold(self.addresses)));
        }
        let port = if self.wrong { format!("A number from {} to {}.", PORTS.start(), PORTS.end()) } else { "The port that a firewall has to leave open.".to_owned() };
        rows.push(Row { wrong: self.wrong, ..Row::new(May::Port, "Port", port, Control::Field) }.off(off));
        rows.push(Row::new(May::Announce, "Announce this Mac on the local network", "A phone on the same Wi-Fi finds it again when its address changed.", Control::Switch(settings.announce)).off(off));
        rows.push(Row::new(May::TailscaleList, "Show phones your Tailscale computers", "They can be chosen there as a computer is added.", Control::Switch(settings.tailscale_list)).off(off));
        rows
    }

    /// Lays both boxes out in a column that begins at `y`, and tells what in
    /// them can be pressed.
    pub fn lay_out(&self, (x, y, column): (i32, i32, i32), scale: f64, spots: &mut Vec<(Spot, Rect)>) -> Option<Block> {
        let settings = self.settings.as_ref()?;
        let px = |points: f64| (points * scale).round() as i32;
        let (pad, line_high) = (px(14.), px(16.));
        let right = x + column - pad;
        let mut block = Block::default();
        let mut y = y;
        for (caption, rows) in [("What a Phone May Do on This Mac", self.may(settings)), ("This Mac", self.details(settings))] {
            block.captions.push((caption, Rect { x: x + px(2.), y, width: column - px(4.), height: px(GROUP) }));
            y += px(GROUP + 7.);
            let top = y;
            for mut row in rows {
                if let Some((_, why)) = self.failed.as_ref().filter(|(may, _)| *may == row.spot || row.allow.as_ref().is_some_and(|(allow, _)| allow == may)) {
                    (row.line, row.wrong) = ((*why).to_owned(), true);
                }
                let control = match &row.control {
                    Control::Switch(_) => look::switch_at(right, 0, scale),
                    Control::Fold(_) => Rect { x: right - px(16.), y: -px(8.), width: px(16.), height: px(16.) },
                    Control::Field => Rect { x: right - px(76.), y: -px(14.), width: px(76.), height: px(28.) },
                };
                let allow = row.allow.as_ref().map(|(_, words)| {
                    let wide = look::button_wide(words, false, scale);
                    Rect { x: control.x - px(12.) - wide, y: -px(14.), width: wide, height: px(28.) }
                });
                let end = allow.map_or(control.x, |r| r.x) - px(16.);
                let from = x + pad;
                let lines = if row.line.is_empty() { Vec::new() } else { wrap(&row.line, Style::Message, f64::from(end - from) / scale) };
                let words = px(18.) + line_high * lines.len() as i32;
                let high = (words + px(18.)).max(px(40.));
                let up = y + (high - words) / 2;
                let shift = |r: Rect| Rect { y: y + high / 2 + r.y, ..r };
                let whole = Rect { x, y, width: column, height: high };
                let control = shift(control);
                let allow = allow.map(shift);
                if !row.off {
                    // A row that folds is pressed anywhere; else only its
                    // switch, as in the rest of Settings.
                    let r = if let Control::Fold(_) = row.control { whole } else { control };
                    spots.push((Spot::May(row.spot.clone()), r));
                    if let (Some((spot, _)), Some(r)) = (&row.allow, allow) {
                        spots.push((Spot::May(spot.clone()), r));
                    }
                }
                let lines = lines.into_iter().enumerate().map(|(n, line)| (line, Rect { x: from, y: up + px(18.) + line_high * n as i32, width: end - from, height: line_high })).collect();
                block.rows.push(Placed { whole, label: Rect { x: from, y: up, width: end - from, height: px(18.) }, lines, control, allow, row });
                y += high;
            }
            block.frames.push(Rect { x, y: top, width: column, height: y - top });
            if let (1, Some(why)) = (block.frames.len(), Self::shut(settings)) {
                y += px(7.);
                for line in wrap(why, Style::Message, f64::from(column - 2 * pad) / scale) {
                    block.foot.push((line, Rect { x: x + pad, y, width: column - 2 * pad, height: line_high }));
                    y += line_high;
                }
            }
            y += px(18.);
        }
        block.end = y;
        Some(block)
    }

    /// Does what a press stands for.
    pub fn press(&mut self, may: &May) -> Then {
        let Some(settings) = self.settings.clone() else { return Then::Nothing };
        if *may != May::Port {
            self.keep_port();
        }
        let set = match may {
            May::Details => {
                self.details = !self.details;
                return Then::Nothing;
            }
            May::Addresses => {
                self.addresses = !self.addresses;
                return Then::Nothing;
            }
            May::Port => {
                self.write_port();
                return Then::Nothing;
            }
            May::Allow(access) => {
                let allowed = if *access == Access::Screens { settings.screens_allowed } else { settings.input_allowed };
                if allowed == joining::Allowed::Asked {
                    return Then::SystemSettings(access.place());
                }
                self.takes(may, joining::allow(*access));
                return Then::Nothing;
            }
            May::Screens => Set::Screens(!settings.screens),
            May::Input => Set::Input(!settings.input),
            May::Links => Set::Links(!settings.links),
            May::Web => Set::Web(!settings.web),
            May::On => Set::On(!settings.on),
            May::Network(address) => {
                let Some(network) = settings.networks.iter().find(|network| network.address == *address) else { return Then::Nothing };
                Set::Network(address.clone(), !network.on)
            }
            May::Announce => Set::Announce(!settings.announce),
            May::TailscaleList => Set::TailscaleList(!settings.tailscale_list),
        };
        self.takes(may, joining::set(&set));
        Then::Nothing
    }

    /// How it stands after a press: what was not kept says why in its row,
    /// until something else is pressed.
    fn takes(&mut self, may: &May, settings: Option<Settings>) {
        if let Some(settings) = settings {
            self.failed = settings.failed.map(|why| (may.clone(), why));
            self.settings = Some(settings);
        }
    }

    /// The port gets the keys, with all of it chosen.
    fn write_port(&mut self) {
        if self.port.is_none()
            && let Some(settings) = &self.settings
        {
            let mut field = TextField::new(settings.port.to_string(), true);
            field.select_all();
            self.port = Some(field);
        }
    }

    pub fn typing(&self) -> bool {
        self.port.is_some()
    }

    pub fn field(&mut self) -> Option<&mut TextField> {
        self.port.as_mut()
    }

    /// Keeps the port that was written; one that can be none is said to be.
    /// Whether the field is done.
    pub fn keep_port(&mut self) -> bool {
        let Some(field) = &self.port else { return true };
        match field.value.trim().parse::<u16>().ok().filter(|port| PORTS.contains(port)) {
            Some(port) => {
                (self.port, self.wrong) = (None, false);
                if self.settings.as_ref().is_some_and(|settings| settings.port != port) {
                    self.takes(&May::Port, joining::set(&Set::Port(port)));
                }
                true
            }
            None => {
                self.wrong = true;
                false
            }
        }
    }

    /// Leaves the port as it was.
    pub fn leave_port(&mut self) {
        (self.port, self.wrong) = (None, false);
    }

    /// Draws what of both is in sight of `list`; where the caret is.
    pub fn draw(&self, p: &mut Paint<'_, '_>, block: &Block, list: Rect, lit: &dyn Fn(&Spot) -> State, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        let mut caret = None;
        for (caption, r) in &block.captions {
            p.text(*r, caption, Style::Heading, Align::Start, c.label);
        }
        for frame in &block.frames {
            look::group(p, *frame, theme);
        }
        for (line, r) in &block.foot {
            p.text(*r, line, Style::Message, Align::Start, c.secondary);
        }
        for Placed { row, whole, label, lines, control, allow } in &block.rows {
            if whole.y + whole.height < list.y || whole.y > list.y + list.height {
                continue;
            }
            let state = lit(&Spot::May(row.spot.clone())).off(row.off);
            let first = block.frames.iter().any(|frame| frame.y == whole.y);
            if !first {
                look::row_rule(p, whole.x, whole.y, whole.width, theme);
            }
            p.text(*label, &visible(&row.label), Style::Title, Align::Start, if row.off { c.tertiary } else { c.label });
            for (line, r) in lines {
                p.text(*r, line, Style::Message, Align::Start, if row.wrong { theme.danger() } else if row.off { c.tertiary } else { c.secondary });
            }
            match &row.control {
                Control::Switch(on) => look::switch(p, *control, *on, state, theme),
                Control::Fold(open) => {
                    if state.focus {
                        look::ring(p, Rect { x: whole.x + p.px(3.), y: whole.y + p.px(3.), width: whole.width - p.px(6.), height: whole.height - p.px(6.) }, 8., theme);
                    }
                    p.sized(*control, if *open { Icon::Down } else { Icon::Right }, 12., if state.hover { c.label } else { c.secondary });
                }
                Control::Field => {
                    let text = look::field(p, *control, State { focus: self.port.is_some() || state.focus, ..state }, theme);
                    match &self.port {
                        Some(field) => caret = field.paint_in(Style::Quiet, p, theme, text, true, ""),
                        None => p.text(text, &self.settings.as_ref().map(|settings| settings.port.to_string()).unwrap_or_default(), Style::Quiet, Align::Start, if row.off { c.tertiary } else { c.label }),
                    }
                }
            }
            if let (Some((spot, words)), Some(r)) = (&row.allow, allow) {
                look::button(p, *r, words, None, Kind::Plain, lit(&Spot::May(spot.clone())), theme);
            }
        }
        caret
    }

    /// Both boxes as the window's tests read them, and whoever cannot see
    /// them.
    pub fn describe(&self, block: &Block, focus: &dyn Fn(&Spot) -> &'static str) -> String {
        let mut text = String::new();
        for (caption, r) in &block.captions {
            let _ = writeln!(text, "computers-group {r} {caption}");
        }
        for Placed { row, lines, control, allow, .. } in &block.rows {
            let stands = match &row.control {
                Control::Switch(on) => if *on { "on" } else { "off" },
                Control::Fold(open) => if *open { "open" } else { "shut" },
                Control::Field => "field",
            };
            let said = lines.iter().map(|(line, _)| line.as_str()).collect::<Vec<_>>().join(" ");
            let _ = writeln!(text, "computers-may {} {control} {stands}{}{} | {} | {said}", row.spot.word(), if row.off { " dim" } else { "" }, focus(&Spot::May(row.spot.clone())), visible(&row.label));
            if let (Some((spot, words)), Some(r)) = (&row.allow, allow) {
                let _ = writeln!(text, "computers-may {} {r}{} | {words}", spot.word(), focus(&Spot::May(spot.clone())));
            }
        }
        if !block.foot.is_empty() {
            let _ = writeln!(text, "computers-shut {}", block.foot.iter().map(|(line, _)| line.as_str()).collect::<Vec<_>>().join(" "));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn network(address: &str, name: &str, on: bool, here: bool) -> Network {
        Network { address: address.into(), name: name.into(), on, here }
    }

    fn allowed(change: impl FnOnce(&mut Settings)) -> Allowed {
        let networks = vec![network("local", "Wi-Fi and Ethernet", true, true), network("tailscale", "Tailscale", false, true), network("192.0.2.7", "en0", false, true), network("192.0.2.9", "", true, false)];
        let mut settings = Settings {
            on: true,
            elsewhere: false,
            screens: false,
            input: false,
            links: true,
            web: true,
            tailscale_list: true,
            screens_allowed: joining::Allowed::Unasked,
            input_allowed: joining::Allowed::Unasked,
            networks,
            port: 47761,
            announce: true,
            failed: None,
        };
        change(&mut settings);
        Allowed { settings: Some(settings), ..Allowed::default() }
    }

    fn block(allowed: &Allowed) -> (Block, Vec<(Spot, Rect)>) {
        let mut spots = Vec::new();
        let block = allowed.lay_out((100, 200, 1100), 2., &mut spots).unwrap();
        (block, spots)
    }

    fn told(allowed: &Allowed) -> String {
        allowed.describe(&block(allowed).0, &|_| "")
    }

    #[test]
    fn nobody_controls_what_a_phone_may_not_see() {
        let mut spots = Vec::new();
        assert!(Allowed::default().lay_out((0, 0, 800), 1., &mut spots).is_none() && spots.is_empty(), "nothing where phones have no such way");
        let control = Spot::May(May::Input);
        let shut = allowed(|_| {});
        assert!(!block(&shut).1.iter().any(|(spot, _)| *spot == control), "{}", told(&shut));
        let sees = allowed(|settings| (settings.screens, settings.screens_allowed) = (true, joining::Allowed::Yes));
        assert!(block(&sees).1.iter().any(|(spot, _)| *spot == control));
        assert!(!told(&sees).contains("computers-may allow-"), "{}", told(&sees));
    }

    #[test]
    fn macos_is_asked_once_and_then_it_is_system_settings() {
        let first = told(&allowed(|settings| settings.screens = true));
        assert!(first.contains("| Allow…") && first.contains("macOS asks you once"), "{first}");
        let mut asked = allowed(|settings| (settings.screens, settings.screens_allowed) = (true, joining::Allowed::Asked));
        let then = told(&asked);
        assert!(then.contains("| System Settings…") && !then.contains("asks you once") && then.contains(" Then open Moonship again."), "{then}");
        assert!(matches!(asked.press(&May::Allow(Access::Screens)), Then::SystemSettings(place) if place.ends_with("ScreenCapture")));
    }

    #[test]
    fn what_was_not_kept_says_why_in_its_own_row_until_the_next_press() {
        let mut all = allowed(|_| {});
        let why = "This Mac could not keep that. All is as it was.";
        let kept = all.settings.clone().unwrap();
        all.takes(&May::Links, Some(Settings { failed: Some(why), ..kept.clone() }));
        let row = |all: &Allowed, word: &str| told(all).lines().find(|line| line.starts_with(&format!("computers-may {word} "))).unwrap().to_owned();
        assert!(row(&all, "links").ends_with(why) && !row(&all, "web").contains(why));
        all.takes(&May::Web, Some(Settings { web: false, ..kept }));
        assert!(!told(&all).contains(why));
    }

    #[test]
    fn turned_off_it_says_why_nothing_there_can_be_pressed() {
        let off = allowed(|settings| (settings.on, settings.screens) = (false, true));
        let (laid, spots) = block(&off);
        assert!(spots.iter().all(|(spot, _)| *spot == Spot::May(May::Details)), "only the details lead on");
        assert!(!laid.foot.is_empty() && told(&off).contains("turned off under Details"));
        // Said once, and not where all is well.
        assert!(block(&allowed(|_| {})).0.foot.is_empty());
    }

    #[test]
    fn details_name_the_networks_and_only_those_in_use_by_their_numbers() {
        let mut all = allowed(|_| {});
        let shut = told(&all);
        assert!(shut.contains("| Details | Wi-Fi and Ethernet, 192.0.2.9") && !shut.contains("| Port |"), "{shut}");
        all.press(&May::Details);
        let open = told(&all);
        assert!(open.contains("| Port |") && open.contains("| Tailscale |") && open.contains("| 192.0.2.9 | Not here now"), "{open}");
        assert!(open.contains("| They reach it over Wi-Fi and Ethernet now."), "{open}");
        assert!(!open.contains("| en0 |") && open.contains("| Single Addresses |"), "{open}");
        all.press(&May::Addresses);
        assert!(told(&all).contains("| en0 | 192.0.2.7"));
        // Outside of the details no word of the machine is read.
        let page = shut.lines().filter(|line| !line.contains("| Details |")).collect::<String>();
        assert!(!["UDP", "Direct", "pair", "key ", "Listening", "host"].iter().any(|word| page.contains(word)), "{page}");
    }

    #[test]
    fn a_port_that_can_be_none_is_not_kept() {
        let mut all = allowed(|_| {});
        all.press(&May::Details);
        for (written, kept) in [("80", false), ("70000", false), ("", false), ("47800", true)] {
            all.press(&May::Port);
            all.port = Some(TextField::new(written.into(), true));
            assert_eq!(all.keep_port(), kept, "{written}");
            assert_eq!(told(&all).contains("A number from 1024 to 65535."), !kept);
        }
        assert!(!all.typing());
        // Escape leaves it as it was.
        all.press(&May::Port);
        all.leave_port();
        assert!(!all.typing() && !all.wrong);
    }
}
