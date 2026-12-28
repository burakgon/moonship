import MoonshipBridge
import SwiftUI
import UIKit

/// Copies what stands beside it, and says so for a moment.
struct ChatCopyButton: View {
    /// What VoiceOver calls it.
    var name: LocalizedStringKey = "Copy"
    let words: String
    /// Its word beside its symbol (0.31: under an answer, "Copy").
    var worded = false
    var ink = Ink.secondary
    @State private var times = 0
    @State private var done = false

    var body: some View {
        Button {
            UIPasteboard.general.string = words
            done = true
            times += 1
        } label: {
            HStack(spacing: 6) {
                Image(systemName: done ? "checkmark" : "doc.on.doc").contentTransition(.symbolEffect(.replace))
                if worded { done ? Text("Copied") : Text(name) }
            }
            .chatFont(size: 13.5, weight: .medium)
            .foregroundStyle(done ? AnyShapeStyle(.primary) : AnyShapeStyle(ink))
            .padding(.horizontal, worded ? 8 : 0)
            .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(done ? Text("Copied") : Text(name))
        .sensoryFeedback(.success, trigger: times)
        .task(id: times) {
            guard done else { return }
            try? await Task.sleep(for: .seconds(1.6))
            if !Task.isCancelled { done = false }
        }
    }
}

extension ChatItem {
    /// What the agent says a step is for, in its own words (0.48): the step's line, in
    /// the place of its title and its command.
    var about: String? {
        guard kind == "step", let words = self["about"]?.string else { return nil }
        let about = words.trimmingCharacters(in: .whitespacesAndNewlines)
        return about.isEmpty ? nil : about
    }

    /// Whether what a step acted on is words, as what a sub-agent is asked or a message
    /// says, and no command, path or pattern (0.48).
    var worded: Bool { ["agent", "tool", "ask"].contains(self["verb"]?.string ?? "") }

    /// What is copied of it: its words as they were written, or what a step
    /// ran or looked at. A command leaves out the way into the chat's own
    /// folder, as its line does; one whose line has the way into another
    /// repository is copied as it ran. An answer leaves out the lines that show
    /// a page.
    var copied: String {
        guard kind == "step" else { return isAnswer ? ChatVisual.without(text) : text }
        let (what, short) = (self["what"]?.string ?? "", self["short"]?.string ?? "")
        return !short.isEmpty && (what.isEmpty || what.hasSuffix(short)) ? short : what
    }
}
