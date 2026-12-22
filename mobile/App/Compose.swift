import SwiftUI
import UIKit

/// A longer command, written in the keys' place and read before it runs:
/// Insert leaves it in the line, Send runs it. The words are the Terminal's
/// (`Terminal.draft`), so closing the field loses none of them. A paste of
/// several lines lands here instead of running.
struct ComposeRow: View {
    let terminal: Terminal

    var body: some View {
        VStack(spacing: Measure.gap) {
            if terminal.selection != nil {
                // As high as the two answers, so the marked words stay where
                // they are.
                SelectionRow(terminal: terminal)
            } else {
                AnswerPair(
                    plain: Text(String(localized: "compose.insert", defaultValue: "Insert")), main: Text("Send"),
                    mainEnabled: terminal.canType && !terminal.draft.isEmpty, plainEnabled: terminal.canInsertDraft,
                    mainShortcut: KeyboardShortcut(.return, modifiers: .command),
                    plainID: "insert-command", mainID: "send-command",
                    onPlain: { terminal.sendDraft(enter: false) }, onMain: { terminal.sendDraft(enter: true) }
                )
                .dynamicTypeSize(...DynamicTypeSize.accessibility1)
            }
            HStack(alignment: .bottom, spacing: Measure.gap) {
                ComposeField(terminal: terminal)
                    .overlay(alignment: .topLeading) {
                        if terminal.draft.isEmpty {
                            Text("Command").font(.callout.monospaced()).foregroundStyle(Ink.secondary).lineLimit(1)
                                .padding(.horizontal, ComposeField.inset.left)
                                .padding(.top, ComposeField.inset.top)
                                .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .glassEffect(.regular, in: .rect(cornerRadius: Measure.target / 2))
                GlassCircle("Close", systemImage: "xmark") { terminal.closeCompose() }
                    .keyboardShortcut(.cancelAction)
                    .accessibilityIdentifier("compose-close")
            }
        }
    }
}

/// The field itself, one line high until more is written. A real text view:
/// it stays quick with a paste of any length, and keeps every quote, dash and
/// space as it was typed.
struct ComposeField: UIViewRepresentable {
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    static let inset = UIEdgeInsets(top: 12, left: 16, bottom: 12, right: 16)
    /// Five lines at the standard text size; the rest scrolls inside.
    static let tallest: CGFloat = 124

    func makeCoordinator() -> Coordinator { Coordinator() }

    func makeUIView(context: Context) -> ComposeView {
        let view = ComposeView()
        view.delegate = context.coordinator
        return view
    }

    func updateUIView(_ view: ComposeView, context: Context) {
        view.terminal = terminal
        view.keyboardAppearance = theme.isDark ? .dark : .light
        view.take(terminal.draft)
        view.fleet = fleet
        if !fleet.covered { view.followKeyboard() }
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: ComposeView, context: Context) -> CGSize? {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: 200, height: 0)).width
        guard width > 0, width.isFinite else { return nil }
        return CGSize(width: width, height: uiView.height(for: width))
    }

    @MainActor final class Coordinator: NSObject, UITextViewDelegate {
        func textViewDidChange(_ view: UITextView) {
            guard let view = view as? ComposeView, let terminal = view.terminal else { return }
            // Also while a word is still being composed: a fold then loses nothing.
            let words = view.text ?? ""
            if terminal.draft != words { terminal.draft = words }
            view.invalidateIntrinsicContentSize()
        }

        func textViewDidBeginEditing(_ view: UITextView) {
            guard let terminal = (view as? ComposeView)?.terminal, !terminal.keyboard else { return }
            terminal.keyboard = true
        }

        /// The keyboard was put away. A field that leaves its window with a
        /// fold, gives the keyboard to the program or lends it to what stands
        /// over the session, says nothing of that.
        func textViewDidEndEditing(_ view: UITextView) {
            guard let view = view as? ComposeView, let terminal = view.terminal else { return }
            DispatchQueue.main.async { [weak view, weak terminal] in
                guard let view, let terminal, view.window != nil, !view.isFirstResponder,
                    view.terminal === terminal, terminal.composing, terminal.keyboard,
                    view.fleet?.covered != true, !view.isAsked
                else { return }
                terminal.keyboard = false
            }
        }
    }
}

final class ComposeView: UITextView {
    weak var terminal: Terminal? {
        didSet {
            guard terminal !== oldValue else { return }
            if oldValue?.field === self { oldValue?.field = nil }
            terminal?.field = self
        }
    }
    weak var fleet: Fleet?

    init() {
        super.init(frame: .zero, textContainer: nil)
        backgroundColor = .clear
        textColor = .label
        tintColor = .label
        font = UIFontMetrics(forTextStyle: .callout).scaledFont(for: .monospacedSystemFont(ofSize: 16, weight: .regular))
        adjustsFontForContentSizeCategory = true
        textContainerInset = ComposeField.inset
        textContainer.lineFragmentPadding = 0
        // The traits of the program's own input: the keyboard stays the same
        // height as one gives it to the other.
        autocorrectionType = .no
        autocapitalizationType = .none
        spellCheckingType = .no
        smartQuotesType = .no
        smartDashesType = .no
        smartInsertDeleteType = .no
        inlinePredictionType = .no
        inputAssistantItem.leadingBarButtonGroups = []
        inputAssistantItem.trailingBarButtonGroups = []
        accessibilityLabel = String(localized: "Command")
        accessibilityIdentifier = "compose-message"
        setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { fatalError() }

    /// Words that came from elsewhere, a paste or a file's path. What is being
    /// typed here is among them, a letter half made too: it ends as it is.
    func take(_ words: String) {
        guard text != words else { return }
        if markedTextRange != nil {
            let hand = delegate
            delegate = nil
            unmarkText()
            delegate = hand
        }
        text = words
        selectedRange = NSRange(location: textStorage.length, length: 0)
        invalidateIntrinsicContentSize()
        scrollRangeToVisible(selectedRange)
    }

    /// As high as its words, between one line and five. Long words are not
    /// measured to their end: they fill it anyway.
    func height(for width: CGFloat) -> CGFloat {
        let line = (font?.lineHeight ?? 20) + textContainerInset.top + textContainerInset.bottom
        let most = max(Measure.target, line, ComposeField.tallest)
        guard textStorage.length < 2_000 else { return most }
        let needed = sizeThatFits(CGSize(width: width, height: .greatestFiniteMagnitude)).height
        return min(most, max(Measure.target, needed.rounded(.up)))
    }

    func followKeyboard() {
        guard let terminal, terminal.keyboard != isFirstResponder else { return }
        DispatchQueue.main.async { [weak self] in self?.applyKeyboard() }
    }

    /// As it is wanted now: it may have been put away, or the field closed, since this was asked.
    private func applyKeyboard() {
        guard window != nil, let terminal, terminal.composing, fleet?.covered != true, !isAsked else { return }
        if terminal.keyboard && !isFirstResponder {
            becomeFirstResponder()
        } else if !terminal.keyboard && isFirstResponder {
            resignFirstResponder()
        }
    }

    // At once, as the program's input gives the keyboard up: it never goes down between the two.
    override func didMoveToWindow() {
        super.didMoveToWindow()
        applyKeyboard()
    }
}
