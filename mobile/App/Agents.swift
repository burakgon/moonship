import AVFAudio
import MoonshipBridge
import NaturalLanguage
import SwiftUI

struct ModelChoice: Equatable, Identifiable {
    let id, title, standard: String
    let efforts: [String]

    static func parse(_ data: String) -> [Self] {
        var ids = Set<String>()
        return data.split(separator: "\n").compactMap { row in
            let fields = row.split(separator: "\t", omittingEmptySubsequences: false).map(String.init)
            guard fields.count == 4, !fields[0].isEmpty, ids.insert(fields[0]).inserted else { return nil }
            return Self(
                id: fields[0], title: fields[1], standard: fields[2],
                efforts: fields[3].split(separator: ",").map(String.init))
        }
    }

    func setting(provider: String, level: String) -> String {
        guard efforts.contains(level) else { return id }
        return provider == "agy" ? id + "-" + level + "@" + level : id + "@" + level
    }
}

extension Turn {
    var pending: Bool { state == .running || state == .queued || state == .stopping }
    var label: LocalizedStringKey {
        switch state {
        case .running: "Working"
        case .answered: "Answered"
        case .failed: "Failed"
        case .cancelled: "Stopped"
        case .queued: "Queued"
        case .needsInput: "Needs a reply"
        case .paused: "Paused"
        case .clarified: "Clarified"
        case .stopping: "Stopping"
        }
    }
}

/// Keep the idempotency key for the same unsent request, even if the
/// confirmation was lost while switching networks. Never retry on a timer.
@MainActor @Observable
final class AgentDraft {
    struct Message: Equatable, Codable, Sendable {
        let parent: TerminalID
        let program, model, body: String
        let edits: Bool
        let reply: String?
        // Optional so drafts encrypted by earlier versions still decode.
        var separate: Bool?
        var following: String?
    }
    struct Attempt: Codable, Sendable, Equatable {
        let message: Message
        let key: String
    }
    @ObservationIgnored weak var owner: Terminal?
    var text = "" { didSet { owner?.scheduleDraft(.agent) } }
    var files = [AttachmentReference]() { didSet { owner?.scheduleDraft(.agent) } }
    var body: String {
        ([text] + files.map(\.quoted)).filter { !$0.isEmpty }.joined(separator: "\n")
    }

    var fileQuery: String? {
        let start = text.lastIndex(where: \.isWhitespace).map { text.index(after: $0) } ?? text.startIndex
        let token = text[start...]
        guard token.first == "@", !token.dropFirst().contains("@") else { return nil }
        return String(token.dropFirst())
    }

    func mention(_ file: AttachmentReference, replacing query: String) {
        guard let current = fileQuery, current.utf8.elementsEqual(query.utf8) else { return }
        if let index = files.firstIndex(where: { $0.id == file.id }) {
            files[index] = file
        } else {
            files.append(file)
        }
        text.removeLast(query.count + 1)
    }

    func appendScreen(_ output: String) {
        guard !output.isEmpty else { return }
        if !text.isEmpty && !text.hasSuffix("\n") { text += "\n" }
        text += output + "\n"
    }

    var editing = false
    var separate = false
    var provider = ""
    var model = ""
    var effort = ""
    var target: TerminalID?
    var initialized = false
    struct Returned {
        let question: String
        let task: Bool
    }
    var recalled = [TerminalID: Returned]()

    func restore(_ id: TerminalID, answering: Bool) -> Bool {
        guard !answering, target == id, body.isEmpty, let item = recalled.removeValue(forKey: id) else { return false }
        text = item.question
        editing = item.task
        last = nil
        return true
    }
    var sending = false
    private(set) var last: Attempt?
    // Following a turn and answering a clarification on the very same
    // turn have different permissions. Preserve both identity and intent.
    private struct Recipient: Equatable {
        let terminal: TerminalID?
        let program: String
        let question: String?
        let following: String?
    }
    private var destination: Recipient?
    private func recipient(_ receipt: String?, following: String? = nil) -> Recipient {
        Recipient(terminal: target, program: target == nil ? provider : "", question: receipt, following: following)
    }
    func bindQuestion(_ receipt: String?, following: String? = nil) {
        if body.isEmpty {
            destination = nil
        } else if destination == nil {
            destination = recipient(receipt, following: following)
        }
    }
    func hasMoved(from receipt: String?, following: String? = nil) -> Bool {
        guard !body.isEmpty, let destination else { return false }
        return destination != recipient(receipt, following: following)
    }
    func moveHere(_ receipt: String?, following: String? = nil) {
        destination = recipient(receipt, following: following)
        editing = false
        last = nil
    }

    func review(_ draft: SavedDraft) {
        // The editor opens in Ask even when the previous request allowed edits.
        // The user must choose the destination and grant Task again.
        editing = false
        last = draft.attempt?.message.body.utf8.elementsEqual(draft.text.utf8) == true ? draft.attempt : nil
        if let message = last?.message {
            let prior = message.program.hasPrefix("@") ? TerminalID(message.program.dropFirst()) : nil
            destination = Recipient(
                terminal: prior, program: prior == nil ? message.program : "", question: message.reply,
                following: message.following)
        } else {
            destination = recipient(nil)
        }
        separate = last?.message.separate == true
        files = []
        text = draft.text
    }

    func request(for message: Message, human: Bool = false) -> Request {
        let same = last?.message == message && last?.message.body.utf8.elementsEqual(message.body.utf8) == true
        let key = same ? last?.key ?? UUID().uuidString : UUID().uuidString
        last = Attempt(message: message, key: key)
        owner?.scheduleDraft(.agent, immediate: true)
        if let reply = message.reply {
            if human { return .humanReply(message.parent, reply, message.body, key) }
            return .reply(message.parent, reply, message.body, key)
        }
        if let receipt = message.following {
            return .continueConversation(
                parent: message.parent, receipt: receipt, task: message.edits, text: message.body, key: key)
        }
        if message.separate == true {
            return .askTab(
                parent: message.parent, agent: message.program, model: message.model, task: message.edits,
                text: message.body, key: key)
        }
        return .ask(
            parent: message.parent, agent: message.program, model: message.model,
            task: message.edits, text: message.body, key: key)
    }

    func sent() {
        text = ""
        files = []
        editing = false
        separate = false
        destination = nil
        last = nil
    }
}

struct ConversationSwitch: View {
    let terminal: Terminal

    var body: some View {
        let showsChat = terminal.showingChat
        Button(
            showsChat ? "Show terminal" : "Show conversation",
            systemImage: showsChat ? "terminal" : "bubble.left.and.bubble.right"
        ) {
            terminal.showChat(!showsChat)
        }
        .labelStyle(.iconOnly)
        .accessibilityIdentifier(showsChat ? "show-agent-terminal" : "show-agent-chat")
        .accessibilityValue(Text(verbatim: terminal.facts.displayName))
    }
}

struct AgentsView: View {
    enum Mode { case picker, tab, newTab }
    let host: Computer
    let terminal: Terminal
    let mode: Mode
    private var inline: Bool { mode == .tab }
    private var starting: Bool { mode == .newTab }
    @Bindable var draft: AgentDraft
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.dismiss) private var dismiss
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @State private var history: [Turn] = []
    @State private var loaded: ConversationChange?
    @State private var reviewing: DraftReview?
    @State private var inbox: [Turn] = []
    @State private var linked: [Turn] = []
    @State private var openingParent: TerminalID?
    @State private var choices: [ModelChoice] = []
    @State private var requireLogin = false
    @State private var modelSheet = false
    @State private var modelLoading = false
    @State private var modelUnavailable = false
    @State private var modelRevision = UUID()
    @State private var issue: String?
    @State private var stopping: Turn?
    @State private var recalling: Turn?
    @State private var revision = UUID()
    @State private var showingInbox = false
    @State private var expanded = false
    @State private var updating = false
    @State private var showIndex = false
    @State private var quote: ResponseQuote?
    @State private var webLink: WebInvitation?
    @State private var jump: String?
    @State private var awayFromEnd = false
    @State private var scrolling = false
    @State private var uploading = false
    @State private var speech = AVSpeechSynthesizer()
    @FocusState private var composing: Bool

    init(host: Computer, terminal: Terminal, mode: Mode = .picker) {
        self.host = host
        self.terminal = terminal
        self.mode = mode
        draft = mode == .newTab ? terminal.newConversation : terminal.agent
    }

    private var parent: TerminalID {
        if terminal.facts.conversation, let opener = host.layout.parents[terminal.id] ?? openingParent { return opener }
        return terminal.id
    }
    private var children: [TerminalID] {
        host.layout.ordered.filter { id in
            host.facts[id]?.conversation == true
                && (host.layout.parents[id] == parent || linked.contains { $0.terminal == id && $0.parent == parent })
        }
    }
    private var receipt: String? { draft.target.flatMap { host.profile.receipts[$0] } }
    private struct DraftReview: Identifiable {
        let id = UUID()
        let computer: InboxTarget
        let turn: Turn
        let body: String
    }
    private struct ConversationChange: Equatable {
        let computer: InboxTarget
        let receipt: String?
        let status: String?
        let marks: UInt64?
        let revision: UInt64
    }
    private var conversationChange: ConversationChange {
        let facts = draft.target.flatMap { host.facts[$0] }
        return ConversationChange(
            computer: InboxTarget(host),
            receipt: receipt, status: facts?.attentionStatus, marks: facts?.marks, revision: host.layout.inboxRevision)
    }
    private var waiting: Turn? { history.last { $0.state == .needsInput } }
    private var following: String? { waiting == nil && draft.target != nil ? history.last?.id : nil }
    private var readyHistory: Bool {
        guard let target = draft.target, !updating, phase == .active, host.canInteract, loaded == conversationChange,
            !history.isEmpty, receipt == history.last?.id
        else { return false }
        return history.allSatisfy { $0.terminal == target && $0.parent == parent }
    }
    private var selection: ModelChoice? { choices.first { $0.id == draft.model } }
    private var leavingTab: Bool {
        inline && (terminal.pendingOpen != nil || fleet.currentTerminal !== terminal || !terminal.showingChat)
    }
    // A committed keystroke can arrive before SwiftUI disables the old
    // field, or after its replacement has already taken focus.
    private var messageText: Binding<String> {
        Binding(get: { draft.text }, set: { if !leavingTab { draft.text = $0 } })
    }
    private var available: Bool {
        (draft.target != nil || !requireLogin && (draft.model.isEmpty || selection != nil))
            && !leavingTab && (!inline || draft.target == terminal.id && !updating)
            && (!starting || (draft.target == nil && fleet.currentTerminal === terminal && !terminal.isClosing))
            && !(draft.provider.isEmpty && draft.target == nil) && host.canInteract && !draft.sending && !uploading
            && !draft.body.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && draft.body.utf8.count <= 16384
            && host.facts[parent]?.exitStatus == nil && host.terminals[parent] != nil
            && (!terminal.facts.conversation || host.layout.parents[terminal.id] != nil || openingParent != nil)
            && (draft.target == nil || readyHistory)
            && referencesValid && !draft.hasMoved(from: waiting?.id, following: following)
    }
    private var provider: String { draft.target.map { "@\($0)" } ?? draft.provider }

    private var destination: String {
        let folder = host.facts[parent]?.folder ?? ""
        let leaf = ReviewSource.visible((folder as NSString).lastPathComponent)
        return [fleet.computerName(host), leaf].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    private var panel: some View {
        VStack(spacing: 0) {
            if starting {
                Text(verbatim: destination)
                    .font(.subheadline.weight(.medium)).foregroundStyle(theme.muted)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(.horizontal, 18).padding(.top, 8)
                    .accessibilityIdentifier("conversation-destination")
            }
            chooser
            Divider()
            if showingInbox {
                inboxList
            } else {
                messages
                editor.layoutPriority(1)
            }
        }
        .sheetTitle(starting ? "New conversation" : "Agents")
        .toolbar {
            if !starting {
                ToolbarItemGroup(placement: .primaryAction) {
                    AgentTabLink(host: host, terminal: terminal)
                    NavigationLink {
                        AgentInboxView(pushed: true)
                    } label: {
                        Label("Agent Inbox", systemImage: inbox.isEmpty ? "tray" : "tray.full.fill")
                    }.accessibilityValue(Text(inbox.count.formatted())).accessibilityIdentifier("agent-inbox")
                    Button("New conversation", systemImage: "square.and.pencil") { choose(nil) }
                        .disabled(draft.sending)
                }
            }
        }
    }

    var body: some View {
        Group {
            if inline {
                VStack(spacing: 0) {
                    HStack(spacing: 8) {
                        let latest = history.last
                        Image(systemName: terminal.facts.glyph).foregroundStyle(terminal.facts.accent)
                        Text(verbatim: latest?.agent ?? terminal.facts.app).fontWeight(.semibold)
                        if let latest {
                            if !latest.model.isEmpty {
                                Text(verbatim: latest.model).foregroundStyle(theme.muted)
                            }
                            Text(latest.label).foregroundStyle(terminal.facts.accent)
                        }
                        Spacer(minLength: 0)
                        if !history.isEmpty && !updating && !readyHistory {
                            Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
                                .labelStyle(.iconOnly).buttonStyle(IconAction())
                        }
                        searchButton
                    }
                    .font(.subheadline).lineLimit(1).truncationMode(.middle)
                    .padding(.leading, 16).padding(.trailing, 6).frame(minHeight: 44)
                    Divider()
                    if history.isEmpty {
                        Spacer()
                        if updating {
                            ProgressView()
                        } else {
                            Button("Refresh", systemImage: "arrow.clockwise") { revision = UUID() }
                        }
                        Spacer()
                    } else {
                        messages
                    }
                    editor.layoutPriority(1).disabled(history.isEmpty || leavingTab)
                }
                .buttonStyle(.automatic)
            } else {
                panel
            }
        }
        .task(id: revision) {
            if inline { draft.target = terminal.id }
            if !draft.initialized {
                draft.initialized = true
                if !starting && terminal.facts.conversation { draft.target = terminal.id }
                if draft.provider.isEmpty { draft.provider = host.providers.first ?? "" }
            }
            // A separate chat tab has no layout parent. A new chat from
            // that tab must still start at its authenticated opener.
            if starting && terminal.facts.conversation {
                openingParent = fleet.mailbox.latest(on: host, for: terminal.id)?.parent
            }
            if !starting || (terminal.facts.conversation && openingParent == nil) { await observe() }
        }
        .task(id: modelRevision) { if !inline { await models() } }
        // A reply can arrive from another window, the desktop or a
        // paired watch after polling stopped on a clarification.
        .onChange(of: conversationChange) { _, _ in
            if !draft.sending, phase == .active, host.canInteract { revision = UUID() }
        }
        .onChange(of: draft.body) { _, _ in draft.bindQuestion(waiting?.id, following: following) }
        .onChange(of: draft.provider) { _, _ in modelRevision = UUID() }
        .webDestinations($webLink)
        .sheet(item: $reviewing) { review in
            NavigationStack { reviewDraft(review) }
        }
        .sheet(isPresented: $expanded) {
            NavigationStack {
                TextEditor(text: messageText)
                    .literalInput().font(.body)
                    .accessibilityIdentifier("expanded-agent-message")
                    .padding(.horizontal, 12).scrollDismissesKeyboard(.interactively)
                    .contentMargins(for: .container, edges: .trailing)
                    .navigationTitle("Draft").navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Done", systemImage: "checkmark") { expanded = false }
                                .tint(Color.commandAccent)
                                .keyboardShortcut(.cancelAction)
                                .accessibilityIdentifier("collapse-agent-message")
                        }
                    }
            }
        }
        .sheet(isPresented: $showIndex) {
            NavigationStack {
                ConversationIndex(
                    entries: history.map { ConversationEntry(id: $0.id, prompt: $0.question, reply: $0.answer) }
                ) {
                    jump = $0
                }
            }
        }
        .sheet(item: $quote) { item in
            NavigationStack {
                QuoteSheet(quote: item, existing: draft.body) { fragment in
                    guard !draft.sending, draft.body.utf8.count + fragment.utf8.count <= 16_384,
                        history.contains(where: { $0.id == item.id && $0.answer == item.answer })
                    else { return }
                    draft.text += fragment
                }
            }
        }
        .sheet(isPresented: $modelSheet) {
            NavigationStack {
                ModelPicker(
                    provider: draft.provider, choices: choices,
                    selection: ModelSelection(id: draft.model, effort: draft.effort)
                ) { value in
                    draft.model = value.id
                    draft.effort = value.effort
                    host.lastModels[draft.provider] = value
                }
            }
        }
        .onChange(of: host.providers) { _, providers in
            if draft.provider.isEmpty { draft.provider = providers.first ?? "" }
        }
        .onChange(of: phase) { _, value in
            if value != .active { speech.stopSpeaking(at: .immediate) }
            revision = UUID()
        }
        .onChange(of: host.canInteract) { _, _ in
            revision = UUID()
            modelRevision = UUID()
        }
        .onDisappear {
            speech.stopSpeaking(at: .immediate)
            terminal.recovery.flush()
        }
        .confirmationDialog(
            "Stop this turn?",
            isPresented: Binding(
                get: { stopping != nil },
                set: { if !$0 { stopping = nil } }), presenting: stopping
        ) { turn in
            Button("Stop", role: .destructive) {
                control(.cancel(parent, turn.id, turn.state == .queued || turn.state == .paused))
            }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("A running task may have already changed files.")
        }
        .confirmationDialog(
            "Remove this message from the queue?",
            isPresented: Binding(
                get: { recalling != nil }, set: { if !$0 { recalling = nil } }), presenting: recalling
        ) { turn in
            Button("Recall and edit") { recall(turn) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("The message returns to your drafts only if it hasn’t started. Nothing is resent automatically.")
        }
        .alert("Agents", isPresented: Binding(get: { issue != nil }, set: { if !$0 { issue = nil } })) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: issue ?? "")
        }
    }

    @ViewBuilder private var searchButton: some View {
        if !history.isEmpty && !showingInbox {
            Button("Search messages", systemImage: "text.magnifyingglass") {
                composing = false
                showIndex = true
            }
            .keyboardShortcut("f", modifiers: .command)
            .labelStyle(.iconOnly).buttonStyle(IconAction())
            .accessibilityIdentifier("search-conversation")
        }
    }

    private var chooser: some View {
        HStack(spacing: 12) {
            Menu {
                Section("New conversation") {
                    ForEach(host.providers, id: \.self) { name in
                        Button(name) {
                            if draft.provider != name {
                                draft.model = ""
                                draft.effort = ""
                            }
                            draft.provider = name
                            choose(nil)
                        }
                    }
                }
                if !starting && (!inbox.isEmpty || host.layout.inboxRevision == 0) {
                    Button("This terminal’s inbox", systemImage: "tray") {
                        showingInbox.toggle()
                        revision = UUID()
                    }
                }
                Button("Saved chats", systemImage: "clock.arrow.circlepath") { fleet.panel = .savedChats(host.id) }
                Button("Agent usage", systemImage: "chart.bar.xaxis") { fleet.panel = .usage(host.id) }
                Button("Set up agents", systemImage: "puzzlepiece.extension") { fleet.panel = .agentSetup(host.id) }
                if !starting && !children.isEmpty {
                    Section("Continue") {
                        ForEach(children, id: \.self) { id in
                            Button(host.facts[id]?.displayName ?? "@\(id)") { choose(id) }
                        }
                    }
                }
            } label: {
                HStack(spacing: 8) {
                    if let id = draft.target, let f = host.facts[id] {
                        StatusDot(color: f.accent)
                        Text(verbatim: f.displayName).lineLimit(1)
                    } else if draft.provider.isEmpty {
                        Text("Choose agent")
                    } else {
                        Text(verbatim: draft.provider)
                    }
                    Image(systemName: "chevron.down").font(.caption2)
                }.frame(minWidth: 44, minHeight: 44).contentShape(.rect)
            }.disabled(draft.sending).accessibilityIdentifier("agent-provider")
            Spacer(minLength: 0)
            searchButton
            if let id = draft.target {
                Button("Terminal", systemImage: "terminal") {
                    if let selected = host.terminals[id], selected.supportsChat {
                        selected.showChat(false)
                    } else {
                        host.select(id)
                    }
                    dismiss()
                }
                .disabled(host.terminals[id] == nil)
            } else if modelLoading {
                ProgressView().controlSize(.small)
            } else if !choices.isEmpty {
                Button {
                    composing = false
                    modelSheet = true
                } label: {
                    HStack(spacing: 5) {
                        Text(verbatim: selection?.title ?? String(localized: "Model")).lineLimit(1)
                        if !draft.effort.isEmpty { Text(verbatim: draft.effort).font(.caption) }
                        Image(systemName: "chevron.up.chevron.down").font(.caption2)
                    }.frame(minHeight: 44).contentShape(.rect)
                }.disabled(draft.sending).accessibilityIdentifier("agent-model")
            } else if modelUnavailable || requireLogin {
                Button("Retry models", systemImage: "arrow.clockwise") { modelRevision = UUID() }
            }
        }
        .font(.subheadline.weight(.medium)).padding(.horizontal, 18).frame(minHeight: 48)
    }

    private func turnControls(_ turn: Turn) -> some View {
        HStack(spacing: 9) {
            if turn.pending {
                ProgressView().controlSize(.small)
            } else {
                Image(systemName: turn.state == .needsInput ? "questionmark.bubble" : "sparkle")
            }
            if !inline { Text(verbatim: turn.agent).fontWeight(.semibold) }
            Text(turn.label).foregroundStyle(.secondary)
            Spacer()
            if turn.state == .paused {
                Button("Resume") { control(.resume(parent, turn.id)) }.disabled(draft.sending)
            }
            if turn.state == .paused || turn.state == .queued {
                Button("Recall and edit", systemImage: "arrow.uturn.backward.circle") {
                    recalling = turn
                }
                .labelStyle(.iconOnly).buttonStyle(IconAction())
                .disabled(
                    !host.canInteract || draft.sending || uploading
                        || draft.recalled[turn.terminal] != nil)
            }
            if turn.pending || turn.state == .needsInput || turn.state == .paused {
                Button("Stop", systemImage: "stop.circle") { stopping = turn }
                    .labelStyle(.iconOnly).buttonStyle(IconAction()).disabled(turn.state == .stopping || draft.sending)
            }
        }.font(.subheadline)
    }

    @ViewBuilder private func answerActions(_ turn: Turn, latest: Bool) -> some View {
        Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = turn.answer }
        Button("Quote answer", systemImage: "text.quote") {
            composing = false
            quote = ResponseQuote(id: turn.id, answer: turn.answer)
        }
        .disabled(draft.sending || uploading)
        .accessibilityIdentifier(latest ? "quote-answer" : "quote-earlier-answer")
        Button("Read aloud", systemImage: "speaker.wave.2") { speak(turn.answer) }
        ShareLink(item: turn.answer)
    }

    private func message(_ turn: Turn, latest: Bool) -> some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack {
                Spacer(minLength: 20)
                HStack(alignment: .firstTextBaseline, spacing: 7) {
                    if turn.task {
                        Image(systemName: "pencil").font(.caption.weight(.medium)).accessibilityLabel("Task")
                    }
                    Text(verbatim: turn.question).textSelection(.enabled)
                }
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(theme.tint.opacity(0.15), in: .rect(cornerRadius: 18))
            }
            if !inline || turn.state != .answered || turn.answer.isEmpty { turnControls(turn) }
            if turn.shortened {
                Text("Earlier messages were shortened.").font(.caption).foregroundStyle(.secondary)
            }
            if !turn.answer.isEmpty {
                let answer = AgentAnswer(text: turn.answer) {
                    webLink = WebInvitation($0, host: host, terminal: terminal)
                }
                if latest {
                    VStack(alignment: .leading, spacing: 4) {
                        answer
                        HStack(spacing: 2) { answerActions(turn, latest: true) }
                            .labelStyle(.iconOnly).buttonStyle(IconAction()).foregroundStyle(.secondary)
                    }
                } else {
                    HStack(alignment: .top, spacing: 4) {
                        answer.contextMenu { answerActions(turn, latest: false) }
                        Menu {
                            answerActions(turn, latest: false)
                        } label: {
                            Image(systemName: "ellipsis").foregroundStyle(theme.muted)
                                .frame(width: 44, height: 44).contentShape(.rect)
                        }
                        .menuIndicator(.hidden)
                        .alignmentGuide(.top) { $0.height / 2 - 11 }
                        .accessibilityIdentifier("earlier-answer-actions")
                        .accessibilityLabel("Answer options")
                        .accessibilityAction(named: "Copy") { UIPasteboard.general.string = turn.answer }
                    }
                }
            }
        }
    }

    private var messages: some View {
        ScrollViewReader { scroll in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 16) {
                    if history.isEmpty && !updating { intro }
                    ForEach(history) { turn in
                        message(turn, latest: turn.id == history.last?.id).id(turn.id)
                    }
                    Color.clear.frame(height: 1).id("end")
                }.padding(16)
            }
            .scrollDismissesKeyboard(.interactively)
            .onScrollPhaseChange { _, phase, context in
                if phase == .interacting || phase == .animating {
                    scrolling = true
                } else if phase == .idle, scrolling {
                    scrolling = false
                    let geometry = context.geometry
                    awayFromEnd = geometry.contentSize.height - geometry.visibleRect.maxY > 60
                }
            }
            // The pending and answered versions of a turn share an ID.
            // Follow its changing height (also keyboard, tables and wraps),
            // unless the reader scrolled back or chose a search result.
            .onScrollGeometryChange(for: CGFloat.self) { geometry in
                max(0, geometry.contentSize.height - geometry.visibleRect.height)
            } action: { _, distance in
                if distance > 0 && !scrolling && !awayFromEnd { scroll.scrollTo("end", anchor: .bottom) }
            }
            .overlay(alignment: .bottomTrailing) {
                if awayFromEnd && !history.isEmpty {
                    Button("Latest message", systemImage: "arrow.down") {
                        awayFromEnd = false
                        scroll.scrollTo("end", anchor: .bottom)
                    }
                    .labelStyle(.iconOnly).buttonStyle(.glass).controlSize(.large)
                    .buttonBorderShape(.circle).padding(10)
                }
            }
            .onChange(of: history.last?.id, initial: true) { previous, _ in
                if previous == nil || (!awayFromEnd && !scrolling) { scroll.scrollTo("end", anchor: .bottom) }
            }
            .onChange(of: jump) { _, id in
                guard let id else { return }
                awayFromEnd = id != history.last?.id
                scroll.scrollTo(id, anchor: .top)
                jump = nil
            }
            .refreshable { revision = UUID() }
        }
    }

    @ViewBuilder private var intro: some View {
        if let target = draft.target, receipt == nil {
            ContentUnavailableView {
                Label("Continue in this helper", systemImage: "bubble.left.and.bubble.right")
            } description: {
                Text("Open the terminal to see earlier messages or send a follow-up here.")
            } actions: {
                Button("Open terminal") {
                    host.select(target)
                    dismiss()
                }
            }
        } else if draft.provider.isEmpty {
            ContentUnavailableView(
                "No agents found", systemImage: "bubble.left.and.bubble.right",
                description: Text("Install an agent on your computer or open an existing conversation."))
        } else if requireLogin {
            ContentUnavailableView("Sign in on the computer", systemImage: "person.crop.circle.badge.exclamationmark")
        } else {
            ConversationStart(
                folder: host.facts[parent]?.folder ?? "", edits: draft.editing,
                suggestions: draft.text.isEmpty && !composing && !draft.sending
            ) { message in
                guard !draft.sending, draft.text.isEmpty else { return }
                draft.text = message
                composing = true
            }
        }
    }

    private var inboxList: some View {
        List {
            ForEach(inbox) { turn in
                Button {
                    remember(turn)
                    choose(turn.terminal)
                } label: {
                    VStack(alignment: .leading, spacing: 6) {
                        HStack {
                            Text(verbatim: turn.agent).bold()
                            Spacer()
                            Text(turn.label).font(.caption)
                        }
                        Text(verbatim: turn.answer).font(.callout).lineLimit(3).foregroundStyle(.secondary)
                    }
                }.buttonStyle(.plain)
                    .swipeActions {
                        if !turn.pending && turn.state != .needsInput && turn.state != .paused {
                            Button("Collect", systemImage: "checkmark") { control(.collected(turn.id)) }
                        }
                    }
            }
        }
        .refreshable { revision = UUID() }
        .overlay { if inbox.isEmpty && !updating { ContentUnavailableView("Inbox is empty", systemImage: "tray") } }
    }

    private func canUse(_ review: DraftReview) -> Bool {
        readyHistory && review.computer.resolve(fleet) === host && review.turn == (waiting ?? history.last)
            && !draft.sending && !uploading && draft.body.utf8.elementsEqual(review.body.utf8)
    }

    private func reviewDraft(_ review: DraftReview) -> some View {
        let turn = review.turn
        return VStack(spacing: 0) {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(verbatim: [fleet.computerName(host), turn.agent, turn.model].filter { !$0.isEmpty }
                        .joined(separator: " · ")).font(.subheadline.weight(.medium)).foregroundStyle(theme.muted)
                    Text(verbatim: turn.question).fontWeight(.medium)
                    if !turn.answer.isEmpty { Text(verbatim: turn.answer).textSelection(.enabled) }
                    Divider()
                    Label("Draft", systemImage: "pencil").font(.headline)
                    Text(verbatim: review.body).textSelection(.enabled)
                    if turn.state == .needsInput && turn.task {
                        Text("May edit files").foregroundStyle(StatusInk.waiting.color)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).padding()
            }
            if !canUse(review) && !updating {
                Text("The conversation changed. Review the latest message before sending.")
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color).padding(.horizontal)
            }
            Button {
                // Another client can answer again while this sheet is open.
                guard canUse(review) else { return }
                let reply = turn.state == .needsInput
                draft.moveHere(reply ? turn.id : nil, following: reply ? nil : turn.id)
                reviewing = nil
            } label: {
                Text("Use draft here").frame(maxWidth: .infinity, minHeight: 36)
            }
            .prominentAction().disabled(!canUse(review)).padding()
        }
        .sheetTitle("Review draft")
    }

    private var fileSource: Terminal? {
        if let target = draft.target {
            guard let expected = history.last?.folder else { return nil }
            return [target, parent].compactMap { host.terminals[$0] }.first {
                $0.facts.folder.utf8.elementsEqual(expected.utf8)
            }
        }
        return host.terminals[parent]
    }

    private var referencesValid: Bool {
        draft.files.allSatisfy { file in
            guard let source = file.source else { return true }
            guard let live = fileSource else { return false }
            return source == ProjectSource(host, live)
        }
    }

    private var editor: some View {
        VStack(alignment: .leading, spacing: 4) {
            if let id = draft.target, let message = draft.recalled[id] {
                HStack {
                    VStack(alignment: .leading, spacing: 4) {
                        Text("Recalled message").font(.caption.weight(.medium)).foregroundStyle(theme.muted)
                        Text(verbatim: message.question).font(.footnote).lineLimit(2)
                    }
                    Spacer()
                    Menu {
                        Button("Restore draft") {
                            if draft.restore(id, answering: waiting != nil) { composing = true }
                        }.disabled(!draft.body.isEmpty || waiting != nil)
                        Button("Copy") { UIPasteboard.general.string = message.question }
                        Button("Discard draft", role: .destructive) { draft.recalled[id] = nil }
                    } label: {
                        Label("Draft options", systemImage: "ellipsis.circle").labelStyle(.iconOnly).frame(
                            width: 44, height: 44)
                    }
                }
            }
            if draft.hasMoved(from: waiting?.id, following: following) {
                VStack(alignment: .leading, spacing: 4) {
                    Text(
                        waiting?.task == true
                            ? "This draft was for another message. This task can edit files."
                            : "This draft was for another message."
                    )
                    .font(.footnote).foregroundStyle(StatusInk.waiting.color)
                    HStack {
                        if draft.target != nil {
                            Button {
                                guard readyHistory, let turn = waiting ?? history.last else { return }
                                composing = false
                                reviewing = DraftReview(computer: InboxTarget(host), turn: turn, body: draft.body)
                            } label: {
                                Text("Review draft").frame(minHeight: 44).contentShape(.rect)
                            }
                            .disabled(!readyHistory || uploading)
                        } else {
                            Button("Use draft here") { draft.moveHere(nil) }.frame(minHeight: 44)
                        }
                        Spacer()
                        Button("Copy draft", systemImage: "doc.on.doc") { UIPasteboard.general.string = draft.body }
                            .labelStyle(.iconOnly).buttonStyle(IconAction())
                    }
                }
            }
            if composing, let query = draft.fileQuery, let live = fileSource {
                ProjectMentions(host: host, terminal: live, query: query) { file in
                    guard fileSource === live, file.source == ProjectSource(host, live) else { return }
                    draft.mention(file, replacing: query)
                }
            }
            if !draft.files.isEmpty {
                DraftReferences(draft: draft)
                if !referencesValid && !updating {
                    Text("The project changed. Remove the file path and choose it again.")
                        .font(.footnote).foregroundStyle(StatusInk.waiting.color)
                }
            }
            if draft.body.utf8.count > 14000 {
                Text(verbatim: "\(draft.body.utf8.count)/16384").font(.caption.monospacedDigit())
                    .foregroundStyle(draft.body.utf8.count > 16384 ? StatusInk.error.color : .secondary)
            }
            VStack(alignment: .leading, spacing: 2) {
                messageField
                if waiting?.task ?? draft.editing {
                    Label("May edit files", systemImage: "pencil")
                        .font(.caption).foregroundStyle(StatusInk.waiting.color).padding(.horizontal, 6)
                }
                if size.isAccessibilitySize { modePicker }
                HStack(spacing: 4) {
                    DraftAttachmentButton(
                        host: host, terminal: terminal, busy: $uploading, insert: { draft.files.append($0) },
                        includeOutput: {
                            draft.appendScreen($0)
                            composing = true
                        }
                    )
                    .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    if !size.isAccessibilitySize { modePicker }
                    Spacer(minLength: 0)
                    VoiceButton(draft: messageText) {
                        speech.stopSpeaking(at: .immediate)
                        composing = false
                    }
                    sendButton
                }
            }
            .padding(.horizontal, 8).padding(.vertical, 7)
            .background(.primary.opacity(0.06), in: .rect(cornerRadius: 24))
            .overlay {
                RoundedRectangle(cornerRadius: 24)
                    .strokeBorder(composing ? theme.tint.opacity(0.55) : .primary.opacity(0.1))
                    .allowsHitTesting(false)
            }
        }
        .padding(.horizontal, 12).padding(.bottom, 8)
        .disabled(draft.sending)
    }

    private var messageField: some View {
        HStack(alignment: .top, spacing: 0) {
            TextField("Message or @file", text: messageText, axis: .vertical).focused($composing)
                .lineLimit(1...(size.isAccessibilitySize ? 2 : 5))
                .padding(.horizontal, 9).padding(.vertical, 9).frame(minHeight: 44).contentShape(.rect)
                .accessibilityIdentifier("agent-message")
            if draft.text.contains("\n") || draft.text.utf8.count > 72 {
                Button("Expand draft", systemImage: "arrow.up.left.and.arrow.down.right") {
                    composing = false
                    expanded = true
                }.buttonStyle(IconAction()).labelStyle(.iconOnly)
                    .accessibilityIdentifier("expand-agent-message")
            }
            if !starting {
                DraftRecovery(terminal: terminal, editor: .agent, focus: $composing).disabled(uploading)
            }
            if !starting && draft.target == nil {
                Toggle(isOn: $draft.separate) {
                    Label("New tab", systemImage: "plus.rectangle.on.rectangle")
                }.toggleStyle(.button).labelStyle(.iconOnly).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                    .frame(minWidth: 44, minHeight: 44).accessibilityIdentifier("agent-new-tab")
            }
        }
    }

    @ViewBuilder private var modePicker: some View {
        if waiting != nil {
            Label("Answer the agent’s question", systemImage: "questionmark.bubble")
                .font(.footnote).foregroundStyle(theme.muted).lineLimit(size.isAccessibilitySize ? nil : 2)
        } else if !draft.hasMoved(from: nil, following: following) {
            Picker("Mode", selection: $draft.editing) {
                Text("Ask").tag(false)
                Text("Task").tag(true)
            }
            .pickerStyle(.segmented).frame(maxWidth: size.isAccessibilitySize ? .infinity : 158)
        }
    }

    private var sendButton: some View {
        Button(action: send) {
            if draft.sending {
                ProgressView().controlSize(.small).frame(width: 44, height: 44)
            } else {
                Image(systemName: "arrow.up").font(.headline.weight(.bold))
                    .foregroundStyle(theme.sheet).frame(width: 40, height: 40)
                    .background(theme.tint, in: .circle)
                    .frame(width: 44, height: 44).contentShape(.rect)
            }
        }.buttonStyle(.plain).disabled(!available).opacity(available || draft.sending ? 1 : 0.45)
            .keyboardShortcut(.return, modifiers: .command)
            .accessibilityLabel("Send").accessibilityIdentifier("agent-send")
    }

    private func choose(_ id: TerminalID?) {
        guard !draft.sending else { return }
        draft.target = id
        showingInbox = false
        history = []
        loaded = nil
        draft.editing = false
        revision = UUID()
    }

    private func remember(_ turn: Turn) {
        guard host.profile.receipts[turn.terminal] != turn.id else { return }
        host.profile.receipts[turn.terminal] = turn.id
        host.changed?()
    }

    private func models() async {
        let token = modelRevision
        let name = draft.provider
        choices = []
        requireLogin = false
        modelLoading = false
        modelUnavailable = false
        guard !name.isEmpty, host.canInteract else { return }
        modelLoading = true
        defer { if token == modelRevision { modelLoading = false } }
        do {
            guard case .text(let text) = try await host.request(.models(name)),
                name == draft.provider, !Task.isCancelled, token == modelRevision
            else { return }
            requireLogin = text.trimmingCharacters(in: .whitespacesAndNewlines) == "sign-in"
            choices = ModelChoice.parse(text)
            let current = ModelSelection(id: draft.model, effort: draft.effort)
            let restored = (host.lastModels[name] ?? current).validated(with: choices)
            draft.model = restored.id
            draft.effort = restored.effort
        } catch {
            if !Task.isCancelled, token == modelRevision {
                modelUnavailable = true
            }
        }
    }

    private func observe() async {
        guard phase == .active, host.canInteract else { return }
        let token = revision
        let connection = InboxTarget(host)
        let focus = draft.target
        func current() -> Bool {
            !Task.isCancelled && token == revision && focus == draft.target && connection.resolve(fleet) === host
        }
        updating = true
        loaded = nil
        defer { if token == revision { updating = false } }
        do {
            while current() {
                let inboxRevision = host.layout.inboxRevision
                let modern = inboxRevision != 0
                if modern {
                    guard case .turns(let turns) = try await host.request(.agentOverview), current() else { return }
                    linked = turns
                    if terminal.facts.conversation {
                        openingParent = turns.first(where: { $0.terminal == terminal.id })?.parent
                    }
                    if let focus, let latest = turns.first(where: { $0.terminal == focus && $0.parent == parent }) {
                        remember(latest)
                    }
                }
                if let receipt, case .turns(let turns) = try await host.request(.history(receipt)) {
                    guard current(), !turns.isEmpty, turns.allSatisfy({ $0.terminal == focus && $0.parent == parent })
                    else { return }
                    history = turns
                    if let last = turns.last { remember(last) }
                    if host.layout.inboxRevision == inboxRevision { loaded = conversationChange }
                } else if focus != nil {
                    history = []
                }
                if modern && !showingInbox {
                    inbox = linked.filter {
                        $0.parent == parent
                            && ($0.state == .needsInput || ($0.unread && !$0.pending && $0.state != .paused))
                    }
                } else if case .turns(let entries) = try await host.request(.inbox(parent)) {
                    guard current() else { return }
                    inbox = entries
                }
                updating = false
                // Keep older hosts usable without periodic requests on a
                // revision-aware connection. A new status wakes this view.
                if modern || (!history.contains(where: \.pending) && !showingInbox) { return }
                try await Task.sleep(for: .milliseconds(showingInbox ? 3000 : 1250))
            }
        } catch { if current() { issue = error.localizedDescription } }
    }

    private func send() {
        guard available else { return }
        composing = false
        awayFromEnd = false
        let model = draft.target == nil ? selection?.setting(provider: draft.provider, level: draft.effort) ?? "" : ""
        let destination = InboxTarget(host)
        let source = parent
        let original = draft.target
        let pendingAnswer = waiting
        let previous = following
        guard original == nil || pendingAnswer != nil || previous != nil else { return }
        let body = draft.body
        let edits = pendingAnswer?.task ?? draft.editing
        let target = provider
        let modern = host.layout.inboxRevision != 0
        let request = draft.request(
            for: .init(
                parent: source, program: target, model: model,
                body: body, edits: edits, reply: pendingAnswer?.id,
                separate: original == nil && (draft.separate || starting) ? true : nil,
                following: previous), human: modern)
        let key = draft.last?.key
        draft.sending = true
        Task {
            defer { draft.sending = false }
            do {
                guard destination.resolve(fleet) === host, host.terminals[terminal.id] === terminal,
                    original == draft.target, parent == source, waiting?.id == pendingAnswer?.id, following == previous,
                    referencesValid, draft.body.utf8.elementsEqual(body.utf8), key == draft.last?.key
                else { throw AgentMailbox.Failure.offline }
                guard case .turns(let turns) = try await host.request(request), turns.count == 1,
                    let turn = turns.first,
                    destination.resolve(fleet) === host, host.terminals[terminal.id] === terminal,
                    turn.parent == source,
                    original == nil ? turn.agent == target : turn.terminal == original,
                    turn.key == key, !turn.id.isEmpty, turn.question.utf8.elementsEqual(body.utf8),
                    turn.task == edits, previous == nil || (turn.isUser && turn.id != previous),
                    pendingAnswer == nil || !modern || turn.isUser
                else {
                    throw AgentMailbox.Failure.unknown
                }
                remember(turn)
                guard key == draft.last?.key, draft.body.utf8.elementsEqual(body.utf8) else {
                    revision = UUID()
                    return
                }
                draft.sent()
                if starting {
                    // An acknowledgement may arrive after leaving this
                    // sheet, switching tabs, or replacing the connection.
                    guard case .newConversation(host.id, terminal.id) = fleet.panel,
                        fleet.currentTerminal === terminal, fleet.acceptsNavigation
                    else { return }
                    fleet.panel = nil
                    host.selectOpened(turn.terminal)
                    return
                }
                draft.target = turn.terminal
                if let answered = pendingAnswer { history.removeAll { $0.id == answered.id } }
                if !history.contains(where: { $0.id == turn.id }) { history.append(turn) }
                revision = UUID()
            } catch BridgeFailure.remote("malformed request") where (starting || draft.separate) && original == nil {
                issue = String(localized: "Update Moonship on this computer to open a separate tab.")
            } catch BridgeFailure.remote("malformed request") where previous != nil {
                issue = String(localized: "Update Moonship on this computer to continue the conversation.")
            } catch BridgeFailure.remote("the conversation has changed") {
                issue = String(localized: "The conversation changed. Review the latest message before sending.")
                revision = UUID()
            } catch {
                issue = error.localizedDescription
                revision = UUID()
            }
        }
    }

    private func recall(_ turn: Turn) {
        guard !draft.sending, !uploading, host.canInteract, draft.recalled[turn.terminal] == nil,
            draft.target == turn.terminal, turn.state == .queued || turn.state == .paused
        else { return }
        draft.sending = true
        Task {
            defer {
                draft.sending = false
                revision = UUID()
            }
            do {
                guard case .turns(let turns) = try await host.request(.cancel(parent, turn.id, true)),
                    let received = turns.first, received.id == turn.id, received.terminal == turn.terminal,
                    received.state == .cancelled, !received.ran
                else { throw BridgeFailure.malformed }
                draft.recalled[turn.terminal] = .init(question: received.question, task: received.task)
                if draft.restore(turn.terminal, answering: waiting != nil) { composing = true }
            } catch { issue = error.localizedDescription }
        }
    }

    private func control(_ request: Request) {
        Task {
            do {
                _ = try await host.request(request)
                revision = UUID()
            } catch { issue = error.localizedDescription }
        }
    }

    private func speak(_ text: String) {
        if speech.isSpeaking {
            speech.stopSpeaking(at: .immediate)
            return
        }
        let utterance = AVSpeechUtterance(string: text)
        if let language = NLLanguageRecognizer.dominantLanguage(for: text) {
            utterance.voice = AVSpeechSynthesisVoice(language: language.rawValue)
        }
        speech.speak(utterance)
    }
}
