import MoonshipBridge
import SwiftUI

/// That all of a chat goes on elsewhere, as its program tells it (0.52): under another account of its
/// agent, or on another computer with its code.
struct ChatCarried: Equatable {
    let to: String
    let isComputer: Bool
    let session: String
    let at: Double
    /// What is not there as it was here.
    let said: String

    init?(_ told: ChatValue?) {
        guard let told, let session = told["session"]?.string, !session.isEmpty else { return nil }
        self.session = session
        to = ChatVisible.text(told["to"]?.string ?? "")
        isComputer = told["of"]?.string == "computer"
        at = told["at"]?.number ?? 0
        said = ChatVisible.text(told["said"]?.string ?? "")
    }
}

/// How far it is on its way there.
struct ChatCarrying: Equatable {
    enum Does: Equatable { case open, stay, again, notNow, choose }

    let to: String
    let isComputer: Bool
    let at: String
    let part: Double
    let failed: String?
    /// Whoever carries it waits to be told to try again; else it is asked anew.
    let again: Bool
    let why: String

    init?(_ told: ChatValue?) {
        guard let told, let to = told["to"]?.string, !to.isEmpty else { return nil }
        self.to = ChatVisible.text(to)
        isComputer = told["of"]?.string == "computer"
        at = told["at"]?.string ?? ""
        part = min(max(told["part"]?.number ?? 0, 0), 1)
        failed = told["failed"]?.string
        again = told["again"]?.bool == true
        why = ChatVisible.text(told["why"]?.string ?? "")
    }

    /// Its agent asks for it, and nothing moves by that.
    var isAsked: Bool { isComputer && failed == nil && at == "asked" }

    func words(agent: String) -> String {
        guard isComputer else { return String(localized: "Goes on as \(to) in a moment…") }
        if isAsked {
            let why = why.hasSuffix(".") ? String(why.dropLast()) : why
            return why.isEmpty
                ? String(localized: "\(agent) asks to continue on \(to).")
                : String(localized: "\(agent) asks to continue on \(to): \(why).")
        }
        if let failed { return String(localized: "It could not continue on \(to).") + " " + ChatWords.local(failed) }
        switch at {
        case "waits": return String(localized: "Continues on \(to) when this turn ends. A message keeps it here.")
        case "packs": return String(localized: "On its way to \(to): packing…")
        case "sends": return String(localized: "On its way to \(to): \(Int((part * 100).rounded(.down)))%")
        // All of it is there: it cannot be taken back now.
        default: return String(localized: "Opens on \(to) in a moment…")
        }
    }

    var does: [Does] {
        if isAsked { return [.notNow, .choose] }
        if failed != nil { return [.stay, .again] }
        return isComputer && ["waits", "packs", "sends"].contains(at) ? [.stay] : []
    }
}

/// A computer where a chat can go on, and the account of its agent there. One that has the way to both
/// is asked: the chat's own, or another of this phone's.
struct ChatCarryPlace: Equatable, Identifiable {
    /// Who is asked, by this phone's id of it.
    let asks: UUID
    /// The names of both with that one; empty for that one itself.
    let from, to: String
    let title: String
    let installation: Data
    let online: Bool
    var profile: AgentProfile?
    /// Several accounts are there: each says which it is.
    var several = false

    var id: String { installation.base64EncodedString() + "/" + (profile?.id ?? "") }
    /// "studio", or "studio as Work".
    var called: String {
        guard several, let profile else { return title }
        return String(localized: "\(title) as \(profile.name.nilIfEmpty ?? profile.title)")
    }

    func order(of terminal: TerminalID) -> CarryOrder {
        CarryOrder(from: from, terminal: terminal, to: to, profile: profile?.id)
    }
}

/// What is asked before all of a chat goes on elsewhere.
enum ChatCarryAsk: Equatable {
    /// `limit`: its plan stopped it, and the person came from there.
    case account(String, limit: Bool)
    case computer(ChatCarryPlace, others: Bool)
    /// On which.
    case computers

    var id: String {
        switch self {
        case .account(let id, _): "account-" + id
        case .computer(let place, _): "computer-" + place.id
        case .computers: "computers"
        }
    }
}

/// What this phone knows of a chat's going elsewhere beside what its program tells.
@MainActor @Observable final class ChatMoving {
    /// It was pressed, and its program has yet to say that it is on its way.
    var leaving: String?
    /// Something is about to be sent in one that went on elsewhere; whether after the turn that runs.
    var sends: Bool?
    /// The time it went on elsewhere for which its person said to send here all the same.
    @ObservationIgnored var here: Double?
    /// It left from here for that computer; when it had gone elsewhere before.
    @ObservationIgnored var left: (place: ChatCarryPlace, before: Double?)?
    /// It is open there: whoever waited for it where they asked goes along.
    var arrived: ChatCarryPlace?
}

extension ChatFeed {
    var carried: ChatCarried? { over ? nil : ChatCarried(state?["carried"]) }
    var carrying: ChatCarrying? { over ? nil : ChatCarrying(state?["carry"]) }

    /// It is on its way to somewhere, and nothing else can be asked of that.
    var isLeaving: Bool { onward.leaving != nil || carrying.map { !$0.isAsked } == true }

    /// How many tokens are read once more.
    var tokensHeld: Double? { state?["context"]?["used"]?.number.flatMap { $0 > 0 ? $0 : nil } }

    /// Its other accounts that all of it can go on through.
    func accounts(on host: Computer, in terminal: Terminal) -> [AgentProfile] {
        guard state?.can.contains("account") == true, !isSide else { return [] }
        let (own, agent) = (account(on: host, in: terminal), program(on: host, in: terminal))
        return (host.agentProfiles ?? []).filter { !$0.hidden && $0.id != own && $0.agent == agent }
    }

    /// Before the first thing is sent in one that goes on elsewhere, its person is asked. Whether so.
    func asksWhere(after: Bool) -> Bool {
        guard let carried, carried.at != onward.here else { return false }
        onward.sends = after
        return true
    }

    /// What was asked for from here came to be.
    func followMoving() {
        guard ready else { return }
        if onward.leaving != nil, carrying != nil { onward.leaving = nil }
        if let left = onward.left, let carried, carried.isComputer, carried.at != left.before {
            onward.left = nil
            onward.arrived = left.place
        }
    }

    /// Where its line leads that says how far it is.
    func does(_ does: ChatCarrying.Does, of carrying: ChatCarrying, places: [ChatCarryPlace]) {
        let named = places.first { $0.online && ($0.to == carrying.to || $0.title == carrying.to) }
        switch does {
        case .open: break
        case .stay, .notNow:
            onward.left = nil
            ask(["do": "carry", "stay": true])
        case .again where carrying.again: ask(["do": "carry", "again": true])
        case .again, .choose:
            sheet = .carry(
                named.map { ChatCarryAsk.computer($0, others: places.count > 1) } ?? .computers)
        }
    }
}

extension Fleet {
    /// Where the chat of `host` can go on: each computer once, connected ones first, with a row for each
    /// account of its agent there that this phone knows of.
    func carryPlaces(for feed: ChatFeed, on host: Computer, in terminal: Terminal) -> [ChatCarryPlace] {
        guard feed.state?.can.contains("computer") == true, !feed.isSide else { return [] }
        let agent = feed.program(on: host, in: terminal)
        var found = [ChatCarryPlace]()
        for hop in [host] + computers where hop === host || hop.canInteract {
            guard let known = hop.neighbours.answer?.known, hop !== host || found.isEmpty else { continue }
            var from = ""
            if hop !== host {
                guard let own = host.profile.installation,
                    let row = known.computers.first(where: { $0.installation == own && $0.standing == .online })
                else { continue }
                from = row.name
                if let there = hop.profile.installation {
                    found.append(
                        ChatCarryPlace(
                            asks: hop.id, from: from, to: "", title: computerName(hop), installation: there,
                            online: true))
                }
            }
            for row in known.computers {
                guard let there = row.installation, there != host.profile.installation else { continue }
                found.append(
                    ChatCarryPlace(
                        asks: hop.id, from: from, to: row.name, title: row.title, installation: there,
                        online: row.standing == .online))
            }
        }
        var seen = Set<Data>()
        let each = (found.filter(\.online) + found.filter { !$0.online }).filter { seen.insert($0.installation).inserted }
        return each.flatMap { place -> [ChatCarryPlace] in
            let accounts = (on(place.installation)?.agentProfiles ?? []).filter { $0.agent == agent && !$0.hidden }
            guard place.online, !accounts.isEmpty else { return [place] }
            return accounts.map {
                var place = place
                (place.profile, place.several) = ($0, accounts.count > 1)
                return place
            }
        }
    }

    /// The person still stands where they asked for it, with nothing written or open meanwhile.
    private func waits(for feed: ChatFeed, in terminal: Terminal) -> Bool {
        currentTerminal === terminal && showsDetail && openPages.isEmpty && panel == nil && feed.sheet == nil
            && ChatAsk.words(feed.draft) == nil && feed.attached.isEmpty
    }

    /// All of it goes on as `profile`, in a copy. Whoever waits for that goes there.
    func carry(_ feed: ChatFeed, in terminal: Terminal, on host: Computer, as profile: AgentProfile, go: Bool) {
        guard feed.acts() else { return }
        var line: [String: Any] = ["do": "carry", "profile": profile.id]
        if go { line["go"] = true }
        Task {
            do {
                let told = try await feed.session.request(line, again: false)
                guard let session = told["session"]?.string, waits(for: feed, in: terminal) else { return }
                open(session, of: feed, in: terminal, on: host)
            } catch ChatFailure.refused(let why) {
                feed.problemWithSend = why
            } catch {}
        }
    }

    /// It goes to another computer, once its turn is over.
    func carry(_ feed: ChatFeed, in terminal: Terminal, to place: ChatCarryPlace, private files: [String], go: Bool) {
        guard feed.acts() else { return }
        guard let bridge = computers.first(where: { $0.id == place.asks && $0.canInteract })?.bridge else {
            return feed.problemWithSend = Self.noWay(to: place.title)
        }
        var order = place.order(of: terminal.id)
        if !files.isEmpty { order.private = files }
        if go { order.go = true }
        feed.problemWithSend = nil
        (feed.onward.leaving, feed.onward.left) = (place.title, (place, feed.carried?.at))
        Task {
            do {
                try await bridge.carry(order, key: CarryOrder.key)
            } catch {
                // Its state says how it is, where the answer alone was lost.
                if case BridgeFailure.remote = error {
                    feed.onward.left = nil
                    feed.problemWithSend = ResumeCopy.message(error)
                }
            }
            feed.onward.leaving = nil
        }
    }

    /// To where a chat goes on, off the line over its field.
    func openCarried(_ feed: ChatFeed, in terminal: Terminal, on host: Computer) {
        guard let carried = feed.carried else { return }
        guard carried.isComputer else { return open(carried.session, of: feed, in: terminal, on: host) }
        let place = carryPlaces(for: feed, on: host, in: terminal).first { $0.to == carried.to || $0.title == carried.to }
        guard let there = place.flatMap({ on($0.installation) }) ?? near(carried.to) else {
            return feed.problemWithSend = Self.noWay(to: carried.to)
        }
        open(carried.session, of: feed, in: terminal, on: there)
    }

    /// It is open on another computer: whoever waited for it goes along.
    func arrived(_ feed: ChatFeed, in terminal: Terminal, on place: ChatCarryPlace) {
        guard let carried = feed.carried, waits(for: feed, in: terminal), let there = on(place.installation),
            there.canInteract
        else { return }
        open(carried.session, of: feed, in: terminal, on: there)
    }

    func open(_ session: String, agent: String? = nil, of feed: ChatFeed, in terminal: Terminal, on host: Computer) {
        guard host.canInteract, let bridge = host.bridge else {
            return feed.problemWithSend = Self.noWay(to: computerName(host))
        }
        let agent = agent ?? feed.hello?.agent ?? ""
        let own = terminal.chatID != nil
        let before = currentTerminal
        Task {
            do {
                let id = try await bridge.resume(agent: agent, id: session, chat: own)
                host.projects.refresh(on: host)
                await host.awaitOpened(id, chat: own)
                // They went elsewhere meanwhile.
                guard currentTerminal === before else { return }
                select(host, id)
            } catch {
                feed.problemWithSend = ResumeCopy.message(error)
            }
        }
    }

    static func noWay(to computer: String) -> String {
        String(localized: "\(computer) is not connected here. Add it in Computers and Phones, and try again.")
    }
}
