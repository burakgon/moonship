import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

@MainActor
final class WindowTests: XCTestCase {
    /// The app's window scene: on a simulator that has just started, the
    /// tests may begin before it is there.
    private func windowScene() async throws -> UIWindowScene {
        for _ in 0..<200 {
            if let scene = UIApplication.shared.connectedScenes.compactMap({ $0 as? UIWindowScene }).first { return scene }
            try await Task.sleep(for: .milliseconds(50))
        }
        return try XCTUnwrap(nil, "No window scene after ten seconds.")
    }

    func testLongPasteCanBeReadToTheEndWithoutTypingIntoTheShell() async throws {
        let scene = try await windowScene()
        let fleet = Fleet()
        let host = Computer(
            Profile(name: "Studio", endpoint: .init(host: "test.invalid", user: "tester"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let pipe = EngineTests.CapturePipe()
        host.terminals[1] = terminal
        host.selected = 1
        terminal.rawPipe = pipe
        terminal.ingest(.attached(45, 21, 0))

        func field(in view: UIView) -> ComposeView? {
            if let found = view as? ComposeView { return found }
            for child in view.subviews {
                if let found = field(in: child) { return found }
            }
            return nil
        }

        let previous = scene.keyWindow
        let window = UIWindow(windowScene: scene)
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }
        for large in [false, true] {
            window.traitOverrides.preferredContentSizeCategory = large ? .accessibilityExtraExtraLarge : .large
            let sample = "echo one\recho two\r\necho \u{202E}last"
            terminal.draft = ""
            let pasted = large ? sample : String(repeating: "echo abcdefghij\n", count: 65_536) + sample
            XCTAssertTrue(terminal.paste(pasted, source: .clipboard))
            XCTAssertTrue(terminal.composing)
            let content = ComposeRow(terminal: terminal).padding(16)
                .frame(maxHeight: .infinity, alignment: .bottom)
                .environment(fleet)
                .environment(\.locale, Locale(identifier: large ? "tr" : "en"))
                .preferredColorScheme(large ? .light : .dark)
            window.rootViewController = UIHostingController(rootView: content)
            window.makeKeyAndVisible()
            for _ in 0..<24 {
                try await Task.sleep(for: .milliseconds(100))
                if field(in: window) != nil { break }
            }
            let text = try XCTUnwrap(field(in: window))
            try await Task.sleep(for: .milliseconds(500))
            XCTAssertTrue(text.isEditable)
            XCTAssertTrue(text.text.hasSuffix(sample))
            XCTAssertGreaterThanOrEqual(text.bounds.height, 44)
            XCTAssertLessThanOrEqual(text.bounds.height, ComposeField.tallest)
            // Its end is in sight, and nothing stands below it.
            XCTAssertGreaterThanOrEqual(text.bounds.maxY + 1, text.contentSize.height)
            let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
                window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
            }
            let attachment = XCTAttachment(image: image)
            attachment.name = large ? "Large type paste" : "Last line of long paste"
            attachment.lifetime = .keepAlways
            add(attachment)
            XCTAssertTrue(pipe.received.isEmpty)
            XCTAssertTrue(terminal.draft.hasSuffix(sample))
        }
    }

    func testTheFieldOverTheKeysAndTheProgramHandTheKeyboardToEachOther() async throws {
        let scene = try await windowScene()
        let window = UIWindow(windowScene: scene)
        let previous = scene.keyWindow
        let root = UIViewController()
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        terminal.keyboard = true
        terminal.ready = true
        let grid = GridView()
        grid.frame = root.view.bounds
        root.view.addSubview(grid)
        grid.configure(terminal: terminal, active: true, theme: .dark, type: TypeSettings())
        grid.input.holdsFocus = true
        XCTAssertTrue(grid.input.becomeFirstResponder())
        func drainFocusEvents() async {
            await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
        }
        let hand = ComposeField.Coordinator()
        defer { withExtendedLifetime(hand) {} }
        func field() -> ComposeView {
            let view = ComposeView()
            view.delegate = hand
            view.terminal = terminal
            view.take(terminal.draft)
            view.frame = CGRect(x: 0, y: 0, width: 200, height: 44)
            view.followKeyboard()
            root.view.addSubview(view)
            return view
        }

        // Opened over a raised keyboard, it has it at once and types nothing into the program.
        terminal.openCompose()
        let cover = field()
        XCTAssertTrue(cover.isFirstResponder)
        grid.setKeyboard(terminal.takesKeys)
        await drainFocusEvents()
        XCTAssertTrue(terminal.keyboard && cover.isFirstResponder)
        cover.insertText("git log")
        XCTAssertEqual(terminal.draft, "git log")

        // A fold takes the field out of its window and shows another: the
        // words are there, a word still being composed with them, and so is
        // the keyboard.
        cover.setMarkedText("に", selectedRange: NSRange(location: 1, length: 0))
        XCTAssertEqual(terminal.draft, "git logに")
        cover.removeFromSuperview()
        await drainFocusEvents()
        XCTAssertTrue(terminal.keyboard && terminal.composing)
        let interior = field()
        XCTAssertTrue(interior.isFirstResponder)
        XCTAssertEqual(interior.text, "git logに")
        await drainFocusEvents()

        // Put away by hand, the field and its words stay.
        XCTAssertTrue(interior.resignFirstResponder())
        await drainFocusEvents()
        XCTAssertFalse(terminal.keyboard)
        XCTAssertTrue(terminal.composing)
        XCTAssertEqual(terminal.draft, "git logに")
        XCTAssertTrue(interior.becomeFirstResponder())
        XCTAssertTrue(terminal.keyboard)

        // Taken for a question of the system's, it is back once that is
        // answered. One with a field: without it the system leaves the
        // keyboard where it is unless a hardware one was ever there.
        let question = UIAlertController(title: "Question", message: nil, preferredStyle: .alert)
        question.addTextField()
        root.present(question, animated: false)
        for _ in 0..<80 where interior.isFirstResponder { try await Task.sleep(for: .milliseconds(50)) }
        await drainFocusEvents()
        XCTAssertTrue(!interior.isFirstResponder && terminal.keyboard)
        root.dismiss(animated: false)
        for _ in 0..<80 where !interior.isFirstResponder || root.presentedViewController != nil {
            try await Task.sleep(for: .milliseconds(50))
        }
        XCTAssertTrue(interior.isFirstResponder && terminal.keyboard)

        // Closed, the program has the keyboard before the field is gone.
        terminal.closeCompose()
        XCTAssertTrue(grid.input.isFirstResponder)
        XCTAssertTrue(terminal.inputOwner === grid.input)
        interior.removeFromSuperview()
        await drainFocusEvents()
        XCTAssertTrue(terminal.keyboard && terminal.takesKeys)
        XCTAssertEqual(terminal.draft, "git logに")
    }

    /// A sheet or a cover over the session has the keyboard for itself. That
    /// does not put it away: the program has it again once nothing is over it.
    func testWhatStandsOverASessionOnlyBorrowsItsKeyboard() async throws {
        let scene = try await windowScene()
        let window = UIWindow(windowScene: scene)
        let previous = scene.keyWindow
        let fleet = Fleet(windows: ProfileWindows())
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        terminal.keyboard = true
        terminal.ready = true
        let canvas = TerminalCanvas(
            terminal: terminal, active: true, type: TypeSettings(), openURL: { _ in }, activate: {}, paste: { _ in })
        let root = UIHostingController(rootView: canvas.environment(fleet).environment(\.theme, .dark))
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
            fleet.shutdown()
        }
        func wait(for met: () -> Bool) async throws {
            for _ in 0..<80 where !met() { try await Task.sleep(for: .milliseconds(50)) }
        }
        try await wait { terminal.inputOwner?.isFirstResponder == true }
        let input = try XCTUnwrap(terminal.inputOwner)
        XCTAssertTrue(input.isFirstResponder)

        // A page comes over it, with a field of its own.
        fleet.panel = .browser(host.id)
        let field = UITextField(frame: CGRect(x: 0, y: 0, width: 200, height: 44))
        root.view.addSubview(field)
        XCTAssertTrue(field.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(terminal.keyboard)
        // What goes on in the session meanwhile takes nothing from that field.
        terminal.ready = false
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(field.isFirstResponder)
        terminal.ready = true

        field.removeFromSuperview()
        fleet.panel = nil
        try await wait { input.isFirstResponder }
        XCTAssertTrue(input.isFirstResponder && terminal.keyboard)

        // So does a question of the system's, whatever goes on meanwhile.
        let question = UIAlertController(title: "Question", message: nil, preferredStyle: .alert)
        question.addTextField()
        root.present(question, animated: false)
        try await wait { !input.isFirstResponder }
        terminal.ready = false
        try await Task.sleep(for: .milliseconds(200))
        terminal.ready = true
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(terminal.keyboard && !input.isFirstResponder)
        root.dismiss(animated: false)
        try await wait { input.isFirstResponder && root.presentedViewController == nil }
        XCTAssertTrue(input.isFirstResponder && terminal.keyboard)

        // Put away by the person, it stays away.
        XCTAssertTrue(input.resignFirstResponder())
        try await wait { !terminal.keyboard }
        XCTAssertFalse(terminal.keyboard || input.isFirstResponder)
    }

    /// The keyboard is the chat's, not its view's: a fold builds the chat
    /// anew, also under a cover the keyboard is lent to, and it writes on.
    /// A page over the session puts it down, and nothing brings it up again.
    func testAChatsKeyboardOutlivesItsViewButNoPage() async throws {
        let scene = try await windowScene()
        let window = UIWindow(windowScene: scene)
        let previous = scene.keyWindow
        let fleet = Fleet(windows: ProfileWindows())
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        host.terminals[1] = terminal
        var layout = Sidebar()
        layout.rows = [.terminal(1)]
        layout.chats = [1: "0123456789abcdef0123456789abcdef"]
        host.layout = layout
        host.selected = 1
        fleet.computers = [host]
        fleet.focused = host.id
        fleet.compactColumn = .detail
        XCTAssertTrue(terminal.showsChatView && fleet.showsDetail)
        func chat() -> AnyView {
            AnyView(
                ChatView(host: host, terminal: terminal, feed: terminal.chatFeed(), alone: true).id(UUID())
                    .environment(fleet).environment(Preferences.shared).environment(\.theme, .dark))
        }
        let root = UIHostingController(rootView: chat())
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
            fleet.shutdown()
        }
        let cover = UITextField(frame: CGRect(x: 0, y: 0, width: 200, height: 44))
        func field(in view: UIView) -> UIView? {
            if view !== cover, view is UITextView || view is UITextField { return view }
            for inner in view.subviews { if let found = field(in: inner) { return found } }
            return nil
        }
        func wait(for met: () -> Bool) async throws {
            for _ in 0..<80 where !met() { try await Task.sleep(for: .milliseconds(50)) }
        }
        func write() async throws -> UIView {
            try await wait { field(in: root.view) != nil }
            let there = try XCTUnwrap(field(in: root.view))
            if !there.isFirstResponder { XCTAssertTrue(there.becomeFirstResponder()) }
            try await wait { terminal.chatKeyboard != nil }
            XCTAssertNotNil(terminal.chatKeyboard)
            return there
        }
        func buildAnew(after old: UIView) async throws {
            root.rootView = chat()
            try await wait { old.window == nil && field(in: root.view) != nil }
            XCTAssertNil(old.window)
        }

        let first = try await write()
        try await buildAnew(after: first)
        try await wait { field(in: root.view)?.isFirstResponder == true }
        let second = try XCTUnwrap(field(in: root.view))
        XCTAssertTrue(second.isFirstResponder && terminal.chatKeyboard != nil)

        fleet.panel = .browser(host.id)
        root.view.addSubview(cover)
        XCTAssertTrue(cover.becomeFirstResponder())
        try await Task.sleep(for: .milliseconds(200))
        try await buildAnew(after: second)
        try await Task.sleep(for: .milliseconds(200))
        XCTAssertTrue(cover.isFirstResponder && terminal.chatKeyboard != nil)
        cover.removeFromSuperview()
        fleet.panel = nil
        try await wait { field(in: root.view)?.isFirstResponder == true }
        XCTAssertEqual(field(in: root.view)?.isFirstResponder, true)

        let pages: [() -> Void] = [
            { fleet.pages = [WorkRoute(.changes, terminal, on: host)] },
            { terminal.chatFeed().sheet = .about },
        ]
        for open in pages {
            let there = try await write()
            open()
            try await wait { !there.isFirstResponder && terminal.chatKeyboard == nil }
            XCTAssertFalse(there.isFirstResponder)
            XCTAssertNil(terminal.chatKeyboard)
            fleet.pages = []
            terminal.chatFeed().sheet = nil
            try await Task.sleep(for: .milliseconds(300))
            XCTAssertNil(terminal.chatKeyboard)
            XCTAssertFalse(field(in: root.view)?.isFirstResponder == true)
        }

        // Put away by a person, it stays away.
        let last = try await write()
        XCTAssertTrue(last.resignFirstResponder())
        try await wait { terminal.chatKeyboard == nil }
        XCTAssertNil(terminal.chatKeyboard)
        try await buildAnew(after: last)
        try await Task.sleep(for: .milliseconds(300))
        XCTAssertFalse(field(in: root.view)?.isFirstResponder == true)

        // Another session in front: what was written here is over.
        _ = try await write()
        host.terminals[2] = Terminal(id: 2, host: host)
        host.selected = 2
        root.rootView = AnyView(EmptyView())
        try await wait { terminal.chatKeyboard == nil }
        XCTAssertNil(terminal.chatKeyboard)
    }

    func testKeyboardHandoffWhenTwoCanvasesOverlap() async throws {
        let scene = try await windowScene()
        let window = UIWindow(windowScene: scene)
        let previous = scene.keyWindow
        let root = UIViewController()
        window.rootViewController = root
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }
        let host = Computer(Profile(name: "Studio", endpoint: .init(host: "host.invalid", user: "test")))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        terminal.keyboard = true
        terminal.ready = true
        let cover = GridView()
        let interior = GridView()
        let restored = GridView()
        func attach(_ view: GridView) {
            view.frame = root.view.bounds
            root.view.addSubview(view)
            view.configure(terminal: terminal, active: true, theme: .dark, type: TypeSettings())
            view.input.holdsFocus = true
            XCTAssertTrue(view.input.becomeFirstResponder())
            XCTAssertTrue(terminal.inputOwner === view.input)
        }
        func drainFocusEvents() async {
            await withCheckedContinuation { done in DispatchQueue.main.async { done.resume() } }
        }
        attach(cover)
        attach(interior)
        try await Task.sleep(for: .milliseconds(100))
        cover.input.textViewDidEndEditing(cover.input)
        cover.releaseInput()
        cover.removeFromSuperview()
        XCTAssertTrue(interior.input.isFirstResponder)
        XCTAssertTrue(terminal.keyboard)
        XCTAssertTrue(terminal.inputOwner === interior.input)
        // UIKit can end editing first, then detach the old view, and
        // only later install the next canvas in the collapsed column.
        XCTAssertTrue(interior.input.resignFirstResponder())
        interior.removeFromSuperview()
        await drainFocusEvents()
        XCTAssertTrue(terminal.keyboard)
        XCTAssertNil(terminal.inputOwner)
        attach(restored)
        let next = Terminal(id: 2, host: host)
        next.keyboard = true
        restored.configure(terminal: next, active: true, theme: .dark, type: TypeSettings())
        await drainFocusEvents()
        XCTAssertTrue(restored.input.isFirstResponder)
        XCTAssertNil(terminal.inputOwner)
        XCTAssertTrue(next.inputOwner === restored.input)
        XCTAssertFalse(restored.input.enabledForInput)
        XCTAssertFalse(next.canType)
        XCTAssertTrue(restored.input.resignFirstResponder())
        await drainFocusEvents()
        XCTAssertFalse(next.keyboard)
        XCTAssertNil(next.inputOwner)

        // A software hold has no key-up in the terminal. Break the
        // editing session once to stop a repeat, then restore focus.
        attach(restored)
        restored.input.enabledForInput = true
        restored.input.deleteBackward()
        next.keyboard = true
        restored.configure(terminal: next, active: true, theme: .dark, type: TypeSettings())
        XCTAssertFalse(restored.input.isFirstResponder)
        restored.setKeyboard(true)
        await drainFocusEvents()
        XCTAssertTrue(restored.input.isFirstResponder)
        XCTAssertTrue(next.inputOwner === restored.input)
        XCTAssertNil(terminal.inputOwner)
        XCTAssertNil(restored.input.markedTextRange)
        XCTAssertTrue(restored.input.resignFirstResponder())
        await drainFocusEvents()
        XCTAssertFalse(next.keyboard)
    }

    /// Where the session is on the screen the app says so, too: what the
    /// system tells of a place's column as it comes back is of before.
    func testTheSessionInFrontIsTheOneTheAppBelievesIn() async throws {
        let scene = try await windowScene()
        let previous = scene.keyWindow
        let window = UIWindow(windowScene: scene)
        let fleet = Fleet(windows: ProfileWindows())
        fleet.locked = false
        fleet.started = true
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "studio.invalid", user: "test")))
        host.state = .online
        host.layout.rows = [.terminal(1)]
        let terminal = Terminal(id: 1, host: host)
        host.terminals[1] = terminal
        terminal.ingest(.attached(42, 16, 0))
        fleet.show(host)
        window.rootViewController = UIHostingController(rootView: WindowRoot(fleet: fleet))
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
            fleet.shutdown()
        }
        /// How many stand in the split view in front: one is the list alone.
        func pages(_ one: UIViewController? = nil, split: Bool = false) -> Int? {
            guard let one = one ?? window.rootViewController else { return nil }
            if split, let stack = one as? UINavigationController { return stack.viewControllers.count }
            let split = split || one is UISplitViewController
            let inside = (one as? UITabBarController)?.selectedViewController.map { [$0] } ?? one.children
            for child in inside { if let count = pages(child, split: split) { return count } }
            return nil
        }
        func places(_ one: UIViewController?) -> UITabBarController? {
            if let tabs = one as? UITabBarController { return tabs }
            for child in one?.children ?? [] { if let tabs = places(child) { return tabs } }
            return nil
        }
        func settled(_ name: String, session: Bool = true) async throws {
            try await Task.sleep(for: .milliseconds(900))
            guard !fleet.expanded else { return XCTAssertTrue(fleet.showsDetail, name) }
            XCTAssertEqual(pages(), session ? 2 : 1, name)
            XCTAssertEqual(places(window.rootViewController)?.isTabBarHidden, session, "The places: " + name)
            XCTAssertTrue(fleet.showsDetail == session && host.showing == session, name)
        }
        func leave(for place: HomeTab) async throws {
            fleet.go(to: place)
            try await Task.sleep(for: .milliseconds(500))
        }
        try await settled("As it begins")
        for turn in 1...2 {
            for place in [HomeTab.more, .tasks, .inbox] {
                try await leave(for: place)
                fleet.go(to: .agents)
                try await settled("Back from \(place), \(turn)")
            }
        }
        // Opened from another place, with a session left in its own.
        try await leave(for: .more)
        fleet.go(to: .inbox)
        try await settled("The Inbox after More", session: false)
        try await leave(for: .more)
        fleet.select(host, 1)
        try await settled("Opened from More")
        // Search asks for the list as its place comes back.
        try await leave(for: .tasks)
        fleet.homeTab = .agents
        fleet.compactColumn = .sidebar
        try await settled("Search from Tasks", session: false)
        // Opened from another place, with the list left in its own.
        try await leave(for: .tasks)
        fleet.select(host, 1)
        try await settled("Opened from Tasks")
    }

    // XCTest on iPhone can deliver plain special keys to the software
    // keyboard instead of the responder chain. Exercise UIKit's registered
    // commands in an actual presentation, then assert the selected panel.
    func testPaneShortcutsSurviveAResponderHandoff() throws {
        let fleet = Fleet()
        fleet.locked = false
        fleet.started = true
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "test.invalid", user: "tester")))
        host.state = .online
        host.layout.rows = [.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1])]
        for id: TerminalID in [1, 2] { host.terminals[id] = Terminal(id: id, host: host) }
        host.selected = 1
        fleet.show(host)
        host.selectedTerminal?.keyboard = true
        func tabs() -> [WorkspaceKey] {
            fleet.workspaceKeys().filter { $0.flags == [.command, .shift] && ["[", "]"].contains($0.input) }
        }
        // A hardware keyboard may be using its previously registered commands
        // until the next responder rebuild. Both directions must already exist.
        let next = try XCTUnwrap(tabs().first { $0.input == "]" })
        let previous = try XCTUnwrap(tabs().first { $0.input == "[" })
        next.action()
        XCTAssertEqual(host.selected, 2)
        XCTAssertTrue(host.selectedTerminal?.keyboard == true)
        previous.action()
        XCTAssertEqual(host.selected, 2, "A command built for the first tab still names the first tab's neighbour")
        tabs().first { $0.input == "[" }?.action()
        XCTAssertEqual(host.selected, 1)
        XCTAssertTrue(host.selectedTerminal?.keyboard == true)
        fleet.locked = true
        XCTAssertTrue(fleet.workspaceKeys().isEmpty)
    }

    func testKeyboardDismissalWaitsForTheHistoryDragToFinish() async throws {
        let host = Computer(Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
        host.state = .online
        let terminal = Terminal(id: 1, host: host)
        let screen = Screen(45, 12)
        screen.keepHistory()
        screen.feed(Data((0..<120).map { "line \($0)\r\n" }.joined().utf8))
        terminal.live = screen
        terminal.ready = true
        terminal.scroll(lines: -48)
        XCTAssertTrue(terminal.beginPan())
        _ = terminal.pages.move(-3, on: terminal)
        let top = terminal.pages.top
        terminal.fit(.init(columns: 45, rows: 27, cellWidth: 12, cellHeight: 24, colors: []))
        try await Task.sleep(for: .milliseconds(110))
        XCTAssertTrue(terminal.pages.active)
        XCTAssertEqual(screen.rows, 12)
        terminal.finishPan()
        for _ in 0..<30 where screen.rows != 27 { try await Task.sleep(for: .milliseconds(15)) }
        XCTAssertEqual(terminal.historyTop, top)
        XCTAssertEqual(terminal.visible?.rows, 27)
        XCTAssertTrue(terminal.visible?.text.hasPrefix("line \(top)\n") == true)
    }

    func testReopeningTheKeyboardOrFoldingCancelsPendingHistoryExpansion() async throws {
        let host = Computer(Profile(name: "Demo", endpoint: .init(host: "test.invalid", user: "fixture"), mode: .shell))
        host.state = .online
        let tall = GridSize(columns: 45, rows: 27, cellWidth: 12, cellHeight: 24, colors: [])
        for columns: UInt16 in [45, 72] {
            let terminal = Terminal(id: 1, host: host)
            let screen = Screen(45, 12)
            screen.keepHistory()
            screen.feed(Data((0..<120).map { "line \($0)\r\n" }.joined().utf8))
            terminal.live = screen
            terminal.ready = true
            terminal.scroll(lines: -48)
            let top = try XCTUnwrap(terminal.historyTop)
            let newer = GridSize(columns: columns, rows: 12, cellWidth: 12, cellHeight: 24, colors: [])
            terminal.fit(tall)
            terminal.fit(newer)
            try await Task.sleep(for: .milliseconds(110))
            XCTAssertEqual(terminal.grid, newer)
            XCTAssertEqual(screen.columns, 45)
            XCTAssertEqual(screen.rows, 12, "The newer layout has \(columns) columns")
            XCTAssertEqual(terminal.historyTop, top)

            // The next dismissal must work even while the program keeps printing.
            terminal.fit(tall)
            for _ in 0..<30 where screen.rows != 27 {
                terminal.ingest(.output(Data("more output\r\n".utf8)))
                try await Task.sleep(for: .milliseconds(15))
            }
            XCTAssertEqual(terminal.visible?.rows, 27)
            XCTAssertEqual(terminal.historyTop, top)
            XCTAssertTrue(terminal.visible?.text.hasPrefix("line \(top)\n") == true)
        }
    }

    /// Another computer's page asked for while one is open: nothing of that
    /// one is left on it, nor kept for it.
    func testAComputersPageIsOfTheOneAskedForLast() async throws {
        let scene = try await windowScene()
        let previous = scene.keyWindow
        let window = UIWindow(windowScene: scene)
        let fleet = Fleet(windows: ProfileWindows())
        fleet.locked = false
        fleet.started = true
        let hosts = ["studio", "luna"].map { name in
            fleet.add(Profile(name: name, endpoint: .init(host: name + ".invalid", user: "test")))
        }
        let pages = MorePages()
        pages.path = [.computer(hosts[0].id)]
        let stack = MoreStack(pages: pages) { Text(verbatim: "Computers") }
        window.rootViewController = UIHostingController(
            rootView: stack.environment(fleet).environment(Preferences.shared).environment(\.theme, .dark))
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
            fleet.shutdown()
        }
        func measured(_ counts: [Int]) async throws {
            for _ in 0..<80 where hosts.map(\.measuring) != counts { try await Task.sleep(for: .milliseconds(50)) }
            XCTAssertEqual(hosts.map(\.measuring), counts)
        }
        try await measured([1, 0])
        pages.path = [.computer(hosts[1].id)]
        try await measured([0, 1])
        // A page over it says how it is connected, too; then neither is open.
        pages.open(.direct(hosts[1].id))
        try await Task.sleep(for: .milliseconds(800))
        XCTAssertGreaterThan(hosts[1].measuring, 0)
        pages.path = []
        try await measured([0, 0])
    }

    /// The words of a question's blue answer were written in the tint of the
    /// page that asks, the page's ink: black on blue in the light look.
    func testTheAnswerOfAQuestionIsReadOnItsBlue() async throws {
        let scene = try await windowScene()
        let previous = scene.keyWindow
        let window = UIWindow(windowScene: scene)
        window.overrideUserInterfaceStyle = .light
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }
        func label(in view: UIView) -> UILabel? {
            if let found = view as? UILabel, found.text == "Answer" { return found }
            for inner in view.subviews { if let found = label(in: inner) { return found } }
            return nil
        }
        let words = Text(verbatim: "Words")
        let answer = Text(verbatim: "Answer")
        let named = words.nameAlert(
            words, isPresented: .constant(true), text: .constant(""), prompt: words, confirm: answer
        ) { _ in }
        let asked = words.askInMiddle(words, isPresented: .constant(true)) {
            Button(action: {}, label: { answer }).keyboardShortcut(.defaultAction)
        }
        for page in [AnyView(named), AnyView(asked)] {
            let root = UIHostingController(rootView: page.tint(Color.primary))
            window.rootViewController = root
            window.makeKeyAndVisible()
            for _ in 0..<80 where root.presentedViewController?.view.flatMap({ label(in: $0) }) == nil {
                try await Task.sleep(for: .milliseconds(50))
            }
            let shown = try XCTUnwrap(root.presentedViewController?.view.flatMap { label(in: $0) })
            func rgb(_ color: UIColor) -> UInt32 {
                var (red, green, blue) = (CGFloat.zero, CGFloat.zero, CGFloat.zero)
                color.resolvedColor(with: shown.traitCollection).getRed(&red, green: &green, blue: &blue, alpha: nil)
                return [red, green, blue].reduce(0) { $0 << 8 | UInt32((min(max($1, 0), 1) * 255).rounded()) }
            }
            let ground = try XCTUnwrap(UIColor(named: "AccentColor"))
            XCTAssertGreaterThan(Theme.contrast(rgb(shown.textColor), rgb(ground)), 4.5)
            root.dismiss(animated: false)
        }
    }

    func testChangingWindowKeepsTheSelectionAndBothDrafts() async throws {
        let scene = try await windowScene()
        // The list is beside the work, however it was left on this simulator.
        let left = UserDefaults.standard.object(forKey: "list-away")
        UserDefaults.standard.set(false, forKey: "list-away")
        defer { UserDefaults.standard.set(left, forKey: "list-away") }
        let fleet = Fleet()
        fleet.locked = false
        fleet.started = true
        let host = fleet.add(Profile(name: "Studio", endpoint: .init(host: "test.invalid", user: "tester")))
        host.state = .online
        host.layout.rows = [.split(horizontal: true, children: [.terminal(1), .terminal(2)], weights: [1, 1])]
        for id: TerminalID in [1, 2] {
            let t = Terminal(id: id, host: host)
            host.terminals[id] = t
            var f = Facts(id: id)
            f.name = id == 1 ? "Development" : "Notes"
            f.folder = "/Projects/Studio"
            host.facts[id] = f
            let text = Data((id == 1 ? "Moonship\r\nAll checks passed.\r\n" : "İstanbul • 東京 • 🚀\r\n").utf8)
            t.ingest(.attached(42, 16, UInt64(text.count)))
            t.ingest(.output(text))
        }
        host.selected = 2
        fleet.show(host)
        let original = try XCTUnwrap(host.selectedTerminal)
        original.draft = "Terminal draft"
        original.agent.text = "Agent draft"
        let container = UIViewController()
        let window = UIWindow(windowScene: scene)
        window.rootViewController = container
        window.isHidden = false
        defer {
            window.isHidden = true
            window.rootViewController = nil
        }
        let root = UIHostingController(rootView: WindowRoot(fleet: fleet))
        // The rectangles below describe usable space. Do not subtract
        // the test device's safe area from an unrelated window size.
        root.safeAreaRegions = []
        container.addChild(root)
        container.view.addSubview(root.view)
        root.didMove(toParent: container)
        // A folding phone's inner screen held upright (669 × 951) keeps the
        // list beside the work (0.32): what the list leaves is too narrow
        // for two panes side by side, so the split shows one at a time.
        for (width, height, regular, split) in [
            (466, 678, false, false), (951, 669, true, true), (669, 951, true, false),
            (585, 917, true, false), (951, 441, true, false), (951, 669, true, true),
            (375, 612, false, false), (466, 678, false, false),
        ] {
            root.traitOverrides.horizontalSizeClass = regular ? .regular : .compact
            root.traitOverrides.verticalSizeClass = .regular
            root.view.frame = CGRect(x: 0, y: 0, width: width, height: height)
            root.view.setNeedsLayout()
            root.view.layoutIfNeeded()
            try await Task.sleep(for: .milliseconds(400))
            XCTAssertTrue(host.selectedTerminal === original)
            XCTAssertEqual(host.visible, split ? [1, 2] : [2], "Workspace \(width)×\(height), regular \(regular)")
            XCTAssertEqual(host.selectedTerminal?.draft, "Terminal draft")
            XCTAssertEqual(host.selectedTerminal?.agent.text, "Agent draft")
            XCTAssertTrue(host.selectedTerminal?.ready == true)
            XCTAssertNotNil(original.grid)
            XCTAssertTrue(fleet.current === host)
            let format = UIGraphicsImageRendererFormat()
            format.scale = 1
            let rendered = UIGraphicsImageRenderer(size: root.view.bounds.size, format: format).image { _ in
                root.view.drawHierarchy(in: root.view.bounds, afterScreenUpdates: true)
            }
            let result = XCTAttachment(image: rendered)
            result.name = "Geometry-\(width)x\(height)"
            result.lifetime = .keepAlways
            add(result)
        }
    }
}
