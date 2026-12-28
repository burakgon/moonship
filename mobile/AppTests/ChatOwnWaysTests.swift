import Foundation
import SwiftUI
import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// How a chat reads, and what leads from it: its size and code, quotes with a remark and the way back, keys that are
/// pasted, messages that wait for their files, what tasks sent, long plans, and what was put away.
@MainActor @Suite(.serialized) struct ChatOwnWaysTests {
    private static let answer = "The parser stops at the first empty line, and all of the rest is lost."

    private func said(_ more: [[String: Any]] = []) -> [[String: Any]] {
        [
            ["id": "t1", "kind": "turn", "began": 1, "end": "done", "ms": 1_000],
            ["id": "i1", "kind": "text", "turn": "t1", "text": Self.answer],
        ] + more
    }

    // MARK: How it reads

    @Test func twoFingersGoInStepsAndHoldAtThePhonesOwnSize() {
        #expect([60, 81, 94, 100, 106, 107, 133, 900].map { ChatLooks.size($0) } == [80, 80, 100, 100, 100, 105, 135, 200])
        #expect(ChatLooks.size(.nan) == 100)
        let kept = try? JSONDecoder().decode(ChatLooks.self, from: Data(#"{"size":900,"code":"huge","wrap":false}"#.utf8))
        #expect(kept?.size == 200 && kept?.code == .same && kept?.wrap == false)
    }

    @Test func aLargerTextMakesTheRowsOfAChatHigher() async throws {
        let before = Preferences.shared.looks
        defer { Preferences.shared.looks = before }
        Preferences.shared.looks = ChatLooks()
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: said())
        try await talk.appear()
        try await talk.until { talk.frame(saying: Self.answer) != nil }
        let small = try #require(talk.frame(saying: Self.answer)).height
        Preferences.shared.looks.size = 160
        try await talk.until { (talk.frame(saying: Self.answer)?.height ?? 0) > small * 1.5 }
        // The field stays as large as the phone has it.
        #expect(talk.shows("chat-field"))
    }

    @Test func aBlockOfCodeWrapsOrNotByItself() async throws {
        let before = Preferences.shared.looks
        defer { Preferences.shared.looks = before }
        Preferences.shared.looks = ChatLooks()
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let long = String(repeating: "let words = parts.joined() ", count: 12)
        talk.begin(with: [
            ["id": "t1", "kind": "turn", "began": 1, "end": "done", "ms": 1_000],
            ["id": "i1", "kind": "text", "turn": "t1", "text": "```swift\n\(long)\n```"],
        ])
        try await talk.appear()
        try await talk.until { talk.shows("chat-code-wrap") }
        #expect(talk.label("chat-code-wrap") == String(localized: "Don’t Wrap Lines"))
        try await talk.press("chat-code-wrap")
        try await talk.until { talk.label("chat-code-wrap") == String(localized: "Wrap Lines") }
        #expect(Preferences.shared.looks.wrap)
    }

    @Test func longCodeIsDrawnInPartsThatAreAllOfIt() {
        let code = (1...130).map { "line \($0)" }.joined(separator: "\n")
        let parts = ChatCode.parts(of: AttributedString(code)).map { String($0.characters) }
        #expect(parts.count == 3 && parts.joined(separator: "\n") == code)
        #expect(ChatCode.parts(of: AttributedString("a\n\nb\n")).count == 1)
    }

    /// What a block of code is measured is what it draws: nothing empty as high as a line stands in it or under it.
    @Test(arguments: [2, 24]) func codeIsAsHighAsItsLines(lines: Int) throws {
        let code = (1...lines).map { "    let part\($0) = words.split(separator: \",\").map { $0.trimmingCharacters(in: .whitespaces) }" }
            .joined(separator: "\n")
        func empty(at width: CGFloat) throws -> CGFloat {
            let page = ImageRenderer(
                content: ChatCode(lang: "swift", text: code).environment(\.isMeasured, true).environment(\.theme, .light)
                    .frame(width: width).background(Color.white))
            page.scale = 3
            let picture = try #require(page.cgImage), (wide, high) = (picture.width, picture.height)
            var dots = [UInt8](repeating: 0, count: wide * high)
            let made: Void? = dots.withUnsafeMutableBytes { bytes in
                CGContext(
                    data: bytes.baseAddress, width: wide, height: high, bitsPerComponent: 8, bytesPerRow: wide,
                    space: CGColorSpaceCreateDeviceGray(), bitmapInfo: CGImageAlphaInfo.none.rawValue
                ).map { $0.draw(picture, in: CGRect(x: 0, y: 0, width: wide, height: high)) }
            }
            try #require(made != nil)
            var (most, now) = (0, 0)
            for row in 0..<high {
                // The words are much darker than the ground of the block.
                now = dots[row * wide..<(row + 1) * wide].contains { $0 < 150 } ? 0 : now + 1
                most = max(most, now)
            }
            return CGFloat(most) / 3
        }
        // 320 and 402 points of a screen, and all around the first: where a line just fits is where it went wrong.
        for width in [370] + stride(from: 280, through: 300, by: 1.0 / 3) {
            let gap = try empty(at: width)
            #expect(gap < 26, "\(gap) points at \(width)")
        }
    }

    // MARK: Quotes

    @Test func aRemarkStandsUnderItsQuoteAndComesBackFromTheMessage() throws {
        var extras = ChatDraftExtras()
        extras.quotes = [
            .object(["from": .string("Claude Code"), "text": .string("One."), "remark": .string("Why this?")]),
            .object(["from": .string("Claude Code"), "text": .string("Two."), "remark": .string("And this?")]),
        ]
        let sent = extras.quoted("Look again.")
        #expect(sent == "> **Claude Code**\n> One.\n\nWhy this?\n\n> **Claude Code**\n> Two.\n\nAnd this?\n\nLook again.")
        let parts = try #require(ChatQuote.parts(of: sent))
        #expect(parts.quotes.map(\.text) == ["One.", "Two."] && parts.quotes.map(\.remark) == ["Why this?", nil])
        #expect(parts.words == "And this?\n\nLook again.")
    }

    @Test func aQuoteLeadsBackToWhereItWasSaid() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: said([["id": "u2", "kind": "user", "text": "> **Claude Code**\n> all of the rest is lost\n\nWhy?"]]))
        try await talk.appear()
        try await talk.until { talk.feed.items.count == 3 }
        let items = talk.feed.items
        // Broken otherwise, and without the marks.
        #expect(ChatQuotePlace.said("The **parser** stops\nat the first empty line", in: items)?.id == "i1")
        #expect(ChatQuotePlace.said("all of the rest is lost", in: items, before: "u2")?.id == "i1")
        #expect(ChatQuotePlace.said("it", in: items) == nil)
        talk.feed.goBack(to: "nothing of this was ever said")
        #expect(talk.feed.problemWithSend == String(localized: "That is no longer in this chat."))
        talk.feed.goBack(to: "all of the rest is lost", before: "u2")
        #expect(talk.feed.problemWithSend == nil && talk.feed.landed?.id == "i1")
    }

    // MARK: Keys

    @Test func aPastedKeyGoesBesideTheMessageAndNeverInIt() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("secrets")
        try await talk.appear()
        talk.plan([:])
        try await talk.until { talk.feed.state?.can.contains("secrets") == true }
        let key = "ghp_" + "k3VBQ9xZt1LmR7wYc5NfH2sJd8GpA4uEoB6T"
        talk.feed.change(to: "Use this:")
        talk.feed.change(to: "Use this:" + key)
        #expect(talk.feed.draft == "Use this:⟦GITHUB_TOKEN⟧")
        try await talk.until { talk.shows("chat-key-GITHUB_TOKEN") }
        #expect(talk.feed.pastedKeys.first?.tail == String(key.suffix(4)))
        talk.feed.renameKey("GITHUB_TOKEN", to: "DEPLOY")
        try await talk.press("chat-send")
        try await talk.until { talk.asked("send").count == 1 }
        let sent = try #require(talk.asked("send").first)
        #expect(sent["text"] as? String == "Use this:⟦DEPLOY⟧")
        #expect((sent["secrets"] as? [[String: Any]])?.first?["value"] as? String == key)
        // Neither what is kept here nor what the draft told has it.
        #expect(!talk.kept.contains(key) && !talk.asked("draft").contains { "\($0)".contains(key) })
    }

    @Test func aComputerThatTakesNoKeysGetsTheWords() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        let key = "ghp_" + "k3VBQ9xZt1LmR7wYc5NfH2sJd8GpA4uEoB6T"
        talk.feed.change(to: key)
        #expect(talk.feed.draft == key && talk.feed.pastedKeys.isEmpty)
    }

    // MARK: Files that are still read

    @Test func aMessageSentTooSoonGoesOnceItsFilesAreThere() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Look at these.")
        let target = talk.feed.target()
        target.reading(2)
        try await talk.press("chat-send")
        try await talk.until { talk.shows("chat-held") }
        target.add(Attachment(bytes: Data("one".utf8), name: "a.txt"))
        target.reading(-1)
        #expect(talk.asked("send").isEmpty && talk.feed.heldNow != nil)
        target.add(Attachment(bytes: Data("two".utf8), name: "b.txt"))
        target.reading(-1)
        try await talk.until { talk.asked("send").count == 1 }
        #expect((talk.asked("send").first?["files"] as? [Any])?.count == 2)

        // Written on, it waits for the person.
        talk.feed.write("And these.")
        let other = talk.feed.target()
        other.reading(1)
        talk.feed.hold(after: false, chat: talk.chat)
        talk.feed.write("And these too.")
        #expect(talk.feed.heldNow == nil)
        other.add(Attachment(bytes: Data("three".utf8), name: "c.txt"))
        other.reading(-1)
        #expect(talk.feed.draft == "And these too." && talk.asked("send").count == 1)
    }

    // MARK: What leads elsewhere

    @Test func whatATaskSentIsOneLineThatOpens() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.begin(with: [
            ["id": "u1", "kind": "user", "text": "Run all of the tests.", "task": ["id": "k1", "name": "Nightly tests"]]
        ])
        try await talk.appear()
        try await talk.until { talk.shows("chat-task-u1") }
        #expect(!talk.reads("Run all of the tests."))
        try await talk.press("chat-task-u1")
        try await talk.until { talk.reads("Run all of the tests.") }
    }

    @Test func aLongPlanStandsFoldedAndIsSaved() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.can.append("save-plan")
        let plan = "# Add a login\n\n" + (1...30).map { "\($0). Step number \($0)" }.joined(separator: "\n\n") + "\n\nThe very end."
        talk.begin(with: [
            ["id": "t1", "kind": "turn", "began": 1, "end": "done", "ms": 1_000],
            ["id": "p1", "kind": "text", "turn": "t1", "text": plan, "plan": true],
        ])
        talk.answers["save-plan"] = #""there":true,"name":"add-a-login.md""#
        try await talk.appear()
        try await talk.until { talk.shows("chat-plan-whole") }
        #expect(!talk.reads("The very end."))
        try await talk.press("chat-plan-save")
        try await talk.until { talk.asked("save-plan").count == 1 }
        #expect(talk.asked("save-plan").first?["over"] == nil)
        talk.feed.opened.insert("whole-p1")
        try await talk.until { talk.reads("The very end.") }
    }

    @Test func aStepInTheBrowserLeadsToItsPage() throws {
        func step(_ id: String, _ what: String, _ out: String = "") -> ChatItem? {
            ChatItem(json: ["id": id, "kind": "step", "verb": "run", "what": what, "out": out])
        }
        let steps = [
            step("a", "moonship browser open http://localhost:5173", "4\n"), step("b", "moonship browser click 4 Save"),
            step("c", "make check"),
        ].compactMap(\.self)
        try #require(steps.count == 3)
        #expect(ChatStepPage.address(steps[1], in: steps)?.absoluteString == "http://localhost:5173")
        #expect(ChatStepPage.address(steps[2], in: steps) == nil)
    }

    // MARK: The icon and the list

    @Test func theIconOffersTheLastThreeAndNothingOfAComputerThatIsGone() throws {
        let store = try #require(UserDefaults(suiteName: "icon-menu-test"))
        defer { store.removePersistentDomain(forName: "icon-menu-test") }
        let (one, two) = (UUID(), UUID())
        for n in 1...4 {
            IconMenu.opened(.init(computer: n == 3 ? two : one, token: "t\(n)", title: "Talk \(n)", place: "orbit"), in: store)
        }
        IconMenu.opened(.init(computer: one, token: "t2", title: "Talk 2", place: "orbit"), in: store)
        #expect(IconMenu.rows(store).map(\.token) == ["t2", "t4", "t3"])
        IconMenu.forget(two, in: store)
        let items = IconMenu.items(IconMenu.rows(store), locked: false)
        #expect(items.map(\.localizedTitle) == [String(localized: "New Work"), "Talk 2", "Talk 4"])
        #expect(IconMenu.destination(items[0]) == .newWork && IconMenu.destination(items[1]) == .notification("t2"))
        // While the app is locked its icon does not say what is talked about.
        #expect(IconMenu.items(IconMenu.rows(store), locked: true).count == 1)
    }

    @Test func aDraftIsMarkedInTheListUntilItGoes() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        try await talk.appear()
        talk.feed.write("Not sent yet")
        #expect(ChatDraftsKept.shared.chats.contains(talk.chat))
        // Not of the one in front.
        #expect(!talk.host.hasDraft(5))
        talk.host.selected = nil
        #expect(talk.host.hasDraft(5))
        talk.feed.write(" ")
        #expect(!talk.host.hasDraft(5))
    }

    @Test func whatWasPutAwaySaysSoAtTheChatsEnd() {
        let mark = RowMark(put: .done, at: 0, why: .merged)
        #expect(ChatPutLine.words(mark, now: 0) == String(localized: "Done when its pull request was merged"))
        #expect(ChatPutLine.words(RowMark(put: .done, at: 0, why: .person), now: 0) == String(localized: "Done"))
    }
}
