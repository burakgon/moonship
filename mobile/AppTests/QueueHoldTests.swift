import CoreGraphics
import Testing

@testable import Moonship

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
}
