import MoonshipBridge
import SwiftUI
import UIKit

/// "+" in the session's bar (0.33), one menu of the system's: each account
/// of each agent with what its plan has left, started at once as the phone
/// keeps it, a chat or in a Terminal; then a Terminal and the Browser; then
/// a start asked first, in the sheet, and a conversation resumed. A
/// computer without Moonship has Terminals only: "+" opens one.
struct NewTabMenu: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    /// How agents open from here, remembered on this phone; the sheet sets it.
    @AppStorage(StartForm.key) private var chat = true

    var body: some View {
        Group {
            if host.profile.mode == .moonship {
                Menu {
                    items
                } label: {
                    Label("New Tab", systemImage: "plus")
                }
            } else {
                Button("New Tab", systemImage: "plus") { fleet.newTerminal(on: host) }
            }
        }
        .disabled(!host.canInteract || host.comes(in: host.selected))
        .accessibilityIdentifier("workspace-new-tab")
        .task(id: host.canInteract) {
            // Read before the menu opens: a menu shows what it was built with.
            guard host.canInteract, host.profile.mode == .moonship else { return }
            async let profiles: Void = host.readProfiles()
            async let plans: Void = host.readPlans()
            async let devices: Void = host.lookForDevices()
            _ = await (profiles, plans, devices)
            await withDiscardingTaskGroup { group in
                for agent in Set((host.agentProfiles ?? []).filter { !$0.model.isEmpty }.map(\.agent)) {
                    group.addTask { await host.readModels(agent) }
                }
            }
        }
    }

    @ViewBuilder private var items: some View {
        Section {
            if let profiles = host.agentProfiles {
                ForEach(profiles.filter { !$0.hidden }) { profile($0) }
            } else {
                ForEach(host.installedAgents, id: \.self) { agent in
                    Button {
                        host.openAgent(words: AgentStarts.earlier(agent, chat: chat, canChat: host.canChat(agent)))
                    } label: {
                        Label {
                            Text(verbatim: AgentName.title(agent))
                        } icon: {
                            mark(agent)
                        }
                    }
                    .accessibilityIdentifier("new-tab-agent-" + agent)
                }
            }
        }
        Section {
            Button("Terminal", systemImage: "apple.terminal") { fleet.newTerminal(on: host) }
                .accessibilityIdentifier("new-tab-terminal")
            Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
                .accessibilityIdentifier("new-tab-browser")
            DevicesItem(host: host)
        }
        Section {
            if host.opensAgents {
                Button("Open with Options…", systemImage: "slider.horizontal.3") { fleet.panel = .options(host.id) }
                    .accessibilityIdentifier("new-tab-with-options")
            }
            if host.resumes {
                Button("Resume a Conversation…", systemImage: "clock.arrow.circlepath") {
                    fleet.panel = .resume(host.id)
                }
                .accessibilityIdentifier("new-tab-resume")
            }
        }
    }

    /// An account: the agent's name and mark, under it the account's name
    /// and what its plan has left, used up, or that it is signed out.
    private func profile(_ profile: AgentProfile) -> some View {
        let plan = host.plans[profile.id]
        let left =
            plan?.problem == .signedOut
            ? String(localized: "Not signed in")
            : ProfileWords.usedUp(host, profile) ?? PlanWords.row(plan)?.words
        let detail = [profile.account, left ?? ""].filter { !$0.isEmpty }.joined(separator: " · ")
        return Button {
            fleet.openTab(profile, on: host)
        } label: {
            Label {
                Text(verbatim: profile.agentTitle)
            } icon: {
                mark(profile.agent)
            }
            if !detail.isEmpty { Text(verbatim: detail) }
        }
        .accessibilityIdentifier("new-tab-profile-" + profile.id)
    }

    /// The agent's maker's mark, in the menu's ink; its first letter's
    /// circle where the app has none.
    private func mark(_ agent: String) -> Image {
        let asset = "agent-" + (agent == "agy" ? "antigravity" : agent)
        if UIImage(named: asset) != nil { return Image(asset).renderingMode(.template) }
        let first = agent.first.map { String($0).lowercased() } ?? ""
        return Image(systemName: first.isEmpty ? "sparkle" : first + ".circle")
    }
}

extension Computer {
    /// There is an agent to open here, with a profile or as it is installed.
    var opensAgents: Bool { agentProfiles.map { $0.contains { !$0.hidden } } ?? !installedAgents.isEmpty }
    /// An agent is there at all.
    var hasAgents: Bool { agentProfiles.map { !$0.isEmpty } ?? !installedAgents.isEmpty }

    /// Waits, a moment at most, until a tab just opened can be shown as what
    /// it is: the computer has told of it, and a chat is there with what was
    /// said in it. In front before that, it is an empty Terminal for a blink.
    /// Where something runs before the chat, a project's setup, that shows.
    func awaitOpened(_ id: TerminalID, chat: Bool) async {
        let limit = ContinuousClock.now + .milliseconds(1500)
        while canInteract, ContinuousClock.now < limit, !canShow(id, chat: chat) {
            try? await Task.sleep(for: .milliseconds(30))
        }
    }

    /// The same for what a request to open `words` made: a chat waits.
    func awaitOpened(_ reply: Reply, of words: [String]) async {
        guard case .opened(let id) = reply, words.first?.hasPrefix("chat:") == true else { return }
        await awaitOpened(id, chat: true)
    }

    /// The tab is listed, and a chat's words are here to show.
    func canShow(_ id: TerminalID, chat: Bool) -> Bool {
        guard let terminal = terminals[id], layout.ordered.contains(id) else { return false }
        guard chat else { return true }
        guard terminal.chatID != nil else { return false }
        let feed = terminal.chatFeed()
        feed.attach(bridge)
        return feed.ready
    }
}

/// Whether agents start as a chat or in a Terminal from this phone: one
/// choice, for "+" and for new work, on every computer.
enum StartForm {
    static let key = "new-tab-chat"

    static var chats: Bool {
        get { UserDefaults.standard.object(forKey: key) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: key) }
    }

    /// New work kept a choice of its own before, for each computer. A
    /// Terminal chosen there goes on where "+" was never asked.
    static func settle() {
        let kept = UserDefaults.standard
        let old = kept.dictionaryRepresentation().keys.filter { $0.hasPrefix("workspace-chat-") }
        if kept.object(forKey: key) == nil, old.contains(where: { kept.object(forKey: $0) as? Bool == false }) {
            chats = false
        }
        for key in old { kept.removeObject(forKey: key) }
    }
}

/// What is chosen in "Open with Options…". It is the window's, so that it
/// stays over the app lock, and each sheet that is opened has one of its own:
/// by it an answer that comes late knows the sheet that asked.
@MainActor @Observable
final class TabChoice {
    /// The agent, a profile's id where the computer has them; nil until one
    /// is chosen: the default of the project or of the computer.
    var agent: String?
    var model: ModelSelection?
    var chat: Bool?
    /// The computer was asked and has not answered.
    var sending = false
    /// Why it did not open, in the computer's words.
    var refusal: String?
}

extension Fleet {
    /// Starts an account in a new tab of the workspace in front: the one
    /// that was pressed, or the one its row names in its place while its
    /// plan is used up, which the tab says once.
    func openTab(_ profile: AgentProfile, on host: Computer) {
        let other = host.standIn(for: profile)
        let starts = other?.profile ?? profile
        let words = AgentStarts.press(starts, chat: StartForm.chats, canChat: host.canChat(starts.agent))
        host.openAgent(words: words) { [weak self] terminal in
            if let other { self?.say(other.words, in: terminal) }
        }
    }

    /// The sheet with this choice stands, or waits behind the app lock.
    func stands(_ choice: TabChoice, on host: Computer) -> Bool {
        choice === forms.tab && stands(.options(host.id))
    }

    /// The tab asked for there is open: it comes in front, and the sheet
    /// closes. Put away meanwhile, it opens beside the tab in front.
    func opened(_ reply: Reply, by choice: TabChoice, on host: Computer) {
        guard stands(choice, on: host) else { return }
        if case .opened(let id) = reply { host.selectOpened(id) }
        close(.options(host.id))
    }
}

/// "Open with Options…": one new tab, with who works in it, on which model
/// and at what effort, as a chat or in a Terminal, and what the plan of the
/// account has left. It opens on the default of the project, else of the
/// computer; what is chosen is this tab's own, and the profile stays as it
/// is.
struct OptionsSheet: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    /// How agents open from here, remembered on this phone.
    @AppStorage(StartForm.key) private var chats = true
    private var choice: TabChoice { fleet.forms.tab }

    private var profiles: [AgentProfile] {
        (host.agentProfiles ?? []).filter { !$0.hidden || $0.id == choice.agent }
    }
    private var agents: [MenuChoice] {
        host.agentProfiles == nil
            ? host.installedAgents.map { MenuChoice(id: $0, title: AgentName.title($0)) }
            : profiles.map { MenuChoice(id: $0.id, title: $0.title) }
    }
    private var agent: String {
        let last = host.lastStarted(in: host.selectedTerminal?.workspaceFolder).profile
        let wanted = [choice.agent, last].compactMap { $0 }
        return wanted.first { id in agents.contains { $0.id == id } } ?? agents.first?.id ?? ""
    }
    private var profile: AgentProfile? { profiles.first { $0.id == agent } }
    private var program: String { profile?.agent ?? agent }
    private var asChat: Bool { host.canChat(program) && (choice.chat ?? chats) }

    var body: some View {
        Form {
            if let refusal = choice.refusal {
                // The computer's refusal, in its words: the sheet stays.
                Section {
                    Label {
                        Text(verbatim: refusal).foregroundStyle(.primary)
                    } icon: {
                        StatusGlyph(state: .failed, size: 20)
                    }
                    .font(.subheadline).accessibilityIdentifier("new-tab-refusal")
                }
            }
            Section {
                Picker("Agent", selection: Binding(get: { agent }, set: { pick($0) })) {
                    ForEach(agents) { Text(verbatim: $0.title).tag($0.id) }
                }
                .accessibilityIdentifier("new-tab-agent")
                if let profile { starts(profile) }
                if host.canChat(program) {
                    Picker("Form", selection: Binding(get: { asChat }, set: { choice.chat = $0 })) {
                        Text("Chat").tag(true)
                        Text("Terminal").tag(false)
                    }
                    .accessibilityIdentifier("new-tab-open-as")
                }
            } footer: {
                if let profile, !arguments(profile).isEmpty {
                    Text("Arguments are the profile’s. Change them in Agents, on a computer.")
                        .foregroundStyle(Ink.secondary)
                }
            }
            if let profile { plan(profile) }
        }
        .modifier(ChoiceStyle())
        .labeledContentStyle(ValueRow())
        .tint(.primary)
        .disabled(choice.sending)
        .navigationTitle("New Tab").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", systemImage: "xmark") { fleet.panel = nil }.keyboardShortcut(.cancelAction)
                    .tint(.primary)
            }
            ToolbarItem(placement: .confirmationAction) {
                Button(action: open) {
                    if choice.sending { ProgressView() } else { Label("Open", systemImage: "checkmark") }
                }
                .tint(Brand.blue).keyboardShortcut(.defaultAction)
                .disabled(choice.sending || !host.canInteract || agent.isEmpty)
                .accessibilityIdentifier("new-tab-start")
            }
        }
        .task(id: host.canInteract) {
            // Asked while it is seen: a file changed by hand, and what each plan has left.
            async let profiles: Void = host.readProfiles()
            async let plans: Void = host.readPlans()
            _ = await (profiles, plans)
        }
        .task(id: program) { if profile != nil { await host.readModels(program) } }
        // What is started elsewhere meanwhile chooses nothing here.
        .onChange(of: agent, initial: true) { if choice.agent == nil, !agent.isEmpty { choice.agent = agent } }
    }

    /// Another agent starts with its own model, and a refusal was of the one before.
    private func pick(_ id: String) {
        guard id != agent else { return }
        choice.agent = id
        choice.model = nil
        choice.refusal = nil
    }

    private func arguments(_ profile: AgentProfile) -> String {
        profile.arguments.trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// The model and the effort, where the agent has them to choose, and
    /// the profile's own arguments, which go with every start.
    @ViewBuilder private func starts(_ profile: AgentProfile) -> some View {
        let choices = ProfileChoices(profile: profile, list: host.models(of: profile.agent))
        let now = choice.model ?? AgentStarts.own(profile, models: true)
        if choices.hasModels || !profile.model.isEmpty {
            Picker(
                "Model",
                selection: Binding(
                    get: { now.id },
                    set: {
                        choice.model = choices.choosing($0, after: now)
                        choice.refusal = nil
                    })
            ) {
                ForEach(choices.modelItems(now)) { Text(verbatim: $0.title).tag($0.id) }
            }
            .accessibilityIdentifier("new-tab-model")
            let efforts = choices.effortItems(now)
            if !efforts.isEmpty {
                Picker(
                    "Effort",
                    selection: Binding(
                        get: { now.effort },
                        set: {
                            choice.model = ModelSelection(id: now.id, effort: $0)
                            choice.refusal = nil
                        })
                ) {
                    ForEach(efforts) { Text(verbatim: $0.title).tag($0.id) }
                }
                .accessibilityIdentifier("new-tab-effort")
            }
        }
        if !arguments(profile).isEmpty { ArgumentsRow(line: arguments(profile)) }
    }

    /// What the plan has left, a line for each window; when one starts anew
    /// where little is left of it. One that tells none says why.
    @ViewBuilder private func plan(_ profile: AgentProfile) -> some View {
        let reading = host.plans[profile.id]
        if let sentence = PlanProblem.sentence(reading, agent: profile.agent) {
            Section { Text(verbatim: sentence).foregroundStyle(Ink.secondary) }.accessibilityIdentifier("new-tab-plan")
        } else if let reading, reading.problem == nil, !reading.windows.isEmpty {
            Section {
                ForEach(Array(reading.windows.enumerated()), id: \.offset) { _, window in
                    LabeledContent {
                        Text(verbatim: Self.left(window, now: host.clockNow))
                            .foregroundStyle(PlanWords.ink(window).words)
                    } label: {
                        Text(verbatim: PlanWords.name(window))
                    }
                }
            } footer: {
                // Used up, and another account goes on in its place.
                if let other = host.standIn(for: profile)?.profile {
                    Text("\(other.title) starts instead while the plan is used up.").foregroundStyle(Ink.secondary)
                }
            }
            .accessibilityIdentifier("new-tab-plan")
        }
    }

    /// "62% left"; where little is, "10% left · renews 14:30".
    nonisolated static func left(
        _ window: PlanWindow, now: UInt64, zone: TimeZone = .current, bundle: Bundle = .main
    ) -> String {
        guard PlanWords.ink(window) != .second else { return String(localized: "\(window.left)% left", bundle: bundle) }
        return PlanWords.left(window, now: Date(timeIntervalSince1970: TimeInterval(now)), zone: zone, bundle: bundle)
    }

    /// What the computer is asked to open. `other`: the account that stands
    /// in for a used-up one. What was chosen goes along where it is of the
    /// same agent, and it is a chat where its own can be one.
    private func words(_ other: AgentProfile?) -> [String] {
        guard let profile else { return AgentStarts.earlier(agent, chat: asChat, canChat: host.canChat(agent)) }
        let starts = other ?? profile
        let models = ProfileChoices(profile: starts, list: host.models(of: starts.agent)).hasModels
        let chosen = starts.agent == profile.agent ? choice.model : nil
        return AgentStarts.options(
            starts, chat: host.canChat(starts.agent) && (choice.chat ?? chats),
            chosen: chosen ?? AgentStarts.own(starts, models: models), models: models)
    }

    private func open() {
        let choice = self.choice
        guard !choice.sending, host.canInteract, !agent.isEmpty else { return }
        let other = profile.flatMap { host.standIn(for: $0) }
        let words = words(other?.profile)
        if let chat = choice.chat, host.canChat(program) { chats = chat }
        let asked = host.opening(words)
        choice.sending = true
        choice.refusal = nil
        Task {
            do {
                let reply = try await host.request(asked)
                host.projects.refresh(on: host)
                await host.awaitOpened(reply, of: words)
                fleet.opened(reply, by: choice, on: host)
                if let other, case .opened(let id) = reply, let terminal = host.terminals[id] {
                    fleet.say(other.words, in: terminal)
                }
            } catch {
                let said = ChatWords.local((error as? LocalizedError)?.errorDescription ?? error.localizedDescription)
                choice.refusal = said
                choice.sending = false
                // Put away meanwhile, the window says it.
                if !fleet.stands(choice, on: host), host.online { host.notice = said }
            }
        }
    }
}

/// A choice stands beside its name and opens a menu; at the largest sizes it
/// has a page of its own, where every name stands whole.
private struct ChoiceStyle: ViewModifier {
    @Environment(\.dynamicTypeSize) private var type

    func body(content: Content) -> some View {
        if type.isAccessibilitySize { content.pickerStyle(.navigationLink) } else { content.pickerStyle(.menu) }
    }
}
