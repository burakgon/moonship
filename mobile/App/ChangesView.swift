import MoonshipBridge
import SwiftUI

struct InspectorPatch: CustomStringConvertible {
    let id = UUID()
    let connection: UUID
    let repo: Repository
    let file: Change
    let staged: Bool
    let folder: String
    var description: String { id.uuidString }
}

struct ChangesView: View {
    let host: Computer
    let terminal: Terminal
    var inInspector = false
    @Environment(Fleet.self) private var fleet
    @State private var repo: Repository?
    @State private var query = ""
    @State private var failure: String?
    @State private var revision = UUID()
    @State private var folder = ""
    @State private var comparing: ReviewRevision?
    @State private var history = false
    @State private var approval: CommitTarget?
    @State private var committed: String?
    @State private var checkHistory = false

    var body: some View {
        Group {
            if let failure {
                VStack {
                    RetryNotice(error: failure) { refresh() }
                    if comparing != nil {
                        Button("Working tree", systemImage: "arrow.uturn.backward") { select(nil) }.padding()
                    }
                }
            } else if inInspector, let repo {
                inspector(repo)
            } else if let repo {
                let files =
                    query.isEmpty
                    ? repo.changes
                    : repo.changes.filter {
                        $0.path.localizedStandardContains(query) || $0.from?.localizedStandardContains(query) == true
                    }
                List {
                    Section {
                        Label {
                            VStack(alignment: .leading, spacing: 6) {
                                Text(verbatim: ReviewSource.visible(repo.branch)).font(.headline)
                                Text(verbatim: repo.root).font(.caption.monospaced()).foregroundStyle(.secondary)
                                    .lineLimit(2).truncationMode(.head).textSelection(.enabled)
                            }
                        } icon: {
                            Image(systemName: "arrow.triangle.branch")
                        }
                        if host.profile.mode == .moonship {
                            HStack {
                                Button("History", systemImage: "clock.arrow.circlepath") { history = true }
                                    .accessibilityIdentifier("review-history")
                                Spacer()
                                if repo.readOnly {
                                    Button("Working tree", systemImage: "arrow.uturn.backward") { select(nil) }
                                        .accessibilityIdentifier("review-working")
                                } else {
                                    commitButton(repo)
                                }
                            }.buttonStyle(.borderless).frame(minHeight: 44)
                            result
                        }
                    }
                    if repo.changes.isEmpty {
                        ContentUnavailableView(
                            "No changes", systemImage: "checkmark.circle",
                            description: repo.readOnly
                                ? Text("No files changed in this comparison.") : Text("The working tree is clean."))
                    } else if files.isEmpty {
                        EmptySearch("No matching changes", text: $query, id: "changes")
                    } else {
                        section(repo, files: files, staged: false)
                        section(repo, files: files, staged: true)
                    }
                }
                .listFilter("Filter changes", text: $query, id: "changes")
                .scrollDismissesKeyboard(.immediately)
                .refreshable { await reload() }
            } else {
                ProgressView()
            }
        }
        .sheetTitle("Changes")
        .sheet(isPresented: $history) {
            ChangeHistory(host: host, terminal: terminal, folder: folder, selected: comparing, choose: select)
        }
        .sheet(item: $approval) {
            refresh()
            if checkHistory {
                checkHistory = false
                history = true
            }
        } content: { target in
            CommitView(host: host, terminal: terminal, target: target) { summary in
                committed = summary
                checkHistory = summary == nil
            }
        }
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                ReviewNotesLink(host: host, terminal: terminal, folder: folder)
            }
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { refresh() }
            }
        }
        .onAppear { if folder.isEmpty { folder = terminal.facts.folder } }
        .onChange(of: host.online) { _, active in if active { refresh() } }
        .onChange(of: inInspector ? terminal.workspaceBranch : nil) { previous, branch in
            if previous != nil && branch != nil { refresh() }
        }
        .onChange(of: fleet.panel?.id) { _, active in
            if inInspector && active == nil { refresh() }
        }
        .task(id: revision) { await reload() }
    }

    @ViewBuilder private var result: some View {
        if let committed {
            Text(verbatim: committed).font(.subheadline.weight(.medium))
                .foregroundStyle(StatusInk.finished.color).accessibilityIdentifier("commit-success")
        }
    }

    @ViewBuilder private func commitButton(_ repo: Repository) -> some View {
        if host.profile.mode == .moonship && comparing == nil && !repo.readOnly
            && repo.changes.contains(where: \.staged)
        {
            Button("Commit staged", systemImage: "checkmark.circle") {
                committed = nil
                approval = CommitTarget(connection: host.connectionID, folder: folder, branch: terminal.workspaceBranch)
            }
            .disabled(!host.canInteract || folder.isEmpty || !folder.utf8.elementsEqual(terminal.facts.folder.utf8))
            .accessibilityIdentifier("commit-open")
        }
    }

    private func inspector(_ repo: Repository) -> some View {
        VStack(spacing: 0) {
            HStack(spacing: 0) {
                Text(verbatim: ReviewSource.visible(repo.branch))
                    .font(.subheadline.weight(.medium)).lineLimit(1).truncationMode(.middle)
                    .padding(.leading, 12)
                Spacer(minLength: 0)
                DeskButton(title: "Refresh", symbol: "arrow.clockwise", id: "inspector-refresh", action: refresh)
                DeskButton(title: "Changes", symbol: "arrow.up.forward.square", id: "inspector-review") {
                    fleet.panel = .changes(host.id, terminal.id)
                }
            }
            List {
                result
                commitButton(repo)
                if repo.changes.isEmpty {
                    Label("No changes", systemImage: "checkmark.circle").foregroundStyle(.secondary)
                }
                ForEach([false, true], id: \.self) { staged in
                    let files = repo.changes.filter { staged ? $0.staged : $0.modified }
                    if !files.isEmpty {
                        Section(staged ? "Staged" : "Working tree") {
                            ForEach(files) { file in
                                Button {
                                    let target = InspectorPatch(
                                        connection: host.connectionID, repo: repo, file: file,
                                        staged: staged, folder: folder)
                                    fleet.panel = .patch(host.id, terminal.id, target)
                                } label: {
                                    HStack(spacing: 8) {
                                        let code = (staged ? file.status.first : file.status.last) ?? "?"
                                        Text(verbatim: String(code)).font(.caption.monospaced().bold())
                                            .foregroundStyle(
                                                code == "D" ? StatusInk.error.color : StatusInk.working.color)
                                        Text(verbatim: ReviewSource.visible(file.path))
                                            .lineLimit(2).truncationMode(.middle)
                                        Spacer(minLength: 0)
                                    }.frame(minHeight: 44).contentShape(.rect)
                                }
                                .accessibilityIdentifier(
                                    (staged ? "inspector-staged-" : "inspector-working-") + file.path
                                )
                                .listRowSeparator(.hidden).listRowBackground(Color.clear)
                                .listRowInsets(.init(top: 0, leading: 10, bottom: 0, trailing: 8))
                            }
                        }
                    }
                }
            }
            .font(.subheadline).listStyle(.plain).scrollContentBackground(.hidden)
            .listSectionSpacing(.compact)
            .refreshable { await reload() }
        }
    }

    @ViewBuilder private func section(_ repo: Repository, files: [Change], staged: Bool) -> some View {
        let matches = files.filter { staged ? $0.staged : $0.modified }
        if !matches.isEmpty {
            Section {
                ForEach(matches) { file in
                    NavigationLink {
                        PatchView(
                            host: host, terminal: terminal, repo: repo, file: file, staged: staged,
                            folder: folder, version: comparing, refresh: refresh)
                    } label: {
                        HStack(spacing: 12) {
                            let code = (staged ? file.status.first : file.status.last) ?? "?"
                            Text(verbatim: String(code)).font(.system(.caption, design: .monospaced, weight: .bold))
                                .foregroundStyle(
                                    code == "D"
                                        ? StatusInk.error.color : code == "A" ? StatusInk.finished.color : .accentColor
                                )
                                .frame(width: 26, height: 26).background(.quinary, in: .rect(cornerRadius: 7))
                            VStack(alignment: .leading, spacing: 3) {
                                Text(verbatim: (file.path as NSString).lastPathComponent)
                                    .lineLimit(1).truncationMode(.middle)
                                if let from = file.from {
                                    Text(verbatim: "\(from) → \(file.path)").font(.caption).foregroundStyle(.secondary)
                                } else if file.path.contains("/") {
                                    Text(verbatim: (file.path as NSString).deletingLastPathComponent)
                                        .font(.caption).lineLimit(1).truncationMode(.head).foregroundStyle(.secondary)
                                }
                            }
                            let source = ReviewSource(file.path, staged: staged, version: comparing?.id)
                            let count = terminal.review.notes(in: folder).count { $0.source == source }
                            if count > 0 {
                                Spacer(minLength: 0)
                                Label(String(count), systemImage: "text.bubble").font(.subheadline)
                                    .foregroundStyle(Color.accentColor)
                            }
                        }.frame(minHeight: 40)
                    }
                }
            } header: {
                HStack {
                    if repo.readOnly {
                        Text("Changed files")
                    } else if staged {
                        Text("Staged")
                    } else {
                        Text("Working tree")
                    }
                    Spacer()
                    Text(matches.count, format: .number)
                }
            }
        }
    }
    private func select(_ revision: ReviewRevision?) {
        committed = nil
        repo = nil
        failure = nil
        comparing = revision
        query = ""
        refresh()
    }
    private func refresh() { revision = UUID() }
    private func reload() async {
        let token = revision
        failure = nil
        do {
            guard host.online, host.terminals[terminal.id] === terminal else { throw BridgeFailure.disconnected }
            let path = folder.isEmpty ? terminal.facts.folder : folder
            let result: Repository
            if let comparing {
                guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                result = try await bridge.compare(comparing, terminal: terminal.id, in: path)
                guard host.bridge === bridge else { throw BridgeFailure.disconnected }
            } else if host.directDestination != nil {
                guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                result = try await bridge.repository(terminal: terminal.id, in: path)
                guard host.bridge === bridge else { throw BridgeFailure.disconnected }
            } else {
                guard let session = host.ssh else { throw BridgeFailure.disconnected }
                result = try await session.repository(in: path)
                guard session === host.ssh else { throw BridgeFailure.disconnected }
            }
            guard token == revision, !Task.isCancelled, host.terminals[terminal.id] === terminal else { return }
            repo = result
        } catch { if token == revision && !Task.isCancelled { failure = error.localizedDescription } }
    }
}

struct PatchView: View {
    let host: Computer
    let terminal: Terminal
    let repo: Repository
    let file: Change
    let staged: Bool
    let folder: String
    let version: ReviewRevision?
    let refresh: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var patch: ReviewPatch?
    @State private var reviewed: ReviewedChange?
    @State private var selected: Int?
    @State private var range: ClosedRange<Int>?
    @State private var extending = false
    @State private var editing: ReviewComment?
    @State private var finding = false
    @State private var query = ""
    @State private var hits: [Int] = []
    @State private var hit = 0
    @State private var scanning = false
    @FocusState private var searching: Bool
    private var source: ReviewSource { ReviewSource(file.path, staged: staged, version: version?.id) }
    private var area: String? { repo.readOnly ? repo.branch : nil }
    @State private var failure: String?
    @State private var revision = UUID()
    @State private var pending = false
    @State private var busy = false
    @State private var wrap = true
    @State private var showHeader = false
    @State private var issue: String?

    var body: some View {
        Group {
            if let failure {
                RetryNotice(error: failure) { revision = UUID() }
            } else if let patch {
                ScrollViewReader { reader in
                    ScrollView(wrap ? .vertical : [.vertical, .horizontal]) {
                        LazyVStack(alignment: .leading, spacing: 0) {
                            let header = patch.collapsibleHeader
                            if header > 0 {
                                DisclosureGroup("Patch details", isExpanded: $showHeader) {
                                    ForEach(patch.lines.prefix(header)) { row in line(row, patch: patch) }
                                }
                                .font(.subheadline).foregroundStyle(.secondary)
                                .padding(.horizontal, 12).frame(minHeight: 44)
                                .accessibilityIdentifier("patch-details")
                            }
                            ForEach(patch.lines.dropFirst(header)) { row in
                                line(row, patch: patch)
                            }
                        }.padding(.vertical, 8)
                        if patch.lines.isEmpty {
                            ContentUnavailableView("Empty file", systemImage: "doc")
                        }
                    }
                    .background(theme.backdrop)
                    .scrollDismissesKeyboard(.immediately)
                    .task(id: query) { await search(patch, reader: reader) }
                    .safeAreaInset(edge: .top, spacing: 0) { summary(patch, reader: reader) }
                    .safeAreaInset(edge: .bottom, spacing: 0) { tools(patch) }
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle((file.path as NSString).lastPathComponent).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if !terminal.raw && !repo.readOnly && version == nil {
                ToolbarItem(placement: .primaryAction) {
                    NavigationLink {
                        ProjectPicker(
                            host: host, terminal: terminal,
                            initial: ProjectTarget(
                                path: file.path, root: repo.root, folder: folder,
                                line: selected.flatMap { patch?.lines[$0].after } ?? 1))
                    } label: {
                        Label("Open working file", systemImage: "doc.text")
                    }.disabled(busy).accessibilityIdentifier("patch-open-file")
                }
            }
            ToolbarItem(placement: .primaryAction) {
                ReviewNotesLink(host: host, terminal: terminal, folder: folder)
            }
            ToolbarItem(placement: .primaryAction) {
                Button(finding ? "Close search" : "Find in patch", systemImage: finding ? "xmark" : "magnifyingglass") {
                    finding.toggle()
                    searching = finding
                    if !finding { query = "" }
                }.keyboardShortcut("f").disabled(patch == nil).accessibilityIdentifier("patch-search")
            }
        }
        .sheet(item: $editing) { item in
            ReviewEditor(item, book: terminal.review, folder: folder)
        }
        .confirmationDialog(staged ? "Unstage this file?" : "Stage this file?", isPresented: $pending) {
            Button(staged ? "Unstage" : "Stage") { stage() }
            Button("Cancel", role: .cancel) {}
        } message: {
            Text(verbatim: file.path)
        }
        .alert("Changes", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
        .task(id: revision) {
            failure = nil
            selected = nil
            range = nil
            extending = false
            patch = nil
            reviewed = nil
            showHeader = false
            do {
                guard host.canInteract, host.terminals[terminal.id] === terminal else {
                    throw BridgeFailure.disconnected
                }
                let result: ReviewPatch
                let preview: ReviewedChange?
                if repo.usesBridge {
                    guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                    let value = try await bridge.preview(file, in: repo)
                    // The host sends a full unified diff, including for new files.
                    result = try await Self.parse(value.text, untracked: false)
                    guard bridge === host.bridge else { throw BridgeFailure.disconnected }
                    preview = value
                } else {
                    guard let session = host.ssh else { throw BridgeFailure.disconnected }
                    let text = try await session.patch(file, in: repo, staged: staged)
                    result = try await Self.parse(text, untracked: file.untracked)
                    guard session === host.ssh else { throw BridgeFailure.disconnected }
                    preview = nil
                }
                try Task.checkCancellation()
                guard host.terminals[terminal.id] === terminal else { throw BridgeFailure.disconnected }
                reviewed = preview
                patch = result
            } catch { if !Task.isCancelled { failure = error.localizedDescription } }
        }
    }

    @concurrent private static func parse(_ text: String, untracked: Bool) async throws -> ReviewPatch {
        try ReviewPatch(text, untracked: untracked)
    }

    @ViewBuilder private func summary(_ patch: ReviewPatch, reader: ScrollViewProxy) -> some View {
        if finding {
            findBar(reader: reader)
        } else if extending {
            HStack {
                Text("Tap the last line").font(.subheadline.weight(.medium))
                Spacer()
                Button("Cancel") { extending = false }.frame(minHeight: 44)
            }.padding(.horizontal, 16).background(.bar)
        } else {
            HStack(spacing: 12) {
                HStack(spacing: 10) {
                    Text(verbatim: "+\(patch.additions)").foregroundStyle(StatusInk.finished.color)
                    Text(verbatim: "−\(patch.deletions)").foregroundStyle(StatusInk.error.color)
                }.font(.system(.subheadline, design: .monospaced, weight: .semibold))
                Spacer(minLength: 2)
                if patch.ranges.count > 1 {
                    Button {
                        jump(patch, forward: false, reader: reader)
                    } label: {
                        ToolIcon(name: "chevron.up", label: "Previous change")
                    }
                    Button {
                        jump(patch, forward: true, reader: reader)
                    } label: {
                        ToolIcon(name: "chevron.down", label: "Next change")
                    }
                } else if !typeSize.isAccessibilitySize {
                    if let version {
                        Text(verbatim: version.short).font(.subheadline.monospaced())
                    } else if staged {
                        Text("Staged")
                    } else {
                        Text("Working tree")
                    }
                }
            }
            .font(.subheadline).foregroundStyle(.secondary)
            .padding(.horizontal, 16).frame(minHeight: 44)
            .background(.bar)
        }
    }

    private func jump(_ patch: ReviewPatch, forward: Bool, reader: ScrollViewProxy) {
        let position = selected ?? patch.firstChange ?? 0
        let current = patch.ranges.lastIndex(where: { $0 <= position }) ?? 0
        let next = (current + (forward ? 1 : -1) + patch.ranges.count) % patch.ranges.count
        let start = patch.ranges[next]
        let end = next + 1 < patch.ranges.count ? patch.ranges[next + 1] : patch.lines.endIndex
        selected = patch.lines[start..<end].first { $0.kind == .addition || $0.kind == .deletion }?.id
        range = nil
        extending = false
        reader.scrollTo(start, anchor: .top)
    }

    private func line(_ row: ReviewPatch.Line, patch: ReviewPatch) -> some View {
        let active = range?.contains(row.id) ?? (selected == row.id)
        let marked = terminal.review.notes(in: folder).first {
            $0.source == source && $0.fingerprint == patch.fingerprint && $0.range.lowerBound == row.id
        }
        let matched = hits.indices.contains(hit) && hits[hit] == row.id
        let color = ink(row.kind)
        let number = row.number.map(String.init) ?? ""
        return HStack(alignment: .firstTextBaseline, spacing: 9) {
            if row.number != nil {
                Text(verbatim: number)
                    .font(.system(.caption2, design: .monospaced, weight: .semibold))
                    .foregroundStyle(active ? theme.tint : .secondary).lineLimit(1)
                    .frame(minWidth: CGFloat(max(2, patch.numberWidth)) * 7, alignment: .trailing)
                    .accessibilityHidden(true)
            }
            if marked != nil {
                Image(systemName: "text.bubble.fill").font(.caption).foregroundStyle(Color.accentColor)
                    .accessibilityLabel("Review notes")
            }
            text(row)
                .font(.system(row.number == nil ? .caption : .footnote, design: .monospaced))
                .foregroundStyle(row.kind == .range ? theme.tint : row.number == nil ? theme.muted : Color.primary)
                .fixedSize(horizontal: !wrap, vertical: true)
        }
        .padding(.vertical, row.number == nil ? 3 : 5)
        .padding(.horizontal, 12)
        .contentMargins(for: .container, edges: .trailing)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(matched ? Color.yellow.opacity(0.23) : active ? theme.tint.opacity(0.22) : color.opacity(0.13))
        .overlay(alignment: .leading) { (active ? theme.tint : color).frame(width: 3) }
        .contentShape(.rect)
        .onTapGesture {
            guard row.number != nil else { return }
            searching = false
            if extending, let selected {
                do {
                    range = try patch.selection(selected, through: row.id)
                    extending = false
                } catch { issue = error.localizedDescription }
            } else {
                selected = active ? nil : row.id
                range = nil
            }
        }
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("diff-row-\(row.id)")
        .accessibilityAddTraits(active ? .isSelected : [])
        .accessibilityValue(
            row.number == nil
                ? Text("")
                : (row.kind == .deletion ? Text("Original line \(row.number ?? 0)") : Text("Line \(row.number ?? 0)"))
        )
        .contextMenu {
            Button("Copy line", systemImage: "doc.on.doc") { UIPasteboard.general.string = row.text }
            if row.number != nil, host.profile.mode == .moonship {
                if let marked {
                    Button("Edit note", systemImage: "pencil") { editing = marked }
                }
                Button("Add note", systemImage: "plus.bubble") { comment(patch, start: row.id, end: row.id) }
                Button("Select lines", systemImage: "selection.pin.in.out") {
                    selected = row.id
                    extend()
                }
                Button("Add line to draft", systemImage: "text.bubble") { add(patch, index: row.id, whole: false) }
                Button("Add change to draft", systemImage: "plus.bubble") { add(patch, index: row.id, whole: true) }
            }
        }
    }

    private func tools(_ patch: ReviewPatch) -> some View {
        let review = host.profile.mode == .moonship
        let focused = review && selected != nil
        return HStack(spacing: 4) {
            if let index = selected, review {
                Button {
                    extend()
                } label: {
                    ToolIcon(name: "selection.pin.in.out", label: "Select lines")
                }
                .accessibilityIdentifier("review-extend").tint(extending ? Color.primary : Color.accentColor)
                Button {
                    comment(patch, start: range?.lowerBound ?? index, end: range?.upperBound ?? index)
                } label: {
                    Label("Add note", systemImage: "plus.bubble").lineLimit(1)
                }
                .prominentAction().disabled(extending || busy)
                .accessibilityIdentifier("review-add")
            } else {
                Button {
                    wrap.toggle()
                } label: {
                    ToolIcon(name: "text.line.last.and.arrowtriangle.forward", label: "Wrap lines")
                }
                .tint(wrap ? Color.accentColor : .secondary)
                ShareLink(item: patch.original) { ToolIcon(name: "square.and.arrow.up", label: "Share patch") }
            }
            if review, let index = selected ?? patch.firstChange {
                Button {
                    add(patch, index: range?.lowerBound ?? index, whole: selected == nil, end: range?.upperBound)
                } label: {
                    ToolIcon(
                        name: "text.bubble",
                        label: range != nil
                            ? "Add selection to draft" : selected == nil ? "Add change to draft" : "Add line to draft")
                }
                .accessibilityIdentifier("draft-patch")
                .disabled(terminal.agent.sending || busy || extending)
            }
            Spacer(minLength: 0)
            if busy { ProgressView() }
            if !repo.readOnly && !extending {
                Button {
                    pending = true
                } label: {
                    if focused {
                        stageLabel.labelStyle(.iconOnly).frame(minWidth: 24, minHeight: 28)
                    } else {
                        ViewThatFits(in: .horizontal) {
                            stageLabel.fixedSize()
                            stageLabel.labelStyle(.iconOnly)
                        }
                    }
                }.buttonStyle(.bordered).disabled(!host.canInteract || busy)
            }
        }
        .padding(.horizontal, 10).frame(minHeight: 56).background(.bar)
    }

    private func extend() {
        range = nil
        extending.toggle()
        finding = false
        query = ""
    }

    private func comment(_ patch: ReviewPatch, start: Int, end: Int) {
        do {
            let span = try patch.selection(start, through: end)
            let quote = try patch.excerpt(
                at: start, file: file.path, staged: staged, wholeChange: false,
                through: end, revision: area)
            editing =
                terminal.review.notes(in: folder).first {
                    $0.source == source && $0.fingerprint == patch.fingerprint && $0.range == span
                } ?? ReviewComment(source: source, fingerprint: patch.fingerprint, range: span, quote: quote)
        } catch { issue = error.localizedDescription }
    }

    private func findBar(reader: ScrollViewProxy) -> some View {
        HStack(spacing: 0) {
            TextField("Find in patch", text: $query).literalInput().focused($searching)
                .submitLabel(.search).onSubmit { move(1, reader: reader) }
                .onAppear { searching = true }
                .accessibilityIdentifier("patch-query")
            if scanning {
                ProgressView().controlSize(.small)
            } else if !query.isEmpty {
                Text(verbatim: hits.isEmpty ? "0" : "\(hit + 1)/\(hits.count)")
                    .font(.footnote.monospacedDigit()).foregroundStyle(.secondary)
                    .accessibilityIdentifier("patch-count")
                    .accessibilityLabel(hits.isEmpty ? Text("No results") : Text("Line \(hit + 1) of \(hits.count)"))
            }
            Group {
                Button {
                    move(-1, reader: reader)
                } label: {
                    ToolIcon(name: "chevron.up", label: "Previous match")
                }.accessibilityIdentifier("patch-prev")
                Button {
                    move(1, reader: reader)
                } label: {
                    ToolIcon(name: "chevron.down", label: "Next match")
                }.accessibilityIdentifier("patch-next")
            }.disabled(hits.isEmpty || scanning)
        }
        .padding(.leading, 16).padding(.trailing, 4).frame(minHeight: 48)
        .background(.bar)
    }

    private func move(_ by: Int, reader: ScrollViewProxy) {
        guard !hits.isEmpty else { return }
        hit = (hit + by + hits.count) % hits.count
        reader.scrollTo(hits[hit], anchor: .center)
    }

    private func search(_ patch: ReviewPatch, reader: ScrollViewProxy) async {
        let phrase = query
        hits = []
        hit = 0
        scanning = !phrase.isEmpty
        guard scanning else { return }
        do {
            try await Task.sleep(for: .milliseconds(90))
            let matches = try await patch.matches(in: phrase)
            guard !Task.isCancelled, query == phrase else { return }
            scanning = false
            hits = matches
            if let first = matches.first {
                if first < patch.collapsibleHeader {
                    showHeader = true
                    await Task.yield()
                }
                if !Task.isCancelled { reader.scrollTo(first, anchor: .center) }
            }
        } catch {}
    }

    private func text(_ line: ReviewPatch.Line) -> Text {
        guard finding, !query.isEmpty, !scanning,
            let found = line.text.range(of: query, options: [.caseInsensitive, .diacriticInsensitive])
        else {
            return Text(verbatim: line.text.isEmpty ? " " : line.text)
        }
        var marked = AttributedString(line.text)
        if let range = Range(found, in: marked) {
            marked[range].backgroundColor = .yellow.opacity(0.85)
            marked[range].foregroundColor = .black
        }
        return Text(marked)
    }

    @ViewBuilder private var stageLabel: some View {
        if staged {
            Label("Unstage file", systemImage: "minus.circle")
        } else {
            Label("Stage file", systemImage: "plus.circle")
        }
    }

    private func add(_ patch: ReviewPatch, index: Int, whole: Bool, end: Int? = nil) {
        do {
            guard host.terminals[terminal.id] === terminal, host.profile.mode == .moonship else {
                throw BridgeFailure.disconnected
            }
            guard folder.utf8.elementsEqual(terminal.facts.folder.utf8) else {
                throw BridgeFailure.remote(
                    String(localized: "Terminal folder changed. Reopen Changes from the terminal."))
            }
            let excerpt = try patch.excerpt(
                at: index, file: file.path, staged: staged, wholeChange: whole,
                through: end, revision: area)
            try terminal.agent.appendReview(excerpt)
            fleet.panel = .send(host.id, terminal.id)
        } catch { issue = error.localizedDescription }
    }

    private func ink(_ kind: ReviewPatch.Kind) -> Color {
        switch kind {
        case .range: theme.tint
        case .addition: StatusInk.finished.color
        case .deletion: StatusInk.error.color
        default: .clear
        }
    }

    private func stage() {
        guard let patch, !busy, !repo.readOnly else { return }
        busy = true
        let approval = reviewed
        Task {
            defer { busy = false }
            do {
                guard host.canInteract, host.terminals[terminal.id] === terminal else {
                    throw BridgeFailure.disconnected
                }
                if repo.usesBridge {
                    guard let approval, let bridge = host.bridge, patch.matches(approval.text) else {
                        throw BridgeFailure.disconnected
                    }
                    try await bridge.apply(approval)
                } else {
                    guard let session = host.ssh else { throw BridgeFailure.disconnected }
                    let latest = try await session.patch(file, in: repo, staged: staged)
                    guard patch.matches(latest) else {
                        revision = UUID()
                        throw BridgeFailure.remote(
                            String(localized: "The file changed. Review the latest version first."))
                    }
                    guard session === host.ssh, host.canInteract, host.terminals[terminal.id] === terminal else {
                        throw BridgeFailure.disconnected
                    }
                    try await session.setStaged(!staged, file: file, in: repo)
                }
                dismiss()
                refresh()
            } catch {
                if repo.usesBridge {
                    revision = UUID()
                    refresh()
                }
                issue = error.localizedDescription
            }
        }
    }
}
