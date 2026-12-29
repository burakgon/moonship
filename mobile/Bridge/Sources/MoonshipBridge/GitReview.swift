import CryptoKit
import Foundation

public struct ReviewRevision: Sendable, Identifiable, Hashable, Codable {
    /// What a turn of a chat found and what it left, as its checkpoints kept
    /// them: Git's ids of the two trees.
    public struct Trees: Sendable, Hashable, Codable {
        public let began, ended: Data
    }

    public let id: Data
    public let name: String
    public let detail: String
    public let short: String
    public let isBranch: Bool
    /// It is no commit but one turn of a chat.
    public let trees: Trees?

    public init(id: Data, name: String, detail: String, short: String, isBranch: Bool, trees: Trees? = nil) {
        self.id = id
        self.name = name
        self.detail = detail
        self.short = short
        self.isBranch = isBranch
        self.trees = trees
    }

    /// A revision a computer named by its key in 64 hex digits.
    init?(key: String, name: String) {
        guard key.utf8.count == 64, let id = Self.bytes(key) else { return nil }
        self.init(id: id, name: name, detail: "", short: "", isBranch: false)
    }

    /// What one turn of a chat changed, between two trees as Git writes their
    /// ids: nothing where they are not such. It goes by an id of its own, so
    /// that the notes on a turn's files stay with that turn.
    public init?(began: String, ended: String, name: String) {
        guard [40, 64].contains(began.utf8.count), began.utf8.count == ended.utf8.count, let from = Self.bytes(began),
            let to = Self.bytes(ended)
        else { return nil }
        self.init(
            id: GitReview.hash(Data("turn \(began) \(ended)".utf8)), name: name, detail: "", short: "", isBranch: false,
            trees: Trees(began: from, ended: to))
    }

    private static func bytes(_ digits: String) -> Data? {
        let signs = Array(digits.utf8)
        guard signs.count.isMultiple(of: 2) else { return nil }
        var bytes = Data(capacity: signs.count / 2)
        for at in stride(from: 0, to: signs.count, by: 2) {
            let pair = signs[at..<at + 2].map { Character(Unicode.Scalar($0)).hexDigitValue }
            guard let high = pair[0], let low = pair[1] else { return nil }
            bytes.append(UInt8(high << 4 | low))
        }
        return bytes
    }
}

public struct ReviewHistory: Sendable {
    public let branches: [ReviewRevision]
    public let commits: [ReviewRevision]
}

/// A repository is tied to one terminal and one incarnation of the
/// computer's Keeper. Only the host resolves file paths or runs Git.
public struct GitReview: Sendable {
    let greeting: Greeting
    let terminal: TerminalID
    let folder: Data
    enum Source: Sendable, Equatable {
        case working
        case history
        case revision(Data)
        /// One turn of a chat. A computer before 0.29 takes no such call.
        case turn(ReviewRevision.Trees)

        init(_ revision: ReviewRevision) { self = revision.trees.map(Source.turn) ?? .revision(revision.id) }
    }
    var source = Source.working
    var selection: Data?
    var digest: Data?
    /// The chosen file's picture is asked for, as it is after the change or was before it.
    var picture: Bool?

    init(_ terminal: TerminalID, folder: String, greeting: Greeting) throws {
        guard folder.hasPrefix("/"), !folder.utf8.contains(0) else { throw BridgeFailure.malformed }
        self.greeting = greeting
        self.terminal = terminal
        self.folder = Self.hash(Data(folder.utf8))
    }

    /// Of a workspace, or of one of its repositories, by its id: the call
    /// names Terminal 0 and the id's own bytes in the place of the folder.
    /// The computer finds the folder, and no Terminal has to stand in it. It
    /// tells each file once, against the last commit, whatever is staged.
    init(_ id: ProjectID, greeting: Greeting) throws {
        self.greeting = greeting
        terminal = 0
        folder = try id.bytes
    }

    func encode(into w: inout Writer) {
        w.tag(45, terminal)
        w.blob(folder)
        switch source {
        case .working: break
        case .history:
            w.blob(Data([1]))
            return
        case .revision(let id):
            w.blob(Data([2]))
            w.blob(id)
        case .turn(let trees):
            w.blob(Data([3]))
            w.blob(trees.began)
            w.blob(trees.ended)
        }
        if let selection { w.blob(selection) }
        if let picture {
            w.blob(Data([UInt8(ascii: "P"), picture ? 1 : 0]))
        } else if source == .working, let digest {
            w.blob(digest)
        }
    }

    /// The most that a picture's side can have, as the computer sends it.
    static let largest = 4 << 20

    static func hash(_ bytes: Data) -> Data { Data(SHA256.hash(data: bytes)) }

    // Each file is a row in one section. A rename in the index can
    // have an independent edit with a different source in the worktree.
    static func row(_ r: inout Reader, root: String, branch: String) throws -> Change {
        func valid(_ path: String) -> Bool {
            path.utf8.count <= 4096 && !path.utf8.contains(0)
                && path.split(separator: "/", omittingEmptySubsequences: false).allSatisfy {
                    !$0.isEmpty && $0 != ".." && $0 != "."
                }
        }
        let path = try r.string()
        let source = try r.string()
        let index = try r.u32()
        let status = try r.u32()
        guard valid(path), source.isEmpty || valid(source), index <= 1,
            let scalar = Unicode.Scalar(status), "?MADRCUT".unicodeScalars.contains(scalar),
            index == 0 || scalar != "?"
        else { throw BridgeFailure.malformed }
        let code = String(scalar)
        let staged = index == 1
        var w = Writer()
        w.tag(1)
        w.string(root)
        w.string(branch)
        w.string(path)
        w.string(source)
        w.u32(index)
        w.u32(status)
        let key = hash(Data(little: UInt32(w.data.count)) + w.data)
        let pair = code == "?" ? "??" : (staged ? code + " " : " " + code)
        return Change(selector: key, path: path, status: pair, from: source.isEmpty ? nil : source)
    }

    func response(_ bytes: Data, _ expected: UInt8) throws -> Reader {
        var r = Reader(bytes)
        switch try r.u8() {
        case 0:
            let reason = try r.string()
            guard r.available == 0 else { throw BridgeFailure.malformed }
            switch reason {
            case "The branch or commit moved. Open History and choose it again.":
                throw BridgeFailure.remote(String(localized: "The branch or commit moved. Choose it again in History."))
            case "These branches have no shared history. Choose another base.":
                throw BridgeFailure.remote(
                    String(localized: "These branches have no shared history. Choose another branch."))
            case "No commits yet. Make the first commit to see history.":
                throw BridgeFailure.remote(String(localized: "No commits yet. Make the first commit to see history."))
            case "The change has moved on. Refresh to review it again.":
                throw BridgeFailure.remote(String(localized: "The file changed. Review the latest version first."))
            case "No Git repository in this terminal’s folder.":
                throw BridgeFailure.remote(String(localized: "No Git repository in this Terminal’s folder."))
            case "This patch is too large to preview.": throw NoLines.tooLarge
            case "Use Git to review this file type.", "This file has no lines to show.": throw NoLines.notText
            case "This picture is too large to show here.":
                throw BridgeFailure.remote(String(localized: "This picture is too large to show here."))
            case "This workspace or its folder is gone. Refresh Changes.":
                throw BridgeFailure.remote(String(localized: "Its folder is not there."))
            case "Resolve the merge conflict before staging this file.":
                throw BridgeFailure.remote(String(localized: "Resolve the merge conflict before staging this file."))
            case "Terminal folder changed. Reopen Changes from the terminal.":
                throw BridgeFailure.remote(
                    String(localized: "Terminal folder changed. Reopen Changes from the Terminal."))
            default:
                throw BridgeFailure.remote(String(localized: "Check Git and folder access, then refresh Changes."))
            }
        case expected: return r
        default: throw BridgeFailure.malformed
        }
    }

    @concurrent func catalog(_ bytes: Data) async throws -> ReviewHistory {
        var r = try response(bytes, 4)
        var keys = Set<Data>()
        func read(_ branch: Bool, limit: Int) throws -> [ReviewRevision] {
            let count = try r.count(limit: limit, stride: 48)
            var rows = [ReviewRevision]()
            for _ in 0..<count {
                let id = try r.blob()
                let name = try r.string()
                let detail = try r.string()
                let short = try r.string()
                guard id.count == 32, keys.insert(id).inserted, name.utf8.count <= 2048,
                    detail.utf8.count <= 1280, short.utf8.count == 9, short.allSatisfy(\.isHexDigit)
                else { throw BridgeFailure.malformed }
                rows.append(ReviewRevision(id: id, name: name, detail: detail, short: short, isBranch: branch))
            }
            return rows
        }
        let value = try ReviewHistory(branches: read(true, limit: 200), commits: read(false, limit: 100))
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return value
    }

    @concurrent func list(_ bytes: Data) async throws -> Repository {
        var r = try response(bytes, 1)
        let root = try r.string()
        let branch = try r.string()
        guard root.hasPrefix("/"), !root.utf8.contains(0), root.utf8.count <= 65536, branch.utf8.count <= 8192 else {
            throw BridgeFailure.malformed
        }
        let n = try r.count(limit: 10000, stride: 17)
        var changes = [Change]()
        var keys = Set<Data>()
        for _ in 0..<n {
            try Task.checkCancellation()
            let file = try Self.row(&r, root: root, branch: branch)
            guard let key = file.selector, keys.insert(key).inserted else { throw BridgeFailure.malformed }
            changes.append(file)
        }
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return Repository(root: root, branch: branch, changes: changes, review: self)
    }

    @concurrent func preview(_ bytes: Data, in repo: Repository, file: Change) async throws -> ReviewedChange {
        var r = try response(bytes, 2)
        let echoed = try Self.row(&r, root: repo.root, branch: repo.branch)
        let text = try r.string()
        let hash = try r.blob()
        guard r.available == 0, echoed == file, echoed.selector == selection, text.hasPrefix("diff --git "),
            text.utf8.count <= 2 << 20, hash.count == 32,
            hash == Self.hash(Data(repo.root.utf8) + Data([0, file.staged ? 1 : 0]) + Data(text.utf8))
        else { throw BridgeFailure.malformed }
        var approval = self
        if source == .working { approval.digest = hash }
        return ReviewedChange(text: text, approval: approval)
    }
}

public struct ReviewedChange: Sendable {
    public let text: String
    fileprivate let approval: GitReview
}

extension Bridge {
    private func sendReview(_ call: GitReview) async throws -> Data {
        guard greeting == call.greeting else { throw BridgeFailure.changedKeeper }
        do {
            guard case .review(let bytes) = try await request(.review(call)) else { throw BridgeFailure.malformed }
            return bytes
        } catch {
            // Never resubmit a mutation, even if only its reply was lost.
            if call.digest != nil {
                throw BridgeFailure.remote(String(localized: "Update not confirmed. Refresh before trying again."))
            }
            if case BridgeFailure.ended = error {
                if call.picture != nil {
                    throw BridgeFailure.remote(String(localized: "Update Moonship on the computer to see pictures here."))
                }
                if call.source != .working {
                    throw BridgeFailure.remote(String(localized: "Update Moonship on the computer to compare changes."))
                }
                throw BridgeFailure.remote(
                    String(localized: "Update Moonship on the computer to review changes."))
            }
            throw error
        }
    }

    public func repository(terminal: TerminalID, in folder: String) async throws -> Repository {
        guard let greeting else { throw BridgeFailure.disconnected }
        let call = try GitReview(terminal, folder: folder, greeting: greeting)
        return try await call.list(sendReview(call))
    }

    /// The changes of a workspace, or of one of its repositories, by its id.
    public func repository(of id: ProjectID) async throws -> Repository {
        let call = try review(of: id)
        return try await call.list(sendReview(call))
    }

    private func review(of id: ProjectID) throws -> GitReview {
        guard let greeting else { throw BridgeFailure.disconnected }
        guard id.connection == projectConnection else { throw WorkspaceIssue.changed }
        return try GitReview(id, greeting: greeting)
    }

    public func history(terminal: TerminalID, in folder: String) async throws -> ReviewHistory {
        guard let greeting else { throw BridgeFailure.disconnected }
        var call = try GitReview(terminal, folder: folder, greeting: greeting)
        call.source = .history
        return try await call.catalog(sendReview(call))
    }

    public func compare(_ revision: ReviewRevision, terminal: TerminalID, in folder: String) async throws -> Repository
    {
        guard let greeting else { throw BridgeFailure.disconnected }
        var call = try GitReview(terminal, folder: folder, greeting: greeting)
        call.source = .init(revision)
        return try await call.list(sendReview(call))
    }

    /// The same in a repository by its id.
    public func compare(_ revision: ReviewRevision, of id: ProjectID) async throws -> Repository {
        var call = try review(of: id)
        call.source = .init(revision)
        return try await call.list(sendReview(call))
    }

    public func preview(_ file: Change, in repo: Repository) async throws -> ReviewedChange {
        guard var call = repo.review, let key = file.selector, repo.changes.contains(file) else {
            throw BridgeFailure.malformed
        }
        call.selection = key
        return try await call.preview(sendReview(call), in: repo, file: file)
    }

    /// A picture that changed: as it is now, or was before that. nil where that side has none.
    /// A computer of before 0.54 tells it of a saved workspace's file only, one of before 0.31 of none.
    public func picture(_ file: Change, after: Bool, in repo: Repository) async throws -> Data? {
        guard var call = repo.review, let key = file.selector, repo.changes.contains(file) else {
            throw BridgeFailure.malformed
        }
        (call.selection, call.digest, call.picture) = (key, nil, after)
        var r = try call.response(try await sendReview(call), 5)
        let bytes = try r.blob()
        guard r.available == 0, bytes.count <= GitReview.largest else { throw BridgeFailure.malformed }
        return bytes.isEmpty ? nil : bytes
    }

    public func apply(_ review: ReviewedChange) async throws {
        let call = review.approval
        guard call.source == .working, call.digest != nil, call.selection != nil else {
            throw BridgeFailure.malformed
        }
        let r = try await call.response(sendReview(call), 3)
        guard r.available == 0 else { throw BridgeFailure.malformed }
    }
}
