import SwiftUI

struct PasteConfirmation: ViewModifier {
    @Environment(Fleet.self) private var fleet
    let terminal: Terminal
    let source: Terminal.PasteSource
    var sent: () -> Void = {}
    @State private var didSend = false
    @State private var edit = false

    private var pending: Terminal.PasteReview? {
        guard let value = terminal.pasteReview,
            value.source == source || (source == .terminal && value.source == .clipboard)
        else { return nil }
        return value
    }

    func body(content: Content) -> some View {
        let request = pending
        content.sheet(
            item: Binding(
                get: { request },
                set: { if $0 == nil && terminal.pasteReview === request { terminal.pasteReview = nil } }),
            onDismiss: finish
        ) { review in
            VStack(alignment: .leading, spacing: 12) {
                Group {
                    Text("Review \(review.preview.lines) lines").font(.title2.bold()).accessibilityAddTraits(.isHeader)
                    Text(verbatim: review.destination).font(.headline).lineLimit(2).truncationMode(.middle)
                    Text("A shell may execute pasted lines immediately.")
                }
                .fixedSize(horizontal: false, vertical: true)
                .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                PasteText(text: review.preview.text).clipShape(.rect(cornerRadius: 12))
                ViewThatFits(in: .horizontal) {
                    HStack { actions(review) }.fixedSize(horizontal: true, vertical: false)
                    VStack { actions(review) }
                }
                .dynamicTypeSize(...DynamicTypeSize.accessibility2)
                .tint(.primary).controlSize(.large).frame(maxWidth: .infinity)
            }
            .padding(20)
            .presentationDetents([.large])
        }
    }

    private func finish() {
        if didSend {
            didSend = false
            sent()
        } else if edit {
            edit = false
            if let host = terminal.host, host.selectedTerminal === terminal {
                fleet.panel = .compose(host.id, terminal.id)
            }
        }
    }

    @ViewBuilder
    private func actions(_ review: Terminal.PasteReview) -> some View {
        Button("Cancel", role: .cancel) { terminal.pasteReview = nil }
            .keyboardShortcut(.defaultAction).buttonStyle(.bordered)
        if review.source == .clipboard && terminal.draft.isEmpty {
            Button("Review") {
                guard terminal.canApprovePaste(review), terminal.draft.isEmpty else { return }
                terminal.draft = review.text
                edit = true
                terminal.pasteReview = nil
            }
            .buttonStyle(.bordered)
        }
        Button(role: .destructive) {
            if terminal.approvePaste(review) { didSend = true }
        } label: {
            if review.enter { Text("Send anyway") } else { Text("Paste anyway") }
        }
        .buttonStyle(.bordered).disabled(!terminal.canApprovePaste(review))
    }
}

private struct PasteText: UIViewRepresentable {
    let text: String

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView(usingTextLayoutManager: true)
        view.isEditable = false
        view.isSelectable = false
        view.backgroundColor = .secondarySystemBackground
        view.textColor = .label
        view.textContainer.lineBreakMode = .byCharWrapping
        view.adjustsFontForContentSizeCategory = true
        view.font = UIFontMetrics(forTextStyle: .body).scaledFont(
            for: .monospacedSystemFont(ofSize: 16, weight: .regular))
        view.text = text
        view.accessibilityIdentifier = "paste-preview"
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {}
}
