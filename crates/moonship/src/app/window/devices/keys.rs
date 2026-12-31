//! A key of this keyboard as a device knows it: by the numbers USB has for
//! keys (HID Usage Tables, page 7), which both systems go by.
use desktop::window::{Key, modifiers};

/// The keys that type nothing, or that a device has to be pressed itself to
/// do what they do there.
pub(super) fn special(code: u16) -> Option<u32> {
    Some(match code {
        0x24 | 0x4c => 40,
        0x35 => 41,
        0x33 => 42,
        0x30 => 43,
        0x73 => 74,
        0x74 => 75,
        0x75 => 76,
        0x77 => 77,
        0x79 => 78,
        0x7c => 79,
        0x7b => 80,
        0x7d => 81,
        0x7e => 82,
        _ => return None,
    })
}

/// The keys held with it, from the left hand's.
pub(super) fn held(of: usize) -> Vec<u32> {
    let all = [(modifiers::CONTROL, 224), (modifiers::SHIFT, 225), (modifiers::OPTION, 226), (modifiers::COMMAND, 227)];
    all.into_iter().filter(|(one, _)| of & one != 0).map(|(_, usage)| usage).collect()
}

/// The key of a letter, a figure or a sign that is pressed together with
/// Command or Control: by what it says on it, wherever that is on this
/// keyboard.
pub(super) fn letter(key: &Key) -> Option<u32> {
    let one = key.base.chars().next()?.to_ascii_lowercase();
    Some(match one {
        'a'..='z' => 4 + u32::from(one) - u32::from('a'),
        '1'..='9' => 30 + u32::from(one) - u32::from('1'),
        '0' => 39,
        ' ' => 44,
        '-' => 45,
        '=' | '+' => 46,
        '[' => 47,
        ']' => 48,
        '\\' => 49,
        ';' => 51,
        '\'' => 52,
        '`' => 53,
        ',' => 54,
        '.' => 55,
        '/' => 56,
        // Turkish letters stand where these are.
        'ı' => 12,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_known_by_its_number_on_a_device() {
        assert_eq!((special(0x24), special(0x7e), special(0x00)), (Some(40), Some(82), None));
        assert_eq!(held(modifiers::COMMAND | modifiers::SHIFT), [225, 227]);
        let key = |base: &str| letter(&Key { base: base.into(), ..Key::default() });
        assert_eq!((key("a"), key("Z"), key("1"), key("0"), key("ş")), (Some(4), Some(29), Some(30), Some(39), None));
    }
}
