//! The browser of another computer in the window here: the pages of its
//! workspaces are that computer's, whoever opens them, and its agents drive
//! them with `moonship browser` in their own Terminals there. What Chromium
//! does with them is a stand-in's, as for the pages of this computer.
use super::computers::{both, cut_off, dials, runs};
use super::pages::{BROWSER, done, page_tabs, pages, pages_in, tabs};
use super::*;
use std::io::{Read, Write};
use std::os::unix::{fs::FileTypeExt, net::UnixStream};

/// An agent's Terminal on a computer: it runs what it is told, as that agent's
/// tools would.
pub(super) struct Agent<'a> {
    host: &'a Client,
    pub(super) id: String,
}

impl<'a> Agent<'a> {
    pub(super) fn of(host: &'a Client, folder: &str) -> Self {
        let path = host.0.join(folder);
        std::fs::create_dir_all(&path).unwrap();
        let runs = "stty -echo; while IFS= read -r line; do eval \"$line\"; done";
        let out = host.command(&["open", "--tab", "--", "sh", "-c", runs]).current_dir(path).output().unwrap();
        assert!(out.status.success(), "{out:?}");
        Self { host, id: String::from_utf8(out.stdout).unwrap().trim().to_owned() }
    }

    /// Whether `moonship browser …` in it went well, and all that it said.
    #[track_caller]
    pub(super) fn browser(&self, args: &str) -> (bool, String) {
        let said = self.host.0.join("said");
        let _ = std::fs::remove_file(&said);
        // What a person typed there and did not send is a line of its own.
        let line = format!("\r'{}' browser {args} > ~/.said 2>&1; echo \"=$?\" >> ~/.said; mv ~/.said ~/said\r", env!("CARGO_BIN_EXE_moonship"));
        self.host.ok(&["write", &self.id, &line]);
        let said = written(&said);
        let (told, status) = said.rsplit_once('=').unwrap();
        (status.trim() == "0", told.to_owned())
    }

    /// What it says, where that goes well.
    #[track_caller]
    pub(super) fn told(&self, args: &str) -> String {
        let (well, told) = self.browser(args);
        assert!(well, "browser {args}: {told}");
        told
    }

    /// Why it does not go well.
    #[track_caller]
    pub(super) fn refused(&self, args: &str) -> String {
        let (well, told) = self.browser(args);
        assert!(!well, "browser {args}: {told}");
        told.trim_end().trim_start_matches("moonship: ").to_owned()
    }

    /// The number of the page it opens at this address, and what the command
    /// says of the place beside that.
    #[track_caller]
    pub(super) fn opens(&self, url: &str) -> (String, String) {
        let told = self.told(&format!("open '{url}'"));
        let (number, place): (Vec<&str>, Vec<&str>) = told.lines().partition(|line| line.parse::<u32>().is_ok());
        (number.concat(), place.concat())
    }

    /// The pages it can reach, as `browser list` prints them, by their
    /// numbers.
    #[track_caller]
    fn list(&self) -> Vec<String> {
        let told = self.told("list");
        told.split("{\"page\":").skip(1).map(|row| row.split(',').next().unwrap().to_owned()).collect()
    }

    /// Waits until a window can take a page of this Terminal's, and tells
    /// what that is called.
    #[track_caller]
    fn seen(&self) -> String {
        found(|| self.browser("status").1.strip_prefix("available\nA page opens in the window on ")?.strip_suffix(".\n").map(str::to_owned)).expect("no window ever came")
    }
}

/// The pages whose tabs are of this window, by their numbers here and their
/// places. Of one look at it: a quiet tab that came after the first of two
/// would be taken for its own.
fn shown(app: &mut App) -> Vec<(String, String)> {
    let scene = app.scene();
    let quiet = |key: &str| scene.contains(&format!("\npage-elsewhere {key} "));
    pages_in(&scene).into_iter().filter(|(key, ..)| !quiet(key)).map(|(_, number, place)| (number, place)).collect()
}

/// The quiet tabs, of pages that another window shows: the key of each, and
/// what its tip says.
fn quiet(app: &mut App) -> Vec<(String, String)> {
    let scene = app.scene();
    scene.lines().filter_map(|line| line.strip_prefix("page-elsewhere ")?.split_once(' ')).map(|(key, tip)| (key.to_owned(), tip.to_owned())).collect()
}

/// The window of this computer, with a page of the person's own in it, in
/// front of the agent's Terminal over there, which was used here last.
fn at(pair: &Pair, agent: &Agent) -> App {
    let mut app = both(pair);
    app.ask("page on");
    app.ask("resize 1600 900");
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    in_front(&mut app, "studio.Orbit", agent);
    app
}

/// The person works in the agent's Terminal in this window.
fn in_front(app: &mut App, workspace: &str, agent: &Agent) {
    app.back_to(workspace);
    until(|| app.row(workspace).is_some_and(|row| row.front));
    app.click(&format!("tab {}", agent.id));
    until(|| tabs(app).1 == agent.id && app.scene().contains(&format!("\npane {} ", agent.id)));
    app.ask("commit :");
    agent.seen();
}

/// An agent of studio opens a page: it stands in the window here, in the browser
/// of its own project, without the keys. All that the agent does with it reaches
/// that window, and what is large comes back whole. Of the person's own page
/// it hears nothing, whether it lists the pages or guesses its number.
#[test]
fn an_agents_page_of_another_computer_opens_in_its_projects_browser_here_and_it_reaches_none_of_the_persons() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    let name = agent.seen();
    app.back_to("local.Orbit");
    until(|| pages(&mut app).len() == 1);
    let mine = pages(&mut app).remove(0).1;
    in_front(&mut app, "studio.Orbit", &agent);

    let (number, place) = agent.opens("http://localhost:3000/flights");
    assert_eq!(place, format!("In the window on {name}."));
    until(|| pages(&mut app).iter().any(|(_, n, place)| *n == number && place == "tab |"));
    let (all, front) = tabs(&mut app);
    assert!(!app.scene().contains("\nbrowser-focus ") && all.last().is_some_and(|tab| tab == BROWSER) && front == agent.id, "{}", app.scene());
    assert_eq!(agent.list(), [&*number]);
    for args in [format!("text {number}"), format!("click {number} button.primary"), format!("fill {number} input[name=mail] ada@example.com"), format!("eval {number} document.title")] {
        assert_eq!(agent.told(&args), format!("{} {args}\n", agent.id));
    }
    agent.told(&format!("screenshot {number} ~/shot.png"));
    assert_eq!(std::fs::metadata(pair.there.0.join("shot.png")).unwrap().len(), 300_008);

    // As of a number that never was.
    for other in [&*mine, "77"] {
        for args in [format!("text {other}"), format!("close {other}"), format!("navigate {other} http://localhost:1/"), format!("cdp {other} Runtime.evaluate {{}}")] {
            assert_eq!(agent.refused(&args), "No such page. Use browser list for open pages.", "{args}");
        }
    }
    // Nor does one of this computer reach that of studio.
    let own = Agent::of(&pair.here, "Orbit");
    until(|| own.browser("status").1 == "available\n");
    assert_eq!(own.list(), [&*mine]);
    assert_eq!(own.refused(&format!("text {number}")), "No such page. Use browser list for open pages.");

    // While the person looks at something else its next one opens there still.
    app.back_to("local.Orbit");
    until(|| app.row("local.Orbit").is_some_and(|row| row.front));
    let (second, _) = agent.opens("http://localhost:3000/docs");
    assert_eq!(pages(&mut app).len(), 1, "{}", app.scene());
    in_front(&mut app, "studio.Orbit", &agent);
    until(|| pages(&mut app).len() == 2);
    agent.told(&format!("close {number}"));
    until(|| shown(&mut app).iter().map(|(number, _)| number).eq([&second]));
}

/// Whatever a person opens in a workspace of studio is of studio's browser:
/// with "+", by a link to a server there, and once more after it was closed.
/// The agents there have it too, and those here do not. Its way out is a door
/// of the App's that no other program gets through.
#[test]
fn a_page_that_a_person_opens_in_a_workspace_of_another_computer_is_of_its_browser() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    app.add_tab("Browser");
    until(|| shown(&mut app).len() == 1);
    until(|| app.scene().contains(" profile=@studio "));
    let blank = shown(&mut app).remove(0).0;
    until(|| agent.list() == [&*blank]);

    let link = "http://localhost:5173/flight";
    app.click(&format!("tab {}", agent.id));
    until(|| tabs(&mut app).1 == agent.id);
    pair.there.ok(&["write", &agent.id, &format!("printf '%s\\n' {link}\r")]);
    until(|| pair.there.ok(&["read", &agent.id]).starts_with(link));
    let [x, y, ..] = rect_of(&app.scene(), &format!("pane {} ", agent.id));
    let at = format!("{} {}", x + 28, y + 8);
    until(|| {
        app.ask(&format!("mouse move 0 {at} 1 command"));
        app.ask("link").trim() == format!("ok {link}")
    });
    app.ask(&format!("click {at} 0 command"));
    until(|| shown(&mut app).len() == 2 && tabs(&mut app).1 == BROWSER);
    assert!(done(&mut app).contains(&format!("open-in @studio {} {link}", agent.id)), "{}", done(&mut app));
    until(|| agent.list().len() == 2);
    let own = Agent::of(&pair.here, "Orbit");
    until(|| own.browser("status").1 == "available\n");
    assert_eq!(own.list().len(), 1);

    // Closed by a slip, it opens again in the same browser.
    let (key, number, _) = pages(&mut app).into_iter().find(|(_, number, _)| *number != blank).unwrap();
    assert_eq!(page_tabs(&mut app).1, key);
    app.click(&format!("button {key}.close"));
    until(|| done(&mut app).contains(&format!("close {number}")));
    app.ask("command 60");
    let again = format!("reopen {} @studio", agent.id);
    until(|| done(&mut app).contains(&again) || shown(&mut app).len() == 2);
    until(|| agent.list().len() == 2);

    let told = app.ask("page computers");
    assert!(told.contains("\"name\":\"studio\"") && !told.contains("\"name\":\"local\""), "{told}");
    let port: u16 = told.split("\"door\":").nth(1).unwrap().split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap();
    let mut knocks = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
    knocks.set_read_timeout(Some(PATIENCE)).unwrap();
    let _ = knocks.write_all(&[5, 1, 0]);
    let mut said = Vec::new();
    let _ = knocks.read_to_end(&mut said);
    assert!(said.is_empty(), "{said:?}");
}

/// A stream of the link to studio, as the window opens one.
fn stream(pair: &Pair) -> UnixStream {
    let link = std::fs::read_dir(pair.here.0.join("r")).unwrap().flatten().find_map(|file| {
        let name = file.file_name().into_string().unwrap();
        let is = file.file_type().unwrap().is_socket() && name.starts_with('b') && name.split_once('.').is_some_and(|(_, link)| link.len() == 12);
        is.then(|| UnixStream::connect(file.path()).ok()).flatten()
    });
    let stream = link.expect("no socket of the link");
    stream.set_read_timeout(Some(PATIENCE)).unwrap();
    stream
}

/// The next that is answered on a stream.
fn hears(stream: &mut UnixStream) -> Vec<u8> {
    let mut length = [0; 4];
    stream.read_exact(&mut length).unwrap();
    let mut answer = vec![0; u32::from_le_bytes(length) as usize];
    stream.read_exact(&mut answer).unwrap();
    answer
}

/// Text as the wire has it: its length first.
fn field(bytes: &[u8]) -> Vec<u8> {
    [&(bytes.len() as u32).to_le_bytes()[..], bytes].concat()
}

/// Asks for a connection from studio to there, as the window's door does for a
/// page, with the address right behind the request.
fn goes_out(pair: &Pair, host: &str, port: u16) -> (UnixStream, String) {
    let mut stream = stream(pair);
    let whereto = [&(host.len() as u16).to_be_bytes()[..], host.as_bytes(), &port.to_be_bytes()].concat();
    stream.write_all(&[field(&[&[44][..], &field(b"moonship-reach:1")].concat()), whereto].concat()).unwrap();
    let answer = hears(&mut stream);
    (stream, String::from_utf8_lossy(&answer).into_owned())
}

/// What such a page loads goes over the link to whatever it names, as the other
/// computer knows it, and comes back whole.
#[test]
fn what_a_page_loads_goes_out_from_its_computer_over_the_link() {
    let pair = Pair::new();
    let server = super::servers::Server::on(0, &pair);
    let go = |host: &str, port: u16| goes_out(&pair, host, port);
    for host in ["localhost", "127.0.0.1"] {
        let (mut line, answer) = go(host, server.port);
        assert_eq!(answer.len(), 1, "{answer:?}");
        line.write_all(b"GET /film HTTP/1.0\r\n\r\n").unwrap();
        let mut film = String::new();
        line.read_to_string(&mut film).unwrap();
        let (_, film) = film.split_once("\r\n\r\n").unwrap();
        assert_eq!((film.len(), film.trim_end_matches('Z')), (512_005, "/film"));
    }
    assert!(go("no.such.name.invalid", 80).1.contains("Cannot find this address"));
    // The link is still the one it was.
    pair.run(&["--on", "studio", "projects", "list"]);
    assert_eq!(std::fs::read_to_string(pair.here.0.join("connections")).unwrap().lines().count(), 1);
}

/// A Moonship of before this passes on whatever a program of its computer says
/// of pages, as it knows no such word. So studio takes a window's words, and
/// lets anything go out, only where the other end says that it judges who
/// asks. A server of the person's work is anyone's to look at, as before.
#[test]
fn an_end_that_does_not_judge_who_asks_shows_no_page_of_another_computer_and_goes_nowhere_from_it() {
    let pair = Pair::new();
    let server = super::servers::Server::on(0, &pair);
    let begins = |pair: &Pair| {
        let words = ["window", "4f", "9c", "MacBook", "over"];
        let said: Vec<u8> = words.iter().flat_map(|word| field(word.as_bytes())).collect();
        let mut stream = stream(pair);
        stream.write_all(&field(&[&[76][..], &(words.len() as u32).to_le_bytes(), &said, &field(b"")].concat())).unwrap();
        let answer = hears(&mut stream);
        (stream, String::from_utf8_lossy(&answer).into_owned())
    };
    let done = "\x03";
    assert_eq!((begins(&pair).1.as_str(), goes_out(&pair, "localhost", server.port).1.as_str()), (done, done));

    std::fs::write(pair.here.0.join("gates"), "3").unwrap();
    pair.run(&["bridge", "reconnect", "studio"]);
    for (_, answer) in [begins(&pair), goes_out(&pair, "localhost", server.port)] {
        assert!(answer.ends_with("The computer you connect from has an older Moonship: update Moonship there to use the browser of this one."), "{answer:?}");
    }
    if !super::servers::can_look() {
        return;
    }
    let out = pair.there.command(&["open", "--", "sleep", "600"]).current_dir(pair.there.0.join("Atlas")).output().unwrap();
    assert!(out.status.success(), "{out:?}");
    // The list, whose one row ends with what the server is asked for by.
    let service = found(|| {
        let mut stream = stream(&pair);
        stream.write_all(&field(&[43])).unwrap();
        assert_eq!(hears(&mut stream), done.as_bytes());
        let rows = hears(&mut stream);
        (rows.len() > 21).then(|| rows[rows.len() - 16..].to_vec())
    });
    let mut stream = stream(&pair);
    stream.write_all(&field(&[&[44][..], &field(&service.expect("no server was listed"))].concat())).unwrap();
    assert_eq!(hears(&mut stream), done.as_bytes());
    stream.write_all(b"GET /release HTTP/1.0\r\n\r\n").unwrap();
    let mut said = String::new();
    stream.read_to_string(&mut said).unwrap();
    assert!(said.ends_with("\r\n\r\nOK"), "{said}");
}

/// A page stands open on studio's own screen, where nobody sits. Here the
/// browser's tab says where it is, and a press on it has the page here: it opens
/// at its address, the window there lets go of it, and its agent goes on by the
/// same number. There it is a quiet one now, and closed there it is gone here.
#[test]
fn a_page_on_the_other_computers_own_screen_is_told_of_here_and_comes_over_with_a_press() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = both(&pair);
    app.ask("page on");
    app.ask("resize 1600 900");
    // This window numbers its pages otherwise from here on.
    app.add_tab("Browser");
    until(|| pages(&mut app).len() == 1);
    let mut there = App::start(&pair.there, &["app", "--control"]);
    there.ask("page on");
    there.ask("resize 1600 900");
    there.back_to("local.Orbit");
    there.click(&format!("tab {}", agent.id));
    until(|| tabs(&mut there).1 == agent.id);
    there.ask("commit :");
    until(|| agent.browser("status").1 == "available\n");
    let (number, place) = agent.opens("http://localhost:3000/console");
    assert_eq!(place, "");
    until(|| shown(&mut there) == [(number.clone(), "tab |".to_owned())]);
    there.ask(&format!("page title {number} Console"));

    app.back_to("studio.Orbit");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    until(|| quiet(&mut app).len() == 1);
    let (_, tip) = quiet(&mut app).remove(0);
    assert!(tip.starts_with("Open on ") && !tip.contains("typed"), "{tip}");
    assert!(tabs(&mut app).0.last().is_some_and(|tab| tab == BROWSER) && shown(&mut app).is_empty(), "{}", app.scene());
    until(|| app.menu_of("tab-browser strip").first().is_some_and(|row| row == "Open “Console” Here"));
    assert_eq!(app.menu()[1..], ["New Page", "Browser Settings…", "Close Browser"]);
    // What was typed in it stays there: that is said before the press.
    there.ask(&format!("page typed {number}"));
    until(|| quiet(&mut app).first().is_some_and(|(_, tip)| tip.ends_with(" · What was typed in it stays there")));
    // The keys that go through the tabs leave it where it is.
    for _ in 0..4 {
        app.ask("command 3");
    }
    app.still();
    assert_eq!(quiet(&mut app).len(), 1);

    // Pressed twice, as many do, it opens once.
    let [x, y, w, h] = rect_of(&app.scene(), "tab-browser strip ");
    let press = format!("click {} {}", x + w / 2, y + h / 2);
    app.at_once(&[press.clone(), press]);
    until(|| shown(&mut app).len() == 1 && quiet(&mut app).is_empty());
    let (here, _) = shown(&mut app).remove(0);
    until(|| shown(&mut there).is_empty() && done(&mut there).contains(&format!("drop {number}")));
    app.still();
    assert!(here != number && done(&mut app).matches(&format!("open-in @studio {} http://localhost:3000/console", agent.id)).count() == 1, "{}", done(&mut app));
    assert_eq!(agent.told(&format!("text {number}")), format!("{} text {here}\n", agent.id));
    let list = agent.told("list");
    assert!(list.contains(&format!("{{\"page\":{number},")) && list.contains("\"window\":\""), "{list}");

    until(|| quiet(&mut there).len() == 1);
    there.menu_of("tab-browser strip");
    there.choose("Close Browser");
    until(|| shown(&mut app).is_empty() && quiet(&mut there).is_empty());
    until(|| agent.list().is_empty());
}

/// Studio goes away for a while: its page stays in sight and says so over
/// itself, and what an agent there asks of it is answered with where it is.
/// Once studio is back the page goes on, and the agent by the same number.
#[test]
fn a_page_whose_computer_is_away_stays_in_sight_and_goes_on_by_its_number_once_that_is_back() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    let name = agent.seen();
    let (number, _) = agent.opens("http://localhost:3000/flights");
    until(|| shown(&mut app).len() == 1);
    app.click("tab-browser strip");
    until(|| tabs(&mut app).1 == BROWSER);
    let gate = cut_off(&mut app, &pair);
    see(&mut app, "\npage-away ");
    let line = app.scene().lines().find(|line| line.starts_with("page-away ")).unwrap().to_owned();
    assert!(line.contains(" studio ") && shown(&mut app).len() == 1, "{line}");
    let away = format!("The window on {name} is away. The page is still open there; it answers again once the computer is back.");
    until(|| !agent.browser(&format!("text {number}")).0);
    assert_eq!(agent.refused(&format!("text {number}")), away);
    let list = agent.told("list");
    assert!(list.contains(&format!("{{\"page\":{number},")) && list.contains("\"away\":true"), "{list}");

    std::fs::write(gate, "").unwrap();
    until(|| !app.scene().contains("\npage-away "));
    until(|| agent.browser(&format!("text {number}")) == (true, format!("{} text {number}\n", agent.id)));
    until(|| done(&mut app).contains("retry studio"));
    assert_eq!(agent.list(), [&*number]);

    // The window closes for good, and its pages with it.
    drop(app.child.stdin.take());
    app.child.wait().unwrap();
    until(|| agent.browser(&format!("text {number}")).1.contains("No window of Moonship is open"));
    assert_eq!(agent.refused("open http://localhost:3000/docs"), "No window of Moonship is open that could show it. Tell the person the address: http://localhost:3000/docs");
}

/// Studio is updated while a page of its is open here, with something typed in
/// it. What the window keeps with it for its pages goes over to the next link
/// as all else does: nothing happens to the page, whatever the agent there asks
/// of it meanwhile is answered, by the same number, and the link of before
/// ends.
#[test]
fn the_pages_of_another_computer_go_on_as_the_link_to_it_begins_anew() {
    let (pair, update) = Pair::updated_from("0.42", Default::default(), 200);
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    let (number, _) = agent.opens("http://localhost:3000/flights");
    until(|| shown(&mut app).len() == 1);
    app.ask(&format!("page typed {number}"));
    let (before, was, stands) = (dials(&pair), done(&mut app), pages(&mut app));
    let asks = format!("text {number}");
    let says = (true, format!("{} {asks}\n", agent.id));
    assert_eq!(agent.browser(&asks), says);
    // Not a look at which version is there now, which dials by itself.
    let link = before.iter().rev().find(|pid| runs(pid)).unwrap();
    update();
    let began = std::time::Instant::now();
    while runs(link) {
        assert!(began.elapsed() < PATIENCE, "the link of before does not end: {}", app.scene());
        assert_eq!(agent.browser(&asks), says);
    }
    // One link took its place.
    until(|| dials(&pair)[before.len()..].iter().filter(|pid| runs(pid)).count() == 1);
    assert_eq!((agent.browser(&asks), agent.list()), (says, vec![number.clone()]));
    // All that its browser heard is that a load that broke off begins again.
    let all = done(&mut app);
    let news = all.strip_prefix(&was).unwrap_or(&all);
    assert!(news.split("\\n").all(|line| line.is_empty() || line == "retry studio"), "{news}");
    assert_eq!(pages(&mut app), stands);
    assert!(!app.scene().contains("\npage-away "), "{}", app.scene());
    let (second, _) = agent.opens("http://localhost:3000/docs");
    assert_eq!(agent.list(), [number, second]);
}

/// Two computers look at studio. What its agent opens comes to the one in
/// which its Terminal was used last, and every page has a number of its own,
/// whatever the windows call it.
#[test]
fn an_agents_page_opens_in_the_window_that_used_its_terminal_last() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = both(&pair);
    app.ask("page on");
    app.ask("resize 1600 900");
    let laptop = Client::new();
    Pair::reaches(&laptop, &pair.there, "", "");
    laptop.ok(&["bridge", "add", "studio", "dev@studio"]);
    let path = format!("{}:/usr/bin:/bin", laptop.0.display());
    let connected = laptop.command(&["bridge", "connect", "studio"]).env("PATH", &path).output().unwrap();
    assert!(connected.status.success(), "{connected:?}");
    terminal_in(&laptop, "Notes", "Notes");
    let mut other = App::launch(laptop.command(&["app", "--control"]).env("PATH", &path));
    other.ask("page on");
    other.ask("resize 1600 900");

    in_front(&mut other, "studio.Orbit", &agent);
    in_front(&mut app, "studio.Orbit", &agent);
    let (first, _) = agent.opens("http://localhost:3000/first");
    until(|| shown(&mut app).len() == 1);
    // A claim goes over the line on its own.
    other.ask("commit :");
    let mut opened = vec![first];
    until(|| {
        opened.push(agent.opens("http://localhost:3000/next").0);
        !shown(&mut other).is_empty()
    });
    let mut seen = opened.clone();
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), opened.len(), "{opened:?}");
    let mut list = agent.list();
    list.sort();
    assert_eq!(list, seen);
    // Each window has those of the other as quiet tabs.
    let last = opened.last().unwrap();
    until(|| quiet(&mut other).len() == opened.len() - 1 && quiet(&mut app).len() == 1);
    agent.told(&format!("close {last}"));
    until(|| shown(&mut other).is_empty() && quiet(&mut app).is_empty());
}

/// Nobody has a window open that could show it: the agent is told to hand the
/// address on. A Moonship of before, which tells its Core nothing of pages,
/// is asked itself, as it always was.
#[test]
fn without_a_window_an_agent_is_told_to_hand_on_the_address_and_a_window_of_before_is_asked_itself() {
    let host = Client::new();
    let agent = Agent::of(&host, "Orbit");
    assert_eq!(agent.refused("open --background http://localhost:3000/a?b=c"), "No window of Moonship is open that could show it. Tell the person the address: http://localhost:3000/a?b=c");
    assert_eq!(agent.refused("list"), "No window of Moonship is open.");
    let socket = std::os::unix::net::UnixListener::bind(host.0.join("r/browser.sock")).unwrap();
    let asked = std::thread::spawn(move || {
        let (mut stream, _) = socket.accept().unwrap();
        let mut asked = String::new();
        stream.read_to_string(&mut asked).unwrap();
        stream.write_all(&[0, 0, 0, 0, 7]).unwrap();
        stream.write_all(b"500001\n").unwrap();
        asked
    });
    assert_eq!(agent.told("open --background http://localhost:3000/"), "500001\n");
    assert_eq!(asked.join().unwrap(), format!("{}\0open\0--background\0http://localhost:3000/", agent.id));
}

/// The computer over there is of before this: its workspaces have no browser
/// of its own here, and a link to its server opens as it did, brought to this
/// computer.
#[test]
fn a_computer_whose_moonship_knows_nothing_of_it_is_as_it_was() {
    let pair = Pair::earlier("0.42");
    let mut app = both(&pair);
    app.ask("page on");
    app.ask("resize 1600 900");
    app.back_to("studio.Orbit");
    until(|| app.row("studio.Orbit").is_some_and(|row| row.front));
    app.still();
    assert!(!app.new_tab().contains(&"Browser".to_owned()));
    app.ask("command 84");
    assert!(!app.ask("page computers").contains("studio"), "{}", app.ask("page computers"));
}

/// A page of studio goes into the person's own browser with "Profile": it is a
/// page of this computer from then on, and studio's agents have it no more.
/// Studio is removed: its other pages close, and what they kept goes.
#[test]
fn a_page_taken_into_ones_own_profile_is_lost_to_its_computer_and_a_removed_computer_takes_its_pages_along() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    let numbers = ["a", "b"].map(|path| agent.opens(&format!("http://localhost:3000/{path}")).0);
    until(|| shown(&mut app).len() == 2 && app.scene().contains("profile=@studio"));
    let key = pages(&mut app).into_iter().find(|(_, number, _)| *number == numbers[0]).unwrap().0;
    app.click("tab-browser strip");
    see(&mut app, &format!("\npage-tab {key} "));
    app.click(&format!("page-tab {key}"));
    until(|| page_tabs(&mut app).1 == key);
    // Studio's own profiles stand first, and the person's under them.
    app.menu_from(&format!("button {key}.page-profile"));
    let (this, here) = if cfg!(target_os = "macos") { ("This Mac", "this Mac") } else { ("This Computer", "this computer") };
    see(&mut app, &format!(" On {this}\n"));
    let scene = app.scene();
    assert!(scene.lines().any(|line| line.starts_with("menu-caption ") && line.ends_with(" On studio")), "{scene}");
    let rows: Vec<String> = scene.lines().filter(|line| line.starts_with("menu-row ") && line.ends_with(" Default")).map(|line| line.split(' ').take(2).collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(rows.len(), 2, "{scene}");
    app.click(&rows[1]);
    until(|| agent.list() == [&*numbers[1]]);
    assert_eq!(agent.refused(&format!("text {}", numbers[0])), "No such page. Use browser list for open pages.");
    until(|| app.scene().contains(&format!("\nbrowser-page {key} profile=default ")));
    until(|| app.scene().contains(&format!(" The page goes out from {here} now, and studio’s agents do not see it.")));
    assert_eq!(shown(&mut app).len(), 2);

    // It is in front, and its rows stay until one goes elsewhere. Its pages
    // close at once all the same, also the one that was taken out of its
    // browser: there is no other list for it. And what it kept here goes.
    let mut both: Vec<String> = shown(&mut app).iter().map(|(number, _)| format!("drop {number}")).collect();
    both.sort();
    assert_eq!(both.len(), 2, "{both:?}");
    pair.run(&["bridge", "remove", "studio"]);
    let drops = |app: &mut App| {
        let mut all: Vec<String> = done(app).split("\\n").filter(|line| line.starts_with("drop ")).map(str::to_owned).collect();
        all.sort();
        all
    };
    assert!(comes(|| drops(&mut app) == both), "{both:?}\n{}", done(&mut app));
    let told = |app: &mut App| app.ask("page computers");
    assert!(comes(|| !told(&mut app).contains("Computer-")), "{}\n{}", told(&mut app), done(&mut app));
    app.back_to("local.Orbit");
    until(|| app.row("studio.Orbit").is_none());
    assert_eq!(drops(&mut app), both);
}

/// Settings › Browser has studio's browser under the person's own profiles,
/// with its pages and the one thing to do with it. Cleared, its page opens
/// again in its place, signed out, and what is the person's own is let alone.
/// Its row goes with a computer that is removed, also while one looks at it.
#[test]
fn settings_has_the_browser_of_another_computer_which_is_cleared_there_and_goes_with_it() {
    let pair = Pair::new();
    let agent = Agent::of(&pair.there, "Orbit");
    let mut app = at(&pair, &agent);
    app.back_to("local.Orbit");
    until(|| shown(&mut app).len() == 1);
    let own = shown(&mut app).remove(0).0;
    in_front(&mut app, "studio.Orbit", &agent);
    let (number, place) = agent.opens("http://localhost:3000/flights");
    assert!(!place.is_empty());
    until(|| shown(&mut app).len() == 1);
    let folder = |app: &mut App| {
        let told = app.ask("page computers");
        told.split("\"folder\":\"").nth(1).unwrap_or_else(|| panic!("{told}")).split('"').next().unwrap().to_owned()
    };
    let was = folder(&mut app);

    app.ask("command 370");
    see(&mut app, " Other Computers\n");
    see(&mut app, "\nbrowser-button row-default ");
    app.click("browser-button row-@studio");
    see(&mut app, "\nbrowser-button clear ");
    let scene = app.scene();
    assert!(scene.contains(" chosen=@studio"), "{scene}");
    // It is no profile: it has no name of the person's, takes no pages of
    // projects and no sign-ins, and is not deleted.
    for other in ["browser-field name", "browser-button new-pages", "browser-button projects", "browser-button import", "browser-button delete"] {
        assert!(!scene.contains(&format!("\n{other} ")), "{other}: {scene}");
    }
    app.click("browser-button clear");
    see(&mut app, "Clear the data of studio’s browser?");
    see(&mut app, "Its page stays open, signed out.");
    see(&mut app, "Sign-ins of a browser on studio itself stay.");
    app.click("browser-clear clear");
    // Its page opened anew, and is the same one to the agent.
    until(|| matches!(&pages(&mut app)[..], [(_, now, _)] if *now != number));
    until(|| agent.list() == [&*number]);
    // What it kept went with its folder: it has another one.
    until(|| !app.ask("page computers").contains(&was));
    assert_ne!(folder(&mut app), was);

    // Its page is where it was, and the person's own is the same one still.
    in_front(&mut app, "studio.Orbit", &agent);
    until(|| shown(&mut app).iter().map(|(_, place)| place.as_str()).eq(["tab |"]));
    app.back_to("local.Orbit");
    until(|| shown(&mut app).iter().map(|(number, _)| number).eq([&own]));

    app.ask("command 370");
    see(&mut app, "\nbrowser-button row-@studio ");
    app.click("browser-button row-@studio");
    see(&mut app, " chosen=@studio");
    pair.run(&["bridge", "remove", "studio"]);
    until(|| !app.scene().contains("\nbrowser-button row-@studio "));
    // The page follows the list as it is drawn next.
    see(&mut app, " chosen=default");
    assert!(!app.scene().contains("\nbrowser-caption "), "{}", app.scene());
}
