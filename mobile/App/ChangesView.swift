import MoonshipBridge
import SwiftUI

struct ChangesView: View {
    let host: Computer
    let terminal: Terminal
    @State private var repo: Repository?
    @State private var query = ""
    @State private var failure: String?
    @State private var revision = UUID()
    @State private var folder = ""

    var body: some View {
        Group {
            if let failure {
                RetryNotice(error: failure) { refresh() }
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
                                Text(verbatim: repo.branch).font(.headline)
                                Text(verbatim: repo.root).font(.caption.monospaced()).foregroundStyle(.secondary)
                                    .lineLimit(2).truncationMode(.head).textSelection(.enabled)
                            }
                        } icon: {
                            Image(systemName: "arrow.triangle.branch")
                        }
                    }
                    if repo.changes.isEmpty {
                        ContentUnavailableView(
                            "No changes", systemImage: "checkmark.circle",
                            description: Text("The working tree is clean."))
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
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("Refresh", systemImage: "arrow.clockwise") { refresh() }
            }
        }
        .onAppear { if folder.isEmpty { folder = terminal.facts.folder } }
        .onChange(of: host.online) { _, active in if active { refresh() } }
        .task(id: revision) { await reload() }
    }

    @ViewBuilder private func section(_ repo: Repository, files: [Change], staged: Bool) -> some View {
        let matches = files.filter { staged ? $0.staged : $0.modified }
        if !matches.isEmpty {
            Section {
                ForEach(matches) { file in
                    NavigationLink {
                        PatchView(
                            host: host, terminal: terminal, repo: repo, file: file, staged: staged, refresh: refresh)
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
                        }.frame(minHeight: 40)
                    }
                }
            } header: {
                HStack {
                    if staged { Text("Staged") } else { Text("Working tree") }
                    Spacer()
                    Text(matches.count, format: .number)
                }
            }
        }
    }
    private func refresh() { revision = UUID() }
    private func reload() async {
        let token = revision
        failure = nil
        do {
            guard host.online, host.terminals[terminal.id] === terminal else { throw BridgeFailure.disconnected }
            let path = folder.isEmpty ? terminal.facts.folder : folder
            let result: Repository
            if host.directDestination != nil {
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

private struct PatchView: View {
    let host: Computer
    let terminal: Terminal
    let repo: Repository
    let file: Change
    let staged: Bool
    let refresh: () -> Void
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var typeSize
    @State private var patch: ReviewPatch?
    @State private var reviewed: ReviewedChange?
    @State private var selected: Int?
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
                    .safeAreaInset(edge: .top, spacing: 0) { summary(patch, reader: reader) }
                    .safeAreaInset(edge: .bottom, spacing: 0) { tools(patch) }
                }
            } else {
                ProgressView()
            }
        }
        .navigationTitle((file.path as NSString).lastPathComponent).navigationBarTitleDisplayMode(.inline)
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

    private func summary(_ patch: ReviewPatch, reader: ScrollViewProxy) -> some View {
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
                if staged { Text("Staged") } else { Text("Working tree") }
            }
        }
        .font(.subheadline).foregroundStyle(.secondary)
        .padding(.horizontal, 16).frame(minHeight: 44)
        .background(.bar)
    }

    private func jump(_ patch: ReviewPatch, forward: Bool, reader: ScrollViewProxy) {
        let position = selected ?? patch.firstChange ?? 0
        let current = patch.ranges.lastIndex(where: { $0 <= position }) ?? 0
        let next = (current + (forward ? 1 : -1) + patch.ranges.count) % patch.ranges.count
        let start = patch.ranges[next]
        let end = next + 1 < patch.ranges.count ? patch.ranges[next + 1] : patch.lines.endIndex
        selected = patch.lines[start..<end].first { $0.kind == .addition || $0.kind == .deletion }?.id
        reader.scrollTo(start, anchor: .top)
    }

    private func line(_ row: ReviewPatch.Line, patch: ReviewPatch) -> some View {
        let active = selected == row.id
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
            Text(verbatim: row.text.isEmpty ? " " : row.text)
                .font(.system(row.number == nil ? .caption : .footnote, design: .monospaced))
                .foregroundStyle(row.kind == .range ? theme.tint : row.number == nil ? theme.muted : Color.primary)
                .fixedSize(horizontal: !wrap, vertical: true)
        }
        .padding(.vertical, row.number == nil ? 3 : 5)
        .padding(.horizontal, 12)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(active ? theme.tint.opacity(0.22) : color.opacity(0.13))
        .overlay(alignment: .leading) { (active ? theme.tint : color).frame(width: 3) }
        .contentShape(.rect)
        .onTapGesture {
            guard row.number != nil else { return }
            selected = active ? nil : row.id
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
                Button("Add line to draft", systemImage: "text.bubble") { add(patch, index: row.id, whole: false) }
                Button("Add change to draft", systemImage: "plus.bubble") { add(patch, index: row.id, whole: true) }
            }
        }
    }

    private func tools(_ patch: ReviewPatch) -> some View {
        HStack(spacing: 4) {
            Button {
                wrap.toggle()
            } label: {
                ToolIcon(name: "text.line.last.and.arrowtriangle.forward", label: "Wrap lines")
            }
            .tint(wrap ? Color.accentColor : .secondary)
            ShareLink(item: patch.original) { ToolIcon(name: "square.and.arrow.up", label: "Share patch") }
            if host.profile.mode == .moonship, let index = selected ?? patch.firstChange {
                Button {
                    add(patch, index: index, whole: selected == nil)
                } label: {
                    ToolIcon(name: "text.bubble", label: selected == nil ? "Add change to draft" : "Add line to draft")
                }
                .accessibilityIdentifier("draft-patch")
                .disabled(terminal.agent.sending || busy)
            }
            Spacer(minLength: 0)
            if busy { ProgressView() }
            Button {
                pending = true
            } label: {
                ViewThatFits(in: .horizontal) {
                    stageLabel.fixedSize()
                    stageLabel.labelStyle(.iconOnly)
                }
            }.buttonStyle(.bordered).disabled(!host.canInteract || busy)
        }
        .padding(.horizontal, 10).frame(minHeight: 56).background(.bar)
    }

    @ViewBuilder private var stageLabel: some View {
        if staged {
            Label("Unstage file", systemImage: "minus.circle")
        } else {
            Label("Stage file", systemImage: "plus.circle")
        }
    }

    private func add(_ patch: ReviewPatch, index: Int, whole: Bool) {
        do {
            guard host.terminals[terminal.id] === terminal, host.profile.mode == .moonship else {
                throw BridgeFailure.disconnected
            }
            let excerpt = try patch.excerpt(at: index, file: file.path, staged: staged, wholeChange: whole)
            try terminal.agent.appendReview(excerpt)
            fleet.panel = .agents(host.id, terminal.id)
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
        guard let patch, !busy else { return }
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
