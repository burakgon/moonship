import UIKit

/// Remote wheel input must keep its original cell and session. Animation
/// is local, while only whole wheel notches travel on the wire.
@MainActor
final class ProgramScroll {
    /// Retain only the range of rows that actually moved, never the text
    /// or a stale picture. A fresh gesture must still earn its own coast.
    struct Band {
        fileprivate weak var grid: Screen?
        fileprivate let columns, lines: UInt16
        fileprivate let rows: Range<Int>
        fileprivate let generation, input: UInt64
        fileprivate let deadline: CFTimeInterval
    }
    private(set) var settledBand: Band?
    private let columns, lines: UInt16
    private let grid: Screen
    private var point: GridProjection.Hit
    private let painter: GridPainter
    private let area: CGRect
    private let scale: CGFloat
    private let height: CGFloat
    private let background: CGColor
    private let alternate: Bool
    private let generation: UInt64
    private var sent: UInt64
    private var frames = WheelFrames<CGImage>()
    private var latency: TimeInterval = 0
    private var pixels: CGImage?
    private var text: [Substring]
    private var region: Range<Int>?
    private var motion = WheelTravel()
    private var lastResponse: CFTimeInterval
    private var lastRequest: CFTimeInterval = 0
    private var firstRequest: CFTimeInterval?
    private var responseWindow: CFTimeInterval = 0.15
    private var isDirty = false
    private var released: CFTimeInterval?
    private var stopping = false
    private var reduceMotion = false
    private var velocity = ScrollVelocity(speed: 0)
    private var dragDistance: CGFloat = 0
    private var distance: CGFloat = 0
    private(set) var presenting = false
    var displayedOffset: CGFloat { region == nil ? 0 : frames.offset }

    init?(
        _ terminal: Terminal, grid: Screen, hit: GridProjection.Hit,
        painter: GridPainter, area: CGRect, scale: CGFloat, rowHeight: CGFloat
    ) {
        guard grid === terminal.live, terminal.canType, !terminal.showingHistory,
            Int(grid.columns) * Int(grid.rows) <= 65_536, rowHeight > 0, !area.isEmpty,
            grid.tracksMouse
        else { return nil }
        self.grid = grid
        columns = grid.columns
        lines = grid.rows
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
        if let latency = terminal.host?.latency { allowResponse(after: latency / 1000) }
    }

    /// Give the final notch a chance to arrive even when it was sent
    /// before the finger lifted. Bound the wait when a menu ignores it.
    private func allowResponse(after seconds: TimeInterval) {
        guard seconds.isFinite else { return }
        latency = max(latency, min(0.4, seconds))
        responseWindow = max(responseWindow, min(0.55, seconds * 1.5 + 0.04))
    }

    func outputChanged() { isDirty = true }

    func use(_ band: Band, now: CFTimeInterval = CACurrentMediaTime()) {
        guard band.grid === grid, band.input == sent, band.generation == generation,
            band.lines == lines, band.columns == columns, now < band.deadline,
            band.rows.contains(Int(point.cell.row)), !isDirty, !presenting
        else { return }
        region = band.rows
    }

    /// A second drag can overtake the replies to the first one.
    /// Keep the visible frame pair, but use the new gesture's cell, speed
    /// and travel. No extra wheel input is sent at the transition.
    func continueDrag(at hit: GridProjection.Hit) -> Bool {
        guard released != nil, !reduceMotion, motion.confirmed, presenting,
            let region, region.contains(Int(hit.cell.row)), frames.previous != nil
        else { return false }
        point = hit
        motion.resume(at: frames.offset)
        stopping = false
        released = nil
        velocity = ScrollVelocity(speed: 0)
        distance = 0
        dragDistance = 0
        return true
    }

    func valid(for terminal: Terminal, painter: GridPainter?, area: CGRect) -> Bool {
        grid === terminal.live && grid.rows == lines && grid.columns == columns
            && self.painter === painter && self.area == area && terminal.canType
            && terminal.inputGeneration == sent && terminal.scrollGeneration == generation
            && terminal.host?.selectedTerminal === terminal && terminal.selection == nil
            && !terminal.showingHistory && !terminal.isFinding && !terminal.drawing && grid.alternate == alternate
            && grid.tracksMouse
    }

    func move(_ delta: CGFloat, terminal: Terminal) -> Bool {
        guard grid.tracksMouse else { return false }
        guard delta.isFinite else { return false }
        if released == nil { dragDistance += delta }
        let steps = motion.advance(delta / height)
        guard steps != 0 else { return true }
        guard terminal.sendWheel(steps, on: grid, at: point) else { return false }
        sent = terminal.inputGeneration
        lastRequest = CACurrentMediaTime()
        if firstRequest == nil { firstRequest = lastRequest }
        return true
    }

    func release(speed: CGFloat, reduceMotion: Bool = false) {
        self.reduceMotion = reduceMotion
        released = CACurrentMediaTime()
        let launch = ScrollRelease.speed(speed, displacement: dragDistance, row: height)
        velocity = ScrollVelocity(speed: launch, rate: UIScrollView.DecelerationRate.normal.rawValue)
    }

    /// Stop sending at touch-down. Keep the surface only while already
    /// requested rows are arriving, so a tap cannot expose the live grid
    /// several rows ahead of what was on screen.
    func stopSending() -> Bool {
        guard released != nil, !reduceMotion, latency > 0.075 || abs(displayedOffset) > 0.35 else { return false }
        stopping = true
        velocity = ScrollVelocity(speed: 0)
        return true
    }

    private func receive(_ now: CFTimeInterval) -> Bool {
        isDirty = false
        guard grid.tracksMouse else { return false }
        let next = grid.text.split(separator: "\n", omittingEmptySubsequences: false)
        // Highlight and cursor changes can leave the text unchanged.
        if next == text, region != nil {
            pixels = ScrollPixels.make(grid, painter: painter, size: area.size, scale: scale, cursor: true)
            return true
        }
        let expected = motion.pending == 0 ? motion.direction : motion.pending
        if let translation = RowTranslation.measure(text, next, direction: expected) {
            region = translation.rows
            if let pixels { frames.accept(pixels, shift: translation.distance, rows: translation.rows.count) }
            if !motion.confirmed, let firstRequest { allowResponse(after: now - firstRequest) }
            motion.accept(translation.distance)
            lastResponse = now
        } else if !motion.confirmed {
            // A changed prompt or menu has no established scrolling rows.
            region = nil
        }
        text = next
        pixels = ScrollPixels.make(grid, painter: painter, size: area.size, scale: scale, cursor: true)
        return true
    }

    /// Only coast after an actual scroll was observed. A menu, application
    /// switch, lost connection or boundary must not accumulate wheel input.
    func frame(
        on view: UIView, surface: ScrollSurface, terminal: Terminal, dt: CFTimeInterval,
        now: CFTimeInterval = CACurrentMediaTime()
    ) -> Bool {
        let redraw = isDirty || !presenting
        if isDirty && !receive(now) { return false }
        var settling = false
        if let released {
            let limit = ScrollRelease.coastLimit(rows: region?.count ?? 0, row: height, viewport: area.height)
            let coasting =
                !stopping && !reduceMotion && motion.confirmed && now - lastResponse < 0.16 && now - released < 1.35
                && abs(velocity.speed) >= 40 && distance < limit
            if coasting {
                let step = velocity.travel(seconds: dt)
                let delta = copysign(min(abs(step), limit - distance), step)
                distance += abs(delta)
                guard move(delta, terminal: terminal) else { return false }
            } else if now - lastRequest > responseWindow || motion.pending == 0 {
                motion.settle(dt)
                settling = true
            }
        }
        motion.constrain(overlap: frames.overlap)
        frames.position(
            finger: motion.offset, coasting: released != nil && !reduceMotion, latency: latency, dt: dt,
            stopping: stopping)
        if settling && abs(frames.offset) * height * scale < 0.5 {
            if !reduceMotion, motion.confirmed, motion.pending == 0, let region {
                settledBand = Band(
                    grid: grid, columns: columns, lines: lines, rows: region, generation: generation,
                    input: sent, deadline: now + 1.5)
            }
            return false
        }
        guard let pixels else { return false }
        presenting = true
        guard let region else {
            // Draw the unshifted grid on the same layer as the scrolling
            // frames. A reply between draw(_:) and the first display tick
            // must never flash a whole row before its fractional offset.
            if redraw {
                surface.show(
                    on: view, area: area, scale: scale, background: background, current: pixels,
                    offset: 0, previous: nil, previousOffset: 0)
            }
            return true
        }
        let start = height * CGFloat(region.lowerBound)
        let end = min(area.height, height * CGFloat(region.upperBound))
        guard end > start else { return false }
        surface.show(
            on: view, area: area, scale: scale, background: background, current: pixels,
            offset: height * frames.offset, previous: frames.previous,
            previousOffset: height * frames.previousOffset, band: start...end)
        return true
    }
}
