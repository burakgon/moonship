import MoonshipBridge
import SwiftUI

/// Which account a chat answers with, and what is left of its plan, in the two menus of a chat.
struct ChatAccount: Equatable {
    /// "Claude Code · Work"; the agent as it is installed has no name, and says who is signed in:
    /// "Claude Code · kim@example.com" (0.55).
    let title: String
    /// A line for each limit, or why nothing is known of it; nil where its agent tells none.
    let left: String?
    let isLow: Bool

    @MainActor init(_ profile: AgentProfile, on host: Computer) {
        let reading = host.plans[profile.id]
        let who = profile.account.isEmpty ? reading?.who ?? "" : ""
        title = who.isEmpty ? profile.title : "\(profile.title) · \(who)"
        isLow = reading?.shown.map { $0.left < 25 } ?? false
        left = ProfileWords.usedUp(host, profile) ?? Self.words(reading, of: profile.agent)
    }

    /// The account of this chat, where its computer tells its accounts.
    @MainActor init?(_ feed: ChatFeed, on host: Computer, in terminal: Terminal) {
        let id = feed.account(on: host, in: terminal)
        guard let profile = host.agentProfiles?.first(where: { $0.id == id }) else { return nil }
        self.init(profile, on: host)
    }

    /// "5 hours 62% left" and "Week 40% left", a line each. A menu's row has three: where a plan has
    /// more limits, those with the least left.
    static func words(_ reading: PlanReading?, of agent: String, bundle: Bundle = .main) -> String? {
        if let problem = PlanProblem.sentence(reading, agent: agent) { return problem }
        guard let windows = reading?.windows, !windows.isEmpty else { return nil }
        let least = windows.indices.sorted { (windows[$0].left, $0) < (windows[$1].left, $1) }.prefix(3)
        return least.sorted().map { PlanWords.words(windows[$0], bundle: bundle).words }.joined(separator: "\n")
    }
}

/// Its row in a menu: a press shows the plans, with when each begins anew.
struct ChatAccountItem: View {
    let account: ChatAccount
    let feed: ChatFeed

    var body: some View {
        Button {
            feed.sheet = .usage
        } label: {
            Text(verbatim: account.title)
            if let left = account.left { Text(verbatim: left) }
            Image(systemName: account.isLow ? "gauge.with.dots.needle.0percent" : "gauge.with.dots.needle.33percent")
        }
    }
}

/// Its plan is read as the chat comes in sight and again as each turn ends: the computer asks the service
/// at most once in five minutes.
struct ChatPlanRead: ViewModifier {
    let host: Computer
    let feed: ChatFeed
    let account: String?

    func body(content: Content) -> some View {
        content.task(id: Asked(account: account, turn: feed.lastWholeTurn, online: host.canInteract)) {
            if let account, host.canInteract { await host.readPlan(account) }
        }
    }

    private struct Asked: Equatable {
        let account: String?
        let turn: String?
        let online: Bool
    }
}
