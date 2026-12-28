import MoonshipBridge
import SwiftUI

// What stands apart from the words around it in an answer (`MarkdownRemark`, `MarkdownBlock.folded`, `MarkdownNote`),
// as the window has it (`talk/apart.rs`, `talk/footnotes.rs`).

extension MarkdownRemark {
    /// What it is, over its words.
    var word: LocalizedStringResource {
        switch self {
        case .note: "Note"
        case .tip: "Tip"
        case .important: "Important"
        case .warning: "Warning"
        case .caution: "Caution"
        case .insight: "Insight"
        }
    }

    var symbol: String {
        switch self {
        case .note: "info.circle"
        case .tip: "lightbulb"
        case .important: "exclamationmark.bubble"
        case .warning: "exclamationmark.triangle"
        case .caution: "exclamationmark.octagon"
        case .insight: "star"
        }
    }

    /// The theme's own colour for it, or one as near to that as can be read on its ground.
    func rgb(_ theme: Theme) -> UInt32 {
        let at =
            switch self {
            case .note: 4
            case .tip: 2
            case .important: 5
            case .warning: 3
            case .caution: 1
            case .insight: 6
            }
        guard theme.palette.indices.contains(at) else { return theme.foreground }
        return VisualLook.readable(theme.palette[at], on: theme.background, toward: theme.foreground, 4.5)
    }
}

/// A remark: a bar as high as it is, what it is, and its words under that.
struct ChatRemark<Inside: View>: View {
    let kind: MarkdownRemark
    var said: String?
    @ViewBuilder let inside: Inside
    @Environment(\.theme) private var theme

    var body: some View {
        let color = Color(rgb: kind.rgb(theme)), word = String(localized: kind.word)
        HStack(alignment: .top, spacing: 13) {
            Capsule().fill(color).frame(width: 2.5)
            VStack(alignment: .leading, spacing: 4) {
                HStack(spacing: 6) {
                    Image(systemName: kind.symbol).chatFont(size: 15).accessibilityHidden(true)
                    Text(verbatim: word).chatFont(size: ChatType.line, weight: .semibold)
                        .modifier(SaidBy(name: said, words: word))
                }
                .foregroundStyle(color)
                inside
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-remark-" + kind.rawValue)
    }
}

/// Whether a part of an answer is open that folds, or a page in it shown that was given as code. What tells the list
/// how high the answer is reads the same.
@MainActor @Observable
final class ChatFoldState: ChatGrows {
    var isOpen: Bool {
        didSet {
            guard isOpen != oldValue else { return }
            turn += 1
            ChatDrawings.shared.changed()
        }
    }
    @ObservationIgnored private(set) var turn = 0
    var settled: Bool { true }

    init(_ isOpen: Bool) { self.isOpen = isOpen }
}

/// A part that folds: a press on its title has what is under that, and has it away again.
struct ChatFolded<Inside: View>: View {
    let title: [MarkdownSpan]
    /// Whether it is open until somebody presses it.
    let open: Bool
    /// Something of it is looked for, and lights up: that is not hidden.
    let isLit: Bool
    var said: String?
    let path: [Int]
    @ViewBuilder let inside: Inside
    @Environment(ChatDrawingLook.self) private var look: ChatDrawingLook?
    @Environment(\.chatRow) private var row
    @Environment(\.chatPath) private var outer
    /// Where no chat knows of it.
    @State private var alone: Bool?

    var body: some View {
        let fold = look?.fold(row, outer + path, open)
        let isOpen = isLit || fold?.isOpen ?? alone ?? open
        let _ = fold.map { ChatDrawings.shared.note($0) }
        VStack(alignment: .leading, spacing: ChatType.between) {
            Button {
                guard let fold else { return alone = !isOpen }
                fold.isOpen = !isOpen
                look?.folded(row)
            } label: {
                HStack(alignment: .firstTextBaseline, spacing: 8) {
                    Image(systemName: "chevron.forward").chatFont(size: 12, weight: .semibold)
                        .foregroundStyle(Ink.secondary).rotationEffect(.degrees(isOpen ? 90 : 0))
                        .frame(width: 14).accessibilityHidden(true)
                    name.frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.vertical, 6).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.vertical, -6)
            .accessibilityValue(isOpen ? Text("Expanded") : Text("Collapsed"))
            .accessibilityIdentifier("chat-folded")
            if isOpen { inside.padding(.leading, 22) }
        }
        .background { if fold != nil { ChatDrawingMark() } }
    }

    @ViewBuilder private var name: some View {
        if title.isEmpty {
            Text("Details").chatFont(size: ChatType.text, weight: .semibold)
                .modifier(SaidBy(name: said, words: String(localized: "Details")))
        } else {
            ChatWritten(spans: title, weight: .semibold) { words, drawn in
                words.text.multilineTextAlignment(.leading)
                    .modifier(ChatMarkable(path: path + [0], words: words.shown, drawn: words.drawn, links: words.links))
                    .fixedSize(horizontal: false, vertical: true)
                    .modifier(SaidBy(name: said, words: words.said, links: words.links, drawn: drawn))
                    .background { if words.isLit { ChatStepMark(step: ChatStepMark.words) } }
            }
        }
    }
}

extension ChatDrawingLook {
    /// Whether what stands there of this row is open: as it was left, else as it was written.
    func fold(_ row: String, _ path: [Int], _ isOpen: Bool) -> ChatFoldState {
        let place = ChatFoldPlace(row: row, path: path)
        if let one = folds[place] { return one }
        let one = ChatFoldState(isOpen)
        folds[place] = one
        return one
    }
}

/// Where in a chat something folds.
struct ChatFoldPlace: Hashable {
    let row: String
    let path: [Int]
}

// MARK: The notes at the foot of an answer

/// What an answer says for the names of its notes, by those in small letters.
struct ChatNotes: Equatable {
    var all = [String: MarkdownNote]()

    init() {}
    init(_ blocks: [MarkdownBlock]) {
        for case .notes(let notes) in blocks { for note in notes { all[note.name.lowercased()] = note } }
    }

    private static let scheme = "moonship-note"

    /// What a press on the name of one asks for.
    static func url(_ name: String) -> URL? {
        name.addingPercentEncoding(withAllowedCharacters: .alphanumerics).flatMap { URL(string: "\(scheme):\($0)") }
    }

    /// The name that this asks for; none where it leads elsewhere.
    static func name(_ url: URL) -> String? {
        guard url.scheme == scheme else { return nil }
        return url.absoluteString.dropFirst(scheme.count + 1).removingPercentEncoding
    }
}

extension EnvironmentValues {
    @Entry var chatNotes = ChatNotes()
}

/// A press on the name of a note among words has what that says beside them: one need not go to the foot and back.
struct ChatNotePress: ViewModifier {
    /// Whether the words have such a name.
    let isOn: Bool
    @Environment(\.chatNotes) private var notes
    @Environment(\.openURL) private var open
    @State private var shown: String?

    func body(content: Content) -> some View {
        if isOn {
            content
                .environment(
                    \.openURL,
                    OpenURLAction { url in
                        if let name = ChatNotes.name(url) { shown = name.lowercased() } else { open(url) }
                        return .handled
                    }
                )
                .popover(isPresented: Binding(get: { note != nil }, set: { if !$0 { shown = nil } })) {
                    if let note { card(note).environment(\.openURL, open) }
                }
        } else {
            content
        }
    }

    private var note: MarkdownNote? { shown.flatMap { notes.all[$0] } }

    private func card(_ note: MarkdownNote) -> some View {
        ScrollView {
            ChatMarkdownView(blocks: note.blocks).padding(16)
                // It stands in no row of the chat: what is marked there is not marked here.
                .environment(\.chatMarks, .alone).environment(\.chatInset, 0)
        }
        .scrollBounceBehavior(.basedOnSize)
        .frame(minWidth: 220, idealWidth: 320, maxWidth: 360, maxHeight: 360)
        .fixedSize(horizontal: false, vertical: true)
        .presentationCompactAdaptation(.popover)
        .accessibilityIdentifier("chat-note-said")
    }
}

/// What all of them say, under a short line at the end of an answer: each beside its name.
struct ChatNotesFoot<Inside: View>: View {
    let notes: [MarkdownNote]
    @ViewBuilder let inside: (_ at: Int) -> Inside

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            Rectangle().fill(Ink.rule).frame(width: 80, height: 1).padding(.vertical, 2).accessibilityHidden(true)
            Grid(alignment: .topLeading, horizontalSpacing: 8, verticalSpacing: 6) {
                ForEach(notes.indices, id: \.self) { at in
                    GridRow {
                        Text(verbatim: notes[at].name).chatFont(size: ChatType.line, digits: true)
                            .foregroundStyle(Ink.working).lineLimit(1)
                            .accessibilityLabel(Text("Note \(notes[at].name)"))
                        inside(at).frame(maxWidth: .infinity, alignment: .leading)
                    }
                }
            }
        }
        .foregroundStyle(Ink.secondary).environment(\.chatInk, Ink.secondary)
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-notes")
    }
}

extension MarkdownBlock {
    /// Whether these words stand in it, wherever.
    func has(_ words: String) -> Bool {
        guard !words.isEmpty else { return false }
        return ChatPiece.of([self]).contains { $0.words.has(words) }
    }
}
