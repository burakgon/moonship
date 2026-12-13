import MoonshipBridge
import SwiftUI

/// Anchor to a corner, not to screen coordinates. The window can be
/// narrower than one side of the hinge, particularly with the sidebar open.
struct FloatingPosition: Equatable {
    var left = false
    var top = true
    func moved(to location: CGPoint, in size: CGSize, division: DisplayDivision?) -> Self {
        var middle = CGPoint(x: size.width / 2, y: size.height / 2)
        if let division {
            let mid = (division.firstEnd + division.secondStart) / 2
            if division.horizontal { middle.x = mid } else { middle.y = mid }
        }
        return Self(left: location.x < middle.x, top: location.y < middle.y)
    }
}

struct FloatingFrame {
    let frame: CGRect
    let compact: Bool
    init(position: FloatingPosition, minimized: Bool, size: CGSize, division: DisplayDivision?) {
        var area = CGRect(origin: .zero, size: size)
        if let division {
            let first = division.horizontal ? position.left : position.top
            let offset = division.start(first: first)
            let side = division.length(first: first)
            if division.horizontal {
                area.origin.x = offset
                area.size.width = side
            } else {
                area.origin.y = offset
                area.size.height = side
            }
        }
        let margin = min(12, area.width * 0.04, area.height * 0.04)
        area = area.insetBy(dx: margin, dy: margin)
        compact = area.width < 221 || area.height < 201
        let small = minimized || compact
        let width = min(area.width, small ? 200 : max(245, min(388, area.width * 0.68)))
        let height = min(area.height, small ? 46 : max(150, min(width * 0.64, area.height * 0.56)))
        frame = CGRect(
            x: position.left ? area.minX : area.maxX - width,
            y: position.top ? area.minY : area.maxY - height, width: width, height: height)
    }
}

extension Computer {
    /// Identity is scoped to this window and this live Keeper. A terminal
    /// with a reused number must never inherit a previous floating preview.
    var floatingPreview: Terminal? {
        guard !fullScreen, let item = floating, terminals[item.id] === item, let group,
            !group.ids.contains(item.id)
        else { return nil }
        return item
    }
    func floatTerminal(_ candidate: Terminal) {
        guard candidate.host === self, terminals[candidate.id] === candidate,
            selected != candidate.id, selectedTerminal != nil, canInteract
        else { return }
        if group?.ids.contains(candidate.id) == true { zoomed = true }
        floating = candidate
        minimized = false
        reconcile()
    }
    func stopFloating() {
        floating = nil
        minimized = false
        previewTooSmall = false
        reconcile()
    }
    func exchangeFloating(_ candidate: Terminal) {
        guard candidate === floatingPreview, let previous = selectedTerminal, canInteract else { return }
        floating = previous
        select(candidate.id)
    }
}
