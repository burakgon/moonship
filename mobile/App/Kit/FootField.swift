import SwiftUI

/// A field at a page's foot with the one thing that takes what is written,
/// a round blue button in its end: a commit's message, a note on a line, a
/// reply. It stands where the page's main action stood, so what it is about
/// stays in sight above it. ⌘Return does what the button does. `beside` are
/// the other ways to end it, by name, over the field.
struct FootField<Beside: View>: View {
    let prompt: Text
    @Binding var text: String
    @Binding var selection: TextSelection?
    var focused: FocusState<Bool>.Binding
    let symbol: String
    /// What the button does, for VoiceOver: "Commit 2 Files".
    let name: Text
    var ready = true
    /// What was written is on its way: a spinner turns in the button.
    var busy = false
    /// Left empty it is taken too: `beside` says what comes of that.
    var takesNothing = false
    var fieldID: String?
    var confirmID: String?
    let confirm: () -> Void
    @ViewBuilder let beside: Beside

    init(
        _ prompt: Text, text: Binding<String>, selection: Binding<TextSelection?> = .constant(nil),
        focused: FocusState<Bool>.Binding, symbol: String, name: Text, ready: Bool = true, busy: Bool = false,
        takesNothing: Bool = false, fieldID: String? = nil, confirmID: String? = nil, confirm: @escaping () -> Void,
        @ViewBuilder beside: () -> Beside
    ) {
        self.prompt = prompt
        _text = text
        _selection = selection
        self.focused = focused
        self.symbol = symbol
        self.name = name
        self.ready = ready
        self.busy = busy
        self.takesNothing = takesNothing
        self.fieldID = fieldID
        self.confirmID = confirmID
        self.confirm = confirm
        self.beside = beside()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: Measure.gap) {
            beside
            SendField(
                prompt: prompt, text: $text, selection: $selection, focused: focused, symbol: symbol, name: name,
                ready: ready, busy: busy, takesNothing: takesNothing, fieldID: fieldID, confirmID: confirmID,
                confirm: confirm)
        }
        .padding(.horizontal, Measure.edge).padding(.top, 6)
        .padding(.bottom, focused.wrappedValue ? Measure.gap : -9)
        .background { FootGround() }
        // Its ground fades in over the list, behind a line that stands over the field.
        .zIndex(-1)
    }
}

/// The field itself, with the round button in its end: at a page's foot, and
/// over a row of keys.
struct SendField: View {
    let prompt: Text
    @Binding var text: String
    @Binding var selection: TextSelection?
    var focused: FocusState<Bool>.Binding
    let symbol: String
    let name: Text
    var ready = true
    var busy = false
    /// Spaces and new lines alone are something to send too.
    var takesBlanks = false
    /// So is nothing at all.
    var takesNothing = false
    /// How high it grows before its words scroll.
    var lines = 1...5
    var fieldID: String?
    var confirmID: String?
    let confirm: () -> Void

    private var taken: Bool {
        guard ready, !busy else { return false }
        return takesNothing
            || !(takesBlanks ? text.isEmpty : text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
    }

    var body: some View {
        HStack(alignment: .bottom, spacing: 2) {
            TextField(text: $text, selection: $selection, prompt: prompt, axis: .vertical) { prompt }
                .lineLimit(lines).focused(focused)
                .padding(.vertical, 11).padding(.leading, 14)
                .identified(fieldID)
            Button(action: confirm) {
                Image(systemName: symbol).font(.subheadline.weight(.bold))
                    // The circle keeps its size: past xxxLarge the sign would stand out of it.
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .foregroundStyle(taken ? AnyShapeStyle(.white) : AnyShapeStyle(.secondary))
                    .opacity(busy ? 0 : 1)
                    .overlay { if busy { ProgressView().controlSize(.small) } }
                    .frame(width: 34, height: 34)
                    .background(taken ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(Plane.field), in: .circle)
                    .frame(width: 40, height: Measure.target).contentShape(.rect)
            }
            .buttonStyle(.plain).disabled(!taken)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityLabel(name)
            .identified(confirmID)
        }
        .padding(.horizontal, 4)
        .glassEffect(.regular, in: .rect(cornerRadius: 24))
    }
}

extension FootField where Beside == EmptyView {
    init(
        _ prompt: Text, text: Binding<String>, selection: Binding<TextSelection?> = .constant(nil),
        focused: FocusState<Bool>.Binding, symbol: String, name: Text, ready: Bool = true, busy: Bool = false,
        fieldID: String? = nil, confirmID: String? = nil, confirm: @escaping () -> Void
    ) {
        self.init(
            prompt, text: text, selection: selection, focused: focused, symbol: symbol, name: name, ready: ready,
            busy: busy, fieldID: fieldID, confirmID: confirmID, confirm: confirm, beside: { EmptyView() })
    }
}

/// One of the other ways over a field at a page's foot, by its name.
struct FootChip: View {
    let title: Text
    let symbol: String
    var busy = false
    let action: () -> Void

    init(_ title: Text, systemImage symbol: String, busy: Bool = false, action: @escaping () -> Void) {
        self.title = title
        self.symbol = symbol
        self.busy = busy
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            HStack(spacing: 6) {
                if busy {
                    ProgressView().controlSize(.mini)
                } else {
                    Image(systemName: symbol).font(.footnote).accessibilityHidden(true)
                }
                title.font(.subheadline.weight(.medium)).lineLimit(1)
            }
            .padding(.horizontal, 12).frame(minHeight: 34)
            .background(Plane.field, in: .capsule)
            .contentShape(.rect.inset(by: -5))
        }
        .buttonStyle(.plain).disabled(busy)
        // Two stand side by side, and the field needs the room more.
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }
}

/// One quiet line over a page's main action: what the last step said, with
/// the way to take it back, or why the action cannot be taken now.
struct FootLine: View {
    let text: Text
    var id: String?
    /// What can be done about it: to take it back, unless it is named.
    var title: LocalizedStringKey = "Undo"
    var undoID: String?
    var undo: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        // At the largest sizes Undo goes under the words.
        let layout =
            size.isAccessibilitySize
            ? AnyLayout(VStackLayout(spacing: 4)) : AnyLayout(HStackLayout(alignment: .firstTextBaseline, spacing: 10))
        layout {
            text.foregroundStyle(Ink.secondary).multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                .identified(id)
            if let undo {
                Button(title, action: undo).buttonStyle(.plain).fontWeight(.semibold).foregroundStyle(Brand.blue)
                    .fixedSize().identified(undoID)
            }
        }
        .font(.footnote)
        .frame(maxWidth: 420).frame(maxWidth: .infinity)
        .padding(.horizontal, Measure.edge).padding(.top, 6)
    }
}
