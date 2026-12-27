import MoonshipBridge
import SwiftUI

/// What goes on at a conversation's end, as its last line says it.
struct ChatGoing: Equatable {
    /// In the phone's words.
    let words: String
    /// Since when, and until when where it is tried again then, by its computer's clock.
    var since: Double?
    var until: Double?
    /// How many lines the words may take: a stop that is not heard says what another does.
    var lines = 1

    init(_ words: String, since: Double? = nil, until: Double? = nil) {
        (self.words, self.since, self.until) = (words, since, until)
    }

    private init(_ now: ChatNow, step: ChatItem?) {
        self.init(ChatWords.shared.now(now.text, step: step), since: now.since, until: now.until)
    }

    /// Under these rows; nothing where one of them says it already: the last, where that is
    /// the step it speaks of or one that a sub-agent does in that, or the line of an open
    /// thought. For its sub-agents it waits in the row over the field.
    init?(_ state: ChatState?, of items: [ChatItem], after rows: [ChatFeed.Row]) {
        guard let state else { return nil }
        if state.compacting != nil || state.phase == "compacting" {
            self.init(String(localized: "Compacting the conversation"), since: state.compacting)
        } else if let words = Self.words(going: state["going"]?.string) {
            self.init(words)
        } else if let now = state.now, !Self.says(now, rows),
            now.agents == 0 || !items.contains(where: { $0.helper && $0.state == "doing" })
        {
            self.init(now, step: now.item.flatMap { id in items.last { $0.id == id } })
            if state.phase == "stopping" { lines = 2 }
        } else {
            return nil
        }
    }

    /// Its Terminal's program is asked to show another conversation.
    private static func words(going: String?) -> String? {
        switch going {
        case "back": String(localized: "Going back…")
        case "undo": String(localized: "Undoing…")
        case "new": String(localized: "Beginning a new conversation…")
        default: nil
        }
    }

    private static func says(_ now: ChatNow, _ rows: [ChatFeed.Row]) -> Bool {
        guard let id = now.item else { return false }
        switch rows.last {
        case .steps(_, _, let shown, _):
            if let last = shown.last, [last.id, last["in"]?.string].contains(id) { return true }
        case .agents: if rows.last?.holds(id) == true { return true }
        default: break
        }
        return rows.contains { if case .thought(let item) = $0 { item.id == id } else { false } }
    }

    /// The same for an open thought, whose line this is: what it is about, once it has said
    /// so.
    init(thought: ChatItem, _ state: ChatState?) {
        if let now = state?.now, now.item == thought.id {
            self.init(now, step: thought)
        } else {
            self.init(String(localized: "Thinking"))
        }
    }
}

extension ChatItem {
    /// It has no words, or none yet.
    var blank: Bool { text.allSatisfy(\.isWhitespace) }
}

/// One quiet line behind the sign that turns: what goes on, and for how long, or how long
/// until it is tried again. As high as what stands under an answer, which takes its place as
/// the turn ends. `open`: its words can be opened, and whether they are.
struct ChatGoingLine: View {
    let going: ChatGoing
    var open: Bool?
    var height: CGFloat = 32
    let feed: ChatFeed
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        let line = AnyLayout.timed(size, spacing: ChatType.gap)
        HStack(spacing: ChatType.gap) {
            ProgressView().controlSize(.small).frame(width: mark).accessibilityHidden(true)
            line {
                Text(verbatim: going.words).chatFont(size: ChatType.line)
                    .lineLimit(going.lines * (size.isAccessibilitySize ? 3 : 1)).multilineTextAlignment(.leading)
                if going.since != nil || going.until != nil {
                    ChatClock(since: going.since, until: going.until, feed: feed)
                        .chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.tertiary).fixedSize()
                }
            }
            if let open {
                Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
                    .rotationEffect(.degrees(open ? 90 : 0)).accessibilityHidden(true)
            }
        }
        .foregroundStyle(Ink.secondary)
        .frame(minHeight: height).contentShape(.rect)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.updatesFrequently)
    }
}

extension AnyLayout {
    /// What goes on, and for how long beside it; at the largest sizes under it, for beside the
    /// words it broke one of them in two.
    static func timed(
        _ size: DynamicTypeSize, _ alignment: VerticalAlignment = .center, spacing: CGFloat
    ) -> AnyLayout {
        size.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 2))
            : AnyLayout(HStackLayout(alignment: alignment, spacing: spacing))
    }
}

/// How long something has gone on, or how long until it does again. It tells itself on:
/// these words alone are drawn anew each second.
struct ChatClock: View {
    var since: Double?
    var until: Double?
    let feed: ChatFeed

    var body: some View {
        TimelineView(.seconds(of: until ?? since ?? 0, feed)) { tick in
            if let words = Self.words(since: since, until: until, at: feed.clock(tick.date)) { Text(verbatim: words) }
        }
    }

    static func words(since: Double?, until: Double?, at now: Date) -> String? {
        if let until {
            let left = until / 1000 - now.timeIntervalSince1970
            if left > 0, left < 24 * 3600, let time = ChatTime.duration(Int(left.rounded(.up)) * 1000) {
                return String(localized: "chat.until %@", defaultValue: "in \(time)")
            }
        }
        return since.flatMap { ChatTime.since($0, at: now) }
    }
}

extension TimelineSchedule where Self == PeriodicTimelineSchedule {
    /// Each second of something that began, or will be, at a time of the chat's computer:
    /// just after that is one second more, so that no second is told late or twice.
    @MainActor static func seconds(of at: Double, _ feed: ChatFeed) -> PeriodicTimelineSchedule {
        let ahead = feed.clock(Date(timeIntervalSince1970: 0)).timeIntervalSince1970
        return .periodic(from: Date(timeIntervalSince1970: at / 1000 - ahead + 0.02), by: 1)
    }
}
