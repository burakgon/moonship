import MoonshipBridge
import SwiftUI

/// A kind of row that no chat is to show (0.54), as the window's. Never hidden is what was said, what asks or failed,
/// what runs, sub-agents and pull requests.
enum ChatRowKind: String, CaseIterable, Identifiable {
    case thoughts, reads, searches, edits, commands, web, tools
    /// The files a finished turn changed, and what ran in it, under its answer.
    case files, ran
    var id: Self { self }

    /// Of a step or a thought.
    init?(of item: ChatItem) {
        if item.kind == "thought" { self = .thoughts; return }
        guard item.kind == "step" else { return nil }
        switch item["verb"]?.string {
        case "read": self = .reads
        case "search": self = .searches
        case "edit": self = .edits
        case "run": self = .commands
        case "fetch": self = .web
        case "tool": self = .tools
        default: return nil
        }
    }

    var name: LocalizedStringResource {
        switch self {
        case .thoughts: "Thoughts"
        case .reads: "Reading Files"
        case .searches: "Searches"
        // Not what an agent does by itself, which is called so too.
        case .edits: LocalizedStringResource("kind.edits", defaultValue: "Edits")
        case .commands: "Commands"
        case .web: "Web Pages"
        case .tools: "Tools"
        case .files: "Changed Files"
        case .ran: "What Ran"
        }
    }

    /// The way there, in the menu of one of its rows.
    var hide: LocalizedStringKey {
        switch self {
        case .thoughts: "Hide Thoughts in Chats"
        case .reads: "Hide Reading Files in Chats"
        case .searches: "Hide Searches in Chats"
        case .edits: "Hide Edits in Chats"
        case .commands: "Hide Commands in Chats"
        case .web: "Hide Web Pages in Chats"
        case .tools: "Hide Tools in Chats"
        case .files: "Hide Changed Files in Chats"
        case .ran: "Hide What Ran in Chats"
        }
    }
}

/// Those that this phone's chats do not show, and the words of a newer Moonship, which stay as they are.
struct ChatHides: Equatable {
    static let key = "chat-hides"
    var kinds = Set<ChatRowKind>()
    private var others = [String]()

    init(_ kinds: Set<ChatRowKind> = []) { self.kinds = kinds }

    init(parse words: String) {
        for word in words.split(whereSeparator: { $0 == " " || $0 == "," }).map(String.init) where word != "none" {
            if let kind = ChatRowKind(rawValue: word) { kinds.insert(kind) } else { others.append(word) }
        }
    }

    var value: String {
        let words = all.map(\.rawValue) + others
        return words.isEmpty ? "none" : words.joined(separator: " ")
    }

    var all: [ChatRowKind] { ChatRowKind.allCases.filter(kinds.contains) }
    func has(_ kind: ChatRowKind) -> Bool { kinds.contains(kind) }

    static var current: Self { .init(parse: UserDefaults.standard.string(forKey: key) ?? "") }

    /// Chosen for every chat at once.
    static func set(_ kind: ChatRowKind, hidden: Bool) {
        var now = current
        if hidden { now.kinds.insert(kind) } else { now.kinds.remove(kind) }
        UserDefaults.standard.set(now.value, forKey: key)
        NotificationCenter.default.post(name: ChatShows.changed, object: nil)
    }
}

extension ChatFeed {
    /// The kind of a step or a thought that can go from sight: it ended well, and is of the turn itself.
    static func hideable(_ item: ChatItem) -> ChatRowKind? {
        guard item["in"] == nil, item.turn != nil, item.state != "doing", !item.open, !wentWrong(item) else { return nil }
        return ChatRowKind(of: item)
    }
}

extension ChatItem {
    /// A turn without what is hidden of what stands under it. What went wrong in it stays.
    func without(_ hides: ChatHides) -> ChatItem {
        guard hides.has(.files) || hides.has(.ran) else { return self }
        var turn = self
        if hides.has(.files) { for name in ["files", "named", "checkpoint"] { turn.fields[name] = nil } }
        if hides.has(.ran), ["passed", "none"].contains(turn["ran"]?["line"]?.string ?? "none") { turn.fields["ran"] = nil }
        return turn
    }
}

/// In the menu of a row: none of its kind any more, in any chat.
struct ChatHideButton: View {
    let kind: ChatRowKind

    var body: some View {
        Button(kind.hide, systemImage: "eye.slash") { ChatHides.set(kind, hidden: true) }
            .accessibilityIdentifier("chat-hide-" + kind.rawValue)
    }
}

/// What is hidden in this phone's chats, and the way back; nothing while nothing is.
struct ChatHiddenRows: View {
    @AppStorage(ChatHides.key) private var words = ""

    var body: some View {
        let all = ChatHides(parse: words).all
        if !all.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                Text("Hidden in Chats").font(.subheadline).foregroundStyle(Ink.secondary).padding(.top, 6)
                    .accessibilityAddTraits(.isHeader)
                ForEach(all) { kind in
                    HStack {
                        Text(kind.name)
                        Spacer(minLength: 12)
                        Button("Show Again") { ChatHides.set(kind, hidden: false) }
                            .buttonStyle(.borderless)
                            .accessibilityLabel(Text("Show Again")).accessibilityHint(Text(kind.name))
                            .accessibilityIdentifier("chat-shows-" + kind.rawValue)
                    }
                    .frame(minHeight: Measure.target)
                }
            }
        }
    }
}

/// At the end of a turn's steps: how many of them are of a kind that no chat shows. A press shows them in it.
struct ChatHiddenLine: View {
    let count: Int
    let open: Bool
    let press: () -> Void

    var body: some View {
        Button(action: press) {
            ChatFold(words: count == 1 ? String(localized: "1 step hidden") : String(localized: "\(count) steps hidden"), open: open, among: true)
        }
        .buttonStyle(.plain)
        .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
        .accessibilityIdentifier("chat-hidden")
    }
}
