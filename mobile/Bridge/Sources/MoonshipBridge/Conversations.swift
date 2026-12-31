import Foundation

/// A conversation an agent keeps on a computer, as `projects conversations`
/// tells it, to go on with in its own folder.
public struct Conversation: Sendable, Equatable {
    /// `claude`, `codex` and the others of `agents`.
    public let agent: String
    /// The agent's own id of it, or that of its chat.
    public let id: String
    public let title: String
    public let folder: String
    /// When it was last used, in milliseconds since 1970.
    public let used: UInt64
    /// It can go on as a chat on that computer.
    public let chat: Bool
    /// A program outside Moonship's tabs may have it open.
    public let running: Bool
    /// The Terminal of that computer it is open in.
    public let terminal: TerminalID?
    /// It is known from what Moonship keeps of its chat there alone, and
    /// opens again as that chat, never in a Terminal.
    public let journal: Bool
    /// Where it goes on since: what is said here now is not heard there (0.54).
    public let wentOn: WentOn?
    /// The account that has it, by the profile it goes on through, as
    /// `claude@work`; empty for the one its agent has as it is installed.
    public let profile: String

    public struct WentOn: Sendable, Equatable {
        /// The account's name, or the computer's.
        public let to: String
        public let isComputer: Bool

        public init(to: String, isComputer: Bool) {
            self.to = to
            self.isComputer = isComputer
        }
    }

    public init(
        agent: String, id: String, title: String, folder: String, used: UInt64, chat: Bool, running: Bool,
        terminal: TerminalID?, journal: Bool = false, wentOn: WentOn? = nil, profile: String = ""
    ) {
        self.agent = agent
        self.id = id
        self.title = title
        self.folder = folder
        self.used = used
        self.chat = chat
        self.running = running
        self.terminal = terminal
        self.journal = journal
        self.wentOn = wentOn
        self.profile = profile
    }

    /// One of two agents may have the same id, and so may a copy that another
    /// account has of it.
    public var key: String { profile.isEmpty ? agent + " " + id : agent + " " + id + " " + profile }

    /// It runs outside the tabs: it is not started again.
    public var elsewhere: Bool { running && terminal == nil }

    /// The agents whose conversations are listed. A row of another one is
    /// left out: this app could not say what it is.
    public static let agents = [
        "claude", "codex", "antigravity", "pi", "opencode", "gemini", "qwen", "auggie", "kimi", "cline", "droid",
    ]
}

extension Sequence<Conversation> {
    /// The one that `agent` calls `id`, where no more than that is known: of
    /// two accounts that each have one by it, the one that is open.
    public func called(_ id: String, by agent: String) -> Conversation? {
        let named = filter { $0.agent == agent && $0.id == id }
        return named.first { $0.terminal != nil } ?? named.first
    }
}

extension Conversation: Decodable {
    private enum Key: String, CodingKey { case agent, id, title, folder, used, chat, running, terminal, journal, wentOn, profile }
    private enum Went: String, CodingKey { case to, of }

    public init(from decoder: any Decoder) throws {
        let row = try decoder.container(keyedBy: Key.self)
        // What is drawn is one line of words: a control character in it is
        // no title, and the row is not whole.
        func text(_ key: Key) throws -> String {
            let value = try row.decode(String.self, forKey: key)
            guard !value.isEmpty, !value.unicodeScalars.contains(where: { $0.properties.generalCategory == .control })
            else { throw BridgeFailure.malformed }
            return value
        }
        agent = try text(.agent)
        id = try text(.id)
        title = try text(.title)
        folder = try text(.folder)
        used = try row.decode(UInt64.self, forKey: .used)
        chat = try row.decodeIfPresent(Bool.self, forKey: .chat) == true
        running = try row.decodeIfPresent(Bool.self, forKey: .running) == true
        terminal = try row.decodeIfPresent(TerminalID.self, forKey: .terminal)
        journal = try row.decodeIfPresent(Bool.self, forKey: .journal) == true
        profile = try row.decodeIfPresent(String.self, forKey: .profile) ?? ""
        let went = try? row.nestedContainer(keyedBy: Went.self, forKey: .wentOn)
        let to = (try? went?.decode(String.self, forKey: .to))?.filter { !$0.isNewline } ?? ""
        wentOn = to.isEmpty ? nil : WentOn(to: to, isComputer: (try? went?.decode(String.self, forKey: .of)) == "computer")
        guard Self.agents.contains(agent), folder.hasPrefix("/"), terminal != 0 else { throw BridgeFailure.malformed }
    }
}

/// The answer to `projects conversations`: the rows that are whole, newest
/// first as the computer tells them.
private struct ConversationList: ProjectResponse {
    let version: Int
    let conversations: [Conversation]

    /// A row that is not whole is left out; the others stay.
    private struct Row: Decodable {
        let conversation: Conversation?
        init(from decoder: any Decoder) throws { conversation = try? Conversation(from: decoder) }
    }

    private enum Key: String, CodingKey { case version, conversations }

    init(from decoder: any Decoder) throws {
        let list = try decoder.container(keyedBy: Key.self)
        version = try list.decode(Int.self, forKey: .version)
        conversations = try list.decode([Row].self, forKey: .conversations).compactMap(\.conversation)
    }

    func validate() throws {}
}

extension Bridge {
    /// The conversations of the agents on this computer. Only one whose list
    /// says `conversations` has them.
    public func conversations() async throws -> [Conversation] {
        let list: ConversationList = try await project("conversations")
        return list.conversations
    }

    /// Goes on with a conversation in its own folder, as a chat or in a
    /// Terminal, and answers the Terminal that has it: the one it was open in
    /// already, if it was. It starts a program, so it is never sent again by
    /// itself; a refusal is the computer's sentence.
    ///
    /// Whose it is goes along, for a copy of it in another account has the same
    /// id. A computer from before 0.61 does not know those words and begins
    /// nothing by them: it is asked without, and takes the one it finds first.
    public func resume(_ conversation: Conversation, chat: Bool) async throws -> TerminalID {
        let args = [conversation.agent, conversation.id] + (chat ? ["chat"] : [])
        let result: ProjectLaunch
        do {
            result = try await project("resume", args: args + ["through", conversation.profile])
        } catch let failure as BridgeFailure where failure.unknownThere {
            result = try await project("resume", args: args)
        }
        return result.terminal
    }
}
