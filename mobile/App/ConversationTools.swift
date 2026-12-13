import SwiftUI

/// A local index over messages that are already visible. Never send searches
/// to the agent or search an account outside the selected conversation.
struct ConversationEntry: Identifiable, Equatable, Sendable {
    let id: String
    let prompt: String
    let reply: String

    struct Match: Identifiable, Equatable, Sendable {
        let id: String
        let number: Int
        let prompt: String
        let before, found, after: String
    }

    static func search(_ query: String, in entries: [Self]) -> [Match] {
        let term = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return entries.enumerated().reversed().compactMap { offset, entry in
            let title = String(entry.prompt.prefix(220))
            guard !term.isEmpty else {
                return Match(
                    id: entry.id, number: offset + 1, prompt: title, before: "",
                    found: "", after: String(entry.reply.prefix(125)))
            }
            for text in [entry.prompt, entry.reply] {
                if let range = text.range(
                    of: term, options: [.caseInsensitive, .diacriticInsensitive], locale: .current)
                {
                    let prefix = text[..<range.lowerBound].suffix(44)
                    let suffix = text[range.upperBound...].prefix(88)
                    return Match(
                        id: entry.id, number: offset + 1, prompt: title,
                        before: (prefix.startIndex != text.startIndex ? "…" : "") + prefix,
                        found: String(text[range]),
                        after: suffix + (suffix.endIndex != text.endIndex ? "…" : ""))
                }
            }
            return nil
        }
    }
}

struct ConversationIndex: View {
    let entries: [ConversationEntry]
    let select: (String) -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var query = ""

    var body: some View {
        let matches = ConversationEntry.search(query, in: entries)
        List(matches) { item in
            Button {
                select(item.id)
                dismiss()
            } label: {
                HStack(alignment: .top, spacing: 12) {
                    Text(verbatim: "\(item.number)").font(.caption.monospacedDigit().weight(.medium))
                        .frame(minWidth: 30, minHeight: 30)
                        .foregroundStyle(theme.tint)
                        .background(theme.tint.opacity(0.12), in: .circle)
                    VStack(alignment: .leading, spacing: 5) {
                        if !item.prompt.isEmpty {
                            Text(verbatim: item.prompt).font(.subheadline.weight(.semibold)).lineLimit(2)
                        }
                        if !item.found.isEmpty || !item.after.isEmpty {
                            Text(highlight(item))
                                .font(.footnote).foregroundStyle(.secondary).lineLimit(3)
                        }
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "arrow.up.left").font(.caption).foregroundStyle(.secondary)
                }
                .padding(.vertical, 5).frame(minHeight: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("conversation-result-\(item.number)")
        }
        .overlay {
            if matches.isEmpty {
                ScrollView { EmptySearch("No matching messages", text: $query, id: "messages") }.scrollBounceBehavior(
                    .basedOnSize)
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search messages")
        .sheetTitle("Conversation")
    }

    private func highlight(_ item: ConversationEntry.Match) -> AttributedString {
        var mark = AttributedString(item.found)
        mark.foregroundColor = theme.tint
        mark.inlinePresentationIntent = .stronglyEmphasized
        func context(_ text: String) -> AttributedString {
            AttributedString(String(text.map { $0.isWhitespace ? " " : $0 }))
        }
        return context(item.before) + mark + context(item.after)
    }
}

struct ResponseQuote: Identifiable, Equatable {
    let id: String
    let answer: String

    /// Make every line literal, even lines beginning with Markdown fences.
    /// Account for the complete draft and attachments before accepting it.
    func fragment(selection: String?, reply: String, existing: String) -> String? {
        let source = selection ?? answer
        guard source.utf8.count <= 16_384, reply.utf8.count <= 16_384 else { return nil }
        let trimmed = source.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !trimmed.isEmpty else { return nil }
        let quote = trimmed.split(omittingEmptySubsequences: false, whereSeparator: \.isNewline)
            .map { "> " + $0 }.joined(separator: "\n")
        let extra = existing.isEmpty ? "" : "\n\n"
        let result = extra + quote + "\n\n" + reply.trimmingCharacters(in: .whitespacesAndNewlines)
        return existing.utf8.count + result.utf8.count <= 16_384 ? result : nil
    }
}

struct QuoteSheet: View {
    let quote: ResponseQuote
    let existing: String
    let insert: (String) -> Void
    @State private var selection: String?
    @State private var comment = ""
    @State private var suggestion = ""
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let reply = [suggestion, comment].filter { !$0.isEmpty }.joined(separator: "\n")
        let addition = quote.fragment(selection: selection, reply: reply, existing: existing)
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                VStack(alignment: .leading, spacing: 3) {
                    Label(
                        selection == nil ? "Select part of the answer or quote it all." : "Quoting selected text",
                        systemImage: "text.quote"
                    )
                    .font(.footnote.weight(.medium)).foregroundStyle(.secondary)
                    if let selection {
                        Text(verbatim: selection).font(.caption).lineLimit(1).truncationMode(.middle)
                            .accessibilityIdentifier("selected-quote")
                    }
                }
                Spacer(minLength: 0)
                if selection != nil {
                    Button("Quote entire answer", systemImage: "xmark.circle") { selection = nil }
                        .labelStyle(.iconOnly).buttonStyle(IconAction())
                        .accessibilityIdentifier("clear-quote-range")
                }
            }.frame(minHeight: 44)
            SelectableAnswer(source: quote.answer, selected: $selection)
                .background(.quinary, in: .rect(cornerRadius: 18))
                .clipShape(.rect(cornerRadius: 18))
            ScrollView(.horizontal) {
                HStack {
                    preset("Explain this", reply: String(localized: "Can you explain this part?"))
                    preset("Check this", reply: String(localized: "Can you check this and show the evidence?"))
                    preset("Alternative", reply: String(localized: "What other approach would you suggest?"))
                }
            }.scrollIndicators(.hidden)
            TextField("Add a comment", text: $comment, axis: .vertical)
                .lineLimit(1...3).padding(12)
                .background(.quinary, in: .rect(cornerRadius: 18))
                .accessibilityIdentifier("quote-comment")
            if addition == nil {
                Text("Select a shorter passage to fit your message.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
            }
        }
        .padding(.horizontal, 16).padding(.vertical, 12)
        .sheetTitle("Quote answer")
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Add to draft", systemImage: "checkmark") {
                    if let addition {
                        insert(addition)
                        dismiss()
                    }
                }
                .disabled(addition == nil).accessibilityIdentifier("insert-quote")
            }
        }
    }

    private func preset(_ title: LocalizedStringKey, reply: String) -> some View {
        Button(title) { suggestion = suggestion == reply ? "" : reply }
            .font(.subheadline).buttonStyle(.bordered)
            .tint(suggestion == reply ? Color.accentColor : .secondary)
            .accessibilityAddTraits(suggestion == reply ? .isSelected : [])
            .frame(minHeight: 44)
    }
}

/// Keep the selected range valid while the comment field takes focus.
private struct SelectableAnswer: UIViewRepresentable {
    let source: String
    @Binding var selected: String?

    func makeCoordinator() -> Coordinator { Coordinator(selected: $selected) }
    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.isEditable = false
        view.isSelectable = true
        view.backgroundColor = .clear
        view.font = .preferredFont(forTextStyle: .body)
        view.adjustsFontForContentSizeCategory = true
        view.textContainerInset = UIEdgeInsets(top: 15, left: 10, bottom: 15, right: 10)
        view.text = source
        view.delegate = context.coordinator
        view.accessibilityIdentifier = "quote-source"
        return view
    }
    func updateUIView(_ view: UITextView, context: Context) {
        if selected == nil && view.selectedRange.length > 0 { view.selectedRange = NSRange(location: 0, length: 0) }
    }

    @MainActor final class Coordinator: NSObject, UITextViewDelegate {
        @Binding var selected: String?
        init(selected: Binding<String?>) { _selected = selected }
        func textViewDidChangeSelection(_ textView: UITextView) {
            guard let value = textView.text, let range = Range(textView.selectedRange, in: value) else { return }
            // Blurring a text view can collapse its selection. Only an
            // explicit reset may expand a quote to the entire reply.
            if !range.isEmpty { selected = String(value[range]) }
        }
    }
}
