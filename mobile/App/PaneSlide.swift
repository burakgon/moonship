import MoonshipBridge
import SwiftUI

/// One locked axis per drag. Never turn a scroll into a navigation
/// gesture halfway through, even if the terminal reaches its last line.
struct PaneSlide {
    let tree: Pane
    let from, to: TerminalID
    let side: Side
    let frame: CGRect

    static func direction(translation: CGPoint, start: CGPoint, size: CGSize, scrollable: Bool, atLiveBottom: Bool)
        -> Side?
    {
        let x = translation.x
        let y = translation.y
        guard x.isFinite, y.isFinite, size.width > 0, size.height > 0 else { return nil }
        if abs(x) > abs(y) * 1.16 {
            // Leave the system back edge to NavigationStack.
            if x > 0 && start.x < 20 { return nil }
            return x > 0 ? .left : .right
        }
        guard abs(y) > abs(x) * 1.16 else { return nil }
        let edge = min(44, size.width * 0.12)
        let side = start.x <= edge || start.x >= size.width - edge
        guard side || !scrollable || (y < 0 && atLiveBottom) else { return nil }
        return y > 0 ? .up : .down
    }

    var horizontal: Bool { side == .left || side == .right }
    var sign: CGFloat { side == .left || side == .up ? 1 : -1 }
    var extent: CGFloat { max(1, (horizontal ? frame.width : frame.height) + 10) }
    func projected(_ vector: CGPoint) -> CGFloat {
        sign * (horizontal ? vector.x : vector.y) / extent
    }
    func displaced(_ rect: CGRect, entering: Bool) -> CGRect {
        let d = sign * extent * (entering ? -1 : 1)
        return rect.offsetBy(dx: horizontal ? d : 0, dy: horizontal ? 0 : d)
    }

    /// Position always tracks the full page. A flick should require
    /// the same physical motion in a wide window and on a phone.
    static func finish(progress: CGFloat, speed: CGFloat, extent: CGFloat = 460) -> Bool {
        let factor = max(1, extent / 480)
        let travel = progress * factor
        let velocity = speed * factor
        guard travel > 0.035 else { return false }
        if velocity < -0.72 && progress < 0.85 { return false }
        return travel >= 0.32 || travel + min(0.45, velocity * 0.18) >= 0.41
    }
}

struct PaneSlideMap: View {
    let slide: PaneSlide
    let zoom: TerminalZoom
    let host: Computer
    @Environment(\.theme) private var theme

    var body: some View {
        let progress = zoom.reveal.slide
        let indicator = theme.tint
        let original = host.terminals[slide.from]?.facts.displayName ?? ""
        let destination = host.terminals[slide.to]?.facts.displayName ?? ""
        HStack(spacing: 12) {
            Canvas { ctx, size in
                let boxes = TabPanes(slide.tree, size: size, diagram: true).tiles
                for box in boxes {
                    let active = box.id == slide.from ? 1 - progress : (box.id == slide.to ? progress : 0)
                    let shape = Path(roundedRect: box.frame, cornerRadius: 3.5)
                    ctx.fill(shape, with: .color(.primary.opacity(0.14)))
                    if active > 0 { ctx.fill(shape, with: .color(indicator.opacity(Double(active)))) }
                }
                if let a = boxes.first(where: { $0.id == slide.from }),
                    let b = boxes.first(where: { $0.id == slide.to })
                {
                    let rect = PinchGeometry.frame(a.frame, b.frame, PinchPose(progress: progress))
                    ctx.stroke(Path(roundedRect: rect, cornerRadius: 3.5), with: .color(indicator), lineWidth: 1.4)
                }
            }.frame(width: 64, height: 39)
            VStack(alignment: .leading, spacing: 2) {
                Text(verbatim: original).font(.caption).foregroundStyle(.secondary)
                HStack(spacing: 5) {
                    Image(systemName: slide.arrow).foregroundStyle(indicator)
                    Text(verbatim: destination)
                }.font(.subheadline.weight(.semibold))
            }
            .lineLimit(1).truncationMode(.middle)
            .frame(maxWidth: 145, alignment: .leading)
        }
        .dynamicTypeSize(...DynamicTypeSize.xxLarge)
        .padding(.horizontal, 16).padding(.vertical, 10)
        .background(.regularMaterial, in: .rect(cornerRadius: 23))
        .overlay(RoundedRectangle(cornerRadius: 23).strokeBorder(.primary.opacity(0.15)))
        .shadow(color: .black.opacity(0.22), radius: 10, y: 5)
        .padding(.horizontal, 10).padding(.bottom, 12)
        .opacity(min(1, Double(progress) * 22))
        .allowsHitTesting(false).accessibilityHidden(true)
    }
}

extension PaneSlide {
    var arrow: String {
        switch side {
        case .left: "arrow.left"
        case .right: "arrow.right"
        case .up: "arrow.up"
        case .down: "arrow.down"
        }
    }
}
