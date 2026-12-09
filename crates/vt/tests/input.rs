//! The terminal engine's other seam: what the user does goes in, the bytes
//! the program asked for come out, as the program's modes say.

use vt::{Modifiers, Mouse, MouseButton, MouseEvent, Screen, Wheel};

fn modes(bytes: &[u8]) -> vt::Modes {
    let mut s = Screen::new(80, 24);
    s.feed(bytes);
    s.modes()
}

fn at(event: MouseEvent, col: u16, row: u16) -> Mouse {
    Mouse { event, col, row, x: 0, y: 0, modifiers: Modifiers::NONE }
}

fn bytes(b: Option<Vec<u8>>) -> Option<String> {
    b.map(|b| String::from_utf8_lossy(&b).into_owned())
}

#[test]
fn a_paste_ends_its_lines_as_the_return_key_does() {
    assert_eq!(modes(b"").paste("echo hi\nls\r\npwd"), b"echo hi\rls\rpwd");
}

#[test]
fn a_bracketed_paste_is_marked_and_keeps_its_lines() {
    assert_eq!(modes(b"\x1b[?2004h").paste("a\nb"), b"\x1b[200~a\nb\x1b[201~");
    assert_eq!(modes(b"\x1b[?2004h\x1b[?2004l").paste("a\nb"), b"a\rb");
}

#[test]
fn a_paste_drops_control_characters_so_it_cannot_end_its_own_bracket() {
    let text = "a\x1b[201~b\x03c\td\x7fe\u{9b}f\u{0}";
    assert_eq!(modes(b"\x1b[?2004h").paste(text), "\x1b[200~a[201~bc\tdef\x1b[201~".as_bytes());
    assert_eq!(modes(b"").paste(text), "a[201~bc\tdef".as_bytes());
}

#[test]
fn focus_changes_are_sent_only_to_a_program_that_asked() {
    assert_eq!(modes(b"").focus(true), None);
    let m = modes(b"\x1b[?1004h");
    assert_eq!((m.focus(true), m.focus(false)), (Some(&b"\x1b[I"[..]), Some(&b"\x1b[O"[..])));
}

#[test]
fn the_mouse_is_sent_nothing_until_a_program_asks() {
    let m = modes(b"");
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Left), 0, 0)), None);
    assert_eq!(m.mouse(at(MouseEvent::Motion { held: None }, 0, 0)), None);
}

#[test]
fn x10_mode_sends_presses_of_the_three_buttons_alone() {
    let m = modes(b"\x1b[?9h");
    let mut press = at(MouseEvent::Press(MouseButton::Left), 0, 0);
    assert_eq!(bytes(m.mouse(press)).as_deref(), Some("\x1b[M !!"));
    // Without modifiers.
    press.modifiers = Modifiers::CONTROL;
    assert_eq!(bytes(m.mouse(press)).as_deref(), Some("\x1b[M !!"));
    for event in [MouseEvent::Release(MouseButton::Left), MouseEvent::Wheel(Wheel::Up), MouseEvent::Press(MouseButton::Back), MouseEvent::Motion { held: Some(MouseButton::Left) }] {
        assert_eq!(m.mouse(at(event, 0, 0)), None, "{event:?}");
    }
}

#[test]
fn normal_tracking_sends_presses_releases_and_the_wheel_with_modifiers() {
    let m = modes(b"\x1b[?1000h");
    let mut press = at(MouseEvent::Press(MouseButton::Right), 4, 2);
    press.modifiers = Modifiers::SHIFT;
    // Right is 2, shift adds 4; each byte is 32 more than its number, and
    // positions count from 1.
    assert_eq!(bytes(m.mouse(press)).as_deref(), Some("\x1b[M&%#"));
    // A release says only that some button was released.
    assert_eq!(bytes(m.mouse(at(MouseEvent::Release(MouseButton::Right), 4, 2))).as_deref(), Some("\x1b[M#%#"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Wheel(Wheel::Down), 4, 2))).as_deref(), Some("\x1b[Ma%#"));
    let mut wheel = at(MouseEvent::Wheel(Wheel::Up), 0, 0);
    wheel.modifiers = Modifiers::ALT | Modifiers::CONTROL;
    assert_eq!(m.mouse(wheel), Some(vec![0x1b, b'[', b'M', 32 + 64 + 8 + 16, b'!', b'!']));
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Forward), 0, 0)), Some(vec![0x1b, b'[', b'M', 32 + 129, b'!', b'!']));
    assert_eq!(m.mouse(at(MouseEvent::Motion { held: Some(MouseButton::Left) }, 0, 0)), None, "no motion");
}

#[test]
fn drag_tracking_adds_motion_while_a_button_is_held_and_any_event_tracking_all_motion() {
    let m = modes(b"\x1b[?1002h");
    assert_eq!(bytes(m.mouse(at(MouseEvent::Motion { held: Some(MouseButton::Left) }, 1, 1))).as_deref(), Some("\x1b[M@\"\""));
    assert_eq!(m.mouse(at(MouseEvent::Motion { held: None }, 1, 1)), None);
    let m = modes(b"\x1b[?1003h");
    assert_eq!(bytes(m.mouse(at(MouseEvent::Motion { held: None }, 1, 1))).as_deref(), Some("\x1b[MC\"\""));
}

#[test]
fn positions_a_byte_cannot_hold_are_not_sent() {
    let m = modes(b"\x1b[?1000h");
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Left), 222, 0)), Some(vec![0x1b, b'[', b'M', 32, 255, 33]));
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Left), 223, 0)), None);
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Left), 0, 223)), None);
}

#[test]
fn utf8_mode_writes_large_numbers_as_utf8() {
    let m = modes(b"\x1b[?1000h\x1b[?1005h");
    assert_eq!(bytes(m.mouse(at(MouseEvent::Press(MouseButton::Left), 200, 0))).as_deref(), Some("\x1b[M \u{e9}!"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Press(MouseButton::Left), 2014, 0))).as_deref(), Some("\x1b[M \u{7ff}!"));
    assert_eq!(m.mouse(at(MouseEvent::Press(MouseButton::Left), 2015, 0)), None);
    assert_eq!(bytes(m.mouse(at(MouseEvent::Press(MouseButton::Forward), 0, 0))).as_deref(), Some("\x1b[M\u{a1}!!"));
}

#[test]
fn sgr_mode_writes_numbers_and_says_which_button_was_released() {
    let m = modes(b"\x1b[?1003h\x1b[?1006h");
    assert_eq!(bytes(m.mouse(at(MouseEvent::Press(MouseButton::Left), 0, 0))).as_deref(), Some("\x1b[<0;1;1M"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Release(MouseButton::Middle), 0, 0))).as_deref(), Some("\x1b[<1;1;1m"));
    let mut wheel = at(MouseEvent::Wheel(Wheel::Right), 299, 99);
    wheel.modifiers = Modifiers::CONTROL;
    assert_eq!(bytes(m.mouse(wheel)).as_deref(), Some("\x1b[<83;300;100M"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Motion { held: None }, 0, 0))).as_deref(), Some("\x1b[<35;1;1M"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Motion { held: Some(MouseButton::Right) }, 0, 0))).as_deref(), Some("\x1b[<34;1;1M"));
}

#[test]
fn urxvt_mode_writes_the_bytes_as_numbers() {
    let m = modes(b"\x1b[?1000h\x1b[?1015h");
    assert_eq!(bytes(m.mouse(at(MouseEvent::Press(MouseButton::Left), 0, 0))).as_deref(), Some("\x1b[32;1;1M"));
    assert_eq!(bytes(m.mouse(at(MouseEvent::Release(MouseButton::Left), 0, 0))).as_deref(), Some("\x1b[35;1;1M"));
}

#[test]
fn sgr_pixel_mode_writes_pixel_positions_from_one() {
    let m = modes(b"\x1b[?1000h\x1b[?1016h");
    let mut press = at(MouseEvent::Press(MouseButton::Left), 9, 1);
    (press.x, press.y) = (150, 40);
    assert_eq!(bytes(m.mouse(press)).as_deref(), Some("\x1b[<0;151;41M"));
}

#[test]
fn the_wheel_sends_arrow_keys_on_the_alternate_screen_to_a_program_not_tracking_the_mouse() {
    let up = at(MouseEvent::Wheel(Wheel::Up), 0, 0);
    let down = at(MouseEvent::Wheel(Wheel::Down), 0, 0);
    assert_eq!(modes(b"").mouse(up), None, "the main screen scrolls its history instead");
    let m = modes(b"\x1b[?1049h");
    assert_eq!((bytes(m.mouse(up)).as_deref(), bytes(m.mouse(down)).as_deref()), (Some("\x1b[A"), Some("\x1b[B")));
    assert_eq!(bytes(modes(b"\x1b[?1049h\x1b[?1h").mouse(up)).as_deref(), Some("\x1bOA"));
    assert_eq!(modes(b"\x1b[?1049h\x1b[?1007l").mouse(up), None, "unless it said not to");
    assert_eq!(modes(b"\x1b[?1049h").mouse(at(MouseEvent::Wheel(Wheel::Left), 0, 0)), None);
}
