//! The two alerts of a plan the Core tells by itself, with the window
//! closed too (0.31): a limit that was used up renewed; and a banked reset
//! about to end unused. A thread of the Core reads every account now and
//! then as `usage::of` does, and at each reset it knows of, and judges what
//! is new against what it saw before, which it keeps in a file beside the
//! notifications: each alert is told once, also across a restart. Nothing is
//! told from the clock alone: a renewal is a reading made at or after the
//! reset that shows the window anew.

use super::{Kind, Usage, Window};
use crate::notifications::{self, New, RenewedWhen, ResetsWhen};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

/// How often every account is read, at the most.
const EVERY: u64 = 10 * 60;
/// How long after a reset its reading is asked: the agent's own count
/// starts anew a little after.
const AFTER_RESET: u64 = 90;
const DAY: u64 = 86_400;

/// What was seen of a reading: each window by its name, when it resets and
/// whether it was used up; and the banked resets' ends told, with how far
/// ahead (1 for the last day, 3 for three days).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Seen {
    pub windows: BTreeMap<String, (u64, bool)>,
    pub told: Vec<(u64, u8)>,
}

/// All that was seen, by each reading's profile.
pub type State = BTreeMap<String, Seen>;

/// A window's name as the state keeps it.
fn key(window: &Window) -> String {
    format!("{:?} {}", window.kind, window.scope)
}

/// A window's name in a sentence: "week", "5 hours", "Fable week".
fn named(window: &Window) -> String {
    let name = crate::app::new_tab::window_name(window);
    if window.scope.is_empty() { name.to_lowercase().replace("5 hours", "5-hour window") } else { name }
}

/// Whether it is used up.
fn spent(window: &Window) -> bool {
    window.used >= 100.0
}

/// What is new in a reading of `account` (its title) made at `read`, as
/// `seen` last saw it, told as the settings say: the notifications, and
/// `seen` as it is now. An account seen for the first time is only
/// noted: what ended before is never told.
pub fn judge(seen: Option<&Seen>, id: &str, account: &str, usage: &Usage, read: u64, renewed: RenewedWhen, resets: ResetsWhen) -> (Vec<New>, Seen) {
    let mut news = Vec::new();
    let mut now = Seen::default();
    let mut renewed_names = Vec::new();
    for window in &usage.windows {
        let Some(at) = window.resets else { continue };
        let was = seen.and_then(|seen| seen.windows.get(&key(window))).copied();
        // Anew: it resets later than it did, and this reading was made at
        // or after the reset it was waiting for.
        if let Some((before, was_spent)) = was
            && at > before
            && read >= before
        {
            let told = match renewed {
                RenewedWhen::RanOut => was_spent,
                RenewedWhen::Weekly => window.kind == Kind::Week,
                RenewedWhen::Every => true,
            };
            if told {
                renewed_names.push(named(window));
            }
        }
        // A window not anew keeps what it was: used up at any time before
        // its reset is what counts.
        let spent_now = match was {
            Some((before, was_spent)) if at == before => was_spent || spent(window),
            _ => spent(window),
        };
        now.windows.insert(key(window), (at, spent_now));
    }
    // With another of its limits used up it cannot work yet: that one tells
    // it as it renews. Who asked for each limit is told of each.
    let works = renewed != RenewedWhen::RanOut || !usage.windows.iter().any(|window| window.scope.is_empty() && spent(window));
    if works && !renewed_names.is_empty() {
        let which = match renewed_names.as_slice() {
            [one] => one.clone(),
            [first @ .., last] => format!("{} and {last}", first.join(", ")),
            [] => String::new(),
        };
        // As the drawing has it: who can work again, and what renewed.
        let new = New::new(notifications::Kind::Renewed, format!("{account} can work again")).body(format!("Its {which} renewed.")).key(format!("usage:renewed:{id}:{read}"));
        news.push(new);
    }
    // Banked resets: each end once at each step ahead the settings ask for,
    // of those still ahead when first seen.
    let first = seen.is_none();
    let told_before = seen.map(|seen| seen.told.clone()).unwrap_or_default();
    now.told = told_before.iter().copied().filter(|(end, _)| *end > read).collect();
    if let Some(banked) = &usage.banked {
        let (count, _) = banked.at(read);
        let mut ends: Vec<u64> = banked.ends.iter().copied().filter(|&end| end > read).collect();
        ends.dedup();
        if count > 0 {
            for end in ends {
                let steps: &[u8] = match resets {
                    ResetsWhen::LastDay => &[1],
                    ResetsWhen::ThreeDays => &[3, 1],
                };
                // The nearest step it has reached, told once; a farther
                // one it passed is not told after.
                let Some(&step) = steps.iter().filter(|&&step| end - read < u64::from(step) * DAY).min() else { continue };
                if now.told.iter().any(|&(told_end, told_step)| told_end == end && told_step <= step) {
                    continue;
                }
                now.told.push((end, step));
                let many = banked.ends.iter().filter(|&&other| other == end).count();
                let what = if many > 1 { format!("{many} banked resets of {account} end") } else { format!("A banked reset of {account} ends") };
                let title = format!("{what} {}", when_words(end, read, step));
                let body = format!("{count} banked. Use {} or {} gone.", if many > 1 { "them" } else { "it" }, if many > 1 { "they are" } else { "it is" });
                news.push(New::new(notifications::Kind::Resets, title).body(body).key(format!("usage:resets:{id}:{end}:{step}")));
            }
        }
    }
    let _ = first;
    (news, now)
}

/// When a banked reset ends, as its alert says it: "today at 18:00",
/// "tomorrow at 09:20", or three days ahead "in 2d 23h".
fn when_words(end: u64, now: u64, step: u8) -> String {
    let day = |at: u64| (at as i64 + crate::sys::utc_offset(at)).div_euclid(DAY as i64);
    let local = (end as i64 + crate::sys::utc_offset(end)).rem_euclid(DAY as i64) / 60;
    let clock = format!("{:02}:{:02}", local / 60, local % 60);
    match day(end) - day(now) {
        0 => format!("today at {clock}"),
        1 if step == 1 => format!("tomorrow at {clock}"),
        _ => format!("in {}", crate::app::foot::until(end, now)),
    }
}

/// Where what was seen is kept: beside the notifications.
fn path() -> Option<PathBuf> {
    notifications::Notices::path().map(|path| path.with_file_name("usage-alerts"))
}

/// The state as kept: `w ID KEY… RESETS SPENT` and `t ID END STEP` lines;
/// what is not as written is left out.
pub fn parse(text: &str) -> State {
    let mut state = State::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split('\t').collect();
        match words.as_slice() {
            ["w", id, key, at, spent] => {
                if let Ok(at) = at.parse() {
                    state.entry((*id).to_owned()).or_default().windows.insert((*key).to_owned(), (at, *spent == "1"));
                }
            }
            ["t", id, end, step] => {
                if let (Ok(end), Ok(step)) = (end.parse(), step.parse()) {
                    state.entry((*id).to_owned()).or_default().told.push((end, step));
                }
            }
            ["a", id] => {
                state.entry((*id).to_owned()).or_default();
            }
            _ => {}
        }
    }
    state
}

pub fn text(state: &State) -> String {
    let mut out = String::new();
    for (id, seen) in state {
        let clean = |word: &str| word.replace(['\t', '\n'], " ");
        out.push_str(&format!("a\t{}\n", clean(id)));
        for (key, (at, spent)) in &seen.windows {
            out.push_str(&format!("w\t{}\t{}\t{at}\t{}\n", clean(id), clean(key), u8::from(*spent)));
        }
        for (end, step) in &seen.told {
            out.push_str(&format!("t\t{}\t{end}\t{step}\n", clean(id)));
        }
    }
    out
}

/// When to look again after `state` was seen at `now`: in ten minutes, or
/// just after the soonest reset or step of a banked reset before that.
pub fn next(state: &State, now: u64, resets: ResetsWhen) -> u64 {
    let mut at = now + EVERY;
    for seen in state.values() {
        for &(reset, _) in seen.windows.values() {
            if reset > now {
                at = at.min(reset + AFTER_RESET);
            }
        }
    }
    let _ = resets;
    at.max(now + 60)
}

/// Whether a Core watches, as the clock of scheduled tasks decides it:
/// the person's own Core, whose runtime folder and restore file are the
/// account's own, does unless `MOONSHIP_USAGE_WATCH` is `off`; one of a
/// test or a lab, with folders of its own, only where it says `on` or
/// `soon` (two seconds rather than half a minute, for pictures). So no
/// test's Core ever rings by itself without asking to. How long it waits
/// first, where it does.
pub fn first_look(said: Option<&str>, own_folders: bool) -> Option<u64> {
    match said {
        Some("off") => None,
        Some("soon") => Some(2),
        Some("on") => Some(30),
        _ if own_folders => None,
        _ => Some(30),
    }
}

/// Starts the thread, in the Core, where `first_look` says.
pub fn start() {
    let runtime = crate::runtime::account_dir().is_none_or(|person| !crate::runtime::same_place(&crate::runtime::Runtime::locate().dir, &person));
    let restore = match (crate::restore::path(), crate::restore::account_path()) {
        (Some(path), Some(person)) => !crate::runtime::same_place(&path, &person),
        _ => true,
    };
    let Some(first) = first_look(std::env::var("MOONSHIP_USAGE_WATCH").ok().as_deref(), runtime || restore) else { return };
    let _ = std::thread::Builder::new().name("usage-alerts".into()).spawn(move || watch(first));
}

fn now() -> u64 {
    super::now()
}

/// The reading an answer of `usage::of` holds, and when it was made; none
/// where it is the last one told again, as none came since: nothing is new in
/// it, and a limit it has no more did not renew.
fn reading(answer: &str, start: u64) -> Option<(Usage, u64)> {
    let whole = crate::chat::js::J::parse(answer).filter(|told| told.get("failed").is_none())?;
    let read = whole.num("read").filter(|read| read.is_finite() && *read > 0.0).map_or(start, |read| read as u64);
    Some((Usage::parse(answer)?, read))
}

fn watch(first: u64) {
    // Not at the very start: a Core that just came up has other work.
    std::thread::sleep(Duration::from_secs(first));
    loop {
        let settings = crate::settings::current();
        let rings = &settings.rings;
        let wanted = [notifications::Kind::Renewed, notifications::Kind::Resets].iter().any(|kind| rings.ways(*kind).has(notifications::Ways::APP));
        // A file larger than any state is no state.
        let mut state = path().filter(|path| std::fs::metadata(path).is_ok_and(|file| file.len() <= 1 << 20)).and_then(|path| std::fs::read_to_string(path).ok()).map(|text| parse(&text)).unwrap_or_default();
        if wanted {
            let profiles = crate::profiles::asked(&[]).ok().and_then(|json| {
                let root = crate::json::parse(&json)?;
                crate::app::new_tab::profiles(&root)
            });
            let mut news = Vec::new();
            let start = now();
            for profile in crate::app::foot::readings(profiles.as_deref().unwrap_or_default()) {
                // Fresh where a reset it waited for has passed.
                let fresh = state.get(&profile.id).is_some_and(|seen| seen.windows.values().any(|&(at, _)| at <= start));
                let Ok(answer) = super::of(&profile.id, fresh) else { continue };
                let Some((usage, read)) = reading(&answer, start) else { continue };
                let (told, seen) = judge(state.get(&profile.id), &profile.id, &profile.title, &usage, read, rings.renewed_when, rings.resets_when);
                news.extend(told);
                state.insert(profile.id.clone(), seen);
            }
            if let Some(path) = path() {
                let partial = path.with_extension("partial");
                if std::fs::write(&partial, text(&state)).and_then(|()| std::fs::rename(&partial, &path)).is_err() {
                    let _ = std::fs::remove_file(&partial);
                }
            }
            for new in news {
                let _ = crate::cli::ask_running(&notifications::request(&new));
            }
        }
        let wake = next(&state, now(), rings.resets_when);
        std::thread::sleep(Duration::from_secs(wake.saturating_sub(now()).max(60)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::usage::Banked;

    fn usage(windows: &[(Kind, &str, f32, u64)], banked: Option<Banked>) -> Usage {
        let windows = windows.iter().map(|&(kind, scope, used, at)| Window { kind, scope: scope.into(), used, resets: Some(at), binds: false }).collect();
        Usage { plan: "Max".into(), windows, banked, ..Usage::default() }
    }

    #[test]
    fn the_last_reading_told_again_as_none_came_since_is_no_news() {
        let answer = |more: &str| format!(r#"{{"read":70,"plan":"Max","windows":[{{"kind":"week","scope":"","used":100,"resets":900,"binds":true}}]{more}}}"#);
        assert_eq!(reading(&answer(""), 80), Some((usage_of(&answer("")), 70)));
        assert_eq!(reading(&answer(r#","failed":75,"why":"Claude Code did not answer within 20 seconds.""#), 80), None);
        assert_eq!(reading(r#"{"read":70,"problem":"signed out"}"#, 80), None);
    }

    fn usage_of(answer: &str) -> Usage {
        Usage::parse(answer).unwrap()
    }

    #[test]
    fn a_limit_that_ran_out_is_told_once_when_a_reading_after_its_reset_shows_it_anew() {
        let (t0, week) = (1_797_508_800, 1_797_508_800 + 3600);
        let titles = |news: &[New]| news.iter().map(|new| new.title.clone()).collect::<Vec<_>>();
        // First seen: only noted, though it ran out.
        let (news, seen) = judge(None, "claude@third", "Claude Code · third", &usage(&[(Kind::Week, "", 100., week), (Kind::Week, "Fable", 40., week)], None), t0, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert!(news.is_empty());
        // A reading before the reset, a minute apart: nothing.
        let (news, seen) = judge(Some(&seen), "claude@third", "Claude Code · third", &usage(&[(Kind::Week, "", 100., week), (Kind::Week, "Fable", 41., week)], None), t0 + 60, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert!(news.is_empty());
        // A reading that failed at the reset time makes no call; the next
        // one after it tells: the week, not the Fable week that had plenty.
        let next = week + 7 * DAY;
        let after = usage(&[(Kind::Week, "", 0., next), (Kind::Week, "Fable", 0., next)], None);
        let (news, seen) = judge(Some(&seen), "claude@third", "Claude Code · third", &after, week + 300, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert_eq!(titles(&news), ["Claude Code · third can work again"]);
        assert_eq!(news[0].body, "Its week renewed.");
        // Kept, and read back as after a restart: not told again.
        let state: State = [("claude@third".to_owned(), seen)].into();
        let state = parse(&text(&state));
        let (news, _) = judge(state.get("claude@third"), "claude@third", "Claude Code · third", &after, week + 360, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert!(news.is_empty());
        // Every limit, as the setting may say: both, in one.
        let (_, seen) = judge(None, "codex", "Codex", &usage(&[(Kind::FiveHours, "", 20., week), (Kind::Week, "", 20., week)], None), t0, RenewedWhen::Every, ResetsWhen::LastDay);
        let (news, _) = judge(Some(&seen), "codex", "Codex", &usage(&[(Kind::FiveHours, "", 0., next), (Kind::Week, "", 0., next)], None), week + 100, RenewedWhen::Every, ResetsWhen::LastDay);
        assert_eq!(news[0].body, "Its 5-hour window and week renewed.");
        // One that had some left could work all the time.
        let told_as = |when: RenewedWhen, used: f32, others: &[(Kind, &str, f32, u64)]| {
            let (_, seen) = judge(None, "codex", "Codex", &usage(&[&[(Kind::FiveHours, "", used, week)], others].concat(), None), t0, when, ResetsWhen::LastDay);
            judge(Some(&seen), "codex", "Codex", &usage(&[&[(Kind::FiveHours, "", 0., next)], others].concat(), None), week + 100, when, ResetsWhen::LastDay).0.len()
        };
        let told = |used: f32, others: &[(Kind, &str, f32, u64)]| told_as(RenewedWhen::RanOut, used, others);
        assert_eq!((told(97., &[]), told(100., &[])), (0, 1));
        // While its week is used up it cannot work, whatever else renews;
        // that of one model alone keeps it from nothing else.
        assert_eq!(told(100., &[(Kind::Week, "", 100., next)]), 0);
        assert_eq!(told(100., &[(Kind::Week, "Fable", 100., next)]), 1);
        // Who asked for every limit is told of every one.
        assert_eq!(told_as(RenewedWhen::Every, 20., &[(Kind::Week, "", 100., next)]), 1);
    }

    #[test]
    fn a_banked_reset_is_told_once_at_each_step_the_settings_ask_and_never_one_that_ended_before_it_was_seen() {
        let t0 = 1_797_508_800;
        let banked = Banked { count: 3, ends: vec![t0 - 100, t0 + 2 * DAY, t0 + 5 * DAY] };
        let plain = usage(&[], Some(banked.clone()));
        let (news, seen) = judge(None, "codex", "Codex", &plain, t0, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert!(news.is_empty(), "none in its last day yet, and the one that ended is never told");
        let later = t0 + DAY + 3600;
        let (news, seen) = judge(Some(&seen), "codex", "Codex", &plain, later, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert_eq!(news.len(), 1);
        assert!(news[0].title.starts_with("A banked reset of Codex ends t"), "{}", news[0].title);
        assert_eq!(news[0].body, "2 banked. Use it or it is gone.");
        assert_eq!(news[0].kind, notifications::Kind::Resets);
        let (news, _) = judge(Some(&parse(&text(&[("codex".to_owned(), seen.clone())].into()))["codex"]), "codex", "Codex", &plain, later + 60, RenewedWhen::RanOut, ResetsWhen::LastDay);
        assert!(news.is_empty());
        // Three days before as well: told at three days, then again on its
        // last day, once each.
        let (_, seen) = judge(None, "codex", "Codex", &plain, t0, RenewedWhen::RanOut, ResetsWhen::ThreeDays);
        let (news, _) = judge(Some(&seen), "codex", "Codex", &plain, t0 + 60, RenewedWhen::RanOut, ResetsWhen::ThreeDays);
        assert_eq!(news.len(), 0, "the three days' step was told as it was first seen");
        let (first, _) = judge(None, "codex", "Codex", &plain, t0, RenewedWhen::RanOut, ResetsWhen::ThreeDays);
        assert_eq!(first.iter().map(|new| new.title.contains(" in 1d 23h") || new.title.contains(" in 2d")).collect::<Vec<_>>(), [true]);
        let (news, seen) = judge(Some(&seen), "codex", "Codex", &plain, later, RenewedWhen::RanOut, ResetsWhen::ThreeDays);
        assert_eq!(news.len(), 1);
        let (news, _) = judge(Some(&seen), "codex", "Codex", &plain, later + 60, RenewedWhen::RanOut, ResetsWhen::ThreeDays);
        assert!(news.is_empty());
    }

    #[test]
    fn only_the_persons_own_core_watches_unless_a_test_or_a_lab_asks() {
        assert_eq!(first_look(None, false), Some(30));
        assert_eq!(first_look(Some("off"), false), None);
        assert_eq!(first_look(None, true), None, "a test's Core rings nothing by itself");
        assert_eq!((first_look(Some("on"), true), first_look(Some("soon"), true)), (Some(30), Some(2)));
    }

    #[test]
    fn what_was_seen_reads_back_and_a_damaged_line_is_left_out() {
        let mut state = State::new();
        state.insert("claude@third".into(), Seen { windows: [("Week ".to_owned(), (5, true))].into(), told: vec![(9, 1)] });
        assert_eq!(parse(&text(&state)), state);
        let damaged = format!("{}w\tx\tWeek \tnot-a-number\t1\nt\tx\t9\nnonsense\n", text(&state));
        assert_eq!(parse(&damaged)["claude@third"], state["claude@third"]);
    }
}
