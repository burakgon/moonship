import Foundation

/// What comes next for a workspace on the computer that has its folder
/// (`projects ship`). Read-only; `refresh` also asks GitHub there.
public struct ShipStatus: ProjectResponse, Equatable {
    public enum Next: String, Sendable { case commit, push, open, view, delete, none }

    public struct PullRequest: Decodable, Sendable, Equatable {
        public enum State: String, Decodable, Sendable { case open, draft, merged, closed }
        public enum Checks: String, Decodable, Sendable { case passing, failing, running, none }
        public let number: Int
        public let title, url: String
        public let state: State
        public let checks: Checks
    }

    /// A changed file, once, as the computer counts it (newer computers).
    public struct File: Decodable, Sendable, Equatable {
        public let path, from, status: String
        public let staged, unstaged: Bool
        public let added, removed: Int?
    }

    /// The branch's own commits since its base, newest first. Their keys
    /// open a review of a commit, `key` of all of them together.
    public struct Commits: Decodable, Sendable, Equatable {
        public struct Commit: Decodable, Sendable, Equatable {
            let key: String
            public let subject: String
            public let time: Int
            public var revision: ReviewRevision? { ReviewRevision(key: key, name: subject) }

            /// One of a `log` answer's commits (0.31).
            public init?(_ value: ChatValue) {
                guard let key = value["key"]?.string, !key.isEmpty, key.count <= 200 else { return nil }
                self.key = key
                subject = String((value["subject"]?.string ?? "").prefix(400))
                time = max(0, value["time"]?.int ?? 0)
            }
        }
        let key: String
        public let list: [Commit]
        public let more: Bool
        public let added, removed: Int
        public var revision: ReviewRevision? { ReviewRevision(key: key, name: "") }

        private enum Key: String, CodingKey { case key, list, more, added, removed }
        public init(from decoder: any Decoder) throws {
            let c = try decoder.container(keyedBy: Key.self)
            key = try c.decode(String.self, forKey: .key)
            list = try c.decode([Commit].self, forKey: .list)
            // A count or a flag: either says that there are others.
            more = (try? c.decode(Bool.self, forKey: .more)) ?? ((try? c.decode(Int.self, forKey: .more)) ?? 0 > 0)
            added = try c.decodeIfPresent(Int.self, forKey: .added) ?? 0
            removed = try c.decodeIfPresent(Int.self, forKey: .removed) ?? 0
        }
    }

    let version: Int
    let workspace: String
    public let changes: [File]?
    public let commits: Commits?
    public let branch, head, base: String
    public let files, added, removed, ahead: Int
    public let linesComplete, published, refresh, checked: Bool
    public let remote, target, repo, reason: String
    public let pr: PullRequest?
    public let next: Next

    /// The base the branch's commits are counted from, as the computer
    /// names it; none where it is the branch itself, or there is none, as
    /// on the main branch of a repository with no remote.
    public var since: String? { base.isEmpty || base == branch ? nil : base }

    /// A Git operation that stopped at a conflict (0.29): what it is, onto
    /// what, the files in conflict and those settled meanwhile.
    public struct Paused: Equatable, Sendable {
        public struct Settled: Equatable, Sendable {
            public let path: String
            /// ours, theirs, deleted or edited.
            public let took: String
            public let kind: String
            public let undo: Bool
        }
        /// merge, rebase, cherry-pick or revert.
        public let operation: String
        public let onto, branch: String
        public let at, of: Int
        public let conflicts, unresolved: [String]
        /// The kind of each file of `conflicts`, by its path.
        public let kinds: [String: String]
        public let settled: [Settled]
    }

    /// The step of 0.29, which also knows pull, update, replace and
    /// continue; "" from a computer of before, whose `next` stands.
    public let step: String
    /// What the step is about, or why there is none.
    public let why: String
    /// Commits on the branch's remote it lacks, and new on its base.
    public let behind, baseNew: Int
    public let baseFrom: String
    public let rewritten: Bool
    public let paused: Paused?
    /// What was kept in Git's stash when the person switched away from this
    /// branch: Restore brings it back.
    public let keptStash: String?
    /// The repository has no remote at all (0.29): no step pushes, and
    /// none counts commits to push.
    public let remoteless: Bool

    private enum Key: String, CodingKey {
        case version, workspace, branch, head, base, files, added, removed, ahead, linesComplete, published, refresh
        case checked, remote, target, repo, reason, pr, next, changes, commits
        case step, why, behind, baseNew, baseFrom, rewritten, paused, kept, remoteless
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) throws -> String { try c.decodeIfPresent(String.self, forKey: key) ?? "" }
        func count(_ key: Key) throws -> Int { try c.decodeIfPresent(Int.self, forKey: key) ?? 0 }
        func flag(_ key: Key) throws -> Bool { try c.decodeIfPresent(Bool.self, forKey: key) ?? false }
        version = try c.decode(Int.self, forKey: .version)
        workspace = try text(.workspace)
        branch = try text(.branch)
        head = try text(.head)
        base = try text(.base)
        files = try count(.files)
        added = try count(.added)
        removed = try count(.removed)
        ahead = try count(.ahead)
        linesComplete = try c.decodeIfPresent(Bool.self, forKey: .linesComplete) ?? true
        published = try flag(.published)
        refresh = try flag(.refresh)
        checked = try flag(.checked)
        remote = try text(.remote)
        target = try text(.target)
        repo = try text(.repo)
        reason = try text(.reason)
        // A pull request in a shape this version doesn't know is no pull request.
        pr = try? c.decodeIfPresent(PullRequest.self, forKey: .pr)
        // A step of a later computer is no step here.
        next = Next(rawValue: try text(.next)) ?? .none
        changes = try? c.decodeIfPresent([File].self, forKey: .changes)
        commits = try? c.decodeIfPresent(Commits.self, forKey: .commits)
        // What 0.29 adds is read as it can be: a member that cannot is none.
        let known = ["commit", "push", "open", "view", "delete", "pull", "update", "replace", "continue", "none"]
        let said = (try? c.decodeIfPresent(String.self, forKey: .step)) ?? nil
        step = said.flatMap { known.contains($0) ? $0 : nil } ?? ""
        why = String(((try? c.decodeIfPresent(String.self, forKey: .why)) ?? nil)?.prefix(2000) ?? "")
        behind = max(0, ((try? c.decodeIfPresent(Int.self, forKey: .behind)) ?? nil) ?? 0)
        baseNew = max(0, ((try? c.decodeIfPresent(Int.self, forKey: .baseNew)) ?? nil) ?? 0)
        baseFrom = ((try? c.decodeIfPresent(String.self, forKey: .baseFrom)) ?? nil) ?? ""
        rewritten = ((try? c.decodeIfPresent(Bool.self, forKey: .rewritten)) ?? nil) ?? false
        paused = ((try? c.decodeIfPresent(PausedWire.self, forKey: .paused)) ?? nil)?.paused
        keptStash = ((try? c.decodeIfPresent(KeptWire.self, forKey: .kept)) ?? nil)?.stash
        // Absent: a remote, or a computer of before it said so.
        remoteless = ((try? c.decodeIfPresent(Bool.self, forKey: .remoteless)) ?? nil) ?? false
    }

    func validate() throws {
        guard files >= 0, added >= 0, removed >= 0, ahead >= 0, branch.utf8.count <= 4096, reason.utf8.count <= 4096
        else { throw BridgeFailure.malformed }
    }
}

/// The reviewed push: one branch, its tip, its destination.
public struct PushPreview: ProjectResponse, Equatable, Identifiable {
    let version: Int
    let key: String
    public var id: String { key }
    public let branch, head, remote, target, destination: String
    public let setUpstream, hooks, signed: Bool

    func validate() throws { try checkKey(key) }
}

/// The pull request form as the computer proposes it.
public struct PullRequestPreview: ProjectResponse, Equatable, Identifiable {
    let version: Int
    let key: String?
    public var id: String { key ?? head }
    public let repo, branch, head, target, base: String
    public let title, body: String
    public let draft: Bool
    /// One is open already: shown instead of the form.
    public let created: Bool?
    public let pr: ShipStatus.PullRequest?

    private enum Key: String, CodingKey {
        case version, key, repo, branch, head, target, base, title, body, draft, created, pr
    }

    public init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        func text(_ key: Key) throws -> String { try c.decodeIfPresent(String.self, forKey: key) ?? "" }
        version = try c.decode(Int.self, forKey: .version)
        key = try c.decodeIfPresent(String.self, forKey: .key)
        repo = try text(.repo)
        branch = try text(.branch)
        head = try text(.head)
        target = try text(.target)
        base = try text(.base)
        title = try text(.title)
        body = try text(.body)
        draft = try c.decodeIfPresent(Bool.self, forKey: .draft) ?? false
        created = try c.decodeIfPresent(Bool.self, forKey: .created)
        pr = try c.decodeIfPresent(ShipStatus.PullRequest.self, forKey: .pr)
    }

    func validate() throws {
        if pr == nil { try checkKey(key ?? "") }
    }
}

public struct PullRequestResult: ProjectResponse, Equatable {
    let version: Int
    public let created: Bool
    public let pr: ShipStatus.PullRequest
    func validate() throws {}
}

/// What a commit would take: what is staged, what is not, and a message the
/// computer proposes ("Choosing the files of a commit").
public struct CommitPreview: ProjectResponse, Equatable, Identifiable {
    let version: Int
    let key: String
    public var id: String { key }
    public let branch, head: String
    public let paths: [String]
    /// Every path with changes that are not staged, new files included.
    /// Missing on a computer from before the choice of files.
    public let unstaged: [String]?
    public let message: String?
    public let hooks, signed: Bool

    func validate() throws {
        try checkKey(key)
        let all = paths + (unstaged ?? [])
        guard all.count <= 100_000, all.allSatisfy({ !$0.isEmpty && !$0.utf8.contains(0) }) else {
            throw BridgeFailure.malformed
        }
    }

    /// Some files are staged and other changes are not.
    var mixed: Bool { !paths.isEmpty && !(unstaged ?? []).isEmpty }

    /// What the form chooses at first: all changed files, or only the staged
    /// ones when some are staged and others are not. A computer from before
    /// the choice of files commits what is staged.
    public var proposed: Set<String> { unstaged == nil || mixed ? Set(paths) : Set(all) }

    /// The files a person can choose among.
    public var choosable: Bool { unstaged != nil }

    /// Which paths to name when committing `chosen`, or nil to commit what is
    /// staged: an untouched choice of the staged files sends none, so that a
    /// partly staged file keeps its parts.
    public func paths(for chosen: Set<String>) -> [String]? {
        guard let unstaged else { return nil }
        if chosen == Set(paths) && (mixed || unstaged.isEmpty) { return nil }
        return all.filter(chosen.contains)
    }

    /// Every file of the preview, staged first, each once.
    public var all: [String] {
        let staged = Set(paths)
        return paths + (unstaged ?? []).filter { !staged.contains($0) }
    }
}

public struct ShipMessage: ProjectResponse, Equatable {
    let version: Int
    public let message: String
    func validate() throws {}
}

private func checkKey(_ key: String) throws {
    guard key.utf8.count == 64, key.allSatisfy({ $0.isHexDigit && !$0.isUppercase }) else {
        throw BridgeFailure.malformed
    }
}

extension Bridge {
    public func ship(_ id: ProjectID, refresh: Bool = false) async throws -> ShipStatus {
        try await project("ship", id, args: refresh ? ["--refresh"] : [])
    }

    public func previewPush(_ id: ProjectID) async throws -> PushPreview {
        try await project("push", id)
    }

    public func push(_ id: ProjectID, _ preview: PushPreview) async throws -> ShipMessage {
        try await project("push", id, args: [preview.key])
    }

    public func previewPullRequest(_ id: ProjectID) async throws -> PullRequestPreview {
        try await project("pr", id)
    }

    public func openPullRequest(
        _ id: ProjectID, _ preview: PullRequestPreview, title: String, body: String, draft: Bool
    ) async throws -> PullRequestResult {
        guard let key = preview.key else { throw BridgeFailure.malformed }
        return try await project("pr", id, args: [key, draft ? "draft" : "ready", title, body])
    }

    public func previewCommit(_ id: ProjectID) async throws -> CommitPreview {
        try await project("commit", id)
    }

    /// `paths` nil commits what is staged; else exactly these files as they
    /// are on disk, each one named in the preview.
    public func commit(_ id: ProjectID, _ preview: CommitPreview, message: String, paths: [String]?) async throws
        -> ShipMessage
    {
        let named = paths.map { ["--"] + $0 } ?? []
        if let paths { guard Set(paths).isSubset(of: Set(preview.all)) else { throw BridgeFailure.malformed } }
        return try await project("commit", id, args: [preview.key, message] + named)
    }
}

/// The paused operation as the computer writes it; read member by member.
private struct PausedWire: Decodable {
    let paused: ShipStatus.Paused?

    private struct Settled: Decodable {
        let path: String
        let took, kind: String?
        let undo: Bool?
    }
    private enum Key: String, CodingKey { case operation, onto, branch, at, of, conflicts, unresolved, kinds, settled }

    init(from decoder: any Decoder) throws {
        let c = try decoder.container(keyedBy: Key.self)
        guard let operation = try? c.decode(String.self, forKey: .operation),
            ["merge", "rebase", "cherry-pick", "revert"].contains(operation)
        else {
            paused = nil
            return
        }
        func text(_ key: Key) -> String { ((try? c.decodeIfPresent(String.self, forKey: key)) ?? nil) ?? "" }
        func paths(_ key: Key) -> [String] {
            Array((((try? c.decodeIfPresent(Lossy<String>.self, forKey: key)) ?? nil)?.items ?? []).prefix(2000))
        }
        let conflicts = paths(.conflicts)
        let kinds = ((try? c.decodeIfPresent(Lossy<String>.self, forKey: .kinds)) ?? nil)?.items ?? []
        var byPath = [String: String]()
        for (path, kind) in zip(conflicts, kinds) { byPath[path] = kind }
        let settled = (((try? c.decodeIfPresent(Lossy<Settled>.self, forKey: .settled)) ?? nil)?.items ?? []).prefix(2000)
        paused = ShipStatus.Paused(
            operation: operation, onto: text(.onto), branch: text(.branch),
            at: max(0, ((try? c.decodeIfPresent(Int.self, forKey: .at)) ?? nil) ?? 0),
            of: max(0, ((try? c.decodeIfPresent(Int.self, forKey: .of)) ?? nil) ?? 0),
            conflicts: conflicts, unresolved: paths(.unresolved), kinds: byPath,
            settled: settled.map {
                ShipStatus.Paused.Settled(path: $0.path, took: $0.took ?? "edited", kind: $0.kind ?? "", undo: $0.undo ?? false)
            })
    }
}

private struct KeptWire: Decodable {
    let stash: String
}
