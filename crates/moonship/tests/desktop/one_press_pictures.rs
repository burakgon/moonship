//! Pictures of Moonship on the other computers brought up to date with one
//! press, wherever that is offered and in every state, dark and light, wide
//! and narrow, each with what the seam says of it beside it. Made by hand on
//! Linux, to be looked at.
use super::agents_updates::{all_offered, hold};
use super::computers_card::says;
use super::one_press::{Several, tells};
use super::placing::{program, reaches, window};
use super::versions::{codex, guarded, open_page};
use super::*;
use std::time::Duration;

const SIZES: [&str; 3] = ["1280 800", "760 760", "480 760"];

/// Where they go, and which are asked for: all, or those whose name has one
/// of the words of `PRESS_ONLY`.
struct Pictures {
    folder: std::path::PathBuf,
    only: Option<String>,
}

impl Pictures {
    fn new() -> Self {
        let folder = std::path::PathBuf::from(std::env::var_os("PRESS_PICTURES").expect("PRESS_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, only: std::env::var("PRESS_ONLY").ok() }
    }

    fn take(&self, app: &mut App, name: &str) {
        if self.only.as_ref().is_some_and(|only| !only.split(',').any(|word| name.contains(word))) {
            return;
        }
        for size in SIZES {
            app.ask(&format!("resize {size}"));
            std::thread::sleep(Duration::from_millis(300));
            // A narrow window has the list over what is in front.
            if name.starts_with("side-") && size.starts_with("480") {
                app.click("button sidebar");
                std::thread::sleep(Duration::from_millis(300));
            }
            for theme in ["dark", "light"] {
                app.ask(&format!("appearance {theme}"));
                std::thread::sleep(Duration::from_millis(350));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(Duration::from_millis(200));
                let name = format!("{name}-{}-{theme}", size.split(' ').next().unwrap());
                app.ask(&format!("frame {}", self.folder.join(format!("{name}.png")).display()));
                std::fs::write(self.folder.join(format!("{name}.txt")), app.scene()).unwrap();
            }
        }
        app.ask(&format!("resize {}", SIZES[0]));
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// Projects enough here to fill the list, each with a workspace at work.
fn many_projects(host: &Client) {
    for name in ["Atlas", "Beacon", "Cinder", "Delta", "Ember", "Fable", "Garnet", "Harbor", "Indigo", "Juniper", "Kestrel", "Lantern"] {
        terminal_in(host, name, "Shell");
    }
}

/// The list of computers: what one press does from its head to its end, with
/// one that was refused; and the Sidebar's line beside it.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_one_press_over_the_list() {
    let pictures = Pictures::new();
    let lab = Several::behind(&["attic", "barn", "box", "loft", "studio"]);
    let full = lab.there("box").0.join("bin/gzip");
    program(&full, "head -c 10\necho gzip: write error: No space left on device >&2\nexit 1");
    lab.here.ok(&["bridge", "add", "garage", "ada@garage"]);
    let names = ["attic", "barn", "box", "loft", "studio"];
    names.iter().for_each(|name| lab.has(name, "holds", true));
    let mut app = window(&lab.here);
    app.ask("resize 1280 800");
    app.ask("computers");
    says(&mut app, "computers-update-all", "Update 5 Computers");
    tells(&mut app, &format!("Update 5 Computers · {}", env!("CARGO_PKG_VERSION")));
    pictures.take(&mut app, "list-offer");
    app.click("computers-update-all");
    until(|| app.scene().matches("Installing… ").count() == 4);
    pictures.take(&mut app, "list-goes");
    lab.has("box", "holds", false);
    lab.has("attic", "holds", false);
    until(|| app.scene().matches("Installing… ").count() == 3);
    pictures.take(&mut app, "list-refused");
    ["barn", "loft", "studio"].iter().for_each(|name| lab.has(name, "holds", false));
    tells(&mut app, "box was not updated");
    pictures.take(&mut app, "list-end");
}

/// The Sidebar's line in each of its states, over a list that is full and
/// with what is new in this version under it.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_the_line_in_the_sidebar() {
    let pictures = Pictures::new();
    let lab = Several::behind(&["attic", "studio"]);
    many_projects(&lab.here);
    ["attic", "studio"].iter().for_each(|name| lab.has(name, "holds", true));
    let version = env!("CARGO_PKG_VERSION");
    // Somebody who has not read yet what is new in this one.
    std::fs::write(lab.here.0.join("state/release-read"), "0.1.0").unwrap();
    let mut app = window(&lab.here);
    app.ask("resize 1280 800");
    tells(&mut app, &format!("Update 2 Computers · {version}"));
    assert!(app.scene().contains(&format!("What’s new in {version}")), "{}", app.scene());
    pictures.take(&mut app, "side-offer");
    app.click("button others");
    tells(&mut app, "Updating 1 of 2 computers…");
    pictures.take(&mut app, "side-goes");
    lab.has("attic", "holds", false);
    tells(&mut app, "Updating 2 of 2 computers…");
    lab.has("studio", "cut", true);
    lab.has("studio", "holds", false);
    tells(&mut app, "studio was not updated");
    pictures.take(&mut app, "side-refused");
}

/// One with a long name, beside the line that tells what is new here.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_one_with_a_long_name() {
    let pictures = Pictures::new();
    let lab = Several::behind(&["the-workshop-over-the-old-garage"]);
    let mut app = window(&lab.here);
    app.ask("resize 1280 800");
    tells(&mut app, &format!("Update the-workshop-over-the-old-garage · {}", env!("CARGO_PKG_VERSION")));
    pictures.take(&mut app, "long-offer");
    app.ask("computers");
    says(&mut app, "computers-row the-workshop-over-the-old-garage", "Online · Moonship 0.5.0");
    pictures.take(&mut app, "long-list");
}

/// The Agents page where older ones are left out, while one of them is
/// updated from there, and after it was not.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_the_agents_page_that_leads_there() {
    let pictures = Pictures::new();
    let lab = Several::earlier(&["attic", "studio"], "0.42");
    for home in [&lab.here, lab.there("attic"), lab.there("studio")] {
        codex(&home.0, "0.178.0", "0.179.0");
    }
    // The one of here goes on meanwhile.
    hold(&lab.here, "codex");
    let mut app = App::launch(guarded(&mut reaches(&lab.here, &["app", "--control"])));
    app.ask("resize 1280 800");
    see(&mut app, "\npane ");
    open_page(&mut app);
    all_offered(&mut app, "Update 1 Agent");
    app.click("button agents-update-all local");
    see(&mut app, " have an older Moonship and are left out.\n");
    pictures.take(&mut app, "agents-left");
    ["attic", "studio"].iter().for_each(|name| lab.has(name, "holds", true));
    app.click("button agents-update-moonship attic,studio");
    see(&mut app, " · Installing… ");
    pictures.take(&mut app, "agents-goes");
    lab.has("attic", "holds", false);
    lab.has("studio", "cut", true);
    lab.has("studio", "holds", false);
    see(&mut app, "Try Again");
    pictures.take(&mut app, "agents-refused");
}

/// The command in Search.
#[test]
#[ignore = "pictures, by hand"]
fn pictures_of_the_command_in_search() {
    let pictures = Pictures::new();
    let lab = Several::behind(&["attic", "studio"]);
    let mut app = window(&lab.here);
    app.ask("resize 1280 800");
    tells(&mut app, &format!("Update 2 Computers · {}", env!("CARGO_PKG_VERSION")));
    app.ask("command 57");
    app.ask("commit update");
    std::thread::sleep(Duration::from_millis(400));
    pictures.take(&mut app, "search");
}
