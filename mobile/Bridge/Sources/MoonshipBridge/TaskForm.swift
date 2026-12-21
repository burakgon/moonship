import Foundation

/// The form of a scheduled task as a phone fills it in (0.30), and the
/// words `tasks add` and `tasks edit` take from it: the window's form, in
/// its parts. A new task says all of it; an edit says only what changed,
/// after what the phone saw, so that a change made elsewhere meanwhile is
/// not written over. A phone names no file of the computer: a new task has
/// none, and an edit keeps those it has.
public struct TaskForm: Equatable, Sendable, Codable {
    /// How often it runs, as the window's menu offers it.
    public enum Kind: String, CaseIterable, Sendable, Codable {
        case once, every, daily, weekdays, weekly, monthly, cron
    }

    /// An interval's unit.
    public enum Unit: String, CaseIterable, Sendable, Codable {
        case minutes = "m"
        case hours = "h"
    }

    /// The conversation a task adds its message to each run.
    public struct Talk: Equatable, Sendable, Hashable, Codable {
        public let agent, id, title: String
        public init(agent: String, id: String, title: String) {
            self.agent = agent
            self.id = id
            self.title = title
        }
        /// The same conversation, whatever its title is now.
        func same(_ other: Talk?) -> Bool { other.map { $0.agent == agent && $0.id == id } ?? false }
    }

    public var name = ""
    public var words = ""
    public var kind = Kind.weekdays
    /// A once's day on the computer's calendar, "2026-12-20".
    public var date: String
    /// The time of day, "09:00".
    public var at = "09:00"
    /// An interval: how many, of which unit.
    public var every = 1
    public var unit = Unit.hours
    /// The days of a week: bit 0 Sunday to bit 6 Saturday; Monday to
    /// Friday at first, as the window's.
    public var days = 0b011_1110
    /// A monthly's day, 1 to 31.
    public var day = 1
    public var cron = "0 9 * * 1-5"
    /// It adds a message to one conversation each run; else a new
    /// workspace of `project` each run (its folder itself where that is
    /// not in Git).
    public var inConversation = false
    /// The project's main folder, and the branch its workspaces start from
    /// ("" for the usual one).
    public var project: String
    public var branch = ""
    /// The profile that starts as a chat, with its model and effort; ""
    /// for the profile's own.
    public var profile = "claude"
    public var model = ""
    public var effort = ""
    public var talk: Talk?
    /// What the agent may do unattended: plan, ask, edits, auto or full.
    public var may = "ask"
    public var check = ""
    /// Minutes; 0 for none.
    public var limit = 30
    /// skip, queue or stop.
    public var overlap = "skip"
    public var catchUp = false

    /// The time limits the window offers, in minutes.
    public static let limits = [0, 10, 30, 60, 120, 240, 480, 1440]
    /// What a task's words may hold, in bytes (`projects::TASK_LIMIT`).
    public static let wordsMost = 16 << 10
    /// What the agent may do, from the least to the most.
    public static let mays = ["plan", "ask", "edits", "auto", "full"]
    public static let overlaps = ["skip", "queue", "stop"]

    /// A new task as the window's form begins it: weekdays at 09:00, in a
    /// new workspace of the first project, its agent asking first.
    public init(today: String, project: String) {
        date = today
        self.project = project
    }

    /// The form of a task as its computer told it.
    public init(_ task: ScheduledTask, today: String) {
        date = today
        project = ""
        name = task.name
        words = task.words
        switch task.place {
        case .workspace(let folder, let branch):
            project = folder
            self.branch = branch
        case .conversation(let agent, let id, let title):
            inConversation = true
            talk = Talk(agent: agent, id: id, title: title)
        }
        profile = task.profile.isEmpty ? "claude" : task.profile
        model = task.model
        effort = task.model.isEmpty ? "" : task.effort
        may = Self.mays.contains(task.may) ? task.may : "ask"
        check = task.check
        limit = task.limit
        overlap = Self.overlaps.contains(task.overlap) ? task.overlap : "skip"
        catchUp = task.catchUp
        guard let shape = task.shape else {
            kind = .daily
            return
        }
        kind = Kind(rawValue: shape.kind) ?? .daily
        if !shape.at.isEmpty { at = shape.at }
        if let date = shape.date, let year = date.year, let month = date.month, let day = date.day {
            self.date = Self.day(year: year, month: month, day: day)
        }
        if let interval = Self.interval(shape.every) {
            every = interval.0
            unit = interval.1
        }
        if kind == .weekly, shape.days != 0 { days = shape.days }
        if shape.day != 0 { day = shape.day }
        if !shape.cron.isEmpty { cron = shape.cron }
    }

    /// "2026-12-20".
    public static func day(year: Int, month: Int, day: Int) -> String {
        String(format: "%04d-%02d-%02d", year, month, day)
    }

    /// An interval as the computer writes it, "30m" or "2h": how many, of
    /// which unit.
    public static func interval(_ text: String) -> (Int, Unit)? {
        guard let last = text.last, let unit = Unit(rawValue: String(last)), text.count >= 2, text.count <= 7,
            let count = Int(text.dropLast()), count > 0
        else { return nil }
        return (count, unit)
    }

    /// The line `--when` takes, as the window writes it, and the computer
    /// after it: whole hours in hours, so that the same schedule is the same
    /// line.
    public var line: String {
        switch kind {
        case .once: "once \(date) \(at)"
        case .every where unit == .minutes && every > 0 && every % 60 == 0: "every \(every / 60)h"
        case .every: "every \(every)\(unit.rawValue)"
        case .daily: "daily \(at)"
        case .weekdays: "weekdays \(at)"
        case .weekly:
            "weekly \((0..<7).filter { days & (1 << $0) != 0 }.map { Self.dayWords[$0] }.joined(separator: ",")) \(at)"
        case .monthly: "monthly \(day) \(at)"
        case .cron: "cron \(cron.trimmingCharacters(in: .whitespacesAndNewlines))"
        }
    }

    private static let dayWords = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"]

    /// The words fit what a task holds.
    public var wordsFit: Bool { words.utf8.count <= Self.wordsMost }

    /// Its name as the computer keeps it: without the space around it, and
    /// no longer than that holds.
    public var kept: String {
        String(String.UnicodeScalarView(name.trimmingCharacters(in: .whitespacesAndNewlines).unicodeScalars.prefix(100)))
    }

    /// `tasks add`: all of it, as the window's form sends it, with no file.
    public var add: [String] {
        var args = ["tasks", "add", kept, "--words", words, "--when", line]
        if inConversation, let talk {
            args += ["--conversation", talk.agent, talk.id]
        } else {
            args += ["--project", project, "--branch", branch.trimmingCharacters(in: .whitespaces)]
            args += ["--profile", profile, "--model", model, "--effort", model.isEmpty ? "" : effort, "--may", may]
        }
        args += ["--limit", String(limit), "--overlap", overlap]
        let check = self.check.trimmingCharacters(in: .whitespacesAndNewlines)
        args += check.isEmpty ? ["--no-check"] : ["--check", check]
        args.append(catchUp ? "--catch-up" : "--no-catch-up")
        return args
    }

    /// What `tasks edit` is told of the task `id` the form was opened on as
    /// `base`, seen as `seen`: that first, then only what changed. Its
    /// files stay as they are.
    public func edit(_ id: String, seen: String, from base: TaskForm) -> [String] {
        var args = ["tasks", "edit", id]
        if !seen.isEmpty { args += ["--edited", seen] }
        return args + changes(from: base)
    }

    /// What changed since `base`, as the options of `tasks edit`.
    public func changes(from base: TaskForm) -> [String] {
        var args = [String]()
        if kept != base.kept { args += ["--name", kept] }
        if words != base.words { args += ["--words", words] }
        // An interval sent again counts from now: only one that changed.
        if line != base.line { args += ["--when", line] }
        if inConversation {
            // A task in a conversation runs with what that conversation has:
            // nothing of a profile goes with it.
            if let talk, !base.inConversation || !talk.same(base.talk) {
                args += ["--conversation", talk.agent, talk.id]
            }
        } else {
            let moved = base.inConversation
            if moved || project != base.project { args += ["--project", project] }
            // A conversation's task had no branch; one moved keeps its own.
            let branch = self.branch.trimmingCharacters(in: .whitespaces)
            if branch != (moved ? "" : base.branch.trimmingCharacters(in: .whitespaces)) { args += ["--branch", branch] }
            if profile != base.profile { args += ["--profile", profile] }
            if model != base.model { args += ["--model", model] }
            let effort = model.isEmpty ? "" : self.effort
            if effort != (base.model.isEmpty ? "" : base.effort) { args += ["--effort", effort] }
            if may != base.may { args += ["--may", may] }
        }
        if limit != base.limit { args += ["--limit", String(limit)] }
        if overlap != base.overlap { args += ["--overlap", overlap] }
        let check = self.check.trimmingCharacters(in: .whitespacesAndNewlines)
        if check != base.check.trimmingCharacters(in: .whitespacesAndNewlines) {
            args += check.isEmpty ? ["--no-check"] : ["--check", check]
        }
        if catchUp != base.catchUp { args.append(catchUp ? "--catch-up" : "--no-catch-up") }
        return args
    }

    /// The form of the task as it is now, `fresh`, with what was changed
    /// here since `base` kept: a change made elsewhere shows, and what the
    /// person typed stays.
    public func rebased(from base: TaskForm, onto fresh: TaskForm) -> TaskForm {
        var out = fresh
        func keep<Value: Equatable>(_ part: WritableKeyPath<TaskForm, Value>) {
            if self[keyPath: part] != base[keyPath: part] { out[keyPath: part] = self[keyPath: part] }
        }
        keep(\.name)
        keep(\.words)
        keep(\.kind)
        keep(\.date)
        keep(\.at)
        keep(\.every)
        keep(\.unit)
        keep(\.days)
        keep(\.day)
        keep(\.cron)
        keep(\.inConversation)
        keep(\.project)
        keep(\.branch)
        keep(\.profile)
        keep(\.model)
        keep(\.effort)
        keep(\.talk)
        keep(\.may)
        keep(\.check)
        keep(\.limit)
        keep(\.overlap)
        keep(\.catchUp)
        return out
    }
}

/// What `tasks when LINE` answers: the schedule in the computer's words,
/// its line as the computer writes it, and its next three runs, each as
/// "Tomorrow at 09:00 (in 14 hours)".
public struct TaskSchedule: Equatable, Sendable {
    public let words, line: String
    public let next: [String]

    public init?(_ value: ChatValue) {
        guard value["version"]?.int == 1 else { return nil }
        words = String((value["words"]?.string ?? "").prefix(300))
        line = String((value["line"]?.string ?? "").prefix(300))
        next = (value["next"]?.array ?? []).prefix(3).compactMap { $0.string.map { String($0.prefix(200)) } }
    }

    /// A run as the computer says it, read back on its calendar: when it
    /// is, in seconds since 1970, and how far that is from now as it was
    /// said ("in 14 hours": 14 and `.hour`; "in a moment": 0). Nil for
    /// words of another form, which are shown as they came.
    public static func moment(_ words: String, now: Double, zone: Int) -> (at: Double, away: Int, unit: Calendar.Component?)? {
        guard words.hasSuffix(")"), let open = words.range(of: " (", options: .backwards),
            let at = clock(String(words[..<open.lowerBound]), now: now, zone: zone)
        else { return nil }
        let tail = String(words[open.upperBound...].dropLast())
        if tail == "in a moment" || tail == "just now" { return (at, 0, nil) }
        let parts = tail.split(separator: " ").map(String.init)
        let units: [String: Calendar.Component] = [
            "minute": .minute, "minutes": .minute, "hour": .hour, "hours": .hour, "day": .day, "days": .day,
        ]
        if parts.count == 3, parts[0] == "in", let count = Int(parts[1]), let unit = units[parts[2]] {
            return (at, count, unit)
        }
        if parts.count == 3, parts[2] == "ago", let count = Int(parts[0]), let unit = units[parts[1]] {
            return (at, -count, unit)
        }
        return nil
    }

    /// A time alone as the computer says it, "Tomorrow at 09:00", "On Monday
    /// 21 December at 09:00", read back on its calendar: what its clock
    /// shows then, whatever change of the clock lies between.
    public static func clock(_ words: String, now: Double, zone: Int) -> Double? {
        guard let split = words.range(of: " at ", options: .backwards) else { return nil }
        let clock = words[split.upperBound...].split(separator: ":").compactMap { Int($0) }
        guard words[split.upperBound...].count == 5, clock.count == 2, (0..<24).contains(clock[0]), (0..<60).contains(clock[1])
        else { return nil }
        var calendar = Calendar(identifier: .gregorian)
        guard let place = TimeZone(secondsFromGMT: zone) else { return nil }
        calendar.timeZone = place
        let today = calendar.startOfDay(for: Date(timeIntervalSince1970: now))
        let day = words[..<split.lowerBound].split(separator: " ").map(String.init)
        var date: Date?
        switch day.first ?? "" {
        case "Today": date = day.count == 1 ? today : nil
        case "Tomorrow": date = day.count == 1 ? calendar.date(byAdding: .day, value: 1, to: today) : nil
        case "Yesterday": date = day.count == 1 ? calendar.date(byAdding: .day, value: -1, to: today) : nil
        case "On":
            let weekdays = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"]
            let months = [
                "January", "February", "March", "April", "May", "June", "July", "August", "September", "October",
                "November", "December",
            ]
            if day.count == 2, let weekday = weekdays.firstIndex(of: day[1]) {
                // From two to six days ahead.
                date = (2...6).lazy.compactMap { calendar.date(byAdding: .day, value: $0, to: today) }
                    .first { calendar.component(.weekday, from: $0) == weekday + 1 }
            } else if day.count == 4, weekdays.contains(day[1]), let number = Int(day[2]),
                let month = months.firstIndex(of: day[3])
            {
                let year = calendar.component(.year, from: today)
                date = calendar.date(from: DateComponents(year: year, month: month + 1, day: number))
            } else if day.count == 4, let number = Int(day[1]), let month = months.firstIndex(of: day[2]),
                let year = Int(day[3])
            {
                date = calendar.date(from: DateComponents(year: year, month: month + 1, day: number))
            }
        default: date = nil
        }
        return date.flatMap { calendar.date(bySettingHour: clock[0], minute: clock[1], second: 0, of: $0) }?.timeIntervalSince1970
    }
}
