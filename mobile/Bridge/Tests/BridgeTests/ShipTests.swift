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
