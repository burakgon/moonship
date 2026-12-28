import SwiftUI
import UIKit

/// What a field makes of what is typed into it by hand.
@MainActor enum FieldTyping {
    /// What a Return makes of the words, in a list or in a block of code, and where one writes on then; nil
    /// where it is a line as any other. The field knows where its caret is before its page does.
    static func goesOn(from before: String, to now: String) -> (words: String, caret: TextSelection)? {
        guard let field = UIResponder.first as? UITextView, field.markedTextRange == nil,
            let edit = FieldLists.written(from: before, to: now, caret: field.selectedRange.location)
        else { return nil }
        let words = edit.applied(to: now)
        return (words, TextSelection(caret: edit.caret, in: words))
    }
}
