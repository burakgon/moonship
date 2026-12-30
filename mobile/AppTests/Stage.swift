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

    /// It takes a keyboard's commands while no field has it, as the app's own does.
    private final class Host: UIHostingController<Root> {
        override var canBecomeFirstResponder: Bool { true }
        override var inputView: UIView? { noKeyboard }
        private let noKeyboard = UIView(frame: .zero)
    }

    let fleet = Fleet(windows: ProfileWindows())
    let computer: ScriptedComputer
    private let stand = Stand()
    private let window: UIWindow
    private let before: UIWindow?
    private let lock = Preferences.shared.lock
    var host: Computer { computer.host }
    var phase: ScenePhase {
        get { stand.phase }
        set { stand.phase = newValue }
    }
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
        window.rootViewController = Host(rootView: Root(fleet: fleet, stand: stand))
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
        await drawn()
    }

    /// Two pictures were drawn since: of what changes twice within one, SwiftUI tells the app the first change alone.
    private func drawn() async {
        await withCheckedContinuation { done in
            CADisplayLink(target: Pictures(2) { done.resume() }, selector: #selector(Pictures.next)).add(to: .main, forMode: .common)
        }
    }

    private final class Pictures: NSObject {
        private var left: Int
        private let over: () -> Void

        init(_ count: Int, over: @escaping () -> Void) { (left, self.over) = (count, over) }

        @objc func next(_ link: CADisplayLink) {
            left -= 1
            guard left == 0 else { return }
            link.invalidate()
            over()
        }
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

    /// The device is opened or folded: its window is laid out wide, or narrow.
    func fold(open: Bool) async throws {
        window.rootViewController?.traitOverrides.horizontalSizeClass = open ? .regular : .compact
        try await until("The window is laid out as before") { self.fleet.expanded == open }
        try await Task.sleep(for: .milliseconds(300))
    }

    /// The system's type is that large.
    func type(_ size: UIContentSizeCategory) {
        window.rootViewController?.traitOverrides.preferredContentSizeCategory = size
    }

    /// The Terminal that is in sight.
    var canvas: GridView? {
        // Each view once: a lazy search asks for each found one again, at every depth.
        func find(_ view: UIView) -> GridView? {
            if let grid = view as? GridView { return grid }
            for inner in view.subviews { if let grid = find(inner) { return grid } }
            return nil
        }
        return find(window)
    }

    /// The list, as the system draws it.
    var list: UICollectionView? {
        func find(_ view: UIView) -> UICollectionView? {
            if let list = view as? UICollectionView, list.bounds.height > 300 { return list }
            for inner in view.subviews { if let list = find(inner) { return list } }
            return nil
        }
        return find(window)
    }

    /// Holds a finger on something of that name for as long as opens its menu.
    func hold(_ id: String, line: UInt = #line) async throws -> UIContextMenuInteraction {
        try await until("There is no “\(id)” to hold", line: line) { self.frame(id) != nil }
        let place = try XCTUnwrap(frame(id), line: line)
        let middle = CGPoint(x: place.midX, y: place.midY)
        func menus(_ view: UIView) -> [UIContextMenuInteraction] {
            view.interactions.compactMap { $0 as? UIContextMenuInteraction }
                + view.subviews.filter { !$0.isHidden && $0.convert($0.bounds, to: nil).contains(middle) }.flatMap(menus)
        }
        // What a finger is on hears of it before what holds that.
        let menu = try XCTUnwrap(menus(window).last, "Nothing of “\(id)” has a menu", line: line)
        let present = Selector(("_presentMenuAtLocation:"))
        XCTAssertTrue(menu.responds(to: present), line: line)
        typealias Present = @convention(c) (AnyObject, Selector, CGPoint) -> Void
        unsafeBitCast(menu.method(for: present), to: Present.self)(menu, present, menu.view?.convert(middle, from: nil) ?? .zero)
        return menu
    }

    /// The rows of the menu that is open.
    var menuRows: Set<ObjectIdentifier> { scene?.menuRows ?? [] }

    /// The second lines that the bars of the sheet have from their pages. What
    /// holds a stack has the line of its page as well, and no bar shows it.
    var barLines: [String] {
        func pages(_ page: UIViewController) -> [UIViewController] { [page] + page.children.flatMap(pages) }
        let shown = (over.map(pages) ?? []).filter { $0.parent is UINavigationController }
        return shown.map(\.navigationItem).compactMap { item in
            item.attributedSubtitle.map { String($0.characters) } ?? item.subtitle
        }.filter { !$0.isEmpty }
    }

    /// Whether the window says these words to VoiceOver.
    func says(_ words: String) -> Bool { heard { $0.accessibilityLabel == words } != nil }
    /// All that it says to it where these words are a part of that.
    func said(with words: String) -> String? {
        heard { $0.accessibilityLabel?.contains(words) == true }?.accessibilityLabel
    }

    /// Whether a control of that name is there and takes a press.
    func takes(_ id: String) -> Bool {
        heard { ScriptedChat.name(of: $0) == id }?.accessibilityTraits.contains(.notEnabled) == false
    }

    /// Whether something of that name is there.
    func has(_ id: String) -> Bool { heard { ScriptedChat.name(of: $0) == id } != nil }

    /// What a control says of itself.
    func label(_ id: String) -> String? { heard { ScriptedChat.name(of: $0) == id }?.accessibilityLabel }

    /// Where it stands on the screen.
    func frame(_ id: String) -> CGRect? { heard { ScriptedChat.name(of: $0) == id }?.accessibilityFrame }

    /// Presses it once it does, as VoiceOver would.
    func press(_ id: String, line: UInt = #line) async throws {
        try await until("There is no “\(id)” to press", line: line) { self.takes(id) }
        _ = heard { ScriptedChat.name(of: $0) == id }?.accessibilityActivate()
    }

    /// What VoiceOver offers for it, by name.
    func offers(_ id: String) -> [String] {
        heard { ScriptedChat.name(of: $0) == id }?.accessibilityCustomActions?.map(\.name) ?? []
    }

    /// Does what VoiceOver offers for it by that name.
    func act(_ id: String, _ words: String, line: UInt = #line) async throws {
        func offered() -> UIAccessibilityCustomAction? {
            heard { ScriptedChat.name(of: $0) == id }?.accessibilityCustomActions?.first { $0.name == words }
        }
        try await until("“\(words)” is not offered for “\(id)”", line: line) { offered() != nil }
        let action = try XCTUnwrap(offered(), line: line)
        _ = action.actionHandler?(action)
        try await Task.sleep(for: .milliseconds(60))
    }

    private func heard(_ meant: (NSObject) -> Bool) -> NSObject? {
        ScriptedChat.heard
        return ScriptedChat.element(in: window, meant)
    }

    /// Gives an answer of the system's question, as a press on it does.
    func answer(_ question: UIAlertController, _ words: String) async throws {
        let answer = try XCTUnwrap(question.actions.first { $0.title == words }, "\(question.actions.map(\.title))")
        XCTAssertTrue(answer.responds(to: Selector(("handler"))))
        typealias Handler = @convention(block) (UIAlertAction) -> Void
        let handler = try unsafeBitCast(XCTUnwrap(answer.value(forKey: "handler")) as AnyObject, to: Handler.self)
        // While it stands: once it went, its answers do nothing.
        handler(answer)
        await withCheckedContinuation { gone in question.dismiss(animated: false) { gone.resume() } }
    }

    /// Presses an answer of the system's question and lets it go as the
    /// system does. After `answer` it counts as shown for a moment longer
    /// now and then, and the next that is asked right then does not come.
    func press(_ words: String, of question: UIAlertController) throws {
        let answer = try XCTUnwrap(question.actions.first { $0.title == words }, "\(question.actions.map(\.title))")
        question.perform(Selector(("_dismissWithAction:")), with: answer)
    }

    var over: UIViewController? { window.rootViewController?.presentedViewController }
    var scene: UIWindowScene? { window.windowScene }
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
            // Each is asked once: a lazy map asks the one it finds again, at every depth.
            for below in view.subviews { if let area = find(below) { return area } }
            return nil
        }
        return find(window)
    }

    /// The page in front of the sheet.
    private var page: UIViewController? {
        func find(_ page: UIViewController) -> UINavigationController? {
            if let page = page as? UINavigationController { return page }
            for below in page.children { if let page = find(below) { return page } }
            return nil
        }
        return over.flatMap(find)?.topViewController
    }

    /// What it is called.
    var title: String? { page?.navigationItem.title }

    /// Presses the last sign of its bar: Open, Save.
    func confirm(line: UInt = #line) async throws {
        var sign: UIBarButtonItem? { page?.navigationItem.trailingItemGroups.last?.barButtonItems.last }
        try await sheet(line: line)
        try await until("Its bar has nothing to press", line: line) { sign?.isEnabled == true }
        let pressed = try XCTUnwrap(sign)
        _ = pressed.target?.perform(try XCTUnwrap(pressed.action), with: pressed)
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

    func until(_ otherwise: @autoclosure () -> String, line: UInt = #line, _ met: () -> Bool) async throws {
        guard try await comes(met) else {
            XCTFail(otherwise(), line: line)
            throw CancellationError()
        }
    }
}

extension UIWindowScene {
    /// The rows of the menu that is open, each as the very view that takes a
    /// finger: another one once the menu is made anew. While it opens there are
    /// two of each, of which one goes.
    @MainActor var menuRows: Set<ObjectIdentifier> {
        func rows(_ view: UIView) -> [UIView] {
            "\(type(of: view))".contains("ContextMenuCellContentView") ? [view] : view.subviews.flatMap(rows)
        }
        return Set(windows.flatMap(rows).map { ObjectIdentifier($0) })
    }
}
