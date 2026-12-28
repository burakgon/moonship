import MoonshipBridge
import SwiftUI

/// In which chats of this phone words stand that were not sent: their rows in the list say so.
@MainActor @Observable final class ChatDraftsKept {
    static let shared = ChatDraftsKept()
    private(set) var chats: Set<String>

    init(_ store: UserDefaults = .standard) {
        let mark = "chat-draft-"
        chats = Set(
            store.dictionaryRepresentation().compactMap { key, value in
                key.hasPrefix(mark) && Self.says(value as? String) ? String(key.dropFirst(mark.count)) : nil
            })
    }

    static func says(_ words: String?) -> Bool { words?.contains { !$0.isWhitespace } == true }

    func set(_ chat: String, _ on: Bool) {
        guard chats.contains(chat) != on else { return }
        if on { chats.insert(chat) } else { chats.remove(chat) }
    }
}

extension Computer {
    /// Something waits unsent in the field of its chat, and that one is not in front.
    func hasDraft(_ id: TerminalID) -> Bool {
        guard selected != id, let chat = layout.chats[id] ?? layout.talks[id] else { return false }
        return ChatDraftsKept.shared.chats.contains(chat)
    }
}

extension ListRow {
    /// The conversation that the row is.
    func agent(of entry: ListEntry) -> TerminalID? {
        switch kind {
        case .agent(let n): entry.agents[n].id
        case .helper(let n): entry.helpers[n].id
        case .task: entry.one?.id
        default: nil
        }
    }
}
