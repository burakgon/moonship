import MoonshipBridge
import SwiftUI
import XCTest

@testable import Moonship

@MainActor
final class WindowTests: XCTestCase {
    func testLongPasteCanBeReadToTheEndWithoutTypingIntoTheShell() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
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

        func preview(in view: UIView) -> UITextView? {
            if view.accessibilityIdentifier == "paste-preview" { return view as? UITextView }
            for child in view.subviews {
                if let text = preview(in: child) { return text }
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
            let content = Color.clear
                .modifier(PasteConfirmation(terminal: terminal, source: .draft))
                .environment(fleet)
                .environment(\.locale, Locale(identifier: large ? "tr" : "en"))
                .preferredColorScheme(large ? .light : .dark)
            let host = UIHostingController(rootView: content)
            window.rootViewController = host
            window.makeKeyAndVisible()
            let sample = "echo one\recho two\r\necho \u{202E}last"
            terminal.draft = large ? sample : String(repeating: "echo abcdefghij\n", count: 65_536) + sample
            XCTAssertFalse(terminal.paste(terminal.draft, source: .draft))
            for _ in 0..<24 {
                try await Task.sleep(for: .milliseconds(100))
                if host.presentedViewController?.transitionCoordinator == nil, preview(in: window) != nil { break }
            }
            let text = try XCTUnwrap(preview(in: window))
            XCTAssertFalse(text.isEditable)
            XCTAssertGreaterThan(text.bounds.height, 45)
            XCTAssertTrue(text.text.hasSuffix("echo one\necho two\necho ⟨U+202E⟩last"))
            text.scrollRangeToVisible(NSRange(location: text.text.utf16.count - 1, length: 1))
            try await Task.sleep(for: .milliseconds(500))
            XCTAssertGreaterThanOrEqual(text.bounds.maxY + 12, text.contentSize.height)
            let image = UIGraphicsImageRenderer(bounds: window.bounds).image { _ in
                window.drawHierarchy(in: window.bounds, afterScreenUpdates: true)
            }
            let attachment = XCTAttachment(image: image)
            attachment.name = large ? "Large type paste" : "Last line of long paste"
            attachment.lifetime = .keepAlways
            add(attachment)
            terminal.pasteReview = nil
            XCTAssertTrue(pipe.received.isEmpty)
            XCTAssertTrue(terminal.draft.hasSuffix(sample))
            host.dismiss(animated: false)
        }
    }

    func testSidebarStatusKeepsTheWholeStateWhenTheAgentNameDoesNotFit() throws {
        var facts = Facts(id: 4)
        facts.status = "blocked"
        facts.app = "Long agent name"
        func size(_ view: some View, width: CGFloat = 800) throws -> CGSize {
            let renderer = ImageRenderer(content: view.font(.caption).environment(\.dynamicTypeSize, .large))
            renderer.proposedSize = ProposedViewSize(width: width, height: nil)
            renderer.scale = 3
            return try XCTUnwrap(renderer.uiImage).size
        }
        let short = try size(Text(verbatim: facts.statusLine(includeApp: false)))
        let full = try size(Text(verbatim: facts.subtitle))
        let label = TerminalStatusLine(facts: facts)
        let compact = try size(label, width: short.width + 8)
        XCTAssertEqual(compact.width, short.width, accuracy: 1)
        XCTAssertEqual(compact.height, short.height, accuracy: 1)
        XCTAssertEqual(try size(label).width, full.width, accuracy: 1)
        XCTAssertGreaterThan(try size(label, width: short.width * 0.65).height, short.height)
    }

    func testKeyboardHandoffWhenTwoCanvasesOverlap() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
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

    func testChangingWindowKeepsTheSelectionAndBothDrafts() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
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
        for (width, height, regular, split) in [
            (466, 678, false, false), (951, 669, true, true), (669, 951, true, true),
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
