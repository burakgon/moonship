import MoonshipBridge
import SwiftUI

/// Talking into the field of a chat. Cards come and go over it while the last words are still on their
/// way: what is said is for the card one began to talk under, and what one presses meanwhile waits for
/// those words, and is done only where what it was pressed on is still there.
extension ChatFeed: SpokenInto {
    var spoken: SpokenField {
        get { SpokenField(draft, caret, in: draft) }
        set { says(newValue, for: card) }
    }

    /// The card that the empty field is for.
    var card: String? { taking.flatMap { ChatAsk.takes($0, question: given($0).index) } }

    func says(_ field: SpokenField, for card: String?) {
        let isLine = writing.isLine
        write(field.text, under: card)
        // What is said is never a line to run, but where its person typed the "!" of one.
        if !isLine { writing.isLine = false }
        caret = field.marked
        // Chosen while one talks, a choice is the last word on its question.
        if chose.map({ $0 > talk.since }) != true { writtenOverChoice() }
    }

    /// Send, once all that is being said stands in the field. Where that was for a card that went
    /// meanwhile it stays there: nobody meant it as a message.
    func sendSaid(_ send: @escaping @MainActor () -> Void) {
        let meant = ChatAsk.words(draft) == nil ? talk.card : writing.card
        let front = card
        pressed = nil
        talk.finish { [weak self] in
            guard let self else { return }
            if let front, meant == front, card != front {
                fieldNote = QuestionBook.moved
                return
            }
            send()
        }
    }

    /// Whether what was pressed on `card` waits for what is still being said for it. It is done then
    /// where the same question is still in front; `silent`: also where nothing was said.
    func waitsForTalk(_ card: ChatItem, silent: Bool = true, then act: @escaping @MainActor () -> Void) -> Bool {
        guard talk.isBusy else { return false }
        let stand = stand(card)
        talk.finish(silent: silent) { [weak self] in
            guard let self, taking?.id == card.id, self.stand(card) == stand else { return }
            act()
        }
        // Where nobody heard yet it is done already.
        pressed = talk.isBusy ? stand : nil
        return true
    }

    /// It is shown as pressed until then.
    func isPressed(_ card: ChatItem) -> Bool { talk.sends && pressed == stand(card) }
}
