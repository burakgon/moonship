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
        let (signIn, asked) = (String(localized: "Sign In"), String(localized: "Is this your computer?"))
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

    /// So it does in the settings of a computer that is there, and in the sheet
    /// that asks for its sign-in alone.
    func testThePageAboutAKeyGoesWhereverItsComputerIsSignedInTo() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        let host = fleet.add(Profile(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "sam")))
        let (signIn, asked) = (String(localized: "Sign In"), String(localized: "Is this your computer?"))

        func reach() async throws {
            try await stage.until("There is no sign-in") { stage.title == signIn }
            host.state = .verify("SHA256:" + String(repeating: "A", count: 43))
            try await stage.until("The key is not asked about") { stage.title == asked }
            host.state = .dialing
            try await Task.sleep(for: .seconds(1))
            host.state = .online
        }
        host.state = .login
        fleet.panel = .connection(host.id)
        try await stage.sheet()
        let page = stage.title
        fleet.forms.pages.open(.signIn(host.id))
        try await reach()
        try await stage.until("The computer's page is not in front again") { stage.title == page }
        XCTAssertTrue(fleet.forms.pages.path.isEmpty)

        fleet.panel = nil
        try await stage.until("The settings are still there") { stage.over == nil }
        host.state = .login
        fleet.panel = .login(host.id)
        try await reach()
        try await stage.until("The sheet is still there though it was reached") { stage.over == nil }
        XCTAssertNil(fleet.panel)
    }

    /// The field of new work lets the keyboard go under a sheet, also where
    /// the menu that opened it gives the keyboard back late, and has it again
    /// once the sheet is gone.
    func testTheFieldOfNewWorkHasNoKeyboardUnderASheet() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let (fleet, words) = (stage.fleet, "Mend the lock")
        fleet.startWorkspace()
        fleet.startDraft.words = words
        try await stage.until("There is no field") { stage.area(words) != nil }
        let field = try XCTUnwrap(stage.area(words))
        XCTAssertTrue(field.becomeFirstResponder())
        try await stage.until("The page does not know that it has the keyboard") { fleet.startDraft.typing }
        try await Task.sleep(for: .milliseconds(300))
        fleet.panel = .startFrom(.list)
        try await stage.sheet()
        _ = field.becomeFirstResponder()
        try await stage.until("It has the keyboard under the sheet") { !field.isFirstResponder }
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertFalse(field.isFirstResponder)
        fleet.closeStart()
        try await stage.until("It does not have it again") { stage.over == nil && field.isFirstResponder }
        XCTAssertEqual(field.text, words)
    }

    /// It keeps the keyboard then: the window's own controller, which takes a
    /// keyboard's commands while no field has it, does not get it back as the
    /// sheet goes.
    func testTheFieldOfNewWorkKeepsTheKeyboardOnceItsSheetIsGone() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let (fleet, words) = (stage.fleet, "Mend the lock")
        fleet.startWorkspace()
        fleet.startDraft.words = words
        try await stage.until("There is no field") { stage.area(words) != nil }
        let field = try XCTUnwrap(stage.area(words))
        XCTAssertTrue(field.becomeFirstResponder())
        try await stage.until("The page does not know that it has the keyboard") { fleet.startDraft.typing }
        try await Task.sleep(for: .milliseconds(300))
        fleet.panel = .branches
        try await stage.sheet()
        try await stage.until("It has the keyboard under the sheet") { !field.isFirstResponder }
        fleet.panel = nil
        try await stage.until("The sheet does not go") { stage.over == nil }
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertTrue(field.isFirstResponder, "The field has no keyboard")
        XCTAssertTrue(fleet.startDraft.typing, "The page does not know of it")
    }

    /// The pages over a pull request read it again, as its own does, once an
    /// agent's turn has ended: it may have pushed.
    func testThePagesOverAPullRequestReadItAgainAfterATurn() async throws {
        let stage = try await Stage([
            "pull-page": { _ in
                #"{"version":1,"pull":{"number":7,"title":"Draw less","base":"main","state":"open","write":true,"files":1,"head":"abc","checks":[{"name":"build","state":"pending"}],"threads":[{"id":"t","path":"a.rs","line":10,"comments":[{"id":"c","author":"lee","body":"Why?"}]}]}}"#
            },
            "pull-more": { _ in
                #"{"version":1,"files":[{"path":"a.rs"}],"commits":[{"oid":"abc","title":"Draw less"}]}"#
            },
            "pull-diff": { _ in #"{"version":1,"diff":""}"# },
        ])
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        let book = host.projects.pull(of: stage.computer.terminal, on: host)
        var reads: Int { stage.computer.asked("pull-page").count }
        fleet.open(.pull, of: 1, on: host)
        try await stage.until("The request is not read") { book.more != nil }
        for page in [WorkPage.pull, .pullFiles, .pullCommits, .pullChecks, .pullThread("t")] {
            if page != .pull { fleet.openPages.append(WorkRoute(page, 1, on: host)) }
            // Until it covers the request altogether, and what that asked is told.
            try await Task.sleep(for: .seconds(1))
            await book.settled()
            for status in ["working", "done"] {
                let before = reads
                host.facts[1]?.status = status
                try await stage.until("\(page) does not read it again") { reads > before }
                await book.settled()
            }
            if page != .pull { fleet.openPages.removeLast() }
        }
    }
}
