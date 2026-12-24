import Foundation

/// How an agent stands with sleep, by the numbers its computer tells it by.
/// A sleeper has no program: its tab, its last screen and its conversation
/// are kept.
public enum Sleep: UInt32, Sendable {
    /// Nothing is told of it: a shell, a chat, a Helper, an agent that opens
    /// no conversation again, a computer that puts none to sleep.
    case untold
    /// Quiet: it can be put to sleep.
    case can
    /// Asleep, with what it said last.
    case asleep
    case waking
    /// It did not wake, with why, and sleeps on.
    case notWoken
    /// Awake, and not to be put to sleep as it is, with why.
    case notNow

    /// Its program does not run: what is typed goes nowhere until it is awake.
    public var off: Bool { self == .asleep || self == .waking || self == .notWoken }

    /// What is said with an agent that waits for the person, whose question
    /// needs the place of those words.
    static let asks = "Asks You"
}

/// What would be lost if an agent were put to sleep: named to the person
/// before.
public struct Lost: Sendable, Equatable {
    public enum Kind: String, Sendable, CaseIterable {
        /// Words at its prompt, not sent.
        case typed
        /// Programs it started that still run: their names, or how many.
        case runs
        /// A loop that sets its own pace.
        case loop
        /// Tasks for set times: those it sleeps through do not come.
        case later
        /// Words it was started with that it cannot be given again.
        case words
        /// Nobody can tell whether words stand at its prompt.
        case unseen
        /// Nobody can tell its model, its effort or its mode, which it forgets.
        case mode
    }

    public let kind: Kind
    public let names: [String]
    public let count: Int

    public init(_ kind: Kind, names: [String] = [], count: Int = 0) {
        (self.kind, self.names, self.count) = (kind, names, count)
    }

    /// A kind only a later computer knows cannot be named here either.
    init?(_ told: ChatValue) {
        guard let kind = told["kind"]?.string.flatMap(Kind.init) else { return nil }
        self.init(
            kind, names: (told["names"]?.array ?? []).compactMap(\.string).filter { !$0.isEmpty },
            count: max(told["count"]?.int ?? 0, 0))
    }
}

/// What came of putting agents to sleep, each by its Terminal: which sleep
/// now, with how many bytes their programs held; which would lose something
/// the person was not told of, and so stay awake; and which stay awake
/// whatever is said, with why.
public struct SleepTold: Sendable, Equatable {
    public let slept: [TerminalID: UInt64]
    public let asks: [TerminalID: [Lost]]
    public let stays: [TerminalID: String]

    init(_ told: ChatValue) throws {
        // No computer has a pebibyte of memory: what is told beyond that is
        // no figure to reckon with.
        slept = try Self.each(told["slept"]) { UInt64(min(max($0["freed"]?.number ?? 0, 0), 0x1p50)) }
        asks = try Self.each(told["asks"]) { ($0["lost"]?.array ?? []).compactMap(Lost.init) }
        stays = try Self.each(told["stays"]) { $0["why"]?.string ?? "" }
    }

    private static func each<Value>(_ rows: ChatValue?, read: (ChatValue) -> Value) throws -> [TerminalID: Value] {
        guard let rows = rows?.array else { throw BridgeFailure.malformed }
        return try Dictionary(
            rows.map { row in
                guard let id = row["id"]?.int.flatMap(TerminalID.init(exactly:)) else { throw BridgeFailure.malformed }
                return (id, read(row))
            }, uniquingKeysWith: { a, _ in a })
    }
}

extension Bridge {
    /// Puts agents to sleep that are quiet and would lose nothing but the
    /// kinds of `knowing`, which the person was told of.
    public func sleep(_ ids: [TerminalID], knowing: Set<Lost.Kind> = []) async throws -> SleepTold {
        try await SleepTold(projectAnswer(SleepWords.sleep(ids, knowing: knowing)))
    }

    /// Wakes agents, each in its own conversation. How each comes back is
    /// told with it.
    public func wake(_ ids: [TerminalID]) async throws {
        _ = try await projectAnswer(SleepWords.wake(ids))
    }
}

/// The words of both requests.
enum SleepWords {
    static func sleep(_ ids: [TerminalID], knowing: Set<Lost.Kind>) throws -> [String] {
        let known = Lost.Kind.allCases.filter(knowing.contains).map(\.rawValue)
        return try ["sleep", list(ids)] + (known.isEmpty ? [] : ["knowing", known.joined(separator: ",")])
    }

    static func wake(_ ids: [TerminalID]) throws -> [String] { try ["wake", list(ids)] }

    private static func list(_ ids: [TerminalID]) throws -> String {
        guard !ids.isEmpty else { throw BridgeFailure.malformed }
        return ids.map(String.init).joined(separator: ",")
    }
}
