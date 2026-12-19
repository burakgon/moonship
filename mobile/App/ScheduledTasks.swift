import MoonshipBridge
import SwiftUI

/// Each computer's scheduled tasks (0.29): the list with the next run and
/// the last result, Run Now, switching one off and on, and a run's history
/// with its sentence. A task is made and edited in Moonship on the computer
/// it runs on: the files a task gives its agent are that computer's.
@MainActor @Observable
final class TaskBook {
    enum State: Equatable {
        case asking
        case ready(ScheduledTasks)
        case failed(String)
    }

    var state = State.asking
    /// The computer's clock: its time and its offset from UTC, in seconds.
    var now: Double = 0
    var zone = 0
    /// When that time was told, on this phone's clock.
    @ObservationIgnored private var toldAt = Date.now
    /// The computer is of before scheduled tasks.
    var older = false
    var runs = [String: [TaskRun]]()
    /// The task an order is on, while it goes.
    var busy: String?
    var problem: String?
    var notice: String?

    var tasks: [ScheduledTask] { if case .ready(let book) = state { book.tasks } else { [] } }
    var warning: String { if case .ready(let book) = state { book.warning } else { "" } }
    func task(_ id: String) -> ScheduledTask? { tasks.first { $0.id == id } }

    func read(_ host: Computer) async {
        switch await host.projectAnswer(["tasks", "list"]) {
        case .success(let answer):
            if let book = ScheduledTasks(answer) {
                now = answer["now"]?.number ?? Date.now.timeIntervalSince1970
                toldAt = .now
                zone = max(-86_400, min(answer["zone"]?.int ?? TimeZone.current.secondsFromGMT(), 86_400))
                older = false
                state = .ready(book)
            } else {
                state = .failed(String(localized: "Its answer could not be read."))
            }
        case .failure(let why):
            // A list read before stays through a read that did not come.
            if case .ready = state { return }
            older = TaskWords.older(why.words)
            state = .failed(TaskWords.refusal(why.words))
        }
    }

    /// The computer's time now, as far as this phone can tell it.
    var clock: Double { now > 0 ? now + Date.now.timeIntervalSince(toldAt) : Date.now.timeIntervalSince1970 }

    /// "2026-12-20": the computer's day today.
    var today: String {
        let day = TaskTime.calendar(zone).dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: clock))
        return TaskForm.day(year: day.year ?? 2026, month: day.month ?? 1, day: day.day ?? 1)
    }

    func history(_ id: String, on host: Computer) async {
        if case .success(let answer) = await host.projectAnswer(["tasks", "history", id]), let list = TaskRun.history(answer) {
            runs[id] = list
        }
    }

    /// run, stop, pause, resume, duplicate or remove; whether it was done.
    @discardableResult
    func act(_ verb: String, _ task: ScheduledTask, on host: Computer) async -> Bool {
        guard busy == nil else { return false }
        busy = task.id
        problem = nil
        notice = nil
        defer { busy = nil }
        switch await host.projectAnswer(["tasks", verb, task.id]) {
        case .success:
            if verb == "run" { notice = String(localized: "It starts in a moment.") }
            await read(host)
            await history(task.id, on: host)
            return true
        case .failure(let why):
            problem = TaskWords.refusal(why.words)
            await read(host)
            return false
        }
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
            return String(localized: "This computer's Moonship is still an earlier version: restart it to use scheduled tasks.")
        }
        return ChatWords.sentences(words)
    }

    /// What a computer of before scheduled tasks answers them.
    static func older(_ words: String) -> Bool {
        words == "Unknown Projects command." || words == "Update Moonship on that computer to use Scheduled Tasks there."
    }

    static func end(_ end: String) -> String {
        switch end {
        case "running": String(localized: "Running")
        case "asking": String(localized: "Waiting for You")
        case "done": String(localized: "Done")
        case "quiet": String(localized: "Done, Nothing to Say")
        case "failed": String(localized: "Failed")
        case "stopped": String(localized: "Stopped")
        case "skipped": String(localized: "Skipped")
        case "missed": String(localized: "Missed")
        case "paused": String(localized: "Paused")
        default: ""
        }
    }

    /// The window's inks: a run its plan stopped waits, it did not fail.
    static func ink(_ end: String) -> Color {
        switch end {
        case "done", "quiet": Ink.done
        case "failed": Ink.failed
        case "asking", "stopped", "missed", "paused": Ink.waiting
        case "running": Ink.working
        default: Ink.secondary
        }
    }

    /// Why a run ended as it did. One its agent's plan stopped names the
    /// limit and the plan's line, each said on its own, as Android says it:
    /// "Its agent reached its 5-hour limit, which is no failure: Goes on at 14:00."
    static func why(_ run: TaskRun, words: ChatWords = .shared, bundle: Bundle = .main) -> String {
        let reached = "Its agent reached its ", failure = ", which is no failure: "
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
            return String(localized: "\(names.dropLast().joined(separator: ", ")) and \(last) at \(shape.at)", bundle: bundle)
        case "once":
            guard let date = shape.date, let day = TaskTime.day(date, now: now, zone: zone, bundle: bundle) else { return said }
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

    /// The first line of a run in the history.
    static func line(_ run: TaskRun, plain: Bool, at: (Double) -> String) -> String {
        var parts = [run.began > 0 ? at(run.began) : run.slot > 0 ? at(run.slot) : run.when, end(run.end)]
        if run.count > 1 { parts[1] += " ×\(run.count)" }
        if run.ended > 0 && run.began > 0 && !["missed", "skipped", "paused"].contains(run.end) {
            parts.append(TaskTime.span(run.ended - run.began))
        }
        if let how = how(run.how) { parts.append(how) }
        if plain { parts.append(String(localized: "In the folder itself")) }
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// The line under it: why, or where its conversation is.
    static func under(_ run: TaskRun, opens: Bool) -> String {
        var said = run.why.isEmpty ? (opens ? String(localized: "Press to open its conversation.") : "") : why(run)
        if run.end == "running" && run.waits { said = String(localized: "Its words wait in the conversation's queue.") }
        if !run.met.isEmpty {
            said = String(localized: "Ran with \(ChatWords.local(run.met)). \(said)").trimmingCharacters(in: .whitespaces)
        }
        return said
    }

    static func mode(_ may: String) -> (title: String, about: String) {
        switch may {
        case "plan": (String(localized: "Plan First"), String(localized: "Reads and plans; changes nothing."))
        case "edits":
            (
                String(localized: "Accept Edits"),
                String(localized: "Edits files in its folder without asking; asks you before it runs a command.")
            )
        case "auto": (String(localized: "Auto"), String(localized: "Its own reviewer allows what is routine; asks you about the rest."))
        case "full": (String(localized: "Full Access"), String(localized: "Edits any file and runs any command without asking."))
        default:
            (
                String(localized: "Ask First"),
                String(localized: "Reads; asks you before it edits a file or runs a command, and the run waits for you.")
            )
        }
    }

    static func limits(_ task: ScheduledTask) -> String {
        let limit =
            task.limit == 0
            ? String(localized: "No time limit")
            : String(localized: "Stopped after \(TaskTime.span(Double(task.limit) * 60))")
        let overlap =
            switch task.overlap {
            case "queue": String(localized: "if the last run still goes: run it after")
            case "stop": String(localized: "if the last run still goes: stop the last run")
            default: String(localized: "if the last run still goes: skip this run")
            }
        return String(localized: "\(limit); \(overlap)")
    }

    /// Who made it, as the window says it, "a program in Terminal 3"; in
    /// Turkish by the table's maker rows ("Terminal 3 içindeki bir
    /// program"). At the `start` of a line, as the computer says it.
    static func madeBy(_ by: String, start: Bool = false, words: ChatWords = .shared, bundle: Bundle = .main) -> String {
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
                [.day], from: calendar.startOfDay(for: Date(timeIntervalSince1970: now)), to: calendar.startOfDay(for: then)
            ).day ?? 0
        switch days {
        case 0: return String(localized: "Today at \(time)")
        case 1: return String(localized: "Tomorrow at \(time)")
        case -1: return String(localized: "Yesterday at \(time)")
        default:
            let parts = calendar.dateComponents([.year, .month, .day], from: then)
            let day = (2...6).contains(days) ? weekday(then, zone: calendar.timeZone) : self.day(parts, now: now, zone: zone)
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
        // The app's language: its bundle's, or a table's own (tr.lproj).
        let turkish = bundle.preferredLocalizations.first == "tr" || bundle.bundlePath.hasSuffix("/tr.lproj")
        let words = DateFormatter()
        words.locale = Locale(identifier: turkish ? "tr" : "en")
        words.timeZone = plain.timeZone
        words.dateFormat =
            date.year == today.year
            ? String(localized: "task.pattern.date", defaultValue: "EEEE d MMMM", bundle: bundle) : "d MMMM yyyy"
        return words.string(from: then)
    }

    private static func weekday(_ then: Date, zone: TimeZone) -> String {
        var day = Date.FormatStyle().weekday(.wide)
        day.timeZone = zone
        return then.formatted(day)
    }

    /// "in 2 hours", "3 days ago".
    static func fromNow(_ at: Double, now: Double) -> String {
        if abs(at - now) < 60 { return at >= now ? String(localized: "in a moment") : String(localized: "just now") }
        let words = RelativeDateTimeFormatter()
        words.unitsStyle = .full
        return words.localizedString(for: Date(timeIntervalSince1970: at), relativeTo: Date(timeIntervalSince1970: now))
    }

    /// "40 seconds", "1 hour, 5 minutes".
    static func span(_ seconds: Double) -> String {
        let words = DateComponentsFormatter()
        words.unitsStyle = .full
        words.maximumUnitCount = 2
        words.allowedUnits = seconds < 60 ? [.second] : seconds < 3600 ? [.minute] : [.hour, .minute]
        return words.string(from: max(0, seconds)) ?? ""
    }
}

/// Every connected computer's tasks, a section each.
struct ScheduledTasksPage: View {
    @Environment(Fleet.self) private var fleet
    /// The form's sheet, shown while the fleet's draft is open: a moment
    /// after this page came, where it came with it ("Repeat This…").
    @State private var forming = false

    private var hosts: [Computer] { fleet.computers.filter { $0.online && $0.profile.mode == .moonship } }
    private var books: [UUID: TaskBook] { fleet.taskBooks }

    var body: some View {
        List {
            if hosts.isEmpty {
                Text("Connect to a computer to see its scheduled tasks.").foregroundStyle(Ink.secondary)
            }
            ForEach(hosts) { host in
                if let book = books[host.id] {
                    TaskSection(host: host, book: book, named: hosts.count > 1)
                }
            }
        }
        .sheetTitle("Scheduled Tasks")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                // On the first computer that takes tasks; the form offers the others.
                let host = hosts.first { books[$0.id]?.older != true } ?? hosts.first
                Button("New Task", systemImage: "plus") { if let host { fleet.newTask(on: host) } }
                    .disabled(host?.canInteract != true)
                    .accessibilityIdentifier("task-new")
            }
        }
        // The form over the page, kept by the fleet: it stays through a turn
        // of the screen and the fold, and comes back as it was left.
        .sheet(
            isPresented: Binding(
                get: { forming },
                set: {
                    forming = $0
                    if !$0 { fleet.taskDraft.open = false }
                })
        ) {
            TaskFormSheet()
        }
        // Beside the work on a wide screen (0.31): the third column holds the form.
        .onChange(of: fleet.taskDraft.open) { _, open in forming = open && !fleet.formInColumn }
        .task {
            guard fleet.taskDraft.open, !forming, !fleet.formInColumn else { return }
            try? await Task.sleep(for: .milliseconds(450))
            forming = fleet.taskDraft.open
        }
        .task(id: hosts.map(\.id)) {
            for host in hosts { _ = fleet.taskBook(host) }
            // Read again while the page is open: a run's end comes by itself.
            while !Task.isCancelled {
                await withTaskGroup(of: Void.self) { group in
                    for host in hosts { if let book = books[host.id] { group.addTask { await book.read(host) } } }
                }
                try? await Task.sleep(for: .seconds(20))
            }
        }
        .refreshable {
            for host in hosts { await books[host.id]?.read(host) }
        }
        .accessibilityIdentifier("tasks-page")
    }
}

private struct TaskSection: View {
    let host: Computer
    let book: TaskBook
    let named: Bool
    @Environment(Fleet.self) private var fleet

    var body: some View {
        Section {
            switch book.state {
            case .asking:
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Asking \(fleet.computerName(host))…").foregroundStyle(Ink.secondary)
                }
            case .failed(let why):
                Text(verbatim: why).foregroundStyle(Ink.failed)
            case .ready:
                if !book.warning.isEmpty {
                    Text(verbatim: ChatWords.sentences(book.warning)).font(.subheadline).foregroundStyle(Ink.waitingText)
                }
                if let problem = book.problem { Text(verbatim: problem).font(.subheadline).foregroundStyle(Ink.failed) }
                if book.tasks.isEmpty {
                    VStack(alignment: .leading, spacing: 6) {
                        Text("No scheduled tasks yet").font(.headline)
                        Text(
                            "A scheduled task tells an agent the same words on a clock: every morning, on weekdays, once a month or as a cron line says. Each run starts a new workspace, or goes on in one conversation, on the computer you choose, even with every window closed."
                        )
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                    }
                    .padding(.vertical, 4)
                }
                ForEach(book.tasks) { task in
                    NavigationLink {
                        TaskPage(host: host, book: book, id: task.id)
                    } label: {
                        TaskRow(task: task, book: book)
                    }
                    .accessibilityIdentifier("task-" + task.id)
                }
            }
        } header: {
            if named { Text(verbatim: fleet.computerName(host)) }
        }
    }
}

/// A task in the list: its last end's dot, its name, and when it runs next.
private struct TaskRow: View {
    let task: ScheduledTask
    let book: TaskBook

    var body: some View {
        HStack(spacing: 12) {
            Group {
                if task.running {
                    ProgressView().controlSize(.mini)
                } else {
                    Circle().fill(task.last.map { TaskWords.ink($0.end) } ?? Ink.rule).frame(width: 9, height: 9)
                }
            }
            .frame(width: 16)
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: task.name).lineLimit(1)
                Text(verbatim: second).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(2)
                if task.waits {
                    Text(verbatim: String(localized: "Made by \(TaskWords.madeBy(task.by)). Switch it on to let it run."))
                        .font(.subheadline).foregroundStyle(Ink.waitingText)
                }
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private var second: String {
        let next =
            task.running
            ? String(localized: "Running now")
            : !task.on
                ? String(localized: "Off")
                : task.next.map { String(localized: "Next \(TaskTime.moment($0, now: book.now, zone: book.zone))") }
                    ?? String(localized: "No more runs")
        var parts = [next, TaskWords.when(task, now: book.now, zone: book.zone)]
        // "Last: done", "Last: failed": the last end in words beside its dot (0.31).
        if let last = task.last, !task.running {
            parts.append(String(localized: "Last: \(TaskWords.end(last.end).lowercased())"))
        }
        if task.notInGit { parts.append(String(localized: "In the folder itself")) }
        return parts.filter { !$0.isEmpty }.joined(separator: " · ")
    }
}

/// A task read whole: what it does, when, and its runs.
struct TaskPage: View {
    let host: Computer
    let book: TaskBook
    let id: String
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @State private var deleting = false
    /// What its conversation has now, for one that goes on in one.
    @State private var conversation: TaskConversationNow?
    @State private var asked = false

    var body: some View {
        List {
            if let task = book.task(id) {
                head(task)
                facts(task)
                history(task)
            } else {
                Text("This task is no longer there.").foregroundStyle(Ink.secondary)
            }
        }
        .navigationTitle(Text(verbatim: book.task(id)?.name ?? ""))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Edit") { if let task = book.task(id) { fleet.editTask(task, on: host) } }
                    .disabled(book.task(id) == nil || !host.canInteract)
                    .accessibilityIdentifier("task-edit")
            }
        }
        .task {
            await book.history(id, on: host)
            if case .conversation(let agent, let session, _) = book.task(id)?.place {
                if case .success(let answer) = await host.projectAnswer(["tasks", "conversation", agent, session]) {
                    conversation = TaskConversationNow(answer)
                }
                asked = true
            }
            if host.conversations.rows == nil { host.conversations.read(on: host) }
        }
        .refreshable {
            await book.read(host)
            await book.history(id, on: host)
        }
        .alert(
            Text(verbatim: String(localized: "Delete “\(book.task(id)?.name ?? "")”?")), isPresented: $deleting
        ) {
            Button("Delete", role: .destructive) {
                guard let task = book.task(id) else { return }
                Task { if await book.act("remove", task, on: host) { dismiss() } }
            }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text("Its history goes; the workspaces its runs made stay.")
        }
        .accessibilityIdentifier("task-page")
    }

    @ViewBuilder private func head(_ task: ScheduledTask) -> some View {
        Section {
            Toggle(isOn: Binding(get: { task.on }, set: { on in Task { await book.act(on ? "resume" : "pause", task, on: host) } })) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(verbatim: task.name).font(.headline)
                    Text(verbatim: task.on ? String(localized: "On") : String(localized: "Off"))
                        .font(.subheadline).foregroundStyle(Ink.secondary)
                }
            }
            .toggleStyle(GreenSwitch())
            .disabled(book.busy != nil || !host.canInteract)
            .accessibilityIdentifier("task-switch")
            if !book.warning.isEmpty {
                Text(verbatim: ChatWords.sentences(book.warning)).font(.subheadline).foregroundStyle(Ink.waitingText)
            }
            HStack(spacing: 10) {
                if task.running {
                    Button("Stop Run", systemImage: "stop.fill", role: .destructive) { Task { await book.act("stop", task, on: host) } }
                        .accessibilityIdentifier("task-stop")
                } else {
                    Button("Run Now", systemImage: "play.fill") { Task { await book.act("run", task, on: host) } }
                        .fontWeight(.semibold).accessibilityIdentifier("task-run")
                }
                Spacer()
                Menu {
                    Button("Duplicate", systemImage: "plus.square.on.square") { Task { await book.act("duplicate", task, on: host) } }
                    Button("Delete…", systemImage: "trash", role: .destructive) { deleting = true }
                } label: {
                    Image(systemName: "ellipsis.circle").font(.system(size: 20)).frame(width: 44, height: 36)
                }
                .accessibilityLabel(Text("More"))
            }
            .buttonStyle(.borderless)
            .disabled(book.busy != nil || !host.canInteract)
            if let notice = book.notice { Text(verbatim: notice).font(.subheadline).foregroundStyle(Ink.done) }
            if let problem = book.problem { Text(verbatim: problem).font(.subheadline).foregroundStyle(Ink.failed) }
        }
    }

    @ViewBuilder private func facts(_ task: ScheduledTask) -> some View {
        Section {
            if task.waits {
                pair("Made By", String(localized: "Made by \(TaskWords.madeBy(task.by)). Switch it on to let it run."), Ink.waitingText)
            }
            pair("Next", next(task), task.on ? .primary : Ink.secondary)
            pair("When", TaskWords.when(task, now: book.now, zone: book.zone))
            if !task.words.isEmpty { pair("Says", task.words.split(whereSeparator: \.isWhitespace).joined(separator: " ")) }
            pair("Where", place(task))
            if task.notInGit {
                pair(nil, String(localized: "This folder is not in Git: each run works on your only copy."), Ink.waitingText)
            }
            if case .conversation = task.place {
                let runs = runsWith
                pair("Runs With", runs.words, runs.ink)
            } else {
                pair("Agent", agent(task))
                let mode = TaskWords.mode(task.may)
                pair("Unattended", String(localized: "\(mode.title): \(mode.about)"))
                if !task.barred.isEmpty {
                    pair(nil, String(localized: "\(ChatWords.sentences(task.barred)) Its runs fail until then."), Ink.waitingText)
                }
                pair(
                    nil,
                    String(
                        localized:
                            "The agent's own settings and the repository's settings for it still apply: what they allow, it does without asking."
                    ), Ink.secondary)
            }
            if !task.check.isEmpty { pair("Check First", String(localized: "Runs only if this command succeeds: \(task.check)")) }
            pair("Limits", TaskWords.limits(task))
            pair(
                "After Sleep",
                task.catchUp
                    ? String(localized: "A time missed while asleep runs once at wake")
                    : String(localized: "A time missed while asleep is noted, not run"))
            if !task.by.isEmpty && task.on {
                pair("Made By", String(localized: "\(TaskWords.madeBy(task.by, start: true)): its agent asks first at most"), Ink.secondary)
            }
        }
    }

    @ViewBuilder private func history(_ task: ScheduledTask) -> some View {
        Section("History") {
            let runs = book.runs[task.id] ?? task.last.map { [$0] } ?? []
            if runs.isEmpty { Text("No runs yet.").foregroundStyle(Ink.secondary) }
            ForEach(runs) { run in
                let terminal = run.terminal > 0 ? host.terminals[TerminalID(run.terminal)] : nil
                let talk = run.session.isEmpty ? nil : host.conversations.rows?.first { $0.agent == run.agent && $0.id == run.session }
                Button {
                    // Its Terminal where it is open, else the conversation
                    // resumed as a chat.
                    if let terminal {
                        fleet.panel = nil
                        fleet.select(host, terminal.id)
                    } else if let talk {
                        fleet.resume(talk, on: host, chat: true) { book.problem = $0 }
                    }
                } label: {
                    HStack(alignment: .firstTextBaseline, spacing: 10) {
                        Group {
                            if run.end == "running" {
                                ProgressView().controlSize(.mini)
                            } else {
                                Circle().fill(TaskWords.ink(run.end)).frame(width: 8, height: 8)
                            }
                        }
                        .frame(width: 14)
                        VStack(alignment: .leading, spacing: 3) {
                            Text(verbatim: TaskWords.line(run, plain: task.notInGit) { TaskTime.moment($0, now: book.now, zone: book.zone) })
                                .font(.subheadline)
                            let under = TaskWords.under(run, opens: terminal != nil || talk != nil)
                            if !under.isEmpty {
                                Text(verbatim: under).font(.footnote).foregroundStyle(run.byPlan ? Ink.waitingText : Ink.secondary)
                            }
                        }
                    }
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .disabled(terminal == nil && talk == nil)
                .accessibilityIdentifier("task-run-" + run.id)
            }
        }
    }

    private func pair(_ label: LocalizedStringKey?, _ value: String, _ ink: Color = .primary) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            if let label { Text(label).font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary) }
            Text(verbatim: value).font(.subheadline).foregroundStyle(ink).textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }

    private var runsWith: (words: String, ink: Color) { TaskWords.runsWith(conversation, asked: asked) }

    private func next(_ task: ScheduledTask) -> String {
        guard let at = task.next else { return task.on ? String(localized: "No more runs") : String(localized: "Off") }
        return String(
            localized: "\(TaskTime.moment(at, now: book.now, zone: book.zone)) (\(TaskTime.fromNow(at, now: book.now)))")
    }

    private func place(_ task: ScheduledTask) -> String {
        switch task.place {
        case .conversation(let agent, _, let title):
            let named = title.isEmpty ? String(localized: "a conversation") : title
            return String(localized: "A new message each run in “\(named)” of \(AgentName.title(agent))")
        case .workspace(let folder, let branch):
            let name =
                host.projects.groups.first { $0.primary?.root == folder }.map { host.projects.projectName($0) }
                ?? (folder as NSString).lastPathComponent
            if task.notInGit { return String(localized: "In the folder of \(name) itself, each run") }
            return branch.isEmpty
                ? String(localized: "A new workspace of \(name) each run")
                : String(localized: "A new workspace of \(name) each run, from \(branch)")
        }
    }

    private func agent(_ task: ScheduledTask) -> String {
        let id = task.profile.isEmpty ? "claude" : task.profile
        let title = host.agentProfiles?.first { $0.id == id }?.title ?? AgentName.title(id)
        return ([title, task.model, task.effort.isEmpty ? "" : EffortWords.name(task.effort)].filter { !$0.isEmpty })
            .joined(separator: " · ")
    }
}

extension TaskWords {
    /// What a run in its conversation goes with, as the window says it:
    /// what the conversation has `now`, where it was `asked`.
    static func runsWith(_ conversation: TaskConversationNow?, asked: Bool) -> (words: String, ink: Color) {
        let runs = String(localized: "Runs with what that conversation has when the time comes")
        guard let now = conversation else {
            return (asked ? String(localized: "\(runs); what it has now could not be read.") : runs + ".", Ink.secondary)
        }
        if !now.open { return (String(localized: "\(runs). It is closed now, and opens as its agent's own settings say."), Ink.secondary) }
        if now.follows {
            return (
                String(
                    localized:
                        "\(runs). It goes on in its agent's own program now, where a task cannot add a message: go on with it as a chat there."
                ), Ink.waitingText
            )
        }
        let mode = ChatWords.local(now.mode)
        if now.full {
            return (String(localized: "\(runs); now: \(mode.isEmpty ? String(localized: "Full access") : mode): the task's words run without asking."), Ink.waitingText)
        }
        let has = [mode, ChatWords.local(now.model)].filter { !$0.isEmpty }
        return has.isEmpty ? (runs + ".", Ink.secondary) : (String(localized: "\(runs); now: \(has.joined(separator: ", "))."), .primary)
    }
}
