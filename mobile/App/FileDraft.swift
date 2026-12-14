import Foundation
import MoonshipBridge

struct SourceText {
    let content: String
    let lineEnding: String
    let bom: Bool

    init(bytes: Data) throws {
        guard bytes.count <= RemoteRevision.limit else { throw FileEditIssue.tooLarge }
        bom = bytes.starts(with: [0xef, 0xbb, 0xbf])
        guard !bytes.contains(0), let value = String(data: bytes.dropFirst(bom ? 3 : 0), encoding: .utf8) else {
            throw BridgeFailure.remote(String(localized: "Choose a UTF-8 text file."))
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

/// One in-memory draft per terminal, scoped to the verified account.
/// Replacing another app's file always requires an explicit save.
@MainActor @Observable
final class FileDraft: Identifiable {
    let id = UUID()
    let folder: String
    let account: SSHSession.Account
    let original: RemoteRevision?
    let source: SourceText
    var text: String
    var name: String
    var message: String?
    var saving = false
    var saveUncertain = false

    init(session: any FileSession, folder: String, original: RemoteRevision? = nil) throws {
        guard folder.hasPrefix("/"), original?.matches(session) != false else { throw BridgeFailure.changedDevice }
        self.folder = folder
        account = session.account
        self.original = original
        source = try SourceText(bytes: original?.bytes ?? Data())
        name = original?.file.name ?? ""
        text = source.content
    }

    var changed: Bool { !text.utf8.elementsEqual(source.content.utf8) || (original == nil && !name.isEmpty) }

    nonisolated static func valid(_ name: String) -> Bool {
        !name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && name != "." && name != ".."
            && name.utf8.count < 240 && !name.contains("/")
            && !name.unicodeScalars.contains(where: CharacterSet.controlCharacters.contains)
    }

    func save(on session: any FileSession, as copy: String? = nil) async throws {
        guard !saving, session.account == account else { throw BridgeFailure.changedDevice }
        let bytes = try source.bytes(text)
        let destination = copy ?? name
        guard Self.valid(destination) else { throw BridgeFailure.remote(String(localized: "Choose a valid filename.")) }
        guard session.active else { throw BridgeFailure.disconnected }
        saving = true
        message = nil
        defer { saving = false }
        do {
            if let original, copy == nil {
                guard !saveUncertain else { throw FileEditIssue.changed }
                try await session.replace(original, with: bytes)
            } else {
                _ = try await session.upload(bytes, name: destination, folder: folder)
            }
        } catch let issue as FileEditIssue {
            throw issue
        } catch {
            if !session.active || error as? BridgeFailure == .timeout {
                saveUncertain = true
                throw BridgeFailure.remote(
                    String(localized: "Save wasn’t confirmed. Check the remote file before saving again."))
            }
            throw error
        }
    }
}
