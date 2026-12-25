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

    /// Nothing goes on, and nothing is asked.
    var rests: Bool { self == .asleep || self == .quiet }
}

/// What the list knows of one computer: its workspaces, Terminals and
/// Sidebar as they came, and what this phone remembers of them. The rows
/// are made from this alone (`sidebar/list.rs` on the desktop), so that
/// the tests and the page show the same.
@MainActor struct ListComputer {
    /// Its workspaces, in its order, each with its Terminals in the order
    /// of their tabs.
    var rows: [Projects.Row]
    /// The groups a person put its projects in.
    var groups: [ProjectGroup] = []
    var facts: [TerminalID: Facts]
    var layout: Sidebar
    /// The Terminal open here.
    var selected: TerminalID?
    var starts: [Starting] = []
    /// What a project is called here, by its folder, where two of one name
    /// need more to tell them apart.
    var names: [String: String] = [:]
    /// The Terminal used last in each workspace.
    var last: [Data: TerminalID] = [:]
    /// The account, whose home is told as `~`.
    var user = ""
    /// What a computer without Moonship's projects calls its one row.
    var plain: (name: String, aside: String)?
    /// The Terminals started through another profile than their agent's
    /// own, with that profile's title (0.25): said where the maker's name
    /// would be.
    var profiles: [TerminalID: String] = [:]
    var words = ChatWords.shared
    /// The computer's clock now, where it told one: whether a plan's reset
    /// passed is told by it.
    var now: UInt64?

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
        Self.state(facts[id], unseen: layout.unseen, plan: plan(id), now: now)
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
        let named = AgentName.maker(facts) != nil || facts.program == "moonship"
        return named || facts.conversation || !facts.status.isEmpty && !facts.inferred || state(of: id) != .quiet
            || layout.unseen.contains(id)
    }

    /// A Helper is listed while it works, asks something or has an answer
    /// nobody read, and while it is the one open here.
    func helperShows(_ id: TerminalID) -> Bool {
        let facts = facts[id]
        let plain = facts.map { $0.status.isEmpty && !$0.conversation } ?? false
        return selected == id || !state(of: id).rests || layout.unseen.contains(id)
            || facts?.exitStatus == nil && plain
    }

    /// For how long the agent in a Terminal has been as it is, by `now` on
    /// the computer's clock.
    private func ago(_ id: TerminalID, now: UInt64?) -> Int? {
        guard let now, let since = layout.since[id] else { return nil }
        return Int(clamping: now >= since ? now - since : 0)
    }

    private func mark(_ id: TerminalID) -> String? { facts[id].flatMap(AgentName.maker)?.program }

    /// The maker's name, or the title of the profile it was started through.
    private func maker(_ id: TerminalID) -> String? {
        facts[id].flatMap(AgentName.maker).map { profiles[id] ?? $0.title }
    }

    private func name(_ id: TerminalID) -> String {
        let name = facts[id]?.displayName ?? "Terminal \(id)"
        let maker = facts[id].flatMap(AgentName.maker)?.title
        return ReviewSource.visible(name == maker ? self.maker(id) ?? name : name)
    }

    private func agent(_ id: TerminalID, now: UInt64?) -> ListAgent {
        let name = name(id)
        var line = says(id)
        if facts[id]?.exitStatus != nil { line = String(localized: "Ended") }
        // One that said nothing is told of by its maker's name, if the row
        // does not say that already.
        let maker = maker(id)
        if line == name || line.isEmpty {
            line = maker.flatMap { $0 == name ? nil : $0 } ?? ""
        }
        return ListAgent(
            id: id, mark: mark(id), maker: maker, name: name, line: ReviewSource.visible(line), ago: ago(id, now: now),
            state: state(of: id), inferred: facts[id]?.inferred == true, stopped: facts[id]?.stopped == true,
            sleeps: facts[id]?.sleep.off == true)
    }

    /// Those a Helper opened, and theirs, in the order of the list.
    private func helpers(of id: TerminalID) -> [TerminalID] {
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

    /// The workspaces in the order of the list: those of a project together,
    /// its own folder first. Pinned projects come before those that hold a
    /// pinned Terminal, and these before the rest, which stand as the
    /// computer gave them, those of a group together. `now` is the
    /// computer's clock, where it told one.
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
        var lifted = Set<String>()
        var archived = Set<String>()
        let grouped = Dictionary(
            groups.flatMap { group in group.projects.map { ($0, group) } }, uniquingKeysWith: { a, _ in a })
        for (root, rows) in roots {
            let items = rows.compactMap(\.workspace)
            if let hue = items.lazy.compactMap(\.colour).first.flatMap(ProjectHue.index) { hues[root] = hue }
            if let mark = items.lazy.compactMap(\.letters).first { marks[root] = mark }
            if items.contains(where: \.isPinned) { lifted.insert(root) }
            if items.contains(where: \.isArchived) { archived.insert(root) }
        }
        let order = Dictionary(layout.ordered.enumerated().map { ($1, $0) }, uniquingKeysWith: { a, _ in a })
        let pinned = { (row: Projects.Row) in
            row.terminals.filter(layout.pins.contains).compactMap { order[$0] }.min() ?? Int.max
        }
        for at in roots.indices {
            roots[at].rows = roots[at].rows.enumerated().sorted {
                (!Self.own($0.element) ? 1 : 0, pinned($0.element), $0.offset)
                    < (!Self.own($1.element) ? 1 : 0, pinned($1.element), $1.offset)
            }.map(\.element)
        }
        if !layout.pins.isEmpty || !lifted.isEmpty {
            let place = { (project: (root: String, rows: [Projects.Row])) in
                (lifted.contains(project.root) ? 0 : 1, project.rows.map(pinned).min() ?? .max)
            }
            roots = roots.enumerated().map { (place($0.element), $0.offset, $0.element) }
                .sorted { ($0.0.0, $0.0.1, $0.1) < ($1.0.0, $1.0.1, $1.1) }.map(\.2)
        }
        var entries = [ListEntry]()
        for (root, rows) in roots {
            // What holds a pinned Terminal stands by the order of those,
            // also where it is pinned itself.
            let top: ListTop? =
                rows.contains { pinned($0) != .max } ? .terminal : lifted.contains(root) ? .pinned : nil
            for (at, row) in rows.enumerated() {
                // One folder stands for its project: any other is a row under it.
                var entry = entry(row, hue: hues[root] ?? 0, letters: marks[root], own: at == 0 && Self.own(row), now: now)
                (entry.lifted, entry.archived) = (lifted.contains(root), archived.contains(root))
                (entry.top, entry.group) = (top, grouped[root])
                entries.append(entry)
            }
        }
        // The tab of each agent, with all that is beside it in a Split.
        var tabs = [TerminalID: (place: Int, pinned: Bool)]()
        for (place, tab) in layout.rows.enumerated() {
            let ids = tab.ids
            let pinned = ids.contains(where: layout.pins.contains)
            for id in ids { tabs[id] = (place, pinned) }
        }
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
                    entries[at].agents[n].tab = tabs[agent.id]?.place
                    entries[at].agents[n].pinned = tabs[agent.id]?.pinned == true
                }
            }
            first = end
        }
        // One on its way stands where it will be: last of its project.
        for start in starts {
            let source = start.order.source
            var entry = ListEntry(
                row: Projects.Row(workspace: nil, folder: source.root, terminals: []), start: start,
                root: source.root, project: ReviewSource.visible(names[source.root] ?? source.project),
                name: ReviewSource.visible(start.name), aside: ReviewSource.visible(source.project),
                letters: marks[source.root] ?? Computer.letters(source.project), hue: hues[source.root] ?? 0, own: false,
                closed: false,
                pinned: false, agents: [], helpers: [],
                line: start.failure.map(words.sentences) ?? String(localized: "Starting…"), ago: nil,
                state: start.failure == nil ? .working : .failed, inferred: false, wants: nil)
            let last = entries.lastIndex { $0.root == source.root }
            entry.archived = archived.contains(source.root)
            (entry.top, entry.group) = (last.flatMap { entries[$0].top }, grouped[source.root])
            entries.insert(entry, at: last.map { $0 + 1 } ?? entries.count)
        }
        return entries
    }

    /// Whether a workspace is its project's own folder.
    private static func own(_ row: Projects.Row) -> Bool {
        guard let item = row.workspace else { return true }
        return item.folder.utf8.elementsEqual(item.root.utf8) || item.name == item.project
    }

    /// How many characters two names have in common from the start.
    static func alike(_ a: String, _ b: String) -> Int {
        zip(a, b).prefix { $0 == $1 }.count
    }

    /// The Terminals of a workspace that are there, and those that are its
    /// tabs: a Helper stands under the one that opened it.
    private func open(in row: Projects.Row) -> (all: [TerminalID], tabs: [TerminalID]) {
        let listed = Set(layout.ordered)
        let open = row.terminals.filter { listed.contains($0) || facts[$0] != nil }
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
            Plain(id: $0, name: TabNames.title(name($0), folder: ""), ended: facts[$0]?.exitStatus != nil)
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
            return Worker(name: maker(id) ?? name(id), waits: state == .waiting)
        } + coming.map { Worker(name: $0.order.profile?.title ?? AgentName.title($0.order.agent), waits: false) }
    }

    private func entry(_ row: Projects.Row, hue: Int, letters: String?, own: Bool, now: UInt64?) -> ListEntry {
        let (open, tabs) = open(in: row)
        let last = last[row.id].flatMap { open.contains($0) ? $0 : nil } ?? tabs.first ?? open.first
        // The one that asks most of the person speaks for the workspace. Of
        // two that ask the same, the last used does. Where every agent
        // sleeps one of them does, and not a shell beside it.
        let sleeps = Set(open.filter { state(of: $0) == .asleep })
        let asleep = !sleeps.isEmpty && open.allSatisfy { sleeps.contains($0) || !followed($0) }
        let speaks = open.filter { !asleep || sleeps.contains($0) }
            .max { (state(of: $0), $0 == last ? 1 : 0) < (state(of: $1), $1 == last ? 1 : 0) }
        let agents = tabs.filter(followed).map { agent($0, now: now) }
        let helpers = tabs.flatMap(helpers(of:)).filter(helperShows).map { id in
            let name = name(id)
            let line = says(id)
            var opener = layout.parents[id]
            while let at = opener, !agents.contains(where: { $0.id == at }) { opener = layout.parents[at] }
            return ListHelper(
                id: id, mark: mark(id), under: opener, name: name, line: line == name ? "" : ReviewSource.visible(line),
                state: state(of: id), inferred: facts[id]?.inferred == true)
        }
        let item = row.workspace
        let project = ReviewSource.visible(names[item?.root ?? row.folder] ?? row.project)
        let name: String
        let aside: String
        if let plain {
            (name, aside) = plain
        } else if let item {
            name = own ? project : ReviewSource.visible(item.name)
            aside = own ? ReviewSource.visible(item.on) : project
        } else {
            (name, aside) = (project, "")
        }
        let line = speaks.map(says).flatMap { $0.isEmpty ? nil : $0 } ?? abbreviate(row.folder)
        let asks = speaks.map(state(of:)) ?? .quiet
        return ListEntry(
            row: row, root: item?.root ?? row.folder, project: plain?.name ?? project, name: name, aside: aside,
            letters: letters ?? Computer.letters(row.project), hue: hue, own: own, closed: tabs.isEmpty,
            pinned: row.terminals.contains(where: layout.pins.contains), agents: agents, helpers: helpers,
            line: ReviewSource.visible(line), ago: speaks.flatMap { followed($0) ? ago($0, now: now) : nil },
            state: asks, inferred: speaks.flatMap { facts[$0]?.inferred } == true,
            wants: asks.rests || asks == .waking || asks == .working ? nil : speaks)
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
    let name: String
    /// How much of its name it shares with another one's in its project.
    var shared = 0
    let line: String
    /// For how many seconds it has been as it is, where that is known.
    let ago: Int?
    let state: WorkspaceState
    let inferred: Bool
    /// Whether its shell holds it stopped with Ctrl-Z until `fg` (0.29):
    /// more than at rest and no failure; nothing rings for it.
    var stopped = false
    /// It was put to sleep, whatever sign it keeps.
    var sleeps = false
    /// Which of the computer's tabs it is in, by their order: those of a
    /// Split are in one. None where another Terminal opened it.
    var tab: Int?
    /// Its tab is pinned: it stands before those that are not.
    var pinned = false
    /// Whether there is something for the second line of its row.
    var says: Bool { !line.isEmpty || ago != nil }
}

/// A Helper at work, under the agent that opened it.
struct ListHelper: Identifiable {
    let id: TerminalID
    let mark: String?
    /// The agent whose row it stands under, if that has one.
    let under: TerminalID?
    let name, line: String
    let state: WorkspaceState
    let inferred: Bool
}

/// A workspace as the list shows it.
struct ListEntry: Identifiable {
    let row: Projects.Row
    /// One on its way, or one that failed to start.
    var start: Starting?
    var id: Data { start.map { Data($0.id.uuidString.utf8) } ?? row.id }
    /// The folder of its project, and what that is called.
    let root, project: String
    let name: String
    /// Its branch, or the project it belongs to.
    let aside: String
    /// The branches of all its repositories, to find it by.
    var branches: String { row.workspace?.branches.joined(separator: " ") ?? "" }
    let letters: String
    let hue: Int
    /// It is the project's own folder, which the project's heading stands
    /// for, and not made for one task.
    let own: Bool
    /// No tab is open: the workspace is saved on the computer.
    let closed: Bool
    let pinned: Bool
    /// Its project is pinned: it stands before the others.
    var lifted = false
    /// Its project was archived: out of the list until those are shown.
    var archived = false
    /// Why its project stands on top of the list, where it does.
    var top: ListTop?
    /// The group its project is in.
    var group: ProjectGroup?
    /// The group whose heading its project stands under. On top of the list
    /// it stands by itself, and is back in its group without its pin.
    var under: ProjectGroup? { top == nil ? group : nil }
    /// In the order of their tabs.
    var agents: [ListAgent]
    let helpers: [ListHelper]
    /// What the one that asks most of the person says, since when, and how
    /// it goes: as if there were no other.
    let line: String
    let ago: Int?
    let state: WorkspaceState
    let inferred: Bool
    /// The one that asks, failed or is done, and speaks for the row: a press
    /// goes to it. None while nothing wants the person.
    let wants: TerminalID?

    /// Whether its agents have rows of their own. A workspace made for a
    /// task is called by what its one agent is at: that needs no second row.
    var spreads: Bool { agents.count > (own ? 0 : 1) }
    /// The agent whose row is the workspace's own.
    var one: ListAgent? { spreads ? nil : agents.first }
    /// Whether the row of a task has a second line: for what its one agent
    /// says, and for news of any other program.
    var says: Bool { one.map(\.says) ?? (agents.isEmpty && !state.rests) }
    /// It works in a folder of its own, not in its project's: what the sign
    /// after a name says, here and in Notifications.
    var apart: Bool { row.workspace.map { !$0.folder.utf8.elementsEqual($0.root.utf8) } ?? false }
}

/// Why a project stands on top of its computer's list.
enum ListTop {
    /// It is pinned, or a Terminal in it is: by the order of those.
    case pinned, terminal
}

/// What a folded project, or a folded group, tells in its heading.
struct ListSum {
    /// The one its sign tells of: an agent, or a start that failed.
    enum Wants {
        case tab(TerminalID, name: String)
        case start(Starting)
    }
    var agents = 0
    var state = WorkspaceState.quiet
    var inferred = false
    /// Where a press on the sign goes: to the one that wants the person. One
    /// that works, or waits for its plan, wants nobody.
    var wants: Wants?
}

/// The rows the list shows, from the top down.
struct ListRow: Identifiable {
    enum Kind: Equatable {
        /// The heading of a group, by the first workspace under it.
        case group
        /// The heading of a project, by its first workspace.
        case project
        /// A workspace made for a task: its row, or its name over its agents.
        case task
        case agent(Int)
        case helper(Int)
        /// The folded line of a project's rows put away, or of the
        /// computer's archived projects: how many.
        case away(PutAway, Int)
    }
    let kind: Kind
    /// The workspace it is of.
    let entry: Int
    /// How far in it stands.
    let deep: Int
    let id: String
    /// Of a group's heading, that group: the project it is listed by may be
    /// on its way out of it.
    var group: ProjectGroup? = nil
    /// Put away: it stands under its project's Done or Snoozed line, or on
    /// the archived page.
    var away: PutAway? = nil
    /// A project's heading right under its group's.
    var close = false
    /// The heading of a project in no group right after a group's rows: a
    /// line over it ends the group, or it would stand there as one of it.
    var endsGroup = false
}

extension ListRow.Kind {
    var isAgent: Bool { if case .agent = self { true } else { false } }
}

/// Where a row was put away, as its project's foot shows it.
enum PutAway: Equatable {
    case done, snoozed, archived
}

/// What the list shows: everything, or only what asks, only what works,
/// only what was archived. The choice is kept.
enum ListShows: String, CaseIterable, Identifiable {
    case all, needsYou, working, archived
    var id: Self { self }

    var title: LocalizedStringResource {
        switch self {
        case .all: "All"
        case .needsYou: "Needs You"
        case .working: "Working"
        case .archived: "Archived"
        }
    }

    /// Whether a row in `state` stands under it.
    func shows(_ state: WorkspaceState) -> Bool {
        switch self {
        case .all, .archived: true
        case .needsYou: state == .waiting || state == .failed || state == .planNeedsYou
        case .working: state == .working || state == .plan
        }
    }
}

/// The page of one computer: its workspaces, and the rows shown of them.
struct ListPage {
    private(set) var entries: [ListEntry]
    private(set) var rows: [ListRow]
    /// The projects and the groups folded here, by their folders and ids.
    private(set) var folded: Set<String>
    /// All there is, is shown: what stands beside another here is what it is
    /// moved past.
    let whole: Bool
    /// The rows of what was archived, which the list has not: no heading
    /// counts them. None where those are what it shows.
    private let gone: Set<String>

    /// What is typed in the search finds projects, workspaces, agents and
    /// Helpers; while it finds, nothing is folded, and no group has a
    /// heading. `computer` is the computer's name, which finds all of it.
    /// `put`: how the computer put a row away, where it did (0.29); `opened`:
    /// the Done and Snoozed lines opened here, by `done-`/`snoozed-` and the
    /// project's folder, and the line of the archived projects by
    /// `archivedLine`; `filter` and `hideDone`, what the list shows.
    init(
        _ entries: [ListEntry], folded: Set<String> = [], search: CommandSearch = CommandSearch(""),
        computer: String = "", found: (TerminalID) -> Bool = { _ in false },
        put: (MarkedRow) -> PutAway? = { _ in nil }, opened: Set<String> = [], filter: ListShows = .all,
        hideDone: Bool = false
    ) {
        self.entries = entries
        self.folded = folded
        whole = search.isEmpty && filter == .all
        guard search.isEmpty else {
            self.rows = Self.found(in: entries, search, computer: computer, found: found)
            gone = []
            return
        }
        var rows = [ListRow]()
        var gone = Set<String>()
        // What stands under the line of the archived projects, and how many
        // they are.
        var archived = (rows: [ListRow](), count: 0, first: 0)
        // The groups whose heading stands.
        var headed = Set<String>()
        var first = 0
        while first < entries.count {
            let end = Self.end(entries, first)
            defer { first = end }
            let head = entries[first]
            var heading = ListRow(kind: .project, entry: first, deep: 0, id: "p" + head.root)
            var shown = [ListRow]()
            var away: [PutAway: [ListRow]] = [:]
            for at in first..<end {
                for (row, put) in Self.marked(entries[at], at, put: put) {
                    if filter == .archived || head.archived {
                        if put == .archived { shown.append(row) }
                    } else if put == .archived {
                        gone.insert(row.id)
                    } else if let put {
                        away[put, default: []].append(row)
                    } else {
                        shown.append(row)
                    }
                }
            }
            if head.archived, filter != .archived {
                if archived.count == 0 { archived.first = first }
                archived.rows += [heading] + (folded.contains(head.root) ? [] : shown)
                archived.count += 1
                continue
            }
            if filter != .all {
                shown = Self.kept(shown, by: filter, in: entries)
                // An archived project is there though nothing is open in it.
                if shown.isEmpty && away.isEmpty && !(filter == .archived && head.archived) { continue }
            }
            if let group = head.under, headed.insert(group.id).inserted {
                rows.append(ListRow(kind: .group, entry: first, deep: 0, id: "g" + group.id, group: group))
            }
            Self.stand(&heading, after: rows.last, in: entries)
            // Folded, a group keeps in sight no more than what needs the
            // person, each row under its project.
            if let group = head.under, folded.contains(group.id) {
                let asks = Self.kept(shown, by: .needsYou, in: entries)
                if !asks.isEmpty { rows += [heading] + (folded.contains(head.root) ? [] : asks) }
                continue
            }
            rows.append(heading)
            guard !folded.contains(head.root) else { continue }
            rows += shown
            for kind in [PutAway.snoozed, .done] where !(hideDone && kind == .done) {
                let put = away[kind] ?? []
                let tasks = put.filter { $0.kind == .task || $0.kind.isAgent }.count
                guard tasks > 0 else { continue }
                let key = (kind == .done ? "done-" : "snoozed-") + head.root
                rows.append(ListRow(kind: .away(kind, tasks), entry: first, deep: 0, id: key))
                if opened.contains(key) { rows += put }
            }
        }
        // The archived projects, last: one line, until it is opened.
        if archived.count > 0, filter == .all {
            let key = Self.archivedLine(computer)
            rows.append(ListRow(kind: .away(.archived, archived.count), entry: archived.first, deep: 0, id: key))
            if opened.contains(key) { rows += archived.rows }
        }
        self.rows = rows
        self.gone = gone
    }

    /// How a project's heading stands apart from the row above it.
    private static func stand(_ heading: inout ListRow, after last: ListRow?, in entries: [ListEntry]) {
        let under = entries[heading.entry].under
        heading.close = under != nil && last?.kind == .group
        heading.endsGroup =
            under == nil && last.map { $0.kind != .group && entries[$0.entry].under != nil } ?? false
    }

    /// The page as it is while something in it is moved: with these rows of
    /// its own, `root` in this group or in none, and `folding` folded too.
    func arranged(_ rows: [ListRow], putting root: String? = nil, in group: ProjectGroup? = nil, folding: String? = nil)
        -> ListPage
    {
        var page = self
        if let folding { page.folded.insert(folding) }
        if let root {
            for at in entries.indices where entries[at].root == root { page.entries[at].group = group }
        }
        page.rows = rows
        for at in rows.indices where rows[at].kind == .project && !page.entries[rows[at].entry].archived {
            Self.stand(&page.rows[at], after: at > 0 ? page.rows[at - 1] : nil, in: page.entries)
        }
        return page
    }

    /// The rows what is typed finds, each under its project.
    private static func found(
        in entries: [ListEntry], _ search: CommandSearch, computer: String, found: (TerminalID) -> Bool
    ) -> [ListRow] {
        var rows = [ListRow]()
        var first = 0
        while first < entries.count {
            let end = Self.end(entries, first)
            defer { first = end }
            let head = entries[first]
            // A project is found by where it is, too: its computer, its
            // group, its branch and its folder.
            let place = [computer, head.group?.name ?? "", head.own ? head.branches : "", head.root]
                .joined(separator: " ")
            let whole = search.score(head.project, place) != nil
            var shown = [ListRow]()
            for at in first..<end {
                let entry = entries[at]
                let all = Self.rows(of: entry, at)
                let named =
                    !entry.own
                    && search.score(entry.name, "\(computer) \(entry.aside) \(entry.branches) \(entry.row.folder)")
                        != nil
                // A Terminal without a row of its own is found by its workspace's.
                let rowless = entry.row.terminals.contains { id in
                    found(id) && !entry.agents.contains { $0.id == id } && !entry.helpers.contains { $0.id == id }
                }
                if whole || named || rowless && !entry.own {
                    shown += all
                    continue
                }
                let hits = all.filter { row in
                    switch row.kind {
                    case .agent(let n): Self.finds(entry.agents[n], search) || found(entry.agents[n].id)
                    case .helper(let n): Self.finds(entry.helpers[n], search) || found(entry.helpers[n].id)
                    // A task of one agent is that agent's row.
                    case .task: entry.one.map { Self.finds($0, search) || found($0.id) } ?? false
                    case .group, .project, .away: false
                    }
                }
                // The name of a task stands over the agents found in it.
                if let task = all.first, task.kind == .task, !hits.isEmpty, hits.first?.kind != .task {
                    shown.append(task)
                }
                shown += hits
            }
            if whole || !shown.isEmpty {
                rows += [ListRow(kind: .project, entry: first, deep: 0, id: "p" + head.root)] + shown
            }
        }
        return rows
    }

    /// Those of a project's rows that a filter keeps: a task's name over its
    /// agents, too, where one of them is among them.
    private static func kept(_ rows: [ListRow], by filter: ListShows, in entries: [ListEntry]) -> [ListRow] {
        guard filter != .archived else { return rows }
        let names = { (row: ListRow) in row.kind == .task && entries[row.entry].spreads }
        let kept = rows.filter { names($0) || filter.shows(state(of: $0, entries[$0.entry])) }
        return kept.enumerated().filter { n, row in
            !names(row) || kept.dropFirst(n + 1).contains { $0.entry == row.entry }
        }.map(\.element)
    }

    /// What a computer's line of its archived projects goes by among those
    /// opened here.
    static func archivedLine(_ computer: String) -> String { "archived-" + computer }

    /// The rows of a workspace, each with where it was put away: a task's
    /// mark holds for all its rows, an agent's in a project's own folder for
    /// it and its Helpers. An archived project is out of the list with all
    /// that is in it.
    private static func marked(_ entry: ListEntry, _ at: Int, put: (MarkedRow) -> PutAway?) -> [(ListRow, PutAway?)] {
        let all = rows(of: entry, at)
        if !entry.own || entry.archived {
            let mark = entry.archived ? .archived : entry.row.workspace.flatMap { put(.workspace($0.id.word)) }
            return all.map { row in
                var row = row
                row.away = mark
                return (row, mark)
            }
        }
        var under: PutAway?
        return all.map { row in
            var row = row
            switch row.kind {
            case .agent(let n): under = put(.terminal(entry.agents[n].id))
            case .helper(let n): if entry.helpers[n].under == nil { under = nil }
            default: under = nil
            }
            row.away = under
            return (row, under)
        }
    }

    /// How the row goes, for the filter.
    private static func state(of row: ListRow, _ entry: ListEntry) -> WorkspaceState {
        switch row.kind {
        case .agent(let n): entry.agents[n].state
        case .helper(let n): entry.helpers[n].state
        default: entry.state
        }
    }

    private static func finds(_ agent: ListAgent, _ search: CommandSearch) -> Bool {
        // Those that sleep are found by that, in the languages of those who
        // look for them.
        let asleep = agent.sleeps ? " asleep sleeping uykuda uyuyor" : ""
        return search.score(agent.name, "\(agent.line) \(agent.mark.map(AgentName.title) ?? "")\(asleep)") != nil
    }

    private static func finds(_ helper: ListHelper, _ search: CommandSearch) -> Bool {
        search.score(helper.name, "\(helper.line) \(helper.mark.map(AgentName.title) ?? "")") != nil
    }

    /// Where the project of the workspace at `first` ends.
    private static func end(_ entries: [ListEntry], _ first: Int) -> Int {
        entries[first...].firstIndex { $0.root != entries[first].root } ?? entries.count
    }

    /// What a workspace's own row goes by.
    private static func task(_ entry: ListEntry) -> String { "t" + entry.id.base64EncodedString() }

    /// The rows a workspace has under its project's heading.
    private static func rows(of entry: ListEntry, _ at: Int) -> [ListRow] {
        // The agents of a task that has several stand under its name.
        let step = entry.own || !entry.spreads ? 0 : 1
        let helpers = { (under: (ListHelper) -> Bool) in
            entry.helpers.indices.filter { under(entry.helpers[$0]) }.map {
                ListRow(kind: .helper($0), entry: at, deep: step + 1, id: "h\(entry.helpers[$0].id)")
            }
        }
        var rows = [ListRow]()
        if !entry.own {
            rows.append(ListRow(kind: .task, entry: at, deep: 0, id: task(entry)))
        }
        guard entry.spreads else { return rows + helpers { _ in true } }
        for (n, agent) in entry.agents.enumerated() {
            rows.append(ListRow(kind: .agent(n), entry: at, deep: step, id: "a\(agent.id)"))
            rows += helpers { $0.under == agent.id }
        }
        return rows + helpers { $0.under == nil }
    }

    /// The workspaces of the project whose heading is at `first`.
    func project(_ first: Int) -> ArraySlice<ListEntry> { entries[first..<Self.end(entries, first)] }

    /// Whether there is anything under the heading of a project.
    func folds(_ first: Int) -> Bool {
        let block = project(first)
        return block.count > 1 || block.contains { !$0.own || $0.spreads || !$0.helpers.isEmpty }
    }

    /// All that goes on in a project, told as one.
    func sum(_ first: Int) -> ListSum { sum(of: project(first)) }

    /// All that goes on under a group's heading, told as one. What stands on
    /// top of the list tells it there, and what was archived nowhere.
    func sum(of group: ProjectGroup) -> ListSum {
        sum(of: entries.filter { $0.under?.id == group.id && !$0.archived })
    }

    /// Asleep only where every agent there is. What was archived has no row
    /// and is not among them: once its agent asks something, it is back.
    private func sum(of entries: some Sequence<ListEntry>) -> ListSum {
        var sum = ListSum(state: .asleep)
        var told = false
        for entry in entries where !gone.contains(Self.task(entry)) {
            let agents = entry.agents.filter { !gone.contains("a\($0.id)") }
            sum.agents += agents.count
            let all =
                agents.map { ($0.id, $0.name, $0.state, $0.inferred) }
                + entry.helpers.filter { !gone.contains("h\($0.id)") }.map { ($0.id, $0.name, $0.state, $0.inferred) }
            told = told || !all.isEmpty
            for (id, name, state, inferred) in all where state > sum.state {
                (sum.state, sum.inferred) = (state, inferred)
                sum.wants = state.rests || [.waking, .working, .plan].contains(state) ? nil : .tab(id, name: name)
            }
            // A shell at rest beside them says nothing.
            if entry.agents.isEmpty && entry.state > max(sum.state, .quiet) {
                told = true
                (sum.state, sum.inferred) = (entry.state, entry.inferred)
                sum.wants = entry.state == .failed ? entry.start.map(ListSum.Wants.start) : nil
            }
        }
        if !told { sum.state = .quiet }
        return sum
    }
}
