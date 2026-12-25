import SwiftUI

/// Where the caret stands, counted from 1.
struct SourcePosition: Equatable {
    var line = 1
    var column = 1
}

/// A file's text, to read and to change: in the fixed-width type of the
/// terminals, its lines wrapped, passing under the bars and the foot. It
/// stays the same view while the text under it is replaced.
struct SourceEditor: UIViewRepresentable {
    @Binding var text: String
    /// Another one each time the text is not what was typed here.
    let generation: UUID
    var editable = true
    var id = "source-editor"
    /// What VoiceOver calls it: the file's name.
    let name: String
    /// What the bars, the foot and the keyboard cover of it.
    let insets: EdgeInsets
    /// Where the caret was.
    var selection = NSRange(location: 0, length: 0)
    /// The character that stood at the top, where the text was scrolled
    /// since; else it opens at the caret.
    var top: Int?
    /// A new file holds nothing to read: it opens to be written in.
    var begins = false
    var remember: (NSRange) -> Void = { _ in }
    var scrolled: (Int) -> Void = { _ in }
    @Binding var view: UITextView?
    @Binding var position: SourcePosition
    @Binding var typing: Bool
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences

    func makeCoordinator() -> Coordinator { Coordinator(self) }

    func makeUIView(context: Context) -> SourceTextView {
        let editor = SourceTextView()
        editor.accessibilityIdentifier = id
        editor.backgroundColor = .clear
        editor.autocorrectionType = .no
        editor.autocapitalizationType = .none
        editor.smartDashesType = .no
        editor.smartQuotesType = .no
        editor.smartInsertDeleteType = .no
        editor.spellCheckingType = .no
        editor.inlinePredictionType = .no
        editor.isFindInteractionEnabled = true
        editor.keyboardDismissMode = .interactive
        editor.alwaysBounceVertical = true
        // The bars and the foot are told as insets: the text passes under them.
        editor.contentInsetAdjustmentBehavior = .never
        editor.automaticallyAdjustsScrollIndicatorInsets = false
        editor.textContainer.lineFragmentPadding = 0
        editor.textContainerInset = .init(top: 8, left: Measure.margin, bottom: 16, right: Measure.margin)
        style(editor)
        context.coordinator.show(text, in: editor, at: selection)
        editor.delegate = context.coordinator
        editor.settle = { [top, begins, weak coordinator = context.coordinator] editor in
            coordinator?.arrive(editor, top: top)
            if begins { Task { @MainActor in editor.becomeFirstResponder() } }
        }
        Task { @MainActor [weak editor] in
            guard let editor else { return }
            view = editor
            context.coordinator.count(editor)
        }
        return editor
    }

    func updateUIView(_ editor: SourceTextView, context: Context) {
        context.coordinator.parent = self
        if !SourceFile.same(context.coordinator.shown, text) { context.coordinator.show(text, in: editor) }
        style(editor)
        if editor.isEditable != editable { editor.isEditable = editable }
        if editor.accessibilityLabel != name { editor.accessibilityLabel = name }
        inset(editor)
    }

    private func inset(_ editor: SourceTextView) {
        let old = editor.contentInset
        let new = UIEdgeInsets(top: insets.top, left: 0, bottom: insets.bottom, right: 0)
        guard old != new else { return }
        let atTop = editor.contentOffset.y <= -old.top + 1
        editor.contentInset = new
        editor.verticalScrollIndicatorInsets = new
        if atTop { editor.contentOffset.y = -new.top }
        // The keyboard came up, or the foot over it grew: the line that is
        // written stays in sight.
        if new.bottom > old.bottom, editor.isFirstResponder { editor.scrollRangeToVisible(editor.selectedRange) }
    }

    /// The type of the terminals, no smaller than the decided size, and as
    /// much larger as the person's text size asks.
    private func style(_ editor: SourceTextView) {
        let settings = preferences.type
        let base = settings.font().withSize(max(13, settings.size))
        let font = UIFontMetrics(forTextStyle: .footnote).scaledFont(
            for: base, maximumPointSize: max(26, settings.size), compatibleWith: editor.traitCollection)
        let ink = UIColor(rgb: theme.foreground)
        guard editor.font != font || editor.ink != ink else { return }
        editor.ink = ink
        let lines = NSMutableParagraphStyle()
        lines.lineSpacing = max(2, font.pointSize * 21 / 13 - font.lineHeight)
        editor.look = [.font: font, .foregroundColor: ink, .paragraphStyle: lines]
        editor.font = font
        editor.dress()
    }

    @MainActor final class Coordinator: NSObject, UITextViewDelegate {
        var parent: SourceEditor
        /// The text as it was last put in, or typed.
        private(set) var shown = ""
        private var replacing = false
        private var work: Task<Void, Never>?

        init(_ parent: SourceEditor) { self.parent = parent }

        /// Puts a text in place of the one shown; what is read, and the
        /// caret, stay as near to where they were as the new text allows.
        /// `place`: where the caret goes in a view that is only being made; of
        /// itself it goes to the end of what is put in.
        func show(_ text: String, in editor: SourceTextView, at place: NSRange? = nil) {
            shown = text
            guard !SourceFile.same(editor.text ?? "", text) else { return }
            let caret = place ?? editor.selectedRange
            let offset = editor.contentOffset
            replacing = true
            defer {
                replacing = false
                parent.remember(editor.selectedRange)
            }
            editor.text = text
            editor.dress()
            editor.undoManager?.removeAllActions()
            let end = text.utf16.count
            let start = min(caret.location, end)
            let range = NSRange(location: start, length: min(caret.length, end - start))
            editor.selectedRange = Range(range, in: text) == nil ? NSRange(location: 0, length: 0) : range
            guard editor.window != nil else { return }
            editor.layoutIfNeeded()
            let last = editor.contentSize.height + editor.contentInset.bottom - editor.bounds.height
            editor.contentOffset.y = min(offset.y, max(-editor.contentInset.top, last))
        }

        /// Its first place: where it was left, or the caret's line, as where a
        /// line was asked for.
        func arrive(_ editor: SourceTextView, top: Int?) {
            let place = top ?? editor.selectedRange.location
            guard place > 0, let at = editor.position(from: editor.beginningOfDocument, offset: place) else { return }
            let line = editor.caretRect(for: at)
            guard line.minY.isFinite else { return }
            let room = editor.bounds.height - editor.contentInset.top - editor.contentInset.bottom
            let above = top == nil ? room / 3 : 0
            let last = editor.contentSize.height + editor.contentInset.bottom - editor.bounds.height
            editor.contentOffset.y = max(-editor.contentInset.top, min(line.minY - above - editor.contentInset.top, last))
        }

        func textViewDidChange(_ editor: UITextView) {
            var text = editor.text ?? ""
            text.makeContiguousUTF8()
            shown = text
            parent.text = text
            // Emptied, it would go on in the system's own type.
            if text.isEmpty { (editor as? SourceTextView)?.dress() }
        }

        func textViewDidBeginEditing(_ editor: UITextView) { parent.typing = true }
        func textViewDidEndEditing(_ editor: UITextView) { parent.typing = false }

        func textViewDidChangeSelection(_ editor: UITextView) {
            guard !replacing else { return }
            parent.remember(editor.selectedRange)
            count(editor)
        }

        func scrollViewDidEndDragging(_ scroll: UIScrollView, willDecelerate: Bool) {
            if !willDecelerate { left(scroll) }
        }
        func scrollViewDidEndDecelerating(_ scroll: UIScrollView) { left(scroll) }

        private func left(_ scroll: UIScrollView) {
            guard let editor = scroll as? UITextView else { return }
            let point = CGPoint(x: Measure.margin, y: editor.contentOffset.y + editor.contentInset.top + 4)
            guard let first = editor.closestPosition(to: point) else { return }
            parent.scrolled(editor.offset(from: editor.beginningOfDocument, to: first))
        }

        /// The caret's line and column, counted once it rests.
        func count(_ editor: UITextView) {
            work?.cancel()
            work = Task { @MainActor [weak self, weak editor] in
                try? await Task.sleep(for: .milliseconds(90))
                guard !Task.isCancelled, let self, let editor else { return }
                let text = shown
                let caret = editor.selectedRange.location
                let position = await Self.position(of: caret, in: text)
                guard !Task.isCancelled else { return }
                if parent.position != position { parent.position = position }
            }
        }

        @concurrent private static func position(of caret: Int, in text: String) async -> SourcePosition {
            guard let place = Range(NSRange(location: caret, length: 0), in: text)?.lowerBound else { return .init() }
            let before = text[..<place]
            let start = before.lastIndex(where: \.isNewline).map { text.index(after: $0) } ?? text.startIndex
            return SourcePosition(line: before.count(where: \.isNewline) + 1, column: text[start..<place].count + 1)
        }
    }
}

/// The text view under it: all of its text looks the same, whatever is
/// typed, pasted or put in, and it takes its place once it has a size.
final class SourceTextView: UITextView {
    fileprivate var look = [NSAttributedString.Key: Any]()
    fileprivate var ink: UIColor?
    fileprivate var settle: ((SourceTextView) -> Void)?

    fileprivate func dress() {
        typingAttributes = look
        textStorage.setAttributes(look, range: NSRange(location: 0, length: textStorage.length))
    }

    /// A touch that is asked for by its name falls in the middle of what is
    /// in sight of it, not under a bar.
    override var accessibilityActivationPoint: CGPoint {
        get {
            let seen = UIAccessibility.convertToScreenCoordinates(bounds.inset(by: contentInset), in: self)
            return CGPoint(x: seen.midX, y: seen.midY)
        }
        set {}
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        guard let settle, window != nil, bounds.height > 0 else { return }
        self.settle = nil
        settle(self)
    }
}
