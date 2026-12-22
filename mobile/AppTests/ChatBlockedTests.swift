import Foundation
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What stands over the field while the agent cannot go on, and what it offers.
@MainActor @Suite(.serialized) struct ChatBlockedTests {
    /// Go On at the reset, Don't Go On and Go On Now stand in one place, one
    /// after the other: the second tap of a double one is none of the next,
    /// and "continue" goes once.
    @Test func aSecondTapOnAWayOnIsNoneOfTheNext() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("go-on")
        try await talk.appear()
        let reset = (Date.now.timeIntervalSince1970 + 3_600) * 1_000
        func told(_ now: String) -> [String: Any] {
            ["planStop": ["case": now, "until": reset, "limit": "5-hour limit"], "usedUp": ["until": reset]]
        }

        talk.plan(told("used-up"))
        try await talk.until { talk.shows("chat-going-at") }
        var stood = try await talk.pressEarly("chat-going-at")
        #expect(stood || talk.asked("go-on").isEmpty)
        try await talk.press("chat-going-at")
        try await talk.until { !talk.asked("go-on").isEmpty }

        talk.plan(told("goes-on"))
        try await talk.until { talk.shows("chat-going-now") }
        stood = try await talk.pressEarly("chat-going-now")
        #expect(stood || talk.asked("send").isEmpty)
        // Refused, it can be pressed again; taken, it goes no second time.
        let before = talk.asked("send").count
        talk.refuses["send"] = "It was not sent."
        try await talk.press("chat-going-now")
        try await talk.until { talk.feed.problemWithSend != nil }
        talk.refuses = [:]
        try await talk.press("chat-going-now")
        try await talk.press("chat-going-now")
        try await Task.sleep(for: .milliseconds(200))
        #expect(talk.asked("send").count == before + 2)
        #expect(talk.asked("send").last?["text"] as? String == "continue")
    }

    /// What Claude offers to allow from now on is said whole in the phone's
    /// language, and what it is for stays as Claude has it.
    @Test(arguments: [
        ("Allow Edits for This Chat", "Bu Sohbette Düzenlemelere İzin Ver"),
        ("Allow changes in ../notes in this chat", "Bu sohbette ../notes içinde değişikliğe izin ver"),
        (
            "Always allow cargo bench and changes in ../notes in this chat",
            "Bu sohbette cargo bench için ve ../notes içinde değişikliğe hep izin ver"
        ),
        ("Always allow fetching from docs.rs in this chat", "Bu sohbette docs.rs adresinden getirmeye hep izin ver"),
        ("Always allow reading etc/hosts in this chat", "Bu sohbette etc/hosts okumaya hep izin ver"),
    ])
    func whatIsAllowedFromNowOnIsSaidInTurkish(_ english: String, _ turkish: String) throws {
        let table = try #require(
            Bundle.main.path(forResource: "Engine", ofType: "strings", inDirectory: nil, forLocalization: "tr"))
        let words = ChatWords(try #require(NSDictionary(contentsOfFile: table) as? [String: String]))
        #expect(words.local(english) == turkish)
    }
}
