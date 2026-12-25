import Foundation
import MoonshipBridge
import SwiftUI

/// What a note is written on: a file's changes that are staged, or those
/// that are not, or its changes in a commit.
struct ReviewSource: Hashable, Codable, Sendable {
    let file: Data
    let staged: Bool
    let version: Data?
    /// The repository beside the row's own that the file is in.
    let repository: Data?

    init(_ file: String, staged: Bool, version: Data?, repository: Data? = nil) {
        self.file = Data(file.utf8)
        self.staged = staged
        self.version = version
        self.repository = repository
    }

    /// The file and where its changes are, staged or not: one page.
    var page: ReviewSource { half(staged: false) }

    /// The same file's changes that are staged, or those that are not.
    func half(staged: Bool) -> ReviewSource {
        ReviewSource(path, staged: staged, version: version, repository: repository)
    }

    var path: String { String(decoding: file, as: UTF8.self) }

    static func visible(_ text: String) -> String {
        let controls = CharacterSet.controlCharacters
        return String(String.UnicodeScalarView(text.unicodeScalars.map { controls.contains($0) ? "�" : $0 }))
    }

    /// A name as Git writes it in a diff: in quotes, with escapes, where it
    /// holds more than plain letters.
    static func unquoted(_ name: String) -> String {
        guard name.count >= 2, name.hasPrefix("\""), name.hasSuffix("\"") else { return name }
        var bytes = [UInt8]()
        var left = Array(name.utf8.dropFirst().dropLast())[...]
        while let byte = left.popFirst() {
            guard byte == UInt8(ascii: "\\"), let next = left.first else {
                bytes.append(byte)
                continue
            }
            let digits = left.prefix(3)
            if digits.count == 3, digits.allSatisfy({ (48...55).contains($0) }) {
                bytes.append(digits.reduce(UInt8(0)) { $0 &* 8 &+ ($1 - 48) })
                left = left.dropFirst(3)
            } else {
                left = left.dropFirst()
                bytes.append(["n": 10, "t": 9, "r": 13, "a": 7, "b": 8, "f": 12, "v": 11][Character(Unicode.Scalar(next))] ?? next)
            }
        }
        return String(decoding: bytes, as: UTF8.self)
    }
}

/// A note on some lines of a diff, for the agent. It keeps the lines as they
/// were read, so that it says what it is about after the file is rewritten,
/// and finds them again in a diff read later.
struct ReviewComment: Identifiable, Codable, Equatable, Sendable {
    let id: UUID
    var source: ReviewSource
    /// The commit or the turn of a chat it was read in; none for the folder as
    /// it is.
    let commit: ReviewRevision?
    var range: ClosedRange<Int>
    var anchor: ReviewAnchor
    var quote: String
    var text = ""
    /// Its lines are in the diff as it was last read.
    var placed = true

    init(
        id: UUID = UUID(), source: ReviewSource, commit: ReviewRevision? = nil, range: ClosedRange<Int>,
        anchor: ReviewAnchor, quote: String, text: String = ""
    ) {
        self.id = id
        self.source = source
        self.commit = commit
        self.range = range
        self.anchor = anchor
        self.quote = quote
        self.text = text
    }

    var written: Bool { !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    var message: String { quote + "\n\n" + text }
    var title: String { String(quote.prefix { $0 != "\n" }) }
    /// Its file and lines in the words of the window: "src/draw.rs#2–#4", and
    /// "#5 (old)" for one that went.
    var place: String {
        let told = anchor.rows.compactMap { row -> String? in
            switch row.kind {
            case .addition, .context: "#\(row.number)"
            case .deletion: "#\(row.number) (old)"
            case .header, .range, .note: nil
            }
        }
        let lines = told.first.map { from in told.last.map { $0 == from ? from : from + "–" + $0 } ?? from }
        let version = commit.map { commit in
            let name = ReviewSource.visible(commit.name)
            return commit.isBranch || commit.trees != nil ? ", in \(name)" : ", in the commit “\(name)”"
        }
        return ReviewSource.visible(source.path) + (lines ?? "") + (version ?? "")
    }
    /// The same as one of several, by its number among them.
    func told(_ number: Int) -> String {
        let lines = quote.dropFirst(title.count + 2).split(separator: "\n", omittingEmptySubsequences: false)
            .map { "> " + $0.dropFirst(4) }.joined(separator: "\n")
        return "\(number). \(place)\n\(lines)\n\n\(text)"
    }
    /// The lines it quotes, without the room that all of them have before
    /// their first letter: a small screen needs it.
    var snippet: String {
        let rows = quote.dropFirst(title.count + 2).split(separator: "\n", omittingEmptySubsequences: false).map { $0.dropFirst(4) }
        let room = rows.map { $0.dropFirst() }.filter { !$0.allSatisfy(\.isWhitespace) }
            .map { $0.prefix { $0 == " " || $0 == "\t" }.count }.min() ?? 0
        let signs = rows.contains { $0.first != " " && !$0.isEmpty }
        return rows.map { (signs ? $0.prefix(1) + " " : "") + $0.dropFirst(1 + room) }.joined(separator: "\n")
    }
    /// The file's changes it is on.
    var page: WorkPage { .diff(source.path, of: commit) }
}

extension [ReviewComment] {
    /// Those on what a workspace has now. The notes on a repository whose
    /// folder is not there, or that is no more of it, wait for it: they are
    /// not counted, no agent gets them, and they are there again with it.
    func there(in item: ProjectWorkspace?) -> [ReviewComment] {
        guard let item else { return self }
        return filter { note in
            let one = item.repos.first { $0.id.key == note.source.repository ?? item.id.key }
            return one.map { !$0.isMissing } ?? (note.source.repository == nil)
        }
    }

    /// Those on each repository of a workspace that has any, in its order;
    /// together where it names none.
    func by(_ item: ProjectWorkspace?) -> [(one: ProjectRepository?, notes: [ReviewComment])] {
        let all = item?.repos ?? []
        let each = Dictionary(grouping: self) { note in
            all.firstIndex { $0.id.key == note.source.repository ?? item?.id.key }
        }
        return ([nil] + all.indices.map(Optional.some)).compactMap { at in
            each[at].map { (one: at.map { all[$0] }, notes: $0) }
        }
    }
}

/// The notes written on a workspace's changes, until they are handed to an
/// agent, and the one being written on each file.
@MainActor @Observable
final class ReviewBook {
    private(set) var notes = [ReviewComment]() { didSet { changed?() } }
    private var removed: (at: Int, note: ReviewComment)?
    /// What is in the field of each file's page, kept while the page is away.
    private var drafts = [ReviewSource: ReviewComment]() { didSet { changed?() } }
    var canUndo: Bool { removed != nil }
    /// Runs after each change to a note or to what is in a field.
    @ObservationIgnored var changed: (() -> Void)?

    init(_ notes: [ReviewComment] = [], writing: [ReviewComment] = []) {
        self.notes = notes
        drafts = Dictionary(writing.map { ($0.source.page, $0) }) { $1 }
    }

    /// Those in a field that say something.
    var writing: [ReviewComment] { drafts.values.filter(\.written) }

    /// The notes of another book are this one's from now on. Where both have
    /// one in the field of a page, the other's stays in it.
    func take(_ other: ReviewBook) {
        guard other !== self, !other.notes.isEmpty || !other.drafts.isEmpty else { return }
        var drafts = drafts
        var notes = notes + other.notes.filter { note in !notes.contains { $0.id == note.id } }
        for (page, draft) in other.drafts where draft.written || drafts[page] == nil {
            guard let own = drafts.updateValue(draft, forKey: page), own.written, own.id != draft.id else { continue }
            if let at = notes.firstIndex(where: { $0.id == own.id }) { notes[at] = own } else { notes.append(own) }
        }
        (self.notes, self.drafts) = (notes, drafts)
        (other.notes, other.drafts, other.removed) = ([], [:], nil)
    }

    func notes(on page: ReviewSource) -> [ReviewComment] { notes.filter { $0.source.page == page.page } }

    /// The note in the field of a file's page.
    func draft(on page: ReviewSource) -> ReviewComment? { drafts[page.page] }

    /// Opens the field for `note`. What was typed in it for other lines is
    /// kept as their note; a note that stands in it already stays there with
    /// what was changed of it. `item` is what its files lie in.
    func open(_ note: ReviewComment, in item: ProjectWorkspace? = nil) throws {
        if let draft = drafts[note.source.page], draft.written {
            guard draft.id != note.id else { return }
            try save(draft, in: item)
        }
        drafts[note.source.page] = note
    }

    func type(_ text: String, on page: ReviewSource) { drafts[page.page]?.text = text }
    func close(on page: ReviewSource) { drafts[page.page] = nil }

    /// Keeps it, where the notes on its repository still go in one message.
    func save(_ note: ReviewComment, in item: ProjectWorkspace? = nil) throws {
        var value = note
        value.text = note.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.text.isEmpty else { throw BridgeFailure.malformed }
        var next = notes
        if let index = next.firstIndex(where: { $0.id == value.id }) { next[index] = value } else { next.append(value) }
        let its = next.filter { $0.source.repository == value.source.repository }
        guard Self.message(its, in: item).words.utf8.count <= Self.limit else {
            throw BridgeFailure.remote(
                String(localized: "These notes won’t fit in one draft. Shorten them or start a second review."))
        }
        notes = next
        removed = nil
        if drafts[note.source.page]?.id == note.id { drafts[note.source.page] = nil }
    }

    func remove(_ note: ReviewComment) {
        guard let index = notes.firstIndex(where: { $0.id == note.id }) else { return }
        removed = (index, notes.remove(at: index))
    }

    func restore() {
        guard let (index, note) = removed else { return }
        notes.insert(note, at: min(index, notes.count))
        removed = nil
    }

    /// The notes of a file as they stand in the diff that was read now.
    func place(_ placed: [ReviewComment]) {
        for note in placed {
            if let index = notes.firstIndex(where: { $0.id == note.id }) {
                var note = note
                note.text = notes[index].text
                notes[index] = note
            }
            if var draft = drafts[note.source.page], draft.id == note.id {
                let words = draft.text
                draft = note
                draft.text = words
                drafts[note.source.page] = draft
            }
        }
    }

    /// Those that stand in the agent's field now go; what was written
    /// meanwhile stays.
    func handed(_ given: [ReviewComment]) {
        notes.removeAll { note in given.contains { $0.id == note.id && $0.text == note.text } }
        removed = nil
    }

    /// As many bytes go to an agent at once.
    static let limit = 16_384
    private static let intro =
        "Please review these notes against the current files. "
        + "The quoted lines are as they were when I wrote each note."

    /// Words for an agent, and the notes they hold.
    struct Message {
        let words: String
        let notes: [ReviewComment]
    }

    /// Notes as an agent reads them: each with the lines it is about. Those
    /// on several repositories go together in the words of the window,
    /// numbered through, each repository's under the line that says where its
    /// files are; where all of them are too much for one message, the last
    /// ones wait for the next. Those on one of several end with which it is,
    /// as other words do.
    static func message(_ notes: [ReviewComment], in item: ProjectWorkspace? = nil) -> Message {
        var parts = notes.by(item)
        while parts.count > 1 {
            var number = 0
            var words = [intro]
            for (one, its) in parts {
                if let one { words.append(RepositoryWords.over(one)) }
                for note in its {
                    number += 1
                    words.append(note.told(number))
                }
            }
            let all = words.joined(separator: "\n\n")
            if all.utf8.count <= limit { return Message(words: all, notes: parts.flatMap(\.notes)) }
            parts.removeLast()
        }
        guard let (one, its) = parts.first else { return Message(words: "", notes: []) }
        let words = its.map(\.message).joined(separator: "\n\n")
        return Message(words: one.map { RepositoryWords.about($0, words) } ?? words, notes: its)
    }
}

/// The notes of a workspace together, before they go: each with the lines it
/// is about, and under its repository's name where there are several. A press
/// opens it where it stands; a swipe removes it.
struct ReviewNotes: View {
    let host: Computer
    let terminal: Terminal
    @PageStack private var stack
    @State private var issue: String?

    var body: some View {
        let book = host.projects.changes(of: terminal, on: host)
        let notes = book.notes
        let parts = book.toSend.by(item)
        let several = (item?.repos.count ?? 0) > 1
        List {
            ForEach(parts, id: \.one?.id) { one, its in
                if several, let one {
                    TitleRow(Text(verbatim: ReviewSource.visible(one.name)), first: one.id == parts.first?.one?.id)
                        .accessibilityIdentifier("notes-in-\(one.name)")
                }
                ForEach(its) { note in
                    Button {
                        edit(note, in: notes)
                    } label: {
                        row(note)
                    }
                    .buttonStyle(.plain)
                    .listRowInsets(EdgeInsets(top: 12, leading: Measure.margin, bottom: 12, trailing: Measure.margin))
                    .listRowSeparator(note.id == its.first?.id ? .hidden : .automatic, edges: .top)
                    .swipeActions {
                        Button("Remove", systemImage: "trash", role: .destructive) { notes.remove(note) }
                    }
                    .contextMenu {
                        Button("Edit Note", systemImage: "pencil") { edit(note, in: notes) }
                        Button("Remove Note", systemImage: "trash", role: .destructive) { notes.remove(note) }
                    }
                    .accessibilityIdentifier("review-note")
                }
            }
        }
        .listStyle(.plain)
        .environment(\.defaultMinListRowHeight, 30)
        .overlay {
            if parts.isEmpty {
                ContentUnavailableView(
                    "No notes", systemImage: "text.bubble",
                    description: Text("Tap a line of a diff to write one.").foregroundStyle(Ink.secondary))
            }
        }
        .pageFoot {
            VStack(spacing: 0) {
                if notes.canUndo {
                    FootLine(text: Text("The note was removed."), undoID: "review-restore", undo: notes.restore)
                }
                SendNotes(host: host, terminal: terminal, book: book)
            }
        }
        .navigationTitle("Review Notes").navigationBarTitleDisplayMode(.inline)
        .alert("That did not work", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    /// What the files of the notes lie in.
    private var item: ProjectWorkspace? { host.projects.row(for: terminal.id)?.workspace }

    private func edit(_ note: ReviewComment, in notes: ReviewBook) {
        do {
            try notes.open(note, in: item)
            stack.open(WorkRoute(note.page, terminal, on: host, in: host.projects.key(of: note.source, for: terminal)))
        } catch { issue = error.localizedDescription }
    }

    private func row(_ note: ReviewComment) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(verbatim: note.title).font(.subheadline).foregroundStyle(Ink.secondary).lineLimit(2)
                .truncationMode(.middle)
            Text(verbatim: note.snippet).font(.caption.monospaced()).lineLimit(6)
                .padding(10).frame(maxWidth: .infinity, alignment: .leading)
                .background(Plane.field, in: .rect(cornerRadius: 10))
            Text(verbatim: note.text)
        }
        .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
        .accessibilityElement(children: .combine)
    }
}

/// The main action once notes are written: they go to the agent together,
/// into its field, to be read there and sent.
struct SendNotes: View {
    let host: Computer
    let terminal: Terminal
    let book: ChangesBook
    @State private var handing: HandedWords?

    var body: some View {
        let notes = book.toSend
        if !notes.isEmpty {
            VStack(spacing: 0) {
                HostLine(host: host)
                if let result = book.result { FootLine(text: Text(verbatim: ChatWords.sentences(result))) }
                MainAction(
                    Text(notes.count == 1 ? "Send 1 Note to the Agent" : "Send \(notes.count) Notes to the Agent")
                ) {
                    let message = ReviewBook.message(notes, in: host.projects.row(for: terminal.id)?.workspace)
                    handing = HandedWords(message.words) { book.notes.handed(message.notes) }
                }
                .disabled(!host.canInteract)
                .handsWords($handing, host: host, terminal: terminal) { book.say($0) }
                .accessibilityIdentifier("review-draft")
            }
        }
    }
}
