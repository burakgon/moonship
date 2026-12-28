//! The key that sends what is written: Return, or ⌘Return where the person
//! chose that in Settings, and Return is a new line then; or, as they may
//! choose too, Return for one line and ⌘Return for several. In a block of
//! code Return is a line of it whatever they chose, and ⌘Return sends. A
//! chat's field, the cards over it and the page that starts work ask here,
//! and so does every sentence that names the key.

use crate::app::multiline::Editor;
use crate::settings::SendWith;
use desktop::window::{Key, modifiers};
use std::cell::Cell;

/// The codes of Return, and of the number pad's Enter.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;

thread_local! {
    /// What sends, as the settings' `send-with` says.
    static WITH: Cell<SendWith> = const { Cell::new(SendWith::Return) };
}

/// What sends from now on.
pub fn set_send_with(with: SendWith) {
    WITH.set(with);
}

pub fn send_with() -> SendWith {
    WITH.get()
}

/// Whether it is ⌘Return that sends, and Return a new line, whatever is
/// written.
pub fn send_held() -> bool {
    send_with() == SendWith::Held
}

/// Whether it is ⌘Return that sends what stands in this field, with the
/// caret where it is.
pub fn held_in(field: &Editor) -> bool {
    send_held() || send_with() == SendWith::OneLine && field.field.value.contains('\n') || field.keeps_return()
}

/// Whether a key is held with ⌘, or on Linux with Ctrl.
pub fn primary(key: &Key) -> bool {
    key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0
}

/// Whether a press sends what is written, where ⌘Return is what sends or,
/// if not `held`, Return. With ⇧ none does; one that ends what an input
/// method composes is its own.
pub fn sends(key: &Key, held: bool) -> bool {
    matches!(key.code, RETURN | ENTER) && !key.composing && key.modifiers & modifiers::SHIFT == 0 && (!held || primary(key))
}

/// Return, or Return with ⌘ held, as a sentence names it.
pub fn key_named(held: bool) -> &'static str {
    match (held, cfg!(target_os = "linux")) {
        (false, _) => "Return",
        (true, false) => "⌘Return",
        (true, true) => "Ctrl+Return",
    }
}

/// The key that sends, as a sentence names it.
pub fn send_key() -> &'static str {
    key_named(send_held())
}

/// Return, or Return with ⌘ held, as a button has it after its name.
pub fn key_signed(held: bool) -> &'static str {
    match (held, cfg!(target_os = "linux")) {
        (false, _) => "↩",
        (true, false) => "⌘↩",
        (true, true) => "Ctrl+↩",
    }
}

/// For tests: something else than Return is what sends until this is
/// dropped, whatever becomes of the test.
#[cfg(test)]
pub struct ByCommandReturn;

#[cfg(test)]
impl ByCommandReturn {
    pub fn new() -> ByCommandReturn {
        ByCommandReturn::set(SendWith::Held)
    }

    pub fn set(with: SendWith) -> ByCommandReturn {
        set_send_with(with);
        ByCommandReturn
    }
}

#[cfg(test)]
impl Drop for ByCommandReturn {
    fn drop(&mut self) {
        set_send_with(SendWith::Return);
    }
}

/// For tests: a key as pressed with `held`.
#[cfg(test)]
pub fn pressed(code: u16, held: usize) -> Key {
    Key { kind: Some(desktop::window::KeyKind::Down), code, modifiers: held, ..Key::default() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_sends_alone_and_with_command_or_only_with_command_where_that_was_chosen() {
        let command = if cfg!(target_os = "linux") { modifiers::CONTROL } else { modifiers::COMMAND };
        for code in [RETURN, ENTER] {
            for (held, by_return, by_command) in [(0, true, false), (command, true, true), (modifiers::SHIFT, false, false), (modifiers::SHIFT | command, false, false), (modifiers::OPTION, true, false)] {
                assert_eq!(sends(&pressed(code, held), send_held()), by_return, "{code:#x} with {held:#x}");
                let _held = ByCommandReturn::new();
                assert_eq!(sends(&pressed(code, held), send_held()), by_command, "{code:#x} with {held:#x}, ⌘Return chosen");
            }
        }
        // Return that ends what an input method composes sends nothing.
        assert!(!sends(&Key { composing: true, ..pressed(RETURN, 0) }, false));
        assert!(!sends(&pressed(0x31, 0), false));
        assert_eq!((send_key(), key_signed(false)), ("Return", "↩"));
        let _held = ByCommandReturn::new();
        assert_eq!((send_key(), key_signed(send_held())), if cfg!(target_os = "linux") { ("Ctrl+Return", "Ctrl+↩") } else { ("⌘Return", "⌘↩") });
    }

    /// Return in a block of code is a line of it: ⌘Return sends from there,
    /// and is never what allows an agent something meanwhile.
    #[test]
    fn in_a_block_of_code_command_return_sends() {
        assert!(!held_in(&Editor::chat("let a;".into())));
        assert!(held_in(&Editor::chat("```\nlet a;".into())));
        assert!(!held_in(&Editor::chat("```\nlet a;\n```".into())));
        let _held = ByCommandReturn::new();
        assert!(held_in(&Editor::chat("let a;".into())));
    }

    /// Return sends one line; with a line more it makes lines, and the key
    /// that sends is named by what stands in the field.
    #[test]
    fn return_sends_one_line_and_makes_lines_in_several_where_that_was_chosen() {
        let _one = ByCommandReturn::set(SendWith::OneLine);
        let sent_by = |words: &str| key_signed(held_in(&Editor::chat(words.into())));
        let command = key_signed(true);
        assert_eq!(["", "Look at the bench", "Look at the bench\n", "Look at the bench\nand mend it"].map(sent_by), ["↩", "↩", command, command]);
        assert!(!send_held() && send_key() == "Return");
    }
}
