import Foundation
import MoonshipBridge
import SwiftUI

/// Keep the original reviewed excerpt even after the file is rewritten.
struct ReviewSource: Equatable, Sendable {
    let file: Data
    let staged: Bool
    let version: Data?

    init(_ file: String, staged: Bool, version: Data?) {
        self.file = Data(file.utf8)
        self.staged = staged
        self.version = version
    }

    static func visible(_ text: String) -> String {
        let controls = CharacterSet.controlCharacters
        return String(String.UnicodeScalarView(text.unicodeScalars.map { controls.contains($0) ? "�" : $0 }))
    }
}

struct ReviewComment: Identifiable, Equatable, Sendable {
    let id = UUID()
    let source: ReviewSource
    let fingerprint: Data
    let range: ClosedRange<Int>
    let quote: String
    var text = ""

    var message: String { quote + "\n\n" + text }
    var title: String { String(quote.prefix { $0 != "\n" }) }
    var snippet: String { String(quote.dropFirst(title.count + 2)) }
}

@MainActor @Observable
final class ReviewBook {
    private struct Collection {
        var notes: [ReviewComment] = []
        var removed: (Int, ReviewComment)?
    }
    private var folders = [Data: Collection]()
    func notes(in folder: String) -> [ReviewComment] { folders[Data(folder.utf8)]?.notes ?? [] }
    func canUndo(in folder: String) -> Bool { folders[Data(folder.utf8)]?.removed != nil }

    func save(_ note: ReviewComment, in folder: String) throws {
        var value = note
        value.text = note.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !value.text.isEmpty else { throw BridgeFailure.malformed }
        let key = Data(folder.utf8)
        var group = folders[key] ?? Collection()
        if let index = group.notes.firstIndex(where: { $0.id == value.id }) {
            group.notes[index] = value
        } else {
            group.notes.append(value)
        }
        guard group.notes.map(\.message).joined(separator: "\n\n").utf8.count <= 16_384 else {
            throw BridgeFailure.remote(
                String(localized: "These notes won’t fit in one draft. Shorten them or start a second review."))
        }
        group.removed = nil
        folders[key] = group
    }

    func remove(_ note: ReviewComment, in folder: String) {
        let key = Data(folder.utf8)
        guard var group = folders[key], let index = group.notes.firstIndex(where: { $0.id == note.id }) else { return }
        group.removed = (index, group.notes.remove(at: index))
        folders[key] = group
    }

    func restore(in folder: String) {
        let key = Data(folder.utf8)
        guard var group = folders[key], let (index, note) = group.removed else { return }
        group.notes.insert(note, at: min(index, group.notes.count))
        group.removed = nil
        folders[key] = group
    }

    func transfer(in folder: String, to draft: AgentDraft) throws {
        let notes = notes(in: folder)
        guard !notes.isEmpty else { throw BridgeFailure.malformed }
        try draft.appendReview(notes.map(\.message).joined(separator: "\n\n"))
        folders.removeValue(forKey: Data(folder.utf8))
    }
}

struct ReviewEditor: View {
    let book: ReviewBook
    let folder: String
    let comment: ReviewComment
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    @State private var text: String
    @State private var failure: String?
    @State private var discard = false
    @State private var expanded = false

    init(_ comment: ReviewComment, book: ReviewBook, folder: String) {
        self.book = book
        self.folder = folder
        self.comment = comment
        _text = State(initialValue: comment.text)
    }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    DisclosureGroup(isExpanded: $expanded) {
                        Text(verbatim: comment.snippet)
                            .font(.footnote.monospaced()).textSelection(.enabled)
                    } label: {
                        Text(verbatim: comment.title)
                            .font(.subheadline.weight(.medium)).lineLimit(3).truncationMode(.middle)
                    }
                }
                Section {
                    TextField("Add a comment", text: $text, axis: .vertical)
                        .lineLimit(3...12).focused($focused).accessibilityIdentifier("review-message")
                } footer: {
                    if let failure { Text(verbatim: failure).foregroundStyle(StatusInk.error.color) }
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle(comment.text.isEmpty ? "Add note" : "Edit note")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Cancel", systemImage: "xmark") {
                        if text == comment.text { dismiss() } else { discard = true }
                    }
                    .confirmationDialog("Discard this edit?", isPresented: $discard) {
                        Button("Discard", role: .destructive) { dismiss() }
                        Button("Cancel", role: .cancel) {}
                    }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Save", systemImage: "checkmark") {
                        var note = comment
                        note.text = text
                        do {
                            try book.save(note, in: folder)
                            dismiss()
                        } catch { failure = error.localizedDescription }
                    }
                    .tint(Color.commandAccent)
                    .accessibilityIdentifier("review-save").keyboardShortcut(.return, modifiers: .command)
                    .disabled(text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
                }
            }
            .interactiveDismissDisabled(text != comment.text)
            .onAppear { focused = true }
        }
    }
}

struct ReviewNotesLink: View {
    let host: Computer
    let terminal: Terminal
    let folder: String

    var body: some View {
        let book = terminal.review
        let count = book.notes(in: folder).count
        if count > 0 || book.canUndo(in: folder) {
            NavigationLink {
                ReviewNotes(host: host, terminal: terminal, folder: folder)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "text.bubble")
                    Text(count, format: .number).monospacedDigit()
                }
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("Review notes").accessibilityValue(Text(count, format: .number))
            }
            .accessibilityIdentifier("review-notes")
        }
    }
}

private struct ReviewNotes: View {
    let host: Computer
    let terminal: Terminal
    let folder: String
    @Environment(Fleet.self) private var fleet
    @State private var editing: ReviewComment?
    @State private var failure: String?
    private var book: ReviewBook { terminal.review }

    var body: some View {
        List {
            if book.canUndo(in: folder) {
                Button("Undo removal", systemImage: "arrow.uturn.backward") {
                    book.restore(in: folder)
                }
                .accessibilityIdentifier("review-restore")
            }
            ForEach(book.notes(in: folder)) { note in
                Section {
                    VStack(alignment: .leading, spacing: 10) {
                        Text(verbatim: note.title).font(.subheadline.weight(.semibold))
                        Text(verbatim: note.snippet).font(.footnote.monospaced()).foregroundStyle(.primary)
                            .lineLimit(6).fixedSize(horizontal: false, vertical: true)
                            .padding(10).frame(maxWidth: .infinity, alignment: .leading)
                            .background(.primary.opacity(0.07), in: .rect(cornerRadius: 8))
                        Text(verbatim: note.text)
                    }.textSelection(.enabled).padding(.vertical, 4)
                    HStack {
                        Button("Edit note", systemImage: "pencil") { editing = note }
                        Spacer()
                        Button("Remove", systemImage: "trash", role: .destructive) {
                            book.remove(note, in: folder)
                        }.labelStyle(.iconOnly)
                    }.buttonStyle(.borderless).frame(minHeight: 38)
                }
            }
        }
        .navigationTitle("Review notes").navigationBarTitleDisplayMode(.inline)
        .sheet(item: $editing) { item in ReviewEditor(item, book: book, folder: folder) }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if !book.notes(in: folder).isEmpty {
                VStack(spacing: 6) {
                    if let failure { Text(verbatim: failure).font(.footnote).foregroundStyle(StatusInk.error.color) }
                    Button {
                        do {
                            guard host.terminals[terminal.id] === terminal, host.profile.mode == .moonship,
                                folder.utf8.elementsEqual(terminal.facts.folder.utf8)
                            else {
                                throw BridgeFailure.remote(
                                    String(localized: "Terminal folder changed. Reopen Changes from the terminal."))
                            }
                            try book.transfer(in: folder, to: terminal.agent)
                            fleet.panel = .agents(host.id, terminal.id)
                        } catch { failure = error.localizedDescription }
                    } label: {
                        Label("Add to draft", systemImage: "square.and.pencil").frame(maxWidth: .infinity)
                    }
                    .prominentAction().controlSize(.large)
                    .accessibilityIdentifier("review-draft").disabled(terminal.agent.sending)
                }.padding(12).background(.bar)
            }
        }
    }
}
