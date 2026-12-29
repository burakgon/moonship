/// An agent that has a conversation in this chat (0.54): it goes on here at a press, with what was said since.
public struct ChatHad: Sendable, Equatable, Identifiable {
    /// What a request names it by: the agent, or one of its profiles.
    public let agent: String
    public let name: String
    public var id: String { agent }

    init?(_ value: ChatValue) {
        guard let agent = value["agent"]?.string, !agent.isEmpty else { return nil }
        self.agent = agent
        name = value["name"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? agent
    }
}

/// A scheduled task that writes into this chat (0.54).
public struct ChatTask: Sendable, Equatable, Identifiable {
    /// What became of its last run, by its word: "done", "failed", "missed"; and why, in words.
    public struct Last: Sendable, Equatable {
        public let at: Double
        public let end: String
        public let why: String
    }

    public let id: String
    public let name: String
    /// When it runs, in its computer's words: "Every weekday at 09:00".
    public let when: String
    /// In milliseconds since 1970; none of one that is paused or whose times are over.
    public let next: Double?
    public let isPaused: Bool
    public let runs: Bool
    public let last: Last?

    init?(_ value: ChatValue) {
        guard let id = value["id"]?.string, !id.isEmpty else { return nil }
        self.id = id
        name = value["name"]?.string ?? ""
        when = value["when"]?.string ?? ""
        next = value["next"]?.number.flatMap { $0.isFinite && $0 > 0 ? $0 : nil }
        isPaused = value["paused"]?.bool ?? false
        runs = value["runs"]?.bool ?? false
        last = value["last"].flatMap { last in
            last["end"]?.string.map {
                Last(at: last["at"]?.number ?? 0, end: $0, why: last["why"]?.string ?? "")
            }
        }
    }
}

/// What the whole conversation changed in one of the repositories it works in (0.54).
public struct ChatRepository: Sendable, Equatable, Identifiable {
    public struct Pull: Sendable, Equatable {
        public let number: Int
        public let url: String
        /// "open", "merged", "closed", "draft"; empty where nothing tells.
        public let state: String
    }

    public let id: String
    public let name: String
    public let folder: String
    public let branch: String?
    /// How many files, and lines put in and taken out; none where Git keeps the states no longer.
    public let files: Int?
    public let added, removed: Int?
    public let pull: Pull?

    init?(_ value: ChatValue) {
        guard let folder = value["folder"]?.string, !folder.isEmpty else { return nil }
        self.folder = folder
        id = value["id"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? folder
        name = value["name"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? folder
        branch = value["branch"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        (files, added, removed) = (value["files"]?.int, value["add"]?.int, value["del"]?.int)
        pull = value["pull"].flatMap { pull in
            guard let number = pull["number"]?.int, let url = pull["url"]?.string, !url.isEmpty else { return nil }
            return Pull(number: number, url: url, state: pull["state"]?.string ?? "")
        }
    }
}

/// Who stopped a turn, where that was no person (0.54): a program in one of its computer's Terminals.
public struct ChatStopper: Sendable, Equatable {
    public let terminal: Int?
    public let name: String?

    init?(_ value: ChatValue?) {
        guard let value, value["as"]?.string == "agent" else { return nil }
        terminal = value["terminal"]?.int.flatMap { $0 > 0 ? $0 : nil }
        name = value["name"]?.string.flatMap { $0.isEmpty ? nil : $0 }
    }
}

extension ChatState {
    /// The agents that were here before the one there now, the last first.
    public var had: [ChatHad] { (fields["had"]?.array ?? []).compactMap(ChatHad.init) }
    public var tasks: [ChatTask] { (fields["tasks"]?.array ?? []).compactMap(ChatTask.init) }
    /// It follows its agent's own program in a Terminal, which closes where another goes on.
    public var follows: Bool { fields["follows"]?.bool == true }
}

extension ChatItem {
    /// Of a turn that no person stopped.
    public var stopper: ChatStopper? { ChatStopper(self["stopper"]) }
}

/// What came of a wish that another agent goes on in the chat.
public enum ChatHandOver: Sendable, Equatable {
    /// It goes on. `terminal`: in another than the one it was in.
    case goes(name: String, terminal: Int?)
    /// These run beside the one there and end with it: the person says whether they may.
    case ends([String])
}

extension ChatSession {
    /// Has the agent `to` go on in this chat, which begins anew for it with all that was said. `ends`: what runs
    /// beside the one there may end.
    public func goesOn(with to: String, ends: Bool = false) async throws -> ChatHandOver {
        var line: [String: Any] = ["do": "agent", "to": to]
        if ends { line["ends"] = true }
        do {
            let told = try await request(line, again: false)
            return .goes(name: told["name"]?.string ?? to, terminal: told["terminal"]?.int)
        } catch ChatFailure.ends(_, let names) where !ends {
            return .ends(names)
        } catch ChatFailure.ends(let why, _) {
            throw ChatFailure.refused(why)
        }
    }

    /// Pauses a scheduled task of it, has it go on or run now, or takes it away.
    public func task(_ id: String, _ act: String) async throws {
        try await request(["do": "task", "id": id, "act": act], again: false)
    }

    /// What it changed in each repository of its work.
    public func repositories() async throws -> [ChatRepository] {
        let told = try await request(["do": "repositories"], again: false)
        return (told["repositories"]?.array ?? []).compactMap(ChatRepository.init)
    }
}
