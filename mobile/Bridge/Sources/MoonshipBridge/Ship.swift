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

    private enum Key: String, CodingKey {
        case version, workspace, branch, head, base, files, added, removed, ahead, linesComplete, published, refresh
        case checked, remote, target, repo, reason, pr, next, changes, commits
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
