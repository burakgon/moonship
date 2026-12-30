import Foundation
import MoonshipBridge

/// What goes on in a workspace or a Terminal, by how much it asks of the
/// person. The same order as the desktop's.
enum WorkspaceState: Int, Comparable {
    /// `plan`: its conversation waits for its plan, which goes on by itself
    /// or could; `planNeedsYou`: nothing goes on without the person (0.29).
    /// Neither is a failure. In the window's order of what asks most.
    /// `asleep`: its agent was put to sleep. The least of all, so that
    /// whoever is awake beside it is told of first.
    case asleep, quiet, waking, plan, done, working, planNeedsYou, waiting, failed
    static func < (a: Self, b: Self) -> Bool { a.rawValue < b.rawValue }

    /// Nothing goes on, and nothing is asked: a row has no sign for it.
    var rests: Bool { self == .asleep || self == .quiet }
    /// Something is said to the person with it: the second line of a row.
    var tells: Bool { [.waiting, .done, .failed, .plan, .planNeedsYou].contains(self) }
    /// It is the person's turn: a press leads there.
    var wants: Bool { [.waiting, .failed, .planNeedsYou, .done].contains(self) }
}

/// What the list knows of one computer: its workspaces, Terminals and
/// Sidebar as they came, and what this phone remembers of them. The rows
/// are made from this alone (`sidebar/list.rs` on the desktop), so that
/// the tests and the page show the same.
@MainActor struct ListComputer {
    /// Its workspaces, in its order, each with its Terminals in the order
    /// of their tabs.
    var rows: [Projects.Row]
    /// The folders in no project that something runs in, in the same way.
    var loose: [Projects.Row] = []
    /// The projects that are on their way there, and how much of each is
    /// there, in percent, by its id.
    var coming: [ComingProject] = []
    var arrived: [String: Int] = [:]
    var facts: [TerminalID: Facts]
    var layout: Sidebar
    /// The Terminal open here.
    var selected: TerminalID?
    /// Those that a person marked as unread.
    var marked = Set<TerminalID>()
    var starts: [Starting] = []
    /// What a project is called here, by its folder, where two of one name
    /// need more to tell them apart.
    var names: [String: String] = [:]
    /// The Terminal used last in each workspace.
    var last: [Data: TerminalID] = [:]
    /// The account, whose home is told as `~`.
    var user = ""
    /// The Terminals started through another profile than their agent's
    /// own, with that profile's title (0.25): said where the maker's name
    /// would be.
    var profiles: [TerminalID: String] = [:]
    /// The colours of the profiles that have one, by the id of each, and the
    /// profile new work starts with, by the folder of its project and by ""
    /// that of every project that chose none: an agent in another one has its
    /// mark in that one's colour.
    var colours: [String: Int] = [:]
    var usual: [String: String] = [:]
    /// It does not answer: how anything goes there nobody knows.
    var lost = false
    var words = ChatWords.shared
    /// The computer's clock now, where it told one: whether a plan's reset
    /// passed is told by it. And by how many seconds it is ahead of this
    /// device's.
    var now: UInt64?
    var ahead: TimeInterval = 0

    private static let shells: Set<String> = [
        "sh", "bash", "zsh", "fish", "dash", "ksh", "mksh", "tcsh", "csh", "nu", "elvish", "xonsh", "pwsh",
    ]

    static func state(_ facts: Facts?, unseen: Set<TerminalID>, plan: PlanStop? = nil, now: UInt64? = nil)
        -> WorkspaceState
    {
        guard let facts, facts.exitStatus == nil else { return .quiet }
        // An answer or a failure nobody looked at keeps its sign, as of any
        // agent; the moon comes once it was read.
        let unread = facts.status == "error" || facts.status == "done" && unseen.contains(facts.id)
        switch facts.sleep {
        case .asleep where !unread: return .asleep
        case .waking: return .waking
        case .notWoken: return .failed
        default: break
        }
        guard !facts.status.isEmpty || facts.questions > 0 else { return .quiet }
        switch facts.attentionStatus {
        case "working": return .working
        case "blocked": return .waiting
        // A plan's stop is no failure: it waits for its plan.
        case "error" where plan != nil:
            return plan?.needsYou(now ?? UInt64(Date.now.timeIntervalSince1970)) == true ? .planNeedsYou : .plan
        case "error": return .failed
        case "done" where unseen.contains(facts.id): return .done
        default: return .quiet
        }
    }

    func state(of id: TerminalID) -> WorkspaceState {
        guard !lost else { return .quiet }
        return ListUnread.sign(
            Self.state(facts[id], unseen: layout.unseen, plan: plan(id), now: now), marked.contains(id))
    }

    /// What its computer told of a Terminal's conversation waiting for its
    /// plan, while its Status is the error a reader of before shows.
    func plan(_ id: TerminalID) -> PlanStop? {
        guard let facts = facts[id], facts.exitStatus == nil, facts.attentionStatus == "error" else { return nil }
        return layout.list?.plans[id]
    }

    /// The home folder of the account as `~`, where it can be told.
    func abbreviate(_ path: String) -> String {
        for home in ["/Users/" + user, "/home/" + user, user == "root" ? "/root" : nil].compactMap({ $0 })
        where !user.isEmpty && (path == home || path.hasPrefix(home + "/")) {
            return "~" + path.dropFirst(home.count)
        }
        return path
    }

    /// One line of what a Terminal's program or agent says. A chat's line is
    /// the engine's, which the engine writes: in the phone's language.
    func says(_ id: TerminalID) -> String {
        guard let facts = facts[id] else { return "" }
        let folder = abbreviate(facts.folder)
        let agent = !facts.status.isEmpty || facts.questions > 0
        if !agent && !facts.conversation {
            // An agent typed to a shell that has reported nothing yet has nothing to say.
            if !facts.app.isEmpty { return "" }
            let shell = facts.name.isEmpty && (facts.title.isEmpty || facts.title == facts.program)
            return shell && Self.shells.contains(facts.program) ? folder : facts.displayName
        }
        if facts.exitStatus != nil { return String(localized: "Ended") }
        // Whatever sign it keeps, one that sleeps says so.
        if facts.sleep.off { return facts.sleepLine(words) }
        // Its plan's stop says the way it waits, whatever its agent said.
        if let plan = plan(id) {
            return PlanStopWords.line(plan, now: now ?? UInt64(Date.now.timeIntervalSince1970), words: words)
        }
        // Its shell holds it stopped with Ctrl-Z (0.29): the computer's own line, in the phone's language.
        if facts.stopped { return words.local(Facts.stoppedJob) }
        let said =
            switch (facts.attentionKind, facts.questions) {
            case ("question", _) where facts.wantsLine != nil: facts.wantsLine ?? ""
            case ("question", 1): String(localized: "There’s a question for you")
            case ("question", 2...): String(localized: "There are questions for you")
            // The computer's words for an agent that asks to trust its folder.
            case _ where facts.message == "Asks whether you trust this folder":
                String(localized: "Asks whether you trust this folder")
            default: facts.message
            }
        let line =
            said.split(whereSeparator: \.isNewline).lazy
            .map { $0.trimmingCharacters(in: .whitespaces) }.first { !$0.isEmpty } ?? ""
        let message = RepositoryWords.ofSetup(line) {
            rows.first { $0.terminals.contains(id) }?.workspace?.repos.map(\.name) ?? []
        }
        if !message.isEmpty {
            // A Terminal's line is its agent's own, which no table knows.
            let local = layout.chats[id] != nil ? words.local(message) : message
            guard local == message else { return local }
            // What an agent asks is a sentence, however it writes it.
            guard state(of: id) == .waiting, let first = message.first else { return message }
            return first.uppercased() + message.dropFirst()
        }
        switch (facts.attentionStatus, facts.attentionKind) {
        // A bell says no more than that.
        case ("blocked", _) where facts.inferred: return String(localized: "Wants your attention")
        case ("blocked", "auth"): return String(localized: "Sign in to continue")
        case ("blocked", "permission"): return String(localized: "Needs your approval")
        case ("blocked", _): return String(localized: "Needs your answer")
        case ("error", _): return String(localized: "Stopped with an error")
        default: return facts.displayName.isEmpty ? folder : facts.displayName
        }
    }

    /// Whether a Terminal has a row: the agents, from the moment they are
    /// opened until their tab is closed, and any other program while it
    /// wants the person.
    func followed(_ id: TerminalID) -> Bool {
        guard let facts = facts[id] else { return false }
        return OneName.isAgent(facts) || state(of: id) != .quiet || !lost && layout.unseen.contains(id)
    }

    /// Whether a Helper has a row under its opener: an agent as in a tab of
    /// its own, from the moment it is opened until it is closed, and any other
    /// program also while it runs. Never by what is open here: a row that came
    /// as one went to it, and went as one left, was found by nobody.
    func helperShows(_ id: TerminalID) -> Bool {
        followed(id) || facts[id].map { $0.exitStatus == nil } == true
    }

    /// For how many seconds the agent in a Terminal has been as it is, by
    /// `now` on the computer's clock.
    private func ago(_ id: TerminalID, now: UInt64?) -> Int? {
        layout.since[id].flatMap { Self.ago($0, now: now) }
    }

    /// How many seconds ago that was; nil where it or the clock is not known.
    static func ago(_ time: UInt64, now: UInt64?) -> Int? {
        guard let now, time > 0 else { return nil }
        return Int(clamping: now >= time ? now - time : 0)
    }

    /// When the person last wrote in a Terminal and last looked at it, by the
    /// computer's clock. One that does not tell when they wrote knows when they
    /// were at a row, or since when its agent is as it is: that is the best
    /// there is, and is taken for both.
    private func time(of id: TerminalID) -> Wrote {
        if let told = layout.list?.wrote { return told.rows[.terminal(id)] ?? .never }
        // What is told of a tab is told of the one that all its Helpers go back to.
        var tab = id
        while let opener = layout.parents[tab], opener != id { tab = opener }
        return (layout.list?.touched[.terminal(tab)] ?? layout.since[id]).map(Wrote.init(at:)) ?? .never
    }

    /// And in a workspace: by what is open in it, or where nothing is by itself.
    /// What was closed there counts for it as little as for its project. What
    /// was written to a Helper was written to its agent too, and one that nobody
    /// wrote to was begun by that.
    private func time(of item: ProjectWorkspace?, _ open: [TerminalID]) -> Wrote {
        let last = open.filter { layout.parents[$0] == nil }.map(time(of:)).reduce(Wrote.never) { $0.or(later: $1) }
        guard let row = item.map({ MarkedRow.workspace($0.id.word) }) else { return last }
        guard let told = layout.list?.wrote else { return layout.list?.touched[row].map(Wrote.init(at:)) ?? last }
        let itself = told.rows[row] ?? .never
        guard last.wrote > 0 else { return itself.or(later: last) }
        return Wrote(wrote: last.wrote, looked: max(last.looked, itself.looked))
    }

    /// What the end of a row says: since when it goes as its sign says, else
    /// how long ago the person last wrote there. That they looked at it is
    /// never told.
    private func age(_ state: WorkspaceState, since: Int?, _ time: Wrote, now: UInt64?) -> Int? {
        state.rests ? Self.ago(time.wrote, now: now) : since
    }

    private func mark(_ id: TerminalID) -> String? { facts[id].flatMap(AgentName.maker)?.program }

    /// The maker's name, or the title of the profile it was started through.
    private func maker(_ id: TerminalID) -> String? {
        facts[id].flatMap(AgentName.maker).map { profiles[id] ?? $0.title }
    }

    /// The one name of what is in a Terminal. `item`: the workspace whose
    /// first agent it is, where that has a name of its own.
    private func called(_ id: TerminalID, first item: ProjectWorkspace?) -> String {
        guard let facts = facts[id] else { return "Terminal \(id)" }
        return ReviewSource.visible(OneName.of(facts, first: item, profile: profiles[id]))
    }

    private func agent(_ id: TerminalID, first item: ProjectWorkspace?, in root: String, now: UInt64?) -> ListAgent {
        let (name, state, maker, mark) = (called(id, first: item), state(of: id), maker(id), mark(id))
        var line = facts[id]?.exitStatus != nil ? String(localized: "Ended") : says(id)
        // One that said nothing is told of by its maker's name, if the row
        // does not say that already.
        let silent = line.isEmpty || line == name || line == facts[id]?.displayName
        let said = state.tells && !silent ? line : ""
        if line == name || line.isEmpty { line = maker.flatMap { $0 == name ? nil : $0 } ?? "" }
        let (since, time) = (ago(id, now: now), time(of: id))
        return ListAgent(
            id: id, mark: mark, maker: maker, hue: hue(of: layout.profiles[id] ?? mark, in: root), name: name,
            line: ReviewSource.visible(line), said: ReviewSource.visible(said), ago: since,
            age: age(state, since: since, time, now: now), time: time, state: state,
            talks: facts[id].map(OneName.isAgent) == true,
            stopped: facts[id]?.stopped == true, sleeps: facts[id]?.sleep.off == true)
    }

    /// The colour of a profile, where that is not the one new work starts with
    /// in the project at `root`.
    private func hue(of profile: String?, in root: String) -> Int? {
        profile == usual[root] ?? usual[""] ? nil : profile.flatMap { colours[$0] }
    }

    /// What stands at the head of the row of one that was asked for, and what
    /// that is called: as it will be once it is there.
    private func asked(_ order: StartOrder) -> (head: RowHead, maker: String?) {
        guard !order.agent.isEmpty else { return (.shell, nil) }
        let program = AgentName.mark(order.profile?.agent ?? order.agent)
        let hue = hue(of: order.profile?.id ?? program, in: order.source.root)
        return (
            .agent(AgentName.interactive.contains(program) ? program : nil, hue: hue),
            order.profile?.title ?? AgentName.title(program)
        )
    }

    /// Those a Helper opened, and theirs, in the order of the list.
    private func helpers(of id: TerminalID) -> [TerminalID] {
        // Most have none, and are not looked for among all there are.
        guard layout.parents.values.contains(id) else { return [] }
        let order = layout.ordered
        var found = [TerminalID]()
        var stack = [id]
        while let opener = stack.popLast() {
            let children = order.filter { layout.parents[$0] == opener }
            found += children
            stack += children.reversed()
        }
        return order.filter(found.contains)
    }

    /// The workspaces in the order the computer has them: those of a project
    /// together, its own folder first, then what is on its way there; and
    /// last what is in no project. `now` is the computer's clock, where it
    /// told one.
    func entries(now: UInt64? = nil) -> [ListEntry] {
        let root = { (row: Projects.Row) in row.workspace?.root ?? row.folder }
        var roots = [(root: String, rows: [Projects.Row])]()
        for row in rows {
            if let at = roots.firstIndex(where: { $0.root == root(row) }) {
                roots[at].rows.append(row)
            } else {
                roots.append((root(row), [row]))
            }
        }
        var hues = Computer.hues(of: rows)
        // The colour and the mark a project chose (0.29) stand in for those
        // its name gives.
        var marks = [String: String]()
        var entries = [ListEntry]()
        for (root, rows) in roots {
            let items = rows.compactMap(\.workspace)
            if let hue = items.lazy.compactMap(\.colour).first.flatMap(ProjectHue.index) { hues[root] = hue }
            if let mark = items.lazy.compactMap(\.letters).first { marks[root] = mark }
            let (lifted, archived) = (items.contains(where: \.isPinned), items.contains(where: \.isArchived))
            let sorted = rows.enumerated().sorted {
                (Self.own($0.element), $0.offset) < (Self.own($1.element), $1.offset)
            }
            for (at, row) in sorted.map(\.element).enumerated() {
                // One folder stands for its project: any other is a row under it.
                let own = at == 0 && Self.own(row) < 2
                var entry = entry(row, own ? .own : .task, hue: hues[root] ?? 0, letters: marks[root], now: now)
                (entry.lifted, entry.archived) = (lifted, archived)
                entries.append(entry)
            }
        }
        // One on its way stands where it will be: last of its project.
        for start in starts {
            let source = start.order.source
            var entry = ListEntry(
                row: Projects.Row(workspace: nil, folder: source.root, terminals: []), start: start, place: .task,
                root: source.root, project: ReviewSource.visible(names[source.root] ?? source.project),
                name: ReviewSource.visible(start.name), letters: marks[source.root] ?? Computer.letters(source.project),
                hue: hues[source.root] ?? 0, line: start.failure.map(words.sentences) ?? String(localized: "Starting…"),
                state: start.failure == nil ? .working : .failed)
            entry.said = start.failure == nil ? "" : entry.line
            entry.asked = asked(start.order)
            // It was written as it began, by its computer's clock.
            if now != nil { entry.time = Wrote(at: UInt64(max(0, start.began.timeIntervalSince1970 + ahead))) }
            let last = entries.lastIndex { $0.root == source.root }
            (entry.lifted, entry.archived) = last.map { (entries[$0].lifted, entries[$0].archived) } ?? (false, false)
            entries.insert(entry, at: last.map { $0 + 1 } ?? entries.count)
        }
        entries += loose.map { entry($0, .loose, hue: 0, letters: nil, now: now) }
        // Two names under one project that begin alike keep their ends.
        var first = 0
        while first < entries.count {
            let end = entries[first...].firstIndex { $0.root != entries[first].root } ?? entries.count
            let names = entries[first..<end].flatMap { $0.agents.map(\.name) }
            for at in first..<end {
                for (n, agent) in entries[at].agents.enumerated() {
                    var others = names
                    others.remove(at: others.firstIndex(of: agent.name) ?? 0)
                    entries[at].agents[n].shared = others.map { Self.alike(agent.name, $0) }.max() ?? 0
                }
            }
            first = end
        }
        return entries
    }

    /// How much a workspace is its project's own folder: 0 where it goes by
    /// the project, 1 where it works in that folder or has that name, else 2.
    private static func own(_ row: Projects.Row) -> Int {
        guard let item = row.workspace else { return 0 }
        if item.isProjects { return 0 }
        return item.folder.utf8.elementsEqual(item.root.utf8) || item.name == item.project ? 1 : 2
    }

    /// How many characters two names have in common from the start.
    static func alike(_ a: String, _ b: String) -> Int {
        zip(a, b).prefix { $0 == $1 }.count
    }

    /// The Terminals of a workspace that are there, and those that are its
    /// tabs: a Helper stands under the one that opened it.
    private func open(in row: Projects.Row) -> (all: [TerminalID], tabs: [TerminalID]) {
        let listed = row.terminals.allSatisfy { facts[$0] != nil } ? [] : Set(layout.ordered)
        let open = row.terminals.filter { facts[$0] != nil || listed.contains($0) }
        return (open, open.filter { layout.parents[$0].map { !open.contains($0) } ?? true })
    }

    /// A tab that has no row in the list: a plain Terminal.
    struct Plain: Identifiable, Equatable {
        let id: TerminalID
        let name: String
        let ended: Bool
    }

    /// Those of a workspace, in the order of its tabs.
    func plain(in row: Projects.Row) -> [Plain] {
        open(in: row).tabs.filter { !followed($0) }.map {
            // A bare shell goes by its name: the project is said over it.
            Plain(
                id: $0, name: TabNames.title(called($0, first: nil), folder: ""), ended: facts[$0]?.exitStatus != nil)
        }
    }

    /// An agent at work somewhere, by its own name and not by its tab's.
    struct Worker: Equatable {
        let name: String
        /// It waits for the person.
        let waits: Bool
    }

    /// Who is at work in a folder: the agents of every workspace in it, who
    /// helps them, and those that are on their way there.
    func atWork(in folder: String) -> [Worker] {
        var seen = Set<TerminalID>()
        let open = rows.filter { $0.folder.utf8.elementsEqual(folder.utf8) }.flatMap(\.terminals)
        let there = open.flatMap { [$0] + helpers(of: $0) }.filter { seen.insert($0).inserted }
        let coming = starts.filter {
            $0.failure == nil && !$0.order.agent.isEmpty && [.folder, .row].contains($0.order.place)
                && $0.order.source.folder.utf8.elementsEqual(folder.utf8)
        }
        return there.compactMap { id in
            let state = state(of: id)
            guard state == .working || state == .waiting else { return nil }
            return Worker(name: maker(id) ?? called(id, first: nil), waits: state == .waiting)
        } + coming.map { Worker(name: $0.order.profile?.title ?? AgentName.title($0.order.agent), waits: false) }
    }

    private func entry(
        _ row: Projects.Row, _ place: ListEntry.Place, hue: Int, letters: String?, now: UInt64?
    ) -> ListEntry {
        let (open, tabs) = open(in: row)
        let item = row.workspace
        let root = place == .loose ? "" : item?.root ?? row.folder
        // A program that only rings comes after the agents.
        let talks = tabs.filter { facts[$0].map(OneName.isAgent) == true }
        let rings = tabs.filter { !talks.contains($0) && followed($0) }
        let first = item?.named(in: place, talks: talks.count)
        let agents = (talks + rings).map { agent($0, first: $0 == talks.first ? first : nil, in: root, now: now) }
        let helpers = tabs.flatMap(helpers(of:)).filter(helperShows).map { id in
            var opener = layout.parents[id]
            while let at = opener, !agents.contains(where: { $0.id == at }) { opener = layout.parents[at] }
            return ListHelper(agent: agent(id, first: nil, in: root, now: now), under: opener)
        }
        let project =
            place == .loose
            ? String(localized: "No Project") : ReviewSource.visible(names[root] ?? row.project)
        let spreads = place == .task && item?.spreads(talks.count) == true
        let name =
            switch place {
            case .own: project
            case .loose: ReviewSource.visible(folder(row))
            case .task where spreads: ReviewSource.visible(item?.ofBranch ?? row.project)
            case .task: agents.first { $0.id == talks.first }?.name ?? ReviewSource.visible(item?.name ?? row.project)
            }
        let time = time(of: item, open)
        var entry = ListEntry(
            row: row, place: place, root: root, project: project, name: name,
            letters: letters ?? Computer.letters(row.project), hue: hue,
            last: last[row.id].flatMap { tabs.contains($0) ? $0 : nil } ?? tabs.first,
            front: selected.map(open.contains) == true,
            pinned: row.terminals.contains(where: layout.pins.contains), agents: agents, helpers: helpers,
            time: time, state: .quiet)
        entry.shells = tabs.filter { !followed($0) }.map { self.time(of: $0).wrote }.max() ?? 0
        // A piece of work goes as its agent does. With that one alone the
        // person was there when they were last in any tab of it. The agents of a
        // branch that has several say it themselves.
        let one = entry.one
        if let one { (entry.line, entry.said, entry.ago, entry.state) = (one.line, one.said, one.ago, one.state) }
        if item?.isGone == true && open.isEmpty { entry.said = String(localized: "Its folder is not there.") }
        let its = one.flatMap { agents.count > 1 ? $0.time : nil } ?? time
        entry.age = spreads ? nil : age(entry.state, since: entry.ago, its, now: now)
        return entry
    }

    /// The chat or the Terminal of a project on its way: it works for as long
    /// as that takes, also before it says so itself, and says how far that is.
    func entry(of coming: ComingProject, in row: Projects.Row) -> ListEntry {
        var entry = entry(row, .own, hue: 0, letters: nil, now: now)
        for at in entry.agents.indices {
            if coming.arrives, entry.agents[at].state.rests { entry.agents[at].state = .working }
            guard entry.agents[at].state == .working else { continue }
            entry.agents[at].said = coming.line(arrived[coming.id.word])
        }
        return entry
    }

    /// What a folder in no project is called: as the computer calls it, and
    /// the account's own by the app's word for it.
    private func folder(_ row: Projects.Row) -> String {
        guard abbreviate(row.folder) == "~", row.workspace?.isNamed != true else {
            return row.workspace?.name ?? row.project
        }
        return FolderPath.homeName
    }
}

extension ProjectWorkspace {
    /// It is the folder of its project and has no name but that one's, or
    /// that of its branch, as the computer calls it.
    var isProjects: Bool {
        folder.utf8.elementsEqual(root.utf8)
            && (name == project || name == branch || branch.isEmpty && !sharesFolder)
    }

    /// It works in a folder of its own, and not in its project's.
    var isApart: Bool { !folder.utf8.elementsEqual(root.utf8) }

    /// The branch it is on, by its name: of a piece of work in several
    /// repositories that are no more on one, that of the first.
    var branchOn: String? {
        let its = on.isEmpty && isApart ? repos.first { !$0.branch.isEmpty }?.branch ?? "" : on
        return its.isEmpty ? nil : ReviewSource.visible(its)
    }
    /// The same as a row in a folder of its own says it. Where Git stands on
    /// none, as in the middle of a rebase, it says that, and stays as high.
    var branchSaid: String { branchOn ?? String(localized: "No branch") }

    /// Whether the branch it is on has a row for itself, since several
    /// conversations are on it, each with its own.
    func spreads(_ talks: Int) -> Bool { talks > 1 && isApart && name != project }

    /// What the row of that branch is called: as a person called the work, else
    /// as the branch is.
    var ofBranch: String { isNamed || branch.isEmpty ? name : branch }

    /// Itself where its name says what the first of its `talks` conversations is
    /// at: the first words written for it, or what a person called it. A folder
    /// in no project has only the latter, and what they called a branch that has
    /// several is the branch's own.
    func named(in place: ListEntry.Place, talks: Int) -> ProjectWorkspace? {
        if place == .loose { return isNamed ? self : nil }
        return isProjects || isNamed && spreads(talks) ? nil : self
    }
}

extension Wrote {
    static let never = Wrote(wrote: 0, looked: 0)
    /// Of a computer that does not tell when a person wrote: they were there at
    /// this time, which is taken for it.
    init(at time: UInt64) { self.init(wrote: time, looked: time) }
}

/// The one name of a conversation, wherever it stands: in the list, on its
/// tab and over its chat.
enum OneName {
    /// The name a person gave it, else the title its agent gave it, else the
    /// first words it began with, else its agent's name. `item`: its workspace
    /// where it is the first agent there, whose name is one of these.
    static func of(_ facts: Facts, first item: ProjectWorkspace?, profile: String?) -> String {
        guard facts.name.isEmpty else { return facts.name }
        guard isAgent(facts) else { return facts.displayName }
        if let item, item.isNamed { return item.name }
        if let title = facts.conversationTitle { return title }
        if let item { return item.name }
        if let profile, AgentName.maker(facts) != nil { return profile }
        var bare = facts
        bare.title = ""
        return bare.displayName
    }

    /// An agent, from the moment it is opened until its tab is closed: any
    /// other program is told of only while it wants the person.
    static func isAgent(_ facts: Facts) -> Bool {
        AgentName.maker(facts) != nil || facts.program == "moonship" || facts.conversation
            || !facts.status.isEmpty && !facts.inferred
    }
}

/// An agent in a tab of a workspace, or another program there while it
/// wants the person.
struct ListAgent: Identifiable {
    let id: TerminalID
    /// The program its maker's mark goes by; none for any other.
    let mark: String?
    /// Its maker's name, or its profile's title where it was started
    /// through another profile than its agent's own.
    var maker: String?
    /// The colour of its profile, where that has one and is not the one new
    /// work starts with there.
    var hue: Int?
    let name: String
    /// How much of its name it shares with another one's in its project.
    var shared = 0
    /// What it says, or whose it is.
    let line: String
    /// What it says to the person: the second line of its row.
    var said = ""
    /// For how many seconds it has been as it is, where that is known.
    var ago: Int?
    /// What the end of its row says.
    var age: Int?
    /// When the person last wrote to it and last looked at it, by its
    /// computer's clock.
    var time = Wrote.never
    var state: WorkspaceState
    /// It is an agent, with a conversation; else a program that rings.
    var talks = true
    /// Whether its shell holds it stopped with Ctrl-Z until `fg` (0.29):
    /// more than at rest and no failure; nothing rings for it.
    var stopped = false
    /// It was put to sleep, whatever sign it keeps.
    var sleeps = false
}

/// A Helper, under the agent that opened it.
struct ListHelper: Identifiable {
    let agent: ListAgent
    /// The agent whose row it stands under, if that has one.
    let under: TerminalID?
    var id: TerminalID { agent.id }
}

/// A workspace as the list shows it.
struct ListEntry: Identifiable {
    enum Place {
        /// The project's own folder: its heading stands for it.
        case own
        /// Made for one piece of work.
        case task
        /// In no project.
        case loose
    }

    let row: Projects.Row
    /// One on its way, or one that failed to start, and by whom its row goes
    /// until it is there: a shell is nobody's.
    var start: Starting?
    var asked: (head: RowHead, maker: String?)?
    var id: Data { start.map { Data($0.id.uuidString.utf8) } ?? row.id }
    let place: Place
    /// The folder of its project, "" for none, and what that is called.
    let root, project: String
    /// A piece of work goes by the name of its first agent's conversation,
    /// else by its own, and a branch that has several by the branch's; a folder
    /// in no project by that folder's.
    let name: String
    /// The branches of all its repositories, to find it by.
    var branches: String { row.workspace?.branches.joined(separator: " ") ?? "" }
    let letters: String
    let hue: Int
    /// The Terminal used last in it, or its first; none where nothing is open.
    var last: TerminalID?
    /// The Terminal in front is one of its own.
    var front = false
    /// One of its Terminals is pinned: it stands before the others.
    var pinned = false
    /// Its project is pinned: it stands before the others.
    var lifted = false
    /// Its project was archived: out of the list until those are shown.
    var archived = false
    /// In the order of their tabs, and after the agents what else wants the
    /// person there.
    var agents: [ListAgent] = []
    var helpers: [ListHelper] = []
    /// How its own row goes, what it says, since when it goes so, and what
    /// the row's end says: as the agent that is the piece of work (``one``).
    var line = "", said = ""
    var ago: Int?, age: Int?
    /// When the person last wrote anywhere in it and last looked at it, by
    /// its computer's clock.
    var time = Wrote.never
    /// When they last gave a command to a shell that is open in it: those have
    /// no row.
    var shells: UInt64 = 0
    var state: WorkspaceState

    /// It works in a folder of its own, not in its project's: on a branch of
    /// its own, whose mark and pull request its row tells.
    var apart: Bool { place != .loose && row.workspace?.isApart == true }

    /// How many conversations are in it. A program that is no agent and wants
    /// the person is none.
    private var talks: Int { agents.count(where: \.talks) }

    /// Its row is that of its branch alone, with a row for each of its
    /// conversations one step in under it.
    var spreads: Bool { place == .task && row.workspace?.spreads(talks) == true }

    /// It has no row itself but where nothing is in it: what works in a
    /// project's own folder stands there by itself, each by its own time, also
    /// where several were opened as one piece of work.
    var each: Bool { place != .task || !apart && talks > 1 }

    /// It is work in the project's own folder of which nothing is open any more.
    /// A person who closed it is through with it, and it has no files of its own
    /// that a row would lead to, as a branch has.
    var closed: Bool { place == .task && !apart && start == nil && last == nil }

    /// The agent whose row is that of the workspace itself: a piece of work
    /// goes by its first one, where its row is not its branch's.
    var one: ListAgent? { each || spreads ? nil : agents.first }
}
