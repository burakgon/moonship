import SwiftUI

/// The flexible display can be divided in either orientation. Use the
/// division relative to this view: a sidebar or a toolbar need not be
/// symmetric. Never write this temporary arrangement back to the host.
struct DisplayDivision: Equatable {
    let horizontal: Bool
    let firstEnd: CGFloat
    let secondStart: CGFloat
    let total: CGFloat

    init?(frame: CGRect, margins: EdgeInsets = EdgeInsets(), in size: CGSize, minimum: CGSize) {
        guard size.width > 0, size.height > 0, !frame.isNull, !frame.isInfinite,
            frame.width != frame.height
        else { return nil }
        horizontal = frame.height > frame.width
        let before = horizontal ? frame.minX - max(4, margins.leading) : frame.minY - max(4, margins.top)
        let after = horizontal ? frame.maxX + max(4, margins.trailing) : frame.maxY + max(4, margins.bottom)
        let threshold = horizontal ? minimum.width : minimum.height
        let across =
            horizontal
            ? min(size.height, frame.maxY) - max(0, frame.minY) : min(size.width, frame.maxX) - max(0, frame.minX)
        total = horizontal ? size.width : size.height
        guard across > 0, before >= threshold, after <= total - threshold, before < after else { return nil }
        firstEnd = before
        secondStart = after
    }

    static func active(in geometry: GeometryProxy, minimum: CGSize) -> DisplayDivision? {
        for region in geometry.reservedRegions(kind: .division) where region.isActive {
            if let hit = DisplayDivision(
                frame: region.frame, margins: region.margins, in: geometry.size, minimum: minimum)
            {
                return hit
            }
        }
        return nil
    }

    func length(first: Bool) -> CGFloat { first ? firstEnd : total - secondStart }
    func start(first: Bool) -> CGFloat { first ? 0 : secondStart }
    func dock(leading: Bool) -> Browser.Dock {
        horizontal ? (leading ? .left : .right) : (leading ? .top : .bottom)
    }
}
