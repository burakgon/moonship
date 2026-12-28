import MoonshipBridge
import SwiftUI

/// What a person marked as unread again, on this phone alone and until they open it: an agent at rest has the sign of
/// an answer that nobody read. A computer that starts anew counts its Terminals from the first again, so they are
/// kept with the run they were in.
@MainActor enum ListUnread {
    private static func key(_ host: UUID) -> String { "list-unread-" + host.uuidString }

    static func read(_ host: Computer) -> Set<TerminalID> {
        guard let kept = UserDefaults.standard.dictionary(forKey: key(host.id)),
            kept["keeper"] as? Data == host.profile.keeper, let ids = kept["ids"] as? [Int]
        else { return [] }
        return Set(ids.compactMap(TerminalID.init(exactly:)))
    }

    static func keep(_ ids: Set<TerminalID>, of host: Computer) {
        guard !ids.isEmpty else { return UserDefaults.standard.removeObject(forKey: key(host.id)) }
        var kept: [String: Any] = ["ids": ids.map(Int.init)]
        if let keeper = host.profile.keeper { kept["keeper"] = keeper }
        UserDefaults.standard.set(kept, forKey: key(host.id))
    }

    /// The sign of one that rests and was marked.
    static func sign(_ state: WorkspaceState, _ marked: Bool) -> WorkspaceState { marked && state.rests ? .done : state }
}

extension Computer {
    func markUnread(_ id: TerminalID, _ on: Bool = true) {
        guard markedUnread.contains(id) != on else { return }
        if on { markedUnread.insert(id) } else { markedUnread.remove(id) }
        ListUnread.keep(markedUnread, of: self)
    }

    /// Of a workspace that rests the agent that is marked; nil where something is unread there already.
    func unreadMark(in ids: [TerminalID]) -> TerminalID? {
        guard ids.allSatisfy({ state(of: $0).rests }) else { return nil }
        return ids.first { facts[$0].map(OneName.isAgent) == true }
    }
}

extension Computer {
    /// On every device of its computer, until somebody looks at it; one of before 0.51 cannot, and it is so here alone.
    func unread(_ id: TerminalID) {
        Task { if await list(["unseen", String(id)]) != nil { markUnread(id) } }
    }
}

struct UnreadItem: View {
    let host: Computer
    let terminals: [TerminalID]

    var body: some View {
        if let id = host.unreadMark(in: terminals) {
            Button("Mark as Unread", systemImage: "envelope.badge") { host.unread(id) }
                .accessibilityIdentifier("row-unread")
        }
    }
}
