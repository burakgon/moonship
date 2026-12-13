import MoonshipLink
import OpenScreensCore
import UIKit

/// Keep the input point independent of the capture resolution and
/// preview zoom. Changing video quality must not change pointer speed.
struct LivePointerMotion {
    private(set) var point = CGPoint(x: 0.5, y: 0.5)
    private(set) var anchor: CGPoint?
    private var residue = CGSize.zero
    private let acceleration = PointerAcceleration()

    mutating func place(_ p: CGPoint) {
        guard p.x.isFinite, p.y.isFinite else { return }
        point = CGPoint(x: min(1, max(0, p.x)), y: min(1, max(0, p.y)))
    }

    mutating func cancel() {
        anchor = nil
        residue = .zero
    }

    func click(_ kind: ControlPacket.Kind) -> ControlPacket {
        ControlPacket(kind, x: point.x, y: point.y)
    }

    mutating func move(_ delta: CGSize, interval: TimeInterval, size: CGSize) -> ControlPacket? {
        guard size.width > 0, size.height > 0 else { return nil }
        let motion = acceleration.movement(for: delta, interval: interval)
        let scale = max(size.width, size.height) / 940
        let previous = point
        place(CGPoint(x: point.x + motion.width * scale / size.width, y: point.y + motion.height * scale / size.height))
        // Direct accepts a complete drag, never a held remote button.
        return anchor == nil && point != previous ? click(.move) : nil
    }

    mutating func down() { anchor = point }

    mutating func up() -> ControlPacket? {
        guard let start = anchor else { return nil }
        anchor = nil
        if start == point { return click(.click) }
        return ControlPacket(.drag, x: start.x, y: start.y, dx: point.x, dy: point.y)
    }

    mutating func scroll(_ delta: CGSize) -> ControlPacket? {
        guard delta.width.isFinite, delta.height.isFinite, anchor == nil else { return nil }
        let x = max(-1200, min(1200, residue.width + delta.width))
        let y = max(-1200, min(1200, residue.height + delta.height))
        let dx = x.rounded()
        let dy = y.rounded()
        residue = CGSize(width: x - dx, height: y - dy)
        guard dx != 0 || dy != 0 else { return nil }
        return ControlPacket(.scroll, x: point.x, y: point.y, dx: dx, dy: dy)
    }
}

/// The live cursor is a layer on the viewport. Gestures can update its
/// position between network frames without rebuilding SwiftUI at 120 Hz.
@MainActor final class LivePointer {
    weak var viewport: LiveCanvas.Viewport?
    private(set) var motion = LivePointerMotion()
    private var capture: UUID?

    func connect(_ view: LiveCanvas.Viewport, id: UUID) {
        if capture != id { motion = LivePointerMotion() }
        capture = id
        viewport = view
        display()
    }

    func place(_ point: CGPoint) {
        motion.cancel()
        motion.place(point)
        display()
    }

    func move(_ delta: CGSize, interval: TimeInterval, size: CGSize) -> ControlPacket? {
        defer { display() }
        return motion.move(delta, interval: interval, size: size)
    }

    func beginDrag() {
        motion.down()
        display()
    }

    func endDrag() -> ControlPacket? {
        defer { display() }
        return motion.up()
    }

    func scroll(_ delta: CGSize) -> ControlPacket? { motion.scroll(delta) }

    func cancel() {
        motion.cancel()
        display()
    }

    private func display() { viewport?.mark(motion.point, dragging: motion.anchor != nil) }
}

/// Pointer samples may arrive more often than the remote display can
/// present. Send the first sample immediately and retain at most one
/// recent sample when the receipt window fills. Never defer a key,
/// click or completed drag.
struct PointerQueue {
    private var latest: (packet: ControlPacket, time: ContinuousClock.Instant)?
    static let window = 8

    mutating func admit(_ packet: ControlPacket, pending: Int, at time: ContinuousClock.Instant = .now)
        -> ControlPacket?
    {
        guard packet.kind == .move || packet.kind == .scroll else {
            latest = nil
            return packet
        }
        guard pending >= Self.window else {
            latest = nil
            return packet
        }
        if packet.kind == .scroll, let old = latest, old.packet.kind == .scroll,
            old.time.duration(to: time) < .milliseconds(90), old.packet.x == packet.x, old.packet.y == packet.y
        {
            latest = (
                ControlPacket(
                    .scroll, x: packet.x, y: packet.y,
                    dx: min(1200, max(-1200, old.packet.dx + packet.dx)),
                    dy: min(1200, max(-1200, old.packet.dy + packet.dy))), time
            )
        } else {
            latest = (packet, time)
        }
        return nil
    }

    mutating func release(pending: Int, at time: ContinuousClock.Instant = .now) -> ControlPacket? {
        guard pending < Self.window, let queued = latest else { return nil }
        latest = nil
        guard queued.time.duration(to: time) < .milliseconds(115) else { return nil }
        return queued.packet
    }
}
