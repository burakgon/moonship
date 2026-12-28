import MoonshipBridge
import SwiftUI

/// The list's marks (0.29) as a computer keeps them: Done, Snoozed and
/// Archived rows, and the bell's notifications. A computer of before tells
/// none, and the list is as it was.
extension Computer {
    /// Whether this computer keeps the list's marks and the bell.
    var keepsList: Bool { layout.list != nil }

    /// Where a row was put away now; a snooze whose time has passed is over.
    func putAway(_ row: MarkedRow) -> PutAway? {
        guard let mark = layout.list?.marks[row] else { return nil }
        switch mark.put {
        case .done: return .done
        case .archived: return .archived
        case .snoozed(let until): return until > clockNow ? .snoozed : nil
        }
    }

    func mark(_ row: MarkedRow) -> RowMark? { layout.list?.marks[row] }

    /// The row this computer marks for a piece of work, or for an agent that
    /// stands for itself: that one is put away alone, and comes back with all
    /// that was opened as one piece of work only where it went with that.
    func marked(_ row: ListRow, _ entry: ListEntry) -> MarkedRow? {
        marked(row, entry) { putAway($0) != nil }
    }

    /// And the one whose notifications it mutes, in the same way.
    func muted(_ row: ListRow, _ entry: ListEntry) -> MarkedRow? {
        marked(row, entry) { layout.list?.muted.contains($0.word) == true }
    }

    private func marked(_ row: ListRow, _ entry: ListEntry, whole: (MarkedRow) -> Bool) -> MarkedRow? {
        let work = entry.start == nil && entry.place == .task ? entry.row.workspace : nil
        let all = work.map { MarkedRow.workspace($0.id.word) }
        switch row.kind {
        case .task: return all
        case .agent(let n) where entry.each: return all.flatMap { whole($0) ? $0 : nil } ?? .terminal(entry.agents[n].id)
        default: return nil
        }
    }

    /// Sets what holds of a project in the lists, and reads them again; the
    /// computer's words where it refused.
    fileprivate func set(_ root: String, _ flag: ProjectFlag, _ on: Bool) async -> String? {
        let answer = await projectAnswer(["settings", root, flag.rawValue, on ? "on" : "off"])
        projects.refresh(on: self)
        guard case .failure(let refused) = answer else { return nil }
        return refused.words
    }

    /// A request of the list; the computer's words where it refused.
    func list(_ words: [String]) async -> String? {
        do {
            switch try await request(.list(words)) {
            case .text(let text):
                if ListAnswer.done(text) != nil { return nil }
                return nil
            default: return nil
            }
        } catch BridgeFailure.remote(let why) {
            return why
        } catch {
            return String(localized: "The computer did not answer. Try again.")
        }
    }

    /// The bell's list of every kind this phone shows, newest first; nil
    /// where the computer has none. A Core before 0.31 is asked again
    /// without the kinds, once, and not asked with them again (0.31).
    func notices() async -> ListNotices? {
        guard keepsList else { return nil }
        let named = listNamesKinds != false
        do {
            let reply = try await request(.list(ListKinds.notifications(named: named)))
            guard case .text(let text) = reply else { return nil }
            if named { listNamesKinds = true }
            return ListNotices.reading(text)
        } catch BridgeFailure.remote(let why) where named && ListKinds.refusesKinds(why) {
            listNamesKinds = false
            return await notices()
        } catch {
            return nil
        }
    }

    /// Mark All Read, of the kinds this phone shows; the computer's words
    /// where it refused.
    func readAllNotices() async -> String? {
        let named = listNamesKinds != false
        let why = await list(ListKinds.readAll(named: named))
        guard let why, named, ListKinds.refusesKinds(why) else { return why }
        listNamesKinds = false
        return await list(ListKinds.readAll(named: false))
    }
}

/// What holds of a project in every list of its computer, by the word of its
/// setting there: it stands before the others, or it was taken out.
enum ProjectFlag: String {
    case pinned, archived
}

/// The times a row can be snoozed until, as the window offers them.
enum SnoozeChoice: CaseIterable, Identifiable {
    case hour, threeHours, evening, tomorrow, nextWeek
    var id: Self { self }

    var title: LocalizedStringResource {
        switch self {
        case .hour: "In 1 Hour"
        case .threeHours: "In 3 Hours"
        case .evening: "This Evening"
        case .tomorrow: "Tomorrow"
        case .nextWeek: "Next Week"
        }
    }

    /// The second it ends, by this phone's calendar, from `now`; nil where
    /// it is no choice now (this evening, once it is evening).
    func until(from now: Date = .now, calendar: Calendar = .current) -> Date? {
        switch self {
        case .hour: return now.addingTimeInterval(3600)
        case .threeHours: return now.addingTimeInterval(3 * 3600)
        case .evening:
            guard let six = calendar.date(bySettingHour: 18, minute: 0, second: 0, of: now), six > now.addingTimeInterval(1800)
            else { return nil }
            return six
        case .tomorrow:
            guard let day = calendar.date(byAdding: .day, value: 1, to: now) else { return nil }
            return calendar.date(bySettingHour: 9, minute: 0, second: 0, of: day)
        case .nextWeek:
            var monday = DateComponents()
            monday.weekday = 2
            monday.hour = 9
            return calendar.nextDate(after: now, matching: monday, matchingPolicy: .nextTime)
        }
    }

    /// Seconds from now, as `snooze ROW +SECONDS` takes them.
    func seconds(from now: Date = .now) -> Int? {
        until(from: now).map { max(60, Int($0.timeIntervalSince(now).rounded())) }
    }
}

/// What a row of the list can be put as, and what was done, with Undo.
@MainActor @Observable
final class ListMarking {
    /// Each computer's pull requests by their workspaces (0.29).
    var pulls: [UUID: [String: PullNote]] = [:]
    /// What was done last, said at the list's foot for a moment, with Undo.
    struct Said: Identifiable {
        let id = UUID()
        let words: String
        let undo: (() -> Void)?
        /// It stands until it is taken away, not for a moment.
        var lasts = false
        /// It says what a person does next, and stands long enough to do it.
        var next = false
    }
    var said: Said?

    /// Says `words` at the list's foot; where they `last`, until what this
    /// gives back is called.
    func say(_ words: String, lasts: Bool, undo: (() -> Void)?) -> () -> Void {
        let undo = undo.map { undo in
            { [weak self] in
                self?.said = nil
                undo()
            }
        }
        let now = Said(words: words, undo: undo, lasts: lasts)
        said = now
        return { [weak self] in if self?.said?.id == now.id { self?.said = nil } }
    }

    /// The pull request a row has a mark for: of several repositories that
    /// of the one that needs a look first.
    func pull(of row: ProjectWorkspace, on computer: UUID) -> PullNote? {
        guard let notes = pulls[computer] else { return nil }
        return PullNote.first(of: Projects.ids(of: row).compactMap { notes[$0.word] })
    }

    func act(_ host: Computer, _ words: [String], done: String, undo: [String]?) {
        act(done: done, { await host.list(words) }, undo: undo.map { words in { await host.list(words) } })
    }

    /// Does it, and says that it was, with the way back; or the computer's
    /// words where it refused, as each of the two gives them.
    private func act(
        done: String?, _ change: @escaping () async -> String?, undo: (() async -> String?)?
    ) {
        Task { [weak self] in
            if let refused = await change() {
                self?.said = Said(words: refused, undo: nil)
                return
            }
            guard let done else { return }
            self?.said = Said(
                words: done,
                undo: undo.map { back in
                    { [weak self] in
                        self?.said = nil
                        Task { [weak self] in
                            if let refused = await back() { self?.said = Said(words: refused, undo: nil) }
                        }
                    }
                })
        }
    }

    /// Pins a project before the others or archives it out of the lists, or
    /// takes that back, for every device of its computer. `done`: what is
    /// said of it, nothing where the list shows it; with Undo where it went.
    func flag(_ host: Computer, _ root: String, _ flag: ProjectFlag, _ on: Bool, done: String? = nil) {
        act(done: done, { await host.set(root, flag, on) }, undo: on ? { await host.set(root, flag, false) } : nil)
    }

    func done(_ host: Computer, _ row: MarkedRow) {
        act(host, ["done", row.word], done: String(localized: "Marked done."), undo: ["restore", row.word])
    }

    func snooze(_ host: Computer, _ row: MarkedRow, _ choice: SnoozeChoice) {
        guard let seconds = choice.seconds() else { return }
        let until = Clock.time(Date.now.addingTimeInterval(TimeInterval(seconds)))
        act(
            host, ["snooze", row.word, "+\(seconds)"], done: String(localized: "Snoozed until \(until)."),
            undo: ["restore", row.word])
    }

    func archive(_ host: Computer, _ row: MarkedRow) {
        act(
            host, ["archive", row.word], done: String(localized: "Archived. Its folder and Terminals stay as they are."),
            undo: ["restore", row.word])
    }

    func restore(_ host: Computer, _ row: MarkedRow, words: String) {
        act(host, ["restore", row.word], done: words, undo: nil)
    }

    func mute(_ host: Computer, _ row: MarkedRow, _ on: Bool) {
        act(
            host, ["mute", row.word, on ? "on" : "off"],
            done: on ? String(localized: "Its notifications are muted.") : String(localized: "Its notifications ring again."),
            undo: ["mute", row.word, on ? "off" : "on"])
    }
}

/// The items of a row's menu that put it away or bring it back. In a menu
/// the three ways to put it away stand in one row at its top.
struct RowMarkItems: View {
    let host: Computer
    let row: MarkedRow
    let marking: ListMarking
    /// In one row, as a menu has them; apart, as VoiceOver's actions.
    var grouped = true
    /// Asks beside the row until when it is snoozed.
    let snooze: () -> Void

    var body: some View {
        if host.keepsList {
            Offered(
                put: host.putAway(row), mark: host.mark(row), host: host, row: row, marking: marking, grouped: grouped,
                snooze: snooze
            )
            .equatable()
        }
    }

    /// Kept apart from what else the list is told, as a press on an open menu
    /// is lost where it is made anew meanwhile.
    private struct Offered: View, Equatable {
        let put: PutAway?
        let mark: RowMark?
        let host: Computer
        let row: MarkedRow
        let marking: ListMarking
        let grouped: Bool
        let snooze: () -> Void

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.put == b.put && a.mark == b.mark && a.host === b.host && a.row == b.row && a.grouped == b.grouped
        }

        var body: some View {
            switch put {
            case .done?:
                Button("Mark as Not Done", systemImage: "arrow.uturn.backward") {
                    marking.restore(host, row, words: String(localized: "Back in the list."))
                }
                if mark?.why == .merged {
                    Text("Done when its pull request was merged")
                } else if mark?.why == .untouched {
                    Text("Done when it was left untouched")
                }
            case .snoozed?:
                if case .snoozed(let until)? = mark?.put {
                    Text("Snoozed until \(ProfileWords.when(until, now: host.clockNow))")
                }
                Button("Bring Back Now", systemImage: "arrow.uturn.backward") {
                    marking.restore(host, row, words: String(localized: "Back in the list."))
                }
            case .archived?:
                Button("Restore", systemImage: "tray.and.arrow.up") {
                    marking.restore(host, row, words: String(localized: "Restored to the list."))
                }
            case nil:
                if grouped {
                    ControlGroup { marks }
                } else {
                    marks
                }
            }
        }

        /// Mark as Done, Snooze and, for a workspace, Archive: none of them asks
        /// but Snooze, until when.
        @ViewBuilder private var marks: some View {
            Button("Mark as Done", systemImage: "checkmark.circle") { marking.done(host, row) }
                .accessibilityIdentifier("row-done")
            Button("Snooze", systemImage: "clock", action: snooze)
                .accessibilityIdentifier("row-snooze")
            if row.isWorkspace {
                Button("Archive", systemImage: "archivebox") { marking.archive(host, row) }
                    .accessibilityIdentifier("row-archive")
            }
        }
    }
}

/// Mutes a row's notifications, or lets them ring again.
struct MuteItem: View {
    let host: Computer
    let row: MarkedRow
    let marking: ListMarking

    var body: some View {
        let muted = host.layout.list?.muted.contains(row.word) == true
        Offered(muted: muted, host: host, row: row, marking: marking).equatable()
    }

    /// Kept apart from what else the list is told, as a press on an open menu
    /// is lost where it is made anew meanwhile.
    private struct Offered: View, Equatable {
        let muted: Bool
        let host: Computer
        let row: MarkedRow
        let marking: ListMarking

        nonisolated static func == (a: Self, b: Self) -> Bool {
            a.muted == b.muted && a.host === b.host && a.row == b.row
        }

        var body: some View {
            Button(muted ? "Unmute Notifications" : "Mute Notifications", systemImage: muted ? "bell" : "bell.slash") {
                marking.mute(host, row, !muted)
            }
        }
    }
}

extension MarkedRow {
    /// A workspace's row, which can be archived; an agent's in a project's
    /// own folder cannot.
    var isWorkspace: Bool { if case .workspace = self { true } else { false } }
}

/// What was done last, at the list's foot for a moment, with Undo.
struct ListSaid: View {
    let marking: ListMarking

    var body: some View {
        if let said = marking.said {
            NoticeLine(Text(verbatim: ChatWords.local(said.words)), undoID: "list-undo", undo: said.undo)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("list-said")
                .transition(.move(edge: .bottom).combined(with: .opacity))
                .task(id: said.id) {
                    guard !said.lasts else { return }
                    let stays =
                        said.next ? NoticeLine.next : said.undo == nil ? NoticeLine.shown : NoticeLine.undone
                    try? await Task.sleep(for: stays)
                    if !Task.isCancelled, marking.said?.id == said.id { withAnimation { marking.said = nil } }
                }
        }
    }
}

extension ListMarking {
    /// What the watcher knows of each workspace's pull request on `host`:
    /// read from its notes, never from GitHub.
    func readPulls(_ host: Computer) async {
        if case .success(let answer) = await host.projectAnswer(["pulls"]) {
            pulls[host.id] = PullNote.list(answer)
        }
    }
}

/// How a pull request stands, wherever it is told by its number alone: in the
/// ink of its checks or of how it ended, and as VoiceOver says it.
enum PullMark {
    static func ink(_ note: PullNote) -> Color {
        switch (note.state, note.checks) {
        case ("merged", _): Ink.merged
        case ("closed", _): Ink.tertiary
        case _ where note.conflict || note.checks == "failing": Ink.failedText
        case (_, "running"): Ink.waitingText
        case (_, "passing"): Ink.added
        default: Ink.secondary
        }
    }

    static func spoken(_ note: PullNote) -> String {
        var words = [String(localized: "pull request \(String(note.number))"), PullWords.state(note.state)]
        if note.conflict { words.append(String(localized: "conflicts")) }
        if note.state == "open" || note.state == "draft" { words.append(PullWords.checks(note.checks)) }
        return words.joined(separator: ", ")
    }
}
