import CryptoKit
import Foundation

// The profiles of a computer's browser, as the computer tells them (ADR-0088):
// which there are, which agents may use the pages of each, and in which one a
// new page opens. The computer's file is the one word on them. What a page of
// a profile keeps on this phone, as sign-ins, is this phone's own.

/// A computer's list of them.
public struct BrowserProfiles: Sendable, Equatable {
    /// The one that every browser has, and the one that keeps nothing.
    public static let standard = "default"
    public static let secret = "private"
    /// How many there may be of a person's own, and how long a name is.
    public static let most = 24
    public static let longest = 48
    /// The colours that one is marked with, by their numbers there.
    public static let colours: [UInt32] = [
        0x4f7dff, 0x2fb36b, 0xf08a24, 0x9b5cf6, 0xe84f9b, 0x1fa8b5, 0xd6a91c, 0xe0443e,
    ]

    /// Which agents may use the pages of a profile, by their accounts as the
    /// computer names those: `claude`, `claude@work`.
    public struct Agents: Sendable, Equatable {
        /// Every one may but `keys`, those that come later too; else `keys` alone.
        public let later: Bool
        public let keys: [String]

        public init(later: Bool = true, keys: [String] = []) { (self.later, self.keys) = (later, keys) }

        public func has(_ key: String) -> Bool { keys.contains(key) != later }

        /// The same with one let in or kept out.
        public func with(_ key: String, _ on: Bool) -> Agents {
            Agents(later: later, keys: keys.filter { $0 != key } + (on != later ? [key] : []))
        }

        /// The same with those that come later let in or kept out: the ones
        /// `known` now stay as they are.
        public func with(later: Bool, known: [String]) -> Agents {
            Agents(later: later, keys: known.filter { has($0) != later })
        }
    }

    public struct Profile: Sendable, Equatable, Identifiable {
        public let id: String
        public let name: String
        /// The number of its colour; none for the two that are always there.
        public let colour: Int?
        public let agents: Agents
        /// The person's own browser there that its sign-ins were brought from.
        public let from: String?

        public init(id: String, name: String, colour: Int? = nil, agents: Agents = Agents(), from: String? = nil) {
            (self.id, self.name, self.colour, self.agents, self.from) = (id, name, colour, agents, from)
        }

        /// A person made it, and can call it otherwise or remove it.
        public var isOwn: Bool { id != standard && id != secret }
    }

    public let profiles: [Profile]
    /// Where a new page opens that no project's profile takes.
    public let newPages: String
    /// A project's profile, by the project's folder.
    public let projects: [String: String]
    /// Where the pages of an agent open, by its account, whatever the project says.
    public let opens: [String: String]
    /// The one that was just made, in the answer to that.
    public let made: String?
    /// Those that a person removed there; nil from a Moonship that does not say.
    public let removed: Set<String>?

    public init(
        _ profiles: [Profile], newPages: String = standard, projects: [String: String] = [:],
        opens: [String: String] = [:], made: String? = nil, removed: Set<String>? = nil
    ) {
        (self.profiles, self.newPages, self.projects) = (profiles, newPages, projects)
        (self.opens, self.made, self.removed) = (opens, made, removed)
    }

    /// Out of its answer to whoever asked for the list or changed it.
    public init?(json text: String) {
        struct Whose: Decodable {
            let how: String?
            let keys: Lossy<String>?
        }
        struct Row: Decodable {
            let id, name: String
            let agents: Whose?
            let colour: Int?
            let from: String?
        }
        struct Answer: Decodable {
            let profiles: Lossy<Row>
            let `default`: String?
            let projects, opens: [String: String]?
            let made: String?
            let removed: Lossy<String>?
        }
        guard let told = try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)) else { return nil }
        var seen = Set<String>()
        let rows = told.profiles.items.filter { !$0.id.isEmpty && !$0.name.isEmpty && seen.insert($0.id).inserted }
        // What a later Moonship says of the agents is read as the least it can mean.
        let agents = { (whose: Whose?) in
            Agents(later: whose == nil || whose?.how == "but", keys: whose?.keys?.items ?? [])
        }
        self.init(
            rows.map {
                let colour = $0.colour.map { abs($0 % Self.colours.count) }
                return Profile(id: $0.id, name: $0.name, colour: colour, agents: agents($0.agents), from: $0.from)
            }, newPages: told.default ?? Self.standard, projects: told.projects ?? [:], opens: told.opens ?? [:],
            made: told.made, removed: told.removed.map { Set($0.items) })
        guard self[Self.standard] != nil else { return nil }
    }

    public subscript(id: String) -> Profile? { profiles.first { $0.id == id } }

    /// Whether what its pages kept goes: one can be missing because its line in
    /// the computer's file does not read, and nobody removed it.
    public func isGone(_ id: String) -> Bool { self[id] == nil && removed?.contains(id) != false }

    /// Where a new page of a project opens; nil for work in none.
    public func opening(in project: String?) -> String {
        let named = project.flatMap { projects[$0] } ?? newPages
        return self[named] == nil ? Self.standard : named
    }
}

extension BrowserProfiles {
    /// What keeps the sign-ins of a profile on this phone, for each computer
    /// its own: Default's is the computer's, as before there were others.
    public static func store(of profile: String, on computer: UUID) -> UUID {
        guard profile != standard else { return computer }
        let words = Data((computer.uuidString + "/" + profile).utf8)
        var bytes = Array(SHA256.hash(data: words).prefix(16))
        (bytes[6], bytes[8]) = (bytes[6] & 0x0f | 0x80, bytes[8] & 0x3f | 0x80)
        return bytes.withUnsafeBytes { UUID(uuid: $0.loadUnaligned(as: uuid_t.self)) }
    }
}

extension Request {
    /// Something of the profiles of a computer's browser: the list, or one
    /// thing that is changed. The answer is the list as it is then.
    public static func browser(_ words: String...) -> Request { .profiles(["browser"] + words) }

    /// Has these agents use a profile.
    public static func browser(_ agents: BrowserProfiles.Agents, use profile: String) -> Request {
        .profiles(["browser", "agents", profile, agents.later ? "but" : "only"] + agents.keys)
    }

    /// Asked again it does no harm.
    var readsBrowser: Bool { if case .profiles(["browser", "list"]) = self { true } else { false } }
}
