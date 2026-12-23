//! The key that sends what is written: Return, or ⌘Return where the person
//! chose that in Settings, and Return is a new line then. A chat's field,
//! the cards over it and the page that starts work ask here, and so does
//! every sentence that names the key.

use desktop::window::{Key, modifiers};
use std::cell::Cell;

/// The codes of Return, and of the number pad's Enter.
const RETURN: u16 = 0x24;
const ENTER: u16 = 0x4c;

thread_local! {
    /// Whether Return sends only with ⌘ held, as the settings' `send-with`
    /// says.
    static HELD: Cell<bool> = const { Cell::new(false) };
}

/// Return sends with ⌘ held alone from now on, or by itself.
pub fn set_send_held(held: bool) {
    HELD.set(held);
}

/// Whether it is ⌘Return that sends, and Return a new line.
pub fn send_held() -> bool {
    HELD.get()
}

/// Whether a key is held with ⌘, or on Linux with Ctrl.
pub fn primary(key: &Key) -> bool {
    key.modifiers & modifiers::COMMAND != 0 || cfg!(target_os = "linux") && key.modifiers & modifiers::CONTROL != 0
}

/// Whether a press sends what is written. With ⇧ none does; one that ends
/// what an input method composes is its own.
pub fn sends(key: &Key) -> bool {
    matches!(key.code, RETURN | ENTER) && !key.composing && key.modifiers & modifiers::SHIFT == 0 && (!send_held() || primary(key))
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

/// The key that sends, as a button has it.
pub fn send_sign() -> &'static str {
    key_signed(send_held())
}

/// For tests: ⌘Return is what sends until this is dropped, whatever becomes
/// of the test.
#[cfg(test)]
pub struct ByCommandReturn;

#[cfg(test)]
impl ByCommandReturn {
    pub fn new() -> ByCommandReturn {
        set_send_held(true);
        ByCommandReturn
    }
}

#[cfg(test)]
impl Drop for ByCommandReturn {
    fn drop(&mut self) {
        set_send_held(false);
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
                assert_eq!(sends(&pressed(code, held)), by_return, "{code:#x} with {held:#x}");
                let _held = ByCommandReturn::new();
                assert_eq!(sends(&pressed(code, held)), by_command, "{code:#x} with {held:#x}, ⌘Return chosen");
            }
        }
        // Return that ends what an input method composes sends nothing.
        assert!(!sends(&Key { composing: true, ..pressed(RETURN, 0) }));
        assert!(!sends(&pressed(0x31, 0)));
        assert_eq!((send_key(), send_sign()), ("Return", "↩"));
        let _held = ByCommandReturn::new();
        assert_eq!((send_key(), send_sign()), if cfg!(target_os = "linux") { ("Ctrl+Return", "Ctrl+↩") } else { ("⌘Return", "⌘↩") });
    }
}
