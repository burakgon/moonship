//! Control and a letter in text: the same in a file, a message and a field.
use desktop::window::{
    Event, Key, KeyKind,
    modifiers::{COMMAND, CONTROL, OPTION},
};
use std::borrow::Cow;

const BACKSPACE: u16 = 0x33;
const HOME: u16 = 0x73;
const DELETE: u16 = 0x75;
const END: u16 = 0x77;
const LEFT: u16 = 0x7b;
const RIGHT: u16 = 0x7c;
const DOWN: u16 = 0x7d;
const UP: u16 = 0x7e;

/// The key that does the same, if there is one. On a Mac, Control and a
/// letter move through text and delete it in every program. In a `prompt`,
/// text written to be sent or looked for, they also take back a word or the
/// line as at a shell's prompt, on Linux as well. Those that go by the line
/// keep Control: they mean all of it, however many rows it takes.
pub(super) fn plain(key: &Key, prompt: bool) -> Cow<'_, Key> {
    if key.modifiers & (CONTROL | OPTION | COMMAND) != CONTROL {
        return Cow::Borrowed(key);
    }
    let mac = cfg!(target_os = "macos");
    // By the control character the two type, as a keyboard with no Latin
    // letters types it too.
    let (code, held) = match key.characters.as_str() {
        "\u{1}" if mac => (HOME, CONTROL),
        "\u{5}" if mac => (END, CONTROL),
        "\u{2}" if mac => (LEFT, 0),
        "\u{6}" if mac => (RIGHT, 0),
        "\u{8}" if mac => (BACKSPACE, 0),
        "\u{4}" if mac => (DELETE, 0),
        "\u{b}" if mac || prompt => (DELETE, COMMAND | CONTROL),
        "\u{15}" if prompt => (BACKSPACE, COMMAND | CONTROL),
        "\u{17}" if prompt => (BACKSPACE, OPTION),
        _ => return Cow::Borrowed(key),
    };
    Cow::Owned(stands_for(key, code, held))
}

/// What a page with fields of its own takes an event for. A letter that a
/// dead key or an input method made comes with the key that ended it, and is
/// text as any other: it means nothing else that this key does.
pub(super) fn made(event: &Event) -> Cow<'_, Event> {
    match event {
        Event::Key(key) if key.composing && key.kind == Some(KeyKind::Down) && !key.text.is_empty() => Cow::Owned(Event::Text(key.text.clone())),
        _ => Cow::Borrowed(event),
    }
}

/// Whether a key types something to be seen: a list that nothing has the
/// keys of looks for that. A space alone presses what is in focus, and a key
/// held with Command or Control is a command's.
pub(super) fn types(key: &Key) -> bool {
    key.modifiers & (COMMAND | CONTROL) == 0 && !key.text.trim().is_empty() && !key.text.contains(|c: char| c.is_control() || matches!(c, '\u{f700}'..='\u{f8ff}'))
}

/// Up or Down, for the Control and P or N of a Mac.
pub(super) fn arrow(key: &Key) -> Option<Key> {
    if cfg!(target_os = "linux") || key.modifiers & (CONTROL | OPTION | COMMAND) != CONTROL {
        return None;
    }
    match key.characters.as_str() {
        "\u{10}" => Some(stands_for(key, UP, 0)),
        "\u{e}" => Some(stands_for(key, DOWN, 0)),
        _ => None,
    }
}

fn stands_for(key: &Key, code: u16, held: usize) -> Key {
    Key {
        code,
        modifiers: key.modifiers & !CONTROL | held,
        characters: String::new(),
        base: String::new(),
        shifted: String::new(),
        text: String::new(),
        ..key.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use desktop::window::modifiers::SHIFT;

    fn typed(held: usize, characters: &str) -> Key {
        Key { code: 0x0d, modifiers: held, characters: characters.into(), base: "ц".into(), ..Key::default() }
    }

    #[test]
    fn control_and_a_letter_stand_for_a_plain_key_on_any_keyboard() {
        let word = plain(&typed(CONTROL, "\u{17}"), true).into_owned();
        assert_eq!((word.code, word.modifiers, word.base.as_str()), (BACKSPACE, OPTION, ""));
        // In a file, Control and W is not a prompt's.
        assert_eq!(plain(&typed(CONTROL, "\u{17}"), false).code, 0x0d);
        // Another modifier makes it another key.
        assert_eq!(plain(&typed(CONTROL | OPTION, "\u{17}"), true).code, 0x0d);
        assert_eq!(plain(&typed(COMMAND, "w"), true).code, 0x0d);
        let end = plain(&typed(CONTROL | SHIFT, "\u{5}"), false).into_owned();
        if cfg!(target_os = "macos") {
            assert_eq!((end.code, end.modifiers), (END, CONTROL | SHIFT));
        } else {
            assert_eq!((end.code, end.modifiers), (0x0d, CONTROL | SHIFT));
        }
    }
}
