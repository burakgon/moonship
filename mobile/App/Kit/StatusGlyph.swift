import SwiftUI

/// What an agent or a tab is doing, in one small sign, the same in a row, a
/// tab and a card. Its colour is the state's, never decoration: a blue ring
/// while it works, orange while it waits on the person or on its plan, green
/// when done, red when it failed. VoiceOver hears the state.
struct StatusGlyph: View {
    enum State: Hashable, Sendable {
        case working, question, done, limit, failed, idle

        /// The sign of a workspace or a Terminal as the list knows it.
        init(_ state: WorkspaceState) {
            switch state {
            case .quiet: self = .idle
            case .working: self = .working
            case .waiting: self = .question
            case .done: self = .done
            case .failed: self = .failed
            case .plan, .planNeedsYou: self = .limit
            }
        }

        /// What the sign says to VoiceOver; nothing for one at rest.
        var spoken: LocalizedStringKey? {
            switch self {
            case .working: "Working"
            case .question: "Waiting for you"
            case .done: "Done"
            case .limit: "Its plan stopped it"
            case .failed: "Failed"
            case .idle: nil
            }
        }
    }

    let state: State
    var size: CGFloat = 20
    @Environment(\.accessibilityReduceMotion) private var still

    var body: some View {
        sign
            .frame(width: size, height: size)
            .accessibilityElement()
            .accessibilityLabel(state.spoken.map { Text($0) } ?? Text(verbatim: ""))
            .accessibilityHidden(state == .idle)
    }

    @ViewBuilder private var sign: some View {
        switch state {
        case .working:
            ZStack {
                Circle().stroke(Color.primary.opacity(0.16), lineWidth: 2)
                TimelineView(.animation(paused: still)) { time in
                    let turn = time.date.timeIntervalSinceReferenceDate.truncatingRemainder(dividingBy: 1.1) / 1.1
                    Circle().trim(from: 0, to: 0.3)
                        .stroke(Brand.blue, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                        .rotationEffect(.degrees(still ? -50 : turn * 360 - 50))
                }
            }
            .padding(2)
        case .question:
            Image(systemName: "questionmark.circle.fill").resizable().scaledToFit()
                .symbolRenderingMode(.palette).foregroundStyle(.black, Ink.waiting)
        case .done:
            Image(systemName: "checkmark.circle").resizable().scaledToFit().foregroundStyle(Ink.done)
        case .limit:
            Image(systemName: "clock").resizable().scaledToFit().foregroundStyle(Ink.waiting)
        case .failed:
            Image(systemName: "exclamationmark.circle.fill").resizable().scaledToFit()
                .symbolRenderingMode(.palette).foregroundStyle(.white, Ink.failed)
        case .idle:
            Color.clear
        }
    }
}
