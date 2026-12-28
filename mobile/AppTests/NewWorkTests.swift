import Foundation
import SwiftUI
import Testing

@testable import Moonship
@testable import MoonshipBridge

/// New work: what is written for it is never lost, and what it opens with.
@MainActor @Suite(.serialized) struct NewWorkRules {
    func list(
        _ rows: [String], more: String = "", named: Bool = true, chats: [String] = ["claude"]
    ) throws -> ProjectCatalog {
        let profiles = [
            #"{"id":"claude","agent":"claude","title":"Claude Code"}"#,
            #"{"id":"claude@work","agent":"claude","title":"Claude Code · Work","name":"Work","fallback":"claude"}"#,
            #"{"id":"codex","agent":"codex","title":"Codex"}"#,
        ]
        let chats = chats.map { #""\#($0)""# }.joined(separator: ",")
        return try ProjectCatalog(
            reading: Data(
                #"""
                {"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":["claude","codex"],
                "workspaceTasks":true,"taskAgents":["claude","codex"],"chatAgents":[\#(chats)],"sharedWorkspaces":\#(named),
                "profiles":[\#(profiles.joined(separator: ","))]\#(more)}
                """#.utf8))
    }

    func row(
        _ id: String, root: String, folder: String? = nil, branch: String = "", git: Bool = true, name: String? = nil,
        shared: Bool = false, terminals: [Int] = [], more: String = ""
    ) -> String {
        #"""
        {"id":"\#(id)","project":"\#((root as NSString).lastPathComponent)","root":"\#(root)","name":"\#(name ?? id)",
        "folder":"\#(folder ?? root)","branch":"\#(branch)","terminals":\#(terminals),"git":\#(git),"shared":\#(shared)\#(more)}
        """#
    }

    /// A window with one computer that lists two projects, orbit with a branch of its own.
    func window(more: String = "") throws -> (Fleet, Computer) {
        let fleet = Fleet(windows: ProfileWindows())
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        host.state = .online
        fleet.focused = host.id
        host.projects.take(try rows(more: more), on: host)
        return (fleet, host)
    }

    func rows(more: String = "", chats: [String] = ["claude"]) throws -> ProjectCatalog {
        try list(
            [
                row("orbit", root: "/w/orbit", branch: "main"),
                row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic"),
                row("notes", root: "/w/notes", git: false),
            ], more: more, chats: chats)
    }

    func item(_ id: String, on host: Computer) throws -> ProjectWorkspace {
        try #require(host.projects.catalog?.workspaces.first { $0.id.word == id })
    }

    func branch(_ name: String, main: Bool = false) -> WorkspaceBase {
        WorkspaceBase(
            id: Data(name.utf8), name: name, short: "d277d5201", remote: name.hasPrefix("origin/"), current: false,
            main: main)
    }

    func start(_ ask: StartAsk, on host: Computer, in item: ProjectWorkspace) -> Starting {
        Starting(
            StartOrder(computer: host.id, source: item, ask: ask, agent: ask.agent ?? "", place: .main, tasks: true))
    }

    // MARK: Words are never lost

    @Test func whatWasBeingWrittenWaitsWholeWhileTheWordsOfAStartAreInTheField() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let picture = Attachment(bytes: Data([1]), name: "a.png")
        draft.choose(try item("orbit", on: host), on: host.id)
        draft.words = "Fix the flicker"
        draft.files = [picture]
        draft.agent = "codex"
        draft.chat = false
        draft.place = .from("topic")

        let notes = try item("notes", on: host)
        let failed = start(
            StartAsk(
                words: "Write it down", files: [Attachment(bytes: Data(), name: "b.png")], computer: host.id,
                source: notes), on: host, in: notes)
        failed.failure = "No room."
        host.projects.starts = [failed]
        fleet.open(failed)
        #expect(draft.words == "Write it down" && draft.files.map(\.name) == ["b.png"])
        #expect(draft.source?.id.word == "notes" && draft.agent == nil && draft.place == nil)
        // The keyboard stays down: they are read first.
        #expect(!draft.typing && fleet.newWork)

        // Left: what was being written comes back, all of it.
        fleet.leaveNewWork()
        #expect(draft.words == "Fix the flicker" && draft.files.map(\.id) == [picture.id])
        #expect(draft.source?.id.word == "orbit" && draft.agent == "codex" && draft.chat == false)
        #expect(draft.place == .from("topic"))

        // Written anew and sent: it does so too.
        fleet.open(failed)
        draft.words += " on the cover too"
        draft.went(start(draft.ask, on: host, in: notes), noted: false)
        #expect(draft.words == "Fix the flicker" && draft.agent == "codex")
    }

    @Test func aStartThatFailedComesBackWithEverythingAndTakesNothingAway() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        var ask = StartAsk(words: "Draw the ring", files: [Attachment(bytes: Data([1]), name: "a.png")])
        ask.agent = "claude@work"
        ask.chat = false
        ask.model = ModelSelection(id: "claude-haiku-5-5")
        ask.place = .from("topic")
        let failed = start(ask, on: host, in: try item("orbit", on: host))
        failed.failure = "That branch is gone."
        host.projects.starts = [failed]
        draft.words = "Something else"

        fleet.open(failed)
        #expect(draft.words == "Draw the ring" && draft.files.count == 1 && draft.chat == false)
        #expect(draft.agent == "claude@work" && draft.model?.id == "claude-haiku-5-5" && draft.place == .from("topic"))
        #expect(draft.problem == "That branch is gone." && draft.again === failed)
        // Why it failed goes with the first change; the row stays until it is sent again.
        draft.place = .main
        #expect(draft.problem == nil && host.projects.starts.count == 1)
        draft.words = "Draw the ring twice"
        // Left: what was changed stays with it, and the words of before are there again.
        fleet.leaveNewWork()
        #expect(draft.words == "Something else" && failed.ask.words == "Draw the ring twice")
        fleet.open(failed)
        #expect(draft.words == "Draw the ring twice" && draft.place == .main)
        // Given up in the list while its words are in the field: they stay there.
        fleet.giveUp(failed)
        #expect(draft.words == "Draw the ring twice" && host.projects.starts.isEmpty && draft.again == nil)
    }

    @Test func newWorkBeginsAnewWhileOneThatFailedIsInFront() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let orbit = try item("orbit", on: host)
        let failed = start(StartAsk(words: "Draw the ring"), on: host, in: orbit)
        failed.failure = "That branch is gone."
        host.projects.starts = [failed]
        fleet.open(failed)
        // Beside the list, its page stays in front as New is pressed there.
        fleet.startWorkspace()
        #expect(draft.words.isEmpty && draft.problem == nil && draft.again == nil && fleet.newWork)
        #expect(failed.ask.words == "Draw the ring" && host.projects.starts.count == 1)
        fleet.open(failed)
        fleet.startWork(on: host, in: try item("notes", on: host))
        #expect(draft.words.isEmpty && draft.problem == nil && draft.again == nil)
        draft.words = "Something else"
        // What a person writes stays, however often it is pressed.
        fleet.startWorkspace()
        #expect(draft.words == "Something else")
        // And for its project, where the button names a computer alone.
        fleet.leaveNewWork()
        #expect(host.projects.start(beside: host.selected)?.id.word == "orbit")
        fleet.startWork(on: host)
        #expect(draft.words == "Something else" && draft.source?.id.word == "notes")
    }

    /// New work in another project begins with an empty field, as that one
    /// was last started: what is being written waits for its own, and is
    /// there again with it, or once the other is left or started.
    @Test func whatIsWrittenStaysWithItsProject() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let orbit = try item("orbit", on: host)
        let retry = try item("retry", on: host)
        let notes = try item("notes", on: host)
        fleet.startWork(on: host, in: orbit)
        draft.words = "Fix it"
        draft.files = [Attachment(bytes: Data([1]), name: "a.png")]
        draft.choose(agent: "codex")
        // From the row of a branch of the same project they go on.
        fleet.startWork(on: host, in: retry)
        #expect(draft.words == "Fix it" && draft.row == retry && draft.agent == "codex")
        fleet.startWork(on: host, in: notes)
        #expect(draft.empty && draft.source == notes && draft.agent == nil && draft.typing)
        // Left with nothing written for it.
        fleet.leaveNewWork()
        #expect(draft.words == "Fix it" && draft.files.count == 1 && draft.agent == "codex" && draft.source == retry)
        // Something is written for both: each is there with its project.
        fleet.startWork(on: host, in: notes)
        draft.words = "Write it down"
        fleet.startWork(on: host, in: orbit)
        #expect(draft.words == "Fix it" && draft.files.count == 1 && draft.source == orbit)
        fleet.startWork(on: host, in: notes)
        #expect(draft.words == "Write it down" && draft.files.isEmpty && draft.source == notes)
        // Chosen on the page itself, another project takes them along; a
        // field with nothing in it has those that wait for the one chosen.
        draft.move(to: orbit, on: host.id)
        #expect(draft.words == "Write it down" && draft.source == orbit)
        draft.went(start(draft.ask, on: host, in: orbit), noted: false)
        #expect(draft.words == "Fix it" && draft.source == orbit)
        fleet.startWork(on: host, in: notes)
        #expect(draft.empty)
        draft.move(to: orbit, on: host.id)
        #expect(draft.words == "Fix it" && draft.files.count == 1 && draft.agent == "codex")
        // A start that failed without a word is not given those that wait.
        let failed = start(StartAsk(), on: host, in: notes)
        failed.failure = "No room."
        host.projects.starts = [failed]
        fleet.open(failed)
        draft.move(to: orbit, on: host.id)
        #expect(draft.empty && draft.again === failed && draft.source == orbit)
        fleet.leaveNewWork()
        #expect(draft.words == "Fix it" && failed.ask.words.isEmpty)
    }

    /// So it is with another computer, whose menu names no project. Written
    /// before any project was known, they are for the one that is opened.
    @Test func whatIsWrittenStaysOnItsComputer() throws {
        let (fleet, host) = try window()
        let other = fleet.add(Profile(name: "Loft", endpoint: .init(host: "loft.invalid", user: "me")))
        other.state = .online
        other.projects.take(try list([row("moon", root: "/w/moon")]), on: other)
        let draft = fleet.startDraft
        draft.words = "Half a thought"
        fleet.startWork(on: other)
        #expect(draft.words == "Half a thought" && draft.source?.id.word == "moon")
        fleet.startWork(on: host)
        #expect(draft.empty && draft.computer == host.id && draft.source?.id.word == "orbit")
        draft.words = "Fix it"
        fleet.startWork(on: other)
        #expect(draft.words == "Half a thought" && draft.computer == other.id && draft.source?.id.word == "moon")
        fleet.startWork(on: host)
        #expect(draft.words == "Fix it" && draft.computer == host.id && draft.source?.id.word == "orbit")
    }

    /// What is kept of new work while the app is closed, put back after the test.
    private func keeping(_ test: () async throws -> Void) async throws {
        let key = "start-words"
        let kept = UserDefaults.standard.object(forKey: key)
        defer { UserDefaults.standard.set(kept, forKey: key) }
        UserDefaults.standard.removeObject(forKey: key)
        try await test()
    }
    private var kept: Bool { UserDefaults.standard.object(forKey: "start-words") != nil }

    /// The app opened anew, on the same computer; its list has not come.
    private func reopened(_ host: Computer, after last: Fleet) -> (Fleet, Computer) {
        last.startDraft.close()
        let fleet = Fleet(windows: ProfileWindows())
        let same = fleet.add(host.profile)
        same.state = .online
        fleet.focused = same.id
        fleet.restoreNewWork()
        return (fleet, same)
    }

    @Test func allOfItIsThereTheNextTimeTheAppOpens() async throws {
        try await keeping {
            let (fleet, host) = try window()
            fleet.restoreNewWork()
            let draft = fleet.startDraft
            draft.choose(try item("retry", on: host), on: host.id)
            draft.words = "Half a thought"
            draft.choose(agent: "claude@work")
            draft.chat = false
            draft.model = ModelSelection(id: "claude-haiku-5-5", effort: "high")
            draft.place = .from("topic")

            let (again, same) = reopened(host, after: fleet)
            let back = again.startDraft
            #expect(back.words == "Half a thought" && back.agent == "claude@work" && back.chat == false)
            #expect(
                back.model == ModelSelection(id: "claude-haiku-5-5", effort: "high") && back.place == .from("topic"))
            // For the same project, also before the computer has told its list.
            #expect(StartNow(again).source?.project == "orbit" && back.row?.branch == "topic")
            same.projects.take(try rows(), on: same)
            back.hold(StartNow(again))
            #expect(StartNow(again).source == (try item("retry", on: same)) && back.place == .from("topic"))

            // Two of them: the last written first, then the one before it.
            again.startWork(on: same, in: try item("notes", on: same))
            again.startDraft.words = "Write it down"
            let last = reopened(host, after: again).0.startDraft
            #expect(last.words == "Write it down" && last.source?.project == "notes" && last.place == nil)
            let sent = start(last.ask, on: same, in: try item("notes", on: same))
            last.went(sent, noted: true)
            #expect(last.words == "Half a thought" && last.agent == "claude@work" && last.place == .from("topic"))
            #expect(kept)
            last.done(sent)
            last.words = ""
            #expect(!kept)
        }
    }

    /// What goes with the words is there with them, files alone too, until
    /// it is known that they started.
    @Test func filesAreThereWithTheirWordsTheNextTimeTheAppOpens() async throws {
        try await keeping {
            let (fleet, host) = try window()
            fleet.restoreNewWork()
            let picture = Attachment(bytes: Data([1, 2]), name: "a.png")
            let alone = Attachment(bytes: Data([3]), name: "b.png")
            @MainActor func place(_ file: Moonship.Attachment) -> URL {
                KeptFiles.folder.appending(path: file.id.uuidString)
            }
            @MainActor func there(_ file: Moonship.Attachment) -> Bool {
                KeptFiles.settle()
                ChatOutbox.disk.sync {}
                return FileManager.default.fileExists(atPath: place(file).path)
            }
            fleet.startWork(on: host, in: try item("orbit", on: host))
            fleet.startDraft.words = "Look at this"
            fleet.startDraft.files = [picture]
            fleet.startWork(on: host, in: try item("notes", on: host))
            fleet.startDraft.files = [alone]

            let (again, same) = reopened(host, after: fleet)
            let back = again.startDraft
            #expect(back.words.isEmpty && back.files.map(\.id) == [alone.id] && back.source?.project == "notes")
            same.projects.take(try rows(), on: same)
            again.startWork(on: same, in: try item("orbit", on: same))
            #expect(back.words == "Look at this" && back.files.map(\.bytes) == [picture.bytes])

            // One that is not on this device any more is said on the page.
            #expect(there(picture))
            try FileManager.default.removeItem(at: place(picture))
            let (third, here) = reopened(host, after: again)
            here.projects.take(try rows(), on: here)
            let draft = third.startDraft
            #expect(draft.words == "Look at this" && draft.files.isEmpty)
            #expect(StartNow(third).claim(slow: false) == .missing(KeptFile.gone([KeptFile(picture)])))
            let chosen = Attachment(bytes: picture.bytes, name: "a.png")
            draft.target().add(chosen)
            #expect(StartNow(third).claim(slow: false) == nil)

            let sent = start(draft.ask, on: here, in: try item("orbit", on: here))
            draft.went(sent, noted: false)
            #expect(draft.files.map(\.id) == [alone.id] && there(chosen))
            draft.done(sent)
            #expect(!there(chosen) && kept)
            draft.files = []
            #expect(!kept)
        }
    }

    /// A chat gets its pictures once it is there. The app was closed before
    /// that: they stand in the chat's own field with the words.
    @Test func theFilesOfAStartTheAppWasClosedOverStandInItsChatsField() async throws {
        try await keeping {
            let (fleet, host) = try window()
            fleet.restoreNewWork()
            let orbit = try item("orbit", on: host)
            let picture = Attachment(bytes: Data([1, 2]), name: "a.png")
            let ask = StartAsk(
                words: "Look at this", files: [picture], computer: host.id, source: orbit, agent: "claude", chat: true)
            let sent = Starting(
                StartOrder(
                    computer: host.id, source: orbit, ask: ask, agent: "claude", chat: true, place: .folder, tasks: true
                ), before: ["orbit", "retry", "notes"])
            sent.called = "Look at this"
            fleet.startDraft.went(sent, noted: false)

            let (again, same) = reopened(host, after: fleet)
            let talk = UUID().uuidString
            defer {
                ChatWriting.of(talk).text = ""
                ChatWriting.of(talk).dropFiles()
            }
            same.terminals[7] = Terminal(id: 7, host: same)
            same.layout.chats[7] = talk
            same.projects.take(try grown("Look at this"), on: same)
            for _ in 0..<500 where ChatWriting.of(talk).attached.isEmpty {
                try await Task.sleep(for: .milliseconds(10))
            }
            #expect(ChatWriting.of(talk).text == "Look at this")
            #expect(ChatWriting.of(talk).attached.map(\.bytes) == [picture.bytes])
            #expect(again.startDraft.empty && !kept)
        }
    }

    /// A tablet has several windows: each keeps what is written in it, and
    /// what stood in one that was closed is in the next that opens.
    @Test func eachWindowKeepsItsOwnWords() async throws {
        try await keeping {
            let (_, host) = try window()
            let windows = ProfileWindows()
            @MainActor func open() -> Fleet {
                let fleet = Fleet(windows: windows)
                fleet.focused = fleet.add(host.profile).id
                windows.attach(fleet)
                fleet.started = true
                fleet.restoreNewWork()
                return fleet
            }
            let first = open()
            first.startDraft.words = "In the first"
            let second = open()
            #expect(second.startDraft.words.isEmpty)
            second.startDraft.words = "In the second"
            first.shutdown()
            // The one that stays goes on keeping its own.
            second.startDraft.words = "In the second, longer"
            let third = open()
            #expect(third.startDraft.words == "In the first" && second.startDraft.words == "In the second, longer")
            second.shutdown()
            third.shutdown()
            let anew = open().startDraft
            #expect(anew.words == "In the second, longer")
            anew.words = ""
            anew.settle()
            #expect(anew.words == "In the first")
            anew.words = ""
            #expect(!kept)
        }
    }

    /// Begun before the computer said what it has: what the page shows them
    /// for once it has is with them the next time.
    @Test func whatIsKnownOnlyUnderTheWordsIsKeptToo() async throws {
        try await keeping {
            let (_, host) = try window()
            let (fleet, same) = reopened(host, after: Fleet(windows: ProfileWindows()))
            fleet.startWorkspace()
            fleet.startDraft.words = "Half a thought"
            same.projects.take(try rows(more: #","lastStart":{"profile":"claude@work"}"#), on: same)
            fleet.startDraft.hold(StartNow(fleet))

            let (again, there) = reopened(host, after: fleet)
            there.projects.take(try rows(more: #","lastStart":{"profile":"codex"}"#), on: there)
            #expect(StartNow(again).agent == "claude@work" && again.startDraft.words == "Half a thought")
        }
    }

    /// What the page showed as they were begun is with the words the next
    /// time too, whatever was started meanwhile.
    @Test func whatTheWordsWereBegunWithIsKept() async throws {
        try await keeping {
            let (fleet, host) = try window(more: #","lastStart":{"profile":"claude@work"}"#)
            fleet.restoreNewWork()
            fleet.startWork(on: host, in: try item("orbit", on: host))
            fleet.startDraft.hold(StartNow(fleet))
            fleet.startDraft.words = "Half a thought"

            let (again, same) = reopened(host, after: fleet)
            same.projects.take(try rows(more: #","lastStart":{"profile":"codex"}"#), on: same)
            again.startDraft.hold(StartNow(again))
            #expect(StartNow(again).agent == "claude@work" && again.startDraft.words == "Half a thought")
        }
    }

    /// Sent, and the app closed before the computer answered: it stands in
    /// the list until the computer's own list tells whether it started.
    @Test func aStartTheAppWasClosedOverIsNeitherLostNorSentTwice() async throws {
        try await keeping {
            let (fleet, host) = try window()
            fleet.restoreNewWork()
            let orbit = try item("orbit", on: host)
            @MainActor func send(_ words: String, from fleet: Fleet) throws -> Starting {
                fleet.startDraft.choose(orbit, on: host.id)
                fleet.startDraft.words = words
                let sent = Starting(
                    try #require(StartNow(fleet).order), before: Set(try rows().workspaces.map(\.id.word)))
                fleet.startDraft.went(sent, noted: false)
                return sent
            }
            let sent = try send("Draw the ring", from: fleet)
            // As it is told what the computer is asked for.
            sent.called = "Draw the ring"
            fleet.startDraft.told()
            #expect(fleet.startDraft.words.isEmpty && kept)

            let (again, same) = reopened(host, after: fleet)
            #expect(again.startDraft.words.isEmpty && same.projects.starts.map(\.order.words) == ["Draw the ring"])
            #expect(same.projects.starts.first?.failure == StartUnsure.words)
            // Its words can be sent again where the list does not have it.
            same.projects.take(try rows(), on: same)
            #expect(same.projects.starts.count == 1)
            again.open(try #require(same.projects.starts.first))
            #expect(again.startDraft.words == "Draw the ring" && again.startDraft.problem == StartUnsure.words)
            again.leaveNewWork()
            // It has: nothing is left of it, here and the next time.
            same.projects.take(try grown(), on: same)
            #expect(same.projects.starts.isEmpty && !kept)

            // One that was refused is there as it was, with why.
            same.projects.take(try rows(), on: same)
            let refused = try send("Draw it twice", from: again)
            refused.failure = "No room."
            again.startDraft.told()
            let (third, there) = reopened(host, after: again)
            #expect(there.projects.starts.map(\.failure) == ["No room."])
            there.projects.take(try grown("Draw it twice"), on: there)
            #expect(there.projects.starts.count == 1)
            third.giveUp(try #require(there.projects.starts.first))
            #expect(!kept)
            // Found nowhere for so long that it did not start, it says so.
            there.projects.take(try rows(), on: there)
            let old = try send("Draw it thrice", from: third)
            old.called = "Draw it thrice"
            old.asked = .now - 300
            third.startDraft.told()
            let (fourth, here) = reopened(host, after: third)
            #expect(here.projects.starts.map(\.failure) == [StartUnsure.words])
            fourth.open(try #require(here.projects.starts.first))
            here.projects.take(try rows(), on: here)
            #expect(here.projects.starts.map(\.unsure) == [false] && fourth.startDraft.problem == StartUnsure.never)
            here.projects.take(try grown("Draw it thrice"), on: here)
            #expect(here.projects.starts.map(\.failure) == [StartUnsure.never])
            #expect(fourth.startDraft.words == "Draw it thrice")
            fourth.giveUp(try #require(here.projects.starts.first))
            fourth.startDraft.words = ""

            // One the computer was not asked for yet was never sent.
            _ = try send("Draw it large", from: fourth)
            let (last, end) = reopened(host, after: fourth)
            #expect(end.projects.starts.isEmpty && last.startDraft.words == "Draw it large")
        }
    }

    /// Its words may be meant for another project by now: it is looked for
    /// where it was sent.
    @Test func aStartIsLookedForWhereItWasSent() async throws {
        try await keeping {
            let (fleet, host) = try window()
            fleet.restoreNewWork()
            var ask = StartAsk(words: "Draw the ring", computer: host.id, source: try item("orbit", on: host))
            ask.agent = "codex"
            let lost = Starting(
                StartOrder(
                    computer: host.id, source: try item("orbit", on: host), ask: ask, agent: "codex", place: .folder,
                    tasks: true), before: ["orbit", "retry", "notes"])
            lost.called = "Draw the ring"
            fleet.startDraft.went(lost, noted: false)
            lost.unsure = true
            lost.failure = StartUnsure.words
            host.projects.starts = [lost]
            fleet.open(lost)
            fleet.startDraft.choose(try item("notes", on: host), on: host.id)

            let (again, same) = reopened(host, after: fleet)
            let there = try #require(same.projects.starts.first)
            #expect(there.order.source.project == "orbit" && there.ask.source?.project == "notes")
            // Not what is new in the project they are for now.
            same.projects.take(try grown(root: "/w/notes"), on: same)
            #expect(same.projects.starts.count == 1)
            same.projects.take(try grown(), on: same)
            #expect(same.projects.starts.isEmpty)
            // It started, and the words are there for the other project.
            #expect(again.startDraft.words == "Draw the ring" && again.startDraft.source?.project == "notes")
        }
    }

    /// The projects with one more workspace, called after what was asked.
    private func grown(_ name: String = "Draw the ring", root: String = "/w/orbit", terminals: [Int] = [7]) throws
        -> ProjectCatalog
    {
        try list(
            [
                row("orbit", root: "/w/orbit", branch: "main"),
                row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic"),
                row("notes", root: "/w/notes", git: false),
                row("new", root: root, folder: "/w/trees/new", branch: "ring", name: name, terminals: terminals),
            ])
    }

    @Test func whatAStartMadeIsKnownByItsProjectItsNameAndThatItIsNew() throws {
        let (_, host) = try window()
        let order = start(StartAsk(words: "Draw the ring"), on: host, in: try item("orbit", on: host)).order
        let sent = Starting(order, before: ["orbit", "retry", "notes"])
        // Nothing was asked of the computer yet.
        #expect(sent.listed(in: try grown()) == nil)
        sent.called = "Draw the ring"
        #expect(sent.listed(in: try grown())?.terminals == [7])
        #expect(sent.listed(in: try grown("draw the ring"))?.terminals == [7])
        for other in [
            // Another task's of the same beginning, this app's or anybody's.
            try grown("Draw the ring 2"), try grown("Draw the ring 128"), try grown("Draw the rings"),
            try grown(root: "/w/notes"), try rows(),
        ] { #expect(sent.listed(in: other) == nil) }
        let known = Starting(order, before: ["orbit", "retry", "notes", "new"])
        known.called = "Draw the ring"
        #expect(known.listed(in: try grown()) == nil)
        // Files alone give it no name to know it by.
        let ask = StartAsk(files: [Attachment(bytes: Data([1]), name: "a.png")])
        let files = Starting(
            start(ask, on: host, in: try item("orbit", on: host)).order, before: sent.before)
        files.called = "Workspace 1"
        #expect(files.listed(in: try grown("Workspace 1")) == nil)
    }

    /// The computer is at one start for minutes at most: what its list does
    /// not have after that did not start, and is taken for nothing later.
    @Test func whatTheListDoesNotHaveInTheEndDidNotStart() throws {
        let (_, host) = try window()
        let orbit = try item("orbit", on: host)
        var told = [TerminalID?]()
        @MainActor func lost(_ ask: StartAsk, _ name: String, ago: TimeInterval) -> Starting {
            let sent = Starting(start(ask, on: host, in: orbit).order, before: ["orbit", "retry", "notes"])
            sent.called = name
            sent.asked = .now - ago
            sent.unsure = true
            sent.failure = StartUnsure.words
            sent.came = { told.append($0) }
            return sent
        }
        let ring = StartAsk(words: "Draw the ring")
        let first = lost(ring, "Draw the ring", ago: 20)
        first.look(in: try rows())
        #expect(told.isEmpty && first.waits)
        first.asked = .now - 300
        first.look(in: try rows())
        #expect(told == [nil] && !first.waits)
        // Reached again only by then, the list may have it all the same.
        first.look(in: try grown())
        #expect(told == [nil, 7])
        // Made, and its Terminal is gone: its first message may have reached
        // nobody, and it is there to be looked at.
        first.look(in: try grown(terminals: []))
        // Files alone have no name to know them by, now or then.
        let file = StartAsk(files: [Attachment(bytes: Data([1]), name: "a.png")])
        lost(file, "Workspace 1", ago: 300).look(in: try rows())
        #expect(told.count == 2)
    }

    /// A computer is taken away: what was written for it stays, and starts on
    /// no other one by itself.
    @Test func theWordsOfAComputerThatIsTakenAwayStay() throws {
        let (fleet, host) = try window()
        let other = fleet.add(Profile(name: "Office", endpoint: .init(host: "other.invalid", user: "me")))
        other.state = .online
        other.projects.take(try rows(), on: other)
        let orbit = try item("orbit", on: host)
        func failed(_ words: String) -> Starting {
            let picture = Attachment(bytes: Data([1]), name: "a.png")
            let start = start(
                StartAsk(words: words, files: [picture], computer: host.id, source: orbit), on: host, in: orbit)
            start.failure = "No room."
            return start
        }
        let (ring, square) = (failed("Draw the ring"), failed("Draw the square"))
        host.projects.starts = [ring, square]
        let draft = fleet.startDraft
        draft.choose(orbit, on: host.id)
        draft.words = "Fix the flicker"
        fleet.open(square)

        fleet.synchronize([other.profile])
        // In the field stands what stood there, for a project that is not here.
        #expect(draft.words == "Draw the square" && draft.again == nil && draft.problem == nil)
        #expect(StartNow(fleet).computer === other && StartNow(fleet).source?.project == "orbit")
        #expect(StartNow(fleet).vanished == .computer(of: "orbit") && !StartNow(fleet).ready)
        #expect(StartNow(fleet).scene.step == .chooseProject)
        fleet.leaveNewWork()
        fleet.startWorkspace()
        #expect(draft.words == "Draw the square" && StartNow(fleet).gone)
        draft.choose(try item("notes", on: other), on: other.id)
        #expect(!StartNow(fleet).gone && StartNow(fleet).stays == nil)
        // The others come after it, with what went with them.
        for words in ["Draw the ring", "Fix the flicker"] {
            draft.went(start(draft.ask, on: other, in: try item("notes", on: other)), noted: false)
            #expect(draft.words == words && draft.files.count == (words == "Draw the ring" ? 1 : 0))
        }
        #expect(host.projects.starts.isEmpty)
    }

    /// Opened from the row of a branch, which has a folder of its own, the
    /// project's folder is the project's all the same.
    @Test func workInTheProjectsFolderIsInThatFolder() throws {
        let (fleet, host) = try window()
        let retry = try item("retry", on: host)
        fleet.startWork(on: host, in: retry)
        fleet.startDraft.words = "Fix it"
        fleet.startDraft.place = .folder
        let order = try #require(StartNow(fleet).order)
        #expect(order.place == .folder && order.source.folder == "/w/orbit" && order.ask.source == retry)
        fleet.startDraft.place = .from("topic")
        #expect(StartNow(fleet).order?.source == retry)
        // Known by that branch alone, it has its folder all the same: the
        // start takes it into the list first.
        host.projects.take(
            try list([row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic")]), on: host)
        fleet.startDraft.place = .folder
        #expect(StartNow(fleet).home == nil && StartNow(fleet).place == .folder)
        #expect(StartNow(fleet).order?.source.folder == "/w/trees/retry")
        // A computer that keeps one row for a folder has it for itself.
        host.projects.take(
            try list([row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic")], named: false),
            on: host)
        #expect(!StartNow(fleet).sharesFolder && StartNow(fleet).place == .main)
    }

    /// The page waits for the start whose row was pressed, whatever comes of
    /// the one whose words stood in its field.
    @Test func aPageWaitsForTheStartItWasOpenedFor() throws {
        let (fleet, host) = try window()
        let orbit = try item("orbit", on: host)
        let lost = start(StartAsk(words: "Draw the ring"), on: host, in: orbit)
        lost.unsure = true
        lost.failure = StartUnsure.words
        let next = start(StartAsk(words: "Fix it"), on: host, in: orbit)
        host.projects.starts = [lost, next]
        fleet.open(lost)
        #expect(fleet.startDraft.again === lost && fleet.startDraft.words == "Draw the ring")
        fleet.open(next)
        #expect(fleet.startDraft.sent === next && fleet.startDraft.again == nil && lost.ask.words == "Draw the ring")
        #expect(!fleet.startDraft.came(lost, open: true) && fleet.startDraft.sent === next)
    }

    @Test func aFirstMessageThatDidNotReachItsChatIsInItsFieldAgain() throws {
        let (_, host) = try window()
        let terminal = Terminal(id: 5, host: host)
        let feed = terminal.chatFeed()
        defer {
            UserDefaults.standard.removeObject(forKey: "chat-draft-talk")
            ChatWriting.of("talk").dropFiles()
        }
        feed.draft = "And then"
        feed.writeAgain("Look at this", files: [Attachment(bytes: Data([1]), name: "a.png")], chat: "talk")
        #expect(feed.draft == "Look at this\n\nAnd then" && feed.attached.map(\.name) == ["a.png"])
        #expect(UserDefaults.standard.string(forKey: "chat-draft-talk") == "Look at this\n\nAnd then")
        // Where the chat never came they are next in the field of new work.
        let draft = StartDraft()
        draft.words = "Being written"
        draft.giveBack(StartAsk(words: "Look at this"), open: false)
        #expect(draft.words == "Being written")
        draft.went(start(draft.ask, on: host, in: try item("orbit", on: host)), noted: false)
        #expect(draft.words == "Look at this")
        // In the empty field of a page about their project; about another one, once that is left.
        let orbit = try item("orbit", on: host)
        draft.went(start(draft.ask, on: host, in: orbit), noted: false)
        draft.choose(orbit, on: host.id)
        draft.giveBack(StartAsk(words: "Look at this", computer: host.id, source: orbit), open: true)
        #expect(draft.words == "Look at this")
        draft.went(start(draft.ask, on: host, in: try item("orbit", on: host)), noted: false)
        draft.giveBack(StartAsk(words: "And at that"), open: true)
        #expect(draft.words.isEmpty)
        draft.settle()
        #expect(draft.words == "And at that")
    }

    @Test func wordsPutAsideComeBackAsTheyWereChosenFor() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        draft.choose(try item("orbit", on: host), on: host.id)
        draft.words = "Fix the flicker"
        draft.choose(agent: "claude@work")
        draft.chat = false
        draft.model = ModelSelection(id: "claude-haiku-5-5")
        draft.place = .from("topic")
        fleet.startWork(on: host, in: try item("notes", on: host))
        draft.words = "Write it down"
        // Its computer notes what it started: that is for an empty field.
        draft.went(start(draft.ask, on: host, in: try item("notes", on: host)), noted: true)
        #expect(draft.words == "Fix the flicker" && draft.agent == "claude@work" && draft.chat == false)
        #expect(draft.model?.id == "claude-haiku-5-5" && draft.place == .from("topic"))
        draft.went(start(draft.ask, on: host, in: try item("orbit", on: host)), noted: true)
        #expect(
            draft.words.isEmpty && draft.agent == nil && draft.chat == nil && draft.model == nil && draft.place == nil)
    }

    /// A photo from iCloud may take a while: its words wait for it, and it
    /// goes with them alone, wherever they are by then.
    @Test func aPictureStillReadGoesWithTheWordsItWasPickedFor() async throws {
        let (fleet, host) = try window()
        host.bridge = Bridge(send: { _ in }, stop: {})
        let draft = fleet.startDraft
        fleet.startWork(on: host, in: try item("orbit", on: host))
        draft.choose(agent: "claude")
        draft.words = "Look at this"
        #expect(StartNow(fleet).ready)
        struct Unreadable: LocalizedError { var errorDescription: String? { "No such photo." } }
        let (loaded, finish) = AsyncStream<Void>.makeStream()
        var read = false
        draft.target().take([
            {
                for await _ in loaded { break }
                read = true
                return Attachment(bytes: Data([1]), name: "late.png")
            }
        ])
        #expect(draft.reading == 1 && !StartNow(fleet).ready && !draft.empty)
        // The words of another project come: the picture is not theirs.
        fleet.startWork(on: host, in: try item("notes", on: host))
        #expect(draft.reading == 0)
        finish.yield()
        for _ in 0..<200 where !read { try await Task.sleep(for: .milliseconds(5)) }
        #expect(read && draft.files.isEmpty)
        fleet.leaveNewWork()
        // It may come to them a moment after it was read.
        for _ in 0..<200 where draft.files.isEmpty { try await Task.sleep(for: .milliseconds(5)) }
        #expect(draft.words == "Look at this" && draft.files.map(\.name) == ["late.png"] && draft.reading == 0)

        // One that can't be read says so, also where another came after it.
        draft.target().take([{ throw Unreadable() }, { Attachment(bytes: Data([2]), name: "b.png") }])
        for _ in 0..<200 where draft.problem == nil { try await Task.sleep(for: .milliseconds(5)) }
        #expect(draft.problem == "No such photo." && draft.files.map(\.name) == ["late.png", "b.png"])
        #expect(draft.reading == 0)

        // One that never comes is given up, and does not come later.
        let (never, end) = AsyncStream<Void>.makeStream()
        read = false
        draft.target().take([
            {
                for await _ in never { break }
                read = true
                return Attachment(bytes: Data([3]), name: "c.png")
            }
        ])
        #expect(draft.reading == 1)
        draft.stopReading()
        #expect(draft.reading == 0 && StartNow(fleet).ready)
        end.yield()
        for _ in 0..<200 where !read { try await Task.sleep(for: .milliseconds(5)) }
        #expect(draft.files.map(\.name) == ["late.png", "b.png"] && draft.reading == 0)
    }

    @Test func aChatsWordsWaitForThePictureStillReadToo() async throws {
        let (_, host) = try window()
        let feed = Terminal(id: 5, host: host).chatFeed()
        let (loaded, finish) = AsyncStream<Void>.makeStream()
        let late = {
            for await _ in loaded { break }
            return Attachment(bytes: Data([1]), name: "late.png")
        }
        feed.target().take([late])
        #expect(feed.reading == 1 && feed.attached.isEmpty)
        finish.yield()
        for _ in 0..<200 where feed.reading > 0 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(feed.reading == 0 && feed.attached.map(\.name) == ["late.png"])
        feed.target().take([late])
        feed.stopReading()
        #expect(feed.reading == 0)
        finish.finish()
        try await Task.sleep(for: .milliseconds(50))
        #expect(feed.reading == 0 && feed.attached.count == 1)
    }

    // MARK: Its answer

    /// A window whose computer answers from a script.
    func scripted(_ answers: [String: ([String]) -> String?]) async throws -> (Fleet, ScriptedComputer) {
        let fleet = Fleet(windows: ProfileWindows())
        // Its window is in front: what opens may come there by itself.
        fleet.started = true
        fleet.locked = false
        fleet.scene(.active)
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        fleet.focused = host.id
        return (fleet, try await ScriptedComputer(answers, host: host))
    }

    /// What it lists: a project without Git, so that nothing is asked of its
    /// branches, and with `more` what was started there since.
    func listed(_ more: String...) -> String {
        #"""
        {"version":1,"workspaces":[\#(([row("notes", root: "/w/notes", git: false, shared: !more.isEmpty, terminals: [1])] + more).joined(separator: ","))],
        "agents":["claude","codex"],"workspaceTasks":true,"taskAgents":["claude","codex"],"chatAgents":["claude"],
        "sharedWorkspaces":true}
        """#
    }

    @Test func aStartWhoseAnswerIsLostIsFoundInTheListAndNotSentAgain() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        let draft = fleet.startDraft
        fleet.startWorkspace()
        draft.choose(agent: "codex")
        draft.words = "Draw the ring"
        fleet.sendNewWork()
        #expect(draft.words.isEmpty && StartNow(fleet).claim(slow: false) == .sent)
        try await computer.until { !computer.asked("share").isEmpty }
        // The line ends: nobody knows whether it started. The words are there
        // again, and what is said of them is true.
        computer.stop()
        try await computer.until { host.projects.starts.first?.unsure == true }
        #expect(fleet.newWork && draft.sent == nil && draft.words == "Draw the ring")
        #expect(draft.problem == StartUnsure.words && host.projects.starts.first?.failure == StartUnsure.words)

        // Reached again it lists it: the page that waits goes in.
        host.projects.disconnect()
        host.terminals[7] = Terminal(id: 7, host: host)
        let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [7])
        let again = try await ScriptedComputer(["list": { _ in listed(ring) }], host: host)
        defer { again.stop() }
        #expect(host.projects.starts.isEmpty && draft.words.isEmpty && draft.problem == nil)
        #expect(draft.sent?.made == 7 || !fleet.newWork)
        try await again.until { !fleet.newWork }
        #expect(host.selected == 7 && again.asked("share").isEmpty)
    }

    /// What starts in a project's own folder has one row from the moment it is
    /// sent: the start's, for as long as its computer lists the work without the
    /// Terminal it runs in, which over a slow way takes seconds.
    @Test func aStartHasItsRowUntilTheListHasItsTerminal() async throws {
        var terminals = [Int]()
        let (fleet, computer) = try await scripted([
            "list": { _ in
                listed(
                    row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: terminals))
            },
            "share": { _ in #"{"version":1,"terminal":7}"# },
        ])
        defer {
            computer.stop()
            fleet.shutdown()
        }
        let host = computer.host
        func rows() -> [String] {
            let drawers = fleet.drawers(of: [host])
            let page = ListPage(drawers, ListOrder.fresh(drawers))
            return page.rows.filter(\.kind.isWork).map { page.look($0).name }
        }
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { host.projects.starts.first?.made == 7 }
        let since = ContinuousClock.now
        while since.duration(to: .now) < .seconds(2.6) {
            try #require(host.projects.starts.count == 1 && rows() == ["Draw the ring"], "\(since.duration(to: .now))")
            try await Task.sleep(for: .milliseconds(100))
        }
        terminals = [7]
        host.terminals[7] = Terminal(id: 7, host: host)
        host.layout.rows = [.terminal(1), .terminal(7)]
        host.projects.refresh(on: host)
        try await computer.until { host.projects.starts.isEmpty }
        #expect(rows() == ["Draw the ring"])
    }

    /// Words changed since are the person's: they stay to be sent, though
    /// those before them were started.
    @Test func wordsChangedAfterALostAnswerStay() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { !computer.asked("share").isEmpty }
        computer.stop()
        try await computer.until { host.projects.starts.first?.unsure == true }
        fleet.startDraft.words = "Draw the ring twice"
        host.projects.disconnect()
        let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [7])
        let again = try await ScriptedComputer(["list": { _ in listed(ring) }], host: host)
        defer { again.stop() }
        #expect(host.projects.starts.isEmpty && fleet.startDraft.again == nil)
        #expect(fleet.newWork && fleet.startDraft.sent == nil && fleet.startDraft.words == "Draw the ring twice")
        #expect(fleet.startDraft.problem == nil)

        // So do those changed in its row, with the page left since.
        let left = Starting(
            start(StartAsk(words: "Fix it"), on: host, in: try #require(host.projects.start())).order)
        left.ask.words = "Fix it well"
        fleet.leaveNewWork()
        #expect(!fleet.startDraft.came(left, open: false))
        #expect(fleet.startDraft.words == "Draw the ring twice")
        fleet.startDraft.words = ""
        fleet.startDraft.settle()
        #expect(fleet.startDraft.words == "Fix it well")
        // A picture picked for them since, and still being read, is a change too.
        fleet.startDraft.words = ""
        left.ask = left.order.ask
        #expect(!fleet.startDraft.came(left, open: false) && fleet.startDraft.empty)
        left.ask.reading = 1
        #expect(!fleet.startDraft.came(left, open: false) && fleet.startDraft.words == "Fix it")
    }

    /// The words of a start nobody answered for are chosen for someone else
    /// by now: it is there after all, and they stay with what was chosen.
    @Test func whatWasChosenAfterALostAnswerStays() async throws {
        for change in 0..<3 {
            let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
            let host = computer.host
            let draft = fleet.startDraft
            fleet.startWorkspace()
            draft.choose(agent: "codex")
            draft.words = "Draw the ring"
            fleet.sendNewWork()
            try await computer.until { !computer.asked("share").isEmpty }
            computer.stop()
            try await computer.until { host.projects.starts.first?.unsure == true }
            switch change {
            case 0: draft.choose(agent: "claude")
            case 1: draft.model = ModelSelection(id: "gpt-6")
            default: draft.choose(ProjectWorkspace(kept: Self.other), on: host.id)
            }
            host.projects.disconnect()
            let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [7])
            let again = try await ScriptedComputer(["list": { _ in listed(ring) }], host: host)
            defer { again.stop() }
            #expect(host.projects.starts.isEmpty && draft.again == nil && draft.problem == nil)
            #expect(fleet.newWork && draft.sent == nil && draft.words == "Draw the ring")
            #expect(draft.agent == (change == 0 ? "claude" : "codex"))
        }
    }
    private static let other = Data(
        #"{"id":"other","root":"/w/other","project":"other","name":"other","folder":"/w/other","branch":"","git":false,"terminals":[]}"#
            .utf8)

    /// Two tasks that begin with the same words, and both answers are lost:
    /// what the list has is the one's it was made for, and the other keeps
    /// its words.
    @Test func twoTasksOfOneBeginningAreToldApart() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        let tasks = ["the settings page", "the documents list"].map { "Fix the crash when opening " + $0 }
        for words in tasks {
            fleet.startWorkspace()
            fleet.startDraft.choose(agent: "codex")
            fleet.startDraft.words = words
            fleet.sendNewWork()
        }
        try await computer.until { computer.asked("share").count == 2 }
        let names = computer.asked("share").map { $0[2] }
        #expect(names == ["Fix the crash when opening", "Fix the crash when opening 2"])
        computer.stop()
        try await computer.until { host.projects.starts.map(\.unsure) == [true, true] }
        fleet.leaveNewWork()
        host.projects.disconnect()
        let second = row("new", root: "/w/notes", git: false, name: names[1], shared: true, terminals: [8])
        let again = try await ScriptedComputer(["list": { _ in listed(second) }], host: host)
        defer { again.stop() }
        #expect(host.projects.starts.map(\.ask.words) == [tasks[0]])
    }

    private static let inUse = "That name is already in use here. Choose another workspace name."

    /// Two sent at once: where the first is refused its name, it goes on past
    /// the one the second has by then.
    @Test func aNameTriedNextIsNoOtherStartsByThen() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        defer { computer.stop() }
        for words in ["Fix it", "Fix it\nWell"] {
            fleet.startWorkspace()
            fleet.startDraft.choose(agent: "codex")
            fleet.startDraft.words = words
            fleet.sendNewWork()
        }
        try await computer.until { computer.asked("share").count == 2 }
        computer.answers["share"] = { $0[2] == "Fix it" ? Self.inUse : nil }
        computer.release()
        try await computer.until { computer.asked("share").count == 3 }
        #expect(computer.asked("share").map { $0[2] } == ["Fix it", "Fix it 2", "Fix it 3"])
    }

    /// Sent, and the answer is lost while the computer is at it: the same
    /// words sent once more wait for what they started the first time.
    @Test func whatIsSentOnceMoreGoesIntoWhatTheFirstStarted() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        let draft = fleet.startDraft
        fleet.startWorkspace()
        draft.choose(agent: "codex")
        draft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { !computer.asked("share").isEmpty }
        computer.stop()
        try await computer.until { host.projects.starts.first?.unsure == true }
        host.projects.disconnect()
        host.terminals[7] = Terminal(id: 7, host: host)

        // The computer has the name, and its list does not yet.
        let again = try await ScriptedComputer(
            ["list": { _ in listed() }, "share": { _ in Self.inUse }], host: host)
        #expect(draft.words == "Draw the ring" && host.projects.starts.count == 1)
        fleet.sendNewWork()
        try await again.until { !again.asked("share").isEmpty }
        let read = again.asked("list").count
        try await again.until { again.asked("list").count > read + 1 }
        #expect(StartNow(fleet).claim(slow: false) == .sent && host.projects.starts.map(\.failure) == [nil])
        // The line ends once more: nobody knows still.
        again.stop()
        try await again.until { host.projects.starts.first?.unsure == true }
        #expect(draft.words == "Draw the ring" && draft.problem == StartUnsure.words)
        host.projects.disconnect()

        let last = try await ScriptedComputer(
            ["list": { _ in listed() }, "share": { _ in Self.inUse }], host: host)
        defer { last.stop() }
        fleet.sendNewWork()
        try await last.until { !last.asked("share").isEmpty }
        let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [7])
        last.answers["list"] = { _ in listed(ring) }
        try await last.until { !fleet.newWork }
        #expect(
            host.selected == 7
                && (again.asked("share") + last.asked("share")).map { $0[2] } == ["Draw the ring", "Draw the ring"])
        #expect(draft.empty)
    }

    /// The name is something else's: the computer had time enough for the
    /// first, and does not list it. Then the next name is asked for.
    @Test func whatIsSentOnceMoreTakesAnotherNameInTheEnd() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { !computer.asked("share").isEmpty }
        computer.stop()
        try await computer.until { host.projects.starts.first?.unsure == true }
        host.projects.disconnect()
        let again = try await ScriptedComputer(
            ["list": { _ in listed() }, "share": { $0[2] == "Draw the ring" ? Self.inUse : "No room." }], host: host)
        defer { again.stop() }
        try #require(host.projects.starts.first).asked = .now - Starting.longest + 0.5
        fleet.sendNewWork()
        try await again.until { fleet.startDraft.problem == "No room." }
        #expect(again.asked("share").map { $0[2] } == ["Draw the ring", "Draw the ring 2"])
        #expect(host.projects.starts.map(\.unsure) == [false])
    }

    /// A start nobody answered for is given up, or its window closed: what
    /// begins with the same words does not take the name it may come up under.
    @Test func aNameWaitsForItsStart() async throws {
        try await keeping {
            for closed in [false, true] {
                let windows = ProfileWindows()
                @MainActor func open(_ profile: Profile) -> (Fleet, Computer) {
                    let fleet = Fleet(windows: windows)
                    windows.attach(fleet)
                    fleet.started = true
                    fleet.locked = false
                    fleet.scene(.active)
                    let host = fleet.add(profile)
                    fleet.focused = host.id
                    fleet.restoreNewWork()
                    return (fleet, host)
                }
                @MainActor func send(_ words: String, from fleet: Fleet) {
                    fleet.startWorkspace()
                    fleet.startDraft.choose(agent: "codex")
                    fleet.startDraft.words = words
                    fleet.sendNewWork()
                }
                let profile = Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me"))
                let (first, host) = open(profile)
                let (second, other) = open(profile)
                let computer = try await ScriptedComputer(
                    [
                        "list": { _ in listed() },
                        "share": { _ in "The result is uncertain. Refresh before trying again." },
                    ],
                    host: host)
                let there = try await ScriptedComputer(
                    ["list": { _ in listed() }, "share": { _ in "No room." }], host: other)
                defer {
                    computer.stop()
                    there.stop()
                }
                send("Draw the ring\nOnce", from: first)
                try await computer.until { host.projects.starts.first?.unsure == true }
                let lost = try #require(host.projects.starts.first)
                if closed { first.shutdown() } else { first.giveUp(lost) }
                send("Draw the ring\nTwice", from: second)
                try await there.until { second.startDraft.problem == "No room." }
                #expect(there.asked("share").map { $0[2] } == ["Draw the ring 2"], "\(closed)")
                guard !closed else {
                    second.shutdown()
                    continue
                }
                // After so long it comes up no more.
                lost.asked = .now - 300
                second.sendNewWork()
                try await there.until { there.asked("share").count == 2 && second.startDraft.sent == nil }
                #expect(there.asked("share").last?[2] == "Draw the ring")
                first.shutdown()
                second.shutdown()
                UserDefaults.standard.removeObject(forKey: "start-words")
            }
        }
    }

    @Test func onlyWhatTheComputerRefusedIsSaidNotToHaveStarted() async throws {
        var says = ""
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in says }])
        defer { computer.stop() }
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        for (words, unsure) in [
            ("No room.", false),
            // It took too long over it, and may have done it all the same.
            ("Could not confirm the change. Refresh and check this computer before trying again.", true),
            ("The result is uncertain. Refresh before trying again.", true),
        ] {
            says = words
            fleet.sendNewWork()
            try await computer.until { computer.host.projects.starts.first?.failure != nil }
            #expect(computer.host.projects.starts.map(\.unsure) == [unsure])
            #expect(fleet.startDraft.problem == (unsure ? StartUnsure.words : words))
        }
        #expect(computer.asked("share").count == 3)
    }

    /// The same words sent twice, and the line ends: what the list then has
    /// is one start's, and the other keeps its words until it has its own.
    @Test func aWorkspaceAnswersForOneStartAlone() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in nil }])
        let host = computer.host
        for _ in 0..<2 {
            fleet.startWorkspace()
            fleet.startDraft.choose(agent: "codex")
            fleet.startDraft.words = "Draw the ring"
            fleet.sendNewWork()
        }
        try await computer.until { computer.asked("share").count == 2 }
        computer.stop()
        try await computer.until { host.projects.starts.map(\.unsure) == [true, true] }
        host.projects.disconnect()
        for id in [7, 8] as [TerminalID] { host.terminals[id] = Terminal(id: id, host: host) }
        func ring(_ id: String, _ name: String, _ terminal: Int) -> String {
            row(id, root: "/w/notes", git: false, name: name, shared: true, terminals: [terminal])
        }
        let again = try await ScriptedComputer(
            ["list": { _ in listed(ring("new", "Draw the ring", 7)) }], host: host)
        defer { again.stop() }
        #expect(host.projects.starts.count == 1 && fleet.startDraft.again === host.projects.starts.first)
        #expect(fleet.newWork && fleet.startDraft.sent == nil && fleet.startDraft.words == "Draw the ring")
        again.answers["list"] = { _ in listed(ring("new", "Draw the ring", 7), ring("next", "Draw the ring 2", 8)) }
        host.projects.refresh(on: host)
        try await again.until { !fleet.newWork }
        #expect(host.projects.starts.isEmpty && host.selected == 8)
    }

    /// One was answered, and the list has not come since: what it made is
    /// not taken for the next one's, whose answer is lost.
    @Test func whatWasAnsweredIsNoOtherStarts() async throws {
        var answers = [#"{"version":1,"terminal":7}"#]
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "share": { _ in answers.isEmpty ? nil : answers.removeFirst() },
        ])
        let host = computer.host
        host.terminals[7] = Terminal(id: 7, host: host)
        host.layout.rows = [.terminal(1), .terminal(7)]
        func send() {
            fleet.startWorkspace()
            fleet.startDraft.choose(agent: "codex")
            fleet.startDraft.words = "Draw the ring"
            fleet.sendNewWork()
        }
        send()
        try await computer.until { host.selected == 7 }
        // However long the list takes to have it.
        host.projects.starts = []
        send()
        try await computer.until { computer.asked("share").count == 2 }
        computer.stop()
        try await computer.until { host.projects.starts.contains(where: \.unsure) }
        host.projects.disconnect()
        let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [7])
        let again = try await ScriptedComputer(["list": { _ in listed(ring) }], host: host)
        defer { again.stop() }
        #expect(host.projects.starts.contains(where: \.unsure) && fleet.startDraft.words == "Draw the ring")
        #expect(host.projects.given["/w/notes"]?.isEmpty == true)
    }

    /// Started anew, a computer counts its Terminals from the first again: a
    /// first message still on its way goes to no other chat of that number.
    @Test func aFirstMessageGoesToNoChatOfAComputerStartedAnew() async throws {
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "share": { _ in #"{"version":1,"terminal":7}"# },
        ])
        defer { computer.stop() }
        let host = computer.host
        host.profile.keeper = Data(repeating: 1, count: 12)
        fleet.startWorkspace()
        let draft = fleet.startDraft
        draft.choose(agent: "claude")
        draft.chat = true
        draft.words = "Look at this"
        draft.files = [Attachment(bytes: Data([1]), name: "a.png")]
        #expect(StartNow(fleet).order?.byLine == true)
        fleet.sendNewWork()
        try await computer.until { host.projects.starts.first?.made == 7 }
        host.profile.keeper = Data(repeating: 2, count: 12)
        try await computer.until { fleet.notice != nil && draft.sent == nil }
        #expect(fleet.newWork && draft.words == "Look at this" && draft.files.map(\.name) == ["a.png"])
    }

    /// A name that was taken meanwhile is passed over, as the window passes
    /// over it.
    @Test func aTakenNameIsPassedOver() async throws {
        var answers = [
            "That name is already in use here. Choose another workspace name.",
            "This branch or folder already exists. Choose another name.", "No room.",
        ]
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "share": { _ in answers.removeFirst() },
        ])
        defer { computer.stop() }
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "")
        fleet.startDraft.words = "Logs"
        fleet.sendNewWork()
        try await computer.until { computer.host.projects.starts.first?.failure != nil }
        #expect(computer.asked("share").map { $0[2] } == ["Logs", "Logs 2", "Logs 3"])
        #expect(fleet.startDraft.problem == "No room.")
    }

    /// More than an agent is started with goes to a chat as a message of its
    /// own; an agent in a Terminal says why it cannot.
    @Test func wordsTooLongToStartWith() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }, "share": { _ in "No room." }])
        defer { computer.stop() }
        fleet.startWorkspace()
        let draft = fleet.startDraft
        draft.choose(agent: "codex")
        draft.words = "Read this log.\n" + String(repeating: "x", count: StartOrder.longest)
        #expect(!StartNow(fleet).ready)
        #expect(
            StartNow(fleet).claim(slow: false)
                == .stays(String(localized: "That is too long for a first message. Shorten it.")))
        draft.choose(agent: "claude")
        draft.chat = false
        #expect(
            StartNow(fleet).stays
                == String(
                    localized: "That is too long for a first message. Shorten it, or start it as a chat."))
        draft.chat = true
        #expect(StartNow(fleet).ready && StartNow(fleet).order?.byLine == true)
        fleet.sendNewWork()
        try await computer.until { computer.host.projects.starts.first?.failure != nil }
        // Named here, since the computer does not get its words.
        #expect(
            computer.asked("share").map { Array($0.dropFirst(2)) } == [["Read this log", "--agent", "chat:claude"]])
    }

    /// A chat's first message with its pictures waits for the computer to be
    /// reached again; only one that is reached can take too long.
    @Test func aFirstMessageEndsWhereNothingAnswers() async throws {
        let began = ContinuousClock.now
        var reached: Bridge?
        Task {
            try? await Task.sleep(for: .milliseconds(400))
            reached = Bridge(send: { _ in }, stop: {})
        }
        await #expect(throws: (any Error).self) {
            try await ChatFirstMessage.send("Hi", files: [], to: 5, within: .milliseconds(300)) { reached }
        }
        // Reached after 400, and 300 from then on.
        #expect(ContinuousClock.now - began > .milliseconds(550))
        // Where the chat is not to be had any more it ends at once.
        await #expect(throws: BridgeFailure.self) {
            try await ChatFirstMessage.send("Hi", files: [], to: 5) { throw BridgeFailure.ended }
        }
        // What still waits for an answer then ends too.
        let session = ChatSession(terminal: 5, app: "test", by: "Test")
        Task {
            while session.waiting.isEmpty { try? await Task.sleep(for: .milliseconds(5)) }
            session.giveUp(ChatFailure.none)
        }
        await #expect(throws: (any Error).self) { try await session.request(["do": "send", "text": "Hi"]) }
        #expect(session.waiting.isEmpty)
    }

    /// What came of a start nobody answered for may be another one's of the
    /// same name: a first message goes behind nothing that was said there.
    @Test func aFirstMessageGoesIntoNoChatThatHasBegun() async throws {
        let (_, computer) = try await scripted(["list": { _ in listed() }])
        defer { computer.stop() }
        computer.chats[5] = [
            #"{"hello":1,"epoch":"e"}"#, #"{"n":1,"set":[{"id":"a","kind":"user","at":1,"text":"Hello"}]}"#,
            #"{"ready":true,"n":1}"#,
        ]
        await #expect(throws: ChatBegun.self) {
            try await ChatFirstMessage.send("Look at this", files: [], to: 5, first: true) { computer.host.bridge }
        }
        // A setup's step and the question of trust stand in it before that.
        computer.chats[6] = [
            #"{"hello":1,"epoch":"e"}"#,
            #"{"n":1,"set":[{"id":"setup","kind":"step","turn":null,"verb":"run","state":"doing","at":1}]}"#,
            #"{"n":2,"set":[{"id":"trust-1","kind":"ask","of":"allow","trust":true,"state":"open","at":2}]}"#,
            #"{"ready":true,"n":2}"#,
        ]
        let sending = Task {
            try await ChatFirstMessage.send("Look at this", files: [], to: 6, first: true) {
                if Task.isCancelled { throw BridgeFailure.ended }
                return computer.host.bridge
            }
        }
        try await computer.until { computer.written[6]?.contains("Look at this") == true }
        sending.cancel()
    }

    private static let talk = Conversation(
        agent: "codex", id: "a", title: "Fix the list", folder: "/w/notes", used: 0, chat: false, running: false,
        terminal: nil)

    /// A window whose session 1 is in front, and whose computer opens 7 for
    /// a conversation once it is released.
    private func resuming() async throws -> (Fleet, ScriptedComputer) {
        let (fleet, computer) = try await scripted([
            "list": { _ in listed() }, "resume": { _ in nil }, "open": { _ in nil }, "share": { _ in nil },
        ])
        let host = computer.host
        host.select(1)
        host.terminals[7] = Terminal(id: 7, host: host)
        host.layout.rows = [.terminal(1), .terminal(7)]
        return (fleet, computer)
    }
    private func open(_ word: String, on computer: ScriptedComputer) async throws {
        computer.answers[word] = { _ in #"{"version":1,"terminal":7}"# }
        computer.release()
        computer.answers[word] = { _ in nil }
        try await computer.until { computer.host.workspaceOpening == nil }
    }

    /// A conversation pressed on the page of new work does not come over what
    /// the person writes, chooses or opens there after all.
    @Test func aConversationComesOverNothingDoneSince() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        let draft = fleet.startDraft
        fleet.startWorkspace()
        let done: [() throws -> Void] = [
            { draft.words = "Something else" }, { draft.choose(agent: "codex") }, { draft.chat = false },
            { draft.model = ModelSelection(id: "gpt-6") }, { draft.place = .main },
            { draft.choose(ProjectWorkspace(kept: Self.other), on: host.id) },
            // A picker for files, the keyboard, New once more.
            { _ = draft.target() }, { draft.types(true) }, { fleet.startWorkspace() },
        ]
        for (at, act) in done.enumerated() {
            fleet.resumeFromNewWork(Self.talk, on: host, chat: nil) { _ in }
            try await computer.until { computer.asked("resume").count == at + 1 }
            try act()
            try await open("resume", on: computer)
            #expect(fleet.newWork && host.selected == 1, "\(at)")
        }
        // What the page does by itself keeps nothing back, nor what the field
        // corrects as the keyboard goes; that is for its own words alone.
        draft.choose(host.projects.start(), on: host.id)
        draft.typing = true
        draft.write("Something els", for: draft.id)
        fleet.resumeFromNewWork(Self.talk, on: host, chat: nil) { _ in }
        try await computer.until { computer.asked("resume").count == done.count + 1 }
        draft.write("Something else", for: draft.id)
        draft.write("Something other", for: UUID())
        draft.hold(StartNow(fleet))
        try await open("resume", on: computer)
        #expect(!fleet.newWork && host.selected == 7 && draft.words == "Something else")
    }

    /// Pressed once more while it opens behind the page, a row comes in
    /// front after all; another one beside it says that it cannot now.
    @Test func aRowPressedOnceMoreComesInFront() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        let notes = try #require(host.projects.start())
        fleet.expanded = true
        fleet.startWorkspace()
        fleet.openProject(notes, on: host)
        try await computer.until { computer.asked("open").count == 1 }
        fleet.startDraft.words = "Something else"
        #expect(host.opensBehind)
        fleet.openProject(try #require(ProjectWorkspace(kept: Self.other)), on: host)
        #expect(host.opensBehind && fleet.notice == WorkspaceIssue.busy.localizedDescription)
        fleet.notice = nil
        fleet.openProject(notes, on: host)
        #expect(fleet.notice == nil)
        try await open("open", on: computer)
        #expect(!fleet.newWork && host.selected == 7 && computer.asked("open").count == 1)
        #expect(fleet.startDraft.words == "Something else")
    }

    /// The list stands beside the page on a wide screen: a session asked for
    /// there comes in front, unless the person goes on with new work.
    @Test func aRowPressedBesideThePageIsWhatComesNext() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        let notes = try #require(host.projects.start())
        fleet.expanded = true
        fleet.startWorkspace()
        fleet.openProject(notes, on: host)
        try await computer.until { computer.asked("open").count == 1 }
        fleet.startWorkspace()
        try await open("open", on: computer)
        #expect(fleet.newWork && host.selected == 1)

        // Sent, then a row pressed: the start goes on in the list.
        host.terminals[9] = Terminal(id: 9, host: host)
        host.layout.rows.append(.terminal(9))
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { computer.asked("share").count == 1 }
        fleet.openProject(notes, on: host)
        try await computer.until { computer.asked("open").count == 2 }
        computer.answers["share"] = { _ in #"{"version":1,"terminal":9}"# }
        computer.release()
        try await computer.until { host.projects.starts.first?.made == 9 }
        try await Task.sleep(for: .milliseconds(300))
        #expect(fleet.newWork && host.selected == 1)
        try await open("open", on: computer)
        #expect(!fleet.newWork && host.selected == 7)
    }

    /// Where that row cannot be opened, the page goes into its start.
    @Test func aPageGoesIntoItsStartWhereTheRowPressedSinceDoesNotOpen() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        fleet.expanded = true
        fleet.startWorkspace()
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        fleet.sendNewWork()
        try await computer.until { computer.asked("share").count == 1 }
        fleet.openProject(try #require(host.projects.start()), on: host)
        try await computer.until { computer.asked("open").count == 1 }
        computer.answers["share"] = { _ in #"{"version":1,"terminal":7}"# }
        computer.answers["open"] = { _ in "No room." }
        computer.release()
        try await computer.until { !fleet.newWork }
        #expect(host.selected == 7 && fleet.notice == "No room.")
    }

    /// Back at the list on a narrow screen the page stays a moment longer: a
    /// row pressed by then opens all the same.
    @Test func aRowPressedJustAfterThePageWasLeftOpens() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        fleet.compactColumn = .sidebar
        fleet.startWork(on: host)
        fleet.compactColumn = .sidebar
        #expect(fleet.newWork)
        fleet.openProject(try #require(host.projects.start()), on: host)
        try await computer.until { !fleet.newWork && !computer.asked("open").isEmpty }
        try await open("open", on: computer)
        #expect(host.selected == 7 && fleet.showsDetail)
    }

    /// A start is there after all just as a conversation was pressed on the
    /// page that has its words: the page goes to the conversation.
    @Test func aStartFoundComesOverNoConversationPressedBefore() async throws {
        let (fleet, computer) = try await resuming()
        defer { computer.stop() }
        let host = computer.host
        let notes = try #require(host.projects.start())
        host.terminals[9] = Terminal(id: 9, host: host)
        host.layout.rows.append(.terminal(9))
        fleet.startDraft.choose(notes, on: host.id)
        fleet.startDraft.choose(agent: "codex")
        fleet.startDraft.words = "Draw the ring"
        computer.answers["share"] = { _ in "The result is uncertain. Refresh before trying again." }
        fleet.startWorkspace()
        fleet.sendNewWork()
        try await computer.until { host.projects.starts.first?.unsure == true }
        #expect(fleet.newWork && fleet.startDraft.words == "Draw the ring")
        fleet.resumeFromNewWork(Self.talk, on: host, chat: nil) { _ in }
        try await computer.until { computer.asked("resume").count == 1 }
        let ring = row("new", root: "/w/notes", git: false, name: "Draw the ring", shared: true, terminals: [9])
        computer.answers["list"] = { _ in listed(ring) }
        host.projects.refresh(on: host)
        try await computer.until { host.projects.starts.isEmpty }
        #expect(fleet.newWork && fleet.startDraft.empty && fleet.startDraft.sent == nil)
        try await open("resume", on: computer)
        #expect(!fleet.newWork && host.selected == 7)
    }

    /// What was asked for before new work came in front does not take it away.
    @Test func whatOpensLateLeavesNewWorkInFront() async throws {
        let (fleet, computer) = try await scripted(["list": { _ in listed() }])
        defer { computer.stop() }
        let host = computer.host
        host.select(1)
        let work = WorkspaceWork()
        let action = try #require(
            ProjectActions(ChatValue(["actions": [["name": "Test", "command": "make test"]]]))?.actions.first)
        work.run(host, action, fleet: fleet)
        fleet.startWorkspace()
        try await computer.until { work.running["Test"] == 100 }
        #expect(fleet.newWork && host.selected == 1)
        // Nor a first tab, asked for where none stood in front.
        fleet.leaveNewWork()
        let first = try #require(TerminalOpening(on: host, from: nil))
        #expect(first.shouldSelect)
        fleet.startWorkspace()
        #expect(first.current && !first.shouldSelect)
        first.finish()

        // Refused after the page was left, it is said where the person is.
        var told = false
        let refused = { (_: any Error) in told = true }
        fleet.openWorkspace(on: host, failure: refused) { _ in
            fleet.leaveNewWork()
            throw WorkspaceIssue.busy
        }
        try await computer.until { fleet.notice != nil }
        #expect(!told && fleet.notice == WorkspaceIssue.busy.localizedDescription)
    }

    /// An action runs in the workspace whose tab is in front, though the
    /// project's own row stands over it with the same folder, and its Terminal
    /// comes in front.
    @Test func anActionRunsInTheRowInFront() async throws {
        let log = row("log", root: "/w/notes", git: false, name: "Read the log", shared: true, terminals: [2])
        let (fleet, computer) = try await scripted(["list": { _ in listed(log) }])
        defer { computer.stop() }
        let host = computer.host
        host.projects.profiles = []
        host.terminals[2] = Terminal(id: 2, host: host)
        host.layout.rows.append(.terminal(2))
        host.projects.arrange(on: host)
        host.select(2)
        let work = WorkspaceWork()
        let action = try #require(
            ProjectActions(ChatValue(["actions": [["id": "dev", "name": "Dev", "command": "npm run dev"]]]))?
                .actions.first)
        work.run(host, action, fleet: fleet)
        try await computer.until { host.selected == 100 }
        #expect(computer.opened == [["action:dev"]] && computer.openedIn == ["log"] && work.running == ["dev": 100])
    }

    /// The session in front as the app starts is there before the computer
    /// lists what it does: its actions are read then, not only once another
    /// workspace has been in front.
    @Test func actionsAreReadOnceTheComputerListsThem() async throws {
        let list = #"{"version":1,"workspaces":[\#(row("notes", root: "/w/notes", terminals: [1]))],"agents":[],"actions":true}"#
        let (fleet, computer) = try await scripted(["list": { _ in list }])
        defer {
            fleet.shutdown()
            computer.stop()
        }
        let host = computer.host
        var facts = Facts(id: 1)
        facts.folder = "/w/notes"
        host.facts[1] = facts
        host.select(1)
        // As it is reached: no list yet.
        host.projects.disconnect()
        let reached = WorkReading(host)
        #expect(host.canInteract && !host.doesWork && reached.folder == "/w/notes")
        host.projects.refresh(on: host)
        try await computer.until { host.doesWork }
        #expect(WorkReading(host).folder == "/w/notes" && WorkReading(host) != reached)
    }

    /// An action that runs is named with the port of its server, whoever
    /// started it. A computer that gives no ports is not asked for one.
    @Test(arguments: [true, false])
    func aRunningActionHasThePortOfItsServer(gives: Bool) async throws {
        let rows = [
            row("notes", root: "/w/notes", folder: "/w/one", terminals: [1, 7]),
            row("other", root: "/w/notes", folder: "/w/two", terminals: [9]),
        ].joined(separator: ",")
        let list = #"{"version":1,"workspaces":[\#(rows)],"agents":[],"sharedWorkspaces":true,"ports":\#(gives)}"#
        let (fleet, computer) = try await scripted([
            "list": { _ in list },
            "ports": { _ in
                #"{"version":1,"port":21340,"inUse":[{"port":21340,"program":"node","terminal":7}]}"#
            },
        ])
        defer {
            fleet.shutdown()
            computer.stop()
        }
        let host = computer.host
        for id: TerminalID in [7, 9] {
            host.terminals[id] = Terminal(id: id, host: host)
            host.layout.rows.append(.terminal(id))
        }
        host.projects.arrange(on: host)
        host.select(1)
        let work = WorkspaceWork()
        work.actions = ProjectActions(ChatValue(["actions": [["id": "dev", "name": "Dev", "command": "npm run dev"]]]))
        // It does not run: nothing is asked.
        await work.follow(host)
        #expect(work.actions?.actions.count == 1 && work.runs.isEmpty && computer.asked("ports").isEmpty)
        // Started at the computer: a Terminal says which action it is for.
        var facts = Facts(id: 7)
        facts.program = "action:dev"
        host.facts[7] = facts
        let following = Task { await work.follow(host) }
        defer { following.cancel() }
        if gives {
            try await computer.until { work.ports == [7: 21340] }
            let id = try #require(host.projects.row(for: 1)?.workspace?.id.word)
            #expect(computer.asked("ports") == [["ports", id]])
        } else {
            await following.value
            #expect(work.ports.isEmpty && computer.asked("ports").isEmpty)
        }
        #expect(work.runs == ["dev": 7])
        // What else its Terminal says is nothing to an open menu.
        let watch = ServerWatch(host: host, work: work)
        host.facts[7]?.title = "GET /"
        host.facts[1] = Facts(id: 1)
        #expect(ServerWatch(host: host, work: work) == watch)
        // In another workspace the same action does not run.
        host.select(9)
        #expect(ServerWatch(host: host, work: work).runs.isEmpty)
        // It ended: the next press starts it.
        host.select(1)
        #expect(ServerWatch(host: host, work: work).runs == ["dev": 7])
        host.facts[7]?.exitStatus = 256
        #expect(ServerWatch(host: host, work: work).runs.isEmpty)
    }

    // MARK: Where it is

    /// The computer in front is reached again as New is pressed: its page
    /// says so, and no other computer is chosen for the words.
    @Test func newWorkBeginsOnTheComputerInFrontWhileItIsReachedAgain() throws {
        let (fleet, host) = try window()
        let other = fleet.add(Profile(name: "Loft", endpoint: .init(host: "loft.invalid", user: "me")))
        other.state = .online
        other.projects.take(try list([row("moon", root: "/w/moon")]), on: other)
        host.terminals[1] = Terminal(id: 1, host: host)
        host.layout.rows = [.terminal(1)]
        host.select(1)
        let told = [
            row("orbit", root: "/w/orbit", branch: "main"), row("notes", root: "/w/notes", git: false, terminals: [1]),
        ]
        host.projects.take(try list(told), on: host)
        host.projects.disconnect()
        host.state = .dialing
        fleet.startWorkspace()
        #expect(StartNow(fleet).computer === host && StartNow(fleet).source?.id.word == "notes")
        fleet.startDraft.words = "Fix it"
        host.state = .online
        host.projects.take(try list(told), on: host)
        #expect(StartNow(fleet).computer === host && StartNow(fleet).source?.id.word == "notes")
        // One that is not reached at all gives way to one that is.
        fleet.leaveNewWork()
        fleet.startDraft.words = ""
        host.projects.disconnect()
        host.state = .stopped("No route.")
        fleet.startWorkspace()
        #expect(StartNow(fleet).computer === other && StartNow(fleet).source?.id.word == "moon")
    }

    @Test func theWordsStayWithTheProjectThePageShowed() throws {
        // Opened before the computer said what it has.
        let fleet = Fleet(windows: ProfileWindows())
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "private.invalid", user: "me")))
        host.state = .online
        fleet.focused = host.id
        fleet.startWork(on: host)
        #expect(StartNow(fleet).source == nil)
        let draft = fleet.startDraft
        draft.words = "Fix it"
        host.terminals[1] = Terminal(id: 1, host: host)
        host.terminals[2] = Terminal(id: 2, host: host)
        host.layout.rows = [.terminal(1), .terminal(2)]
        host.select(1)
        func told(_ rows: String...) throws { host.projects.take(try list(rows), on: host) }
        let notes = row("notes", root: "/w/notes", git: false, terminals: [1])
        try told(row("orbit", root: "/w/orbit", branch: "main", terminals: [2]), notes)
        // As the page does with what it shows.
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).source?.id.word == "notes")
        host.select(2)
        #expect(StartNow(fleet).source?.id.word == "notes")
        // Taken off the computer meanwhile: said, and never another one instead.
        try told(row("orbit", root: "/w/orbit", branch: "main", terminals: [2]))
        draft.hold(StartNow(fleet))
        let now = StartNow(fleet)
        #expect(now.gone && now.source?.id.word == "notes" && !now.ready)
        #expect(now.vanished == .list(of: "notes") && now.scene.step == .chooseProject)
        #expect(
            now.scene.says.sentence.map { StartWords.sentence($0, on: "Studio") }
                == String(localized: "\("notes") is no longer on \("Studio"). Choose another project."))
        // With nothing written for it, the page shows the one in front.
        draft.words = ""
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).source?.id.word == "orbit" && draft.source?.id.word == "orbit")
    }

    /// Open Folder… of a computer is the page on it, with its folders over it:
    /// one that is a project already is that project, any other is what the
    /// page stands on until its button adds it.
    @Test func aFolderIsOpenedOnThePageAndNothingIsAddedByThat() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.openFolder(on: host)
        #expect(fleet.newWork && !draft.typing)
        guard case .startFrom(.folders(host.id, .open))? = fleet.panel else {
            Issue.record("Something else stands over the page")
            return
        }
        fleet.closeStart()
        fleet.stand(on: "/w/notes", on: host)
        #expect(fleet.panel == nil && draft.source?.id.word == "notes" && draft.goals.other == nil)
        fleet.stand(on: "/w/gum", on: host, git: false)
        #expect(draft.goals.other == .folder(StartFolder(path: "/w/gum", git: false)) && draft.source == nil)
        var now = StartNow(fleet)
        #expect(now.title(on: host) == "gum" && now.path == "/w/gum" && now.place == .folder)
        #expect(now.says == StartWords.sentence(.notAdded, on: "Studio"))
        // Beside the page of another project: what is written there stays with that one.
        fleet.startWork(on: host, in: try item("orbit", on: host))
        draft.words = "Fix it"
        fleet.openFolder(on: host)
        fleet.closeStart()
        fleet.stand(on: "/w/notes", on: host)
        #expect(draft.source?.id.word == "notes" && draft.words.isEmpty)
        fleet.openPage(of: try item("orbit", on: host), on: host)
        #expect(draft.words == "Fix it")
        // From the page's own list they go along.
        fleet.stand(on: "/w/gum", on: host)
        now = StartNow(fleet)
        #expect(draft.words == "Fix it" && draft.goals.other == .folder(StartFolder(path: "/w/gum")))
    }

    /// A press on a name goes to that project's page, whatever stands in the
    /// field: each project keeps its words. A work without a tab is the same
    /// page with the folder chosen that this work has.
    @Test func aPressInTheListIsAPageAndEachProjectKeepsItsWords() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let (orbit, retry, notes) = (
            try item("orbit", on: host), try item("retry", on: host), try item("notes", on: host)
        )
        fleet.openPage(of: orbit, on: host)
        #expect(fleet.newWork && !draft.typing && draft.source == orbit && draft.place == nil)
        draft.words = "Fix it"
        fleet.openPage(of: notes, on: host)
        #expect(draft.source == notes && draft.words.isEmpty)
        // A work of the first project: its words are there, for that work's folder now.
        fleet.openPage(at: retry, on: host)
        #expect(draft.words == "Fix it" && draft.source == retry && draft.place == .row)
        var now = StartNow(fleet)
        #expect(now.place == .row && now.row == retry)
        var order = try #require(now.order)
        #expect(order.source == retry && order.place == .row && order.ask.place == .row)
        // Kept while the app is closed, with the folder.
        let kept = StartDraft()
        draft.settle()
        kept.put(start(draft.ask, on: host, in: retry))
        #expect(kept.place == .row && kept.row == retry)
        // Its cross: the project's two places again.
        draft.place = nil
        now = StartNow(fleet)
        #expect(now.row == nil && now.place == .main)
        // The project's own name leaves the folder of that work too.
        fleet.openPage(at: retry, on: host)
        fleet.openPage(of: orbit, on: host)
        now = StartNow(fleet)
        #expect(draft.words == "Fix it" && draft.place == nil && now.row == nil && now.source == orbit)
        // The work is gone from its computer meanwhile: its folder is no choice any more.
        fleet.openPage(at: retry, on: host)
        host.projects.take(try list([row("orbit", root: "/w/orbit", branch: "main")]), on: host)
        now = StartNow(fleet)
        order = try #require(now.order)
        #expect(now.row == nil && now.source?.id.word == "orbit" && order.place == .main && draft.words == "Fix it")
    }

    /// A row that shares the project's own folder has that folder for its
    /// place; the project's own row is the page as its name opens it.
    @Test func aWorkInTheProjectsOwnFolderIsThePageAtThatFolder() throws {
        let (fleet, host) = try window()
        host.projects.take(
            try list([
                row("orbit", root: "/w/orbit", branch: "main", shared: true),
                row("measure", root: "/w/orbit", branch: "main", name: "Measure the frames", shared: true),
            ]), on: host)
        fleet.openPage(at: try item("measure", on: host), on: host)
        #expect(fleet.startDraft.place == .folder && StartNow(fleet).place == .folder)
        fleet.openPage(at: try item("orbit", on: host), on: host)
        #expect(fleet.startDraft.place == nil)
    }

    /// "New Workspace from Here…" asks for a branch: from the row's own, or
    /// from the project's where it stands in the project's folder.
    @Test func newWorkFromARowGoesOnFromItsBranch() throws {
        let (fleet, host) = try window()
        fleet.startBranch(from: try item("retry", on: host), on: host)
        #expect(fleet.startDraft.place == .from("topic") && fleet.startDraft.typing)
        fleet.startBranch(from: try item("orbit", on: host), on: host)
        #expect(fleet.startDraft.place == .main)
    }

    /// While a start is waited for, the page is about what was sent, not
    /// about what comes next in the field.
    @Test func thePageThatWaitsIsAboutWhatWasSent() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.startWork(on: host, in: try item("notes", on: host))
        draft.words = "Half a thought"
        fleet.open(start(StartAsk(words: "Draw the ring", agent: "codex"), on: host, in: try item("orbit", on: host)))
        #expect(StartNow(fleet).source?.id.word == "orbit" && StartNow(fleet).agent == "codex")
        fleet.leaveNewWork()
        #expect(StartNow(fleet).source?.id.word == "notes" && draft.words == "Half a thought")
    }

    @Test func aProjectNamedBeforeTheConnectionWasLostIsFoundAgain() throws {
        let (fleet, host) = try window()
        let before = try item("retry", on: host)
        fleet.startWork(on: host, in: before)
        // Another connection: the computer knows its workspaces by names of their own.
        host.projects.disconnect()
        #expect(StartNow(fleet).source == before)
        host.projects.take(try rows(), on: host)
        let now = try #require(StartNow(fleet).source)
        #expect(now.id.key == before.id.key && now.id != before.id)
        // Gone meanwhile: its project stands, never another one.
        host.projects.take(
            try list([row("notes", root: "/w/notes", git: false), row("orbit", root: "/w/orbit")]), on: host)
        #expect(StartNow(fleet).source?.id.word == "orbit")
    }

    @Test func anotherProjectForgetsThePlaceAndKeepsTheWords() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.startWork(on: host, in: try item("retry", on: host))
        // A workspace's row offers a branch from its own.
        #expect(draft.row?.branch == "topic")
        draft.words = "Fix it"
        draft.place = .from("topic")
        draft.choose(try item("notes", on: host), on: host.id)
        #expect(draft.words == "Fix it" && draft.place == nil && draft.row == nil)
        // Not in Git: there is only its folder.
        #expect(StartNow(fleet).place == .folder && !StartNow(fleet).git)
        draft.choose(try item("orbit", on: host), on: host.id)
        #expect(StartNow(fleet).place == .main && draft.row == nil)
        // In Git without a commit yet: no branch to start from.
        draft.branches = .init(
            computer: host.id, root: "/w/orbit", source: try item("orbit", on: host).id.key, bases: [])
        #expect(StartNow(fleet).place == .folder)
    }

    @Test func aNewBranchNamesTheOneItStartsFrom() throws {
        let (fleet, host) = try window()
        let orbit = try item("orbit", on: host)
        fleet.startWork(on: host, in: orbit)
        func from(_ bases: [WorkspaceBase]) -> String? {
            fleet.startDraft.branches = .init(computer: host.id, root: orbit.root, source: orbit.id.key, bases: bases)
            return StartNow(fleet).defaultBranch
        }
        // Marked where another branch is checked out in the project's folder; else that one is it.
        #expect(from([branch("topic"), branch("origin/main", main: true)]) == "main")
        #expect(from([branch("main"), branch("topic")]) == "main")
        #expect(from([]) == nil)
    }

    @Test func itOpensAsTheProjectWasLastStartedElseWithAnAgentThatAnswers() throws {
        let last = #","lastStart":{"profile":"codex"}"#
        let (fleet, host) = try window(more: last)
        let mark = "workspace-agent-" + host.id.uuidString
        defer { UserDefaults.standard.removeObject(forKey: mark) }
        #expect(StartNow(fleet).agent == "codex" && !StartNow(fleet).chat)
        fleet.startDraft.choose(agent: "claude@work")
        #expect(StartNow(fleet).agent == "claude@work" && StartNow(fleet).chat)
        fleet.startDraft.choose(agent: "")
        #expect(StartNow(fleet).agent.isEmpty && !StartNow(fleet).chat)

        #expect(
            StartNow.agent(of: ["gone", nil, "codex"], there: ["claude", "codex"], offered: ["claude"]) == "codex")
        // Nothing was ever started: the first that is signed in, not a Terminal only.
        #expect(StartNow.agent(of: [nil, nil], there: ["claude", "codex"], offered: ["codex"]) == "codex")
        #expect(StartNow.agent(of: [nil], there: ["claude"], offered: []) == "claude")
        #expect(StartNow.agent(of: [nil], there: [], offered: []) == "")
        #expect(StartNow.agent(of: ["", "codex"], there: ["codex"], offered: ["codex"]) == "")
    }

    /// A computer that tells its defaults: the page opens on those, whatever
    /// was started last, there or from this phone.
    @Test func itOpensOnTheDefaultsAndNotOnWhatWasUsedLast() throws {
        let last = #""lastStart":{"profile":"codex","place":"branch""#
        func lists(_ always: String = "", computer: String = "folder", named: Bool = true) throws -> ProjectCatalog {
            try list(
                [
                    row("orbit", root: "/w/orbit", branch: "main", more: ",\(last)\(always)}"),
                    row("retry", root: "/w/orbit", folder: "/w/trees/retry", branch: "topic"),
                ], more: #","lastStart":{"profile":"codex","always":"claude@work","place":"\#(computer)"}"#, named: named)
        }
        let (fleet, host) = try window()
        let mark = "workspace-agent-" + host.id.uuidString
        defer { UserDefaults.standard.removeObject(forKey: mark) }
        UserDefaults.standard.set("codex", forKey: mark)
        host.projects.take(try lists(), on: host)
        fleet.startWork(on: host, in: try item("orbit", on: host))
        #expect(StartNow(fleet).agent == "claude@work" && StartNow(fleet).place == .folder)
        #expect(StartNow(fleet).order?.source.folder == "/w/orbit" && StartNow(fleet).order?.place == .folder)
        // The project's own choice stands over the computer's.
        host.projects.take(try lists(#","always":"claude","alwaysPlace":"branch""#), on: host)
        #expect(StartNow(fleet).agent == "claude" && StartNow(fleet).place == .main)
        host.projects.take(try lists(computer: "branch"), on: host)
        #expect(StartNow(fleet).place == .main)
        // One that keeps one row for a folder starts a branch.
        host.projects.take(try lists(named: false), on: host)
        #expect(StartNow(fleet).place == .main)
    }

    /// The page is left with nothing written: it opens on the defaults again,
    /// not on what was chosen and never started.
    @Test func whatWasChosenAndNotStartedIsGoneWithThePage() throws {
        let (fleet, host) = try window(more: #","lastStart":{"always":"claude","place":"folder"}"#)
        let orbit = try item("orbit", on: host)
        fleet.openPage(of: orbit, on: host)
        let draft = fleet.startDraft
        draft.choose(agent: "codex")
        draft.chat = false
        draft.place = .main
        fleet.leaveNewWork()
        fleet.openPage(of: orbit, on: host)
        #expect(StartNow(fleet).agent == "claude" && StartNow(fleet).place == .folder && draft.chat == nil)
        // Words keep what was chosen for them.
        draft.choose(agent: "codex")
        draft.place = .main
        draft.words = "Fix it"
        fleet.leaveNewWork()
        fleet.openPage(of: orbit, on: host)
        #expect(StartNow(fleet).agent == "codex" && StartNow(fleet).place == .main)
    }

    /// Chat or Terminal is one choice of this phone's, for "+" and for new
    /// work, on every computer.
    @Test func chatOrTerminalIsTheOneChoiceOfNewTabs() throws {
        let kept = UserDefaults.standard.object(forKey: "new-tab-chat")
        defer { UserDefaults.standard.set(kept, forKey: "new-tab-chat") }
        let (fleet, host) = try window()
        fleet.startWork(on: host, in: try item("orbit", on: host))
        UserDefaults.standard.set(false, forKey: "new-tab-chat")
        #expect(StartNow(fleet).agent == "claude" && !StartNow(fleet).chat)
        UserDefaults.standard.removeObject(forKey: "new-tab-chat")
        #expect(StartNow(fleet).chat)
    }

    /// An agent somebody starts there meanwhile, on another device, changes
    /// neither the agent nor the place in front of the person.
    @Test func whatIsStartedElsewhereChangesNothingUnderTheWords() throws {
        let (fleet, host) = try window(more: #","lastStart":{"profile":"codex"}"#)
        let mark = "workspace-agent-" + host.id.uuidString
        defer { UserDefaults.standard.removeObject(forKey: mark) }
        fleet.startWorkspace()
        let draft = fleet.startDraft
        func started(_ profile: String) throws {
            host.projects.take(try rows(more: #","lastStart":{"profile":"\#(profile)"}"#), on: host)
            draft.hold(StartNow(fleet))
        }
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).agent == "codex")
        // The list read as the page opens may be an old one: until something
        // is written the page says what the next one says.
        try started("claude")
        #expect(StartNow(fleet).agent == "claude")
        draft.words = "Fix it"
        let form = UserDefaults.standard.object(forKey: "new-tab-chat")
        defer { UserDefaults.standard.set(form, forKey: "new-tab-chat") }
        UserDefaults.standard.set(false, forKey: "new-tab-chat")
        try started("claude@work")
        #expect(StartNow(fleet).agent == "claude" && StartNow(fleet).chat)
        // The words keep it while the page is left, and while others' stand
        // in the field: those begin as the project was last started by then.
        fleet.leaveNewWork()
        let orbit = try item("orbit", on: host)
        let failed = start(StartAsk(words: "Close it", computer: host.id, source: orbit), on: host, in: orbit)
        failed.failure = "No room."
        fleet.open(failed)
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).agent == "claude@work")
        fleet.leaveNewWork()
        fleet.startWorkspace()
        #expect(StartNow(fleet).agent == "claude" && draft.words == "Fix it")
        draft.words = ""
        #expect(StartNow(fleet).agent == "claude@work")
    }

    /// Where nothing was started yet it is the first agent, also once its
    /// plan is read and says that it is signed out.
    @Test func theFirstAgentStaysUnderTheWords() throws {
        let (fleet, host) = try window()
        fleet.startWorkspace()
        let draft = fleet.startDraft
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).agent == "claude")
        let out = PlanReading(json: #"{"read":1,"problem":"signed out","why":""}"#)
        host.plans["claude"] = out
        // Nothing is written yet: one that can answer.
        #expect(StartNow(fleet).agent == "claude@work")
        draft.hold(StartNow(fleet))
        draft.words = "Fix it"
        host.plans["claude@work"] = out
        draft.hold(StartNow(fleet))
        #expect(StartNow(fleet).agent == "claude@work")
    }

    /// The page may go and come while an agent's models are on their way:
    /// the computer would tell a second question that there are none.
    @Test func theModelsAreAskedOnceWhoeverWaitsForThem() async throws {
        let (_, computer) = try await scripted(["list": { _ in listed() }, "models": { _ in nil }])
        defer { computer.stop() }
        let host = computer.host
        let first = Task { await host.readModels("claude") }
        try await computer.until { computer.asked("models").count == 1 }
        first.cancel()
        let second = Task { await host.readModels("claude") }
        try await Task.sleep(for: .milliseconds(30))
        #expect(computer.asked("models") == [["models", "claude"]] && host.models(of: "claude") == nil)
        computer.answers["models"] = { _ in "claude-haiku-5-5\tHaiku 5.5\thigh\tlow,high\n" }
        computer.release()
        await second.value
        #expect(host.models(of: "claude")?.map(\.title) == ["Haiku 5.5"])
        // One that lists none is asked again by who comes next.
        computer.answers["models"] = { _ in "" }
        await host.readModels("codex")
        #expect(host.models(of: "codex")?.isEmpty == true)
        await host.readModels("codex")
        #expect(computer.asked("models").count == 3)
    }

    @Test func theModelChosenIsOfTheAgentItWasChosenFor() throws {
        let (fleet, _) = try window()
        let draft = fleet.startDraft
        draft.choose(agent: "claude@work")
        draft.model = ModelSelection(id: "claude-haiku-5-5")
        #expect(StartNow(fleet).choice.id == "claude-haiku-5-5")
        #expect(StartNow(fleet).order?.choice == ["--model", "claude-haiku-5-5"])
        #expect(StartNow(fleet).order?.program == "chat:claude@work")
        draft.choose(agent: "claude@work")
        #expect(draft.model != nil)
        draft.choose(agent: "codex")
        #expect(draft.model == nil && StartNow(fleet).order?.program == "agent:codex")
    }

    /// Used up, its fallback starts in its place, on the model chosen where
    /// both are of one agent. What was chosen stays what was chosen.
    @Test func aUsedUpAccountStartsTheOneItNames() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.startWork(on: host, in: try item("orbit", on: host))
        draft.words = "Fix it"
        draft.choose(agent: "claude@work")
        draft.model = ModelSelection(id: "claude-haiku-5-5")
        #expect(StartNow(fleet).order?.agent == "claude@work")
        func usedUp(_ id: String) {
            host.plans[id] = PlanReading(
                json: #"{"read":1,"windows":[{"kind":"five_hours","scope":"","used":100,"resets":\#(host.clockNow + 3600)}],"show":0}"#)
        }
        usedUp("claude@work")
        let order = try #require(StartNow(fleet).order)
        #expect(order.agent == "claude" && order.program == "chat:claude" && order.ask.agent == "claude@work")
        #expect(order.choice == ["--model", "claude-haiku-5-5"])
        #expect(StartNow(fleet).agent == "claude@work")
        // Without another it starts itself, as it was chosen.
        draft.choose(agent: "claude")
        usedUp("claude")
        #expect(StartNow(fleet).order?.agent == "claude")
        // Another agent gets no model of this one's, and a Terminal where it can't chat.
        host.projects.profiles = [
            AgentProfile(id: "claude", agent: "claude", title: "Claude Code", fallback: "codex"),
            AgentProfile(id: "codex", agent: "codex", title: "Codex"),
        ]
        draft.model = ModelSelection(id: "claude-haiku-5-5")
        let other = try #require(StartNow(fleet).order)
        #expect(other.agent == "codex" && other.program == "agent:codex" && other.choice.isEmpty)
    }

    // MARK: What the plane says

    @Test func thePlaneSaysTheOneThingThatMattersMost() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        let item = try item("orbit", on: host)
        fleet.startWork(on: host, in: item)
        draft.choose(agent: "claude@work")
        #expect(StartNow(fleet).claim(slow: false) == nil)
        host.plans["claude@work"] = PlanReading(json: #"{"read":1,"problem":"signed out","why":""}"#)
        guard case .out? = StartNow(fleet).claim(slow: false) else { return #expect(Bool(false), "signed out") }
        // In a Terminal the agent asks for the sign-in itself.
        draft.chat = false
        #expect(StartNow(fleet).claim(slow: false) == nil)
        draft.chat = nil
        let resets = host.clockNow + 3600
        host.plans["claude@work"] = PlanReading(
            json: #"{"read":1,"windows":[{"kind":"five_hours","scope":"","used":100,"resets":\#(resets)}],"show":0}"#)
        guard case .spent(let words)? = StartNow(fleet).claim(slow: false) else {
            return #expect(Bool(false), "used up")
        }
        // Another account goes on in its place: it is named.
        let when = ProfileWords.when(resets, now: host.clockNow)
        #expect(
            words
                == String(localized: "\("Work")’s plan is used up until \(when). \("Claude Code") starts instead."))
        draft.choose(agent: "")
        draft.files = [Attachment(bytes: Data(), name: "a.png")]
        #expect(
            StartNow(fleet).claim(slow: false) == .stays(String(localized: "Choose an agent for the files to go to.")))
        #expect(!StartNow(fleet).ready)
        draft.problem = "No room."
        #expect(StartNow(fleet).claim(slow: false) == .failed("No room."))
        host.projects.disconnect()
        #expect(StartNow(fleet).claim(slow: false) == nil && StartNow(fleet).claim(slow: true) == .waits)
        draft.sent = start(draft.ask, on: host, in: item)
        #expect(StartNow(fleet).claim(slow: false) == .sent)
        host.state = .stopped("No route.")
        #expect(StartNow(fleet).claim(slow: false) == .net)
    }

    /// Codex's commands go without the project's variables in a Terminal:
    /// the plane says it of the accounts and the project its computer told,
    /// where a chat could be chosen, after a plan that is used up.
    @Test func thePlaneSaysThatCodexGoesWithoutTheVariablesInATerminal() throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.startWork(on: host, in: try item("orbit", on: host))
        draft.choose(agent: "codex")
        draft.chat = false
        draft.withheld = .init(computer: host.id, root: "/w/orbit", from: ["codex"])
        // Its Codex can be no chat: nothing is said of one.
        #expect(StartNow(fleet).claim(slow: false) == nil)
        host.projects.take(try rows(chats: ["claude", "codex"]), on: host)
        #expect(StartNow(fleet).claim(slow: false) == .withheld)
        draft.chat = true
        #expect(StartNow(fleet).claim(slow: false) == nil)
        draft.chat = false
        // Told an effort, it runs them by itself.
        draft.model = ModelSelection(id: "gpt-6", effort: "high")
        #expect(StartNow(fleet).claim(slow: false) == nil)
        draft.model = ModelSelection(id: "gpt-6")
        #expect(StartNow(fleet).claim(slow: false) == .withheld)
        host.plans["codex"] = PlanReading(
            json: #"{"read":1,"windows":[{"kind":"five_hours","scope":"","used":100,"resets":\#(host.clockNow + 3600)}],"show":0}"#)
        guard case .spent? = StartNow(fleet).claim(slow: false) else { return #expect(Bool(false), "used up") }
        host.plans["codex"] = nil
        draft.choose(agent: "claude")
        #expect(!StartNow(fleet).chat && StartNow(fleet).claim(slow: false) == nil)
        draft.choose(agent: "codex")
        #expect(StartNow(fleet).claim(slow: false) == .withheld)
        draft.choose(try item("notes", on: host), on: host.id)
        #expect(StartNow(fleet).agent == "codex" && StartNow(fleet).claim(slow: false) == nil)
    }

    // MARK: The page

    @Test func thePageStandsWhereTheSessionDoesAndGoesBackToWhereItWasOpened() async throws {
        let (fleet, host) = try window()
        fleet.homeTab = .tasks
        fleet.compactColumn = .detail
        fleet.startWork(on: host, in: try item("orbit", on: host))
        #expect(fleet.newWork && fleet.homeTab == .agents && fleet.compactColumn == .detail && !fleet.showsDetail)
        fleet.backFromNewWork()
        #expect(!fleet.newWork && fleet.homeTab == .tasks)

        // Over a session on a narrow screen: back to it, never to the list.
        fleet.homeTab = .agents
        fleet.compactColumn = .detail
        fleet.startWork(on: host)
        #expect(fleet.startDraft.back == .session)
        fleet.backFromNewWork()
        #expect(!fleet.newWork && fleet.compactColumn == .detail && fleet.showsDetail)

        // From the list, and swiped back to it: the page ends once it is out of sight.
        fleet.compactColumn = .sidebar
        fleet.startWork(on: host)
        #expect(fleet.startDraft.back == .list && fleet.newWork)
        fleet.compactColumn = .sidebar
        #expect(fleet.newWork)
        for _ in 0..<50 where fleet.newWork { try await Task.sleep(for: .milliseconds(100)) }
        #expect(!fleet.newWork)

        // Any session that comes in front takes its place, and the words stay.
        fleet.startWork(on: host)
        fleet.startDraft.words = "Half a thought"
        fleet.show(host)
        #expect(!fleet.newWork && fleet.showsDetail && fleet.startDraft.words == "Half a thought")
        // Asked for again, it is as it was left.
        fleet.startWorkspace()
        #expect(fleet.newWork && fleet.startDraft.words == "Half a thought" && fleet.startDraft.typing)
        let asked = fleet.startDraft.asked
        fleet.startWorkspace()
        #expect(fleet.startDraft.asked == asked + 1)
    }

    /// Signed in to from the line over the field, or its address mended, the
    /// computer it is for does not come in front of the page; another one does.
    @Test func aComputerBroughtInFrontLeavesTheNewWorkThatWaitsForIt() throws {
        let (fleet, host) = try window()
        let other = fleet.add(Profile(name: "Attic", endpoint: .init(host: "other.invalid", user: "me")))
        fleet.show(other)
        fleet.startWork(on: host)
        fleet.bring(host)
        #expect(fleet.newWork && fleet.current === other)
        fleet.bring(other)
        #expect(!fleet.newWork && fleet.current === other)
    }

    /// What a field's "+" opened to pick from stands over the window: the
    /// keyboard is only lent to it, and the app's lock closes it.
    @Test func aPickerStandsOverTheWindow() throws {
        let (fleet, _) = try window()
        #expect(!fleet.covered)
        fleet.picker.open(.photos, for: fleet.startDraft.target())
        #expect(fleet.covered)
        fleet.scene(.inactive)
        #expect(fleet.picker.source == .photos)
        let lock = Preferences.shared.lock
        defer { Preferences.shared.lock = lock }
        Preferences.shared.lock = true
        fleet.scene(.background)
        #expect(fleet.picker.source == nil && !fleet.covered)
    }

    /// A fold takes the keyboard from the page's field and makes the page
    /// anew: that one writes on, whichever is told first, and nobody did
    /// anything. Once a person has put it away it stays away.
    @Test func theFieldWritesOnAsTheDeviceFolds() async throws {
        let (fleet, host) = try window()
        let draft = fleet.startDraft
        fleet.resize(true)
        fleet.startWork(on: host)
        #expect(draft.typing)
        host.opensBehind = false
        var asked = draft.asked
        fleet.resize(false)
        #expect(draft.asked == asked)
        draft.types(false)
        #expect(draft.typing && draft.asked == asked + 1)
        try await Task.sleep(for: .milliseconds(650))
        asked = draft.asked
        draft.types(false)
        #expect(!draft.typing)
        fleet.resize(true)
        #expect(draft.typing && draft.asked == asked + 1 && !host.opensBehind)
        // Told of the same width once more, nothing folds.
        try await Task.sleep(for: .milliseconds(650))
        draft.types(false)
        fleet.resize(true)
        #expect(!draft.typing)
        try await Task.sleep(for: .milliseconds(650))
        fleet.resize(false)
        #expect(!draft.typing)
        // Left, or put down by the page itself.
        draft.types(true)
        #expect(draft.typing && host.opensBehind)
        fleet.leaveNewWork()
        fleet.resize(true)
        #expect(!draft.typing)
    }

    /// The branches to start from go with the page they were asked for on.
    @Test func theBranchesGoWithThePage() throws {
        let (fleet, host) = try window()
        fleet.startWork(on: host)
        fleet.panel = .branches
        fleet.show(host)
        #expect(!fleet.newWork && fleet.panel == nil)
        // Nothing else that stands over it does.
        fleet.startWork(on: host)
        fleet.panel = .options(host.id)
        fleet.leaveNewWork()
        #expect(!fleet.newWork && fleet.panel != nil)
    }

    /// Back from the page to another place: the agents' place is as it was
    /// before the page, at its list or with the session that was in sight.
    @Test func backToAnotherPlaceLeavesTheAgentsPlaceAsItWas() throws {
        let (fleet, host) = try window()
        let orbit = try item("orbit", on: host)
        for place in [HomeTab.tasks, .more] {
            for column in [NavigationSplitViewColumn.sidebar, .detail] {
                fleet.go(to: .agents)
                fleet.compactColumn = column
                fleet.go(to: place)
                fleet.startWork(on: host, in: orbit)
                #expect(fleet.newWorkInSight)
                fleet.backFromNewWork()
                #expect(!fleet.newWork && fleet.homeTab == place && fleet.column(of: .agents) == column)
                // A page that waits behind another place is not what was there before it.
                fleet.startWork(on: host, in: orbit)
                fleet.go(to: place)
                fleet.startWork(on: host, in: orbit)
                fleet.backFromNewWork()
                fleet.go(to: .agents)
                #expect(fleet.compactColumn == column && fleet.showsDetail == (column == .detail))
            }
        }
    }

    /// The Terminal or the chat that was being written in has the keyboard
    /// again at Back, and only that.
    @Test(arguments: [false, true]) func theSessionHasItsKeyboardAgainAtBack(chat: Bool) throws {
        let (fleet, host) = try window()
        let terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
        host.layout.rows = [.terminal(5)]
        if chat { host.layout.chats = [5: String(repeating: "a", count: 32)] }
        host.select(5)
        fleet.compactColumn = .detail
        #expect(terminal.showsChatView == chat)
        fleet.startWork(on: host)
        fleet.backFromNewWork()
        #expect(!terminal.keyboard && terminal.chatKeyboard == nil)
        if chat { terminal.chatKeyboard = UUID() } else { terminal.keyboard = true }
        fleet.startWork(on: host)
        #expect(fleet.newWork && !terminal.keyboard && terminal.chatKeyboard == nil)
        fleet.backFromNewWork()
        #expect(terminal.keyboard == !chat && (terminal.chatKeyboard != nil) == chat)
    }

    /// Changes, a file or the pull request open over the session waits under
    /// new work, and is there again at Back.
    @Test func aPageOpenOverTheSessionWaitsUnderNewWork() throws {
        let (fleet, host) = try window()
        host.terminals[5] = Terminal(id: 5, host: host)
        host.layout.rows = [.terminal(5)]
        host.select(5)
        fleet.compactColumn = .detail
        fleet.open(.changes, of: 5, on: host)
        #expect(fleet.openPages.map(\.page) == [.changes])
        fleet.startWork(on: host)
        #expect(fleet.newWork && fleet.openPages.isEmpty)
        // The stack is emptied for the page, not by the person.
        fleet.openPages = []
        fleet.backFromNewWork()
        #expect(!fleet.newWork && fleet.openPages.map(\.page) == [.changes])
        // Asked for from elsewhere, a page of the session ends new work.
        fleet.startWork(on: host)
        fleet.open(.pull, of: 5, on: host)
        #expect(!fleet.newWork && fleet.openPages.map(\.page) == [.pull])
    }

    @Test func aRowOfAStartOpensThePageThatWaitsForIt() throws {
        let (fleet, host) = try window()
        let going = start(StartAsk(words: "Draw the ring", agent: "claude"), on: host, in: try item("orbit", on: host))
        host.projects.starts = [going]
        fleet.startDraft.words = "Half a thought"
        fleet.open(going)
        #expect(fleet.newWork && fleet.startDraft.sent === going && fleet.startDraft.words == "Half a thought")
        fleet.leaveNewWork()
        #expect(fleet.startDraft.sent == nil && host.projects.starts.count == 1)
    }

    /// A computer tells of a new tab, then that it is a chat, then what was
    /// said in it: in front before that, it was an empty Terminal for a blink.
    @Test func aTabJustOpenedIsShownOnceItCanBeSeenAsWhatItIs() async throws {
        let (_, host) = try window()
        #expect(!host.canShow(5, chat: false) && !host.canShow(5, chat: true))
        let terminal = Terminal(id: 5, host: host)
        host.terminals[5] = terminal
        host.layout.rows = [.terminal(5)]
        #expect(host.canShow(5, chat: false) && !host.canShow(5, chat: true))
        host.layout.chats = [5: "0123456789abcdef0123456789abcdef"]
        #expect(!host.canShow(5, chat: true))
        let feed = terminal.chatFeed()
        feed.session.apply(["ready": .bool(true)])
        feed.session.onChange?()
        #expect(host.canShow(5, chat: true))
        await host.awaitOpened(5, chat: true)
        // A connection lost meanwhile keeps nobody waiting.
        host.state = .stopped("")
        await host.awaitOpened(6, chat: true)
    }

    // MARK: Over the field

    /// In the largest type a keyboard on a Duo's cover leaves two lines over
    /// the field: what leads to the computer is the button at the words, whole
    /// and in sight.
    @Test func theWayToTheComputerNeedsNoScrollingInTheLargestType() async throws {
        let (fleet, host) = try window()
        fleet.startWorkspace()
        fleet.startDraft.words = "Fix the retry test of the bridge"
        host.state = .stopped("")
        #expect(StartNow(fleet).claim(slow: false) == nil && StartNow(fleet).scene.step == .connect)

        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: NavigationStack { StartPage() }.dynamicTypeSize(.accessibility4)
                .environment(fleet).environment(Preferences.shared))
        window.frame = CGRect(x: 0, y: 0, width: 391, height: 390)
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        try await Task.sleep(for: .milliseconds(800))
        ScriptedChat.heard
        let button = try #require(
            ScriptedChat.element(in: window) { ScriptedChat.name(of: $0) == "start-workspace" }, "It has no button")
        #expect(button.accessibilityLabel == StartWords.step(.connect))
        #expect(window.bounds.contains(button.accessibilityFrame), "\(button.accessibilityFrame)")
        #expect(button.accessibilityFrame.height >= Measure.target)
    }

    /// Over the keyboard of a Duo, folded and open, where it works and who
    /// does it stand under what it is in, both to be read and to be pressed.
    @Test(arguments: [CGSize(width: 382, height: 410), CGSize(width: 527, height: 440)])
    func whereItWorksAndWhoDoesItAreSeenOverALowKeyboard(_ size: CGSize) async throws {
        let (fleet, _) = try window()
        fleet.startWorkspace()
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: NavigationStack { StartPage() }.environment(fleet).environment(Preferences.shared))
        window.frame = CGRect(origin: .zero, size: size)
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        try await Task.sleep(for: .milliseconds(800))
        ScriptedChat.heard
        for name in ["new-workspace-kind", "new-workspace-name", "new-workspace-folder", "new-workspace-branch", "new-workspace-agent"] {
            let found = ScriptedChat.element(in: window) { ScriptedChat.name(of: $0) == name }
            #expect(found.map { window.bounds.contains($0.accessibilityFrame) } == true, "\(name)")
        }
        // The agent's name is whole, and not its sign alone.
        let agent = ScriptedChat.element(in: window) { ScriptedChat.name(of: $0) == "new-workspace-agent" }
        #expect(try #require(agent).accessibilityFrame.width > 120)
    }

    /// What the empty field asks stands in the middle of its line, also once
    /// the page was narrow for a moment, as while a phone is turned: it stayed
    /// where it had stood in two lines then, half a line too low.
    @Test func theQuestionStandsInItsLineAfterATurn() async throws {
        let (fleet, _) = try window()
        fleet.startWorkspace()
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: NavigationStack { StartPage() }.environment(fleet).environment(Preferences.shared))
        window.frame = CGRect(x: 0, y: 0, width: 220, height: 700)
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        func field(in view: UIView) -> UITextView? {
            if let found = view as? UITextView { return found }
            for inner in view.subviews { if let found = field(in: inner) { return found } }
            return nil
        }
        try await Task.sleep(for: .milliseconds(600))
        _ = try #require(field(in: window)).drawn()
        window.frame = CGRect(x: 0, y: 0, width: 800, height: 400)
        try await Task.sleep(for: .milliseconds(600))
        let turned = try #require(field(in: window))
        let words = try turned.drawn()
        #expect(abs(words.midY - turned.bounds.height / 2) < 5, "\(words) in \(turned.bounds)")
    }

    /// As a name is typed that is taken, a button comes under the sentence:
    /// what stands over it stays where it is as long as there is room.
    @Test func theHeadOfThePageMovesOnlyWhereThereIsNoRoom() {
        let places = [170, 212, 240, 260, 300, 340].map { RoomLayout.begins($0, in: 300, top: 52) }
        #expect(places == [52, 52, 52, 32, 0, 0])
    }

    // MARK: Words

    @Test func aBranchIsNamedAsThePlaceItStartsFrom() throws {
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        for (name, said) in [
            ("main", "main’den"), ("master", "master’den"), ("topic", "topic’ten"), ("develop", "develop’tan"),
            ("canary", "canary’dan"), ("next", "next’ten"), ("yayın", "yayın’dan"), ("release/2", "release/2’den"),
            ("gh-128", "gh-128’den"), ("fix-3", "fix-3’ten"), ("v6", "v6’dan"), ("sprint-40", "sprint-40’tan"),
            ("sprint-70", "sprint-70’ten"), ("sprint-100", "sprint-100’den"), ("fix-the-window", "fix-the-window’dan"),
        ] {
            #expect(BranchWords.from(name, bundle: turkish) == said, "\(name)")
        }
        #expect(BranchWords.from("main", bundle: Bundle(for: NewWorkMarker.self)) == "main")
    }

    @Test func aComputerIsNamedAsWhatIsOnItOrGoesThere() throws {
        let turkish = try #require(Bundle.main.path(forResource: "tr", ofType: "lproj").flatMap(Bundle.init(path:)))
        for (name, on, its, to) in [
            ("MacBook Pro", "’da", "’daki", "’ya"), ("workbench", "’te", "’teki", "’e"),
            ("Office", "’de", "’deki", "’ye"), ("mac-mini-2", "’de", "’deki", "’ye"), ("lab-3", "’te", "’teki", "’e"),
            // Read "mek", "ayfon" and "ayped".
            ("Mac", "’te", "’teki", "’e"), ("Ada’s iPhone", "’da", "’daki", "’a"), ("iPad", "’de", "’deki", "’e"),
            ("MacBook", "’ta", "’taki", "’a"), ("iPhone 17", "’de", "’deki", "’ye"),
        ] {
            #expect(NameWords.on(name, bundle: turkish) == name + on)
            #expect(NameWords.its(name, bundle: turkish) == name + its)
            #expect(NameWords.to(name, bundle: turkish) == name + to)
        }
        let from = ["Mac", "iPhone", "iPad"].map { NameWords.from($0, bundle: turkish) }
        #expect(from == ["Mac’ten", "iPhone’dan", "iPad’den"])
        let english = Bundle(for: NewWorkMarker.self)
        #expect(NameWords.its("lab-3", bundle: english) == "lab-3" && NameWords.to("lab-3", bundle: english) == "lab-3")
    }
}

/// The tests' own bundle has no table: its words are English.
private final class NewWorkMarker {}
