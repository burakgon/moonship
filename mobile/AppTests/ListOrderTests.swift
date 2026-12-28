import Foundation
import Testing

@testable import Moonship

private final class ListOrderMarker {}

/// The list stands in the order, and with the drawers open, that
/// `docs/cases/order.txt` says, the one table the window, the iPhone and
/// Android are tested by.
@Suite struct TheOrderOfTheList {
    private static let start: UInt64 = 1_000_000_000

    private static func ago(_ word: String, _ now: UInt64) throws -> UInt64 {
        guard word != "-" else { return 0 }
        let units: [Character: UInt64] = ["m": 60, "h": 3600, "d": 86400]
        return now - (try #require(UInt64(word.dropLast()))) * (try #require(word.last.flatMap { units[$0] }))
    }

    private static func set(_ row: inout ListOrder.Line, _ what: String) {
        (row.alive, row.front, row.pinned) = (false, false, false)
        for word in what.split(separator: ",") where word != "-" {
            switch word {
            case "works", "asks", "failed", "unread": row.alive = true
            case "front": row.front = true
            case "pin": row.pinned = true
            // Its project does not have its time: nobody wrote there.
            case "begun": break
            default: Issue.record("Unknown: \(word)")
            }
        }
    }

    private static func line(_ shown: ListOrder.Shown) -> String {
        guard shown.open else { return shown.key + "=-" }
        let more = shown.older > 0 ? ["+\(shown.older)"] : []
        return shown.key + "=" + (shown.rows.dropLast(shown.older) + more).joined(separator: ",")
    }

    /// Goes through cases in the words of `docs/cases/order.txt`: how many
    /// there were, and how many lists they looked at.
    private static func run(_ file: String) throws -> (cases: Int, lists: Int) {
        let lines = file.components(separatedBy: "\n")
        var (order, told, now, name) = (ListOrder(), [ListOrder.Told](), start, "")
        var (cases, seen) = (0, 0)
        for (at, text) in lines.enumerated() where !text.isEmpty && !text.hasPrefix("#") {
            let words = text.components(separatedBy: "\t")
            func project(_ key: String) throws -> Int {
                try #require(told.firstIndex { $0.key == key }, "line \(at + 1)")
            }
            func row(_ project: Int, _ key: String) throws -> Int {
                try #require(told[project].rows.firstIndex { $0.key == key }, "line \(at + 1)")
            }
            // What stands before the first thing that happens is one telling.
            if !["case", "project", "row", "shell", "new"].contains(words[0]) { _ = order.take(now, told) }
            switch (words[0], words.count) {
            case ("case", 2): (order, told, now, name, cases) = (ListOrder(), [], start, words[1], cases + 1)
            case ("project", 4):
                told.append(.init(key: words[1], pinned: words[3] == "pin", wrote: try ago(words[2], now)))
            case ("row", 5):
                var row = ListOrder.Line(key: words[2], wrote: try ago(words[3], now))
                set(&row, words[4])
                let one = try project(words[1])
                if !words[4].split(separator: ",").contains("begun") {
                    told[one].wrote = max(told[one].wrote, row.wrote)
                }
                told[one].rows.append(row)
            case ("shell", 3):
                let one = try project(words[1])
                told[one].shells = try ago(words[2], now)
                told[one].wrote = max(told[one].wrote, told[one].shells)
            case ("tells", 4):
                let (one, wrote) = (try project(words[1]), try ago(words[3], now))
                told[one].rows[try row(one, words[2])].wrote = wrote
                told[one].wrote = max(told[one].wrote, wrote)
            case ("new", 1): break
            case ("wait", 2): now += now - (try ago(words[1], now))
            case ("touch", 1): order.touch(now)
            case ("write", 3):
                let one = try project(words[1])
                let row = try row(one, words[2])
                // Two of one second are one after the other.
                now += 1
                (told[one].rows[row].wrote, told[one].wrote) = (now, now)
            case ("is", 4):
                let one = try project(words[1])
                set(&told[one].rows[try row(one, words[2])], words[3])
            case ("gone", 2): told.removeAll { $0.key == words[1] }
            case ("gone", 3): told[try project(words[1])].rows.removeAll { $0.key == words[2] }
            case ("open", 2): order.open(words[1], now)
            case ("shut", 2): order.shut(words[1])
            case ("more", 2): order.more(words[1])
            case ("go", 3):
                for one in told.indices {
                    for row in told[one].rows.indices {
                        told[one].rows[row].front = told[one].key == words[1] && told[one].rows[row].key == words[2]
                    }
                }
                order.open(words[1], now)
            case ("pin", 2), ("unpin", 2): told[try project(words[1])].pinned = words[0] == "pin"
            case ("list", _):
                #expect(order.take(now, told).map(line) == Array(words.dropFirst()), "line \(at + 1) of \(name)")
                seen += 1
            default: Issue.record("line \(at + 1): \(text)")
            }
        }
        return (cases, seen)
    }

    @Test func theListStandsAsTheSharedCasesSay() throws {
        let url = try #require(Bundle(for: ListOrderMarker.self).url(forResource: "order", withExtension: "txt"))
        let (cases, lists) = try Self.run(String(contentsOf: url, encoding: .utf8))
        #expect(cases >= 35 && lists >= 68, "\(cases) cases, \(lists) lists")
    }

    /// Whoever pins a row sees it go to the top of its project at once, also
    /// from under the line of the older ones, and back to its time as they
    /// unpin it. The window's test and Android's have the same case.
    @Test func aRowThatIsPinnedOrUnpinnedMovesAtOnce() throws {
        let words = """
            case|a pin moves a row at once
            project|a|10m|-
            row|a|a1|10m|-
            row|a|a2|20m|-
            row|a|a3|2d|-
            row|a|a4|3d|-
            touch
            list|a=a1,a2,+2
            is|a|a4|pin
            list|a=a4,a1,a2,a3
            is|a|a2|pin
            list|a=a2,a4,a1,a3
            is|a|a4|-
            list|a=a2,a1,a3,a4
            """
        let (cases, lists) = try Self.run(words.replacing("|", with: "\t"))
        #expect(cases == 1 && lists == 4)
    }

    /// The drawers a hand opened or shut stand so when the app begins again.
    @Test func whatAHandDidIsThereAgainWithTheApp() throws {
        func told(_ wrote: UInt64) -> [ListOrder.Told] {
            [.init(key: "a", wrote: wrote, rows: [.init(key: "a1", wrote: wrote)])]
        }
        var order = ListOrder()
        _ = order.take(Self.start, told(Self.start - 60))
        order.touch(Self.start)
        order.shut("a")
        let kept = try JSONDecoder().decode(
            [String: ListOrder.Hand].self, from: JSONEncoder().encode(order.hands))
        var again = ListOrder(hands: kept)
        #expect(again.take(Self.start + 9, told(Self.start - 60)).map(\.open) == [false])
        #expect(again.take(Self.start + 9, told(Self.start + 8)).map(\.open) == [true], "they wrote there")
        #expect(again.hands.isEmpty)
    }
}
