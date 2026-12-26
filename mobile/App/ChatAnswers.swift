import MoonshipBridge
import SwiftUI

/// How the card over the field is answered from here, and which words are for
/// it. Those begun in the empty field under a card are its answer, and no
/// other's. Those begun before it came, put in the field otherwise, or with a
/// file or a quote beside them, are a message of their own that waits.
extension ChatFeed {
    /// The card over the field that words can be for: what asks, or asked
    /// until a moment ago. One whose answer is on its way takes no more.
    var taking: ChatItem? { (asked ?? lingering).flatMap { answering.contains($0.id) ? nil : $0 } }

    /// What an empty field asks for, the longest words first: a message, and
    /// while a card takes its words, with an approval's no what to do
    /// instead, else an answer of one's own.
    var wanted: [String] {
        guard let taking, ChatAsk.takes(taking, question: given(taking).index) != nil, attached.isEmpty, extras.empty
        else { return [String(localized: "chat.field", defaultValue: "Message")] }
        return ChatAsk.no(taking) != nil
            ? [String(localized: "Or what should it do?")]
            : [String(localized: "Or answer in your own words"), String(localized: "Or write your own")]
    }

    /// The field's words go to the card they were written for: as its no, or
    /// as the answer to its question. False where they are for none.
    func answerWithField() -> Bool {
        guard let words = instead, let card = taking else { return false }
        if let no = ChatAsk.no(card) {
            Task { await answer(card, no, words: words) }
        } else {
            finish(card, words: true)
        }
        return true
    }

    // MARK: A question

    /// What was chosen and written for a question's card.
    func given(_ card: ChatItem) -> QuestionDraft {
        guard questions.ask == card.id else { return QuestionDraft() }
        var given = questions.draft
        given.index = min(max(given.index, 0), max((card["questions"]?.array ?? []).count - 1, 0))
        return given
    }

    /// The one of its questions in front.
    func front(_ card: ChatItem) -> ChatValue {
        let all = card["questions"]?.array ?? [], at = given(card).index
        return all.indices.contains(at) ? all[at] : .object([:])
    }

    /// What of a card is in front, as `stood` names it: each of its
    /// questions comes in the place of the one before.
    func stand(_ card: ChatItem) -> String { "\(card.id)/\(given(card).index)" }

    /// Whether Answer has something to give for the question in front.
    func answers(_ card: ChatItem) -> Bool {
        let given = given(card), id = front(card)["id"]?.string ?? ""
        return !(given.chosen[id] ?? []).isEmpty || ChatAsk.words(given.own[id]) != nil || instead != nil
    }

    /// A choice of the question in front, pressed. One alone is the answer in
    /// place of words of one's own: those in the field stay there.
    func choose(_ choice: String, of card: ChatItem) {
        if questions.ask != card.id { asking(card) }
        let question = front(card), id = question["id"]?.string ?? ""
        var chosen = questions.draft.chosen[id] ?? []
        if question["many"]?.bool != true {
            chosen = [choice]
            leaveOwn(id)
        } else if let at = chosen.firstIndex(of: choice) {
            chosen.remove(at: at)
        } else {
            chosen.append(choice)
        }
        questions.draft.chosen[id] = chosen
    }

    /// Written after a choice, words are the answer in its place.
    func writtenOverChoice() {
        guard instead != nil, let card = taking, questions.ask == card.id else { return }
        let question = front(card), id = question["id"]?.string ?? ""
        guard question["many"]?.bool != true, questions.draft.chosen[id]?.isEmpty == false else { return }
        questions.draft.chosen[id] = []
    }

    /// Skip passes over the question in front; Answer keeps its choice, or
    /// what was written in the field for it. Sent from there (`words`), the
    /// words are the answer whatever is chosen. The last sends them all, as
    /// Android does; one in sight a moment after it went takes no answer.
    func finish(_ card: ChatItem, skip: Bool = false, words sent: Bool = false) {
        if questions.ask != card.id { asking(card) }
        let all = card["questions"]?.array ?? [], next = given(card).index + 1
        let question = front(card), id = question["id"]?.string ?? "", many = question["many"]?.bool == true
        guard next < all.count || lingering?.id != card.id else {
            refused[card.id] = String(
                localized:
                    "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays."
            )
            return
        }
        if skip {
            questions.draft.chosen[id] = nil
            leaveOwn(id)
        } else if sent || many || (questions.draft.chosen[id] ?? []).isEmpty, let words = instead {
            questions.draft.own[id] = words
            if !many { questions.draft.chosen[id] = [] }
            draft = ""
            typed()
        }
        if next < all.count {
            questions.draft.index = next
            return
        }
        var answers = [String: [String]]()
        for question in all {
            guard let id = question["id"]?.string else { continue }
            var given = questions.draft.chosen[id] ?? []
            if let words = ChatAsk.words(questions.draft.own[id]) { given.append(words) }
            answers[id] = given
        }
        let given = questions.draft
        questions.sent(card.id)
        Task {
            if await answer(card, answers) { return }
            put(questions.unsent(card.id, given, field: draft))
            showOwn(card)
        }
    }

    /// Whether the chat took what was given for all that a card asks.
    private func answer(_ card: ChatItem, _ answers: [String: [String]]) async -> Bool {
        guard answering.insert(card.id).inserted else { return true }
        defer { answering.remove(card.id) }
        refused[card.id] = nil
        hasRead()
        do {
            try await session.request(["do": "answer", "ask": card.id, "answers": answers])
            // Answered: nothing of it is carried nor kept. The next question
            // mostly comes before the chat says so.
            if questions.ask == card.id { questions.answered(print: QuestionBook.print(card)) }
            return true
        } catch ChatFailure.refused(let why) {
            refuse(card.id, why)
        } catch {}
        return false
    }

    /// Words of one's own for the question in front, of a refused answer or
    /// kept from before the app closed, are where they can be read and
    /// changed: in the field, unless something else is written there.
    func showOwn(_ card: ChatItem) {
        let id = front(card)["id"]?.string ?? ""
        guard questions.ask == card.id, taking?.id == card.id, ChatAsk.words(draft) == nil,
            let words = ChatAsk.words(questions.draft.own[id])
        else { return }
        questions.draft.own[id] = nil
        write(words)
    }

    /// Those that are no answer any more: after what stands in the field, a
    /// message of their own.
    private func leaveOwn(_ question: String) {
        guard let words = ChatAsk.words(questions.draft.own.removeValue(forKey: question)) else { return }
        draft = ChatWriting.joined([draft, words])
        typed()
    }
}
