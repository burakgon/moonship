import SwiftUI

/// What the agent has under way, folded to one line on the plane above the
/// field: the step it is on and how far along ("2/3") first, then what runs
/// beside it and for how long, shortened when the line is narrow. A press
/// opens the steps.
struct StepLine: View {
    let step: Text
    /// How far along the plan is, as "2/3".
    var count: Text?
    /// What runs beside it and for how long: "1 agent · 1 shell · 4 min 49 s".
    var detail: Text?
    /// The same, when the line has no room for it: "4 min 49 s".
    var shortDetail: Text?
    /// Opens the steps; without it the line only tells.
    var open: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var size

    init(
        step: Text, count: Text? = nil, detail: Text? = nil, shortDetail: Text? = nil,
        open: (() -> Void)? = nil
    ) {
        self.step = step
        self.count = count
        self.detail = detail
        self.shortDetail = shortDetail
        self.open = open
    }

    var body: some View {
        if let open {
            Button(action: open) { line }.buttonStyle(.plain)
        } else {
            line
        }
    }

    private var line: some View {
        HStack(spacing: Measure.gap) {
            ProgressView().controlSize(.small).frame(width: 20)
            // The step has its room first; what runs beside it shortens.
            step.font(.subheadline.weight(.medium)).lineLimit(size.isAccessibilitySize ? 2 : 1)
                .layoutPriority(1)
            if let count {
                count.font(.footnote).foregroundStyle(.secondary).monospacedDigit().fixedSize()
            }
            Spacer(minLength: 6)
            if let detail {
                ViewThatFits(in: .horizontal) {
                    detail.fixedSize()
                    if let shortDetail { shortDetail.fixedSize() }
                    Color.clear.frame(width: 0)
                }
                .font(.footnote).foregroundStyle(.secondary).monospacedDigit()
            }
            if open != nil {
                Image(systemName: "chevron.up").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                    .accessibilityHidden(true)
            }
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        .contentShape(.rect(cornerRadius: Measure.corner))
        .accessibilityElement(children: .combine)
    }
}

/// The connection's state and its one way on, on the same plane above the
/// field or the keys: "Studio is offline" with Connect, "Connecting to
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
        /// Something did not get through.
        case failed
    }

    let state: State
    let text: Text
    /// What the tests find the words by.
    var textID: String?
    var actionTitle: Text?
    var actionID: String?
    var action: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var size

    init(
        _ state: State, text: Text, textID: String? = nil, actionTitle: Text? = nil, actionID: String? = nil,
        action: (() -> Void)? = nil
    ) {
        self.state = state
        self.text = text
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
                    HStack(spacing: Measure.gap) {
                        sign.frame(width: 20)
                        text.font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                            .identified(textID)
                    }
                    button.padding(.leading, 20 + Measure.gap)
                }
                .padding(.vertical, 10)
                .frame(maxWidth: .infinity, alignment: .leading)
            } else {
                HStack(spacing: Measure.gap) {
                    sign.frame(width: 20)
                    // What went wrong is told whole, in as many lines as it takes.
                    text.font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
                        .padding(.vertical, 6).identified(textID)
                    Spacer(minLength: 6)
                    button
                }
            }
        }
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    @ViewBuilder private var button: some View {
        if let actionTitle, let action {
            Button(action: action) { actionTitle }
                .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                .fixedSize()
                .identified(actionID)
        }
    }

    @ViewBuilder private var sign: some View {
        switch state {
        case .offline:
            Image(systemName: "wifi.slash").font(.footnote.weight(.semibold)).foregroundStyle(.secondary)
                .accessibilityHidden(true)
        case .dialing:
            ProgressView().controlSize(.small)
        case .needsYou:
            StatusGlyph(state: .question, size: 18).accessibilityHidden(true)
        case .failed:
            StatusGlyph(state: .failed, size: 18).accessibilityHidden(true)
        }
    }
}
