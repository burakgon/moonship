import MoonshipBridge
import SwiftUI

/// What a search came upon, as its computer counted it (0.52): places in files, or files alone.
struct ChatFoundCount: Equatable {
    let count: Int
    let files: Bool
    /// It stopped before the end.
    let more: Bool

    init?(_ step: ChatItem) {
        guard let found = step["found"], let count = found["hits"]?.int ?? found["files"]?.int, count >= 0 else {
            return nil
        }
        self.count = count
        files = found["hits"]?.int == nil
        more = found["more"]?.bool == true
    }

    var words: String {
        if more { return files ? String(localized: "\(count)+ files") : String(localized: "\(count)+ found") }
        if files { return RepositoryWords.files(count) }
        return count == 1 ? String(localized: "1 found") : String(localized: "\(count) found")
    }
}

/// What the agent changed in its list of what is to be done (0.52), and how much of that was done then.
struct ChatListChange: Equatable {
    let done, of, more: Int
    let changed: [String]

    init?(_ step: ChatItem) {
        guard let list = step["list"], list.object != nil else { return nil }
        (done, of) = (max(0, list["done"]?.int ?? 0), max(0, list["of"]?.int ?? 0))
        more = max(0, list["more"]?.int ?? 0)
        changed = (list["changed"]?.array ?? []).compactMap { one in
            ChatAsk.words(one["text"]?.string).map { Self.line(one["how"]?.string ?? "", ChatVisible.text($0)) }
        }
    }

    /// What became of one. A word of a later computer is left out.
    private static func line(_ how: String, _ text: String) -> String {
        switch how {
        case "done": String(localized: "Done: \(text)")
        case "doing": String(localized: "In progress: \(text)")
        case "added": String(localized: "Added: \(text)")
        case "next": String(localized: "Next: \(text)")
        case "renamed": String(localized: "Renamed: \(text)")
        case "removed": String(localized: "Removed: \(text)")
        default: text
        }
    }
}

/// Under an opened step that changed the list: a line for each that is another now.
struct ChatListChanges: View {
    let list: ChatListChange

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ForEach(Array(list.changed.enumerated()), id: \.offset) { _, line in Text(verbatim: line) }
            if list.more > 0 { Text("And \(list.more) more") }
        }
        .chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
        .fixedSize(horizontal: false, vertical: true)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityIdentifier("chat-step-list")
    }
}

extension ChatItem {
    /// What the agent knows from this edit on (0.52), seen without opening it.
    var remembered: String? {
        guard state == "done", let memory = self["memory"], memory.object != nil else { return nil }
        guard let line = ChatAsk.words(memory["line"]?.string) else { return String(localized: "Memory changed") }
        return String(localized: "Remembered: \(ChatVisible.text(line))")
    }
}
