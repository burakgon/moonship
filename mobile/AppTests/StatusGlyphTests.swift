import SwiftUI
import UIKit
import XCTest

@testable import Moonship

/// The sign of an agent at work: it turns for hours, in many rows at once.
@MainActor final class StatusGlyphTests: XCTestCase {
    private var window: UIWindow?

    override func tearDown() async throws {
        window?.isHidden = true
        window?.rootViewController = nil
        window = nil
    }

    @discardableResult private func show(_ view: some View) throws -> UIView {
        let scene = try XCTUnwrap(
            UIApplication.shared.connectedScenes.lazy.compactMap { $0 as? UIWindowScene }.first)
        let root = UIHostingController(rootView: view)
        window?.isHidden = true
        window = UIWindow(windowScene: scene)
        window?.rootViewController = root
        window?.isHidden = false
        root.view.layoutIfNeeded()
        return root.view
    }

    private func arcs(in view: UIView) -> [WorkingArcView] {
        (view as? WorkingArcView).map { [$0] } ?? view.subviews.flatMap { arcs(in: $0) }
    }

    /// How often the app is woken in a second with eight signs in sight.
    private func wakes(_ state: StatusGlyph.State) throws -> Int {
        try show(HStack { ForEach(0..<8, id: \.self) { _ in StatusGlyph(state: state) } })
        // What a new window brings with it.
        RunLoop.main.run(until: .now + 1)
        var count = 0
        let observer = CFRunLoopObserverCreateWithHandler(
            nil, CFRunLoopActivity.afterWaiting.rawValue, true, 0
        ) { _, _ in count += 1 }
        CFRunLoopAddObserver(CFRunLoopGetMain(), observer, .commonModes)
        defer { CFRunLoopRemoveObserver(CFRunLoopGetMain(), observer, .commonModes) }
        RunLoop.main.run(until: .now + 1)
        return count
    }

    func testAgentsAtWorkLeaveTheAppAtRest() throws {
        let rest = try wakes(.done)
        XCTAssertLessThan(try wakes(.working), rest + 20)
    }

    func testEverySignAtWorkTurnsAndAllOfThemTogether() throws {
        let first = try show(StatusGlyph(state: .working, size: 13))
        let one = try XCTUnwrap(arcs(in: first).first)
        XCTAssertEqual(one.bounds.size, CGSize(width: 9, height: 9))
        let turn = try XCTUnwrap(one.layer.animation(forKey: WorkingArcView.turning) as? CABasicAnimation)
        XCTAssertEqual(turn.repeatCount, .infinity)
        XCTAssertEqual(turn.toValue as? Double, 2 * .pi)
        // One that comes later is where the first one is.
        RunLoop.main.run(until: .now + 0.3)
        let second = WorkingArcView()
        second.show(UIColor.blue.cgColor, still: false)
        XCTAssertNil(second.layer.animation(forKey: WorkingArcView.turning))
        first.addSubview(second)
        let begun = try XCTUnwrap(second.layer.animation(forKey: WorkingArcView.turning)).beginTime
        let apart = (begun - turn.beginTime) / WorkingArcView.round
        XCTAssertEqual(apart, apart.rounded(), accuracy: 0.001)
    }

    func testASignTurnsAgainOnceItIsBackInSight() throws {
        let page = try show(Color.clear)
        let sign = WorkingArcView()
        func turns() -> Bool { sign.layer.animation(forKey: WorkingArcView.turning) != nil }
        sign.show(UIColor.blue.cgColor, still: false)
        page.addSubview(sign)
        XCTAssertTrue(turns())
        sign.removeFromSuperview()
        XCTAssertFalse(turns())
        page.addSubview(sign)
        XCTAssertTrue(turns())
        // As the system leaves it where the app was behind.
        sign.layer.removeAllAnimations()
        NotificationCenter.default.post(name: UIScene.willEnterForegroundNotification, object: nil)
        XCTAssertTrue(turns())
        sign.show(UIColor.blue.cgColor, still: true)
        XCTAssertFalse(turns())
    }

    /// On its way awake an agent turns as one at work does, without its colour;
    /// one that sleeps has a sign that stands still.
    func testOneThatWakesTurnsAndOneThatSleepsStandsStill() throws {
        let sign = { (state: StatusGlyph.State) in try self.arcs(in: self.show(StatusGlyph(state: state))).first }
        let ink = { (sign: WorkingArcView) in (sign.layer as? CAShapeLayer)?.strokeColor }
        let works = try XCTUnwrap(sign(.working))
        let wakes = try XCTUnwrap(sign(.waking))
        XCTAssertNotNil(wakes.layer.animation(forKey: WorkingArcView.turning))
        XCTAssertNotEqual(try XCTUnwrap(ink(wakes)), try XCTUnwrap(ink(works)))
        XCTAssertNil(try sign(.asleep))
        XCTAssertEqual(StatusGlyph.State(WorkspaceState.asleep), .asleep)
        XCTAssertEqual(StatusGlyph.State(WorkspaceState.waking), .waking)
    }

    func testTheSignStandsStillWhereMotionIsReduced() throws {
        let page = try show(StatusGlyph(state: .working).environment(\._accessibilityReduceMotion, true))
        let sign = try XCTUnwrap(arcs(in: page).first)
        XCTAssertNil(sign.layer.animation(forKey: WorkingArcView.turning))
    }
}
