import MoonshipBridge
import SwiftUI

extension ChatItem {
    /// Whether a step printed anything, or brought anything back.
    var prints: Bool {
        kind == "step" && ((self["cut"]?.int ?? 0) > 0 || !Printed.words(self["out"]?.string ?? "").allSatisfy(\.isWhitespace))
    }
}

/// What a finger held on a step offers: to copy what ran and all that it printed, the change it made or where its
/// file is, and to see it among all that ran in its turn.
struct ChatStepMenu: View {
    let step: ChatItem
    let feed: ChatFeed

    /// The file it read or changed.
    private var path: String? {
        guard ["read", "edit"].contains(step["verb"]?.string ?? "") else { return nil }
        return step["what"]?.string?.split(whereSeparator: \.isNewline).first.map(String.init)
    }

    /// The run of it that its turn tells of, once that is over.
    private var run: (turn: String, run: ChatRan.Run)? {
        guard let turn = step.turn, let run = feed.ran(in: turn)?.runs.first(where: { $0.step == step.id }) else { return nil }
        return (turn, run)
    }

    var body: some View {
        let command = step["verb"]?.string == "run" ? step.copied : ""
        if !command.isEmpty { copies("Copy Command", "doc.on.doc", command) }
        if step.prints {
            Button("Copy Output", systemImage: "text.alignleft") { feed.copyOutput(of: step) }
            if !command.isEmpty {
                Button("Copy Both", systemImage: "square.on.square") { feed.copyOutput(of: step, after: command) }
            }
        }
        if let diff = step["diff"]?.string, !diff.isEmpty { copies("Copy Change", "plusminus", ChatChangedRows.copied(diff)) }
        if let path { copies("Copy Path", "doc.on.doc", path) }
        if let log = step["log"]?.string { copies("Copy Path of Its Output", "folder", log) }
        if let run {
            Divider()
            Button("Show in What Ran", systemImage: "list.bullet") {
                feed.ranPath = [run.run]
                feed.sheet = .ran(run.turn)
            }
        }
        if let kind = ChatFeed.hideable(step) {
            Divider()
            ChatHideButton(kind: kind)
        }
    }

    private func copies(_ name: LocalizedStringKey, _ symbol: String, _ words: String) -> some View {
        Button(name, systemImage: symbol) { UIPasteboard.general.string = words }
    }
}

extension ChatFeed {
    /// So much of an output goes on the clipboard at most.
    static let mostCopied = 1 << 20

    /// All that a step printed goes on the clipboard, under the command where that goes too. Where only the end of
    /// it is here the rest is fetched first; of what is over a megabyte it is the last one, and is said to be.
    func copyOutput(of step: ChatItem, after command: String = "") {
        Task {
            var printed = step["out"]?.string ?? ""
            if (step["cut"]?.int ?? 0) > 0, step.state != "doing" {
                let told = try? await session.request(["do": "item", "id": step.id], again: false)["item"].flatMap { ChatItem($0) }
                guard let whole = told?["out"]?.string else {
                    problemWithSend = String(localized: "The output was not copied: its computer did not send all of it.")
                    return
                }
                printed = whole
            }
            let (words, all) = Self.end(of: Printed.words(printed))
            UIPasteboard.general.string = command.isEmpty ? words : command + "\n\n" + words
            UINotificationFeedbackGenerator().notificationOccurred(.success)
            if !all { problemWithSend = String(localized: "It printed more than 1 MB: the last megabyte was copied.") }
        }
    }

    /// The last of an output that is not too much for the clipboard, from the beginning of a line on, and whether
    /// that is all of it.
    static func end(of words: String, most: Int = mostCopied) -> (words: String, all: Bool) {
        let words = words.lastIndex { !$0.isNewline }.map { String(words[...$0]) } ?? ""
        guard words.utf8.count > most else { return (words, true) }
        let end = words.utf8.suffix(most)
        let from = end.firstIndex(of: 10).map { end.index(after: $0) } ?? end.startIndex
        return (String(decoding: end[from...].drop { $0 & 0xc0 == 0x80 }, as: UTF8.self), false)
    }
}
