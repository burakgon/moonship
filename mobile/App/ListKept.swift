import Foundation
import MoonshipBridge

/// What a computer told of its list last, as this device keeps it: a window
/// has every place from its start, before that computer answers. By name and
/// by when the person last wrote there: how anything went, and what was said
/// in it, is not kept.
struct KeptList: Codable, Equatable {
    struct Agent: Codable, Equatable {
        let id: TerminalID
        let name: String
        let mark: String?
        var hue: Int?
        let talks: Bool
        let time: Wrote
        /// It stands first in its project, by a row of its own.
        var pinned: Bool?
        /// Of a Helper: the agent it stands under, if that has a row.
        var under: TerminalID?
    }

    struct Entry: Codable, Equatable {
        /// Its workspace as the computer listed it.
        let item: Data?
        let folder: String
        let terminals: [TerminalID]
        /// It is a piece of work with a row, or rows under it.
        let task: Bool
        let name: String
        let last: TerminalID?
        let pinned: Bool
        let time: Wrote
        let agents: [Agent]
        var helpers: [Agent]?
    }

    struct Drawer: Codable, Equatable {
        /// Its folder; "" for what is in no project.
        let root, name, letters: String
        let hue: Int
        let pinned, archived: Bool
        let time: Wrote
        /// By what it stood in the list. None in one that was kept while that
        /// was `time`: its rows say it then.
        var stands: UInt64?
        let entries: [Entry]
    }

    /// None in a list that was kept while a look at a row counted: where its
    /// computer does not tell when they wrote, that one has only when they
    /// looked, and it names a branch as the first conversation on it.
    private(set) var byWrote: Bool? = true
    /// By how many seconds its clock was ahead of this device's.
    let ahead: TimeInterval
    let drawers: [Drawer]
    /// The tabs whose chats are kept, too.
    private(set) var tabs: [KeptTab]?

    /// Without what the person put away there, and without what is only on its
    /// way.
    init(_ drawers: [ListDrawer], tabs: [KeptTab] = []) {
        self.tabs = tabs.isEmpty ? nil : tabs
        ahead = drawers.first?.ahead ?? 0
        self.drawers = drawers.filter { $0.kind == .project || $0.kind == .loose }.map { drawer in
            let shown = drawer.blocks.filter { $0.put == nil || drawer.archived }.flatMap(\.rows)
            let whole = Set(shown.filter { $0.kind == .task || $0.kind == .folder }.map(\.entry))
            func agents(_ rows: [ListRow]) -> Set<TerminalID> {
                Set(
                    rows.compactMap { row in
                        switch row.kind {
                        case .agent(let n): drawer.entries[row.entry].agents[n].id
                        case .helper(let n): drawer.entries[row.entry].helpers[n].id
                        default: nil
                        }
                    })
            }
            let (alone, held) = (agents(shown), agents(shown.filter(\.pinned)))
            return Drawer(
                root: drawer.root, name: drawer.name, letters: drawer.letters, hue: drawer.hue, pinned: drawer.pinned,
                archived: drawer.archived, time: drawer.time, stands: drawer.told { time, _ in time }.stands,
                entries: drawer.entries.enumerated().compactMap { at, entry in
                    let agents = entry.agents.filter { whole.contains(at) || alone.contains($0.id) }
                    let helpers = entry.helpers.filter { alone.contains($0.id) }
                    guard entry.start == nil,
                        entry.place == .own || whole.contains(at) || !agents.isEmpty || !helpers.isEmpty
                    else { return nil }
                    func kept(_ one: ListAgent, under: TerminalID? = nil) -> Agent {
                        Agent(
                            id: one.id, name: one.name, mark: one.mark, hue: one.hue, talks: one.talks, time: one.time,
                            pinned: held.contains(one.id) ? true : nil, under: under)
                    }
                    return Entry(
                        item: entry.row.workspace?.kept, folder: entry.row.folder, terminals: entry.row.terminals,
                        task: !entry.each, name: entry.name, last: entry.last, pinned: entry.pinned, time: entry.time,
                        agents: agents.map { kept($0) },
                        helpers: helpers.isEmpty ? nil : helpers.map { kept($0.agent, under: $0.under) })
                })
        }
    }

    /// The same as it stands in the list of a computer that has not answered.
    @MainActor func drawers(on host: UUID, called place: String, at date: Date = .now) -> [ListDrawer] {
        var computer = ListComputer(rows: [], facts: [:], layout: Sidebar())
        computer.lost = true
        computer.now = UInt64(max(0, date.timeIntervalSince1970 + ahead))
        computer.layout.pins = Set(
            drawers.flatMap(\.entries).flatMap(\.agents).filter { $0.pinned == true }.map(\.id))
        let tells = byWrote == true || drawers.contains { $0.time.wrote > 0 }
        let when = { (time: Wrote) in tells ? time : Wrote(at: time.looked) }
        return drawers.map { kept in
            var drawer = ListDrawer(
                id: ListDrawer.key(host, kept.root), host: host, kind: kept.root.isEmpty ? .loose : .project,
                root: kept.root, name: kept.name, letters: kept.letters, hue: kept.hue, place: place,
                pinned: kept.pinned, archived: kept.archived, lost: true, time: when(kept.time), ahead: ahead,
                shells: kept.stands ?? 0)
            drawer.entries = kept.entries.map { computer.entry($0, in: kept, before: byWrote == nil, when) }
            computer.settle(&drawer)
            return drawer
        }
    }
}

extension ListComputer {
    fileprivate func entry(
        _ kept: KeptList.Entry, in drawer: KeptList.Drawer, before: Bool, _ when: (Wrote) -> Wrote
    ) -> ListEntry {
        let place: ListEntry.Place = drawer.root.isEmpty ? .loose : kept.task ? .task : .own
        let item = kept.item.flatMap(ProjectWorkspace.init(kept:))
        let branch = before && item?.spreads(kept.agents.count(where: \.talks)) == true ? item?.ofBranch : nil
        func row(_ agent: KeptList.Agent) -> ListAgent {
            let time = when(agent.time)
            return ListAgent(
                id: agent.id, mark: agent.mark, maker: agent.mark.map(AgentName.title), hue: agent.hue,
                name: agent.name, line: "", age: Self.ago(time.wrote, now: now), time: time, state: .quiet,
                talks: agent.talks)
        }
        let time = when(kept.time)
        var entry = ListEntry(
            row: Projects.Row(workspace: item, folder: kept.folder, terminals: kept.terminals), place: place,
            root: drawer.root, project: drawer.name, name: branch.map(ReviewSource.visible) ?? kept.name,
            letters: drawer.letters, hue: drawer.hue, last: kept.last, pinned: kept.pinned, lifted: drawer.pinned,
            archived: drawer.archived, agents: kept.agents.map { row($0) },
            helpers: (kept.helpers ?? []).map { ListHelper(agent: row($0), under: $0.under) }, time: time,
            state: .quiet)
        // The conversations of a branch each say it themselves.
        entry.age = entry.spreads ? nil : Self.ago(time.wrote, now: now)
        return entry
    }
}

/// The lists of all computers as they told them last, each in a file of its
/// own: protected as what is written on this device is, and in no backup.
@MainActor enum KeptLists {
    nonisolated static let folder = URL.applicationSupportDirectory.appending(
        path: "Lists", directoryHint: .isDirectory)
    /// Those that were read, or kept in this run.
    private static var known = [UUID: KeptList?]()

    nonisolated private static func file(_ host: UUID) -> URL { folder.appending(path: host.uuidString + ".json") }

    static func of(_ host: UUID) -> KeptList? {
        if let known = known[host] { return known }
        let read = (try? Data(contentsOf: file(host))).flatMap { try? JSONDecoder().decode(KeptList.self, from: $0) }
        known[host] = .some(read)
        return read
    }

    static func keep(_ list: KeptList, of host: UUID) {
        guard of(host) != list else { return }
        known[host] = list
        guard let data = try? JSONEncoder().encode(list) else { return }
        ChatOutbox.disk.async {
            var root = folder
            var values = URLResourceValues()
            try? FileManager.default.createDirectory(at: root, withIntermediateDirectories: true)
            values.isExcludedFromBackup = true
            try? root.setResourceValues(values)
            try? data.write(to: file(host), options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
        }
    }

    static func forget(_ host: UUID) {
        known[host] = .some(nil)
        ChatOutbox.disk.async { try? FileManager.default.removeItem(at: file(host)) }
    }

    /// As if the app had just been opened: what is kept is read again.
    static func reread() {
        ChatOutbox.disk.sync {}
        known = [:]
    }
}
