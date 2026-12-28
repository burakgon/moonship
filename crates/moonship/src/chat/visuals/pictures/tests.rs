use super::*;

/// A folder of the test's own, gone with it: the pages of a conversation in
/// it, below hidden folders as a state folder's are.
struct Lab {
    root: PathBuf,
    folder: PathBuf,
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn lab(name: &str) -> Lab {
    let root = std::env::temp_dir().join(format!("ms-visual-pictures-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("home/.local/visuals/claude-a/shots")).unwrap();
    let root = root.canonicalize().unwrap();
    Lab { folder: root.join("home/.local/visuals/claude-a"), root }
}

/// What a PNG of three by two says of itself, and `more` bytes of it.
fn png(more: usize) -> Vec<u8> {
    let head = [b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".as_slice(), &3u32.to_be_bytes(), &2u32.to_be_bytes(), &[8, 2, 0, 0, 0]].concat();
    head.into_iter().chain((0..more).map(|n| n as u8)).collect()
}

fn address(kind: &str, bytes: &[u8]) -> String {
    format!("data:{kind};base64,{}", crate::resume::encoded(bytes))
}

impl Lab {
    fn has(&self, path: &str, bytes: &[u8]) -> PathBuf {
        let path = self.root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn beside(&self, name: &str, bytes: &[u8]) -> PathBuf {
        self.has(&format!("home/.local/visuals/claude-a/{name}"), bytes)
    }

    /// `page` with its pictures in it.
    fn drawn(&self, page: &str) -> String {
        let mut all = page.to_owned();
        for (at, with) in Pictures::of(page, &self.folder, Some(&self.root.join("home"))).filled().into_iter().rev() {
            all.replace_range(at, &with);
        }
        all
    }

    /// What stands in the page in the place of `path`: the picture's kind, or
    /// why there is none. Nothing where it stays as it is.
    fn shows(&self, path: &str) -> String {
        let page = format!("<img src='{path}'>");
        let drawn = self.drawn(&page);
        if drawn == page {
            return String::new();
        }
        let (kind, data) = drawn.trim_start_matches("<img src='").trim_end_matches("'>").trim().strip_prefix("data:").unwrap().split_once(";base64,").unwrap();
        let bytes = crate::resume::base64(data.as_bytes()).unwrap();
        match std::str::from_utf8(&bytes).ok().filter(|text| text.contains("stroke-dasharray")) {
            Some(text) => text.split("font-weight=\"600\">").nth(1).unwrap().split('<').next().unwrap().to_owned(),
            None => kind.to_owned(),
        }
    }
}

#[test]
fn bytes_that_are_no_picture_never_go_into_a_page_whatever_a_name_or_a_link_says() {
    let lab = lab("secret");
    let secret = lab.has("home/keys", b"-----BEGIN OPENSSH PRIVATE KEY-----\n");
    let renamed = lab.beside("renamed.png", b"-----BEGIN OPENSSH PRIVATE KEY-----\n");
    std::os::unix::fs::symlink(&secret, lab.folder.join("linked.png")).unwrap();
    std::fs::create_dir(lab.folder.join("folder.png")).unwrap();
    std::fs::write(lab.folder.join("words.svg"), "<html><svg></svg>").unwrap();
    for path in ["renamed.png", renamed.to_str().unwrap(), "linked.png", "folder.png", "words.svg"] {
        assert_eq!(lab.shows(path), OTHER, "{path}");
        assert!(!lab.drawn(&format!("<img src=\"{path}\">")).contains(&crate::resume::encoded(b"-----BEGIN OPENSSH")), "{path}");
    }
    // What it is its bytes say, for good too.
    let drawing = "\u{feff}<?xml version=\"1.0\"?>\n<!-- a drawing -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"x.dtd\">\n<svg width='3'></svg>";
    for (name, bytes, kind) in [
        ("a.jpg", png(4), "image/png"),
        ("b.svg", drawing.as_bytes().to_vec(), "image/svg+xml"),
        ("c.gif", b"GIF89a\x03\0\x02\0".to_vec(), "image/gif"),
        ("d.avif", b"\0\0\0\x14ftypavif\0\0\0\0avif".to_vec(), "image/avif"),
        ("e.PNG", png(0), "image/png"),
    ] {
        lab.beside(name, &bytes);
        assert_eq!(lab.shows(name), kind, "{name}");
        assert_eq!(lab.drawn(&format!("<img src=\"{name}\">")), format!("<img src=\"{}\">", address(kind, &bytes)), "{name}");
    }
}

#[test]
fn a_picture_is_filled_in_where_a_page_draws_it_and_nowhere_else() {
    let lab = lab("places");
    lab.beside("shots/a.png", &png(9));
    let there = lab.has("elsewhere.png", &png(3));
    let (near, far) = (address("image/png", &png(9)), address("image/png", &png(3)));
    let far_path = there.to_str().unwrap();
    for (page, wanted) in [
        (r#"<!-- "shots/a.png" --><img alt="shots/a.png" src="shots/a.png">"#, r#"<!-- "shots/a.png" --><img alt="shots/a.png" src="NEAR">"#),
        (r#"<div style="background:url('FAR')"></div><p>"shots/a.png"</p>"#, r#"<div style="background:url('NEAR2')"></div><p>"shots/a.png"</p>"#),
        ("<script>const all = ['shots/a.png', 'FAR']</script><title><img src=shots/a.png></title>", "<script>const all = ['shots/a.png', 'FAR']</script><title><img src=shots/a.png></title>"),
        ("<IMG SRC=FAR><video poster = shots/a.png>", "<IMG SRC=NEAR2><video poster = NEAR>"),
        ("<svg><image xlink:href='shots/a.png'/><image href='./shots/a.png'/></svg>", "<svg><image xlink:href='NEAR'/><image href='NEAR'/></svg>"),
        ("<style>/* url(shots/a.png) */ a{b:url( shots/a.png )} c{d:URL('FAR') no-repeat, url(x.woff2)}</style>", "<style>/* url(shots/a.png) */ a{b:url( NEAR )} c{d:URL('NEAR2') no-repeat, url(x.woff2)}</style>"),
        ("<b style=\"background: url(&quot;shots/a.png&quot;)\">", "<b style=\"background: url(&quot;NEAR&quot;)\">"),
        // Several sizes of one, and one from elsewhere.
        (r#"<img srcset="shots/a.png?w=400 1x, FAR#top 2x, https://example.com/c.png 3x,shots/a.png">"#, r#"<img srcset="NEAR 1x, NEAR2 2x, https://example.com/c.png 3x,NEAR">"#),
        // Where one may go is not what one sees.
        (r#"<a href="shots/a.png">a</a><link rel="icon" href="shots/a.png"><use href="shots/a.svg#b">"#, r#"<a href="shots/a.png">a</a><link rel="icon" href="shots/a.png"><use href="shots/a.svg#b">"#),
        // Left open, nothing is a tag.
        ("<p><img src=\"shots/a.png", "<p><img src=\"shots/a.png"),
    ] {
        let (page, wanted) = (page.replace("FAR", far_path), wanted.replace("NEAR2", &far).replace("NEAR", &near).replace("FAR", far_path));
        assert_eq!(lab.drawn(&page), wanted, "{page}");
    }
}

#[test]
fn a_path_is_read_as_the_page_means_it() {
    let lab = lab("paths");
    for name in ["shots/a.png", "b.png", ".hidden.png", "C#/plot.png", "R&D/ğün 1.png", "100%.png", "two%20words.png"] {
        lab.beside(name, &png(0));
    }
    for name in ["home/pictures/p q.png", "home/.kept/secret.png", "outside.png"] {
        lab.has(name, &png(0));
    }
    let at = |name: &str| lab.root.join(name).to_str().unwrap().to_owned();
    let own = lab.folder.to_str().unwrap();
    for path in [
        "b.png".to_owned(), "./b.png".into(), " b.png?v=1 ".into(), "b.png#top".into(), "C#/plot.png?v=1".into(), format!("{own}/C#/plot.png#top#detail"),
        "R&amp;D/ğün 1.png".into(), "R%26D/%C4%9F%C3%BCn%201.png".into(), "100%.png".into(), "two%20words.png".into(),
        at("home/pictures/p q.png"), format!("file://{}", at("home/pictures/p%20q.png")), format!("FILE://localhost{}", at("home/pictures/p q.png")), "~/pictures/p q.png".into(),
        // Hidden is what leads to the conversation's own folder, for all others.
        format!("{own}/b.png"),
    ] {
        assert_eq!(lab.shows(&path), "image/png", "{path}");
    }
    for path in ["gone.png", "missing.png?/../.hidden.png", "missing.png#/../.hidden.png", "C:/orbit/a.png", r"C:\orbit\a.png", "~/gone.png", "/nowhere/a.png", "b.png/a.png"] {
        assert_eq!(lab.shows(path), MISSING, "{path}");
    }
    // Hidden ones, those of another computer: named, and not shown.
    std::os::unix::fs::symlink(lab.root.join("home/.kept/secret.png"), lab.folder.join("shown.png")).unwrap();
    for path in [at("home/.kept/secret.png"), "~/.kept/secret.png".into(), "shown.png".into(), "/net/orbit/a.png".into(), "/Network/orbit/a.png".into(), "file://orbit/share/a.png".into(), "file:////orbit/share/a.png".into()] {
        assert_eq!(lab.shows(&path), UNSHOWN, "{path}");
    }
    // No picture's path on this computer: it stays as it is.
    for path in ["#icon.svg", "../outside.png?v=1", ".hidden.png?v=1", "shots/.a.png", "shots//a.png", "//orbit.example/a.png", "https://orbit.example/a.png", "b.txt", "png", "", "data:image/png;base64,AAAA", &format!("{own}/../claude-a/b.png"), &format!("{}.png", "a".repeat(LONG))] {
        assert_eq!(lab.shows(path), "", "{path}");
    }
}

#[test]
fn a_page_holds_so_many_pictures_and_no_more() {
    let lab = lab("many");
    let large = |name: &str, size: u64| std::fs::File::options().write(true).open(lab.beside(name, &png(0))).unwrap().set_len(size).unwrap();
    large("most.png", EACH);
    large("more.png", EACH + 1);
    assert_eq!((lab.shows("most.png").as_str(), lab.shows("more.png").as_str()), ("image/png", LARGE));
    // Each counts as often as it stands there.
    let shown = |page: &str| lab.drawn(page).matches("data:image/png").count();
    assert_eq!((shown(&"<img src=most.png>".repeat(2)), shown(&"<img src=most.png>".repeat(3))), (2, 0));
    let each: String = (0..MOST + 3).map(|n| (n, lab.beside(&format!("{n}.png"), &png(n)))).map(|(n, _)| format!("<img src={n}.png>")).collect();
    assert_eq!(shown(&each), MOST);
    assert_eq!(lab.drawn(&each).matches("data:image/svg").count(), 3);
    // In more places than that their paths stay.
    let page = "<img src=1.png>".repeat(PLACES + 5);
    assert_eq!((shown(&page), lab.drawn(&page).matches("src=1.png").count()), (PLACES, 5));
}

#[test]
fn a_change_of_a_picture_is_another_mark() {
    let lab = lab("marks");
    let mark = || Pictures::of("<img src=a.png><img src=/orbit/b.png>", &lab.folder, None).mark();
    let gone = mark();
    let path = lab.beside("a.png", &png(1));
    let there = mark();
    assert_eq!(there, mark());
    lab.beside("a.png", &png(2));
    let longer = mark();
    std::fs::File::options().write(true).open(&path).unwrap().set_modified(std::time::SystemTime::UNIX_EPOCH).unwrap();
    let all = [gone, there, longer, mark()];
    assert!((0..4).all(|n| !all[..n].contains(&all[n])), "{all:?}");
}

#[test]
fn a_frame_in_its_place_says_which_picture_is_not_shown() {
    let named = |said: &str| {
        let drawing = crate::resume::base64(stand_in(said, MISSING).strip_prefix("data:image/svg+xml;base64,").unwrap().as_bytes()).unwrap();
        assert!(is_drawing(&drawing));
        let text = String::from_utf8(drawing).unwrap();
        text.rsplit_once("\">").unwrap().1.split_once("</text>").unwrap().0.to_owned()
    };
    for (said, wanted) in [("/orbit/shots/latency.png?v=2", "latency.png"), ("a&b<c>.png", "a&amp;b&lt;c&gt;.png"), (r"C:\orbit\a.png", "a.png"), (&format!("/orbit/{}ğ🌙.png", "a".repeat(40)), "aaaaaaaaaaaaaaaaaa…aaaaaaaaaaaağ🌙.png")] {
        assert_eq!(named(said), wanted, "{said}");
    }
}
