import Foundation
import MoonshipBridge
import Testing

@testable import Moonship

/// A computer's answer about a workspace: a branch with a remote, and what
/// `fields` say of it.
private func ship(_ fields: [String: Any] = [:]) throws -> ShipStatus {
    let usual: [String: Any] = [
        "version": 1, "workspace": "w", "branch": "topic", "head": String(repeating: "a", count: 40), "base": "main",
        "remote": "origin", "target": "topic", "repo": "team/shop", "next": "none", "step": "none",
    ]
    let object = usual.merging(fields) { $1 }
    return try JSONDecoder().decode(ShipStatus.self, from: JSONSerialization.data(withJSONObject: object))
}

private func value(_ json: String) throws -> ChatValue {
    func read(_ any: Any) -> ChatValue {
        switch any {
        case let value as NSNumber where CFGetTypeID(value) == CFBooleanGetTypeID(): .bool(value.boolValue)
        case let value as NSNumber: .number(value.doubleValue)
        case let value as String: .string(value)
        case let value as [Any]: .array(value.map(read))
        case let value as [String: Any]: .object(value.mapValues(read))
        default: .null
        }
    }
    return read(try JSONSerialization.jsonObject(with: Data(json.utf8)))
}

@MainActor private func book(_ status: ShipStatus) -> ChangesBook {
    let host = Computer(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
    let book = ChangesBook(key: Data([1]), host: host)
    book.last = status
    return book
}

private func commit(_ name: String, pushed: Bool?) -> [String: Any] {
    var row: [String: Any] = [
        "key": Data(name.utf8).map { String(format: "%02x", $0) }.joined().padding(toLength: 64, withPad: "0", startingAt: 0),
        "subject": name, "time": 1_797_000_000,
    ]
    row["pushed"] = pushed
    return row
}

// What comes next, by where the branch stands.
@MainActor struct ChangesStepTests {
    private func main(_ fields: [String: Any], taking count: Int = 0) throws -> (String, Bool)? {
        let status = try ship(fields)
        return ChangesSteps.main(status).map { (ChangesSteps.title($0.step, status, taking: count), $0.ready) }
    }

    @Test func theMainActionSaysExactlyWhatItDoes() throws {
        let pull: [String: Any] = [
            "number": 128, "title": "Draw less", "url": "https://example.com/128", "state": "open", "checks": "failing",
        ]
        let cases: [([String: Any], Int, String)] = [
            (["files": 2, "step": "commit"], 2, String(localized: "Commit \(2) Files…")),
            (["files": 2, "step": "commit"], 1, String(localized: "Commit 1 File…")),
            (["files": 2, "step": "commit"], 0, String(localized: "Commit")),
            (["ahead": 2, "step": "push"], 0, String(localized: "Push \(2) Commits")),
            (["ahead": 1, "step": "push"], 0, String(localized: "Push 1 Commit")),
            (["step": "push"], 0, String(localized: "Push Branch")),
            (["published": true, "step": "open"], 0, String(localized: "Open Pull Request…")),
            (["step": "view", "pr": pull], 0, String(localized: "View #\("128")")),
            // A number names it: it is not parted at the thousand.
            (["step": "view", "pr": pull.merging(["number": 12804]) { $1 }], 0, String(localized: "View #\("12804")")),
            (["behind": 1, "step": "pull"], 0, String(localized: "Pull 1 Commit")),
            (["behind": 3, "step": "pull"], 0, String(localized: "Pull \(3) Commits")),
            (["baseNew": 3, "baseFrom": "origin/main", "step": "update"], 0, String(localized: "Update from \("main")")),
            (["rewritten": true, "step": "replace"], 0, String(localized: "Push and Replace Remote Branch…")),
            (["step": "delete"], 0, String(localized: "Delete Workspace…")),
        ]
        for (fields, count, title) in cases {
            let main = try #require(try main(fields, taking: count))
            #expect(main.0 == title && main.1)
        }
        // Of one of several repositories it says which; the workspace is deleted as a whole.
        let one = try ship(["step": "view", "pr": pull])
        #expect(ChangesSteps.title(.view, one, taking: 0, in: "web") == String(localized: "View #\("128") in \("web")"))
        let push = RepositoryWords.step(String(localized: "Push Branch"), in: "web")
        #expect(ChangesSteps.title(.push, one, taking: 0, in: "web") == push)
        #expect(ChangesSteps.title(.delete, one, taking: 0, in: "web") == String(localized: "Delete Workspace…"))
        // An older Moonship there says it with fewer words.
        let before = try #require(try main(["files": 2, "next": "commit", "step": ""], taking: 2))
        #expect(before.0 == String(localized: "Commit \(2) Files…") && before.1)
    }

    @Test func aPausedMergeIsSettledFirstAndThenContinued() throws {
        func paused(_ operation: String, _ unresolved: [String], step: String) throws -> (String, Bool)? {
            try main([
                "step": step, "files": 2,
                "paused": [
                    "operation": operation, "onto": "main", "branch": "topic", "conflicts": ["a.rs", "b.rs"],
                    "unresolved": unresolved, "kinds": ["both-changed", "both-changed"],
                ],
            ])
        }
        let open = try #require(try paused("merge", ["a.rs"], step: "none"))
        #expect(open.0 == String(localized: "Ask an Agent to Resolve the Conflicts") && open.1)
        let settled = try #require(try paused("merge", [], step: "continue"))
        #expect(settled.0 == String(localized: "Continue Merge") && settled.1)
        #expect(try #require(try paused("rebase", [], step: "continue")).0 == String(localized: "Continue Rebase"))
        // Nothing is in conflict, and yet Git cannot go on: it stands there, dim.
        #expect(try #require(try paused("merge", [], step: "none")).1 == false)
        let status = try ship(["paused": ["operation": "merge", "onto": "main", "branch": "topic", "unresolved": ["a.rs"]]])
        #expect(ChangesSteps.others(status, choice: .init(), canDelete: true) == [[.onward(.abort)]])
    }

    @Test func theRepositorysOwnProgramsHoldEveryStepOfGits() throws {
        func programs(allowed: Bool) -> [String: Any] {
            ["version": 1, "allowed": allowed, "list": [["key": "pre-commit", "value": "", "hook": true]]]
        }
        let held = programs(allowed: false)
        #expect(try #require(try main(["files": 1, "step": "commit", "programs": held], taking: 1)).1 == false)
        #expect(try #require(try main(["ahead": 1, "step": "push", "programs": held])).1 == false)
        // To look at a pull request runs nothing.
        #expect(try #require(try main(["step": "view", "programs": held])).1)
        #expect(try #require(try main(["files": 1, "step": "commit", "programs": programs(allowed: true)], taking: 1)).1)
    }

    @Test func whatCannotGoOnStandsDimAndNothingStandsWhereNothingWaits() throws {
        let push = try #require(try main(["ahead": 1]))
        #expect(push.0 == String(localized: "Push 1 Commit") && !push.1)
        let open = try #require(
            try main(["published": true, "commits": ["key": "", "list": [commit("one", pushed: true)]]]))
        #expect(open.0 == String(localized: "Open Pull Request…") && !open.1)
        #expect(try main([:]) == nil)
        // With no remote no commit waits to be pushed.
        #expect(try main(["ahead": 3, "remoteless": true]) == nil)
    }

    @Test func whyGitHubCouldNotBeAskedIsSaidBesideAStepThatCanBeTaken() throws {
        let words = "GitHub CLI is not signed in on this computer."
        #expect(ChangesSteps.missed(try ship(["files": 1, "step": "commit", "reason": words])) == words)
        #expect(ChangesSteps.missed(try ship(["ahead": 1, "step": "push", "reason": words])) == words)
        // Where nothing can be taken, the line at the foot says it.
        #expect(ChangesSteps.missed(try ship(["reason": words])) == nil)
        #expect(ChangesSteps.missed(try ship(["files": 1, "step": "commit"])) == nil)
        // While Git waits, the reason is that operation and not GitHub's.
        let waits = "Finish the current Git operation in Terminal first."
        let paused: [String: Any] = ["operation": "merge", "onto": "main", "branch": "topic", "unresolved": ["a.rs"]]
        #expect(ChangesSteps.missed(try ship(["reason": waits, "paused": paused])) == nil)
    }

    @Test func noGroupOfTheOtherStepsIsEmpty() throws {
        let commits: [String: Any] = ["key": "", "list": [commit("one", pushed: true)]]
        let states: [[String: Any]] = [
            [:], ["remote": "", "repo": ""], ["files": 2, "step": "commit"], ["files": 2, "changes": [[String: Any]]()],
            ["ahead": 1, "step": "push", "commits": commits], ["behind": 2, "ahead": 1, "step": "pull"],
            ["baseNew": 2, "baseFrom": "main", "step": "update"], ["published": true, "commits": commits, "step": "open"],
            ["ahead": 2, "remoteless": true, "remote": ""], ["kept": ["stash": "abc"]], ["step": "", "next": "push", "ahead": 1],
        ]
        for fields in states {
            let status = try ship(fields)
            for canDelete in [true, false] {
                let groups = ChangesSteps.others(status, choice: .init(), canDelete: canDelete)
                #expect(groups.allSatisfy { !$0.isEmpty })
                // What is blue at the foot is not in the menu as well.
                let main = ChangesSteps.main(status)?.step
                let listed = groups.flatMap { $0 }
                if main == .push { #expect(!listed.contains(.push)) }
                if main == .open { #expect(!listed.contains(.open)) }
                if main == .pull { #expect(!listed.contains(.onward(.pull))) }
                if main == .update { #expect(!listed.contains(.onward(.update))) }
                #expect(listed.contains(.delete) == canDelete)
            }
        }
        // Commits that others may have are not made anew from here.
        #expect(ChangesSteps.others(try ship(["baseNew": 1]), choice: .init(), canDelete: false).flatMap { $0 }.contains(.onward(.rebase)))
        #expect(!ChangesSteps.others(try ship(["baseNew": 1, "published": true]), choice: .init(), canDelete: false).flatMap { $0 }.contains(.onward(.rebase)))
    }

    @Test func aConflictsSidesAreNamedByTheirBranches() throws {
        func paused(_ operation: String, onto: String, kind: String = "both-changed") throws -> ShipStatus.Paused {
            try #require(
                try ship([
                    "paused": [
                        "operation": operation, "onto": onto, "branch": "topic", "at": 2, "of": 5, "conflicts": ["a.rs"],
                        "unresolved": ["a.rs"], "kinds": [kind],
                        "settled": [["path": "b.rs", "took": "ours", "kind": "both-changed", "undo": true]],
                    ]
                ]).paused)
        }
        let merge = try paused("merge", onto: "main")
        #expect(Onward.takes(merge, path: "a.rs", branch: "topic").map(\.1) == ["ours", "theirs"])
        #expect(Onward.takes(merge, path: "a.rs", branch: "topic").map(\.0) == [String(localized: "Take \("topic")"), String(localized: "Take \("main")")])
        #expect(Onward.took(merge.settled[0], merge, branch: "topic") == String(localized: "Took \("topic")"))
        #expect(Onward.files(merge) == ["a.rs", "b.rs"])
        // A rebase turns Git's sides round: the branch's own still stands first.
        let rebase = try paused("rebase", onto: "main")
        #expect(Onward.takes(rebase, path: "a.rs", branch: "topic").map(\.1) == ["theirs", "ours"])
        #expect(Onward.takes(rebase, path: "a.rs", branch: "topic").map(\.0) == [String(localized: "Take \("topic")"), String(localized: "Take \("main")")])
        #expect(Onward.doing(rebase) == String(localized: "Rebasing onto \("main") (\(2) of \(5))"))
        // The branch's own copy on the remote keeps its whole name.
        let own = try paused("merge", onto: "origin/topic")
        #expect(Onward.sides(own, branch: "topic").theirs == "origin/topic")
        // One side deleted it: the file, or its deletion.
        let gone = try paused("merge", onto: "main", kind: "deleted-by-them")
        #expect(Onward.takes(gone, path: "a.rs", branch: "topic").map(\.1) == ["keep", "delete"])
        let words = Onward.conflictWords(rebase, branch: "topic")
        #expect(words.contains("rebasing topic onto main, at commit 2 of 5") && words.contains("- a.rs\n") && words.contains("git rebase --continue"))
    }
}

// What the next commit takes, and the branch's commits.
@MainActor struct ChangesBookTests {
    private func file(_ path: String, _ status: String = "M", staged: Bool = false, unstaged: Bool = true, from: String = "") -> [String: Any] {
        ["path": path, "from": from, "status": status, "staged": staged, "unstaged": unstaged, "added": 3, "removed": 1]
    }

    private func preview(staged: [String], unstaged: [String]?) throws -> CommitPreview {
        var object: [String: Any] = [
            "version": 1, "key": String(repeating: "a", count: 64), "branch": "topic", "head": "0123456789", "paths": staged,
            "hooks": false, "signed": false,
        ]
        object["unstaged"] = unstaged
        return try JSONDecoder().decode(CommitPreview.self, from: JSONSerialization.data(withJSONObject: object))
    }

    /// The pull request's form as the computer proposes it.
    private func proposal(_ title: String, _ body: String = "", on branch: String = "topic", draft: Bool = false) throws
        -> PullRequestPreview
    {
        let object: [String: Any] = [
            "version": 1, "key": String(repeating: "b", count: 64), "repo": "team/shop", "branch": branch, "head": "1",
            "base": "main", "title": title, "body": body, "draft": draft,
        ]
        return try JSONDecoder().decode(PullRequestPreview.self, from: JSONSerialization.data(withJSONObject: object))
    }

    /// A computer that says nothing.
    private struct SilentPipe: BridgePipe {
        let output = AsyncThrowingStream<SSHOutput, Error> { _ in }
        func write(_ data: Data) {}
        func close() {}
    }

    @Test func aPageStaysWithItsWorkspaceWhileTheComputerIsReachedAnew() async throws {
        let host = Computer(Profile(name: "Office", endpoint: .init(host: "host.invalid", user: "test")))
        let terminal = Terminal(id: 1, host: host)
        host.bridge = Bridge(SilentPipe())
        host.terminals = [1: terminal]
        host.layout.rows = [.terminal(1)]
        host.state = .online
        let workspace: [String: Any] = [
            "id": String(repeating: "a", count: 32), "root": "/shop", "project": "shop", "name": "draw-less",
            "folder": "/shop/draw-less", "branch": "topic", "terminals": [1], "git": true, "deletable": true,
        ]
        let list = try ProjectCatalog(
            reading: JSONSerialization.data(withJSONObject: ["version": 1, "workspaces": [workspace], "agents": []]))
        try await host.projects.update(on: host) { _ in list }
        let book = host.projects.changes(of: terminal, on: host)
        let pull = host.projects.pull(of: terminal, on: host)
        #expect(book.item?.name == "draw-less")
        book.message.text = "Draw less"
        // The connection is lost; reached anew, its list is not read yet.
        host.projects.disconnect()
        host.projects.arrange(on: host)
        #expect(host.projects.row(for: 1) == nil)
        #expect(host.projects.changes(of: terminal, on: host) === book)
        #expect(host.projects.pull(of: terminal, on: host) === pull)
        try await host.projects.update(on: host) { _ in list }
        #expect(host.projects.changes(of: terminal, on: host).message.text == "Draw less")
    }

    @Test func whereNothingIsStagedTheCommitTakesEveryFile() throws {
        let all = book(try ship(["files": 3, "changes": [file("a.rs"), file("b.rs", "?"), file("c.rs", "U")]])).choice
        #expect(all.all && all.taken.map(\.path) == ["a.rs", "b.rs"])
        #expect(all.files.map(\.tick) == [.on, .on, .off] && all.whole)
        #expect(all.files[1].file.code == "A" && all.files[2].file.unmerged)
        // Some are staged: those go in, and one staged in part says so.
        let some = book(
            try ship([
                "files": 3, "changes": [file("a.rs", staged: true, unstaged: false), file("b.rs", staged: true), file("c.rs")],
            ])
        ).choice
        #expect(!some.all && some.files.map(\.tick) == [.on, .part, .off] && !some.whole)
        #expect(some.taken.map(\.path) == ["a.rs", "b.rs"])
    }

    @Test func theCommitNamesOnlyWhatWasShown() throws {
        func names(_ files: [[String: Any]], staged: [String], unstaged: [String]?) throws -> ChangesBook.Names {
            ChangesBook.names(book(try ship(["files": files.count, "changes": files])).choice, in: try preview(staged: staged, unstaged: unstaged))
        }
        // Nothing is staged: the files are named.
        #expect(try names([file("a.rs"), file("b.rs")], staged: [], unstaged: ["a.rs", "b.rs"]) == .files(["a.rs", "b.rs"]))
        // Exactly those are staged: none is named, and a part stays a part.
        let part = [file("a.rs", staged: true), file("b.rs")]
        #expect(try names(part, staged: ["a.rs"], unstaged: ["a.rs", "b.rs"]) == .staged)
        // Another one was staged meanwhile: naming the first would take all of it.
        #expect(try names(part, staged: ["a.rs", "b.rs"], unstaged: ["a.rs"]) == .moved)
        let whole = [file("a.rs", staged: true, unstaged: false), file("b.rs")]
        #expect(try names(whole, staged: ["a.rs", "b.rs"], unstaged: []) == .files(["a.rs"]))
        // Gone since: nothing is left to commit.
        #expect(try names([file("a.rs")], staged: [], unstaged: []) == .moved)
        // A renamed file is both of its names.
        #expect(try names([file("new.rs", "R", staged: true, unstaged: false, from: "old.rs")], staged: ["new.rs", "old.rs"], unstaged: []) == .staged)
        // An older Moonship there commits what is staged.
        #expect(try names(whole, staged: ["a.rs"], unstaged: nil) == .staged)
        // It commits what is staged alone, so nothing goes where the marks show more.
        #expect(try names([file("a.rs"), file("b.rs")], staged: ["a.rs"], unstaged: nil) == .moved)
    }

    @Test func commitsTheRemoteLacksStandApart() throws {
        func commits(_ fields: [String: Any]) throws -> ([String], [String]) {
            let commits = book(try ship(fields)).commits
            return (commits.unpushed.map(\.revision.name), commits.pushed.map(\.revision.name))
        }
        let own: [String: Any] = ["key": "", "list": [commit("three", pushed: false), commit("two", pushed: true), commit("one", pushed: true)]]
        #expect(try commits(["ahead": 1, "commits": own]) == (["three"], ["two", "one"]))
        // A computer that does not say which: by how many it lacks.
        let silent: [String: Any] = ["key": "", "list": [commit("three", pushed: nil), commit("two", pushed: nil), commit("one", pushed: nil)]]
        #expect(try commits(["ahead": 2, "commits": silent]) == (["three", "two"], ["one"]))
        // With no remote none waits.
        #expect(try commits(["ahead": 3, "remoteless": true, "commits": silent]) == ([], ["three", "two", "one"]))
        // On the base itself only those not pushed are its own.
        let base = try commits(["branch": "main", "ahead": 1, "recent": [commit("mine", pushed: false), commit("theirs", pushed: true)]])
        #expect(base == (["mine"], []))
        let quiet = try commits(["branch": "main", "ahead": 1, "recent": [commit("mine", pushed: nil), commit("theirs", pushed: nil)]])
        #expect(quiet == (["mine"], []))
        // With no remote nothing else has them: its newest are told.
        let two = [commit("two", pushed: true), commit("one", pushed: true)]
        let newest: [String: Any] = ["ahead": 2, "remoteless": true, "recent": two]
        #expect(try commits(newest.merging(["branch": "main"]) { $1 }) == ([], ["two", "one"]))
        // A branch with none of its own does not tell the base's as its own.
        #expect(try commits(newest) == ([], []))
    }

    @Test func anAmendTakesOnlyWhatIsStaged() throws {
        let some = book(try ship(["files": 2, "changes": [file("a.rs"), file("b.rs")]]))
        #expect(some.choice.taken.count == 2)
        // Nothing is staged: a commit takes every file, an amend none.
        some.begin(.amend)
        #expect(some.choice.taken.isEmpty && some.field == .amend && ChangesBook.shows(some.choice, []))
        some.last = try ship(["files": 2, "changes": [file("a.rs", staged: true, unstaged: false), file("b.rs")]])
        #expect(some.choice.taken.map(\.path) == ["a.rs"])
        #expect(ChangesBook.shows(some.choice, ["a.rs"]) && !ChangesBook.shows(some.choice, ["a.rs", "b.rs"]) && !ChangesBook.shows(some.choice, []))
        some.stopWriting()
        some.last = try ship(["files": 2, "changes": [file("a.rs"), file("b.rs")]])
        #expect(some.choice.all && some.field == nil)
    }

    @Test func aMessageMakesWayWhereNoFileIsLeftToCommit() throws {
        let some = book(try ship(["files": 1, "step": "commit", "changes": [file("a.rs")]]))
        some.begin(.commit)
        some.message.text = "Draw less"
        #expect(some.field == .commit)
        // The agent committed it meanwhile: the push is next, and the words wait.
        some.last = try ship(["ahead": 1, "step": "push", "changes": [[String: Any]]()])
        #expect(some.field == nil && some.message.text == "Draw less")
        // The words for the last commit need no file.
        some.begin(.amend)
        #expect(some.field == .amend)
    }

    @Test func aMessageIsKeptOnlyOnceSomeoneWroteInIt() {
        #expect(!CommitWords(text: "Update a.rs", proposed: "Update a.rs").written)
        #expect(!CommitWords(text: "  \n", proposed: "Update a.rs").written)
        let own = CommitWords(text: "Draw less", proposed: "Update a.rs")
        #expect(own.written)
        // A proposal makes way for what is typed; one's own words go on at their end.
        #expect(!CommitWords(text: "Update a.rs", proposed: "Update a.rs").selection.isInsertion)
        #expect(own.selection.isInsertion && own.selection.indices == .selection(own.text.endIndex..<own.text.endIndex))
    }

    @Test func whatAHookSaidIsHandedOverWithTheCommitItRefused() {
        #expect(HookRefusal.said("A hook of this repository refused the commit. Read what it said, or hand it to the agent."))
        #expect(!HookRefusal.said("Git did not confirm a commit."))
        let refusal = HookRefusal(output: "row.rs: trailing space\n\n", message: " Skip rows \n", files: ["src/row.rs", "a.rs"])
        #expect(
            refusal.words(on: "topic") == """
                A hook of this repository refused the commit on topic. This is what it said:

                ```
                row.rs: trailing space
                ```

                Fix what it asks for, without turning the hook off, then make the commit again with this message:

                Skip rows

                It is to hold these files:
                - src/row.rs
                - a.rs

                """)
        #expect(HookRefusal(output: "no", message: "Skip rows", amends: true).words(on: "topic").contains("amend the last commit again"))
        #expect(HookRefusal(output: "no").words(on: "topic").hasSuffix("without turning the hook off, then commit again.\n"))
        // Of a long one its end goes, where it says what went wrong.
        let long = HookRefusal(output: String(repeating: "ğ", count: 20_000) + " failed").words(on: "topic")
        #expect(long.contains("```\n…\nğ") && long.contains("ğ failed\n```") && !long.contains("\u{FFFD}") && long.utf8.count < 13_000)
        let many = HookRefusal(output: "no", message: "m", files: (1...42).map { "f\($0)" }).words(on: "topic")
        #expect(many.contains("- f40\n- and 2 more\n"))
    }

    @Test func aPullRequestsWordsGoOnWithTheBranch() throws {
        var draft = PullDraft(try proposal("Draw less", "One commit."))
        draft.text = "Only the rows that changed."
        // The title nobody touched is proposed anew; the words typed stay.
        let next = PullDraft(try proposal("Draw less, and later", "Two commits.", draft: true), draft.words)
        #expect(next.title == "Draw less, and later" && next.text == "Only the rows that changed." && next.draft)
    }

    @Test func aPullRequestsWordsStayWithTheirBranch() throws {
        let some = book(try ship())
        some.propose(try proposal("Draw less"))
        some.proposal?.title = "Draw only what changed"
        some.proposing = false
        // Another branch is in front: its form is its own.
        some.propose(try proposal("Later", on: "later"))
        #expect(some.proposal?.title == "Later" && some.proposing)
        some.proposal?.text = "Not yet."
        some.propose(try proposal("Draw less"))
        #expect(some.proposal?.title == "Draw only what changed" && some.proposal?.text == "")
        some.propose(try proposal("Later", on: "later"))
        #expect(some.proposal?.title == "Later" && some.proposal?.text == "Not yet.")
    }

    @Test func aBranchIsSwitchedToOrMade() throws {
        let choice = try #require(
            BranchChoice(
                try value(
                    #"{"version":1,"key":"k","current":"topic","changed":3,"local":["main","fix/list"],"remote":["origin/main","origin/later"],"held":{"other":"/w/other"}}"#)))
        #expect(choice.changed == 3 && choice.held == [.init(branch: "other", folder: "/w/other")])
        #expect(choice.rows(for: "").map(\.kind) == [.here, .remotes, .folders])
        #expect(choice.rows(for: "LIST").flatMap(\.rows) == [.local("fix/list"), .new("LIST")])
        // One that is there under some name is not made again.
        for known in ["topic", "main", "later", "other"] {
            #expect(!choice.rows(for: known).contains { $0.kind == .new })
        }
        #expect(choice.rows(for: " new one ").isEmpty && choice.refuses(" new one "))
        #expect(!["", "topic", "main", "new"].contains(where: choice.refuses))
        #expect(["a", "fix/one-2", "ö"].allSatisfy(BranchChoice.valid))
        #expect(!["", "-a", "/a", "a/", "a.", "a..b", "a b", "a~1", "a.lock", "@", "a@{1}", "a//b", "a\\b"].contains(where: BranchChoice.valid))
        // An older Moonship there says only that some are changed.
        #expect(BranchChoice(try value(#"{"key":"k","current":"a","changed":true}"#))?.changed == 1)
    }

    @Test func aBranchHeldElsewhereNamesTheWorkThatHasIt() {
        // One repository: a workspace is its worktree.
        #expect(BranchChoice.place("/w/orbit/fix-login", of: nil) == "fix-login")
        #expect(BranchChoice.place("/w/orbit/fix-login/", of: nil) == "fix-login")
        // Several: each has one there, under the name it has in the project, and as deep.
        #expect(BranchChoice.place("/w/acme/fix-login/server", of: "/dev/acme/server") == "fix-login/server")
        #expect(
            BranchChoice.place("/w/acme/fix-login/apps/server", of: "/dev/acme/apps/server") == "fix-login/apps/server")
        // One that joined later stands beside its workspace, whose name it has.
        #expect(BranchChoice.place("/w/web/fix-login-server", of: "/dev/server") == "fix-login-server")
    }
}

// Where a note's lines stand in a diff read later.
struct DiffLandingTests {
    private func patch(_ body: String) throws -> ReviewPatch { try ReviewPatch(body, untracked: false) }

    private let before = """
        @@ -10,6 +10,8 @@ impl List {
             fn draw(&self) {
        -        self.all();
        +        for row in self.rows() {
        +            row.draw();
        +        }
             }
         
             fn size(&self) -> Size {
        """

    @Test func aNoteFollowsItsLine() throws {
        let old = try patch(before)
        let anchor = old.anchor(4...4)
        #expect(anchor.rows.map(\.text) == ["            row.draw();"] && anchor.alone)
        #expect(old.place(of: anchor) == 4...4)
        // Two lines came in above it.
        let later = try patch(before.replacingOccurrences(of: "@@ -10,6 +10,8 @@ impl List {", with: "@@ -8,8 +8,12 @@ impl List {\n+    // Rows.\n+    // Only those in sight."))
        #expect(later.place(of: anchor) == 6...6)
        #expect(later.lines[6].number == 12)
        // It was committed meanwhile and is shown as it is around another change.
        let kept = try patch(
            """
            @@ -9,8 +9,9 @@
                 fn draw(&self) {
                     for row in self.rows() {
                         row.draw();
                     }
            +        self.done();
                 }
            """)
        #expect(kept.place(of: anchor) == 3...3)
    }

    @Test func ofTwoLinesThatReadTheSameTheNeighboursSayWhich() throws {
        let twice = try patch(
            """
            @@ -1,8 +1,10 @@
             fn first() {
            +    log();
                 one();
             }
             fn second() {
            +    log();
                 two();
             }
            """)
        let second = twice.anchor(6...6)
        #expect(!second.alone)
        #expect(twice.place(of: second) == 6...6)
        // The first one went, and the second moved up to where it stood.
        let later = try patch(
            """
            @@ -1,8 +1,9 @@
             fn first() {
                 one();
             }
             fn second() {
            +    log();
                 two();
             }
            """)
        #expect(later.place(of: second) == 5...5)
        // The second went: the first is not taken for it.
        let gone = try patch(
            """
            @@ -1,8 +1,9 @@
             fn first() {
            +    log();
                 one();
             }
             fn other() {
                 three();
             }
            """)
        #expect(gone.place(of: second) == nil)
    }

    @Test func aLineThatChangedIsGone() throws {
        let anchor = try patch(before).anchor(4...4)
        #expect(try patch(before.replacingOccurrences(of: "row.draw();", with: "row.draw(frame);")).place(of: anchor) == nil)
        // A bracket alone stands anywhere: without its neighbours it is no place.
        let bracket = try patch(before).anchor(5...5)
        #expect(try patch("@@ -1,2 +1,3 @@\n fn other() {\n+        }\n }").place(of: bracket) == nil)
    }

    @Test func notesGoWithTheirLinesToTheOtherHalf() async throws {
        let diff = FileDiff([(staged: false, patch: try patch(before))])
        var note = try diff.note(4, through: 3, on: "src/list.rs", of: nil)
        note.text = "Skip those out of sight."
        #expect(note.range == 3...4 && !note.source.staged && diff.rows(of: note) == 3...4)
        // It was staged meanwhile, and another change stands in the folder.
        let other = try patch("@@ -40 +42 @@\n-old\n+new")
        let later = FileDiff([(staged: true, patch: try patch(before)), (staged: false, patch: other)])
        let landed = await later.land([note])
        #expect(landed[0].source.staged && landed[0].placed && landed[0].text == note.text && landed[0].id == note.id)
        #expect(later.rows(of: landed[0]) == 3...4)
        #expect(later.changes == [2, 10])
        // Its lines are gone: the note keeps what it was about.
        let gone = await FileDiff([(staged: false, patch: other)]).land([note])
        #expect(!gone[0].placed && gone[0].quote == note.quote && gone[0].text == note.text)
        // Lines of two changes are no one note.
        #expect(throws: BridgeFailure.self) { try later.note(4, through: 10, on: "src/list.rs", of: nil) }
    }

    @Test @MainActor func aNoteThatLandedKeepsItsWords() async throws {
        let notes = ReviewBook()
        let diff = FileDiff([(staged: false, patch: try patch(before))])
        var note = try diff.note(4, through: 4, on: "a.rs", of: nil)
        note.text = "Why?"
        try notes.save(note)
        var draft = try diff.note(2, through: 2, on: "a.rs", of: nil)
        try notes.open(draft)
        draft.text = "It was read before this was typed."
        notes.type("Typed meanwhile", on: draft.source)
        let later = FileDiff([(staged: false, patch: try patch("@@ -9,1 +9,2 @@\n+    // Rows.\n     fn draw(&self) {\n-        self.all();\n+        for row in self.rows() {\n+            row.draw();\n+        }"))])
        notes.place(await later.land([note, draft]))
        #expect(notes.notes.map(\.range) == [5...5] && notes.notes[0].text == "Why?")
        #expect(notes.draft(on: draft.source)?.range == 3...3 && notes.draft(on: draft.source)?.text == "Typed meanwhile")
    }

    @Test func whatHappenedToAFileIsSaidInWords() throws {
        func about(_ head: String, path: String = "a.rs") throws -> [String] {
            PatchWords.about(FileDiff([(staged: false, patch: try patch(head))]).halves[0], path: path)
        }
        #expect(try about("diff --git a/a b/b\nsimilarity index 100%\nrename from src/a b.rs\nrename to src/b.rs") == [String(localized: "Renamed from \("src/a b.rs").")])
        #expect(try about("diff --git a/a b/a\ndeleted file mode 100644\n--- a/a\n+++ /dev/null\n@@ -1 +0,0 @@\n-one") == [String(localized: "This file was deleted.")])
        #expect(try about("diff --git a/a b/a\nold mode 100644\nnew mode 100755") == [String(localized: "It can be run as a program now.")])
        #expect(try about("diff --git a/a b/a\nnew file mode 100644\nindex 0000000..e69de29") == [String(localized: "A new, empty file.")])
        let binary = "diff --git a/a b/a\nindex 1..2 100644\nBinary files a/a and b/a differ"
        #expect(try about(binary, path: "assets/icon.PNG") == [String(localized: "A picture has no lines to compare.")])
        #expect(try about(binary, path: "data.bin") == [String(localized: "This is not a text file: it has no lines to compare.")])
        #expect(try about("rename from old.png\nBinary files differ", path: "icon.png") == [String(localized: "Renamed from \("old.png")."), String(localized: "A picture has no lines to compare.")])
        #expect(try about("") == [String(localized: "There is nothing to show of this change.")])
        // Renamed in the index and changed in the folder: each half says its own.
        let both = FileDiff([
            (staged: true, patch: try patch("diff --git a/a b/b\nsimilarity index 100%\nrename from a\nrename to b")),
            (staged: false, patch: try patch("diff --git a/b b/b\n--- a/b\n+++ b/b\n@@ -1 +1 @@\n-one\n+two")),
        ])
        #expect(both.halves.map { PatchWords.about($0, path: "b") } == [[String(localized: "Renamed from \("a").")], []])
        // A changed file says nothing of itself: its lines do.
        #expect(try about("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-one\n+two").isEmpty)
        // Its preamble is no line of it.
        let diff = FileDiff([(staged: false, patch: try patch("diff --git a/a b/a\n--- a/a\n+++ b/a\n@@ -1 +1 @@\n-one\n+two"))])
        #expect(diff.halves[0].rows.map(\.text) == ["@@ -1 +1 @@", "-one", "+two"] && diff.changes == [4])
        #expect(PatchWords.subtitle("src/list/mod.rs", diff) == "src/list · +1 −1" && PatchWords.subtitle("mod.rs", nil) == "")
    }

    @Test @MainActor func theArrowsGoFromChangeToChangeAndRound() throws {
        let diff = FileDiff([(staged: false, patch: try patch("@@ -1,5 +1,5 @@\n one\n-two\n+2\n three\n-four\n+4\n five"))])
        #expect(diff.changes == [2, 5])
        let place = DiffPlace()
        place.rows = [0, 1, 2, 3]
        #expect(place.here(diff) == 2)
        #expect(place.move(1, in: diff) == 2 && place.move(1, in: diff) == 5 && place.move(1, in: diff) == 2)
        #expect(place.move(-1, in: diff) == 5 && place.here(diff) == 5)
        #expect(DiffPlace().move(1, in: FileDiff([])) == nil)
    }
}

// A pull request's diff, its next step and the comments on its lines.
@MainActor struct PullRequestTests {
    @Test func theDiffIsCutByFileWhateverTheirNames() async throws {
        let text = """
            diff --git a/run.bat b/run.bat
            --- a/run.bat
            +++ b/run.bat
            @@ -1 +1 @@
            -echo one\r
            +echo two\r
            diff --git a/src/list.rs b/src/list.rs
            index 1..2 100644
            --- a/src/list.rs
            +++ b/src/list.rs
            @@ -1 +1 @@
            -diff --git a/fake b/fake
            +two
            diff --git "a/de\\304\\237i\\305\\237iklik.md" "b/de\\304\\237i\\305\\237iklik.md"
            new file mode 100644
            --- /dev/null
            +++ "b/de\\304\\237i\\305\\237iklik.md"
            @@ -0,0 +1 @@
            +Merhaba
            diff --git a/two words.txt b/two words.txt
            --- a/two words.txt\t
            +++ b/two words.txt\t
            @@ -1 +1 @@
            -a
            +b
            diff --git a/old name.rs b/new name.rs
            similarity index 100%
            rename from old name.rs
            rename to new name.rs
            diff --git a/gone.rs b/gone.rs
            deleted file mode 100644
            --- a/gone.rs
            +++ /dev/null
            @@ -1 +0,0 @@
            -gone
            diff --git a/assets/icon one.png b/assets/icon one.png
            index 1..2 100644
            Binary files a/assets/icon one.png and b/assets/icon one.png differ
            diff --git "a/\\304\\237.bin" "b/\\304\\237.bin"
            index 1..2 100644
            Binary files "a/\\304\\237.bin" and "b/\\304\\237.bin" differ
            """
        let diff = PullDiff(text, tip: "abc")
        // A file whose lines end as on Windows does not go on into the next.
        let run = try #require(try await diff.file("run.bat"))
        #expect(run.added == 1 && run.removed == 1 && run.halves[0].patch.lines.last?.text == "+echo two")
        let list = try #require(try await diff.file("src/list.rs"))
        #expect(list.added == 1 && list.removed == 1 && list.halves[0].patch.lines.last?.text == "+two")
        #expect(diff.text(of: "fake") == nil)
        #expect(try await diff.file("değişiklik.md")?.added == 1)
        #expect(try await diff.file("two words.txt")?.removed == 1)
        #expect(try await diff.file("new name.rs")?.about == [.renamed(from: "old name.rs")])
        #expect(try await diff.file("gone.rs")?.about == [.deleted])
        #expect(try await diff.file("assets/icon one.png")?.about == [.binary])
        #expect(try await diff.file("ğ.bin")?.about == [.binary])
        #expect(try await diff.file("nowhere.rs") == nil)
        #expect(ReviewSource.unquoted(#""a \"b\" \\ \t.rs""#) == "a \"b\" \\ \t.rs" && ReviewSource.unquoted("plain") == "plain")
    }

    private func page(_ fields: String) throws -> PullPage {
        try #require(PullPage(answer: value(#"{"version":1,"pull":{"number":7,"head":"abc","title":"Draw less","base":"main","# + fields + "}}")))
    }

    @Test func aPullRequestsNextStepFollowsWhereItStands() throws {
        func main(_ fields: String) throws -> (PullSteps.Main, Bool)? { try PullSteps.main(page(fields)).map { ($0.step, $0.ready) } }
        func step(_ fields: String) throws -> PullSteps.Main? { try main(fields)?.0 }
        let open = #""state":"open","write":true,"methods":["squash"],"#
        let ready = try #require(try main(open + #""checks_state":"passing","mergeable":"yes""#))
        #expect(ready == (.merge, true))
        #expect(try step(#""state":"draft","write":true"#) == .ready)
        #expect(try step(open + #""mergeable":"no","checks":[{"name":"a","state":"failing"}]"#) == .conflicts)
        #expect(try step(open + #""checks":[{"name":"a","state":"failing"},{"name":"b","state":"passing"}]"#) == .checks)
        #expect(try step(open + #""review":"changes""#) == .review)
        // Nothing of it waits here once it is merged, closed, or on its way by itself.
        for fields in [#""state":"merged","write":true"#, #""state":"closed","write":true"#, open + #""queue":2"#, open + #""auto":"squash""#] {
            #expect(try main(fields) == nil && PullSteps.why(page(fields)) == nil)
        }
        // It stands there, dim, with the reason.
        let running = open + #""checks_state":"running""#
        #expect(try #require(try main(running)).1 == false)
        #expect(try PullSteps.why(page(running)) == String(localized: "Checks run. Merge is possible once they pass."))
        let blocked = open + #""blocked":"The branch is behind its base.""#
        #expect(try #require(try main(blocked)).1 == false && PullSteps.why(page(blocked)) == "The branch is behind its base.")
        // A check that no rule asks for was cancelled: it is said, and holds nothing.
        let unstable = open + #""checks_state":"passing","checks":[{"name":"a","state":"cancelled"}],"blocked":"Some checks did not pass.""#
        #expect(try #require(try main(unstable)).1 && PullSteps.why(page(unstable)) == "Some checks did not pass.")
        let queue = open + #""checks_state":"passing","queueRequired":true"#
        #expect(try #require(try main(queue)).1 == false)
        #expect(try PullSteps.why(page(queue)) == String(localized: "\("main") takes merges from the merge queue only. Add it there on GitHub."))
        // Whoever cannot write to it hands work over, but merges nothing.
        #expect(try step(#""state":"open","write":false"#) == nil)
        #expect(try step(#""state":"open","write":false,"checks":[{"name":"a","state":"failing"}]"#) == .checks)
        #expect(try PullSteps.why(page(#""state":"open","write":false"#)) != nil)
        #expect(try PullSteps.why(page(#""state":"open","write":false,"checks":[{"name":"a","state":"failing"}]"#)) == nil)
    }

    @Test func checksThatNeedSomeoneStandFirst() throws {
        let some = try page(
            #""checks":[{"name":"lint","state":"passing"},{"name":"docs","state":"skipped"},{"name":"test","state":"failing"},{"name":"build","state":"running"},{"name":"deploy","state":"approval"},{"name":"e2e","state":"failing"},{"name":"nightly","state":"cancelled"}]"#
        )
        #expect(PullSteps.ranked(some.checks).map(\.name) == ["test", "e2e", "deploy", "build", "lint", "docs", "nightly"])
        #expect(PullLook.open(some).map(\.name) == ["test", "e2e", "deploy", "build"])
        // One called off is told by name where nothing else is; one skipped never is.
        let off = #""checks":[{"name":"lint","state":"passing"},{"name":"docs","state":"skipped"}"#
        #expect(try PullLook.open(page(off + #",{"name":"nightly","state":"cancelled"}]"#)).map(\.name) == ["nightly"])
        #expect(try PullLook.open(page(off + "]")).isEmpty)
    }

    @Test func aCommentsFirstLinesAreItsWords() {
        let said = "<!-- a robot's mark -->Why?\r\n\r\n```rust\r\nlet a = 1;\r\n```\r\nSee `row.rs`.\r\n"
        #expect(PullLook.preview(said) == "Why?\nlet a = 1;\nSee `row.rs`.")
        #expect(PullLook.preview("```suggestion\nlet b = 2;\n```") == "let b = 2;" && PullLook.preview(" \n") == "")
        #expect(!PullLook.long(said) && PullLook.long(String(repeating: "word ", count: 90)))
        #expect(PullLook.long(String(repeating: "-\n", count: 9) + "end"))
    }

    @Test func aLinesCommentIsSentWithItsNumberAndSide() throws {
        let patch = try ReviewPatch("@@ -10,2 +20,2 @@\n one\n-two\n+2", untracked: false)
        var draft = PullLineDraft(anchor: patch.anchor(2...2))
        #expect(draft.old && draft.line == 11 && !draft.written)
        draft.text = " Why? "
        #expect(draft.written)
        #expect(!PullLineDraft(anchor: patch.anchor(3...3)).old && PullLineDraft(anchor: patch.anchor(3...3)).line == 21)
    }

    @Test func aThreadShowsBothLinesItsNumberMayMean() throws {
        let patch = try ReviewPatch(
            "@@ -10,5 +10,6 @@\n ten\n-eleven\n+Eleven\n+more\n twelve\n thirteen\n fourteen\n@@ -30,2 +31,1 @@\n-thirty\n end",
            untracked: false)
        func shown(_ number: Int, old: Bool? = nil) -> [String]? {
            patch.rows(about: number, old: old).map { patch.lines[$0].map(\.text) }
        }
        // The line that was there, and the one in its place.
        #expect(shown(11) == [" ten", "-eleven", "+Eleven", "+more"])
        #expect(shown(10) == [" ten", "-eleven"])
        #expect(shown(14) == [" twelve", " thirteen", " fourteen"])
        // Only the file before has it.
        #expect(shown(30) == ["-thirty", " end"])
        #expect(shown(99) == nil)
        // Told which of the two files the number is of, that line alone.
        #expect(shown(11, old: true) == [" ten", "-eleven", "+Eleven"])
        #expect(shown(11, old: false) == ["-eleven", "+Eleven", "+more"])
        #expect(shown(12, old: true) == ["+more", " twelve", " thirteen"] && shown(30, old: false) == nil)
    }

    @Test func whatGitHubAddsIsReadOrLeftOut() throws {
        let more = PullMore(
            try value(
                #"{"files":[{"path":"a.rs","added":3,"removed":-1,"change":"added","viewed":"viewed"},{"path":""},{"path":"b.rs","change":"renamed"}],"commits":[{"oid":"1","title":"One","at":5},{"title":"none"}],"pending":{"comments":2}}"#))
        #expect(more.files.map(\.code) == ["A", "R"] && more.files[0].removed == 0 && more.files[1].viewed == "unviewed")
        #expect(more.commits.map(\.title) == ["One"] && more.pending == 2)
    }
}

// What the app and the computer say to each other of a workspace's changes.
@MainActor struct ChangesTalkTests {
    private let id = ScriptedComputer.id

    private func status(_ files: [(String, Bool)], _ more: String = "") -> String {
        let changes = files.map { #"{"path":"\#($0.0)","from":"","status":"M","staged":\#($0.1),"unstaged":\#(!$0.1),"added":1,"removed":0}"# }
        return #"{"version":1,"workspace":"w","branch":"topic","head":"\#(String(repeating: "a", count: 40))","base":"main","remote":"origin","target":"topic","repo":"team/shop","next":"none","step":"none","files":\#(files.count),"changes":[\#(changes.joined(separator: ","))]\#(more)}"#
    }

    @Test func anAmendGoesWithWhatIsStagedByThen() async throws {
        var staged = Set<String>()
        func key() -> String { String(repeating: "\(staged.count)", count: 64) }
        let there = try await ScriptedComputer([
            "ship": { _ in status(["a.rs", "b.rs"].map { ($0, staged.contains($0)) }) },
            "stage": { words in
                staged.formUnion(words.dropFirst(3))
                return #"{"version":1,"message":""}"#
            },
            "amend": { words in
                if words.count == 2 {
                    return #"{"version":1,"key":"\#(key())","message":"Draw","on":"","paths":[\#(staged.sorted().map { #""\#($0)""# }.joined(separator: ","))]}"#
                }
                return words[2] == key()
                    ? #"{"version":1,"message":"Amended."}"# : "The workspace or Git changed since the preview. Review it again."
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        book.writeAmend()
        try await there.until { book.field == .amend && book.step == nil }
        #expect(book.choice.taken.isEmpty && book.amended.text == "Draw")
        // A file is put in while the words are written.
        book.press(try #require(book.files.first))
        book.amended.text = "Draw less"
        #expect(book.choice.taken.map(\.path) == ["a.rs"])
        book.amend()
        try await there.until { book.step == nil }
        #expect(there.asked("amend").last == ["amend", id, key(), "Draw less"])
        #expect(book.result == "Amended." && book.field == nil && book.amended.text == "")
        // One that was staged there meanwhile is shown before it is taken.
        book.writeAmend()
        try await there.until { book.field == .amend && book.step == nil }
        book.amended.text = "Draw even less"
        staged.insert("b.rs")
        book.amend()
        try await there.until { book.step == nil }
        #expect(there.asked("amend").last?.count == 2)
        #expect(book.result == String(localized: "The last commit or the staged files changed. Look at them, then amend."))
        await book.settled()
        #expect(book.field == .amend && book.amended.text == "Draw even less" && book.choice.taken.count == 2)
        book.amend()
        try await there.until { book.step == nil }
        #expect(there.asked("amend").last == ["amend", id, key(), "Draw even less"] && book.result == "Amended.")
    }

    @Test func anAmendClosesWhereAnotherCommitCame() async throws {
        var head = "a"
        let there = try await ScriptedComputer([
            "ship": { _ in
                status([("a.rs", true)])
                    .replacingOccurrences(of: String(repeating: "a", count: 40), with: String(repeating: head, count: 40))
            },
            "amend": { _ in
                #"{"version":1,"key":"\#(ScriptedComputer.key)","message":"Draw","on":"","paths":["a.rs"]}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        let closed = String(localized: "The last commit is another one now: the amend was closed.")
        // Seen as the page is read again.
        book.writeAmend()
        try await there.until { book.field == .amend && book.step == nil }
        book.refresh()
        await book.settled()
        #expect(book.field == .amend && book.result == nil)
        head = "b"
        book.refresh()
        await book.settled()
        #expect(book.field == nil && book.result == closed)
        // Not seen before the press, and with the same words as the one before.
        book.writeAmend()
        try await there.until { book.field == .amend && book.step == nil }
        book.amended.text = "Draw less"
        head = "c"
        book.amend()
        try await there.until { book.step == nil }
        #expect(there.asked("amend").allSatisfy { $0.count == 2 })
        #expect(book.field == nil && book.result == closed && book.issue == nil)
    }

    @Test func whatStoppedAPushSaysWhatItIsAbout() async throws {
        let reason = "Check push access, hooks and passwordless Git sign-in in a Terminal on this computer."
        let there = try await ScriptedComputer([
            "ship": { _ in status([]) },
            "push": { words in
                words.count > 2
                    ? reason
                    : #"{"version":1,"key":"\#(ScriptedComputer.key)","branch":"topic","head":"1","remote":"origin","target":"topic","destination":"origin/topic","setUpstream":false,"hooks":false,"signed":false}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        book.push()
        try await there.until { book.step == nil }
        #expect(there.asked("push").count == 2)
        #expect(book.issue == String(localized: "The push did not go.") + " " + reason)
    }

    @Test func filesInConflictAreSettledInTheOrderTheyArePressed() async throws {
        var settled = [String]()
        let there = try await ScriptedComputer([
            "ship": { _ in
                let open = ["a.rs", "b.rs", "c.rs"].filter { !settled.contains($0) }
                func list(_ rows: [String]) -> String { rows.joined(separator: ",") }
                let named = list(open.map { #""\#($0)""# })
                return status(
                    open.map { ($0, false) },
                    #","step":"\#(open.isEmpty ? "continue" : "resolve")","paused":{"operation":"merge","onto":"main","branch":"topic","at":0,"of":0,"conflicts":[\#(named)],"unresolved":[\#(named)],"kinds":[\#(list(open.map { _ in #""both-changed""# }))],"settled":[\#(list(settled.map { #"{"path":"\#($0)","took":"ours","kind":"both-changed","undo":true}"# }))]}"#)
            },
            "resolve": { words in
                guard words.count > 2 else { return #"{"version":1,"key":"\#(ScriptedComputer.key)"}"# }
                settled.append(words[4])
                return #"{"version":1,"message":"Took \#(words[4]) from topic."}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        #expect(book.ship?.paused.map(Onward.files) == ["a.rs", "b.rs", "c.rs"])
        book.settle("b.rs", "ours")
        book.settle("a.rs", "ours")
        book.settle("a.rs", "theirs")
        #expect(book.settling.map(\.path) == ["b.rs", "a.rs"])
        try await there.until { book.step == nil && book.settling.isEmpty }
        #expect(there.asked("resolve").filter { $0.count > 2 }.map { Array($0.suffix(2)) } == [["ours", "b.rs"], ["ours", "a.rs"]])
        await book.settled()
        // Each stands where it stood, and its row says what was taken.
        let paused = try #require(book.ship?.paused)
        #expect(Onward.files(paused) == ["a.rs", "b.rs", "c.rs"] && paused.unresolved == ["c.rs"] && book.result == nil)
        // A side that was taken is given back unasked: nothing anybody wrote is lost by it.
        book.settle("a.rs", "undo")
        #expect(book.question == nil && book.settling.map(\.how) == ["undo"])
        try await there.until { book.step == nil && book.settling.isEmpty }
    }

    @Test func anAnswerIsTakenWhileThePageIsStillRead() async throws {
        var holds = false
        let key = ScriptedComputer.key
        let there = try await ScriptedComputer([
            "ship": { _ in holds ? nil : status([], #","ahead":1,"step":"push""#) },
            "push": { words in
                words.count == 2
                    ? #"{"version":1,"key":"\#(key)","branch":"topic","head":"1","remote":"origin","target":"topic","destination":"origin/topic","setUpstream":false,"hooks":true,"signed":false}"#
                    : #"{"version":1,"message":"Pushed."}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        // The next look at the workspace takes its time.
        holds = true
        book.refresh()
        book.push()
        try await there.until { book.question != nil }
        let question = try #require(book.question)
        book.question = nil
        try await there.until { book.step == nil }
        question.yes()
        try await there.until { there.asked("push").count == 2 }
        #expect(there.asked("push").last == ["push", id, key])
        holds = false
        there.release()
        try await there.until { book.step == nil }
        #expect(book.result == "Pushed.")
    }

    @Test func anotherBranchIsAskedOfGitHub() async throws {
        let there = try await ScriptedComputer([
            "ship": { _ in status([], #","refresh":true"#) }, "switch": { _ in #"{"version":1,"message":"Switched to main."}"# },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        #expect(there.asked("ship").allSatisfy { $0.count == 2 })
        let choice = try #require(BranchChoice(try value(#"{"key":"k","current":"topic","changed":0,"local":["main"],"remote":[],"held":{}}"#)))
        // Not while an agent works in the folder.
        var facts = Facts(id: there.terminal.id)
        facts.status = "working"
        there.host.facts[facts.id] = facts
        #expect(book.agentWorks)
        book.switchBranch(choice, to: "main", new: false)
        #expect(book.step == nil)
        there.host.facts[facts.id]?.status = "done"
        book.switchBranch(choice, to: "main", new: false)
        try await there.until { there.asked("ship").contains(["ship", id, "--refresh"]) }
        #expect(there.asked("switch") == [["switch", id, "k", "main"]])
    }

    @Test func aBranchThatWasNotMadeKeepsItsName() async throws {
        let there = try await ScriptedComputer([
            "ship": { _ in status([]) }, "switch": { _ in "Git could not make the branch." },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        let branches = #"{"key":"k","current":"topic","changed":0,"local":["main"],"remote":[],"held":{}}"#
        let choice = try #require(BranchChoice(try value(branches)))
        book.switchBranch(choice, to: "draw-only-what-changed", new: true)
        try await there.until { book.step == nil }
        #expect(book.issue != nil && book.newBranch == "draw-only-what-changed")
        there.answers["switch"] = { _ in #"{"version":1,"message":"Made it."}"# }
        book.issue = nil
        book.switchBranch(choice, to: book.newBranch, new: true)
        try await there.until { book.step == nil }
        #expect(there.asked("switch").last?.suffix(2) == ["draw-only-what-changed", "new"] && book.newBranch.isEmpty)
    }

    @Test func aRefusedCommitKeepsItsWordsAndWhatTheHookSaid() async throws {
        let key = ScriptedComputer.key
        let there = try await ScriptedComputer([
            "ship": { _ in status([("a.rs", false)], #","step":"commit""#) },
            "commit": { words in
                words.count == 2
                    ? #"{"version":1,"key":"\#(key)","branch":"topic","head":"1","paths":[],"unstaged":["a.rs"],"message":"Update a.rs","hooks":true,"signed":false}"#
                    : "A hook of this repository refused the commit. Read what it said, or hand it to the agent."
            },
            "refused": { _ in #"{"version":1,"output":"a.rs: trailing space"}"# },
        ])
        defer { there.stop() }
        let book = there.host.projects.changes(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        book.write()
        try await there.until { book.field == .commit && book.step == nil }
        #expect(book.message.text == "Update a.rs" && book.hooks)
        book.message.text = "Draw less"
        book.commit()
        // A second press while it is made does nothing.
        book.commit()
        try await there.until { book.step == nil }
        #expect(there.asked("commit").filter { $0.count > 2 } == [["commit", id, key, "Draw less", "--", "a.rs"]])
        #expect(book.refused && book.refusal == HookRefusal(output: "a.rs: trailing space", message: "Draw less", files: ["a.rs"]))
        #expect(book.field == .commit && book.message.text == "Draw less" && book.issue == nil)
    }

    @Test func aPageOpenedBeforeTheListGoesOnWithItsNotes() async throws {
        let there = try await ScriptedComputer(["ship": { _ in status([]) }])
        defer { there.stop() }
        there.host.projects.disconnect()
        let other = Terminal(id: 2, host: there.host)
        there.host.terminals[2] = other
        there.host.facts[2] = Facts(id: 2)
        there.host.facts[2]?.folder = "/shop/draw-less"
        there.host.layout.rows = [.terminal(1), .terminal(2)]
        there.host.projects.arrange(on: there.host)
        // No workspace is known of this tab yet.
        let book = there.host.projects.changes(of: other, on: there.host)
        #expect(book.item == nil)
        book.show(for: other, computer: "Office")
        let patch = try ReviewPatch("@@ -9,2 +9,3 @@\n one\n+two\n three", untracked: false)
        var note = try FileDiff([(staged: false, patch: patch)]).note(2, through: 2, on: "a.rs", of: nil)
        note.text = "Why two?"
        try book.notes.save(note)
        there.answers["list"] = { _ in
            #"{"version":1,"workspaces":[{"id":"\#(ScriptedComputer.id)","root":"/shop","project":"shop","name":"draw-less","folder":"/shop/draw-less","branch":"topic","terminals":[1,2],"git":true,"deletable":true}],"agents":[]}"#
        }
        there.host.projects.refresh(on: there.host)
        try await there.until { there.host.projects.row(for: 2)?.workspace != nil }
        #expect(there.host.projects.changes(of: other, on: there.host) === book)
        #expect(book.item?.name == "draw-less" && book.reader === other && book.notes.notes.map(\.text) == ["Why two?"])
    }
}

// What the app and the computer say to each other of a pull request.
@MainActor struct PullTalkTests {
    private let id = ScriptedComputer.id

    private func pull(_ fields: String, _ beside: String = "", number: Int = 7) -> String {
        #"{"version":1\#(beside),"pull":{"number":\#(number),"title":"Draw less","base":"main","state":"open","write":true,"files":1,\#(fields)}}"#
    }
    private let one = "diff --git a/a.rs b/a.rs\n--- a/a.rs\n+++ b/a.rs\n@@ -9,2 +9,3 @@\n one\n+two\n three\n"

    private func json(_ text: String) -> String { String(decoding: try! JSONEncoder().encode(text), as: UTF8.self) }

    @Test func aLinesCommentIsSentToWhereItsLineIsNow() async throws {
        var head = "abc"
        var diff = one
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"\#(head)""#) }, "pull-diff": { _ in #"{"version":1,"diff":\#(json(diff))}"# },
            "pull-more": { _ in #"{"version":1,"files":[{"path":"a.rs"}]}"# },
            "pull-do": { _ in pull(#""head":"\#(head)""#) },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        let patch = try #require(try await book.file("a.rs", for: there.terminal)?.halves.first?.patch)
        let row = try #require(patch.lines.firstIndex { $0.text == "+two" })
        book.lines["a.rs"] = PullLineDraft(anchor: patch.anchor(row...row), text: "Why?")
        #expect(book.lines["a.rs"]?.line == 10)
        // The agent pushes lines above it, and the page reads the new diff.
        head = "def"
        diff = one.replacingOccurrences(of: "@@ -9,2 +9,3 @@", with: "@@ -1,2 +1,4 @@\n top\n+new\n+newer\n low\n@@ -9,2 +11,3 @@")
        book.refresh()
        let fresh = try await book.file("a.rs", for: there.terminal)
        book.follow("a.rs", in: fresh)
        #expect(book.lines["a.rs"]?.line == 12 && book.lines["a.rs"]?.text == "Why?")
        book.comment(on: "a.rs", now: true)
        try await there.until { book.acting == nil }
        #expect(there.asked("pull-do").last == ["pull-do", id, "7", "line", "a.rs", "12", "right", "now", "Why?"])
        #expect(book.lines["a.rs"] == nil)
        // It moves on once more after the page read it, and nobody looked.
        await book.settled()
        let next = try #require(fresh?.halves.first?.patch)
        let at = try #require(next.lines.firstIndex { $0.text == "+two" })
        book.lines["a.rs"] = PullLineDraft(anchor: next.anchor(at...at), text: "And here?")
        (head, diff) = ("ghi", one)
        book.comment(on: "a.rs", now: false)
        try await there.until { book.acting == nil }
        #expect(there.asked("pull-do").last == ["pull-do", id, "7", "line", "a.rs", "10", "right", "add", "And here?"])
        // The line itself is gone: nothing is sent, and the words stay.
        await book.settled()
        book.lines["a.rs"] = PullLineDraft(anchor: patch.anchor(row...row), text: "Gone?")
        (head, diff) = ("jkl", one.replacingOccurrences(of: "+two", with: "+2"))
        let sent = there.asked("pull-do").count
        book.comment(on: "a.rs", now: true)
        try await there.until { book.acting == nil }
        #expect(there.asked("pull-do").count == sent && book.issue != nil && book.lines["a.rs"]?.text == "Gone?")
    }

    /// Where GitHub cannot be asked, what its computer noted of the request is
    /// known all the same, and why the page is not there.
    @Test func whatIsKnownOfARequestIsThereWhereItsPageIsNot() async throws {
        let why = "This computer cannot reach GitHub. Check its connection, then refresh."
        let there = try await ScriptedComputer([
            "pull-page": { _ in why },
            "pulls": { [id] _ in
                #"{"version":1,"pulls":[{"workspace":"\#(id)","number":7,"title":"Draw less","state":"draft","url":"https://github.com/a/b/pull/7"}]}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        #expect(book.known == nil && book.heading == nil)
        // A notification of it names it before any note is read.
        let told =
            #"{"number":3,"kind":"checks","title":"Merged","at":1,"read":false,"workspace":"\#(id)","link":"https://github.com/a/b/pull/7"}"#
        there.host.inbox.take(
            try JSONDecoder().decode(
                ListNotices.self, from: Data(#"{"version":1,"unread":1,"revision":1,"notifications":[\#(told)]}"#.utf8)),
            asked: there.host.inbox.ask())
        let page = URL(string: "https://github.com/a/b/pull/7")
        #expect(book.known == .init(number: 7, page: page) && book.heading == "#7")
        book.refresh()
        await book.settled()
        #expect(book.page == nil && book.failure == why)
        #expect(book.known == .init(number: 7, title: "Draw less", state: "draft", page: page))
        #expect(book.heading == "#7 Draw less")
        // It is asked for once: the page that is there needs no notes.
        there.answers["pull-page"] = { _ in pull(#""head":"abc""#) }
        there.answers["pull-more"] = { _ in #"{"version":1}"# }
        book.refresh()
        await book.settled()
        #expect(book.page?.title == "Draw less" && book.failure == nil && there.asked("pulls").count == 1)
    }

    @Test func newsStaysOnThePageUntilAnAgentHasIt() async throws {
        var untold = "One check failed."
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"abc","auto":"squash""#, #","untold":\#(json(untold)),"outside":\#(untold.isEmpty ? 0 : 1)"#) },
            "pull-more": { _ in #"{"version":1}"# },
            "pull-ask": { _ in
                untold = ""
                return #"{"version":1,"text":"The check test failed."}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        #expect(book.news == .init(untold: "One check failed.", outside: 1))
        var words: HandedWords?
        book.ask(["news"]) { words = $0 }
        try await there.until { words != nil && book.acting == nil }
        await book.settled()
        // The computer counts it as told. No agent has it yet.
        #expect(book.page?.untold == "" && book.news == .init(untold: "One check failed.", outside: 1))
        #expect(words?.text == "The check test failed.")
        words?.taken()
        #expect(book.news == nil)
    }

    /// The computer watches the pull request of the workspace's branch alone.
    /// Of any other it says nothing of the agent, and a press on Tell the
    /// Agent there would be about the workspace's own.
    @Test func whetherTheAgentHearsOfItIsAskedOfTheBranchsOwnAlone() async throws {
        var says = #","watch":false"#
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"abc""#, says) }, "pull-more": { _ in #"{"version":1}"# },
            "pull-watch": { words in
                says = #","watch":\#(words.last == "on")"#
                return #"{"version":1}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        #expect(book.watches == nil)
        book.refresh()
        await book.settled()
        #expect(book.watches == false)
        book.watch(true)
        #expect(book.watches == true)
        try await there.until { book.watching == nil }
        #expect(book.watches == true && there.asked("pull-watch").count == 1)
        says = ""
        book.refresh()
        await book.settled()
        #expect(book.page != nil && book.watches == nil)
    }

    @Test func whatIsWrittenStaysWithItsRequest() async throws {
        var number = 7
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"abc""#, number: number) },
            "pull-more": { _ in #"{"version":1,"files":[{"path":"a.rs"}]}"# },
            "pull-diff": { _ in #"{"version":1,"diff":\#(json(one))}"# },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        let patch = try #require(try await book.file("a.rs", for: there.terminal)?.halves.first?.patch)
        await book.settled()
        book.lines["a.rs"] = PullLineDraft(anchor: patch.anchor(4...4), text: "Why?")
        book.write(.comment)
        book.comment = "Half a thought"
        // The workspace has another request by now.
        number = 9
        book.refresh()
        await book.settled()
        #expect(book.page?.number == 9 && book.comment == "" && book.lines.isEmpty && book.writing == nil && book.diff == nil)
        book.comment = "Another"
        number = 7
        book.refresh()
        await book.settled()
        #expect(book.comment == "Half a thought" && book.lines["a.rs"]?.text == "Why?")
    }

    @Test func ofWhatWasSentNothingStaysInItsField() async throws {
        var answer: String?
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"abc""#) }, "pull-do": { _ in answer },
            "pull-more": { _ in #"{"version":1,"files":[{"path":"a.rs"}]}"# },
            "pull-diff": { _ in #"{"version":1,"diff":\#(json(one))}"# },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        let patch = try #require(try await book.file("a.rs", for: there.terminal)?.halves.first?.patch)
        await book.settled()
        /// Sends, and writes on before GitHub has answered.
        func send(_ press: () -> Void, _ on: () -> Void = {}) async throws {
            let before = there.asked("pull-do").count
            answer = nil
            press()
            try await there.until { there.asked("pull-do").count > before }
            on()
            answer = pull(#""head":"abc""#)
            there.release()
            try await there.until { book.acting == nil }
            await book.settled()
        }
        book.write(.comment)
        book.comment = "First. "
        try await send(book.send) { book.comment += "Then this." }
        #expect(book.comment == "Then this." && book.writing == .comment)
        try await send(book.send)
        #expect(there.asked("pull-do").last?.last == "Then this." && book.comment.isEmpty && book.writing == nil)
        book.replies["one"] = "Yes."
        try await send({ book.reply(to: "one") }) { book.replies["one"]? += "\nOr no." }
        #expect(book.replies["one"] == "Or no.")
        book.lines["a.rs"] = PullLineDraft(anchor: patch.anchor(4...4), text: "Why?")
        try await send({ book.comment(on: "a.rs", now: true) }) { book.lines["a.rs"]?.text += " Here too." }
        #expect(book.lines["a.rs"]?.text == "Here too.")
        // Written anew meanwhile, it is another one.
        book.write(.changes)
        book.changes = "Split it."
        try await send(book.send) { book.changes = "Leave it." }
        #expect(book.changes == "Leave it." && book.writing == .changes)
    }

    @Test func whyTheFilesCouldNotBeReadIsSaidAndAskedAgain() async throws {
        var said = "GitHub is busy on this computer. Try again in a moment."
        let there = try await ScriptedComputer(["pull-page": { _ in pull(#""head":"abc""#) }, "pull-more": { _ in said }])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        func look() async {
            book.refresh()
            await book.settled()
        }
        await look()
        #expect(book.more == nil && book.moreFailure == said && !book.older)
        said = "Unknown Projects command."
        await look()
        #expect(book.older && book.moreFailure == nil)
        // The Moonship there was updated meanwhile.
        said = #"{"version":1,"files":[{"path":"a.rs"}]}"#
        await look()
        #expect(!book.older && book.moreFailure == nil && book.more?.files.map(\.path) == ["a.rs"])
    }

    @Test func aCommentFromOutsideIsReadOnce() async throws {
        var (left, refuses) = (2, true)
        let there = try await ScriptedComputer([
            "pull-page": { _ in
                pull(
                    #""head":"abc","comments":[{"id":"IC_1","author":"sam","role":"","body":"One"},{"id":"IC_2","author":"sam","role":"","body":"Two"},{"id":"IC_3","author":"dana","role":"member","body":"Three"}]"#,
                    #","untold":"","outside":\#(left)"#)
            },
            "pull-more": { _ in #"{"version":1}"# },
            "pull-shown": { _ in
                guard !refuses else { return "GitHub is busy on this computer. Try again in a moment." }
                left -= 1
                return #"{"version":1}"#
            },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        let said = try #require(book.page?.comments)
        #expect(said.map(\.outside) == [true, true, false])
        // What could not be told is told the next time it is in sight.
        book.shown([said[0]])
        try await there.until { there.asked("pull-shown").count == 1 }
        try await Task.sleep(for: .milliseconds(20))
        refuses = false
        book.shown([said[0]])
        try await there.until { book.page?.outside == 1 }
        #expect(there.asked("pull-shown").last == ["pull-shown", id, "IC_1"])
        // It comes into sight again: nothing is asked of GitHub for that.
        await book.settled()
        let looks = there.asked("pull-page").count
        book.shown([said[0]])
        book.shown([said[2]])
        await book.settled()
        #expect(there.asked("pull-shown").count == 2 && there.asked("pull-page").count == looks)
        book.shown([said[1]])
        try await there.until { book.page?.outside == 0 }
        #expect(there.asked("pull-shown").last == ["pull-shown", id, "IC_2"])
    }

    @Test func whatWasDoneWhileItWasReadIsReadAgain() async throws {
        let ready = pull(#""head":"abc""#)
        let draft = ready.replacingOccurrences(of: #""state":"open""#, with: #""state":"draft""#)
        var (now, holds) = (draft, false)
        let there = try await ScriptedComputer([
            "pull-page": { _ in holds ? nil : now }, "pull-more": { _ in #"{"version":1}"# }, "pull-do": { _ in ready },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        #expect(book.page?.state == "draft")
        holds = true
        book.refresh()
        try await there.until { there.asked("pull-page").count == 2 }
        book.markReady()
        try await there.until { book.acting == nil }
        #expect(book.page?.state == "open")
        // The answer begun before it comes last, and has it as it was.
        holds = false
        there.release()
        now = ready
        await book.settled()
        #expect(book.page?.state == "open" && there.asked("pull-page").count == 3)
    }

    @Test func aFileMarkedWhileTheListIsReadStaysMarked() async throws {
        var viewed = "unviewed"
        var holds = false
        let there = try await ScriptedComputer([
            "pull-page": { _ in pull(#""head":"abc""#) },
            "pull-more": { _ in holds ? nil : #"{"version":1,"files":[{"path":"a.rs","viewed":"\#(viewed)"}]}"# },
            "pull-do": { _ in pull(#""head":"abc""#) },
        ])
        defer { there.stop() }
        let book = there.host.projects.pull(of: there.terminal, on: there.host)
        book.refresh()
        await book.settled()
        holds = true
        book.refresh()
        try await there.until { there.asked("pull-more").count == 2 }
        book.view("a.rs", true)
        try await there.until { book.acting == nil }
        // The answer begun before the mark comes last, and has the file as it was.
        holds = false
        there.release()
        viewed = "viewed"
        await book.settled()
        #expect(book.more?.files.first?.viewed == "viewed" && there.asked("pull-more").count == 3)
    }
}

/// A discard is confirmed by the keys of the files that were shown, a renamed
/// one by both its names, so that another file an agent writes meanwhile does
/// not take the yes away.
@Test func aDiscardIsConfirmedByTheKeysOfItsFiles() throws {
    let whole = ["discard", "w", "all"]
    let told = try value(
        #"{"key":"all","paths":["a","new","old"],"files":[{"path":"a","from":"","kind":"changed","key":"1"},{"path":"new","from":"old","kind":"changed","key":"2"}]}"#
    )
    #expect(Onward.discarding(told, whole) == ["discard", "w", "1,2", "--", "a", "old", "new"])
    // A computer of before gives them none, and one without is one too many.
    for before in [
        #"{"key":"all","paths":["a"],"files":[{"path":"a","from":"","kind":"changed"}]}"#,
        #"{"key":"all","paths":["a","b"],"files":[{"path":"a","from":"","kind":"changed","key":"1"},{"path":"b","from":"","kind":"new"}]}"#,
        #"{"key":"all","paths":["a"]}"#,
    ] { #expect(Onward.discarding(try value(before), whole) == whole) }
}
