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
    // Sent again under its id, the image is another, in its place; and
    // the image with no id, placed nowhere, is let go, as kitty lets it go.
    assert_eq!(answers(&mut s, &g("i=1,f=24,s=1,v=1", "////")), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(images(&s).iter().map(|i| (i.0, i.5.clone())).collect::<Vec<_>>(), [(1, vec![255, 255, 255])]);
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
fn a_query_checks_an_image_and_is_answered_and_keeps_nothing() {
    // The protocol's own example, as icat and yazi send it, then DA1, which
    // is answered after it: OK, nothing kept (kitty_tests/graphics_tests.json,
    // line 31).
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &format!("{}\x1b[c", g("i=31,s=1,v=1,a=q,t=d,f=24", "AAAA"))), "\x1b_Gi=31;OK\x1b\\\x1b[?62;22c");
    assert_eq!(images(&s), []);
    // What this does not read is an error, as icat's queries of a file and
    // of shared memory are; so is an image short of its pixels.
    assert_eq!(answers(&mut s, &g("i=32,s=1,v=1,a=q,t=t,f=24", "L3RtcC94")), "\x1b_Gi=32;EINVAL:only data sent directly is read\x1b\\");
    assert_eq!(answers(&mut s, &g("i=33,s=1,v=1,a=q,t=s,f=24,S=3", "eA")), "\x1b_Gi=33;EINVAL:only data sent directly is read\x1b\\");
    assert_eq!(answers(&mut s, &g("i=34,s=2,v=1,a=q,f=24,q=1", "AAAA")), "\x1b_Gi=34;ENODATA:Insufficient image data: 3 < 6\x1b\\");
    // Quiet as any command; and without an id not answered at all, as kitty
    // drops it.
    assert_eq!(answers(&mut s, &g("i=35,s=1,v=1,a=q,f=24,q=1", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("I=7,s=1,v=1,a=q,f=24", "AAAA")), "");
    assert_eq!(answers(&mut s, &g("s=2,v=1,a=q,f=24", "AAAA")), "");
    // An image under the query's id stays as it was.
    s.feed(g("a=t,i=31,f=24,s=1,v=1,q=2", "////").as_bytes());
    assert_eq!(answers(&mut s, &g("i=31,s=1,v=1,a=q,f=24", "AAAA")), "\x1b_Gi=31;OK\x1b\\");
    assert_eq!(images(&s), [(31, 0, ImageFormat::Rgb, 1, 1, vec![255, 255, 255])]);
}

/// Where each image is put: its id and placement id, row and column, the
/// cells it covers, the part of it shown, its offsets and z.
#[allow(clippy::type_complexity)]
fn places(s: &Screen) -> Vec<(u32, u32, i64, usize, u32, u32, [u32; 4], (u32, u32), i32)> {
    s.placements().iter().map(|p| (p.image.id, p.id, p.row, p.col, p.cols, p.rows, p.source, p.offset, p.z)).collect()
}

fn xs(n: usize) -> String {
    base64(&vec![b'x'; n])
}

#[test]
fn an_image_is_placed_at_the_cursor_and_the_cursor_moves_as_kittys_does() {
    // kitty_tests/graphics_tests.json, lines 325 to 336: a screen of 10
    // columns and 5 lines, cells of 10 by 20 pixels.
    let at = |s: &Screen| (s.cursor().col, s.cursor().row);
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=T,f=24,i=1,s=10,v=20", &xs(600)).as_bytes());
    assert_eq!(at(&s), (1, 0));
    s.feed(g("a=p,i=1,c=10,r=1,x=2,y=1,w=3,h=5,X=3,Y=1,z=-1,p=17", "").as_bytes());
    assert_eq!(at(&s), (0, 1));
    s.feed(g("a=T,f=24,i=2,s=10,v=20,C=1", &xs(600)).as_bytes());
    assert_eq!(at(&s), (0, 1));
    // In the order they are drawn: by z, then by image id, then as they
    // came.
    assert_eq!(places(&s), [(1, 17, 0, 1, 10, 1, [2, 1, 3, 5], (3, 1), -1), (1, 0, 0, 0, 1, 1, [0, 0, 10, 20], (0, 0), 0), (2, 0, 1, 0, 1, 1, [0, 0, 10, 20], (0, 0), 0)]);
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=T,f=24,i=3,s=20,v=40,c=3", &xs(2400)).as_bytes());
    assert_eq!(at(&s), (3, 2));
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=T,f=24,i=1,s=10,v=20,X=5,Y=5", &xs(600)).as_bytes());
    assert_eq!((at(&s), places(&s)[0].4, places(&s)[0].5), ((2, 1), 2, 2));
    // An image taller than the screen scrolls it, the text above with it:
    // the cursor ends on the image's last row.
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(b"above\r\n");
    s.feed(g("a=T,f=24,i=1,s=10,v=20,c=1,r=20", &xs(600)).as_bytes());
    assert_eq!(at(&s), (1, 4));
    // The screen scrolled 16 rows: the row above the image is 16 from the
    // history's end.
    let history = s.history();
    assert_eq!((places(&s)[0].2, history.len(), history[history.len() - 16].as_str()), (-15, 16, "above"));
}

#[test]
fn a_placement_is_answered_and_replaced_by_its_id() {
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=t,i=1,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    assert_eq!(answers(&mut s, &g("a=p,i=1,p=7", "")), "\x1b_Gi=1,p=7;OK\x1b\\");
    // Placed again under the same id, it moves; with no id, another.
    s.feed(b"\x1b[3;3H");
    assert_eq!(answers(&mut s, &g("a=p,i=1,p=7,C=1", "")), "\x1b_Gi=1,p=7;OK\x1b\\");
    assert_eq!(answers(&mut s, &g("a=p,i=1,C=1", "")), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!(places(&s).iter().map(|p| (p.1, p.2, p.3)).collect::<Vec<_>>(), [(7, 2, 2), (0, 2, 2)]);
    // An image there is not.
    assert_eq!(answers(&mut s, &g("a=p,i=9", "")), "\x1b_Gi=9;ENOENT:no such image\x1b\\");
    // The newest image by a number.
    s.feed(g("a=t,I=5,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    s.feed(g("a=t,I=5,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    assert_eq!(answers(&mut s, &g("a=p,I=5,C=1", "")), "\x1b_Gi=3,I=5;OK\x1b\\");
}

#[test]
fn an_image_is_not_placed_while_the_size_of_cells_is_unknown_unless_its_cells_are_given() {
    // No window has told the size of cells: nothing is guessed.
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("a=T,i=1,f=24,s=10,v=20", &xs(600))), "\x1b_Gi=1;EINVAL:the size of cells is not known\x1b\\");
    assert_eq!((places(&s), s.cursor().col), (vec![], 0));
    // With its columns and rows given, it needs none.
    assert_eq!(answers(&mut s, &g("a=p,i=1,c=2,r=1", "")), "\x1b_Gi=1;OK\x1b\\");
    assert_eq!((places(&s)[0].4, places(&s)[0].5, s.cursor().col), (2, 1, 2));
}

#[test]
fn offsets_stay_inside_the_first_cell_and_count_toward_the_cells_covered() {
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=t,i=1,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    // Offsets past the cell are its last pixel, as Ghostty clamps them.
    s.feed(g("a=p,i=1,X=99,Y=99,C=1", "").as_bytes());
    assert_eq!((places(&s)[0].4, places(&s)[0].5, places(&s)[0].7), (2, 2, (9, 19)));
    // A width in columns alone: the rows follow the image's proportions,
    // and the offset, as kitty counts them.
    s.feed(g("a=p,i=1,c=1,X=5,C=1", "").as_bytes());
    assert_eq!((places(&s)[1].4, places(&s)[1].5), (1, 2));
    // Put where the cursor waits past the last column: in the last.
    s.feed(b"\x1b[5;1H0123456789");
    s.feed(g("a=p,i=1,C=1", "").as_bytes());
    assert_eq!((places(&s)[2].2, places(&s)[2].3), (4, 9));
}

/// A screen of 10 columns by 5 rows, cells of 10 by 20 pixels, image 1 a
/// cell of them, kept.
fn screen_with_an_image() -> Screen {
    let mut s = Screen::new(10, 5);
    s.set_cell_pixels(Some((10, 20)));
    s.feed(g("a=t,i=1,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    s
}

/// Puts image 1 at a row and a column, counted from 1, as `CUP` does.
fn put(s: &mut Screen, row: usize, col: usize) {
    s.feed(format!("\x1b[{row};{col}H").as_bytes());
    s.feed(g("a=p,i=1,C=1,q=2", "").as_bytes());
}

fn rows_and_cols(s: &Screen) -> Vec<(i64, usize)> {
    s.placements().iter().map(|p| (p.row, p.col)).collect()
}

#[test]
fn places_scroll_with_their_text_and_leave_a_region_with_it() {
    let mut s = screen_with_an_image();
    put(&mut s, 2, 1);
    put(&mut s, 3, 2);
    put(&mut s, 5, 3);
    // A region of rows 2 to 4 scrolls up one: the place on its top row
    // leaves it, the one below moves up, the one under the region stays.
    s.feed(b"\x1b[2;4r\x1b[S");
    assert_eq!(rows_and_cols(&s), [(1, 1), (4, 2)]);
    // Down one: the place moves down.
    s.feed(b"\x1b[T");
    assert_eq!(rows_and_cols(&s), [(2, 1), (4, 2)]);
    // A row inserted above places moves them down, the one on the last row
    // off the screen; a row deleted at a place takes it.
    s.feed(b"\x1b[r");
    put(&mut s, 2, 5);
    s.feed(b"\x1b[1;1H\x1b[L");
    assert_eq!(rows_and_cols(&s), [(3, 1), (2, 4)]);
    s.feed(b"\x1b[4;1H\x1b[M");
    assert_eq!(rows_and_cols(&s), [(2, 4)]);
    // The whole screen scrolls: every place with it.
    s.feed(b"\x1b[5;1H\n\n");
    assert_eq!(rows_and_cols(&s), [(0, 4)]);
}

#[test]
fn clearing_the_screen_or_resetting_it_takes_its_places_and_other_erasing_does_not() {
    let mut s = screen_with_an_image();
    put(&mut s, 1, 1);
    put(&mut s, 3, 3);
    s.feed(b"\x1b[J\x1b[1J\x1b[K\x1b[2K");
    assert_eq!(rows_and_cols(&s).len(), 2);
    s.feed(b"\x1b[2J");
    assert_eq!(rows_and_cols(&s), []);
    // The image is kept, to be put again.
    put(&mut s, 2, 2);
    assert_eq!(rows_and_cols(&s), [(1, 1)]);
    s.feed(b"\x1bc");
    assert_eq!((rows_and_cols(&s), s.images().len()), (vec![], 0));
}

#[test]
fn the_alternate_screen_has_images_of_its_own_and_the_main_screens_wait_for_it() {
    let mut s = screen_with_an_image();
    put(&mut s, 2, 2);
    s.feed(b"\x1b[?1049h");
    assert_eq!((rows_and_cols(&s), s.images().len()), (vec![], 0));
    s.feed(g("a=T,i=2,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    assert_eq!(s.images().len(), 1);
    s.feed(b"\x1b[?1049l");
    assert_eq!((rows_and_cols(&s), s.images().iter().map(|i| i.id).collect::<Vec<_>>()), (vec![(1, 1)], vec![1]));
}

#[test]
fn a_place_follows_its_cell_as_lines_are_laid_out_anew_and_rows_come_and_go() {
    let mut s = screen_with_an_image();
    // A line of twelve: "AB" goes on in the second row, the image after it.
    s.feed(b"0123456789AB");
    s.feed(g("a=p,i=1,C=1,q=2", "").as_bytes());
    assert_eq!(rows_and_cols(&s), [(1, 2)]);
    s.resize(20, 5);
    assert_eq!(rows_and_cols(&s), [(0, 12)]);
    s.resize(10, 5);
    assert_eq!(rows_and_cols(&s), [(1, 2)]);
    // Shorter, with the cursor on the last row: the top rows go into the
    // history, and the place up with its row, above the screen; taller,
    // back down.
    s.feed(b"\x1b[5;1H");
    s.resize(10, 3);
    assert_eq!(rows_and_cols(&s), []);
    s.resize(10, 5);
    assert_eq!(rows_and_cols(&s), [(1, 2)]);
    // Shorter, with the cursor at the top: the rows below it go, and a
    // place on them, for good.
    put(&mut s, 5, 1);
    s.feed(b"\x1b[1;1H");
    s.resize(10, 3);
    s.resize(10, 5);
    assert_eq!(rows_and_cols(&s), [(1, 2)]);
}

/// A screen with images 1 and 2 kept, a cell each, image 1 put at (row 1,
/// col 1) with placement id 7 and at (3, 4) with z=-1, image 2 at (2, 2)
/// with z=5; and image 3 kept, put nowhere.
fn screen_with_places() -> Screen {
    let mut s = screen_with_an_image();
    s.feed(g("a=t,i=2,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    s.feed(g("a=t,i=3,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    s.feed(format!("\x1b[1;1H{}\x1b[3;4H{}\x1b[2;2H{}", g("a=p,i=1,p=7,C=1,q=2", ""), g("a=p,i=1,z=-1,C=1,q=2", ""), g("a=p,i=2,z=5,C=1,q=2", "")).as_bytes());
    s
}

/// What a screen keeps after a delete: its places, as image ids and
/// rows, and its images' ids.
fn after(delete: &str) -> (Vec<(u32, i64)>, Vec<u32>) {
    let mut s = screen_with_places();
    assert_eq!(answers(&mut s, &g(&format!("a=d,{delete}"), "")), "", "a delete is never answered");
    let mut places: Vec<(u32, i64)> = s.placements().iter().map(|p| (p.image.id, p.row)).collect();
    places.sort();
    (places, s.images().iter().map(|i| i.id).collect())
}

#[test]
fn a_delete_takes_places_and_in_capitals_the_images_left_with_none() {
    let all = vec![1, 2, 3];
    // Everything on the screen: a=d alone is d=a.
    assert_eq!(after("d=a"), (vec![], all.clone()));
    assert_eq!(after("q=0"), (vec![], all.clone()));
    assert_eq!(after("d=A"), (vec![], vec![3]));
    // By image: all its places, or one by its id; in capitals, the image
    // too once it has none, and one never put; a place id matching none
    // frees nothing.
    assert_eq!(after("d=i,i=1"), (vec![(2, 1)], all.clone()));
    assert_eq!(after("d=i,i=1,p=7"), (vec![(1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=I,i=1"), (vec![(2, 1)], vec![2, 3]));
    assert_eq!(after("d=I,i=1,p=7"), (vec![(1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=I,i=1,p=99"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=I,i=3"), (vec![(1, 0), (1, 2), (2, 1)], vec![1, 2]));
    assert_eq!(after("d=I,i=3,p=5"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    // At the cursor's cell, which a=p,C=1 left at (2, 2).
    assert_eq!(after("d=c"), (vec![(1, 0), (1, 2)], all.clone()));
    assert_eq!(after("d=C"), (vec![(1, 0), (1, 2)], vec![1, 3]));
    // At a cell, counted from 1; at one with a z.
    assert_eq!(after("d=p,x=4,y=3"), (vec![(1, 0), (2, 1)], all.clone()));
    assert_eq!(after("d=p,x=0,y=0"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=q,x=4,y=3,z=-1"), (vec![(1, 0), (2, 1)], all.clone()));
    assert_eq!(after("d=q,x=4,y=3,z=0"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    // A column, a row, a z.
    assert_eq!(after("d=x,x=1"), (vec![(1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=y,y=2"), (vec![(1, 0), (1, 2)], all.clone()));
    assert_eq!(after("d=Z,z=-1"), (vec![(1, 0), (2, 1)], all.clone()));
    // Images by a range of ids, from 0 if none is given.
    assert_eq!(after("d=r,x=2,y=3"), (vec![(1, 0), (1, 2)], all.clone()));
    assert_eq!(after("d=R,y=2"), (vec![], vec![3]));
    assert_eq!(after("d=R,x=3,y=2"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    // Frames: with none, f deletes nothing, F the image.
    assert_eq!(after("d=f,i=1"), (vec![(1, 0), (1, 2), (2, 1)], all.clone()));
    assert_eq!(after("d=F,i=1"), (vec![(2, 1)], vec![2, 3]));
}

#[test]
fn a_delete_at_the_cursor_takes_what_covers_its_cell_alone() {
    let mut s = screen_with_an_image();
    put(&mut s, 2, 2);
    put(&mut s, 2, 6);
    s.feed(b"\x1b[2;2H");
    s.feed(g("a=d,d=c", "").as_bytes());
    assert_eq!(rows_and_cols(&s), [(1, 5)]);
}

#[test]
fn a_delete_by_number_takes_the_newest_image_with_it() {
    let mut s = screen_with_an_image();
    for _ in 0..2 {
        s.feed(format!("{}\x1b[1;1H", g("a=T,I=4,f=24,s=10,v=20,q=2", &xs(600))).as_bytes());
    }
    assert_eq!(s.images().iter().map(|i| i.id).collect::<Vec<_>>(), [1, 2, 3]);
    s.feed(g("a=d,d=N,I=4", "").as_bytes());
    assert_eq!(s.images().iter().map(|i| i.id).collect::<Vec<_>>(), [1, 2]);
}

/// Everything a screen holds of images, to compare screens by: each image
/// with its serial; each place shown, in the order they are drawn, with
/// its image's serial; and whether an image is coming in chunks.
type Pictures = (Vec<(u64, u32, u32, ImageFormat, u32, u32, Vec<u8>)>, Vec<(u64, u32, i64, usize, u32, u32, [u32; 4], (u32, u32), (u32, u32), i32)>, bool);

fn pictures(s: &Screen) -> Pictures {
    let images = s.images().iter().map(|i| (i.serial, i.id, i.number, i.format, i.width, i.height, i.data.clone())).collect();
    let places = s.placements().iter().map(|p| (p.image.serial, p.id, p.row, p.col, p.cols, p.rows, p.source, p.offset, p.fit, p.z)).collect();
    (images, places, s.image_loading())
}

/// A screen with images of every kind, put every way: image 1, a cell, put
/// on the top row under place id 5 and on the last; image 2 sent by
/// number; image 3 transient, two cells tall; an image with no id, put by
/// `a=T`. Then two rows scroll away: image 1's first place is wholly above
/// the top, not yet forgotten, and image 3's partly.
fn screen_with_everything() -> Screen {
    let mut s = screen_with_an_image();
    s.feed(g("a=t,I=7,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    s.feed(g("a=t,i=3,N=1,f=24,s=10,v=40,q=2", &xs(1200)).as_bytes());
    s.feed(format!("\x1b[1;1H{}\x1b[2;4H{}", g("a=p,i=1,p=5,C=1,q=2", ""), g("a=p,i=3,z=-1,C=1,q=2", "")).as_bytes());
    s.feed(format!("\x1b[4;6H{}\x1b[5;9H{}", g("a=T,f=24,s=10,v=20,C=1,q=2", &xs(600)), g("a=p,i=1,C=1,q=2", "")).as_bytes());
    s.feed(b"\x1b[5;1H\n\n");
    s
}

/// The two forms of snapshot that carry images: with the history, as a
/// Core hands its Terminals over, and without, as a window is sent.
const WITH_IMAGES: [fn(&Screen) -> Vec<u8>; 2] = [Screen::snapshot, Screen::snapshot_without_history];

#[test]
fn a_snapshot_brings_back_every_image_and_place_with_the_numbers_they_came_by() {
    for form in WITH_IMAGES {
        let mut original = screen_with_everything();
        let mut copy = Screen::new(10, 5);
        copy.feed(&form(&original));
        assert!(copy.take_events().is_empty(), "a snapshot is never answered");
        assert_eq!(pictures(&copy), pictures(&original));
        let serials_and_ids: Vec<(u64, u32)> = copy.images().iter().map(|i| (i.serial, i.id)).collect();
        assert_eq!(serials_and_ids, [(1, 1), (2, 2), (3, 3), (6, 0)]);
        assert_eq!(rows_and_cols(&copy), [(-1, 3), (1, 5), (2, 8)]);
        // Both go on alike: a number takes the lowest id free.
        let next = g("a=t,I=8,f=24,s=10,v=20", &xs(600));
        assert_eq!(answers(&mut copy, &next), "\x1b_Gi=4,I=8;OK\x1b\\");
        assert_eq!(answers(&mut original, &next), "\x1b_Gi=4,I=8;OK\x1b\\");
        assert_eq!(pictures(&copy), pictures(&original));
        // More than a screen keeps: the transient image goes first, then the
        // one used least long ago, image 2; image 1, put since, stays.
        let many: String = (0..vt::IMAGES_MAX - 3).map(|i| g(&format!("a=t,i={},f=24,s=1,v=1,q=2", 100 + i), "AAAA")).collect();
        for screen in [&mut copy, &mut original] {
            screen.feed(many.as_bytes());
        }
        assert_eq!(pictures(&copy), pictures(&original));
        assert_eq!(copy.images().iter().take(3).map(|i| i.id).collect::<Vec<_>>(), [1, 0, 4]);
    }
}

#[test]
fn a_screen_numbers_its_images_on_through_the_alternate_screen_a_reset_and_its_snapshots() {
    let serials = |s: &Screen| s.images().iter().map(|i| i.serial).collect::<Vec<_>>();
    let one = g("a=t,i=1,f=24,s=1,v=1,q=2", "AAAA");
    let mut s = screen_with_an_image();
    s.feed(format!("\x1b[?1049h{one}").as_bytes());
    assert_eq!(serials(&s), [2]);
    s.feed(format!("\x1b[?1049l{}", g("a=t,i=2,f=24,s=1,v=1,q=2", "AAAA")).as_bytes());
    assert_eq!(serials(&s), [1, 3]);
    s.feed(format!("\x1bc{one}").as_bytes());
    assert_eq!(serials(&s), [4]);
    // Every form of snapshot carries the count on, the one without images
    // too: a window that kept a picture by its serial never sees the
    // serial again for another.
    for snapshot in [s.snapshot(), s.snapshot_without_history(), s.snapshot_without_images()] {
        let mut copy = Screen::new(10, 5);
        copy.feed(&snapshot);
        copy.feed(g("a=t,i=2,f=24,s=1,v=1,q=2", "AAAA").as_bytes());
        assert_eq!(serials(&copy).last(), Some(&5));
    }
}

#[test]
fn a_snapshot_brings_back_the_images_of_both_screens() {
    let alternate = |s: &mut Screen| s.feed(format!("\x1b[?1049h\x1b[3;3H{}", g("a=T,i=1,f=24,s=10,v=20,q=2", &xs(600))).as_bytes());
    for form in WITH_IMAGES {
        let mut original = screen_with_everything();
        alternate(&mut original);
        let mut copy = Screen::new(10, 5);
        copy.feed(&form(&original));
        assert_eq!(pictures(&copy), pictures(&original));
        assert_eq!(rows_and_cols(&copy), [(2, 2)]);
        for screen in [&mut copy, &mut original] {
            screen.feed(b"\x1b[?1049l");
        }
        assert_eq!(pictures(&copy), pictures(&original));
        assert_eq!(rows_and_cols(&copy), [(-1, 3), (1, 5), (2, 8)]);
    }
}

#[test]
fn a_snapshot_taken_while_an_image_comes_in_chunks_goes_on_with_it() {
    // Every key that governs the image and where it is put, its pixels
    // compressed and cut in two.
    let packed = zlib(&[7; 10 * 40 * 3]);
    let (head, tail) = packed.split_at(packed.len() / 2);
    let first = g("a=T,i=9,p=3,f=24,s=10,v=40,o=z,N=1,x=2,y=4,w=6,h=30,X=3,Y=5,c=2,r=3,z=-2,S=1200,q=1,m=1", &base64(head));
    for form in WITH_IMAGES {
        let mut original = screen_with_an_image();
        original.feed(format!("\x1b[2;3H{first}").as_bytes());
        // An animation frame refused while it comes: its chunks are let go.
        original.feed(g("a=f,i=1,m=1", "").as_bytes());
        original.take_events();
        let mut copy = Screen::new(10, 5);
        copy.feed(&form(&original));
        assert!(copy.take_events().is_empty(), "a snapshot is never answered");
        assert_eq!(pictures(&copy), pictures(&original));
        for bytes in [g("m=1", "AAAA"), g("m=0", "AAAA"), g("m=0,q=0", &base64(tail)), g("a=t,i=2,f=24,s=1,v=1", "AAAA")] {
            assert_eq!(answers(&mut copy, &bytes), answers(&mut original, &bytes), "{bytes:?}");
            assert_eq!((pictures(&copy), copy.cursor()), (pictures(&original), original.cursor()), "{bytes:?}");
        }
        assert_eq!(places(&copy), [(9, 3, 1, 2, 2, 3, [2, 4, 6, 30], (3, 5), -2)]);
        assert_eq!(copy.cursor(), vt::Cursor { row: 3, col: 4 });
        // It is transient: more than a screen keeps, and it goes before
        // image 1, used long before it.
        let many: String = (0..vt::IMAGES_MAX - 2).map(|i| g(&format!("a=t,i={},f=24,s=1,v=1,q=2", 100 + i), "AAAA")).collect();
        for screen in [&mut copy, &mut original] {
            screen.feed(many.as_bytes());
        }
        assert_eq!(pictures(&copy), pictures(&original));
        assert_eq!(copy.images().iter().take(2).map(|i| i.id).collect::<Vec<_>>(), [1, 2]);
    }
}

#[test]
fn a_snapshot_without_images_keeps_none_and_lets_the_rest_of_an_image_coming_in_chunks_go() {
    let mut s = screen_with_everything();
    s.feed(b"\x1b[2;2Hab");
    s.feed(g("a=T,i=9,f=24,s=10,v=20,m=1", &xs(300)).as_bytes());
    let mut copy = Screen::new(10, 5);
    copy.feed(&s.snapshot_without_images());
    assert!(copy.take_events().is_empty(), "a snapshot is never answered");
    assert_eq!(pictures(&copy), (vec![], vec![], false));
    assert_eq!((copy.rows(), copy.history(), copy.cursor()), (s.rows(), s.history(), s.cursor()));
    // The rest of the image is let go, unanswered; what comes after is
    // read as ever.
    assert_eq!(answers(&mut copy, &g("m=1", &xs(150))), "");
    assert!(!copy.image_loading(), "a chunk let go is not taken for a new image");
    assert_eq!(answers(&mut copy, &g("m=0", &xs(150))), "");
    assert_eq!(pictures(&copy), (vec![], vec![], false));
    assert_eq!(answers(&mut copy, &g("a=t,i=1,f=24,s=1,v=1", "AAAA")), "\x1b_Gi=1;OK\x1b\\");
}

#[test]
fn a_snapshot_with_room_for_some_images_has_the_last_ones_put_somewhere() {
    let mut s = Screen::new(12, 6);
    let held = |id: u32, side: u32| g(&format!("a=T,U=1,q=2,f=24,s={side},v={side},i={id},c=2,r=1"), &xs(3 * (side * side) as usize));
    // One too large, two that fit, one put nowhere, and one put at the
    // cursor as other programs do.
    s.feed([held(1, 20), held(2, 5), held(3, 5), g("a=t,q=2,f=24,s=5,v=5,i=4", &xs(75)), g("a=T,q=2,f=24,s=1,v=1,i=5,c=1,r=1", "AAAA")].concat().as_bytes());
    s.feed(format!("\x1b[2;1H\x1b[38;5;1m{0}\x1b[38;5;2m{0}\x1b[38;5;3m{0}", held_row(0, 0..2)).as_bytes());
    let brought = |room: usize| {
        let (mut out, mut copy) = (Vec::new(), Screen::new(12, 6));
        s.append_snapshot_with_images_of(&mut out, room);
        copy.feed(&out);
        assert_eq!(copy.rows(), s.rows());
        (copy.images().iter().map(|image| image.id).collect::<Vec<_>>(), parts(&copy).iter().map(|part| part.0).collect::<Vec<_>>(), copy.placements().len())
    };
    assert_eq!(brought(1000), (vec![2, 3, 5], vec![2, 3], 1));
    assert_eq!(brought(100), (vec![3, 5], vec![3], 1));
    assert_eq!(brought(0), (vec![], vec![], 0));
}

#[test]
fn records_a_program_writes_itself_change_no_more_than_its_commands_could() {
    let mut s = screen_with_an_image();
    let unchanged = pictures(&s);
    let record = |text: &str| format!("\x1b_moonship:{text}\x1b\\");
    let image = |fields: &str, data: &[u8]| format!("{}{}", record(&format!("image={fields}")), record(&format!("data;{}", base64(data))));
    // The header of a PNG of one pixel.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01";
    let records = [
        // A serial taken, or none; data a byte short of the size and a byte
        // long; a format not read; an image too wide; a PNG not of the size
        // it says; a number past what a count reaches.
        image("1,5,0,24,1,1,0,1,3", &[0; 3]),
        image("0,5,0,24,1,1,0,1,3", &[0; 3]),
        image("7,5,0,24,1,1,0,1,2", &[0; 2]),
        image("7,5,0,24,1,1,0,1,4", &[0; 4]),
        image("7,5,0,99,1,1,0,1,24", png),
        image("7,5,0,24,10001,1,0,1,30003", &[0; 30003]),
        image("7,5,0,100,2,2,0,1,24", png),
        image("4611686018427387904,5,0,24,1,1,0,1,3", &[0; 3]),
        // A place of more than its image has, of no image, of no cells.
        record("place=1,0,0,0,1,1,0,0,11,20,0,0,0,0,0,5"),
        record("place=8,0,0,0,1,1,0,0,1,1,0,0,0,0,0,5"),
        record("place=1,0,0,0,0,1,0,0,1,1,0,0,0,0,0,5"),
    ];
    for record in records {
        s.feed(record.as_bytes());
        assert_eq!(pictures(&s), unchanged, "{record:?}");
    }
    // Data past the size it was said to take is let go, and what came of
    // it before: the screen holds nothing more.
    let before = s.snapshot();
    s.feed(format!("{}{}", image("7,5,0,24,2,1,0,1,6", &[0; 3]), record(&format!("data;{}", base64(&[0; 6000])))).as_bytes());
    assert_eq!(s.snapshot(), before);
    // One as a snapshot writes it is kept, and the count goes on past it:
    // past its serial, the stamp of its use, and its place's serial.
    s.feed(image("50,5,0,24,1,1,0,60,3", &[0; 3]).as_bytes());
    s.feed(record("place=50,2,-1,3,1,4,0,0,1,1,0,0,1,4,7,55").as_bytes());
    s.feed(g("a=t,i=6,f=24,s=1,v=1,q=2", "AAAA").as_bytes());
    assert_eq!(s.images().iter().map(|i| (i.serial, i.id)).collect::<Vec<_>>(), [(1, 1), (50, 5), (61, 6)]);
    assert_eq!(places(&s), [(5, 2, -1, 3, 1, 4, [0, 0, 1, 1], (0, 0), 7)]);
    s.feed(format!("{}{}", image("80,8,0,24,1,1,0,1,3", &[0; 3]), g("a=t,i=9,f=24,s=1,v=1,q=2", "AAAA")).as_bytes());
    s.feed(format!("{}{}", record("place=80,0,0,0,1,1,0,0,1,1,0,0,0,0,0,90"), g("a=t,i=10,f=24,s=1,v=1,q=2", "AAAA")).as_bytes());
    assert_eq!(s.images().iter().map(|i| i.serial).collect::<Vec<_>>(), [1, 50, 61, 80, 81, 91]);
    // An id taken is taken over, as an image sent under it would.
    s.feed(image("95,1,0,24,1,1,0,95,3", &[0; 3]).as_bytes());
    assert_eq!(s.images().iter().map(|i| (i.serial, i.id)).collect::<Vec<_>>(), [(50, 5), (61, 6), (80, 8), (81, 9), (91, 10), (95, 1)]);
    // One still coming is carried by a snapshot as it is.
    s.feed(image("120,7,0,24,2,1,0,120,6", &[0; 3]).as_bytes());
    let mut copy = Screen::new(10, 5);
    copy.feed(&s.snapshot());
    for screen in [&mut s, &mut copy] {
        screen.feed(record("data;AAAA").as_bytes());
    }
    assert_eq!(pictures(&copy), pictures(&s));
    assert_eq!(s.images().last().map(|i| (i.serial, i.id)), Some((120, 7)));
}

#[test]
fn a_screen_rebuilt_from_a_snapshot_writes_the_same_snapshot() {
    // Images of every kind on both screens, and on the alternate one an
    // image coming in chunks, more of it so far than one chunk of a
    // snapshot carries, its last chunk quiet.
    let mut original = screen_with_everything();
    original.feed(format!("\x1b[?1049h\x1b[2;2H{}", g("a=T,i=1,f=24,s=10,v=20,q=2", &xs(600))).as_bytes());
    original.feed(g("a=t,i=4,f=32,s=1000,v=1000,q=1,m=1", &xs(600_000)).as_bytes());
    original.feed(g("m=1,q=2", &xs(300_000)).as_bytes());
    for form in WITH_IMAGES {
        let mut copy = Screen::new(10, 5);
        copy.feed(&form(&original));
        assert!(form(&copy) == form(&original), "the snapshots differ");
    }
}

#[test]
fn places_this_screen_cannot_show_where_they_belong_are_refused_rather_than_put_at_the_cursor() {
    let mut s = screen_with_an_image();
    // Relative to another place: refused, and the cursor stays.
    assert_eq!(answers(&mut s, &g("a=p,i=1,P=1,Q=2,H=1,V=1", "")), "\x1b_Gi=1;EINVAL:relative placements are not supported\x1b\\");
    assert_eq!((places(&s), s.cursor()), (vec![], vt::Cursor { row: 0, col: 0 }));
    // Sent and put at once: the image is kept, its place refused.
    assert_eq!(answers(&mut s, &g("a=T,i=2,f=24,s=1,v=1,P=1,c=1,r=1", "AAAA")), "\x1b_Gi=2;EINVAL:relative placements are not supported\x1b\\");
    assert_eq!((s.images().len(), places(&s)), (2, vec![]));
}

/// The parts of images shown by placeholders: the image's id, the row and
/// column of the first cell, the rows and columns of them, and which column
/// and row of its box that cell is.
type Part = (u32, (usize, usize), (usize, usize), (u32, u32));

fn parts(s: &Screen) -> Vec<Part> {
    s.held(s).iter().map(|held| (held.image.id, (held.row, held.col), (held.rows, held.cols), held.at)).collect()
}

/// Marks 0 to 7 of kitty's table.
const MARKS: [char; 8] = ['\u{305}', '\u{30d}', '\u{30e}', '\u{310}', '\u{312}', '\u{33d}', '\u{33e}', '\u{33f}'];

/// Row `row` of a box as wide as `cols`, each cell with both its marks, as
/// Claude Code prints it.
fn held_row(row: usize, cols: std::ops::Range<usize>) -> String {
    cols.map(|col| format!("{}{}{}", vt::PLACEHOLDER, MARKS[row], MARKS[col])).collect()
}

#[test]
fn an_image_is_shown_where_a_program_prints_its_placeholders_and_goes_with_them() {
    let mut s = Screen::new(12, 6);
    s.set_cell_pixels(Some((10, 20)));
    // As Claude Code sends one: no answer, and the cursor stays.
    s.feed(b"ab");
    assert_eq!(answers(&mut s, &g("a=T,U=1,q=2,f=24,s=40,v=40,i=4985676,c=4,r=2,p=1", &"AAAA".repeat(1600))), "");
    assert_eq!((s.cursor(), places(&s), parts(&s)), (vt::Cursor { row: 0, col: 2 }, vec![], vec![]));
    // The color of the text names the image: 0x4c134c.
    s.feed(format!("\x1b[2;4H\x1b[38;2;76;19;76m{}\x1b[3;4H{}\x1b[m cd", held_row(0, 0..4), held_row(1, 0..4)).as_bytes());
    assert_eq!(parts(&s), [(4985676, (1, 3), (2, 4), (0, 0))], "one part, drawn at once");
    // Nothing of it is text to read, find or copy.
    assert_eq!(s.rows()[..3], ["ab", "", "        cd"]);
    assert_eq!((s.all_text().as_str(), s.text_between((1, 3), (2, 9))), ("ab\n\n        cd", "\n        cd".to_owned()));
    // It is fit in its box with its proportions kept, in the middle.
    let shown = |s: &Screen| s.held(s)[0].lies((10., 20.)).unwrap();
    assert_eq!(shown(&s), ([0., 0., 40., 40.], [0., 0., 40., 40.]));
    assert_eq!(s.held(&s)[0].lies((20., 20.)), Some(([20., 0., 40., 40.], [0., 0., 40., 40.])));
    // It scrolls with the text, cut where that is.
    s.feed(b"\x1b[6;1H\n\n");
    assert_eq!(parts(&s), [(4985676, (0, 3), (1, 4), (0, 1))]);
    assert_eq!(shown(&s), ([0., 0., 40., 20.], [0., 20., 40., 20.]));
    // What is written over it takes its cells from it.
    s.feed(b"\x1b[1;5Hx");
    assert_eq!(parts(&s), [(4985676, (0, 3), (1, 1), (0, 1)), (4985676, (0, 5), (1, 2), (2, 1))]);
    s.feed(b"\x1b[2J");
    assert_eq!((parts(&s), s.images().len()), (vec![], 1), "the image stays, to be shown again");
}

#[test]
fn what_a_placeholders_marks_leave_out_goes_on_from_the_one_left_of_it() {
    let mut s = Screen::new(12, 4);
    let image = |id: u32, more: &str| g(&format!("a=T,U=1,q=2,f=24,s=1,v=1,i={id},c=4,r=2{more}"), "AAAA");
    s.feed([image(7, ""), image(0x0300_0007, ""), image(9, ",p=5")].concat().as_bytes());
    let holder = vt::PLACEHOLDER;
    // The row alone, then nothing at all: columns 0 to 3 of row 1.
    s.feed(format!("\x1b[38;5;7m{holder}{}{holder}{holder}{holder}", MARKS[1]).as_bytes());
    assert_eq!(parts(&s), [(7, (0, 0), (1, 4), (0, 1))]);
    // The last byte of the id is a third mark, said once.
    s.feed(format!("\x1b[2;1H{holder}{}{}{}{holder}{holder}{}", MARKS[0], MARKS[0], MARKS[3], MARKS[0]).as_bytes());
    assert_eq!(parts(&s)[1..], [(0x0300_0007, (1, 0), (1, 3), (0, 0))]);
    // Another color is another image; an underline's color names a place,
    // and one the image does not have shows nothing.
    s.feed(format!("\x1b[3;1H{holder}\x1b[38;5;9m{holder}\x1b[58;5;5m{holder}\x1b[58;5;6m{holder}").as_bytes());
    assert_eq!(parts(&s)[2..], [(7, (2, 0), (1, 1), (0, 0)), (9, (2, 1), (1, 1), (0, 0)), (9, (2, 2), (1, 1), (0, 0))]);
}

#[test]
fn a_placeholders_image_goes_when_it_is_deleted_by_its_id_alone_and_comes_back_with_a_snapshot() {
    let mut s = Screen::new(12, 4);
    s.feed(g("a=T,U=1,q=2,f=24,s=1,v=1,i=7,c=2,r=2,p=1", "AAAA").as_bytes());
    s.feed(format!("\x1b[38;5;7m{}\r\n{}", held_row(0, 0..2), held_row(1, 0..2)).as_bytes());
    let shown = [(7, (0, 0), (2, 2), (0, 0))];
    // Everything on the screen, a cell, a row: where the text is, the
    // image is.
    for d in ["a", "A", "c", "x,x=1", "y,y=1", "z,z=0"] {
        s.feed(g(&format!("a=d,d={d}"), "").as_bytes());
        assert_eq!(parts(&s), shown, "{d}");
    }
    let mut copy = Screen::new(12, 4);
    copy.feed(&s.snapshot());
    assert_eq!((parts(&copy), copy.held(&copy)[0].fit), (shown.to_vec(), (2, 2)));
    assert_eq!(copy.snapshot(), s.snapshot());
    s.feed(g("a=d,d=i,i=7,p=2", "").as_bytes());
    assert_eq!(parts(&s), shown, "another place of it");
    s.feed(g("a=d,d=I,i=7,p=1", "").as_bytes());
    assert_eq!((parts(&s), s.images().len()), (vec![], 0));
    // Its cells are blank then, not signs no font has.
    assert_eq!(s.rows()[0], "");
}

/// Base64 as the protocol's payloads are read: padded or not, a last
/// character alone holding no byte; anything else no payload.
fn decoded(text: &[u8]) -> Option<Vec<u8>> {
    let text = text.strip_suffix(b"==").or_else(|| text.strip_suffix(b"=")).unwrap_or(text);
    let (mut out, mut held, mut bits) = (Vec::new(), 0u32, 0);
    for &c in text {
        let value = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|&a| a == c)?;
        held = held << 6 | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((held >> bits) as u8);
        }
    }
    (bits < 6).then_some(out)
}

#[test]
fn payloads_are_read_as_base64_whatever_their_length_and_padding() {
    // Random payloads of every length up to 40, mostly base64, some of
    // them not: each answered as the bytes it holds make it, or dropped.
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    for case in 0..20_000 {
        let len = next(41);
        let mut text: Vec<u8> = (0..len).map(|_| alphabet[next(64)]).collect();
        match next(8) {
            0 => text.push(b'='),
            1 => text.extend_from_slice(b"=="),
            2 if len > 0 => text[next(len)] = *b"=-_ *\xc3".get(next(6)).unwrap(),
            _ => {}
        }
        // Image 1 of one pixel's three bytes: OK for three, else too few or
        // too many; nothing at all for no payload.
        let mut s = Screen::new(10, 5);
        let answer = answers(&mut s, &format!("\x1b_Ga=t,i=1,f=24,s=1,v=1;{}\x1b\\", String::from_utf8_lossy(&text)));
        let expected = match decoded(&text) {
            None => String::new(),
            Some(bytes) if bytes.len() == 3 => "\x1b_Gi=1;OK\x1b\\".to_owned(),
            Some(bytes) if bytes.len() < 3 => format!("\x1b_Gi=1;ENODATA:Insufficient image data: {} < 3\x1b\\", bytes.len()),
            Some(bytes) => format!("\x1b_Gi=1;EINVAL:image data: {} bytes for 3\x1b\\", bytes.len()),
        };
        assert_eq!(answer, expected, "case {case}: {:?}", String::from_utf8_lossy(&text));
        if let Some(bytes) = decoded(&text).filter(|b| b.len() == 3) {
            assert_eq!(s.images()[0].data, bytes);
        }
    }
}

#[test]
fn places_scrolled_into_the_history_stay_while_it_keeps_their_rows() {
    let from = |s: &Screen, first: i64| s.placements_from(first).iter().map(|p| (p.row, p.col)).collect::<Vec<_>>();
    let prune = |s: &mut Screen| s.feed(g("a=t,i=9,f=24,s=1,v=1,q=2", "AAAA").as_bytes());
    let mut s = screen_with_an_image();
    s.set_history_lines(4);
    put(&mut s, 2, 3);
    // Three rows scroll away: the place goes into the history with its
    // row, two rows above the screen, and stays there.
    s.feed(b"\x1b[5;1H\n\n\n");
    prune(&mut s);
    assert_eq!((rows_and_cols(&s), from(&s, -2), from(&s, -1)), (vec![], vec![(0, 2)], vec![]));
    assert_eq!(from(&s, 0), rows_and_cols(&s));
    // Deleting every place on the screen leaves those in the history.
    s.feed(g("a=d,d=a", "").as_bytes());
    assert_eq!(from(&s, -2), [(0, 2)]);
    // Erasing the history (ED 3) takes them with it, on the alternate
    // screen too; the screen's stay.
    let mut erased = screen_with_an_image();
    put(&mut erased, 1, 1);
    put(&mut erased, 5, 2);
    erased.feed(b"\x1b[5;1H\n\x1b[?1049h\x1b[3J\x1b[?1049l");
    assert_eq!((from(&erased, -1), rows_and_cols(&erased)), (vec![(4, 1)], vec![(3, 1)]));
    // Past the rows the history keeps, it goes.
    s.feed(b"\n\n");
    prune(&mut s);
    assert_eq!(from(&s, -4), [(0, 2)]);
    s.feed(b"\n");
    prune(&mut s);
    assert_eq!(from(&s, -6), []);
    // The alternate screen keeps no history: a place scrolled off it goes.
    s.feed(b"\x1b[?1049h");
    s.feed(g("a=t,i=1,f=24,s=10,v=20,q=2", &xs(600)).as_bytes());
    put(&mut s, 1, 1);
    s.feed(b"\x1b[5;1H\n");
    prune(&mut s);
    assert_eq!(from(&s, -1), []);
}

#[test]
fn a_chunk_without_q_keeps_the_quiet_the_first_chunk_asked() {
    // As icat and yazi send them: q on the first chunk alone. kitty takes a
    // later chunk's q only when it is not 0 (kitty/graphics.c, line 3159),
    // and so does Ghostty (graphics_exec.zig, lines 89 to 102).
    let mut s = Screen::new(10, 5);
    assert_eq!(answers(&mut s, &g("a=t,i=1,f=24,s=1,v=2,q=2,m=1", "////")), "");
    assert_eq!(answers(&mut s, &g("m=0", "////")), "");
    assert_eq!(s.images().len(), 1);
    // A later chunk's q of 1 or more is heeded: Ghostty's own vector, OK
    // left unanswered (graphics_exec.zig, lines 1550 to 1579).
    assert_eq!(answers(&mut s, &g("a=t,f=24,t=d,s=1,v=2,c=10,r=1,m=1,i=2,q=0", "////")), "");
    assert_eq!(answers(&mut s, &g("m=0,q=1", "////")), "");
    // An error still is, if the first chunk let it be.
    assert_eq!(answers(&mut s, &g("a=t,i=3,f=24,s=2,v=2,q=1,m=1", "////")), "");
    assert_eq!(answers(&mut s, &g("m=0", "////")), "\x1b_Gi=3;ENODATA:Insufficient image data: 6 < 12\x1b\\");
}

#[test]
fn a_place_scrolled_into_the_history_by_a_region_from_the_top_stays_with_its_row() {
    // A status line below a region from the top, as many programs keep
    // one: the region's top rows go into the history, and their places.
    let from = |s: &Screen, first: i64| s.placements_from(first).iter().map(|p| (p.row, p.col)).collect::<Vec<_>>();
    let mut s = screen_with_an_image();
    put(&mut s, 1, 3);
    put(&mut s, 5, 6);
    s.feed(b"\x1b[1;4r\x1b[4;1H\n");
    assert_eq!(s.history().len(), 1);
    s.feed(g("a=t,i=9,f=24,s=1,v=1,q=2", "AAAA").as_bytes());
    assert_eq!(from(&s, -1), [(0, 2)]);
    // The status line's place stays where it was.
    assert_eq!(rows_and_cols(&s), [(4, 5)]);
}

#[test]
fn a_place_in_the_history_keeps_its_cell_as_the_history_is_laid_out_anew() {
    let from = |s: &Screen, first: i64| s.placements_from(first).iter().map(|p| (p.row, p.col)).collect::<Vec<_>>();
    // A full row of ten with a place on its sixth cell, scrolled into the
    // history; the cursor's row below it.
    let mut s = screen_with_an_image();
    s.feed(b"abcdefghij");
    put(&mut s, 1, 6);
    s.feed(b"\x1b[5;1H\n");
    assert_eq!((s.history(), from(&s, -1)), (vec!["abcdefghij".to_owned()], vec![(0, 5)]));
    // Five wide, the row is two, and the place on the second's first cell.
    s.resize(5, 5);
    assert_eq!(s.history()[..2], ["abcde", "fghij"]);
    let first = -(s.history().len() as i64);
    assert_eq!(from(&s, first)[..1], [(1, 0)]);
    // Ten wide again, back where it was.
    s.resize(10, 5);
    assert_eq!((s.history(), from(&s, -1)), (vec!["abcdefghij".to_owned()], vec![(0, 5)]));
    // A line that went on onto the screen comes back onto it whole, and the
    // place on its part in the history with it.
    let mut s = screen_with_an_image();
    s.feed(b"abcdefghijklmno");
    put(&mut s, 1, 3);
    s.feed(b"\x1b[5;1H\n");
    assert_eq!((s.history(), from(&s, -1)), (vec!["abcdefghij".to_owned()], vec![(0, 2)]));
    s.resize(20, 5);
    assert_eq!((s.rows()[0].as_str(), rows_and_cols(&s)), ("abcdefghijklmno", vec![(0, 2)]));
    // Two of its rows in the history, and the place on the second: back on
    // the screen it is on that row's cell still, not on the first row's.
    let mut s = screen_with_an_image();
    s.feed(b"abcdefghijklmnopqrstuvwxy");
    put(&mut s, 2, 4);
    s.feed(b"\x1b[5;1H\n\n");
    assert_eq!((s.history(), from(&s, -2)), (vec!["abcdefghij".to_owned(), "klmnopqrst".to_owned()], vec![(1, 3)]));
    s.resize(30, 5);
    assert_eq!((s.rows()[0].as_str(), rows_and_cols(&s)), ("abcdefghijklmnopqrstuvwxy", vec![(0, 13)]));
    // Laid out into rows that cost more than the history keeps, each row
    // costing its bytes and some, the oldest go, and a place keeps its cell
    // in what is left.
    let mut s = screen_with_an_image();
    s.set_history_bytes(30);
    s.feed(b"abcdefghij");
    put(&mut s, 1, 8);
    s.feed(b"\x1b[5;1H\n\n");
    assert_eq!(from(&s, -2), [(0, 7)]);
    s.resize(5, 5);
    assert_eq!((s.history()[0].as_str(), from(&s, -2)), ("fghij", vec![(0, 2)]));
}
