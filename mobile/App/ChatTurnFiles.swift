import MoonshipBridge
import SwiftUI

/// A file that a turn changed, as the turn names it (0.51).
struct ChatTurnFile: Equatable, Identifiable {
    let path: String
    var added = 0, removed = 0
    /// Git's letter for what happened to it.
    var letter: Character = "M"
    /// Which of the turn's repositories it is in.
    var part = 0

    var id: String { "\(part):\(path)" }

    init(path: String, added: Int = 0, removed: Int = 0, letter: Character = "M", part: Int = 0) {
        (self.path, self.added, self.removed, self.letter, self.part) = (path, added, removed, letter, part)
    }

    init?(_ told: ChatValue, part: Int) {
        guard let path = told["path"]?.string, !path.isEmpty else { return nil }
        let letter: Character =
            switch told["how"]?.string {
            case "new": "A"
            case "gone": "D"
            case "moved": "R"
            default: "M"
            }
        self.init(path: path, added: told["add"]?.int ?? 0, removed: told["del"]?.int ?? 0, letter: letter, part: part)
    }
}

extension ChatItem {
    /// The files that a finished turn changed, those of each repository after the ones before: a dozen of
    /// each at most. A program of before 0.51 names none.
    var named: [ChatTurnFile] {
        let first = self["checkpoint"]
        let parts = [self["named"]] + (first?["others"]?.array ?? []).map { $0["named"] }
        return parts.enumerated().flatMap { at, named in (named?.array ?? []).compactMap { ChatTurnFile($0, part: at) } }
    }
}

extension ChatFeed {
    /// The page of what a turn changed in one of its files: between its checkpoints where both of them are kept,
    /// else what is changed in it now.
    func change(of file: ChatTurnFile, by turn: ChatItem, in terminal: Terminal, on host: Computer) -> WorkRoute {
        let parts = turn.parts
        guard parts.indices.contains(file.part) else { return WorkRoute(.changes, terminal, on: host) }
        let part = parts[file.part], all = host.repositories(of: terminal)
        let one = part.name.isEmpty ? nil : all.first { $0.id.word == part.id } ?? all.first { $0.folder == part.folder }
        return WorkRoute(.diff(file.path, of: version(part, of: turn)), terminal, on: host, in: one?.id.key)
    }
}

/// The files that a turn changed, over what else stands under its answer: how many in all, which leads to all of
/// them, and each by its name, which leads to its change.
struct ChatTurnFiles: View {
    let turn: ChatItem
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.displayScale) private var screen

    /// So many stand there; one more than that has its place, too.
    private static let first = 5
    private var key: String { "files-" + turn.id }

    /// Those that stand there, of all that are named.
    static func shown(_ files: [ChatTurnFile], open: Bool) -> [ChatTurnFile] {
        open || files.count <= first + 1 ? files : Array(files.prefix(first))
    }

    var body: some View {
        let (change, files) = (turn.changed, turn.named)
        let shown = Self.shown(files, open: feed.opened.contains(key))
        VStack(alignment: .leading, spacing: 0) {
            Button(action: all) {
                HStack(spacing: 8) {
                    Text(verbatim: RepositoryWords.files(change)).chatFont(size: ChatType.line, weight: .medium).lineLimit(1)
                    Spacer(minLength: 0)
                    counts(change.added, change.removed)
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold).foregroundStyle(Ink.secondary)
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 12).frame(minHeight: 40).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .contextMenu { ChatHideButton(kind: .files) }
            .accessibilityHint("Opens Changes").accessibilityIdentifier("chat-turn-files")
            Rectangle().fill(Plane.line).frame(height: 1 / max(1, screen))
            VStack(alignment: .leading, spacing: 0) {
                ForEach(shown) { row($0) }
                if files.count > shown.count {
                    more(String(localized: "Show \(files.count - shown.count) More")) {
                        feed.stand.presses()
                        feed.opened.insert(key)
                    }
                } else if change.files > files.count {
                    more(String(localized: "\(change.files - files.count) more in Changes"), all)
                }
            }
            .padding(.vertical, 4)
        }
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
    }

    private func row(_ file: ChatTurnFile) -> some View {
        let path = ReviewSource.visible(file.path)
        let name = ChatTurnChange.named(file.path)
        let folder = [turn.changed.within.count > 1 ? turn.short(turn.parts[file.part].name) : "", String(path.dropLast(name.count + 1))]
            .filter { !$0.isEmpty }.joined(separator: "/")
        return Button {
            let page = feed.change(of: file, by: turn, in: terminal, on: host)
            fleet.open(page.page, of: terminal.id, on: host, in: page.repository)
        } label: {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                ChangeLetter(code: file.letter).frame(width: 14)
                let called = Text(verbatim: name).strikethrough(file.letter == "D", color: Ink.secondary)
                // The name first; its folder whole or by its end, and not at all where only a letter of it had room.
                ViewThatFits(in: .horizontal) {
                    if !folder.isEmpty {
                        HStack(alignment: .firstTextBaseline, spacing: 8) { called.fixedSize(); within(folder).fixedSize() }
                        HStack(alignment: .firstTextBaseline, spacing: 8) {
                            called.fixedSize()
                            within(folder).frame(idealWidth: 56, maxWidth: .infinity, alignment: .leading)
                        }
                    }
                    called.truncationMode(.middle)
                }
                .chatFont(size: ChatType.line).lineLimit(1)
                Spacer(minLength: 0)
                counts(file.added, file.removed)
            }
            .padding(.horizontal, 12).frame(minHeight: ChatType.row).contentShape(.rect)
            .accessibilityElement(children: .combine)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("chat-turn-file-" + file.path)
    }

    private func within(_ folder: String) -> some View {
        Text(verbatim: folder).chatFont(size: ChatType.small).foregroundStyle(Ink.secondary).truncationMode(.head)
    }

    private func counts(_ added: Int, _ removed: Int) -> some View {
        HStack(spacing: 6) {
            if added > 0 { Text(verbatim: "+\(added)").foregroundStyle(Ink.added) }
            if removed > 0 { Text(verbatim: "−\(removed)").foregroundStyle(Ink.removed) }
        }
        .chatFont(size: ChatType.small, digits: true).lineLimit(1).fixedSize()
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(added + removed > 0 ? Text("\(added) added, \(removed) removed") : Text(verbatim: ""))
    }

    private func more(_ words: String, _ action: @escaping () -> Void) -> some View {
        Button(action: action) {
            Text(verbatim: words).chatFont(size: ChatType.small, weight: .medium).foregroundStyle(Ink.secondary)
                .padding(.horizontal, 12).frame(minHeight: ChatType.row).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityIdentifier("chat-turn-files-more")
    }

    /// All that the turn changed; one whose files were not kept is shown with all that is changed now.
    private func all() {
        let alone = feed.shown(turn, in: host.repositories(of: terminal)).map(WorkPage.turn)
        fleet.open(alone ?? .changes, of: terminal.id, on: host)
    }
}
