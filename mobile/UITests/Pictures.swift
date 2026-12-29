import XCTest

/// The picture lab's hand (Scripts/pictures.sh `tap`): what a route of
/// `-MoonshipTestOpen` cannot reach, such as an open menu, a swiped or held
/// row, or a page pushed inside a sheet. It launches the app on the lab's
/// computer, takes the steps it is given, then waits while the script
/// photographs the screen. Skipped unless the script runs it.
///
/// Environment (pictures.sh passes them as TEST_RUNNER_…):
/// - `MS_PICTURE_REQUEST`: `pictures-` and a name; the file of that name in
///   this runner's tmp says "ready", the script answers with `<name>.done`.
/// - `MS_PICTURE_ARGS`: the launch arguments, separated by a unit separator
///   (U+001F).
/// - `MS_PICTURE_STEPS`: steps separated by `|`:
///   `there:ID` (waits for it), `tap:ID`, `middle:ID` (its middle, where a bar covers a part of it),
///   `label:TEXT` (a button or text by its label), `press:ID` (held),
///   `swipeleft:ID`, `swiperight:ID`, `at:X,Y`, `hold:X,Y` (a tap, a long press at a point of the screen),
///   `drag:X,Y,TOX,TOY` (such points, too),
///   `carry:X,Y,TOX,TOY,REST,HELD` (held for so many seconds, then moved, and
///   let go of after a rest there),
///   `type:TEXT`, `back`, `wait:SECONDS`,
///   `scroll` (one swipe up of what is in front), `down` (one swipe down).
///   `turn:left`, `turn:right`, `turn:up` (the device, which stays so),
///   `home` (out of the app), `app` (back into it), `shot:NAME` (a picture on the way, NAME.png in this runner's tmp).
///   ID is an accessibility identifier; one that ends in `*` is a prefix.
@MainActor
final class Pictures: XCTestCase {
    private let app = XCUIApplication()

    func testPicture() throws {
        let environment = ProcessInfo.processInfo.environment
        guard let request = environment["MS_PICTURE_REQUEST"], request.hasPrefix("pictures-"),
            !request.contains("/")
        else { throw XCTSkip("Run by Scripts/pictures.sh tap.") }
        continueAfterFailure = false
        // An empty one keeps its place: no task, and the agent after it.
        app.launchArguments = (environment["MS_PICTURE_ARGS"] ?? "-MoonshipTestHost")
            .split(separator: "\u{1F}", omittingEmptySubsequences: false).map(String.init)
        app.launch()
        for step in (environment["MS_PICTURE_STEPS"] ?? "").split(separator: "|").map(String.init) {
            try take(step)
        }
        let directory = FileManager.default.temporaryDirectory
        let done = directory.appendingPathComponent(request + ".done")
        try? FileManager.default.removeItem(at: done)
        try Data("ready".utf8).write(to: directory.appendingPathComponent(request), options: .atomic)
        let limit = ContinuousClock.now + .seconds(120)
        while !FileManager.default.fileExists(atPath: done.path) && ContinuousClock.now < limit {
            Thread.sleep(forTimeInterval: 0.1)
        }
        try? FileManager.default.removeItem(at: done)
    }

    private func element(_ id: String) -> XCUIElement {
        let query = app.descendants(matching: .any)
        if id.hasSuffix("*") {
            return query.matching(NSPredicate(format: "identifier BEGINSWITH %@", String(id.dropLast()))).firstMatch
        }
        return query[id].firstMatch
    }

    private func found(_ id: String) throws -> XCUIElement {
        let target = element(id)
        guard target.waitForExistence(timeout: 12) else {
            throw XCTSkip("No \(id) on the screen:\n\(app.debugDescription)")
        }
        return target
    }

    private func take(_ step: String) throws {
        let parts = step.split(separator: ":", maxSplits: 1).map(String.init)
        let value = parts.count > 1 ? parts[1] : ""
        switch parts[0] {
        case "there": _ = try found(value)
        case "tap": try found(value).tap()
        case "label":
            // "label:Ran*" is the first label that begins so.
            let named =
                value.hasSuffix("*")
                ? NSPredicate(format: "label BEGINSWITH %@", String(value.dropLast()))
                : NSPredicate(format: "label == %@", value)
            let target = app.descendants(matching: .any).matching(named).firstMatch
            guard target.waitForExistence(timeout: 12) else { throw XCTSkip("No \(value):\n\(app.debugDescription)") }
            target.tap()
        // In its middle, for one that a bar covers a part of.
        case "middle": try found(value).coordinate(withNormalizedOffset: CGVector(dx: 0.5, dy: 0.5)).tap()
        case "press": try found(value).press(forDuration: 1.2)
        case "swipeleft": try found(value).swipeLeft()
        case "swiperight": try found(value).swipeRight()
        case "swipeup": try found(value).swipeUp()
        case "at", "hold":
            let at = value.split(separator: ",").compactMap { Double($0) }
            guard at.count == 2 else { throw XCTSkip("No place \(value)") }
            let point = app.windows.firstMatch.coordinate(withNormalizedOffset: .zero).withOffset(.init(dx: at[0], dy: at[1]))
            if parts[0] == "at" { point.tap() } else { point.press(forDuration: 1.2) }
        case "drag":
            // "drag:X,Y,TOX,TOY" in points of the screen.
            let at = value.split(separator: ",").compactMap { Double($0) }
            guard at.count == 4 else { throw XCTSkip("No drag \(value)") }
            let origin = app.windows.firstMatch.coordinate(withNormalizedOffset: .zero)
            origin.withOffset(.init(dx: at[0], dy: at[1])).press(
                forDuration: 0.02, thenDragTo: origin.withOffset(.init(dx: at[2], dy: at[3])))
        case "carry":
            let at = value.split(separator: ",").compactMap { Double($0) }
            guard at.count == 6 else { throw XCTSkip("No carry \(value)") }
            let origin = app.windows.firstMatch.coordinate(withNormalizedOffset: .zero)
            origin.withOffset(.init(dx: at[0], dy: at[1])).press(
                forDuration: at[5], thenDragTo: origin.withOffset(.init(dx: at[2], dy: at[3])), withVelocity: 600,
                thenHoldForDuration: at[4])
        case "type": app.typeText(value)
        case "turn":
            let ways: [String: UIDeviceOrientation] = [
                "left": .landscapeLeft, "right": .landscapeRight, "up": .portrait,
            ]
            guard let way = ways[value] else { throw XCTSkip("No turn \(value)") }
            XCUIDevice.shared.orientation = way
        case "shot":
            let file = FileManager.default.temporaryDirectory.appendingPathComponent(value + ".png")
            try XCUIScreen.main.screenshot().pngRepresentation.write(to: file)
        case "home": XCUIDevice.shared.press(.home)
        case "app": app.activate()
        case "back": app.navigationBars.buttons.element(boundBy: 0).tap()
        case "scroll": app.swipeUp()
        case "down": app.swipeDown(velocity: .fast)
        case "wait": Thread.sleep(forTimeInterval: Double(value) ?? 1)
        default: throw XCTSkip("No step \(step)")
        }
        Thread.sleep(forTimeInterval: 0.6)
    }
}
