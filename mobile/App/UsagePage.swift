import MoonshipBridge
import SwiftUI

/// What Usage shows of a computer's accounts.
enum UsageList {
    /// One profile for each plan reading: two that sign in with one folder
    /// are one reading, named by the profile the other reads as.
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

    /// When the oldest of the readings shown was read: the age that is said
    /// is never younger than any of them.
    static func read(_ shown: [AgentProfile], plans: [String: PlanReading]) -> UInt64? {
        shown.compactMap { plans[$0.id]?.read }.min()
    }
}

/// Usage: what each window of every account's plan has left, on every
/// computer that runs Moonship.
struct UsagePage: View {
    @Environment(Fleet.self) private var fleet
    @State private var asked = Set<UUID>()

    private var hosts: [Computer] { fleet.moonships }
    private var lone: Computer? { hosts.count == 1 ? hosts.first : nil }

    var body: some View {
        @Bindable var place = fleet.morePlace
        Form {
            ForEach(hosts) { host in
                UsageRows(
                    host: host, name: lone == nil ? fleet.computerName(host) : nil, asked: asked.contains(host.id))
            }
        }
        .accessibilityIdentifier("usage-page")
        .overlay {
            if hosts.isEmpty {
                CardsGround()
                ContentUnavailableView(
                    "No accounts", systemImage: MoreRow.usage.symbol,
                    description: Text("These come from computers that run Moonship.").foregroundStyle(Ink.secondary))
            } else if let lone, UsageStand(lone, asked: true) == .away {
                CardsGround()
                // The way to reach it is at the foot.
                if !lone.returns {
                    ContentUnavailableView("\(fleet.computerName(lone)) is not connected", systemImage: "wifi.slash")
                }
            }
        }
        .pageFoot(cards: true) { PlaceFoot(lone: lone, said: $place.said) }
        .navigationTitle("Usage").navigationBarTitleDisplayMode(.inline)
        .barSubtitle(PlaceFoot.subtitle(lone))
        .modifier(ReadsPlans(hosts: hosts, asked: $asked))
    }
}

/// The same of one computer, over what asked for it.
struct UsageSheet: View {
    let host: Computer
    let name: String
    @State private var asked = Set<UUID>()
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            Form { UsageRows(host: host, asked: !asked.isEmpty) { dismiss() } }
                .navigationTitle("Usage").navigationBarTitleDisplayMode(.inline)
                .barSubtitle(name)
                .closesSheet()
        }
        .modifier(ReadsPlans(hosts: [host], asked: $asked))
        .fittedSheet()
        .presentationDragIndicator(.visible)
        .accessibilityIdentifier("usage-sheet")
    }
}

/// Reads what the plans have left when the page comes, when a computer is
/// reached, and every five minutes while it is seen; drawn down, it has the
/// computers ask anew.
private struct ReadsPlans: ViewModifier {
    let hosts: [Computer]
    /// Those that were asked: what they did not tell by then, they did not answer.
    @Binding var asked: Set<UUID>
    @Environment(\.scenePhase) private var phase

    private struct Asking: Equatable {
        let seen: Bool
        let hosts: [UUID]
    }

    /// Those whose accounts are known: only then is there what to ask.
    private var able: [Computer] { hosts.filter { $0.canInteract && $0.agentProfiles != nil } }

    func body(content: Content) -> some View {
        content
            .refreshable { await read(fresh: true) }
            .task(id: Asking(seen: phase == .active, hosts: able.map(\.id))) {
                guard phase == .active else { return }
                while !Task.isCancelled {
                    await read()
                    try? await Task.sleep(for: .seconds(300))
                }
            }
    }

    private func read(fresh: Bool = false) async {
        let able = able
        await withDiscardingTaskGroup { group in
            for host in able { group.addTask { await host.readPlans(fresh: fresh) } }
        }
        if !Task.isCancelled { asked.formUnion(able.map(\.id)) }
    }
}

/// What a computer has to show of its accounts' plans.
enum UsageStand: Equatable {
    case some
    /// Nothing there tells what it has left.
    case none
    case asking, away
    /// Its Moonship is of before the accounts.
    case older
    /// It did not answer, with why where that is known.
    case failed(String?)

    @MainActor init(_ host: Computer, asked: Bool) {
        let profiles = host.projects.known
        if !UsageList.shown(profiles, plans: host.plans).isEmpty {
            self = .some
        } else if !host.online {
            self = .away
        } else if host.projects.catalog == nil {
            self = host.projects.older ? .older : host.projects.failure.map { .failed($0) } ?? .asking
        } else if host.agentProfiles == nil {
            self = .older
        } else if UsageList.readings(profiles).contains(where: { host.plans[$0.id] == nil }) {
            self = asked && host.askingPlans.isEmpty ? .failed(nil) : .asking
        } else {
            self = .none
        }
    }
}

/// A computer's accounts, a card for each: what it is on top of it, and a
/// meter for every window of its plan.
private struct UsageRows: View {
    let host: Computer
    /// The computer's, where several are on the page.
    var name: String?
    let asked: Bool
    /// Closes the sheet it is in, where another page is opened from it.
    var leaves: (() -> Void)?
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let profiles = host.projects.known
        let shown = UsageList.shown(profiles, plans: host.plans)
        switch UsageStand(host, asked: asked) {
        case .some:
            away
            ForEach(shown) { profile in
                Section {
                    ForEach(Array((host.plans[profile.id]?.windows ?? []).enumerated()), id: \.offset) { _, window in
                        // Its tick goes on with the time while the page is read.
                        TimelineView(.everyMinute) { _ in
                            LimitMeter(line: LimitLine(window, now: host.clockNow, ending: true))
                        }
                    }
                } header: {
                    AccountTitle(
                        profile: profile, who: host.plans[profile.id]?.who ?? "",
                        plan: host.plans[profile.id]?.plan ?? "", computer: name)
                        .accessibilityIdentifier("usage-" + profile.id)
                } footer: {
                    if profile.id == shown.last?.id { foot(shown, profiles) }
                }
            }
        case .away: away
        case .none:
            let said = UsageList.leftOut(profiles, plans: host.plans)
            sentence(said.isEmpty ? Text("No account there tells what its plan has left.") : Text(verbatim: said))
        case .asking:
            Section {
                ProgressView().frame(maxWidth: .infinity)
            } header: {
                title
            }
        case .older:
            Section {
                UpdateLine(
                    words: Text("Update Moonship there to see what its agents’ plans have left."), host: host,
                    leaves: leaves)
            } header: {
                title
            }
        case .failed(let why):
            plane(
                NetLine(
                    .failed, text: why.map { Text(verbatim: $0) } ?? Text("\(fleet.computerName(host)) did not answer"),
                    actionTitle: Text("Try Again"), actionID: "usage-again"
                ) {
                    if why != nil { host.projects.retry(on: host) }
                    Task { await host.readPlans(fresh: true) }
                })
        }
    }

    @ViewBuilder private var title: some View {
        if let name { SectionTitle(Text(verbatim: name)) }
    }

    private func sentence(_ words: Text) -> some View {
        Section {
            words.foregroundStyle(Ink.secondary)
        } header: {
            title
        }
    }

    /// Said of each only where several are on the page.
    @ViewBuilder private var away: some View {
        if name != nil, let line = fleet.moonships.awayLine(of: host) { plane(line) }
    }

    /// A line on a ground of its own, as wide as the cards.
    private func plane(_ line: some View) -> some View {
        Section { line.listRowInsets(EdgeInsets()).listRowBackground(Color.clear) }
    }

    /// How old the readings are, and the accounts that have none, with why.
    private func foot(_ shown: [AgentProfile], _ profiles: [AgentProfile]) -> some View {
        let said = UsageList.leftOut(profiles, plans: host.plans)
        return VStack(alignment: .leading, spacing: 2) {
            if let read = UsageList.read(shown, plans: host.plans) {
                TimelineView(.everyMinute) { _ in
                    Text("Last read: \(ReadingAge.words(read: read, now: host.clockNow))")
                        .accessibilityIdentifier("usage-age")
                }
            }
            if !said.isEmpty { Text(verbatim: said).accessibilityIdentifier("usage-left-out") }
        }
        .foregroundStyle(Ink.secondary)
    }
}

/// An account, over its card: the agent's sign and name, whose account it is
/// with its plan, and where it is, if that is not said by the page.
private struct AccountTitle: View {
    let profile: AgentProfile
    /// Who is signed in there, whatever the account is called.
    let who: String
    let plan: String
    let computer: String?
    @ScaledMetric(relativeTo: .subheadline) private var mark: CGFloat = 15

    var body: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 8) {
                agent
                facts
                if computer != nil {
                    Spacer(minLength: 4)
                    place
                }
            }
            .lineLimit(1)
            VStack(alignment: .leading, spacing: 2) {
                agent
                facts
                place
            }
        }
        .font(.subheadline).foregroundStyle(Ink.secondary).textCase(nil)
        .accessibilityElement(children: .combine).accessibilityAddTraits(.isHeader)
    }

    private var agent: some View {
        HStack(spacing: 8) {
            ListMark(program: profile.agent, size: min(mark, 26))
            Text(verbatim: AgentName.title(profile.agent)).fontWeight(.semibold)
        }
        .foregroundStyle(Color.primary)
    }

    @ViewBuilder private var facts: some View {
        let words = [profile.account, who, plan].filter { !$0.isEmpty }.joined(separator: " · ")
        if !words.isEmpty { Text(verbatim: words) }
    }

    @ViewBuilder private var place: some View {
        if let computer { Text(verbatim: computer) }
    }
}

/// A window of a plan: its name and what is left of it, the bar of that, and
/// when it starts anew.
private struct LimitMeter: View {
    let line: LimitLine

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            ViewThatFits(in: .horizontal) {
                HStack(alignment: .firstTextBaseline) {
                    Text(verbatim: line.name)
                    Spacer(minLength: Measure.gap)
                    left
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: line.name)
                    left
                }
            }
            LimitBar(line: line, height: 4, fill: line.ink == .second ? .primary : nil)
            if !line.resets.isEmpty {
                Text("Renews \(line.resets)").font(.footnote).foregroundStyle(Ink.secondary)
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }

    private var left: some View {
        Text(verbatim: line.left).monospacedDigit().foregroundStyle(
            line.ink == .second ? Color.primary : line.ink.words)
    }
}
