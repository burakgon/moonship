import ImageIO
import MoonshipBridge
import PhotosUI
import SwiftUI
import UniformTypeIdentifiers

struct Attachment: Identifiable, Sendable {
    let id = UUID()
    let bytes: Data
    let name: String
    let screenSummary: String?
    static let limit = 64 << 20

    init(bytes: Data, name: String, screenSummary: String? = nil) {
        self.bytes = bytes
        self.name = name
        self.screenSummary = screenSummary
    }

    /// Keep the text for the agent with the exact image under review.
    /// Only the PNG bytes are uploaded to the computer.
    @MainActor static func picture(_ capture: Capture) throws -> Self {
        guard let data = try capture.rendered().pngData() else { throw CocoaError(.fileWriteUnknown) }
        guard data.count <= limit else { throw CocoaError(.fileReadTooLarge) }
        return Self(bytes: data, name: "Preview.png", screenSummary: capture.summary)
    }

    static func read(_ url: URL) async throws -> Attachment {
        let opened = url.startAccessingSecurityScopedResource()
        defer { if opened { url.stopAccessingSecurityScopedResource() } }
        let values = try url.resourceValues(forKeys: [.fileSizeKey, .isRegularFileKey])
        guard values.isRegularFile == true else { throw CocoaError(.fileReadUnsupportedScheme) }
        guard (values.fileSize ?? 0) <= limit else { throw CocoaError(.fileReadTooLarge) }
        let file = try FileHandle(forReadingFrom: url)
        defer { try? file.close() }
        var data = Data()
        while let block = try file.read(upToCount: 1 << 20), !block.isEmpty {
            try Task.checkCancellation()
            guard data.count <= limit - block.count else { throw CocoaError(.fileReadTooLarge) }
            data.append(block)
        }
        return Attachment(bytes: data, name: url.lastPathComponent)
    }

    static func image(_ bytes: Data, named name: String) throws -> Self {
        guard bytes.count <= limit else { throw CocoaError(.fileReadTooLarge) }
        guard let source = CGImageSourceCreateWithData(bytes as CFData, nil),
            let rawType = CGImageSourceGetType(source),
            let type = UTType(rawType as String), type.conforms(to: .image),
            let ext = type.preferredFilenameExtension
        else { throw CocoaError(.fileReadCorruptFile) }
        return Self(bytes: bytes, name: name + "." + ext)
    }

    static func photo(_ item: PhotosPickerItem) async throws -> Attachment {
        guard let data = try await item.loadTransferable(type: Data.self) else { throw CocoaError(.fileReadUnknown) }
        try Task.checkCancellation()
        return try image(data, named: "Image")
    }
}

struct PastedImage: Transferable {
    let image: Attachment
    static var transferRepresentation: some TransferRepresentation {
        DataRepresentation(importedContentType: .image) { bytes in
            try PastedImage(image: Attachment.image(bytes, named: "Clipboard"))
        }
    }
}

/// The agent protocol accepts text. Keep separate, removable references
/// until Send, and always show the exact destination before uploading.
struct ProjectSource: Equatable {
    let computer: TransferTarget
    let terminal: TerminalID
    let folder: Data
    let branch: Data?

    @MainActor init(_ host: Computer, _ source: Terminal) {
        computer = TransferTarget(host)
        terminal = source.id
        folder = Data(source.facts.folder.utf8)
        branch = source.workspaceBranch
    }
}

struct AttachmentReference: Identifiable, Equatable {
    let name, path, quoted: String
    let source: ProjectSource?
    var id: Data { Data(path.utf8) }

    init(name: String, path: String, source: ProjectSource? = nil) throws {
        self.name = name
        self.path = path
        self.source = source
        quoted = try Shell.pathForPaste(path)
    }

    func appending(to text: String) -> String {
        text + (text.last?.isWhitespace == false ? " " : "") + quoted + " "
    }
}

/// Keep the authenticated connection and the intended terminal with the
/// item being reviewed. Opening another pane must never redirect a paste.
@MainActor
struct ReviewedUpload {
    let file: Attachment
    let session: any FileSession
    let terminal: Terminal?
    let destination: String

    init(_ file: Attachment, on host: Computer, terminal: Terminal?) throws {
        guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
        self.file = file
        self.session = session
        self.terminal = terminal
        destination = host.profile.name + "\n" + host.profile.accountLabel
    }

    var description: Text {
        Text(
            "\(file.name) • \(file.bytes.count.formatted(.byteCount(style: .file)))\n\(destination) · ~/.moonship-uploads"
        )
    }

    func matches(_ host: Computer) -> Bool {
        host.canInteract && host.fileSession === session && session.active
    }

    func canInsert(on host: Computer) -> Bool {
        guard let terminal else { return false }
        return matches(host) && host.selectedTerminal === terminal && !terminal.isClosing
    }

    func send(on host: Computer, progress: TransferProgress? = nil) async throws -> String {
        guard matches(host) else { throw BridgeFailure.disconnected }
        try Task.checkCancellation()
        let path = try await session.upload(file.bytes, name: file.name, progress: progress)
        try Task.checkCancellation()
        guard matches(host) else { throw BridgeFailure.disconnected }
        return path
    }
}

struct PreviewUploadButton: View {
    @Environment(Fleet.self) private var fleet
    enum Source {
        case picture(Capture)
    }

    let source: Source
    let host: Computer
    let terminal: Terminal?
    @Binding var sending: Bool
    @Environment(\.dismiss) private var dismiss
    @State private var pending: ReviewedUpload?
    @State private var saved: (upload: ReviewedUpload, path: String)?
    @State private var issue: String?

    var body: some View {
        Button("Upload", systemImage: "laptopcomputer", action: review)
            .disabled(sending || !host.canInteract || host.fileSession == nil)
            .overlay { if sending { ProgressView().padding(6).background(.regularMaterial, in: .circle) } }
            .alert(
                "Upload to private folder?",
                isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
                presenting: pending
            ) { request in
                Button("Upload") { upload(request) }
                Button("Cancel", role: .cancel) {}
            } message: { request in
                request.description
            }
            .alert(
                "Preview uploaded", isPresented: Binding(get: { saved != nil }, set: { if !$0 { saved = nil } }),
                presenting: saved
            ) { result in
                Button("Copy path") { UIPasteboard.general.string = result.path }
                if let target = result.upload.terminal, result.upload.canInsert(on: host) {
                    if !target.raw {
                        Button("Send to agent") {
                            guard result.upload.canInsert(on: host) else { return }
                            if let reference = try? AttachmentReference(
                                name: result.upload.file.name, path: result.path)
                            {
                                target.agent.files.append(reference)
                                if let summary = result.upload.file.screenSummary { target.agent.appendScreen(summary) }
                                fleet.panel = .send(host.id, target.id)
                            }
                        }
                    }
                    Button("Insert path") {
                        guard result.upload.canInsert(on: host) else { return }
                        if let quoted = try? Shell.pathForPaste(result.path), target.paste(quoted + " ") { dismiss() }
                    }.disabled(!target.canType)
                }
                Button("Done", role: .cancel) {}
            } message: { result in
                Text(verbatim: result.path)
            }
            .alert("Upload", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
                Button("OK", role: .cancel) {}
            } message: {
                Text(verbatim: issue ?? "")
            }
    }

    private func review() {
        guard !sending, let session = host.fileSession, host.canInteract else { return }
        sending = true
        Task {
            defer { sending = false }
            do {
                let attachment: Attachment
                switch source {
                case .picture(let capture):
                    attachment = try Attachment.picture(capture)
                }
                guard host.fileSession === session else { throw BridgeFailure.disconnected }
                pending = try ReviewedUpload(attachment, on: host, terminal: terminal)
            } catch { issue = error.localizedDescription }
        }
    }

    private func upload(_ request: ReviewedUpload) {
        guard !sending else { return }
        sending = true
        Task {
            defer { sending = false }
            do {
                let path = try await request.send(on: host)
                saved = (request, path)
            } catch { issue = error.localizedDescription }
        }
    }
}
