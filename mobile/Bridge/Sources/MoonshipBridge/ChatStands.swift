import Foundation

// What the state of a chat tells beside its turns: the pull requests of the conversation, the goal it works on, the
// servers it left going, what a long one costs to go on with, and the conversations that began in it.

/// A pull request of a conversation, and how it stands (0.51).
public struct ChatPull: Sendable, Equatable, Identifiable {
    public let url: String
    /// "team/orbit".
    public let repository: String
    public let number: Int
    /// Its repository is the one the conversation works in.
    public let own: Bool
    public let title: String
    /// open, draft, merged or closed; empty where nothing is known of it.
    public let state: String
    public let base, head: String
    public let conflict: Bool
    public let checks: Checks
    /// The one step its page has for it: resolve, ready, fix or merge.
    public let next: String?
    /// The ways its repository merges, the usual one first.
    public let methods: [String]
    public var id: String { url }

    public struct Checks: Sendable, Equatable {
        public let of, passed, failed, running: Int
    }

    init?(_ told: ChatValue) {
        guard let url = told["url"]?.string, url.hasPrefix("https://") || url.hasPrefix("http://"),
            let number = told["number"]?.int, number > 0
        else { return nil }
        func count(_ key: String) -> Int { max(0, told["checks"]?[key]?.int ?? 0) }
        (self.url, self.number) = (url, number)
        repository = told["repo"]?.string ?? ""
        own = told["own"]?.bool == true
        title = String((told["title"]?.string ?? "").prefix(512))
        state = told["state"]?.string ?? ""
        (base, head) = (told["base"]?.string ?? "", told["head"]?.string ?? "")
        conflict = told["conflict"]?.bool == true
        checks = Checks(of: count("of"), passed: count("passed"), failed: count("failed"), running: count("running"))
        next = told["next"]?.string.flatMap { ["resolve", "ready", "fix", "merge"].contains($0) ? $0 : nil }
        methods = (told["methods"]?.strings ?? []).filter { ["squash", "merge", "rebase"].contains($0) }
    }

    /// It may still change.
    public var isOpen: Bool { state == "open" || state == "draft" }
    /// What says that it stands another way than it did.
    public var stand: String {
        [state, next ?? "", conflict ? "conflict" : "", "\(checks.of) \(checks.passed) \(checks.failed)", head]
            .joined(separator: "|")
    }
    /// "#3", and of another repository "server #3".
    public var called: String {
        own || repository.isEmpty ? "#\(number)" : "\(repository.split(separator: "/").last ?? "") #\(number)"
    }

    /// The one that a chat's line is about: that with a next step, else the last that is still open.
    public static func first(of all: [ChatPull]) -> ChatPull? {
        all.first { $0.isOpen && $0.next != nil } ?? all.first(where: \.isOpen)
    }
}

/// What the agent works on until it holds (0.53).
public struct ChatGoal: Sendable, Equatable {
    public let text: String
    /// Why it does not hold yet, as the agent's own check says it.
    public let why: String?
    public let met: Bool

    init?(_ told: ChatValue?) {
        guard let text = told?["text"]?.string, !text.isEmpty else { return nil }
        self.text = text
        why = told?["why"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        met = told?["met"]?.bool == true
    }
}

/// A server that the conversation started and that listens now (0.53).
public struct ChatListens: Sendable, Equatable, Identifiable {
    public let port: Int
    public let url: URL?
    public let name: String?
    /// The command that started it is over, and it goes on by itself.
    public let left: Bool
    public var id: Int { port }

    init?(_ told: ChatValue) {
        guard let port = told["port"]?.int, (1...65535).contains(port) else { return nil }
        self.port = port
        url = told["url"]?.string.flatMap(URL.init(string:)).flatMap { ["http", "https"].contains($0.scheme) ? $0 : nil }
        name = told["name"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        left = told["by"]?.string == "left"
    }
}

/// A long conversation of which nothing is kept at hand any more (0.53): the next message goes with all of it, or once
/// it is compacted.
public struct ChatCold: Sendable, Equatable {
    public let tokens: Double
    public let first: Bool

    init?(_ told: ChatValue?) {
        guard let tokens = told?["tokens"]?.number, tokens.isFinite, tokens > 0 else { return nil }
        self.tokens = tokens
        first = told?["first"]?.bool == true
    }
}

/// A conversation that began in another, or that one began from (0.52).
public struct ChatKin: Sendable, Equatable, Identifiable {
    public let chat: String
    /// fork, own, side or continue.
    public let way: String
    public let agent, name: String
    /// The Terminal here that has it now.
    public let terminal: TerminalID?
    public let ended: Bool
    /// By which it opens again.
    public let session: String?
    /// Its agent has no record of it any more.
    public let gone: Bool
    public var id: String { chat }

    public init?(_ told: ChatValue?) {
        guard let told, let chat = told["chat"]?.string, !chat.isEmpty else { return nil }
        self.chat = chat
        way = told["as"]?.string ?? "fork"
        (agent, name) = (told["agent"]?.string ?? "", told["name"]?.string ?? "")
        terminal = told["terminal"]?.int.flatMap(TerminalID.init(exactly:))
        ended = told["ended"]?.bool == true
        session = told["session"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        gone = told["gone"]?.bool == true
    }
}

extension ChatState {
    /// Those that may still change first, the last to come first among them.
    public var pulls: [ChatPull] { (fields["pulls"]?.array ?? []).prefix(20).compactMap(ChatPull.init) }
    public var goal: ChatGoal? { ChatGoal(fields["goal"]) }
    public var servers: [ChatListens] { (fields["servers"]?.array ?? []).prefix(20).compactMap(ChatListens.init) }
    public var cold: ChatCold? { ChatCold(fields["cold"]) }
    /// Its limit still held as it went on (0.53): which of its tries comes at `goOn`, and of how many.
    public var goOnTry: (at: Int, of: Int)? {
        guard let at = fields["goOn"]?["try"]?.int, let of = fields["goOn"]?["tries"]?.int, at > 0, of >= at else { return nil }
        return (at, of)
    }
    /// How many conversations began in it by `way`, and what is another number once something of them changed.
    public func came(_ way: String) -> Int { max(0, fields["came"]?[way]?.int ?? 0) }
    public var cameRevision: Int? { fields["came"]?["rev"]?.int }
}
