//! Pictures of a window that has not got what it is a window of: what it says
//! of its Core, of the folder they meet in, of the tabs that were open and of
//! the list of projects. Made by hand, to be looked at.
use super::front::{Front, REFUSED, Rule, list, restore};
use super::*;

/// Into the folder that `WINDOW_PICTURES` names.
fn picture(app: &mut AppWindow, name: &str) {
    let folder = PathBuf::from(std::env::var_os("WINDOW_PICTURES").expect("WINDOW_PICTURES"));
    fs::create_dir_all(&folder).unwrap();
    assert_eq!(app.ask(&format!("frame {}", folder.join(format!("window-{name}.png")).display())), "ok");
}

/// In dark and in light.
fn take(app: &mut AppWindow, name: &str) {
    for theme in ["dark", "light"] {
        // The look of the computer comes back a moment later and chooses its
        // own theme: the theme is chosen after it.
        app.ask(&format!("appearance {theme}"));
        std::thread::sleep(Duration::from_millis(500));
        app.ask(&format!("theme {theme}"));
        std::thread::sleep(Duration::from_millis(300));
        picture(app, &format!("{name}-{theme}"));
    }
}

/// Two projects, each with a shell in which something was done.
fn furnished() -> (Moonship, [String; 2]) {
    let ms = Moonship::new();
    let shells = [("Atlas", "make check\\nall 214 tests passed"), ("Orbit", "git status\\nOn branch main\\nnothing to commit, working tree clean")].map(|(name, says)| {
        let folder = ms.dir.join(name);
        fs::create_dir(&folder).unwrap();
        ms.ok(&["projects", "add", folder.to_str().unwrap()]);
        let out = ms.command(&["open", "--", "sh", "-c", &format!("printf '$ {says}\\n$ '; exec cat")]).current_dir(&folder).output().unwrap();
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    });
    (ms, shells)
}

/// Until the details are offered.
fn lasts(app: &mut AppWindow) {
    assert!(comes(|| described_text(app).contains("\nbutton copy-details ")), "{}", described_text(app));
}

#[test]
#[ignore = "takes pictures: WINDOW_PICTURES=FOLDER cargo test --test e2e -- --ignored window::pictures"]
fn of_an_open_window() {
    let (ms, shells) = furnished();
    let mut app = AppWindow::open_app(&ms);
    app.ask("resize 1280 800");
    app.describe_until(|d| shells.iter().any(|id| d.find("pane", id).is_some()));
    app.hears_of_all();
    take(&mut app, "ordinary");
    let core = ms.core_pid();
    kill(&core, "-STOP");
    app.ask("paste ls");
    says(&mut app, SILENT);
    lasts(&mut app);
    take(&mut app, "silent");
    app.ask("command 81");
    take(&mut app, "silent-new-work");
    app.ask(ESCAPE);
    kill(&core, "-CONT");
    says(&mut app, "");
    take(&mut app, "ordinary-again");
    let broken = Broken::new(&ms);
    says(&mut app, ENDS);
    take(&mut app, "ends");
    broken.mended();
    says(&mut app, "");
    let run = ms.dir.join("run");
    mode(&run, 0o777);
    kill(&ms.core_pid(), "-9");
    assert!(comes(|| said(&mut app).contains("other users can write in it")), "{}", described_text(&mut app));
    take(&mut app, "folder");
    lasts(&mut app);
    app.ask("resize 760 560");
    take(&mut app, "folder-narrow");
    mode(&run, 0o700);
}

#[test]
#[ignore = "takes pictures: WINDOW_PICTURES=FOLDER cargo test --test e2e -- --ignored window::pictures"]
fn of_a_start() {
    let (ms, _) = furnished();
    // As it is as a rule, at the first thing that can be seen of it.
    ms.reboot();
    let mut first = AppWindow::open_app(&ms);
    picture(&mut first, "start-first");
    drop(first);
    let core = ms.core_pid();
    kill(&core, "-STOP");
    let mut app = opens(&mut super::app(&ms));
    app.ask("resize 1280 800");
    says(&mut app, SILENT);
    lasts(&mut app);
    take(&mut app, "start-silent");
    kill(&core, "-CONT");
    drop(app);
    let front = Front::new(&ms, Rule::Holds(restore));
    let mut app = opens(&mut front.app(&ms));
    app.ask("resize 1280 800");
    says(&mut app, "Bringing your tabs back…");
    take(&mut app, "start-bringing");
    front.is(Rule::Answers(restore, REFUSED, "the list of them cannot be written: Read-only file system.".into()));
    assert!(comes(|| said(&mut app).starts_with("Your tabs are not back yet")), "{}", described_text(&mut app));
    take(&mut app, "start-refused");
    front.is(Rule::Passes);
}

#[test]
#[ignore = "takes pictures: WINDOW_PICTURES=FOLDER cargo test --test e2e -- --ignored window::pictures"]
fn of_a_list_that_does_not_come() {
    let (ms, [id, _]) = furnished();
    let why = "Moonship cannot read its list of projects, restore.projects: Permission denied.";
    let front = Front::new(&ms, Rule::Answers(list, REFUSED, why.into()));
    let mut app = opens(&mut front.app(&ms));
    app.ask("resize 1280 800");
    let unread = |app: &mut AppWindow| assert!(comes(|| described_text(app).contains("\nlist-unread local ")), "{}", described_text(app));
    unread(&mut app);
    take(&mut app, "list");
    front.is(Rule::Passes);
    assert!(comes(|| described_text(&mut app).contains("\nheading local.Orbit ")), "{}", described_text(&mut app));
    take(&mut app, "list-there");
    front.is(Rule::Answers(list, REFUSED, why.into()));
    ms.ok(&["rename", &id, "Notes"]);
    let other = ms.dir.join("Studio");
    fs::create_dir(&other).unwrap();
    ms.ok(&["projects", "add", other.to_str().unwrap()]);
    unread(&mut app);
    take(&mut app, "list-stays");
}
