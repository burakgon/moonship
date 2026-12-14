//! The Computers overlay: the list of Bridges and incoming SSH
//! connections, drawn in the existing scene so rendering, pointer hits and the
//! control channel share exact geometry on macOS and Linux.

mod drawing;
mod input;
mod layout;
mod phone;
mod qr;

use super::{
    card,
    glyphs::Style,
    icons::{self, Icon},
    menus::Command,
    renderer::{Align, Mark},
    sidebar::Rect,
    theme::{Rgb, Rgba, Theme},
};
use crate::bridge::{self, Computer};
use desktop::font::Font;
use desktop::window::{Event, Key, KeyKind, Mouse, MouseKind, View, modifiers};
use std::net::Ipv6Addr;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const MAX_FIELD_BYTES: usize = 4096;
const FEEDBACK_TTL: Duration = Duration::from_secs(5);
const REFRESH_INTERVAL: Duration = Duration::from_secs(1);
const BUSY_TICK: Duration = Duration::from_millis(75);

const KEY_RETURN: u16 = 0x24;
const KEY_TAB: u16 = 0x30;
const KEY_SPACE: u16 = 0x31;
const KEY_BACKSPACE: u16 = 0x33;
const KEY_ESCAPE: u16 = 0x35;
const KEY_KP_ENTER: u16 = 0x4c;
const KEY_HOME: u16 = 0x73;
const KEY_PAGE_UP: u16 = 0x74;
const KEY_FORWARD_DELETE: u16 = 0x75;
const KEY_END: u16 = 0x77;
const KEY_PAGE_DOWN: u16 = 0x79;
const KEY_LEFT: u16 = 0x7b;
const KEY_RIGHT: u16 = 0x7c;
const KEY_DOWN: u16 = 0x7d;
const KEY_UP: u16 = 0x7e;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Action {
    Search,
    Query,
    ClearSearch,
    EndSearch,
    Add,
    Phone,
    PhoneNetwork(usize),
    CopyCard,
    Name,
    Address,
    Save,
    Edit(usize),
    Remove(usize),
    ConfirmRemove,
    Select(usize),
    Toggle(usize),
    Open(usize),
    Cancel,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum FieldKind {
    Name,
    Route,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum ButtonStyle {
    Primary,
    AccentTint,
    Secondary,
    DangerPrimary,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct TextField {
    value: String,
    cursor: usize,
    anchor: usize,
    composing: String,
    composing_cursor: usize,
    dragging: bool,
}

impl TextField {
    fn new(value: String, select_all: bool) -> Self {
        let len = value.len();
        Self {
            value,
            cursor: len,
            anchor: if select_all { 0 } else { len },
            composing: String::new(),
            composing_cursor: 0,
            dragging: false,
        }
    }

    fn clear_composing(&mut self) {
        self.composing.clear();
        self.composing_cursor = 0;
    }

    fn selection(&self) -> Option<(usize, usize)> {
        if self.anchor == self.cursor {
            None
        } else {
            Some((self.anchor.min(self.cursor), self.anchor.max(self.cursor)))
        }
    }

    fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        Some(&self.value[a..b])
    }

    fn select_all(&mut self) {
        self.anchor = 0;
        self.cursor = self.value.len();
    }

    fn set_cursor(&mut self, pos: usize, extend: bool) {
        let pos = clamp_char_boundary(&self.value, pos);
        self.cursor = pos;
        if !extend {
            self.anchor = pos;
        }
    }

    fn delete_selection(&mut self) -> bool {
        let Some((a, b)) = self.selection() else {
            return false;
        };
        self.value.replace_range(a..b, "");
        self.cursor = a;
        self.anchor = a;
        true
    }

    fn insert(&mut self, raw: &str, pasted: bool) -> bool {
        let clean = sanitize_input(raw, pasted);
        if clean.is_empty() {
            return false;
        }
        self.delete_selection();
        let room = MAX_FIELD_BYTES.saturating_sub(self.value.len());
        let cut = floor_char_boundary(&clean, room);
        if cut == 0 {
            return false;
        }
        let piece = &clean[..cut];
        self.value.insert_str(self.cursor, piece);
        self.cursor += piece.len();
        self.anchor = self.cursor;
        true
    }

    fn backspace(&mut self, word: bool, to_start: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor == 0 {
            return false;
        }
        let target = if to_start {
            0
        } else if word {
            prev_word_boundary(&self.value, self.cursor)
        } else {
            prev_char_boundary(&self.value, self.cursor)
        };
        self.value.replace_range(target..self.cursor, "");
        self.cursor = target;
        self.anchor = target;
        true
    }

    fn delete_forward(&mut self, word: bool, to_end: bool) -> bool {
        if self.delete_selection() {
            return true;
        }
        if self.cursor >= self.value.len() {
            return false;
        }
        let target = if to_end {
            self.value.len()
        } else if word {
            next_word_boundary(&self.value, self.cursor)
        } else {
            next_char_boundary(&self.value, self.cursor)
        };
        self.value.replace_range(self.cursor..target, "");
        self.anchor = self.cursor;
        true
    }

    fn move_left(&mut self, extend: bool, word: bool, to_start: bool) {
        if !extend
            && !word
            && !to_start
            && let Some((a, _)) = self.selection()
        {
            self.cursor = a;
            self.anchor = a;
            return;
        }
        let next = if to_start {
            0
        } else if word {
            prev_word_boundary(&self.value, self.cursor)
        } else {
            prev_char_boundary(&self.value, self.cursor)
        };
        self.set_cursor(next, extend);
    }

    fn move_right(&mut self, extend: bool, word: bool, to_end: bool) {
        if !extend
            && !word
            && !to_end
            && let Some((_, b)) = self.selection()
        {
            self.cursor = b;
            self.anchor = b;
            return;
        }
        let next = if to_end {
            self.value.len()
        } else if word {
            next_word_boundary(&self.value, self.cursor)
        } else {
            next_char_boundary(&self.value, self.cursor)
        };
        self.set_cursor(next, extend);
    }

    fn select_word_at(&mut self, pos: usize) {
        if self.value.is_empty() {
            self.cursor = 0;
            self.anchor = 0;
            return;
        }
        let pos = clamp_char_boundary(&self.value, pos);
        let at = if pos == self.value.len() {
            prev_char_boundary(&self.value, pos)
        } else {
            pos
        };
        let is_word = |c: char| c.is_alphanumeric() || matches!(c, '_' | '-' | '.');
        let target = self.value[at..].chars().next().is_some_and(is_word);
        let mut start = at;
        while start > 0 {
            let prev = prev_char_boundary(&self.value, start);
            let ch = self.value[prev..start].chars().next().unwrap_or(' ');
            if is_word(ch) != target {
                break;
            }
            start = prev;
        }
        let mut end = next_char_boundary(&self.value, at);
        while end < self.value.len() {
            let next = next_char_boundary(&self.value, end);
            let ch = self.value[end..next].chars().next().unwrap_or(' ');
            if is_word(ch) != target {
                break;
            }
            end = next;
        }
        self.anchor = start;
        self.cursor = end;
    }
}

fn sanitize_input(raw: &str, pasted: bool) -> String {
    let source = if pasted {
        raw.split(['\r', '\n']).map(str::trim).find(|line| !line.is_empty()).unwrap_or("")
    } else {
        raw.split(['\r', '\n']).next().unwrap_or("")
    };
    let mut out = String::with_capacity(source.len());
    for ch in source.chars() {
        if ch == '\t' {
            if pasted {
                out.push(' ');
            }
        } else if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

fn clamp_char_boundary(s: &str, idx: usize) -> usize {
    let mut i = idx.min(s.len());
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn floor_char_boundary(s: &str, max_bytes: usize) -> usize {
    clamp_char_boundary(s, max_bytes)
}

fn prev_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    s[..idx].char_indices().next_back().map_or(0, |(i, _)| i)
}

fn next_char_boundary(s: &str, idx: usize) -> usize {
    let idx = clamp_char_boundary(s, idx);
    if idx >= s.len() {
        return s.len();
    }
    idx + s[idx..].chars().next().map_or(0, char::len_utf8)
}

fn prev_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = clamp_char_boundary(s, idx);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if is_word(s[prev..pos].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = prev;
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if !is_word(s[prev..pos].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = prev;
    }
    pos
}

fn next_word_boundary(s: &str, idx: usize) -> usize {
    let mut pos = clamp_char_boundary(s, idx);
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if is_word(s[pos..next].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = next;
    }
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if !is_word(s[pos..next].chars().next().unwrap_or(' ')) {
            break;
        }
        pos = next;
    }
    pos
}

#[derive(Clone, Debug)]
struct Editor {
    name: TextField,
    route: TextField,
    /// True once the Bridge profile exists on disk (either opened via Edit, or
    /// created by Add before connecting). When true, Name is locked and saves
    /// never invoke `"add"` again.
    saved: bool,
    /// True for the Add computer flow, which connects immediately after saving
    /// and offers retry/edit if the connection fails.
    connect_on_save: bool,
    /// Route string currently saved on disk (empty before first save).
    saved_route: String,
    /// True after a new Bridge was saved but its initial connection failed.
    connect_failed: bool,
    focus: FieldKind,
}

impl Editor {
    fn adding() -> Self {
        Self {
            name: TextField::new(String::new(), false),
            route: TextField::new(String::new(), false),
            saved: false,
            connect_on_save: true,
            saved_route: String::new(),
            connect_failed: false,
            focus: FieldKind::Name,
        }
    }

    fn editing(host: &Computer) -> Self {
        Self {
            name: TextField::new(host.name.clone(), false),
            route: TextField::new(host.route.clone(), true),
            saved: true,
            connect_on_save: false,
            saved_route: host.route.clone(),
            connect_failed: false,
            focus: FieldKind::Route,
        }
    }

    fn active_field(&self) -> &TextField {
        match self.focus {
            FieldKind::Name if !self.saved => &self.name,
            _ => &self.route,
        }
    }

    fn active_field_mut(&mut self) -> &mut TextField {
        if self.saved {
            self.focus = FieldKind::Route;
        }
        match self.focus {
            FieldKind::Name => &mut self.name,
            FieldKind::Route => &mut self.route,
        }
    }

    fn clear_composing(&mut self) {
        self.active_field_mut().clear_composing();
    }

    fn route_dirty(&self) -> bool {
        self.route.value.trim() != self.saved_route.trim()
    }

    fn submit_label(&self) -> &'static str {
        if !self.saved {
            "Add & Connect"
        } else if self.connect_failed {
            if self.route_dirty() { "Save & Retry" } else { "Retry" }
        } else {
            "Save"
        }
    }

    fn cancel_label(&self) -> &'static str {
        if self.connect_failed { "Back to list" } else { "Cancel" }
    }
}

#[derive(Clone, Debug)]
enum Mode {
    List,
    Phone(Box<Result<phone::Card, phone::Problem>>),
    Edit(Editor),
    ConfirmRemove { name: String, address: String, connected: bool },
}

#[derive(Clone, Debug)]
enum Feedback {
    None,
    Info { text: String, until: Instant },
    Error(String),
}

impl Feedback {
    fn expire(&mut self) -> bool {
        if let Self::Info { until, .. } = self
            && Instant::now() >= *until
        {
            *self = Self::None;
            return true;
        }
        false
    }
}

enum JobEvent {
    Saved { name: String, route: String },
    Finished(JobOutcome),
}

enum JobOutcome {
    Card(Box<Result<phone::Card, phone::Problem>>),
    AddedAndConnected { name: String },
    AddFailed(String),
    SavedConnectFailed { name: String, reason: String },
    UpdatedRoute { name: String },
    UpdateFailed(String),
    Connected { name: String },
    ConnectFailed { name: String, reason: String },
    Disconnected { name: String },
    Opened { name: String },
    Removed { name: String },
    Failed(String),
}

struct PendingJob {
    label: String,
    host: Option<String>,
    started: Instant,
    rx: mpsc::Receiver<JobEvent>,
}

/// Metrics cache for accurate caret, selection and wrapping geometry on both
/// macOS (CoreText) and Linux (Pango), with a safe fallback when unavailable.
struct Metrics {
    entry: Option<Font>,
    note: Option<Font>,
}

impl Metrics {
    fn new() -> Self {
        Self {
            entry: Font::system(Style::Entry.font().0, 0.0).ok(),
            note: Font::system(Style::Note.font().0, 0.0).ok(),
        }
    }

    fn width_pt(&self, text: &str, note: bool) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        let font = if note { self.note.as_ref() } else { self.entry.as_ref() };
        if let Some(font) = font
            && let Some(line) = font.line(text)
        {
            return line.bounds().0;
        }
        let avg = if note { 6.3 } else { 7.0 };
        text.chars().count() as f64 * avg
    }

    fn width_px(&self, text: &str, scale: f64, note: bool) -> i32 {
        (self.width_pt(text, note) * scale).round() as i32
    }

    fn wrap_lines(&self, text: &str, max_width_px: i32, scale: f64, max_lines: usize, note: bool) -> Vec<String> {
        let cleaned = clean_single_paragraph(text);
        if cleaned.is_empty() || max_lines == 0 {
            return Vec::new();
        }
        if max_width_px <= 0 {
            return vec![cleaned];
        }
        let mut lines = Vec::new();
        let mut current = String::new();
        for word in cleaned.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && self.width_px(&candidate, scale, note) > max_width_px {
                if lines.len() + 1 == max_lines {
                    current = candidate;
                    continue;
                }
                lines.push(std::mem::replace(&mut current, word.to_owned()));
            } else {
                current = candidate;
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
        lines
    }
}

fn clean_single_paragraph(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn clean_connect_reason(name: &str, raw: &str) -> String {
    let cleaned = clean_single_paragraph(raw);
    let prefix = format!("{name} unavailable.");
    let rest = cleaned.strip_prefix(&prefix).map_or(cleaned.as_str(), str::trim_start);
    let rest = rest
        .strip_prefix("offline ")
        .or_else(|| rest.strip_prefix("retrying "))
        .unwrap_or(rest)
        .trim();
    if rest.is_empty() { cleaned } else { rest.to_owned() }
}

fn format_error(raw: &str) -> String {
    let cleaned = clean_single_paragraph(raw);
    if cleaned.is_empty() {
        return "Operation failed.".into();
    }
    let mut chars = cleaned.chars();
    let Some(first) = chars.next() else {
        return cleaned;
    };
    let mut out: String = first.to_uppercase().collect();
    out.push_str(chars.as_str());
    out
}

fn validate_form(name: &str, route: &str, saved: bool) -> Result<(), (FieldKind, String)> {
    let name = name.trim();
    let route = route.trim();
    if !saved && name.is_empty() {
        return Err((FieldKind::Name, "Enter a name such as studio.".into()));
    }
    if route.is_empty() {
        return Err((FieldKind::Route, "Enter an SSH alias or an address such as alice@studio.local.".into()));
    }
    let mut parts = route.split_ascii_whitespace();
    let first = parts.next().unwrap_or("");
    if first.eq_ignore_ascii_case("ssh") && parts.next().is_some() {
        return Err((
            FieldKind::Route,
            "Omit \"ssh\" — enter just the host, e.g. alice@studio.local or dev@box --port 2222.".into(),
        ));
    }
    let host_part = first.split_once('@').map_or(first, |(_, h)| h);
    if host_part.parse::<Ipv6Addr>().is_err()
        && let Some((host, port)) = host_part.split_once(':')
        && !host.is_empty()
        && !port.is_empty()
        && port.bytes().all(|b| b.is_ascii_digit())
    {
        return Err((FieldKind::Route, format!("Use {host} --port {port} to specify the SSH port.")));
    }
    Ok(())
}

// Render only the account, address and port. Local SSH options and
// identity paths belong in the route editor, outside the search index.
fn computer_address(host: &Computer) -> String {
    let Some(port) = host.port else {
        return host.address.clone();
    };
    let split = host.address.rfind('@').map_or(0, |at| at + 1);
    let (prefix, address) = host.address.split_at(split);
    if address.contains(':') {
        format!("{prefix}[{address}]:{port}")
    } else {
        format!("{}:{port}", host.address)
    }
}

fn matches_computer(host: &Computer, needle: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let index = super::search::fold(&format!(
        "{} {} {} ssh",
        host.name,
        host.address,
        computer_address(host)
    ));
    let status = match host.state.as_str() {
        "online" => "online connected",
        "offline" if !host.detail.is_empty() => "offline disconnected failed",
        "offline" => "offline disconnected",
        other => other,
    };
    needle
        .split_whitespace()
        .all(|part| index.contains(part) || status.split_whitespace().any(|word| word == part))
}

pub struct Map {
    // Refresh replaces the snapshot. Typing never reads disk or starts SSH.
    all_hosts: Vec<Computer>,
    hosts: Vec<Computer>,
    query: Option<TextField>,
    cursor: usize,
    scroll: usize,
    scroll_accum: f64,
    mode: Mode,
    feedback: Feedback,
    pending: Option<PendingJob>,
    refresh: Instant,
    next_tick: Option<Instant>,
    pressed: Option<Action>,
    hover: Option<Action>,
    metrics: Metrics,
}

impl Map {
    pub fn new(view: View) -> Self {
        let mut map = Self {
            all_hosts: Vec::new(),
            hosts: Vec::new(),
            query: None,
            cursor: 0,
            scroll: 0,
            scroll_accum: 0.0,
            mode: Mode::List,
            feedback: Feedback::None,
            pending: None,
            refresh: Instant::now(),
            pressed: None,
            next_tick: None,
            hover: None,
            metrics: Metrics::new(),
        };
        map.reload_hosts(None);
        map.schedule_next_wake(view);
        view.request_frame();
        map
    }

    pub fn adding(view: View) -> Self {
        let mut map = Self::new(view);
        map.mode = Mode::Edit(Editor::adding());
        view.request_frame();
        map
    }

    pub fn manage(view: View, name: &str) -> Self {
        let mut map = Self::new(view);
        map.select_by_name(name);
        view.request_frame();
        map
    }

    fn select_by_name(&mut self, name: &str) {
        if let Some(idx) = self.hosts.iter().position(|h| h.name == name) {
            self.cursor = idx;
            self.scroll = idx.saturating_sub(1);
        }
    }

    fn editing(&self) -> Option<(Action, &TextField)> {
        match &self.mode {
            Mode::List => self.query.as_ref().map(|query| (Action::Query, query)),
            Mode::Edit(e) => {
                let action = if e.focus == FieldKind::Name && !e.saved {
                    Action::Name
                } else {
                    Action::Address
                };
                Some((action, e.active_field()))
            }
            _ => None,
        }
    }

    fn editing_mut(&mut self) -> Option<&mut TextField> {
        match &mut self.mode {
            Mode::List => self.query.as_mut(),
            Mode::Edit(e) => Some(e.active_field_mut()),
            _ => None,
        }
    }

    fn filter(&mut self, prefer_name: Option<&str>) {
        let needle = self
            .query
            .as_ref()
            .map(|q| super::search::fold(&q.value))
            .unwrap_or_default();
        let filtered: Vec<_> = self
            .all_hosts
            .iter()
            .filter(|host| matches_computer(host, &needle))
            .cloned()
            .collect();
        let current = prefer_name.or_else(|| self.hosts.get(self.cursor).map(|h| h.name.as_str()));
        self.cursor = current
            .and_then(|name| filtered.iter().position(|h| h.name == name))
            .unwrap_or(0);
        // A stale button index must never target a new account. A changed
        // status can also turn a Connect button into Disconnect.
        // A fresh latency measurement is harmless while a button is down.
        if self.hosts.len() != filtered.len()
            || self.hosts.iter().zip(&filtered).any(|(old, new)| {
                old.name != new.name || old.route != new.route || old.state != new.state
            })
        {
            self.pressed = None;
            self.hover = None;
        }
        self.hosts = filtered;
        self.scroll = self.scroll.min(self.hosts.len().saturating_sub(1));
        if let Mode::ConfirmRemove { name, address, .. } = &self.mode
            && !self
                .all_hosts
                .iter()
                .any(|h| h.name == *name && h.route == *address && h.state != "incoming")
        {
            self.mode = Mode::List;
        }
    }

    fn reload_hosts(&mut self, prefer_name: Option<&str>) {
        match bridge::computers() {
            Ok(hosts) => {
                self.all_hosts = hosts;
                self.filter(prefer_name);
            }
            Err(reason) => {
                if !matches!(self.feedback, Feedback::Error(_)) {
                    self.feedback = Feedback::Error(format_error(&reason));
                }
            }
        }
    }

    fn schedule_next_wake(&mut self, view: View) {
        let now = Instant::now();
        self.refresh = now + REFRESH_INTERVAL;
        let delay = if self.pending.is_some() || self.hosts.iter().any(|h| matches!(h.state.as_str(), "connecting" | "retrying")) {
            BUSY_TICK
        } else {
            REFRESH_INTERVAL
        };
        view.waker().wake_after(delay);
    }

    fn set_info(&mut self, text: impl Into<String>) {
        self.feedback = Feedback::Info {
            text: text.into(),
            until: Instant::now() + FEEDBACK_TTL,
        };
    }

    fn set_error(&mut self, text: impl Into<String>) {
        self.feedback = Feedback::Error(format_error(&text.into()));
    }

    fn clear_feedback(&mut self) {
        self.feedback = Feedback::None;
    }

    pub fn refresh(&mut self, view: View) {
        let mut needs_redraw = self.feedback.expire();
        let mut force_reload = false;
        let mut prefer_name: Option<String> = None;

        if self.pending.is_some() {
            let mut events = Vec::new();
            let mut disconnected = false;
            if let Some(job) = &self.pending {
                loop {
                    match job.rx.try_recv() {
                        Ok(ev) => events.push(ev),
                        Err(mpsc::TryRecvError::Empty) => break,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            disconnected = true;
                            break;
                        }
                    }
                }
            }
            for ev in events {
                needs_redraw = true;
                match ev {
                    JobEvent::Saved { name, route } => {
                        if let Mode::Edit(e) = &mut self.mode {
                            e.saved = true;
                            e.saved_route = route;
                            e.focus = FieldKind::Route;
                        }
                        if let Some(job) = &mut self.pending {
                            job.label = format!("Saved “{name}” — connecting over SSH…");
                        }
                        prefer_name = Some(name);
                        force_reload = true;
                    }
                    JobEvent::Finished(outcome) => {
                        self.pending = None;
                        force_reload = true;
                        match outcome {
                            JobOutcome::Card(mut result) => {
                                if let Mode::Phone(previous) = &self.mode
                                    && let (Ok(fresh), Ok(old)) =
                                        (result.as_mut(), previous.as_ref())
                                {
                                    fresh.keep_selection(old);
                                }
                                self.mode = Mode::Phone(result);
                                self.hover = None;
                            }
                            JobOutcome::AddedAndConnected { name } => {
                                self.mode = Mode::List;
                                prefer_name = Some(name.clone());
                                self.set_info(format!("Added and connected to {name}"));
                            }
                            JobOutcome::AddFailed(reason) => {
                                self.set_error(reason);
                            }
                            JobOutcome::SavedConnectFailed { name, reason } => {
                                prefer_name = Some(name.clone());
                                if let Mode::Edit(e) = &mut self.mode {
                                    e.saved = true;
                                    e.connect_failed = true;
                                    e.focus = FieldKind::Route;
                                    e.route.set_cursor(e.route.value.len(), false);
                                }
                                let detail = clean_connect_reason(&name, &reason);
                                self.set_error(format!("Saved “{name}”. Connection failed. {detail}"));
                            }
                            JobOutcome::UpdatedRoute { name } => {
                                // The saved route may no longer match the search.
                                self.query = None;
                                self.mode = Mode::List;
                                prefer_name = Some(name.clone());
                                self.set_info(format!("Saved SSH route for {name}"));
                            }
                            JobOutcome::UpdateFailed(reason) => {
                                self.set_error(reason);
                            }
                            JobOutcome::Connected { name } => {
                                if matches!(self.mode, Mode::Edit(_)) {
                                    self.mode = Mode::List;
                                }
                                prefer_name = Some(name.clone());
                                self.set_info(format!("Connected to {name}"));
                            }
                            JobOutcome::ConnectFailed { name, reason } => {
                                prefer_name = Some(name.clone());
                                if let Mode::Edit(e) = &mut self.mode {
                                    e.saved = true;
                                    e.connect_failed = true;
                                    e.focus = FieldKind::Route;
                                }
                                let detail = clean_connect_reason(&name, &reason);
                                self.set_error(format!("Could not connect to {name}: {detail}"));
                            }
                            JobOutcome::Disconnected { name } => {
                                prefer_name = Some(name.clone());
                                self.set_info(format!("Disconnected {name}"));
                            }
                            JobOutcome::Opened { name } => {
                                prefer_name = Some(name.clone());
                                self.set_info(format!("Opened window for {name}"));
                            }
                            JobOutcome::Removed { name } => {
                                self.mode = Mode::List;
                                self.set_info(format!("Removed {name}"));
                            }
                            JobOutcome::Failed(reason) => {
                                self.set_error(reason);
                            }
                        }
                    }
                }
            }
            if disconnected && self.pending.is_some() {
                self.pending = None;
                self.set_error("Operation interrupted");
                force_reload = true;
                needs_redraw = true;
            }
        }

        let now = Instant::now();
        let periodic_due = now >= self.refresh;
        if force_reload || periodic_due {
            self.reload_hosts(prefer_name.as_deref());
            self.refresh = now + REFRESH_INTERVAL;
            needs_redraw = true;
        }

        let spinning = self.pending.is_some() || self.hosts.iter().any(|h| matches!(h.state.as_str(), "connecting" | "retrying"));
        if spinning && self.next_tick.is_none_or(|at| now >= at) {
            self.next_tick = Some(now + BUSY_TICK);
            needs_redraw = true;
            view.waker().wake_after(BUSY_TICK + Duration::from_millis(1));
        } else if periodic_due || force_reload {
            view.waker().wake_after(REFRESH_INTERVAL);
        }

        if needs_redraw {
            view.request_frame();
        }
    }

    fn start_job(
        &mut self,
        view: View,
        label: impl Into<String>,
        host: Option<String>,
        work: impl FnOnce(mpsc::Sender<JobEvent>, desktop::window::Waker) + Send + 'static,
    ) {
        let (tx, rx) = mpsc::channel();
        self.pending = Some(PendingJob {
            label: label.into(),
            host,
            started: Instant::now(),
            rx,
        });
        self.pressed = None;
        self.clear_feedback();
        let waker = view.waker();
        std::thread::spawn(move || {
            work(tx, waker.clone());
            waker.wake();
        });
        view.waker().wake_after(BUSY_TICK);
        view.request_frame();
    }

    fn submit_editor(&mut self, view: View) {
        let Mode::Edit(e) = &mut self.mode else {
            return;
        };
        e.clear_composing();
        let name = e.name.value.trim().to_owned();
        let route = e.route.value.trim().to_owned();
        let saved = e.saved;
        let connect_on_save = e.connect_on_save;
        let connect_failed = e.connect_failed;
        let route_dirty = e.route_dirty();

        if let Err((field, msg)) = validate_form(&name, &route, saved) {
            if !saved || field == FieldKind::Route {
                e.focus = field;
            }
            self.set_error(msg);
            return;
        }

        if !saved {
            // New host creation: always save ("add") AND connect ("connect").
            // Once "add" succeeds, send JobEvent::Saved immediately so retries
            // never attempt "add" again.
            let label = format!("Saving and connecting to {name}…");
            let host = name.clone();
            self.start_job(view, label, Some(host), move |tx, waker| {
                if let Err(err) = bridge::change("add", &name, &route) {
                    let _ = tx.send(JobEvent::Finished(JobOutcome::AddFailed(err)));
                    return;
                }
                let _ = tx.send(JobEvent::Saved {
                    name: name.clone(),
                    route: route.clone(),
                });
                waker.wake();
                match bridge::change("connect", &name, "") {
                    Ok(()) => {
                        let _ = tx.send(JobEvent::Finished(JobOutcome::AddedAndConnected { name }));
                    }
                    Err(reason) => {
                        let _ = tx.send(JobEvent::Finished(JobOutcome::SavedConnectFailed { name, reason }));
                    }
                }
            });
        } else if connect_on_save || connect_failed {
            // Already saved: NEVER call "add". If the route changed, update via
            // "set" then "connect"; otherwise retry "connect" directly.
            let label = if route_dirty {
                format!("Updating route and connecting to {name}…")
            } else {
                format!("Connecting to {name}…")
            };
            let host = name.clone();
            self.start_job(view, label, Some(host), move |tx, waker| {
                if route_dirty {
                    if let Err(err) = bridge::change("set", &name, &route) {
                        let _ = tx.send(JobEvent::Finished(JobOutcome::UpdateFailed(err)));
                        return;
                    }
                    let _ = tx.send(JobEvent::Saved {
                        name: name.clone(),
                        route: route.clone(),
                    });
                    waker.wake();
                }
                match bridge::change("connect", &name, "") {
                    Ok(()) => {
                        let _ = tx.send(JobEvent::Finished(JobOutcome::Connected { name }));
                    }
                    Err(reason) => {
                        let _ = tx.send(JobEvent::Finished(JobOutcome::ConnectFailed { name, reason }));
                    }
                }
            });
        } else {
            // Editing an existing saved Bridge's route.
            let label = format!("Saving route for {name}…");
            let host = name.clone();
            self.start_job(view, label, Some(host), move |tx, _| {
                let outcome = match bridge::change("set", &name, &route) {
                    Ok(()) => JobOutcome::UpdatedRoute { name },
                    Err(reason) => JobOutcome::UpdateFailed(reason),
                };
                let _ = tx.send(JobEvent::Finished(outcome));
            });
        }
    }

    fn enabled(&self, action: Action) -> bool {
        self.pending.is_none()
            || action == Action::Close
            || (matches!(self.mode, Mode::Phone(_))
                && matches!(action, Action::PhoneNetwork(_) | Action::Cancel))
    }

    fn act(&mut self, view: View, action: Action) -> bool {
        if action == Action::Close {
            return false;
        }
        if !self.enabled(action) {
            return true;
        }
        match action {
            Action::Search if matches!(self.mode, Mode::List) && !self.all_hosts.is_empty() => {
                self.clear_feedback();
                let field = self
                    .query
                    .get_or_insert_with(|| TextField::new(String::new(), false));
                field.clear_composing();
                field.select_all();
                self.hover = None;
                self.pressed = None;
            }
            Action::Search | Action::Query => {}
            Action::ClearSearch | Action::EndSearch => {
                self.query =
                    (action == Action::ClearSearch).then(|| TextField::new(String::new(), false));
                self.hover = None;
                self.pressed = None;
                self.filter(None);
            }
            Action::Phone => {
                self.start_job(view, "Preparing this computer…", None, |tx, _| {
                    let _ = tx.send(JobEvent::Finished(JobOutcome::Card(Box::new(
                        phone::Card::local(),
                    ))));
                });
            }
            Action::PhoneNetwork(index) => {
                if let Mode::Phone(result) = &mut self.mode
                    && let Ok(card) = result.as_mut()
                {
                    card.choose(index);
                    self.clear_feedback();
                }
            }
            Action::CopyCard => {
                if let Mode::Phone(result) = &self.mode
                    && let Ok(card) = result.as_ref()
                {
                    if view.set_pasteboard_text(&card.json).is_ok() {
                        self.set_info("Copied. Tap Paste on your phone.");
                    } else {
                        self.set_error("Couldn’t copy the code. Scan it from your phone instead.");
                    }
                }
            }
            Action::Add => {
                self.clear_feedback();
                self.mode = Mode::Edit(Editor::adding());
            }
            Action::Cancel => {
                // The card job only reads local addresses and public keys. Drop
                // its receiver so a late refresh cannot reopen a closed card.
                if matches!(self.mode, Mode::Phone(_)) {
                    self.pending = None;
                }
                if let Mode::Edit(e) = &self.mode {
                    let saved_name = e.saved.then(|| e.name.value.trim().to_owned());
                    self.mode = Mode::List;
                    self.clear_feedback();
                    if let Some(name) = saved_name {
                        self.reload_hosts(Some(&name));
                    }
                } else {
                    self.mode = Mode::List;
                    self.clear_feedback();
                }
            }
            Action::Name => {
                if let Mode::Edit(e) = &mut self.mode
                    && !e.saved
                {
                    e.clear_composing();
                    e.focus = FieldKind::Name;
                }
            }
            Action::Address => {
                if let Mode::Edit(e) = &mut self.mode {
                    e.clear_composing();
                    e.focus = FieldKind::Route;
                }
            }
            Action::Save => self.submit_editor(view),
            Action::ConfirmRemove => {
                if let Mode::ConfirmRemove { name, .. } = &self.mode {
                    let name = name.clone();
                    let label = format!("Removing {name}…");
                    let host = name.clone();
                    self.start_job(view, label, Some(host), move |tx, _| {
                        let outcome = match bridge::change("remove", &name, "") {
                            Ok(()) => JobOutcome::Removed { name },
                            Err(reason) => JobOutcome::Failed(reason),
                        };
                        let _ = tx.send(JobEvent::Finished(outcome));
                    });
                }
            }
            Action::Edit(i) | Action::Remove(i) | Action::Select(i) | Action::Open(i) | Action::Toggle(i) => {
                let Some(h) = self.hosts.get(i).cloned() else {
                    return true;
                };
                self.cursor = i;
                if h.state == "incoming" && !matches!(action, Action::Toggle(_) | Action::Select(_)) {
                    return true;
                }
                match action {
                    Action::Select(_) => {}
                    Action::Edit(_) => {
                        self.clear_feedback();
                        self.mode = Mode::Edit(Editor::editing(&h));
                    }
                    Action::Remove(_) => {
                        self.clear_feedback();
                        self.mode = Mode::ConfirmRemove {
                            name: h.name,
                            address: h.route,
                            connected: h.state != "offline",
                        };
                    }
                    Action::Open(_) => {
                        let name = h.name;
                        let label = format!("Opening window for {name}…");
                        let host = name.clone();
                        self.start_job(view, label, Some(host), move |tx, _| {
                            let outcome = match bridge::change("open", &name, "") {
                                Ok(()) => JobOutcome::Opened { name },
                                Err(reason) => JobOutcome::Failed(reason),
                            };
                            let _ = tx.send(JobEvent::Finished(outcome));
                        });
                    }
                    Action::Toggle(_) => {
                        let name = h.name;
                        let disconnect = h.state != "offline";
                        let op = if disconnect { "disconnect" } else { "connect" };
                        let label = if disconnect {
                            format!("Disconnecting {name}…")
                        } else {
                            format!("Connecting to {name}…")
                        };
                        let host = name.clone();
                        self.start_job(view, label, Some(host), move |tx, _| {
                            let outcome = match bridge::change(op, &name, "") {
                                Ok(()) if disconnect => JobOutcome::Disconnected { name },
                                Ok(()) => JobOutcome::Connected { name },
                                Err(reason) if !disconnect => JobOutcome::ConnectFailed { name, reason },
                                Err(reason) => JobOutcome::Failed(reason),
                            };
                            let _ = tx.send(JobEvent::Finished(outcome));
                        });
                    }
                    _ => unreachable!(),
                }
            }
            Action::Close => unreachable!(),
        }
        true
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BannerTone {
    Busy,
    Info,
    Error,
}

#[derive(Debug)]
struct BannerLayout {
    tone: BannerTone,
    lines: Vec<String>,
    rect: Rect,
}

#[derive(Debug)]
pub struct Scene {
    frame: Rect,
    scale: f64,
    pad_x: i32,
    header_h: i32,
    footer_h: i32,
    hits: Vec<(Action, Rect, String)>,
    extra_describe: Vec<String>,
    rows: Vec<Rect>,
    stacked_rows: bool,
    banner: Option<BannerLayout>,
    examples_box: Option<Rect>,
    confirm_box: Option<Rect>,
    empty_box: Option<Rect>,
    phone_box: Option<Rect>,
    scrollbar: Option<(Rect, Rect)>,
}

// Share the exact text area with pointer hit testing and the IME anchor.
fn field_bounds(action: Action, rect: Rect, field: &TextField, scale: f64) -> Rect {
    if action != Action::Query {
        return rect;
    }
    let leading = rect.height - (10. * scale).round() as i32;
    let trailing = if field.value.is_empty() && field.composing.is_empty() {
        0
    } else {
        leading
    };
    Rect {
        x: rect.x + leading,
        width: (rect.width - leading - trailing).max(0),
        ..rect
    }
}

struct FieldViewport {
    start: usize,
    end: usize,
}

fn display_with_composing(value: &str, cursor: usize, composing: &str, composing_cursor: usize) -> (String, usize) {
    let cursor = clamp_char_boundary(value, cursor);
    if composing.is_empty() {
        return (value.to_owned(), cursor);
    }
    let mut out = String::with_capacity(value.len() + composing.len());
    out.push_str(&value[..cursor]);
    out.push_str(composing);
    out.push_str(&value[cursor..]);
    let comp_bytes: usize = composing.chars().take(composing_cursor).map(char::len_utf8).sum();
    (out, cursor + comp_bytes)
}

fn field_viewport(metrics: &Metrics, text: &str, cursor: usize, room_px: i32, scale: f64) -> FieldViewport {
    let cursor = clamp_char_boundary(text, cursor);
    let room = room_px.max(1);
    if metrics.width_px(text, scale, false) <= room {
        return FieldViewport { start: 0, end: text.len() };
    }
    let margin = (14.0 * scale).round() as i32;
    let caret_room = (room - margin).max(1);
    let mut start = 0;
    if metrics.width_px(&text[..cursor], scale, false) > caret_room {
        // Advance start on char boundaries until the prefix up to cursor fits.
        for (i, _) in text[..cursor].char_indices() {
            if metrics.width_px(&text[i..cursor], scale, false) <= caret_room {
                start = i;
                break;
            }
            start = cursor;
        }
    }
    let mut end = cursor;
    for (i, ch) in text[cursor..].char_indices() {
        let next = cursor + i + ch.len_utf8();
        if metrics.width_px(&text[start..next], scale, false) <= room {
            end = next;
        } else {
            break;
        }
    }
    FieldViewport { start, end }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computers_search_only_public_labels_and_the_explicit_port() {
        let mut host = Computer {
            name: "İş".into(),
            port: Some(2244),
            address: "dev@2001:db8::9".into(),
            route: "dev@2001:db8::9 --port 2244 --identity /secret/9922 --host-key-alias private --bin /bin/work".into(),
            state: "online".into(),
            detail: "noise".into(),
        };
        assert_eq!(computer_address(&host), "dev@[2001:db8::9]:2244");
        for word in [
            "is dev 2244",
            "dev@2001:db8",
            "ssh online",
            "[2001:db8::9]:2244",
            "",
        ] {
            assert!(matches_computer(&host, word), "{word}");
        }
        for word in [
            "private", "secret", "9922", "work", "noise", "offline", "is 2233",
        ] {
            assert!(!matches_computer(&host, word), "{word}");
        }
        host.route = "dev@2001:db8::9 --identity /my/key".into();
        host.port = None;
        host.state = "offline".into();
        assert!(matches_computer(&host, "disconnected failed"));
        assert!(!matches_computer(&host, "connected"));
        assert_eq!(computer_address(&host), "dev@2001:db8::9");
        assert!(!matches_computer(&host, "22"));
    }

    #[test]
    fn text_field_supports_caret_selection_word_delete_and_utf8() {
        let mut f = TextField::new("alice@stüdio.local".into(), false);
        assert_eq!(f.cursor, f.value.len());
        assert_eq!(f.selection(), None);

        // Move left across multi-byte character and insert in middle.
        f.move_left(false, true, false); // before "local"
        f.move_left(false, false, false); // before "."
        f.insert("-01", false);
        assert_eq!(f.value, "alice@stüdio-01.local");

        // Shift-select backwards by word and replace via paste.
        f.move_left(true, true, false); // selects "01"
        assert_eq!(f.selected_text(), Some("01"));
        f.insert("  02\nignored line", true);
        assert_eq!(f.value, "alice@stüdio-02.local");

        // Select all, backspace clears everything.
        f.select_all();
        assert_eq!(f.selected_text(), Some("alice@stüdio-02.local"));
        f.backspace(false, false);
        assert_eq!(f.value, "");
        assert_eq!(f.cursor, 0);

        // Word backspace, forward delete, and line delete.
        f.insert("dev@box --port 2222", false);
        f.backspace(true, false);
        assert_eq!(f.value, "dev@box --port ");
        f.move_left(false, false, true);
        f.delete_forward(true, false);
        assert_eq!(f.value, "@box --port ");
        f.delete_forward(false, true);
        assert_eq!(f.value, "");
    }

    #[test]
    fn text_field_double_click_word_selection_and_collapse() {
        let mut f = TextField::new("dev@studio --port 2222".into(), false);
        let at_port = f.value.find("2222").unwrap() + 1;
        f.select_word_at(at_port);
        assert_eq!(f.selected_text(), Some("2222"));

        // Plain left arrow collapses to start of selection without deleting.
        f.move_left(false, false, false);
        assert_eq!(f.selection(), None);
        assert_eq!(f.cursor, f.value.find("2222").unwrap());
    }

    #[test]
    fn paste_sanitizes_leading_newlines_and_tabs() {
        let mut f = TextField::new(String::new(), false);
        assert!(f.insert("\n\r  dev@studio\t--port 2222 \nsecond line", true));
        assert_eq!(f.value, "dev@studio --port 2222");
    }

    #[test]
    fn validation_gives_helpful_ssh_examples() {
        assert_eq!(validate_form("", "dev@studio", false).unwrap_err().0, FieldKind::Name);
        assert_eq!(validate_form("studio", "", false).unwrap_err().0, FieldKind::Route);
        let err = validate_form("studio", "ssh dev@studio", false).unwrap_err();
        assert_eq!(err.0, FieldKind::Route);
        assert!(err.1.contains("Omit \"ssh\""), "{}", err.1);
        let err = validate_form("studio", "dev@studio:2222", false).unwrap_err();
        assert_eq!(err.0, FieldKind::Route);
        assert!(err.1.contains("--port 2222"), "{}", err.1);
        // Valid IPv6 must not trigger the :port hint.
        assert!(validate_form("studio", "dev@2001:db8::7 --port 2222", false).is_ok());
        // Locked name in Edit mode skips name-empty error.
        assert!(validate_form("", "dev@studio", true).is_ok());
    }

    #[test]
    fn editor_tracks_saved_state_so_retry_never_readds() {
        let mut e = Editor::adding();
        assert_eq!(e.submit_label(), "Add & Connect");
        assert!(!e.saved);

        // Simulate successful "add" followed by connect failure.
        e.name = TextField::new("lab".into(), false);
        e.route = TextField::new("alice@lab.local".into(), false);
        e.saved = true;
        e.saved_route = "alice@lab.local".into();
        e.connect_failed = true;
        assert_eq!(e.submit_label(), "Retry");
        assert_eq!(e.cancel_label(), "Back to list");
        assert!(!e.route_dirty());

        // Editing the route switches label to "Save & Retry".
        e.route.insert(" --port 2222", false);
        assert!(e.route_dirty());
        assert_eq!(e.submit_label(), "Save & Retry");
    }

    #[test]
    fn field_viewport_tracks_caret_within_narrow_room_on_utf8_boundaries() {
        let metrics = Metrics::new();
        let long = "deploy@prod-eu-west-01.example.com --port 2222 --identity /home/alïce/.ssh/id_ed25519";
        let room = 180;
        for pos in [0, 10, long.find("alïce").unwrap() + 3, long.len()] {
            let pos = clamp_char_boundary(long, pos);
            let vp = field_viewport(&metrics, long, pos, room, 2.0);
            assert!(long.is_char_boundary(vp.start) && long.is_char_boundary(vp.end));
            assert!(vp.start <= pos && pos <= vp.end, "{pos} not in {}..{}", vp.start, vp.end);
            assert!(metrics.width_px(&long[vp.start..vp.end], 2.0, false) <= room);
        }
    }
}
