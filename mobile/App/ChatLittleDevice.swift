import MoonshipBridge
import MoonshipLink
import SwiftUI

// The simulator or emulator that a chat's agent works with, small over the chat and live: where the page of the
// browser stands (`LittleOver`). What it is comes of the steps; there is nothing to be seen of it until its screen is
// here, so one that is off, or that is not there, takes no room.

/// The device that the agent worked with last, in the turn under way or not long before.
struct LittleDevice: Equatable {
    /// The turn of that.
    let turn: String
    /// As the last of its steps that says so names it.
    var name: String?

    /// What was made on one is looked at as the turn ends, and stays while the next one goes on with it: so long,
    /// in milliseconds.
    private static let stays: Double = 600_000

    /// None where the browser came after it.
    init?(_ items: [ChatItem], now: Date = .now) {
        var rest = items[...]
        for _ in 0..<3 {
            guard let from = rest.lastIndex(where: { $0.kind == "turn" }) else { return nil }
            let turn = rest[from]
            if turn["end"] != nil, now.timeIntervalSince1970 * 1000 - (turn.ended ?? 0) > Self.stays { return nil }
            var met = false
            for item in rest[from...].reversed() where item.kind == "step" && item.turn == turn.id {
                if let command = DeviceCommand(item) {
                    met = true
                    name = command.name
                    if name != nil { break }
                } else if !met, BrowserCommand(item) != nil {
                    return nil
                }
            }
            if met {
                self.turn = turn.id
                return
            }
            rest = rest[..<from]
        }
        return nil
    }
}

/// Its screen, watched while the chat is in front.
struct LittleScreen: View {
    /// The one that is seen.
    struct Seen: Equatable {
        let id: Device.ID
        let name: String
        let size: CGSize
    }

    let device: LittleDevice
    let host: Computer
    let terminal: TerminalID
    let feed: ChatFeed
    let inFront: Bool
    @Environment(\.scenePhase) private var phase
    @State private var model: DevicesModel?

    private var seen: Seen? {
        guard let model, model.playback.live, let one = model.device, let screen = model.playback.screen else { return nil }
        return Seen(id: one.id, name: one.name, size: screen.size)
    }

    var body: some View {
        LittleGlass(renderer: model?.playback.renderer)
            .task(id: inFront && phase == .active) {
                guard inFront, phase == .active else { return }
                await host.lookForDevices()
                guard host.hasDevices, !Task.isCancelled else { return }
                let model = model ?? DevicesModel(host: host, small: true)
                self.model = model
                await model.run()
            }
            .onChange(of: model?.list) { model?.follow(device.name, of: terminal) }
            .onChange(of: device.name) { model?.follow(device.name, of: terminal) }
            // The last picture stays while the line is gone, as behind the page of the device itself.
            .onChange(of: seen) { if let seen { feed.littleScreen = seen } }
            .onChange(of: model?.front) { _, front in if front == nil { feed.littleScreen = nil } }
            .onDisappear {
                model?.leave()
                feed.littleScreen = nil
            }
            .accessibilityHidden(true)
    }
}

/// Its picture, over all of the place.
private struct LittleGlass: UIViewRepresentable {
    let renderer: LiveRenderer?

    func makeUIView(context: Context) -> Glass { Glass() }
    func updateUIView(_ glass: Glass, context: Context) { glass.shows(renderer) }
    static func dismantleUIView(_ glass: Glass, coordinator: ()) { glass.shows(nil) }

    final class Glass: UIView {
        private var renderer: LiveRenderer?

        func shows(_ next: LiveRenderer?) {
            guard next !== renderer else { return }
            var before = renderer
            renderer = next
            isUserInteractionEnabled = false
            guard let next else {
                before?.clear()
                return
            }
            // The one before is over it until there is something on it.
            layer.insertSublayer(next.layer, at: 0)
            let presented = next.onPresented
            next.onPresented = {
                presented?()
                before?.clear()
                before = nil
            }
            fits()
        }

        override func layoutSubviews() {
            super.layoutSubviews()
            fits()
        }

        private func fits() {
            CATransaction.begin()
            CATransaction.setDisableActions(true)
            renderer?.resize(bounds)
            CATransaction.commit()
        }
    }
}
