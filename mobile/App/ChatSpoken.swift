import MoonshipBridge
import SwiftUI
import UIKit

/// How a chat that is in front stands, told to who does not see it: VoiceOver says it, and stays where it is.
struct ChatSpoken: View {
    let feed: ChatFeed
    /// Nothing is over it.
    let inFront: Bool
    @Environment(\.accessibilityVoiceOverEnabled) private var speaks

    /// What there is to say of it.
    struct Stand: Equatable {
        var works = false
        /// The card that asks, and what it asks.
        var asks: String?
        var asked: String?
        /// The last turn that is over, how, and the answer it ended with.
        var turn: String?
        var end: String?
        var answer: String?

        /// What is new since `before`; nil where that is nothing to be said.
        func says(since before: Stand, bundle: Bundle = .main) -> String? {
            if let asks, asks != before.asks { return String(localized: "Asks you: \(asked ?? "")", bundle: bundle) }
            if works, !before.works, asks == nil { return String(localized: "Working", bundle: bundle) }
            guard !works, let turn, turn != before.turn || end != before.end else { return nil }
            switch end {
            case "done":
                let done = String(localized: "Finished", bundle: bundle)
                return answer.map { done + ". " + $0 } ?? done
            case "failed": return String(localized: "Failed", bundle: bundle)
            case "stopped": return String(localized: "Stopped", bundle: bundle)
            default: return nil
            }
        }
    }

    var body: some View {
        if speaks, inFront, feed.ready {
            Color.clear.frame(width: 0, height: 0).accessibilityHidden(true)
                .onChange(of: feed.standing) { before, now in
                    guard let words = now.says(since: before) else { return }
                    var said = AttributedString(words)
                    said.accessibilitySpeechAnnouncementPriority = .high
                    AccessibilityNotification.Announcement(said).post()
                }
        }
    }
}

extension ChatFeed {
    /// How it stands, as it is said.
    var standing: ChatSpoken.Stand {
        var stand = ChatSpoken.Stand()
        stand.works = ["working", "starting", "compacting"].contains(phase)
        if let asked {
            stand.asks = asked.id
            let title = (asked["questions"]?.array?.first?["title"] ?? asked["title"])?.string ?? ""
            stand.asked = ChatVisible.text(ChatWords.local(title))
        }
        if let over = items.last(where: { $0.kind == "turn" }), let end = over["end"]?.string {
            (stand.turn, stand.end) = (over.id, end)
            // The beginning of it: all of it is read where it stands.
            let words = items.last { $0.kind == "text" && $0.turn == over.id && !$0.blank }?.copied ?? ""
            let plain = words.replacing(/[*_`#>|]+/, with: "").split(whereSeparator: \.isWhitespace).joined(separator: " ")
            stand.answer = plain.count > 300 ? plain.prefix(300) + "…" : plain.nilIfEmpty
        }
        return stand
    }
}

/// A light tick while an answer is written, for who chose that: one as it begins, and as it grows no more than three in a
/// second. The rule is T3 Code's.
struct ChatTicks: View {
    let feed: ChatFeed
    let inFront: Bool
    @State private var last = ContinuousClock.now
    @State private var of: String?

    static let gap = Duration.milliseconds(320)

    var body: some View {
        if Preferences.shared.ticksAnswers, inFront {
            Color.clear.frame(width: 0, height: 0).accessibilityHidden(true).onChange(of: feed.grown) { heard() }
        }
    }

    private func heard() {
        guard let answer = feed.items.last(where: { $0.kind == "text" }), answer.open, !answer.blank else { return }
        guard of != answer.id || .now - last >= Self.gap else { return }
        (of, last) = (answer.id, .now)
        Tick.written()
    }
}

/// The choice of it, beside what else all chats go by.
struct ChatTicksSwitch: View {
    var body: some View {
        Toggle("Tick While an Answer Is Written", isOn: Bindable(Preferences.shared).ticksAnswers)
            .toggleStyle(GreenSwitch())
            .accessibilityIdentifier("chat-ticks")
    }
}

/// What Return does on a keyboard with keys, in every chat's field.
struct ChatReturn: View {
    static let key = "chat-return-breaks"
    @AppStorage(key) private var breaks = false

    var body: some View {
        Toggle("Return Makes a New Line", isOn: $breaks).toggleStyle(GreenSwitch()).accessibilityIdentifier("chat-return")
    }
}
