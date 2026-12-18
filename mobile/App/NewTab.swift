import MoonshipBridge
import SwiftUI
import UIKit

/// "+": what a new tab can be on a computer. Each account of each agent,
/// with what a press starts and what its plan has left, started at once by
/// a press or asked first; then a Terminal, Resume… and the Browser.
struct NewTabSheet: View {
    let host: Computer
    /// In a popover from "+", as on an iPad: this wide, never wider than
    /// the column "+" is in.
    let popover: CGFloat?
    /// Puts it away, and then does what was chosen, if anything.
    let close: (_ after: (() -> Void)?) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @ScaledMetric(relativeTo: .body) private var scale: CGFloat = 1
    /// How agents open from here, remembered on this phone.
    @AppStorage("new-tab-chat") private var chat = true
    @State private var path = [String]()
    @State private var height: CGFloat = 0
    /// How tall the page of a start asked first is.
    @State private var asked: CGFloat = 0

    private var size: ListMetrics { ListMetrics(beside: false, scale: scale) }

    var body: some View {
        NavigationStack(path: $path) {
            ScrollView {
                list.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            // Return on a keyboard opens what the project was last started
            // with, as under "+" on the computer: only where the computer
            // says it, also once its list comes after the sheet is up;
            // else the keyboard stays where it is.
            .background {
                ReturnKey(active: path.isEmpty && lastStarted != nil) {
                    if let profile = lastStarted { press(profile) }
                }
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollEdgeEffectHidden(true, for: .all)
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: String.self) { id in
                if let profile = host.agentProfiles?.first(where: { $0.id == id }) {
                    AskedFirst(host: host, profile: profile, listChat: chat, height: $asked) { close(nil) }
                }
            }
            .background(theme.raisedSheet)
        }
        .onChange(of: path) { if path.isEmpty { asked = 0 } }
        .frame(
            width: popover,
            height: popover != nil ? (path.isEmpty ? min(height, 680) : min(max(asked + SheetFit.bar, 320), 680)) : nil)
        .presentationDetents(path.isEmpty ? [.height(max(height + 24, 120))] : SheetFit.detents(asked))
        .presentationDragIndicator(.visible)
        .presentationBackground(theme.raisedSheet)
        .presentationCompactAdaptation(.sheet)
        .tint(.primary)
        .accessibilityIdentifier("new-tab-sheet")
        .task {
            // Asked while it is seen: a file changed by hand, what each plan
            // has left, and what each profile's model is called.
            async let profiles: Void = host.readProfiles()
            async let plans: Void = host.readPlans()
            await withDiscardingTaskGroup { group in
                for agent in Set((host.agentProfiles ?? []).filter { !$0.model.isEmpty }.map(\.agent)) {
                    group.addTask { await host.readModels(agent) }
                }
            }
            _ = await (profiles, plans)
        }
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: 0) {
            if host.profile.mode == .moonship {
                heading
                if let profiles = host.agentProfiles {
                    ForEach(profiles) { row($0) }
                } else {
                    ForEach(host.installedAgents, id: \.self) { agent in
                        plain(
                            "new-tab-agent-" + agent, Text(verbatim: AgentName.title(agent)),
                            sign: AgentTile(agent: agent, size: 30 * size.signs), weight: .medium
                        ) {
                            close(nil)
                            host.openAgent(words: AgentStarts.earlier(agent, chat: chat, canChat: host.canChat(agent)))
                        }
                    }
                }
                Rectangle().fill(Ink.rule).frame(height: 1).padding(.horizontal, 20).padding(.vertical, 6)
            }
            plain("new-tab-terminal", Text("Terminal"), sign: Image(systemName: "apple.terminal")) {
                close(nil)
                fleet.newTerminal(on: host)
            }
            if host.profile.mode == .moonship {
                if host.resumes {
                    plain("new-tab-resume", Text("Resume a conversation…"), sign: Image(systemName: "clock.arrow.circlepath")) {
                        close { fleet.panel = .resume(host.id) }
                    }
                }
                plain("new-tab-browser", Text("Browser"), sign: Image(systemName: "globe")) {
                    close { fleet.panel = .browser(host.id) }
                }
            }
        }
        .padding(.top, popover != nil ? 8 : 14).padding(.bottom, 8)
    }

    /// Agents, and how they open from here where one of them can be a chat.
    private var heading: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                title
                Spacer(minLength: 0)
                if host.chatsFromPlus { form.fixedSize() }
            }
            VStack(alignment: .leading, spacing: 8) {
                title
                if host.chatsFromPlus { form }
            }
        }
        .padding(.horizontal, 20).padding(.bottom, 4)
    }

    private var title: some View {
        Text("Agents").font(.footnote.weight(.semibold)).tracking(0.5).textCase(.uppercase).foregroundStyle(Ink.tertiary)
            .accessibilityAddTraits(.isHeader)
    }

    private var form: some View {
        Picker("Open agents as", selection: $chat) {
            Text("Chat").tag(true)
            Text("Terminal").tag(false)
        }
        .pickerStyle(.segmented)
        .accessibilityLabel("Open agents as").accessibilityIdentifier("new-tab-form")
    }

    /// A row of one line: a sign in the list's column, and its name.
    private func plain(
        _ id: String, _ name: Text, sign: some View, weight: Font.Weight = .regular, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 0) {
                sign.font(.system(size: 17 * size.signs)).foregroundStyle(Ink.secondary)
                    .frame(width: size.column, height: size.mark)
                name.font(.system(size: 17 * scale, weight: weight)).foregroundStyle(.primary)
                    .lineLimit(type.isAccessibilitySize ? 2 : 1).padding(.leading, 14)
                Spacer(minLength: 8)
            }
            .padding(.horizontal, 20).frame(minHeight: 52 * scale).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }

    /// The profile the project in front was last started with, where the
    /// computer says it and it is still there.
    private var lastStarted: AgentProfile? {
        let id = host.lastStarted(in: host.selectedTerminal?.workspaceFolder).profile
        return host.agentProfiles?.first { $0.id == id }
    }

    /// A press on a profile's row: it opens at once, as the control says.
    private func press(_ profile: AgentProfile) {
        close(nil)
        host.openAgent(words: AgentStarts.press(profile, chat: chat, canChat: host.canChat(profile.agent)))
    }

    /// An account: its tile, the agent's name and the account's, under them
    /// what a press starts; at its end what its plan has left, and the
    /// button that asks first. At the largest sizes what is left goes under
    /// the name; the button stays a press of its own.
    private func row(_ profile: AgentProfile) -> some View {
        let words = NewTabRow(profile, plan: host.plans[profile.id], models: host.modelLists[profile.agent])
        let left = host.planLeft(profile)
        let tall = type.isAccessibilitySize
        let off = host.plans[profile.id]?.problem == .signedOut
        return HStack(spacing: 0) {
            Button {
                press(profile)
            } label: {
                HStack(spacing: 14) {
                    AgentTile(agent: profile.agent, size: 30 * size.signs).opacity(off ? 0.5 : 1)
                    VStack(alignment: .leading, spacing: 1) {
                        ViewThatFits(in: .horizontal) {
                            HStack(alignment: .firstTextBaseline, spacing: 7) { names(profile) }
                            VStack(alignment: .leading, spacing: 0) { names(profile) }
                        }
                        .opacity(off ? 0.5 : 1)
                        Text(words.line).font(.system(size: size.line)).foregroundStyle(Ink.secondary)
                            .lineLimit(tall ? 2 : 1).accessibilityIdentifier("new-tab-starts-" + profile.id)
                        if tall { PlanShare(left: left, ring: 18 * size.signs).padding(.top, 4) }
                    }
                    Spacer(minLength: 8)
                    if !tall { PlanShare(left: left, ring: 18 * size.signs) }
                }
                .padding(.leading, 20).padding(.vertical, tall ? 8 : 0)
                .frame(maxWidth: .infinity, minHeight: 60 * scale, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: profile.title))
            .accessibilityValue(
                Text(verbatim: [words.plan == nil ? left.spoken : nil, words.words].compactMap { $0 }.joined(separator: ", ")))
            .accessibilityAddTraits(.isButton)
            .accessibilityIdentifier("new-tab-profile-" + profile.id)
            Button {
                path.append(profile.id)
            } label: {
                Image(systemName: "slider.horizontal.3").font(.system(size: 17 * size.signs))
                    .foregroundStyle(Ink.secondary).frame(width: 44).frame(maxHeight: .infinity).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.leading, 4).padding(.trailing, 10)
            .accessibilityLabel("Options for \(profile.title)")
            .accessibilityIdentifier("new-tab-options-" + profile.id)
        }
        .fixedSize(horizontal: false, vertical: tall)
    }

    /// The agent's name, and the account's after it in the second ink.
    @ViewBuilder private func names(_ profile: AgentProfile) -> some View {
        Text(verbatim: AgentName.title(profile.agent)).font(.system(size: 17 * scale, weight: .medium))
            .foregroundStyle(.primary).lineLimit(1)
        if !profile.account.isEmpty {
            Text(verbatim: profile.account).font(.system(size: 17 * scale)).foregroundStyle(Ink.secondary).lineLimit(1)
        }
    }
}

/// Asked first: one start of a profile with a model and an effort of its
/// own, the profile's arguments, its plan window by window, and Open, as a
/// chat or in a Terminal.
struct AskedFirst: View {
    let host: Computer
    let profile: AgentProfile
    let listChat: Bool
    /// How tall the page is, words and foot, for the sheet to be.
    @Binding var height: CGFloat
    let done: () -> Void
    @Environment(\.theme) private var theme
    @State private var chosen: ModelSelection
    @State private var chat: Bool
    @State private var sending = false
    @State private var refusal: String?
    @State private var words: CGFloat = 0
    @State private var footing: CGFloat = 0

    init(host: Computer, profile: AgentProfile, listChat: Bool, height: Binding<CGFloat>, done: @escaping () -> Void) {
        self.host = host
        self.profile = profile
        self.listChat = listChat
        _height = height
        self.done = done
        _chosen = State(initialValue: AgentStarts.own(profile, models: true))
        _chat = State(initialValue: listChat && host.canChat(profile.agent))
    }

    private var choices: ProfileChoices { ProfileChoices(profile: profile, list: host.models(of: profile.agent)) }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ProfileStartsWith(choices: choices, chosen: $chosen)
                PlanSection(reading: host.plans[profile.id], agent: profile.agent, now: host.clockNow)
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 20).padding(.bottom, 12)
            .onGeometryChange(for: CGFloat.self) { $0.size.height } action: {
                words = $0
                height = words + footing
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        .safeAreaInset(edge: .bottom) { foot }
        .background(theme.raisedSheet)
        .navigationTitle(Text(verbatim: profile.title)).navigationBarTitleDisplayMode(.inline)
        .toolbar {
            // The tile and the names beside the way back, in place of a title in the middle.
            ToolbarItem(placement: .principal) { Color.clear.frame(width: 1, height: 1) }
            ToolbarItem(placement: .topBarLeading) { AccountHead(agent: profile.agent, account: profile.account) }
                .sharedBackgroundVisibility(.hidden)
        }
        .task { await host.readModels(profile.agent) }
        // A refusal is of the start it was given.
        .onChange(of: chosen) { refusal = nil }
    }

    /// Chat or Terminal where the agent can be a chat there, and Open: always
    /// in sight, also with nothing changed.
    private var foot: some View {
        VStack(spacing: 12) {
            // The computer's refusal, in its words: the sheet stays.
            if let refusal {
                Text(verbatim: refusal).font(.footnote).foregroundStyle(Ink.failed)
                    .fixedSize(horizontal: false, vertical: true).frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityIdentifier("new-tab-refusal")
            }
            if host.canChat(profile.agent) {
                Picker("Open as", selection: $chat) {
                    Text("Chat").tag(true)
                    Text("Terminal").tag(false)
                }
                .pickerStyle(.segmented).controlSize(.large)
                .accessibilityIdentifier("new-tab-open-as")
            }
            Button(action: begin) {
                Group {
                    if sending { ProgressView().tint(Ink.buttonLabel) } else { Text("Open") }
                }
                .font(.headline).frame(maxWidth: .infinity, minHeight: 52)
                .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 18))
            }
            .buttonStyle(.plain).disabled(sending || !host.canInteract)
            .accessibilityLabel("Open").accessibilityIdentifier("new-tab-start")
        }
        .padding(.horizontal, 20).padding(.top, 10).padding(.bottom, 10).background(theme.raisedSheet)
        .onGeometryChange(for: CGFloat.self) { $0.size.height } action: {
            footing = $0
            height = words + footing
        }
    }

    private func begin() {
        let words = AgentStarts.options(
            profile, chat: chat && host.canChat(profile.agent), chosen: chosen, models: choices.hasModels)
        let folder = host.selectedTerminal?.workspaceFolder ?? ""
        sending = true
        refusal = nil
        Task {
            do {
                let reply = try await host.request(.open(words, folder))
                // What was chosen is the profile's own from now on.
                host.projects.refresh(on: host)
                if case .opened(let id) = reply { host.selectOpened(id) }
                done()
            } catch {
                let said = (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
                refusal = ChatWords.local(said)
                sending = false
            }
        }
    }
}

/// Return on a hardware keyboard in a sheet that has no field: the sheet's
/// own first responder while it is active, so that the key is the sheet's
/// and not a line in the Terminal under it. It draws nothing.
private struct ReturnKey: UIViewRepresentable {
    let active: Bool
    let press: () -> Void

    func makeUIView(context: Context) -> Catcher { Catcher() }

    func updateUIView(_ view: Catcher, context: Context) {
        view.press = press
        view.active = active
    }

    final class Catcher: UIView {
        var press: () -> Void = {}
        var active = false {
            didSet { if active != oldValue { take() } }
        }

        override var canBecomeFirstResponder: Bool { active }

        override func didMoveToWindow() {
            super.didMoveToWindow()
            take()
        }

        private func take() {
            if active, window != nil, !isFirstResponder {
                becomeFirstResponder()
            } else if !active, isFirstResponder {
                resignFirstResponder()
            }
        }

        override func pressesBegan(_ presses: Set<UIPress>, with event: UIPressesEvent?) {
            let plain = presses.contains { press in
                guard let key = press.key else { return false }
                return [.keyboardReturnOrEnter, .keypadEnter].contains(key.keyCode)
                    && key.modifierFlags.isDisjoint(with: [.command, .shift, .alternate, .control])
            }
            guard active, plain else { return super.pressesBegan(presses, with: event) }
            press()
        }
    }
}
