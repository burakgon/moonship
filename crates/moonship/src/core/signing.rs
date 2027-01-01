//! The Core's side of a sign-in that a window shows on its page (ADR 0070):
//! the agent's own program signs in on this computer, in the home and with
//! the variables of the profile, in a Terminal laid aside as an update's
//! is: in no list, no count and no question. Who looks at it sees the
//! program itself and types into it; nothing of what it asks or is given
//! is read or kept here. It goes as the window says so, or once nobody has
//! looked at it for a while.

use super::*;

/// The timer that looks whether anybody still looks at one.
pub(super) const TIMER: usize = (1 << 39) + 2;
const LOOKS_EVERY: Duration = Duration::from_secs(30);
/// How long one is kept that nobody looks at, as where the way to the
/// window was cut: longer than a code to type on a page is good for.
const KEPT: Duration = Duration::from_secs(16 * 60);

#[derive(Default)]
pub(super) struct Signing {
    list: Vec<Sign>,
    armed: bool,
    owner: restore::Owner,
}

/// A sign-in under way: its Terminal, the profile it is of, and when it was
/// looked at last.
struct Sign {
    terminal: u32,
    profile: String,
    looked: Instant,
}

impl Signing {
    /// Where the Terminals of theirs are named, beside Restore's file: a
    /// Core that takes over from this one keeps them aside too.
    pub(super) fn path() -> Option<PathBuf> {
        restore::path().map(|path| path.with_file_name("sign-ins"))
    }

    pub(super) fn load(owner: restore::Owner) -> Signing {
        let text = Self::path().and_then(|path| sys::small_text(&path, 1 << 16)).unwrap_or_default();
        Signing { list: Self::read(&text, owner), armed: false, owner }
    }

    /// The file's: whose Keeper has them in its first line, then each its
    /// Terminal and its profile. Those of another Keeper are gone with it.
    fn read(text: &str, owner: restore::Owner) -> Vec<Sign> {
        let mut lines = text.lines();
        if lines.next() != Some(format!("{} {}", owner.0, owner.1).as_str()) {
            return Vec::new();
        }
        let sign = |line: &str| line.split_once(' ').and_then(|(terminal, profile)| Some(Sign { terminal: terminal.parse().ok()?, profile: profile.to_owned(), looked: Instant::now() }));
        lines.filter_map(sign).collect()
    }

    fn text(&self) -> String {
        let each: String = self.list.iter().map(|sign| format!("{} {}\n", sign.terminal, sign.profile)).collect();
        format!("{} {}\n{each}", self.owner.0, self.owner.1)
    }

    fn keep(&self) {
        let Some(path) = Self::path() else { return };
        let kept = if self.list.is_empty() { std::fs::remove_file(&path).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) } else { restore::write(&path, self.text().as_bytes()) };
        if let Err(reason) = kept {
            eprintln!("moonship: {}: {reason}", path.display());
        }
    }

    pub(super) fn hides(&self, id: u32) -> bool {
        self.list.iter().any(|sign| sign.terminal == id)
    }
}

/// The words that have `agent`'s own program sign in, `address` offered on
/// the page it leads to where the program takes one; none for an agent
/// whose login does not follow its home.
pub(crate) fn words(agent: Agent, address: &str) -> Option<Vec<String>> {
    let own = |words: &[&str]| words.iter().map(|word| (*word).to_owned()).collect::<Vec<_>>();
    match agent {
        Agent::Claude => {
            let mut words = own(&["auth", "login"]);
            if address.contains('@') && !address.starts_with('-') && !address.contains(|c: char| c.is_whitespace() || c.is_control()) {
                words.extend(own(&["--email", address]));
            }
            Some(words)
        }
        // A code to type on a page, which any computer can open: its other
        // way leads back to a port of its own computer.
        Agent::Codex => Some(own(&["login", "--device-auth"])),
        _ => None,
    }
}

impl Core {
    /// Whether nobody sees Terminal `id`: an update's or a sign-in's, laid
    /// aside.
    pub(super) fn aside(&self, id: u32) -> bool {
        self.updates.hides(id) || self.signing.hides(id)
    }

    /// `sign-in ID [ADDRESS]` begins the sign-in of a profile here, or goes
    /// on with the one under way, also one that came through while nobody
    /// heard it: the Terminal it runs in. `sign-in-over
    /// NUMBER` ends the one in that Terminal. None for other words.
    pub(super) fn signs_in(&mut self, words: &[String]) -> Option<Result<String, String>> {
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        Some(match words.as_slice() {
            ["sign-in", id] => self.sign_in(id, ""),
            ["sign-in", id, address] => self.sign_in(id, address),
            ["sign-in-over", terminal] => match terminal.parse().ok().filter(|id| self.signing.hides(*id)) {
                Some(terminal) => {
                    self.sign_in_over(terminal);
                    Ok("{}".to_owned())
                }
                // It went before this came.
                None => Ok("{}".to_owned()),
            },
            _ => return None,
        })
    }

    fn sign_in(&mut self, id: &str, address: &str) -> Result<String, String> {
        let goes = |t: &Terminal| t.exit_status.map_or(!t.ended, |status| status == 0);
        if let Some(sign) = self.signing.list.iter_mut().find(|sign| sign.profile == id && self.terminals.get(&sign.terminal).is_some_and(goes)) {
            sign.looked = Instant::now();
            return Ok(format!(r#"{{"terminal":{}}}"#, sign.terminal));
        }
        let profile = crate::profiles::read().known(id).ok_or_else(|| format!("There is no profile called {id} on this computer."))?;
        let agent = profile.agent;
        let words = words(agent, address).ok_or_else(|| format!("{} signs in by itself: start it in a Terminal.", agent.title()))?;
        profile.whole()?;
        let program = profile.runs().or_else(|| agent.program()).ok_or_else(|| format!("{} is not installed on this computer.", agent.title()))?;
        let program = program.to_str().ok_or("Its program's path is not UTF-8.")?.to_owned();
        let start = crate::profiles::Start { id: profile.id(), extras: String::new(), argv: Vec::new(), env: profile.environment(), home: profile.lives(), keeps: profile.keeps() };
        let home = std::env::var("HOME").ok().filter(|home| home.starts_with('/')).unwrap_or_else(|| "/".to_owned());
        let (_, _, theirs) = crate::cli::local_shell(&crate::settings::current());
        let terminal = self.next_id;
        self.make_ready(Some(&start), &[]);
        let mut env = self.environment(terminal, &home, None, &theirs, None, Some(&start));
        // The page opens where the person sits, by the address the program
        // prints: one opened here would show on a screen nobody sees, and
        // would come back to a port of this computer.
        env.retain(|(name, _)| name != "BROWSER");
        env.push(("BROWSER".to_owned(), "true".to_owned()));
        let argv = std::iter::once(program.clone()).chain(words).collect();
        self.send_keeper(&ToKeeper::Open { id: terminal, program, argv, env: env.iter().map(|(k, v)| format!("{k}={v}")).collect(), cwd: home, cols: COLS, rows: ROWS });
        self.terminals.insert(terminal, Terminal::opening());
        self.next_id += 1;
        self.signing.list.push(Sign { terminal, profile: id.to_owned(), looked: Instant::now() });
        self.signing.keep();
        self.look_at_sign_ins();
        Ok(format!(r#"{{"terminal":{terminal}}}"#))
    }

    fn sign_in_over(&mut self, terminal: u32) {
        self.close(terminal);
        self.signing.list.retain(|sign| sign.terminal != terminal);
        self.signing.keep();
    }

    /// Ends those nobody looked at for long, and forgets those that went.
    pub(super) fn look_at_sign_ins(&mut self) {
        let mut over = Vec::new();
        for sign in &mut self.signing.list {
            match self.terminals.get(&sign.terminal) {
                Some(t) if !t.viewers.is_empty() => sign.looked = Instant::now(),
                Some(_) if sign.looked.elapsed() < KEPT => {}
                _ => over.push(sign.terminal),
            }
        }
        for terminal in over {
            self.sign_in_over(terminal);
        }
        if !self.signing.list.is_empty() && !self.signing.armed {
            self.signing.armed = self.kq.after(TIMER, LOOKS_EVERY).is_ok();
        }
    }

    pub(super) fn sign_in_timer(&mut self) {
        self.signing.armed = false;
        self.look_at_sign_ins();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_agent_signs_in_by_its_own_words_and_an_address_is_never_an_option() {
        let said = |agent, address: &str| words(agent, address).map(|words| words.join(" "));
        assert_eq!(said(Agent::Claude, "alex@example.com").as_deref(), Some("auth login --email alex@example.com"));
        for address in ["", "alex", "--console@x", "alex@example.com --console"] {
            assert_eq!(said(Agent::Claude, address).as_deref(), Some("auth login"), "{address}");
        }
        assert_eq!(said(Agent::Codex, "alex@example.com").as_deref(), Some("login --device-auth"));
        assert_eq!(said(Agent::Pi, "alex@example.com"), None);
    }

    /// As 0.42.3 wrote it.
    #[test]
    fn the_sign_ins_of_0_42_read_for_the_keeper_that_had_them_and_for_no_other() {
        let file = "42 123\n7 claude@work\n8 codex\n";
        let read = |owner| Signing::read(file, owner).into_iter().map(|sign| (sign.terminal, sign.profile)).collect::<Vec<_>>();
        assert_eq!(read((42, 123)), [(7, "claude@work".to_owned()), (8, "codex".to_owned())]);
        assert_eq!(read((42, 124)), []);
    }

    #[test]
    fn a_core_that_takes_over_keeps_them_aside_and_another_keepers_are_none_of_its() {
        let mut signing = Signing { owner: (77, 12), ..Signing::default() };
        signing.list.push(Sign { terminal: 9, profile: "claude@work".to_owned(), looked: Instant::now() });
        let read = |owner| Signing::read(&signing.text(), owner).into_iter().map(|sign| (sign.terminal, sign.profile)).collect::<Vec<_>>();
        assert_eq!(read((77, 12)), [(9, "claude@work".to_owned())]);
        assert_eq!(read((77, 13)), []);
        assert!(signing.hides(9) && !signing.hides(8));
    }
}
