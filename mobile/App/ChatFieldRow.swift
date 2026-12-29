import SwiftUI

/// The row of a chat's field, of three parts: what is put in front ("+"),
/// the words, and what stands at the end (the arrow pad, who answers, send).
/// They stand side by side while the words fit there on one line. Words that
/// would wrap take the field's whole width instead, and the two stand under
/// them; where height is dear (`sparing`, a Duo) only when that takes no
/// more of it, or when beside them not all the words are in sight. The parts
/// stay the same views, so the field keeps its focus.
///
/// Two more parts are never seen: the same words as plain text, for the
/// field itself answers for the width it has, not for one it is asked about;
/// and as many lines as the field shows before it scrolls.
///
/// A button with a name at the end (`named`) would leave the words little of
/// a line: they stand over it from the first letter on, and begin where they
/// do beside "+".
struct ChatFieldRow: Layout {
    var sparing = false
    var named = false
    /// The end takes all of the line beside the front, and the words stand over both.
    var fills = false
    /// The words have the whole width, and the controls a line of their own under them.
    var over = false
    /// The words have all of the height that there is, for a long text.
    var tall = false
    /// Between the parts side by side.
    var gap: CGFloat = 2
    /// The words' own margin over the controls, where they have the width.
    var inset: CGFloat = 12
    /// The controls' row comes this far into the room under the words.
    var lift: CGFloat = 8

    private struct Plan {
        var under: Bool
        var front, words, end, whole: CGSize
    }

    private func plan(_ width: CGFloat, _ height: CGFloat? = nil, _ parts: Subviews) -> Plan {
        let end = parts[2].sizeThatFits(.unspecified)
        // Over them the front has what the end leaves of its line, and says less where that is little.
        let left = over && !fills ? ProposedViewSize(width: max(40, width - end.width - gap), height: nil) : .unspecified
        let front = parts[0].sizeThatFits(left)
        let controls = max(front.height, end.height)
        if fills || over {
            let across = max(40, width - 2 * inset)
            let most = parts[4].sizeThatFits(.unspecified).height
            var high = min(parts[3].sizeThatFits(ProposedViewSize(width: across, height: nil)).height, most)
            if tall, let height, height.isFinite { high = max(high, height - controls + lift) }
            let beside = width - front.width - gap
            return Plan(
                under: true, front: front, words: CGSize(width: across, height: high),
                end: CGSize(width: fills ? max(end.width, beside) : min(end.width, beside), height: end.height),
                whole: CGSize(width: width, height: high - lift + controls))
        }
        if named, !sparing {
            let across = max(40, width - front.width - gap - inset)
            let most = parts[4].sizeThatFits(.unspecified).height
            let high = min(parts[3].sizeThatFits(ProposedViewSize(width: across, height: nil)).height, most)
            return Plan(
                under: true, front: front, words: CGSize(width: across, height: high), end: end,
                whole: CGSize(width: width, height: high + controls))
        }
        let beside = max(40, width - front.width - end.width - 2 * gap)
        let most = parts[4].sizeThatFits(.unspecified).height
        let narrow = parts[3].sizeThatFits(ProposedViewSize(width: beside, height: nil)).height
        let wide = parts[3].sizeThatFits(ProposedViewSize(width: max(40, width - 2 * inset), height: nil)).height
        let under = min(wide, most) - lift + controls
        if Self.goesUnder(beside: narrow, across: wide, under: under, most: most, sparing: sparing) {
            return Plan(
                under: true, front: front, words: CGSize(width: width - 2 * inset, height: min(wide, most)), end: end,
                whole: CGSize(width: width, height: under))
        }
        return Plan(
            under: false, front: front, words: CGSize(width: beside, height: min(narrow, most)), end: end,
            whole: CGSize(width: width, height: max(controls, min(narrow, most))))
    }

    /// Whether the controls go under the words: `beside`, `across`, the
    /// words' whole height at the two widths; `under`, that of the row then;
    /// `most`, how much of the words the field shows.
    static func goesUnder(
        beside: CGFloat, across: CGFloat, under: CGFloat, most: CGFloat, sparing: Bool
    ) -> Bool {
        guard across < beside - 1 else { return false }
        return !sparing || under <= beside || beside > most + 1
    }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        let width = proposal.replacingUnspecifiedDimensions(by: CGSize(width: 320, height: 44)).width
        return plan(width, proposal.height, subviews).whole
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        let plan = plan(bounds.width, bounds.height, subviews)
        // At the largest text one line is taller than its controls: they stand
        // beside its middle, as they do beside a smaller one's.
        // A third of the five lines' height is more than one, less than two.
        let middle = !plan.under && plan.words.height < subviews[4].sizeThatFits(.unspecified).height / 3
        let foot = middle ? bounds.midY : bounds.maxY
        subviews[0].place(
            at: CGPoint(x: bounds.minX, y: foot), anchor: middle ? .leading : .bottomLeading,
            proposal: ProposedViewSize(plan.front))
        subviews[2].place(
            at: CGPoint(x: bounds.maxX, y: foot), anchor: middle ? .trailing : .bottomTrailing,
            proposal: ProposedViewSize(plan.end))
        let words =
            plan.under
            ? CGPoint(x: bounds.minX + (named && !sparing && !fills && !over ? plan.front.width + gap : inset), y: bounds.minY)
            : CGPoint(
                x: bounds.minX + plan.front.width + gap,
                // One line in the middle of its controls; more, down to their foot.
                y: bounds.maxY - max(plan.words.height, (plan.whole.height + plan.words.height) / 2))
        for part in [1, 3, 4] {
            subviews[part].place(at: words, anchor: .topLeading, proposal: ProposedViewSize(plan.words))
        }
    }
}

extension View {
    /// What the row's field asks for while it is empty, in its one line: the
    /// first of the questions that is whole there, else the last, smaller.
    /// Drawn here: the field's own stays where it stood in two lines once the
    /// page was narrow for a moment, as while a phone is turned, half a line
    /// too low and cut. The field has its name before this, or these words
    /// would have it as well.
    func asking(_ questions: [Text]) -> some View {
        background(alignment: .leading) {
            if !questions.isEmpty {
                ViewThatFits(in: .horizontal) {
                    ForEach(questions.indices, id: \.self) { questions[$0].lineLimit(1).minimumScaleFactor(0.7) }
                }
                .foregroundStyle(.placeholder).accessibilityHidden(true)
            }
        }
    }
}
