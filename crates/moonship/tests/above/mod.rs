//! What is above the screen of a program that scrolls by itself, asked for all
//! at once, as a phone does while a finger scrolls Claude Code: with a stand-in
//! that draws as much of a long conversation as its screen has rows.
use super::*;
use std::os::unix::net::UnixStream;

/// `claude ROWS WORD…`: a conversation of so many rows. `mute`: it draws
/// nothing for another size. What is typed is written down with the rows it had
/// then, and shown.
const STAND_IN: &str = r#"#!/usr/bin/perl
use strict; use warnings;
$| = 1;
my ($many, @words) = @ARGV;
my %is = map { $_ => 1 } @words;
my ($rows, $cols, $said) = (24, 80, '');
system 'stty', 'raw', '-echo';
sub frame {
    my ($from, $anew) = @_;
    my $body = $rows - 2;
    my $out = "\e[?2026h" . ($anew ? "\e[2J" : '');
    for my $row ($from .. $body) {
        my $line = $many > $body ? $many - $body + $row : $row;
        $out .= "\e[$row;1H\e]8;;https://example.com/$line\e\\line $line\e]8;;\e\\" if $line <= $many;
    }
    print $out, "\e[", $rows - 1, ";1H\e[K> $said\e[$rows;1H\e[K${cols}x$rows\e[?2026l";
}
sub sized { ($rows, $cols) = split ' ', qx(stty size) }
# As the real one: the rows it knows, above its field, and the rest after.
sub draws { sized(); frame(int($rows / 2), 1); select undef, undef, undef, 0.01; frame(1, 0) }
my $told = 0;
$SIG{WINCH} = sub { $told = 1 };
print "\e[?1049h\e[?1000h\e[?1006h";
draws();
while (1) {
    if ($told) { $told = 0; $is{mute} ? sized() : draws(); next }
    my $wait = ''; vec($wait, 0, 1) = 1;
    next if select($wait, undef, undef, 0.02) <= 0;
    sysread(STDIN, my $keys, 4096) or last;
    sized();
    open my $log, '>>', "$ENV{HOME}/typed"; print $log "$rows $keys\n"; close $log;
    $said .= $keys =~ s/[^a-z]//gr;
    frame(1, 0);
}
"#;

/// The stand-in in a Terminal of 37 columns and 24 rows.
fn talks(ms: &Moonship, words: &[&str]) -> String {
    let program = ms.dir.join("bin/claude");
    std::fs::create_dir_all(program.parent().unwrap()).unwrap();
    std::fs::create_dir_all(ms.dir.join("home")).unwrap();
    write_program(&program, STAND_IN.as_bytes());
    let id = ms.open(&[&[program.to_str().unwrap()], words].concat());
    ms.wait_for_screen(&id, |rows| rows.iter().any(|row| row.starts_with("line")));
    ms.ok(&["resize", &id, "37", "24"]);
    id
}

fn core(ms: &Moonship) -> UnixStream {
    let core = UnixStream::connect(ms.dir.join("run/core.sock")).unwrap();
    core.set_read_timeout(Some(PATIENCE)).unwrap();
    core
}

/// Sends a request of `tag` for Terminal `id`, and `more`.
fn send(core: &mut UnixStream, tag: u8, id: &str, more: &[u8]) {
    let mut frame = (5 + more.len() as u32).to_le_bytes().to_vec();
    frame.push(tag);
    frame.extend(id.parse::<u32>().unwrap().to_le_bytes());
    frame.extend(more);
    core.write_all(&frame).unwrap();
}

/// What is above, as `Above` answers it: its rows.
fn above(core: &mut UnixStream) -> Result<Vec<String>, String> {
    let (tag, body) = read_frame(core);
    if tag == 4 {
        return Err(String::from_utf8(body[4..].to_vec()).unwrap());
    }
    assert_eq!(tag, 28);
    let size = u32::from_le_bytes(body[..4].try_into().unwrap());
    let mut screen = vt::Screen::new((size >> 16) as u16, size as u16);
    assert!(!body.windows(7).any(|part| part == b"example"), "its links stay there");
    screen.feed(&body[8..]);
    Ok(screen.rows())
}

/// The next screen a viewer is sent, whatever is written before it.
fn next_screen(viewer: &mut UnixStream) -> vt::Screen {
    let mut frame = [0; 5];
    loop {
        let mut have = 0;
        while have < 5 {
            // Looked at only: the frame is read after.
            have = peek(viewer, &mut frame);
        }
        if frame[4] == 8 {
            return read_screen(viewer);
        }
        read_frame(viewer);
    }
}

/// What a connection has, without taking it.
fn peek(stream: &UnixStream, into: &mut [u8]) -> usize {
    use std::os::fd::AsRawFd as _;
    unsafe extern "C" {
        fn recv(fd: i32, buffer: *mut std::ffi::c_void, length: usize, flags: i32) -> isize;
    }
    // SAFETY: the buffer is as long as is said; 2 is MSG_PEEK.
    let read = unsafe { recv(stream.as_raw_fd(), into.as_mut_ptr().cast(), into.len(), 2) };
    assert!(read > 0, "nothing came");
    read as usize
}

fn typed(ms: &Moonship) -> String {
    std::fs::read_to_string(ms.dir.join("home/typed")).unwrap_or_default()
}

#[test]
fn what_is_above_a_claude_code_comes_at_once_and_nobody_sees_its_taller_screen() {
    let ms = Moonship::new();
    let id = talks(&ms, &["300"]);
    ms.wait_for_screen(&id, |rows| rows.last() == Some(&"37x24") && rows.first() == Some(&"line 279"));
    let mut viewer = attach(&ms, &id);
    viewer.set_read_timeout(Some(PATIENCE)).unwrap();
    let before = read_screen(&mut viewer).rows();
    let mut phone = core(&ms);
    send(&mut phone, 77, &id, &200u32.to_le_bytes());
    let rows = above(&mut phone).unwrap();
    assert_eq!(rows.len(), 200);
    assert_eq!((rows[0].as_str(), rows[197].as_str(), rows[199].as_str()), ("line 103", "line 300", "37x200"));
    // Who looks at it is sent its own size alone, and all as it was.
    let after = next_screen(&mut viewer);
    assert_eq!((after.size(), after.rows()), ((37, 24), before.clone()));
    assert_eq!(ms.ok(&["read", &id]).lines().collect::<Vec<_>>(), before);
    // A conversation that is shorter stands at the top, as it draws it.
    let short = talks(&ms, &["40"]);
    ms.wait_for_screen(&short, |rows| rows.last() == Some(&"37x24"));
    send(&mut phone, 77, &short, &u32::from(vt::MAX_ROWS).to_le_bytes());
    let rows = above(&mut phone).unwrap();
    assert_eq!((rows.len(), rows[0].as_str(), rows[39].as_str(), rows[40].as_str()), (512, "line 1", "line 40", ""));
    // No more than there is already: at once, without any of it.
    send(&mut phone, 77, &short, &10u32.to_le_bytes());
    assert_eq!(above(&mut phone).unwrap().len(), 24);
}

#[test]
fn what_is_asked_of_a_terminal_waits_until_its_screen_has_its_own_size() {
    let ms = Moonship::new();
    // It draws no taller screen: whoever asked goes without, a moment later.
    let id = talks(&ms, &["300", "mute"]);
    let (mut phone, mut other) = (core(&ms), core(&ms));
    let mut viewer = attach(&ms, &id);
    viewer.set_read_timeout(Some(PATIENCE)).unwrap();
    assert_eq!(read_screen(&mut viewer).size(), (37, 24));
    let words = |text: &str| [&(text.len() as u32).to_le_bytes()[..], text.as_bytes()].concat();
    send(&mut phone, 77, &id, &200u32.to_le_bytes());
    // The same connection's next request, too, is answered after.
    send(&mut phone, 4, &id, &words("a"));
    std::thread::sleep(Duration::from_millis(20));
    send(&mut other, 4, &id, &words("b"));
    // A new size: 45 columns and 27 rows, as the command line asks for one.
    send(&mut other, 8, &id, &(45u32 << 16 | 27).to_le_bytes());
    assert!(above(&mut phone).unwrap_err().contains("did not draw"));
    assert_eq!(read_frame(&mut phone), (3, vec![]));
    assert_eq!((read_frame(&mut other), read_frame(&mut other)), ((3, vec![]), (3, vec![])));
    let deadline = patience();
    while !(typed(&ms).contains('a') && typed(&ms).contains('b')) {
        assert!(Instant::now() < deadline, "typed {:?}", typed(&ms));
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(typed(&ms).lines().all(|line| line.starts_with("24 ") || line.starts_with("27 ")), "{}", typed(&ms));
    loop {
        let size = next_screen(&mut viewer).size();
        assert!(size == (37, 24) || size == (45, 27), "{size:?}");
        if size == (45, 27) {
            break;
        }
    }
    // Closed meanwhile: whoever asked hears of it, and so does who looks.
    send(&mut phone, 77, &id, &200u32.to_le_bytes());
    std::thread::sleep(Duration::from_millis(20));
    send(&mut other, 17, &id, &0u32.to_le_bytes());
    assert!(above(&mut phone).is_err());
    assert_eq!(read_frame(&mut other), (3, vec![]));
}

#[test]
fn only_a_program_that_scrolls_by_itself_is_asked_what_is_above() {
    let ms = Moonship::new();
    let id = ms.open(&["cat"]);
    let mut phone = core(&ms);
    for id in [id.as_str(), "77"] {
        send(&mut phone, 77, id, &200u32.to_le_bytes());
        assert!(above(&mut phone).is_err());
    }
}
