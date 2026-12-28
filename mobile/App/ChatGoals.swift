import MoonshipBridge
import SwiftUI

/// What the agent works on until it holds: "Goal: all tests pass · Not yet: two fail", with the way to end it. Once it
/// is met the line says so until the next message.
struct ChatGoalLine: View {
    let feed: ChatFeed
    let goal: ChatGoal
    @State private var ends = false

    static func words(_ goal: ChatGoal) -> String {
        let text = one(goal.text)
        if goal.met { return String(localized: "Goal met: \(text)") }
        guard let why = goal.why else { return String(localized: "Goal: \(text)") }
        return String(localized: "Goal: \(text) · Not yet: \(one(why))")
    }

    private static func one(_ words: String) -> String {
        ChatVisible.text(words.split(whereSeparator: \.isWhitespace).joined(separator: " "))
    }

    var body: some View {
        HStack(spacing: Measure.gap) {
            Image(systemName: goal.met ? "checkmark.circle" : "target").font(.footnote.weight(.semibold))
                .foregroundStyle(goal.met ? Ink.added : Ink.secondary).accessibilityHidden(true)
            Text(verbatim: Self.words(goal)).font(.subheadline).lineLimit(3)
                .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("chat-goal")
            if !goal.met, feed.state?.can.contains("goal") == true {
                Button("End Goal") {
                    ends = true
                    Task {
                        await _ = feed.ask(["do": "goal", "text": ""]).value
                        ends = false
                    }
                }
                .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
                .frame(minHeight: 32).disabled(ends || !feed.ready)
                .accessibilityIdentifier("chat-goal-end")
            }
        }
        .modifier(ChatLineGround())
    }
}

/// Beside the button to send, while nothing of a long conversation is kept at hand any more: what a press changes, all
/// of it or first a compaction.
struct ChatColdLine: View {
    let feed: ChatFeed
    let cold: ChatCold

    static func says(_ cold: ChatCold) -> String {
        cold.first
            ? String(localized: "The conversation is compacted first.")
            : String(localized: "All of this long conversation is read again.")
    }

    var body: some View {
        let tokens = ChatCount.tokens(cold.tokens)
        ChatFieldLine(
            symbol: "snowflake", words: Self.says(cold), id: "chat-cold", press: cold.first ? "Keep \(tokens)" : "Compact \(tokens)",
            pressID: "chat-cold-choose"
        ) {
            feed.ask(["do": "shorten", "first": !cold.first])
        }
    }
}

/// The servers that the conversation started, each with its address and the way to end it.
struct ChatServerRows: View {
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    @State private var ends = Set<Int>()
    @Environment(Fleet.self) private var fleet

    var body: some View {
        ForEach(feed.state?.servers ?? []) { one in
            HStack(spacing: 10) {
                Button {
                    if let url = one.url { _ = fleet.press(url, on: host, in: terminal) }
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: "localhost:\(String(one.port))").monospacedDigit()
                        let name = one.name.map(ReviewSource.visible)
                        if one.left {
                            Text(name.map { "\($0), goes on by itself" } ?? "Goes on by itself").modifier(Small())
                        } else if let name {
                            Text(verbatim: name).modifier(Small())
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                }
                .buttonStyle(.plain).disabled(one.url == nil)
                Button("Stop") {
                    guard ends.insert(one.port).inserted else { return }
                    Task {
                        await _ = feed.ask(["do": "end-server", "port": one.port]).value
                        ends.remove(one.port)
                    }
                }
                .buttonStyle(.plain).foregroundStyle(Brand.blue).frame(minHeight: Measure.target)
                .disabled(ends.contains(one.port) || !feed.ready)
                .accessibilityIdentifier("chat-server-stop-\(one.port)")
            }
        }
    }

    private struct Small: ViewModifier {
        func body(content: Content) -> some View { content.font(.footnote).foregroundStyle(Ink.secondary) }
    }
}
