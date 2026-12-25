import Foundation
import MoonshipBridge
import SwiftUI
import Testing

@testable import Moonship

/// Changes of a workspace with several Git repositories: which one the
/// button is for, and what is done in it alone.
@MainActor @Suite(.serialized) struct RepositoriesTests {
    /// The button's words for the chosen one, as the page writes them.
    private func button(_ there: ToldRepositories, _ several: Repositories) throws -> String {
        let book = there.host.projects.changes(of: there.terminal, on: there.host, in: several.chosen)
        let ship = try #require(book.ship)
        let count = book.choice.taken.count
        let main = try #require(ChangesSteps.main(ship))
        return ChangesSteps.title(main.step, ship, taking: count, in: book.short)
    }

    private func either(_ english: String, _ turkish: String) -> [String] { [english, turkish] }

    private func begins(_ said: String?, _ english: String, _ turkish: String) -> Bool {
        either(english, turkish).contains { said?.hasPrefix($0) == true }
    }

    /// Commits in the chosen one as the page's button and field do.
    private func commit(_ words: String, _ there: ToldRepositories, _ several: Repositories) async throws {
        let book = there.host.projects.changes(of: there.terminal, on: there.host, in: several.chosen)
        try await there.computer.until { several.takes(book.key) && book.ship != nil && book.step == nil }
        book.begin(.commit)
        await book.ended()
        book.message = CommitWords(text: words, proposed: "")
        book.commit()
        await book.ended()
        await book.settled()
    }

    /// Commits in all that have something to it, with `words` in the field
    /// for all of them, and waits until that is over.
    private func commitAll(_ words: String, _ there: ToldRepositories, _ several: Repositories) async throws {
        try await there.computer.until { several.ready && several.takesPress }
        if several.field == nil { several.write(try #require(several.together(push: false))) }
        try await there.computer.until {
            several.field.map(several.isRead) == true && several.ready && several.takesPress
        }
        several.message = CommitWords(text: words, proposed: "")
        several.commit()
        try await there.computer.until { several.round == nil }
    }

    /// Two that have something to commit: of web what is staged there, of
    /// server both its files.
    private func both(_ change: (inout ToldRepositories.Repository) -> Void = { _ in }) async throws
        -> ToldRepositories
    {
        try await ToldRepositories("beside", row: 1) {
            $0[1].files = [("db.rs", false), ("api.rs", false)]
            change(&$0[0])
        }
    }

    /// From now on `name` cannot be read whole, until what this gives back is
    /// called.
    private func breaks(_ name: String, _ there: ToldRepositories) throws -> () -> Void {
        let answer = try #require(there.computer.answers["ship"])
        let id = there.repositories[try there.at(name)].id
        there.computer.answers["ship"] = { words in
            let isAsked = words[1] == id && !words.contains("--repositories")
            return answer(words).map { isAsked ? "Git did not answer in time." : $0 }
        }
        return { there.computer.answers["ship"] = answer }
    }

    // MARK: What stands there

    @Test func theFirstWithChangesIsChosenAndTheButtonNamesIt() async throws {
        // Beside each other: the work's own has changes.
        let beside = try await ToldRepositories("beside", row: 1)
        defer { beside.stop() }
        var several = try await beside.open()
        #expect(beside.names([several.chosen]) == ["web"])
        #expect(several.order.changed.map(\.name) == ["web"] && several.order.quiet.map(\.name) == ["server"])
        #expect(several.isOpen(beside.key("web")) && several.files == 3)
        #expect(either("Commit 2 Files in web…", "web: 2 Dosyayı Commit Et…").contains(try button(beside, several)))
        // The second one has a commit to push, and no change: its heading says so.
        let look = try #require(several.looks[beside.key("server")])
        let waits = try #require(RepositoryWords.waiting(look))
        #expect(either("1 commit to push", "Gönderilecek 1 commit").contains(waits.words) && !waits.held)
        #expect(waits.ink == Ink.secondary)
        #expect(several.haveRequest && several.pull?.number == 12)

        // In a folder without Git, and in a repository that holds another.
        let folder = try await ToldRepositories("inside a folder", row: 1)
        defer { folder.stop() }
        several = try await folder.open()
        #expect(folder.names([several.chosen]) == ["api"])
        let paused = try #require(several.looks[folder.key("api")])
        let held = try #require(RepositoryWords.waiting(paused))
        #expect(either("2 conflicts", "2 çakışma").contains(held.words) && held.held)
        // Red as the files in conflict are; amber once they are settled and
        // only Git waits.
        #expect(held.ink == Ink.failedText)
        let merging = RepositoryLook(branch: paused.branch, files: 2, paused: "merge")
        let settled = try #require(RepositoryWords.waiting(merging))
        #expect(either("Merging", "Birleştiriliyor").contains(settled.words) && settled.held)
        #expect(settled.ink == Ink.waitingText)
        let inside = try await ToldRepositories("inside a repository", row: 0)
        defer { inside.stop() }
        several = try await inside.open()
        // Not the project's own: that has nothing to commit.
        #expect(inside.names([several.chosen]) == ["engine"])
        #expect(several.order.changed.map(\.name) == ["engine"] && several.order.quiet.map(\.name) == ["app", "site"])
        // One whose folder is gone says so, and is not to be chosen.
        let site = try #require(several.all.last)
        #expect(!several.isThere(site) && several.looks[site.id.key]?.problem == "Its folder is not there.")
        several.press(site.id.key)
        #expect(inside.names([several.chosen]) == ["engine"])
    }

    /// The folder of the chosen one goes while its page is open: that stands
    /// at its name, and there is no message, button or step for it. With the
    /// folder all of it is there again. The list of projects is read anew once
    /// each time.
    @Test func oneWhoseFolderGoesSaysSoAndIsThereAgainWithIt() async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.key("server"))
        let book = there.book("web")
        try await there.computer.until { several.takesPress && book.ship != nil }
        book.begin(.commit)
        book.message = CommitWords(text: "Sign in once", proposed: "")
        let lists = there.computer.asked("list").count
        there.repositories[0].isGone = true
        several.look()
        try await there.computer.until { book.ship?.git == false && several.all.first?.isMissing == true }
        let gone = try #require(several.all.first)
        #expect(several.chosen == web && !several.isThere(gone))
        #expect(several.looks[web]?.problem == "Its folder is not there.")
        #expect(several.order.changed.map(\.name) == ["server"])
        // Nothing stands there of what was read of it before.
        #expect(book.field == nil && book.ship.flatMap(ChangesSteps.main) == nil)
        #expect(book.files.isEmpty && book.ship?.branch.isEmpty == true && book.ship?.commits == nil)
        await several.looked()
        await several.looked()
        #expect(there.computer.asked("list").count == lists + 1)
        // Another one takes a press as ever.
        several.press(server)
        try await there.computer.until { several.chosen == server && several.takesPress }
        #expect(
            either("Commit 2 Files in server…", "server: 2 Dosyayı Commit Et…").contains(try button(there, several)))
        there.repositories[0].isGone = false
        await several.looked()
        try await there.computer.until { several.all.first.map(several.isThere) == true }
        #expect(there.computer.asked("list").count == lists + 2)
        several.press(web)
        try await there.computer.until { several.chosen == web && book.ship?.git == true && several.takesPress }
        #expect(either("Commit 2 Files in web…", "web: 2 Dosyayı Commit Et…").contains(try button(there, several)))
        #expect(book.message.text == "Sign in once")
    }

    /// One that was read whole after its folder went, and before the look at
    /// all of them told so, does not say that nothing changed there.
    @Test func aFolderThatIsGoneIsNotOneWithoutChanges() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let several = try await there.open()
        let book = there.book("web")
        await book.settled()
        there.repositories[0].isGone = true
        book.refresh(github: false)
        try await there.computer.until { several.looks[there.key("web")]?.problem == RepositoryWords.gone }
        #expect(several.all.first.map(several.isThere) == false && book.ship?.git == false)
    }

    @Test func oneWithoutItsRepositorySaysSoAsSoonAsItIsRead() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let several = try await there.open()
        let book = there.book("web")
        await book.settled()
        let lists = there.computer.asked("list").count
        there.repositories[0].isBare = true
        book.refresh(github: false)
        try await there.computer.until {
            several.looks[there.key("web")]?.problem == "There is no Git repository in this folder."
        }
        #expect(several.all.first.map(several.isThere) == false && book.ship?.git == false)
        #expect(there.computer.asked("list").count == lists)
    }

    @Test func anAmendWaitsForItsFolderWithoutAWord() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let key = String(repeating: "ab", count: 32)
        there.computer.answers["amend"] = { _ in
            """
            {"version":1,"key":"\(key)","branch":"ms/fix","head":"1","message":"Keep the login","on":"","paths":[],\
            "hooks":false,"signed":false}
            """
        }
        let several = try await there.open()
        let book = there.book("web")
        try await there.computer.until { several.takesPress && book.ship != nil }
        book.writeAmend()
        try await there.computer.until { book.field == .amend }
        book.amended.text = "Keep the login for a month"
        there.repositories[0].isGone = true
        several.look()
        try await there.computer.until { book.ship?.git == false }
        #expect(book.field == nil && book.result == nil)
        there.repositories[0].isGone = false
        await several.looked()
        try await there.computer.until { book.ship?.git == true }
        book.writeAmend()
        try await there.computer.until { book.field == .amend }
        #expect(book.amended.text == "Keep the login for a month")
    }

    /// One whose page could not be read is called by its repository too, with
    /// its own title as far as that is known.
    @Test func whereThePageOfARequestIsNotThereItIsCalledByItsRepository() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let server = try #require(there.repositories.first { $0.name == "server" })
        let why = "This computer cannot reach GitHub. Check its connection, then refresh."
        there.computer.answers["pull-page"] = { _ in why }
        there.computer.answers["pulls"] = { _ in
            #"{"version":1,"pulls":[{"workspace":"\#(server.id)","number":8,"title":"Keep the login","state":"open"}]}"#
        }
        let book = there.host.projects.pull(of: there.terminal, on: there.host, in: there.key("server"))
        #expect(book.heading == nil)
        book.refresh()
        await book.settled()
        #expect(book.page == nil && book.failure == why && book.heading == "server #8 Keep the login")
    }

    /// The look at all of them asks no server. A pull request that was opened
    /// just now stays at its repository's name as another is chosen, though the
    /// computer has not noted it yet. What it notes later is taken, and nothing
    /// of a pull request goes along to another branch.
    @Test func aPullRequestThatWasJustOpenedStaysAtItsName() async throws {
        let there = try await ToldRepositories("beside", row: 1) {
            $0[0].files = []
            $0[0].look["pull"] = nil
            $0[1].files = [("db.rs", false)]
        }
        defer { there.stop() }
        let several = try await there.open()
        let (web, server, book) = (there.key("web"), there.key("server"), there.book("web"))
        several.press(web)
        try await there.computer.until { several.chosen == web && several.takesPress && book.ship != nil }
        #expect(several.looks[web]?.pull == nil)
        func pull(_ checks: String) -> [String: Any] {
            [
                "number": 128, "url": "https://github.com/acme/web/pull/128", "state": "open", "checks": checks,
                "title": "Keep people signed in", "base": "main",
            ]
        }
        there.repositories[0].look["pull"] = pull("passing")
        book.refresh(github: true)
        try await there.computer.until { several.looks[web]?.pull != nil }
        // The computer itself has not looked at GitHub since.
        there.repositories[0].look["pull"] = nil
        several.press(server)
        try await there.computer.until { several.chosen == server }
        func mark() -> [String] { several.looks[web]?.pull.map { ["\($0.number)", $0.state, $0.checks] } ?? [] }
        for _ in 0..<2 { await several.looked() }
        #expect(mark() == ["128", "open", "passing"])
        there.repositories[0].look["pull"] = pull("running")
        for _ in 0..<2 { await several.looked() }
        #expect(mark() == ["128", "open", "running"])
        there.repositories[0].look["pull"] = nil
        there.repositories[0].look["branch"] = "ms/other"
        await several.looked()
        #expect(mark().isEmpty)
    }

    @Test func aProjectOfOneRepositoryAndAnEarlierComputerAskNothingOfSeveral() async throws {
        for name in ["one", "an earlier version"] {
            var list = try Told.repositories("lists", name)
            var rows = try #require(list["workspaces"] as? [[String: Any]])
            rows[0]["terminals"] = [1]
            list["workspaces"] = rows
            let text = Told.text(list)
            let there = try await ScriptedComputer([
                "list": { _ in text },
                "ship": { _ in #"{"version":1,"branch":"main","files":0,"step":"none","next":"none"}"# },
            ])
            defer { there.stop() }
            let (host, terminal) = (there.host, there.terminal)
            #expect(host.projects.repositories(of: terminal, on: host) == nil)
            #expect(host.repositories(of: terminal).isEmpty)
            let row = try #require(host.projects.row(for: 1)?.workspace)
            host.projects.look(at: row, on: host)
            try await there.until { host.projects.ships[row.id.key] != nil }
            #expect(there.asked("ship").allSatisfy { !$0.contains("--repositories") })
            #expect(host.projects.called(row.id.key) == nil)
            #expect(host.projects.changes(of: terminal, on: host).named("Commit") == "Commit")
        }
    }

    /// The only one in a folder without Git is not named to a person. The
    /// computer reads it by its id, for a Terminal there stands above it, and
    /// an agent is told which one is meant.
    @Test func theOnlyOneInAFolderIsNamedToAgentsAlone() async throws {
        let there = try await ToldRepositories("inside a folder", row: 1, only: ["web"]) {
            $0[0].files = [("src/web.rs", false)]
            $0[0].look["pull"] = [
                "number": 12, "state": "open", "checks": "passing", "url": "https://github.com/acme/web/pull/12",
            ]
        }
        defer { there.stop() }
        let (host, web) = (there.host, there.key("web"))
        #expect(host.projects.repositories(of: there.terminal, on: host) == nil && host.projects.called(web) == nil)
        let row = try #require(host.projects.row(for: 1)?.workspace)
        #expect(row.on == "ms/fix" && !row.isGit)
        // What the closed panel and the row's menu say of it is what is seen there.
        #expect(host.projects.files(of: row, on: host) == nil && host.projects.request(of: row, on: host) == nil)
        host.projects.look(at: row, on: host)
        try await there.computer.until { host.projects.ships[web] != nil }
        #expect(there.computer.asked("ship").allSatisfy { Data($0[1].utf8) == web && !$0.contains("--repositories") })
        #expect(host.projects.files(of: row, on: host) == 1)
        let request = try #require(host.projects.request(of: row, on: host))
        #expect(request.number == 12 && request.repository == nil)
        #expect(host.projects.looks(of: row, on: host)[web]?.changed == true)
        let book = host.projects.changes(of: there.terminal, on: host)
        #expect(book.named("Commit") == "Commit")
        #expect(
            book.about("Fix it")
                == "Fix it\n\nThis is about the repository web, in /home/dev/Moonship Workspaces/acme-0000/fix/web.")
    }

    /// More without changes than three stand in one row; the chosen one is
    /// never among them, nor one that has something else to say.
    @Test func manyWithoutChangesStandTogether() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["a", "b", "c", "d", "e"])
        defer { there.stop() }
        let several = try await there.open()
        #expect(several.order.folded == 5 && several.order.quiet.map(\.name) == ["server"])
        #expect(try Told.turkish("%lld more without changes", 5) == "Değişiklik olmayan 5 depo daha")
        several.press(there.key("c"))
        try await there.computer.until { several.chosen == there.key("c") }
        #expect(several.order.folded == 4 && several.order.quiet.map(\.name) == ["server", "c"])
        several.showQuiet()
        #expect(several.order.folded == 0 && several.order.quiet.map(\.name) == ["server", "a", "b", "c", "d", "e"])
    }

    /// One whose own programs wait for a yes is as any other until there is
    /// something to commit in it: that waits, and its name says so.
    @Test func oneWhoseProgramsWaitSaysSoWithItsFiles() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["a", "b", "c"]) { all in
            all[1].ahead = 0
            all[1].look["pull"] = nil
            all[1].look["allow"] = true
            all[1].look["problem"] = "This repository’s own Git settings run programs."
        }
        defer { there.stop() }
        let several = try await there.open()
        let server = there.key("server")
        let quiet = try #require(several.looks[server])
        #expect(quiet.waits && quiet.problem.isEmpty && RepositoryWords.waiting(quiet) == nil)
        #expect(several.order.folded == 4)
        there.repositories[1].files = [("db.rs", true)]
        several.look()
        try await there.computer.until { several.looks[server]?.files == 1 && there.book("server").ship != nil }
        let changed = try #require(several.looks[server])
        let words = RepositoryWords.waiting(changed)?.words ?? ""
        #expect(either("Waits for your Allow", "İzninizi bekliyor").contains(words) && changed.problem.isEmpty)
    }

    /// The names stay where they are as one of them is pushed: the next press
    /// must not find another there.
    @Test func aPushMovesNoName() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["a", "b", "c"]) { $0[4].ahead = 1 }
        defer { there.stop() }
        let several = try await there.open()
        #expect(several.order.quiet.map(\.name) == ["server", "a", "b", "c"] && several.order.folded == 0)
        there.repositories[4].ahead = 0
        several.look()
        try await there.computer.until { several.looks[there.key("c")]?.ahead == 0 }
        #expect(several.order.quiet.map(\.name) == ["server", "a", "b", "c"] && several.order.folded == 0)
    }

    /// With more than four that have changes the page would be all files:
    /// only the chosen one's stand there, until a name is pressed.
    @Test func ofManyWithChangesOnlyTheChosenOneIsOpen() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["a", "b", "c", "d"]) {
            for i in $0.indices where i != 1 { $0[i].files = [("x.rs", false)] }
        }
        defer { there.stop() }
        let several = try await there.open()
        #expect(several.order.changed.map(\.name) == ["web", "a", "b", "c", "d"])
        #expect(several.all.filter { several.isOpen($0.id.key) }.map(\.name) == ["web"])
        several.press(there.key("b"))
        try await there.computer.until { several.chosen == there.key("b") }
        #expect(several.all.filter { several.isOpen($0.id.key) }.map(\.name) == ["web", "b"])
    }

    /// A connection that goes while they are looked at leaves their names in
    /// sight. A computer that is only slow is waited for.
    @Test func aConnectionThatGoesLeavesTheNamesThere() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        there.holds = ["ship web"]
        let several = try #require(there.host.projects.repositories(of: there.terminal, on: there.host))
        there.arrive(at: several)
        try await there.computer.until { !there.computer.asked("ship").isEmpty }
        try await Task.sleep(for: .milliseconds(1_100))
        #expect(!several.shown)
        there.stop()
        there.host.bridge = nil
        there.host.state = .suspended
        try await there.computer.until { several.shown }
        #expect(several.order.quiet.map(\.name) == ["web", "server"] && several.looks.isEmpty)
    }

    // MARK: Choosing

    @Test func aPressOnANameTurnsTheButtonAndARowDoesNot() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[1].files = [("db.rs", false)] }
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.key("server"))
        #expect(several.chosen == web && several.takes(web) && several.isOpen(server))
        several.press(server)
        try await there.computer.until { several.chosen == server }
        // The name on the button is new: for half a second it takes nothing,
        // and never a press that was meant for the one before.
        #expect(!several.takes(server) && !several.takes(web))
        #expect(several.isOpen(web) && several.isOpen(server))
        try await there.computer.until { several.takes(server) }
        #expect(!several.takes(web))
        #expect(either("Commit 1 File in server…", "server: 1 Dosyayı Commit Et…").contains(try button(there, several)))
        // Pressed again it folds, and stays the chosen one.
        several.press(server)
        #expect(several.chosen == server && !several.isOpen(server))
        // The order is the computer's, whichever is chosen.
        #expect(several.order.changed.map(\.name) == ["web", "server"])
    }

    @Test func whatWasTypedForOneWaitsThere() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[1].files = [("db.rs", false)] }
        defer { there.stop() }
        // Words are kept of a computer that was verified.
        there.host.profile.endpoint.fingerprints = ["SHA256:office"]
        let several = try await there.open()
        let web = there.book("web")
        web.begin(.commit)
        await web.ended()
        web.message = CommitWords(text: "Half a sentence", proposed: "")
        several.press(there.key("server"))
        try await there.computer.until { several.chosen == there.key("server") }
        let server = there.book("server")
        #expect(server !== web && !server.message.written)
        server.message = CommitWords(text: "Another", proposed: "")
        // The page is left and opened again: both are where they were.
        there.arrive(at: several)
        #expect(there.book("web").message.text == "Half a sentence" && there.book("server").message.text == "Another")
        let kept = there.host.projects.words(of: there.key("web"), in: nil, on: there.host)
        #expect(kept.message.text == "Half a sentence")
        #expect(there.did.isEmpty)
    }

    /// What is asked for while web is on the button is done in web, however
    /// late the answers come and whatever is chosen meanwhile.
    @Test func aLateAnswerCommitsAndPushesNowhereElse() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["docs"]) {
            $0[0].files = [("a.rs", true)]
            $0[0].ahead = 1
            $0[1].files = [("db.rs", true)]
            $0[2].files = [("guide.md", true)]
        }
        defer { there.stop() }
        let several = try await there.open()
        let (web, docs) = (there.book("web"), there.key("docs"))
        web.begin(.commit)
        await web.ended()
        web.message = CommitWords(text: "For web", proposed: "")
        there.holds = ["commit web"]
        #expect(several.takes(web.key))
        web.commit()
        try await there.computer.until { !there.computer.asked("commit").isEmpty }
        several.press(docs)
        try await there.computer.until { several.takes(docs) }
        there.release()
        await web.ended()
        #expect(there.did == ["commit web: For web"])
        // It was done where nobody looks any more: the choice stays, and does
        // not go on to the next one after web either. It is told of there.
        #expect(several.chosen == docs && there.repositories.map(\.files.count) == [0, 1, 1])
        #expect(either("Committed in web.", "web commit edildi.").contains(several.said ?? ""))
        // Back in web nothing moves by itself.
        several.press(web.key)
        #expect(several.chosen == web.key && several.said == nil)
        several.press(docs)
        there.holds = ["push web"]
        web.push()
        try await there.computer.until { !there.computer.asked("push").isEmpty }
        #expect(several.chosen == docs)
        there.release()
        await web.ended()
        #expect(there.did == ["commit web: For web", "push web"] && there.repositories[1].ahead == 1)
    }

    @Test func onlyACommitThatLeavesNothingGoesOnToTheNext() async throws {
        let there = try await ToldRepositories("beside", row: 1) {
            $0[1].files = [("db.rs", true)]
            // All of web is staged but one file.
            $0[0].files = [("a.rs", true), ("b.rs", false)]
        }
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.key("server"))
        try await commit("One", there, several)
        #expect(there.did == ["commit web: One"] && several.chosen == web && several.said == nil)
        try await commit("Two", there, several)
        try await there.computer.until { several.chosen == server }
        #expect(either("Committed in web.", "web commit edildi.").contains(several.said ?? ""))
        #expect(several.bring?.key == server && !several.takes(server))
        // Neither a push nor a commit with nothing left anywhere moves it.
        try await commit("Three", there, several)
        #expect(several.chosen == server)
        there.book("server").push()
        await there.book("server").ended()
        #expect(several.chosen == server && there.did.last == "push server" && there.repositories[0].ahead == 2)
    }

    // MARK: All of them

    @Test func oneMessageCommitsInAllAndStopsAtTheFirstThatRefuses() async throws {
        let there = try await ToldRepositories("beside", row: 1) {
            $0[1].files = [("db.rs", false), ("api.rs", false)]
        }
        defer { there.stop() }
        let several = try await there.open()
        let step = try #require(several.together(push: false))
        // Of web what is staged there, of server all it has.
        #expect(step.names == ["web", "server"] && step.files == 4)
        #expect(
            either("Commit 4 Files in web and server…", "web ve server: 4 Dosyayı Commit Et…")
                .contains(RepositoryWords.title(step)))
        there.refuses["server"] = "A hook stopped the commit."
        several.write(step)
        try await there.computer.until { several.field.map(several.isRead) == true && several.ready }
        several.message = CommitWords(text: "Both", proposed: "")
        several.commit()
        #expect(several.round != nil && several.together(push: false) == nil)
        try await there.computer.until { several.round == nil }
        #expect(there.did == ["commit web: Both"] && several.chosen == there.key("server"))
        #expect(
            begins(
                several.said, "Committed in web. server was not committed: ",
                "web commit edildi. server commit edilmedi: "))
        // The message stands where it was written, for the one that is left,
        // and in no field of one alone.
        let left = try #require(several.field)
        #expect(
            either("Commit 2 Files in server…", "server: 2 Dosyayı Commit Et…").contains(RepositoryWords.title(left)))
        #expect(several.message.text == "Both")
        #expect(there.book("server").field == nil && !there.book("server").message.written)
        try await commitAll("Both", there, several)
        #expect(there.did.last == "commit server: Both")
        #expect(either("Committed in server.", "server commit edildi.").contains(several.said ?? ""))
        #expect(several.message.text.isEmpty && several.field == nil)
    }

    /// The message in sight is the one that goes. What was typed for one
    /// alone waits in its own field, and is its message where none is in
    /// sight.
    @Test func theMessageInSightIsTheOneThatGoes() async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.book("server"))
        several.press(server.key)
        try await there.computer.until { several.takes(server.key) }
        server.begin(.commit)
        server.message = CommitWords(text: "wip, ask Ada", proposed: "")
        server.stopWriting()
        several.press(web)
        try await there.computer.until { several.takes(web) }
        try await commitAll("Add the login", there, several)
        #expect(there.did == ["commit web: Add the login", "commit server: Add the login"])
        #expect(either("Committed in web and server.", "web ve server commit edildi.").contains(several.said ?? ""))
        #expect(server.message.text == "wip, ask Ada")
        // Left empty, each gets one of its own; what went leaves its field.
        there.repositories[0].files = [("c.rs", true)]
        there.repositories[1].files = [("db.rs", true)]
        several.look()
        try await there.computer.until {
            several.looks[web]?.files == 1 && several.looks[server.key]?.files == 1
        }
        try await commitAll("", there, several)
        #expect(there.did.suffix(2) == ["commit web: Change web", "commit server: wip, ask Ada"])
        #expect(server.message.text.isEmpty)
    }

    /// A message a hook refuses is mended where it stands, and goes as it is
    /// then in all that are left: none kept the old one for itself.
    @Test func aRefusedMessageIsMendedForAllThatAreLeft() async throws {
        let there = try await both()
        defer { there.stop() }
        there.computer.answers["refused"] = { _ in #"{"version":1,"output":"feat: or fix: is missing"}"# }
        let several = try await there.open()
        there.refuses["web"] =
            "A hook of this repository refused the commit. Read what it said, or hand it to the agent."
        try await commitAll("add login", there, several)
        let web = there.book("web")
        #expect(there.did.isEmpty && several.chosen == web.key)
        // What its agent is handed has the message that was refused.
        #expect(web.refusal?.message == "add login" && web.refusal?.files.count == 2)
        #expect(several.message.text == "add login" && several.field?.names == ["web", "server"])
        #expect(web.field == nil && !web.message.written)
        try await commitAll("feat: add login", there, several)
        #expect(there.did == ["commit web: feat: add login", "commit server: feat: add login"])
        #expect(several.message.text.isEmpty && several.field == nil)
    }

    /// A commit would take the place of the one that is amended: nothing goes
    /// anywhere, that repository is chosen, and its field says why.
    @Test func anAmendThatIsOpenComesBeforeACommitInAll() async throws {
        let there = try await both()
        defer { there.stop() }
        there.repositories[1].files = [("db.rs", true), ("api.rs", false)]
        let several = try await there.open()
        let server = there.book("server")
        server.begin(.amend)
        several.write(try #require(several.together(push: false)))
        #expect(several.field == nil && several.chosen == server.key && server.field == .amend)
        #expect(several.bring?.key == server.key)
        let says = either(
            "server: Finish or cancel the amend first.",
            "server: Önce son commit’i düzeltmeyi bitirin ya da vazgeçin.")
        #expect(says.contains(several.said ?? ""))
        // What was said over the field goes with it.
        server.stopWriting()
        #expect(several.said == nil)
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both", "commit server: Both"])
    }

    /// There is one field at the foot: that of a step in one alone takes the
    /// place of the one for all, whose words wait.
    @Test func theFieldOfOneTakesThePlaceOfTheOneForAll() async throws {
        let there = try await both()
        defer { there.stop() }
        there.repositories[1].files = [("db.rs", true)]
        let several = try await there.open()
        several.write(try #require(several.together(push: false)))
        several.message = CommitWords(text: "Both", proposed: "")
        let web = there.book("web")
        web.begin(.amend)
        #expect(several.field == nil && web.field == .amend)
        web.stopWriting()
        several.write(try #require(several.together(push: false)))
        #expect(several.message.text == "Both" && several.field?.names == ["web", "server"])
    }

    /// What is done in one chooses it, as a tick does: the yes to a question
    /// that has its name, and Undo of what was thrown away there.
    @Test func whatIsDoneInOneChoosesIt() async throws {
        let there = try await both()
        defer { there.stop() }
        there.computer.answers["discard"] = {
            $0.count == 2
                ? #"{"version":1,"key":"\#(ScriptedComputer.key)","paths":["db.rs"]}"#
                : #"{"version":1,"kept":"\#(ScriptedComputer.key)","message":"Discarded 1 file."}"#
        }
        there.computer.answers["restore"] = { _ in #"{"version":1,"message":"Brought 1 file back."}"# }
        let several = try await there.open()
        // It is asked in server while its person went on in web.
        let (web, server) = (there.key("web"), there.book("server"))
        server.take(.discard)
        try await there.computer.until { server.question != nil && server.step == nil }
        let asks = try #require(server.question)
        server.question = nil
        #expect(several.chosen == web)
        asks.yes()
        #expect(several.chosen == server.key)
        await server.ended()
        several.turn(to: web)
        let other = try #require(several.undos.first)
        #expect(several.undos.count == 1 && other.name == "server" && other.book === server)
        other.book.undoDiscard()
        #expect(several.chosen == server.key)
        await server.ended()
        #expect(server.result == "Brought 1 file back." && server.stash == nil)
    }

    /// One file is kept before its changes go, two are: each question says so
    /// in words of its own.
    @Test func theQuestionBeforeADiscardSpeaksOfOneFileAsOfOne() async throws {
        let there = try await both()
        defer { there.stop() }
        _ = try await there.open()
        let server = there.book("server")
        var said = [String]()
        for paths in [#"["db.rs"]"#, #"["db.rs","rows.rs"]"#] {
            there.computer.answers["discard"] = { _ in
                #"{"version":1,"key":"\#(ScriptedComputer.key)","paths":\#(paths)}"#
            }
            server.take(.discard)
            try await there.computer.until { server.question != nil && server.step == nil }
            said.append(try #require(server.question?.message.components(separatedBy: "\n\n").last))
            server.question = nil
        }
        #expect(Set(said).count == 2)
    }

    /// The form of the second one's pull request is written in as that of the
    /// first comes, and something goes wrong there.
    @Test func aFormThatIsWrittenStaysUntilItIsPutAway() async throws {
        let there = try await ToldRepositories("beside", row: 1) { all in
            for at in all.indices { (all[at].files, all[at].look["pull"]) = ([], nil) }
        }
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.book("web"), there.book("server"))
        there.holds = ["pr web"]
        web.propose()
        try await there.computer.until { !there.computer.asked("pr").isEmpty }
        several.press(server.key)
        server.propose()
        try await there.computer.until { server.proposing && server.step == nil }
        #expect(several.asking === server)
        server.proposal?.title = "Keep the login"
        there.release()
        try await there.computer.until { web.proposing && web.step == nil }
        #expect(several.asking === server)
        // Nor does it go where the other one is chosen by then, and has more
        // to say.
        several.turn(to: web.key)
        web.issue = "The connection was lost."
        #expect(several.asking === server && server.proposal?.title == "Keep the login")
        // What the other one asks comes once it is away.
        server.proposing = false
        #expect(several.asking === web)
        web.issue = nil
        web.proposing = false
        #expect(several.asking == nil)
    }

    /// Where nothing stands over the page yet, the chosen one asks first.
    @Test func theChosenOneAsksFirst() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.book("web"), there.book("server"))
        several.turn(to: server.key)
        for book in [web, server] { book.issue = "The connection was lost." }
        #expect(several.asking === server)
        server.issue = nil
        #expect(several.asking === web)
    }

    /// A pull request is opened from its form though its person went on to
    /// another repository since: that one is chosen, and says what came of it.
    @Test func whatComesOfAFormIsSaidInItsRepository() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[1].look["pull"] = nil }
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.book("server"))
        several.turn(to: server.key)
        try await there.computer.until { server.ship != nil && server.step == nil }
        server.propose()
        several.turn(to: web)
        try await there.computer.until { server.proposing && server.step == nil }
        // Out of reach it stays, and nothing else is chosen.
        there.host.state = .suspended
        server.openPullRequest()
        #expect(server.proposing && several.chosen == web)
        there.host.state = .online
        server.openPullRequest()
        #expect(!server.proposing && several.chosen == server.key)
        await server.ended()
        #expect(there.did == ["open server: Change server"])
        #expect(either("Opened #9.", "#9 açıldı.").contains(server.result ?? ""))
    }

    /// The field of one alone, asked for before its person went on, does not
    /// put away the one for all while somebody writes in that.
    @Test func aFieldThatComesLateTakesNoOtherOnesPlace() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[1].files = [("db.rs", true)] }
        defer { there.stop() }
        let several = try await there.open()
        let server = there.book("server")
        several.turn(to: server.key)
        try await there.computer.until { several.takes(server.key) && server.ship != nil }
        there.holds = ["commit server"]
        server.write()
        several.turn(to: there.key("web"))
        try await there.computer.until { several.takes(there.key("web")) }
        several.write(try #require(several.together(push: false)))
        several.message = CommitWords(text: "Both", proposed: "")
        there.release()
        await server.ended()
        #expect(several.field?.names == ["web", "server"] && server.field == nil && several.message.text == "Both")
        // Where nobody writes for all of them it opens as before.
        several.stopWriting()
        server.write()
        await server.ended()
        #expect(server.field == .commit)
    }

    /// One that cannot be read is not left out without a word: it goes no
    /// further than there, and the message waits.
    @Test func oneThatCannotBeReadStopsACommitInAll() async throws {
        let there = try await both()
        defer { there.stop() }
        let mend = try breaks("server", there)
        let several = try await there.open()
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both"] && there.names([several.chosen]) == ["server"])
        #expect(
            begins(
                several.said, "Committed in web. server was not committed: ",
                "web commit edildi. server commit edilmedi: "))
        #expect(several.message.text == "Both" && several.field?.names == ["server"])
        // As soon as it is read again it goes there too.
        mend()
        several.look()
        try await there.computer.until { there.book("server").ship != nil }
        try await commitAll("Both", there, several)
        #expect(there.did.last == "commit server: Both")
    }

    /// One that could not be read before is read once more for a commit in
    /// all, whichever is chosen by then: why that did not go may be over.
    @Test(arguments: ["web", "server"]) func aFailureThatIsOverHoldsUpNoCommitInAll(_ name: String) async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        several.turn(to: there.key(name))
        try await there.computer.until { there.book(name).ship != nil }
        let mend = try breaks(name, there)
        await several.refresh()
        #expect(there.host.projects.troubles[there.key(name)] == "Git did not answer in time.")
        several.turn(to: there.key("web"))
        mend()
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both", "commit server: Both"])
    }

    /// Nor does what stopped one hold up the next press: it is read once more
    /// as soon as it stops there.
    @Test(arguments: ["web", "server"]) func theNextPressGoesOnWhereACommitInAllStopped(_ name: String) async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        several.write(try #require(several.together(push: false)))
        try await there.computer.until {
            several.field.map(several.isRead) == true && several.ready && several.takesPress
        }
        several.message = CommitWords(text: "Both", proposed: "")
        let mend = try breaks(name, there)
        await several.refresh()
        try await there.computer.until { there.host.projects.troubles[there.key(name)] != nil }
        try await Task.sleep(for: .milliseconds(100))
        there.holds = ["ship " + name]
        several.commit()
        try await there.computer.until { several.round == nil }
        #expect(there.names([several.chosen]) == [name] && there.did == (name == "web" ? [] : ["commit web: Both"]))
        #expect(there.host.projects.troubles[there.key(name)] == nil)
        mend()
        there.release()
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both", "commit server: Both"])
    }

    /// The next look at all of them reads it again by itself, and once.
    @Test func whatCouldNotBeReadIsReadAgainWithTheNextLook() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let several = try await there.open()
        let web = there.key("web")
        func reads() -> Int {
            there.computer.asked("ship").count { Data($0[1].utf8) == web && !$0.contains("--repositories") }
        }
        let mend = try breaks("web", there)
        await several.refresh()
        try await Task.sleep(for: .milliseconds(100))
        let before = reads()
        await several.looked()
        try await there.computer.until { reads() > before }
        try await Task.sleep(for: .milliseconds(100))
        #expect(reads() == before + 1 && there.host.projects.troubles[web] == "Git did not answer in time.")
        mend()
        await several.looked()
        try await there.computer.until { there.host.projects.troubles[web] == nil }
    }

    /// Nor one where Git began to wait meanwhile, as in the middle of a merge.
    @Test func oneWhereGitWaitsByThenStopsACommitInAll() async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        several.write(try #require(several.together(push: false)))
        try await there.computer.until {
            several.field.map(several.isRead) == true && several.ready && several.takesPress
        }
        several.message = CommitWords(text: "Both", proposed: "")
        there.holds = ["commit web"]
        several.commit()
        there.repositories[1].look["paused"] = "merge"
        several.look()
        try await there.computer.until { there.book("server").ship?.paused != nil }
        there.release()
        try await there.computer.until { several.round == nil }
        #expect(there.did == ["commit web: Both"] && there.names([several.chosen]) == ["server"])
        #expect(
            either(
                "Committed in web. server was not committed: Merging.",
                "web commit edildi. server commit edilmedi: Birleştiriliyor."
            ).contains(several.said ?? ""))
        #expect(several.message.text == "Both")
    }

    /// That one of them takes long is said, whichever is chosen.
    @Test func aSlowOneIsToldOfWhereAnotherIsChosen() async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.book("web"), there.book("server"))
        several.write(try #require(several.together(push: false)))
        try await there.computer.until {
            several.field.map(several.isRead) == true && several.ready && several.takesPress
        }
        several.message = CommitWords(text: "Both", proposed: "")
        there.holds = ["commit server"]
        several.commit()
        try await there.computer.until { several.round?.at == server.key }
        #expect(!several.slow && several.chosen == web.key)
        try await Task.sleep(for: .seconds(4))
        try await there.computer.until { server.slow }
        #expect(several.slow && !web.slow)
        there.release()
        try await there.computer.until { several.round == nil }
        #expect(!several.slow && there.did == ["commit web: Both", "commit server: Both"])
    }

    /// Read aloud the button for them has no dots at its end, and a long name
    /// keeps those in it.
    @Test func theButtonForSeveralIsReadWithTheWholeOfAName() {
        var step = Repositories.Together(push: false)
        step.names = ["web", RepositoryWords.short("customer-notifications-service")]
        step.files = 3
        let title = RepositoryWords.title(step)
        #expect(title.contains("customer-…") || title.contains("customer-not…"))
        #expect(title.hasSuffix("…") && RepositoryWords.spoken(step) + "…" == title)
    }

    /// Where no answer came nobody knows whether it went: it is not said that
    /// it did not.
    @Test func aCommitWithoutAnAnswerIsNotSaidToHaveFailed() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["docs"]) { all in
            for at in all.indices { all[at].files = [("x.md", true)] }
        }
        defer { there.stop() }
        let several = try await there.open()
        there.loses = ["server"]
        try await commitAll("All", there, several)
        #expect(there.did == ["commit web: All", "commit server: All"])
        #expect(there.names([several.chosen]) == ["server"])
        #expect(begins(several.said, "Committed in web. server: ", "web commit edildi. server: "))
        #expect(
            either(" docs was not committed.", " docs commit edilmedi.").contains {
                several.said?.hasSuffix($0) == true
            })
    }

    /// The line breaks while the computer is at what was asked of it: nobody
    /// says that it was not sent, and in a step for several not that it did
    /// not go there.
    @Test(arguments: ["commit", "push", "pr"]) func aLineThatBreaksUnderAStepDoesNotSayItWasNotSent(
        _ word: String
    ) async throws {
        let there = try await both { $0.ahead = 1 }
        defer { there.stop() }
        there.repositories[1].ahead = 1
        there.repositories[1].look["pull"] = nil
        let id = there.repositories[1].id
        let answer = try #require(there.computer.answers[word])
        // What it asks first is answered, and what it does then is not.
        func goesOut(_ words: [String]) -> Bool { words[1] == id && words.count > (word == "commit" ? 3 : 2) }
        there.computer.answers[word] = { goesOut($0) ? nil : answer($0) }
        let several = try await there.open()
        let server = there.book("server")
        switch word {
        case "commit":
            several.write(try #require(several.together(push: false)))
            try await there.computer.until { several.field.map(several.isRead) == true && several.ready }
            several.message = CommitWords(text: "Both", proposed: "")
            several.commit()
        case "push": several.push(try #require(several.together(push: true)))
        default:
            several.turn(to: server.key)
            try await there.computer.until { server.ship != nil && server.step == nil }
            server.propose()
            try await there.computer.until { server.proposing && server.step == nil }
            server.openPullRequest()
        }
        try await there.computer.until { there.computer.asked(word).contains(where: goesOut) }
        there.host.bridge?.close()
        try await there.computer.until { several.round == nil && server.step == nil }
        let ended = BridgeFailure.ended.localizedDescription
        if word == "pr" {
            #expect(there.did.isEmpty && server.issue == ended)
        } else {
            let pushes = word == "push"
            let went =
                pushes ? either("Pushed web.", "web gönderildi.") : either("Committed in web.", "web commit edildi.")
            #expect(there.did == [pushes ? "push web" : "commit web: Both"])
            #expect(went.contains { several.said == $0 + " server: " + ended })
        }
    }

    /// What stands where a step for several stopped: all that are left, and
    /// why, by the name of the one it stopped at where there are more.
    @Test func whatIsLeftIsNamedWithTheReason() throws {
        func left(_ look: RepositoryLook, _ names: String...) throws -> String {
            RepositoryWords.stopped(.committed, names, .waits(try #require(RepositoryWords.waiting(look))))
        }
        let merging = RepositoryLook(branch: "topic", paused: "merge")
        #expect(
            either("server was not committed: Merging.", "server commit edilmedi: Birleştiriliyor.")
                .contains(try left(merging, "server")))
        #expect(
            either(
                "server and docs were not committed: Merging in server.",
                "server ve docs commit edilmedi. server: Birleştiriliyor."
            ).contains(try left(merging, "server", "docs")))
        let allow = RepositoryLook(branch: "topic", files: 1, waits: true)
        #expect(
            either("server was not committed: it waits for your Allow.", "server commit edilmedi: izninizi bekliyor.")
                .contains(try left(allow, "server")))
        #expect(
            either(
                "server, docs and api were not committed: server waits for your Allow.",
                "server, docs ve api commit edilmedi. server izninizi bekliyor."
            ).contains(try left(allow, "server", "docs", "api")))
        let refused = ChangesBook.Ended.refused("The remote has other commits.")
        #expect(
            begins(
                RepositoryWords.stopped(.pushed, ["server"], refused), "server was not pushed: ",
                "server gönderilmedi: "))
        #expect(
            begins(
                RepositoryWords.stopped(.pushed, ["server", "docs"], refused),
                "server and docs were not pushed. server: ", "server ve docs gönderilmedi. server: "))
    }

    /// An agent at work in a folded one changes files while one message is
    /// written for all: the field follows, and its button takes a press.
    @Test func theFieldForAllFollowsWhatChangesMeanwhile() async throws {
        let there = try await both()
        defer { there.stop() }
        let several = try await there.open()
        let (web, server) = (there.key("web"), there.key("server"))
        several.press(server)
        try await there.computer.until { several.takes(server) && several.isOpen(server) }
        several.press(server)
        several.press(web)
        try await there.computer.until { several.takes(web) }
        #expect(!several.isOpen(server))
        several.write(try #require(several.together(push: false)))
        try await there.computer.until { several.field.map { $0.files == 4 && several.isRead($0) } == true }
        there.repositories[1].files.append(("new.rs", false))
        several.look()
        try await there.computer.until { several.field.map { $0.files == 5 && several.isRead($0) } == true }
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both", "commit server: Both"] && there.repositories[1].files.isEmpty)
    }

    /// What GitHub knows better of one, as of a branch it has all of, keeps
    /// no button from being pressed.
    @Test func anotherCountOfGitHubsKeepsNothingFromBeingCommitted() async throws {
        let there = try await both { $0.ahead = 2 }
        defer { there.stop() }
        let answer = try #require(there.computer.answers["ship"])
        there.computer.answers["ship"] = { [web = there.repositories[0].id] words in
            guard let said = answer(words), words[1] == web, !words.contains("--repositories") else {
                return answer(words)
            }
            return said.replacing(#""ahead":2"#, with: #""ahead":0"#)
        }
        let several = try await there.open()
        try await commitAll("Both", there, several)
        #expect(there.did == ["commit web: Both", "commit server: Both"])
    }

    /// A step goes on also where its page was left, and what came of it is
    /// told once: as its person comes back.
    @Test func whatWasDoneOutOfSightIsToldAsItsPersonComesBack() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["docs"]) {
            $0[1].files = [("db.rs", false)]
            $0[2].files = [("guide.md", false)]
        }
        defer { there.stop() }
        let several = try await there.open()
        several.write(try #require(several.together(push: false)))
        try await there.computer.until { several.field.map(several.isRead) == true && several.ready }
        several.message = CommitWords(text: "All", proposed: "")
        there.holds = ["commit server"]
        several.commit()
        try await there.computer.until { there.did.count == 1 }
        several.leave(there.page)
        there.release()
        try await there.computer.until { several.round == nil }
        #expect(there.did == ["web", "server", "docs"].map { "commit \($0): All" })
        there.arrive(at: several)
        #expect(either("Committed in 3 repositories.", "3 depo commit edildi.").contains(several.said ?? ""))
        // They were told, and are not told again.
        several.leave(there.page)
        there.arrive(at: several)
        #expect(several.said == nil)
        // The choice went on while nobody looked, and says why.
        there.repositories[0].files = [("c.rs", true)]
        there.repositories[2].files = [("more.md", true)]
        several.look()
        let (web, docs) = (there.book("web"), there.key("docs"))
        try await there.computer.until {
            several.looks[web.key]?.files == 1 && several.looks[docs]?.files == 1
        }
        several.press(web.key)
        try await there.computer.until { several.takes(web.key) && web.ship?.files == 1 }
        web.begin(.commit)
        await web.ended()
        web.message = CommitWords(text: "Once more", proposed: "")
        there.holds = ["commit web"]
        web.commit()
        several.leave(there.page)
        there.release()
        try await there.computer.until { several.chosen == docs }
        there.arrive(at: several)
        #expect(either("Committed in web.", "web commit edildi.").contains(several.said ?? ""))
    }

    /// What comes after the one that refused is left as it is, by a commit
    /// and by a push.
    @Test func theFirstThatRefusesKeepsTheOthersFromIt() async throws {
        let there = try await ToldRepositories("beside", row: 1, more: ["docs"]) {
            $0[0].ahead = 1
            for i in 1...2 { ($0[i].files, $0[i].ahead) = ([("x.md", true)], 1) }
        }
        defer { there.stop() }
        let several = try await there.open()
        there.refuses["server"] = "A hook stopped the commit."
        several.write(try #require(several.together(push: false)))
        try await there.computer.until { several.field.map(several.isRead) == true && several.ready }
        several.message = CommitWords(text: "All", proposed: "")
        several.commit()
        try await there.computer.until { several.round == nil }
        #expect(there.did == ["commit web: All"] && there.repositories[2].files.count == 1)
        #expect(there.names([several.chosen]) == ["server"])
        // The line over the field names those it is for from now on: the
        // button in it has no name in sight.
        let left = try #require(several.field)
        #expect(left.names == ["server", "docs"])
        #expect(
            begins(
                TogetherFoot.line(several, left),
                "Committed in web. server and docs were not committed. server: ",
                "web commit edildi. server ve docs commit edilmedi. server: "))
        there.refuses["server"] = "The remote has other commits."
        try await there.computer.until { several.together(push: true) != nil && several.takesPress }
        several.push(try #require(several.together(push: true)))
        try await there.computer.until { several.round == nil && there.did.count == 2 }
        #expect(there.did.last == "push web" && there.repositories[2].ahead == 1)
        #expect(
            begins(
                several.said, "Pushed web. server and docs were not pushed. server: ",
                "web gönderildi. server ve docs gönderilmedi. server: "))
        #expect(there.names([several.chosen]) == ["server"])
    }

    @Test func aPushOfAllAsksOnceWhereHooksRun() async throws {
        let there = try await ToldRepositories("beside", row: 1) { $0[0].ahead = 2 }
        defer { there.stop() }
        let several = try await there.open()
        let step = try #require(several.together(push: true))
        #expect(either("Push web and server", "web ve server: Gönder").contains(RepositoryWords.title(step)))
        there.hooks = ["server"]
        several.push(step)
        try await there.computer.until { several.asking != nil }
        #expect(there.did.isEmpty)
        let asks = try #require(several.asking?.question)
        #expect(either("Push web and server?", "web ve server gönderilsin mi?").contains(asks.title))
        asks.yes()
        try await there.computer.until { several.round == nil && there.did.count == 2 }
        #expect(there.did == ["push web", "push server"] && there.names([several.chosen]) == ["web"])
        #expect(several.together(push: true) == nil)
    }

    // MARK: Words

    /// What a heading holds has its place at every size of the text, on the
    /// narrowest phone too; at the largest it stands under the name.
    @Test func aHeadingHasItsPlaceAtEverySize() async throws {
        let there = try await ToldRepositories("beside", row: 1)
        defer { there.stop() }
        let several = try await there.open()
        let look = try #require(several.looks[there.key("web")])
        func size(_ type: DynamicTypeSize, _ width: CGFloat, _ name: String) -> CGSize {
            let heading = RepositoryHeading(
                name: name, short: RepositoryWords.short(name), look: look, gone: false, there: true, chosen: true,
                changed: true, open: true, branch: "ms/a-branch-of-its-own", press: {})
            return UIHostingController(rootView: heading.dynamicTypeSize(type))
                .sizeThatFits(in: CGSize(width: width, height: 10_000))
        }
        for name in ["web", "a-repository-whose-name-goes-on-and-on"] {
            for width in [320.0, 402, 820] {
                for type in [DynamicTypeSize.large, .xxxLarge, .accessibility1, .accessibility5] {
                    #expect(size(type, width, name).width <= width, "\(name) in \(width) at \(type)")
                }
                // One line until then, and 12 above it.
                #expect(size(.large, width, name).height == Measure.target + 12)
                #expect(size(.accessibility5, width, name).height > 2 * Measure.target + 12)
            }
        }
    }

    /// Its computer names a repository whole; the row of its setup cuts a
    /// long name in its middle, as the button does, and keeps what runs there.
    @Test func theSetupOfOneWithALongNameLeavesRoomForWhatRuns() throws {
        let names = ["web", "customer", "customer-notifications-service"]
        for (said, line) in [
            ("Setting up customer-notifications-service: uv sync", "Setting up customer-…-service: uv sync"),
            ("Setup of customer-notifications-service failed", "Setup of customer-…-service failed"),
            ("Setting up web: pnpm install", "Setting up web: pnpm install"),
            // Another's words, and a repository of another project.
            ("Look at customer-notifications-service", "Look at customer-notifications-service"),
            ("Setup of customer-notifications-web failed", "Setup of customer-notifications-web failed"),
        ] { #expect(RepositoryWords.ofSetup(said) { names } == line) }
        // The list says it of a Terminal in a row that has it.
        var list = try Told.repositories("lists", "beside")
        var rows = try #require(list["workspaces"] as? [[String: Any]])
        var repositories = try #require(rows[0]["repositories"] as? [[String: Any]])
        repositories[1]["name"] = names[2]
        (rows[0]["repositories"], rows[0]["terminals"]) = (repositories, [1])
        list["workspaces"] = rows
        let catalog = try ProjectCatalog(reading: Data(Told.text(list).utf8))
        let workspace = try #require(catalog.workspaces.first)
        var facts = Facts(id: 1)
        (facts.program, facts.app, facts.status) = ("claude", "claude-code", "working")
        facts.message = "Setting up customer-notifications-service: uv sync"
        let row = Projects.Row(workspace: workspace, folder: workspace.folder, terminals: [1])
        let computer = ListComputer(rows: [row], facts: [1: facts], layout: Sidebar())
        #expect(computer.says(1) == "Setting up customer-…-service: uv sync")
    }

    @Test func namesStandAsTheListHasThem() throws {
        #expect(RepositoryWords.short("web") == "web")
        #expect(RepositoryWords.short("a-name-that-goes-on-for-long") == "a-name-th…for-long")
        #expect(either("web and server", "web ve server").contains(RepositoryWords.together(["web", "server"])))
        #expect(either("3 repositories", "3 depo").contains(RepositoryWords.together(["web", "server", "docs"])))
        #expect(
            either("web, server and docs", "web, server ve docs").contains(
                RepositoryWords.listed(["web", "server", "docs"])))
        // What ends the words stays at their end.
        for (words, english, turkish) in [
            ("Push Branch", "Push Branch in web", "web: Push Branch"), ("Commit…", "Commit in web…", "web: Commit…"),
            ("Discard?", "Discard in web?", "web: Discard?"),
        ] { #expect([english, turkish].contains(RepositoryWords.step(words, in: "web"))) }
    }

    /// That nothing changed is said once, over all of them. Under the button
    /// stands only what is more than that, with the name it is so of.
    @Test func thatNothingChangedIsSaidOnceForAll() async throws {
        let pushed = "Nothing to commit. Everything is pushed."
        for (why, other, rest) in [
            ("Nothing to commit.", false, nil), (pushed, false, "web: Everything is pushed."),
            ("Nothing to commit. This repository has no remote.", false, "web: This repository has no remote."),
            // Where another has changes each says what is so of it.
            (pushed, true, pushed),
        ] {
            let there = try await ToldRepositories("beside", row: 1) {
                for at in $0.indices { ($0[at].files, $0[at].ahead) = ([], 0) }
                if other { $0[1].files = [("db.rs", false)] }
                $0[0].look["why"] = why
            }
            defer { there.stop() }
            let several = try await there.open()
            several.turn(to: there.key("web"))
            #expect(several.calm != other && several.rest(why) == rest)
        }
    }

    /// Two whose names would read the same where they are cut are told apart
    /// there by what sets them apart. A sentence has them whole.
    @Test func twoLongNamesDoNotReadTheSame() async throws {
        let (notes, payments) = ("customer-notifications-service", "customer-payments-service")
        func shown(_ names: String...) -> [String] { names.map { RepositoryWords.short($0, among: names) } }
        #expect(shown(notes, payments) == ["customer-not…rvice", "customer-pay…rvice"])
        #expect(shown(payments, "customer-payouts-service") == ["customer-paymen…ice", "customer-payout…ice"])
        // One that reads otherwise changes nothing.
        #expect(shown(notes, "customer", "web") == ["customer-…-service", "customer", "web"])
        let there = try await ToldRepositories("beside", row: 1, more: [notes, payments]) { all in
            for at in all.indices { all[at].files = at < 2 ? [] : [("a.rs", false)] }
        }
        defer { there.stop() }
        let several = try await there.open()
        #expect(several.chosen == there.key(notes))
        let one = "customer-not…rvice"
        #expect(either("Commit 1 File in \(one)…", "\(one): 1 Dosyayı Commit Et…").contains(try button(there, several)))
        let step = try #require(several.together(push: false))
        #expect(step.names == [one, "customer-pay…rvice"] && step.files == 2)
        try await commitAll("Fix", there, several)
        let said = [
            "Committed in customer-notifications-service and customer-payments-service.",
            "customer-notifications-service ve customer-payments-service commit edildi.",
        ]
        #expect(said.contains(several.said ?? ""))
    }

    /// What is told of several, in the form of the app's own table.
    @Test func theyAreSaidInTurkish() throws {
        #expect(try Told.turkish("repository.step %@ %@", "3 Dosyayı Commit Et", "web") == "web: 3 Dosyayı Commit Et")
        #expect(try Told.turkish("View #%@ in %@", "12", "web") == "Görüntüle: web #12")
        #expect(try Told.turkish("%@ and %@", "web", "server") == "web ve server")
        #expect(try Told.turkish("Goes with %@", "server #8") == "server #8 ile birlikte")
        #expect(try Told.turkish("Committed in %@.", "web") == "web commit edildi.")
        #expect(try Told.turkish("%lld conflicts", 2) == "2 çakışma")
        #expect(try Told.turkish("%lld commits to push", 3) == "Gönderilecek 3 commit")
        #expect(try Told.turkish("Repositories") == "Depolar" && Told.turkish("No changes") == "Değişiklik yok")
        #expect(try Told.turkish("%lld files in %lld repositories", 9, 3) == "3 depoda 9 dosya")
    }
}
