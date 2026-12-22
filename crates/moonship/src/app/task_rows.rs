//! What the list's one row a scheduled task reads (0.31), and what the
//! Scheduled tasks row under the list says: asked of the computer in front
//! as its `tasks list`, off the main thread, now and then. The frame draws
//! the rows; this only reads them. An older computer tells no runs and no
//! workspaces: its runs' workspaces stay rows of their own there, as before.
use super::connection::Connection;
use crate::chat::js::J;
use desktop::window::Waker;
use std::sync::mpsc;
use std::time::{Duration, Instant};

/// How often the computer is asked again while the window is in front.
const AGAIN: Duration = Duration::from_secs(30);

/// A task's last run, as the row says it.
#[derive(Clone, Debug, PartialEq)]
pub struct LastRun {
    /// When it was, short: "Today 09:00", "Sat 09:00".
    pub when: String,
    /// How it ended, the Core's word: running, asking, done, quiet,
    /// failed, stopped, skipped, missed, paused.
    pub end: String,
    /// The same as a person reads it: "Done", "Failed", "Skipped".
    pub words: String,
    /// Its conversation: the Terminal it ran in, where it is open, and the
    /// chat's journal, else nothing.
    pub terminal: u32,
    pub workspace: String,
    pub chat: String,
    pub agent: String,
    pub session: String,
}

impl LastRun {
    /// Whether the person should look: it failed, or its task switched
    /// itself off.
    pub fn failed(&self) -> bool {
        matches!(self.end.as_str(), "failed" | "paused")
    }
}

/// One scheduled task, as the list's row of it reads.
#[derive(Clone, Debug, PartialEq)]
pub struct TaskRow {
    pub id: String,
    pub name: String,
    /// The folder of its project: the main folder its row stands under.
    pub folder: String,
    pub on: bool,
    /// How many runs its history holds.
    pub runs: u64,
    pub last: Option<LastRun>,
    /// The workspaces its runs were in that the Core still names, newest
    /// first.
    pub workspaces: Vec<String>,
    /// Whether its runs made those: the row stands for them, and they have
    /// no rows of their own. What one conversation goes on in is the
    /// person's, and stays in the list beside the row.
    pub makes: bool,
}

// The list's row of a task is the frame's to draw (0.31): these are what
// it calls.
impl TaskRow {
    /// What the row says after its name: "3 runs", "Sat 09:00 · Done".
    pub fn count_words(&self) -> String {
        match self.runs {
            0 => "No runs yet".into(),
            1 => "1 run".into(),
            n => format!("{n} runs"),
        }
    }

    /// Whether a run of it is under way, or waits for the person.
    pub fn running(&self) -> bool {
        self.last.as_ref().is_some_and(|last| matches!(last.end.as_str(), "running" | "asking"))
    }

    pub fn last_words(&self) -> String {
        self.last.as_ref().map_or_else(String::new, |last| format!("{} · {}", last.when, short_end(&last.end, &last.words)))
    }
}

/// How a run ended, in the row's one word or two.
fn short_end(end: &str, words: &str) -> String {
    match end {
        "running" => "Running".into(),
        "asking" => "Waiting for you".into(),
        "done" | "quiet" => "Done".into(),
        "failed" => "Failed".into(),
        "stopped" => "Stopped".into(),
        "skipped" => "Skipped".into(),
        "missed" => "Missed".into(),
        "paused" => "Switched off".into(),
        _ => words.to_owned(),
    }
}

/// The rows a `tasks list` answer gives; none of what cannot be read.
pub fn read(answer: &str) -> Vec<TaskRow> {
    let Some(told) = J::parse(answer) else { return Vec::new() };
    told.arr("tasks").iter().filter_map(row).collect()
}

fn row(task: &J) -> Option<TaskRow> {
    let text = |j: &J, key: &str, most: usize| j.str(key).unwrap_or_default().chars().take(most).collect::<String>();
    let place = task.get("place");
    let last = task.get("last").and_then(|last| {
        Some(LastRun {
            when: last.str("short").or_else(|| last.str("when"))?.chars().take(40).collect(),
            end: text(last, "end", 16),
            words: text(last, "endWords", 40),
            terminal: last.num("terminal").filter(|n| *n >= 0. && *n <= f64::from(u32::MAX)).map_or(0, |n| n as u32),
            workspace: text(last, "workspace", 64),
            chat: text(last, "chat", 64),
            agent: text(last, "agent", 32),
            session: text(last, "session", 128),
        })
    });
    Some(TaskRow {
        id: task.str("id")?.chars().take(64).collect(),
        name: text(task, "name", 100),
        folder: place.map(|p| text(p, "folder", 4096)).unwrap_or_default(),
        on: task.flag("on"),
        runs: task.num("runs").filter(|n| *n >= 0. && *n < 1e9).map_or(0, |n| n as u64),
        last,
        workspaces: task.arr("workspaces").iter().filter_map(J::as_str).take(50).map(|w| w.chars().take(64).collect()).collect(),
        makes: place.and_then(|place| place.str("kind")) != Some("conversation"),
    })
}

/// What the Scheduled tasks row says at its right, and whether in the
/// colour of trouble: "1 failed" where the last run of any task failed or
/// switched it off; else "1 running"; else when the next one runs, as the
/// window's own words were (`next`), or nothing.
pub fn words(rows: &[TaskRow], next: String) -> (String, bool) {
    let failed = rows.iter().filter(|row| row.last.as_ref().is_some_and(LastRun::failed)).count();
    if failed > 0 {
        return (format!("{failed} failed"), true);
    }
    let running = rows.iter().filter(|row| row.running()).count();
    if running > 0 {
        return (format!("{running} running"), false);
    }
    (next, false)
}

/// The rows of the computer in front, asked again now and then.
#[derive(Default)]
pub struct TaskRows {
    computer: String,
    /// None until that computer has told its tasks.
    rows: Option<Vec<TaskRow>>,
    asked: Option<Instant>,
    waiting: Option<mpsc::Receiver<Result<String, String>>>,
}

impl TaskRows {
    pub fn rows(&self) -> Option<&[TaskRow]> {
        self.rows.as_deref()
    }

    /// Something was done to a task: what the rows say of it is old.
    pub fn ask_again(&mut self) {
        self.asked = None;
    }

    /// Asks the computer in front, where it is time: at once where it is
    /// another computer than the rows are of, or `now` says so (the window
    /// became the key window); else every half a minute, for which the
    /// window is woken. Never twice at once.
    pub fn tend(&mut self, connection: &Connection, waker: &Waker, now: bool) {
        if self.computer != connection.name() {
            self.computer = connection.name().to_owned();
            self.rows = None;
            self.asked = None;
            self.waiting = None;
        }
        if self.waiting.is_some() || !(now || self.asked.is_none_or(|at| at.elapsed() >= AGAIN)) {
            return;
        }
        self.asked = Some(Instant::now());
        waker.wake_after(AGAIN + Duration::from_millis(5));
        let (tell, heard) = mpsc::channel();
        self.waiting = Some(heard);
        let (connection, waker) = (connection.clone(), waker.clone());
        let _ = std::thread::Builder::new().name("task-rows".into()).spawn(move || {
            let _ = tell.send(super::projects::request(&connection, &["tasks", "list"]));
            waker.wake();
        });
    }

    /// Takes what the computer answered: whether it did. One that could
    /// not be asked keeps the rows it had.
    pub fn poll(&mut self) -> bool {
        let Some(heard) = &self.waiting else { return false };
        match heard.try_recv() {
            Ok(answer) => {
                self.waiting = None;
                if let Ok(answer) = answer {
                    self.rows = Some(read(&answer));
                }
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.waiting = None;
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_reads_as_one_row_a_task_and_what_an_older_computer_leaves_out_is_none() {
        let answer = r#"{"version":1,"tasks":[
            {"id":"t1","name":"Nightly review","on":true,"place":{"kind":"new","folder":"/p/orbit","branch":""},"runs":3,"workspaces":["w3","w2"],
             "last":{"run":"r","end":"failed","endWords":"Failed","when":"Today at 09:00","short":"Today 09:00","terminal":7,"workspace":"w3","chat":"c1"}},
            {"id":"t2","name":"Old","on":false,"place":{"kind":"conversation","folder":"/p/atlas"}},
            {"name":"no id"}]}"#;
        let rows = read(answer);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[0].count_words(), rows[0].last_words()), ("3 runs".to_owned(), "Today 09:00 · Failed".to_owned()));
        assert_eq!((rows[0].folder.as_str(), rows[0].workspaces.len(), rows[0].last.as_ref().map(|l| l.terminal)), ("/p/orbit", 2, Some(7)));
        assert_eq!((rows[1].runs, rows[1].last.is_none(), rows[1].workspaces.is_empty()), (0, true, true));
        assert_eq!((rows[0].makes, rows[1].makes), (true, false));
        assert_eq!(words(&rows, "next 18:00".into()), ("1 failed".to_owned(), true));
        assert_eq!(words(&rows[1..], "next 18:00".into()), ("next 18:00".to_owned(), false));
        assert!(read("not json").is_empty() && read(r#"{"tasks":[{"id":5}]}"#).is_empty());
    }
}
