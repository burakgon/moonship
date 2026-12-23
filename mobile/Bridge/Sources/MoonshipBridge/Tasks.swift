import Foundation

/// A computer's scheduled tasks (0.29), as `projects tasks …` answers them.
/// The computer a task is on keeps it, and says its times in its own clock's
/// words. Each answer is read member by member: what cannot be read is left
/// out, never the whole.

/// Every scheduled task of a computer, as `tasks list` tells them.
public struct ScheduledTasks: Equatable, Sendable {
    public let tasks: [ScheduledTask]
    /// Why the computer runs none now, or why its tasks file is not read:
    /// said before anything else, in its words.
    public let warning: String
    /// Its tasks file is not read: which tasks it has is not known, and the
    /// list is empty for that.
    public let unreadable: Bool

    public init?(_ value: ChatValue) {
        guard value["version"]?.int == 1, let list = value["tasks"]?.array else { return nil }
        tasks = Array(list.prefix(ScheduledTask.most).compactMap(ScheduledTask.init))
        let said = { (key: String) in (value[key]?.string).map { String($0.prefix(600)) }.flatMap { $0.isEmpty ? nil : $0 } }
        let unread = said("unreadable")
        unreadable = unread != nil
        warning = unread ?? (value["clock"]?.bool == false ? said("clockWhy") : nil) ?? ""
    }
}

/// One scheduled task, with its times in words of its computer.
public struct ScheduledTask: Equatable, Sendable, Identifiable {
    /// Who made a task, in the computer's whole words
    /// ("Codex in Terminal 3", "A program in Terminal 3", "A program in a
    /// Terminal"), as its table has them: a computer of before said
    /// "Terminal 3", and none "A program".
    public static func maker(_ by: String) -> String {
        if by.isEmpty { return "A program" }
        return by.hasPrefix("Terminal ") ? "A program in " + by : by
    }

    /// As many as a computer keeps.
    static let most = 200

    public enum Place: Equatable, Sendable {
        /// A new workspace of the project in `folder` each run, from `branch`
        /// ("" for the project's usual one).
        case workspace(folder: String, branch: String)
        /// One conversation, a new message in it each run.
        case conversation(agent: String, id: String, title: String)
    }

    public let id, name, words: String
    public let place: Place
    /// "Weekdays at 09:00".
    public let whenWords: String
    /// How often it runs, in its parts, for what the words cannot say in
    /// the phone's language; nil from a computer that does not tell them.
    public let shape: Shape?
    /// "Tomorrow 09:00 (in 14 hours)", "Off", "No more runs".
    public let nextWords: String
    /// "Mon 09:00"; empty where none comes.
    public let nextShort: String
    public let on, running, notInGit, catchUp: Bool
    /// Who made it, where a program in a Terminal did: "Terminal 3".
    public let by: String
    public let profile, model, effort: String
    /// ask, edits, auto, full or plan.
    public let may: String
    public let check: String
    /// Minutes; 0 for no limit.
    public let limit: Int
    /// skip, queue or stop.
    public let overlap: String
    /// Why its runs cannot start with its profile, in the computer's words.
    public let barred: String
    public let files: Int
    /// What the task was as the computer told it (0.30), which an edit
    /// names: one changed elsewhere since is refused. Empty from a computer
    /// that does not tell it.
    public let edited: String
    /// When it runs next, in seconds since 1970; nil where no run comes.
    public let next: Double?
    public let last: TaskRun?

    init?(_ value: ChatValue) {
        func text(_ key: String, _ most: Int = 400) -> String { String((value[key]?.string ?? "").prefix(most)) }
        guard let id = value["id"]?.string, !id.isEmpty, id.utf8.count <= 64,
            !id.contains(where: { $0.isWhitespace || $0.isNewline }),
            let name = value["name"]?.string, let placed = value["place"], let kind = placed["kind"]?.string
        else { return nil }
        switch kind {
        case "new":
            guard let folder = placed["folder"]?.string, !folder.isEmpty else { return nil }
            place = .workspace(folder: folder, branch: placed["branch"]?.string ?? "")
        case "conversation":
            guard let agent = placed["agent"]?.string, let session = placed["id"]?.string else { return nil }
            place = .conversation(agent: agent, id: session, title: String((placed["title"]?.string ?? "").prefix(200)))
        default: return nil
        }
        self.id = id
        self.name = String(name.prefix(100))
        words = text("words", 64 << 10)
        whenWords = text("whenWords")
        shape = value["shape"].flatMap(Shape.init)
        nextWords = text("nextWords")
        nextShort = text("nextShort", 100)
        on = value["on"]?.bool ?? false
        running = value["running"]?.bool ?? false
        notInGit = value["notInGit"]?.bool ?? false
        catchUp = value["catchUp"]?.bool ?? false
        by = text("by", 200)
        profile = text("profile", 200)
        model = text("model", 200)
        effort = text("effort", 40)
        may = ["ask", "edits", "auto", "full", "plan"].contains(value["may"]?.string ?? "") ? text("may") : "ask"
        check = text("check", 4096)
        limit = max(0, min(value["limit"]?.int ?? 0, 100_000))
        overlap = ["skip", "queue", "stop"].contains(value["overlap"]?.string ?? "") ? text("overlap") : "skip"
        barred = text("barred", 1000)
        files = min((value["files"]?.array ?? []).count, 100)
        edited = (value["edited"]?.string).flatMap { $0.utf8.count <= 64 && $0.allSatisfy(\.isHexDigit) ? $0 : nil } ?? ""
        next = value["next"]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
        last = value["last"].flatMap(TaskRun.init)
    }

    /// One a program made, switched off until a person switches it on.
    public var waits: Bool { !by.isEmpty && !on }

    /// How often a task runs, as its computer tells it apart.
    public struct Shape: Equatable, Sendable {
        /// once, every, daily, weekdays, weekly, monthly or cron.
        public let kind: String
        /// A once's day on its computer's calendar: year, month, day.
        public let date: DateComponents?
        /// Its time of day, "09:30"; empty for every and cron.
        public let at: String
        /// The days of a week it runs on: bit 0 Sunday to bit 6 Saturday.
        public let days: Int
        /// An every's interval as the form writes it, "30m" or "2h"; a
        /// monthly's day, 1 to 31, else 0; a cron's line (0.30).
        public let every: String
        public let day: Int
        public let cron: String

        public init(kind: String, date: DateComponents? = nil, at: String = "", days: Int = 0, every: String = "", day: Int = 0, cron: String = "") {
            self.kind = kind
            self.date = date
            self.at = at
            self.days = days & 0x7f
            self.every = every
            self.day = day
            self.cron = cron
        }

        init?(_ value: ChatValue) {
            guard let kind = value["kind"]?.string, !kind.isEmpty, kind.utf8.count <= 16 else { return nil }
            self.kind = kind
            let at = value["at"]?.string ?? ""
            self.at = Self.clock(at) ? at : ""
            let day = (value["date"]?.string ?? "").split(separator: "-").compactMap { Int($0) }
            date =
                day.count == 3 && (1...9999).contains(day[0]) && (1...12).contains(day[1]) && (1...31).contains(day[2])
                ? DateComponents(year: day[0], month: day[1], day: day[2]) : nil
            days = (value["days"]?.int ?? 0) & 0x7f
            let every = value["every"]?.string ?? ""
            self.every = TaskForm.interval(every) != nil ? every : ""
            self.day = (value["day"]?.int).flatMap { (1...31).contains($0) ? $0 : nil } ?? 0
            let cron = value["cron"]?.string ?? ""
            self.cron = cron.utf8.count <= 200 && !cron.contains(where: \.isNewline) ? cron : ""
        }

        /// A time of day as the computer writes it: "09:30".
        static func clock(_ at: String) -> Bool {
            let clock = at.split(separator: ":").compactMap { Int($0) }
            return at.count == 5 && clock.count == 2 && (0..<24).contains(clock[0]) && (0..<60).contains(clock[1])
        }
    }
}

/// One run of a task, as its history keeps it.
public struct TaskRun: Equatable, Sendable, Identifiable {
    public let id: String
    /// running, asking, done, quiet, failed, stopped, skipped, missed or paused.
    public let end: String
    /// "Tomorrow 09:00", in the computer's words.
    public let when: String
    /// "Done, Nothing to Say", "Waiting for You".
    public let endWords: String
    public let why: String
    /// How long it took, in words; empty where it did not run.
    public let took: String
    /// clock, now (Run Now), late (caught up) or queued (after the last).
    public let how: String
    /// What a conversation had as its words went: its mode and model.
    public let met: String
    /// How many runs one skipped or missed line stands for.
    public let count: Int
    /// The Terminal its chat was in, where it is still on that computer.
    public let terminal: Int
    public let workspace: String
    /// Its words wait in a conversation's queue.
    public let waits: Bool
    /// When it began, ended, and the time of the clock it was for, in
    /// seconds since 1970; 0 where it did not.
    public let began, ended, slot: Double
    /// The conversation it went into: its agent and the agent's own id.
    public let agent, session: String
    /// What its agent said last in it, as it wrote it; empty where it said
    /// nothing, and from a computer that does not keep it.
    public let answer: String
    /// How many files it changed, where its computer counted them.
    public let files: Int

    init?(_ value: ChatValue) {
        guard let id = value["run"]?.string, !id.isEmpty, let end = value["end"]?.string,
            ["running", "asking", "done", "quiet", "failed", "stopped", "skipped", "missed", "paused"].contains(end)
        else { return nil }
        func text(_ key: String, _ most: Int = 400) -> String { String((value[key]?.string ?? "").prefix(most)) }
        self.id = String(id.prefix(64))
        self.end = end
        when = text("when", 100)
        endWords = text("endWords", 100)
        why = text("why", 1000)
        took = text("took", 100)
        how = text("how", 16)
        met = text("met", 200)
        count = max(1, min(value["count"]?.int ?? 1, 1_000_000))
        terminal = max(0, min(value["terminal"]?.int ?? 0, Int(UInt32.max)))
        workspace = text("workspace", 64)
        waits = value["waits"]?.bool ?? false
        func time(_ key: String) -> Double { value[key]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil } ?? 0 }
        began = time("began")
        ended = time("ended")
        slot = time("slot")
        agent = text("agent", 40)
        session = text("session", 200)
        answer = text("answer", 4000).trimmingCharacters(in: .whitespacesAndNewlines)
        files = max(0, min(value["files"]?.int ?? 0, 1_000_000))
    }

    /// A task's runs, newest first, as `tasks history ID` tells them.
    public static func history(_ value: ChatValue) -> [TaskRun]? {
        guard value["version"]?.int == 1, let runs = value["runs"]?.array else { return nil }
        return Array(runs.prefix(500).compactMap(TaskRun.init))
    }

    /// Its agent's plan stopped it, which is no failure: its why says so in
    /// the computer's words ("Its agent reached its 5-hour limit, which is
    /// no failure: Plan used up until 15:00."). Which account it ran with
    /// may stand after it.
    public var byPlan: Bool {
        end == "stopped"
            && (why.hasPrefix("Its agent's plan stopped it, which is no failure.")
                || why.hasPrefix("Its agent reached its ") && why.contains(", which is no failure: "))
    }
}

/// What the conversation a task goes on in has now, as `tasks conversation
/// AGENT ID` tells it: whether a chat holds it open, whether that goes on in
/// the agent's own program, and its mode and model in the chat's words.
public struct TaskConversationNow: Equatable, Sendable {
    public let open, follows, full: Bool
    public let mode, model: String

    public init?(_ value: ChatValue) {
        guard value["version"]?.int == 1 else { return nil }
        open = value["open"]?.bool ?? false
        follows = value["follows"]?.bool ?? false
        full = value["access"]?.string == "full"
        mode = String((value["mode"]?.string ?? "").prefix(100))
        model = String((value["model"]?.string ?? "").prefix(100))
    }
}
