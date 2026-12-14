import Foundation

public struct Change: Identifiable, Sendable, Hashable {
    public var id: String { selector?.base64EncodedString() ?? path }
    var selector: Data?
    public let path, status: String
    public let from: String?
    public var staged: Bool { status.first != " " && !untracked }
    public var modified: Bool { status.last != " " }
    public var untracked: Bool { status == "??" }
}

public struct Repository: Sendable {
    public let root, branch: String
    public let changes: [Change]
    var review: GitReview?
    public var usesBridge: Bool { review != nil }
    public var readOnly: Bool { review.map { $0.source != .working } ?? false }

    static func parse(_ data: Data, root: String) throws -> Self {
        var pieces = data.split(separator: 0).makeIterator()
        var files: [Change] = []
        var branch = ""
        var seen = Set<String>()
        while let row = pieces.next() {
            guard row.count >= 3, let prefix = String(data: row.prefix(2), encoding: .utf8),
                let path = String(data: row.dropFirst(3), encoding: .utf8)
            else { throw BridgeFailure.malformed }
            if prefix == "##" {
                branch = path
                continue
            }
            func valid(_ path: String) -> Bool {
                !path.isEmpty && !path.hasPrefix("/") && !path.split(separator: "/").contains("..")
            }
            var from: String?
            if prefix.contains("R") || prefix.contains("C") {
                guard let previous = pieces.next(), let source = String(data: previous, encoding: .utf8),
                    valid(source)
                else { throw BridgeFailure.malformed }
                from = source
            }
            guard seen.insert(path).inserted, valid(path) else { throw BridgeFailure.malformed }
            files.append(Change(path: path, status: prefix, from: from))
        }
        return Self(root: root, branch: branch, changes: files)
    }

    static func newFilePatch(_ bytes: Data) throws -> String {
        guard !bytes.contains(0), String(data: bytes, encoding: .utf8) != nil else {
            throw BridgeFailure.remote(String(localized: "Binary file"))
        }
        // Preserve CRLF, interior blank lines and a missing final newline.
        // A terminating LF never introduces an extra added line.
        var output = Data(capacity: bytes.count)
        var start = true
        for byte in bytes {
            if start { output.append(43) }
            output.append(byte)
            start = byte == 10
        }
        return String(decoding: output, as: UTF8.self)
    }

    static func git(_ path: String) -> String {
        "git --no-pager --no-optional-locks --literal-pathspecs -c core.fsmonitor=false -C " + Shell.quote(path)
    }
}

extension SSHSession {
    public func repository(in folder: String) async throws -> Repository {
        let folder = folder.isEmpty ? "." : folder
        let top = try await run(Repository.git(folder) + " rev-parse --show-toplevel")
        guard var root = String(data: top, encoding: .utf8), root.hasPrefix("/") else { throw BridgeFailure.malformed }
        if root.hasSuffix("\n") { root.removeLast() }
        let status = try await run(Repository.git(root) + " status --porcelain=v1 -bz --untracked-files=all")
        return try Repository.parse(status, root: root)
    }

    public func patch(_ file: Change, in repo: Repository, staged: Bool) async throws -> String {
        if file.untracked {
            let data = try await download(repo.root + "/" + file.path, limit: 2 << 20)
            return try Repository.newFilePatch(data)
        }
        let options = staged ? " --cached" : ""
        let paths = ([file.path] + [file.from].compactMap { $0 }).map(Shell.quote).joined(separator: " ")
        let bytes = try await run(
            Repository.git(repo.root) + " diff --no-color --no-textconv --no-ext-diff" + options + " -- " + paths,
            limit: 2 << 20)
        guard let text = String(data: bytes, encoding: .utf8) else {
            throw BridgeFailure.remote(String(localized: "Binary file"))
        }
        return text
    }

    public func setStaged(_ value: Bool, file: Change, in repo: Repository) async throws {
        let paths = ([file.path] + [file.from].compactMap { $0 }).map(Shell.quote).joined(separator: " ")
        let command = value ? " add -- " : " reset -q -- "
        _ = try await run(Repository.git(repo.root) + command + paths)
    }
}
