import MoonshipBridge
import SwiftUI

/// What came of the last stop, for all that show a Stop.
struct ChatStopping: Equatable {
    /// It was asked for, and the chat has not said yet what came of that.
    var isAsked = false
    /// The time is over in which a turn in a Terminal ends after an Esc: nothing else tells that.
    var isOver = false
}

extension ChatFeed {
    /// How long nothing on the round button counts once it changed: it was meant for what stood there.
    static var turning = Duration.milliseconds(700)

    /// A stop ends the agent itself now, as its program offers where the turn went on after one.
    var endsAgent: Bool { state?.can.contains("hard") ?? false }

    /// A stop is on its way, and another would come too early: in a Terminal it would be a second
    /// Esc, which means something else there.
    var stopTurns: Bool {
        stopping.isAsked
            || phase == "stopping" && !endsAgent && !(state?["follows"]?.bool == true && stopping.isOver)
    }

    /// Stops the turn, or ends its agent (`endsAgent`); one in a Terminal gets its Esc once more.
    func stop() {
        guard !stopTurns, acts() else { return }
        Tick.light()
        stopping.isAsked = true
        var line: [String: Any] = endsAgent ? ["do": "stop", "hard": true] : ["do": "stop"]
        line["take"] = takesWithStop()
        Task {
            do {
                given(try await session.request(line, again: false))
            } catch ChatFailure.refused {
                comingBack = []
            } catch {}
            // The phase says so by then, or there was nothing to stop.
            try? await Task.sleep(for: Self.turning)
            stopping.isAsked = false
        }
    }
}

/// Stop, round, as the last control of a chat's field and under a conversation that takes no
/// message here. Pressed, it is a ring until the turn ends or has had its time for that. Then it
/// takes a press again, and the last line of the conversation says what that one does.
struct ChatStop: View {
    let feed: ChatFeed
    /// Whether a press now is meant for it, and not for what stood in its place.
    var isMeant: () -> Bool = { true }
    @Environment(\.theme) private var theme

    /// As the program counts it, too.
    private static let grace = 10.0

    var body: some View {
        let isStopping = feed.phase == "stopping"
        Group {
            if feed.stopTurns {
                ProgressView().controlSize(.small)
                    .frame(width: 34, height: 34).background(Plane.field, in: .circle)
                    .frame(width: 40, height: Measure.target)
                    .accessibilityLabel(Text("Stopping")).accessibilityIdentifier("chat-stopping")
            } else {
                Button {
                    if isMeant() { feed.stop() }
                } label: {
                    // The theme's own ink: inside the field's glass `.primary` turns vibrant, a grey.
                    ChatRound(
                        symbol: "stop.fill", ink: Color(rgb: theme.background),
                        ground: AnyShapeStyle(Color(rgb: theme.foreground)))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(feed.endsAgent ? Text("End \(feed.agentName)") : Text("Stop"))
                .accessibilityIdentifier("chat-stop")
            }
        }
        .task(id: isStopping ? feed.state?.now?.text ?? "" : nil) {
            feed.stopping.isOver = false
            guard isStopping else { return }
            let now = feed.state?.now
            // Its own words say that it was not heard, where the program tells that.
            if let now, now.text != "Stopping…" { return feed.stopping.isOver = true }
            let since = now?.since.map { feed.clock().timeIntervalSince1970 - $0 / 1000 } ?? 0
            try? await Task.sleep(for: .seconds(min(Self.grace, max(0, Self.grace - since))))
            if !Task.isCancelled { feed.stopping.isOver = true }
        }
    }
}
