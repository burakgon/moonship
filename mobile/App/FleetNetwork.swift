import Foundation
import MoonshipBridge
import SwiftUI

/// Computers that left this phone because the one they were reached through
/// gives them to it no more. What was written for one of them waits here for
/// thirty days, should it come back: then it is the same computer as before.
@MainActor
final class Departed {
    struct Entry: Codable {
        let profile: Profile
        let since: Date
    }

    static let patience: TimeInterval = 30 * 86400

    private let read: () throws -> [Entry]?
    private let save: ([Entry]) throws -> Void

    init(
        read: @escaping () throws -> [Entry]? = { try Vault.read([Entry].self, "departed") },
        save: @escaping ([Entry]) throws -> Void = { try Vault.save($0, "departed") }
    ) {
        self.read = read
        self.save = save
    }

    /// What cannot be read now is left as it is.
    func keep(_ profile: Profile, at now: Date = .now) {
        guard let all = try? read() ?? [] else { return }
        try? save(all.filter { $0.profile.id != profile.id } + [Entry(profile: profile, since: now)])
    }

    /// The computer with this Moonship as it left, which comes back with this.
    func takeBack(_ installation: Data) -> Profile? {
        guard let all = try? read() ?? [],
            let entry = all.last(where: { $0.profile.installation == installation })
        else { return nil }
        try? save(all.filter { $0.profile.id != entry.profile.id })
        return entry.profile
    }

    /// The ones that have waited long enough: nothing is kept of them now.
    func settle(at now: Date = .now) -> [Profile] {
        guard let all = try? read() ?? [] else { return [] }
        let late = all.filter { now.timeIntervalSince($0.since) > Self.patience }
        if !late.isEmpty { try? save(all.filter { now.timeIntervalSince($0.since) <= Self.patience }) }
        return late.map(\.profile)
    }
}

/// An agent asks to change what a phone reaches: on which computer, and what.
/// A computer that was started anew counts its questions from the first again:
/// the same one is the one that asks for the same.
struct AskedChange: Identifiable, Hashable {
    let host: UUID
    let ask: NetworkAnswer.Ask
    var id: Self { self }
}

/// Computers that one of this phone's is connected with and the phone is not:
/// they can be on it with one press.
@MainActor
struct Offer: Equatable {
    let host: Computer
    let rows: [NetworkAnswer.Neighbour]
    /// These are all that it has for this phone: then one press asks for all
    /// of them, also for one that comes later.
    let all: Bool

    /// It is there to be told.
    var ready: Bool { host.passage != nil }
    /// One of them was pressed, and is on its way.
    var comes: Bool { rows.contains { host.neighbours.comes($0.name) } }

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.host === b.host && a.rows == b.rows && a.all == b.all
    }
}

/// What this phone reaches through its computers. Each of them says what it
/// is connected with and what of that is on this phone; here it becomes the
/// computers of the phone, each once, whichever way leads to it.
extension Fleet {
    // MARK: What a computer says

    /// A computer answered: what it gives this phone is on it, and what it
    /// gives no more is not.
    func take(_ answer: NetworkAnswer, to question: NetworkQuestion, from hop: Computer) {
        guard !finished, computers.contains(where: { $0 === hop }) else { return }
        var kept = hop.profile.phone ?? Acquaintance()
        if question.changes.contains(.join) { kept.joins = nil }
        guard let known = answer.known else {
            // It does not know this phone any more. What becomes of the
            // computers behind it a person decides; and once it knows the
            // phone again it is told everything anew.
            (kept.called, kept.told, kept.leaving) = (nil, nil, nil)
            keep(kept, of: hop)
            return scheduleSave()
        }
        if hop.profile.kind != answer.here.kind.rawValue { hop.profile.kind = answer.here.kind.rawValue }
        // From now on the road leads there, also from another network: the
        // computer has this phone's key. Not where a person signs in anew each
        // time: that would be saved with it.
        if let link = answer.here.link, hop.profile.link != link, hop.comesBack { hop.profile.link = link }
        for case .name(let name) in question.changes { kept.told = name == ThisPhone.shared.model ? nil : name }
        if let name = kept.given(known.you.name, to: ThisPhone.shared.name, asked: question.changes) {
            try? ThisPhone.shared.call(name)
            kept.told = ThisPhone.shared.given
        }
        kept.called = known.you.name
        // One that a person took from the phone is told of until it is so there.
        let leaving = (kept.leaving ?? []).filter { name in known.computers.contains { $0.name == name && $0.yours } }
        kept.leaving = leaving.isEmpty ? nil : leaving
        keep(kept, of: hop)

        let given = known.computers.filter { $0.yours && !leaving.contains($0.name) }
        var gone = [Computer]()
        for host in computers {
            guard let way = host.profile.ways.first(where: { $0.over == hop.id }) else { continue }
            // One that was not reached since it is there anew has only its name.
            let there = given.contains { row in
                row.installation.map { $0 == host.profile.installation } ?? (row.name == way.name)
            }
            guard !there else { continue }
            host.profile.ways.removeAll { $0.over == hop.id }
            if host.profile.byItself || !host.profile.ways.isEmpty { host.waysChanged() } else { gone.append(host) }
        }
        let came = given.filter { reach($0, over: hop) }
        // What was taken from this phone there is not offered the next moment.
        Preferences.shared.passed.formUnion(gone.compactMap(\.profile.installation))
        depart(gone)
        if !came.isEmpty {
            if arrival == nil { tellCount() } else { arrival?.take(came) }
        }
        scheduleSave()
        // A name that was given there is told to the others at once.
        tellName(but: hop)
    }

    private func keep(_ kept: Acquaintance, of host: Computer) {
        let next = kept.empty ? nil : kept
        if host.profile.phone != next { host.profile.phone = next }
    }

    /// Puts a computer on this phone, or one more way to one that is on it.
    /// Says whether it is new here. One that nobody ever reached waits for
    /// that: nothing would tell it from another.
    private func reach(_ row: NetworkAnswer.Neighbour, over hop: Computer) -> Bool {
        guard let installation = row.installation, installation != hop.profile.installation else { return false }
        let way = Way(over: hop.id, name: row.name, title: row.title)
        if let host = on(installation) {
            if !host.profile.byItself || host.profile.kind == nil { host.profile.kind = row.kind.rawValue }
            let before = host.profile.ways.first { $0.over == hop.id }
            if before != way {
                // It goes by the name it has there, until it is given one here.
                if let before, !host.profile.byItself, host.profile.name == before.title {
                    host.profile.name = way.title
                }
                host.profile.ways = host.profile.ways.filter { $0.over != hop.id } + [way]
            }
            if before != way || row.standing == .online { host.waysChanged() }
            return false
        }
        var profile =
            windows.departed.takeBack(installation)
            ?? Profile(name: row.title, endpoint: Endpoint(host: "", user: ""), installation: installation)
        profile.ways = [way]
        profile.kind = row.kind.rawValue
        let host = add(profile)
        if profile.automatic { host.connect() }
        return true
    }

    /// The computer of this phone that has this Moonship.
    func on(_ installation: Data) -> Computer? {
        let all = computers.filter { $0.profile.mode == .moonship && $0.profile.installation == installation }
        return all.first(where: \.profile.byItself) ?? all.first
    }

    /// Computers that leave this phone without its person having said so. What
    /// was open of them closes, and that they went is said.
    private func depart(_ gone: [Computer]) {
        guard !gone.isEmpty else { return }
        for host in gone {
            host.flushDrafts()
            windows.departed.keep(host.profile)
            drop(host)
        }
        let names = gone.map(\.profile.name)
        news = Said(
            names.count == 1
                ? String(localized: "\(names[0]) is no longer on this phone")
                : String(localized: "\(names.inWords) are no longer on this phone"))
    }

    /// Takes a computer out of the window: it is let go of, and what was open
    /// of it closes. Where it was in front the next one is, its list in sight.
    /// `telling`: it hears that this phone goes, and is let go of after that.
    private func drop(_ host: Computer, telling: Bool = false) {
        host.release()
        if telling {
            let told = Task { _ = try? await host.neighbours.tell([.forget], on: host) }
            Task {
                try? await Task.sleep(for: .seconds(5))
                told.cancel()
            }
            Task {
                await told.value
                host.disconnect()
            }
        } else {
            host.disconnect()
        }
        computers.removeAll { $0 === host }
        morePlace.leave(host.id)
        keepWords(of: host)
        if panel?.computer == host.id { panel = nil }
        guard host.id == focused else { return }
        focused = nil
        let place = homeTab
        if let first = computers.first { show(first) }
        compactColumn = .sidebar
        homeTab = place
    }

    /// Computers that left thirty days ago: what was kept for them goes.
    func settleDeparted() {
        for profile in windows.departed.settle() where !computers.contains(where: { $0.id == profile.id }) {
            forget(profile.id)
        }
    }

    // MARK: What a person does

    /// How many computers are on this phone now, said for a moment.
    func tellCount() {
        guard computers.count > 1 else { return }
        news = Said(String(localized: "\(computers.count) computers are on this phone now"))
    }

    /// The computers that `hop` last said it has and this phone does not. One
    /// that it never reached itself is not among them.
    private func missing(on hop: Computer) -> [NetworkAnswer.Neighbour] {
        let leaving = hop.profile.phone?.leaving ?? []
        return (hop.neighbours.answer?.known?.computers ?? []).filter { row in
            guard let id = row.installation, id != hop.profile.installation else { return false }
            return (!row.yours || leaving.contains(row.name)) && on(id) == nil
        }
    }

    /// What each of the computers has for this phone. One that two of them
    /// have stands with the first alone, and with one that is there before one
    /// that is not.
    var offers: [Offer] {
        var seen = Set<Data>()
        let there = computers.filter { $0.passage != nil }
        return (there + computers.filter { $0.passage == nil }).compactMap { host in
            let all = missing(on: host)
            let rows = all.filter { $0.installation.map { seen.insert($0).inserted } ?? false }
            return rows.isEmpty ? nil : Offer(host: host, rows: rows, all: rows.count == all.count)
        }
    }

    /// The first of these for the line over the agents, without those that were
    /// put away or taken from this phone: they are offered one at a time.
    var offering: Offer? {
        let passed = Preferences.shared.passed
        for offer in offers where offer.ready {
            let rows = offer.rows.filter { row in !(row.installation.map(passed.contains) ?? true) }
            if !rows.isEmpty {
                return Offer(host: offer.host, rows: rows, all: offer.all && rows.count == offer.rows.count)
            }
        }
        return nil
    }

    /// The row is put away, until there is one that it does not name.
    func pass(_ offer: Offer) { Preferences.shared.passed.formUnion(offer.rows.compactMap(\.installation)) }

    /// Puts what is offered on this phone, or `one` of it alone.
    func use(_ offer: Offer, only one: NetworkAnswer.Neighbour? = nil) {
        let rows = one.map { [$0] } ?? offer.rows
        let names = rows.map(\.name)
        // What was taken from this phone before is wanted again.
        Preferences.shared.passed.subtract(rows.compactMap(\.installation))
        if var kept = offer.host.profile.phone, let leaving = kept.leaving {
            let rest = leaving.filter { !names.contains($0) }
            kept.leaving = rest.isEmpty ? nil : rest
            keep(kept, of: offer.host)
        }
        let all = one == nil && offer.all && rows.count > 1
        let coming = Arrival(rows, with: arrival)
        arrival = coming
        Task {
            let done = await tell([all ? .useAll : .use(names)], to: offer.host)
            arrival?.settle(rows, failed: !done) { on($0) != nil }
            await arrive(coming.id)
        }
    }

    /// A computer that no longer knows this phone and lets it in all the same:
    /// nothing else would say so.
    var forgotten: Computer? { computers.first { $0.passage != nil && $0.neighbours.forgot } }

    /// `hop` no longer knows this phone. Where it can still be asked, it knows
    /// it again at once, with the computers that this phone still has through
    /// it: one press brings all of it back. Else the phone needs its code.
    func connectAgain(_ hop: Computer) {
        guard hop.passage != nil else { return addComputer(by: .scan) }
        let names = computers.flatMap(\.profile.ways).filter { $0.over == hop.id }.map(\.name)
        change([.join] + (names.isEmpty ? [] : [.use(names)]), on: hop)
    }

    /// A person added this computer here. It hears of that with the first
    /// question: one on which this phone was removed knows it again then.
    func join(_ host: Computer) {
        guard host.profile.mode == .moonship else { return }
        var kept = host.profile.phone ?? Acquaintance()
        kept.joins = true
        keep(kept, of: host)
        if host.passage != nil, host.neighbours.forgot { connectAgain(host) }
    }

    /// Answers an agent. Whoever answers first answers for all.
    func answer(_ asked: AskedChange, yes: Bool) {
        guard let host = computers.first(where: { $0.id == asked.host }) else { return }
        change([.answer(asked.ask.id, yes: yes)], on: host)
    }

    /// What agents ask for and nobody has answered yet.
    var asked: [AskedChange] {
        computers.filter { $0.passage != nil }.flatMap { host in
            (host.neighbours.answer?.asks ?? []).filter { !host.neighbours.answers($0.id) }
                .map { AskedChange(host: host.id, ask: $0) }
        }
    }

    private func change(_ changes: [NetworkQuestion.Change], on hop: Computer) {
        Task { await tell(changes, to: hop) }
    }

    /// Tells a computer what a person changed. Whether all of it came to be:
    /// why something did not is said where they are.
    @discardableResult
    private func tell(_ changes: [NetworkQuestion.Change], to hop: Computer) async -> Bool {
        do {
            let answer = try await hop.neighbours.tell(changes, on: hop)
            guard let failure = answer.failed.first else { return true }
            news = Said(ChatWords.shared.sentences(failure.why))
        } catch {
            news = Said(String(localized: "\(computerName(hop)) did not answer"))
        }
        return false
    }

    /// What a computer is called on this phone; with nothing written, what it
    /// calls itself, or the computer calls it that it is reached through.
    func name(_ host: Computer, _ name: String) {
        let plain = name.trimmingCharacters(in: .whitespacesAndNewlines)
        let next = plain.isEmpty ? ownName(of: host) : plain
        guard host.profile.name != next else { return }
        host.profile.name = next
        scheduleSave()
    }

    func ownName(of host: Computer) -> String {
        host.neighbours.answer?.here.name ?? host.profile.ways.first?.title ?? host.profile.endpoint.host
    }

    /// A person gives this phone a name, here: its computers show it.
    func name(thisPhone name: String) {
        do { try ThisPhone.shared.call(name) } catch { notice = error.localizedDescription }
        tellName()
    }

    /// Whoever is there and was not told the phone's name yet is told now, the
    /// others as they are connected next.
    private func tellName(but hop: Computer? = nil) {
        for host in computers where host !== hop && host.neighbours.answer?.known != nil && host.passage != nil {
            guard (host.profile.phone ?? Acquaintance()).told != ThisPhone.shared.given else { continue }
            host.neighbours.hear(of: ThisPhone.shared.name, on: host)
        }
    }

    // MARK: Taking a computer away

    /// The computer can be told that this phone goes, and forgets it then.
    func forgets(_ host: Computer) -> Bool { host.passage != nil && host.neighbours.answer?.known != nil }

    /// What becomes of all that hangs on a computer once it is removed here,
    /// a sentence for each: what is kept of it, those that go with it, whether
    /// others still reach it, and this phone on it.
    func parting(with host: Computer) -> [String] {
        let name = computerName(host)
        var all = [String]()
        if host.profile.byItself {
            all.append(String(localized: "Its sign-in leaves this device. Its Terminals keep running on the computer."))
        }
        let along = behind(host).map(\.profile.name)
        if let first = along.first {
            all.append(
                along.count == 1
                    ? String(localized: "\(first) is reached through it and leaves this phone too.")
                    : String(localized: "\(along.inWords) are reached through it and leave this phone too."))
        }
        let others = computers.filter { hop in host.profile.ways.contains { $0.over == hop.id } }
        if !others.isEmpty {
            all.append(String(localized: "It stays connected with \(others.map(\.profile.name).inWords)."))
        }
        if !host.canInteract, AgentAlerts.shared.outlives(host.id) {
            all.append(String(localized: "Alerts from \(name) may still come until it is reached or a month has gone."))
        }
        if forgets(host) {
            all.append(String(localized: "\(name) forgets this phone too."))
        } else if host.profile.byItself, host.listsThisPhone {
            all.append(
                host.online
                    ? String(
                        localized:
                            "\(name) goes on showing this phone: remove it there too, in Settings › Computers and Phones."
                    )
                    : String(
                        localized:
                            "\(name) is not connected now, so it goes on showing this phone until you remove it there too, in Settings › Computers and Phones."
                    ))
        }
        let going = [host] + behind(host)
        let alone = !computers.contains { one in !going.contains { $0 === one } }
        if going.contains(where: { ChatWriting.holds(of: $0.id, chats: chats(of: $0.id), alone: alone) }) {
            all.append(String(localized: "Notes and messages you wrote there and did not send go too."))
        }
        return all
    }

    /// Takes a computer from this phone, as its person asked: with it go those
    /// that are reached through it alone, and all that is kept of them here.
    func remove(_ host: Computer) {
        // None offers it again by itself.
        if let installation = host.profile.installation { Preferences.shared.passed.insert(installation) }
        do {
            for going in [host] + behind(host) {
                try Vault.delete(going.profile.key)
                try Vault.delete(going.profile.deviceKey)
                forget(going.id)
                take(going, from: computers.filter { $0 !== host && $0 !== going })
                for target in computers where target.profile.route == .jump(going.id) {
                    target.disconnect()
                    target.state = .stopped(String(localized: "Select a verified SSH jump host."))
                }
                AgentAlerts.shared.removed(going)
                drop(going, telling: forgets(going))
                Computer.forgetPages(of: going.id)
            }
            for other in computers where other.profile.ways.contains(where: { $0.over == host.id }) {
                other.profile.ways.removeAll { $0.over == host.id }
                other.waysChanged()
            }
            try save()
        } catch { notice = error.localizedDescription }
    }

    /// A computer that was only added for a moment goes again. Nobody hears of
    /// it: it may be one that is here by another way as well.
    func discard(_ host: Computer) {
        do {
            try Vault.delete(host.profile.key)
            try Vault.delete(host.profile.deviceKey)
        } catch { notice = error.localizedDescription }
        forget(host.id)
        drop(host)
        Computer.forgetPages(of: host.id)
        scheduleSave()
    }

    /// Those that give this computer to the phone do so no more: they are told
    /// now, or as soon as they are there.
    private func take(_ going: Computer, from hops: [Computer]) {
        for hop in hops {
            guard let way = going.profile.ways.first(where: { $0.over == hop.id }) else { continue }
            var kept = hop.profile.phone ?? Acquaintance()
            kept.leaving = (kept.leaving ?? []).filter { $0 != way.name } + [way.name]
            keep(kept, of: hop)
            Task { _ = try? await hop.neighbours.tell(on: hop) }
        }
    }

    /// The conversations in its Terminals.
    private func chats(of id: UUID) -> Set<String> {
        Set((computers.first { $0.id == id }?.terminals.values).map { $0.compactMap(\.conversation) } ?? [])
    }

    /// Nothing that was written for this computer is kept on this phone any more.
    private func forget(_ id: UUID) {
        (computers.first { $0.id == id }?.projects.shelf ?? .shared).forget(id)
        ChatWriting.forget(of: id, chats: chats(of: id), alone: !computers.contains { $0.id != id })
        list.forget(id)
        KeptLists.forget(id)
        Computer.forget(id)
        Task {
            do { try await KeptChats.shared.forget(id) } catch {
                notice = String(localized: "What was kept of its chats couldn’t be deleted from this device.")
            }
            do { try await DraftArchive.shared.forget(id) } catch {
                notice = String(localized: "Drafts of its Terminals couldn’t be deleted from this device.")
            }
            do { try await FileShelf.forget(id) } catch {
                notice = String(localized: "Drafts of its files couldn’t be deleted from this device.")
            }
        }
    }

    // MARK: Whose way it is

    /// The computers that are reached through this one alone.
    func behind(_ hop: Computer) -> [Computer] {
        computers.filter { host in
            !host.profile.byItself && !host.profile.ways.isEmpty
                && host.profile.ways.allSatisfy { $0.over == hop.id }
        }
    }

    /// Connects a computer, and before it the one it is reached through where
    /// that is not there. Says which of the two may need its person now: none
    /// where the way on is open already.
    func dial(_ host: Computer) -> Computer? {
        let first = host.waitsFor ?? host
        if first.forgot {
            connectAgain(first)
            return nil
        }
        for next in first === host ? [host] : [first, host] {
            switch next.state {
            case .idle, .suspended, .stopped: next.connect()
            case .online, .dialing, .login, .verify, .replaced: break
            }
        }
        return first
    }

    /// Another computer answers in its place, or in that of the one in between:
    /// its page is opened, and nothing is tried.
    func looks(at host: Computer) -> Bool {
        let first = host.waitsFor ?? host
        guard first.otherAt != nil else { return false }
        panel = .connection(first.id)
        return true
    }

    /// Under a computer's name where another has the same.
    func account(of host: Computer) -> String {
        host.profile.byItself ? host.profile.accountLabel : host.throughName ?? ""
    }

    /// Said under the name of a computer that does not answer, for those that
    /// are reached through it: once, and not of each of them.
    func waiting(on hop: Computer) -> String? {
        let behind = behind(hop)
        guard hop.silent, let first = behind.first else { return nil }
        return behind.count == 1
            ? String(localized: "Does not answer · \(first.profile.name) is reached through it")
            : String(localized: "Does not answer · \(behind.count) computers are reached through it")
    }

    /// Why a computer is not connected, for its own page. What keeps the one
    /// that it is reached through keeps it too.
    func why(_ host: Computer) -> String? {
        guard !host.online else { return nil }
        guard let hop = host.waitsFor else { return host.why }
        let name = hop.profile.name
        if hop.forgot { return String(localized: "\(name) no longer knows this phone") }
        return hop.silent
            ? String(localized: "\(name) does not answer, and \(host.profile.name) is reached through it") : hop.why
    }

    // MARK: One computer, two ways

    /// A computer was added by its address and turns out to be one that this
    /// phone reaches through another already. That one stays, with all that is
    /// kept for it here, and has the address and the sign-in from now on.
    func unite(_ new: Computer) {
        guard computers.contains(where: { $0 === new }), new.profile.byItself, new.profile.mode == .moonship,
            !adding.mistakes(new, in: self), let installation = new.profile.installation,
            let old = computers.first(where: {
                $0 !== new && !$0.profile.byItself && $0.profile.mode == .moonship
                    && $0.profile.installation == installation
            })
        else { return }
        let profile = old.profile.gaining(new.profile)
        // One that is not kept goes along as it is.
        var login = new.login
        do {
            for (from, to) in [(new.profile.key, profile.key), (new.profile.deviceKey, profile.deviceKey)] {
                guard let saved = try Vault.read(Credential.self, from) else { continue }
                try Vault.save(saved, to)
                try Vault.delete(from)
                if to == profile.key { login = nil }
            }
        } catch {
            notice = error.localizedDescription
            return
        }
        let front = focused == new.id
        old.disconnect()
        old.profile = profile
        adding.goOn(as: old.id, for: new.id)
        drop(new)
        forget(new.id)
        if front { show(old) }
        old.connect(credential: login)
        scheduleSave()
    }
}

extension Profile {
    /// The same computer, reached by the address of `other` from now on, and
    /// signed in to as that is. Its name, its place and what was written for
    /// it stay.
    func gaining(_ other: Profile) -> Profile {
        var next = other
        next.id = id
        next.name = name
        next.automatic = automatic
        next.selected = selected
        next.talkForm = talkForm
        next.through = through
        next.kind = kind ?? other.kind
        next.phone = phone ?? other.phone
        if other.phone?.joins == true { next.phone?.joins = true }
        next.draftAccount = draftAccount ?? endpoint.user
        return next
    }
}

extension Computer {
    /// A person finds this phone in the settings of that computer: it let the
    /// phone in by a code, or has told this phone what it calls it. One that is
    /// only signed in to shows it nowhere, and none does that has forgotten it.
    var listsThisPhone: Bool {
        !forgot && !neighbours.forgot && (profile.phone?.called != nil || profile.directAccess != nil)
    }

    /// A person let this phone connect to it without being asked again.
    var comesBack: Bool { profile.link != nil || profile.directAccess != nil || keepsLogin }

    /// What it runs, once it has said so itself or the one that leads to it has.
    private var system: String? {
        if let own = neighbours.answer?.here.system, !own.isEmpty { return own }
        guard let hop else { return nil }
        let row = hop.neighbours.answer?.known?.computers.first { row in
            profile.ways.contains { $0.over == hop.id && $0.name == row.name }
        }
        return row.flatMap { $0.system.isEmpty ? nil : $0.system }
    }

    /// Only a Mac has screens to show. One that has not said what it runs is
    /// asked for them.
    var hasScreens: Bool { system.map { $0.hasPrefix("macOS") } ?? true }

    /// It is a Mac that this phone reaches through another computer: its
    /// screens could be seen here, and do not come that way.
    var hidesScreens: Bool {
        directDestination == nil && (crossing != nil || !profile.byItself) && system?.hasPrefix("macOS") == true
    }

    /// The computer that this one is reached through now, or would be: none
    /// for one that is reached directly.
    var hop: Computer? {
        if let crossing { return lookup?(crossing.over) }
        guard !profile.byItself else { return nil }
        let over = profile.ways.compactMap { lookup?($0.over) }
        return over.first { $0.passage != nil } ?? over.first
    }

    /// The one that has to be there before this one can be: the computer it is
    /// reached through, while that is not connected.
    var waitsFor: Computer? {
        guard !online, let hop, hop.passage == nil else { return nil }
        return hop
    }

    /// Through which computer it is reached, as its row says it.
    var throughName: String? { hop.map { String(localized: "Through \($0.profile.name)") } }

    /// It was tried and does not answer: not while it is reached for the
    /// first time or has just been lost, nor where a person let it go.
    var silent: Bool { !forgot && misses > 0 && [.suspended, .dialing].contains(state) }

    /// It is being connected, and nothing says yet that this will not do. One
    /// that waits for another comes as that one does.
    var coming: Bool {
        if neighbours.joining { return true }
        if let waitsFor { return state != .idle && waitsFor.coming }
        return state == .dialing && misses == 0
    }
}

extension [String] {
    /// "studio", "studio and pc", "studio, mac-mini and pc".
    var inWords: String {
        guard count > 1, let last else { return first ?? "" }
        return String(localized: "\(dropLast().joined(separator: ", ")) and \(last)")
    }
}
