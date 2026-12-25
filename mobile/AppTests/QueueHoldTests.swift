import Testing
import UIKit

@testable import Moonship
@testable import MoonshipBridge

/// A message that waits is held and moved among the others: which place it
/// has, and how far each of them goes to make room.
@Suite struct TheHeldMessage {
    /// Three of them, 40, 60 and 50 high and 10 apart: they begin at 0, 50 and
    /// 120, and the last ends at 170.
    private func held(_ id: String, line: HeldMessage.Line? = nil) throws -> HeldMessage {
        try #require(HeldMessage(id, of: ["a", "b", "c"], tall: [40, 60, 50], gap: 10, line: line))
    }

    @Test func eachOneMakesWayAsItsMiddleIsPassed() throws {
        var last = try held("c")
        last.move(by: -40)
        #expect(last.place == 2 && last.way(of: "c") == -40 && last.way(of: "b") == 0)
        last.move(by: -41)
        #expect(last.order == ["a", "c", "b"])
        #expect(last.way(of: "a") == 0 && last.way(of: "b") == 60 && last.way(of: "c") == -41)
        last.move(by: -101)
        #expect(last.order == ["c", "a", "b"] && last.way(of: "a") == 60 && last.way(of: "b") == 60)
        // Back over the same middle it goes back.
        last.move(by: -40)
        #expect(last.order == ["a", "b", "c"] && last.way(of: "b") == 0)

        var first = try held("a")
        first.move(by: 40)
        #expect(first.place == 0)
        first.move(by: 41)
        #expect(first.order == ["b", "a", "c"] && first.way(of: "b") == -50 && first.way(of: "c") == 0)
        first.move(by: 106)
        #expect(first.order == ["b", "c", "a"] && first.way(of: "c") == -50)
    }

    @Test func itStandsWhereTheRoomIsOnceItIsLetGoOf() throws {
        var last = try held("c")
        last.move(by: -95)
        last.rest()
        #expect(last.order == ["a", "c", "b"] && last.way(of: "c") == -70)
        // On its way there no other finger takes it along.
        last.move(by: 0)
        #expect(last.rests && last.order == ["a", "c", "b"] && last.way(of: "c") == -70)
        last = try held("c")
        last.move(by: -95)
        last.rest(home: true)
        #expect(last.order == ["a", "b", "c"] && last.way(of: "c") == 0 && last.way(of: "b") == 0)
    }

    /// Beyond the first and the last it goes along a little, and no further.
    @Test func thereIsNoPlaceBeyondTheFirstAndTheLast() throws {
        var last = try held("c")
        last.move(by: -132)
        #expect(last.place == 0 && last.way(of: "c") == -128)
        last.move(by: -5000)
        #expect(last.way(of: "c") > -144 && last.way(of: "c") < -143)
        last.move(by: 5000)
        #expect(last.place == 2 && last.way(of: "c") < 24 && last.way(of: "c") > 23)
        last.move(by: -5000)
        last.rest()
        #expect(last.way(of: "c") == -120)
        // One that waits alone has nowhere to go.
        #expect(HeldMessage("a", of: ["a"], tall: [40], gap: 10) == nil)
    }

    /// The line of one that is being changed keeps its place in the order.
    @Test func theLineOfOneThatIsBeingChangedStaysAtItsPlace() throws {
        // They begin at 0, 80 and 150, and the line at 50.
        var last = try held("c", line: .init(place: 1, tall: 20))
        #expect(last.way(of: nil) == 0)
        last.move(by: -140)
        #expect(last.order == ["c", "a", "b"])
        #expect(last.way(of: nil) == 10 && last.way(of: "a") == 90 && last.way(of: "b") == 60)
        // After all of them it stands still.
        var other = try held("c", line: .init(place: 3, tall: 20))
        other.move(by: -200)
        #expect(other.order == ["c", "a", "b"] && other.way(of: nil) == 0)
    }

    /// Others came, went and were moved while it was held: it stands right behind
    /// the one it was put behind, or behind the nearest before that which waits.
    @Test func itStandsBehindTheSameOneWhateverWaitsByNow() throws {
        var last = try held("c")
        last.move(by: -41)
        #expect(last.order == ["a", "c", "b"])
        #expect(last.order(of: ["b", "a", "c", "d"]) == ["b", "a", "c", "d"])
        #expect(last.order(of: ["a", "b", "c"]) == ["a", "c", "b"])
        #expect(last.order(of: ["b", "c"]) == ["c", "b"])
        #expect(last.order(of: ["a", "b"]) == nil)
        last = try held("c")
        #expect(last.order(of: ["a", "d", "c"]) == ["a", "c", "d"])
        #expect(last.reach == 170)
    }
}

/// The messages that wait in a chat, under a finger.
@MainActor @Suite struct TheMessagesInTheHand {
    /// Three of them, 40 high and 10 apart, and what moves them.
    private func three() async throws -> (talk: ScriptedChat, carry: QueueCarry, ids: [String]) {
        let talk = try await ScriptedChat()
        try await talk.appear()
        for words in ["One", "Two", "Three"] { _ = try await talk.wait(words) }
        return (talk, QueueCarry(), talk.feed.queued.map(\.id))
    }

    /// The finger takes the third at 120, goes to each of these heights, and leaves
    /// it so. Whether that opens its menu.
    private func hold(
        _ talk: ScriptedChat, _ carry: QueueCarry, _ ids: [String], to heights: [CGFloat], _ end: HoldToMove.Step
    ) -> Bool {
        let id = ids[2]
        func say(_ step: HoldToMove.Step, _ y: CGFloat) -> Bool {
            carry.hold(step, y, id, of: talk.feed) { HeldMessage(id, of: ids, tall: [40, 40, 40], gap: 10) }
        }
        #expect(!say(.began, 120) && carry.held?.id == id && carry.reach == nil)
        for y in heights { #expect(!say(.moved, y)) }
        return say(end, heights.last ?? 120)
    }

    @Test func letGoOfElsewhereItIsPutThereAndHasNoMenu() async throws {
        let (talk, carry, ids) = try await three()
        defer { talk.end() }
        #expect(!hold(talk, carry, ids, to: [100, 40, 10], .ended))
        try await talk.until { talk.asked("move").count == 1 && carry.held == nil }
        #expect(talk.asked("move").first?["place"] as? Int == 0)
        #expect(carry.shown(talk.feed).map(\.id) == [ids[2], ids[0], ids[1]])
    }

    /// A call or another screen takes it out of the hand: nobody put it there.
    @Test func whatEndsTheHoldPutsItNowhere() async throws {
        let (talk, carry, ids) = try await three()
        defer { talk.end() }
        #expect(!hold(talk, carry, ids, to: [100, 40, 10], .cancelled))
        try await talk.until { carry.held == nil }
        #expect(talk.asked("move").isEmpty && carry.shown(talk.feed).map(\.id) == ids)
    }

    /// Who only holds one asks for its menu, whatever another device does with the
    /// order meanwhile. Who carried it away and brought it back asks for nothing.
    @Test func onlyOneThatStayedOpensItsMenuAndItLeavesTheOrderAlone() async throws {
        let (talk, carry, ids) = try await three()
        defer { talk.end() }
        #expect(!hold(talk, carry, ids, to: [60, 119], .ended))
        try await talk.until { carry.held == nil }
        #expect(talk.asked("move").isEmpty)
        let id = ids[2]
        func say(_ step: HoldToMove.Step, _ y: CGFloat) -> Bool {
            carry.hold(step, y, id, of: talk.feed) { HeldMessage(id, of: ids, tall: [40, 40, 40], gap: 10) }
        }
        #expect(!say(.began, 120) && !say(.moved, 117))
        talk.feed.ask(["do": "move", "id": ids[1], "place": 0])
        try await talk.until { talk.feed.queued.first?.id == ids[1] }
        #expect(carry.shown(talk.feed).map(\.id) == ids)
        #expect(say(.ended, 117))
        try await talk.until { carry.held == nil }
        #expect(talk.asked("move").count == 1 && carry.shown(talk.feed).map(\.id) == [ids[1], ids[0], ids[2]])
    }

    /// A finger that lies where a test says, on a display that lies on its side: asked in
    /// no view, the system tells the place on that as it is held upright.
    private final class Finger: UILongPressGestureRecognizer {
        var at: CGFloat = 0
        override func location(in view: UIView?) -> CGPoint {
            guard let view else { return CGPoint(x: at, y: 100) }
            return self.view?.window?.convert(CGPoint(x: 100, y: at), to: view) ?? .zero
        }
    }

    /// Near an end of what is seen the conversation goes on by itself, as far as
    /// there is more that waits.
    @Test func theConversationGoesOnUnderOneThatIsHeldAtAnEdge() throws {
        let scene = try #require(UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let window = UIWindow(windowScene: scene)
        window.frame = CGRect(x: 0, y: 0, width: 400, height: 600)
        // What waits, 1200 high, at the end of 2000.
        let (list, waits) = (
            UIScrollView(frame: window.bounds), UIView(frame: CGRect(x: 0, y: 800, width: 400, height: 1200))
        )
        list.contentInsetAdjustmentBehavior = .never
        list.contentSize = CGSize(width: 400, height: 2000)
        list.contentOffset.y = 1400
        list.addSubview(waits)
        window.addSubview(list)
        window.isHidden = false
        let (finger, scroll) = (Finger(), HoldScroll())
        defer {
            scroll.ends()
            window.isHidden = true
        }
        waits.addGestureRecognizer(finger)
        var (went, y) = (false, CGFloat(0))
        func goes(to at: CGFloat, for seconds: Int) {
            finger.at = at
            scroll.hears(finger.location(in: waits).y)
            for _ in 0..<seconds * 60 { scroll.goes(for: 1 / 60) }
        }
        finger.at = 500
        scroll.begins(
            finger, finger.location(in: waits).y,
            HoldToMove(among: "", reach: { went ? 1200 : nil }) { step, now in if step == .moved { y = now } })
        // Only held, it leaves the conversation where it is.
        goes(to: 10, for: 1)
        #expect(list.contentOffset.y == 1400)
        went = true
        goes(to: 300, for: 1)
        #expect(list.contentOffset.y == 1400)
        goes(to: 10, for: 3)
        #expect(list.contentOffset.y == 800 && y == 10)
        goes(to: 590, for: 3)
        #expect(list.contentOffset.y == 1400 && y == 1190)
    }
}
