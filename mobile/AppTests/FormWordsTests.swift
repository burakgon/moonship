import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// What is being written in a sheet or a question as the app lock falls. One
/// after another, never beside other tests: the lock is one for the whole app.
@MainActor
final class FormWordsTests: XCTestCase {
    /// How the app stands for the system.
    @MainActor @Observable fileprivate final class Stand { var phase = ScenePhase.active }
    private struct Root: View {
        let fleet: Fleet
        let stand: Stand
        var body: some View { WindowRoot(fleet: fleet).environment(\.scenePhase, stand.phase) }
    }

    /// The app's window with one computer in it, "Office", and its Terminal 1.
    @MainActor private final class Stage {
        let fleet = Fleet(windows: ProfileWindows())
        let computer: ScriptedComputer
        private let stand = Stand()
        private let window: UIWindow
        private let before: UIWindow?
        private let lock = Preferences.shared.lock
        var host: Computer { computer.host }
        var tab: TabAsked { TabAsked(host: host.id, id: 1) }

        init() async throws {
            for _ in 0..<200 where UIApplication.shared.connectedScenes.isEmpty {
                try await Task.sleep(for: .milliseconds(50))
            }
            let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
            computer = try await ScriptedComputer([:])
            var facts = Facts(id: 1)
            facts.name = "Build"
            computer.host.facts[1] = facts
            computer.host.selected = 1
            fleet.locked = false
            fleet.started = true
            fleet.computers = [computer.host]
            fleet.focused = computer.host.id
            before = scene.keyWindow
            window = UIWindow(windowScene: scene)
            window.rootViewController = UIHostingController(rootView: Root(fleet: fleet, stand: stand))
            window.makeKeyAndVisible()
        }

        func close() {
            Preferences.shared.lock = lock
            window.isHidden = true
            window.rootViewController = nil
            before?.makeKeyAndVisible()
            fleet.shutdown()
            computer.stop()
        }

        /// Another app is looked at, with the app lock on.
        func leave() async throws {
            Preferences.shared.lock = true
            stand.phase = .background
            try await until("Something stands over the lock") {
                self.fleet.locked && self.over == nil && self.fields.isEmpty
            }
            XCTAssertNil(fleet.panel)
        }

        /// It is come back to, and unlocked.
        func enter() {
            fleet.suspended = false
            fleet.unlocked()
            stand.phase = .active
        }

        /// Its computer is reached again after that.
        func reach() async throws {
            host.disconnect()
            try await computer.connect()
        }

        var over: UIViewController? { window.rootViewController?.presentedViewController }
        /// The sheet that is opened, or comes back, is there.
        func sheet(line: UInt = #line) async throws {
            try await until("No sheet stands there", line: line) { self.over?.isBeingPresented == false }
        }
        /// Every field that is in the window, whatever it stands in.
        var fields: [UITextField] {
            func all(_ view: UIView) -> [UITextField] {
                (view as? UITextField).map { [$0] } ?? view.subviews.flatMap(all)
            }
            return all(window)
        }

        /// The field that shows `prompt` while it is empty, once it is there.
        func field(_ prompt: String, line: UInt = #line) async throws -> UITextField {
            try await until("No field asks for “\(prompt)”", line: line) {
                self.fields.contains { $0.placeholder == prompt }
            }
            return try XCTUnwrap(fields.first { $0.placeholder == prompt })
        }

        /// The field of several lines that holds `words`.
        func area(_ words: String) -> UITextView? {
            func find(_ view: UIView) -> UITextView? {
                if let area = view as? UITextView, area.isEditable { return area.text == words ? area : nil }
                return view.subviews.lazy.compactMap(find).first
            }
            return find(window)
        }

        /// What the page in front of the sheet is called.
        var title: String? {
            func find(_ page: UIViewController) -> UINavigationController? {
                page as? UINavigationController ?? page.children.lazy.compactMap(find).first
            }
            return over.flatMap(find)?.topViewController?.navigationItem.title
        }

        /// Writes in a field, in place of what stands in it, once the page
        /// knows that it has the keys.
        func write(_ words: String, in field: UIView & UITextInput) async throws {
            XCTAssertTrue(field.becomeFirstResponder())
            try await Task.sleep(for: .milliseconds(100))
            field.selectAll(nil)
            field.insertText(words)
        }

        func until(_ otherwise: String, line: UInt = #line, _ met: () -> Bool) async throws {
            for _ in 0..<200 where !met() { try await Task.sleep(for: .milliseconds(50)) }
            guard met() else {
                XCTFail(otherwise, line: line)
                throw CancellationError()
            }
        }
    }

    func testANewComputersFormOutlivesTheAppLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .add(.address)
        try await stage.write("studio.local", in: stage.field("mac.local"))
        try await stage.write("sam", in: stage.field("sam"))
        try await stage.until("It is not the window's") { fleet.adding.profile.endpoint.user == "sam" }

        try await stage.leave()
        // The lock falls again where it was not taken away: what stood there is still known.
        fleet.scene(.background)
        stage.enter()
        let address = try await stage.field("mac.local")
        XCTAssertEqual(address.text, "studio.local")
        let user = try await stage.field("sam")
        XCTAssertEqual(user.text, "sam")

        // It has nothing to do with a computer that is there.
        fleet.panel = .computer(stage.host.id)
        try await stage.until("The other form shows it") {
            stage.fields.contains { $0.placeholder == "mac.local" && $0.text == "host.invalid" }
        }
        XCTAssertEqual(fleet.adding.profile.endpoint.host, "studio.local")
    }

    /// A computer's code is often copied in another app, and pasted here.
    func testACodeAndWhatItSaysOutliveTheAppLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .add(.code)
        try await stage.until("There is no field for a code") { stage.area("") != nil }
        try await stage.write("moon", in: XCTUnwrap(stage.area("")))
        try await stage.until("It is not the window's") { fleet.adding.code == "moon" }
        try await stage.leave()
        stage.enter()
        try await stage.until("The code is not in its field again") { stage.area("moon") != nil }

        let key = "SHA256:" + String(repeating: "A", count: 43)
        let card = Pairing(name: "Studio", endpoint: Endpoint(host: "studio.invalid", user: "sam", fingerprints: [key]))
        fleet.adding.paste(String(decoding: try JSONEncoder().encode(card), as: UTF8.self))
        let review = String(localized: "Review Computer")
        try await stage.until("It is not reviewed") { stage.title == review }
        try await stage.leave()
        stage.enter()
        try await stage.until("The review is not there again") { stage.title == review }
        XCTAssertEqual(fleet.adding.path, [.review])
        XCTAssertEqual(fleet.adding.found, .card(card))
        // Nobody agreed to it meanwhile.
        XCTAssertEqual(fleet.computers.count, 1)
        fleet.adding.path = []
        try await stage.until("The code is gone from its field") { stage.area(fleet.adding.code) != nil }
    }

    /// The sign-in of a computer that was just added is there again; its
    /// password is written anew.
    func testANewComputersSignInComesBackWithoutItsPassword() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .add(.address)
        try await stage.write("studio.invalid", in: stage.field("mac.local"))
        try await stage.write("sam", in: stage.field("sam"))
        try await stage.until("It is not the window's") { fleet.adding.profile.endpoint.user == "sam" }
        XCTAssertNil(fleet.adding.add(in: fleet))
        let added = try XCTUnwrap(fleet.computers.last)
        XCTAssertEqual(fleet.adding.path, [.signIn(added.id)])
        let prompt = String(localized: "Password")
        try await stage.write("secret", in: stage.field(prompt))

        try await stage.leave()
        stage.enter()
        let password = try await stage.field(prompt)
        XCTAssertEqual(password.text, "")
        XCTAssertEqual(fleet.adding.path, [.signIn(added.id)])
        // The way back leads to the address as it was written, and on again to
        // the same computer.
        fleet.adding.path = []
        let address = try await stage.field("mac.local")
        XCTAssertEqual(address.text, "studio.invalid")
        XCTAssertNil(fleet.adding.add(in: fleet))
        XCTAssertEqual(fleet.adding.path, [.signIn(added.id)])
        XCTAssertEqual(fleet.computers.count, 2)
    }

    func testAFoldersPathOutlivesTheAppLockAndAnAlert() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .addProject(stage.host.id)
        try await stage.write("~/Projects/moon", in: stage.field("~/Projects"))
        try await stage.until("It is not the window's") { fleet.forms[.folder(stage.host.id)] == "~/Projects/moon" }

        try await stage.leave()
        stage.enter()
        try await stage.reach()
        let folder = try await stage.field("~/Projects")
        XCTAssertEqual(folder.text, "~/Projects/moon")

        // An alert that is opened closes the sheet for the session it is about.
        fleet.panel = nil
        try await stage.until("The sheet is still there") { stage.over == nil }
        try await Task.sleep(for: .milliseconds(500))
        fleet.panel = .addProject(stage.host.id)
        let again = try await stage.field("~/Projects")
        XCTAssertEqual(again.text, "~/Projects/moon")
        XCTAssertNil(fleet.forms[.folder(UUID())])
    }

    func testATabsNewNameOutlivesTheAppLockAloneAndOnlyInItsQuestion() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        func name() async throws -> UITextField {
            try await stage.until("The name is not asked for") {
                (stage.over as? UIAlertController)?.textFields?.isEmpty == false
            }
            return try XCTUnwrap((stage.over as? UIAlertController)?.textFields?.first)
        }
        fleet.panel = .rename(stage.host.id, 1)
        let first = try await name()
        XCTAssertEqual(first.text, "Build")
        try await stage.write("Deploy", in: first)
        try await stage.until("It is not the window's") { fleet.forms[.name(stage.tab)] == "Deploy" }

        try await stage.leave()
        stage.enter()
        let second = try await name()
        XCTAssertEqual(second.text, "Deploy")

        // Left without an answer, it is asked anew the next time.
        fleet.panel = nil
        try await stage.until("The question is still there") {
            stage.over == nil && fleet.forms[.name(stage.tab)] == nil
        }
        fleet.panel = .rename(stage.host.id, 1)
        let third = try await name()
        XCTAssertEqual(third.text, "Build")

        // The tab goes while its name is asked for: the window has its keys again.
        stage.host.terminals[1] = nil
        try await stage.until("The question of a tab that went is still asked") { fleet.panel == nil }
    }

    func testAComputersPageInASheetComesBackWhereItWas() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.panel = .connection(stage.host.id)
        fleet.forms.pages.open(.address(stage.host.id))
        try await stage.write("studio.local", in: stage.field("mac.local"))
        try await stage.until("It is not the window's") {
            fleet.forms.pages.draft?.profile.endpoint.host == "studio.local"
        }

        try await stage.leave()
        stage.enter()
        let address = try await stage.field("mac.local")
        XCTAssertEqual(address.text, "studio.local")
        XCTAssertEqual(fleet.forms.pages.path, [.address(stage.host.id)])

        // Another sheet begins at its first page.
        fleet.panel = .settings
        XCTAssertTrue(fleet.forms.pages.path.isEmpty)
    }

    /// The browser covers the screen, and a picture of its page the browser.
    func testWordsOnAPictureOfAPageOutliveTheAppLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let (fleet, browser) = (stage.fleet, stage.host.browser)
        let picture = Capture(image: UIGraphicsImageRenderer(size: CGSize(width: 9, height: 9)).image { _ in })
        picture.note = "Too close to the edge"
        fleet.panel = .browser(stage.host.id)
        try await stage.until("The browser is not there") { stage.over != nil }
        browser.capture = picture
        try await stage.until("The picture is not there") { stage.over?.presentedViewController != nil }

        try await stage.leave()
        stage.enter()
        try await stage.until("The picture is not there again") { stage.over?.presentedViewController != nil }
        XCTAssertTrue(browser.capture === picture && picture.note == "Too close to the edge")
    }

    func testASheetThatHasNothingToAskAnyMoreStaysAwayAfterTheLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        func after(_ panel: Panel, _ meanwhile: () -> Void = {}) async throws -> String? {
            fleet.panel = panel
            try await stage.leave()
            meanwhile()
            stage.enter()
            try await stage.until("The window is not in front") { fleet.acceptsNavigation }
            defer { fleet.panel = nil }
            return fleet.panel?.id
        }
        let folder = Panel.addProject(stage.host.id)
        let still = try await after(folder)
        XCTAssertEqual(still, folder.id)
        // The computer answers that the folder is opened.
        let answered = try await after(folder) { fleet.close(folder) }
        XCTAssertNil(answered)
        // A password is written anew, and what goes for good is asked anew.
        for question in [Panel.login(stage.host.id), .close(stage.host.id, 1)] {
            let left = try await after(question)
            XCTAssertNil(left)
        }
        // Another window lets the computer go.
        let gone = try await after(folder) { fleet.synchronize([]) }
        XCTAssertNil(gone)
    }

    func testAnAddressForMoonshipDirectOutlivesTheAppLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        stage.host.profile.direct = try DirectAccess.sample("paired", for: stage.host)
        fleet.panel = .connection(stage.host.id)
        fleet.forms.pages.open(.direct(stage.host.id))
        let empty = String(localized: "Saved addresses")
        try await stage.write("100.64.0", in: stage.field(empty))
        try await stage.until("It is not the window's") { fleet.forms[.direct(stage.host.id)] == "100.64.0" }

        // Left in the middle of it, it is not meant yet.
        try await stage.leave()
        XCTAssertEqual(fleet.forms[.direct(stage.host.id)], "100.64.0")
        XCTAssertNotEqual(stage.host.profile.direct?.preferred, "100.64.0")
        stage.enter()
        let address = try await stage.field(empty)
        try await stage.until("The address is not in its field again") { address.text == "100.64.0" }

        // Written to its end and left, it is what the computer is reached at.
        try await stage.write("100.64.0.7", in: address)
        address.resignFirstResponder()
        try await stage.until("It is not used") {
            stage.host.profile.direct?.preferred == "100.64.0.7" && fleet.forms[.direct(stage.host.id)] == nil
        }
    }

    /// The sheet asks until its computer is reached, but not over what is
    /// being written in it.
    func testASheetStaysOverAnAddressThatIsBeingWritten() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        stage.host.profile.direct = try DirectAccess.sample("paired", for: stage.host)
        stage.host.state = .stopped("Away")
        fleet.panel = .connection(stage.host.id)
        fleet.forms.pages.open(.direct(stage.host.id))
        try await stage.write("100.64.0", in: stage.field(String(localized: "Saved addresses")))
        try await stage.until("It is not the window's") { fleet.forms[.direct(stage.host.id)] == "100.64.0" }
        stage.host.state = .online
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertNotNil(fleet.panel)
        XCTAssertNotEqual(stage.host.profile.direct?.preferred, "100.64.0")
    }

    /// An agent chosen for a new tab is not another one after the lock, and
    /// the sheet does not come back over the tab that was asked for in it.
    func testWhatIsChosenForANewTabOutlivesTheAppLockAndGoesWithItsTab() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let (fleet, host) = (stage.fleet, stage.host)
        fleet.panel = .options(host.id)
        let choice = fleet.forms.tab
        (choice.agent, choice.chat) = ("codex", false)
        choice.model = ModelSelection(id: "astra", effort: "high")
        try await stage.sheet()
        try await stage.leave()
        stage.enter()
        try await stage.sheet()
        XCTAssertEqual(fleet.panel?.id, Panel.options(host.id).id)
        XCTAssertTrue(fleet.forms.tab === choice)
        XCTAssertEqual(choice.agent, "codex")
        XCTAssertEqual(choice.chat, false)
        XCTAssertEqual(choice.model, ModelSelection(id: "astra", effort: "high"))

        // Asked for, and the app is left before the computer answers.
        choice.sending = true
        try await stage.leave()
        fleet.opened(.opened(7), by: choice, on: host)
        stage.enter()
        XCTAssertNil(fleet.panel)
        XCTAssertEqual(host.selected, 7)

        // Another sheet begins with nothing chosen, and that answer is not for it.
        fleet.panel = .options(host.id)
        XCTAssertNil(fleet.forms.tab.agent)
        XCTAssertFalse(fleet.forms.tab.sending)
        fleet.opened(.opened(1), by: choice, on: host)
        XCTAssertNotNil(fleet.panel)
        XCTAssertEqual(host.selected, 7)
    }

    /// New work that is over takes its sheet of branches along, also where
    /// that waits behind the lock.
    func testTheBranchesOfNewWorkGoWithItBehindTheAppLock() async throws {
        let stage = try await Stage()
        defer { stage.close() }
        let fleet = stage.fleet
        fleet.startWork(on: stage.host)
        fleet.panel = .branches
        try await stage.sheet()
        try await stage.leave()
        fleet.leaveNewWork()
        stage.enter()
        XCTAssertNil(fleet.panel)
    }
}
