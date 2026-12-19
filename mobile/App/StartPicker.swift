import MoonshipBridge
import SwiftUI

/// The words of the chip of a new workspace: the model, then in the second
/// ink the effort and the account's name ("Opus 5.5", "High · Work"); the
/// agent's name where no model is named; "Terminal" for a Terminal alone.
struct StartChip: Equatable {
    let main: String
    let dim: String

    static func words(
        profile: AgentProfile?, agent: String, chosen: ModelSelection, models: [ModelChoice]?, bundle: Bundle = .main
    ) -> Self {
        guard !agent.isEmpty else { return Self(main: String(localized: "Terminal", bundle: bundle), dim: "") }
        guard let profile else { return Self(main: AgentName.title(agent), dim: "") }
        let model =
            chosen.id.isEmpty ? AgentName.title(profile.agent) : models?.first { $0.id == chosen.id }?.title ?? chosen.id
        let effort = chosen.effort.isEmpty ? "" : EffortWords.name(chosen.effort)
        return Self(main: model, dim: [effort, profile.account].filter { !$0.isEmpty }.joined(separator: " · "))
    }

    /// What VoiceOver says of it after the agent: its words, then what the
    /// plan has left in the row's words.
    static func spoken(_ words: Self, left: String?) -> String {
        [words.main, words.dim, left ?? ""].filter { !$0.isEmpty }.joined(separator: ", ")
    }
}

/// The inside of the chip: the tile, the words, and the ring.
struct StartChipLabel: View {
    let words: StartChip
    /// The agent's program; nil for a Terminal alone.
    let agent: String?
    let left: PlanLeft

    /// Whole where there is room; else the profile's own words beside the
    /// agent's tile, else the agent's: a word is left out, never cut.
    var body: some View {
        ViewThatFits(in: .horizontal) {
            line(main: true, dim: true)
            line(main: words.dim.isEmpty, dim: true)
            line(main: true, dim: false)
        }
    }

    private func line(main: Bool, dim: Bool) -> some View {
        HStack(spacing: 7) {
            AgentTile(agent: agent, size: 22)
            if main { Text(verbatim: words.main).foregroundStyle(.primary) }
            if dim && !words.dim.isEmpty { Text(verbatim: words.dim).foregroundStyle(Ink.secondary) }
            PlanRing(left: left, size: 18)
        }
    }
}

/// The picker of a new workspace: every profile of the computer with what
/// its plan has left, and a Terminal alone; under them what the one chosen
/// starts with; at its foot that profile's windows. What is chosen is kept
/// at once; nothing goes to the computer until the workspace starts. A
/// scheduled task's form (0.30) offers the profiles that start as a chat
/// there, and no Terminal.
struct StartPicker: View {
    let computer: Computer
    /// The profile chosen, by its id; "" for a Terminal alone.
    let agent: Binding<String>
    /// The model and effort chosen for it; nil for the profile's own.
    let model: Binding<ModelSelection?>
    var chatsOnly = false
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1

    /// Every profile but those hidden from pickers, of an agent that can
    /// be a chat there where only those go; the one chosen stays.
    private var profiles: [AgentProfile] {
        let chosen = agent.wrappedValue
        return (computer.agentProfiles ?? []).filter {
            (!$0.hidden && (!chatsOnly || computer.canChat($0.agent))) || $0.id == chosen
        }
    }
    /// The account chosen; none for a Terminal alone.
    private var profile: AgentProfile? {
        let chosen = agent.wrappedValue
        return computer.agentProfiles?.first { $0.id == chosen }
    }
    private var choices: ProfileChoices? {
        profile.map { ProfileChoices(profile: $0, list: computer.models(of: $0.agent)) }
    }

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    SheetLabel(Text("Agent"))
                    ForEach(profiles) { row($0) }
                    if !chatsOnly { terminalRow }
                    if let profile, let choices {
                        ProfileStartsWith(
                            choices: choices,
                            chosen: Binding(
                                get: { model.wrappedValue ?? AgentStarts.own(profile, models: true) },
                                set: { model.wrappedValue = $0 }))
                        foot(profile)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20).padding(.bottom, 16)
            }
            .scrollBounceBehavior(.basedOnSize)
            .background(theme.raisedSheet)
            .navigationTitle("Start with").navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1) }
                ToolbarItem(placement: .topBarLeading) {
                    Text("Start with").font(.headline).fixedSize().accessibilityAddTraits(.isHeader)
                }
                .sharedBackgroundVisibility(.hidden)
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }.fontWeight(.semibold).tint(Ink.working).accessibilityIdentifier("picker-done")
                }
            }
        }
        // As tall as its rows; the choices of a model grow it.
        .fittedSheet()
        .presentationDragIndicator(.visible)
        .sheetGround(theme.raisedSheet)
        .tint(.primary)
        .task(id: profile?.agent) {
            if let agent = profile?.agent { await computer.readModels(agent) }
        }
        .task { await computer.readPlans() }
    }

    /// A profile: its tile, the agent's and the profile's names, what its
    /// plan has left, and a check where it is the one chosen.
    private func row(_ profile: AgentProfile) -> some View {
        let chosen = self.profile?.id == profile.id
        let left = computer.planLeft(profile)
        let off = computer.plans[profile.id]?.problem == .signedOut
        let tall = type.isAccessibilitySize
        let arguments = profile.arguments.trimmingCharacters(in: .whitespacesAndNewlines)
        return Button {
            // Another profile starts at its own model; the same keeps what was chosen.
            if !chosen { model.wrappedValue = nil }
            agent.wrappedValue = profile.id
        } label: {
            HStack(spacing: 12) {
                ProfileTile(profile: profile, size: 26 * min(scale, 1.5)).opacity(off ? 0.5 : 1)
                VStack(alignment: .leading, spacing: 2) {
                    ViewThatFits(in: .horizontal) {
                        HStack(alignment: .firstTextBaseline, spacing: 7) { names(profile) }
                        VStack(alignment: .leading, spacing: 0) { names(profile) }
                    }
                    .opacity(off ? 0.5 : 1)
                    // The profile's own arguments, which go with every start;
                    // what the one chosen starts with is under the list.
                    if !arguments.isEmpty {
                        Text(verbatim: arguments).font(.system(size: 14 * min(scale, 1.5), design: .monospaced))
                            .foregroundStyle(Ink.secondary).lineLimit(1)
                    }
                    if tall { share(profile, left) }
                }
                Spacer(minLength: 8)
                if !tall { share(profile, left) }
                check(chosen)
            }
            .padding(.vertical, tall ? 6 : 0)
            .frame(maxWidth: .infinity, minHeight: 52 * scale, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Text(verbatim: profile.title))
        .accessibilityValue(
            Text(
                verbatim: [
                    ProfileWords.usedUp(computer, profile) ?? PlanWords.row(computer.plans[profile.id])?.words
                        ?? left.spoken, arguments,
                ]
                    .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
        .accessibilityIdentifier("picker-account-" + profile.id)
    }

    private var terminalRow: some View {
        let chosen = profile == nil
        return Button {
            agent.wrappedValue = ""
            model.wrappedValue = nil
        } label: {
            HStack(spacing: 12) {
                AgentTile(agent: nil, size: 26 * min(scale, 1.5))
                Text("Terminal only").font(.system(size: 17 * scale, weight: .medium)).foregroundStyle(.primary)
                Spacer(minLength: 8)
                check(chosen)
            }
            .frame(maxWidth: .infinity, minHeight: 52 * scale, alignment: .leading).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
        .accessibilityIdentifier("picker-terminal")
    }

    @ViewBuilder private func names(_ profile: AgentProfile) -> some View {
        // Whole at the largest sizes, on two lines where one is not enough.
        let lines = type.isAccessibilitySize ? 2 : 1
        Text(verbatim: profile.agentTitle).font(.system(size: 17 * scale, weight: .medium))
            .foregroundStyle(.primary).lineLimit(lines)
        if !profile.account.isEmpty {
            Text(verbatim: profile.account).font(.system(size: 17 * scale)).foregroundStyle(Ink.secondary).lineLimit(lines)
        }
    }

    /// What its plan has left; used up, until when and what starts instead.
    @ViewBuilder private func share(_ profile: AgentProfile, _ left: PlanLeft) -> some View {
        if let out = ProfileWords.usedUp(computer, profile) {
            Text(verbatim: out).font(.subheadline).foregroundStyle(Ink.failed).lineLimit(2)
                .multilineTextAlignment(.trailing)
        } else {
            PlanShare(left: left, window: computer.plans[profile.id]?.shown?.kind)
        }
    }

    private func check(_ chosen: Bool) -> some View {
        Image(systemName: "checkmark").font(.system(size: 16 * min(scale, 1.5), weight: .semibold))
            .foregroundStyle(Ink.working).opacity(chosen ? 1 : 0).frame(width: 22)
            .accessibilityHidden(true)
    }

    /// The chosen profile's windows in a line of small meters, or its
    /// problem's sentence.
    @ViewBuilder private func foot(_ profile: AgentProfile) -> some View {
        let reading = computer.plans[profile.id]
        if PlanProblem.sentence(reading, agent: profile.agent) != nil || reading?.windows.isEmpty == false {
            VStack(alignment: .leading, spacing: 0) {
                Rectangle().fill(Ink.rule).frame(height: 1).padding(.top, 16).padding(.bottom, 10)
                PlanMeters(reading: reading, agent: profile.agent).padding(.horizontal, 4)
            }
            .accessibilityElement(children: .contain).accessibilityIdentifier("picker-meters")
        }
    }
}
