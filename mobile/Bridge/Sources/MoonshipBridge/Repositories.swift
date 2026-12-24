import Foundation

/// One of the Git repositories of a project, or of a piece of work that has
/// a folder of each.
public struct ProjectRepository: Identifiable, Decodable, Sendable, Equatable {
    /// It goes wherever a workspace's id goes. That of the row's own folder
    /// is the row's.
    public let id: ProjectID
    /// What a person reads: its folder's name, with the folder before it
    /// where two are alike.
    public let name: String
    /// The way to it from where an agent starts: "." is that folder.
    public let at: String
    public let folder: String
    /// Its folder in the project: the same, but in a piece of work.
    public let source: String
    public let branch: String
    private let missing: Bool?
    /// Its folder is not there any more.
    public var isMissing: Bool { missing == true }

    /// A path in it, from where an agent starts: "../server/src/a.rs".
    public func path(_ inside: String) -> String {
        at == "." || at.isEmpty ? inside : at + "/" + inside
    }

    /// Those of one row. With one that cannot be read, or twice, the row
    /// goes on as one of a project of one repository.
    struct Row: Decodable, Sendable, Equatable {
        let all: [ProjectRepository]

        init(from decoder: any Decoder) throws {
            let told = try decoder.singleValueContainer().decode([ProjectRepository].self)
            let whole = told.allSatisfy { repo in
                !repo.name.isEmpty && !repo.at.isEmpty
                    && [repo.folder, repo.source].allSatisfy {
                        $0.hasPrefix("/") && $0.utf8.count <= 4096 && !$0.utf8.contains(0)
                    }
            }
            guard whole, told.count <= 64, Set(told.map(\.id)).count == told.count else {
                throw BridgeFailure.malformed
            }
            all = told
        }
    }
}

/// What waits in one repository of a row, as the computer tells of all of
/// them in one look (`projects ship ROW --repositories`). It asks no server.
public struct RepositoryLook: Sendable, Equatable {
    public let branch: String
    /// How many files have changes, and how many of them are staged.
    public let files, staged: Int
    public let added, removed: Int
    /// The lines of every file are counted.
    public let complete: Bool
    /// Commits that wait to be pushed, and those the remote has more.
    public let ahead, behind: Int
    public let conflicts: Int
    /// The operation Git waits in: merge, rebase, cherry-pick or revert;
    /// empty for none.
    public let paused: String
    /// Its pull request as the computer saw it last.
    public let pull: PullNote?
    /// Why it cannot be read; empty where it can.
    public let problem: String
    /// Its own programs, such as its hooks, wait for a person's yes.
    public let waits: Bool

    public init(
        branch: String, files: Int = 0, staged: Int = 0, added: Int = 0, removed: Int = 0, complete: Bool = true,
        ahead: Int = 0, behind: Int = 0, conflicts: Int = 0, paused: String = "", pull: PullNote? = nil,
        problem: String = "", waits: Bool = false
    ) {
        self.branch = branch
        self.files = files
        self.staged = staged
        self.added = added
        self.removed = removed
        self.complete = complete
        self.ahead = ahead
        self.behind = behind
        self.conflicts = conflicts
        self.paused = paused
        self.pull = pull
        self.problem = problem
        self.waits = waits
    }

    /// The same of a repository that was read whole. Its pull request stays
    /// as it was known `before` where this look asked no server, for as long
    /// as the branch is the same.
    public init(_ ship: ShipStatus, of id: ProjectID, before: RepositoryLook? = nil) {
        let changes = ship.changes ?? []
        let known = ship.checked || before?.branch != ship.branch ? nil : before?.pull
        self.init(
            branch: ship.branch, files: ship.files,
            // One in conflict cannot be committed, whatever Git has staged of it.
            staged: changes.count { $0.staged && $0.status != "U" }, added: ship.added, removed: ship.removed,
            complete: ship.linesComplete, ahead: ship.remoteless ? 0 : ship.ahead, behind: ship.behind,
            conflicts: ship.paused?.unresolved.count ?? changes.count { $0.status == "U" },
            paused: ship.paused?.operation ?? "", pull: ship.pr.map { PullNote($0, of: id.word) } ?? known,
            waits: ship.programs?.allowed == false)
    }

    /// There is something to commit in it, or Git waits in it.
    public var changed: Bool { files > 0 || !paused.isEmpty }

    /// Another look saw the same: lines count where both have all of them.
    public func counts(as other: RepositoryLook) -> Bool {
        let lines = !complete || !other.complete || added == other.added && removed == other.removed
        return lines && branch == other.branch && paused == other.paused
            && [files, staged, ahead, behind, conflicts]
                == [other.files, other.staged, other.ahead, other.behind, other.conflicts]
    }

    /// Of each repository of `row`, by its id; nil where the answer is none
    /// to that question.
    public static func all(_ answer: ChatValue, of row: ProjectID) -> [Data: RepositoryLook]? {
        guard answer["workspace"]?.string == row.word, let list = answer["repositories"]?.array else { return nil }
        var looks = [Data: RepositoryLook]()
        for one in list.prefix(64) {
            guard let id = one["id"]?.string, !id.isEmpty else { continue }
            func count(_ key: String) -> Int { max(0, one[key]?.int ?? 0) }
            func text(_ key: String) -> String { String((one[key]?.string ?? "").prefix(2000)) }
            let paused = text("paused")
            looks[Data(id.utf8)] = RepositoryLook(
                branch: text("branch"), files: count("files"), staged: count("staged"), added: count("added"),
                removed: count("removed"), complete: one["complete"]?.bool ?? false, ahead: count("ahead"),
                behind: count("behind"), conflicts: count("conflicts"),
                paused: ["merge", "rebase", "cherry-pick", "revert"].contains(paused) ? paused : "",
                pull: one["pull"].flatMap { PullNote($0, of: id) }, problem: text("problem"),
                waits: one["allow"]?.bool == true)
        }
        return looks
    }
}
