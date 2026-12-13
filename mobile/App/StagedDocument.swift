import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// The system owns the incoming URL only during the transfer callback.
/// Keep a private file-backed copy until the picker or upload is dismissed.
/// This object cannot initiate a connection or upload by itself.
final class StagedDocument: Sendable {
    let file: FileUpload
    let directory: URL

    private init(_ file: FileUpload, directory: URL) {
        self.file = file
        self.directory = directory
    }

    private static let root = URL.temporaryDirectory.appending(component: "Moonship-Drops", directoryHint: .isDirectory)

    /// An abrupt termination can bypass deinit. Only this app's drop folder
    /// belongs to the previous launch, never the provider's source URL.
    static func cleanPreviousLaunch() {
        try? FileManager.default.removeItem(at: root)
    }

    @concurrent static func receive(_ source: URL) async throws -> StagedDocument {
        let scoped = source.startAccessingSecurityScopedResource()
        defer { if scoped { source.stopAccessingSecurityScopedResource() } }
        let name = source.lastPathComponent
        guard FileDraft.valid(name) else {
            throw BridgeFailure.remote(String(localized: "Choose a valid filename."))
        }
        let metadata = try await FileUpload.inspect(source)
        let folder = root.appending(component: UUID().uuidString, directoryHint: .isDirectory)
        let copy = folder.appending(component: name)
        let manager = FileManager.default
        try Task.checkCancellation()
        try manager.createDirectory(
            at: folder, withIntermediateDirectories: true,
            attributes: [.protectionKey: FileProtectionType.complete])
        do {
            try manager.copyItem(at: source, to: copy)
            try Task.checkCancellation()
            let local = try await FileUpload.inspect(copy)
            guard local.size == metadata.size, try await FileUpload.inspect(source) == metadata else {
                throw CocoaError(.fileReadUnknown)
            }
            try manager.setAttributes([.protectionKey: FileProtectionType.complete], ofItemAtPath: copy.path)
            return StagedDocument(local, directory: folder)
        } catch {
            try? manager.removeItem(at: folder)
            throw error
        }
    }

    deinit { try? FileManager.default.removeItem(at: directory) }
}

enum TransferredDocument: Transferable {
    case file(StagedDocument)
    case error(String)

    static var transferRepresentation: some TransferRepresentation {
        FileRepresentation(importedContentType: .data) { received in
            do {
                return .file(try await StagedDocument.receive(received.file))
            } catch {
                return .error(error.localizedDescription)
            }
        }
    }
}
