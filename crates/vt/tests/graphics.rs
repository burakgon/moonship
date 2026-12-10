//! Images programs send by the kitty graphics protocol, as kitty's and
//! Ghostty's tests have them answered (see the research note).

use std::ffi::{c_int, c_ulong};
use vt::{Event, ImageFormat, Screen};

#[link(name = "z")]
unsafe extern "C" {
    fn compress2(dest: *mut u8, dest_len: *mut c_ulong, source: *const u8, source_len: c_ulong, level: c_int) -> c_int;
    fn compressBound(source_len: c_ulong) -> c_ulong;
}

fn zlib(data: &[u8]) -> Vec<u8> {
    // SAFETY: a buffer of the bound zlib gives, and the length it holds.
    unsafe {
        let mut len = compressBound(data.len() as c_ulong);
        let mut out = vec![0u8; len as usize];
        assert_eq!(compress2(out.as_mut_ptr(), &mut len, data.as_ptr(), data.len() as c_ulong, 6), 0);
        out.truncate(len as usize);
        out
    }
}

fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..chunk.len() + 1 {
            out.push(char::from(ALPHABET[(n >> (18 - 6 * i) & 63) as usize]));
        }
    }
    out
}

/// What a screen answers `bytes` with, all its replies together.
fn answers(s: &mut Screen, bytes: &str) -> String {
    s.feed(bytes.as_bytes());
    s.take_events().into_iter().filter_map(|event| if let Event::Reply(bytes) = event { Some(String::from_utf8(bytes).unwrap()) } else { None }).collect()
}

/// A command: `ESC _ G <keys> ; <payload> ESC \`.
fn g(keys: &str, payload: &str) -> String {
    format!("\x1b_G{keys};{payload}\x1b\\")
}

fn images(s: &Screen) -> Vec<(u32, u32, ImageFormat, u32, u32, Vec<u8>)> {
    s.images().iter().map(|i| (i.id, i.number, i.format, i.width, i.height, i.data.clone())).collect()
}

#[test]
fn an_image_sent_directly_is_kept_and_answered_if_it_has_an_id() {
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("a=t,i=1,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(images(&s), [(1, 0, ImageFormat::Rgb, 1, 1, vec![0, 0, 0])]);
    // Without an id, kept, and never answered.
    assert_eq!(answers(&mut s, &g("f=32,s=1,v=1", "/wAA/w")), "");
    assert_eq!(images(&s).len(), 2);
    assert_eq!(images(&s)[1], (0, 0, ImageFormat::Rgba, 1, 1, vec![255, 0, 0, 255]));
    // Sent again under its id, the image is another, in its place.
    assert_eq!(answers(&mut s, &g("i=1,f=24,s=1,v=1", "////")), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(images(&s).iter().map(|i| (i.0, i.5.clone())).collect::<Vec<_>>(), [(0, vec![255, 0, 0, 255]), (1, vec![255, 255, 255])]);
}

#[test]
fn what_is_answered_follows_quiet_and_the_id() {
    let mut s = Screen::new(10, 5);
    // kitty_tests/graphics_tests.json, line 7: too few bytes.
    assert_eq!(answers(&mut s, &g("i=1,s=10,v=10", "AAAA")), "\x1b_Gi=1;ENODATA:Insufficient image data: 3 < 400\x1b\\");
    // q=1, errors alone; q=2 and more, nothing.
    assert_eq!(answers(&mut s, &g("i=2,f=24,s=1,v=1,q=1", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("i=3,s=10,v=10,q=1", "AAAA")).split(';').nth(1), Some("ENODATA:Insufficient image data: 3 < 400\x1b\\"));
    assert_eq!(answers(&mut s, &g("i=4,s=10,v=10,q=2", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("i=4,s=10,v=10,q=7", "AAAA")), "");
    // No id, no answer, whatever happened.
    assert_eq!(answers(&mut s, &g("s=10,v=10", "AAAA")), "");
    // An id and a number: refused.
    assert_eq!(answers(&mut s, &g("i=5,I=6,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=5,I=6;EINVAL:an image id and an image number are not both given\x1b\\");
    // What this does not read, refused: files, formats of colors indexed.
    // A path the size of the pixels asked for, which is not read as them.
    assert!(answers(&mut s, &g("i=7,t=f,f=24,s=1,v=1", &base64(b"/xy"))).starts_with("\x1b_Gi=7;EINVAL:"));
    assert!(answers(&mut s, &g("i=8,f=8,s=1,v=1", "AA")).starts_with("\x1b_Gi=8;EINVAL:"));
    assert!(answers(&mut s, &g("i=9,f=100", "AAAA")).starts_with("\x1b_Gi=9;EBADPNG:"));
    assert_eq!(images(&s).iter().map(|i| i.0).collect::<Vec<_>>(), [2]);
}

#[test]
fn an_image_by_number_gets_the_lowest_id_free() {
    // kitty_tests/graphics_tests.json, lines 72 to 76.
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("I=1,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=1,I=1;OK\x1b\\");
    assert_eq!(answers(&mut s, &g("I=1,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=2,I=1;OK\x1b\\");
    assert_eq!(answers(&mut s, &g("i=4,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=4;OK\x1b\\");
    assert_eq!(answers(&mut s, &g("I=7,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=3,I=7;OK\x1b\\");
    // An error by number alone has no id to tell.
    assert_eq!(answers(&mut s, &g("I=8,s=10,v=10", "AAAA")), "\x1b_GI=8;ENODATA:Insufficient image data: 3 < 400\x1b\\");
}

#[test]
fn an_image_comes_in_chunks_answered_once_whole() {
    let mut s = Screen::new(10, 5);
    // Each chunk's base64 is its own; later chunks may repeat keys, and
    // the last's `q` is the one that counts.
    assert_eq!(answers(&mut s, &g("a=t,i=1,f=24,s=2,v=1,m=1", "AAAA")), "");
    assert!(s.image_loading());
    assert_eq!(answers(&mut s, &g("m=1,i=1", "")), "");
    assert_eq!(answers(&mut s, &g("m=0", "////")), "\x1b_Gi=1;OK\x1b\\");
    assert!(!s.image_loading());
    assert_eq!(images(&s), [(1, 0, ImageFormat::Rgb, 2, 1, vec![0, 0, 0, 255, 255, 255])]);
    assert_eq!(answers(&mut s, &g("i=2,f=24,s=2,v=1,m=1", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("m=0,q=2", "////")), "");
    // Any delete drops the image coming: what comes next starts anew.
    assert_eq!(answers(&mut s, &g("i=3,f=24,s=2,v=1,m=1", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("a=d", "")), "");
    assert!(!s.image_loading());
    assert_eq!(answers(&mut s, &g("m=0", "////")), "");
    assert_eq!(images(&s).iter().map(|i| i.0).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn pixels_compressed_inflate_and_a_png_is_taken_as_it_comes() {
    let mut s = Screen::new(10, 5);
    let pixels: Vec<u8> = (0..32 * 16 * 4).map(|i| (i % 251) as u8).collect();
    let compressed = base64(&zlib(&pixels));
    assert_eq!(answers(&mut s, &g("i=1,f=32,s=32,v=16,o=z", &compressed)), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(images(&s)[0].5, pixels);
    // Inflating to more than the image is refused.
    assert!(answers(&mut s, &g("i=2,f=32,s=16,v=16,o=z", &compressed)).starts_with("\x1b_Gi=2;EINVAL:"));
    // A PNG's size is its header's.
    let png = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR\x00\x00\x00\x03\x00\x00\x00\x02\x08\x06\x00\x00\x00";
    assert_eq!(answers(&mut s, &g("i=3,f=100", &base64(png))), "\x1b_Gi=3;OK\x1b\\");
    assert_eq!((images(&s)[1].2, images(&s)[1].3, images(&s)[1].4), (ImageFormat::Png, 3, 2));
}

#[test]
fn control_data_that_is_not_as_kitty_writes_it_drops_the_command_unanswered() {
    let mut s = Screen::new(10, 5);
    // A key no version knows is let go.
    assert_eq!(answers(&mut s, &g("i=1,f=24,s=1,v=1,W=1", "AAAA")), "\x1b_Gi=1;OK\x1b\\");
    // A trailing comma is taken, as kitty takes it.
    assert_eq!(answers(&mut s, &g("i=2,f=24,s=1,v=1,", "AAAA")), "\x1b_Gi=2;OK\x1b\\");
    for keys in ["i=3,a=t:i=1", ",i=3", "i=3,a", "i=3,hello=world", "i=3,!=1", "i=3,a=x", "i=3,o=y", "i=3,i=4294967296", "i=3,z=2147483648", "i=3,z=-"] {
        assert_eq!(answers(&mut s, &g(&format!("{keys},f=24,s=1,v=1"), "AAAA")), "", "{keys}");
    }
    // A payload that is no base64.
    assert_eq!(answers(&mut s, &g("i=3,f=24,s=1,v=1", "AA!A")), "");
    assert_eq!(images(&s).iter().map(|i| i.0).collect::<Vec<_>>(), [1, 2]);
}

#[test]
fn animation_is_refused_and_its_chunks_are_let_go() {
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("a=f,i=1,f=24,s=1,v=1,m=1", "AAAA")), "\x1b_Gi=1;EINVAL:Animation is not supported\x1b\\");
    // Its next chunks, though they name no frame and repeat keys of an
    // image, make no image.
    assert_eq!(answers(&mut s, &g("m=1,i=9,f=24,s=1,v=1", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("m=0", "")), "");
    assert_eq!(images(&s), []);
    // Asked to animate an image there is not.
    assert_eq!(answers(&mut s, &g("a=a,i=5", "")), "\x1b_Gi=5;ENOENT:no such image\x1b\\");
}

#[test]
fn a_screen_keeps_so_many_images_forgetting_the_least_used() {
    let mut s = Screen::new(10, 5);
    for id in 1..=vt::IMAGES_MAX as u32 + 1 {
        s.feed(g(&format!("i={id},f=24,s=1,v=1,q=2"), "AAAA").as_bytes());
    }
    let kept = images(&s);
    assert_eq!((kept.len(), kept[0].0, kept.last().unwrap().0), (vt::IMAGES_MAX, 2, vt::IMAGES_MAX as u32 + 1));
}

#[test]
fn a_query_is_not_answered_yet() {
    // A program answered OK sends its images, which nothing draws yet.
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("i=31,s=1,v=1,a=q,t=d,f=24", "AAAA")), "");
    assert_eq!(images(&s), []);
}
