import Foundation
import MoonshipBridge
import Observation

/// What this window's computers told of the versions on them, and what is
/// followed of their updates. It belongs to the window and not to the page
/// that shows it: an update goes on being followed while another is open.
@MainActor @Observable
final class Updates {
    /// What a computer told last. It stays in sight while it is asked again.
    struct Told {
        var can = UpdateAbility()
        var profiles = [AgentProfile]()
        /// By the profile each was asked for, Moonship's by its own name.
        var readings = [String: VersionReading]()
        /// When it was last read to its end; nil once that no longer holds.
        var read: Date?
        /// The Moonship it was heard to run as it was read.
        var ran: String?

        /// More of it is on its way. Read anew, it shows what it had until
        /// then: its rows keep their places.
        var begins: Bool {
            read == nil && !([VersionReading.moonship] + profiles.map(\.id)).allSatisfy { readings[$0] != nil }
        }
    }

    /// An update, and the computer that keeps it: the one it is on, or one
    /// that leads there. None keeps what runs in a Terminal this phone opened.
    struct Kept {
        let entry: UpdateEntry
        let keeper: Computer?
    }

    /// One thing of one computer.
    struct Share {
        let host: Computer
        let thing: UpdateThing
    }

    /// What is asked for with one press, and of whom.
    struct Plan: Equatable {
        /// By the computer that is asked, in the order it is to do them.
        var orders = [UUID: [UpdateOrder]]()
        /// Those whose Moonship is updated by its own command there.
        var byHand = [UUID]()
        var moonships = 0
        var agents = 0

        var empty: Bool { moonships + agents == 0 }
    }

    private(set) var told = [UUID: Told]()
    /// They were asked last and did not answer.
    private(set) var silent = Set<UUID>()
    /// What was pressed and is not answered yet, by the computer it is of.
    private(set) var pressed = Set<String>()
    /// What was wished of a computer's own doing and is not answered yet.
    private var wished = [UUID: ByItself]()
    /// Those that did not let this phone set up their agents.
    private var refused = Set<UUID>()
    /// Moonships of before that run their own command, in a Terminal there
    /// that nobody is taken to.
    private var byHand = [UUID: ByHand]()
    /// The Moonship each was last heard to run.
    @ObservationIgnored var heard: ((UUID, String) -> Void)?
    @ObservationIgnored private var asking = [UUID: Task<Void, Never>]()
    /// The updates known to be done: a new one has its version read again.
    @ObservationIgnored private var done = [UUID: Set<UInt32>]()
    @ObservationIgnored private var renewals = [UUID: Renewal]()
    @ObservationIgnored private var looksAgain: Task<Void, Never>?

    private struct ByHand {
        var entry: UpdateEntry
        /// The list had its Terminal: gone from there, it was closed.
        var listed = false
        var checked = false
    }

    /// That the Moonship of a computer is being updated, or was a moment ago
    /// (`over`), and until when that is why it is away; nil: it is there.
    private struct Renewal {
        var until: Date?
        var over = false
    }

    /// How long what was read is good for, unless it is asked for anew.
    static let holds: TimeInterval = 3600
    /// How long a computer may stay away by the update of its Moonship, and
    /// how long after it: a window there opens anew then.
    static let away: TimeInterval = 180
    static let after: TimeInterval = 60

    // MARK: What there is

    /// The newest Moonship that is known here: the one this app belongs to,
    /// or a newer one that a computer told of.
    var newest: String {
        told.values.compactMap { $0.readings[VersionReading.moonship]?.newest }
            .reduce(ComputerStand.phone) { ComputerVersion.older($0, than: $1) ? $1 : $0 }
    }

    /// The Moonship of a computer. One of before 0.47 tells only which it is,
    /// and one of before 0.29 not even that.
    func moonship(on host: Computer) -> VersionReading? {
        guard let told = told[host.id] else { return nil }
        let own = told.readings[VersionReading.moonship]
        return told.can.moonship ? own : own.map { Self.older($0.installed, newest: newest) }
    }

    static func older(_ installed: String, newest: String) -> VersionReading {
        let behind = installed.isEmpty || ComputerVersion.older(installed, than: newest)
        return VersionReading(
            installed: installed, newest: behind ? newest : installed, state: behind ? .behind : .current, runs: true)
    }

    /// The update of a computer's Moonship, whoever keeps it.
    func kept(moonshipOf host: Computer, among hosts: [Computer]) -> Kept? {
        if let own = byHand[host.id] { return Kept(entry: own.entry, keeper: nil) }
        func last(_ keeper: Computer, _ name: String) -> Kept? {
            keeper.layout.updates.last { $0.kind == .moonship && $0.on == name }.map { Kept(entry: $0, keeper: keeper) }
        }
        let leaders = hosts.filter { $0 !== host }
        let all = [last(host, "")] + leaders.map { keeper in keeper.neighbour(host).flatMap { last(keeper, $0.name) } }
        let kept = all.compactMap(\.self)
        return kept.first { !$0.entry.state.over } ?? kept.first
    }

    /// Everything a computer has that is kept up to date, as its card lists it.
    func things(on host: Computer, among hosts: [Computer]) -> [UpdateThing] {
        guard let told = told[host.id] else { return [] }
        let book = host.layout.updates
        let moonship = moonship(on: host).map {
            UpdateThing(moonship: $0, entry: kept(moonshipOf: host, among: hosts)?.entry)
        }
        let agents = UpdateThing.agents(told.profiles, readings: told.readings, book: book)
        // Begun at the computer: what is listed neither here nor elsewhere.
        let known = Set(agents.flatMap(\.profiles).map(\.id))
        let others = Set(hosts.compactMap { host.neighbour($0)?.name })
        let rest = book.filter { entry in
            switch entry.kind {
            case .moonship: !entry.on.isEmpty && !others.contains(entry.on)
            case .install: known.isDisjoint(with: entry.profiles)
            case .update: false
            }
        }
        return UpdateThing.inOrder([moonship].compactMap(\.self) + rest.map(UpdateThing.init(known:)) + agents)
    }

    /// How many things need the person on the computers that are there: what
    /// a computer brings by itself does not.
    func needs(_ hosts: [Computer]) -> Int { count(hosts) { $1.needs(byItself($0)) } }

    /// How many updates are still under way there.
    func underWay(_ hosts: [Computer]) -> Int { count(hosts) { $1.underWay } }

    private func count(_ hosts: [Computer], _ which: (Computer, UpdateThing) -> Bool) -> Int {
        hosts.filter { $0.online || $0.updating }
            .reduce(0) { sum, host in sum + things(on: host, among: hosts).count { which(host, $0) } }
    }

    /// Whether nobody has to see to any of them: every computer brings all of
    /// it by itself, and nothing is under way.
    func goByThemselves(_ hosts: [Computer]) -> Bool {
        !hosts.isEmpty && hosts.allSatisfy { byItself($0)?.on == true } && needs(hosts) == 0 && underWay(hosts) == 0
    }

    /// Whether a thing can be brought up to date from here now.
    func takes(_ thing: UpdateThing, on host: Computer) -> Bool {
        host.online && thing.reading.updatable && !thing.underWay && thing.entry?.state != .done
            && (thing.isMoonship || told[host.id]?.can.agents == true)
    }

    /// All that one press can bring up to date, which is not what comes by
    /// itself. What failed has its own Try Again as long as others go on.
    func offered(_ hosts: [Computer]) -> [Share] {
        let goes = underWay(hosts) > 0
        return hosts.flatMap { host in
            things(on: host, among: hosts)
                .filter { takes($0, on: host) && $0.needs(byItself(host)) && !(goes && $0.entry != nil) }
                .map { Share(host: host, thing: $0) }
        }
    }

    // MARK: What is asked for

    /// Whom each is asked of. A Moonship of before 0.47 is updated by another
    /// computer that leads there, or by its own command.
    func plan(_ shares: [Share], among hosts: [Computer]) -> Plan {
        var plan = Plan()
        for share in shares {
            let (host, thing) = (share.host, share.thing)
            guard thing.isMoonship else {
                plan.agents += 1
                plan.orders[host.id, default: []].append(thing.order)
                continue
            }
            plan.moonships += 1
            if told[host.id]?.can.moonship == true {
                plan.orders[host.id, default: []].append(thing.order)
            } else if let (keeper, name) = leader(to: host, among: hosts) {
                plan.orders[keeper.id, default: []]
                    .append(UpdateOrder(moonship: thing.reading, title: host.profile.name, on: name))
            } else {
                plan.byHand.append(host.id)
            }
        }
        // Its own Moonship first: what comes after that is done by the new one.
        func place(_ order: UpdateOrder) -> Int { order.kind != .moonship ? 2 : order.on.isEmpty ? 0 : 1 }
        plan.orders = plan.orders.mapValues { orders in
            orders.enumerated()
                .sorted { (place($0.element), $0.offset) < (place($1.element), $1.offset) }.map(\.element)
        }
        return plan
    }

    /// A computer that is connected with that one and can update its Moonship,
    /// and what it calls it.
    private func leader(to host: Computer, among hosts: [Computer]) -> (Computer, String)? {
        for keeper in hosts where keeper !== host && keeper.canInteract && told[keeper.id]?.can.moonship == true {
            if let row = keeper.neighbour(host), row.standing == .online { return (keeper, row.name) }
        }
        return nil
    }

    /// Asks for them, on every computer at once. What did not go through is
    /// told, a line for each computer.
    func start(_ shares: [Share], among hosts: [Computer]) async -> [String] {
        let plan = plan(shares, among: hosts)
        let keys = shares.map { Self.key($0.thing.id, on: $0.host) }
        pressed.formUnion(keys)
        defer { pressed.subtract(keys) }
        return await withTaskGroup(of: String?.self) { group in
            for host in hosts {
                if let orders = plan.orders[host.id] {
                    group.addTask { await host.tellUpdates(["start"] + orders.map(\.word)).why }
                }
                if plan.byHand.contains(host.id) {
                    group.addTask {
                        await self.runByHand(host)
                        return nil
                    }
                }
            }
            var said = [String]()
            for await why in group { if let why, !said.contains(why) { said.append(why) } }
            return said
        }
    }

    static func key(_ thing: String, on host: Computer) -> String { host.id.uuidString + " " + thing }

    /// What a person says to one that is there: `now`, `out`, `again`. Why it
    /// was not taken, where it was not.
    func tell(_ word: String, _ share: Share, _ kept: Kept) async -> String? {
        let key = Self.key(share.thing.id, on: share.host)
        pressed.insert(key)
        defer { pressed.remove(key) }
        guard let keeper = kept.keeper else {
            if word == "again" { await runByHand(share.host) }
            return nil
        }
        return await keeper.tellUpdates([word, String(kept.entry.id)]).why
    }

    /// The Terminal of one, which is a tab from then on, on the computer that
    /// it is in; or why there is none.
    func show(_ kept: Kept, of host: Computer) async -> (host: Computer, terminal: TerminalID?, why: String?) {
        guard let keeper = kept.keeper else { return (host, kept.entry.terminal, nil) }
        let said = await keeper.tellUpdates(["show", String(kept.entry.id)])
        return (keeper, said.opened, said.why)
    }

    /// Puts away what is done: nothing more is to be said of it. What came by
    /// itself says when, and stands until the next.
    func tidy(_ hosts: [Computer]) {
        for host in hosts {
            if byHand[host.id]?.entry.state == .done { byHand[host.id] = nil }
            guard host.canInteract else { continue }
            for entry in host.layout.updates where entry.state == .done && !entry.stands {
                Task { _ = await host.tellUpdates(["away", String(entry.id)]) }
            }
        }
    }

    // MARK: By itself

    /// What a computer does of itself about new versions, as it was wished
    /// here from the moment that was pressed; nil from one that does nothing
    /// of itself.
    func byItself(_ host: Computer) -> ByItself? { host.projects.byItself.map { wished[host.id] ?? $0 } }

    /// Has a computer install new versions by itself from now on, or only
    /// tell of them. Why not, where it did not take that: then all of it is
    /// as the computer told it last.
    func bring(byItself on: Bool, on host: Computer) async -> String? {
        let goes = wished[host.id] != nil
        wished[host.id] = ByItself(on: on)
        // The one on its way goes on with what was pressed last.
        guard !goes else { return nil }
        defer { wished[host.id] = nil }
        while let wish = wished[host.id] {
            do {
                for words in wish.orders {
                    guard let told = ByItself(json: try await host.words(of: .updates(words))) else {
                        throw BridgeFailure.malformed
                    }
                    host.projects.byItself = told
                }
            } catch { return ChatWords.sentences(error.localizedDescription) }
            if wished[host.id] == wish { return nil }
        }
        return nil
    }

    // MARK: What Moonship gives to agents

    /// Whether the agents of a computer can be set up from here. A Moonship
    /// of before 0.47 takes a phone that came to it directly for a program,
    /// which may not ask that.
    func setsUp(_ host: Computer) -> Bool {
        told[host.id]?.can.moonship != false || host.directDestination == nil && !refused.contains(host.id)
    }

    /// Has Moonship set up in the agents there that lack it. Why not, where
    /// that did not go through.
    func setUp(_ host: Computer) async -> String? {
        let key = Self.key("setup", on: host)
        pressed.insert(key)
        defer { pressed.remove(key) }
        do {
            for words in host.projects.agentSetup?.orders ?? [] {
                guard let told = MoonshipSetup(answer: try await host.words(of: .setup(words))) else {
                    throw BridgeFailure.malformed
                }
                host.projects.agentSetup = told
            }
            return nil
        } catch {
            // Its row says then what is to be done first.
            if case .remote(let why) = error as? BridgeFailure, why.contains("an older Moonship") {
                refused.insert(host.id)
                if !setsUp(host) { return nil }
            }
            return ChatWords.sentences(error.localizedDescription)
        }
    }

    // MARK: Moonship's own command

    private func runByHand(_ host: Computer) async {
        guard let reading = moonship(on: host), byHand[host.id]?.entry.state.over != false else { return }
        // The Terminal of the try before told why it failed: that is over.
        if let before = byHand[host.id]?.entry.terminal { close(before, on: host) }
        func stands(_ state: UpdateEntry.State, _ terminal: TerminalID? = nil) {
            byHand[host.id] = ByHand(
                entry: UpdateEntry(
                    id: 0, kind: .moonship, profiles: [VersionReading.moonship], title: "Moonship",
                    from: reading.installed, to: reading.newest, state: state, terminal: terminal))
        }
        stands(.runs)
        do {
            // Where its own Terminals start: its home folder.
            switch try await host.request(.open(["moonship", "update"], "")) {
            case .opened(let id):
                stands(.runs, id)
                followByHand(host)
                // The list may never have had it, where the connection broke
                // as it came.
                Task {
                    try? await Task.sleep(for: .seconds(20))
                    if byHand[host.id]?.entry.terminal == id { byHand[host.id]?.listed = true }
                    followByHand(host)
                }
            default: stands(.failed(""))
            }
        } catch { stands(.failed(error.localizedDescription)) }
    }

    /// Its command ended, or its Terminal was closed: whether a newer version
    /// is there tells how it went, whatever was printed.
    private func checkByHand(_ host: Computer, _ terminal: TerminalID) async {
        var version: String?
        // What it can now it tells a moment after it is back.
        for _ in 0..<10 where version == nil && host.canInteract {
            version = await host.coreVersion()
            if version == nil { try? await Task.sleep(for: .seconds(1)) }
        }
        guard version != nil || host.canInteract else {
            // It went away meanwhile: looked at again once it is back.
            byHand[host.id]?.checked = false
            return
        }
        guard let was = byHand[host.id]?.entry, was.terminal == terminal, !was.state.over else { return }
        let came = version.map { was.from.isEmpty || ComputerVersion.older(was.from, than: $0) } ?? false
        let there = host.terminals[terminal] != nil
        byHand[host.id]?.entry = UpdateEntry(
            id: 0, kind: .moonship, profiles: was.profiles, title: was.title, from: was.from,
            to: (came ? version : nil) ?? was.to, state: came ? .done : .failed(""),
            terminal: !came && there ? terminal : nil)
        guard came else { return }
        if there { close(terminal, on: host) }
        told[host.id]?.read = nil
        await read(host, anew: true)
    }

    private func close(_ terminal: TerminalID, on host: Computer) {
        guard host.terminals[terminal] != nil else { return }
        Task { _ = try? await host.request(.close(terminal, [])) }
    }

    // MARK: What becomes of them

    /// What of a computer has to be followed: whether it is there, the updates
    /// it keeps, and whether the command that runs there ended.
    struct News: Equatable {
        let host: UUID
        let there: Bool
        let book: [UpdateEntry]
        let ended: Bool
    }

    func news(of host: Computer) -> News {
        var ended = false
        if let own = byHand[host.id], let id = own.entry.terminal, !own.entry.state.over, host.online {
            ended = host.facts[id]?.exitStatus != nil || host.terminals[id] == nil
        }
        return News(host: host.id, there: host.online, book: host.layout.updates, ended: ended)
    }

    /// Called as any of that changes: reads again what an update brought, and
    /// says of a computer that it is away by one.
    func follow(_ hosts: [Computer], now: Date = .now) {
        for host in hosts {
            followByHand(host)
            func named(_ name: String) -> Computer? {
                name.isEmpty ? host : hosts.first { host.neighbour($0)?.name == name }
            }
            let book = host.layout.updates.filter { $0.state == .done }
            let new = book.filter { done[host.id]?.contains($0.id) != true }
            done[host.id] = Set(book.map(\.id))
            for entry in new where told[host.id] != nil {
                if entry.kind == .update {
                    Task {
                        guard !(await read(entry.profiles, of: host, fresh: true)) else { return }
                        told[host.id]?.read = nil
                        await read(host, anew: true)
                    }
                } else if let of = named(entry.on) {
                    // What it has and what it can may be more by that. Where
                    // it is away for a moment, it is read once it is back.
                    told[of.id]?.read = nil
                    Task { await read(of, anew: true) }
                }
            }
        }
        for host in hosts { renew(host, kept(moonshipOf: host, among: hosts)?.entry, now: now) }
        looksAgain?.cancel()
        guard let next = renewals.values.compactMap(\.until).filter({ $0 > now }).min() else { return }
        looksAgain = Task { [weak self] in
            try? await Task.sleep(for: .seconds(max(0.1, next.timeIntervalSince(now))))
            if !Task.isCancelled { self?.follow(hosts) }
        }
    }

    private func followByHand(_ host: Computer) {
        guard let own = byHand[host.id], let id = own.entry.terminal, !own.entry.state.over, host.online else { return }
        if host.terminals[id] != nil { byHand[host.id]?.listed = true }
        let gone = own.listed && host.terminals[id] == nil
        guard gone || host.facts[id]?.exitStatus != nil, !own.checked else { return }
        byHand[host.id]?.checked = true
        Task { await checkByHand(host, id) }
    }

    private func renew(_ host: Computer, _ entry: UpdateEntry?, now: Date) {
        var next = renewals[host.id]
        if entry?.state.over == false {
            if next?.over != false { next = Renewal() }
            // Away for longer than any update takes, it is away as any other.
            if host.online { next?.until = nil } else if next?.until == nil { next?.until = now + Self.away }
        } else if let was = next {
            if !was.over {
                // One that did not go through leaves the computer as it was.
                next = entry?.state.undone == true ? nil : Renewal(until: now + Self.after, over: true)
            } else if let until = was.until, until <= now {
                next = nil
            }
        }
        renewals[host.id] = next
        let renews = next.map { next in next.until.map { $0 > now } ?? true } ?? false
        if host.renews != renews { host.renews = renews }
    }

    /// Which Moonship a computer runs, as it is asked while More is seen. With
    /// another than before it was updated there, and is read anew.
    func runs(_ version: String, on host: Computer) {
        guard let before = told[host.id]?.ran, before != version else {
            if told[host.id] != nil { told[host.id]?.ran = version }
            return
        }
        told[host.id]?.ran = version
        told[host.id]?.read = nil
        Task { await read(host, anew: true) }
    }

    /// Nothing here is about a computer that was removed.
    func leave(_ computer: UUID) {
        asking[computer]?.cancel()
        (told[computer], byHand[computer], asking[computer]) = (nil, nil, nil)
        (done[computer], renewals[computer]) = (nil, nil)
        silent.remove(computer)
        refused.remove(computer)
    }

    // MARK: Reading

    /// Whether a computer can be asked: it is there, and said what it can.
    static func ready(_ host: Computer) -> Bool {
        host.canInteract && (host.projects.catalog != nil || host.projects.older)
    }

    /// Those that were not read for an hour.
    func readDue(_ hosts: [Computer], now: Date = .now) async {
        await read(hosts.filter { host in told[host.id]?.read.map { now.timeIntervalSince($0) >= Self.holds } ?? true })
    }

    func read(_ hosts: [Computer], fresh: Bool = false) async {
        await withDiscardingTaskGroup { group in
            for host in hosts where Self.ready(host) { group.addTask { await self.read(host, fresh: fresh) } }
        }
    }

    /// Asks a computer for all its versions, once at a time; `fresh`: not
    /// those it kept of the last hour; `anew`: not what is on its way since
    /// before something changed there.
    func read(_ host: Computer, fresh: Bool = false, anew: Bool = false) async {
        while let now = asking[host.id] {
            await now.value
            if !(fresh || anew) || Task.isCancelled { return }
        }
        let task = Task { await ask(host, fresh: fresh) }
        asking[host.id] = task
        await task.value
        if asking[host.id] == task { asking[host.id] = nil }
    }

    private func ask(_ host: Computer, fresh: Bool) async {
        guard Self.ready(host) else { return }
        var next = told[host.id] ?? Told()
        if host.agentProfiles != nil {
            guard let text = await host.text(of: .profiles([])), let can = UpdateAbility(reading: text),
                let profiles = AgentProfile.list(reading: text)
            else { return missed(host) }
            (next.can, next.profiles) = (can, profiles)
        }
        let ids = [VersionReading.moonship] + (next.can.versions ? next.profiles.map(\.id) : [])
        next.readings = next.readings.filter { ids.contains($0.key) }
        guard !Task.isCancelled else { return }
        told[host.id] = next
        guard await read(ids, of: host, fresh: fresh) else { return missed(host) }
        told[host.id]?.read = .now
        silent.remove(host.id)
    }

    /// One that went away did not keep an answer back.
    private func missed(_ host: Computer) { if host.canInteract { silent.insert(host.id) } }

    /// Asks for these versions, three at once: each may run a program there.
    /// Whether any of them came.
    private func read(_ ids: [String], of host: Computer, fresh: Bool) async -> Bool {
        let own = told[host.id]?.can.moonship == true
        var left = ids[...]
        var came = false
        await withTaskGroup(of: (String, VersionReading?).self) { group in
            for id in left.prefix(3) { group.addTask { (id, await host.version(of: id, own: own, fresh: fresh)) } }
            left = left.dropFirst(3)
            for await (id, reading) in group {
                if let reading, !Task.isCancelled, let before = told[host.id] {
                    came = true
                    told[host.id]?.readings[id] = reading
                    let new = reading.installed != before.readings[id]?.installed
                    if id == VersionReading.moonship, new, !reading.installed.isEmpty {
                        heard?(host.id, reading.installed)
                    }
                }
                if let id = left.popFirst() {
                    group.addTask { (id, await host.version(of: id, own: own, fresh: fresh)) }
                }
            }
        }
        return came
    }

    #if DEBUG
        /// How things stand, for pictures and tests: nothing is asked for it.
        func stand(_ told: Told, on host: Computer) {
            self.told[host.id] = told
            self.told[host.id]?.read = .now
        }
    #endif
}

extension Computer {
    /// What this computer is connected with where that is `other`: by which
    /// name, and whether it is there now.
    func neighbour(_ other: Computer) -> NetworkAnswer.Neighbour? {
        guard let installation = other.profile.installation else { return nil }
        return neighbours.answer?.known?.computers.first { $0.installation == installation }
    }

    /// The version behind a profile, or its Moonship's. One that does not tell
    /// that of itself (`own`) says which it is, or nothing before 0.29.
    func version(of profile: String, own: Bool, fresh: Bool) async -> VersionReading? {
        guard profile == VersionReading.moonship, !own else {
            return await text(of: .versions(profile, fresh: fresh)).flatMap(VersionReading.init(json:))
        }
        guard doesWork else { return VersionReading() }
        return await coreVersion().map { VersionReading(installed: $0) }
    }

    /// Tells it something of its updates. How they all stand is in its answer;
    /// where it brings a Terminal, which; and else why not.
    func tellUpdates(_ words: [String]) async -> (opened: TerminalID?, why: String?) {
        do {
            switch try await request(.updates(words)) {
            case .text(let text):
                let book = UpdateEntry.book(reading: text)
                if layout.updates != book { layout.updates = book }
                return (nil, nil)
            case .opened(let id): return (id, nil)
            default: return (nil, String(localized: "Invalid data from the computer."))
            }
        } catch is CancellationError {
            return (nil, nil)
        } catch { return (nil, ChatWords.sentences(error.localizedDescription)) }
    }
}
