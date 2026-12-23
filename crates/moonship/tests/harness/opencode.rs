//! OpenCode's database as OpenCode keeps it, made by the system's own
//! `sqlite3` for a test: with the tables of OpenCode 1
//! (`packages/core/src/session/sql.ts`), those of OpenCode 2, or both, as the
//! second leaves what it found. Only what is read is in them, under the names
//! and in the forms OpenCode writes.
//!
//! One file for every test binary: the App's own unit tests take it by its
//! path as the integration tests do.
#![allow(dead_code)]
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// The tables of OpenCode 1.
pub const FIRST: &str = "
CREATE TABLE session (id text PRIMARY KEY, project_id text NOT NULL, parent_id text, slug text NOT NULL, directory text NOT NULL, title text NOT NULL, version text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, time_archived integer);
CREATE TABLE message (id text PRIMARY KEY, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE part (id text PRIMARY KEY, message_id text NOT NULL, session_id text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE INDEX message_session_time_created_id_idx ON message (session_id, time_created, id);
CREATE INDEX part_message_id_id_idx ON part (message_id, id);
CREATE INDEX part_session_idx ON part (session_id);
";

/// The tables of OpenCode 2 as it began, an answer's parts in its message.
pub const SECOND: &str = "
CREATE TABLE session_v2 (id text PRIMARY KEY, project_id text NOT NULL, parent_id text, slug text NOT NULL, directory text NOT NULL, title text, version text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, time_archived integer);
CREATE TABLE session_message (id text PRIMARY KEY, session_id text NOT NULL, type text NOT NULL, seq integer NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL);
CREATE TABLE kv (key text PRIMARY KEY, value text NOT NULL, time_created integer NOT NULL, time_updated integer NOT NULL);
CREATE UNIQUE INDEX session_message_session_seq_idx ON session_message (session_id, seq);
CREATE INDEX session_message_session_type_seq_idx ON session_message (session_id, type, seq);
";

/// The table an answer's parts have had since.
pub const PARTS: &str = "
CREATE TABLE session_part (message_id text NOT NULL, session_id text NOT NULL, ordinal integer NOT NULL, type text NOT NULL, call_id text, time_created integer NOT NULL, time_updated integer NOT NULL, data text NOT NULL, PRIMARY KEY (message_id, ordinal));
CREATE INDEX session_part_session_message_idx ON session_part (session_id, message_id, ordinal);
";

/// OpenCode 2 has moved what OpenCode 1 left, at `at`.
pub fn moved(at: u64) -> String {
    format!("INSERT INTO kv VALUES ('migration.v1-v2', '{{\"phase\":\"completed\"}}', {at}, {at});\n")
}

/// Runs these statements on the database in `data`, OpenCode's folder of
/// data: a new one keeps a log of its writes beside it, as OpenCode's does.
pub fn run(data: &Path, statements: &str) -> PathBuf {
    std::fs::create_dir_all(data).unwrap();
    let file = data.join("opencode.db");
    let mut sqlite = Command::new("sqlite3").args(["-batch", "-bail", "-init", "/dev/null"]).arg(&file).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().expect("sqlite3 makes the databases of these tests");
    let mut input = sqlite.stdin.take().unwrap();
    input.write_all(format!("PRAGMA journal_mode = wal;\nBEGIN;\n{statements}\nCOMMIT;\n").as_bytes()).unwrap();
    drop(input);
    assert!(sqlite.wait().unwrap().success(), "{statements}");
    file
}

fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

/// A conversation of OpenCode 1 last used at `used`, with what was said in
/// it: the person's words, or an answer's after what it thought and ran.
pub fn first(id: &str, folder: &str, title: &str, used: u64, said: &[(bool, &str)]) -> String {
    let mut sql = format!("INSERT INTO session VALUES ('{id}', 'global', NULL, 'a-slug', {}, {}, '1.19.6', {used}, {used}, NULL);\n", quoted(folder), quoted(title));
    for (n, (you, words)) in said.iter().enumerate() {
        let (message, at) = (format!("msg_{n:04}{}", &id[4..]), used + n as u64);
        let role = if *you { "user" } else { "assistant" };
        sql += &format!("INSERT INTO message VALUES ('{message}', '{id}', {at}, {at}, json_object('role', '{role}', 'time', json_object('created', {at})));\n");
        let mut part = |k: usize, data: &str| sql += &format!("INSERT INTO part VALUES ('prt_{n:04}{k}{}', '{message}', '{id}', {at}, {at}, {data});\n", &id[4..]);
        if !you {
            part(0, "json_object('type', 'step-start')");
            part(1, "json_object('type', 'reasoning', 'text', 'thought aloud', 'time', json_object('start', 1))");
            part(2, "json_object('type', 'tool', 'tool', 'bash', 'callID', 'c', 'state', json_object('status', 'completed', 'output', 'a tool printed this', 'attachments', json_array(json_object('type', 'text', 'text', 'attached'))))");
        } else {
            part(2, "json_object('type', 'text', 'text', 'said by OpenCode itself', 'synthetic', json('true'))");
        }
        part(3, &format!("json_object('type', 'text', 'text', {})", quoted(words)));
    }
    sql
}

/// The same of OpenCode 2: not named yet where it has no `title`, an
/// answer's parts in the table of their own with `parts`, else in its
/// message.
pub fn second(id: &str, folder: &str, title: Option<&str>, used: u64, said: &[(bool, &str)], parts: bool) -> String {
    let title = title.map_or("NULL".to_owned(), quoted);
    let mut sql = format!("INSERT INTO session_v2 VALUES ('{id}', 'global', NULL, 'a-slug', {}, {title}, '2.6.7', {used}, {used}, NULL);\n", quoted(folder));
    sql += &format!("INSERT INTO session_message VALUES ('msg_begin{}', '{id}', 'synthetic', 0, {used}, {used}, json_object('text', 'said by OpenCode itself'));\n", &id[4..]);
    for (n, (you, words)) in said.iter().enumerate() {
        let (message, seq, at) = (format!("msg_{n:04}{}", &id[4..]), n + 1, used + n as u64);
        let words = quoted(words);
        let thought = "json_object('type', 'reasoning', 'text', 'thought aloud')";
        let ran = "json_object('type', 'tool', 'id', 'c', 'name', 'bash', 'state', json_object('status', 'completed', 'content', json_array(json_object('type', 'text', 'text', 'a tool printed this'))))";
        let answer = format!("json_object('type', 'text', 'text', {words})");
        let (kind, data) = match (you, parts) {
            (true, _) => ("user", format!("json_object('text', {words}, 'time', json_object('created', {at}))")),
            (false, true) => ("assistant", "json_object('agent', 'build', 'content', json_array())".to_owned()),
            (false, false) => ("assistant", format!("json_object('agent', 'build', 'content', json_array({thought}, {ran}, {answer}))")),
        };
        sql += &format!("INSERT INTO session_message VALUES ('{message}', '{id}', '{kind}', {seq}, {at}, {at}, {data});\n");
        if !you && parts {
            for (ordinal, (kind, data)) in [("reasoning", thought), ("tool", ran), ("text", &answer)].into_iter().enumerate() {
                sql += &format!("INSERT INTO session_part VALUES ('{message}', '{id}', {ordinal}, '{kind}', NULL, {at}, {at}, {data});\n");
            }
        }
    }
    sql
}
