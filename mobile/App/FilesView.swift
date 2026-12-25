import MoonshipBridge
import PhotosUI
import QuickLook
import SwiftUI

struct RetryNotice: View {
    /// Why, as the computer said it: here it stands in this device's language.
    let error: String
    var retry: () -> Void

    var body: some View {
        ContentUnavailableView {
            Label("Couldn’t load", systemImage: "exclamationmark.triangle")
        } description: {
            Text(verbatim: ChatWords.sentences(error)).textSelection(.enabled).foregroundStyle(Ink.secondary)
        } actions: {
            Button("Try Again", action: retry).quietWay()
        }
    }
}

extension Fleet {
    /// Opens Files over its session, where it was left. In a wide window the
    /// column beside the work shows them. `sending`: a file dropped on the
    /// session, to be uploaded.
    func openFiles(of id: TerminalID, on host: Computer, sending file: StagedDocument? = nil) {
        guard let terminal = host.terminals[id] else { return }
        if file == nil, pagesInColumn { return open(.folder(terminal.files.here), of: id, on: host) }
        browseFolders(of: terminal, on: host)
        if let file { terminal.files.pending = .transferred(file) }
    }

    /// The folders over the session, in a wide window too.
    func browseFolders(of terminal: Terminal, on host: Computer) {
        if current !== host || host.selected != terminal.id || !showsDetail { select(host, terminal.id) }
        guard host.selected == terminal.id else { return }
        let trail = terminal.files.trail.isEmpty ? [terminal.files.here] : terminal.files.trail
        pages = trail.map { WorkRoute(.folder($0), terminal, on: host) }
    }
}

/// A folder of the computer. A folder in it opens as a page of its own, so
/// that going back goes up; its name in the bar leads to those over it; and
/// the field finds any file of the project.
struct FolderPage: View {
    let host: Computer
    let terminal: Terminal
    let asked: String
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @PageStack private var stack
    @State private var found: FoundFiles?
    /// The height the rows have, over the keyboard and between the bars.
    @State private var room: CGFloat = 0
    @State private var placed = false
    @State private var browsing = false
    @State private var picking = false
    @State private var photo: PhotosPickerItem?
    @State private var discarding: ProjectDraft?

    private var files: FilesModel { terminal.files }
    private var listing: FolderListing { files.listing(asked) }
    private var shelf: FileShelf { FileShelf.of(host) }
    private var route: WorkRoute { WorkRoute(.folder(asked), terminal, on: host) }
    private var front: Bool { fleet.openPages.last == route }
    /// Whether Files is open still, over this session.
    private var stands: Bool {
        fleet.pages.contains { $0.computer == host.id && $0.terminal == terminal.id }
    }

    var body: some View {
        @Bindable var listing = listing
        @Bindable var files = files
        ScrollViewReader { reader in
            List {
                if listing.query.isEmpty { folder } else { results }
            }
            // Where it was left, as Files opens again or the device folds.
            .onAppear {
                guard !placed else { return }
                placed = true
                guard let top = listing.top else { return }
                // The rows take their places once the page has its own.
                Task { reader.scrollTo(top, anchor: .top) }
            }
            .onScrollPhaseChange { _, phase in
                if phase == .idle, listing.query.isEmpty { listing.rested(hidden: files.hidden) }
            }
            .onGeometryChange(for: CGFloat.self) {
                $0.size.height - $0.safeAreaInsets.top - $0.safeAreaInsets.bottom
            } action: { room = $0 }
        }
        .listStyle(.plain)
        // Over the list, not in a row of it: a row cuts what was typed to one line.
        .overlay { if findsNothing { ContentUnavailableView.search(text: listing.query) } }
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.immediately)
        .refreshable { await read(whole: true) }
        .navigationTitle(Text(verbatim: title(listing.path)))
        .navigationBarTitleDisplayMode(.inline)
        .toolbarTitleMenu { way }
        .searchable(
            text: $listing.query, isPresented: $listing.searching,
            placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Name or path:line")
        )
        .literalInput()
        .onSubmit(of: .search, openFirst)
        .background { SearchFieldName(id: "project-search").frame(width: 0, height: 0) }
        .toolbar {
            ToolbarItem(placement: .topBarTrailing) { add }
            PageMenu {
                Toggle("Show Hidden Files", systemImage: "eye", isOn: $files.hidden)
                Button("Copy Folder Path", systemImage: "doc.on.doc") { copy(listing.path) }
            }
        }
        .safeAreaBar(edge: .bottom, spacing: 0) { foot }
        .clearTop()
        .modifier(Transfers(host: host, terminal: terminal, listing: listing, front: front, insert: insert))
        .nameAlert(
            Text(files.making == .file ? "New Text File" : "New Folder"),
            // The app lock takes the question away, not what is asked.
            item: Binding(get: { front ? files.making : nil }, set: { if !fleet.locked { files.making = $0 } }),
            text: $files.name,
            prompt: Text(files.making == .file ? "File name" : "Folder name"), confirm: Text("Create"),
            message: Text(verbatim: title(listing.path)), confirmID: "file-create"
        ) { making, name in
            if making == .file { files.makeFile(name, in: listing, show) } else { files.makeFolder(name, in: listing) }
        }
        .fileImporter(isPresented: $browsing, allowedContentTypes: [.data]) { selection in
            guard case .success(let url) = selection else { return }
            files.stage { .file(try await FileUpload.inspect(url)) }
        }
        .photosPicker(isPresented: $picking, selection: $photo, matching: .images, preferredItemEncoding: .current)
        .onChange(of: photo) { _, item in
            guard let item else { return }
            photo = nil
            files.stage { .image(try await Attachment.photo(item)) }
        }
        .task(id: phase == .active && host.canInteract) {
            await shelf.open(for: host.profile)
            guard phase == .active else { return }
            await read(whole: files.isOld)
        }
        .task(id: SearchKey(query: listing.query, reading: listing.reading, names: files.names?.id, hidden: files.hidden)) {
            await find()
        }
        // What was said of the last words is not of these.
        .onChange(of: listing.query) { files.typed() }
        .task(id: front) {
            // The folder that is stayed in is where Files opens again, not
            // one that was only gone through on the way out.
            guard front, (try? await Task.sleep(for: .seconds(3))) != nil else { return }
            keepPlace()
        }
        .onAppear { files.inSight += 1 }
        .onDisappear {
            files.inSight -= 1
            // As the device folds it goes too, and comes back as it was.
            if !stands { files.close() } else if !front { files.leave(listing) }
        }
    }

    /// Reads the folder again, and with `whole` its project too.
    private func read(whole: Bool) async {
        async let folder: Void = files.read(listing)
        if whole { await files.look() }
        await folder
    }

    private struct SearchKey: Equatable {
        let query: String
        let reading: UUID
        let names: UUID?
        let hidden: Bool
    }

    // MARK: Where it is

    private var home: String? {
        files.home ?? FolderPath.chain(listing.path, home: nil).first { host.abbreviate($0) == "~" }
    }

    private func title(_ path: String) -> String {
        if path == "." || home.map({ SourceFile.same($0, path) }) == true { return FolderPath.homeName }
        return ReviewSource.visible(FolderPath.name(path))
    }

    /// The folders over this one, the nearest first, then the two that are
    /// gone to most.
    @ViewBuilder private var way: some View {
        let home = home
        let chain = FolderPath.chain(listing.path, home: home)
        Picker("Folder", selection: Binding(get: { listing.path }, set: { go(to: $0) })) {
            ForEach(chain, id: \.self) { path in
                Label {
                    Text(verbatim: title(path))
                } icon: {
                    Image(systemName: title(path) == FolderPath.homeName ? "house" : "folder")
                }
                .tag(path)
            }
        }
        .pickerStyle(.inline)
        Divider()
        if !chain.contains(where: { title($0) == FolderPath.homeName }) {
            Button(FolderPath.homeName, systemImage: "house") { go(to: home ?? ".") }
        }
        Button("Terminal’s Folder", systemImage: "apple.terminal") { go(to: files.here) }
    }

    private func go(to path: String) {
        guard !SourceFile.same(path, listing.path), path != asked else { return }
        files.begin()
        var pages = fleet.openPages
        // One gone through already is gone back to.
        let there = pages.lastIndex {
            guard case .folder(let asked) = $0.page else { return false }
            return SourceFile.same(asked, path) || SourceFile.same(files.listing(asked).path, path)
        }
        if let there { pages.removeSubrange((there + 1)...) } else { pages = [WorkRoute(.folder(path), terminal, on: host)] }
        fleet.openPages = pages
    }

    private func keepPlace() {
        files.trail = fleet.openPages.compactMap { if case .folder(let path) = $0.page { path } else { nil } }
    }

    // MARK: What it shows

    /// The folder itself. The first page also holds every draft that waits
    /// on this device, whichever folder its file is in; any other those that
    /// no row of it tells of, as of a file that was not saved yet.
    @ViewBuilder private var folder: some View {
        let drafts = fleet.openPages.first == route ? waiting : listing.unlisted(shelf.drafts, hidden: files.hidden)
        let recent = !listing.searching ? [] : files.recent.filter { row in !drafts.contains { SourceFile.same($0.whole, row.path) } }
        let repositories = repositories
        if !drafts.isEmpty {
            Section {
                heading("On this device", first: true)
                ForEach(drafts) { draftRow($0) }
            }
        }
        if !recent.isEmpty {
            Section {
                heading("Recently opened", first: drafts.isEmpty)
                ForEach(recent) { row($0, named: "recent-file-") }
            }
        }
        if !repositories.isEmpty {
            Section {
                heading("Repositories", first: drafts.isEmpty && recent.isEmpty)
                ForEach(repositories) { repositoryRow($0) }
            }
        }
        if let rows = listing.shown(hidden: files.hidden, under: repositories) {
            Section {
                if !drafts.isEmpty || !recent.isEmpty || !repositories.isEmpty { heading("In this folder") }
                if listing.trouble != nil || rows.isEmpty {
                    state
                } else {
                    ForEach(rows) { file in
                        row(file)
                            .onAppear { listing.inSight.insert(file.id) }
                            .onDisappear { listing.inSight.remove(file.id) }
                    }
                }
            }
        }
    }

    /// The other repositories of the project, over the folder Files opens
    /// with, as long as that is in one of them or holds them.
    private var repositories: [ProjectRepository] {
        let several = host.projects.repositories(of: terminal, on: host)
        guard fleet.openPages.first == route, let all = several?.all.filter({ !$0.isMissing }) else { return [] }
        let place = host.projects.row(for: terminal.id)?.folder
        let near = (all.map(\.folder) + [place].compactMap { $0 }).contains { FolderPath.holds($0, listing.path) }
        return near ? all.filter { !SourceFile.same($0.folder, listing.path) } : []
    }

    private func repositoryRow(_ one: ProjectRepository) -> some View {
        let row = FolderRow(path: one.folder, kind: .folder)
        let several = host.projects.repositories(of: terminal, on: host)
        return Button {
            tap(row)
        } label: {
            FolderRowLabel(
                symbol: "folder", name: ReviewSource.visible(one.name), detail: "",
                changed: several?.looks[one.id.key]?.changed == true, opens: true)
        }
        .modifier(FolderRowLook(id: "file-repository-" + one.name))
        .disabled(!reachable(row))
        .contextMenu { menu(row) }
    }

    /// The name of a group of rows, over them: a row too, which passes under
    /// the page's foot as they do.
    private func heading(_ words: LocalizedStringKey, first: Bool = false) -> some View {
        Group {
            if first {
                Text(words).font(.subheadline.weight(.semibold)).foregroundStyle(Ink.secondary)
                    .titleRow(first: true)
            } else {
                TitleRow(words)
            }
        }
        .listRowBackground(Color.clear)
    }

    /// Those of files in this folder first, then the others.
    private var waiting: [ProjectDraft] {
        let drafts = shelf.drafts
        let near = drafts.filter { FolderPath.holds(listing.path, $0.whole) }
        return near + drafts.filter { draft in !near.contains { $0 === draft } }
    }

    @ViewBuilder private var results: some View {
        let path = typedPath
        if let path {
            Button {
                files.go(to: path.path, line: path.line, from: listing, front: { front }, show)
            } label: {
                FolderRowLabel(symbol: "arrow.right", name: String(localized: "Go to \(path.path)"), detail: "", busy: files.opening == Data(path.path.utf8))
            }
            .modifier(FolderRowLook(id: "file-go"))
            .disabled(!host.canInteract)
        }
        if let found, found.query == listing.query {
            ForEach(found.rows) { row in
                self.row(row, line: found.line)
                    .onAppear {
                        guard row.id == found.rows.last?.id, found.taken < found.paths.count else { return }
                        Task { if let next = await files.find(in: listing, more: true, now: self.found) { self.found = next } }
                    }
            }
        }
        if waitsForNames {
            HStack(spacing: 12) {
                ProgressView().frame(width: 24)
                Text("Searching the project").foregroundStyle(Ink.secondary)
            }
            .modifier(FolderRowLook(id: "file-searching"))
        } else if let trouble = files.namesTrouble, files.names == nil, trouble != .offline {
            Text(verbatim: ProjectCopy.message(trouble)).font(.footnote).foregroundStyle(Ink.secondary)
                .modifier(FolderRowLook(id: "file-search-trouble"))
        } else if let missed = files.names?.missed, !missed.isEmpty, path == nil {
            Text(verbatim: RepositoryWords.notSearched(missed)).font(.footnote).foregroundStyle(Ink.secondary)
                .modifier(FolderRowLook(id: "file-search-missed"))
        }
    }

    /// No file here or in the project is named like what is typed.
    private var findsNothing: Bool {
        guard let found, !listing.query.isEmpty, found.query == listing.query else { return false }
        return found.rows.isEmpty && typedPath == nil && !waitsForNames
    }

    private var waitsForNames: Bool {
        files.hasProject && host.canInteract && files.names == nil && files.namesTrouble == nil
    }

    /// Words that are a whole path lead there, wherever it is.
    private var typedPath: (path: String, line: Int?)? {
        let words = listing.query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard words.hasPrefix("/") || words == "~" || words.hasPrefix("~/") else { return nil }
        guard let line = ProjectQuery(words).line, let end = words.lastIndex(of: ":") else { return (words, nil) }
        return (String(words[..<end]), line)
    }

    private func openFirst() {
        if let typed = typedPath, host.canInteract {
            files.go(to: typed.path, line: typed.line, from: listing, front: { front }, show)
        } else if let found, found.query == listing.query, let first = found.rows.first(where: reachable) {
            tap(first, line: found.line)
        }
    }

    private func find() async {
        guard !listing.query.isEmpty else {
            found = nil
            return
        }
        if let next = await files.find(in: listing, now: nil), next.query == listing.query { found = next }
    }

    // MARK: Rows

    private func row(_ file: FolderRow, line: Int? = nil, named start: String? = nil) -> some View {
        let draft = shelf.drafts.contains { SourceFile.same($0.whole, file.path) }
        let detail = [file.detail(), draft ? String(localized: "Draft") : ""].filter { !$0.isEmpty }.joined(separator: " · ")
        return Button {
            tap(file, line: line)
        } label: {
            FolderRowLabel(
                symbol: file.symbol, name: ReviewSource.visible(file.name), detail: ReviewSource.visible(detail),
                letter: files.letters[file.id], opens: file.kind == .folder, busy: files.opening == file.id)
        }
        .modifier(FolderRowLook(id: identifier(file, start)))
        .disabled(!reachable(file))
        .contextMenu { menu(file) }
    }

    private func identifier(_ file: FolderRow, _ start: String?) -> String {
        if file.kind == .folder { return "file-folder-" + file.name }
        let path = files.names?.file(at: file.path).map { $0.part.shown($0.path) } ?? file.name
        return (start ?? "project-file-") + path
    }

    private func draftRow(_ draft: ProjectDraft) -> some View {
        let folder = (draft.whole as NSString).deletingLastPathComponent
        let here = SourceFile.same(folder, listing.path)
        let place = here ? title(folder) : FolderPath.from(listing.path, folder) ?? host.abbreviate(folder)
        return Button {
            keepPlace()
            files.show(draft, line: nil, show)
        } label: {
            FolderRowLabel(
                symbol: "square.and.pencil", name: ReviewSource.visible(draft.name),
                detail: ReviewSource.visible(place) + " · " + FileWords.age(draft.written))
        }
        .modifier(FolderRowLook(id: "resume-file"))
        // Without the role that takes the row away before it was answered.
        .swipeActions(allowsFullSwipe: false) {
            Button("Discard Draft", systemImage: "trash") { discarding = draft }.tint(.red)
        }
        .contextMenu {
            Button("Copy Path", systemImage: "doc.on.doc") { copy(draft.whole) }
            Section {
                Button("Discard Draft", systemImage: "trash", role: .destructive) { discarding = draft }
            }
        }
        .askBeside(
            Text("Discard the draft of “\(draft.name)”?"),
            item: Binding(get: { discarding === draft ? draft : nil }, set: { discarding = $0 })
        ) { draft in
            Button("Discard Draft", role: .destructive) {
                draft.discard()
                files.discarded(draft)
            }
            .accessibilityIdentifier("project-discard-confirm")
        }
    }

    /// Offline, what is on this device still opens: drafts, and folders that
    /// were read.
    private func reachable(_ file: FolderRow) -> Bool {
        host.canInteract || shelf.draft(at: file.path) != nil
            || file.kind == .folder && files.listing(file.path).rows != nil
    }

    private func tap(_ file: FolderRow, line: Int? = nil) {
        if file.kind != .folder { keepPlace() }
        files.open(file, line: line, from: listing, front: { front }, show)
    }

    private func show(_ page: WorkPage) { stack.open(WorkRoute(page, terminal, on: host)) }

    @ViewBuilder private func menu(_ file: FolderRow) -> some View {
        Section {
            Button("Insert Path", systemImage: "text.insert") { insert(file.path) }.disabled(!files.canInsert)
            Button("Copy Path", systemImage: "doc.on.doc") { copy(file.path) }
        }
        if file.kind != .folder {
            Section {
                Button("Preview", systemImage: "eye") { files.bring(file, toSave: false, from: listing) }
                    .disabled(!canCarry || (file.size ?? 0) > FilesModel.lookLimit)
                Button("Save to Files…", systemImage: "square.and.arrow.down") { files.bring(file, toSave: true, from: listing) }
                    .disabled(!canCarry).accessibilityIdentifier("save-to-files")
            }
        }
    }

    private var canCarry: Bool { host.canInteract && files.transfer == nil }

    /// Puts a path where the person writes: in the chat's field as a file it
    /// is told of, at a Terminal's prompt, or in the field over its keys, as
    /// a word of the command.
    private func insert(_ path: String) {
        if terminal.showsChatView {
            let feed = terminal.chatFeed()
            let near = files.names?.file(at: path).map { $0.part.near($0.path) } ?? path
            let space = feed.draft.isEmpty || feed.draft.last?.isWhitespace == true ? "" : " "
            feed.draft += space + "@" + near + " "
            feed.typed()
            stack.close()
            return
        }
        do {
            let file = try AttachmentReference(name: FolderPath.name(path), path: path)
            if terminal.composing {
                terminal.draft = file.appending(to: terminal.draft)
            } else if !terminal.paste(file.quoted + " ") {
                throw BridgeFailure.disconnected
            }
            stack.close()
        } catch { files.issue = ProjectCopy.message(error) }
    }

    private func copy(_ path: String) {
        UIPasteboard.general.string = path
        files.notice = .copied
    }

    // MARK: Bar and foot

    private var add: some View {
        Menu {
            Section {
                Button("Upload File…", systemImage: "square.and.arrow.up") { browsing = true }
                    .accessibilityIdentifier("file-upload")
                Button("Photo…", systemImage: "photo") { picking = true }.accessibilityIdentifier("file-photo")
                Button("Paste Image from Clipboard", systemImage: "doc.on.clipboard") {
                    guard let image = UIPasteboard.general.image, let bytes = image.pngData() else { return }
                    files.stage { .image(try Attachment.image(bytes, named: "Clipboard")) }
                }
                .disabled(!UIPasteboard.general.hasImages)
            }
            .disabled(files.transfer != nil)
            Section {
                Button("New Text File…", systemImage: "doc.badge.plus") { files.make(.file) }
                Button("New Folder…", systemImage: "folder.badge.plus") { files.make(.folder) }
            }
        } label: {
            Label("Add", systemImage: "plus")
        }
        .disabled(!host.canInteract || listing.rows == nil)
        .accessibilityIdentifier("file-add")
        .modifier(
            UploadQuestions(
                host: host, terminal: terminal, listing: listing, asks: front && !listing.searching, beside: true,
                insert: insert))
    }

    private enum Line { case issue(String), large(FolderRow), away, notice(FilesModel.Notice) }

    private var line: Line? {
        if let issue = files.issue { return .issue(issue) }
        if let large = files.large { return .large(large) }
        // With nothing to show, the page itself says so.
        if !host.canInteract, listing.rows != nil || host.state == .dialing { return .away }
        return files.notice.map(Line.notice)
    }

    @ViewBuilder private var foot: some View {
        let transfer = files.transfer.flatMap { $0.shown ? $0 : nil }
        if transfer != nil || line != nil {
            VStack(spacing: Measure.gap) {
                if let transfer { TransferPlane(transfer: transfer) }
                switch line {
                case .issue(let words): NetLine(.failed, text: Text(verbatim: words)).accessibilityIdentifier("file-issue")
                case .large(let file):
                    NetLine(
                        .failed, text: Text("Too large to open here"),
                        actionTitle: Text("Save to Files…"), actionID: "file-large",
                        action: canCarry ? { files.bring(file, toSave: true, from: listing) } : nil)
                case .away: ComputerLine(host: host, id: "file-connect")
                case .notice(let notice): noticeLine(notice)
                case nil: EmptyView()
                }
            }
            .padding(.horizontal, Measure.margin).padding(.top, 6).padding(.bottom, Measure.gap)
        }
    }

    private func noticeLine(_ notice: FilesModel.Notice) -> some View {
        Group {
            switch notice {
            case .uploaded(let path):
                NoticeLine(
                    Text("\((path as NSString).lastPathComponent) uploaded"), actionTitle: Text("Insert Path"),
                    actionID: "file-insert", action: files.canInsert ? { insert(path) } : nil)
            case .copied: NoticeLine(Text("Copied"), undo: nil)
            case .discarded: NoticeLine(Text("Draft discarded"), undoID: "file-restore") { files.restore() }
            }
        }
        .task(id: notice) {
            let stays = notice == .copied ? NoticeLine.shown : NoticeLine.undone
            guard (try? await Task.sleep(for: stays)) != nil else { return }
            if files.notice == notice { files.notice = nil }
        }
    }

    /// The folder with no rows: read now, empty, or why it cannot be shown.
    @ViewBuilder private var state: some View {
        Group {
            if let trouble = listing.trouble {
                switch trouble {
                case .offline where host.state == .dialing || host.canInteract: ProgressView()
                case .offline:
                    ContentUnavailableView {
                        Label("\(fleet.computerName(host)) is not connected", systemImage: "wifi.slash")
                    } actions: {
                        Button("Connect") { fleet.connect(host) }.quietWay()
                            .accessibilityIdentifier("file-connect")
                    }
                case .tooMany:
                    ContentUnavailableView(
                        "Too many files to list", systemImage: "folder",
                        description: Text("Find one by its name, or go to its path.").foregroundStyle(Ink.secondary))
                case .gone:
                    ContentUnavailableView(
                        "This folder is no longer there", systemImage: "questionmark.folder",
                        description: Text(verbatim: host.abbreviate(listing.path)).foregroundStyle(Ink.secondary))
                case .closed(let reason):
                    ContentUnavailableView {
                        Label("This folder can’t be opened", systemImage: "folder.badge.minus")
                    } description: {
                        Text(verbatim: ProjectCopy.message(BridgeFailure.remote(reason))).foregroundStyle(Ink.secondary)
                    } actions: {
                        Button("Try Again") { Task { await files.read(listing) } }.quietWay()
                    }
                }
            } else if listing.rows == nil {
                ProgressView()
            } else if listing.hidden > 0 {
                ContentUnavailableView {
                    Label("Only hidden files here", systemImage: "eye.slash")
                } actions: {
                    Button(
                        String(
                            localized: "files.show.hidden", defaultValue: "Show Hidden Files",
                            comment: "A button, where a folder holds nothing else")
                    ) { files.hidden = true }.quietWay().accessibilityIdentifier("file-hidden")
                }
            } else {
                ContentUnavailableView("Empty folder", systemImage: "folder")
            }
        }
        .frame(maxWidth: .infinity, minHeight: max(180, room * 0.7))
        .listRowSeparator(.hidden).listRowBackground(Color.clear)
        .accessibilityIdentifier("file-state")
    }
}

/// A row's look: a sign, the name, and what is told of it under the name;
/// Git's letter, or the way on, at its end.
struct FolderRowLabel: View {
    let symbol: String
    let name: String
    let detail: String
    var letter: Character?
    /// A repository with changes.
    var changed = false
    var opens = false
    var busy = false
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .body) private var sign: CGFloat = 17

    var body: some View {
        HStack(spacing: 12) {
            // Within its column at the largest text too, beside the name.
            Image(systemName: symbol).font(.system(size: min(sign, 20))).foregroundStyle(.secondary)
                .frame(width: 24).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                NameOfFile(name)
                if !detail.isEmpty {
                    Text(verbatim: detail).font(.subheadline).foregroundStyle(Ink.secondary)
                        .lineLimit(size.isAccessibilitySize ? 3 : 1).truncationMode(.middle)
                }
            }
            Spacer(minLength: 4)
            if busy {
                ProgressView().controlSize(.small)
            } else {
                if let letter {
                    let new = letter == "A" || letter == "?"
                    Text(verbatim: String(letter)).font(.subheadline.monospaced())
                        .foregroundStyle(new ? Ink.added : letter == "D" ? Ink.removed : Ink.secondary)
                        .accessibilityLabel(new ? Text("New") : Text("Changed"))
                }
                if changed { ChangesDot() }
                if opens { WaySign() }
            }
        }
        // A folder's row is as tall as a touch asks, with nothing under its name.
        .frame(minHeight: 36).contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// A repository that has changes, in the lists of its files.
struct ChangesDot: View {
    static var words: String { String(localized: "Changed") }
    @ScaledMetric(relativeTo: .subheadline) private var size: CGFloat = 7

    var body: some View {
        Circle().fill(Ink.secondary).frame(width: min(size, 12), height: min(size, 12))
            .accessibilityLabel(Text(verbatim: Self.words))
    }
}

struct FolderRowLook: ViewModifier {
    let id: String

    func body(content: Content) -> some View {
        content.buttonStyle(.plain)
            .listRowInsets(EdgeInsets(top: 8, leading: Measure.margin, bottom: 8, trailing: Measure.margin))
            .listRowSeparator(.hidden, edges: .top)
            .listRowBackground(Color.clear)
            .accessibilityIdentifier(id)
    }
}

/// What a folder's page asks and shows of files on their way: where one is
/// uploaded, what became of it, and the system's own look at a file. Only
/// the page in front does.
private struct Transfers: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let listing: FolderListing
    let front: Bool
    let insert: (String) -> Void

    private var files: FilesModel { terminal.files }

    private func mine<T>(_ path: ReferenceWritableKeyPath<FilesModel, T?>) -> Binding<T?> {
        let files = files
        return Binding(get: { front ? files[keyPath: path] : nil }, set: { files[keyPath: path] = $0 })
    }

    func body(content: Content) -> some View {
        content
            .dropDestination(
                for: TransferredDocument.self, isEnabled: files.transfer == nil && host.canInteract && listing.rows != nil
            ) { documents, session in
                guard session.itemsCount == 1, documents.count == 1, let item = documents.first else {
                    files.issue = String(localized: "Drop one item at a time.")
                    return
                }
                switch item {
                case .file(let document): files.pending = .transferred(document)
                case .error(let reason): files.issue = reason
                }
            }
            .modifier(
                UploadQuestions(
                    host: host, terminal: terminal, listing: listing, asks: front && listing.searching, beside: false,
                    insert: insert))
            .sheet(item: mine(\.exporting), onDismiss: nil) { item in
                DownloadPicker(item: item) { files.exporting = nil }
                    .onDisappear { PassingFile.remove(item.source) }
            }
            .quickLookPreview(mine(\.looking))
            .onChange(of: files.looking) { old, _ in if let old { PassingFile.remove(old) } }
    }
}

/// Where a file chosen here is uploaded, and what to do with the path of one
/// no folder here shows: asked beside the button the file was chosen from.
/// While a search is shown the bar may hold no such button.
private struct UploadQuestions: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let listing: FolderListing
    let asks: Bool
    let beside: Bool
    let insert: (String) -> Void
    @Environment(Fleet.self) private var fleet

    private var files: FilesModel { terminal.files }

    func body(content: Content) -> some View {
        let upload = Text("Upload “\(files.pending?.name ?? "")”?")
        let about = files.pending.map { Text(verbatim: FileWords.size($0.size) + " · " + fleet.computerName(host)) }
        let path = files.uploaded.map { Text(verbatim: $0) }
        if beside {
            content.askBeside(upload, item: asked(\.pending), message: about, answers: places)
                .askBeside(Text("File uploaded"), item: asked(\.uploaded), message: path, answers: uses)
        } else {
            content.askInMiddle(upload, item: asked(\.pending), message: about, answers: places)
                .askInMiddle(Text("File uploaded"), item: asked(\.uploaded), message: path, answers: uses)
        }
    }

    private func asked<T>(_ path: ReferenceWritableKeyPath<FilesModel, T?>) -> Binding<T?> {
        let files = files
        return Binding(get: { asks ? files[keyPath: path] : nil }, set: { files[keyPath: path] = $0 })
    }

    @ViewBuilder private func places(_ file: PendingUpload) -> some View {
        Button("Upload to This Folder") { files.send(file, to: listing) }.disabled(listing.rows == nil)
            .accessibilityIdentifier("file-upload-here")
        Button("Upload to Private Folder") { files.send(file, to: nil) }
            .accessibilityIdentifier("file-upload-private")
    }

    @ViewBuilder private func uses(_ path: String) -> some View {
        Button("Insert Path") { insert(path) }.disabled(!files.canInsert)
        Button("Copy Path") { UIPasteboard.general.string = path }
    }
}

/// A file open over its folder, or over the session.
struct FilePage: View {
    let host: Computer
    let terminal: Terminal
    let id: UUID
    @Environment(Fleet.self) private var fleet
    @PageStack private var stack

    var body: some View {
        Group {
            if let draft = terminal.files.file(id) {
                ProjectEditor(terminal: terminal, host: host, draft: draft) {
                    terminal.files.discarded(draft)
                    stack.back(from: WorkRoute(.file(id), terminal, on: host))
                }
            } else {
                ContentUnavailableView("This file is no longer open", systemImage: "doc.text")
            }
        }
        .onDisappear {
            // Its session ended under it: what was written is still there.
            if host.terminals[terminal.id] == nil, let draft = terminal.files.file(id), draft.changed {
                host.notice = String(localized: "The session has ended. The draft of “\(draft.name)” is kept in Files.")
            }
            // The device folded, or the page was left: only then it goes.
            if !fleet.pages.contains(where: { $0.page == .file(id) }) { terminal.files.left(id) }
        }
    }
}
