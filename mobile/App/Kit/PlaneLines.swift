import SwiftUI

/// What is under way, in one line on the plane above a field, and for how
/// long.
struct StepLine: View {
    let step: Text
    /// For how long: "4 min 49 s".
    var detail: Text?
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    var body: some View {
        HStack(spacing: Measure.gap) {
            // The sign grows with the words, but leaves them their room.
            ProgressView().controlSize(.small).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .frame(width: 20 * min(scale, 1.4))
            step.font(.subheadline.weight(.medium)).lineLimit(size.isAccessibilitySize ? 2 : 1)
                .layoutPriority(1)
            Spacer(minLength: 6)
            if let detail { detail.font(.footnote).foregroundStyle(Ink.secondary).monospacedDigit().fixedSize() }
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        .accessibilityElement(children: .combine)
    }
}

/// The connection's state and its one way on, on the same plane above the
/// field or the keys: "Studio is not connected" with Connect, "Connecting to
/// Studio", "Sign-in needed" with Sign In, "Input wasn't sent" with Keep
/// Typing.
struct NetLine: View {
    enum State: Hashable, Sendable {
        /// The computer cannot be reached.
        case offline
        /// It is being reached now.
        case dialing
        /// It waits on the person (a sign-in).
        case needsYou
        /// A plan is used up, until it starts anew.
        case limited
        /// Something did not get through.
        case failed
        /// Nothing is wrong: it is to be known of what runs in a Terminal.
        case terminal
        /// Its agent was put to sleep, or is being woken.
        case asleep, waking
        /// It goes on, but weighs on its computer.
        case heavy
        /// What came of a press, with nothing wrong in it.
        case noted
    }

    let state: State
    let text: Text
    /// Said under it, smaller.
    var note: Text?
    /// What the tests find the words by.
    var textID: String?
    var actionTitle: Text?
    var actionID: String?
    var action: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    init(
        _ state: State, text: Text, note: Text? = nil, textID: String? = nil, actionTitle: Text? = nil,
        actionID: String? = nil, action: (() -> Void)? = nil
    ) {
        self.state = state
        self.text = text
        self.note = note
        self.textID = textID
        self.actionTitle = actionTitle
        self.actionID = actionID
        self.action = action
    }

    var body: some View {
        Group {
            if size.isAccessibilitySize, actionTitle != nil, action != nil {
                // At the largest sizes the way on goes under what is said,
                // so neither is cut short.
                VStack(alignment: .leading, spacing: 6) {
                    HStack(alignment: .firstTextBaseline, spacing: Measure.gap) {
                        first
                        words
                    }
                    button.padding(.leading, side + Measure.gap)
                }
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                HStack(alignment: size.isAccessibilitySize ? .firstTextBaseline : .center, spacing: Measure.gap) {
                    first
                    words.padding(.vertical, 6)
                    Spacer(minLength: 6)
                    button
                }
            }
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    /// What went wrong is told whole, in as many lines as it takes.
    private var words: some View {
        VStack(alignment: .leading, spacing: 1) {
            text.font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true).identified(textID)
            note?.font(.footnote).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
    }

    @ViewBuilder private var button: some View {
        if let actionTitle, let action {
            Button(action: action) { actionTitle }
                .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                .fixedSize()
                .identified(actionID)
        }
    }

    /// The sign grows with the words, but leaves them their room.
    private var grown: CGFloat { min(scale, 1.4) }
    private var side: CGFloat { 20 * grown }

    /// The sign, beside the middle of the first line at the largest sizes:
    /// so many lines may have to be scrolled to.
    private var first: some View {
        let up = 5 * scale
        return sign.frame(width: side).alignmentGuide(.firstTextBaseline) { $0[VerticalAlignment.center] + up }
    }

    @ViewBuilder private var sign: some View {
        switch state {
        case .offline:
            Image(systemName: "wifi.slash").font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
        case .dialing:
            ProgressView().controlSize(.small).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        case .heavy:
            Image(systemName: "exclamationmark.triangle").font(.footnote.weight(.semibold))
                .foregroundStyle(Ink.waitingText).dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
        case .noted:
            Image(systemName: "info.circle").font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
        case .needsYou:
            StatusGlyph(state: .question, size: 18 * grown).accessibilityHidden(true)
        case .limited:
            StatusGlyph(state: .limit, size: 18 * grown).accessibilityHidden(true)
        case .failed:
            StatusGlyph(state: .failed, size: 18 * grown).accessibilityHidden(true)
        case .terminal:
            Image(systemName: "apple.terminal").font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityHidden(true)
        case .asleep:
            StatusGlyph(state: .asleep, size: 18 * grown).accessibilityHidden(true)
        case .waking:
            StatusGlyph(state: .waking, size: 18 * grown).accessibilityHidden(true)
        }
    }
}

extension View {
    /// Lights a line up once each time `count` goes up, so that nobody types
    /// into nothing, and has VoiceOver say `words` again.
    func lights(_ count: Int, words: @escaping () -> String) -> some View {
        modifier(LineLight(count: count, words: words))
    }
}

private struct LineLight: ViewModifier {
    let count: Int
    let words: () -> String
    @Environment(\.accessibilityReduceMotion) private var still
    @State private var said: ContinuousClock.Instant?

    func body(content: Content) -> some View {
        content
            .keyframeAnimator(initialValue: 0.0, trigger: count) { content, light in
                content.overlay {
                    RoundedRectangle(cornerRadius: Measure.corner).fill(Color.primary.opacity(0.16 * light))
                        .allowsHitTesting(false)
                }
            } keyframes: { _ in
                // Whole at once, then less and less, or all at once where
                // nothing is to move.
                MoveKeyframe(1)
                LinearKeyframe(still ? 1 : 0, duration: 0.9)
                MoveKeyframe(0)
            }
            .onChange(of: count) {
                // A key that is held says it once.
                if let said, said.duration(to: .now) < .seconds(1) { return }
                said = .now
                AccessibilityNotification.Announcement(words()).post()
            }
    }
}
