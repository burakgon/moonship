import MoonshipBridge
import SwiftUI
import UIKit

/// Where a chat stands that is opened, one choice for every chat on this phone.
enum ChatOpens: String {
    case end, message

    static let key = "chat-opens"
    static var current: ChatOpens { UserDefaults.standard.string(forKey: key).flatMap(ChatOpens.init(rawValue:)) ?? .end }
}

/// The choice of it, beside how much of the work a chat shows.
struct ChatOpensSwitch: View {
    @AppStorage(ChatOpens.key) private var opens = ChatOpens.end

    var body: some View {
        Toggle("Open at Your Last Message", isOn: Binding { opens == .message } set: { opens = $0 ? .message : .end })
            .toggleStyle(GreenSwitch())
            .accessibilityIdentifier("chat-opens")
    }
}

/// A message sent from here, which stands at the top of the view: what answers it is written into the
/// room under it, and so is read from its beginning. The end is not followed meanwhile.
struct ChatTop: Equatable {
    /// How far its answer is.
    enum Answer: Equatable {
        /// Nothing answers it yet.
        case none
        case written
        /// All of it is there, or none will come; the list has not taken note of that.
        case over
        /// The list goes on as at any other time, but for the room.
        case past
    }

    /// Its row. One said into the turn at work has it in the cell of that turn.
    let row: String
    /// Where on the screen its row begins while the list is at its end: what is missing for that under
    /// the last row is left free. Nil at first, as `y(high:room:)` has it.
    var y: CGFloat?
    /// Nobody has moved the list since, which goes along with it where what is over it changes.
    var sticks = true
    var answer = Answer.none

    var isOver: Bool { answer == .over || answer == .past }

    /// A message that nothing answers for so long lets go of the list: a command, or one that was lost.
    static let patience: Duration = .seconds(30)

    /// Where the row of a message begins on the screen, `high` in a view that is `room` high: its bubble
    /// as far from the edge as the first of a chat is, and of a long one, or in large type, as much over
    /// the edge as its answer needs to begin in the upper half.
    @MainActor static func y(high: CGFloat, room: CGFloat) -> CGFloat {
        let lead = ChatListLayout.top - ChatFeed.Row.over
        return min(lead, room / 2 - high)
    }

    /// How far the answer to a message is; nil where that is in the conversation no more. Said into a
    /// turn it is answered there, or in the next one where the agent did not come to read it before.
    static func answer(to id: String, in items: [ChatItem]) -> Answer? {
        guard let at = items.lastIndex(where: { $0.id == id }) else { return nil }
        let item = items[at]
        guard item.state != "failed" else { return .over }
        if let within = item.turn, let turn = items.last(where: { $0.id == within && $0.kind == "turn" }) {
            guard let end = turn["end"]?.string else { return .written }
            guard item["unread"]?.bool == true, end != "stopped" else { return .over }
        }
        guard let turn = items[at...].first(where: { $0.kind == "turn" }) else { return Answer.none }
        return turn["end"] == nil ? .written : .over
    }
}

/// The way of such a message to the top, from where it was drawn as it went: the longer, the more time
/// it has. Rows that come or grow on the way change where it goes, and nothing else.
@MainActor final class ChatRise: NSObject {
    private var link: CADisplayLink?
    private var began: CFTimeInterval?
    private let time: TimeInterval
    /// So much of the way is behind it, 1 at the end; false where it goes no further.
    private let goes: (_ part: CGFloat) -> Bool

    init(_ way: CGFloat, of room: CGFloat, in window: UIWindow?, _ goes: @escaping (_ part: CGFloat) -> Bool) {
        time = Self.time(way, of: room)
        self.goes = goes
        super.init()
        let link = CADisplayLink(target: self, selector: #selector(tick))
        link.hastens(in: window)
        link.add(to: .main, forMode: .common)
        self.link = link
    }

    static func time(_ way: CGFloat, of room: CGFloat) -> TimeInterval {
        0.2 + 0.28 * min(1, abs(way) / max(1, room))
    }

    /// Quick at first, and slow as it arrives.
    static func part(_ time: Double) -> CGFloat { 1 - pow(1 - min(1, max(0, time)), 4) }

    func stop() {
        link?.invalidate()
        link = nil
    }

    @objc private func tick(_ link: CADisplayLink) {
        let from = began ?? link.timestamp
        began = from
        let part = Self.part((link.targetTimestamp - from) / time)
        if !goes(part) || part >= 1 { stop() }
    }
}
