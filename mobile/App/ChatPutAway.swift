import MoonshipBridge
import SwiftUI

// A chat's own menu pins it and puts it away, as its row in the list does; one that was put away says so at its end.

extension Computer {
    /// The row of the list that a conversation stands in: what a person puts away from its chat is that.
    func markedRow(of id: TerminalID) -> MarkedRow {
        let work = projects.row(for: id)?.workspace
        if let work, putAway(.workspace(work.id.word)) != nil { return .workspace(work.id.word) }
        if putAway(.terminal(id)) != nil { return .terminal(id) }
        guard let work, let entry = entries.first(where: { $0.row.terminals.contains(id) }), entry.place == .task, !entry.each
        else { return .terminal(id) }
        return .workspace(work.id.word)
    }

    /// Whether it is put away, by the marks alone: asked for with each word of the list.
    func putMark(of id: TerminalID) -> (row: MarkedRow, mark: RowMark)? {
        guard keepsList else { return nil }
        let rows = [projects.row(for: id)?.workspace.map { MarkedRow.workspace($0.id.word) }, .terminal(id)]
        return rows.compactMap(\.self).lazy.compactMap { row in self.putAway(row).flatMap { _ in self.mark(row).map { (row, $0) } } }.first
    }
}

/// Pin, Snooze Until… and Done in the menu of a chat's title.
struct ChatPutItems: View {
    let host: Computer
    let id: TerminalID
    let say: SleepVoice

    var body: some View {
        if host.online, host.keepsList {
            let pinned = host.layout.pins.contains(id)
            Section {
                Button(pinned ? "Unpin" : "Pin to Top", systemImage: pinned ? "pin.slash" : "pin") { host.perform(.pin(id, !pinned)) }
                    .accessibilityIdentifier("chat-pin")
                if host.putMark(of: id) == nil {
                    Menu("Snooze Until…", systemImage: "clock") {
                        ForEach(SnoozeChoice.allCases) { choice in
                            if let seconds = choice.seconds() {
                                Button(choice.title) { put(["snooze"], ["+\(seconds)"]) }
                            }
                        }
                    }
                    .accessibilityIdentifier("chat-snooze")
                    Button("Mark as Done", systemImage: "checkmark.circle") { put(["done"]) }.accessibilityIdentifier("chat-done")
                } else {
                    Button("Bring Back", systemImage: "arrow.uturn.backward") { put(["restore"]) }.accessibilityIdentifier("chat-back")
                }
            }
        }
    }

    private func put(_ before: [String], _ after: [String] = []) {
        let words = before + [host.markedRow(of: id).word] + after
        Task { if let why = await host.list(words) { _ = say(ChatWords.local(why), false, nil) } }
    }
}

/// At a chat's end, over its field: that it is put away, until when, and the way back.
struct ChatPutLine: View {
    let host: Computer
    let id: TerminalID
    let mark: (row: MarkedRow, mark: RowMark)
    @State private var goes = false

    static func words(_ mark: RowMark, now: UInt64) -> String {
        switch mark.put {
        case .snoozed(let until): String(localized: "Snoozed until \(ProfileWords.when(until, now: now))")
        case .archived: String(localized: "put.archived", defaultValue: "Archived")
        case .done:
            switch mark.why {
            case .merged: String(localized: "Done when its pull request was merged")
            case .untouched: String(localized: "Done when it was left untouched")
            default: String(localized: "Done")
            }
        }
    }

    var body: some View {
        HStack(spacing: Measure.gap) {
            Image(systemName: snoozed ? "clock" : "checkmark.circle").font(.footnote).foregroundStyle(Ink.secondary)
                .accessibilityHidden(true)
            Text(verbatim: Self.words(mark.mark, now: host.clockNow)).font(.subheadline).foregroundStyle(Ink.secondary)
                .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("chat-put")
            Button("Bring Back") {
                goes = true
                Task {
                    _ = await host.list(["restore", mark.row.word])
                    goes = false
                }
            }
            .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
            .frame(minHeight: 32).disabled(goes || !host.online).accessibilityIdentifier("chat-put-back")
        }
        .modifier(ChatLineGround())
    }

    private var snoozed: Bool { if case .snoozed = mark.mark.put { true } else { false } }
}

/// An answer goes to another app as its words, through the system's sheet.
struct ChatShareAnswer: View {
    let answer: ChatItem

    var body: some View {
        ShareLink(item: answer.copied) { Label("Share…", systemImage: "square.and.arrow.up") }
            .accessibilityIdentifier("chat-share")
    }
}
