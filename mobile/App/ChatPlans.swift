import MoonshipBridge
import SwiftUI

/// What a chat knows of the cards that notes on its plans wait for, where the
/// conversation does not hold them or they ask no more.
struct PlansLooked {
    /// Since when a question is known not to be asked any more.
    var over = [String: ContinuousClock.Instant]()
    /// Those that are not held here, as the chat told them: nil where it has none.
    var cards = [String: ChatItem?]()
    var asked = Set<String>()
    var again: Task<Void, Never>?
}

/// Notes on the lines of a plan that the agent asks to start on. They wait on
/// this phone and go with the answer to it, a yes too. No word of one is lost
/// and none goes twice: a note is sent once the answer that has it counted,
/// whichever device gave it; the others go into the field once the agent asks
/// about their plan no more, and the field says so.
extension ChatFeed {
    /// How long a note whose question went waits for it to be asked anew, or
    /// for its words to be told as said.
    static var planWait = Duration.seconds(QuestionBook.linger)

    static var tooMuch: String {
        String(localized: "That is too much for one message. Shorten a note or choose fewer lines.")
    }

    /// The card that asks about a plan now, by the plan's own id.
    private func asking(plan id: String) -> ChatItem? {
        items.last { $0.kind == "ask" && $0.state == "open" && $0["plan"]?.string == id && ChatAsk.no($0) != nil }
    }

    /// The same while the plan's lines take notes: no answer to it is on its
    /// way. The computer may be out of reach.
    func noted(_ plan: String) -> ChatItem? { asking(plan: plan).flatMap { answering.contains($0.id) ? nil : $0 } }

    // MARK: Writing one

    /// A press on lines of a plan. Of more than a note takes, the first.
    func note(on lines: ClosedRange<Int>, of plan: ChatItem) {
        let first = lines.lowerBound
        let lines = lines.count > PlanNote.mostLines ? first...first : lines
        guard let ask = noted(plan.id),
            let note = writing.plans.note(on: lines, of: plan.id, saying: plan.text, asked: ask.id)
        else { return }
        (noting, sheet) = (note, .note)
    }

    func editNote(_ id: UUID) {
        guard let note = writing.plans.editing(id), noted(note.plan) != nil else { return }
        (noting, sheet) = (note, .note)
    }

    /// The one that is written waits with the others. False where that is
    /// too much for one message: its words stay where they were typed.
    @discardableResult
    func keepNote() -> Bool {
        guard let noting else { return true }
        guard writing.plans.keep(noting) else { return false }
        closeNote()
        return true
    }

    /// The person puts it away: what was typed is there again for its lines.
    func leaveNote() {
        if let noting { writing.plans.leave(noting) }
        closeNote()
    }

    private func closeNote() {
        noting = nil
        if sheet == .note { sheet = nil }
    }

    /// Deletes it; what is returned brings it back.
    func deleteNote(_ id: UUID) -> () -> Void {
        let writing = writing
        let note = writing.plans.notes.first { $0.id == id }
        writing.plans.delete(id)
        if noting?.id == id { closeNote() }
        return { [weak self] in
            if let note { writing.plans.restore(note) }
            self?.followPlans()
        }
    }

    // MARK: What came of them

    /// What became of the notes whose plan the agent asks about no more.
    /// Nothing is known while the chat is not heard, and a waiting message
    /// that is changed in the field would take their words along.
    func followPlans() {
        guard ready, editing == nil else { return }
        let writing = writing
        var gone = Set<String>()
        var by: String?
        var waits = false
        for (ask, plan) in writing.plans.asked where !answering.contains(ask) {
            let held = items.first { $0.id == ask }
            // One older than what is held here is still told among those asked.
            if held?.state == "open" || held == nil && state?.asks.contains(ask) == true {
                looked.over[ask] = nil
                continue
            }
            let card = markSaid(ask, on: plan)
            // The same plan, asked about by another card: it is written on there.
            if let anew = asking(plan: plan) {
                writing.plans.follow(ask, asked: anew.id)
                if noting?.ask == ask { noting?.ask = anew.id }
                continue
            }
            if noting?.ask == ask { closeNote() }
            writing.plans.end(ask)
            guard writing.plans.asked.contains(where: { $0.ask == ask }) else { continue }
            guard held != nil || looked.cards[ask] != nil else {
                look(for: ask)
                continue
            }
            let answer = card?.state == "answered" ? card?["answer"] : nil
            // Somebody chose, and no words are to come. Else it may be asked
            // anew, or told as said, a moment later.
            if answer?["choice"]?.string == nil {
                let since = looked.over[ask] ?? .now
                looked.over[ask] = since
                if since.duration(to: .now) < Self.planWait {
                    waits = true
                    continue
                }
            }
            gone.insert(ask)
            by = answer?["by"]?.string ?? by
        }
        if !gone.isEmpty { toField(writing.plans.giveUp(gone), by: by) }
        guard waits else { return }
        looked.again?.cancel()
        looked.again = Task { [weak self] in
            try? await Task.sleep(for: Self.planWait)
            if !Task.isCancelled { self?.followPlans() }
        }
    }

    /// Those of a question that were said are sent: its answer took them
    /// along, or a message has them. One before its plan has the same words
    /// for an earlier plan. Its card, where that is known.
    @discardableResult
    private func markSaid(_ ask: String, on plan: String) -> ChatItem? {
        let card = items.first { $0.id == ask } ?? looked.cards[ask].flatMap(\.self)
        let since = items.lastIndex { $0.id == plan } ?? items.startIndex
        let said = items[since...].filter { $0.kind == "user" }.map(\.text)
        for words in [card?["answer"]?["words"]?.string].compactMap(\.self) + said {
            writing.plans.went(with: words, for: ask)
        }
        return card
    }

    /// A card older than what is held here, as the chat has it.
    private func look(for ask: String) {
        guard looked.asked.insert(ask).inserted else { return }
        let chat = hello?.chat
        Task {
            var card: ChatItem??
            do {
                card = .some(try await session.request(["do": "item", "id": ask])["item"].flatMap(ChatItem.init))
            } catch ChatFailure.refused {
                card = .some(nil)
            } catch {}
            guard hello?.chat == chat else { return }
            looked.asked.remove(ask)
            if let card { looked.cards[ask] = .some(card) }
            followPlans()
        }
    }

    private func toField(_ words: String, by: String?) {
        guard ChatAsk.words(words) != nil else { return }
        draft = ChatWriting.joined([draft, words])
        fieldNote = by.map(ChatWriting.answered) ?? QuestionBook.moved
        typed()
    }

    /// The Terminal shows another conversation: what was written on the plans
    /// of this one and did not go, for the field, but for what an answer
    /// takes along now.
    func leavePlans() -> String {
        closeNote()
        let open = writing.plans.asked.filter { !answering.contains($0.ask) }
        for (ask, plan) in open {
            markSaid(ask, on: plan)
            writing.plans.end(ask)
        }
        looked.again?.cancel()
        looked = PlansLooked()
        return writing.plans.giveUp(Set(open.map(\.ask)))
    }
}
