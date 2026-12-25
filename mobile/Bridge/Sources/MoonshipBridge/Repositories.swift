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
    public var pull: PullNote?
    /// Why it cannot be read, or what stands in the way; empty where nothing
    /// is said.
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
            // The one reason that is as true of it once it is read whole.
            problem: ship.remoteless && ship.reason == Self.noRemote ? "Only on this computer" : "",
            waits: ship.programs?.allowed == false)
    }

    /// What a computer says of the next step where there is no remote to go to.
    private static let noRemote = "Add a Git remote named origin or set the upstream in Terminal."

    /// There is something to commit in it, or Git waits in it.
    public var changed: Bool { files > 0 || !paused.isEmpty }

    /// Something can be done in it: its folder is there, and holds a
    /// repository.
    public var isThere: Bool { problem.isEmpty || changed || !branch.isEmpty }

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
            let waits = one["allow"]?.bool == true
            looks[Data(id.utf8)] = RepositoryLook(
                branch: text("branch"), files: count("files"), staged: count("staged"), added: count("added"),
                removed: count("removed"), complete: one["complete"]?.bool ?? false, ahead: count("ahead"),
                behind: count("behind"), conflicts: count("conflicts"),
                paused: ["merge", "rebase", "cherry-pick", "revert"].contains(paused) ? paused : "",
                pull: one["pull"].flatMap { PullNote($0, of: id) },
                // That its programs wait for a yes is no problem of what is
                // read, and has words of its own.
                problem: waits ? "" : text("problem"), waits: waits)
        }
        return looks
    }
}

/// One repository of a project with several, as a new branch would start in
/// it.
public struct RepositoryBase: Identifiable, Decodable, Sendable, Equatable {
    /// Its id in the project, by which a start names it.
    public let id: ProjectID
    public let name: String
    /// It gets one unless something else is said.
    public let ticked: Bool
    /// Where that starts by itself: at its default branch. nil where no
    /// branch can start there.
    public let from: WorkspaceBase?
    /// What is checked out there where it was asked.
    public let here: WorkspaceBase?
    /// Why no branch can start there.
    public let why: String
    /// The way to it in the new work from where its agent starts, such as
    /// "../server": "." is that folder. "" where the computer does not say.
    public let at: String

    private enum Key: String, CodingKey { case id, name, ticked, from, here, why, at }

    public init(from decoder: any Decoder) throws {
        let told = try decoder.container(keyedBy: Key.self)
        id = try told.decode(ProjectID.self, forKey: .id)
        name = try told.decode(String.self, forKey: .name)
        from = try told.decodeIfPresent(WorkspaceBase.self, forKey: .from)
        here = try told.decodeIfPresent(WorkspaceBase.self, forKey: .here)
        why = String((try told.decodeIfPresent(String.self, forKey: .why) ?? "").prefix(2000))
        let way = (try? told.decodeIfPresent(String.self, forKey: .at)) ?? ""
        at = way.utf8.count <= 4096 && !way.contains(where: \.isNewline) ? way : ""
        guard !name.isEmpty, from != nil && here != nil || !why.isEmpty else { throw BridgeFailure.malformed }
        ticked = try told.decodeIfPresent(Bool.self, forKey: .ticked) == true && from != nil
    }
}

/// Where new branches of a workspace's project can start (`projects bases`).
public struct ProjectBases: ProjectResponse, Equatable {
    let version: Int
    /// Of several repositories those of the first that gets a branch.
    public let bases: [WorkspaceBase]
    /// How many files of its folder are not committed, of several
    /// repositories in all of them; nil where the computer does not tell.
    public let changed: Int?
    private let repositories: [RepositoryBase]?
    private let loose, large: [String]?

    /// Those of a project with several, in its order: each says for itself
    /// where a branch starts.
    public var repos: [RepositoryBase] { repositories ?? [] }
    /// What lies beside them in a folder without Git: what goes along into
    /// the folder of new work, and what is too large for that.
    public var beside: [String] { loose ?? [] }
    public var left: [String] { large ?? [] }

    func validate() throws {
        guard bases.count <= 256, Set(bases.map(\.id)).count == bases.count, repos.count <= 64,
            Set(repos.map(\.id)).count == repos.count
        else { throw BridgeFailure.malformed }
    }
}

/// A new branch in several repositories at once.
public struct BranchInEach: Sendable, Equatable {
    /// Where it starts in one that does not start from its default branch,
    /// by the key of a branch there.
    public struct Start: Sendable, Equatable {
        let id: ProjectID
        let key: Data

        public init(_ id: ProjectID, from base: WorkspaceBase) {
            self.id = id
            key = base.id
        }
    }

    /// Those that get it, which the next one is made in too; nil: those the
    /// computer has it made in by itself.
    let repositories: [ProjectID]?
    let from: [Start]

    public init(in repositories: [ProjectID]?, from: [Start] = []) {
        self.repositories = repositories
        self.from = from
    }

    /// As its computer is told it, by ids that hold on this `connection` alone.
    func words(on connection: UUID) throws -> [String] {
        guard ((repositories ?? []) + from.map(\.id)).allSatisfy({ $0.connection == connection }) else {
            throw WorkspaceIssue.changed
        }
        let each = repositories.map { ["--repositories", $0.map(\.value).joined(separator: ",")] } ?? []
        return each + from.flatMap { ["--from", $0.id.value, $0.key.digits] }
    }
}

/// A repository that joined a piece of work, by its name and its folder there.
public struct JoinedRepository: ProjectResponse, Equatable {
    let version: Int
    public let name, folder: String
    /// What to look at in it, as a file that could not be copied.
    public let warning: String?

    func validate() throws {
        guard !name.isEmpty, folder.hasPrefix("/"), folder.utf8.count <= 4096, !folder.utf8.contains(0) else {
            throw BridgeFailure.malformed
        }
    }
}

/// What goes with one repository of a piece of work that is deleted.
public struct RepositoryLoss: Decodable, Sendable, Equatable {
    public let id: ProjectID
    public let name, branch: String
    public let uncommitted, commits, more: Int
    public let lost: [String]

    var whole: Bool { uncommitted >= 0 && commits >= 0 && more >= 0 && lost.count <= 100 }
}

/// What its computer kept of one: "" for what it did not.
public struct RepositoryKept: Decodable, Sendable, Equatable {
    public let name, stash, branch: String
}
