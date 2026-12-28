import MoonshipBridge
import SwiftUI
import UIKit

extension ChatItem {
    /// What a message quotes over its own words, and these; nil where it quotes nothing.
    var quoted: (quotes: [ChatQuote], words: String)? { kind == "user" ? ChatQuote.parts(of: text) : nil }

    /// What a person wrote in it, without what they quoted.
    var ownWords: String { keyed(quoted?.words ?? text) }

    /// The place of a key that went with it says its name alone.
    func keyed(_ words: String) -> String { ChatPastedKeys.shown(words, self["secrets"]?.strings ?? []) }
}

extension ChatFeed.Row {
    /// A message of the person's.
    var isOwn: Bool { if case .user = self { true } else { false } }
}

extension ChatFeed {
    /// When a message was said, in milliseconds of the computer's clock: the one that opened a
    /// turn as that began, and any sent along with it. Of one sent into a turn nobody knows.
    func said(_ message: ChatItem) -> Double? {
        guard message.kind == "user", message.turn == nil, let at = items.firstIndex(where: { $0.id == message.id }) else { return nil }
        let after = items[(at + 1)...].first { $0.kind != "user" || $0.turn != nil }
        return after?.kind == "turn" ? after?["began"]?.number : nil
    }
}

extension ChatItem {
    /// When the last answer of a turn was said, by the same clock: as the turn ended.
    var ended: Double? {
        guard kind == "turn", self["end"] != nil, let began = self["began"]?.number, let ms = self["ms"]?.number else { return nil }
        return began + ms
    }
}

extension ChatTime {
    /// When something was said that a computer counts as `at`, in milliseconds of its clock, which
    /// is `ahead` of this phone's: "14:05", "Yesterday 14:05", "20 Dec 14:05", and of another year
    /// the day alone. Nothing of what is no time.
    static func said(
        _ at: Double?, ahead: Double = 0, now: Date = .now, zone: TimeZone = .current, bundle: Bundle = .main
    ) -> String? {
        guard let at, at > 1e12 else { return nil }
        let then = Date(timeIntervalSince1970: (at - ahead) / 1000)
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = zone
        let time = Clock.time(then, zone: zone)
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: then), to: calendar.startOfDay(for: now)).day ?? 0
        if days < 1 { return time }
        if days == 1 { return String(localized: "Yesterday \(time)", bundle: bundle) }
        let locale = TaskTime.language(bundle)
        guard calendar.component(.year, from: then) == calendar.component(.year, from: now) else {
            return then.formatted(
                Date.VerbatimFormatStyle(
                    format: "\(day: .defaultDigits) \(month: .abbreviated) \(year: .defaultDigits)", locale: locale,
                    timeZone: zone, calendar: calendar))
        }
        let day = then.formatted(
            Date.VerbatimFormatStyle(
                format: "\(day: .defaultDigits) \(month: .abbreviated)", locale: locale, timeZone: zone, calendar: calendar))
        return day + " " + time
    }
}

extension ChatQuote {
    /// Where a quote is from, as the phone says it.
    static func name(_ from: String) -> String { from == "You" ? String(localized: "You") : ChatWords.local(from) }

    /// "Claude Code", or "Claude Code and 2 more" of several.
    static func names(_ quotes: [ChatQuote]) -> String {
        let first = quotes.first.map { name($0.from) } ?? ""
        return quotes.count > 1 ? String(localized: "\(first) and \(quotes.count - 1) more") : first
    }

    var blocks: [MarkdownBlock] {
        code.map { [.code(lang: $0, text: text, open: false, file: "")] } ?? ChatMarkdown.blocks(text)
    }
}

/// The entries of a menu under when what it is about was said, the first, quiet line of it; without
/// that where nobody knows.
struct ChatSaidOver<Entries: View>: View {
    let said: String?
    /// There is nothing to press.
    var empty = false
    @ViewBuilder let entries: () -> Entries

    var body: some View {
        if let said, empty {
            Button {} label: { Text(verbatim: said) }.disabled(true)
        } else if let said {
            Section { entries() } header: { Text(verbatim: said) }
        } else {
            entries()
        }
    }
}

/// What a message quotes: one quiet line over its bubble, which opens to all of it.
struct ChatQuoted: View {
    let quotes: [ChatQuote]
    let open: Bool
    let widest: CGFloat?
    /// To where one was said.
    let back: (ChatQuote) -> Void
    let turn: () -> Void

    var body: some View {
        VStack(alignment: .trailing, spacing: 6) {
            Button(action: turn) {
                HStack(spacing: 6) {
                    Image(systemName: "arrowshape.turn.up.left").chatFont(size: 12, weight: .medium)
                    Text(verbatim: ChatQuote.names(quotes)).fontWeight(.medium).lineLimit(1).layoutPriority(1)
                    if !open, let line = quotes.first?.line, !line.isEmpty {
                        Text(verbatim: ChatVisible.text(line)).lineLimit(1).truncationMode(.tail)
                    }
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
                        .rotationEffect(.degrees(open ? 90 : 0))
                }
                .chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                .padding(.leading, 14).frame(minHeight: ChatType.row).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text(verbatim: [ChatQuote.names(quotes), quotes.first?.line ?? ""].joined(separator: ", ")))
            .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
            .accessibilityIdentifier("chat-quoted")
            if open {
                VStack(alignment: .leading, spacing: ChatType.between) {
                    ForEach(Array(quotes.enumerated()), id: \.offset) { at, quote in
                        VStack(alignment: .leading, spacing: 4) {
                            if at > 0 { Text(verbatim: ChatQuote.name(quote.from)).chatFont(size: ChatType.line, weight: .medium) }
                            HStack(alignment: .top, spacing: 10) {
                                Capsule().fill(Ink.rule).frame(width: 3)
                                VStack(alignment: .leading, spacing: ChatType.between) {
                                    ForEach(Array(quote.blocks.enumerated()), id: \.offset) { number, block in
                                        ChatBlockView(block: block, path: [1, at, number])
                                    }
                                }
                                .environment(\.chatInset, 60).environment(\.chatInk, Ink.secondary)
                            }
                            .contentShape(.rect)
                            .onTapGesture { if quote.code == nil { back(quote) } }
                            .accessibilityAction(named: Text("Show Where It Was Said")) { back(quote) }
                            if let remark = quote.remark {
                                Text(verbatim: ChatVisible.text(remark)).chatFont(size: ChatType.line)
                                    .foregroundStyle(Color.primary)
                            }
                        }
                    }
                }
                .foregroundStyle(Ink.secondary).environment(\.chatMarks, .never)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.bottom, 4)
            }
        }
        .frame(maxWidth: widest, alignment: .trailing)
    }
}

/// What a part of Moonship gave the agent, as its watcher of pull requests does: Moonship's own,
/// on the left as it is, and no bubble of the person's. Folded to its first lines. So does what an
/// agent gave its sub-agent stand over that one's work (`asked`), and what it wrote to it since.
struct ChatGiven: View {
    let item: ChatItem
    let feed: ChatFeed
    var asked = false
    let open: Bool
    let turn: () -> Void
    @Environment(\.chatWidth) private var width
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark
    @ChatMetric private var size = ChatType.text
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    var body: some View {
        let blocks = feed.read.blocks(item)
        let plain = ChatPiece.of(blocks).map(\.words).joined(separator: "\n")
        let room = min(width, measure) - 2 * Measure.edge - mark - ChatType.gap
        let isLong = ChatOwnWords.isLong(plain, in: room, size: size, most: asked ? 12 : 4)
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: ChatType.gap) {
                Image(systemName: asked ? "text.bubble" : "arrow.triangle.pull").chatFont(size: 14)
                    .foregroundStyle(asked ? Ink.secondary : Brand.blue)
                    .frame(width: mark).accessibilityHidden(true)
                Group {
                    if !asked {
                        Text(verbatim: "Moonship · " + ChatWords.shared.sender(item.part ?? ""))
                    } else if feed.items.first(where: { $0.kind == "user" })?.id == item.id {
                        Text("What it was asked")
                    } else {
                        Text("\(feed.agentName) wrote")
                    }
                }
                .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(asked ? Ink.secondary : .primary)
            }
            .frame(minHeight: ChatType.row)
            Group {
                if isLong, !open {
                    Text(verbatim: plain).chatFont(size: ChatType.text).lineSpacing(ChatType.leading).lineLimit(asked ? 8 : 3)
                } else {
                    ChatMarkdownView(blocks: blocks, said: asked ? feed.agentName : "Moonship")
                }
            }
            .padding(.leading, mark + ChatType.gap)
            if isLong { ChatShowAll(open: open, turn: turn).padding(.leading, mark + ChatType.gap) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .contextMenu {
            Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = item.text }
        }
        .overlay { ChatRing(id: item.id, feed: feed) }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-given")
    }
}

/// Under long words that stand folded: shows them all, or folds them again.
private struct ChatShowAll: View {
    let open: Bool
    let turn: () -> Void

    var body: some View {
        Button(action: turn) {
            HStack(spacing: 5) {
                Text(open ? "Show Less" : "Show All")
                Image(systemName: open ? "chevron.up" : "chevron.down").chatFont(size: 11, weight: .semibold)
            }
            .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Ink.secondary)
            .frame(minWidth: Measure.target, minHeight: Measure.target, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(.bottom, -10)
        .accessibilityIdentifier("chat-said-whole")
    }
}

/// A person's own words. Of more than twelve rows the first eight stand there, and what shows them
/// all: a long paste does not stand between a question and its answer.
struct ChatOwnWords: View {
    let words: String
    /// As wide as they can be.
    let room: CGFloat
    let open: Bool
    let turn: () -> Void
    @Environment(\.chatLights) private var lights
    @Environment(\.chatLooks) private var looks
    @ChatMetric private var size = ChatType.text

    static let most = 12
    private static let first = 8

    var body: some View {
        let isLong = Self.isLong(words, in: room, size: size)
        VStack(alignment: .leading, spacing: 0) {
            Text(AttributedString(words).lit(lights)).chatFont(size: ChatType.text, design: looks.design).lineSpacing(looks.leading)
                .background(alignment: .topLeading) {
                    if words.has(lights) {
                        ChatStepMark(step: ChatStepMark.words).frame(height: size)
                            .padding(.top, Self.high(words, to: lights, in: room, size: size))
                    }
                }
                .modifier(ChatMarkable(path: [0], words: words, begins: false))
                .lineLimit(isLong && !open ? Self.first : nil)
                .accessibilityLabel(Text("You said, \(words)"))
            if isLong { ChatShowAll(open: open, turn: turn) }
        }
    }

    @MainActor private static let known = NSCache<NSString, NSNumber>()

    /// Whether they take more rows than `most`: told from the words alone, so that they stand
    /// there folded from the first drawing on.
    static func isLong(_ words: String, in room: CGFloat, size: CGFloat, most: Int = most) -> Bool {
        let letters = words.utf16.count
        guard room > 0, letters > most else { return false }
        let lines = words.utf8.count { $0 == 10 }
        if lines >= most { return true }
        // No letter is wider than the type is high.
        if Double(letters) * size / room + Double(lines) + 1 <= Double(most) { return false }
        if letters > 4000 { return true }
        let key = "\(most) \(Int(room)) \(size) \(words)" as NSString
        if let known = known.object(forKey: key) { return known.boolValue }
        let isLong = high(words, in: room, size: size) / UIFont.systemFont(ofSize: size).lineHeight > CGFloat(most) + 0.5
        known.setObject(NSNumber(value: isLong), forKey: key)
        return isLong
    }

    /// How high they stand, without what is between their lines.
    private static func high(_ words: String, in room: CGFloat, size: CGFloat) -> CGFloat {
        (words as NSString).boundingRect(
            with: CGSize(width: room, height: .greatestFiniteMagnitude), options: [.usesLineFragmentOrigin, .usesFontLeading],
            attributes: [.font: UIFont.systemFont(ofSize: size)], context: nil
        ).height
    }

    /// How far under their top the first line is that has what is looked for.
    private static func high(_ words: String, to lights: String, in room: CGFloat, size: CGFloat) -> CGFloat {
        guard let found = words.range(of: lights, options: String.finds), found.lowerBound > words.startIndex else { return 0 }
        let line = UIFont.systemFont(ofSize: size).lineHeight
        // Up to and with the line that it begins in.
        let rows = (high(String(words[..<found.upperBound]), in: room, size: size) / line).rounded() - 1
        return max(0, rows) * (line + ChatType.leading)
    }
}
