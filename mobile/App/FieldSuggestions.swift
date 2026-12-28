import SwiftUI

/// What a field offers for the word being written, over it: commands with
/// what each does, files and folders with the folder each is in, and what else
/// a message can name with what it is. Rows of one line, four and a half in
/// sight, the rest a scroll away.
struct FieldSuggestions: View {
    struct Row: Hashable {
        enum Sign: Hashable {
            /// By the program its mark goes by.
            case agent(String)
            case folder
        }

        let name: String
        var about = ""
        /// A command of the computer alone: shown dimmed, and does nothing here.
        var away = false
        /// It is a file, or a folder with a "/" at its end, by the way to it.
        var isFile = false
        /// Of what is neither a file nor a command, and what stands at its end:
        /// what it is, or since when.
        var sign: Sign?
        var end = ""
        /// What goes into the words for it, where that is not its name.
        var puts: String?
    }

    /// What there is to say where it has nothing to offer: that what the word
    /// may name is on its way, or did not come.
    struct Note: Equatable {
        let words: String
        /// On its way.
        var reads = false

        static var reading: Note { Note(words: String(localized: "Reading the files…"), reads: true) }
        static var failed: Note { Note(words: String(localized: "The files could not be read.")) }
    }

    let rows: [Row]
    var note: Note?
    /// No taller than this, however much there is to show.
    var most = CGFloat.infinity
    /// A keyboard's Esc: the word stays as it is.
    let close: () -> Void
    let choose: (Row) -> Void
    @Environment(\.hasKeys) private var hasKeys
    @ScaledMetric(relativeTo: .subheadline) private var high: CGFloat = 40

    var body: some View {
        // Four rows and half of the next: the half says there are more.
        let most = min(high * 4.5, self.most)
        Group {
            if rows.isEmpty, let note {
                AtMost(height: most) { ScrollView { line(note) } }
            } else {
                list.frame(height: min(CGFloat(rows.count) * high, most))
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        .background {
            Button("", action: close).keyboardShortcut(hasKeys ? .cancelAction : nil).opacity(0).accessibilityHidden(true)
        }
        .accessibilityAction(.escape, close)
    }

    /// In as many lines as its words take.
    private func line(_ note: Note) -> some View {
        HStack(spacing: 10) {
            // It grows with the words, but leaves them their room, which say
            // the same aloud.
            if note.reads {
                ProgressView().controlSize(.small).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .accessibilityHidden(true)
            }
            Text(verbatim: note.words).font(.subheadline).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("suggest-note")
        }
        .padding(.horizontal, Measure.inset).padding(.vertical, 6).frame(minHeight: high)
    }

    private var list: some View {
        ScrollView {
            // An agent may have hundreds of commands.
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(rows, id: \.self) { row in
                    Button {
                        choose(row)
                    } label: {
                        HStack(spacing: 10) {
                            if row.isFile {
                                file(row.name)
                            } else if let sign = row.sign {
                                other(row, sign)
                            } else {
                                command(row)
                            }
                            Spacer(minLength: 0)
                            if !row.end.isEmpty {
                                Text(verbatim: row.end).font(.footnote).foregroundStyle(.secondary).monospacedDigit()
                                    .fixedSize()
                            }
                        }
                        .padding(.horizontal, Measure.inset).frame(height: high).contentShape(.rect)
                        .opacity(row.away ? 0.45 : 1)
                    }
                    .buttonStyle(.plain)
                    .disabled(row.away)
                    .accessibilityIdentifier("suggest-" + row.name)
                }
            }
        }
    }

    @ViewBuilder private func file(_ path: String) -> some View {
        let (name, folder) = ChatFiles.parts(path)
        Image(systemName: path.hasSuffix("/") ? "folder" : "doc.text").font(.footnote).foregroundStyle(.secondary)
        Text(verbatim: name).font(.subheadline.monospaced()).lineLimit(1).layoutPriority(1)
        if !folder.isEmpty {
            // In which other repository it is stands at the beginning.
            Text(verbatim: folder).font(.subheadline).foregroundStyle(.secondary)
                .lineLimit(1).truncationMode(folder.hasPrefix("../") ? .middle : .head)
        }
    }

    @ViewBuilder private func other(_ row: Row, _ sign: Row.Sign) -> some View {
        switch sign {
        case .agent(let program): ListMark(program: program, size: 15).foregroundStyle(Ink.secondary)
        case .folder: Image(systemName: "folder").font(.footnote).foregroundStyle(.secondary)
        }
        Text(verbatim: row.name).font(.subheadline).lineLimit(1).layoutPriority(1)
        if !row.about.isEmpty {
            Text(verbatim: row.about).font(.subheadline).foregroundStyle(.secondary)
                .lineLimit(1).truncationMode(sign == .folder ? .head : .tail)
        }
    }

    @ViewBuilder private func command(_ row: Row) -> some View {
        Text(verbatim: row.name).font(.subheadline.monospaced()).fixedSize()
        Text(verbatim: row.about).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
    }
}

/// What was offered last, and for what: it is asked for several times as a field is drawn.
@MainActor final class FieldOffers<Asked: Equatable> {
    private var last: (asked: Asked, rows: [FieldSuggestions.Row])?

    func rows(for asked: Asked, _ find: () -> [FieldSuggestions.Row]) -> [FieldSuggestions.Row] {
        if let last, last.asked == asked { return last.rows }
        let rows = find()
        last = (asked, rows)
        return rows
    }
}
