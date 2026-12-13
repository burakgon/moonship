import SwiftUI

/// DragGesture omits onEnded when the system takes the touch. An interrupted
/// stroke stays invalid until the finger lifts, even if the view recovers.
enum TouchSequence {
    case ready, tracking, interrupted

    mutating func move(enabled: Bool) -> Bool {
        if self == .ready { self = enabled ? .tracking : .interrupted }
        return self == .tracking && enabled
    }

    mutating func interrupt() -> Bool {
        guard self == .tracking else { return false }
        self = .interrupted
        return true
    }

    mutating func finish() -> Bool {
        defer { self = .ready }
        return self == .tracking
    }
}

struct TouchDrag: ViewModifier {
    var enabled = true
    let changed: (DragGesture.Value) -> Void
    let ended: (DragGesture.Value) -> Void
    let cancelled: () -> Void
    @Environment(\.scenePhase) private var phase
    @GestureState private var touching = false
    @State private var sequence = TouchSequence.ready
    private var available: Bool { enabled && phase == .active }

    func body(content: Content) -> some View {
        content.gesture(
            DragGesture(minimumDistance: 0)
                .updating($touching) { _, touching, _ in touching = true }
                .onChanged { value in
                    if sequence.move(enabled: available) { changed(value) } else { interrupt() }
                }
                .onEnded { value in
                    guard sequence.finish() else { return }
                    if available { ended(value) } else { cancelled() }
                }
        )
        .onChange(of: touching) { _, active in if !active { reset() } }
        .onChange(of: available) { _, allowed in if !allowed { interrupt() } }
        .onGeometryChange(for: CGRect.self) {
            $0.frame(in: .global).integral
        } action: { _ in
            interrupt()
        }
        .onDisappear { reset() }
    }

    private func interrupt() {
        if sequence.interrupt() { cancelled() }
    }

    private func reset() {
        if sequence.finish() { cancelled() }
    }
}
