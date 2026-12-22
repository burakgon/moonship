import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

/// The app's window with one computer in it, "Office", and its Terminal 1. One
/// after another, never beside other tests: the app lock is one for the whole
/// app.
@MainActor final class Stage {
    /// How the app stands for the system.
    @MainActor @Observable fileprivate final class Stand { var phase = ScenePhase.active }
    private struct Root: View {
        let fleet: Fleet
        let stand: Stand
        var body: some View { WindowRoot(fleet: fleet).environment(\.scenePhase, stand.phase) }
    }

    let fleet = Fleet(windows: ProfileWindows())
    let computer: ScriptedComputer
    private let stand = Stand()
    private let window: UIWindow
    private let before: UIWindow?
    private let lock = Preferences.shared.lock
    var host: Computer { computer.host }
    var tab: NameAsked { .tab(TabAsked(host: host.id, id: 1)) }

    /// `answers`: what the computer says of its projects (``ScriptedComputer``).
    init(_ answers: [String: ([String]) -> String?] = [:]) async throws {
        for _ in 0..<200 where UIApplication.shared.connectedScenes.isEmpty {
            try await Task.sleep(for: .milliseconds(50))
        }
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        computer = try await ScriptedComputer(answers)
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

    /// Shows a page of the app in a sheet of its own, with what the window
    /// tells its pages.
    func show(_ page: some View) {
        let page = NavigationStack { page }.environment(fleet).environment(Preferences.shared)
        window.rootViewController?.present(UIHostingController(rootView: page), animated: false)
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

    /// The field of the system's question that asks for a name.
    func question(line: UInt = #line) async throws -> UITextField {
        func field() -> UITextField? {
            guard let alert = over as? UIAlertController, !alert.isBeingDismissed else { return nil }
            return alert.textFields?.first
        }
        try await until("The name is not asked for", line: line) { field() != nil }
        return try XCTUnwrap(field())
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
