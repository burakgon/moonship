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
        field.configure()
        field.clearButtonMode = .whileEditing
        return field
    }

    func updateUIView(_ field: Field, context: Context) {
        let prompt = type >= .xxLarge ? String(localized: "Find") : String(localized: "Find a command or terminal")
        field.update(text: search, prompt: prompt, color: UIColor(theme.muted))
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
        var filtering = false
        var onFocus: ((Bool) -> Void)?
        private var hintColor: UIColor?
        func configure() {
            textContentType = nil
            autocorrectionType = .no
            autocapitalizationType = .none
            smartQuotesType = .no
            smartDashesType = .no
            spellCheckingType = .no
            inlinePredictionType = .no
            returnKeyType = .go
            adjustsFontForContentSizeCategory = true
            font = UIFont.preferredFont(forTextStyle: .body)
            setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
            delegate = self
            addTarget(self, action: #selector(Field.changed), for: .editingChanged)
        }

        func update(text value: String, prompt: String, color: UIColor) {
            if placeholder != prompt || hintColor != color {
                attributedPlaceholder = NSAttributedString(string: prompt, attributes: [.foregroundColor: color])
                hintColor = color
            }
            if markedTextRange == nil, text != value { text = value }
        }

        func textFieldDidBeginEditing(_ textField: UITextField) { onFocus?(true) }
        func textFieldDidEndEditing(_ textField: UITextField) { onFocus?(false) }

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
                if filtering {
                    if key.keyCode == .keyboardF
                        && key.modifierFlags.intersection([.command, .shift, .alternate, .control]) == .command
                    {
                        selectAll(nil)
                        return
                    }
                    if key.keyCode == .keyboardEscape {
                        onClose?()
                        return
                    }
                    super.pressesBegan(presses, with: event)
                    return
                }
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
            let keys: [(String, UIKeyModifierFlags)]
            if filtering {
                keys = [("f", .command), (UIKeyCommand.inputEscape, [])]
            } else {
                keys = [
                    (UIKeyCommand.inputUpArrow, []), (UIKeyCommand.inputDownArrow, []),
                    (UIKeyCommand.inputPageUp, []), (UIKeyCommand.inputPageDown, []),
                    ("\t", []), ("\t", .shift), (UIKeyCommand.inputEscape, []),
                    ("\r", []), ("p", [.command, .shift]),
                ]
            }
            return keys.map { input, flags in
                let command = UIKeyCommand(input: input, modifierFlags: flags, action: #selector(navigate))
                command.wantsPriorityOverSystemBehavior = true
                return command
            }
        }

        @objc private func navigate(_ key: UIKeyCommand) {
            guard markedTextRange == nil else { return }
            switch key.input {
            case "f" where filtering: selectAll(nil)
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

extension UIView {
    fileprivate var hasEditingField: Bool {
        (isFirstResponder && self is UIKeyInput) || subviews.contains(where: { $0.hasEditingField })
    }
}

/// A presented sheet has a different responder chain from the terminal.
/// Give Find a target while no text field is active, scoped to this list.
private struct ListKeys: UIViewControllerRepresentable {
    var fieldFocused: Bool
    var close: () -> Void
    var find: () -> Void

    func makeUIViewController(context: Context) -> Controller { Controller() }
    func updateUIViewController(_ controller: Controller, context: Context) {
        controller.find = find
        controller.close = close
        controller.fieldFocused = fieldFocused
    }

    final class Controller: UIViewController {
        var find: (() -> Void)?
        var close: (() -> Void)?
        var fieldFocused = false {
            didSet {
                if oldValue && !fieldFocused && available {
                    // Let the new responder (e.g. a sign-in field) take
                    // focus before reclaiming the list after Search.
                    Task { @MainActor [weak self] in self?.resume() }
                }
            }
        }
        private var available = false
        private func resume() {
            guard canBecomeFirstResponder, !isFirstResponder, let window = viewIfLoaded?.window, window.isKeyWindow,
                !window.hasEditingField
            else { return }
            becomeFirstResponder()
        }
        override var canBecomeFirstResponder: Bool { available && !fieldFocused }
        override func viewDidLoad() {
            super.viewDidLoad()
            view.isUserInteractionEnabled = false
        }
        override func viewDidAppear(_ animated: Bool) {
            super.viewDidAppear(animated)
            available = true
            resume()
        }
        override func viewWillDisappear(_ animated: Bool) {
            available = false
            if isFirstResponder { resignFirstResponder() }
            super.viewWillDisappear(animated)
        }
        override var keyCommands: [UIKeyCommand]? {
            guard available, !fieldFocused else { return nil }
            let command = UIKeyCommand(input: "f", modifierFlags: .command, action: #selector(start))
            command.discoverabilityTitle = String(localized: "Find")
            command.wantsPriorityOverSystemBehavior = true
            let escape = UIKeyCommand(input: UIKeyCommand.inputEscape, modifierFlags: [], action: #selector(end))
            escape.wantsPriorityOverSystemBehavior = true
            return [command, escape]
        }
        @objc private func start() {
            if available && !fieldFocused { find?() }
        }
        @objc private func end() {
            if available && !fieldFocused { close?() }
        }
    }
}

/// Keep marked text and system editing commands in the input. While the
/// field is focused, Find selects the query and Escape closes only search.
private struct FilterInput: UIViewRepresentable {
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    let prompt: LocalizedStringResource
    let id: String
    @Binding var text: String
    @Binding var focused: Bool
    let close: () -> Void

    func makeUIView(context: Context) -> CommandField.Field {
        let field = CommandField.Field()
        field.filtering = true
        field.configure()
        field.returnKeyType = .search
        field.accessibilityIdentifier = id + "-field"
        field.accessibilityLabel = String(localized: prompt)
        field.accessibilityTraits.insert(.searchField)
        return field
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: CommandField.Field, context: Context) -> CGSize? {
        // A UIKit input accepts the whole proposed sheet height by default.
        // Keep a full-height tap target even at the smallest text size.
        guard let width = proposal.width, width.isFinite else { return nil }
        return CGSize(width: width, height: max(44, uiView.intrinsicContentSize.height))
    }

    func updateUIView(_ field: CommandField.Field, context: Context) {
        let hint = type >= .xxLarge ? String(localized: "Find") : String(localized: prompt)
        field.update(text: text, prompt: hint, color: UIColor(theme.muted))
        field.onEdit = { text = $0 }
        field.onClose = close
        field.onEnter = { [weak field] in field?.resignFirstResponder() }
        field.onFocus = { focused = $0 }
        if focused && !field.isFirstResponder && field.window != nil {
            Task { @MainActor [weak field] in
                guard let field, focused, !field.isFirstResponder, field.window?.isKeyWindow == true else { return }
                if field.becomeFirstResponder() && field.markedTextRange == nil { field.selectAll(nil) }
            }
        }
    }

    static func dismantleUIView(_ field: CommandField.Field, coordinator: ()) {
        field.onFocus = nil
        field.resignFirstResponder()
    }
}

/// A list can have its own persistent bottom actions. Keep filtering
/// above the rows so a floating search field cannot intercept those taps.
private struct ListFilter: ViewModifier {
    let prompt: LocalizedStringResource
    @Binding var text: String
    let id: String
    let enabled: Bool
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var open = false
    @State private var focused = false
    @Environment(\.dismiss) private var dismiss
    private var visible: Bool { enabled && (open || !text.isEmpty) }

    private func close() {
        focused = false
        text = ""
        open = false
    }

    private func find() {
        if visible {
            focused = true
        } else {
            open = true
        }
    }

    func body(content: Content) -> some View {
        content
            .onChange(of: enabled) { if !enabled { close() } }
            .background {
                if enabled {
                    ListKeys(
                        fieldFocused: focused,
                        close: {
                            if visible { close() } else { dismiss() }
                        }, find: find
                    ).frame(width: 0, height: 0)
                }
            }
            .safeAreaInset(edge: .top, spacing: 0) {
                if visible {
                    HStack(spacing: 8) {
                        if !type.isAccessibilitySize {
                            Image(systemName: "magnifyingglass").foregroundStyle(theme.muted).accessibilityHidden(true)
                        }
                        FilterInput(prompt: prompt, id: id, text: $text, focused: $focused, close: close)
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
            .accessibilityAction(.escape) {
                if visible { close() } else { dismiss() }
            }
            .toolbar {
                if enabled {
                    ToolbarItem(placement: .primaryAction) {
                        Button(
                            visible ? LocalizedStringResource("Close search") : prompt,
                            systemImage: visible ? "magnifyingglass.circle.fill" : "magnifyingglass"
                        ) {
                            if visible { close() } else { find() }
                        }
                        .accessibilityIdentifier(id + "-filter")
                    }
                }
            }
    }
}

extension View {
    func listFilter(_ prompt: LocalizedStringResource, text: Binding<String>, id: String, enabled: Bool = true)
        -> some View
    {
        modifier(ListFilter(prompt: prompt, text: text, id: id, enabled: enabled))
    }
}
