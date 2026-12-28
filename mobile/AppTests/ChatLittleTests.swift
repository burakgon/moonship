import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The page that a chat's agent works with in the browser, small over the chat.
@MainActor @Suite(.serialized) struct ChatLittleTests {
    private static func step(_ id: String, _ line: String, _ more: [String: Any] = [:]) -> [String: Any] {
        ["id": id, "kind": "step", "verb": "run", "turn": "t", "state": "done", "what": line].merging(more) { $1 }
    }
    private static let turn: [String: Any] = ["id": "t", "kind": "turn", "began": 1]
    private static let opens = step("a", "moonship browser open localhost:5173", ["out": "4\nOpened"])
    private func items(_ all: [[String: Any]]) -> [ChatItem] { all.compactMap { ChatItem(json: ["at": 1].merging($0) { $1 }) } }
    private func command(_ line: String, _ more: [String: Any] = [:]) -> BrowserCommand? {
        ChatItem(json: ["at": 1].merging(Self.step("a", line, more)) { $1 }).flatMap(BrowserCommand.init)
    }

    @Test func whatAStepDidInTheBrowserIsReadFromItsLine() {
        #expect(command("moonship browser open localhost:5173", ["out": "4\n"])?.page == 4)
        #expect(command("moonship browser open 'https://example.com/a b'") != nil)
        #expect(command("cd web && PORT=1 /opt/moonship browser --json click 7 \"Sign in\"")?.page == 7)
        #expect(command("moonship browser screenshot 4 /tmp/shot.png")?.picture == "shot.png")
        #expect(command("moonship browser open localhost:5173")?.address?.absoluteString.hasPrefix("http://localhost:5173") == true)
        for line in ["moonship browser list", "moonship browser close 4", "echo moonship browser", "grep browser notes.md"] {
            #expect(command(line) == nil, "\(line)")
        }
        #expect(command("", ["verb": "mcp", "title": "moonship_browser_click"])?.what == "click")
        #expect(command("", ["verb": "mcp", "title": "moonship_browser_list"]) == nil)
    }

    @Test func itIsThereForTheTurnThatWorksInTheBrowser() throws {
        let page = try #require(LittlePage(items([Self.turn, Self.opens])))
        #expect(page.turn == "t" && page.host == "localhost:5173" && page.picture == nil)
        // One of a turn that is over is not, and none where nothing was opened.
        #expect(LittlePage(items([Self.turn.merging(["end": "done"]) { $1 }, Self.opens])) == nil)
        #expect(LittlePage(items([Self.turn, Self.step("b", "cargo test")])) == nil)
        // The address of its number, also from the turn before.
        let later: [[String: Any]] = [
            Self.turn.merging(["end": "done"]) { $1 }, Self.opens,
            Self.step("c", "moonship browser open example.com", ["out": "5"]),
            ["id": "t2", "kind": "turn", "began": 2],
            Self.step("d", "moonship browser click 4 Next", ["turn": "t2"]),
        ]
        #expect(LittlePage(items(later))?.host == "localhost:5173" && LittlePage(items(later))?.turn == "t2")
    }

    @Test func itsPictureIsTheOneTakenOfThatPageLast() {
        let shot: [String: Any] = ["pictures": [["w": 1200, "h": 800, "bytes": 90_000, "name": "shot.png"]]]
        let took = Self.step("b", "moonship browser screenshot 4 /tmp/shot.png")
        let looks: [String: Any] = Self.step("c", "/tmp/shot.png", ["verb": "read"]).merging(shot) { $1 }
        #expect(LittlePage(items([Self.turn, Self.opens, took, looks]))?.picture?.item == "c")
        let next = Self.step("e", "moonship browser open example.com", ["out": "5"])
        #expect(LittlePage(items([Self.turn, Self.opens, took, looks, next]))?.picture == nil)
        let heavy = ["pictures": [["w": 9000, "h": 9000, "bytes": 4 << 20, "name": "shot.png"]]]
        #expect(LittlePage(items([Self.turn, Self.opens, took, looks.merging(heavy) { $1 }]))?.picture == nil)
    }

    @Test func itNeverLiesOverTheLastRow() {
        #expect(Little.top(.upperRight, high: 600, free: 0) == Little.apart)
        // The conversation ends beside it: it goes under that.
        #expect(Little.top(.upperRight, high: 600, free: 520) == 498)
        #expect(Little.top(.upperLeft, high: 600, free: 300) == Little.apart)
        #expect(Little.top(.lowerLeft, high: 600, free: 0) == 498)
        #expect(LittleCorner.near(0.8, 0.9) == .lowerRight && LittleCorner.near(0.1, 0.2) == .upperLeft)
        #expect(LittleCorner.upperLeft.next == .upperRight && LittleCorner.lowerLeft.next == .upperLeft)
    }

    @Test func aPressPutsItAwayUntilAnotherTurn() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        let corner = Preferences.shared.littleCorner
        defer { Preferences.shared.littleCorner = corner }
        Preferences.shared.littleCorner = .lowerRight
        talk.working = true
        talk.begin(with: [["id": "u", "kind": "user", "text": "Look at the page."], Self.turn, Self.opens])
        try await talk.appear()
        try await talk.until { talk.shows("little-page") }
        #expect(talk.label("little-page") == String(localized: "The agent’s browser, \("localhost:5173")"))
        // It stands clear of the field and of the last row.
        let page = try #require(talk.frame("little-page")), step = try #require(talk.frame("chat-step-a"))
        #expect(!page.intersects(step))
        // A card has the room.
        _ = try await talk.ask(["id": "q", "of": "approve", "title": "Run it?", "choices": [["id": "yes", "name": "Yes"]]])
        try await talk.until { !talk.shows("little-page") }
        talk.begin(with: [["id": "u", "kind": "user", "text": "Look at the page."], Self.turn, Self.opens])
        talk.feed.littleGone = nil
    }

    @Test func xIsForThisTurnAlone() async throws {
        let talk = try await ScriptedChat()
        defer { talk.end() }
        talk.working = true
        talk.begin(with: [["id": "u", "kind": "user", "text": "Look at the page."], Self.turn, Self.opens])
        try await talk.appear()
        try await talk.until { talk.shows("little-close") }
        try await talk.press("little-close")
        try await talk.until { !talk.shows("little-page") }
        #expect(talk.feed.littleGone == "t")
        talk.begin(with: [
            Self.turn.merging(["end": "done"]) { $1 }, Self.opens, ["id": "t2", "kind": "turn", "began": 2],
            Self.step("d", "moonship browser click 4 Next", ["turn": "t2"]),
        ])
        try await talk.until { talk.shows("little-page") }
        // A press opens the browser of that computer, at the page's address.
        try await talk.press("little-page")
        guard case .browser(talk.host.id) = talk.fleet.panel else { return #expect(Bool(false), "\(String(describing: talk.fleet.panel))") }
        talk.fleet.panel = nil
    }
}
