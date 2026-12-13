import SwiftUI

/// Capture list navigation in the focused text field. Let the IME own
/// navigation and Return while it is still composing marked text.
struct CommandField: UIViewRepresentable {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme
    @Binding var search: String
    @Binding var composing: Bool
    let move: (Int) -> Void
    let enter: () -> Void
    let close: () -> Void

    func makeUIView(context: Context) -> Field {
        let field = Field()
        field.accessibilityIdentifier = "command-search"
        field.accessibilityLabel = String(localized: "Find a command or terminal")
        field.textContentType = nil
        field.autocorrectionType = .no
        field.autocapitalizationType = .none
        field.smartQuotesType = .no
        field.smartDashesType = .no
        field.spellCheckingType = .no
        field.inlinePredictionType = .no
        field.returnKeyType = .go
        field.clearButtonMode = .whileEditing
        field.adjustsFontForContentSizeCategory = true
        field.font = UIFont.preferredFont(forTextStyle: .body)
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.delegate = field
        field.addTarget(field, action: #selector(Field.changed), for: .editingChanged)
        return field
    }

    func updateUIView(_ field: Field, context: Context) {
        let prompt = type >= .xxLarge ? String(localized: "Find") : String(localized: "Find a command or terminal")
        let ink = UIColor(theme.muted)
        if field.placeholder != prompt || field.hintColor != ink {
            field.attributedPlaceholder = NSAttributedString(string: prompt, attributes: [.foregroundColor: ink])
            field.hintColor = ink
        }
        if field.markedTextRange == nil, field.text != search { field.text = search }
        field.onMove = move
        field.onEnter = enter
        field.onClose = close
        field.onEdit = { search = $0 }
        field.onComposition = { composing = $0 }
    }

    final class Field: UITextField, UITextFieldDelegate {
        var onMove: ((Int) -> Void)?
        var onEdit: ((String) -> Void)?
        var onComposition: ((Bool) -> Void)?
        var onEnter: (() -> Void)?
        var onClose: (() -> Void)?
        var hintColor: UIColor?
        private var offeredFocus = false

        override func didMoveToWindow() {
            super.didMoveToWindow()
            guard window != nil, !offeredFocus else { return }
            offeredFocus = true
            Task { @MainActor [weak self] in
                guard let self, window != nil else { return }
                becomeFirstResponder()
            }
        }

        @objc func changed() {
            onComposition?(markedTextRange != nil)
            guard markedTextRange == nil else { return }
            onEdit?(text ?? "")
        }

        func textFieldShouldReturn(_ textField: UITextField) -> Bool {
            guard markedTextRange == nil else { return false }
            // Return can arrive in the same event as the final edit.
            changed()
            onEnter?()
            return false
        }

        override func canPerformAction(_ action: Selector, withSender sender: Any?) -> Bool {
            if action == #selector(navigate) {
                return isFirstResponder && markedTextRange == nil
            }
            return super.canPerformAction(action, withSender: sender)
        }

        override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
            if markedTextRange == nil, presses.count == 1, let key = presses.first?.key {
                switch key.keyCode {
                case .keyboardP
                where key.modifierFlags.intersection([.command, .shift, .alternate, .control]) == [.command, .shift]:
                    onClose?()
                    return
                case .keyboardReturnOrEnter, .keypadEnter:
                    _ = textFieldShouldReturn(self)
                    return
                case .keyboardEscape:
                    onClose?()
                    return
                case .keyboardDownArrow:
                    onMove?(1)
                    return
                case .keyboardUpArrow:
                    onMove?(-1)
                    return
                case .keyboardPageDown:
                    onMove?(6)
                    return
                case .keyboardPageUp:
                    onMove?(-6)
                    return
                case .keyboardTab:
                    onMove?(key.modifierFlags.contains(.shift) ? -1 : 1)
                    return
                default: break
                }
            }
            super.pressesBegan(presses, with: event)
        }

        override var keyCommands: [UIKeyCommand]? {
            guard markedTextRange == nil else { return super.keyCommands }
            let keys: [(String, UIKeyModifierFlags)] = [
                (UIKeyCommand.inputUpArrow, []), (UIKeyCommand.inputDownArrow, []),
                (UIKeyCommand.inputPageUp, []), (UIKeyCommand.inputPageDown, []),
                ("\t", []), ("\t", .shift), (UIKeyCommand.inputEscape, []),
                ("\r", []), ("p", [.command, .shift]),
            ]
            return keys.map { input, flags in
                let command = UIKeyCommand(input: input, modifierFlags: flags, action: #selector(navigate))
                command.wantsPriorityOverSystemBehavior = true
                return command
            }
        }

        @objc private func navigate(_ key: UIKeyCommand) {
            guard markedTextRange == nil else { return }
            switch key.input {
            case UIKeyCommand.inputEscape, "p": onClose?()
            case "\r": _ = textFieldShouldReturn(self)
            case UIKeyCommand.inputPageUp: onMove?(-6)
            case UIKeyCommand.inputPageDown: onMove?(6)
            case UIKeyCommand.inputUpArrow: onMove?(-1)
            case UIKeyCommand.inputDownArrow: onMove?(1)
            case "\t": onMove?(key.modifierFlags.contains(.shift) ? -1 : 1)
            default: break
            }
        }
    }
}

/// Keep the recovery action above the keyboard and avoid repeating a long
/// query in a title that will truncate in a narrow sheet.
struct EmptySearch: View {
    let title: LocalizedStringKey
    @Binding var text: String
    let id: String
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type

    init(_ title: LocalizedStringKey, text: Binding<String>, id: String) {
        self.title = title
        _text = text
        self.id = id
    }

    var body: some View {
        VStack(spacing: 8) {
            if !type.isAccessibilitySize {
                Image(systemName: "magnifyingglass").font(.title2.weight(.medium))
                    .foregroundStyle(theme.muted).accessibilityHidden(true)
            }
            Text(title).font(.headline).fixedSize(horizontal: false, vertical: true)
                .accessibilityAddTraits(.isHeader)
            if !text.isEmpty {
                Button {
                    text = ""
                } label: {
                    Text("Clear search").fixedSize(horizontal: false, vertical: true)
                        .frame(minHeight: 44).padding(.horizontal, 14)
                        .background(theme.tint.opacity(0.12), in: .rect(cornerRadius: 16)).contentShape(.rect)
                }
                .buttonStyle(.plain).foregroundStyle(theme.tint).accessibilityIdentifier(id + "-clear-search")
            }
        }
        .multilineTextAlignment(.center)
        .padding(.horizontal, 8).padding(.vertical, 10)
        .frame(maxWidth: .infinity)
    }
}

/// A list can have its own persistent bottom actions. Keep filtering
/// above the rows so a floating search field cannot intercept those taps.
private struct ListFilter: ViewModifier {
    let prompt: LocalizedStringKey
    @Binding var text: String
    let id: String
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var open = false
    @FocusState private var focused: Bool
    private var visible: Bool { open || !text.isEmpty }

    private func toggle() {
        if visible {
            focused = false
            text = ""
            open = false
        } else {
            open = true
        }
    }

    func body(content: Content) -> some View {
        content
            .safeAreaInset(edge: .top, spacing: 0) {
                if visible {
                    HStack(spacing: 8) {
                        if !type.isAccessibilitySize {
                            Image(systemName: "magnifyingglass").foregroundStyle(theme.muted).accessibilityHidden(true)
                        }
                        let hint: LocalizedStringKey = type >= .xxLarge ? "Find" : prompt
                        TextField(hint, text: $text, prompt: Text(hint).foregroundStyle(theme.muted))
                            .literalInput().submitLabel(.search)
                            .focused($focused).onAppear { focused = true }
                            .onSubmit { focused = false }
                            .accessibilityLabel(Text(prompt))
                            .accessibilityIdentifier(id + "-field")
                            .accessibilityAddTraits(.isSearchField)
                        if !text.isEmpty {
                            Button("Clear search", systemImage: "xmark.circle.fill") {
                                text = ""
                                focused = true
                            }
                            .foregroundStyle(theme.muted).labelStyle(.iconOnly).buttonStyle(IconAction())
                            .accessibilityIdentifier(id + "-clear")
                        }
                    }
                    .padding(.leading, 14).padding(.trailing, text.isEmpty ? 14 : 2)
                    .frame(minHeight: 46)
                    .background(.primary.opacity(0.085), in: .rect(cornerRadius: 16))
                    .padding(.horizontal, 15).padding(.vertical, 6)
                    .background(.bar)
                }
            }
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button(
                        visible ? "Close search" : prompt,
                        systemImage: visible ? "magnifyingglass.circle.fill" : "magnifyingglass", action: toggle
                    )
                    .accessibilityIdentifier(id + "-filter")
                    .keyboardShortcut("f")
                }
            }
    }
}

extension View {
    func listFilter(_ prompt: LocalizedStringKey, text: Binding<String>, id: String) -> some View {
        modifier(ListFilter(prompt: prompt, text: text, id: id))
    }
}
