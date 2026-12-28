//! When a scheduled task runs: once, every so many minutes, on chosen days
//! at a time of day, on a day of each month, or as a cron line says; each
//! read on the clock of the computer the task is on.
//!
//! A time of day is a time on that computer's wall clock. Where the clock
//! jumps ahead (spring), a time in the gap runs as much later as the gap is
//! long; where it goes back (autumn), a time that comes twice runs on its
//! first pass only. So a task never runs twice for one time. That rule and
//! the dialect of cron lines are Orca's (MIT, `src/shared/automations/
//! scheduling/automation-schedule-calendar.ts` and
//! `automation-cron-field-parsing.ts`); the reading of an interval from the
//! slot that was due is T3 Code's (MIT, `apps/server/src/scheduledTasks/
//! Schedule.ts`).
use std::fmt::Write as _;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;
/// A cron line may name a day that comes once in eight years (29 February
/// across a century): it is looked for that far and no further.
const CRON_DAYS: i64 = 9 * 366;
/// Every so many minutes: from five to four weeks.
pub const EVERY_MOST: u32 = 28 * 24 * 60;
/// The shortest time between two runs of a task, in minutes: an agent left
/// to itself is not started more often, whatever the schedule.
pub const SHORTEST: u32 = 5;

/// Sunday first, as cron counts them.
pub const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const SHORT_DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
/// Monday to Friday, as a set of `DAYS`.
pub const WEEKDAYS: u8 = 0b011_1110;
pub const EVERY_DAY: u8 = 0b111_1111;

/// A time of day on the wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Clock {
    pub hour: u8,
    pub minute: u8,
}

impl Clock {
    /// `9:30`, `09:30`: hours to 23, minutes to 59.
    pub fn parse(text: &str) -> Option<Clock> {
        let (hour, minute) = text.trim().split_once(':')?;
        if hour.is_empty() || hour.len() > 2 || minute.len() != 2 || !hour.bytes().chain(minute.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let (hour, minute) = (hour.parse::<u8>().ok()?, minute.parse::<u8>().ok()?);
        (hour < 24 && minute < 60).then_some(Clock { hour, minute })
    }

    pub fn text(self) -> String {
        format!("{:02}:{:02}", self.hour, self.minute)
    }

    fn seconds(self) -> i64 {
        i64::from(self.hour) * HOUR + i64::from(self.minute) * MINUTE
    }
}

/// When a task runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// Once, at this time (seconds since 1970).
    Once { at: i64 },
    /// Every so many minutes, the first one interval after `from`, in
    /// elapsed time: the clock's jumps do not move it.
    Every { minutes: u32, from: i64 },
    /// On the days of the set (`1 << day`, Sunday 0) at a time of day.
    Days { days: u8, at: Clock },
    /// On a day of each month; one past a month's end runs on its last day.
    Monthly { day: u8, at: Clock },
    /// As a five-field cron line says.
    Cron(Cron),
}

/// The computer's time zone, as far as a schedule needs it: how far its
/// wall clock is ahead of UTC at an instant. A test gives one of its own.
pub trait Zone {
    fn offset(&self, at: i64) -> i64;
}

/// The time zone of the computer this runs on.
pub struct Local;

impl Zone for Local {
    fn offset(&self, at: i64) -> i64 {
        crate::sys::utc_offset(u64::try_from(at).unwrap_or(0))
    }
}

/// A date on the wall clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i64,
    pub month: u8,
    pub day: u8,
}

/// Days since 1970-01-01 of a date (Howard Hinnant's `days_from_civil`).
pub(crate) fn days_from_civil(year: i64, month: u8, day: u8) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let month = i64::from(month);
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date `days` after 1970-01-01 (Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> Date {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    Date { year: yoe + era * 400 + i64::from(month <= 2), month, day }
}

fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Sunday 0, as `DAYS`.
fn weekday(days: i64) -> usize {
    (days + 4).rem_euclid(7) as usize
}

/// What the wall clock shows at an instant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub date: Date,
    /// Days since 1970-01-01 of `date`.
    pub days: i64,
    pub weekday: usize,
    pub clock: Clock,
}

pub fn wall(zone: &dyn Zone, at: i64) -> Wall {
    let local = at.saturating_add(zone.offset(at));
    let days = local.div_euclid(DAY);
    let seconds = local.rem_euclid(DAY);
    Wall {
        date: civil_from_days(days),
        days,
        weekday: weekday(days),
        clock: Clock { hour: (seconds / HOUR) as u8, minute: (seconds % HOUR / MINUTE) as u8 },
    }
}

/// The instant the wall clock shows `clock` on day `days`: a time the clock
/// skips comes as much later as the gap is long, a time it shows twice is
/// its first pass (Orca's `instantOf`).
pub fn instant(zone: &dyn Zone, days: i64, clock: Clock) -> i64 {
    let local = days * DAY + clock.seconds();
    let (before, after) = (zone.offset(local - DAY), zone.offset(local + DAY));
    let (early, late) = (local - before, local - after);
    let early_fits = zone.offset(early) == before;
    let late_fits = zone.offset(late) == after;
    match (early_fits, late_fits) {
        (true, true) => early.min(late),
        (false, true) => late,
        _ => early,
    }
}

impl When {
    /// Why a schedule made now comes too often for a task, if it does: a
    /// run at most every five minutes. One kept from before is read as
    /// ever, and its runs are spaced so.
    pub fn too_often(&self) -> Option<&'static str> {
        match self {
            When::Every { minutes, .. } if *minutes < SHORTEST => Some("A task runs at most every five minutes: every 5m is the shortest."),
            When::Cron(cron) if cron.shortest() < SHORTEST => Some("A task runs at most every five minutes, and this cron line comes more often."),
            _ => None,
        }
    }

    /// The first time it runs after `after`, if it runs again.
    pub fn next(&self, zone: &dyn Zone, after: i64) -> Option<i64> {
        match self {
            When::Once { at } => (*at > after).then_some(*at),
            When::Every { minutes, from } => {
                // One interval after it is counted from, then on that cadence.
                let step = i64::from((*minutes).clamp(SHORTEST, EVERY_MOST)) * MINUTE;
                let passed = if after < *from { 1 } else { (after - from) / step + 1 };
                from.checked_add(passed.checked_mul(step)?)
            }
            When::Days { days, at } => {
                if days & EVERY_DAY == 0 {
                    return None;
                }
                let first = wall(zone, after).days - 1;
                (first..first + 9).filter(|day| days & (1 << weekday(*day)) != 0).map(|day| instant(zone, day, *at)).find(|t| *t > after)
            }
            When::Monthly { day, at } => {
                let start = wall(zone, after).date;
                let (mut year, mut month) = (start.year, start.month);
                // The month before too, for an `after` just past a midnight.
                if month == 1 {
                    (year, month) = (year - 1, 12);
                } else {
                    month -= 1;
                }
                for _ in 0..16 {
                    let date = Date { year, month, day: (*day).clamp(1, 31).min(days_in_month(year, month)) };
                    let t = instant(zone, days_from_civil(date.year, date.month, date.day), *at);
                    if t > after {
                        return Some(t);
                    }
                    if month == 12 {
                        (year, month) = (year + 1, 1);
                    } else {
                        month += 1;
                    }
                }
                None
            }
            When::Cron(cron) => cron.next(zone, after),
        }
    }

    /// The runs it would have made after `after` up to `now`: how many (at
    /// most `most`, then `most` with `more`) and the last of them.
    pub fn between(&self, zone: &dyn Zone, after: i64, now: i64, most: usize) -> Missed {
        let mut missed = Missed::default();
        if let When::Every { minutes, from } = self {
            // Counted, not walked: a week asleep is ten thousand minutes.
            let Some(first) = self.next(zone, after).filter(|first| *first <= now) else { return missed };
            let step = i64::from((*minutes).clamp(SHORTEST, EVERY_MOST)) * MINUTE;
            let count = ((now - first) / step + 1) as usize;
            missed.count = count.min(most);
            missed.more = count > most;
            missed.last = Some(from + ((now - from) / step) * step);
            return missed;
        }
        let mut at = after;
        while let Some(next) = self.next(zone, at).filter(|next| *next <= now) {
            if missed.count == most {
                missed.more = true;
                // The last of them is the newest one, wherever it is.
                missed.last = self.last_before(zone, after, now).or(missed.last);
                break;
            }
            missed.count += 1;
            missed.last = Some(next);
            at = next;
        }
        missed
    }

    /// The newest run at or before `now`, after `after`: looked for in the
    /// last hour, then in a window twice as long each time.
    fn last_before(&self, zone: &dyn Zone, after: i64, now: i64) -> Option<i64> {
        let mut window = HOUR;
        loop {
            let from = now.saturating_sub(window).max(after);
            let mut last = None;
            let mut at = from;
            while let Some(next) = self.next(zone, at).filter(|next| *next <= now) {
                last = Some(next);
                at = next;
            }
            if last.is_some() || from == after {
                return last;
            }
            window = window.saturating_mul(2);
        }
    }

    /// The line it is kept and typed as: `once 2026-12-20 09:00`,
    /// `every 30m`, `every 2h`, `daily 09:00`, `weekdays 09:00`,
    /// `weekly mon,fri 09:00`, `monthly 15 09:00`, `cron 0 9 * * 1-5`.
    /// A once and an every hold their instant after a `@`.
    pub fn line(&self) -> String {
        match self {
            When::Once { at } => format!("once @{at}"),
            When::Every { minutes, from } if minutes % 60 == 0 => format!("every {}h @{from}", minutes / 60),
            When::Every { minutes, from } => format!("every {minutes}m @{from}"),
            When::Days { days, at } if *days == EVERY_DAY => format!("daily {}", at.text()),
            When::Days { days, at } if *days == WEEKDAYS => format!("weekdays {}", at.text()),
            When::Days { days, at } => {
                let names: Vec<_> = (0..7).filter(|d| days & (1 << d) != 0).map(|d| SHORT_DAYS[d]).collect();
                format!("weekly {} {}", names.join(","), at.text())
            }
            When::Monthly { day, at } => format!("monthly {day} {}", at.text()),
            When::Cron(cron) => format!("cron {}", cron.text),
        }
    }

    /// Reads what [`When::line`] writes, and what a person types on the
    /// command line: `once 2026-12-20 09:00` and `every 30m` without an
    /// instant are read at `now`, on the computer's clock.
    pub fn parse(zone: &dyn Zone, line: &str, now: i64) -> Result<When, String> {
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(w, r)| (w, r.trim()));
        let (rest, instant) = match rest.rsplit_once('@') {
            Some((head, tail)) if !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()) => (head.trim(), tail.parse::<i64>().ok()),
            _ => (rest, None),
        };
        let clock = |text: &str| Clock::parse(text).ok_or_else(|| format!("{text:?} is no time of day: write it as 09:30."));
        match word.to_ascii_lowercase().as_str() {
            "once" => {
                if let Some(at) = instant.filter(|_| rest.is_empty()) {
                    return Ok(When::Once { at });
                }
                let (date, time) = rest.split_once(char::is_whitespace).ok_or("Write once as: once 2026-12-20 09:30.")?;
                let date = parse_date(date.trim()).ok_or("Write the date as 2026-12-20.")?;
                Ok(When::Once { at: instant_of(zone, date, clock(time)?) })
            }
            "every" => {
                let amount = rest.trim();
                let (number, unit) = amount.split_at(amount.find(|c: char| !c.is_ascii_digit()).unwrap_or(amount.len()));
                let number: u32 = number.parse().map_err(|_| "Write every as: every 30m or every 2h.".to_owned())?;
                let minutes = match unit.trim() {
                    "m" | "min" | "minute" | "minutes" => number,
                    "h" | "hour" | "hours" => number.checked_mul(60).ok_or("That is too long.")?,
                    _ => return Err("Write every as: every 30m or every 2h.".into()),
                };
                if !(1..=EVERY_MOST).contains(&minutes) {
                    return Err("Every is from five minutes to four weeks.".into());
                }
                Ok(When::Every { minutes, from: instant.unwrap_or(now) })
            }
            "daily" => Ok(When::Days { days: EVERY_DAY, at: clock(rest)? }),
            "weekdays" => Ok(When::Days { days: WEEKDAYS, at: clock(rest)? }),
            "weekly" => {
                let (names, time) = rest.rsplit_once(char::is_whitespace).ok_or("Write weekly as: weekly mon,wed 09:30.")?;
                let mut days = 0u8;
                for name in names.split(',').map(str::trim).filter(|n| !n.is_empty()) {
                    let lower = name.to_ascii_lowercase();
                    let at = SHORT_DAYS.iter().position(|d| lower.starts_with(d)).ok_or_else(|| format!("{name:?} is no day: write mon, tue, wed, thu, fri, sat or sun."))?;
                    days |= 1 << at;
                }
                if days == 0 {
                    return Err("Name a day: weekly mon,wed 09:30.".into());
                }
                Ok(When::Days { days, at: clock(time)? })
            }
            "monthly" => {
                let (day, time) = rest.split_once(char::is_whitespace).ok_or("Write monthly as: monthly 15 09:30.")?;
                let day: u8 = day.trim().parse().ok().filter(|d| (1..=31).contains(d)).ok_or("A day of the month is from 1 to 31.")?;
                Ok(When::Monthly { day, at: clock(time)? })
            }
            "cron" => Ok(When::Cron(Cron::parse(rest)?)),
            _ => Err("Say when as once, every, daily, weekdays, weekly, monthly or cron.".into()),
        }
    }

    /// In words, as the page and the command line say it: "Weekdays at
    /// 09:00", "Every 30 minutes".
    pub fn words(&self, zone: &dyn Zone, now: i64) -> String {
        match self {
            When::Once { at } => format!("Once, {}", moment(zone, *at, now)),
            When::Every { minutes, .. } => match minutes {
                1 => "Every minute".into(),
                60 => "Every hour".into(),
                m if m % (24 * 60) == 0 && m / (24 * 60) > 1 => format!("Every {} days", m / (24 * 60)),
                m if m % 60 == 0 => format!("Every {} hours", m / 60),
                m => format!("Every {m} minutes"),
            },
            When::Days { days, at } => format!("{} at {}", days_words(*days), at.text()),
            When::Monthly { day, at } if *day >= 29 => format!("Monthly on the {} at {}, or the month's last day", ordinal(*day), at.text()),
            When::Monthly { day, at } => format!("Monthly on the {} at {}", ordinal(*day), at.text()),
            When::Cron(cron) => format!("As the cron line {} says", cron.text),
        }
    }
}

/// What [`When::between`] found.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Missed {
    pub count: usize,
    pub more: bool,
    pub last: Option<i64>,
}

pub fn parse_date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() || year.len() != 4 || month.is_empty() || month.len() > 2 || day.is_empty() || day.len() > 2 {
        return None;
    }
    let (year, month, day) = (year.parse::<i64>().ok()?, month.parse::<u8>().ok()?, day.parse::<u8>().ok()?);
    ((1..=12).contains(&month) && day >= 1 && day <= days_in_month(year, month)).then_some(Date { year, month, day })
}

/// The instant a date and a time of day stand for on this clock.
pub fn instant_of(zone: &dyn Zone, date: Date, clock: Clock) -> i64 {
    instant(zone, days_from_civil(date.year, date.month, date.day), clock)
}

fn ordinal(n: u8) -> String {
    let suffix = match (n % 10, n % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{n}{suffix}")
}

/// "Every day", "Weekdays", "Weekends", "Mondays", "Mondays and Fridays",
/// "Mondays, Wednesdays and Fridays".
pub fn days_words(days: u8) -> String {
    match days & EVERY_DAY {
        EVERY_DAY => return "Every day".into(),
        WEEKDAYS => return "Weekdays".into(),
        0b100_0001 => return "Weekends".into(),
        _ => {}
    }
    // Monday first, as a week is read.
    let names: Vec<String> = [1, 2, 3, 4, 5, 6, 0].into_iter().filter(|d| days & (1 << d) != 0).map(|d| format!("{}s", DAYS[d])).collect();
    match names.as_slice() {
        [] => "Never".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

/// When a time is, read from now: "today at 14:30", "tomorrow at 09:00",
/// "on Monday at 09:00", "on Saturday 3 January at 09:00", the year where
/// it is another.
pub fn moment(zone: &dyn Zone, at: i64, now: i64) -> String {
    let (then, today) = (wall(zone, at), wall(zone, now));
    let clock = then.clock.text();
    match then.days - today.days {
        0 => format!("today at {clock}"),
        1 => format!("tomorrow at {clock}"),
        -1 => format!("yesterday at {clock}"),
        2..=6 => format!("on {} at {clock}", DAYS[then.weekday]),
        _ if then.date.year == today.date.year => format!("on {} {} {} at {clock}", DAYS[then.weekday], then.date.day, MONTHS[usize::from(then.date.month - 1)]),
        _ => format!("on {} {} {} at {clock}", then.date.day, MONTHS[usize::from(then.date.month - 1)], then.date.year),
    }
}

/// A moment as a list's narrow column says it: "Today 09:00", "Mon
/// 09:00", "3 Jan 09:00".
/// A time gone by, as short: "Today 09:00", "Yesterday 09:00", "Sat
/// 09:00" within a week, else its date (0.31).
pub fn short_past(zone: &dyn Zone, at: i64, now: i64) -> String {
    let (then, today) = (wall(zone, at), wall(zone, now));
    let clock = then.clock.text();
    let day = |name: &str| name.get(..3).unwrap_or(name).to_owned();
    match today.days - then.days {
        0 => format!("Today {clock}"),
        1 => format!("Yesterday {clock}"),
        2..=6 => format!("{} {clock}", day(DAYS[then.weekday])),
        _ if then.date.year == today.date.year => format!("{} {} {clock}", then.date.day, day(MONTHS[usize::from(then.date.month - 1)])),
        _ => format!("{} {} {}", then.date.day, day(MONTHS[usize::from(then.date.month - 1)]), then.date.year),
    }
}

pub fn short(zone: &dyn Zone, at: i64, now: i64) -> String {
    let (then, today) = (wall(zone, at), wall(zone, now));
    let clock = then.clock.text();
    let day = |name: &str| name.get(..3).unwrap_or(name).to_owned();
    match then.days - today.days {
        0 => format!("Today {clock}"),
        1 => format!("Tomorrow {clock}"),
        2..=6 => format!("{} {clock}", day(DAYS[then.weekday])),
        _ if then.date.year == today.date.year => format!("{} {} {clock}", then.date.day, day(MONTHS[usize::from(then.date.month - 1)])),
        _ => format!("{} {} {}", then.date.day, day(MONTHS[usize::from(then.date.month - 1)]), then.date.year),
    }
}

/// How long from now, or how long ago: "in 12 minutes", "3 hours ago".
pub fn from_now(at: i64, now: i64) -> String {
    let span = (at - now).abs();
    let words = if span < MINUTE {
        return if at >= now { "in a moment".into() } else { "just now".into() };
    } else if span < HOUR {
        plural(span / MINUTE, "minute")
    } else if span < DAY {
        plural(span / HOUR, "hour")
    } else {
        plural(span / DAY, "day")
    };
    if at >= now { format!("in {words}") } else { format!("{words} ago") }
}

/// How long a run took: "40 seconds", "3 minutes", "1 hour 5 minutes".
pub fn span(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < MINUTE {
        return plural(seconds, "second");
    }
    if seconds < HOUR {
        return plural(seconds / MINUTE, "minute");
    }
    let (hours, minutes) = (seconds / HOUR, seconds % HOUR / MINUTE);
    if minutes == 0 { plural(hours, "hour") } else { format!("{} {}", plural(hours, "hour"), plural(minutes, "minute")) }
}

pub fn plural(n: i64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// A five-field cron line: minute, hour, day of the month, month, day of
/// the week, read as Orca reads one (vixie cron).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cron {
    pub text: String,
    minutes: u64,
    hours: u32,
    month_days: u32,
    months: u16,
    week_days: u8,
    /// A day field is restricted unless one of its terms ranges over `*`;
    /// with both restricted, a day matches on either.
    month_days_restricted: bool,
    week_days_restricted: bool,
}

const MONTH_NAMES: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

impl Cron {
    pub fn parse(text: &str) -> Result<Cron, String> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let fields: Vec<&str> = text.split(' ').collect();
        let [minute, hour, month_day, month, week_day] = fields.as_slice() else {
            return Err("A cron line has five fields: minute, hour, day of the month, month, day of the week.".into());
        };
        let minutes = field(minute, 0, 59, None, "minute")?;
        let hours = field(hour, 0, 23, None, "hour")?;
        let month_days = field(month_day, 1, 31, None, "day of the month")?;
        let months = field(month, 1, 12, Some(&MONTH_NAMES), "month")?;
        // 7 is Sunday too.
        let week_days = field(week_day, 0, 7, Some(&SHORT_DAYS), "day of the week")?;
        let week_days = (week_days & 0x7f) | u64::from(week_days & 0x80 != 0);
        let restricted = |field: &str| !field.split(',').any(|term| term.split('/').next().is_some_and(|range| range.trim() == "*"));
        let cron = Cron {
            minutes,
            hours: hours as u32,
            month_days: month_days as u32,
            months: months as u16,
            week_days: week_days as u8,
            month_days_restricted: restricted(month_day),
            week_days_restricted: restricted(week_day),
            text,
        };
        if !cron.ever() {
            return Err("That cron line names a day that never comes.".into());
        }
        Ok(cron)
    }

    /// The fewest minutes between two of its times, a day's last and the
    /// next day's first counted too.
    fn shortest(&self) -> u32 {
        let times: Vec<u32> = (0..24u32).filter(|h| self.hours & (1 << h) != 0).flat_map(|h| (0..60u32).filter(|m| self.minutes & (1 << m) != 0).map(move |m| h * 60 + m)).collect();
        let (Some(first), Some(last)) = (times.first(), times.last()) else { return u32::MAX };
        let wrap = if times.len() > 1 { first + 24 * 60 - last } else { u32::MAX };
        times.windows(2).filter_map(|pair| Some(pair.get(1)? - pair.first()?)).fold(wrap, u32::min)
    }

    fn date_matches(&self, date: Date, weekday: usize) -> bool {
        if self.months & (1 << date.month) == 0 {
            return false;
        }
        let month_day = self.month_days & (1 << date.day) != 0;
        let week_day = self.week_days & (1 << weekday) != 0;
        if self.month_days_restricted && self.week_days_restricted { month_day || week_day } else { month_day && week_day }
    }

    /// Whether some day in eight years matches.
    fn ever(&self) -> bool {
        (0..CRON_DAYS).any(|day| self.date_matches(civil_from_days(20_000 + day), weekday(20_000 + day)))
    }

    fn next(&self, zone: &dyn Zone, after: i64) -> Option<i64> {
        // What the wall clock showed then. A time more than a jump of the
        // clock before it cannot come after it, nor one more than a jump
        // past the first that does: those are passed over unreckoned.
        const JUMP: i64 = 3 * HOUR;
        let shown_after = after.saturating_add(zone.offset(after));
        let first = shown_after.div_euclid(DAY) - 1;
        for day in first..first + CRON_DAYS {
            let date = civil_from_days(day);
            if !self.date_matches(date, weekday(day)) {
                continue;
            }
            let mut best: Option<(i64, i64)> = None;
            'day: for hour in (0..24u8).filter(|h| self.hours & (1 << h) != 0) {
                for minute in (0..60u8).filter(|m| self.minutes & (1 << m) != 0) {
                    let clock = Clock { hour, minute };
                    let shown = day * DAY + clock.seconds();
                    if shown < shown_after - JUMP {
                        continue;
                    }
                    if best.is_some_and(|(_, at)| shown > at + JUMP) {
                        break 'day;
                    }
                    let t = instant(zone, day, clock);
                    if t > after && best.is_none_or(|(b, _)| t < b) {
                        best = Some((t, shown));
                    }
                }
            }
            if let Some((t, _)) = best {
                return Some(t);
            }
        }
        None
    }
}

/// One field of a cron line as a set of bits (Orca's `parseCronField`):
/// lists, ranges, steps and names; `N/step` is `N-max/step`; a step may be
/// no larger than the values the field holds.
fn field(text: &str, min: u8, max: u8, names: Option<&[&str]>, what: &str) -> Result<u64, String> {
    let wrong = || format!("The cron line's {what} is not one cron reads.");
    let number = |part: &str| -> Result<u8, String> {
        let lower = part.to_ascii_lowercase();
        if let Some(at) = names.and_then(|names| names.iter().position(|n| *n == lower)) {
            return Ok(at as u8 + if min == 1 { 1 } else { 0 });
        }
        if part.is_empty() || part.len() > 2 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return Err(wrong());
        }
        part.parse::<u8>().map_err(|_| wrong())
    };
    let mut bits = 0u64;
    for term in text.split(',') {
        let term = term.trim();
        let (range, step) = match term.split_once('/') {
            Some((range, step)) => {
                let step: u8 = step.parse().map_err(|_| wrong())?;
                if step == 0 || step > max - min + 1 {
                    return Err(format!("A step in the cron line's {what} is from 1 to {}.", max - min + 1));
                }
                (range, Some(step))
            }
            None => (term, None),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-') {
            (number(a)?, number(b)?)
        } else {
            let start = number(range)?;
            (start, if step.is_some() { max } else { start })
        };
        if start < min || end > max || start > end {
            return Err(wrong());
        }
        let mut value = start;
        while value <= end {
            bits |= 1 << value;
            let Some(next) = value.checked_add(step.unwrap_or(1)) else { break };
            value = next;
        }
    }
    if bits == 0 {
        return Err(wrong());
    }
    Ok(bits)
}

/// The next `count` runs after `after`, in words, for the form.
pub fn next_words(when: &When, zone: &dyn Zone, after: i64, now: i64, count: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut at = after;
    while out.len() < count {
        let Some(next) = when.next(zone, at) else { break };
        let mut line = moment(zone, next, now);
        if let Some(first) = line.get(..1) {
            line = first.to_uppercase() + line.get(1..).unwrap_or_default();
        }
        let _ = write!(line, " ({})", from_now(next, now));
        out.push(line);
        at = next;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A zone at a fixed offset.
    struct Fixed(i64);
    impl Zone for Fixed {
        fn offset(&self, _: i64) -> i64 {
            self.0
        }
    }

    /// Central Europe: UTC+1, and +2 from the last Sunday of March at 01:00
    /// UTC to the last Sunday of October at 01:00 UTC.
    struct Berlin;
    impl Zone for Berlin {
        fn offset(&self, at: i64) -> i64 {
            let year = civil_from_days(at.div_euclid(DAY)).year;
            let last_sunday = |month: u8| {
                let last = days_from_civil(year, month, 31);
                last - (weekday(last) as i64)
            };
            let spring = last_sunday(3) * DAY + HOUR;
            let autumn = last_sunday(10) * DAY + HOUR;
            if at >= spring && at < autumn { 2 * HOUR } else { HOUR }
        }
    }

    fn at(zone: &dyn Zone, y: i64, mo: u8, d: u8, h: u8, mi: u8) -> i64 {
        instant_of(zone, Date { year: y, month: mo, day: d }, Clock { hour: h, minute: mi })
    }

    fn shown(zone: &dyn Zone, t: i64) -> String {
        let w = wall(zone, t);
        format!("{}-{:02}-{:02} {} {}", w.date.year, w.date.month, w.date.day, w.clock.text(), &DAYS[w.weekday][..3])
    }

    #[test]
    fn the_calendar_counts_days_both_ways_alike() {
        for days in [-800_000, -1, 0, 59, 365, 10_957, 20_000, 2_932_896] {
            let date = civil_from_days(days);
            assert_eq!(days_from_civil(date.year, date.month, date.day), days, "{date:?}");
        }
        assert_eq!(civil_from_days(0), Date { year: 1970, month: 1, day: 1 });
        assert_eq!(DAYS[weekday(days_from_civil(2026, 12, 19))], "Saturday");
    }

    #[test]
    fn a_time_the_clock_skips_runs_as_much_later_and_one_it_shows_twice_runs_once() {
        let z = Berlin;
        // 29 March 2026: 02:00 becomes 03:00.
        let gap = at(&z, 2026, 3, 29, 2, 30);
        assert_eq!(shown(&z, gap), "2026-03-29 03:30 Sun");
        // 25 October 2026: 03:00 becomes 02:00; 02:30 comes twice.
        let twice = at(&z, 2026, 10, 25, 2, 30);
        assert_eq!(shown(&z, twice), "2026-10-25 02:30 Sun");
        assert_eq!(z.offset(twice), 2 * HOUR, "the first pass, in summer time");
        let daily = When::Days { days: EVERY_DAY, at: Clock { hour: 2, minute: 30 } };
        let mut runs = Vec::new();
        let mut t = at(&z, 2026, 10, 24, 12, 0);
        for _ in 0..3 {
            t = daily.next(&z, t).unwrap();
            runs.push(shown(&z, t));
        }
        assert_eq!(runs, ["2026-10-25 02:30 Sun", "2026-10-26 02:30 Mon", "2026-10-27 02:30 Tue"]);
        // Every quarter hour through the autumn night: never one instant twice.
        let quarter = When::Cron(Cron::parse("*/15 * * * *").unwrap());
        let mut t = at(&z, 2026, 10, 25, 1, 50);
        let mut seen = Vec::new();
        for _ in 0..12 {
            let next = quarter.next(&z, t).unwrap();
            assert!(next > t);
            seen.push(next);
            t = next;
        }
        let mut sorted = seen.clone();
        sorted.dedup();
        assert_eq!(sorted.len(), seen.len());
        // And through the spring gap, the same.
        let mut t = at(&z, 2026, 3, 29, 1, 40);
        for _ in 0..8 {
            let next = quarter.next(&z, t).unwrap();
            assert!(next > t, "{}", shown(&z, next));
            t = next;
        }
    }

    #[test]
    fn days_and_months_land_where_a_person_expects() {
        let z = Fixed(3 * HOUR);
        let saturday = at(&z, 2026, 12, 19, 10, 0);
        let weekdays = When::Days { days: WEEKDAYS, at: Clock { hour: 9, minute: 0 } };
        assert_eq!(shown(&z, weekdays.next(&z, saturday).unwrap()), "2026-12-21 09:00 Mon");
        // At the very time, the next is the one after.
        let monday = at(&z, 2026, 12, 21, 9, 0);
        assert_eq!(shown(&z, weekdays.next(&z, monday).unwrap()), "2026-12-22 09:00 Tue");
        let monthly = When::Monthly { day: 31, at: Clock { hour: 8, minute: 0 } };
        let mut t = at(&z, 2027, 1, 31, 9, 0);
        let mut runs = Vec::new();
        for _ in 0..3 {
            t = monthly.next(&z, t).unwrap();
            runs.push(shown(&z, t));
        }
        assert_eq!(runs, ["2027-02-28 08:00 Sun", "2027-03-31 08:00 Wed", "2027-04-30 08:00 Fri"]);
        let leap = When::Cron(Cron::parse("0 12 29 2 *").unwrap());
        assert_eq!(shown(&z, leap.next(&z, saturday).unwrap()), "2028-02-29 12:00 Tue");
    }

    #[test]
    fn an_interval_keeps_its_cadence_however_late_it_is_asked() {
        let z = Berlin;
        let from = at(&z, 2026, 3, 28, 23, 0);
        let every = When::Every { minutes: 90, from };
        assert_eq!(every.next(&z, from - 1), Some(from + 90 * MINUTE));
        assert_eq!(every.next(&z, from), Some(from + 90 * MINUTE));
        // Asked late, the next is on the cadence, not counted from the asking.
        assert_eq!(every.next(&z, from + 100 * MINUTE), Some(from + 180 * MINUTE));
        // Elapsed time across the spring jump.
        let night = every.next(&z, from + 3 * HOUR).unwrap();
        assert_eq!(night - from, 4 * HOUR + 30 * MINUTE);
    }

    #[test]
    fn missed_runs_are_counted_never_walked_one_by_one_past_the_most() {
        let z = Fixed(0);
        let from = at(&z, 2026, 12, 1, 0, 0);
        let every = When::Every { minutes: 1, from };
        let week = from + 7 * DAY;
        let missed = every.between(&z, from, week, 500);
        assert_eq!((missed.count, missed.more, missed.last), (500, true, Some(week)));
        let daily = When::Days { days: EVERY_DAY, at: Clock { hour: 9, minute: 0 } };
        let missed = daily.between(&z, from, at(&z, 2026, 12, 4, 10, 0), 500);
        assert_eq!((missed.count, missed.more), (4, false));
        assert_eq!(shown(&z, missed.last.unwrap()), "2026-12-04 09:00 Fri");
        let missed = daily.between(&z, from, at(&z, 2027, 12, 4, 10, 0), 10);
        assert_eq!((missed.count, missed.more), (10, true));
        assert_eq!(shown(&z, missed.last.unwrap()), "2027-12-04 09:00 Sat");
        assert_eq!(daily.between(&z, from, from + HOUR, 10), Missed::default());
    }

    #[test]
    fn cron_lines_read_as_vixie_reads_them() {
        let z = Fixed(0);
        let saturday = at(&z, 2026, 12, 19, 10, 0);
        let both = When::Cron(Cron::parse("0 9 1 * mon").unwrap());
        // Restricted both ways: the 1st or a Monday, whichever comes first.
        assert_eq!(shown(&z, both.next(&z, saturday).unwrap()), "2026-12-21 09:00 Mon");
        let stars = When::Cron(Cron::parse("0 9 */2 * tue").unwrap());
        // `*/2` is not restricted: odd days that are Tuesdays, not either.
        assert_eq!(shown(&z, stars.next(&z, saturday).unwrap()), "2026-12-29 09:00 Tue");
        let open = When::Cron(Cron::parse("30 8/4 * * *").unwrap());
        assert_eq!(shown(&z, open.next(&z, saturday).unwrap()), "2026-12-19 12:30 Sat");
        assert_eq!(Cron::parse("0 9 * * 7").unwrap().week_days, 1, "7 is Sunday");
        assert_eq!(Cron::parse("0 9 * jan-mar sun").unwrap().months, 0b1110);
        for wrong in ["", "* * * *", "60 * * * *", "* 24 * * *", "*/0 * * * *", "*/61 * * * *", "0 0 30 2 *", "a b c d e", "5-1 * * * *"] {
            assert!(Cron::parse(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_when_is_kept_as_a_line_and_read_back_the_same() {
        let z = Fixed(HOUR);
        let now = at(&z, 2026, 12, 19, 10, 0);
        for line in ["daily 09:00", "weekdays 07:05", "weekly mon,wed,fri 18:30", "monthly 31 23:59", "cron 0 9 * * 1-5", "every 30m @1797000000", "every 2h @1797000000", "once @1797000000"] {
            let when = When::parse(&z, line, now).unwrap();
            assert_eq!(when.line(), line);
            assert_eq!(When::parse(&z, &when.line(), now).unwrap(), when);
        }
        let once = When::parse(&z, "once 2026-12-20 09:30", now).unwrap();
        assert_eq!(once, When::Once { at: at(&z, 2026, 12, 20, 9, 30) });
        assert_eq!(When::parse(&z, "every 15m", now).unwrap(), When::Every { minutes: 15, from: now });
        for wrong in ["", "hourly", "every 0m", "every 5 weeks", "daily 25:00", "weekly 09:00", "monthly 32 09:00", "once 2026-02-30 09:00", "once tomorrow"] {
            assert!(When::parse(&z, wrong, now).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_schedule_is_said_in_plain_words() {
        let z = Fixed(0);
        let now = at(&z, 2026, 12, 19, 10, 0);
        let says = |line: &str| When::parse(&z, line, now).unwrap().words(&z, now);
        assert_eq!(says("weekdays 09:00"), "Weekdays at 09:00");
        assert_eq!(says("weekly mon,fri 09:00"), "Mondays and Fridays at 09:00");
        assert_eq!(says("weekly sun,sat 10:00"), "Weekends at 10:00");
        assert_eq!(says("every 90m"), "Every 90 minutes");
        assert_eq!(says("every 2h"), "Every 2 hours");
        assert_eq!(says("monthly 31 08:00"), "Monthly on the 31st at 08:00, or the month's last day");
        assert_eq!(says("once 2026-12-20 09:30"), "Once, tomorrow at 09:30");
        let next = next_words(&When::parse(&z, "daily 09:00", now).unwrap(), &z, now, now, 3);
        assert_eq!(next, ["Tomorrow at 09:00 (in 23 hours)", "On Monday at 09:00 (in 1 day)", "On Tuesday at 09:00 (in 2 days)"]);
        assert_eq!(span(3900), "1 hour 5 minutes");
    }
}
