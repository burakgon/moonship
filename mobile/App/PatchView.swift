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
    @State private var busy = false
    @State private var wrap = true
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
                } else if let version, !typeSize.isAccessibilitySize {
                    Text(verbatim: version.short).font(.subheadline.monospaced())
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
        if row.kind == .range { return AnyView(hunk(row)) }
        return AnyView(
            HStack(alignment: .firstTextBaseline, spacing: 9) {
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
            // The colour may go under the side of a cover display; the text ends before.
            .safeAreaPadding(.trailing)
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
                    : (row.kind == .deletion
                        ? Text("Original line \(row.number ?? 0)") : Text("Line \(row.number ?? 0)"))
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
                    Button("Send line to agent", systemImage: "text.bubble") { add(patch, index: row.id, whole: false) }
                    Button("Send change to agent", systemImage: "plus.bubble") {
                        add(patch, index: row.id, whole: true)
                    }
                }
            })
    }

    /// "@@ −1 +1 @@ fn draw" as a quiet divider: the function, or the line.
    private func hunk(_ row: ReviewPatch.Line) -> some View {
        let parts = row.text.components(separatedBy: "@@")
        let name = parts.count > 2 ? parts[2...].joined(separator: "@@").trimmingCharacters(in: .whitespaces) : ""
        let start =
            parts.count > 1
            ? parts[1].split(separator: " ").first { $0.hasPrefix("+") }.flatMap {
                Int($0.dropFirst().split(separator: ",").first ?? "")
            }
            : nil
        let label = !name.isEmpty ? name : start.map { String(localized: "Line \($0)") } ?? ""
        return HStack(spacing: 8) {
            Rectangle().fill(Ink.rule).frame(width: 14, height: 1)
            Text(verbatim: label).font(.caption.monospaced()).foregroundStyle(Ink.tertiary).lineLimit(1)
            Rectangle().fill(Ink.rule).frame(height: 1)
        }
        .padding(.horizontal, 12).padding(.top, row.id > 0 ? 14 : 4).padding(.bottom, 4)
        .safeAreaPadding(.trailing)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("diff-row-\(row.id)")
    }

    private func tools(_ patch: ReviewPatch) -> some View {
        let review = host.profile.mode == .moonship
        return HStack(spacing: 4) {
            if let index = selected, review {
                Button {
                    extend()
                } label: {
                    ToolIcon(name: "selection.pin.in.out", label: "Select lines")
                }
                .accessibilityIdentifier("review-extend").tint(extending ? Color.primary : Color.secondary)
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
                .tint(wrap ? Color.primary : .secondary)
                ShareLink(item: patch.original) { ToolIcon(name: "square.and.arrow.up", label: "Share patch") }
            }
            if review, let index = selected ?? patch.firstChange {
                Button {
                    add(patch, index: range?.lowerBound ?? index, whole: selected == nil, end: range?.upperBound)
                } label: {
                    Label("Send to agent", systemImage: "text.bubble").lineLimit(1)
                }
                .accessibilityIdentifier("draft-patch")
                .disabled(terminal.agent.sending || busy || extending)
            }
            Spacer(minLength: 0)
            if busy { ProgressView() }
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
            if let first = matches.first(where: { $0 >= patch.collapsibleHeader }) {
                reader.scrollTo(first, anchor: .center)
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
}
