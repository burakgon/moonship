import MoonshipBridge
import SwiftUI

/// The overlay has the image's aspect-fitted bounds. It reports only
/// completed gestures in the current coordinate space. A second finger
/// replaces a tap with a pinch, never a second tap.
struct SimulatorInput: UIViewRepresentable {
    let display: UUID
    let canZoom: Bool
    let submit: (SimulatorAction) -> Void

    func makeUIView(context: Context) -> TouchSurface { TouchSurface() }

    func updateUIView(_ view: TouchSurface, context: Context) {
        if view.display != display { view.cancel() }
        view.display = display
        view.canZoom = canZoom
        view.submit = submit
    }

    static func dismantleUIView(_ view: TouchSurface, coordinator: Void) {
        view.cancel()
        view.submit = nil
    }
}

final class TouchSurface: UIView {
    var display: UUID?
    var canZoom = false
    var submit: ((SimulatorAction) -> Void)?
    private var finger: UITouch?
    private var tracked = Set<UITouch>()
    private var geometry = CGRect.zero
    private var began: TimeInterval = 0
    private var origin = CGPoint.zero
    private var gap: CGFloat?
    private var valid = false
    private let indicator = CAShapeLayer()

    init() {
        super.init(frame: .zero)
        isMultipleTouchEnabled = true
        // Claim drags inside the image before the presentation controller
        // interprets them as sheet resizing or interactive dismissal.
        let contact = UILongPressGestureRecognizer(target: nil, action: nil)
        contact.minimumPressDuration = 0
        contact.allowableMovement = .greatestFiniteMagnitude
        contact.cancelsTouchesInView = false
        contact.delaysTouchesEnded = false
        addGestureRecognizer(contact)
        isOpaque = false
        indicator.fillColor = UIColor.systemIndigo.withAlphaComponent(0.44).cgColor
        indicator.strokeColor = UIColor.white.withAlphaComponent(0.93).cgColor
        indicator.lineWidth = 2
        indicator.isHidden = true
        layer.addSublayer(indicator)
    }
    required init?(coder: NSCoder) { nil }

    private func show(_ point: CGPoint) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        indicator.path = CGPath(
            ellipseIn: CGRect(x: point.x - 13, y: point.y - 13, width: 26, height: 26), transform: nil)
        indicator.isHidden = false
        CATransaction.commit()
    }

    private var current: CGRect { convert(bounds, to: nil).integral }

    func cancel() {
        valid = false
        finger = nil
        gap = nil
        indicator.isHidden = true
    }

    private func pinch() -> (CGPoint, CGFloat)? {
        guard tracked.count == 2, let first = tracked.first, let second = tracked.first(where: { $0 !== first }) else {
            return nil
        }
        let a = first.location(in: self)
        let b = second.location(in: self)
        return (CGPoint(x: (a.x + b.x) / 2, y: (a.y + b.y) / 2), hypot(b.x - a.x, b.y - a.y))
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        if tracked.isEmpty, let touch = touches.first {
            finger = touch
            began = touch.timestamp
            geometry = current
            origin = touch.location(in: self)
            valid = bounds.contains(origin)
        }
        tracked.formUnion(touches)
        if tracked.count > 1 {
            guard valid, canZoom, let (center, distance) = pinch(), distance > 8 else {
                cancel()
                return
            }
            gap = distance
            origin = center
        }
        if valid { show(origin) }
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        guard valid, current == geometry else {
            cancel()
            return
        }
        if let point = pinch()?.0 ?? finger?.location(in: self) { show(point) }
    }

    static func normalized(_ point: CGPoint, in size: CGSize) -> CGPoint? {
        guard size.width > 0, size.height > 0, point.x >= 0, point.y >= 0,
            point.x <= size.width, point.y <= size.height
        else { return nil }
        return .init(x: point.x / size.width, y: point.y / size.height)
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        defer {
            tracked.subtract(touches)
            cancel()
        }
        guard valid, current == geometry, let a = Self.normalized(origin, in: bounds.size) else { return }
        if let gap {
            if let (_, distance) = pinch(), abs(distance - gap) > 6 { submit?(.pinch(a, factor: distance / gap)) }
            return
        }
        guard let finger, touches.contains(finger) else { return }
        let end = finger.location(in: self)
        guard let b = Self.normalized(end, in: bounds.size) else { return }
        let tap = hypot(end.x - origin.x, end.y - origin.y) < 6
        submit?(.touch(a, tap ? a : b, seconds: finger.timestamp - began))
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        tracked.subtract(touches)
        cancel()
    }
}
