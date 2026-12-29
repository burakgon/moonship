import MoonshipBridge
import SwiftUI

/// Words that somebody began in the prompt of the agent's own program and did not send (0.49).
struct ChatUnsentThere: Equatable {
    let words: String
    /// They can be taken out of it. Where only its screen tells of them they cannot.
    let takes: Bool
    /// The most of them that its line says.
    private static let most = 200

    init?(_ told: ChatValue?) {
        guard let words = told?["text"]?.string, ChatAsk.words(words) != nil else { return nil }
        (self.words, takes) = (words, told?["take"]?.bool == true)
    }

    /// On one line.
    var line: String {
        let one = words.split(whereSeparator: \.isWhitespace).joined(separator: " ")
        return String(localized: "Unsent in the Terminal: “\(one.count > Self.most ? one.prefix(Self.most) + "…" : one)”")
    }
}

/// What stands in the prompt of the chat's Terminal is taken over here.
extension ChatFeed {
    /// Until the words are on their way here.
    var unsentThere: ChatUnsentThere? {
        guard editing == nil, let there = ChatUnsentThere(state?["unsent"]), there.words != moving else { return nil }
        return there
    }

    /// They go on in this field, under what stands there, and out of that prompt; or that is shown.
    func moveHere() {
        guard let there = unsentThere else { return }
        guard there.takes else { return showTerminal() }
        moving = there.words
        problemWithSend = nil
        draft = Self.under(draft, there.words)
        typed()
        Task {
            // Told a moment later that they are gone, their line does not come back until then.
            if await ask(["do": "take", "text": there.words]).value { try? await Task.sleep(for: Self.turning) }
            moving = nil
        }
    }

    /// Words under others, which end without empty lines.
    static func under(_ there: String, _ words: String) -> String {
        let there = String(there.reversed().drop(while: \.isWhitespace).reversed())
        return there.isEmpty ? words : there + "\n" + words
    }

    /// What Claude Code proposes to say next, while the field is empty.
    var proposed: String? {
        guard draft.isEmpty, attached.isEmpty, reading == 0, extras.empty, editing == nil, !isForCard else { return nil }
        return state?["proposes"]?.string.flatMap { ChatAsk.words($0) }
    }
}

/// A quiet line over the field with a press at its end, which goes under the words at the largest
/// sizes.
struct ChatFieldLine: View {
    var symbol: String?
    let words: String
    /// All of them where that is nil.
    var lines: Int?
    let id: String
    let press: LocalizedStringKey
    let pressID: String
    let act: () -> Void
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        let large = size.isAccessibilitySize
        let layout =
            large ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 10))
        layout {
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let symbol { Image(systemName: symbol).accessibilityHidden(true) }
                Text(verbatim: words).lineLimit(lines.map { large ? 3 * $0 : $0 })
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier(id)
            }
            .foregroundStyle(Ink.secondary)
            if !large { Spacer(minLength: 0) }
            Button(action: act) { Text(press).fontWeight(.semibold).frame(minHeight: 32).contentShape(.rect) }
                .buttonStyle(.plain).foregroundStyle(Brand.blue).fixedSize()
                .accessibilityIdentifier(pressID)
        }
        .font(.footnote).padding(.horizontal, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// What the agent's program proposes to say next, in the empty field in place of its hint and as dim,
/// with the press that takes it. That press alone takes a finger: all else of it is the field's.
struct ChatProposed: View {
    let words: String
    let take: () -> Void

    /// The words alone, as the field's row is measured by them: two lines of them at most, and room for the arrow.
    static func sized(_ words: String) -> some View {
        Text(verbatim: words.split(whereSeparator: \.isWhitespace).joined(separator: " "))
            .chatFont(size: ChatType.text).lineLimit(2).padding(.vertical, 11).padding(.trailing, Measure.target)
            .frame(maxWidth: .infinity, alignment: .leading)
    }

    var body: some View {
        Self.sized(words).foregroundStyle(.placeholder)
            .allowsHitTesting(false).accessibilityHidden(true)
            .overlay(alignment: .topTrailing) {
                Button(action: take) {
                    Image(systemName: "arrow.up.left").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                        .frame(width: Measure.target, height: Measure.target).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text("Use This")).accessibilityValue(Text(verbatim: words))
                .accessibilityIdentifier("chat-proposed")
            }
    }
}

extension View {
    /// A finger that goes over the field's words takes what is proposed there, too. It is the field's own:
    /// laid over the field it kept every tap from it, and one could not write.
    func takesOver(_ isOn: Bool, take: @escaping () -> Void) -> some View {
        simultaneousGesture(
            DragGesture(minimumDistance: 24).onEnded { drag in
                let way = drag.translation
                if way.width > 48, abs(way.height) < 24 { take() }
            }, isEnabled: isOn)
    }
}
