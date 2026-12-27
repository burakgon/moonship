import MoonshipBridge
import UIKit
import XCTest

@testable import Moonship

/// What a person sees and presses of the network, in the app's window: the line
/// over the agents, the map, a computer's page, and what an agent asks.
@MainActor final class NetworkPagesTests: XCTestCase {
    private var called: String?
    private var passed = Set<Data>()

    override func setUp() async throws {
        (called, passed) = (ThisPhone.shared.given, Preferences.shared.passed)
        try ThisPhone.shared.call("")
    }

    override func tearDown() async throws {
        try ThisPhone.shared.call(called ?? "")
        Preferences.shared.passed = passed
    }

    /// The window with a computer that is connected, and says of its computers
    /// and of this phone what `stand` has (``Fleet/standNetwork(_:on:)``).
    private func open(_ stand: String) async throws -> (Stage, Computer) {
        let stage = try await Stage()
        return (stage, add(stand, to: stage.fleet))
    }

    private func add(_ stand: String, to fleet: Fleet) -> Computer {
        var profile = Profile(name: "Mac", endpoint: Endpoint(host: "macbook.invalid", user: "test"))
        profile.installation = ScriptedNetwork.installation(of: "MacBook Pro")
        let host = fleet.add(profile)
        host.bridge = Bridge(ScriptedNetwork.StillPipe())
        host.state = .online
        XCTAssertNil(fleet.standNetwork(stand, on: host))
        return host
    }

    private func computers(on stage: Stage) {
        stage.fleet.homeTab = .more
        stage.fleet.morePlace.open(.computers)
    }

    private func said(_ key: String.LocalizationValue) -> String { String(localized: key) }

    // MARK: The line over the agents

    /// Presses something of it, once it has stood still for a moment.
    private func press(_ id: String, in stage: Stage) async throws {
        try await stage.until("There is no “\(id)” to press") { stage.takes(id) }
        try await Task.sleep(for: .milliseconds(600))
        try await stage.press(id)
    }

    func testOnePressOverTheAgentsPutsAllOfThemOnThisPhone() async throws {
        let (stage, host) = try await open("three")
        defer { stage.close() }
        let words = said("\("MacBook Pro") has \(3) more computers")
        try await stage.until("They are not offered") { stage.says(words) }
        let place = try XCTUnwrap(stage.frame("network-more"))
        try await press("network-more-do", in: stage)
        try await stage.until("It does not say what it does") { stage.has("network-coming") }
        XCTAssertTrue(stage.says(said("Connecting to \(3) computers")) && !stage.has("network-more-leave"))
        XCTAssertEqual(try XCTUnwrap(stage.frame("network-coming")).midY, place.midY, accuracy: 2)
        try await stage.until("They are not on this phone") { stage.fleet.computers.count == 5 }
        XCTAssertEqual(host.neighbours.script?.told.last, [.useAll])
        // The list has what they tell once the line goes, and not before.
        let studio = try XCTUnwrap(stage.fleet.computers.first { $0.profile.name == "studio" })
        studio.projects.take(try Self.catalog("orbit"), on: studio)
        XCTAssertTrue(stage.has("network-coming") && stage.said(with: "studio") == nil)
        try await stage.until("They are not in the list") { stage.has("workspace-row-orbit") }
        XCTAssertEqual(stage.label("workspace-row-orbit"), "orbit, studio")
        XCTAssertNil(stage.fleet.arrival)
        try await stage.until("The line about them stays") {
            !stage.has("network-coming") && !stage.has("network-more")
        }
        try await stage.until("It is not said") { stage.says(self.said("\(5) computers are on this phone now")) }
    }

    /// Nothing is known to be shown of any of them: the one the others are
    /// reached through says for all that it is not connected.
    func testAComputerThatIsNotReachedSaysSoForThoseBehindIt() async throws {
        let (stage, host) = try await open("away")
        defer { stage.close() }
        let words = said("\("MacBook Pro") is not connected")
        try await stage.until("It is not said") { stage.says(words) }
        let behind = stage.fleet.computers.filter { $0.waitsFor === host }.map(\.profile.name)
        XCTAssertEqual(behind, ["studio", "mac-mini", "pc"])
        XCTAssertEqual(behind.filter { stage.said(with: $0) != nil }, [])
        // Its projects say it once they are known, and then each of the others
        // says it for itself.
        host.projects.take(try Self.catalog("orbit"), on: host)
        try await stage.until("They do not say it themselves") {
            behind.allSatisfy { stage.says(self.said("\($0) is not connected")) }
        }
        XCTAssertTrue(stage.has("workspace-row-orbit"))
        XCTAssertFalse(stage.says(words))
    }

    /// What a computer tells that has one project.
    private static func catalog(_ project: String) throws -> ProjectCatalog {
        try ProjectCatalog(
            reading: Data(
                #"""
                {"version":1,"agents":[],"workspaces":[{"id":"\#(project)","root":"/w/\#(project)","project":"\#(project)",
                "name":"\#(project)","folder":"/w/\#(project)","branch":"main","terminals":[],"git":true}]}
                """#.utf8))
    }

    func testTheRowThatWasPutAwayStaysAwayUntilThereIsOneMore() async throws {
        let (stage, host) = try await open("three")
        defer { stage.close() }
        try await press("network-more-leave", in: stage)
        try await stage.until("It is still there") { !stage.has("network-more") }
        host.neighbours.script?.turn { $0.rows.append(.init("orion")) }
        host.neighbours.listed(host.neighbours.script?.number, on: host)
        try await stage.until("The new one is not offered") {
            stage.says(self.said("\("MacBook Pro") has one more computer: \("orion")"))
        }
        try await press("network-more-do", in: stage)
        try await stage.until("It is not on this phone") {
            stage.fleet.computers.contains { $0.profile.name == "orion" }
        }
        XCTAssertEqual(host.neighbours.script?.told.last, [.use(["orion"])])
        XCTAssertEqual(stage.fleet.computers.count, 3)
    }

    /// The only computer has no heading in the list: what is the matter with it
    /// stands over the button that mends it.
    func testTheListOfTheOnlyComputerSaysThatItNoLongerKnowsThisPhone() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        XCTAssertEqual(stage.fleet.computers.count, 1)
        stage.host.turnAway()
        let words = said("\(stage.host.profile.name) no longer knows this phone")
        try await stage.until("It is not said") { stage.says(words) }
        XCTAssertEqual(stage.label("list-connect"), said("Connect Again"))
    }

    func testAComputerThatForgotThisPhoneKnowsItAgainByOnePress() async throws {
        let (stage, host) = try await open("forgot")
        defer { stage.close() }
        let words = said("\("MacBook Pro") no longer knows this phone")
        try await stage.until("It is not said") { stage.says(words) }
        try await press("network-again-do", in: stage)
        try await stage.until("It does not know it again") { !host.forgot && !stage.says(words) }
        XCTAssertEqual(host.neighbours.script?.told.last, [.join])
    }

    // MARK: The map

    func testAComputerIsPutOnThisPhoneByItsPlusOnTheMap() async throws {
        let (stage, _) = try await open("three")
        defer { stage.close() }
        computers(on: stage)
        try await stage.press("map-add-pc")
        try await stage.until("It is not on this phone") { stage.fleet.computers.contains { $0.profile.name == "pc" } }
        // In the list it stands with its way, and on the map it is no more to add.
        try await stage.until("It is not in the list") { stage.has("computer-pc") }
        XCTAssertFalse(stage.has("map-add-pc"))
        XCTAssertEqual(stage.label("map-add-studio"), said("Add \("studio")"))
        try await stage.press("map-add-all")
        try await stage.until("The others are not on this phone") { stage.fleet.computers.count == 5 }
        try await stage.until("There is still one to add") { !stage.has("map-add-all") }
    }

    func testThisPhoneIsGivenItsNameOnTheMap() async throws {
        let (stage, host) = try await open("one")
        defer { stage.close() }
        computers(on: stage)
        try await stage.until("This phone is not on the map") { stage.label("map-phone") == ThisPhone.shared.model }
        try await stage.press("map-phone")
        let field = try await stage.question()
        XCTAssertEqual(field.text, ThisPhone.shared.model)
        XCTAssertEqual(field.placeholder, ThisPhone.shared.model)
        try await stage.write("Pocket", in: field)
        try stage.press(said("Save"), of: XCTUnwrap(stage.over as? UIAlertController))
        try await stage.until("The map does not show it") { stage.label("map-phone") == "Pocket" }
        try await stage.until("The computer does not hear of it") { host.neighbours.script?.phone == "Pocket" }
        // Left empty it goes by its model again.
        try await stage.until("The question is still there") { stage.over == nil }
        try await stage.press("map-phone")
        let again = try await stage.question()
        XCTAssertTrue(again.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(100))
        again.selectAll(nil)
        again.deleteBackward()
        try stage.press(said("Save"), of: XCTUnwrap(stage.over as? UIAlertController))
        try await stage.until("It keeps the name") { stage.label("map-phone") == ThisPhone.shared.model }
        XCTAssertNil(ThisPhone.shared.given)
    }

    // MARK: A computer's page

    func testAComputerThatIsReachedThroughAnotherHasNoAddressAndIsRenamedOnItsPage() async throws {
        let (stage, host) = try await open("through")
        defer { stage.close() }
        let fleet = stage.fleet
        try await stage.until("It is not on this phone") { fleet.computers.count == 3 }
        let studio = try XCTUnwrap(fleet.computers.last)
        let script = host.neighbours.script
        computers(on: stage)
        fleet.morePlace.pages.open(.computer(studio.id))
        try await stage.until("Its page is not there") { stage.takes("computer-rename") }
        XCTAssertTrue(stage.takes("computer-address-enter"))
        XCTAssertFalse(stage.has("computer-edit") || stage.has("computer-login"))
        try await stage.press("computer-rename")
        let field = try await stage.question()
        XCTAssertEqual(field.text, "studio")
        try await stage.write("Atelier", in: field)
        try stage.press(said("Save"), of: XCTUnwrap(stage.over as? UIAlertController))
        try await stage.until("It has its old name") { studio.profile.name == "Atelier" }
        // Its page goes with it.
        try await stage.until("The question is still there") { stage.over == nil }
        script?.turn { $0.rows[0].yours = false }
        host.neighbours.listed(script?.number, on: host)
        try await stage.until("It is still on this phone") { fleet.computers.count == 2 }
        XCTAssertTrue(fleet.morePlace.pages.path.isEmpty)
        try await stage.until("It is not said") {
            stage.says(self.said("\("Atelier") is no longer on this phone"))
        }
    }

    // MARK: What an agent asks

    func testAQuestionComesUpByItselfOnceAndIsFoundInTheRow() async throws {
        let (stage, _) = try await open("asks")
        defer { stage.close() }
        let fleet = stage.fleet
        try await stage.sheet()
        XCTAssertEqual(stage.title, said("\("Claude Code") asks"))
        let words = said("Connect this phone with \("studio") and \("mac-mini")")
        try await stage.until("It does not say what for") { stage.says(words) }
        // Put away without an answer nothing is allowed, and it does not come again.
        fleet.panel = nil
        try await stage.until("It is still there") { stage.over == nil }
        try await Task.sleep(for: .seconds(1))
        XCTAssertNil(fleet.panel)
        XCTAssertEqual(fleet.computers.count, 2)
        XCTAssertTrue(stage.says(said("\("Claude Code") asks for a change")))
        try await press("network-ask-do", in: stage)
        try await stage.sheet()
        try await stage.until("There is no answer to give") { stage.takes("network-allow") }
        try await Task.sleep(for: .milliseconds(600))
        try await stage.press("network-allow")
        try await stage.until("They are not on this phone") { fleet.computers.count == 4 }
        try await stage.until("The question is still there") { stage.over == nil && fleet.asked.isEmpty }
    }

    func testAQuestionWaitsUntilNothingElseIsOpen() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .settings
        try await stage.sheet()
        let host = add("asks", to: fleet)
        try await stage.until("Nothing is asked") { !fleet.asked.isEmpty }
        try await Task.sleep(for: .milliseconds(600))
        guard case .settings = fleet.panel else { return XCTFail("The page that was open is gone") }
        fleet.panel = nil
        try await stage.until("It does not come up") { if case .asked = fleet.panel { true } else { false } }
        // Answered at the computer it goes by itself.
        host.neighbours.script?.turn { $0.asks = [] }
        host.neighbours.listed(host.neighbours.script?.number, on: host)
        try await stage.until("It is still there") { fleet.panel == nil && stage.over == nil }
    }
}
