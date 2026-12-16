//! What calls the user shows what it is about, whatever is in front.
use super::*;

#[test]
fn a_click_on_a_notification_shows_its_terminal_whatever_is_in_front() {
    let host = Client::new();
    let mut app = with_a_draft(&host);
    for cover in ["the file", "review-changes", "settings", "computers", "go-to-terminal", "command 44", "command 57", "command 80"] {
        if cover != "the file" {
            app.ask(cover);
        }
        let shown = match cover {
            "the file" => "files-lines ",
            "review-changes" => "change refresh ",
            "settings" => "setting card ",
            "computers" => "computers card ",
            "command 44" => "rename card ",
            "command 80" => "notes installed ",
            _ => "picker card ",
        };
        see(&mut app, shown);
        app.ask("notify-click 2");
        see(&mut app, "\npane 2 ");
        let scene = app.scene();
        assert!(!scene.contains(shown) && !scene.contains("files-lines "), "{cover} still covers it: {scene}");
        app.ask("commit .");
        // Back to where it was, for the next one.
        app.click("tab 1");
        see(&mut app, "\npane 1 ");
        app.click("file-tab notes.txt");
        see(&mut app, "files-lines 1 1 2 true");
    }
    until(|| host.ok(&["read", "2"]).trim() == "........");
    assert!(host.ok(&["read", "1"]).trim().is_empty());
    keeps_the_draft(&host, &mut app);
}
