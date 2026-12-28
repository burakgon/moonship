//! The key that sends in Claude Code's own prompt. A person may have given
//! Return to a new line there and another key to sending, in the
//! `keybindings.json` of their account's folder: what a chat types would then
//! stand in the prompt as a line more, and never go.
use crate::chat::js::J;
use std::path::Path;

const RETURN: &[u8] = b"\r";
/// The most of such a file that is read.
const LARGEST: u64 = 256 * 1024;

/// The key of the account that keeps the conversation `transcript`, as its
/// file says now.
pub fn key(transcript: &Path) -> Vec<u8> {
    // In `projects/FOLDER/SESSION.jsonl` of that account's folder.
    let file = transcript.ancestors().nth(3).map(|home| home.join("keybindings.json"));
    file.and_then(|file| crate::sys::small_text(&file, LARGEST)).map_or_else(|| RETURN.to_vec(), |text| of(&text))
}

/// The key that sends by the bindings `text`: Return, unless that does
/// something else and another does this. The last word on a key holds, and
/// none that is pressed after another one is taken.
fn of(text: &str) -> Vec<u8> {
    let bindings = J::parse(text).unwrap_or_default();
    let mut keys: Vec<((u32, u8), Option<&str>)> = vec![];
    for block in bindings.arr("bindings").iter().filter(|block| matches!(block.str("context"), Some("Chat" | "Global"))) {
        for (name, does) in block.get("bindings").map(J::members).unwrap_or_default() {
            if let Some(key) = named(name) {
                keys.retain(|(known, _)| *known != key);
                keys.push((key, does.as_str()));
            }
        }
    }
    let sends = |does: &Option<&str>| *does == Some("chat:submit");
    if keys.iter().find(|(key, _)| *key == (13, 0)).is_none_or(|(_, does)| sends(does)) {
        return RETURN.to_vec();
    }
    // As every terminal can say a key, whatever way it was asked to.
    keys.iter().rfind(|(_, does)| sends(does)).map_or_else(|| RETURN.to_vec(), |((code, held), _)| format!("\x1b[{code};{}u", held + 1).into_bytes())
}

/// A key by its name there, with what is held; none for one that comes after
/// another, or that has no letter of its own.
fn named(name: &str) -> Option<(u32, u8)> {
    let name = name.trim().to_lowercase();
    let mut parts: Vec<&str> = name.split('+').collect();
    let key = parts.pop()?;
    let held = parts.into_iter().try_fold(0, |held, part| {
        Some(held | match part {
            "shift" => 1,
            "alt" | "opt" | "option" | "meta" => 2,
            "ctrl" | "control" => 4,
            "cmd" | "command" | "super" | "win" => 8,
            _ => return None,
        })
    })?;
    let mut letters = key.chars();
    let code = match key {
        "enter" | "return" => 13,
        "tab" => 9,
        "space" => 32,
        "escape" | "esc" => 27,
        "backspace" => 127,
        _ => letters.next().filter(|_| letters.next().is_none())? as u32,
    };
    Some((code, held))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_by_the_key_its_person_gave_to_sending() {
        let bound = |chat: &str| String::from_utf8(of(&format!(r#"{{"bindings":[{{"context":"Chat","bindings":{{{chat}}}}}]}}"#))).unwrap();
        for (chat, key) in [
            (r#""enter":"chat:newline","ctrl+enter":"chat:submit""#, "\x1b[13;5u"),
            (r#""Return":"chat:newline","shift+cmd+s":"chat:submit""#, "\x1b[115;10u"),
            // Return still sends, whatever else does; so it does where
            // nothing that can be typed is left.
            (r#""ctrl+enter":"chat:submit""#, "\r"),
            (r#""enter":"chat:newline""#, "\r"),
            (r#""enter":"chat:newline","ctrl+x ctrl+s":"chat:submit""#, "\r"),
            (r#""enter":"chat:newline","ctrl+enter":"chat:submit","enter":"chat:submit""#, "\r"),
            (r#""enter":null,"meta+enter":"chat:submit""#, "\x1b[13;3u"),
        ] {
            assert_eq!(bound(chat), key, "{chat}");
        }
        assert_eq!((of("// mine\n{}"), of(r#"{"bindings":[{"context":"Autocomplete","bindings":{"enter":"chat:newline","tab":"chat:submit"}}]}"#)), (RETURN.to_vec(), RETURN.to_vec()));
        assert_eq!(key(Path::new("/nowhere/projects/-w/a.jsonl")), RETURN);
    }
}
