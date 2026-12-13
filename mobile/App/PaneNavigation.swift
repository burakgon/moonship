import MoonshipBridge
import SwiftUI

/// Prefer the frames SwiftUI actually put on either side of the hinge.
/// On a closed phone, or before the first layout, use the split weights
/// so that keyboard navigation still works when only one pane is visible.
struct PaneNavigation {
    private var cells = [(TerminalID, CGRect)]()

    init(_ node: Pane, visible: [TerminalID: CGRect] = [:]) {
        let ids = node.ids
        let measured = ids.compactMap { id in visible[id].map { (id, $0) } }
        if ids.count == measured.count, measured.allSatisfy({ !$0.1.isEmpty }),
            measured.allSatisfy({ a in !measured.contains(where: { b in a.0 != b.0 && a.1.intersects(b.1) }) })
        {
            cells = measured
        } else {
            place(node, in: CGRect(x: 0, y: 0, width: 10_000, height: 10_000))
        }
    }

    private mutating func place(_ node: Pane, in rect: CGRect) {
        switch node {
        case .terminal(let id): cells.append((id, rect))
        case .split(let horizontal, let parts, let weights):
            guard parts.count == weights.count else { return }
            let total = weights.reduce(CGFloat.zero) { $0 + CGFloat($1) }
            guard total > 0 else { return }
            var offset: CGFloat = 0
            for (part, weight) in zip(parts, weights) {
                let fraction = CGFloat(weight) / total
                if horizontal {
                    place(
                        part,
                        in: CGRect(
                            x: rect.minX + offset * rect.width, y: rect.minY, width: fraction * rect.width,
                            height: rect.height))
                } else {
                    place(
                        part,
                        in: CGRect(
                            x: rect.minX, y: rect.minY + offset * rect.height, width: rect.width,
                            height: fraction * rect.height))
                }
                offset += fraction
            }
        }
    }

    /// Stay in the requested direction and on the same row or column.
    /// Prefer a shared edge, then the largest overlap, then the closest
    /// center. Equal scores keep the desktop's stable pane order.
    func neighbor(_ id: TerminalID, toward side: Side) -> TerminalID? {
        guard let start = cells.first(where: { $0.0 == id })?.1 else { return nil }
        let horizontal = side == .right || side == .left
        var best: (id: TerminalID, score: (CGFloat, CGFloat, CGFloat))?
        for (other, frame) in cells where other != id {
            let gap: CGFloat =
                switch side {
                case .right: frame.minX - start.maxX
                case .left: start.minX - frame.maxX
                case .down: frame.minY - start.maxY
                case .up: start.minY - frame.maxY
                }
            guard gap >= -0.001 else { continue }
            let common =
                horizontal
                ? min(start.maxY, frame.maxY) - max(start.minY, frame.minY)
                : min(start.maxX, frame.maxX) - max(start.minX, frame.minX)
            guard common > 0.001 else { continue }
            let center = horizontal ? abs(start.midY - frame.midY) : abs(start.midX - frame.midX)
            let score = (max(0, gap), -common, center)
            if let best, best.score <= score { continue }
            best = (other, score)
        }
        return best?.id
    }
}

extension Side {
    var focusLabel: String {
        switch self {
        case .left: String(localized: "Focus pane on the left")
        case .right: String(localized: "Focus pane on the right")
        case .up: String(localized: "Focus pane above")
        case .down: String(localized: "Focus pane below")
        }
    }

    var moveLabel: String {
        switch self {
        case .left: String(localized: "Move pane left")
        case .right: String(localized: "Move pane right")
        case .up: String(localized: "Move pane up")
        case .down: String(localized: "Move pane down")
        }
    }
}

extension Computer {
    var navigation: PaneNavigation? {
        guard let selected, let node = layout.mobileGroup(containing: selected),
            node.ids.count > 1
        else { return nil }
        var frames = [TerminalID: CGRect]()
        for id in visible { frames[id] = terminals[id]?.paneFrame }
        return PaneNavigation(node, visible: frames)
    }

    func navigate(_ side: Side, moving: Bool) {
        guard let selected, let neighbor = navigation?.neighbor(selected, toward: side),
            terminals[neighbor] != nil
        else { return }
        if moving {
            guard canInteract else { return }
            perform(.join(selected, neighbor, side))
        } else {
            selectFromKeyboard(neighbor)
        }
    }
}
