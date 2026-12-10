//! Keys written as the bytes a program asked for: the kitty keyboard
//! protocol's flags, or xterm's legacy encoding without them. The vectors
//! are kitty's and Ghostty's own test assertions and the specifications'
//! examples, as gathered in docs/research/keyboard-encoding.md; where those
//! disagree, the choice is recorded in docs/decided-while-away.md.

use vt::{Key, KeyAction, KeyEvent, Keypad, Modifiers, Screen};

const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;
const ALT: Modifiers = Modifiers::ALT;
const CTRL: Modifiers = Modifiers::CONTROL;
const SUPER: Modifiers = Modifiers::SUPER;
const CAPS: Modifiers = Modifiers::CAPS_LOCK;
const NUM: Modifiers = Modifiers::NUM_LOCK;

fn press(key: Key) -> KeyEvent<'static> {
    KeyEvent { key, action: KeyAction::Press, modifiers: NONE, shifted: None, base: None, text: "" }
}

fn char(c: char) -> KeyEvent<'static> {
    press(Key::Char(c))
}

trait Event: Sized {
    fn with(self, modifiers: Modifiers) -> Self;
    fn shifted(self, c: char) -> Self;
    fn base(self, c: char) -> Self;
    fn text(self, text: &'static str) -> Self;
    fn repeat(self) -> Self;
    fn release(self) -> Self;
}

impl Event for KeyEvent<'static> {
    fn with(self, modifiers: Modifiers) -> Self {
        KeyEvent { modifiers, ..self }
    }
    fn shifted(self, c: char) -> Self {
        KeyEvent { shifted: Some(c), ..self }
    }
    fn base(self, c: char) -> Self {
        KeyEvent { base: Some(c), ..self }
    }
    fn text(self, text: &'static str) -> Self {
        KeyEvent { text, ..self }
    }
    fn repeat(self) -> Self {
        KeyEvent { action: KeyAction::Repeat, ..self }
    }
    fn release(self) -> Self {
        KeyEvent { action: KeyAction::Release, ..self }
    }
}

/// The bytes for a key on a screen whose program set these kitty flags and
/// sent these other sequences first.
fn encode(flags: u8, setup: &[u8], event: KeyEvent) -> Vec<u8> {
    let mut s = Screen::new(80, 24);
    s.feed(setup);
    if flags != 0 {
        s.feed(format!("\x1b[={flags};1u").as_bytes());
    }
    s.modes().key(&event)
}

#[track_caller]
fn check(flags: u8, event: KeyEvent, expected: &[u8]) {
    let got = encode(flags, b"", event);
    assert_eq!(got.escape_ascii().to_string(), expected.escape_ascii().to_string(), "{event:?} with flags {flags}");
}

/// kitty's assertions for functional keys with no flags: plain, shift, ctrl,
/// ctrl+alt, ctrl+shift, alt+shift (`kitty_tests/keys.py` L90-L115), but
/// for the keypad's navigation keys, which a Mac keypad has not.
const KITTY_FUNCTIONAL: &[(Key, [&[u8]; 6])] = &[
    (Key::Enter, [b"\x0d", b"\x0d", b"\x0d", b"\x1b\x0d", b"\x0d", b"\x1b\x0d"]),
    (Key::Keypad(Keypad::Enter), [b"\x0d", b"\x0d", b"\x0d", b"\x1b\x0d", b"\x0d", b"\x1b\x0d"]),
    (Key::Escape, [b"\x1b", b"\x1b", b"\x1b", b"\x1b\x1b", b"\x1b", b"\x1b\x1b"]),
    (Key::Backspace, [b"\x7f", b"\x7f", b"\x08", b"\x1b\x08", b"\x08", b"\x1b\x7f"]),
    (Key::Tab, [b"\x09", b"\x1b[Z", b"\x09", b"\x1b\x09", b"\x1b[Z", b"\x1b\x1b[Z"]),
    (Key::Insert, [b"\x1b[2~", b"\x1b[2;2~", b"\x1b[2;5~", b"\x1b[2;7~", b"\x1b[2;6~", b"\x1b[2;4~"]),
    (Key::Delete, [b"\x1b[3~", b"\x1b[3;2~", b"\x1b[3;5~", b"\x1b[3;7~", b"\x1b[3;6~", b"\x1b[3;4~"]),
    (Key::PageUp, [b"\x1b[5~", b"\x1b[5;2~", b"\x1b[5;5~", b"\x1b[5;7~", b"\x1b[5;6~", b"\x1b[5;4~"]),
    (Key::PageDown, [b"\x1b[6~", b"\x1b[6;2~", b"\x1b[6;5~", b"\x1b[6;7~", b"\x1b[6;6~", b"\x1b[6;4~"]),
    (Key::Home, [b"\x1b[H", b"\x1b[1;2H", b"\x1b[1;5H", b"\x1b[1;7H", b"\x1b[1;6H", b"\x1b[1;4H"]),
    (Key::End, [b"\x1b[F", b"\x1b[1;2F", b"\x1b[1;5F", b"\x1b[1;7F", b"\x1b[1;6F", b"\x1b[1;4F"]),
    (Key::F(1), [b"\x1bOP", b"\x1b[1;2P", b"\x1b[1;5P", b"\x1b[1;7P", b"\x1b[1;6P", b"\x1b[1;4P"]),
    (Key::F(2), [b"\x1bOQ", b"\x1b[1;2Q", b"\x1b[1;5Q", b"\x1b[1;7Q", b"\x1b[1;6Q", b"\x1b[1;4Q"]),
    (Key::F(3), [b"\x1bOR", b"\x1b[13;2~", b"\x1b[13;5~", b"\x1b[13;7~", b"\x1b[13;6~", b"\x1b[13;4~"]),
    (Key::F(4), [b"\x1bOS", b"\x1b[1;2S", b"\x1b[1;5S", b"\x1b[1;7S", b"\x1b[1;6S", b"\x1b[1;4S"]),
    (Key::F(5), [b"\x1b[15~", b"\x1b[15;2~", b"\x1b[15;5~", b"\x1b[15;7~", b"\x1b[15;6~", b"\x1b[15;4~"]),
    (Key::F(6), [b"\x1b[17~", b"\x1b[17;2~", b"\x1b[17;5~", b"\x1b[17;7~", b"\x1b[17;6~", b"\x1b[17;4~"]),
    (Key::F(7), [b"\x1b[18~", b"\x1b[18;2~", b"\x1b[18;5~", b"\x1b[18;7~", b"\x1b[18;6~", b"\x1b[18;4~"]),
    (Key::F(8), [b"\x1b[19~", b"\x1b[19;2~", b"\x1b[19;5~", b"\x1b[19;7~", b"\x1b[19;6~", b"\x1b[19;4~"]),
    (Key::F(9), [b"\x1b[20~", b"\x1b[20;2~", b"\x1b[20;5~", b"\x1b[20;7~", b"\x1b[20;6~", b"\x1b[20;4~"]),
    (Key::F(10), [b"\x1b[21~", b"\x1b[21;2~", b"\x1b[21;5~", b"\x1b[21;7~", b"\x1b[21;6~", b"\x1b[21;4~"]),
    (Key::F(11), [b"\x1b[23~", b"\x1b[23;2~", b"\x1b[23;5~", b"\x1b[23;7~", b"\x1b[23;6~", b"\x1b[23;4~"]),
    (Key::F(12), [b"\x1b[24~", b"\x1b[24;2~", b"\x1b[24;5~", b"\x1b[24;7~", b"\x1b[24;6~", b"\x1b[24;4~"]),
    (Key::Up, [b"\x1b[A", b"\x1b[1;2A", b"\x1b[1;5A", b"\x1b[1;7A", b"\x1b[1;6A", b"\x1b[1;4A"]),
    (Key::Down, [b"\x1b[B", b"\x1b[1;2B", b"\x1b[1;5B", b"\x1b[1;7B", b"\x1b[1;6B", b"\x1b[1;4B"]),
    (Key::Right, [b"\x1b[C", b"\x1b[1;2C", b"\x1b[1;5C", b"\x1b[1;7C", b"\x1b[1;6C", b"\x1b[1;4C"]),
    (Key::Left, [b"\x1b[D", b"\x1b[1;2D", b"\x1b[1;5D", b"\x1b[1;7D", b"\x1b[1;6D", b"\x1b[1;4D"]),
];

/// kitty's assertions for text keys with no flags: the key, its shifted key,
/// then plain, shift, alt, shift+alt, ctrl, ctrl+alt (`kitty_tests/keys.py`
/// L119-L400).
const KITTY_TEXT: &[(char, char, [&[u8]; 6])] = &[
    ('\x60', '~', [b"\x60", b"~", b"\x1b\x60", b"\x1b~", b"\x60", b"\x1b\x60"]),
    ('1', '!', [b"1", b"!", b"\x1b1", b"\x1b!", b"1", b"\x1b1"]),
    ('2', '@', [b"2", b"@", b"\x1b2", b"\x1b@", b"\x00", b"\x1b\x00"]),
    ('3', '#', [b"3", b"#", b"\x1b3", b"\x1b#", b"\x1b", b"\x1b\x1b"]),
    ('4', '$', [b"4", b"$", b"\x1b4", b"\x1b$", b"\x1c", b"\x1b\x1c"]),
    ('5', '%', [b"5", b"%", b"\x1b5", b"\x1b%", b"\x1d", b"\x1b\x1d"]),
    ('6', '^', [b"6", b"^", b"\x1b6", b"\x1b^", b"\x1e", b"\x1b\x1e"]),
    ('7', '&', [b"7", b"&", b"\x1b7", b"\x1b&", b"\x1f", b"\x1b\x1f"]),
    ('8', '*', [b"8", b"*", b"\x1b8", b"\x1b*", b"\x7f", b"\x1b\x7f"]),
    ('9', '(', [b"9", b"(", b"\x1b9", b"\x1b(", b"9", b"\x1b9"]),
    ('0', ')', [b"0", b")", b"\x1b0", b"\x1b)", b"0", b"\x1b0"]),
    ('-', '_', [b"-", b"_", b"\x1b-", b"\x1b_", b"-", b"\x1b-"]),
    ('=', '+', [b"=", b"+", b"\x1b=", b"\x1b+", b"=", b"\x1b="]),
    ('[', '{', [b"[", b"{", b"\x1b[", b"\x1b{", b"\x1b", b"\x1b\x1b"]),
    (']', '}', [b"]", b"}", b"\x1b]", b"\x1b}", b"\x1d", b"\x1b\x1d"]),
    ('\x5c', '\x7c', [b"\x5c", b"\x7c", b"\x1b\x5c", b"\x1b\x7c", b"\x1c", b"\x1b\x1c"]),
    (';', ':', [b";", b":", b"\x1b;", b"\x1b:", b";", b"\x1b;"]),
    ('\'', '"', [b"'", b"\"", b"\x1b'", b"\x1b\"", b"'", b"\x1b'"]),
    (',', '<', [b",", b"<", b"\x1b,", b"\x1b<", b",", b"\x1b,"]),
    ('.', '>', [b".", b">", b"\x1b.", b"\x1b>", b".", b"\x1b."]),
    ('/', '?', [b"/", b"?", b"\x1b/", b"\x1b?", b"\x1f", b"\x1b\x1f"]),
    ('a', 'A', [b"a", b"A", b"\x1ba", b"\x1bA", b"\x01", b"\x1b\x01"]),
    ('b', 'B', [b"b", b"B", b"\x1bb", b"\x1bB", b"\x02", b"\x1b\x02"]),
    ('c', 'C', [b"c", b"C", b"\x1bc", b"\x1bC", b"\x03", b"\x1b\x03"]),
    ('d', 'D', [b"d", b"D", b"\x1bd", b"\x1bD", b"\x04", b"\x1b\x04"]),
    ('e', 'E', [b"e", b"E", b"\x1be", b"\x1bE", b"\x05", b"\x1b\x05"]),
    ('f', 'F', [b"f", b"F", b"\x1bf", b"\x1bF", b"\x06", b"\x1b\x06"]),
    ('g', 'G', [b"g", b"G", b"\x1bg", b"\x1bG", b"\x07", b"\x1b\x07"]),
    ('h', 'H', [b"h", b"H", b"\x1bh", b"\x1bH", b"\x08", b"\x1b\x08"]),
    ('i', 'I', [b"i", b"I", b"\x1bi", b"\x1bI", b"\x09", b"\x1b\x09"]),
    ('j', 'J', [b"j", b"J", b"\x1bj", b"\x1bJ", b"\x0a", b"\x1b\x0a"]),
    ('k', 'K', [b"k", b"K", b"\x1bk", b"\x1bK", b"\x0b", b"\x1b\x0b"]),
    ('l', 'L', [b"l", b"L", b"\x1bl", b"\x1bL", b"\x0c", b"\x1b\x0c"]),
    ('m', 'M', [b"m", b"M", b"\x1bm", b"\x1bM", b"\x0d", b"\x1b\x0d"]),
    ('n', 'N', [b"n", b"N", b"\x1bn", b"\x1bN", b"\x0e", b"\x1b\x0e"]),
    ('o', 'O', [b"o", b"O", b"\x1bo", b"\x1bO", b"\x0f", b"\x1b\x0f"]),
    ('p', 'P', [b"p", b"P", b"\x1bp", b"\x1bP", b"\x10", b"\x1b\x10"]),
    ('q', 'Q', [b"q", b"Q", b"\x1bq", b"\x1bQ", b"\x11", b"\x1b\x11"]),
    ('r', 'R', [b"r", b"R", b"\x1br", b"\x1bR", b"\x12", b"\x1b\x12"]),
    ('s', 'S', [b"s", b"S", b"\x1bs", b"\x1bS", b"\x13", b"\x1b\x13"]),
    ('t', 'T', [b"t", b"T", b"\x1bt", b"\x1bT", b"\x14", b"\x1b\x14"]),
    ('u', 'U', [b"u", b"U", b"\x1bu", b"\x1bU", b"\x15", b"\x1b\x15"]),
    ('v', 'V', [b"v", b"V", b"\x1bv", b"\x1bV", b"\x16", b"\x1b\x16"]),
    ('w', 'W', [b"w", b"W", b"\x1bw", b"\x1bW", b"\x17", b"\x1b\x17"]),
    ('x', 'X', [b"x", b"X", b"\x1bx", b"\x1bX", b"\x18", b"\x1b\x18"]),
    ('y', 'Y', [b"y", b"Y", b"\x1by", b"\x1bY", b"\x19", b"\x1b\x19"]),
    ('z', 'Z', [b"z", b"Z", b"\x1bz", b"\x1bZ", b"\x1a", b"\x1b\x1a"]),
];

#[test]
fn functional_keys_without_flags_are_written_as_xterm_writes_them() {
    let columns = [NONE, SHIFT, CTRL, CTRL | ALT, CTRL | SHIFT, ALT | SHIFT];
    for &(key, expected) in KITTY_FUNCTIONAL {
        for (modifiers, bytes) in columns.into_iter().zip(expected) {
            check(0, press(key).with(modifiers), bytes);
        }
    }
}

#[test]
fn text_keys_without_flags_take_shift_alt_and_ctrl_as_xterm_does() {
    for &(key, shifted, expected) in KITTY_TEXT {
        let columns = [
            char(key),
            char(key).with(SHIFT).shifted(shifted),
            char(key).with(ALT),
            char(key).with(SHIFT | ALT).shifted(shifted),
            char(key).with(CTRL),
            char(key).with(CTRL | ALT),
        ];
        for (event, bytes) in columns.into_iter().zip(expected) {
            check(0, event, bytes);
        }
    }
}

#[test]
fn other_keys_without_flags() {
    // kitty_tests/keys.py L404-L423.
    check(0, char(':').with(SHIFT | ALT).shifted('/'), b"\x1b/");
    for c in "~!@#$%^&*()_+{}|:\"<>?".chars() {
        check(0, char(c).with(ALT), format!("\x1b{c}").as_bytes());
    }
    for (modifiers, bytes) in [
        (NONE, &b" "[..]),
        (CTRL | NUM | CAPS, b"\x00"),
        (CTRL, b"\x00"),
        (ALT, b"\x1b "),
        (SHIFT, b" "),
        (CTRL | ALT, b"\x1b\x00"),
        (CTRL | SHIFT, b"\x00"),
        (ALT | SHIFT, b"\x1b "),
    ] {
        check(0, char(' ').with(modifiers).shifted(' '), bytes);
    }
    check(0, char('i').with(CTRL | SHIFT), b"\x1b[105;6u");
    check(0, press(Key::LeftShift).with(SHIFT), b"");
    check(0, press(Key::CapsLock).with(CAPS), b"");
    check(0, char('a'), b"a");
    check(0, char('a').text("a"), b"a");
    check(0, char('a').repeat(), b"a");
    check(0, char('a').release(), b"");
}

#[test]
fn keys_with_flags() {
    // kitty_tests/keys.py L426-L480.
    check(1, char('a'), b"a");
    check(1, press(Key::Escape), b"\x1b[27u");
    check(1, press(Key::Enter), b"\r");
    check(1, press(Key::Enter).with(SHIFT), b"\x1b[13;2u");
    check(1, press(Key::Tab), b"\t");
    check(1, press(Key::Backspace), b"\x7f");
    check(1, press(Key::Tab).with(SHIFT), b"\x1b[9;2u");
    check(1, char('a').with(CTRL), b"\x1b[97;5u");
    check(1, char('a').with(ALT), b"\x1b[97;3u");
    check(1, char('a').with(CTRL | SHIFT), b"\x1b[97;6u");
    check(1, char('a').with(ALT | SHIFT), b"\x1b[97;4u");
    check(1, char(' ').with(CTRL), b"\x1b[32;5u");
    check(1, press(Key::Keypad(Keypad::Digit(0))), b"\x1b[57399u");
    check(1, press(Key::Keypad(Keypad::Digit(0))).with(CTRL), b"\x1b[57399;5u");
    check(1, press(Key::Up), b"\x1b[A");
    check(1, press(Key::Up).with(CTRL), b"\x1b[1;5A");
    check(2, char('a'), b"a");
    check(2, char('a').repeat(), b"\x1b[97;1:2u");
    check(2, char('a').release(), b"\x1b[97;1:3u");
    check(2, char('a').with(SHIFT).release(), b"\x1b[97;2:3u");
    check(3, press(Key::Backspace), b"\x7f");
    check(3, press(Key::Backspace).release(), b"");
    check(3, press(Key::Enter).with(NUM | CAPS), b"\r");
    check(3, press(Key::Enter).with(NUM | CAPS).release(), b"");
    check(4, char('a'), b"a");
    check(4, char('a').shifted('A'), b"a");
    check(4, char('a').with(SHIFT).shifted('A'), b"\x1b[97:65;2u");
    check(4, char('a').base('A'), b"\x1b[97::65u");
    check(4, char('a').with(SHIFT).shifted('A').base('b'), b"\x1b[97:65:98;2u");
    check(8, char('a'), b"\x1b[97u");
    check(8, char('a').repeat(), b"\x1b[97u");
    check(8, char('a').with(CTRL), b"\x1b[97;5u");
    check(8, press(Key::Up), b"\x1b[A");
    check(8, press(Key::LeftShift), b"\x1b[57441u");
    check(8, press(Key::Enter), b"\x1b[13u");
    check(8, press(Key::Enter).with(CTRL), b"\x1b[13;5u");
    check(8, press(Key::Tab), b"\x1b[9u");
    check(8, press(Key::Backspace), b"\x1b[127u");
    check(24, char('a').text("a"), b"\x1b[97;;97u");
    check(24, char('a').with(SHIFT).text("A"), b"\x1b[97;2;65u");
    check(24, char('a').with(SHIFT).text("AB"), b"\x1b[97;2;65:66u");
}

#[test]
fn keys_with_flags_as_ghostty_writes_them() {
    // src/input/key_encode.zig, at the lines named.
    check(1, char('a').text("abcd"), b"abcd"); // L1250
    check(1, char('a').text("a").repeat(), b"a"); // L1263
    check(11, press(Key::Enter).release(), b"\x1b[13;1:3u"); // L1338
    check(11, press(Key::Backspace).release(), b"\x1b[127;1:3u"); // L1349
    check(11, press(Key::Tab).release(), b"\x1b[9;1:3u"); // L1360
    check(1, press(Key::Backspace).with(SHIFT), b"\x1b[127;2u"); // L1371
    check(1, press(Key::Backspace).with(ALT), b"\x1b[127;3u"); // L1386
    check(31, press(Key::Enter), b"\x1b[13u"); // L1428
    check(31, press(Key::LeftControl).with(CTRL), b"\x1b[57442;5u"); // L1444
    check(31, press(Key::LeftControl).with(CTRL).release(), b"\x1b[57442;5:3u"); // L1460
    check(1, press(Key::Delete).text("\x7f"), b"\x1b[3~"); // L1481
    check(9, press(Key::LeftShift).with(SHIFT), b"\x1b[57441;2u"); // L1505
    check(29, char('j').with(CAPS).text("J"), b"\x1b[106;65;74u"); // L1619
    check(29, char(';').with(SHIFT).shifted(':').text(":"), b"\x1b[59:58;2;58u"); // L1638
    check(29, char('ч').base(';').text("ч"), b"\x1b[1095::59;;1095u"); // L1657
    check(29, char('ч').with(SHIFT).shifted('Ч').base(';').text("Ч"), b"\x1b[1095:1063:59;2;1063u"); // L1676
    check(29, char('ч').with(CAPS).base(';').text("Ч"), b"\x1b[1095::59;65;1063u"); // L1695
    check(31, char('ő').with(CTRL).base('[').release(), b"\x1b[337::91;5:3u"); // L1714
    check(1, press(Key::Up).text("\x1e"), b"\x1b[A"); // L1737
    check(5, press(Key::Tab).with(SHIFT), b"\x1b[9;2u"); // L1750
    check(5, press(Key::LeftShift), b""); // L1763
    check(9, press(Key::LeftShift), b"\x1b[57441u"); // L1776
    // Option typing text is not Alt: the text comes, without the modifier.
    check(29, char('w').text("∑"), b"\x1b[119;;8721u"); // L1811, second block
    // Option as Alt types no text.
    check(29, char('w').with(ALT), b"\x1b[119;3u"); // L1811, first block
    // Control types no text.
    check(29, char('j').with(CTRL), b"\x1b[106;5u"); // L1857
    check(29, char('j').with(SHIFT).shifted('J').text("J"), b"\x1b[106:74;2;74u"); // L1876
    // A release carries no text.
    check(31, char('j').with(SHIFT).shifted('J').text("J").release(), b"\x1b[106:74;2:3u"); // L1895
    check(13, press(Key::Delete).text("\x7f"), b"\x1b[3~"); // L1917
    check(31, press(Key::Keypad(Keypad::Digit(1))).text("1"), b"\x1b[57400;;49u"); // L1951
    check(31, press(Key::Backspace), b"\x1b[127u"); // L2001
}

#[test]
fn keys_without_flags_as_ghostty_writes_them() {
    // src/input/key_encode.zig, at the lines named.
    check(0, press(Key::Escape).with(ALT), b"\x1b\x1b"); // L2066
    check(0, char('-').with(CTRL | SHIFT).shifted('_'), b"\x1f"); // L2082
    check(0, char('c').with(CTRL | ALT), b"\x1b\x03"); // L2093
    check(0, char('c').with(ALT), b"\x1bc"); // L2104, L2189
    check(0, char('.').with(ALT | SHIFT).shifted('>'), b"\x1b>"); // L2206
    check(0, char('c').with(CTRL), b"\x03"); // L2237
    check(0, char(' ').with(CTRL), b"\x00"); // L2248
    check(0, press(Key::Backspace).with(CTRL | SHIFT), b"\x08"); // L2259
    check(0, press(Key::Backspace).with(CTRL | ALT | SHIFT), b"\x1b\x08"); // L2271
    check(0, char('p').with(CTRL), b"\x10"); // L2355
    check(0, char('m').with(CTRL | SHIFT).shifted('M'), b"\x1b[109;6u"); // L2454
    check(0, press(Key::Up).with(SHIFT), b"\x1b[1;2A"); // L2468
    check(0, press(Key::Keypad(Keypad::Enter)), b"\r"); // L2479
    check(0, press(Key::Keypad(Keypad::Digit(1))).text("1"), b"1"); // L2490
    check(0, press(Key::Keypad(Keypad::Digit(1))).with(CTRL), b"1"); // L2508
    check(0, press(Key::Menu), b"\x1b[29~"); // L2681
    check(0, press(Key::Tab).with(SHIFT), b"\x1b[Z"); // L2718
    // Command keys are the App's: without flags, nothing reaches the program.
    check(0, char('b').with(SUPER), b""); // L2757
    check(0, char('b').with(SUPER | SHIFT).shifted('B'), b""); // L2770
    check(0, press(Key::Backspace).text("\x7f"), b"\x7f"); // L2783
}

#[test]
fn cursor_keys_in_application_mode_write_ss3_unless_modified() {
    let app = |key, modifiers| encode(0, b"\x1b[?1h", press(key).with(modifiers));
    for (key, letter) in [(Key::Up, 'A'), (Key::Down, 'B'), (Key::Right, 'C'), (Key::Left, 'D'), (Key::Home, 'H'), (Key::End, 'F')] {
        assert_eq!(app(key, NONE), format!("\x1bO{letter}").as_bytes(), "{key:?}");
        assert_eq!(app(key, CTRL), format!("\x1b[1;5{letter}").as_bytes(), "{key:?}");
    }
    // Under any flag but 4 and 16, the mode no longer applies.
    assert_eq!(encode(2, b"\x1b[?1h", press(Key::Up)), b"\x1b[A");
}

#[test]
fn where_the_references_disagree() {
    // docs/research/keyboard-encoding.md, 3.8, by row.
    check(0, char('2').with(CTRL | SHIFT).shifted('@'), b"\x00"); // 2: kitty
    check(2, press(Key::Up), b"\x1b[A"); // 4: no ":1" for a press
    // 7: the keypad's application mode is not honoured.
    assert_eq!(encode(0, b"\x1b=", press(Key::Keypad(Keypad::Digit(1))).text("1")), b"1");
    assert_eq!(encode(0, b"\x1b=", press(Key::Keypad(Keypad::Enter))), b"\r");
    check(0, press(Key::F(13)), b"\x1b[57376u"); // 8: kitty
    check(0, press(Key::F(20)).with(CTRL), b"\x1b[57383;5u");
    check(1, press(Key::Menu), b"\x1b[57363u"); // 9
    check(1, press(Key::CapsLock).with(CAPS), b""); // 10: lock keys need flag 8
    check(8, press(Key::CapsLock).with(CAPS), b"\x1b[57358;65u");
    check(0, char('/').with(CTRL | SHIFT).shifted('?'), b"\x7f"); // 13: kitty's table
    check(0, char('?').with(CTRL), b"\x7f");
    check(0, press(Key::Keypad(Keypad::Digit(5))).with(CTRL), b"\x1d"); // 14: every keypad key folds
    check(5, char('a').with(SHIFT).shifted('A').text("A"), b"A"); // 15: kitty
    check(0, char('ф').with(ALT).base('a'), b"\x1ba"); // 16: kitty
    check(2, press(Key::Escape), b"\x1b[27u"); // 17: Ghostty
    check(2, press(Key::Escape).repeat(), b"\x1b[27;1:2u");
    check(2, press(Key::Escape).release(), b"\x1b[27;1:3u");
    // Command keys reach a program that asked for every key.
    check(1, char('b').with(SUPER), b"\x1b[98;9u");
    // Without flags, a key whose legacy form has no room for Command is not
    // sent as though Command were not held.
    check(0, press(Key::Enter).with(SUPER), b"");
    check(0, press(Key::Backspace).with(SUPER | SHIFT), b"");
    check(0, press(Key::Left).with(SUPER), b"\x1b[1;9D");
    check(1, press(Key::Enter).with(SUPER), b"\x1b[13;9u");
    // The locks are reported with keys that type text only under flag 8.
    check(1, char('a').with(CTRL | CAPS), b"\x1b[97;5u");
    check(1, press(Key::Escape).with(CAPS), b"\x1b[27;65u");
    check(8, char('a').with(CTRL | CAPS), b"\x1b[97;69u");
    // kitty's table: Control and ~ is RS.
    check(0, char('\x60').with(CTRL | SHIFT).shifted('~'), b"\x1e");
    // Another layout's key with Control is the key in the same place on a
    // US keyboard: a Russian С is C, and its Control is an interrupt.
    check(0, char('с').with(CTRL).base('c'), b"\x03");
    check(0, char('ő').with(CTRL).base('['), b"\x1b");
}

#[test]
fn modifier_keys_and_function_keys_up_to_f35() {
    for (key, number) in [
        (Key::LeftShift, 57441),
        (Key::LeftControl, 57442),
        (Key::LeftAlt, 57443),
        (Key::LeftSuper, 57444),
        (Key::RightShift, 57447),
        (Key::RightControl, 57448),
        (Key::RightAlt, 57449),
        (Key::RightSuper, 57450),
        (Key::NumLock, 57360),
        (Key::F(35), 57398),
    ] {
        check(8, press(key), format!("\x1b[{number}u").as_bytes());
    }
    for (n, bytes) in [(1, &b"\x1b[1;2P"[..]), (2, b"\x1b[1;2Q"), (3, b"\x1b[13;2~"), (4, b"\x1b[1;2S"), (5, b"\x1b[15;2~"), (12, b"\x1b[24;2~")] {
        check(1, press(Key::F(n)).with(SHIFT), bytes);
    }
}

#[test]
fn modify_other_keys_writes_a_key_with_modifiers_as_xterm_does_once_asked() {
    // Ghostty's own vectors (src/input/key_encode.zig, function_keys.zig),
    // once a program asks as vim does: CSI > 4 ; 2 m.
    let two = b"\x1b[>4;2m";
    assert_eq!(encode(0, two, char('p').with(CTRL)), b"\x1b[27;5;112~");
    assert_eq!(encode(0, b"", char('p').with(CTRL)), b"\x10");
    // At 1, keys go as they would, as Ghostty writes only 2's.
    assert_eq!(encode(0, b"\x1b[>4;1m", char('p').with(CTRL)), b"\x10");
    assert_eq!(encode(0, two, char('h').with(CTRL | SHIFT).shifted('H')), b"\x1b[27;6;72~");
    assert_eq!(encode(0, two, press(Key::Escape).with(ALT)), b"\x1b[27;3;27~");
    assert_eq!(encode(0, two, press(Key::Backspace).with(CTRL | ALT | SHIFT)), b"\x1b[27;8;127~");
    assert_eq!(encode(0, two, press(Key::Tab).with(SHIFT)), b"\x1b[27;2;9~");
    assert_eq!(encode(0, b"", press(Key::Tab).with(SHIFT)), b"\x1b[Z");
    assert_eq!(encode(0, two, press(Key::Enter).with(ALT)), b"\x1b[27;3;13~");
    // Control and Backspace stays what it was; so do keys alone, text
    // typed, and Command keys, the App's.
    assert_eq!(encode(0, two, press(Key::Backspace).with(CTRL)), b"\x08");
    assert_eq!(encode(0, two, press(Key::Enter)), b"\r");
    assert_eq!(encode(0, two, char('h').with(SHIFT).shifted('H').text("H")), b"H");
    assert_eq!(encode(0, two, char('c').with(SUPER)), b"");
    // Set back, as vim does as it ends (CSI > 4 ; m), or with no value.
    assert_eq!(encode(0, b"\x1b[>4;2m\x1b[>4;m", char('p').with(CTRL)), b"\x10");
    assert_eq!(encode(0, b"\x1b[>4;2m\x1b[>4m", char('p').with(CTRL)), b"\x10");
    // The kitty keyboard protocol's flags come first.
    assert_eq!(encode(1, two, char('p').with(CTRL)), b"\x1b[112;5u");
}

#[test]
fn a_program_asking_how_other_keys_are_written_hears_it() {
    // XTQMODKEYS, as vim asks: CSI ? 4 m.
    let mut s = Screen::new(10, 2);
    s.feed(b"\x1b[?4m");
    assert_eq!(s.take_events(), [vt::Event::Reply(b"\x1b[>4;0m".to_vec())]);
    s.feed(b"\x1b[>4;2m\x1b[?4m");
    assert_eq!(s.take_events(), [vt::Event::Reply(b"\x1b[>4;2m".to_vec())]);
    // A snapshot carries it on.
    let mut copy = Screen::new(10, 2);
    copy.feed(&s.snapshot());
    copy.feed(b"\x1b[?4m");
    assert_eq!(copy.take_events(), [vt::Event::Reply(b"\x1b[>4;2m".to_vec())]);
}
