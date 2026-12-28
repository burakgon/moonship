import Foundation
import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// Notes on the lines of a plan that an agent asks to start on: they go with
/// the answer to it, and no word of one is lost or goes twice.
@MainActor @Suite(.serialized) struct PlanNotesTests {
    private static let plan = """
        # Retries

        A retry waits longer each time.

        - Retry on every error
        - Up to ten tries
        - Log every try, as [the guide](https://example.com/log) says

        ```sh
        cargo test retry
        ```
        """
    private static let text: [String: Any] = ["id": "p1", "kind": "text", "text": plan, "plan": true]

    private func card(_ id: String = "a1", _ more: [String: Any] = [:]) -> [String: Any] {
        [
            "id": id, "of": "allow", "title": "Start on this plan?", "plan": "p1",
            "choices": [
                ["id": "yes", "name": "Yes, Go Ahead", "main": true],
                ["id": "auto", "name": "Yes, and Accept Edits"],
                ["id": "no", "name": "Keep Planning", "no": true],
            ],
        ].merging(more) { $1 }
    }

    /// A chat whose agent asks about the plan.
    private func asked(follows: Bool = false) async throws -> ScriptedChat {
        let talk = try await ScriptedChat(follows: follows)
        try await talk.reach()
        talk.begin(with: [["id": "u1", "kind": "user", "text": "Steady the retries"], Self.text])
        _ = try await talk.ask(card())
        return talk
    }

    private func plan(_ talk: ScriptedChat) throws -> ChatItem {
        try #require(talk.feed.items.first { $0.id == "p1" })
    }

    /// Writes a note on lines of the plan, and keeps it.
    private func note(_ lines: ClosedRange<Int>, _ words: String, in talk: ScriptedChat) throws {
        talk.feed.note(on: lines, of: try plan(talk))
        try #require(talk.feed.noting != nil)
        talk.feed.noting?.text = words
        #expect(talk.feed.keepNote() && talk.feed.noting == nil && talk.feed.sheet == nil)
    }

    private static let both = """
        My notes on your plan. The quoted lines are the plan's.

        1. Line 5
        > - Retry on every error
        Only on 5xx.

        2. Lines 6–7
        > - Up to ten tries
        > - Log every try, as [the guide](https://example.com/log) says
        Five at most.
        """

    private func fates(_ talk: ScriptedChat) -> [String] {
        talk.feed.writing.plans.notes.map { note in
            switch note.fate {
            case .waits: "waits"
            case .sent: "sent"
            case .moved: "moved"
            }
        }
    }

    // MARK: Writing them

    /// A block of the plan opens its lines, one of them chosen goes on to
    /// another, and the note stands under them with its two ways.
    @Test func aBlockOfThePlanTakesANoteOnTheLinesThatAreChosen() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try await talk.appear()
        let add = String(localized: "Add Note")
        try await talk.act(add, on: "Up to ten tries")
        try await talk.until { talk.feed.noting?.span == 6...6 && talk.shows("plan-line-7") }
        // All of the list, and no more than it.
        #expect(talk.shows("plan-line-5") && !talk.shows("plan-line-4") && !talk.shows("plan-line-9"))
        try await talk.press("plan-line-7")
        #expect(talk.feed.noting?.span == 6...7)
        try await talk.press("plan-line-5")
        #expect(talk.feed.noting?.span == 5...5)
        try await talk.press("plan-line-6")
        talk.feed.noting?.text = "Five at most."
        try await talk.press("plan-note-save")
        try await talk.until { !talk.shows("plan-line-5") && talk.shows("plan-note") }
        let kept = try #require(talk.feed.writing.plans.notes.first)
        #expect(kept.span == 5...6 && kept.lines == ["- Retry on every error", "- Up to ten tries"])
        #expect(talk.reads(PlanNoteCard.state(kept)) && talk.reads("Five at most."))
        // It is changed from there.
        try await talk.press("plan-note-edit")
        try await talk.until { talk.feed.noting?.id == kept.id && talk.shows("plan-note-remove") }
        #expect(talk.label("plan-note-save") == String(localized: "Save Note"))
        talk.feed.noting?.text = "Five."
        try await talk.press("plan-note-save")
        try await talk.until { talk.reads("Five.") && !talk.shows("plan-note-remove") }
        // And deleted, with the way back.
        try await talk.press("plan-note-delete")
        try await talk.until { !talk.shows("plan-note") && talk.shows("session-undo") }
        #expect(talk.feed.writing.plans.notes.isEmpty)
        try await talk.press("session-undo")
        try await talk.until { talk.shows("plan-note") }
        #expect(talk.feed.writing.plans.notes.map(\.text) == ["Five."] && !talk.shows("session-undo"))
    }

    /// Its lines take notes while the agent waits for an answer to it that
    /// takes words along, and at no other time.
    @Test func onlyAPlanThatIsAskedAboutTakesNotes() async throws {
        let talk = try await asked()
        defer { talk.end() }
        #expect(talk.feed.noted("p1")?.id == "a1" && talk.feed.noted("p2") == nil)
        talk.holds = ["answer"]
        let going = Task { await talk.feed.answer(try #require(talk.feed.asked), "yes") }
        try await talk.until { talk.feed.answering == ["a1"] }
        #expect(talk.feed.noted("p1") == nil)
        talk.feed.note(on: 5...5, of: try plan(talk))
        #expect(talk.feed.noting == nil && talk.feed.sheet == nil)
        talk.reply(to: "answer")
        _ = try await going.value
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "yes"])
        try await talk.until { talk.feed.asked == nil }
        #expect(talk.feed.noted("p1") == nil)
        // A card with no way to say no takes no words along; and an older
        // program does not say what its card is about.
        let yes: [String: Any] = ["choices": [["id": "yes", "name": "Go", "main": true]]]
        _ = try await talk.ask(card("a2", yes))
        #expect(talk.feed.noted("p1") == nil)
        let old = try await talk.ask(card("a3", ["plan": NSNull()]), over: "a2", now: "gone")
        #expect(talk.feed.noted("p1") == nil && ChatApprovalCard.plan(old))
    }

    /// While something is written in the field, a finger on the plan puts the
    /// keyboard away, as anywhere in the chat, and opens nothing. The next one
    /// is for a note.
    @Test func aPressOnThePlanWhileWritingOnlyPutsTheKeyboardAway() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.goesOn = true
        try await talk.until { talk.terminal.chatKeyboard != nil }
        let view = ChatPlan(item: try plan(talk), terminal: talk.terminal, feed: talk.feed)
        view.press(5...5)
        #expect(talk.feed.noting == nil && talk.feed.sheet == nil)
        try await talk.until { talk.terminal.chatKeyboard == nil }
        view.press(5...5)
        #expect(talk.feed.noting?.span == 5...5)
    }

    /// A card is about a plan by what it names, whatever its choices are
    /// called; one of a command is not.
    @Test func aCardIsAboutThePlanItNames() throws {
        func card(_ more: [String: Any]) throws -> ChatItem {
            let choices = [["id": "y", "name": "Implement"], ["id": "n", "name": "Reject", "no": true]]
            return try #require(
                ChatItem(json: ["id": "a", "kind": "ask", "of": "allow", "choices": choices].merging(more) { $1 }))
        }
        let (plan, command) = (try card(["plan": "p1"]), try card([:]))
        #expect(ChatApprovalCard.plan(plan) && !ChatApprovalCard.plan(command))
    }

    /// Notes that would be too much for one message are not kept, with what
    /// was typed still where it was; and none too large ever goes.
    @Test func aNoteThatIsTooMuchStaysWhereItIsTyped() async throws {
        let talk = try await asked()
        defer { talk.end() }
        let long = String(repeating: "a", count: 9_000)
        try note(5...5, long, in: talk)
        try await talk.appear()
        talk.feed.note(on: 6...6, of: try plan(talk))
        try await talk.until { talk.shows("plan-note-save") }
        talk.feed.noting?.text = long
        try await talk.press("plan-note-save")
        #expect(talk.shows("plan-note-issue") && talk.feed.noting?.text == long)
        #expect(talk.feed.writing.plans.notes.count == 1)
        // The app closes over it: what was typed waits with the other, in
        // sight, and the two do not go together.
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        #expect(fates(talk) == ["waits", "waits"] && talk.feed.noting == nil)
        try await talk.press("ask-deny")
        try await talk.until { talk.feed.refused["a1"] != nil }
        #expect(talk.asked("answer").isEmpty && talk.feed.refused["a1"] == ChatFeed.tooMuch)
        #expect(fates(talk) == ["waits", "waits"] && talk.feed.answering.isEmpty)
    }

    /// Why a note was not taken is said whole, at the largest text too: the
    /// field under it, with a long note in it, gives way.
    @Test func whyANoteIsNotTakenIsReadToTheEnd() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try await talk.appear()
        let window = try #require(talk.field?.window)
        window.traitOverrides.preferredContentSizeCategory = .accessibilityExtraExtraExtraLarge
        talk.feed.note(on: 6...6, of: try plan(talk))
        try await talk.until { talk.shows("plan-note-save") }
        talk.feed.noting?.text = String(repeating: "Say more. ", count: 1_600)
        try await talk.press("plan-note-save")
        try await talk.until { talk.shows("plan-note-issue") }
        let font = UIFont.preferredFont(forTextStyle: .footnote, compatibleWith: window.traitCollection)
        // As wide as its room: its frame is only as wide as its longest line.
        func whole(_ frame: CGRect) -> CGFloat {
            let width = window.bounds.width - 2 * frame.minX
            return (ChatFeed.tooMuch as NSString).boundingRect(
                with: CGSize(width: width, height: .infinity), options: .usesLineFragmentOrigin,
                attributes: [.font: font], context: nil
            ).height
        }
        // The sheet, the keyboard and the field all move meanwhile: it is what comes of that which counts.
        var last = CGRect.zero
        try? await talk.until {
            last = talk.frame("plan-note-issue") ?? .zero
            return last.height > whole(last) - font.lineHeight / 2
        }
        #expect(whole(last) > 2 * font.lineHeight)
        #expect(last.height > whole(last) - font.lineHeight / 2, "\(last.height) of \(whole(last))")
    }

    /// The line it is on stays in sight as the room for the lines gets less:
    /// on a phone on its side the keyboard leaves hardly more than one.
    @Test func theLineOfANoteStaysInSightWithRoomForOne() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.note(on: 7...7, of: try plan(talk))
        try await talk.until { talk.shows("plan-line-7") && talk.shows("plan-note-save") }
        // It has been brought over the keyboard once, as the page opened.
        try await Task.sleep(for: .milliseconds(900))
        let sheet = try #require(talk.sheet?.presentedViewController)
        let window = try #require(sheet.view.window)
        let first = try #require(talk.frame("plan-line-5"))
        let field = try #require(talk.frame("plan-note-field"))
        #expect(field.minY - first.minY > 120, "\(first) \(field)")
        // The field stands higher by what is given up under it, whether there
        // is a keyboard or not.
        sheet.additionalSafeAreaInsets.bottom =
            field.minY - first.minY - 90 + window.bounds.height - field.maxY - window.safeAreaInsets.bottom
        try await talk.until {
            guard let line = talk.frame("plan-line-7"), let field = talk.frame("plan-note-field") else { return false }
            return field.minY < first.minY + 100 && line.minY > first.minY - 10 && line.maxY < field.minY + 1
        }
    }

    // MARK: The answer

    /// The card says how many go, and leads with the no that is for them;
    /// they go with it, and what stands in the field after them.
    @Test func theCardLeadsWithTheNotesAndTheyGoWithItsNo() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try await talk.appear()
        try await talk.until { talk.shows("ask-deny") }
        #expect(!talk.shows("ask-notes") && talk.label("ask-deny") == ChatWords.local("Keep Planning"))
        try note(6...7, "Five at most.", in: talk)
        try await talk.until { talk.shows("ask-notes") }
        #expect(talk.label("ask-deny") == String(localized: "Keep Planning with 1 Note"))
        try note(5...5, "  Only on 5xx.\n", in: talk)
        try await talk.until { talk.label("ask-deny") == String(localized: "Keep Planning with \(2) Notes") }
        #expect(talk.label("ask-allow") == ChatWords.local("Yes, Go Ahead"))
        talk.feed.write("And keep the names.")
        try await talk.press("ask-deny")
        try await talk.until { talk.feed.asked == nil && !talk.feed.answering.contains("a1") }
        let answer = try #require(talk.asked("answer").first)
        #expect(answer["choice"] as? String == "no" && answer["ask"] as? String == "a1")
        #expect(answer["words"] as? String == Self.both + "\n\nAnd keep the names.")
        #expect(fates(talk) == ["sent", "sent"] && talk.feed.draft.isEmpty && talk.feed.fieldNote == nil)
        let first = try #require(talk.feed.writing.plans.notes.first)
        try await talk.until { talk.reads(PlanNoteCard.state(first)) }
        #expect(talk.asked("answer").count == 1 && !talk.shows("plan-note-edit"))
    }

    /// Whatever is answered, they go along: a yes, another choice, and the
    /// words that the field's send gives.
    @Test(arguments: ["yes", "auto", "field"]) func theNotesGoWithEveryAnswer(_ way: String) async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        try note(6...7, "Five at most.", in: talk)
        if way == "field" {
            talk.feed.write("Go on.")
            #expect(talk.feed.answerWithField())
        } else {
            await talk.feed.answer(try #require(talk.feed.asked), way)
        }
        try await talk.until { talk.feed.asked == nil && talk.feed.answering.isEmpty }
        let answer = try #require(talk.asked("answer").first)
        #expect(answer["words"] as? String == Self.both + (way == "field" ? "\n\nGo on." : ""))
        #expect(answer["choice"] as? String == (way == "field" ? "no" : way))
        #expect(fates(talk) == ["sent", "sent"] && talk.feed.draft.isEmpty)
    }

    /// An answer that was not taken leaves them on their lines, and the
    /// field as it was; the next one takes them.
    @Test func anAnswerThatWasNotTakenLeavesTheNotesWaiting() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        talk.feed.write("Go on.")
        talk.refuses["answer"] = "There is an unsent answer in the Terminal."
        #expect(talk.feed.answerWithField())
        try await talk.until { talk.feed.refused["a1"] != nil }
        #expect(fates(talk) == ["waits"] && talk.feed.draft == "Go on." && talk.feed.noted("p1") != nil)
        talk.refuses = [:]
        #expect(talk.feed.answerWithField())
        try await talk.until { talk.feed.asked == nil }
        #expect(fates(talk) == ["sent"] && talk.feed.draft.isEmpty)
    }

    /// They are written while the computer is away, and kept with the chat:
    /// the app closed over them, one still being typed, and they are there.
    @Test func notesAreWrittenWhileTheComputerIsAwayAndKept() async throws {
        let talk = try await asked()
        defer { talk.end() }
        talk.lose()
        try note(5...5, "Only on 5xx.", in: talk)
        talk.feed.note(on: 6...7, of: try plan(talk))
        talk.feed.noting?.text = "Five at most."
        talk.startAnew()
        try await talk.reach()
        try await talk.until { talk.feed.asked != nil }
        #expect(talk.feed.writing.plans.waiting(on: "p1").map(\.text) == ["Only on 5xx.", "Five at most."])
        await talk.feed.answer(try #require(talk.feed.asked), "no")
        #expect(talk.asked("answer").first?["words"] as? String == Self.both)
        // The answer counted, and the app was closed before it heard so.
        #expect(fates(talk) == ["sent", "sent"])
    }

    // MARK: What came of them

    /// Somebody else answered: what the answer does not have goes into the
    /// field, once, after what stands there, and the field says who.
    @Test func notesOnAPlanAnsweredElsewhereGoIntoTheField() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(6...7, "Five at most.", in: talk)
        try note(5...5, "Only on 5xx.", in: talk)
        talk.feed.write("Go on.")
        // One of the two was in it: it came from here, before the app closed.
        let first = try #require(talk.feed.writing.plans.notes.last)
        let words = try #require(PlanNote.message([first]))
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "no", "words": words])
        try await talk.until { talk.feed.fieldNote != nil }
        let left =
            "Lines 6–7\n> - Up to ten tries\n> - Log every try, as [the guide](https://example.com/log) says\nFive at most."
        #expect(talk.feed.draft == "Go on.\n\n" + left && fates(talk) == ["moved", "sent"])
        #expect(talk.feed.fieldNote == ChatWriting.answered("MacBook"))
        #expect(
            ChatWriting.note(ChatWriting.answered("MacBook"))
                == "\("MacBook") answered it already. What you wrote for it is in the field.")
        // They are a message now, and never for the next card.
        _ = try await talk.ask(card("a2"))
        #expect(talk.feed.instead == nil && talk.feed.draft == "Go on.\n\n" + left && fates(talk) == ["moved", "sent"])
    }

    /// The same words were said for an earlier plan with the same lines: those
    /// for this one have not gone, and are in the field.
    @Test func wordsSaidForAnEarlierPlanAreSaidForThisOneToo() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.reach()
        let earlier = try #require(PlanNote(on: 5...5, of: "p0", saying: Self.plan, asked: "a0", text: "Only on 5xx."))
        let words = try #require(PlanNote.message([earlier]))
        talk.begin(with: [
            Self.text.merging(["id": "p0"]) { $1 }, ["id": "u1", "kind": "user", "text": words], Self.text,
        ])
        _ = try await talk.ask(card())
        try note(5...5, "Only on 5xx.", in: talk)
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "yes"])
        try await talk.until { talk.feed.asked == nil }
        #expect(fates(talk) == ["moved"] && talk.feed.draft.hasSuffix("Only on 5xx."))
        // Said after its plan, it has gone.
        _ = try await talk.ask(card("a2"))
        talk.feed.write("")
        try note(5...5, "Only on 5xx.", in: talk)
        _ = try await talk.wait(words)
        talk.next()
        talk.withdraw("a2", as: "answered", ["by": "MacBook", "choice": "yes"])
        try await talk.until { talk.feed.asked == nil }
        #expect(fates(talk) == ["moved", "sent"] && talk.feed.draft.isEmpty)
    }

    /// Withdrawn, the same plan may be asked about again a moment later; if
    /// it is not, the words are in the field. What was being typed on it is
    /// a note by then, and its sheet gone.
    @Test func aPlanThatIsAskedAboutNoMoreLeavesItsNotesInTheField() async throws {
        let wait = ChatFeed.planWait
        ChatFeed.planWait = .milliseconds(400)
        defer { ChatFeed.planWait = wait }
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        talk.feed.note(on: 6...7, of: try plan(talk))
        talk.feed.noting?.text = "Five at"
        // Asked anew in the same breath, it is written on for that card.
        _ = try await talk.ask(card("a2"), over: "a1", now: "gone")
        try await talk.until { talk.feed.noting?.ask == "a2" }
        #expect(talk.feed.sheet == .note && talk.feed.writing.plans.notes.map(\.ask) == ["a2"])
        // And a moment later.
        talk.withdraw("a2")
        try await talk.until { talk.feed.asked == nil }
        #expect(talk.feed.sheet == nil && talk.feed.noting == nil && fates(talk) == ["waits", "waits"])
        _ = try await talk.ask(card("a3"))
        try await Task.sleep(for: .milliseconds(600))
        #expect(fates(talk) == ["waits", "waits"] && talk.feed.draft.isEmpty)
        #expect(Set(talk.feed.writing.plans.notes.map(\.ask)) == ["a3"])
        // It went for good.
        talk.withdraw("a3")
        try await talk.until { talk.feed.fieldNote != nil }
        #expect(talk.feed.draft.hasPrefix("Line 5\n> ") && talk.feed.draft.hasSuffix("says\nFive at"))
        #expect(talk.feed.fieldNote == QuestionBook.moved && fates(talk) == ["moved", "moved"])
    }

    /// The card is older than what the chat tells first: it is asked for,
    /// and what it says decides.
    @Test(arguments: [true, false]) func aCardThatIsNotHeldHereIsAskedFor(_ answered: Bool) async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        let words = try #require(PlanNote.message(talk.feed.writing.plans.notes))
        talk.startAnew()
        talk.withdraw("a1")
        talk.begin(with: [["id": "u9", "kind": "user", "text": "Another day"]])
        if answered {
            let answer: [String: Any] = ["by": "iPhone", "choice": "no", "words": words]
            let item = card("a1", ["kind": "ask", "state": "answered", "answer": answer])
            talk.answers["item"] =
                #""item":"# + String(decoding: try JSONSerialization.data(withJSONObject: item), as: UTF8.self)
        } else {
            talk.refuses["item"] = "There is no such item."
        }
        let wait = ChatFeed.planWait
        ChatFeed.planWait = .milliseconds(50)
        defer { ChatFeed.planWait = wait }
        try await talk.reach()
        try await talk.until { fates(talk) == [answered ? "sent" : "moved"] }
        #expect(talk.asked("item").count == 1 && talk.asked("item").first?["id"] as? String == "a1")
        #expect(talk.feed.draft.isEmpty == answered)
    }

    /// One that is asked still and older than what is held here is not over:
    /// its notes wait on.
    @Test func aCardThatIsAskedStillButNotHeldKeepsItsNotes() async throws {
        let wait = ChatFeed.planWait
        ChatFeed.planWait = .milliseconds(50)
        defer { ChatFeed.planWait = wait }
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        talk.startAnew()
        talk.begin(with: [["id": "u9", "kind": "user", "text": "What else"]])
        try await talk.reach()
        try await talk.until { talk.feed.items.map(\.id) == ["u9"] }
        try await Task.sleep(for: .milliseconds(200))
        #expect(fates(talk) == ["waits"] && talk.feed.draft.isEmpty && talk.asked("item").isEmpty)
    }

    /// A waiting message is changed in the field: the notes' words would go
    /// with it. They wait until that is done.
    @Test func notesKeepOutOfAMessageThatIsBeingChanged() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        let waiting = try await talk.wait("Then the docs")
        talk.feed.change(waiting)
        try await talk.until { talk.feed.editing != nil }
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "yes"])
        try await talk.until { talk.feed.asked == nil }
        #expect(talk.feed.draft == "Then the docs" && fates(talk) == ["waits"])
        talk.feed.putBack()
        try await talk.until { fates(talk) == ["moved"] }
        #expect(talk.feed.draft.hasPrefix("Line 5\n> ") && talk.feed.draft.hasSuffix("Only on 5xx."))
    }

    /// The Terminal goes on with another conversation: what was written for
    /// the plan of the one before stands in that one's field.
    @Test func anotherConversationTakesTheWordsOfTheNotesAlong() async throws {
        let talk = try await asked(follows: true)
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        talk.feed.note(on: 6...6, of: try plan(talk))
        talk.feed.noting?.text = "Five"
        let before = talk.feed.writing
        let other = UUID().uuidString
        defer {
            for name in ["chat-draft-", "chat-untold-"] { UserDefaults.standard.removeObject(forKey: name + other) }
        }
        talk.feed.goOn(with: other)
        #expect(
            talk.feed.draft == "Line 5\n> - Retry on every error\nOnly on 5xx.\n\nLine 6\n> - Up to ten tries\nFive")
        #expect(talk.feed.sheet == nil && talk.feed.noting == nil && talk.feed.writing.plans == PlanBook())
        #expect(before.plans.notes.allSatisfy { $0.fate == .moved } && before.plans.notes.count == 2)
    }

    /// Said with an answer while a waiting message was being changed, and then
    /// another conversation stands there: they are not said in that one again.
    @Test func notesThatWereSaidStayOutOfTheNextConversation() async throws {
        let talk = try await asked(follows: true)
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        let words = PlanNote.message(talk.feed.writing.plans.notes, with: "")
        try note(6...6, "Five at most.", in: talk)
        let waiting = try await talk.wait("Then the docs")
        talk.feed.change(waiting)
        try await talk.until { talk.feed.editing != nil }
        talk.withdraw("a1", as: "answered", ["by": "iPhone", "choice": "yes", "words": try #require(words)])
        try await talk.until { talk.feed.asked == nil }
        #expect(fates(talk) == ["waits", "waits"])
        let before = talk.feed.writing
        let other = UUID().uuidString
        defer {
            for name in ["chat-draft-", "chat-untold-"] { UserDefaults.standard.removeObject(forKey: name + other) }
        }
        talk.feed.goOn(with: other)
        #expect(!talk.feed.draft.contains("Only on 5xx.") && talk.feed.draft.contains("Five at most."))
        guard case .sent? = before.plans.notes.first?.fate, before.plans.notes.last?.fate == .moved else {
            return #expect(Bool(false), "\(before.plans.notes.map(\.fate))")
        }
    }

    /// Deleted, and its question went before that was taken back: its words
    /// are not lost, they are in the field.
    @Test func aNoteIsBroughtBackWhereItsQuestionWent() async throws {
        let talk = try await asked()
        defer { talk.end() }
        try note(5...5, "Only on 5xx.", in: talk)
        let undo = talk.feed.deleteNote(try #require(talk.feed.writing.plans.notes.first).id)
        talk.withdraw("a1", as: "answered", ["by": "MacBook", "choice": "yes"])
        try await talk.until { talk.feed.asked == nil }
        #expect(talk.feed.draft.isEmpty && talk.feed.fieldNote == nil)
        undo()
        #expect(talk.feed.draft.hasSuffix("Only on 5xx.") && fates(talk) == ["moved"])
    }

    /// They count as words nobody has yet, and go with their computer.
    @Test func notesThatWaitAreAskedAboutAndGoWithTheirComputer() async throws {
        let talk = try await asked()
        defer { talk.end() }
        #expect(!talk.terminal.holdsWords)
        // What the person put away is no word that would be lost.
        talk.feed.note(on: 6...6, of: try plan(talk))
        talk.feed.noting?.text = "Five"
        #expect(talk.terminal.holdsWords)
        talk.feed.leaveNote()
        #expect(!talk.terminal.holdsWords)
        try note(5...5, "Only on 5xx.", in: talk)
        #expect(talk.terminal.holdsWords)
        ChatWriting.forget(of: UUID())
        #expect(talk.feed.writing.plans.notes.count == 1)
        ChatWriting.forget(of: talk.host.id)
        #expect(talk.feed.writing.plans == PlanBook() && !talk.terminal.holdsWords)
        #expect(UserDefaults.standard.data(forKey: "chat-plans-" + talk.chat) == nil)
    }

    // MARK: Lines

    /// A note stands under the block its last line is in; a blank line there
    /// belongs to what is over it.
    @Test func aNoteStandsUnderTheBlockItsLastLineIsIn() throws {
        let source = "# A\n\n- one\n\n  more\n- two\n\n> - three\n>\n> four"
        let read = ChatMarkdown.placed(source)
        let starts = PlanLines.starts(read.blocks, read.places)
        #expect(starts == [1, 3, 5, 6, 8, 10])
        func note(_ lines: ClosedRange<Int>) throws -> PlanNote {
            try #require(PlanNote(on: lines, of: "p", saying: source, asked: "a", text: "x"))
        }
        let notes = try [note(4...4), note(3...3), note(3...6), note(8...9)]
        let plan = PlanLines(
            notes: notes, starts: starts, takes: true, press: { _ in }, add: { _ in }, edit: { _ in },
            delete: { _ in })
        #expect(plan.under(3...3).map(\.span) == [3...3, 4...4])
        #expect(plan.under(6...6).map(\.span) == [3...6] && plan.under(8...8).map(\.span) == [8...9])
        #expect(plan.under(5...5).isEmpty && plan.under(1...1).isEmpty)
    }

    /// The ground of the lines with a note begins at one edge, however far in their words stand.
    @Test func theGroundOfLinesWithANoteBeginsAtOneEdge() throws {
        let source = "one\n\n- two\n  - three\n    1. four\n\n> five\n>\n> - six"
        let read = ChatMarkdown.placed(source)
        let notes = try [1, 3, 4, 5, 7, 9].map { line in
            try #require(PlanNote(on: line...line, of: "p", saying: source, asked: "a", text: "x"))
        }
        let plan = PlanLines(
            notes: notes, starts: PlanLines.starts(read.blocks, read.places), takes: false, press: { _ in },
            add: { _ in }, edit: { _ in }, delete: { _ in })
        let view = ChatMarkdownView(blocks: read.blocks, places: read.places).environment(\.planLines, plan)
            .frame(width: 300).padding(40).background(.white).environment(\.colorScheme, .light)
        let picture = try #require(ImageRenderer(content: view).cgImage)
        let (wide, high) = (picture.width, picture.height)
        var pixels = [UInt8](repeating: 0, count: wide * high * 4)
        pixels.withUnsafeMutableBytes { into in
            CGContext(
                data: into.baseAddress, width: wide, height: high, bitsPerComponent: 8, bytesPerRow: wide * 4,
                space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
            )?.draw(picture, in: CGRect(x: 0, y: 0, width: wide, height: high))
        }
        // The first pixel of each ground: as light as the page, and blue.
        var (edges, within) = ([Int](), false)
        for row in 0..<high {
            let first = (0..<wide).first { column in
                let pixel = (row * wide + column) * 4
                return pixels[pixel + 2] > 250 && pixels[pixel] < 240
            }
            if let first { edges = within ? edges.dropLast() + [min(edges.last ?? first, first)] : edges + [first] }
            within = first != nil
        }
        #expect(edges == Array(repeating: 32, count: 6), "\(edges)")
    }

    @Test func theLinesToChooseFromAreThoseOfTheWholeBlock() {
        let places = ChatMarkdown.placed(Self.plan).places
        #expect(PlanNoteSheet.around(6...6, in: places) == 5...7 && PlanNoteSheet.around(1...1, in: places) == 1...1)
        #expect(PlanNoteSheet.around(7...9, in: places) == 5...11)
        #expect(PlanNoteSheet.chosen(5, after: 7...7) == 5...7 && PlanNoteSheet.chosen(9, after: 7...7) == 7...9)
        #expect(PlanNoteSheet.chosen(6, after: 5...7) == 6...6 && PlanNoteSheet.chosen(6, after: 6...6) == 6...6)
    }
}
