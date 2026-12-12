#![cfg(target_os = "macos")]
//! What a drop gives the App, read from a pasteboard as AppKit hands one
//! to `performDragOperation:`: here a pasteboard of the test's own, never
//! the user's clipboard.

use macos::appkit::{Dropped, dropped_through};

#[test]
fn a_file_dropped_is_its_path_and_text_dropped_is_itself() {
    macos::os().expect("the frameworks load");
    let name = format!("com.bgnresearch.moonship.test.drop.{}", std::process::id());
    // A file's URL as the Finder puts it: a space and a Turkish letter,
    // escaped as a URL; its path comes back as a path.
    let file = dropped_through(&name, "public.file-url", "file:///tmp/a%20b%C4%9F%C4%B1.png").unwrap();
    assert_eq!(file, [Dropped::File("/tmp/a bğı.png".into())]);
    let text = dropped_through(&name, "public.utf8-plain-text", "merhaba dünya").unwrap();
    assert_eq!(text, [Dropped::Text("merhaba dünya".into())]);
    // A URL of the web is no file: none is given for it.
    assert_eq!(dropped_through(&name, "public.file-url", "https://example.com/a").unwrap(), []);
}
