import Foundation
import Testing

@testable import MoonshipBridge

private func ship(_ json: String) throws -> ShipStatus {
    try JSONDecoder().decode(ShipStatus.self, from: Data(json.utf8))
}

private func preview(staged: [String], unstaged: [String]?) throws -> CommitPreview {
    var object: [String: Any] = [
        "version": 1, "key": String(repeating: "a", count: 64), "branch": "ms/search", "head": "0123456789",
        "paths": staged, "hooks": false, "signed": false,
    ]
    if let unstaged { object["unstaged"] = unstaged }
    return try JSONDecoder().decode(CommitPreview.self, from: JSONSerialization.data(withJSONObject: object))
}

// The ship contract's "Choosing the files of a commit".
@Suite struct CommitFileChoice {
    @Test func nothingStagedProposesEveryChangedFileAndNamesThem() throws {
        let commit = try preview(staged: [], unstaged: ["a.rs", "notes.txt"])
        #expect(commit.proposed == ["a.rs", "notes.txt"])
        #expect(commit.paths(for: commit.proposed) == ["a.rs", "notes.txt"])
        #expect(commit.paths(for: ["notes.txt"]) == ["notes.txt"])
    }

    @Test func someStagedOthersNotProposesTheStagedAndUntouchedSendsNoPath() throws {
        // A partly staged file is in both lists: committing it by name would take its unstaged parts too.
        let commit = try preview(staged: ["src/main.rs"], unstaged: ["src/main.rs", "notes.txt"])
        #expect(commit.proposed == ["src/main.rs"])
        #expect(commit.paths(for: ["src/main.rs"]) == nil)
        #expect(commit.paths(for: ["src/main.rs", "notes.txt"]) == ["src/main.rs", "notes.txt"])
        #expect(commit.paths(for: ["notes.txt"]) == ["notes.txt"])
    }

    @Test func everythingStagedSendsNoPathUntilTheChoiceChanges() throws {
        let commit = try preview(staged: ["a.rs", "b.rs"], unstaged: [])
        #expect(commit.proposed == ["a.rs", "b.rs"])
        #expect(commit.paths(for: ["a.rs", "b.rs"]) == nil)
        #expect(commit.paths(for: ["b.rs"]) == ["b.rs"])
    }

    @Test func aComputerFromBeforeTheChoiceCommitsWhatIsStaged() throws {
        let commit = try preview(staged: ["a.rs"], unstaged: nil)
        #expect(!commit.choosable)
        #expect(commit.proposed == ["a.rs"])
        #expect(commit.paths(for: ["a.rs"]) == nil)
        #expect(commit.paths(for: []) == nil)
    }

    @Test func pathsFollowThePreviewOrderStagedFirstEachOnce() throws {
        let commit = try preview(staged: ["z.rs"], unstaged: ["z.rs", "a.rs", "m.rs"])
        #expect(commit.paths(for: ["m.rs", "a.rs", "z.rs"]) == ["z.rs", "a.rs", "m.rs"])
    }
}

@Suite struct ShipStatusReading {
    @Test func readsTheChangesAndCommitsOfANewerComputer() throws {
        let status = try ship(
            #"""
            {"version":1,"workspace":"w","branch":"ms/flaky","head":"abc","base":"main","files":2,"added":7,"removed":2,
             "ahead":2,"published":false,"next":"commit",
             "changes":[{"path":"src/a.rs","from":"","status":"M","staged":false,"unstaged":true,"added":3,"removed":1},
                        {"path":"new.rs","from":"old.rs","status":"R","staged":true,"unstaged":false}],
             "commits":{"key":"k","list":[{"key":"c1","subject":"Wait for the server","time":1765000000}],"more":3,
                        "added":12,"removed":4}}
            """#)
        #expect(status.next == .commit)
        #expect(status.changes?.map(\.path) == ["src/a.rs", "new.rs"])
        #expect(status.changes?.last?.from == "old.rs")
        #expect(status.changes?.last?.added == nil)
        #expect(status.commits?.list.map(\.subject) == ["Wait for the server"])
        #expect(status.commits?.more == true)
        #expect(status.commits?.added == 12)
    }

    @Test func aStepOfGitsIsWaitedForAsLongAsTheComputerLetsItRun() {
        func request(_ args: String...) -> Request { .projects(ProjectRequest(args: args, connection: UUID())) }
        // A hook can run the project's tests for two minutes.
        for verb in ["commit", "push", "amend", "switch", "create", "join", "delete"] {
            #expect(request(verb, "w", "key").waitsForGit && !request(verb, "w", "key").waitsForGitHub, "\(verb)")
        }
        #expect(request("pull-page", "w").waitsForGitHub && !request("list").waitsForGit && !request("list").waitsForGitHub)
    }

    @Test func aStepOfALaterComputerIsNoStep() throws {
        let status = try ship(#"{"version":1,"branch":"x","next":"merge","files":0}"#)
        #expect(status.next == ShipStatus.Next.none)
    }

    @Test func anOlderComputerWithoutChangesOrCommitsStillReads() throws {
        let status = try ship(#"{"version":1,"branch":"x","next":"push","ahead":2}"#)
        #expect(status.next == .push)
        #expect(status.ahead == 2)
        #expect(status.changes == nil)
        #expect(status.commits == nil)
        #expect(status.linesComplete)
    }

    @Test func aPullRequestOrCommitsInAnUnknownShapeAreLeftOut() throws {
        let status = try ship(
            #"{"version":1,"branch":"x","next":"view","pr":{"number":"12"},"commits":{"list":"none"}}"#)
        #expect(status.next == .view)
        #expect(status.pr == nil)
        #expect(status.commits == nil)
    }
}

// What GitHub said last stays in sight while the computer looks by itself.
@Suite struct ShipStatusKeepsWhatGitHubSaid {
    private func local(files: Int = 0, next: String = "none", step: String = "none", head: String = "0123456789", extra: String = "") throws -> ShipStatus {
        try ship(
            #"{"version":1,"workspace":"w","git":true,"branch":"topic","head":"\#(head)","base":"main","files":\#(files),"ahead":0,"published":true,"remote":"origin","target":"topic","repo":"shop-co/shop","refresh":true,"checked":false,"pr":null,"next":"\#(next)","reason":"","step":"\#(step)","why":"Nothing to commit. Everything is pushed."\#(extra)}"#
        )
    }

    private func checked(state: String = "open") throws -> ShipStatus {
        try ship(
            #"{"version":1,"workspace":"w","git":true,"branch":"topic","head":"0123456789","base":"main","files":0,"ahead":0,"published":true,"remote":"origin","target":"topic","repo":"shop-co/shop","refresh":true,"checked":true,"pr":{"number":128,"title":"Draw less","url":"https://github.com/shop-co/shop/pull/128","state":"\#(state)","checks":"failing"},"next":"view","reason":"","step":"view","why":""}"#
        )
    }

    @Test func aPullRequestStaysWhenAFileChanges() throws {
        let before = try local()
        let seen = try #require(ShipStatus.Seen(checked(), after: before))
        let after = try local(files: 1, next: "commit", step: "commit").with(seen)
        #expect(after.pr?.number == 128)
        #expect(after.next == .commit && after.step == "commit")
        #expect(after.files == 1)
    }

    @Test func theSameCommitsKeepTheStepGitHubNamed() throws {
        let before = try local()
        let seen = try #require(ShipStatus.Seen(checked(), after: before))
        let after = try local().with(seen)
        #expect(after.next == .view && after.step == "view" && after.why.isEmpty)
        #expect(after.checked)
    }

    @Test func aNewCommitKeepsThePullRequestAndItsOwnStep() throws {
        let seen = try #require(ShipStatus.Seen(checked(), after: local()))
        let after = try local(next: "push", step: "push", head: "aaaaaaaaaa").with(seen)
        #expect(after.pr?.number == 128)
        #expect(after.next == .push && after.step == "push")
    }

    @Test func anOpenPullRequestComesBeforeAnUpdateAndAMergedOneDoesNot() throws {
        let open = try #require(ShipStatus.Seen(checked(), after: local()))
        let update = try local(step: "update", head: "aaaaaaaaaa")
        #expect(update.with(open).step == "view")
        let merged = try #require(ShipStatus.Seen(checked(state: "merged"), after: local()))
        #expect(update.with(merged).step == "update")
    }

    @Test func anotherBranchOrAFreshLookTakesNothingOfIt() throws {
        let seen = try #require(ShipStatus.Seen(checked(), after: local()))
        let other = try ship(#"{"version":1,"workspace":"w","branch":"other","remote":"origin","target":"other","repo":"shop-co/shop","next":"none"}"#)
        #expect(other.with(seen).pr == nil)
        let fresh = try ship(#"{"version":1,"workspace":"w","branch":"topic","remote":"origin","target":"topic","repo":"shop-co/shop","checked":true,"pr":null,"next":"none"}"#)
        #expect(fresh.with(seen).pr == nil)
        // A look that did not reach GitHub says nothing to keep.
        #expect(try ShipStatus.Seen(local(), after: local()) == nil)
    }

    @Test func whyGitHubWasNotAskedStaysAndGoesBeforeWhatTheComputerTells() throws {
        let words = "GitHub CLI is not signed in on this computer."
        let nothing = try ship(#"{"version":1,"workspace":"w","branch":"topic","next":"none","step":"none","why":"Nothing to commit."}"#)
        #expect(nothing.about == "Nothing to commit.")
        #expect(nothing.missing(words).about == words && nothing.missing(nil) == nothing)
        // With a step to take, what the step is about comes first.
        let update = try ship(#"{"version":1,"workspace":"w","branch":"topic","next":"none","step":"update","why":"main has 1 commit new: update first."}"#)
        #expect(update.missing(words).about == "main has 1 commit new: update first.")
        #expect(update.missing(words).reason == words)
        // The computer's own reason stays, and an answer of GitHub's has none to add.
        let own = try ship(#"{"version":1,"workspace":"w","branch":"","next":"none","step":"none","reason":"Check out a branch in Terminal first."}"#)
        #expect(own.missing(words) == own)
        let seen = try #require(ShipStatus.Seen(checked(), after: local()))
        #expect(try local().with(seen).missing(words).reason.isEmpty)
    }
}

@Suite struct ShipStatusOfNewerComputers {
    @Test func readsWhatRunsProgramsTheNewestCommitsAndAFolderOutsideGit() throws {
        let status = try ship(
            #"{"version":1,"workspace":"w","git":true,"branch":"main","base":"main","next":"push","ahead":1,"recent":[{"key":"\#(String(repeating: "a", count: 64))","subject":"Skip rows","time":1766000000,"hash":"abc","author":"Test","pushed":false},{"key":"\#(String(repeating: "b", count: 64))","subject":"Start","time":1765000000,"pushed":true}],"programs":{"version":1,"hash":"00","allowed":false,"file":"/x/.git/config","list":[{"key":"pre-commit","value":"sha256 00","file":"","moves":false,"was":null,"hook":true}],"gone":[]}}"#
        )
        #expect(status.recent.map(\.pushed) == [false, true])
        #expect(status.programs == ShipStatus.Programs(allowed: false, hooks: true, names: ["pre-commit"]))
        #expect(status.git)
        let plain = try ship(#"{"version":1,"workspace":"w","git":false,"next":"none","reason":"Open a Git checkout or initialize this folder with git init."}"#)
        #expect(!plain.git && plain.programs == nil && plain.recent.isEmpty)
        let gone = try #require(ShipStatus.gone)
        #expect(!gone.git && gone.branch.isEmpty && gone.step == "none" && gone.changes == nil && gone.commits == nil)
        // A setting that names a program is no hook, and a list left empty is none.
        let setting = try ship(#"{"version":1,"workspace":"w","next":"none","programs":{"allowed":true,"list":[{"key":"filter.lfs.clean"},{"key":"pre-push","hook":true}]}}"#)
        #expect(setting.programs?.hooks == false && setting.programs?.allowed == true)
        #expect(try ship(#"{"version":1,"workspace":"w","next":"none","programs":{"allowed":true,"list":[]}}"#).programs == nil)
    }
}
