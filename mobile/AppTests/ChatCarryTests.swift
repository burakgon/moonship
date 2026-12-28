import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// All of a chat goes on under another account, or on another computer.
@MainActor @Suite(.serialized) struct ChatCarryTests {
    private func carrying(_ told: [String: Any]) throws -> ChatCarrying {
        try #require(ChatCarrying(ChatValue(["to": "studio", "of": "computer"].merging(told) { $1 })))
    }

    @Test func eachStandHasItsWaysOn() throws {
        let sends = try carrying(["at": "sends", "part": 0.409])
        #expect(sends.words(agent: "x") == String(localized: "On its way to \("studio"): \(40)%"))
        #expect(sends.does == [.stay])
        // All of it is there: nothing can be taken back.
        #expect(try carrying(["at": "opens"]).does.isEmpty)
        #expect(try carrying(["at": "sends", "failed": "It is full."]).does == [.stay, .again])
        let asked = try carrying(["at": "asked", "why": "this needs a Mac."])
        #expect(asked.does == [.notNow, .choose])
        #expect(
            asked.words(agent: "Claude Code")
                == String(localized: "\("Claude Code") asks to continue on \("studio"): \("this needs a Mac")."))
        #expect(ChatCarrying(nil) == nil && ChatCarried(ChatValue(["to": "studio"])) == nil)
    }

    @Test func filesWithKeysStayUnlessTheyAreTicked() throws {
        let place = ChatCarryPlace(
            asks: UUID(), from: "", to: "studio", title: "studio", installation: Data([1]), online: true)
        func look(_ files: String) throws -> CarryLook {
            try JSONDecoder().decode(
                CarryLook.self,
                from: Data(
                    #"{"version":1,"size":81234567,"behind":["npm run dev"],"code":{"name":"orbit","branch":"login","commits":2,"changed":1,"private":[\#(files)]},"place":{"how":"in","folder":"~/orbit"}}"#
                        .utf8))
        }
        let one = try look(#"{"path":".env","size":312}"#)
        #expect(ChatCarryWords.tick(one, stopped: true) == String(localized: "Send \(".env") along"))
        #expect(ChatCarryWords.tick(try look(""), stopped: true) == ChatCarryWords.go)
        #expect(ChatCarryWords.tick(try look(""), stopped: false) == nil)
        let lines = ChatCarryWords.computer(place, one, reading: nil, tokens: 241_000, works: false)
        #expect(lines.contains(String(localized: "About \(81) MB are sent.")))
        #expect(lines.contains(String(localized: "What runs in the background stays here: \("npm run dev").")))
        #expect(lines.last?.contains(".env") == true)
        // One that cannot go says why, and nothing else.
        let not = CarryLook.cannot("It is full.")
        #expect(ChatCarryWords.computer(place, not, reading: nil, tokens: 1, works: false).count == 1)
        // The order names no file that was not ticked.
        #expect(place.order(of: 7).private == nil && place.order(of: 7).go == nil)
        #expect(CarryOrder.key.count == 32)
    }

    @Test func whatIsSentInTheOneThatWentIsAskedAboutOnce() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let feed = talk.feed
        #expect(!feed.asksWhere(after: false))
        let went: [String: Any] = ["to": "Work", "of": "account", "session": "s2", "at": 7]
        talk.plan(["carried": went])
        try await talk.until { talk.shows("chat-carry-line") }
        #expect(talk.label("chat-carry-line")?.hasPrefix(String(localized: "Goes on as \("Work").")) == true)
        #expect(feed.asksWhere(after: true) && feed.onward.sends == true)
        // Said yes to, it is asked no more; gone again, it is.
        (feed.onward.sends, feed.onward.here) = (nil, 7)
        #expect(!feed.asksWhere(after: false))
        talk.plan(["carried": went.merging(["at": 9]) { $1 }])
        try await talk.until { feed.carried?.at == 9 }
        #expect(feed.asksWhere(after: false))
    }

    @Test func keepingItHereIsAskedOfTheChat() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.plan(["carry": ["to": "studio", "of": "computer", "at": "waits"]])
        try await talk.until { talk.shows("carry-does-stay") }
        #expect(talk.feed.isLeaving)
        try await talk.press("carry-does-stay")
        try await talk.until { !talk.asked("carry").isEmpty }
        #expect(talk.asked("carry").first?["stay"] as? Bool == true)
    }
}
