use super::*;

pub(super) fn png(width: u32, height: u32) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &width.to_be_bytes(), &height.to_be_bytes(), &[8, 2, 0, 0, 0]].concat()
}

/// A JPEG of 640 × 480 pixels, said to be held as `way` says.
fn photo(way: u16, little: bool) -> Vec<u8> {
    let exif = if little {
        [b"Exif\0\0II*\0\x08\0\0\0\x02\0".as_slice(), &[0x0f, 1, 2, 0, 1, 0, 0, 0, 0, 0, 0, 0], &[0x12, 1, 3, 0, 1, 0, 0, 0], &way.to_le_bytes(), &[0; 6]].concat()
    } else {
        [b"Exif\0\0MM\0*\0\0\0\x08\0\x02".as_slice(), &[1, 0x0f, 0, 2, 0, 0, 0, 1, 0, 0, 0, 0], &[1, 0x12, 0, 3, 0, 0, 0, 1], &way.to_be_bytes(), &[0; 6]].concat()
    };
    let part = |marker: u8, body: &[u8]| [&[0xff, marker], (body.len() as u16 + 2).to_be_bytes().as_slice(), body].concat();
    // What else it may say of itself comes before its frame, filled up to it.
    [b"\xff\xd8".to_vec(), part(0xe1, &exif), part(0xc4, &[0; 30]), vec![0xff, 0xff], part(0xc2, &[8, 0x01, 0xe0, 0x02, 0x80, 3, 1, 0x22, 0]), part(0xda, &[0; 9])].concat()
}

fn webp(kind: &[u8; 4], body: &[u8]) -> Vec<u8> {
    [b"RIFF\0\0\0\0WEBP".as_slice(), kind, &(body.len() as u32).to_le_bytes(), body].concat()
}

fn samples() -> Vec<(Vec<u8>, &'static str, u32, u32)> {
    vec![
        (png(1920, 1080), "image/png", 1920, 1080),
        (photo(1, true), "image/jpeg", 640, 480),
        // Held upright: as a person sees it.
        (photo(6, true), "image/jpeg", 480, 640),
        (photo(8, false), "image/jpeg", 480, 640),
        (photo(3, false), "image/jpeg", 640, 480),
        (b"GIF89a\x40\x01\xf0\x00\0\0\0".to_vec(), "image/gif", 320, 240),
        (webp(b"VP8 ", &[0x30, 1, 0, 0x9d, 0x01, 0x2a, 0x40, 0x41, 0xf0, 0x80, 0, 0]), "image/webp", 320, 240),
        (webp(b"VP8L", &[0x2f, 0x3f, 0xc1, 0x3b, 0x10]), "image/webp", 320, 240),
        (webp(b"VP8X", &[0x10, 0, 0, 0, 0x3f, 1, 0, 0xef, 0, 0]), "image/webp", 320, 240),
    ]
}

#[test]
fn a_picture_says_what_it_is_whatever_is_missing_of_it() {
    for (bytes, kind, width, height) in samples() {
        let whole = Some(Facts { kind, width, height });
        assert_eq!(facts(&bytes), whole, "{kind}");
        // Cut anywhere it says nothing, or the same.
        for end in 0..bytes.len() {
            let cut = facts(&bytes[..end]);
            assert!(cut.is_none() || cut == whole, "{kind} cut at {end}: {cut:?}");
        }
        // Nor does anything in it end the program that reads it.
        for at in 0..bytes.len() {
            for byte in [0, 1, 0x7f, 0x80, 0xff] {
                let mut broken = bytes.clone();
                broken[at] = byte;
                let _ = (0..=broken.len()).map(|end| facts(&broken[..end])).filter(Option::is_some).count();
            }
        }
    }
    for none in [b"".as_slice(), b"hello", b"<svg/>", b"\x89PNG\r\n\x1a\n\0\0\0\x0dIEND\0\0\0\x01\0\0\0\x01", b"\xff\xd8\xff\xd9", b"%PDF-1.7"] {
        assert_eq!(facts(none), None);
    }
    // None of no size, nor one no screen could show.
    for (width, height) in [(0, 1), (1, 0), (40_000, 1), (1, 40_000), (30_000, 30_000), (u32::MAX, u32::MAX)] {
        assert_eq!(facts(&png(width, height)), None, "{width} × {height}");
    }
    assert!(facts(&png(32_768, 2_048)).is_some());
}

fn parsed(text: &str) -> J {
    J::parse(text).unwrap_or_else(|| panic!("{text}"))
}

#[test]
fn pictures_are_found_where_each_agent_puts_them_and_counted_the_same_each_time() {
    let data = crate::resume::encoded(&png(30, 20));
    let photo = crate::resume::encoded(&photo(6, true));
    let content = parsed(&format!(
        r#"[{{"type":"text","text":"Two of them"}},{{"type":"image","source":{{"type":"base64","media_type":"image/jpeg","data":"{data}"}}}},
        {{"type":"image","source":{{"type":"url","url":"https://example.com/a.png"}}}},{{"type":"image","data":"{photo}","mimeType":"image/jpeg"}},
        {{"type":"image","data":"bm8gcGljdHVyZQ==","mimeType":"image/png"}},{{"type":"image","data":"not base64","mimeType":"image/png"}},
        {{"type":"content","content":{{"type":"image","data":"{data}","mimeType":"image/png"}}}},{{"type":"diff","path":"a"}},
        {{"type":"input_image","image_url":"data:image/png;base64,{data}"}},{{"type":"input_image","image_url":"https://example.com/a.png"}}]"#
    ));
    let found = of(Some(&content));
    assert_eq!(found.iter().map(|(data, _)| *data).collect::<Vec<_>>(), [data.as_str(), &photo, &data, &data]);
    // What it says of itself counts, not what is said of it.
    assert_eq!(found[0].1.text(), r#"{"type":"image/png","bytes":29,"w":30,"h":20}"#);
    assert!(found[1].1.text().contains(r#""type":"image/jpeg""#) && found[1].1.text().contains(r#""w":480,"h":640"#), "{}", found[1].1.text());
    assert!(of(Some(&J::from("words"))).is_empty() && of(None).is_empty());
    // A step has them and where they are; one without has neither.
    let mut step = J::obj().with("id", "toolu_1");
    give(&mut step, Some(&J::Arr(vec![parsed(r#"{"type":"text","text":"none"}"#)])), None);
    assert_eq!(step.text(), r#"{"id":"toolu_1"}"#);
    give(&mut step, Some(&content), None);
    assert_eq!((step.arr("pictures").len(), step.arr(FROM).len()), (4, 4));
    // A message has them as its files, named where their names are known.
    let mut message = J::obj().with("id", "u-1");
    assert!(!send(&mut message, None, &[], None) && message.get("files").is_none());
    assert!(send(&mut message, Some(&content), &[J::from("/tmp/a shot.png"), J::Null], None));
    let names: Vec<_> = message.arr("files").iter().filter_map(|f| f.str("name")).collect();
    assert_eq!(names, ["a shot.png", "Picture", "Picture", "Picture"]);
    // Only so many of one item.
    let many = J::Arr(vec![content.as_arr()[1].clone(); MOST + 3]);
    assert_eq!(of(Some(&many)).len(), MOST);
}

/// A folder of its own for one test.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("ms-pictures-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_picture_is_read_again_where_the_agent_wrote_it_down_and_nowhere_else() {
    let folder = folder("places");
    let (one, two) = (png(30, 20), png(40, 20));
    let image = |bytes: &[u8]| format!(r#"{{"type":"image","source":{{"type":"base64","media_type":"image/png","data":"{}"}}}}"#, crate::resume::encoded(bytes));
    let lines = [
        format!(r#"{{"type":"user","uuid":"r1","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"toolu_0","content":"words"}},{{"type":"tool_result","tool_use_id":"toolu_1","content":[{},{}]}}]}}}}"#, image(&one), image(&two)),
        format!(r#"{{"type":"user","uuid":"p1","message":{{"role":"user","content":[{{"type":"text","text":"[Image #1] ü"}},{}]}}}}"#, image(&two)),
        format!(r#"{{"type":"attachment","uuid":"x1","attachment":{{"type":"queued_command","prompt":[{}],"source_uuid":"s1"}}}}"#, image(&one)),
        format!(r#"{{"type":"response_item","payload":{{"type":"custom_tool_call_output","call_id":"call_1","output":[{{"type":"input_text","text":"a"}},{{"type":"input_image","image_url":"data:image/png;base64,{}"}}]}}}}"#, crate::resume::encoded(&one)),
    ];
    let path = folder.join("book.jsonl");
    std::fs::write(&path, lines.join("\n") + "\n").unwrap();
    let book = Book::new(&path, &std::fs::metadata(&path).unwrap());
    let at = |n: usize| lines[..n].iter().map(|l| l.len() as u64 + 1).sum::<u64>();
    let place = |n: usize, key: &str| Place { book: book.clone(), at: at(n), len: lines[n].len(), key: key.into() };
    assert_eq!((place(0, "toolu_1").picture(0), place(0, "toolu_1").picture(1), place(0, "toolu_1").picture(2)), (Some(one.clone()), Some(two.clone()), None));
    assert_eq!((place(1, "p1").picture(0), place(2, "s1").picture(0), place(2, "x1").picture(0), place(3, "call_1").picture(0)), (Some(two.clone()), Some(one.clone()), Some(one.clone()), Some(one.clone())));
    // Of another call or message, or where nothing is, there is none.
    for (n, key) in [(0, "toolu_0"), (0, "toolu_2"), (0, "r1"), (1, "r1"), (1, ""), (2, "p1"), (3, "call_2")] {
        assert_eq!(place(n, key).picture(0), None, "{n} {key}");
    }
    assert_eq!(Place { at: at(1) + 1, ..place(1, "p1") }.picture(0), None);
    assert_eq!(Place { at: u64::MAX, ..place(1, "p1") }.picture(0), None);
    // Told and read back, it is the same place.
    assert_eq!(Place::read(&parsed(&place(1, "p1").j().text())), Some(place(1, "p1")));
    // A conversation that is kept nowhere has them from there, by parts.
    let mut shelf = Shelf::default();
    shelf.take("toolu_1", &place(0, "toolu_1").j());
    shelf.fill();
    assert_eq!(shelf.part("toolu_1", 1, None, 0), Ok((two.clone(), two.len())));
    assert_eq!(shelf.part("toolu_1", 1, None, 20), Ok((two[20..].to_vec(), two.len())));
    assert_eq!(shelf.part("toolu_1", 1, None, 9_000), Ok((Vec::new(), two.len())));
    assert_eq!(shelf.part("toolu_1", 2, None, 0), Err(GONE.to_owned()));
    assert_eq!(shelf.part("toolu_9", 0, None, 0), Err(GONE.to_owned()));
    // Another file that took its path is not it, though it says the same.
    std::fs::rename(&path, folder.join("old.jsonl")).unwrap();
    std::fs::copy(folder.join("old.jsonl"), &path).unwrap();
    assert_eq!(place(0, "toolu_1").picture(0), None);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_chat_keeps_its_pictures_and_lets_the_oldest_go() {
    let folder = folder("shelf");
    let own = folder.join("chat");
    let shelf = |most: u64| Shelf { most, ..Shelf::keeps(Some(own.clone())) };
    let data = |bytes: &[u8]| J::Arr(vec![J::from(crate::resume::encoded(bytes))]);
    let large = [png(90, 60), vec![7; PART + 100]].concat();
    let mut first = shelf(SHELF_MAX);
    first.take("large", &data(&large));
    // An id an agent made up is no path.
    first.take("../../up", &data(&png(1, 2)));
    assert_eq!(std::fs::read_dir(&folder).unwrap().count(), 1);
    // By parts, by a program that came after, one after another or twice.
    let mut later = shelf(SHELF_MAX);
    assert_eq!(later.part("large", 0, None, 0), Ok((large[..PART].to_vec(), large.len())));
    assert_eq!(later.out.len(), 1);
    assert_eq!(later.part("large", 0, None, PART), Ok((large[PART..].to_vec(), large.len())));
    assert!(later.out.is_empty());
    assert_eq!(later.part("large", 0, None, PART), Ok((large[PART..].to_vec(), large.len())));
    assert_eq!(later.part("../../up", 0, None, 0), Ok((png(1, 2), 29)));
    // Where the same item comes again, what was read before is not told.
    let _ = later.part("large", 0, None, 0);
    later.take("large", &data(&png(5, 5)));
    assert_eq!(later.part("large", 0, None, 0), Ok((png(5, 5), 29)));
    // The oldest goes where there is no more room.
    let mut small = shelf(3 * 29);
    for (n, id) in ["a", "b", "c", "d"].into_iter().enumerate() {
        small.take(id, &data(&png(1, n as u32 + 1)));
        std::thread::sleep(Duration::from_millis(5));
    }
    let there = |shelf: &mut Shelf, id: &str| shelf.part(id, 0, None, 0).is_ok();
    assert_eq!(["large", "../../up", "a", "b", "c", "d"].map(|id| there(&mut small, id)), [false, false, false, true, true, true]);
    // What was said in a Terminal comes after, the newest of it first.
    let lines: Vec<String> = (0..4).map(|n| format!(r#"{{"uuid":"m{n}","message":{{"content":[{{"type":"image","data":"{}"}}]}}}}"#, crate::resume::encoded(&png(2, n + 1)))).collect();
    let path = folder.join("book.jsonl");
    std::fs::write(&path, lines.join("\n")).unwrap();
    let book = Book::new(&path, &std::fs::metadata(&path).unwrap());
    let mut came = shelf(5 * 29);
    for (n, line) in lines.iter().enumerate() {
        came.take(&format!("m{n}"), &Place { book: book.clone(), at: lines[..n].iter().map(|l| l.len() as u64 + 1).sum(), len: line.len(), key: format!("m{n}") }.j());
    }
    came.fill();
    came.filled();
    let mut after = shelf(5 * 29);
    assert_eq!(["m0", "m1", "m2", "m3"].map(|id| there(&mut after, id)), [false, false, true, true]);
    // Those there was no room for are read where they are, while it runs.
    assert!(there(&mut came, "m0"));
    // And of those that came so the oldest goes first, too.
    for id in ["e", "f", "g", "h"] {
        after.take(id, &data(&png(3, 3)));
    }
    assert_eq!(["b", "c", "d", "m2", "m3", "e", "h"].map(|id| there(&mut after, id)), [false, false, false, false, true, true, true]);
    let _ = std::fs::remove_dir_all(folder);
}

#[test]
fn a_file_that_was_sent_is_read_where_it_is_and_only_a_picture() {
    let folder = folder("sent");
    let (shot, words) = (folder.join("shot.png"), folder.join("words.png"));
    std::fs::write(&shot, png(12, 34)).unwrap();
    std::fs::write(&words, "no picture").unwrap();
    assert_eq!(of_file(&shot), Some(Facts { kind: "image/png", width: 12, height: 34 }));
    assert_eq!((of_file(&words), of_file(&folder), of_file(&folder.join("none"))), (None, None, None));
    let mut shelf = Shelf::default();
    assert_eq!(shelf.part("u1", 0, shot.to_str(), 0), Ok((png(12, 34), 29)));
    for none in [&words, &folder, &folder.join("none")] {
        assert_eq!(shelf.part("u1", 0, none.to_str(), 0), Err(GONE.to_owned()));
    }
    let _ = std::fs::remove_dir_all(folder);
}

/// The pictures an answer names, in every way an agent writes one: a
/// link, a picture of Markdown, a quoted path, backticks, `~`, a path in
/// the chat's folder; each once. Never `file://` of another host, nor `..`,
/// nor what is no picture by its name.
#[test]
fn the_pictures_an_answer_names_are_found_however_it_names_them() {
    let text = r#"Saved at "/w/brain/a/x.jpg". [x.jpg](file:///w/brain/a/x.jpg) and `/w/b c/y.PNG`? also ~/shots/z.webp, ![s](shots/s.gif)
not [far](file://host/w/far.png), not /w/../etc/up.png, not /w/notes.md, not https://x.com/p.png"#;
    let found = named_in(text, "/w/orbit", Some("/home/dev"));
    let found: Vec<String> = found.iter().map(|p| p.display().to_string()).collect();
    assert_eq!(found, ["/w/brain/a/x.jpg", "/w/orbit/shots/s.gif", "/home/dev/shots/z.webp"], "{found:?}");
    // A path with a space is found only where it is written whole.
    assert!(named_in("`/w/b c/y.PNG`", "", None).is_empty());
    assert!(named_in("~/a.png", "", None).is_empty(), "no home, no ~");
}

/// Only files that are pictures by their own bytes are shown: a `.jpg`
/// that is words is not, a folder, a pipe and a file gone are passed over
/// at once, and the same file named twice is one picture.
#[test]
fn files_named_are_shown_only_when_they_are_pictures_and_never_hold_the_chat() {
    let dir = std::env::temp_dir().join(format!("ms-named-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("folder.png")).unwrap();
    std::fs::write(dir.join("real.png"), png(640, 480)).unwrap();
    std::fs::write(dir.join("words.jpg"), "not a picture").unwrap();
    let fifo = dir.join("pipe.png");
    let made = std::process::Command::new("mkfifo").arg(&fifo).status().is_ok_and(|s| s.success());
    let paths = [dir.join("real.png"), dir.join("words.jpg"), dir.join("folder.png"), fifo.clone(), dir.join("gone.png"), dir.join("real.png"), PathBuf::from("/dev/zero.png")];
    let began = std::time::Instant::now();
    let mut item = J::obj().with("id", "t1").with("kind", "text");
    files(&mut item, &paths);
    assert!(began.elapsed() < Duration::from_secs(30), "held the chat");
    let pictures = item.arr("pictures");
    assert_eq!(pictures.len(), 1, "{}", item.text());
    assert_eq!(pictures[0].str("file"), Some(dir.join("real.png").display().to_string().as_str()));
    assert_eq!((pictures[0].num("w"), pictures[0].num("h")), (Some(640.0), Some(480.0)));
    // Its bytes come from the file, when asked, by number.
    let mut shelf = Shelf::default();
    shelf.take("t1", item.get(FROM).unwrap());
    assert_eq!(shelf.part("t1", 0, None, 0).unwrap().0, png(640, 480));
    assert!(shelf.part("t1", 1, None, 0).is_err());
    let _ = made;
    let _ = std::fs::remove_dir_all(&dir);
}
