import MoonshipBridge
import PhotosUI
import QuickLook
import SwiftUI
import UniformTypeIdentifiers

struct RetryNotice: View {
    let error: String
    var retry: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label("Couldn’t load", systemImage: "exclamationmark.triangle")
        } description: {
            Text(verbatim: error).textSelection(.enabled)
        } actions: {
            Button("Try again", action: retry).buttonStyle(.bordered)
        }
    }
}

private struct SavedFile: Identifiable {
    let id = UUID()
    let path: String
}

struct FilesView: View {
    @Environment(\.dynamicTypeSize) private var type
    let host: Computer
    let terminal: Terminal
    var incoming: StagedDocument?
    @State private var offered = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var folder = ""
    @State private var address = ""
    @State private var entries: [RemoteFile] = []
    @State private var hidden = false
    @State private var query = ""
    @State private var loading = false
    @State private var failure: String?
    @State private var issue: String?
    @State private var browsing = false
    @State private var editor: FileDraft?
    @State private var makingFolder = false
    @State private var newName = ""
    @State private var editing = false
    @State private var pending: PendingUpload?
    @State private var exporting: FileExport?
    @State private var largeFile: RemoteFile?
    @State private var uploaded: SavedFile?
    @State private var photo: PhotosPickerItem?
    @State private var transferring = false
    @State private var completed = 0
    @State private var total = 0
    @State private var preview: URL?
    @State private var temporary: URL?
    @State private var revision = UUID()
    @State private var transfer: Task<Void, Never>?
    @FocusState private var focused: Bool

    private var visible: [RemoteFile] {
        entries.filter {
            (hidden || !$0.name.hasPrefix(".")) && (query.isEmpty || $0.name.localizedStandardContains(query))
        }
    }
    private var initial: String { terminal.facts.folder.isEmpty ? "." : terminal.facts.folder }
    private var parent: String { (folder as NSString).deletingLastPathComponent }

    var body: some View {
        VStack(spacing: 0) {
            location
            if let draft = terminal.fileDraft {
                Button {
                    editor = draft
                } label: {
                    HStack {
                        Image(systemName: "square.and.pencil")
                        Text("Resume draft").fontWeight(.medium)
                        Text(verbatim: draft.name).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                        Spacer()
                        Image(systemName: "chevron.right").font(.caption)
                    }.font(.subheadline).padding(.horizontal, 16).frame(minHeight: 44)
                }
                .accessibilityIdentifier("resume-file")
                .background(theme.tint.opacity(0.10))
            }
            if transferring {
                HStack {
                    if total > 0 {
                        ProgressView(value: Double(min(completed, total)), total: Double(total)) {
                            Text("Transferring…").font(.subheadline)
                        } currentValueLabel: {
                            Text(
                                "\(completed.formatted(.byteCount(style:.file))) of \(total.formatted(.byteCount(style:.file)))"
                            )
                            .font(.caption.monospacedDigit())
                        }
                    } else {
                        ProgressView()
                        Text("Transferring…").font(.subheadline)
                    }
                    Spacer()
                    Button("Cancel") { transfer?.cancel() }
                }.padding(.horizontal).frame(minHeight: 46)
            }
            if let failure {
                RetryNotice(error: failure) { refresh() }
            } else {
                listing
            }
        }
        .sheetTitle("Files")
        .dropDestination(for: TransferredDocument.self, isEnabled: !transferring && host.canInteract) {
            files, session in
            guard session.itemsCount == 1, files.count == 1, let item = files.first else {
                issue = String(localized: "Drop one item at a time.")
                return
            }
            switch item {
            case .file(let document): pending = .transferred(document)
            case .error(let message): issue = message
            }
        }
        .toolbar {
            if !terminal.raw {
                ToolbarItem(placement: .primaryAction) {
                    NavigationLink {
                        ProjectPicker(host: host, terminal: terminal)
                    } label: {
                        Label("Search project", systemImage: "doc.text.magnifyingglass")
                    }.accessibilityIdentifier("files-search-project")
                }
            }
            ToolbarItem(placement: .primaryAction) { menu }
        }
        .safeAreaInset(edge: .bottom) { attachments }
        .task(id: revision) {
            await read()
            if !Task.isCancelled, !offered, let incoming, host.canInteract {
                offered = true
                pending = .transferred(incoming)
            }
        }
        .onChange(of: host.canInteract) { _, active in if active { refresh() } }
        .onChange(of: photo) { _, item in
            guard let item else { return }
            perform {
                defer { photo = nil }
                pending = .image(try await Attachment.photo(item))
            }
        }
        .sheet(item: $editor) { draft in
            NavigationStack { FileEditor(draft: draft, host: host, terminal: terminal, saved: refresh) }
        }
        .alert("New folder", isPresented: $makingFolder) {
            TextField("Folder name", text: $newName).literalInput()
            Button("Cancel", role: .cancel) {}
            Button("Create") { makeFolder(newName, in: folder) }
                .disabled(!FileDraft.valid(newName) || !host.canInteract || folder.isEmpty)
        } message: {
            Text(verbatim: folder)
        }
        .fileImporter(isPresented: $browsing, allowedContentTypes: [.data]) { selection in
            guard case .success(let url) = selection else { return }
            perform { pending = .file(try await FileUpload.inspect(url)) }
        }
        .confirmationDialog("Where should this file go?", isPresented: has($pending), presenting: pending) { item in
            Button("Upload to current folder") { upload(item, to: folder) }.disabled(folder.isEmpty)
            Button("Upload to private folder") { upload(item, to: nil) }
            Button("Cancel", role: .cancel) {}
        } message: { item in
            Text("\(item.name) • \(item.size.formatted(.byteCount(style:.file)))\n\(host.profile.name)")
        }
        .confirmationDialog("File uploaded", isPresented: has($uploaded), presenting: uploaded) { file in
            Button("Insert path in terminal") { insert(file.path) }.disabled(!terminal.canType)
            Button("Copy path") { UIPasteboard.general.string = file.path }
            Button("Done", role: .cancel) {}
        } message: { file in
            Text(verbatim: file.path)
        }
        .alert("Files", isPresented: has($issue)) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
        .confirmationDialog("Save this file?", isPresented: has($largeFile), presenting: largeFile) { file in
            Button("Save to Files") { open(file, export: true) }
            Button("Cancel", role: .cancel) {}
        } message: { file in
            Text("\(file.name) • \(Int64(clamping:file.size ?? 0).formatted(.byteCount(style:.file)))")
        }
        .tint(
            theme.isDark && (pending != nil || uploaded != nil || largeFile != nil) ? Color(rgb: 0xcbd2ff) : theme.tint
        )
        .sheet(item: $exporting, onDismiss: clearPreview) { item in
            DownloadPicker(item: item) { exporting = nil }
        }
        .quickLookPreview($preview)
        .onChange(of: preview) { _, value in if value == nil { clearPreview() } }
        .onDisappear {
            transfer?.cancel()
            if preview == nil && exporting == nil { clearPreview() }
        }
    }

    private var location: some View {
        HStack(spacing: 12) {
            Button("Up one folder", systemImage: "arrow.up") { visit(parent) }
                .disabled(folder.isEmpty || folder == "/").labelStyle(.iconOnly).buttonStyle(IconAction())
            if editing {
                TextField("Folder", text: $address).focused($focused).literalInput()
                    .onSubmit { visit(address) }.submitLabel(.go)
                Button {
                    visit(address)
                } label: {
                    Text("Go").frame(minWidth: 44, minHeight: 44).contentShape(.rect)
                }
            } else {
                Button {
                    address = folder
                    editing = true
                    focused = true
                } label: {
                    let current = folder.isEmpty ? initial : folder
                    HStack(spacing: 9) {
                        Image(systemName: "folder").font(.subheadline).foregroundStyle(theme.tint)
                        Text(verbatim: (current as NSString).lastPathComponent)
                            .font(.subheadline.weight(.medium)).lineLimit(2).truncationMode(.middle)
                        Image(systemName: "pencil").font(.caption).foregroundStyle(theme.muted)
                    }
                    .frame(maxWidth: .infinity, minHeight: 44, alignment: .leading).contentShape(Rectangle())
                }.buttonStyle(.plain)
                    .accessibilityIdentifier("file-path")
                    .accessibilityLabel("Folder")
                    .accessibilityValue(
                        Text(verbatim: ((folder.isEmpty ? initial : folder) as NSString).lastPathComponent)
                    )
                    .accessibilityHint("Edit the full path")
            }
            if loading { ProgressView() }
        }.padding(.horizontal, 14).background(.bar)
    }

    private var listing: some View {
        List {
            ForEach(visible) { file in
                Button {
                    if file.isDirectory {
                        visit(file.path)
                    } else if file.isRegular && (file.size ?? 0) > 32 << 20 {
                        largeFile = file
                    } else {
                        open(file)
                    }
                } label: {
                    HStack(spacing: 12) {
                        Image(systemName: icon(file)).foregroundStyle(file.isDirectory ? theme.tint : theme.muted)
                            .font(.title3).frame(width: 28)
                        VStack(alignment: .leading, spacing: 4) {
                            Text(verbatim: file.name).lineLimit(2).truncationMode(.middle)
                            let metadata =
                                type >= .xxLarge
                                ? AnyLayout(VStackLayout(alignment: .leading, spacing: 3)) : AnyLayout(HStackLayout())
                            metadata {
                                if let size = file.size, !file.isDirectory {
                                    Text(Int64(clamping: size), format: .byteCount(style: .file))
                                }
                                if let date = file.modified {
                                    Text(date, style: .relative).fixedSize(horizontal: false, vertical: true)
                                }
                            }.font(.caption).foregroundStyle(theme.muted)
                        }
                        Spacer(minLength: 0)
                        if file.isDirectory {
                            Image(systemName: "chevron.right").font(.caption).foregroundStyle(.tertiary)
                        }
                    }.frame(minHeight: 44).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .contextMenu {
                    if file.isRegular && (file.size ?? 0) <= RemoteRevision.limit {
                        Button("Edit as text", systemImage: "pencil") { edit(file) }
                            .disabled(transferring || !host.canInteract || terminal.fileDraft != nil)
                    }
                    Button("Insert path", systemImage: "terminal") { insert(file.path) }.disabled(!terminal.canType)
                    Button("Copy path", systemImage: "doc.on.doc") { UIPasteboard.general.string = file.path }
                    if file.isLink { Button("Open as folder", systemImage: "folder") { visit(file.path) } }
                    if file.isRegular, file.size != nil {
                        Button("Save to Files", systemImage: "square.and.arrow.down") { open(file, export: true) }
                            .accessibilityIdentifier("save-to-files")
                            .disabled(transferring || !host.canInteract)
                    }
                    if !file.isDirectory && (file.size ?? 0) <= 32 << 20 {
                        Button("Preview and share", systemImage: "eye") { open(file) }
                    }
                }
            }
        }
        .listStyle(.plain)
        .overlay {
            if visible.isEmpty && !loading {
                if query.isEmpty {
                    ContentUnavailableView("Empty folder", systemImage: "folder")
                } else {
                    EmptySearch("No matching files", text: $query, id: "file")
                }
            }
        }
        .listFilter("Filter files", text: $query, id: "file")
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await read() }
    }

    private func icon(_ file: RemoteFile) -> String {
        if file.isDirectory { return "folder.fill" }
        if file.isLink { return "link" }
        if let type = UTType(filenameExtension: (file.name as NSString).pathExtension) {
            if type.conforms(to: .image) { return "photo" }
            if type.conforms(to: .sourceCode) { return "chevron.left.forwardslash.chevron.right" }
            if type.conforms(to: .movie) { return "film" }
            if type.conforms(to: .archive) { return "archivebox" }
        }
        return "doc.text"
    }

    private var menu: some View {
        Menu {
            Button("New text file", systemImage: "doc.badge.plus") { edit(nil) }
                .disabled(folder.isEmpty || transferring || !host.canInteract || terminal.fileDraft != nil)
            Button("New folder", systemImage: "folder.badge.plus") {
                newName = ""
                makingFolder = true
            }
            .disabled(folder.isEmpty || transferring || !host.canInteract)
            Divider()
            Button("Terminal folder", systemImage: "terminal") { visit(initial) }
            Button("Home folder", systemImage: "house") { visit(".") }
            Button("Copy folder path", systemImage: "doc.on.doc") { UIPasteboard.general.string = folder }
                .disabled(folder.isEmpty)
            Toggle("Show hidden files", systemImage: "eye", isOn: $hidden)
            Button("Refresh", systemImage: "arrow.clockwise") { refresh() }
        } label: {
            Label("File options", systemImage: "ellipsis")
        }
    }

    private var attachments: some View {
        HStack(spacing: 14) {
            Button {
                browsing = true
            } label: {
                ViewThatFits(in: .horizontal) {
                    Label("Upload", systemImage: "square.and.arrow.up").fixedSize()
                    Image(systemName: "square.and.arrow.up")
                }
                .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }
            .accessibilityLabel("Upload")
            Spacer(minLength: 0)
            PhotosPicker(selection: $photo, matching: .images, preferredItemEncoding: .current) {
                ViewThatFits(in: .horizontal) {
                    Label("Photo", systemImage: "photo").fixedSize()
                    Image(systemName: "photo")
                }
                .frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }
            .accessibilityLabel("Photo").accessibilityIdentifier("file-photo")
            PasteButton(payloadType: PastedImage.self) { images in
                pending = images.first.map { .image($0.image) }
            }.labelStyle(.iconOnly).controlSize(.large).accessibilityLabel("Paste image")
        }
        .font(.subheadline.weight(.medium)).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.horizontal, 18).frame(minHeight: 56)
        .background(.bar).disabled(transferring || !host.online)
    }

    private func has<T>(_ binding: Binding<T?>) -> Binding<Bool> {
        Binding(get: { binding.wrappedValue != nil }, set: { if !$0 { binding.wrappedValue = nil } })
    }
    private func visit(_ path: String) {
        address = path
        query = ""
        editing = false
        entries = []
        folder = ""
        refresh()
    }
    private func refresh() { revision = UUID() }

    private func read() async {
        let current = revision
        loading = true
        failure = nil
        defer { if current == revision { loading = false } }
        do {
            guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
            let result = try await session.files(in: address.isEmpty ? initial : address)
            guard current == revision, !Task.isCancelled, session === host.fileSession else { return }
            (folder, entries) = result
            address = folder
        } catch {
            if current == revision && !Task.isCancelled { failure = error.localizedDescription }
        }
    }

    private func perform(_ action: @escaping @MainActor () async throws -> Void) {
        guard !transferring else { return }
        completed = 0
        total = 0
        transferring = true
        transfer = Task {
            defer {
                transferring = false
                transfer = nil
            }
            do { try await action() } catch { if !Task.isCancelled { issue = error.localizedDescription } }
        }
    }

    private func edit(_ file: RemoteFile?) {
        let location = folder
        perform {
            guard let session = host.fileSession, host.canInteract, terminal.fileDraft == nil else {
                throw BridgeFailure.disconnected
            }
            let original: RemoteRevision?
            if let file { original = try await session.revision(of: file.path) } else { original = nil }
            try Task.checkCancellation()
            guard session === host.fileSession, terminal.fileDraft == nil else { throw BridgeFailure.disconnected }
            let draft = try FileDraft(session: session, folder: location, original: original)
            terminal.fileDraft = draft
            editor = draft
        }
    }

    private func makeFolder(_ name: String, in directory: String) {
        perform {
            guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
            _ = try await session.makeFolder(name, in: directory)
            if host.fileSession === session { refresh() }
        }
    }

    private func upload(_ file: PendingUpload, to directory: String?) {
        perform {
            guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
            total = file.size
            let path = try await file.send(over: session, to: directory) { completed = $0 }
            guard !Task.isCancelled, host.fileSession === session else { return }
            uploaded = SavedFile(path: path)
            refresh()
        }
    }

    private func insert(_ path: String) {
        do {
            guard terminal.paste(try Shell.pathForPaste(path) + " ") else { throw BridgeFailure.disconnected }
            dismiss()
        } catch { issue = error.localizedDescription }
    }

    private func open(_ file: RemoteFile, export: Bool = false) {
        perform {
            guard export || (file.size ?? 0) <= 32 << 20, let size = Int(exactly: file.size ?? 0) else {
                throw CocoaError(.fileReadTooLarge)
            }
            guard let session = host.fileSession, host.canInteract else { throw BridgeFailure.disconnected }
            guard !file.name.isEmpty, !file.name.contains("/"), file.name != ".", file.name != ".." else {
                throw BridgeFailure.malformed
            }
            total = size
            let manager = FileManager.default
            let dir = manager.temporaryDirectory.appending(component: UUID().uuidString, directoryHint: .isDirectory)
            try manager.createDirectory(
                at: dir, withIntermediateDirectories: false,
                attributes: [.protectionKey: FileProtectionType.complete])
            do {
                let url = dir.appending(component: file.name)
                if file.isRegular && file.size != nil {
                    try await session.download(file, to: url) { completed = $0 }
                } else {
                    let data = try await session.download(file.path) { completed = $0 }
                    try data.write(to: url, options: [.withoutOverwriting, .completeFileProtection])
                }
                try Task.checkCancellation()
                guard host.fileSession === session, host.canInteract else { throw BridgeFailure.disconnected }
                clearPreview()
                temporary = dir
                if export { exporting = FileExport(source: url) } else { preview = url }
            } catch {
                try? manager.removeItem(at: dir)
                throw error
            }
        }
    }

    private func clearPreview() {
        if let temporary { try? FileManager.default.removeItem(at: temporary) }
        temporary = nil
    }
}
