import Foundation

/// These codes are part of the desktop project file protocol.
public enum ProjectFileIssue: UInt32, Error, Sendable {
    case changed, unsupported, large, projectSize, access, conflict, unknown, busy, offline, update, protected, mixed
}

public struct ProjectFiles: Sendable {
    public let root: String
    public let git: Bool
    public let paths: [String]
    public let key: Data
    let call: ProjectFileRequest

    // A Linux checkout may contain canonically equivalent names. Use the
    // byte order sent by the host for lookup and for all path identities.
    public func contains(_ path: String) -> Bool {
        var low = 0
        var high = paths.count
        while low < high {
            let mid = (low + high) / 2
            if paths[mid].utf8.lexicographicallyPrecedes(path.utf8) {
                low = mid + 1
            } else {
                high = mid
            }
        }
        return low < paths.count && paths[low].utf8.elementsEqual(path.utf8)
    }

    public func matches(_ greeting: Greeting?, terminal: TerminalID, folder: String) -> Bool {
        call.greeting == greeting && call.terminal == terminal && call.folder == GitReview.hash(Data(folder.utf8))
    }

    /// The same of what was asked for by the id of a workspace or of one of
    /// its repositories.
    public func matches(_ greeting: Greeting?, of id: ProjectID) -> Bool {
        call.greeting == greeting && call.terminal == 0 && call.folder == (try? id.bytes)
    }
}

public struct ProjectDocument: Sendable {
    public let path: String
    public let text: String
    public let revision: Data
    public let editable: Bool
    public let crlf: Bool
    public let key: Data
    let call: ProjectFileRequest

    public func matches(_ greeting: Greeting?, terminal: TerminalID, folder: String) -> Bool {
        call.greeting == greeting && call.terminal == terminal && call.folder == GitReview.hash(Data(folder.utf8))
    }

    /// The same of what was asked for by the id of a workspace or of one of
    /// its repositories.
    public func matches(_ greeting: Greeting?, of id: ProjectID) -> Bool {
        call.greeting == greeting && call.terminal == 0 && call.folder == (try? id.bytes)
    }

    public static let limit = 512 << 10
    public static func validate(_ text: String) throws {
        guard text.utf8.count <= limit else { throw ProjectFileIssue.large }
        guard !text.unicodeScalars.contains(where: { control($0) && $0 != "\t" && $0 != "\n" }) else {
            throw ProjectFileIssue.unsupported
        }
    }
}

private func control(_ scalar: Unicode.Scalar) -> Bool {
    scalar.value < 32 || (127...159).contains(scalar.value)
}

public struct ProjectFileRequest: Sendable {
    let terminal: TerminalID
    let folder: Data
    let greeting: Greeting
    var source: (key: Data, path: String)?
    var update: (revision: Data, text: String)?

    init(_ terminal: TerminalID, folder: String, greeting: Greeting) throws {
        guard terminal > 0, folder.utf8.first == 47, !folder.utf8.contains(0) else { throw BridgeFailure.malformed }
        self.terminal = terminal
        self.folder = GitReview.hash(Data(folder.utf8))
        self.greeting = greeting
    }

    /// The files of a workspace, or of one of its repositories, by its id:
    /// the call names Terminal 0, and no Terminal has to stand there.
    init(_ id: ProjectID, greeting: Greeting) throws {
        terminal = 0
        folder = try id.bytes
        self.greeting = greeting
    }

    private static let hidden: Set<String> = [
        ".github", ".gitignore", ".gitattributes", ".editorconfig", ".gitmodules", ".env.example",
    ]

    private static func safe(_ path: String) -> Bool {
        guard !path.isEmpty, path.utf8.count <= 4096 else { return false }
        for scalar in path.unicodeScalars {
            if control(scalar) || (0x202a...0x202e).contains(scalar.value)
                || (0x2066...0x2069).contains(scalar.value)
            {
                return false
            }
        }
        for part in path.utf8.split(separator: 47, omittingEmptySubsequences: false) {
            guard !part.isEmpty else { return false }
            if part.first == 46 && !hidden.contains(String(decoding: part, as: UTF8.self)) { return false }
        }
        return true
    }

    func encode(into w: inout Writer) throws {
        w.tag(47, terminal)
        w.blob(folder)
        w.u32(update != nil ? 2 : source != nil ? 1 : 0)
        if let source {
            guard source.key.count == 32, Self.safe(source.path) else { throw BridgeFailure.malformed }
            w.blob(source.key)
            w.string(source.path)
        }
        if let update {
            guard source != nil, update.revision.count == 32 else { throw BridgeFailure.malformed }
            try ProjectDocument.validate(update.text)
            w.blob(update.revision)
            w.string(update.text)
        }
    }

    private func response(_ bytes: Data, expecting expected: UInt8) throws -> Reader {
        var r = Reader(bytes)
        let tag = try r.u8()
        if tag == 0, let issue = ProjectFileIssue(rawValue: try r.u32()), r.available == 0 { throw issue }
        guard tag == expected else { throw BridgeFailure.malformed }
        return r
    }

    @concurrent func list(_ bytes: Data) async throws -> ProjectFiles {
        guard source == nil, update == nil else { throw BridgeFailure.malformed }
        var r = try response(bytes, expecting: 1)
        let root = try r.string()
        let key = try r.blob()
        let git = try r.u32()
        guard root.utf8.first == 47, root.utf8.count <= 4096, !root.unicodeScalars.contains(where: control),
            git <= 1, key.count == 32
        else { throw BridgeFailure.malformed }
        let n = try r.count(limit: 100_000, stride: 4)
        var paths: [String] = []
        paths.reserveCapacity(n)
        var total = 0
        for i in 0..<n {
            if i % 512 == 0 { try Task.checkCancellation() }
            let path = try r.string()
            total += path.utf8.count + 1
            guard total <= 8 << 20, Self.safe(path),
                git == 1 || (path.utf8.first != 46 && !path.utf8.contains(47)),
                paths.last?.utf8.lexicographicallyPrecedes(path.utf8) != false
            else { throw BridgeFailure.malformed }
            paths.append(path)
        }
        guard r.available == 0 else { throw BridgeFailure.malformed }
        return ProjectFiles(root: root, git: git == 1, paths: paths, key: key, call: self)
    }

    @concurrent func document(_ bytes: Data) async throws -> ProjectDocument {
        guard let source else { throw BridgeFailure.malformed }
        var r = try response(bytes, expecting: 2)
        let path = try r.string()
        let revision = try r.blob()
        let flags = try r.u32()
        let text = try r.string()
        guard path.utf8.elementsEqual(source.path.utf8), revision.count == 32, flags <= 3,
            r.available == 0, (try? ProjectDocument.validate(text)) != nil,
            update?.text.utf8.elementsEqual(text.utf8) != false
        else { throw BridgeFailure.malformed }
        // An open draft retains neither an entire checkout index nor the
        // previous upload. A future check is always a fresh read.
        var read = self
        read.update = nil
        return ProjectDocument(
            path: path, text: text, revision: revision, editable: flags & 1 != 0,
            crlf: flags & 2 != 0, key: source.key, call: read)
    }
}

extension Bridge {
    private func sendFile(_ call: ProjectFileRequest) async throws -> Data {
        guard greeting == call.greeting else { throw ProjectFileIssue.changed }
        do {
            guard case .document(let bytes) = try await request(.document(call)) else { throw BridgeFailure.malformed }
            return bytes
        } catch BridgeFailure.ended where call.update == nil {
            throw ProjectFileIssue.update
        }
    }

    public func projectFiles(terminal: TerminalID, in folder: String) async throws -> ProjectFiles {
        guard let greeting else { throw ProjectFileIssue.offline }
        let call = try ProjectFileRequest(terminal, folder: folder, greeting: greeting)
        return try await call.list(sendFile(call))
    }

    /// The files of a workspace, or of one of its repositories, by its id.
    public func projectFiles(of id: ProjectID) async throws -> ProjectFiles {
        guard let greeting else { throw ProjectFileIssue.offline }
        guard id.connection == projectConnection else { throw ProjectFileIssue.changed }
        let call = try ProjectFileRequest(id, greeting: greeting)
        return try await call.list(sendFile(call))
    }

    public func openFile(_ path: String, in files: ProjectFiles) async throws -> ProjectDocument {
        guard files.contains(path) else { throw ProjectFileIssue.changed }
        var call = files.call
        call.source = (files.key, path)
        return try await call.document(sendFile(call))
    }

    public func checkFile(_ file: ProjectDocument) async throws -> ProjectDocument {
        try await file.call.document(sendFile(file.call))
    }

    public func saveFile(_ file: ProjectDocument, text: String) async throws -> ProjectDocument {
        guard file.editable else { throw ProjectFileIssue.protected }
        try ProjectDocument.validate(text)
        var call = file.call
        call.update = (file.revision, text)
        do {
            return try await call.document(sendFile(call))
        } catch let issue as ProjectFileIssue {
            throw issue
        } catch {
            // A broken connection or malformed reply may follow a successful
            // write. Never silently retry it. Check the disk version first.
            throw ProjectFileIssue.unknown
        }
    }
}
