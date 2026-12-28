import MoonshipBridge
import SwiftUI

// Lines over a chat's field that ask nothing (0.53): what weighs on the computer, who else works on the same task,
// and what the agent's extensions say of themselves.

/// The agent takes much of the memory of a computer that is short of it, with the way to put it to sleep where it can
/// be now.
struct ChatMemoryLine: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    /// What is said of it. One that sleeps takes none.
    static func says(_ feed: ChatFeed, _ terminal: Terminal) -> String? {
        guard !feed.over, ![.asleep, .waking].contains(terminal.facts.sleep) else { return nil }
        return feed.state?.memory
    }

    var body: some View {
        if let says = Self.says(feed, terminal) {
            let puts = if case .put = host.sleeping.offer([terminal.id]) { true } else { false }
            NetLine(
                .heavy, text: Text(verbatim: ChatWords.sentences(says)), textID: "chat-memory",
                actionTitle: puts ? Text("Put to Sleep") : nil, actionID: "chat-memory-sleep"
            ) {
                host.sleeping.put([terminal.id], alone: true, in: fleet) { words, lasts, undo in
                    fleet.say(words, in: terminal, lasts: lasts, undo: undo)
                }
            }
        }
    }
}

/// "3 others work on this", with the way to all of them beside each other.
struct ChatAbreastLine: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet

    /// `works`: one of them is still at it, or asks something.
    static func says(_ others: Int, _ works: Bool) -> String {
        if works {
            return others == 1 ? String(localized: "1 other works on this") : String(localized: "\(others) others work on this")
        }
        return others == 1 ? String(localized: "1 other worked on this") : String(localized: "\(others) others worked on this")
    }

    var body: some View {
        let all = host.projects.abreast(with: terminal.id)
        let others = all.count - 1
        let works = host.works(all)
        if others > 0 {
            HStack(spacing: Measure.gap) {
                Image(systemName: "arrow.triangle.branch").font(.footnote.weight(.semibold))
                    .foregroundStyle(Ink.secondary).accessibilityHidden(true)
                Text(Self.says(others, works))
                    .font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                    .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("chat-abreast")
                Button("Compare") { fleet.open(.abreast, of: terminal.id, on: host) }
                    .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
                    .accessibilityIdentifier("abreast-compare")
            }
            .padding(.horizontal, Measure.inset).padding(.vertical, 6).frame(minHeight: Measure.line)
            .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        }
    }
}

/// "Pi · indexing · 3 tests left": quiet, and in one line until a press has each of them on its own.
struct ChatStatusLine: View {
    let feed: ChatFeed
    @State private var isOpen = false

    static func shows(_ feed: ChatFeed) -> Bool { !feed.over && feed.state?.status.isEmpty == false }

    var body: some View {
        let all = (feed.state?.status ?? []).map { ChatVisible.text($0.text) }, name = feed.agentName
        Button {
            isOpen.toggle()
        } label: {
            VStack(alignment: .leading, spacing: 2) {
                if isOpen {
                    Text(verbatim: name).foregroundStyle(Ink.secondary)
                    ForEach(all.indices, id: \.self) { Text(verbatim: all[$0]).multilineTextAlignment(.leading) }
                } else {
                    Text(verbatim: ([name] + all).joined(separator: " · ")).foregroundStyle(Ink.secondary).lineLimit(1)
                }
            }
            .font(.footnote).frame(maxWidth: .infinity, minHeight: 28, alignment: .leading)
            .padding(.horizontal, Measure.inset).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityValue(isOpen ? Text("Expanded") : Text("Collapsed"))
        .accessibilityIdentifier("chat-status")
    }
}
