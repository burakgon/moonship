//! What an agent's own program shows for its commands, in its chat (0.29,
//! part `parity`): panels over the field for its status, what fills its
//! context, its MCP servers, memory files, sub-agents, rules, to-dos and a
//! review; its keys (⌥T for thinking, ⌃B to put a command in the
//! background, ⌃T for the to-dos; Shift-Tab is the field's, `next_access`,
//! which never lands on Full Access); and a line that begins
//! with `!`, run in the workspace. Each panel opens from the chat head's
//! "…", under Agent, from the `/` list and from the View menu's Agent
//! heading (FOR-NEIGHBOURS.md of `parity`).

mod agents;
pub mod line;
mod context;
mod mcp;
mod memory;
mod review;
mod rules;
mod sheet;
mod status;
mod todos;

pub use super::named::Place;
use super::panel::Do;
use super::slash::{Facts, Run, Slash};
use super::view::{Talk, Want};
use crate::chat::js::J;
use desktop::window::{Key, modifiers};

/// The agent's own commands that open a panel here, or that the window
/// does: in the order the `/` list shows them, each only where the chat
/// can.
pub const PARITY: &[Slash] = &[
    Slash { name: "/status", about: "Version, account, model, folder and what is left", hint: "", agents: &[], offered: |f| f.can("status"), run: Run::Chat(|talk, _| open(talk, STATUS)) },
    Slash { name: "/context", about: "How full the conversation is, and what fills it where the agent says", hint: "", agents: &[], offered: |f| offered(f, CONTEXT), run: Run::Chat(|talk, _| open(talk, CONTEXT)) },
    Slash { name: "/mcp", about: "MCP servers, their tools, and signing in", hint: "", agents: &[], offered: |f| offered(f, MCP), run: Run::Chat(|talk, _| open(talk, MCP)) },
    Slash { name: "/memory", about: "Instructions: the files it reads at every start, and a line added to one", hint: "", agents: &[], offered: |f| f.can("memory"), run: Run::Chat(|talk, _| open(talk, MEMORY)) },
    Slash { name: "/permissions", about: "Allowed commands: what it may run without asking, and taking one out", hint: "", agents: &[], offered: |f| f.can("rules"), run: Run::Chat(|talk, _| open(talk, RULES)) },
    Slash { name: "/agents", about: "Sub-agents: the ones at work, and the types it may start", hint: "", agents: &[], offered: |f| f.can("agents"), run: Run::Chat(|talk, _| open(talk, AGENTS)) },
    Slash { name: "/todos", about: if cfg!(target_os = "linux") { "To-dos: what it does in this turn (Ctrl+T)" } else { "To-dos: what it does in this turn (⌃T)" }, hint: "", agents: &["claude", "codex"], offered: |f| offered(f, TODOS), run: Run::Chat(|talk, _| open(talk, TODOS)) },
    Slash { name: "/review", about: "Codex reviews changes, a branch or a commit", hint: "", agents: &[], offered: |f| f.can("review"), run: Run::Chat(|talk, _| open(talk, REVIEW)) },
    Slash { name: "/cost", about: "What this conversation used, with its status", hint: "", agents: &[], offered: |f| f.can("status"), run: Run::Chat(|talk, _| open(talk, STATUS)) },
    Slash { name: "/usage", about: "How much of the plan is left, with its status", hint: "", agents: &[], offered: |f| f.can("status"), run: Run::Chat(|talk, _| open(talk, STATUS)) },
    Slash { name: "/diff", about: "The changes in this workspace", hint: "", agents: &[], offered: |_| true, run: Run::Chat(|talk, _| talk.wants.push(Want::Changes)) },
    Slash { name: "/stop", about: "Stop the commands Codex runs in the background", hint: "", agents: &["codex"], offered: |f| f.can("shell"), run: Run::Chat(|talk, _| {
        talk.ask(J::obj().with("do", "background").with("stop", true));
    }) },
];

/// The panels by their names, as the menus and the control channel name them.
pub const STATUS: &str = "status";
pub const CONTEXT: &str = "context";
pub const MCP: &str = "mcp";
pub const MEMORY: &str = "memory";
pub const RULES: &str = "permissions";
pub const AGENTS: &str = "agents";
pub const TODOS: &str = "todos";
pub const REVIEW: &str = "review";

/// Whether the chat in front has the panel `of`: what its program says it
/// can do now.
pub fn offered(facts: &Facts<'_>, of: &str) -> bool {
    match of {
        STATUS => facts.can("status"),
        // Its kinds, or the total alone.
        CONTEXT => facts.can("context") || facts.can("room"),
        // With the state of each, or without.
        MCP => facts.can("mcp") || facts.can("servers"),
        MEMORY => facts.can("memory"),
        RULES => facts.can("rules"),
        AGENTS => facts.can("agents"),
        // A Helper leaves its last words alone.
        TODOS => matches!(facts.agent, "claude" | "codex") && !facts.state.flag("helper"),
        REVIEW => facts.can("review"),
        _ => false,
    }
}

/// Whether the agent's own command of that name goes before Moonship's
/// `slash`: its `/context` says more than a panel of the total alone.
pub fn gives_way(slash: &Slash, facts: &Facts<'_>) -> bool {
    slash.name == "/context" && !facts.can("context")
}

/// Every panel, in the menus' order.
pub const ALL: [&str; 8] = [STATUS, CONTEXT, MCP, MEMORY, RULES, AGENTS, TODOS, REVIEW];

/// Why the panel `of` does not open: the chat's agent does not tell what
/// it would show.
fn not_here(talk: &Talk, of: &str) -> String {
    format!("{} cannot show {} in this chat.", talk.conv.agent_name(), line::name(of))
}

/// Why `/context`, typed where the chat has no such panel and its agent no
/// such command, is not sent to the agent as words; none for any other
/// text, and until the agent's own commands are known.
pub fn no_context(talk: &Talk, text: &str) -> Option<String> {
    let typed = text.split_whitespace().next() == Some("/context");
    let theirs = talk.composer.commands.as_ref()?.iter().any(|told| told.name == "/context");
    (typed && !theirs && talk.conv.ready && !offered(&talk.facts(), CONTEXT)).then(|| not_here(talk, CONTEXT))
}

/// Opens the panel `of` over the chat's field, and asks for what it shows.
pub fn open(talk: &mut Talk, of: &'static str) {
    let facts = talk.facts();
    // Until the chat has said what it can, a panel waits and says so; it
    // is asked for once the conversation is read (`ready`).
    let reading = !talk.conv.ready;
    if !reading && !offered(&facts, of) {
        talk.composer.warning = Some(not_here(talk, of));
        return;
    }
    if talk.question_in_place_of(line::name(of)) {
        return;
    }
    // The list stands over the field already, folded or open: once more
    // does the other.
    if of == TODOS && (!talk.reading.todos.steps.is_empty() || talk.panel.as_ref().is_some_and(|open| open.of == TODOS)) {
        if talk.panel.take().is_none() || !super::todos::open() {
            talk.toggle_todos();
        }
        return;
    }
    let agent = talk.conv.hello.str("agent").unwrap_or_default().to_owned();
    let name = talk.conv.agent_name().to_owned();
    let place = talk.place();
    let kind: Box<dyn sheet::Kind> = match of {
        STATUS => Box::new(status::Status::new(&name, talk)),
        CONTEXT => Box::new(context::Context::new(&name, &talk.conv.state, place)),
        MCP => Box::new(mcp::Mcp::new(&agent, &name)),
        MEMORY => Box::new(memory::Memory::new(&name, place)),
        RULES => Box::new(rules::Rules::new(&agent, &talk.conv.state)),
        AGENTS => Box::new(agents::Agents::new(&name, place)),
        TODOS => Box::new(todos::Todos::default()),
        REVIEW => Box::new(review::Review::new()),
        _ => return,
    };
    let looks: Vec<J> = if reading { vec![] } else { kind.look().map(|look| [Some(look), kind.also()]).into_iter().flatten().flatten().collect() };
    talk.open_panel(of, Box::new(sheet::Sheet::new(of, &name, kind, reading)));
    if let Some(open) = talk.panel.as_mut() {
        open.reading = reading;
    }
    for look in looks {
        let key = talk.ask(look);
        if let Some(open) = talk.panel.as_mut() {
            open.keys.push(key);
        }
    }
}

impl Place {
    /// Whether a file can be opened from here: in the chat's workspace, in
    /// its Files; elsewhere, on this computer only.
    pub fn opens(&self, path: &str) -> bool {
        self.inside(path).is_some() || !self.remote
    }

    /// What opens `path`: Files for one of the workspace's, else this
    /// computer's text editor, never what the system would run it with.
    pub fn open(&self, path: &str) -> Do {
        let want = self.inside(path).map(str::to_owned);
        let path = path.to_owned();
        let remote = self.remote;
        Do::Then(Box::new(move |talk| match want {
            Some(inside) => talk.wants.push(Want::File(talk.terminal, inside, 0)),
            None if !remote => talk.wants.push(Want::Text(path)),
            None => talk.composer.warning = Some("That file is on the other computer: open it there.".into()),
        }))
    }
}

/// What a listed file says of itself where it is a link out of the
/// folder it is listed from; such a file is not opened by a press.
pub fn link_words(file: &J) -> Option<String> {
    let to = file.str("link")?;
    Some(if to.is_empty() { "A link that leads nowhere".to_owned() } else { format!("A link to {to}") })
}

/// A count of tokens as a person reads it: 812, 84.2k, 1.2M.
pub fn tokens(n: f64) -> String {
    let n = n.max(0.);
    if n < 1000. {
        format!("{n:.0}")
    } else if n < 100_000. {
        format!("{:.1}k", n / 1000.)
    } else if n < 1_000_000. {
        format!("{:.0}k", n / 1000.)
    } else {
        format!("{:.1}M", n / 1_000_000.)
    }
}

/// A request for what a panel shows.
pub fn look(at: &str) -> J {
    J::obj().with("do", "look").with("at", at)
}

/// Mode keys of the chats of every agent, before the field has them: ⌥T
/// turns thinking on or off, ⌃B puts what runs in the background, ⌃T shows the
/// to-dos, and Esc with nothing written stops a line run with `!`.
pub fn key(talk: &mut Talk, key: &Key) -> bool {
    if key.composing || key.repeat {
        return false;
    }
    let held = key.modifiers & (modifiers::COMMAND | modifiers::CONTROL | modifiers::OPTION | modifiers::SHIFT);
    let can = |talk: &Talk, what: &str| talk.conv.state.arr("can").iter().any(|c| c.as_str() == Some(what));
    match (key.code, held) {
        // Esc makes a line to run words again.
        (0x35, 0) if talk.composer.bang && talk.composer.menu.is_none() => {
            talk.composer.bang = false;
            true
        }
        (_, modifiers::OPTION) if key.base.eq_ignore_ascii_case("t") && thinking_key(key) => {
            let Some(thinking) = option(talk, "thinking") else { return false };
            let on = thinking.str("value") == Some("off");
            // The model's chip says "Thinking Off" while it is.
            talk.choose("thinking", if on { "on" } else { "off" });
            true
        }
        (_, modifiers::CONTROL) if key.base.eq_ignore_ascii_case("b") && can(talk, "background") && talk.conv.running().is_some() => {
            talk.ask(J::obj().with("do", "background"));
            true
        }
        (_, modifiers::CONTROL) if key.base.eq_ignore_ascii_case("t") && offered(&talk.facts(), TODOS) => {
            open(talk, TODOS);
            true
        }
        // Esc with nothing written stops the line run with `!`: Claude
        // Code's runs beside it; Codex's runs in a turn, which Esc stops.
        (0x35, 0) if talk.composer.empty() && talk.panel.is_none() && talk.conv.running().is_none() && talk.facts().agent == "claude" && shell_runs(talk) => {
            talk.ask(J::obj().with("do", "shell").with("stop", true));
            true
        }
        _ => false,
    }
}

/// The thinking key as menus show it beside its switch (0.30).
pub const THINKING_KEY: &str = if cfg!(target_os = "macos") { "⌥T" } else { "Alt+T" };

/// Whether ⌥T is the thinking key here: where the keyboard types a letter
/// of its own with it, as a Turkish keyboard types ₺, that letter goes in
/// the field.
fn thinking_key(key: &Key) -> bool {
    key.characters.is_empty() || key.characters == "†" || key.characters.eq_ignore_ascii_case("t")
}

/// The effort's words on the model's chip, with "Thinking Off" while the
/// agent answers without thinking first, and what else is switched on that
/// costs more than usual (0.51).
pub fn with_switches(effort: Option<String>, state: &J) -> Option<String> {
    let option = |id: &str| state.arr("options").iter().find(|o| o.str("id") == Some(id));
    let off = option("thinking").is_some_and(|thinking| thinking.str("value") == Some("off")).then(|| "Thinking Off".to_owned());
    let on = |id: &str| option(id).filter(|switch| switch.str("value") == Some("on")).and_then(|switch| switch.str("shown")).map(str::to_owned);
    let words: Vec<String> = [effort, off, on("fast"), on("ultracode")].into_iter().flatten().filter(|words| !words.is_empty()).collect();
    (!words.is_empty()).then(|| words.join(" · "))
}

fn option<'t>(talk: &'t Talk, id: &str) -> Option<&'t J> {
    talk.conv.state.arr("options").iter().find(|o| o.str("id") == Some(id))
}

/// Whether a line the person ran with `!` runs now.
fn shell_runs(talk: &Talk) -> bool {
    talk.conv.items.iter().rev().take(40).any(|i| i.kind == "step" && i.str("by") == "you" && i.str("state") == "doing")
}

/// Whether the chat's program runs lines in the workspace.
fn can_shell(state: &J) -> bool {
    state.arr("can").iter().any(|c| c.as_str() == Some("shell"))
}

/// Whether a key press begins a line to run: a `!` typed on the keyboard
/// into the empty field, as the agent's own program goes into its shell
/// mode then. Text that comes in any other way (a paste, a drop, dictation,
/// the Character Viewer, an input method's commit, a draft, a quote, a
/// waiting message) never does: a run is only ever what a person typed as
/// that line. A key that composes, as a dead key does, neither.
pub fn begins(talk: &Talk, key: &Key) -> bool {
    let c = &talk.composer;
    key.text == "!" && !key.composing && key.modifiers & (modifiers::COMMAND | modifiers::CONTROL) == 0 && c.text().is_empty() && c.quotes.is_empty() && c.files.is_empty() && c.editing.is_none() && !talk.writing_own() && can_shell(&talk.conv.state)
}

/// After a key that `begins` one: the field holds its `!`, a line to run.
pub fn began(talk: &mut Talk) {
    if talk.composer.text() == "!" {
        talk.composer.bang = true;
    }
}

/// Whether Return runs what the field holds: a `!` typed first, one line,
/// with nothing else to send, in a chat that runs lines (`state`).
pub fn runs(composer: &super::composer::Composer, state: &J) -> bool {
    let text = composer.text();
    composer.bang && text.starts_with('!') && !text.contains('\n') && composer.quotes.is_empty() && composer.files.is_empty() && composer.editing.is_none() && can_shell(state)
}

/// The field changed: with its `!` deleted, or a second line, it holds
/// words again.
pub fn edited(talk: &mut Talk) {
    if talk.composer.bang && !runs(&talk.composer, &talk.conv.state) {
        talk.composer.bang = false;
    }
}

/// A line that begins with a typed `!`, alone in the field: run in the
/// workspace where the chat's program can, as its agent's own program runs
/// it. Whether it was taken, and then whether it went; none where it is a
/// message, as every other text that begins with `!` is.
pub fn bang(talk: &mut Talk, _text: &str) -> Option<bool> {
    if !runs(&talk.composer, &talk.conv.state) {
        return None;
    }
    let line = talk.composer.text().strip_prefix('!')?.trim().to_owned();
    if line.is_empty() {
        talk.composer.warning = Some("Write the command after the !.".into());
        return Some(false);
    }
    let draft = talk.composer.draft();
    let key = talk.ask(J::obj().with("do", "shell").with("command", line));
    // It comes back into the field if it does not run.
    talk.keep_sent(key, draft);
    Some(true)
}

/// The answer to a line run with `!`: where it did not run, why, and the
/// line back in the field, as a line to run still, where the field is
/// empty; where something else stands there by then, why names the line.
/// Whether to draw.
pub fn shell_refused(talk: &mut Talk, given: Option<J>, error: Option<String>) -> bool {
    let Some(mut error) = error else { return false };
    if let Some(given) = given {
        if talk.composer.empty() && talk.composer.editing.is_none() {
            talk.composer.take(&given);
            talk.composer.bang = given.str("text").is_some_and(|t| t.starts_with('!'));
            talk.composer.keep();
        } else if let Some(line) = given.str("text") {
            error = format!("“{}” did not run: {error}", line.trim());
        }
    }
    talk.composer.warning = Some(error);
    true
}

impl crate::app::talk::Talks {
    /// Opens the panel `of` in the chat of Terminal `id`: from a menu.
    /// Why not, where it cannot.
    pub fn panel(&mut self, route: &crate::app::connection::Connection, id: u32, of: &'static str) -> Result<(), &'static str> {
        let talk = self.talks.get_mut().iter_mut().find(|t| t.terminal == id && t.route.same(route)).ok_or("Open an agent as a chat first.")?;
        // Why not, where it cannot, is said in the chat's own line.
        open(talk, of);
        Ok(())
    }

    /// The agent's panels the chat of Terminal `id` has: for the head's
    /// "…", each with its words, the open one ticked.
    pub fn panels(&self, route: &crate::app::connection::Connection, id: u32) -> Vec<(&'static str, String, bool)> {
        self.talks.borrow().iter().find(|t| t.terminal == id && t.route.same(route)).map(Talk::agent_panels).unwrap_or_default()
    }
}

/// The conversation is read (`ready`): a panel opened before is asked for
/// now, or says in the chat's line why this chat has none of it.
pub fn read(talk: &mut Talk) {
    let Some(of) = talk.panel.as_ref().filter(|o| o.reading).map(|o| o.of) else { return };
    talk.panel = None;
    open(talk, of);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_chip_says_what_is_switched_on_that_costs_more_and_that_it_does_not_think() {
        let state = |options: &str| J::parse(&format!(r#"{{"options":[{options}]}}"#)).unwrap();
        let all = state(r#"{"id":"thinking","value":"off","shown":"No thinking"},{"id":"ultracode","value":"on","shown":"Ultracode"},{"id":"fast","value":"on","shown":"Fast"}"#);
        assert_eq!(with_switches(Some("High".into()), &all).as_deref(), Some("High · Thinking Off · Fast · Ultracode"));
        assert_eq!(with_switches(None, &all).as_deref(), Some("Thinking Off · Fast · Ultracode"));
        let usual = state(r#"{"id":"thinking","value":"on","shown":""},{"id":"fast","value":"off","shown":""}"#);
        assert_eq!((with_switches(Some("High".into()), &usual).as_deref(), with_switches(None, &usual)), (Some("High"), None));
    }

    #[test]
    fn context_is_offered_for_its_kinds_or_the_total_alone_and_only_where_the_chat_says_so() {
        let facts = |can: &str| J::parse(&format!(r#"{{"can":[{can}],"context":{{"used":1,"of":2}}}}"#)).unwrap();
        // A chat's program of before says neither word, whatever it tells of
        // how full it is: the card about the conversation has that.
        for (can, there) in [(r#""compact""#, false), (r#""room""#, true), (r#""context""#, true)] {
            assert_eq!(offered(&Facts { agent: "codex", state: &facts(can) }, CONTEXT), there, "{can}");
        }
        // The agent's own command says more than the total alone does.
        let own = [super::super::slash::Told { name: "/context".to_owned(), about: "Qwen Code’s own".to_owned(), ..Default::default() }];
        for (can, first) in [(r#""room""#, "Qwen Code’s own"), (r#""context""#, PARITY[1].about)] {
            let state = facts(can);
            let listed = super::super::slash::offered(&own, &Facts { agent: "qwen", state: &state }, "context");
            assert_eq!(listed.iter().map(|row| row.aside.as_str()).collect::<Vec<_>>(), [first], "{can}");
        }
    }
}
