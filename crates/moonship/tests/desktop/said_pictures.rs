//! Pictures of talking and of what is read aloud, in every theme, with what
//! the seam says of each beside it. Made by hand, on a Mac as on Linux, to be
//! looked at: `SAID_PICTURES` is their folder, `SAID_ONLY` which of them.
use super::new_work_pictures::Pictures;
use super::said::hears;
use super::send_key::set;
use super::shipping::{git_in, repository, shell_in};
use super::talking::play_in;
use super::*;

const LONG: &str = "Say on the map how old each reading of the weather is";

/// A chat of a project with an answer that has something of everything.
fn answered(host: &Client, folder: &str, named: &str) -> String {
    let answer = [
        "## Önbellek",
        "İstek sınırı artık **dakikada 60**. Yanıtlar `src/onbellek.rs:42` içinde tutuluyor, bir dakikadan eskiyse yenisi isteniyor; ayrıntılar [notlarda](https://example.com/notlar).",
        "- Testler geçiyor\\n- Günlükte uyarı kalmadı",
        "| Şehir | Süre |\\n| --- | --- |\\n| Ankara | 40 ms |\\n| İzmir | 52 ms |",
        "```rust\\nfn taze(&self) -> bool {\\n    self.yas() < DAKIKA\\n}\\n```",
        "Haritadaki sıcaklıkların rengi değişmedi. Şimdi birleştirebilirsin; istersen önce bir de İzmir için denerim.",
    ]
    .join("\\n\\n");
    let path = host.0.join(folder);
    std::fs::create_dir_all(&path).unwrap();
    let script = format!(
        r#"{{"agent":"claude","name":"Claude Code"}}
{{"after":0,"state":{{"can":["stop","queue","steer","compact","clear"],"form":"chat"}}}}
{{"after":0,"set":[{{"id":"u1","kind":"user","text":"Sınırı aşmayalım diye yanıtları sakla","files":[],"state":"sent"}},{{"id":"t1","kind":"turn","began":-80000,"ms":72000,"end":"done","files":2,"add":42,"del":7}},{{"id":"a1","kind":"text","turn":"t1","text":"{answer}"}}]}}
"#
    );
    let id = play_in(host, &path, &script);
    host.ok(&["rename", &id, named]);
    id
}

/// The window, with a stand-in for its microphone and a voice that is at each
/// word for as long as `voice` says.
fn window(host: &Client, voice: &str) -> App {
    set(host, "voice-hears = apple\nvoice-language = tr-TR\nvoice-words = GitHub, Claude Code\nvoice-words = Moonship = mun şip, moon ship\nvoice-microphone = Desk\nvoice-microphone = Camera\n");
    hears(host, "microphones Desk | Headset\n0 level 0.2 0.5 0.8 0.6 0.3\n0 partial İzmir için de dene\n");
    let path = format!("{}:/usr/bin:/bin", host.0.display());
    let mut app = App::launch(host.command(&["app", "--control"]).env("PATH", path).env("MOONSHIP_VOICE_SCRIPT", host.0.join("voice.txt")).env("MOONSHIP_ALOUD", voice));
    app.ask("resize 1280 820");
    app.ask("focus in");
    app
}

/// Reads until the block that begins so is lit, and pauses there.
fn reads_to(app: &mut App, block: &str, word: &str) {
    until(|| app.scene().lines().any(|line| line.starts_with("talk-read ") && line.contains(&format!(" | {block}")) && line.contains(word)));
    app.click("talk-dock aloud-pause");
    see(app, " aloud | Paused | ");
}

fn goes_on(app: &mut App) {
    app.click("talk-dock aloud-pause");
    see(app, " aloud | Reading aloud | ");
}

#[test]
#[ignore = "Makes the pictures of what is read aloud, to be looked at"]
fn pictures_of_what_is_read_aloud() {
    let pictures = Pictures::asked("SAID");
    let host = Client::new();
    let id = answered(&host, "hava-durumu", "Önbellek");
    answered(&host, "Atlas", LONG);
    let mut app = window(&host, "350");
    until(|| app.row("local.Atlas").is_some());
    app.back_to("local.hava-durumu");
    see(&mut app, "\ntalk-text a1 ");
    app.menu_of("talk-text a1");
    pictures.take(&mut app, "read-0-menu");
    app.choose("Read Aloud");
    reads_to(&mut app, "İstek", " dakikada");
    pictures.take(&mut app, "read-1-word");
    goes_on(&mut app);
    pictures.take(&mut app, "read-2-reads");
    reads_to(&mut app, "| Ankara", "");
    pictures.take(&mut app, "read-3-row");
    goes_on(&mut app);
    reads_to(&mut app, "fn taze", "");
    pictures.take(&mut app, "read-4-code");
    app.click("talk-dock aloud-speed");
    until(|| !app.menu().is_empty());
    pictures.take(&mut app, "read-5-speed");
    app.choose("1.25×");
    app.ask("resize 760 420");
    let feed = rect_of(&app.scene(), &format!("talk-feed {id} "));
    app.ask(&format!("wheel {} {} 20000", feed[0] + feed[2] / 2, feed[1] + feed[3] / 2));
    see(&mut app, "Go to Current Line");
    pictures.take(&mut app, "read-6-away-narrow");
    app.ask("resize 1280 820");
    app.back_to("local.Atlas");
    see(&mut app, "\naloud-sign there ");
    pictures.take(&mut app, "read-7-sign");
    app.click("aloud-sign stop");
    see(&mut app, "\ntalk-text a1 ");
    app.ask("command 391");
    see(&mut app, "\ntalk-read ");
    app.back_to("local.hava-durumu");
    see(&mut app, "\naloud-sign there ");
    pictures.take(&mut app, "read-8-sign-long");
    app.ask("resize 760 600");
    pictures.take(&mut app, "read-9-sign-narrow");
    app.ask("resize 1280 820");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    pictures.take(&mut app, "read-10-sign-settings");
}

#[test]
#[ignore = "Makes the pictures of talking wherever one writes, to be looked at"]
fn pictures_of_talking_elsewhere() {
    let pictures = Pictures::asked("SAID");
    let host = Client::new();
    let folder = repository(&host, "Orbit");
    git_in(&folder, &host.0, &["switch", "-q", "-c", "topic"]);
    std::fs::write(folder.join("README.md"), "two\n").unwrap();
    git_in(&folder, &host.0, &["add", "README.md"]);
    shell_in(&host, &folder);
    answered(&host, "hava-durumu", LONG);
    let mut app = window(&host, "350");
    let talks = |app: &mut App| {
        app.ask("command 390");
        until(|| app.scene().lines().any(|line| line.starts_with("voice listening ") && line.contains("İzmir için de dene")));
    };
    let ends = |app: &mut App| {
        send_key(app, 0x35, 0);
        see(app, "\nvoice idle ");
    };
    until(|| app.row("local.hava-durumu").is_some());
    app.back_to("local.Orbit");
    see(&mut app, "\nship message ");
    app.click("ship message");
    app.ask("commit Draw less,");
    talks(&mut app);
    pictures.take(&mut app, "said-1-commit");
    ends(&mut app);
    app.back_to("local.hava-durumu");
    see(&mut app, "\ntalk-composer ");
    app.ask("command 8");
    see(&mut app, "\nfind bar ");
    talks(&mut app);
    pictures.take(&mut app, "said-2-find");
    ends(&mut app);
    send_key(&mut app, 0x35, 0);
    until(|| !app.scene().contains("\nfind bar "));
    talks(&mut app);
    pictures.take(&mut app, "said-3-chat");
    app.back_to("local.Orbit");
    see(&mut app, "\nvoice-sign ");
    pictures.take(&mut app, "said-4-sign");
    app.ask("resize 760 600");
    pictures.take(&mut app, "said-5-sign-narrow");
    app.ask("resize 1280 820");
    app.ask("command 1");
    see(&mut app, "\nsetting card ");
    pictures.take(&mut app, "said-6-sign-settings");
    app.click("voice-done done");
    see(&mut app, "\nvoice idle ");
    until(|| app.answer("settings voice").starts_with("ok"));
    pictures.take(&mut app, "said-7-settings");
    app.menu_from("setting voice-microphone");
    pictures.take(&mut app, "said-8-microphones");
    send_key(&mut app, 0x35, 0);
    see(&mut app, "\nsetting voice-advanced ");
    app.click("setting voice-advanced");
    until(|| {
        app.ask("wheel 700 400 -40");
        app.scene().contains("\nsetting voice-words ")
    });
    app.click("setting voice-words");
    see(&mut app, "\nfield voice-words ");
    pictures.take(&mut app, "said-9-words");
}
