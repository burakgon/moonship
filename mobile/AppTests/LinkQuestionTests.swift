import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// Where a link opens is asked by the window, which stays as the device is
/// folded or opened: the page with the link is made anew then.
@MainActor final class LinkQuestionTests: XCTestCase {
    private let address = "localhost:4173/?week=w12#plan"

    /// A link is tapped in the Terminal in sight, and asked about.
    private func tap(in stage: Stage) async throws -> UIAlertController {
        stage.fleet.compactColumn = .detail
        try await stage.until("No Terminal is in sight") { stage.canvas?.openURL != nil }
        let url = try XCTUnwrap(URL(string: "http://" + address))
        stage.canvas?.openURL?(url)
        return try await question(in: stage)
    }

    /// The one question that stands.
    private func question(in stage: Stage, line: UInt = #line) async throws -> UIAlertController {
        func asked() -> UIAlertController? {
            guard let alert = stage.over as? UIAlertController, !alert.isBeingDismissed else { return nil }
            return alert.title == address ? alert : nil
        }
        try await stage.until("The link is not asked about", line: line) { asked()?.isBeingPresented == false }
        let alert = try XCTUnwrap(asked())
        XCTAssertNil(alert.presentedViewController, "It is asked twice.", line: line)
        return alert
    }

    private func nothingOpened(in stage: Stage, line: UInt = #line) {
        XCTAssertNil(stage.fleet.panel, line: line)
        XCTAssertNil(stage.host.browser.pending, line: line)
        XCTAssertTrue(stage.host.browser.pages.isEmpty, line: line)
    }

    /// The question went with the page as a Duo was opened or folded.
    func testItStandsThroughAFoldAndOpensOnceItIsAnswered() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        _ = try await tap(in: stage)
        for open in [true, false, true] {
            try await stage.fold(open: open)
            _ = try await question(in: stage)
            nothingOpened(in: stage)
        }
        try await stage.answer(question(in: stage), String(localized: "Open on This Phone"))
        try await stage.until("The link did not open") { stage.host.browser.pending != nil }
        XCTAssertEqual(stage.host.browser.pending?.site.url.absoluteString, "http://" + address)
        guard case .browser? = stage.fleet.panel else { return XCTFail("The browser is not in sight.") }
        // It was asked once and is not asked again.
        XCTAssertNil(stage.fleet.link)
        try await stage.sheet()
        stage.host.browser.pending = nil
        stage.fleet.panel = nil
        try await stage.until("The browser stands on") { stage.over == nil }
        try await stage.fold(open: false)
        try await Task.sleep(for: .milliseconds(500))
        XCTAssertNil(stage.over)
        nothingOpened(in: stage)
    }

    /// Put away, by its Cancel, by a sheet over the window, by the app going
    /// behind or as its Terminal goes, it is not asked again by a fold.
    func testOncePutAwayItStaysAway() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let ways: [(String, (UIAlertController) async throws -> Void)] = [
            ("Cancel", { try await stage.answer($0, String(localized: "Cancel")) }),
            (
                "a sheet",
                { _ in
                    stage.fleet.panel = .settings
                    try await stage.until("No sheet stands there") {
                        stage.over.map { !($0 is UIAlertController) && !$0.isBeingPresented } == true
                    }
                    stage.fleet.panel = nil
                }
            ),
            ("its Terminal", { _ in stage.host.terminals[1] = Terminal(id: 1, host: stage.host) }),
            (
                "another app",
                { _ in
                    stage.fleet.scene(.background)
                    stage.fleet.scene(.active)
                }
            ),
        ]
        for (name, away) in ways {
            try await away(tap(in: stage))
            try await stage.until("It stands on after \(name)") { stage.over == nil }
            XCTAssertNil(stage.fleet.link, name)
            for open in [true, false] {
                try await stage.fold(open: open)
                XCTAssertNil(stage.over, name)
            }
            nothingOpened(in: stage)
        }
    }

    /// What became of a link sent to its computer went with the page too. It
    /// is told where the link was, and nowhere else.
    func testWhatBecameOfItIsToldThroughAFold() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        stage.fleet.compactColumn = .detail
        let terminal = try XCTUnwrap(stage.host.terminals[1])
        stage.fleet.linkNotice = LinkNotice(text: "Opened on Office", terminal: ObjectIdentifier(terminal))
        try await stage.until("It is not told") { stage.says("Opened on Office") }
        for open in [true, false] {
            try await stage.fold(open: open)
            try await stage.until("It is not told after a fold") { stage.says("Opened on Office") }
        }
        let other = Terminal(id: 2, host: stage.host)
        stage.fleet.linkNotice = LinkNotice(text: "Opened on Office", terminal: ObjectIdentifier(other))
        try await stage.until("It is told of another Terminal's link") { !stage.says("Opened on Office") }
    }
}
