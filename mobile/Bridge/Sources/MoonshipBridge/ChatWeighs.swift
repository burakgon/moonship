import Foundation

/// What an extension that works in the agent says of itself for now, in one line (0.53). `id` stays the same while it
/// says something else.
public struct ChatSays: Sendable, Equatable, Identifiable {
    public let id, text: String

    init?(_ value: ChatValue) {
        guard let id = value["id"]?.string, let text = value["text"]?.string else { return nil }
        let line = text.split(whereSeparator: \.isNewline).joined(separator: " ").trimmingCharacters(in: .whitespaces)
        guard !line.isEmpty else { return nil }
        (self.id, self.text) = (id, String(line.prefix(200)))
    }
}

extension ChatState {
    /// What they say, in the order they came.
    public var status: [ChatSays] { Array((fields["status"]?.array ?? []).compactMap(ChatSays.init).prefix(12)) }
    /// Its computer is short of memory, and the agent uses much of it: the sentence that says so (0.53).
    public var memory: String? { fields["memory"]?["text"]?.string.flatMap { $0.isEmpty ? nil : $0 } }
}

/// What a chat says of its end (0.53): its agent's last words, and what tests it ran last, with whether those passed.
public struct ChatLast: Sendable, Equatable {
    public let answer: String
    public let ran: String?
    public let well: Bool

    /// None in the answer of a chat whose program is of before.
    public init?(brief: [String: ChatValue]) {
        guard let last = brief["last"] else { return nil }
        answer = (last["answer"]?.string ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
        ran = last["ran"]?.string.flatMap { $0.isEmpty ? nil : $0 }
        well = last["well"]?.bool == true
    }
}

/// What one of several that were given the same task changed since it began (0.53).
public struct AbreastOne: Sendable, Equatable, Identifiable {
    public struct Changed: Sendable, Equatable {
        public let files, added, removed: Int
        public init(files: Int, added: Int, removed: Int) { (self.files, self.added, self.removed) = (files, added, removed) }
    }

    public let id, name: String
    /// None where that cannot be told, as where another branch stands there by now.
    public let changed: Changed?

    /// All of them, as `projects abreast ID` answers.
    public static func list(_ answer: ChatValue) -> [AbreastOne]? {
        answer["workspaces"]?.array?.prefix(64).compactMap { one in
            guard let id = one["id"]?.string, !id.isEmpty else { return nil }
            func count(_ key: String) -> Int? { one[key]?.int.map { min(max(0, $0), 9_999_999) } }
            let changed: Changed? =
                if let files = count("files"), let added = count("added"), let removed = count("removed") {
                    Changed(files: files, added: added, removed: removed)
                } else { nil }
            return AbreastOne(id: id, name: one["name"]?.string ?? "", changed: changed)
        }
    }
}
