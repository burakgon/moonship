import SwiftUI

/// One line at a page's foot for what was just done, with the way to take it
/// back: "Marked done · Undo". It asks nothing; it stands for
/// `NoticeLine.shown` and then goes. Where what it says is still under way
/// (a tab that closes once the time runs out) a ring shows what is left.
struct NoticeLine: View {
    /// How long a notice stays.
    static let shown: Duration = .seconds(6)
    /// How long one stays that has an Undo, or another way on: as in the
    /// window.
    static let undone: Duration = .seconds(8)
    /// How long one does that says what a person does next.
    static let next: Duration = .seconds(10)

    let text: Text
    /// What is left of the time before it happens, from 1 to 0; no ring without it.
    var remaining: Double?
    var actionTitle: Text
    var actionID: String?
    var action: (() -> Void)?
    @Environment(\.dynamicTypeSize) private var size

    /// A notice whose action takes back what was done ("Undo").
    init(_ text: Text, remaining: Double? = nil, undoID: String? = nil, undo: (() -> Void)?) {
        self.init(text, remaining: remaining, actionTitle: Text("Undo"), actionID: undoID, action: undo)
    }

    init(
        _ text: Text, remaining: Double? = nil, actionTitle: Text, actionID: String? = nil,
        action: (() -> Void)?
    ) {
        self.text = text
        self.remaining = remaining
        self.actionTitle = actionTitle
        self.actionID = actionID
        self.action = action
    }

    var body: some View {
        // At the largest sizes the action goes under the words, which have
        // the whole width.
        let large = size.isAccessibilitySize
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: 10))
        layout {
            HStack(spacing: 10) {
                if let remaining {
                    ZStack {
                        Circle().stroke(Color.primary.opacity(0.16), lineWidth: 2)
                        Circle().trim(from: 0, to: max(0, min(1, remaining)))
                            .stroke(Color.primary, style: StrokeStyle(lineWidth: 2, lineCap: .round))
                            .rotationEffect(.degrees(-90))
                    }
                    .frame(width: 16, height: 16)
                    .accessibilityHidden(true)
                }
                // Read to its end, however long: who started instead of an
                // agent whose plan is used up is its last word.
                text.font(.subheadline.weight(.medium)).fixedSize(horizontal: false, vertical: true)
            }
            if !large { Spacer(minLength: Measure.gap) }
            if let action {
                Button(action: action) { actionTitle }
                    .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                    .fixedSize()
                    .identified(actionID)
            }
        }
        .frame(maxWidth: large ? .infinity : nil, alignment: .leading)
        .padding(.horizontal, Measure.edge).padding(.vertical, large ? 10 : 2).frame(minHeight: Measure.target)
        .glassEffect(.regular, in: .rect(cornerRadius: Measure.target / 2))
    }
}
