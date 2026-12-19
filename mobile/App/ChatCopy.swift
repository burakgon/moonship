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
            .foregroundStyle(done ? AnyShapeStyle(.primary) : AnyShapeStyle(Ink.secondary))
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
    /// What is copied of it: its words as they were written, or what a step
    /// ran or looked at, as its line shows it.
    var copied: String {
        guard kind == "step" else { return text }
        let short = self["short"]?.string ?? ""
        return short.isEmpty ? self["what"]?.string ?? "" : short
    }
}

/// How full a conversation is, where its agent tells it: a ring that fills,
/// amber once it is nearly full, and its numbers on a press.
struct ChatFullness: View {
    let used: Double
    let of: Double
    @State private var told = false
    @ScaledMetric(relativeTo: .body) private var size: CGFloat = 17

    init?(_ state: ChatState?) {
        guard let context = state?["context"], let used = context["used"]?.number, let of = context["of"]?.number,
            used > 0, of > 0
        else { return nil }
        self.used = used
        self.of = of
    }

    /// `84K of 1M tokens · 8%`.
    static func words(used: Double, of: Double) -> String {
        func short(_ count: Double) -> String {
            if count >= 999_500 {
                let tenths = (count / 100_000).rounded()
                return tenths.truncatingRemainder(dividingBy: 10) == 0
                    ? "\(Int(tenths / 10))M" : (tenths / 10).formatted(.number.precision(.fractionLength(1))) + "M"
            }
            return count >= 1000 ? "\(Int((count / 1000).rounded()))K" : "\(Int(count))"
        }
        return String(localized: "\(short(used)) of \(short(of)) tokens · \(Int((used / of * 100).rounded()))%")
    }

    var body: some View {
        let part = min(1, max(0.03, used / of))
        Button {
            told = true
        } label: {
            ZStack {
                Circle().stroke(Ink.tertiary.opacity(0.45), lineWidth: 2)
                Circle().trim(from: 0, to: part)
                    .stroke(part >= 0.8 ? Ink.waitingText : Ink.secondary, style: .init(lineWidth: 2, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
            .frame(width: size, height: size).frame(minWidth: 32, minHeight: 36).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .popover(isPresented: $told) {
            Text(verbatim: Self.words(used: used, of: of)).font(.subheadline).monospacedDigit()
                .padding(.horizontal, 16).padding(.vertical, 12)
                .presentationCompactAdaptation(.popover)
        }
        .accessibilityLabel("Conversation length").accessibilityValue(Text(verbatim: Self.words(used: used, of: of)))
        .accessibilityIdentifier("chat-fullness")
    }
}
