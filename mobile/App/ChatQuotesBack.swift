import MoonshipBridge
import SwiftUI

// A quote of the field takes a remark of its own, and any quote leads back to where it was said.

enum ChatQuotePlace {
    /// As many of its first lines are looked for: they are enough.
    private static let lines = 8

    /// Letters and digits alone: what was marked has none of the marks its answer is written with, and
    /// breaks its lines elsewhere. As the window compares them.
    static func bare(_ words: String) -> String { String(String.UnicodeScalarView(words.unicodeScalars.filter(\.properties.isWord))) }

    /// The last of `items` before the message `before` that has these words; nil where none does, or
    /// where they are too few to lead anywhere.
    static func said(_ text: String, in items: [ChatItem], before: String? = nil) -> ChatItem? {
        let asked = text.split(whereSeparator: \.isNewline).map { bare(String($0)) }.filter { !$0.isEmpty }.prefix(lines)
        guard asked.reduce(0, { $0 + $1.count }) >= 4 else { return nil }
        let end = before.flatMap { id in items.firstIndex { $0.id == id } } ?? items.count
        return items[..<end].last { item in
            guard item.kind == "user" || item.kind == "text" else { return false }
            let words = bare(item.text)
            return asked.allSatisfy(words.contains)
        }
    }
}

extension Unicode.Scalar.Properties {
    fileprivate var isWord: Bool { isAlphabetic || numericType != nil }
}

extension ChatFeed {
    /// To where a quote was said, which lights up there.
    func goBack(to text: String, before: String? = nil) {
        guard let item = ChatQuotePlace.said(text, in: items, before: before) else {
            problemWithSend = String(localized: "That is no longer in this chat.")
            return
        }
        problemWithSend = nil
        go(to: .init(id: item.id, turn: item.turn))
        lands(item.id)
    }

    /// The person's own line under a quote; none where it is empty.
    func remark(_ words: String, on quote: ChatValue) {
        guard let at = extras.quotes.firstIndex(of: quote), case .object(var fields) = quote else { return }
        let line = words.split(whereSeparator: \.isNewline).joined(separator: " ").trimmingCharacters(in: .whitespaces)
        fields["remark"] = line.isEmpty ? nil : .string(line)
        extras.quotes[at] = .object(fields)
        typed()
    }
}

/// A quote over the field's words: a press has what can be done with it.
struct ChatQuoteChip: View {
    let feed: ChatFeed
    let quote: ChatValue
    @State private var writes = false
    @State private var words = ""

    var body: some View {
        let remark = quote["remark"]?.string
        AttachedChip(symbol: remark == nil ? "text.quote" : "text.bubble", name: name(remark), menu: AnyView(entries), cut: .tail) {
            feed.extras.quotes.removeAll { $0 == quote }
            feed.typed()
        }
        .alert("Remark on the Quote", isPresented: $writes) {
            TextField("What you say to it", text: $words)
            Button("Cancel", role: .cancel) {}
            Button("Done") { feed.remark(words, on: quote) }
        }
    }

    private func name(_ remark: String?) -> String {
        let from = ChatBeside.name(quote)
        return remark.map { from + ": " + ReviewSource.visible($0) } ?? from
    }

    @ViewBuilder private var entries: some View {
        Button(quote["remark"] == nil ? "Add a Remark…" : "Change the Remark…", systemImage: "text.bubble") {
            words = quote["remark"]?.string ?? ""
            writes = true
        }
        .accessibilityIdentifier("quote-remark")
        if quote["code"] == nil, let text = quote["text"]?.string {
            Button("Show Where It Was Said", systemImage: "arrow.up.message") { feed.goBack(to: text) }
                .accessibilityIdentifier("quote-place")
        }
    }
}
