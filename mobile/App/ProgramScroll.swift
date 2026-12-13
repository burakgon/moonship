import UIKit

/// Remote wheel input must keep its original cell and session. Animation
/// is local, while only whole wheel notches travel on the wire.
@MainActor
final class ProgramScroll {
    private let grid: Screen
    private let point: GridProjection.Hit
    private let painter: GridPainter
    private let area: CGRect
    private let scale: CGFloat
    private let height: CGFloat
    private let background: CGColor
    private let alternate: Bool
    private let generation: UInt64
    private var sent: UInt64
    private var previous: CGImage?
    private var pixels: CGImage?
    private var text: [Substring]
    private var region: Range<Int>?
    private var motion = WheelTravel()
    private var lastResponse: CFTimeInterval
    private var lastRequest: CFTimeInterval = 0
    private var isDirty = false
    private var released: CFTimeInterval?
    private var velocity = ScrollVelocity(speed: 0)
    private var distance: CGFloat = 0
    var presenting: Bool { region != nil && pixels != nil }

    init?(
        _ terminal: Terminal, grid: Screen, hit: GridProjection.Hit,
        painter: GridPainter, area: CGRect, scale: CGFloat, rowHeight: CGFloat
    ) {
        guard grid === terminal.live, terminal.canType, !terminal.showingHistory,
            Int(grid.columns) * Int(grid.rows) <= 65_536, rowHeight > 0, !area.isEmpty,
            grid.tracksMouse
        else { return nil }
        self.grid = grid
        self.painter = painter
        self.area = area
        self.scale = scale
        point = hit
        height = rowHeight
        background = UIColor(rgb: painter.theme.background).cgColor
        alternate = grid.alternate
        sent = terminal.inputGeneration
        generation = terminal.scrollGeneration
        lastResponse = CACurrentMediaTime()
        text = grid.text.split(separator: "\n", omittingEmptySubsequences: false)
        pixels = ScrollPixels.make(grid, painter: painter, size: area.size, scale: scale, cursor: true)
    }

    func outputChanged() { isDirty = true }

    func valid(for terminal: Terminal, painter: GridPainter?, area: CGRect) -> Bool {
        grid === terminal.live && self.painter === painter && self.area == area && terminal.canType
            && terminal.inputGeneration == sent && terminal.scrollGeneration == generation
            && terminal.host?.selectedTerminal === terminal && terminal.selection == nil
            && !terminal.showingHistory && !terminal.isFinding && !terminal.drawing && grid.alternate == alternate
            && grid.tracksMouse
    }

    func move(_ delta: CGFloat, terminal: Terminal) -> Bool {
        guard grid.tracksMouse else { return false }
        let steps = motion.advance(delta / height)
        guard steps != 0 else { return true }
        let single = grid.mouse(steps > 0 ? 3 : 4, point.cell, point.x, point.y)
        guard !single.isEmpty else { return false }
        var packet = single
        for _ in 1..<abs(steps) { packet.append(single) }
        guard terminal.send(packet, wheel: true) else { return false }
        sent = terminal.inputGeneration
        lastRequest = CACurrentMediaTime()
        return true
    }

    func release(speed: CGFloat) {
        released = CACurrentMediaTime()
        velocity = ScrollVelocity(speed: speed, rate: UIScrollView.DecelerationRate.normal.rawValue)
    }

    private func receive(_ now: CFTimeInterval) -> Bool {
        isDirty = false
        guard grid.tracksMouse else { return false }
        let next = grid.text.split(separator: "\n", omittingEmptySubsequences: false)
        guard next != text else { return true }
        let expected = motion.pending == 0 ? motion.direction : motion.pending
        if let translation = RowTranslation.measure(text, next, direction: expected) {
            region = translation.rows
            previous = pixels
            motion.accept(translation.distance)
            lastResponse = now
        }
        text = next
        pixels = ScrollPixels.make(grid, painter: painter, size: area.size, scale: scale, cursor: true)
        return true
    }

    /// Only coast after an actual scroll was observed. A menu, application
    /// switch, lost connection or boundary must not accumulate wheel input.
    func frame(
        on view: UIView, surface: ScrollSurface, terminal: Terminal, dt: CFTimeInterval
    ) -> Bool {
        let now = CACurrentMediaTime()
        if isDirty && !receive(now) { return false }
        if let released {
            let coasting =
                motion.confirmed && now - lastResponse < 0.16 && now - released < 1.35
                && abs(velocity.speed) >= 40 && distance < area.height * 3
            if coasting {
                let delta = velocity.travel(seconds: dt)
                distance += abs(delta)
                guard move(delta, terminal: terminal) else { return false }
            } else if now - lastRequest > 0.15 || motion.pending == 0 {
                motion.settle(dt)
                if abs(motion.offset) * height * scale < 0.5 { return false }
            }
        }
        motion.constrain()
        guard let region, let pixels else { return true }
        let start = height * CGFloat(region.lowerBound)
        let end = min(area.height, height * CGFloat(region.upperBound))
        guard end > start else { return false }
        surface.show(
            on: view, area: area, scale: scale, background: background, current: pixels,
            offset: height * motion.offset, previous: previous,
            previousOffset: height * (motion.offset + CGFloat(motion.previous)), band: start...end)
        return true
    }
}
