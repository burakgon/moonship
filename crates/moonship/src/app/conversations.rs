//! The conversations a computer's agents keep, as it tells them: read off
//! the event loop, once each time they are looked for.
use super::connection::Connection;
use super::looked::Looked;
use super::text_field::visible;
use crate::chat::js::J;
use std::sync::mpsc;
use std::time::Instant;

/// One conversation, as `projects conversations` tells it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Conversation {
    pub agent: String,
    pub id: String,
    pub title: String,
    pub folder: String,
    /// The branch it was on, where its agent writes that down (0.51).
    pub branch: String,
    /// When it was last used, in milliseconds since 1970.
    pub used: u64,
    /// It can go on as a chat there.
    pub chat: bool,
    /// A live process outside Moonship's tabs may have it.
    pub running: bool,
    /// The Terminal of that computer it is open in.
    pub terminal: Option<u32>,
    /// The profile that keeps it, where that is not in its agent's usual
    /// home: `claude@work`. It goes on through it.
    pub profile: String,
    /// As its computer lists it: whose it is is known then, also where
    /// `profile` is empty. Of one that is known by its name alone it is not,
    /// and two accounts may each have one by that.
    pub listed: bool,
    /// It is known from Moonship's journal of the chat it was: it opens
    /// again as that chat, and in no Terminal.
    pub journal: bool,
    /// Where it went on since: this one is as it was then (0.54).
    pub went: Option<Went>,
}

/// Where a conversation went on: as another account, or on another computer,
/// by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Went {
    pub to: String,
    pub computer: bool,
}

impl Went {
    fn read(row: &J) -> Option<Went> {
        let went = row.get("wentOn")?;
        let to = went.str("to").map(|to| visible(to.trim())).filter(|to| !to.is_empty())?;
        Some(Went { to, computer: went.str("of") == Some("computer") })
    }

    /// As its row says it.
    pub fn says(&self) -> String {
        if self.computer { format!("Continues on {}", self.to) } else { format!("Goes on as {}", self.to) }
    }
}

impl Conversation {
    /// Whether it runs outside the tabs: then it is not started again.
    pub fn elsewhere(&self) -> bool {
        self.running && self.terminal.is_none()
    }

    /// Whether both are the same one of a computer, as told at two times.
    pub fn is(&self, other: &Conversation) -> bool {
        (&self.agent, &self.id) == (&other.agent, &other.id) && (self.profile == other.profile || !self.listed || !other.listed)
    }

    /// The words that say whose it is, after its agent and its id, where that
    /// is known. A computer from before 0.61 takes none of them.
    pub fn whose(&self) -> Vec<String> {
        if self.listed { vec![THROUGH.to_owned(), self.profile.clone()] } else { Vec::new() }
    }
}

/// The word before the profile, as `projects` takes it.
pub const THROUGH: &str = "through";

/// The conversations of an answer, and whose were looked through for them:
/// none of a computer that does not say it yet.
pub type Told = (Vec<Conversation>, Option<Looked>);

#[derive(Default)]
pub struct Conversations {
    pub rows: Vec<Conversation>,
    pub looked: Option<Looked>,
    pending: Option<mpsc::Receiver<Result<Told, String>>>,
    pub error: Option<String>,
    pub route: Connection,
    /// When its computer was asked.
    pub asked: Option<Instant>,
    /// It told them once those of the others showed: they come after them.
    pub late: bool,
}

impl Conversations {
    /// Asks the computer, unless it is known to be one that cannot tell.
    pub fn new(route: Connection, able: bool, wake: impl FnOnce() + Send + 'static) -> Self {
        if !able {
            return Self { error: Some(older(&route)), route, ..Self::default() };
        }
        let (tx, rx) = mpsc::channel();
        let computer = route.clone();
        let worker = std::thread::Builder::new().name("conversations".into()).spawn(move || {
            let answer = super::projects::request(&computer, &["conversations"]).map_err(|reason| match reason.as_str() {
                crate::projects::UNKNOWN => older(&computer),
                _ => reason,
            });
            if tx.send(answer.and_then(|body| read(&body).ok_or_else(|| "Could not read the conversations.".to_owned()))).is_ok() {
                wake();
            }
        });
        match worker {
            Ok(_) => Self { pending: Some(rx), route, asked: Some(Instant::now()), ..Self::default() },
            Err(_) => Self { error: Some("Could not read the conversations.".into()), route, ..Self::default() },
        }
    }

    /// Takes the answer, if it came. Whether it did.
    pub fn poll(&mut self) -> bool {
        let Some(pending) = &self.pending else { return false };
        match pending.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return false,
            Ok(Ok((rows, looked))) => (self.rows, self.looked) = (rows, looked),
            Ok(Err(reason)) => self.error = Some(reason),
            Err(mpsc::TryRecvError::Disconnected) => self.error = Some("Could not read the conversations.".into()),
        }
        self.pending = None;
        true
    }

    pub fn waits(&self) -> bool {
        self.pending.is_some()
    }

    /// One of this computer's is there no more: whether it was listed.
    pub fn leave_out(&mut self, route: &Connection, gone: &Conversation) -> bool {
        let before = self.rows.len();
        if self.route == *route {
            self.rows.retain(|c| !c.is(gone));
        }
        self.rows.len() < before
    }
}

#[cfg(test)]
impl Conversations {
    /// As they are while their computer reads them.
    pub fn waiting(answer: mpsc::Receiver<Result<Told, String>>) -> Self {
        Self { pending: Some(answer), ..Self::default() }
    }

    /// As they are once their computer told these.
    pub fn told(route: Connection, rows: Vec<Conversation>) -> Self {
        Self { route, rows, ..Self::default() }
    }
}

/// What is said where the computer's Moonship is too old to tell.
fn older(computer: &Connection) -> String {
    match computer.name() {
        "local" => "Update Moonship on this computer to resume conversations.".into(),
        name => format!("Update Moonship on {name} to resume conversations there."),
    }
}

/// The conversations of an answer, as many as are whole.
pub fn read(body: &str) -> Option<Told> {
    let told = J::parse(body)?;
    (told.num("version") == Some(1.0)).then_some(())?;
    Some((told.arr("conversations").iter().filter_map(row).collect(), Looked::read(&told)))
}

/// One conversation of an answer, if it is whole.
pub fn row(row: &J) -> Option<Conversation> {
    let text = |key| row.str(key).filter(|text| !text.chars().any(char::is_control)).map(str::to_owned);
    let terminal = row.num("terminal").filter(|n| *n >= 1.0 && *n <= f64::from(u32::MAX)).map(|n| n as u32);
    Some(Conversation {
        agent: text("agent")?,
        id: text("id")?,
        title: text("title").filter(|title| !title.is_empty())?,
        folder: text("folder")?,
        branch: text("branch").unwrap_or_default(),
        used: row.num("used").filter(|n| *n >= 0.0)? as u64,
        chat: row.flag("chat"),
        running: row.flag("running"),
        terminal,
        profile: text("profile").unwrap_or_default(),
        listed: true,
        journal: row.flag("journal"),
        went: Went::read(row),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_computer_tells_is_read_and_what_is_not_whole_is_left_out() {
        let body = r#"{"version":1,"conversations":[{"agent":"claude","id":"a","title":"Fix \"it\" 🚀","folder":"/w","used":5,"chat":true,"running":true,"terminal":3,"later":1},{"agent":"codex","id":"b","title":"","folder":"/w","used":4},{"agent":"codex","id":"c","title":"Bad\u001b[2J","folder":"/w","used":4},{"agent":"antigravity","id":"d","title":"Draw","folder":"/v","used":2}]}"#;
        let (rows, looked) = read(body).unwrap();
        assert_eq!((rows.len(), looked), (2, None));
        assert_eq!(rows[0], Conversation { agent: "claude".into(), id: "a".into(), title: "Fix \"it\" 🚀".into(), folder: "/w".into(), used: 5, chat: true, running: true, terminal: Some(3), profile: String::new(), listed: true, journal: false, branch: String::new(), went: None });
        assert!(!rows[0].elsewhere() && !rows[1].chat && !rows[1].running && rows[1].terminal.is_none());
        // One another account keeps is told with its profile.
        let (theirs, _) = read(r#"{"version":1,"conversations":[{"agent":"claude","id":"a","title":"x","folder":"/w","used":5,"profile":"claude@work"}]}"#).unwrap();
        assert_eq!(theirs[0].profile, "claude@work");
        // By one name they are two, and each says whose it is; one that is
        // known by its name alone may be either.
        let known = Conversation { agent: "claude".into(), id: "a".into(), ..Conversation::default() };
        assert_eq!((rows[0].is(&theirs[0]), theirs[0].is(&theirs[0]), known.is(&rows[0]), known.is(&theirs[0])), (false, true, true, true));
        assert_eq!((rows[0].whose(), theirs[0].whose(), known.whose()), (vec!["through".to_owned(), String::new()], vec!["through".to_owned(), "claude@work".to_owned()], vec![]));
        // A chat known from its journal, and whose were looked through.
        let (chats, looked) = read(r#"{"version":1,"conversations":[{"agent":"gemini","id":"a","title":"x","folder":"/w","used":5,"chat":true,"journal":true}],"agents":[{"name":"pi","title":"Pi"}]}"#).unwrap();
        assert!(chats[0].journal && chats[0].chat && !theirs[0].journal);
        assert_eq!(looked, Some(Looked { whole: vec!["Pi".into()], ..Looked::default() }));
        assert_eq!(read(r#"{"version":2,"conversations":[]}"#), None);
        // One that went on elsewhere since says where.
        let went = |told: &str| read(&format!(r#"{{"version":1,"conversations":[{{"agent":"claude","id":"a","title":"x","folder":"/w","used":5,"wentOn":{told}}}]}}"#)).unwrap().0.remove(0).went.map(|went| went.says());
        assert_eq!(went(r#"{"to":"Work","of":"account"}"#).as_deref(), Some("Goes on as Work"));
        assert_eq!(went(r#"{"to":"workbench","of":"computer"}"#).as_deref(), Some("Continues on workbench"));
        assert_eq!(went(r#"{"to":" "}"#), None);
    }
}
