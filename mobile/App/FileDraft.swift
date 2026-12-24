import CryptoKit
import Foundation
import MoonshipBridge

/// A file that holds something else than text this app can write back.
struct NotText: LocalizedError {
    var errorDescription: String? { String(localized: "Choose a UTF-8 text file.") }
}

struct SourceText: Sendable {
    let content: String
    let lineEnding: String
    let bom: Bool

    init(bytes: Data) throws {
        guard bytes.count <= RemoteRevision.limit else { throw FileEditIssue.tooLarge }
        bom = bytes.starts(with: [0xef, 0xbb, 0xbf])
        guard !bytes.contains(0), let value = String(data: bytes.dropFirst(bom ? 3 : 0), encoding: .utf8) else {
            throw NotText()
        }
        let rest = value.replacingOccurrences(of: "\r\n", with: "")
        if !rest.contains("\n"), !rest.contains("\r"), rest.utf8.count != value.utf8.count {
            lineEnding = "\r\n"
            content = value.replacingOccurrences(of: "\r\n", with: "\n")
        } else if value.contains("\r"), !value.utf8.contains(10) {
            lineEnding = "\r"
            content = value.replacingOccurrences(of: "\r", with: "\n")
        } else {
            lineEnding = "\n"
            content = value
        }
    }

    func bytes(_ text: String) throws -> Data {
        guard !text.utf8.contains(0) else {
            throw BridgeFailure.remote(String(localized: "Remove null characters before saving."))
        }
        guard text.utf8.count <= RemoteRevision.limit else { throw FileEditIssue.tooLarge }
        let value =
            lineEnding == "\n"
            ? text : text.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\n", with: lineEnding)
        var bytes = bom ? Data([0xef, 0xbb, 0xbf]) : Data()
        bytes.append(contentsOf: value.utf8)
        guard bytes.count <= RemoteRevision.limit else { throw FileEditIssue.tooLarge }
        return bytes
    }
}

enum FileName {
    /// Whether a computer takes it as a file's or a folder's name.
    static func valid(_ name: String) -> Bool {
        !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && name != "." && name != ".."
            && name.utf8.count < 240 && !name.contains("/")
            && !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }

    /// The name a copy is offered under: "notes-copy.md".
    static func copy(of name: String) -> String {
        let name = name as NSString
        let suffix = name.pathExtension
        return name.deletingPathExtension + "-copy" + (suffix.isEmpty ? "" : "." + suffix)
    }

    /// The name with a place for a line to end after a dot, a dash or a low
    /// line within it, and before a capital that begins a word.
    static func parts(_ name: String) -> String {
        let signs = ".-_+"
        var parts = ""
        for next in name {
            if let last = parts.last {
                // The dot of a hidden file belongs to its first word.
                let ends = signs.contains(last) && !signs.contains(next) && parts.count > 1
                if ends || last.isLowercase && next.isUppercase { parts.append("\u{200B}") }
            }
            parts.append(next)
        }
        return parts
    }
}

/// A text file as it was last read on its computer, and the way it was
/// read, which is the way it is written back.
struct SourceFile: Sendable {
    /// From the project's folder, or the whole path of a file outside one.
    let path: String
    let text: String
    /// Another one after every write on the computer. Empty while the file
    /// is not there yet.
    let revision: Data
    let editable: Bool
    /// The project's as it is checked out; empty outside one.
    let key: Data
    let hand: Hand

    enum Hand: Sendable {
        /// Through Moonship there, on the branch it was read on.
        case project(ProjectDocument, branch: Data?)
        /// Over the file channel.
        case remote(RemoteRevision, SourceText)
        /// Read before the app was last closed: to be read again first.
        case kept
        /// Not on the computer yet.
        case none
    }

    init(path: String, text: String, revision: Data, editable: Bool = true, key: Data = Data(), hand: Hand) {
        self.path = path
        self.text = text
        self.revision = revision
        self.editable = editable
        self.key = key
        self.hand = hand
    }

    init(_ document: ProjectDocument, branch: Data?) {
        self.init(
            path: document.path, text: document.text, revision: document.revision, editable: document.editable,
            key: document.key, hand: .project(document, branch: branch))
    }

    init(_ remote: RemoteRevision, named path: String) throws {
        let source = try SourceText(bytes: remote.bytes)
        self.init(
            path: path, text: source.content, revision: Data(SHA256.hash(data: remote.bytes)),
            hand: .remote(remote, source))
    }

    /// One that is still to be written there.
    static func new(_ path: String) -> SourceFile { SourceFile(path: path, text: "", revision: Data(), hand: .none) }

    var isNew: Bool { revision.isEmpty }

    /// A Linux folder can hold names, and a file lines, that only differ in
    /// how their accents are written: compare what is stored.
    static func same(_ a: String, _ b: String) -> Bool {
        a.utf8.count == b.utf8.count && a.utf8.elementsEqual(b.utf8)
    }
}

/// The computer holds the file no more, deleted there or moved, or never did.
struct SourceGone: LocalizedError {
    var errorDescription: String? { String(localized: "There is no such file on the computer.") }
}

/// Where a draft's file is read and written.
@MainActor protocol SourceDesk {
    /// Whether the computer can be asked now.
    var open: Bool { get }
    /// Whether the way the file was read still leads to it.
    func holds(_ file: SourceFile) -> Bool
    /// The file as it is there now.
    func read(_ draft: ProjectDraft) async throws -> SourceFile
    /// Writes over exactly what was read, `ProjectFileIssue.conflict` where
    /// that is no longer there, and `.unknown` where no answer came.
    func write(_ text: String, over file: SourceFile, of draft: ProjectDraft) async throws -> SourceFile
}

/// A Terminal's computer: its project's files go through Moonship there,
/// every other over the file channel, and so does all once the Terminal is
/// closed.
@MainActor struct TerminalDesk: SourceDesk {
    let host: Computer
    let terminal: Terminal

    var open: Bool { host.canInteract }

    func holds(_ file: SourceFile) -> Bool {
        switch file.hand {
        case .project(let document, let branch):
            host.has(terminal) && host.stand(of: document, at: terminal) == .init(branch: branch)
        case .remote(let revision, _): host.fileSession.map { revision.matches($0) } ?? false
        case .kept: false
        case .none: true
        }
    }

    func read(_ draft: ProjectDraft) async throws -> SourceFile {
        guard open else { throw ProjectFileIssue.offline }
        if let file = try await inProject(draft) { return file }
        guard open, let session = host.fileSession else { throw ProjectFileIssue.offline }
        do {
            return try SourceFile(try await session.revision(of: draft.whole), named: draft.file.path)
        } catch let failure as BridgeFailure {
            guard case .remote = failure, await session.missing(draft.whole) else { throw failure }
            throw SourceGone()
        }
    }

    /// The file through the project of the Terminal's folder, or through the
    /// repository of it that the file is in; nothing where that is another
    /// project, or lists the file no more.
    private func inProject(_ draft: ProjectDraft) async throws -> SourceFile? {
        guard !draft.root.isEmpty, host.has(terminal), host.profile.mode == .moonship, let bridge = host.bridge
        else { return nil }
        do {
            if case .project(let document, let branch) = draft.file.hand, holds(draft.file) {
                do {
                    return SourceFile(try await bridge.checkFile(document), branch: branch)
                } catch let issue as ProjectFileIssue where issue == .changed {}
            }
            // In another repository of the project than the Terminal's folder.
            let beside = host.repositories(of: terminal).first { SourceFile.same($0.folder, draft.root) }
            let files =
                if let beside { try await bridge.projectFiles(of: beside.id) } else {
                    try await bridge.projectFiles(terminal: terminal.id, in: terminal.facts.folder)
                }
            guard SourceFile.same(files.root, draft.root), files.contains(draft.file.path) else { return nil }
            let branch = host.stand(of: files, at: terminal)?.branch
            return SourceFile(try await bridge.openFile(draft.file.path, in: files), branch: branch)
        } catch let issue as ProjectFileIssue where issue != .busy && issue != .offline {
            return nil
        }
    }

    func write(_ text: String, over file: SourceFile, of draft: ProjectDraft) async throws -> SourceFile {
        guard open else { throw ProjectFileIssue.offline }
        switch file.hand {
        case .project(let document, let branch):
            guard holds(file), let bridge = host.bridge else { throw ProjectFileIssue.changed }
            return SourceFile(try await bridge.saveFile(document, text: text), branch: branch)
        case .remote(let original, let source):
            guard let session = host.fileSession, holds(file) else { throw ProjectFileIssue.changed }
            let bytes = try source.bytes(text)
            return try await sent(draft, on: session) { try await session.replace(original, with: bytes) }
        case .none:
            guard let session = host.fileSession else { throw ProjectFileIssue.offline }
            let bytes = Data(text.utf8)
            guard bytes.count <= RemoteRevision.limit else { throw ProjectFileIssue.large }
            let folder = (draft.whole as NSString).deletingLastPathComponent
            do {
                return try await sent(draft, on: session) {
                    _ = try await session.upload(bytes, name: draft.name, folder: folder)
                }
            } catch let failure as BridgeFailure {
                // An upload never writes over a file: one that took the name
                // meanwhile is shown, as any other version there.
                if case .remote = failure, await !session.missing(draft.whole) { throw ProjectFileIssue.conflict }
                throw failure
            }
        case .kept:
            throw ProjectFileIssue.changed
        }
    }

    /// Sends over the file channel, then reads what is there: the next
    /// save's ground.
    private func sent(
        _ draft: ProjectDraft, on session: any FileSession, _ send: () async throws -> Void
    ) async throws -> SourceFile {
        do {
            try await send()
        } catch FileEditIssue.changed {
            throw ProjectFileIssue.conflict
        } catch {
            if !session.active || error as? BridgeFailure == .timeout || error as? BridgeFailure == .ended {
                throw ProjectFileIssue.unknown
            }
            throw error
        }
        do {
            return try SourceFile(try await session.revision(of: draft.whole), named: draft.file.path)
        } catch {
            throw ProjectFileIssue.unknown
        }
    }
}
