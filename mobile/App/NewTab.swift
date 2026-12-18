import MoonshipBridge
import SwiftUI
import UIKit

/// "+": what a new tab can be on a computer. A Terminal, then each agent as
/// it is set up there, with what its plan has left, started at once by a
/// press or with options of one start; then Resume… and the Browser.
struct NewTabSheet: View {
    let host: Computer
    /// In a popover from "+", as on an iPad: as wide as its words need.
    let popover: Bool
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

    private var size: ListMetrics { ListMetrics(beside: false, scale: scale) }

    var body: some View {
        NavigationStack(path: $path) {
            ScrollView {
                list.onGeometryChange(for: CGFloat.self) { $0.size.height } action: { height = $0 }
            }
            .scrollBounceBehavior(.basedOnSize)
            .scrollEdgeEffectHidden(true, for: .all)
            .toolbar(.hidden, for: .navigationBar)
            .navigationDestination(for: String.self) { id in
                if let profile = host.agentProfiles?.first(where: { $0.id == id }) {
                    NewTabOptions(host: host, profile: profile, listChat: chat) { close(nil) }
                }
            }
            .background(theme.sheet)
        }
        .frame(width: popover ? 400 : nil, height: popover ? (path.isEmpty ? min(height, 680) : 640) : nil)
        .presentationDetents(path.isEmpty ? [.height(max(height + 24, 120))] : [.large])
        .presentationDragIndicator(.visible)
        .presentationBackground(theme.sheet)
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
            plain("new-tab-terminal", Text("Terminal"), sign: Image(systemName: "apple.terminal")) {
                close(nil)
                fleet.newTerminal(on: host)
            }
            if host.profile.mode == .moonship {
                heading
                if let profiles = host.agentProfiles {
                    ForEach(profiles) { row($0) }
                } else {
                    ForEach(host.installedAgents, id: \.self) { agent in
                        plain(
                            "new-tab-agent-" + agent, Text(verbatim: AgentName.title(agent)),
                            sign: ListMark(program: agent, size: size.mark)
                        ) {
                            close(nil)
                            host.openAgent(words: AgentStarts.earlier(agent, chat: chat, canChat: host.canChat(agent)))
                        }
                    }
                }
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
        .padding(.top, popover ? 8 : 18).padding(.bottom, 8)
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
        .padding(.horizontal, 20).padding(.top, 14).padding(.bottom, 4)
    }

    private var title: some View {
        Text("Agents").font(.footnote.weight(.semibold)).foregroundStyle(Ink.secondary)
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
        _ id: String, _ name: Text, sign: some View, action: @escaping () -> Void
    ) -> some View {
        Button(action: action) {
            HStack(spacing: 0) {
                sign.font(.system(size: 17 * size.signs)).foregroundStyle(Ink.secondary)
                    .frame(width: size.column, height: size.mark)
                name.font(.system(size: size.name, weight: .medium)).foregroundStyle(.primary)
                    .lineLimit(type.isAccessibilitySize ? 2 : 1).padding(.leading, size.gap)
                Spacer(minLength: 8)
            }
            .padding(.horizontal, 20).frame(minHeight: 52 * scale).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityIdentifier(id)
    }

    /// A profile: its mark and title, what it starts with and what its plan
    /// has left, and its options at the end. A reading that comes later
    /// moves nothing: the row is as high with words under it as without.
    private func row(_ profile: AgentProfile) -> some View {
        let model = host.startsWith(profile)
        let plan = PlanWords.row(host.plans[profile.id])
        let tall = type.isAccessibilitySize
        let canChat = host.canChat(profile.agent)
        return HStack(spacing: 0) {
            Button {
                close(nil)
                host.openAgent(words: AgentStarts.press(profile, chat: chat, canChat: canChat))
            } label: {
                HStack(spacing: 0) {
                    ListMark(program: profile.agent, size: size.mark).foregroundStyle(Ink.secondary)
                        .frame(width: size.column)
                    VStack(alignment: .leading, spacing: 1) {
                        Text(verbatim: profile.title).font(.system(size: size.name, weight: .medium))
                            .foregroundStyle(.primary).lineLimit(tall ? 2 : 1)
                        let line = Font.system(size: size.line)
                        if tall {
                            // A line each, the plan first: it never gives way.
                            Text(verbatim: plan?.words ?? " ").font(line).foregroundStyle(plan?.ink.color ?? Ink.secondary)
                                .lineLimit(2).fixedSize(horizontal: false, vertical: true)
                            Text(verbatim: model.isEmpty ? " " : model).font(line).foregroundStyle(Ink.secondary)
                                .lineLimit(1)
                        } else {
                            HStack(alignment: .firstTextBaseline, spacing: 8) {
                                Text(verbatim: model.isEmpty ? " " : model).foregroundStyle(Ink.secondary)
                                    .lineLimit(1).layoutPriority(0)
                                Spacer(minLength: 0)
                                if let plan {
                                    Text(verbatim: plan.words).foregroundStyle(plan.ink.color).lineLimit(1)
                                        .fixedSize().layoutPriority(1)
                                }
                            }
                            .font(line)
                        }
                    }
                    .padding(.leading, size.gap)
                }
                .padding(.leading, 20).frame(maxWidth: .infinity, minHeight: 60 * scale, alignment: .leading)
                .contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(Text(verbatim: profile.title))
            .accessibilityValue(Text(verbatim: [model, plan?.words ?? ""].filter { !$0.isEmpty }.joined(separator: ", ")))
            .accessibilityAddTraits(.isButton)
            .accessibilityIdentifier("new-tab-profile-" + profile.id)
            Button {
                path.append(profile.id)
            } label: {
                Image(systemName: "slider.horizontal.3").font(.system(size: 16 * size.signs))
                    .foregroundStyle(Ink.tertiary).frame(width: 44).frame(maxHeight: .infinity).contentShape(.rect)
            }
            .buttonStyle(.plain).padding(.trailing, 8)
            .accessibilityLabel("Options for \(profile.title)")
            .accessibilityIdentifier("new-tab-options-" + profile.id)
        }
        .frame(height: tall ? nil : 60 * scale)
    }
}

/// The options of one start of a profile: its plan window by window, a
/// model and an effort, a chat or a Terminal, and arguments of its own.
struct NewTabOptions: View {
    let host: Computer
    let profile: AgentProfile
    let listChat: Bool
    let done: () -> Void
    @Environment(\.theme) private var theme
    @State private var chosen: ModelSelection
    @State private var chat: Bool
    @State private var arguments = ""
    @State private var sending = false
    @State private var refusal: String?

    init(host: Computer, profile: AgentProfile, listChat: Bool, done: @escaping () -> Void) {
        self.host = host
        self.profile = profile
        self.listChat = listChat
        self.done = done
        _chosen = State(initialValue: AgentStarts.own(profile, models: true))
        _chat = State(initialValue: listChat && host.canChat(profile.agent))
    }

    private var models: [ModelChoice] { host.modelLists[profile.agent] ?? [] }
    private var hasModels: Bool { host.modelLists[profile.agent].map { !$0.isEmpty } ?? true }
    /// The model chosen, as the list has it.
    private var model: ModelChoice? { models.first { $0.id == chosen.id } }
    /// A chat of an agent other than Claude Code takes no arguments.
    private var takesArguments: Bool { !chat || profile.agent == "claude" }

    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                plan
                line("Model") {
                    Picker("Model", selection: modelChoice) {
                        Text("Default").tag("")
                        ForEach(models) { Text(verbatim: $0.title).tag($0.id) }
                        if !profile.model.isEmpty, !models.contains(where: { $0.id == profile.model }) {
                            Text(verbatim: profile.model).tag(profile.model)
                        }
                    }
                    .accessibilityIdentifier("new-tab-model")
                }
                if let model, !model.efforts.isEmpty {
                    line("Effort") {
                        Picker("Effort", selection: $chosen.effort) {
                            Text("Default").tag("")
                            ForEach(model.efforts, id: \.self) { Text(verbatim: EffortWords.name($0)).tag($0) }
                        }
                        .accessibilityIdentifier("new-tab-effort")
                    }
                }
                if host.canChat(profile.agent) {
                    line("Open as") {
                        Picker("Open as", selection: $chat) {
                            Text("Chat").tag(true)
                            Text("Terminal").tag(false)
                        }
                        .pickerStyle(.segmented)
                        .accessibilityIdentifier("new-tab-open-as")
                    }
                }
                field
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.bottom, 12)
        }
        .scrollBounceBehavior(.basedOnSize)
        .safeAreaInset(edge: .bottom) { start }
        .background(theme.sheet)
        .navigationTitle(Text(verbatim: profile.title)).navigationBarTitleDisplayMode(.inline)
        .task { await host.readModels(profile.agent) }
        // A refusal is of the words it was given.
        .onChange(of: arguments) { refusal = nil }
    }

    /// The model, and the effort that goes with it: where the workspace is
    /// made, the same rule.
    private var modelChoice: Binding<String> {
        Binding(
            get: { chosen.id },
            set: { id in
                let next = ModelSelection(id: id, effort: chosen.effort)
                chosen = models.contains { $0.id == id } ? next.validated(with: models) : ModelSelection(id: id)
            })
    }

    @ViewBuilder private var plan: some View {
        if let reading = host.plans[profile.id], reading.problem == .signedOut || reading.problem == nil && !reading.windows.isEmpty {
            VStack(alignment: .leading, spacing: 8) {
                if reading.problem == .signedOut {
                    Text("Signed out on this computer. Start it in a Terminal to sign in.")
                        .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                } else if reading.problem == nil {
                    if !reading.plan.isEmpty {
                        Text(verbatim: reading.plan).foregroundStyle(Ink.tertiary)
                    }
                    ForEach(Array(PlanWords.ordered(reading).enumerated()), id: \.offset) { _, window in
                        ViewThatFits(in: .horizontal) {
                            HStack(alignment: .firstTextBaseline) {
                                Text(verbatim: PlanWords.name(window)).foregroundStyle(.primary)
                                Spacer(minLength: 12)
                                Text(verbatim: PlanWords.left(window)).foregroundStyle(PlanWords.ink(window).color)
                            }
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: PlanWords.name(window)).foregroundStyle(.primary)
                                Text(verbatim: PlanWords.left(window)).foregroundStyle(PlanWords.ink(window).color)
                            }
                            .fixedSize(horizontal: false, vertical: true)
                        }
                        .accessibilityElement(children: .combine)
                    }
                }
            }
            .font(.subheadline).padding(.horizontal, 20).padding(.vertical, 12)
            .accessibilityIdentifier("new-tab-plan")
        }
    }

    /// A line of the page: its name, and the control at its end.
    private func line(_ name: LocalizedStringKey, @ViewBuilder control: () -> some View) -> some View {
        ViewThatFits(in: .horizontal) {
            HStack {
                Text(name).foregroundStyle(.primary)
                Spacer(minLength: 12)
                control().fixedSize()
            }
            // At the largest sizes the control goes under its name, as wide as the page.
            VStack(alignment: .leading, spacing: 4) {
                Text(name).foregroundStyle(.primary)
                control()
            }
            .padding(.vertical, 6)
        }
        .padding(.horizontal, 20).frame(minHeight: 52)
    }

    private var field: some View {
        VStack(alignment: .leading, spacing: 6) {
            Text("Arguments").foregroundStyle(.primary)
            PlainLineField(text: $arguments, placeholder: "--add-dir ../shared", enabled: takesArguments)
                .frame(minHeight: 40).padding(.horizontal, 12)
                .background(Ink.field.opacity(takesArguments ? 1 : 0.5), in: .rect(cornerRadius: 11))
                .accessibilityLabel("Arguments").accessibilityIdentifier("new-tab-arguments")
            if !takesArguments {
                Text("A chat with \(AgentName.title(profile.agent)) takes no arguments.")
                    .font(.footnote).foregroundStyle(Ink.tertiary).fixedSize(horizontal: false, vertical: true)
            } else if !profile.arguments.isEmpty {
                Text("After the profile's own: \(profile.arguments)").font(.footnote).foregroundStyle(Ink.tertiary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if let refusal {
                Text(verbatim: refusal).font(.footnote).foregroundStyle(Ink.failed)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("new-tab-refusal")
            }
        }
        .padding(.horizontal, 20).padding(.top, 10)
    }

    private var start: some View {
        Button(action: begin) {
            Group {
                if sending { ProgressView().tint(Ink.buttonLabel) } else { Text("Start") }
            }
            .font(.headline).frame(maxWidth: .infinity, minHeight: 50)
            .foregroundStyle(Ink.buttonLabel).background(Ink.button, in: .rect(cornerRadius: 17))
        }
        .buttonStyle(.plain).disabled(sending || !host.canInteract)
        .padding(.horizontal, 18).padding(.vertical, 10).background(theme.sheet)
        .accessibilityLabel("Start").accessibilityIdentifier("new-tab-start")
    }

    private func begin() {
        let start = AgentStarts.options(
            profile, chat: chat && host.canChat(profile.agent), chosen: chosen, models: hasModels,
            arguments: takesArguments ? arguments : "")
        let folder = host.selectedTerminal?.workspaceFolder ?? ""
        sending = true
        refusal = nil
        Task {
            do {
                // Back to the agent's own choice: the profile forgets its
                // effort, then its model, each answered before the next.
                for words in start.sets {
                    guard case .text(let text) = try await host.request(.profiles(words)) else {
                        throw BridgeFailure.malformed
                    }
                    if let list = AgentProfile.list(reading: text) { host.projects.profiles = list }
                }
                let reply = try await host.request(.open(start.words, folder))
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

/// One line for words to pass on as they are typed: a fixed-width face,
/// no correction, no capitals, no smart dashes or quotes.
struct PlainLineField: UIViewRepresentable {
    @Binding var text: String
    let placeholder: String
    let enabled: Bool

    func makeUIView(context: Context) -> UITextField {
        let field = UITextField()
        field.autocorrectionType = .no
        field.autocapitalizationType = .none
        field.smartQuotesType = .no
        field.smartDashesType = .no
        field.smartInsertDeleteType = .no
        field.spellCheckingType = .no
        field.inlinePredictionType = .no
        field.textContentType = nil
        field.keyboardType = .asciiCapable
        field.returnKeyType = .done
        field.clearButtonMode = .whileEditing
        field.adjustsFontForContentSizeCategory = true
        field.font = UIFontMetrics(forTextStyle: .body).scaledFont(
            for: .monospacedSystemFont(ofSize: 15, weight: .regular))
        field.placeholder = placeholder
        // As wide as the page gives it, whatever its words.
        field.setContentCompressionResistancePriority(.defaultLow, for: .horizontal)
        field.addTarget(context.coordinator, action: #selector(Coordinator.changed(_:)), for: .editingChanged)
        field.addTarget(field, action: #selector(UIResponder.resignFirstResponder), for: .editingDidEndOnExit)
        return field
    }

    func updateUIView(_ field: UITextField, context: Context) {
        context.coordinator.text = $text
        if field.markedTextRange == nil, field.text != text { field.text = text }
        field.isEnabled = enabled
        field.alpha = enabled ? 1 : 0.5
    }

    func makeCoordinator() -> Coordinator { Coordinator(text: $text) }

    @MainActor final class Coordinator: NSObject {
        var text: Binding<String>
        init(text: Binding<String>) { self.text = text }
        @objc func changed(_ field: UITextField) { text.wrappedValue = field.text ?? "" }
    }
}
