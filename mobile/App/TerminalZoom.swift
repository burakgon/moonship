import MoonshipBridge
import SwiftUI

/// The same grip in reverse runs through the same intermediate sizes.
/// Track distance directly and use speed only for the release.
struct TerminalMagnification {
    enum Direction { case overview, pane }
    let progress: CGFloat
    let speed: CGFloat
    var commit: Bool { Self.finish(progress, speed) }

    // UIKit can report a nearly stationary frame with the opposite
    // sign before the first pinch update. Keep the original scale so
    // that the first meaningful sample includes the entire travel.
    static func hasDirection(_ scale: CGFloat) -> Bool {
        abs(scale - 1) > 0.001
    }

    init(scale: CGFloat, velocity: CGFloat, direction: Direction, distance: CGFloat = 0.54, from: CGFloat = 0) {
        let safe = scale.isFinite && scale > 0 ? max(0.03, scale) : 1
        let gap = max(0.01, distance)
        let shrinking = direction == .overview
        let value = shrinking ? 1 - safe : 1 - 1 / safe
        let delta = shrinking ? -velocity : velocity / (safe * safe)
        progress = min(1, max(0, from + value / gap))
        speed = delta.isFinite ? min(5, max(-5, delta / gap)) : 0
    }

    static func finish(_ progress: CGFloat, _ speed: CGFloat) -> Bool {
        if speed < -2 && progress < 0.9 { return false }
        return progress >= 0.44 || (progress > 0.1 && speed > 2)
    }
}

/// Receive changes and cancellations from the same recognizer, including
/// when the two touches land on different sides of a split.
private struct TerminalPinch: UIGestureRecognizerRepresentable {
    let action: (UIGestureRecognizer.State, CGPoint, CGFloat, CGFloat) -> Void
    // Buttons in neighboring previews can each claim a different touch.
    // Once two fingers are down, keep this gesture eligible to cancel both.
    final class Pinch: UIPinchGestureRecognizer {
        override func canBePrevented(by other: UIGestureRecognizer) -> Bool {
            numberOfTouches < 2 && super.canBePrevented(by: other)
        }
    }

    func makeUIGestureRecognizer(context: Context) -> UIPinchGestureRecognizer {
        Pinch()
    }
    func handleUIGestureRecognizerAction(_ gesture: UIPinchGestureRecognizer, context: Context) {
        action(gesture.state, context.converter.location(in: .global), gesture.scale, gesture.velocity)
    }
}

@MainActor @Observable
final class TerminalZoom {
    struct Destination {
        let id: TerminalID
        let split: Bool
    }

    enum Motion {
        case browse
        case focus(Destination)
        case enter(Destination)
        case slide(PaneSlide)
    }

    @Observable final class Reveal {
        var amount: CGFloat = 0
        var slide: CGFloat = 0
    }

    let reveal = Reveal()
    let snapshots = TabSnapshots()
    private(set) var open = false
    private(set) var motion: Motion?
    private(set) var paths = [PanelPath]()
    @ObservationIgnored private(set) var pose = PinchPose.rest
    @ObservationIgnored private(set) var session = UUID()
    @ObservationIgnored weak var stage: TerminalMotionSurface.Stage?
    @ObservationIgnored var workspace = CGRect.zero
    @ObservationIgnored var division: DisplayDivision?
    @ObservationIgnored var advance: CGFloat = 8
    @ObservationIgnored var frames: [TerminalID: CGRect] = [:]
    @ObservationIgnored var clips: [TerminalID: CGRect] = [:]

    @ObservationIgnored private var keyboard = false
    @ObservationIgnored private weak var picked: Terminal?
    @ObservationIgnored private var start: CGPoint?
    @ObservationIgnored private var origin = CGPoint.zero
    @ObservationIgnored private var initial = PinchPose.rest
    @ObservationIgnored private var geometry: PinchGeometry?
    @ObservationIgnored private var lastTime: CFTimeInterval = 0
    @ObservationIgnored private var drift = CGSize.zero
    @ObservationIgnored private var velocity: CGFloat = 0
    @ObservationIgnored private var clock: CADisplayLink?
    @ObservationIgnored private var spring: PinchRelease?
    @ObservationIgnored private weak var owner: Computer?
    @ObservationIgnored private var reduced = false

    var visible: Bool { open || motion != nil }
    var canInteract: Bool { open && motion == nil }
    var showShelf: Bool {
        if case .focus = motion { return false }
        if case .slide = motion { return false }
        return visible
    }

    private func stop() {
        clock?.invalidate()
        clock = nil
        spring = nil
        owner = nil
    }

    private func clear() {
        stop()
        start = nil
        motion = nil
        geometry = nil
        picked = nil
        initial = .rest
        pose = .rest
        paths.removeAll()
        stage = nil
        reveal.amount = open ? 1 : 0
        reveal.slide = 0
        drift = .zero
        velocity = 0
        if !open {
            frames.removeAll()
            clips.removeAll()
            snapshots.reset()
        }
    }

    func interrupt(host: Computer, restoreKeyboard: Bool = false) {
        open = false
        clear()
        if restoreKeyboard && keyboard { host.selectedTerminal?.keyboard = true }
        keyboard = false
    }

    /// A size-class change replaces the recognizer, but an already
    /// open overview belongs to the workspace.
    func endTracking() {
        start = nil
        if spring == nil && motion != nil { clear() }
    }

    func dismiss(on host: Computer, reduce: Bool) {
        guard canInteract else { return }
        picked = host.selectedTerminal
        origin = CGPoint(x: workspace.midX, y: workspace.midY)
        reduced = reduce
        motion = .browse
        pose = .init(progress: 1)
        prepare(on: host)
        settle(on: host, commit: false)
    }

    func choose(_ id: TerminalID, split: Bool, on host: Computer, reduce: Bool) {
        guard canInteract, let terminal = host.terminals[id] else { return }
        picked = terminal
        let box = frames[id] ?? workspace
        origin = CGPoint(x: box.midX, y: box.midY)
        reduced = reduce
        motion = .enter(.init(id: id, split: split))
        prepare(on: host)
        settle(on: host, commit: true)
    }

    private func begin(scale: CGFloat, on host: Computer) {
        guard let active = host.selectedTerminal else { return }
        if open {
            guard scale > 1 else { return }
            guard let hit = TabPanes.target(at: origin, frames: frames, clips: clips, selected: active.id),
                let terminal = host.terminals[hit.id]
            else { return }
            picked = terminal
            motion = .enter(.init(id: hit.id, split: hit.divider && host.canShowPanes))
        } else {
            let panes = (host.group?.ids ?? [active.id]).compactMap { host.terminals[$0] }
            let hit = panes.first { ($0.outerFrame ?? $0.paneFrame)?.contains(origin) == true }
            guard hit != nil || host.browser.visibleDock == nil else { return }
            if scale < 1 {
                picked = hit ?? active
                motion = .browse
            } else {
                guard scale > 1, panes.count > 1, let pane = hit ?? host.selectedTerminal else { return }
                picked = pane
                motion = .focus(.init(id: pane.id, split: false))
            }
        }
        prepare(on: host)
    }

    /// The terminal's existing pan recognizer chooses a single owner at
    /// touch-down. No keyboard or selection changes until the page lands.
    func startSlide(_ side: Side, terminal: Terminal, reduce: Bool) -> Bool {
        guard !visible, let host = terminal.host, host.selectedTerminal === terminal,
            host.group?.ids.count == 1, host.canInteract, !workspace.isEmpty,
            terminal.selection == nil, !terminal.isFinding, !terminal.drawing,
            let tree = host.layout.mobileGroup(containing: terminal.id),
            let dest = PaneNavigation(tree).neighbor(terminal.id, toward: side),
            let target = host.terminals[dest], !target.isClosing
        else { return false }
        let slide = PaneSlide(tree: tree, from: terminal.id, to: dest, side: side, frame: workspace)
        picked = target
        reduced = reduce
        motion = .slide(slide)
        prepare(on: host)
        snapshots.show(target, fitting: terminal.grid)
        return true
    }

    func slide(_ state: UIGestureRecognizer.State, translation: CGPoint, speed: CGPoint, on host: Computer) {
        guard case .slide(let slide) = motion else { return }
        guard host.selected == slide.from, host.terminals[slide.to] === picked,
            host.group?.ids.count == 1
        else {
            clear()
            return
        }
        switch state {
        case .began, .changed:
            let p = min(1, max(0, slide.projected(translation)))
            show(.init(progress: p))
        case .ended:
            velocity = min(5, max(-5, slide.projected(speed)))
            settle(on: host, commit: PaneSlide.finish(progress: pose.progress, speed: velocity, extent: slide.extent))
        case .cancelled, .failed:
            velocity = 0
            settle(on: host, commit: false)
        default: break
        }
    }

    func track(
        _ state: UIGestureRecognizer.State, point: CGPoint, scale: CGFloat, speed: CGFloat,
        on host: Computer, reduce: Bool
    ) {
        if case .slide = motion { return }
        if state == .began {
            stop()
            start = point
            if motion == nil { origin = point }
            reduced = reduce
            initial = pose
            drift = .zero
            velocity = 0
            lastTime = CACurrentMediaTime()
        }
        guard let start else { return }
        if state == .failed || state == .cancelled || state == .ended {
            self.start = nil
            guard let motion else { return }
            let cancelled = state != .ended
            let undo = if case .browse = motion { open } else { false }
            if cancelled || CACurrentMediaTime() - lastTime > 0.075 {
                velocity = 0
                drift = .zero
            }
            settle(on: host, commit: cancelled ? undo : TerminalMagnification.finish(pose.progress, velocity))
            return
        }
        guard point.x.isFinite, point.y.isFinite, scale.isFinite, scale > 0 else { return }
        if motion == nil && TerminalMagnification.hasDirection(scale) { begin(scale: scale, on: host) }
        guard let motion else { return }
        let direction: TerminalMagnification.Direction
        switch motion {
        case .browse: direction = .overview
        case .focus, .enter: direction = .pane
        case .slide: return
        }
        let value = TerminalMagnification(
            scale: scale, velocity: speed, direction: direction,
            distance: geometry?.distance ?? 0.54, from: initial.progress)
        let p = value.progress
        let pointInGrip = CGPoint(x: origin.x + point.x - start.x, y: origin.y + point.y - start.y)
        let offset = geometry?.follow(pointInGrip, progress: p) ?? .zero
        let base = geometry?.follow(origin, progress: initial.progress) ?? .zero
        let now = CACurrentMediaTime()
        let next = PinchPose(
            progress: p,
            offset: CGSize(
                width: initial.offset.width + offset.width - base.width,
                height: initial.offset.height + offset.height - base.height))
        let dt = now - lastTime
        if dt > 0.002 {
            func filtered(_ old: CGFloat, _ delta: CGFloat) -> CGFloat {
                let sample = min(1100, max(-1100, delta / dt))
                return old + (sample - old) * (1 - exp(-dt * 36))
            }
            drift = CGSize(
                width: filtered(drift.width, next.offset.width - pose.offset.width),
                height: filtered(drift.height, next.offset.height - pose.offset.height))
        }
        velocity = value.speed
        lastTime = now
        show(next)
    }

    private func show(_ value: PinchPose) {
        pose = value
        if !reduced { stage?.drawPose(value) }
        switch motion {
        case .browse: reveal.amount = value.progress
        case .enter: reveal.amount = 1 - value.progress
        case .focus, nil: reveal.amount = 0
        case .slide: reveal.slide = value.progress
        }
    }

    private final class Clock {
        weak var zoom: TerminalZoom?
        init(_ zoom: TerminalZoom) { self.zoom = zoom }
        @MainActor @objc func tick(_ link: CADisplayLink) {
            guard let zoom else {
                link.invalidate()
                return
            }
            zoom.step(link)
        }
    }

    private func settle(on host: Computer, commit: Bool) {
        let release = PinchRelease(
            initial: pose, speed: velocity, drift: drift, commit: commit,
            time: reduced ? 0.13 : 0.35, start: CACurrentMediaTime())
        velocity = 0
        drift = .zero
        guard release.initial != release.end else {
            complete(on: host, commit: commit)
            return
        }
        owner = host
        spring = release
        let link = CADisplayLink(target: Clock(self), selector: #selector(Clock.tick(_:)))
        let rate = Float(stage?.window?.windowScene?.screen.maximumFramesPerSecond ?? 120)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: min(60, rate), maximum: rate, preferred: rate)
        link.add(to: .main, forMode: .common)
        clock = link
    }

    private func step(_ link: CADisplayLink) {
        guard let spring, let owner else {
            clear()
            return
        }
        let next = spring.sample(at: link.targetTimestamp)
        if next == spring.end { complete(on: owner, commit: spring.commit) } else { show(next) }
    }

    private func complete(on host: Computer, commit: Bool) {
        switch motion {
        case .browse:
            if commit {
                if !open {
                    keyboard = host.selectedTerminal?.keyboard == true
                    host.selectedTerminal?.keyboard = false
                }
                open = true
            } else if open {
                interrupt(host: host, restoreKeyboard: true)
                return
            }
        case .slide(let slide):
            if commit, let target = host.terminals[slide.to], target === picked, host.selected == slide.from,
                host.layout.mobileGroup(containing: slide.from) == slide.tree, host.group?.ids.count == 1
            {
                if let preview = snapshots.images[slide.to] { target.holdPreview(preview) }
                clear()
                host.selectFromKeyboard(slide.to)
                return
            }
        case .enter(let target), .focus(let target):
            if commit, let terminal = host.terminals[target.id], picked === terminal {
                let restore = keyboard || host.selectedTerminal?.keyboard == true
                for path in paths {
                    if let screen = path.snapshot { path.terminal.holdPreview(screen) }
                }
                interrupt(host: host)
                host.presentPane(target.id, split: target.split)
                if restore && terminal.keepsControls { terminal.keyboard = true }
                return
            }
        case nil: break
        }
        clear()
    }
}

extension TerminalZoom {
    /// Capture the actual frames once both layouts exist. After this point
    /// scrolling, terminal output and finger updates never reflow the panes.
    func prepare(on host: Computer) {
        guard let motion, paths.isEmpty, !reduced, !workspace.isEmpty, let picked else { return }
        typealias Endpoint = PanelPath.Endpoint
        let current = host.group?.ids ?? [picked.id]
        let members = current.compactMap { host.terminals[$0] }
        func pane(_ t: Terminal) -> Endpoint? {
            guard let rect = t.outerFrame ?? t.paneFrame, !rect.isEmpty else { return nil }
            return .pane(rect, multiple: current.count > 1, canvas: t.paneFrame)
        }
        var routes = [PanelPath]()
        func add(_ terminal: Terminal, _ start: Endpoint, _ end: Endpoint) {
            let selected = terminal === picked
            let snapshot = terminal.ready ? nil : snapshots.images[terminal.id]
            let path = PanelPath(terminal, selected: selected, from: start, to: end, snapshot: snapshot)
            routes.append(path)
        }
        switch motion {
        case .browse:
            for terminal in members {
                guard let from = pane(terminal) else { continue }
                guard let tile = frames[terminal.id], !tile.isEmpty else { return }
                add(terminal, from, .tile(tile))
            }
        case .slide(let slide):
            guard let current = host.terminals[slide.from], let from = pane(current) else { return }
            let next = slide.displaced(from.outer, entering: false)
            let previous = slide.displaced(from.outer, entering: true)
            add(current, from, .pane(next, multiple: false))
            add(picked, .pane(previous, multiple: false), .pane(from.outer, multiple: false))
        case .focus:
            guard let start = pane(picked) else { return }
            let projection = PinchGeometry(start: start.outer, end: workspace, origin: origin)
            for terminal in members {
                guard let from = pane(terminal) else { continue }
                let box = projection.relative(from.outer)
                add(terminal, from, .pane(box, multiple: terminal !== picked))
            }
        case .enter(let destination):
            if destination.split, let group = host.layout.mobileGroup(containing: destination.id),
                group.ids.count > 1, host.canShowPanes
            {
                let bounds = workspace.insetBy(dx: 5, dy: 0)
                let items = CompactPanes.preview(
                    group, in: bounds.size, division: division,
                    advance: advance, focused: destination.id)
                for item in items {
                    guard let t = host.terminals[item.id], let tile = frames[item.id], !tile.isEmpty else { continue }
                    let box = item.frame.offsetBy(dx: bounds.minX, dy: bounds.minY)
                    let exact = current == group.ids ? pane(t) : nil
                    add(t, .tile(tile), exact ?? .pane(box, multiple: true))
                }
            } else if let tile = frames[destination.id], !tile.isEmpty {
                add(picked, .tile(tile), .pane(workspace, multiple: false))
            }
        }
        guard let i = routes.firstIndex(where: { $0.selected }) else { return }
        let primary = routes.remove(at: i)
        geometry = PinchGeometry(start: primary.start.outer, end: primary.end.outer, origin: origin)
        routes.append(primary)
        session = UUID()
        paths = routes
    }
}

struct TerminalControlsReveal: ViewModifier {
    let zoom: TerminalZoom
    func body(content: Content) -> some View {
        let amount = zoom.reveal.amount
        content.opacity(1 - min(1, Double(amount) * 2.5))
    }
}

private struct TerminalShelfReveal: ViewModifier {
    let zoom: TerminalZoom
    func body(content: Content) -> some View {
        let p = zoom.reveal.amount
        content.opacity(Double(p * p * (3 - 2 * p)))
    }
}

struct TerminalStage<Content: View>: View {
    let host: Computer
    let zoom: TerminalZoom
    @ViewBuilder let content: Content
    @Environment(Fleet.self) private var fleet
    @Environment(\.accessibilityReduceMotion) private var reduce
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @Environment(Preferences.self) private var preferences

    var body: some View {
        GeometryReader { proxy in
            let viewport = proxy.frame(in: .global)
            ZStack {
                content
                    .environment(zoom)
                    .allowsHitTesting(!zoom.open)
                    .accessibilityHidden(zoom.open)
                    .opacity(zoom.open && zoom.paths.isEmpty ? 0 : 1)
                if zoom.showShelf {
                    TerminalShelf(host: host, zoom: zoom)
                        .modifier(TerminalShelfReveal(zoom: zoom))
                        .allowsHitTesting(zoom.canInteract)
                        .accessibilityHidden(!zoom.open)
                }
                if !zoom.paths.isEmpty {
                    TerminalMotionSurface(
                        zoom: zoom, paths: zoom.paths, viewport: viewport, theme: theme, type: preferences.type,
                        previews: zoom.snapshots.images
                    )
                    .frame(width: proxy.size.width, height: proxy.size.height)
                    .id(zoom.session).allowsHitTesting(false).accessibilityHidden(true)
                }
                if case .slide(let slide) = zoom.motion {
                    PaneSlideMap(slide: slide, zoom: zoom, host: host)
                        .position(
                            x: slide.frame.midX - viewport.minX,
                            y: max(35, slide.frame.maxY - viewport.minY - 38))
                }
            }
            .frame(width: proxy.size.width, height: proxy.size.height)
            .background(theme.backdrop).clipped()
            .contentShape(.rect)
            .gesture(
                TerminalPinch { state, point, scale, speed in
                    guard fleet.panel == nil, phase == .active, !fleet.locked else { return }
                    zoom.track(state, point: point, scale: scale, speed: speed, on: host, reduce: reduce)
                }
            )
            .onChange(of: host.selected) { _, _ in if zoom.visible { zoom.interrupt(host: host) } }
            .onChange(of: phase) { _, next in
                if next == .background { zoom.interrupt(host: host) } else if next != .active { zoom.endTracking() }
            }
            .onChange(of: fleet.panel?.id) { _, id in
                if case .close = fleet.panel, zoom.canInteract { return }
                if id != nil { zoom.interrupt(host: host) }
            }
            .onDisappear { zoom.endTracking() }
        }
    }
}
