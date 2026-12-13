import SwiftUI

enum StrokeAction: Codable, Equatable, Hashable {
    case next, previous, overview, activity, compose, browser, zoom, sidebar
    case escape, enter, tab, controlC, controlD, controlL
    case custom(UUID)

    static let standard: [Self] = [
        .next, .previous, .overview, .activity, .compose, .browser, .zoom, .sidebar,
        .escape, .enter, .tab, .controlC, .controlD, .controlL,
    ]

    @MainActor var label: String {
        switch self {
        case .next: String(localized: "Next terminal")
        case .previous: String(localized: "Previous terminal")
        case .overview: String(localized: "All terminals")
        case .activity: String(localized: "Activity")
        case .compose: String(localized: "Compose")
        case .browser: String(localized: "Browser")
        case .zoom: String(localized: "Zoom pane")
        case .sidebar: String(localized: "Toggle sidebar")
        case .escape: String(localized: "Escape")
        case .enter: String(localized: "Return")
        case .tab: String(localized: "Tab")
        case .controlC: "⌃C"
        case .controlD: "⌃D"
        case .controlL: "⌃L"
        case .custom(let id):
            Preferences.shared.shortcuts.first(where: { $0.id == id })?.label ?? String(localized: "Unavailable")
        }
    }

    @MainActor func run(_ terminal: Terminal, fleet: Fleet) {
        guard let host = terminal.host, host === fleet.current, host.selectedTerminal === terminal,
            !fleet.locked, !fleet.suspended, fleet.panel == nil
        else { return }
        switch self {
        case .next: host.cycle(1)
        case .previous: host.cycle(-1)
        case .overview: fleet.panel = .overview
        case .activity: fleet.panel = .activity
        case .compose: fleet.panel = .compose(host.id, terminal.id)
        case .browser: fleet.panel = .browser(host.id)
        case .zoom:
            host.togglePane(terminal.id)
        case .sidebar:
            if fleet.expanded {
                fleet.visibility = fleet.visibility == .detailOnly ? .all : .detailOnly
            } else {
                fleet.compactColumn = .sidebar
            }
        case .escape: terminal.key(1)
        case .enter: terminal.key(2)
        case .tab: terminal.key(3)
        case .controlC: terminal.key(0, text: "c", extra: 4)
        case .controlD: terminal.key(0, text: "d", extra: 4)
        case .controlL: terminal.key(0, text: "l", extra: 4)
        case .custom(let id):
            if let shortcut = Preferences.shared.shortcuts.first(where: { $0.id == id }) { terminal.run(shortcut) }
        }
    }
}

struct GestureBinding: Codable, Equatable, Identifiable {
    let id: UUID
    var action: StrokeAction
    var points: [CGPoint]

    init(id: UUID = UUID(), action: StrokeAction, points: [CGPoint]) {
        self.id = id
        self.action = action
        self.points = points
    }

    static let defaults: [GestureBinding] = {
        func sample(_ action: StrokeAction, _ points: [(CGFloat, CGFloat)]) -> GestureBinding {
            GestureBinding(
                action: action, points: StrokeMatcher.normalize(points.map { CGPoint(x: $0.0, y: $0.1) }) ?? [])
        }
        let arc = (0...28).map { i in
            let a = Double.pi * (0.25 + 1.5 * Double(i) / 28)
            return (CGFloat(50 + 50 * cos(a)), CGFloat(50 - 50 * sin(a)))
        }
        return [
            sample(.next, [(20, 0), (86, 50), (20, 100)]),
            sample(.previous, [(86, 0), (20, 50), (86, 100)]),
            sample(.controlC, arc),
            sample(.escape, [(100, 50), (0, 50)]),
            sample(.tab, [(0, 50), (100, 50)]),
            sample(.enter, [(94, 0), (94, 74), (2, 74)]),
            sample(.overview, [(12, 98), (12, 4), (94, 4), (94, 98), (12, 98)]),
            sample(.compose, [(4, 86), (96, 5)]),
        ]
    }()
}

/// Compare equal arc-length samples with one scale for both axes.
/// Direction, aspect and orientation are meaningful here. A near tie
/// between different actions is always rejected.
enum StrokeMatcher {
    static let samples = 40
    struct Result: Equatable {
        let binding: GestureBinding
        let score: Double
    }

    static func normalize(_ raw: [CGPoint]) -> [CGPoint]? {
        guard let start = raw.first, raw.count <= 4096,
            raw.allSatisfy({ $0.x.isFinite && $0.y.isFinite })
        else { return nil }
        var length: [CGFloat] = [0]
        var low = start
        var high = start
        var total: CGFloat = 0
        for (a, b) in zip(raw, raw.dropFirst()) {
            low.x = min(low.x, b.x)
            low.y = min(low.y, b.y)
            high.x = max(high.x, b.x)
            high.y = max(high.y, b.y)
            total += hypot(b.x - a.x, b.y - a.y)
            length.append(total)
        }
        let scale = max(high.x - low.x, high.y - low.y)
        guard scale >= 32, total <= 7 * scale, total.isFinite else { return nil }
        let center = CGPoint(x: (low.x + high.x) / 2, y: (low.y + high.y) / 2)
        var result = [CGPoint]()
        var edge = 1
        for index in 0..<samples {
            let distance = total * CGFloat(index) / CGFloat(samples - 1)
            while edge < raw.count - 1 && length[edge] < distance { edge += 1 }
            let from = raw[edge - 1]
            let to = raw[edge]
            let fraction = (distance - length[edge - 1]) / max(0.0001, length[edge] - length[edge - 1])
            let x = from.x + (to.x - from.x) * fraction
            let y = from.y + (to.y - from.y) * fraction
            result.append(CGPoint(x: (x - center.x) / scale, y: (y - center.y) / scale))
        }
        return result
    }

    static func match(_ raw: [CGPoint], against bindings: [GestureBinding]) -> Result? {
        guard let stroke = normalize(raw) else { return nil }
        var scores = [Result]()
        for binding in bindings where binding.points.count == samples {
            var sum = 0.0
            for (a, b) in zip(stroke, binding.points) {
                let dx = a.x - b.x
                let dy = a.y - b.y
                sum += dx * dx + dy * dy
            }
            let distance = sqrt(sum / Double(samples))
            if distance.isFinite { scores.append(Result(binding: binding, score: max(0, 1 - distance))) }
        }
        scores.sort { $0.score > $1.score }
        guard let first = scores.first, first.score >= 0.815 else { return nil }
        let other = scores.first { $0.binding.action != first.binding.action }
        if let other, first.score - other.score < 0.065 { return nil }
        return first
    }
}
