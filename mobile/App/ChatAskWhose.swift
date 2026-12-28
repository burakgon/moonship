import MoonshipBridge
import SwiftUI

/// Whose it is where a sub-agent asks: the reason of its card begins with that, and it names the
/// step it works on where that is known.
extension ChatAsk {
    private static let helper = "For a sub-agent"

    /// The line that says so, as its program wrote it; nil where the agent itself asks.
    static func whose(_ item: ChatItem) -> String? {
        let first = (item["why"]?.string ?? "").prefix { !$0.isNewline }
        return first == helper || first.hasPrefix(helper + ": ") ? String(first) : nil
    }

    /// The reason without that line.
    static func why(_ item: ChatItem) -> String {
        let why = item["why"]?.string ?? ""
        guard let whose = whose(item) else { return why }
        return String(why.dropFirst(whose.count).drop { $0.isNewline })
    }
}

extension ChatFeed {
    /// The chat goes to one of its items, as it does to what Find found.
    func show(_ id: String, in turn: String? = nil) {
        let told = ["id": id, "turn": turn].compactMapValues { $0.map(ChatValue.string) }
        if let place = ChatFinding.Found(.object(told)) { go(to: place) }
    }
}

/// That line, under what is asked: a press goes to the sub-agent's step.
struct ChatAskWhose: View {
    let item: ChatItem
    let feed: ChatFeed

    var body: some View {
        if let whose = ChatAsk.whose(item) {
            let step = item["in"]?.string.flatMap { $0.isEmpty ? nil : $0 }
            Button {
                if let step { feed.show(step, in: item.turn) }
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Image(systemName: "sparkle").font(.caption).foregroundStyle(Ink.secondary)
                    Text(verbatim: ChatVisible.text(ChatWords.local(whose))).lineLimit(2).multilineTextAlignment(
                        .leading)
                    if step != nil {
                        Image(systemName: "chevron.right").font(.caption2.weight(.semibold)).foregroundStyle(
                            Ink.tertiary)
                    }
                }
                .font(.footnote).foregroundStyle(Ink.secondary).contentShape(.rect.inset(by: -8))
            }
            .buttonStyle(.plain).allowsHitTesting(step != nil)
            .accessibilityRemoveTraits(step == nil ? .isButton : []).accessibilityIdentifier("ask-whose")
        }
    }
}
