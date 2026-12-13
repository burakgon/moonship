import MoonshipBridge
import SwiftUI

/// All rectangles are in the window coordinate space. A shared displacement
/// preserves the seams of a split even when the two fingers straddle a seam.
struct PinchGeometry: Equatable {
    let start: CGRect
    let end: CGRect
    let origin: CGPoint

    var distance: CGFloat {
        // Very tall cards and nearly full-width ones still need a comfortable
        // range of motion. In between, the size follows the fingers directly.
        guard !start.isEmpty, !end.isEmpty else { return 0.54 }
        let a = min(start.width / end.width, end.width / start.width)
        let b = min(start.height / end.height, end.height / start.height)
        return min(0.72, max(0.39, 1 - min(a, b)))
    }

    func relative(_ rect: CGRect) -> CGRect {
        guard start.width > 0, start.height > 0 else { return rect }
        let x = end.width / start.width
        let y = end.height / start.height
        return CGRect(
            x: end.minX + (rect.minX - start.minX) * x, y: end.minY + (rect.minY - start.minY) * y,
            width: rect.width * x, height: rect.height * y)
    }

    func follow(_ point: CGPoint, progress p: CGFloat) -> CGSize {
        guard start.width > 0, start.height > 0 else { return .zero }
        let x = (origin.x - start.minX) / start.width
        let y = (origin.y - start.minY) / start.height
        let target = CGPoint(x: end.minX + x * end.width, y: end.minY + y * end.height)
        // Keep the content directly under the fingers at first, then let
        // the target layout take over gradually. Translation stays live
        // even when the fingers stop changing their separation.
        let anchor = p * (1 - p)
        return CGSize(
            width: point.x - origin.x + (origin.x - target.x) * anchor,
            height: point.y - origin.y + (origin.y - target.y) * anchor)
    }

    static func frame(_ start: CGRect, _ end: CGRect, _ pose: PinchPose) -> CGRect {
        let p = pose.progress
        return CGRect(
            x: start.minX + (end.minX - start.minX) * p + pose.offset.width,
            y: start.minY + (end.minY - start.minY) * p + pose.offset.height,
            width: start.width + (end.width - start.width) * p,
            height: start.height + (end.height - start.height) * p)
    }
}

struct PinchPose: Equatable {
    var progress: CGFloat = 0
    var offset = CGSize.zero
    static let rest = PinchPose()
}

/// A critically damped spring with an analytic solution. Sampling at
/// 60 or 120 Hz gives the same trajectory, including after a late frame.
struct PinchRelease {
    let initial: PinchPose
    let speed: CGFloat
    let drift: CGSize
    let commit: Bool
    let time: CFTimeInterval
    let start: CFTimeInterval
    var goal: CGFloat { commit ? 1 : 0 }
    var end: PinchPose { .init(progress: goal) }

    func sample(at now: CFTimeInterval) -> PinchPose {
        let seconds = max(0, now - start)
        guard seconds < time else { return end }
        let rate = 8 / time
        let decay = exp(-rate * seconds)
        func spring(_ value: CGFloat, _ velocity: CGFloat) -> CGFloat {
            (value + (velocity + rate * value) * seconds) * decay
        }
        return PinchPose(
            progress: min(1, max(0, goal + spring(initial.progress - goal, speed))),
            offset: CGSize(
                width: spring(initial.offset.width, drift.width),
                height: spring(initial.offset.height, drift.height)))
    }
}

/// Geometry and visual state are captured once. No input handler, PTY
/// resize, second login or second attachment is created by a moving pane.
@MainActor
struct PanelPath: Identifiable {
    struct Endpoint {
        let outer: CGRect
        let canvas: CGRect
        let heading: CGFloat
        let radius: CGFloat
        var shelf = false

        static func tile(_ box: CGRect) -> Endpoint {
            Endpoint(
                outer: box,
                canvas: CGRect(
                    x: box.minX + 7, y: box.minY + 51,
                    width: max(1, box.width - 14), height: max(1, box.height - 58)), heading: 44, radius: 14,
                shelf: true)
        }

        static func pane(_ box: CGRect, multiple: Bool, canvas: CGRect? = nil) -> Endpoint {
            let header: CGFloat = multiple ? 44 : 0
            let grid =
                canvas
                ?? CGRect(
                    x: box.minX, y: box.minY + header,
                    width: box.width, height: max(1, box.height - header))
            return Endpoint(
                outer: box, canvas: grid.insetBy(dx: min(8, grid.width * 0.25), dy: min(4, grid.height * 0.25)),
                heading: header, radius: multiple ? 16 : 0)
        }
    }

    let terminal: Terminal
    let selected: Bool
    let start: Endpoint
    let end: Endpoint
    let snapshot: Screen?
    nonisolated let id: TerminalID

    init(_ terminal: Terminal, selected: Bool, from: Endpoint, to: Endpoint, snapshot: Screen?) {
        self.terminal = terminal
        self.id = terminal.id
        self.selected = selected
        self.start = from
        self.end = to
        self.snapshot = snapshot
    }
}

/// Reuse the same crop at the end of the gesture and in the resting
/// overview. Keep a minimum readable text size and reveal the cursor row.
struct TerminalCrop {
    let scale: CGFloat
    let shift: CGFloat
    let canvas: CGRect

    init(_ box: CGRect, cell: CGSize, pointSize: CGFloat, columns: UInt16, rows: UInt16, row: UInt16, shelf: Bool) {
        let fitted = GridProjection(box, cell: cell, columns: columns, rows: rows).ratio
        // Keep a few words visible on a thumbnail that is only
        // one quarter of a phone wide, without adjusting the PTY font.
        let previewSize = min(8.6, max(3.9, box.width / 19))
        scale = shelf ? max(fitted, min(1, previewSize / max(1, pointSize))) : fitted
        let width = max(box.width, CGFloat(columns) * cell.width * scale)
        let height = max(box.height, CGFloat(rows) * cell.height * scale)
        let cursor = (CGFloat(row) + 2) * cell.height * scale
        shift = shelf ? max(0, min(height - box.height, cursor - box.height)) : 0
        canvas = CGRect(x: box.minX, y: box.minY - shift, width: width, height: height)
    }
}
