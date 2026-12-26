import Foundation
import MoonshipBridge
import Observation

/// What this window's computers told of the MCP servers on them, and what is
/// being changed there. It belongs to the window and not to the page that
/// shows it: a server on its way arrives while another page is open.
///
/// The text a server is handed on with may hold a key. It is never here: only
/// `carry` has it, for as long as it takes to hand it on.
@MainActor @Observable
final class McpServers {
    /// What a computer told last. It stays in sight while it is asked again.
    struct Told: Equatable {
        /// It has a list of servers that a phone may see and change.
        var keeps: Bool
        /// Its Moonship is of before 0.47: it gives no server to others, and
        /// takes a phone that came to it directly for a program.
        var before: Bool
        var list: McpList?
    }

    /// What is being done with a server on a computer.
    enum Deed { case put, remove, tries }

    /// How a server stands on a computer.
    enum Stand: Equatable {
        case goes(Deed)
        case older, away, reading
        case unread(String)
        case missing
        /// Another one of that name, by its address or its command.
        case another(String)
        case there(McpList.Server)

        /// Whether it can be put there or taken away there.
        var switches: Bool {
            switch self {
            case .goes, .missing, .another, .there: true
            case .older, .away, .reading, .unread: false
            }
        }
        var isOn: Bool {
            switch self {
            case .goes(let deed): deed != .remove
            case .another, .there: true
            default: false
            }
        }
    }

    /// Why the last thing done with a server on a computer did not go through.
    enum Refusal: Equatable {
        /// `older`: its Moonship is of before 0.47, which may be why.
        case said(String, older: Bool)
        /// The computer that has it cannot give it to others yet.
        case gives(UUID)
        /// Nor does it while it is not connected.
        case away(UUID)

        /// The computer whose Moonship is to be updated first.
        func updates(on host: UUID) -> UUID? {
            switch self {
            case .said(_, let older): older ? host : nil
            case .gives(let source): source
            case .away: nil
            }
        }
    }

    /// What a person says yes to before a server goes to other computers: all
    /// of it by names and places.
    struct Question: Identifiable {
        let id = UUID()
        let along: McpAlong
        let source: Computer
        let targets: [Computer]
    }

    private struct Cell: Hashable {
        let server: String
        let computer: UUID

        @MainActor init(_ server: String, _ host: Computer) { (self.server, computer) = (McpList.key(server), host.id) }
    }

    private(set) var told = [UUID: Told]()
    /// Why the list of a computer could not be read last.
    private var unread = [UUID: String]()
    private var goes = [Cell: Deed]()
    private var refused = [Cell: Refusal]()
    @ObservationIgnored private var asking = [UUID: Task<Void, Never>]()
    /// Counts what was changed on a computer: a list asked for before that is
    /// older than the one that came with the change.
    @ObservationIgnored private var changes = [UUID: Int]()

    /// What a Moonship says that does not know what it was asked of servers.
    static let unknown = "This Moonship does not know that of MCP servers."

    // MARK: What there is

    /// Whether any of these computers has a list of them.
    func known(_ hosts: [Computer]) -> Bool { hosts.contains { told[$0.id]?.keeps == true } }

    /// Every server of these computers by its name, in the order of the
    /// alphabet. Names that differ only in case are one.
    func names(_ hosts: [Computer]) -> [String] {
        var names = [String: String]()
        for host in hosts {
            for server in told[host.id]?.list?.servers ?? [] where names[McpList.key(server.name)] == nil {
                names[McpList.key(server.name)] = server.name
            }
        }
        return names.values.sorted { $0.localizedStandardCompare($1) == .orderedAscending }
    }

    /// The computers a server can be taken from, the first of them first: one
    /// where it works goes before the others.
    func sources(_ name: String, among hosts: [Computer]) -> [Computer] {
        let have = hosts.filter { state(of: $0) == nil && server(name, on: $0) != nil }
        return have.filter { server(name, on: $0)?.state == .works }
            + have.filter { server(name, on: $0)?.state != .works }
    }

    /// The server as it is on the computer it would be taken from.
    func model(_ name: String, among hosts: [Computer]) -> McpList.Server? {
        sources(name, among: hosts).first.flatMap { server(name, on: $0) }
            ?? hosts.lazy.compactMap { self.server(name, on: $0) }.first
    }

    private func server(_ name: String, on host: Computer) -> McpList.Server? { told[host.id]?.list?.server(name) }

    /// Why nothing is known of the servers of a computer now; nil where its
    /// list was read.
    func state(of host: Computer) -> Stand? {
        if told[host.id]?.keeps == false { return .older }
        guard host.online else { return .away }
        if let why = unread[host.id] { return .unread(why) }
        guard let list = told[host.id]?.list else { return .reading }
        return list.problem.isEmpty ? nil : .unread(list.problem)
    }

    func stand(_ name: String, on host: Computer, among hosts: [Computer]) -> Stand {
        if let deed = goes[Cell(name, host)] { return .goes(deed) }
        if let state = state(of: host) { return state }
        guard let there = server(name, on: host) else { return .missing }
        if let model = model(name, among: hosts), !there.isSame(as: model) { return .another(there.shown) }
        return .there(there)
    }

    func refusal(_ name: String, on host: Computer) -> Refusal? { refused[Cell(name, host)] }

    /// The computers that one press can put it on.
    func lacking(_ name: String, among hosts: [Computer]) -> [Computer] {
        guard !sources(name, among: hosts).isEmpty else { return [] }
        return hosts.filter { stand(name, on: $0, among: hosts) == .missing }
    }

    /// Whether another of these computers is known to have it.
    func has(_ name: String, beside host: Computer, among hosts: [Computer]) -> Bool {
        hosts.contains { $0 !== host && server(name, on: $0) != nil }
    }

    // MARK: What is asked for

    /// Puts a server on computers that lack it. Where something of it is to be
    /// told before, a key above all, nothing goes yet: that is given back.
    func put(_ name: String, on targets: [Computer], among hosts: [Computer]) async -> Question? {
        let targets = targets.filter { goes[Cell(name, $0)] == nil }
        guard !targets.isEmpty else { return nil }
        begin(.put, name, on: targets)
        guard let (source, along) = await look(name, for: targets, among: hosts) else { return nil }
        guard !along.asks else {
            for host in targets { goes[Cell(name, host)] = nil }
            return Question(along: along, source: source, targets: targets)
        }
        await carry(along, from: source, keys: false, to: targets)
        return nil
    }

    /// The person's yes: with its keys, or without them.
    func put(_ question: Question, keys: Bool) async {
        await carry(question.along, from: question.source, keys: keys, to: question.targets)
    }

    /// Gives back what is still to be said of it where no computer has it any
    /// more, and so no card.
    func remove(_ name: String, from host: Computer, among hosts: [Computer]) async -> String? {
        guard goes[Cell(name, host)] == nil, let there = server(name, on: host) else { return nil }
        begin(.remove, name, on: [host])
        defer { goes[Cell(name, host)] = nil }
        do {
            // An agent may keep it in a list of its own, which could not be changed.
            let left = try await change(host, .mcp("remove", there.name)).note
            guard left.contains(there.name) else { return nil }
            guard has(name, beside: host, among: hosts) else { return left }
            refused[Cell(name, host)] = .said(left, older: false)
        } catch { refuse(name, on: [host], error, of: host) }
        return nil
    }

    private func begin(_ deed: Deed, _ name: String, on hosts: [Computer]) {
        for host in hosts { (goes[Cell(name, host)], refused[Cell(name, host)]) = (deed, nil) }
    }

    /// What goes with a server, as the first computer says it that has it and
    /// can give it to others. Where none can, its rows say why.
    private func look(
        _ name: String, for targets: [Computer], among hosts: [Computer]
    ) async -> (Computer, McpAlong)? {
        var older: Computer?
        for source in sources(name, among: hosts) {
            guard let there = server(name, on: source) else { continue }
            do {
                guard let along = McpAlong(json: try await source.words(of: .mcp("carry", there.name))) else {
                    throw BridgeFailure.malformed
                }
                return (source, along)
            } catch {
                if case .remote(let why) = error as? BridgeFailure,
                    why == Self.unknown || told[source.id]?.before == true
                {
                    older = older ?? source
                    continue
                }
                refuse(name, on: targets, error, of: source)
                return nil
            }
        }
        let have = hosts.first { server(name, on: $0) != nil }
        for host in targets {
            goes[Cell(name, host)] = nil
            refused[Cell(name, host)] = older.map { .gives($0.id) } ?? have.map { .away($0.id) }
        }
        return nil
    }

    /// Hands a server on. What it is handed on with stands in this and in
    /// `give` alone, and is gone with them.
    private func carry(_ along: McpAlong, from source: Computer, keys: Bool, to targets: [Computer]) async {
        begin(.put, along.name, on: targets)
        do {
            let asked = Request.mcp("carry", along.name, String(along.revision), keys ? "keys" : "none")
            guard let carried = McpCarried(json: try await source.words(of: asked)) else {
                throw BridgeFailure.malformed
            }
            await withDiscardingTaskGroup { group in
                for host in targets { group.addTask { await self.give(carried, to: host) } }
            }
        } catch { refuse(along.name, on: targets, error, of: source) }
    }

    private func give(_ carried: McpCarried, to host: Computer) async {
        let cell = Cell(carried.name, host)
        do {
            var list = try await change(host, .mcp("add", carried.add))
            // An agent that is not there would refuse it.
            for agent in carried.off where list.agents.contains(agent) {
                list = try await change(host, .mcp("use", carried.name, agent, "off"))
            }
            goes[cell] = .tries
            try await change(host, .mcp("try", carried.name))
        } catch { refuse(carried.name, on: [host], error, of: host) }
        goes[cell] = nil
    }

    /// The answer to a change is the whole list as it is then.
    @discardableResult private func change(_ host: Computer, _ command: Request) async throws -> McpList {
        guard let list = McpList(json: try await host.words(of: command)) else { throw BridgeFailure.malformed }
        changes[host.id, default: 0] += 1
        told[host.id]?.list = list
        unread[host.id] = nil
        return list
    }

    /// `of`: who refused it, or did not answer.
    private func refuse(_ name: String, on hosts: [Computer], _ error: any Error, of asked: Computer) {
        var older = false
        if case .remote = error as? BridgeFailure {
            older = told[asked.id]?.before == true
            // It may have another list by now than the one it was asked by.
            Task { await read(asked) }
        }
        for host in hosts {
            goes[Cell(name, host)] = nil
            refused[Cell(name, host)] =
                asked !== host && !asked.canInteract
                ? .away(asked.id) : .said(error.localizedDescription, older: older)
        }
    }

    // MARK: Reading

    /// Asks the computers for their lists, all at once.
    func read(_ hosts: [Computer]) async {
        await withDiscardingTaskGroup { group in
            for host in hosts where Updates.ready(host) { group.addTask { await self.read(host) } }
        }
    }

    /// The same of one that did not tell of it yet.
    func readFirst(_ host: Computer) async {
        if Updates.ready(host), told[host.id] == nil { await read(host) }
    }

    private func read(_ host: Computer) async {
        if let now = asking[host.id] { return await now.value }
        let task = Task { await ask(host) }
        asking[host.id] = task
        await task.value
        if asking[host.id] == task { asking[host.id] = nil }
    }

    private func ask(_ host: Computer) async {
        do {
            // One of before that tells nothing of its agents has no list either.
            var can = UpdateAbility()
            if host.agentProfiles != nil {
                guard let told = UpdateAbility(reading: try await host.words(of: .profiles([]))) else {
                    throw BridgeFailure.malformed
                }
                can = told
            }
            guard !Task.isCancelled else { return }
            var next = Told(keeps: can.servers, before: !can.moonship, list: told[host.id]?.list)
            if can.servers {
                let before = changes[host.id]
                guard let list = McpList(json: try await host.words(of: .mcp("list"))) else {
                    throw BridgeFailure.malformed
                }
                guard !Task.isCancelled else { return }
                next.list = changes[host.id] == before ? list : told[host.id]?.list
            }
            told[host.id] = next
            unread[host.id] = nil
        } catch {
            // One that went away did not keep an answer back.
            if !Task.isCancelled, host.canInteract { unread[host.id] = error.localizedDescription }
        }
    }

    /// Nothing here is about a computer that was removed.
    func leave(_ computer: UUID) {
        asking[computer]?.cancel()
        (told[computer], unread[computer], asking[computer], changes[computer]) = (nil, nil, nil, nil)
        goes = goes.filter { $0.key.computer != computer }
        refused = refused.filter { $0.key.computer != computer }
    }

    #if DEBUG
        /// How things stand, for pictures: nothing is asked for it.
        func stand(_ told: Told, on host: Computer) { self.told[host.id] = told }
    #endif
}
