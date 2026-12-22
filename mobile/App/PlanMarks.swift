import MoonshipBridge
import SwiftUI

/// What stands beside an account where one starts: the share of the shown
/// window that is left, words for a problem, the ring's track alone while
/// it is asked for the first time, or nothing.
enum PlanLeft: Equatable {
    /// Whole percent left, and the ink it is said in.
    case share(Int, PlanInk)
    /// "Not signed in", "Pays per use": in the third ink.
    case words(String)
    case asking
    case nothing

    /// By the computer's reading of a profile of `agent`; `asking` while it
    /// is asked and none was read before.
    static func of(_ reading: PlanReading?, agent: String, asking: Bool, bundle: Bundle = .main) -> Self {
        guard let reading else { return asking ? .asking : .nothing }
        switch reading.problem {
        case .signedOut?: return .words(String(localized: "Not signed in", bundle: bundle))
        // Pi and OpenCode run on a key of their own, which tells no limits.
        case .unsupported? where ["pi", "opencode"].contains(agent):
            return .words(String(localized: "Pays per use (API key)", bundle: bundle))
        case .some: return .nothing
        case nil:
            guard let window = reading.shown else { return .nothing }
            return .share(window.used >= 100 ? 0 : window.left, PlanWords.ink(window))
        }
    }

    /// The share as the ring draws it, 0 to 1; none where it draws no arc.
    var share: Double? {
        if case .share(let left, _) = self { return Double(min(max(left, 0), 100)) / 100 }
        return nil
    }
}

/// A window of a plan on a line of its own: its name, what is left in its
/// ink, a bar of the share left with a tick where it would be at even use,
/// and when it starts anew.
struct LimitLine: Equatable {
    let name: String
    /// "81% left", "used up".
    let left: String
    /// The share left, 0 to 1.
    let share: Double
    let ink: PlanInk
    /// Where the share left would be if the plan were used evenly: the time
    /// left of the window over its length, where both are known.
    let pace: Double?
    /// "13:00", "Thu 22:00", "26 Dec"; empty where the computer names none.
    /// In Turkish with its ending, where it stands in a sentence.
    let resets: String

    /// The length of a window, where it is known.
    static func length(_ kind: PlanWindow.Kind) -> UInt64? {
        switch kind {
        case .fiveHours: 5 * 3600
        case .week: 7 * 86400
        case .month, .other: nil
        }
    }

    /// Where the tick stands: nil without a time of starting anew or a
    /// known length.
    static func pace(_ window: PlanWindow, now: UInt64) -> Double? {
        guard let resets = window.resets, let length = length(window.kind) else { return nil }
        let rest = resets > now ? Double(resets - now) : 0
        return min(1, rest / Double(length))
    }

    /// `now` by the computer's clock, in seconds since 1970.
    init(
        _ window: PlanWindow, now: UInt64, zone: TimeZone = .current, locale: Locale = .autoupdatingCurrent,
        bundle: Bundle = .main, ending: Bool = false
    ) {
        name = PlanWords.name(window, bundle: bundle)
        let out = window.used >= 100
        left = out ? String(localized: "used up", bundle: bundle) : String(localized: "\(window.left)% left", bundle: bundle)
        share = out ? 0 : Double(min(max(window.left, 0), 100)) / 100
        ink = PlanWords.ink(window)
        pace = Self.pace(window, now: now)
        resets =
            window.resets.map {
                ResetWords.when(
                    Date(timeIntervalSince1970: TimeInterval($0)), now: Date(timeIntervalSince1970: TimeInterval(now)),
                    zone: zone, locale: locale, bundle: bundle, ending: ending)
            } ?? ""
    }
}

/// How a window is called in a meter at the picker's foot: `5 h`, `Week`,
/// or its scope alone, `Fable`.
enum MeterWords {
    static func name(_ window: PlanWindow, bundle: Bundle = .main) -> String {
        let scope = window.scope
        switch (window.kind, scope.isEmpty) {
        case (.fiveHours, true): return String(localized: "5 h", bundle: bundle)
        case (.fiveHours, false): return String(localized: "\(scope) 5 h", bundle: bundle)
        case (.week, true): return String(localized: "Week", bundle: bundle)
        case (.month, true): return String(localized: "Month", bundle: bundle)
        case (.other, true): return String(localized: "Limit", bundle: bundle)
        case (_, false): return scope
        }
    }
}

/// How old a reading is: "just now" under a minute, then minutes, hours
/// and days.
enum ReadingAge {
    static func words(read: UInt64, now: UInt64, bundle: Bundle = .main) -> String {
        let seconds = now > read ? now - read : 0
        switch seconds {
        case ..<60: return String(localized: "just now", bundle: bundle)
        case ..<3600: return String(localized: "\(Int(seconds / 60)) min ago", bundle: bundle)
        case ..<86400: return String(localized: "\(Int(seconds / 3600)) h ago", bundle: bundle)
        default: return String(localized: "\(Int(seconds / 86400)) d ago", bundle: bundle)
        }
    }
}

/// What a plan says where its windows would stand: a sentence of 0.25's
/// for one signed out, one for an agent on its own key; none for others.
enum PlanProblem {
    static func sentence(_ reading: PlanReading?, agent: String, bundle: Bundle = .main) -> String? {
        switch reading?.problem {
        case .signedOut?:
            String(localized: "Signed out on this computer. Start it in a Terminal to sign in.", bundle: bundle)
        case .unsupported? where ["pi", "opencode"].contains(agent):
            String(localized: "\(AgentName.title(agent)) runs on its own key.", bundle: bundle)
        default: nil
        }
    }

    /// The heading over a plan's windows: "Max plan", or "Plan".
    static func heading(_ plan: String, bundle: Bundle = .main) -> String {
        plan.isEmpty ? String(localized: "Plan", bundle: bundle) : String(localized: "\(plan) plan", bundle: bundle)
    }
}

extension AgentProfile {
    /// The account, as people read it after the agent's name: its name, else
    /// what follows the `@` of its id; none for the agent as it is.
    var account: String { name.isEmpty ? slug : name }
}

// MARK: The marks

/// The agent's glyph on a rounded square in its maker's tint: 30 in lists,
/// 26 in the picker's list, 22 in a chip. A Terminal with no agent has the
/// prompt's sign. Its tints are the drawing's (`.m-claude` and the others).
struct AgentTile: View {
    /// claude, codex, agy, pi, opencode; nil for a Terminal alone.
    let agent: String?
    var size: CGFloat = 30
    /// The mark alone in its ink, without the tile's ground: as the chat's
    /// field names who answers.
    var bare = false
    @Environment(\.colorScheme) private var scheme
    @Environment(\.theme) private var theme

    private var tint: (ground: Color, glyph: Color) {
        let dark = scheme == .dark
        switch agent {
        case "claude":
            return dark ? (Color(rgb: 0xd97757).opacity(0.22), Color(rgb: 0xee9a7b)) : (Color(rgb: 0xfbe3d9), Color(rgb: 0xb9532f))
        case "agy":
            return dark ? (Color(rgb: 0x6e8cff).opacity(0.22), Color(rgb: 0x93abff)) : (Color(rgb: 0xdfe6ff), Color(rgb: 0x3d5bd6))
        case "pi":
            return dark ? (Color(rgb: 0xaa82ff).opacity(0.20), Color(rgb: 0xc0a8ff)) : (Color(rgb: 0xece4ff), Color(rgb: 0x6a45c4))
        default:
            return dark
                ? (Color.white.opacity(theme.background == 0 ? 0.11 : 0.10), .primary)
                : (Color(rgb: 0x14285a).opacity(0.075), .primary)
        }
    }

    var body: some View {
        let tint = tint
        Group {
            if let agent {
                ListMark(program: agent, size: size * (size >= 30 ? 20 / 30 : size >= 26 ? 17 / 26 : 15 / 22))
            } else {
                Text(verbatim: ">_").font(.system(size: size * 0.42, weight: .semibold, design: .monospaced))
            }
        }
        .foregroundStyle(tint.glyph)
        .frame(width: size, height: size)
        .background(
            bare ? Color.clear : tint.ground,
            in: .rect(cornerRadius: size * (size >= 30 ? 9 / 30 : size >= 26 ? 8 / 26 : 7 / 22))
        )
        .accessibilityHidden(true)
    }
}

/// A circle whose arc from 12 o'clock is the share left of the shown
/// window, in its ink; its track alone while it is asked; nothing else.
struct PlanRing: View {
    let left: PlanLeft
    var size: CGFloat = 18

    var body: some View {
        // As the drawing: a circle of 12 in 16, its line 2.6.
        let line = size * 2.6 / 16
        let across = size * 12 / 16
        switch left {
        case .share(let percent, let ink):
            ZStack {
                // Used up: no arc, the track itself in the ink of the words,
                // so that it is never taken for a reading on its way.
                Circle().stroke(percent <= 0 ? ink.color.opacity(0.55) : Ink.rule, lineWidth: line)
                Circle().trim(from: 0, to: left.share ?? 0)
                    .stroke(ink.color, style: StrokeStyle(lineWidth: line, lineCap: .round))
                    .rotationEffect(.degrees(-90))
            }
            .frame(width: across, height: across).frame(width: size, height: size)
            .accessibilityHidden(true)
        case .asking:
            Circle().stroke(Ink.rule, lineWidth: line)
                .frame(width: across, height: across).frame(width: size, height: size)
                .accessibilityHidden(true)
        case .words, .nothing:
            EmptyView()
        }
    }
}

/// The ring and the percentage beside it, or the words for a problem.
struct PlanShare: View {
    let left: PlanLeft
    /// The window it is of (0.31): "24% of the week left" where known.
    var window: PlanWindow.Kind? = nil
    var ring: CGFloat = 18
    /// The percentage's room, so that a column of them stays straight.
    var column: CGFloat = 36

    var body: some View {
        switch left {
        case .share(let percent, let ink):
            HStack(spacing: 7) {
                PlanRing(left: left, size: ring)
                // "%24" in Turkish.
                Group {
                    switch window {
                    case .week?: Text("\(percent)% of the week left")
                    case .fiveHours?: Text("\(percent)% of 5 hours left")
                    case .month?: Text("\(percent)% of the month left")
                    default: Text("\(percent)%")
                    }
                }
                .monospacedDigit().foregroundStyle(ink.color)
                .frame(minWidth: column, alignment: .trailing)
            }
            .font(.subheadline).lineLimit(1).fixedSize()
        case .words(let words):
            Text(verbatim: words).font(.subheadline).foregroundStyle(Ink.tertiary).lineLimit(1)
        case .asking:
            HStack(spacing: 7) {
                PlanRing(left: left, size: ring)
                Color.clear.frame(width: column, height: 1)
            }
        case .nothing:
            EmptyView()
        }
    }
}

/// A heading of a part of a sheet: small capitals in the third ink, and
/// at its end what belongs to it, quiet.
struct SheetLabel<Trailing: View>: View {
    let words: Text
    @ViewBuilder var trailing: Trailing

    var body: some View {
        HStack(alignment: .lastTextBaseline, spacing: 8) {
            words.font(.footnote.weight(.semibold)).tracking(0.5).textCase(.uppercase)
                .foregroundStyle(Ink.tertiary).accessibilityAddTraits(.isHeader)
            Spacer(minLength: 8)
            trailing
        }
        .padding(.horizontal, 4).padding(.top, 14).padding(.bottom, 7)
    }
}

extension SheetLabel where Trailing == EmptyView {
    init(_ words: Text) {
        self.words = words
        trailing = EmptyView()
    }
}

/// Every window of a plan, a line each, its columns straight: at the
/// largest text sizes each line stands in two.
struct LimitRows: View {
    let lines: [LimitLine]
    @Environment(\.dynamicTypeSize) private var type

    var body: some View {
        if type.isAccessibilitySize {
            VStack(alignment: .leading, spacing: 10) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in
                    VStack(alignment: .leading, spacing: 4) {
                        HStack(alignment: .firstTextBaseline) {
                            Text(verbatim: line.name).foregroundStyle(Ink.secondary)
                            Spacer(minLength: 8)
                            Text(verbatim: line.left).fontWeight(.semibold).foregroundStyle(line.ink.color)
                        }
                        LimitBar(line: line)
                        if !line.resets.isEmpty {
                            Text(verbatim: line.resets).font(.footnote).foregroundStyle(Ink.tertiary)
                        }
                    }
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityElement(children: .combine)
                }
            }
            .font(.subheadline)
        } else {
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 0) {
                ForEach(Array(lines.enumerated()), id: \.offset) { _, line in Self.row(line) }
            }
            .font(.subheadline)
        }
    }

    /// A window's row of a grid: its name, what is left, its bar and when
    /// it starts anew. The windows of several plans in one grid stand in
    /// one set of columns.
    static func row(_ line: LimitLine) -> some View {
        GridRow {
            Text(verbatim: line.name).foregroundStyle(Ink.secondary)
            Text(verbatim: line.left).fontWeight(.semibold).monospacedDigit().foregroundStyle(line.ink.color)
            LimitBar(line: line).frame(minWidth: 40)
            // Whole: on a small phone the bar gives way, not the time.
            Text(verbatim: line.resets).font(.footnote).foregroundStyle(Ink.tertiary)
                .fixedSize(horizontal: true, vertical: false)
                .gridColumnAlignment(.trailing).frame(minWidth: 60, alignment: .trailing)
        }
        .lineLimit(1).frame(minHeight: 28)
        .accessibilityElement(children: .combine)
    }
}

/// The bar of a window: its track, the share left in its ink, and a tick
/// where even use would be.
struct LimitBar: View {
    let line: LimitLine
    var height: CGFloat = 7
    /// In place of the ink its words are said in.
    var fill: Color?

    var body: some View {
        GeometryReader { box in
            let width = box.size.width
            ZStack(alignment: .leading) {
                Capsule().fill(Ink.rule)
                Capsule().fill(fill ?? line.ink.color).frame(width: width * line.share)
            }
            // The tick stands over the bar, which is as high without one.
            .frame(height: height)
            .overlay(alignment: .leading) {
                if let pace = line.pace {
                    RoundedRectangle(cornerRadius: 1).fill(Color.primary.opacity(0.55))
                        .frame(width: 2, height: height + 6)
                        .offset(x: min(max(0, width * pace - 1), width - 2))
                }
            }
            .frame(maxHeight: .infinity)
        }
        .frame(height: height + 6)
        .accessibilityHidden(true)
    }
}

/// A plan, where one starts: its heading and a line for every window, or
/// its problem's sentence; nothing where there is neither.
struct PlanSection: View {
    let reading: PlanReading?
    let agent: String
    /// The computer's clock now, in seconds since 1970.
    let now: UInt64

    var body: some View {
        if let sentence = PlanProblem.sentence(reading, agent: agent) {
            VStack(alignment: .leading, spacing: 0) {
                SheetLabel(Text("Plan"))
                Text(verbatim: sentence).font(.subheadline).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true).padding(.horizontal, 4)
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("new-tab-plan")
        } else if let reading, reading.problem == nil, !reading.windows.isEmpty {
            VStack(alignment: .leading, spacing: 0) {
                SheetLabel(Text(verbatim: PlanProblem.heading(reading.plan)))
                LimitRows(lines: reading.windows.map { LimitLine($0, now: now) })
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("new-tab-plan")
        }
    }
}

/// One line of small meters for an account's windows, at the picker's foot;
/// its problem's sentence in their place.
struct PlanMeters: View {
    let reading: PlanReading?
    let agent: String

    var body: some View {
        if let sentence = PlanProblem.sentence(reading, agent: agent) {
            Text(verbatim: sentence).font(.footnote).foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true)
        } else if let reading, reading.problem == nil, !reading.windows.isEmpty {
            ChipFlow(spacing: 16) {
                ForEach(Array(reading.windows.enumerated()), id: \.offset) { _, window in
                    let left = window.used >= 100 ? 0 : window.left
                    HStack(spacing: 6) {
                        Text(verbatim: MeterWords.name(window)).foregroundStyle(Ink.secondary)
                        ZStack(alignment: .leading) {
                            Capsule().fill(Ink.rule)
                            Capsule().fill(PlanWords.ink(window).color).frame(width: 34 * Double(left) / 100)
                        }
                        .frame(width: 34, height: 5)
                        Text("\(left)%").fontWeight(.medium).monospacedDigit()
                            .foregroundStyle(left < 25 ? PlanWords.ink(window).color : .primary)
                    }
                    .font(.footnote).lineLimit(1)
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(Text(verbatim: PlanWords.words(window).words))
                }
            }
        }
    }
}
