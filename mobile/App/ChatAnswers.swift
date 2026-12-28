import MoonshipBridge
import SwiftUI

/// How the card over the field is answered from here, and which words are for
/// it. Those begun in the empty field under a card are its answer, and no
/// other's. Those begun before it came, put in the field otherwise, or with a
/// file or a quote beside them, are a message of their own that waits; but a
/// question may take files with its answer (`ChatAskMore`).
extension ChatFeed {
    /// The card over the field that words can be for: what asks, or asked
    /// until a moment ago. One whose answer is on its way takes no more, and
    /// one that is folded to a line none: they are a message then.
    var taking: ChatItem? {
        (asked ?? lingering).flatMap { answering.contains($0.id) || foldedAsk == $0.id ? nil : $0 }
    }

    /// Whether the empty field is for the card over it.
    var isForCard: Bool {
        guard let taking, attached.isEmpty || !filesForCard.isEmpty, extras.empty else { return false }
        return ChatAsk.takes(taking, question: given(taking).index) != nil
    }

    /// What an empty field asks for, the longest words first: a message, with what else it takes
    /// here, and while a card takes its words, with an approval's no what to do instead, else an
    /// answer of one's own, or a note to the choice that was made.
    var wanted: [String] {
        guard let taking, isForCard else { return Self.asks(lines: runsLines) }
        if takesNote(taking) {
            return [String(localized: "Add a note to your choice"), String(localized: "Add a note")]
        }
        return ChatAsk.no(taking) != nil
            ? [String(localized: "Or what should it do?")]
            : [String(localized: "Or answer in your own words"), String(localized: "Or write your own")]
    }

    /// The same for a message: all of it first, and less and less where that has no room.
    /// `lines`: a line can be run from here.
    static func asks(lines: Bool, bundle: Bundle = .main) -> [String] {
        let all = String(localized: "Ask anything · @ files · / commands · ! run a line", bundle: bundle)
        let parts = all.components(separatedBy: " · ").dropLast(lines ? 0 : 1)
        return parts.indices.reversed().map { parts[...$0].joined(separator: " · ") }
    }

    /// The field's words go to the card they were written for: as its no, or
    /// as the answer to its question, with the files beside them. False where they are for none.
    func answerWithField() -> Bool {
        guard let card = taking, instead != nil || !filesForCard.isEmpty else { return false }
        if let no = ChatAsk.no(card) {
            guard let words = instead else { return false }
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
            || !(given.files[id] ?? []).isEmpty || !filesForCard.isEmpty
    }

    /// A choice of the question in front, pressed. One alone is the answer in
    /// place of words of one's own: those in the field stay there, or are a note to it where
    /// the card takes one; pressed again there it is taken back. Of several
    /// questions the next comes once it was seen; on the last it waits for
    /// Answer, which sends them all.
    func choose(_ choice: String, of card: ChatItem) {
        Tick.light()
        goingOn?.cancel()
        if questions.ask != card.id { asking(card) }
        let question = front(card), id = question["id"]?.string ?? "", more = ChatAsk.takesMore(card)
        // In place of what one says, it is the end of that.
        if !more { talk.finish() }
        var chosen = questions.draft.chosen[id] ?? []
        if question["many"]?.bool != true {
            // Two taps in a row chose it once.
            let again = more && chosen == [choice] && chose.map { .now - $0 > Self.turning } ?? true
            chosen = again ? [] : [choice]
            if !more { leaveOwn(id) }
        } else if let at = chosen.firstIndex(of: choice) {
            chosen.remove(at: at)
        } else {
            chosen.append(choice)
        }
        questions.draft.chosen[id] = chosen
        questions.draft.skipped.remove(id)
        chose = .now
        // Where one can see what they would look like, each is looked at first.
        let looks = (question["choices"]?.array ?? []).contains { $0["preview"]?.string?.isEmpty == false }
        if question["many"]?.bool != true, !looks, !chosen.isEmpty, !isLast(card) { goOn(after: card) }
    }

    /// Another choice pressed in that time is for the same question, and is
    /// seen as long.
    private func goOn(after card: ChatItem) {
        let stand = stand(card)
        goingOn = Task { [weak self] in
            try? await Task.sleep(for: ChatAsk.seen)
            guard !Task.isCancelled, let self, taking?.id == card.id, self.stand(card) == stand else { return }
            // Whoever talks says more to it, and goes on by themself.
            if talk.isBusy, ChatAsk.takesMore(card) { return }
            finish(card)
        }
    }

    /// The next of its questions that nothing was given for and that was not passed over, after
    /// the one in front and round again; nil where none is left.
    func left(_ card: ChatItem) -> Int? {
        let all = card["questions"]?.array ?? [], given = given(card)
        return all.indices.map { (given.index + $0) % all.count }.dropFirst().first { at in
            let id = all[at]["id"]?.string ?? ""
            return !given.answers(id) && !given.skipped.contains(id)
        }
    }

    /// Whether the answer to the one in front sends all that was given: none of its questions is
    /// left, nor of those that come one card at a time.
    func isLast(_ card: ChatItem) -> Bool {
        (card["questions"]?.array?.count ?? 0) > 1 ? left(card) == nil : ChatAsk.last(card)
    }

    /// To the question before, with its choice or its own words as they were left, or to the one after.
    func back(_ card: ChatItem) { go(to: given(card).index - 1, of: card) }
    func forth(_ card: ChatItem) { go(to: given(card).index + 1, of: card) }

    /// To any of them, as it was left.
    func go(to index: Int, of card: ChatItem) {
        guard questions.ask == card.id, taking?.id == card.id, index != given(card).index,
            (card["questions"]?.array ?? []).indices.contains(index)
        else { return }
        goingOn?.cancel()
        if waitsForTalk(card, then: { [weak self] in self?.go(to: index, of: card) }) { return }
        keepWords(for: card)
        questions.draft.index = index
        showOwn(card)
    }

    /// Folds the question to a line, or opens it as it was left. The agent
    /// hears nothing of it. Words written for it are kept with it, and those
    /// that stand in the field meanwhile are a message.
    func fold(_ card: ChatItem, _ folds: Bool) {
        goingOn?.cancel()
        if !folds {
            foldedAsk = nil
            showOwn(card)
        } else if foldedAsk != card.id {
            if waitsForTalk(card, then: { [weak self] in self?.fold(card, true) }) { return }
            if questions.ask != card.id { asking(card) }
            keepWords(for: card)
            writing.card = nil
            takeAside()
            foldedAsk = card.id
        }
    }

    /// The field's words that are the answer to the question in front are
    /// kept with it, and leave the field.
    private func keepWords(for card: ChatItem) {
        let question = front(card), id = question["id"]?.string ?? "", words = instead
        keepFiles(for: id)
        guard let words,
            question["many"]?.bool == true || ChatAsk.takesMore(card) || (questions.draft.chosen[id] ?? []).isEmpty
        else { return }
        keep(words, for: id)
    }

    private func keep(_ words: String, for question: String) {
        questions.draft.own[question] = ChatWriting.joined([questions.draft.own[question] ?? "", words])
        draft = ""
        typed()
    }

    /// Words of one's own that the question in front holds are a message
    /// again, in the field.
    func takeBack(_ card: ChatItem) {
        guard questions.ask == card.id else { return }
        let id = front(card)["id"]?.string ?? ""
        leaveOwn(id)
        questions.draft.files[id] = nil
        leaveFiles()
        takeAside()
    }

    /// Written after a choice, words are the answer in its place, or a note to it.
    func writtenOverChoice() {
        goingOn?.cancel()
        guard instead != nil, let card = taking, questions.ask == card.id, !ChatAsk.takesMore(card) else { return }
        let question = front(card), id = question["id"]?.string ?? ""
        guard question["many"]?.bool != true, questions.draft.chosen[id]?.isEmpty == false else { return }
        questions.draft.chosen[id] = []
    }

    /// Skip passes over the question in front; Answer keeps its choice, or
    /// what was written in the field for it. Sent from there (`words`), the
    /// words are the answer whatever is chosen. Then the next comes that has none; once
    /// none is left they are all sent. One in sight a moment after it went takes no answer.
    func finish(_ card: ChatItem, skip: Bool = false, words sent: Bool = false) {
        goingOn?.cancel()
        // With nothing chosen or written it is what is said now, or nothing yet.
        let waits = waitsForTalk(card, silent: skip || answers(card)) { [weak self] in
            self?.finish(card, skip: skip, words: sent)
        }
        if waits { return }
        if questions.ask != card.id { asking(card) }
        let next = left(card), question = front(card), id = question["id"]?.string ?? ""
        let many = question["many"]?.bool == true
        guard next != nil || lingering?.id != card.id else {
            refused[card.id] = String(
                localized:
                    "The agent is not asking this right now. Answer once it asks again; what you chose and wrote stays."
            )
            return
        }
        if skip {
            (questions.draft.chosen[id], questions.draft.files[id]) = (nil, nil)
            questions.draft.skipped.insert(id)
            leaveOwn(id)
            leaveFiles()
        } else if ChatAsk.takesMore(card) {
            keepWords(for: card)
        } else if sent || many || (questions.draft.chosen[id] ?? []).isEmpty, let words = instead {
            if !many { questions.draft.chosen[id] = [] }
            keep(words, for: id)
        }
        if let next {
            questions.draft.index = next
            // As it was left, where it was there before.
            showOwn(card)
            return
        }
        let given = questions.draft
        let told = ChatAnswer(card, given, files: writing.answers)
        questions.sent(card.id)
        let writing = writing
        writing.goes = Set(told.files.values.joined().map(\.id))
        Task {
            if await answer(card, told) { return }
            writing.goes = []
            put(questions.unsent(card.id, given, field: draft))
            leaveFiles()
            showOwn(card)
        }
    }

    /// Whether the chat took what was given for all that a card asks.
    private func answer(_ card: ChatItem, _ told: ChatAnswer) async -> Bool {
        guard answering.insert(card.id).inserted else { return true }
        defer { answering.remove(card.id) }
        refused[card.id] = nil
        hasRead()
        do {
            let writing = writing
            var line = told.line(card.id)
            if let files = try await files(of: told) { line["files"] = files }
            try await session.request(session.seen(line))
            writing.answers.removeAll { writing.goes.contains($0.id) }
            writing.goes = []
            takeAside()
            // Answered: nothing of it is carried nor kept. The next question
            // mostly comes before the chat says so.
            if questions.ask == card.id { questions.answered(print: QuestionBook.print(card)) }
            tookIt()
            return true
        } catch ChatFailure.refused(let why) {
            sentOff = nil
            refuse(card.id, why)
        } catch {}
        return false
    }

    /// Words of one's own for the question in front, of a refused answer or
    /// kept from before the app closed, are where they can be read and
    /// changed: in the field, unless something else is written there.
    func showOwn(_ card: ChatItem) {
        let id = front(card)["id"]?.string ?? ""
        guard questions.ask == card.id, taking?.id == card.id, ChatAsk.words(draft) == nil else { return }
        guard showFiles(of: id, card) else { return }
        guard let words = ChatAsk.words(questions.draft.own[id]) else { return }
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
