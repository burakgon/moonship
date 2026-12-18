import MoonshipBridge
import SwiftUI

/// Which account a chat runs in, and the chat's own options.
enum ChatStart {
    /// The agent of a chat by the name the chat goes by: Antigravity's
    /// program is agy.
    static func agent(_ chatName: String) -> String { chatName == "antigravity" ? "agy" : chatName }

    /// The profile a chat's Terminal runs in: the one the Sidebar names for
    /// it, else the agent's own.
    static func account(_ named: String?, agent: String) -> String {
        named.flatMap { $0.isEmpty ? nil : $0 } ?? agent
    }

    /// An option of the chat's own, by its id: model, effort, mode.
    static func option(_ state: ChatState?, _ id: String) -> ChatValue? {
        state?["options"]?.array?.first { $0["id"]?.string == id }
    }

    /// The choices of an option, as the chat names them.
    static func choices(_ option: ChatValue?) -> [MenuChoice] {
        (option?["choices"]?.array ?? []).compactMap { choice in
            choice["id"]?.string.map { MenuChoice(id: $0, title: ChatWords.local(choice["name"]?.string ?? $0)) }
        }
    }
}

/// The third form of the picker, from a chat's chip: the account as its
/// heading, then what it starts with by the chat's own options, and its
/// plan. No list of accounts: a conversation stays with its account. No
/// arguments.
struct ChatStartsWith: View {
    let host: Computer
    let feed: ChatFeed
    /// claude, codex, agy.
    let agent: String
    /// The profile the chat runs in.
    let account: String
    @Environment(\.dismiss) private var dismiss
    @Environment(\.theme) private var theme
    @State private var height: CGFloat = 0

    private var profile: AgentProfile? { host.agentProfiles?.first { $0.id == account } }

    var body: some View {
        let model = ChatStart.option(feed.state, "model")
        let effort = ChatStart.option(feed.state, "effort")
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    if model != nil || effort != nil {
                        StartsWithRows(
                            models: ChatStart.choices(model),
                            model: choosing("model", model),
                            modelValue: shown(model),
                            efforts: effort == nil ? [] : ChatStart.choices(effort),
                            effort: choosing("effort", effort),
                            effortValue: shown(effort),
                            modelLocked: model?["locked"]?.bool == true || model == nil,
                            effortLocked: effort?["locked"]?.bool == true,
                            identifiers: ("chat-start-model", "chat-start-effort"))
                    }
                    if host.agentProfiles != nil {
                        PlanSection(reading: host.plans[account], agent: agent, now: host.clockNow)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(.horizontal, 20).padding(.bottom, 16)
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            .background(theme.raisedSheet)
            .navigationTitle(Text(verbatim: profile?.title ?? AgentName.title(agent))).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1) }
                ToolbarItem(placement: .topBarLeading) { AccountHead(agent: agent, account: profile?.account ?? "") }
                    .sharedBackgroundVisibility(.hidden)
                ToolbarItem(placement: .confirmationAction) {
                    Button("Done") { dismiss() }.fontWeight(.semibold).tint(Ink.working).accessibilityIdentifier("chat-start-done")
                }
            }
        }
        .presentationDetents(SheetFit.detents(height))
        .presentationDragIndicator(.visible)
        .presentationBackground(theme.raisedSheet)
        .tint(.primary)
        .task {
            if host.agentProfiles != nil, !account.isEmpty { await host.readPlan(account) }
        }
    }

    /// What an option says now: its own words, or Default where it is the
    /// agent's own.
    private func shown(_ option: ChatValue?) -> String {
        let words = option.flatMap { $0["shown"]?.string ?? $0["value"]?.string } ?? ""
        return words.isEmpty ? String(localized: "Default") : ChatWords.local(words)
    }

    /// A choice goes to the chat at once, as the app's sheet of options sends
    /// it; the row shows it once the chat says so.
    private func choosing(_ id: String, _ option: ChatValue?) -> Binding<String> {
        Binding(
            get: { option?["value"]?.string ?? "" },
            set: { value in
                guard option?["locked"]?.bool != true else { return }
                Task { try? await feed.session.request(["do": "option", "id": id, "value": value]) }
            })
    }
}
