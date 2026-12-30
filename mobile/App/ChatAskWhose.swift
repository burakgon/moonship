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

    /// The reason as the card has it: what that is for is read before what is asked, and what else it
    /// says, as that a command runs outside the sandbox, right before the answers. There stands all of
    /// a long one, too, as a tool's own words about itself; and with nothing between them it is one.
    static func reason(_ item: ChatItem, over lines: Bool) -> (over: String, under: String) {
        let why = why(item)
        let first = why.prefix { !$0.isNewline }
        guard lines, !first.allSatisfy(\.isWhitespace), first.count <= 300 else { return ("", why) }
        return (String(first), String(why.dropFirst(first.count).drop { $0.isNewline }))
    }

    /// The reason of a card that was answered: it stays under the line that leaves, as the command
    /// alone says nothing of what it was for. None of one whose words are not its agent's: of a
    /// sign-in, or of the question whether a folder is trusted.
    static func stays(_ item: ChatItem) -> String? {
        guard item.state == "answered", item["of"]?.string == "allow", item["trust"]?.bool != true, item["signs"] == nil
        else { return nil }
        let why = why(item).trimmingCharacters(in: .whitespacesAndNewlines)
        return why.isEmpty ? nil : why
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
