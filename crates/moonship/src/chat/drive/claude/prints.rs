//! What the commands of a chat's own Claude Code print while it waits for them
//! (0.52), as long as somebody is there to see it.
use super::Claude;
use crate::chat::drive::live::Runs;
use crate::chat::js;
use std::time::Instant;

impl Claude {
    /// Somebody is there now, or nobody any more.
    pub(super) fn is_seen(&mut self, seen: bool) {
        self.seen = seen;
        self.look_live(Instant::now());
    }

    pub(super) fn look_live(&mut self, now: Instant) {
        let Some(process) = self.process.as_ref().filter(|_| self.seen) else { return self.live.rests() };
        let began = |since: Instant| js::now_ms() - now.saturating_duration_since(since).as_millis() as f64;
        let commands = self.tools.values().filter(|tool| tool.name == "Bash");
        let runs: Vec<Runs> = commands.filter_map(|tool| Some(Runs { step: tool.id.clone(), command: tool.input.str("command")?.to_owned(), began: began(tool.began), file: None })).collect();
        let told = self.live.look(now, process.pid, &runs);
        self.events.extend(told);
    }
}
