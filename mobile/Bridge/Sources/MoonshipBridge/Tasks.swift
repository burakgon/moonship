import Foundation

/// A computer's scheduled tasks and a project's GitHub issues (0.29), as
/// `projects tasks …` and `projects issues …` answer them. The computer the
/// task or the project is on keeps them, says their times in its own
/// clock's words, and alone talks with GitHub. Each answer is read member
/// by member: what cannot be read is left out, never the whole.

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
    /// Who made a task or drafted an issue, in the computer's whole words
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
    /// no failure: Plan used up until 15:00.").
    public var byPlan: Bool {
        end == "stopped"
            && (why == "Its agent's plan stopped it, which is no failure."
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

/// An issue a program in a Terminal drafted: the person reads it, then
/// sends it or lets it go.
public struct IssueDraft: Equatable, Sendable, Identifiable {
    public let id, root, title, body, by: String

    /// Those of `issues drafts`, oldest first.
    public static func list(_ value: ChatValue) -> [IssueDraft] {
        guard value["version"]?.int == 1 else { return [] }
        return (value["drafts"]?.array ?? []).prefix(100).compactMap { draft in
            guard let id = draft["id"]?.string, !id.isEmpty, id.utf8.count <= 64,
                id.allSatisfy({ $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-" || $0 == "_") }),
                let root = draft["root"]?.string, let title = draft["title"]?.string
            else { return nil }
            return IssueDraft(
                id: id, root: root, title: String(title.prefix(256)), body: String((draft["body"]?.string ?? "").prefix(65_536)),
                by: String((draft["by"]?.string ?? "").prefix(200)))
        }
    }
}

/// A label of a repository, with its colour as six hex digits.
public struct IssueLabel: Equatable, Sendable, Hashable, Identifiable {
    public let name, color: String
    public var id: String { name }

    static func list(_ value: ChatValue?) -> [IssueLabel] {
        (value?.array ?? []).prefix(100).compactMap { label in
            guard let name = label["name"]?.string, !name.isEmpty else { return nil }
            let color = label["color"]?.string ?? ""
            let hex = color.count == 6 && color.allSatisfy(\.isHexDigit) ? color : ""
            return IssueLabel(name: String(name.prefix(100)), color: hex)
        }
    }
}

/// An issue as a list's row shows it, or with its words and comments.
public struct Issue: Equatable, Sendable, Identifiable {
    public struct Comment: Equatable, Sendable, Identifiable {
        public let id: Int
        public let author, body: String
        public let created: Double
        public let pictures: Int
    }

    public let number: Int
    public let title: String
    /// open or closed.
    public let state: String
    /// Why it was closed: completed, not_planned, duplicate; empty.
    public let reason: String
    public let url, author, milestone: String
    public let created, updated: Double
    public let labels: [IssueLabel]
    public let assignees: [String]
    /// A row's count of its comments; a view's of those not shown.
    public let commentCount: Int
    public let body: String
    public let pictures: Int
    /// The addresses of its words' pictures, on GitHub's hosts alone: they
    /// go with a workspace started from it.
    public let pictureAddresses: [String]
    public let comments: [Comment]
    /// All its comments, those that did not come with it too.
    public var said: Int { commentCount + comments.count }
    public var id: Int { number }
    public var open: Bool { state == "open" }
    public var page: URL? { url.hasPrefix("https://") ? URL(string: url) : nil }

    init?(_ value: ChatValue) {
        guard let number = value["number"]?.int, number > 0, let title = value["title"]?.string else { return nil }
        func text(_ key: String, _ most: Int = 400) -> String { String((value[key]?.string ?? "").prefix(most)) }
        self.number = number
        self.title = String(title.prefix(256))
        state = value["state"]?.string == "closed" ? "closed" : "open"
        reason = text("reason", 40)
        url = text("url", 2000)
        author = text("author", 100)
        milestone = text("milestone", 200)
        created = max(0, value["created"]?.number ?? 0)
        updated = max(0, value["updated"]?.number ?? 0)
        labels = IssueLabel.list(value["labels"])
        assignees = Array((value["assignees"]?.strings ?? []).prefix(20).map { String($0.prefix(100)) })
        body = text("body", 65_536)
        pictures = min((value["pictures"]?.array ?? []).count, 100)
        pictureAddresses = Array(
            (value["pictures"]?.array ?? []).compactMap(\.string).filter(Self.pictureHost).reduce(into: [String]()) {
                if !$0.contains($1) { $0.append($1) }
            }.prefix(24))
        if let list = value["comments"]?.array {
            comments = list.prefix(40).enumerated().map { at, comment in
                Comment(
                    id: at, author: String((comment["author"]?.string ?? "").prefix(100)),
                    body: String((comment["body"]?.string ?? "").prefix(65_536)), created: max(0, comment["created"]?.number ?? 0),
                    pictures: min((comment["pictures"]?.array ?? []).count, 100))
            }
            commentCount = max(0, min(value["earlier"]?.int ?? 0, 1_000_000))
        } else {
            comments = []
            commentCount = max(0, min(value["comments"]?.int ?? 0, 1_000_000))
        }
    }

    /// Whether an address is one of GitHub's for pictures, as the window's
    /// `picture_host`: nothing is fetched from anywhere else. Its host as a
    /// reader of addresses finds it too, so that no two readings differ.
    public static func pictureHost(_ address: String) -> Bool {
        guard address.hasPrefix("https://"), address.utf8.count <= 4096,
            address.unicodeScalars.allSatisfy({ $0.isASCII && $0.value > 0x20 && $0.value < 0x7F && $0 != "\\" })
        else { return false }
        let rest = address.dropFirst(8)
        let host = String(rest.prefix { !"/?#".contains($0) })
        guard !host.contains("@"), !host.contains(":"), URL(string: address)?.host() == host else { return false }
        return [
            "private-user-images.githubusercontent.com", "user-images.githubusercontent.com", "camo.githubusercontent.com",
            "raw.githubusercontent.com", "objects.githubusercontent.com",
        ].contains(host) || rest.hasPrefix("github.com/user-attachments/") || host == "github.com" && rest.contains("/assets/")
    }

    /// The words a workspace started from it begins with, as the window's:
    /// its title first, which names the workspace and its branch, then its
    /// words, its address, and the line that closes it once merged.
    public var firstWords: String {
        var words = "Issue #\(number): \(title)\n\n"
        let body = body.trimmingCharacters(in: .whitespacesAndNewlines)
        if !body.isEmpty { words += body + "\n\n" }
        return words + url + "\n\nCloses #\(number)"
    }
}

/// The issues a filter found, a page of them or several, and what the
/// filters offer.
public struct IssueListing: Equatable, Sendable {
    public let repo, viewer: String
    public private(set) var count: Int
    public private(set) var issues: [Issue]
    public let labels: [IssueLabel]
    public let milestones: [String]
    /// Where the page after these begins, for `--after`; nil at the end, and
    /// from a computer that gives one page alone.
    public private(set) var cursor: String?

    public init?(_ value: ChatValue) {
        guard value["version"]?.int == 1, let list = value["issues"]?.array else { return nil }
        repo = String((value["repo"]?.string ?? "").prefix(200))
        viewer = String((value["viewer"]?.string ?? "").prefix(100))
        let issues = Array(list.prefix(100).compactMap(Issue.init))
        self.issues = issues
        count = max(issues.count, min(value["count"]?.int ?? 0, 10_000_000))
        labels = IssueLabel.list(value["labels"])
        milestones = Array((value["milestones"]?.strings ?? []).prefix(100).map { String($0.prefix(200)) })
        let cursor = value["cursor"]?.string ?? ""
        self.cursor = cursor.isEmpty || cursor.utf8.count > 200 ? nil : cursor
    }

    /// The page asked for after these. One made meanwhile moves the others
    /// down, so that some come again: each is listed once.
    public mutating func add(_ page: IssueListing) {
        let known = Set(issues.map(\.number))
        issues += page.issues.filter { !known.contains($0.number) }
        count = max(issues.count, page.count)
        cursor = page.cursor == cursor ? nil : page.cursor
    }

    /// Its first page read anew, over the pages read before: what stood
    /// after it stays, until the person asks for all of it again.
    public mutating func keep(after old: IssueListing) {
        guard cursor != nil, let last = issues.last?.number,
            let at = old.issues.firstIndex(where: { $0.number == last }), at + 1 < old.issues.count
        else { return }
        let known = Set(issues.map(\.number))
        issues += old.issues[(at + 1)...].filter { !known.contains($0.number) }
        count = max(issues.count, count)
        cursor = old.cursor
    }

    /// An issue read anew, in its row; one that has none goes on top.
    public mutating func put(_ issue: Issue) {
        if let at = issues.firstIndex(where: { $0.number == issue.number }) {
            issues[at] = issue
        } else {
            issues.insert(issue, at: 0)
            count += 1
        }
    }

    /// One the filter no longer finds.
    public mutating func drop(_ number: Int) {
        guard let at = issues.firstIndex(where: { $0.number == number }) else { return }
        issues.remove(at: at)
        count = max(issues.count, count - 1)
    }
}

/// One issue read whole, with the labels its repository has.
public struct IssueView: Equatable, Sendable {
    public let repo, viewer: String
    public let issue: Issue
    public let labels: [IssueLabel]

    public init?(_ value: ChatValue) {
        guard value["version"]?.int == 1, let issue = value["issue"].flatMap(Issue.init) else { return nil }
        repo = String((value["repo"]?.string ?? "").prefix(200))
        viewer = String((value["viewer"]?.string ?? "").prefix(100))
        self.issue = issue
        labels = IssueLabel.list(value["labels"])
    }
}

/// The number of the issue a workspace works on, as its name or branch
/// tells it (`issues::of_workspace`): its branch ends `issue-41-…`, its name
/// begins `Issue #41: …`.
public enum IssueOfWorkspace {
    public static func number(name: String, branch: String) -> Int? {
        func leading(_ text: Substring) -> Int? {
            Int(text.prefix(while: \.isASCII).prefix(while: \.isNumber)).flatMap { $0 >= 1 ? $0 : nil }
        }
        let last = branch.split(separator: "/").last.map(Substring.init) ?? Substring(branch)
        if last.hasPrefix("issue-"), let n = leading(last.dropFirst(6)) { return n }
        if name.hasPrefix("Issue #"), let n = leading(Substring(name).dropFirst(7)) { return n }
        return nil
    }
}
