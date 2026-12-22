import AppKit
import CoreGraphics
import MoonshipLink

/// No input without a live view, a current Accessibility grant and
/// explicit permission on this Mac. A window never redirects clicks to
/// a covering window, or keystrokes to a different application.
@MainActor enum MacControl {
    struct Window {
        let id: CGWindowID
        let pid: pid_t
        let rect: CGRect
        let layer: Int
        init?(_ value: [String: Any]) {
            guard let id = (value[kCGWindowNumber as String] as? NSNumber)?.uint32Value,
                let pid = (value[kCGWindowOwnerPID as String] as? NSNumber)?.int32Value,
                let shape = value[kCGWindowBounds as String] as? [String: Any],
                let rect = CGRect(dictionaryRepresentation: shape as CFDictionary),
                let layer = value[kCGWindowLayer as String] as? Int,
                (value[kCGWindowAlpha as String] as? Double ?? 1) > 0
            else { return nil }
            self.id = id
            self.pid = pid
            self.rect = rect
            self.layer = layer
        }
    }

    static func apply(_ input: ControlPacket, to target: LiveCapture.Target, header: VideoHeader) throws {
        guard input.valid, header.allowsInput, AXIsProcessTrusted(),
            let source = CGEventSource(stateID: .combinedSessionState)
        else { throw LinkFailure.rejected }
        let bounds: CGRect
        let windows: [Window]
        let focus: Window?
        switch target {
        case .display(let id):
            guard CGDisplayIsOnline(id) != 0, CGDisplayIsAsleep(id) == 0 else { throw LinkFailure.unavailable }
            bounds = CGDisplayBounds(id)
            if input.kind == .key || input.kind == .type {
                let info = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
                windows = (info as? [[String: Any]] ?? []).compactMap(Window.init)
                guard let active = windows.first(where: { $0.layer == 0 }),
                    active.rect.intersects(bounds)
                else { throw LinkFailure.rejected }
                focus = active
            } else {
                windows = []
                focus = nil
            }
        case .window(let id, let pid):
            let info = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID)
            windows = (info as? [[String: Any]] ?? []).compactMap(Window.init)
            guard let window = windows.first(where: { $0.id == id && $0.pid == pid && $0.layer == 0 }) else {
                throw LinkFailure.unavailable
            }
            bounds = window.rect
            focus = window
        #if DEBUG
            case .test: throw LinkFailure.rejected
        #endif
        }
        guard bounds.width > 0, bounds.height > 0,
            abs(bounds.width / bounds.height * CGFloat(header.height) / CGFloat(header.width) - 1) < 0.02
        else { throw LinkFailure.invalid }

        func point(_ x: Double, _ y: Double) throws -> CGPoint {
            let p = CGPoint(
                x: bounds.minX + min(bounds.width - 1, bounds.width * x),
                y: bounds.minY + min(bounds.height - 1, bounds.height * y))
            if let focus {
                guard windows.first(where: { $0.rect.contains(p) && $0.layer >= 0 })?.id == focus.id else {
                    throw LinkFailure.rejected
                }
            }
            return p
        }
        func mouse(_ type: CGEventType, _ position: CGPoint, count: Int = 1, button: CGMouseButton = .left) throws
            -> CGEvent
        {
            guard
                let event = CGEvent(
                    mouseEventSource: source, mouseType: type, mouseCursorPosition: position, mouseButton: button)
            else { throw LinkFailure.unavailable }
            event.flags = []
            event.setIntegerValueField(.mouseEventClickState, value: Int64(count))
            return event
        }
        // Every event of a gesture is made before its first is posted: a
        // button that goes down on this Mac always comes up again.
        func post(_ events: [CGEvent]) {
            for event in events { event.post(tap: .cghidEventTap) }
        }
        func keyboard(_ code: CGKeyCode, flags: CGEventFlags = [], text: String? = nil) throws {
            if let focus {
                guard NSWorkspace.shared.frontmostApplication?.processIdentifier == focus.pid,
                    windows.first(where: { $0.layer == 0 })?.id == focus.id
                else { throw LinkFailure.rejected }
            }
            guard let down = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: true),
                let up = CGEvent(keyboardEventSource: source, virtualKey: code, keyDown: false)
            else { throw LinkFailure.unavailable }
            for key in [down, up] {
                key.flags = flags
                if let text {
                    let units = Array(text.utf16)
                    key.keyboardSetUnicodeString(stringLength: units.count, unicodeString: units)
                }
                if let focus { key.postToPid(focus.pid) } else { key.post(tap: .cghidEventTap) }
            }
        }

        switch input.kind {
        case .move: post([try mouse(.mouseMoved, point(input.x, input.y))])
        case .click, .alternateClick, .doubleClick:
            let p = try point(input.x, input.y)
            let right = input.kind == .alternateClick
            let button: CGMouseButton = right ? .right : .left
            post(
                try (1...(input.kind == .doubleClick ? 2 : 1)).flatMap { count in
                    [
                        try mouse(right ? .rightMouseDown : .leftMouseDown, p, count: count, button: button),
                        try mouse(right ? .rightMouseUp : .leftMouseUp, p, count: count, button: button),
                    ]
                })
        case .drag:
            let from = try point(input.x, input.y)
            let path = try (1...12).map { index in
                let fraction = Double(index) / 12
                return try point(input.x + (input.dx - input.x) * fraction, input.y + (input.dy - input.y) * fraction)
            }
            guard let end = path.last else { return }
            post(
                try [mouse(.leftMouseDown, from)] + path.map { try mouse(.leftMouseDragged, $0) }
                    + [mouse(.leftMouseUp, end)])
        case .scroll:
            let p = try point(input.x, input.y)
            guard
                let scroll = CGEvent(
                    scrollWheelEvent2Source: source, units: .pixel, wheelCount: 2,
                    wheel1: Int32(input.dy.rounded()), wheel2: Int32(input.dx.rounded()), wheel3: 0)
            else { throw LinkFailure.unavailable }
            scroll.location = p
            scroll.flags = []
            scroll.post(tap: .cghidEventTap)
        // A key event carries no more than 20 units.
        case .type: for part in input.text.parts(atMost: 20) { try keyboard(0, text: part) }
        case .key:
            switch input.key {
            case .enter: try keyboard(36)
            case .escape: try keyboard(53)
            case .delete: try keyboard(51)
            case .tab: try keyboard(48)
            case .space: try keyboard(49)
            case .left: try keyboard(123)
            case .right: try keyboard(124)
            case .down: try keyboard(125)
            case .up: try keyboard(126)
            case .copy: try keyboard(8, flags: .maskCommand)
            case .paste: try keyboard(9, flags: .maskCommand)
            case .undo: try keyboard(6, flags: .maskCommand)
            case .selectAll: try keyboard(0, flags: .maskCommand)
            case nil: throw LinkFailure.invalid
            }
        }
    }
}
