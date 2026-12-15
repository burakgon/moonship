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
    let computer: InboxTarget
    let terminal: TerminalID
    let folder: Data
    let branch: Data?

    @MainActor init(_ host: Computer, _ source: Terminal) {
        computer = InboxTarget(host)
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

/// Only the explicit @ shortcut lists project paths. Filtering is local.
/// Nothing here opens file contents, uploads a file or contacts an agent.
struct ProjectMentions: View {
    let host: Computer
    let terminal: Terminal
    let query: String
    let insert: (AttachmentReference) -> Void

    private struct Listing {
        let files: ProjectFiles
        let index: ProjectSearch
        let source: ProjectSource
    }
    @State private var listing: Listing?
    @State private var paths: [Int] = []
    @State private var searched: String?
    @State private var failure: String?
    private var source: ProjectSource { ProjectSource(host, terminal) }

    var body: some View {
        Group {
            if let failure {
                Text(verbatim: failure).font(.footnote).foregroundStyle(.secondary)
            } else if let listing, listing.source == source {
                choices(listing)
                    .task(id: query) {
                        do {
                            let result = try await listing.index.matches(ProjectQuery(query))
                            guard !Task.isCancelled else { return }
                            paths = Array(result.prefix(12))
                            searched = query
                        } catch {}
                    }
            } else {
                ProgressView().controlSize(.small)
            }
        }
        .frame(minHeight: 44)
        .task(id: source) {
            let target = source
            listing = nil
            searched = nil
            failure = nil
            do {
                guard let bridge = host.bridge, host.canInteract, host.terminals[terminal.id] === terminal else {
                    throw ProjectFileIssue.offline
                }
                let files = try await bridge.projectFiles(terminal: terminal.id, in: terminal.facts.folder)
                let index = try await ProjectSearch.build(files.paths, recent: terminal.recentFiles.paths(in: files.key))
                guard !Task.isCancelled, target == source else { return }
                listing = Listing(files: files, index: index, source: target)
            } catch {
                if !Task.isCancelled { failure = ProjectCopy.message(error) }
            }
        }
    }

    @ViewBuilder private func choices(_ listing: Listing) -> some View {
        if searched != query {
            ProgressView().controlSize(.small)
        } else if paths.isEmpty {
            Text("No matching files").font(.footnote).foregroundStyle(.secondary)
        } else {
            ScrollView(.horizontal) {
                HStack(spacing: 6) {
                    ForEach(paths, id: \.self) { row in
                        let path = listing.files.paths[row]
                        Button {
                            add(path, from: listing)
                        } label: {
                            Label(ReviewSource.visible(path), systemImage: "at")
                                .font(.subheadline.weight(.medium)).lineLimit(1).truncationMode(.middle)
                                .frame(maxWidth: 264).padding(.horizontal, 12).frame(height: 34)
                                .background(.primary.opacity(0.065), in: .capsule)
                                .frame(minHeight: 44).contentShape(.rect)
                        }
                        .accessibilityIdentifier("mention-" + path)
                        .accessibilityHint("Add the path only")
                    }
                }
            }
            .scrollIndicators(.hidden)
        }
    }

    private func add(_ path: String, from listing: Listing) {
        let files = listing.files
        guard source == listing.source, searched == query, host.canInteract, host.terminals[terminal.id] === terminal,
            files.matches(host.bridge?.greeting, terminal: terminal.id, folder: terminal.facts.folder),
            files.contains(path)
        else { return }
        do {
            let full = (files.root == "/" ? "" : files.root) + "/" + path
            insert(try AttachmentReference(name: path, path: full, source: source))
        } catch { failure = ProjectCopy.message(error) }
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
    enum Source {
        case picture(Capture)
        case movie(PageClip)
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
                        Button("Add to agent draft") {
                            guard result.upload.canInsert(on: host) else { return }
                            if let reference = try? AttachmentReference(
                                name: result.upload.file.name, path: result.path)
                            {
                                target.agent.files.append(reference)
                                if let summary = result.upload.file.screenSummary { target.agent.appendScreen(summary) }
                                dismiss()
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
                case .movie(let clip):
                    attachment = try await Attachment.read(clip.url)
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

struct DraftAttachmentButton: View {
    let host: Computer
    let terminal: Terminal
    @Binding var busy: Bool
    let insert: (AttachmentReference) -> Void
    var includeOutput: ((String) -> Void)? = nil

    @State private var menu = false
    @State private var files = false
    @State private var photos = false
    @State private var photo: PhotosPickerItem?
    @State private var pending: ReviewedUpload?
    @State private var task: Task<Void, Never>?
    @State private var progress: Double?
    @State private var issue: String?

    var body: some View {
        Button {
            if busy { task?.cancel() } else { menu = true }
        } label: {
            if busy {
                ZStack {
                    ProgressView(value: progress).progressViewStyle(.circular)
                    Image(systemName: "stop.fill").font(.caption2)
                }.frame(width: 44, height: 44)
            } else {
                Image(systemName: "plus").font(.body.bold()).frame(width: 42, height: 42)
                    .background(.primary.opacity(0.065), in: .circle).contentShape(.circle)
                    .frame(width: 44, height: 44)
            }
        }
        .accessibilityIdentifier("draft-attachments")
        .accessibilityLabel(busy ? "Cancel upload" : "Add attachment")
        .popover(isPresented: $menu) {
            options.padding(12).frame(minWidth: 235).presentationCompactAdaptation(.popover)
        }
        .photosPicker(isPresented: $photos, selection: $photo, matching: .images, preferredItemEncoding: .current)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            perform {
                defer { photo = nil }
                review(try await Attachment.photo(item))
            }
        }
        .fileImporter(isPresented: $files, allowedContentTypes: [.data]) { selection in
            guard case .success(let url) = selection else { return }
            perform { review(try await Attachment.read(url)) }
        }
        .dropDestination(for: PastedImage.self, isEnabled: !busy && host.canInteract) { images, _ in
            if let image = images.first?.image { review(image) }
        }
        .confirmationDialog(
            "Upload to private folder?",
            isPresented: Binding(get: { pending != nil }, set: { if !$0 { pending = nil } }),
            titleVisibility: .visible, presenting: pending
        ) { attachment in
            Button("Upload and add path") { send(attachment) }.disabled(!attachment.canInsert(on: host))
            Button("Cancel", role: .cancel) {}
        } message: { request in
            request.description
        }
        .alert("Upload", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
        .onDisappear { task?.cancel() }
    }

    private var options: some View {
        VStack(alignment: .leading, spacing: 2) {
            Group {
                Button {
                    menu = false
                    photos = true
                } label: {
                    option("Photo", icon: "photo")
                }.accessibilityIdentifier("attach-photo")
                Button {
                    menu = false
                    files = true
                } label: {
                    option("Files", icon: "folder")
                }.accessibilityIdentifier("attach-file")
                HStack {
                    Text("Paste image")
                    Spacer()
                    PasteButton(payloadType: PastedImage.self) { images in
                        menu = false
                        if let image = images.first?.image { review(image) }
                    }.labelStyle(.iconOnly).accessibilityLabel("Paste image")
                }.frame(minHeight: 44)
            }.disabled(!host.canInteract)
            if let includeOutput {
                Divider()
                Button {
                    guard let screen = terminal.visible else { return }
                    let output = terminal.selection.map { screen.copy($0.0, $0.1) } ?? screen.text
                    menu = false
                    includeOutput(output.trimmingCharacters(in: .whitespacesAndNewlines))
                } label: {
                    option(terminal.selection == nil ? "Visible terminal text" : "Selected text", icon: "terminal")
                }.disabled(terminal.visible == nil).accessibilityIdentifier("attach-screen")
            }
        }
        .buttonStyle(.borderless)
        .controlSize(.large)
        .font(.body)
        .fixedSize(horizontal: true, vertical: false)
    }

    private func option(_ title: LocalizedStringKey, icon: String) -> some View {
        Label(title, systemImage: icon).frame(maxWidth: .infinity, minHeight: 44, alignment: .leading)
            .contentShape(Rectangle())
    }

    private func review(_ file: Attachment) {
        do { pending = try ReviewedUpload(file, on: host, terminal: terminal) } catch {
            issue = error.localizedDescription
        }
    }

    private func send(_ request: ReviewedUpload) {
        perform {
            guard request.canInsert(on: host) else { throw BridgeFailure.disconnected }
            let path = try await request.send(on: host) { count in
                progress = Double(count) / Double(max(request.file.bytes.count, 1))
            }
            guard request.canInsert(on: host) else { throw BridgeFailure.disconnected }
            insert(try AttachmentReference(name: request.file.name, path: path))
        }
    }

    private func perform(_ work: @escaping @MainActor () async throws -> Void) {
        guard !busy else { return }
        busy = true
        progress = nil
        task = Task {
            defer {
                busy = false
                task = nil
            }
            do { try await work() } catch { if !Task.isCancelled { issue = error.localizedDescription } }
        }
    }
}

struct DraftReferences: View {
    @Bindable var draft: AgentDraft
    @Environment(\.theme) private var theme

    var body: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(draft.files) { file in
                    HStack(spacing: 6) {
                        Image(systemName: file.source == nil ? "paperclip" : "at").foregroundStyle(theme.tint)
                        Text(verbatim: file.name).lineLimit(1).truncationMode(.middle).frame(maxWidth: 180)
                        Button {
                            draft.files.removeAll { $0.id == file.id }
                        } label: {
                            Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary).frame(
                                width: 44, height: 44)
                        }
                        .accessibilityLabel("Remove from draft")
                        .accessibilityHint(
                            file.source == nil ? "The uploaded file stays on the computer." : "The file stays on the computer.")
                    }
                    .padding(.leading, 14).background(.quinary, in: .capsule)
                    .contextMenu {
                        Button("Copy path", systemImage: "doc.on.doc") { UIPasteboard.general.string = file.path }
                    }
                }
            }.font(.subheadline)
        }.scrollIndicators(.hidden)
    }
}
