import MoonshipBridge
import SwiftUI
import UIKit

/// The arrows in one key that is always in sight. A drag goes that way and
/// goes on, faster the further the finger is. A tap on an edge is one step,
/// and goes on when it is held. A tap on the middle opens keys of full size.
struct DirectionKey: View {
    enum Way: UInt16, CaseIterable {
        case left = 7
        case right, up, down

        /// Which way a pull goes. It keeps the way it has until another is
        /// clearly meant, so that a slanted finger does not waver.
        init?(_ pull: CGSize, from now: Way? = nil) {
            let (x, y) = (abs(pull.width), abs(pull.height))
            guard max(x, y) >= DirectionKey.rest else { return nil }
            let (across, along) = now.map { $0.vertical ? (x, y * 1.3) : (x * 1.3, y) } ?? (x, y)
            self = across > along ? (pull.width < 0 ? .left : .right) : (pull.height < 0 ? .up : .down)
        }

        /// The edge under a finger, measured from the middle of a key 56 by
        /// 44. The middle is small but worth more than its size: a miss
        /// there would send an arrow that nobody asked for.
        init?(at place: CGSize) {
            let (x, y) = (place.width, place.height)
            guard (x / 12) * (x / 12) + (y / 8) * (y / 8) > 1 else { return nil }
            self = abs(x) / 28 > abs(y) / 22 ? (x < 0 ? .left : .right) : (y < 0 ? .up : .down)
        }

        var vertical: Bool { self == .up || self == .down }
        var name: String {
            switch self {
            case .left: "left"
            case .right: "right"
            case .up: "up"
            case .down: "down"
            }
        }
        var side: CGSize {
            switch self {
            case .left: CGSize(width: -1, height: 0)
            case .right: CGSize(width: 1, height: 0)
            case .up: CGSize(width: 0, height: -1)
            case .down: CGSize(width: 0, height: 1)
            }
        }
    }

    /// A finger this near to where it began rests, and nothing moves.
    nonisolated static let rest: CGFloat = 7

    /// How long until the next step: a pull of some two centimetres goes
    /// three times as fast as the speed chosen in settings.
    nonisolated static func pause(_ chosen: Int, pull: CGSize) -> Int {
        let far = max(abs(pull.width), abs(pull.height))
        return max(16, Int(CGFloat(chosen) * max(0.34, 1 - max(0, far - 16) / 80)))
    }

    let terminal: Terminal
    let session: UInt64
    let height: CGFloat
    /// The composer moves its own insertion point. It must never send
    /// a key to the program underneath a chat.
    var moveCursor: ((Way) -> Void)? = nil
    let expand: () -> Void
    @Environment(\.theme) private var theme
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(Fleet.self) private var fleet
    @Environment(Preferences.self) private var preferences
    /// Where it goes now, once it goes.
    @State private var way: Way?
    /// The edge that the finger came down on.
    @State private var edge: Way?
    @State private var pull = CGSize.zero
    /// An edge that is held counts from the middle of the key, a drag from
    /// where it began.
    @State private var origin = CGSize.zero
    @State private var touched = false
    @State private var moved = false
    @State private var going: Task<Void, Never>?

    private var scale: CGFloat { height / 44 }
    private var size: CGSize { CGSize(width: 56 * scale, height: max(39, height - 5)) }
    /// A finger has the whole height of the bar: on a short screen the
    /// bar is no taller than a key's touch.
    private var room: CGFloat { fleet.short ? height : max(52, height + 8) }
    private var available: Bool { moveCursor != nil || terminal.acceptsKeyBar(in: fleet, session: session) }
    /// The finger is followed a little way, as a stick would be.
    private var stick: CGSize {
        guard !still else { return .zero }
        let far = max(1, hypot(pull.width, pull.height))
        let reach = min(far * 0.3, 6 * scale)
        return CGSize(width: pull.width / far * reach, height: pull.height / far * reach)
    }

    var body: some View {
        key
            .accessibilityElement().accessibilityLabel("Arrow keys").accessibilityAddTraits(.isButton)
            .accessibilityIdentifier("arrow-pad")
            .accessibilityHint("Tap for separate keys or drag to repeat.")
            .accessibilityAction { expand() }
            .accessibilityAction(named: "Left") { step(.left) }
            .accessibilityAction(named: "Right") { step(.right) }
            .accessibilityAction(named: "Up") { step(.up) }
            .accessibilityAction(named: "Down") { step(.down) }
            .accessibilityShowsLargeContentViewer {
                Label("Arrow keys", systemImage: "arrow.up.and.down.and.arrow.left.and.right")
            }
    }

    private var key: some View {
        face
            .frame(width: size.width, height: size.height)
            .background(touched ? theme.held : theme.onGround, in: .rect(cornerRadius: 11))
            .overlay { if let way { callout(way) } }
            .frame(height: room).contentShape(.rect)
            .modifier(TouchDrag(enabled: available, changed: dragged, ended: ended, cancelled: stop))
            .animation(still ? nil : .snappy(duration: 0.16), value: way)
            .animation(still ? nil : .easeOut(duration: 0.2), value: touched)
            .onDisappear(perform: stop)
            .onChange(of: session) { stop() }
    }

    private var face: some View {
        ZStack {
            ForEach(Way.allCases, id: \.self) { side in chevron(side) }
            Circle().fill(Color.primary.opacity(touched ? 0.9 : 0.32))
                .frame(width: 7 * scale, height: 7 * scale)
                .offset(stick)
        }
    }

    private func chevron(_ side: Way) -> some View {
        let aim = way ?? edge
        let strength: Double = aim == nil ? 0.7 : aim == side ? 1 : 0.25
        let place = CGSize(width: side.side.width * 18 * scale, height: side.side.height * 12.5 * scale)
        return Image(systemName: "chevron." + side.name)
            .font(.system(size: 10 * scale, weight: .bold))
            .foregroundStyle(Color.primary.opacity(strength))
            .offset(place)
    }

    /// The finger covers the key: where it goes stands above the finger.
    private func callout(_ way: Way) -> some View {
        Image(systemName: "arrow." + way.name).font(.system(size: 23, weight: .semibold))
            .contentTransition(still ? .identity : .symbolEffect(.replace))
            .frame(width: 56, height: 56)
            .background(theme.sheet, in: .rect(cornerRadius: 17))
            .background(theme.held, in: .rect(cornerRadius: 17))
            .overlay { RoundedRectangle(cornerRadius: 17).strokeBorder(theme.held, lineWidth: 0.5) }
            .shadow(color: .black.opacity(0.25), radius: 14, y: 5)
            .offset(x: pull.width * 0.35, y: -74 + min(0, pull.height) * 0.9)
            .transition(.opacity)
            .allowsHitTesting(false).accessibilityHidden(true)
    }

    private func dragged(_ value: DragGesture.Value) {
        if !touched { land(value.startLocation) }
        pull = CGSize(width: origin.width + value.translation.width, height: origin.height + value.translation.height)
        guard let next = Way(pull, from: way) else {
            // Back at the middle it waits for another way.
            if moved {
                going?.cancel()
                way = nil
            }
            return
        }
        if next != way { go(next, after: preferences.keyBar.delay) }
    }

    private func land(_ point: CGPoint) {
        let place = CGSize(width: point.x - size.width / 2, height: point.y - room / 2)
        edge = Way(at: CGSize(width: place.width / scale, height: place.height / scale))
        touched = true
        guard let edge else { return }
        going = Task {
            try? await Task.sleep(for: .milliseconds(preferences.keyBar.delay))
            guard !Task.isCancelled && available else { return }
            (origin, pull) = (place, place)
            go(edge, after: 0)
        }
    }

    private func go(_ next: Way, after delay: Int) {
        going?.cancel()
        (way, edge, moved) = (next, nil, true)
        step(next)
        let (epoch, settings) = (terminal.scrollGeneration, preferences.keyBar)
        let chosen = next.vertical ? settings.vertical : settings.horizontal
        going = Task {
            try? await Task.sleep(for: .milliseconds(max(delay, Self.pause(chosen, pull: pull))))
            while !Task.isCancelled && available && terminal.scrollGeneration == epoch {
                if let moveCursor { moveCursor(next) } else { terminal.key(next.rawValue, action: 1) }
                try? await Task.sleep(for: .milliseconds(Self.pause(chosen, pull: pull)))
            }
        }
    }

    private func ended(_ value: DragGesture.Value) {
        let tapped = touched && !moved && available
        let edge = edge
        stop()
        guard tapped else { return }
        if let edge { step(edge) } else { expand() }
    }

    private func step(_ way: Way) {
        if let moveCursor { moveCursor(way) } else { terminal.key(way.rawValue) }
        if preferences.haptics { UISelectionFeedbackGenerator().selectionChanged() }
    }

    private func stop() {
        going?.cancel()
        (going, way, edge, origin) = (nil, nil, nil, .zero)
        (touched, moved) = (false, false)
        withAnimation(still ? nil : .snappy(duration: 0.2)) { pull = .zero }
    }
}
