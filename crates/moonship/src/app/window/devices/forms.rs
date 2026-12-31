//! What a device is told in words: a link to open, a place to be at, what a
//! notification says, another name. One small card at the foot of the panel,
//! over the device's buttons, so that its screen stays in sight.
use super::*;
use crate::app::text_field::TextField;

#[derive(Debug, Clone, PartialEq)]
pub(in crate::app::window) enum Of {
    Link,
    Place,
    /// A notification for an app, by its id.
    Push(String),
    Rename,
    /// A file of the computer the device is on, by its path there.
    Install,
}

pub(super) struct Slip {
    pub of: Of,
    pub device: String,
    title: String,
    pub fields: Vec<(&'static str, TextField, &'static str)>,
    /// The one that is typed in.
    pub at: usize,
    accept: &'static str,
    pub failed: Option<String>,
    pub busy: bool,
}

/// Where its parts stand.
pub(super) struct Laid {
    pub card: Rect,
    title: Rect,
    fields: Vec<(Rect, Rect)>,
    failed: Option<Rect>,
    accept: Rect,
    cancel: Rect,
}

impl Laid {
    pub(super) fn parts(&self) -> impl Iterator<Item = (Act, Rect)> + '_ {
        self.fields.iter().enumerate().map(|(at, (_, r))| (Act::Field(at), *r)).chain([(Act::Accept, self.accept), (Act::Cancel, self.cancel)])
    }

    /// Where a field's words are.
    pub(super) fn words(&self, at: usize, scale: f64) -> Option<Rect> {
        let (_, r) = self.fields.get(at)?;
        Some(words_in(*r, scale))
    }
}

/// Where what is typed in a field stands.
pub(super) fn words_in(field: Rect, scale: f64) -> Rect {
    let pad = (9. * scale).round() as i32;
    Rect { x: field.x + pad, width: (field.width - 2 * pad).max(0), ..field }
}

impl Slip {
    pub(super) fn new(of: Of, device: &Device, app: &str) -> Self {
        let field = |value: &str| TextField::new(value.to_owned(), true);
        let (title, fields, accept) = match &of {
            Of::Link => ("Open a Link".to_owned(), vec![("", field(""), "https://… or myapp://…")], "Open"),
            Of::Place => ("Set the Location".to_owned(), vec![("", field(""), "Latitude, longitude")], "Set"),
            Of::Push(_) => (format!("Notification for {app}"), vec![("Title", field("Hello"), "Title"), ("Text", field(""), "What it says")], "Send"),
            Of::Rename => ("Rename".to_owned(), vec![("", field(&device.name), "Name")], "Rename"),
            Of::Install => ("Install an App".to_owned(), vec![("", field(""), if device.system == System::Android { "Path of an .apk on that computer" } else { "Path of an .app on that computer" })], "Install"),
        };
        Self { of, device: device.id.clone(), title, fields, at: 0, accept, failed: None, busy: false }
    }

    pub(super) fn lay(&self, panel: Rect, foot: i32, scale: f64) -> Laid {
        let px = |n: f64| (n * scale).round() as i32;
        let labelled = self.fields.iter().any(|(label, ..)| !label.is_empty());
        let each = px(if labelled { 28. + 16. + 6. } else { 28. + 8. });
        let failed = if self.failed.is_some() { px(20.) } else { 0 };
        let height = px(12. + 20. + 8.) + each * self.fields.len() as i32 + failed + px(4. + 28. + 12.);
        let width = (panel.width - px(16.)).min(px(420.));
        let card = Rect { x: panel.x + (panel.width - width) / 2, y: foot - height, width, height };
        let inner = Rect { x: card.x + px(12.), width: card.width - px(24.), ..card };
        let title = Rect { y: card.y + px(12.), height: px(20.), ..inner };
        let mut y = title.y + title.height + px(8.);
        let fields = self
            .fields
            .iter()
            .map(|(label, ..)| {
                let said = Rect { y, height: if label.is_empty() { 0 } else { px(16.) }, ..inner };
                let field = Rect { y: y + if labelled { px(16.) } else { 0 }, height: px(28.), ..inner };
                y += each;
                (said, field)
            })
            .collect();
        let told = self.failed.as_ref().map(|_| Rect { y, height: px(18.), ..inner });
        let foot = Rect { y: card.y + card.height - px(12. + 28.), height: px(28.), ..inner };
        let wide = look::button_wide(self.accept, false, scale);
        let accept = Rect { x: foot.x + foot.width - wide, width: wide, ..foot };
        let wide = look::button_wide("Cancel", false, scale);
        let cancel = Rect { x: accept.x - px(8.) - wide, width: wide, ..foot };
        Laid { card, title, fields, failed: told, accept, cancel }
    }

    pub(super) fn draw(&self, l: &Laid, types: bool, hover: Option<&Act>, step: u8, p: &mut Paint<'_, '_>, theme: &Theme) -> Option<Rect> {
        let c = &theme.chrome;
        look::float(p, l.card, look::Float::Card, theme);
        p.text(l.title, &self.title, Style::Heading, Align::Start, c.label);
        let mut caret = None;
        for (at, ((label, field, hint), (said, r))) in self.fields.iter().zip(&l.fields).enumerate() {
            if !label.is_empty() {
                p.text(*said, label, Style::Note, Align::Start, c.secondary);
            }
            let on = types && at == self.at;
            look::field(p, *r, look::State::hover(hover == Some(&Act::Field(at))).focused(on), theme);
            caret = field.paint_in(Style::Quiet, p, theme, words_in(*r, p.scale), on, hint).or(caret);
        }
        if let (Some(why), Some(r)) = (&self.failed, l.failed) {
            p.text(r, why, Style::Note, Align::Start, theme.status_label("error"));
        }
        look::button(p, l.cancel, "Cancel", None, look::Kind::Plain, look::State::hover(hover == Some(&Act::Cancel)), theme);
        let ready = self.ready();
        let icon = self.busy.then_some(Icon::Spinner(step));
        look::button(p, l.accept, if self.busy { "" } else { self.accept }, icon, look::Kind::Main, look::State::hover(hover == Some(&Act::Accept)).off(!ready), theme);
        caret
    }

    pub(super) fn describe(&self, l: &Laid, rows: &mut String) {
        let _ = writeln!(rows, "devices slip {} {}", l.card, self.title);
        for (at, ((_, field, _), (_, r))) in self.fields.iter().zip(&l.fields).enumerate() {
            let _ = writeln!(rows, "devices field {r} {at} {}", field.describe());
        }
        if let Some(why) = &self.failed {
            let _ = writeln!(rows, "devices slip-failed {} {why}", l.card);
        }
        let _ = writeln!(rows, "devices accept {} {}\ndevices cancel {}", l.accept, self.accept, l.cancel);
    }

    /// Whether what is typed can be sent.
    pub(super) fn ready(&self) -> bool {
        !self.busy && self.said().is_some()
    }

    /// What it says, as the devices are told it.
    pub(super) fn said(&self) -> Option<J> {
        let word = |at: usize| self.fields.get(at).map(|(_, field, _)| field.value.trim()).filter(|word| !word.is_empty());
        let told = |what: &str| J::obj().with("do", what).with("device", self.device.as_str());
        Some(match &self.of {
            Of::Link => told("open").with("link", linked(word(0)?)),
            Of::Place => {
                let (north, east) = place(word(0)?)?;
                told("location").with("north", north).with("east", east)
            }
            Of::Push(app) => {
                let alert = J::obj().with("title", word(0).unwrap_or_default()).with("body", word(1).unwrap_or_default());
                word(0).or(word(1))?;
                told("push").with("app", app.as_str()).with("told", J::obj().with("aps", J::obj().with("alert", alert).with("sound", "default")))
            }
            Of::Rename => told("rename").with("name", word(0)?),
            Of::Install => told("install").with("path", word(0)?),
        })
    }
}

/// A link as a person types one: a site without its first word is one all the
/// same, and what runs on this computer has no certificate.
fn linked(word: &str) -> String {
    if word.contains("://") || word.starts_with("tel:") || word.starts_with("mailto:") || word.starts_with("sms:") {
        return word.to_owned();
    }
    let own = ["localhost", "127.", "10.", "192.168."].iter().any(|start| word.starts_with(start));
    format!("{}://{word}", if own { "http" } else { "https" })
}

/// Two numbers of a place, as every map gives them to be copied.
fn place(words: &str) -> Option<(f64, f64)> {
    let mut parts = words.split([',', ';', ' ']).map(str::trim).filter(|part| !part.is_empty());
    let mut next = || parts.next()?.trim_end_matches('°').parse::<f64>().ok();
    let (north, east) = (next()?, next()?);
    (parts.next().is_none() && (-90. ..=90.).contains(&north) && (-180. ..=180.).contains(&east)).then_some((north, east))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_and_a_place_are_read_as_a_person_writes_them() {
        assert_eq!(linked("example.com/a"), "https://example.com/a");
        assert_eq!(linked("localhost:3000"), "http://localhost:3000");
        assert_eq!(linked("myapp://profile/1"), "myapp://profile/1");
        assert_eq!(place("41.0082, 28.9784"), Some((41.0082, 28.9784)));
        assert_eq!(place("41.0082° 28.9784°"), Some((41.0082, 28.9784)));
        assert_eq!((place("41"), place("91, 3"), place("1, 2, 3")), (None, None, None));
    }
}
