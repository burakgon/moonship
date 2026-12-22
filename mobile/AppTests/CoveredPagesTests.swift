import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// A page that another one covers is told nothing until it is in sight again:
/// what has to happen meanwhile is for the page in front.
@MainActor
final class CoveredPagesTests: XCTestCase {
    /// The page about a computer's key lies over its sign-in until it has
    /// answered. Refused, the sign-in is there again; reached, the sheet has
    /// done its work.
    func testThePageAboutAKeyGoesOnceTheComputerHasAnswered() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        let host = fleet.add(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        let (signIn, asked) = (String(localized: "Sign In"), String(localized: "First Connection"))
        host.state = .login
        fleet.panel = .add(.address)
        fleet.adding.path = [.signIn(host.id)]
        try await stage.until("There is no sign-in") { stage.title == signIn }

        func trust() async throws {
            host.state = .verify("SHA256:" + String(repeating: "A", count: 43))
            try await stage.until("The key is not asked about") { stage.title == asked }
            // On its way with that key: the page stays, and covers the other.
            host.state = .dialing
            try await Task.sleep(for: .seconds(1))
            XCTAssertEqual(stage.title, asked)
        }
        try await trust()
        host.detail = "Refused"
        host.state = .login
        try await stage.until("The key is still there after it was refused") { stage.title == signIn }
        XCTAssertEqual(fleet.adding.path, [.signIn(host.id)])
        try await trust()
        host.state = .online
        try await stage.until("The sheet is still there though it was reached") { stage.over == nil }
    }
}
