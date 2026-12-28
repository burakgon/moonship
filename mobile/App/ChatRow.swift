import MoonshipBridge
import SwiftUI

/// A conversation and its row in the list, by which it is put away from its own page.
extension ListComputer {
    /// The row a conversation is put away by: itself in a project's own folder and in no project,
    /// else all of the work it is in, as the list has it; `away` says whether one is. None for
    /// one of several on a branch, as the others would go with it, nor for one that another agent
    /// opened.
    func row(of terminal: TerminalID, away: (MarkedRow) -> Bool) -> MarkedRow? {
        guard layout.parents[terminal] == nil,
            let entry = entries().first(where: { $0.row.terminals.contains(terminal) })
        else { return nil }
        let all = entry.place == .task ? entry.row.workspace.map { MarkedRow.workspace($0.id.word) } : nil
        // Where all of it was put away together, it comes back together.
        if entry.each { return all.flatMap { away($0) ? $0 : nil } ?? .terminal(terminal) }
        return entry.spreads ? nil : all
    }
}

extension Computer {
    /// That of one here, where this computer keeps such marks.
    func row(of terminal: TerminalID) -> MarkedRow? {
        keepsList ? listing.row(of: terminal) { putAway($0) != nil } : nil
    }
}

extension Fleet {
    /// Puts the row of a conversation away for so long, and says so on its page, with the way
    /// back: the row itself is not in sight there. `time` is what it says of when that ends.
    func snooze(_ row: MarkedRow, on host: Computer, for seconds: Int, until time: String, in terminal: Terminal) {
        put(
            row, on: host, ["snooze", row.word, "+\(max(60, seconds))"],
            said: String(localized: "Snoozed until \(time)."), in: terminal)
    }

    private func put(_ row: MarkedRow, on host: Computer, _ words: [String], said: String, in terminal: Terminal) {
        Task {
            if let refused = await host.list(words) {
                say(ChatWords.sentences(refused), in: terminal)
                return
            }
            say(said, in: terminal) {
                Task {
                    guard let refused = await host.list(["restore", row.word]) else { return }
                    self.say(ChatWords.sentences(refused), in: terminal)
                }
            }
        }
    }
}
