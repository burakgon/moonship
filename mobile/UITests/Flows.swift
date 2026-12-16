import RFBTestServer
import XCTest

/// Only run by Scripts/ui.sh against the isolated server. A missing test
/// card fails before any input can be sent to the computer.
@MainActor
final class Flows: XCTestCase {
    private let app = XCUIApplication()

    private func start(turkish: Bool = false, large: Bool = false) throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-AppleLanguages", turkish ? "(tr)" : "(en)", "-AppleLocale",
            turkish ? "tr_TR" : "en_US",
        ]
        if large {
            app.launchArguments += [
                "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraLarge.rawValue,
            ]
        }
        app.launch()
        XCTAssertTrue(app.buttons["terminal-overview"].waitForExistence(timeout: 12), app.debugDescription)
        XCTAssertTrue(app.buttons["terminal-overview"].label.contains("Studio"), app.debugDescription)
        // The real Keeper preserves focus across app restarts. Make every
        // flow independent by selecting the test shell before typing.
        if !app.buttons["terminal-overview"].label.contains("Moonship") {
            button("terminal-overview").tap()
            let home = button("overview-terminal-1")
            XCTAssertTrue(home.isHittable, app.debugDescription)
            home.tap()
            let overview = button("terminal-overview")
            XCTAssertTrue(overview.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 4), app.debugDescription)
        }
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 5), app.debugDescription)
    }

    private func button(_ name: String) -> XCUIElement {
        let element = app.buttons[name].firstMatch
        XCTAssertTrue(element.waitForExistence(timeout: 4), app.debugDescription)
        if !element.isHittable {
            return app.buttons.matching(identifier: name).allElementsBoundByIndex.first { $0.isHittable } ?? element
        }
        return element
    }

    /// The list is a page of its own on a narrow display. A wide one keeps
    /// it behind the rail.
    private func showProjects() {
        let back = app.buttons["BackButton"].firstMatch
        if back.exists && back.isHittable { back.tap() }
        let rail = app.buttons["rail-projects"].firstMatch
        if rail.exists && !rail.isSelected { rail.tap() }
    }

    /// The list opens at the terminal in front. With many projects its
    /// computer is above, where a touch goes to the bar that covers it.
    private func tapAddProject() {
        let add = button("project-add")
        let list = app.scrollViews["terminal-list-scroll"].firstMatch
        let bar = app.navigationBars.firstMatch
        for _ in 0..<8 where !add.isHittable || bar.exists && add.frame.midY < bar.frame.maxY {
            list.swipeDown(velocity: .slow)
        }
        add.tap()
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
        return app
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

    private func recoverySwitch() throws -> XCUIElement {
        connectSimulatedKeyboard()
        app.typeKey(",", modifierFlags: .command)
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 5), app.debugDescription)
        let toggle = app.switches["draft-recovery"].firstMatch
        button("settings-sections").tap()
        visibleButton("settings-drafts").tap()
        XCTAssertTrue(toggle.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        return toggle
    }

    func testDismissingKeyboardWhileReadingRestoresTerminalHeight() throws {
        try start()
        let grid = try newTestTerminal()
        func lines() -> [String] {
            (grid.value as? String ?? "").components(separatedBy: "\n")
        }
        let toggle = button("keyboard")
        let bottom = toggle.frame.maxY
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
        position.adjust(toNormalizedSliderPosition: 0.5)
        let middle = NSPredicate(format: "value MATCHES %@", "(?s).*101[0-9][0-9].*")
        wait(for: [expectation(for: middle, evaluatedWith: grid)], timeout: 5)
        let short = lines()
        XCTAssertLessThan(short.count, initial)
        capture("Keyboard open in history")
        toggle.tap()
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
        XCTAssertTrue(position.isHittable)
        XCTAssertEqual(toggle.frame.maxY, bottom, accuracy: 2)
        let restored = NSPredicate { _, _ in lines().count >= initial }
        wait(for: [expectation(for: restored, evaluatedWith: grid)], timeout: 4)
        capture("Keyboard dismissed in history")
        XCTAssertEqual(lines().first, short.first)
        button("history-live").tap()
        wait(for: [expectation(for: end, evaluatedWith: grid)], timeout: 5)
        endTestTerminal(grid)
    }

    func testKeyboardDismissalRestoresLiveOutputAcrossToolsAndProjects() throws {
        try start()
        let toggle = button("keyboard")
        let bottom = toggle.frame.maxY
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let height = grid.frame.height
        let rows = try XCTUnwrap(grid.value as? String).components(separatedBy: "\n").count
        XCTAssertGreaterThan(rows, 12)
        let keyboard = app.keyboards.firstMatch
        func open() {
            toggle.tap()
            XCTAssertTrue(keyboard.waitForExistence(timeout: 4))
            XCTAssertLessThan(toggle.frame.maxY, bottom - 40)
        }
        func restored(on canvas: XCUIElement) {
            XCTAssertTrue(keyboard.waitForNonExistence(timeout: 4))
            XCTAssertTrue(toggle.isHittable)
            XCTAssertEqual(toggle.frame.maxY, bottom, accuracy: 2)
            XCTAssertEqual(canvas.frame.height, height, accuracy: 2)
            let full = NSPredicate { _, _ in
                (canvas.value as? String ?? "").components(separatedBy: "\n").count == rows
            }
            wait(for: [expectation(for: full, evaluatedWith: canvas)], timeout: 4)
        }
        open()
        capture("Terminal keyboard")
        toggle.tap()
        restored(on: grid)
        open()
        button("terminal-menu").tap()
        XCTAssertTrue(button("workspace-commands").isHittable)
        button("Close").tap()
        restored(on: grid)
        open()
        button("compose").tap()
        let message = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(message.waitForExistence(timeout: 4))
        message.tap()
        XCTAssertTrue(keyboard.waitForExistence(timeout: 4))
        button("Close").tap()
        restored(on: grid)
        open()
        button("BackButton").tap()
        button("project-disclosure-Projects").tap()
        button("terminal-2").tap()
        let other = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 4))
        restored(on: other)
        capture("Terminal height after switching")
    }

    func testSettingsSectionMenu() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey(",", modifierFlags: .command)
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 5))
        func jump(_ section: String, to item: XCUIElement) {
            button("settings-sections").tap()
            if section == "drafts" {
                let drafts = visibleButton("settings-drafts")
                XCTAssertTrue(drafts.isHittable)
                if capture("Settings sections"), !drafts.exists {
                    XCTAssertTrue(app.navigationBars["Settings"].exists)
                    button("settings-sections").tap()
                }
            }
            visibleButton("settings-" + section).tap()
            XCTAssertTrue(item.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
        }
        jump("drafts", to: app.switches["draft-recovery"].firstMatch)
        capture("Draft storage")
        jump("shortcuts", to: app.buttons["Key bar"].firstMatch)
        jump("privacy", to: app.switches["Lock Moonship"].firstMatch)
        jump("about", to: app.buttons["Diagnostics"].firstMatch)
        capture("Version in Settings", fold: false)
        jump("appearance", to: app.buttons["Import Ghostty or iTerm theme"].firstMatch)
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").isHittable)
    }

    private func openAboutMoonship() {
        connectSimulatedKeyboard()
        app.typeKey(",", modifierFlags: .command)
        button("settings-sections").tap()
        visibleButton("settings-about").tap()
    }

    private func checkReleaseSummary(_ items: [String]) {
        for phrase in items {
            let text = app.staticTexts.matching(NSPredicate(format: "label CONTAINS %@", phrase)).firstMatch
            XCTAssertTrue(text.waitForExistence(timeout: 3), phrase)
        }
    }

    func testInstalledReleaseInSettings() throws {
        try start()
        openAboutMoonship()
        let notes = button("settings-whats-new")
        XCTAssertTrue(notes.wait(for: \.isHittable, toEqual: true, timeout: 4))
        XCTAssertEqual(notes.label, "What’s New")
        // The app and the test bundle share the project's marketing
        // version and build. Check both in Settings and in the notes.
        let info = try XCTUnwrap(Bundle(for: Flows.self).infoDictionary)
        let version = try XCTUnwrap(info["CFBundleShortVersionString"] as? String)
        let build = try XCTUnwrap(info["CFBundleVersion"] as? String)
        let title = "Moonship \(version) (\(build))"
        XCTAssertTrue(try XCTUnwrap(notes.value as? String).contains(title))
        capture("About Moonship", fold: false, fullDisplay: true)
        notes.tap()
        XCTAssertTrue(app.navigationBars["What’s New"].waitForExistence(timeout: 4))
        let installed = app.staticTexts["installed-release"].firstMatch
        XCTAssertEqual(installed.label, title)
        XCTAssertTrue(installed.isHittable)
        checkReleaseSummary([
            "New workspace", "This folder", "Preview release notes", "desktop", "mobile source code",
        ])
        XCTAssertTrue(button("preview-release-notes").isHittable)
        capture("Installed release", fold: false, fullDisplay: true)
    }

    private func offlineAbout(turkish: Bool = true, extra: [String] = []) -> XCUIElement {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", turkish ? "(tr)" : "(en)",
            "-AppleLocale", turkish ? "tr_TR" : "en_US",
        ]
        app.launchArguments += extra
        app.launch()
        button("welcome-settings").tap()
        button("settings-sections").tap()
        visibleButton("settings-about").tap()
        let notes = button("settings-whats-new")
        XCTAssertTrue(notes.wait(for: \.isHittable, toEqual: true, timeout: 4))
        XCTAssertEqual(notes.label, turkish ? "Yenilikler" : "What’s New")
        return notes
    }

    func testEarlierReleaseNotesOfflineInTurkish() {
        offlineAbout().tap()
        XCTAssertTrue(app.navigationBars["Yenilikler"].waitForExistence(timeout: 4))
        let preview = button("preview-release-notes")
        XCTAssertEqual(preview.label, "Sürüm notlarını önizle")
        XCTAssertGreaterThanOrEqual(preview.frame.height, 44)
        XCTAssertFalse(app.staticTexts["published-release"].exists)
        checkReleaseSummary(["Yeni çalışma alanı", "Bu klasör", "0.16’ya güncelle"])
        capture("Yenilikler", fold: false, fullDisplay: true)
        func reveal(_ item: XCUIElement, _ name: String) {
            for _ in 0..<4 where !item.exists || !item.isHittable { presentedContent().swipeUp(velocity: .slow) }
            XCTAssertTrue(item.exists && item.isHittable, name)
        }
        reveal(app.staticTexts["0.15.8 (94)"].firstMatch, "0.15.8 (94)")
        checkReleaseSummary(["Ekle", "Gönder", "taslağın korunur"])
        for version in ["0.15.6 (93)", "0.15.5 (92)"] { reveal(app.staticTexts[version].firstMatch, version) }
        checkReleaseSummary(["Projeler", "GitHub görevleri", "Botlar", "bilgisayarda da Moonship’i güncelle"])
        for version in ["0.15.1 (91)", "0.15.0 (90)"] { reveal(app.staticTexts[version].firstMatch, version) }
        let last = app.staticTexts.matching(NSPredicate(format: "label CONTAINS 'okuduğun satır'")).firstMatch
        reveal(last, "okuduğun satır")
        capture("Previous releases TR", fold: false, fullDisplay: true)
    }

    func testPublicReleasePreviewOnRequest() throws {
        try publicReleasePreview(turkish: true)
    }

    func testPublicReleasePreviewAtLargeType() throws {
        try publicReleasePreview(turkish: false, large: true)
    }

    private func publicReleasePreview(turkish: Bool, large: Bool = false) throws {
        guard let version = ProcessInfo.processInfo.environment["MS_TEST_RELEASE_PREVIEW"], !version.isEmpty else {
            throw XCTSkip("Opt in with the published GitHub version to check the live release.")
        }
        let extra =
            large ? ["-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityLarge.rawValue] : []
        offlineAbout(turkish: turkish, extra: extra).tap()
        let installed = app.staticTexts["installed-release"].firstMatch
        XCTAssertTrue(installed.waitForExistence(timeout: 4))
        let title = installed.label
        let preview = app.buttons["preview-release-notes"].firstMatch
        for _ in 0..<4 where !preview.exists || !preview.isHittable {
            presentedContent().swipeUp(velocity: .slow)
        }
        preview.tap()
        let release = app.staticTexts["published-release"].firstMatch
        XCTAssertTrue(release.waitForExistence(timeout: 16))
        XCTAssertEqual(release.label, "GitHub · " + version)
        XCTAssertTrue(release.isHittable)
        let current = app.staticTexts["preview-installed-version"].firstMatch
        XCTAssertEqual(current.label, (turkish ? "Bu cihazda · " : "On this device · ") + title)
        XCTAssertTrue(current.isHittable)
        checkReleaseSummary([turkish ? "mobil kaynak kodu" : "mobile source code"])
        let language = turkish ? "TR" : "EN"
        capture("Published release \(language)", fold: false, fullDisplay: true)
        presentedContent().swipeUp(velocity: .slow)
        capture("Published entries \(language)", fold: false, fullDisplay: true)
        app.navigationBars.buttons.firstMatch.tap()
        XCTAssertTrue(button("preview-release-notes").isHittable)
    }

    func testGitHubReleaseNotesAtLargeType() {
        let notes = offlineAbout(extra: [
            "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.accessibilityExtraExtraLarge.rawValue,
        ])
        capture("About large TR", fold: false, fullDisplay: true)
        notes.tap()
        XCTAssertTrue(app.navigationBars["Yenilikler"].waitForExistence(timeout: 4))
        capture("Installed large TR", fold: false, fullDisplay: true)
        let link = app.descendants(matching: .any)["github-release-notes"].firstMatch
        for _ in 0..<4 where !link.exists || !link.isHittable {
            presentedContent().swipeUp(velocity: .slow)
        }
        XCTAssertTrue(link.isHittable)
        XCTAssertEqual(link.label, "GitHub’da aç")
        XCTAssertGreaterThanOrEqual(link.frame.height, 44)
        // Leave external navigation up to the reader.
        capture("Before update large TR", fold: false, fullDisplay: true)
    }

    func testReadReleaseSurvivesRelaunch() throws {
        let previous = offlineAbout(extra: ["-release-notes-read", "Moonship 0.15.8 (94)"])
        let unread = try XCTUnwrap(previous.value as? String)
        XCTAssertTrue(unread.hasPrefix("Okunmamış · "))
        capture("Unread release TR", fold: false, fullDisplay: true)
        previous.tap()
        let installed = app.staticTexts["installed-release"].firstMatch
        XCTAssertTrue(installed.waitForExistence(timeout: 4))
        let title = installed.label
        XCTAssertEqual(unread, "Okunmamış · " + title)
        app.terminate()
        let read = offlineAbout(extra: [
            "-UIPreferredContentSizeCategoryName", UIContentSizeCategory.extraSmall.rawValue,
        ])
        XCTAssertEqual(read.value as? String, title)
        capture("Read release TR", fold: false, fullDisplay: true)
    }

    func testDraftAfterColdStart() throws {
        try start()
        let toggle = try recoverySwitch()
        if toggle.value as? String != "1" { toggle.coordinate(withNormalizedOffset: .init(dx: 0.89, dy: 0.5)).tap() }
        waitForValue("1", of: toggle)
        button("Close").tap()
        button("compose").tap()
        let message = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        message.tap()
        let text = "echo cold-start-review"
        message.typeText(text)
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").exists)
        app.terminate()
        try start()
        button("compose").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        XCTAssertNotEqual(message.value as? String, text)
        button("review-drafts").tap()
        let restore = button("restore-draft")
        capture("Review draft")
        restore.tap()
        waitForValue(text, of: message)
        button("Close").tap()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        XCTAssertFalse(try XCTUnwrap(grid.value as? String).contains("cold-start-review"))
        let enabled = try recoverySwitch()
        enabled.coordinate(withNormalizedOffset: .init(dx: 0.89, dy: 0.5)).tap()
        button("Turn off and delete").tap()
        waitForValue("0", of: enabled)
        button("Close").tap()
        app.terminate()
        try start()
        button("compose").tap()
        XCTAssertTrue(message.waitForExistence(timeout: 5))
        XCTAssertNotEqual(message.value as? String, text)
        XCTAssertFalse(app.buttons["review-drafts"].exists)
    }

    func testKeyBarRetainsSelection() throws {
        try start()
        func editBar() {
            button("more-keys").tap()
            button("edit-key-bar").tap()
            XCTAssertTrue(app.navigationBars["Key bar"].waitForExistence(timeout: 5), app.debugDescription)
        }
        editBar()
        let escape = button("bar-add-key-1")
        if !escape.isSelected { escape.tap() }
        XCTAssertTrue(escape.wait(for: \.isSelected, toEqual: true, timeout: 3))
        capture("Key bar")
        escape.tap()
        XCTAssertTrue(escape.wait(for: \.isSelected, toEqual: false, timeout: 3))
        button("Close").tap()
        XCTAssertTrue(button("strip-key-3").isHittable)
        XCTAssertFalse(app.buttons["strip-key-1"].exists)
        app.terminate()
        try start()
        XCTAssertTrue(button("strip-key-3").isHittable)
        XCTAssertFalse(app.buttons["strip-key-1"].exists)
        editBar()
        button("bar-reset").tap()
        button("Reset keys").tap()
        button("Close").tap()
        XCTAssertTrue(button("strip-key-1").isHittable)
    }

    // Tests on the shared host outlive a simulator app relaunch. Keep
    // scrollback bursts and close operations out of the three fixture panes.
    private func newTestTerminal() throws -> XCUIElement {
        connectSimulatedKeyboard()
        app.typeKey("t", modifierFlags: .command)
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

    private func endTestTerminal(_ grid: XCUIElement, immediately: Bool = false) {
        XCTAssertTrue(grid.exists)
        connectSimulatedKeyboard()
        app.typeKey("w", modifierFlags: .command)
        button("confirm-close").tap()
        // Xcode can finish waiting for the last animation after the
        // undo window has expired. Cleanup needs the terminal gone.
        // The close tests also exercise the explicit immediate action.
        if immediately { button("close-now").tap() }
        XCTAssertTrue(grid.waitForNonExistence(timeout: immediately ? 6 : 15))
        XCTAssertTrue(button("terminal-overview").exists)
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
        app.typeKey(.upArrow, modifierFlags: [.command, .alternate, .shift])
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
        app.typeKey(.downArrow, modifierFlags: [.command, .alternate, .shift])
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
        app.typeKey(.upArrow, modifierFlags: .command)
        let slider = app.sliders["history-position"].firstMatch
        XCTAssertTrue(slider.waitForExistence(timeout: 4), app.debugDescription)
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
        let original = button("workspace-tab-1")
        if !original.isHittable { app.scrollViews["workspace-tabs"].firstMatch.swipeRight() }
        original.tap()
        wait(for: [expectation(for: typed, evaluatedWith: old)], timeout: 4)
        capture("Original terminal after opening")
        XCTAssertFalse(pending.contains("px"), pending)
        XCTAssertFalse(try XCTUnwrap(old.value as? String).contains("px"))
        XCTAssertTrue(button("resume-typing").isEnabled)
    }

    func testSlowNewTerminalLeavesTheAgentReplyUntouched() throws {
        try startSlowOpen()
        let chat = createConversation("Ask for a color")
        let tab = chat.identifier
        let question = app.staticTexts["Which color?"].firstMatch
        XCTAssertTrue(question.waitForExistence(timeout: 8))
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        field.tap()
        field.typeText("Teal")
        let send = button("agent-send")
        XCTAssertTrue(send.isEnabled)
        connectSimulatedKeyboard()
        app.typeKey("t", modifierFlags: .command)
        app.typeKey("x", modifierFlags: [])
        capture("Unsent reply while opening")
        XCTAssertEqual(field.value as? String, "Teal")
        XCTAssertFalse(send.isEnabled)
        app.typeKey(.return, modifierFlags: .command)
        XCTAssertTrue(chat.wait(for: \.isSelected, toEqual: false, timeout: 12))
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 4))
        let original = button(tab)
        if !original.isHittable { app.scrollViews["workspace-tabs"].firstMatch.swipeRight() }
        original.tap()
        XCTAssertTrue(question.waitForExistence(timeout: 5))
        XCTAssertEqual(field.value as? String, "Teal")
        capture("Same reply after opening")
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        send.tap()
        XCTAssertTrue(app.staticTexts["Moonship • ask • Teal"].firstMatch.waitForExistence(timeout: 8))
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
        XCTAssertTrue(button("terminal-overview").label.contains("Keyboard"))
        app.typeKey("1", modifierFlags: .command)
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        if pad { openKeyboard() }
        app.typeKey("t", modifierFlags: .command)
        let opening = app.descendants(matching: .any)["terminal-opening"].firstMatch
        XCTAssertTrue(opening.waitForExistence(timeout: 3))
        app.typeKey("1", modifierFlags: .command)
        capture("Reselecting tab one without typing")
        XCTAssertTrue(opening.waitForNonExistence(timeout: 2))
        app.typeKey("q", modifierFlags: [])
        capture("Typing after reselecting tab one")
        let ready = app.buttons["workspace-new-terminal"].firstMatch
        XCTAssertTrue(ready.wait(for: \.isEnabled, toEqual: true, timeout: 12))
        XCTAssertTrue(button("workspace-tab-1").isSelected)
        XCTAssertTrue(try XCTUnwrap(old.value as? String).contains("q"))
        XCTAssertFalse(app.staticTexts["input-status"].exists)
        capture("Original tab after the late reply")
    }

    func testSlowSavedProjectOpenHonorsATapOnThePreviousTab() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad else { throw XCTSkip("Requires the wide workspace.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try startSlowOpen()
        tapAddProject()
        let folder = app.textFields["project-path"].firstMatch
        XCTAssertTrue(folder.waitForExistence(timeout: 4))
        folder.tap()
        folder.typeText("~/Sketchbook")
        button("project-save").tap()
        // Return to a project saved in a previous session. This also
        // separates the keyboard in the folder sheet from the terminal.
        XCTAssertTrue(app.buttons["project-workspace-Sketchbook"].waitForExistence(timeout: 4))
        try startSlowOpen()
        let saved = button("project-workspace-Sketchbook")
        let old = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        connectSimulatedKeyboard()
        app.typeText("checkpoint")
        let typed = NSPredicate(format: "value CONTAINS 'checkpoint'")
        wait(for: [expectation(for: typed, evaluatedWith: old)], timeout: 4)
        saved.tap()
        let opening = app.descendants(matching: .any)["terminal-opening"].firstMatch
        XCTAssertTrue(opening.waitForExistence(timeout: 3))
        app.typeKey("x", modifierFlags: [])
        capture("Opening the saved project beside a split")
        let tab = button("workspace-tab-1")
        tab.tap()
        XCTAssertTrue(opening.waitForNonExistence(timeout: 2))
        let ready = app.buttons["workspace-new-terminal"].firstMatch
        XCTAssertTrue(ready.wait(for: \.isEnabled, toEqual: true, timeout: 12))
        XCTAssertTrue(tab.isSelected)
        XCTAssertFalse(saved.isSelected)
        let text = try XCTUnwrap(old.value as? String)
        XCTAssertTrue(text.contains("checkpoint"))
        XCTAssertFalse(text.contains("checkpointx"))
        capture("Staying in the previous split")
        saved.tap()
        XCTAssertTrue(saved.wait(for: \.isSelected, toEqual: true, timeout: 4))
        capture("Explicitly selecting the opened project")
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
            tab.tap()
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
                    if next.frame.midX < strip.frame.minX { selected.swipeRight() }
                    next.tap()
                    XCTAssertTrue(next.wait(for: \.isSelected, toEqual: true, timeout: 4))
                    selected = next
                }
                if tab.frame.midX > strip.frame.maxX { button("workspace-tab-5").swipeLeft() }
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

    func testInsertSeveralLinesWaitsForApprovalBeforeTheShellRuns() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        button("compose").tap()
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        let draft = "echo early$((40+2))\necho second"
        editor.tap()
        editor.typeText(draft)
        XCTAssertEqual(editor.value as? String, draft)
        capture("Draft before insert")
        button("insert-command").tap()
        let cancel = app.buttons["Cancel"].firstMatch
        let warned = cancel.waitForExistence(timeout: 2)
        if warned {
            XCTAssertTrue(cancel.isHittable)
            XCTAssertTrue(button("Paste anyway").isHittable)
            capture("Shell may run lines", fold: false, fullDisplay: true)
            cancel.tap()
            XCTAssertEqual(editor.value as? String, draft)
            button("insert-command").tap()
            XCTAssertTrue(cancel.wait(for: \.isHittable, toEqual: true, timeout: 4))
            connectSimulatedKeyboard()
            app.typeKey(.return, modifierFlags: [])
            // Return may dismiss the sheet or leave it open. It must
            // never authorize sending the text or change the draft.
            if !cancel.waitForNonExistence(timeout: 1) {
                capture("Return preserves the review", fold: false, fullDisplay: true)
                cancel.tap()
            }
            XCTAssertEqual(editor.value as? String, draft)
            button("Close").tap()
        }
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        capture("Terminal after insert without approval")
        let output = try XCTUnwrap(grid.value as? String)
        XCTAssertFalse(output.contains("early$"), "The command reached the shell before approval.")
        XCTAssertFalse(output.contains("early42"), "The shell ran the first line before approval. \(output)")
        XCTAssertTrue(warned)
    }

    func testMultiLineSendInTurkishOnlyRunsAfterConfirmation() throws {
        try start(turkish: true, large: true)
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        button("compose").tap()
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        let draft = "echo first$((31+11))\necho second$((30+13))"
        editor.tap()
        editor.typeText(draft)
        button("send-command").tap()
        XCTAssertTrue(button("Vazgeç").isHittable)
        capture("Gönderme onayı", fold: false, fullDisplay: true)
        button("Yine de gönder").tap()
        let delivered = NSPredicate { _, _ in
            let output = grid.value as? String ?? ""
            return output.contains("first42") && output.contains("second43")
        }
        wait(for: [expectation(for: delivered, evaluatedWith: grid)], timeout: 5)
        capture("Onaylanan iki satır", fold: false, fullDisplay: true)
        button("compose").tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        XCTAssertFalse(button("send-command").isEnabled)
    }

    func testSingleLineAndBracketedPasteReachTheShellWithoutExtraReturn() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let editor = app.textViews["compose-message"].firstMatch
        func compose(_ draft: String, send: Bool = false) {
            button("compose").tap()
            XCTAssertTrue(editor.waitForExistence(timeout: 4))
            editor.tap()
            editor.typeText(draft)
            XCTAssertEqual(editor.value as? String, draft)
            button(send ? "send-command" : "insert-command").tap()
            XCTAssertTrue(editor.waitForNonExistence(timeout: 4))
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
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("\n")
        expect("once11")
        button("keyboard").tap()
        // Ask the test shell to advertise bracketed paste, then read the
        // two markers and seven payload bytes without the tty rewriting LF.
        compose(
            #"stty raw -echo; printf '\033[?2004hready%s' 42; dd bs=1 count=19 2>/dev/null | od -An -tx1 | tr -d ' \n'; printf '\033[?2004l'; stty sane"#,
            send: true)
        expect("ready42")
        compose("ONE\nTWO")
        expect("1b5b3230307e4f4e450a54574f1b5b3230317e")
        capture("Bracketed paste on the wire", fold: false, fullDisplay: true)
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
        func drag(_ distance: CGFloat, on item: XCUIElement) {
            let start = item.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.4))
            let end = start.withOffset(CGVector(dx: 0, dy: distance))
            start.press(forDuration: 0.03, thenDragTo: end, withVelocity: .slow, thenHoldForDuration: 0.16)
        }
        expect("A0 W0 K0")
        let pad = app.descendants(matching: .any)["arrow-pad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(pad.isHittable)
        pad.tap()
        let down = button("arrow-key-10")
        XCTAssertTrue(down.isHittable, app.debugDescription)
        down.tap()
        expect("A1 W0 K0")
        expect("> Computer")
        capture("Choose with separate arrows")
        button("arrow-key-9").tap()
        expect("A2 W0 K0")
        expect("> Phone")
        button("arrow-key-8").tap()
        expect("A3 W0 K0")
        button("arrow-key-7").tap()
        expect("A4 W0 K0")
        button("arrow-key-2").tap()
        expect("A4 W0 K1")
        button("close-arrow-keys").tap()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        drag(44, on: grid)
        let changed = NSPredicate(format: "value MATCHES %@", "(?s).*A4 W[1-9][0-9]* K1.*")
        wait(for: [expectation(for: changed, evaluatedWith: grid)], timeout: 5)
        expect("> Phone")
        pad.tap()
        button("arrow-key-10").tap()
        expect("A5 W")
        expect("> Computer")
        capture("Scroll with a question open")
        button("close-arrow-keys").tap()
        drag(-22, on: pad)
        expect("> Phone")
        let after = try XCTUnwrap(grid.value as? String)
        RunLoop.current.run(until: Date().addingTimeInterval(0.48))
        XCTAssertEqual(grid.value as? String, after)
        XCTAssertTrue(button("keyboard").isHittable)
        XCTAssertFalse(app.buttons["refresh-terminal-screen"].exists)
    }

    func testHoldingBackspaceOnKeyBar() throws {
        try start()
        button("more-keys").tap()
        button("edit-key-bar").tap()
        button("bar-group").tap()
        button("Navigation").tap()
        let item = visibleButton("bar-add-key-4")
        if item.isSelected { item.tap() }
        item.tap()
        XCTAssertTrue(item.wait(for: \.isSelected, toEqual: true, timeout: 4))
        button("Close").tap()
        let key = button("strip-key-4")
        // The newly added key must be visible even when the cover fits only three keys.
        XCTAssertTrue(key.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText(": #q" + String(repeating: "z", count: 24))
        XCTAssertTrue(key.isHittable, app.debugDescription)
        capture("Backspace on key bar")
        key.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5)).press(forDuration: 1.5)
        capture("Key bar after hold")
        try finishDeleteHold()
        button("more-keys").tap()
        button("edit-key-bar").tap()
        button("bar-reset").tap()
        button("Reset keys").tap()
        button("Close").tap()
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
            app.buttons["Return"].tap()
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
        button("compose").tap()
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
        XCTAssertTrue(button("keyboard").isHittable)
        let result = try XCTUnwrap(grid.value as? String).filter { !$0.isWhitespace }
        XCTAssertTrue(result.contains("echoduo-compose-17duo-compose-17"), result)
    }

    func testSignInOnCover() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestSignIn", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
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
        app.buttons["SSH key"].firstMatch.tap()
        XCTAssertTrue(button("Generate device key").isHittable)
        XCTAssertTrue(button("Import private key").isHittable)
        capture("Device key")
    }

    func testWorkspacesSwitchAndCreate() throws {
        try start()
        button("terminal-menu").tap()
        XCTAssertTrue(button("workspace-list").isHittable)
        capture("Project tools")
        button("workspace-list").tap()
        _ = button("workspace-new")
        capture("Workspaces")
        let sessions = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-sessions-'"))
            .firstMatch
        XCTAssertTrue(sessions.waitForExistence(timeout: 5), app.debugDescription)
        sessions.tap()
        _ = button("workspace-switch-3")
        capture("Workspace sessions")
        button("workspace-switch-3").tap()
        let overview = button("terminal-overview")
        XCTAssertTrue(overview.wait(for: \.label, toEqual: "Review, Studio", timeout: 6), app.debugDescription)
        button("terminal-menu").tap()
        button("workspace-list").tap()
        button("workspace-new").tap()
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 4))
        let create = button("workspace-create")
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        XCTAssertTrue(name.placeholderValue?.hasPrefix("Workspace ") == true)
        XCTAssertTrue(create.isEnabled)
        name.tap()
        name.typeText("Better search")
        XCTAssertTrue(create.isEnabled)
        assertAboveKeyboard(create)
        capture("Create workspace")
        button("workspace-base").tap()
        _ = button("workspace-base-baseline")
        capture("Workspace branches")
        button("workspace-base-baseline").tap()
        assertAboveKeyboard(create)
        XCTAssertTrue(create.isHittable, app.debugDescription)
        XCTAssertTrue(create.isEnabled)
        create.tap()
        XCTAssertTrue(app.buttons["terminal-menu"].waitForExistence(timeout: 10), app.debugDescription)
        button("terminal-menu").tap()
        button("workspace-list").tap()
        XCTAssertTrue(button("workspace-row-ms/better-search").isHittable)
        capture("New branch")
        button("workspace-new").tap()
        name.tap()
        name.typeText("Better search")
        XCTAssertFalse(create.isEnabled)
        capture("Name taken")
    }

    func testWorkspacesFolders() throws {
        try start()
        button("terminal-menu").tap()
        button("workspace-list").tap()
        button("workspace-folders").tap()
        _ = button("project-folder-Projects")
        capture("Choose project")
        button("project-folder-Projects").tap()
        _ = button("project-up")
        XCTAssertTrue(button("project-open").isHittable)
        capture("Open project")
        button("project-up").tap()
        _ = button("project-folder-Projects")
    }

    func testReviewHistoryAndRangeNotes() throws {
        try start()
        button("terminal-menu").tap()
        button("Changes").tap()
        button("review-history").tap()
        let choose = app.descendants(matching: .any).matching(
            NSPredicate(format: "label CONTAINS 'Review workflows'")
        ).firstMatch
        XCTAssertTrue(choose.waitForExistence(timeout: 6), app.debugDescription)
        capture("Review history")
        choose.tap()
        let guide = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Guide.md'"))
            .firstMatch
        XCTAssertTrue(guide.waitForExistence(timeout: 6), app.debugDescription)
        guide.tap()
        let line = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS 'Review together'")
        ).firstMatch
        XCTAssertTrue(line.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["Stage file"].exists)
        capture("Historical patch")
        line.tap()
        button("review-add").tap()
        let field = app.descendants(matching: .any)["review-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.tap()
        field.typeText("Explain the guide")
        button("review-save").tap()
        _ = button("review-notes")
        let back = app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable }
        try XCTUnwrap(back).tap()
        button("review-working").tap()
        let file = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Window.swift'"))
            .firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 6), app.debugDescription)
        file.tap()
        button("patch-search").tap()
        let query = app.textFields["patch-query"].firstMatch
        XCTAssertTrue(query.waitForExistence(timeout: 4))
        query.tap()
        query.typeText("title")
        let next = button("patch-next")
        wait(for: [expectation(for: NSPredicate(format: "enabled == YES"), evaluatedWith: next)], timeout: 6)
        next.tap()
        capture("Find in patch")
        button("patch-search").tap()
        let added = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS 'Moonship Duo'")
        ).firstMatch
        let removed = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS '-let title'")
        ).firstMatch
        XCTAssertTrue(removed.waitForExistence(timeout: 4), app.debugDescription)
        removed.tap()
        button("review-extend").tap()
        added.tap()
        capture("Line selection")
        button("review-add").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("Check this rename")
        capture("Write a note")
        button("review-save").tap()
        button("review-notes").tap()
        button("Remove").tap()
        button("review-restore").tap()
        capture("Two review notes")
        button("review-draft").tap()
        let agent = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(agent.waitForExistence(timeout: 5), app.debugDescription)
        let body = try XCTUnwrap(agent.value as? String)
        for item in [
            "Guide.md", "Review workflows", "Explain the guide", "Window.swift", "-let title",
            "Moonship Duo", "Check this rename",
        ] {
            XCTAssertTrue(body.contains(item), body)
        }
        capture("Draft with original lines")
        button("expand-agent-message").tap()
        let editor = app.textViews["expanded-agent-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 5))
        XCTAssertEqual(editor.value as? String, body)
        capture("Expanded draft")
        button("collapse-agent-message").tap()
        XCTAssertTrue(agent.waitForExistence(timeout: 5))
        XCTAssertEqual(agent.value as? String, body)
    }

    func testReviewPatchInDraft() throws {
        try start()
        try reviewPatchInDraft()
    }

    private func reviewPatchInDraft() throws {
        button("terminal-menu").tap()
        button("Changes").tap()
        let file = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Window.swift'"))
            .firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        file.tap()
        let addition = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS 'Moonship Duo'")
        ).firstMatch
        XCTAssertTrue(addition.waitForExistence(timeout: 6), app.debugDescription)
        capture("Numbered diff")
        addition.tap()
        let draft = button("draft-patch")
        XCTAssertEqual(draft.label, "Add line to draft")
        capture("Selected line")
        draft.tap()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        let contents = try XCTUnwrap(field.value as? String)
        XCTAssertTrue(contents.contains("Window.swift") && contents.contains("Moonship Duo"))
        XCTAssertFalse(contents.contains("-let title"))
        capture("Unsent code review")
    }

    func testExportRemoteFile() throws {
        try start()
        button("terminal-menu").tap()
        button("Files").tap()
        let file = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Window.swift'")).firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 6), app.debugDescription)
        file.press(forDuration: 1)
        button("save-to-files").tap()
        let cancel = app.buttons["Cancel"].firstMatch
        XCTAssertTrue(cancel.waitForExistence(timeout: 10), app.debugDescription)
        let save = app.buttons["Save"].firstMatch
        XCTAssertTrue(save.waitForExistence(timeout: 8), app.debugDescription)
        capture("Export to Files")
        cancel.tap()
        XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 6))
        XCTAssertTrue(button("Upload").isEnabled)
    }

    func testTools() throws {
        try start()
        button("terminal-menu").tap()
        button("Files").tap()
        let file = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Window.swift'"))
            .firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        capture("SFTP folder")
        button("Close").tap()
        button("terminal-menu").tap()
        button("Changes").tap()
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        capture("Working tree")
        file.tap()
        XCTAssertTrue(button("Stage file").exists)
        capture("Patch")
        let back = app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable }
        try XCTUnwrap(back).tap()
        button("Close").tap()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("3000").tap()
        XCTAssertTrue(button("Open tunnel").exists)
        button("Cancel").tap()
        button("Close").tap()
        button("terminal-menu").tap()
        button("terminal-actions").tap()
        button("Copy mode").tap()
        XCTAssertTrue(button("Start selection").exists)
        capture("Copy mode")
    }

    func testPreviewFromTerminal() throws {
        try start()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4), app.debugDescription)
        app.typeText("echo http://localhost:4321/path\n")
        button("keyboard").tap()
        button("terminal-menu").tap()
        button("Browser").tap()
        let origin = button("terminal-preview-4321")
        XCTAssertEqual(origin.label, "http://localhost:4321")
        capture("Local projects")
        origin.tap()
        XCTAssertTrue(button("Open tunnel").exists)
        button("Cancel").tap()
        XCTAssertTrue(button("terminal-preview-4321").exists)
    }

    func testReviewAgentSetup() throws {
        try start()
        button("terminal-menu").tap()
        button("Commands").tap()
        let search = app.textFields["command-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5))
        search.tap()
        search.typeText("set up agents")
        button("Set up agents").tap()
        let agent = button("setup-codex")
        capture("Agent integrations")
        agent.tap()
        let review = button("review-agent-changes")
        if !review.isHittable { presentedContent().swipeUp() }
        capture("Review integration")
        review.tap()
        XCTAssertTrue(button("Set up Moonship").exists)
        button("Cancel").tap()
        XCTAssertTrue(button("review-agent-changes").exists)
    }

    func testDesktopTabs() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        let option = button("desktop-tabs")
        if !option.isHittable { presentedContent().swipeUp() }
        option.tap()
        button("desktop-connect").tap()
        let item = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'desktop-page-' AND label CONTAINS 'Orbit Studio'")
        ).firstMatch
        XCTAssertTrue(item.waitForExistence(timeout: 12), app.debugDescription)
        capture("Desktop tabs")
        item.tap()
        let picture = app.descendants(matching: .any)["desktop-picture"].firstMatch
        XCTAssertTrue(picture.waitForExistence(timeout: 8), app.debugDescription)
        capture("Desktop Chromium")
        picture.doubleTap()
        capture("Desktop zoom")
        button("desktop-fullscreen").tap()
        let restore = button("desktop-restore")
        XCTAssertFalse(app.buttons["desktop-options"].exists)
        XCTAssertTrue(picture.isHittable)
        capture("Desktop full screen", fold: false)
        restore.tap()
        picture.doubleTap()
        button("Page elements").tap()
        let title = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'desktop-node-' AND label CONTAINS 'Story title'")
        ).firstMatch
        XCTAssertTrue(app.navigationBars["Page elements"].waitForExistence(timeout: 8), app.debugDescription)
        button("desktop-elements-filter").tap()
        let filter = app.descendants(matching: .any)["desktop-elements-field"].firstMatch
        XCTAssertTrue(filter.waitForExistence(timeout: 4))
        filter.tap()
        filter.typeText("missing-xyz")
        button("desktop-elements-clear-search").tap()
        filter.tap()
        filter.typeText("Story title\n")
        XCTAssertTrue(title.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        capture("Desktop matched field")
        XCTAssertTrue(title.isHittable, app.debugDescription)
        title.tap()
        let entry = app.textFields["desktop-field-value"].firstMatch
        XCTAssertTrue(entry.waitForExistence(timeout: 5), app.debugDescription)
        entry.tap()
        entry.typeText("Last ferry")
        capture("Desktop field")
        let review = button("desktop-field-review")
        if !review.isHittable { presentedContent().swipeUp() }
        review.tap()
        let submit = app.alerts.buttons["Replace text"].firstMatch
        XCTAssertTrue(submit.waitForExistence(timeout: 5), app.debugDescription)
        capture("Desktop field review")
        submit.tap()
        XCTAssertTrue(entry.waitForNonExistence(timeout: 5))
        XCTAssertTrue(button("Mark up").wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)
        capture("Desktop filled")
        button("Page elements").tap()
        let link = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'desktop-node-' AND label CONTAINS 'Next story'")
        ).firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(filter.exists)
        if !link.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(link.isHittable, app.debugDescription)
        capture("Desktop elements")
        link.tap()
        button("Click").tap()
        XCTAssertTrue(button("Mark up").wait(for: \.isEnabled, toEqual: true, timeout: 10), app.debugDescription)
        capture("Desktop followed link")
        button("Mark up").tap()
        try markPicture("Desktop")
        XCTAssertTrue(button("Mark up").isEnabled)
        XCTAssertTrue(button("Page elements").isHittable)
    }

    func testPreviewThisSimulator() throws {
        try start()
        let device = try XCTUnwrap(ProcessInfo.processInfo.environment["SIMULATOR_UDID"])
        button("terminal-menu").tap()
        button("Simulators").tap()
        let row = app.descendants(matching: .any)["simulation-" + device].firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 12), app.debugDescription)
        if !row.isHittable { presentedContent().swipeUp() }
        row.tap()
        let image = app.descendants(matching: .any)["simulator-image"].firstMatch
        XCTAssertTrue(image.waitForExistence(timeout: 15), app.debugDescription)
        XCTAssertTrue(button("simulator-control").isEnabled)
        capture("Simulator preview")
        XCTAssertTrue(button("simulator-back").isHittable)
        let initial = image.frame
        button("simulator-fullscreen").tap()
        let restore = button("simulator-restore")
        XCTAssertTrue(restore.isHittable)
        XCTAssertFalse(app.buttons["simulator-control"].exists)
        XCTAssertGreaterThanOrEqual(image.frame.height, initial.height - 2)
        XCTAssertGreaterThanOrEqual(image.frame.width, initial.width - 2)
        XCTAssertTrue(
            image.frame.height > app.windows.firstMatch.frame.height * 0.8
                || image.frame.width > app.windows.firstMatch.frame.width * 0.8)
        capture("Full screen simulator")
        try moveControls(restore, over: image)
        restore.tap()
        image.tap()
        XCTAssertTrue(restore.waitForExistence(timeout: 4))
        image.tap()
        XCTAssertTrue(restore.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("simulator-control").isHittable)
        button("Mark up").tap()
        try markPicture("Simulator")
        XCTAssertTrue(image.waitForExistence(timeout: 6))
        XCTAssertTrue(button("simulator-back").isHittable)
    }

    private func tapWrappedAddress(direct: Bool) throws {
        if direct { try useDirectOnly() } else { try start() }
        let grid = try newTestTerminal()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        // Put the URL at the top of a clean viewport. Use the local test
        // website, never the network, the clipboard or a real browser.
        app.typeText(
            "printf '\\033[2J\\033[H  http://localhost:%s/\\n  ?week=w12&team=orange\\n  #plan.\\n' \"$(cat \"$HOME/preview-port\")\"\n"
        )
        button("keyboard").tap()
        let text = expectation(for: NSPredicate(format: "value CONTAINS '#plan.'"), evaluatedWith: grid)
        wait(for: [text], timeout: 5)
        capture("Wrapped address in terminal", fold: false)
        let value = app.staticTexts["link-address"].firstMatch
        func tap(_ y: CGFloat) throws -> String {
            grid.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: 32, dy: y)).tap()
            XCTAssertTrue(value.waitForExistence(timeout: 3), app.debugDescription)
            XCTAssertTrue(value.label.hasPrefix("http://localhost:"))
            XCTAssertTrue(value.label.hasSuffix("/?week=w12&team=orange#plan"), value.label)
            XCTAssertTrue(button("link-computer").isEnabled)
            XCTAssertTrue(button("link-here").isHittable)
            XCTAssertFalse(app.webViews.firstMatch.exists)
            return value.label
        }
        let original = try tap(10)
        capture("Link destination", fold: false)
        button("link-cancel").tap()
        XCTAssertTrue(value.waitForNonExistence(timeout: 3))
        XCTAssertTrue(grid.exists)
        XCTAssertEqual(try tap(22), original)
        button("link-computer").tap()
        XCTAssertTrue(value.waitForNonExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(grid.exists)
        XCTAssertFalse(app.webViews.firstMatch.exists)
        // Both test transports write only to the disposable fixture.
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText("printf 'opened='; cat \"$HOME/opened-link\"; echo\n")
        // The terminal's accessibility value separates physical rows. A
        // narrow viewport can break the fixture's reply inside the URL.
        let printed = ("opened=" + original).map { NSRegularExpression.escapedPattern(for: String($0)) }
            .joined(separator: #"\n?"#)
        let returned = NSPredicate(format: "value MATCHES %@", "(?s).*" + printed + ".*")
        wait(for: [expectation(for: returned, evaluatedWith: grid)], timeout: 6)
        button("keyboard").tap()
        XCTAssertEqual(try tap(34), original)
        button("link-here").tap()
        button("Open tunnel").tap()
        XCTAssertTrue(
            app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 10),
            app.debugDescription)
        button("Close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        endTestTerminal(grid)
    }

    func testSSHWrappedWebAddress() throws { try tapWrappedAddress(direct: false) }
    func testDirectWrappedWebAddress() throws { try tapWrappedAddress(direct: true) }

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
            dialog.buttons["Discard changes"].tap()
        }
        XCTAssertTrue(image.waitForNonExistence(timeout: 4))
    }

    func testBrowserOverSSH() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        capture("Preview via SSH")
        let link = app.webViews.links["Next story →"].firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 5))
        if !link.isHittable { app.webViews.firstMatch.swipeUp() }
        link.tap()
        XCTAssertTrue(app.webViews.staticTexts["After the last ferry"].firstMatch.waitForExistence(timeout: 6))
        button("page-options").tap()
        button("page-capture").tap()
        button("Capture and mark up").tap()
        try markPicture("Preview", resumable: true)
        XCTAssertTrue(app.webViews.staticTexts["After the last ferry"].firstMatch.waitForExistence(timeout: 6))
        button("page-options").tap()
        button("page-capture").tap()
        button("Resume mark up").tap()
        XCTAssertTrue(button("Undo").isEnabled)
        button("markup-note").tap()
        let note = app.textViews["markup-note-text"].firstMatch
        XCTAssertTrue(note.waitForExistence(timeout: 4))
        XCTAssertEqual(note.value as? String, "Check this section again")
        button("markup-note-done").tap()
        button("markup-close").tap()
    }

    func testReviewMarkupDelivery() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10))
        button("page-options").tap()
        button("page-capture").tap()
        button("Capture and mark up").tap()
        let image = app.images["markup-picture"].firstMatch
        XCTAssertTrue(image.waitForExistence(timeout: 6))
        button("markup-pin").tap()
        image.tap()
        capture("Markup pin", fold: false)
        button("markup-cover").tap()
        image.tap()
        let from = image.coordinate(withNormalizedOffset: .init(dx: 0.82, dy: 0.31))
        let to = image.coordinate(withNormalizedOffset: .init(dx: 0.15, dy: 0.22))
        from.press(forDuration: 0.12, thenDragTo: to)
        capture("Markup cover", fold: false)
        button("Undo").tap()
        XCTAssertTrue(button("Redo").isEnabled)
        button("Redo").tap()
        let undo = button("Undo")
        XCTAssertTrue(undo.isEnabled)
        let upload = button("markup-upload")
        upload.tap()
        let review = app.alerts["Upload to private folder?"].firstMatch
        XCTAssertTrue(review.waitForExistence(timeout: 5), app.debugDescription)
        let destination = review.staticTexts.allElementsBoundByIndex.map(\.label).joined(separator: " ")
        for part in ["Studio", "@127.0.0.1:", "~/.moonship-uploads", "Preview.png"] {
            XCTAssertTrue(destination.contains(part))
        }
        review.buttons["Cancel"].tap()
        XCTAssertTrue(review.waitForNonExistence(timeout: 5))
        XCTAssertTrue(undo.isEnabled)
        upload.tap()
        review.buttons["Upload"].tap()
        let saved = app.alerts["Preview uploaded"].firstMatch
        XCTAssertTrue(saved.waitForExistence(timeout: 8), app.debugDescription)
        let path = try XCTUnwrap(
            saved.staticTexts.allElementsBoundByIndex.map(\.label).first { $0.hasSuffix("-Preview.png") })
        XCTAssertTrue(path.contains("/.moonship-check.") && path.contains("/.moonship-uploads/"))
        saved.buttons["Done"].tap()
        XCTAssertTrue(saved.waitForNonExistence(timeout: 5))
        button("markup-share").tap()
        let share = app.otherElements["ActivityListView"].firstMatch
        XCTAssertTrue(share.waitForExistence(timeout: 6), app.debugDescription)
        // A transient accessibility entry can precede the actual system sheet.
        // Wait until its content is visible before interacting with it.
        let copy = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier == 'com.apple.UIKit.activity.CopyToPasteboard' OR label == 'Copy'")
        ).firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 6), app.debugDescription)
        let outside = app.otherElements["PopoverDismissRegion"].firstMatch
        if outside.exists {
            // iOS can anchor the activity list on either side of the button.
            let background = outside.frame
            let list = share.frame
            let edge: CGFloat = list.midY < background.midY ? 0.88 : 0.12
            outside.coordinate(withNormalizedOffset: .init(dx: 0.22, dy: edge)).tap()
        } else {
            share.swipeDown()
        }
        XCTAssertTrue(share.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(undo.isEnabled)
        button("markup-close").tap()
        XCTAssertTrue(first.waitForExistence(timeout: 6))
    }

    func testSaveAndRestoreTabs() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let page = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(page.waitForExistence(timeout: 10), app.debugDescription)
        button("page-options").tap()
        button("page-tabs").tap()
        button("Tab groups").tap()
        let field = app.textFields["tab-group-name"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        field.typeText("Studio")
        button("save-tab-group").tap()
        button("open-tab-group").tap()
        let openGroup = button("Open group")
        capture("Confirm tab group")
        openGroup.tap()
        let close = app.buttons.matching(identifier: "close-browser-tab")
        let select = app.buttons.matching(identifier: "select-browser-tab")
        XCTAssertTrue(close.firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertTrue(page.waitForExistence(timeout: 10))
        capture("Restored tabs")
        XCTAssertEqual(close.count, 2, app.debugDescription)
        XCTAssertEqual(select.count, 2)
        XCTAssertTrue(select.element(boundBy: 1).isSelected)
        button("page-options").tap()
        let tabs = button("page-tabs")
        XCTAssertTrue(tabs.isHittable)
        // UIKit may dismiss the native menu when it changes displays.
        // The selected page, ordering and the menu action must survive.
        if capture("Page options"), !tabs.exists {
            XCTAssertTrue(page.exists)
            XCTAssertEqual(select.count, 2)
            XCTAssertTrue(select.element(boundBy: 1).isSelected)
            button("page-options").tap()
        }
        button("page-tabs").tap()
        button("Move tab left").tap()
        XCTAssertTrue(select.element(boundBy: 0).wait(for: \.isSelected, toEqual: true, timeout: 4))
        XCTAssertEqual(select.count, 2)
        capture("Reordered tabs")
        close.element(boundBy: 0).tap()
        XCTAssertTrue(close.firstMatch.waitForNonExistence(timeout: 4))
        XCTAssertTrue(page.waitForExistence(timeout: 5))
    }

    func testPageMovie() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        button("page-options").tap()
        button("page-capture").tap()
        button("Record page").tap()
        XCTAssertTrue(button("stop-recording").exists)
        capture("Recording")
        app.webViews.firstMatch.swipeUp()
        button("stop-recording").tap()
        let remove = button("Discard recording")
        XCTAssertTrue(remove.isEnabled)
        capture("Page recording")
        let upload = button("movie-upload")
        XCTAssertTrue(upload.isEnabled)
        upload.tap()
        let review = app.alerts["Upload to private folder?"].firstMatch
        XCTAssertTrue(review.waitForExistence(timeout: 6))
        let destination = review.staticTexts.allElementsBoundByIndex.map(\.label).joined(separator: " ")
        XCTAssertTrue(destination.contains("Preview.mp4") && destination.contains("Studio"))
        review.buttons["Cancel"].tap()
        XCTAssertTrue(review.waitForNonExistence(timeout: 4))
        XCTAssertTrue(remove.isEnabled)
        upload.tap()
        review.buttons["Upload"].tap()
        let receipt = app.alerts["Preview uploaded"].firstMatch
        XCTAssertTrue(receipt.waitForExistence(timeout: 8))
        XCTAssertTrue(receipt.staticTexts.allElementsBoundByIndex.contains { $0.label.hasSuffix("-Preview.mp4") })
        receipt.buttons["Done"].tap()
        XCTAssertTrue(receipt.waitForNonExistence(timeout: 4))
        remove.tap()
        button("page-options").tap()
        button("page-capture").tap()
        XCTAssertFalse(app.buttons["Review recording"].firstMatch.exists)
        XCTAssertTrue(button("Record page").exists)
    }

    private func openProjectFile(_ path: String, query: String) throws -> XCUIElement {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1" else {
            throw XCTSkip("Run with the isolated project files fixture.")
        }
        button("terminal-menu").tap()
        visibleButton("project-open").tap()
        let search = app.textFields["project-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 8), app.debugDescription)
        capture("Project files")
        search.tap()
        search.typeText(query)
        let file = app.buttons["project-file-" + path].firstMatch
        XCTAssertTrue(file.wait(for: \.isEnabled, toEqual: true, timeout: 5), app.debugDescription)
        capture("Project file matches")
        file.tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 8), app.debugDescription)
        return source
    }

    func testFileTabsKeepUnsavedWorkWithoutSendingTextToTheTerminal() throws {
        let wide = UIDevice.current.userInterfaceIdiom == .pad
        if wide { XCUIDevice.shared.orientation = .landscapeLeft }
        defer { if wide { XCUIDevice.shared.orientation = .portrait } }
        try startProjectFixture()
        let source = app.textViews["source-editor"].firstMatch
        func open(_ path: String) -> XCUIElement {
            if wide {
                button("inspector-file-" + path).tap()
            } else {
                button("workspace-files").tap()
                button("project-file-" + path).tap()
            }
            let tab = button("workspace-file-" + path)
            XCTAssertTrue(tab.wait(for: \.isSelected, toEqual: true, timeout: 4))
            XCTAssertTrue(source.waitForExistence(timeout: 5))
            XCTAssertFalse(app.buttons["keyboard"].exists)
            XCTAssertFalse(app.textViews["terminal-input"].exists)
            return tab
        }
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        // Guide changes on the baseline branch. The working file is
        // independent so saving it doesn't block a later branch switch.
        let working = open("Window.swift")
        source.tap()
        source.typeText("// Keep this local ")
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("Keep this local"))
        XCTAssertTrue(button("project-save").isEnabled)
        capture("Work on a project file", fold: false, fullDisplay: wide)
        button("project-hide").tap()
        let guide = open("Guide.md")
        XCTAssertFalse(working.isSelected)
        XCTAssertTrue((source.value as? String)?.contains("Review together") == true)
        XCTAssertFalse(button("project-save").isEnabled)
        capture("Two open files and working terminals", fold: false, fullDisplay: wide)
        let tabs = app.scrollViews["workspace-tabs"].firstMatch
        // A gesture from the screen's leading edge returns to Projects.
        if !wide { working.swipeRight() }
        capture("Scroll across project work", fold: false, fullDisplay: wide)
        let home = button("workspace-tab-1")
        home.tap()
        XCTAssertTrue(button("keyboard").isHittable)
        XCTAssertTrue(source.waitForNonExistence(timeout: 4))
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
        if !wide { tabs.swipeLeft() }
        working.tap()
        XCTAssertTrue(source.waitForExistence(timeout: 4))
        XCTAssertEqual(source.value as? String, edited)
        XCTAssertTrue(button("project-save").isEnabled)
        capture("Return to unsaved work", fold: false, fullDisplay: wide)
        button("close-workspace-file").tap()
        XCTAssertTrue(working.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("workspace-tab-1").isSelected)
        XCTAssertTrue(guide.exists)
        _ = open("Window.swift")
        XCTAssertEqual(source.value as? String, edited)
        button("project-save").tap()
        XCTAssertTrue(button("project-save").wait(for: \.isEnabled, toEqual: false, timeout: 4))
    }

    func testProjectFilesSearchEditAndAsk() throws {
        try start()
        let source = try openProjectFile("Sources/Views/Orbit.swift", query: "orb:3")
        let position = app.staticTexts["project-position"].firstMatch
        XCTAssertTrue(position.wait(for: \.label, toEqual: "Ln 3, Col 1", timeout: 4), app.debugDescription)
        capture("Project source")
        let original = try XCTUnwrap(source.value as? String)
        source.tap()
        source.typeText(" // local")
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("// local") && original != edited)
        let save = button("project-save")
        XCTAssertTrue(save.isEnabled, app.debugDescription)
        capture("Project edited")
        save.tap()
        XCTAssertTrue(save.wait(for: \.isEnabled, toEqual: false, timeout: 5), app.debugDescription)
        XCTAssertTrue(app.staticTexts["project-unsaved"].waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(source.value as? String, edited)
        source.tap()
        source.typeText(" new")
        button("project-ask").tap()
        let agent = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(agent.waitForExistence(timeout: 6), app.debugDescription)
        let question = try XCTUnwrap(agent.value as? String)
        XCTAssertTrue(question.contains("Unsaved draft · Sources/Views/Orbit.swift:") && question.contains("new"))
        capture("Ask about source")
    }

    func testClosingATerminalIdentifiesItsUnsavedFileDrafts() throws {
        try startProjectFixture()
        button("workspace-files").tap()
        button("project-file-Guide.md").tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 5))
        source.tap()
        source.typeText("Important change ")
        button("close-workspace-file").tap()
        button("active-close-terminal").tap()
        let warning = app.staticTexts["closing-file-warning"].firstMatch
        XCTAssertTrue(warning.waitForExistence(timeout: 4))
        XCTAssertTrue(app.staticTexts["Guide.md"].firstMatch.exists)
        capture("Review drafts before ending a terminal", fold: false)
        button("cancel-close").tap()
        button("workspace-files").tap()
        button("project-file-Guide.md").tap()
        XCTAssertTrue(source.waitForExistence(timeout: 5))
        XCTAssertTrue((source.value as? String)?.contains("Important change") == true)
    }

    func testProjectFilesTurkishAccessibility() throws {
        try start(turkish: true, large: true)
        let source = try openProjectFile("Docs/İçerik.md", query: "icerik")
        XCTAssertTrue(source.isHittable)
        source.tap()
        source.typeText("Taslak")
        XCTAssertTrue(button("project-save").isHittable, app.debugDescription)
        let ask = button("project-ask")
        let hide = button("project-hide")
        let undo = button("project-undo")
        XCTAssertTrue(ask.isHittable && hide.isHittable && undo.isHittable, app.debugDescription)
        XCTAssertLessThanOrEqual(ask.frame.maxX, hide.frame.minX, app.debugDescription)
        XCTAssertLessThanOrEqual(undo.frame.maxX, ask.frame.minX, app.debugDescription)
        XCTAssertGreaterThanOrEqual(ask.frame.width, 44)
        XCTAssertGreaterThanOrEqual(ask.frame.height, 44)
        capture("Project Turkish draft")
        button("project-ask").tap()
        let agent = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(agent.waitForExistence(timeout: 5), app.debugDescription)
        let question = try XCTUnwrap(agent.value as? String)
        XCTAssertTrue(question.contains("Taslak") && question.contains("Docs/İçerik.md:1"))
    }

    func testProjectFilesOverDirect() throws {
        try useDirectOnly()
        let source = try openProjectFile("Field.txt", query: "fiel")
        XCTAssertEqual(source.value as? String, "The first line\nThe second line\n")
        source.tap()
        source.typeText("Direct ")
        let expected = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(expected.contains("Direct"))
        button("project-hide").tap()
        let save = button("project-save")
        save.tap()
        XCTAssertTrue(save.wait(for: \.isEnabled, toEqual: false, timeout: 5))
        button("project-editor-actions").tap()
        button("project-check-menu").tap()
        XCTAssertTrue(
            app.staticTexts["Checked against the computer."].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(source.value as? String, expected)
        capture("Direct project file")
    }

    func testProjectFileConflictDoesNotOverwriteOrLoseEdits() throws {
        try start()
        let source = try openProjectFile("Conflict.txt", query: "conf")
        source.tap()
        source.typeText("local edit ")
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("local edit"))
        button("project-hide").tap()
        capture("Other writer")
        button("project-save").tap()
        let check = button("project-check")
        XCTAssertTrue(check.isHittable, app.debugDescription)
        XCTAssertEqual(source.value as? String, edited)
        capture("Project conflict")
        check.tap()
        let disk = app.textViews["project-disk"].firstMatch
        XCTAssertTrue(disk.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(disk.value as? String, "Edited on the computer\n")
        capture("Project comparison")
        button("project-keep").tap()
        XCTAssertTrue(source.waitForExistence(timeout: 5))
        XCTAssertEqual(source.value as? String, edited)
        XCTAssertTrue(button("project-save").isEnabled)
        button("project-save").tap()
        XCTAssertTrue(button("project-save").wait(for: \.isEnabled, toEqual: false, timeout: 5), app.debugDescription)
        button("project-editor-actions").tap()
        button("project-check-menu").tap()
        XCTAssertTrue(
            app.staticTexts["Checked against the computer."].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(source.value as? String, edited)
    }

    func testWorkingSourceFromPatch() throws {
        try start()
        button("terminal-menu").tap()
        button("Changes").tap()
        let file = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Window.swift'"))
            .firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 8), app.debugDescription)
        file.tap()
        let addition = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'diff-row-' AND label CONTAINS 'Moonship Duo'")
        ).firstMatch
        XCTAssertTrue(addition.waitForExistence(timeout: 6), app.debugDescription)
        addition.tap()
        let open = button("patch-open-file")
        XCTAssertTrue(open.isHittable, app.debugDescription)
        capture("Open from a change")
        open.tap()
        let source = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(source.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(source.value as? String, "let title = \"Moonship Duo\"\n")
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
        button("terminal-menu").tap()
        button("Files").tap()
        let slug = "notes-" + String(UUID().uuidString.lowercased().prefix(6)) + ".txt"
        let starter = app.descendants(matching: .any).matching(NSPredicate(format: "label CONTAINS 'Window.swift'"))
            .firstMatch
        XCTAssertTrue(starter.waitForExistence(timeout: 6), app.debugDescription)
        button("File options").tap()
        button("New text file").tap()
        let name = app.textFields["source-name"]
        XCTAssertTrue(name.waitForExistence(timeout: 4), app.debugDescription)
        name.tap()
        name.typeText(slug)
        let source = app.textViews["source-editor"]
        XCTAssertTrue(source.waitForExistence(timeout: 4))
        source.tap()
        source.typeText("A clean build\n")
        button("source-save").tap()
        let file = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", slug)).firstMatch
        XCTAssertTrue(file.waitForExistence(timeout: 6), app.debugDescription)
        file.press(forDuration: 1)
        button("Edit as text").tap()
        XCTAssertTrue(source.waitForExistence(timeout: 4))
        XCTAssertEqual(source.value as? String, "A clean build\n")
        source.tap()
        source.typeText("Duo changes")
        let edited = try XCTUnwrap(source.value as? String)
        XCTAssertTrue(edited.contains("Duo changes"))
        capture("Edit source")
        button("Close").tap()
        XCTAssertTrue(button("resume-file").exists)
        capture("File draft")
        button("resume-file").tap()
        XCTAssertTrue(source.waitForExistence(timeout: 4))
        XCTAssertEqual(source.value as? String, edited)
        button("source-save").tap()
        button("Save changes").tap()
        XCTAssertTrue(source.waitForNonExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(file.waitForExistence(timeout: 6))
        file.press(forDuration: 1)
        button("Edit as text").tap()
        XCTAssertTrue(source.waitForExistence(timeout: 4))
        XCTAssertEqual(source.value as? String, edited)
        button("Close").tap()
        XCTAssertFalse(app.buttons["resume-file"].exists)
    }

    func testInvalidPortsDoNotStartATunnel() throws {
        try start()
        button("terminal-menu").tap()
        button("Commands").tap()
        button("Port forwarding").tap()
        let remote = app.textFields["forward-remote"].firstMatch
        XCTAssertTrue(remote.waitForExistence(timeout: 4))
        remote.tap()
        remote.typeText("70000")
        XCTAssertTrue(app.staticTexts["forward-invalid-remote"].waitForExistence(timeout: 3))
        let action = button("forward-start")
        XCTAssertFalse(action.isEnabled)
        button("forward-hide-keyboard").tap()
        let local = app.textFields["forward-local"].firstMatch
        local.tap()
        local.typeText("80")
        XCTAssertTrue(app.staticTexts["forward-invalid-local"].waitForExistence(timeout: 3))
        XCTAssertFalse(action.isEnabled)
        XCTAssertFalse(app.buttons["forward-copy"].exists)
        capture("Invalid tunnel ports")
    }

    func testWorkspaceServersAndPortsUseTheActiveComputer() throws {
        try start()
        button("terminal-menu").tap()
        let servers = button("workspace-servers")
        XCTAssertTrue(servers.isHittable)
        XCTAssertEqual(servers.label, "Development servers")
        capture("Workspace tools", fold: false, fullDisplay: true)
        servers.tap()
        XCTAssertTrue(button("running-server").label.contains("Python"))
        button("Close").tap()
        button("terminal-menu").tap()
        let ports = button("workspace-ports")
        XCTAssertEqual(ports.label, "Port forwarding")
        ports.tap()
        XCTAssertFalse(button("forward-start").isEnabled)
        XCTAssertTrue(app.staticTexts["Studio"].exists)
        XCTAssertTrue(app.textFields["forward-remote"].isHittable)
        button("Close").tap()
        XCTAssertTrue(button("terminal-menu").isHittable)
    }

    func testFindServersFromCommands() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        let field = app.textFields["command-search"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.typeText("localhost\n")
        XCTAssertTrue(button("running-server").label.contains("Python"))
        button("Close").tap()
        XCTAssertTrue(button("terminal-menu").isHittable)
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.typeText("tailscale\n")
        XCTAssertTrue(app.navigationBars["Find computers"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button("lan-discover").exists)
    }

    func testReturnToPreviewFromPorts() throws {
        try start()
        // Connect before entering WebKit. On a dual-display simulator
        // attaching a keyboard after a full-screen preview can send the
        // first chord to SpringBoard before the app receives any keys.
        connectSimulatedKeyboard()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let link = app.webViews.links["Next story →"].firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 10), app.debugDescription)
        if !link.isHittable { app.webViews.firstMatch.swipeUp() }
        link.tap()
        let story = app.webViews.staticTexts["After the last ferry"].firstMatch
        XCTAssertTrue(story.waitForExistence(timeout: 8))
        button("browser-close").tap()
        button("terminal-overview").tap()
        let other = app.staticTexts["Review"].firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 4))
        other.tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Review"))

        func ports() {
            connectSimulatedKeyboard()
            app.typeKey("p", modifierFlags: [.command, .shift])
            let search = app.textFields["command-search"].firstMatch
            XCTAssertTrue(search.waitForExistence(timeout: 5), app.debugDescription)
            search.typeText("forwarded ports\n")
            XCTAssertTrue(app.navigationBars["Forwarded ports"].waitForExistence(timeout: 5), app.debugDescription)
        }

        ports()
        let tab = button("preview-port-tab")
        XCTAssertTrue(tab.isHittable)
        XCTAssertFalse(app.buttons["forward-close-listed"].exists)
        capture("Open preview ports", fold: false)
        button("ports-filter").tap()
        let filter = app.descendants(matching: .any)["ports-field"].firstMatch
        XCTAssertTrue(filter.waitForExistence(timeout: 4))
        filter.typeText("studio moonship orbit\n")
        XCTAssertTrue(tab.wait(for: \.isHittable, toEqual: true, timeout: 4))
        XCTAssertEqual(button("ports-filter").label, "Close search")
        button("ports-filter").tap()
        XCTAssertTrue(filter.waitForNonExistence(timeout: 4))
        button("preview-port-copy").tap()
        XCTAssertEqual(button("preview-port-copy").label, "Copied")
        button("preview-port-close").tap()
        let alert = app.alerts["Close this preview?"].firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        alert.buttons["Cancel"].tap()
        tab.tap()
        XCTAssertTrue(story.waitForExistence(timeout: 6))
        XCTAssertFalse(app.buttons["Open tunnel"].exists)
        button("browser-close").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        ports()
        button("preview-port-close").tap()
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        alert.buttons["Close tab"].tap()
        XCTAssertTrue(app.staticTexts["No forwarded ports"].waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(app.buttons["ports-filter"].exists)
        button("Close").tap()
        XCTAssertTrue(button("terminal-menu").isHittable)
    }

    func testPreviewPortsInLargeTurkishText() throws {
        try start(turkish: true, large: true)
        button("terminal-menu").tap()
        visibleButton("Tarayıcı").tap()
        visibleButton("browser-bookmark").tap()
        button("Tüneli aç").tap()
        XCTAssertTrue(app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 10))
        button("browser-close").tap()
        button("terminal-menu").tap()
        visibleButton("Bilgisayarlar").tap()
        visibleButton("computer-forwards").tap()
        let tab = visibleButton("preview-port-tab")
        let copy = visibleButton("preview-port-copy")
        let close = visibleButton("preview-port-close")
        XCTAssertGreaterThanOrEqual(copy.frame.width, 44)
        XCTAssertGreaterThanOrEqual(close.frame.height, 44)
        XCTAssertGreaterThanOrEqual(copy.frame.minY, tab.frame.maxY)
        XCTAssertGreaterThanOrEqual(close.frame.minX, copy.frame.maxX)
        capture("Preview ports AX TR", fold: false)
        copy.tap()
        XCTAssertEqual(button("preview-port-copy").label, "Kopyalandı")
        tab.tap()
        XCTAssertTrue(app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 6))
    }

    func testManageOnlyListedPorts() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        XCTAssertTrue(app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 10))
        button("browser-close").tap()
        button("terminal-menu").tap()
        button("Commands").tap()
        button("Port forwarding").tap()
        let field = app.textFields["forward-remote"].firstMatch
        for (index, port) in ["3000", "3010", "8080"].enumerated() {
            if !field.isHittable { presentedContent().swipeUp() }
            XCTAssertTrue(field.waitForExistence(timeout: 4))
            field.tap()
            field.typeText(port)
            button("forward-start").tap()
            let local = app.buttons.matching(identifier: "forward-copy").element(boundBy: index)
            XCTAssertTrue(local.waitForExistence(timeout: 5), app.debugDescription)
        }
        button("Close").tap()
        XCTAssertTrue(button("terminal-menu").isHittable)
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        let search = app.textFields["command-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5))
        search.typeText("close port\n")
        XCTAssertTrue(app.navigationBars["Forwarded ports"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(button("preview-port-tab").isHittable)
        capture("Forwarded ports", fold: false)
        button("ports-filter").tap()
        let filter = app.descendants(matching: .any)["ports-field"].firstMatch
        XCTAssertTrue(filter.waitForExistence(timeout: 4))
        filter.typeText("studio remote:30\n")
        XCTAssertTrue(app.staticTexts["Remote port 3000"].waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(app.staticTexts["Remote port 8080"].exists)
        XCTAssertFalse(app.buttons["preview-port-tab"].exists)
        XCTAssertEqual(visibleButton("forward-close-listed").label, "Close 2 ports")
        visibleButton("forward-close-listed").tap()
        let alert = app.alerts["Close these ports?"].firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 5), app.debugDescription)
        capture("Review listed ports", fold: false)
        XCTAssertFalse(alert.staticTexts.matching(NSPredicate(format: "label CONTAINS '→ 8080'")).firstMatch.exists)
        alert.buttons["Cancel"].tap()
        XCTAssertEqual(app.buttons.matching(identifier: "forward-copy").count, 2)
        visibleButton("forward-close-listed").tap()
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        alert.buttons["Close ports"].tap()
        visibleButton("ports-clear-search").tap()
        XCTAssertTrue(app.staticTexts["Remote port 8080"].waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertEqual(app.buttons.matching(identifier: "forward-copy").count, 1)
        visibleButton("forward-close").tap()
        XCTAssertFalse(app.buttons["forward-copy"].exists)
        button("preview-port-tab").tap()
        XCTAssertTrue(app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 6))
        XCTAssertFalse(app.buttons["Open tunnel"].exists)
    }

    func testForwardPort() throws {
        try start()
        button("terminal-menu").tap()
        button("Commands").tap()
        button("Port forwarding").tap()
        let field = app.textFields["forward-remote"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.tap()
        field.typeText("3000")
        let start = button("forward-start")
        XCTAssertTrue(start.isEnabled && start.isHittable)
        capture("Forward over keyboard")
        start.tap()
        XCTAssertTrue(button("forward-copy").exists)
        capture("Local port")
        let close = button("forward-close")
        close.tap()
        XCTAssertTrue(close.waitForNonExistence(timeout: 3))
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

    func testConnectionEditorSurvivesInterruption() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        button("add-first-computer").tap()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 4))
        address.tap()
        address.typeText("workstation.local")
        backgroundAndReturn()
        waitForValue("workstation.local", of: address)
        XCTAssertFalse(button("save-computer").isEnabled)
        button("Cancel").tap()
        XCTAssertTrue(button("add-first-computer").isHittable)
    }

    func testReturnToDraftInSelectedTerminal() throws {
        try start()
        button("terminal-overview").tap()
        // The same name also appears on a workspace tab behind the sheet.
        let review = button("overview-terminal-3")
        XCTAssertTrue(review.isHittable)
        review.tap()
        let title = button("terminal-overview")
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 4), title.label)
        button("compose").tap()
        let field = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        let draft = "Review after leaving the app"
        field.typeText(draft)
        for _ in 0..<2 {
            backgroundAndReturn()
            XCTAssertTrue(field.waitForExistence(timeout: 6))
            waitForValue(draft, of: field)
            field.tap()
        }
        capture("Return to draft")
        button("Close").tap()
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 4), title.label)
        let grid = app.descendants(matching: .any)["terminal-canvas-3"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let body = try XCTUnwrap(grid.value as? String)
        XCTAssertFalse(body.contains(draft))
        button("terminal-overview").tap()
        let first = button("overview-terminal-1")
        XCTAssertTrue(first.isHittable)
        first.tap()
    }

    func testCommitOnlyAfterReviewingTheMessageBranchAndStagedFiles() throws {
        let fixture = ProcessInfo.processInfo.environment["MS_TEST_COMMIT"]
        let wide = UIDevice.current.userInterfaceIdiom == .pad
        if wide { XCUIDevice.shared.orientation = .landscapeLeft }
        defer { if wide { XCUIDevice.shared.orientation = .portrait } }
        try startProjectFixture()
        if wide {
            button("inspector-changes").tap()
        } else {
            button("terminal-menu").tap()
            button("Changes").tap()
        }
        let begin = button("commit-open")
        begin.tap()
        if fixture == "legacy" {
            let issue = app.staticTexts["commit-issue"].firstMatch
            XCTAssertTrue(issue.waitForExistence(timeout: 5))
            XCTAssertTrue(issue.label.contains("Update Moonship"), issue.label)
            XCTAssertFalse(app.buttons["commit-confirm"].exists)
            capture("Update to commit", fold: false)
            button("commit-cancel").tap()
            XCTAssertTrue(button("review-history").isEnabled)
            return
        }
        let review = button("commit-review")
        XCTAssertFalse(review.isEnabled)
        XCTAssertFalse(app.buttons["commit-confirm"].exists)
        let field = app.descendants(matching: .any)["commit-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        let message = "Name the project window"
        field.typeText(message)
        XCTAssertTrue(review.isHittable)
        capture("Write a commit message", fold: false, fullDisplay: wide)
        review.tap()
        let confirm = button("commit-confirm")
        XCTAssertTrue(confirm.isHittable)
        for name in [message, "main", "Window.swift"] {
            XCTAssertTrue(app.staticTexts[name].firstMatch.waitForExistence(timeout: 5))
        }
        XCTAssertTrue(app.staticTexts["commit-hooks"].exists)
        capture("Confirm only staged files", fold: false)
        button("commit-edit").tap()
        XCTAssertTrue(review.waitForExistence(timeout: 5))
        XCTAssertEqual(field.value as? String, message)
        review.tap()
        confirm.tap()
        if fixture == "rejected" {
            let issue = app.staticTexts["commit-issue"].firstMatch
            XCTAssertTrue(issue.waitForExistence(timeout: 10))
            XCTAssertTrue(issue.label.contains("History"))
            XCTAssertFalse(app.buttons["commit-confirm"].exists || app.buttons["commit-refresh"].exists)
            XCTAssertTrue(app.staticTexts[message].exists)
            capture("Check History before trying again", fold: false)
            button("commit-history").tap()
            XCTAssertTrue(app.navigationBars["History"].waitForExistence(timeout: 6))
            XCTAssertFalse(app.buttons.matching(NSPredicate(format: "label CONTAINS %@", message)).firstMatch.exists)
            return
        }
        let success = app.staticTexts["commit-success"].firstMatch
        XCTAssertTrue(success.waitForExistence(timeout: 10))
        XCTAssertTrue(begin.waitForNonExistence(timeout: 5))
        capture("Unstaged changes stay visible", fold: false, fullDisplay: wide)
        if wide {
            XCTAssertTrue(button("inspector-working-Window.swift").isHittable)
            XCTAssertFalse(app.buttons["inspector-staged-Window.swift"].exists)
            button("inspector-review").tap()
        }
        button("review-history").tap()
        let record = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", message)).firstMatch
        XCTAssertTrue(record.waitForExistence(timeout: 5))
        capture("Committed message in History", fold: false)
    }

    func testFindInFilesChangesAndFloatingTerminals() throws {
        try start()
        let file = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Window.swift'")).firstMatch
        for (title, id, query) in [
            ("Files", "file", "window"), ("Changes", "changes", "window"), ("floating-picker", "floating", "review"),
        ] {
            button("terminal-menu").tap()
            button(title).tap()
            let result = id == "floating" ? app.buttons["float-3"].firstMatch : file
            XCTAssertTrue(result.waitForExistence(timeout: 8), app.debugDescription)
            connectSimulatedKeyboard()
            app.typeKey("f", modifierFlags: .command)
            let field = app.descendants(matching: .any)[id + "-field"].firstMatch
            XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
            field.typeText("missing-no-match")
            let clear = button(id + "-clear-search")
            XCTAssertTrue(clear.isHittable, app.debugDescription)
            XCTAssertFalse(result.exists)
            if id == "changes" { capture("No matching changes", fold: false) }
            clear.tap()
            XCTAssertTrue(result.waitForExistence(timeout: 4))
            field.tap()
            field.typeText(query + "\n")
            XCTAssertTrue(result.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
            button(id + "-filter").tap()
            XCTAssertTrue(field.waitForNonExistence(timeout: 4))
            button("Close").tap()
            XCTAssertTrue(button("terminal-menu").isHittable)
        }
    }

    func testFloatingTerminal() throws {
        try start()
        button("terminal-menu").tap()
        button("floating-picker").tap()
        button("float-3").tap()
        let swap = button("swap-floating")
        XCTAssertTrue(swap.isHittable)
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        XCTAssertTrue(swap.label.contains("Swap"))
        let title = app.descendants(matching: .any)["floating-title"].firstMatch
        XCTAssertTrue(title.waitForExistence(timeout: 4))
        XCTAssertTrue(title.label.contains("Review"))
        capture("Floating terminal")
        let bounds = app.frame
        let origin = title.frame.midY
        let offset = title.coordinate(withNormalizedOffset: .init(dx: 0.65, dy: 0.48))
        let end = app.coordinate(withNormalizedOffset: .init(dx: 0.23, dy: 0.68))
        offset.press(forDuration: 0.14, thenDragTo: end)
        XCTAssertTrue(title.wait(for: \.isHittable, toEqual: true, timeout: 3))
        XCTAssertGreaterThan(title.frame.midY, origin + 10)
        XCTAssertTrue(bounds.contains(title.frame))
        button("minimize-floating").tap()
        XCTAssertTrue(swap.waitForNonExistence(timeout: 4))
        capture("Minimized terminal")
        button("minimize-floating").tap()
        button("swap-floating").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Review"))
        XCTAssertTrue(title.label.contains("Moonship"))
        button("swap-floating").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        button("stop-floating").tap()
        XCTAssertTrue(title.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("keyboard").isEnabled)
    }

    func testSavedComputersWithSimilarNames() throws {
        try startWithSavedComputers(large: false)
        capture("Saved computers", fold: false)
        let filter = button("computers-filter")
        filter.tap()
        let field = app.descendants(matching: .any)["computers-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.typeText("missing")
        XCTAssertTrue(app.staticTexts["No matching computers"].waitForExistence(timeout: 4))
        button("computers-clear").tap()
        field.typeText("build atlas 2244\n")
        let account = "build@atlas.local:2244"
        let host = app.staticTexts.matching(NSPredicate(format: "value CONTAINS '2244'")).firstMatch
        XCTAssertTrue(host.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.staticTexts.matching(NSPredicate(format: "value CONTAINS '2233'")).firstMatch.exists)
        capture("Saved computer search", fold: false)
        let options = button("Computer options")
        options.tap()
        XCTAssertTrue(app.buttons["direct-settings"].firstMatch.waitForExistence(timeout: 5))
        capture("Saved computer controls", fold: false)
        button("Connect").tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(app.staticTexts[account].exists, app.debugDescription)
        capture("Saved computer sign in", fold: false)
    }

    func testSavedComputerSearchShortcutsStayInsideComputers() throws {
        try startWithSavedComputers(large: false)
        connectSimulatedKeyboard()
        app.typeKey("f", modifierFlags: .command)
        let field = app.descendants(matching: .any)["computers-field"].firstMatch
        guard field.waitForExistence(timeout: 4) else {
            capture("Computers shortcut")
            return XCTFail(app.debugDescription)
        }
        field.typeText("offline 2244")
        let host = app.staticTexts.matching(NSPredicate(format: "value CONTAINS '2244'")).firstMatch
        XCTAssertTrue(host.waitForExistence(timeout: 4), app.debugDescription)
        app.typeKey("f", modifierFlags: .command)
        XCTAssertTrue(field.exists)
        XCTAssertEqual(field.value as? String, "offline 2244")
        field.typeText("connected")
        XCTAssertTrue(
            app.staticTexts["Connected • Moonship"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(host.exists)
        button("computers-filter").tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(app.navigationBars["Computers"].exists, app.debugDescription)
        XCTAssertTrue(host.waitForExistence(timeout: 4))
        button("Close").tap()
        XCTAssertTrue(app.navigationBars["Computers"].waitForNonExistence(timeout: 5))
    }

    func testSavedComputerLargeText() throws {
        try startWithSavedComputers(large: true)
        capture("Saved computers AX TR", fold: false)
        button("computers-filter").tap()
        let field = app.descendants(matching: .any)["computers-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.typeText("istanbul 2244\n")
        let connect = visibleButton("Bağlan")
        capture("Saved computer AX TR", fold: false)
        XCTAssertGreaterThanOrEqual(connect.frame.height, 48)
        connect.tap()
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        capture("Saved computer sign in AX TR", fold: false)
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
        app.launch()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars[large ? "Bilgisayarlar" : "Computers"].waitForExistence(timeout: 5))
    }

    func testSavedComputerQuickActions() throws { try checkSavedComputer(turkish: false) }

    func testSavedComputerQuickActionsInTurkish() throws { try checkSavedComputer(turkish: true) }

    private func checkSavedComputer(turkish: Bool) throws {
        try start(turkish: turkish)
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        let title = app.navigationBars[turkish ? "Bilgisayarlar" : "Computers"]
        XCTAssertTrue(title.waitForExistence(timeout: 5))
        let suffix = turkish ? " TR" : ""
        capture("Saved computer" + suffix, fold: false)
        let disconnect = visibleButton(turkish ? "Bağlantıyı kes" : "Disconnect")
        disconnect.tap()
        let connect = app.buttons[turkish ? "Bağlan" : "Connect"].firstMatch
        XCTAssertTrue(connect.waitForExistence(timeout: 5), app.debugDescription)
        button(turkish ? "Kapat" : "Close").tap()
        XCTAssertTrue(title.waitForNonExistence(timeout: 5))
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(title.waitForExistence(timeout: 5))
        capture("Connect again" + suffix, fold: false)
        for action in [connect, app.buttons["computer-pair"].firstMatch, app.buttons["discover-computers"].firstMatch] {
            XCTAssertTrue(action.wait(for: \.isHittable, toEqual: true, timeout: 3), action.description)
            XCTAssertGreaterThanOrEqual(action.frame.height, 44)
        }
        connect.tap()
        // The fixture signs in once without saving its SSH identity.
        // Connecting after a deliberate disconnect must present the form.
        XCTAssertTrue(app.secureTextFields["ssh-password"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Studio"].exists)
        XCTAssertFalse(app.buttons["keyboard"].firstMatch.exists)
    }

    private func directSettings(turkish: Bool = false) {
        let settings = app.buttons["direct-settings"].firstMatch
        for _ in 0..<4 where !settings.exists || !settings.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(settings.isHittable, app.debugDescription)
        settings.tap()
        XCTAssertTrue(
            app.navigationBars[turkish ? "Doğrudan" : "Direct"].waitForExistence(timeout: 4), app.debugDescription)
    }

    private func findTailnet() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 5))
        readTailnet()
    }

    private func readTailnet() {
        let search = app.buttons["discover-computers"].firstMatch
        // A lazy list may keep an offscreen row in the hierarchy after
        // disconnecting. Its activation point is outside the sheet.
        let content = presentedContent()
        for _ in 0..<4 {
            if search.exists
                && content.frame.insetBy(dx: 0, dy: 4).contains(CGPoint(x: search.frame.midX, y: search.frame.midY))
                && search.isHittable
            {
                break
            }
            content.swipeDown()
        }
        XCTAssertTrue(search.isHittable, app.debugDescription)
        search.tap()
        XCTAssertTrue(app.navigationBars["Find computers"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.buttons["lan-discover"].exists)
        capture("Find computers")
        button("Tailscale").tap()
        button("tailnet-refresh").tap()
        XCTAssertTrue(app.buttons["tailnet-servers"].waitForExistence(timeout: 6), app.debugDescription)
    }

    func testFilterDiscoveredComputersAndServers() throws {
        try findTailnet()
        let atlas = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Atlas'")).firstMatch
        button("discovery-filter").tap()
        let query = app.descendants(matching: .any)["discovery-field"].firstMatch
        XCTAssertTrue(query.waitForExistence(timeout: 4), app.debugDescription)
        query.typeText("atlas macos\n")
        XCTAssertFalse(atlas.exists)
        visibleButton("discovery-clear-search").tap()
        query.tap()
        query.typeText("linux atlas 1.7\n")
        XCTAssertTrue(atlas.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertFalse(app.buttons.matching(NSPredicate(format: "label CONTAINS 'Orion'")).firstMatch.exists)
        XCTAssertFalse(app.buttons["tailnet-servers"].exists)
        capture("Filter discovered computers", fold: false)
        button("discovery-clear").tap()
        query.typeText("studio macos\n")
        XCTAssertFalse(atlas.exists)
        visibleButton("tailnet-servers").tap()
        let server = button("running-server")
        XCTAssertTrue(server.label.contains("Python"))
        connectSimulatedKeyboard()
        app.typeKey("f", modifierFlags: .command)
        let field = app.descendants(matching: .any)["servers-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.typeText("atlas python\n")
        XCTAssertFalse(server.exists)
        visibleButton("servers-clear-search").tap()
        XCTAssertTrue(server.waitForExistence(timeout: 4), app.debugDescription)
        field.tap()
        field.typeText("studio python\n")
        XCTAssertTrue(server.wait(for: \.isHittable, toEqual: true, timeout: 4), app.debugDescription)
        capture("Filter development servers", fold: false)
        server.tap()
        XCTAssertTrue(button("Open tunnel").exists)
        button("Cancel").tap()
    }

    func testFindOnlineComputers() throws {
        try findTailnet()
        let card = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Atlas'")).firstMatch
        if !card.exists || !card.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(card.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(
            app.buttons.matching(NSPredicate(format: "label CONTAINS 'Pocket' OR label CONTAINS 'Offline'")).firstMatch
                .exists)
        capture("Tailscale computers")
        if !card.isHittable { presentedContent().swipeUp() }
        card.tap()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(address.value as? String, "100.96.1.7")
        XCTAssertTrue(app.textFields["computer-user"].exists)
        capture("Discovered SSH address")
    }

    func testFindServersFromTailscale() throws {
        try findTailnet()
        let filter = app.switches["verified-servers"].firstMatch
        XCTAssertTrue(filter.waitForExistence(timeout: 3), app.debugDescription)
        filter.coordinate(withNormalizedOffset: .init(dx: 0.91, dy: 0.5)).tap()
        waitForValue("1", of: filter)
        XCTAssertFalse(app.buttons.matching(NSPredicate(format: "label CONTAINS 'Atlas'")).firstMatch.exists)
        capture("Verified computers")
        button("tailnet-servers").tap()
        let server = button("running-server")
        XCTAssertTrue(server.label.contains("Python"), app.debugDescription)
        capture("Tailscale servers")
        server.tap()
        button("Open tunnel").tap()
        XCTAssertTrue(
            app.webViews.staticTexts["A day near the shore"].firstMatch.waitForExistence(timeout: 10),
            app.debugDescription)
        capture("Preview from Tailscale")
    }

    private func pairDirect(turkish: Bool = false) throws {
        try start(turkish: turkish)
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars[turkish ? "Bilgisayarlar" : "Computers"].waitForExistence(timeout: 5))
        directSettings(turkish: turkish)
        capture("Direct pairing")
        button("direct-pair").tap()
        let confirm = app.buttons["direct-confirm"].firstMatch
        XCTAssertTrue(confirm.waitForExistence(timeout: 5), app.debugDescription)
        confirm.tap()
        XCTAssertTrue(
            app.navigationBars[turkish ? "Bilgisayarlar" : "Computers"].waitForExistence(timeout: 8),
            app.debugDescription)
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

    func testOpenScreensRemoteDesktop() async throws {
        try await openDesktopFixture(turkish: false)
    }

    func testTurkishOpenScreens() async throws {
        try await openDesktopFixture(turkish: true)
    }

    private func openDesktopFixture(turkish: Bool) async throws {
        let prefix = turkish ? "OpenScreens TR " : "OpenScreens "
        let title = turkish ? "Uzak masaüstü" : "Remote desktop"
        let controls = turkish ? "Denetimleri göster" : "Show Controls"
        let clickLabel = turkish ? "Tıkla" : "Click"
        let closeLabel = turkish ? "Bağlantıyı kes" : "Disconnect"
        if turkish {
            continueAfterFailure = false
            app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR"]
            app.launch()
            XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        } else {
            try start()
        }
        let desktop = try XCTUnwrap(DemoDesktop.image(width: 1280, height: 800, style: .ocean))
        let server = RFBTestServer(image: desktop)
        let port = try await server.start()
        defer { server.stop() }
        button("terminal-menu").tap()
        button("remote-desktop").tap()
        XCTAssertTrue(app.navigationBars[title].waitForExistence(timeout: 5), app.debugDescription)
        capture(prefix + "connect")
        button("VNC").tap()
        let field = app.textFields["screen-port"].firstMatch
        if !field.exists || !field.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.tap()
        field.typeText(String(port))
        waitForValue(String(port), of: field)
        let done = app.buttons["screen-keyboard-done"].firstMatch
        if done.isHittable { done.tap() }
        let open = visibleButton("screen-open")
        XCTAssertTrue(open.isEnabled, app.debugDescription)
        open.tap()
        let ready = await server.waitForEvents(timeout: .seconds(7)) { events in events.contains(.authenticated) }
        XCTAssertTrue(ready, app.debugDescription)
        let deck = app.buttons[turkish ? "İzleme dörtgeni paneli" : "Trackpad Deck"].firstMatch
        XCTAssertTrue(deck.waitForExistence(timeout: 6), app.debugDescription)
        capture(prefix + "desktop")
        if !deck.isHittable, app.buttons[controls].firstMatch.exists { button(controls).tap() }
        if !app.buttons[clickLabel].firstMatch.exists { deck.tap() }
        let click = app.buttons[clickLabel].firstMatch
        XCTAssertTrue(click.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(click.isHittable, app.debugDescription)
        server.clearEvents()
        click.tap()
        let clicked = await server.waitForEvents(timeout: .seconds(2)) { events in
            events.contains { event in
                if case .pointer(_, _, let buttons) = event { return buttons == 1 }
                return false
            }
        }
        XCTAssertTrue(clicked, "A tap on the deck did not reach the remote desktop")
        capture(prefix + "trackpad")
        XCTAssertTrue(click.isHittable, "The selected trackpad must survive a display change")
        let disconnect = app.buttons[closeLabel].firstMatch
        if !disconnect.isHittable, app.buttons[controls].firstMatch.exists { button(controls).tap() }
        if !disconnect.isHittable, app.buttons[turkish ? "Diğer" : "More"].firstMatch.exists {
            button(turkish ? "Diğer" : "More").tap()
        }
        XCTAssertTrue(disconnect.waitForExistence(timeout: 4), app.debugDescription)
        disconnect.tap()
        if app.buttons[closeLabel].firstMatch.waitForExistence(timeout: 1.5) {
            let buttons = app.buttons.matching(identifier: closeLabel).allElementsBoundByIndex.filter {
                $0.isHittable
            }
            buttons.last?.tap()
        }
        XCTAssertTrue(app.navigationBars[title].waitForExistence(timeout: 5), app.debugDescription)
        let closed = await server.waitForEvents(timeout: .seconds(4)) { events in events.contains(.disconnected) }
        XCTAssertTrue(closed)
    }
    func testPairedPreviewLeavesShellStopped() throws {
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
        button("Open tunnel").tap()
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
        app.typeKey("k", modifierFlags: [.command, .shift])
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
        directSettings(turkish: turkish)
        button(turkish ? "Yalnızca Direct" : "Direct only").tap()
        let apply = app.buttons["direct-apply"].firstMatch
        if !apply.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(apply.isHittable, app.debugDescription)
        apply.tap()
        XCTAssertTrue(app.navigationBars[turkish ? "Bilgisayarlar" : "Computers"].waitForExistence(timeout: 6))
        XCTAssertTrue(app.buttons["connection-live"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertFalse(app.buttons["Port forwarding"].exists)
        button(turkish ? "Kapat" : "Close").tap()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 8), app.debugDescription)
    }

    func testDirectOnlyDevelopmentServer() throws {
        try useDirectOnly()
        button("terminal-menu").tap()
        button("Browser").tap()
        let search = app.buttons["browser-find-servers"].firstMatch
        if !search.isHittable { presentedContent().swipeUp() }
        search.tap()
        let server = app.buttons["running-server"].firstMatch
        XCTAssertTrue(server.waitForExistence(timeout: 6), app.debugDescription)
        capture("Development servers")
        server.tap()
        button("Open tunnel").tap()
        let first = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 10), app.debugDescription)
        capture("Preview over Direct")
        let link = app.webViews.links["Next story →"].firstMatch
        XCTAssertTrue(link.waitForExistence(timeout: 6))
        if !link.isHittable { app.webViews.firstMatch.swipeUp() }
        link.tap()
        XCTAssertTrue(app.webViews.staticTexts["After the last ferry"].firstMatch.waitForExistence(timeout: 8))
        button("browser-close").tap()
        button("terminal-menu").tap()
        button("Commands").tap()
        let field = app.textFields["command-search"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("forwarded ports\n")
        button("preview-port-tab").tap()
        XCTAssertTrue(app.webViews.staticTexts["After the last ferry"].firstMatch.waitForExistence(timeout: 6))
        XCTAssertFalse(app.buttons["Open tunnel"].exists)
    }

    func testPairedWindowAndDesktopWithoutTerminal() throws {
        try pairDirect()
        let disconnect = app.buttons["Disconnect"].firstMatch
        for _ in 0..<4 where !disconnect.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(disconnect.isHittable, app.debugDescription)
        disconnect.tap()
        XCTAssertTrue(app.buttons["Connect"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        let live = app.buttons["connection-live"].firstMatch
        for _ in 0..<4 where !live.isHittable { presentedContent().swipeDown() }
        XCTAssertTrue(live.isHittable, app.debugDescription)
        live.tap()
        let entry = app.buttons["live-source-sample-web"].firstMatch
        XCTAssertTrue(entry.waitForExistence(timeout: 8), app.debugDescription)
        if !entry.isHittable { presentedContent().swipeUp() }
        entry.tap()
        let rate = app.staticTexts["live-stats"].firstMatch
        let ready = expectation(for: NSPredicate(format: "label CONTAINS 'fps'"), evaluatedWith: rate)
        wait(for: [ready], timeout: 8)
        try checkLivePattern(app.descendants(matching: .any)["live-canvas"].firstMatch)
        XCTAssertFalse(app.buttons["live-release"].exists)
        button("live-close").tap()
        let desktop = app.buttons["live-desktop"].firstMatch
        for _ in 0..<4 where !desktop.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(desktop.isHittable, app.debugDescription)
        desktop.tap()
        XCTAssertTrue(app.navigationBars["Remote desktop"].waitForExistence(timeout: 6), app.debugDescription)
        button("Close").tap()
        let bar = app.buttons["Disconnected, Read only"].firstMatch
        XCTAssertTrue(bar.waitForExistence(timeout: 5), app.debugDescription)
        bar.tap()
        capture("After remote desktop", fold: false)
        XCTAssertTrue(
            app.buttons["Connect"].firstMatch.wait(for: \.isHittable, toEqual: true, timeout: 5), app.debugDescription)
    }

    func testLiveOptionsDuringFrameUpdates() throws {
        try pairDirect()
        visibleButton("connection-live").tap()
        visibleButton("live-source-sample-mac").tap()
        let stats = app.staticTexts["live-stats"].firstMatch
        let ready = expectation(for: NSPredicate(format: "label CONTAINS 'fps'"), evaluatedWith: stats)
        wait(for: [ready], timeout: 8)
        let options = button("live-options")
        for i in 0..<3 {
            options.tap()
            let choice = button(i == 1 ? "Fit screen" : "live-fill")
            let label = choice.frame
            // Keep the menu open across multiple stats updates. A menu
            // that was reinstalled can momentarily survive in the AX tree
            // but miss the tap or move the target underneath it.
            for _ in 0..<10 {
                RunLoop.current.run(until: Date().addingTimeInterval(0.23))
                XCTAssertTrue(choice.exists && choice.isHittable)
                XCTAssertEqual(choice.frame.midY, label.midY, accuracy: 2)
            }
            choice.tap()
            XCTAssertTrue(choice.waitForNonExistence(timeout: 3), app.debugDescription)
            XCTAssertTrue(options.isHittable)
        }
        button("live-close").tap()
    }

    func testLiveTrackpad() throws {
        try pairDirect()
        let live = app.buttons["connection-live"].firstMatch
        for _ in 0..<4 where !live.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(live.isHittable, app.debugDescription)
        live.tap()
        let item = button("live-source-sample-mac")
        if !item.isHittable { presentedContent().swipeUp() }
        item.tap()
        let pad = app.descendants(matching: .any)["live-trackpad"].firstMatch
        let canvas = app.descendants(matching: .any)["live-canvas"].firstMatch
        XCTAssertTrue(canvas.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(pad.exists)
        button("live-control").tap()
        XCTAssertTrue(app.buttons["live-toggle-pad"].waitForExistence(timeout: 6), app.debugDescription)
        if !pad.exists { button("live-toggle-pad").tap() }
        XCTAssertTrue(pad.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(pad.isHittable)
        XCTAssertFalse(pad.frame.intersects(canvas.frame))
        let origin = pad.coordinate(withNormalizedOffset: .init(dx: 0.28, dy: 0.62))
        let end = pad.coordinate(withNormalizedOffset: .init(dx: 0.66, dy: 0.35))
        origin.press(forDuration: 0.03, thenDragTo: end)
        let stats = app.staticTexts["live-stats"].firstMatch
        let confirmed = expectation(for: NSPredicate(format: "label CONTAINS 'ms'"), evaluatedWith: stats)
        wait(for: [confirmed], timeout: 5)
        try checkLivePattern(canvas)
        capture("Trackpad on live window")
        button("live-pad-click").tap()
        button("live-pad-right").tap()
        XCTAssertTrue(app.buttons["live-release"].isHittable)
        button("live-toggle-pad").tap()
        XCTAssertTrue(pad.waitForNonExistence(timeout: 4))
        XCTAssertTrue(canvas.waitForExistence(timeout: 3))
        button("live-release").tap()
        XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 5))
        XCTAssertFalse(pad.exists)
        button("live-close").tap()
    }

    func testLiveWindows() throws {
        try pairDirect()
        let live = app.buttons["connection-live"].firstMatch
        for _ in 0..<4 where !live.exists || !live.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(live.isHittable, app.debugDescription)
        live.tap()
        XCTAssertTrue(app.navigationBars["Live screens"].waitForExistence(timeout: 5), app.debugDescription)
        for label in ["sample-web", "sample-mac", "sample-sim"] {
            let entry = app.buttons["live-source-" + label].firstMatch
            XCTAssertTrue(entry.waitForExistence(timeout: 8), app.debugDescription)
            if !entry.isHittable { presentedContent().swipeUp() }
            if label == "sample-web" { capture("Live sources") }
            entry.tap()
            let canvas = app.descendants(matching: .any)["live-canvas"].firstMatch
            XCTAssertTrue(canvas.waitForExistence(timeout: 7), app.debugDescription)
            let rate = app.staticTexts["live-stats"].firstMatch
            let ready = expectation(for: NSPredicate(format: "label CONTAINS 'fps'"), evaluatedWith: rate)
            wait(for: [ready], timeout: 6)
            print("CHECK viewer", label, rate.label)
            capture("Live " + label)
            try checkLivePattern(canvas)
            button("live-control").tap()
            XCTAssertTrue(app.buttons["live-release"].waitForExistence(timeout: 4), app.debugDescription)
            canvas.coordinate(withNormalizedOffset: .init(dx: 0.74, dy: 0.5)).tap()
            let response = expectation(for: NSPredicate(format: "label CONTAINS 'ms'"), evaluatedWith: rate)
            wait(for: [response], timeout: 4)
            print("CHECK control", rate.label)
            capture(label == "sample-web" ? "Control ack" : "Control ack " + label)
            button("live-options").tap()
            button("cut-fixture-video").tap()
            let control = app.buttons["live-control"].firstMatch
            XCTAssertTrue(control.waitForExistence(timeout: 6), app.debugDescription)
            let resumed = expectation(
                for: NSPredicate(format: "label CONTAINS 'fps' AND NOT label CONTAINS 'ms'"), evaluatedWith: rate)
            wait(for: [resumed], timeout: 8)
            XCTAssertTrue(control.isEnabled)
            XCTAssertFalse(app.buttons["live-release"].exists)
            try checkLivePattern(canvas)
            XCTAssertTrue(control.isHittable && canvas.isHittable, app.debugDescription)
            XCTAssertFalse(app.alerts.firstMatch.exists)
            let note = app.staticTexts["live-notice"].firstMatch
            XCTAssertTrue(note.waitForExistence(timeout: 3))
            XCTAssertFalse(canvas.frame.intersects(note.frame))
            capture(label == "sample-web" ? "Restored view only" : "Restored view only " + label)
            control.tap()
            XCTAssertTrue(note.waitForNonExistence(timeout: 3))
            XCTAssertTrue(app.buttons["live-release"].waitForExistence(timeout: 5), app.debugDescription)
            button("live-release").tap()
            XCTAssertTrue(app.buttons["live-control"].waitForExistence(timeout: 4))
            if label == "sample-web" {
                button("live-options").tap()
                button("Low data").tap()
                let reduced = expectation(
                    for: NSPredicate(format: "label CONTAINS '960' AND label CONTAINS 'fps'"), evaluatedWith: rate)
                wait(for: [reduced], timeout: 8)
                capture("Live low data")
                try checkLivePattern(canvas)
                button("live-options").tap()
                button("live-fill").tap()
                capture("Live filled", fold: false)
                canvas.tap()
                let restore = button("Show controls")
                try moveControls(restore, over: canvas)
                restore.tap()
                button("live-options").tap()
                button("Fit screen").tap()
                try checkLivePattern(canvas)
            }
            button("live-close").tap()
        }
    }

    func testDirectPairingAndRevocation() throws {
        try pairDirect()
        let active = app.staticTexts["Direct · QUIC"].firstMatch
        directSettings()
        XCTAssertTrue(active.waitForExistence(timeout: 5), app.debugDescription)
        capture("Direct transport")
        let ping = visibleButton("direct-check")
        if !ping.isHittable { presentedContent().swipeUp() }
        ping.tap()
        let result = expectation(
            for: NSPredicate(format: "label CONTAINS 'Verified round trip' AND label CONTAINS 'ms'"),
            evaluatedWith: ping)
        wait(for: [result], timeout: 8)
        XCTAssertTrue(ping.isHittable, app.debugDescription)
        capture("Direct measurement")
        let revoke = app.buttons["Revoke on Mac"].firstMatch
        for _ in 0..<4 where !revoke.exists || !revoke.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(revoke.isHittable, app.debugDescription)
        revoke.tap()
        let confirmed = app.buttons.matching(identifier: "Revoke on Mac").allElementsBoundByIndex.last { $0.isHittable }
        try XCTUnwrap(confirmed).tap()
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 8), app.debugDescription)
        directSettings()
        XCTAssertTrue(app.buttons["direct-pair"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(active.exists)
    }

    func testStandbyWithoutEndingMyTerminal() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 5))
        let toggle = app.switches["live-standby"].firstMatch
        XCTAssertTrue(toggle.waitForExistence(timeout: 4))
        let list = presentedContent()
        if !toggle.isHittable || toggle.frame.maxY > list.frame.maxY {
            list.swipeUp()
        }
        XCTAssertTrue(toggle.isHittable)
        waitForValue("0", of: toggle)
        let handle = toggle.coordinate(withNormalizedOffset: .init(dx: 0.91, dy: 0.5))
        handle.tap()
        waitForValue("1", of: toggle)
        let ready = expectation(for: NSPredicate(format: "label CONTAINS 'Ready'"), evaluatedWith: toggle)
        wait(for: [ready], timeout: 6)
        XCTAssertTrue(toggle.isHittable)
        capture("Standby ready")
        handle.tap()
        waitForValue("0", of: toggle)
        XCTAssertFalse(toggle.label.contains("Ready"))
        button("Close").tap()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        XCTAssertTrue(try XCTUnwrap(grid.value as? String).contains("Build succeeded"))
        XCTAssertTrue(button("keyboard").isEnabled)
    }

    // Exercise the sidebar itself. The overview sheet follows a different
    // navigation path and can succeed even while the compact list is stuck.
    func testSidebarOpensSelectedTerminal() throws {
        try start()
        try switchFromSidebar()
    }

    func testSameNamedComputersRemainDistinctInProjects() throws {
        continueAfterFailure = false
        try startWithSavedComputers(large: false)
        button("Close").tap()
        showProjects()
        XCTAssertTrue(button("project-workspace-Projects").isHittable)
        func heading(_ port: String) -> XCUIElement {
            app.buttons.matching(NSPredicate(format: "label CONTAINS 'İstanbul' AND label CONTAINS %@", port))
                .firstMatch
        }
        let first = heading("2233")
        let second = heading("2244")
        XCTAssertTrue(first.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(second.exists && first.isHittable)
        XCTAssertTrue(first.label.contains("build") && first.label.contains("atlas.local"))
        XCTAssertGreaterThanOrEqual(first.frame.height, 44)
        capture("Same-named computers", fold: false, fullDisplay: true)
        first.tap()
        XCTAssertTrue((first.value as? String)?.contains("Collapsed") == true)
        XCTAssertTrue((second.value as? String)?.contains("Expanded") == true)
        XCTAssertTrue(button("project-workspace-Projects").isSelected)
        XCTAssertFalse(app.buttons["terminal-1"].exists)
        revealProjectTerminals()
        XCTAssertTrue(button("terminal-1").isSelected)
    }

    func testSingleWorkspaceReturnsToItsLastTerminal() throws {
        try start()
        let project = app.buttons.matching(identifier: "project-workspace-Projects")
        showProjects()
        XCTAssertTrue(project.firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertEqual(project.count, 1)
        XCTAssertTrue(project.firstMatch.label.contains("Studio"))
        XCTAssertFalse(app.buttons["terminal-2"].exists)
        if UIDevice.current.userInterfaceIdiom == .phone {
            let ids = [
                "rail-agents", "rail-board", "rail-tasks", "rail-bots", "rail-activity", "list-computers",
                "rail-settings",
            ]
            // On the open display they stand under each other.
            let column = app.buttons["rail-projects"].exists
            var edge = column ? app.frame.minY : app.frame.minX
            for id in ids {
                let action = app.buttons[id].firstMatch
                XCTAssertTrue(action.isHittable, id)
                let frame = action.frame
                XCTAssertGreaterThanOrEqual((column ? frame.minY : frame.minX) + 0.001, edge, id)
                XCTAssertGreaterThanOrEqual(frame.width + 0.001, 44, id)
                XCTAssertGreaterThanOrEqual(frame.height + 0.001, 44, id)
                edge = column ? frame.maxY : frame.maxX
            }
            XCTAssertLessThanOrEqual(edge, column ? app.frame.maxY : app.frame.maxX)
        }
        capture("One workspace row", fold: false, fullDisplay: true)
        let disclosure = button("project-disclosure-Projects")
        XCTAssertEqual(disclosure.label, "Show terminals")
        XCTAssertTrue((disclosure.value as? String)?.contains("Moonship") == true)
        XCTAssertGreaterThanOrEqual(disclosure.frame.width, 44)
        XCTAssertGreaterThanOrEqual(disclosure.frame.height, 44)
        disclosure.tap()
        XCTAssertTrue(button("terminal-1").isSelected)
        capture("Projects and terminals")
        button("terminal-2").tap()
        let title = app.buttons["terminal-overview"].firstMatch
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5))
        showProjects()
        XCTAssertTrue(button("terminal-2").isSelected)
        XCTAssertEqual(disclosure.label, "Hide terminals")
        XCTAssertTrue((disclosure.value as? String)?.contains("Keyboard") == true)
        disclosure.tap()
        XCTAssertFalse(app.buttons["terminal-1"].exists)
        XCTAssertTrue(project.firstMatch.isSelected)
        project.firstMatch.tap()
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5))
        XCTAssertTrue(button("keyboard").isHittable)
    }

    func testWorkspaceIdentityIncludesTheComputerAndBranchForEachCheckout() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "1" else {
            throw XCTSkip("Use the isolated project fixture.")
        }
        continueAfterFailure = false
        let wide = UIDevice.current.userInterfaceIdiom == .pad
        if wide { XCUIDevice.shared.orientation = .landscapeLeft }
        defer { if wide { XCUIDevice.shared.orientation = .portrait } }
        func connect(_ name: String) {
            app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR"]
            app.launchEnvironment["MS_TEST_COMPUTER_NAME"] = name
            app.launch()
            let overview = app.buttons["terminal-overview"].firstMatch
            XCTAssertTrue(overview.waitForExistence(timeout: 12) && overview.label.contains(name))
        }
        func open(_ path: String, row: String) {
            showProjects()
            tapAddProject()
            let field = app.textFields["project-path"].firstMatch
            XCTAssertTrue(field.waitForExistence(timeout: 4))
            field.tap()
            field.typeText(path)
            button("project-save").tap()
            button("project-workspace-" + row).tap()
            XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 8))
        }
        let first = "Mac · Deneme"
        connect(first)
        open("~/Orbit", row: "Orbit")
        let overview = app.buttons["terminal-overview"].firstMatch
        XCTAssertTrue(overview.label.contains(first))
        XCTAssertTrue((overview.value as? String)?.contains("review/navigation") == true)
        capture("Orbit and review navigation", fold: false, fullDisplay: true)
        let long = "Mac · İstanbul çalışma bilgisayarı"
        let branch = "feature/mobile/preserve-navigation-after-changing-workspaces"
        connect(long)
        open("~/Orbit-linked", row: branch)
        capture("Long computer and linked branch", fold: false, fullDisplay: true)
        XCTAssertTrue(overview.label.contains(long))
        XCTAssertGreaterThanOrEqual(overview.frame.height, 44)
        let context = try XCTUnwrap(overview.value as? String)
        XCTAssertTrue(context.contains("Orbit") && context.contains(branch), context)
        overview.tap()
        capture("Full computer project and branch", fold: false, fullDisplay: true)
        let active = app.staticTexts["overview-workspace"].firstMatch
        XCTAssertTrue(active.waitForExistence(timeout: 5))
        XCTAssertTrue(active.label.contains("Orbit") && active.label.contains(branch))
        let computer = app.descendants(matching: .any)["overview-computer"].firstMatch
        XCTAssertEqual(computer.label, long, app.debugDescription)
        XCTAssertLessThanOrEqual(computer.frame.maxY, active.frame.minY)
        let original = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'overview-terminal-' AND value CONTAINS 'review/navigation'")
        ).firstMatch
        // Other flows can leave terminals open before this one.
        for _ in 0..<4 where !original.exists || !original.isHittable {
            presentedContent().swipeUp(velocity: .slow)
        }
        XCTAssertTrue(original.isHittable && !original.isSelected, app.debugDescription)
        original.tap()
        let switched = NSPredicate(format: "value CONTAINS 'review/navigation'")
        wait(for: [expectation(for: switched, evaluatedWith: overview)], timeout: 5)
        XCTAssertFalse((overview.value as? String)?.contains(branch) == true)
    }

    func testProjectsAndBoardInLargeTurkishText() throws {
        try start(turkish: true, large: true)
        showProjects()
        let board = button("rail-board")
        for (item, label) in [
            (button("rail-agents"), "Ajan gelen kutusu"), (button("rail-activity"), "Etkinlik"),
            (button("list-computers"), "Bilgisayarlar"), (button("rail-settings"), "Ayarlar"),
            (board, "Çalışma alanı panosu"), (button("rail-tasks"), "GitHub görevleri"),
            (button("rail-bots"), "Botlar"), (button("project-add"), "Proje ekle"),
            (button("project-new-workspace-Projects"), "Yeni çalışma alanı"),
            (button("project-disclosure-Projects"), "Terminalleri göster"),
        ] {
            XCTAssertEqual(item.label, label)
            // A row between whole points reports 43.99999999999997.
            XCTAssertGreaterThanOrEqual(item.frame.width + 0.001, 44)
            XCTAssertGreaterThanOrEqual(item.frame.height + 0.001, 44)
        }
        XCTAssertLessThanOrEqual(
            button("project-new-workspace-Projects").frame.maxX, button("project-disclosure-Projects").frame.minX
        )
        let row = button("project-workspace-Projects")
        XCTAssertTrue(row.label.contains("Studio") && row.isSelected)
        capture("Projects TR large text", fold: false, fullDisplay: true)
        // The live terminal uses a transparent UITextView sized to one
        // grid cell. Audit font scaling on the board, outside the grid.
        let controls: XCUIAccessibilityAuditType = [.sufficientElementDescription, .trait, .hitRegion]
        try app.performAccessibilityAudit(for: controls)
        board.tap()
        let card = button("board-card-Projects")
        XCTAssertTrue(card.label.contains("Studio"))
        XCTAssertTrue((card.value as? String)?.contains("Sürüyor") == true)
        XCTAssertTrue(card.isHittable)
        let move = button("board-move-Projects")
        XCTAssertEqual(move.label, "Çalışma alanını taşı")
        XCTAssertGreaterThanOrEqual(move.frame.width, 44)
        capture("Board TR large text", fold: false, fullDisplay: true)
        try app.performAccessibilityAudit(for: [controls, .textClipped, .dynamicType])
        card.tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Studio"))
        XCTAssertTrue(button("keyboard").isHittable)
    }

    func testNewTerminalKeepsWorkspaceAfterChangingDirectory() throws {
        try siblingAfterChangingDirectory(split: false)
    }

    func testSplitKeepsWorkspaceAfterChangingDirectory() throws {
        try siblingAfterChangingDirectory(split: true)
    }

    private func siblingAfterChangingDirectory(split: Bool) throws {
        try start()
        let source = try newTestTerminal()
        let sourceID = source.identifier
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        // Short output stays on one line even if the fixture HOME wraps.
        let directory = "basename \"$PWD\" | tr a-z A-Z\n"
        app.typeText("cd ../Sketchbook && " + directory)
        let changed = expectation(for: NSPredicate(format: "value CONTAINS 'SKETCHBOOK'"), evaluatedWith: source)
        wait(for: [changed], timeout: 5)
        button("keyboard").tap()
        if split {
            connectSimulatedKeyboard()
            app.typeKey("d", modifierFlags: .command)
        } else {
            button("terminal-menu").tap()
            button("terminal-new").tap()
            XCTAssertTrue(source.waitForNonExistence(timeout: 6))
        }
        let other = app.descendants(matching: .any).matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'terminal-canvas-' AND NOT (identifier IN %@)",
                ["terminal-canvas-1", "terminal-canvas-2", "terminal-canvas-3", sourceID])
        ).firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 5))
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText(directory)
        let anchored = expectation(for: NSPredicate(format: "value CONTAINS 'PROJECTS'"), evaluatedWith: other)
        wait(for: [anchored], timeout: 5)
        button("keyboard").tap()
        if split {
            // Verify it really joined the original pane. A separate
            // tab could also have opened in the correct folder.
            connectSimulatedKeyboard()
            app.typeKey(.leftArrow, modifierFlags: [.command, .alternate])
            XCTAssertTrue(source.waitForExistence(timeout: 5))
            app.typeKey(.rightArrow, modifierFlags: [.command, .alternate])
            XCTAssertTrue(other.waitForExistence(timeout: 5))
            capture("Split after changing directory", fold: false, fullDisplay: true)
        }
        endTestTerminal(other, immediately: true)
        if !source.exists {
            showProjects()
            revealProjectTerminals()
            button(sourceID.replacingOccurrences(of: "terminal-canvas-", with: "terminal-")).tap()
        }
        endTestTerminal(source, immediately: true)
    }

    func testNewWorkspaceStartsInProjectsWithoutAnOpenTerminal() throws {
        try startProjectFixture()
        showProjects()
        tapAddProject()
        let folder = app.textFields["project-path"].firstMatch
        XCTAssertTrue(folder.waitForExistence(timeout: 4))
        folder.tap()
        folder.typeText("~/Constellation")
        button("project-save").tap()
        XCTAssertTrue(button("project-workspace-Constellation").isHittable)
        XCTAssertFalse(app.buttons["project-disclosure-Constellation"].exists)
        let create = app.buttons["project-new-workspace-Constellation"].firstMatch
        if create.exists {
            XCTAssertGreaterThanOrEqual(create.frame.width, 44)
            XCTAssertGreaterThanOrEqual(create.frame.height, 44)
            capture("Start from a closed project", fold: false)
            create.tap()
        } else {
            // Beside the terminals the name has the room of the plus.
            button("project-options-Constellation").tap()
            capture("Start from a closed project", fold: false)
            button("project-menu-new-workspace").tap()
        }
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 4))
        button("workspace-base").tap()
        button("workspace-base-stable").tap()
        name.tap()
        name.typeText("Release notes")
        let open = button("workspace-create")
        assertAboveKeyboard(open)
        capture("Choose a workspace from the stable branch")
        open.tap()
        let overview = button("terminal-overview")
        let called = "(value CONTAINS 'ms/release-notes' OR value CONTAINS 'Release notes')"
        let match = NSPredicate(format: "value CONTAINS 'Constellation' AND " + called)
        wait(for: [expectation(for: match, evaluatedWith: overview)], timeout: 8)
        showProjects()
        XCTAssertTrue(workspaceRow("Release notes", branch: "ms/release-notes").isSelected)
        XCTAssertTrue(button("project-new-workspace-Constellation").isHittable)
        XCTAssertFalse(app.buttons["project-disclosure-main"].exists)
        capture("Two checkouts with one live terminal", fold: false)
    }

    /// Moonship keeps the name of a workspace from 0.16 on. An earlier
    /// computer calls it by the branch.
    private func workspaceRow(_ name: String, branch: String) -> XCUIElement {
        let row = app.buttons.matching(
            NSPredicate(format: "identifier IN %@", ["project-workspace-" + name, "project-workspace-" + branch])
        ).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 6), app.debugDescription)
        return row
    }

    func testStartAWorkspaceWithOneTapFromTheNamedButton() throws {
        try startProjectFixture()
        showProjects()
        let start = button("new-workspace")
        XCTAssertTrue(start.isHittable)
        XCTAssertGreaterThanOrEqual(start.frame.height, 44)
        capture("New workspace stays in view", fold: false, fullDisplay: true)
        start.tap()
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 4))
        // Nothing has to be typed or chosen, so nothing covers the form.
        XCTAssertFalse(app.keyboards.firstMatch.exists)
        let suggestion = try XCTUnwrap(name.placeholderValue)
        XCTAssertTrue(suggestion.hasPrefix("Workspace "))
        let create = button("workspace-create")
        XCTAssertTrue(create.isEnabled && create.isHittable)
        capture("A workspace ready to start", fold: false, fullDisplay: true)
        create.tap()
        let overview = button("terminal-overview")
        let branch = "ms/" + suggestion.lowercased().replacingOccurrences(of: " ", with: "-")
        let match = NSPredicate(format: "value CONTAINS %@ OR value CONTAINS %@", suggestion, branch)
        wait(for: [expectation(for: match, evaluatedWith: overview)], timeout: 8)
        showProjects()
        XCTAssertTrue(workspaceRow(suggestion, branch: branch).isSelected)
        capture("The new workspace in its project", fold: false, fullDisplay: true)
        start.tap()
        XCTAssertTrue(name.waitForExistence(timeout: 4))
        XCTAssertNotEqual(name.placeholderValue, suggestion)
        name.tap()
        name.typeText(suggestion)
        let taken = app.descendants(matching: .any)["workspace-name-note"].firstMatch
        XCTAssertTrue(taken.waitForExistence(timeout: 4))
        XCTAssertFalse(create.isEnabled)
        capture("A used name", fold: false, fullDisplay: true)
    }

    func testChooseTheProjectAndTheSameFolderForANewWorkspace() throws {
        try startProjectFixture()
        showProjects()
        button("new-workspace").tap()
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 4))
        // Add a project without leaving the form.
        button("workspace-project").tap()
        XCTAssertTrue(button("workspace-project-Projects").isHittable)
        button("workspace-add-project").tap()
        let folder = app.textFields["project-path"].firstMatch
        XCTAssertTrue(folder.waitForExistence(timeout: 4))
        folder.tap()
        folder.typeText("~/Telescope")
        button("project-save").tap()
        XCTAssertTrue(name.waitForExistence(timeout: 6))
        XCTAssertTrue(button("workspace-project").label.contains("Telescope"), app.debugDescription)
        let base = button("workspace-base")
        XCTAssertTrue(app.buttons["workspace-create"].isEnabled)
        base.tap()
        _ = button("workspace-base-stable")
        capture("Choose where to start", fold: false, fullDisplay: true)
        let same = app.buttons["workspace-base-folder"].firstMatch
        guard same.exists else { throw XCTSkip("This computer is older than shared folders.") }
        same.tap()
        XCTAssertTrue(button("workspace-base").label.contains("This folder"))
        // It began where the project goes on, not where its folder is now.
        button("workspace-base").tap()
        XCTAssertLessThan(button("workspace-base-main").frame.minY, button("workspace-base-trial").frame.minY)
        button("workspace-base-folder").tap()
        name.tap()
        name.typeText("Plan the week")
        let create = button("workspace-create")
        assertAboveKeyboard(create)
        capture("Two terminals on the same files", fold: false, fullDisplay: true)
        create.tap()
        let overview = button("terminal-overview")
        let match = NSPredicate(format: "value CONTAINS 'Telescope' AND value CONTAINS 'Plan the week'")
        wait(for: [expectation(for: match, evaluatedWith: overview)], timeout: 8)
        showProjects()
        XCTAssertTrue(button("project-workspace-Plan the week").isSelected)
        capture("Workspaces of one folder", fold: false, fullDisplay: true)
        // Its own row opens the folder's own workspace, not this one.
        let original = button("project-workspace-trial")
        XCTAssertFalse(original.isSelected)
        original.tap()
        let other = NSPredicate(format: "value CONTAINS 'Telescope' AND NOT (value CONTAINS 'Plan the week')")
        wait(for: [expectation(for: other, evaluatedWith: overview)], timeout: 8)
    }

    func testFirstWorkspaceOnAComputerWithoutProjects() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "none" else {
            throw XCTSkip("Run with a dedicated test computer that has no projects.")
        }
        continueAfterFailure = false
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.buttons["first-terminal"].waitForExistence(timeout: 12))
        capture("A computer without projects", fold: false, fullDisplay: true)
        // Where the list is in view, its own button starts the first one.
        let first = app.buttons["first-workspace"].firstMatch
        if first.exists { first.tap() } else { button("new-workspace").tap() }
        let folder = app.textFields["project-path"].firstMatch
        XCTAssertTrue(folder.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(app.navigationBars["Add project"].exists)
        folder.tap()
        folder.typeText("~/Projects")
        button("project-save").tap()
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(app.navigationBars["New workspace"].waitForExistence(timeout: 4))
        capture("The form for the first project", fold: false, fullDisplay: true)
        button("workspace-create").tap()
        let overview = button("terminal-overview")
        let match = NSPredicate(format: "value CONTAINS 'orkspace'")
        wait(for: [expectation(for: match, evaluatedWith: overview)], timeout: 8)
    }

    func testOpenPlainProjectAfterClosingItsLastTerminal() throws {
        try start()
        showProjects()
        tapAddProject()
        let folder = app.textFields["project-path"].firstMatch
        XCTAssertTrue(folder.waitForExistence(timeout: 4))
        folder.tap()
        folder.typeText("~/Sketchbook")
        let save = button("project-save")
        assertAboveKeyboard(save)
        capture("Add plain folder", fold: false)
        save.tap()
        let project = button("project-workspace-Sketchbook")
        XCTAssertTrue(project.label.contains("Studio"))
        capture("Saved project", fold: false)
        // Other flows can leave a terminal open on this computer. Keep the
        // number of this one, so that theirs never stands in for it.
        func opened() -> XCUIElement {
            project.tap()
            let there = NSPredicate(format: "value CONTAINS 'Sketchbook'")
            wait(for: [expectation(for: there, evaluatedWith: button("terminal-overview"))], timeout: 6)
            let shown = app.descendants(matching: .any).matching(
                NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
            ).firstMatch
            XCTAssertTrue(shown.waitForExistence(timeout: 5), app.debugDescription)
            return app.descendants(matching: .any)[shown.identifier].firstMatch
        }
        let first = opened()
        let number = first.identifier
        endTestTerminal(first, immediately: true)
        showProjects()
        XCTAssertTrue(project.waitForExistence(timeout: 5))
        let second = opened()
        XCTAssertNotEqual(second.identifier, number)
        endTestTerminal(second, immediately: true)
    }

    func testDuplicateProjectNamesStayDistinctOnTheBoard() throws {
        let tablet = UIDevice.current.userInterfaceIdiom == .pad
        if tablet { XCUIDevice.shared.orientation = .landscapeLeft }
        defer { if tablet { XCUIDevice.shared.orientation = .portrait } }
        try startProjectFixture()
        showProjects()
        let projects = app.buttons.matching(identifier: "project-workspace-api")
        for parent in ["client", "server"] {
            tapAddProject()
            let path = app.textFields["project-path"].firstMatch
            XCTAssertTrue(path.waitForExistence(timeout: 4))
            path.tap()
            path.typeText("~/\(parent)/api")
            button("project-save").tap()
            XCTAssertTrue(path.waitForNonExistence(timeout: 4))
            if parent == "client" {
                XCTAssertTrue(projects.firstMatch.waitForExistence(timeout: 4))
                XCTAssertFalse(projects.firstMatch.label.contains("client/"))
            }
        }
        let rows = projects.allElementsBoundByIndex
        XCTAssertEqual(rows.count, 2)
        XCTAssertTrue(rows.contains { $0.label.contains("client/api") })
        XCTAssertTrue(rows.contains { $0.label.contains("server/api") })
        capture("Two API projects", fold: false, fullDisplay: true)
        button("rail-board").tap()
        let cards = app.buttons.matching(identifier: "board-card-api")
        XCTAssertTrue(cards.firstMatch.waitForExistence(timeout: 4))
        let server = try XCTUnwrap(cards.allElementsBoundByIndex.first { $0.label.contains("server/api") })
        XCTAssertTrue(cards.allElementsBoundByIndex.contains { $0.label.contains("client/api") })
        capture("API workspaces on the board", fold: false, fullDisplay: true)
        server.tap()
        // Other flows can leave a terminal open on this computer. Keep the
        // number of this one, so that theirs never stands in for it.
        let there = NSPredicate(format: "value CONTAINS 'server/api'")
        wait(for: [expectation(for: there, evaluatedWith: button("terminal-overview"))], timeout: 6)
        let shown = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'")
        ).firstMatch
        XCTAssertTrue(shown.waitForExistence(timeout: 6))
        let canvas = app.descendants(matching: .any)[shown.identifier].firstMatch
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("basename \"$(dirname \"$PWD\")\" | tr a-z A-Z\n")
        let launched = expectation(for: NSPredicate(format: "value CONTAINS 'SERVER'"), evaluatedWith: canvas)
        wait(for: [launched], timeout: 5)
        button("keyboard").tap()
        button("active-close-terminal").tap()
        button("confirm-close").tap()
        button("close-now").tap()
        XCTAssertTrue(canvas.waitForNonExistence(timeout: 6))
    }

    func testReturnToProjectsOnAnEmptyComputer() throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "empty" else {
            throw XCTSkip("Run with a dedicated, empty test computer.")
        }
        continueAfterFailure = false
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(en)", "-AppleLocale", "en_US"]
        app.launch()
        XCTAssertTrue(app.buttons["first-terminal"].waitForExistence(timeout: 12))
        let row = app.buttons["project-workspace-Sketchbook"].firstMatch
        if !row.isHittable {
            capture("Computer with no sessions", fold: false)
            button("empty-projects").tap()
        }
        XCTAssertTrue(row.waitForExistence(timeout: 5))
        XCTAssertTrue(row.label.contains("Studio"))
        row.tap()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(button("terminal-overview").label.contains("Studio"))
        button("active-close-terminal").tap()
        button("confirm-close").tap()
        button("close-now").tap()
        XCTAssertTrue(app.buttons["first-terminal"].waitForExistence(timeout: 6))
        if !row.isHittable { button("empty-projects").tap() }
        XCTAssertTrue(row.waitForExistence(timeout: 5))
    }

    func testBoardMovePersistsAndReturnsToTheChosenTerminal() throws {
        try start()
        showProjects()
        revealProjectTerminals()
        button("terminal-2").tap()
        button("terminal-menu").tap()
        XCTAssertTrue(button("workspace-board").isHittable)
        capture("Project tools", fold: false, fullDisplay: true)
        button("workspace-board").tap()
        let card = button("board-card-Projects")
        XCTAssertTrue(card.label.contains("Studio"))
        XCTAssertTrue((card.value as? String)?.contains("In progress") == true)
        capture("Workspace board", fold: false, fullDisplay: true)
        button("board-move-Projects").tap()
        button("Done").tap()
        let moved = expectation(for: NSPredicate(format: "value CONTAINS 'Done'"), evaluatedWith: card)
        wait(for: [moved], timeout: 6)
        button("Close").tap()
        showProjects()
        button("rail-board").tap()
        XCTAssertTrue(button("board-list").isHittable)
        button("board-list").tap()
        XCTAssertTrue(card.waitForExistence(timeout: 4))
        XCTAssertTrue((card.value as? String)?.contains("Done") == true)
        capture("Workspaces by stage", fold: false, fullDisplay: true)
        button("board-move-Projects").tap()
        button("In progress").tap()
        let restored = expectation(for: NSPredicate(format: "value CONTAINS 'In progress'"), evaluatedWith: card)
        wait(for: [restored], timeout: 6)
        card.tap()
        let title = button("terminal-overview")
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5))
        XCTAssertTrue(button("keyboard").isHittable)
    }

    func testChooseAndForgetAClosedFolderWithoutDeletingFiles() throws {
        try start()
        showProjects()
        tapAddProject()
        button("project-browse").tap()
        button("project-folder-Sketchbook").tap()
        button("project-choose").tap()
        XCTAssertTrue((app.textFields["project-path"].firstMatch.value as? String)?.hasSuffix("/Sketchbook") == true)
        button("project-save").tap()
        let row = button("project-workspace-Sketchbook")
        button("project-options-Sketchbook").tap()
        button("Forget workspace").tap()
        button("Cancel").tap()
        XCTAssertTrue(row.exists)
        button("project-options-Sketchbook").tap()
        button("Forget workspace").tap()
        button("Forget").tap()
        XCTAssertTrue(row.waitForNonExistence(timeout: 5))
        tapAddProject()
        button("project-browse").tap()
        XCTAssertTrue(button("project-folder-Sketchbook").isHittable)
    }

    func testWideBoardAcceptsLocalWorkspaceDrag() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad else { throw XCTSkip("Run on an iPad simulator.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try start()
        button("rail-board").tap()
        let card = button("board-card-Projects")
        let heading = app.staticTexts["Done"].firstMatch
        XCTAssertTrue(heading.waitForExistence(timeout: 5))
        let start = card.frame
        XCTAssertGreaterThan(heading.frame.minX, start.maxX)
        let target = heading.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5))
            .withOffset(.init(dx: 0, dy: 100))
        card.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5))
            .press(forDuration: 0.8, thenDragTo: target)
        let moved = expectation(for: NSPredicate(format: "value CONTAINS 'Done'"), evaluatedWith: card)
        wait(for: [moved], timeout: 6)
        XCTAssertGreaterThan(card.frame.minX, start.maxX)
        capture("Board after drag", fold: false, fullDisplay: true)
        button("board-move-Projects").tap()
        button("In progress").tap()
        let restored = expectation(for: NSPredicate(format: "value CONTAINS 'In progress'"), evaluatedWith: card)
        wait(for: [restored], timeout: 6)
    }

    private func startProjectFixture(turkish: Bool = false, large: Bool = false) throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_PROJECTS"] == "1" else {
            throw XCTSkip("Use the isolated GitHub and bot fixtures.")
        }
        try start(turkish: turkish, large: large)
    }

    private func createBot(name: String, agent: String, instructions: String) throws {
        if !app.buttons["bot-new"].exists {
            button("terminal-menu").tap()
            button("workspace-bots").tap()
        }
        button("bot-new").tap()
        let title = app.textFields["bot-name"].firstMatch
        XCTAssertTrue(title.waitForExistence(timeout: 5))
        title.tap()
        title.typeText(name)
        button("bot-agent").tap()
        button(agent).tap()
        let instructionsField = app.descendants(matching: .any)["bot-instructions"].firstMatch
        XCTAssertTrue(instructionsField.waitForExistence(timeout: 5))
        instructionsField.tap()
        instructionsField.typeText(instructions)
        let save = button("bot-save")
        assertAboveKeyboard(save)
        capture("Bot setup", fold: false, fullDisplay: true)
        save.tap()
        XCTAssertTrue(button("bot-run").isHittable)
    }

    func testUnsentMessagesStayWithTheirOwnBot() throws {
        try startProjectFixture()
        let message = app.descendants(matching: .any)["bot-message"].firstMatch
        func returnToList() throws {
            try XCTUnwrap(app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable })
                .tap()
            XCTAssertTrue(button("bot-new").isHittable)
        }
        for name in ["North", "South"] {
            try createBot(name: name, agent: "local", instructions: "Read the local notes.")
            XCTAssertEqual(button("bot-run").label, "Run now")
            message.tap()
            message.typeText("Draft for " + name)
            XCTAssertEqual(button("bot-run").label, "Send")
            if name == "North", capture("Unsent bot draft") {
                XCTAssertEqual(message.value as? String, "Draft for North")
                XCTAssertFalse(app.buttons["bot-terminal"].exists)
                XCTAssertEqual(button("bot-run").label, "Send")
            }
            try returnToList()
        }
        for name in ["North", "South"] {
            button("bot-profile-" + name).tap()
            XCTAssertTrue(message.waitForExistence(timeout: 4))
            XCTAssertEqual(message.value as? String, "Draft for " + name)
            XCTAssertFalse(app.buttons["bot-terminal"].exists)
            XCTAssertFalse(app.staticTexts["History"].exists)
            try returnToList()
        }
    }

    func testBotDraftNeedsReviewAfterTheInstructionsChange() throws {
        try startProjectFixture()
        try createBot(name: "Observer", agent: "local", instructions: "Read the local notes.")
        let draft = app.descendants(matching: .any)["bot-message"].firstMatch
        draft.tap()
        draft.typeText("Which folder?")
        button("bot-options").tap()
        button("Edit bot").tap()
        let instructions = app.descendants(matching: .any)["bot-instructions"].firstMatch
        XCTAssertTrue(instructions.waitForExistence(timeout: 4))
        instructions.tap()
        instructions.typeText(" Summarize them. ")
        button("bot-save").tap()
        let send = button("bot-run")
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: false, timeout: 4))
        let review = button("bot-review")
        XCTAssertTrue(review.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        XCTAssertEqual(draft.value as? String, "Which folder?")
        review.tap()
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        XCTAssertTrue(alert.label.contains("Observer"))
        capture("Review bot changes", fold: false, fullDisplay: true)
        alert.buttons["Cancel"].tap()
        XCTAssertFalse(send.isEnabled)
        review.tap()
        alert.buttons["Use updated bot"].tap()
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: true, timeout: 4))
        XCTAssertFalse(app.buttons["bot-terminal"].exists)
        XCTAssertEqual(draft.value as? String, "Which folder?")
        send.tap()
        XCTAssertTrue(app.staticTexts["Reading Projects in ask mode."].waitForExistence(timeout: 8))
        button("bot-terminal").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Observer"))
        button("active-close-terminal").tap()
        button("confirm-close").tap()
        button("close-now").tap()
    }

    func testManualBotRetainsItsAnswersAndOpensTheRightTerminal() throws {
        try startProjectFixture()
        try createBot(name: "Scout", agent: "local", instructions: "Read the local notes.")
        button("bot-run").tap()
        let reply = app.staticTexts["The notes are ready."].firstMatch
        XCTAssertTrue(reply.waitForExistence(timeout: 8))
        let message = app.descendants(matching: .any)["bot-message"].firstMatch
        message.tap()
        message.typeText("Which folder?")
        let send = button("bot-run")
        assertAboveKeyboard(send)
        send.tap()
        let second = app.staticTexts["Reading Projects in ask mode."].firstMatch
        XCTAssertTrue(second.waitForExistence(timeout: 8))
        capture("Bot conversation", fold: false, fullDisplay: true)
        button("bot-terminal").tap()
        let grid = app.descendants(matching: .any).matching(
            NSPredicate(
                format: "identifier BEGINSWITH 'terminal-canvas-' AND NOT (identifier IN %@)",
                ["terminal-canvas-1", "terminal-canvas-2", "terminal-canvas-3"])
        ).firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 6))
        XCTAssertEqual(grid.label, "Scout")
        button("active-close-terminal").tap()
        button("confirm-close").tap()
        button("close-now").tap()
        XCTAssertTrue(grid.waitForNonExistence(timeout: 6))
        button("terminal-menu").tap()
        button("workspace-bots").tap()
        button("bot-profile-Scout").tap()
        XCTAssertTrue(second.waitForExistence(timeout: 5))
        XCTAssertTrue(reply.exists)
        XCTAssertFalse(app.buttons["bot-terminal"].exists)
    }

    func testBotScheduleNeedsConfirmationAndPausesWhenEdited() throws {
        try startProjectFixture()
        try createBot(name: "Reader", agent: "local", instructions: "Read the local notes.")
        let schedule = button("bot-schedule")
        XCTAssertTrue(schedule.label.contains("Manual"))
        schedule.tap()
        button("Daily").tap()
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        capture("Confirm local schedule", fold: false, fullDisplay: true)
        let notice = alert.staticTexts.matching(
            NSPredicate(format: "label CONTAINS 'at most one overdue run' AND label CONTAINS 'sleep or a restart'"))
        XCTAssertTrue(notice.firstMatch.exists)
        alert.buttons["Cancel"].tap()
        XCTAssertTrue(schedule.label.contains("Manual"))
        schedule.tap()
        button("Daily").tap()
        alert.buttons["Schedule"].tap()
        let daily = expectation(for: NSPredicate(format: "label CONTAINS 'Daily'"), evaluatedWith: schedule)
        wait(for: [daily], timeout: 6)
        XCTAssertFalse(app.buttons["bot-terminal"].exists)
        capture("Scheduled bot", fold: false, fullDisplay: true)
        button("bot-options").tap()
        button("Edit bot").tap()
        let instructions = app.descendants(matching: .any)["bot-instructions"].firstMatch
        XCTAssertTrue(instructions.waitForExistence(timeout: 4))
        instructions.tap()
        instructions.typeText(" Summarize them. ")
        button("bot-save").tap()
        let paused = expectation(for: NSPredicate(format: "label CONTAINS 'Manual'"), evaluatedWith: schedule)
        wait(for: [paused], timeout: 6)
        button("bot-options").tap()
        button("Remove bot").tap()
        alert.buttons["Cancel"].tap()
        XCTAssertTrue(schedule.exists)
        button("bot-options").tap()
        button("Remove bot").tap()
        alert.buttons["Remove bot"].tap()
        XCTAssertTrue(button("bot-new").isHittable)
        XCTAssertFalse(app.buttons["bot-profile-Reader"].exists)
    }

    func testAnswerDismissAndStopOnlyTheCurrentBotTurn() throws {
        try startProjectFixture()
        try createBot(name: "Colors", agent: "orbit-check", instructions: "Ask for a color")
        let run = button("bot-run")
        run.tap()
        let stop = button("bot-stop")
        XCTAssertTrue(stop.wait(for: \.label, toEqual: "Dismiss question", timeout: 5))
        XCTAssertFalse(run.isEnabled)
        capture("Waiting bot", fold: false, fullDisplay: true)
        let message = app.descendants(matching: .any)["bot-message"].firstMatch
        message.tap()
        message.typeText("Blue")
        run.tap()
        XCTAssertTrue(app.staticTexts["Answered"].waitForExistence(timeout: 7))
        XCTAssertFalse(stop.exists)
        run.tap()
        XCTAssertTrue(stop.wait(for: \.label, toEqual: "Dismiss question", timeout: 5))
        stop.tap()
        app.alerts.firstMatch.buttons["Dismiss question"].tap()
        XCTAssertTrue(app.staticTexts["Cancelled"].waitForExistence(timeout: 5))
        message.tap()
        message.typeText("Wait for cancellation")
        run.tap()
        XCTAssertTrue(stop.wait(for: \.label, toEqual: "Stop run", timeout: 5))
        stop.tap()
        app.alerts.firstMatch.buttons["Stop run"].tap()
        XCTAssertTrue(app.staticTexts["Cancelled"].waitForExistence(timeout: 6))
        XCTAssertTrue(run.isEnabled)
        button("bot-terminal").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Colors"))
        button("active-close-terminal").tap()
        button("confirm-close").tap()
        button("close-now").tap()
    }

    func testWideGitHubBoardAndListShareResults() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad else { throw XCTSkip("Run on an iPad simulator.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try startProjectFixture()
        button("rail-tasks").tap()
        let issue = button("github-issue-5")
        let draft = button("github-pr-8")
        let closed = button("github-issue-2")
        let merged = button("github-pr-4")
        let toggle = button("github-list")
        XCTAssertEqual(toggle.label, "List")
        XCTAssertFalse(app.buttons["github-status"].exists)
        let columns = [issue, draft, closed, merged]
        for (index, item) in columns.enumerated() {
            XCTAssertTrue(item.isHittable)
            XCTAssertGreaterThanOrEqual(item.frame.height, 44)
            if index > 0 { XCTAssertLessThan(columns[index - 1].frame.maxX, item.frame.minX) }
        }
        capture("GitHub board", fold: false, fullDisplay: true)
        issue.press(forDuration: 0.7, thenDragTo: closed)
        XCTAssertFalse(app.alerts.firstMatch.exists || app.buttons["github-change"].exists)
        XCTAssertLessThan(issue.frame.maxX, draft.frame.minX)
        draft.tap()
        XCTAssertTrue(button("github-web").isHittable)
        XCTAssertFalse(app.buttons["github-change"].exists)
        button("BackButton").tap()
        toggle.tap()
        XCTAssertEqual(toggle.label, "Board")
        let status = button("github-status")
        status.tap()
        button("Drafts").tap()
        XCTAssertFalse(issue.exists)
        XCTAssertTrue(draft.isHittable)
        capture("GitHub list", fold: false, fullDisplay: true)
        toggle.tap()
        XCTAssertTrue(issue.waitForExistence(timeout: 4))
        XCTAssertTrue(draft.isHittable)
        XCTAssertLessThan(issue.frame.maxX, draft.frame.minX)
    }

    func testStartFromAGitHubIssueOrPullRequestWithALocalLink() throws {
        try startProjectFixture()
        button("terminal-menu").tap()
        button("workspace-tasks").tap()
        button("github-pr-8").tap()
        XCTAssertFalse(app.buttons["github-change"].exists)
        button("github-new-workspace").tap()
        let name = app.textFields["workspace-name"].firstMatch
        XCTAssertTrue(name.waitForExistence(timeout: 5))
        XCTAssertEqual((name.value as? String)?.lowercased(), "pr 8 group worktrees")
        let link = app.descendants(matching: .any)["workspace-link"].firstMatch
        XCTAssertTrue(link.label.contains("team/Orbit#8"))
        capture("Review the proposed pull request branch", fold: false)
        for _ in 0..<2 {
            try XCTUnwrap(app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable })
                .tap()
        }
        button("github-issue-5").tap()
        XCTAssertTrue(button("github-link").isHittable)
        button("github-new-workspace").tap()
        XCTAssertTrue(name.waitForExistence(timeout: 5))
        XCTAssertEqual((name.value as? String)?.lowercased(), "issue 5 keep the first workspace")
        XCTAssertTrue(link.label.contains("team/Orbit#5"))
        capture("Confirm local issue workspace", fold: false)
        // The branch has the same suffix. Check the actual checkout folder.
        let destination = app.staticTexts.matching(
            NSPredicate(
                format: "label BEGINSWITH %@ AND label ENDSWITH %@",
                "~/Moonship Workspaces/projects-", "/issue-5-keep-the-first-workspace"
            )
        ).firstMatch
        let create = button("workspace-create")
        if create.frame.minY - name.frame.maxY < 440 {
            // A short cover display needs to scroll past the branch first.
            if !destination.isHittable { app.swipeUp() }
        }
        XCTAssertTrue(destination.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertLessThan(destination.frame.maxY, create.frame.minY, app.debugDescription)
        XCTAssertTrue(destination.isHittable)
        create.tap()
        let overview = button("terminal-overview")
        let match = NSPredicate(
            format: "value CONTAINS 'ms/issue-5-keep-the-first-workspace' OR value CONTAINS 'Issue 5 Keep'")
        wait(for: [expectation(for: match, evaluatedWith: overview)], timeout: 8)
        button("terminal-menu").tap()
        button("workspace-tasks").tap()
        button("github-issue-5").tap()
        XCTAssertTrue(button("github-unlink").isHittable)
        XCTAssertEqual(button("github-change").label, "Close issue")
        capture("Linked locally with issue still open", fold: false)
    }

    func testGitHubTaskStatusFilterOnPhone() throws {
        guard UIDevice.current.userInterfaceIdiom == .phone else { throw XCTSkip("Run on a phone simulator.") }
        try startProjectFixture()
        button("terminal-menu").tap()
        button("workspace-tasks").tap()
        let issue = button("github-issue-5")
        let status = button("github-status")
        XCTAssertEqual(status.label, "Filter by status")
        XCTAssertEqual(status.value as? String, "All statuses")
        XCTAssertFalse(app.buttons["github-list"].exists)
        XCTAssertGreaterThanOrEqual(status.frame.height, 44)
        status.tap()
        button("Drafts").tap()
        XCTAssertTrue(issue.waitForNonExistence(timeout: 4))
        XCTAssertTrue(button("github-pr-8").isHittable)
        XCTAssertFalse(app.buttons["github-pr-4"].exists)
        capture("GitHub drafts", fold: false, fullDisplay: true)
        status.tap()
        button("Closed").tap()
        XCTAssertTrue(button("github-issue-2").isHittable)
        XCTAssertFalse(app.buttons["github-pr-8"].exists)
        status.tap()
        button("Merged").tap()
        XCTAssertTrue(button("github-pr-4").isHittable)
        XCTAssertFalse(app.buttons["github-issue-2"].exists)
        status.tap()
        button("All statuses").tap()
        XCTAssertTrue(issue.waitForExistence(timeout: 4))
        XCTAssertTrue(button("github-pr-8").isHittable)
    }

    func testGitHubTasksKeepPullRequestsReadOnlyAndConfirmIssueChanges() throws {
        try startProjectFixture()
        button("terminal-menu").tap()
        button("workspace-tasks").tap()
        let issue = button("github-issue-5")
        let pull = button("github-pr-8")
        XCTAssertTrue(issue.label.contains("Keep the first workspace"))
        XCTAssertTrue(pull.label.contains("Group worktrees"))
        capture("GitHub tasks", fold: false, fullDisplay: true)
        pull.tap()
        XCTAssertTrue(button("github-web").isHittable)
        XCTAssertFalse(app.buttons["github-change"].exists)
        try XCTUnwrap(app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable })
            .tap()
        issue.tap()
        button("github-link").tap()
        XCTAssertTrue(button("github-unlink").isHittable)
        let change = button("github-change")
        change.tap()
        let alert = app.alerts.firstMatch
        XCTAssertTrue(alert.waitForExistence(timeout: 4))
        XCTAssertTrue(alert.label.contains("team/Orbit#5"))
        capture("Confirm shared issue change", fold: false, fullDisplay: true)
        alert.buttons["Cancel"].tap()
        XCTAssertEqual(change.label, "Close issue")
        change.tap()
        alert.buttons["Close issue"].tap()
        XCTAssertTrue(change.wait(for: \.label, toEqual: "Reopen issue", timeout: 6))
        change.tap()
        alert.buttons["Reopen issue"].tap()
        XCTAssertTrue(change.wait(for: \.label, toEqual: "Close issue", timeout: 6))
        try XCTUnwrap(app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable })
            .tap()
        button("Close").tap()
        showProjects()
        button("rail-board").tap()
        let card = button("board-card-Projects")
        XCTAssertTrue((card.value as? String)?.contains("team/Orbit#5") == true)
        XCTAssertTrue((card.value as? String)?.contains("In progress") == true)
        // A local link can outlive the issue or the repository. Removing
        // it here must not require another GitHub listing.
        button("board-move-Projects").tap()
        button("Unlink from workspace").tap()
        let unlinked = expectation(for: NSPredicate(format: "NOT (value CONTAINS 'team/Orbit#5')"), evaluatedWith: card)
        wait(for: [unlinked], timeout: 5)
        XCTAssertTrue((card.value as? String)?.contains("In progress") == true)
    }

    func testPhoneWorkspaceTabsReachEveryPaneWithoutOpeningASheet() throws {
        guard UIDevice.current.userInterfaceIdiom == .phone else { throw XCTSkip("Use a phone display.") }
        try start()
        let overview = button("terminal-overview")
        let home = button("workspace-tab-1")
        let working = button("workspace-tab-2")
        let review = button("workspace-tab-3")
        XCTAssertTrue(home.isSelected)
        let context = try XCTUnwrap(overview.value as? String)
        XCTAssertTrue(context.contains("Projects") && context.contains("main"))
        for tab in [home, working, review, button("workspace-new-terminal")] {
            XCTAssertTrue(tab.isHittable, tab.identifier)
            XCTAssertGreaterThanOrEqual(tab.frame.height, 44)
            XCTAssertGreaterThanOrEqual(tab.frame.width, 44)
        }
        XCTAssertTrue((working.value as? String)?.contains("Working") == true)
        XCTAssertTrue((review.value as? String)?.contains("Needs a reply") == true)
        capture("Workspace with three tabs")
        working.tap()
        XCTAssertTrue(working.wait(for: \.isSelected, toEqual: true, timeout: 4))
        XCTAssertTrue(overview.label.contains("Keyboard"))
        let grid = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(grid.isHittable)
        review.tap()
        XCTAssertTrue(review.wait(for: \.isSelected, toEqual: true, timeout: 4))
        XCTAssertTrue(overview.label.contains("Review"))
        XCTAssertFalse(grid.exists)
        XCTAssertEqual(button("active-close-terminal").value as? String, "Review")
        capture("Agent waiting in selected tab")
        button("workspace-files").tap()
        XCTAssertTrue(button("project-file-Guide.md").isHittable)
        button("Close").tap()
        home.tap()
        XCTAssertTrue(home.wait(for: \.isSelected, toEqual: true, timeout: 4))
        XCTAssertTrue(overview.label.contains("Moonship"))
    }

    func testConsultationTabKeepsItsQuestionAndDraftWhenSwitchingToTerminal() throws {
        try start()
        button("agents").tap()
        button("agent-provider").tap()
        button("orbit-check").tap()
        app.descendants(matching: .any)["agent-new-tab"].firstMatch.tap()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        field.typeText("Ask for a color")
        button("agent-send").tap()
        let question = app.staticTexts["Which color?"].firstMatch
        XCTAssertTrue(question.waitForExistence(timeout: 12), app.debugDescription)
        button("Close").tap()
        let tab = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-'")).allElementsBoundByIndex
        let chat = try XCTUnwrap(tab.last)
        XCTAssertFalse(["workspace-tab-1", "workspace-tab-2", "workspace-tab-3"].contains(chat.identifier))
        if !chat.isHittable { button("workspace-tab-1").swipeLeft() }
        chat.tap()
        XCTAssertTrue(question.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertTrue(chat.isSelected)
        XCTAssertFalse(app.buttons["keyboard"].exists)
        capture("Consultation in a workspace tab")
        field.tap()
        field.typeText("Teal")
        let terminal = button("show-agent-terminal")
        XCTAssertTrue(terminal.isHittable)
        terminal.tap()
        let id = chat.identifier.replacingOccurrences(of: "workspace-tab-", with: "")
        let grid = app.descendants(matching: .any)["terminal-canvas-" + id].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5) && grid.isHittable)
        XCTAssertFalse(field.exists)
        capture("Terminal behind the same conversation")
        button("show-agent-chat").tap()
        XCTAssertTrue(question.waitForExistence(timeout: 6))
        XCTAssertEqual(field.value as? String, "Teal")
        let send = button("agent-send")
        XCTAssertTrue(send.isEnabled)
        send.tap()
        XCTAssertTrue(app.staticTexts["Moonship • ask • Teal"].firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(send.isEnabled)
        capture("Agent reply without leaving the tab")
    }

    private func createConversation(_ message: String) -> XCUIElement {
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        button("workspace-new-terminal").tap()
        let start = button("New conversation")
        XCTAssertTrue(button("New agent tab").isHittable && button("New terminal").isHittable)
        capture("Create in this workspace", fold: false)
        start.tap()
        let destination = app.staticTexts["conversation-destination"].firstMatch
        XCTAssertTrue(destination.waitForExistence(timeout: 4))
        XCTAssertTrue(destination.label.contains("Projects") && destination.label.contains("Studio"))
        button("agent-provider").tap()
        button("orbit-check").tap()
        XCTAssertTrue(field.isHittable)
        XCTAssertFalse(button("agent-send").isEnabled)
        field.tap()
        field.typeText(message)
        capture("Conversation before sending", fold: false)
        button("agent-send").tap()
        let tab = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'workspace-tab-' AND label CONTAINS %@", message)
        ).firstMatch
        XCTAssertTrue(tab.waitForExistence(timeout: 9), app.debugDescription)
        XCTAssertTrue(tab.isSelected && tab.isHittable)
        XCTAssertTrue(button("show-agent-terminal").isHittable)
        return tab
    }

    func testProjectSearchReturnsToTheConversationByTitle() throws {
        try startProjectFixture()
        let title = "Review checkout discounts"
        let chat = createConversation(title)
        let tab = chat.identifier
        let terminal = tab.replacingOccurrences(of: "workspace-tab-", with: "terminal-")
        XCTAssertTrue(app.staticTexts["Moonship • ask • " + title].firstMatch.waitForExistence(timeout: 8))
        showProjects()
        let project = button("project-workspace-Projects")
        let summary = try XCTUnwrap(project.value as? String)
        XCTAssertTrue(summary.contains("Working") && summary.contains("Needs a reply"), summary)
        XCTAssertFalse(app.buttons[terminal].exists)
        button("project-disclosure-Projects").tap()
        let session = button(terminal)
        XCTAssertTrue(session.label.contains(title), session.label)
        XCTAssertTrue(session.isSelected)
        capture("Select a named conversation from Projects", fold: false, fullDisplay: true)
        button("list-search").tap()
        let search = app.textFields["command-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5))
        search.tap()
        search.typeText("discounts main")
        let match = app.buttons.matching(NSPredicate(format: "label CONTAINS %@", title)).firstMatch
        XCTAssertTrue(match.waitForExistence(timeout: 4))
        capture("Find by question and branch", fold: false)
        match.tap()
        XCTAssertTrue(button(tab).isSelected)
        XCTAssertTrue(button("show-agent-terminal").isHittable)
    }

    func testFollowUpsStayInTheConversationWithExplicitPermissionForEveryTask() throws {
        try startProjectFixture()
        let chat = createConversation("Check timing")
        let id = chat.identifier
        XCTAssertTrue(app.staticTexts["Moonship • ask • Check timing"].firstMatch.waitForExistence(timeout: 8))
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        button("Task").tap()
        XCTAssertTrue(app.staticTexts["May edit files"].firstMatch.waitForExistence(timeout: 3))
        field.tap()
        field.typeText("Apply blue")
        button("agent-send").tap()
        XCTAssertTrue(app.staticTexts["Moonship • assign • Apply blue"].firstMatch.waitForExistence(timeout: 8))
        XCTAssertTrue(button(id).isSelected && button("Ask").isSelected)
        capture("Explicit task in the same conversation")
        field.tap()
        field.typeText("Check again")
        button("agent-send").tap()
        let latest = app.staticTexts["Moonship • ask • Check again"].firstMatch
        XCTAssertTrue(latest.waitForExistence(timeout: 8))
        XCTAssertTrue(button(id).isSelected)
        capture("Follow up in Ask mode", fold: false)
        XCTAssertEqual(app.buttons.matching(identifier: "quote-answer").count, 1)
        XCTAssertTrue(button("quote-answer").isHittable)
        let earlier = app.buttons.matching(identifier: "earlier-answer-actions").allElementsBoundByIndex
        try XCTUnwrap(earlier.last(where: \.isHittable)).tap()
        XCTAssertTrue(button("Read aloud").isHittable)
        XCTAssertTrue(button("Quote answer").isHittable)
        button("Copy").tap()
        XCTAssertLessThanOrEqual(latest.frame.maxY, button("Ask").frame.minY - 6)
        field.tap()
        field.typeText("Keep this as a draft")
        XCTAssertLessThanOrEqual(latest.frame.maxY, button("Ask").frame.minY - 6)
        XCTAssertTrue(latest.isHittable)
        capture("Continue typing without obscuring the answer", fold: false)
    }

    func testNewConversationsFromPlusStayInTheirOwnTabs() throws {
        try start()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        let first = createConversation("Compare displays")
        XCTAssertTrue(button("open-table").isHittable)
        field.tap()
        field.typeText("Keep this for the display review")
        let second = createConversation("Ask for a color")
        XCTAssertTrue(app.staticTexts["Which color?"].firstMatch.waitForExistence(timeout: 8))
        XCTAssertFalse(button("agent-send").isEnabled)
        field.tap()
        field.typeText("Indigo")
        XCTAssertTrue(first.isHittable)
        first.tap()
        let draft = NSPredicate(format: "value == %@", "Keep this for the display review")
        wait(for: [expectation(for: draft, evaluatedWith: field)], timeout: 5)
        XCTAssertTrue(app.buttons["open-table"].firstMatch.waitForExistence(timeout: 5))
        capture("Return to the first agent")
        second.tap()
        XCTAssertTrue(app.staticTexts["Which color?"].firstMatch.waitForExistence(timeout: 5))
        XCTAssertEqual(field.value as? String, "Indigo")
        capture("Return to the second agent", fold: false)
    }

    func testAnAnswerFromAnotherClientRequiresReviewOfTheUnsentFollowUp() throws {
        try startProjectFixture()
        let chat = createConversation("Review the colors")
        let number = try XCTUnwrap(UInt32(chat.identifier.replacingOccurrences(of: "workspace-tab-", with: "")))
        XCTAssertTrue(app.staticTexts["Moonship • ask • Review the colors"].firstMatch.waitForExistence(timeout: 8))
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        button("Task").tap()
        field.tap()
        field.typeText("Keep this draft")
        // Simulate a second client on the same isolated computer. A new
        // answer can be ready before the conversation comes back on screen.
        button("terminal-overview").tap()
        button("overview-terminal-1").tap()
        button("keyboard").tap()
        app.typeText("moonship ask --async @\(number) 'Review another option'\n")
        button("terminal-overview").tap()
        button("overview-terminal-\(number)").tap()
        XCTAssertTrue(app.staticTexts["Moonship • ask • Review another option"].firstMatch.waitForExistence(timeout: 10))
        let send = button("agent-send")
        XCTAssertFalse(send.isEnabled)
        XCTAssertEqual(field.value as? String, "Keep this draft")
        button("Review draft").tap()
        XCTAssertTrue(app.staticTexts["Moonship • ask • Review another option"].firstMatch.waitForExistence(timeout: 5))
        capture("Review draft beside a changed answer", fold: false)
        button("Use draft here").tap()
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: true, timeout: 5))
        XCTAssertTrue(button("Ask").isSelected)
        XCTAssertFalse(app.staticTexts["Moonship • ask • Keep this draft"].exists)
        send.tap()
        XCTAssertTrue(app.staticTexts["Moonship • ask • Keep this draft"].firstMatch.waitForExistence(timeout: 8))
    }

    func testMentionSuggestsOnlyProjectPathsAndWaitsForSend() throws {
        try startProjectFixture()
        button("workspace-new-terminal").tap()
        button("New conversation").tap()
        button("agent-provider").tap()
        button("orbit-check").tap()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        field.tap()
        field.typeText("Check @Gui")
        let path = button("mention-Guide.md")
        XCTAssertTrue(path.isHittable)
        assertAboveKeyboard(path)
        XCTAssertFalse(app.buttons["mention-Window.swift"].exists)
        capture("Project path suggestions above the keyboard", fold: false)
        path.tap()
        XCTAssertTrue(path.waitForNonExistence(timeout: 3))
        XCTAssertTrue(app.staticTexts["Guide.md"].firstMatch.waitForExistence(timeout: 4))
        XCTAssertEqual(field.value as? String, "Check ")
        let send = button("agent-send")
        assertAboveKeyboard(send)
        XCTAssertFalse(app.staticTexts["# Orbit"].exists)
        capture("Ready to ask about one path", fold: false)
        send.tap()
        let answer = app.staticTexts.matching(
            NSPredicate(format: "label BEGINSWITH 'Moonship • ask • ' AND label CONTAINS '/Guide.md'")
        ).firstMatch
        XCTAssertTrue(answer.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(answer.label.contains("Orbit"))
        field.tap()
        field.typeText("Review @Win")
        button("mention-Window.swift").tap()
        XCTAssertTrue(app.staticTexts["Window.swift"].firstMatch.waitForExistence(timeout: 4))
        button("Remove from draft").tap()
        XCTAssertFalse(app.staticTexts["Window.swift"].exists)
        XCTAssertEqual(field.value as? String, "Review ")
    }

    func testWideWorkspaceKeepsProjectsTabsAndFilesBesideTheSplit() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad else { throw XCTSkip("Run on an iPad simulator.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try start()
        capture("Landscape workspace", fold: false, fullDisplay: true)
        let rail = button("rail-projects")
        let project = button("project-workspace-Projects")
        let split = button("workspace-tab-1")
        XCTAssertTrue(split.isSelected)
        XCTAssertEqual(split.label, "2 panes")
        XCTAssertTrue((split.value as? String)?.contains("Moonship") == true)
        XCTAssertFalse(app.buttons["terminal-1"].exists)
        let tab = button("workspace-tab-3")
        let files = button("inspector-files")
        let guide = button("inspector-file-Guide.md")
        let first = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let second = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(first.isHittable && second.isHittable && guide.isHittable)
        XCTAssertLessThanOrEqual(rail.frame.maxX, project.frame.minX)
        XCTAssertLessThanOrEqual(project.frame.maxX, first.frame.minX)
        XCTAssertLessThanOrEqual(tab.frame.maxX, files.frame.minX)
        XCTAssertLessThanOrEqual(second.frame.maxX, guide.frame.minX)
        let status = app.staticTexts["workspace-status"].firstMatch
        XCTAssertTrue(status.label.contains("Studio"))
        XCTAssertGreaterThanOrEqual(status.frame.minY, second.frame.maxY)
        tab.tap()
        let title = app.buttons["terminal-overview"].firstMatch
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 4))
        XCTAssertFalse(second.exists)
        XCTAssertTrue(split.label.contains("Moonship"))
        XCTAssertFalse(app.buttons["terminal-3"].exists)
        revealProjectTerminals()
        XCTAssertTrue(button("terminal-3").isSelected)
        XCTAssertFalse(button("terminal-1").isSelected)
        button("project-disclosure-Projects").tap()
        capture("Selected agent tab", fold: false, fullDisplay: true)
        button("workspace-tab-1").tap()
        XCTAssertTrue(first.waitForExistence(timeout: 4) && second.isHittable)
        XCTAssertTrue(guide.waitForExistence(timeout: 4))
        XCTAssertEqual(button("project-add").frame.midY, button("list-search").frame.midY, accuracy: 1)
        guide.tap()
        XCTAssertTrue(button("workspace-file-Guide.md").isSelected)
        let editor = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 5) && guide.isHittable)
        XCTAssertTrue((editor.value as? String)?.contains("Review together") == true)
        XCTAssertFalse(button("project-save").isEnabled)
        capture("File from inspector", fold: false, fullDisplay: true)
        button("close-workspace-file").tap()
        XCTAssertTrue(split.wait(for: \.isSelected, toEqual: true, timeout: 4))
        XCTAssertTrue(first.waitForExistence(timeout: 4) && second.isHittable)
    }

    func testInspectorTracksBranchChangesAndKeepsUnsavedEdits() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad,
            ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1"
        else { throw XCTSkip("Run on an iPad with the isolated project files fixture.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try start()
        let project = button("project-workspace-Projects")
        let original = project.label
        let file = button("inspector-file-Current.md")
        file.tap()
        let editor = app.textViews["source-editor"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 6))
        editor.tap()
        editor.typeText("Local edit ")
        let edited = try XCTUnwrap(editor.value as? String)
        XCTAssertTrue(edited.contains("Local edit"))
        button("project-hide").tap()
        let tab = button("workspace-file-Current.md")
        button("workspace-tab-1").tap()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("git switch -q baseline\n")
        button("keyboard").tap()
        let branch = expectation(for: NSPredicate(format: "label CONTAINS 'baseline'"), evaluatedWith: project)
        wait(for: [branch], timeout: 9)
        XCTAssertTrue(button("inspector-file-Guide.md").exists)
        XCTAssertTrue(file.waitForNonExistence(timeout: 6))
        tab.tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 6))
        XCTAssertEqual(editor.value as? String, edited)
        XCTAssertFalse(button("project-save").isEnabled)
        button("workspace-tab-1").tap()
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText("git switch -q -\n")
        XCTAssertTrue(project.wait(for: \.label, toEqual: original, timeout: 9))
        button("keyboard").tap()
        XCTAssertTrue(file.wait(for: \.isHittable, toEqual: true, timeout: 6))
        file.tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 6))
        XCTAssertEqual(editor.value as? String, edited)
        XCTAssertTrue(button("project-save").isEnabled)
    }

    func testWorkspaceInspectorExpandsProjectSourcesAndFindsALine() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad,
            ProcessInfo.processInfo.environment["MS_TEST_PROJECT_FILES"] == "1"
        else { throw XCTSkip("Run on an iPad with the isolated project files fixture.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try start()
        let sources = button("inspector-folder-Sources")
        XCTAssertLessThan(sources.frame.maxY, button("inspector-file-Conflict.txt").frame.minY)
        XCTAssertEqual(sources.value as? String, "Collapsed")
        sources.tap()
        button("inspector-folder-Sources/Views").tap()
        let orbit = button("inspector-file-Sources/Views/Orbit.swift")
        XCTAssertTrue(orbit.isHittable)
        XCTAssertEqual(sources.value as? String, "Expanded")
        capture("Workspace and file tree", fold: false, fullDisplay: true)
        sources.tap()
        XCTAssertTrue(orbit.waitForNonExistence(timeout: 4))
        let search = app.textFields["project-search"].firstMatch
        // Hit near the edge of the 44 pt field, outside the text glyphs.
        let center = search.coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5))
        center.withOffset(CGVector(dx: 0, dy: -20)).tap()
        app.typeText("orb:3")
        XCTAssertTrue(orbit.wait(for: \.isHittable, toEqual: true, timeout: 5))
        orbit.tap()
        let position = app.staticTexts["project-position"].firstMatch
        XCTAssertTrue(position.wait(for: \.label, toEqual: "Ln 3, Col 1", timeout: 5))
        capture("Read a source file beside the inspector", fold: false, fullDisplay: true)
        search.tap()
        app.typeText(XCUIKeyboardKey.delete.rawValue + "1")
        XCTAssertTrue(orbit.wait(for: \.isEnabled, toEqual: true, timeout: 5))
        orbit.tap()
        XCTAssertTrue(position.wait(for: \.label, toEqual: "Ln 1, Col 1", timeout: 5))
        button("close-workspace-file").tap()
        XCTAssertTrue(button("workspace-tab-1").isSelected)
    }

    func testReviewAndInspectServicesBesideTheWorkspace() throws {
        guard UIDevice.current.userInterfaceIdiom == .pad else { throw XCTSkip("Run on an iPad simulator.") }
        XCUIDevice.shared.orientation = .landscapeLeft
        defer { XCUIDevice.shared.orientation = .portrait }
        try start()
        let terminal = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        button("inspector-changes").tap()
        let working = button("inspector-working-Window.swift")
        XCTAssertTrue(working.isHittable && terminal.isHittable)
        capture("Changes beside terminal", fold: false, fullDisplay: true)
        working.tap()
        XCTAssertTrue(button("patch-search").isHittable)
        button("Close").tap()
        // With the file tree fixture, the untracked source files push
        // the staged section below the fold.
        XCTAssertTrue(working.wait(for: \.isHittable, toEqual: true, timeout: 5))
        let staged = app.buttons["inspector-staged-Window.swift"].firstMatch
        if !staged.exists || !staged.isHittable {
            app.collectionViews.containing(.button, identifier: working.identifier).firstMatch.swipeUp()
        }
        XCTAssertTrue(staged.wait(for: \.isHittable, toEqual: true, timeout: 5))
        staged.tap()
        XCTAssertTrue(button("patch-search").isHittable)
        button("Close").tap()
        button("inspector-servers").tap()
        XCTAssertTrue(button("running-server").isHittable)
        XCTAssertTrue(terminal.isHittable)
        capture("Workspace servers", fold: false, fullDisplay: true)
        button("inspector-ports").tap()
        XCTAssertTrue(button("inspector-manage-ports").isHittable)
        let original = terminal.frame
        button("inspector-hide").tap()
        XCTAssertTrue(button("inspector-show").isHittable)
        XCTAssertGreaterThan(terminal.frame.width, original.width)
        button("inspector-show").tap()
        XCTAssertTrue(button("inspector-ports").isSelected)
        button("inspector-files").tap()
        XCTAssertTrue(button("inspector-file-Guide.md").isHittable)
        XCTAssertTrue(terminal.isHittable)
    }

    func testDirectSidebarInTurkish() throws {
        try useDirectOnly(turkish: true)
        backgroundAndReturn()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 10), app.debugDescription)
        try switchFromSidebar()
    }

    private func revealProjectTerminals() {
        let disclosure = button("project-disclosure-Projects")
        if ["Show terminals", "Terminalleri göster"].contains(disclosure.label) { disclosure.tap() }
    }

    private func switchFromSidebar() throws {
        func choose(_ id: Int, _ title: String) {
            let active = app.buttons["terminal-overview"].firstMatch
            let back = app.buttons["BackButton"].firstMatch
            let compact = back.exists && back.isHittable
            let row = app.buttons["terminal-\(id)"].firstMatch
            let list = app.scrollViews["terminal-list-scroll"].firstMatch
            if compact {
                back.tap()
                XCTAssertTrue(active.waitForNonExistence(timeout: 4), app.debugDescription)
            } else if !list.isHittable {
                connectSimulatedKeyboard()
                app.typeKey("s", modifierFlags: [.command, .control])
            }
            let footer = app.buttons["list-computers"].firstMatch
            XCTAssertTrue(footer.waitForExistence(timeout: 4) && list.exists, app.debugDescription)
            revealProjectTerminals()
            if app.buttons["rail-projects"].firstMatch.exists {
                XCTAssertLessThanOrEqual(footer.frame.maxX, list.frame.minX + 1)
            } else {
                XCTAssertLessThanOrEqual(list.frame.maxY, footer.frame.minY + 1)
            }
            // Long-lived helpers may push the next session below the fold.
            // Reveal it before the only tap. A partially visible row can
            // be marked hittable with its center behind a toolbar.
            for _ in 0..<5 where row.exists && !list.frame.contains(row.frame) {
                if row.frame.maxY > list.frame.maxY {
                    list.swipeUp(velocity: .slow)
                } else if row.frame.minY < list.frame.minY {
                    list.swipeDown(velocity: .slow)
                } else {
                    break
                }
            }
            XCTAssertTrue(row.waitForExistence(timeout: 5) && row.isHittable, app.debugDescription)
            XCTAssertGreaterThanOrEqual(row.frame.minY + 1, list.frame.minY)
            XCTAssertLessThanOrEqual(row.frame.maxY, list.frame.maxY + 1)
            capture("Sidebar before " + title)
            row.tap()
            XCTAssertTrue(active.waitForExistence(timeout: 4), app.debugDescription)
            XCTAssertTrue(active.wait(for: \.label, toEqual: title + ", Studio", timeout: 4), app.debugDescription)
            if compact { XCTAssertTrue(row.waitForNonExistence(timeout: 4), app.debugDescription) }
            let canvas = app.descendants(matching: .any)["terminal-canvas-\(id)"].firstMatch
            XCTAssertTrue(canvas.waitForExistence(timeout: 4) && canvas.isHittable, app.debugDescription)
            XCTAssertTrue(button("keyboard").isHittable)
        }

        choose(2, "Keyboard")
        let token = "sidebar-" + UUID().uuidString.prefix(6)
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeText(String(token) + "\n")
        button("keyboard").tap()
        let echo = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        let received = expectation(for: NSPredicate(format: "value CONTAINS %@", String(token)), evaluatedWith: echo)
        wait(for: [received], timeout: 5)
        if capture("Sidebar receiving terminal") {
            XCTAssertEqual(button("terminal-overview").label, "Keyboard, Studio")
            XCTAssertTrue(try XCTUnwrap(echo.value as? String).contains(token))
        }
        choose(2, "Keyboard")
        choose(3, "Review")
        choose(1, "Moonship")
        let original = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertFalse(try XCTUnwrap(original.value as? String).contains(token))
    }

    // Use a real two-finger gesture. A button which presents the same
    // destinations cannot verify the terminal recognizer or its hit areas.
    func testPinchAcrossTerminalGroups() throws {
        try start()
        func canvas(_ id: Int) -> XCUIElement {
            app.descendants(matching: .any)["terminal-canvas-\(id)"].firstMatch
        }
        let grid = canvas(1)
        XCTAssertTrue(grid.waitForExistence(timeout: 6))
        grid.pinch(withScale: 0.4, velocity: -1.6)
        let second = button("zoom-terminal-2")
        let first = button("zoom-terminal-1")
        XCTAssertTrue(second.isHittable && first.isHittable)
        XCTAssertFalse(first.frame.intersects(second.frame))
        let roomy = min(app.frame.width, app.frame.height) >= 600
        XCTAssertEqual(first.frame.midY, second.frame.midY, accuracy: 2)
        XCTAssertLessThan(first.frame.midX, second.frame.midX)
        if !roomy { XCTAssertFalse(app.buttons["zoom-split-1"].exists) }
        capture("Pinch overview")
        // Start on both buttons. A gesture over the seam must keep
        // focus on the active side, including after changing selection.
        let pair = app.descendants(matching: .any)["zoom-group-1"].firstMatch
        XCTAssertTrue(pair.waitForExistence(timeout: 3), app.debugDescription)
        if !roomy {
            pair.pinch(withScale: 2.2, velocity: 2.4)
            XCTAssertTrue(grid.waitForExistence(timeout: 4), app.debugDescription)
            XCTAssertFalse(canvas(2).exists)
            grid.pinch(withScale: 0.4, velocity: -1.6)
            XCTAssertTrue(second.waitForExistence(timeout: 4))
        }
        second.pinch(withScale: 2.2, velocity: 2.4)
        let title = button("terminal-overview")
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5), app.debugDescription)
        XCTAssertTrue(canvas(2).waitForExistence(timeout: 4))
        XCTAssertFalse(grid.exists)
        capture("Focused pane")
        canvas(2).pinch(withScale: 0.39, velocity: -1.7)
        XCTAssertTrue(pair.waitForExistence(timeout: 4))
        if !roomy {
            pair.pinch(withScale: 2.2, velocity: 2.4)
            XCTAssertTrue(canvas(2).waitForExistence(timeout: 4), app.debugDescription)
            XCTAssertFalse(grid.exists)
            canvas(2).pinch(withScale: 0.39, velocity: -1.7)
        }
        if roomy {
            button("zoom-split-1").tap()
            XCTAssertTrue(grid.waitForExistence(timeout: 5) && grid.isHittable, app.debugDescription)
            XCTAssertTrue(canvas(2).isHittable)
            let left = canvas(1).frame
            let right = canvas(2).frame
            XCTAssertFalse(left.intersects(right), "First pane \(left), second pane \(right)\n\(app.debugDescription)")
            capture("Opened split")
            grid.pinch(withScale: 2.1, velocity: 2.5)
            XCTAssertTrue(title.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 5))
            XCTAssertTrue(canvas(2).waitForNonExistence(timeout: 4))
            grid.pinch(withScale: 0.42, velocity: -1.6)
        } else {
            button("zoom-terminal-1").tap()
            XCTAssertTrue(grid.waitForExistence(timeout: 5))
            XCTAssertFalse(canvas(2).exists)
            grid.pinch(withScale: 0.42, velocity: -1.6)
            let last = app.buttons["zoom-terminal-3"].firstMatch
            if !last.isHittable { presentedContent().swipeUp() }
        }
        button("zoom-terminal-3").tap()
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 5))
        XCTAssertTrue(canvas(3).waitForExistence(timeout: 3))
        XCTAssertTrue(button("keyboard").isHittable)
        canvas(3).pinch(withScale: 0.4, velocity: -1.6)
        let review = button("zoom-terminal-3")
        XCTAssertTrue(review.isHittable && review.isSelected, app.debugDescription)
        XCTAssertTrue(first.waitForExistence(timeout: 4))
        let a = first.frame
        let b = review.frame
        XCTAssertTrue(a.maxY <= b.minY || (a.maxX <= b.minX && a.minY < b.maxY), app.debugDescription)
        capture("Sidebar order with last selected")
    }

    func testSwipeBetweenPanes() throws {
        try start()
        let title = button("terminal-overview")
        let first = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let second = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(first.waitForExistence(timeout: 5))
        let wasSplit = second.exists
        if wasSplit { button("pane-fullscreen-1").tap() }
        XCTAssertFalse(second.exists)
        let input = app.textViews["terminal-input"].firstMatch
        if wasSplit { first.tap() } else { button("keyboard").tap() }
        XCTAssertTrue(input.waitForExistence(timeout: 4))
        first.swipeLeft()
        XCTAssertTrue(second.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(first.waitForNonExistence(timeout: 3))
        XCTAssertTrue(input.waitForExistence(timeout: 4))
        capture("Swipe to adjacent pane", fold: false)
        second.swipeRight()
        XCTAssertTrue(first.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(second.waitForNonExistence(timeout: 3))
        if wasSplit { button("pane-restore").tap() }
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 4))
        XCTAssertTrue(button("keyboard").isHittable)
    }

    func testPanelFullScreen() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let other = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 6))
        let sibling = other.exists
        let original = grid.frame
        let maximize = button("pane-fullscreen-1")
        XCTAssertTrue(maximize.isHittable, app.debugDescription)
        capture("Terminal expand button")
        maximize.tap()
        let exit = button("pane-restore")
        XCTAssertTrue(exit.isHittable)
        XCTAssertFalse(other.exists)
        XCTAssertFalse(app.buttons["keyboard"].exists)
        XCTAssertGreaterThan(grid.frame.width * grid.frame.height, original.width * original.height)
        capture("Full screen terminal")
        XCTAssertTrue(exit.isHittable)
        exit.tap()
        XCTAssertTrue(button("keyboard").isHittable)
        XCTAssertTrue(grid.isHittable)
        XCTAssertEqual(other.exists, sibling)
        capture("Restored terminal")
        if sibling {
            button("pane-fullscreen-2").tap()
            XCTAssertTrue(other.isHittable)
            XCTAssertFalse(grid.exists)
            button("pane-restore").tap()
            XCTAssertTrue(grid.waitForExistence(timeout: 4))
            XCTAssertEqual(button("terminal-overview").label, "Keyboard, Studio")
        }
    }

    func testSwitchTerminals() throws {
        try start()
        button("terminal-overview").tap()
        XCTAssertTrue(app.staticTexts["Review"].waitForExistence(timeout: 4), app.debugDescription)
        let create = button("overview-new-terminal")
        XCTAssertTrue(create.isHittable)
        XCTAssertGreaterThanOrEqual(create.frame.width, 44)
        XCTAssertGreaterThanOrEqual(create.frame.height, 44)
        capture("Overview")
        app.staticTexts["Review"].firstMatch.tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Review"))
        button("terminal-overview").tap()
        app.staticTexts["Moonship"].firstMatch.tap()
    }

    func testDrawingToCompose() throws {
        try start()
        button("more-keys").tap()
        button("draw-shortcut").tap()
        let pad = app.descendants(matching: .any)["drawing-pad"].firstMatch
        XCTAssertTrue(pad.waitForExistence(timeout: 3), app.debugDescription)
        capture("Drawing")
        let startPoint = pad.coordinate(withNormalizedOffset: .init(dx: 0.23, dy: 0.65))
        startPoint.press(forDuration: 0.12, thenDragTo: startPoint.withOffset(.init(dx: 118, dy: -103)))
        XCTAssertTrue(app.textViews["compose-message"].waitForExistence(timeout: 4), app.debugDescription)
        capture("Draw to compose")
    }

    private func visibleButton(_ identifier: String) -> XCUIElement {
        let target = app.buttons[identifier].firstMatch
        for _ in 0..<6 where !target.exists || !target.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(target.isHittable, identifier + " " + app.debugDescription)
        return target
    }

    private func assertAboveKeyboard(_ control: XCUIElement, file: StaticString = #filePath, line: UInt = #line) {
        let keyboard = app.keyboards.firstMatch
        XCTAssertTrue(control.waitForExistence(timeout: 4), file: file, line: line)
        let edge = keyboard.exists && !keyboard.frame.isEmpty ? keyboard.frame.minY : app.frame.maxY
        XCTAssertGreaterThanOrEqual(control.frame.height, 44, file: file, line: line)
        XCTAssertLessThanOrEqual(control.frame.maxY, edge - 4, file: file, line: line)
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
        visibleButton("welcome-pair").tap()
        visibleButton("pair-paste").tap()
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
        XCTAssertTrue(app.buttons["terminal-overview"].label.contains("Studio"))
        capture("Terminal without SSH")
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 6))
        directSettings()
        XCTAssertTrue(app.staticTexts["Direct · QUIC"].firstMatch.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.buttons["SSH only"].exists)
        capture("Verified QR connection")
        // On the Duo cover, the system places Back in the side controls.
        let back = app.buttons.matching(identifier: "BackButton").allElementsBoundByIndex.last { $0.isHittable }
        try XCTUnwrap(back, app.debugDescription).tap()
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 5))
        visibleButton("Close").tap()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 8))
        try reviewPatchInDraft()
    }

    func testFirstSignInPrefersDirect() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipTestFirstSignIn", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        connectSimulatedKeyboard()
        app.typeKey("k", modifierFlags: [.command, .shift])
        XCTAssertTrue(app.navigationBars["Computers"].waitForExistence(timeout: 5))
        directSettings()
        XCTAssertTrue(app.staticTexts["Direct · QUIC"].firstMatch.waitForExistence(timeout: 14), app.debugDescription)
        XCTAssertTrue(app.buttons["Automatic"].firstMatch.isSelected)
        capture("First login prefers Direct")
    }

    func testPairingReviewAndInvalidCodeRecovery() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR",
        ]
        app.launch()
        let pair = visibleButton("welcome-pair")
        XCTAssertEqual(pair.label, "Eşleme kodunu tara")
        capture("Pair welcome")
        pair.tap()
        _ = visibleButton("pair-paste")
        capture("Pair options")
        visibleButton("pair-paste").tap()
        let input = app.descendants(matching: .any)["pair-input"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 6))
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

    func testPairingManualPathAndBack() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        visibleButton("welcome-pair").tap()
        visibleButton("pair-manual").tap()
        let address = app.textFields["computer-address"].firstMatch
        XCTAssertTrue(address.waitForExistence(timeout: 5))
        address.tap()
        address.typeText("keep.local")
        let done = app.buttons["connection-keyboard-done"].firstMatch
        if done.isHittable { done.tap() }
        visibleButton("editor-pair").tap()
        _ = visibleButton("pair-paste")
        capture("Pair editor")
        button("pair-close").tap()
        waitForValue("keep.local", of: address)
        button("Cancel").tap()
        XCTAssertTrue(button("add-first-computer").isHittable)
    }

    func testPairingAnExistingComputerWithAnAlternateNetwork() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(en)", "-AppleLocale", "en_US",
        ]
        app.launch()
        func review(_ both: Bool) {
            visibleButton("pair-paste").tap()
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
            button("Close").tap()
            visibleButton("Manage computers").tap()
            visibleButton("computer-pair").tap()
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
        visibleButton("add-first-computer").tap()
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
        capture("Manual sign in")
    }

    func testWelcomeAndAddressInTurkish() throws {
        continueAfterFailure = false
        app.launchArguments = [
            "-MoonshipTestHost", "-MoonshipBlank", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR",
        ]
        app.launch()
        let first = button("add-first-computer")
        XCTAssertTrue(first.isHittable)
        XCTAssertTrue(button("welcome-settings").isHittable)
        XCTAssertEqual(first.label, "Bilgisayar ekle")
        capture("Welcome TR")
        first.tap()
        let save = button("save-computer")
        _ = visibleButton("computer-find")
        let address = app.textFields["computer-address"].firstMatch
        if !address.isHittable { presentedContent().swipeDown() }
        let username = app.textFields["computer-user"].firstMatch
        let port = app.textFields["computer-port"].firstMatch
        XCTAssertFalse(save.isEnabled)
        XCTAssertTrue(address.waitForExistence(timeout: 4))
        address.tap()
        address.typeText("mac.local\n")
        XCTAssertTrue(username.wait(for: \.isHittable, toEqual: true, timeout: 4))
        app.typeText("sample")
        waitForValue("sample", of: username)
        let accessory = app.buttons["connection-keyboard-done"].firstMatch
        if accessory.isHittable {
            XCTAssertLessThanOrEqual(username.frame.maxY, accessory.frame.minY - 4)
        }
        XCTAssertTrue(save.isEnabled)
        capture("Connection fields TR")
        if !port.isHittable { presentedContent().swipeUp() }
        port.tap()
        port.typeText("99999")
        waitForValue("99999", of: port)
        XCTAssertFalse(save.isEnabled)
        let hint = app.staticTexts["connection-hint"].firstMatch
        let range = app.staticTexts["connection-port-range"].firstMatch
        XCTAssertTrue(range.waitForExistence(timeout: 3))
        XCTAssertTrue(range.isHittable)
        XCTAssertFalse(hint.exists)
        XCTAssertGreaterThanOrEqual(range.frame.minY, port.frame.maxY - 1)
        capture("Invalid port TR")
        let done = app.buttons["connection-keyboard-done"].firstMatch
        XCTAssertTrue(done.isHittable)
        done.tap()
        XCTAssertTrue(hint.waitForExistence(timeout: 4))
        XCTAssertFalse(range.exists)
        XCTAssertFalse(save.isEnabled)
        XCTAssertTrue(app.staticTexts["Kullanıcı adı"].firstMatch.exists)
    }

    func testKeyboardToWorkspaceInTurkish() throws {
        continueAfterFailure = false
        app.launchArguments = ["-MoonshipTestHost", "-AppleLanguages", "(tr)", "-AppleLocale", "tr_TR"]
        app.launch()
        XCTAssertTrue(app.buttons["keyboard"].waitForExistence(timeout: 12), app.debugDescription)
        button("keyboard").tap()
        let escape = button("strip-key-1")
        XCTAssertTrue(escape.isHittable)
        XCTAssertGreaterThanOrEqual(escape.frame.width, 44)
        XCTAssertGreaterThanOrEqual(escape.frame.height, 44)
        capture("Key strip TR")
        button("terminal-menu").tap()
        let commands = button("workspace-commands")
        XCTAssertTrue(commands.isHittable)
        XCTAssertTrue(app.keyboards.firstMatch.waitForNonExistence(timeout: 4))
        capture("Workspace tools TR")
        let settings = visibleButton("terminal-settings")
        XCTAssertGreaterThanOrEqual(settings.frame.height, 44)
        settings.tap()
        XCTAssertTrue(app.navigationBars["Ayarlar"].waitForExistence(timeout: 4), app.debugDescription)
        capture("Settings TR")
        button("Kapat").tap()
        button("terminal-menu").tap()
        // The iPad rail has its own Computers button behind the sheet.
        let computers = visibleButton("workspace-computers")
        XCTAssertEqual(computers.label, "Bilgisayarlar")
        XCTAssertGreaterThanOrEqual(computers.frame.height, 44)
        capture("Workspace destinations TR")
        computers.tap()
        XCTAssertTrue(app.navigationBars["Bilgisayarlar"].waitForExistence(timeout: 5), app.debugDescription)
    }

    func testDrawingGuide() throws {
        try start()
        button("more-keys").tap()
        button("draw-shortcut").tap()
        button("drawing-guide").tap()
        XCTAssertTrue(app.navigationBars["Drawn shortcuts"].waitForExistence(timeout: 5))
        capture("Drawn shortcuts guide")
        button("Close").tap()
        XCTAssertTrue(button("drawing-cancel").isHittable)
        button("drawing-cancel").tap()
        XCTAssertTrue(button("terminal-overview").isHittable)
    }

    func testOverviewFilter() throws {
        try start()
        button("terminal-overview").tap()
        button("overview-filter").tap()
        let field = app.descendants(matching: .any)["overview-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 3), app.debugDescription)
        field.tap()
        field.typeText("no-such-window")
        let reset = button("overview-clear-search")
        XCTAssertTrue(reset.isHittable)
        XCTAssertFalse(app.buttons["overview-new-terminal"].exists)
        capture("No matching terminals")
        reset.tap()
        XCTAssertTrue(button("overview-terminal-1").exists)
        field.tap()
        field.typeText("review studio")
        let result = button("overview-terminal-3")
        XCTAssertTrue(result.isHittable, app.debugDescription)
        XCTAssertFalse(app.buttons["overview-terminal-1"].exists)
        capture("Filtered terminals")
        button("overview-clear").tap()
        XCTAssertTrue(app.buttons["overview-terminal-1"].waitForExistence(timeout: 3))
        button("overview-filter").tap()
        XCTAssertTrue(field.waitForNonExistence(timeout: 3))
        button("overview-terminal-1").tap()
        XCTAssertTrue(button("terminal-overview").isHittable)
    }

    func testLiveSearchAndKeyboardRotation() throws {
        let device = XCUIDevice.shared
        let initial = device.orientation
        defer {
            device.orientation =
                [.portrait, .portraitUpsideDown, .landscapeLeft, .landscapeRight].contains(initial)
                ? initial : .portrait
        }
        try pairDirect()
        visibleButton("connection-live").tap()
        XCTAssertTrue(app.buttons["live-filter"].waitForExistence(timeout: 8))
        button("live-filter").tap()
        let field = app.descendants(matching: .any)["live-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("nothing-matches")
        let reset = button("live-clear-search")
        XCTAssertTrue(reset.isHittable)
        capture("No matching windows")
        reset.tap()
        XCTAssertTrue(button("live-source-sample-web").exists)
        field.tap()
        field.typeText("simulator")
        let item = button("live-source-sample-sim")
        XCTAssertTrue(item.isHittable)
        XCTAssertFalse(app.buttons["live-source-sample-web"].exists)
        capture("Filtered windows")
        item.tap()
        let canvas = app.descendants(matching: .any)["live-canvas"].firstMatch
        XCTAssertTrue(canvas.waitForExistence(timeout: 8), app.debugDescription)
        button("live-control").tap()
        button("live-keyboard").tap()
        let input = app.textFields["live-input"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 4), app.debugDescription)
        input.tap()
        input.typeText("preview")
        let send = button("live-send")
        XCTAssertTrue(send.isHittable && send.isEnabled)
        capture("Live text")
        device.orientation = .landscapeLeft
        waitForValue("preview", of: input)
        XCTAssertTrue(send.isHittable && button("live-release").isHittable, app.debugDescription)
        XCTAssertGreaterThan(canvas.frame.height, 50)
        XCTAssertFalse(canvas.frame.intersects(input.frame))
        captureDisplay("Live text landscape")
        send.tap()
        XCTAssertTrue(send.wait(for: \.isEnabled, toEqual: false, timeout: 3))
        device.orientation = .portrait
        button("live-release").tap()
        XCTAssertTrue(input.waitForNonExistence(timeout: 4))
        button("live-close").tap()
    }

    func testWorkspaceToolGroupsInTurkish() throws {
        try start(turkish: true)
        button("terminal-menu").tap()
        let groups = [
            ("workspace-project-tools", ["workspace-board", "workspace-tasks", "workspace-bots", "terminal-new"]),
            ("workspace-file-tools", ["project-open", "workspace-servers", "workspace-ports"]),
            ("workspace-computer-tools", ["remote-desktop", "workspace-computers", "terminal-settings"]),
        ]
        var bottom: CGFloat = 0
        for (id, controls) in groups {
            let group = app.otherElements[id].firstMatch
            XCTAssertTrue(group.waitForExistence(timeout: 4), id)
            XCTAssertGreaterThanOrEqual(group.frame.minY, bottom)
            bottom = group.frame.maxY
            for name in controls {
                let control = group.buttons[name].firstMatch
                XCTAssertTrue(control.isHittable, name)
                XCTAssertGreaterThanOrEqual(control.frame.width, 44, name)
                XCTAssertGreaterThanOrEqual(control.frame.height, 44, name)
            }
        }
        capture("Workspace tools in Turkish", fold: false, fullDisplay: true)
        button("workspace-board").tap()
        XCTAssertTrue(button("board-card-Projects").isHittable)
    }

    func testWorkspaceToolsInLargeTurkishText() throws {
        try start(turkish: true, large: true)
        button("terminal-menu").tap()
        XCTAssertTrue(button("workspace-commands").isHittable)
        capture("Workspace tools TR large text", fold: false, fullDisplay: true)
        // The iPad status bar also names the computer and project behind the sheet.
        let tools = presentedContent()
        let computer = tools.staticTexts["Studio"].firstMatch
        let project = tools.staticTexts["Projects"].firstMatch
        XCTAssertTrue(computer.isHittable && project.isHittable)
        XCTAssertGreaterThanOrEqual(project.frame.minY, computer.frame.maxY)
        for name in [
            "workspace-board", "workspace-tasks", "workspace-bots", "project-open", "workspace-servers",
            "remote-desktop", "workspace-computers", "terminal-settings",
        ] {
            let control = visibleButton(name)
            XCTAssertFalse(control.label.isEmpty, name)
            XCTAssertGreaterThanOrEqual(control.frame.height, 44, name)
            XCTAssertGreaterThanOrEqual(control.frame.width, 44, name)
        }
        capture("Workspace tools TR large text bottom", fold: false, fullDisplay: true)
    }

    func testTerminalOptions() throws {
        try start()
        button("terminal-menu").tap()
        let settings = button("Settings")
        for item in [
            "New terminal", "Activity", "Commands", "Files", "remote-desktop", "Simulators", "terminal-actions",
        ] {
            let entry = button(item)
            XCTAssertTrue(entry.isHittable, item)
            XCTAssertTrue(app.frame.contains(CGPoint(x: entry.frame.midX, y: entry.frame.midY)), item)
        }
        capture("Terminal options")
        XCTAssertTrue(settings.isHittable)
        settings.tap()
        XCTAssertTrue(app.navigationBars["Settings"].waitForExistence(timeout: 4), app.debugDescription)
    }

    func testFindWaitingAgentInTurkish() throws {
        try start(turkish: true)
        let active = button("terminal-overview")
        active.tap()
        button("overview-filter").tap()
        let field = app.descendants(matching: .any)["overview-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5))
        field.tap()
        field.typeText("studio bekliyor")
        let review = button("overview-terminal-3")
        XCTAssertTrue(review.isHittable)
        XCTAssertFalse(app.buttons["overview-terminal-1"].exists)
        XCTAssertFalse(app.buttons["overview-terminal-2"].exists)
        XCTAssertFalse(app.buttons["overview-close-3"].exists)
        capture("Waiting search TR")
        review.tap()
        XCTAssertTrue(active.wait(for: \.label, toEqual: "Review, Studio", timeout: 5), app.debugDescription)

        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        let search = app.textFields["command-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5), app.debugDescription)
        search.tap()
        search.typeText("studio calisiyor")
        let working = app.buttons.matching(NSPredicate(format: "label CONTAINS 'Keyboard'")).firstMatch
        XCTAssertTrue(working.waitForExistence(timeout: 5) && working.isHittable, app.debugDescription)
        capture("Agent search TR")
        search.typeText("\n")
        XCTAssertTrue(search.waitForNonExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(active.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5), app.debugDescription)
        // typeText uses the on-screen keyboard. Switch the simulator back to hardware keys.
        connectSimulatedKeyboard()
        app.typeKey("j", modifierFlags: [.shift, .command])
        XCTAssertTrue(active.wait(for: \.label, toEqual: "Review, Studio", timeout: 5), app.debugDescription)
        capture("Waiting terminal TR")
    }

    func testWaitingAgentHardwareShortcut() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey("j", modifierFlags: [.command, .shift])
        let title = button("terminal-overview")
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 4), app.debugDescription)
        let visible = cardsInDisplayOrder()
        guard visible.count > 1 else { return XCTFail(app.debugDescription) }
        let second = visible[1].identifier.replacingOccurrences(of: "overview-terminal-", with: "terminal-canvas-")
        button("Close").tap()
        XCTAssertTrue(title.isHittable)
        app.typeKey("2", modifierFlags: .command)
        let canvas = app.descendants(matching: .any)[second].firstMatch
        XCTAssertTrue(canvas.wait(for: \.isSelected, toEqual: true, timeout: 4), app.debugDescription)
        app.typeKey("j", modifierFlags: [.command, .shift])
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Review, Studio", timeout: 4), app.debugDescription)
    }

    func testActivitySearchAndSidebarTarget() throws {
        try start()
        let active = button("terminal-overview")
        button("terminal-menu").tap()
        button("Activity").tap()
        button("activity-filter").tap()
        let field = app.descendants(matching: .any)["activity-field"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("studio working")
        let result = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'activity-entry-' AND label CONTAINS 'Keyboard'")
        ).firstMatch
        XCTAssertTrue(result.waitForExistence(timeout: 4) && result.isHittable, app.debugDescription)
        capture("Activity search")
        result.tap()
        XCTAssertTrue(active.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 5), app.debugDescription)
        let back = app.buttons["BackButton"].firstMatch
        if back.exists && back.isHittable {
            back.tap()
        } else if !app.buttons["list-computers"].isHittable {
            connectSimulatedKeyboard()
            app.typeKey("s", modifierFlags: [.control, .command])
        }
        let entry = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'attention-entry-'")).firstMatch
        XCTAssertTrue(entry.waitForExistence(timeout: 5) && entry.label.contains("Review"), app.debugDescription)
        XCTAssertGreaterThanOrEqual(entry.frame.height + 0.001, 44)
        capture("Attention drawer")
        entry.tap()
        XCTAssertTrue(active.wait(for: \.label, toEqual: "Review, Studio", timeout: 5), app.debugDescription)
        if back.isHittable {
            // The attention shortcut and the expanded workspace must point to
            // the same terminal, even when their labels look identical.
            back.tap()
            revealProjectTerminals()
            let review = button("terminal-3")
            XCTAssertTrue(review.isSelected && review.label.contains("Review"))
            review.tap()
            XCTAssertTrue(active.wait(for: \.label, toEqual: "Review, Studio", timeout: 5))
        }
    }

    func testActivityFilter() throws {
        try start()
        button("terminal-menu").tap()
        button("Activity").tap()
        XCTAssertTrue(button("start-activity").exists)
        capture("Activity")
        let entries = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'activity-entry-'"))
        let waiting = entries.matching(NSPredicate(format: "label CONTAINS 'Review'")).firstMatch
        let working = entries.matching(NSPredicate(format: "label CONTAINS 'Keyboard'")).firstMatch
        XCTAssertTrue(waiting.exists && working.exists, app.debugDescription)
        let filter = button("activity-section-waiting")
        filter.tap()
        XCTAssertTrue(filter.isSelected)
        XCTAssertTrue(working.waitForNonExistence(timeout: 3), app.debugDescription)
        waiting.tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Review"))
    }

    func testSavedChatsAreOptInAndClearedOnBackground() throws {
        try start()
        button("terminal-menu").tap()
        button("Activity").tap()
        button("saved-chats").tap()
        let load = button("read-chats")
        let row = app.buttons["chat-item-0"].firstMatch
        XCTAssertFalse(row.exists)
        capture("Read saved chats")
        load.tap()
        XCTAssertTrue(row.waitForExistence(timeout: 7), app.debugDescription)
        XCTAssertTrue(row.label.contains("How does the sky look tonight?"), row.label)
        capture("Select conversation")
        for name in ["Claude", "Pi", "OpenCode"] {
            button(name).tap()
            XCTAssertFalse(row.exists)
            button("read-chats").tap()
            XCTAssertTrue(row.waitForExistence(timeout: 7), app.debugDescription)
            XCTAssertTrue(row.label.contains("How does the sky look tonight?"), row.label)
        }
        row.tap()
        let title = app.staticTexts["Tonight"].firstMatch
        XCTAssertTrue(title.waitForExistence(timeout: 7), app.debugDescription)
        XCTAssertFalse(app.debugDescription.contains("INTERNAL-FIXTURE-CONTENT"))
        capture("Conversation history")
        button("chat-options").tap()
        button("review-resume").tap()
        XCTAssertTrue(button("confirm-resume").exists)
        button("Close").tap()
        button("chat-options").tap()
        button("Follow for 5 minutes").tap()
        XCTAssertTrue(title.waitForExistence(timeout: 5))
        let settings = XCUIApplication(bundleIdentifier: "com.apple.Preferences")
        settings.activate()
        XCTAssertTrue(settings.wait(for: .runningForeground, timeout: 6))
        let hidden = app.wait(for: .runningBackground, timeout: 5) || app.state == .runningBackgroundSuspended
        XCTAssertTrue(hidden)
        app.activate()
        XCTAssertTrue(load.waitForExistence(timeout: 8), app.debugDescription)
        XCTAssertFalse(row.exists)
        XCTAssertFalse(title.exists)
    }

    func testReadUsageFromChosenAgent() throws {
        try start()
        button("terminal-menu").tap()
        button("Activity").tap()
        button("agent-usage").tap()
        let graph = app.descendants(matching: .any)["usage-graph"].firstMatch
        XCTAssertFalse(graph.exists)
        capture("Usage consent")
        button("read-usage").tap()
        XCTAssertTrue(graph.waitForExistence(timeout: 7), app.debugDescription)
        let overall = try XCTUnwrap(graph.value as? String)
        XCTAssertTrue(overall.contains("All responses"), overall)
        XCTAssertTrue(app.staticTexts["Recorded limits"].exists)
        capture("Codex usage")
        graph.coordinate(withNormalizedOffset: .init(dx: 0.65, dy: 0.74)).tap()
        XCTAssertTrue(button("usage-all").exists)
        XCTAssertNotEqual(graph.value as? String, overall)
        capture("Single response")
        button("usage-all").tap()
        waitForValue(overall, of: graph)
        button("Claude Code").tap()
        XCTAssertFalse(graph.exists)
        button("read-usage").tap()
        XCTAssertTrue(graph.waitForExistence(timeout: 7), app.debugDescription)
        XCTAssertFalse(app.staticTexts["Recorded limits"].exists)
        XCTAssertNotEqual(graph.value as? String, overall)
        capture("Claude usage")
        button("refresh-usage").tap()
        XCTAssertTrue(graph.waitForExistence(timeout: 5))
    }

    func testVoiceReviewWithoutMicrophone() throws {
        try start()
        button("compose").tap()
        let editor = app.textViews["compose-message"].firstMatch
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        editor.tap()
        editor.typeText("hello")
        button("voice-draft").tap()
        XCTAssertTrue(button("Start dictation").exists)
        capture("Voice review")
        let review = app.textViews["dictated-text"].firstMatch
        XCTAssertTrue(review.waitForExistence(timeout: 4))
        review.tap()
        review.typeText("from Duo")
        button("insert-dictation").tap()
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        XCTAssertEqual(editor.value as? String, "hello from Duo")
        capture("Unsent command")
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

    func testSingleAddressAndFullScreen() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let page = app.webViews.firstMatch
        let story = page.staticTexts["A day near the shore"]
        XCTAssertTrue(story.waitForExistence(timeout: 10))
        let location = button("browser-location")
        let field = app.textFields["browser-address"].firstMatch
        for _ in 0..<2 {
            location.tap()
            XCTAssertTrue(field.waitForExistence(timeout: 4))
            XCTAssertTrue(try XCTUnwrap(field.value as? String).contains("localhost"))
            XCTAssertFalse(location.exists)
            XCTAssertEqual(app.textFields.matching(identifier: "browser-address").count, 1)
            XCTAssertTrue(button("browser-go").isHittable)
            XCTAssertGreaterThanOrEqual(field.frame.minY + 2, page.frame.maxY)
            capture("Single address bar")
            button("browser-address-clear").tap()
            XCTAssertFalse(button("browser-go").isEnabled)
            button("Cancel").tap()
            XCTAssertTrue(location.waitForExistence(timeout: 4))
            XCTAssertFalse(field.exists)
        }
        let initial = page.frame
        let window = app.windows.firstMatch.frame
        // A loaded page needs one control bar. The title and another
        // row of browser controls took most of the space in landscape.
        let header = app.navigationBars["Browser"].firstMatch
        XCTAssertFalse(header.exists && header.isHittable)
        XCTAssertLessThanOrEqual(initial.minY, window.minY + 72)
        XCTAssertTrue(button("page-options").isHittable)
        XCTAssertTrue(button("browser-close").isHittable)
        capture("Browser controls", fold: false)
        button("browser-fullscreen").tap()
        XCTAssertTrue(location.waitForNonExistence(timeout: 4))
        let restore = button("Show controls")
        XCTAssertTrue(restore.isHittable)
        XCTAssertTrue(story.exists)
        if page.frame.width > initial.width + 30 {
            // On the cover we recover the side strip but leave the
            // camera clear. Check the rendered page as well as its frame.
            XCTAssertGreaterThan(page.frame.width * page.frame.height, initial.width * initial.height * 1.15)
            let right = page.staticTexts["Journal"].firstMatch
            XCTAssertTrue(right.waitForExistence(timeout: 3))
            XCTAssertGreaterThan(right.frame.maxX, initial.maxX)
            XCTAssertFalse(right.frame.intersects(restore.frame))
        } else {
            XCTAssertGreaterThan(page.frame.height, initial.height + 30)
        }
        // On the Duo the application's accessibility frame can retain
        // the other display's portrait height after a switch.
        let bounds = app.windows.firstMatch.frame
        XCTAssertGreaterThan(page.frame.width, bounds.width * 0.80, app.debugDescription)
        XCTAssertGreaterThan(page.frame.height, bounds.height * 0.80, app.debugDescription)
        capture("Browser full screen")
        try moveControls(restore, over: page)
        capture("Browser moved controls", fold: false)
        restore.tap()
        XCTAssertTrue(location.waitForExistence(timeout: 4))
        XCTAssertTrue(story.exists)
        button("browser-new-tab").tap()
        XCTAssertTrue(field.waitForExistence(timeout: 3))
        XCTAssertEqual(app.textFields.matching(identifier: "browser-address").count, 1)
        XCTAssertFalse(location.exists)
        button("Cancel").tap()
        XCTAssertTrue(story.exists)
        button("browser-close").tap()
        XCTAssertTrue(button("terminal-overview").isHittable)
    }

    func testBrowserKeyboard() throws {
        try start()
        connectSimulatedKeyboard()
        app.typeKey("b", modifierFlags: [.option, .command])
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let heading = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(heading.waitForExistence(timeout: 10))
        let location = app.textFields["browser-address"]
        app.typeKey("l", modifierFlags: .command)
        XCTAssertTrue(location.waitForExistence(timeout: 4), app.debugDescription)
        XCTAssertTrue(try XCTUnwrap(location.value as? String).contains("localhost"))
        app.typeKey("t", modifierFlags: .command)
        XCTAssertFalse(try XCTUnwrap(location.value as? String).contains("localhost"))
        button("Cancel").tap()
        app.typeKey("m", modifierFlags: [.command, .shift])
        XCTAssertTrue(button("Undo").exists)
        button("Close").tap()
        app.typeKey("w", modifierFlags: .command)
        XCTAssertTrue(button("Reopen last tab").exists, app.debugDescription)
        app.typeKey("t", modifierFlags: [.command, .shift])
        XCTAssertTrue(button("Open tunnel").exists)
        button("Open tunnel").tap()
        XCTAssertTrue(heading.waitForExistence(timeout: 8))
        app.typeKey("b", modifierFlags: [.option, .command])
        XCTAssertTrue(button("terminal-overview").exists)
    }

    func testInspectPage() throws {
        try start()
        button("terminal-menu").tap()
        button("Browser").tap()
        button("browser-bookmark").tap()
        button("Open tunnel").tap()
        let heading = app.webViews.staticTexts["A day near the shore"].firstMatch
        XCTAssertTrue(heading.waitForExistence(timeout: 10))
        button("page-options").tap()
        button("inspect-page").tap()
        XCTAssertTrue(app.staticTexts["Elements"].waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertFalse(app.staticTexts["private"].exists)
        XCTAssertTrue(app.switches["Allow Safari Web Inspector"].firstMatch.exists)
        capture("Page inspector")
        button("Close").tap()
        button("Close").tap()
        button("terminal-overview").tap()
        let page = button("browser-row-1")
        XCTAssertTrue(page.label.contains("Orbit Studio"), app.debugDescription)
        capture("Terminals and pages")
        page.tap()
        XCTAssertTrue(heading.waitForExistence(timeout: 5), app.debugDescription)
        capture("Reopened page")
    }

    func testCommandSearch() throws {
        try start()
        connectSimulatedKeyboard()
        button("terminal-menu").tap()
        button("Commands").tap()
        let search = app.textFields["command-search"].firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 5))
        capture("Commands")
        XCTAssertLessThan(search.frame.height, 64)
        search.tap()
        search.typeText("pane below")
        XCTAssertTrue(button("Split down").exists)
        XCTAssertFalse(app.buttons["Split up"].exists)
        button("Close").tap()
        XCTAssertTrue(search.waitForNonExistence(timeout: 4), app.debugDescription)
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        XCTAssertTrue(search.waitForExistence(timeout: 4))
        search.tap()
        search.typeText("diagnostic")
        XCTAssertTrue(button("Diagnostics").exists)
        search.typeText("\n")
        XCTAssertTrue(app.navigationBars["Diagnostics"].waitForExistence(timeout: 6), app.debugDescription)
        let preview = app.buttons["preview-diagnostics"].firstMatch
        let copy = app.buttons["Copy report"].firstMatch
        for _ in 0..<4 where !preview.exists || !preview.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(preview.isHittable, app.debugDescription)
        preview.tap()
        for _ in 0..<4 where !copy.exists || !copy.isHittable { presentedContent().swipeUp() }
        XCTAssertTrue(copy.isHittable, app.debugDescription)
        capture("Diagnostics")
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
    }

    // An OSC title update in another terminal used to dismiss an
    // unrelated submenu while its opening transition was in progress.
    func testMoveMenuDuringFrequentTitleChanges() throws {
        try start()
        let producer = try newTestTerminal()
        let id = producer.identifier.replacingOccurrences(of: "terminal-canvas-", with: "")
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 5))
        app.typeText("for n in $(seq 1 380); do printf '\\033]0;Job-%s\\007' $n; echo job=$n; sleep 0.12; done\n")
        let running = expectation(for: NSPredicate(format: "value CONTAINS 'job=2'"), evaluatedWith: producer)
        wait(for: [running], timeout: 6)
        button("keyboard").tap()
        button("terminal-overview").tap()
        button("overview-terminal-1").tap()
        button("terminal-menu").tap()
        button("terminal-actions").tap()
        button("Move").tap()
        let option = button("Make tab")
        XCTAssertTrue(option.isHittable)
        capture("Move submenu with changing titles", fold: false)
        XCTAssertTrue(option.isHittable)
        // A native submenu and its parent can dismiss separately on a
        // regular-width display. Do not tap through the menu into the sheet.
        let tools = app.buttons["terminal-actions"].firstMatch
        let close = app.buttons["Close"].firstMatch
        let heading = app.navigationBars["Workspace tools"].firstMatch
        for _ in 0..<2 where tools.exists && !close.isHittable {
            heading.coordinate(withNormalizedOffset: .init(dx: 0.5, dy: 0.5)).tap()
        }
        if tools.exists {
            XCTAssertTrue(close.wait(for: \.isHittable, toEqual: true, timeout: 3), app.debugDescription)
            close.tap()
            XCTAssertTrue(tools.waitForNonExistence(timeout: 4))
        }
        button("terminal-overview").tap()
        button("overview-terminal-" + id).tap()
        endTestTerminal(producer)
    }

    func testCloseTargetsAndCancel() throws {
        try start()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        let current = button("active-close-terminal")
        XCTAssertTrue(current.isHittable)
        capture("Terminal action bar")
        func cancel(_ element: XCUIElement, _ target: Int) {
            XCTAssertTrue(element.isHittable)
            element.tap()
            let selected = app.descendants(matching: .any)["closing-terminal-\(target)"].firstMatch
            XCTAssertTrue(selected.waitForExistence(timeout: 4), app.debugDescription)
            XCTAssertTrue(button("confirm-close").isHittable)
            button("cancel-close").tap()
            XCTAssertTrue(selected.waitForNonExistence(timeout: 4))
            XCTAssertFalse(app.buttons["undo-close"].exists)
        }
        cancel(current, 1)
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        button("terminal-menu").tap()
        cancel(button("tools-close-terminal"), 1)
        button("Close").tap()

        button("terminal-overview").tap()
        cancel(button("overview-close-2"), 2)
        XCTAssertTrue(button("overview-terminal-2").isHittable)
        button("Close").tap()

        grid.pinch(withScale: 0.4, velocity: -1.6)
        cancel(button("zoom-close-2"), 2)
        XCTAssertTrue(button("zoom-terminal-2").isHittable)
        button("zoom-done").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        let back = app.buttons["BackButton"].firstMatch
        let row = app.buttons["terminal-2"].firstMatch
        if back.exists && back.isHittable {
            back.tap()
        } else if !app.scrollViews["terminal-list-scroll"].firstMatch.isHittable {
            connectSimulatedKeyboard()
            app.typeKey("s", modifierFlags: [.command, .control])
        }
        revealProjectTerminals()
        XCTAssertTrue(row.waitForExistence(timeout: 4))
        capture("List close buttons")
        let close = button("row-close-2")
        XCTAssertLessThanOrEqual(row.frame.maxX, close.frame.minX + 1)
        cancel(close, 2)
        XCTAssertTrue(row.isHittable)
        row.tap()
        XCTAssertTrue(button("terminal-overview").wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 4))
    }

    func testVisibleCloseButtons() throws {
        try start()
        let grid = try newTestTerminal()
        button("terminal-menu").tap()
        let close = button("tools-close-terminal")
        XCTAssertTrue(close.isHittable)
        close.tap()
        XCTAssertTrue(button("confirm-close").isHittable)
        capture("Confirm terminal close")
        button("confirm-close").tap()
        button("undo-close").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 4))
        XCTAssertTrue(button("keyboard").isEnabled)
        endTestTerminal(grid, immediately: true)
    }

    func testUndoClose() throws {
        try start()
        let grid = try newTestTerminal()
        app.typeKey("w", modifierFlags: .command)
        button("confirm-close").tap()
        XCTAssertTrue(button("undo-close").exists)
        // Exercising all postures exceeds the intentional eight-second grace period.
        capture("Undo close", fold: false)
        button("undo-close").tap()
        XCTAssertFalse(app.buttons["undo-close"].exists)
        endTestTerminal(grid, immediately: true)
    }

    func testKeyboardShortcutReview() throws {
        try start()
        connectSimulatedKeyboard()
        func assign(_ digit: String) {
            button("more-keys").tap()
            button("Edit shortcuts").tap()
            button("edit-shortcut-pwd").tap()
            let menu = button("shortcut-digit")
            if !menu.isHittable { presentedContent().swipeUp() }
            menu.tap()
            button("digit-" + digit).tap()
            button("Save").tap()
            button("Close").tap()
            XCTAssertTrue(button("terminal-overview").exists)
        }
        assign("4")
        connectSimulatedKeyboard()
        app.typeKey("4", modifierFlags: [.control, .command])
        XCTAssertTrue(button("send-shortcut").isEnabled)
        capture("Keyboard shortcut")
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").exists)
        connectSimulatedKeyboard()
        app.typeKey("p", modifierFlags: [.command, .shift])
        let field = app.textFields["command-search"]
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("pwd\n")
        XCTAssertTrue(button("send-shortcut").isEnabled)
        button("Close").tap()
        assign("none")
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
        button("compose").tap()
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
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        capture("Rotated workspace")
        device.orientation = .landscapeLeft
        XCTAssertTrue(button("keyboard").exists)
        captureDisplay("Rotated split")
        button("compose").tap()
        waitForValue(message, of: field)
    }

    func testDirectionalPaneKeys() throws {
        try start()
        connectSimulatedKeyboard()
        let title = button("terminal-overview")
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        XCTAssertTrue(title.label.contains("Moonship"))
        app.typeKey(.rightArrow, modifierFlags: [.command, .alternate])
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 3), title.label)
        app.typeKey(.leftArrow, modifierFlags: [.command, .alternate])
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 3), title.label)
        button("keyboard").tap()
        let input = app.textViews["terminal-input"].firstMatch
        XCTAssertTrue(input.waitForExistence(timeout: 4))
        connectSimulatedKeyboard()
        app.typeKey(.rightArrow, modifierFlags: [.command, .alternate])
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Keyboard, Studio", timeout: 3), title.label)
        XCTAssertTrue(input.waitForExistence(timeout: 4))
        capture("Keyboard in adjacent pane")
        let marker = Int.random(in: 1000...9999)
        app.typeText("right-\(marker)\n")
        app.typeKey(.leftArrow, modifierFlags: [.command, .alternate])
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 3), title.label)
        XCTAssertTrue(input.waitForExistence(timeout: 4))
        app.typeText("echo left-$((\(marker)+1))\n")
        button("keyboard").tap()
        XCTAssertTrue(grid.waitForExistence(timeout: 5), app.debugDescription)
        let left = try XCTUnwrap(grid.value as? String)
        XCTAssertTrue(left.contains("left-\(marker + 1)"))
        XCTAssertFalse(left.contains("right-\(marker)"))
        app.typeKey(.rightArrow, modifierFlags: [.command, .alternate])
        let other = app.descendants(matching: .any)["terminal-canvas-2"].firstMatch
        XCTAssertTrue(other.waitForExistence(timeout: 5), app.debugDescription)
        let right = try XCTUnwrap(other.value as? String)
        XCTAssertTrue(right.contains("right-\(marker)"))
        XCTAssertFalse(right.contains("echo left-"))
        app.typeKey(.leftArrow, modifierFlags: [.command, .alternate])
        XCTAssertTrue(title.wait(for: \.label, toEqual: "Moonship, Studio", timeout: 3), title.label)
    }

    private func cardsInDisplayOrder() -> [XCUIElement] {
        // A test that started an agent can leave a helper between panes.
        // Compare the shortcut with the real Sidebar order, including helpers.
        button("terminal-overview").tap()
        let cards = app.buttons.matching(NSPredicate(format: "identifier BEGINSWITH 'overview-terminal-'"))
        XCTAssertTrue(cards.element(boundBy: 1).waitForExistence(timeout: 5), app.debugDescription)
        // The AX tree can put the selected card before other cells in
        // a grid. Check the same visual order the keyboard user sees.
        return cards.allElementsBoundByIndex.filter { !$0.frame.isEmpty }.sorted { a, b in
            let left = a.frame
            let right = b.frame
            // A title can wrap or a secondary label can change height.
            // Overlapping vertical ranges identify cards in the same row.
            let overlap = min(left.maxY, right.maxY) - max(left.minY, right.minY)
            return overlap > min(left.height, right.height) * 0.5 ? left.minX < right.minX : left.minY < right.minY
        }
    }

    func testHardwareNavigation() throws {
        try start()
        connectSimulatedKeyboard()
        let grid = app.descendants(matching: .any)["terminal-canvas-1"].firstMatch
        XCTAssertTrue(grid.waitForExistence(timeout: 5))
        XCTAssertTrue(try XCTUnwrap(grid.value as? String).contains("Build succeeded"))
        app.typeKey("2", modifierFlags: .command)
        let second = button("terminal-overview").label
        // A wide workspace exposes several canvases at once.
        let canvases = app.descendants(matching: .any).matching(
            NSPredicate(format: "identifier BEGINSWITH 'terminal-canvas-'"))
        let selected = canvases.allElementsBoundByIndex.filter(\.isSelected)
        XCTAssertEqual(selected.count, 1, app.debugDescription)
        let active = try XCTUnwrap(selected.first).identifier.replacingOccurrences(of: "terminal-canvas-", with: "")
        let ordered = cardsInDisplayOrder()
        guard ordered.count > 1 else { return XCTFail(app.debugDescription) }
        XCTAssertEqual(ordered[1].identifier, "overview-terminal-" + active, app.debugDescription)
        XCTAssertTrue(ordered[1].isSelected, app.debugDescription)
        // The browser fixture can append its own shell after Review.
        let last = try XCTUnwrap(ordered.last).identifier.replacingOccurrences(
            of: "overview-terminal-", with: "terminal-canvas-")
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").exists)
        app.typeKey("9", modifierFlags: .command)
        let finalCanvas = app.descendants(matching: .any)[last].firstMatch
        XCTAssertTrue(finalCanvas.waitForExistence(timeout: 5), app.debugDescription)
        XCTAssertTrue(finalCanvas.isSelected, app.debugDescription)
        app.typeKey("1", modifierFlags: .command)
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
        button("keyboard").tap()
        XCTAssertTrue(app.textViews["terminal-input"].waitForExistence(timeout: 4))
        app.typeKey("2", modifierFlags: .command)
        XCTAssertEqual(button("terminal-overview").label, second)
        app.typeKey("1", modifierFlags: .command)
        button("compose").tap()
        let editor = app.textViews["compose-message"]
        XCTAssertTrue(editor.waitForExistence(timeout: 4))
        editor.tap()
        editor.typeText("Review")
        app.typeKey("2", modifierFlags: .command)
        XCTAssertTrue(editor.exists)
        XCTAssertEqual(editor.value as? String, "Review")
        button("Close").tap()
        XCTAssertTrue(button("terminal-overview").label.contains("Moonship"))
    }

    func testAddScreenToDraft() throws {
        try start()
        button("agents").tap()
        button("draft-attachments").tap()
        let add = button("attach-screen")
        capture("Add attachment")
        add.tap()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 3), app.debugDescription)
        let text = try XCTUnwrap(field.value as? String)
        XCTAssertTrue(text.contains("Build succeeded"), text)
        XCTAssertTrue(text.contains("Tests passed"), text)
        capture("Unsent draft")
    }

    func testFormattedAgentReply() throws {
        try start()
        button("agents").tap()
        let provider = app.buttons.matching(
            NSPredicate(format: "label CONTAINS 'codex' OR label CONTAINS 'orbit-check' OR label CONTAINS 'claude'")
        ).firstMatch
        XCTAssertTrue(provider.waitForExistence(timeout: 5))
        provider.tap()
        button("orbit-check").tap()
        XCTAssertTrue(button("Review my changes").exists)
        capture("Agent introduction")
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("Show example")
        button("agent-send").tap()
        let copy = app.buttons["copy-code"].firstMatch
        XCTAssertTrue(copy.waitForExistence(timeout: 9), app.debugDescription)
        XCTAssertTrue(app.staticTexts["Keep the selection"].firstMatch.exists)
        capture("Agent code")
        button("Wrap lines").tap()
        copy.tap()
        XCTAssertEqual(copy.label, "Copied")
        button("quote-answer").tap()
        let text = app.descendants(matching: .any)["quote-source"].firstMatch
        XCTAssertTrue(text.waitForExistence(timeout: 5))
        text.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: 59, dy: 24)).doubleTap()
        let selection = app.staticTexts["selected-quote"].firstMatch
        XCTAssertTrue(selection.waitForExistence(timeout: 4), app.debugDescription)
        let excerpt = selection.label
        XCTAssertFalse(excerpt.isEmpty)
        capture("Quote selection")
        let note = app.descendants(matching: .any)["quote-comment"].firstMatch
        note.tap()
        note.typeText("Why?")
        XCTAssertEqual(selection.label, excerpt)
        button("insert-quote").tap()
        let submitted = try XCTUnwrap(field.value as? String)
        XCTAssertEqual(submitted, "> " + excerpt + "\n\nWhy?")
    }

    func testBrowseAndQuoteAnAnswer() throws {
        try start()
        button("agents").tap()
        let provider = app.buttons.matching(
            NSPredicate(format: "label CONTAINS 'codex' OR label CONTAINS 'orbit-check' OR label CONTAINS 'claude'")
        ).firstMatch
        XCTAssertTrue(provider.waitForExistence(timeout: 5))
        provider.tap()
        button("orbit-check").tap()
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4))
        field.tap()
        field.typeText("Compare displays")
        button("agent-send").tap()
        let open = app.buttons["open-table"].firstMatch
        XCTAssertTrue(open.waitForExistence(timeout: 10), app.debugDescription)
        capture("Answer table")
        open.tap()
        XCTAssertTrue(app.staticTexts["24 ms"].firstMatch.waitForExistence(timeout: 4), app.debugDescription)
        capture("Open table")
        button("Close").tap()
        button("search-conversation").tap()
        let search = app.searchFields.firstMatch
        XCTAssertTrue(search.waitForExistence(timeout: 4), app.debugDescription)
        search.tap()
        search.typeText("panels")
        let entry = button("conversation-result-1")
        capture("Message search")
        entry.tap()
        let action = button("quote-answer")
        if !action.isHittable { presentedContent().swipeUp() }
        action.tap()
        button("Explain this").tap()
        capture("Quote answer")
        button("insert-quote").tap()
        let text = try XCTUnwrap(field.value as? String)
        XCTAssertTrue(text.contains("> ## Display checks"), text)
        XCTAssertTrue(text.contains("Can you explain this part?"), text)
        XCTAssertTrue(button("agent-send").isEnabled)
        capture("Quote draft")
    }

    private func inboxFlow(turkish: Bool, large: Bool) throws {
        try start(turkish: turkish, large: large)
        button("agents").tap()
        let provider = app.buttons.matching(
            NSPredicate(format: "label CONTAINS 'codex' OR label CONTAINS 'orbit-check' OR label CONTAINS 'claude'")
        ).firstMatch
        XCTAssertTrue(provider.waitForExistence(timeout: 5), app.debugDescription)
        provider.tap()
        button("orbit-check").tap()
        let toggle = app.descendants(matching: .any)["agent-new-tab"].firstMatch
        XCTAssertTrue(toggle.waitForExistence(timeout: 5), app.debugDescription)
        toggle.tap()
        capture(turkish ? "Yeni sohbet" : "Agent tab")
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 5), app.debugDescription)
        field.tap()
        field.typeText("Ask for a color")
        button("agent-send").tap()
        XCTAssertTrue(app.staticTexts["Which color?"].waitForExistence(timeout: 12), app.debugDescription)
        let inbox = app.descendants(matching: .any)["agent-inbox"].firstMatch
        XCTAssertTrue(inbox.waitForExistence(timeout: 4), app.debugDescription)
        inbox.tap()
        let labels = NSPredicate(format: "identifier BEGINSWITH 'inbox-row-' AND label CONTAINS 'Which color?'")
        let row = app.buttons.matching(labels).firstMatch
        XCTAssertTrue(row.waitForExistence(timeout: 6), app.debugDescription)
        capture(turkish ? "Gelen kutusu" : "Agent Inbox")
        XCTAssertTrue(row.isHittable, app.debugDescription)
        row.tap()
        let reply = app.descendants(matching: .any)["inbox-reply"].firstMatch
        XCTAssertTrue(reply.waitForExistence(timeout: 6), app.debugDescription)
        XCTAssertFalse(button("inbox-send").isEnabled)
        capture(turkish ? "Soru" : "Agent pending")
        reply.tap()
        reply.typeText(turkish ? "Lila" : "Violet")
        let send = button("inbox-send")
        XCTAssertTrue(send.isEnabled, app.debugDescription)
        capture(turkish ? "Taslak" : "Agent draft")
        XCTAssertTrue(send.isHittable)
        send.tap()
        XCTAssertTrue(
            app.descendants(matching: .any)["inbox-notice"].firstMatch.waitForExistence(timeout: 8),
            app.debugDescription)
        let output = turkish ? "Lila" : "Violet"
        let answer = app.buttons.matching(
            NSPredicate(format: "identifier BEGINSWITH 'inbox-row-' AND label CONTAINS %@", output)
        ).firstMatch
        let follow = app.buttons["inbox-notice"].firstMatch
        XCTAssertTrue(follow.waitForExistence(timeout: 8), app.debugDescription)
        if !answer.isHittable {
            for _ in 0..<5 where !answer.isHittable { app.collectionViews.firstMatch.swipeUp() }
        }
        XCTAssertTrue(answer.waitForExistence(timeout: 10), app.debugDescription)
        XCTAssertTrue(answer.isHittable, app.debugDescription)
        capture(turkish ? "Sonuç" : "Agent results")
        for _ in 0..<5 where !follow.isHittable { app.collectionViews.firstMatch.swipeDown() }
        follow.tap()
        XCTAssertTrue(app.staticTexts[output].waitForExistence(timeout: 6), app.debugDescription)
    }

    private func agentTabFlow(turkish: Bool, large: Bool) throws {
        guard ProcessInfo.processInfo.environment["MS_TEST_AGENT_TABS"] == "1" else {
            throw XCTSkip("Use the isolated simulator agent fixture.")
        }
        try start(turkish: turkish, large: large)
        button("agents").tap()
        button("new-agent-tab").tap()
        let codex = button("agent-tab-codex")
        func select(_ option: XCUIElement) {
            let content = presentedContent()
            let bounds = content.frame.intersection(app.frame)
            for _ in 0..<6 where !option.isHittable || option.frame.minY < bounds.minY + 4 {
                content.swipeDown(velocity: .slow)
            }
            XCTAssertTrue(option.isHittable, app.debugDescription)
            XCTAssertGreaterThanOrEqual(option.frame.minY, bounds.minY, app.debugDescription)
            option.tap()
            XCTAssertTrue(option.wait(for: \.isSelected, toEqual: true, timeout: 3), app.debugDescription)
        }
        select(codex)
        capture(turkish ? "Yeni ajan" : "New agent")
        func toggle(_ key: String) -> XCUIElement {
            let element = app.switches[key].firstMatch
            let confirm = app.buttons["agent-tab-open"].firstMatch
            for _ in 0..<8 {
                if element.exists, element.isHittable,
                    !confirm.exists || !confirm.isHittable || element.frame.maxY <= confirm.frame.minY - 26
                {
                    break
                }
                presentedContent().swipeUp(velocity: .slow)
            }
            XCTAssertTrue(element.isHittable, app.debugDescription)
            return element
        }
        let browserOption = app.switches["agent-tab-browser"].firstMatch
        let primaryAction = app.buttons["agent-tab-open"].firstMatch
        if !large && primaryAction.exists && primaryAction.isHittable && app.frame.height >= 630 {
            XCTAssertLessThanOrEqual(browserOption.frame.maxY, primaryAction.frame.minY - 26, app.debugDescription)
        }
        let review = toggle("agent-tab-review")
        XCTAssertEqual(review.value as? String, "0")
        review.tap()
        waitForValue("1", of: review)
        let browser = toggle("agent-tab-browser")
        capture(turkish ? "Sekme izinleri" : "Tab options")
        XCTAssertTrue(browser.isHittable, app.debugDescription)
        if !large, app.buttons["agent-tab-open"].firstMatch.exists {
            XCTAssertLessThan(
                browser.frame.maxY, app.buttons["agent-tab-open"].firstMatch.frame.minY - 25, app.debugDescription)
        }
        XCTAssertEqual(browser.value as? String, "0")
        browser.tap()
        waitForValue("1", of: browser)
        capture(turkish ? "Tarayıcı izni" : "Browser access")
        let other = app.buttons["agent-tab-other"].firstMatch
        select(other)
        let customReview = toggle("agent-tab-review")
        XCTAssertEqual(customReview.value as? String, "0")
        customReview.tap()
        waitForValue("1", of: customReview)
        XCTAssertEqual(toggle("agent-tab-browser").value as? String, "0")
        let copy = visibleButton("agent-tab-copy")
        let command = app.staticTexts["agent-tab-command"].firstMatch
        XCTAssertEqual(command.label, "moonship mcp --review")
        XCTAssertTrue(copy.isHittable)
        capture(turkish ? "Diğer ajanlar" : "Other agents")
        select(codex)
        let git = toggle("agent-tab-review")
        XCTAssertEqual(git.value as? String, "0")
        git.tap()
        waitForValue("1", of: git)
        XCTAssertEqual(toggle("agent-tab-browser").value as? String, "0")
        let questions = app.switches["agent-tab-questions"].firstMatch
        for _ in 0..<4 where !questions.isHittable { presentedContent().swipeDown() }
        XCTAssertTrue(questions.isHittable, app.debugDescription)
        XCTAssertEqual(questions.value as? String, "0")
        let open = visibleButton("agent-tab-open")
        XCTAssertTrue(open.isEnabled, app.debugDescription)
        open.tap()
        let overview = button("terminal-overview")
        XCTAssertTrue(overview.wait(for: \.label, toEqual: "Orbit agent, Studio", timeout: 6), app.debugDescription)
        capture(turkish ? "Ajan sekmesi" : "Interactive tab")
    }

    func testInteractiveAgentTab() throws { try agentTabFlow(turkish: false, large: false) }
    func testInteractiveAgentTabLargeText() throws { try agentTabFlow(turkish: true, large: true) }

    func testAgentInbox() throws { try inboxFlow(turkish: false, large: false) }
    func testAgentInboxLargeText() throws { try inboxFlow(turkish: true, large: true) }

    func testLocalAgent() throws {
        try start()
        button("agents").tap()
        let provider = app.buttons.matching(
            NSPredicate(format: "label CONTAINS 'codex' OR label CONTAINS 'orbit-check' OR label CONTAINS 'claude'")
        ).firstMatch
        XCTAssertTrue(provider.waitForExistence(timeout: 5), app.debugDescription)
        provider.tap()
        button("orbit-check").tap()
        XCTAssertTrue(button("orbit-check").isHittable)
        let field = app.descendants(matching: .any)["agent-message"].firstMatch
        XCTAssertTrue(field.waitForExistence(timeout: 4), app.debugDescription)
        field.tap()
        field.typeText("Ask for a color")
        button("agent-send").tap()
        XCTAssertTrue(app.staticTexts["Which color?"].waitForExistence(timeout: 8), app.debugDescription)
        capture("Agent clarification")
        field.tap()
        field.typeText("Indigo")
        button("agent-send").tap()
        let answer = app.staticTexts.matching(
            NSPredicate(format: "label CONTAINS 'Moonship • ask •' AND label CONTAINS 'Indigo'"))
        XCTAssertTrue(answer.firstMatch.waitForExistence(timeout: 8), app.debugDescription)
        capture("Agent answer")
    }
}
