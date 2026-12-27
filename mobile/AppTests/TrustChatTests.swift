import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// The question whether a folder is trusted: what it says of the folder, and what of its
/// project stayed behind on another computer and comes along with the yes.
@MainActor @Suite(.serialized) struct TrustedFolders {
    /// gum was cloned to workbench from its project on the MacBook, where some files stayed.
    @MainActor final class Asked {
        let walk: StartWays.Walk
        let chat: ScriptedChat
        /// What the MacBook was asked to read, and what it has.
        private(set) var read = [[String]]()
        var has = [".env": "S0VZPTE=", "web/.env.local": "QUJD"]
        var refuses: String?
        var feed: ChatFeed { chat.feed }
        static let folder = "/home/ada/Developer/gum"

        init() async throws {
            walk = try await StartWays.Walk()
            chat = try await ScriptedChat(in: walk.fleet, on: walk.computers[1])
            chat.folder = Self.folder
            walk.computers[0].answers["left-file"] = { [unowned self] words in
                read.append(words)
                if let refuses { return refuses }
                return words.last.flatMap { self.has[$0] }.map { #"{"version":1,"data":"\#($0)"}"# } ?? "It is gone."
            }
            walk.fleet.leaveNewWork()
            walk.fleet.focused = walk.workbench.id
            walk.fleet.compactColumn = .detail
            walk.workbench.select(5)
            try await chat.reach()
            try await chat.appear(field: false)
        }

        /// The folder is there, and its agent asks for it.
        func ask(_ id: String = "t1", _ files: [String] = [".env"], from: String = "MacBook") async throws -> ChatItem {
            let item = try await chat.ask(Self.cloned(id, files, from: from))
            try await chat.until { self.feed.stood == self.feed.stand(item) && self.chat.shows("ask-place") }
            return item
        }

        static func cloned(_ id: String, _ files: [String] = [".env"], from: String = "MacBook") -> [String: Any] {
            card(id).merging([
                "folder": folder, "address": "github.com/charmbracelet/gum",
                "private": files.map { ["path": $0, "size": 9] }, "from": from, "root": "/Users/ada/Developer/gum",
            ]) { $1 }
        }

        static func card(_ id: String) -> [String: Any] {
            [
                "id": id, "of": "allow", "trust": true, "title": "Do you trust this folder?", "what": folder,
                "why": """
                Claude Code can read, change and run files here, and settings kept in the folder can run commands \
                without asking.
                """,
                "choices": [
                    ["id": "trust", "name": "Trust and Go On", "main": true],
                    ["id": "deny", "name": "Don’t Trust", "no": true],
                ],
            ]
        }

        /// Its program wants these of what stayed behind.
        func wants(_ paths: [String]) { chat.plan(paths.isEmpty ? [:] : ["wants": paths.map { ["path": $0] }]) }

        /// What was brought, or why it was not.
        var brought: [String] {
            chat.asked("bring").map { line in
                "\(line["path"] ?? "") \(line["data"] ?? line["failed"] ?? "")"
            }
        }

        func close() {
            chat.end()
            walk.close()
        }
    }

    @Test func itSaysWhichFolderOnWhichComputerAndWhereItIsFrom() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        _ = try await asked.ask()
        let chat = asked.chat
        #expect(chat.label("ask-place") == "workbench · ~/Developer/gum")
        #expect(chat.label("ask-from") == String(localized: "From \("github.com/charmbracelet/gum")"))
        #expect(chat.reads(ChatWords.local("Do you trust this folder?")))
        // What stayed behind is offered, and not chosen for anybody.
        #expect(chat.shows("ask-copy-.env"))
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        #expect(chat.asked("answer").last?["choice"] as? String == "trust")
        #expect(chat.asked("answer").last?["copy"] == nil)
        #expect(asked.read.isEmpty)
        // One that its conversation made says that.
        _ = try await chat.ask(Asked.card("t2").merging(["folder": Asked.folder, "made": true]) { $1 })
        try await chat.until { chat.label("ask-from") == String(localized: "Made in this conversation") }
        #expect(!chat.shows("ask-copy-.env"))
        // And one of a project of before, or of an older computer, which it is.
        chat.withdraw("t2")
        _ = try await chat.ask(Asked.card("t3"))
        try await chat.until { !chat.shows("ask-from") && chat.shows("ask-place") }
        #expect(chat.label("ask-place") == "workbench · ~/Developer/gum")
    }

    /// What was made for a chat, or where one without a project is, says nothing in it yet:
    /// who answers there stands in its middle until something is said.
    @Test func whereAChatBeganLeavesItsPageThere() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        let place: [String: Any] = [
            "id": "place", "kind": "note", "tone": "plain", "text": "In ~, without a project", "of": "place",
            "place": ["folder": "/home/ada"],
        ]
        let words = ChatWords.sentences("In ~, without a project")
        chat.begin(with: [place])
        try await chat.until { chat.shows("chat-beginning") && chat.reads(words) }
        chat.begin(with: [place, ["id": "u1", "kind": "user", "text": "Look around"]])
        try await chat.until { !chat.shows("chat-beginning") && chat.reads("Look around") && chat.reads(words) }
    }

    @Test func whatIsTickedIsBroughtFromTheComputerItStayedOn() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask()
        try await chat.press("ask-copy-.env")
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        #expect(chat.asked("answer").last?["copy"] as? [String] == [".env"])
        asked.wants([".env"])
        try await chat.until { asked.brought.count == 1 }
        #expect(asked.read == [["left-file", "/Users/ada/Developer/gum", ".env"]])
        #expect(asked.brought == [".env S0VZPTE="])
        // Told once more that it is wanted, it is not sent once more.
        asked.wants([".env"])
        asked.wants([])
        try await Task.sleep(for: .milliseconds(200))
        #expect(asked.brought.count == 1)
        // The next question begins without that tick.
        _ = try await asked.ask("t2")
        try await chat.press("ask-allow")
        try await chat.until { chat.asked("answer").count == 2 }
        #expect(chat.asked("answer").last?["copy"] == nil)
        // What somebody else's yes makes it want is brought by them.
        asked.wants([".env"])
        try await Task.sleep(for: .milliseconds(200))
        #expect(asked.brought.count == 1)
    }

    /// Whatever its program asks for, nothing leaves that computer but what the person ticked,
    /// from the folder that was named to them as they did.
    @Test func nothingIsBroughtThatWasNotTicked() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask("t1", [".env", "keys/dev.pem"])
        try await chat.press("ask-copies")
        try await chat.press("ask-copy-.env")
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        #expect(chat.asked("answer").last?["copy"] as? [String] == [".env"])
        // Another question stands there by then, of another folder.
        chat.begin(with: [
            Asked.cloned("t2", [".env", "keys/dev.pem"]).merging(["root": "/Users/ada/Developer/bank"]) { $1 }
        ])
        asked.wants(["keys/dev.pem", "../bank/.env", ".env"])
        try await chat.until { asked.brought.count == 1 }
        try await Task.sleep(for: .milliseconds(200))
        #expect(asked.read == [["left-file", "/Users/ada/Developer/gum", ".env"]])
        #expect(asked.brought == [".env S0VZPTE="])
        // Tried again it is what the note names that is said yes to.
        asked.wants([])
        chat.begin(with: [
            Asked.cloned("t1", [".env", "keys/dev.pem"]).merging([
                "kind": "ask", "state": "answered", "answer": ["choice": "trust"],
            ]) { $1 },
            [
                "id": "not-copied", "kind": "note", "tone": "bad",
                "text": "keys/dev.pem was not copied: MacBook did not send it.",
                "actions": [["id": "copy-again", "name": "Try Again"]],
            ],
        ])
        try await chat.press("note-action-copy-again")
        try await chat.until { !chat.asked("act").isEmpty }
        asked.wants([".env", "keys/dev.pem"])
        try await chat.until { asked.brought.count == 2 }
        try await Task.sleep(for: .milliseconds(200))
        #expect(asked.read.last == ["left-file", "/Users/ada/Developer/gum", "keys/dev.pem"] && asked.read.count == 2)
    }

    @Test func severalAreCountedAndOpenAsAListByTheirPaths() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask("t1", [".env", "web/.env.local", "keys/dev.pem"])
        let there = NameWords.its("MacBook")
        #expect(chat.label("ask-copies")?.hasPrefix(String(localized: "Copy \(3) files here from \("~/Developer/gum") on \(there)…")) == true)
        #expect(!chat.shows("ask-copy-.env"))
        try await chat.press("ask-copies")
        try await chat.until { chat.shows("ask-copy-web/.env.local") }
        try await chat.press("ask-copy-web/.env.local")
        try await chat.press("ask-copy-keys/dev.pem")
        try await chat.press("ask-copy-.env")
        // One that was ticked by mistake.
        try await chat.press("ask-copy-keys/dev.pem")
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        // As the question named them, whichever was pressed first.
        #expect(chat.asked("answer").last?["copy"] as? [String] == [".env", "web/.env.local"])
        asked.wants([".env", "web/.env.local"])
        try await chat.until { asked.brought.count == 2 }
        #expect(asked.brought == [".env S0VZPTE=", "web/.env.local QUJD"])
    }

    @Test func aNoTakesNothingAlongAndWithoutThatComputerNothingIsOffered() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask()
        try await chat.press("ask-copy-.env")
        try await chat.press("ask-deny")
        try await chat.until { !chat.asked("answer").isEmpty }
        #expect(chat.asked("answer").last?["choice"] as? String == "deny")
        #expect(chat.asked("answer").last?["copy"] == nil)
        // One that this phone does not know has it.
        _ = try await asked.ask("t2", from: "This Mac")
        #expect(!chat.shows("ask-copy-.env"))
        chat.withdraw("t2")
        // Or one that it does not reach now.
        asked.walk.mac.state = .suspended
        asked.walk.mac.bridge = nil
        _ = try await asked.ask("t3")
        #expect(!chat.shows("ask-copy-.env"))
    }

    @Test func whatWasNotCopiedIsTriedAgainOrLeft() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask()
        asked.refuses = "It could not be read there."
        try await chat.press("ask-copy-.env")
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        asked.wants([".env"])
        try await chat.until { asked.brought.count == 1 }
        #expect(asked.brought == [".env It could not be read there."])
        asked.wants([])
        chat.begin(with: [
            Asked.cloned("t1").merging(["kind": "ask", "state": "answered", "answer": ["choice": "trust"]]) { $1 },
            [
                "id": "not-copied", "kind": "note", "tone": "bad",
                "text": ".env was not copied: It could not be read there.",
                "actions": [
                    ["id": "copy-again", "name": "Try Again"], ["id": "copy-without", "name": "Go On Without It"],
                ],
            ],
        ])
        try await chat.until { chat.shows("note-action-copy-again") && chat.shows("note-action-copy-without") }
        asked.refuses = nil
        try await chat.press("note-action-copy-again")
        try await chat.until { !chat.asked("act").isEmpty }
        #expect(chat.asked("act").last?["action"] as? String == "copy-again")
        asked.wants([".env"])
        try await chat.until { asked.brought.count == 2 }
        #expect(asked.brought.last == ".env S0VZPTE=")
        asked.wants([])
        try await chat.press("note-action-copy-without")
        try await chat.until { chat.asked("act").count == 2 }
        #expect(chat.asked("act").last?["action"] as? String == "copy-without")
        asked.wants([".env"])
        try await Task.sleep(for: .milliseconds(150))
        #expect(asked.brought.count == 2)
    }

    /// The connection breaks while a file is on its way: it is brought once the chat is
    /// there again, and wants it still.
    @Test func whatWasOnItsWayAsTheConnectionBrokeIsBroughtAgain() async throws {
        let asked = try await Asked()
        defer { asked.close() }
        let chat = asked.chat
        _ = try await asked.ask()
        try await chat.press("ask-copy-.env")
        try await chat.press("ask-allow")
        try await chat.until { !chat.asked("answer").isEmpty }
        chat.holds = ["bring"]
        asked.wants([".env"])
        try await chat.until { asked.brought.count == 1 }
        chat.lose()
        chat.holds = []
        try await chat.reach()
        try await chat.until { asked.brought.count == 2 }
        #expect(asked.brought == [".env S0VZPTE=", ".env S0VZPTE="])
        asked.wants([])
        try await Task.sleep(for: .milliseconds(150))
        #expect(asked.brought.count == 2)
    }
}
