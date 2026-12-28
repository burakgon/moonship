import MoonshipBridge
import SwiftUI

/// A computer's scheduled tasks as it told them last, and what was asked of
/// it since: each task's switch, its runs and the order it is on, so that
/// one's never stands for another's.
@MainActor @Observable
final class TaskBook {
    /// Asks the computer `projects WORDS…`, as `Computer.projectAnswer`.
    typealias Ask = ([String]) async -> Result<ChatValue, Refusal>

    enum State: Equatable {
        case asking
        case ready(ScheduledTasks)
        /// It was never read; why, in the phone's words.
        case failed(Refusal)
    }

    private(set) var state = State.asking
    /// The last read did not come, and the list is of the one before.
    private(set) var stale = false
    /// The computer's clock: its time and its offset from UTC, in seconds.
    private(set) var now: Double = 0
    private(set) var zone = 0
    /// When that time was told, on this phone's clock.
    @ObservationIgnored private var toldAt = Date.now
    /// The computer is of before scheduled tasks.
    private(set) var older = false
    private(set) var runs = [String: [TaskRun]]()
    /// The tasks whose runs were asked for and did not come.
    private(set) var untold = Set<String>()
    /// The order each task is on, while it goes: "run", "stop".
    private(set) var orders = [String: String]()
    /// The switches as the person set them, until the computer's list says
    /// so too.
    private(set) var wishes = [String: Bool]()
    @ObservationIgnored private var switching = Set<String>()
    @ObservationIgnored private var asked = 0
    @ObservationIgnored private var landed = 0
    /// The same of each task's runs.
    @ObservationIgnored private var landedRuns = [String: Int]()

    var tasks: [ScheduledTask] { if case .ready(let book) = state { book.tasks } else { [] } }
    var warning: String { if case .ready(let book) = state { book.warning } else { "" } }
    /// That there are none is not known: its computer could not read them.
    var unreadable: Bool { if case .ready(let book) = state { book.unreadable } else { false } }
    func task(_ id: String) -> ScheduledTask? { tasks.first { $0.id == id } }

    /// How its switch stands: as the person set it, before the computer
    /// has said so.
    func isOn(_ task: ScheduledTask) -> Bool { wishes[task.id] ?? task.on }

    @discardableResult
    func read(_ host: Computer) async -> Bool { await read { await host.projectAnswer($0) } }

    @discardableResult
    func read(_ ask: Ask) async -> Bool {
        asked += 1
        let stamp = asked
        let answer = await ask(["tasks", "list"])
        // The answer to a read asked before one that has come is old news.
        guard stamp > landed, !Task.isCancelled else { return false }
        landed = stamp
        switch answer {
        case .success(let answer):
            guard let book = ScheduledTasks(answer) else {
                stale = true
                if case .ready = state {
                } else {
                    state = .failed(Refusal(String(localized: "Its answer could not be read.")))
                }
                return false
            }
            now = answer["now"]?.number ?? Date.now.timeIntervalSince1970
            toldAt = .now
            zone = max(-86_400, min(answer["zone"]?.int ?? TimeZone.current.secondsFromGMT(), 86_400))
            older = false
            stale = false
            state = .ready(book)
            return true
        case .failure(let why):
            // A list read before stays through a read that did not come.
            stale = true
            if case .ready = state { return false }
            older = TaskWords.older(why.words)
            state = .failed(Refusal(TaskWords.refusal(why.words), unanswered: why.unanswered))
            return false
        }
    }

    /// The computer's time now, as far as this phone can tell it.
    var clock: Double { now > 0 ? now + Date.now.timeIntervalSince(toldAt) : Date.now.timeIntervalSince1970 }

    /// "2026-12-20": the computer's day today.
    var today: String { day(Date(timeIntervalSince1970: clock)) }

    /// The computer's day on which a time of day comes next: today while it
    /// is still ahead there, else tomorrow.
    func day(ofNext time: String) -> String {
        let (now, parts) = (Date(timeIntervalSince1970: clock), time.split(separator: ":").compactMap { Int($0) })
        guard parts.count == 2 else { return today }
        let then = DateComponents(hour: parts[0], minute: parts[1], second: 0)
        return day(TaskTime.calendar(zone).nextDate(after: now, matching: then, matchingPolicy: .nextTime) ?? now)
    }

    private func day(_ date: Date) -> String {
        let day = TaskTime.calendar(zone).dateComponents([.year, .month, .day], from: date)
        return TaskForm.day(year: day.year ?? 2026, month: day.month ?? 1, day: day.day ?? 1)
    }

    func history(_ id: String, on host: Computer) async {
        await history(id, { await host.projectAnswer($0) }, here: { host.canInteract })
    }

    /// `here`: its computer can be asked. An answer that was lost with the
    /// connection is asked for again over the next one.
    func history(_ id: String, _ ask: Ask, here: () -> Bool = { true }) async {
        asked += 1
        let stamp = asked
        untold.remove(id)
        let answer = await ask(["tasks", "history", id])
        guard stamp > landedRuns[id] ?? 0 else { return }
        guard case .success(let told) = answer, let list = TaskRun.history(told) else {
            // Of a page that closed, nothing is said.
            if here() && !Task.isCancelled { untold.insert(id) }
            return
        }
        landedRuns[id] = stamp
        untold.remove(id)
        runs[id] = list
    }

    /// The runs of a task as far as they are known, newest first. One that
    /// only the list tells began since they came.
    func runs(of task: ScheduledTask) -> [TaskRun] {
        guard let all = runs[task.id] else { return task.last.map { [$0] } ?? [] }
        guard let last = task.last, landed > landedRuns[task.id] ?? 0 else { return all }
        return [last] + all.filter { $0.id != last.id }
    }

    /// Switches a task on or off. The switch stands as it was pressed last,
    /// however fast: a press while the computer is told of the one before
    /// goes after it. The computer's words where it refused; then the switch
    /// goes back.
    func turn(_ id: String, _ on: Bool, _ ask: Ask) async -> Refusal? {
        wishes[id] = on
        guard switching.insert(id).inserted else { return nil }
        defer { switching.remove(id) }
        while let wish = wishes[id] {
            let answer = await ask(["tasks", wish ? "resume" : "pause", id])
            if case .failure(let why) = answer {
                await read(ask)
                // Pressed again meanwhile: that is what the person wants now.
                if wishes[id] != wish { continue }
                wishes[id] = nil
                // Its answer was lost, not the press.
                return task(id)?.on == wish ? nil : why
            }
            if wishes[id] == wish {
                await read(ask)
                if wishes[id] == wish { wishes[id] = nil }
            }
        }
        return nil
    }

    /// run, stop, duplicate or remove; nil where the task is on one already.
    /// `taken` is called as soon as the computer took it. A run it was told
    /// to begin shows a moment after: the order stands until it does.
    func act(
        _ verb: String, _ id: String, _ ask: Ask, pauses: [Duration] = [.seconds(1), .seconds(2), .seconds(4)],
        taken: () -> Void = {}
    ) async -> Result<ChatValue, Refusal>? {
        guard orders[id] == nil else { return nil }
        orders[id] = verb
        defer { orders[id] = nil }
        let last = runs[id]?.first?.id ?? task(id)?.last?.id
        let answer = await ask(["tasks", verb, id])
        if case .success = answer { taken() }
        await read(ask)
        guard verb != "remove" else { return answer }
        await history(id, ask)
        guard verb == "run", case .success = answer else { return answer }
        for pause in pauses where task(id)?.running == false && runs[id]?.first?.id == last {
            try? await Task.sleep(for: pause)
            await read(ask)
            await history(id, ask)
        }
        return answer
    }
}

/// The phone's own words of a task, from what its computer told.
enum TaskWords {
    /// What a computer said where it did not do what was asked; one of
    /// before 0.29 knows no tasks.
    static func refusal(_ words: String) -> String {
        if older(words) {
            return String(localized: "Update Moonship on that computer to use Scheduled Tasks there.")
        }
        if words == "This computer's Moonship is still an earlier version: restart it to use scheduled tasks." {
            return String(
                localized: "This computer’s Moonship is still an earlier version: restart it to use scheduled tasks.")
        }
        return ChatWords.sentences(words)
    }

    /// What a computer of before scheduled tasks answers them.
    static func older(_ words: String) -> Bool {
        words == "Unknown Projects command."
            || words == "Update Moonship on that computer to use Scheduled Tasks there."
    }

    static func end(_ end: String) -> String {
        switch end {
        case "running": String(localized: "Running")
        case "asking": String(localized: "Waiting for you")
        case "done": String(localized: "Done")
        case "quiet": String(localized: "Done, nothing to say")
        case "failed": String(localized: "Failed")
        case "stopped": String(localized: "Stopped")
        case "skipped": String(localized: "Skipped")
        case "missed": String(localized: "Missed")
        case "paused": String(localized: "Paused")
        default: ""
        }
    }

    /// How a run ended, as the one sign of a row: one that was stopped or
    /// missed did not fail, one that switched its task off did, and one left
    /// out has none.
    static func sign(_ end: String) -> StatusGlyph.State {
        switch end {
        case "running": .working
        case "asking": .question
        case "done", "quiet": .done
        case "failed", "paused": .failed
        case "stopped", "missed": .limit
        default: .idle
        }
    }

    /// The sign of a task: its run where one goes or waits, else how its
    /// last one ended.
    static func sign(_ task: ScheduledTask) -> StatusGlyph.State {
        if task.asks { return .question }
        return task.running ? .working : task.last.map { sign($0.end) } ?? .idle
    }

    /// The line under a task's name in the list: when it runs, or that it
    /// runs now, or that it waits for an answer; then whose it is.
    static func second(_ task: ScheduledTask, on: Bool, of whose: String, now: Double, zone: Int) -> String {
        [stands(task, on: on, now: now, zone: zone), whose].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// How a task stands: what it does now, else when it runs.
    static func stands(_ task: ScheduledTask, on: Bool, now: Double, zone: Int) -> String {
        if task.asks { return String(localized: "Waiting for you") }
        if task.running { return String(localized: "Running now") }
        if on && task.next == nil && task.on { return String(localized: "No more runs") }
        return when(task, now: now, zone: zone)
    }

    /// What its runs work in, by name: its project, or its conversation.
    @MainActor static func whose(_ task: ScheduledTask, on host: Computer) -> String {
        switch task.place {
        case .conversation(_, _, let title): title.isEmpty ? String(localized: "a conversation") : title
        case .workspace(let folder, _):
            host.projects.groups.first { $0.primary?.root == folder }.map { host.projects.projectName($0) }
                ?? (folder as NSString).lastPathComponent
        }
    }

    /// One a program or an agent in a Terminal made waits for the person's
    /// switch before it runs at all.
    static func added(by: String) -> String {
        ScheduledTask.maker(by).lowercased().hasPrefix("a program")
            ? String(localized: "Added by a program; switch it on to let it run")
            : String(localized: "Added by an agent; switch it on to let it run")
    }

    /// "No Limit", "30 Minutes", "1 Hour", "8 Hours".
    static func limit(_ minutes: Int) -> String {
        if minutes == 0 { return String(localized: "No Limit") }
        if minutes == 60 { return String(localized: "1 Hour") }
        if minutes % 60 == 0 { return String(localized: "\(minutes / 60) Hours") }
        return String(localized: "\(minutes) Minutes")
    }

    /// What becomes of a run whose time comes while the last one still goes.
    static func overlap(_ way: String) -> (title: String, about: String) {
        switch way {
        case "queue":
            (
                String(localized: "Run It After"),
                String(localized: "One run waits and starts when the last one ends; never more than one.")
            )
        case "stop":
            (
                String(localized: "Stop the Last Run"),
                String(localized: "The last run’s turn is stopped, and the new one starts.")
            )
        default:
            (String(localized: "Skip This Run"), String(localized: "The new run is left out, and its history says so."))
        }
    }

    /// Why a run ended as it did. One its agent's plan stopped names the
    /// limit and the plan's line, each said on its own, as Android says it:
    /// "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."
    static func why(_ run: TaskRun, words: ChatWords = .shared, bundle: Bundle = .main) -> String {
        let reached = "Its agent reached its "
        let failure = ", which is no failure: "
        guard run.why.hasPrefix(reached), run.why.hasSuffix("."), let split = run.why.range(of: failure),
            split.lowerBound > run.why.index(run.why.startIndex, offsetBy: reached.count)
        else { return words.sentences(run.why) }
        let limit = String(run.why[run.why.index(run.why.startIndex, offsetBy: reached.count)..<split.lowerBound])
        let line = String(run.why[split.upperBound...].dropLast())
        guard !line.isEmpty else { return words.sentences(run.why) }
        return String(
            localized: "Its agent reached its \(words.local(limit)), which is no failure: \(words.local(line)).",
            bundle: bundle)
    }

    /// How often a task runs: as its computer says it where the table has its
    /// words; two days or more of a week, and a once on a day that is no
    /// weekday near, from its parts, as Android words them.
    static func when(
        _ task: ScheduledTask, now: Double, zone: Int, words: ChatWords = .shared, bundle: Bundle = .main
    ) -> String {
        when(task.whenWords, shape: task.shape, now: now, zone: zone, words: words, bundle: bundle)
    }

    static func when(
        _ whenWords: String, shape: ScheduledTask.Shape?, now: Double, zone: Int, words: ChatWords = .shared,
        bundle: Bundle = .main
    ) -> String {
        let said = words.local(whenWords)
        guard said == whenWords, let shape, !shape.at.isEmpty else { return said }
        switch shape.kind {
        case "weekly":
            // Monday first, as the window says them.
            let names = [1, 2, 3, 4, 5, 6, 0].filter { shape.days & (1 << $0) != 0 }.map { dayNames($0, bundle) }
            guard names.count > 1, ![0x7f, 0x3e, 0x41].contains(shape.days), let last = names.last else { return said }
            return String(
                localized: "\(names.dropLast().joined(separator: ", ")) and \(last) at \(shape.at)", bundle: bundle)
        case "once":
            guard let date = shape.date, let day = TaskTime.day(date, now: now, zone: zone, bundle: bundle) else {
                return said
            }
            return String(localized: "Once, on \(day) at \(shape.at)", bundle: bundle)
        default:
            return said
        }
    }

    /// A day of the week as a schedule says it: "Mondays".
    private static func dayNames(_ day: Int, _ bundle: Bundle) -> String {
        switch day {
        case 1: String(localized: "Mondays", bundle: bundle)
        case 2: String(localized: "Tuesdays", bundle: bundle)
        case 3: String(localized: "Wednesdays", bundle: bundle)
        case 4: String(localized: "Thursdays", bundle: bundle)
        case 5: String(localized: "Fridays", bundle: bundle)
        case 6: String(localized: "Saturdays", bundle: bundle)
        default: String(localized: "Sundays", bundle: bundle)
        }
    }

    static func how(_ how: String) -> String? {
        switch how {
        case "now": String(localized: "Run Now")
        case "late": String(localized: "Caught up")
        case "queued": String(localized: "After the last")
        default: nil
        }
    }

    /// How long a run took, "4 m 12 s"; what became of it where it did not
    /// run its time: "Skipped ×3".
    static func took(_ run: TaskRun) -> String {
        if run.ended > run.began, run.began > 0, ["done", "quiet", "failed", "stopped"].contains(run.end),
            let took = ChatTime.duration(Int(min(run.ended - run.began, 1e9) * 1000))
        {
            return took
        }
        return end(run.end) + (run.count > 1 ? " ×\(run.count)" : "")
    }

    /// The lines under it: what its agent said last, and what else there is
    /// to say of it (`about`). One that did not end well says that first.
    static func lines(_ run: TaskRun) -> [(words: String, about: Bool)] {
        let said = (words: ChatMarkdown.line(ChatVisual.without(run.answer)), about: false)
        let about = (words: about(run), about: true)
        return (["done", "quiet"].contains(run.end) ? [said, about] : [about, said]).filter { !$0.words.isEmpty }
    }

    /// How it came to run where the clock did not start it, why it ended as
    /// it did, what it changed, and what its conversation had.
    static func about(_ run: TaskRun) -> String {
        var parts = [how(run.how) ?? "", run.why.isEmpty ? "" : why(run)]
        if run.files > 0 {
            parts.append(
                run.files == 1
                    ? String(localized: "1 file changed") : String(localized: "\(run.files) files changed"))
        }
        if run.end == "running" && run.waits {
            parts.append(String(localized: "Its words wait in the conversation’s queue."))
        }
        if !run.met.isEmpty { parts.append(String(localized: "Ran with \(met(run.met))")) }
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// Where its runs work: each in a workspace of its own, or, in a folder
    /// without Git, in that folder.
    static func place(inFolder: Bool) -> String {
        inFolder
            ? String(localized: "In the Folder Itself, Each Run") : String(localized: "A New Workspace Each Run")
    }

    /// Whether they work in `folder` itself. A task that is there goes on
    /// where it worked, whatever was cloned into the folder since: its
    /// computer tells that of it. A new one, or one that is given that folder
    /// now, does so where the project there holds no Git repository.
    static func inFolder(_ folder: String, of project: ProjectWorkspace?, task: ScheduledTask?) -> Bool {
        if let task, case .workspace(let place, _) = task.place, place == folder { return task.notInGit }
        return project.map { !$0.holdsGit } ?? false
    }

    /// "Ask Before Edits, Opus": the mode its conversation had, by this
    /// phone's word for it, and its model.
    private static func met(_ names: String) -> String {
        names.components(separatedBy: ", ")
            .map { $0 == "Ask Before Edits" ? String(localized: "Ask Before Edits") : ChatWords.local($0) }
            .joined(separator: ", ")
    }

    static func mode(_ may: String) -> (title: String, about: String) {
        switch may {
        case "plan": (String(localized: "Plan First"), String(localized: "Reads and plans; changes nothing."))
        case "edits":
            (
                String(localized: "Accept Edits"),
                String(localized: "Edits files in its folder without asking; asks you before it runs a command.")
            )
        case "auto":
            (
                String(localized: "Auto"),
                String(localized: "Its own reviewer allows what is routine; asks you about the rest.")
            )
        case "full":
            (String(localized: "Full Access"), String(localized: "Edits any file and runs any command without asking."))
        default:
            (
                String(localized: "Ask Before Edits"),
                String(
                    localized: "Reads; asks you before it edits a file or runs a command, and the run waits for you.")
            )
        }
    }

    /// Who made it, as the window says it, "a program in Terminal 3"; in
    /// Turkish by the table's maker rows ("Terminal 3 içindeki bir
    /// program"). At the `start` of a line, as the computer says it.
    static func madeBy(_ by: String, start: Bool = false, words: ChatWords = .shared, bundle: Bundle = .main) -> String
    {
        if by.isEmpty { return String(localized: "a program", bundle: bundle) }
        if let said = words.maker(by, older: true) { return said }
        let whole = ScheduledTask.maker(by)
        return start || !whole.hasPrefix("A program") ? whole : "a" + whole.dropFirst()
    }
}

/// Times as the computer's clock reads them, in the phone's language.
enum TaskTime {
    /// The computer's calendar, which counts its days as the Gregorian one.
    static func calendar(_ zone: Int) -> Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(secondsFromGMT: zone) ?? .current
        return calendar
    }

    /// "Today at 09:00", "Tomorrow at 09:00", "Monday at 09:00", "Monday 21 December at 09:00".
    static func moment(_ at: Double, now: Double, zone: Int) -> String {
        let calendar = calendar(zone)
        let then = Date(timeIntervalSince1970: at)
        let time = Clock.time(then, zone: calendar.timeZone)
        let days =
            calendar.dateComponents(
                [.day], from: calendar.startOfDay(for: Date(timeIntervalSince1970: now)),
                to: calendar.startOfDay(for: then)
            ).day ?? 0
        switch days {
        case 0: return String(localized: "Today at \(time)")
        case 1: return String(localized: "Tomorrow at \(time)")
        case -1: return String(localized: "Yesterday at \(time)")
        default:
            let parts = calendar.dateComponents([.year, .month, .day], from: then)
            // A day of the week alone, for the week ahead and the one gone by.
            let day =
                (2...6).contains(abs(days))
                ? weekday(then, zone: calendar.timeZone) : self.day(parts, now: now, zone: zone)
            return String(localized: "\(day ?? then.formatted(.dateTime.day().month().year())) at \(time)")
        }
    }

    /// A day on the computer's calendar that is no weekday near, as Android
    /// says it: "Monday 21 December", the year where it is another
    /// ("21 December 2027"); nil for one near enough to say by its weekday,
    /// as the computer's own words do. Its names are in the app's language,
    /// as the sentence around it.
    static func day(_ date: DateComponents, now: Double, zone: Int, bundle: Bundle = .main) -> String? {
        let plain = calendar(0)
        let today = calendar(zone).dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: now))
        guard let then = plain.date(from: DateComponents(year: date.year, month: date.month, day: date.day)),
            let start = plain.date(from: today), let days = plain.dateComponents([.day], from: start, to: then).day,
            !(-1...6).contains(days)
        else { return nil }
        let words = DateFormatter()
        words.locale = language(bundle)
        words.timeZone = plain.timeZone
        words.dateFormat =
            date.year == today.year
            ? String(localized: "task.pattern.date", defaultValue: "EEEE d MMMM", bundle: bundle) : "d MMMM yyyy"
        return words.string(from: then)
    }

    private static func weekday(_ then: Date, zone: TimeZone) -> String {
        var day = Date.FormatStyle(locale: language(.main)).weekday(.wide)
        day.timeZone = zone
        return then.formatted(day)
    }

    /// The app's language, which may be another than the phone's: its
    /// bundle's, or a table's own (tr.lproj).
    static func language(_ bundle: Bundle) -> Locale {
        let turkish = bundle.preferredLocalizations.first == "tr" || bundle.bundlePath.hasSuffix("/tr.lproj")
        return Locale(identifier: turkish ? "tr" : "en")
    }

    /// A time as its computer says it, "Tomorrow at 09:00 (in 14 hours)" or
    /// "Yesterday at 09:00", in the phone's language and without how far away
    /// it is: what the computer's clock shows then, whatever change of the
    /// clock lies between; as it came where its form is not known.
    static func said(_ words: String, now: Double, zone: Int) -> String {
        let at = TaskSchedule.moment(words, now: now, zone: zone)?.at ?? TaskSchedule.clock(words, now: now, zone: zone)
        return at.map { moment($0, now: now, zone: zone) } ?? words
    }

    /// When a task runs next: "Tomorrow at 09:00"; nil where no run comes.
    static func next(_ task: ScheduledTask, now: Double, zone: Int) -> String? {
        guard let at = task.next else { return nil }
        return TaskSchedule.moment(task.nextWords, now: now, zone: zone) == nil
            ? moment(at, now: now, zone: zone) : said(task.nextWords, now: now, zone: zone)
    }

    /// When a run began, or was to: "Yesterday at 09:30".
    static func ran(_ run: TaskRun, now: Double, zone: Int) -> String {
        let at = run.began > 0 ? run.began : run.slot
        return at > 0 && TaskSchedule.clock(run.when, now: now, zone: zone) == nil
            ? moment(at, now: now, zone: zone) : said(run.when, now: now, zone: zone)
    }

    /// Whose clock the times are of, where that shows another hour than this
    /// phone's: "On Studio's clock, 4 hours ahead of this phone's."
    static func apart(_ zone: Int, name: String, phone: Int = TimeZone.current.secondsFromGMT(), bundle: Bundle = .main)
        -> String?
    {
        guard zone != phone else { return nil }
        let words = DateComponentsFormatter()
        words.unitsStyle = .full
        words.allowedUnits = [.hour, .minute]
        words.calendar?.locale = language(bundle)
        let away = words.string(from: Double(abs(zone - phone))) ?? ""
        return zone > phone
            ? String(localized: "On \(name)’s clock, \(away) ahead of this phone’s.", bundle: bundle)
            : String(localized: "On \(name)’s clock, \(away) behind this phone’s.", bundle: bundle)
    }
}

extension ScheduledTask {
    /// Its run waits for the person's answer.
    var asks: Bool { last?.end == "asking" }
}

extension TaskWords {
    /// What a run in its conversation goes with, as the window says it:
    /// what the conversation has `now`, where it was `asked`.
    static func runsWith(_ conversation: TaskConversationNow?, asked: Bool) -> (words: String, ink: Color) {
        let runs = String(localized: "Runs with what that conversation has when the time comes")
        guard let now = conversation else {
            return (
                asked ? String(localized: "\(runs); what it has now could not be read.") : runs + ".", Ink.secondary
            )
        }
        if !now.open {
            return (
                String(localized: "\(runs). It is closed now, and opens as its agent’s own settings say."),
                Ink.secondary
            )
        }
        if now.follows {
            return (
                String(
                    localized:
                        "\(runs). It goes on in its agent’s own program now, where a task cannot add a message: go on with it as a chat there."
                ), Ink.waitingText
            )
        }
        let mode = ChatWords.local(now.mode)
        if now.full {
            return (
                String(
                    localized:
                        "\(runs); now: \(mode.isEmpty ? String(localized: "Full access") : mode): the task’s words run without asking."
                ), Ink.waitingText
            )
        }
        let has = [mode, ChatWords.local(now.model)].filter { !$0.isEmpty }
        return has.isEmpty
            ? (runs + ".", Ink.secondary)
            : (String(localized: "\(runs); now: \(has.joined(separator: ", "))."), .primary)
    }
}
