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

    func testLauncherFitsSmallAndMediumHomes() throws {
        for (index, parameters) in [
            (138, 138, false, true), (300, 138, true, true), (126, 126, false, false), (295, 132, true, false),
        ].enumerated() {
            let (width, height, wide, fullColor) = parameters
            let view = ShortcutPanel(wide: wide, fullColor: fullColor)
                .environment(\.locale, Locale(identifier: "tr"))
                .environment(\.dynamicTypeSize, index < 2 ? .large : .accessibility4)
                .environment(\.colorScheme, .dark)
            let host = UIHostingController(rootView: view)
            let size = CGSize(width: width, height: height)
            let ideal = host.sizeThatFits(in: size)
            XCTAssertGreaterThan(ideal.height, 80)
            XCTAssertLessThanOrEqual(ideal.height, size.height + 0.5)
            XCTAssertLessThanOrEqual(ideal.width, size.width + 0.5)
            let card = view.frame(width: size.width, height: size.height)
                .padding(14).background(ShortcutPanel.backdrop).clipShape(.rect(cornerRadius: 25))
            let renderer = ImageRenderer(content: card)
            renderer.scale = 3
            let image = try XCTUnwrap(renderer.uiImage)
            let attachment = XCTAttachment(image: image)
            attachment.name = "Launcher-\(index)"
            attachment.lifetime = .keepAlways
            add(attachment)
        }
    }

    func testActivityFamilyFitsSmallSurfaces() throws {
        let live = FleetActivity.ContentState(working: 4, waiting: 1, finished: 12, online: 1)
        let large = FleetActivity.ContentState(working: 231, waiting: 40, finished: 820, online: 0)
        let done = FleetActivity.ContentState(working: 0, waiting: 0, finished: 13, online: 1)
        for (index, example) in [
            (130, 54, live, false), (164, 64, live, true), (208, 82, large, false), (130, 54, done, true),
        ].enumerated() {
            let (width, height, state, stale) = example
            let size = CGSize(width: width, height: height)
            let view = SmallActivity(state: state, stale: stale)
                .environment(\.dynamicTypeSize, index == 0 ? .large : .accessibility5)
                .environment(\.colorScheme, .dark)
                .background(.black)
            let host = UIHostingController(rootView: view)
            let ideal = host.sizeThatFits(in: size)
            XCTAssertGreaterThan(ideal.height, 10)
            XCTAssertLessThanOrEqual(ideal.height, size.height)
            XCTAssertLessThanOrEqual(ideal.width, size.width)
            let renderer = ImageRenderer(content: view.frame(width: size.width, height: size.height).background(.black))
            renderer.scale = 3
            let picture = try XCTUnwrap(renderer.uiImage)
            let attachment = XCTAttachment(image: picture)
            attachment.name = "Activity-\(index)"
            attachment.lifetime = .keepAlways
            add(attachment)
        }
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
    func testCommandPaletteResponder() async throws {
        let scene = try XCTUnwrap(UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }.first)
        let previous = scene.keyWindow
        let window = UIWindow(windowScene: scene)
        let fleet = Fleet()
        fleet.started = true
        fleet.locked = false
        let host = fleet.add(Profile(name: "Development", endpoint: .init(host: "test.invalid", user: "tester")))
        host.state = .online
        fleet.show(host)
        fleet.panel = .commands
        let controller = UIHostingController(rootView: NavigationStack { Commands().environment(fleet) })
        window.rootViewController = controller
        window.makeKeyAndVisible()
        defer {
            window.isHidden = true
            window.rootViewController = nil
            previous?.makeKeyAndVisible()
        }
        func editor(in view: UIView) -> CommandField.Field? {
            if let field = view as? CommandField.Field { return field }
            for child in view.subviews {
                if let found = editor(in: child) { return found }
            }
            return nil
        }
        try await Task.sleep(for: .milliseconds(260))
        let field = try XCTUnwrap(editor(in: controller.view))
        XCTAssertTrue(field.becomeFirstResponder())
        func press(_ input: String, _ modifiers: UIKeyModifierFlags = []) async throws {
            let command = try XCTUnwrap(field.keyCommands?.first { $0.input == input && $0.modifierFlags == modifiers })
            XCTAssertTrue(command.wantsPriorityOverSystemBehavior)
            let action = try XCTUnwrap(command.action)
            XCTAssertTrue(UIApplication.shared.sendAction(action, to: nil, from: command, for: nil))
            try await Task.sleep(for: .milliseconds(85))
        }
        try await press(UIKeyCommand.inputDownArrow)
        try await press("\t")
        try await press("\t", .shift)
        try await press(UIKeyCommand.inputUpArrow)
        try await press(UIKeyCommand.inputPageDown)
        try await press(UIKeyCommand.inputPageUp)
        try await press(UIKeyCommand.inputDownArrow)
        try await press("\t")
        XCTAssertFalse(field.textFieldShouldReturn(field))
        guard case .forwards(let id) = fleet.panel else { return XCTFail("Expected port forwarding") }
        XCTAssertEqual(host.id, id)
        fleet.panel = .commands
        try await Task.sleep(for: .milliseconds(85))
        try await press(UIKeyCommand.inputEscape)
        XCTAssertNil(fleet.panel)
        fleet.panel = .commands
        try await Task.sleep(for: .milliseconds(85))
        try await press("p", [.shift, .command])
        XCTAssertNil(fleet.panel)

        // A fast keyboard can deliver the edit and Return before the
        // next SwiftUI render. Never run the earlier highlighted command.
        fleet.panel = .commands
        try await Task.sleep(for: .milliseconds(85))
        field.text = "debug version report"
        field.sendActions(for: .editingChanged)
        XCTAssertFalse(field.textFieldShouldReturn(field))
        guard case .diagnostics = fleet.panel else { return XCTFail("Expected the newly typed command") }
        fleet.panel = .commands
        try await Task.sleep(for: .milliseconds(85))
        field.text = "missing-command-951"
        field.sendActions(for: .editingChanged)
        XCTAssertFalse(field.textFieldShouldReturn(field))
        guard case .commands = fleet.panel else { return XCTFail("Empty results changed panels") }

        field.text = ""
        field.sendActions(for: .editingChanged)
        field.onMove?(1)
        field.onMove?(1)
        XCTAssertFalse(field.textFieldShouldReturn(field))
        guard case .forwards(let next) = fleet.panel else { return XCTFail("Lost rapid navigation") }
        XCTAssertEqual(host.id, next)

        fleet.panel = .commands
        try await Task.sleep(for: .milliseconds(85))
        field.text = "debug version report"
        // Simulate the final edit still being inside UIKit on hardware Return.
        try await press("\r")
        guard case .diagnostics = fleet.panel else { return XCTFail("Lost final edit") }
    }

    /// Exercise the same model through compact / expanded / compact geometry
    /// changes even on a runner that cannot switch a physical screen.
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
        func focus(_ palette: Bool) -> [WorkspaceKey] {
            fleet.workspaceKeys(forPalette: palette).filter {
                $0.flags == [.command, .alternate]
                    && [UIKeyCommand.inputLeftArrow, UIKeyCommand.inputRightArrow].contains($0.input)
            }
        }
        // A hardware keyboard may be using its previously registered commands
        // until the next responder rebuild. Both directions must already exist.
        let commands = focus(false)
        let right = try XCTUnwrap(commands.first { $0.input == UIKeyCommand.inputRightArrow })
        let left = try XCTUnwrap(commands.first { $0.input == UIKeyCommand.inputLeftArrow })
        XCTAssertEqual(focus(true).map(\.input), [UIKeyCommand.inputRightArrow])
        right.action()
        XCTAssertEqual(host.selected, 2)
        XCTAssertTrue(host.selectedTerminal?.keyboard == true)
        XCTAssertEqual(focus(true).map(\.input), [UIKeyCommand.inputLeftArrow])
        left.action()
        XCTAssertEqual(host.selected, 1)
        XCTAssertTrue(host.selectedTerminal?.keyboard == true)
        fleet.locked = true
        XCTAssertTrue(focus(false).isEmpty)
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
