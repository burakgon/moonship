import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// What is written for a repository while it is cloned: it waits in its chat and can be
/// changed there, and comes back with the page where that ends without its folder.
@MainActor @Suite(.serialized) struct ClonedChats {
    /// gum is on its way to workbench, with its chat in front.
    @MainActor final class Cloning {
        let walk: StartWays.Walk
        let chat: ScriptedChat
        let files: ScriptedFiles
        /// It goes on in its agent's own Terminal once the folder is there.
        private let terminal: Bool
        var fleet: Fleet { walk.fleet }
        var draft: StartDraft { walk.draft }
        var feed: ChatFeed { chat.feed }
        var host: Computer { walk.workbench }

        init(files chosen: [Moonship.Attachment] = [], terminal: Bool = false) async throws {
            let walk = try await StartWays.Walk { $0.far.next = 5 }
            self.walk = walk
            self.terminal = terminal
            files = ScriptedFiles(home: "/home/ada")
            walk.workbench.testFiles = files
            try await walk.find("https://github.com/charmbracelet/gum")
            try await walk.on("workbench")
            walk.draft.words = "Run the tests"
            walk.draft.files = chosen
            chat = try await ScriptedChat(in: walk.fleet, on: walk.computers[1])
            chat.folder = "/home/ada/Developer/gum"
            chat.can.append("change")
            chat.hold("clone")
            clones(percent: 43)
            walk.far.said = { [chat] in chat.waiting }
            walk.fleet.pressNewWork()
            try await walk.opened(5)
            _ = try await chat.wait("Run the tests")
            chat.working = false
            try await chat.reach()
            try await chat.until { walk.workbench.projects.catalog?.coming.isEmpty == false }
        }

        /// How far it is, as its chat tells it.
        func clones(percent: Int? = nil, _ more: [String: Any] = [:]) {
            var clone: [String: Any] = ["address": "github.com/charmbracelet/gum", "folder": "/home/ada/Developer/gum"]
            clone["percent"] = percent
            chat.plan(
                ["clone": clone.merging(more) { $1 }].merging(terminal ? ["then": "terminal"] : [:]) { $1 })
        }

        /// The chat's Terminal is there no more, as its computer tells it.
        func chatGoes() {
            var layout = host.layout
            layout.rows.removeAll { $0 == .terminal(5) }
            layout.chats[5] = nil
            layout.projectsRevision += 1
            host.accept(layout)
        }

        /// Presses what stands at one that waits, once those have stood there for a moment.
        func press(_ id: String) async throws {
            try await chat.until { self.feed.meant && self.chat.shows(id) }
            try await chat.press(id)
        }

        /// The page is there, with all of it.
        func pageComes() async throws {
            try await chat.until { self.fleet.newWork && self.draft.reading == 0 && self.walk.now.goals.other != nil }
            try await chat.until { self.walk.computers[1].asked("coming-done").count == 1 }
        }

        func close() {
            chat.end()
            walk.close()
        }
    }

    @Test func whatIsWrittenWaitsAndCanBeChangedMeanwhile() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let (chat, feed) = (cloning.chat, cloning.feed)
        try await chat.appear()
        try await chat.until { chat.shows("chat-cloning-percent") && chat.shows("chat-queue-edit-0") }
        #expect(chat.reads(String(localized: "Cloning \("charmbracelet/gum")")))
        #expect(chat.reads("workbench · ~/Developer/gum"))
        // Each says what can be done with it, and nothing goes before its folder is there.
        #expect(
            chat.shows("chat-queue-remove-0") && !chat.shows("chat-queue-now-0") && !chat.shows("chat-queue-menu-0"))
        feed.draft = "Then say what is broken"
        feed.sendField(after: false, chat: chat.chat)
        try await chat.until { feed.queued.count == 2 && chat.shows("chat-queue-edit-1") }
        #expect(chat.asked("send").last?["in"] as? String == "/home/ada/Developer/gum")
        #expect(!chat.shows("chat-queue-send-all"))

        // One is changed: the others wait for it, and it keeps its place.
        feed.draft = "And after that"
        try await cloning.press("chat-queue-edit-0")
        try await chat.until { feed.editing != nil && chat.asked("change").count == 1 }
        let first = try #require(chat.asked("change").first)
        #expect(first["by"] as? String == UIDevice.current.name && first["end"] == nil)
        #expect(feed.draft == "Run the tests" && feed.queued.map(\.text) == ["Then say what is broken"])
        chat.hold("edit")
        feed.saveChange("Run all the tests")
        try await chat.until { chat.waiting == ["Run all the tests", "Then say what is broken"] }
        #expect(chat.asked("edit").count == 1 && chat.asked("drop").isEmpty && feed.draft == "And after that")
        chat.hold("clone")
        try await chat.until { feed.queued.count == 2 }

        // Put back, it is as it was; and one can be taken away.
        try await cloning.press("chat-queue-edit-1")
        try await chat.until { feed.editing != nil && chat.asked("change").count == 2 }
        feed.draft = "Something else"
        feed.putBack()
        try await chat.until { chat.asked("change").last?["end"] as? Bool == true }
        #expect(chat.waiting == ["Run all the tests", "Then say what is broken"] && feed.draft == "And after that")
        try await cloning.press("chat-queue-remove-1")
        try await chat.until { chat.waiting == ["Run all the tests"] }

        // Its server says nothing for a while, and it is being stopped.
        cloning.clones(["waits": "github.com"])
        try await chat.until { chat.reads(String(localized: "Waiting for \("github.com")…")) }
        #expect(!chat.shows("chat-cloning-percent") && chat.shows("chat-cloning-stop"))
        cloning.clones(["stopping": true])
        try await chat.until { chat.reads(String(localized: "Stopping…")) && !chat.shows("chat-cloning-stop") }

        // There: the line says so where it stood, and the chat goes on.
        chat.hold(nil)
        chat.plan([:])
        try await chat.until { !chat.shows("chat-cloning") }
    }

    /// It stood among the tabs of all other projects, and "+" opened a tab in a folder that was not there.
    @Test func itStandsAloneUntilItsProjectIsThere() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let host = cloning.host
        #expect(host.tabOrder == [5] && host.comes(in: 5))
        host.select(1)
        #expect(host.tabOrder == [1] && !host.comes(in: 1))
    }

    @Test func oneThatWaitsForItsFilesOrIsChangedElsewhereSaysSo() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let chat = cloning.chat
        chat.begin(with: [
            [
                "id": "u1", "kind": "user", "text": "Look at this", "state": "waiting",
                "awaits": [["name": "error.png", "from": "iPhone"]],
            ],
            ["id": "u2", "kind": "user", "text": "Mend it", "state": "waiting", "changing": ["by": "MacBook"]],
        ])
        chat.queues(["u1", "u2"])
        try await chat.appear()
        try await chat.until { chat.shows("chat-queue-awaits-0") && chat.shows("chat-queue-changing-1") }
        #expect(chat.reads(String(localized: "Waits for \("error.png") from \(NameWords.from("iPhone"))")))
        #expect(chat.reads(String(localized: "Being changed on \(NameWords.on("MacBook"))")))
        #expect(chat.shows("chat-queue-edit-0") && !chat.shows("chat-queue-edit-1"))
    }

    @Test func aChangeHoldsItsPlaceOverTheNextConnectionToo() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let (chat, feed) = (cloning.chat, cloning.feed)
        feed.change(try #require(feed.queued.first))
        try await chat.until { chat.asked("change").count == 1 }
        feed.draft = "Run all the tests"
        chat.lose()
        try await chat.reach()
        try await chat.until { chat.asked("change").count == 2 }
        #expect(feed.editing != nil && feed.draft == "Run all the tests")

        // The folder came meanwhile, and it went as it was: what was made of it is a message
        // of its own.
        chat.lose()
        chat.hold(nil)
        chat.plan([:])
        chat.next()
        chat.refuses["change"] = "It is not waiting any more."
        try await chat.reach()
        try await chat.until { feed.editing == nil }
        #expect(feed.draft == "Run all the tests" && feed.problemWithSend == ChatFeed.wentOn)
    }

    @Test func aStartInATerminalHasNoFieldButToChangeWhatWaits() async throws {
        let cloning = try await Cloning(terminal: true)
        defer { cloning.close() }
        let (chat, feed) = (cloning.chat, cloning.feed)
        try await chat.appear(field: false)
        try await chat.until { chat.shows("chat-queue-edit-0") && chat.shows("chat-cloning-stop") }
        #expect(!chat.shows("chat-send"))
        try await cloning.press("chat-queue-edit-0")
        try await chat.until { chat.shows("chat-send") && feed.draft == "Run the tests" }
        feed.putBack()
        try await chat.until { !chat.shows("chat-send") }
    }

    // MARK: Its page comes back

    @Test func stoppedItsPageIsThereWithAllThatWasWrittenSince() async throws {
        let picture = Attachment(bytes: Data("png".utf8), name: "error.png")
        let cloning = try await Cloning(files: [picture])
        defer { cloning.close() }
        let (chat, feed, draft) = (cloning.chat, cloning.feed, cloning.draft)
        // Its picture went there, to lie beside the order.
        try await chat.until { cloning.walk.computers[1].asked("begin-file").count == 1 }
        let brought = try #require(cloning.walk.computers[1].asked("begin-file").first)
        #expect(brought[2] == "error.png" && cloning.files[brought[3]] == picture.bytes)
        // A draft of something else is not touched by any of it.
        draft.goals.new = StartNew(computer: cloning.walk.mac.id, name: "deniz")

        for words in ["Then say what is broken", "Mend that"] {
            feed.draft = words
            feed.sendField(after: false, chat: chat.chat)
        }
        try await chat.until { feed.queued.count == 3 }
        // The second is being changed, and something else was begun in the field before.
        feed.draft = "And commit it"
        feed.change(feed.queued[1])
        try await chat.until { chat.asked("change").count == 1 }
        feed.draft = "Then say what is broken, and why"

        try await chat.appear()
        try await chat.press("chat-cloning-stop")
        try await chat.until { cloning.walk.computers[1].asked("coming-stop").count == 1 }
        cloning.chatGoes()
        try await cloning.pageComes()
        #expect(
            draft.words
                == "Run the tests\n\nThen say what is broken, and why\n\nMend that\n\nAnd commit it")
        #expect(draft.files.map(\.name) == ["error.png"] && draft.missing.isEmpty)
        #expect(cloning.walk.title == "gum" && cloning.walk.now.computer === cloning.host)
        #expect(cloning.walk.press == "Clone & Start" && !cloning.walk.now.scene.says.bad)
        #expect(draft.goals.new.name == "deniz" && ChatWriting.of(chat.chat).text.isEmpty)
        try await chat.until { cloning.host.projects.catalog?.coming.isEmpty == true }
        // Its chat is gone: Back leads to the list, not to a Terminal that nobody had opened.
        #expect(draft.back == .list && cloning.host.selected != nil)
        cloning.fleet.backFromNewWork()
        #expect(cloning.fleet.compactColumn == .sidebar)
    }

    @Test func aFailureSaysWhyAndNobodyIsPulledAwayByIt() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let (chat, feed, walk) = (cloning.chat, cloning.feed, cloning.walk)
        // Files that this device did not send lie there still, and one never came.
        cloning.files.put("/home/ada/.moonship/begun/error.png", Data("png".utf8))
        walk.far.attached = [
            #"{"name":"error.png","path":"/home/ada/.moonship/begun/error.png","type":"image/png","bytes":3}"#
        ]
        feed.draft = "And commit it"
        cloning.host.selected = 1
        walk.far.fails("gum", "github.com did not answer.", said: chat.waiting)
        cloning.chatGoes()
        try await chat.until { cloning.host.projects.catalog?.coming.first?.state == .failed }
        try await Task.sleep(for: .milliseconds(80))
        #expect(!cloning.fleet.newWork && walk.computers[1].asked("coming-done").isEmpty)

        // Its row gives the page back, also what was not sent yet.
        cloning.fleet.open(try #require(cloning.host.projects.catalog?.coming.first), on: cloning.host)
        try await cloning.pageComes()
        #expect(cloning.draft.words == "Run the tests\n\nAnd commit it")
        #expect(
            cloning.draft.files.map(\.name) == ["error.png"] && cloning.draft.files.first?.bytes == Data("png".utf8))
        let why = ChatWords.local("github.com did not answer.")
        #expect(walk.says == "Couldn’t clone it: \(why)" && walk.now.scene.says.bad)
        // Its place is chosen as it was.
        #expect(cloning.draft.place == .folder && walk.place == "workbench ~/Developer/gum")
    }

    @Test func thePageComesAlsoWhereItFailedWhileTheComputerWasAway() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let (chat, feed, walk) = (cloning.chat, cloning.feed, cloning.walk)
        chat.lose()
        cloning.host.projects.disconnect()
        // Written without a connection, it waits on this phone.
        feed.draft = "Then say what is broken"
        feed.sendField(after: false, chat: chat.chat)
        feed.draft = "And commit it"
        walk.far.fails("gum", "The disk is full.", said: ["Run the tests"])
        try await chat.back(closed: true)
        try await chat.until { cloning.fleet.newWork && walk.now.scene.says.bad }
        #expect(cloning.draft.words == "Run the tests\n\nThen say what is broken\n\nAnd commit it")
        #expect(ChatOutbox.entries(chat.chat).isEmpty && cloning.draft.back == .list)
    }

    /// What was written lies on the computer that did not get it: pressed while that is out
    /// of reach, its row takes nothing from there unread, and gives all of it once it is back.
    @Test func whatWasWrittenStaysWhereItIsUntilItsComputerAnswers() async throws {
        let cloning = try await Cloning()
        defer { cloning.close() }
        let (chat, walk, host) = (cloning.chat, cloning.walk, cloning.host)
        host.selected = 1
        walk.far.fails("gum", "github.com did not answer.", said: chat.waiting)
        cloning.chatGoes()
        try await chat.until { host.projects.catalog?.coming.first?.state == .failed }
        let row = try #require(host.projects.catalog?.coming.first)

        chat.lose()
        host.state = .dialing
        cloning.fleet.open(row, on: host)
        try await Task.sleep(for: .milliseconds(80))
        #expect(!cloning.fleet.newWork && walk.computers[1].asked("coming-done").isEmpty)
        try await chat.back(closed: true)
        // Its notification leads there as its row does.
        #expect(cloning.fleet.openComing(row.id.word, on: host))
        try await chat.until { chat.computer.asked("coming-done").count == 1 }
        #expect(cloning.fleet.newWork && cloning.draft.words == "Run the tests")
        // The page has it all now: there is nothing left to go to.
        try await chat.until { host.projects.coming.isEmpty }
        #expect(!cloning.fleet.openComing(row.id.word, on: host))
    }

    // MARK: A message for another folder

    @Test func oneWrittenForAnotherFolderGoesByItsOwnSendAlone() async throws {
        let chat = try await ScriptedChat()
        defer { chat.end() }
        chat.can.append("change")
        chat.begin(with: [
            ["id": "u1", "kind": "user", "text": "Mend it", "state": "waiting", "for": "/shop/before"],
            ["id": "u2", "kind": "user", "text": "Then test it", "state": "waiting"],
        ])
        chat.queues(["u1", "u2"])
        chat.hold("folder")
        try await chat.appear()
        try await chat.until { chat.shows("chat-queue-elsewhere-0") }
        #expect(
            chat.reads(String(localized: "It works in \("/shop") now. This was written for \("/shop/before").")))
        #expect(chat.shows("chat-queue-edit-0") && chat.shows("chat-queue-remove-0"))
        try await chat.until { chat.feed.meant }
        try await chat.press("chat-queue-now-0")
        try await chat.until { chat.asked("now").count == 1 }
        #expect(chat.asked("now").first?["id"] as? String == "u1")
        #expect(chat.asked("now").first?["in"] as? String == "/shop")
    }
}
