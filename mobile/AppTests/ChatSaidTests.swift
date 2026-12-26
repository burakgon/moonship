import Foundation
import MoonshipBridge
import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// What was said in a chat, when, and what is quoted of it.
@MainActor @Suite(.serialized) struct ChatSaidTests {
    private func item(_ json: [String: Any]) -> ChatItem { ChatItem(json: json)! }

    @Test func whenItWasSaidIsToldByTheDay() throws {
        let zone = try #require(TimeZone(identifier: "Europe/Istanbul"))
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init))
        let english = try #require(Bundle(path: Bundle.main.bundlePath))
        let now = Date(timeIntervalSince1970: 1_798_286_400)  // 26 Dec 2026 15:00 there.
        func said(_ hours: Double, _ bundle: Bundle, ahead: Double = 0) -> String? {
            ChatTime.said((now.timeIntervalSince1970 - hours * 3600) * 1000, ahead: ahead, now: now, zone: zone, bundle: bundle)
        }
        #expect(said(1, turkish) == "14:00" && said(16, turkish) == "Dün 23:00")
        #expect(said(24 * 6 + 1, turkish) == "20 Ara 14:00" && said(24 * 400, turkish) == "21 Kas 2025")
        // By the computer's clock, which is an hour ahead here.
        #expect(said(1, turkish, ahead: 3_600_000) == "13:00")
        #expect(ChatTime.said(3, bundle: english) == nil && ChatTime.said(nil) == nil)
    }

    @Test func aMessageWasSaidAsItsTurnBegan() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let began = 1_798_290_000_000.0
        talk.begin(with: [
            ["id": "a", "kind": "user", "text": "One", "state": "sent"], ["id": "b", "kind": "user", "text": "Two", "state": "sent"],
            ["id": "t", "kind": "turn", "began": began, "ms": 60_000, "end": "done"],
            ["id": "c", "kind": "user", "turn": "t", "text": "Into it", "state": "sent"],
            ["id": "x", "kind": "text", "turn": "t", "text": "Done."],
            ["id": "d", "kind": "user", "text": "Then this", "state": "sending"],
        ])
        try await talk.appear()
        let feed = talk.feed
        try await talk.until { feed.items.count == 6 }
        #expect(feed.items.map { feed.said($0) } == [began, began, nil, nil, nil, nil])
        #expect(feed.items.first { $0.kind == "turn" }?.ended == began + 60_000)
    }

    @Test func whatIsQuotedGoesWithTheNextMessageAndIsOneLineOverItsWords() async throws {
        let talk = try await ScriptedChat(agent: ("claude", "Claude Code"))
        defer { talk.end() }
        talk.begin(with: [["id": "x", "kind": "text", "text": "One.\n\n**Two**\nThree\nFour\nFive"]])
        try await talk.appear()
        let feed = talk.feed
        try await talk.until { feed.items.count == 1 }
        feed.reply(to: feed.items[0])
        #expect(feed.extras.quotes == [.object(["from": .string("Claude Code"), "text": .string("One.\n**Two**\nThree\nFour\n…")])])
        #expect(feed.goesOn || talk.shows("chat-field"))
        // What is sent is taken apart again as it is shown.
        let sent = item(["id": "u", "kind": "user", "text": feed.extras.quoted("Why?")])
        #expect(sent.ownWords == "Why?" && sent.quoted?.quotes.first?.line == "One.")
        #expect(ChatQuote.names(sent.quoted?.quotes ?? []) == "Claude Code")
        #expect(ChatPiece.of(.user(sent)).map(\.words) == ["Why?"])
    }

    @Test func aLongMessageOfOnesOwnStandsFolded() async throws {
        #expect(!ChatOwnWords.isLong("one line\n" + String(repeating: "x\n", count: 10), in: 280, size: 17))
        #expect(ChatOwnWords.isLong(String(repeating: "x\n", count: 13), in: 280, size: 17))
        let words = String(repeating: "words that go on ", count: 30)
        #expect(ChatOwnWords.isLong(words, in: 280, size: 17) && !ChatOwnWords.isLong(words, in: 540, size: 17))
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u", "kind": "user", "text": (1...40).map { "line \($0)" }.joined(separator: "\n"), "state": "sent"]
        ])
        try await talk.appear()
        try await talk.until { talk.shows("chat-said-whole") }
        let folded = try #require(talk.frame("chat-said-whole"))
        try await talk.press("chat-said-whole")
        try await talk.until { (talk.frame("chat-said-whole")?.minY ?? 0) != folded.minY || !talk.shows("chat-said-whole") }
        #expect(talk.feed.opened.contains("whole-u"))
    }

    /// A line of code that is longer than the column goes on further in, and what is marked goes by that.
    @Test func aLongLineOfCodeGoesOnFurtherIn() async throws {
        let code = "let one = first(second, third, fourth, fifth, sixth)\nx"
        let marks = ChatMarks()
        let block = ChatCode(lang: "rust", text: code, path: [0]).frame(width: 260)
            .environment(\.chatMarks, .together(marks)).environment(\.chatRow, "a")
        let scene = try #require(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(rootView: block)
        window.isHidden = false
        defer { window.isHidden = true }
        marks.read(true)
        for _ in 0..<100 where marks.views.isEmpty { try await Task.sleep(for: .milliseconds(20)) }
        let lines = try #require(marks.views.values.first).lines
        #expect(lines.count >= 3 && lines[0].from == 0 && lines.last?.from == code.utf16.count - 1)
        #expect(lines[1].words.minX - lines[0].words.minX > 10 && lines.last?.words.minX == lines[0].words.minX)
        #expect(lines.allSatisfy { $0.words.maxX <= 260 - 12 + 0.5 })
    }
}
