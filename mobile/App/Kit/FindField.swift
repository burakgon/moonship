import SwiftUI

/// Find in what a page shows, at its foot: the words, which match of how
/// many, Previous and Next, and Done.
struct FindField: View {
    @Binding var text: String
    let prompt: Text
    /// Which match is in front and how many there are; nil while they are looked for.
    let at: (index: Int, of: Int)?
    let move: (Int) -> Void
    let done: () -> Void
    @FocusState private var focused: Bool

    var body: some View {
        HStack(spacing: Measure.gap) {
            HStack(spacing: 8) {
                Image(systemName: "magnifyingglass").foregroundStyle(.secondary).accessibilityHidden(true)
                TextField(text: $text, prompt: prompt) { prompt }
                    .literalInput().focused($focused).submitLabel(.search)
                    .onSubmit {
                        move(1)
                        focused = true
                    }
                    .accessibilityIdentifier("patch-query")
                if !text.isEmpty {
                    if let at {
                        Text(verbatim: "\(at.index)/\(at.of)").monospacedDigit().font(.subheadline)
                            .foregroundStyle(Ink.secondary).fixedSize()
                            .accessibilityLabel(at.of == 0 ? Text("No results") : Text("Match \(at.index) of \(at.of)"))
                            .accessibilityIdentifier("patch-count")
                    } else {
                        ProgressView().controlSize(.small)
                    }
                }
            }
            .padding(.horizontal, Measure.inset).frame(minHeight: Measure.target)
            .glassEffect(.regular, in: .capsule)
            HStack(spacing: 0) {
                Button {
                    move(-1)
                } label: {
                    Image(systemName: "chevron.up").frame(width: 40, height: Measure.target).contentShape(.rect)
                }
                .accessibilityLabel("Previous").accessibilityIdentifier("patch-prev")
                Button {
                    move(1)
                } label: {
                    Image(systemName: "chevron.down").frame(width: 40, height: Measure.target).contentShape(.rect)
                }
                .accessibilityLabel("Next").accessibilityIdentifier("patch-next")
            }
            .buttonStyle(.plain).font(.body.weight(.medium)).padding(.horizontal, 4)
            .disabled(at == nil || at?.of == 0)
            .glassEffect(.regular.interactive(), in: .capsule)
            GlassCircle("Done", systemImage: "xmark", action: done).keyboardShortcut(.cancelAction)
                .accessibilityIdentifier("patch-find-done")
        }
        .padding(.horizontal, Measure.margin).padding(.vertical, Measure.gap)
        .onAppear { focused = true }
    }
}
