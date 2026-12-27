import MoonshipBridge
import SwiftUI

extension ChatItem {
    /// Words a person reads in the chat itself: said by the agent, to it, or a note. No
    /// step is, no message that still waits, and nothing that a sub-agent says.
    var says: Bool {
        guard self["in"]?.string == nil else { return false }
        return switch kind {
        case "text", "note": text.contains { !$0.isWhitespace }
        case "user": state != "waiting"
        default: false
        }
    }

    /// A message of the person's own, wherever they wrote it.
    var own: Bool { theirs && says }

    /// The same, also while it waits.
    private var theirs: Bool {
        kind == "user" && self["in"]?.string == nil && self["task"] == nil
            && ["", "Terminal"].contains(self["by"]?.string ?? "")
    }

    /// One of these that waits to go or to be read: it goes on by itself, to after what is
    /// said until then.
    fileprivate var stillWaits: Bool { theirs && (state == "waiting" || self["unread"]?.bool == true) }
}

/// Where a person left off in a chat: a line, "New", over what was said while the app was
/// away, or the chat not in sight. It stays as they look away again, and goes as they
/// write or answer.
struct ChatLeftOff {
    /// The last words of a chat as it was looked at, and how long they were then.
    struct Place: Equatable {
        var id: String
        var long: Int
        /// What the last few messages and answers up to there say: by these it is found
        /// again once the chat's program counts its items anew.
        var said: [String]
        /// The person's messages that waited then: they are no words that came later.
        var waited: Set<String>
    }

    /// By how many of these a place is found.
    fileprivate static let knownBy = 3
    /// The connection may have ended with the app, which is known a moment after both
    /// are back: until then it is not said that nothing came.
    static let late: Duration = .seconds(3)

    /// The words that the line stands after.
    private(set) var after: Place?
    private var looks = false
    /// The last words there were as somebody looked away.
    private var left: Place?
    /// Somebody looks again, and what came meanwhile is not known yet.
    private var back = false
    /// The app was away.
    private var slept = false
    private var until: ContinuousClock.Instant?

    /// Nobody looks at the chat any more; `sleeps`: the app is away.
    mutating func leaves(_ items: [ChatItem], sleeps: Bool) {
        if looks, !back { (left, slept) = (.last(in: items), false) }
        // Gone again before it was known what came: that is new still.
        (looks, back) = (false, false)
        slept = slept || sleeps
    }

    mutating func comes() {
        guard !looks else { return }
        (looks, back, until) = (true, true, nil)
    }

    /// The chat has these items, and all that came is among them once it is `ready`.
    mutating func told(_ items: [ChatItem], ready: Bool, at now: ContinuousClock.Instant = .now) {
        guard looks else { return }
        if let place = after, let at = place.find(in: items) {
            if items[(at + 1)...].contains(where: place.wrote) {
                // Written meanwhile in its Terminal, or on another device.
                after = nil
            } else if items[at].id != place.id {
                after = .at(items, at, waited: place.waited)
            }
        }
        guard back else { return }
        guard ready else {
            until = nil
            return
        }
        // Past the moment that was waited for, the person saw it come.
        if until.map({ now < $0 }) ?? true {
            if let seen = left?.seen(in: items) {
                after = seen
            } else if left != nil, slept {
                // Where nothing came, a line from before stays.
                until = until ?? now + Self.late
                return
            }
        }
        (left, back, slept) = (nil, false, false)
    }

    /// The person wrote or answered here: they have read what is there.
    mutating func reads() { after = nil }

    /// Another conversation stands in this one's place.
    mutating func forget() { (after, left, back) = (nil, nil, false) }
}

extension ChatLeftOff.Place {
    /// How a message or an answer is known again: by how it begins. None of anything else.
    private static func words(_ item: ChatItem) -> String? {
        guard item.kind != "note", item.says else { return nil }
        return "\(item.kind) \(item.text.drop { $0.isWhitespace }.prefix(200))"
    }

    static func at(_ items: [ChatItem], _ at: Int, waited: Set<String> = []) -> Self {
        let said = Array(items[...at].lazy.reversed().compactMap(words).prefix(ChatLeftOff.knownBy))
        return Self(
            id: items[at].id, long: items[at].text.utf8.count, said: said.reversed(),
            waited: waited.union(waiting(items)))
    }

    private static func waiting(_ items: [ChatItem]) -> [String] { items.filter(\.stillWaits).map(\.id) }

    /// Where the last words of a chat are. One that is not read yet stands after answers
    /// that come before it is.
    static func last(in items: [ChatItem]) -> Self? {
        items.lastIndex { $0.says && !$0.stillWaits }.map { at(items, $0) }
    }

    /// Whether the person wrote it since.
    func wrote(_ item: ChatItem) -> Bool { item.own && !waited.contains(item.id) }

    /// Where it is among `items` now; nowhere where it is older than those.
    func find(in items: [ChatItem]) -> Int? {
        if let at = items.lastIndex(where: { $0.id == id }) { return at }
        let all = items.enumerated().compactMap { at, item in Self.words(item).map { (at: at, says: $0) } }
        for n in stride(from: all.count, to: 0, by: -1) {
            let alike = zip(all[..<n].reversed(), said.reversed()).prefix { $0.says == $1 }.count
            if alike > 0 && alike == said.count || alike > 1 && alike == n { return all[n - 1].at }
        }
        return nil
    }

    /// Whether its words went on since.
    private func grew(_ item: ChatItem) -> Bool { item.id == id && item.text.utf8.count > long }

    /// The words the line stands after, for one who saw all up to here: these, or those
    /// they wrote elsewhere since. None where nobody said more.
    func seen(in items: [ChatItem]) -> Self? {
        let here = find(in: items)
        var now = self
        now.waited.formUnion(Self.waiting(items))
        // Older than all that is held: a page may bring it yet.
        guard let at = [here, items.lastIndex(where: wrote)].compactMap(\.self).max() else {
            return items.contains(where: \.says) ? now : nil
        }
        if here == at, grew(items[at]) { return now }
        return items[(at + 1)...].contains { $0.says && !$0.own } ? .at(items, at, waited: waited) : nil
    }

    /// Before which of these rows the line stands: the first after its words and what is
    /// under them, the line of their turn where they folded into that, or they themselves
    /// where they went on. No message of the person's own is new to them.
    func over(_ rows: [ChatFeed.Row], _ items: [ChatItem]) -> Int? {
        guard let at = find(in: items) else { return nil }
        let item = items[at]
        let own = rows.lastIndex { $0.id == item.id }
        if let own, grew(item) { return own }
        let folds = item.turn.flatMap { turn in rows.firstIndex { $0.id == "turn-" + turn } }
        guard var from = own.map({ $0 + 1 }) ?? folds ?? rows.firstIndex(where: { $0.at > item.at }) else { return nil }
        let left = { (row: ChatFeed.Row) in
            switch row {
            case .steps, .agents: true
            default: false
            }
        }
        if own != nil, let next = rows[from...].firstIndex(where: { !left($0) }),
            case .foot = rows[next]
        {
            // What it left running in the background is over the buttons of its answer.
            from = next
        }
        return rows[from...].firstIndex {
            switch $0 {
            case .foot, .now, .moved: false
            case .user(let said): !said.own
            default: true
            }
        }
    }
}

/// Over the first thing that was said while the person was away.
struct ChatNewLine: View {
    var body: some View {
        HStack(spacing: 10) {
            line
            Text("New").chatFont(size: 12, weight: .semibold).foregroundStyle(Brand.blue).fixedSize()
            line
        }
        .frame(minHeight: 20)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-new")
    }

    private var line: some View { Rectangle().fill(Brand.blue.opacity(0.5)).frame(height: 1) }
}

/// The way to a chat's end; `new`: something was said there since it was left.
struct ChatToEnd: View {
    let new: Bool
    let press: () -> Void

    var body: some View {
        Button(action: press) {
            HStack(spacing: 6) {
                Image(systemName: "arrow.down").chatFont(size: 15, weight: .semibold)
                    .foregroundStyle(new ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(.primary))
                if new { Text("Jump to Latest").chatFont(size: 14, weight: .medium).lineLimit(1) }
            }
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .padding(.horizontal, new ? 14 : 0)
            .frame(minWidth: 40, minHeight: 40)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain).glassEffect(in: .capsule)
        .accessibilityLabel("Jump to Latest")
        .accessibilityValue(new ? Text("New") : Text(verbatim: ""))
        .accessibilityIdentifier("chat-to-end")
    }
}
