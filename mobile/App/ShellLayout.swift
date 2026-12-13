import Foundation
import MoonshipBridge

/// A host running just an SSH server has no Moonship Core. Keep view
/// metadata locally. Only named sessions can be resumed automatically.
struct ShellLayout: Codable, Equatable {
    struct Target: Codable, Equatable {
        var program: Multiplexer?
        var session: String
        var label = ""
        var title: String { !label.isEmpty ? label : program == nil ? "SSH" : session }
    }
    var targets = [TerminalID: Target]()
    var rows = [Pane]()
    var pins = Set<TerminalID>()
    var next: TerminalID = 1

    var resumable: Self? {
        var result = self
        for (id, target) in targets where target.program == nil { result.remove(id) }
        return result.targets.isEmpty ? nil : result
    }

    var sidebar: Sidebar {
        var result = Sidebar()
        result.rows = rows
        result.pins = pins
        return result
    }

    func duplicate(_ target: Target) -> TerminalID? {
        guard target.program != nil else { return nil }
        return targets.first { $0.value.program == target.program && $0.value.session == target.session }?.key
    }

    mutating func add(_ target: Target, beside other: TerminalID? = nil, side: Side? = nil) -> TerminalID {
        let id = next
        next &+= 1
        targets[id] = target
        rows.append(.terminal(id))
        if let other, let side { join(id, other, side) }
        return id
    }

    mutating func remove(_ id: TerminalID) {
        targets[id] = nil
        pins.remove(id)
        rows = rows.compactMap { $0.removing(id) }
    }

    mutating func join(_ id: TerminalID, _ other: TerminalID, _ side: Side) {
        guard id != other, targets[id] != nil, targets[other] != nil else { return }
        rows = rows.compactMap { $0.removing(id)?.inserting(id, at: other, side: side) }
    }

    mutating func edit(_ request: Request) {
        switch request {
        case .join(let id, let other, let side): join(id, other, side)
        case .tab(let id, let at):
            guard let index = row(of: id) else { return }
            guard let rest = rows[index].removing(id) else {
                if at > 0 { edit(.move(id, at)) }
                return
            }
            rows[index] = rest
            let position = at == 0 ? index + 1 : min(Int(at) - 1, rows.count)
            rows.insert(.terminal(id), at: position)
        case .move(let id, let at):
            guard let index = row(of: id), at > 0 else { return }
            let item = rows.remove(at: index)
            rows.insert(item, at: min(Int(at) - 1, rows.count))
        case .divide(let id, let side, let share):
            if let i = row(of: id), let changed = rows[i].divided(id, side, UInt64(share)) { rows[i] = changed }
        case .balance(let id): if let i = row(of: id) { rows[i] = rows[i].balanced() }
        case .pin(let id, let pin):
            guard targets[id] != nil else { return }
            if pin { pins.insert(id) } else { pins.remove(id) }
            rows.sort { a, b in !pins.isDisjoint(with: a.ids) && pins.isDisjoint(with: b.ids) }
        case .rename(let id, let text): targets[id]?.label = text
        case .close(let id, _): remove(id)
        default: break
        }
    }

    private func row(of id: TerminalID) -> Int? { rows.firstIndex { $0.ids.contains(id) } }
}

extension Pane {
    fileprivate func removing(_ id: TerminalID) -> Pane? {
        switch self {
        case .terminal(let current): return current == id ? nil : self
        case .split(let horizontal, let parts, let weights):
            let children = parts.compactMap { $0.removing(id) }
            if children.count < 2 { return children.first }
            return .split(horizontal: horizontal, children: children, weights: weights)
        }
    }
    fileprivate func inserting(_ id: TerminalID, at target: TerminalID, side: Side) -> Pane {
        switch self {
        case .terminal(let current):
            guard current == target else { return self }
            let parts: [Pane] = side == .left || side == .up ? [.terminal(id), self] : [self, .terminal(id)]
            return .split(horizontal: side == .left || side == .right, children: parts, weights: [1, 1])
        case .split(let horizontal, let parts, let weights):
            return .split(
                horizontal: horizontal, children: parts.map { $0.inserting(id, at: target, side: side) },
                weights: weights)
        }
    }
    fileprivate func divided(_ id: TerminalID, _ side: Side, _ share: UInt64) -> Pane? {
        guard case .split(let horizontal, var parts, let weights) = self, parts.count == 2,
            let i = parts.firstIndex(where: { $0.ids.contains(id) })
        else { return nil }
        if let nested = parts[i].divided(id, side, share) {
            parts[i] = nested
            return .split(horizontal: horizontal, children: parts, weights: weights)
        }
        guard horizontal == (side == .right || side == .left),
            i == (side == .right || side == .down ? 0 : 1)
        else { return nil }
        let first = max(50000, min(950000, share))
        return .split(horizontal: horizontal, children: parts, weights: [first, 1_000_000 - first])
    }
    fileprivate func balanced() -> Pane {
        guard case .split(let horizontal, let parts, _) = self else { return self }
        return .split(horizontal: horizontal, children: parts.map { $0.balanced() }, weights: [1, 1])
    }
}
