import SwiftUI
import UIKit

// The view a field writes in, and the things among its words: which there are while one writes, that each is
// passed and taken away as one, and what a press on it opens.

/// The things in the words of one field.
@MainActor
final class FieldPieces: PieceParagraphs, UIGestureRecognizerDelegate {
    /// Counts how often the same words came to be drawn in another way, for who measures them.
    @MainActor @Observable final class Drawn {
        fileprivate(set) var times = 0
    }

    let drawn = Drawn()
    private(set) var names = FieldNames()
    /// What a press on one does; nothing for one that leads nowhere from here.
    var leads: (FieldOpens) -> (() -> Void)? = { _ in nil }
    /// What is pasted there, and copied out of it.
    let paste = FieldPaste()
    /// Where they are written, once it was found.
    private(set) weak var field: UITextView?
    /// Those that stood there, by their words.
    private var kept = Set<String>()
    /// Where the caret is, or what is marked; and where it went with a change that is not told yet.
    private var caret: Range<Int>?
    private var moved: Range<Int>?
    /// What was marked last, with the words it was marked in: once somebody hears of a cut, both are gone.
    private var marked: (words: String, at: Range<Int>)?
    /// They are to be drawn anew once what an input method composes is written.
    private var owes = false
    private lazy var press = UITapGestureRecognizer(target: self, action: #selector(isPressed))

    // MARK: Which there are

    /// What the words may name; those that stand there are looked through again.
    func know(_ new: FieldNames) {
        guard new != names else { return }
        names = new
        look()
    }

    /// Looks for them again where nothing was written: other things are known, or one writes no more.
    private func look() {
        guard field?.markedTextRange == nil else {
            owes = true
            return
        }
        owes = false
        let before = read
        guard find(in: before.words, before.letters) != before.pieces else { return }
        drawAll()
    }

    /// One whose name is written just now, at the end of a line, is none before something stands behind it, or
    /// one writes no more: "@src" is a folder, and may become "@src/app".
    override func find(in words: String, _ letters: [UInt16]) -> [FieldPiece] {
        let isWritten = field?.isFirstResponder == true
        func said(_ piece: FieldPiece) -> String { String(decoding: letters[piece.at], as: UTF16.self) }
        let found = names.pieces(in: words).filter { piece in
            let end = piece.at.upperBound
            return !isWritten || end < letters.count && letters[end] != 0x0a || kept.contains(said(piece))
        }
        kept = Set(found.map(said))
        return found
    }

    override var room: CGFloat {
        guard let box = field?.textContainer, box.size.width > 0 else { return super.room }
        return box.size.width - 2 * box.lineFragmentPadding
    }

    /// Those in the field's words, as they are drawn now or were before the last change.
    func pieces(of words: String) -> [FieldPiece] {
        if let known = [read, stood].compactMap({ $0 }).first(where: { $0.words == words }) { return known.pieces }
        return names.pieces(in: words)
    }

    // MARK: The field

    /// The field's view: its words are drawn by this one from now on.
    func draw(in new: UITextView) {
        guard new !== field else {
            if isOutgrown, new.markedTextRange == nil { drawAll() }
            return
        }
        field?.removeGestureRecognizer(press)
        NotificationCenter.default.removeObserver(self)
        field = new
        paste.takes(new)
        NotificationCenter.default.addObserver(
            self, selector: #selector(isCopied), name: UIPasteboard.changedNotification, object: UIPasteboard.general)
        guard draw(in: new.textLayoutManager) else { return }
        press.delegate = self
        new.addGestureRecognizer(press)
        let center = NotificationCenter.default
        center.addObserver(
            self, selector: #selector(isLeft), name: UITextView.textDidEndEditingNotification, object: new)
        center.addObserver(
            self, selector: #selector(isWritten), name: UITextView.textDidChangeNotification, object: new)
        // Its lines may stand there already, drawn before it was asked: those of a draft it opened with.
        if read.pieces.isEmpty { look() } else { drawAll() }
    }

    private func drawAll() {
        drawAnew()
        drawn.times += 1
    }

    /// Something was copied while one writes here: words of this field, where some are marked, or were as they were cut.
    @objc private func isCopied() {
        guard let field, field.isFirstResponder else { return }
        func told(_ words: String, _ at: Range<Int>) {
            let all = Array(words.utf16)
            guard at.upperBound <= all.count else { return }
            let own = all.words(at)
            func bare(_ words: String) -> String { words.trimmingCharacters(in: .whitespacesAndNewlines) }
            paste.copied(own, bare(own) == bare(words))
        }
        let now = Range(field.selectedRange) ?? 0..<0
        if !now.isEmpty { return told(field.text, now) }
        guard let marked else { return }
        var rest = Array(marked.words.utf16)
        guard marked.at.upperBound <= rest.count else { return }
        rest.removeSubrange(marked.at)
        if rest.words() == field.text { told(marked.words, marked.at) }
    }

    @objc private func isLeft() { look() }
    @objc private func isWritten() { if owes { look() } }

    // MARK: Each is one

    /// The words of the field were changed by hand: they go on to `take`, and where a part of one was taken
    /// away without the rest of it, with that rest.
    func change(_ before: String, to after: String, take: (String, Int?) -> Void) {
        // SwiftUI may tell of one and the same letter twice: what the field has made of it since then stands.
        if let field, field.markedTextRange == nil, field.text == before, after != before { return }
        defer { (caret, moved) = (moved ?? caret, nil) }
        guard field?.markedTextRange == nil,
            let (words, at) = pieces(of: before).whole(from: before, to: after, at: caret)
        else { return take(after, nil) }
        // The field takes the rest itself: one Undo brings all of it back. It tells the words then.
        if let field, field.text == after,
            let start = field.position(from: field.beginningOfDocument, offset: at),
            let end = field.position(from: start, offset: after.utf16.count - words.utf16.count),
            let rest = field.textRange(from: start, to: end)
        {
            field.replace(rest, withText: "")
            if field.text == words { return }
        }
        take(words, at)
    }

    /// Where a caret goes, or what is marked: never within one. `stands`: where it is known to be.
    func settle(_ selection: TextSelection?, in words: String, stands: TextSelection?) -> TextSelection? {
        // Before anyone writes in a field SwiftUI tells of a caret behind the first letter, and would put it
        // there as the keyboard comes. Nobody did: one goes on at the end of the words, or where one was.
        guard field?.isFirstResponder == true else { return stands }
        if let field, field.text != words || field.markedTextRange != nil {
            // It went there with letters that come or go.
            moved = Range(field.selectedRange)
            return selection
        }
        guard case .selection(let range) = selection?.indices, range.upperBound <= words.endIndex else {
            return selection
        }
        let now = range.lowerBound.utf16Offset(in: words)..<range.upperBound.utf16Offset(in: words)
        let place = pieces(of: words).outside(now, from: caret)
        caret = place
        if !place.isEmpty { marked = (words, place) }
        guard place != now else { return selection }
        let start = String.Index(utf16Offset: place.lowerBound, in: words)
        let end = String.Index(utf16Offset: place.upperBound, in: words)
        return place.isEmpty ? TextSelection(insertionPoint: start) : TextSelection(range: start..<end)
    }

    // MARK: A press

    /// What a press at a place opens: the first one in a field is for its keyboard.
    func opens(at point: CGPoint) -> (() -> Void)? {
        guard let field, field.isFirstResponder, let layout, let content else { return nil }
        let read = read
        let place = CGPoint(x: point.x - field.textContainerInset.left, y: point.y - field.textContainerInset.top)
        return read.pieces.lazy.compactMap { [names, leads] piece -> (() -> Void)? in
            guard let what = names.opens(piece, of: read.words).flatMap(leads),
                let start = content.location(content.documentRange.location, offsetBy: piece.at.lowerBound),
                let end = content.location(start, offsetBy: piece.at.count),
                let range = NSTextRange(location: start, end: end)
            else { return nil }
            var isHere = false
            layout.enumerateTextSegments(in: range, type: .standard, options: []) { _, box, _, _ in
                isHere = isHere || box.contains(place)
                return !isHere
            }
            return isHere ? what : nil
        }.first
    }

    @objc private func isPressed() {
        guard let field else { return }
        opens(at: press.location(in: field))?()
    }

    /// All other presses are the field's own.
    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        field.map { opens(at: touch.location(in: $0)) != nil } ?? false
    }

    func gestureRecognizer(
        _ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer
    ) -> Bool { other is UITapGestureRecognizer }

    // MARK: For who measures and who reads aloud

    /// The words as wide as they are drawn, in letters of this size, and never without a line.
    func sized(_ words: String, _ size: CGFloat) -> AttributedString {
        // They may come to be drawn otherwise without a change of theirs.
        _ = drawn.times
        return (measured(words, size) ?? AttributedString(words)) + AttributedString("\u{200B}")
    }

    /// Nothing where they are only words.
    private func measured(_ words: String, _ size: CGFloat) -> AttributedString? {
        let pieces = pieces(of: words)
        guard !pieces.isEmpty else { return nil }
        let letters = Array(words.utf16)
        let font = UIFont.systemFont(ofSize: size)
        var (all, at) = (AttributedString(), 0)
        for piece in pieces {
            all += AttributedString(String(decoding: letters[at..<piece.at.lowerBound], as: UTF16.self))
            all +=
                PieceLetters(piece, of: letters, PieceSize(font: font), most: most(font)).measured
            at = piece.at.upperBound
        }
        return all + AttributedString(String(decoding: letters[at...], as: UTF16.self))
    }

    /// The names of those a press opens, with what it does.
    func openable(_ words: String) -> [(name: String, open: () -> Void)] {
        let letters = Array(words.utf16)
        return pieces(of: words).compactMap { piece in
            names.opens(piece, of: words).flatMap(leads).map { (letters.words(piece.shown), $0) }
        }
    }
}

/// Stands behind a field and finds the view it writes in: the nearest text over it.
private struct FieldFinder: UIViewRepresentable {
    let pieces: FieldPieces
    /// With other words it looks at the field again.
    let words: String

    final class Finder: UIView {
        var pieces: FieldPieces?

        override func didMoveToWindow() {
            super.didMoveToWindow()
            setNeedsLayout()
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard let window, bounds.width > 0 else { return }
            let here = convert(bounds, to: window)
            // Each view is looked at once: a lazy search would go through all under it once more at every level.
            func find(in view: UIView, but seen: UIView?) -> UITextView? {
                if let text = view as? UITextView {
                    return text.convert(text.bounds, to: window).intersects(here) ? text : nil
                }
                for under in view.subviews where under !== seen {
                    if let text = find(in: under, but: nil) { return text }
                }
                return nil
            }
            var (over, seen): (UIView?, UIView?) = (self, nil)
            while let view = over {
                if let text = find(in: view, but: seen) {
                    pieces?.draw(in: text)
                    return
                }
                (over, seen) = (view.superview, view)
            }
        }
    }

    func makeUIView(context: Context) -> Finder {
        let finder = Finder()
        finder.isUserInteractionEnabled = false
        finder.pieces = pieces
        return finder
    }

    func updateUIView(_ finder: Finder, context: Context) {
        finder.pieces = pieces
        finder.setNeedsLayout()
    }
}

/// What stands around a field's lines, behind its buttons: a finger there is one on the field. Of itself it takes one on
/// its lines alone, half of what one sees. A tap that only brought the keyboard would keep a long press from it, and
/// with that Paste.
struct FieldReach: UIViewRepresentable {
    let pieces: FieldPieces

    final class Reach: UIView {
        var pieces: FieldPieces?

        override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? {
            super.hitTest(point, with: event).map { pieces?.field ?? $0 }
        }
    }

    func makeUIView(context: Context) -> Reach { Reach() }
    func updateUIView(_ reach: Reach, context: Context) { reach.pieces = pieces }
}

extension View {
    /// The things in the words of this field are drawn by `pieces`; `known`: what the words may name there.
    func names(
        _ pieces: FieldPieces, _ known: FieldNames, in words: String,
        leads: @escaping (FieldOpens) -> (() -> Void)? = { _ in nil }
    ) -> some View {
        background(FieldFinder(pieces: pieces, words: words))
            .onChange(of: known, initial: true) { pieces.know($1) }
            .onAppear { pieces.leads = leads }
            .accessibilityActions {
                ForEach(Array(pieces.openable(words).enumerated()), id: \.offset) { _, one in
                    Button("Open: \(one.name)", action: one.open)
                }
            }
    }
}
