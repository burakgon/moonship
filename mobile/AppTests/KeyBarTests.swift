import SwiftUI
import Testing
import UIKit

@testable import Moonship

struct KeyBarTests {
    @Test func visibleKeysFillEachBarWithoutHalfButtons() {
        for space in stride(from: CGFloat(44), through: 1250, by: 0.5) {
            for minimum: CGFloat in [40, 44, 57, 74] {
                let keys = KeyBandMetrics(available: space, minimum: minimum)
                let used = CGFloat(keys.visible) * (keys.width + 4) - 4
                guard keys.visible >= 1, keys.width >= 44, abs(used - space) < 0.01 else {
                    Issue.record("Key bar overflow for \(space) pt with a target of \(minimum) pt")
                    return
                }
            }
        }
        #expect(KeyBandMetrics(available: 0, minimum: 44).visible == 1)
        #expect(KeyBandMetrics(available: 188, minimum: 44).visible == 4)
    }

    @Test func keysInTheCapsuleStandSideBySideAndNeverShareLessThanAFingersWidth() {
        for space in stride(from: CGFloat(44), through: 900, by: 0.5) {
            let keys = KeyBandMetrics(available: space, minimum: 44, gap: 0)
            guard keys.visible >= 1, keys.width >= 44, abs(CGFloat(keys.visible) * keys.width - space) < 0.01 else {
                Issue.record("Keys do not fill a capsule of \(space) pt")
                return
            }
        }
        // A cover's row shows five: esc, tab, shift-tab, ctrl and ^C.
        #expect(KeyBandMetrics(available: 234, minimum: 44, gap: 0).visible == 5)
    }

    @Test func theDirectionKeyKeepsItsWayAndGoesFasterTheFurtherItIsPulled() {
        func way(_ x: CGFloat, _ y: CGFloat, from now: DirectionKey.Way? = nil) -> DirectionKey.Way? {
            DirectionKey.Way(CGSize(width: x, height: y), from: now)
        }
        #expect(way(0, 30) == .down && way(0, -30) == .up && way(30, 0) == .right && way(-30, 0) == .left)
        #expect(way(3, -5) == nil && way(5, 5, from: .down) == nil)
        // A slanted finger does not waver between two ways.
        #expect(way(20, 22) == .down && way(20, 22, from: .right) == .right && way(20, 30, from: .right) == .down)
        #expect(way(24, 22, from: .down) == .down && way(34, 22, from: .down) == .right)
        func pause(_ far: CGFloat) -> Int { DirectionKey.pause(70, pull: CGSize(width: 0, height: far)) }
        #expect(pause(8) == 70 && pause(16) == 70 && pause(40) == 49 && pause(90) == 23 && pause(500) == 23)
        #expect(DirectionKey.pause(30, pull: CGSize(width: -300, height: 0)) == 16)
    }

    @Test func aFingerOnAnEdgeOfTheDirectionKeyMeansThatWayAndOneInTheMiddleNone() {
        func edge(_ x: CGFloat, _ y: CGFloat) -> DirectionKey.Way? { DirectionKey.Way(at: CGSize(width: x, height: y)) }
        #expect(edge(0, -12.5) == .up && edge(0, 12.5) == .down && edge(-18, 0) == .left && edge(18, 0) == .right)
        #expect(edge(5, -9) == .up && edge(-6, 22) == .down && edge(-20, 10) == .left && edge(27, -18) == .right)
        #expect(edge(0, 0) == nil && edge(6, -5) == nil && edge(-9, 4) == nil)
    }

    @Test func theRowAsItCameLosesTheArrowsThatHaveTheirOwnKeyAndAnArrangedOneStays() throws {
        func read(_ left: [String]) throws -> KeyBarLayout {
            var saved = try #require(
                JSONSerialization.jsonObject(with: JSONEncoder().encode(KeyBarLayout.standard)) as? [String: Any])
            saved["left"] = left
            saved["symbols"] = true
            return try JSONDecoder().decode(KeyBarLayout.self, from: JSONSerialization.data(withJSONObject: saved))
                .validated()
        }
        let came =
            ([1, 3].map { StripKey.code($0) } + [.modifier(4)] + [9, 10, 7, 8, 2].map { StripKey.code($0) }
            + [.modifier(2), .modifier(1)]).map(\.id)
        let now = try read(came)
        #expect(now.keys(leftSide: true) == KeyBarLayout.standard.keys(leftSide: true) && now.symbols)
        let arranged = [came[0], came[3], came[1]]
        #expect(try read(arranged).keys(leftSide: true).map(\.id) == arranged)
    }

    @Test func defaultKeysPutEscTabShiftTabControlAndControlCInSight() throws {
        let bar = KeyBarLayout.standard
        // Shift-tab changes Claude Code's mode; the rest follow by scrolling.
        #expect(bar.keys(leftSide: true).map { $0.cap(symbols: false) } == ["esc", "tab", "⇧tab", "ctrl", "^C"])
        #expect(bar.keys(leftSide: false).map { $0.cap(symbols: false) }.joined() == "↩opt⇧^D^Z^L/-|~:_$\u{60}\\&*!={}")
        #expect(bar == bar.validated())
        // The row a person kept untouched from 0.18 to 0.30 becomes this one; nothing is lost from it.
        var before = try #require(
            JSONSerialization.jsonObject(with: JSONEncoder().encode(bar)) as? [String: Any])
        before["left"] = ["key-1", "key-3", "mod-4", "key-2", "mod-2", "mod-1"]
        before["right"] = ["ctrl-C", "ctrl-D", "ctrl-Z", "ctrl-L"] + StripKey.characters.prefix(15).map(\.id)
        let moved = try JSONDecoder().decode(KeyBarLayout.self, from: JSONSerialization.data(withJSONObject: before))
            .validated()
        #expect(moved.keys(leftSide: true) == bar.keys(leftSide: true))
        #expect(Set((moved.keys(leftSide: true) + moved.keys(leftSide: false)).map(\.id))
            .isSuperset(of: (before["left"] as? [String] ?? []) + (before["right"] as? [String] ?? [])))
        let keys = StripKey.common + StripKey.navigation + StripKey.functions + StripKey.controls + StripKey.characters
        let codes = keys.compactMap { if case .code(let n) = $0 { Int(n) } else { nil as Int? } }
        #expect(codes.sorted() == Array(1...14) + Array(21...55))
        #expect(Set(keys.map(\.id)).count == keys.count)
        for key in keys {
            #expect(StripKey.named(key.id) == key)
            #expect(!key.cap(symbols: true).isEmpty)
            #expect(!key.name.isEmpty)
        }
        #expect(!StripKey.code(2).repeats)
        #expect(!StripKey.code(1).repeats && !StripKey.code(3).repeats)
        #expect(StripKey.code(7).repeats && StripKey.code(4).repeats)
    }

    @Test func signsThatABuildTurnedOnByItselfGiveWayToNamesOnceAndAChoiceStays() throws {
        func read(_ mark: Bool?) throws -> KeyBarLayout {
            var saved = try #require(
                JSONSerialization.jsonObject(with: JSONEncoder().encode(KeyBarLayout.standard)) as? [String: Any])
            saved["symbols"] = true
            saved["symbolDefaultApplied"] = mark
            return try JSONDecoder().decode(KeyBarLayout.self, from: JSONSerialization.data(withJSONObject: saved))
                .validated()
        }
        #expect(try read(nil).symbols)
        var bar = try read(true)
        #expect(!bar.symbols && bar == .standard)
        bar.symbols = true
        let kept = try JSONDecoder().decode(KeyBarLayout.self, from: JSONEncoder().encode(bar)).validated()
        #expect(kept.symbols)
    }

    @Test @MainActor func editingAndNavigationSymbolsExistAndKeepTheirNames() {
        for key in StripKey.common + StripKey.navigation {
            for symbols in [true, false] {
                if let icon = key.icon(symbols: symbols) {
                    #expect(UIImage(systemName: icon) != nil, "Missing system symbol \(icon)")
                    #expect(!key.name.isEmpty)
                }
            }
        }
        #expect(StripKey.code(4).icon(symbols: false) == "delete.left")
        #expect(StripKey.code(6).icon(symbols: false) == "delete.right")
        #expect(StripKey.code(1).icon(symbols: false) == nil)
        #expect(StripKey.modifier(4).icon(symbols: true) == "control")
        #expect(StripKey.control("C").icon(symbols: true) == nil)
        for way in DirectionKey.Way.allCases {
            #expect(UIImage(systemName: "dpad." + way.name + ".filled") != nil)
            #expect(UIImage(systemName: "arrow." + way.name) != nil)
        }
    }

    /// The four arrows stand in one order over the keyboard, whether a chat
    /// or a Terminal is written in, and each is still its own key.
    @Test func theArrowsStandInOneOrder() {
        #expect(DirectionKey.Way.allCases == [.left, .down, .up, .right])
        #expect(DirectionKey.Way.allCases.map(\.rawValue) == [7, 10, 9, 8])
        #expect(Array(StripKey.navigation.prefix(4)) == DirectionKey.Way.allCases.map { StripKey.code($0.rawValue) })
        #expect(Set(StripKey.navigation).count == 12)
    }

    @Test func addingMovingAndResettingRevealOnlyTheIntendedKey() {
        var bar = KeyBarLayout.standard
        let original = bar
        bar.toggle(.code(4), leftSide: true)
        #expect(bar.reveal(after: original) == "key-4")
        let added = bar
        bar.toggle(.control("A"), leftSide: true)
        #expect(bar.reveal(after: added) == "ctrl-A")
        let moved = bar
        bar.toggle(.code(4), leftSide: false)
        #expect(bar.reveal(after: moved) == "key-4")
        let onRight = bar
        bar.symbols = true
        bar.horizontal = 60
        #expect(bar.reveal(after: onRight) == nil)
        bar.toggle(.code(4), leftSide: false)
        #expect(bar.reveal(after: onRight) == nil)
        let removed = bar
        bar.restoreKeys()
        #expect(bar.reveal(after: removed) == "key-1")
    }

    @Test func restoringTheLastKeyByTappingKeepsItVisibleOnItsOwnSide() throws {
        var bar = KeyBarLayout.standard
        for left in [true, false] {
            let last = try #require(bar.keys(leftSide: left).last)
            bar.toggle(last, leftSide: left)
            let removed = bar
            bar.toggle(last, leftSide: left)
            #expect(bar == .standard)
            #expect(bar.reveal(after: removed) == last.id)
            bar.toggle(last, leftSide: !left)
            let moved = bar
            bar.toggle(last, leftSide: left)
            #expect(bar.reveal(after: moved) == last.id)
        }
    }

    @Test func switchingSidesMovesOneKeyAndPreservesOrderAfterRestart() throws {
        var bar = KeyBarLayout()
        bar.toggle(.control("A"), leftSide: true)
        bar.toggle(.code(1), leftSide: true)
        bar.toggle(.code(21), leftSide: false)
        #expect(bar.keys(leftSide: false).last == .code(21))
        #expect(bar.keys(leftSide: true).last == .control("A"))
        #expect(!bar.keys(leftSide: false).contains(.control("A")))
        #expect(!bar.keys(leftSide: true).contains(.code(1)))
        let encoded = try JSONEncoder().encode(bar)
        let loaded = try JSONDecoder().decode(KeyBarLayout.self, from: encoded)
        #expect(loaded.validated() == bar)
        bar.restoreKeys()
        #expect(bar == .standard)
    }
    @Test func invalidOrMissingKeysAndIntervalsAreBounded() throws {
        let json = Data(
            #"{"left":["key-1","key-1","bad"],"right":["key-1","ctrl-Z"],"delay":-1,"horizontal":0,"vertical":12345,"symbols":true,"manual":false,"keepKeyboard":true}"#
                .utf8)
        var bar = try JSONDecoder().decode(KeyBarLayout.self, from: json).validated()
        #expect(bar.left == ["key-1"])
        #expect(bar.right == ["ctrl-Z"])
        #expect(bar.delay == 150 && bar.horizontal == 30 && bar.vertical == 220)
        bar.toggle(.code(1), leftSide: false)
        bar.toggle(.control("Z"), leftSide: false)
        bar.toggle(.character("\n"), leftSide: true)
        #expect(bar.left == ["key-1"] && bar.right == ["ctrl-Z"])
        bar.restoreKeys()
        #expect(bar.symbols && bar.keepKeyboard)
    }
}
