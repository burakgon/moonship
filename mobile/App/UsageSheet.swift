import MoonshipBridge
import SwiftUI

/// What a computer's heading and its Usage sheet show of its accounts.
enum UsageList {
    /// One profile for each plan reading (0.27): two that sign in with one
    /// folder are one reading, named by the profile the other reads as.
    static func readings(_ profiles: [AgentProfile]) -> [AgentProfile] {
        var seen = Set<String>()
        return profiles.filter { seen.insert($0.usageOf).inserted }.map { first in
            profiles.first { $0.id == first.usageOf } ?? first
        }
    }

    /// The profiles whose plan has windows to show, one for each reading,
    /// in the computer's order.
    static func shown(_ profiles: [AgentProfile], plans: [String: PlanReading]) -> [AgentProfile] {
        readings(profiles).filter { plans[$0.id].map { $0.problem == nil && !$0.windows.isEmpty } == true }
    }

    /// The heading's rings: of the accounts shown, the first four.
    static func rings(_ profiles: [AgentProfile], plans: [String: PlanReading]) -> [AgentProfile] {
        Array(shown(profiles, plans: plans).filter { plans[$0.id]?.shown != nil }.prefix(4))
    }

    /// One quiet sentence for the accounts left out that can say why: one
    /// signed out, one on its own key.
    static func leftOut(_ profiles: [AgentProfile], plans: [String: PlanReading], bundle: Bundle = .main) -> String {
        readings(profiles).compactMap { profile -> String? in
            switch plans[profile.id]?.problem {
            case .signedOut?: String(localized: "\(profile.title) is not signed in.", bundle: bundle)
            case .unsupported? where ["pi", "opencode"].contains(profile.agent):
                String(localized: "\(profile.title) runs on its own key.", bundle: bundle)
            default: nil
            }
        }
        .joined(separator: " ")
    }

    /// When the oldest of the readings shown was read: the age the sheet
    /// says is never younger than any of them.
    static func read(_ shown: [AgentProfile], plans: [String: PlanReading]) -> UInt64? {
        shown.compactMap { plans[$0.id]?.read }.min()
    }
}

/// The rings in a computer's heading: one for each account that has a
/// reading, in a capsule that opens its Usage sheet. Nothing where none
/// has one.
struct HeadingRings: View {
    let host: Computer
    let name: String
    @State private var open = false
    @ScaledMetric(relativeTo: .subheadline) private var scale: CGFloat = 1

    var body: some View {
        let profiles = host.agentProfiles ?? []
        let rings = UsageList.rings(profiles, plans: host.plans)
        if host.online, !rings.isEmpty {
            Button {
                open = true
            } label: {
                HStack(spacing: 9) {
                    ForEach(rings) { PlanRing(left: host.planLeft($0), size: 15 * min(scale, 1.6)) }
                }
                .padding(.leading, 10).padding(.trailing, 6).padding(.vertical, 6)
                .background(Ink.chip.opacity(open ? 1 : 0), in: .capsule)
                .frame(minHeight: 34).contentShape(.capsule)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Usage")
            .accessibilityValue(
                Text(verbatim: rings.map { [$0.title, PlanWords.row(host.plans[$0.id])?.words ?? ""].joined(separator: ", ") }
                    .joined(separator: "; ")))
            .accessibilityIdentifier("usage-rings")
            .popover(isPresented: $open) {
                UsageSheet(host: host, name: name)
                    // As a popover on the tablet, also from the narrow list
                    // beside a workspace: wide enough for its columns.
                    .frame(idealWidth: 400, idealHeight: 560)
                    .presentationCompactAdaptation(.sheet)
            }
        }
    }
}

/// Usage: every account of a computer with what each window of its plan
/// has left, how old that is, and a way to ask anew.
struct UsageSheet: View {
    let host: Computer
    let name: String
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var height: CGFloat = 0

    var body: some View {
        let profiles = host.agentProfiles ?? []
        let shown = UsageList.shown(profiles, plans: host.plans)
        let fine = UsageList.leftOut(profiles, plans: host.plans)
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    accounts(shown)
                    if !fine.isEmpty {
                        Text(verbatim: fine).font(.footnote).foregroundStyle(Ink.tertiary)
                            .fixedSize(horizontal: false, vertical: true)
                            .padding(.horizontal, 4).padding(.top, 10)
                            .accessibilityIdentifier("usage-left-out")
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20).padding(.bottom, 16)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            .background(theme.raisedSheet)
            .navigationTitle("Usage").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1) }
                ToolbarItem(placement: .topBarLeading) { title(shown) }.sharedBackgroundVisibility(.hidden)
                ToolbarItem(placement: .topBarTrailing) { refresh }
            }
        }
        .presentationDetents(height > 0 ? [.height(height + SheetFit.bar), .large] : [.large])
        .presentationDragIndicator(.visible)
        .presentationBackground(theme.raisedSheet)
        .tint(.primary)
        .accessibilityIdentifier("usage-sheet")
    }

    /// "Usage", and the computer with how old its readings are.
    private func title(_ shown: [AgentProfile]) -> some View {
        let age = UsageList.read(shown, plans: host.plans).map { ReadingAge.words(read: $0, now: host.clockNow) }
        return HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text("Usage").font(.headline)
            Text(verbatim: [name, age].compactMap { $0 }.joined(separator: " · ")).foregroundStyle(Ink.secondary)
        }
        .lineLimit(1).fixedSize()
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
        .accessibilityIdentifier("usage-age")
    }

    /// Asks every account anew, the computer not answering from what it
    /// read a moment ago.
    private var refresh: some View {
        let asking = !host.askingPlans.isEmpty
        return Button {
            Task { await host.readPlans(fresh: true) }
        } label: {
            if asking {
                ProgressView()
            } else {
                Image(systemName: "arrow.clockwise")
            }
        }
        .disabled(asking || !host.canInteract)
        .accessibilityLabel("Refresh").accessibilityIdentifier("usage-refresh")
    }

    /// Every account, a rule between two. Their windows stand in one grid,
    /// so that names, what is left, bars and times keep one set of columns
    /// down the sheet; at the accessibility sizes, where a window's row is
    /// stacked, each account is a block of its own.
    @ViewBuilder private func accounts(_ shown: [AgentProfile]) -> some View {
        if type.isAccessibilitySize {
            ForEach(Array(shown.enumerated()), id: \.element.id) { index, profile in
                if index > 0 { Rectangle().fill(Ink.rule).frame(height: 1) }
                VStack(alignment: .leading, spacing: 6) {
                    heading(profile)
                    LimitRows(lines: lines(profile))
                }
                .padding(.top, 12).padding(.bottom, 8)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("usage-" + profile.id)
            }
        } else {
            Grid(alignment: .leading, horizontalSpacing: 10, verticalSpacing: 0) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { index, profile in
                    if index > 0 { Rectangle().fill(Ink.rule).frame(height: 1) }
                    heading(profile).padding(.top, 12).padding(.bottom, 6)
                        .accessibilityIdentifier("usage-" + profile.id)
                    ForEach(Array(lines(profile).enumerated()), id: \.offset) { _, line in LimitRows.row(line) }
                    Color.clear.frame(height: 8)
                }
            }
            .font(.subheadline)
        }
    }

    private func lines(_ profile: AgentProfile) -> [LimitLine] {
        (host.plans[profile.id]?.windows ?? []).map { LimitLine($0, now: host.clockNow) }
    }

    /// An account's heading: its tile, the agent's and the account's names
    /// and the plan's name at the right.
    private func heading(_ profile: AgentProfile) -> some View {
        HStack(spacing: 10) {
            AgentTile(agent: profile.agent, size: 22)
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline, spacing: 6) { names(profile) }
                VStack(alignment: .leading, spacing: 0) { names(profile) }
            }
            Spacer(minLength: 8)
            if let plan = host.plans[profile.id]?.plan, !plan.isEmpty {
                Text(verbatim: plan).font(.subheadline).foregroundStyle(Ink.tertiary).lineLimit(1)
            }
        }
        .font(.body)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }

    @ViewBuilder private func names(_ profile: AgentProfile) -> some View {
        // Whole at the largest sizes, on two lines where one is not enough.
        let lines = type.isAccessibilitySize ? 2 : 1
        Text(verbatim: AgentName.title(profile.agent)).font(.body.weight(.medium)).foregroundStyle(.primary)
            .lineLimit(lines)
        if !profile.account.isEmpty {
            Text(verbatim: profile.account).foregroundStyle(Ink.secondary).lineLimit(lines)
        }
    }
}
