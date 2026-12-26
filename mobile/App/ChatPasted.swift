import MoonshipBridge
import SwiftUI

/// A long text pasted into a chat's field: it goes as a file of its own beside the words, so that
/// what is written to it can still be read. What is long is counted as in the window.
enum ChatPasted {
    static let name = "Pasted text.txt"
    /// More lines than the field shows at once and then some, or a page of words.
    static let lines = 40, letters = 5_000

    static func isLong(_ text: some StringProtocol) -> Bool {
        text.utf8.count > letters || count(text.utf8) > lines
    }

    /// How many lines it has; the break that ends the last begins none.
    static func count(_ bytes: some Collection<UInt8>) -> Int {
        var (breaks, last) = (0, UInt8(ascii: "\n"))
        for byte in bytes {
            if byte == UInt8(ascii: "\n") { breaks += 1 }
            last = byte
        }
        return max(1, last == UInt8(ascii: "\n") ? breaks : breaks + 1)
    }

    /// What came into `before` at once to make it `words`, with what stands around that.
    static func inserted(in words: String, over before: String) -> (text: String, rest: String) {
        let (new, old) = (Array(words.unicodeScalars), Array(before.unicodeScalars))
        let most = min(new.count, old.count)
        var (front, end) = (0, 0)
        while front < most, new[front] == old[front] { front += 1 }
        while end < most - front, new[new.count - 1 - end] == old[old.count - 1 - end] { end += 1 }
        func text(_ part: ArraySlice<Unicode.Scalar>) -> String {
            var text = String.UnicodeScalarView()
            text.append(contentsOf: part)
            return String(text)
        }
        return (text(new[front..<(new.count - end)]), text(new[..<front] + new[(new.count - end)...]))
    }
}

extension ChatFeed {
    /// The field was changed by hand: words typed, or a long text pasted into them, which goes
    /// beside them. Not where they are for a card, or a waiting message: those take words alone.
    func change(to words: String) {
        if words.utf8.count > ChatPasted.lines, editing == nil, !isForCard, instead == nil {
            let (text, rest) = ChatPasted.inserted(in: words, over: draft)
            if ChatPasted.isLong(text), text.utf8.count <= Attachment.limit {
                attached.append(Attachment(bytes: Data(text.utf8), name: ChatPasted.name))
                return write(rest)
            }
        }
        write(words)
    }

    /// A long paste stands in the field again as words, under what is written there.
    func intoWords(_ file: Attachment) {
        guard attached.contains(where: { $0.id == file.id }) else { return }
        attached.removeAll { $0.id == file.id }
        let there = String(draft.reversed().drop(while: \.isWhitespace).reversed())
        draft = (there.isEmpty ? "" : there + "\n") + String(decoding: file.bytes, as: UTF8.self)
        typed()
        goesOn = true
    }
}

/// A long paste, to be read before it is sent, or to be made words again.
struct ChatPastedSheet: View {
    let feed: ChatFeed
    let file: Attachment
    @State private var parts = [ChatRanOutput.Part]()
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme

    var body: some View {
        NavigationStack {
            ScrollView {
                LazyVStack(spacing: 0) {
                    ForEach(parts) { part in
                        Text(verbatim: part.text).chatFont(size: ChatType.output, design: .monospaced)
                            .frame(maxWidth: .infinity, alignment: .leading).textSelection(.enabled)
                    }
                }
                .padding(.horizontal, Measure.margin).padding(.vertical, Measure.gap)
            }
            .background(theme.raisedSheet)
            .pageFoot {
                MainAction("Turn Into Words", symbol: "text.cursor") {
                    dismiss()
                    feed.intoWords(file)
                }
                .accessibilityIdentifier("pasted-words")
            }
            .sheetTitle("Pasted text")
            .barSubtitle(ChatPasted.lines(file.lines ?? 1), sheet: true)
        }
        .onAppear { parts = ChatRanOutput.parts(String(decoding: file.bytes, as: UTF8.self)) }
        .sheetGround(theme.raisedSheet)
    }
}

extension ChatPasted {
    static func lines(_ count: Int) -> String {
        count == 1 ? String(localized: "1 line") : String(localized: "\(count) lines")
    }

    /// What its chip says.
    static func title(_ lines: Int) -> String { String(localized: "Pasted text · \(self.lines(lines))") }
}
