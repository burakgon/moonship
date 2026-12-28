import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// All that a person wrote for the chats of a computer goes from this device with the computer: the
/// words, what they chose, what they gave to a question or a server's form, and what waited to be sent.
@MainActor @Suite(.serialized) struct ChatGoneTests {
    /// What is kept of a chat, by the names it has.
    private func kept(_ chat: String) -> Set<String> {
        let keys = UserDefaults.standard.dictionaryRepresentation().keys.filter { $0.hasSuffix(chat) }
        return Set(keys.map { String($0.dropLast(chat.count)) })
    }
    private let all: Set<String> = [
        "chat-draft-", "chat-untold-", "chat-answers-", "chat-editing-", "chat-forms-", "chat-pages-", "chat-files-",
        "chat-plans-",
        "chat-outbox-", "questions-", "chat-home-",
    ]

    /// A chat of which something of every kind is kept, that waits for its computer.
    private func written() async throws -> ScriptedChat {
        let talk = try await ScriptedChat()
        talk.begin(with: [["id": "u1", "kind": "user", "text": "Begin."]])
        try await talk.appear()
        talk.lose()
        let feed = talk.feed
        let writing = talk.feed.writing
        #expect(writing.chat == talk.chat)
        writing.text = "Mend the parser"
        writing.card = "a1"
        writing.attached = [Moonship.Attachment(bytes: Data([1, 2]), name: "ring.png")]
        writing.editing = ChatEditing(
            id: "m1", moves: true, place: 0, text: "And the notes", files: [], before: "", card: nil, leaves: false)
        writing.outbox = [
            ChatOutbox.Entry(key: UUID().uuidString, text: "And the tests", when: "after", home: talk.host.id)
        ]
        let note = try #require(PlanNote(on: 1...1, of: "p", saying: "# A", asked: "a", text: "Only this."))
        let keeps = writing.plans.keep(note)
        #expect(keeps)
        let form = try #require(
            ChatItem(json: [
                "id": "f1", "kind": "ask", "of": "form", "fields": [["id": "key", "type": "text", "value": "s3cret"]],
            ])
            .flatMap(ChatForm.init))
        writing.forms = [form.print: ChatFormFill(form)]
        writing.pages = ["f2"]
        feed.questions.draft.own = ["a": "Of wood"]
        #expect(kept(talk.chat) == all)
        return talk
    }

    @Test func nothingOfItsChatsIsKeptOnceAComputerIsRemoved() async throws {
        let talk = try await written()
        defer { talk.end() }
        let feed = talk.feed
        let chat = talk.chat
        // Another one that goes takes nothing of it along.
        ChatWriting.forget(of: UUID())
        ChatWriting.forget(of: UUID(), chats: [chat], alone: true)
        #expect(kept(chat) == all)
        // What goes is said before.
        let said = String(localized: "Notes and messages you wrote there and did not send go too.")
        #expect(talk.fleet.parting(with: talk.host).last == said)
        talk.fleet.remove(talk.host)
        #expect(kept(chat).isEmpty && feed.draft.isEmpty && feed.attached.isEmpty && feed.outbox.isEmpty)
        #expect(ChatOutbox.waiting(on: talk.host.id).isEmpty)
        // What still shows it brings nothing of it back.
        feed.write("More")
        feed.questionsEnd()
        feed.questions.draft.own = ["b": "Of tin"]
        let form = try #require(ChatItem(json: ["id": "f", "kind": "ask", "of": "form"]).flatMap(ChatForm.init))
        feed.writing.forms = ["x": ChatFormFill(form)]
        #expect(kept(chat).isEmpty)
        #expect(ChatWriting.of(chat).text.isEmpty)
        ChatWriting.read[chat] = nil
    }

    /// Nobody opened it since the app started.
    @Test func thatIsSoAlsoForAChatThatWasNotOpened() async throws {
        let talk = try await written()
        defer { talk.end() }
        ChatWriting.read[talk.chat] = nil
        ChatWriting.forget(of: talk.host.id)
        #expect(kept(talk.chat).isEmpty)
    }

    /// Words of before 0.52 do not say where their chat is: they go by the Terminal it is in, and with
    /// the last computer.
    @Test func wordsOfBeforeGoByTheirTerminalOrWithTheLastComputer() {
        let (one, two, three) = (UUID().uuidString, UUID().uuidString, UUID().uuidString)
        let (here, there) = (UUID(), UUID())
        for chat in [one, two, three] { UserDefaults.standard.set("Mend it", forKey: "chat-draft-" + chat) }
        ChatWriting.of(three).home = there
        #expect(kept(three) == ["chat-draft-", "chat-home-"])
        ChatWriting.forget(of: here)
        #expect([one, two, three].allSatisfy { kept($0).contains("chat-draft-") })
        #expect(
            !ChatWriting.holds(of: here) && ChatWriting.holds(of: here, chats: [one]) && ChatWriting.holds(of: there))
        ChatWriting.forget(of: here, chats: [one, three])
        #expect(kept(one).isEmpty && !kept(two).isEmpty && !kept(three).isEmpty)
        ChatWriting.forget(of: here, alone: true)
        #expect(kept(two).isEmpty && !kept(three).isEmpty)
        // Sent, and its computer knows that the field is empty: there is nothing to say of it any more, as
        // the app opens next.
        ChatWriting.of(three).text = ""
        ChatWriting.of(three).agreed = ChatShared()
        ChatWriting.sweep()
        #expect(kept(three).isEmpty)
        ChatWriting.read[three] = nil
    }
}
