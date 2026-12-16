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

    @Test func defaultKeysPutEscTabControlTheArrowsAndReturnFirst() throws {
        let bar = KeyBarLayout.standard
        // Return answers a question asked with a list while the keyboard is down.
        #expect(
            bar.keys(leftSide: true).map { $0.cap(symbols: false) } == [
                "esc", "tab", "ctrl", "↑", "↓", "←", "→", "↩", "opt", "⇧",
            ])
        #expect(bar.keys(leftSide: false).map { $0.cap(symbols: false) }.joined() == "⌃C⌃D⌃Z⌃L/-|~:_$\u{60}\\&*!={}")
        #expect(bar == bar.validated())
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
    }

    @Test func addingMovingAndResettingRevealOnlyTheIntendedKey() {
        var bar = KeyBarLayout.standard
        let original = bar
        bar.toggle(.code(4), leftSide: true)
        #expect(bar.reveal(after: original) == "key-4")
        let added = bar
        bar.toggle(.control("C"), leftSide: true)
        #expect(bar.reveal(after: added) == "ctrl-C")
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
        bar.toggle(.control("C"), leftSide: true)
        bar.toggle(.code(1), leftSide: true)
        bar.toggle(.code(21), leftSide: false)
        let count = bar.right.count
        bar.move(IndexSet(integer: count - 1), to: 0, leftSide: false)
        #expect(bar.keys(leftSide: false).first == .code(21))
        #expect(bar.keys(leftSide: true).last == .control("C"))
        #expect(!bar.keys(leftSide: false).contains(.control("C")))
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
