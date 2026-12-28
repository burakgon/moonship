import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What stands over the field while the agent cannot go on, and what it offers.
@MainActor @Suite(.serialized) struct ChatBlockedTests {
    /// Go On at the reset, Don't Go On and Go On Now stand in one place, one
    /// after the other: the second tap of a double one is none of the next,
    /// and what is sent to go on goes once.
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
        #expect(talk.asked("send").last?["text"] as? String == ChatBlocked.words)
    }

    /// In the largest text the word at a card's end took the whole line: the
    /// title was gone, and the page grew wider than its screen.
    @Test(arguments: [DynamicTypeSize.large, .xxxLarge, .accessibility1, .accessibility5])
    func aCardKeepsItsTitleAndItsPagesWidth(_ type: DynamicTypeSize) {
        func laid(_ ending: Text?) -> CGSize {
            let card = AskPlane(sign: .limit, title: Text(verbatim: "Plan doldu"), trailing: ending) { EmptyView() }
            return UIHostingController(rootView: card.dynamicTypeSize(type))
                .sizeThatFits(in: CGSize(width: 330, height: 10_000))
        }
        let (alone, both) = (laid(nil), laid(Text(verbatim: "21:34’te yenilenir")))
        #expect(both.width <= 330)
        // Beside the title, or under it in two lines at most.
        #expect(
            both.height <= (type.isAccessibilitySize ? alone.height * 2.5 : alone.height + 1), "\(both) of \(alone)")
    }

    /// Who started in the place of the one whose plan is used up is the last
    /// word of its notice: with two addresses for names it takes three lines.
    @Test(arguments: [DynamicTypeSize.large, .xxxLarge, .accessibility5])
    func aNoticeIsReadToItsEnd(_ type: DynamicTypeSize) {
        let words =
            "ada.lovelace@example.com’s plan is used up until tomorrow at 09:00: started with grace.hopper@example.com."
        func height(_ view: some View) -> CGFloat {
            UIHostingController(rootView: view.dynamicTypeSize(type))
                .sizeThatFits(in: CGSize(width: 370, height: 10_000)).height
        }
        let whole = height(
            Text(verbatim: words).font(.subheadline.weight(.medium)).frame(width: 370 - 2 * Measure.edge))
        let shown = height(NoticeLine(Text(verbatim: words), undo: nil))
        #expect(whole > Measure.target && shown >= whole, "\(shown) of \(whole)")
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
