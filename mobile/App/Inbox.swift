import MoonshipBridge
import SwiftUI

// MARK: - What the computers told

/// A computer's notifications by what they are of: each tab, pull request
/// and task once, its newest word in front, however often it spoke. Every
/// notification not read yet is behind one of them, so what the page
/// counts is what it shows.
struct InboxNews: Equatable {
    enum Subject: Hashable {
        /// A Terminal: its agent, or a scheduled task's run there.
        case tab(TerminalID)
        /// A pull request, by its address.
        case pull(String)
        /// A scheduled task whose run left no Terminal, by its name.
        case task(String)
        /// One that stands for itself.
        case alone(UInt64)
    }

    struct Item: Identifiable, Equatable {
        let subject: Subject
        let newest: ListNotice
        /// Those of it not read yet, newest first.
        fileprivate(set) var unread: [UInt64]
        /// The scheduled task whose run is among them, by its name; empty
        /// where that was not said.
        fileprivate(set) var run: String?
        var id: Subject { subject }
    }

    /// Newest first, as the computer tells them.
    let items: [Item]

    /// `marks`: what the person marked here that the computer's list does
    /// not say yet, by the notification's number.
    init(_ notices: [ListNotice] = [], marks: [UInt64: Bool] = [:]) {
        var items = [Item]()
        var places = [Subject: Int]()
        for notice in notices {
            let subject = Self.subject(of: notice)
            let unread = !(marks[notice.number] ?? notice.read)
            let run = notice.kind == .tasks ? TaskNews(notice)?.name ?? "" : nil
            if let at = places[subject] {
                if unread { items[at].unread.append(notice.number) }
                items[at].run = items[at].run ?? run
            } else {
                places[subject] = items.count
                items.append(Item(subject: subject, newest: notice, unread: unread ? [notice.number] : [], run: run))
            }
        }
        self.items = items
    }

    static func subject(of notice: ListNotice) -> Subject {
        // That an agent made a task is told from the agent's own Terminal:
        // it is of the task, which waits for the person's switch.
        if let news = TaskNews(notice), news.what == .made { return .task(news.name) }
        // What a program in a Terminal posted stands for itself: its title is
        // its own, and says more than whose it is.
        if notice.byProgram { return .alone(notice.number) }
        return switch notice.kind {
        case .checks? where !notice.link.isEmpty: .pull(notice.link)
        case .tasks?:
            notice.terminal != 0
                ? .tab(notice.terminal) : TaskNews(notice).map { .task($0.name) } ?? .alone(notice.number)
        case .done?, .asks?, .failed?, .limit?: notice.terminal != 0 ? .tab(notice.terminal) : .alone(notice.number)
        default: .alone(notice.number)
        }
    }
}

extension ListNotice {
    /// A program in a Terminal posted it, in words of its own: what it is
    /// about says so ("From Terminal 3").
    var byProgram: Bool {
        about == "From a program" || about.wholeMatch(of: /From Terminal [0-9]+/) != nil
    }

    /// The second it came, by its computer's clock.
    var second: Double { at > 1e11 ? at / 1000 : at }
}

/// What a scheduled task's notification says, in its parts.
struct TaskNews: Equatable {
    enum What: Equatable { case made, asks, failed, stopped, switchedOff, didNotStart }
    let name: String
    let what: What

    private static let endings: [(String, What)] = [
        (" asks you something", .asks), (" switched itself off", .switchedOff), (" did not start", .didNotStart),
        (" was stopped", .stopped), (" failed", .failed),
    ]

    init?(_ notice: ListNotice) {
        guard notice.kind == .tasks else { return nil }
        if let (ending, what) = Self.endings.first(where: { notice.title.hasSuffix($0.0) }) {
            name = String(notice.title.dropLast(ending.count))
            self.what = what
        } else if notice.title.hasPrefix("Made by "), let open = notice.body.firstIndex(of: "“"),
            let close = notice.body.range(of: "”, ")
        {
            name = String(notice.body[notice.body.index(after: open)..<close.lowerBound])
            what = .made
        } else {
            return nil
        }
    }
}

/// A computer's notifications as this phone last read them: one source for
/// the page's rows and for the tab's badge.
@MainActor @Observable
final class InboxBook {
    /// nil until the computer's list was read.
    private(set) var news: InboxNews?
    /// The last read did not come.
    private(set) var failed = false
    /// The change of the computer's list it was read at.
    private(set) var revision: UInt64?
    /// What the computer's notes said of its workspaces' pull requests.
    private(set) var pulls = [String: PullNote]()

    private struct Mark {
        /// Which press made it: the answer to an earlier one leaves it be.
        let press: Int
        let read: Bool
        /// The last read asked when the computer had taken it: one asked
        /// after it tells it too.
        var taken: Int?
    }
    @ObservationIgnored private var list = [ListNotice]()
    @ObservationIgnored private var marks = [UInt64: Mark]()
    @ObservationIgnored private var presses = 0
    @ObservationIgnored private var asked = 0
    @ObservationIgnored private var landed = 0

    /// A read goes out: what `take` is told of its answer.
    func ask() -> Int {
        asked += 1
        return asked
    }

    /// The answer to the read `asked`. One that comes after the answer to a
    /// later read is old news.
    func take(_ read: ListNotices?, asked: Int) {
        guard asked > landed else { return }
        guard let read else {
            failed = true
            return
        }
        landed = asked
        failed = false
        list = read.notifications
        revision = read.revision
        marks = marks.filter { $0.value.taken.map { $0 >= asked } ?? true }
        make()
    }

    func take(pulls notes: [String: PullNote]) { pulls = notes }

    /// Marked here, before the computer has it: what `settle` is told once
    /// the computer took it or refused it.
    func mark(_ numbers: [UInt64], read: Bool) -> Int {
        presses += 1
        for number in numbers { marks[number] = Mark(press: presses, read: read) }
        make()
        return presses
    }

    func settle(_ press: Int, taken: Bool) {
        for (number, mark) in marks where mark.press == press {
            if taken { marks[number]?.taken = asked } else { marks[number] = nil }
        }
        make()
    }

    private func make() {
        let news = InboxNews(list, marks: marks.mapValues(\.read))
        if news != self.news { self.news = news }
    }
}

extension Computer {
    /// Reads the notifications anew; whether they came.
    @discardableResult
    func readInbox() async -> Bool {
        let stamp = inbox.ask()
        let read = await notices()
        // Left on the way, as where the list changed again meanwhile: the
        // read that follows tells more.
        guard read != nil || !Task.isCancelled else { return false }
        inbox.take(read, asked: stamp)
        return read != nil
    }

    /// Marks notifications read or unread: at once here, then on the
    /// computer. Its words where it refused, and then they are as before.
    @discardableResult
    func markNotices(_ numbers: [UInt64], read: Bool) async -> String? {
        guard !numbers.isEmpty else { return nil }
        let press = inbox.mark(numbers, read: read)
        for number in numbers {
            if let refused = await list([read ? "read" : "unread", String(number)]) {
                inbox.settle(press, taken: false)
                await readInbox()
                return refused
            }
        }
        inbox.settle(press, taken: true)
        return nil
    }

    /// Mark All Read, of what this phone shows.
    func markAllRead() async -> String? {
        let numbers = inbox.news?.items.flatMap(\.unread) ?? []
        guard !numbers.isEmpty else { return nil }
        let press = inbox.mark(numbers, read: true)
        let refused = await readAllNotices()
        inbox.settle(press, taken: refused == nil)
        if refused != nil { await readInbox() }
        return refused
    }

    /// Whether what a notification is of is muted: it stands in the list,
    /// and counts nowhere.
    func mutes(_ notice: ListNotice) -> Bool {
        guard let muted = layout.list?.muted, !muted.isEmpty else { return false }
        if !notice.workspace.isEmpty,
            muted.contains(projects.row(of: notice.workspace)?.workspace?.id.word ?? notice.workspace)
        {
            return true
        }
        var tab = notice.terminal
        while let opener = layout.parents[tab] { tab = opener }
        return tab != 0 && muted.contains(String(tab))
    }

    /// How many rows of Notifications are not read yet. Before its list was read
    /// it says none; the computer's own count where it cannot be read.
    var inboxUnread: Int {
        guard keepsList else { return 0 }
        guard let news = inbox.news else { return inbox.failed ? Int(layout.list?.unread ?? 0) : 0 }
        return news.items.count { !$0.unread.isEmpty && !mutes($0.newest) }
    }
}

extension Fleet {
    /// What waits unread, for the tab's badge: as many as its list shows.
    var inboxUnread: Int { computers.reduce(0) { $0 + $1.inboxUnread } }

    /// Each connected computer's list as it changes: read anew then.
    var inboxRevisions: [UInt64] {
        computers.filter { $0.keepsList && $0.online }.map { $0.layout.list?.revision ?? 0 }
    }

    /// Reads each list that changed since it was read. One that does not
    /// come is asked again, a few times.
    func readInboxes() async {
        await withDiscardingTaskGroup { group in
            for host in computers
            where host.keepsList && host.online && host.inbox.revision != host.layout.list?.revision {
                group.addTask {
                    for pause in [2, 5, 15] {
                        if await host.readInbox() { return await self.readInboxFacts(host) }
                        if Task.isCancelled { return }
                        try? await Task.sleep(for: .seconds(pause))
                    }
                }
            }
        }
    }

    /// How the pull requests and tasks its notifications are of stand now,
    /// from the computer's own notes, never from GitHub.
    func readInboxFacts(_ host: Computer) async {
        guard host.canInteract, let news = host.inbox.news else { return }
        if host.readsPulls, news.items.contains(where: { if case .pull = $0.subject { true } else { false } }) {
            if case .success(let answer) = await host.projectAnswer(["pulls"]) {
                host.inbox.take(pulls: PullNote.list(answer))
            }
        }
        if news.items.contains(where: { if case .task = $0.subject { true } else { false } }) {
            await taskBook(host).read(host)
        }
    }
}

extension Fleet {
    /// The repository that a notification is of, by its id: as from its row in
    /// the list, and once it is there its project. False where it is neither.
    func openComing(_ word: String, on host: Computer) -> Bool {
        if let coming = host.projects.coming.first(where: { $0.id.word == word }) {
            open(coming, on: host)
        } else if let there = host.projects.row(of: word) {
            open(there, on: host)
        } else {
            return false
        }
        return true
    }
}

// MARK: - The rows

extension PullNote {
    /// It is open and somebody has to see to it: its checks fail, it conflicts
    /// or changes are asked for.
    var waits: Bool {
        (state == "open" || state == "draft") && (checks == "failing" || conflict || review == "changes")
    }
}

/// One row of Notifications: whose it is, what it says, how it stands, and where
/// a touch on it leads.
struct InboxRow: Identifiable, Equatable {
    enum Mark: Equatable {
        /// An agent by its maker's mark; none for any other program.
        case agent(String?)
        case symbol(String)
    }

    /// Where a touch leads: to where it can be answered.
    enum Goes: Equatable {
        case tab(TerminalID)
        /// The workspace of a tab that was closed since.
        case workspace(String)
        /// A repository that did not come, or is still on its way: its page, or
        /// its chat, as from its row in the list.
        case coming(String)
        /// Which repository's, where the workspace has several.
        case pull(workspace: String, repository: Data? = nil, page: URL?)
        case page(URL)
        /// A scheduled task; its id where its computer's tasks were read.
        case task(id: String?, name: String)
        case usage
        /// What it was of is no longer there.
        case gone
        /// It was of nothing that opens.
        case nowhere
    }

    /// By its computer and what it is of: the same row through everything
    /// that is said of it.
    let id: String
    let computer: UUID
    let mark: Mark
    let title: String
    /// Its agent works in a folder of its own, not in the project's: signed
    /// as in the agents' list.
    var apart = false
    /// The project it is of; empty for none.
    let place: String
    let line: String
    let sign: StatusGlyph.State
    /// Its sign says how it was: that no longer holds.
    var past = false
    /// Seconds since it came.
    let ago: Int
    /// The numbers of what is not read yet of it.
    let unread: [UInt64]
    /// The newest of it, to be marked unread again; none where the computer
    /// would take that back at once, as of a tab the person saw.
    var again: UInt64?
    let muted: Bool
    /// It cannot go on without the person.
    let waits: Bool
    let goes: Goes

    static func tab(_ computer: UUID, _ id: TerminalID) -> String { "\(computer)-tab-\(id)" }

    /// What waits for the person and then what happened, each newest first.
    static func arranged(_ rows: [InboxRow]) -> (waiting: [InboxRow], happened: [InboxRow]) {
        let sorted = rows.enumerated().sorted { ($0.element.ago, $0.offset) < ($1.element.ago, $1.offset) }.map(
            \.element)
        return (sorted.filter(\.waits), sorted.filter { !$0.waits })
    }
}

/// What the rows of one computer are made from, so that the tests and the
/// page show the same.
struct InboxComputer {
    /// An agent or a Helper of the list: called there as here.
    struct Agent {
        let id: TerminalID
        var mark: String?
        let name, project, line: String
        var ago: Int?
        let state: WorkspaceState
        /// Its workspace has a folder of its own.
        var apart = false
    }

    let id: UUID
    var news = InboxNews()
    var agents = [Agent]()
    /// Every open tab, an agent's or not.
    var tabs = Set<TerminalID>()
    /// Those whose news the person has not seen.
    var unseen = Set<TerminalID>()
    /// The conversations that wait for their plan.
    var plans: [TerminalID: PlanStop] = [:]
    /// Each workspace's project and name, by its id.
    var workspaces: [String: (project: String, name: String)] = [:]
    /// Those with a folder of their own.
    var apart = Set<String>()
    /// Each project's name, by its folder.
    var projects: [String: String] = [:]
    /// The repositories that are on their way there, or did not come and wait
    /// for their person, by their ids.
    var coming = Set<String>()
    /// The repositories of each workspace that names them, by their names.
    var repositories: [String: [String: ProjectID]] = [:]
    /// How each workspace's pull request stood.
    var pulls: [String: PullNote] = [:]
    /// Its scheduled tasks, and when they were read.
    var tasks: (list: [ScheduledTask], at: Double)?
    var mutes: (ListNotice) -> Bool = { _ in false }
    let now: UInt64
    var words = ChatWords.shared

    /// Whether a conversation in `state` cannot go on without the person: a
    /// question, a failure, a plan that ran out with nothing set to go on
    /// at its reset.
    static func waits(_ state: WorkspaceState, plan: PlanStop?, now: UInt64) -> Bool {
        switch state {
        case .waiting, .failed, .planNeedsYou: true
        case .plan: plan.map { $0.caseAt(now) != .goesOn } ?? false
        default: false
        }
    }

    /// A row of whoever waits now, whether or not its notification was
    /// kept, and one of each thing else that was told of.
    func rows() -> [InboxRow] {
        var rows = [InboxRow]()
        var shown = Set<TerminalID>()
        for agent in agents where Self.waits(agent.state, plan: plans[agent.id], now: now) {
            guard shown.insert(agent.id).inserted else { continue }
            let item = news.items.first { $0.subject == .tab(agent.id) }
            let run = runName(agent.id, item)
            rows.append(
                InboxRow(
                    id: InboxRow.tab(id, agent.id), computer: id,
                    mark: run == nil ? .agent(agent.mark) : .symbol("clock"),
                    title: run.flatMap { $0.isEmpty ? nil : $0 } ?? agent.name,
                    apart: run == nil && agent.apart, place: agent.project, line: agent.line, sign: .init(agent.state),
                    ago: agent.ago ?? item.map { ago($0.newest.second) } ?? 0, unread: item?.unread ?? [],
                    muted: item.map { mutes($0.newest) } ?? false, waits: true, goes: .tab(agent.id)))
        }
        for item in news.items {
            switch item.subject {
            case .tab(let terminal): if !shown.contains(terminal) { rows.append(tab(terminal, item)) }
            case .pull(let link): rows.append(pull(link, item))
            case .task(let name): rows.append(task(name, item))
            case .alone: rows.append(alone(item))
            }
        }
        return rows
    }

    private func ago(_ at: Double) -> Int { Int(max(0, min(Double(now) - at, 1e12))) }

    /// The scheduled task whose run a Terminal is, by its name: the
    /// workspace made for the run is called after the task and its day. Empty
    /// where only that it is one is known. A conversation that a task writes
    /// into keeps its own name.
    private func runName(_ terminal: TerminalID, _ item: InboxNews.Item?) -> String? {
        let all = tasks?.list ?? []
        let task = all.first { $0.name == item?.run } ?? all.first { $0.last?.terminal == Int(terminal) }
        if case .conversation? = task?.place { return nil }
        return task?.name ?? item?.run
    }

    private func row(
        _ item: InboxNews.Item, _ key: String, _ mark: InboxRow.Mark, _ title: String, apart: Bool = false,
        place: String, line: String, _ sign: StatusGlyph.State, past: Bool = false, waits: Bool = false,
        again: Bool = true, _ goes: InboxRow.Goes
    ) -> InboxRow {
        InboxRow(
            id: key, computer: id, mark: mark, title: title, apart: apart, place: place == title ? "" : place,
            line: line, sign: sign,
            past: past, ago: ago(item.newest.second), unread: item.unread, again: again ? item.newest.number : nil,
            muted: mutes(item.newest), waits: waits, goes: goes)
    }

    /// What was said, under a name: the notification's words, else what it
    /// is titled.
    private func said(_ notice: ListNotice) -> String {
        notice.body.isEmpty ? words.local(notice.title) : words.sentences(notice.body)
    }

    /// The id of the workspace a notification is of. One of a second
    /// repository has that repository's own.
    private func home(_ notice: ListNotice) -> String {
        if workspaces[notice.workspace] != nil { return notice.workspace }
        return repositories.first { $0.value.values.contains { $0.word == notice.workspace } }?.key ?? notice.workspace
    }

    /// A tab whose agent waits for nobody now, or that was closed.
    private func tab(_ terminal: TerminalID, _ item: InboxNews.Item) -> InboxRow {
        let notice = item.newest
        let agent = agents.first { $0.id == terminal }
        let home = home(notice)
        let workspace = workspaces[home]
        let run = runName(terminal, item)
        let name = [run, agent?.name, workspace?.name, notice.about].compactMap { $0 }.first { !$0.isEmpty }
        let sign: StatusGlyph.State =
            switch notice.kind {
            case .done?: .done
            case .asks?: .question
            case .limit?: .limit
            case .tasks?: Self.sign(TaskNews(notice)?.what)
            default: .failed
            }
        let open = tabs.contains(terminal) || agent != nil
        return row(
            item, InboxRow.tab(id, terminal),
            run == nil ? .agent(agent?.mark ?? Self.maker(notice.title)) : .symbol("clock"),
            name ?? words.local(notice.title), apart: run == nil && (agent?.apart ?? apart.contains(home)),
            place: agent?.project ?? workspace?.project ?? "",
            line: name == nil && notice.body.isEmpty ? "" : said(notice), sign,
            // Its question was answered, its failure left behind.
            past: sign != .done && agent.map { StatusGlyph.State($0.state) } != sign,
            again: !open || unseen.contains(terminal),
            open ? .tab(terminal) : workspace != nil ? .workspace(home) : .gone)
    }

    /// It goes by its own title where the computer's note of it is known, else
    /// by its workspace, and it waits only while that note says it does.
    private func pull(_ link: String, _ item: InboxNews.Item) -> InboxRow {
        let notice = item.newest
        let number = URL(string: link).flatMap { Int($0.lastPathComponent) }
        let home = home(notice)
        let there = repositories[home] ?? [:]
        let own = home == notice.workspace ? nil : there.first { $0.value.word == notice.workspace }
        // The name of a repository there stands before what is said ("server:
        // Merged into main."). Any other belongs to the words, as that of
        // whoever wrote a comment does; the repository is then the one whose
        // request this is.
        let named = (own.map { [$0] } ?? Array(there)).filter { notice.body.hasPrefix("\($0.key): ") }
            .max { $0.key.count < $1.key.count }
        let said = String(notice.body.dropFirst(named.map { $0.key.count + 2 } ?? 0))
        let one = own ?? named ?? there.first { notice.page != nil && pulls[$0.value.word]?.page == notice.page }
        // Each repository of several has a note of its own, and so has the
        // only one in a folder without Git.
        let key = there.isEmpty ? home : one?.value.word
        let note = key.flatMap { pulls[$0] }.flatMap { $0.number == number ? $0 : nil }
        let merged = notice.title == "Merged"
        let waits = !merged && note?.waits == true
        let asks = notice.title == "A review came" || notice.title.hasPrefix("Comments came")
        // Why its agent was not told stands beside what came. A reason that
        // begins with it says it alone.
        let untold = ", and the agent was not told"
        let why = notice.title.hasSuffix(untold) && !said.isEmpty
        let says = said.hasPrefix("The agent was not told")
        let came = says ? String(notice.title.dropLast(untold.count)) : notice.title
        let told = said.isEmpty ? words.local(notice.title) : words.sentences(said)
        let workspace = workspaces[home]
        // The only one goes without its name.
        let several = there.count > 1 ? one : nil
        let short = several.map { RepositoryWords.short($0.key, among: Array(there.keys)) }
        // Without its own title it goes by the name of its work. The project is
        // no title of a request of one of its repositories: in "server #8 web"
        // web would be read as that, or as another one of them.
        let untitled = short != nil && workspace?.name == workspace?.project
        let title = ReviewSource.visible(note?.title ?? "")
        let called = !title.isEmpty ? title : untitled ? "" : workspace?.name ?? notice.about
        let name = [short, number.map { "#\($0)" }, called].compactMap(\.self).filter { !$0.isEmpty }
        let project = workspace?.project ?? ""
        // Of a workspace, or of a repository in it, that is no more: its page
        // of the web is what is left.
        let gone = workspace == nil || !there.isEmpty && one == nil
        return row(
            item, "\(id)-pull-\(link)", .symbol("arrow.triangle.pull"),
            name.isEmpty ? words.local(notice.title) : name.joined(separator: " "),
            // The project's own folder is called as the project is: that once.
            place: project == called ? "" : project,
            line: why ? "\(words.local(came)) · \(told)" : told,
            merged ? .done : asks ? .question : .failed, past: !merged && !waits, waits: waits,
            gone
                ? notice.page.map(InboxRow.Goes.page) ?? .gone
                : .pull(workspace: home, repository: several?.value.key, page: notice.page))
    }

    /// A task's news that left no tab. One an agent made, or that switched
    /// itself off, waits until it is switched on or taken away.
    private func task(_ name: String, _ item: InboxNews.Item) -> InboxRow {
        let notice = item.newest
        let what = TaskNews(notice)?.what
        let task = tasks?.list.first { $0.name == name && (what != .made || !$0.by.isEmpty) }
        let fresh = !item.unread.isEmpty
        let waits: Bool
        if let tasks, tasks.at >= notice.second {
            waits =
                switch what {
                case .made?: task?.waits == true
                case .switchedOff?: task.map { !$0.on && $0.last?.end == "paused" } ?? false
                default: fresh && task != nil
                }
        } else {
            waits = fresh
        }
        var place = ""
        if case .workspace(let folder, _)? = task?.place {
            place = projects[folder] ?? (folder as NSString).lastPathComponent
        }
        let did: String =
            switch what {
            case .stopped?: String(localized: "Stopped")
            case .switchedOff?: String(localized: "Switched itself off")
            case .didNotStart?: String(localized: "Did not start")
            default: String(localized: "Failed")
            }
        return row(
            item, "\(id)-task-\(name)", .symbol("clock"), name, place: place,
            line: what == .made
                ? TaskWords.added(by: String(notice.title.dropFirst("Made by ".count)))
                : [did, notice.body.isEmpty ? "" : said(notice)].filter { !$0.isEmpty }.joined(separator: " · "),
            Self.sign(what), past: !waits, waits: waits, .task(id: task?.id, name: name))
    }

    /// What stands for itself: a plan that renewed, what a program posted.
    private func alone(_ item: InboxNews.Item) -> InboxRow {
        let notice = item.newest
        let home = home(notice)
        let whose = notice.byProgram ? words.local(notice.about) : ""
        let line = [whose, notice.body.isEmpty ? "" : words.sentences(notice.body)].filter { !$0.isEmpty }
        let mark: InboxRow.Mark
        let sign: StatusGlyph.State
        switch notice.kind {
        case .renewed?, .resets?:
            mark = Self.maker(notice.title).map { .agent($0) } ?? .symbol("gauge.with.dots.needle.33percent")
            sign = notice.kind == .renewed ? .done : .limit
        case .checks?: (mark, sign) = (.symbol("checklist"), .idle)
        case .tasks?: (mark, sign) = (.symbol("clock"), .idle)
        default: (mark, sign) = (.symbol("bell"), .idle)
        }
        let goes: InboxRow.Goes =
            if notice.kind == .renewed || notice.kind == .resets {
                .usage
            } else if tabs.contains(notice.terminal) {
                .tab(notice.terminal)
            } else if workspaces[home] != nil {
                .workspace(home)
            } else if coming.contains(home) {
                .coming(home)
            } else if let page = notice.page {
                .page(page)
            } else {
                notice.terminal != 0 || !notice.workspace.isEmpty ? .gone : .nowhere
            }
        // A banked reset in its last day is gone unless the person uses it.
        let waits = notice.kind == .resets && !item.unread.isEmpty
        return row(
            item, "\(id)-\(notice.number)", mark, words.local(notice.title),
            place: workspaces[home]?.project ?? "", line: line.joined(separator: " · "), sign,
            past: sign == .limit && !waits, waits: waits, goes)
    }

    private static func sign(_ what: TaskNews.What?) -> StatusGlyph.State {
        switch what {
        case .made?, .asks?: .question
        case .stopped?: .limit
        default: .failed
        }
    }

    /// The agent a notification names first ("Codex asks you", "Claude Code
    /// · third can work again"), or whose banked reset it tells of.
    static func maker(_ title: String) -> String? {
        AgentName.interactive.first {
            let name = AgentName.title($0)
            return title.hasPrefix(name + " ") || title.contains(" banked reset of \(name) ")
                || title.contains(" banked resets of \(name) ")
        }
    }
}

extension Computer {
    /// What Notifications shows of this computer, from what it told last.
    /// `book`: its scheduled tasks, where they were read.
    func inboxRows(tasks book: TaskBook?) -> [InboxRow] {
        var agents = [InboxComputer.Agent]()
        var apart = Set<String>()
        for entry in entries {
            if entry.apart, let item = entry.row.workspace { apart.insert(item.id.word) }
            for agent in entry.agents {
                agents.append(
                    .init(
                        id: agent.id, mark: agent.mark, name: agent.name, project: entry.project, line: agent.line,
                        ago: agent.ago, state: agent.state, apart: entry.apart))
            }
            for helper in entry.helpers.map(\.agent) {
                agents.append(
                    .init(
                        id: helper.id, mark: helper.mark, name: helper.name, project: entry.project, line: helper.line,
                        ago: helper.ago, state: helper.state))
            }
        }
        var workspaces = [String: (project: String, name: String)]()
        var repositories = [String: [String: ProjectID]]()
        for row in projects.rows {
            guard let item = row.workspace else { continue }
            if !item.repos.isEmpty {
                let named = item.repos.map { ($0.name, $0.id) }
                repositories[item.id.word] = Dictionary(named, uniquingKeysWith: { first, _ in first })
            }
            let project = ReviewSource.visible(projects.projectName(row))
            workspaces[item.id.word] = (project, item.goesByProject ? project : ReviewSource.visible(item.name))
        }
        var names = [String: String]()
        for group in projects.groups { names[String(decoding: group.id, as: UTF8.self)] = projects.projectName(group) }
        var tasks: (list: [ScheduledTask], at: Double)?
        if let book, case .ready(let read) = book.state { tasks = (read.tasks, book.now) }
        return InboxComputer(
            id: id, news: inbox.news ?? InboxNews(), agents: agents, tabs: Set(terminals.keys), unseen: layout.unseen,
            plans: layout.list?.plans ?? [:], workspaces: workspaces, apart: apart, projects: names,
            coming: Set(projects.coming.map(\.id.word)), repositories: repositories, pulls: inbox.pulls, tasks: tasks,
            mutes: { self.mutes($0) }, now: clockNow
        ).rows()
    }
}

// MARK: - The place

/// Notifications: what waits for the person on every computer, then what happened.
/// A touch goes to where it can be answered.
struct InboxPage: View {
    @Environment(Fleet.self) private var fleet
    @Environment(\.openURL) private var openURL
    @Environment(\.scenePhase) private var phase
    /// The computer whose news alone it shows; nil for every one's.
    @State private var only: UUID?
    @State private var said: Said?
    @State private var usage: Computer?
    @State private var seen = false
    /// Ages go on once a minute while the list is seen.
    @State private var minute = Date.now

    /// Those that keep notifications: a computer reached over SSH alone tells
    /// nothing of its agents.
    private var hosts: [Computer] { fleet.computers.filter { $0.profile.mode == .moonship } }
    private var chosen: Computer? { hosts.first { $0.id == only } }
    private var shown: [Computer] { chosen.map { [$0] } ?? hosts }
    private var lone: Computer? { shown.count == 1 ? shown.first : nil }

    var body: some View {
        let _ = minute
        let (waiting, happened) = InboxRow.arranged(shown.flatMap { $0.inboxRows(tasks: fleet.taskBooks[$0.id]) })
        List {
            if !waiting.isEmpty {
                Section {
                    TitleRow(Text(String(localized: "inbox.waiting", defaultValue: "Waiting for you")), first: true)
                    rows(waiting)
                }
            }
            if !happened.isEmpty {
                Section {
                    TitleRow("What happened", first: waiting.isEmpty)
                    rows(happened)
                }
            }
            Section {
                ForEach(shown.filter { $0.online && $0.inbox.failed }) { host in
                    NetLine(
                        .failed, text: Text("\(fleet.computerName(host)) did not answer"),
                        actionTitle: Text("Try Again"),
                        actionID: "inbox-again"
                    ) {
                        Task { if await host.readInbox() { await fleet.readInboxFacts(host) } }
                    }
                    .planeRow()
                }
                if lone == nil {
                    ForEach(shown.away) { AwayLine(host: $0).planeRow() }
                }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .animation(.snappy, value: waiting.map(\.id) + happened.map(\.id))
        .overlay { if waiting.isEmpty && happened.isEmpty { emptiness } }
        .accessibilityIdentifier("inbox-page")
        .pageFoot { PlaceFoot(lone: fleet.workConnects(lone) ? nil : lone, said: $said) }
        .navigationTitle("Notifications").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone) ?? chosen.map { fleet.computerName($0) })
        .toolbar {
            PageMenu {
                Button("Mark All Read", systemImage: "checkmark.circle", action: readAll)
                    .disabled(
                        !shown.contains { host in
                            host.online && host.inbox.news?.items.contains { !$0.unread.isEmpty } == true
                        }
                    )
                    .accessibilityIdentifier("inbox-read-all")
                if hosts.count > 1 {
                    Picker("Computer", selection: Binding(get: { chosen?.id }, set: { only = $0 })) {
                        Text("All Computers").tag(UUID?.none)
                        ForEach(hosts) { Text(verbatim: fleet.computerName($0)).tag(UUID?.some($0.id)) }
                    }
                    .accessibilityIdentifier("inbox-computer")
                }
            }
        }
        .sheet(item: $usage) { UsageSheet(host: $0, name: fleet.computerName($0)) }
        .onAppear { seen = true }
        .onDisappear { seen = false }
        // Nothing runs while the list is not seen. How a pull request stands
        // changes with no notification: it is read again with the minutes.
        .task(id: seen && phase == .active) {
            guard seen && phase == .active else { return }
            while !Task.isCancelled {
                minute = .now
                for host in hosts { await fleet.readInboxFacts(host) }
                let rest = 60 - Date.now.timeIntervalSince1970.truncatingRemainder(dividingBy: 60)
                try? await Task.sleep(for: .seconds(rest))
            }
        }
    }

    private func rows(_ rows: [InboxRow]) -> some View {
        ForEach(rows) { row in
            let host = fleet.computers.first { $0.id == row.computer }
            let several = hosts.count > 1 && chosen == nil
            // The one open beside the list.
            let front =
                fleet.expanded && host != nil && fleet.current === host
                && host?.selected.map { InboxRow.tab(row.computer, $0) } == row.id
            Button {
                if let host { open(row, on: host) }
            } label: {
                InboxLine(row: row, computer: several ? host.map { fleet.computerName($0) } : nil)
                    .opacity(host?.online == true ? 1 : 0.6)
            }
            .buttonStyle(.plain)
            .listRowInsets(EdgeInsets(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
            .listRowSeparator(.hidden)
            .rowFace(lit: front)
            .swipeActions(edge: .trailing, allowsFullSwipe: true) {
                if let host, host.online, !row.unread.isEmpty {
                    Button("Read", systemImage: "checkmark") { mark(row, on: host, read: true) }
                        .tint(Brand.blue).accessibilityIdentifier("inbox-read")
                }
            }
            .contextMenu {
                if let host, host.online {
                    if !row.unread.isEmpty {
                        Button("Mark as Read", systemImage: "checkmark") { mark(row, on: host, read: true) }
                    } else if row.again != nil {
                        Button("Mark as Unread", systemImage: "envelope.badge") { mark(row, on: host, read: false) }
                    }
                }
            }
            .accessibilityAddTraits(front ? .isSelected : [])
            .accessibilityIdentifier("inbox-row-" + row.id.dropFirst(row.computer.uuidString.count + 1))
        }
    }

    @ViewBuilder private var emptiness: some View {
        if let lone, !lone.online {
            // The way to reach it is at the foot.
            if !lone.returns {
                ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
            }
        } else if shown.contains(where: {
            $0.online && $0.inbox.news == nil && !$0.inbox.failed && ($0.keepsList || $0.terminals.isEmpty)
        }) {
            ProgressView()
        } else if shown.contains(where: { $0.online && $0.inbox.failed }) {
            // Said by its line, with the way to ask again.
            EmptyView()
        } else if let old = shown.first(where: \.online), !shown.contains(where: \.keepsList) {
            ContentUnavailableView {
                Label("No notifications yet", systemImage: "bell")
            } description: {
                Text("Update Moonship on \(fleet.computerName(old)) to see its notifications here.")
                    .foregroundStyle(Ink.secondary)
            } actions: {
                UpdateWay(host: old)
            }
        } else if shown.contains(where: \.online) || shown.isEmpty {
            ContentUnavailableView(
                "No notifications yet", systemImage: "bell",
                description: Text("What an agent finishes, asks or fails at is listed here, newest first.")
                    .foregroundStyle(Ink.secondary))
        }
    }

    private func mark(_ row: InboxRow, on host: Computer, read: Bool) {
        let numbers = read ? row.unread : row.again.map { [$0] } ?? []
        Task { if let why = await host.markNotices(numbers, read: read) { say(why) } }
    }

    private func readAll() {
        for host in shown where host.online {
            Task { if let why = await host.markAllRead() { say(why) } }
        }
    }

    private func say(_ words: String) { withAnimation(.snappy) { said = Said(words) } }

    /// Goes to where a row can be answered; what it told is read then.
    private func open(_ row: InboxRow, on host: Computer) {
        if host.online, !row.unread.isEmpty { Task { await host.markNotices(row.unread, read: true) } }
        switch row.goes {
        case .tab(let id):
            fleet.select(host, id)
            if !host.online { fleet.reconnect(host) }
        case .workspace(let word):
            guard let workspace = host.projects.row(of: word) else { return say(Self.gone) }
            fleet.open(workspace, on: host)
            if !host.online { fleet.reconnect(host) }
        case .coming(let word):
            guard fleet.openComing(word, on: host) else { return say(Self.gone) }
            if !host.online { fleet.reconnect(host) }
        case .pull(let word, let repository, let page):
            if let workspace = host.projects.row(of: word), let tab = host.projects.preferred(in: workspace) {
                fleet.open(.pull, of: tab, on: host, in: repository)
                if !host.online { fleet.reconnect(host) }
            } else if let page {
                openURL(page)
            } else {
                say(Self.gone)
            }
        case .page(let page): openURL(page)
        case .task(let known, let name):
            Task {
                let book = fleet.taskBook(host)
                var told = true
                if known == nil { told = await book.read(host) }
                // Left meanwhile: nothing is taken from under the person.
                guard fleet.homeTab == .inbox else { return }
                if let id = known ?? book.tasks.first(where: { $0.name == name })?.id {
                    fleet.openTask(id, on: host)
                } else if book.unreadable {
                    say(ChatWords.sentences(book.warning))
                } else {
                    // Only a list that came tells that it is gone.
                    say(
                        told
                            ? String(localized: "This task is no longer there.")
                            : String(localized: "\(fleet.computerName(host)) did not answer."))
                }
            }
        case .usage: usage = host
        case .gone: say(Self.gone)
        case .nowhere: break
        }
    }

    private static var gone: String { String(localized: "Its tab and its workspace are no longer there.") }
}

/// A row as it stands in the list: the mark of whose it is, its name with
/// its project, what it says, and at its end how it stands and since when.
private struct InboxLine: View {
    let row: InboxRow
    /// Its computer, where the list holds several.
    let computer: String?
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.accessibilityDifferentiateWithoutColor) private var plain
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    private var fresh: Bool { !row.unread.isEmpty }
    private var place: String { [row.place, computer ?? ""].filter { !$0.isEmpty }.joined(separator: " · ") }

    var body: some View {
        let signs = min(scale, 1.5)
        Group {
            if type.isAccessibilitySize {
                // Words this large have the row's whole width, under its signs,
                // which stand nearer to them than to the row above.
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 10) {
                        mark(signs)
                        sign(signs)
                        age
                    }
                    name.lineLimit(2)
                    if !place.isEmpty { caption }
                    if !row.line.isEmpty { line.lineLimit(3) }
                }
                .fixedSize(horizontal: false, vertical: true)
                .frame(maxWidth: .infinity, alignment: .leading).padding(.vertical, 8)
            } else {
                HStack(spacing: 12) {
                    mark(signs).frame(width: 28 * signs)
                    VStack(alignment: .leading, spacing: 2) {
                        HelperLine(gap: 6) {
                            name.lineLimit(1)
                            if !place.isEmpty { caption }
                        }
                        if !row.line.isEmpty { line.lineLimit(1) }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    VStack(alignment: .trailing, spacing: 3) {
                        sign(signs)
                        age
                    }
                    .fixedSize()
                }
            }
        }
        .contentShape(.rect)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: spoken))
    }

    @ViewBuilder private func mark(_ signs: CGFloat) -> some View {
        switch row.mark {
        case .agent(let program): ListMark(program: program, size: 20 * signs).foregroundStyle(.secondary)
        case .symbol(let name):
            Image(systemName: name).font(.system(size: 16 * signs)).foregroundStyle(.secondary).accessibilityHidden(
                true)
        }
    }

    private func sign(_ signs: CGFloat) -> some View {
        StatusGlyph(state: row.sign, size: 20 * signs).grayscale(row.past ? 1 : 0).opacity(row.past ? 0.5 : 1)
    }

    private var age: some View {
        Text(verbatim: ConversationAge.words(seconds: row.ago)).font(.caption).monospacedDigit()
            .foregroundStyle(Ink.tertiary)
    }

    private var line: some View { Text(verbatim: row.line).font(.subheadline).foregroundStyle(ink) }

    private var name: some View {
        HStack(spacing: 6) {
            // Told apart by its shape too, for whom the ink says little.
            if fresh && plain { beside(Circle().fill(Brand.blue).frame(width: 8, height: 8)) }
            if row.apart {
                beside(
                    Image(systemName: "arrow.triangle.branch").font(.caption)
                        .foregroundStyle(fresh ? Ink.secondary : Ink.tertiary))
            }
            Text(verbatim: row.title).font(.body.weight(fresh && plain ? .bold : .medium))
                .foregroundStyle(fresh ? Color.primary : Ink.secondary)
            if row.muted { beside(Image(systemName: "bell.slash").font(.footnote).foregroundStyle(.tertiary)) }
        }
    }

    /// A sign beside the name, in its middle: the line stands on the baseline
    /// of the words, not on the sign's.
    private func beside(_ sign: some View) -> some View {
        sign.alignmentGuide(.firstTextBaseline) { $0.height * 4 }
    }

    private var caption: some View {
        Text(verbatim: place).font(.subheadline).foregroundStyle(Ink.tertiary).lineLimit(1)
    }

    /// Orange for what is asked, red for a failure, while it waits.
    private var ink: AnyShapeStyle {
        switch row.sign {
        case .question where row.waits: AnyShapeStyle(Ink.waitingText)
        case .failed where row.waits: AnyShapeStyle(Ink.failedText)
        default: AnyShapeStyle(Ink.secondary)
        }
    }

    private var spoken: String {
        let state: String? =
            row.past ? nil : row.waits && row.sign == .limit ? WorkspaceState.planNeedsYou.spoken : stands
        return [
            fresh ? String(localized: "Unread") : nil, row.title, place, state, row.line,
            ConversationAge.spoken(seconds: row.ago), row.muted ? String(localized: "Muted") : nil,
        ].compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")
    }

    private var stands: String? {
        switch row.sign {
        case .working: WorkspaceState.working.spoken
        case .question: WorkspaceState.waiting.spoken
        case .done: WorkspaceState.done.spoken
        case .limit: WorkspaceState.plan.spoken
        case .failed: WorkspaceState.failed.spoken
        case .asleep: WorkspaceState.asleep.spoken
        case .waking: WorkspaceState.waking.spoken
        case .idle: nil
        }
    }
}
