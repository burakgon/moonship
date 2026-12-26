import Foundation

/// How Moonship is set up in the agents of a computer, by which they learn to
/// ask each other, open pages and run servers: as its list tells it (0.43).
public struct MoonshipSetup: Sendable, Equatable, Decodable {
    /// How it stands in a profile.
    public enum State: String, Sendable, Decodable {
        case set
        /// Some of it was never there.
        case never
        /// Some of it was, and somebody took it away.
        case gone
        /// Something of it was changed, or is another's, and stays as it is.
        case changed
        /// It could not be put there.
        case cannot
        /// Codex is still to ask whether it may run the hook.
        case asks
    }

    public struct Row: Sendable, Equatable, Decodable {
        /// The profile, as the computer calls it.
        public let id: String
        public let state: State
        /// Why it could not be put there.
        public let why: String

        public init(_ id: String, _ state: State, why: String = "") {
            (self.id, self.state, self.why) = (id, state, why)
        }

        private enum Key: String, CodingKey { case id, state, why }

        public init(from decoder: any Decoder) throws {
            let row = try decoder.container(keyedBy: Key.self)
            self.init(
                try row.decode(String.self, forKey: .id), try row.decode(State.self, forKey: .state),
                why: (try? row.decodeIfPresent(String.self, forKey: .why)) ?? "")
            guard !id.isEmpty else { throw BridgeFailure.malformed }
        }
    }

    /// What the person said of the agents of this computer; nil until then.
    public let said: Bool?
    public let rows: [Row]

    public init(said: Bool?, rows: [Row]) { (self.said, self.rows) = (said, rows) }

    private enum Key: String, CodingKey {
        case said
        case rows = "profiles"
    }

    /// A profile that stands in a way only a later Moonship knows is left out.
    public init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        let said = (try? list.decodeIfPresent(String.self, forKey: .said)) ?? nil
        self.init(said: said.map { $0 == "yes" }, rows: try list.decode(Lossy<Row>.self, forKey: .rows).items)
    }

    /// Out of the answer to whoever asked for it or said something of it.
    public init?(answer text: String) {
        struct Answer: Decodable { let agentSetup: MoonshipSetup }
        guard let told = try? JSONDecoder().decode(Answer.self, from: Data(text.utf8)) else { return nil }
        self = told.agentSetup
    }

    /// The profiles in which it stands so.
    public func ids(_ states: State...) -> [String] { rows.filter { states.contains($0.state) }.map(\.id) }

    /// What the computer is told to have it set up: the one yes for all its
    /// agents and those that come later; where the person said that before,
    /// each profile that lacks it. Nothing where none does.
    public var orders: [[String]] {
        let lacks = ids(.never, .gone)
        if said == true { return lacks.map { ["put", $0] } }
        return lacks.isEmpty && ids(.cannot).isEmpty ? [] : [["yes", "later"]]
    }
}
