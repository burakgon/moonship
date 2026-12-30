import XCTest

/// Just put on a simulator, or on one that has just started, the app takes a few
/// seconds over its first launch, and XCTest waits four for it: it is launched
/// again then, and only the third time that it does not come counts.
@MainActor
final class PatientApplication: XCUIApplication {
    /// Whose failures these are: an expected one ends a flow that stops at its first, and it would count as passed.
    weak var flow: XCTestCase?

    override func launch() {
        guard let flow else { return super.launch() }
        let (stops, slow) = (!flow.continueAfterFailure, XCTExpectedFailure.Options())
        slow.isStrict = false
        for _ in 0..<2 {
            flow.continueAfterFailure = true
            XCTExpectFailure("The simulator took too long over the app's launch.", options: slow) { super.launch() }
            flow.continueAfterFailure = !stops
            if wait(for: .runningForeground, timeout: 10) { return }
        }
        super.launch()
    }
}

/// XCTest looks for what is waited for after a whole second, also where it stands there already, and once a second from
/// then on: a third of the time of every flow went to that. These look at once, and ten times a second.
extension XCUIElement {
    @nonobjc func waitForExistence(timeout: TimeInterval) -> Bool { comes(within: timeout) { exists } }
    @nonobjc func waitForNonExistence(timeout: TimeInterval) -> Bool { comes(within: timeout) { !exists } }
    func wait<Value: Equatable>(
        for what: KeyPath<XCUIElement, Value>, toEqual value: Value, timeout: TimeInterval
    ) -> Bool { comes(within: timeout) { exists && self[keyPath: what] == value } }

    private func comes(within seconds: TimeInterval, _ met: () -> Bool) -> Bool {
        let end = Date() + seconds
        while !met() {
            guard Date() < end else { return false }
            RunLoop.current.run(until: Date() + 0.1)
        }
        return true
    }
}

/// Only run by Scripts/ui.sh against the isolated server. A missing test
/// card fails before any input can be sent to the computer.
@MainActor
final class Flows: XCTestCase {
    private let app = PatientApplication()

    /// Held upright: what ran before may have left the device on its side.
    override func setUp() async throws {
        app.flow = self
        XCUIDevice.shared.orientation = .portrait
        // The computer's card, also for an app that is installed anew as a run begins and has lost its own copy.
        app.launchEnvironment["MS_TEST_CARD"] = ProcessInfo.processInfo.environment["MS_TEST_CARD"]
    }

    /// Opens the app on the fixture computer, in the test shell's
    /// workspace (`list`: on the list of workspaces instead). On a wide screen the
    /// list is there, unless it is to be `kept` as it was left.
    private func start(
        turkish: Bool = false, large: Bool = false, list: Bool = false, drafts: Bool = false, kept: Bool = false,
        arguments: [String] = []
    ) throws {
        continueAfterFailure = false
        app.launchArguments =
            [
                "-MoonshipTestHost", "-AppleLanguages", turkish ? "(tr)" : "(en)", "-AppleLocale",
                turkish ? "tr_TR" : "en_US",
            ] + arguments
        if list { app.launchArguments.append("-MoonshipTestList") }
        if drafts { app.launchArguments.append("-MoonshipTestDrafts") }
        if !kept { app.launchArguments += ["-list-away", "NO"] }
        // Midnight, Daylight or OLED, as the app keeps it.
        if let theme = ProcessInfo.processInfo.environment["MS_TEST_THEME"] {
            let kept = Data("{\"theme\":\"\(theme)\"}".utf8).map { String(format: "%02x", $0) }.joined()
            app.launchArguments += ["-preferences", "<\(kept)>"]
        }
        if large {
            app.launchArguments += [
                "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraLarge.rawValue,
            ]
        }
        // The tabs' strip, in the bar or in a Duo cover's first row (0.33).
        let tabs = element("workspace-tabs")
        launch(for: list ? app.buttons["new-workspace"].firstMatch : tabs)
        if list {
            XCTAssertTrue(app.buttons["new-workspace"].waitForExistence(timeout: 12), app.debugDescription)
            return
        }
        XCTAssertTrue(tabs.waitForExistence(timeout: 12), app.debugDescription)
        // The real Keeper preserves focus across app restarts. Make every
        // flow independent by selecting the test shell before typing.
        openShellWorkspace()
        // Words of an earlier launch may stand where the keys are.
        if drafts { return }
        // The keys come once the terminal takes them.
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Launches the app that knows a computer, until `first` is in sight. Installed anew while something of it stands on the lock
    /// screen, it is started by the system as well, without what a test tells it: then it knows none, and is launched once more.
    private func launch(for first: XCUIElement) {
        app.launch()
        let stranger = element("welcome-pair")
        for _ in 0..<60 where !first.exists && !stranger.exists { RunLoop.current.run(until: Date() + 0.2) }
        if !first.exists && stranger.exists { app.launch() }
    }

    /// One of More's rows on its first page, wherever More was left: on a
    /// narrow screen it is gone back to its list for it.
    private func openMore(_ row: String) {
        homeTab("more")
        let found = app.buttons[row].firstMatch
        for _ in 0..<6 where !(found.waitForExistence(timeout: 2) && found.isHittable) {
            let back = app.buttons["BackButton"].firstMatch
            guard back.exists && back.isHittable else { break }
            back.tap()
        }
        button(row).tap()
    }

    private func openComputers() { openMore("more-computers") }

    /// A computer's own page, from Computers.
    private func openComputer(_ name: String = "Studio") {
        openComputers()
        button("computer-" + name).tap()
        XCTAssertTrue(element("computer-page").waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Compose… is in the menu of the "+" beside the keys; the field opens in their place.
    private func openCompose(turkish: Bool = false) {
        button("key-bar-add").tap()
        menuButton(turkish ? "Yaz…" : "Compose…").tap()
    }

    /// Into the test shell's workspace, at the test shell, wherever the app is.
    private func openShellWorkspace() {
        let shell = app.buttons["workspace-tab-1"].firstMatch
        if !shell.waitForExistence(timeout: 2) {
            // An earlier flow may have left another workspace in front.
            showList()
            let rows = app.descendants(matching: .any)
                .matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-row-'"))
            for index in 0..<rows.count {
                let row = rows.element(boundBy: index)
                guard row.isHittable else { continue }
                row.tap()
                // Where a project has no conversation and nothing was in front,
                // its page opens, and the shell stands there.
                let open = app.buttons["new-workspace-open-1"].firstMatch
                if !shell.waitForExistence(timeout: 3), open.exists { open.tap() }
                if shell.waitForExistence(timeout: 3) { break }
                showList()
            }
        }
        let tabs = app.descendants(matching: .any)["workspace-tabs"].firstMatch
        // By its place: a tab past the edge, asked whether it can be pressed, fails the flow. The strip
        // reaches up under the title, where a swipe goes back to the list: the finger goes along the tabs.
        for _ in 0..<3 where shell.exists && tabs.exists && shell.frame.midX < tabs.frame.minX {
            let (corner, y) = (app.coordinate(withNormalizedOffset: .zero), shell.frame.midY)
            corner.withOffset(CGVector(dx: tabs.frame.minX + 40, dy: y)).press(
                forDuration: 0.05, thenDragTo: corner.withOffset(CGVector(dx: tabs.frame.maxX - 40, dy: y)))
        }
        if shell.exists && !shell.isSelected { shell.tap() }
    }

    /// The key bar's settings, from Settings in More.
    private func editKeyBar() {
        openMore("list-settings")
        visibleButton("settings-key-bar").tap()
        XCTAssertTrue(app.navigationBars["Key Bar"].waitForExistence(timeout: 5), app.debugDescription)
    }

    /// One kind of key, from the key bar's page.
    private func keyGroup(_ group: String) {
        let row = visibleButton("bar-group-" + group)
        XCTAssertFalse(row.label.isEmpty, group)
        row.tap()
        XCTAssertTrue(element("key-group-page").waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Puts the keys back in their first order, from the key bar's page.
    private func resetKeys() {
        visibleButton("bar-reset").tap()
        let reset = questionButton("bar-reset-now", "Reset Keys")
        XCTAssertTrue(reset.waitForExistence(timeout: 4), app.debugDescription)
        reset.tap()
        XCTAssertTrue(app.buttons["bar-reset"].firstMatch.wait(for: \.isEnabled, toEqual: false, timeout: 4))
    }

    /// The keys in their first order, whatever a run before left of them,
    /// and the head of their page in sight.
    private func startKeysAnew() {
        let reset = app.buttons["bar-reset"].firstMatch
        for _ in 0..<6 where !reset.exists { presentedContent().swipeUp() }
        if reset.isEnabled { resetKeys() }
        for _ in 0..<6 where !element("bar-sample").exists { presentedContent().swipeDown() }
    }

    /// The project's files, from the session's "…".
    private func openFiles() {
        sessionMenu().tap()
        menuButton("Files").tap()
    }

    /// Closes the file in front: it is the tab that Close Tab closes.
    private func closeFile() {
        sessionMenu().tap()
        menuButton("Close Tab").tap()
    }

    /// The session's "…" (0.33): the system's own menu at the bar's end, in a
    /// Duo's column or at the top of an iPhone. It takes no identifier of
    /// ours: the one beside New Tab.
    private func sessionMenu() -> XCUIElement {
        let more = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["BottomOverflowBarButtonItem", "TopOverflowBarButtonItem"]))
        _ = more.firstMatch.waitForExistence(timeout: 4)
        let plus = app.buttons["workspace-new-tab"].firstMatch
        let shown = more.allElementsBoundByIndex.filter(\.isHittable)
        guard plus.exists else { return shown.first ?? more.firstMatch }
        func gap(_ item: XCUIElement) -> CGFloat {
            hypot(item.frame.midX - plus.frame.midX, item.frame.midY - plus.frame.midY)
        }
        return shown.min { gap($0) < gap($1) } ?? more.firstMatch
    }

    /// An item of the menu that is open, by its words: iOS 27 gives a menu's
    /// button no identifier of ours, and the same words may stand behind it.
    private func menuButton(_ words: String) -> XCUIElement {
        let named = NSPredicate(format: "label == %@ OR label BEGINSWITH %@", words, words + ",")
        let item = app.cells.buttons.matching(named).firstMatch
        if item.waitForExistence(timeout: 4) { return item }
        // At the largest text a long menu has only the rows that show.
        if app.cells.buttons.firstMatch.exists {
            presentedContent().swipeUp()
            if item.waitForExistence(timeout: 2) { return item }
        }
        return button(words)
    }

    /// New Tab's menu (0.33), and one of its items.
    private func newTab(_ words: String) {
        button("workspace-new-tab").tap()
        menuButton(words).tap()
    }

    /// New Tab's "Open with Options…": who works in the tab, on which model
    /// and in which form.
    private func options(_ account: String? = nil) {
        newTab("Open with Options…")
        XCTAssertTrue(element("new-tab-start").waitForExistence(timeout: 5), app.debugDescription)
        if let account { choose("new-tab-agent", account) }
    }

    /// Chooses in one of the menus of a page.
    private func choose(_ menu: String, _ item: String) {
        button(menu).tap()
        menuButton(item).tap()
    }

    /// Opens the tab as the options say, and waits until the sheet is away.
    private func openWithOptions() {
        button("new-tab-start").tap()
        XCTAssertTrue(element("new-tab-start").waitForNonExistence(timeout: 15), app.debugDescription)
    }

    /// Into a project from the list: to the conversation that was written in
    /// last, or without one to the Terminal that was in front last.
    private func openFolder(_ project: String) {
        button("workspace-row-" + project).tap()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 8), app.debugDescription)
    }

    /// The page of new work in a project, from its menu in the list, with the
    /// keyboard that comes with it put away.
    private func openPage(of project: String) {
        button("workspace-row-" + project).press(forDuration: 1.2)
        let turkish = ProcessInfo.processInfo.environment["MS_TEST_TURKISH"] == "1"
        menuButton(turkish ? "Yeni İş…" : "New Work…").tap()
        XCTAssertTrue(element("new-workspace-task").waitForExistence(timeout: 8), app.debugDescription)
        if app.keyboards.firstMatch.waitForExistence(timeout: 4) { keyboardDown() }
    }

    /// The page of new work from the list, ready for words.
    @discardableResult private func newWork() -> XCUIElement {
        button("new-workspace").tap()
        let field = element("new-workspace-task")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        return field
    }

    /// Who does new work: a row of the menu over its field.
    private func chooseWorkspaceAgent(_ words: String) {
        choicesInSight()
        choose("new-workspace-agent", words)
    }

    /// Where it goes and who does it. On a low screen what is said of the agent or of a start that failed takes their
    /// room while the keyboard is up, and they are back once it is down.
    private func choicesInSight() {
        if !element("new-workspace-agent").waitForExistence(timeout: 2) { keyboardDown() }
        XCTAssertTrue(element("new-workspace-agent").waitForExistence(timeout: 5), app.debugDescription)
    }

    /// As a chat or in its Terminal, side by side beside the agent.
    private func workspaceForm(_ words: String) -> XCUIElement {
        element("new-workspace-form").buttons[words].firstMatch
    }

    /// Where it goes: "folder" or "branch".
    private func workspacePlace(_ kind: String) -> XCUIElement { app.buttons["new-workspace-" + kind].firstMatch }

    /// New Branch is chosen; a press on it once it is asks from which one.
    private func onANewBranch() {
        let branch = workspacePlace("branch")
        if !branch.isSelected { branch.tap() }
        XCTAssertTrue(branch.isSelected && !workspacePlace("folder").isSelected, app.debugDescription)
    }

    /// Its model or effort, one menu further.
    private func chooseWorkspace(_ menu: String, _ item: String) {
        choose("new-workspace-agent", menu)
        menuButton(item).tap()
    }

    /// Sends new work: its field is free at once, and the page goes over
    /// into the session once that is there.
    private func startWork(_ words: String, in field: XCUIElement, picture: String? = nil) {
        if !app.keyboards.firstMatch.waitForExistence(timeout: 2) { field.tap() }
        field.typeText(words)
        if let picture { capture(picture, fold: false) }
        button("start-workspace").tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 3), app.debugDescription)
    }

    /// A system question's button, by its identifier or by its words.
    private func questionButton(_ id: String, _ words: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "identifier == %@ OR label == %@", id, words)).firstMatch
    }

    /// A system question put away: its Cancel, or a tap beside it where it
    /// stands as a pop-over, which has none.
    private func cancelQuestion(_ id: String) {
        let cancel = questionButton(id, "Cancel")
        if cancel.exists && cancel.isHittable {
            cancel.tap()
            return
        }
        let beside = app.otherElements["PopoverDismissRegion"].firstMatch
        if beside.exists {
            beside.tap()
        } else {
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.15, dy: 0.33)).tap()
        }
    }

    /// The closing notice's own "Close Now", under a long press of it (0.33).
    private func closeNow() {
        let notice = app.staticTexts.matching(NSPredicate(format: "label ENDSWITH %@", "is closing")).firstMatch
        XCTAssertTrue(notice.waitForExistence(timeout: 4), app.debugDescription)
        notice.press(forDuration: 1)
        let now = questionButton("close-now", "Close Now")
        // On a slow simulator its time may run out first, which closes it too.
        guard now.waitForExistence(timeout: 4) else { return XCTAssertFalse(notice.exists, app.debugDescription) }
        let place = now.frame
        app.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: place.midX, dy: place.midY)).tap()
    }

    /// A tab other than the fixture's three appears in the strip.
    private func waitForNewTab(timeout: TimeInterval) -> Bool {
        waitForTab(besides: ["workspace-tab-1", "workspace-tab-2", "workspace-tab-3"], timeout: timeout)
    }

    private func waitForTab(besides known: [String], timeout: TimeInterval) -> Bool {
        app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND NOT (identifier IN %@)", known)
        ).firstMatch.waitForExistence(timeout: timeout)
    }

    /// A tab of the strip. A Duo's cover has none while the keyboard is up,
    /// which a tap on the Terminal puts away.
    private func tapTab(_ name: String) {
        let strip = app.scrollViews["workspace-tabs"].firstMatch
        if !strip.exists && !app.buttons[name].firstMatch.waitForExistence(timeout: 1) {
            app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'"))
                .firstMatch.tap()
        }
        // Past the strip's edge a tab is not there to press: the finger goes
        // along the tabs, to their beginning and then to their end. Never from
        // the strip's own edge, where a pull goes back to the list.
        let tab = app.buttons[name].firstMatch
        for ends in [[0.35, 0.95], [0.35, 0.95], [0.9, 0.3], [0.9, 0.3], [0.9, 0.3]]
        where strip.exists && !(tab.exists && strip.frame.insetBy(dx: -4, dy: -40).contains(tab.frame)) {
            strip.coordinate(withNormalizedOffset: .init(dx: ends[0], dy: 0.5)).press(
                forDuration: 0.05, thenDragTo: strip.coordinate(withNormalizedOffset: .init(dx: ends[1], dy: 0.5)))
        }
        button(name).tap()
    }

    /// The tabs of the strip, also one an earlier flow left open.
    private func openTabs() -> [String] {
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'"))
            .allElementsBoundByIndex.map(\.identifier)
    }

    /// Whether the list of workspaces is in sight, alone or beside a page.
    private func listStandsHere() -> Bool {
        let new = app.buttons["new-workspace"].firstMatch
        return new.exists && new.isHittable
    }

    /// Turns the list, also where it stands beside the work: in the middle
    /// of a wide screen it is the work that would be turned. On a Duo's
    /// cover the button stands beside the list, in the side column.
    private func turnList(up: Bool) {
        let window = app.windows.firstMatch
        let x = min(0.4, app.buttons["new-workspace"].firstMatch.frame.midX / max(1, window.frame.width))
        let ends = up ? (0.8, 0.3) : (0.3, 0.8)
        window.coordinate(withNormalizedOffset: CGVector(dx: x, dy: ends.0)).press(
            forDuration: 0.02, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: x, dy: ends.1)),
            withVelocity: .fast, thenHoldForDuration: 0)
    }

    /// Back to the list of workspaces from a workspace: the system's back,
    /// in the navigation bar or a Duo's side column (0.32).
    private func showList() {
        let back = app.buttons["BackButton"].firstMatch
        if back.exists && back.isHittable { back.tap() }
        if !app.buttons["new-workspace"].waitForExistence(timeout: 3) {
            // Back as a thumb goes: from the screen's left edge.
            let window = app.windows.firstMatch
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.01, dy: 0.5))
                .press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.85, dy: 0.5)))
        }
        XCTAssertTrue(app.buttons["new-workspace"].waitForExistence(timeout: 5), app.debugDescription)
    }

    private func button(_ name: String) -> XCUIElement {
        let element = app.buttons[name].firstMatch
        XCTAssertTrue(element.waitForExistence(timeout: 4), app.debugDescription)
        if !element.isHittable {
            return app.buttons.matching(identifier: name).allElementsBoundByIndex.first { $0.isHittable } ?? element
        }
        return element
    }

    // A sheet may live entirely on one side of a hinge. Start the swipe
    // inside the frontmost scrollable surface instead of the screen center.
    private func presentedContent() -> XCUIElement {
        for containers in [app.collectionViews, app.scrollViews] {
            if let list = containers.allElementsBoundByIndex.last(where: {
                $0.frame.height > 120 && $0.isHittable
            }) {
                return list
            }
        }
        // On an open Duo none of them says that it can be touched. The window
        // is swiped there: a swipe of the app goes to the folded screen.
        return app.windows.firstMatch
    }

    // A dedicated Duo simulator can change displays at selected checkpoints.
    // For a fixed posture, attach the active display chosen by the driver.
    // app.screenshot() can return the inactive cover as a black image.
    private func exercisePostures(_ name: String, fold: Bool) -> (folded: Bool, image: Data?) {
        let environment = ProcessInfo.processInfo.environment
        let fixed = environment["MS_POSTURE_FIXED"] == "1"
        guard fold || fixed, let request = environment["MS_POSTURE_REQUEST"], request.hasPrefix("moonship-"),
            !request.contains("/"), let steps = environment["MS_POSTURE_STEPS"],
            steps == "*" || steps.components(separatedBy: "|").contains(name)
        else { return (false, nil) }
        let directory = FileManager.default.temporaryDirectory
        let token = UUID().uuidString
        let marker = directory.appendingPathComponent(token)
        do {
            try Data("\(token)|\(name)".utf8).write(
                to: directory.appendingPathComponent(request), options: .atomic)
            let limit = ContinuousClock.now + .seconds(85)
            while !FileManager.default.fileExists(atPath: marker.path) && ContinuousClock.now < limit {
                Thread.sleep(forTimeInterval: 0.1)
            }
            try FileManager.default.removeItem(at: marker)
            XCTAssertTrue(app.wait(for: .runningForeground, timeout: 5))
            guard fixed else { return (true, nil) }
            let file = marker.appendingPathExtension("png")
            defer { try? FileManager.default.removeItem(at: file) }
            return (false, try Data(contentsOf: file))
        } catch {
            XCTFail("Duo simulator checkpoint failed at \(name) with \(error)")
            return (false, nil)
        }
    }

    @discardableResult
    private func capture(_ name: String, fold: Bool = true, fullDisplay: Bool = false) -> Bool {
        let result = exercisePostures(name, fold: fold)
        let attachment =
            result.image.map { XCTAttachment(data: $0, uniformTypeIdentifier: "public.png") }
            ?? XCTAttachment(screenshot: fullDisplay ? XCUIScreen.main.screenshot() : app.screenshot())
        attachment.name = name
        attachment.lifetime = .keepAlways
        add(attachment)
        return result.folded
    }

    private func waitForValue(_ value: String, of element: XCUIElement) {
        let ready = expectation(for: NSPredicate(format: "value == %@", value), evaluatedWith: element)
        wait(for: [ready], timeout: 5)
    }

    // Simulator attaches a virtual keyboard on demand. After a modal changes
    // the responder chain, iOS can deliver a synthetic chord before it has
    // registered the new commands. Connect with a modifier alone, then
    // send the actual shortcut exactly once, as on a connected keyboard.
    private func connectSimulatedKeyboard() {
        app.typeKey(.command, modifierFlags: [])
    }

    func testDismissingKeyboardWhileReadingRestoresTerminalHeight() throws {
        try start()
        let grid = try newTestTerminal()
        func lines() -> [String] {
            (grid.value as? String ?? "").components(separatedBy: "\n")
        }
        let toggle = button("keyboard")
        let row = toggle.frame.midY
        let initial = lines().count
        XCTAssertGreaterThan(initial, 12)
        toggle.tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("seq 10001 10300\n")
        let end = NSPredicate(format: "value CONTAINS %@", "10300")
        wait(for: [expectation(for: end, evaluatedWith: grid)], timeout: 5)
        // Keep the software keyboard on screen throughout the drag.
        // A simulated hardware shortcut can change its visibility.
        let start = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.22))
        let finish = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
        start.press(forDuration: 0.05, thenDragTo: finish, withVelocity: .slow, thenHoldForDuration: 0.22)
        let position = app.sliders["history-position"].firstMatch
        XCTAssertTrue(position.waitForExistence(timeout: 5))
        // Somewhere in the middle: on a cover the slider is short, and a hundred lines are a few points.
        position.adjust(toNormalizedSliderPosition: 0.5)
        let middle = NSPredicate(format: "value MATCHES %@", "(?s).*10(0[4-9]|1[0-9]|2[0-3])[0-9].*")
        wait(for: [expectation(for: middle, evaluatedWith: grid)], timeout: 5)
        let short = lines()
        XCTAssertLessThan(short.count, initial)
        capture("Keyboard open in history")
        toggle.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
        XCTAssertTrue(position.isHittable)
        XCTAssertEqual(position.frame.midY, row, accuracy: 2)
        let restored = NSPredicate { _, _ in lines().count >= initial }
        wait(for: [expectation(for: restored, evaluatedWith: grid)], timeout: 4)
        capture("Keyboard dismissed in history")
        XCTAssertEqual(lines().first, short.first)
        button("history-live").tap()
        wait(for: [expectation(for: end, evaluatedWith: grid)], timeout: 5)
        // The keys are back where they were.
        XCTAssertTrue(toggle.waitForExistence(timeout: 4))
        XCTAssertEqual(toggle.frame.midY, row, accuracy: 2)
        endTestTerminal(grid)
    }

    /// The keyboard takes lines from the Terminal and gives every one of them back, however it goes:
    /// by its key, after a message's field has had it, and as the person opens another tab from the list.
    func testTheTerminalHasItsLinesBackHoweverTheKeyboardGoes() throws {
        try start()
        let keyboard = app.keyboards.firstMatch
        let grid = element("terminal-canvas-1")
        func lines(_ canvas: XCUIElement) -> Int {
            (canvas.value as? String ?? "").components(separatedBy: "\n").count
        }
        let (height, rows) = (grid.frame.height, lines(grid))
        XCTAssertGreaterThan(rows, 12)
        func up() {
            button("keyboard").tap()
            XCTAssertTrue(keyboard.waitForExistence(timeout: 4), app.debugDescription)
            let fewer = NSPredicate { _, _ in lines(grid) < rows }
            wait(for: [expectation(for: fewer, evaluatedWith: grid)], timeout: 4)
        }
        func whole(_ canvas: XCUIElement) {
            XCTAssertTrue(keyboard.waitForNonExistence(timeout: 4), app.debugDescription)
            XCTAssertTrue(canvas.waitForExistence(timeout: 5), app.debugDescription)
            let back = NSPredicate { _, _ in lines(canvas) == rows && abs(canvas.frame.height - height) <= 2 }
            wait(for: [expectation(for: back, evaluatedWith: canvas)], timeout: 5)
        }
        up()
        capture("Terminal keyboard")
        button("keyboard").tap()
        whole(grid)
        up()
        openCompose()
        XCTAssertTrue(app.textViews["compose-message"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        button("compose-close").tap()
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 4), app.debugDescription)
        button("keyboard").tap()
        whole(grid)
        up()
        showList()
        button("agent-row-2").tap()
        whole(element("terminal-canvas-2"))
        capture("Terminal height after switching")
    }

    private func checkReleaseSummary(_ items: [String]) {
        for phrase in items {
            let text = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", phrase)).firstMatch
            for _ in 0..<4 where !text.exists { presentedContent().swipeUp(velocity: .slow) }
            XCTAssertTrue(text.waitForExistence(timeout: 3), phrase)
        }
    }

    /// Settings names the version, with a dot until its page was read.
    func testInstalledReleaseInSettings() throws {
        try start()
        openMore("list-settings")
        let notes = visibleButton("settings-whats-new")
        XCTAssertEqual(notes.label, "What’s New")
        // The app and the test bundle share the project's marketing
        // version and build. Check both in Settings and on the page.
        let info = try XCTUnwrap(Bundle(for: Flows.self).infoDictionary)
        let version = try XCTUnwrap(info["CFBundleShortVersionString"] as? String)
        let build = try XCTUnwrap(info["CFBundleVersion"] as? String)
        let title = "Moonship \(version) (\(build))"
        XCTAssertTrue(try XCTUnwrap(notes.value as? String).contains(title))
        capture("Settings, what is new", fold: false, fullDisplay: true)
        notes.tap()
        XCTAssertTrue(app.navigationBars["What’s New"].waitForExistence(timeout: 4))
        let installed = element("installed-release")
        XCTAssertTrue(installed.waitForExistence(timeout: 4))
        XCTAssertTrue(installed.label.contains(version) && installed.isHittable, installed.label)
        checkReleaseSummary(["one Changes page for both", "stays where you leave it", "a name and a colour"])
        XCTAssertTrue(visibleButton("preview-release-notes").isHittable)
        capture("What is new", fold: false, fullDisplay: true)
        button("BackButton").tap()
        XCTAssertEqual(visibleButton("settings-whats-new").value as? String, title)
    }

    /// Settings over the welcome, where no computer is needed: a sheet with
    /// one way out on its first page.
    private func offlineSettings(turkish: Bool = true, extra: [String] = []) -> XCUIElement {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", turkish ? "(tr)" : "(en)",
            "-AppleLocale", turkish ? "tr_TR" : "en_US",
        ]
        app.launchArguments += extra
        app.launch()
        button("welcome-settings").tap()
        XCTAssertTrue(element("settings-page").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button(turkish ? "Kapat" : "Close").isHittable)
        XCTAssertFalse(app.buttons["BackButton"].firstMatch.isHittable)
        let notes = visibleButton("settings-whats-new")
        XCTAssertEqual(notes.label, turkish ? "Yenilikler" : "What’s New")
        return notes
    }

    func testReleaseNotesOnRequest() throws { try releaseNotes(turkish: true) }

    func testReleaseNotesAtLargeType() throws { try releaseNotes(turkish: false, large: true) }

    /// What the last release says of itself is read when it is asked for:
    /// here a release the app is given, never GitHub's.
    private func releaseNotes(turkish: Bool, large: Bool = false) throws {
        let asked = ProcessInfo.processInfo.environment["MS_TEST_RELEASE_PREVIEW"] ?? ""
        let version = asked.isEmpty ? "0.40.0" : asked
        var extra = ["-MoonshipTestRelease", version]
        if large {
            extra += ["-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityLarge.rawValue]
        }
        offlineSettings(turkish: turkish, extra: extra).tap()
        XCTAssertTrue(element("installed-release").waitForExistence(timeout: 4))
        visibleButton("preview-release-notes").tap()
        let release = element("published-release")
        XCTAssertTrue(release.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertEqual(release.label, version)
        XCTAssertTrue(release.isHittable)
        let info = try XCTUnwrap(Bundle(for: Flows.self).infoDictionary)
        let installed = try XCTUnwrap(info["CFBundleShortVersionString"] as? String)
        let current = element("preview-installed-version")
        XCTAssertTrue(current.exists, app.debugDescription)
        XCTAssertTrue((current.label + String(describing: current.value)).contains(installed), current.debugDescription)
        let language = turkish ? "TR" : "EN"
        capture("Release notes \(language)", fold: false, fullDisplay: true)
        presentedContent().swipeUp(velocity: .slow)
        capture("Release notes, further \(language)", fold: false, fullDisplay: true)
        button("BackButton").tap()
        XCTAssertTrue(visibleButton("preview-release-notes").isHittable)
    }

    /// Notes that do not come are said, and asked for again.
    func testReleaseNotesThatDoNotCome() throws {
        offlineSettings(turkish: false, extra: ["-MoonshipTestRelease", "none"]).tap()
        visibleButton("preview-release-notes").tap()
        let again = button("release-notes-again")
        XCTAssertTrue(again.isHittable)
        capture("Release notes, not come", fold: false, fullDisplay: true)
        again.tap()
        XCTAssertTrue(button("release-notes-again").isHittable)
        XCTAssertFalse(element("published-release").exists)
    }

    func testGitHubLinkAtLargeType() throws {
        let notes = offlineSettings(extra: [
            "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraLarge.rawValue,
        ])
        capture("Settings large TR", fold: false, fullDisplay: true)
        notes.tap()
        XCTAssertTrue(app.navigationBars["Yenilikler"].waitForExistence(timeout: 4))
        capture("Installed large TR", fold: false, fullDisplay: true)
        // It stands under all that is new, and that is many screens of this type.
        let link = element("github-release-notes")
        for _ in 0..<40 where !link.exists || !link.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(link.isHittable, app.debugDescription)
        // At the page's end the whole of it is in sight, over the edge of the screen.
        presentedContent().swipeUp()
        XCTAssertTrue(link.isHittable, app.debugDescription)
        XCTAssertLessThan(link.frame.maxY, app.windows.firstMatch.frame.maxY, app.debugDescription)
        XCTAssertTrue(link.label.contains("GitHub’da Aç"), link.label)
        XCTAssertGreaterThanOrEqual(link.frame.height, 44)
        // Leave external navigation up to the reader.
        capture("GitHub large TR", fold: false, fullDisplay: true)
    }

    func testReadReleaseSurvivesRelaunch() throws {
        let previous = offlineSettings(extra: ["-release-notes-read", "Moonship 0.15.8 (94)"])
        let unread = try XCTUnwrap(previous.value as? String)
        XCTAssertTrue(unread.hasPrefix("Okunmamış · "))
        capture("Unread release TR", fold: false, fullDisplay: true)
        previous.tap()
        XCTAssertTrue(element("installed-release").waitForExistence(timeout: 4))
        app.terminate()
        let read = offlineSettings(extra: [
            "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.extraSmall.rawValue,
        ])
        XCTAssertEqual(read.value as? String, String(unread.dropFirst("Okunmamış · ".count)))
        capture("Read release TR", fold: false, fullDisplay: true)
    }

    /// The system ends an app that is not in front. What was being written for
    /// the Terminal is in its field again, and gone for good once it is sent.
    func testDraftAfterColdStart() throws {
        let text = "echo cold-start-review"
        let message = app.textViews["compose-message"].firstMatch
        func again() throws {
            // Written a moment after the last key.
            Thread.sleep(forTimeInterval: 1)
            app.terminate()
            try start(drafts: true)
        }
        try start(drafts: true)
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 5), app.debugDescription)
        openCompose()
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        message.typeText(text)
        try again()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        waitForValue(text, of: message)
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        capture("Words of an earlier launch")
        // Left in the closed field, they are told of where it opens.
        button("compose-close").tap()
        try again()
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(message.waitForExistence(timeout: 1))
        button("key-bar-add").tap()
        // A row of a menu with a second line has no name of its own.
        let compose = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Compose…'")).firstMatch
        XCTAssertTrue(compose.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(compose.label.contains(text), compose.label)
        capture("Words in the closed field", fold: false)
        compose.tap()
        waitForValue(text, of: message)
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertFalse(try XCTUnwrap(grid.value as? String).contains("cold-start-review"))
        button("send-command").tap()
        let sent = expectation(for: NSPredicate(format: "value CONTAINS 'cold-start-review'"), evaluatedWith: grid)
        wait(for: [sent], timeout: 6)
        try again()
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 8), app.debugDescription)
        button("key-bar-add").tap()
        XCTAssertTrue(compose.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(compose.label.contains("cold-start-review"), compose.label)
        XCTAssertFalse(message.exists)
    }

    /// The connection dies while the field's words are on their way: they are in it again, with the one line
    /// that says they may have arrived. Nothing sends them a second time but a person.
    func testWordsSentAsTheConnectionDiesAreInTheirFieldAgain() throws {
        let text = "echo sent-$((40+2))"
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let message = app.textViews["compose-message"].firstMatch
        func ran() -> Int { (grid.value as? String ?? "").components(separatedBy: "sent-42").count - 1 }
        button("keyboard").tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 6), app.debugDescription)
        // What the fixture's own sshd serves this phone with stands still from a second that both know, and
        // then ends: a process for each connection, and one of that for the person.
        let still = Int(Date.now.timeIntervalSince1970) + 25
        app.typeText("l=$(pgrep -P $(cat ~/pid)); l=\"$l $(pgrep -P $(echo $l | tr ' ' ,))\"\n")
        app.typeText("hold() { perl -MTime::HiRes=sleep,time -e 'sleep(\(still) - time)'; kill -STOP $l; }\n")
        app.typeText("(hold; sleep 9; kill -KILL $l) & clear\n")
        openCompose()
        XCTAssertTrue(message.waitForExistence(timeout: 5), app.debugDescription)
        message.typeText(text)
        let first = button("send-command")
        XCTAssertLessThan(Date.now.timeIntervalSince1970, Double(still))
        Thread.sleep(until: Date(timeIntervalSince1970: Double(still) + 0.2))
        first.tap()
        XCTAssertTrue(message.waitForNonExistence(timeout: 3), app.debugDescription)
        XCTAssertTrue(message.waitForExistence(timeout: 25), app.debugDescription)
        waitForValue(text, of: message)
        XCTAssertEqual(element("input-status").label, "Input may have arrived. Check the Terminal.")
        capture("Words that may have arrived", fold: false)
        let on = app.buttons["resume-typing"].firstMatch
        XCTAssertTrue(on.waitForExistence(timeout: 40), app.debugDescription)
        capture("Words that may have arrived, connected again", fold: false)
        Thread.sleep(forTimeInterval: 2)
        XCTAssertEqual(ran(), 0)
        XCTAssertEqual(message.value as? String, text)
        on.tap()
        let send = button("send-command")
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: true, timeout: 5), app.debugDescription)
        send.tap()
        XCTAssertTrue(message.waitForNonExistence(timeout: 5), app.debugDescription)
        let once = expectation(for: NSPredicate { _, _ in ran() == 1 }, evaluatedWith: grid)
        wait(for: [once], timeout: 8)
        Thread.sleep(forTimeInterval: 2)
        XCTAssertEqual(ran(), 1)
        XCTAssertFalse(message.exists)
    }

    func testKeyBarRetainsSelection() throws {
        try start()
        editKeyBar()
        startKeysAnew()
        keyGroup("common")
        let escape = button("bar-add-key-1")
        XCTAssertTrue(escape.wait(for: \.isSelected, toEqual: true, timeout: 3))
        capture("Essentials", fold: false)
        escape.tap()
        XCTAssertTrue(escape.wait(for: \.isSelected, toEqual: false, timeout: 3))
        homeTab("agents")
        openShellWorkspace()
        XCTAssertTrue(button("strip-key-3").isHittable)
        XCTAssertFalse(app.buttons["strip-key-1"].exists)
        app.terminate()
        try start()
        XCTAssertTrue(button("strip-key-3").isHittable)
        XCTAssertFalse(app.buttons["strip-key-1"].exists)
        editKeyBar()
        capture("Key Bar", fold: false)
        resetKeys()
        homeTab("agents")
        openShellWorkspace()
        XCTAssertTrue(button("strip-key-1").isHittable)
    }

    // Tests on the shared host outlive a simulator app relaunch. Keep
    // scrollback bursts and close operations out of the three fixture panes.
    private func newTestTerminal() throws -> XCUIElement {
        let was = openTabs()
        connectSimulatedKeyboard()
        app.typeKey("t", modifierFlags: .command)
        // A Duo's simulator loses some of the keys that are typed for it: the
        // app never hears of them. New Tab's menu does the same.
        if !waitForTab(besides: was, timeout: 5) { newTab("Terminal") }
        return try waitForTestTerminal(timeout: 6)
    }

    private func waitForTestTerminal(timeout: TimeInterval) throws -> XCUIElement {
        let other = app.descendants(matching: .any).matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'terminal-canvas-' AND NOT (identifier IN %@)",
                ["terminal-canvas-1", "terminal-canvas-2", "terminal-canvas-3"])
        ).firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: timeout), app.debugDescription)
        let key = other.identifier
        let number = try XCTUnwrap(UInt32(key.replacingOccurrences(of: "terminal-canvas-", with: "")))
        XCTAssertGreaterThan(number, 3)
        return app.descendants(matching: .any)[key].firstMatch
    }

    /// Whether closing a tab was answered within five seconds: with the
    /// question of a program that runs, as a shell still starting is one,
    /// which gets its yes here, or with the row that takes it back. It looks
    /// no longer than it must: that row stays for eight seconds.
    private func closingAnswered() -> Bool {
        let confirm = questionButton("confirm-close", "Close Tab")
        let undo = app.buttons["undo-close"].firstMatch
        let deadline = Date().addingTimeInterval(5)
        while Date() < deadline {
            if undo.exists { return true }
            if confirm.exists {
                confirm.tap()
                return true
            }
            RunLoop.current.run(until: Date() + 0.1)
        }
        return false
    }

    private func endTestTerminal(_ grid: XCUIElement, immediately: Bool = false) {
        XCTAssertTrue(grid.exists)
        connectSimulatedKeyboard()
        app.typeKey("w", modifierFlags: .command)
        // The key can be lost by the simulator, as New Tab's.
        if !closingAnswered() {
            sessionMenu().tap()
            menuButton("Close Tab").tap()
            _ = closingAnswered()
        }
        // Xcode can finish waiting for the last animation after the
        // undo window has expired. Cleanup needs the terminal gone.
        // The close tests also exercise the explicit immediate action.
        if immediately { closeNow() }
        XCTAssertTrue(grid.waitForNonExistence(timeout: immediately ? 6 : 15))
        XCTAssertTrue(element("workspace-tabs").exists)
    }

    func testJumpBetweenShellPrompts() throws {
        try start()
        let grid = try newTestTerminal()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText("for i in 1 2 3; do printf '\\033]133;A\\007step-%s\\n' $i; seq 1 125; done; echo reached-$i\n")
        func check(_ text: String) {
            let value = NSPredicate(format: "value CONTAINS %@", text)
            wait(for: [expectation(for: value, evaluatedWith: grid)], timeout: 6)
        }
        check("reached-3")
        button("keyboard").tap()
        // A finger goes into the history, and its row from prompt to prompt.
        // An iPhone's simulator gives the app no key with ⌘ and an arrow.
        let point = grid.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.3))
        point.press(
            forDuration: 0.04, thenDragTo: point.withOffset(.init(dx: 0, dy: 120)), withVelocity: .slow,
            thenHoldForDuration: 0.22)
        button("history-previous-prompt").tap()
        check("step-3")
        button("history-previous-prompt").tap()
        check("step-2")
        capture("Shell prompts")
        let device = XCUIDevice.shared
        let orientation = device.orientation
        defer {
            device.orientation =
                [.landscapeLeft, .landscapeRight, .portraitUpsideDown].contains(orientation) ? orientation : .portrait
        }
        device.orientation = .landscapeRight
        check("step-2")
        XCTAssertTrue(button("history-previous-prompt").isHittable)
        captureDisplay("Landscape history")
        device.orientation = .portrait
        check("step-2")
        button("history-previous-prompt").tap()
        check("step-1")
        button("history-next-prompt").tap()
        check("step-2")
        button("history-next-prompt").tap()
        check("step-3")
        button("history-next-prompt").tap()
        check("reached-3")
        XCTAssertTrue(app.sliders["history-position"].firstMatch.waitForNonExistence(timeout: 4))
        endTestTerminal(grid)
    }

    func testSeekInHistory() throws {
        try start()
        let grid = try newTestTerminal()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText("seq 1 401\n")
        button("keyboard").tap()
        let tail = NSPredicate(format: "value CONTAINS %@", "401")
        wait(for: [expectation(for: tail, evaluatedWith: grid)], timeout: 5)
        let liveFrame = grid.frame
        connectSimulatedKeyboard()
        let slider = app.sliders["history-position"].firstMatch
        // An iPhone's simulator keeps ⌘↑ to itself, and a Duo's loses the
        // first keys: a page back does as well, once it arrives. One that has
        // run for hours delivers none at all until it is started anew.
        for flags: XCUIElement.KeyModifierFlags in [.command, [.command, .shift], [.command, .shift], [.command, .shift]]
        where !slider.exists {
            app.typeKey(.upArrow, modifierFlags: flags)
            _ = slider.waitForExistence(timeout: 3)
        }
        XCTAssertTrue(slider.exists, app.debugDescription)
        XCTAssertEqual(liveFrame, grid.frame)
        XCTAssertGreaterThanOrEqual(slider.frame.minY, grid.frame.maxY - 1)
        let original = try XCTUnwrap(grid.value as? String)
        slider.adjust(toNormalizedSliderPosition: 0.55)
        wait(for: [expectation(for: NSPredicate(format: "value != %@", original), evaluatedWith: grid)], timeout: 5)
        XCTAssertFalse((grid.value as? String ?? "").contains("401"))
        capture("History position")
        let middle = try XCTUnwrap(grid.value as? String)
        app.typeKey(.upArrow, modifierFlags: [.command, .shift])
        wait(for: [expectation(for: NSPredicate(format: "value != %@", middle), evaluatedWith: grid)], timeout: 5)
        button("history-live").tap()
        XCTAssertTrue(slider.waitForNonExistence(timeout: 4))
        wait(for: [expectation(for: tail, evaluatedWith: grid)], timeout: 5)
        endTestTerminal(grid)
    }

    private func startSlowOpen() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_DELAY_OPEN"] == "1" else {
            throw XCTSkip("Run with an isolated SSH fixture delaying the open reply.")
        }
        try start()
    }

    func testSlowNewTerminalCannotSendEarlyInputToTheOldShell() throws {
        try startSlowOpen()
        let old = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [])
        let typed = NSPredicate(format: "value CONTAINS '❯ p'")
        wait(for: [expectation(for: typed, evaluatedWith: old)], timeout: 4)
        app.typeKey("t", modifierFlags: .command)
        for key in ["x", "y", "z"] { app.typeKey(key, modifierFlags: []) }
        capture("Waiting for the new terminal")
        let pending = try XCTUnwrap(old.value as? String)
        XCTAssertTrue(app.staticTexts["input-status"].firstMatch.exists)
        let new = try waitForTestTerminal(timeout: 12)
        XCTAssertTrue(new.isSelected)
        XCTAssertFalse(try XCTUnwrap(new.value as? String).contains("xyz"))
        tapTab("workspace-tab-1")
        wait(for: [expectation(for: typed, evaluatedWith: old)], timeout: 4)
        capture("Original terminal after opening")
        XCTAssertFalse(pending.contains("px"), pending)
        XCTAssertFalse(try XCTUnwrap(old.value as? String).contains("px"))
        XCTAssertTrue(button("resume-typing").isEnabled)
    }

    func testSlowOpenHonorsAnExplicitKeyboardReselection() throws {
        try startSlowOpen()
        let old = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        func openKeyboard() {
            button("keyboard").tap()
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
            connectSimulatedKeyboard()
        }
        // Verify both shortcuts before measuring the delayed open. On
        // iPad, moving the software keyboard between two visible panes
        // can make XCTest wait a minute for an animation notification.
        let pad = UIDevice.current.userInterfaceIdiom == .pad
        if pad { connectSimulatedKeyboard() } else { openKeyboard() }
        app.typeKey("2", modifierFlags: .command)
        XCTAssertTrue(button("workspace-tab-2").wait(for: \.isSelected, toEqual: true, timeout: 4))
        app.typeKey("1", modifierFlags: .command)
        XCTAssertTrue(button("workspace-tab-1").wait(for: \.isSelected, toEqual: true, timeout: 4))
        if pad { openKeyboard() }
        app.typeKey("t", modifierFlags: .command)
        let opening = app.descendants(matching: .any)["terminal-opening"].firstMatch
        if !opening.waitForExistence(timeout: 3), waitForNewTab(timeout: 1) {
            // XCTest itself can wait a minute for the end of the keyboard's
            // animation: the delayed open is over by then.
            throw XCTSkip("The tab had come before the flow could look.")
        }
        XCTAssertTrue(opening.exists)
        app.typeKey("1", modifierFlags: .command)
        capture("Reselecting tab one without typing")
        // The tab is still on its way, and typing no longer waits for it.
        app.typeKey("q", modifierFlags: [])
        let typed = expectation(for: NSPredicate(format: "value CONTAINS '❯ q'"), evaluatedWith: old)
        wait(for: [typed], timeout: 4)
        XCTAssertTrue(opening.exists)
        capture("Typing after reselecting tab one")
        // The late reply adds its tab and leaves the one chosen in front.
        XCTAssertTrue(waitForNewTab(timeout: 12), app.debugDescription)
        XCTAssertTrue(opening.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("workspace-tab-1").isSelected)
        XCTAssertFalse(app.staticTexts["input-status"].exists)
        capture("Original tab after the late reply")
    }

    func testSiblingTabReturnsToTheSameHistoryRow() throws {
        try start()
        let grid = try newTestTerminal()
        let id = grid.identifier.replacingOccurrences(of: "terminal-canvas-", with: "")
        let tab = button("workspace-tab-" + id)
        let slider = app.sliders["history-position"].firstMatch
        func numbers() -> [Int] {
            (grid.value as? String ?? "").split(separator: "\n").compactMap { Int($0) }
        }
        for streaming in [false, true] {
            button("keyboard").tap()
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
            app.typeText(
                streaming ? "seq 301 350; for i in $(seq 351 600); do echo $i; sleep 0.2; done\n" : "seq 1 300\n")
            button("keyboard").tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
            let ready = NSPredicate { _, _ in (numbers().last ?? 0) >= (streaming ? 351 : 300) }
            wait(for: [expectation(for: ready, evaluatedWith: grid)], timeout: 6)
            let tail = try XCTUnwrap(numbers().last)
            let point = grid.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.2))
            point.press(
                forDuration: 0.04, thenDragTo: point.withOffset(.init(dx: 0, dy: 150)), withVelocity: .slow,
                thenHoldForDuration: 0.22)
            XCTAssertTrue(slider.waitForExistence(timeout: 4))
            slider.adjust(toNormalizedSliderPosition: 0.3)
            let earlier = NSPredicate { _, _ in (40...150).contains(numbers().first ?? 0) }
            wait(for: [expectation(for: earlier, evaluatedWith: grid)], timeout: 5)
            let first = try XCTUnwrap(numbers().first)
            capture(streaming ? "Streaming before switch" : "History before switch")
            let review = button("workspace-tab-3")
            review.tap()
            XCTAssertTrue(review.wait(for: \.isSelected, toEqual: true, timeout: 5))
            XCTAssertFalse(grid.exists || slider.exists)
            capture(streaming ? "Sibling while streaming" : "Sibling while reading")
            // Its beginning: the middle can lie behind the strip's end.
            tab.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.5)).tap()
            XCTAssertTrue(tab.wait(for: \.isSelected, toEqual: true, timeout: 5))
            XCTAssertTrue(grid.waitForExistence(timeout: 5))
            let restored = NSPredicate { _, _ in slider.exists && numbers().first == first }
            let result = XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: restored, object: grid)], timeout: 5)
            capture(streaming ? "Streaming after return" : "History after return")
            XCTAssertEqual(result, .completed, "Expected row \(first), got \(numbers())")
            XCTAssertEqual(numbers().first, first)
            if streaming && ProcessInfo.processInfo.environment["MS_TEST_LONG_LIST"] == "1" {
                // Leave the first terminal off screen while six others
                // take its place. A wide split shows panes 1 and 2 together.
                let strip = app.scrollViews["workspace-tabs"].firstMatch
                var selected = tab
                for number in [3, 2, 6, 5, 4, 1] {
                    let next = app.buttons["workspace-tab-\(number)"].firstMatch
                    if number == 2, UIDevice.current.userInterfaceIdiom == .pad, !next.exists { continue }
                    // One whose middle lies at the strip's very edge is not reached there either.
                    if next.frame.midX < strip.frame.minX + 16 { selected.swipeRight() }
                    next.tap()
                    XCTAssertTrue(next.wait(for: \.isSelected, toEqual: true, timeout: 4))
                    selected = next
                }
                // How many tabs lie between depends on their names.
                for _ in 0..<4 where tab.frame.midX > strip.frame.maxX { strip.swipeLeft() }
                tab.tap()
                XCTAssertTrue(grid.waitForExistence(timeout: 5))
                let resume = XCTNSPredicateExpectation(predicate: restored, object: grid)
                let state = XCTWaiter.wait(for: [resume], timeout: 5)
                capture("History after seven terminals")
                XCTAssertEqual(state, .completed, "Expected row \(first), got \(numbers())")
            }
            button("history-live").tap()
            let live = NSPredicate { _, _ in (numbers().last ?? 0) >= tail + (streaming ? 1 : 0) }
            wait(for: [expectation(for: live, evaluatedWith: grid)], timeout: 5)
            capture(streaming ? "New live rows" : "Back at last row")
        }
        endTestTerminal(grid)
    }

    /// Where each line would run by itself, Insert waits for a program that
    /// takes several as one; Send, the blue one, runs them all.
    func testInsertWaitsWhereEveryLineWouldRunAtOnce() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        openCompose()
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        editor.tap()
        editor.typeText("echo early$((40+2))")
        XCTAssertTrue(button("insert-command").isEnabled)
        editor.typeText("\necho second")
        let draft = "echo early$((40+2))\necho second"
        XCTAssertEqual(editor.value as? String, draft)
        XCTAssertTrue(button("insert-command").wait(for: \.isEnabled, toEqual: false, timeout: 3))
        XCTAssertTrue(button("send-command").isEnabled)
        capture("Several lines wait to be read")
        let output = try XCTUnwrap(grid.value as? String)
        XCTAssertFalse(output.contains("early"), "The command reached the shell before it was sent. \(output)")
        // Closed, the field keeps the words for the next time.
        button("compose-close").tap()
        XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
        openCompose()
        waitForValue(draft, of: editor)
        XCTAssertFalse(try XCTUnwrap(grid.value as? String).contains("early"))
        button("send-command").tap()
        XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
        let ran = NSPredicate { _, _ in
            let output = grid.value as? String ?? ""
            return output.contains("early42") && output.contains("second")
        }
        wait(for: [expectation(for: ran, evaluatedWith: grid)], timeout: 5)
    }

    func testSendSeveralLinesInTurkishAtTheLargestText() throws {
        try start(turkish: true, large: true)
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        openCompose(turkish: true)
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        let draft = "echo first$((31+11))\necho second$((30+13))"
        editor.tap()
        editor.typeText(draft)
        let send = button("send-command")
        XCTAssertEqual(send.label, "Gönder")
        XCTAssertEqual(button("insert-command").label, "Satıra Koy")
        XCTAssertTrue(send.isHittable && button("compose-close").isHittable)
        capture("Yazılan iki satır", fold: false, fullDisplay: true)
        send.tap()
        let delivered = NSPredicate { _, _ in
            let output = grid.value as? String ?? ""
            return output.contains("first42") && output.contains("second43")
        }
        wait(for: [expectation(for: delivered, evaluatedWith: grid)], timeout: 5)
        capture("Çalışan iki satır", fold: false, fullDisplay: true)
        openCompose(turkish: true)
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        XCTAssertFalse(button("send-command").isEnabled)
        button("compose-close").tap()
    }

    func testSingleLineAndBracketedPasteReachTheShellWithoutExtraReturn() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let editor = app.textViews["compose-message"].firstMatch
        func compose(_ draft: String, send: Bool = false) {
            openCompose()
            XCTAssertTrue(editor.waitForExistence(timeout: 4))
            editor.tap()
            editor.typeText(draft)
            XCTAssertEqual(editor.value as? String, draft)
            let answer = button(send ? "send-command" : "insert-command")
            XCTAssertTrue(answer.wait(for: \.isEnabled, toEqual: true, timeout: 3), app.debugDescription)
            answer.tap()
            XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
            // The keyboard goes on for the terminal.
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        }
        func expect(_ text: String) {
            let match = NSPredicate { _, _ in
                (grid.value as? String ?? "").filter { !$0.isWhitespace }.contains(text)
            }
            wait(for: [expectation(for: match, evaluatedWith: grid)], timeout: 5)
        }
        compose("echo once$((4+7))")
        expect("echoonce$((4+7))")
        XCTAssertFalse((grid.value as? String ?? "").contains("once11"))
        app.typeText("\n")
        expect("once11")
        // Ask the test shell to advertise bracketed paste, then read the
        // two markers and seven payload bytes without the tty rewriting LF.
        // The answer ends its line, so the prompt that follows can't draw over it.
        compose(
            #"stty raw -echo; printf '\033[?2004hready%s' 42; dd bs=1 count=19 2>/dev/null | od -An -tx1 | tr -d ' \n'; printf '\033[?2004l\r\n'; stty sane"#,
            send: true)
        expect("ready42")
        compose("ONE\nTWO")
        expect("1b5b3230307e4f4e450a54574f1b5b3230317e")
        capture("Bracketed paste on the wire", fold: false, fullDisplay: true)
        button("keyboard").tap()
    }

    func testBackspaceAndDeleteEachEraseOneCharacter() throws {
        try start()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        connectSimulatedKeyboard()
        app.typeText(": #keepxyz")
        // typeKey(.delete) emits no input on some iOS simulators,
        // including in a normal text editor. Send the actual BS and DEL.
        app.typeText("\u{8}\u{7f}\u{8}")
        app.typeText("r\n")
        button("keyboard").tap()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let output = try XCTUnwrap(grid.value as? String).filter { !$0.isWhitespace }
        XCTAssertTrue(output.contains("#keepr"), output)
    }

    func testHoldingBackspaceDeletesMoreThanOneCharacterAndStopsOnRelease() throws {
        try holdBackspace(turkish: false)
    }

    func testHoldingBackspaceInTurkish() throws {
        try holdBackspace(turkish: true)
    }

    private func holdBackspace(turkish: Bool) throws {
        try start(turkish: turkish)
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        // The split keyboard on a Duo can publish a key for each display.
        // Only the key under a real touch on the active screen is useful.
        let keys = app.keyboards.keys.matching(identifier: "delete")
        func visibleDelete() throws -> XCUIElement {
            // iOS publishes the key before the keyboard has moved on screen.
            // Re-query after each transition, including a split keyboard change.
            let deadline = ContinuousClock.now + .seconds(5)
            var visible: XCUIElement?
            // A fresh Simulator can present the keyboard's QuickPath tutorial
            // instead of the keys. Never dismiss an unrelated system prompt.
            if app.staticTexts["Speed up your typing by sliding your finger across the letters to compose a word."]
                .firstMatch.exists
            {
                button("Continue").tap()
            }
            repeat {
                let bounds = app.windows.firstMatch.frame
                visible = keys.allElementsBoundByIndex.first(where: { candidate in
                    let rect = candidate.frame
                    return !rect.isEmpty && bounds.contains(CGPoint(x: rect.midX, y: rect.midY)) && candidate.isHittable
                })
                if visible != nil { break }
                RunLoop.current.run(until: Date(timeIntervalSinceNow: 0.1))
            } while ContinuousClock.now < deadline
            return try XCTUnwrap(
                visible,
                "Need a visible delete key. Keys \(keys.allElementsBoundByIndex.map(\.frame)). \(app.debugDescription)")
        }
        // A harmless shell comment keeps the fixture clean for the next
        // launch. A marker after release detects lingering repeats.
        app.typeText(": #q" + String(repeating: "z", count: 24))
        // typeText temporarily attaches a hardware keyboard. Wait for
        // the key to return on screen before sending an actual touch.
        let backspace = try visibleDelete()
        capture("Delete before hold")
        backspace.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).press(forDuration: 1.5)
        capture("Delete after hold")
        try finishDeleteHold()
    }

    /// A question of the computer's own Codex, asked through a model of ours that needs no account
    /// (MS_TEST_LOAD=offline-question): its choices are gone through with the arrows, a scroll moves
    /// none of them, and Return answers.
    func testOfflineInteractiveChoices() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_OFFLINE_CHOICES"] == "1" else {
            throw XCTSkip("Use the local interactive provider.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        func expect(_ text: String) {
            let found = expectation(for: NSPredicate(format: "value CONTAINS %@", text), evaluatedWith: grid)
            wait(for: [found], timeout: 9)
        }
        expect("Telefonda")
        capture("Open question")
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 4) && pad.isHittable)
        pad.tap()
        button("arrow-key-10").tap()
        capture("Choose the second option")
        let start = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.34))
        let end = start.withOffset(CGVector(dx: 0, dy: 36))
        start.press(forDuration: 0.06, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.24)
        expect("Bilgisayarda")
        capture("After a short scroll")
        button("arrow-key-9").tap()
        button("arrow-key-10").tap()
        button("arrow-key-2").tap()
        expect("1/1 answered")
        expect("Bilgisayarda")
        capture("Answer accepted")
    }

    func testFeedbackBarLeavesInlineAgentHistoryScrollable() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_FEEDBACK"] == "1" else {
            throw XCTSkip("Use the isolated feedback fixture.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let slider = app.sliders["history-position"].firstMatch
        let prompt = NSPredicate(format: "value CONTAINS %@", "Rate 1 2 3  Input 0")
        wait(for: [expectation(for: prompt, evaluatedWith: grid)], timeout: 5)
        func drag(_ distance: CGFloat) {
            let start = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: distance > 0 ? 0.25 : 0.75))
            let end = start.withOffset(CGVector(dx: 0, dy: distance))
            start.press(forDuration: 0.04, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.22)
        }
        captureDisplay("Inline feedback")
        drag(140)
        XCTAssertTrue(slider.waitForExistence(timeout: 4), grid.value as? String ?? "")
        let history = try XCTUnwrap(grid.value as? String)
        XCTAssertTrue(history.contains("History"))
        XCTAssertFalse(history.contains("Rate"))
        captureDisplay("History above feedback")
        drag(-200)
        XCTAssertTrue(slider.waitForNonExistence(timeout: 4))
        wait(for: [expectation(for: prompt, evaluatedWith: grid)], timeout: 5)
        captureDisplay("Feedback unchanged")
    }

    /// The display something is on. Each of a Duo's is one of its own, with points of its own.
    private func display(of element: XCUIElement) throws -> Int64 {
        let shown = try element.snapshot() as AnyObject
        guard shown.responds(to: NSSelectorFromString("displayID")),
            let on = shown.value(forKey: "displayID") as? NSNumber
        else { throw XCTSkip("This XCTest does not say which display it is.") }
        return on.int64Value
    }

    /// A finger's way over a display: where it turns or stops, and the seconds from its coming down to each. The
    /// display goes the way between them itself, and rushes over points that stand closer than its own steps.
    /// XCTest's own drags go one way at one speed. The events they are made of turn round as well.
    private func finger(
        _ way: [(point: CGPoint, at: TimeInterval)], on display: Int64, lift: TimeInterval
    ) throws {
        try hand([(way, lift)], on: display)
    }

    /// Fingers one after the other, all told to the display in one go. It leaves out the time between them: each
    /// comes down as the one before is lifted, sooner than one that is told on its own could.
    private func hand(
        _ fingers: [(way: [(point: CGPoint, at: TimeInterval)], lift: TimeInterval)], on display: Int64
    ) throws {
        typealias Begin = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Unmanaged<AnyObject>
        typealias Move = @convention(c) (AnyObject, Selector, CGPoint, Double) -> Void
        typealias Lift = @convention(c) (AnyObject, Selector, Double) -> Void
        typealias Name = @convention(c) (AnyObject, Selector, NSString, Int64, Int) -> Unmanaged<AnyObject>
        typealias Add = @convention(c) (AnyObject, Selector, AnyObject) -> Void
        typealias Done = @convention(block) (Bool, NSError?) -> Void
        typealias Send = @convention(c) (AnyObject, Selector, AnyObject, @escaping Done) -> Void
        func method<T>(_ name: String, of object: AnyObject, as type: T.Type) throws -> (T, Selector) {
            let selector = NSSelectorFromString(name)
            guard object.responds(to: selector) else { throw XCTSkip("This XCTest has no \(name).") }
            return (unsafeBitCast(class_getMethodImplementation(object_getClass(object), selector), to: type), selector)
        }
        func bare(_ name: String) throws -> AnyObject {
            guard let kind: AnyClass = NSClassFromString(name) else { throw XCTSkip("This XCTest has no \(name).") }
            return (kind as AnyObject).perform(NSSelectorFromString("alloc")).takeUnretainedValue()
        }
        let event = try bare("XCSynthesizedEventRecord")
        let name = try method("initWithName:displayID:interfaceOrientation:", of: event, as: Name.self)
        let record = name.0(event, name.1, "A finger", display, 1).takeUnretainedValue()
        for (way, lift) in fingers {
            let first = try XCTUnwrap(way.first)
            let touch = try bare("XCPointerEventPath")
            let begin = try method("initForTouchAtPoint:offset:", of: touch, as: Begin.self)
            let path = begin.0(touch, begin.1, first.point, first.at).takeUnretainedValue()
            let move = try method("moveToPoint:atOffset:", of: path, as: Move.self)
            for step in way.dropFirst() { move.0(path, move.1, step.point, step.at) }
            let up = try method("liftUpAtOffset:", of: path, as: Lift.self)
            up.0(path, up.1, lift)
            let add = try method("addPointerEventPath:", of: record, as: Add.self)
            add.0(record, add.1, path)
        }
        let sender = try XCTUnwrap(
            XCUIDevice.shared.perform(NSSelectorFromString("eventSynthesizer"))?.takeUnretainedValue())
        let lifted = expectation(description: "The finger was lifted")
        let send = try method("synthesizeEvent:completion:", of: sender, as: Send.self)
        send.0(sender, send.1, record) { _, error in
            if let error { print("Finger failed \(error)") }
            lifted.fulfill()
        }
        wait(for: [lifted], timeout: (fingers.map(\.lift).max() ?? 0) + 20)
    }

    /// With MS_TEST_HANDS, a file on this computer, fingers go over the text of the first Terminal as a person's do,
    /// and a film of the display shows what the text did. `hand NAME` begins a row of them: `touch AT Y [Y SECONDS]…
    /// REST`, in seconds from the hand's beginning and in points below the grid's top. One that comes within 0.3 s of
    /// the one before is told with it and follows at once, so that a finger catches the text while it glides.
    /// `wait SECONDS` stands behind a hand. MS_TEST_SHOWS is what the Terminal shows once its program is there. The
    /// times go into the log, with the text after each hand.
    func testHandsGoOverAText() throws {
        guard let path = ProcessInfo.processInfo.environment["MS_TEST_HANDS"] else {
            throw XCTSkip("Name a file with hands in MS_TEST_HANDS.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 30))
        if let shows = ProcessInfo.processInfo.environment["MS_TEST_SHOWS"] {
            let ready = expectation(for: NSPredicate(format: "value CONTAINS %@", shows), evaluatedWith: grid)
            wait(for: [ready], timeout: 60)
        }
        sleep(2)
        let on = try display(of: grid)
        let frame = grid.frame
        print("Finger frame \(frame.minX) \(frame.minY) \(frame.width) \(frame.height) of \(app.frame.width)")
        // Asked once: over a program that writes on, each question takes a while. Both ends of it, as down is
        // another way on a display that lies on its side.
        let ends = [0.0, 1].map { grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: $0)).screenPoint }
        func point(_ below: Double) -> CGPoint {
            let part = min(max(below, 4), frame.height - 4) / frame.height
            return CGPoint(
                x: ends[0].x + (ends[1].x - ends[0].x) * part, y: ends[0].y + (ends[1].y - ends[0].y) * part)
        }
        var (name, fingers) = ("", [(way: [(point: CGPoint, at: TimeInterval)], lift: TimeInterval)]())
        func go() throws {
            guard !fingers.isEmpty else { return }
            let from = Date()
            print("Finger begin \(name) \(from.timeIntervalSince1970)")
            while let first = fingers.first {
                // The next ones that come too soon to be waited for are told with it.
                let more = zip(fingers, fingers.dropFirst()).prefix { $1.way[0].at - $0.lift < 0.3 }.count
                usleep(UInt32(max(0, first.way[0].at + from.timeIntervalSinceNow) * 1_000_000))
                try hand(Array(fingers[...more]), on: on)
                fingers.removeSubrange(...more)
            }
            print("Finger lift \(name) \(Date().timeIntervalSince1970)")
        }
        func ended() {
            guard !name.isEmpty else { return }
            print("Finger end \(name) \(Date().timeIntervalSince1970)")
            let rows = (grid.value as? String ?? "").split(separator: "\n", omittingEmptySubsequences: false)
            for row in rows { print("Text \(name) \(row)") }
        }
        for line in try String(contentsOfFile: path, encoding: .utf8).split(separator: "\n") {
            let words = line.split(separator: " ")
            let numbers = words.dropFirst().compactMap { Double($0) }
            switch words.first {
            case "hand":
                try go()
                ended()
                name = String(words[1])
            case "touch":
                var (at, y) = (numbers[0], numbers[1])
                var way = [(point: point(y), at: at)]
                for leg in stride(from: 2, to: numbers.count - 2, by: 2) {
                    let (to, seconds) = (numbers[leg], numbers[leg + 1])
                    way.append((point(to), at + seconds))
                    (y, at) = (to, at + seconds)
                }
                fingers.append((way, at + (numbers.last ?? 0)))
            case "wait":
                try go()
                usleep(UInt32((numbers.first ?? 0) * 1_000_000))
            default: XCTFail("No such line: \(line)")
            }
        }
        try go()
        ended()
    }

    /// With MS_TEST_LOAD=transcript a program scrolls its text as a coding agent on the whole screen does, with
    /// MS_TEST_LOAD=claude it says which one it is, with MS_TEST_LOAD=history the same text went by in a shell. It
    /// is dragged slowly and quickly, flung, and turned round without a lift. The times of each go into the log: a
    /// film of the display is laid out by them.
    func testATextIsDraggedFlungAndTurnedRound() throws {
        let load = ProcessInfo.processInfo.environment["MS_TEST_LOAD"]
        guard let load, ["transcript", "claude", "history"].contains(load) else {
            throw XCTSkip("Use the transcript, the claude or the history fixture.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        // The last row of the text, whole on the narrowest screen.
        let ready = expectation(for: NSPredicate(format: "value CONTAINS %@", "Worked for"), evaluatedWith: grid)
        wait(for: [ready], timeout: 15)
        sleep(2)
        func text() -> String { grid.value as? String ?? "" }
        /// The answer that is read: the first number of a check in sight.
        func answer() throws -> Int {
            let found = try XCTUnwrap(text().firstMatch(of: /check (\d+)/), text())
            return try XCTUnwrap(Int(found.1))
        }
        func atItsEnd() -> Bool {
            load == "history"
                ? !app.sliders["history-position"].firstMatch.exists : !text().contains("Jump to bottom")
        }
        let on = try display(of: grid)
        let frame = grid.frame
        print("Finger frame \(frame.minX) \(frame.minY) \(frame.width) \(frame.height) of \(app.frame.width)")
        /// Each leg goes to a height of the grid (0 at its top, 1 at its foot) in so many seconds, without a lift.
        func drag(
            _ name: String, from: CGFloat, _ legs: [(to: CGFloat, seconds: TimeInterval)], hold: TimeInterval = 0
        ) throws {
            let ends = [from] + legs.map(\.to)
            let points = ends.map { grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: $0)).screenPoint }
            var (way, at) = ([(point: points[0], at: TimeInterval(0))], TimeInterval(0))
            for (leg, point) in zip(legs, points.dropFirst()) {
                at += leg.seconds
                way.append((point, at))
            }
            print("Finger begin \(name) \(Date().timeIntervalSince1970)")
            try finger(way, on: on, lift: at + hold)
            print("Finger lift \(name) \(Date().timeIntervalSince1970)")
            usleep(2_200_000)
            print("Finger end \(name) \(Date().timeIntervalSince1970)")
        }
        let last = try answer()
        XCTAssertTrue(atItsEnd())
        try drag("slow-up", from: 0.3, [(0.75, 3.2)], hold: 0.2)
        XCTAssertFalse(atItsEnd())
        try drag("quick-up", from: 0.3, [(0.75, 1)], hold: 0.2)
        try drag("fling-up", from: 0.3, [(0.75, 0.16)])
        try drag("fling-up-2", from: 0.3, [(0.75, 0.16)])
        for fling in 3...20 where try answer() == last { try drag("fling-up-\(fling)", from: 0.3, [(0.75, 0.16)]) }
        let read = try answer()
        XCTAssertLessThan(read, last)
        try drag("drag-down", from: 0.75, [(0.3, 1.6)], hold: 0.2)
        XCTAssertGreaterThanOrEqual(try answer(), read)
        try drag("turn", from: 0.35, [(0.7, 0.9), (0.35, 0.9), (0.7, 0.9)], hold: 0.2)
        XCTAssertFalse(atItsEnd())
        for fling in 1...30 where !atItsEnd() { try drag("fling-down-\(fling)", from: 0.75, [(0.3, 0.16)]) }
        XCTAssertTrue(atItsEnd(), text())
        XCTAssertEqual(try answer(), last)
        capture("At the end again")
    }

    /// What is marked in a Terminal goes on past what is in sight: over what went by in a shell
    /// (MS_TEST_LOAD=history), and over the text of a program that scrolls it by itself, as a coding agent on the
    /// whole screen does (MS_TEST_LOAD=transcript). All of it is copied, and as it is there.
    func testWordsAreMarkedBeyondTheScreen() throws {
        let load = ProcessInfo.processInfo.environment["MS_TEST_LOAD"]
        guard let load, ["transcript", "history"].contains(load) else {
            throw XCTSkip("Use the transcript or the history fixture.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let ready = expectation(for: NSPredicate(format: "value CONTAINS %@", "Worked for"), evaluatedWith: grid)
        wait(for: [ready], timeout: 15)
        sleep(2)
        let on = try display(of: grid)
        func at(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            grid.coordinate(withNormalizedOffset: CGVector(dx: x, dy: y)).screenPoint
        }
        let copy = app.buttons["selection-copy"].firstMatch
        /// What was marked, by what is pasted.
        func copied(_ what: String) -> String {
            capture(what, fold: false)
            copy.tap()
            XCTAssertTrue(copy.waitForNonExistence(timeout: 5), app.debugDescription)
            let live = app.buttons["history-live"].firstMatch
            if live.exists { live.tap() }
            openCompose()
            let message = app.textViews["compose-message"].firstMatch
            XCTAssertTrue(message.waitForExistence(timeout: 5), app.debugDescription)
            connectSimulatedKeyboard()
            app.typeKey("v", modifierFlags: .command)
            sleep(1)
            let words = message.value as? String ?? ""
            app.typeKey("a", modifierFlags: .command)
            message.typeText(XCUIKeyboardKey.delete.rawValue)
            button("compose-close").tap()
            sleep(1)
            return words
        }
        /// The answers differ by their numbers alone: a row that is lost or comes twice makes one unlike the next.
        func isWhole(_ words: String, _ least: Int) {
            let parts = words.components(separatedBy: "❯ What ended check ").dropFirst()
            XCTAssertGreaterThan(parts.count, least, words)
            let numbers = parts.compactMap { Int($0.prefix { $0.isNumber }) }
            XCTAssertEqual(numbers, Array((numbers.first ?? 0)..<(numbers.first ?? 0) + numbers.count))
            let same = zip(numbers, parts.dropLast()).filter { (2...7).contains($0.0) }
                .map { $0.1.replacing(/[0-9]+/, with: "0") }
            XCTAssertLessThanOrEqual(Set(same).count, 1, words)
        }
        // Up over the edge, and on for as long as the finger stays there.
        try finger([(at(0.3, 0.5), 0), (at(0.3, 0.5), 0.7), (at(0.3, 0.01), 1.2)], on: on, lift: 7)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        isWhole(copied("Up past the edge"), 1)
        // From further up by its last handle down over the other edge, to the end of the text. Beside the
        // words it is one blank that is marked, with a handle over it and one under it.
        for _ in 0..<4 where load == "history" {
            try finger([(at(0.5, 0.3), 0), (at(0.5, 0.75), 0.16)], on: on, lift: 0.16)
            sleep(2)
        }
        try finger([(at(0.97, 0.4), 0)], on: on, lift: 0.8)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        capture("One place of the Terminal", fold: false)
        let under = 14 / grid.frame.height
        try finger([(at(0.97, 0.4 + under), 0), (at(0.97, 0.4 + under), 0.2), (at(0.97, 0.99), 0.8)], on: on, lift: 14)
        let rest = copied("Down past the edge")
        isWhole(rest, 1)
        XCTAssertTrue(rest.contains("Worked for 10s"), rest)
        // It goes along with the text that a finger scrolls, and a tap in that lets it go.
        try finger([(at(0.3, 0.5), 0)], on: on, lift: 0.8)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        try finger([(at(0.6, 0.3), 0), (at(0.6, 0.45), 0.5)], on: on, lift: 0.8)
        sleep(1)
        capture("Scrolled with a word marked", fold: false)
        XCTAssertTrue(copy.exists, app.debugDescription)
        try finger([(at(0.6, 0.3), 0)], on: on, lift: 0.05)
        XCTAssertTrue(copy.waitForNonExistence(timeout: 5), app.debugDescription)
    }

    func testWheelAndArrowsAtAnInteractiveQuestion() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_QUESTION"] == "1" else {
            throw XCTSkip("Use the isolated question fixture.")
        }
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        func expect(_ text: String) {
            let found = expectation(for: NSPredicate(format: "value CONTAINS %@", text), evaluatedWith: grid)
            wait(for: [found], timeout: 5)
        }
        func drag(_ distance: CGFloat) {
            let start = grid.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4))
            let end = start.withOffset(CGVector(dx: 0, dy: distance))
            start.press(forDuration: 0.03, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.16)
        }
        expect("A0 W0 K0")
        // The direction key is always in sight, with the keyboard down too.
        // Its edges are one step each.
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 4) && pad.isHittable, app.debugDescription)
        capture("The direction key")
        pad.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.9)).tap()
        expect("A1 W0 K0")
        expect("> Computer")
        pad.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.1)).tap()
        expect("A2 W0 K0")
        expect("> Phone")
        // Its middle opens keys of full size, with return beside them.
        pad.tap()
        button("arrow-key-8").tap()
        expect("A3 W0 K0")
        button("arrow-key-7").tap()
        expect("A4 W0 K0")
        XCTAssertTrue(button("arrow-key-2").isHittable)
        capture("The direction key, opened")
        // Pressed again, it gives the keys their place back.
        pad.tap()
        let enter = button("strip-key-2")
        let bar = app.scrollViews.containing(.button, identifier: "strip-key-1").firstMatch
        for _ in 0..<4 where !enter.isHittable { bar.swipeLeft() }
        enter.tap()
        expect("A4 W0 K1")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        // The wheel moves the choice, as on the desktop.
        drag(44)
        let changed = NSPredicate(format: "value MATCHES %@", "(?s).*A4 W[1-9][0-9]* K1.*")
        wait(for: [expectation(for: changed, evaluatedWith: grid)], timeout: 5)
        expect("> Phone")
        capture("Scroll with a question open")
        let after = try XCTUnwrap(grid.value as? String)
        RunLoop.current.run(until: Date().addingTimeInterval(0.48))
        XCTAssertEqual(grid.value as? String, after)
        XCTAssertTrue(button("keyboard").isHittable)
        XCTAssertFalse(app.buttons["refresh-terminal-screen"].exists)
        // Held to one side it moves, and goes on moving until it is let go.
        let held = pad.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        held.press(
            forDuration: 0.05, thenDragTo: held.withOffset(CGVector(dx: 0, dy: 34)), withVelocity: .default,
            thenHoldForDuration: 0.9)
        let moved = NSPredicate(format: "value MATCHES %@", "(?s).*A([7-9]|[1-9][0-9]+) W.*")
        wait(for: [expectation(for: moved, evaluatedWith: grid)], timeout: 5)
        capture("Moved with the direction key")
        // An edge that is held goes on as well.
        func steps() -> Int {
            let text = grid.value as? String ?? ""
            return text.firstMatch(of: /A(\d+) W/).flatMap { Int($0.1) } ?? 0
        }
        let before = steps()
        pad.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.86)).press(forDuration: 1.1)
        let more = NSPredicate { _, _ in steps() >= before + 4 }
        wait(for: [expectation(for: more, evaluatedWith: grid)], timeout: 5)
        // Let go of, it stays where it is.
        RunLoop.current.run(until: Date().addingTimeInterval(0.4))
        let rested = steps()
        RunLoop.current.run(until: Date().addingTimeInterval(0.5))
        XCTAssertEqual(steps(), rested)
    }

    func testHoldingBackspaceOnKeyBar() throws {
        try start()
        editKeyBar()
        keyGroup("navigation")
        let item = visibleButton("bar-add-key-4")
        if item.isSelected { item.tap() }
        item.tap()
        XCTAssertTrue(item.wait(for: \.isSelected, toEqual: true, timeout: 4))
        homeTab("agents")
        openShellWorkspace()
        let key = button("strip-key-4")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText(": #q" + String(repeating: "z", count: 24))
        // A key added in Settings is at the end of the bar: scroll to it, near
        // it a little at a time, or it goes on under the "+".
        let bar = app.scrollViews.containing(.button, identifier: "strip-key-3").firstMatch
        func inSight() -> Bool { bar.frame.insetBy(dx: -1, dy: -1).contains(key.frame) }
        for _ in 0..<24 where !inSight() {
            let away = key.frame.midX - bar.frame.midX
            if abs(away) > bar.frame.width * 1.5 {
                if away > 0 { bar.swipeLeft() } else { bar.swipeRight() }
                continue
            }
            let from = bar.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5))
            from.press(
                forDuration: 0.02, thenDragTo: from.withOffset(.init(dx: away > 0 ? -70 : 70, dy: 0)),
                withVelocity: .slow, thenHoldForDuration: 0.1)
        }
        XCTAssertTrue(inSight(), app.debugDescription)
        capture("Backspace on key bar")
        key.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5)).press(forDuration: 1.5)
        capture("Key bar after hold")
        try finishDeleteHold()
        editKeyBar()
        resetKeys()
        homeTab("agents")
        openShellWorkspace()
        XCTAssertFalse(app.buttons["strip-key-4"].exists)
        XCTAssertTrue(button("strip-key-1").isHittable, app.debugDescription)
    }

    private func finishDeleteHold() throws {
        app.typeText("r\n")
        button("keyboard").tap()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        let output = try XCTUnwrap(grid.value as? String).filter { !$0.isWhitespace }
        let range = try XCTUnwrap(output.range(of: "#q", options: .backwards), output)
        let tail = output[range.upperBound...]
        let remaining = tail.prefix { $0 == "z" }.count
        XCTAssertTrue(tail.dropFirst(remaining).hasPrefix("r"), output)
        XCTAssertLessThan(remaining, 23, output)
    }

    func testKeyboardAndCompose() throws {
        try start()
        capture("Live terminal")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
        // With a hardware keyboard attached iOS keeps the software keyboard
        // in the accessibility hierarchy below the visible window.
        let p = app.keys["p"].firstMatch
        // Asking XCTest for isHittable on an offscreen key can itself
        // fail the test. Check its geometry before choosing the input path.
        let frame = p.exists ? p.frame : .zero
        let visible = !frame.isEmpty && app.frame.contains(frame)
        capture("Keyboard")
        if visible {
            for key in ["p", "w", "d"] { app.keys[key].tap() }
            // The keyboard's own; the keys over it have a Return too.
            app.keyboards.buttons["Return"].tap()
        } else {
            app.typeText("pwd\n")
        }
        app.typeText("echo duo-direct-48\n")
        button("keyboard").tap()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 4), app.debugDescription)
        let output = try XCTUnwrap(grid.value as? String).filter { !$0.isWhitespace }
        XCTAssertTrue(output.contains("Projects"), output)
        XCTAssertTrue(output.contains("echoduo-direct-48duo-direct-48"), output)
        openCompose()
        let editor = app.textViews["compose-message"]
        XCTAssertTrue(editor.waitForExistence(timeout: 4), app.debugDescription)
        let insert = button("insert-command")
        let send = button("send-command")
        XCTAssertFalse(insert.isEnabled || send.isEnabled)
        capture("Empty draft", fold: false)
        editor.tap()
        editor.typeText("echo duo-compose-17")
        XCTAssertTrue(insert.isEnabled && send.isEnabled)
        XCTAssertTrue(insert.isHittable && send.isHittable)
        XCTAssertGreaterThanOrEqual(insert.frame.height, 44)
        XCTAssertGreaterThanOrEqual(send.frame.height, 44)
        capture("Ready draft", fold: false)
        send.tap()
        XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
        // The keyboard stays up, for the terminal again.
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(button("keyboard").isHittable)
        let ran = NSPredicate { _, _ in
            (grid.value as? String ?? "").filter { !$0.isWhitespace }.contains("echoduo-compose-17duo-compose-17")
        }
        wait(for: [expectation(for: ran, evaluatedWith: grid)], timeout: 5)
    }

    /// The field's words belong to their terminal: another tab, the keyboard
    /// put away, the app left for a while or the field closed loses none.
    func testComposedWordsWaitWithTheirTerminal() throws {
        try start()
        openCompose()
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        editor.tap()
        let draft = "echo waits-here"
        editor.typeText(draft)
        tapTab("workspace-tab-3")
        XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
        tapTab("workspace-tab-1")
        waitForValue(draft, of: editor)
        capture("Words back with their terminal", fold: false)
        backgroundAndReturn()
        waitForValue(draft, of: editor)
        button("compose-close").tap()
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 4))
        XCTAssertFalse(editor.exists)
        openCompose()
        waitForValue(draft, of: editor)
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertFalse(try XCTUnwrap(grid.value as? String).contains("waits-here"))
    }

    /// A finger that pulls the tabs to the right turns the strip back, and
    /// never the page: not from its end, and not where it stands at its start.
    func testPullingTheTabsBackNeverLeavesTheSession() throws {
        try start()
        newTab("Terminal")
        XCTAssertTrue(waitForNewTab(timeout: 8), app.debugDescription)
        let strip = app.scrollViews["workspace-tabs"].firstMatch
        XCTAssertTrue(strip.waitForExistence(timeout: 4), app.debugDescription)
        let first = app.buttons["workspace-tab-1"].firstMatch
        // By its place: in a cover's first row no tab says that it can be pressed.
        func atStart() -> Bool { first.exists && first.frame.minX >= strip.frame.minX - 1 }
        // From a tab, and not from the strip's edge, which is back's too.
        func pull(_ velocity: XCUIGestureVelocity) {
            strip.coordinate(withNormalizedOffset: .init(dx: 0.3, dy: 0.5)).press(
                forDuration: 0.02, thenDragTo: strip.coordinate(withNormalizedOffset: .init(dx: 0.95, dy: 0.5)),
                withVelocity: velocity, thenHoldForDuration: 0)
        }
        for _ in 0..<5 where !atStart() {
            pull(.default)
            XCTAssertTrue(strip.exists, app.debugDescription)
        }
        XCTAssertTrue(atStart(), app.debugDescription)
        pull(.default)
        pull(.fast)
        sleep(1)
        XCTAssertTrue(strip.exists && atStart(), app.debugDescription)
        capture("Tabs pulled back")
    }

    /// Full screen leaves the work and its one way out: no tabs, no bar and
    /// no place, and with the keyboard up the way out stands over no key.
    /// Left, the session has what it had, also from another tab.
    func testFullScreenHoldsTheWorkAloneAndGivesItBack() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        XCTAssertTrue(button("keyboard").waitForExistence(timeout: 4), app.debugDescription)
        let height = grid.frame.height
        // Alone on a narrow screen, with a way back, the work has the places' room.
        let places = place("tasks")
        let alone = app.buttons["BackButton"].firstMatch.exists
        XCTAssertNotEqual(places.exists && places.isHittable, alone, app.debugDescription)
        let exit = app.buttons["pane-restore"].firstMatch
        func fill() {
            sessionMenu().tap()
            menuButton("Full Screen").tap()
            XCTAssertTrue(exit.waitForExistence(timeout: 4), app.debugDescription)
            XCTAssertTrue(exit.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        }
        func leave() {
            let typing = app.keyboards.firstMatch.exists
            exit.tap()
            XCTAssertTrue(exit.waitForNonExistence(timeout: 4), app.debugDescription)
            XCTAssertTrue(button("keyboard").wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
            XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 4), app.debugDescription)
            // The places of a wide screen lie under its keyboard.
            XCTAssertEqual(places.exists && places.isHittable, !alone && !typing, app.debugDescription)
        }
        fill()
        XCTAssertFalse(element("workspace-tabs").exists)
        XCTAssertFalse(app.buttons["workspace-new-tab"].firstMatch.exists)
        XCTAssertFalse(places.exists && places.isHittable, app.debugDescription)
        XCTAssertGreaterThanOrEqual(grid.frame.height, height)
        capture("Full screen")
        grid.tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        let pad = element("arrow-pad")
        XCTAssertTrue(pad.waitForExistence(timeout: 4) && pad.isHittable, app.debugDescription)
        XCTAssertTrue(exit.isHittable && exit.frame.maxY <= pad.frame.minY, app.debugDescription)
        capture("Full screen, keyboard")
        button("keyboard").tap()
        XCTAssertTrue(pad.waitForNonExistence(timeout: 4))
        leave()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertEqual(grid.frame.height, height, accuracy: 1)
        // With the keyboard up all the while, and left from another tab.
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        fill()
        leave()
        fill()
        connectSimulatedKeyboard()
        app.typeKey("2", modifierFlags: .command)
        XCTAssertTrue(element("terminal-canvas-2").waitForExistence(timeout: 4), app.debugDescription)
        leave()
        capture("Out of full screen, from another tab", fold: false)
        // A wide screen has both of its panes in one tab: the flows after
        // this one type into the first, and take the tab for it.
        app.typeKey("1", modifierFlags: .command)
        XCTAssertTrue(element("terminal-canvas-1").waitForExistence(timeout: 4), app.debugDescription)
    }

    func testSignInOnCover() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestSignIn", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        launch(for: app.buttons["sign-in-ssh"].firstMatch)
        button("sign-in-ssh").tap()
        let field = app.secureTextFields["ssh-password"]
        XCTAssertTrue(field.waitForExistence(timeout: 6))
        let toggle = app.switches["save-ssh-login"].firstMatch
        XCTAssertTrue(toggle.waitForExistence(timeout: 3))
        field.tap()
        let submit = button("submit-ssh")
        assertAboveKeyboard(submit)
        XCTAssertTrue(submit.isHittable && !submit.isEnabled)
        XCTAssertTrue(toggle.isHittable)
        XCTAssertTrue(field.isHittable)
        field.typeText("test")
        XCTAssertTrue(submit.isEnabled)
        capture("Sign in keyboard")
        let details = button("sign-in-details")
        raise(details, over: submit)
        details.tap()
        let key = app.switches["sign-in-key"].firstMatch
        raise(key, over: submit)
        key.coordinate(withNormalizedOffset: .init(dx: 0.91, dy: 0.5)).tap()
        waitForValue("1", of: key)
        XCTAssertTrue(field.waitForNonExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(button("ssh-key-create").isHittable)
        XCTAssertTrue(button("ssh-key-import").isHittable)
        capture("Device key")
    }

    func testExportRemoteFile() throws {
        try start()
        openFiles()
        let file = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Window.swift'")).firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 6), app.debugDescription)
        file.press(forDuration: 1)
        menuButton("Save to Files…").tap()
        let cancel = app.buttons["Cancel"].firstMatch
        XCTAssertTrue(cancel.waitForExistence(timeout: 10), app.debugDescription)
        let save = app.buttons["Save"].firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 8), app.debugDescription)
        capture("Export to Files")
        cancel.tap()
        XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 6))
        XCTAssertTrue(button("file-add").isEnabled)
    }

    /// An address over three rows of a Terminal: a press on any of them leads
    /// to the whole of it. Where it opens is asked, and by way of the computer
    /// it goes out from there. A page of the computer itself opens at once.
    private func tapWrappedAddress(direct: Bool) throws {
        if direct { try useDirectOnly() } else { try start() }
        let grid = try newTestTerminal()
        // At the top of a clean viewport. A name that nobody has, and the
        // local test website: never the network, nor a real browser.
        func write(_ place: String, _ argument: String = "") {
            button("keyboard").tap()
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
            app.typeText(
                "printf '\\033[2J\\033[H  http://\(place)/\\n  ?week=w12&team=orange\\n  #plan.\\n'\(argument)\n")
            button("keyboard").tap()
        }
        /// Once the command itself is off the screen.
        func waitFor(_ words: String) {
            let shown = NSPredicate(format: "value CONTAINS %@ AND NOT value CONTAINS '033['", words)
            wait(for: [expectation(for: shown, evaluatedWith: grid)], timeout: 6)
        }
        write("nowhere.invalid")
        waitFor("nowhere.invalid/")
        capture("Wrapped address in terminal", fold: false)
        // The system's dialog asks where it opens, titled with the address
        // as it is read, without "http://".
        let value = app.staticTexts["nowhere.invalid/?week=w12&team=orange#plan"].firstMatch
        let there = questionButton("link-computer", "Open via Studio")
        func tap(_ y: CGFloat) {
            grid.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: 32, dy: y)).tap()
        }
        for (row, y) in [CGFloat(10), 22, 34].enumerated() {
            tap(y)
            XCTAssertTrue(value.waitForExistence(timeout: 3), "\(row) " + app.debugDescription)
            XCTAssertTrue(there.waitForExistence(timeout: 3), app.debugDescription)
            XCTAssertTrue(questionButton("link-here", "Open on This Phone").isHittable)
            XCTAssertTrue(questionButton("link-copy", "Copy Link").exists)
            XCTAssertFalse(app.webViews.firstMatch.exists)
            if row == 0 { capture("Link destination", fold: false) }
            if row < 2 {
                cancelQuestion("link-cancel")
                XCTAssertTrue(value.waitForNonExistence(timeout: 3))
                XCTAssertTrue(grid.exists)
            }
        }
        there.tap()
        // It was the computer that looked for the name.
        XCTAssertTrue(
            app.staticTexts["Studio can’t find nowhere.invalid."].firstMatch.waitForExistence(timeout: 15),
            app.debugDescription)
        XCTAssertTrue(button("browser-again").isHittable)
        capture("A name that the computer does not know", fold: false)
        button("browser-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        write("localhost:%s", " \"$(cat \"$HOME/preview-port\")\"")
        waitFor("localhost:")
        tap(34)
        XCTAssertTrue(
            app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 10),
            app.debugDescription)
        XCTAssertFalse(app.alerts.firstMatch.exists)
        let address = button("browser-address")
        XCTAssertTrue((address.value as? String ?? "").hasPrefix("localhost:"), "\(address.value ?? "")")
        XCTAssertTrue((address.value as? String ?? "").hasSuffix("Through Studio"), "\(address.value ?? "")")
        capture("A page of the computer", fold: false)
        button("browser-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        endTestTerminal(grid)
    }

    func testSSHWrappedWebAddress() throws {
        try tapWrappedAddress(direct: false)
    }
    func testDirectWrappedWebAddress() throws {
        try tapWrappedAddress(direct: true)
    }

    /// A computer that is reached in a Tailscale network alone (Scripts/
    /// tailnet-fixture.sh): one press where it says why it is not reached, the
    /// sign-in on the page that opens, which closes by itself, and the
    /// computer comes without another. Switched off, and on again, it asks
    /// nobody; signed out, it is as if nobody had been.
    func testSigningInToTailscaleReachesItsComputer() throws {
        let network = ProcessInfo.processInfo.environment["MS_TEST_TAILNET"]
        try XCTSkipIf(network == nil, "Run with Scripts/tailnet-fixture.sh.")
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestList", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR",
        ]
        app.launchEnvironment["MS_TEST_TAILNET"] = network
        // With MS_TEST_LINK, too, the computer leads the app over the road.
        let roads = ProcessInfo.processInfo.environment["MS_TEST_ROAD"] != nil
        if roads { app.launchArguments.append("-MoonshipTestRoad") }
        launch(for: app.buttons["new-workspace"].firstMatch)
        openComputers()
        XCTAssertTrue(element("computers-tailscale").waitForExistence(timeout: 6), app.debugDescription)
        capture("Computers before the sign-in", fold: false)
        button("computers-tailscale").tap()
        XCTAssertTrue(button("tailscale-sign-in").waitForExistence(timeout: 6), app.debugDescription)
        capture("Tailscale before the sign-in", fold: false)
        button("tailscale-sign-in").tap()
        let system = XCUIApplication(bundleIdentifier: "com.apple.springboard")
        let goesOn = system.alerts.buttons.element(boundBy: 1)
        XCTAssertTrue(goesOn.waitForExistence(timeout: 20), system.debugDescription)
        goesOn.tap()
        let page = XCUIApplication(bundleIdentifier: "com.apple.SafariViewService")
        let yes = page.webViews.links.firstMatch
        XCTAssertTrue(yes.waitForExistence(timeout: 20), page.debugDescription)
        capture("Tailscale's page", fold: false, fullDisplay: true)
        yes.tap()
        let use = app.switches["tailscale-use"].firstMatch
        XCTAssertTrue(use.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(app.buttons["tailscale-add"].firstMatch.waitForExistence(timeout: 20), app.debugDescription)
        capture("Tailscale signed in", fold: false)
        app.buttons["BackButton"].firstMatch.tap()
        XCTAssertTrue(element("computer-Studio").waitForExistence(timeout: 6), app.debugDescription)
        // Its row says which Moonship it has: it is connected, and nobody pressed Connect.
        XCTAssertTrue(said("· Moonship ").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertFalse(app.buttons["computer-act"].exists, app.debugDescription)
        capture("Computers after the sign-in", fold: false)
        if roads {
            // It is found there by a door into that network, for the name that
            // the app knows it by is in no other.
            element("computer-Studio").tap()
            visibleButton("direct-settings").tap()
            XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 20), app.debugDescription)
            capture("Over the road in the network", fold: false)
            // Back to the list, two pages: one that still goes takes no press.
            let list = app.buttons["computers-tailscale"].firstMatch
            for _ in 1...4 where !list.exists {
                button("BackButton").tap()
                _ = list.waitForExistence(timeout: 2)
            }
        }
        button("computers-tailscale").tap()
        button("tailscale-add").tap()
        XCTAssertTrue(button("nearby-studio").waitForExistence(timeout: 8), app.debugDescription)
        capture("The computers of the network", fold: false)
        button("Kapat").tap()
        XCTAssertTrue(button("tailscale-sign-out").waitForExistence(timeout: 6), app.debugDescription)
        button("tailscale-sign-out").tap()
        let out = app.alerts.buttons["Çıkış Yap"].firstMatch
        XCTAssertTrue(out.waitForExistence(timeout: 6), app.debugDescription)
        out.tap()
        XCTAssertTrue(button("tailscale-sign-in").waitForExistence(timeout: 15), app.debugDescription)
        capture("Tailscale signed out", fold: false)
    }

    /// A link's question stands as the device opens and folds, and nothing
    /// opens before it is answered (a Duo, MS_TEST_POSTURES='Fold, link').
    func testTheQuestionOfALinkStandsThroughAFold() throws {
        guard ProcessInfo.processInfo.environment["MS_POSTURE_STEPS"]?.contains("Fold, link") == true else {
            throw XCTSkip("Run on a Duo with MS_TEST_POSTURES='Fold, link'.")
        }
        try start()
        let grid = try newTestTerminal()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText("printf '\\033[2J\\033[H  http://nowhere.invalid/?week=w12\\n'\n")
        button("keyboard").tap()
        let text = expectation(
            for: NSPredicate(format: "value CONTAINS '?week=w12' AND NOT value CONTAINS '033['"), evaluatedWith: grid)
        wait(for: [text], timeout: 5)
        grid.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: 32, dy: 10)).tap()
        XCTAssertTrue(app.alerts.firstMatch.waitForExistence(timeout: 3), app.debugDescription)
        capture("Fold, link")
        sleep(1)
        let there = questionButton("link-computer", "Open via Studio")
        XCTAssertTrue(there.waitForExistence(timeout: 3) && there.isHittable, app.debugDescription)
        XCTAssertEqual(app.alerts.count, 1, app.debugDescription)
        XCTAssertFalse(app.webViews.firstMatch.exists)
        there.tap()
        XCTAssertTrue(button("browser-again").waitForExistence(timeout: 15), app.debugDescription)
        button("browser-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        XCTAssertFalse(app.alerts.firstMatch.exists)
        endTestTerminal(grid)
    }

    /// XCTest can report a portrait app frame for a landscape Duo window.
    /// Use the actual aspect-fitted image, including on split displays.
    private func markPicture(_ source: String, resumable: Bool = false) throws {
        let image = app.images["markup-picture"].firstMatch
        XCTAssertTrue(image.waitForExistence(timeout: 6), app.debugDescription)
        let undo = button("Undo")
        let redo = button("Redo")
        let close = button("markup-close")
        let note = button("markup-note")
        XCTAssertFalse(undo.isEnabled)
        XCTAssertTrue(image.isHittable && close.isHittable && note.isHittable)
        XCTAssertFalse(image.frame.intersects(undo.frame), app.debugDescription)
        XCTAssertFalse(image.frame.intersects(note.frame), app.debugDescription)
        let start = image.coordinate(withNormalizedOffset: .init(dx: 0.29, dy: 0.4))
        let end = image.coordinate(withNormalizedOffset: .init(dx: 0.71, dy: 0.56))
        start.press(forDuration: 0.15, thenDragTo: end)
        XCTAssertTrue(undo.wait(for: \.isEnabled, toEqual: true, timeout: 3))
        capture(source + " mark up")
        undo.tap()
        XCTAssertFalse(undo.isEnabled)
        XCTAssertTrue(redo.isEnabled)
        redo.tap()
        XCTAssertTrue(undo.isEnabled)
        if resumable {
            note.tap()
            let editor = app.textViews["markup-note-text"].firstMatch
            XCTAssertTrue(editor.waitForExistence(timeout: 4), app.debugDescription)
            editor.tap()
            editor.typeText("Check this section")
            capture("Markup note", fold: false)
            // The text clipping audit rebuilds the sheet at different text sizes.
            // Keep the editor open, including its focus and the note in progress.
            try app.performAccessibilityAudit(for: .textClipped)
            XCTAssertTrue(editor.waitForExistence(timeout: 4))
            XCTAssertEqual(editor.value as? String, "Check this section")
            editor.typeText(" again")
            button("markup-note-done").tap()
            XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
            XCTAssertTrue(undo.isEnabled)
        }
        close.tap()
        if !resumable {
            let dialog = app.alerts.firstMatch
            XCTAssertTrue(dialog.waitForExistence(timeout: 4))
            dialog.buttons["Cancel"].tap()
            XCTAssertTrue(undo.isEnabled)
            close.tap()
            dialog.buttons["Discard Changes"].tap()
        }
        XCTAssertTrue(image.waitForNonExistence(timeout: 4))
    }

    /// The computer's browser, from the session's "…".
    private func openBrowser() {
        sessionMenu().tap()
        menuButton("Browser").tap()
    }

    /// The menu of the page in front: the system's "…" in a Duo's column,
    /// beside the address on an iPhone.
    private func webMenu() -> XCUIElement {
        let own = app.buttons["browser-menu"].firstMatch
        if own.waitForExistence(timeout: 1) { return own }
        let system = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["BottomOverflowBarButtonItem", "TopOverflowBarButtonItem"]))
        return system.allElementsBoundByIndex.first { $0.isHittable } ?? system.firstMatch
    }

    /// The fixture's website, from the list of running servers.
    private func openServerPage() -> XCUIElement {
        let server = app.buttons["running-server"].firstMatch
        XCTAssertTrue(server.waitForExistence(timeout: 10), app.debugDescription)
        server.tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        return first
    }

    /// The website's second page, by the link of its first.
    private func openNextStory() -> XCUIElement {
        let link = app.webViews.links["Next story →"].firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 6), app.debugDescription)
        // The page passes under the address: what lies there is scrolled clear of it first.
        let foot = button("browser-address").frame.minY
        for _ in 0..<4 where link.frame.maxY > foot { app.webViews.firstMatch.swipeUp(velocity: .slow) }
        link.tap()
        let second = app.webViews.staticTexts["After the last ferry"].firstMatch
        XCTAssertTrue(second.waitForExistence(timeout: 8), app.debugDescription)
        return second
    }

    /// A server of the computer opens as it is pressed. The page has the whole
    /// screen, its history goes back and forth, and closing the browser leaves
    /// the session as it was.
    func testBrowserOverSSH() throws {
        try start()
        // Someone types in the Terminal: the browser only borrows the keyboard.
        button("keyboard").tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        openBrowser()
        let first = openServerPage()
        capture("Preview via SSH", fold: false)
        let page = app.webViews.firstMatch
        let window = app.windows.firstMatch
        XCTAssertGreaterThanOrEqual(page.frame.maxY, window.frame.maxY - 1, app.debugDescription)
        let (back, forward) = (button("browser-back"), button("browser-forward"))
        XCTAssertFalse(back.isEnabled || forward.isEnabled)
        // The same address again reads the page anew, with no band where the keyboard was.
        button("browser-address").tap()
        let field = app.textFields["browser-address"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        capture("Address with the keyboard", fold: false)
        app.typeText("\n")
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertGreaterThanOrEqual(page.frame.maxY, window.frame.maxY - 1, app.debugDescription)
        capture("After the keyboard", fold: false)
        let second = openNextStory()
        XCTAssertTrue(back.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        back.tap()
        XCTAssertTrue(first.waitForExistence(timeout: 6))
        XCTAssertTrue(forward.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        forward.tap()
        XCTAssertTrue(second.waitForExistence(timeout: 6))
        button("browser-close").tap()
        // The session as it was: its keys, and the keyboard under them.
        XCTAssertTrue(element("arrow-pad").waitForExistence(timeout: 5))
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        // Opened again, it stands where it was.
        openBrowser()
        XCTAssertTrue(second.waitForExistence(timeout: 5))
    }

    /// Another server's address opens beside the page in front, never over it; further on its own
    /// server the page goes itself, with the way back. While an address is written the open pages
    /// stand in the list, to go to or to close.
    func testTypedAddress() throws {
        try start()
        openBrowser()
        let first = openServerPage()
        let second = app.webViews.staticTexts["After the last ferry"].firstMatch
        let pages = app.buttons.matching(identifier: "open-page")
        let field = app.textFields["browser-address"].firstMatch
        button("browser-address").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        let place = try XCTUnwrap(field.value as? String)
        XCTAssertTrue(place.hasPrefix("localhost:"), place)
        XCTAssertEqual(pages.count, 1)
        // The address stands chosen: another takes its place at once.
        app.typeText(place + "/second")
        app.typeText("\n")
        XCTAssertTrue(second.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(app.alerts.firstMatch.exists)
        button("browser-back").tap()
        XCTAssertTrue(first.waitForExistence(timeout: 6), app.debugDescription)
        // A port where nothing listens.
        button("browser-address").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        app.typeText("localhost:9")
        app.typeText("\n")
        let again = button("browser-again")
        XCTAssertTrue(again.waitForExistence(timeout: 12), app.debugDescription)
        capture("Page that did not load", fold: false)
        button("browser-address").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertEqual(pages.count, 2, app.debugDescription)
        XCTAssertTrue(pages.element(boundBy: 1).isSelected)
        capture("Open pages", fold: false)
        pages.element(boundBy: 0).tap()
        XCTAssertTrue(first.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        // Another word, and nothing after all: the page is where it was.
        button("browser-address").tap()
        app.typeText("elsewhere")
        button("browser-cancel").tap()
        XCTAssertTrue(first.waitForExistence(timeout: 5), app.debugDescription)
        // A closed page leaves its neighbour in front; the last one leaves the list.
        webMenu().tap()
        menuButton("Close Page").tap()
        XCTAssertTrue(again.waitForExistence(timeout: 5), app.debugDescription)
        webMenu().tap()
        menuButton("Close Page").tap()
        XCTAssertTrue(app.buttons["running-server"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(pages.count, 0)
        button("browser-close").tap()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 5))
    }

    /// What a page asks by its own script comes under the name of its host:
    /// words to read, a line to write and a yes or no, each asked the moment
    /// the one before is answered. The page goes on with the answers, and a
    /// Duo may fold in the middle of the line.
    func testPageAsks() throws {
        try start()
        openBrowser()
        _ = openServerPage()
        button("browser-address").tap()
        let field = app.textFields["browser-address"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        let place = try XCTUnwrap(field.value as? String)
        app.typeText(place + "/asks")
        app.typeText("\n")
        let buy = app.webViews.buttons["Buy a ticket"].firstMatch
        XCTAssertTrue(buy.waitForExistence(timeout: 10), app.debugDescription)
        buy.tap()
        let question = app.alerts[place].firstMatch
        XCTAssertTrue(question.staticTexts["The ferry is late."].waitForExistence(timeout: 5), app.debugDescription)
        capture("A page tells", fold: false)
        question.buttons["OK"].tap()
        let line = question.textFields.firstMatch
        XCTAssertTrue(line.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(line.value as? String, "Ada")
        app.typeText(" Lovelace")
        capture("A page asks for a line")
        question.buttons["OK"].tap()
        XCTAssertTrue(
            question.staticTexts["A ticket for Ada Lovelace?"].waitForExistence(timeout: 5), app.debugDescription)
        capture("A page asks", fold: false)
        question.buttons["Cancel"].tap()
        XCTAssertTrue(
            app.webViews.staticTexts["Ada Lovelace: not bought"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.alerts.firstMatch.exists)
    }

    /// The page's menu: found words are counted, and a picture of the page
    /// is marked up for the agent; both leave the page as it was.
    func testPageMenu() throws {
        try start()
        openBrowser()
        let first = openServerPage()
        webMenu().tap()
        capture("Page menu", fold: false)
        menuButton("Find in Page").tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        app.typeText("shore")
        capture("Find in page", fold: false)
        app.buttons.matching(NSPredicate(format: "label == 'Done' OR identifier == 'find.doneButton'")).firstMatch.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5), app.debugDescription)
        // Find's bar had the place of the address.
        XCTAssertTrue(button("browser-address").wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
        webMenu().tap()
        menuButton("Share…").tap()
        let sharing = app.descendants(matching: .any)["ActivityListView"].firstMatch
        XCTAssertTrue(sharing.waitForExistence(timeout: 10), app.debugDescription)
        capture("Share a page", fold: false)
        // Beside a Duo's column it has a button of its own; over an iPhone's page a press above it does.
        let done = app.buttons["header.closeButton"].firstMatch
        if done.exists { done.tap() } else { app.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.15)).tap() }
        XCTAssertTrue(sharing.waitForNonExistence(timeout: 5), app.debugDescription)
        webMenu().tap()
        menuButton("Mark Up and Send to Agent").tap()
        try markPicture("Page")
        XCTAssertTrue(first.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button("browser-address").isHittable)
    }

    private func openProjectFile(_ path: String, query: String) throws -> XCUIElement {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1" else {
            throw XCTSkip("Run with the isolated project files fixture.")
        }
        openFiles()
        let search = element("project-search")
        XCTAssertTrue(search.waitForExistence(timeout: 8), app.debugDescription)
        capture("Project files")
        search.tap()
        search.typeText(query)
        let file = app.buttons["project-file-" + path].firstMatch
        XCTAssertTrue(file.wait(for: \.isEnabled, toEqual: true, timeout: 5), app.debugDescription)
        capture("Project file matches")
        file.tap()
        return fileText()
    }

    /// The text of the file in front.
    private func fileText() -> XCUIElement {
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 8), app.debugDescription)
        return source
    }

    private func writeText(_ words: String, in source: XCUIElement) {
        source.tap()
        XCTAssertTrue(button("project-hide").waitForExistence(timeout: 5), app.debugDescription)
        source.typeText(words)
    }

    /// Writes the draft to the computer: Save goes once it is there.
    private func saveFile() {
        let save = button("project-save")
        XCTAssertTrue(save.isEnabled, app.debugDescription)
        save.tap()
        XCTAssertTrue(save.waitForNonExistence(timeout: 8), app.debugDescription)
    }

    /// Back as a thumb goes: from the screen's left edge. Where the list
    /// stands beside the page, from inside the page: over the list it is a
    /// row that is pulled, and at the page's edge the list gets wider.
    private func swipeBack() {
        let window = app.windows.firstMatch
        let from = listStandsHere() ? 0.55 : 0.005
        window.coordinate(withNormalizedOffset: CGVector(dx: from, dy: 0.45))
            .press(forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.45)))
    }

    /// The session itself is in front, no page over it: its own bar is there
    /// to be touched. (The strip of tabs runs on under a Duo's side column.)
    private func sessionInFront(within timeout: TimeInterval = 4) -> Bool {
        app.buttons["workspace-new-tab"].firstMatch.wait(for: \.isHittable, toEqual: true, timeout: timeout)
    }

    /// From the pages over a session back to it, one after the other. One
    /// touch too many would leave the session too.
    private func leaveFiles() {
        for _ in 0..<8 where !sessionInFront(within: 2) {
            // While a search is shown an iPhone's bar holds nothing else.
            let close = app.navigationBars.buttons["Close"].firstMatch
            if close.exists && !app.buttons["BackButton"].firstMatch.exists { close.tap() } else { button("BackButton").tap() }
        }
        XCTAssertTrue(sessionInFront(), app.debugDescription)
    }

    /// Found by a part of its name and a line, changed, saved, and asked
    /// about (MS_TEST_PROJECT_FILES=1).
    func testProjectFilesSearchEditAndAsk() throws {
        try start()
        let source = try openProjectFile("Sources/Views/Orbit.swift", query: "orb:3")
        capture("Project source")
        XCTAssertFalse(app.buttons["project-save"].exists)
        sessionMenu().tap()
        menuButton("Copy Path and Lines").tap()
        XCTAssertTrue(app.staticTexts["Copied Orbit.swift:3"].waitForExistence(timeout: 4), app.debugDescription)
        let original = try XCTUnwrap(source.value as? String)
        writeText(" // local", in: source)
        XCTAssertTrue(element("project-position").label.hasPrefix("Line "), app.debugDescription)
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("// local") && original != edited)
        capture("Project edited")
        saveFile()
        XCTAssertEqual(source.value as? String, edited)
        writeText(" new", in: source)
        button("project-hide").tap()
        sessionMenu().tap()
        menuButton("Ask Agent").tap()
        let quote = app.staticTexts.matching(
            NSPredicate(format: "label BEGINSWITH 'Unsaved draft · Sources/Views/Orbit.swift:'")
        ).firstMatch
        XCTAssertTrue(quote.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(quote.label.contains("> "), quote.label)
        capture("Ask about source")
        button("Discard").tap()
        XCTAssertTrue(quote.waitForNonExistence(timeout: 4), app.debugDescription)
        discardDraft()
        leaveFiles()
    }

    /// The draft of the file in front, deleted for good.
    private func discardDraft() {
        sessionMenu().tap()
        menuButton("Discard Draft").tap()
        questionButton("project-discard-confirm", "Discard Draft").tap()
        XCTAssertTrue(app.buttons["project-save"].waitForNonExistence(timeout: 4), app.debugDescription)
    }

    /// A draft is still there when its page was left, when the app was
    /// closed, and when it was deleted and taken back.
    func testADraftOutlivesItsPageAndTheApp() throws {
        try start()
        openFiles()
        button("project-file-Guide.md").tap()
        var source = fileText()
        let original = try XCTUnwrap(source.value as? String)
        writeText("Important change ", in: source)
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("Important change"))
        button("BackButton").tap()
        let draft = button("resume-file")
        XCTAssertTrue(draft.label.contains("Guide.md"), draft.label)
        capture("A draft on this device")
        draft.tap()
        source = fileText()
        XCTAssertEqual(source.value as? String, edited)
        app.terminate()
        try start()
        openFiles()
        button("resume-file").tap()
        source = fileText()
        XCTAssertEqual(source.value as? String, edited)
        XCTAssertTrue(button("project-save").isEnabled)
        discardDraft()
        XCTAssertEqual(source.value as? String, original)
        button("project-restore-notice").tap()
        XCTAssertEqual(source.value as? String, edited)
        discardDraft()
        button("BackButton").tap()
        XCTAssertTrue(button("project-file-Guide.md").waitForExistence(timeout: 4))
        XCTAssertFalse(app.buttons["resume-file"].exists)
    }

    /// Each folder is a page: back goes up, the name in the bar leads
    /// further, and Files opens again where it was left
    /// (MS_TEST_PROJECT_FILES=1).
    func testFoldersOpenAsPagesAndFilesOpensWhereItWasLeft() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1" else {
            throw XCTSkip("Run with the isolated project files fixture.")
        }
        try start()
        openFiles()
        button("file-folder-Sources").tap()
        button("file-folder-Views").tap()
        let file = button("project-file-Sources/Views/Orbit.swift")
        file.tap()
        _ = fileText()
        button("BackButton").tap()
        XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 4))
        // Out without a stay in the folders over it.
        for _ in 0..<3 { app.buttons["BackButton"].firstMatch.tap() }
        XCTAssertTrue(sessionInFront(), app.debugDescription)
        openFiles()
        XCTAssertTrue(file.waitForExistence(timeout: 6), app.debugDescription)
        capture("Files where it was left")
        button("BackButton").tap()
        XCTAssertTrue(button("file-folder-Views").waitForExistence(timeout: 4))
        button("BackButton").tap()
        XCTAssertTrue(button("file-folder-Sources").waitForExistence(timeout: 4))
        leaveFiles()
    }

    /// The folder of new work is chosen as in Files: a folder is a page, back
    /// goes up, and the name in the bar leads to those over it from however
    /// deep it is. The page of new work stands on it then
    /// (MS_TEST_PROJECT_FILES=1).
    func testAProjectsFolderIsChosenThroughItsPages() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1" else {
            throw XCTSkip("Run with the isolated project files fixture.")
        }
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US", "-MoonshipTestOpen",
            "sheet:new-workspace,sheet:start-folders",
        ]
        launch(for: app.buttons["start-folder-Projects"].firstMatch)
        XCTAssertTrue(button("start-folder-Projects").waitForExistence(timeout: 15), app.debugDescription)
        button("start-folder-Projects").tap()
        XCTAssertTrue(button("start-folder-Config").waitForExistence(timeout: 6), app.debugDescription)
        for name in ["Config", "Docs", "Sources"] {
            XCTAssertTrue(app.buttons["start-folder-" + name].firstMatch.isHittable, name + app.debugDescription)
        }
        button("start-folder-Sources").tap()
        XCTAssertTrue(button("start-folder-Views").waitForExistence(timeout: 6), app.debugDescription)
        capture("A folder in a folder")
        func leadTo(_ place: String, from name: String) {
            app.navigationBars[name].buttons[name].firstMatch.tap()
            menuButton(place).tap()
            XCTAssertTrue(app.navigationBars[place].waitForExistence(timeout: 6), app.debugDescription)
            XCTAssertTrue(app.navigationBars[name].waitForNonExistence(timeout: 4), app.debugDescription)
        }
        leadTo("Projects", from: "Sources")
        button("start-folder-Docs").tap()
        XCTAssertTrue(app.navigationBars["Docs"].waitForExistence(timeout: 6), app.debugDescription)
        leadTo("Home", from: "Docs")
        button("start-folder-Projects").tap()
        XCTAssertTrue(button("start-folder-Docs").waitForExistence(timeout: 6), app.debugDescription)
        button("start-folder-choose").tap()
        let chosen = button("new-workspace-name")
        XCTAssertTrue(chosen.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(holds(chosen, "Projects") || chosen.label.contains("Projects"), app.debugDescription)
        XCTAssertTrue(app.buttons["start-folder-choose"].waitForNonExistence(timeout: 4), app.debugDescription)
    }

    /// A sheet as short as its first page has its whole height for the pages
    /// opened over it, however many, and is short again after them.
    func testPagesOverAShortSheetHaveItsWholeHeight() throws {
        startAt("sheet:computers")
        let list = app.navigationBars["Computers"]
        XCTAssertTrue(list.waitForExistence(timeout: 15), app.debugDescription)
        let short = settledTop(list)
        button("computer-Studio").tap()
        // Beside the sheet the list of sessions bears the computer's name too.
        XCTAssertLessThan(settledTop(element("computer-page")), short - 40)
        visibleButton("computer-edit").tap()
        XCTAssertLessThan(settledTop(app.navigationBars["Name and Address"]), short - 40, "A page over a page keeps it")
        capture("A page over a page of a short sheet")
        openAddressDetails()
        let advanced = visibleButton("connection-advanced").label
        XCTAssertTrue(advanced.hasPrefix("Advanced"), advanced)
        back()
        back()
        XCTAssertTrue(list.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(settledTop(list), short, accuracy: 2, "The list is short again")
    }

    /// A page's main button stands in the middle of its cards, in its place
    /// and in a sheet: beside a sheet on an open Duo there is no column.
    func testAMainButtonStandsInTheMiddleOfItsCards() throws {
        for (route, name) in [("more:computers", "A page’s foot"), ("sheet:computers", "A page’s foot in a sheet")] {
            startAt("net:gone," + route)
            XCTAssertTrue(app.buttons["computer-Studio"].waitForExistence(timeout: 15), app.debugDescription)
            button("computer-Studio").tap()
            XCTAssertTrue(element("computer-status").waitForExistence(timeout: 5), app.debugDescription)
            assertInTheMiddle(button("computer-connect"), of: "computer-status")
            capture(name, fold: false)
            app.terminate()
        }
    }

    /// Where the upper edge of something in a sheet comes to rest.
    private func settledTop(_ element: XCUIElement) -> CGFloat {
        XCTAssertTrue(element.waitForExistence(timeout: 5), app.debugDescription)
        var top = element.frame.minY
        for _ in 0..<12 {
            Thread.sleep(forTimeInterval: 0.3)
            let now = element.frame.minY
            if abs(now - top) < 0.5 { return now }
            top = now
        }
        return top
    }

    /// Back from the last page over a session is that session, alive, on a
    /// narrow screen too; the back button's own menu leads from a page
    /// straight to the list, and from there the session opens again.
    func testBackFromAPageIsTheSessionAndItsMenuLeadsToTheList() throws {
        try start()
        showList()
        let list = listTitle().label
        openShellWorkspace()
        // A session that was taken for one behind the list lets its screen go.
        func backAndAlive() {
            XCTAssertTrue(sessionInFront(), app.debugDescription)
            RunLoop.current.run(until: Date() + 1)
            XCTAssertFalse(element("refresh-terminal-screen").exists, app.debugDescription)
            XCTAssertTrue(sessionInFront(), app.debugDescription)
        }
        openFiles()
        XCTAssertTrue(button("file-add").waitForExistence(timeout: 6))
        button("BackButton").tap()
        backAndAlive()
        capture("Back in the session")
        // By the thumb's way back too.
        openFiles()
        button("file-folder-Docs").tap()
        XCTAssertTrue(app.navigationBars["Docs"].waitForExistence(timeout: 4), app.debugDescription)
        swipeBack()
        XCTAssertTrue(button("file-folder-Docs").wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        swipeBack()
        backAndAlive()
        // And with the keyboard up, over the file and over the search.
        openFiles()
        button("project-file-Guide.md").tap()
        fileText().tap()
        XCTAssertTrue(button("project-hide").waitForExistence(timeout: 5), app.debugDescription)
        swipeBack()
        XCTAssertTrue(button("file-add").wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        element("project-search").tap()
        element("project-search").typeText("gu")
        XCTAssertTrue(button("project-file-Guide.md").exists)
        leaveFiles()
        backAndAlive()
        // The button of a Duo's side column has no menu, and beside the list
        // a session has no way back.
        let back = app.buttons["BackButton"].firstMatch
        guard back.exists && back.frame.minX < 80 else { return }
        /// The menu of a file's way back: its folder, the session, the list.
        /// It opens under the finger, which leaves it before it lets go.
        func holdBack() {
            openFiles()
            button("project-file-Guide.md").tap()
            _ = fileText()
            button("BackButton").coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5)).press(
                forDuration: 1.2,
                thenDragTo: app.windows.firstMatch.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.6)))
        }
        // A tab says its sign, then its name.
        let tab = button("workspace-tab-1").label
        holdBack()
        XCTAssertTrue(menuButton(list).exists, app.debugDescription)
        let names = app.cells.buttons.allElementsBoundByIndex.map(\.label)
        let session = try XCTUnwrap(names.first { !$0.isEmpty && tab.hasSuffix($0) }, "\(tab): \(names)")
        capture("The way back from a file", fold: false)
        menuButton(session).tap()
        backAndAlive()
        holdBack()
        menuButton(list).tap()
        XCTAssertTrue(
            element("workspace-search").wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        capture("The list from a file", fold: false)
        openShellWorkspace()
        XCTAssertTrue(sessionInFront(), app.debugDescription)
        XCTAssertFalse(app.textViews["source-editor"].exists)
    }

    /// A page is still open once another place was in front, where the
    /// places stand beside the work, and once the device was folded and
    /// opened; back from it is the session.
    func testAPageStaysThroughAnotherPlaceAndAFold() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1" else {
            throw XCTSkip("Run with the isolated project files fixture.")
        }
        try start()
        openShellWorkspace()
        openFiles()
        button("file-folder-Docs").tap()
        let file = button("project-file-Docs/Roadmap.md")
        capture("A folder through a fold")
        XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        let tasks = place("tasks")
        if tasks.exists && tasks.isHittable {
            tasks.tap()
            XCTAssertTrue(file.waitForNonExistence(timeout: 6), app.debugDescription)
            capture("Another place meanwhile")
            place("agents").tap()
            XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        }
        file.tap()
        _ = fileText()
        capture("A file through a fold")
        _ = fileText()
        leaveFiles()
        RunLoop.current.run(until: Date() + 1)
        XCTAssertFalse(element("refresh-terminal-screen").exists, app.debugDescription)
        XCTAssertTrue(sessionInFront(), app.debugDescription)
        capture("Back in the session, folded and opened")
        XCTAssertTrue(sessionInFront(), app.debugDescription)
        XCTAssertFalse(element("refresh-terminal-screen").exists, app.debugDescription)
    }

    /// Closing a tab does not touch what was written in its project's files.
    func testClosingATabKeepsTheDraftsOfItsFiles() throws {
        try start()
        let grid = try newTestTerminal()
        openFiles()
        button("project-file-Guide.md").tap()
        let source = fileText()
        writeText("Important change ", in: source)
        let edited = try XCTUnwrap(source.value as? String)
        leaveFiles()
        // By its menu: after words of the software keyboard the simulator
        // gives the app no key of a hardware one for a while.
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        let confirm = questionButton("confirm-close", "Close Tab")
        if confirm.waitForExistence(timeout: 2) { confirm.tap() }
        closeNow()
        XCTAssertTrue(grid.waitForNonExistence(timeout: 6), app.debugDescription)
        openShellWorkspace()
        openFiles()
        let draft = button("resume-file")
        XCTAssertTrue(draft.label.contains("Guide.md"), draft.label)
        draft.tap()
        XCTAssertEqual(fileText().value as? String, edited)
        discardDraft()
        leaveFiles()
    }

    /// In Turkish at a very large type, what is written and what writes it
    /// stay in reach (MS_TEST_PROJECT_FILES=1).
    func testProjectFilesTurkishAccessibility() throws {
        try start(turkish: true, large: true)
        sessionMenu().tap()
        menuButton("Dosyalar").tap()
        let search = element("project-search")
        XCTAssertTrue(search.waitForExistence(timeout: 8), app.debugDescription)
        search.tap()
        search.typeText("icerik")
        let file = button("project-file-Docs/İçerik.md")
        XCTAssertTrue(file.wait(for: \.isEnabled, toEqual: true, timeout: 5), app.debugDescription)
        file.tap()
        let source = fileText()
        XCTAssertTrue(source.isHittable)
        writeText("Taslak", in: source)
        XCTAssertTrue(button("project-save").isHittable, app.debugDescription)
        let (indent, undo, redo) = (button("project-indent"), button("project-undo"), button("project-redo"))
        let hide = button("project-hide")
        for tool in [indent, undo, redo, hide] {
            XCTAssertTrue(tool.isHittable, app.debugDescription)
            XCTAssertGreaterThanOrEqual(tool.frame.width, 44)
            XCTAssertGreaterThanOrEqual(tool.frame.height, 44)
        }
        XCTAssertLessThanOrEqual(indent.frame.maxX, undo.frame.minX + 1)
        XCTAssertLessThanOrEqual(redo.frame.maxX, hide.frame.minX, app.debugDescription)
        capture("Project Turkish draft")
        hide.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
        XCTAssertEqual(source.value as? String, "Taslak")
        saveFile()
        XCTAssertEqual(source.value as? String, "Taslak")
    }

    func testProjectFilesOverDirect() throws {
        try useDirectOnly()
        let source = try openProjectFile("Field.txt", query: "fiel")
        XCTAssertEqual(source.value as? String, "The first line\nThe second line\n")
        writeText("Direct ", in: source)
        let expected = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(expected.contains("Direct"))
        button("project-hide").tap()
        saveFile()
        checkFile()
        XCTAssertEqual(source.value as? String, expected)
        capture("Direct project file")
    }

    /// Reads the file in front again, with nothing to choose.
    private func checkFile() {
        sessionMenu().tap()
        menuButton("Check File").tap()
        XCTAssertTrue(
            app.staticTexts["Checked against the computer"].waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Another program writes the file while a draft of it is open: neither
    /// is lost, and what is saved is what was chosen.
    func testProjectFileConflictDoesNotOverwriteOrLoseEdits() throws {
        // What holds a Duo's posture is the other writer too (duo.py).
        let driven = ProcessInfo.processInfo.environment["MS_POSTURE_REQUEST"] != nil
        try XCTSkipUnless(driven, "Nobody else writes the file but on a Duo.")
        try start()
        let source = try openProjectFile("Conflict.txt", query: "conf")
        writeText("local edit ", in: source)
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("local edit"))
        button("project-hide").tap()
        capture("Other writer")
        button("project-save").tap()
        let keep = button("project-keep")
        XCTAssertTrue(keep.isHittable && button("project-use-disk").isHittable, app.debugDescription)
        XCTAssertFalse(button("project-save").isEnabled)
        XCTAssertEqual(source.value as? String, edited)
        capture("Project conflict")
        sessionMenu().tap()
        menuButton("Show the Computer’s").tap()
        let disk = app.textViews["project-disk"].firstMatch
        XCTAssertTrue(disk.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(disk.value as? String, "Edited on the computer\n")
        capture("Project comparison")
        sessionMenu().tap()
        menuButton("Show My Draft").tap()
        XCTAssertTrue(disk.waitForNonExistence(timeout: 5))
        // The computer's is taken, and the draft taken back: it is to be
        // chosen again, and only then saved over the other.
        button("project-use-disk").tap()
        waitForValue("Edited on the computer\n", of: source)
        button("project-restore-notice").tap()
        waitForValue(edited, of: source)
        XCTAssertFalse(button("project-save").isEnabled)
        button("project-keep").tap()
        saveFile()
        checkFile()
        XCTAssertEqual(source.value as? String, edited)
    }

    func testEditRemoteFile() throws {
        try start()
        try editRemoteFile()
    }

    func testEditFileOverDirect() throws {
        try useDirectOnly()
        try editRemoteFile()
    }

    private func editRemoteFile() throws {
        openFiles()
        let slug = "notes-" + String(UUID().uuidString.lowercased().prefix(6)) + ".txt"
        XCTAssertTrue(button("project-file-Window.swift").waitForExistence(timeout: 6), app.debugDescription)
        button("file-add").tap()
        menuButton("New Text File…").tap()
        let name = app.textFields.matching(NSPredicate(format: "placeholderValue == 'File name'")).firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 4), app.debugDescription)
        name.typeText(slug)
        questionButton("file-create", "Create").tap()
        let source = fileText()
        writeText("A clean build\n", in: source)
        saveFile()
        button("BackButton").tap()
        let file = button("project-file-" + slug)
        file.tap()
        waitForValue("A clean build\n", of: source)
        writeText("Duo changes", in: source)
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("Duo changes"))
        capture("Edit source")
        button("BackButton").tap()
        XCTAssertTrue(button("resume-file").label.contains(slug))
        capture("File draft")
        button("resume-file").tap()
        waitForValue(edited, of: source)
        saveFile()
        button("BackButton").tap()
        let draft = app.buttons.matching(
            NSPredicate(format: "identifier == 'resume-file' AND label CONTAINS %@", slug)
        ).firstMatch
        XCTAssertTrue(draft.waitForNonExistence(timeout: 5), app.debugDescription)
        file.tap()
        waitForValue(edited, of: source)
        leaveFiles()
    }

    /// Use the simulator's full display for rotations. An app-only crop
    /// can retain portrait coordinates after UIKit has changed orientation.
    private func captureDisplay(_ name: String) {
        capture(name, fullDisplay: true)
    }

    private func backgroundAndReturn() {
        let settings = XCUIApplication(bundleIdentifier: "com.apple.Preferences")
        settings.activate()
        XCTAssertTrue(settings.wait(for: .runningForeground, timeout: 6))
        let background = app.wait(for: .runningBackground, timeout: 4) || app.state == .runningBackgroundSuspended
        XCTAssertTrue(background, "Unexpected application state \(app.state.rawValue)")
        app.activate()
        XCTAssertTrue(app.wait(for: .runningForeground, timeout: 6))
    }

    /// On a new phone: the fourth way, which is written.
    private func enterFirstAddress() { visibleButton("add-first-computer").tap() }

    /// This field has the keys.
    private func typing(in field: XCUIElement) -> Bool {
        for _ in 0..<20 {
            if (field.value(forKey: "hasKeyboardFocus") as? Bool) == true { return true }
            usleep(200_000)
        }
        return false
    }

    /// The field of a computer's form that is pressed is seen as it is
    /// written in: it stands whole between the title and what the keyboard
    /// brings with it, and stays there. On a Duo's cover the keyboard comes up
    /// where the last fields are.
    func testTheFieldOfAComputersFormStandsOverTheKeyboard() {
        /// The upper edge of the keyboard, and of what lies on it over the field.
        func edge(over field: CGRect, under title: CGRect) -> CGFloat {
            let keys = [app.keyboards.firstMatch, app.otherElements["inputView"].firstMatch]
            let bars = ["connection-keyboard-done", "save-computer"].map { app.buttons[$0].firstMatch }
            let covers =
                keys.filter { $0.exists && !$0.frame.isEmpty }.map(\.frame)
                + bars.filter { $0.exists }.map(\.frame).filter {
                    $0.minY > title.maxY && $0.maxX > field.minX && $0.minX < field.maxX
                }
            return covers.map(\.minY).min() ?? 0
        }
        /// `by`: what is pressed for it, where that is not the field itself.
        func check(_ field: XCUIElement, by key: XCUIElement? = nil, under bar: XCUIElement, _ name: String) {
            func said() -> String {
                "\(name): \(field.frame) under \(bar.frame) over \(edge(over: field.frame, under: bar.frame))"
            }
            func stands() -> Bool {
                let (its, title) = (field.frame, bar.frame)
                return app.keyboards.firstMatch.exists && its.minY >= title.maxY - 1
                    && its.maxY <= edge(over: its, under: title) + 1
            }
            let pressed = key ?? field
            XCTAssertTrue(pressed.waitForExistence(timeout: 6) && pressed.isHittable, app.debugDescription)
            pressed.tap()
            XCTAssertTrue(typing(in: field), said())
            comes(said()) { stands() }
            for _ in 0..<6 {
                usleep(250_000)
                XCTAssertTrue(stands(), said())
            }
        }
        // Each field as the first that is pressed, with the keyboard still down.
        for (route, title) in [("more:computers/address", "Name and Address"), ("sheet:address", "Enter an Address")] {
            for name in ["computer-address", "computer-name", "computer-port"] {
                startAt(route)
                let bar = app.navigationBars[title].firstMatch
                XCTAssertTrue(bar.waitForExistence(timeout: 15), app.debugDescription)
                // A new one's address has the keys from the beginning. Its
                // Return leads to the user, whose own ends the writing.
                if route == "sheet:address" {
                    for name in ["computer-address", "computer-user"] {
                        let field = app.textFields[name].firstMatch
                        XCTAssertTrue(field.waitForExistence(timeout: 6) && typing(in: field), app.debugDescription)
                        field.typeText("\n")
                    }
                    XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
                }
                let field = app.textFields[name].firstMatch
                if name == "computer-port" { openAddressDetails() }
                for _ in 0..<4 where !field.exists || !field.isHittable { presentedContent().swipeUp() }
                check(field, under: bar, "\(title), \(name)")
                capture("\(title), \(name)", fold: false)
            }
        }
        // One after another by the keys over the keyboard, which stays up.
        startAt("more:computers/address")
        let (bar, next) = (app.navigationBars["Name and Address"].firstMatch, app.buttons["connection-next"].firstMatch)
        XCTAssertTrue(bar.waitForExistence(timeout: 15), app.debugDescription)
        check(app.textFields["computer-address"].firstMatch, under: bar, "the first")
        check(app.textFields["computer-user"].firstMatch, by: next, under: bar, "the next")
        check(app.textFields["computer-name"].firstMatch, by: next, under: bar, "the last in sight")
        XCTAssertFalse(next.isEnabled)
        app.buttons["connection-keyboard-done"].firstMatch.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
        openAddressDetails()
        let port = app.textFields["computer-port"].firstMatch
        for _ in 0..<4 where !port.exists || !port.isHittable { presentedContent().swipeUp() }
        check(port, under: bar, "one that was folded")
        app.buttons["connection-keyboard-done"].firstMatch.tap()
        // The page behind it has the longest form.
        visibleButton("connection-advanced").tap()
        let advanced = app.navigationBars["Advanced"].firstMatch
        XCTAssertTrue(advanced.waitForExistence(timeout: 5), app.debugDescription)
        choose("connection-way", "Proxy")
        let password = app.secureTextFields.firstMatch
        for _ in 0..<4 where !password.exists || !password.isHittable { presentedContent().swipeUp() }
        check(password, under: advanced, "Advanced, a proxy's password")
        capture("Advanced, a proxy's password", fold: false)
    }

    func testConnectionEditorSurvivesInterruption() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        enterFirstAddress()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 4))
        XCTAssertFalse(button("save-computer").isEnabled)
        address.tap()
        address.typeText("workstation.local")
        backgroundAndReturn()
        waitForValue("workstation.local", of: address)
        // Without a user it is not added: what is missing is said, and written next.
        button("save-computer").tap()
        XCTAssertTrue(app.staticTexts["connection-hint"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(typing(in: app.textFields["computer-user"].firstMatch), app.debugDescription)
        capture("An address without a user", fold: false)
        button("Close").tap()
        XCTAssertTrue(address.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("add-first-computer").isHittable)
        // Closed by its own button, it is put away.
        enterFirstAddress()
        XCTAssertTrue(address.waitForExistence(timeout: 4))
        XCTAssertEqual(address.placeholderValue, "mac.local")
        XCTAssertFalse(((address.value as? String) ?? "").contains("workstation"), app.debugDescription)
    }

    /// Two computers with one name are told apart by their accounts, and each
    /// row's button is about its own.
    func testSavedComputersWithSimilarNames() throws {
        try startWithSavedComputers(large: false)
        for port in ["2233", "2244"] {
            XCTAssertTrue(scrolled(to: said("build@atlas.local:" + port)), app.debugDescription)
        }
        // One name that no other has needs no account under it.
        XCTAssertFalse(said("alex@luna.invalid").exists)
        capture("Saved computers", fold: false)
        connectSaved("2244").tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(app.staticTexts["build@atlas.local:2244"].exists, app.debugDescription)
        capture("Saved computer sign in", fold: false)
        button("Close").tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForNonExistence(timeout: 4))
        XCTAssertTrue(element("computers-page").exists, "The person stays where they are")
    }

    func testSavedComputerLargeText() throws {
        try startWithSavedComputers(large: true)
        capture("Saved computers AX TR", fold: false)
        let connect = connectSaved("2244")
        XCTAssertEqual(connect.label, "Bağlan")
        XCTAssertGreaterThanOrEqual(connect.frame.height, 44)
        capture("Saved computer AX TR", fold: false)
        connect.tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        capture("Saved computer sign in AX TR", fold: false)
    }

    /// The button in the row of the saved computer with this port.
    private func connectSaved(_ port: String) -> XCUIElement {
        let connect = app.cells.containing(NSPredicate(format: "label CONTAINS %@", port)).firstMatch
            .buttons["computer-act"].firstMatch
        for _ in 0..<6 where !connect.exists || !connect.isHittable { presentedContent().swipeUp(velocity: .slow) }
        XCTAssertTrue(connect.exists && connect.isHittable, app.debugDescription)
        return connect
    }

    private func startWithSavedComputers(large: Bool) throws {
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestComputers", "-AppleLanguages", large ? "(tr)" : "(en)",
            "-AppleLocale", large ? "tr_TR" : "en_US",
        ]
        if large {
            app.launchArguments += [
                "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraLarge.rawValue,
            ]
        }
        launch(for: app.buttons["keyboard"].firstMatch)
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        connectSimulatedKeyboard()
        openComputers()
        XCTAssertTrue(app.navigationBars[large ? "Bilgisayarlar" : "Computers"].waitForExistence(timeout: 5))
    }

    /// How the fixture computer is connected, in detail, from its page.
    private func directSettings() {
        openComputer()
        visibleButton("direct-settings").tap()
        XCTAssertTrue(app.navigationBars["Details"].waitForExistence(timeout: 4), app.debugDescription)
    }

    private func findTailnet() throws {
        try start()
        connectSimulatedKeyboard()
        openComputers()
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 5))
        readTailnet()
    }

    private func readTailnet() {
        // The ways to add a computer are one menu.
        button("add-computer").tap()
        menuButton("Find One Nearby").tap()
        XCTAssertTrue(app.navigationBars["Find One Nearby"].waitForExistence(timeout: 5), app.debugDescription)
        capture("Find computers")
        button("Tailscale").tap()
        // The list of the computer that is connected is read by itself.
        XCTAssertTrue(app.buttons["tailnet-refresh"].firstMatch.waitForExistence(timeout: 12), app.debugDescription)
    }

    func testFindOnlineComputers() throws {
        try XCTSkipIf(
            ProcessInfo.processInfo.environment["MS_TEST_SCREENS"] == nil,
            "Run with the Direct fixture: it has a Tailscale of its own.")
        try findTailnet()
        let card = button("nearby-Atlas")
        XCTAssertTrue(app.buttons["nearby-Orion"].exists, app.debugDescription)
        for name in ["Pocket", "Offline"] { XCTAssertFalse(app.buttons["nearby-" + name].exists, name) }
        capture("Tailscale computers")
        if !card.isHittable { presentedContent().swipeUp() }
        card.tap()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(address.value as? String, "100.96.1.7")
        XCTAssertTrue(app.textFields["computer-user"].exists)
        capture("Discovered SSH address")
    }

    /// The computers of a Tailscale network that is not there. The way back
    /// leads to the list as it was.
    func testAComputerOfATailscaleNetworkHasItsAddressWritten() throws {
        startAt("sheet:tailscale", extra: ["-MoonshipTestNearby", "+Atlas,Orion"])
        let list = app.navigationBars["Find One Nearby"]
        XCTAssertTrue(list.waitForExistence(timeout: 15), app.debugDescription)
        let orion = button("nearby-Orion")
        // The one that lists them is known, the others are only there.
        XCTAssertTrue(said("It answers").exists, app.debugDescription)
        XCTAssertTrue(said("You can sign in there").exists)
        capture("A Tailscale network", fold: false)
        orion.tap()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(address.value as? String, "100.96.1.8")
        XCTAssertTrue(typing(in: app.textFields["computer-user"].firstMatch), app.debugDescription)
        button("BackButton").tap()
        XCTAssertTrue(list.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["nearby-Orion"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
    }

    private func pairDirect(turkish: Bool = false) throws {
        try start(turkish: turkish)
        connectSimulatedKeyboard()
        directSettings()
        capture("Direct pairing")
        visibleButton("direct-pair").tap()
        let confirm = questionButton(
            "direct-confirm", turkish ? "Terminal Erişimine İzin Ver" : "Allow Terminal Access")
        XCTAssertTrue(confirm.waitForExistence(timeout: 5), app.debugDescription)
        confirm.tap()
        // The page stays, and shows how it goes.
        XCTAssertTrue(app.buttons["direct-remove"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
    }

    /// What a row of a card says at its end.
    private func cardRow(_ id: String, says words: String, timeout: TimeInterval = 8) -> Bool {
        let row = element(id)
        let limit = Date().addingTimeInterval(timeout)
        repeat {
            if row.exists, (row.label + " " + String(describing: row.value ?? "")).contains(words) { return true }
            usleep(200_000)
        } while Date() < limit
        return false
    }

    // Decoding and counting frames alone cannot catch a black display.
    // Sample the actual UI and look for the colored bars in the owned
    // fixture, away from every toolbar and presentation overlay.
    private func checkLivePattern(_ canvas: XCUIElement) throws {
        let frame = canvas.screenshot()
        let image = try XCTUnwrap(frame.image.cgImage)
        let w = 120
        let h = 120
        var bytes = [UInt8](repeating: 0, count: w * h * 4)
        try bytes.withUnsafeMutableBytes { memory in
            let bitmap = try XCTUnwrap(
                CGContext(
                    data: memory.baseAddress, width: w, height: h, bitsPerComponent: 8,
                    bytesPerRow: w * 4, space: CGColorSpaceCreateDeviceRGB(),
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            bitmap.draw(image, in: CGRect(x: 0, y: 0, width: w, height: h))
        }
        var tint = 0
        var light = 0
        var above = 0
        var below = 0
        for y in 10..<(h - 10) {
            for x in 10..<(w - 10) {
                let index = (y * w + x) * 4
                let r = Int(bytes[index])
                let g = Int(bytes[index + 1])
                let b = Int(bytes[index + 2])
                if max(r, g, b) > 148 && max(r, g, b) - min(r, g, b) > 38 { tint += 1 }
                if min(r, g, b) > 140 { light += 1 }
                if r > 165 && r - b > 55 && g > 95 {
                    if y < h / 2 { above += 1 } else { below += 1 }
                }
            }
        }
        print("CHECK visible colored", tint, "light", light, "orange top", above, "bottom", below)
        if below <= above || tint <= 35 || light <= 12 {
            let evidence = XCTAttachment(screenshot: frame)
            evidence.name = "Unexpected video frame"
            evidence.lifetime = .keepAlways
            add(evidence)
            captureDisplay("Video presentation")
        }
        XCTAssertGreaterThan(below, above, "The last orange bar must be below the title")
        XCTAssertGreaterThan(tint, 35, "No colored video frame visible")
        XCTAssertGreaterThan(light, 12, "The fixture title is missing")
    }

    func testPairedPreviewLeavesShellStopped() throws {
        try XCTSkipIf(true, "Not yet on the one-list screens: drives tailnet-servers, terminal-overview.")
        try pairDirect()
        let disconnect = app.buttons["Disconnect"].firstMatch
        for _ in 0..<4 where !disconnect.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(disconnect.isHittable, app.debugDescription)
        disconnect.tap()
        XCTAssertTrue(app.buttons["Connect"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        readTailnet()
        XCTAssertTrue(
            app.buttons.matching(NSPredicate(format: "label CONTAINS 'Studio' AND label CONTAINS 'Direct'")).firstMatch
                .exists, app.debugDescription)
        capture("Paired computers")
        button("tailnet-servers").tap()
        let server = app.buttons["running-server"].firstMatch
        XCTAssertTrue(server.waitForExistence(timeout: 9), app.debugDescription)
        server.tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        capture("Paired preview")
        let link = app.webViews.links["Next story →"].firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 6), app.debugDescription)
        if !link.isHittable { app.webViews.firstMatch.swipeUp() }
        link.tap()
        XCTAssertTrue(app.webViews.staticTexts["After the last ferry"].firstMatch.waitForExistence(timeout: 8))
        button("Back").tap()
        XCTAssertTrue(first.waitForExistence(timeout: 8))
        button("Close").tap()
        XCTAssertTrue(app.navigationBars["Development servers"].waitForExistence(timeout: 6), app.debugDescription)
        button("Close").tap()
        XCTAssertTrue(
            app.buttons["Disconnected, Read only"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["keyboard"].firstMatch.exists)
        openComputers()
        capture("After paired preview", fold: false)
        let connect = app.buttons["Connect"].firstMatch
        XCTAssertTrue(connect.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["Disconnect"].firstMatch.exists)
        connect.tap()
        XCTAssertTrue(app.buttons["keyboard"].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(app.buttons["terminal-overview"].label.contains("Studio"))
    }

    private func useDirectOnly(turkish: Bool = false) throws {
        try pairDirect(turkish: turkish)
        button("direct-use").tap()
        menuButton(turkish ? "Yalnızca Direct" : "Direct Only").tap()
        // Chosen, it is used at once: the page stays while it connects anew.
        XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 14), app.debugDescription)
        homeTab("agents")
        openShellWorkspace()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 8), app.debugDescription)
    }

    /// A server of the computer, reached over Moonship Direct alone.
    func testDirectOnlyDevelopmentServer() throws {
        try useDirectOnly()
        openBrowser()
        _ = openServerPage()
        capture("Preview over Direct")
        _ = openNextStory()
        button("browser-close").tap()
    }

    // MARK: Screens

    /// A screen or window the test computer shares, as its list has it.
    private struct Screen {
        let id, kind, name, title: String
        var width: Int, height: Int

        static let display = Screen(
            id: "display-studio", kind: "display", name: "Studio Display", title: "", width: 2560, height: 1440)
        static let window = Screen(
            id: "window-notes", kind: "window", name: "Notes", title: "A day near the shore", width: 1280, height: 800)
        /// These two show the pattern `checkLivePattern` knows.
        static let page = Screen(
            id: "sample-web", kind: "browser", name: "Browser", title: "Orbit", width: 1280, height: 720)
        static let phone = Screen(
            id: "sample-sim", kind: "simulator", name: "Simulator", title: "Duo", width: 720, height: 1248)
        static let all = [display, window, page, phone]
    }

    /// The folder of the test computer's stand-in screens: its Moonship
    /// Direct reads what it shares from `screens.json` there, each time anew,
    /// and notes in `screens.log` what reached it. It shares no real screen.
    private func screensFolder() throws -> URL {
        guard let path = ProcessInfo.processInfo.environment["MS_TEST_SCREENS"] else {
            throw XCTSkip("Needs the test computer's own Moonship Direct (Scripts/direct-fixture.sh).")
        }
        return URL(filePath: path, directoryHint: .isDirectory)
    }

    private func share(_ screens: [Screen], state: String = "available", input: Bool = true) throws {
        let sources = screens.map {
            [
                "id": $0.id, "kind": $0.kind, "name": $0.name, "title": $0.title, "width": $0.width,
                "height": $0.height,
            ] as [String: Any]
        }
        let list: [String: Any] = ["state": state, "allowsInput": input, "sources": sources]
        try JSONSerialization.data(withJSONObject: list)
            .write(to: screensFolder().appending(path: "screens.json"), options: .atomic)
    }

    /// What reached the test computer so far, a message each.
    private func reached() throws -> [[String: Any]] {
        let log = try screensFolder().appending(path: "screens.log")
        guard let text = try? String(contentsOf: log, encoding: .utf8) else { return [] }
        return text.split(separator: "\n").compactMap {
            (try? JSONSerialization.jsonObject(with: Data($0.utf8))) as? [String: Any]
        }
    }

    /// The next message of a kind to reach it, after so many.
    @discardableResult
    private func waitForInput(_ kind: String, after count: Int) throws -> [String: Any] {
        let limit = ContinuousClock.now + .seconds(5)
        while ContinuousClock.now < limit {
            if let found = try reached().dropFirst(count).first(where: { $0["kind"] as? String == kind }) {
                return found
            }
            Thread.sleep(forTimeInterval: 0.1)
        }
        XCTFail("No \(kind) reached the computer: \(try reached().dropFirst(count))\n\(app.debugDescription)")
        return [:]
    }

    /// Screens of the test computer, from the session's "…", on a device
    /// that has a key of its Moonship Direct.
    private func startScreens(_ screens: [Screen] = Screen.all, turkish: Bool = false, arguments: [String] = [])
        throws
    {
        try share(screens)
        try start(turkish: turkish, arguments: ["-MoonshipTestDirect"] + arguments)
        sessionMenu().tap()
        let name = turkish ? "Ekranlar" : "Screens"
        scrollMenu(to: app.cells.buttons[name].firstMatch)
        menuButton(name).tap()
    }

    /// At the largest text the session's menu is higher than a Duo's screen.
    /// The finger stays on what is seen of it: beside that it would close it.
    /// The window is touched: a touch of the app goes to the folded screen.
    private func scrollMenu(to row: XCUIElement) {
        guard !(row.waitForExistence(timeout: 1.5) && row.isHittable) else { return }
        let first = NSPredicate(format: "label IN %@", ["Changes", "Değişiklikler"])
        let window = app.windows.firstMatch
        let seen = app.collectionViews.containing(first).firstMatch.frame.intersection(window.frame)
        let origin = window.coordinate(withNormalizedOffset: .zero)
        // Little by little: a long pull carries the row past the menu's top.
        let from = origin.withOffset(CGVector(dx: seen.midX, dy: seen.midY + 80))
        let to = origin.withOffset(CGVector(dx: seen.midX, dy: seen.midY - 80))
        for _ in 0..<6 where !(row.exists && row.isHittable) {
            from.press(forDuration: 0, thenDragTo: to)
            _ = row.waitForExistence(timeout: 1.5)
        }
    }

    private var liveCanvas: XCUIElement { app.descendants(matching: .any)["live-canvas"].firstMatch }

    /// Opens one from the list, and waits for its picture.
    private func watch(_ screen: Screen) {
        let row = app.buttons["live-source-" + screen.id].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 12), app.debugDescription)
        if !row.isHittable { presentedContent().swipeUp() }
        row.tap()
        XCTAssertTrue(liveCanvas.waitForExistence(timeout: 10), app.debugDescription)
        // Its size stands under its name, once the picture is there.
        let size = NSPredicate(format: "label CONTAINS ' × ' AND label CONTAINS 'fps'")
        XCTAssertTrue(app.staticTexts.matching(size).firstMatch.waitForExistence(timeout: 8), app.debugDescription)
    }

    private func takeControl() {
        let take = button("live-control")
        XCTAssertTrue(take.wait(for: \.isEnabled, toEqual: true, timeout: 8), app.debugDescription)
        take.tap()
        XCTAssertTrue(app.buttons["live-release"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertFalse(app.buttons["live-control"].exists)
    }

    /// From the viewer to the list, where that is not beside it. The way back
    /// of the session under it is found by the same name.
    private func backToScreens() {
        let list = app.collectionViews["live-list"].firstMatch
        if !list.exists { button(app.buttons["live-back"].firstMatch.exists ? "live-back" : "BackButton").tap() }
        XCTAssertTrue(list.waitForExistence(timeout: 5), app.debugDescription)
    }

    /// What the computer shares is listed in its groups and found by a
    /// word; one that is opened is seen, and the way back is the list again.
    func testScreensAreListedFoundAndWatched() throws {
        try startScreens()
        XCTAssertTrue(app.buttons["live-source-display-studio"].waitForExistence(timeout: 12), app.debugDescription)
        for screen in Screen.all { XCTAssertTrue(app.buttons["live-source-" + screen.id].exists, screen.id) }
        for group in ["Screens", "Windows", "Browser Pages", "Simulators"] {
            XCTAssertTrue(app.staticTexts[group].exists, group)
        }
        capture("Screens", fold: false)
        let search = app.searchFields["live-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 4), app.debugDescription)
        search.tap()
        search.typeText("nothing like it")
        let nothing = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'nothing like it'")).firstMatch
        XCTAssertTrue(nothing.waitForExistence(timeout: 4), app.debugDescription)
        capture("No matching screens", fold: false)
        search.buttons["Clear text"].firstMatch.tap()
        XCTAssertTrue(app.buttons["live-source-window-notes"].waitForExistence(timeout: 4), app.debugDescription)
        search.tap()
        search.typeText("shore")
        XCTAssertTrue(app.buttons["live-source-display-studio"].waitForNonExistence(timeout: 4), app.debugDescription)
        watch(.window)
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        XCTAssertTrue(app.navigationBars["Notes"].exists, app.debugDescription)
        capture("Watched window", fold: false)
        backToScreens()
        // What was found is still there, and the keyboard stays away.
        XCTAssertTrue(app.buttons["live-source-window-notes"].waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(app.buttons["live-source-display-studio"].exists, app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 2), app.debugDescription)
        // While a search is shown an iPhone's bar holds nothing else.
        let close = app.buttons["live-close"].firstMatch
        if !close.exists { app.navigationBars.buttons["Close"].firstMatch.tap() }
        XCTAssertTrue(close.waitForExistence(timeout: 4), app.debugDescription)
        button("live-close").tap()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 6), app.debugDescription)
    }

    /// A menu that is open stays open and in its place while the numbers
    /// under the title change, and each choice in it does what it says.
    func testTheViewersMenuStaysOpenAsItsNumbersChange() throws {
        try startScreens()
        watch(.page)
        try checkLivePattern(liveCanvas)
        for round in 0..<3 {
            sessionMenu().tap()
            let fill = menuButton("Fill Screen")
            let place = fill.frame
            for _ in 0..<10 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.23))
                XCTAssertTrue(fill.exists && fill.isHittable, app.debugDescription)
                XCTAssertEqual(fill.frame.midY, place.midY, accuracy: 2)
            }
            if round == 0 { capture("Viewer menu", fold: false) }
            fill.tap()
            XCTAssertTrue(fill.waitForNonExistence(timeout: 3), app.debugDescription)
        }
        capture("Filled", fold: false)
        // Only the picture, and one circle that brings the rest back.
        sessionMenu().tap()
        menuButton("Hide Controls").tap()
        let show = button("live-show")
        XCTAssertTrue(app.buttons["live-control"].waitForNonExistence(timeout: 3))
        XCTAssertFalse(app.navigationBars["Browser"].exists)
        // It stands at the foot, and where a finger takes it.
        let foot = show.frame
        show.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5)).press(
            forDuration: 0.08, thenDragTo: liveCanvas.coordinate(withNormalizedOffset: .init(dx: 0.18, dy: 0.3)),
            withVelocity: .slow, thenHoldForDuration: 0.08)
        XCTAssertTrue(show.isHittable, app.debugDescription)
        XCTAssertLessThan(show.frame.midX, liveCanvas.frame.midX)
        XCTAssertLessThan(show.frame.maxY, foot.minY)
        capture("Only the picture", fold: false)
        show.tap()
        XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 3), app.debugDescription)
        XCTAssertTrue(app.navigationBars["Browser"].exists)
        // A tap on the picture does the same, there and back.
        liveCanvas.tap()
        XCTAssertTrue(show.waitForExistence(timeout: 3), app.debugDescription)
        liveCanvas.tap()
        XCTAssertTrue(show.waitForNonExistence(timeout: 3), app.debugDescription)
    }

    /// At the largest text the numbers under the title are whole, on their one
    /// line between the bar's buttons, held upright or on its side, and after a
    /// fold. They keep their size as they change, and so does a menu that is open.
    func testTheNumbersAreWholeAtTheLargestText() throws {
        let device = XCUIDevice.shared
        defer { device.orientation = .portrait }
        try startScreens(arguments: [
            "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraExtraLarge.rawValue,
        ])
        watch(.display)
        let numbers = app.staticTexts["live-numbers"].firstMatch
        func checkNumbers() {
            let all = NSPredicate(format: "label MATCHES '[0-9]+ × [0-9]+ · [0-9]+ fps · [0-9]+ ms'")
            expectation(for: all, evaluatedWith: numbers)
            waitForExpectations(timeout: 8)
            let height = numbers.frame.height
            let beside = [sessionMenu(), app.buttons["BackButton"].firstMatch].filter(\.exists).map(\.frame)
            for _ in 0..<8 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.25))
                let place = numbers.frame
                XCTAssertEqual(place.height, height, accuracy: 0.5, numbers.label)
                XCTAssertTrue(app.windows.firstMatch.frame.contains(place), "\(numbers.label) \(place)")
                XCTAssertFalse(beside.contains { $0.intersects(place) }, "\(numbers.label) \(place) \(beside)")
            }
            XCTAssertLessThanOrEqual(numbers.frame.maxY, liveCanvas.frame.minY + 1)
        }
        checkNumbers()
        if capture("Numbers at the largest text") { checkNumbers() }
        sessionMenu().tap()
        let fill = menuButton("Fill Screen")
        for _ in 0..<10 {
            RunLoop.current.run(until: Date().addingTimeInterval(0.23))
            XCTAssertTrue(fill.exists && fill.isHittable, app.debugDescription)
        }
        fill.tap()
        XCTAssertTrue(fill.waitForNonExistence(timeout: 3), app.debugDescription)
        device.orientation = .landscapeLeft
        checkNumbers()
        captureDisplay("Numbers on its side")
    }

    /// Under control a tap, the pad, the Mac's keys and a written text reach
    /// the computer as they were meant, and the stop ends it.
    func testControlReachesTheComputer() throws {
        try startScreens()
        watch(.window)
        let picture = liveCanvas.frame
        takeControl()
        // The picture is not another size for it, where no list went away.
        if app.windows.firstMatch.frame.width < 600 {
            XCTAssertEqual(liveCanvas.frame.midY, picture.midY, accuracy: 1)
            XCTAssertEqual(liveCanvas.frame.height, picture.height, accuracy: 1)
        }
        var count = try reached().count
        liveCanvas.coordinate(withNormalizedOffset: .init(dx: 0.7, dy: 0.4)).tap()
        let click = try waitForInput("click", after: count)
        XCTAssertEqual(try XCTUnwrap(click["x"] as? Double), 0.7, accuracy: 0.03)
        XCTAssertEqual(try XCTUnwrap(click["y"] as? Double), 0.4, accuracy: 0.03)
        capture("Control", fold: false)

        // The pad: a finger moves the pointer there, and both clicks have a name.
        button("live-toggle-pad").tap()
        capture("Pointer menu", fold: false)
        menuButton("Trackpad").tap()
        let pad = app.descendants(matching: .any)["live-trackpad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(pad.frame.intersects(liveCanvas.frame))
        count = try reached().count
        pad.coordinate(withNormalizedOffset: .init(dx: 0.3, dy: 0.7)).press(
            forDuration: 0.03, thenDragTo: pad.coordinate(withNormalizedOffset: .init(dx: 0.7, dy: 0.3)))
        try waitForInput("move", after: count)
        button("live-pad-click").tap()
        try waitForInput("click", after: count)
        button("live-pad-right").tap()
        try waitForInput("alternateClick", after: count)
        capture("Trackpad", fold: false)
        button("live-toggle-pad").tap()
        menuButton("Direct Touch").tap()
        XCTAssertTrue(pad.waitForNonExistence(timeout: 4))

        // The Mac's keys; an arrow can be pressed again at once.
        count = try reached().count
        button("live-keys").tap()
        capture("Mac keys", fold: false)
        let down = menuButton("Down")
        down.tap()
        down.tap()
        menuButton("Return").tap()
        XCTAssertEqual(try waitForInput("key", after: count + 2)["key"] as? String, "enter")
        XCTAssertEqual(try reached().dropFirst(count).map { $0["key"] as? String }, ["down", "down", "enter"])

        // A text: Return makes a line in it, and it goes as it was written.
        button("live-keyboard").tap()
        let field = element("live-input")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["live-send"].isEnabled)
        count = try reached().count
        field.typeText("first line\nsecond ")
        capture("Text for the Mac", fold: false)
        button("live-send").tap()
        try waitForInput("type", after: count)
        XCTAssertEqual(
            try reached().dropFirst(count).compactMap { $0["text"] as? String }.joined(), "first line\nsecond ")
        XCTAssertTrue(app.buttons["live-send"].wait(for: \.isEnabled, toEqual: false, timeout: 4))
        // Not sent: it waits there until the field is opened again.
        field.typeText("kept")
        button("live-release").tap()
        XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 5))
        XCTAssertFalse(field.exists)
        takeControl()
        button("live-keyboard").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        waitForValue("kept", of: field)
    }

    /// Control ends with the picture it was taken on, which is said and goes
    /// on by itself; it ends as the app goes, and nothing stays pressed.
    func testControlEndsWithItsPicture() throws {
        try startScreens(arguments: ["-MoonshipCutVideo"])
        watch(.page)
        takeControl()
        sessionMenu().tap()
        menuButton("Interrupt Test Video").tap()
        let notice = app.staticTexts["live-notice"].firstMatch
        XCTAssertTrue(notice.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(notice.label, "Control ended with the picture.")
        XCTAssertFalse(app.buttons["live-release"].exists)
        XCTAssertFalse(liveCanvas.frame.intersects(notice.frame), app.debugDescription)
        capture("Control ended", fold: false)
        try checkLivePattern(liveCanvas)
        takeControl()
        XCTAssertTrue(notice.waitForNonExistence(timeout: 3))
        let count = try reached().count
        backgroundAndReturn()
        XCTAssertTrue(notice.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(app.buttons["live-release"].exists)
        XCTAssertEqual(try reached().count, count)
        let take = app.buttons["live-control"].firstMatch
        XCTAssertTrue(take.wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)
        button("live-notice-dismiss").tap()
        XCTAssertTrue(notice.waitForNonExistence(timeout: 3))
    }

    /// A window that is closed on the Mac is said to be, and is shown again
    /// as it comes back; made another size it is shown anew.
    func testAWindowClosesComesBackAndChangesItsSize() throws {
        try startScreens()
        watch(.window)
        try share([.display, .page, .phone])
        XCTAssertTrue(app.staticTexts["No longer open on the Mac"].waitForExistence(timeout: 12), app.debugDescription)
        capture("Closed on the Mac", fold: false)
        XCTAssertFalse(app.buttons["live-control"].exists)
        try share(Screen.all)
        let take = app.buttons["live-control"].firstMatch
        XCTAssertTrue(take.waitForExistence(timeout: 12), app.debugDescription)
        takeControl()
        let shape = liveCanvas.frame.width / liveCanvas.frame.height
        XCTAssertEqual(shape, 1.6, accuracy: 0.05)
        var taller = Screen.window
        (taller.width, taller.height) = (900, 1100)
        try share([.display, taller, .page, .phone])
        liveCanvas.tap()
        let notice = app.staticTexts["live-notice"].firstMatch
        XCTAssertTrue(notice.waitForExistence(timeout: 6), app.debugDescription)
        let changed = expectation(
            for: NSPredicate(format: "label == %@", "The window changed size. Take control again."),
            evaluatedWith: notice)
        wait(for: [changed], timeout: 6)
        XCTAssertTrue(take.wait(for: \.isEnabled, toEqual: true, timeout: 8), app.debugDescription)
        XCTAssertEqual(liveCanvas.frame.width / liveCanvas.frame.height, 900.0 / 1100, accuracy: 0.05)
        takeControl()
        let count = try reached().count
        liveCanvas.tap()
        try waitForInput("click", after: count)
    }

    /// Where macOS has not allowed it the page says where that is done, and
    /// the screens stand there by themselves once it is.
    func testScreensComeByThemselvesOnceTheyAreAllowed() throws {
        try share([], state: "permission")
        try start(arguments: ["-MoonshipTestDirect"])
        sessionMenu().tap()
        menuButton("Screens").tap()
        XCTAssertTrue(app.staticTexts["Screen permission needed"].waitForExistence(timeout: 12), app.debugDescription)
        capture("Screen permission", fold: false)
        try share(Screen.all)
        XCTAssertTrue(app.buttons["live-source-window-notes"].waitForExistence(timeout: 12), app.debugDescription)
        // Taken back while one is watched.
        watch(.window)
        try share([], state: "permission")
        XCTAssertTrue(app.staticTexts["Screen permission needed"].waitForExistence(timeout: 12), app.debugDescription)
        try share(Screen.all)
        XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 12), app.debugDescription)
    }

    /// What the test computer's Moonship Direct does wrong from now on:
    /// `silent`, it answers nobody; `broken`, it hands over no picture.
    private func misbehave(_ fault: String?) throws {
        let file = try screensFolder().appending(path: "screens.fault")
        if let fault {
            try Data(fault.utf8).write(to: file, options: .atomic)
        } else {
            try? FileManager.default.removeItem(at: file)
        }
    }

    /// A page with nothing to see leads on: to the computer's code, to
    /// another window, to a picture that stopped, and to a computer that did
    /// not answer.
    func testAPageWithNothingToSeeLeadsOn() throws {
        defer { try? misbehave(nil) }
        try share(Screen.all)
        try start()
        sessionMenu().tap()
        menuButton("Screens").tap()
        let scan = app.buttons["live-scan"].firstMatch
        XCTAssertTrue(scan.waitForExistence(timeout: 12), app.debugDescription)
        scan.tap()
        // A simulator has no camera: that step is a code's field there.
        XCTAssertTrue(app.navigationBars["Enter a Code"].waitForExistence(timeout: 5), app.debugDescription)
        capture("A code, from Screens", fold: false)
        let close = app.buttons.matching(NSPredicate(format: "label == 'Close'"))
        try XCTUnwrap(close.allElementsBoundByIndex.last { $0.isHittable }, app.debugDescription).tap()
        XCTAssertTrue(scan.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)

        try misbehave("broken")
        try startScreens()
        let row = app.buttons["live-source-window-notes"].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 12), app.debugDescription)
        row.tap()
        let resume = app.buttons["live-resume"].firstMatch
        XCTAssertTrue(resume.waitForExistence(timeout: 20), app.debugDescription)
        capture("Live view stopped", fold: false)
        // Beside the list there is no need of a way to it.
        let list = app.collectionViews["live-list"].firstMatch
        XCTAssertNotEqual(list.exists, app.buttons["live-another"].exists, app.debugDescription)
        if !list.exists {
            button("live-another").tap()
            XCTAssertTrue(row.waitForExistence(timeout: 5), app.debugDescription)
            row.tap()
            XCTAssertTrue(resume.waitForExistence(timeout: 20), app.debugDescription)
        }
        try misbehave(nil)
        resume.tap()
        let take = app.buttons["live-control"].firstMatch
        XCTAssertTrue(take.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(take.wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)

        try misbehave("silent")
        try startScreens()
        let again = app.buttons["live-again"].firstMatch
        XCTAssertTrue(again.waitForExistence(timeout: 20), app.debugDescription)
        capture("Did not answer", fold: false)
        // It is seen that it is asked again, and what it says then.
        again.tap()
        XCTAssertTrue(again.waitForNonExistence(timeout: 2), app.debugDescription)
        XCTAssertTrue(again.waitForExistence(timeout: 12), app.debugDescription)
        try misbehave(nil)
        again.tap()
        XCTAssertTrue(row.waitForExistence(timeout: 8), app.debugDescription)
    }

    /// While the computer is out of reach, or on the way to it, the page says
    /// so and can be left.
    func testScreensCanBeLeftWhileTheComputerIsOutOfReach() throws {
        continueAfterFailure = false
        for (state, words) in [("offline", "is not connected"), ("connecting", "Connecting to")] {
            app.launchArguments = [
                "-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US", "-MoonshipTestDirect",
                "-MoonshipTestOpen", "net:\(state),sheet:screens,wait:3000",
            ]
            let close = app.buttons["live-close"].firstMatch
            launch(for: close)
            XCTAssertTrue(close.waitForExistence(timeout: 20), app.debugDescription)
            // The session under it has a line that says the same.
            let said = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", words))
            XCTAssertTrue(said.allElementsBoundByIndex.contains(where: \.isHittable), app.debugDescription)
            capture("Screens \(state)", fold: false)
            button("live-close").tap()
            XCTAssertTrue(close.waitForNonExistence(timeout: 4), app.debugDescription)
        }
    }

    /// Folded, opened and turned while a window is controlled, the control,
    /// the pad and a text that is being written are as they were.
    func testControlStaysThroughAFoldAndATurn() throws {
        let device = XCUIDevice.shared
        let initial = device.orientation
        defer {
            device.orientation =
                [.portrait, .portraitUpsideDown, .landscapeLeft, .landscapeRight].contains(initial)
                ? initial : .portrait
        }
        try startScreens()
        watch(.window)
        takeControl()
        let release = app.buttons["live-release"].firstMatch
        capture("Fold under control")
        XCTAssertTrue(release.isHittable, app.debugDescription)
        button("live-toggle-pad").tap()
        menuButton("Trackpad").tap()
        let pad = app.descendants(matching: .any)["live-trackpad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 5), app.debugDescription)
        capture("Fold with the pad")
        XCTAssertTrue(pad.isHittable && release.isHittable, app.debugDescription)
        button("live-keyboard").tap()
        let field = element("live-input")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(pad.exists)
        field.typeText("preview")
        capture("Fold with a text")
        waitForValue("preview", of: field)
        XCTAssertTrue(release.isHittable, app.debugDescription)
        device.orientation = .landscapeLeft
        XCTAssertTrue(release.wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        waitForValue("preview", of: field)
        captureDisplay("Text on its side")
        XCTAssertGreaterThan(liveCanvas.frame.height, 50)
        // The row stands whole over the keyboard, however little that leaves.
        let keyboard = app.keyboards.firstMatch
        if keyboard.exists { XCTAssertLessThanOrEqual(release.frame.maxY, keyboard.frame.minY, app.debugDescription) }
        XCTAssertFalse(liveCanvas.frame.intersects(field.frame), app.debugDescription)
        let count = try reached().count
        button("live-send").tap()
        XCTAssertEqual(try waitForInput("type", after: count)["text"] as? String, "preview")
        device.orientation = .portrait
        XCTAssertTrue(release.wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        release.tap()
        XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Paired with a yes that stands by its button, measured, and let go
    /// again on the computer too: all on one page, which stays.
    func testDirectPairingAndRevocation() throws {
        try pairDirect()
        XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 14), app.debugDescription)
        XCTAssertTrue(cardRow("direct-status", says: "Paired"), app.debugDescription)
        capture("Direct transport")
        visibleButton("direct-check").tap()
        XCTAssertTrue(cardRow("direct-check", says: " ms"), app.debugDescription)
        capture("Direct measurement")
        visibleButton("direct-remove").tap()
        let revoke = questionButton("direct-remove-now", "Revoke on Mac")
        XCTAssertTrue(revoke.waitForExistence(timeout: 4), app.debugDescription)
        capture("Remove the pairing", fold: false)
        revoke.tap()
        XCTAssertTrue(app.buttons["direct-pair"].firstMatch.waitForExistence(timeout: 14), app.debugDescription)
        XCTAssertTrue(cardRow("direct-status", says: "Not paired"), app.debugDescription)
        XCTAssertFalse(app.buttons["direct-remove"].exists)
    }

    /// The computer says where the road finds it (ADR-0087), and the work goes
    /// over to that by itself. It goes on after nothing answers there over SSH
    /// any more and after the app was away, and is there again once the app
    /// was started anew (MS_TEST_LINK=PROGRAM).
    func testTheRoadCarriesTheWorkAndNobodyMissesSSH() throws {
        let folder = try XCTUnwrap(ProcessInfo.processInfo.environment["MS_TEST_ROAD"])
        try start(arguments: ["-MoonshipTestRoad"])
        connectSimulatedKeyboard()
        directSettings()
        XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 14), app.debugDescription)
        XCTAssertTrue(cardRow("direct-status", says: "On"), app.debugDescription)
        visibleButton("direct-check").tap()
        XCTAssertTrue(cardRow("direct-check", says: " ms"), app.debugDescription)
        capture("Over the road")
        homeTab("agents")
        openShellWorkspace()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        /// The shell says it, and not only the command that is typed.
        func answers(_ number: Int) {
            button("keyboard").tap()
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5), app.debugDescription)
            app.typeText("echo road-$((\(number)+1))\n")
            let shown = NSPredicate(format: "value CONTAINS %@", "road-\(number + 1)")
            wait(for: [expectation(for: shown, evaluatedWith: grid)], timeout: 8)
            button("keyboard").tap()
        }
        answers(41)
        let server = try XCTUnwrap(
            pid_t(String(contentsOfFile: folder + "/pid", encoding: .utf8).trimmingCharacters(in: .newlines)))
        XCTAssertEqual(kill(server, SIGTERM), 0)
        answers(51)
        XCUIDevice.shared.press(.home)
        Thread.sleep(forTimeInterval: 6)
        app.activate()
        XCTAssertTrue(button("keyboard").wait(for: \.isEnabled, toEqual: true, timeout: 8), app.debugDescription)
        answers(61)
        app.terminate()
        try start(arguments: ["-MoonshipTestRoad"])
        answers(71)
        directSettings()
        XCTAssertTrue(cardRow("transport-status", says: "QUIC"), app.debugDescription)
    }

    /// A second connection is kept ready from the computer's page alone, and
    /// the Terminal in front goes on as it was.
    func testStandbyWithoutEndingMyTerminal() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let shown = try XCTUnwrap(grid.value as? String)
        connectSimulatedKeyboard()
        openComputer()
        let toggle = app.switches["live-standby"].firstMatch
        for _ in 0..<4 where !toggle.exists || !toggle.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(toggle.isHittable, app.debugDescription)
        waitForValue("0", of: toggle)
        let handle = toggle.coordinate(withNormalizedOffset: .init(dx: 0.91, dy: 0.5))
        handle.tap()
        waitForValue("1", of: toggle)
        visibleButton("diagnostics").tap()
        XCTAssertTrue(cardRow("standby-status", says: "Ready"), app.debugDescription)
        capture("Standby ready")
        button("BackButton").tap()
        XCTAssertTrue(toggle.waitForExistence(timeout: 5))
        handle.tap()
        waitForValue("0", of: toggle)
        visibleButton("diagnostics").tap()
        XCTAssertTrue(element("diagnostics-page").waitForExistence(timeout: 5))
        XCTAssertFalse(element("standby-status").exists)
        homeTab("agents")
        openShellWorkspace()
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        XCTAssertEqual(grid.value as? String, shown)
        XCTAssertTrue(button("keyboard").isEnabled)
    }

    /// A project's name leads to the conversation that was in front there last,
    /// and starts nothing. The page of its new work is in its menu: the
    /// Terminals of its folder that have no row stand on it, each a press away.
    /// Sent without a word, one more is there (MS_TEST_PROJECTS=1).
    func testAProjectsNameLeadsToItsConversationAndItsMenuToNewWork() throws {
        try startProjectFixture(list: true)
        let tabs = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'"))
        for agent in ["2", "3", "2"] {
            button("agent-row-" + agent).tap()
            XCTAssertTrue(element("terminal-canvas-" + agent).waitForExistence(timeout: 8), app.debugDescription)
            // Its computer tells when it was looked at.
            sleep(2)
            showList()
            button("workspace-row-Projects").tap()
            let canvas = element("terminal-canvas-" + agent)
            XCTAssertTrue(canvas.waitForExistence(timeout: 8) && canvas.isSelected, app.debugDescription)
            XCTAssertEqual(tabs.count, 3, app.debugDescription)
            showList()
        }
        let open = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'new-workspace-open-'"))
        openPage(of: "Projects")
        XCTAssertTrue(open.firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        // The two agents at work there have rows of their own in the list.
        XCTAssertEqual(open.count, 1, app.debugDescription)
        button("new-workspace-open-1").tap()
        let canvas = element("terminal-canvas-1")
        XCTAssertTrue(canvas.waitForExistence(timeout: 5) && canvas.isSelected, app.debugDescription)
        let known = openTabs()
        showList()
        openPage(of: "Projects")
        workspacePlace("folder").tap()
        capture("A project's page", fold: false)
        button("start-workspace").tap()
        XCTAssertTrue(element("new-workspace-task").waitForNonExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(waitForTab(besides: known, timeout: 15), app.debugDescription)
        showList()
        openPage(of: "Projects")
        XCTAssertEqual(open.count, 2, app.debugDescription)
    }

    /// The places, the agent, its form and the field are in sight over the
    /// keyboard; a new branch is named after the words, and a second press
    /// on it asks from which one (MS_TEST_PROJECTS=1, MS_TEST_PROFILES=1).
    func testTheChoicesOfNewWorkStayInSightOverTheKeyboard() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["MS_TEST_PROFILES"] == "1")
        try startProjectFixture(list: true)
        let field = newWork()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        let (folder, branch) = (workspacePlace("folder"), workspacePlace("branch"))
        let all = [folder, branch, element("new-workspace-agent"), workspaceForm("Chat"), workspaceForm("Terminal"), field]
        func inSight() {
            let keys = app.keyboards.firstMatch.frame
            for one in all {
                XCTAssertTrue(one.isHittable && one.frame.maxY <= keys.minY, one.debugDescription)
            }
        }
        inSight()
        onANewBranch()
        field.typeText("Mend the lock")
        XCTAssertTrue(holds(branch, "mend-the-lock") || branch.label.contains("mend-the-lock"), branch.debugDescription)
        inSight()
        capture("New work over the keyboard", fold: false)
        // One account is signed out and one used up, which is said over them.
        let agent = element("new-workspace-agent")
        for account in ["Claude Code · Work", "Codex", "Claude Code"] {
            agent.tap()
            menuButton(account).tap()
            XCTAssertTrue(holds(agent, account), app.debugDescription)
            capture("New work over the keyboard, " + account, fold: false)
            inSight()
            tapUnderTheTitle()
            let open = app.buttons["new-workspace-open-1"].firstMatch
            XCTAssertTrue(open.waitForExistence(timeout: 4) && open.isHittable, app.debugDescription)
            field.tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        }
        folder.tap()
        XCTAssertTrue(folder.isSelected && !branch.isSelected, app.debugDescription)
        // Chosen first, asked only then.
        branch.tap()
        XCTAssertTrue(branch.isSelected, app.debugDescription)
        let main = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'main'")).firstMatch
        XCTAssertFalse(main.waitForExistence(timeout: 1), app.debugDescription)
        branch.tap()
        XCTAssertTrue(main.waitForExistence(timeout: 5), app.debugDescription)
        main.tap()
        XCTAssertTrue(holds(field, "Mend the lock"), app.debugDescription)
    }

    /// A phone on its side has one line over its keyboard for where the work goes and who does it,
    /// and the field under that.
    func testTheChoicesOfNewWorkStandOverTheKeyboardOfAPhoneOnItsSide() throws {
        try XCTSkipUnless(ProcessInfo.processInfo.environment["MS_TEST_PROFILES"] == "1")
        try startProjectFixture(list: true)
        try XCTSkipIf(app.windows.firstMatch.frame.width < 390, "The smallest phones have room for the field alone there.")
        let device = XCUIDevice.shared
        defer { device.orientation = .portrait }
        let field = newWork()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        device.orientation = .landscapeLeft
        let onItsSide = NSPredicate { [app] _, _ in
            app.windows.firstMatch.frame.width > app.windows.firstMatch.frame.height
        }
        let turned = XCTWaiter().wait(for: [expectation(for: onItsSide, evaluatedWith: app)], timeout: 5)
        try XCTSkipIf(turned != .completed, "A Duo's cover stays upright.")
        try XCTSkipIf(
            app.windows.firstMatch.frame.width > 900 && app.windows.firstMatch.frame.height < 450,
            "Beside the list the page of the largest phones is too narrow for one line, and too low for two.")
        let all = [
            workspacePlace("folder"), workspacePlace("branch"), element("new-workspace-agent"), workspaceForm("Chat"),
            workspaceForm("Terminal"), field,
        ]
        let sight = NSPredicate { [app] _, _ in
            let keys = app.keyboards.firstMatch.frame
            return all.allSatisfy { $0.exists && $0.isHittable && $0.frame.maxY <= keys.minY }
        }
        let seen = XCTWaiter().wait(for: [expectation(for: sight, evaluatedWith: app)], timeout: 8)
        XCTAssertEqual(seen, .completed, app.debugDescription)
        captureDisplay("New work on its side")
        workspacePlace("branch").tap()
        XCTAssertTrue(workspacePlace("branch").isSelected && !workspacePlace("folder").isSelected, app.debugDescription)
        field.typeText("Mend the lock")
        XCTAssertTrue(holds(field, "Mend the lock"), app.debugDescription)
        captureDisplay("New work on its side, written")
    }

    /// A new Terminal opens in the workspace's folder, also from a shell that went elsewhere.
    func testNewTerminalKeepsWorkspaceAfterChangingDirectory() throws {
        try start()
        let source = try newTestTerminal()
        // Short output stays on one line even if the fixture's home wraps.
        let folder = "basename \"$PWD\" | tr a-z A-Z\n"
        func run(_ words: String, in canvas: XCUIElement, until said: String) {
            button("keyboard").tap()
            XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
            app.typeText(words)
            let told = NSPredicate(format: "value CONTAINS %@", said)
            wait(for: [expectation(for: told, evaluatedWith: canvas)], timeout: 6)
            button("keyboard").tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
        }
        run("cd ../Sketchbook && " + folder, in: source, until: "SKETCHBOOK")
        newTab("Terminal")
        XCTAssertTrue(source.waitForNonExistence(timeout: 8), app.debugDescription)
        let other = try waitForTestTerminal(timeout: 6)
        run(folder, in: other, until: "PROJECTS")
        endTestTerminal(other, immediately: true)
        tapTab(source.identifier.replacingOccurrences(of: "terminal-canvas-", with: "workspace-tab-"))
        XCTAssertTrue(source.waitForExistence(timeout: 5), app.debugDescription)
        endTestTerminal(source, immediately: true)
    }

    private func startProjectFixture(
        turkish: Bool = false, large: Bool = false, list: Bool = false, arguments: [String] = []
    ) throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "1" else {
            throw XCTSkip("Use the isolated projects fixture (MS_TEST_PROJECTS=1).")
        }
        try start(turkish: turkish, large: large, list: list, arguments: arguments)
    }

    /// What one agent asks another is read and answered in its tab, as in a
    /// chat. Words begun before another answer came go once the person says so.
    func testATabOfTwoAgentsIsReadAndAnswered() throws {
        try startProjectFixture()
        func type(_ command: String) {
            if !app.keyboards.firstMatch.exists { button("keyboard").tap() }
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
            app.typeText(command + "\n")
        }
        func said(_ words: String) -> XCUIElement { app.staticTexts["orbit-check said, " + words].firstMatch }
        type("moonship ask --tab --async orbit-check 'Ask for a color'")
        openTab("orbit-check @")
        XCTAssertTrue(said("Which color?").waitForExistence(timeout: 10), app.debugDescription)
        capture("An agent waits for an answer", fold: false)
        let field = element("conversation-reply")
        let send = button("conversation-send")
        XCTAssertFalse(send.isEnabled)
        field.tap()
        field.typeText("Teal")
        send.tap()
        XCTAssertTrue(said("Moonship • ask • Teal").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts["You said, Teal"].exists)
        capture("The answer it was given", fold: false)

        // The other agent asks again while something is being written here.
        field.typeText("Keep this draft")
        // Over the keyboard a Duo's cover has no room for the tabs: a pull
        // on what was said puts it away.
        if !element("workspace-tabs").exists {
            let window = app.windows.firstMatch
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.35)).press(
                forDuration: 0.05,
                thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.98)))
            XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 3), app.debugDescription)
        }
        let tab = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS 'orbit-check @'")
        ).firstMatch.identifier
        let number = tab.replacingOccurrences(of: "workspace-tab-", with: "")
        tapTab("workspace-tab-1")
        type("moonship ask --async @\(number) 'Review another option'")
        openTab("orbit-check @")
        XCTAssertTrue(
            said("Moonship • ask • Review another option").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(element("conversation-moved").waitForExistence(timeout: 4))
        XCTAssertEqual(field.value as? String, "Keep this draft")
        XCTAssertFalse(send.isEnabled)
        capture("Answered while one wrote", fold: false)
        button("conversation-use").tap()
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        send.tap()
        XCTAssertTrue(said("Moonship • ask • Keep this draft").waitForExistence(timeout: 10), app.debugDescription)

        // Its Terminal is a press away, and so is the way back.
        button("change-form").tap()
        XCTAssertTrue(element("terminal-canvas-" + number).waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(field.exists)
        button("change-form").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
    }

    private func visibleButton(_ identifier: String) -> XCUIElement {
        let target = app.buttons[identifier].firstMatch
        for _ in 0..<6 where !target.exists || !target.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(target.isHittable, identifier + " " + app.debugDescription)
        return target
    }

    /// What is folded on the page of an address stands open. It does from the
    /// beginning for a computer that is reached otherwise than most are.
    private func openAddressDetails() {
        let fold = visibleButton("address-details")
        if fold.value as? String == "Collapsed" { fold.tap() }
    }

    /// Scrolls a form until a row of it stands whole over the button at its
    /// foot, which has the touch where one lies over the other. With the
    /// keyboard up little of the form is left to take hold of.
    private func raise(_ row: XCUIElement, over foot: XCUIElement) {
        for _ in 0..<6 where !row.exists || row.frame.maxY > foot.frame.minY - 4 {
            let from = foot.coordinate(withNormalizedOffset: .init(dx: 0.2, dy: 0)).withOffset(.init(dx: 0, dy: -24))
            from.press(
                forDuration: 0.05, thenDragTo: from.withOffset(.init(dx: 0, dy: -90)), withVelocity: .slow,
                thenHoldForDuration: 0.1)
        }
        XCTAssertTrue(row.exists && row.frame.maxY <= foot.frame.minY, app.debugDescription)
    }

    /// It stands on the page in front, which is scrolled down to it: a list
    /// makes only the rows that are in sight.
    private func scrolled(to element: XCUIElement) -> Bool {
        guard !element.waitForExistence(timeout: 4) else { return true }
        for _ in 0..<6 where !element.exists { presentedContent().swipeUp(velocity: .slow) }
        return element.exists
    }

    /// The whole of a button is in sight over the keyboard. The keyboard's own
    /// frame begins at its keys: what stands over them, a margin and at times
    /// a bar of suggestions, is of its ground.
    private func assertAboveKeyboard(_ control: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        let (keyboard, ground) = (app.keyboards.firstMatch, app.otherElements["inputView"].firstMatch)
        XCTAssertTrue(control.waitForExistence(timeout: 4), file: file, line: line)
        let covers = [keyboard, ground].filter { $0.exists && !$0.frame.isEmpty }.map(\.frame.minY)
        let edge = covers.min() ?? app.frame.maxY
        XCTAssertGreaterThanOrEqual(control.frame.height, 44, file: file, line: line)
        XCTAssertLessThanOrEqual(control.frame.maxY, edge - 4, file: file, line: line)
    }

    /// A page's main button stands in the middle of its cards, one of which holds `field`.
    private func assertInTheMiddle(
        _ control: XCUIElement, of field: String, file: StaticString = #filePath, line: UInt = #line
    ) {
        let card = app.cells.containing(.any, identifier: field).firstMatch
        XCTAssertTrue(card.exists, app.debugDescription, file: file, line: line)
        XCTAssertEqual(control.frame.midX, card.frame.midX, accuracy: 1, file: file, line: line)
    }

    func testScanDirectWithoutSSH() throws {
        let environment = ProcessInfo.processInfo.environment
        guard let raw = environment["MS_TEST_CARD"], let request = environment["MS_POSTURE_REQUEST"] else {
            throw XCTSkip("Run with MS_TEST_INVITATION=1 on an isolated Duo simulator.")
        }
        let card = try XCTUnwrap(JSONSerialization.jsonObject(with: Data(raw.utf8)) as? [String: Any])
        continueAfterFailure = false
        XCTAssertEqual(card["host"] as? String, "127.0.0.1")
        XCTAssertEqual(card["version"] as? Int, 2)
        XCTAssertFalse(request.contains("/"))
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        // A simulator has no camera: the code is written there.
        visibleButton("welcome-pair").tap()
        let text = app.descendants(matching: .any)["pair-input"].firstMatch
        XCTAssertTrue(text.waitForExistence(timeout: 4))
        text.tap()
        // Exercise the normal import path with the QR payload from Vision.
        app.typeText(raw)
        visibleButton("pair-review").tap()
        let proceed = visibleButton("pair-continue")
        XCTAssertTrue(app.staticTexts["pair-destination"].firstMatch.label.contains("alex@127.0.0.1"))
        capture("Check Direct computer")
        proceed.tap()
        let identity = app.staticTexts["pair-code"].firstMatch
        XCTAssertTrue(identity.waitForExistence(timeout: 8), app.debugDescription)
        let code = identity.label.filter(\.isNumber)
        XCTAssertEqual(code.count, 6)
        XCTAssertTrue(identity.isHittable)
        try Data(code.utf8).write(to: URL.temporaryDirectory.appending(path: request + ".code"), options: .atomic)
        capture("Confirm Direct code")
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertFalse(app.secureTextFields["ssh-password"].exists)
        XCTAssertTrue(app.descendants(matching: .any)["workspace-tabs"].firstMatch.exists)
        capture("Terminal without SSH")
        connectSimulatedKeyboard()
        directSettings()
        XCTAssertTrue(cardRow("transport-status", says: "QUIC"), app.debugDescription)
        // Without a sign-in there is nothing else to choose.
        XCTAssertFalse(element("direct-use").exists)
        capture("Verified QR connection")
        homeTab("agents")
        backToList()
    }

    func testFirstSignInPrefersDirect() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestFirstSignIn", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        launch(for: app.buttons["keyboard"].firstMatch)
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        connectSimulatedKeyboard()
        directSettings()
        XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 14), app.debugDescription)
        XCTAssertTrue(cardRow("direct-use", says: "Automatic"), app.debugDescription)
        capture("First login prefers Direct")
    }

    /// A computer that is paired goes over to Direct while the page that says
    /// how it is reached is read, though no Terminal was in front.
    func testDirectIsTakenWhileItsPageIsRead() throws {
        startAt("more:computers/computer/direct", extra: ["-MoonshipTestFirstSignIn"])
        XCTAssertTrue(app.navigationBars["Details"].waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(cardRow("transport-status", says: "QUIC", timeout: 14), app.debugDescription)
        capture("Direct, taken while its page is read", fold: false)
        // The Terminal that comes in front then is alive.
        homeTab("agents")
        let keys = app.buttons["keyboard"].firstMatch
        XCTAssertTrue(keys.waitForExistence(timeout: 8) && keys.isEnabled, app.debugDescription)
    }

    func testPairingReviewAndInvalidCodeRecovery() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR",
        ]
        app.launch()
        let pair = visibleButton("welcome-pair")
        XCTAssertEqual(pair.label, "Kod Tara")
        capture("Pair welcome")
        pair.tap()
        let input = app.descendants(matching: .any)["pair-input"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 6))
        capture("Pair options")
        input.tap()
        app.typeText("bad-code")
        let review = visibleButton("pair-review")
        XCTAssertTrue(input.isHittable, app.debugDescription)
        XCTAssertLessThanOrEqual(input.frame.minY + 30, review.frame.minY)
        XCTAssertGreaterThanOrEqual(input.frame.minY, app.frame.minY)
        assertAboveKeyboard(review)
        capture("Pair keyboard")
        review.tap()
        let issue = app.staticTexts["pair-error"].firstMatch
        XCTAssertTrue(issue.waitForExistence(timeout: 5), app.debugDescription)
        assertAboveKeyboard(review)
        XCTAssertTrue(issue.isHittable, app.debugDescription)
        XCTAssertTrue(button("pair-clear").isHittable)
        capture("Pair invalid")
        button("pair-clear").tap()
        XCTAssertFalse(review.isEnabled)
        XCTAssertTrue(input.waitForExistence(timeout: 6))
        input.tap()
        let key = "SHA256:" + String(repeating: "A", count: 43)
        let card =
            #"{"version":1,"name":"Studio","endpoint":{"host":"192.0.2.15","port":22,"user":"alex","fingerprints":["\#(key)"]}}"#
        app.typeText(card)
        assertAboveKeyboard(review)
        review.tap()
        let proceed = visibleButton("pair-continue")
        XCTAssertTrue(app.staticTexts["pair-destination"].firstMatch.exists)
        capture("Pair review")
        proceed.tap()
        XCTAssertTrue(app.buttons["submit-ssh"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        assertAboveKeyboard(button("submit-ssh"))
        capture("Pair sign in")
    }

    /// A new phone has all four ways on its first page. Each leads to a step of
    /// the same name, and the way out of it back to that page.
    func testTheFourWaysToAddAComputer() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-MoonshipTestCamera", "ready", "-MoonshipTestNearby",
            "+Studio,*Mac mini,Atlas", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        XCTAssertTrue(app.buttons["welcome-pair"].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        // Where it comes from, for a computer that has none yet.
        XCTAssertTrue(element("welcome-source").label.contains("github.com/burakgon/moonship"), app.debugDescription)
        capture("First page")
        for (row, name, part) in [
            ("welcome-pair", "Scan a Code", "pair-camera"), ("welcome-code", "Enter a Code", "pair-input"),
            ("discover-computers", "Find One Nearby", "nearby-Atlas"),
            ("add-first-computer", "Enter an Address", "computer-address"),
        ] {
            let way = visibleButton(row)
            XCTAssertEqual(way.label, name)
            XCTAssertGreaterThanOrEqual(way.frame.height, 44)
            way.tap()
            let step = app.navigationBars[name]
            XCTAssertTrue(step.waitForExistence(timeout: 5), app.debugDescription)
            XCTAssertTrue(element(part).waitForExistence(timeout: 5), app.debugDescription)
            // One paste button, where a code is taken.
            XCTAssertEqual(element("pair-clipboard").exists, part.hasPrefix("pair-"), name)
            capture(name)
            button("Close").tap()
            XCTAssertTrue(step.waitForNonExistence(timeout: 5), app.debugDescription)
        }
        XCTAssertTrue(button("welcome-settings").isHittable)
    }

    /// The same four in the menu of the computers, whose page stays behind.
    func testTheWaysToAddAComputerInTheMenuOfTheOthers() throws {
        try startWithSavedComputers(large: false)
        for (item, name) in [
            // A simulator has no camera: that step is a code's field there.
            ("Scan a Code", "Enter a Code"), ("Enter a Code", "Enter a Code"),
            ("Find One Nearby", "Find One Nearby"), ("Enter an Address", "Enter an Address"),
        ] {
            button("add-computer").tap()
            menuButton(item).tap()
            let step = app.navigationBars[name]
            XCTAssertTrue(step.waitForExistence(timeout: 5), app.debugDescription)
            button("Close").tap()
            XCTAssertTrue(step.waitForNonExistence(timeout: 5), app.debugDescription)
            XCTAssertTrue(element("computers-page").exists, "The person stays where they are")
        }
    }

    /// A code that was copied is pasted by the system's own button. Nothing is
    /// added by looking at what it says, and after the way back it is still
    /// there.
    func testACodeThatWasPastedIsReviewedAndLeft() throws {
        let key = "SHA256:" + String(repeating: "A", count: 43)
        UIPasteboard.general.string =
            #"{"version":1,"name":"Studio","endpoint":{"host":"192.0.2.15","port":22,"user":"alex","fingerprints":["\#(key)"]}}"#
        startAt("sheet:code", extra: ["-MoonshipBlank"])
        let paste = element("pair-clipboard")
        XCTAssertTrue(paste.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(button("pair-review").isEnabled)
        paste.tap()
        XCTAssertTrue(app.navigationBars["Review Computer"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertEqual(app.staticTexts["pair-destination"].firstMatch.label, "alex@192.0.2.15")
        capture("A pasted code")
        button("BackButton").tap()
        XCTAssertTrue(app.navigationBars["Enter a Code"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button("pair-review").isEnabled)
        button("Close").tap()
        XCTAssertTrue(app.navigationBars["Enter a Code"].waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button("welcome-pair").isHittable)
        XCTAssertFalse(app.buttons["welcome-computer"].exists)
    }

    /// The digits stand there while the computer is waited for. Who goes back
    /// from them has given the code up, and is told so.
    func testTheWayBackFromTheSixDigitsGivesTheCodeUp() throws {
        startAt("sheet:digits", extra: ["-MoonshipBlank"])
        let digits = app.staticTexts["pair-code"].firstMatch
        XCTAssertTrue(digits.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(digits.label.filter(\.isNumber), "482913")
        XCTAssertTrue(element("pair-waiting").exists, app.debugDescription)
        capture("Six digits")
        button("BackButton").tap()
        XCTAssertTrue(element("pair-spent").waitForExistence(timeout: 5), app.debugDescription)
        let next = button("pair-continue")
        XCTAssertEqual(next.label, "Use Another Code")
        next.tap()
        XCTAssertTrue(app.navigationBars["Enter a Code"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(button("pair-review").isEnabled)
    }

    /// A computer that was sent to this phone is asked about. Closed it waits
    /// in a line; refused, it is gone.
    func testAComputerThatWasSentWaitsForAnAnswer() throws {
        startAt("sheet:sent", extra: ["-MoonshipBlank"])
        let review = app.navigationBars["Review Computer"]
        XCTAssertTrue(review.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(button("pair-continue").label, "Connect")
        capture("A computer that was sent")
        button("Close").tap()
        XCTAssertTrue(review.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(said("“Studio” was sent to this phone").exists, app.debugDescription)
        XCTAssertFalse(app.buttons["welcome-computer"].exists)
        capture("A computer that waits", fold: false)
        visibleButton("delivered-review").tap()
        XCTAssertTrue(review.waitForExistence(timeout: 5), app.debugDescription)
        visibleButton("delivered-refuse").tap()
        XCTAssertTrue(review.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["delivered-review"].exists)
        XCTAssertTrue(button("welcome-pair").isHittable)
        XCTAssertFalse(app.buttons["welcome-computer"].exists)
    }

    /// One that is found on the network has its address written; the account is
    /// what is left to say. One that announces no SSH is led to its code.
    func testAComputerFoundNearbyIsAskedForItsAccount() throws {
        startAt("sheet:discover", extra: ["-MoonshipBlank", "-MoonshipTestNearby", "+Studio,*Mac mini,Atlas"])
        let list = app.navigationBars["Find One Nearby"]
        XCTAssertTrue(list.waitForExistence(timeout: 10), app.debugDescription)
        let address = app.textFields["computer-address"].firstMatch
        for (name, host, coded) in [("Atlas", "atlas.local", false), ("Mac mini", "mac-mini.local", true)] {
            button("nearby-" + name).tap()
            XCTAssertTrue(address.waitForExistence(timeout: 5), app.debugDescription)
            XCTAssertEqual(address.value as? String, host)
            XCTAssertTrue(typing(in: app.textFields["computer-user"].firstMatch), app.debugDescription)
            XCTAssertEqual(app.buttons["computer-pair"].firstMatch.waitForExistence(timeout: 1), coded, name)
            button("BackButton").tap()
            XCTAssertTrue(list.waitForExistence(timeout: 5), app.debugDescription)
        }
    }

    /// A wrong password is said beside its field, which keeps it. Whether the
    /// computer is the right one is asked once, before any password goes out;
    /// by what it is known stands under the details.
    func testSignInWithAWrongAndThenTheRightPassword() throws {
        startAt("sheet:lab", extra: ["-MoonshipBlank", "-MoonshipTestPassword", "moon"])
        XCTAssertTrue(app.buttons["save-computer"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        button("save-computer").tap()
        let password = app.secureTextFields["ssh-password"].firstMatch
        XCTAssertTrue(password.waitForExistence(timeout: 6), app.debugDescription)
        let connect = button("submit-ssh")
        XCTAssertFalse(connect.isEnabled)
        XCTAssertTrue(typing(in: password), app.debugDescription)
        app.typeText("sun")
        let written = password.value as? String
        connect.tap()
        XCTAssertTrue(app.buttons["trust-key"].firstMatch.waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertTrue(app.navigationBars["Is this your computer?"].exists, app.debugDescription)
        XCTAssertTrue(element("unknown-computer").exists && !element("host-key").exists, app.debugDescription)
        capture("First connection")
        visibleButton("unknown-details").tap()
        XCTAssertTrue(element("host-key").waitForExistence(timeout: 4), app.debugDescription)
        button("trust-key").tap()
        let problem = element("sign-in-problem")
        XCTAssertTrue(problem.waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertEqual(password.value as? String, written)
        // The keyboard is back for another one, Connect stands over it, and
        // why it was refused over that.
        XCTAssertTrue(typing(in: password), app.debugDescription)
        assertSaid(problem, under: password, over: connect)
        capture("A password that was refused")
        // Refused once more, now with no page in between. A password's field
        // begins anew.
        XCTAssertTrue(typing(in: password), app.debugDescription)
        app.typeText("star")
        XCTAssertTrue(problem.waitForNonExistence(timeout: 4), app.debugDescription)
        connect.tap()
        XCTAssertTrue(problem.waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertTrue(typing(in: password), app.debugDescription)
        assertSaid(problem, under: password, over: connect)
        app.typeText("moon")
        XCTAssertTrue(problem.waitForNonExistence(timeout: 4), app.debugDescription)
        assertAboveKeyboard(connect)
        connect.tap()
        XCTAssertTrue(app.buttons["keyboard"].firstMatch.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertFalse(app.navigationBars["Is this your computer?"].exists)
        capture("Signed in", fold: false)
    }

    /// It comes to be so within a few seconds; `said` is what stood there.
    private func comes(
        _ said: @autoclosure () -> String, file: StaticString = #filePath, line: UInt = #line,
        _ met: @escaping () -> Bool
    ) {
        let so = XCTNSPredicateExpectation(predicate: NSPredicate { _, _ in met() }, object: nil)
        XCTAssertEqual(XCTWaiter().wait(for: [so], timeout: 5), .completed, said(), file: file, line: line)
    }

    /// Why something was refused is in sight between its field and the button
    /// over the keyboard, and stays there: whole, or where the text is too
    /// large, its first line.
    private func assertSaid(
        _ problem: XCUIElement, under field: XCUIElement, over action: XCUIElement, whole: Bool = true,
        file: StaticString = #filePath, line: UInt = #line
    ) {
        func stands() -> String { "\(field.frame), \(problem.frame), \(action.frame)" }
        func said() -> Bool {
            guard problem.exists, field.exists, field.isHittable else { return false }
            return (whole ? problem.frame.maxY : problem.frame.minY + 70) <= action.frame.minY + 1
        }
        comes(stands(), file: file, line: line) { said() }
        for _ in 0..<6 {
            usleep(250_000)
            XCTAssertTrue(said(), stands(), file: file, line: line)
        }
    }

    /// The words about a refused password are read over the keyboard in either
    /// language. In the largest text they are longer than the room it leaves:
    /// their first line stands there, and the page brings the last.
    func testWhyAPasswordWasRefusedIsReadOverTheKeyboard() {
        let largest = "AccessibilityXXXL"
        for (turkish, size) in [(false, "L"), (true, "L"), (true, "XXXL"), (false, largest), (true, largest)] {
            startAt(
                "sheet:signin-refused", turkish: turkish,
                extra: ["-MoonshipBlank", "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategory\(size)"])
            let password = app.secureTextFields["ssh-password"].firstMatch
            XCTAssertTrue(password.waitForExistence(timeout: 10) && typing(in: password), app.debugDescription)
            let (problem, connect) = (element("sign-in-problem"), app.buttons["submit-ssh"].firstMatch)
            assertSaid(problem, under: password, over: connect, whole: size != largest)
            assertAboveKeyboard(connect)
            capture("Refused \(turkish ? "TR" : "EN") \(size)", fold: false)
            guard size == largest else { continue }
            // Drawn by hand from right over Connect to where the field was.
            let (window, x) = (app.windows.firstMatch, password.frame.minX + 40)
            let (low, high) = (connect.frame.minY - 16, password.frame.minY)
            func at(_ y: CGFloat) -> XCUICoordinate {
                window.coordinate(withNormalizedOffset: .zero)
                    .withOffset(CGVector(dx: x - window.frame.minX, dy: y - window.frame.minY))
            }
            func read() -> Bool { !problem.exists || problem.frame.maxY <= connect.frame.minY + 1 }
            for _ in 0..<6 where !read() {
                at(low).press(forDuration: 0.05, thenDragTo: at(high), withVelocity: .default, thenHoldForDuration: 0.1)
            }
            comes("\(problem.frame) under \(connect.frame)") { read() }
        }
    }

    /// What a pairing came to, and its digits, are longer than a small screen
    /// in the largest text, and are read from their first line, though the
    /// page was short before.
    func testWhatAPairingSaysIsReadFromItsFirstLine() {
        for (turkish, stand, name) in [
            (false, "unanswered", "pair-error"), (true, "unanswered", "pair-error"), (true, "digits", "pair-code"),
        ] {
            startAt(
                "sheet:\(stand)", turkish: turkish,
                extra: [
                    "-MoonshipBlank", "-UIPreferredContentSizeCategoryName", "UICTContentSizeCategoryAccessibilityXXXL",
                ])
            let (words, bar) = (element(name), app.navigationBars.firstMatch)
            XCTAssertTrue(words.waitForExistence(timeout: 10), app.debugDescription)
            // Its page is pushed, and at rest a moment later.
            RunLoop.current.run(until: Date() + 1)
            comes("\(words.frame) under \(bar.frame)") {
                (8...240).contains(words.frame.minY - bar.frame.maxY)
            }
            capture("\(stand) \(turkish ? "TR" : "EN")", fold: false)
        }
    }

    func testPairingAnExistingComputerWithAnAlternateNetwork() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        func review(_ both: Bool) {
            let field = app.descendants(matching: .any)["pair-input"].firstMatch
            XCTAssertTrue(field.waitForExistence(timeout: 5))
            field.tap()
            let key = "SHA256:" + String(repeating: "A", count: 43)
            let extra = both ? #","alternate":"198.51.100.5""# : ""
            let payload =
                #"{"version":1,"name":"Studio","endpoint":{"host":"192.0.2.15","port":22,"user":"alex","fingerprints":["\#(key)"]}\#(extra)}"#
            app.typeText(payload)
            waitForValue(payload, of: field)
            visibleButton("pair-review").tap()
            XCTAssertTrue(app.staticTexts["pair-destination"].firstMatch.waitForExistence(timeout: 5))
        }
        visibleButton("welcome-pair").tap()
        review(false)
        for attempt in 1...2 {
            visibleButton("pair-continue").tap()
            XCTAssertTrue(app.secureTextFields["ssh-password"].firstMatch.waitForExistence(timeout: 6))
            // The way back leads over what the code said to its field.
            for step in ["Review Computer", "Enter a Code"] {
                button("BackButton").tap()
                XCTAssertTrue(app.navigationBars[step].waitForExistence(timeout: 5), app.debugDescription)
            }
            button("Close").tap()
            // The second time the page it was asked for on is still there.
            if attempt == 1 { visibleButton("welcome-computers").tap() }
            // The ways to add a computer are one menu.
            visibleButton("add-computer").tap()
            menuButton("Scan a Code").tap()
            review(true)
            let choice = app.switches["pair-add-alternate"].firstMatch
            if attempt == 1 {
                if !choice.isHittable { presentedContent().swipeUp() }
                XCTAssertTrue(choice.isHittable, app.debugDescription)
                waitForValue("0", of: choice)
                let handle = choice.coordinate(withNormalizedOffset: .init(dx: 0.92, dy: 0.5))
                handle.tap()
                waitForValue("1", of: choice)
                capture("Pair fallback")
            } else {
                XCTAssertFalse(choice.exists)
                XCTAssertTrue(app.staticTexts["Already saved as Studio."].firstMatch.exists)
                capture("Pair saved")
            }
        }
    }

    func testManualComputerGoesStraightToSignIn() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        enterFirstAddress()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5))
        address.tap()
        address.typeText("workstation.invalid\n")
        let user = app.textFields["computer-user"].firstMatch
        XCTAssertTrue(user.wait(for: \.isHittable, toEqual: true, timeout: 4))
        app.typeText("alex")
        button("save-computer").tap()
        let password = app.secureTextFields["ssh-password"].firstMatch
        XCTAssertTrue(password.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
        assertAboveKeyboard(button("submit-ssh"))
        assertInTheMiddle(button("submit-ssh"), of: "ssh-password")
        capture("Manual sign in")
    }

    /// The address form in Turkish: Return goes on to the next field, and what
    /// is wrong is said under its field once the form is tried. Mended, it is
    /// added, and after the way back all of it still stands there.
    func testAddressFormInTurkish() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR",
        ]
        app.launch()
        XCTAssertTrue(button("welcome-settings").isHittable)
        enterFirstAddress()
        let save = button("save-computer")
        let address = app.textFields["computer-address"].firstMatch
        let user = app.textFields["computer-user"].firstMatch
        let port = app.textFields["computer-port"].firstMatch
        let hint = app.staticTexts["connection-hint"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5))
        XCTAssertFalse(save.isEnabled)
        XCTAssertFalse(hint.exists)
        capture("Address form TR", fold: false)
        address.tap()
        address.typeText("mac.invalid\n")
        XCTAssertTrue(user.wait(for: \.isHittable, toEqual: true, timeout: 4))
        app.typeText("sample")
        waitForValue("sample", of: user)
        XCTAssertTrue(save.wait(for: \.isEnabled, toEqual: true, timeout: 3))
        capture("Address form filled TR", fold: false)
        visibleButton("address-details").tap()
        for _ in 0..<4 where !port.exists || !port.isHittable { presentedContent().swipeUp() }
        port.tap()
        port.typeText("99999")
        waitForValue("99999", of: port)
        // It is not corrected while it is written.
        XCTAssertFalse(hint.exists)
        save.tap()
        XCTAssertTrue(hint.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(hint.isHittable && typing(in: port), app.debugDescription)
        assertAboveKeyboard(save)
        assertInTheMiddle(save, of: "computer-port")
        XCTAssertFalse(app.secureTextFields["ssh-password"].exists)
        capture("Invalid port TR", fold: false)
        port.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 5) + "2222")
        waitForValue("2222", of: port)
        XCTAssertTrue(hint.waitForNonExistence(timeout: 4), app.debugDescription)
        save.tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].firstMatch.waitForExistence(timeout: 6), app.debugDescription)
        capture("Sign in after the address TR", fold: false)
        button("BackButton").tap()
        XCTAssertTrue(address.waitForExistence(timeout: 5), app.debugDescription)
        waitForValue("mac.invalid", of: address)
        waitForValue("sample", of: user)
        waitForValue("2222", of: port)
    }

    /// In Turkish: the keys over the keyboard keep a finger's height, and the session's menu, the
    /// page it leads to, Settings and Computers say their names.
    func testTheSessionAndItsPagesInTurkish() throws {
        try start(turkish: true)
        button("keyboard").tap()
        let escape = button("strip-key-1")
        XCTAssertTrue(escape.isHittable, app.debugDescription)
        XCTAssertGreaterThanOrEqual(escape.frame.height, 44)
        capture("Key strip TR", fold: false)
        button("keyboard").tap()
        sessionMenu().tap()
        for words in [
            "Değişiklikler", "Dosyalar", "Bul", "Tarayıcı", "Ekranlar", "Tam Ekran", "Yeniden Adlandır…",
            "Sekmeyi Kapat",
        ] {
            XCTAssertTrue(menuButton(words).exists, words)
        }
        capture("Session menu TR", fold: false)
        menuButton("Değişiklikler").tap()
        XCTAssertTrue(app.navigationBars["Değişiklikler"].waitForExistence(timeout: 5), app.debugDescription)
        openMore("list-settings")
        XCTAssertTrue(app.navigationBars["Ayarlar"].waitForExistence(timeout: 5), app.debugDescription)
        capture("Settings TR", fold: false)
        openComputers()
        XCTAssertTrue(app.navigationBars["Bilgisayarlar"].waitForExistence(timeout: 5), app.debugDescription)
        capture("Computers TR", fold: false)
    }

    func testWaitingAgentHardwareShortcut() throws {
        try start()
        connectSimulatedKeyboard()
        // ⌘J goes to the agent that waits, as on the desktop.
        app.typeKey("j", modifierFlags: .command)
        let review = button("workspace-tab-3")
        XCTAssertTrue(review.wait(for: \.isSelected, toEqual: true, timeout: 4), app.debugDescription)
        app.typeKey("2", modifierFlags: .command)
        XCTAssertTrue(button("workspace-tab-2").wait(for: \.isSelected, toEqual: true, timeout: 4))
        app.typeKey("j", modifierFlags: .command)
        XCTAssertTrue(review.wait(for: \.isSelected, toEqual: true, timeout: 4), app.debugDescription)
    }

    private func moveControls(_ button: XCUIElement, over content: XCUIElement) throws {
        let initial = button.frame
        let from = button.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5))
        let to = content.coordinate(withNormalizedOffset: .init(dx: 0.18, dy: 0.67))
        from.press(forDuration: 0.08, thenDragTo: to, withVelocity: .slow, thenHoldForDuration: 0.08)
        XCTAssertTrue(button.exists && button.isHittable)
        XCTAssertLessThan(button.frame.midX, content.frame.midX)
        XCTAssertGreaterThan(button.frame.minY, initial.maxY)
    }

    func testCloseTargetsAndCancel() throws {
        try start()
        let grid = try newTestTerminal()
        let id = grid.identifier.replacingOccurrences(of: "terminal-canvas-", with: "")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("sleep 600\n")
        button("keyboard").tap()
        // A running program would be lost: each way to close asks first.
        func cancel(_ close: () -> Void) {
            close()
            // The system's question names the tab it closes, as its chip does.
            let selected = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "Close “")).firstMatch
            XCTAssertTrue(selected.waitForExistence(timeout: 6), app.debugDescription)
            let named = String(selected.label.dropFirst("Close “".count).dropLast("”?".count))
            XCTAssertTrue(app.buttons["workspace-tab-\(id)"].firstMatch.label.contains(named), selected.label)
            XCTAssertTrue(questionButton("confirm-close", "Close Tab").isHittable)
            cancelQuestion("cancel-close")
            XCTAssertTrue(selected.waitForNonExistence(timeout: 4))
            XCTAssertFalse(app.buttons["undo-close"].exists)
            XCTAssertTrue(grid.exists)
        }
        cancel {
            sessionMenu().tap()
            menuButton("Close Tab").tap()
        }
        capture("Close from the menu, cancelled", fold: false)
        cancel {
            connectSimulatedKeyboard()
            app.typeKey("w", modifierFlags: .command)
        }
        // Confirmed, it still waits a moment and can be undone.
        connectSimulatedKeyboard()
        app.typeKey("w", modifierFlags: .command)
        questionButton("confirm-close", "Close Tab").tap()
        button("undo-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        endTestTerminal(grid, immediately: true)
    }

    func testVisibleCloseButtons() throws {
        try start()
        let grid = try newTestTerminal()
        // Closed from the menu, it can be undone.
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        let confirm = questionButton("confirm-close", "Close Tab")
        if confirm.waitForExistence(timeout: 3) { confirm.tap() }
        capture("Undo close from the menu", fold: false)
        button("undo-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        XCTAssertTrue(button("keyboard").isEnabled)
        endTestTerminal(grid, immediately: true)
    }

    /// On a screen that shows no panes beside one another each is a tab of its own, which says how
    /// it goes there; a press shows it.
    func testEveryPaneIsATabThatSaysHowItGoes() throws {
        try start()
        try XCTSkipUnless(app.buttons["workspace-tab-2"].exists, "This screen shows the panes beside one another.")
        let canvases = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'"))
        for (id, says) in [("2", "Working"), ("3", "Needs your answer"), ("1", "Projects")] {
            tapTab("workspace-tab-" + id)
            let tab = button("workspace-tab-" + id)
            XCTAssertTrue(tab.wait(for: \.isSelected, toEqual: true, timeout: 4), app.debugDescription)
            XCTAssertTrue((tab.value as? String ?? "").contains(says), tab.debugDescription)
            let canvas = element("terminal-canvas-" + id)
            XCTAssertTrue(canvas.waitForExistence(timeout: 5) && canvas.isHittable, app.debugDescription)
            counted(canvases, 1)
        }
        capture("Workspace with three tabs", fold: false)
    }

    func testDraftSurvivesFoldingTheDuo() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_POSTURE_STEPS"]?.contains("Draft before folding") == true else {
            throw XCTSkip("Run on a Duo with MS_TEST_POSTURES='Draft before folding'.")
        }
        try start()
        openCompose()
        let field = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        let message = "draft survives the fold"
        field.typeText(message)
        // Cover, book, flat and back to the cover.
        XCTAssertTrue(capture("Draft before folding"))
        waitForValue(message, of: field)
        capture("Draft after folding", fold: false)
    }

    func testUndoClose() throws {
        try start()
        let grid = try newTestTerminal()
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        XCTAssertTrue(closingAnswered(), "Neither the question nor the way back came")
        XCTAssertTrue(app.buttons["undo-close"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        // Exercising all postures exceeds the intentional eight-second grace period.
        capture("Undo close", fold: false)
        button("undo-close").tap()
        XCTAssertFalse(app.buttons["undo-close"].exists)
        endTestTerminal(grid, immediately: true)
    }

    func testRotateWithDraft() throws {
        let device = XCUIDevice.shared
        let initial = device.orientation
        defer {
            if [.portrait, .portraitUpsideDown, .landscapeLeft, .landscapeRight].contains(initial) {
                device.orientation = initial
            } else {
                device.orientation = .portrait
            }
        }
        try start()
        openCompose()
        let field = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        let message = "draft survives rotation"
        field.typeText(message)
        device.orientation = .landscapeRight
        waitForValue(message, of: field)
        captureDisplay("Rotate right")
        XCTAssertGreaterThanOrEqual(field.frame.height, 38, "The draft needs a full line above the keyboard")
        XCTAssertTrue(field.isHittable && button("send-command").isHittable)
        device.orientation = .portrait
        waitForValue(message, of: field)
        captureDisplay("Rotate upright")
        button("compose-close").tap()
        XCTAssertTrue(button("workspace-tab-1").isSelected)
        capture("Rotated workspace")
        device.orientation = .landscapeLeft
        XCTAssertTrue(button("keyboard").exists)
        captureDisplay("Rotated split")
        openCompose()
        waitForValue(message, of: field)
    }

    /// ⌘ with a number shows the tab at that place, ⇧⌘ with a bracket the one beside it, and the
    /// keyboard stays up for the program it goes to.
    func testHardwareNavigation() throws {
        try start()
        func press(_ key: String, _ flags: XCUIElement.KeyModifierFlags = .command, shows id: String) {
            // ⌘ goes down before the number, as on a keyboard one has.
            connectSimulatedKeyboard()
            app.typeKey(key, modifierFlags: flags)
            let canvas = element("terminal-canvas-" + id)
            XCTAssertTrue(canvas.waitForExistence(timeout: 5), app.debugDescription)
            XCTAssertTrue(canvas.wait(for: \.isSelected, toEqual: true, timeout: 4), app.debugDescription)
        }
        press("2", shows: "2")
        press("3", shows: "3")
        press("1", shows: "1")
        press("]", [.command, .shift], shows: "2")
        press("[", [.command, .shift], shows: "1")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
        press("2", shows: "2")
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
        press("1", shows: "1")
    }

    // MARK: The one-list screens

    private func element(_ identifier: String) -> XCUIElement {
        app.descendants(matching: .any)[identifier].firstMatch
    }

    /// The scene in which the lab's stand-in answers for GitHub.
    private let gitHub: KeyValuePairs = [
        "MS_TEST_SCENE": "list", "MS_TEST_CHAT_PLAY": "round", "MS_TEST_STAND_INS": "1", "MS_TEST_GH": "lab",
    ]

    /// Skips a flow whose fixture was made without one of these.
    private func needs(_ fixture: KeyValuePairs<String, String>) throws {
        let environment = ProcessInfo.processInfo.environment
        guard fixture.allSatisfy({ environment[$0.key] == $0.value }) else {
            throw XCTSkip("Use " + fixture.map { "\($0.key)=\($0.value)" }.joined(separator: " ") + ".")
        }
    }

    /// The window's scene of 0.24 (MS_TEST_SCENE=list): orbit with four
    /// agents in its own folder, a task with two Helpers and one that failed,
    /// atlas with one done, notes with a shell only.
    private func startScene(large: Bool = false, drafts: Bool = false) throws -> XCUIElement {
        guard ["list", "more"].contains(ProcessInfo.processInfo.environment["MS_TEST_SCENE"]) else {
            throw XCTSkip("Use the window's scene (MS_TEST_SCENE=list).")
        }
        try start(large: large, list: true, drafts: drafts)
        let orbit = app.buttons["workspace-row-orbit"].firstMatch
        XCTAssertTrue(orbit.waitForExistence(timeout: 15), app.debugDescription)
        return orbit
    }

    private var agentRows: XCUIElementQuery {
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'agent-row-'"))
    }

    /// The list's title in the bar over its search: the one computer's
    /// name, which opens the menu of the computers. The system names the bar
    /// by its title, and gives the title no identifier of ours.
    private func listTitle() -> XCUIElement {
        let bar = app.navigationBars.containing(.searchField, identifier: "workspace-search").firstMatch
        return bar.buttons.matching(NSPredicate(format: "label == %@", bar.identifier)).firstMatch
    }

    private var helperRows: XCUIElementQuery {
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'helper-'"))
    }

    private func counted(_ query: XCUIElementQuery, _ count: Int) {
        let shown = expectation(for: NSPredicate(format: "count == %d", count), evaluatedWith: query)
        wait(for: [shown], timeout: 10)
    }

    /// The two pieces of work of the scene, each called what the person who made it
    /// called it, whatever its conversation is about.
    private let skip = "workspace-row-Skip idle frames"
    private let flaky = "workspace-row-Flaky test"

    func testTheListShowsEveryAgentUnderItsProject() throws {
        _ = try startScene()
        // A screen too short for all of it makes only the rows it shows. An
        // open Duo lies on its side, which only its window says.
        if app.windows.firstMatch.frame.height > 800 {
            counted(agentRows, 5)
            counted(helperRows, 2)
            for name in [skip, flaky, "workspace-row-atlas", "workspace-row-notes"] {
                XCTAssertTrue(app.buttons[name].exists, app.debugDescription)
            }
            let asks = agentRows.matching(NSPredicate(format: "label BEGINSWITH 'Release 0.24 notes'")).firstMatch
            XCTAssertTrue((asks.value as? String ?? "").hasPrefix("Waiting for you"), asks.debugDescription)
        }
        capture("The list", fold: false)
    }

    func testTheListAtTheLargestType() throws {
        _ = try startScene(large: true)
        capture("The list at the largest type", fold: false)
    }

    /// Agents typed in a shell, with long names alike to near their ends
    /// (MS_TEST_SCENE=more).
    func testTheListKeepsTheEndsOfNamesAlike() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_SCENE"] == "more" else {
            throw XCTSkip("Use the scene with ledger (MS_TEST_SCENE=more).")
        }
        _ = try startScene()
        button("fold-orbit").tap()
        let ledger = app.buttons["workspace-row-ledger"].firstMatch
        XCTAssertTrue(ledger.waitForExistence(timeout: 10), app.debugDescription)
        let alike = agentRows.matching(NSPredicate(format: "label BEGINSWITH 'Rework how old invoices'"))
        counted(alike, 2)
        capture("Names alike", fold: false)
        button("fold-orbit").tap()
    }

    func testAFoldedProjectStaysFoldedAndAnAgentOpensItsTerminal() throws {
        var orbit = try startScene()
        counted(agentRows, 5)
        let fold = button("fold-orbit")
        XCTAssertEqual(fold.label, "Fold")
        fold.tap()
        // What is under it goes; atlas's agent stays.
        counted(agentRows, 1)
        counted(helperRows, 0)
        XCTAssertFalse(app.buttons[skip].exists)
        XCTAssertTrue((orbit.value as? String ?? "").contains("6 inside"), orbit.debugDescription)
        capture("Folded", fold: false)
        // Folded on this phone, also when the app opens again.
        app.terminate()
        orbit = try startScene()
        counted(agentRows, 1)
        XCTAssertEqual(button("fold-orbit").label, "Show")
        // Its sign goes to the one that wants the person most: the one that
        // failed. What is in front has its drawer open.
        let failed = app.descendants(matching: .any).matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'terminal-canvas-' AND value CONTAINS %@",
                "The sandbox refused the network")
        ).firstMatch
        button("sign-orbit").tap()
        XCTAssertTrue(failed.waitForExistence(timeout: 10), app.debugDescription)
        sleep(2)
        // Its menu says at its head which branch it works on.
        sessionMenu().tap()
        capture("Its menu", fold: false)
        let on = app.cells.descendants(matching: .any)["ms/flaky-test"].firstMatch
        XCTAssertTrue(on.waitForExistence(timeout: 5), app.debugDescription)
        dismissMenu()
        showList()
        counted(agentRows, 5)
        // Its name goes back to where one was, opens it and never folds it.
        button("fold-orbit").tap()
        counted(agentRows, 1)
        for _ in 0..<2 {
            orbit.tap()
            XCTAssertTrue(failed.waitForExistence(timeout: 10), app.debugDescription)
            XCTAssertFalse(element("new-workspace-task").exists, app.debugDescription)
            showList()
            counted(agentRows, 5)
        }
        capture("Shown again", fold: false)
        // A long press on the heading offers new work in it, and folding.
        orbit.press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Fold Project"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["New Work…"].exists, app.debugDescription)
        XCTAssertTrue(app.buttons["New Tab"].exists, app.debugDescription)
        capture("The project's menu", fold: false)
        app.buttons["Fold Project"].tap()
        counted(agentRows, 1)
        button("fold-orbit").tap()
        counted(agentRows, 5)
        // An agent's, never opened on this phone: how to put it away, its
        // tab's name, and closing it.
        let resting = agentRows.matching(NSPredicate(format: "label BEGINSWITH 'Why do frames drop'")).firstMatch
        let restingID = resting.identifier
        resting.press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Rename Tab…"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["Copy Terminal Number"].exists, app.debugDescription)
        XCTAssertTrue(app.buttons["Close"].exists, app.debugDescription)
        capture("An agent's menu", fold: false)
        // Renamed from there, the row is called so.
        app.buttons["Rename Tab…"].tap()
        XCTAssertTrue(element("confirm-rename").waitForExistence(timeout: 5), app.debugDescription)
        app.textFields.firstMatch.typeText("Frames on resize")
        button("confirm-rename").tap()
        let renamed = agentRows.matching(NSPredicate(format: "label BEGINSWITH 'Frames on resize'")).firstMatch
        XCTAssertTrue(renamed.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(renamed.identifier, restingID)
        // An agent's row opens its Terminal.
        let review = agentRows.matching(NSPredicate(format: "label BEGINSWITH 'Review of render.rs'")).firstMatch
        XCTAssertTrue(review.exists, app.debugDescription)
        let id = review.identifier.replacingOccurrences(of: "agent-row-", with: "")
        review.tap()
        let canvas = app.descendants(matching: .any)["terminal-canvas-" + id].firstMatch
        XCTAssertTrue(canvas.waitForExistence(timeout: 10), app.debugDescription)
        let said = NSPredicate(format: "value CONTAINS %@", "Two findings, both in the resize path")
        wait(for: [expectation(for: said, evaluatedWith: canvas)], timeout: 10)
        capture("Its Terminal", fold: false)
    }

    /// Holds a heading of the list and chooses in its menu, one word for
    /// each menu on the way.
    private func arrange(_ heading: String, _ words: String...) {
        let row = button(heading)
        row.press(forDuration: 1.2)
        for word in words {
            let item = menuButton(word)
            XCTAssertTrue(item.exists, app.debugDescription)
            item.tap()
        }
    }

    /// Waits until these headings stand in the list from the top down.
    private func stands(_ headings: String...) {
        func tops() -> [CGFloat] {
            headings.map { app.buttons[$0].firstMatch }.map { $0.exists ? $0.frame.minY : .infinity }
        }
        let limit = ContinuousClock.now + .seconds(10)
        while ContinuousClock.now < limit {
            let tops = tops()
            if !tops.contains(.infinity), tops == tops.sorted(), Set(tops).count == tops.count { return }
            Thread.sleep(forTimeInterval: 0.2)
        }
        XCTFail("\(headings) stand at \(tops())\n" + app.debugDescription)
    }

    /// Nothing in the list is arranged by hand but by its menus: a project is
    /// held on top, let go again, and put out of the list, with a way back
    /// (MS_TEST_SCENE=list).
    func testAProjectIsPinnedAndArchivedFromItsMenu() throws {
        _ = try startScene()
        let notes = "workspace-row-notes", atlas = "workspace-row-atlas", orbit = "workspace-row-orbit"
        // Folded, the three projects are in sight on every screen.
        if button("fold-orbit").label == "Fold" { button("fold-orbit").tap() }
        arrange(notes, "Pin to Top")
        stands(notes, orbit)
        stands(notes, atlas)
        arrange(atlas, "Pin to Top")
        stands(notes, orbit)
        stands(atlas, orbit)
        capture("Pinned", fold: false)
        arrange(notes, "Unpin")
        stands(atlas, notes)
        arrange(atlas, "Unpin")
        arrange(orbit, "Archive")
        XCTAssertTrue(app.buttons[orbit].firstMatch.waitForNonExistence(timeout: 10), app.debugDescription)
        let archived = button("list-archived-line")
        archived.tap()
        XCTAssertTrue(app.buttons[orbit].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        capture("Archived", fold: false)
        button("list-undo").tap()
        XCTAssertTrue(archived.waitForNonExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.buttons[orbit].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        // Held and moved, a row stays where it is.
        let place = button(atlas).coordinate(withNormalizedOffset: CGVector(dx: 0.4, dy: 0.5))
        let before = app.buttons[atlas].firstMatch.frame.minY > app.buttons[orbit].firstMatch.frame.minY
        place.press(forDuration: 0.4, thenDragTo: place.withOffset(CGVector(dx: 0, dy: before ? -90 : 90)))
        sleep(1)
        if app.buttons["Fold Project"].exists || app.buttons["New Work…"].exists { dismissMenu() }
        XCTAssertEqual(app.buttons[atlas].firstMatch.frame.minY > app.buttons[orbit].firstMatch.frame.minY, before)
        if button("fold-orbit").label == "Show" { button("fold-orbit").tap() }
    }

    /// The menu of a row takes none of the others from sight, also where the
    /// list stands beside the work on a wide screen (MS_TEST_SCENE=list).
    func testTheRowsStayInSightUnderTheMenuOfOne() throws {
        let orbit = try startScene()
        XCTAssertTrue(agentRows.firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        sleep(1)
        let places = [orbit.frame] + agentRows.allElementsBoundByIndex.filter(\.isHittable).map(\.frame)
        let before = try sight("The list")
        orbit.press(forDuration: 1.2)
        XCTAssertTrue(menuButton("New Tab").exists, app.debugDescription)
        sleep(1)
        let opened = app.collectionViews.containing(NSPredicate(format: "label == %@", "New Tab")).firstMatch
        let menu = opened.frame
        let under = try sight("The list under the menu of a row")
        let (was, stays) = (before.drawn(in: places, but: menu), under.drawn(in: places, but: menu))
        XCTAssertGreaterThan(was, 100, "\(places) beside \(menu)")
        XCTAssertGreaterThan(stays, was / 2, "Of \(was) points beside the menu \(stays) are left")
        // Closed again by a tap beside it, everything is there. A place of the
        // whole app is another one on an open Duo: a button takes the tap.
        button("list-filter").tap()
        XCTAssertTrue(opened.waitForNonExistence(timeout: 4), app.debugDescription)
        sleep(1)
        XCTAssertGreaterThan(try sight("The menu closed").drawn(in: places, but: menu), was / 2)
    }

    /// The screen as it is now. The picture is kept with the others.
    private func sight(_ name: String) throws -> Sight {
        let told = exercisePostures(name, fold: false).image.flatMap(UIImage.init(data:))
        let picture = told ?? app.screenshot().image
        let kept = XCTAttachment(image: picture)
        kept.name = name
        kept.lifetime = .keepAlways
        add(kept)
        return try Sight(picture, app.windows.firstMatch.frame.size)
    }

    func testWorkspacesListOpensAWorkspaceAndTheEdgeSwipeComesBack() throws {
        try start(list: true)
        let rows = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-row-'"))
        XCTAssertTrue(rows.firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        // The computer's name is the list's title, a menu of the computers;
        // the search stands under it; the four places the system draws (0.32).
        XCTAssertTrue(listTitle().exists && place("more").exists, app.debugDescription)
        let search = element("workspace-search")
        XCTAssertTrue(search.exists, app.debugDescription)
        capture("Workspaces", fold: false)
        // The filter's menu raises no keyboard, open or once chosen from.
        button("list-filter").tap()
        let all = app.buttons["All"].firstMatch
        XCTAssertTrue(all.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(app.keyboards.firstMatch.exists, app.debugDescription)
        all.tap()
        XCTAssertFalse(app.keyboards.firstMatch.waitForExistence(timeout: 2), app.debugDescription)
        openFolder("Projects")
        let top = element("workspace-tabs")
        XCTAssertTrue(top.waitForExistence(timeout: 8), app.debugDescription)
        // A wide screen keeps the list beside the workspace: no way back is needed.
        guard !app.buttons["new-workspace"].isHittable else { return }
        // The system's back, and the places out of the way under the work.
        XCTAssertTrue(app.buttons["BackButton"].exists)
        XCTAssertFalse(place("agents").exists, app.debugDescription)
        // The system's back gesture from the left edge, over the terminal:
        // the terminal's own scrolling waits for it.
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.004, dy: 0.45))
            .press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.45)))
        XCTAssertTrue(app.buttons["new-workspace"].waitForExistence(timeout: 5), app.debugDescription)
    }

    /// ⌘P is the list's search, ready to be typed in, and the system's own
    /// button puts it away (0.32).
    func testCommandPOpensTheListsSearch() throws {
        try start(list: true)
        let search = element("workspace-search")
        XCTAssertTrue(search.waitForExistence(timeout: 8), app.debugDescription)
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: .command)
        var typing = false
        for _ in 0..<10 where !typing {
            typing = (search.value(forKey: "hasKeyboardFocus") as? Bool) == true
            if !typing { usleep(300_000) }
        }
        XCTAssertTrue(typing, app.debugDescription)
        let close = app.navigationBars.buttons["Close"].firstMatch
        close.tap()
        XCTAssertTrue(close.waitForNonExistence(timeout: 3), app.debugDescription)
    }

    func testWorkspaceMenuAndNewTabHoldWhatTheyShould() throws {
        try start()
        // One "…" (0.33): the workspace's places, then the terminal's own, then the tab.
        let mores = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["BottomOverflowBarButtonItem", "TopOverflowBarButtonItem"]))
        XCTAssertEqual(mores.allElementsBoundByIndex.filter(\.isHittable).count, 1, app.debugDescription)
        sessionMenu().tap()
        for item in [
            "Changes", "Files", "Find", "Browser", "Screens", "Full Screen", "Rename Tab…", "Copy Terminal Number",
            "Close Tab",
        ] {
            XCTAssertTrue(app.buttons[item].firstMatch.waitForExistence(timeout: 3), item)
        }
        XCTAssertFalse(app.buttons["About"].exists)
        capture("Workspace menu", fold: false)
        menuButton("Find").tap()
        // New Tab is a menu: the agents, Terminal and Browser, and the sheet with every choice.
        button("workspace-new-tab").tap()
        for item in ["Terminal", "Browser", "Open with Options…"] {
            XCTAssertTrue(app.buttons[item].firstMatch.waitForExistence(timeout: 3), item)
        }
        capture("New tab", fold: false)
        menuButton("Open with Options…").tap()
        XCTAssertTrue(element("new-tab-start").waitForExistence(timeout: 5), app.debugDescription)
        putAway()
    }

    /// The session's top over a chat at work (0.33):
    /// its tab chosen in the strip, one "…" with the chat's own, New Tab's
    /// menu, the switch that asks first, and a tab renamed and closed only
    /// once asked, its closing told with Undo.
    func testTheSessionTopOfAChatAtWork() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "round" else {
            throw XCTSkip("Use the chats at work (MS_TEST_CHAT_PLAY=round).")
        }
        _ = try startScene()
        openPlayed("Waiting")
        let chip = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND selected == true")
        ).firstMatch
        XCTAssertTrue(chip.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(chip.label.hasSuffix("Waiting"), chip.label)
        // A menu goes with a tap beside it, on nothing that answers: the
        // conversation's margin. The point is the feed's, not the app's: an
        // open Duo's taps at the app's points reach the dark cover.
        let feed = element("chat-feed")
        XCTAssertTrue(feed.waitForExistence(timeout: 5), app.debugDescription)
        let beside = {
            feed.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.55)).withOffset(CGVector(dx: 10, dy: 0)).tap()
        }
        sessionMenu().tap()
        for item in ["Changes", "Files", "Find", "Actions", "About", "Rename Tab…", "Close Tab"] {
            XCTAssertTrue(menuButton(item).exists, item)
        }
        XCTAssertFalse(app.buttons["Screens"].exists, app.debugDescription)
        beside()
        button("workspace-new-tab").tap()
        for item in ["Claude Code", "Terminal", "Browser", "Open with Options…", "Resume a Conversation…"] {
            XCTAssertTrue(menuButton(item).exists, item)
        }
        beside()
        // A Duo's column has both sides, the one in front selected; an
        // iPhone the other side's round control.
        let shown = element("form-shown")
        if shown.exists { XCTAssertTrue(shown.isSelected, shown.debugDescription) }
        button("change-form").tap()
        XCTAssertTrue(said("Claude Code is not done yet").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["Stop and Show Terminal"].exists, app.debugDescription)
        cancelQuestion("cancel-form")
        XCTAssertTrue(said("Claude Code is not done yet").waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(element("chat-field").exists, app.debugDescription)
        // Renaming asks for the name; Cancel keeps it.
        sessionMenu().tap()
        menuButton("Rename Tab…").tap()
        XCTAssertTrue(element("confirm-rename").waitForExistence(timeout: 5), app.debugDescription)
        cancelQuestion("cancel-rename")
        XCTAssertTrue(element("confirm-rename").waitForNonExistence(timeout: 5), app.debugDescription)
        // Closing asks with the tab's name, then says what closes, with Undo.
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        XCTAssertTrue(said("Close “Waiting”?").waitForExistence(timeout: 5), app.debugDescription)
        questionButton("confirm-close", "Close Tab").tap()
        let notice = said("“Waiting” is closing")
        XCTAssertTrue(notice.waitForExistence(timeout: 5), app.debugDescription)
        questionButton("undo-close", "Undo").tap()
        XCTAssertTrue(notice.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(chip.exists && chip.label.hasSuffix("Waiting"), app.debugDescription)
    }

    func testNewWorkspaceStartsFromOneFieldAndOpensIt() throws {
        try startProjectFixture(list: true)
        let field = newWork()
        // The session's own frame: who does it and where it starts stand over its field.
        XCTAssertTrue(app.navigationBars["New Work"].firstMatch.exists, app.debugDescription)
        choicesInSight()
        // Where nobody says otherwise it goes in the project's folder.
        let folder = workspacePlace("folder")
        XCTAssertTrue(folder.isSelected && !workspacePlace("branch").isSelected, app.debugDescription)
        onANewBranch()
        startWork("Check the flaky retry test", in: field, picture: "New work")
        // The app goes into the workspace when it is there.
        let tab = app.buttons.matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS 'Check the flaky retry test'"))
        XCTAssertTrue(tab.firstMatch.waitForExistence(timeout: 25), app.debugDescription)
        capture("Started", fold: false)
        // There and in the list it is called as it was written.
        showList()
        XCTAssertTrue(
            app.buttons["workspace-row-Check the flaky retry test"].firstMatch.waitForExistence(timeout: 10),
            app.debugDescription)
        // The branch was for that work alone.
        newWork()
        choicesInSight()
        XCTAssertTrue(folder.isSelected && !workspacePlace("branch").isSelected, app.debugDescription)
    }

    /// Another way to begin new work, over what the page stands on.
    private func startWay(_ kind: String) {
        // At the largest letters the three are one menu.
        let menu = app.buttons["new-workspace-kind"].firstMatch
        if menu.exists {
            menu.tap()
            menuButton(["project": "Existing Project", "new": "New Project", "none": "No Project"][kind] ?? kind).tap()
        } else {
            button("new-workspace-kind-" + kind).tap()
        }
    }

    /// Where the page says that the folder is, once it says so.
    @discardableResult private func startsIn(_ path: String) -> Bool { holds(element("new-workspace-path"), path) }

    /// The page of ada/NAME, which is chosen by its address.
    private func repository(_ name: String) {
        button("new-workspace-name").tap()
        button("start-find-clone").tap()
        let find = app.textFields["start-find"].firstMatch
        XCTAssertTrue(find.waitForExistence(timeout: 5), app.debugDescription)
        // Where the page stands on a repository its address is in the field.
        let clear = app.buttons["start-find-clear"].firstMatch
        if clear.exists { clear.tap() }
        find.typeText("github.com/ada/" + name)
        capture("A repository by its address", fold: false)
        button("start-find-ada/" + name).tap()
        XCTAssertTrue(holds(button("new-workspace-name"), name) && startsIn("/" + name), app.debugDescription)
    }

    /// The question about a folder is answered, where it is asked.
    private func trustIfAsked(before words: String) {
        let (allow, answer) = (element("ask-allow"), said(words))
        for _ in 0..<60 where !allow.exists && !answer.exists { usleep(500_000) }
        if allow.exists && !answer.exists { press(allow) }
        XCTAssertTrue(answer.waitForExistence(timeout: 30), app.debugDescription)
    }

    /// A project that is not there yet is made with the words that begin in it:
    /// its name is all that is asked, and nobody is asked about a folder that was
    /// made just now (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_STARTS=1).
    func testANewProjectIsMadeWithTheWordsThatBeginInIt() throws {
        try startsFixture()
        newWork()
        startWay("new")
        let name = element("new-workspace-project-name")
        XCTAssertTrue(name.waitForExistence(timeout: 5), app.debugDescription)
        // The keyboard is in the name: nothing else is missing.
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertEqual(button("start-workspace").label, "Name It")
        name.typeText("Hava Durumu")
        XCTAssertTrue(startsIn("/hava-durumu"), app.debugDescription)
        XCTAssertEqual(button("start-workspace").label, "Create")
        capture("A new project, named", fold: false)
        let field = element("new-workspace-task")
        field.tap()
        field.typeText("Show the weather")
        XCTAssertEqual(button("start-workspace").label, "Create & Start")
        capture("A new project with words", fold: false)
        button("start-workspace").tap()
        XCTAssertTrue(said("You said: Show the weather").waitForExistence(timeout: 40), app.debugDescription)
        XCTAssertFalse(element("ask-allow").exists, app.debugDescription)
        capture("Begun in a new project", fold: false)
        showList()
        let row = app.buttons["workspace-row-Hava Durumu"].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        // The name is there once: the page says so, and leads to it.
        newWork()
        startWay("new")
        name.typeText("Hava Durumu")
        XCTAssertTrue(holds(element("new-workspace-says"), "That name is taken"), app.debugDescription)
        capture("A name that is taken", fold: false)
        button("new-workspace-act-switchTo").tap()
        XCTAssertTrue(holds(button("new-workspace-name"), "Hava Durumu"), app.debugDescription)
    }

    /// A repository's address is all that is needed for work in it: it is cloned,
    /// its chat stands there meanwhile, and the words go once its folder is
    /// trusted (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_STARTS=1).
    func testARepositoryIsClonedWithTheWordsThatBeginInIt() throws {
        try startsFixture()
        newWork()
        repository("gum")
        let field = element("new-workspace-task")
        field.tap()
        field.typeText("Read it")
        XCTAssertEqual(button("start-workspace").label, "Clone & Start")
        capture("A repository with words", fold: false)
        button("start-workspace").tap()
        // The words stand in the chat from the press on.
        let allow = element("ask-allow")
        XCTAssertTrue(allow.waitForExistence(timeout: 60), app.debugDescription)
        XCTAssertTrue(said("Read it").exists, app.debugDescription)
        XCTAssertTrue(holds(element("ask-from"), "ada/gum"), app.debugDescription)
        capture("Asked about a clone", fold: false)
        press(allow)
        XCTAssertTrue(said("You said: Read it").waitForExistence(timeout: 30), app.debugDescription)
        showList()
        XCTAssertTrue(app.buttons["workspace-row-gum"].firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        // Asked for again, it is there already.
        newWork()
        button("new-workspace-name").tap()
        XCTAssertTrue(button("start-find-gum").waitForExistence(timeout: 5), app.debugDescription)
    }

    /// Without words a repository is cloned on its page, which is that project's
    /// from then on. One that is stopped, or cannot be cloned, gives the page
    /// back with everything that was written for it, in its chat too
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_STARTS=1).
    func testAClonesPageStandsUntilItIsThereOrComesBackWithItsWords() throws {
        try startsFixture()
        newWork()
        repository("gum")
        let (start, says) = (button("start-workspace"), element("new-workspace-says"))
        XCTAssertEqual(start.label, "Clone")
        start.tap()
        XCTAssertTrue(holds(says, "Cloned just now."), app.debugDescription)
        XCTAssertEqual(start.label, "Start")
        capture("Cloned without words", fold: false)

        // One whose server keeps it waiting, stopped on its page.
        repository("slow")
        start.tap()
        let stop = button("new-workspace-act-stop")
        capture("Being cloned on its page", fold: false)
        stop.tap()
        XCTAssertTrue(stop.waitForNonExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(holds(button("new-workspace-name"), "slow"), app.debugDescription)
        XCTAssertEqual(start.label, "Clone")

        // Stopped in its chat, with what was written there meanwhile.
        let field = element("new-workspace-task")
        field.tap()
        field.typeText("Read it")
        start.tap()
        let cloning = element("chat-cloning")
        XCTAssertTrue(cloning.waitForExistence(timeout: 30), app.debugDescription)
        write("And run it", in: element("chat-field"))
        XCTAssertTrue(element("chat-queue-edit-1").waitForExistence(timeout: 10), app.debugDescription)
        capture("Being cloned in its chat", fold: false)
        button("chat-cloning-stop").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(holds(field, "Read it") && holds(field, "And run it"), app.debugDescription)
        XCTAssertEqual(start.label, "Clone & Start")
        XCTAssertFalse(element("new-workspace-problem").exists, app.debugDescription)
        capture("Stopped, with its words", fold: false)

        // One that this computer cannot read is not begun with.
        repository("nowhere")
        XCTAssertTrue(holds(says, "Studio can’t read ada/nowhere."), app.debugDescription)
        XCTAssertFalse(["Clone", "Clone & Start"].contains(start.label), start.label)
        capture("Not to be read", fold: false)

        // One that fails on its way says why, and has the words that go along with it.
        repository("broken")
        XCTAssertEqual(start.label, "Clone & Start")
        start.tap()
        XCTAssertTrue(holds(says, "Couldn’t clone it", timeout: 60), app.debugDescription)
        XCTAssertTrue(holds(field, "Read it") && holds(field, "And run it"), app.debugDescription)
        capture("Not cloned", fold: false)
        // The computer takes the row of one away a moment after it said why.
        showList()
        for name in ["slow", "broken"] {
            XCTAssertTrue(
                app.buttons["workspace-row-" + name].firstMatch.waitForNonExistence(timeout: 20), app.debugDescription)
        }
    }

    /// A project of another computer goes on with here: it is cloned, and its
    /// private file is brought from there with the yes to its folder
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_STARTS=1 MS_TEST_FAR=1).
    func testAPrivateFileComesFromTheOtherComputerWithTheYes() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_FAR"] == "1" else {
            throw XCTSkip("Use two computers (MS_TEST_FAR=1 beside MS_TEST_STARTS=1).")
        }
        try startsFixture()
        newWork()
        button("new-workspace-name").tap()
        let gum = app.buttons["start-find-gum"].firstMatch
        XCTAssertTrue(gum.waitForExistence(timeout: 30), app.debugDescription)
        capture("The projects of both computers", fold: false)
        gum.tap()
        let (computer, says) = (button("new-workspace-computer"), element("new-workspace-says"))
        XCTAssertTrue(holds(computer, "workbench"), app.debugDescription)
        computer.tap()
        capture("What it means on each computer", fold: false)
        menuButton("Studio").tap()
        XCTAssertTrue(holds(computer, "Studio") && startsIn("/gum"), app.debugDescription)
        XCTAssertTrue(holds(says, ".env stays on workbench."), app.debugDescription)
        let field = element("new-workspace-task")
        field.tap()
        field.typeText("Read it")
        XCTAssertEqual(button("start-workspace").label, "Clone & Start")
        capture("What stays behind", fold: false)
        button("start-workspace").tap()
        let allow = element("ask-allow")
        XCTAssertTrue(allow.waitForExistence(timeout: 60), app.debugDescription)
        // Nothing is brought that nobody asked for.
        let env = element("ask-copy-.env")
        XCTAssertTrue(env.waitForExistence(timeout: 10), app.debugDescription)
        env.tap()
        capture("Asked with its private file", fold: false)
        press(allow)
        XCTAssertTrue(said("You said: Read it").waitForExistence(timeout: 30), app.debugDescription)
        XCTAssertTrue(
            self.computer("sed 's/^KEY/found/' ~/Developer/gum/.env ~/gum/.env 2>&1", shows: "found=workbench"),
            app.debugDescription)
    }

    /// Work in no project goes on in one: its page asks for a name, the
    /// conversation goes along whole, and Undo brings it back
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_STARTS=1).
    func testAConversationInNoProjectBecomesOneAndComesBack() throws {
        try startsFixture()
        let field = newWork()
        startWay("none")
        XCTAssertTrue(said("Nothing is added to your projects.").waitForExistence(timeout: 5), app.debugDescription)
        capture("No project", fold: false)
        field.tap()
        field.typeText("Name my photos")
        button("start-workspace").tap()
        trustIfAsked(before: "You said: Name my photos")
        sessionMenu().tap()
        menuButton("Turn into Project…").tap()
        let name = element("new-workspace-project-name")
        XCTAssertTrue(name.waitForExistence(timeout: 10), app.debugDescription)
        // Its computer is said, and what it is now is not offered.
        XCTAssertFalse(app.buttons["new-workspace-kind-none"].exists, app.debugDescription)
        capture("A conversation to turn into a project", fold: false)
        name.typeText("Photo names")
        XCTAssertTrue(startsIn("/photo-names"), app.debugDescription)
        XCTAssertEqual(button("start-workspace").label, "Turn into Project")
        button("start-workspace").tap()
        let moved = element("turned-into")
        XCTAssertTrue(moved.waitForExistence(timeout: 60), app.debugDescription)
        XCTAssertTrue(moved.label.contains("photo-names"), moved.label)
        XCTAssertTrue(said("You said: Name my photos").exists, app.debugDescription)
        capture("It goes on in its project", fold: false)
        showList()
        let row = app.buttons["workspace-row-Photo names"].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        row.tap()
        button("turn-back").tap()
        XCTAssertTrue(moved.waitForNonExistence(timeout: 30), app.debugDescription)
        XCTAssertTrue(said("You said: Name my photos").waitForExistence(timeout: 10), app.debugDescription)
        showList()
        XCTAssertTrue(row.waitForNonExistence(timeout: 10), app.debugDescription)
    }

    /// A computer with a repository to be cloned, and nothing in its list that
    /// these flows make.
    private func startsFixture() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_STARTS"] == "1" else {
            throw XCTSkip("Use a computer with a repository to clone (MS_TEST_STARTS=1, PROJECTS, CHAT_AGENT).")
        }
        try startProjectFixture(list: true)
    }

    /// What is written for new work stays: while its page is left, and where
    /// its start fails, then with why, and its row in the list leads back to
    /// it. Sent again, it starts.
    func testWhatIsWrittenForNewWorkStaysUntilItStarts() throws {
        // The branch chosen for it is gone from the computer.
        try startProjectFixture(
            list: true, arguments: ["-MoonshipTestTask", "Mend", "", "-MoonshipTestPlace", "topic/gone"])
        let name = "Mend the lock that waits"
        newWork().typeText(" the lock")
        showList()
        let field = newWork()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(holds(field, "Mend the lock"), app.debugDescription)
        field.typeText(" that waits")
        button("start-workspace").tap()
        XCTAssertTrue(element("new-workspace-problem").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(holds(element("new-workspace-task"), name), app.debugDescription)
        capture("A start that failed", fold: false)
        // Left and written on: it stands in the list, and leads back to its words.
        showList()
        let row = app.buttons["workspace-row-" + name].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 5), app.debugDescription)
        capture("A start that failed, in the list", fold: false)
        newWork().typeText("Something else")
        showList()
        row.tap()
        XCTAssertTrue(element("new-workspace-problem").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(holds(element("new-workspace-task"), name), app.debugDescription)
        // Chosen already, New Branch asks from which one, and takes main.
        choicesInSight()
        workspacePlace("branch").tap()
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'main'")).firstMatch.tap()
        XCTAssertTrue(element("new-workspace-problem").waitForNonExistence(timeout: 5), app.debugDescription)
        button("start-workspace").tap()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 25), app.debugDescription)
        // What was being written meanwhile is in the field again.
        showList()
        XCTAssertTrue(holds(newWork(), "Something else"), app.debugDescription)
    }

    /// New work over a chat that is being read, asked with ⌘N: its field has
    /// the keyboard, and back in the chat what was read is where it was
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testCommandNOverAChatLeavesItWhereItWasRead() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("day 1", answered: "Paragraph 20 of turn 1")
        // The answer is one element, longer than the screen.
        let read = said("Paragraph 1 of turn 1")
        let end = read.frame.minY
        element("chat-feed").swipeDown()
        sleep(2)
        let place = read.frame.minY
        XCTAssertGreaterThan(place, end + 60, "The chat is not scrolled.")
        connectSimulatedKeyboard()
        app.typeKey("n", modifierFlags: .command)
        let field = element("new-workspace-task")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        app.typeText("Another one")
        XCTAssertTrue(holds(field, "Another one"), app.debugDescription)
        // A narrow screen goes back; beside the list the chat's row is pressed.
        let back = app.buttons["new-workspace-back"].firstMatch
        if back.exists { back.tap() } else { button("workspace-row-day 1").tap() }
        XCTAssertTrue(field.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(read.waitForExistence(timeout: 10), app.debugDescription)
        sleep(1)
        XCTAssertEqual(read.frame.minY, place, accuracy: 2, app.debugDescription)
        capture("Back where the chat was read", fold: false)
        // Asked for while the chat was written in, Back goes on with that.
        XCTAssertTrue(typeInChat("half a"), app.debugDescription)
        connectSimulatedKeyboard()
        app.typeKey("n", modifierFlags: .command)
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        guard back.waitForExistence(timeout: 2) else { return }
        back.tap()
        let message = element("chat-field")
        XCTAssertTrue(message.waitForExistence(timeout: 5), app.debugDescription)
        sleep(1)
        app.typeText(" thought")
        XCTAssertTrue(holds(message, "half a thought"), app.debugDescription)
    }

    /// An answer's link to a file opens the file beside the chat, at its line;
    /// one to a file elsewhere, which is not there, says so.
    func testAFileAnAnswerLinksToOpensAtItsLine() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("[Guide](Guide.md:2) [Notes](/private/elsewhere/notes.txt)", answered: "You said: Guide Notes")
        capture("Links to files", fold: false)
        // The first words of an answer are one element to the test, so a
        // finger goes to where each link stands after "You said: ".
        func tap(_ link: CGFloat) {
            said("Claude Code said, You said: Guide Notes").coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.5))
                .withOffset(CGVector(dx: link, dy: 0)).tap()
        }
        tap(106)
        let editor = element("project-editor-actions")
        XCTAssertTrue(editor.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(button("workspace-file-Guide.md").exists, app.debugDescription)
        editor.tap()
        menuButton("Copy Path and Lines").tap()
        XCTAssertTrue(app.staticTexts["Copied Guide.md:2"].waitForExistence(timeout: 4), app.debugDescription)
        capture("The file at its line", fold: false)
        app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS 'Guide'")
        ).firstMatch.tap()
        XCTAssertTrue(said("Claude Code said, You said: Guide Notes").waitForExistence(timeout: 10), app.debugDescription)
        tap(154)
        XCTAssertTrue(app.staticTexts["There is no file at this path."].waitForExistence(timeout: 10), app.debugDescription)
        capture("A file elsewhere", fold: false)
        button("OK").tap()
    }

    /// A chat started on the phone, with the engine's stand-in for Claude Code
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1): its answer streams, it asks,
    /// Allow on the phone ends the turn; the list's waiting row opens on the
    /// question; the chat goes on as a Terminal, and back as a chat.
    /// What the agent looked at stands in the chat: under its step, small where the work is folded away, and large
    /// once it is pressed, with every other of the conversation a swipe away.
    func testThePicturesAnAgentLooksAtAreSeenInTheChat() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("look at the page", answered: "Seen.")
        let pictures = app.buttons.matching(identifier: "chat-picture")
        let loaded = pictures.matching(NSPredicate(format: "value == %@", "Loaded"))
        func all(_ count: Int) {
            let there = NSPredicate { _, _ in loaded.count == count && pictures.count == count }
            XCTAssertEqual(
                XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: there, object: nil)], timeout: 20), .completed,
                "\(loaded.count) of \(pictures.count), not \(count)")
        }
        // The work is folded away: its last ones stand there small, after how
        // many came before where there is no room for all.
        XCTAssertTrue(pictures.firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        let small = pictures.count
        all(small)
        let fold = element("chat-pictures-fold")
        XCTAssertEqual(fold.exists, small < 7)
        if small < 7 { XCTAssertEqual(fold.label, small == 6 ? "1 more picture" : "\(7 - small) more pictures") }
        capture("Pictures of folded work", fold: false)
        // Opened by one press on them, each stands under its step; from the
        // turn's head the line of its steps is opened too.
        if small < 7 {
            fold.tap()
        } else {
            app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Worked'")).firstMatch.tap()
            app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Read 7'")).firstMatch.tap()
        }
        XCTAssertTrue(said("shot.png").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(pictures.element(boundBy: 0).label, "Picture, shot.png")
        all(pictures.count)
        capture("Pictures under their steps", fold: false)
        // Pressed, it is large, and the others are a swipe away.
        pictures.element(boundBy: 0).tap()
        let place = element("look-place")
        XCTAssertTrue(place.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(place.label, "1 of 7")
        XCTAssertEqual(element("look-name").label, "shot.png")
        let large = element("look-picture")
        XCTAssertTrue(large.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(button("look-share").exists)
        capture("A picture large", fold: false)
        // Copied by its button and by a finger held on it.
        var times = UIPasteboard.general.changeCount
        func isCopied(_ how: String) {
            let there = NSPredicate { _, _ in UIPasteboard.general.changeCount != times && UIPasteboard.general.hasImages }
            XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: there, object: nil)], timeout: 5), .completed, how)
            times = UIPasteboard.general.changeCount
        }
        button("look-copy").tap()
        isCopied("by its button")
        large.press(forDuration: 0.9)
        let copy = app.menuItems["Copy"].firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        capture("A finger held on it", fold: false)
        copy.tap()
        XCTAssertTrue(copy.waitForNonExistence(timeout: 5), app.debugDescription)
        isCopied("by a finger held on it")
        func shows(_ words: String) {
            let there = NSPredicate(format: "label == %@", words)
            XCTAssertEqual(
                XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: there, object: place)], timeout: 5), .completed, place.label)
        }
        // In the window's own measure: the app's is that of the outer
        // screen, also while the iPhone Duo is open.
        func drag(_ from: CGVector, _ to: CGVector) {
            let page = app.windows.firstMatch
            page.coordinate(withNormalizedOffset: from).press(
                forDuration: 0.05, thenDragTo: page.coordinate(withNormalizedOffset: to), withVelocity: .fast, thenHoldForDuration: 0)
        }
        drag(CGVector(dx: 0.8, dy: 0.5), CGVector(dx: 0.2, dy: 0.5))
        shows("2 of 7")
        Thread.sleep(forTimeInterval: 0.8)
        capture("The next one", fold: false)
        // Closer, a swipe moves the picture and not the page. The one that is seen: the page before it is still there beside it.
        let wide = app.windows.firstMatch.frame.width
        let seen = try XCTUnwrap(
            app.images.matching(identifier: "look-picture").allElementsBoundByIndex.first { $0.frame.minX > -1 && $0.frame.maxX < wide + 1 }, app.debugDescription)
        for closer in ["fingers", "taps"] {
            if closer == "fingers" { seen.pinch(withScale: 2.5, velocity: 3) } else { seen.doubleTap() }
            Thread.sleep(forTimeInterval: 0.8)
            capture("Closer by \(closer)", fold: false)
            drag(CGVector(dx: 0.6, dy: 0.5), CGVector(dx: 0.4, dy: 0.5))
            Thread.sleep(forTimeInterval: 0.6)
            XCTAssertEqual(place.label, "2 of 7", closer)
            seen.doubleTap()
            Thread.sleep(forTimeInterval: 0.8)
        }
        drag(CGVector(dx: 0.2, dy: 0.5), CGVector(dx: 0.8, dy: 0.5))
        shows("1 of 7")
        // Drawn down, it goes.
        drag(CGVector(dx: 0.5, dy: 0.35), CGVector(dx: 0.5, dy: 0.85))
        XCTAssertTrue(place.waitForNonExistence(timeout: 5), app.debugDescription)
        // The one that had no room is the first of the rest; ✕ closes, too.
        let more = element("chat-pictures-more")
        XCTAssertEqual(more.exists, pictures.count < 7)
        if more.exists { more.tap() } else { pictures.element(boundBy: 6).tap() }
        shows("\(min(7, pictures.count + 1)) of 7")
        button("look-close").tap()
        XCTAssertTrue(place.waitForNonExistence(timeout: 5), app.debugDescription)
        capture("Back in the chat", fold: false)
        // A small one offers the same to a finger held on it.
        pictures.element(boundBy: 0).press(forDuration: 0.9)
        let share = app.buttons["Share…"].firstMatch
        XCTAssertTrue(share.waitForExistence(timeout: 5), app.debugDescription)
        capture("A finger held on a small one", fold: false)
        app.collectionViews.buttons["Copy"].firstMatch.tap()
        XCTAssertTrue(share.waitForNonExistence(timeout: 5), app.debugDescription)
        isCopied("a small one")

        // A photo the person sends stands over their words: Add, then Photo….
        button("chat-attach").tap()
        menuButton("Photo or Video…").tap()
        let photo = app.images.matching(identifier: "PXGGridLayout-Info").firstMatch
        XCTAssertTrue(photo.waitForExistence(timeout: 20), app.debugDescription)
        photo.tap()
        // In its bar, or on a cover in the column at the side; the field's own "+" is behind it.
        // The system names it Add, and says Done or Add.
        let chosen = app.buttons.matching(
            NSPredicate(format: "(identifier == 'Add' OR label == 'Add') AND identifier != 'chat-attach'")
        ).firstMatch
        XCTAssertTrue(chosen.waitForExistence(timeout: 5), app.debugDescription)
        chosen.tap()
        let message = element("chat-field")
        XCTAssertTrue(message.waitForExistence(timeout: 10), app.debugDescription)
        message.tap()
        message.typeText("Make it like this")
        // Closed before it is sent, the app has the photo with its words the next time.
        let photos = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Remove '"))
        XCTAssertTrue(photos.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        Thread.sleep(forTimeInterval: 1)
        openAgain(at: "look at the page")
        XCTAssertTrue(photos.firstMatch.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(element("chat-field").debugDescription.contains("Make it like this"), app.debugDescription)
        capture("A photo kept", fold: false)
        element("chat-send").tap()
        XCTAssertTrue(said("You said: Make it like this").waitForExistence(timeout: 30), app.debugDescription)
        all(pictures.count)
        capture("A photo sent", fold: false)
        pictures.element(boundBy: pictures.count - 1).tap()
        shows("8 of 8")
        capture("The photo large", fold: false)
        button("look-close").tap()
    }

    func testAChatStartedOnThePhoneAsksAndGoesOnAsATerminalAndBack() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        let field = newWork()
        chooseWorkspaceAgent("Claude Code")
        // As last chosen on this phone: a chat, or its Terminal.
        workspaceForm("Chat").tap()
        XCTAssertTrue(workspaceForm("Chat").isSelected && !workspaceForm("Terminal").isSelected, app.debugDescription)
        onANewBranch()
        startWork("Hello from the phone", in: field, picture: "New chat")
        // A new folder: the agent asks to be trusted, and the first words wait
        // behind the question; only its buttons answer it.
        let allow = element("ask-allow")
        XCTAssertTrue(allow.waitForExistence(timeout: 30), app.debugDescription)
        // What is asked, and about which folder: on which computer, and whole.
        XCTAssertTrue(said("Do you trust this folder?").exists, app.debugDescription)
        XCTAssertTrue(element("ask-place").label.hasPrefix("Studio · "), element("ask-place").debugDescription)
        XCTAssertEqual(allow.label, "Trust and Go On")
        XCTAssertTrue(button("ask-deny").label == "Don’t Trust")
        capture("Trust", fold: false)
        press(allow)
        XCTAssertTrue(allow.waitForNonExistence(timeout: 10), app.debugDescription)
        // The first words go as the first message; the answer streams in.
        XCTAssertTrue(said("You said: Hello from the phone").waitForExistence(timeout: 30), app.debugDescription)
        // Who trusted the folder stands over them, as it does for one that was not trusted.
        XCTAssertTrue(said("Trusted ").exists, app.debugDescription)
        let message = element("chat-field")
        XCTAssertTrue(message.waitForExistence(timeout: 5), app.debugDescription)
        capture("Answered", fold: false)

        // It asks; Allow on the phone, and the turn ends.
        write("approve the bench", in: message)
        XCTAssertTrue(allow.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("cargo bench idle_frames").exists, app.debugDescription)
        capture("Asks", fold: false)
        press(allow)
        XCTAssertTrue(said("Finished.").waitForExistence(timeout: 20), app.debugDescription)
        // The ended turn folds what was allowed: opened, the answer's line says who.
        let worked = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Worked for")).firstMatch
        XCTAssertTrue(worked.waitForExistence(timeout: 5), app.debugDescription)
        worked.tap()
        XCTAssertTrue(said(you).waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(allow.exists)

        // An edit: answered, its line opens to the change, as a step's.
        write("edit the renderer", in: message)
        XCTAssertTrue(allow.waitForExistence(timeout: 20), app.debugDescription)
        press(allow)
        let finished = app.descendants(matching: .any).matching(spoken("Finished."))
        XCTAssertTrue(finished.element(boundBy: 1).waitForExistence(timeout: 20), app.debugDescription)
        // The ended turn folds its steps and answers: opened, the answer's line.
        let folds = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Worked for"))
        folds.element(boundBy: folds.count - 1).tap()
        let edited = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'ask-line-' AND label CONTAINS %@", "render.rs")
        ).firstMatch
        XCTAssertTrue(edited.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.staticTexts["+c"].exists)
        edited.tap()
        XCTAssertTrue(app.staticTexts["+c"].waitForExistence(timeout: 5), app.debugDescription)
        capture("Edit answered", fold: false)

        // It asks again: the list's row waits, and opens on the question.
        write("approve once more", in: message)
        XCTAssertTrue(allow.waitForExistence(timeout: 20), app.debugDescription)
        showList()
        let row = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-row-' AND label CONTAINS %@", "Hello from the phone")
        ).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        let waiting = NSPredicate(format: "value CONTAINS %@", "cargo bench")
        XCTAssertTrue(
            XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: waiting, object: row)], timeout: 10)
                == .completed, row.debugDescription)
        capture("Waiting row", fold: false)
        // The list's foot, its search and New, floats over the last rows.
        let foot = element("new-workspace")
        if foot.exists && row.frame.maxY > foot.frame.minY { app.swipeUp() }
        row.tap()
        XCTAssertTrue(allow.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(allow.isHittable, app.debugDescription)
        press(allow)
        XCTAssertTrue(
            app.descendants(matching: .any).matching(spoken("Finished.")).element(
                boundBy: 2
            ).waitForExistence(timeout: 20), app.debugDescription)

        // On as the agent's own program in a Terminal, and back.
        // At work, it asks first, by the agent's name.
        write("wait for it", in: message)
        XCTAssertTrue(element("chat-stop").waitForExistence(timeout: 10), app.debugDescription)
        let other = button("change-form")
        XCTAssertEqual(other.label, "Show Terminal")
        other.tap()
        XCTAssertTrue(said("Claude Code is not done yet").waitForExistence(timeout: 5), app.debugDescription)
        capture("A chat not done yet", fold: false)
        button("Stop and Show Terminal").tap()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 20), app.debugDescription)
        let terminal = NSPredicate(format: "value CONTAINS %@", "Stand-in Claude Code in a terminal")
        XCTAssertTrue(
            XCTWaiter().wait(for: [XCTNSPredicateExpectation(predicate: terminal, object: grid)], timeout: 20)
                == .completed, grid.debugDescription)
        capture("As a Terminal", fold: false)
        // The tab's own menu has it in words, too: a long press of its chip.
        let chip = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND selected == true")).firstMatch
        XCTAssertTrue(chip.waitForExistence(timeout: 5), app.debugDescription)
        chip.press(forDuration: 1)
        menuButton("Show as Chat").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("wait for it").waitForExistence(timeout: 20), app.debugDescription)
        capture("Back as a chat", fold: false)
        // From its first words on.
        let first = said("You said: Hello from the phone")
        for _ in 0..<6 where !first.exists { element("chat-feed").swipeDown() }
        XCTAssertTrue(first.exists, app.debugDescription)
    }

    /// Claude Code's own questions, asked in a Terminal one after another,
    /// and what to change in its plan: answered from the chat, which says
    /// why an answer did not go and leads to the Terminal then
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testQuestionsAndAPlanAskedInATerminalAreAnsweredFromTheChat() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        func shows(_ words: String) -> Bool {
            XCTWaiter().wait(
                for: [
                    XCTNSPredicateExpectation(predicate: NSPredicate(format: "value CONTAINS %@", words), object: grid)
                ], timeout: 20) == .completed
        }
        button("keyboard").tap()
        app.typeText("\"$HOME/.local/bin/claude\"\n")
        XCTAssertTrue(shows("Stand-in Claude Code in a terminal"), app.debugDescription)
        app.typeText("begun in a terminal\n")
        XCTAssertTrue(shows("answered"), grid.debugDescription)
        app.typeText("box\n")
        XCTAssertTrue(shows("for shortcuts"), grid.debugDescription)
        app.typeText("ask three\n")
        let drawn = shows("Which database")
        capture("Asked in its Terminal", fold: false)
        XCTAssertTrue(drawn, grid.debugDescription)
        // Half an answer is typed there, and left.
        app.typeText("3")
        app.typeText("half")
        XCTAssertTrue(shows("3. half"), grid.debugDescription)
        // The card's first line: who asks and what, and which of how many.
        func asked(_ title: String, _ place: String?) {
            let head = app.descendants(matching: .any).matching(
                NSPredicate(format: "label CONTAINS %@", "Claude Code asks: \(title)")
            ).firstMatch
            XCTAssertTrue(head.waitForExistence(timeout: 10), app.debugDescription)
            if let place {
                XCTAssertTrue(head.label.contains(place), head.label)
            } else {
                XCTAssertFalse(head.label.contains(" of "), head.label)
            }
            // It takes a press once it has stood for a moment.
            Thread.sleep(forTimeInterval: 0.5)
        }
        button("change-form").tap()
        asked("Which database should the project use?", "1 of 3")
        let answer = app.buttons["ask-answer"].firstMatch
        XCTAssertFalse(answer.isEnabled)
        XCTAssertFalse(app.buttons["ask-terminal"].exists)
        XCTAssertEqual(answer.label, "Next")
        capture("A question asked in a Terminal", fold: false)
        // Two more are asked after it: once the choice was seen it goes.
        button("ask-choice-choice-2").tap()
        // It did not go: why, what was chosen still is, and the way there.
        XCTAssertTrue(said("There is an unsent answer in the Terminal.").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(button("ask-choice-choice-2").isSelected, app.debugDescription)
        capture("An answer that did not go", fold: false)
        button("ask-terminal").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        if !app.keyboards.firstMatch.exists { button("keyboard").tap() }
        app.typeText("\n")
        XCTAssertTrue(shows("Which checks"), grid.debugDescription)
        button("change-form").tap()
        // The next one is answered here, with words of one's own: they are
        // written in the field, and the field's send answers.
        asked("Which checks should run before a commit?", "2 of 3")
        XCTAssertFalse(said("There is an unsent answer").exists, app.debugDescription)
        button("ask-choice-choice-1").tap()
        button("ask-choice-choice-3").tap()
        let field = element("chat-field")
        field.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        field.typeText("and lint")
        // A test's own typing sends the keyboard away for a moment.
        Thread.sleep(forTimeInterval: 2)
        capture("Several choices and words", fold: false)
        // While the field is in use the card folds to its first line, above the field.
        XCTAssertFalse(answer.exists && answer.isHittable, app.debugDescription)
        button("chat-send").tap()
        asked("Where does it go out?", "3 of 3")
        // What was given is with the agent, and not in the field for the next one.
        XCTAssertFalse((field.value as? String ?? "").contains("lint"), app.debugDescription)
        // Longer words grow the field; a choice is the answer in their place.
        if !app.keyboards.firstMatch.exists { field.tap() }
        field.typeText("To those who asked for it first, and to all the others a week later")
        Thread.sleep(forTimeInterval: 2)
        capture("Longer words of one's own", fold: false)
        // On an iPad they fit on one line.
        XCTAssertTrue(field.frame.height > 36 || field.frame.width > 600, app.debugDescription)
        // The folded card opens again on a press, the keyboard going down.
        app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Where does it go out?")).firstMatch.tap()
        XCTAssertTrue(answer.waitForExistence(timeout: 5), app.debugDescription)
        button("ask-choice-choice-1").tap()
        XCTAssertTrue(button("ask-choice-choice-1").isSelected, app.debugDescription)
        answer.tap()
        // One was answered there: all are shown before they go.
        XCTAssertTrue(said("Claude Code asks: Send these answers?").waitForExistence(timeout: 10), app.debugDescription)
        capture("Before the answers go", fold: false)
        app.buttons["Submit Answers"].firstMatch.tap()
        XCTAssertTrue(said("Told: Which database").waitForExistence(timeout: 10), app.debugDescription)
        for words in [
            "Which database should the project use?  half", "Which checks should run before a commit?  Unit tests, Format, and lint",
            "Where does it go out?  GitHub",
        ] {
            XCTAssertTrue(said(words).waitForExistence(timeout: 5), "\(words): \(app.debugDescription)")
        }
        capture("What was decided stays", fold: false)
        // The words that were no answer stand in the field still, a message of their own.
        let message = element("chat-field")
        XCTAssertTrue((message.value as? String ?? "").contains("week later"), app.debugDescription)
        message.coordinate(withNormalizedOffset: CGVector(dx: 0.97, dy: 0.9)).tap()
        message.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 70))
        // A plan stands in the conversation; what to change in it goes with the no.
        write("plan burns", in: message)
        XCTAssertTrue(said("Claude Code asks: Start on this plan?").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("Landing burns start too late").exists, app.debugDescription)
        capture("A plan to start on", fold: false)
        // What to change is written in the field; the folded card opens on a
        // press and its Keep Planning takes the words along.
        message.tap()
        message.typeText("Leave out 2.")
        app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Start on this plan?")).firstMatch.tap()
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Keep Planning'")).firstMatch.tap()
        XCTAssertTrue(said("Told: to change: Leave out 2.").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts["You said, Leave out 2."].exists, app.debugDescription)
        capture("What to change in the plan", fold: false)
        // A lone question has no other to go on to.
        write("ask lone", in: message)
        asked("Tea or coffee?", nil)
        XCTAssertEqual(button("ask-skip").label, "Stop")
        button("ask-skip").tap()
        XCTAssertTrue(said("Stopped").waitForExistence(timeout: 10), app.debugDescription)
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        questionButton("confirm-close", "Close Tab").tap()
        XCTAssertTrue(questionButton("confirm-close", "Close Tab").waitForNonExistence(timeout: 10), app.debugDescription)
    }

    /// Claude Code leaves a conversation to the background and shows a list
    /// of those, then another: the chat is of the one its Terminal shows now
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testAChatIsOfTheConversationItsTerminalShowsNow() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        func shows(_ words: String) -> Bool {
            XCTWaiter().wait(
                for: [
                    XCTNSPredicateExpectation(predicate: NSPredicate(format: "value CONTAINS %@", words), object: grid)
                ], timeout: 20) == .completed
        }
        button("keyboard").tap()
        app.typeText("\"$HOME/.local/bin/claude\"\n")
        XCTAssertTrue(shows("Stand-in Claude Code in a terminal"), app.debugDescription)
        app.typeText("begun in a terminal\n")
        XCTAssertTrue(shows("answered"), grid.debugDescription)
        app.typeText("start Burns early burns\n")
        XCTAssertTrue(shows("started"), grid.debugDescription)
        app.typeText("box\n")
        XCTAssertTrue(shows("for shortcuts"), grid.debugDescription)
        // Left at the computer, while the chat is read here.
        app.typeText("in 12 park Landing\n")
        button("change-form").tap()
        XCTAssertTrue(
            said("Terminal answer to: begun in a terminal").waitForExistence(timeout: 10), app.debugDescription)
        // A list of sessions is no conversation: its Terminal is there again.
        XCTAssertTrue(grid.waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(shows("describe a task"), grid.debugDescription)
        XCTAssertTrue(app.buttons["change-form"].waitForNonExistence(timeout: 5), app.debugDescription)
        capture("A list of sessions has no chat", fold: false)
        if !app.keyboards.firstMatch.exists { button("keyboard").tap() }
        app.typeText("1")
        XCTAssertTrue(app.buttons["change-form"].waitForExistence(timeout: 10), app.debugDescription)
        button("change-form").tap()
        XCTAssertTrue(said("Background answer to: early burns").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(said("begun in a terminal").exists, app.debugDescription)
        // What is written goes to that one.
        write("and land", in: element("chat-field"))
        XCTAssertTrue(said("Terminal answer to: and land").waitForExistence(timeout: 10), app.debugDescription)
        capture("The chat of the session that is shown", fold: false)
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        questionButton("confirm-close", "Close Tab").tap()
        XCTAssertTrue(questionButton("confirm-close", "Close Tab").waitForNonExistence(timeout: 10), app.debugDescription)
    }

    /// An agent typed in a Terminal is put to sleep from the session's "…",
    /// which asks first where words stand there unsent. Its last screen stays
    /// and takes no letter. Its conversation is there to read, also once the
    /// app was closed, and the next message wakes it: the answer comes in the
    /// chat, and its Terminal lives again
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testTheNextMessageWakesAnAgentThatWasPutToSleep() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        let grid = beginAnAgentThatCanSleep()
        app.typeText("half a thought")
        XCTAssertTrue(holds(grid, "half a thought"), grid.debugDescription)
        let (lost, line) = (said("and did not send is lost."), element("sleep-line"))
        putToSleep()
        XCTAssertTrue(lost.waitForExistence(timeout: 10), app.debugDescription)
        capture("What its sleep would lose", fold: false)
        cancelQuestion("sleep-cancel")
        XCTAssertTrue(lost.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(line.exists, app.debugDescription)
        putToSleep()
        XCTAssertTrue(lost.waitForExistence(timeout: 10), app.debugDescription)
        questionButton("sleep-put", "Put to Sleep").tap()
        XCTAssertTrue(line.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("is asleep.").waitForExistence(timeout: 5), app.debugDescription)
        capture("Asleep in its Terminal", fold: false)
        if !app.keyboards.firstMatch.exists { button("keyboard").tap() }
        app.typeText("not for anybody")
        XCTAssertFalse(holds(grid, "not for anybody", timeout: 2), grid.debugDescription)
        XCTAssertTrue(line.exists, app.debugDescription)

        button("change-form").tap()
        let note = said("Asleep. Your next message wakes it.")
        let before = said("Terminal answer to: begun in a terminal")
        XCTAssertTrue(note.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(before.exists, app.debugDescription)
        capture("Asleep in its chat", fold: false)

        app.terminate()
        app.launch()
        _ = element("chat-field").waitForExistence(timeout: 12)
        showList()
        let row = rowThatSays("Asleep")
        XCTAssertTrue(row.waitForExistence(timeout: 15), app.debugDescription)
        capture("Asleep in the list", fold: false)
        row.tap()
        if !note.waitForExistence(timeout: 5) { button("change-form").tap() }
        XCTAssertTrue(note.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(before.exists, app.debugDescription)

        write("after the night", in: element("chat-field"))
        XCTAssertTrue(said("Terminal answer to: after the night").waitForExistence(timeout: 30), app.debugDescription)
        XCTAssertTrue(note.waitForNonExistence(timeout: 5), app.debugDescription)
        sleep(2)
        XCTAssertEqual(count("after the night"), 1, app.debugDescription)
        capture("Woken by a message", fold: false)
        button("change-form").tap()
        // Its field is there again, without the words that were lost.
        XCTAssertTrue(holds(grid, "for shortcuts"), grid.debugDescription)
        XCTAssertFalse(holds(grid, "half a thought", timeout: 1), grid.debugDescription)
        XCTAssertFalse(line.exists, app.debugDescription)
        endTheAgent()
    }

    /// The same agent asleep, waking and awake, for the pictures.
    private func lookAtASleeper(_ name: String, turkish: Bool = false, large: Bool = false) throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(turkish: turkish, large: large)
        let grid = beginAnAgentThatCanSleep(slowly: true)
        putToSleep(turkish ? "Uykuya Al" : "Put to Sleep", picture: name + ", its row")
        XCTAssertTrue(element("sleep-line").waitForExistence(timeout: 20), app.debugDescription)
        capture(name + ", just now", fold: false)
        // What was said of it goes after a moment.
        sleep(7)
        capture(name + ", its Terminal", fold: false)
        button("change-form").tap()
        let note = said(turkish ? "Yazacağınız mesaj onu uyandırır." : "Your next message wakes it.")
        XCTAssertTrue(note.waitForExistence(timeout: 10), app.debugDescription)
        capture(name + ", its chat", fold: false)
        showList()
        capture(name + ", the list", fold: false)
        rowThatSays(turkish ? "Uykuda" : "Asleep").tap()
        if !note.waitForExistence(timeout: 5) { button("change-form").tap() }
        app.buttons[turkish ? "Uyandır" : "Wake"].firstMatch.tap()
        let wakes = said(turkish ? "Claude Code uyandırılıyor" : "Waking Claude Code")
        XCTAssertTrue(wakes.waitForExistence(timeout: 5), app.debugDescription)
        capture(name + ", waking", fold: false)
        XCTAssertTrue(wakes.waitForNonExistence(timeout: 20), app.debugDescription)
        XCTAssertFalse(note.exists, app.debugDescription)
        button("change-form").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        endTheAgent(turkish: turkish)
    }

    func testAnAgentAsleepAtTheLargestType() throws { try lookAtASleeper("Asleep at the largest type", large: true) }

    func testAnAgentAsleepInTurkish() throws { try lookAtASleeper("Asleep in Turkish", turkish: true) }

    /// A Claude Code typed in a new Terminal, which has answered once. It
    /// draws its own field from the start, as it does once it wakes: that
    /// takes a few seconds where it is to be looked at meanwhile.
    private func beginAnAgentThatCanSleep(slowly: Bool = false) -> XCUIElement {
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        button("keyboard").tap()
        if slowly {
            app.typeText(
                "(cd ~/.local/bin; mkdir -p now; mv claude now; "
                    + "printf '#!/bin/sh\\ncase \"$*\" in *--resume*) sleep 5;; esac\\n"
                    + "exec \"$HOME/.local/bin/now/claude\" \"$@\"\\n' > claude; chmod +x claude)\n")
        }
        app.typeText("touch ~/boxed; \"$HOME/.local/bin/claude\"\n")
        XCTAssertTrue(holds(grid, "for shortcuts"), grid.debugDescription)
        app.typeText("begun in a terminal\n")
        XCTAssertTrue(holds(grid, "answered"), grid.debugDescription)
        // It tells that its turn ended, as Claude Code does: only then does the
        // list hear anew whether it can sleep.
        app.typeText("status idle\n")
        XCTAssertTrue(holds(grid, "told"), grid.debugDescription)
        return grid
    }

    /// The row in the session's "…", which is off until the computer says
    /// that the agent rests.
    private func putToSleep(_ words: String = "Put to Sleep", picture: String? = nil) {
        for _ in 0..<8 {
            sessionMenu().tap()
            let row = menuButton(words)
            if row.isEnabled {
                if let picture { capture(picture, fold: false) }
                return row.tap()
            }
            dismissMenu()
        }
        XCTFail(app.debugDescription)
    }

    /// An agent's row in the list, by what it says.
    private func rowThatSays(_ words: String) -> XCUIElement {
        app.buttons.matching(
            NSPredicate(
                format: "(identifier BEGINSWITH 'agent-row-' OR identifier BEGINSWITH 'workspace-row-')"
                    + " AND value CONTAINS %@", words)
        ).firstMatch
    }

    /// Closes its tab; the next one in this home begins without a field again.
    private func endTheAgent(turkish: Bool = false) {
        let close = turkish ? "Sekmeyi Kapat" : "Close Tab"
        sessionMenu().tap()
        menuButton(close).tap()
        questionButton("confirm-close", close).tap()
        XCTAssertTrue(questionButton("confirm-close", close).waitForNonExistence(timeout: 10), app.debugDescription)
        let plain = "rm ~/boxed; cd ~/.local/bin; [ ! -e now/claude ] || mv -f now/claude claude; echo found=plain"
        XCTAssertTrue(computer(plain, shows: "found=plain"))
    }

    /// Codex and Antigravity typed in a shell are chats from their first
    /// message on, through the servers they run for themselves: what is said
    /// and allowed here is in the Terminal
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testACodexAndAnAntigravityInATerminalAreChatsToo() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-ins (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        for (program, name) in [("codex", "Codex"), ("agy", "Antigravity")] {
            newTab("Terminal")
            let grid = app.descendants(matching: .any).matching(
                NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
            ).firstMatch
            func shows(_ words: String) -> Bool {
                XCTWaiter().wait(
                    for: [
                        XCTNSPredicateExpectation(
                            predicate: NSPredicate(format: "value CONTAINS %@", words), object: grid)
                    ], timeout: 20) == .completed
            }
            button("keyboard").tap()
            app.typeText("\"$HOME/stand-ins/\(program)\"\n")
            XCTAssertTrue(shows("Stand-in \(name) in a terminal"), app.debugDescription)
            app.typeText("begun in a terminal\n")
            XCTAssertTrue(shows("You said: begun in a terminal"), grid.debugDescription)
            XCTAssertTrue(app.buttons["change-form"].waitForExistence(timeout: 10), app.debugDescription)
            button("change-form").tap()
            XCTAssertTrue(said("You said: begun in a terminal").waitForExistence(timeout: 10), app.debugDescription)
            capture("\(name) as a chat", fold: false)
            write("approve cargo bench", in: element("chat-field"))
            let allow = element("ask-allow")
            XCTAssertTrue(allow.waitForExistence(timeout: 20), app.debugDescription)
            capture("\(name) asks", fold: false)
            press(allow)
            XCTAssertTrue(said("Finished.").waitForExistence(timeout: 20), app.debugDescription)
            capture("\(name) went on", fold: false)
            if program == "agy" {
                write("list 12", in: element("chat-field"))
                XCTAssertTrue(said("Step 12").waitForExistence(timeout: 20), app.debugDescription)
                capture("A list of twelve", fold: false)
            }
            button("change-form").tap()
            XCTAssertTrue(grid.waitForExistence(timeout: 10), app.debugDescription)
            XCTAssertTrue(shows(program == "agy" ? "12. Step 12" : "Finished."), grid.debugDescription)
            sessionMenu().tap()
            menuButton("Close Tab").tap()
            questionButton("confirm-close", "Close Tab").tap()
            XCTAssertTrue(questionButton("confirm-close", "Close Tab").waitForNonExistence(timeout: 10), app.debugDescription)
        }
    }

    /// From the +: Codex as a chat of its own, whose turn goes on while its
    /// Terminal is shown and which loses what is taken back there, and
    /// Antigravity in a Terminal. Each tab is called by its conversation
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=every).
    func testCodexAsAChatAndAntigravityFromThePlusAreCalledByTheirConversations() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "every" else {
            throw XCTSkip("Use every stand-in (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=every).")
        }
        try startProjectFixture()
        func plus(_ agent: String, _ form: String, picture: String? = nil) {
            options(agent)
            choose("new-tab-open-as", form)
            if let picture { capture(picture, fold: false) }
            openWithOptions()
        }
        func front(_ name: String) {
            // A Duo's cover has no tabs over its keyboard.
            keyboardDown()
            let tab = app.buttons.matching(
                NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND selected == true AND label CONTAINS %@", name)
            ).firstMatch
            XCTAssertTrue(tab.waitForExistence(timeout: 20), "\(name): \(app.debugDescription)")
            XCTAssertTrue(tab.isHittable, "\(name) is out of sight: \(app.debugDescription)")
        }
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        func shows(_ words: String) -> Bool {
            XCTWaiter().wait(
                for: [
                    XCTNSPredicateExpectation(predicate: NSPredicate(format: "value CONTAINS %@", words), object: grid)
                ], timeout: 20) == .completed
        }

        plus("Codex", "Chat", picture: "New tab with every agent")
        let field = element("chat-field")
        XCTAssertTrue(field.waitForExistence(timeout: 20), app.debugDescription)
        front("Codex")
        // A project it does not know: whether to trust it comes first, and the words wait.
        let allow = element("ask-allow")
        XCTAssertTrue(allow.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertEqual(allow.label, "Trust and Go On")
        write("begun from the phone", in: field)
        // With the keyboard up its question is one line over the field.
        front("begun from the phone")
        capture("Codex asks for trust", fold: false)
        press(allow)
        XCTAssertTrue(said("You said: begun from the phone").waitForExistence(timeout: 20), app.debugDescription)
        // The turn goes on in its Terminal, and nobody is asked.
        write("slow and long", in: field)
        XCTAssertTrue(said("word9").waitForExistence(timeout: 20), app.debugDescription)
        capture("Codex works", fold: false)
        button("change-form").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(shows("resumed "), grid.debugDescription)
        XCTAssertFalse(said("Codex is not done yet").exists)
        capture("Codex in its Terminal", fold: false)
        // Taken back there, it is gone from the chat with its answer.
        button("keyboard").tap()
        app.typeText("/rewind\n")
        XCTAssertTrue(shows("rewinding"), grid.debugDescription)
        button("change-form").tap()
        XCTAssertTrue(said("You said: begun from the phone").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("slow and long").waitForNonExistence(timeout: 10), app.debugDescription)
        XCTAssertFalse(said("word9").exists, app.debugDescription)
        write("and once more", in: field)
        XCTAssertTrue(said("You said: and once more").waitForExistence(timeout: 20), app.debugDescription)
        front("begun from the phone")
        capture("Codex goes on", fold: false)

        plus("Antigravity", "Terminal")
        XCTAssertTrue(shows("Stand-in Antigravity in a terminal"), app.debugDescription)
        front("Antigravity")
        button("keyboard").tap()
        app.typeText("the rows once again\n")
        XCTAssertTrue(shows("You said: the rows once again"), grid.debugDescription)
        front("the rows once again")
        capture("Antigravity by its conversation", fold: false)
    }

    /// An agent at work in a Terminal is never stopped to go on as a chat
    /// without a yes; with it, Esc stops it, and the conversation goes on
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testAnAgentAtWorkIsStoppedForAChatOnlyWithAYes() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        button("workspace-new-tab").tap()
        capture("New tab with chats", fold: false)
        // Typed in a shell, as most people start it: the tab's program is the
        // shell, and only the agent's own word names it.
        menuButton("Terminal").tap()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        func shows(_ words: String) -> Bool {
            XCTWaiter().wait(
                for: [
                    XCTNSPredicateExpectation(predicate: NSPredicate(format: "value CONTAINS %@", words), object: grid)
                ], timeout: 20) == .completed
        }
        button("keyboard").tap()
        app.typeText("\"$HOME/.local/bin/claude\"\n")
        XCTAssertTrue(shows("Stand-in Claude Code in a terminal"), app.debugDescription)
        app.typeText("begun in a terminal\n")
        XCTAssertTrue(shows("answered"), grid.debugDescription)
        app.typeText("status working\n")
        XCTAssertTrue(shows("told"), grid.debugDescription)
        let other = button("change-form")
        if other.label == "Show as Chat" {
            // A computer that follows conversations (0.19) shows the one at work as a chat: nothing stops, nothing
            // is asked, and the Terminal comes back as it was.
            other.tap()
            XCTAssertTrue(
                said("Terminal answer to: begun in a terminal").waitForExistence(timeout: 20), app.debugDescription)
            XCTAssertFalse(said("Claude Code is not done yet").exists, app.debugDescription)
            capture("Shown as a chat", fold: false)
            XCTAssertEqual(button("change-form").label, "Show Terminal")
            button("change-form").tap()
            XCTAssertTrue(grid.waitForExistence(timeout: 10) && shows("told"), app.debugDescription)
            sessionMenu().tap()
            menuButton("Close Tab").tap()
            questionButton("confirm-close", "Close Tab").tap()
            XCTAssertTrue(questionButton("confirm-close", "Close Tab").waitForNonExistence(timeout: 10), app.debugDescription)
            return
        }
        XCTAssertEqual(other.label, "Continue as Chat")
        other.tap()
        let yes = button("Stop and Continue as Chat")
        capture("Not done yet", fold: false)
        XCTAssertTrue(said("Claude Code is not done yet").exists, app.debugDescription)
        let no = app.buttons["Cancel"].firstMatch
        if no.exists && no.isHittable {
            no.tap()
        } else {
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.15, dy: 0.33)).tap()
        }
        XCTAssertTrue(yes.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(grid.exists && button("change-form").label == "Continue as Chat", app.debugDescription)
        button("change-form").tap()
        button("Stop and Continue as Chat").tap()
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(
            said("Terminal answer to: begun in a terminal").waitForExistence(timeout: 20), app.debugDescription)
        capture("Goes on as a chat", fold: false)
        // The other flows find the strip of tabs as it was.
        sessionMenu().tap()
        menuButton("Close Tab").tap()
        questionButton("confirm-close", "Close Tab").tap()
        XCTAssertTrue(element("chat-field").waitForNonExistence(timeout: 10), app.debugDescription)
    }

    /// "What you write without a connection waits on the phone and is sent
    /// once" (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1), where the chat stays in
    /// view beside the list's Disconnect: written while the computer is
    /// disconnected, it waits; the app closed and opened again, it goes once.
    /// (Back on the same connection: ChatWithAnAgentOverABridge. Connect after
    /// Disconnect asks this fixture to sign in again: its key is the test's.)
    func testAMessageWrittenWithoutAConnectionGoesOnceAlsoAfterTheAppOpensAgain() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        guard app.windows.firstMatch.frame.width >= 700 else {
            throw XCTSkip("Only a wide screen keeps a chat in view beside the list's Disconnect.")
        }
        startChat("Before the trip")
        let message = element("chat-field")

        disconnectStudio()
        XCTAssertTrue(message.waitForExistence(timeout: 5), app.debugDescription)
        write("Written offline", in: message)
        XCTAssertTrue(element("chat-outbox-card").waitForExistence(timeout: 5), app.debugDescription)
        capture("Waits offline", fold: false)
        sleep(2)
        XCTAssertEqual(count("You said: Written offline"), 0)

        openAgain(at: "Before the trip")
        XCTAssertTrue(said("You said: Written offline").waitForExistence(timeout: 30), app.debugDescription)
        sleep(2)
        XCTAssertEqual(count("You said: Written offline"), 1)
        XCTAssertEqual(count("Written offline"), 1)
        XCTAssertFalse(element("chat-outbox-card").exists)
        capture("Sent once", fold: false)
    }

    /// Words written without a connection stay over the older ones its
    /// computer kept, also where the app was closed before it was reached
    /// (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testWordsWrittenWithoutAConnectionStandOnceTheComputerIsReached() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("Before the trip")
        XCTAssertTrue(typeInChat("Draw"), app.debugDescription)
        // Its computer is told a moment after one stops.
        sleep(3)
        openAgain(at: "Before the trip", steps: "chat:Before the trip,wait:1500,offline")
        XCTAssertTrue(said("Studio is not connected").waitForExistence(timeout: 30), app.debugDescription)
        let field = element("chat-field")
        XCTAssertTrue(holds(field, "Draw"), app.debugDescription)
        // A test's own tap on a field lands on its first letter: this one is behind the last.
        field.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5)).tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(typeInChat(" the ring"), app.debugDescription)
        sleep(2)
        field.typeText(" in blue")
        sleep(1)
        capture("Written out of reach", fold: false)
        openAgain(at: "Before the trip")
        XCTAssertTrue(field.waitForExistence(timeout: 10), app.debugDescription)
        sleep(4)
        XCTAssertEqual(words(of: field), "Draw the ring in blue", app.debugDescription)
        capture("What was written out of reach", fold: false)
    }

    /// Half a message in a chat, then a review's note sent to it from another
    /// tab: the note stands after it in the field, and both are there still
    /// as the app is opened again (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testAReviewsNoteStandsAfterWhatIsHalfWrittenInItsChat() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("Draw the ring")
        XCTAssertTrue(typeInChat("Half a thought"), app.debugDescription)
        // Over the keyboard a Duo's cover has no room for "+".
        keyboardDown()
        newTab("Terminal")
        let shell = app.buttons["keyboard"].firstMatch
        XCTAssertTrue(shell.waitForExistence(timeout: 15), app.debugDescription)
        run("echo ten > rows.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(diffLine("ten").waitForExistence(timeout: 8), app.debugDescription)
        diffLine("ten").tap()
        let note = element("review-message")
        XCTAssertTrue(note.waitForExistence(timeout: 5), app.debugDescription)
        note.typeText("Why a tenth?")
        button("review-save").tap()
        button("review-draft").tap()
        let field = element("chat-field")
        XCTAssertTrue(field.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(holds(field, "Why a tenth?", timeout: 5), app.debugDescription)
        XCTAssertTrue(words(of: field).hasPrefix("Half a thought\n\n"), words(of: field))
        capture("A note after half a message", fold: false)
        let whole = words(of: field)
        openAgain(at: "Draw the ring")
        XCTAssertTrue(field.waitForExistence(timeout: 10), app.debugDescription)
        sleep(3)
        XCTAssertEqual(words(of: field), whole, app.debugDescription)
    }

    /// What was begun before a question came is no answer to it: sent, it
    /// waits as a message of its own. What is written under the question is
    /// its answer (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).
    func testWordsBegunBeforeAQuestionAreAMessageOfTheirOwn() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture(list: true)
        startChat("Draw the ring")
        write("wait for it", in: element("chat-field"))
        XCTAssertTrue(element("chat-stop").waitForExistence(timeout: 10), app.debugDescription)
        queue("question")
        // Stopped, the one that waits goes on by hand: time to begin another.
        XCTAssertTrue(element("chat-queue-card-0").waitForExistence(timeout: 10), app.debugDescription)
        keyboardDown()
        button("chat-stop").tap()
        let resume = app.buttons["chat-queue-resume"].firstMatch
        XCTAssertTrue(resume.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(typeInChat("And then the box"), app.debugDescription)
        keyboardDown()
        resume.tap()
        XCTAssertTrue(said("Claude Code asks: Which color?").waitForExistence(timeout: 20), app.debugDescription)
        let field = element("chat-field")
        XCTAssertEqual(words(of: field), "And then the box", app.debugDescription)
        capture("A question over words begun before it", fold: false)
        // The card is one line while one writes, and opens at a tap.
        func opened(_ id: String) -> XCUIElement {
            if !element(id).waitForExistence(timeout: 3) {
                app.buttons.matching(NSPredicate(format: "label CONTAINS %@", "Claude Code asks: Which color?"))
                    .firstMatch.tap()
            }
            return button(id)
        }
        // A choice leaves them where they are, and so does its answer.
        opened("ask-choice-choice-1").tap()
        XCTAssertEqual(words(of: field), "And then the box", app.debugDescription)
        button("chat-send").tap()
        XCTAssertTrue(element("chat-queue-card-0").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(words(of: field).isEmpty, app.debugDescription)
        XCTAssertTrue(said("Claude Code asks: Which color?").exists, app.debugDescription)
        opened("ask-answer").tap()
        XCTAssertTrue(said("Claude Code asks: Which sizes?").waitForExistence(timeout: 10), app.debugDescription)
        // Written under it, they are its answer.
        XCTAssertTrue(typeInChat("Medium"), app.debugDescription)
        capture("An answer of one's own", fold: false)
        button("chat-send").tap()
        let answers = said("Answers: ")
        XCTAssertTrue(answers.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(answers.label.contains("Red") && answers.label.contains("Medium"), answers.label)
        // Then the message goes.
        XCTAssertTrue(said("You said: And then the box").waitForExistence(timeout: 30), app.debugDescription)
        capture("The answer, then the message", fold: false)
    }

    /// Closes the app and opens it again, at the chat of this workspace.
    /// `steps`: what the fixture does by itself then.
    private func openAgain(at name: String, steps: String? = nil) {
        app.terminate()
        let before = app.launchArguments
        if let steps { app.launchArguments += ["-MoonshipTestOpen", steps] }
        app.launch()
        app.launchArguments = before
        XCTAssertTrue(
            app.buttons["new-workspace"].waitForExistence(timeout: 12) || element("chat-field").exists, app.debugDescription)
        guard steps == nil, !element("chat-field").waitForExistence(timeout: 10) else { return }
        // The newest stands last: behind the end of a small screen, where the
        // flows before left workspaces of their own.
        let row = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-row-' AND label CONTAINS %@", name)
        ).firstMatch
        let list = app.collectionViews.containing(NSPredicate(format: "identifier BEGINSWITH 'workspace-row-'"))
            .firstMatch
        for _ in 0..<4 where !row.exists || !row.isHittable { list.swipeUp() }
        row.tap()
    }

    /// New workspace as a chat with Claude Code: its folder trusted, its first
    /// words answered: with themselves, as the stand-in does, or with others.
    private func startChat(_ words: String, answered: String? = nil) {
        let field = newWork()
        chooseWorkspaceAgent("Claude Code")
        workspaceForm("Chat").tap()
        startWork(words, in: field)
        // A folder not yet trusted asks first; one trusted before goes on.
        let allow = element("ask-allow")
        let answer = said(answered ?? "You said: " + words)
        for _ in 0..<60 where !allow.exists && !answer.exists { usleep(500_000) }
        if allow.exists && !answer.exists { press(allow) }
        XCTAssertTrue(answer.waitForExistence(timeout: 30), app.debugDescription)
    }

    /// How a chat names this device's own answers.
    private var you: String {
        UIDevice.current.userInterfaceIdiom == .pad ? "you, on the iPad" : "you, on the iPhone"
    }

    /// The fixture computer disconnected on its own page; then the agents,
    /// as they were left.
    private func disconnectStudio() {
        openComputer()
        visibleButton("computer-disconnect").tap()
        XCTAssertTrue(app.buttons["computer-connect"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        homeTab("agents")
    }

    /// How many texts in the chat say exactly these words: the list's rows,
    /// which show what an agent says, aside.
    /// A chat's words as VoiceOver says them: who said them first.
    private func spoken(_ words: String) -> NSPredicate {
        NSPredicate(format: "label == %@ OR label ENDSWITH %@", words, " said, " + words)
    }

    private func count(_ words: String) -> Int {
        let exact = spoken(words)
        let rows = app.buttons.matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'workspace-row-' OR identifier BEGINSWITH 'agent-row-'"
                    + " OR identifier BEGINSWITH 'helper-'"))
        return app.staticTexts.matching(exact).count - rows.descendants(matching: .staticText).matching(exact).count
    }

    /// Allow as a person does: once the card takes presses, a card whose end
    /// is out of sight (the keyboard up) shows its end on the first press,
    /// and the second allows.
    private func press(_ allow: XCUIElement) {
        // A card that comes while one types takes nothing for a moment.
        XCTAssertTrue(allow.wait(for: \.isEnabled, toEqual: true, timeout: 5), app.debugDescription)
        allow.tap()
        if !allow.waitForNonExistence(timeout: 2) { allow.tap() }
        XCTAssertTrue(allow.waitForNonExistence(timeout: 10), app.debugDescription)
    }

    /// A long chat whose last turn streams (MS_TEST_CHAT_PLAY=1): a finger
    /// flings toward its beginning, and near where older items load drags
    /// without a glide; on the drag that crosses it the finger holds still
    /// while the page goes in. The app's meter (-MoonshipTestMeasureFinger)
    /// reads where each row in sight is on the screen around every page and
    /// every frame the finger holds still.
    func testOlderPagesGoInAboveWhatAFingerHolds() throws {
        try olderPagesGoInAboveWhatAFingerHolds(large: false)
    }

    /// The same at the largest type.
    func testOlderPagesGoInAboveWhatAFingerHoldsAtTheLargestType() throws {
        try olderPagesGoInAboveWhatAFingerHolds(large: true)
    }

    /// Away from the end of the long chat, one press goes back to it, where
    /// the words still stream; VoiceOver reads what is in sight from top to bottom.
    func testALongChatGoesBackToItsEndAndIsReadInOrder() throws {
        let feed = try openLongChat(arguments: [])
        XCTAssertFalse(app.buttons["chat-to-end"].exists)
        for _ in 0..<3 { feed.swipeDown(velocity: .fast) }
        button("chat-to-end").tap()
        XCTAssertTrue(app.buttons["chat-to-end"].waitForNonExistence(timeout: 5), app.debugDescription)
        let streaming = said("Streaming")
        XCTAssertTrue(streaming.waitForExistence(timeout: 5) && streaming.isHittable, app.debugDescription)
        // None read after one it lies wholly above.
        func flat(_ node: XCUIElementSnapshot) -> [XCUIElementSnapshot] { [node] + node.children.flatMap(flat) }
        let snapshot = try feed.snapshot()
        let read = flat(snapshot).filter {
            [.staticText, .button].contains($0.elementType) && !$0.frame.isEmpty && $0.frame.intersects(snapshot.frame)
        }.map(\.frame)
        XCTAssertGreaterThan(read.count, 3, feed.debugDescription)
        for (a, b) in zip(read, read.dropFirst()) {
            XCTAssertGreaterThan(b.maxY, a.minY, "\(a) is read before \(b)")
        }
        capture("Long chat", fold: false)
    }

    /// What a turn came to, a command and code are copied by the button
    /// beside them, which says so; a command stands whole in its opened
    /// step; and About says how full the conversation is
    /// (MS_TEST_CHAT_PLAY=copy).
    func testAnAnswerAndACommandAreCopiedAndAboutSaysHowFullItIs() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "copy" else {
            throw XCTSkip("Play the conversation to copy from in the fixture (MS_TEST_CHAT_PLAY=copy).")
        }
        continueAfterFailure = false
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        openShellWorkspace()
        openTab("Copying")
        XCTAssertTrue(element("chat-feed").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("Idle frames cost nothing now").waitForExistence(timeout: 10), app.debugDescription)
        // One under each answer, as wide as a finger.
        let copies = app.buttons.matching(identifier: "chat-copy")
        XCTAssertEqual(copies.count, 2, app.debugDescription)
        let last = copies.element(boundBy: 1)
        XCTAssertGreaterThanOrEqual(min(last.frame.width, last.frame.height), 43)
        capture("To copy", fold: false)
        last.tap()
        wait(for: last, label: "Copied")
        wait(for: last, label: "Copy")
        // The turn opened, and its command.
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Worked for 1 m 12 s'")).firstMatch.tap()
        let step = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Ran'")).firstMatch
        XCTAssertTrue(step.waitForExistence(timeout: 5), app.debugDescription)
        step.tap()
        let command = app.buttons["chat-copy-command"]
        XCTAssertTrue(command.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(
            app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'basename' AND label ENDSWITH 'done'"))
                .firstMatch.exists, app.debugDescription)
        command.tap()
        wait(for: command, label: "Copied")
        capture("A command, whole", fold: false)
        // What was copied is what is pasted.
        let field = element("chat-field")
        field.tap()
        field.press(forDuration: 1.2)
        let paste = app.menuItems["Paste"].firstMatch
        XCTAssertTrue(paste.waitForExistence(timeout: 5), app.debugDescription)
        paste.tap()
        let pasted = NSPredicate(format: "value BEGINSWITH 'for crate in' AND value ENDSWITH 'done'")
        XCTAssertEqual(
            XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: pasted, object: field)], timeout: 5), .completed,
            app.debugDescription)
        // How full the conversation is stands on its About page.
        keyboardDown()
        sleep(1)
        let foot = field.frame.maxY
        guard let about = menuItem("chat-menu-about", "About") else { return XCTFail(app.debugDescription) }
        about.tap()
        let full = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS '84K / 1M tokens'"))
        XCTAssertTrue(full.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        capture("How full it is", fold: false)
        // Left, it leaves the chat as it was: on a narrow screen without the
        // places under it.
        back()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        sleep(1)
        XCTAssertEqual(field.frame.maxY, foot, accuracy: 1, app.debugDescription)
        capture("The chat again", fold: false)
    }

    /// Words are marked over the paragraphs of a chat, its list, its code and
    /// its table, and with a finger at an edge over what was not in sight
    /// (MS_TEST_CHAT_PLAY=mark).
    func testWordsAreMarkedOverAllOfAChat() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "mark" else {
            throw XCTSkip("Play the conversation to mark words in in the fixture (MS_TEST_CHAT_PLAY=mark).")
        }
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        openShellWorkspace()
        openTab("Marking")
        let feed = element("chat-feed")
        XCTAssertTrue(feed.waitForExistence(timeout: 10), app.debugDescription)
        let (first, last) = (said("Alpha"), app.staticTexts["Omega"].firstMatch)
        XCTAssertTrue(last.waitForExistence(timeout: 10), app.debugDescription)
        let page = app.windows.firstMatch
        func point(_ x: CGFloat, _ y: CGFloat) -> XCUICoordinate {
            page.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: x - page.frame.minX, dy: y - page.frame.minY))
        }
        let copy = app.menuItems["Copy"].firstMatch
        var times = UIPasteboard.general.changeCount
        func copies(_ what: String) {
            XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
            capture(what, fold: false)
            copy.tap()
            let there = NSPredicate { _, _ in UIPasteboard.general.changeCount != times }
            XCTAssertEqual(XCTWaiter.wait(for: [XCTNSPredicateExpectation(predicate: there, object: nil)], timeout: 5), .completed, what)
            times = UIPasteboard.general.changeCount
        }
        // What was copied is what is pasted; the field is empty again after it.
        let field = element("chat-field")
        func pasted(isLong: Bool = false) -> String {
            field.tap()
            connectSimulatedKeyboard()
            app.typeKey("v", modifierFlags: .command)
            sleep(1)
            if isLong {
                // It goes beside the words, and becomes words again from its page.
                let piece = app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", "Pasted text")).firstMatch
                XCTAssertTrue(piece.waitForExistence(timeout: 5), app.debugDescription)
                piece.tap()
                XCTAssertTrue(element("pasted-words").waitForExistence(timeout: 5), app.debugDescription)
                element("pasted-words").tap()
                sleep(1)
                field.tap()
            }
            let words = field.value as? String ?? ""
            app.typeKey("a", modifierFlags: .command)
            field.typeText(XCUIKeyboardKey.delete.rawValue)
            keyboardDown()
            sleep(1)
            return words
        }
        // The last word of the answer, and from there up past the edge.
        last.press(forDuration: 0.8)
        copies("A word of the chat")
        XCTAssertEqual(pasted(), "Omega")
        last.press(forDuration: 0.8)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        let word = last.frame
        point(word.minX, word.minY - 3).press(
            forDuration: 0.1, thenDragTo: point(word.minX + 60, feed.frame.minY + 4), withVelocity: .slow, thenHoldForDuration: 3)
        copies("Up past the edge")
        let up = pasted(isLong: true)
        XCTAssertTrue(up.hasSuffix("Paragraph 24 is about pane 24: it keeps what it drew, and draws the rest again.\n\nOmega"), up)
        XCTAssertTrue(up.contains("Paragraph 8 is about"), up)
        // Down from the first word over everything there is.
        for _ in 0..<12 where !(first.exists && first.frame.minY > feed.frame.minY + 60) { feed.swipeDown(velocity: .fast) }
        // All of it down to the table in sight.
        point(feed.frame.midX, first.frame.midY).press(
            forDuration: 0.05, thenDragTo: point(feed.frame.midX, feed.frame.minY + 50), withVelocity: .slow, thenHoldForDuration: 0.2)
        first.press(forDuration: 0.8)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        let (start, cell) = (first.frame, app.staticTexts["2 ms"].firstMatch.frame)
        // The last handle hangs under its line, and so does the finger that has it.
        let end = point(start.minX + 41, start.maxY + 3)
        end.press(
            forDuration: 0.1, thenDragTo: point(cell.maxX + 20, cell.maxY + 3), withVelocity: .slow, thenHoldForDuration: 0.3)
        copies("Over a list, code and a table")
        XCTAssertEqual(
            pasted(),
            """
            Alpha

            What changed

            The renderer draws only what changed, and dirty says so.

            1. First the rows
            2. Then the columns
               - each by itself

            let rows = 4
            let columns = 2

            Part\tTime
            Rows\t4 ms
            Columns\t2 ms
            """)
        // A tap elsewhere lets it go, and the chat is scrolled with it still there.
        first.press(forDuration: 0.8)
        XCTAssertTrue(copy.waitForExistence(timeout: 5), app.debugDescription)
        feed.swipeUp(velocity: .slow)
        capture("Scrolled with a word marked", fold: false)
        point(feed.frame.midX, feed.frame.midY).tap()
        XCTAssertTrue(copy.waitForNonExistence(timeout: 5), app.debugDescription)
        capture("Nothing is marked", fold: false)
    }

    /// A Codex tells how full its conversation is and which sub-agents work
    /// on after its answer; a type of them is opened, used and made; and a
    /// Claude Code says why a choice cannot be made (MS_TEST_CHAT_PLAY=helpers).
    func testContextAndSubAgentsOfACodexAndAChoiceThatIsShut() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "helpers" else {
            throw XCTSkip("Play a Codex with sub-agents in the fixture (MS_TEST_CHAT_PLAY=helpers).")
        }
        try start()
        openTab("Retry tests")
        // It answered, and its two helpers work on: each stands in the chat with its stop, and what is in sight there is
        // not said over the field once more.
        let field = element("chat-field")
        XCTAssertTrue(element("chat-step-a1").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(element("chat-stop-step-a2").exists, app.debugDescription)
        XCTAssertTrue(element("chat-by-itself").waitForNonExistence(timeout: 3), app.debugDescription)
        capture("Helpers at work", fold: false)
        // How full it is, and not what fills it.
        panel("Context")
        button("chat-panel-context").tap()
        XCTAssertTrue(said("48K of 272K tokens · 18%").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(said("Codex says how full it is, not what fills it.").exists, app.debugDescription)
        XCTAssertTrue(said("224K · 82%").exists, app.debugDescription)
        capture("The total alone", fold: false)
        back()
        back()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        // Those at work and their types; a new one is a file of the project.
        panel("Sub-agents")
        XCTAssertTrue(element("chat-agent-open-reviewer").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("Survey the retry tests").exists, app.debugDescription)
        XCTAssertTrue(element("chat-stop-step-a1").exists, app.debugDescription)
        capture("Sub-agents", fold: false)
        let new = element("chat-agents-new")
        for _ in 0..<4 where !(new.exists && new.isHittable) { app.swipeUp(velocity: .slow) }
        new.tap()
        XCTAssertTrue(said("Made new-agent").waitForExistence(timeout: 10), app.debugDescription)
        let open = element("chat-agent-open-new-agent")
        for _ in 0..<4 where !(open.exists && open.isHittable) { app.swipeDown(velocity: .slow) }
        open.tap()
        let text = app.textViews.firstMatch
        XCTAssertTrue(text.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue((text.value as? String)?.contains("name = \"new-agent\"") == true, text.debugDescription)
        capture("A new type, to be written", fold: false)
        back()
        // Its name goes into the field, to be told what to do.
        let use = element("chat-agent-use-reviewer")
        for _ in 0..<4 where !(use.exists && use.isHittable) { app.swipeDown(velocity: .slow) }
        use.tap()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(holds(field, "Use the reviewer sub-agent to "), field.debugDescription)
        let keys = app.keyboards.firstMatch
        XCTAssertTrue(keys.waitForExistence(timeout: 5), app.debugDescription)
        app.typeText("read the change")
        XCTAssertTrue(holds(field, "Use the reviewer sub-agent to read the change"), field.debugDescription)
        XCTAssertLessThanOrEqual(field.frame.maxY, keys.frame.minY, "The keyboard stands under the field")
        capture("A type in the field", fold: false)
        keyboardDown()
        // What cannot be chosen now stands dim in the menu, with why.
        openTab("Cover screen")
        let chip = element("chat-model")
        XCTAssertTrue(chip.waitForExistence(timeout: 10), app.debugDescription)
        chip.tap()
        let model = menuButton("Model")
        XCTAssertTrue(model.exists && !model.isEnabled, app.debugDescription)
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).tap()
        element("chat-mode").tap()
        let full = menuButton("Full Access")
        XCTAssertTrue(full.exists && !full.isEnabled, full.debugDescription)
        XCTAssertTrue(said("Only where Claude Code was started with it.").exists, app.debugDescription)
        capture("A choice that is shut", fold: false)
        menuButton("What It May Do…").tap()
        let row = element("chat-access-full")
        XCTAssertTrue(row.waitForExistence(timeout: 5) && !row.isEnabled, app.debugDescription)
        XCTAssertTrue(element("chat-access-ask").isEnabled, app.debugDescription)
        capture("What it may do, one shut", fold: false)
    }

    /// The MCP servers of a chat say which are of the person's list, why one
    /// failed and which it has with the next message (MS_TEST_CHAT_PLAY=round).
    func testTheServersOfAChatSayWhichAreOfThePersonsList() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "round" else {
            throw XCTSkip("Play the chats of 0.29 in the fixture (MS_TEST_CHAT_PLAY=round).")
        }
        try start()
        openPlayed("Waiting")
        XCTAssertTrue(typeInChat("/mcp"), app.debugDescription)
        button("chat-send").tap()
        // They are a row of About's, one page further.
        let about = element("chat-about-mcp")
        XCTAssertTrue(about.waitForExistence(timeout: 10), app.debugDescription)
        capture("About, at the servers", fold: false)
        about.tap()
        XCTAssertTrue(element("mcp-server-github").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("1 of 3 connected").exists, app.debugDescription)
        capture("The servers of a chat", fold: false)
        for (name, words) in [
            ("github", ["Connected", "Your list"]),
            ("browser", ["Failed", "Yours", "It exited at start: port 9222 is taken."]),
            ("notes", ["Turned off", "This project"]),
            ("postgres", ["From your next message", "Your list"]),
        ] {
            let row = element("mcp-server-" + name)
            for _ in 0..<4 where !(row.exists && row.isHittable) { app.swipeUp(velocity: .slow) }
            for said in words { XCTAssertTrue(row.label.contains(said), row.debugDescription) }
        }
        // What the chat has not yet is turned neither off nor on there.
        XCTAssertTrue(element("mcp-toggle-notes").exists, app.debugDescription)
        XCTAssertFalse(element("mcp-toggle-postgres").exists, app.debugDescription)
        capture("The servers of a chat, their end", fold: false)
    }

    /// Notes on the lines of a plan go with the answer to it, stand under it
    /// as sent, and the next plan has none (MS_TEST_CHAT_PLAY=plan).
    func testNotesOnTheLinesOfAPlanGoWithItsAnswer() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "plan" else {
            throw XCTSkip("Play an agent that asks about a plan in the fixture (MS_TEST_CHAT_PLAY=plan).")
        }
        try start()
        openTab("Retries")
        let deny = element("ask-deny")
        XCTAssertTrue(deny.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(deny.label == "Keep Planning" && !element("ask-notes").exists, app.debugDescription)
        /// What the reader sees of the chat: between its head and its card.
        func show(_ words: XCUIElement) {
            let feed = element("chat-feed")
            for _ in 0..<8 {
                let seen = feed.frame
                if words.exists, words.frame.minY > seen.minY + 60, words.frame.maxY < deny.frame.minY - 170 { return }
                let up = words.exists && words.frame.minY > seen.midY
                // Not at the right edge, where the finger takes hold of the
                // list's indicator while that shows from the drag before.
                let from = feed.coordinate(withNormalizedOffset: CGVector(dx: 0.02, dy: 0.4))
                from.press(
                    forDuration: 0.05, thenDragTo: from.withOffset(CGVector(dx: 0, dy: up ? -110 : 110)),
                    withVelocity: .slow, thenHoldForDuration: 0.1)
            }
        }
        // A press on a step opens its line, among those around it.
        let step = said("Retry on every error")
        show(step)
        step.tap()
        let line = element("plan-line-6")
        XCTAssertTrue(line.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(line.isSelected && !element("plan-line-7").isSelected, app.debugDescription)
        XCTAssertTrue(app.staticTexts["Line 6"].exists, app.debugDescription)
        let words = element("plan-note-field")
        let keys = app.keyboards.firstMatch
        XCTAssertTrue(keys.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(element("plan-note-save").isEnabled)
        capture("The lines over the keyboard", fold: false)
        let ground = app.otherElements["inputView"].firstMatch
        let edge = [keys, ground].filter { $0.exists && !$0.frame.isEmpty }.map(\.frame.minY).min() ?? 0
        XCTAssertLessThanOrEqual(words.frame.maxY, edge, "The field stands over the keyboard")
        XCTAssertTrue(line.isHittable && line.frame.maxY <= words.frame.minY, "The line stands over the field")
        app.typeText("Only on 429 and 5xx.")
        capture("A note on a line", fold: false)
        XCTAssertTrue(line.isHittable && line.frame.maxY <= words.frame.minY, "The line stands over the field")
        button("plan-note-save").tap()
        // It stands under its line, and the card leads with it.
        let first = said("Your note · line 6 · not sent")
        XCTAssertTrue(first.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(said("1 note goes with your answer").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(deny.label, "Keep Planning with 1 Note")
        XCTAssertGreaterThan(first.frame.minY, step.frame.minY, "The note stands under its line")
        capture("Under its line", fold: false)
        // A second one, on more than one line: the first chosen, then the last.
        let third = said("Up to ten tries")
        show(third)
        third.tap()
        let last = element("plan-line-9")
        XCTAssertTrue(last.waitForExistence(timeout: 5), app.debugDescription)
        for _ in 0..<3 where !last.isHittable { line.swipeUp(velocity: .slow) }
        last.tap()
        XCTAssertTrue(app.staticTexts["Lines 7–9"].waitForExistence(timeout: 5), app.debugDescription)
        app.typeText("Five at most.")
        capture("A note on three lines", fold: false)
        button("plan-note-save").tap()
        XCTAssertTrue(said("2 notes go with your answer").waitForExistence(timeout: 5), app.debugDescription)
        // One is changed, deleted, and brought back.
        show(first)
        app.buttons.matching(identifier: "plan-note-edit").firstMatch.tap()
        XCTAssertTrue(element("plan-note-remove").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(holds(words, "Only on 429 and 5xx."), words.debugDescription)
        button("plan-note-remove").tap()
        let undo = element("session-undo")
        XCTAssertTrue(undo.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(said("1 note goes with your answer").exists, app.debugDescription)
        undo.tap()
        XCTAssertTrue(said("2 notes go with your answer").waitForExistence(timeout: 5), app.debugDescription)
        // A link in the plan is a link still, and its words can be chosen.
        let lead = said("says to wait longer each time")
        show(lead)
        lead.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: 30, dy: 11)).tap()
        XCTAssertTrue(questionButton("link-copy", "Copy Link").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(words.exists, app.debugDescription)
        cancelQuestion("link-cancel")
        lead.press(forDuration: 1)
        XCTAssertFalse(words.exists, app.debugDescription)
        let copy = app.menuItems["Copy"].firstMatch.exists || app.buttons["Copy"].firstMatch.exists
        capture("Its words can be chosen", fold: false)
        XCTAssertTrue(copy, app.debugDescription)
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.02)).tap()
        // While one writes, a press on the plan puts the keyboard away and no more.
        let field = element("chat-field")
        field.tap()
        XCTAssertTrue(keys.waitForExistence(timeout: 5), app.debugDescription)
        // On the first row of one that stands in sight, beside the way back to
        // the end: on an open Duo the card is over the next.
        let sight = element("chat-feed").frame.insetBy(dx: 0, dy: 14)
        let seen = [lead, step, third].first {
            $0.exists && sight.contains(CGPoint(x: $0.frame.midX, y: $0.frame.minY + 10))
        }
        try XCTUnwrap(seen, app.debugDescription).coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0))
            .withOffset(CGVector(dx: 0, dy: 10)).tap()
        XCTAssertTrue(keys.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(words.exists, app.debugDescription)
        capture("Two notes wait", fold: false)
        // They go with the no that is for them.
        XCTAssertEqual(deny.label, "Keep Planning with 2 Notes")
        deny.tap()
        let next = said("Up to five tries")
        XCTAssertTrue(next.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(deny.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(deny.label == "Keep Planning" && !element("ask-notes").exists, app.debugDescription)
        XCTAssertFalse((field.value as? String ?? "").contains("429"), app.debugDescription)
        capture("The next plan", fold: false)
        // And stand under the old one, with nothing to press.
        let sent = app.descendants(matching: .any).matching(
            NSPredicate(format: "label BEGINSWITH 'Your note · lines 7–9 · sent '")
        ).firstMatch
        for _ in 0..<6 where !(sent.exists && sent.isHittable) { element("chat-feed").swipeDown(velocity: .slow) }
        XCTAssertTrue(sent.exists, app.debugDescription)
        XCTAssertFalse(element("plan-note-edit").exists, app.debugDescription)
        capture("Sent, under the old plan", fold: false)
    }

    /// Under a finished turn stands what ran in it, over the files where
    /// something is wrong with it. What Ran opens from there, and a run in it
    /// to all it printed; left, the conversation stands where it was read. The
    /// commands without a row of their own are in their turn
    /// (MS_TEST_CHAT_PLAY=ran).
    func testWhatRanInATurnOpensAndTheConversationStaysWhereItWasRead() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "ran" else {
            throw XCTSkip("Play the turns that ran something in the fixture (MS_TEST_CHAT_PLAY=ran).")
        }
        try start()
        openTab("Fix the flaky retry test")
        func named(_ id: String, _ words: String) -> XCUIElement {
            app.buttons.matching(NSPredicate(format: "identifier == %@ AND label BEGINSWITH %@", id, words)).firstMatch
        }
        func ran(_ words: String) -> XCUIElement { named("chat-ran", words) }
        func run(_ words: String) -> XCUIElement { named("ran-run", words) }
        // The last turn: its tests ran before the page was changed again.
        let stale = ran("Tests passed before the last change")
        XCTAssertTrue(stale.waitForExistence(timeout: 10), app.debugDescription)
        let copy = try XCTUnwrap(app.buttons.matching(identifier: "chat-copy").allElementsBoundByIndex.last)
        XCTAssertLessThanOrEqual(stale.frame.maxY, copy.frame.midY, app.debugDescription)
        capture("Passed before the last change", fold: false)
        stale.tap()
        let tests = run("npm test, 96 passed · 8 s, Files changed after this.")
        XCTAssertTrue(tests.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(run("cargo clippy --all-targets, passed · 31 s").exists, app.debugDescription)
        XCTAssertTrue(said("4 other commands").exists && said("Allowed git push").exists, app.debugDescription)
        capture("What ran")
        button("Close").tap()
        // One further up. A run of it opens at its end, and all of what it
        // printed comes over that.
        let feed = element("chat-feed")
        let older = ran("418 tests passed")
        for _ in 0..<6 where !(older.exists && older.isHittable) { feed.swipeDown(velocity: .slow) }
        sleep(1)
        let place = older.frame.minY
        older.tap()
        let whole = run("cargo test --workspace, 418 passed, 3 skipped · 2 m 28 s")
        XCTAssertTrue(whole.waitForExistence(timeout: 5), app.debugDescription)
        whole.tap()
        let last = said("test result: ok. 418 passed")
        XCTAssertTrue(last.waitForExistence(timeout: 5), app.debugDescription)
        capture("What a run printed")
        // How it ended is in sight, also after folds, which make the sheet anew.
        XCTAssertLessThanOrEqual(last.frame.maxY, app.windows.firstMatch.frame.maxY, app.debugDescription)
        // However slow the finger, it takes the text along, and no further.
        let end = last.frame.minY
        let finger = presentedContent().coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4))
        finger.press(
            forDuration: 0.05, thenDragTo: finger.withOffset(CGVector(dx: 0, dy: 70)), withVelocity: 35,
            thenHoldForDuration: 0.1)
        XCTAssertEqual(last.frame.minY - end, 65, accuracy: 25, app.debugDescription)
        let first = said("running 418 tests")
        for _ in 0..<30 where !(first.exists && first.isHittable) { presentedContent().swipeDown(velocity: .fast) }
        XCTAssertTrue(first.isHittable, app.debugDescription)
        back()
        XCTAssertTrue(whole.waitForExistence(timeout: 5), app.debugDescription)
        button("Close").tap()
        sleep(1)
        XCTAssertEqual(older.frame.minY, place, accuracy: 1, app.debugDescription)
        // The command that is no run of tests and no check: in the turn.
        older.tap()
        button("ran-others").tap()
        XCTAssertTrue(app.navigationBars["What Ran"].waitForNonExistence(timeout: 5), app.debugDescription)
        let command = said("git status --short")
        for _ in 0..<4 where !command.waitForExistence(timeout: 2) { feed.swipeUp(velocity: .slow) }
        XCTAssertTrue(command.exists, app.debugDescription)
        capture("The commands of the turn", fold: false)
    }

    /// Opens one of the panels of the chat in front, from its "…".
    private func panel(_ words: String) {
        sessionMenu().tap()
        for item in ["Actions", "Panels", words] {
            let row = menuButton(item)
            scrollMenu(to: row)
            row.tap()
        }
    }

    private func wait(for element: XCUIElement, label: String) {
        let says = XCTNSPredicateExpectation(predicate: NSPredicate(format: "label == %@", label), object: element)
        XCTAssertEqual(XCTWaiter.wait(for: [says], timeout: 5), .completed, "\(label): \(element.debugDescription)")
    }

    /// Claude Code followed in its Terminal (MS_TEST_CHAT_PLAY=follow: a
    /// played chat the app reads as followed, -MoonshipTestTalks): a chat at
    /// once, its Terminal and back without a question while it goes on, the
    /// key bar with the Terminal only; what the chat can't show, there.
    func testAFollowedConversationIsShownAsAChatOrItsTerminalWhileItGoesOn() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "follow" else {
            throw XCTSkip("Play the followed conversation in the fixture (MS_TEST_CHAT_PLAY=follow).")
        }
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestTalks", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        openShellWorkspace()
        openTab("Claude Code")
        // A chat at once: written to in its Terminal, so no field here; Stop while it works.
        let feed = element("chat-feed")
        XCTAssertTrue(feed.waitForExistence(timeout: 10), app.debugDescription)
        let streaming = said("Measuring the list first")
        XCTAssertTrue(streaming.waitForExistence(timeout: 10), app.debugDescription)
        // VoiceOver says who: "Claude Code said, …", "You said, …".
        XCTAssertTrue(streaming.label.hasPrefix("Claude Code said, Measuring"), streaming.label)
        XCTAssertFalse(element("chat-field").exists)
        XCTAssertTrue(app.buttons["chat-stop"].exists, app.debugDescription)
        XCTAssertFalse(app.buttons["keyboard"].exists)
        // Written in its Terminal, as nearly all of it is: not said under each message.
        XCTAssertFalse(app.staticTexts.matching(NSPredicate(format: "label == 'Terminal'")).firstMatch.exists)
        let change = button("change-form")
        XCTAssertEqual(change.label, "Show Terminal")
        capture("Followed, as a chat", fold: false)
        // The last word streamed so far.
        func last() -> Int {
            app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'word'")).allElementsBoundByIndex
                .compactMap { $0.label.split(separator: " ").last.flatMap { Int($0.dropFirst(4)) } }.max() ?? 0
        }
        let before = last()
        // Its Terminal at once, no question; the key bar comes with it.
        change.tap()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.sheets.firstMatch.exists || app.alerts.firstMatch.exists, app.debugDescription)
        XCTAssertFalse(feed.exists)
        XCTAssertEqual(button("change-form").label, "Show as Chat")
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 5), app.debugDescription)
        capture("Followed, as its Terminal", fold: false)
        sleep(3)
        // Back: it went on meanwhile, nothing stopped.
        button("change-form").tap()
        XCTAssertTrue(feed.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(said("word\(before + 5)").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["chat-stop"].exists, app.debugDescription)
        // A note the chat can't show in full opens the Terminal.
        let note = app.buttons.matching(NSPredicate(format: "label == 'Show Terminal'")).allElementsBoundByIndex
            .first { $0.identifier != "change-form" }
        XCTAssertNotNil(note, app.debugDescription)
        // Stopped; the next turn asks what only its Terminal can answer.
        button("chat-stop").tap()
        XCTAssertTrue(said("Stopped after").waitForExistence(timeout: 10), app.debugDescription)
        let card = app.buttons["ask-terminal"]
        XCTAssertTrue(card.waitForExistence(timeout: 90), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Claude Code asks: Run this command?"].exists, app.debugDescription)
        capture("Followed, a card for its Terminal", fold: false)
        card.tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(button("change-form").label, "Show as Chat")
        // Once it can take a message here, the field stands as in any chat.
        button("change-form").tap()
        let field = element("chat-field")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        field.tap()
        app.typeText("Keep the benches")
        button("chat-send").tap()
        // What the card asks is answered in its Terminal alone: the message is no answer to it, but
        // waits its turn behind it, and the field says so.
        let waiting = element("chat-queue-card-0")
        XCTAssertTrue(waiting.waitForExistence(timeout: 10), app.debugDescription)
        let mine = NSPredicate(format: "label CONTAINS 'Keep the benches'")
        XCTAssertTrue(waiting.descendants(matching: .any).matching(mine).firstMatch.exists, app.debugDescription)
        XCTAssertEqual(
            element("chat-field-note").label, "It waits its turn: it goes once the question above is answered.",
            app.debugDescription)
        capture("Followed, written to here", fold: false)
    }

    /// The app begins on the tab it was left on. A conversation that goes on in its Terminal is there
    /// in the form it was left in: as a chat, and as its Terminal where that was chosen last.
    func testAFollowedConversationIsInItsFormWhenTheAppBeginsAnew() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "follow" else {
            throw XCTSkip("Play the followed conversation in the fixture (MS_TEST_CHAT_PLAY=follow).")
        }
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestTalks", "-MoonshipTestKeepTab", "-AppleLanguages", "(en)",
            "-AppleLocale", "en_US",
        ]
        app.launch()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        openShellWorkspace()
        openTab("Claude Code")
        let feed = element("chat-feed")
        XCTAssertTrue(feed.waitForExistence(timeout: 10), app.debugDescription)
        func again() {
            sleep(1)
            app.terminate()
            app.launch()
            XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        }
        again()
        XCTAssertTrue(feed.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(button("change-form").label, "Show Terminal")
        capture("Begun anew, as a chat", fold: false)
        button("change-form").tap()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        again()
        XCTAssertTrue(grid.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(button("change-form").label, "Show as Chat")
        XCTAssertFalse(feed.waitForExistence(timeout: 3), app.debugDescription)
        capture("Begun anew, as its Terminal", fold: false)
    }

    /// Opens the tab whose name holds these words. The last ones may lie past the edge of a narrow
    /// screen, under "+": the strip is moved until the whole of it is in sight.
    private func openTab(_ words: String) {
        let tab = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS %@", words)
        ).firstMatch
        let strip = element("workspace-tabs")
        // On the cover the tabs make room while one writes.
        if !strip.waitForExistence(timeout: 1) { button("keyboard").tap() }
        XCTAssertTrue(tab.waitForExistence(timeout: 5), app.debugDescription)
        for _ in 0..<4 where tab.frame.maxX > strip.frame.maxX {
            strip.coordinate(withNormalizedOffset: CGVector(dx: 0.9, dy: 0.5)).press(
                forDuration: 0.05, thenDragTo: strip.coordinate(withNormalizedOffset: CGVector(dx: 0.3, dy: 0.5)),
                withVelocity: .slow, thenHoldForDuration: 0.1)
        }
        tab.tap()
    }

    private func openLongChat(arguments: [String]) throws -> XCUIElement {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "1" else {
            throw XCTSkip("Play the long chat in the fixture (MS_TEST_CHAT_PLAY=1).")
        }
        continueAfterFailure = false
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"] + arguments
        app.launch()
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 12), app.debugDescription)
        openShellWorkspace()
        openTab("Long chat")
        let feed = element("chat-feed")
        XCTAssertTrue(feed.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("Streaming").waitForExistence(timeout: 10), app.debugDescription)
        return feed
    }

    /// A chat's head goes as one reads on and comes back as one goes up: the tabs leave their room to the
    /// words, which stay where a finger has them. In an iPhone's bar and in the first row of a Duo's cover.
    func testTheHeadOfAChatGoesAsOneReadsOnAndComesBack() throws {
        try headGoes(in: openLongChat(arguments: []), name: "Head of a long chat")
    }

    func testTheHeadOfAChatGoesAsOneReadsOnAlsoOnItsSide() throws {
        let feed = try openLongChat(arguments: [])
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        sleep(2)
        try headGoes(in: feed, name: "Head of a long chat on its side")
    }

    private func headGoes(in feed: XCUIElement, name: String) throws {
        let tabs = element("workspace-tabs")
        /// Beside the way to the end, which on its side takes most of the height.
        func drag(_ from: CGFloat, _ to: CGFloat, _ velocity: XCUIGestureVelocity) {
            feed.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: from)).press(
                forDuration: 0.01, thenDragTo: feed.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: to)),
                withVelocity: velocity, thenHoldForDuration: 0)
        }
        for _ in 0..<2 {
            drag(0.2, 0.9, .fast)
            XCTAssertTrue(tabs.waitForExistence(timeout: 5), app.debugDescription)
            sleep(1)
            let before = feed.frame
            capture(name, fold: false)
            drag(0.8, 0.3, .slow)
            XCTAssertTrue(tabs.waitForNonExistence(timeout: 5), app.debugDescription)
            sleep(1)
            XCTAssertGreaterThan(feed.frame.height, before.height + 24)
            XCTAssertEqual(feed.frame.maxY, before.maxY, accuracy: 1)
            capture(name + ", read on", fold: false)
            drag(0.3, 0.8, .slow)
            XCTAssertTrue(tabs.waitForExistence(timeout: 5), app.debugDescription)
            sleep(1)
            XCTAssertEqual(feed.frame.height, before.height, accuracy: 1)
        }
        // What is in the bar takes a press as before.
        button("workspace-new-tab").tap()
        XCTAssertTrue(app.buttons["Resume a Conversation…"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
    }

    private func olderPagesGoInAboveWhatAFingerHolds(large: Bool) throws {
        var arguments = ["-MoonshipTestMeasureFinger"]
        if large {
            arguments += [
                "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraExtraLarge.rawValue,
            ]
        }
        let feed = try openLongChat(arguments: arguments)
        let meter = element("chat-measure")
        XCTAssertTrue(meter.waitForExistence(timeout: 5), app.debugDescription)
        func measured() -> [String: Any] {
            let value = meter.value as? String ?? ""
            return (try? JSONSerialization.jsonObject(with: Data(value.utf8))) as? [String: Any] ?? [:]
        }
        // The meter begins four seconds after the list.
        let begun = Date()
        while measured()["frames"] == nil && Date().timeIntervalSince(begun) < 15 { sleep(1) }
        XCTAssertNotNil(measured()["frames"], meter.debugDescription)
        let from = feed.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.3))
        let to = feed.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.7))
        let screen = Double(feed.frame.height)
        // At the largest type the pages are too long for three of them. One may go in as the finger
        // comes to its stop, so that not each of them finds it still.
        let pages = large ? 2 : 3
        var result = measured()
        func enough() -> Bool {
            result["pages"] as? Int ?? 0 >= pages && result["pagesUnderAStillFinger"] as? Int ?? 0 >= 1
        }
        for _ in 0..<80 {
            let distance = result["beforeLoading"] as? Double ?? 0
            let down = { (by: Double) in from.withOffset(CGVector(dx: 0, dy: by)) }
            if distance > max(screen * 6, 4500) {
                from.press(
                    forDuration: 0.01, thenDragTo: to, withVelocity: XCUIGestureVelocity(6000), thenHoldForDuration: 0)
            } else if distance > max(screen * 1.7, 1300) {
                // It glides on for a thousand points more, however low the screen is.
                from.press(forDuration: 0.05, thenDragTo: to, withVelocity: .fast, thenHoldForDuration: 0.1)
            } else if distance > max(screen * 0.35, 180) {
                // So slow that it hardly glides, to just before where the next page is asked for.
                // Under ten points a finger moves nothing.
                from.press(
                    forDuration: 0.05, thenDragTo: down(min(distance - 150, screen * 0.4)),
                    withVelocity: XCUIGestureVelocity(200), thenHoldForDuration: 0.3)
            } else {
                // The meter tells twice a second: told the same again, the list is at rest there.
                usleep(600_000)
                result = measured()
                guard result["beforeLoading"] as? Double == distance else { continue }
                // Just past it: the finger is still by the time the page goes in.
                from.press(
                    forDuration: 0.05, thenDragTo: down(distance + 14), withVelocity: .fast, thenHoldForDuration: 2)
            }
            result = measured()
            if enough() { break }
        }
        print("Measured: \(result)")
        XCTAssertTrue(enough(), "\(result)")
        XCTAssertEqual(result["pageMovesOverHalfAPoint"] as? Int, 0, "\(result)")
        XCTAssertEqual(result["pagesWithoutARowInSight"] as? Int, 0, "\(result)")
        XCTAssertGreaterThan(result["stillFrames"] as? Int ?? 0, 0, "\(result)")
        XCTAssertEqual(result["stillOverHalfAPoint"] as? Int, 0, "\(result)")
        XCTAssertEqual(result["rowsUnlikeMeasured"] as? Int, 0, "\(result)")
        capture(large ? "Long chat held, largest type" : "Long chat held", fold: false)
    }

    // MARK: "+" of 0.25: profiles (MS_TEST_PROFILES=1)

    private func startProfiles(turkish: Bool = false, large: Bool = false, plans: String = "1") throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROFILES"] == plans else {
            throw XCTSkip("Use the profiles' stand-ins (MS_TEST_PROFILES=\(plans)).")
        }
        try start(turkish: turkish, large: large)
    }

    /// Waits until a control can be used: a menu of models once their list
    /// is here.
    @discardableResult private func enabled(_ element: XCUIElement, timeout: TimeInterval = 20) -> Bool {
        XCTWaiter().wait(
            for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "enabled == true"), object: element)],
            timeout: timeout) == .completed
    }

    /// Waits until an element says these words, as its name or its value.
    @discardableResult private func holds(_ element: XCUIElement, _ words: String, timeout: TimeInterval = 20) -> Bool {
        let predicate = NSPredicate(format: "value CONTAINS %@ OR label CONTAINS %@", words, words)
        let said = XCTNSPredicateExpectation(predicate: predicate, object: element)
        return XCTWaiter().wait(for: [said], timeout: timeout) == .completed
    }

    /// It says these words and no others.
    private func reads(_ element: XCUIElement, _ words: String) -> Bool {
        let said = XCTNSPredicateExpectation(predicate: NSPredicate(format: "value == %@", words), object: element)
        return XCTWaiter().wait(for: [said], timeout: 5) == .completed
    }

    /// An account in New Tab's menu: its agent's name, then its own and what its plan has left.
    private func account(_ words: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH %@", words)).firstMatch
    }

    /// Runs a line in a new Terminal of the computer, and waits for words on
    /// its screen: what the stand-ins wrote down is read there. The line is
    /// typed as `found''=`, so that its own echo never holds the words.
    private func computer(_ line: String, shows words: String) -> Bool {
        let line = line.replacingOccurrences(of: "found=", with: "found''=")
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 20), app.debugDescription)
        button("keyboard").tap()
        app.typeText(line + "\n")
        let seen = holds(grid, words)
        if !seen { XCTFail("\(line): \(grid.value ?? "")") }
        return seen
    }

    /// A chat's agent starts with its first message: one, with the folder
    /// trusted where it asks.
    private func firstMessage() {
        let field = element("chat-field")
        XCTAssertTrue(field.waitForExistence(timeout: 20), app.debugDescription)
        write("Hello", in: field)
        // With the keyboard up its question is one line over the field.
        keyboardDown()
        let allow = element("ask-allow")
        if allow.waitForExistence(timeout: 15) { press(allow) }
        XCTAssertTrue(said("You said: Hello").waitForExistence(timeout: 30), app.debugDescription)
    }

    /// New Tab names each account with what its plan has left; a press opens
    /// it in its own home, in the form the options last opened one in.
    func testNewTabNamesEachAccountWithItsPlanAndAPressOpensIt() throws {
        try startProfiles()
        options("Claude Code · Work")
        choose("new-tab-open-as", "Terminal")
        openWithOptions()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(holds(grid, "Stand-in Claude Code in a terminal"), app.debugDescription)
        button("workspace-new-tab").tap()
        XCTAssertTrue(account("Claude Code, Work · Not signed in").waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(account("Claude Code, Week 24% left").exists, app.debugDescription)
        XCTAssertTrue(account("Codex, Used up until ").exists, app.debugDescription)
        XCTAssertTrue(menuButton("Resume a Conversation…").exists && menuButton("Browser").exists)
        capture("New tab", fold: false)
        // In a Terminal again: how the options opened one is remembered.
        account("Claude Code, Work").tap()
        XCTAssertTrue(computer("[ $(grep -c work-home ~/started) = 2 ] && echo found=two", shows: "found=two"))
        // As a chat now, and so is the next.
        options("Claude Code · Work")
        choose("new-tab-open-as", "Chat")
        openWithOptions()
        firstMessage()
        XCTAssertTrue(computer("grep work-home ~/started | grep -q stream-json && echo found=chat", shows: "found=chat"))
    }

    /// The options start one with its own model and effort, which the
    /// profile keeps; back to Default starts it with neither, and the
    /// profile names neither. Arguments are the profile's: nothing is typed
    /// there (0.27).
    func testTheOptionsStartOneWithAModelEffortAndArgumentsAndGoBackToDefault() throws {
        try startProfiles()
        options("Claude Code · Work")
        XCTAssertTrue(app.staticTexts["Signed out on this computer. Start it in a Terminal to sign in."].exists)
        XCTAssertFalse(app.textFields.firstMatch.exists, app.debugDescription)
        XCTAssertTrue(enabled(element("new-tab-model")), app.debugDescription)
        choose("new-tab-model", "Haiku 5.5")
        choose("new-tab-effort", "Low")
        choose("new-tab-open-as", "Chat")
        capture("Options", fold: false)
        openWithOptions()
        firstMessage()
        XCTAssertTrue(
            computer(
                "grep work-home ~/started | grep -q -e '--model claude-haiku-5-5 --effort low' && echo found=all",
                shows: "found=all"))
        XCTAssertTrue(computer("grep -q -e --arguments -e resume ~/started || echo found=none", shows: "found=none"))
        // The profile's own from now on.
        options("Claude Code · Work")
        XCTAssertTrue(holds(element("new-tab-model"), "Haiku 5.5"), app.debugDescription)
        XCTAssertTrue(holds(element("new-tab-effort"), "Low"), app.debugDescription)
        // Back to the agent's own choice: the start alone takes it back, in a Terminal.
        choose("new-tab-model", "Default")
        XCTAssertFalse(element("new-tab-effort").exists)
        choose("new-tab-open-as", "Terminal")
        openWithOptions()
        XCTAssertTrue(
            computer(
                "grep work-home ~/started | tail -1 | grep -q -e --model -e --effort || echo found=neither",
                shows: "found=neither"))
        XCTAssertTrue(
            computer("grep -q -e model -e effort ~/config/profiles || echo found=unnamed", shows: "found=unnamed"))
        options("Claude Code · Work")
        XCTAssertTrue(holds(element("new-tab-model"), "Default"), app.debugDescription)
    }

    /// A workspace made with a profile and a model starts through that
    /// profile, and its row in the list says the profile's title
    /// (MS_TEST_PROFILES=1 MS_TEST_PROJECTS=1).
    func testAWorkspaceStartsThroughAProfileAndItsRowSaysSo() throws {
        try startProfiles()
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "1" else {
            throw XCTSkip("Use the projects fixture too (MS_TEST_PROJECTS=1).")
        }
        showList()
        let field = newWork()
        chooseWorkspaceAgent("Claude Code · Work")
        chooseWorkspace("Model", "Haiku 5.5")
        chooseWorkspace("Effort", "High")
        workspaceForm("Terminal").tap()
        onANewBranch()
        startWork("Profile task", in: field, picture: "New work with a profile")
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(
            computer(
                "grep work-home ~/started | grep -q -e '--model claude-haiku-5-5 --effort high' && echo found=made",
                shows: "found=made"))
        // Chosen for that start alone: the account has none of its own after it.
        XCTAssertTrue(
            computer("grep -q -e model -e effort ~/config/profiles || echo found=unnamed", shows: "found=unnamed"))
        showList()
        let row = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Claude Code · Work'")).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 15), app.debugDescription)
        capture("The list names the profile", fold: false)
        // The next one opens on the default account, and Work on its own model.
        showList()
        newWork()
        let chip = element("new-workspace-agent")
        XCTAssertFalse((chip.value as? String ?? "").contains("Work"), chip.debugDescription)
        chooseWorkspaceAgent("Claude Code · Work")
        XCTAssertTrue(holds(chip, "Claude Code · Work"), chip.debugDescription)
        XCTAssertFalse((chip.value as? String ?? "").contains("Haiku"), chip.debugDescription)
        onANewBranch()
        startWork("Default task", in: field, picture: "New work back at Default")
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(
            computer(
                "sleep 2; grep work-home ~/started | tail -1 | grep -q -e --model -e --effort || echo found=neither",
                shows: "found=neither"))
        showList()
        XCTAssertTrue(app.staticTexts["Default task"].firstMatch.waitForExistence(timeout: 15), app.debugDescription)
    }

    /// The options, for the pictures: a plan read, one used up, and an
    /// account signed out.
    private func lookAtTheOptions(_ name: String, agent: String = "Claude Code") {
        options(agent)
        XCTAssertTrue(element("new-tab-plan").waitForExistence(timeout: 10), app.debugDescription)
        enabled(element("new-tab-model"))
        capture(name, fold: false)
        for (account, state) in [("Codex", "used up"), ("Claude Code · Work", "signed out")] {
            choose("new-tab-agent", account)
            XCTAssertTrue(element("new-tab-plan").waitForExistence(timeout: 10), app.debugDescription)
            capture(name + ", " + state, fold: false)
        }
        XCTAssertTrue(element("new-tab-start").isHittable, "Open is in sight")
    }

    func testTheOptionsLook() throws {
        try startProfiles()
        lookAtTheOptions("Options")
    }

    func testTheOptionsAtTheLargestType() throws {
        try startProfiles(large: true)
        lookAtTheOptions("Options, largest type")
    }

    func testTheOptionsInTurkish() throws {
        try startProfiles(turkish: true)
        button("workspace-new-tab").tap()
        menuButton("Seçeneklerle Aç…").tap()
        XCTAssertTrue(element("new-tab-plan").waitForExistence(timeout: 10), app.debugDescription)
        capture("Options in Turkish", fold: false)
    }

    /// A computer of before profiles (MS_TEST_BIN of 0.24): a row for each
    /// agent, nothing of a plan, started as 0.24 did.
    func testAComputerOfBeforeProfilesStartsItsAgentsAsBefore() throws {
        try startProfiles()
        options("Codex")
        XCTAssertFalse(element("new-tab-plan").exists || element("new-tab-model").exists, app.debugDescription)
        capture("Options of before", fold: false)
        openWithOptions()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(holds(grid, "Stand-in Codex in a terminal"), app.debugDescription)
        XCTAssertTrue(computer("grep -q '^codex ' ~/started && echo found=codex", shows: "found=codex"))
        // No rings in its heading, and new work's agent is chosen in the same menu.
        showList()
        XCTAssertFalse(element("usage-rings").waitForExistence(timeout: 4), app.debugDescription)
        newWork()
        chooseWorkspaceAgent("Codex")
        XCTAssertTrue(holds(element("new-workspace-agent"), "Codex"), app.debugDescription)
        capture("New work of before", fold: false)
    }

    // MARK: Who does new work (0.27)

    /// The menu over new work's field starts another profile with the model
    /// and effort chosen there and the profile's own arguments, in that
    /// profile's home; the chip says who before it starts
    /// (MS_TEST_PROFILES=2 MS_TEST_PROJECTS=1).
    func testNewWorkStartsAnotherProfileWithItsArgumentsAndAModelAndEffort() throws {
        try startProfiles(plans: "2")
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "1" else {
            throw XCTSkip("Use the projects fixture too (MS_TEST_PROJECTS=1).")
        }
        showList()
        let field = newWork()
        let chip = element("new-workspace-agent")
        // Terminal only starts with nothing of an agent's.
        chooseWorkspaceAgent("Terminal Only")
        XCTAssertTrue(holds(chip, "Terminal Only"), chip.debugDescription)
        chip.tap()
        XCTAssertTrue(menuButton("Claude Code").exists, app.debugDescription)
        XCTAssertFalse(app.buttons["Model"].exists || workspaceForm("Chat").exists, app.debugDescription)
        menuButton("Claude Code · Work").tap()
        chooseWorkspace("Model", "Haiku 5.5")
        chooseWorkspace("Effort", "Low")
        // A press on the profile chosen keeps what was chosen.
        chooseWorkspaceAgent("Claude Code · Work")
        XCTAssertTrue(holds(chip, "Haiku 5.5 · Low"), chip.debugDescription)
        workspaceForm("Terminal").tap()
        startWork("Picked task", in: field, picture: "New work, the choices")
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(
            computer(
                "sleep 2; grep work-home ~/started | grep -e --chrome | grep -q -e '--model claude-haiku-5-5 --effort low' && echo found=all",
                shows: "found=all"))
    }

    /// Asked first: Open starts a Terminal of the profile with the model
    /// chosen there (MS_TEST_PROFILES=1).
    func testAskedFirstOpensATerminalWithTheModelChosen() throws {
        try startProfiles()
        options("Claude Code")
        XCTAssertTrue(element("new-tab-plan").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("24% left").exists, app.debugDescription)
        XCTAssertTrue(enabled(element("new-tab-model")), app.debugDescription)
        choose("new-tab-model", "Haiku 5.5")
        choose("new-tab-open-as", "Terminal")
        capture("Asked first", fold: false)
        openWithOptions()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(holds(grid, "Stand-in Claude Code in a terminal"), app.debugDescription)
        XCTAssertTrue(
            computer(
                "grep -e '--model claude-haiku-5-5' ~/started | grep -q '/.claude$' && echo found=model", shows: "found=model"))
    }

    /// New work opens on the computer's default account, whatever was started
    /// last, there or here; a start made here is what the computer's list
    /// then says (MS_TEST_PROFILES=1, MS_TEST_PROJECTS=1 and a program that
    /// tells its default, MS_TEST_LAST_START=1).
    func testNewWorkOpensOnTheDefaultAccountAndAStartHereIsNoted() throws {
        try startLastStarted()
        // On the computer, as from its CLI: Work in the project's folder.
        XCTAssertTrue(computer("share-projects 'Made over there' agent:claude@work", shows: "found=shared"))
        showList()
        let field = newWork()
        let chip = element("new-workspace-agent")
        func opensOnTheDefault() {
            XCTAssertTrue(holds(chip, "Claude Code"), chip.debugDescription)
            XCTAssertFalse((chip.value as? String ?? "").contains("Work"), chip.debugDescription)
        }
        opensOnTheDefault()
        capture("New work, on the default account", fold: false)
        // Started here: Work, on a branch of its own.
        chooseWorkspaceAgent("Claude Code · Work")
        XCTAssertTrue(holds(chip, "Claude Code · Work"), chip.debugDescription)
        onANewBranch()
        workspaceForm("Terminal").tap()
        startWork("Noted here", in: field)
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 25), app.debugDescription)
        XCTAssertTrue(
            computer(
                "sleep 1; last-start claude@work branch; find ~ -maxdepth 5 -name '*.started' -exec cat {} +",
                shows: "found=noted"))
        showList()
        newWork()
        opensOnTheDefault()
    }

    /// New Tab after a start made on the computer: nothing in it moves, the
    /// accounts stay in the computer's order, and the options open on the
    /// computer's default, not on what was started last.
    func testNewTabKeepsItsOrderAndItsDefaultAfterALastStart() throws {
        try startLastStarted()
        XCTAssertTrue(computer("share-projects 'From the computer' agent:claude@work", shows: "found=shared"))
        showList()
        XCTAssertTrue(said("From the computer").waitForExistence(timeout: 10), app.debugDescription)
        openShellWorkspace()
        options()
        let chosen = element("new-tab-agent")
        XCTAssertTrue(holds(chosen, "Claude Code"), chosen.debugDescription)
        XCTAssertFalse((chosen.value as? String ?? "").contains("Work"), chosen.debugDescription)
        button("new-tab-agent").tap()
        let accounts = ["Claude Code", "Claude Code · Work", "Codex"].map { menuButton($0) }
        XCTAssertEqual(accounts.map(\.frame.minY), accounts.map(\.frame.minY).sorted(), app.debugDescription)
        accounts[1].tap()
        choose("new-tab-open-as", "Terminal")
        capture("Options, after a start on the computer", fold: false)
        openWithOptions()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(holds(grid, "Stand-in Claude Code in a terminal"), app.debugDescription)
        XCTAssertTrue(computer("[ $(grep -c work-home ~/started) = 2 ] && echo found=two", shows: "found=two"))
    }

    private func startLastStarted() throws {
        try startProfiles()
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_TEST_PROJECTS"] == "1", environment["MS_TEST_LAST_START"] == "1" else {
            throw XCTSkip(
                "Use the projects fixture and a program that notes starts (MS_TEST_PROJECTS=1, MS_TEST_LAST_START=1).")
        }
    }

    /// Puts a sheet away by a drag from its grabber, just above `top`, one
    /// detent at a time, until `shown` is gone.
    private func putAway(above top: XCUIElement, until shown: XCUIElement) {
        for _ in 0..<4 where shown.exists {
            top.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0)).withOffset(CGVector(dx: 0, dy: -24))
                .press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.99)))
            _ = shown.waitForNonExistence(timeout: 2)
        }
    }

    /// A finger on the empty field writes there, also where the agent proposes what to say next and beside
    /// the words: only the arrow behind the proposal takes that.
    func testATapInTheFieldWritesAlsoWhereANextMessageIsProposed() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_AGENT"] == "1" else {
            throw XCTSkip("Use the stand-in Claude Code (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1).")
        }
        try startProjectFixture()
        XCTAssertTrue(computer("echo run the tests > ~/guess; echo pro''posed", shows: "proposed"), app.debugDescription)
        showList()
        startChat("Hello there")
        let field = element("chat-field")
        let proposed = element("chat-proposed")
        XCTAssertTrue(proposed.waitForExistence(timeout: 20), app.debugDescription)
        capture("Proposed", fold: false)
        // At its left, in its middle, just before the arrow, over the words, and between the controls under them,
        // where none is.
        let (left, right, row) = (element("chat-mode").frame.maxX, element("talk").frame.minX, element("chat-attach").frame.midY)
        XCTAssertGreaterThan(right, left + 8, app.debugDescription)
        let places: [(CGPoint, String)] = [
            (CGPoint(x: field.frame.minX + 6, y: field.frame.midY), "a"),
            (CGPoint(x: field.frame.midX, y: field.frame.midY), "b"),
            (CGPoint(x: proposed.frame.minX - 8, y: field.frame.midY), "c"),
            (CGPoint(x: field.frame.midX, y: field.frame.minY - 3), "d"),
            (CGPoint(x: (left + right) / 2, y: row), "e"),
        ]
        for (place, words) in places {
            keyboardDown()
            app.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: place.x, dy: place.y)).tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), "\(words) \(place)")
            app.typeText(words)
            XCTAssertTrue(reads(field, words), "\(place) \(field.debugDescription)")
            if words == "a" { capture("Written", fold: false) }
            app.typeText(XCUIKeyboardKey.delete.rawValue)
            XCTAssertTrue(proposed.waitForExistence(timeout: 5), "\(words) \(place)")
        }
        capture("Proposed, the keyboard up", fold: false)
        proposed.tap()
        XCTAssertTrue(reads(field, "run the tests"), field.debugDescription)
    }

    /// Who answers names the profile a chat runs in; its menu changes the
    /// model, and the chat says the new one. "/model" opens the model with
    /// its effort and what the plan has left (MS_TEST_PROFILES=2).
    func testAChatsChipShowsItsProfileAndChangesItsModel() throws {
        try startProfiles(plans: "2")
        options("Claude Code · Work")
        choose("new-tab-open-as", "Chat")
        openWithOptions()
        firstMessage()
        let chip = element("chat-model")
        XCTAssertTrue(chip.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(chip.label, "Claude Code · Work")
        capture("A chat's chip", fold: false)
        XCTAssertTrue(typeInChat("/model"), app.debugDescription)
        button("chat-send").tap()
        XCTAssertTrue(element("chat-start-model").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Pro plan"].waitForExistence(timeout: 10), app.debugDescription)
        capture("A chat's starts with", fold: false)
        button("Close").tap()
        // The menu of who answers: the mode, the model, what it may do.
        keyboardDown()
        chip.tap()
        // Which account answers and what its plan has left stand over them.
        let account = menuButton("Claude Code · Work")
        XCTAssertTrue(account.exists, app.debugDescription)
        XCTAssertTrue(account.label.contains("5 hours 90% left"), account.debugDescription)
        XCTAssertTrue(account.label.contains("Month 29% left"), account.debugDescription)
        capture("Who answers, and its plan", fold: false)
        menuButton("Model").tap()
        menuButton("Haiku 5.5").tap()
        XCTAssertTrue(holds(chip, "Haiku 5.5"), chip.debugDescription)
    }

    /// The list's head holds no rings (0.32): what each profile's plan has
    /// left stands in More's Usage, both Claude profiles' and Codex's
    /// (MS_TEST_PROFILES=2).
    func testTheListLeavesUsageToMore() throws {
        try startProfiles(plans: "2")
        showList()
        XCTAssertFalse(element("usage-rings").exists, app.debugDescription)
        openMore("more-usage")
        XCTAssertTrue(element("usage-page").waitForExistence(timeout: 5), app.debugDescription)
        for words in ["81% left", "24% left", "used up"] {
            let meter = said(words)
            for _ in 0..<4 where !meter.waitForExistence(timeout: 8) { presentedContent().swipeUp(velocity: .slow) }
            XCTAssertTrue(meter.exists, words)
        }
        capture("More, usage", fold: false)
    }

    /// Every screen a start is chosen in, for the pictures: New Tab, its
    /// options, a chat's chip and its sheet, the list, and new work with the
    /// menus over its field (MS_TEST_PROFILES=2 MS_TEST_PROJECTS=1).
    private func lookAtThePickers(_ name: String, turkish: Bool = false, large: Bool = false) throws {
        try startProfiles(turkish: turkish, large: large, plans: "2")
        let withOptions = turkish ? "Seçeneklerle Aç…" : "Open with Options…"
        button("workspace-new-tab").tap()
        XCTAssertTrue(menuButton(withOptions).waitForExistence(timeout: 5), app.debugDescription)
        capture(name + ", New Tab", fold: false)
        menuButton(withOptions).tap()
        XCTAssertTrue(element("new-tab-start").waitForExistence(timeout: 5), app.debugDescription)
        choose("new-tab-agent", "Pi")
        capture(name + ", options, own key", fold: false)
        choose("new-tab-agent", "Claude Code · Work")
        XCTAssertTrue(holds(element("new-tab-arguments"), "--chrome"), app.debugDescription)
        XCTAssertTrue(element("new-tab-plan").waitForExistence(timeout: 10), app.debugDescription)
        enabled(element("new-tab-model"))
        choose("new-tab-open-as", turkish ? "Sohbet" : "Chat")
        capture(name + ", options", fold: false)
        XCTAssertTrue(element("new-tab-start").isHittable, "Open is in sight")
        openWithOptions()
        // A chat of the profile: its chip and its sheet.
        firstMessage()
        let model = element("chat-model")
        XCTAssertTrue(model.waitForExistence(timeout: 10), app.debugDescription)
        capture(name + ", chat", fold: false)
        XCTAssertTrue(typeInChat("/model"), app.debugDescription)
        button("chat-send").tap()
        XCTAssertTrue(element("chat-start-model").waitForExistence(timeout: 5), app.debugDescription)
        _ = app.staticTexts[turkish ? "Pro planı" : "Pro plan"].waitForExistence(timeout: 10)
        capture(name + ", chat starts with", fold: false)
        button(turkish ? "Kapat" : "Close").tap()
        // The list, with no rings in its head: what each account has left
        // stands in More.
        showList()
        XCTAssertFalse(element("usage-rings").exists, app.debugDescription)
        capture(name + ", list", fold: false)
        lookAtNewWork(name, turkish: turkish)
    }

    /// However little stands between new work's title and its field, a tap on
    /// it puts the keyboard down, and all of the choices are there again.
    private func tapUnderTheTitle() {
        let (window, across) = (app.windows.firstMatch, element("new-workspace-task").frame.midX)
        // The page's own bar, not the one of the list beside it.
        let title = app.navigationBars.allElementsBoundByIndex.map(\.frame).last { $0.minX <= across && across <= $0.maxX } ?? .zero
        window.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: across, dy: title.maxY + 12)).tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
        for one in [workspacePlace("folder"), workspacePlace("branch"), element("new-workspace-agent")] {
            XCTAssertTrue(one.waitForExistence(timeout: 4) && one.isHittable, app.debugDescription)
        }
    }

    /// New work's page, and the menus of who does it and where.
    private func lookAtNewWork(_ name: String, turkish: Bool = false) {
        let field = newWork()
        field.typeText(
            turkish ? "Yeni sekme açılınca sekmeler yanıp sönmesin" : "Stop the tabs blinking when a new one opens")
        chooseWorkspaceAgent("Claude Code · Work")
        XCTAssertTrue(holds(element("new-workspace-agent"), "Work"), app.debugDescription)
        capture(name + ", new work", fold: false)
        element("new-workspace-agent").tap()
        XCTAssertTrue(menuButton("Codex").exists, app.debugDescription)
        capture(name + ", who does it", fold: false)
        menuButton("Claude Code · Work").tap()
        onANewBranch()
        workspacePlace("branch").tap()
        capture(name + ", where it starts", fold: false)
    }

    func testThePickersLook() throws { try lookAtThePickers("Pickers") }

    func testThePickersAtTheLargestType() throws { try lookAtThePickers("Pickers, largest type", large: true) }

    /// The keyboard goes as the agents' menu opens in the largest type, and
    /// the places have room for what they say: the button the menu comes out
    /// of stays the same (MS_TEST_PROFILES=2 MS_TEST_PROJECTS=1).
    func testNewWorkAtTheLargestType() throws {
        try startProfiles(large: true, plans: "2")
        showList()
        lookAtNewWork("Largest type")
        app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'main'")).firstMatch.tap()
        // What is said over them comes first where the keyboard takes the room.
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        chooseWorkspaceAgent("Codex")
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        capture("Largest type, used up", fold: false)
        tapUnderTheTitle()
        XCTAssertTrue(holds(element("new-workspace-agent"), "Codex"), app.debugDescription)
        capture("Largest type, used up, keyboard down", fold: false)
    }

    func testThePickersInTurkish() throws { try lookAtThePickers("Pickers in Turkish", turkish: true) }

    /// Text in view whose words contain these.
    private func said(_ words: String) -> XCUIElement {
        app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS %@", words)).firstMatch
    }

    /// Writes in the chat's field and sends.
    private func write(_ words: String, in field: XCUIElement) {
        field.tap()
        field.typeText(words)
        button("chat-send").tap()
    }

    // MARK: Changes, a diff and the pull request

    /// orbit's shell in the window's scene, with its repository made anew:
    /// `main` with one commit, then what `commands` do to it.
    private func startChanges(_ commands: String, drafts: Bool = false) throws {
        _ = try startScene(drafts: drafts)
        openPlayed("sh", chat: false)
        run(
            "PS1='$ '; git merge --abort 2>/dev/null; git config user.name Test; git config user.email fixture@example.invalid; "
                + "rm -f .git/hooks/pre-commit; mkdir -p .git/info; echo .moonship/ > .git/info/exclude; "
                + "git checkout -qfB main; git reset -q --hard; git clean -qfd; "
                + "for i in 1 2 3 4 5 6 7 8 9; do echo \"row $i\"; done > rows.txt; echo one > other.txt; "
                + "git add rows.txt other.txt; git commit -qm 'Draw the rows' --allow-empty; " + commands)
    }

    /// Types a command into the Terminal in front, and waits until it ran.
    private func run(_ command: String) {
        if !app.keyboards.firstMatch.exists { button("keyboard").tap() }
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 6), app.debugDescription)
        let done = "done-" + String(UUID().uuidString.prefix(6))
        app.typeText("clear; \(command); echo \"\(done.prefix(5))\"\"\(done.dropFirst(5))\"\n")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-' AND value CONTAINS %@", done)).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 25), app.debugDescription)
    }

    /// A line of the diff in front that holds these words.
    private func diffLine(_ words: String) -> XCUIElement {
        app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS %@", words)).firstMatch
    }

    /// The words of a field, without its prompt.
    private func words(of field: XCUIElement) -> String {
        let value = field.value as? String ?? ""
        return value == field.placeholderValue ? "" : value
    }

    /// The step names what the ticks say, the message is written in its
    /// place, and what is typed outlives the page. Only the ticked file goes.
    func testChangesCommitsWhatIsTickedAndKeepsItsMessage() throws {
        try startChanges("echo ten >> rows.txt; echo two > other.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        let next = button("next-step")
        XCTAssertEqual(next.label, "Commit 2 Files…")
        button("changes-unstage-other.txt").tap()
        XCTAssertTrue(
            app.buttons["changes-stage-other.txt"].waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertEqual(button("next-step").label, "Commit 1 File…")
        capture("Changes, one of two files", fold: false)
        button("next-step").tap()
        let message = element("commit-message")
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        message.typeText("Add a tenth row")
        capture("Commit", fold: false)
        leavePages()
        XCTAssertTrue(openChanges(), app.debugDescription)
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertEqual(words(of: message), "Add a tenth row")
        // Put away, the message waits, and the page has its main action again.
        button("commit-cancel").tap()
        XCTAssertTrue(message.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(button("next-step").label, "Commit 1 File…")
        button("next-step").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        message.typeText(" to the list")
        XCTAssertEqual(words(of: message), "Add a tenth row to the list")
        let confirm = button("commit-confirm")
        XCTAssertEqual(confirm.label, "Commit 1 File")
        confirm.tap()
        let result = element("changes-result")
        XCTAssertTrue(result.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(result.label.contains("Committed on main"), result.label)
        XCTAssertFalse(message.exists)
        XCTAssertTrue(element("changes-file-other.txt").exists, app.debugDescription)
        XCTAssertFalse(element("changes-file-rows.txt").exists, app.debugDescription)
        XCTAssertTrue(
            element("changes-commit-Add a tenth row to the list").waitForExistence(timeout: 8), app.debugDescription)
        leavePages()
    }

    /// A row of the projects with several repositories, in the list.
    private func rowOfSeveral(_ name: String) throws -> XCUIElement {
        try needs(["MS_TEST_REPOSITORIES": "1", "MS_TEST_PROJECTS": "1"])
        try start(list: true)
        return listed(name)
    }

    /// A row of the list, which may be behind the line of the older ones of its
    /// project, in one that is shut, or further down.
    private func listed(_ name: String) -> XCUIElement {
        let row = app.buttons["workspace-row-" + name].firstMatch
        if !row.waitForExistence(timeout: 10) {
            let behind = ["identifier BEGINSWITH 'older-'", "identifier BEGINSWITH 'fold-' AND label == 'Show'"]
                .map { app.buttons.matching(NSPredicate(format: $0)).firstMatch }
            for _ in 0..<8 where !row.exists {
                if let line = behind.first(where: \.exists) { line.tap() } else { turnList(up: true) }
            }
        }
        XCTAssertTrue(row.exists, app.debugDescription)
        lift(row)
        return row
    }

    /// A row right over the foot of the screen goes up a little: a tap on it
    /// there is the places'.
    private func lift(_ row: XCUIElement) {
        let window = app.windows.firstMatch
        guard row.frame.maxY > window.frame.maxY - 150 else { return }
        let start = window.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: row.frame.midX, dy: window.frame.midY + 100))
        start.press(
            forDuration: 0.02, thenDragTo: start.withOffset(CGVector(dx: 0, dy: -220)), withVelocity: .slow,
            thenHoldForDuration: 0.2)
    }

    /// Changes of a work in several repositories, from its row in the list.
    private func startSeveral(_ work: String) throws {
        try rowOfSeveral(work).tap()
        XCTAssertTrue(openChanges(), app.debugDescription)
        XCTAssertTrue(element("changes-repository-server").waitForExistence(timeout: 20), app.debugDescription)
    }

    /// Waits until the button says `words`, and for the moment in which it
    /// takes no press after its name has changed.
    private func next(_ words: String) {
        let told = expectation(
            for: NSPredicate(format: "label == %@", words), evaluatedWith: app.buttons["next-step"].firstMatch)
        XCTAssertEqual(XCTWaiter().wait(for: [told], timeout: 25), .completed, app.debugDescription)
        sleep(1)
    }

    /// The button names the repository it is for. What is committed and
    /// pushed there is of that one alone, a press on a file of another opens
    /// its diff and chooses nothing, and a message waits in its own.
    func testChangesCommitsAndPushesTheSecondOfSeveral() throws {
        try startSeveral("Keep the login")
        next("Commit 2 Files in web…")
        element("changes-file-server:src/db.py").tap()
        XCTAssertTrue(diffLine("limit=100").waitForExistence(timeout: 10), app.debugDescription)
        back()
        next("Commit 2 Files in web…")
        button("next-step").tap()
        let message = element("commit-message")
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        message.typeText("Half a sentence")
        capture("Changes in web, a message", fold: false)
        element("changes-repository-server").tap()
        next("Commit 2 Files in server…")
        capture("Changes in server", fold: false)
        button("changes-unstage-server:tests/test_login.py").tap()
        next("Commit 1 File in server…")
        button("next-step").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertEqual(words(of: message), "")
        message.typeText("Give back a hundred rows")
        button("commit-confirm").tap()
        // One file is left there: it stays chosen.
        next("Commit 1 File in server…")
        button("next-step").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        message.typeText("Test the login")
        button("commit-confirm").tap()
        // Nothing is: the next one with changes is, where the message waits.
        XCTAssertTrue(holds(element("changes-result"), "Committed in server."), app.debugDescription)
        XCTAssertTrue(holds(message, "Half a sentence"), app.debugDescription)
        capture("Committed in server", fold: false)
        element("changes-repository-server").tap()
        next("Push 3 Commits in server")
        button("next-step").tap()
        XCTAssertTrue(holds(element("changes-repository-server"), "No changes"), app.debugDescription)
        XCTAssertTrue(element("changes-file-web:src/app/session.ts").exists, app.debugDescription)
        element("changes-repository-web").tap()
        XCTAssertTrue(holds(message, "Half a sentence"), app.debugDescription)
        leavePages()
        XCTAssertTrue(openChanges(), app.debugDescription)
        XCTAssertTrue(holds(message, "Half a sentence"), app.debugDescription)
        button("commit-cancel").tap()
        next("Commit 2 Files in web…")
        leavePages()
    }

    /// What is asked of one of them stands until it is answered. That the
    /// hook of another refused its commit meanwhile is told after it, with
    /// that one's name.
    func testAQuestionStandsUntilItIsAnswered() throws {
        _ = try rowOfSeveral("store")
        sessionOfSeveral("store", folder: true)
        run("touch ../stock/.git/slow")
        XCTAssertTrue(openChanges(), app.debugDescription)
        let (store, stock) = (element("changes-repository-store"), element("changes-repository-stock"))
        XCTAssertTrue(stock.waitForExistence(timeout: 20), app.debugDescription)
        stock.tap()
        next("Commit 1 File in stock…")
        button("next-step").tap()
        let message = element("commit-message")
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        message.typeText("Count the shelf")
        button("commit-confirm").tap()
        // Its hook takes its time, and its person goes on in the other one.
        store.tap()
        next("Commit 1 File in store…")
        pageMenu().tap()
        menuButton("Discard All Changes…").tap()
        let (asked, told) = (app.alerts["Discard 1 file in store?"], app.alerts["A hook refused the commit in stock"])
        XCTAssertTrue(asked.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(told.waitForExistence(timeout: 14), app.debugDescription)
        XCTAssertTrue(asked.exists, app.debugDescription)
        capture("A question while another hook refused", fold: false)
        asked.buttons["Cancel"].tap()
        XCTAssertTrue(told.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(asked.exists, app.debugDescription)
        capture("The hook after it", fold: false)
        told.buttons["OK"].tap()
        XCTAssertTrue(told.waitForNonExistence(timeout: 5), app.debugDescription)
        // Nothing went, and what was written for the commit is there still.
        next("Commit 1 File in store…")
        stock.tap()
        XCTAssertTrue(holds(message, "Count the shelf"), app.debugDescription)
        button("commit-cancel").tap()
        leavePages()
    }

    /// An agent names a file of the second one as one types it where it
    /// works: a press on the name opens it in that one, at its line. A name
    /// that no file has opens nothing, and says so.
    func testAnAnswerLeadsToAFileOfTheSecondOne() throws {
        try needs(["MS_TEST_REPOSITORIES": "1", "MS_TEST_PROJECTS": "1", "MS_TEST_CHAT_AGENT": "1"])
        try start(list: true)
        sessionOfSeveral("Ask for the password")
        let allow = app.buttons["ask-allow"].firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 60), app.debugDescription)
        press(allow)
        // The stand-in says again what it was told. Its words are one element
        // to the test, so a finger goes to the name after "You said: ".
        func answered(_ name: String) {
            XCTAssertTrue(typeInChat("`" + name + "`"), app.debugDescription)
            button("chat-send").tap()
            let answer = said("Claude Code said, You said: " + name)
            XCTAssertTrue(answer.waitForExistence(timeout: 40), app.debugDescription)
            keyboardDown()
            toEnd()
            capture("A file named in an answer", fold: false)
            answer.coordinate(withNormalizedOffset: CGVector(dx: 0, dy: 0.5)).withOffset(CGVector(dx: 150, dy: 0)).tap()
        }
        answered("../server/src/db.py:2")
        let actions = element("project-editor-actions")
        XCTAssertTrue(actions.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(button("workspace-file-server/src/db.py").exists, app.debugDescription)
        actions.tap()
        menuButton("Copy Path and Lines").tap()
        XCTAssertTrue(app.staticTexts["Copied db.py:2"].waitForExistence(timeout: 4), app.debugDescription)
        capture("The file of the second one", fold: false)
        // Asked about it, the agent is told the way there from where it works.
        actions.tap()
        menuButton("Ask Agent").tap()
        let asked = said("Source · ../server/src/db.py:2")
        XCTAssertTrue(asked.waitForExistence(timeout: 10), app.debugDescription)
        button("Discard").tap()
        XCTAssertTrue(asked.waitForNonExistence(timeout: 5), app.debugDescription)
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'")).firstMatch.tap()
        answered("../server/src/gone.py")
        let refused = app.staticTexts["There is no file at this path."]
        XCTAssertTrue(refused.waitForExistence(timeout: 10), app.debugDescription)
        button("OK").tap()
    }

    /// New work in a project with several repositories: each that is ticked
    /// gets the branch, one of them from another starting point, and the
    /// rest is left alone.
    func testNewWorkGetsItsBranchWhereThatWasTicked() throws {
        _ = try rowOfSeveral("web")
        openPage(of: "web")
        let field = element("new-workspace-task")
        let branch = workspacePlace("branch")
        XCTAssertTrue(holds(branch, "in web and server"), app.debugDescription)
        capture("New work in several repositories", fold: false)
        onANewBranch()
        branch.tap()
        // The project's own takes part always, the others as the last time.
        let (web, server) = (button("start-repository-web"), button("start-repository-server"))
        let docs = button("start-repository-docs")
        XCTAssertTrue(web.isSelected && !web.isEnabled && server.isSelected, app.debugDescription)
        XCTAssertFalse(docs.isSelected, app.debugDescription)
        docs.tap()
        XCTAssertTrue(docs.isSelected, app.debugDescription)
        docs.tap()
        XCTAssertFalse(docs.isSelected, app.debugDescription)
        button("start-from-server").tap()
        let next = button("branch-next")
        capture("The branches of one of several", fold: false)
        next.tap()
        XCTAssertTrue(holds(button("start-from-server"), "from next"), app.debugDescription)
        capture("Repositories", fold: false)
        button("Close").tap()
        XCTAssertTrue(holds(branch, "next in server"), app.debugDescription)
        // After "@" there are the files the work will have, by the way to
        // each: this one is on that branch alone. They have the room of the
        // choices, until one is taken.
        field.tap()
        field.typeText("Look at @next")
        let named = button("suggest-../server/src/next.py")
        XCTAssertTrue(branch.waitForNonExistence(timeout: 4), app.debugDescription)
        capture("A file of one of several is named", fold: false)
        named.tap()
        XCTAssertTrue(branch.waitForExistence(timeout: 4), app.debugDescription)
        let words = "Look at @../server/src/next.py "
        XCTAssertEqual(field.value as? String, words)
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: words.count))
        startWork("Turn the pages", in: field, picture: "New work from two branches")
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 40), app.debugDescription)
        XCTAssertTrue(
            computer("[ -e ../server/src/next.py ] && [ ! -e ../docs ] && echo found=two", shows: "found=two"))
    }

    /// One more repository joins a piece of work from its row's menu, which
    /// offers what it does not have; and says so at the list's foot.
    func testOneMoreRepositoryJoinsAPieceOfWork() throws {
        let row = try rowOfSeveral("Show the plan")
        row.press(forDuration: 1.2)
        menuButton("Add Repository").tap()
        XCTAssertFalse(app.buttons["row-add-web"].exists || app.buttons["row-add-server"].exists, app.debugDescription)
        capture("What a piece of work can still get", fold: false)
        menuButton("docs").tap()
        XCTAssertTrue(said("docs was added.").waitForExistence(timeout: 60), app.debugDescription)
        capture("A repository was added", fold: false)
        // Nothing is left to add.
        row.press(forDuration: 1.2)
        XCTAssertTrue(menuButton("New Tab").exists, app.debugDescription)
        XCTAssertFalse(app.buttons["Add Repository"].exists, app.debugDescription)
        dismissMenu()
        row.tap()
        XCTAssertTrue(computer("[ -e ../docs/guide/sign-in.md ] && echo found=joined", shows: "found=joined"))
    }

    /// What goes with a piece of work in several repositories is said by
    /// their names before it is deleted, and what stayed after.
    func testWhatEachRepositoryLosesIsSaidBeforeItGoes() throws {
        let row = try rowOfSeveral("Keep the login")
        row.press(forDuration: 1.2)
        menuButton("Delete…").tap()
        let confirm = questionButton("confirm-delete-workspace", "Delete Workspace")
        XCTAssertTrue(confirm.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("Their folders go. web’s branch ").exists, app.debugDescription)
        XCTAssertTrue(said(" goes too; server’s stays: 1 commit is nowhere else.").exists, app.debugDescription)
        XCTAssertTrue(
            said("3 uncommitted files of web and 2 of server are kept in Git’s stash.").exists, app.debugDescription)
        capture("Before a work in several repositories goes", fold: false)
        confirm.tap()
        XCTAssertTrue(row.waitForNonExistence(timeout: 60), app.debugDescription)
        XCTAssertTrue(said("Kept on the computer").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("server: ").exists, app.debugDescription)
        capture("What stayed of it", fold: false)
    }

    /// Projects with several repositories in pictures, each state under the
    /// name that Android's picture of it has (TourRepositories.kt), so that
    /// both can be laid beside each other. MS_TEST_PARTS names the parts and
    /// their order: list, changes, folder, gone, requests, files, column,
    /// pulls, bell, alone, then those that change what the others show:
    /// work, join, together, deletion; and, with MS_TEST_CHAT_AGENT=1, chats
    /// and setups.
    /// MS_TEST_TURKISH=1 and MS_TEST_LARGE=1 show them in Turkish and in the
    /// largest text.
    func testSeveralRepositoriesInPictures() throws {
        try needs(["MS_TEST_REPOSITORIES": "1", "MS_TEST_PROJECTS": "1"])
        let environment = ProcessInfo.processInfo.environment
        guard let parts = environment["MS_TEST_PARTS"] else { throw XCTSkip("Name the parts in MS_TEST_PARTS.") }
        try start(
            turkish: environment["MS_TEST_TURKISH"] == "1", large: environment["MS_TEST_LARGE"] == "1", list: true)
        continueAfterFailure = true
        for part in parts.components(separatedBy: ",") {
            // Said in the log: a fall ends the run, and another one goes on after this part.
            XCTContext.runActivity(named: "The part \(part)") { _ in }
            switch part {
            case "list": severalInTheList()
            case "changes": severalInChanges()
            case "notes": notesOnSeveral()
            case "folder": severalInAFolder()
            case "gone":
                changesOfSeveral("app", "engine", folder: true)
                picture("gone", after: 2)
            case "requests": requestsOfSeveral()
            case "files": filesOfSeveral()
            case "column": severalInTheColumn()
            case "pulls":
                openMore("more-pulls")
                XCTAssertTrue(element("pull-row-server #8").waitForExistence(timeout: 40), app.debugDescription)
                picture("pulls", after: 2)
                homeTab("agents")
            case "bell":
                homeTab("inbox")
                let told = placeRow("inbox-row-pull-", "server #8 Keep the login")
                XCTAssertTrue(told.waitForExistence(timeout: 20), app.debugDescription)
                XCTAssertTrue(placeRow("inbox-row-pull-", "web #12 Sign in once").exists, app.debugDescription)
                picture("bell", after: 2)
                homeTab("agents")
            case "alone": theOnlyOneOfAFolder()
            case "work": workInSeveral()
            case "join": joinsSeveral()
            case "together": severalTogether()
            case "deletion": deletesSeveral()
            case "chats": chatsInSeveral()
            case "setups": setupsInSeveral()
            default: XCTFail("There is no part \(part).")
            }
            if !listStandsHere() { backToList() }
        }
    }

    private func picture(_ name: String, after seconds: UInt32 = 1) {
        sleep(seconds)
        capture("repos-" + name, fold: false)
    }

    /// A menu's words in the language of the pictures.
    private func either(_ english: String, _ turkish: String) -> String {
        ProcessInfo.processInfo.environment["MS_TEST_TURKISH"] == "1" ? turkish : english
    }

    /// Something of a page that may stand further down.
    private func further(_ id: String) -> XCUIElement {
        let found = element(id)
        for _ in 0..<8 where !(found.waitForExistence(timeout: 1) && found.isHittable) { presentedContent().swipeUp() }
        XCTAssertTrue(found.exists, app.debugDescription)
        return found
    }

    /// The session of a piece of work, or that in the folder of a project.
    private func sessionOfSeveral(_ name: String, folder: Bool = false) {
        let row = listed(name)
        if folder { openFolder(name) } else { row.tap() }
        XCTAssertTrue(app.buttons["workspace-new-tab"].firstMatch.waitForExistence(timeout: 20), app.debugDescription)
        // Beside the list the one before stands there a moment longer.
        if row.exists { sleep(2) }
    }

    /// Its Changes, once `first` has its heading there.
    private func changesOfSeveral(_ name: String, _ first: String, folder: Bool = false) {
        sessionOfSeveral(name, folder: folder)
        sessionMenu().tap()
        menuButton(either("Changes", "Değişiklikler")).tap()
        XCTAssertTrue(element("changes-repository-" + first).waitForExistence(timeout: 20), app.debugDescription)
    }

    private func menuOfSeveral(_ name: String) -> XCUIElement {
        let row = listed(name)
        row.press(forDuration: 1.2)
        XCTAssertTrue(menuButton(either("Delete…", "Sil…")).exists, app.debugDescription)
        return row
    }

    private func severalInTheList() {
        _ = listed("Sign in once")
        picture("list", after: 3)
        _ = menuOfSeveral("Sign in once")
        picture("list-menu")
        // Beside the work the menu is as high as the list: what is free of it
        // is the work.
        if wide {
            app.coordinate(withNormalizedOffset: CGVector(dx: 0.6, dy: 0.5)).tap()
            sleep(1)
        } else {
            dismissMenu()
        }
    }

    private func severalInChanges() {
        changesOfSeveral("Keep the login", "server")
        picture("changes", after: 2)
        pageMenu().tap()
        picture("menu")
        dismissMenu()
        further("changes-repository-server").tap()
        picture("second", after: 2)
        button("next-step").tap()
        let message = element("commit-message")
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        message.typeText("Give back a hundred rows")
        picture("message")
        putMessageAway(message)
        sleep(1)
        pageMenu().tap()
        menuButton(either("Commit 4 Files in web and server…", "web ve server: 4 Dosyayı Commit Et…")).tap()
        XCTAssertTrue(message.waitForExistence(timeout: 20), app.debugDescription)
        picture("both")
        putMessageAway(message)
        sleep(1)
        for _ in 0..<3 { presentedContent().swipeDown() }
        further("changes-file-web:src/app/session.ts").tap()
        XCTAssertTrue(diffLine("lasts").waitForExistence(timeout: 10), app.debugDescription)
        picture("diff")
        leavePages()
    }

    /// The keyboard is pulled down with the list over it; then the way back
    /// to the page's other steps is there.
    private func putMessageAway(_ message: XCUIElement) {
        let window = app.windows.firstMatch
        let (field, foot) = (message.frame, window.frame.maxY)
        window.coordinate(withNormalizedOffset: .zero).withOffset(CGVector(dx: field.midX, dy: field.minY - 90))
            .press(
                forDuration: 0.05,
                thenDragTo: window.coordinate(withNormalizedOffset: .zero)
                    .withOffset(CGVector(dx: field.midX, dy: foot - 8)))
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4), app.debugDescription)
        button("commit-cancel").tap()
    }

    /// Notes on lines of both stand under the names of their repositories.
    private func notesOnSeveral() {
        changesOfSeveral("Keep the login", "server")
        for (path, line, says) in [
            ("web:src/app/session.ts", "lasts", "Say in the settings how long it lasts."),
            ("server:src/db.py", "limit", "A hundred is not enough for the report."),
        ] {
            further("changes-file-" + path).tap()
            XCTAssertTrue(diffLine(line).waitForExistence(timeout: 10), app.debugDescription)
            diffLine(line).tap()
            let note = element("review-message")
            XCTAssertTrue(note.waitForExistence(timeout: 5), app.debugDescription)
            note.typeText(says)
            button("review-save").tap()
            XCTAssertTrue(app.buttons["review-note"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
            if line == "limit" { picture("note") }
            back()
        }
        pageMenu().tap()
        menuButton(either("Review Notes · 2", "İnceleme Notları · 2")).tap()
        for name in ["web", "server"] {
            XCTAssertTrue(element("notes-in-" + name).waitForExistence(timeout: 8), app.debugDescription)
        }
        picture("notes")
        leavePages()
    }

    private func severalInAFolder() {
        changesOfSeveral("acme", "api", folder: true)
        picture("folder", after: 2)
        let more = further("changes-more-repositories")
        picture("folder-end")
        more.tap()
        picture("folder-all")
        leavePages()
    }

    private func requestsOfSeveral() {
        changesOfSeveral("Sign in once", "server")
        let line = element("changes-pull-request")
        XCTAssertTrue(line.waitForExistence(timeout: 30), app.debugDescription)
        picture("requests", after: 4)
        line.tap()
        let (server, web) = (element("pull-beside-server #8"), element("pull-beside-web #12"))
        XCTAssertTrue(server.waitForExistence(timeout: 30), app.debugDescription)
        picture("request", after: 3)
        server.tap()
        XCTAssertTrue(web.waitForExistence(timeout: 30), app.debugDescription)
        picture("request-second", after: 3)
        leavePages()
        sessionMenu().tap()
        picture("session-menu")
        dismissMenu()
    }

    private func filesOfSeveral() {
        sessionOfSeveral("Keep the login")
        sessionMenu().tap()
        menuButton(either("Files", "Dosyalar")).tap()
        let second = element("file-repository-server")
        XCTAssertTrue(second.waitForExistence(timeout: 20), app.debugDescription)
        picture("files", after: 2)
        second.tap()
        picture("files-second", after: 2)
        back()
        element("project-search").tap()
        element("project-search").typeText("log")
        XCTAssertTrue(
            app.buttons["project-file-server/src/routes/login.py"].firstMatch.waitForExistence(timeout: 15),
            app.debugDescription)
        picture("find")
        closeSearch()
    }

    /// The list can stand beside the work.
    private var wide: Bool { app.windows.firstMatch.frame.width > 700 }

    /// Back to the list from the search in Files: beside the list its
    /// keyboard stays over the rows.
    private func closeSearch() {
        if wide { putAway() }
        backToList()
    }

    /// The column beside the work, where the screen has room for one: on a
    /// smaller one only while the list is away. Somebody has to open it first.
    private func severalInTheColumn() {
        let signs = ["Hide Sidebar", "Show Sidebar", "Kenar Çubuğunu Gizle", "Kenar Çubuğunu Göster"]
        let list = app.buttons.matching(
            NSPredicate(format: "identifier == 'ToggleSidebar' OR label IN %@", signs)
        ).firstMatch
        let (side, changes) = (app.buttons["panel-toggle"].firstMatch, app.buttons["panel-changes"].firstMatch)
        func bringList() { if !listStandsHere(), list.exists { list.tap() } }
        func open(_ work: String) -> Bool {
            bringList()
            sessionOfSeveral(work)
            if !side.waitForExistence(timeout: 5), list.exists { list.tap() }
            guard side.waitForExistence(timeout: 5) else { return false }
            if !changes.exists { side.tap() }
            return changes.waitForExistence(timeout: 5)
        }
        defer { bringList() }
        guard open("Sign in once") else { return }
        button("panel-pull").tap()
        XCTAssertTrue(element("pull-beside-server #8").waitForExistence(timeout: 30), app.debugDescription)
        picture("column-request", after: 3)
        XCTAssertTrue(open("Keep the login"), app.debugDescription)
        button("panel-files").tap()
        picture("column-files", after: 3)
        button("panel-changes").tap()
    }

    /// A folder without Git that holds one repository.
    private func theOnlyOneOfAFolder() {
        sessionOfSeveral("sketch", folder: true)
        sessionMenu().tap()
        menuButton(either("Changes", "Değişiklikler")).tap()
        let file = element("changes-file-src/draw.ts")
        XCTAssertTrue(file.waitForExistence(timeout: 20), app.debugDescription)
        picture("alone", after: 2)
        file.tap()
        XCTAssertTrue(diffLine("line10").waitForExistence(timeout: 10), app.debugDescription)
        picture("alone-diff")
        leavePages()
        sessionMenu().tap()
        menuButton(either("Files", "Dosyalar")).tap()
        XCTAssertTrue(element("project-search").waitForExistence(timeout: 20), app.debugDescription)
        picture("alone-files", after: 2)
        element("project-search").tap()
        element("project-search").typeText("draw")
        XCTAssertTrue(
            app.buttons["project-file-pages/src/draw.ts"].firstMatch.waitForExistence(timeout: 15),
            app.debugDescription)
        picture("alone-find")
        closeSearch()
        _ = listed("sketch")
        openPage(of: "sketch")
        picture("alone-work", after: 2)
    }

    /// The page of new work, New Branch chosen, its ticks and the branches of one of them.
    private func workInSeveral() {
        for (project, name) in [("web", "work"), ("acme", "work-folder"), ("app", "work-lacks")] {
            _ = listed(project)
            openPage(of: project)
            picture(name, after: 3)
            ticksOfSeveral(name)
            if project == "web" {
                further("start-from-server").tap()
                XCTAssertTrue(element("branch-next").waitForExistence(timeout: 10), app.debugDescription)
                picture("work-branches")
                further("branch-next").tap()
                picture("work-ticks-next")
            }
            putAway()
            if project == "web" {
                element("new-workspace-task").tap()
                element("new-workspace-task").typeText("Turn the pages")
                picture("work-keyboard")
                element("new-workspace-task").typeText(" @re")
                let named = element("suggest-../server/README.md")
                XCTAssertTrue(named.waitForExistence(timeout: 10), app.debugDescription)
                picture("work-names")
                named.tap()
                picture("work-named")
                // What is written stays with the project: the next page of it begins empty.
                let words = "Turn the pages @../server/README.md "
                element("new-workspace-task").typeText(
                    String(repeating: XCUIKeyboardKey.delete.rawValue, count: words.count))
            }
            backToList()
        }
        _ = menuOfSeveral("Show the plan")
        picture("work-menu")
        menuButton(either("New Workspace from Here…", "Buradan Yeni Çalışma Alanı…")).tap()
        XCTAssertTrue(element("new-workspace-task").waitForExistence(timeout: 8), app.debugDescription)
        picture("work-here", after: 3)
        workspacePlace("branch").tap()
        XCTAssertTrue(element("start-repository-server").waitForExistence(timeout: 10), app.debugDescription)
        picture("work-here-ticks")
        putAway()
    }

    /// A press on New Branch chooses it, and one more opens the ticks.
    private func ticksOfSeveral(_ name: String) {
        onANewBranch()
        picture(name + "-branch")
        workspacePlace("branch").tap()
        let ticks = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'start-repository-'"))
        XCTAssertTrue(ticks.firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        picture(name + "-ticks")
    }

    private func joinsSeveral() {
        _ = menuOfSeveral("Show the plan")
        menuButton(either("Add Repository", "Depo Ekle")).tap()
        _ = menuButton("docs")
        picture("join-menu")
        menuButton("docs").tap()
        XCTAssertTrue(
            said(either("docs was added.", "docs eklendi.")).waitForExistence(timeout: 60), app.debugDescription)
        picture("joined")
    }

    /// One message to two of them, and to two of which the second refuses.
    private func severalTogether() {
        func commit(_ step: String, _ words: String) {
            pageMenu().tap()
            menuButton(step).tap()
            let message = element("commit-message")
            XCTAssertTrue(message.waitForExistence(timeout: 20), app.debugDescription)
            message.typeText(words)
            sleep(1)
            button("commit-confirm").tap()
        }
        changesOfSeveral("Keep the login", "server")
        commit(
            either("Commit 4 Files in web and server…", "web ve server: 4 Dosyayı Commit Et…"),
            "Remember who signed in")
        XCTAssertTrue(holds(element("changes-result"), "server", timeout: 40), app.debugDescription)
        picture("done")
        pageMenu().tap()
        picture("done-menu")
        dismissMenu()
        backToList()
        changesOfSeveral("store", "stock", folder: true)
        commit(
            either("Commit 2 Files in store and stock…", "store ve stock: 2 Dosyayı Commit Et…"),
            "Count what is on the shelf")
        let fine = questionButton("OK", either("OK", "Tamam"))
        XCTAssertTrue(fine.waitForExistence(timeout: 40), app.debugDescription)
        picture("refused")
        fine.tap()
        // It stands where it was written, for those that are left.
        XCTAssertTrue(holds(element("commit-message"), "Count what is on the shelf", timeout: 10), app.debugDescription)
        picture("refused-after")
    }

    private func deletesSeveral() {
        let row = menuOfSeveral("Keep the login")
        menuButton(either("Delete…", "Sil…")).tap()
        let confirm = questionButton(
            "confirm-delete-workspace", either("Delete Workspace", "Çalışma Alanını Sil"))
        XCTAssertTrue(confirm.waitForExistence(timeout: 20), app.debugDescription)
        picture("delete")
        confirm.tap()
        XCTAssertTrue(row.waitForNonExistence(timeout: 60), app.debugDescription)
        picture("deleted")
    }

    /// The question before an agent gets both folders, what a turn changed
    /// in both, and going back over it in both.
    private func chatsInSeveral() {
        sessionOfSeveral("Trust both")
        XCTAssertTrue(element("ask-folder-1").waitForExistence(timeout: 60), app.debugDescription)
        keyboardDown()
        picture("trust")
        backToList()
        sessionOfSeveral("Ask for the password")
        let allow = app.buttons["ask-allow"].firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 60), app.debugDescription)
        press(allow)
        typeInChat(
            "writes notes.txt asks, src/app/password.tsx form, ../server/notes.txt asks, ../server/src/password.py check"
        )
        button("chat-send").tap()
        // How many files the turn changed, where, and by how many lines.
        let files = app.buttons.matching(NSPredicate(format: "label CONTAINS 'server' AND label CONTAINS '+'"))
            .firstMatch
        XCTAssertTrue(files.waitForExistence(timeout: 60), app.debugDescription)
        keyboardDown()
        toEnd()
        picture("turn")
        files.tap()
        // That turn alone, the files of each repository under its name.
        for one in ["web:notes.txt", "server:notes.txt"] {
            XCTAssertTrue(element("commit-file-" + one).waitForExistence(timeout: 20), app.debugDescription)
        }
        picture("turn-files", after: 1)
        leavePages()
        toEnd()
        button("chat-edit-from-here").tap()
        let back = app.buttons[either("Take the Files Back Too", "Dosyaları da Geri Al")].firstMatch
        XCTAssertTrue(back.waitForExistence(timeout: 10), app.debugDescription)
        picture("back")
        back.tap()
        let undo = app.buttons["note-action-undo"].firstMatch
        XCTAssertTrue(undo.waitForExistence(timeout: 40), app.debugDescription)
        keyboardDown()
        picture("back-gone")
        undo.tap()
        XCTAssertTrue(files.waitForExistence(timeout: 40), app.debugDescription)
        picture("back-undone", after: 2)
    }

    /// New work in two with a setup each: what its chat and the list say
    /// while the first runs, and once the second failed.
    private func setupsInSeveral() {
        _ = listed("store")
        openPage(of: "store")
        let field = element("new-workspace-task")
        onANewBranch()
        startWork("Count the shelves twice a day", in: field)
        let allow = app.buttons["ask-allow"].firstMatch
        XCTAssertTrue(allow.waitForExistence(timeout: 60), app.debugDescription)
        press(allow)
        XCTAssertTrue(allow.waitForNonExistence(timeout: 20), app.debugDescription)
        keyboardDown()
        picture("setup")
        backToList()
        picture("setup-list")
        sessionOfSeveral("Count the shelves twice a day")
        XCTAssertTrue(element("note-action-start").waitForExistence(timeout: 60), app.debugDescription)
        keyboardDown()
        toEnd()
        picture("setup-failed")
        backToList()
        picture("setup-failed-list")
    }

    /// The system ends an app that is not in front. What was written in
    /// Changes is where it was: the note on a line, and a commit's message,
    /// which is gone for good once it was committed.
    func testWordsWrittenInChangesOutliveTheApp() throws {
        try startChanges("echo ten >> rows.txt", drafts: true)
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(diffLine("ten").waitForExistence(timeout: 8), app.debugDescription)
        diffLine("ten").tap()
        let field = element("review-message")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        field.typeText("Why a tenth?")
        button("review-save").tap()
        let note = app.buttons["review-note"].firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 5), app.debugDescription)
        back()
        button("next-step").tap()
        let message = element("commit-message")
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        message.typeText("Add a tenth row")

        func again() throws {
            app.terminate()
            _ = try startScene(drafts: true)
            openPlayed("sh", chat: false)
        }
        try again()
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(note.waitForExistence(timeout: 8) && note.label.contains("Why a tenth?"), app.debugDescription)
        capture("A note after the app was ended", fold: false)
        note.press(forDuration: 1)
        menuButton("Remove Note").tap()
        XCTAssertTrue(note.waitForNonExistence(timeout: 5), app.debugDescription)
        back()
        button("next-step").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertEqual(words(of: message), "Add a tenth row")
        capture("A message after the app was ended", fold: false)
        button("commit-confirm").tap()
        XCTAssertTrue(element("changes-result").waitForExistence(timeout: 20), app.debugDescription)
        leavePages()

        try again()
        run("echo eleven >> rows.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        button("next-step").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(words(of: message).contains("tenth"), words(of: message))
        leavePages()
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(diffLine("eleven").waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(note.exists)
        leavePages()
    }

    /// A note stays with its line while the file goes on changing, and goes
    /// to the agent from the diff.
    func testANoteFollowsItsLine() throws {
        try startChanges("echo ten >> rows.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(diffLine("ten").waitForExistence(timeout: 8), app.debugDescription)
        diffLine("ten").tap()
        let field = element("review-message")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(field.placeholderValue, "Note on line 10")
        field.typeText("Why a tenth?")
        button("review-save").tap()
        let note = app.buttons["review-note"].firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 5) && note.label.contains("Why a tenth?"), app.debugDescription)
        capture("A note on a line", fold: false)
        leavePages()
        run("{ echo row 0; cat rows.txt; } > new && mv new rows.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(note.waitForExistence(timeout: 8), app.debugDescription)
        note.tap()
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(words(of: field), "Why a tenth?")
        // An empty field says whose line it is.
        XCTAssertGreaterThan(note.exists ? note.frame.minY : field.frame.minY, diffLine("ten").frame.minY)
        button("review-save").tap()
        XCTAssertEqual(button("review-draft").label, "Send 1 Note to the Agent")
        leavePages()
    }

    /// A line's field opened by mistake goes again, from a pressed line and
    /// with its keyboard; the file of a change opens from the diff's "…".
    func testWorkingSourceFromPatch() throws {
        try startChanges("echo ten >> rows.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        element("changes-file-rows.txt").tap()
        XCTAssertTrue(diffLine("ten").waitForExistence(timeout: 8), app.debugDescription)
        diffLine("ten").tap()
        XCTAssertTrue(element("review-message").waitForExistence(timeout: 5), app.debugDescription)
        diffLine("ten").tap()
        XCTAssertTrue(element("review-message").waitForNonExistence(timeout: 5), app.debugDescription)
        pageMenu().tap()
        menuButton("Open File").tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue((source.value as? String ?? "").hasSuffix("row 9\nten\n"), app.debugDescription)
    }

    /// A merge in conflict is settled on its rows; then Continue Merge is the
    /// one main action, and ends it.
    func testAConflictIsSettledAndTheMergeGoesOn() throws {
        try startChanges(
            "git branch -D topic 2>/dev/null; git checkout -qb topic; sed -i '' 's/row 5/row five/' rows.txt; "
                + "git commit -qam 'Say five'; git checkout -q main; sed -i '' 's/row 5/row V/' rows.txt; "
                + "git commit -qam 'Say V'; git merge -q topic >/dev/null 2>&1")
        XCTAssertTrue(openChanges(), app.debugDescription)
        XCTAssertTrue(element("changes-paused").waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(element("changes-paused").label.contains("1 file is in conflict"), app.debugDescription)
        capture("A merge in conflict", fold: false)
        // A press on the file opens it as it is, with the markers of both sides.
        button("conflict-open-rows.txt").tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue((source.value as? String ?? "").contains("=======\nrow five"), app.debugDescription)
        capture("A file in conflict", fold: false)
        back()
        let keep = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'conflict-ours-'")).firstMatch
        XCTAssertTrue(keep.waitForExistence(timeout: 5), app.debugDescription)
        keep.tap()
        let next = app.buttons["next-step"].firstMatch
        XCTAssertTrue(next.wait(for: \.label, toEqual: "Continue Merge", timeout: 12), app.debugDescription)
        capture("A merge settled", fold: false)
        next.tap()
        XCTAssertTrue(element("changes-paused").waitForNonExistence(timeout: 20), app.debugDescription)
        XCTAssertFalse(next.exists && next.label == "Continue Merge", app.debugDescription)
        leavePages()
    }

    /// A file in conflict that was resolved by hand can be taken back: it is
    /// asked first, and then both sides stand in it again.
    func testAConflictResolvedByHandIsTakenBack() throws {
        try startChanges(
            "git branch -D topic 2>/dev/null; git checkout -qb topic; echo theirs > other.txt; "
                + "git commit -qam 'Say theirs'; git checkout -q main; echo ours > other.txt; "
                + "git commit -qam 'Say ours'; git merge -q topic >/dev/null 2>&1; echo both > other.txt")
        XCTAssertTrue(openChanges(), app.debugDescription)
        let undo = app.buttons["conflict-undo-other.txt"].firstMatch
        XCTAssertTrue(undo.waitForExistence(timeout: 12), app.debugDescription)
        capture("A conflict resolved by hand", fold: false)
        undo.tap()
        XCTAssertTrue(said("Undo the resolution of “other.txt”?").waitForExistence(timeout: 5), app.debugDescription)
        capture("Before a resolution is undone", fold: false)
        app.buttons["Undo Resolution"].firstMatch.tap()
        XCTAssertTrue(
            app.buttons["conflict-ours-other.txt"].firstMatch.waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertFalse(undo.exists, app.debugDescription)
        button("conflict-open-other.txt").tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue((source.value as? String ?? "").contains("ours\n=======\ntheirs"), app.debugDescription)
        back()
        leavePages()
    }

    /// Moves the pull request's list until `row`, which is further down
    /// (`below`) or up, stands between its title and its foot.
    private func bring(_ row: XCUIElement, clearOf foot: XCUIElement, below: Bool) {
        let list = element("pull-page")
        for _ in 0..<6 {
            let shown = row.waitForExistence(timeout: 2)
            if shown, row.frame.maxY <= foot.frame.minY, row.frame.minY >= 90 { return }
            if shown ? row.frame.maxY > foot.frame.minY : below {
                list.swipeUp(velocity: .slow)
            } else {
                list.swipeDown(velocity: .slow)
            }
        }
        XCTFail("The row never stood in sight: \(app.debugDescription)")
    }

    /// The pull request's thread is a page: a reply being written outlives
    /// it, and a line's field without words is put away with its Cancel.
    func testThePullRequestKeepsAReplyAndPutsAwayAnEmptyComment() throws {
        try needs(gitHub)
        _ = try startScene()
        openPlayed("Draw less", chat: false)
        XCTAssertTrue(openPullRequest(), app.debugDescription)
        let main = app.buttons.matching(NSPredicate(format: "identifier IN {'pull-main', 'pull-merge'}")).firstMatch
        XCTAssertTrue(main.waitForExistence(timeout: 10), app.debugDescription)
        let thread = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pull-thread-'")).firstMatch
        bring(thread, clearOf: main, below: true)
        thread.tap()
        let reply = element("pull-reply-field")
        XCTAssertTrue(reply.waitForExistence(timeout: 5), app.debugDescription)
        reply.tap()
        reply.typeText("In the next commit")
        back()
        thread.tap()
        XCTAssertTrue(reply.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(words(of: reply), "In the next commit")
        back()
        let files = element("pull-files")
        bring(files, clearOf: main, below: false)
        files.tap()
        let file = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pull-file-'")).firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        file.tap()
        let line = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND value BEGINSWITH 'Line '")).firstMatch
        XCTAssertTrue(line.waitForExistence(timeout: 10), app.debugDescription)
        line.tap()
        let field = element("pull-line-field")
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        let cancel = button("pull-line-cancel")
        XCTAssertTrue(cancel.isEnabled && cancel.isHittable, app.debugDescription)
        cancel.tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 5), app.debugDescription)
        leavePages()
    }

    /// More's Computers and Settings each hold everything of theirs, and
    /// each page has one way out: back.
    func testComputersAndSettingsAreOneScreenEach() throws {
        try start(list: true)
        openComputers()
        XCTAssertTrue(button("add-computer").exists)
        XCTAssertFalse(app.buttons["Close"].exists)
        button("computer-Studio").tap()
        for item in [
            "computer-edit", "computer-login", "direct-settings", "diagnostics", "computer-disconnect",
            "computer-remove",
        ] {
            let control = app.buttons[item].firstMatch
            for _ in 0..<3 where !control.exists { presentedContent().swipeUp() }
            XCTAssertTrue(control.waitForExistence(timeout: 3), item)
        }
        capture("Computer", fold: false)
        openMore("list-settings")
        XCTAssertTrue(element("settings-page").waitForExistence(timeout: 5))
        XCTAssertFalse(app.buttons["Close"].exists)
        for item in [
            "settings-size", "settings-colors", "settings-key-bar", "settings-alerts", "settings-lock",
            "settings-whats-new",
        ] {
            let control = element(item)
            for _ in 0..<3 where !control.exists { presentedContent().swipeUp() }
            XCTAssertTrue(control.waitForExistence(timeout: 3), item)
        }
        capture("Settings", fold: false)
    }

    /// The fixture computer with closed conversations of Claude Code, Codex
    /// and Antigravity (MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_CONVERSATIONS=1).
    private func startConversations(turkish: Bool = false, large: Bool = false, list: Bool = false) throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CONVERSATIONS"] == "1" else {
            throw XCTSkip("Use MS_TEST_PROJECTS=1 MS_TEST_CHAT_AGENT=1 MS_TEST_CONVERSATIONS=1.")
        }
        try startProjectFixture(turkish: turkish, large: large, list: list)
    }

    private func conversation(_ title: String) -> XCUIElement { app.buttons["conversation-" + title].firstMatch }

    /// "Resume…, An earlier conversation" in the + at the end of the tabs.
    private func openResumeSheet(picture: String? = nil) {
        button("workspace-new-tab").tap()
        let item = menuButton("Resume a Conversation…")
        XCTAssertTrue(item.waitForExistence(timeout: 4), app.debugDescription)
        if let picture { capture(picture, fold: false) }
        item.tap()
        XCTAssertTrue(conversation("Flaky bridge test on Linux").waitForExistence(timeout: 10), app.debugDescription)
    }

    /// Empties the search field in a page's bar.
    private func clearSearch(_ field: XCUIElement) {
        let clear = field.buttons.firstMatch
        if clear.waitForExistence(timeout: 2) {
            clear.tap()
        } else {
            field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 40))
        }
    }

    private var tabCount: Int {
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'")).count
    }

    private func terminalShows(_ words: String) -> Bool {
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-' AND value CONTAINS %@", words)
        ).firstMatch
        return grid.waitForExistence(timeout: 25)
    }

    /// From the +: the conversations of the project in front first, found by
    /// typing; one goes on as a chat, then says Open and leads to its tab,
    /// started once; another goes on in a Terminal from a long press; one that
    /// runs elsewhere and one whose agent is not here start nothing. The
    /// list's search finds them too.
    func testAConversationIsResumedOnceFromThePlusAndFoundAgain() throws {
        try startConversations()
        openResumeSheet(picture: "New tab")
        let order = [
            "Flaky bridge test on Linux", "Skip idle frames", "Rename the socket", "Seçiciyi yeniden çiz 🎨",
            "Find out why the bridge reconnects twice after the Mac wakes from sleep on a slow hotel network",
            "Profile the startup", "Rate limits for the routes", "Smaller previews", "Outline the talk",
        ]
        let heading = app.staticTexts["Other projects"].firstMatch
        XCTAssertTrue(heading.waitForExistence(timeout: 5), app.debugDescription)
        // Those in sight, at least the project's and three others: in this order.
        let tops = order.filter { conversation($0).exists }.map { conversation($0).frame.minY }
        XCTAssertGreaterThanOrEqual(tops.count, 8, app.debugDescription)
        XCTAssertEqual(tops, tops.sorted(), app.debugDescription)
        XCTAssertTrue(heading.frame.minY > tops[4] && heading.frame.maxY <= tops[5] + 1, app.debugDescription)
        XCTAssertTrue(
            conversation("Profile the startup").label.contains("Claude Code\u{A0}· Orbit"), app.debugDescription)
        XCTAssertEqual(conversation("Profile the startup").value as? String, "Running outside Moonship")
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        capture("Resume a conversation", fold: false)

        // Every word typed, in the title, the agent, the project or the folder.
        let field = element("resume-search")
        field.tap()
        field.typeText("socket")
        XCTAssertTrue(conversation("Flaky bridge test on Linux").waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(conversation("Rename the socket").exists, app.debugDescription)
        capture("Found", fold: false)
        clearSearch(field)
        field.typeText("seciciyi CIZ")
        let chosen = conversation("Seçiciyi yeniden çiz 🎨")
        XCTAssertTrue(chosen.waitForExistence(timeout: 5), app.debugDescription)
        let before = tabCount
        chosen.tap()

        // As a chat: what was said is there; the sheet closed.
        XCTAssertTrue(field.waitForNonExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("Seçiciyi yeniden çiz").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertEqual(tabCount, before + 1)
        capture("Resumed as a chat", fold: false)

        // Again from the shell: it says Open and leads to its tab, nothing new.
        openShellWorkspace()
        XCTAssertTrue(element("chat-field").waitForNonExistence(timeout: 5), app.debugDescription)
        openResumeSheet()
        let open = conversation("Seçiciyi yeniden çiz 🎨")
        XCTAssertTrue(open.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(open.value as? String, "Open in a tab")
        capture("Open", fold: false)
        open.tap()
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertEqual(tabCount, before + 1)

        // A press goes on as a chat; a long press offers the Terminal instead, in Orbit.
        openResumeSheet()
        let other = conversation("Rate limits for the routes")
        other.press(forDuration: 1.2)
        let terminal = app.buttons["Resume in a Terminal"].firstMatch
        XCTAssertTrue(terminal.waitForExistence(timeout: 5), app.debugDescription)
        capture("Long press", fold: false)
        terminal.tap()
        XCTAssertTrue(terminalShows("Stand-in Claude Code in a terminal"), app.debugDescription)
        capture("Resumed in a terminal", fold: false)

        // Orbit in front now: its own first. One that runs elsewhere says so
        // and starts nothing; so does one whose agent is not installed there.
        openResumeSheet()
        let running = conversation("Profile the startup")
        XCTAssertTrue(running.frame.minY < conversation("Flaky bridge test on Linux").frame.minY, app.debugDescription)
        XCTAssertEqual(conversation("Rate limits for the routes").value as? String, "Open in a tab")
        running.tap()
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(
            alert.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "running outside Moonship")).count > 0,
            alert.debugDescription)
        capture("Running elsewhere", fold: false)
        alert.buttons["OK"].tap()
        let socket = conversation("Rename the socket")
        socket.tap()
        XCTAssertTrue(alert.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(
            alert.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "Codex is not installed")).count > 0,
            alert.debugDescription)
        capture("Refused", fold: false)
        alert.buttons["OK"].tap()
        XCTAssertTrue(socket.waitForExistence(timeout: 5) && socket.isEnabled, app.debugDescription)
        button("Close").tap()

        // The list's search: after the workspaces, a few that match.
        showList()
        let search = element("workspace-search")
        search.tap()
        search.typeText("rate limits")
        let listed = app.buttons["listed-conversation-Rate limits for the routes"].firstMatch
        XCTAssertTrue(listed.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Conversations"].exists, app.debugDescription)
        XCTAssertTrue(listed.label.hasSuffix("Claude Code · Orbit"), listed.label)
        capture("List search", fold: false)
        listed.tap()
        XCTAssertTrue(terminalShows("Stand-in Claude Code in a terminal"), app.debugDescription)
    }

    /// Words that are in no title find the conversation they were said in,
    /// under a heading of its own, and a press goes on with it; where nothing
    /// is found it is said whose were searched (MS_TEST_CONVERSATIONS=1).
    func testAConversationIsFoundByWhatWasSaidInIt() throws {
        try startConversations()
        openResumeSheet()
        let field = element("resume-search")
        field.tap()
        field.typeText("test fail")
        let found = app.buttons["said-in-Flaky bridge test on Linux"].firstMatch
        XCTAssertTrue(found.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Said in conversations"].firstMatch.exists, app.debugDescription)
        XCTAssertFalse(conversation("Flaky bridge test on Linux").exists, app.debugDescription)
        XCTAssertEqual(
            found.label, "Why does the bridge test fail on Linux?, You\u{A0}· Flaky bridge test on Linux", app.debugDescription)
        capture("Said in conversations", fold: false)
        clearSearch(field)
        field.typeText("thundering herd")
        let searched = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH 'Searched: Claude Code, Codex, Pi,'"))
        XCTAssertTrue(searched.firstMatch.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Nothing found"].firstMatch.exists && !found.exists, app.debugDescription)
        capture("Nothing said", fold: false)
        clearSearch(field)
        field.typeText("test fail")
        XCTAssertTrue(found.waitForExistence(timeout: 15), app.debugDescription)
        found.tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("Why does the bridge test fail on Linux?").waitForExistence(timeout: 20), app.debugDescription)
    }

    /// New work shows the project's last conversations, to go on with one of
    /// those instead: a press opens it as a chat (MS_TEST_CONVERSATIONS=1).
    func testNewWorkGoesOnWithOneOfTheProjectsLastConversations() throws {
        try startConversations(list: true)
        // With the keyboard down: over one that is up the last conversations
        // are the first to go.
        openPage(of: "Projects")
        // Its name leads to the others, and its conversations stand under it: a
        // folder that is no project yet has none.
        let name = button("new-workspace-name")
        let rows = app.buttons.matching(identifier: "new-workspace-resume")
        let row = rows.matching(NSPredicate(format: "label BEGINSWITH 'Skip idle frames'")).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        name.tap()
        button("start-find-open-folder").tap()
        button("start-folder-Orbit").tap()
        button("start-folder-choose").tap()
        XCTAssertTrue(holds(name, "Orbit", timeout: 10), app.debugDescription)
        XCTAssertTrue(row.waitForNonExistence(timeout: 5), app.debugDescription)
        capture("New work in a folder that is no project yet", fold: false)
        name.tap()
        button("start-find-Projects").tap()
        XCTAssertTrue(holds(name, "Projects", timeout: 10), app.debugDescription)
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        // Of this project alone, and none that runs elsewhere.
        XCTAssertFalse(rows.matching(NSPredicate(format: "label BEGINSWITH 'Outline the talk'")).firstMatch.exists)
        capture("New work, last conversations", fold: false)
        row.tap()
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(said("Skip idle frames").waitForExistence(timeout: 20), app.debugDescription)
        capture("Gone on with", fold: false)
    }

    /// For the pictures: the list's search, which reads the conversations by
    /// itself before any sheet did; the sheet from the +, found by typing and
    /// finding nothing (MS_TEST_CONVERSATIONS=1).
    func testResumeAConversationLooksAsTheAppDoes() throws {
        try startConversations(list: true)
        let search = element("workspace-search")
        search.tap()
        search.typeText("socket")
        let listed = app.buttons["listed-conversation-Rename the socket"].firstMatch
        XCTAssertTrue(listed.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Conversations"].exists, app.debugDescription)
        XCTAssertTrue(listed.label.hasSuffix("Codex · Projects"), listed.label)
        capture("List search", fold: false)
        // A press there does what it does in the sheet: Codex is not here.
        listed.tap()
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(
            alert.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", "Codex is not installed")).count > 0,
            alert.debugDescription)
        capture("Refused from the list", fold: false)
        alert.buttons["OK"].tap()
        // The search stays as it was typed, until the system's own button closes it.
        XCTAssertEqual(search.value as? String, "socket", app.debugDescription)
        app.navigationBars.buttons["Close"].firstMatch.tap()
        XCTAssertTrue(listed.waitForNonExistence(timeout: 5), app.debugDescription)

        openShellWorkspace()
        openResumeSheet(picture: "New tab")
        capture("Resume a conversation", fold: false)
        let field = element("resume-search")
        field.tap()
        field.typeText("bridge")
        XCTAssertTrue(conversation("Skip idle frames").waitForNonExistence(timeout: 5), app.debugDescription)
        capture("Found", fold: false)
        field.typeText(" nowhere")
        XCTAssertTrue(conversation("Flaky bridge test on Linux").waitForNonExistence(timeout: 5), app.debugDescription)
        capture("Nothing found", fold: false)
        button("Close").tap()
    }

    /// A computer that can resume and has nothing to resume says so
    /// (MS_TEST_PROJECTS=1 without MS_TEST_CONVERSATIONS).
    func testResumeAConversationSaysWhenThereIsNone() throws {
        try XCTSkipIf(ProcessInfo.processInfo.environment["MS_TEST_CONVERSATIONS"] == "1", "Without conversations.")
        try startProjectFixture()
        button("workspace-new-tab").tap()
        let item = menuButton("Resume a Conversation…")
        XCTAssertTrue(item.waitForExistence(timeout: 4), app.debugDescription)
        item.tap()
        XCTAssertTrue(
            app.staticTexts["No conversations to resume here yet"].firstMatch.waitForExistence(timeout: 10),
            app.debugDescription)
        capture("Nothing to resume", fold: false)
    }

    func testResumeAConversationInTurkish() throws {
        try startConversations(turkish: true)
        button("workspace-new-tab").tap()
        let item = menuButton("Konuşmayı Sürdür…")
        XCTAssertTrue(item.exists, app.debugDescription)
        capture("Yeni sekme", fold: false)
        item.tap()
        XCTAssertTrue(conversation("Flaky bridge test on Linux").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Diğer projeler"].exists, app.debugDescription)
        capture("Konuşmayı sürdür", fold: false)
        conversation("Rate limits for the routes").press(forDuration: 1.2)
        XCTAssertTrue(app.buttons["Terminal’de Sürdür"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        capture("Uzun basış", fold: false)
    }

    func testResumeAConversationAtTheLargestType() throws {
        try startConversations(large: true)
        openResumeSheet()
        capture("Largest type", fold: false)
        presentedContent().swipeUp()
        capture("Largest type, further", fold: false)
    }

    /// Beside a session the list goes with one press and comes back with one,
    /// and so does the side panel, where there is room for that. Both stay as
    /// they were left: over a fold, a turn and an end of the app. The Terminal
    /// is told each new size once.
    func testTheListAndTheSidePanelGoWithOnePressAndStayAsTheyWereLeft() throws {
        // As it is new: the side panel can stand open since the last run.
        try start(arguments: ["-preferences", "<7b7d>"])
        // The system's own sign, in the list's head or, with that away, in the work's.
        let signs = NSPredicate(format: "label IN %@", ["Hide Sidebar", "Show Sidebar"])
        let list = app.buttons.matching(signs).firstMatch, side = app.buttons["panel-toggle"].firstMatch
        guard list.waitForExistence(timeout: 4) else {
            throw XCTSkip("Only a wide screen has the list beside the work.")
        }
        let device = XCUIDevice.shared, panel = app.buttons["panel-changes"].firstMatch
        defer { device.orientation = .portrait }
        func isAway(_ away: Bool, _ when: String) {
            comes(when + "\n" + app.debugDescription) {
                list.exists && list.label == (away ? "Show Sidebar" : "Hide Sidebar") && self.listStandsHere() != away
            }
        }
        // It says every size that it is given.
        let grid = try newTestTerminal(), input = app.textViews["terminal-input"].firstMatch
        if !app.keyboards.firstMatch.waitForExistence(timeout: 2) { button("keyboard").tap() }
        XCTAssertTrue(input.waitForExistence(timeout: 5), app.debugDescription)
        input.typeText(
            "perl -e '$|=1;$SIG{WINCH}=sub{print\"sized \",++$n,\".\\r\\n\"};print\"sized 0.\\r\\n\";sleep 1 while 1'\n"
        )
        func sizes() -> Int {
            let told = (grid.value as? String ?? "").components(separatedBy: "sized ").last ?? ""
            return Int(told.prefix { $0.isNumber }) ?? -1
        }
        comes("It never began.\n" + app.debugDescription) { sizes() >= 0 }
        if app.keyboards.firstMatch.exists { button("keyboard").tap() }
        func once(_ key: XCUIElement, _ what: String) {
            sleep(2)
            let before = sizes()
            key.tap()
            sleep(3)
            XCTAssertEqual(sizes(), before + 1, "\(what): how often the Terminal heard of its size")
        }
        isAway(false, "At first")
        let beside = grid.frame.width
        once(list, "The list goes")
        isAway(true, "After one press")
        XCTAssertGreaterThan(grid.frame.width, beside + 200)
        // The driver folds a Duo here and opens it again.
        capture("The list away")
        isAway(true, "After a fold")
        once(list, "The list comes")
        isAway(false, "After another press")
        XCTAssertEqual(grid.frame.width, beside, accuracy: 1)
        capture("The list beside the session", fold: false)

        // Nobody has asked for the side panel yet.
        list.tap()
        isAway(true, "Put away for the side panel")
        XCTAssertFalse(panel.exists, app.debugDescription)
        if side.waitForExistence(timeout: 3) {
            XCTAssertEqual(side.label, "Show Side Panel")
            once(side, "The side panel comes")
            XCTAssertTrue(panel.waitForExistence(timeout: 5), app.debugDescription)
            button("panel-files").tap()
            capture("The side panel", fold: false)
        }
        device.orientation = .landscapeLeft
        sleep(3)
        isAway(true, "Turned")
        capture("Turned", fold: false, fullDisplay: true)
        device.orientation = .portrait
        sleep(3)
        isAway(true, "Turned back")
        endTestTerminal(grid, immediately: true)
        app.terminate()
        try start(kept: true)
        isAway(true, "After the app opened again")
        if side.waitForExistence(timeout: 3) {
            XCTAssertEqual(side.label, "Hide Side Panel")
            XCTAssertTrue(button("panel-files").isSelected, app.debugDescription)
            side.tap()
            XCTAssertTrue(panel.waitForNonExistence(timeout: 5), app.debugDescription)
        }
        // New Work stands in the session's place, and the list comes back to it.
        connectSimulatedKeyboard()
        app.typeKey("n", modifierFlags: .command)
        XCTAssertTrue(element("new-workspace-task").waitForExistence(timeout: 5), app.debugDescription)
        capture("New Work without the list", fold: false)
        list.tap()
        isAway(false, "Beside New Work")
    }

    // MARK: The space of every screen (0.29)

    /// Puts away the sheet or pop-over in front: by its Close, Cancel or
    /// Done, else by a swipe down from its top, else by a tap beside it.
    private func putAway() {
        // A pop-over goes with a tap beside it.
        let beside = app.otherElements["PopoverDismissRegion"].firstMatch
        if beside.exists {
            beside.tap()
            sleep(1)
            return
        }
        // A Duo's cover keeps a bar's buttons in its side bar, outside the
        // navigation bar.
        for name in ["Close", "Cancel", "Done", "Kapat", "Vazgeç", "Bitti"] {
            let found = app.buttons.matching(NSPredicate(format: "label == %@", name)).allElementsBoundByIndex
            if let close = found.last(where: { $0.isHittable }) {
                close.tap()
                sleep(1)
                return
            }
        }
        let top = app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.16))
        top.press(forDuration: 0.05, thenDragTo: app.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.99)))
        sleep(1)
    }

    /// The rows and columns of the terminal in front, as its shell says
    /// them (`stty size`), written into the flow's log and its pictures'
    /// names; nil where they cannot be read.
    @discardableResult private func measureTerminal(_ grid: XCUIElement, _ name: String) -> String {
        let deadline = Date().addingTimeInterval(8)
        var said = ""
        while Date() < deadline {
            let text = grid.value as? String ?? ""
            if let line = text.split(separator: "\n").last(where: {
                $0.split(separator: " ").count == 2 && $0.split(separator: " ").allSatisfy { Int($0) != nil }
            }) {
                said = String(line)
                break
            }
            RunLoop.current.run(until: Date() + 0.2)
        }
        let rows = (grid.value as? String ?? "").split(separator: "\n", omittingEmptySubsequences: false).count
        func place(_ element: XCUIElement) -> String {
            element.exists ? "\(Int(element.frame.minX)),\(Int(element.frame.minY)) \(Int(element.frame.width))x\(Int(element.frame.height))" : "none"
        }
        let tops = "tabs \(place(app.scrollViews["workspace-tabs"].firstMatch)), bar \(place(app.navigationBars.firstMatch)), keys \(place(app.buttons["arrow-pad"].firstMatch))"
        let words = "MEASURE \(name): stty \(said.isEmpty ? "?" : said), lines in sight \(rows), canvas \(Int(grid.frame.width))x\(Int(grid.frame.height)) at y \(Int(grid.frame.minY)), window \(Int(app.windows.firstMatch.frame.width))x\(Int(app.windows.firstMatch.frame.height)), \(tops)"
        print(words)
        let note = XCTAttachment(string: words)
        note.name = "Measure " + name
        note.lifetime = .keepAlways
        add(note)
        return said
    }

    /// Every screen, for the pictures that measure where space goes
    /// (MS_TEST_SCENE=list MS_TEST_PROFILES=2 MS_TEST_PROJECTS=1): the
    /// list, searching, new work and its picker, a workspace, "+"
    /// and its options, a terminal with the keyboard up and down, Changes,
    /// Files, the browser, a chat with its field, Computers and Settings.
    func testEveryScreenForItsSpace() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_TEST_SCENE"] == "list", environment["MS_TEST_PROFILES"] == "2",
            environment["MS_TEST_PROJECTS"] == "1"
        else {
            throw XCTSkip("Use MS_TEST_SCENE=list MS_TEST_PROFILES=2 MS_TEST_PROJECTS=1.")
        }
        try start(list: true)
        // A step that cannot be reached leaves its picture out, not the rest.
        continueAfterFailure = true
        // MS_TEST_TURN=1: the phone turned a quarter, as an open Duo is held
        // upright.
        if environment["MS_TEST_TURN"] == "1" {
            // Which way is upright depends on the display: the first turn
            // that makes the window taller than wide.
            for turn in [UIDeviceOrientation.landscapeLeft, .landscapeRight, .portraitUpsideDown, .portrait] {
                XCUIDevice.shared.orientation = turn
                sleep(3)
                let frame = app.windows.firstMatch.frame
                print("MEASURE turned \(turn.rawValue): window \(Int(frame.width))x\(Int(frame.height))")
                if frame.height > frame.width { break }
            }
        }
        let orbit = app.buttons["workspace-row-orbit"].firstMatch
        XCTAssertTrue(orbit.waitForExistence(timeout: 15), app.debugDescription)
        sleep(2)
        capture("01 List", fold: false)

        let search = element("workspace-search")
        if search.waitForExistence(timeout: 3) {
            search.tap()
            sleep(1)
            capture("02 List, searching", fold: false)
            // The system's own button puts it away.
            button("Close").tap()
            sleep(1)
        }

        let task = newWork()
        task.typeText("Measure where the space goes")
        sleep(1)
        capture("04 New work", fold: false)
        element("new-workspace-agent").tap()
        if menuButton("Terminal Only").waitForExistence(timeout: 6) {
            capture("05 Who does it", fold: false)
            menuButton("Claude Code").tap()
        }

        showList()
        openFolder("orbit")
        let tabs = element("workspace-tabs")
        XCTAssertTrue(tabs.waitForExistence(timeout: 10), app.debugDescription)
        sleep(2)
        capture("06 Workspace", fold: false)
        // On a phone the edge swipe goes back to the list: the system's,
        // where the work was pushed over it (0.32).
        if app.buttons["BackButton"].firstMatch.exists {
            let window = app.windows.firstMatch
            window.coordinate(withNormalizedOffset: CGVector(dx: 0.005, dy: 0.5)).press(
                forDuration: 0.05, thenDragTo: window.coordinate(withNormalizedOffset: CGVector(dx: 0.8, dy: 0.5)))
            sleep(2)
            let back = orbit.exists && orbit.isHittable
            print("MEASURE swipe back: \(back ? "the list" : "stayed in the workspace")")
            if back {
                openFolder("orbit")
                XCTAssertTrue(tabs.waitForExistence(timeout: 10), app.debugDescription)
                sleep(2)
            }
        }

        options("Claude Code")
        _ = element("new-tab-plan").waitForExistence(timeout: 10)
        capture("07 New tab with options", fold: false)
        button("Cancel").tap()

        // A terminal of its own, filled, with the keyboard up and then down.
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        if grid.waitForExistence(timeout: 20) {
            sleep(2)
            button("keyboard").tap()
            sleep(1)
            // A neutral prompt: no picture names this computer or its account.
            app.typeText("PS1='$ '; clear\n")
            app.typeText("printf 'More notes\\n' >> README.md; printf 'one\\ntwo\\n' > notes.md\n")
            app.typeText("clear; seq 1 300; stty size\n")
            sleep(2)
            measureTerminal(grid, "terminal, keyboard up")
            capture("09 Terminal, keyboard", fold: false)
            app.typeText("sleep 3; clear; seq 1 300; stty size\n")
            button("keyboard").tap()
            sleep(5)
            measureTerminal(grid, "terminal, keyboard down")
            capture("10 Terminal", fold: false)
        }

        if openChanges() {
            sleep(3)
            capture("11 Changes", fold: false)
            leavePages()
        }

        sessionMenu().tap()
        if app.buttons["Files"].firstMatch.waitForExistence(timeout: 4) {
            app.buttons["Files"].firstMatch.tap()
            sleep(3)
            capture("12 Files", fold: false)
            button("BackButton").tap()
        }

        sessionMenu().tap()
        if app.buttons["Browser"].firstMatch.waitForExistence(timeout: 4) {
            app.buttons["Browser"].firstMatch.tap()
            sleep(3)
            capture("13 Browser", fold: false)
            putAway()
        }

        // A chat of a working day, read and then written in.
        do {
            options("Claude Code")
            choose("new-tab-open-as", "Chat")
            openWithOptions()
            let field = element("chat-field")
            if field.waitForExistence(timeout: 20) {
                write("day 1", in: field)
                let allow = element("ask-allow")
                // On a low screen the keys leave only a line of the question.
                let line = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Do you trust this folder?'"))
                if !allow.waitForExistence(timeout: 6), line.firstMatch.exists { line.firstMatch.tap() }
                if allow.waitForExistence(timeout: 4) { press(allow) }
                _ = said("Paragraph 20 of turn 1").waitForExistence(timeout: 40)
                presentedContent().swipeUp()
                // A tap on the answer puts the keyboard away: the chat as it is read.
                app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.6, dy: 0.35)).tap()
                sleep(3)
                capture("14 Chat", fold: false)
                field.tap()
                field.typeText("Keep this draft while the phone folds")
                sleep(1)
                capture("15 Chat, keyboard", fold: false)
                // Put away again: on an open Duo it stands over the places.
                app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.6, dy: 0.2)).tap()
            }
        }

        openComputers()
        sleep(2)
        capture("16 Computers", fold: false)
        openMore("list-settings")
        sleep(2)
        capture("17 Settings", fold: false)
        homeTab("agents")
    }

    /// Folding and unfolding keeps the work as it was: the terminal in
    /// front with its keyboard up, and the chat with what is written in its
    /// field (a Duo, MS_TEST_POSTURES='Fold, terminal|Fold, chat'; the
    /// scene of testEveryScreenForItsSpace).
    func testFoldingKeepsTheWorkAsItWas() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_POSTURE_STEPS"]?.contains("Fold, terminal") == true,
            environment["MS_TEST_SCENE"] == "list", environment["MS_TEST_PROFILES"] == "2"
        else {
            throw XCTSkip("Run on a Duo with MS_TEST_POSTURES='Fold, terminal|Fold, chat'.")
        }
        try start(list: true)
        continueAfterFailure = true
        let orbit = app.buttons["workspace-row-orbit"].firstMatch
        XCTAssertTrue(orbit.waitForExistence(timeout: 15), app.debugDescription)
        openFolder("orbit")
        XCTAssertTrue(element("workspace-tabs").waitForExistence(timeout: 10), app.debugDescription)
        newTab("Terminal")
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 20), app.debugDescription)
        let id = grid.identifier
        button("keyboard").tap()
        app.typeText("PS1='$ '; clear; seq 1 300\n")
        sleep(2)
        capture("Fold, terminal")
        sleep(2)
        XCTAssertTrue(app.descendants(matching: .any)[id].firstMatch.exists, app.debugDescription)
        XCTAssertTrue(app.keyboards.firstMatch.exists, "The keyboard went down on a fold.")
        capture("Fold, terminal, after", fold: false)

        options("Claude Code")
        choose("new-tab-open-as", "Chat")
        openWithOptions()
        let field = element("chat-field")
        XCTAssertTrue(field.waitForExistence(timeout: 20), app.debugDescription)
        write("day 1", in: field)
        _ = said("Paragraph 20 of turn 1").waitForExistence(timeout: 40)
        field.tap()
        let draft = "Keep this draft while the phone folds"
        field.typeText(draft)
        capture("Fold, chat")
        sleep(2)
        XCTAssertTrue(holds(element("chat-field"), draft, timeout: 5), app.debugDescription)
        capture("Fold, chat, after", fold: false)
    }

    /// A Duo that opens has the tab in front in sight among the others, and
    /// one that folds and opens again with the browser over the session has
    /// its list beside the session as the browser closes (a Duo,
    /// MS_TEST_SCENE=list and MS_TEST_CHAT_PLAY=round,
    /// MS_TEST_POSTURES='Stays open, session|Stays open, browser').
    func testFoldingUnderTheBrowserLeavesTheListAndTheTabInFront() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_POSTURE_STEPS"]?.contains("Stays open, browser") == true,
            environment["MS_TEST_SCENE"] == "list", environment["MS_TEST_CHAT_PLAY"] == "round"
        else {
            throw XCTSkip("Run on a Duo with MS_TEST_POSTURES='Stays open, session|Stays open, browser'.")
        }
        try start(list: true)
        openPlayed("Waiting")
        let front = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND selected == true")
        ).firstMatch
        XCTAssertTrue(front.waitForExistence(timeout: 5), app.debugDescription)
        let id = front.identifier
        continueAfterFailure = true
        func tabInSight(_ moment: String) {
            // Between the strip's beginning and the column with "+": the strip
            // itself may say that it is as wide as all its tabs.
            let (strip, tab) = (element("workspace-tabs"), app.buttons[id].firstMatch)
            let column = app.buttons["workspace-new-tab"].firstMatch
            XCTAssertTrue(tab.waitForExistence(timeout: 5) && tab.isSelected, moment)
            XCTAssertGreaterThanOrEqual(tab.frame.minX, strip.frame.minX - 1, moment)
            XCTAssertLessThanOrEqual(tab.frame.maxX, column.frame.minX, moment)
        }
        capture("Stays open, session")
        sleep(1)
        tabInSight("The tab in front went out of sight as the Duo opened.")
        // Begun on the open screen with the browser over the session: there the
        // first fold took the list, and only a second one brought it back.
        app.terminate()
        app.launchArguments += ["-MoonshipTestOpen", "chat:Waiting,sheet:browser"]
        app.launch()
        XCTAssertTrue(element("browser-address").waitForExistence(timeout: 15), app.debugDescription)
        sleep(2)
        capture("Stays open, browser")
        button("browser-close").tap()
        let new = app.buttons["new-workspace"].firstMatch
        XCTAssertTrue(new.waitForExistence(timeout: 5) && new.isHittable, "The list went as the Duo folded.")
        tabInSight("The tab in front went out of sight as the Duo opened under the browser.")
    }

    // MARK: The phones' 0.29

    /// Opens a played chat of 0.29 (MS_TEST_CHAT_PLAY=round) by its name:
    /// from the list in the window's scene, else among the fixture's tabs.
    private func openPlayed(_ name: String, chat: Bool = true) {
        // By its title, not by a state that holds the same word ("Waiting for you").
        // A shell's tab says its folder too since 0.31 ("orbit sh").
        let named = NSPredicate(format: "label == %@ OR label ENDSWITH %@", name, " " + name)
        let tab = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'"))
            .containing(named).firstMatch
        if !tab.exists || !tab.isHittable, !listStandsHere() { showList() }
        if !tab.exists || !tab.isHittable, listStandsHere() {
            // From the list: its row, else the workspace it was opened in.
            let row = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'agent-row-'"))
                .containing(NSPredicate(format: "label == %@", name)).firstMatch
            // A long list makes only the rows in sight.
            if !row.waitForExistence(timeout: 6) {
                for _ in 0..<5 where !row.exists { turnList(up: true) }
                if !row.exists { for _ in 0..<5 { turnList(up: false) } }
            }
            if row.exists {
                row.tap()
            } else {
                for project in ["orbit", "Projects"] where app.buttons["workspace-row-" + project].firstMatch.exists {
                    openFolder(project)
                    break
                }
            }
        }
        XCTAssertTrue(tab.waitForExistence(timeout: 15), app.debugDescription)
        // The strip scrolls until the tab is whole before New Tab.
        let strip = element("workspace-tabs")
        for _ in 0..<(strip.exists ? 6 : 0) {
            let end = app.buttons["workspace-new-tab"].firstMatch
            let limit = end.exists ? end.frame.minX : strip.frame.maxX
            if tab.frame.maxX <= limit + 1 { break }
            let y = tab.frame.midY
            let window = app.windows.firstMatch.coordinate(withNormalizedOffset: .zero)
            window.withOffset(CGVector(dx: limit - 16, dy: y))
                .press(forDuration: 0.05, thenDragTo: window.withOffset(CGVector(dx: max(strip.frame.minX, 60) + 10, dy: y)))
            sleep(1)
        }
        if !tab.isSelected { tab.tap() }
        guard chat else {
            sleep(2)
            return
        }
        XCTAssertTrue(element("chat-field").waitForExistence(timeout: 20), app.debugDescription)
    }

    /// The keyboard goes down with a tap on the conversation that presses
    /// nothing: on what a command writes where one runs, else at the edge
    /// beside words. A step's own row would open, an answer's Copy copy, and
    /// the keyboard stay. Where all of the edge is taken it is pulled down:
    /// a finger that moves lets go of what it began on. A Terminal's goes by
    /// its key, as a tap there is the program's.
    private func keyboardDown() {
        let keyboard = app.keyboards.firstMatch
        guard keyboard.exists else { return }
        let output = app.descendants(matching: .any).matching(identifier: "chat-live-output")
        let keys = app.buttons.matching(identifier: "keyboard")
        let sight = overKeyboard()
        let window = app.windows.firstMatch.coordinate(withNormalizedOffset: .zero)
        var tapped = true
        if let written = output.allElementsBoundByIndex.first(where: { $0.isHittable }) {
            written.tap()
        } else if let empty = sight?.empty {
            window.withOffset(CGVector(dx: empty.x, dy: empty.y)).tap()
        } else if sight == nil, let key = keys.allElementsBoundByIndex.first(where: { $0.isHittable }) {
            key.tap()
        } else {
            tapped = false
        }
        if tapped && keyboard.waitForNonExistence(timeout: 3) { return }
        guard let band = sight?.band else { return }
        // The pull takes the conversation along: one that stood at its end goes back there.
        let away = app.buttons["chat-to-end"].firstMatch.exists
        window.withOffset(CGVector(dx: band.midX, dy: band.midY))
            .press(
                forDuration: 0.05, thenDragTo: window.withOffset(CGVector(dx: band.midX, dy: keyboard.frame.maxY - 12)))
        _ = keyboard.waitForNonExistence(timeout: 3)
        if !away { toEnd() }
    }

    /// What of a conversation, or of the page of new work, is in sight over
    /// the keyboard, and the place in it with the most room around it where
    /// a tap presses nothing: at the conversation's edge, which its words
    /// keep off, or in the middle of the page. Nil over a Terminal.
    private func overKeyboard() -> (band: CGRect, empty: CGPoint?)? {
        guard let shown = try? app.snapshot() else { return nil }
        func flat(_ node: XCUIElementSnapshot) -> [XCUIElementSnapshot] { [node] + node.children.flatMap(flat) }
        let all = flat(shown).filter { !$0.frame.isEmpty }
        let feed = all.first { $0.identifier == "chat-feed" }
        let below = feed == nil ? "new-workspace-task" : "chat-field"
        guard let field = all.first(where: { $0.identifier == below })?.frame else { return nil }
        let across = feed?.frame ?? field
        // Under the bar and the tabs, down to the field.
        let top =
            all.filter { $0.elementType == .navigationBar || $0.identifier == "workspace-tabs" }.map(\.frame)
            .filter { $0.minX < across.midX && across.midX < $0.maxX && $0.maxY < field.minY }.map(\.maxY).max() ?? 0
        let band = CGRect(x: across.minX, y: top, width: across.width, height: field.minY - top)
        let x = feed == nil ? band.midX : band.minX + 5
        // What takes a touch there. What stands over the conversation, as a
        // line over the field does, takes it at all of its height.
        let presses: [XCUIElement.ElementType] = [.button, .link, .image, .switch, .textField, .textView]
        let own = feed.map(flat) ?? []
        var taken = own.filter { presses.contains($0.elementType) && $0.frame.minX < x + 12 }.map(\.frame)
        let over = feed == nil ? presses : presses + [.staticText]
        let inside = own.map(\.frame)
        taken += all.filter { over.contains($0.elementType) && $0.frame.intersects(band) && !inside.contains($0.frame) }
            .map(\.frame)
        var (from, widest) = (band.minY, (top: band.minY, height: CGFloat(0)))
        func room(to end: CGFloat) { if end - from > widest.height { widest = (from, end - from) } }
        // Those above and below what is in sight take nothing of it.
        for row in taken.sorted(by: { $0.minY < $1.minY }) where row.maxY > band.minY && row.minY < band.maxY {
            room(to: row.minY)
            from = max(from, row.maxY)
        }
        room(to: band.maxY)
        return (band, widest.height < 16 ? nil : CGPoint(x: x, y: widest.top + widest.height / 2))
    }

    /// Writes in the chat's field and queues it: while the agent works the
    /// words bring Send Now, and Queue beside it, over the field.
    private func queue(_ words: String) {
        XCTAssertTrue(typeInChat(words), app.debugDescription)
        let queue = button("chat-queue")
        XCTAssertEqual(queue.label, "Queue", app.debugDescription)
        XCTAssertEqual(button("chat-send").label, "Send Now", app.debugDescription)
        queue.tap()
    }

    /// On a hardware keyboard ⌘Return sends what is written, into the turn at
    /// work too; Return on the screen's begins a new line. `ChatKeysTests` has
    /// the other keys.
    func testCommandReturnSendsFromAKeyboard() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "round" else {
            throw XCTSkip("Play the chats of 0.29 in the fixture (MS_TEST_CHAT_PLAY=round).")
        }
        if ProcessInfo.processInfo.environment["MS_TEST_SCENE"] == nil { try start() } else { try start(list: true) }
        openPlayed("Waiting")
        XCTAssertTrue(said("Now make the cover screen").waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(typeInChat("First the ring\nthen the rows"), app.debugDescription)
        XCTAssertEqual(element("chat-field").value as? String, "First the ring\nthen the rows", app.debugDescription)
        connectSimulatedKeyboard()
        // typeKey(.return) emits no input on a simulator, as .delete.
        app.typeKey("\n", modifierFlags: .command)
        let mine = app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", "You said, First the ring"))
        XCTAssertTrue(mine.firstMatch.waitForExistence(timeout: 10), app.debugDescription)
        // It went into the turn, and does not wait for its end.
        XCTAssertFalse(element("chat-queue-card-0").exists, app.debugDescription)
        capture("Sent from a keyboard", fold: false)
    }

    /// The chat lines in sight between the tabs and what stands over the
    /// field, at the size of the answer's words (16 points, 8 between).
    private func measureChat(_ what: String) {
        let top = element("workspace-tabs").exists ? element("workspace-tabs").frame.maxY : app.windows.firstMatch.frame.minY
        var bottom = element("chat-field").frame.minY - 8
        for id in ["chat-todos", "chat-by-itself", "ask-allow", "ask-answer"] {
            let over = element(id)
            if over.exists, over.frame.minY > top { bottom = min(bottom, over.frame.minY) }
        }
        let keyboard = app.keyboards.firstMatch
        print(
            "MEASURE chat \(what): \(Int(bottom - top)) pt in sight, \(Int((bottom - top) / 27.1)) lines of 27.1 pt; keyboard \(keyboard.exists ? Int(keyboard.frame.height) : 0) pt; window \(Int(app.windows.firstMatch.frame.width))x\(Int(app.windows.firstMatch.frame.height))"
        )
    }

    /// A played chat at work (MS_TEST_CHAT_PLAY=round): a message written
    /// while it works waits as a card; it is changed in the field and goes
    /// back to its place, is sent now, is gone back to, and comes back with
    /// Undo.
    func testAWaitingMessageIsChangedSentNowGoneBackToAndBroughtBack() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_CHAT_PLAY"] == "round" else {
            throw XCTSkip("Play the chats of 0.29 in the fixture (MS_TEST_CHAT_PLAY=round).")
        }
        if ProcessInfo.processInfo.environment["MS_TEST_SCENE"] == nil {
            try start()
        } else {
            try start(list: true)
        }
        openPlayed("Waiting")
        let field = element("chat-field")
        XCTAssertTrue(said("Now make the cover screen").waitForExistence(timeout: 15), app.debugDescription)
        queue("Check the cover screen too")
        // It waits at the conversation's end, where it will stand once sent.
        let card = element("chat-queue-card-0")
        XCTAssertTrue(card.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("Check the cover screen too").exists, app.debugDescription)
        XCTAssertTrue(said("Sent when the turn ends").exists, app.debugDescription)
        capture("Walk, one waiting, keyboard", fold: false)
        // Changed in the field, from its menu, it goes back to its place.
        button("chat-queue-menu-0").tap()
        menuButton("Edit").tap()
        XCTAssertTrue(holds(field, "Check the cover screen too", timeout: 5), app.debugDescription)
        field.coordinate(withNormalizedOffset: CGVector(dx: 0.97, dy: 0.5)).tap()
        field.typeText(" and the inner one")
        button("chat-send").tap()
        let changed = "Check the cover screen too and the inner one"
        XCTAssertTrue(card.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said(changed).waitForExistence(timeout: 5), app.debugDescription)
        capture("Walk, changed", fold: false)
        // Sent now: the agent takes it while it works.
        button("chat-queue-now-0").tap()
        XCTAssertTrue(card.waitForNonExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said("You said, " + changed).waitForExistence(timeout: 10), app.debugDescription)
        // Stopped, it can be gone back to.
        keyboardDown()
        let stop = app.buttons.matching(identifier: "chat-stop").allElementsBoundByIndex.first { $0.isHittable }
        XCTAssertNotNil(stop, app.debugDescription)
        stop?.tap()
        // A message sent now joined the turn at work; one that begins a turn
        // is one the conversation goes back to. What goes on after the turn
        // stands under its head, and can fill the screen.
        if !said("Stopped after").waitForExistence(timeout: 5) { element("chat-feed").swipeDown() }
        XCTAssertTrue(said("Stopped after").waitForExistence(timeout: 5), app.debugDescription)
        let again = "Measure the inner screen too"
        field.tap()
        field.typeText(again)
        button("chat-send").tap()
        XCTAssertTrue(said("You said, " + again).waitForExistence(timeout: 10), app.debugDescription)
        keyboardDown()
        let edit = app.buttons["chat-edit-from-here"].firstMatch
        XCTAssertTrue(edit.waitForExistence(timeout: 15), app.debugDescription)
        edit.tap()
        let keep = app.buttons["Keep the Files"].firstMatch
        XCTAssertTrue(keep.waitForExistence(timeout: 5), app.debugDescription)
        capture("Walk, edit from here", fold: false)
        keep.tap()
        XCTAssertTrue(holds(field, again, timeout: 10), app.debugDescription)
        XCTAssertTrue(said("You said, " + again).waitForNonExistence(timeout: 10), app.debugDescription)
        let undo = app.buttons["note-action-undo"].firstMatch
        XCTAssertTrue(undo.waitForExistence(timeout: 10), app.debugDescription)
        capture("Walk, gone back", fold: false)
        undo.tap()
        XCTAssertTrue(said("You said, " + again).waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(
            XCTWaiter().wait(
                for: [XCTNSPredicateExpectation(predicate: NSPredicate(format: "NOT (value CONTAINS %@)", again), object: field)],
                timeout: 5) == .completed, "The field kept the words Undo took back.")
        capture("Walk, brought back", fold: false)
    }

    /// Messages that wait are moved among each other (MS_TEST_CHAT_PLAY=round):
    /// held by its words one lifts, and the others make room for it.
    func testAWaitingMessageIsMovedWithTheFinger() throws {
        try needs(["MS_TEST_CHAT_PLAY": "round"])
        try start(list: ProcessInfo.processInfo.environment["MS_TEST_SCENE"] != nil)
        openPlayed("Waiting")
        XCTAssertTrue(said("Now make the cover screen").waitForExistence(timeout: 15), app.debugDescription)
        let (first, second, third) = ("First the ring", "Then the rows", "Last the words")
        for (at, words) in [first, second, third].enumerated() {
            queue(words)
            XCTAssertTrue(element("chat-queue-card-\(at)").waitForExistence(timeout: 10), app.debugDescription)
        }
        keyboardDown()
        func waits(_ words: String...) {
            func tops() -> [CGFloat] { words.map { app.staticTexts[$0].firstMatch.frame.minY } }
            comes("\(words) wait at \(tops())") { tops() == tops().sorted() && Set(tops()).count == words.count }
        }
        func carry(_ words: String, to other: String, at part: CGFloat) {
            let place = app.staticTexts[other].firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: part))
            app.staticTexts[words].firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
                .press(forDuration: 1.2, thenDragTo: place, withVelocity: 260, thenHoldForDuration: 0.3)
        }
        waits(first, second, third)
        carry(third, to: first, at: 0.2)
        waits(third, first, second)
        carry(first, to: second, at: 0.8)
        waits(third, second, first)
        capture("Messages moved", fold: false)
        // Held and let go of where it was, it has its menu: the rest, and no steps.
        // The place beside the menu goes by it: the app's own is on a Duo's other display.
        let edit = app.buttons["Edit"].firstMatch
        let beside = edit.coordinate(withNormalizedOffset: CGVector(dx: -0.3, dy: 0.5))
        app.staticTexts[third].firstMatch.press(forDuration: 1)
        XCTAssertTrue(edit.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["Move Up"].exists || app.buttons["Move Down"].exists, app.debugDescription)
        capture("A message’s menu", fold: false)
        beside.tap()
        XCTAssertTrue(edit.waitForNonExistence(timeout: 5), app.debugDescription)
        waits(third, second, first)
        // So does a tap on its words, also over the keyboard.
        for time in 1...4 {
            element("chat-field").tap()
            XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
            app.staticTexts[third].firstMatch.tap()
            XCTAssertTrue(edit.waitForExistence(timeout: 3), "\(time)\n" + app.debugDescription)
            sleep(1)
            XCTAssertTrue(edit.exists, "It went again, \(time)\n" + app.debugDescription)
            beside.tap()
            XCTAssertTrue(edit.waitForNonExistence(timeout: 5), app.debugDescription)
            keyboardDown()
        }
        app.staticTexts[third].firstMatch.tap()
        menuButton("Don’t Send").tap()
        XCTAssertTrue(app.staticTexts[third].firstMatch.waitForNonExistence(timeout: 10), app.debugDescription)
        waits(second, first)
    }

    /// More waits than there is room for (MS_TEST_CHAT_PLAY=round): the conversation
    /// goes on by itself under the one that is held, to the first of them. They wait
    /// on after it: it has a fixture of its own.
    func testAWaitingMessageGoesOnPastWhatIsSeen() throws {
        try needs(["MS_TEST_CHAT_PLAY": "round"])
        try start(list: ProcessInfo.processInfo.environment["MS_TEST_SCENE"] != nil)
        openPlayed("Waiting")
        XCTAssertTrue(said("Now make the cover screen").waitForExistence(timeout: 15), app.debugDescription)
        let names = ["The first", "The second", "The third"]
        for (at, name) in names.enumerated() {
            queue(name + String(repeating: "\n", count: 11) + "ends here")
            XCTAssertTrue(element("chat-queue-card-\(at)").waitForExistence(timeout: 10), app.debugDescription)
        }
        keyboardDown()
        func one(_ name: String) -> XCUIElement {
            app.staticTexts.matching(NSPredicate(format: "label BEGINSWITH %@", name)).firstMatch
        }
        func top(_ name: String) -> CGFloat { one(name).frame.minY }
        let feed = element("chat-feed"), list = feed.frame, held = one(names[2])
        XCTAssertLessThan(top(names[0]), list.minY - 60, app.debugDescription)
        let place = feed.coordinate(withNormalizedOffset: .zero)
            .withOffset(CGVector(dx: held.frame.midX - list.minX, dy: 8))
        held.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.2)).press(
            forDuration: 1, thenDragTo: place, withVelocity: 260, thenHoldForDuration: 3)
        comes("\(names.map(top))") { top(names[2]) < top(names[0]) && top(names[0]) < top(names[1]) }
        XCTAssertGreaterThanOrEqual(top(names[2]), list.minY - 1, app.debugDescription)
        capture("Before all of them", fold: false)
    }

    /// The pictures of the phones' 0.29 (MS_TEST_SCENE=list,
    /// MS_TEST_CHAT_PLAY=round, MS_TEST_STAND_INS=1): the list with its
    /// marks, its filters and its notifications; a chat at work, its panels, its queue, what
    /// it may do, going back; a plan that ran out; a project's actions.
    /// MS_TEST_PARTS (list, chat, work, terminal; all by default) names the
    /// parts; those of 2b are tasks (MS_TEST_TASKS=1), pull (MS_TEST_GH=lab),
    /// cut, remote and behind. MS_TEST_TURKISH=1 shows them in Turkish.
    func testThePhonesOf029InPictures() throws {
        let environment = ProcessInfo.processInfo.environment
        guard environment["MS_TEST_SCENE"] == "list", environment["MS_TEST_CHAT_PLAY"] == "round" else {
            throw XCTSkip("Use MS_TEST_SCENE=list MS_TEST_CHAT_PLAY=round MS_TEST_STAND_INS=1.")
        }
        let parts = Set((environment["MS_TEST_PARTS"] ?? "list,chat,work,terminal").components(separatedBy: ","))
        let turkish = environment["MS_TEST_TURKISH"] == "1"
        try start(turkish: turkish, list: true)
        continueAfterFailure = true
        let orbit = app.buttons["workspace-row-orbit"].firstMatch
        XCTAssertTrue(orbit.waitForExistence(timeout: 15), app.debugDescription)
        sleep(2)
        if parts.contains("list") { listPictures() }
        if parts.contains("chat") { chatPictures() }
        if parts.contains("work") { workPictures() }
        if parts.contains("terminal") { terminalPictures() }
        if parts.contains("tasks") { taskPictures(turkish ? ", Turkish" : "") }
        if parts.contains("form") { formPictures(turkish ? ", Turkish" : "") }
        if parts.contains("keys") { keyPictures() }
        if parts.contains("pull2") { pullRequestPictures() }
        if parts.contains("git") { gitPictures() }
        if parts.contains("w2") { wave2Pictures(turkish ? ", Turkish" : "") }
        if parts.contains("ipad") { iPadPictures() }
        if parts.contains("pull") { pullPictures(turkish ? ", Turkish" : "") }
        if parts.contains("cut") { cutPictures() }
        if parts.contains("remote") { remotelessPictures() }
        if parts.contains("behind") { behindPictures(turkish ? ", Turkish" : "") }
    }

    // MARK: More

    /// The app on the fixture computer, opened on a page by its route.
    private func startAt(_ route: String, turkish: Bool = false, extra: [String] = []) {
        continueAfterFailure = false
        app.launchArguments =
            [
                "-MoonshipTestHost", "-AppleLanguages", turkish ? "(tr)" : "(en)", "-AppleLocale",
                turkish ? "tr_TR" : "en_US", "-MoonshipTestOpen", route,
            ] + extra
        app.launch()
    }

    /// From another place back to the session: on a narrow screen it stands
    /// alone again, with its keys where they stood.
    func testTheSessionStandsAloneAfterAnotherPlace() throws {
        try start()
        let (keys, tasks) = (app.buttons["keyboard"].firstMatch, place("tasks"))
        XCTAssertTrue(keys.waitForExistence(timeout: 6), app.debugDescription)
        let (foot, beside) = (keys.frame, tasks.exists && tasks.isHittable)
        /// Another place is in front, and the session as it was left.
        func leave() {
            app.terminate()
            startAt("terminal,place:tasks")
            XCTAssertTrue(element("tasks-page").waitForExistence(timeout: 20), app.debugDescription)
        }
        leave()
        place("agents").tap()
        XCTAssertTrue(keys.waitForExistence(timeout: 6), app.debugDescription)
        for _ in 0..<16 where (tasks.exists && tasks.isHittable) != beside || keys.frame != foot {
            RunLoop.current.run(until: Date() + 0.25)
        }
        XCTAssertEqual(tasks.exists && tasks.isHittable, beside, app.debugDescription)
        XCTAssertEqual(keys.frame, foot)
        alive()
        capture("The session after another place", fold: false)
        // Another place that opens the work shows its own list first; the
        // session is where it was left.
        leave()
        place("inbox").tap()
        XCTAssertTrue(element("inbox-page").waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertEqual(sessionInFront(within: 1), beside, app.debugDescription)
        place("agents").tap()
        XCTAssertTrue(keys.wait(for: \.isHittable, toEqual: true, timeout: 6), app.debugDescription)
        alive()
    }

    /// The Terminal in front has its keys, and the keyboard comes and goes.
    private func alive(file: StaticString = #filePath, line: UInt = #line) {
        let (escape, keys) = (app.buttons["strip-key-1"].firstMatch, app.buttons["keyboard"].firstMatch)
        let board = app.keyboards.firstMatch
        XCTAssertTrue(
            escape.wait(for: \.isEnabled, toEqual: true, timeout: 6), app.debugDescription, file: file, line: line)
        let up = board.exists
        for turn in [!up, up] {
            keys.tap()
            XCTAssertTrue(
                turn ? board.waitForExistence(timeout: 6) : board.waitForNonExistence(timeout: 6),
                "The keyboard \(turn ? "comes" : "goes")", file: file, line: line)
        }
    }

    /// Each row of More opens its page, over the list or beside it, and is
    /// marked there; the page has one way out.
    func testEachRowOfMoreOpensItsPage() throws {
        try start(list: true)
        for (row, page, title) in [
            ("more-pulls", "pulls-page", "Pull Requests"), ("more-projects", "projects-page", "Projects"),
            ("more-computers", "computers-page", "Computers"), ("more-usage", "usage-page", "Usage"),
            ("list-settings", "settings-page", "Settings"),
        ] {
            openMore(row)
            XCTAssertTrue(element(page).waitForExistence(timeout: 5), row)
            XCTAssertTrue(app.navigationBars[title].exists, title)
            XCTAssertFalse(app.buttons["Close"].exists, "\(row) has one way out")
            marked(app.buttons[row].firstMatch)
        }
        // The place stands where it was left, however the person comes back.
        homeTab("agents")
        XCTAssertTrue(app.buttons["new-workspace"].waitForExistence(timeout: 4))
        homeTab("more")
        XCTAssertTrue(element("settings-page").waitForExistence(timeout: 4), app.debugDescription)
    }

    /// Connecting from a computer's own page leaves the person there: the
    /// page shows how it goes, and More stays in front.
    func testConnectingAComputerStaysOnItsPage() throws {
        startAt("net:offline,more:computers/computer")
        XCTAssertTrue(element("computer-page").waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(cardRow("computer-status", says: "Not connected"), app.debugDescription)
        let connect = button("computer-connect")
        checkPlaces(clearOf: connect)
        capture("A computer, offline", fold: false)
        connect.tap()
        XCTAssertTrue(cardRow("computer-status", says: "Connected", timeout: 14), app.debugDescription)
        XCTAssertTrue(element("computer-page").exists)
        XCTAssertTrue(connect.waitForNonExistence(timeout: 3))
        capture("A computer, connected", fold: false)
        // Let go by its person it asks for its sign-in again, over the page.
        visibleButton("computer-disconnect").tap()
        button("computer-connect").tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        button("Close").tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForNonExistence(timeout: 4))
        XCTAssertTrue(element("computer-page").exists, "The person stays where they are")
    }

    /// The same from the row of a computer in the list of them, which says
    /// what it needs and does it.
    func testAComputersRowConnectsItWhereItStands() throws {
        startAt("net:offline,more:computers")
        XCTAssertTrue(element("computers-page").waitForExistence(timeout: 15), app.debugDescription)
        let act = button("computer-act")
        XCTAssertEqual(act.label, "Connect")
        XCTAssertTrue(app.buttons["why-not-connected"].exists)
        act.tap()
        XCTAssertTrue(act.waitForNonExistence(timeout: 14), app.debugDescription)
        XCTAssertTrue(app.buttons["why-not-connected"].waitForNonExistence(timeout: 4))
        XCTAssertTrue(element("computers-page").exists, "The person stays where they are")
    }

    /// A new name is saved, and the connection goes on.
    func testAComputersNameChangesWithoutLosingItsConnection() throws {
        try start()
        openComputer()
        visibleButton("computer-edit").tap()
        let save = button("save-computer")
        XCTAssertFalse(save.isEnabled, "Nothing was changed yet")
        let name = app.textFields["computer-name"].firstMatch
        for _ in 0..<4 where !name.exists || !name.isHittable { presentedContent().swipeUp() }
        // At the end of what is written there.
        name.coordinate(withNormalizedOffset: CGVector(dx: 0.98, dy: 0.5)).tap()
        name.typeText(" Two")
        XCTAssertTrue(save.wait(for: \.isEnabled, toEqual: true, timeout: 3))
        save.tap()
        XCTAssertTrue(app.navigationBars["Studio Two"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(cardRow("computer-status", says: "Connected", timeout: 1), app.debugDescription)
        XCTAssertFalse(app.buttons["computer-connect"].exists)
    }

    /// Why a computer does not connect, and the ways on from there; computers
    /// of one name are told apart by their accounts.
    func testWhyAComputerDoesNotConnect() throws {
        startAt("net:gone,more:computers", extra: ["-MoonshipTestComputers"])
        XCTAssertTrue(element("computers-page").waitForExistence(timeout: 15), app.debugDescription)
        for port in ["2233", "2244"] { XCTAssertTrue(scrolled(to: said(port)), app.debugDescription) }
        capture("Several computers", fold: false)
        // Where several are not reached, first which.
        let why = visibleButton("why-not-connected")
        XCTAssertEqual(why.label, "Why Can’t I Connect?")
        why.tap()
        menuButton("Luna").tap()
        XCTAssertTrue(element("why-page").waitForExistence(timeout: 5), app.debugDescription)
        for words in ["luna.invalid", "tmux", "alex"] { XCTAssertTrue(said(words).exists, words) }
        button("BackButton").tap()
        // Its own page leads there too.
        visibleButton("computer-Luna").tap()
        visibleButton("why-not-connected").tap()
        XCTAssertTrue(element("why-page").waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(button("computer-connect").label, "Try Again")
        checkPlaces(clearOf: button("computer-connect"))
        capture("Why it does not connect", fold: false)
        pageMenu().tap()
        menuButton("Edit Computer…").tap()
        XCTAssertTrue(app.textFields["computer-address"].waitForExistence(timeout: 5), app.debugDescription)
        button("BackButton").tap()
        XCTAssertTrue(element("why-page").waitForExistence(timeout: 5))
    }

    /// A page with its main action stands alone on a narrow screen: the
    /// places are there only where its list stands beside it.
    private func checkPlaces(clearOf action: XCUIElement) {
        let (list, places) = (app.buttons["more-computers"].firstMatch, place("more"))
        let beside = list.exists && list.isHittable
        for _ in 0..<12 where (places.exists && places.isHittable) != beside {
            RunLoop.current.run(until: Date() + 0.25)
        }
        XCTAssertEqual(places.exists && places.isHittable, beside, app.debugDescription)
        XCTAssertTrue(action.isHittable)
    }

    /// Where the one computer is away a place offers to connect it, clear of
    /// the places themselves; they stay, for this is one of them.
    func testTheWayToConnectStandsClearOfThePlaces() throws {
        for route in ["more:projects", "place:tasks"] {
            startAt("net:offline," + route)
            let connect = button("place-connect")
            capture("A place, offline, " + route, fold: false)
            for name in ["agents", "inbox", "tasks", "more"] {
                let other = place(name)
                XCTAssertTrue(other.exists && other.isHittable, name)
                XCTAssertFalse(
                    connect.frame.insetBy(dx: 0, dy: -4).intersects(other.frame),
                    "\(connect.frame), \(name) \(other.frame)")
            }
            app.terminate()
        }
    }

    /// A computer is removed on its page alone, once it was asked.
    func testAComputerIsRemovedOnItsPage() throws {
        startAt("more:computers/computer@Luna", extra: ["-MoonshipTestComputers"])
        XCTAssertTrue(element("computer-page").waitForExistence(timeout: 15), app.debugDescription)
        visibleButton("computer-remove").tap()
        let now = questionButton("computer-remove-now", "Remove")
        XCTAssertTrue(now.waitForExistence(timeout: 4), app.debugDescription)
        capture("Remove a computer", fold: false)
        cancelQuestion("computer-remove-cancel")
        XCTAssertTrue(now.waitForNonExistence(timeout: 4))
        XCTAssertTrue(element("computer-page").exists)
        visibleButton("computer-remove").tap()
        XCTAssertTrue(now.waitForExistence(timeout: 4))
        now.tap()
        XCTAssertTrue(app.buttons["computer-Studio"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["computer-Luna"].waitForNonExistence(timeout: 4))
        XCTAssertFalse(element("computer-page").exists)
    }

    /// The computers that one of this phone's is connected with stand in a line
    /// over the agents, and come with one press. Each says by which way it is
    /// reached, and goes along with the one that leads to it.
    func testTheOthersOfAComputerComeAndGoWithIt() throws {
        startAt("list,network:three")
        XCTAssertTrue(said("MacBook Pro has 3 more computers").waitForExistence(timeout: 20), app.debugDescription)
        capture("Three more computers")
        // A press counts once the line has stood still.
        sleep(1)
        button("network-more-do").tap()
        XCTAssertTrue(said("4 computers are on this phone now").waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(element("network-more").exists)
        openComputers()
        capture("Four computers", fold: false)
        for name in ["studio", "mac-mini", "pc"] {
            XCTAssertTrue(scrolled(to: app.buttons["computer-" + name].firstMatch), app.debugDescription)
        }
        visibleButton("computer-pc").tap()
        XCTAssertTrue(cardRow("computer-transport", says: "Through MacBook Pro"), app.debugDescription)
        XCTAssertFalse(app.buttons["computer-edit"].exists || app.buttons["computer-login"].exists)
        capture("One that is reached through another", fold: false)
        back()
        for _ in 0..<4 where !app.buttons["computer-MacBook Pro"].isHittable { presentedContent().swipeDown() }
        button("computer-MacBook Pro").tap()
        visibleButton("computer-remove").tap()
        let now = questionButton("computer-remove-now", "Remove")
        XCTAssertTrue(now.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(said("are reached through it and leave this phone too").exists, app.debugDescription)
        capture("Remove one with those behind it", fold: false)
        now.tap()
        XCTAssertTrue(app.buttons["computer-pc"].waitForNonExistence(timeout: 6), app.debugDescription)
        XCTAssertFalse(app.buttons["computer-MacBook Pro"].exists)
    }

    /// On the map one of them is put on this phone by itself, and this phone is
    /// given its name.
    func testTheMapPutsAComputerOnThisPhoneAndNamesIt() throws {
        startAt("network:three,more:computers")
        let pale = app.buttons["map-add-studio"].firstMatch
        XCTAssertTrue(pale.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertGreaterThanOrEqual(min(pale.frame.width, pale.frame.height), 44)
        XCTAssertEqual(button("map-add-all").label, "Add All 3")
        capture("The map")
        pale.tap()
        XCTAssertTrue(pale.waitForNonExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(scrolled(to: app.buttons["computer-studio"].firstMatch), app.debugDescription)
        for _ in 0..<4 where !app.buttons["map-phone"].isHittable { presentedContent().swipeDown() }
        XCTAssertEqual(button("map-add-all").label, "Add All 2")
        button("map-phone").tap()
        let naming = app.alerts.firstMatch
        XCTAssertTrue(naming.waitForExistence(timeout: 4), app.debugDescription)
        capture("The name of this phone", fold: false)
        naming.textFields.firstMatch.typeText(" of Mine")
        naming.buttons["Save"].firstMatch.tap()
        XCTAssertTrue(said(" of Mine").waitForExistence(timeout: 5), app.debugDescription)
        // Left empty, it goes by its model again.
        button("map-phone").tap()
        XCTAssertTrue(naming.waitForExistence(timeout: 4), app.debugDescription)
        naming.textFields.firstMatch.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 40))
        naming.buttons["Save"].firstMatch.tap()
        XCTAssertTrue(said(" of Mine").waitForNonExistence(timeout: 5), app.debugDescription)
    }

    /// What an agent asks for comes up by itself, once, and waits in the line
    /// over the agents. A yes does it; a no leaves all as it was.
    func testAnAgentsQuestionIsAnsweredOnThisPhone() throws {
        for allowed in [false, true] {
            startAt("list,network:asks")
            let sheet = app.navigationBars["Claude Code asks"]
            XCTAssertTrue(sheet.waitForExistence(timeout: 20), app.debugDescription)
            XCTAssertTrue(said("Connect this phone with studio and mac-mini").exists, app.debugDescription)
            capture("An agent asks", fold: !allowed)
            button("Close").tap()
            XCTAssertTrue(sheet.waitForNonExistence(timeout: 5), app.debugDescription)
            sleep(1)
            XCTAssertFalse(sheet.exists, "It comes up by itself once")
            XCTAssertTrue(app.buttons["network-ask-do"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
            sleep(1)
            button("network-ask-do").tap()
            XCTAssertTrue(sheet.waitForExistence(timeout: 5), app.debugDescription)
            sleep(1)
            button(allowed ? "network-allow" : "network-refuse").tap()
            XCTAssertTrue(sheet.waitForNonExistence(timeout: 5), app.debugDescription)
            XCTAssertTrue(element("network-ask").waitForNonExistence(timeout: 5), app.debugDescription)
            let told = said("3 computers are on this phone now")
            if allowed {
                XCTAssertTrue(told.waitForExistence(timeout: 8), app.debugDescription)
            } else {
                XCTAssertFalse(told.waitForExistence(timeout: 2))
                // What it asked for can still be had with a press.
                XCTAssertTrue(element("network-more").waitForExistence(timeout: 5), app.debugDescription)
            }
            app.terminate()
        }
    }

    /// A folder of the computer becomes a project, is named anew and leaves
    /// the list, all in the projects' own page. Of one with something open in
    /// it the question names the tabs.
    func testAProjectIsOpenedNamedAndRemovedInItsPage() throws {
        try start(list: true)
        openMore("more-projects")
        let add = button("project-add")
        XCTAssertTrue(add.wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)
        add.tap()
        button("start-folder-Sketchbook").tap()
        XCTAssertTrue(app.navigationBars["Sketchbook"].waitForExistence(timeout: 6), app.debugDescription)
        capture("Open a folder", fold: false)
        button("start-folder-choose").tap()
        // The page of new work stands on it. Without a word it is only added.
        XCTAssertTrue(holds(button("new-workspace-name"), "Sketchbook", timeout: 10), app.debugDescription)
        keyboardDown()
        XCTAssertEqual(button("start-workspace").label, "Add")
        button("start-workspace").tap()
        XCTAssertTrue(said("In your projects now.").waitForExistence(timeout: 10), app.debugDescription)
        showList()
        openMore("more-projects")
        let row = app.buttons["project-Sketchbook"].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 10), app.debugDescription)
        row.swipeLeft()
        button("project-name").tap()
        let naming = app.alerts.firstMatch
        XCTAssertTrue(naming.waitForExistence(timeout: 4), app.debugDescription)
        naming.textFields.firstMatch.typeText(" Two")
        capture("Rename a project", fold: false)
        naming.buttons["Rename"].firstMatch.tap()
        let named = app.buttons["project-Sketchbook Two"].firstMatch
        XCTAssertTrue(named.waitForExistence(timeout: 10), app.debugDescription)
        named.swipeLeft()
        button("project-remove").tap()
        let now = questionButton("project-remove-now", "Remove")
        XCTAssertTrue(now.waitForExistence(timeout: 4), app.debugDescription)
        capture("Remove a project", fold: false)
        cancelQuestion("project-remove-cancel")
        XCTAssertTrue(now.waitForNonExistence(timeout: 4) && named.exists, app.debugDescription)
        named.swipeLeft()
        button("project-remove").tap()
        XCTAssertTrue(now.waitForExistence(timeout: 4), app.debugDescription)
        now.tap()
        XCTAssertTrue(named.waitForNonExistence(timeout: 10), app.debugDescription)
        // The fixture's own has its Terminals open: they close with it, or
        // first where its computer is an older one.
        app.buttons["project-Projects"].firstMatch.swipeLeft()
        button("project-remove").tap()
        XCTAssertTrue(said("Remove “Projects” from Moonship?").waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(said(" tab").exists, app.debugDescription)
        capture("A project in use", fold: false)
        cancelQuestion("project-remove-cancel")
        XCTAssertTrue(app.buttons["project-Projects"].firstMatch.exists, app.debugDescription)
    }

    /// A pull request opens from More's list of them, over it or beside, and
    /// the way back leads to that list.
    func testAPullRequestOpensFromMoreAndComesBack() throws {
        try needs(gitHub)
        try start(list: true)
        openMore("more-pulls")
        let row = app.buttons["pull-row-128"].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 20), app.debugDescription)
        capture("Pull requests", fold: false)
        row.tap()
        XCTAssertTrue(element("pull-page").waitForExistence(timeout: 15), app.debugDescription)
        capture("A pull request from More", fold: false)
        // Its own pages stand over it here, not over a session.
        let files = element("pull-files")
        for _ in 0..<6 where !files.exists || !files.isHittable { presentedContent().swipeUp(velocity: .slow) }
        files.tap()
        let file = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pull-file-'")).firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        file.tap()
        XCTAssertTrue(element("pull-viewed").waitForExistence(timeout: 10), app.debugDescription)
        back()
        back()
        XCTAssertTrue(element("pull-page").waitForExistence(timeout: 5), app.debugDescription)
        back()
        XCTAssertTrue(row.waitForExistence(timeout: 5) && row.isHittable, app.debugDescription)
        XCTAssertTrue(place("more").isSelected, app.debugDescription)
    }

    /// The colours of the Terminal: one of the four, seen at once.
    func testColoursAreChosenOnTheirPage() throws {
        try start(list: true)
        openMore("list-settings")
        visibleButton("settings-colors").tap()
        XCTAssertTrue(element("colors-page").waitForExistence(timeout: 5), app.debugDescription)
        for name in ["Light", "Dark", "OLED"] {
            let choice = app.buttons[name].firstMatch
            for _ in 0..<3 where !choice.exists || !choice.isHittable { presentedContent().swipeUp() }
            choice.tap()
            XCTAssertTrue(choice.wait(for: \.isSelected, toEqual: true, timeout: 3), name)
            capture("Colours, " + name, fold: false)
        }
        button("BackButton").tap()
        XCTAssertTrue(cardRow("settings-colors", says: "OLED"), app.debugDescription)
    }

    /// Keys leave the bar and come back into it, and the sample over them
    /// shows the row as it is (its value names the keys in order).
    func testTheKeyBarsSampleFollowsItsKeys() throws {
        try start(list: true)
        editKeyBar()
        startKeysAnew()
        func order() -> [String] {
            for _ in 0..<6 where !element("bar-sample").exists { presentedContent().swipeDown() }
            return (element("bar-sample").value as? String ?? "").components(separatedBy: ", ")
        }
        XCTAssertEqual(Array(order().prefix(5)), ["Escape", "Tab", "Shift Tab", "Control", "Control C"])
        keyGroup("functions")
        button("bar-add-key-21").tap()
        button("BackButton").tap()
        XCTAssertEqual(order().last, "F1")
        capture("Key bar, F1 added", fold: false)
        resetKeys()
        XCTAssertFalse(order().contains("F1"))
    }

    /// A key is drawn by its grip to another place, on a Duo also past the
    /// hinge, and stands there when the app comes again.
    func testAKeyIsDrawnToItsPlace() throws {
        try start(list: true)
        editKeyBar()
        startKeysAnew()
        func order() -> [String] {
            for _ in 0..<6 where !element("bar-sample").exists { presentedContent().swipeDown() }
            return (element("bar-sample").value as? String ?? "").components(separatedBy: ", ")
        }
        // Down to the place of another, which goes up for it.
        func draw(_ key: String, to other: String) {
            let (grip, goal) = (app.buttons["Reorder " + key].firstMatch, app.buttons["Reorder " + other].firstMatch)
            for _ in 0..<4 where !grip.isHittable || !goal.isHittable { presentedContent().swipeUp(velocity: .slow) }
            let from = grip.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
            from.press(
                forDuration: 0.4,
                thenDragTo: from.withOffset(CGVector(dx: 0, dy: goal.frame.midY - grip.frame.midY + 8)),
                withVelocity: .slow, thenHoldForDuration: 0.3)
        }
        XCTAssertEqual(Array(order().prefix(3)), ["Escape", "Tab", "Shift Tab"])
        draw("Escape", to: "Tab")
        XCTAssertEqual(Array(order().prefix(3)), ["Tab", "Escape", "Shift Tab"], app.debugDescription)
        // The last at the left goes to the first place at the right.
        let hinged = app.staticTexts["Right of the hinge"].exists
        draw("Control C", to: "Return")
        XCTAssertEqual(Array(order()[4...5]), ["Return", "Control C"], app.debugDescription)
        capture("Key bar, keys drawn" + (hinged ? " past the hinge" : ""), fold: false)
        app.terminate()
        try start(list: true)
        editKeyBar()
        XCTAssertEqual(Array(order().prefix(6)), ["Tab", "Escape", "Shift Tab", "Control", "Return", "Control C"])
        resetKeys()
        XCTAssertEqual(Array(order().prefix(3)), ["Escape", "Tab", "Shift Tab"])
    }

    // MARK: Notifications and Tasks

    /// The "…" of the page in front: where a list has its page beside it, the
    /// page's, which is the one nearer the end, or the list's own.
    private func pageMenu(ofList: Bool = false) -> XCUIElement {
        let more = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["BottomOverflowBarButtonItem", "TopOverflowBarButtonItem"]))
        _ = more.firstMatch.waitForExistence(timeout: 4)
        let along = more.allElementsBoundByIndex.filter(\.isHittable).sorted { $0.frame.midX < $1.frame.midX }
        return (ofList ? along.first : along.last) ?? more.firstMatch
    }

    /// Opens a form with nothing written in it: it keeps its words, also
    /// those of a run before this one, and they are let go first. An empty
    /// field reads as its prompt.
    private func openEmpty(
        _ field: XCUIElement, prompt: String, cancel: String, discard: String, turkish: Bool = false, _ open: () -> Void
    ) {
        open()
        guard let words = field.value as? String, !words.isEmpty, words != prompt else { return }
        button(cancel).tap()
        questionButton(discard, turkish ? "Sil" : "Discard").tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 5), app.debugDescription)
        open()
    }

    /// A row of a place's list: its button, by the beginning of its name and
    /// the words in it.
    private func placeRow(_ kind: String, _ words: String) -> XCUIElement {
        app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH %@ AND label CONTAINS %@", kind, words))
            .firstMatch
    }

    /// Where the list stands beside its page, the row that is open is marked.
    private func marked(_ row: XCUIElement) {
        if row.isHittable { XCTAssertTrue(row.isSelected, "The row that is open is marked.") }
    }

    /// Notifications (MS_TEST_SCENE=list, MS_TEST_CHAT_PLAY=round): who waits for
    /// the person stands before what is over, a touch goes to that very tab,
    /// and what was seen is no longer counted.
    func testTheInboxLeadsToWhoWaitsAndCountsWhatWasNotSeen() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_SCENE"] == "list" else {
            throw XCTSkip("Use MS_TEST_SCENE=list MS_TEST_CHAT_PLAY=round.")
        }
        try start(list: true)
        homeTab("inbox")
        let asks = placeRow("inbox-row-tab-", "Release 0.24 notes")
        let over = placeRow("inbox-row-tab-", "Review of render.rs")
        XCTAssertTrue(asks.waitForExistence(timeout: 20), app.debugDescription)
        XCTAssertTrue(over.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertLessThan(asks.frame.minY, over.frame.minY, "What waits for the person stands first.")
        asks.tap()
        let tab = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS 'Release 0.24 notes'")
        ).firstMatch
        XCTAssertTrue(tab.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(tab.isSelected, "The tab that asks is the one in front.")
        marked(asks)
        homeTab("inbox")
        XCTAssertTrue(asks.waitForExistence(timeout: 10), "It still waits.")
        pageMenu(ofList: true).tap()
        let all = menuButton("Mark All Read")
        if all.isEnabled { all.tap() } else { putAway() }
        let badge = XCTNSPredicateExpectation(
            predicate: NSPredicate(format: "value == nil OR value == ''"), object: place("inbox"))
        XCTAssertEqual(
            XCTWaiter().wait(for: [badge], timeout: 10), .completed, "\(String(describing: place("inbox").value))")
    }

    /// Tasks: a form that is put away keeps its words, Cancel asks before it
    /// lets them go, the task is made once, and Delete names it.
    func testATasksFormKeepsItsWordsAndMakesItOnce() throws {
        try needs([
            "MS_TEST_SCENE": "list", "MS_TEST_CHAT_PLAY": "round", "MS_TEST_TASKS": "1", "MS_TEST_CHAT_AGENT": "1",
        ])
        try start(list: true)
        homeTab("tasks")
        XCTAssertTrue(placeRow("task-", "Nightly tests").waitForExistence(timeout: 20), app.debugDescription)
        let name = app.textFields["task-form-name"].firstMatch
        func write() {
            button("task-new").tap()
            XCTAssertTrue(name.waitForExistence(timeout: 10), app.debugDescription)
        }
        openEmpty(name, prompt: "Name", cancel: "task-form-cancel", discard: "task-form-discard", write)
        name.tap()
        name.typeText("Read the changelog")
        element("task-form-words").tap()
        element("task-form-words").typeText("Say what is new.")
        putAway(above: name, until: name)
        write()
        XCTAssertEqual(name.value as? String, "Read the changelog", "Its words are back.")
        button("task-form-cancel").tap()
        questionButton("task-form-discard", "Discard").tap()
        XCTAssertTrue(name.waitForNonExistence(timeout: 5), app.debugDescription)
        write()
        XCTAssertNotEqual(name.value as? String, "Read the changelog", "What was let go does not come back.")
        name.tap()
        name.typeText("Read the changelog")
        element("task-form-words").tap()
        element("task-form-words").typeText("Say what is new.")
        button("task-form-save").tap()
        XCTAssertTrue(name.waitForNonExistence(timeout: 15), app.debugDescription)
        let made = placeRow("task-", "Read the changelog")
        XCTAssertTrue(made.waitForExistence(timeout: 10), app.debugDescription)
        made.tap()
        XCTAssertTrue(element("task-page").waitForExistence(timeout: 10), app.debugDescription)
        marked(made)
        pageMenu().tap()
        menuButton("Delete…").tap()
        XCTAssertTrue(said("Delete “Read the changelog”?").waitForExistence(timeout: 5), app.debugDescription)
        questionButton("task-delete", "Delete").tap()
        XCTAssertTrue(made.waitForNonExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(placeRow("task-", "Nightly tests").waitForExistence(timeout: 10), app.debugDescription)
    }

    /// Scheduled Tasks (2b): every task of the computer with its next run
    /// and last result; a task's page with its schedule, its limits and its
    /// history, a run its plan stopped among them.
    private func taskPictures(_ said: String) {
        backToList()
        let tasks = place("tasks")
        guard tasks.waitForExistence(timeout: 6) else { return XCTFail(app.debugDescription) }
        tasks.tap()
        let nightly = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'task-' AND label CONTAINS 'Nightly tests'")
        ).firstMatch
        guard nightly.waitForExistence(timeout: 20) else { return XCTFail(app.debugDescription) }
        sleep(2)
        capture("Scheduled tasks" + said, fold: false)
        nightly.tap()
        let page = element("task-page")
        XCTAssertTrue(page.waitForExistence(timeout: 10), app.debugDescription)
        // Its history and what it runs with come in after the page.
        sleep(4)
        capture("A task" + said, fold: false)
        for _ in 0..<2 { page.swipeUp() }
        sleep(1)
        capture("A task's history" + said, fold: false)
        homeTab("agents")
    }

    /// The task form (0.30): a new task with the keyboard up on its words,
    /// then further down When with the next runs its computer gives, Where,
    /// what the agent may do and its limits; a task opened with Edit; and a
    /// chat's message repeated as a task.
    private func formPictures(_ said: String) {
        let turkish = !said.isEmpty
        backToList()
        let tasks = place("tasks")
        guard tasks.waitForExistence(timeout: 6) else { return XCTFail(app.debugDescription) }
        tasks.tap()
        let new = app.buttons["task-new"].firstMatch
        guard new.waitForExistence(timeout: 20) else { return XCTFail(app.debugDescription) }
        let form = element("task-form")
        let name = element("task-form-name")
        openEmpty(
            name, prompt: turkish ? "Ad" : "Name", cancel: "task-form-cancel", discard: "task-form-discard",
            turkish: turkish
        ) {
            new.tap()
            _ = form.waitForExistence(timeout: 10)
        }
        guard form.exists else { return XCTFail(app.debugDescription) }
        if name.waitForExistence(timeout: 5) {
            name.tap()
            name.typeText(turkish ? "Gece incelemesi" : "Nightly review")
        }
        let words = element("task-form-words")
        if words.waitForExistence(timeout: 5) {
            words.tap()
            words.typeText(
                turkish
                    ? "Bugün değişenleri oku, yarın bakılacakları yaz."
                    : "Read what changed today and write down what to look at tomorrow.")
        }
        sleep(2)
        capture("A new task, the keyboard up" + said, fold: false)
        // The keyboard away: a tap on the sheet's title.
        let heading = app.navigationBars.staticTexts.firstMatch
        if heading.exists { heading.tap() }
        _ = app.keyboards.firstMatch.waitForNonExistence(timeout: 3)
        for (shown, title) in [
            ("task-form-kind", "when it runs"), ("task-form-where", "where it runs"),
            ("task-form-may", "what the agent may do"), ("task-form-catch-up", "its limits"),
        ] {
            let row = element(shown)
            for _ in 0..<5 where !(row.exists && row.isHittable && row.frame.maxY < form.frame.maxY - 80) {
                form.swipeUp(velocity: .slow)
            }
            sleep(1)
            capture("A new task, " + title + said, fold: false)
        }
        button("task-form-cancel").tap()
        questionButton("task-form-discard", turkish ? "Sil" : "Discard").tap()
        let nightly = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'task-' AND label CONTAINS 'Nightly tests'")
        ).firstMatch
        if nightly.waitForExistence(timeout: 10) {
            nightly.tap()
            XCTAssertTrue(element("task-page").waitForExistence(timeout: 10), app.debugDescription)
            pageMenu().tap()
            menuButton(turkish ? "Düzenle…" : "Edit…").tap()
            XCTAssertTrue(form.waitForExistence(timeout: 10), app.debugDescription)
            sleep(3)
            capture("Editing a task" + said, fold: false)
            button("task-form-cancel").tap()
        }
        homeTab("agents")
        // Repeat This… of a message the person wrote, where a chat has one.
        openPlayed("Waiting")
        keyboardDown()
        let message = self.said("Now make the cover screen")
        guard message.waitForExistence(timeout: 15) else { return }
        message.press(forDuration: 1.2)
        let again = app.buttons.matching(
            NSPredicate(format: "label == %@ OR label == %@", "Repeat This…", "Bunu Tekrarla…")
        ).firstMatch
        guard again.waitForExistence(timeout: 5) else {
            capture("A message's menu" + said, fold: false)
            return putAway()
        }
        capture("A message's menu" + said, fold: false)
        again.tap()
        if form.waitForExistence(timeout: 10) {
            sleep(3)
            capture("A message repeated as a task" + said, fold: false)
            button("task-form-cancel").tap()
            questionButton("task-form-discard", turkish ? "Sil" : "Discard").tap()
        }
        homeTab("agents")
    }

    /// The terminal with the keyboard up: its keys with the direction key in
    /// sight, the arrows in their place, and what the "+" beside them adds.
    private func keyPictures() {
        backToList()
        openPlayed("sh", chat: false)
        sleep(2)
        let grid = app.descendants(matching: .any).matching(NSPredicate(format: "identifier BEGINSWITH 'terminal-'")).firstMatch
        let show = app.buttons["keyboard"].firstMatch
        if !app.keyboards.firstMatch.exists, show.waitForExistence(timeout: 6) { show.tap() }
        if !app.keyboards.firstMatch.waitForExistence(timeout: 6), grid.exists { grid.tap() }
        _ = app.keyboards.firstMatch.waitForExistence(timeout: 6)
        sleep(2)
        let window = app.windows.firstMatch.frame
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        print("MEASURE direction key \(pad.exists && pad.isHittable && window.contains(pad.frame) ? "in sight" : "not in sight"), keyboard \(app.keyboards.firstMatch.exists ? "up" : "down")")
        XCTAssertTrue(pad.exists && pad.isHittable, app.debugDescription)
        capture("A terminal, the keyboard up", fold: false)
        pad.tap()
        sleep(1)
        capture("The arrows in the keys' place", fold: false)
        pad.tap()
        let add = app.buttons["key-bar-add"].firstMatch
        if add.waitForExistence(timeout: 4) {
            add.tap()
            sleep(1)
            capture("What the keys' Add offers", fold: false)
            app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.12)).tap()
            sleep(1)
        }
    }

    /// The pull request of shop's branch: its page, the reviewer's thread with
    /// a reply, the other steps, its files and a comment under a line.
    private func pullRequestPictures() {
        backToList()
        openPlayed("Draw less", chat: false)
        guard openPullRequest() else { return XCTFail(app.debugDescription) }
        sleep(3)
        capture("The pull request", fold: false)
        let thread = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pull-thread-'")).firstMatch
        if thread.waitForExistence(timeout: 5) {
            thread.tap()
            let reply = element("pull-reply-field")
            if reply.waitForExistence(timeout: 5) {
                reply.tap()
                reply.typeText("One pass now; see the next commit.")
                sleep(1)
                capture("The pull request, a thread and its reply", fold: false)
            }
            back()
        }
        pageMenu().tap()
        sleep(1)
        capture("The pull request, its other steps", fold: false)
        dismissMenu()
        let files = element("pull-files")
        if files.waitForExistence(timeout: 5) {
            files.tap()
            sleep(2)
            capture("The pull request, its files", fold: false)
            let file = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'pull-file-'")).firstMatch
            if file.waitForExistence(timeout: 5) {
                file.tap()
                let line = app.descendants(matching: .any).matching(
                    NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS 'two'")).firstMatch
                if line.waitForExistence(timeout: 10) {
                    line.tap()
                    let field = element("pull-line-field")
                    if field.waitForExistence(timeout: 5) { field.typeText("Name this check, it reads twice") }
                    sleep(1)
                    capture("The pull request, a comment under a line", fold: false)
                }
            }
        }
        leavePages()
    }

    /// Changes' other steps, an amend and the branches.
    private func gitPictures() {
        backToList()
        openPlayed("Draw less", chat: false)
        guard openChanges() else { return XCTFail(app.debugDescription) }
        sleep(3)
        capture("Changes, Staged and Changes", fold: false)
        pageMenu().tap()
        sleep(1)
        capture("Changes, its steps", fold: false)
        let amend = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Amend Last Commit'")).firstMatch
        if amend.waitForExistence(timeout: 4) {
            amend.tap()
            sleep(3)
            capture("Amend Last Commit", fold: false)
        } else {
            dismissMenu()
        }
        leavePages()
        guard openChanges() else { return XCTFail(app.debugDescription) }
        let switching = element("changes-switch")
        if switching.waitForExistence(timeout: 5) {
            switching.tap()
            sleep(3)
            capture("Switch Branch", fold: false)
        }
        leavePages()
    }

    /// An iPad on its side (0.31): the third column, Changes and then the
    /// pull request.
    private func iPadPictures() {
        // Turned in a test the app keeps its upright layout and the picture
        // comes out sideways: the large iPad upright has room for the column.
        sleep(2)
        capture("iPad, the list", fold: false)
        openPlayed("Draw less", chat: false)
        // The computer reached and the workspace's bar in place first.
        _ = app.buttons["workspace-new-tab"].firstMatch.waitForExistence(timeout: 40)
        sleep(3)
        let segment = app.buttons["panel-changes"].firstMatch
        if !segment.exists { openChanges() } else { segment.tap() }
        sleep(4)
        print("MEASURE iPad column \(app.buttons["panel-changes"].firstMatch.exists ? "shown" : "not shown")")
        capture("iPad, Changes in the third column", fold: false)
        let pull = app.buttons["panel-pull"].firstMatch
        if pull.waitForExistence(timeout: 6) {
            pull.tap()
        } else {
            sessionMenu().tap()
            let item = app.cells.buttons["Pull Request"].firstMatch
            if item.waitForExistence(timeout: 4) { item.tap() } else { putAway() }
        }
        sleep(4)
        capture("iPad, the pull request in the third column", fold: false)
        openPlayed("Waiting")
        sleep(3)
        capture("iPad, a chat at work", fold: false)
    }

    /// One of the window's four places (0.32), back from what was pushed
    /// over it first: a narrow screen hides the places under the work.
    private func homeTab(_ name: String) {
        let tab = place(name)
        for _ in 0..<3 where !(tab.exists && tab.isHittable) {
            let back = app.buttons["BackButton"].firstMatch
            if back.exists && back.isHittable { back.tap() } else { putAway() }
            sleep(1)
        }
        if tab.waitForExistence(timeout: 4) { tab.tap() }
    }

    /// A place's button, which the system draws in the tab bar or in a Duo's
    /// side column. iOS 27 gives it no identifier set on its Tab: it is
    /// found by its word, in either language, and its symbol.
    private func place(_ name: String) -> XCUIElement {
        let places: [String: ([String], String)] = [
            "agents": (["Agents", "Ajanlar"], "sparkle"), "inbox": (["Notifications", "Bildirimler"], "bell"),
            "tasks": (["Tasks", "Görevler"], "clock"),
            "more": (["More", "Diğer"], "square.grid.2x2"),
        ]
        let (words, symbol) = places[name] ?? ([name], name)
        return app.buttons.matching(NSPredicate(format: "label IN %@", words))
            .containing(NSPredicate(format: "identifier BEGINSWITH %@", symbol)).firstMatch
    }

    /// 0.31's drawing, screen by screen: the tabs, a chat in words, the
    /// tabs' sheet, a plan's card, a terminal's key bar, Changes and the
    /// third column on a wide screen.
    private func wave2Pictures(_ said: String) {
        backToList()
        sleep(1)
        capture("Tabs, the list" + said, fold: false)
        for (tab, name) in [("more", "More"), ("inbox", "Notifications"), ("tasks", "Tasks")] {
            let button = place(tab)
            if button.waitForExistence(timeout: 5) {
                button.tap()
                sleep(3)
                capture("Tab, " + name + said, fold: false)
            }
        }
        homeTab("agents")
        sleep(1)
        // A chat at work, said in words, and its tabs' sheet.
        openPlayed("Waiting")
        keyboardDown()
        _ = self.said("Now make the cover screen").waitForExistence(timeout: 15)
        sleep(2)
        capture("A chat at work" + said, fold: false)
        let field = element("chat-field")
        if field.waitForExistence(timeout: 5) {
            field.tap()
            field.typeText(said.isEmpty ? "Check the Android cover too" : "Android kapağına da bak")
            sleep(1)
            capture("A chat, written in while it works" + said, fold: false)
            keyboardDown()
        }
        // The session's "…": the workspace's places and the chat's own (0.33).
        sessionMenu().tap()
        sleep(2)
        capture("The tabs and the workspace's places" + said, fold: false)
        putAway()
        // The column beside the chat where the screen is wide.
        if openChanges() {
            sleep(3)
            capture("Changes" + said, fold: false)
            leavePages()
        }
        // A plan that ran out: a card, not a failure.
        backToList()
        openPlayed("Plan ran out")
        keyboardDown()
        sleep(3)
        capture("A plan that ran out" + said, fold: false)
        // A terminal with the keyboard up and its bar.
        backToList()
        openPlayed("sh", chat: false)
        sleep(2)
        let show = app.buttons["keyboard"].firstMatch
        if !app.keyboards.firstMatch.exists, show.waitForExistence(timeout: 6) { show.tap() }
        _ = app.keyboards.firstMatch.waitForExistence(timeout: 6)
        sleep(2)
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        print("MEASURE direction key \(pad.exists && pad.isHittable ? "in sight" : "not in sight")")
        capture("A terminal, the keyboard up" + said, fold: false)
        let add = app.buttons["key-bar-add"].firstMatch
        if add.waitForExistence(timeout: 4) {
            add.tap()
            sleep(1)
            capture("What the keys' Add offers" + said, fold: false)
            app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.15)).tap()
        }
    }

    /// The pull request of shop's branch from its Changes: a check that
    /// failed and a reviewer's question.
    private func pullPictures(_ said: String) {
        backToList()
        openPlayed("Draw less", chat: false)
        guard openChanges() else { return XCTFail(app.debugDescription) }
        let line = app.buttons["changes-pull-request"].firstMatch
        guard line.waitForExistence(timeout: 20) else { return XCTFail(app.debugDescription) }
        sleep(2)
        capture("Changes, a pull request" + said, fold: false)
        line.tap()
        let page = element("pull-page")
        XCTAssertTrue(page.waitForExistence(timeout: 15), app.debugDescription)
        sleep(4)
        capture("The pull request page" + said, fold: false)
        for _ in 0..<2 { page.swipeUp() }
        sleep(1)
        capture("The pull request page, further" + said, fold: false)
        leavePages()
    }

    /// A turn a message sent into it cut short (2b): its fold says so.
    private func cutPictures() {
        openPlayed("Cover notes")
        keyboardDown()
        toEnd()
        XCTAssertTrue(said("Cut short").waitForExistence(timeout: 15), app.debugDescription)
        sleep(1)
        capture("A turn cut short by a message", fold: false)
    }

    /// A message that waits to be written, with why.
    private func behindPictures(_ said: String) {
        openPlayed("Waits to be written")
        keyboardDown()
        toEnd()
        XCTAssertTrue(element("chat-message-waits").waitForExistence(timeout: 15), app.debugDescription)
        sleep(1)
        capture("A message that waits to be written" + said, fold: false)
    }

    /// Changes of a repository with no remote and nothing to commit (2b),
    /// atlas's: Commit is off and says why. Its pill shows only where there
    /// is something, so on the inner screen there may be none.
    private func remotelessPictures() {
        backToList()
        openPlayed("Limits for four routes", chat: false)
        guard openChanges() else { return }
        if element("next-step-off").waitForExistence(timeout: 10) {
            sleep(1)
            capture("Changes, no remote", fold: false)
        }
        leavePages()
    }

    /// The "…" of the page in front: the system's own menu, at the bar's end
    /// or in a Duo cover's side controls.
    private func pageMenu() -> XCUIElement {
        let more = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["BottomOverflowBarButtonItem", "TopOverflowBarButtonItem"]))
        _ = more.firstMatch.waitForExistence(timeout: 4)
        return more.allElementsBoundByIndex.last(where: \.isHittable) ?? more.firstMatch
    }

    /// Puts an open menu away with a tap beside it.
    private func dismissMenu() {
        let beside = app.otherElements["PopoverDismissRegion"].firstMatch
        if beside.exists {
            beside.tap()
        } else {
            // The menu of a "…" names nothing beside it: it opens at the top and at the right. The point is
            // the window's, not the app's: an open Duo's taps at the app's points reach the dark cover.
            app.windows.firstMatch.coordinate(withNormalizedOffset: CGVector(dx: 0.15, dy: 0.33)).tap()
        }
        sleep(1)
    }

    /// Back, one page: in the bar or in a Duo cover's side controls.
    private func back() {
        let back = app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable }
        guard let back else { return XCTFail(app.debugDescription) }
        back.tap()
        sleep(1)
    }

    /// Leaves the pages pushed over a session, until it is in front again.
    private func leavePages() {
        // A page puts the session's own controls away.
        let newTab = app.buttons["workspace-new-tab"].firstMatch
        for _ in 0..<5 where !(newTab.exists && newTab.isHittable) { back() }
        XCTAssertTrue(newTab.exists && newTab.isHittable, app.debugDescription)
    }

    /// The pull request's page, from Changes of the workspace in front.
    @discardableResult private func openPullRequest() -> Bool {
        guard openChanges() else { return false }
        let line = app.buttons["changes-pull-request"].firstMatch
        guard line.waitForExistence(timeout: 20) else { return false }
        line.tap()
        return element("pull-page").waitForExistence(timeout: 15)
    }

    /// Changes of the workspace in front, from the session's "…" (0.33).
    @discardableResult private func openChanges() -> Bool {
        _ = app.buttons["workspace-new-tab"].firstMatch.waitForExistence(timeout: 10)
        let more = sessionMenu()
        guard more.exists else { return false }
        more.tap()
        menuButton("Changes").tap()
        return true
    }

    /// A plain Terminal with the keyboard up: the row over the keyboard
    /// keeps the direction key in sight beside its keys, which scroll where
    /// they are more than the width holds.
    private func terminalPictures() {
        // orbit's shell, by its tab: a plain Terminal. (On the cover a tap
        // on the projects' pop-over beside it, at its middle, had chosen
        // notes in New Workspace and left the sheet over the list.)
        backToList()
        openPlayed("sh", chat: false)
        let keyboard = app.buttons["keyboard"].firstMatch
        XCTAssertTrue(keyboard.waitForExistence(timeout: 10), app.debugDescription)
        sleep(2)
        capture("A Terminal", fold: false)
        if !app.keyboards.firstMatch.exists { keyboard.tap() }
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 6), app.debugDescription)
        sleep(2)
        let window = app.windows.firstMatch.frame
        let keys = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'strip-'")).allElementsBoundByIndex
        let hidden = keys.filter { !$0.isHittable || !window.contains($0.frame) }.map(\.identifier)
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        print(
            "MEASURE terminal keys: \(keys.count) keys, \(hidden.count) out of sight \(hidden); direction key \(pad.exists && pad.isHittable ? "in sight" : "not in sight"); keyboard \(Int(app.keyboards.firstMatch.frame.height)) pt; window \(Int(window.width))x\(Int(window.height))"
        )
        // The band of keys scrolls where they are more than fit; the
        // direction key stands beside it, always in sight.
        XCTAssertTrue(keys.contains { $0.isHittable && window.contains($0.frame) }, app.debugDescription)
        XCTAssertTrue(pad.exists && pad.isHittable && window.contains(pad.frame), app.debugDescription)
        capture("A Terminal, keyboard", fold: false)
    }

    private func listPictures() {
        capture("List", fold: false)
        let filter = app.buttons["list-filter"].firstMatch
        if filter.waitForExistence(timeout: 4) {
            filter.tap()
            sleep(1)
            capture("List, filters", fold: false)
            let needs = app.buttons["Needs You"].firstMatch
            if needs.waitForExistence(timeout: 3) {
                needs.tap()
                sleep(2)
                capture("List, needs you", fold: false)
                app.buttons["list-filter"].firstMatch.tap()
                if app.buttons["All"].firstMatch.waitForExistence(timeout: 3) { app.buttons["All"].firstMatch.tap() }
                sleep(1)
            } else {
                putAway()
            }
        }
        // Done from the row's menu, with Undo at the foot.
        let task = app.buttons[skip].firstMatch
        if task.waitForExistence(timeout: 5) {
            task.press(forDuration: 1.2)
            sleep(1)
            capture("List, a row's menu", fold: false)
            let done = app.buttons["row-done"].firstMatch
            if done.waitForExistence(timeout: 3) {
                done.tap()
                _ = element("list-said").waitForExistence(timeout: 6)
                capture("List, done with Undo", fold: false)
            } else {
                putAway()
            }
        }
        // Snoozed by a swipe.
        backToList()
        let flaky = app.buttons[self.flaky].firstMatch
        if flaky.waitForExistence(timeout: 5) {
            flaky.swipeLeft()
            sleep(1)
            let snooze = app.buttons["swipe-snooze"].firstMatch
            if snooze.waitForExistence(timeout: 3) {
                capture("List, a row swiped", fold: false)
                snooze.tap()
                let hour = app.buttons["In 1 Hour"].firstMatch
                if hour.waitForExistence(timeout: 3) { hour.tap() }
                sleep(3)
                capture("List, done and snoozed at the foot", fold: false)
            }
            backToList()
            // Swiped the other way: Done.
            let review = app.buttons.matching(
                NSPredicate(format: "identifier BEGINSWITH 'agent-row-' AND label CONTAINS 'Review of render'")
            ).firstMatch
            if review.exists {
                review.swipeRight()
                sleep(1)
                if app.buttons["swipe-done"].firstMatch.exists { capture("List, a row swiped to Done", fold: false) }
                // An open row closes with a tap.
                review.tap()
                sleep(1)
            }
        }
        backToList()
        // One that asks is only snoozed: the computer says so.
        let asking = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'agent-row-' AND label CONTAINS 'Release 0.24'")
        ).firstMatch
        if asking.waitForExistence(timeout: 4) {
            asking.press(forDuration: 1.2)
            let done = app.buttons["row-done"].firstMatch
            if done.waitForExistence(timeout: 3) {
                done.tap()
                _ = said("It asks you").waitForExistence(timeout: 6)
                capture("List, one that asks", fold: false)
            } else {
                putAway()
            }
        }
        backToList()
        // A conversation its plan stopped, in its row.
        let stopped = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'agent-row-' AND label CONTAINS 'Plan ran out'")
        ).firstMatch
        if stopped.waitForExistence(timeout: 4) {
            for _ in 0..<4 where !stopped.isHittable { app.swipeUp() }
            sleep(1)
            capture("List, a plan's stop", fold: false)
            for _ in 0..<4 { app.swipeDown() }
        }
        homeTab("inbox")
        sleep(2)
        capture("Notifications", fold: false)
        homeTab("agents")
    }

    /// The workspace's menu open with the item `id` in it: a menu that did
    /// not open at the first tap is asked once more. Nil where it is not
    /// offered; the menu is put away then.
    /// A chat scrolled up by a step before is taken to its end.
    private func toEnd() {
        let end = app.buttons["chat-to-end"].firstMatch
        if end.exists && end.isHittable {
            end.tap()
            sleep(1)
        }
    }

    /// A menu's item is found by its words too: iOS 27 does not always give
    /// a menu's button its identifier.
    private func menuItem(_ id: String, _ words: String) -> XCUIElement? {
        for _ in 0..<2 {
            sleep(1)
            let more = sessionMenu()
            guard more.exists else { return nil }
            more.tap()
            let item = app.buttons.matching(NSPredicate(format: "identifier == %@ OR label BEGINSWITH %@", id, words))
                .firstMatch
            if item.waitForExistence(timeout: 4) { return item }
            print("MENU without \(id)")
            // Only a menu is put away: a drag would scroll the chat.
            let beside = app.otherElements["PopoverDismissRegion"].firstMatch
            if beside.exists { beside.tap() }
        }
        return nil
    }

    /// Writes in the chat's field once nothing stands over it; nothing is
    /// typed where the field takes no keyboard.
    @discardableResult private func typeInChat(_ words: String) -> Bool {
        let field = element("chat-field")
        for _ in 0..<3 where !field.isHittable { putAway() }
        // A keyboard left up by a sheet that went is not the field's.
        func focused() -> Bool { (field.value(forKey: "hasKeyboardFocus") as? Bool) == true }
        for _ in 0..<3 where !focused() {
            // A keyboard of something else goes first, then the field is asked.
            keyboardDown()
            field.tap()
            let deadline = Date().addingTimeInterval(3)
            while !focused() && Date() < deadline { usleep(200_000) }
        }
        guard focused() else {
            print("TYPE not focused for \(words): keyboard \(app.keyboards.firstMatch.exists)")
            return false
        }
        field.typeText(words)
        return true
    }

    /// Back to the list, from wherever a step left the app.
    private func backToList() {
        // The list stays alive under a pushed workspace: in sight, not merely there.
        let list = app.buttons["new-workspace"].firstMatch
        if list.exists && list.isHittable { return }
        putAway()
        if !app.buttons["new-workspace"].firstMatch.isHittable { showList() }
    }

    private func chatPictures() {
        // About and the panels are pages pushed over the chat: Back, in the
        // bar or in a Duo cover's side controls, goes back to the chat.
        func back() {
            for _ in 0..<3 where !element("chat-field").exists {
                let back = app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable }
                if let back { back.tap() } else { putAway() }
                sleep(1)
            }
            // Until the page has gone the field takes no touch.
            let open = XCTNSPredicateExpectation(
                predicate: NSPredicate(format: "hittable == true"), object: element("chat-field"))
            _ = XCTWaiter().wait(for: [open], timeout: 3)
        }
        openPlayed("Waiting")
        let field = element("chat-field")
        _ = said("Now make the cover screen").waitForExistence(timeout: 15)
        keyboardDown()
        sleep(3)
        capture("Chat at work", fold: false)
        measureChat("keyboard down, at work")
        // Over the field stands what runs by itself, which a press opens.
        let works = element("chat-by-itself")
        if works.waitForExistence(timeout: 4) {
            works.tap()
            sleep(2)
            capture("Working now", fold: false)
            putAway()
            sleep(1)
        }
        sessionMenu().tap()
        sleep(1)
        capture("The chat's menu", fold: false)
        let shows = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Chats Show'")).firstMatch
        if shows.waitForExistence(timeout: 3) {
            shows.tap()
            sleep(1)
            capture("Chats show", fold: false)
            let everything = app.buttons["chat-shows-everything"].firstMatch
            if everything.waitForExistence(timeout: 3) {
                everything.tap()
                sleep(2)
                capture("Chat, everything", fold: false)
                sessionMenu().tap()
                if shows.waitForExistence(timeout: 3) {
                    shows.tap()
                    if app.buttons["chat-shows-hide"].firstMatch.waitForExistence(timeout: 3) {
                        app.buttons["chat-shows-hide"].firstMatch.tap()
                        _ = app.buttons["chat-shows-hide"].firstMatch.waitForNonExistence(timeout: 3)
                    }
                }
            }
        } else {
            putAway()
        }
        if let about = menuItem("chat-menu-about", "About") {
            about.tap()
            sleep(2)
            capture("About this conversation", fold: false)
            back()
        }
        // Going on with another agent, from the turn that finished.
        if let other = menuItem("chat-menu-continue", "Continue with Another Agent") {
            other.tap()
            sleep(2)
            capture("Continue with another agent", fold: false)
            putAway()
        }
        // The slash list with the keyboard up, and its panels.
        for (typed, panel, name) in [("/", "", "Slash list, keyboard"), ("/context", "context", "Context"),
                                     ("/mcp", "mcp", "MCP servers"), ("/status", "status", "Status")] {
            guard typeInChat(typed) else { continue }
            sleep(1)
            if panel.isEmpty {
                capture(name, fold: false)
                field.typeText(XCUIKeyboardKey.delete.rawValue)
                continue
            }
            button("chat-send").tap()
            // The MCP servers are a row of About's, one page further.
            let row = element("chat-about-" + panel)
            if panel == "mcp" && row.waitForExistence(timeout: 8) { row.tap() }
            if element("chat-panel-" + panel).waitForExistence(timeout: 8) {
                sleep(2)
                capture(name, fold: false)
            }
            back()
        }
        // One waiting, with the keyboard up: the lines still in sight.
        queue("Check the cover screen too")
        // It waits at the conversation's end.
        toEnd()
        if element("chat-queue-card-0").waitForExistence(timeout: 10) {
            toEnd()
            sleep(1)
            capture("Chat, keyboard, one waiting", fold: false)
            measureChat("keyboard up, one waiting")
        }
        // Twelve words in the field: it grows, who answers beside it.
        typeInChat("Measure the chat lines on the cover with the keyboard up today")
        sleep(1)
        capture("The field, twelve words", fold: false)
        field.typeText(String(repeating: XCUIKeyboardKey.delete.rawValue, count: 64))
        keyboardDown()
        sleep(1)
        capture("Chat, the waiting card", fold: false)
        measureChat("keyboard down, one waiting")
        // What it may do, beside who answers: the four and Plan First; Full Access asks once.
        let who = element("chat-mode")
        if who.exists && who.isHittable {
            who.tap()
            let may = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'What It May Do'")).firstMatch
            if may.waitForExistence(timeout: 3) {
                capture("Who answers, its menu", fold: false)
                may.tap()
            }
        }
        sleep(1)
        capture("What it may do", fold: false)
        let full = app.buttons["chat-access-full"].firstMatch
        if full.waitForExistence(timeout: 3) {
            full.tap()
            sleep(1)
            capture("Full Access asks", fold: false)
            let cancel = app.buttons["Cancel"].firstMatch
            if cancel.exists { cancel.tap() }
            sleep(1)
        }
        if element("chat-access-plan").exists || full.exists { putAway() }
        // Sent now, stopped, gone back to, and brought back.
        let now = app.buttons["chat-queue-now-0"].firstMatch
        if now.waitForExistence(timeout: 4) {
            now.tap()
            sleep(2)
        }
        if let stop = app.buttons.matching(identifier: "chat-stop").allElementsBoundByIndex.first(where: { $0.isHittable }) {
            stop.tap()
            _ = said("Stopped after").waitForExistence(timeout: 10)
            sleep(1)
            capture("Chat, stopped", fold: false)
        }
        // A message that begins a turn, to go back to.
        if typeInChat("Measure the inner screen too") { button("chat-send").tap() }
        _ = said("You said, Measure the inner screen too").waitForExistence(timeout: 10)
        keyboardDown()
        toEnd()
        let edit = app.buttons["chat-edit-from-here"].firstMatch
        if edit.waitForExistence(timeout: 15) {
            edit.tap()
            sleep(1)
            capture("Edit from here?", fold: false)
            let keep = app.buttons["Keep the Files"].firstMatch
            if keep.waitForExistence(timeout: 3) {
                keep.tap()
                sleep(2)
                keyboardDown()
                capture("Gone back, with Undo", fold: false)
                let undo = app.buttons["note-action-undo"].firstMatch
                if undo.waitForExistence(timeout: 5) { undo.tap() }
                sleep(1)
                keyboardDown()
            }
        }
        showList()
        openPlayed("Plan ran out")
        keyboardDown()
        sleep(2)
        capture("A plan that ran out", fold: false)
        // Set to go on at the reset, then not.
        let at = app.buttons["chat-going-at"].firstMatch
        if at.exists && at.isHittable {
            at.tap()
            if app.buttons["chat-going-off"].firstMatch.waitForExistence(timeout: 5) {
                sleep(1)
                capture("A plan that ran out, set to go on", fold: false)
                app.buttons["chat-going-off"].firstMatch.tap()
                sleep(1)
            }
        }
        if field.exists {
            field.tap()
            sleep(1)
            capture("A plan that ran out, keyboard", fold: false)
            keyboardDown()
        }
        // A message that waits to be written, with why.
        showList()
        openPlayed("Waits to be written")
        keyboardDown()
        toEnd()
        if element("chat-message-waits").waitForExistence(timeout: 10) {
            sleep(1)
            capture("A message that waits to be written", fold: false)
        } else {
            XCTFail(app.debugDescription)
        }
    }

    private func workPictures() {
        showList()
        let orbit = app.buttons["workspace-row-orbit"].firstMatch
        if orbit.waitForExistence(timeout: 5) { openFolder("orbit") }
        _ = element("workspace-tabs").waitForExistence(timeout: 10)
        sleep(2)
        if let actions = menuItem("workspace-actions", "Actions") {
            actions.tap()
            sleep(1)
            capture("A project's actions", fold: false)
            let seed = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Seed'")).firstMatch
            if seed.waitForExistence(timeout: 3) {
                seed.tap()
                sleep(1)
                capture("An action that asks first", fold: false)
                let cancel = app.buttons["Cancel"].firstMatch
                if cancel.exists { cancel.tap() }
            } else {
                putAway()
            }
            if let again = menuItem("workspace-actions", "Actions") {
                again.tap()
                let tests = app.buttons.matching(NSPredicate(format: "label BEGINSWITH 'Tests'")).firstMatch
                if tests.waitForExistence(timeout: 3) {
                    tests.tap()
                    sleep(4)
                    capture("An action run", fold: false)
                } else {
                    putAway()
                }
            }
        }
        // Changes from the "…", on the cover and the inner screen alike.
        if openChanges() {
            sleep(3)
            capture("Changes", fold: false)
            leavePages()
        }
        showList()
        newWork()
        // The page gives its field the keyboard.
        XCTAssertTrue(app.keyboards.firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        sleep(2)
        capture("New work, keyboard", fold: false)
        print("MEASURE new work: \(app.buttons.matching(identifier: "new-workspace-resume").count) conversations")
        // The projects to start in stand in a sheet of their own, each with its tile.
        let name = button("new-workspace-name")
        if name.exists && name.isHittable {
            name.tap()
            sleep(2)
            capture("New work, the projects", fold: false)
        }
    }
}

/// A picture of the screen that is read point by point.
private struct Sight {
    private let wide, high: Int
    private var bytes: [UInt8]

    init(_ picture: UIImage, _ size: CGSize) throws {
        (wide, high) = (Int(size.width), Int(size.height))
        bytes = [UInt8](repeating: 0, count: wide * high * 4)
        let whole = CGRect(x: 0, y: 0, width: wide, height: high)
        let format = UIGraphicsImageRendererFormat()
        format.scale = 1
        // Upright, however the screen was held.
        let upright = UIGraphicsImageRenderer(size: whole.size, format: format).image { _ in picture.draw(in: whole) }
        let image = try XCTUnwrap(upright.cgImage)
        try bytes.withUnsafeMutableBytes { memory in
            let bitmap = try XCTUnwrap(
                CGContext(
                    data: memory.baseAddress, width: wide, height: high, bitsPerComponent: 8, bytesPerRow: wide * 4,
                    space: CGColorSpaceCreateDeviceRGB(), bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue))
            bitmap.draw(image, in: whole)
        }
    }

    /// How many points of these places are not of the colour that most of a
    /// place has, as its words and signs are; but for what covers it.
    func drawn(in places: [CGRect], but cover: CGRect) -> Int {
        let all = CGRect(x: 0, y: 0, width: wide, height: high)
        return places.map { place in
            let place = place.intersection(all).integral.intersection(all)
            guard !place.isEmpty else { return 0 }
            var points = [(Int, Int, Int)]()
            var counts = [Int: Int]()
            for y in Int(place.minY)..<Int(place.maxY) {
                for x in Int(place.minX)..<Int(place.maxX) where !cover.contains(CGPoint(x: x, y: y)) {
                    let at = (y * wide + x) * 4
                    let point = (Int(bytes[at]), Int(bytes[at + 1]), Int(bytes[at + 2]))
                    points.append(point)
                    counts[point.0 << 16 | point.1 << 8 | point.2, default: 0] += 1
                }
            }
            guard let most = counts.max(by: { $0.value < $1.value })?.key else { return 0 }
            let ground = (most >> 16, most >> 8 & 255, most & 255)
            return points.count {
                max(abs($0.0 - ground.0), abs($0.1 - ground.1), abs($0.2 - ground.2)) > 40
            }
        }
        .reduce(0, +)
    }
}
