import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// Where a link opens is asked by the window, which stays as the device is
/// folded or opened: the page with the link is made anew then.
@MainActor final class LinkQuestionTests: XCTestCase {
    private let address = "docs.invalid/?week=w12#plan"

    /// A link is tapped in the Terminal in sight, and asked about.
    private func tap(in stage: Stage) async throws -> UIAlertController {
        stage.fleet.compactColumn = .detail
        try await stage.until("No Terminal is in sight") { stage.canvas?.openURL != nil }
        let url = try XCTUnwrap(URL(string: "https://" + address))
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
        try await stage.answer(question(in: stage), String(localized: "Open via \(stage.fleet.computerName(stage.host))"))
        try await stage.until("The link did not open") { stage.host.browser.current != nil }
        XCTAssertEqual(stage.host.browser.current?.address.absoluteString, "https://" + address)
        guard case .browser? = stage.fleet.panel else { return XCTFail("The browser is not in sight.") }
        // It was asked once and is not asked again.
        XCTAssertNil(stage.fleet.link)
        try await stage.sheet()
        stage.host.browser.reset()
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

    /// A page of the computer is nowhere else: it opens at once. A link that
    /// leads to a program does nothing.
    func testAPageOfTheComputerItselfIsNotAskedAbout() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        stage.fleet.compactColumn = .detail
        try await stage.until("No Terminal is in sight") { stage.canvas?.openURL != nil }
        for address in ["ssh://office.invalid", "file:///etc/hosts", "javascript:alert(1)"] {
            stage.canvas?.openURL?(try XCTUnwrap(URL(string: address)))
            XCTAssertNil(stage.fleet.link, address)
            nothingOpened(in: stage)
        }
        stage.canvas?.openURL?(try XCTUnwrap(URL(string: "http://localhost:4173/?week=w12#plan")))
        XCTAssertNil(stage.fleet.link)
        XCTAssertEqual(stage.host.browser.current?.address.absoluteString, "http://localhost:4173/?week=w12#plan")
        guard case .browser? = stage.fleet.panel else { return XCTFail("The browser is not in sight.") }
        stage.host.browser.reset()
    }

    /// A page whose address was read and pressed to be opened, as a server's sign-in, is not
    /// asked about once more: it opens in the person's own browser, once, also where a Duo is
    /// folded with it. One of the computer itself opens in that computer's, and what is no page
    /// of the web nowhere.
    func testAPageThatWasReadBeforeOpensWithoutBeingAskedAbout() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let before = LinkQuestion.leave
        var left: [String] = []
        LinkQuestion.leave = { left.append($0.absoluteString) }
        defer { LinkQuestion.leave = before }
        stage.fleet.compactColumn = .detail
        try await stage.until("No Terminal is in sight") { stage.canvas != nil }
        let terminal = try XCTUnwrap(stage.host.terminals[1])
        func open(_ address: String) throws -> Bool {
            stage.fleet.openHere(try XCTUnwrap(URL(string: address)), on: stage.host, in: terminal)
        }
        XCTAssertTrue(try open("https://" + address))
        try await stage.until("The page did not open") { !left.isEmpty }
        for open in [true, false] { try await stage.fold(open: open) }
        XCTAssertEqual(left, ["https://" + address])
        XCTAssertNil(stage.fleet.link)
        XCTAssertNil(stage.over)
        nothingOpened(in: stage)
        for address in ["file:///etc/hosts", "ssh://office.invalid", "javascript:alert(1)"] {
            XCTAssertFalse(try open(address), address)
            XCTAssertNil(stage.fleet.link, address)
        }
        XCTAssertTrue(try open("http://localhost:4173/?week=w12#plan"))
        try await stage.until("The computer's browser is not in sight") { stage.host.browser.current != nil }
        XCTAssertEqual(stage.host.browser.current?.address.absoluteString, "http://localhost:4173/?week=w12#plan")
        guard case .browser? = stage.fleet.panel else { return XCTFail("The browser is not in sight.") }
        XCTAssertEqual(left.count, 1)
        stage.host.browser.reset()
    }

    /// The program that waits for a sign-in is told by the address that the
    /// sign-in comes back to, as the window reads it.
    func testASignInThatComesBackToTheComputerIsKnown() throws {
        func back(_ query: String) throws -> OwnPort? {
            PressedLink.comesBack(try XCTUnwrap(URL(string: "https://accounts.invalid/authorize?" + query)))
        }
        XCTAssertEqual(try back("a=1&redirect_uri=http%3A%2F%2Flocalhost%3A43117%2Fcallback"), OwnPort(43117))
        XCTAssertEqual(try back("redirect_uri=http://127.0.0.1:8080/"), OwnPort(8080))
        XCTAssertEqual(try back("redirect_uri=http%3A%2F%2F%5B%3A%3A1%5D%3A8080%2F"), OwnPort(8080, ipv6: true))
        for query in [
            "", "redirect_uri=", "redirect_uri=http%3A%2F%2Flocalhost%2F", "redirect_uri=http%3A%2F%2Flocalhost%3A80%2F",
            "redirect_uri=https%3A%2F%2Flocalhost%3A43117%2F", "redirect_uri=http%3A%2F%2Foffice.invalid%3A43117%2F",
            "redirect_uri=http%3A%2F%2Flocalhost%3A43117%2F&redirect_uri=http%3A%2F%2Flocalhost%3A43118%2F",
        ] { XCTAssertNil(try back(query), query) }
    }

    /// Why a link did not open went with the page too. It is told where the
    /// link was, and nowhere else.
    func testWhatBecameOfItIsToldThroughAFold() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        stage.fleet.compactColumn = .detail
        let terminal = try XCTUnwrap(stage.host.terminals[1])
        stage.fleet.said = SessionNotice(text: "Port 43117 is in use on this phone.", terminal: ObjectIdentifier(terminal))
        try await stage.until("It is not told") { stage.says("Port 43117 is in use on this phone.") }
        for open in [true, false] {
            try await stage.fold(open: open)
            try await stage.until("It is not told after a fold") { stage.says("Port 43117 is in use on this phone.") }
        }
        let other = Terminal(id: 2, host: stage.host)
        stage.fleet.said = SessionNotice(text: "Port 43117 is in use on this phone.", terminal: ObjectIdentifier(other))
        try await stage.until("It is told of another Terminal's link") { !stage.says("Port 43117 is in use on this phone.") }
    }
}
