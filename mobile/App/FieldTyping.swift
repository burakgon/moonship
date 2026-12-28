import SwiftUI
import UIKit

/// What a field makes of what is typed into it by hand.
@MainActor enum FieldTyping {
    /// What a Return makes of the words, in a list or in a block of code, and where one writes on then; nil
    /// where it is a line as any other. The field knows where its caret is before its page does.
    static func goesOn(from before: String, to now: String) -> (words: String, caret: TextSelection)? {
        // SwiftUI may tell of one and the same letter twice: the second time it is no other.
        if let last, last.now == now, last.made.words == before { return last.made }
        guard !puts, let field = UIResponder.first as? UITextView, field.markedTextRange == nil,
            let edit = FieldLists.written(from: before, to: now, caret: field.selectedRange.location)
        else { return nil }
        let words = edit.applied(to: now)
        let made = (words: words, caret: TextSelection(caret: edit.caret, in: words))
        last = (now, made)
        Task { last = nil }
        // The field takes it itself: it would go on showing its own words, and one Undo brings those back.
        if field.text == now, let start = field.position(from: field.beginningOfDocument, offset: edit.cut.lowerBound),
            let end = field.position(from: start, offset: edit.cut.count),
            let range = field.textRange(from: start, to: end)
        {
            puts = true
            defer { puts = false }
            field.replace(range, withText: edit.words)
            field.selectedRange = NSRange(location: edit.caret, length: 0)
        }
        return made
    }
    /// It is put into the field just now, which tells of it as of any other letter.
    private static var puts = false
    private static var last: (now: String, made: (words: String, caret: TextSelection))?
}
