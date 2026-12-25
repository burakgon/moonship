import SwiftUI

/// What a field offers for the word being written, over it: commands with
/// what each does, or files with the folder each is in. Rows of one line,
/// four and a half in sight, the rest a scroll away.
struct FieldSuggestions: View {
    struct Row: Hashable {
        let name: String
        var about = ""
        /// A command of the computer alone: shown dimmed, and does nothing here.
        var away = false
        /// It is a file, by the way to it.
        var isFile = false
    }

    /// What there is to say where it has nothing to offer: that what the word
    /// may name is on its way, or did not come.
    struct Note: Equatable {
        let words: String
        /// On its way.
        var reads = false
    }

    let rows: [Row]
    var note: Note?
    /// No taller than this, however much there is to show.
    var most = CGFloat.infinity
    let choose: (Row) -> Void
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
            VStack(alignment: .leading, spacing: 0) {
                ForEach(rows, id: \.self) { row in
                    Button {
                        choose(row)
                    } label: {
                        HStack(spacing: 10) {
                            if row.isFile { file(row.name) } else { command(row) }
                            Spacer(minLength: 0)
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
        Image(systemName: "doc.text").font(.footnote).foregroundStyle(.secondary)
        Text(verbatim: (path as NSString).lastPathComponent).font(.subheadline.monospaced())
            .lineLimit(1).layoutPriority(1)
        let folder = (path as NSString).deletingLastPathComponent
        if !folder.isEmpty {
            // In which other repository it is stands at the beginning.
            Text(verbatim: folder).font(.subheadline).foregroundStyle(.secondary)
                .lineLimit(1).truncationMode(folder.hasPrefix("../") ? .middle : .head)
        }
    }

    @ViewBuilder private func command(_ row: Row) -> some View {
        Text(verbatim: row.name).font(.subheadline.monospaced()).fixedSize()
        Text(verbatim: row.about).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
    }
}

extension String {
    /// The word being written at its end: what stands after the last space or
    /// line break.
    var lastWord: String { String(reversed().prefix { !$0.isWhitespace }.reversed()) }

    /// The same once `chosen` stands in that word's place, to be gone on with.
    func completed(with chosen: String) -> String { String(dropLast(lastWord.count)) + chosen + " " }
}
