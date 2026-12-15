import MoonshipBridge
import SwiftUI

extension ProjectBot.Status {
    fileprivate var title: String {
        switch self {
        case .idle: String(localized: "Ready")
        case .running: String(localized: "Working")
        case .answered: String(localized: "Answered")
        case .needsInput: String(localized: "Needs a reply")
        case .failed: String(localized: "Failed")
        case .cancelled: String(localized: "Cancelled")
        case .stopping: String(localized: "Stopping")
        }
    }

    fileprivate var color: Color {
        switch self {
        case .answered: StatusInk.finished.color
        case .needsInput: StatusInk.waiting.color
        case .running, .stopping: StatusInk.working.color
        case .failed: StatusInk.error.color
        default: .secondary
        }
    }

    fileprivate var stopTitle: String {
        self == .needsInput ? String(localized: "Dismiss question") : String(localized: "Stop run")
    }
}

private func programName(_ agent: String) -> String {
    AgentSetup.Program(rawValue: agent)?.name ?? (agent == "agy" ? "Antigravity" : ReviewSource.visible(agent))
}

private func customProgram(_ agent: String) -> Bool {
    !agent.isEmpty && agent != "agy" && AgentSetup.Program(rawValue: agent) == nil
}

private func botError(_ error: Error) -> String {
    switch error {
    case WorkspaceIssue.changed,
        BridgeFailure.remote("This bot has changed. Refresh Bots and review it before trying again."):
        String(localized: "This bot changed. Refresh Bots and review it before trying again.")
    default: error.localizedDescription
    }
}

extension ProjectBot.Interval {
    fileprivate var title: String {
        switch self {
        case .manual: String(localized: "Manual")
        case .hourly: String(localized: "Hourly")
        case .daily: String(localized: "Daily")
        case .weekly: String(localized: "Weekly")
        }
    }
}

struct Bots: View {
    let host: Computer
    @State private var creating = false
    @State private var created: ProjectID?
    @State private var selected: ProjectID?
    @State private var query = ""

    var body: some View {
        VStack(spacing: 0) {
            ProjectToolbar(host: host, destination: Panel.bots) {
                DeskButton(title: "Refresh", symbol: "arrow.clockwise", id: "bots-refresh") {
                    host.projects.retry(on: host)
                }
            }
            ProjectContent(host: host) { catalog in
                if catalog.bots.isEmpty {
                    ContentUnavailableView {
                        Label("No bots yet", systemImage: "cpu")
                    } description: {
                        Text("Give an Ask agent a name, a workspace and standing instructions. Run it when you choose.")
                    } actions: {
                        Button("New bot", systemImage: "plus") { creating = true }.prominentAction()
                    }
                } else {
                    let search = CommandSearch(query)
                    let names = Dictionary(
                        uniqueKeysWithValues: catalog.workspaces.map { ($0.id, host.projects.workspaceName($0)) })
                    let items = catalog.bots.filter {
                        search.score($0.name, (names[$0.workspace] ?? "") + " " + $0.agent + " " + $0.status.title)
                            != nil
                    }
                    List {
                        if items.isEmpty {
                            EmptySearch("No matching bots", text: $query, id: "bots")
                        }
                        ForEach(items) { bot in
                            Button {
                                selected = bot.id
                            } label: {
                                HStack(spacing: 10) {
                                    Image(systemName: "cpu").foregroundStyle(bot.status.color)
                                    VStack(alignment: .leading, spacing: 4) {
                                        Text(verbatim: ReviewSource.visible(bot.name)).font(.headline)
                                        Text(verbatim: (names[bot.workspace] ?? "") + " · " + programName(bot.agent))
                                            .font(.subheadline).foregroundStyle(.secondary).lineLimit(2)
                                        Text(verbatim: bot.status.title).font(.caption).foregroundStyle(
                                            bot.status.color)
                                    }
                                    Spacer(minLength: 0)
                                    if !host.projects.draft(for: bot).isEmpty {
                                        Image(systemName: "pencil").accessibilityLabel("Draft")
                                    }
                                    if bot.interval != .manual {
                                        Image(systemName: "clock").accessibilityLabel(
                                            Text(verbatim: bot.interval.title))
                                    }
                                    Image(systemName: "chevron.right").font(.caption).foregroundStyle(.secondary)
                                }.frame(minHeight: 44).contentShape(.rect)
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("bot-profile-" + bot.name)
                        }
                    }
                    .listStyle(.plain).scrollContentBackground(.hidden)
                    .listFilter("Search bots", text: $query, id: "bots")
                }
            }
        }
        .sheetTitle("Bots")
        .toolbar {
            ToolbarItem(placement: .primaryAction) {
                Button("New bot", systemImage: "plus") { creating = true }
                    .accessibilityIdentifier("bot-new")
                    .disabled(host.projects.catalog?.workspaces.isEmpty != false || !host.canInteract)
            }
        }
        .sheet(
            isPresented: $creating,
            onDismiss: {
                if let created {
                    selected = created
                    self.created = nil
                }
            }
        ) {
            NavigationStack {
                BotEditor(host: host) { id in
                    created = id
                    creating = false
                }
            }
        }
        .navigationDestination(item: $selected) { id in
            BotConversation(host: host, id: id)
        }
    }
}

private struct BotEditor: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    var editing: ProjectBot?
    let saved: (ProjectID) -> Void
    @State private var workspace: ProjectID?
    @State private var name = ""
    @State private var agent = ""
    @State private var instructions = ""
    @State private var error: String?
    @FocusState private var focused: Field?
    private enum Field { case name, instructions }

    private var current: ProjectWorkspace? {
        host.projects.catalog?.workspaces.first { $0.id == workspace }
    }

    private var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var valid: Bool {
        !trimmedName.isEmpty && trimmedName.utf8.count <= 128 && !name.contains(where: \.isNewline)
            && !instructions.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && instructions.utf8.count <= 4096
            && current != nil && host.projects.catalog?.agents.contains(agent) == true
            && host.canInteract && !host.projects.saving
    }

    var body: some View {
        Form {
            Section {
                TextField("Bot name", text: $name)
                    .focused($focused, equals: .name).accessibilityIdentifier("bot-name")
                    .onSubmit { focused = nil }
                if trimmedName.utf8.count > 128 { Text("Use up to 128 bytes.").foregroundStyle(StatusInk.error.color) }
                if editing != nil, let current {
                    Label(host.projects.workspaceName(current), systemImage: "folder")
                } else {
                    WorkspaceChoice(host: host, selected: current) { workspace = $0.id }
                }
                let agents = host.projects.catalog?.agents ?? []
                if agents.isEmpty {
                    Text("Install an Ask agent on this computer, then refresh.").foregroundStyle(.secondary)
                    Button("Refresh") { host.projects.refresh(on: host) }
                } else {
                    Menu {
                        ForEach(agents, id: \.self) { value in
                            Button(programName(value)) {
                                focused = nil
                                agent = value
                            }
                        }
                    } label: {
                        HStack {
                            Text("Agent")
                            Spacer()
                            Text(verbatim: agent.isEmpty ? String(localized: "Choose an agent") : programName(agent))
                            Image(systemName: "chevron.up.chevron.down").font(.caption)
                        }.frame(minHeight: 44)
                    }
                    .menuIndicator(.hidden)
                    .accessibilityIdentifier("bot-agent")
                }
            } header: {
                Label(fleet.computerName(host), systemImage: "laptopcomputer")
            } footer: {
                if customProgram(agent) {
                    Text(
                        "This custom program runs in Ask mode with your account’s permissions. Choose a program you trust."
                    )
                } else {
                    Text("Bots use Ask mode. The agent runs on this computer.")
                }
            }
            Section {
                TextField("What should this bot do?", text: $instructions, axis: .vertical)
                    .lineLimit(3...8).focused($focused, equals: .instructions)
                    .accessibilityLabel("Standing instructions")
                    .accessibilityIdentifier("bot-instructions")
            } header: {
                Text("Standing instructions")
            } footer: {
                if instructions.utf8.count > 4096 {
                    Text("Use up to 4 KB.").foregroundStyle(StatusInk.error.color)
                } else if editing != nil {
                    Text(
                        "Saving pauses the schedule. Changing agents starts a new conversation and leaves the old terminal open."
                    )
                } else {
                    Text("Instructions stay on this computer. New bots run manually.")
                }
            }
            if let error { Text(verbatim: error).foregroundStyle(StatusInk.error.color) }
        }
        .scrollDismissesKeyboard(.interactively)
        .safeAreaInset(edge: .bottom) {
            Button(action: save) {
                Text(editing == nil ? "Create bot" : "Save changes")
                    .font(.body.weight(.semibold)).frame(maxWidth: .infinity, minHeight: 38)
            }
            .prominentAction().buttonBorderShape(.capsule).disabled(!valid)
            .accessibilityIdentifier("bot-save")
            .padding(.horizontal).padding(.vertical, 8).background(.bar)
        }
        .sheetTitle(editing == nil ? "New bot" : "Edit bot")
        .onAppear {
            guard workspace == nil else { return }
            if let editing {
                workspace = editing.workspace
                name = editing.name
                agent = editing.agent
                instructions = editing.instructions
            } else {
                workspace =
                    host.projects.row(for: host.selected)?.workspace?.id ?? host.projects.catalog?.workspaces.first?.id
            }
        }
    }

    private func save() {
        guard valid, let workspace else { return }
        focused = nil
        error = nil
        let previous = Set(host.projects.catalog?.bots.map(\.id) ?? [])
        Task { [agent, trimmedName, instructions] in
            do {
                try await host.projects.update(on: host) {
                    if let editing {
                        guard host.projects.catalog?.bots.contains(editing) == true else {
                            throw WorkspaceIssue.changed
                        }
                        return try await $0.editBot(
                            editing, name: trimmedName, agent: agent, instructions: instructions)
                    }
                    return try await $0.addBot(
                        in: workspace, name: trimmedName, agent: agent, instructions: instructions)
                }
                guard
                    let value = host.projects.catalog?.bots.first(where: {
                        if let editing { return $0.id == editing.id }
                        return !previous.contains($0.id) && $0.workspace == workspace && $0.name == trimmedName
                            && $0.agent == agent
                    })
                else { throw WorkspaceIssue.check }
                saved(value.id)
            } catch { self.error = botError(error) }
        }
    }
}

/// A second answer can replace the first without a visible status change.
/// The computer supplies a per-bot revision. Older hosts expose only the
/// directory's change counter. A manual retry invalidates either receipt.
struct BotHistoryRead: Equatable {
    let bot: ProjectBot
    let retry: UUID
    private let legacyChanges: UInt64

    init(bot: ProjectBot, retry: UUID, changes: UInt64) {
        self.bot = bot
        self.retry = retry
        legacyChanges = bot.revision == nil ? changes : 0
    }
}

struct BotTranscript {
    private var source: BotHistoryRead?
    private(set) var messages = [BotMessage]()
    private(set) var failure: String?
    private(set) var loading = false

    mutating func begin(_ read: BotHistoryRead) {
        source = read
        failure = nil
        loading = true
    }

    mutating func received(_ result: Result<[BotMessage], Error>, for read: BotHistoryRead) {
        guard source == read, loading else { return }
        loading = false
        switch result {
        case .success(let messages): self.messages = messages
        case .failure(let error):
            failure = error.localizedDescription
            messages = []
        }
    }

    func canReview(_ read: BotHistoryRead) -> Bool {
        source == read && !loading && failure == nil
    }

    func canSchedule(_ interval: ProjectBot.Interval, for read: BotHistoryRead) -> Bool {
        interval == .manual || canReview(read)
    }
}

private struct BotConversation: View {
    let host: Computer
    let id: ProjectID
    @Environment(Fleet.self) private var fleet
    @Environment(\.dismiss) private var dismiss
    @State private var editing: ProjectBot?
    @State private var reviewing: BotHistoryRead?
    @State private var decision: Decision?
    @State private var history = BotTranscript()
    @State private var error: String?
    @State private var revision = UUID()
    @State private var sending = false
    @FocusState private var focused: Bool

    private struct Decision {
        enum Action {
            case schedule(ProjectBot.Interval, BotHistoryRead)
            case stop, remove
        }
        let bot: ProjectBot
        let action: Action

        var title: String {
            switch action {
            case .schedule(let interval, _): bot.name + " · " + interval.title
            case .stop: bot.status.stopTitle + " · " + bot.name
            case .remove: String(localized: "Remove \(bot.name)?")
            }
        }
    }

    private var bot: ProjectBot? { host.projects.catalog?.bots.first { $0.id == id } }

    private var latest: BotHistoryRead? {
        bot.map { BotHistoryRead(bot: $0, retry: revision, changes: host.layout.projectsRevision) }
    }

    private func canReview(_ read: BotHistoryRead) -> Bool {
        host.canInteract && latest == read && history.canReview(read)
    }

    var body: some View {
        if let source = latest,
            let workspace = host.projects.catalog?.workspaces.first(where: { $0.id == source.bot.workspace })
        {
            let bot = source.bot
            VStack(spacing: 0) {
                HStack {
                    Label(fleet.computerName(host), systemImage: "laptopcomputer")
                    Spacer(minLength: 0)
                    Label(host.projects.workspaceName(workspace), systemImage: "folder")
                }
                .font(.subheadline).foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle)
                .padding(.horizontal).padding(.vertical, 10)
                HStack {
                    Text(verbatim: programName(bot.agent)).font(.subheadline.weight(.medium))
                    Spacer()
                    if bot.status == .running || bot.status == .stopping { ProgressView().controlSize(.small) }
                    Text(verbatim: bot.status.title).font(.subheadline).foregroundStyle(bot.status.color)
                }.padding(.horizontal).padding(.bottom, 10)
                Divider()
                transcript(source)
                composer(source)
            }
            .navigationTitle(ReviewSource.visible(bot.name)).navigationBarTitleDisplayMode(.inline)
            .toolbar {
                if let terminal = host.terminals[bot.terminal] {
                    ToolbarItem(placement: .primaryAction) {
                        Button("Open in terminal", systemImage: "terminal") {
                            guard self.bot?.terminal == terminal.id, host.terminals[terminal.id] === terminal else {
                                return
                            }
                            fleet.panel = nil
                            fleet.select(host, terminal.id)
                        }
                        .accessibilityIdentifier("bot-terminal")
                        .accessibilityValue(Text(verbatim: fleet.computerName(host) + " · " + bot.name))
                    }
                }
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Button("Edit bot", systemImage: "pencil") { editing = bot }.disabled(bot.status.active)
                        Button("Refresh", systemImage: "arrow.clockwise") {
                            host.projects.refresh(on: host)
                            revision = UUID()
                        }
                        Button("Remove bot", systemImage: "trash", role: .destructive) {
                            decision = Decision(bot: bot, action: .remove)
                        }.disabled(bot.status.active)
                    } label: {
                        Label("Bot options", systemImage: "ellipsis")
                    }
                    .accessibilityIdentifier("bot-options")
                    .disabled(host.projects.saving || sending)
                }
            }
            .sheet(item: $editing) { item in
                NavigationStack {
                    BotEditor(host: host, editing: item) { _ in editing = nil }
                }
            }
            .alert(
                decision?.title ?? "",
                isPresented: Binding(get: { decision != nil }, set: { if !$0 { decision = nil } }),
                presenting: decision
            ) { request in
                switch request.action {
                case .schedule(let interval, let source):
                    Button("Schedule") { apply(request) }
                        .disabled(latest != source || !history.canSchedule(interval, for: source))
                case .stop: Button(request.bot.status.stopTitle, role: .destructive) { apply(request) }
                case .remove: Button("Remove bot", role: .destructive) { apply(request) }
                }
                Button("Cancel", role: .cancel) {}
            } message: { request in
                switch request.action {
                case .schedule:
                    Text(
                        "Schedule \(programName(request.bot.agent)) in \(host.projects.workspaceName(workspace)) on \(fleet.computerName(host))? Use trusted programs only. The computer must be awake with Moonship running. After sleep or a restart, at most one overdue run starts."
                    )
                case .stop:
                    Text(
                        "End only this turn on \(fleet.computerName(host))? The terminal, schedule and history stay available."
                    )
                case .remove:
                    Text(
                        "Delete this bot’s profile, schedule and private history on \(fleet.computerName(host))? Open terminals and their Ask conversations stay available."
                    )
                }
            }
            .alert(
                reviewing?.bot.name ?? "",
                isPresented: Binding(get: { reviewing != nil }, set: { if !$0 { reviewing = nil } }),
                presenting: reviewing
            ) { shown in
                Button("Use updated bot") {
                    guard canReview(shown) else { return }
                    host.projects.acceptChanges(to: shown.bot)
                    error = nil
                }
                .disabled(!canReview(shown))
                Button("Cancel", role: .cancel) {}
            } message: { shown in
                let context = [
                    fleet.computerName(host), host.projects.workspaceName(workspace), programName(shown.bot.agent),
                    shown.bot.status.title,
                ]
                let answer = history.messages.last(where: { $0.role == .assistant })?.text
                Text(
                    verbatim: [context.joined(separator: " · "), shown.bot.instructions, answer]
                        .compactMap { $0 }.joined(separator: "\n\n"))
            }
            .onChange(of: source) {
                reviewing = nil
                if case .schedule = decision?.action { decision = nil }
            }
            .task(id: source) { await read(source) }
        } else {
            ContentUnavailableView("This bot is no longer available", systemImage: "cpu")
        }
    }

    private func transcript(_ source: BotHistoryRead) -> some View {
        ScrollViewReader { reader in
            let bot = source.bot
            let messages = history.messages
            List {
                schedule(source)
                if messages.isEmpty {
                    Section("Standing instructions") {
                        Text(verbatim: bot.instructions).textSelection(.enabled)
                    }
                } else {
                    DisclosureGroup("Standing instructions") {
                        Text(verbatim: bot.instructions).textSelection(.enabled)
                    }.font(.subheadline)
                }
                if let historyFailure = history.failure {
                    Text(verbatim: historyFailure).foregroundStyle(StatusInk.error.color)
                    Button("Refresh") { revision = UUID() }
                } else if history.loading {
                    ProgressView("History")
                }
                if !messages.isEmpty {
                    Section("History") {
                        ForEach(Array(messages.enumerated()), id: \.offset) { index, entry in
                            VStack(alignment: .leading, spacing: 6) {
                                Text(verbatim: entry.role == .user ? String(localized: "You") : bot.name)
                                    .font(.caption.weight(.semibold))
                                    .foregroundStyle(entry.role == .user ? Color.secondary : StatusInk.working.color)
                                Text(verbatim: entry.text.trimmingCharacters(in: .newlines)).textSelection(.enabled)
                            }.padding(.vertical, 6).id(index)
                        }
                    }
                }
            }
            .listStyle(.plain).scrollContentBackground(.hidden)
            .scrollDismissesKeyboard(.interactively)
            .onChange(of: messages.count) {
                if let last = messages.indices.last { reader.scrollTo(last, anchor: .bottom) }
            }
            .refreshable {
                host.projects.refresh(on: host)
                revision = UUID()
            }
        }
    }

    private func schedule(_ source: BotHistoryRead) -> some View {
        let bot = source.bot
        return Menu {
            ForEach(ProjectBot.Interval.allCases, id: \.self) { interval in
                Button {
                    guard interval != bot.interval, history.canSchedule(interval, for: source) else { return }
                    let request = Decision(bot: bot, action: .schedule(interval, source))
                    if interval == .manual { apply(request) } else { decision = request }
                } label: {
                    Text(verbatim: interval.title)
                    if interval == bot.interval { Image(systemName: "checkmark") }
                }
                .disabled(!history.canSchedule(interval, for: source))
            }
        } label: {
            HStack {
                Label("Run schedule", systemImage: "clock")
                Spacer(minLength: 0)
                VStack(alignment: .trailing, spacing: 4) {
                    Text(verbatim: bot.interval.title)
                    if bot.next > 0 {
                        Text(
                            Date(timeIntervalSince1970: TimeInterval(bot.next)),
                            format: .dateTime.month().day().hour().minute()
                        )
                        .font(.caption).foregroundStyle(.secondary)
                    }
                }
                Image(systemName: "chevron.up.chevron.down").font(.caption)
            }.font(.subheadline).frame(minHeight: 44).contentShape(.rect)
        }
        .menuIndicator(.hidden)
        .accessibilityIdentifier("bot-schedule")
        .disabled(host.projects.saving || sending)
    }

    private func apply(_ request: Decision) {
        error = nil
        Task {
            do {
                try await host.projects.update(on: host) { bridge in
                    guard bot == request.bot else { throw WorkspaceIssue.changed }
                    switch request.action {
                    case .schedule(let interval, let source):
                        guard interval == .manual || (latest == source && history.canSchedule(interval, for: source))
                        else { throw WorkspaceIssue.changed }
                        return try await bridge.scheduleBot(request.bot, interval: interval)
                    case .stop: return try await bridge.stopBot(request.bot)
                    case .remove: return try await bridge.removeBot(request.bot)
                    }
                }
                if case .remove = request.action { dismiss() }
            } catch {
                self.error = botError(error)
                host.projects.refresh(on: host)
            }
        }
    }

    private func composer(_ source: BotHistoryRead) -> some View {
        let bot = source.bot
        let message = host.projects.draft(for: bot)
        let draft = Binding(
            get: { host.projects.draft(for: bot) },
            set: { host.projects.setDraft($0, for: bot) })
        let empty = message.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        let waiting = bot.status == .needsInput
        let changed = host.projects.needsReview(bot)
        return VStack(spacing: 8) {
            if bot.canStop {
                Button(bot.status.stopTitle, systemImage: "stop.circle", role: .destructive) {
                    focused = false
                    decision = Decision(bot: bot, action: .stop)
                }
                .frame(minHeight: 44)
                .accessibilityIdentifier("bot-stop")
                .disabled(host.projects.saving || sending)
            }
            if changed {
                Text("This bot changed after you started writing.").font(.footnote)
                Button("Review changes") {
                    if canReview(source) { reviewing = source }
                }
                .disabled(!canReview(source))
                .frame(minHeight: 44).accessibilityIdentifier("bot-review")
                .onAppear { focused = false }
            } else if let error {
                Text(verbatim: error).font(.footnote).foregroundStyle(StatusInk.error.color)
            }
            if message.utf8.count > 8192 {
                Text("Use up to 8 KB.").font(.footnote).foregroundStyle(StatusInk.error.color)
            }
            HStack(alignment: .bottom, spacing: 8) {
                TextField(waiting ? "Reply" : "Optional message", text: draft, axis: .vertical)
                    .lineLimit(1...5).focused($focused)
                    .padding(.horizontal, 12).padding(.vertical, 8)
                    .frame(minHeight: 46)
                    .background(.quaternary, in: .rect(cornerRadius: 16))
                    .accessibilityIdentifier("bot-message")
                Button {
                    send(bot)
                } label: {
                    Image(systemName: empty && !waiting ? "play.fill" : "arrow.up").font(.body.weight(.semibold))
                        .frame(width: 46, height: 46).background(Color.accentColor.opacity(0.18), in: .circle)
                        .contentShape(.rect)
                }
                .accessibilityLabel(empty && !waiting ? "Run now" : "Send")
                .accessibilityIdentifier("bot-run")
                .disabled(
                    !host.canInteract || host.projects.saving || sending || changed
                        || (bot.status.active && !waiting) || (waiting && empty) || message.utf8.count > 8192)
            }
        }
        .padding(.horizontal).padding(.vertical, 10).background(.bar)
    }

    private func send(_ bot: ProjectBot) {
        guard !sending, host.canInteract, let bridge = host.bridge, self.bot == bot, !host.projects.needsReview(bot)
        else { return }
        focused = false
        sending = true
        error = nil
        let request = host.projects.draft(for: bot)
        Task {
            defer { sending = false }
            do {
                _ = try await bridge.runBot(bot, message: request)
                guard host.bridge === bridge else { throw WorkspaceIssue.check }
                if host.projects.draft(for: bot) == request { host.projects.setDraft("", for: bot) }
                host.projects.refresh(on: host)
                revision = UUID()
            } catch {
                self.error = botError(error)
                if host.bridge === bridge { host.projects.refresh(on: host) }
            }
        }
    }

    private func read(_ source: BotHistoryRead) async {
        guard latest == source, host.canInteract, let bridge = host.bridge, !Task.isCancelled else { return }
        history.begin(source)
        let result: Result<[BotMessage], Error>
        do { result = .success(try await bridge.botHistory(source.bot)) } catch { result = .failure(error) }
        guard host.bridge === bridge, !Task.isCancelled, latest == source else { return }
        history.received(result, for: source)
    }
}
