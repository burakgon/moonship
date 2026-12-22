import MoonshipBridge
import UIKit

/// Distinguish a short correction from a deliberate fling. A fast
/// lift after a one-row drag can report the same speed as a long swipe.
/// Base the allowance on displacement, independent of network timing.
enum ScrollRelease {
    static func speed(_ velocity: CGFloat, displacement: CGFloat, row: CGFloat) -> CGFloat {
        guard velocity.isFinite, displacement.isFinite, row.isFinite, row > 0,
            abs(velocity) > 180, displacement * velocity > 0
        else { return 0 }
        let precision = max(36, min(56, 2.4 * row))
        let travel = abs(displacement) - precision
        guard travel > 0 else { return 0 }
        let ramp = min(1, travel / max(64, 4 * row))
        let gain = ramp * ramp * (3 - 2 * ramp)
        let limit = min(9000, 10 * travel)
        return copysign(min(abs(velocity) * gain, limit), velocity)
    }

    /// The moving band can be much shorter than the grid when a prompt
    /// or menu owns part of the screen. Keep the landing within that band.
    static func coastLimit(rows: Int, row: CGFloat, viewport: CGFloat) -> CGFloat {
        guard rows > 0, row > 0, viewport > 0 else { return 0 }
        let visible = min(CGFloat(rows) * row, viewport)
        let fraction = min(3, max(0, CGFloat(rows - 5) / 5))
        return visible * fraction
    }
}

/// Exponential decay integrated over the actual time between display
/// frames. A 120 Hz display, a 60 Hz display and a missed frame cover
/// the same distance for a given velocity and elapsed time.
struct ScrollVelocity {
    private(set) var speed: CGFloat
    private let rate: CGFloat
    init(speed: CGFloat, rate: CGFloat = 0.998) {
        self.speed = speed.isFinite ? max(-9000, min(9000, speed)) : 0
        self.rate = log(min(0.9999, max(0.9, rate))) * 1000
    }

    mutating func travel(seconds: TimeInterval) -> CGFloat {
        guard seconds.isFinite && seconds > 0 else { return 0 }
        let change = expm1(rate * CGFloat(seconds))
        let step = speed * change / rate
        speed += speed * change
        return step
    }
}

/// Pages use the same absolute row numbers as the Core. Movement is
/// relative to the starting page, preserving sub-row precision even for
/// a long-running terminal with a very large sequence number.
@MainActor
final class HistoryPages {
    struct Slice {
        let screen: Screen
        let offset: CGFloat
    }
    private var pages = [UInt64: Screen]()
    private var requests = [UInt64: Task<Void, Never>]()
    private var warmup: Task<Void, Never>?
    private var session: UInt64 = 0
    private var failed = Set<UInt64>()
    private var origin: UInt64 = 0
    private var oldest: UInt64 = 0
    private var newest: UInt64 = 0
    private var previous: UInt64 = 0
    private var next: UInt64 = 0
    private var rows = 0
    private var limit = 0
    private weak var source: Screen?
    private(set) var active = false
    private(set) var parked = false
    var presenting: Bool { active || parked }
    var rowAdjustment: CGFloat { parked ? offset - difference(top) : 0 }
    private(set) var offset: CGFloat = 0
    private(set) var target: CGFloat = 0
    private(set) var blocked = false

    private var available: CGFloat { min(difference(next), max(difference(previous), target)) }
    var waiting: Bool { blocked && (!requests.isEmpty || available != offset) }
    var atEdge: Bool { atStart || offset == difference(newest) }
    var atStart: Bool { offset == difference(oldest) }
    var top: UInt64 {
        let closest = ScrollbackPosition.shifted(origin, by: Int(offset.rounded()))
        // A visible sliver of scrollback is still history. Jump to Live
        // only when the viewport has actually reached the newest row.
        if closest == newest && newest > oldest && offset < difference(newest) - 0.0001 { return newest - 1 }
        return closest
    }
    var start: UInt64 { oldest }
    var settled: Screen? { pages[top] }
    var end: UInt64 { newest }
    var slices: [Slice] {
        guard presenting else { return [] }
        let count = CGFloat(rows)
        // After a reversed flick the cache may contain several partly
        // overlapping screens. Never paint a row three or four times.
        let nearby = pages.keys.filter { abs(difference($0) - offset) < count }
        guard let first = nearby.filter({ difference($0) <= offset }).max(), let above = pages[first] else { return [] }
        let dy = difference(first) - offset
        var answer = [Slice(screen: above, offset: dy)]
        if dy < 0, let second = nearby.filter({ difference($0) > offset }).min(), let below = pages[second] {
            answer.append(Slice(screen: below, offset: difference(second) - offset))
        }
        return answer
    }

    private func difference(_ row: UInt64) -> CGFloat {
        row >= origin ? CGFloat(row - origin) : -CGFloat(origin - row)
    }

    func reset() {
        finish()
        pages.removeAll()
        source = nil
        oldest = 0
    }

    func finish(preservePosition: Bool = false) {
        parked = preservePosition && active && abs(offset - difference(top)) > 0.0001
        active = false
        session &+= 1
        warmup?.cancel()
        warmup = nil
        for request in requests.values { request.cancel() }
        requests.removeAll()
        failed.removeAll()
    }

    // The live grid takes priority. Warm just the preceding screen once
    // an attachment has settled, never a floating preview or a raw shell.
    func warm(_ terminal: Terminal) {
        guard !terminal.raw, !terminal.previewOnly, !terminal.showingHistory,
            let live = terminal.live, live.first > 0, !live.alternate, fits(live)
        else { return }
        warmup?.cancel()
        warmup = Task { [weak self, weak terminal, weak live] in
            try? await Task.sleep(for: .milliseconds(220))
            guard !Task.isCancelled, let self, let terminal, let live, terminal.live === live,
                terminal.ready, !terminal.previewOnly, !terminal.showingHistory, !presenting, !live.alternate,
                terminal.host?.selected == terminal.id, terminal.host?.canInteract == true
            else { return }
            prepare(live)
            origin = live.first
            newest = origin
            load(ScrollbackPosition.shifted(origin, by: -rows), terminal)
        }
    }

    /// The page that ends where the live screen begins, as far as it is here
    /// by now. It is looked at while the view is taller than the screen.
    func above(_ live: Screen) -> Screen? {
        guard !presenting, !live.alternate, fits(live) else { return nil }
        let reach = UInt64(live.rows)
        if source === live, rows == Int(live.rows),
            let top = pages.keys.filter({ $0 < live.first && live.first - $0 <= reach }).min()
        {
            return pages[top]
        }
        let top = max(live.start, live.first - min(live.first, reach))
        guard top < live.first else { return nil }
        prepare(live)
        store(top: top, bytes: live.viewport(top))
        return pages[top]
    }

    /// Use the same coordinate space for taps and scrolling. Include
    /// one overlapping row where possible to recover the final wrap,
    /// without letting a cached page replace cells that are on screen.
    func link(_ cell: CellPoint, in screen: Screen, live: Screen?, visualRow: CGFloat? = nil) -> String {
        if parked, let visualRow {
            // The partial row at either edge can belong to a different
            // page than the nearest integer viewport used for selection.
            for slice in slices.reversed() {
                let row = visualRow - slice.offset
                if row >= 0, row < CGFloat(slice.screen.rows) {
                    return link(.init(row: UInt16(row), col: cell.col), in: slice.screen, live: live)
                }
            }
        }
        guard let live, !screen.alternate, !live.alternate, screen.columns == live.columns,
            screen.rows == live.rows, fits(live)
        else { return screen.link(cell) }
        let top = screen.first
        let distance = max(1, Int(screen.rows) - 1)
        func context(above: Bool) -> Screen? {
            let desired = ScrollbackPosition.shifted(top, by: above ? -distance : distance)
            let local = min(live.first, max(live.start, desired))
            if above ? local < top : local > top, absDistance(local, top) <= UInt64(screen.rows) {
                if local == live.first { return live }
                let neighbor = Screen(live.columns, live.rows)
                neighbor.number(local)
                neighbor.feed(live.viewport(local))
                return neighbor
            }
            guard source === live else { return nil }
            let candidates = pages.keys.filter {
                (above ? $0 < top : $0 > top) && absDistance($0, top) <= UInt64(screen.rows)
            }
            guard let nearest = candidates.min(by: { absDistance($0, desired) < absDistance($1, desired) }) else {
                return nil
            }
            return pages[nearest]
        }
        return screen.link(cell, older: context(above: true), newer: context(above: false))
    }

    private func absDistance(_ a: UInt64, _ b: UInt64) -> UInt64 { max(a, b) - min(a, b) }

    /// Search and the history slider can jump outside the local ring.
    /// Warm only the missing neighbors of a settled remote viewport.
    func warmEdges(_ terminal: Terminal, at screen: Screen, start: UInt64) {
        guard !presenting, let live = terminal.live, fits(live), !terminal.raw, !terminal.previewOnly,
            !live.alternate, screen.first <= live.start
        else { return }
        warmup?.cancel()
        warmup = Task { [weak self, weak terminal, weak live, weak screen] in
            try? await Task.sleep(for: .milliseconds(160))
            guard !Task.isCancelled, let self, let terminal, let live, let screen,
                terminal.live === live, terminal.visible === screen, terminal.ready, !presenting,
                terminal.host?.canInteract == true
            else { return }
            prepare(live)
            origin = screen.first
            newest = live.first
            oldest = start
            let step = max(1, rows - 1)
            if start < origin { load(max(start, ScrollbackPosition.shifted(origin, by: -step)), terminal) }
            let following = min(newest, ScrollbackPosition.shifted(origin, by: step))
            if following > origin && following < live.start { load(following, terminal) }
        }
    }

    private func fits(_ screen: Screen) -> Bool {
        let cells = Int(screen.columns) * Int(screen.rows)
        return cells > 0 && cells <= 65_536
    }

    private func prepare(_ live: Screen) {
        if source !== live || rows != Int(live.rows) {
            reset()
            source = live
        }
        rows = Int(live.rows)
        limit = max(4, min(8, 128_000 / max(1, Int(live.columns) * rows)))
    }

    func begin(_ terminal: Terminal, start: UInt64) -> Bool {
        guard let live = terminal.live, let screen = terminal.visible, !live.alternate, fits(live),
            live.rows == screen.rows, live.columns == screen.columns,
            live.first > (terminal.raw ? live.start : start)
        else { return false }
        prepare(live)
        warmup?.cancel()
        if active || (parked && terminal.historyTop == top && top <= live.first && (!terminal.raw || top >= live.start))
        {
            parked = false
            active = true
            target = offset
            blocked = false
            newest = live.first
            if terminal.raw { oldest = live.start }
            updateRange()
            return true
        }
        parked = false
        newest = live.first
        oldest = min(newest, terminal.raw ? live.start : max(start, oldest))
        origin = min(newest, max(oldest, terminal.historyTop ?? newest))
        target = 0
        offset = 0
        blocked = false
        // A cached page that included the live tail may have been
        // overwritten in place by a TUI. Freeze that page for this gesture.
        pages = pages.filter { $0.key >= oldest && $0.key < newest && newest - $0.key >= UInt64(rows) }
        failed.removeAll()
        if screen === live {
            store(top: origin, bytes: live.viewport(origin))
        } else {
            pages[origin] = screen
        }
        active = true
        updateRange()
        prefetch(terminal, backwards: true)
        return true
    }

    /// Work only inside a contiguous window, even if QUIC completes a
    /// later page first. Resume as the missing neighbor arrives.
    @discardableResult
    func move(_ delta: CGFloat, on terminal: Terminal, elapsed: TimeInterval = 0) -> CGFloat {
        guard active, delta.isFinite else { return offset }
        let count = CGFloat(rows)
        let reversed = delta * (target - offset) < 0
        let pending = reversed ? offset : target
        target = min(difference(newest), max(difference(oldest), pending + delta))
        target = min(offset + count * 1.5, max(offset - count * 1.5, target))
        if target != offset { prefetch(terminal, backwards: target < offset) }
        // A delayed page can unblock more than an entire screen at
        // once. Recover that debt on display ticks, never in one flash.
        // New movement in the other direction is applied immediately.
        if blocked && !reversed {
            offset += Self.recover(available - offset, rows: count, seconds: elapsed)
        } else {
            offset = available
        }
        blocked = offset != target
        return offset
    }

    static func recover(_ distance: CGFloat, rows: CGFloat, seconds: TimeInterval) -> CGFloat {
        guard seconds > 0, seconds.isFinite, distance.isFinite else { return 0 }
        if abs(distance) < 0.02 { return distance }
        let dt = CGFloat(min(seconds, 0.05))
        let limit = rows * dt * 6
        return min(limit, max(-limit, -distance * expm1(-dt * 30)))
    }

    private func prefetch(_ terminal: Terminal, backwards: Bool) {
        let margin = CGFloat(rows) * 1.4
        for _ in 0..<2 {
            if backwards && previous > oldest && target - difference(previous) < margin {
                let before = max(oldest, ScrollbackPosition.shifted(previous, by: -rows))
                load(before, terminal)
                if requests[before] != nil && before > oldest {
                    load(max(oldest, ScrollbackPosition.shifted(before, by: -rows)), terminal)
                    return
                }
            } else if !backwards && next < newest && difference(next) - target < margin {
                let after = min(newest, ScrollbackPosition.shifted(next, by: rows))
                load(after, terminal)
                if requests[after] != nil && after < newest {
                    load(min(newest, ScrollbackPosition.shifted(after, by: rows)), terminal)
                    return
                }
            } else {
                break
            }
        }
    }

    private func updateRange() {
        let sorted = pages.keys.sorted()
        guard let covered = sorted.last(where: { difference($0) <= offset }) ?? sorted.first else { return }
        previous = covered
        next = covered
        for key in sorted.reversed() where key < previous && previous - key <= UInt64(rows) { previous = key }
        for key in sorted where key > next && key - next <= UInt64(rows) { next = key }
    }

    private func store(top: UInt64, bytes: Data) {
        guard let source else { return }
        let page = Screen(source.columns, source.rows)
        page.number(top)
        page.feed(bytes)
        pages[top] = page
        while pages.count > limit {
            let sorted = pages.keys.sorted()
            if let redundant = (1..<(sorted.count - 1)).first(where: {
                sorted[$0] != top && sorted[$0 + 1] - sorted[$0 - 1] <= UInt64(rows)
            }) {
                pages[sorted[redundant]] = nil
            } else {
                let candidates = sorted.filter { $0 != top }
                guard
                    let far = candidates.max(by: {
                        abs(difference($0) - target) < abs(difference($1) - target)
                    })
                else { break }
                pages[far] = nil
            }
        }
        if active { updateRange() }
    }

    private func load(_ position: UInt64, _ terminal: Terminal) {
        guard let live = source, terminal.live === live, pages[position] == nil, requests[position] == nil,
            !failed.contains(position)
        else {
            return
        }
        if position >= live.start && position <= live.first {
            store(top: position, bytes: live.viewport(position))
            return
        }
        guard !terminal.raw, requests.count < 2, let host = terminal.host, host.canInteract else { return }
        let token = session
        requests[position] = Task { [weak self, weak host, weak terminal] in
            var received = false
            defer {
                if let self, session == token {
                    requests[position] = nil
                    if !received { failed.insert(position) }
                }
            }
            guard let host, let terminal, !Task.isCancelled,
                case .scroll(let top, let start, let end, let data) = try? await host.request(
                    .scroll(terminal.id, position)),
                let self, session == token, !Task.isCancelled, terminal.live === source, terminal.ready,
                start <= top, top <= end, top == min(end, max(start, position)), top <= newest,
                data.count <= 4 << 20
            else { return }
            received = true
            oldest = max(oldest, start)
            store(top: top, bytes: data)
        }
    }
}

/// Rasterize each history page once, even while crossing a page seam.
/// A display-link tick only moves layers, never the SwiftUI layout.
@MainActor
final class HistoryImages {
    private struct Image {
        let screen: Screen
        let pixels: CGImage
    }
    private var cache = [Image]()
    private weak var previous: GridPainter?
    private var extent: CGSize = .zero
    private var density: CGFloat = 0

    func reset() { cache.removeAll() }

    func present(
        _ pages: HistoryPages, on view: UIView, surface: ScrollSurface, painter: GridPainter,
        area: CGRect, scale: CGFloat
    ) {
        let slices = pages.slices
        guard let first = slices.first else { return }
        let sample = first.screen
        let ratio = GridProjection(area, cell: painter.cell, columns: sample.columns, rows: sample.rows).ratio
        let row = painter.cell.height * ratio
        let height = row * CGFloat(sample.rows)
        let size = CGSize(width: area.width, height: height)
        guard height > 0 else { return }
        if extent != size || density != scale || previous !== painter {
            reset()
            extent = size
            density = scale
            previous = painter
        }
        if cache.count > 2 { cache.removeAll { image in !slices.contains { $0.screen === image.screen } } }
        func image(_ screen: Screen) -> CGImage? {
            if let cached = cache.first(where: { $0.screen === screen }) { return cached.pixels }
            guard let pixels = ScrollPixels.make(screen, painter: painter, size: size, scale: scale, cursor: false)
            else { return nil }
            cache.append(Image(screen: screen, pixels: pixels))
            return pixels
        }
        guard let main = image(first.screen) else { return }
        let second = slices.count > 1 ? slices.last : nil
        let current = second.flatMap { image($0.screen) }
        let offset = first.offset * row
        // Round the first edge once. Both textures meet at that pixel.
        let joint = (offset * scale).rounded() / scale + (height * scale).rounded() / scale
        let next = min(joint, (second?.offset ?? 0) * row)
        surface.show(
            on: view, area: CGRect(origin: area.origin, size: size), scale: scale,
            background: UIColor(rgb: painter.theme.background).cgColor,
            current: current ?? main, offset: current == nil ? offset : next,
            previous: current == nil ? nil : main, previousOffset: offset)
    }
}

@MainActor
final class ScrollClock {
    weak var view: GridView?
    init(_ view: GridView) { self.view = view }
    @objc func frame(_ link: CADisplayLink) {
        guard let view else {
            link.invalidate()
            return
        }
        view.animateScroll(link)
    }
}
