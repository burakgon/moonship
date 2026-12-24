import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// What is written in Changes and about a pull request stays on this phone
/// until it was sent, each with what it is about.
@MainActor struct WorkWordsTests {
    /// A test's own store, gone with it.
    private final class Kept {
        private let name = "work-words-tests-" + UUID().uuidString
        let store: UserDefaults
        init() { store = UserDefaults(suiteName: name)! }
        deinit { store.removePersistentDomain(forName: name) }
        var isEmpty: Bool { store.object(forKey: "work-words") == nil }
    }

    private let id = ScriptedComputer.id
    private let profile = Profile(
        name: "Office", endpoint: .init(host: "host.invalid", user: "test"),
        installation: Data(repeating: 1, count: 16))

    /// The app as it is opened anew: it has only what the phone kept.
    private func open(
        _ kept: Kept, _ answers: [String: ([String]) -> String?] = [:], on profile: Profile? = nil
    ) async throws -> ScriptedComputer {
        let there = try await ScriptedComputer(answers, profile: profile ?? self.profile)
        there.host.projects.shelf = WorkShelf(store: kept.store)
        return there
    }

    private func changes(_ there: ScriptedComputer) -> ChangesBook {
        there.host.projects.changes(of: there.terminal, on: there.host)
    }

    /// The pull request's page, once GitHub has told it.
    private func pull(_ there: ScriptedComputer) async -> PullBook {
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        return book
    }

    private func page(_ number: Int = 7) -> String {
        #"{"version":1,"pull":{"number":\#(number),"title":"Draw less","base":"main","state":"open","write":true,"files":1,"head":"abc"}}"#
    }

    /// A workspace in the computer's list.
    private struct Row {
        /// The id that the scripted computer gives its own.
        var id = String(repeating: "a", count: 32)
        var folder = "/shop/draw-less"
        var terminals = [1]
        /// Moonship made its folder, and deletes it with the workspace.
        var made = true
    }
    private let beside = String(repeating: "c", count: 32)

    private func list(_ rows: [Row]) -> String {
        let rows = rows.map {
            #"{"id":"\#($0.id)","root":"/shop","project":"shop","name":"\#($0.folder)","folder":"\#($0.folder)","branch":"topic","terminals":\#($0.terminals),"git":true,"deletable":\#($0.made)}"#
        }
        return #"{"version":1,"workspaces":[\#(rows.joined(separator: ","))],"agents":[]}"#
    }

    private func proposal(
        _ title: String, _ body: String = "", on branch: String = "topic"
    ) throws -> PullRequestPreview {
        let object: [String: Any] = [
            "version": 1, "key": ScriptedComputer.key, "repo": "team/shop", "branch": branch, "head": "1",
            "base": "main", "title": title, "body": body, "draft": false,
        ]
        return try JSONDecoder().decode(PullRequestPreview.self, from: JSONSerialization.data(withJSONObject: object))
    }

    private func patch() throws -> ReviewPatch {
        try ReviewPatch("@@ -9,2 +9,3 @@\n one\n+two\n three", untracked: false)
    }

    /// One changed file, and what the computer says of a commit of it.
    private var shipping: [String: ([String]) -> String?] {
        let head = String(repeating: "a", count: 40)
        let key = ScriptedComputer.key
        return [
            "ship": { _ in
                #"{"version":1,"workspace":"w","branch":"topic","head":"\#(head)","base":"main","remote":"origin","target":"topic","repo":"team/shop","next":"none","step":"commit","files":1,"changes":[{"path":"a.rs","from":"","status":"M","staged":false,"unstaged":true,"added":1,"removed":0}]}"#
            },
            "commit": { words in
                words.count == 2
                    ? #"{"version":1,"key":"\#(key)","branch":"topic","head":"1","paths":[],"unstaged":["a.rs"],"message":"Update a.rs","hooks":false,"signed":false}"#
                    : #"{"version":1,"message":"Committed."}"#
            },
        ]
    }

    /// Opens the field for a commit's message.
    private func write(_ there: ScriptedComputer) async throws -> ChangesBook {
        let book = changes(there)
        book.refresh()
        await book.settled()
        book.write()
        try await there.until { book.field == .commit && book.step == nil }
        return book
    }

    /// Its page read that a pull request is merged: Changes asks GitHub at
    /// once, and the list hears of it; and only then.
    @Test func whatThePageOfARequestSawIsAskedForAgain() async throws {
        let known: [String: Any] = [
            "number": 7, "title": "Draw less", "url": "https://github.com/team/shop/pull/7", "state": "open",
            "checks": "passing",
        ]
        let ship: [String: Any] = [
            "version": 1, "workspace": "w", "branch": "topic", "head": "", "base": "main", "remote": "origin",
            "target": "topic", "repo": "team/shop", "next": "view", "step": "view", "files": 0, "refresh": true,
            "pr": known,
        ]
        let (whole, open) = (Told.text(ship), #""state":"open""#)
        var state = open
        let there = try await self.open(
            Kept(), ["ship": { _ in whole }, "pull-page": { _ in page().replacing(open, with: state) }])
        defer { there.stop() }
        let book = changes(there)
        book.refresh()
        await book.settled()
        #expect(book.ship?.pr?.state == .open)
        let request = await pull(there)
        #expect(request.page?.state == "open" && there.asked("ship").allSatisfy { $0.count == 2 })
        #expect(there.host.projects.pullNews == 0)
        state = #""state":"merged""#
        request.refresh()
        await request.settled()
        try await there.until { there.asked("ship").contains { $0.last == "--refresh" } }
        #expect(there.host.projects.pullNews == 1)
    }

    private func note(_ text: String, on path: String = "a.rs") throws -> ReviewComment {
        var note = try FileDiff([(staged: false, patch: try patch())]).note(2, through: 2, on: path, of: nil)
        note.text = text
        return note
    }

    @Test func whatIsWrittenOutlivesTheApp() async throws {
        let kept = Kept()
        let first = try await open(kept, ["pull-page": { _ in page() }])
        let book = changes(first)
        let request = await pull(first)
        // What the computer proposes is not anyone's words.
        book.message = CommitWords(text: "Update a.rs", proposed: "Update a.rs")
        book.propose(try proposal("Draw less"))
        try book.notes.open(note(""))
        request.lines["a.rs"] = PullLineDraft(anchor: try patch().anchor(2...2))
        #expect(kept.isEmpty)

        book.message.text = "Draw less"
        book.amended = CommitWords(text: "Draw only less", proposed: "Draw")
        try book.notes.save(note("Why two?"))
        try book.notes.open(note("And why here", on: "b.rs"))
        book.proposal?.text = "Only the rows that changed."
        request.comment = "Looks right"
        request.changes = "Split it"
        request.replies["one"] = "Yes."
        request.lines["a.rs"]?.text = "Why?"
        first.stop()

        let next = try await open(kept, ["pull-page": { _ in page() }])
        defer { next.stop() }
        let again = changes(next)
        #expect(again.message == CommitWords(text: "Draw less", proposed: "Update a.rs"))
        #expect(again.amended == CommitWords(text: "Draw only less", proposed: "Draw"))
        #expect(again.notes.notes == book.notes.notes && again.notes.notes.map(\.text) == ["Why two?"])
        #expect(again.notes.draft(on: ReviewSource("b.rs", staged: false, version: nil))?.text == "And why here")
        #expect(again.notes.draft(on: ReviewSource("a.rs", staged: false, version: nil)) == nil)
        again.propose(try proposal("Draw less, and later", "Two commits."))
        #expect(again.proposal?.title == "Draw less, and later")
        #expect(again.proposal?.text == "Only the rows that changed.")
        let there = await pull(next)
        #expect(there.comment == "Looks right" && there.changes == "Split it" && there.replies == ["one": "Yes."])
        #expect(there.lines == request.lines && there.lines["a.rs"]?.text == "Why?")
    }

    @Test func wordsStayWithWhatTheyAreAbout() async throws {
        let kept = Kept()
        let first = try await open(kept, ["pull-page": { _ in page() }])
        changes(first).message.text = "Draw less"
        changes(first).propose(try proposal("Draw less"))
        changes(first).proposal?.title = "Draw only what changed"
        let written = await pull(first)
        written.comment = "Looks right"
        first.stop()

        // Another workspace of that computer, with another pull request.
        let both = list([Row(terminals: []), Row(id: beside, folder: "/shop/later")])
        let second = try await open(kept, ["list": { _ in both }, "pull-page": { _ in page() }])
        #expect(changes(second).message.text.isEmpty)
        #expect(await pull(second).comment.isEmpty)
        second.stop()

        // Another computer, and another Moonship on that one.
        var elsewhere = Profile(name: "Office", endpoint: profile.endpoint, installation: profile.installation)
        for _ in 0..<2 {
            let other = try await open(kept, ["pull-page": { _ in page() }], on: elsewhere)
            #expect(changes(other).message.text.isEmpty)
            #expect(await pull(other).comment.isEmpty)
            other.stop()
            elsewhere = profile
            elsewhere.installation = Data(repeating: 2, count: 16)
        }

        // The workspace has another request and another branch by now.
        var number = 9
        let again = try await open(kept, ["pull-page": { _ in page(number) }])
        defer { again.stop() }
        let request = await pull(again)
        #expect(request.page?.number == 9 && request.comment.isEmpty)
        changes(again).propose(try proposal("Later", on: "later"))
        #expect(changes(again).proposal?.title == "Later")
        number = 7
        request.refresh()
        await request.settled()
        #expect(request.comment == "Looks right" && changes(again).message.text == "Draw less")
        changes(again).propose(try proposal("Draw less"))
        #expect(changes(again).proposal?.title == "Draw only what changed")
    }

    @Test func wordsGoOnceTheyAreSent() async throws {
        let kept = Kept()
        let answers: [String: ([String]) -> String?] = [
            "pr": { _ in
                #"{"version":1,"created":true,"pr":{"number":7,"title":"Draw less","url":"https://example.com/7","state":"open","checks":"none"}}"#
            },
            "pull-page": { _ in page() }, "pull-do": { _ in page() },
            "pull-more": { _ in #"{"version":1,"files":[{"path":"a.rs"}]}"# },
            "pull-diff": { _ in
                #"{"version":1,"diff":"diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -9,2 +9,3 @@\n one\n+two\n three\n"}"#
            },
        ]
        let there = try await open(kept, answers.merging(shipping) { $1 })
        defer { there.stop() }
        let book = try await write(there)
        book.message.text = "Draw less"
        #expect(!kept.isEmpty)
        book.commit()
        try await there.until { book.step == nil }
        #expect(there.asked("commit").last == ["commit", id, ScriptedComputer.key, "Draw less", "--", "a.rs"])
        #expect(kept.isEmpty)

        book.propose(try proposal("Draw less"))
        book.proposal?.title = "Draw only what changed"
        #expect(!kept.isEmpty)
        book.openPullRequest()
        try await there.until { book.step == nil }
        #expect(there.asked("pr").last?.contains("Draw only what changed") == true)
        #expect(book.issue == nil && kept.isEmpty)

        try book.notes.save(note("Why two?"))
        #expect(!kept.isEmpty)
        book.notes.handed(book.notes.notes)
        #expect(kept.isEmpty)

        let request = await pull(there)
        func send(_ press: () -> Void) async throws {
            #expect(!kept.isEmpty)
            press()
            try await there.until { request.acting == nil }
            #expect(request.issue == nil && kept.isEmpty)
        }
        request.write(.comment)
        request.comment = "Looks right"
        try await send(request.send)
        request.write(.changes)
        request.changes = "Split it"
        try await send(request.send)
        request.replies["one"] = "Yes."
        try await send { request.reply(to: "one") }
        request.lines["a.rs"] = PullLineDraft(anchor: try patch().anchor(2...2), text: "Why?")
        try await send { request.comment(on: "a.rs", now: true) }
        request.reviewer = " ada "
        there.answers["pull-do"] = { _ in "GitHub knows nobody of that name." }
        request.requestReview()
        try await there.until { request.acting == nil }
        #expect(request.issue != nil && request.reviewer == " ada " && !kept.isEmpty)
        request.issue = nil
        there.answers["pull-do"] = answers["pull-do"]
        try await send(request.requestReview)
        #expect(there.asked("pull-do").last?.suffix(2) == ["request", "ada"] && request.reviewer.isEmpty)
        // Emptied by hand is thrown away.
        request.comment = "No"
        #expect(!kept.isEmpty)
        request.comment = ""
        #expect(kept.isEmpty)
    }

    @Test func whatWasSentGoesFromTheRequestItWasSaidOf() async throws {
        let kept = Kept()
        var number = 7
        let there = try await open(kept, ["pull-page": { _ in page(number) }, "pull-do": { _ in nil }])
        defer { there.stop() }
        let request = await pull(there)
        request.write(.comment)
        request.comment = "Looks right"
        request.replies["one"] = "Yes."
        request.send()
        try await there.until { !there.asked("pull-do").isEmpty }
        // It was merged meanwhile, and the workspace has the next one.
        number = 9
        request.refresh()
        await request.settled()
        #expect(request.page?.number == 9 && request.comment.isEmpty)
        request.comment = "Looks right too"
        there.answers["pull-do"] = { _ in page(7) }
        there.release()
        try await there.until { request.acting == nil }
        #expect(request.page?.number == 9 && request.comment == "Looks right too")
        number = 7
        request.refresh()
        await request.settled()
        #expect(request.comment.isEmpty && request.replies == ["one": "Yes."])
    }

    /// A computer's list lacks a workspace for many a reason: its disk is
    /// away, or the list was read halfway. None of them takes its words.
    @Test func aListWithoutTheirWorkspaceTakesNoWords() async throws {
        let kept = Kept()
        var rows = [Row()]
        let there = try await open(kept, ["list": { _ in list(rows) }])
        changes(there).message.text = "Draw less"
        for next in [[Row(id: beside, folder: "/shop/later")], [], [Row()]] {
            rows = next
            there.host.projects.refresh(on: there.host)
            try await there.until { there.host.projects.catalog?.workspaces.map(\.id.word) == next.map(\.id) }
            #expect(!kept.isEmpty)
        }
        #expect(changes(there).message.text == "Draw less")
        there.stop()
        // Nor where the app is opened while the list lacks it.
        let without = try await open(kept, ["list": { _ in list([Row(id: beside, folder: "/shop/later")]) }])
        #expect(changes(without).message.text.isEmpty)
        changes(without).message.text = "Later"
        without.stop()
        let again = try await open(kept)
        defer { again.stop() }
        #expect(changes(again).message.text == "Draw less")
    }

    /// A project that was taken off the list has another id once it is added
    /// again, and the folder it always had.
    @Test func aProjectThatIsAddedAgainFindsItsWords() async throws {
        let kept = Kept()
        let own = try await open(kept, ["list": { _ in list([Row(folder: "/shop", made: false)]) }])
        changes(own).message.text = "Draw less"
        try changes(own).notes.save(note("Why two?"))
        own.stop()
        // The second time by the id that it has now.
        for _ in 0..<2 {
            let next = try await open(kept, ["list": { _ in list([Row(id: beside, folder: "/shop", made: false)]) }])
            #expect(changes(next).message.text == "Draw less")
            #expect(changes(next).notes.notes.map(\.text) == ["Why two?"])
            next.stop()
        }
        // A workspace that Moonship made was deleted on the computer, and
        // another one has its name and its folder since.
        let made = try await open(kept)
        changes(made).message.text = "Draw nothing"
        made.stop()
        let other = try await open(kept, ["list": { _ in list([Row(id: String(repeating: "d", count: 32))]) }])
        defer { other.stop() }
        #expect(changes(other).message.text.isEmpty)
    }

    /// What is written for all repositories of a folder without Git is found
    /// as the words of each of them are.
    @Test func aFolderThatHoldsRepositoriesFindsItsWordsToo() throws {
        /// The folder and each of its repositories, with ids that begin so.
        func parts(_ ids: String, alone: Bool = false) throws -> [ProjectWorkspace] {
            var list = try Told.repositories("lists", "inside a folder")
            var rows = try #require(list["workspaces"] as? [[String: Any]])
            if alone { rows[0]["repositories"] = nil }
            list["workspaces"] = [rows[0]]
            let text = Told.text(list).replacingOccurrences(of: "\"0000", with: "\"" + ids)
            let row = try #require(ProjectCatalog(reading: Data(text.utf8)).workspaces.first)
            return [row] + row.repos.map(row.alone)
        }
        func write(_ parts: [ProjectWorkspace], in kept: Kept) {
            let shelf = WorkShelf(store: kept.store)
            for part in parts {
                shelf.words(of: part.id.key, in: nil, among: parts, on: profile).together.text =
                    "Draw less in " + part.folder
            }
        }
        func read(_ parts: [ProjectWorkspace], in kept: Kept) -> [String] {
            let shelf = WorkShelf(store: kept.store)
            return parts.map { shelf.words(of: $0.id.key, in: nil, among: parts, on: profile).together.text }
        }
        let kept = Kept()
        write(try parts("aaaa"), in: kept)
        #expect(
            try read(parts("bbbb"), in: kept)
                == ["", "/api", "/web"].map { "Draw less in /home/dev/acme" + $0 })
        // Without any it is a folder nobody commits in.
        let none = Kept()
        write(try parts("aaaa", alone: true), in: none)
        #expect(!none.isEmpty)
        #expect(try read(parts("bbbb", alone: true), in: none) == [""])
    }

    /// Each repository of a piece of work has words of its own, and files
    /// that are open: what is said before it is deleted counts them all, and
    /// all of them go with it.
    @Test func aDeletionTakesWhatWasWrittenInEachRepository() async throws {
        let kept = Kept()
        var list = try Told.repositories("lists", "beside")
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        rows[1]["terminals"] = [1]
        list["workspaces"] = rows
        var plan = try Told.repositories("works", "deletion")
        (plan["workspace"], plan["terminals"]) = (rows[1]["id"], [Int]())
        let (listed, planned) = (Told.text(list), Told.text(plan))
        let deleted = Told.text(try Told.repositories("works", "deleted"))
        let there = try await open(
            kept, ["list": { _ in listed }, "delete": { $0.count == 2 ? planned : deleted }])
        defer { there.stop() }
        let (host, projects) = (there.host, there.host.projects)
        let bridge = try #require(host.bridge)
        let item = try #require(projects.row(for: 1)?.workspace)
        let server = try #require(item.repos.last)
        func said() async throws -> [String] {
            WorkspaceDeletion.lines(try await bridge.previewDeletion(item.id), on: host).filter { $0.0 == .lost }
                .map(\.1)
        }
        let nothing = try await said()
        #expect(nothing.count == 2)
        let file = FileShelf.of(host).one(ProjectDraft(.new(server.folder + "/new.txt"), root: ""))
        file.text = "Draw"
        defer { FileShelf.of(host).drop(file) }
        projects.words(of: server.id.key, in: nil, on: host).message.text = "Serve less"
        #expect(
            try await said() == nothing + [
                String(localized: "1 open file with changes you did not save."),
                String(localized: "Notes and messages you wrote there and did not send go too."),
            ])
        projects.words(of: item.id.key, in: nil, on: host).message.text = "Draw less"
        let done = try await projects.delete(try await bridge.previewDeletion(item.id), on: host, over: bridge)
        #expect(done.kept.count == 2 && kept.isEmpty)
    }

    @Test func wordsGoWithAWorkspaceThatIsDeletedHereAndWithItsComputer() async throws {
        let kept = Kept()
        var fate = "deleted"
        let answer: ([String]) -> String? = { words in
            words.count == 2
                ? #"{"version":1,"key":"\#(ScriptedComputer.key)","workspace":"\#(id)","name":"draw-less","folder":"\#(fate)","branch":"topic","terminals":[],"uncommitted":0,"commits":0,"more":0,"lost":[]}"#
                : #"{"version":1,"deleted":true,"stash":"","branch":""}"#
        }
        let there = try await open(kept, ["delete": answer])
        defer { there.stop() }
        let bridge = try #require(there.host.bridge)
        let item = try #require(there.host.projects.row(for: 1)?.workspace)
        func delete() async throws {
            let plan = try await bridge.previewDeletion(item.id)
            // What goes is said before it is asked.
            #expect(WorkspaceDeletion.lines(plan, on: there.host).contains { $0.0 == .lost } == (fate != "kept"))
            _ = try await there.host.projects.delete(plan, on: there.host, over: bridge)
        }
        let book = changes(there)
        let nothing = WorkspaceDeletion.lines(try await bridge.previewDeletion(item.id), on: there.host)
        #expect(!nothing.contains { $0.0 == .lost })
        book.message.text = "Draw less"
        there.answers["delete"] = { $0.count == 2 ? answer($0) : "It changed meanwhile." }
        await #expect(throws: (any Error).self) { try await delete() }
        #expect(!kept.isEmpty)
        // One that is only taken off the list stays where it is.
        there.answers["delete"] = answer
        fate = "kept"
        try await delete()
        #expect(!kept.isEmpty)
        fate = "deleted"
        try await delete()
        #expect(kept.isEmpty)
        // A page that is still open keeps nothing of it.
        book.message.text = "Gone"
        #expect(kept.isEmpty)

        let shelf = there.host.projects.shelf
        shelf.words(of: Data(beside.utf8), in: nil, on: profile).message.text = "Later"
        #expect(!kept.isEmpty)
        shelf.forget(profile.id)
        #expect(kept.isEmpty)
    }

    @Test func theWordsWrittenLongestAgoMakeRoomForNewOnes() throws {
        let kept = Kept()
        let shelf = WorkShelf(store: kept.store)
        func words(_ place: Int, of shelf: WorkShelf) -> WorkWords {
            shelf.words(of: Data(String(place).utf8), in: nil, on: profile)
        }
        func isKept(_ place: Int) -> Bool { !words(place, of: WorkShelf(store: kept.store)).message.text.isEmpty }
        for place in 0..<200 { words(place, of: shelf).message.text = "Words" }
        #expect(isKept(0) && isKept(199))
        // Written in again, it is not the oldest one any more.
        words(0, of: shelf).message.text = "More words"
        words(200, of: shelf).message.text = "Words"
        #expect(isKept(0) && !isKept(1) && isKept(2) && isKept(200))
        // The page that shows the one that went keeps what is written next.
        words(1, of: shelf).message.text = "Words again"
        #expect(isKept(1) && !isKept(2) && isKept(3))

        // One that tells no date is read all the same, and is the oldest.
        let slots = try #require(kept.store.array(forKey: "work-words") as? [Data])
        kept.store.set(
            try slots.map { data in
                var slot = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
                let words = slot["words"] as? [String: Any]
                if (words?["message"] as? [String: Any])?["text"] as? String == "More words" { slot["written"] = nil }
                return try JSONSerialization.data(withJSONObject: slot)
            }, forKey: "work-words")
        #expect(isKept(0))
        let again = WorkShelf(store: kept.store)
        withExtendedLifetime(again) { words(201, of: again).message.text = "Words" }
        #expect(!isKept(0) && isKept(3) && isKept(201))
    }

    /// The chats' words are in the same store of the app, and it has an end.
    @Test func longWordsInManyPlacesLeaveRoomForTheChats() throws {
        let kept = Kept()
        let shelf = WorkShelf(store: kept.store)
        func words(_ place: Int, of shelf: WorkShelf) -> WorkWords {
            shelf.words(of: Data(String(place).utf8), in: nil, on: profile)
        }
        func length(_ place: Int) -> Int { words(place, of: WorkShelf(store: kept.store)).message.text.count }
        func size() throws -> Int {
            try #require(kept.store.array(forKey: "work-words") as? [Data]).reduce(0) { $0 + $1.count }
        }
        let long = String(repeating: "x", count: 200 << 10)
        words(99, of: shelf).message.text = "Words"
        for place in 0..<10 { words(place, of: shelf).message.text = long }
        #expect(length(99) == 5 && (0..<10).allSatisfy { length($0) == long.count })
        // Written in again, it is not the oldest one any more.
        words(0, of: shelf).message.text += "y"
        // The oldest is short, and its room is not enough: the next goes too.
        words(10, of: shelf).message.text = long
        #expect(length(99) == 0 && length(1) == 0 && length(0) == long.count + 1)
        #expect((2...10).allSatisfy { length($0) == long.count })
        #expect(try size() <= 2 << 20)
        // A paste that is too large for its own place costs no other its words.
        words(2, of: shelf).message.text = String(repeating: "z", count: 256 << 10)
        #expect((2...10).allSatisfy { length($0) == long.count })
    }

    /// A paste that nobody would type costs no other words.
    @Test func whatIsTooLargeToKeepTakesNothingWithIt() async throws {
        let kept = Kept()
        let first = try await open(kept)
        changes(first).message.text = "Draw less"
        try changes(first).notes.open(note(String(repeating: "long ", count: 8_000)))
        try changes(first).notes.open(note(String(repeating: "x", count: 2 << 20), on: "b.rs"))
        #expect(changes(first).notes.draft(on: ReviewSource("b.rs", staged: false, version: nil))?.written == true)
        first.stop()
        let next = try await open(kept)
        defer { next.stop() }
        #expect(changes(next).message.text == "Draw less")
        // One that is too long for an agent is a person's words all the same.
        let long = changes(next).notes.draft(on: ReviewSource("a.rs", staged: false, version: nil))
        #expect(long?.text.count == 40_000)
    }

    /// Two windows show the same workspace, each over a connection of its own.
    @Test func everyWindowWritesInTheSameWords() async throws {
        let kept = Kept()
        let one = try await open(kept, shipping)
        let two = try await open(kept)
        two.host.projects.shelf = one.host.projects.shelf
        defer {
            one.stop()
            two.stop()
        }
        let book = try await write(one)
        book.message.text = "Draw"
        #expect(changes(two).message.text == "Draw")
        changes(two).message.text += " less"
        #expect(book.message.text == "Draw less")
        try changes(two).notes.save(note("Why two?"))
        #expect(book.notes.notes.map(\.text) == ["Why two?"])
        // While one commits, the next message is written in the other.
        let answer = one.answers["commit"]
        one.answers["commit"] = { $0.count == 2 ? answer?($0) : nil }
        book.commit()
        try await one.until { one.asked("commit").last?.count ?? 0 > 2 }
        changes(two).message = CommitWords(text: "Draw nothing", proposed: "")
        one.answers["commit"] = answer
        one.release()
        try await one.until { book.step == nil }
        #expect(book.issue == nil && book.field == nil && book.message.text == "Draw nothing")
    }

    @Test func notesOfAFolderAreTheWorkspacesThatItTurnsOutToBe() async throws {
        let kept = Kept()
        var rows = [Row()]
        let first = try await open(kept, ["list": { _ in list(rows) }])
        try changes(first).notes.save(note("The first"))
        try changes(first).notes.open(note("Half a thought"))
        // The next time a page is open before the list is there.
        first.host.projects.disconnect()
        first.host.facts[2] = Facts(id: 2)
        first.host.facts[2]?.folder = "/shop/draw-less"
        let other = Terminal(id: 2, host: first.host)
        first.host.terminals[2] = other
        let early = first.host.projects.changes(of: other, on: first.host)
        #expect(early.item == nil && early.notes.notes.isEmpty)
        try early.notes.save(note("The second", on: "b.rs"))
        try early.notes.open(note("Another thought"))
        first.stop()

        rows[0].terminals = [1, 2]
        let next = try await open(kept, ["list": { _ in list(rows) }])
        defer { next.stop() }
        next.host.facts[1] = Facts(id: 1)
        // A tab that only went to another folder takes nothing from there.
        next.host.facts[1]?.folder = "/elsewhere"
        let away = next.host.projects.shelf.words(of: nil, in: Data("/elsewhere".utf8), on: profile)
        try away.notes.save(note("Not of this one", on: "c.rs"))
        #expect(changes(next).notes.notes.map(\.text) == ["The first"] && away.notes.notes.count == 1)
        next.host.projects.forget()
        next.host.projects.refresh(on: next.host)
        try await next.until { next.host.projects.row(for: 1)?.workspace != nil }
        next.host.facts[1]?.folder = "/shop/draw-less"
        let book = changes(next)
        #expect(book.notes.notes.map(\.text) == ["The first", "The second", "Half a thought"])
        #expect(book.notes.draft(on: ReviewSource("a.rs", staged: false, version: nil))?.text == "Another thought")
    }
}
