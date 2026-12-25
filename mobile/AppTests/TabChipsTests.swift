import SwiftUI
import Testing
import UIKit

@testable import Moonship

/// The strip of tabs on top of a session: how much of a name stands in it, and
/// what is in sight of the open one.
@MainActor @Suite(.serialized) struct TabChipsTests {
    /// The cases of Android's strip.
    @Test func aTabIsWholeWhileAllHaveRoomAndTheLongestGivesWayFirst() {
        #expect(TabLine.most([60, 240, 100], room: 400, least: 160) == .infinity)
        #expect(TabLine.most([340], room: 340, least: 160) == .infinity)
        #expect(TabLine.most([], room: 340, least: 160) == .infinity)
        // The long one has what the short ones leave, and two that are long
        // have it in equal parts.
        #expect(TabLine.most([60, 240, 100], room: 390, least: 160) == 230)
        #expect(TabLine.most([60, 240, 300], room: 400, least: 160) == 170)
        // Only a line that scrolls holds each to its measure.
        #expect(TabLine.most([60, 240, 300], room: 379, least: 160) == 160)
        #expect(TabLine.most(Array(repeating: 240, count: 9), room: -20, least: 160) == 160)
    }

    @MainActor private final class Shown {
        let window: UIWindow
        let line: UIScrollView
        init(_ window: UIWindow, _ line: UIScrollView) { (self.window, self.line) = (window, line) }

        /// Where a tab stands in what is seen of the line, from its beginning.
        func place(_ id: Int) -> ClosedRange<CGFloat>? {
            let tab = ScriptedChat.element(in: window) { ScriptedChat.name(of: $0) == "tab-\(id)" }
            guard let frame = tab?.accessibilityFrame, frame.width > 0 else { return nil }
            let seen = UIAccessibility.convertToScreenCoordinates(line.bounds, in: line)
            return frame.minX - seen.minX...frame.maxX - seen.minX
        }
    }

    /// The strip with these names, as wide as beside a phone's buttons.
    private func show(_ names: [String], open: Int, width: CGFloat = 210) async throws -> Shown {
        ScriptedChat.heard
        let scene = try #require(
            UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let tabs = names.enumerated().map { at, name in
            TabChips<Int>.Item(id: at, title: name, agent: "claude", testID: "tab-\(at)")
        }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = UIHostingController(
            rootView: TabChips(tabs: tabs, selected: .constant(open)).frame(width: width))
        window.isHidden = false
        func line(in view: UIView) -> UIScrollView? {
            (view as? UIScrollView) ?? view.subviews.lazy.compactMap { line(in: $0) }.first
        }
        for _ in 0..<60 where line(in: window).map({ $0.contentSize.width > 0 }) != true {
            try await Task.sleep(for: .milliseconds(50))
        }
        // It is laid out again once it knows how much is seen of it.
        try await Task.sleep(for: .milliseconds(400))
        return Shown(window, try #require(line(in: window)))
    }

    private let long = "writes notes.txt and asks for the password.py check"

    /// Alone it has the whole line, and both ends of it are in sight: the open
    /// tab was brought to the middle, and of a long name only that was read.
    @Test func aLongNameAloneFitsIntoTheLine() async throws {
        let shown = try await show([long], open: 0)
        defer { shown.window.isHidden = true }
        #expect(shown.line.contentSize.width <= shown.line.bounds.width + 1)
        let place = try #require(shown.place(0))
        #expect(place.lowerBound >= -1 && place.upperBound <= 211)
        // A short one is no wider for it.
        let short = try await show(["zsh"], open: 0)
        defer { short.window.isHidden = true }
        #expect(try #require(short.place(0)).upperBound < 90)
    }

    /// Among others it is in sight whole, with the beginning of the next.
    @Test func aLongNameLeavesTheNextTabInSight() async throws {
        let shown = try await show(["Fix the list", long, "Review of the renderer"], open: 1)
        defer { shown.window.isHidden = true }
        let (open, next) = (try #require(shown.place(1)), try #require(shown.place(2)))
        #expect(open.lowerBound >= -1 && open.upperBound <= 211)
        #expect(next.lowerBound < 190)
    }
}
