import SwiftUI

/// The one plane above the field, for what an agent waits on: a permission,
/// a question, a plan, a spent limit. Its first line is the sign, what is
/// asked and a short word at the end ("+3 −1", "3 steps"); below it what the
/// person answers with. While the keyboard is up it folds to that first
/// line, as tall as the step line it replaced, and a press opens it again;
/// a question also by an arrow at the line's end.
struct AskPlane<Content: View>: View {
    let sign: StatusGlyph.State
    let title: Text
    var trailing: Text?
    var folded = false
    /// What a press on the folded line does; nothing where it cannot open.
    var unfold: (() -> Void)?
    /// Folds a question by its arrow; nothing where the plane has none.
    var fold: (() -> Void)?
    @ViewBuilder let content: Content
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    init(
        sign: StatusGlyph.State, title: Text, trailing: Text? = nil, folded: Bool = false,
        unfold: (() -> Void)? = nil, fold: (() -> Void)? = nil, @ViewBuilder content: () -> Content
    ) {
        self.sign = sign
        self.title = title
        self.trailing = trailing
        self.folded = folded
        self.unfold = unfold
        self.fold = fold
        self.content = content()
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            if folded, let unfold {
                Button(action: unfold) { head }.buttonStyle(.plain)
            } else if let fold {
                HStack(alignment: .top, spacing: 0) {
                    head
                    Button(action: fold) {
                        Image(systemName: "chevron.down").font(.caption.weight(.semibold))
                            .foregroundStyle(Ink.tertiary)
                            .frame(width: 26, height: 20 * min(scale, 1.4), alignment: .trailing)
                            .contentShape(.rect.inset(by: -12))
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Fold the question to a line").accessibilityIdentifier("ask-fold")
                }
            } else {
                head
            }
            if !folded { content }
        }
        .padding(.horizontal, Measure.inset).padding(.vertical, folded ? 10 : Measure.inset)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    private var head: some View {
        // The sign grows with the words, but leaves them their room.
        let grown = min(scale, 1.4)
        return HStack(alignment: .firstTextBaseline, spacing: Measure.gap) {
            // Beside the title's first line, however many it has.
            Text(verbatim: "X").font(.subheadline.weight(.semibold)).hidden().frame(width: 20 * grown)
                .overlay { StatusGlyph(state: sign, size: 18 * grown) }
            if size.isAccessibilitySize {
                // At the largest sizes the word at the end goes under what is
                // asked, unless one line holds both; folded, it gives way.
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .firstTextBaseline, spacing: Measure.gap) {
                        words.fixedSize()
                        Spacer(minLength: 0)
                        ending.fixedSize()
                    }
                    VStack(alignment: .leading, spacing: 4) {
                        words.lineLimit(folded ? 2 : fold == nil ? 8 : nil)
                        if !folded { ending }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                }
            } else {
                // All of a question's: nothing else says it.
                words.lineLimit(folded ? 1 : fold == nil ? 4 : nil).frame(maxWidth: .infinity, alignment: .leading)
                ending.fixedSize()
            }
            if folded {
                Image(systemName: "chevron.up").font(.caption.weight(.semibold)).foregroundStyle(.secondary)
                    .accessibilityLabel("Open the question").accessibilityHidden(fold == nil)
            }
        }
        .frame(minHeight: 20)
        .contentShape(.rect)
        .accessibilityElement(children: .combine)
    }

    private var words: some View { title.font(.subheadline.weight(.semibold)) }

    @ViewBuilder private var ending: some View {
        if let trailing { trailing.font(.footnote).foregroundStyle(Ink.secondary).monospacedDigit() }
    }
}

/// Two named answers side by side: the plain one, and the one the screen
/// leads to, in blue. "Deny" and "Allow", "Queue" and "Send Now", "Insert"
/// and "Send". Of several questions "Back" stands before the two, and is an
/// arrow alone where that has no room.
struct AnswerPair: View {
    let plain: Text
    let main: Text
    var plainRole: ButtonRole?
    /// Whether the leading answer can be given yet (Allow waits until the end of the change was seen).
    var mainEnabled = true
    /// Whether the other one can be.
    var plainEnabled = true
    /// The leading answer from a keyboard, where Return means something else.
    var mainShortcut: KeyboardShortcut?
    /// The accessibility identifiers the tests find each answer by.
    var plainID: String?
    var mainID: String?
    /// To the question before, where there is one.
    var onBack: (() -> Void)?
    let onPlain: () -> Void
    let onMain: () -> Void

    init(
        plain: Text, main: Text, plainRole: ButtonRole? = nil, mainEnabled: Bool = true,
        plainEnabled: Bool = true, mainShortcut: KeyboardShortcut? = nil,
        plainID: String? = nil, mainID: String? = nil, onBack: (() -> Void)? = nil,
        onPlain: @escaping () -> Void, onMain: @escaping () -> Void
    ) {
        self.plain = plain
        self.main = main
        self.plainRole = plainRole
        self.mainEnabled = mainEnabled
        self.plainEnabled = plainEnabled
        self.mainShortcut = mainShortcut
        self.plainID = plainID
        self.mainID = mainID
        self.onBack = onBack
        self.onPlain = onPlain
        self.onMain = onMain
    }

    var body: some View {
        // Side by side while the longer answer fits in half the row; above
        // each other when it does not (large text, the cover), the leading
        // answer on top as an alert stacks them, nothing cut short.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: Measure.gap) {
                if let onBack { back(onBack, arrow: false) }
                plainButton(beside: true)
                mainButton(beside: true)
            }
            if let onBack {
                HStack(spacing: Measure.gap) {
                    back(onBack, arrow: true)
                    plainButton(beside: true)
                    mainButton(beside: true)
                }
            }
            VStack(spacing: Measure.gap) {
                mainButton(beside: false)
                HStack(spacing: Measure.gap) {
                    if let onBack { back(onBack, arrow: true) }
                    plainButton(beside: false)
                }
            }
        }
        .buttonBorderShape(.capsule).font(.subheadline.weight(.semibold))
    }

    private func back(_ press: @escaping () -> Void, arrow: Bool) -> some View {
        Button(action: press) {
            Group { if arrow { Image(systemName: "chevron.left") } else { Text("Back").lineLimit(1) } }
                .frame(minHeight: 30).fixedSize()
        }
        .buttonStyle(PlainAnswer()).accessibilityLabel("Back").identified("ask-back")
    }

    private func plainButton(beside: Bool) -> some View {
        Button(role: plainRole, action: onPlain) { label(plain, other: main, beside: beside) }
            .buttonStyle(PlainAnswer())
            .disabled(!plainEnabled)
            .identified(plainID)
    }

    private func mainButton(beside: Bool) -> some View {
        Button(action: onMain) { label(main, other: plain, beside: beside) }
            .buttonStyle(.borderedProminent).tint(Brand.blue)
            .keyboardShortcut(mainShortcut)
            .disabled(!mainEnabled)
            .identified(mainID)
    }

    /// Side by side each answer is as wide as the longer of the two, so the
    /// row's ideal width says whether both fit whole.
    private func label(_ shown: Text, other: Text, beside: Bool) -> some View {
        ZStack {
            if beside { other.hidden() }
            shown
        }
        .lineLimit(beside ? 1 : 2).multilineTextAlignment(.center)
        .frame(maxWidth: .infinity, minHeight: 30)
    }
}

/// The answer that is not the one the screen leads to: a capsule in the
/// system's own quiet fill, which stands on a plane and on the ground alike,
/// as tall as the blue one beside it.
struct PlainAnswer: ButtonStyle {
    @Environment(\.isEnabled) private var enabled

    func makeBody(configuration: Configuration) -> some View {
        configuration.label
            .foregroundStyle(configuration.role == .destructive ? AnyShapeStyle(Ink.failed) : AnyShapeStyle(.primary))
            .padding(.horizontal, 12).padding(.vertical, 7)
            .background(Color(uiColor: .systemFill), in: .capsule)
            .contentShape(.capsule)
            .opacity(!enabled ? 0.4 : configuration.isPressed ? 0.6 : 1)
    }
}
