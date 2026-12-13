import MoonshipBridge
import SwiftUI

struct DividerPosition: Equatable {
    let side: Side
    let position: UInt32

    func offset(_ amount: Int) -> UInt32 {
        UInt32(min(950_000, max(50_000, Int(position) + amount)))
    }
}

extension Pane {
    /// Match the desktop's innermost divider in this direction. The offset
    /// is absolute in that row or column, including siblings before it.
    func divider(for id: TerminalID, toward side: Side) -> DividerPosition? {
        guard case .split(let horizontal, let parts, let weights) = self,
            parts.count == weights.count, let current = parts.firstIndex(where: { $0.ids.contains(id) })
        else { return nil }
        if let closer = parts[current].divider(for: id, toward: side) { return closer }
        guard horizontal == (side == .right || side == .left) else { return nil }
        let end = current + (side == .right || side == .down ? 1 : 0)
        guard end > 0, end < parts.count else { return nil }
        let total = weights.reduce(0.0) { $0 + Double($1) }
        guard total > 0 else { return nil }
        let before = weights.prefix(end).reduce(0.0) { $0 + Double($1) }
        return DividerPosition(side: side, position: UInt32((before / total * 1_000_000).rounded()))
    }
}

extension Side {
    var opposite: Self {
        switch self {
        case .left: .right
        case .right: .left
        case .up: .down
        case .down: .up
        }
    }
    var keyInput: String {
        switch self {
        case .left: UIKeyCommand.inputLeftArrow
        case .right: UIKeyCommand.inputRightArrow
        case .up: UIKeyCommand.inputUpArrow
        case .down: UIKeyCommand.inputDownArrow
        }
    }
    var resizeTitle: String {
        switch self {
        case .left: String(localized: "Move divider left")
        case .right: String(localized: "Move divider right")
        case .up: String(localized: "Move divider up")
        case .down: String(localized: "Move divider down")
        }
    }
}

extension Computer {
    func adjustDivider(_ side: Side) {
        guard !fixedDivision, let selected else { return }
        let amount = side == .right || side == .down ? 1 : -1
        if let dock = browser.visibleDock, dock.horizontal == (side == .right || side == .left) {
            let delta = Double(amount) * (dock.leading ? 0.05 : -0.05)
            browser.share = min(0.8, max(0.2, browser.share + delta))
        } else if let node = group,
            let position = node.divider(for: selected, toward: side)
                ?? node.divider(for: selected, toward: side.opposite)
        {
            perform(.divide(selected, position.side, position.offset(50_000 * amount)))
        }
    }

    func balance() {
        guard !fixedDivision, let selected else { return }
        if browser.visibleDock != nil { browser.share = 0.5 }
        if let node = group, node.ids.count > 1 { perform(.balance(selected)) }
    }
}
