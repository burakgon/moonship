import CoreGraphics
import Foundation

/// Only bounded, typed actions. Coordinates are fractions of the displayed
/// image, not of a letterboxed preview or the phone's screen.
public enum SimulatorAction: Equatable, Sendable {
    case touch(CGPoint, CGPoint, seconds: Double)
    case pinch(CGPoint, factor: Double)
    case rotateRight
    case posture(Posture)
    case back, home

    public enum Posture: Int, Sendable, CaseIterable {
        case closed = 0
        case book = 122
        case open = 180
    }

    private static func checked(_ point: CGPoint) throws -> CGPoint {
        guard (0...1).contains(point.x), (0...1).contains(point.y) else { throw BridgeFailure.malformed }
        return point
    }

    private static func duration(_ seconds: Double) throws -> Double {
        guard seconds.isFinite && seconds >= 0 else { throw BridgeFailure.malformed }
        return min(2.5, max(0.06, seconds))
    }

    func appleInput(hasHinge: Bool) throws -> String {
        switch self {
        case .touch(let a, let b, let seconds):
            let start = try Self.checked(a)
            let end = try Self.checked(b)
            let duration = try Self.duration(seconds)
            if a == b { return "touch \(start.x) \(start.y) \(duration)" }
            return "drag \(start.x) \(start.y) \(end.x) \(end.y) \(duration)"
        case .pinch(let center, let factor):
            let c = try Self.checked(center)
            guard factor.isFinite, factor > 0 else { throw BridgeFailure.malformed }
            let gap = min(c.x, 1 - c.x, 0.32)
            guard gap > 0.025 else { throw BridgeFailure.malformed }
            let amount = min(1.95, max(0.25, factor))
            return "pinch \(c.x) \(c.y) \(gap) \(gap * amount) 0.35"
        case .posture(let posture) where hasHinge: return "hinge \(posture.rawValue) 0.6"
        default: throw BridgeFailure.malformed
        }
    }

    func androidInput(width: Int, height: Int) throws -> String {
        func coordinate(_ point: CGPoint) throws -> String {
            guard (1...16384).contains(width), (1...16384).contains(height) else { throw BridgeFailure.malformed }
            let p = try Self.checked(point)
            return "\(min(width - 1, Int(p.x * CGFloat(width)))) \(min(height - 1, Int(p.y * CGFloat(height))))"
        }
        switch self {
        case .touch(let a, let b, let seconds):
            let start = try coordinate(a)
            let end = try coordinate(b)
            let milliseconds = Int(try Self.duration(seconds) * 1000)
            if a == b && milliseconds < 420 { return "shell input tap " + start }
            return "shell input swipe \(start) \(end) \(milliseconds)"
        case .back: return "shell input keyevent KEYCODE_BACK"
        case .home: return "shell input keyevent KEYCODE_HOME"
        case .rotateRight: return "emu rotate"
        default: throw BridgeFailure.malformed
        }
    }
}

extension RemoteSimulator {
    private static let toolPath =
        #"export PATH="$PATH:/opt/homebrew/bin:/usr/local/bin:$HOME/.local/bin:$HOME/Library/Application Support/Moonship/Tools""#

    public func supportsTouch(on ssh: SSHSession) async throws -> Bool {
        let script = Self.toolPath + "\nif command -v devicehubctl >/dev/null; then printf yes; fi"
        return try await ssh.run("exec /bin/sh -c " + Shell.quote(script), limit: 128, seconds: 4) == Data("yes".utf8)
    }

    /// Recheck the live panel and orientation before each action. Pin the
    /// destination panel too, so a fold cannot move the touch to the cover.
    public func send(_ action: SimulatorAction, display: Display, on ssh: SSHSession) async throws {
        guard display.active, let latest = try await displays(on: ssh).first(where: { $0.id == display.id }),
            latest == display
        else { throw BridgeFailure.remote(String(localized: "The display changed. Refresh the preview.")) }
        try Task.checkCancellation()
        if action == .rotateRight {
            _ = try await ssh.run(
                "exec xcrun devicectl device orientation rotate --timeout 8 --device " + id.uuidString + " right",
                limit: 32768, seconds: 10)
            return
        }
        let input = try action.appleInput(hasHinge: hasHinge)
        var panel = ""
        if hasHinge {
            guard let primary = display.primary else { throw BridgeFailure.malformed }
            panel = primary ? " --display outer" : " --display inner"
        }
        let script = Self.toolPath + "\nexec devicehubctl " + id.uuidString + " " + input + panel
        _ = try await ssh.run("exec /bin/sh -c " + Shell.quote(script), limit: 32768, seconds: 15)
    }
}
