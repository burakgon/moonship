import MoonshipBridge
import SwiftUI

/// A file's changes as they were read together: one diff, or what is staged
/// of it and what is not, where it is staged in part.
struct FileDiff: Sendable {
    struct Half: Sendable {
        let staged: Bool
        let patch: ReviewPatch
        /// How many lines the half before it has.
        let offset: Int
        /// Its lines, without what Git says over them.
        let rows: [ReviewPatch.Line]
    }
    let halves: [Half]
    /// The line each run of changed lines begins with, over both halves.
    let changes: [Int]
    let added, removed: Int
    let numberWidth: Int
    /// Characters of its longest line, as far as one is shown.
    let longest: Int
    /// The branch and commit it was read in; none for the folder.
    let area: String?
    /// The repository beside the row's own that the file is in.
    let beside: ProjectRepository?
    /// Its two sides, where it is a picture that the computer can send.
    let picture: ChangedPicture?
    /// More of one line than this is no longer read, only laid out.
    static let shown = 2000

    init(
        _ read: [(staged: Bool, patch: ReviewPatch)], area: String? = nil, beside: ProjectRepository? = nil,
        picture: ChangedPicture? = nil
    ) {
        var halves = [Half]()
        var changes = [Int]()
        for (staged, patch) in read {
            let offset = halves.last.map { $0.offset + $0.patch.lines.count } ?? 0
            // Git's preamble is said in words; where there is nothing else, it stays.
            let told = !patch.ranges.isEmpty || !patch.about.isEmpty
            let rows = told ? patch.lines.filter { $0.kind != .header } : patch.lines
            var inside = false
            for line in patch.lines where line.kind != .note {
                let changed = line.kind == .addition || line.kind == .deletion
                if changed && !inside { changes.append(offset + line.id) }
                inside = changed
            }
            halves.append(Half(staged: staged, patch: patch, offset: offset, rows: rows))
        }
        self.halves = halves
        self.changes = changes
        self.area = area
        self.beside = beside
        self.picture = picture
        added = halves.reduce(0) { $0 + $1.patch.additions }
        removed = halves.reduce(0) { $0 + $1.patch.deletions }
        numberWidth = halves.map(\.patch.numberWidth).max() ?? 1
        longest = min(Self.shown, halves.lazy.flatMap(\.rows).map(\.text.utf8.count).max() ?? 0)
    }

    var about: [ReviewPatch.About] {
        halves.flatMap(\.patch.about).reduce(into: []) { if !$0.contains($1) { $0.append($1) } }
    }
    var isEmpty: Bool { halves.allSatisfy(\.rows.isEmpty) }

    func half(of row: Int) -> Half? { halves.last { $0.offset <= row } }

    /// The lines a note is on, as rows of the page.
    func rows(of note: ReviewComment) -> ClosedRange<Int>? {
        guard note.placed, let half = halves.first(where: { $0.staged == note.source.staged }),
            half.patch.lines.indices.contains(note.range.upperBound)
        else { return nil }
        return half.offset + note.range.lowerBound...half.offset + note.range.upperBound
    }

    /// A note on the lines from one row to another of the same change.
    func note(_ first: Int, through last: Int, on path: String, of commit: ReviewRevision?) throws -> ReviewComment {
        guard let half = half(of: first), let end = self.half(of: last), half.staged == end.staged else {
            throw BridgeFailure.remote(String(localized: "Select lines within one change."))
        }
        let span = try half.patch.selection(first - half.offset, through: last - half.offset)
        return ReviewComment(
            source: ReviewSource(path, staged: half.staged, version: commit?.id, repository: beside?.id.key),
            commit: commit, range: span, anchor: half.patch.anchor(span), quote: try quote(span, of: half, on: path))
    }

    private func quote(_ span: ClosedRange<Int>, of half: Half, on path: String) throws -> String {
        try half.patch.excerpt(
            at: span.lowerBound, file: path, staged: half.staged, wholeChange: false, through: span.upperBound,
            revision: area)
    }

    /// Each note where its lines stand in this diff, and with their numbers
    /// here; one whose lines are gone keeps what it says of them.
    @concurrent func land(_ notes: [ReviewComment]) async -> [ReviewComment] {
        notes.map { note in
            var note = note
            // What was staged meanwhile, or taken out again, went to the other half.
            for half in halves.sorted(by: { a, _ in a.staged == note.source.staged }) {
                guard let span = half.patch.place(of: note.anchor) else { continue }
                note.source = note.source.half(staged: half.staged)
                note.range = span
                note.anchor = half.patch.anchor(span)
                note.quote = (try? quote(span, of: half, on: note.source.path)) ?? note.quote
                note.placed = true
                return note
            }
            note.placed = false
            return note
        }
    }

    /// The change is not there any more.
    struct Gone: Error {}

    /// Reads a file's changes from the computer: in the folder as it is now,
    /// or in a commit.
    @MainActor static func read(
        _ path: String, of commit: ReviewRevision?, in book: ChangesBook, on host: Computer
    ) async throws -> FileDiff {
        let beside = book.beside
        if let commit {
            let repo = try await book.list(of: commit)
            guard let file = repo.changes.first(where: { $0.path == path }) else { throw Gone() }
            return FileDiff(
                [(false, try await patch(file, false, in: repo, on: host))], area: repo.branch, beside: beside,
                picture: picture(path, in: repo, on: host))
        }
        // The list may be older than the file: then it is read again, once.
        if host.canInteract, let known = book.repo, let read = try? await halves(path, in: known, on: host) {
            return FileDiff(read, beside: beside, picture: picture(path, in: known, on: host))
        }
        try Task.checkCancellation()
        let repo = try await book.list()
        guard let read = try await halves(path, in: repo, on: host) else { throw Gone() }
        return FileDiff(read, beside: beside, picture: picture(path, in: repo, on: host))
    }

    /// A picture has two sides to look at. Staged in part it is shown as the last commit and the folder have it.
    @MainActor private static func picture(_ path: String, in repo: Repository, on host: Computer) -> ChangedPicture? {
        guard repo.usesBridge, PatchWords.isPicture(path) else { return nil }
        let rows = repo.changes.filter { $0.path == path }
        guard let last = rows.last else { return nil }
        let code = { (row: Change) in row.status.first { $0 != " " } }
        return ChangedPicture(
            path: path, isNew: rows.contains { $0.untracked || code($0) == "A" }, isGone: code(last) == "D"
        ) { after in
            guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
            // What is not staged was not known to the last commit, but to the index: the first row tells the name.
            return try await bridge.picture(after ? last : rows[0], after: after, in: repo)
        }
    }

    @MainActor private static func halves(
        _ path: String, in repo: Repository, on host: Computer
    ) async throws -> [(staged: Bool, patch: ReviewPatch)]? {
        let rows = repo.changes.filter { $0.path == path }
        guard !rows.isEmpty else { return nil }
        // Over SSH one row says both; a Moonship computer sends one of each.
        let halves = rows.flatMap { row in
            [(row, true)].filter { $0.0.staged } + [(row, false)].filter { $0.0.modified || $0.0.untracked }
        }
        var read = [(staged: Bool, patch: ReviewPatch)]()
        for (row, staged) in halves.sorted(by: { a, b in a.1 && !b.1 }) {
            read.append((staged, try await patch(row, staged, in: repo, on: host)))
        }
        return read
    }

    @MainActor private static func patch(
        _ file: Change, _ staged: Bool, in repo: Repository, on host: Computer
    ) async throws -> ReviewPatch {
        do {
            if repo.usesBridge {
                guard let bridge = host.bridge else { throw BridgeFailure.disconnected }
                // The computer sends a whole diff, also for a new file.
                return try await parse(try await bridge.preview(file, in: repo).text, untracked: false)
            }
            guard let session = host.ssh else { throw BridgeFailure.disconnected }
            return try await parse(try await session.patch(file, in: repo, staged: staged), untracked: file.untracked)
        } catch let why as NoLines {
            // A picture has none, however large it is.
            guard why == .notText || PatchWords.isPicture(file.path) else { throw why }
            return try await parse(file.withoutLines(staged: staged), untracked: false)
        }
    }

    @concurrent private static func parse(_ text: String, untracked: Bool) async throws -> ReviewPatch {
        try ReviewPatch(text, untracked: untracked)
    }
}

/// Where the page of a diff stands: the rows in sight, kept apart from what
/// is drawn since they change with every step of a scroll, and the change
/// Previous or Next went to last, until a person scrolls.
@MainActor final class DiffPlace {
    var rows = [Int]()
    var change: Int?

    /// The change in front: the one gone to last, else the first in sight.
    func here(_ diff: FileDiff) -> Int? {
        if let change, diff.changes.indices.contains(change) { return diff.changes[change] }
        let top = rows.min() ?? 0
        let bottom = rows.max() ?? 0
        return diff.changes.first { $0 >= top && $0 <= bottom } ?? diff.changes.last { $0 <= top } ?? diff.changes.first
    }

    /// Goes to the next change, or the one before, and gives its first row.
    /// Past the last it begins again, and before the first at the end.
    func move(_ by: Int, in diff: FileDiff) -> Int? {
        guard !diff.changes.isEmpty else { return nil }
        let top = rows.min() ?? -1
        let next =
            if let change { change + by } else if by > 0 {
                diff.changes.firstIndex { $0 > top } ?? 0
            } else {
                diff.changes.lastIndex { $0 < top } ?? diff.changes.count - 1
            }
        let to = (next + diff.changes.count) % diff.changes.count
        change = to
        return diff.changes[to]
    }
}

/// The lines of a file's changes, over what happened to the file as a whole.
/// Long lines go on under themselves, or the page scrolls to their ends.
struct DiffLines<Items: View, Under: View>: View {
    let diff: FileDiff
    let path: String
    let wrap: Bool
    let place: DiffPlace
    /// The lines something is written on now.
    var noted: ClosedRange<Int>?
    /// What is looked for, and the line that holds the match in front.
    var found = ""
    var hit: Int?
    /// What a press on a line does, as VoiceOver says it.
    var hint: LocalizedStringKey?
    let press: (Int) -> Void
    @ViewBuilder let menu: (Int, ReviewPatch.Line) -> Items
    /// What stands under a line, and before the first for none.
    @ViewBuilder let under: (Int?) -> Under
    @ScaledMetric(relativeTo: .caption) private var letter: CGFloat = 7.4

    var body: some View {
        ScrollView(wrap ? .vertical : [.vertical, .horizontal]) {
            LazyVStack(alignment: .leading, spacing: 0) {
                under(nil)
                ForEach(diff.halves, id: \.offset) { half in
                    if diff.halves.count > 1 { title(half.staged) }
                    about(half)
                    ForEach(half.rows) { line in
                        let id = half.offset + line.id
                        row(line, id)
                        under(id)
                    }
                }
            }
            .frame(minWidth: wrap ? nil : CGFloat(diff.longest + diff.numberWidth + 6) * letter, alignment: .leading)
            .scrollTargetLayout().padding(.vertical, 6)
        }
        .onScrollTargetVisibilityChange(idType: Int.self, threshold: 0.1) { place.rows = $0 }
        .onScrollPhaseChange { _, phase in if phase == .interacting { place.change = nil } }
        .scrollDismissesKeyboard(.interactively)
    }

    private func title(_ staged: Bool) -> some View {
        HeadingWords(staged ? "Staged" : "Not staged")
            .padding(.horizontal, Measure.margin).padding(.top, 14).padding(.bottom, 2)
    }

    /// What happened to the file itself, over the lines it happened with.
    @ViewBuilder private func about(_ half: FileDiff.Half) -> some View {
        // A picture stands in the place of its lines, once for both halves.
        let sides = half.patch.about.contains(.binary) ? diff.picture : nil
        let words = PatchWords.about(half, path: path, seen: sides != nil)
        if let sides, half.offset == diff.halves.last?.offset {
            ChangedPictures(picture: sides)
        }
        if !words.isEmpty {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(words, id: \.self) { words in
                    Text(verbatim: words).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                }
            }
            .font(.subheadline)
            .padding(.horizontal, Measure.margin).padding(.top, diff.halves.count > 1 ? 4 : 10).padding(.bottom, 10)
        }
    }

    @ViewBuilder private func row(_ line: ReviewPatch.Line, _ id: Int) -> some View {
        if line.number == nil {
            Text(verbatim: line.text).font(.caption.monospaced()).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: !wrap, vertical: true)
                .padding(.horizontal, Measure.margin).padding(.vertical, line.kind == .range ? 8 : 3)
                .id(id).accessibilityIdentifier("diff-row-\(id)")
        } else {
            DiffRow(
                line: line, digits: diff.numberWidth, wrap: wrap, noted: noted?.contains(id) == true, found: found,
                hit: hit == id
            )
            .contentShape(.rect)
            .onTapGesture { press(id) }
            .contextMenu { menu(id, line) }
            .id(id)
            .accessibilityElement(children: .combine)
            .accessibilityIdentifier("diff-row-\(id)")
            .accessibilityAddTraits(hint == nil ? [] : .isButton)
            .accessibilityValue(
                line.kind == .deletion
                    ? Text("Original line \(String(line.number ?? 0))") : Text("Line \(String(line.number ?? 0))")
            )
            .accessibilityHint(hint.map { Text($0) } ?? Text(verbatim: ""))
        }
    }
}

/// From one change of a diff to the next, in the page's bar.
struct DiffJumps: ToolbarContent {
    let diff: FileDiff?
    let place: DiffPlace
    let reader: ScrollViewProxy

    var body: some ToolbarContent {
        ToolbarItemGroup(placement: .topBarTrailing) {
            Button("Previous Change", systemImage: "chevron.up") { jump(-1) }.disabled(still)
                .accessibilityIdentifier("diff-previous")
            Button("Next Change", systemImage: "chevron.down") { jump(1) }.disabled(still)
                .accessibilityIdentifier("diff-next")
        }
    }

    /// One change is in sight by itself: there is nowhere to go.
    private var still: Bool { (diff?.changes.count ?? 0) < 2 }

    private func jump(_ by: Int) {
        guard let row = diff.flatMap({ place.move(by, in: $0) }) else { return }
        withAnimation(.snappy) { reader.scrollTo(row, anchor: UnitPoint(x: 0, y: 0.2)) }
    }
}

/// One file's changes, pushed over the list it was opened from. A press on a
/// line opens a field for a note on it at the foot, with the line in sight
/// above; the notes go to the agent together. Everything else is in "…".
struct PatchView: View {
    let host: Computer
    let terminal: Terminal
    /// Which of the workspace's repositories it is about, where it has several.
    var repository: Data?
    let path: String
    /// The commit whose changes are shown; none for the folder as it is.
    var version: ReviewRevision?
    @State private var diff: FileDiff?
    @State private var failure: String?
    @State private var gone = false
    /// There is more of it than the computer sends.
    @State private var large = false
    @State private var reading = UUID()
    @State private var issue: String?
    @State private var said: String?
    @State private var handing: HandedWords?
    @State private var opened: ProjectTarget?
    /// The first line of those to select, while the last is asked for.
    @State private var selecting: Int?
    @State private var place = DiffPlace()
    @State private var finding = false
    @State private var query = ""
    @State private var hits: [Int]?
    @State private var hit = 0
    @AppStorage("diff-wrap") private var wrap = true
    @FocusState private var typing: Bool

    private var book: ChangesBook { host.projects.changes(of: terminal, on: host, in: repository) }
    private var source: ReviewSource {
        ReviewSource(path, staged: false, version: version?.id, repository: book.beside?.id.key)
    }
    private var takesNotes: Bool { host.profile.mode == .moonship }
    /// What the files that notes are on lie in.
    private var item: ProjectWorkspace? { host.projects.row(for: terminal.id)?.workspace }

    var body: some View {
        let book = book
        ScrollViewReader { reader in
            content(book)
                .pageFoot { foot(book, reader) }
                .toolbar {
                    DiffJumps(diff: diff, place: place, reader: reader)
                    if hasMenu(book) { menu(book) }
                }
                .onChange(of: typing) { if typing { reveal(book, reader) } }
                .task(id: query) { await search(reader) }
        }
        .navigationTitle(Text(verbatim: ReviewSource.visible((path as NSString).lastPathComponent)))
        .barSubtitle(PatchWords.subtitle(path, diff, in: book.name), beside: 3)
        .navigationBarTitleDisplayMode(.inline)
        .navigationDestination(isPresented: Binding(get: { opened != nil }, set: { if !$0 { opened = nil } })) {
            if let opened { ProjectPicker(host: host, terminal: opened.terminal, initial: opened) }
        }
        .alert("That did not work", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
        .task(id: reading) { await read(book) }
        // Reached anew after it could not be read: it is read by itself.
        .onChange(of: host.canInteract) { _, can in if can, diff == nil { reading = UUID() } }
    }

    private func read(_ book: ChangesBook) async {
        failure = nil
        book.reads(for: terminal)
        do {
            let read = try await FileDiff.read(path, of: version, in: book, on: host)
            let notes = book.notes
            let landed = await read.land(notes.notes(on: source) + [notes.draft(on: source)].compactMap { $0 })
            guard !Task.isCancelled else { return }
            notes.place(landed)
            diff = read
            gone = false
            large = false
            selecting = nil
            place.change = nil
        } catch is FileDiff.Gone {
            (gone, large) = (true, false)
            diff = nil
        } catch NoLines.tooLarge {
            (gone, large) = (false, true)
            diff = nil
        } catch {
            guard !Task.isCancelled else { return }
            // What is shown stays readable; what failed is said at the foot.
            if diff == nil { failure = error.localizedDescription } else { said = error.localizedDescription }
        }
    }

    // MARK: Lines

    @ViewBuilder private func content(_ book: ChangesBook) -> some View {
        if let failure {
            RetryNotice(error: failure) { reading = UUID() }
        } else if large {
            ContentUnavailableView("This patch is too large to preview", systemImage: "doc.text")
        } else if gone {
            ContentUnavailableView(
                "This file has no change any more", systemImage: "checkmark.circle",
                description: Text("It was committed or put back meanwhile.").foregroundStyle(Ink.secondary))
        } else if let diff {
            let draft = book.notes.draft(on: source)
            let notes = book.notes.notes(on: source).filter { $0.id != draft?.id }
            let under = Dictionary(grouping: notes) { diff.rows(of: $0)?.upperBound }
            DiffLines(
                diff: diff, path: path, wrap: wrap, place: place,
                noted: selecting.map { $0...$0 } ?? draft.flatMap(diff.rows(of:)),
                found: finding && hits != nil ? query : "", hit: hits.flatMap { $0.indices.contains(hit) ? $0[hit] : nil },
                hint: takesNotes ? "Writes a note on this line" : nil, press: { press($0, in: diff, book) }
            ) { id, line in
                Button("Copy Line", systemImage: "doc.on.doc") { UIPasteboard.general.string = String(line.content) }
                if takesNotes {
                    Button("Select Lines…", systemImage: "text.line.first.and.arrowtriangle.forward") {
                        selecting = id
                        typing = false
                    }
                    Button("Send Line to Agent", systemImage: "sparkle") { send(id, whole: false, in: diff, book) }
                }
            } under: { row in
                ForEach(under[row] ?? []) { card($0, book) }
            }
            .refreshable { await read(book) }
        } else {
            ProgressView().frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    /// A note under its lines. One whose lines are gone stands at the top,
    /// with what it was about.
    private func card(_ note: ReviewComment, _ book: ChangesBook) -> some View {
        Button {
            write(note, book)
        } label: {
            NoteCard {
                if !note.placed {
                    Text("Its lines are no longer in this diff.").font(.footnote).foregroundStyle(Ink.secondary)
                    Text(verbatim: note.snippet.trimmingCharacters(in: .whitespacesAndNewlines))
                        .font(.caption.monospaced()).foregroundStyle(Ink.secondary).lineLimit(3)
                }
                Text(verbatim: note.text).font(.subheadline)
            }
        }
        .buttonStyle(.plain)
        .contextMenu {
            Button("Edit Note", systemImage: "pencil") { write(note, book) }
            Button("Remove Note", systemImage: "trash", role: .destructive) { book.notes.remove(note) }
        }
        .accessibilityHint("Edit Note")
        .accessibilityIdentifier("review-note")
    }

    // MARK: Notes

    private func press(_ id: Int, in diff: FileDiff, _ book: ChangesBook) {
        guard takesNotes else { return }
        if finding { endFind() }
        do {
            if let first = selecting {
                let note = try diff.note(first, through: id, on: path, of: version)
                selecting = nil
                write(note, book)
            } else if let draft = book.notes.draft(on: source), diff.rows(of: draft)?.contains(id) == true {
                // Its own line again: the field goes, and what is in it is kept.
                if draft.written { try book.notes.save(draft, in: item) } else { book.notes.close(on: source) }
                typing = false
            } else {
                write(try diff.note(id, through: id, on: path, of: version), book)
            }
        } catch { issue = error.localizedDescription }
    }

    private func write(_ note: ReviewComment, _ book: ChangesBook) {
        do {
            try book.notes.open(note, in: item)
            typing = true
        } catch { issue = error.localizedDescription }
    }

    /// The line a note is written on stays in sight above the keyboard.
    private func reveal(_ book: ChangesBook, _ reader: ScrollViewProxy) {
        guard let draft = book.notes.draft(on: source), let row = diff?.rows(of: draft)?.upperBound else { return }
        Task {
            try? await Task.sleep(for: .milliseconds(420))
            withAnimation(.snappy) { reader.scrollTo(row) }
        }
    }

    // MARK: The foot

    /// What is handed to the agent from a line or from "…" is taken here,
    /// whatever stands at the foot meanwhile.
    private func foot(_ book: ChangesBook, _ reader: ScrollViewProxy) -> some View {
        VStack(spacing: 0) { field(book, reader) }
            .handsWords($handing, host: host, terminal: terminal) { said = $0 }
    }

    @ViewBuilder private func field(_ book: ChangesBook, _ reader: ScrollViewProxy) -> some View {
        if finding {
            FindField(
                text: $query, prompt: Text("Find in Diff"), at: hits.map { ($0.isEmpty ? 0 : hit + 1, $0.count) },
                move: { move($0, reader) }, done: endFind)
        } else if selecting != nil {
            NoticeLine(Text("Tap the last line."), actionTitle: Text("Cancel"), actionID: "review-cancel") {
                selecting = nil
            }
            .padding(.horizontal, Measure.margin).padding(.vertical, Measure.gap)
        } else if let draft = book.notes.draft(on: source) {
            FootField(
                PatchWords.prompt(draft.anchor),
                text: Binding(
                    get: { book.notes.draft(on: source)?.text ?? "" }, set: { book.notes.type($0, on: source) }),
                focused: $typing, symbol: "checkmark", name: Text("Save Note"), fieldID: "review-message",
                confirmID: "review-save"
            ) {
                do {
                    if let note = book.notes.draft(on: source) { try book.notes.save(note, in: item) }
                    typing = false
                } catch { issue = error.localizedDescription }
            }
            // An empty field goes with its keyboard.
            .onChange(of: typing) {
                if !typing, book.notes.draft(on: source)?.written == false { book.notes.close(on: source) }
            }
            .accessibilityAction(.escape) {
                typing = false
                if book.notes.draft(on: source)?.written == false { book.notes.close(on: source) }
            }
        } else {
            if let said { FootLine(text: Text(verbatim: ChatWords.sentences(said))) }
            if book.notes.canUndo {
                FootLine(text: Text("The note was removed."), undoID: "review-restore", undo: book.notes.restore)
            }
            SendNotes(host: host, terminal: terminal, book: book)
        }
    }

    // MARK: The menu

    /// It would be empty over a picture, or where there is no diff to show.
    private func hasMenu(_ book: ChangesBook) -> Bool {
        if let diff { return !diff.isEmpty || opens(diff, book) }
        return !gone && !large && failure == nil
    }

    private func menu(_ book: ChangesBook) -> some ToolbarContent {
        PageMenu {
            if let diff {
                Section {
                    if opens(diff, book) {
                        Button("Open File", systemImage: "doc.text") { open(diff, book) }
                            .accessibilityIdentifier("patch-open-file")
                    }
                    if !diff.isEmpty {
                        Button("Find in Diff", systemImage: "magnifyingglass") { finding = true }
                            .keyboardShortcut("f").accessibilityIdentifier("patch-search")
                        Toggle("Wrap Lines", systemImage: "text.wrap", isOn: $wrap)
                        ShareLink(item: diff.halves.map(\.patch.original).joined(separator: "\n")) {
                            Label("Share…", systemImage: "square.and.arrow.up")
                        }
                    }
                }
                if takesNotes, !diff.changes.isEmpty {
                    Section {
                        Button("Send Change to Agent", systemImage: "sparkle") {
                            if let row = place.here(diff) { send(row, whole: true, in: diff, book) }
                        }
                        .accessibilityIdentifier("draft-patch")
                    }
                }
            }
        }
    }

    /// The folder's file can be opened: it is there and a text, on a computer
    /// that opens files, and this is not an older version of it.
    private func opens(_ diff: FileDiff, _ book: ChangesBook) -> Bool {
        version == nil && !terminal.raw && !diff.about.contains(.deleted) && !diff.about.contains(.binary)
            && book.opens
    }

    private func open(_ diff: FileDiff, _ book: ChangesBook) {
        let half = place.here(diff).flatMap { row in diff.half(of: row).map { ($0, row - $0.offset) } }
        opened = book.target(
            path, line: half.flatMap { $0.0.patch.lines[$0.1...].first { $0.after != nil }?.after } ?? 1)
    }

    private func send(_ row: Int, whole: Bool, in diff: FileDiff, _ book: ChangesBook) {
        guard let half = diff.half(of: row) else { return }
        do {
            handing = HandedWords(
                book.about(
                    try half.patch.excerpt(
                        at: row - half.offset, file: path, staged: half.staged, wholeChange: whole,
                        revision: diff.area)))
        } catch { issue = error.localizedDescription }
    }

    // MARK: Find

    private func endFind() {
        finding = false
        query = ""
        hits = nil
    }

    private func move(_ by: Int, _ reader: ScrollViewProxy) {
        guard let hits, !hits.isEmpty else { return }
        hit = (hit + by + hits.count) % hits.count
        withAnimation(.snappy) { reader.scrollTo(hits[hit], anchor: .center) }
    }

    private func search(_ reader: ScrollViewProxy) async {
        let phrase = query
        hits = nil
        hit = 0
        guard !phrase.isEmpty, let diff else { return }
        do {
            try await Task.sleep(for: .milliseconds(90))
            var found = [Int]()
            for half in diff.halves {
                let shown = Set(half.rows.lazy.map(\.id))
                found += try await half.patch.matches(in: phrase).filter(shown.contains).map { half.offset + $0 }
            }
            guard !Task.isCancelled, query == phrase else { return }
            hits = found
            if let first = found.first { reader.scrollTo(first, anchor: .center) }
        } catch {}
    }
}

/// A line of a diff: its number, the sign of what happened to it and its
/// words, on the colour of that. A bar at its head says that a note is being
/// written on it.
struct DiffRow: View {
    let line: ReviewPatch.Line
    /// Digits of the longest number.
    let digits: Int
    var wrap = true
    var noted = false
    /// What is looked for, marked where the line holds it.
    var found = ""
    var hit = false
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .caption) private var digit: CGFloat = 7.4

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            // At the largest sizes the line needs the whole width.
            if !size.isAccessibilitySize {
                Text(verbatim: line.number.map(String.init) ?? "").foregroundStyle(Ink.tertiary).lineLimit(1)
                    .frame(width: max(30, CGFloat(digits) * digit + 4), alignment: .trailing)
                    .accessibilityHidden(true)
            }
            Text(verbatim: line.kind == .addition ? "+" : line.kind == .deletion ? "-" : " ")
                .foregroundStyle(line.kind == .addition ? Ink.added : Ink.removed)
                .accessibilityHidden(true)
            words.fixedSize(horizontal: !wrap, vertical: true)
            Spacer(minLength: 0)
        }
        .font(.caption.monospaced())
        .padding(.horizontal, 8).padding(.vertical, 3)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(ground, ignoresSafeAreaEdges: [])
        .overlay(alignment: .leading) { if noted { Rectangle().fill(.primary).frame(width: 3) } }
    }

    private var ground: Color {
        if hit { return .yellow.opacity(0.28) }
        return switch line.kind {
        case .addition: Ink.added.opacity(0.13)
        case .deletion: Ink.removed.opacity(0.13)
        default: .clear
        }
    }

    private var words: Text {
        let content = line.content
        let cut = content.count > FileDiff.shown
        var shown = AttributedString(cut ? String(content.prefix(FileDiff.shown)) + "…" : content.isEmpty ? " " : String(content))
        if !found.isEmpty, let range = shown.range(of: found, options: [.caseInsensitive, .diacriticInsensitive]) {
            shown[range].backgroundColor = .yellow.opacity(0.85)
            shown[range].foregroundColor = .black
        }
        return Text(shown)
    }
}

/// What was written on a line, under it.
struct NoteCard<Words: View>: View {
    var symbol = "text.bubble"
    @ViewBuilder let words: Words
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 8) {
            Image(systemName: symbol).font(.footnote).foregroundStyle(.secondary).accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 4) { words }.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12).padding(.vertical, 9)
        .background(Plane.field, in: .rect(cornerRadius: 12))
        .padding(.leading, size.isAccessibilitySize ? Measure.margin : 46).padding(.trailing, Measure.margin)
        .padding(.vertical, 6)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// The words of a file's changes that are not its lines.
enum PatchWords {
    /// What happened to the file as a whole, a sentence each.
    /// Where it is a picture that is `seen`, that says the rest.
    static func about(_ half: FileDiff.Half, path: String, seen: Bool = false) -> [String] {
        let told = half.patch.about.filter { !seen || $0 != .deleted && $0 != .binary }
        var words = [String]()
        for about in told {
            switch about {
            case .renamed(let from): words.append(String(localized: "Renamed from \(ReviewSource.visible(from))."))
            case .copied(let from): words.append(String(localized: "Copied from \(ReviewSource.visible(from))."))
            case .new where half.patch.firstChange == nil && !told.contains(.binary):
                words.append(String(localized: "A new, empty file."))
            case .deleted: words.append(String(localized: "This file was deleted."))
            case .runs(true): words.append(String(localized: "It can be run as a program now."))
            case .runs(false): words.append(String(localized: "It can no longer be run as a program."))
            case .new: break
            case .binary:
                words.append(
                    isPicture(path)
                        ? String(localized: "A picture has no lines to compare.")
                        : String(localized: "This is not a text file: it has no lines to compare."))
            }
        }
        if words.isEmpty && half.rows.isEmpty && !seen { words.append(String(localized: "There is nothing to show of this change.")) }
        return words
    }

    static func isPicture(_ path: String) -> Bool {
        ["png", "jpg", "jpeg", "gif", "webp", "heic", "ico", "icns", "tiff", "bmp"]
            .contains((path as NSString).pathExtension.lowercased())
    }

    /// The file's folder, and how many lines came and went; the name of its
    /// `repository` before both, where there are several.
    static func subtitle(_ path: String, _ diff: FileDiff?, in repository: String? = nil) -> String {
        let folder = ReviewSource.visible((path as NSString).deletingLastPathComponent)
        let counts = [("+", diff?.added ?? 0), ("−", diff?.removed ?? 0)].filter { $0.1 > 0 }.map { "\($0.0)\($0.1)" }
        return [repository ?? "", folder, counts.joined(separator: " ")].filter { !$0.isEmpty }
            .joined(separator: " · ")
    }

    /// Whose lines a note is on: "Note on line 128".
    static func prompt(_ anchor: ReviewAnchor) -> Text {
        let rows = anchor.rows
        guard let first = rows.first, let last = rows.last else { return Text("Note") }
        if rows.count == 1 {
            return first.kind == .deletion
                ? Text("Note on original line \(String(first.number))") : Text("Note on line \(String(first.number))")
        }
        return Text("Note on lines \(String(first.number))–\(String(last.number))")
    }
}
