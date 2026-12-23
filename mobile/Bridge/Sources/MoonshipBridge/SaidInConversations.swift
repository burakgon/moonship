import Foundation

/// A message that has the words looked for, as one line.
public struct SaidMessage: Sendable, Equatable {
    /// The person's, or the agent's.
    public let you: Bool
    /// Which message of the conversation it is, from 0.
    public let at: Int
    public let line: String
    /// Where the words are in it.
    public let spots: [Range<String.Index>]

    public init(you: Bool, at: Int, line: String, spots: [Range<String.Index>]) {
        self.you = you
        self.at = at
        self.line = line
        self.spots = spots
    }
}

/// A conversation in which the words were said.
public struct SaidConversation: Sendable, Equatable {
    public let conversation: Conversation
    public let lines: [SaidMessage]

    public init(conversation: Conversation, lines: [SaidMessage]) {
        self.conversation = conversation
        self.lines = lines
    }
}

/// Whose conversations a computer looks through for what was said.
public struct SearchedAgents: Sendable, Equatable {
    public struct Need: Sendable, Equatable {
        public let agent: String
        public let program: String
        public init(agent: String, program: String) {
            self.agent = agent
            self.program = program
        }
    }

    /// Whose are read there, as people call them.
    public var whole: [String]
    /// Of whom only the chats that were had there are.
    public var chats: [String]
    /// Whose cannot be without a program that is not there.
    public var needs: [Need]

    public init(whole: [String] = [], chats: [String] = [], needs: [Need] = []) {
        self.whole = whole
        self.chats = chats
        self.needs = needs
    }
}

/// What a computer found, as far as it read: `read` of its `of`
/// conversations, the newest first.
public struct SaidAnswer: Sendable, Equatable {
    public let found: [SaidConversation]
    public let read: Int
    public let of: Int
    /// None of a computer whose Moonship does not say it yet, and reads
    /// neither what was said to Pi nor to OpenCode.
    public let agents: SearchedAgents?

    public init(found: [SaidConversation], read: Int, of: Int, agents: SearchedAgents?) {
        self.found = found
        self.read = read
        self.of = of
        self.agents = agents
    }
}

extension SaidMessage: Decodable {
    private enum Key: String, CodingKey { case you, at, line, spots }

    public init(from decoder: any Decoder) throws {
        let row = try decoder.container(keyedBy: Key.self)
        you = try row.decodeIfPresent(Bool.self, forKey: .you) == true
        at = try row.decodeIfPresent(Int.self, forKey: .at) ?? 0
        line = try row.decode(String.self, forKey: .line)
        guard !line.isEmpty, !line.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
        else { throw BridgeFailure.malformed }
        // They are told in the bytes of the line; one that would begin or
        // end within a letter marks nothing.
        let (line, bytes) = (line, line.utf8)
        func place(_ byte: Int) -> String.Index? {
            guard byte >= 0, let at = bytes.index(bytes.startIndex, offsetBy: byte, limitedBy: bytes.endIndex)
            else { return nil }
            return String.Index(at, within: line)
        }
        spots = (try row.decodeIfPresent([[Int]].self, forKey: .spots) ?? []).compactMap { spot in
            guard spot.count == 2, spot[0] < spot[1], let from = place(spot[0]), let to = place(spot[1])
            else { return nil }
            return from..<to
        }
    }
}

extension SaidAnswer: ProjectResponse {
    var version: Int { 1 }
    func validate() throws {}

    private enum Key: String, CodingKey { case version, read, of, conversations, agents }
    private enum Hits: String, CodingKey { case hits }
    private enum Agent: String, CodingKey { case title, chats, needs }

    /// What is not whole is left out; the others stay.
    private struct Row: Decodable {
        let said: SaidConversation?
        init(from decoder: any Decoder) throws {
            guard let conversation = try? Conversation(from: decoder),
                let lines = try? decoder.container(keyedBy: Hits.self).decode([Line].self, forKey: .hits)
                    .compactMap(\.line), !lines.isEmpty
            else {
                said = nil
                return
            }
            said = SaidConversation(conversation: conversation, lines: lines)
        }
    }
    private struct Line: Decodable {
        let line: SaidMessage?
        init(from decoder: any Decoder) throws { line = try? SaidMessage(from: decoder) }
    }
    private struct Name: Decodable {
        let title: String?
        let chats: Bool
        let needs: String?
        init(from decoder: any Decoder) throws {
            let row = try? decoder.container(keyedBy: Agent.self)
            func text(_ key: Agent) -> String? {
                guard let text = try? row?.decode(String.self, forKey: key), (1...64).contains(text.utf8.count),
                    !text.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
                else { return nil }
                return text
            }
            title = text(.title)
            needs = text(.needs)
            chats = (try? row?.decode(Bool.self, forKey: .chats)) == true
        }
    }

    public init(from decoder: any Decoder) throws {
        let answer = try decoder.container(keyedBy: Key.self)
        guard try answer.decode(Int.self, forKey: .version) == 1 else { throw BridgeFailure.malformed }
        found = try answer.decode([Row].self, forKey: .conversations).compactMap(\.said)
        read = max(0, try answer.decodeIfPresent(Int.self, forKey: .read) ?? 0)
        of = max(0, try answer.decodeIfPresent(Int.self, forKey: .of) ?? 0)
        agents = try answer.decodeIfPresent([Name].self, forKey: .agents).map { names in
            var searched = SearchedAgents()
            for name in names {
                guard let title = name.title else { continue }
                if let program = name.needs {
                    searched.needs.append(.init(agent: title, program: program))
                } else if name.chats {
                    searched.chats.append(title)
                } else {
                    searched.whole.append(title)
                }
            }
            return searched
        }
    }
}

extension Bridge {
    /// The conversations in which `words` were said, by the person or the
    /// agent, from the `from`th on: the computer reads for a few seconds at
    /// most, and says how far it came. One of before that refuses it as
    /// unknown (`saidUnknown`).
    public func said(_ words: String, from: Int = 0) async throws -> SaidAnswer {
        try await project("conversations", args: ["--with", words] + (from > 0 ? ["--from", String(from)] : []))
    }
}

extension BridgeFailure {
    /// A computer whose Moonship does not know what was asked of it.
    public var unknownThere: Bool { self == .remote("Unknown Projects command.") }
}
