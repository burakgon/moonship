import MoonshipBridge
import SwiftUI

struct AgentInboxView: View {
    var pushed = false
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @Environment(\.scenePhase) private var phase
    @Environment(\.dynamicTypeSize) private var size
    @State private var filter: InboxEntry.Group?
    @State private var query = ""
    @State private var selection: InboxEntry?
    @State private var notice: InboxKey?
    private var mailbox: AgentMailbox { fleet.mailbox }
    private struct Refresh: Equatable {
        let available: Bool
        let hosts: [InboxObservation]
        let changes: Int
    }
    private var refresh: Refresh {
        let ready = fleet.started && !fleet.locked && !fleet.finished && !fleet.suspended && phase == .active
        return Refresh(available: ready, hosts: fleet.computers.map(InboxObservation.init), changes: mailbox.changes)
    }

    var body: some View {
        let entries = mailbox.items(fleet)
        let search = CommandSearch(query)
        let visible = entries.filter { (filter == nil || filter == $0.group) && $0.matches(search) }
        List {
            Section {
                filters(entries)
            }.listRowInsets(EdgeInsets()).listRowBackground(Color.clear)
            if let notice {
                if let result = entries.first(where: { $0.id == notice && !$0.unsent }) {
                    Button {
                        selection = result
                        self.notice = nil
                    } label: {
                        HStack(spacing: 9) {
                            Label("Reply sent", systemImage: "checkmark.circle.fill")
                                .foregroundStyle(StatusInk.finished.color)
                            Spacer()
                            Image(systemName: "chevron.right").font(.caption.bold()).foregroundStyle(.secondary)
                        }
                    }
                    .font(.subheadline)
                    .accessibilityHint("Open the conversation")
                    .accessibilityIdentifier("inbox-notice")
                } else {
                    Label("Reply sent", systemImage: "checkmark.circle.fill")
                        .font(.subheadline).foregroundStyle(StatusInk.finished.color)
                        .accessibilityIdentifier("inbox-notice")
                }
            }
            ForEach(fleet.computers) { host in
                if let problem = mailbox.issues[host.id] {
                    Section {
                        Text(verbatim: host.profile.name).bold()
                        Text(verbatim: problem).font(.callout)
                        Button("Try again", systemImage: "arrow.clockwise") {
                            Task { await mailbox.refresh(host, in: fleet, force: true) }
                        }
                    }
                }
            }
            if visible.isEmpty && mailbox.issues.isEmpty {
                Section {
                    if !mailbox.loading.isEmpty {
                        HStack {
                            Spacer()
                            ProgressView("Loading conversations…")
                            Spacer()
                        }.padding()
                    } else if !search.isEmpty || filter != nil {
                        ContentUnavailableView {
                            Label("No matching tasks", systemImage: "magnifyingglass")
                        } actions: {
                            Button("Clear filters") {
                                query = ""
                                filter = nil
                            }
                        }
                    } else {
                        ContentUnavailableView {
                            Label("Inbox is empty", systemImage: "tray")
                        } description: {
                            Text("Questions, approvals and results from connected computers appear here.")
                        } actions: {
                            if let host = fleet.current, host.canInteract, host.profile.mode == .moonship,
                                let id = host.selected
                            {
                                Button("Message an agent", systemImage: "square.and.pencil") {
                                    fleet.panel = .agents(host.id, id)
                                }
                                .buttonStyle(.bordered)
                            } else {
                                Button("Computers", systemImage: "laptopcomputer") { fleet.panel = .connections }
                            }
                        }
                    }
                }.listRowBackground(Color.clear)
            }
            ForEach(InboxEntry.Group.allCases) { section in
                let items = visible.filter { $0.group == section }
                if !items.isEmpty {
                    Section {
                        ForEach(items) { item in
                            Button {
                                selection = item
                                notice = nil
                            } label: {
                                InboxCell(item: item, draft: mailbox.hasDraft(item.id))
                            }
                            .buttonStyle(.plain)
                            .accessibilityIdentifier("inbox-row-\(item.id.terminal)")
                        }
                    } header: {
                        HStack {
                            Text(section.title)
                            Text(items.count.formatted()).monospacedDigit()
                        }
                    }
                }
            }
        }
        .navigationTitle("Agent Inbox").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let host = fleet.current, host.profile.mode == .moonship, let terminal = host.selectedTerminal {
                ToolbarItem(placement: .primaryAction) { AgentTabLink(host: host, terminal: terminal) }
            }
            if !pushed {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Close", systemImage: "xmark") { dismiss() }.keyboardShortcut(.cancelAction)
                }
            }
        }
        .navigationDestination(
            isPresented: Binding(
                get: { selection != nil },
                set: {
                    if !$0 {
                        selection = nil
                        mailbox.tidy()
                    }
                })
        ) {
            if let selection {
                InboxDetail(item: selection, draft: mailbox.draft(selection)) { message in
                    self.selection = nil
                    self.notice = message
                    mailbox.tidy()
                }
            }
        }
        .scrollDismissesKeyboard(.immediately)
        .listFilter("Search tasks, agents or computers", text: $query, id: "inbox")
        .task(id: refresh) {
            if refresh.available { await reload() }
        }
        .refreshable { await reload(force: true) }
    }
    private func reload(force: Bool = false) async {
        let box = mailbox
        let window = fleet
        let sources = window.computers.filter { $0.profile.mode == .moonship }
        await withTaskGroup(of: Void.self) { group in
            for host in sources {
                group.addTask { [box, window, host, force] in
                    guard !Task.isCancelled else { return }
                    await box.refresh(host, in: window, force: force)
                }
            }
        }
    }
    @ViewBuilder private func filters(_ entries: [InboxEntry]) -> some View {
        let value = Binding(
            get: { filter },
            set: {
                filter = $0
                notice = nil
            })
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 7) {
                chip("All", nil, count: entries.count)
                ForEach(InboxEntry.Group.allCases) { group in
                    chip(group.title, group, count: entries.filter { $0.group == group }.count)
                }
            }.fixedSize()
            HStack(spacing: 4) {
                chip("All", nil, count: 0, compact: true)
                ForEach(InboxEntry.Group.allCases) { group in
                    chip(group.title, group, count: 0, compact: true)
                }
            }.fixedSize()
            Picker("Show", selection: value) {
                Text("All").tag(Optional<InboxEntry.Group>.none)
                ForEach(InboxEntry.Group.allCases) { group in Text(group.title).tag(Optional(group)) }
            }.pickerStyle(.menu).frame(minHeight: 44)
        }
    }
    private func chip(_ text: LocalizedStringKey, _ group: InboxEntry.Group?, count: Int, compact: Bool = false)
        -> some View
    {
        let chosen = group == filter
        return Button {
            filter = chosen ? nil : group
            notice = nil
        } label: {
            HStack(spacing: 6) {
                Text(text)
                if count > 0 { Text(count.formatted()).monospacedDigit() }
            }.font(compact ? .footnote.weight(.medium) : .subheadline.weight(.medium)).fixedSize()
                .foregroundStyle(chosen ? theme.tint : theme.muted)
                .padding(.horizontal, compact ? 10 : 13).frame(minWidth: 44, minHeight: 38)
                .background(chosen ? theme.tint.opacity(0.16) : Color.secondary.opacity(0.11), in: Capsule())
                .overlay { if chosen { Capsule().stroke(theme.tint.opacity(0.7)) } }
                .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain).accessibilityAddTraits(chosen ? .isSelected : [])
        .accessibilityIdentifier("inbox-filter-\(group?.rawValue ?? -1)")
    }
}

private struct InboxCell: View {
    let item: InboxEntry
    let draft: Bool
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.theme) private var theme
    private var large: Bool { size >= .xxLarge }
    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            if !large {
                Image(systemName: item.symbol)
                    .font(.body.weight(.medium)).foregroundStyle(item.color)
                    .frame(width: 36, height: 36).background(item.color.opacity(0.12), in: .rect(cornerRadius: 11))
                    .accessibilityHidden(true)
            }
            VStack(alignment: .leading, spacing: 5) {
                ViewThatFits(in: .horizontal) {
                    HStack {
                        source.fixedSize()
                        Spacer(minLength: 6)
                        status.fixedSize()
                    }
                    VStack(alignment: .leading, spacing: 3) {
                        source
                        status
                    }
                }.font(.caption.weight(.semibold))
                Text(verbatim: item.title).font(.headline).multilineTextAlignment(.leading)
                    .lineLimit(large ? nil : 2)
                if !item.subtitle.isEmpty {
                    Text(verbatim: item.subtitle).font(.subheadline).foregroundStyle(theme.muted)
                        .lineLimit(large ? nil : 2)
                }
                HStack(spacing: 5) {
                    if draft { Label("Draft", systemImage: "pencil").foregroundStyle(theme.tint) }
                    Text(verbatim: item.hostName + " · #\(item.id.terminal)").lineLimit(large ? nil : 1)
                }.font(.caption).foregroundStyle(theme.muted)
            }.frame(maxWidth: .infinity, alignment: .leading)
            if !large {
                Image(systemName: "chevron.right").font(.caption.weight(.semibold)).foregroundStyle(.tertiary)
                    .frame(maxHeight: .infinity).accessibilityHidden(true)
            }
        }.padding(.vertical, 5).contentShape(.rect).accessibilityElement(children: .combine)
    }

    private var source: some View {
        Text(verbatim: item.agent.isEmpty ? String(localized: "Terminal") : item.agent).foregroundStyle(theme.muted)
    }
    private var status: some View {
        Group {
            if item.unsent {
                Text("Unsent reply")
            } else if let turn = item.turn {
                Text(turn.label)
            } else if let facts = item.facts {
                if facts.questions > 1 && facts.attentionKind == "question" {
                    Text("\(Int(facts.questions)) questions")
                } else {
                    Text(verbatim: facts.statusLine(includeApp: false))
                }
            }
        }.foregroundStyle(item.color)
    }
}

private struct InboxDetail: View {
    let item: InboxEntry
    @Bindable var draft: InboxDraft
    let completed: (InboxKey?) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var size
    @State private var full: Turn?
    @State private var updating = false
    @State private var issue: String?
    @State private var stop: Turn?
    @State private var discard = false
    @State private var webLink: WebInvitation?
    @FocusState private var writing: Bool
    private var mailbox: AgentMailbox { fleet.mailbox }
    private var host: Computer? { item.target.resolve(fleet) }
    private var current: Facts? { host?.facts[item.id.terminal] }
    private var busy: Bool { mailbox.sending.contains(item.id) }
    private var valid: Bool {
        mailbox.canChange(item, full, in: fleet) && phase == .active && issue == nil
    }
    private var answering: Bool { !item.unsent && full?.state == .needsInput }
    private var canSend: Bool {
        answering && valid && !draft.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
            && draft.text.utf8.count <= 16384
    }
    private struct Refresh: Equatable {
        var revision: UInt64?
        var foreground: Bool
    }
    var body: some View {
        ScrollView {
            VStack(alignment: .leading, spacing: 19) {
                if !writing || !answering { metadata }
                if let message = issue {
                    Label {
                        Text(verbatim: message)
                    } icon: {
                        Image(systemName: "exclamationmark.circle")
                    }.foregroundStyle(StatusInk.error.color)
                    if !item.unsent && host != nil {
                        Button("Refresh", systemImage: "arrow.clockwise") { Task { await load() } }.disabled(
                            updating || busy)
                    }
                }
                if let turn = full ?? item.turn { conversation(turn) } else { interactive }
                if !answering && !draft.text.isEmpty && !busy {
                    VStack(alignment: .leading, spacing: 10) {
                        Label("Unsent reply", systemImage: "square.and.pencil").foregroundStyle(StatusInk.waiting.color)
                            .font(.headline)
                        Text("Your reply is saved in this window. Reopen the conversation before sending.").font(
                            .callout)
                        Text(verbatim: draft.text).textSelection(.enabled)
                        HStack {
                            Button("Copy draft") { UIPasteboard.general.string = draft.text }
                            Spacer()
                            Button("Discard draft", role: .destructive) { discard = true }
                        }.frame(minHeight: 44)
                    }
                }
                if !item.unsent && item.turn != nil && !writing { destinations }
            }.padding(.horizontal, 20).padding(.vertical, 14).frame(maxWidth: 700, alignment: .leading)
                .frame(maxWidth: .infinity)
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            if answering { editor }
        }
        .scrollDismissesKeyboard(.interactively)
        .navigationTitle(item.agent.isEmpty ? String(localized: "Terminal") : item.agent)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if let turn = full, !item.unsent {
                ToolbarItem(placement: .primaryAction) {
                    Menu {
                        Button("Copy", systemImage: "doc.on.doc") {
                            UIPasteboard.general.string = turn.answer.isEmpty ? turn.question : turn.answer
                        }
                        if turn.pending || turn.state == .needsInput || turn.state == .paused {
                            Button("Stop", systemImage: "stop.circle", role: .destructive) { stop = turn }
                                .disabled(!valid || turn.state == .stopping)
                        }
                    } label: {
                        Label("More", systemImage: "ellipsis.circle")
                    }
                    .accessibilityIdentifier("inbox-actions")
                }
            }
        }
        .task(id: Refresh(revision: host?.layout.inboxRevision, foreground: phase == .active)) {
            if phase == .active && !busy { await load() }
        }
        .confirmationDialog(
            "Stop this turn?", isPresented: Binding(get: { stop != nil }, set: { if !$0 { stop = nil } }),
            presenting: stop
        ) { turn in
            Button("Stop", role: .destructive) { act(.stop, turn: turn) }
            Button("Cancel", role: .cancel) {}
        } message: { _ in
            Text("A running task may have already changed files.")
        }
        .confirmationDialog("Discard draft", isPresented: $discard) {
            Button("Discard draft", role: .destructive) {
                mailbox.discard(item.id)
                completed(nil)
            }
            Button("Cancel", role: .cancel) {}
        }
        .webDestinations($webLink)
        .interactiveDismissDisabled(busy)
    }
    private var metadata: some View {
        VStack(alignment: .leading, spacing: 6) {
            Label {
                Text(verbatim: item.hostName + " · #\(item.id.terminal)")
            } icon: {
                Image(systemName: "laptopcomputer")
            }
            .foregroundStyle(theme.muted).font(.subheadline)
            if let t = full ?? item.turn {
                HStack {
                    let mode = t.task ? Text("Task") : Text("Ask")
                    Text("\(mode) · \(Text(t.label))")
                    if updating || busy { ProgressView().controlSize(.small) }
                }.font(.subheadline.weight(.semibold)).foregroundStyle(item.color)
            }
        }
    }
    @ViewBuilder private func conversation(_ turn: Turn) -> some View {
        let prompt = turn.state == .needsInput || turn.state == .clarified
        if !turn.answer.isEmpty {
            VStack(alignment: .leading, spacing: 9) {
                if !writing || !prompt {
                    Text(prompt ? LocalizedStringKey("Question for you") : LocalizedStringKey("Result")).font(.headline)
                }
                AgentAnswer(text: turn.answer) { url in
                    if let host { webLink = WebInvitation(url, host: host, terminal: host.terminals[turn.terminal]) }
                }
            }
        }
        VStack(alignment: .leading, spacing: 7) {
            Text("Original request").font(.subheadline.weight(.medium)).foregroundStyle(theme.muted)
            Text(verbatim: turn.question).textSelection(.enabled)
        }
        if !turn.folder.isEmpty {
            VStack(alignment: .leading, spacing: 7) {
                Text("Project folder").font(.subheadline.weight(.medium)).foregroundStyle(theme.muted)
                Text(verbatim: ReviewSource.visible(turn.folder)).font(.footnote.monospaced()).textSelection(.enabled)
            }
        }
        if !turn.model.isEmpty { Text(verbatim: turn.model).font(.footnote).foregroundStyle(theme.muted) }
        if turn.state == .paused {
            Button("Resume queue", systemImage: "play.fill") { act(.resume, turn: turn) }
                .buttonStyle(.borderedProminent).disabled(!valid)
        }
        if turn.state == .answered && turn.unread {
            Label("The requesting agent can still collect this result.", systemImage: "tray.full")
                .font(.footnote).foregroundStyle(theme.muted)
        }
    }
    @ViewBuilder private var interactive: some View {
        VStack(alignment: .leading, spacing: 13) {
            Text(verbatim: current?.displayName ?? item.title).font(.title2.weight(.semibold))
            if let facts = current {
                Text(verbatim: facts.subtitle).font(.subheadline.weight(.semibold)).foregroundStyle(facts.accent)
                if !facts.message.isEmpty { Text(verbatim: facts.message).textSelection(.enabled) }
                if facts.attentionStatus == "blocked" {
                    switch facts.attentionKind {
                    case "permission": Text("Review this request in the terminal. Only you can approve it.")
                    case "auth": Text("Sign in on the original terminal. Keep passwords and codes there.")
                    default: Text("Answer in the agent’s terminal.")
                    }
                }
            }
        }
        destinations
        if item.facts?.questions ?? 0 > 0 {
            if current?.questionRevision == item.facts?.questionRevision {
                Button("Hide reminder", systemImage: "bell.slash") { act(.dismiss, turn: nil) }
                    .disabled(!valid).frame(minHeight: 44).accessibilityIdentifier("inbox-hide")
                Text("This only clears the reminder. The agent keeps waiting.").font(.footnote).foregroundStyle(
                    theme.muted)
            } else {
                Text("This request changed. Review it again before sending.").font(.footnote)
            }
        }
    }
    @ViewBuilder private var destinations: some View {
        if let current = item.live(fleet) {
            Button {
                visit(current, id: item.id.terminal)
            } label: {
                Label("Open terminal", systemImage: "terminal").frame(maxWidth: .infinity, minHeight: 37)
            }.buttonStyle(.bordered).accessibilityIdentifier("inbox-open")
        }
        if let parent = item.live(fleet, parent: true), let turn = item.turn {
            Button("Go to parent", systemImage: "arrow.turn.up.left") {
                visit(parent, id: turn.parent, parent: true)
            }.frame(minHeight: 44)
        }
    }
    private var editor: some View {
        VStack(alignment: .leading, spacing: 8) {
            if full?.task == true {
                if writing {
                    Text("May edit files").font(.caption.weight(.medium)).foregroundStyle(StatusInk.waiting.color)
                } else {
                    Label("This reply continues a task that can edit files.", systemImage: "pencil")
                        .font(.footnote).foregroundStyle(StatusInk.waiting.color)
                }
            } else if !writing || !size.isAccessibilitySize {
                Text("Advice only · No edits").font(.footnote).foregroundStyle(theme.muted)
            }
            HStack(alignment: .bottom, spacing: 9) {
                TextField("Write a reply…", text: $draft.text, axis: .vertical).focused($writing)
                    .lineLimit(1...(size.isAccessibilitySize ? 2 : 5)).padding(.horizontal, 14).padding(.vertical, 11)
                    .background(.quinary, in: .rect(cornerRadius: 21)).accessibilityIdentifier("inbox-reply")
                    .disabled(busy)
                Button {
                    act(.reply, turn: full)
                } label: {
                    if busy {
                        ProgressView()
                    } else {
                        Image(systemName: "arrow.up.circle.fill").font(.system(size: 35, weight: .medium))
                    }
                }.buttonStyle(.plain).frame(width: 44, height: 44).contentShape(.rect)
                    .foregroundStyle(canSend ? theme.tint : theme.muted).disabled(!canSend)
                    .keyboardShortcut(.return, modifiers: .command)
                    .accessibilityLabel("Send reply").accessibilityIdentifier("inbox-send")
            }
            if draft.text.utf8.count > 16384 {
                Text("This text exceeds the 16 KB limit.").font(.caption).foregroundStyle(StatusInk.error.color)
            }
        }.padding(.horizontal, 16).padding(.vertical, 10).background(.bar)
    }
    private func load() async {
        if item.unsent { return }
        guard host != nil else {
            issue = AgentMailbox.Failure.offline.localizedDescription
            return
        }
        guard item.turn != nil else { return }
        updating = true
        defer { if !Task.isCancelled { updating = false } }
        do {
            let value = try await mailbox.detail(item, in: fleet)
            guard !Task.isCancelled else { return }
            full = value
            issue = nil
        } catch {
            if !Task.isCancelled { issue = error.localizedDescription }
        }
    }
    private func act(_ action: AgentMailbox.Action, turn: Turn?) {
        guard !busy, valid else { return }
        writing = false
        Task {
            do {
                let key = try await mailbox.change(action, item: item, turn: turn, in: fleet)
                completed(key)
            } catch { issue = error.localizedDescription }
        }
    }
    private func visit(_ computer: Computer, id: TerminalID, parent: Bool = false) {
        guard item.live(fleet, parent: parent) === computer else { return }
        fleet.panel = nil
        fleet.select(computer, id)
    }
}
