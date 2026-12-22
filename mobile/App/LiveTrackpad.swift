import MoonshipLink
import OpenScreensCore
import SwiftUI
import UIKit

/// Use OpenScreens' own touch classification, acceleration and momentum
/// for the helper's single-window stream as well as Remote desktop.
struct LiveTrackpad: UIViewRepresentable {
    let pointer: LivePointer
    let header: VideoHeader
    let send: (ControlPacket) -> Void

    func makeUIView(context: Context) -> Surface { Surface() }
    func updateUIView(_ view: Surface, context: Context) { view.configure(self) }
    static func dismantleUIView(_ view: Surface, coordinator: ()) { view.stop() }

    final class Surface: UIView {
        private var gestures = TrackpadGestureModel()
        private var model: LiveTrackpad?
        private var coast: Task<Void, Never>?
        private var hold: Task<Void, Never>?
        private var area = CGSize.zero
        private let haptic = UIImpactFeedbackGenerator(style: .light)

        init() {
            super.init(frame: .zero)
            isMultipleTouchEnabled = true
            isAccessibilityElement = true
            accessibilityLabel = String(localized: "Trackpad")
            accessibilityHint = String(localized: "Move with one finger. Scroll with two.")
            accessibilityIdentifier = "live-trackpad"
            accessibilityTraits = [.adjustable]
            accessibilityCustomActions = [
                UIAccessibilityCustomAction(name: String(localized: "Move Up")) { [weak self] _ in
                    self?.step(0, -1)
                    return self != nil
                },
                UIAccessibilityCustomAction(name: String(localized: "Move Down")) { [weak self] _ in
                    self?.step(0, 1)
                    return self != nil
                },
            ]
        }

        required init?(coder: NSCoder) { fatalError() }

        func configure(_ value: LiveTrackpad) {
            if model?.header.id != value.header.id || model?.pointer !== value.pointer { reset() }
            model = value
        }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            if window == nil { reset() }
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            if bounds.size != area {
                if area != .zero { reset() }
                area = bounds.size
            }
        }

        func stop() {
            reset()
            model = nil
        }

        private func reset() {
            coast?.cancel()
            coast = nil
            hold?.cancel()
            hold = nil
            // A cancellation never completes a pending drag or click.
            gestures = TrackpadGestureModel()
            model?.pointer.cancel()
        }

        private func touches(_ input: Set<UITouch>) -> [TrackpadTouch] {
            input.map { TrackpadTouch(id: ObjectIdentifier($0).hashValue, location: $0.location(in: self)) }
        }

        override func touchesBegan(_ input: Set<UITouch>, with event: UIEvent?) {
            coast?.cancel()
            let began = touches(input)
            perform(gestures.touchesBegan(began, at: event?.timestamp ?? CACurrentMediaTime()))
            hold?.cancel()
            if let deadline = gestures.holdDeadline {
                hold = Task { [weak self] in
                    do {
                        try await Task.sleep(for: .seconds(max(0, deadline - CACurrentMediaTime())))
                    } catch { return }
                    guard let self, window != nil, gestures.holdDeadline == deadline else { return }
                    perform(gestures.tick(at: max(deadline, CACurrentMediaTime())))
                }
            }
        }

        override func touchesMoved(_ input: Set<UITouch>, with event: UIEvent?) {
            let moved = touches(input)
            perform(gestures.touchesMoved(moved, at: event?.timestamp ?? CACurrentMediaTime()))
        }

        override func touchesEnded(_ input: Set<UITouch>, with event: UIEvent?) {
            perform(
                gestures.touchesEnded(
                    input.map { ObjectIdentifier($0).hashValue },
                    at: event?.timestamp ?? CACurrentMediaTime()))
        }

        override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) { reset() }

        private func perform(_ actions: [TrackpadAction]) {
            guard let model, window != nil else { return }
            let pointer = model.pointer
            let size = CGSize(width: model.header.width, height: model.header.height)
            for action in actions {
                switch action {
                case .move(let change, let interval):
                    if let packet = pointer.move(change, interval: interval, size: size) { model.send(packet) }
                case .click(let button):
                    haptic.impactOccurred()
                    model.send(pointer.motion.click(button == .left ? .click : .alternateClick))
                case .buttonDown:
                    haptic.impactOccurred()
                    pointer.beginDrag()
                case .buttonUp:
                    if let packet = pointer.endDrag() { model.send(packet) }
                case .scroll(let delta, let phase, let velocity):
                    if let packet = pointer.scroll(delta) { model.send(packet) }
                    if phase == .ended, !UIAccessibility.isReduceMotionEnabled { glide(velocity) }
                case .magnify(let delta, let phase):
                    if phase == .changed { pointer.viewport?.magnify(delta, around: pointer.motion.point) }
                case .rotate, .swipe, .lookUp: break
                }
            }
        }

        private func glide(_ velocity: CGSize) {
            coast?.cancel()
            guard var momentum = ScrollMomentum(releaseVelocity: velocity) else { return }
            coast = Task { [weak self] in
                var previous = CACurrentMediaTime()
                while !momentum.isFinished {
                    do { try await Task.sleep(for: .milliseconds(16)) } catch { return }
                    guard !Task.isCancelled, let self, let model, window != nil else { return }
                    let now = CACurrentMediaTime()
                    guard now - previous < 0.1 else { return }
                    let delta = momentum.advance(by: now - previous)
                    previous = now
                    if let packet = model.pointer.scroll(delta) { model.send(packet) }
                }
            }
        }

        override func accessibilityActivate() -> Bool {
            guard let model else { return false }
            model.send(model.pointer.motion.click(.click))
            return true
        }

        override func accessibilityIncrement() { step(1, 0) }
        override func accessibilityDecrement() { step(-1, 0) }

        private func step(_ x: CGFloat, _ y: CGFloat) {
            guard let model else { return }
            reset()
            let p = model.pointer.motion.point
            model.pointer.place(.init(x: p.x + x * 0.02, y: p.y + y * 0.02))
            model.send(model.pointer.motion.click(.move))
            let point = model.pointer.motion.point
            accessibilityValue = String(format: "%.0f%%, %.0f%%", point.x * 100, point.y * 100)
        }
    }
}
