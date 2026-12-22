import MoonshipLink
import SwiftUI
import UIKit

extension UIScrollView {
    /// Only the visible part of the picture accepts touches. Recompute on
    /// demand after a zoom or rotation, including a negative content offset.
    func previewAccessibilityFrame(of picture: UIView) -> CGRect? {
        let visible = bounds.intersection(picture.convert(picture.bounds, to: self))
        guard !visible.isEmpty else { return nil }
        return UIAccessibility.convertToScreenCoordinates(visible, in: self)
    }
}

/// Retain the point being inspected when the keyboard, toolbars or the
/// available window size change. An explicit Fit command clears it.
struct LiveFocus: Equatable {
    let point: CGPoint
    let zoom: CGFloat

    init(view: CGSize, content: CGSize, offset: CGPoint, zoom: CGFloat) {
        guard view.width > 0, view.height > 0, content.width > 0, content.height > 0, zoom > 1 else {
            self.zoom = 1
            point = CGPoint(x: 0.5, y: 0.5)
            return
        }
        self.zoom = zoom
        point = CGPoint(
            x: min(1, max(0, (offset.x + view.width / 2) / content.width)),
            y: min(1, max(0, (offset.y + view.height / 2) / content.height)))
    }

    func offset(view: CGSize, content: CGSize) -> CGPoint {
        func origin(_ position: CGFloat, _ length: CGFloat, _ viewport: CGFloat) -> CGFloat {
            if length <= viewport { return (length - viewport) / 2 }
            return min(length - viewport, max(0, position * length - viewport / 2))
        }
        return CGPoint(
            x: origin(point.x, content.width, view.width),
            y: origin(point.y, content.height, view.height))
    }
}

extension VideoHeader {
    /// Whether this is a picture of a window of that size, or another picture
    /// of the same: both are scaled, and their sides rounded. The Mac takes no
    /// gesture on a picture whose window has another shape by now.
    func hasShape(width other: Int, height: Int) -> Bool {
        abs(Double(width) * Double(height) / (Double(self.height) * Double(other)) - 1) < 0.02
    }
}

/// A deliberate fill can crop an edge without stretching the video.
/// A fresh id lets Fit reset a manual pinch even if it was the last command.
struct LiveFraming: Equatable {
    let id = UUID()
    var fill = false

    func scale(view: CGSize, fitted: CGSize, limit: CGFloat) -> CGFloat {
        guard fill, fitted.width > 0, fitted.height > 0 else { return 1 }
        return max(1, min(limit, max(view.width / fitted.width, view.height / fitted.height)))
    }
}

/// Zoom and pan are local. Only deliberate gestures inside the rendered
/// image are mapped to normalized coordinates on the chosen surface.
struct LiveCanvas: UIViewRepresentable {
    let renderer: LiveRenderer
    let header: VideoHeader
    let controlling: Bool
    let drag: Bool
    let fit: LiveFraming
    let pointer: LivePointer?
    let send: (ControlPacket) -> Void
    let tapped: () -> Void

    func makeUIView(context: Context) -> Viewport { Viewport() }
    func updateUIView(_ view: Viewport, context: Context) { view.configure(self) }

    final class Viewport: UIScrollView, UIScrollViewDelegate {
        private let surface = UIView()
        private let marker = CALayer()
        private var model: LiveCanvas?
        private var original = CGSize.zero
        /// What was looked at, for the same picture as it starts anew.
        private var kept: LiveFocus?
        private var fill = false
        private var origin: CGPoint?
        private var panPoint: CGPoint?
        private lazy var movement = UIPanGestureRecognizer(target: self, action: #selector(moved))

        init() {
            super.init(frame: .zero)
            delegate = self
            minimumZoomScale = 1
            maximumZoomScale = 6
            bouncesZoom = true
            showsHorizontalScrollIndicator = false
            showsVerticalScrollIndicator = false
            contentInsetAdjustmentBehavior = .never
            surface.clipsToBounds = true
            addSubview(surface)
            marker.zPosition = 5
            marker.isHidden = true
            surface.layer.addSublayer(marker)
            let tap = UITapGestureRecognizer(target: self, action: #selector(click))
            let secondary = UILongPressGestureRecognizer(target: self, action: #selector(hold))
            secondary.minimumPressDuration = 0.38
            surface.addGestureRecognizer(tap)
            surface.addGestureRecognizer(secondary)
            movement.maximumNumberOfTouches = 1
            surface.addGestureRecognizer(movement)
            isAccessibilityElement = true
            accessibilityIdentifier = "live-canvas"
            accessibilityLabel = String(localized: "Shared screen")
            accessibilityTraits = .image
        }
        required init?(coder: NSCoder) { fatalError() }

        override var accessibilityFrame: CGRect {
            get { previewAccessibilityFrame(of: surface) ?? super.accessibilityFrame }
            set { super.accessibilityFrame = newValue }
        }

        func configure(_ value: LiveCanvas) {
            let replace = model?.renderer !== value.renderer
            if replace {
                model?.renderer.layer.removeFromSuperlayer()
                surface.layer.addSublayer(value.renderer.layer)
            }
            if model?.fit != value.fit {
                original = .zero
                kept = nil
                fill = value.fit.fill
            } else if replace || model?.header.id != value.header.id {
                // After a break, or for another quality: the eye stays where
                // it was. Of another shape it is another picture.
                let next = value.header
                if original != .zero, model?.header.hasShape(width: next.width, height: next.height) == true {
                    kept = focus
                }
                original = .zero
            }
            if model?.controlling != value.controlling {
                movement.isEnabled = value.controlling
                panGestureRecognizer.minimumNumberOfTouches = value.controlling ? 2 : 1
                origin = nil
                panPoint = nil
            }
            if model?.pointer !== value.pointer, model?.pointer?.viewport === self { model?.pointer?.viewport = nil }
            let attach = model?.pointer !== value.pointer || model?.header.id != value.header.id
            model = value
            marker.isHidden = value.pointer == nil
            if attach { value.pointer?.connect(self, id: value.header.id) }
            setNeedsLayout()
        }

        func mark(_ point: CGPoint, dragging: Bool, follow: Bool = true) {
            guard model?.pointer != nil, !surface.bounds.isEmpty else { return }
            let origin = CGPoint(x: point.x * surface.bounds.width, y: point.y * surface.bounds.height)
            let diameter: CGFloat = (dragging ? 29 : 21) / max(zoomScale, 1)
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            marker.bounds = CGRect(x: 0, y: 0, width: diameter, height: diameter)
            marker.cornerRadius = diameter / 2
            marker.position = origin
            marker.borderWidth = 2 / max(zoomScale, 1)
            marker.borderColor = UIColor.white.cgColor
            marker.backgroundColor =
                (dragging ? UIColor.systemOrange : UIColor.systemIndigo)
                .withAlphaComponent(0.45).cgColor
            marker.shadowColor = UIColor.black.cgColor
            marker.shadowOpacity = 0.9
            marker.shadowRadius = 1.8
            marker.shadowOffset = .zero
            CATransaction.commit()
            if follow && zoomScale > 1 && !isZooming && !isDragging {
                let focus = CGRect(
                    x: origin.x - diameter, y: origin.y - diameter,
                    width: diameter * 2, height: diameter * 2)
                scrollRectToVisible(surface.convert(focus, to: self), animated: false)
            }
        }

        func magnify(_ change: CGFloat, around point: CGPoint) {
            guard change.isFinite, change > -1, !surface.bounds.isEmpty else { return }
            fill = false
            let scale = min(maximumZoomScale, max(1, zoomScale * (1 + change)))
            let center = CGPoint(x: point.x * surface.bounds.width, y: point.y * surface.bounds.height)
            let size = CGSize(width: bounds.width / scale, height: bounds.height / scale)
            zoom(
                to: CGRect(
                    x: center.x - size.width / 2, y: center.y - size.height / 2,
                    width: size.width, height: size.height), animated: false)
        }

        private func refreshMarker() {
            guard let pointer = model?.pointer else { return }
            mark(pointer.motion.point, dragging: pointer.motion.anchor != nil, follow: false)
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            guard let model, bounds.width > 0, bounds.height > 0, bounds.size != original else { return }
            let focus = kept ?? focus
            kept = nil
            original = bounds.size
            setZoomScale(1, animated: false)
            let x = CGFloat(model.header.width)
            let y = CGFloat(model.header.height)
            let scale = min(bounds.width / x, bounds.height / y)
            let size = CGSize(width: x * scale, height: y * scale)
            surface.frame = CGRect(origin: .zero, size: size)
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            model.renderer.resize(surface.bounds)
            CATransaction.commit()
            contentSize = size
            let zoom = fill ? model.fit.scale(view: bounds.size, fitted: size, limit: maximumZoomScale) : focus.zoom
            if zoom > 1 { setZoomScale(zoom, animated: false) }
            centerImage()
            contentOffset = focus.offset(view: bounds.size, content: surface.frame.size)
            refreshMarker()
        }
        private var focus: LiveFocus {
            LiveFocus(
                view: original, content: surface.frame.size, offset: contentOffset,
                zoom: min(maximumZoomScale, zoomScale))
        }
        func viewForZooming(in scrollView: UIScrollView) -> UIView? { surface }
        func scrollViewWillBeginZooming(_ scrollView: UIScrollView, with view: UIView?) {
            if pinchGestureRecognizer?.state == .began || pinchGestureRecognizer?.state == .changed {
                fill = false
            }
        }

        func scrollViewDidZoom(_ scrollView: UIScrollView) {
            centerImage()
            refreshMarker()
        }
        private func centerImage() {
            let x = max(0, (bounds.width - surface.frame.width) * 0.5)
            let y = max(0, (bounds.height - surface.frame.height) * 0.5)
            contentInset = UIEdgeInsets(top: y, left: x, bottom: y, right: x)
        }

        private func point(_ recognizer: UIGestureRecognizer) -> CGPoint? {
            let p = recognizer.location(in: surface)
            guard surface.bounds.contains(p), surface.bounds.width > 0, surface.bounds.height > 0 else { return nil }
            return .init(x: p.x / surface.bounds.width, y: p.y / surface.bounds.height)
        }
        @objc private func click(_ recognizer: UITapGestureRecognizer) {
            guard let model, let p = point(recognizer) else { return }
            guard model.controlling else {
                model.tapped()
                return
            }
            model.pointer?.place(p)
            model.send(ControlPacket(.click, x: p.x, y: p.y))
        }
        @objc private func hold(_ recognizer: UILongPressGestureRecognizer) {
            guard recognizer.state == .began, let model, model.controlling, let p = point(recognizer) else { return }
            model.pointer?.place(p)
            model.send(ControlPacket(.alternateClick, x: p.x, y: p.y))
        }
        @objc private func moved(_ recognizer: UIPanGestureRecognizer) {
            guard let model, model.controlling else { return }
            switch recognizer.state {
            case .began:
                origin = point(recognizer)
                panPoint = origin
            case .changed, .ended:
                defer {
                    if recognizer.state == .ended {
                        origin = nil
                        panPoint = nil
                    }
                }
                guard let first = origin, let previous = panPoint, let p = point(recognizer) else { return }
                if model.drag {
                    if recognizer.state == .ended {
                        model.send(ControlPacket(.drag, x: first.x, y: first.y, dx: p.x, dy: p.y))
                    }
                } else {
                    let dx = max(-1200, min(1200, (p.x - previous.x) * CGFloat(model.header.width)))
                    let dy = max(-1200, min(1200, (p.y - previous.y) * CGFloat(model.header.height)))
                    if abs(dx) >= 0.6 || abs(dy) >= 0.6 {
                        model.send(ControlPacket(.scroll, x: first.x, y: first.y, dx: dx, dy: dy))
                        panPoint = p
                    }
                }
            default:
                origin = nil
                panPoint = nil
            }
        }
    }
}
