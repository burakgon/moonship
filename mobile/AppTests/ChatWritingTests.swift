import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What is written in a chat's field is the conversation's: none of it is
/// lost, whoever wrote it, and whether or not the chat is in sight.
@MainActor @Suite(.serialized) struct ChatWritingTests {
    // MARK: Kept with the conversation

    @Test func whatIsPutInItsFieldOutOfSightStandsThereOnceTheChatAppears() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Half a thought")
        try await talk.leave()
        // As a path from Files, or a review's notes.
        talk.feed.draft += "\n\n@lib/ring.ml "
        talk.feed.typed()
        try await talk.appear()
        #expect(talk.feed.draft == "Half a thought\n\n@lib/ring.ml ")
        #expect(talk.field?.text == "Half a thought\n\n@lib/ring.ml ")
        #expect(talk.kept == "Half a thought\n\n@lib/ring.ml ")
    }

    @Test func aReviewsNotesAreTakenOnceTheyStandInTheChatsKeptWords() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Half a thought")
        try await talk.leave()
        var stood: String?
        let given = await talk.host.hand("Line 4: rename it.", to: talk.terminal) { stood = talk.kept }
        #expect(given && stood == "Half a thought\n\nLine 4: rename it.")
        try await talk.appear()
        #expect(talk.feed.draft == "Half a thought\n\nLine 4: rename it.")
    }

    @Test func aMessageRefusedAfterOneLeftTheChatIsInItsFieldAgain() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.refuses["send"] = "It works on something else."
        talk.feed.send("Draw the ring", after: false, chat: talk.chat)
        try await talk.leave()
        try await talk.until { talk.feed.problemWithSend != nil }
        #expect(talk.feed.draft == "Draw the ring" && talk.kept == "Draw the ring")
        try await talk.appear()
        #expect(talk.feed.draft == "Draw the ring")
    }

    @Test func aMessageGoneBackToAfterOneLeftTheChatIsInItsField() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.answers["rewind"] = #""text":"Draw the ring""#
        let item = try #require(
            ChatItem(json: ["id": "u1", "kind": "user", "at": 1, "text": "Draw the ring", "key": "k"]))
        talk.feed.write("Twice")
        try await talk.leave()
        talk.feed.rewind(item, files: false)
        try await talk.until { talk.feed.draft != "Twice" }
        #expect(talk.kept == "Draw the ring\n\nTwice")
        try await talk.appear()
        #expect(talk.feed.draft == "Draw the ring\n\nTwice")
    }

    @Test func whatWasWrittenForAQuestionThatWentIsKeptInTheFieldOutOfSight() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let item = try #require(
            ChatItem(json: [
                "id": "q1", "kind": "ask", "of": "choose", "state": "open", "at": 1,
                "questions": [
                    ["id": "a", "title": "Which one?", "own": true, "choices": [["id": "1", "name": "The first"]]]
                ],
            ]))
        talk.feed.asking(item)
        talk.feed.questions.draft = QuestionDraft(own: ["a": "The one on the left"])
        talk.feed.notAsking(item)
        try await talk.leave()
        try await talk.until { talk.kept == "The one on the left" }
        try await talk.appear()
        #expect(talk.feed.draft == "The one on the left")
    }

    @Test func whatIsWrittenAtTheDeskMeanwhileStandsInTheField() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        try await talk.leave()
        talk.desk("Written at the desk")
        try await talk.until { talk.feed.draft == "Written at the desk" }
        #expect(talk.kept == "Written at the desk")
        try await talk.appear()
        #expect(talk.feed.draft == "Written at the desk")
    }

    @Test func wordsWrittenBeforeAChatIsNamedGoToItAndToNoOther() async throws {
        // A version before kept such words under one key.
        UserDefaults.standard.removeObject(forKey: "chat-draft-")
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.host.layout.chats = [:]
        let other = Terminal(id: 6, host: talk.host)
        talk.host.terminals[6] = other
        talk.feed.write("Written early")
        #expect(other.chatFeed().draft.isEmpty && talk.kept.isEmpty)
        talk.host.layout.chats = [5: talk.chat]
        try await talk.appear()
        #expect(talk.feed.draft == "Written early" && talk.kept == "Written early")
        #expect(UserDefaults.standard.string(forKey: "chat-draft-") == nil)
    }

    /// "/clear" in the Terminal, or another conversation resumed there.
    @Test func whatIsBeingWrittenGoesOnAsItsTerminalShowsAnotherConversation() async throws {
        let talk = try await ScriptedChat(follows: true)
        let next = UUID().uuidString
        defer {
            talk.end()
            UserDefaults.standard.removeObject(forKey: "chat-draft-" + next)
        }
        UserDefaults.standard.set("Kept for the next", forKey: "chat-draft-" + next)
        try await talk.appear()
        talk.feed.write("Half a thought")
        // Not named for a moment: the words are still that one's.
        talk.host.layout.talks = [:]
        talk.feed.write("Half a thought more")
        #expect(talk.kept == "Half a thought more")
        talk.host.layout.talks = [5: next]
        try await talk.until { talk.feed.draft != "Half a thought more" }
        #expect(talk.feed.draft == "Kept for the next\n\nHalf a thought more")
        #expect(
            UserDefaults.standard.string(forKey: "chat-draft-" + next) == "Kept for the next\n\nHalf a thought more")
        #expect(talk.kept.isEmpty)
    }

    /// It would be sent to a conversation it was not written for.
    @Test func aWaitingMessageBeingChangedAsAnotherConversationShowsIsWordsInItsField() async throws {
        let talk = try await ScriptedChat(follows: true)
        let next = UUID().uuidString
        defer {
            talk.end()
            UserDefaults.standard.removeObject(forKey: "chat-draft-" + next)
        }
        try await talk.appear()
        let item = try #require(
            ChatItem(json: ["id": "u1", "kind": "user", "at": 1, "text": "Draw the ring", "key": "k"]))
        talk.feed.write("Half a thought")
        talk.feed.change(item)
        talk.feed.write("Draw the ring in blue")
        talk.host.layout.talks = [5: next]
        try await talk.until { talk.feed.editing == nil }
        #expect(talk.feed.draft == "Draw the ring in blue\n\nHalf a thought" && talk.kept.isEmpty)
    }

    // MARK: Beside the words

    /// Quotes and files a window put in the field are in sight over it, go
    /// with no words at all, and can be taken off.
    @Test func whatAWindowPutBesideTheWordsIsSeenAndGoes() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let file: [String: Any] = ["name": "ring.png", "path": "/shop/ring.png", "type": "image/png"]
        let other: [String: Any] = ["name": "notes.txt", "path": "/shop/notes.txt", "type": "text/plain"]
        talk.desk("", ["quotes": [["from": "src/ring.rs:12-30", "text": "let ring"]], "files": [file, other]])
        try await talk.until { !talk.feed.extras.empty }
        try await talk.press(label: String(localized: "Remove \("notes.txt")"))
        try await talk.press("chat-send")
        try await talk.until { !talk.asked("send").isEmpty }
        let sent = try #require(talk.asked("send").first)
        #expect((sent["text"] as? String)?.contains("let ring") == true)
        #expect((sent["files"] as? [[String: Any]])?.map { $0["name"] as? String } == ["ring.png"])
        #expect(talk.feed.extras.empty)
    }

    @Test func goingBackKeepsWhatStoodBesideTheWordsAndUndoTakesItsOwn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let file: [String: Any] = ["name": "ring.png", "path": "/shop/ring.png"]
        talk.desk(
            "Twice", ["quotes": [["from": "src/ring.rs", "text": "let ring"]], "files": [["path": "/shop/a.txt"]]])
        try await talk.until { talk.feed.draft == "Twice" }
        talk.answers["rewind"] = #""text":"Draw the ring","files":[{"name":"ring.png","path":"/shop/ring.png"}]"#
        let item = try #require(
            ChatItem(json: ["id": "u1", "kind": "user", "at": 1, "text": "Draw the ring", "files": [file]]))
        let before = talk.feed.extras
        talk.feed.rewind(item, files: false)
        try await talk.until { talk.feed.draft != "Twice" }
        #expect(talk.feed.draft == "Draw the ring\n\nTwice" && talk.feed.extras.quotes == before.quotes)
        #expect(talk.feed.extras.files.compactMap { $0["path"]?.string } == ["/shop/ring.png", "/shop/a.txt"])
        talk.feed.undoRewind()
        try await talk.until { talk.feed.draft == "Twice" }
        #expect(talk.feed.extras == before)
    }

    /// The program that follows it is another each time it starts, and the
    /// conversation the same.
    @Test func whatIsWrittenForAQuestionIsKeptThoughWhatFollowsItsConversationStartsAnew() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        try await talk.appear()
        let choices = [["id": "1", "name": "The first"], ["id": "2", "name": "The second"]]
        let asked: [String: Any] = ["id": "a", "title": "Which ones?", "own": true, "many": true, "choices": choices]
        _ = try await talk.ask(["id": "q1", "of": "choose", "questions": [asked]])
        try await talk.press("ask-choice-2")
        #expect(talk.feed.questions.draft.chosen == ["a": ["2"]])
        talk.startAnew()
        try await talk.reach()
        try await talk.appear()
        try await talk.until { talk.feed.questions.ask == "q1" }
        #expect(talk.feed.questions.draft.chosen == ["a": ["2"]])
    }

    /// A followed conversation ended and is shown anew, or its computer
    /// started its Terminals anew: what was chosen for it is still there.
    @Test func whatWasChosenForAMessageOutlivesItsTerminal() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Look at this")
        talk.feed.attached = [Attachment(bytes: Data([1]), name: "a.png")]
        let first = talk.feed
        first.followed = { false }
        first.session.onFailure?(ChatFailure.none)
        talk.host.endTalk(5)
        talk.host.showTalk(5, as: .chat)
        #expect(talk.feed !== first && talk.feed.draft == "Look at this" && talk.feed.attached.map(\.name) == ["a.png"])
        talk.host.clearWorkspace()
        let anew = Terminal(id: 9, host: talk.host)
        talk.host.terminals[9] = anew
        talk.host.layout.talks = [9: talk.chat]
        #expect(anew.chatFeed().draft == "Look at this" && anew.chatFeed().attached.map(\.name) == ["a.png"])
    }

    /// A picker is open meanwhile: what is picked in it goes with the words
    /// it was opened for.
    @Test func whatIsPickedAsItsConversationIsShownAnewGoesWithTheWords() async throws {
        let talk = try await ScriptedChat(follows: true)
        defer { talk.end() }
        try await talk.reach()
        talk.feed.write("Look at this")
        let picked = talk.feed.target()
        weak let first = talk.feed
        first?.followed = { false }
        first?.session.onFailure?(ChatFailure.none)
        talk.host.endTalk(5)
        talk.host.showTalk(5, as: .chat)
        try await talk.until { first == nil }
        picked.add(Attachment(bytes: Data([1]), name: "a.png"))
        #expect(talk.feed.draft == "Look at this" && talk.feed.attached.map(\.name) == ["a.png"])
    }
}
