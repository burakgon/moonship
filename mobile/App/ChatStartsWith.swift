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

    /// What an option is called. Of an agent at work "Thinking" says that it thinks now; here it is how much.
    static func name(_ option: ChatValue) -> String {
        guard option["id"]?.string != "thinking" else {
            return String(localized: "option.thinking", defaultValue: "Thinking", comment: "An option of a chat: whether the agent thinks before it answers")
        }
        return option["name"]?.string.map(ChatWords.local) ?? option["id"]?.string ?? ""
    }

    /// The choices of an option, as the chat names them; the level that holds
    /// while none was chosen says that it is the default (0.54).
    static func choices(_ option: ChatValue?) -> [MenuChoice] {
        let own = option?["own"]?.string
        return (option?["choices"]?.array ?? []).compactMap { choice in
            choice["id"]?.string.map {
                let name = ChatWords.local(choice["name"]?.string ?? $0)
                return MenuChoice(id: $0, title: $0 == own ? String(localized: "\(name) (Default)") : name, why: why(choice))
            }
        }
    }

    /// The choice that holds now: the one chosen, else the agent's own where
    /// it says which that is.
    static func holds(_ option: ChatValue?) -> String {
        option?["value"]?.string.flatMap { $0.isEmpty ? nil : $0 } ?? option?["own"]?.string ?? ""
    }

    /// What an option says now: its own words, or Default where it is the
    /// agent's own.
    static func shown(_ option: ChatValue?) -> String {
        let words = option.flatMap { $0["shown"]?.string ?? $0["value"]?.string } ?? ""
        return words.isEmpty ? String(localized: "Default") : ChatWords.local(words)
    }

    /// Why an option, or one of its choices, cannot be chosen now, where the
    /// chat says it.
    static func why(_ told: ChatValue?) -> String? {
        told?["why"]?.string.flatMap { $0.isEmpty ? nil : ChatWords.sentences($0) }
    }

    /// An option that takes no choice now.
    static func locked(_ option: ChatValue?) -> Bool { option?["locked"]?.bool == true || why(option) != nil }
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
                            modelValue: ChatStart.shown(model),
                            efforts: effort == nil ? [] : ChatStart.choices(effort),
                            effort: choosing("effort", effort),
                            effortValue: ChatStart.shown(effort),
                            modelLocked: ChatStart.locked(model) || model == nil,
                            effortLocked: ChatStart.locked(effort),
                            modelWhy: ChatStart.why(model), effortWhy: ChatStart.why(effort),
                            identifiers: ("chat-start-model", "chat-start-effort"))
                    }
                    ChatSwitches(feed: feed)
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
            .navigationTitle(Text(verbatim: AgentName.title(agent))).navigationBarTitleDisplayMode(.inline)
            .barSubtitle(profile?.account, sheet: true)
            .closesSheet()
        }
        .presentationDetents(SheetFit.detents(height))
        .presentationDragIndicator(.visible)
        .sheetGround(theme.raisedSheet)
        .tint(.primary)
        .task {
            if host.agentProfiles != nil, !account.isEmpty { await host.readPlan(account) }
        }
    }

    /// A choice goes to the chat at once; the row shows it once the chat says
    /// so. Why one was not taken stands over the field.
    func choosing(_ id: String, _ option: ChatValue?) -> Binding<String> {
        Binding(
            get: { ChatStart.holds(option) },
            set: { value in
                guard !ChatStart.locked(option) else { return }
                feed.ask(["do": "option", "id": id, "value": value])
            })
    }
}
