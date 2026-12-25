//! Pictures of the one yes that sets up the agents of every computer,
//! wherever it is offered and in every state, dark and light, wide and
//! narrow, each with what the seam says of it beside it. Made by hand on
//! Linux, to be looked at.
use super::setting_up::{Computers, Has, SET_UP_YOUR_AGENTS, foot_says, row_says};
use super::versions::open_page;
use super::*;
use std::time::Duration;

const SIZES: [&str; 3] = ["1280 800", "760 760", "480 760"];

/// Where they go, and which are asked for: all, or those whose name has one
/// of the words of `SETUP_ONLY`.
struct Pictures {
    folder: std::path::PathBuf,
    only: Option<String>,
}

impl Pictures {
    fn new() -> Self {
        let folder = std::path::PathBuf::from(std::env::var_os("SETUP_PICTURES").expect("SETUP_PICTURES"));
        std::fs::create_dir_all(&folder).unwrap();
        Self { folder, only: std::env::var("SETUP_ONLY").ok() }
    }

    fn take(&self, app: &mut App, name: &str) {
        if self.only.as_ref().is_some_and(|only| !only.split(',').any(|word| name.contains(word))) {
            return;
        }
        for size in SIZES {
            app.ask(&format!("resize {size}"));
            std::thread::sleep(Duration::from_millis(350));
            // A narrow window has the list over what is in front.
            if name.starts_with("side-") && size.starts_with("480") {
                app.click("button sidebar");
                std::thread::sleep(Duration::from_millis(350));
            }
            for theme in ["dark", "light"] {
                app.ask(&format!("appearance {theme}"));
                std::thread::sleep(Duration::from_millis(350));
                app.ask(&format!("theme {theme}"));
                std::thread::sleep(Duration::from_millis(250));
                let name = format!("{name}-{}-{theme}", size.split(' ').next().unwrap());
                app.ask(&format!("frame {}", self.folder.join(format!("{name}.png")).display()));
                std::fs::write(self.folder.join(format!("{name}.txt")), app.scene()).unwrap();
            }
        }
        app.ask(&format!("resize {}", SIZES[0]));
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn many_projects(host: &Client) {
    for name in ["Atlas", "Beacon", "Cinder", "Delta", "Ember", "Fable", "Garnet", "Harbor"] {
        terminal_in(host, name, "Shell");
    }
}

/// The line in the Sidebar, the card with a computer that is away and one
/// with an earlier Moonship, and how it goes with one that fails.
#[test]
#[ignore = "takes pictures: SETUP_PICTURES=FOLDER cargo test --test bridges -- --ignored setting_up_pictures"]
fn pictures_of_the_line_and_the_card() {
    let pictures = Pictures::new();
    let lab = Computers::new(&[("barn", Has::Earlier("0.42")), ("shed", Has::This), ("studio", Has::This)]);
    lab.away("studio", true);
    many_projects(&lab.here);
    let mut app = lab.window();
    until(|| app.scene().contains("\nbutton others-away "));
    app.click("button others-away");
    foot_says(&mut app, "Set Up Agents on 2 Computers");
    pictures.take(&mut app, "side-1-line");
    app.click("button others");
    row_says(&mut app, "shed", |row| row == "on | shed | Claude Code, Codex");
    pictures.take(&mut app, "card-1-asks");
    app.click("setup details");
    std::thread::sleep(Duration::from_millis(400));
    pictures.take(&mut app, "card-2-details");
    app.click("setup details");
    std::fs::write(lab.there("shed").0.join(".claude/settings.json"), "{ not json").unwrap();
    std::fs::write(lab.there("barn").0.join("holds"), "").unwrap();
    app.click("setup go");
    row_says(&mut app, "barn", |row| row.contains("Installing…"));
    row_says(&mut app, "shed", |row| row.starts_with("failed | "));
    pictures.take(&mut app, "card-3-goes");
    std::fs::remove_file(lab.there("barn").0.join("holds")).unwrap();
    row_says(&mut app, "barn", |row| row.starts_with("done | "));
    pictures.take(&mut app, "card-4-failed");
}

/// One computer alone, and eight of them.
#[test]
#[ignore = "takes pictures: SETUP_PICTURES=FOLDER cargo test --test bridges -- --ignored setting_up_pictures"]
fn pictures_of_one_computer_and_of_eight() {
    let pictures = Pictures::new();
    let lab = Computers::new(&[]);
    let mut app = lab.window();
    foot_says(&mut app, "Set Up Your Agents");
    pictures.take(&mut app, "side-2-alone");
    app.click("button others");
    see(&mut app, "\nsetup card ");
    pictures.take(&mut app, "card-5-alone");
    app.click("setup go");
    until(|| !app.scene().contains("\nsetup card "));
    app.ask(&format!("command {SET_UP_YOUR_AGENTS}"));
    see(&mut app, "\nsetup card ");
    pictures.take(&mut app, "card-6-all-set");
    drop(app);
    let names = ["attic", "barn", "box", "loft", "mill", "shed", "the-workshop-over-the-old-garage"].map(|name| (name, Has::This));
    let lab = Computers::new(&names);
    let mut app = lab.window();
    foot_says(&mut app, "Set Up Agents on 8 Computers");
    app.click("button others");
    row_says(&mut app, "mill", |row| row == "on | mill | Claude Code, Codex");
    pictures.take(&mut app, "card-7-eight");
}

/// Settings › Agents: the line under the list, and the row of a profile in
/// each of its states.
#[test]
#[ignore = "takes pictures: SETUP_PICTURES=FOLDER cargo test --test bridges -- --ignored setting_up_pictures"]
fn pictures_of_the_agents_page() {
    let pictures = Pictures::new();
    let lab = Computers::new(&[("studio", Has::This)]);
    let mut app = lab.window();
    open_page(&mut app);
    see(&mut app, "\nagents-not-set-up | ");
    app.click("agents-account local.claude@work");
    see(&mut app, "\nbutton agents-set-up ");
    pictures.take(&mut app, "page-1-never");
    lab.here.ok(&["skill", "setup"]);
    until(|| !app.scene().contains("\nagents-not-set-up | "));
    pictures.take(&mut app, "page-2-set");
    let skill = lab.here.0.join(".claude-work/skills/moonship/SKILL.md");
    let text = std::fs::read_to_string(&skill).unwrap();
    std::fs::write(&skill, text + "\nAlways answer in rhyme.\n").unwrap();
    lab.here.ok(&["skill", "setup"]);
    see(&mut app, "\nbutton agents-set-up-keep ");
    pictures.take(&mut app, "page-3-changed");
    std::fs::remove_file(&skill).unwrap();
    app.click("button agents-set-up-keep local.claude@work");
    see(&mut app, "was taken away.");
    pictures.take(&mut app, "page-4-gone");
    app.click("agents-account local.codex");
    see(&mut app, "\nbutton agents-set-up-approve ");
    pictures.take(&mut app, "page-5-codex");
}
