import SwiftUI
import UIKit

/// What an agent or a tab is doing, in one small sign, the same in a row, a
/// tab and a card. Its colour is the state's, never decoration: a blue ring
/// while it works, orange while it waits on the person or on its plan, green
/// when done, red when it failed, a quiet moon while it sleeps and a quiet
/// ring while it is being woken. VoiceOver hears the state.
struct StatusGlyph: View {
    enum State: Hashable, Sendable {
        case working, question, done, limit, failed, asleep, waking, idle

        /// The sign of a workspace or a Terminal as the list knows it.
        init(_ state: WorkspaceState) {
            switch state {
            case .quiet: self = .idle
            case .asleep: self = .asleep
            case .waking: self = .waking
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
            case .asleep: "Asleep"
            case .waking: "Waking…"
            case .idle: nil
            }
        }
    }

    let state: State
    var size: CGFloat = 20
    @Environment(\.accessibilityReduceMotion) private var still
    @Environment(\.pictured) private var pictured

    var body: some View {
        sign
            .frame(width: size, height: size)
            .accessibilityElement()
            .accessibilityLabel(state.spoken.map { Text($0) } ?? Text(verbatim: ""))
            .accessibilityHidden(state == .idle)
    }

    @ViewBuilder private var sign: some View {
        switch state {
        case .working, .waking:
            ZStack {
                Circle().stroke(Color.primary.opacity(0.16), lineWidth: 2)
                let tint = state == .working ? Brand.blue : Ink.secondary
                if pictured {
                    Circle().trim(to: WorkingArcView.share).rotation(.degrees(WorkingArcView.start))
                        .stroke(tint, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                } else {
                    WorkingArc(tint: tint, still: still).allowsHitTesting(false)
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
        case .asleep:
            Image(systemName: "moon.zzz").resizable().scaledToFit().foregroundStyle(Ink.secondary)
        case .idle:
            Color.clear
        }
    }
}

extension EnvironmentValues {
    /// What is drawn becomes a picture, in which nothing goes round.
    @Entry var pictured = false
}

/// The part of the working sign that goes round. Agents work for hours, and
/// a sign drawn by the app costs it every frame, also under a sheet and under
/// another page: Core Animation turns this one by itself, outside the app.
private struct WorkingArc: UIViewRepresentable {
    let tint: Color
    let still: Bool

    func makeUIView(context: Context) -> WorkingArcView { WorkingArcView() }

    func updateUIView(_ view: WorkingArcView, context: Context) {
        view.show(tint.resolve(in: context.environment).cgColor, still: still)
    }

    func sizeThatFits(_ proposal: ProposedViewSize, uiView: WorkingArcView, context: Context) -> CGSize? {
        proposal.replacingUnspecifiedDimensions()
    }
}

/// The arc itself, a third of the ring long, on the view's own layer.
final class WorkingArcView: UIView {
    /// How long it takes to go round once.
    static let round: CFTimeInterval = 1.1
    /// Where the arc begins, in degrees, and how much of the ring it is.
    static let start: CGFloat = -50
    static let share: CGFloat = 0.3
    static let turning = "turning"
    private var still = true

    override class var layerClass: AnyClass { CAShapeLayer.self }
    private var arc: CAShapeLayer? { layer as? CAShapeLayer }

    override init(frame: CGRect) {
        super.init(frame: frame)
        isUserInteractionEnabled = false
        arc?.fillColor = nil
        arc?.lineWidth = 2
        arc?.lineCap = .round
        NotificationCenter.default.addObserver(
            self, selector: #selector(setGoing), name: UIScene.willEnterForegroundNotification, object: nil)
    }

    @available(*, unavailable) required init?(coder: NSCoder) { nil }

    func show(_ color: CGColor, still: Bool) {
        arc?.strokeColor = color
        guard still != self.still else { return }
        self.still = still
        setGoing()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        let start = Self.start * .pi / 180
        arc?.path =
            UIBezierPath(
                arcCenter: CGPoint(x: bounds.midX, y: bounds.midY), radius: min(bounds.width, bounds.height) / 2,
                startAngle: start, endAngle: start + Self.share * 2 * .pi, clockwise: true
            ).cgPath
    }

    override func didMoveToWindow() {
        super.didMoveToWindow()
        setGoing()
    }

    /// Always anew: Core Animation lets go of what it turned once the view
    /// leaves its window or the app goes behind. All count their rounds from
    /// the same moment, so signs beside each other turn together, and one
    /// that is set going again is where it would have been.
    @objc private func setGoing() {
        layer.removeAnimation(forKey: Self.turning)
        guard !still, window != nil else { return }
        let turn = CABasicAnimation(keyPath: "transform.rotation.z")
        turn.fromValue = 0
        turn.toValue = 2 * Double.pi
        turn.duration = Self.round
        turn.repeatCount = .infinity
        turn.isRemovedOnCompletion = false
        // Smooth enough for a sign of this size: it does not hold a screen
        // on which nothing else moves at its highest rate.
        turn.preferredFrameRateRange = CAFrameRateRange(minimum: 30, maximum: 60, preferred: 60)
        let now = layer.convertTime(CACurrentMediaTime(), from: nil)
        turn.beginTime = now - now.truncatingRemainder(dividingBy: Self.round)
        layer.add(turn, forKey: Self.turning)
    }
}
