//! Sign-ins of both agents from the press to the list, with `agent.pl` in
//! their place and the test as the person's browser.

use super::*;
use crate::mcp_list::told::{self, Standing, Told};
use crate::mcp_list::{List, Runs};
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};

const SHORT: Within = Within { person: crate::patience::PATIENCE, agent: crate::patience::PATIENCE, turn: Duration::from_millis(300), finish: Duration::from_secs(20), look: Duration::from_millis(20) };
const EVERY: [(&str, &str); 3] = [("claude", "claude"), ("claude", "claude@work"), ("codex", "codex")];

/// A computer with the two agents, three profiles and a list with one server
/// that asks for a sign-in; it goes with the test.
struct Lab {
    folder: PathBuf,
    how: &'static str,
    within: Within,
}

impl Lab {
    fn new(how: &'static str) -> Lab {
        let mut seed = [0; 8];
        crate::sys::random(&mut seed).unwrap();
        let folder = std::env::temp_dir().join(format!("moonship-sign-{:016x}", u64::from_le_bytes(seed)));
        for (_, profile) in EVERY {
            std::fs::create_dir_all(folder.join(profile)).unwrap();
        }
        std::fs::create_dir(folder.join("run")).unwrap();
        std::fs::write(folder.join("agent.pl"), include_str!("agent.pl")).unwrap();
        let lab = Lab { folder, how, within: SHORT };
        let mut server = Server::new("issues", Runs::Address("https://mcp.issues.example/mcp".into()));
        server.values = vec![("X-Team".into(), "team_ofMine123456".into())];
        server.tried = Some(Tried { at: 5, answered: Answered::SignIn, why: String::new(), said: String::new(), version: String::new(), tools: Vec::new() });
        crate::mcp_list::update_at(&lab.list(), |list: &mut List| {
            list.own.insert("codex".into(), true);
            list.add(server)?;
            list.add(Server::new("files", Runs::Command(vec!["files-mcp".into()])))
        })
        .unwrap();
        lab
    }

    fn list(&self) -> PathBuf {
        self.folder.join("mcp-servers")
    }

    fn here(&self) -> Here {
        let agent = |agent: Agent, profiles: &[&str]| told::Agent { id: agent.name().into(), title: agent.title().into(), how: asked::how(agent), signs: asked::signs(agent), profiles: profiles.iter().map(|id| ((*id).to_owned(), String::new())).collect(), ..told::Agent::default() };
        Here { agents: vec![agent(Agent::Claude, &["claude", "claude@work"]), agent(Agent::Codex, &["codex"]), agent(Agent::Pi, &["pi"])], ..Here::default() }
    }

    fn try_ask(&self, words: &[&str]) -> Result<String, String> {
        let (folder, how) = (self.folder.clone(), self.how);
        let open = move |server: &Server, profile: &str, pressed: bool| {
            let (agent, home) = (Agent::offered(profile.split('@').next().unwrap()).unwrap(), folder.join(profile));
            let mut command = Command::new("perl");
            command.arg(folder.join("agent.pl")).env("HOW", how).env_remove("CLAUDE_CONFIG_DIR").env_remove("CODEX_HOME").env(crate::profiles::home_variable(agent).unwrap(), &home);
            open_as(server, agent, command, Some(home), &folder.join("run"), pressed)
        };
        asked_with(&self.list(), words, &self.here(), &(Arc::new(open) as Open), self.within)
    }

    fn ask(&self, words: &[&str]) -> Signing {
        Signing::parse(&self.try_ask(words).unwrap()).unwrap()
    }

    fn told(&self, words: &[&str]) -> Told {
        Told::parse(&self.try_ask(words).unwrap()).unwrap()
    }

    /// Presses Sign In: where the browser is to go, and the port it comes
    /// back to.
    fn press(&self, agent: &str, profile: &str) -> (String, u16) {
        match self.ask(&["signin", "issues", agent, profile]) {
            Signing::Waiting { url, port, left } => {
                assert!((1..=crate::patience::PATIENCE.as_secs()).contains(&left), "{left}");
                (url, port)
            }
            other => panic!("{other:?}"),
        }
    }

    /// Asks until the sign-in is over, as the page does.
    fn until_over(&self, agent: &str, profile: &str) -> Signing {
        loop {
            match self.ask(&["signed", "issues", agent, profile]) {
                Signing::Waiting { .. } => {}
                over => return over,
            }
        }
    }

    /// What the agent of `profile` was started with and asked.
    fn asked(&self, profile: &str) -> Vec<String> {
        std::fs::read_to_string(self.folder.join(profile).join("asked")).unwrap_or_default().lines().map(str::to_owned).collect()
    }

    /// Nothing that was started runs, and no folder of it is left.
    fn assert_nothing_stays(&self) {
        let until = crate::patience::patience();
        let begun = || EVERY.iter().flat_map(|(_, profile)| self.asked(profile)).filter_map(|line| line.strip_prefix("begun ")?.split(' ').next()?.parse().ok()).collect::<Vec<crate::sys::Pid>>();
        while std::fs::read_dir(self.folder.join("run")).unwrap().next().is_some() || begun().into_iter().any(|pid| crate::sys::process(pid).is_some()) {
            assert!(Instant::now() < until, "something of a sign-in stays");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Lab {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The browser, sent back to `port` of this computer: the page it ends on.
fn browser(port: u16, path: &str) -> String {
    let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
    write!(stream, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut page = String::new();
    stream.read_to_string(&mut page).unwrap();
    page
}

/// Where the browser of a sign-in at `url` ends, once the person is done.
fn ending(url: &str) -> String {
    format!("{}?code=c0de_ofTheService&state=s1", comes_back(url).unwrap())
}

#[test]
fn a_press_and_the_browser_sign_each_agent_in_and_the_list_says_so_with_the_tools() {
    let lab = Lab::new("");
    for (agent, profile) in EVERY {
        let (url, port) = lab.press(agent, profile);
        assert!(url.starts_with("https://login.example/authorize?") && port > 0, "{url} {port}");
        // A second press is the same sign-in, and so is another window's.
        assert_eq!(lab.press(agent, profile), (url.clone(), port));
        assert!(matches!(lab.ask(&["signed", "issues", agent, profile]), Signing::Waiting { .. }));
        assert!(browser(port, &ending(&url)[format!("http://{}", crate::mcp_list::host(&ending(&url)).unwrap()).len()..]).starts_with("HTTP/1.1 200"));
        assert_eq!(lab.until_over(agent, profile), Signing::Signed, "{profile}");
        let told = lab.told(&["signed", "issues"]);
        let server = told.server("issues").unwrap();
        let used = server.used.iter().find(|used| used.agent == agent).unwrap();
        assert!(used.signed.contains(&(profile.to_owned(), true)), "{used:?}");
        assert_eq!((server.version.as_str(), server.answered), ("2.4.1", Some(Answered::SignIn)));
        let mut tools: Vec<(&str, &str)> = server.tools.iter().map(|tool| (tool.name.as_str(), tool.about.as_str())).collect();
        tools.sort_unstable();
        assert_eq!(tools, [("add_issue", "Adds one"), ("list_issues", "Lists issues")]);
    }
    let told = lab.told(&["signed", "issues"]);
    assert_eq!(told.standing(told.server("issues").unwrap()), Standing::Works(2));
    // Signed in already: a press says so.
    assert_eq!(lab.ask(&["signin", "issues", "codex", "codex"]), Signing::Signed);
    lab.assert_nothing_stays();
}

#[test]
fn what_an_agent_was_told_of_the_tools_is_plain_and_has_no_key() {
    let lab = Lab::new("odd");
    std::fs::write(lab.folder.join("claude/signed"), "").unwrap();
    assert_eq!(lab.ask(&["signin", "issues", "claude", "claude"]), Signing::Signed);
    let told = lab.told(&["signed", "issues"]);
    let tools: Vec<(&str, &str)> = told.server("issues").unwrap().tools.iter().map(|tool| (tool.name.as_str(), tool.about.as_str())).collect();
    assert_eq!(tools, [("list_issues", "Those of ••••••••.")]);
    lab.assert_nothing_stays();
}

#[test]
fn claude_code_signs_in_to_what_its_chats_and_terminals_are_given_and_reads_no_value() {
    let lab = Lab::new("");
    lab.press("claude", "claude");
    let asked = lab.asked("claude");
    for word in ["--strict-mcp-config", "--no-session-persistence", "--tools  ", "disableAllHooks"] {
        assert!(asked[0].contains(word), "{asked:?}");
    }
    // It notes the folder it runs in as a project: always the same one.
    assert_eq!(asked[1], "in /");
    // The very entry, as it keeps the sign-in under that: with a value in it
    // a chat and a Terminal would not be signed in.
    let given = asked.iter().find_map(|line| line.strip_prefix("given ")).and_then(J::parse).unwrap();
    let server = crate::mcp_list::read_at(&lab.list()).unwrap().of("issues").cloned().unwrap();
    assert_eq!(given.get("issues"), Some(&crate::mcp_list::given::claude_entry(&server)));
    assert!(given.get("issues").unwrap().get("headers").is_none());
    assert!(!asked.join("\n").contains("team_ofMine123456"), "{asked:?}");
    lab.ask(&["finish", "issues", "claude", "claude"]);
    lab.assert_nothing_stays();
}

#[test]
fn an_address_that_is_pasted_ends_it_and_a_wrong_one_does_not() {
    let lab = Lab::new("");
    for (agent, profile) in [("claude", "claude"), ("codex", "codex")] {
        let (url, port) = lab.press(agent, profile);
        let whole = ending(&url);
        let elsewhere = whole.replace(&port.to_string(), &(port ^ 1).to_string());
        for wrong in ["", "issues", whole.split('?').next().unwrap(), &elsewhere, &whole.replace("/callback", "/other"), &whole.replace("127.0.0.1", "mcp.example").replace("localhost", "mcp.example"), &whole.replace("s1", "s2")] {
            let said = lab.try_ask(&["finish", "issues", agent, profile, wrong]);
            // The last one only the agent can know.
            assert!(said.as_ref().is_err_and(|why| !why.contains("c0de")), "{agent} {wrong}: {said:?}");
        }
        assert!(matches!(lab.ask(&["signed", "issues", agent, profile]), Signing::Waiting { .. }));
        // As a browser gives it: with a space around it, or without its scheme.
        let copied = if agent == "claude" { format!(" {whole}\n") } else { whole["http://".len()..].to_owned() };
        assert_eq!(lab.ask(&["finish", "issues", agent, profile, &copied]), Signing::Signed, "{agent}");
    }
    lab.assert_nothing_stays();
}

/// The page a service names may stand with a way back of its own in it, to a
/// port where something else of the person's listens.
#[test]
fn a_sign_in_leads_to_its_agent_and_to_no_port_a_service_names() {
    use crate::bridge::preview::dialed;
    let other = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    other.set_nonblocking(true).unwrap();
    let its = other.local_addr().unwrap().port();
    for (agent, profile) in [("claude", "claude"), ("codex", "codex")] {
        let lab = Lab::new("");
        let (_, port) = lab.press(agent, profile);
        assert!(dialed(port).is_ok(), "{agent}");
        assert!(dialed(its).is_err(), "{agent}");
        lab.ask(&["finish", "issues", agent, profile]);

        // Both stand there: which is the agent's cannot be told, and the
        // address that is pasted ends it.
        let lab = Lab::new(format!("names {its}").leak());
        let (url, port) = lab.press(agent, profile);
        assert_eq!((url.matches("redirect").count(), port), (2, 0), "{url}");
        assert!(dialed(its).is_err(), "{agent}");
        let own = url.replacen("redirect%5Furi=", "x=", 1);
        assert_eq!(lab.ask(&["finish", "issues", agent, profile, &ending(&own)]), Signing::Signed, "{agent}");

        // The service's own alone: nobody but an agent is reached there.
        let lab = Lab::new(format!("names {its} alone").leak());
        let (url, port) = lab.press(agent, profile);
        assert_eq!(port, its, "{url}");
        assert!(dialed(its).is_err(), "{agent}");
        if agent == "codex" {
            assert_eq!(lab.try_ask(&["finish", "issues", agent, profile, &ending(&url)]), Err(NOT_FINISHED.into()));
        }
        lab.ask(&["finish", "issues", agent, profile]);
        lab.assert_nothing_stays();
    }
    assert!(other.accept().is_err_and(|none| none.kind() == std::io::ErrorKind::WouldBlock), "nobody came to it");
}

#[test]
fn one_given_up_or_not_finished_says_so_and_leaves_nothing() {
    let mut lab = Lab::new("");
    for (agent, profile) in EVERY {
        lab.press(agent, profile);
        let begun = Instant::now();
        assert_eq!(lab.ask(&["finish", "issues", agent, profile]), Signing::Unsigned(String::new()));
        assert!(begun.elapsed() < Duration::from_secs(15), "{:?}", begun.elapsed());
        assert_eq!(lab.ask(&["signed", "issues", agent, profile]), Signing::Unsigned(String::new()));
    }
    lab.assert_nothing_stays();
    lab.within.person = Duration::from_secs(2);
    for (agent, profile) in EVERY {
        assert!(matches!(lab.ask(&["signin", "issues", agent, profile]), Signing::Waiting { left: 0..2, .. }));
        assert_eq!(lab.until_over(agent, profile), Signing::Unsigned(NOT_FINISHED.into()));
        // What is pasted too late.
        assert!(lab.ask(&["finish", "issues", agent, profile, "http://localhost:1/callback?code=c"]) == Signing::Unsigned(NOT_FINISHED.into()));
    }
    lab.assert_nothing_stays();
    let list = crate::mcp_list::read_at(&lab.list()).unwrap();
    assert!(list.of("issues").unwrap().signed.is_empty());
}

#[test]
fn an_agent_that_cannot_says_what_to_do() {
    let press = |how: &'static str, agent: &str| {
        let mut lab = Lab::new(how);
        lab.within.agent = Duration::from_secs(2);
        let said = lab.ask(&["signin", "issues", agent, agent]);
        lab.assert_nothing_stays();
        said
    };
    let why = |words: &str| Signing::Unsigned(words.into());
    assert_eq!(press("old", "claude"), why("Update Claude Code to sign in from here."));
    assert_eq!(press("old", "codex"), why("Update Codex to sign in from here."));
    assert_eq!(press("silent", "claude"), why("Claude Code did not answer."));
    assert_eq!(press("silent", "codex"), why("Codex did not answer within 45 seconds."));

    // The service refuses the person.
    let lab = Lab::new("denied");
    let (url, _) = lab.press("codex", "codex");
    assert_eq!(lab.ask(&["finish", "issues", "codex", "codex", &ending(&url)]), why("The sign-in was refused in the browser."));
    // The program goes away under it.
    let lab = Lab::new("ends");
    for (agent, title) in [("claude", "Claude Code"), ("codex", "Codex")] {
        let over = match lab.ask(&["signin", "issues", agent, agent]) {
            Signing::Waiting { .. } => lab.until_over(agent, agent),
            over => over,
        };
        assert_eq!(over, why(&format!("{title} ended without an answer.")));
    }
    // The browser comes back to a page of the web: no port to lead anywhere.
    let lab = Lab::new("elsewhere");
    assert_eq!(lab.press("claude", "claude").1, 0);
    lab.ask(&["finish", "issues", "claude", "claude"]);
    lab.assert_nothing_stays();
}

#[test]
fn who_is_signed_in_is_asked_quietly_once_and_kept() {
    let lab = Lab::new("");
    std::fs::write(lab.folder.join("claude@work/signed"), "").unwrap();
    std::fs::remove_dir(lab.folder.join("codex")).unwrap();
    let signed = |told: &Told, agent: &str| told.server("issues").unwrap().used.iter().find(|used| used.agent == agent).unwrap().signed.clone();
    let told = lab.told(&["signed", "issues"]);
    assert_eq!(signed(&told, "claude"), [("claude".to_owned(), false), ("claude@work".to_owned(), true)]);
    // One nobody ever used is signed in nowhere: it is not started, and its
    // folder is left for its first start to make.
    assert_eq!(signed(&told, "codex"), [("codex".to_owned(), false)]);
    assert!(!lab.folder.join("codex").exists());
    // Asked again it tells what it knows; nobody was sent to sign in.
    let asked = lab.asked("claude");
    assert_eq!(lab.told(&["signed", "issues"]), told);
    assert_eq!((lab.asked("claude"), asked.iter().filter(|line| *line == "mcp_authenticate").count()), (asked.clone(), 0));
    lab.assert_nothing_stays();

    // Turned off for an agent, or no sign-in at all: nobody is asked.
    let lab = Lab::new("");
    crate::mcp_list::update_at(&lab.list(), |list| list.switch("issues", "claude", false)).unwrap();
    lab.told(&["signed", "issues"]);
    lab.told(&["signed", "files"]);
    assert!(lab.asked("claude").is_empty() && !lab.asked("codex").is_empty());
    // A press makes the folder of a profile, for its owner alone.
    std::fs::remove_dir_all(lab.folder.join("claude")).unwrap();
    lab.press("claude", "claude");
    assert_eq!(std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(lab.folder.join("claude")).unwrap().permissions()) & 0o777, 0o700);
    lab.ask(&["finish", "issues", "claude", "claude"]);
    lab.assert_nothing_stays();
}

#[test]
fn words_that_name_no_sign_in_are_not_known() {
    let lab = Lab::new("");
    for words in [&["signin", "issues"][..], &["signin", "issues", "claude"], &["signin", "issues", "claude", "codex"], &["signin", "issues", "pi", "pi"], &["signin", "files", "claude", "claude"], &["signed", "issues", "codex", "codex", "more"], &["finish"]] {
        assert_eq!(lab.try_ask(words), Err(UNKNOWN.into()), "{words:?}");
    }
    assert_eq!(lab.try_ask(&["signin", "other", "claude", "claude"]), Err("There is no “other” in your list.".into()));
    assert!(EVERY.iter().all(|(_, profile)| lab.asked(profile).is_empty()));
}

#[test]
fn an_answer_reads_as_it_was_written_and_opens_only_the_web() {
    for signing in [Signing::Waiting { url: "https://login.example/a?b=c".into(), port: 43123, left: 287 }, Signing::Signed, Signing::Unsigned(String::new()), Signing::Unsigned(NOT_FINISHED.into())] {
        assert_eq!(Signing::parse(&signing.json()), Some(signing));
    }
    for url in ["file:///etc/passwd", "javascript:alert(1)", ""] {
        assert_eq!(Signing::parse(&Signing::Waiting { url: url.into(), port: 1, left: 1 }.json()), None);
    }
    assert_eq!(Signing::parse(r#"{"version":2,"state":"something"}"#), None);
}

#[test]
fn where_a_browser_comes_back_to_is_read_from_the_address_it_opens() {
    let url = |back: &str| format!("https://login.example/authorize?client_id=x&redirect_uri={back}&state=s");
    let back = |url: &str| comes_back(url).and_then(|back| own_place(&back)).map(|(_, port)| port);
    assert_eq!(back(&url("http%3A%2F%2Flocalhost%3A43123%2Fcallback")), Some(43123));
    assert_eq!(back(&url("http%3a%2f%2f127.0.0.1%3a1455%2fcallback%2fa1")), Some(1455));
    assert_eq!(back(&url("http://[::1]:5050/callback")), Some(5050));
    for none in ["https%3A%2F%2Fagent.example%3A443%2Fback", "http%3A%2F%2Flocalhost%2Fcallback", "http%3A%2F%2Flocalhost.example%3A80%2Fcallback", "http%3A%2F%2Flocalhost%3A99999%2F", "%zz"] {
        assert_eq!(back(&url(none)), None, "{none}");
    }
    assert_eq!(back("https://login.example/authorize?state=s"), None);
    // The page a service names may bring one of its own, however it is written.
    for brings in ["redirect_uri=http%3A%2F%2Flocalhost%3A5432%2F", "redirect%5Furi=http%3A%2F%2Flocalhost%3A5432%2F", "%72edirect_uri", "redirect_uri="] {
        let both = url("http%3A%2F%2Flocalhost%3A43123%2Fcallback");
        assert_eq!(comes_back(&both.replace("client_id=x", brings)), None, "{brings}");
        assert_eq!(comes_back(&format!("{both}&{brings}")), None, "{brings}");
    }
    assert_eq!(back(&format!("{}#&redirect_uri=x", url("http%3A%2F%2Flocalhost%3A43123%2Fcallback"))), Some(43123));
    // By its name a browser finds the computer at either of its addresses.
    let places = |back: &str| own_place(back).map(|(addresses, _)| addresses.len());
    assert_eq!((places("http://localhost:5050/callback"), places("http://127.0.0.1:5050/"), places("http://[::1]:5050/")), (Some(2), Some(1), Some(1)));

    let at = url("http%3A%2F%2F127.0.0.1%3A1455%2Fcallback%2Fa1");
    assert_eq!(pasted(&at, " http://localhost:1455/callback/a1?error=access_denied&state=s ").unwrap(), "http://localhost:1455/callback/a1?error=access_denied&state=s");
    for wrong in ["http://127.0.0.1:1455/callback/a1", "http://127.0.0.1:1455/callback/a2?code=1", "http://127.0.0.1:1456/callback/a1?code=1", "http://127.0.0.1:1455@evil.example/callback/a1?code=1", "file:///callback/a1?code=1"] {
        assert_eq!(pasted(&at, wrong), Err(NOT_THE_ONE.into()), "{wrong}");
        assert_eq!(opened_here(&at, wrong), Err(NOT_THE_ONE.into()), "{wrong}");
    }
    // An agent's own page of the web is opened by the browser alone.
    let web = url("https%3A%2F%2Fagent.example%2Fback");
    assert!(pasted(&web, "https://agent.example/back?code=1").is_ok());
    assert_eq!(opened_here(&web, "https://agent.example/back?code=1"), Err(NOT_THE_ONE.into()));
}
