import SwiftUI

/// On a cover screen the system reserves a full strip for its bar. In
/// full screen that bar goes away but a camera can remain in the corner.
/// Choose the largest usable rectangle that leaves the camera clear.
/// For a fixed-aspect remote surface, prefer the larger rendered image.
struct PresentationFrame {
    let bounds: CGRect

    init(size: CGSize, avoiding holes: [CGRect], source: CGSize? = nil) {
        var frame = CGRect(origin: .zero, size: size)
        func score(_ rect: CGRect) -> CGFloat {
            guard let source, source.width > 0, source.height > 0 else { return rect.width * rect.height }
            return min(rect.width / source.width, rect.height / source.height)
        }
        for hole in holes {
            let cut = frame.intersection(hole)
            guard !cut.isEmpty && !frame.isEmpty else { continue }
            let candidates = [
                CGRect(x: frame.minX, y: frame.minY, width: cut.minX - frame.minX, height: frame.height),
                CGRect(x: cut.maxX, y: frame.minY, width: frame.maxX - cut.maxX, height: frame.height),
                CGRect(x: frame.minX, y: frame.minY, width: frame.width, height: cut.minY - frame.minY),
                CGRect(x: frame.minX, y: cut.maxY, width: frame.width, height: frame.maxY - cut.maxY),
            ]
            if let next = candidates.max(by: { score($0) < score($1) }), !next.isEmpty {
                frame = next
            }
        }
        bounds = frame
    }
}

private struct FullScreenSurface: ViewModifier {
    let expanded: Bool
    let source: CGSize?

    func body(content: Content) -> some View {
        GeometryReader { proxy in
            let holes =
                expanded
                ? proxy.reservedRegions(kind: .occlusion).filter(\.isActive)
                    .map { $0.frame.insetBy(dx: -5, dy: -5) } : []
            let usable = PresentationFrame(size: proxy.size, avoiding: holes, source: source).bounds
            content.frame(width: usable.width, height: usable.height)
                .position(x: usable.midX, y: usable.midY)
        }.ignoresSafeArea(.container, edges: expanded ? [.horizontal, .bottom] : [])
    }
}

extension View {
    func fullScreenSurface(_ expanded: Bool, source: CGSize? = nil) -> some View {
        modifier(FullScreenSurface(expanded: expanded, source: source))
    }
}

/// Avoid starting a drag in the system's top-edge swipe zone, even
/// with the status bar hidden. Keep the resting position off the hinge.
struct ControlTravel {
    let area: CGRect
    let division: DisplayDivision?
    let measured: CGSize

    /// What the controls keep from the view's edges while they rest.
    static let room = EdgeInsets(top: 108, leading: 10, bottom: 10, trailing: 10)

    init(view: CGSize, measured: CGSize, division: DisplayDivision?, room: EdgeInsets = Self.room) {
        self.measured = measured
        self.division = division
        let x = max(0, view.width - measured.width)
        let y = max(0, view.height - measured.height)
        let top = min(room.top, y * 0.4)
        area = CGRect(
            x: min(room.leading, x / 2), y: top, width: max(0, x - room.leading - room.trailing),
            height: max(0, y - top - room.bottom))
    }

    func origin(_ anchor: UnitPoint) -> CGPoint {
        let x = area.minX + area.width * anchor.x
        var y = area.minY + area.height * anchor.y
        if let division, !division.horizontal, y < division.secondStart && y + measured.height > division.firstEnd {
            y =
                y + measured.height / 2 < (division.firstEnd + division.secondStart) / 2
                ? division.firstEnd - measured.height : division.secondStart
        }
        return CGPoint(x: x, y: y)
    }

    func snap(_ point: CGPoint) -> UnitPoint {
        .init(x: point.x > area.midX ? 1 : 0, y: min(1, max(0, (point.y - area.minY) / max(1, area.height))))
    }
}

/// Full screen controls have to stay reachable without permanently
/// covering a web link or a button on the remote surface.
struct FloatingControls<Content: View>: View {
    private let room: EdgeInsets
    private let content: Content
    @State private var anchor: UnitPoint
    @State private var measured = CGSize(width: 44, height: 44)
    @GestureState private var translation = CGSize.zero
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    /// `start` is where they rest until they are dragged elsewhere.
    init(
        start: UnitPoint = UnitPoint(x: 1, y: 0.12), room: EdgeInsets = ControlTravel.room,
        @ViewBuilder content: () -> Content
    ) {
        self.room = room
        self.content = content()
        _anchor = State(initialValue: start)
    }

    var body: some View {
        GeometryReader { proxy in
            let split = DisplayDivision.active(
                in: proxy, minimum: CGSize(width: measured.width + 22, height: measured.height + 60))
            let travel = ControlTravel(view: proxy.size, measured: measured, division: split, room: room)
            let origin = travel.origin(anchor)
            let area = travel.area
            content
                .fixedSize()
                .onGeometryChange(for: CGSize.self) {
                    $0.size
                } action: {
                    measured = $0
                }
                .contentShape(.rect)
                .highPriorityGesture(
                    DragGesture(minimumDistance: 6, coordinateSpace: .global)
                        .updating($translation) { value, offset, _ in offset = value.translation }
                        .onEnded { value in
                            move(
                                to: travel.snap(
                                    .init(x: origin.x + value.translation.width, y: origin.y + value.translation.height)
                                ))
                        }
                )
                .accessibilityAction(named: "Move controls") {
                    switch (anchor.x > 0.5, anchor.y > 0.5) {
                    case (true, false): move(to: .bottomTrailing)
                    case (true, true): move(to: .bottomLeading)
                    case (false, true): move(to: .topLeading)
                    case (false, false): move(to: .topTrailing)
                    }
                }
                .offset(
                    x: min(area.maxX, max(area.minX, origin.x + translation.width)),
                    y: min(area.maxY, max(area.minY, origin.y + translation.height)))
        }
    }

    private func move(to point: UnitPoint) {
        withAnimation(reduceMotion ? nil : .snappy(duration: 0.2)) { anchor = point }
    }
}

struct RestoreControls: View {
    let action: () -> Void
    var body: some View {
        Button("Show controls", systemImage: "arrow.down.right.and.arrow.up.left", action: action)
            .labelStyle(.iconOnly).foregroundStyle(.white).buttonStyle(IconAction())
            .background(.black.opacity(0.72), in: .circle)
    }
}
