import Foundation

// The MCP servers that Moonship keeps on a computer for its agents: which
// there are, and what is told of one before it goes to another computer.

/// A computer's list of them. It never has a value of theirs, which may be a key.
public struct McpList: Sendable, Equatable {
    public struct Server: Sendable, Equatable, Decodable {
        /// How it answered when it was tried last.
        public enum State: String, Sendable { case untried = "", works, signIn = "signin", failed }

        public let name: String
        /// It is reached by an address, and is no command that runs there.
        public let isAddress: Bool
        /// Its address or its command, told without values.
        public let shown: String
        public let state: State
        /// Why it failed, in the computer's words.
        public let why: String
        /// How many tools it has.
        public let tools: Int

        public init(
            name: String, isAddress: Bool = false, shown: String, state: State = .untried, why: String = "",
            tools: Int = 0
        ) {
            (self.name, self.isAddress, self.shown) = (name, isAddress, shown)
            (self.state, self.why, self.tools) = (state, why, tools)
        }

        private enum Key: String, CodingKey { case name, kind, shown, state, why, tools }
        private struct Tool: Decodable {}

        public init(from decoder: any Decoder) throws {
            let told = try decoder.container(keyedBy: Key.self)
            func words(_ key: Key) -> String { ((try? told.decodeIfPresent(String.self, forKey: key)) ?? nil) ?? "" }
            self.init(
                name: try told.decode(String.self, forKey: .name), isAddress: words(.kind) == "address",
                shown: words(.shown), state: State(rawValue: words(.state)) ?? .untried, why: words(.why),
                tools: (try? told.decode([Tool].self, forKey: .tools))?.count ?? 0)
        }

        /// Whether the two are one server: a key or a variable may differ.
        public func isSame(as other: Server) -> Bool { isAddress == other.isAddress && shown == other.shown }
    }

    /// The agents there, by the names the computer has for them.
    public let agents: [String]
    public let servers: [Server]
    /// Why its list does not read; empty where it does.
    public let problem: String
    /// What is still to be known of a server that was just taken out of the
    /// list: that an agent keeps it.
    public let note: String

    public init(agents: [String] = [], servers: [Server] = [], problem: String = "", note: String = "") {
        (self.agents, self.servers, self.problem, self.note) = (agents, servers, problem, note)
    }

    /// Out of its answer to whoever asked for the list or changed it.
    public init?(json text: String) {
        struct Agent: Decodable { let id: String }
        struct Answer: Decodable {
            let agents: Lossy<Agent>?
            let servers: Lossy<Server>
            let problem: String?
            let note: String?
        }
        guard let told = try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)) else { return nil }
        self.init(
            agents: told.agents?.items.map(\.id) ?? [], servers: told.servers.items, problem: told.problem ?? "",
            note: told.note ?? "")
    }

    /// The one of that name, by which two that differ only in case are one.
    public func server(_ name: String) -> Server? { servers.first { Self.key($0.name) == Self.key(name) } }

    public static func key(_ name: String) -> String { name.lowercased() }
}

/// What a person is told before a server goes to another computer: what goes
/// with it and what of it is only on this one, by names and places.
public struct McpAlong: Sendable, Equatable, Decodable {
    public let name: String
    /// Which state of the server this is of: changed since, it is not given.
    public let revision: Int
    /// A key without a name is in its address, and not in its command.
    public let address: Bool
    /// They are keys, and do not only look like some.
    public let sure: Bool
    /// The names of its keys, empty for one that has none.
    public let keys: [String]
    /// Places it is given that are on this computer.
    public let places: [String]
    /// Variables that every computer has with a value of its own.
    public let own: [String]
    /// What of it leads to this computer itself.
    public let leads: [String]
    /// Where its program is, and the name it starts by elsewhere.
    public let program, starts: String?

    public init?(json text: String) {
        guard let told = try? JSONDecoder().decode(Self.self, from: Data(text.utf8)) else { return nil }
        self = told
    }

    /// Whether a person has something to say to it.
    public var asks: Bool {
        !keys.isEmpty || !places.isEmpty || !own.isEmpty || !leads.isEmpty || !(program ?? "").isEmpty
    }
}

/// A server on its way from one computer to others. Its text may hold a key:
/// it is handed on as it is and kept nowhere, and it says nothing of itself.
public struct McpCarried: Sendable, Decodable, CustomStringConvertible, CustomReflectable {
    public let name: String
    public let add: String
    /// The agents that are not to have it.
    public let off: [String]

    public init?(json text: String) {
        guard let told = try? JSONDecoder().decode(Self.self, from: Data(text.utf8)) else { return nil }
        self = told
    }

    public var description: String { "a server on its way" }
    public var customMirror: Mirror { Mirror(self, children: [:]) }
}

extension Request {
    /// Something of a computer's MCP servers.
    public static func mcp(_ words: String...) -> Request { .profiles(["mcp"] + words) }

    /// What is asked of them, where something is.
    private var ofServers: String? {
        guard case .profiles(let words) = self, words.count > 1, words[0] == "mcp" else { return nil }
        return words[1]
    }

    /// How long an answer about them may take, a little more than the computer
    /// gives itself: a server that is tried has to start and to answer there.
    var waitsForServers: Int? {
        ofServers.map { word in
            switch word {
            case "try": 110
            case "list", "carry": 25
            default: 50
            }
        }
    }

    /// Asked again it does no harm.
    var readsServers: Bool { ofServers.map { ["list", "carry", "try"].contains($0) } ?? false }
}
