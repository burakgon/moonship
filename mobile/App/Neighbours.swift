import Foundation
import MoonshipBridge
import MoonshipLink
import Observation

/// A way to a computer over another one of this phone.
struct Way: Codable, Hashable {
    let over: UUID
    /// What the computer in between calls it in a way through it.
    var name: String
    /// How that computer shows it: the name it has here until a person gives
    /// it another one here.
    var title: String
}

/// What this phone keeps of a computer that knows it, beside the way there.
struct Acquaintance: Codable, Equatable {
    /// How the computer called this phone when it last said so.
    var called: String?
    /// The name a person gave this phone, as it was told there.
    var told: String?
    /// Computers of it that a person took from this phone and that it still
    /// has to be told of.
    var leaving: [String]?
    /// A person added the computer here, and it was not told of that yet: one
    /// on which this phone was removed before knows it again by that.
    var joins: Bool?

    var empty: Bool { self == Self() }
}

/// What a computer says of this phone and of the computers it is connected
/// with itself. It is asked once on every connection, by which it knows whose
/// that is, and again when its list of projects comes with another number.
@MainActor @Observable
final class Neighbours {
    /// Its last answer. It stays while the computer is away.
    private(set) var answer: NetworkAnswer?
    /// Its Moonship does not know of phones: that is only ever said by its
    /// list of projects, not by a question that failed.
    private(set) var older = false
    /// What a person pressed and what it has not answered to yet, by turns.
    private var pressed = [Int: [NetworkQuestion.Change]]()
    @ObservationIgnored private weak var link: Bridge?
    @ObservationIgnored private var asked: UInt64?
    @ObservationIgnored private var looking: Task<Void, Never>?
    @ObservationIgnored private var turns = 0
    @ObservationIgnored private var taken = 0
    /// What this phone is called, on its way to it now.
    @ObservationIgnored private var naming: String?
    /// Takes in what came: called for each answer, the newest last.
    @ObservationIgnored var heard: ((NetworkAnswer, NetworkQuestion) -> Void)?
    #if DEBUG && targetEnvironment(simulator)
        /// What answers for the computer in pictures and tests.
        @ObservationIgnored var script: ScriptedNetwork?
    #endif

    /// This phone was removed there, and could still sign in.
    var forgot: Bool { answer.map { $0.known == nil } ?? false }

    /// This computer of it is being put on this phone.
    func comes(_ name: String) -> Bool {
        pressed.values.joined().contains { change in
            switch change {
            case .useAll: true
            case .use(let names): names.contains(name)
            default: false
            }
        }
    }

    /// It is being told what a person says to this question of an agent.
    func answers(_ id: UInt64) -> Bool {
        pressed.values.joined().contains { if case .answer(id, _) = $0 { true } else { false } }
    }

    /// It is being told that a person wants it to know this phone again.
    var joining: Bool { pressed.values.contains { $0.contains(.join) } }

    /// Tells it this name of the phone, but where that is on its way.
    func hear(of name: String, on host: Computer) {
        guard naming != name else { return }
        naming = name
        Task {
            _ = try? await tell(on: host)
            naming = nil
        }
    }

    /// The computer's list of projects came: with the number of its last
    /// change, or without one where its Moonship is older.
    func listed(_ number: UInt64?, on host: Computer) {
        #if DEBUG && targetEnvironment(simulator)
            let number = script.map(\.number) ?? number
        #endif
        guard host.passage != nil, let bridge = host.bridge else { return }
        guard let number else {
            stop()
            if !older { (older, answer) = (true, nil) }
            return
        }
        if older { older = false }
        if link === bridge, number == asked || number == answer?.revision { return }
        (link, asked) = (bridge, number)
        looking?.cancel()
        looking = Task { [weak self, weak host, weak bridge] in
            var pause = Duration.seconds(1)
            while !Task.isCancelled, let self, let host, let bridge, host.bridge === bridge {
                do {
                    try await tell(on: host)
                    return
                } catch {
                    // It knows of phones: whatever went wrong passes.
                    try? await Task.sleep(for: pause)
                    pause = min(pause * 2, .seconds(60))
                }
            }
        }
    }

    /// Asks the computer, with what is to change there. What it answers is
    /// how things are from then on.
    @discardableResult
    func tell(_ changes: [NetworkQuestion.Change] = [], on host: Computer) async throws -> NetworkAnswer {
        guard let passage = host.passage, let bridge = host.bridge else { throw BridgeFailure.disconnected }
        turns += 1
        let turn = turns
        if !changes.isEmpty { pressed[turn] = changes }
        defer { if !changes.isEmpty { pressed[turn] = nil } }
        let phone = ThisPhone.shared
        let kept = host.profile.phone ?? Acquaintance()
        let question = NetworkQuestion(try phone.told(), kept.told(changes, by: phone, forgot: forgot))
        let answer = try await ask(question, over: passage)
        guard host.bridge === bridge else { throw BridgeFailure.disconnected }
        // One that was asked later may have been answered before.
        if turn > taken {
            taken = turn
            self.answer = answer
            heard?(answer, question)
        }
        return answer
    }

    private func ask(_ question: NetworkQuestion, over passage: Passage) async throws -> NetworkAnswer {
        #if DEBUG && targetEnvironment(simulator)
            if let script { return try await script.answer(question) }
        #endif
        return try await passage.ask(question)
    }

    func stop() {
        looking?.cancel()
        looking = nil
        (link, asked) = (nil, nil)
    }
}

extension Acquaintance {
    /// What the computer is told with a question: these changes, and what else
    /// waits to be told. One that does not know this phone, or is to forget it,
    /// has no use for that.
    @MainActor func told(_ changes: [NetworkQuestion.Change], by phone: ThisPhone, forgot: Bool)
        -> [NetworkQuestion.Change]
    {
        guard !changes.contains(.forget) else { return changes }
        var all = changes
        if joins == true, !all.contains(.join) { all.insert(.join, at: 0) }
        guard all.contains(.join) || !forgot else { return all }
        if told != phone.given { all.append(.name(phone.name)) }
        if let leaving, !leaving.isEmpty { all.append(.leave(leaving)) }
        return all
    }

    /// The name this phone is to have from now on, where the computer calls it
    /// otherwise than before: a person gave it that name there.
    func given(_ name: String, to phone: String, asked: [NetworkQuestion.Change]) -> String? {
        // What it was told just now it says in return.
        for case .name in asked { return nil }
        guard name != called, !ThisPhone.same(name, as: phone) else { return nil }
        return name
    }
}

extension Profile {
    /// It has an address of its own: this phone can reach it by itself.
    var byItself: Bool { !endpoint.host.isEmpty }
    var ways: [Way] {
        get { through ?? [] }
        set { through = newValue.isEmpty ? nil : newValue }
    }
    /// What it is: as it or another computer has said, else as its name says.
    var device: NetworkAnswer.Kind { kind.flatMap(NetworkAnswer.Kind.init(rawValue:)) ?? .init(called: name) }
}

extension NetworkAnswer.Kind {
    /// What a computer is by its name, until one has said more of it.
    init(called name: String) {
        self = ["book", "laptop"].contains { name.localizedCaseInsensitiveContains($0) } ? .laptop : .desktop
    }

    /// What it is drawn as.
    var symbol: String {
        switch self {
        case .laptop: "laptopcomputer"
        case .desktop: "desktopcomputer"
        case .server: "server.rack"
        }
    }
}
