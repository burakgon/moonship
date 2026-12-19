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

    /// A request of the list; the computer's words where it refused.
    func list(_ words: [String]) async -> String? {
        do {
            switch try await request(.list(words)) {
            case .text(let text):
                if ListAnswer.done(text) != nil { return nil }
                return nil
            case .failed(let why): return why
            default: return nil
            }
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
        guard let reply = try? await request(.list(ListKinds.notifications(named: named))) else { return nil }
        switch reply {
        case .text(let text):
            if named { listNamesKinds = true }
            let read = ListNotices.reading(text)
            if let read { inboxUnread = read.unread }
            return read
        case .failed(let why) where named && ListKinds.refusesKinds(why):
            listNamesKinds = false
            return await notices()
        default: return nil
        }
    }

    /// Mark All Read, of the kinds this phone shows.
    func readAllNotices() async {
        let named = listNamesKinds != false
        if let why = await list(ListKinds.readAll(named: named)), named, ListKinds.refusesKinds(why) {
            listNamesKinds = false
            _ = await list(ListKinds.readAll(named: false))
        }
    }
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
    /// When a row was last swiped: the finger that swiped lifts inside the
    /// row, and that is no tap that opens it.
    @ObservationIgnored var swiped: ContinuousClock.Instant?

    /// Whether a row's tap opens it: not at the end of a swipe.
    func takesTap() -> Bool {
        guard let swiped else { return true }
        return ContinuousClock.now - swiped > .milliseconds(600)
    }
    /// What was done last, said at the list's foot for a moment, with Undo.
    struct Said: Identifiable {
        let id = UUID()
        let words: String
        let undo: (() -> Void)?
    }
    var said: Said?

    func act(_ host: Computer, _ words: [String], done: String, undo: [String]?) {
        Task { [weak self] in
            if let refused = await host.list(words) {
                self?.said = Said(words: refused, undo: nil)
                return
            }
            self?.said = Said(
                words: done,
                undo: undo.map { words in
                    { [weak self] in
                        self?.said = nil
                        Task { [weak self] in
                            if let refused = await host.list(words) { self?.said = Said(words: refused, undo: nil) }
                        }
                    }
                })
        }
    }

    func done(_ host: Computer, _ row: MarkedRow) {
        act(host, ["done", row.word], done: String(localized: "Marked Done."), undo: ["restore", row.word])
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

/// The items of a row's menu that put it away or bring it back.
struct RowMarkItems: View {
    let host: Computer
    let row: MarkedRow
    let marking: ListMarking
    /// A workspace can be archived; an agent's row in a project's own folder cannot.
    var archives: Bool { if case .workspace = row { true } else { false } }

    var body: some View {
        if host.keepsList {
            let mark = host.mark(row)
            switch host.putAway(row) {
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
                Button("Wake Now", systemImage: "sun.max") {
                    marking.restore(host, row, words: String(localized: "Back in the list."))
                }
            case .archived?:
                Button("Restore", systemImage: "tray.and.arrow.up") {
                    marking.restore(host, row, words: String(localized: "Restored to the list."))
                }
            case nil:
                Button("Done", systemImage: "checkmark.circle") { marking.done(host, row) }
                    .accessibilityIdentifier("row-done")
                Menu("Snooze", systemImage: "moon.zzz") {
                    ForEach(SnoozeChoice.allCases) { choice in
                        if choice.until() != nil {
                            Button(choice.title) { marking.snooze(host, row, choice) }
                        }
                    }
                }
                .accessibilityIdentifier("row-snooze")
                if archives {
                    Button("Archive (Deletes Nothing)", systemImage: "archivebox") { marking.archive(host, row) }
                        .accessibilityIdentifier("row-archive")
                }
            }
            let muted = host.layout.list?.muted.contains(row.word) == true
            Button(muted ? "Unmute Notifications" : "Mute Notifications", systemImage: muted ? "bell" : "bell.slash") {
                marking.mute(host, row, !muted)
            }
            Divider()
        }
    }
}

/// A row that a swipe moves aside: Done on its leading side, Snooze and
/// Archive on its trailing one. A swipe shows the buttons; a press on one
/// acts. Nothing is deleted by a swipe.
struct SwipeMarks: ViewModifier {
    let host: Computer
    let row: MarkedRow?
    let marking: ListMarking
    var archives = true
    @State private var offset: CGFloat = 0
    @State private var settled: CGFloat = 0
    @State private var snoozing = false
    private let button: CGFloat = 76

    private var trailing: CGFloat { archives ? button * 2 : button }

    func body(content: Content) -> some View {
        if let row, host.keepsList, host.online, host.putAway(row) == nil {
            content
                // An open row closes with a tap, rather than opening.
                .overlay {
                    if offset != 0 { Color.clear.contentShape(.rect).onTapGesture { close() } }
                }
                .offset(x: offset)
                .background(alignment: .leading) {
                    if offset > 0 {
                        action("Done", "checkmark", Ink.done, id: "swipe-done") {
                            close()
                            marking.done(host, row)
                        }
                        .frame(width: max(offset, 0))
                    }
                }
                .background(alignment: .trailing) {
                    if offset < 0 {
                        HStack(spacing: 0) {
                            action("Snooze", "moon.zzz", Ink.working, id: "swipe-snooze") { snoozing = true }
                            if archives {
                                action("Archive", "archivebox", Ink.waiting, id: "swipe-archive") {
                                    close()
                                    marking.archive(host, row)
                                }
                            }
                        }
                        .frame(width: max(-offset, 0))
                    }
                }
                .clipped()
                .simultaneousGesture(
                    DragGesture(minimumDistance: 24, coordinateSpace: .local)
                        .onChanged { drag in
                            guard abs(drag.translation.width) > abs(drag.translation.height) * 1.6 else { return }
                            marking.swiped = .now
                            offset = min(button * 1.4, max(-trailing * 1.2, settled + drag.translation.width))
                        }
                        .onEnded { drag in
                            guard abs(drag.translation.width) > abs(drag.translation.height) * 1.6 else { return }
                            marking.swiped = .now
                            withAnimation(.snappy) {
                                if offset > button * 0.6 {
                                    offset = button
                                } else if offset < -trailing * 0.5 {
                                    offset = -trailing
                                } else {
                                    offset = 0
                                }
                            }
                            settled = offset
                        }
                )
                .confirmationDialog("Snooze until", isPresented: $snoozing, titleVisibility: .visible) {
                    ForEach(SnoozeChoice.allCases) { choice in
                        if choice.until() != nil {
                            Button(choice.title) {
                                close()
                                marking.snooze(host, row, choice)
                            }
                        }
                    }
                    Button("Cancel", role: .cancel) { close() }
                }
        } else {
            content
        }
    }

    private func close() {
        withAnimation(.snappy) { offset = 0 }
        settled = 0
    }

    private func action(_ title: LocalizedStringKey, _ image: String, _ ink: Color, id: String, act: @escaping () -> Void)
        -> some View
    {
        Button(action: act) {
            VStack(spacing: 3) {
                Image(systemName: image).font(.system(size: 17, weight: .semibold))
                Text(title).font(.caption.weight(.semibold)).lineLimit(1).minimumScaleFactor(0.7)
            }
            .foregroundStyle(.white).frame(maxWidth: .infinity, maxHeight: .infinity).background(ink)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier(id)
    }
}

/// What was done last, at the list's foot, with Undo.
struct ListSaid: View {
    let marking: ListMarking
    @Environment(\.theme) private var theme

    var body: some View {
        if let said = marking.said {
            HStack(spacing: 12) {
                Text(verbatim: ChatWords.local(said.words)).font(.subheadline).lineLimit(2)
                Spacer(minLength: 8)
                if let undo = said.undo {
                    Button("Undo", action: undo).font(.subheadline.weight(.semibold))
                        .accessibilityIdentifier("list-undo")
                }
            }
            .padding(.horizontal, 16).frame(minHeight: 48)
            .background(Ink.card, in: .rect(cornerRadius: 14))
            .overlay { RoundedRectangle(cornerRadius: 14).strokeBorder(Ink.rule) }
            .padding(.horizontal, 12).padding(.bottom, 6)
            .transition(.move(edge: .bottom).combined(with: .opacity))
            .task(id: said.id) {
                try? await Task.sleep(for: .seconds(6))
                if !Task.isCancelled, marking.said?.id == said.id { withAnimation { marking.said = nil } }
            }
            .accessibilityIdentifier("list-said")
        }
    }
}

/// The bell of one computer: how many are unread, and its list.
struct ListBell: View {
    let host: Computer
    @State private var open = false

    var body: some View {
        if host.keepsList {
            let unread = Int(host.layout.list?.unread ?? 0)
            Button {
                open = true
            } label: {
                Image(systemName: unread > 0 ? "bell.badge" : "bell").font(.system(size: 16))
                    .foregroundStyle(.primary)
                    .overlay(alignment: .topTrailing) {
                        if unread > 0 {
                            Text(verbatim: unread > 99 ? "99+" : "\(unread)").font(.system(size: 10, weight: .bold))
                                .monospacedDigit().foregroundStyle(.white).padding(.horizontal, 4)
                                .frame(minWidth: 16, minHeight: 16).background(Ink.failed, in: .capsule)
                                .offset(x: 9, y: -8)
                        }
                    }
                    .frame(width: 36, height: 34).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Notifications"))
            .accessibilityValue(unread > 0 ? Text("\(unread) unread") : Text(""))
            .accessibilityIdentifier("list-bell")
            .sheet(isPresented: $open) { NoticesSheet(host: host) }
        }
    }
}

/// The bell's list: newest first, the same in every window and phone of
/// the computer. A press goes where it happened and reads it.
struct NoticesSheet: View {
    let host: Computer
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationStack {
            NoticesList(host: host).sheetTitle("Notifications")
        }
        .fittedSheet()
        .sheetGround(theme.raisedSheet)
        .accessibilityIdentifier("bell-sheet")
    }
}

/// The bell's list itself: in its sheet, and in the Inbox tab (0.31).
struct NoticesList: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @Environment(\.asTab) private var asTab
    @Environment(\.openURL) private var openURL
    @State private var list: ListNotices?
    @State private var failed = false

    var body: some View {
            List {
                if let list {
                    if list.notifications.isEmpty {
                        Text("Nothing yet: what finishes, asks or fails on this computer comes here.")
                            .foregroundStyle(Ink.secondary)
                    }
                    ForEach(list.notifications) { notice in
                        Button {
                            go(notice)
                        } label: {
                            row(notice)
                        }
                        .buttonStyle(.plain)
                        .swipeActions(edge: .leading) {
                            Button(notice.read ? "Unread" : "Read") {
                                Task {
                                    _ = await host.list([notice.read ? "unread" : "read", String(notice.number)])
                                    await load()
                                }
                            }
                            .tint(Ink.working)
                        }
                        .contextMenu {
                            Button(notice.read ? "Mark as Unread" : "Mark as Read") {
                                Task {
                                    _ = await host.list([notice.read ? "unread" : "read", String(notice.number)])
                                    await load()
                                }
                            }
                        }
                    }
                } else if failed {
                    Text("The computer did not answer. Try again.").foregroundStyle(Ink.failed)
                } else {
                    ProgressView()
                }
            }
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button("Mark All Read") {
                        Task {
                            await host.readAllNotices()
                            await load()
                        }
                    }
                    .disabled((list?.unread ?? 0) == 0)
                    .accessibilityIdentifier("bell-read-all")
                }
            }
        .task { await load() }
        // Another window read or posted one: the list anew.
        .onChange(of: host.layout.list?.revision) { Task { await load() } }
    }

    private func load() async {
        if let read = await host.notices() {
            list = read
            failed = false
        } else if list == nil {
            failed = true
        }
    }

    private func row(_ notice: ListNotice) -> some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: Self.symbol(notice.kind)).font(.system(size: 15, weight: .semibold))
                .foregroundStyle(Self.ink(notice.kind)).frame(width: 22).padding(.top, 2)
            VStack(alignment: .leading, spacing: 2) {
                // The two kinds of 0.31 say what they are first.
                if notice.kind == .renewed {
                    Text("A limit renewed").font(.caption.weight(.semibold)).foregroundStyle(Ink.done)
                } else if notice.kind == .resets {
                    Text("A banked reset is about to end").font(.caption.weight(.semibold)).foregroundStyle(Ink.failed)
                }
                HStack(alignment: .firstTextBaseline) {
                    // The Core's words: "Claude Code reached its 5-hour limit", "Checks failed".
                    Text(verbatim: ChatWords.local(notice.title)).font(.body.weight(notice.read ? .regular : .semibold))
                        .lineLimit(2)
                    Spacer(minLength: 6)
                    Text(verbatim: Self.age(notice.at, now: host.clockNow)).font(.footnote).monospacedDigit()
                        .foregroundStyle(Ink.tertiary)
                }
                // "From Terminal 3", "Merged into main. It conflicts with main now.": the Core's words.
                let place = [ChatWords.local(notice.about), ChatWords.sentences(notice.body)].filter { !$0.isEmpty }
                    .joined(separator: " · ")
                if !place.isEmpty {
                    Text(verbatim: place).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(2)
                }
            }
            if !notice.read {
                Circle().fill(Ink.working).frame(width: 8, height: 8).padding(.top, 7)
                    .accessibilityLabel("Unread")
            }
        }
        .padding(.vertical, 4).contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    private func go(_ notice: ListNotice) {
        Task { _ = await host.list(["read", String(notice.number)]) }
        if !asTab { dismiss() }
        if notice.terminal != 0, host.terminals[notice.terminal] != nil {
            fleet.select(host, notice.terminal)
        } else if !notice.workspace.isEmpty,
            let row = host.projects.rows.first(where: { $0.workspace?.id.word == notice.workspace })
        {
            fleet.open(row, on: host)
        }
        if let page = notice.page { openURL(page) }
    }

    static func symbol(_ kind: ListNotice.Kind?) -> String {
        switch kind {
        case .done?: "checkmark.circle"
        case .asks?: "questionmark.bubble"
        case .failed?: "exclamationmark.triangle"
        case .checks?: "checklist"
        case .tasks?: "calendar.badge.clock"
        // A plan's stop is no failure: a clock, in the warning colour.
        case .limit?: "clock"
        // A limit renewed (green), a banked reset about to end (red): ↻ (0.31).
        case .renewed?, .resets?: "arrow.clockwise"
        case nil: "bell"
        }
    }

    static func ink(_ kind: ListNotice.Kind?) -> Color {
        switch kind {
        case .done?, .renewed?: Ink.done
        case .asks?, .limit?: Ink.waitingText
        case .failed?, .resets?: Ink.failed
        default: Ink.secondary
        }
    }

    /// "now", "5 m", "3 h", "2 d", by the computer's clock.
    static func age(_ at: Double, now: UInt64) -> String {
        let seconds = at > 1e11 ? at / 1000 : at
        let ago = max(0, Double(now) - seconds)
        return ConversationAge.words(seconds: Int(ago))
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

/// A pull request's state on its workspace's row: its number, in the ink
/// of its checks or of how it ended.
struct PullMark: View {
    let note: PullNote
    let size: CGFloat

    var body: some View {
        HStack(spacing: 3) {
            Image(systemName: note.state == "merged" ? "arrow.triangle.merge" : "arrow.triangle.pull")
            Text(verbatim: "\(note.number)")
        }
        .font(.system(size: 12 * size, weight: .medium)).monospacedDigit()
        .foregroundStyle(Self.ink(note))
        .padding(.trailing, 6)
        .accessibilityHidden(true)
    }

    static func ink(_ note: PullNote) -> Color {
        switch note.state {
        case "merged": .purple
        case "closed": Ink.tertiary
        default:
            note.conflict || note.checks == "failing"
                ? Ink.failed : note.checks == "running" ? Ink.waitingText : note.checks == "passing" ? Ink.done : Ink.secondary
        }
    }

    static func spoken(_ note: PullNote) -> String {
        var words = [String(localized: "pull request \(note.number)"), PullWords.state(note.state)]
        if note.conflict { words.append(String(localized: "conflicts")) }
        if note.state == "open" || note.state == "draft" { words.append(PullWords.checks(note.checks)) }
        return words.joined(separator: ", ")
    }
}
