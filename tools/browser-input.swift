// Opt-in native input test driven by test-chromium.py --window-input.
// Drive only its new foreground process. Never click through an overlay.
import AppKit
import ApplicationServices

func fail(_ reason: String) -> Never {
    FileHandle.standardError.write(Data("Browser input test: \(reason)\n".utf8))
    exit(1)
}
let args = CommandLine.arguments
guard args.count == 4, let pid = Int32(args[1]),
      let app = NSRunningApplication(processIdentifier: pid),
      app.executableURL?.resolvingSymlinksInPath().path == args[2],
      AXIsProcessTrusted(), CGPreflightPostEventAccess() else {
    fail("Expected a test app and permission for Accessibility and input events")
}
let root = AXUIElementCreateApplication(pid)
AXUIElementSetMessagingTimeout(root, 0.6)
func wait(_ seconds: Double) {
    RunLoop.current.run(until: Date().addingTimeInterval(seconds))
}
func attribute(_ element: AXUIElement, _ key: String) -> CFTypeRef? {
    var value: CFTypeRef?
    guard AXUIElementCopyAttributeValue(element, key as CFString, &value) == .success else { return nil }
    return value
}
struct Window {
    let id: Int64
    let owner: Int32
    let rect: CGRect
    let level: Int
}
func windows() -> [Window] {
    let rows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements],
                                          kCGNullWindowID) as? [[String: Any]] ?? []
    return rows.compactMap { row in
        guard let id = row[kCGWindowNumber as String] as? Int64,
              let owner = row[kCGWindowOwnerPID as String] as? Int32,
              let bounds = row[kCGWindowBounds as String] as? NSDictionary,
              let rect = CGRect(dictionaryRepresentation: bounds),
              let level = row[kCGWindowLayer as String] as? Int,
              (row[kCGWindowAlpha as String] as? Double ?? 0) > 0 else { return nil }
        return Window(id: id, owner: owner, rect: rect, level: level)
    }
}
func checkFront() {
    guard app.isActive, NSWorkspace.shared.frontmostApplication?.processIdentifier == pid,
          !CGEventSource.buttonState(.combinedSessionState, button: .left),
          !CGEventSource.buttonState(.combinedSessionState, button: .right) else {
        fail("Test window lost focus or mouse is in use")
    }
}
enum Click { case left, right, control }
func click(_ window: Window, _ x: CGFloat, _ y: CGFloat, _ button: Click = .left) {
    let point = CGPoint(x: window.rect.minX + x, y: window.rect.minY + y)
    var element: AXUIElement?
    var owner: pid_t = 0
    let hit = AXUIElementCopyElementAtPosition(AXUIElementCreateSystemWide(), Float(point.x),
                                               Float(point.y), &element)
    guard hit == .success, let element, AXUIElementGetPid(element, &owner) == .success else {
        fail("Cannot verify the click target at \(x), \(y), AX error \(hit.rawValue)")
    }
    guard owner == pid else { fail("Another process covers the click target at \(x), \(y)") }
    let top = windows().first { $0.level == 0 && $0.rect.contains(point) }
    guard window.rect.contains(point), top?.id == window.id else {
        let reason = top?.owner == pid ? "a popup or pane" : "another window"
        fail("Click target at \(x), \(y) covered by \(reason)")
    }
    checkFront()
    let old = CGEvent(source: nil)!.location
    let right = button == .right
    let events: [CGEventType] = right ? [.rightMouseDown, .rightMouseUp] : [.leftMouseDown, .leftMouseUp]
    for kind in events {
        let event = CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point,
                            mouseButton: right ? .right : .left)!
        event.flags = button == .control ? .maskControl : []
        event.setIntegerValueField(.mouseEventClickState, value: 1)
        event.post(tap: .cghidEventTap)
        wait(0.025)
    }
    if CGEvent(source: nil)!.location == point { CGWarpMouseCursorPosition(old) }
}

func key(_ code: CGKeyCode, flags: CGEventFlags = []) {
    checkFront()
    for down in [true, false] {
        let event = CGEvent(keyboardEventSource: nil, virtualKey: code, keyDown: down)!
        event.flags = flags
        if code == 6 { event.keyboardSetUnicodeString(stringLength: 1, unicodeString: [122]) }
        event.postToPid(pid)
        wait(0.035)
    }
}
func checkAddress(typed: Bool = false) {
    guard let focused = attribute(root, kAXFocusedUIElementAttribute),
          attribute(focused as! AXUIElement, kAXRoleAttribute) as? String == "AXTextField" else {
        fail("The address bar did not take focus")
    }
    if typed && (attribute(focused as! AXUIElement, kAXValueAttribute) as? String) != "z" {
        fail("Typing missed the address bar")
    }
}

app.activate(options: [])
wait(0.35)
let panes = windows().filter { $0.owner == pid && $0.level == 0 && $0.rect.height > 300 }
                     .sorted { $0.rect.width > $1.rect.width }
guard panes.count == 2, panes[0].rect.contains(panes[1].rect), panes[1].rect.width >= 380 else {
    fail("Expected a terminal and a visible browser pane")
}
let main = panes[0], web = panes[1]
let addressX = min(245, web.rect.width * 0.55)
func menuVisible() -> Bool {
    windows().contains { $0.owner == pid && $0.level == NSWindow.Level.popUpMenu.rawValue }
}
func waitForMenu(_ visible: Bool, deadline: TimeInterval) {
    let start = ProcessInfo.processInfo.systemUptime
    while menuVisible() != visible && ProcessInfo.processInfo.systemUptime - start < deadline {
        wait(0.01)
    }
    guard menuVisible() == visible else {
        fail(visible ? "Chrome menu did not open" : "Chrome menu still intercepting clicks after dismissal")
    }
}

guard let rounds = Int(args[3]), (1...100).contains(rounds) else { fail("Invalid rounds") }
func typeAddress() {
    click(web, addressX, 22)
    checkAddress()
    key(0, flags: .maskCommand)
    key(6)
    checkAddress(typed: true)
}
func terminal() {
    click(main, (web.rect.minX - main.rect.minX) * 0.80, main.rect.height / 2)
}
let delays: [TimeInterval] = [0, 1, 0.02, 0.05, 0.1, 0.2, 0.4]
for i in 0..<rounds {
    let path = i % 8
    print("Begin round", i + 1, "path", path)
    fflush(stdout)
    typeAddress()
    wait(0.22)
    if path >= 4 {
        key(53)
        click(web, web.rect.width - 28, web.rect.height / 2, path >= 6 ? .control : .right)
    } else {
        click(web, web.rect.width - 22, 22)
    }
    waitForMenu(true, deadline: 0.8)
    wait((i + i / 8) % 2 == 0 ? 0.30 : 0.85)
    switch path {
    case 0, 6: terminal()
    case 1, 4: click(web, 22, web.rect.height - 148)
    case 2, 5, 7: key(53) // Escape
    default:
        terminal()
        typeAddress()
        key(53)
    }
    // The first pass clicks immediately during the fade. Longer runs
    // sweep additional delays and include a full second without input.
    let delay = delays[(i / 8) % delays.count]
    if delay > 0 { wait(delay) }
    if delay == 1 {
        let overlays = windows().filter {
            $0.owner == pid && $0.id != main.id && $0.id != web.id && $0.rect.intersects(web.rect)
        }
        guard overlays.isEmpty else { fail("Popup still visible after one second without input") }
    }
    func upperField() { click(web, 200, 75); key(6) }
    func lowerField() { click(web, 80, web.rect.height - 70); key(6) }
    if path == 2 || path == 5 || path == 7 {
        lowerField()
        upperField()
    } else {
        upperField()
        lowerField()
    }
    waitForMenu(false, deadline: 0.2)
    click(web, addressX, 22)
    checkAddress()
    print("Round", i + 1, "of", rounds, "delay", delay)
    fflush(stdout)
}
// Check real PTY input after leaving Chromium. No shell is running.
terminal()
key(6)
