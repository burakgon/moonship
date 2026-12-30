//! The strip: the tabs of the workspace in front, what opens another, and
//! where a tab goes when it is dragged.
use super::*;

/// The tabs from the left, each by its first Terminal.
fn strip(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    let mut seen = Vec::new();
    let mut ids = Vec::new();
    for line in scene.lines().filter_map(|line| line.strip_prefix("tab ")) {
        let words: Vec<_> = line.split(' ').collect();
        if !seen.contains(&words[1..5].join(" ")) {
            seen.push(words[1..5].join(" "));
            ids.push(words[0].to_owned());
        }
    }
    ids
}

/// The Terminals the Main area shows.
fn panes(app: &mut App) -> Vec<String> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("pane ")).map(|line| line.split(' ').next().unwrap().to_owned()).collect()
}

fn drag(app: &mut App, from: (i32, i32), to: (i32, i32)) {
    app.ask(&format!("mouse down 0 {} {}", from.0, from.1));
    for step in 1..=4 {
        let at = |a: i32, b: i32| a + (b - a) * step / 4;
        app.ask(&format!("mouse drag 0 {} {}", at(from.0, to.0), at(from.1, to.1)));
    }
}

fn let_go(app: &mut App, at: (i32, i32)) {
    app.ask(&format!("mouse up 0 {} {}", at.0, at.1));
}

/// Where in a Pane a drop joins it on its right.
fn right_half(app: &mut App, id: &str) -> (i32, i32) {
    let [x, y, w, h] = rect_of(&app.scene(), &format!("pane {id} "));
    (x + w - 20, y + h / 2)
}

/// Three Terminals in one project and one in another, the first in front.
fn four(host: &Client) -> App {
    for title in ["Editor", "Server", "Checks"] {
        terminal_in(host, "Orbit", title);
    }
    terminal_in(host, "Atlas", "Docs");
    host.ok(&["focus", "1"]);
    let mut app = App::start(host, &["app", "--control"]);
    app.ask("resize 1340 800");
    until(|| app.row("local.Atlas").is_some() && strip(&mut app) == ["1", "2", "3"] && panes(&mut app) == ["1"]);
    app
}

#[test]
fn the_strip_has_the_tabs_of_the_workspace_in_front_and_its_row_comes_back_to_the_last_one() {
    let host = Client::new();
    let mut app = four(&host);
    app.click("tab 2");
    until(|| panes(&mut app) == ["2"]);
    app.back_to("local.Atlas");
    until(|| strip(&mut app) == ["4"] && panes(&mut app) == ["4"]);
    app.back_to("local.Orbit");
    until(|| strip(&mut app) == ["1", "2", "3"] && panes(&mut app) == ["2"]);
    app.ask("commit server-only");
    until(|| host.ok(&["read", "2"]).contains("server-only"));
    for id in ["1", "3", "4"] {
        assert!(host.ok(&["read", id]).trim().is_empty(), "{id}");
    }
}

/// What is open in a project's own folder stands in one strip, whatever it was
/// begun as: work begun there with words has a row of its own in the list, and
/// stood alone in a strip of one tab.
#[test]
fn what_is_open_in_one_folder_is_one_strip_whatever_it_was_begun_as() {
    let host = Client::new();
    let mut app = four(&host);
    let list = host.ok(&["projects", "list"]);
    let orbit = list.split(r#"{"id":""#).find(|row| row.contains(r#""project":"Orbit""#)).and_then(|row| row.split('"').next()).unwrap().to_owned();
    let share = |name: &str| {
        let reply = host.ok(&["projects", "share", &orbit, name]);
        reply.split(r#""terminal":"#).nth(1).unwrap().chars().take_while(char::is_ascii_digit).collect::<String>()
    };
    let (one, two) = (share("Pick the colours"), share("Read the log"));
    host.ok(&["focus", "1"]);
    let all = ["1", "2", "3", &one, &two];
    until(|| strip(&mut app) == all && panes(&mut app) == ["1"]);
    // Each has its row, and from every one of them the strip is the same.
    app.click("workspace local.Read_the_log");
    until(|| panes(&mut app) == [two.as_str()]);
    assert_eq!(strip(&mut app), all);
    app.click(&format!("tab {one}"));
    until(|| panes(&mut app) == [one.as_str()]);
    assert_eq!(strip(&mut app), all);
    // ⌃Tab goes round all of them.
    for next in [two.as_str(), "1"] {
        app.ask("key down 30 40000 09 09 09");
        until(|| panes(&mut app) == [next]);
    }
    // One closed, its neighbour in the strip comes in front.
    app.click(&format!("tab {two}"));
    until(|| panes(&mut app) == [two.as_str()]);
    app.ask("command 7");
    until(|| strip(&mut app) == all[..4] && panes(&mut app) == [one.as_str()]);
    // Another project has a strip of its own.
    app.click("workspace local.Atlas");
    until(|| strip(&mut app) == ["4"]);
}

#[test]
fn the_keys_for_tabs_go_round_the_workspace_in_front_alone() {
    let host = Client::new();
    let mut app = four(&host);
    // ⌃Tab and ⌃⇧Tab, as a keyboard sends them.
    let (on, back) = ("key down 30 40000 09 09 09", "key down 30 60000 19 09 19");
    for id in ["2", "3", "1"] {
        app.ask(on);
        until(|| panes(&mut app) == [id]);
    }
    for id in ["3", "2"] {
        app.ask(back);
        until(|| panes(&mut app) == [id]);
    }
    app.ask("commit by-key");
    until(|| host.ok(&["read", "2"]).contains("by-key"));
}

#[test]
fn the_plus_opens_a_terminal_in_the_workspaces_own_folder_even_after_cd() {
    let host = Client::new();
    let orbit = host.0.join("Orbit");
    std::fs::create_dir_all(orbit.join("docs")).unwrap();
    let out = host.command(&["open", "--", "sh", "-c", "cd docs; exec cat"]).current_dir(&orbit).output().unwrap();
    assert!(out.status.success());
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && strip(&mut app) == ["1"]);
    assert_eq!(app.new_tab(), ["Terminal"]);
    app.pick("Terminal");
    until(|| panes(&mut app) == ["2"] && strip(&mut app) == ["1", "2"]);
    assert_terminal_folder(&host, "2", "Orbit");
    // The folder the first one went to is no project of its own.
    assert_eq!(app.scene().matches("\nworkspace ").count(), 1, "{}", app.scene());
    // Beside it, a Split opens there too.
    app.ask("new-pane-right");
    until(|| panes(&mut app) == ["2", "3"]);
    assert_terminal_folder(&host, "3", "Orbit");
    // It is one tab, and long titles may leave room for no other.
    let tabs = strip(&mut app);
    assert!(tabs.contains(&"2".to_owned()) && !tabs.contains(&"3".to_owned()), "{tabs:?}");
}

#[test]
fn the_plus_starts_an_agent_of_the_computer_in_front_there_and_in_its_folder() {
    let pair = Pair::new();
    // The card asks the agents for their models and plans, with words: it
    // starts them with none.
    let agent = "#!/bin/sh\n[ $# -eq 0 ] || exit 1\npwd -P > \"$HOME/agent-in\"\necho \"$MOONSHIP_TERMINAL\" >> \"$HOME/agent-started\"\nexec cat\n";
    install_in(&pair.here, ".local/bin/claude", agent);
    install_in(&pair.there, ".local/bin/codex", agent);
    for host in [&pair.here, &pair.there] {
        terminal_in(host, "Orbit", "Shell");
    }
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("studio.Orbit").is_some() && panes(&mut app) == ["1"]);
    // Codex can be a chat there, too; it starts as everybody does, in a
    // Terminal.
    until(|| app.new_tab() == ["Terminal", "Resume a Conversation…", "Codex"] && app.scene().contains("\npicker-open-as chat "));
    app.pick("Codex");

    until(|| panes(&mut app) == ["2"]);
    until(|| pair.there.0.join("agent-started").exists());
    assert_eq!(std::fs::read_to_string(pair.there.0.join("agent-started")).unwrap(), "2\n");
    let folder = std::fs::read_to_string(pair.there.0.join("agent-in")).unwrap();
    assert_eq!(std::path::Path::new(folder.trim()), pair.there.0.join("Orbit").canonicalize().unwrap());
    app.ask("commit hello");
    until(|| pair.there.ok(&["read", "2"]).contains("hello"));
    // Nothing happened here, and the menu of this computer has its own.
    assert!(!pair.here.0.join("agent-started").exists());
    assert_eq!(pair.here.ok(&["layout"]).matches("tab ").count(), 1);
    app.back_to("local.Orbit");
    see(&mut app, "active-computer local ");
    // Claude Code can be a chat here: the form agents open in is under it.
    until(|| app.new_tab() == ["Terminal", "Resume a Conversation…", "Claude Code"] && app.scene().contains("\npicker-open-as chat "));
}

#[test]
fn a_tab_dragged_along_the_strip_goes_there_and_one_let_go_of_elsewhere_stays() {
    let host = Client::new();
    let mut app = four(&host);
    let from = app.center_of("tab 3");
    let [x, y, _, h] = rect_of(&app.scene(), "tab 1 ");
    let to = (x + 5, y + h / 2);
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop 1 "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| strip(&mut app) == ["3", "1", "2"]);
    let layout = host.ok(&["layout"]);
    assert!(layout.starts_with("tab 3\ntab 1\ntab 2\ntab 4\n"), "{layout}");
    // The list takes nothing, and Escape is a way out.
    let from = app.center_of("tab 3");
    let to = app.center_of("workspace local.Atlas");
    drag(&mut app, from, to);
    assert!(!app.scene().contains("\ndrop "), "{}", app.scene());
    let_go(&mut app, to);
    let to = app.center_of("tab 2");
    drag(&mut app, from, (to.0 + 60, to.1));
    assert!(app.scene().contains("\ndrop "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    let_go(&mut app, (to.0 + 60, to.1));
    app.ask("commit after");
    until(|| host.ok(&["read", "1"]).contains("after"));
    assert_eq!(host.ok(&["layout"]), layout);
}

/// Its menu came over the tab in the air, and had the release of both
/// buttons: the tab hung there until the menu went.
#[test]
fn another_button_in_the_middle_of_a_drag_puts_the_tab_and_the_edge_back() {
    let host = Client::new();
    let mut app = four(&host);
    let layout = host.ok(&["layout"]);
    let from = app.center_of("tab 3");
    let to = right_half(&mut app, "1");
    for button in [1, 2] {
        drag(&mut app, from, to);
        assert!(app.scene().contains("\ndrop 1.right "), "{}", app.scene());
        app.ask(&format!("mouse down {button} {} {}", to.0, to.1));
        assert!(!app.scene().contains("\ndrop "), "{}", app.scene());
        app.ask(&format!("mouse up {button} {} {}", to.0, to.1));
        // The first one is let go of over the Pane, and joins nothing to it.
        app.ask(&format!("mouse drag 0 {} {}", to.0 - 20, to.1));
        let_go(&mut app, (to.0 - 20, to.1));
        send_key(&mut app, 0x35, 0);
    }
    let edge = |app: &mut App| rect_of(&app.scene(), "edge sidebar ");
    let [was, y, wide, high] = edge(&mut app);
    let (x, y) = (was + wide / 2, y + high / 2);
    drag(&mut app, (x, y), (x + 80, y));
    assert_eq!(edge(&mut app)[0], was + 80, "{}", app.scene());
    app.ask(&format!("mouse down 1 {} {y}", x + 80));
    assert_eq!(edge(&mut app)[0], was, "{}", app.scene());
    app.ask(&format!("mouse up 1 {} {y}", x + 80));
    app.ask(&format!("mouse drag 0 {} {y}", x + 60));
    let_go(&mut app, (x + 60, y));
    assert_eq!(edge(&mut app)[0], was, "{}", app.scene());
    app.ask("commit after");
    until(|| host.ok(&["read", "1"]).contains("after"));
    assert_eq!(host.ok(&["layout"]), layout);
}

#[test]
fn a_tab_dragged_onto_a_pane_joins_it_and_by_its_line_it_comes_out_again() {
    let host = Client::new();
    let mut app = four(&host);
    let from = app.center_of("tab 2");
    let to = right_half(&mut app, "1");
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop 1.right "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| panes(&mut app) == ["1", "2"] && strip(&mut app) == ["1", "3"]);
    assert!(host.ok(&["layout"]).starts_with("split row(1:1,2:1)\ntab 3\n"), "{}", host.ok(&["layout"]));
    // It has the room of its Pane before anything is typed in it.
    let rows = |id: &str| host.ok(&["read", id]).lines().count();
    until(|| rows("2") == rows("1"));
    // The one that was dragged has the keys.
    app.ask("commit joined");
    until(|| host.ok(&["read", "2"]).contains("joined"));
    // A press on the other gives it them.
    app.click("pane 1");
    app.ask("commit first");
    until(|| host.ok(&["read", "1"]).contains("first"));
    // The line over a Pane takes it out, to where it is let go of.
    let [x, y, w, h] = rect_of(&app.scene(), "tab 3 ");
    let from = app.center_of("header 2");
    let to = (x + w - 5, y + h / 2);
    drag(&mut app, from, to);
    assert!(app.scene().contains("\ndrop "), "{}", app.scene());
    let_go(&mut app, to);
    until(|| strip(&mut app) == ["1", "3", "2"]);
    assert!(host.ok(&["layout"]).starts_with("tab 1\ntab 3\ntab 2\n"), "{}", host.ok(&["layout"]));
    assert!(host.ok(&["read", "2"]).contains("joined"));
}

#[test]
fn a_split_is_one_tab_whose_panes_stay_where_they_are_as_others_come_and_go() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["join", "2", "1", "right"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1490 740");
    until(|| panes(&mut app) == ["1", "2"]);
    let before = app.scene();
    terminal_in(&host, "Orbit", "Notes");
    host.ok(&["focus", "1"]);
    until(|| strip(&mut app) == ["1", "3"] && panes(&mut app) == ["1", "2"]);
    let after = app.scene();
    for id in ["1", "2"] {
        let key = format!("pane {id} ");
        assert_eq!(rect_of(&before, &key), rect_of(&after, &key), "{after}");
    }
    app.click("pane 2");
    app.ask("commit second-pane");
    until(|| host.ok(&["read", "2"]).contains("second-pane"));
    app.click("tab 3");
    until(|| panes(&mut app) == ["3"]);
    // Its tab comes back to the Pane used last.
    app.click("tab 1");
    until(|| panes(&mut app) == ["1", "2"]);
    app.ask("commit -again");
    until(|| host.ok(&["read", "2"]).contains("second-pane-again"));
}

/// At work and at rest, and whatever one looks at: what was opened stays where
/// it is until it is closed.
#[test]
fn a_helper_has_a_tab_and_a_row_until_it_is_closed_and_can_be_kept_as_a_tab_of_its_own() {
    let host = Client::new();
    terminal_in(&host, "Orbit", "Editor");
    terminal_in(&host, "Orbit", "Server");
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1280 800");
    until(|| app.row("local.Orbit").is_some() && strip(&mut app) == ["1", "2"]);
    let before = rect_of(&app.scene(), "pane 1 ");
    let script = r"printf '\033]0;Check the docs\007\033]7501;state=working:app=codex:msg=UmVhZGluZw\007'; read x; printf '\033]7501;state=idle:app=codex\007'; exec cat";
    let helper = host.ok(&["open", "--parent", "1", "--", "sh", "-c", script]).trim().to_owned();
    // Right after the one that opened it, and under the workspace's row.
    until(|| strip(&mut app) == ["1", &helper, "2"]);
    let tells = |line: &str| line.starts_with("helper ") && line.contains(" working ") && line.contains("Check the docs") && line.ends_with("| Reading");
    until(|| app.scene().lines().any(tells));
    assert_eq!(rect_of(&app.scene(), "pane 1 "), before, "the helper took room from its opener");
    assert_eq!(app.menu_of(&format!("helper local.{helper}")), ["Open", "Keep as Its Own Tab", "Close"]);
    app.choose("Open");
    until(|| panes(&mut app) == [helper.as_str()]);
    app.click("tab 1");
    until(|| panes(&mut app) == ["1"]);
    // Done, it stays, and neither its row nor its tab moves as one looks at
    // it and away. The row it stands under leads to the work's own tab.
    let row = format!("helper local.{helper}");
    host.ok(&["write", &helper, "\r"]);
    let rests = |app: &mut App| app.scene().lines().any(|line| line.starts_with(&format!("{row} ")) && !line.contains(" working ") && line.contains("Check the docs"));
    until(|| rests(&mut app));
    for (press, opens) in [(row.as_str(), helper.as_str()), ("workspace local.Orbit", "1"), (row.as_str(), helper.as_str())] {
        app.click(press);
        until(|| panes(&mut app) == [opens]);
        assert_eq!(strip(&mut app), ["1", &helper, "2"], "{press}");
        assert!(rests(&mut app) && !app.scene().contains("\nbutton more-tabs "), "{press}: {}", app.scene());
    }
    app.menu_of(&format!("tab {helper}"));
    app.choose("Keep as Its Own Tab");
    until(|| !host.ok(&["layout"]).contains("helper "));
    app.click("tab 2");
    until(|| panes(&mut app) == ["2"]);
    assert!(strip(&mut app).contains(&helper), "{}", app.scene());
}

#[test]
fn a_narrow_window_still_opens_another_tab_and_leads_to_the_list() {
    let host = Client::new();
    let mut app = four(&host);
    app.ask("resize 460 560");
    until(|| !app.scene().contains("\nworkspace "));
    app.add_tab("Terminal");
    until(|| panes(&mut app) == ["5"]);
    // The list comes over the work, and goes once something is chosen.
    app.click("button sidebar");
    see(&mut app, "\nworkspace local.Atlas ");
    app.click("project-new local.Atlas");
    until(|| page_of(&mut app).as_deref() == Some("Atlas"));
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    send_key(&mut app, 0x35, 0);
    until(|| panes(&mut app) == ["5"]);
    // A press beside it puts it away and does nothing else.
    app.click("button sidebar");
    see(&mut app, "\nworkspace local.Atlas ");
    app.ask("click 900 700");
    assert!(!app.scene().contains("\nworkspace "), "{}", app.scene());
    assert_eq!(panes(&mut app), ["5"]);
    app.ask("commit docs");
    until(|| host.ok(&["read", "5"]).contains("docs"));
}

/// Reads what comes back over a Bridge and holds some of it while a file in
/// `DIR` says so, as a slow connection would: `hold-answers` what is
/// answered to requests and the screens of Terminals, `hold-screen` these
/// alone, `hold-listing` the lists of projects, `hold-sidebar` the Sidebar
/// and what it tells of Terminals, `hold-file` a file as it was read or
/// saved, or why it was not. What one channel says keeps its order; what is
/// held goes on, in order, once its file is gone. A list or a file held
/// leaves `held-listing` or `held-file` behind.
const HOLDING: &str = r#"
use strict; my $dir = shift; binmode STDIN; binmode STDOUT;
my ($in, $greeting, @held, %kind, %head, %left, %first) = ("", 36);
sub put { my $data = shift; while (length $data) { my $n = syswrite(STDOUT, $data); defined $n or exit; substr($data, 0, $n) = "" } }
sub holds { my $what = shift; -e "$dir/hold-$what" || $what eq "screen" && -e "$dir/hold-answers" }
# Which channels carry the Sidebar: those whose replies 13 and 14 come; a
# Terminal's screen: reply 8; and a file: reply 2, or 0 where that failed.
sub follow {
    my ($c, $data) = @_; my $i = 0;
    while ($i < length $data) {
        if (!$left{$c}) {
            $head{$c} .= substr($data, $i++, 1);
            if (length $head{$c} == 4) { $left{$c} = unpack "V", $head{$c}; $head{$c} = ""; $first{$c} = 1 }
            next;
        }
        if ($first{$c}) { my $tag = ord substr($data, $i, 1); $kind{$c} = "sidebar" if $tag == 13 || $tag == 14; $kind{$c} = "screen" if $tag == 8; $kind{$c} = "file" if $tag == 2 || !$tag; $first{$c} = 0 }
        my $k = $left{$c}; $k = length($data) - $i if $k > length($data) - $i;
        $i += $k; $left{$c} -= $k;
    }
}
sub release {
    my (%blocked, @still);
    for my $frame (@held) {
        my ($c, $what, $bytes) = @$frame;
        if ($blocked{$c} || holds($what)) { $blocked{$c} = 1; push @still, $frame } else { put($bytes) }
    }
    @held = @still;
}
while (1) {
    release() if @held;
    my $bits = ""; vec($bits, fileno(STDIN), 1) = 1;
    if (select(my $ready = $bits, undef, undef, 0.02) > 0) { sysread(STDIN, $in, 1 << 16, length $in) or exit }
    if ($greeting) { next if length $in < $greeting; put(substr($in, 0, $greeting, "")); $greeting = 0 }
    while (length $in >= 9) {
        my ($type, $c, $size) = unpack "CVV", $in;
        last if length $in < 9 + $size;
        my $bytes = substr($in, 0, 9 + $size, "");
        # Only what a channel says waits: credit for what goes the other way
        # does not, nor what keeps the Bridge itself going.
        if ($type != 2 && $type != 3) { put($bytes); next }
        if ($type == 2) {
            my $data = substr($bytes, 9);
            $kind{$c} //= "listing" if $data =~ /"workspaces":\[/;
            follow($c, $data);
        }
        my $what = $kind{$c} // "answers";
        if (holds($what) || grep { $_->[0] == $c } @held) {
            push @held, [$c, $what, $bytes];
            if ($what eq "listing" || $what eq "file") { open(my $note, ">", "$dir/held-$what"); close $note }
        } else {
            put($bytes);
        }
        if ($type == 3) { delete $kind{$c}; delete $head{$c}; delete $left{$c}; delete $first{$c} }
    }
}
"#;

/// What the Bridge of a `Pair::holding` holds back.
pub(super) struct Held(std::path::PathBuf);

impl Held {
    pub(super) fn hold(&self, what: &[&str]) {
        for what in what {
            std::fs::write(self.0.join(format!("hold-{what}")), "").unwrap();
        }
    }
    pub(super) fn release(&self, what: &[&str]) {
        for what in what {
            let _ = std::fs::remove_file(self.0.join(format!("hold-{what}")));
        }
    }
    /// Waits until a list of projects is held, or a file.
    #[track_caller]
    pub(super) fn holds_a(&self, what: &str) {
        until(|| self.0.join(format!("held-{what}")).exists());
    }
}

impl Pair {
    /// A window here on a computer there whose Bridge holds back what
    /// `Held` says, and else lets everything through.
    pub(super) fn holding() -> (Self, Held) {
        let there = Client::new();
        let dir = there.0.join("held");
        std::fs::create_dir(&dir).unwrap();
        let tell = format!(" | /usr/bin/perl -e '{}' '{}'", HOLDING.replace('\'', r"'\''"), dir.display());
        (Self::through_to(there, "", &tell), Held(dir))
    }
}

/// Orbit over there with two Terminals, the first in front, in a window
/// here.
fn orbit_there(pair: &Pair) -> App {
    for title in ["Editor", "Server"] {
        terminal_in(&pair.there, "Orbit", title);
    }
    pair.there.ok(&["focus", "1"]);
    // A project with no Terminal has a row only once a list of projects
    // came: before, the window shows Orbit from its Terminals' folders, and
    // a new tab waits for the first list.
    let docs = pair.there.0.join("Docs");
    std::fs::create_dir(&docs).unwrap();
    pair.there.ok(&["projects", "add", docs.to_str().unwrap()]);
    let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
    app.ask("resize 1340 800");
    until(|| app.row("studio.Docs").is_some() && strip(&mut app) == ["1", "2"] && app.row("studio.Orbit").is_some_and(|row| row.front) && panes(&mut app) == ["1"]);
    app
}

/// The strip has these tabs of Orbit, and Orbit's row is the one in front.
#[track_caller]
fn orbit_keeps(app: &mut App, tabs: &[&str]) {
    let scene = app.scene();
    assert_eq!(strip(app), tabs, "{scene}");
    assert!(app.row("studio.Orbit").is_some_and(|row| row.front), "{scene}");
}

/// Esc while an edge is dragged puts it back to where it was, as it does a
/// tab and the list's own edge: between two Panes, and beside a file.
#[test]
fn esc_in_the_drag_of_an_edge_puts_it_back() {
    let host = Client::new();
    for title in ["Editor", "Server"] {
        terminal_in(&host, "Orbit", title);
    }
    std::fs::write(host.0.join("Orbit/notes.txt"), "words\n").unwrap();
    host.ok(&["join", "2", "1", "right"]);
    host.ok(&["focus", "1"]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("resize 1600 900");
    let gives_up = |app: &mut App, edge: &str, by: i32| {
        see(app, &format!("\n{edge}"));
        let [x, y, w, h] = rect_of(&app.scene(), edge);
        let (px, py) = (x + w / 2, y + h / 2);
        app.ask(&format!("mouse down 0 {px} {py}"));
        app.ask(&format!("mouse drag 0 {} {py}", px + by));
        until(|| rect_of(&app.scene(), edge)[0] != x);
        app.ask("key down 35 0 1b 1b 1b");
        until(|| rect_of(&app.scene(), edge)[0] == x);
        app.ask(&format!("mouse up 0 {} {py}", px + by));
        app.still();
        assert_eq!(rect_of(&app.scene(), edge), [x, y, w, h], "{}", app.scene());
    };
    gives_up(&mut app, "divider 1.right ", 90);
    app.show_files("file notes.txt");
    app.click("explorer-file notes.txt");
    see(&mut app, "\nfile-tab notes.txt ");
    app.dock_file(true);
    gives_up(&mut app, "file-divider right ", -80);
}

/// The layout of the computer there has a new tab 3, and what is in front
/// there is still what was: its Core puts a new tab in front only when the
/// window asks, once it read the tab's number. Its tab stands among
/// Orbit's at once, behind them, as the Sidebar tells its workspace with it.
#[track_caller]
fn opened_behind(pair: &Pair, app: &mut App) {
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "tab 3"));
    assert!(pair.there.ok(&["layout"]).lines().any(|line| line == "focus 1"));
    until(|| strip(app) == ["1", "2", "3"]);
    assert_eq!(panes(app), ["1"], "{}", app.scene());
    orbit_keeps(app, &["1", "2", "3"]);
}

#[test]
fn a_new_tab_shows_with_the_others_of_its_workspace_before_the_list_of_projects_came() {
    let (pair, held) = Pair::holding();
    let mut app = orbit_there(&pair);
    held.hold(&["answers", "listing"]);
    app.ask("new-terminal");
    opened_behind(&pair, &mut app);
    // Its number comes; the list of projects that names it does not.
    held.release(&["answers"]);
    until(|| panes(&mut app) == ["3"]);
    orbit_keeps(&mut app, &["1", "2", "3"]);
    held.release(&["listing"]);
    until(|| !app.scene().contains("\nopening "));
    orbit_keeps(&mut app, &["1", "2", "3"]);
}

/// Another tab comes in front, as from a second window, while a new one is
/// still on its way: only what was typed for the new one is said to be lost.
#[test]
fn a_new_tab_left_for_another_says_that_words_were_lost_only_where_some_were_typed() {
    for typed in [false, true] {
        let (pair, held) = Pair::holding();
        let mut app = orbit_there(&pair);
        held.hold(&["answers"]);
        app.ask("new-terminal");
        until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "tab 3"));
        if typed {
            app.ask("commit lost");
        }
        pair.there.ok(&["focus", "2"]);
        until(|| panes(&mut app) == ["2"]);
        held.release(&["answers"]);
        until(|| {
            let scene = app.scene();
            !scene.contains("\nopening waiting ") && !scene.contains("\nopening holding ")
        });
        assert_eq!(app.scene().contains("\nopening failed "), typed, "{}", app.scene());
        assert!(!["1", "2", "3"].iter().any(|id| pair.there.ok(&["read", id]).contains("lost")));
    }
}

/// Closed before its screen came, by its button or on another computer: what
/// is typed next was kept for it, for a quarter of a minute, and then lost.
#[test]
fn what_is_typed_after_a_new_tab_closed_before_it_came_is_for_the_terminal_in_front() {
    for here in [true, false] {
        let (pair, held) = Pair::holding();
        terminal_in(&pair.there, "Orbit", "Editor");
        let mut app = App::start(&pair.here, &["--on", "studio", "app", "--control"]);
        app.ask("resize 1340 800");
        until(|| panes(&mut app) == ["1"] && app.scene().contains("\nprojects-ready\n"));
        held.hold(&["screen"]);
        app.ask("new-terminal");
        until(|| panes(&mut app) == ["2"]);
        if here {
            app.click("button 2.close");
        } else {
            pair.there.ok(&["close", "2"]);
        }
        until(|| panes(&mut app) == ["1"]);
        held.release(&["screen"]);
        app.ask("commit typed-on");
        until(|| pair.there.ok(&["read", "1"]).contains("typed-on"));
        assert!(!app.scene().contains("\nopening "), "{}", app.scene());
    }
}

/// A Split is put in front by the computer itself: the Sidebar can tell of
/// its new Pane before the window read its number.
#[test]
fn a_split_keeps_the_other_tabs_of_its_workspace_before_its_number_or_the_list_of_projects_came() {
    let (pair, held) = Pair::holding();
    let mut app = orbit_there(&pair);
    held.hold(&["answers", "listing"]);
    app.ask("new-pane-right");
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "focus 3"));
    until(|| panes(&mut app) == ["1", "3"]);
    orbit_keeps(&mut app, &["1", "2"]);
    held.release(&["answers", "listing"]);
    until(|| panes(&mut app) == ["1", "3"] && !app.scene().contains("\nopening "));
    orbit_keeps(&mut app, &["1", "2"]);
}

#[test]
fn an_agent_from_the_plus_shows_with_the_other_tabs_before_the_list_of_projects_came() {
    let (pair, held) = Pair::holding();
    crate::made_up::agent(&pair.there.0, "codex");
    let mut app = orbit_there(&pair);
    until(|| app.new_tab().iter().any(|row| row == "Codex"));
    held.hold(&["answers", "listing"]);
    app.pick("Codex");
    opened_behind(&pair, &mut app);
    held.release(&["answers"]);
    until(|| panes(&mut app) == ["3"]);
    orbit_keeps(&mut app, &["1", "2", "3"]);
    held.release(&["listing"]);
    until(|| !app.scene().contains("\nopening "));
    orbit_keeps(&mut app, &["1", "2", "3"]);
}

/// One started from the picker the "+" opens made wide, where a start's
/// model and effort are chosen, as the options of the card were before.
#[test]
fn an_agent_from_the_wide_picker_of_the_plus_shows_with_the_other_tabs_before_the_list_of_projects_came() {
    let (pair, held) = Pair::holding();
    crate::made_up::agent(&pair.there.0, "codex");
    let mut app = orbit_there(&pair);
    until(|| app.new_tab().iter().any(|row| row == "Codex"));
    // A right press on its row widens the picker there.
    let press = app.press_on_pick("Codex");
    let at = press.strip_prefix("click ").unwrap();
    app.ask(&format!("mouse down 1 {at}"));
    app.ask(&format!("mouse up 1 {at}"));
    see(&mut app, "\nagent-picker open wide ");
    held.hold(&["answers", "listing"]);
    send_key(&mut app, 0x24, 0);
    opened_behind(&pair, &mut app);
    held.release(&["answers"]);
    until(|| panes(&mut app) == ["3"]);
    orbit_keeps(&mut app, &["1", "2", "3"]);
    held.release(&["listing"]);
    until(|| !app.scene().contains("\nopening "));
    orbit_keeps(&mut app, &["1", "2", "3"]);
}

/// A list of projects asked before the new Terminal was there comes after
/// the window learned its number: the Terminal stays where the window asked
/// for it until a list asked since tells of it.
#[test]
fn a_list_of_projects_asked_before_a_new_tab_was_there_does_not_take_it_from_its_workspace() {
    let (pair, held) = Pair::holding();
    let mut app = orbit_there(&pair);
    // A list is on its way, asked as another project was added there.
    held.hold(&["listing"]);
    let atlas = pair.there.0.join("Atlas");
    std::fs::create_dir(&atlas).unwrap();
    pair.there.ok(&["projects", "add", atlas.to_str().unwrap()]);
    held.holds_a("listing");
    // The new tab's number comes; the Sidebar that shows it does not yet.
    // The window asks for it to be in front once it read the number.
    held.hold(&["sidebar"]);
    app.ask("new-terminal");
    until(|| pair.there.ok(&["layout"]).lines().any(|line| line == "focus 3"));
    // The list asked before it was there comes, and knows nothing of it.
    held.release(&["listing"]);
    until(|| app.row("studio.Atlas").is_some());
    held.hold(&["listing"]);
    held.release(&["sidebar"]);
    until(|| panes(&mut app) == ["3"]);
    orbit_keeps(&mut app, &["1", "2", "3"]);
    held.release(&["listing"]);
    until(|| !app.scene().contains("\nopening "));
    orbit_keeps(&mut app, &["1", "2", "3"]);
}

/// A press on the tab of a Split goes to the pane the window showed in
/// front last, also where the list of projects named it only after.
#[test]
fn a_split_comes_back_to_the_pane_in_front_last_before_the_list_of_projects_named_it() {
    let (pair, held) = Pair::holding();
    let mut app = orbit_there(&pair);
    held.hold(&["listing"]);
    let [left, right] = ["Left", "Right"].map(|title| terminal_in(&pair.there, "Orbit", title));
    pair.there.ok(&["join", &right, &left, "right"]);
    pair.there.ok(&["focus", "1"]);
    until(|| panes(&mut app) == ["1"]);
    // The Split shows only while one of it is in front, and 1 alone
    // between: the window has each of them there in turn.
    for id in [left.as_str(), "1", right.as_str(), "1"] {
        pair.there.ok(&["focus", id]);
        until(|| if id == "1" { panes(&mut app) == ["1"] } else { panes(&mut app).iter().any(|pane| pane == id) });
    }
    held.release(&["listing"]);
    until(|| strip(&mut app) == ["1", "2", left.as_str()]);
    app.click(&format!("tab {left}"));
    let front = || pair.there.ok(&["layout"]).lines().find_map(|line| line.strip_prefix("focus ").map(str::to_owned));
    until(|| front().is_some_and(|id| id != "1"));
    assert_eq!(front().unwrap(), right, "{}", app.scene());
}

/// A Terminal that another opened, from a shell, an agent or a phone,
/// comes to the front among the other tabs of its workspace at once: the
/// Sidebar tells its workspace with it, before a list of projects does.
#[test]
fn a_tab_opened_elsewhere_shows_with_the_others_of_its_workspace_before_the_list_of_projects_came() {
    let (pair, held) = Pair::holding();
    let mut app = orbit_there(&pair);
    held.hold(&["listing"]);
    let id = terminal_in(&pair.there, "Orbit", "Phone");
    pair.there.ok(&["focus", &id]);
    until(|| panes(&mut app) == [id.as_str()]);
    assert_eq!(strip(&mut app), ["1", "2", id.as_str()], "{}", app.scene());
    held.release(&["listing"]);
    until(|| strip(&mut app) == ["1", "2", id.as_str()]);
    orbit_keeps(&mut app, &["1", "2", &id]);
}

/// A file stands over a Split with a head of its own, and its "…" where the
/// right pane under it has its cross: a press there is the file's, and
/// closes no Terminal that nobody sees.
#[test]
fn a_press_on_the_head_of_a_file_never_closes_the_pane_it_covers() {
    let host = Client::new();
    let folder = host.0.join("Orbit");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("NOTES.md"), "# Notes\n").unwrap();
    let [left, right] = ["Left", "Right"].map(|title| terminal_in(&host, "Orbit", title));
    host.ok(&["join", &right, &left, "right"]);
    host.ok(&["focus", &right]);
    let mut app = App::start(&host, &["app", "--control"]);
    app.ask("animate off");
    app.ask("resize 1500 800");
    until(|| panes(&mut app) == [left.as_str(), right.as_str()]);
    let [x, y, w, h] = rect_of(&app.scene(), &format!("header {right} "));
    app.click("button files");
    see(&mut app, "\nexplorer-file NOTES.md ");
    app.click("explorer-file NOTES.md");
    see(&mut app, "\nfile more ");
    let [mx, my, mw, mh] = rect_of(&app.scene(), "file more ");
    // The cross stands 6 points from the line's end, 20 points wide.
    let (cross, middle) = (x + w - 52, y + h / 2);
    assert!((mx..mx + mw).contains(&cross) && (my..my + mh).contains(&middle), "{}", app.scene());
    let press = format!("click {} {middle}", cross + 6);
    app.ask(&press);
    see(&mut app, "\nmenu-row 0 ");
    let scene = app.scene();
    assert!(scene.contains(" Find…") && !scene.contains("\nclose card ") && panes(&mut app) == [left.as_str(), right.as_str()], "{scene}");
    send_key(&mut app, 0x35, 0);
    // Back at the Split the cross closes its pane, as before.
    app.click(&format!("tab {left}"));
    until(|| !app.scene().contains("\nfile more "));
    app.ask(&press);
    see(&mut app, "\nclose card ");
    app.click("close confirm");
    until(|| panes(&mut app) == [left.as_str()]);
}
