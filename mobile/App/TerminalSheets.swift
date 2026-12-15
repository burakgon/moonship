import MoonshipBridge
import SwiftUI

struct Rename: View {
    let host: Computer
    let id: TerminalID
    @State private var text = ""
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool

    var body: some View {
        Form {
            Section {
                TextField("Terminal name", text: $text).focused($focused).onSubmit(save)
            } footer: {
                Text("Leave it empty to follow the program title.")
            }
            Button("Save", action: save).disabled(!host.online)
        }
        .sheetTitle("Rename terminal")
        .presentationDetents([.medium, .large])
        .onAppear {
            text = host.facts[id]?.name ?? ""
            focused = true
        }
    }

    private func save() {
        host.perform(.rename(id, text))
        dismiss()
    }
}

struct Close: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    let host: Computer
    let id: TerminalID
    @State private var helpers = [TerminalID]()
    @State private var include = false
    @State private var foreground = ""
    @State private var busy = true
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        let drafts = ([id] + (include ? helpers : [])).flatMap { target in
            host.terminals[target]?.projectDrafts.filter(\.retained) ?? []
        }
        Form {
            Section {
                TerminalRow(host: host, id: id).accessibilityIdentifier("closing-terminal-\(id)")
                if host.shells.targets[id]?.program != nil {
                    Label(
                        "This detaches the client. The session stays on the computer.",
                        systemImage: "rectangle.portrait.and.arrow.right")
                } else if busy {
                    Label("Closing this terminal may end running work.", systemImage: "exclamationmark.triangle")
                        .foregroundStyle(StatusInk.waiting.color)
                }
                if !foreground.isEmpty { LabeledContent("Program", value: foreground) }
            }
            if !helpers.isEmpty {
                Section {
                    Toggle("Also close helpers", isOn: $include)
                    if include {
                        ForEach(helpers, id: \.self) { child in TerminalRow(host: host, id: child) }
                    }
                }
            }
            if !drafts.isEmpty {
                Section {
                    Text("Closing will discard local drafts for these files.")
                        .foregroundStyle(StatusInk.waiting.color)
                        .accessibilityIdentifier("closing-file-warning")
                    ForEach(drafts) { draft in
                        Text(verbatim: ReviewSource.visible(draft.file.path))
                            .font(.subheadline.monospaced())
                    }
                }
            }
        }
        .safeAreaInset(edge: .bottom, spacing: 0) {
            Button(role: .destructive) {
                if fleet.prepareClose(host, id: id, helpers: include ? helpers : []) { dismiss() }
            } label: {
                Text("Close terminal").fontWeight(.semibold).frame(maxWidth: .infinity, minHeight: 34)
            }
            .buttonStyle(.bordered).controlSize(.large)
            .disabled(!host.canInteract || host.terminals[id] == nil || drafts.contains(where: \.busy))
            .accessibilityIdentifier("confirm-close")
            .padding(.horizontal, 18).padding(.vertical, 8).background(.bar)
        }
        .navigationTitle("Close terminal?").navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .cancellationAction) {
                Button("Cancel", role: .cancel) { fleet.cancelCloseConfirmation() }
                    .accessibilityIdentifier("cancel-close").keyboardShortcut(.cancelAction)
            }
        }
        .presentationDetents(helpers.isEmpty && !type.isAccessibilitySize ? [.medium, .large] : [.large])
        .task {
            guard host.profile.mode == .moonship else { return }
            var tree: Set<TerminalID> = [id]
            for child in host.layout.ordered {
                if let parent = host.layout.parents[child], tree.contains(parent) {
                    tree.insert(child)
                    helpers.append(child)
                }
            }
            if case .foreground(let name, let running) = try? await host.request(.foreground(id)) {
                foreground = name
                busy = running
            }
        }
    }
}

struct OpenProgram: View {
    let host: Computer
    @State private var command = ""
    @State private var cwd = ""
    @State private var helper = false
    @Environment(\.dismiss) private var dismiss
    var body: some View {
        Form {
            Section("Shell command") {
                TextField("Command", text: $command, axis: .vertical).lineLimit(2...8)
                    .literalInput().font(.system(.body, design: .monospaced))
                TextField("Working folder", text: $cwd).literalInput()
                if host.selected != nil { Toggle("Open as helper", isOn: $helper) }
            }
            if !host.providers.isEmpty {
                Section("Installed agents") {
                    ForEach(host.providers, id: \.self) { provider in
                        Button(provider) { command = provider }
                    }
                }
            }
            Button("Open terminal", systemImage: "play.fill") {
                let args = command.isEmpty ? [] : ["/bin/sh", "-lc", command]
                if let id = host.selected, helper {
                    host.open(.helper(id, host.providers.contains(command) ? [command] : args, cwd))
                } else {
                    host.open(.open(args, cwd))
                }
                dismiss()
            }.disabled(!host.online || (!cwd.isEmpty && !cwd.hasPrefix("/")))
        }
        .onAppear { cwd = host.selectedTerminal?.facts.folder ?? "" }
        .sheetTitle("Run a program")
    }
}

/// Keep the three controls mounted during rotation. Moving the editor or the
/// attachment picker between branches would interrupt text entry or an upload.
private struct DraftLayout: Layout {
    let inline: Bool

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        proposal.replacingUnspecifiedDimensions(by: CGSize(width: 340, height: 320))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        guard subviews.count == 3 else { return }
        let header = subviews[0]
        let editor = subviews[1]
        let controls = subviews[2]
        let gap: CGFloat = inline ? 5 : 10
        let actionsWidth = inline ? min(bounds.width * 0.61, controls.sizeThatFits(.unspecified).width) : bounds.width
        let actionsSize = controls.sizeThatFits(.init(width: actionsWidth, height: nil))
        let headerWidth = inline ? max(0, bounds.width - actionsWidth - 10) : bounds.width
        let headerHeight = header.sizeThatFits(.init(width: headerWidth, height: nil)).height
        let bar = inline ? max(headerHeight, actionsSize.height) : headerHeight
        header.place(
            at: CGPoint(x: bounds.minX, y: bounds.minY + (bar - headerHeight) / 2),
            proposal: .init(width: headerWidth, height: headerHeight))
        let actionsY = inline ? bounds.minY + (bar - actionsSize.height) / 2 : bounds.maxY - actionsSize.height
        controls.place(
            at: CGPoint(x: bounds.maxX - actionsWidth, y: actionsY),
            proposal: .init(width: actionsWidth, height: actionsSize.height))
        let top = bounds.minY + bar + gap
        let bottom = inline ? bounds.maxY : actionsY - gap
        editor.place(
            at: CGPoint(x: bounds.minX, y: top),
            proposal: .init(width: bounds.width, height: max(0, bottom - top)))
    }
}

/// Keep both actions legible and the same size as a draft becomes sendable.
private struct DraftButton: ButtonStyle {
    @Environment(\.isEnabled) private var enabled
    @Environment(\.theme) private var theme
    let send: Bool
    let inline: Bool

    func makeBody(configuration: Configuration) -> some View {
        let ink = enabled ? (send ? Color.white : theme.tint) : theme.muted
        configuration.label
            .font(.body.weight(send ? .semibold : .medium))
            .foregroundStyle(ink)
            .padding(.horizontal, inline ? 10 : 16)
            .frame(minWidth: 44, minHeight: inline ? 44 : 48)
            .background {
                if enabled {
                    Capsule().fill(send ? Color.commandAccent : theme.tint.opacity(0.13))
                } else {
                    Capsule().strokeBorder(theme.muted.opacity(0.3))
                }
            }
            .contentShape(.capsule)
            .opacity(configuration.isPressed ? 0.65 : enabled ? 1 : 0.82)
    }
}

struct Composer: View {
    @Environment(\.dynamicTypeSize) private var type
    @Bindable var terminal: Terminal
    @Environment(\.theme) private var theme
    @State private var uploading = false
    @Environment(\.dismiss) private var dismiss
    @FocusState private var focused: Bool
    var body: some View {
        GeometryReader { space in
            let inline = space.size.height < 248 && space.size.width >= 455
            DraftLayout(inline: inline) {
                HStack(spacing: 8) {
                    Button("Close", systemImage: "xmark") { dismiss() }
                        .labelStyle(.iconOnly).buttonStyle(IconAction()).glassEffect()
                        .keyboardShortcut(.cancelAction)
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Compose").font(.headline).accessibilityAddTraits(.isHeader)
                        Text(verbatim: terminal.facts.displayName)
                            .font(.subheadline).foregroundStyle(theme.muted)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    .dynamicTypeSize(...DynamicTypeSize.xxLarge)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    DraftRecovery(terminal: terminal, editor: .command, focus: $focused)
                        .disabled(uploading)
                    VoiceButton(draft: $terminal.draft) { focused = false }
                        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                }
                TextEditor(text: $terminal.draft).font(.body).literalInput().focused($focused)
                    .scrollContentBackground(.hidden)
                    .overlay(alignment: .topLeading) {
                        if terminal.draft.isEmpty {
                            ViewThatFits(in: .vertical) {
                                Text("Write a command or paste text").fixedSize(horizontal: false, vertical: true)
                                Text("Command").lineLimit(1).minimumScaleFactor(0.75)
                            }
                            .foregroundStyle(theme.muted)
                            .padding(.horizontal, 5).padding(.vertical, 8)
                            .allowsHitTesting(false).accessibilityHidden(true)
                        }
                    }
                    .padding(.horizontal, 10).padding(.vertical, inline ? 1 : 10).background(
                        .primary.opacity(0.065), in: .rect(cornerRadius: 18)
                    )
                    .overlay {
                        RoundedRectangle(cornerRadius: 18).strokeBorder(theme.tint.opacity(focused ? 0.38 : 0.1))
                            .allowsHitTesting(false)
                    }
                    .accessibilityLabel("Message").accessibilityIdentifier("compose-message")
                HStack(spacing: 8) {
                    if let host = terminal.host {
                        DraftAttachmentButton(host: host, terminal: terminal, busy: $uploading) { reference in
                            terminal.draft = reference.appending(to: terminal.draft)
                            focused = true
                        }
                    }
                    if !type.isAccessibilitySize && !inline {
                        Text(verbatim: "\(terminal.draft.count)").font(.caption.monospacedDigit()).foregroundStyle(
                            .secondary
                        ).lineLimit(1)
                    }
                    Spacer(minLength: 0)
                    Button {
                        commit(false)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Text("Insert").fixedSize()
                            Image(systemName: "text.insert").accessibilityLabel("Insert").frame(
                                minWidth: 28, minHeight: 36)
                        }
                    }.buttonStyle(DraftButton(send: false, inline: inline))
                        .accessibilityIdentifier("insert-command")
                        .accessibilityHint("Paste into the terminal without pressing Return.")
                        .disabled(uploading || terminal.draft.isEmpty || !terminal.canType)
                    Button {
                        commit(true)
                    } label: {
                        ViewThatFits(in: .horizontal) {
                            Label("Send", systemImage: "arrow.up").fixedSize()
                            Image(systemName: "arrow.up").accessibilityLabel("Send").frame(minWidth: 28, minHeight: 36)
                        }
                    }.buttonStyle(DraftButton(send: true, inline: inline))
                        .accessibilityHint("Paste into the terminal and press Return.")
                        .keyboardShortcut(.return, modifiers: .command).accessibilityIdentifier("send-command")
                        .disabled(uploading || terminal.draft.isEmpty || !terminal.canType)
                }
                .dynamicTypeSize(...DynamicTypeSize.xxLarge)
            }
            .padding(.horizontal, 14).padding(.top, inline ? 6 : 19).padding(.bottom, inline ? 4 : 9)
        }
        .onAppear { focused = true }
        .onDisappear { terminal.recovery.flush() }
        .presentationDetents(type.isAccessibilitySize ? [.large] : [.medium, .large])
        .modifier(PasteConfirmation(terminal: terminal, source: .draft, sent: sent))
    }
    private func commit(_ enter: Bool) {
        if terminal.paste(terminal.draft, enter: enter, source: .draft) { sent() }
    }
    private func sent() {
        terminal.draft = ""
        dismiss()
    }
}

struct History: View {
    let terminal: Terminal
    @State private var text: String?
    @State private var error: String?
    @State private var clearing = false
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Group {
            if let text {
                ScrollView([.vertical, .horizontal]) {
                    Text(verbatim: text).font(.system(.footnote, design: .monospaced)).textSelection(.enabled).padding()
                }.defaultScrollAnchor(.bottomLeading)
            } else if let error {
                ContentUnavailableView(
                    "Couldn’t load history", systemImage: "clock.badge.exclamationmark",
                    description: Text(verbatim: error))
            } else {
                ProgressView()
            }
        }
        .sheetTitle("History")
        .toolbar {
            ToolbarItemGroup(placement: .primaryAction) {
                if let text { ShareLink(item: text) }
                Button("Clear history", systemImage: "trash", role: .destructive) { clearing = true }.disabled(
                    terminal.raw && terminal.live?.alternate == true)
            }
        }
        .confirmationDialog(
            terminal.raw ? "Clear history on this device?" : "Clear history on this computer?", isPresented: $clearing,
            titleVisibility: .visible
        ) {
            Button("Clear history", role: .destructive) {
                terminal.clearHistory()
                dismiss()
            }
        }
        .task {
            do {
                if terminal.raw {
                    text = terminal.live?.transcript ?? ""
                    return
                }
                guard let host = terminal.host, case .text(let value) = try await host.request(.text(terminal.id))
                else {
                    throw BridgeFailure.disconnected
                }
                text = value
            } catch { self.error = error.localizedDescription }
        }
    }
}

/// A search result is a compact button. The preview grid and its close
/// buttons return as soon as the query is cleared.
private struct TerminalMatch: View {
    let host: Computer
    let id: TerminalID
    let selected: Bool
    @Environment(\.dynamicTypeSize) private var type
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let facts = host.facts[id] ?? Facts(id: id)
        let tint = host.online && !facts.attentionStatus.isEmpty ? facts.accent : theme.tint
        let name = fleet.mailbox.title(on: host, for: facts)
        let folder = (facts.folder as NSString).lastPathComponent
        let status = host.online ? facts.subtitle : String(localized: "Offline")
        let subtitle = [status, folder == status ? "" : folder].filter { !$0.isEmpty }.joined(separator: " · ")
        HStack(spacing: 11) {
            if !type.isAccessibilitySize {
                Image(systemName: host.online ? facts.glyph : "wifi.slash")
                    .foregroundStyle(tint).frame(width: 32, height: 32)
                    .background(tint.opacity(0.1), in: .rect(cornerRadius: 10))
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(verbatim: name).font(.body.weight(.semibold)).lineLimit(type.isAccessibilitySize ? nil : 2)
                Text(verbatim: subtitle).font(.caption).foregroundStyle(theme.muted)
                    .lineLimit(type.isAccessibilitySize ? nil : 2)
                if !facts.message.isEmpty && facts.message != name {
                    Text(verbatim: facts.message).font(.subheadline).lineLimit(type.isAccessibilitySize ? nil : 2)
                }
                if type.isAccessibilitySize { number }
            }.fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 0)
            if !type.isAccessibilitySize { number }
        }
        .multilineTextAlignment(.leading).padding(.horizontal, 12).padding(.vertical, 10)
        .frame(maxWidth: .infinity, minHeight: 50, alignment: .leading)
        .background(selected ? theme.tint.opacity(0.12) : theme.backdrop, in: .rect(cornerRadius: 15))
        .overlay {
            RoundedRectangle(cornerRadius: 15)
                .strokeBorder(selected ? theme.tint : theme.muted.opacity(0.14), lineWidth: selected ? 1.4 : 0.6)
        }
        .contentShape(.rect)
    }

    private var number: some View {
        Text(verbatim: "#\(id)").font(.caption.monospacedDigit()).foregroundStyle(theme.muted)
    }
}

struct Overview: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dismiss) private var dismiss
    @State private var search = ""
    var body: some View {
        let query = CommandSearch(search)
        let groups = fleet.computers.compactMap { OverviewGroup($0, query: query, mailbox: fleet.mailbox) }
        let searching = !query.isEmpty
        ScrollView {
            if groups.isEmpty && searching {
                EmptySearch("No matching terminals or pages", text: $search, id: "overview").padding(.top, 12)
            }
            ForEach(groups) { group in
                let host = group.host
                VStack(alignment: .leading, spacing: searching ? 8 : 14) {
                    HStack {
                        StatusDot(color: host.statusColor).accessibilityHidden(true)
                        Text(verbatim: fleet.computerName(host)).font(.headline)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("overview-computer")
                            .accessibilityAddTraits(.isHeader)
                            .accessibilityValue(Text(host.statusLabel))
                        Spacer()
                        if !searching && host.online && host.profile.mode == .moonship {
                            Button {
                                fleet.panel = nil
                                fleet.newTerminal(on: host)
                            } label: {
                                ToolIcon(name: "plus", label: "New terminal")
                            }.buttonStyle(.plain).foregroundStyle(theme.tint)
                                .accessibilityIdentifier("overview-new-terminal")
                        }
                    }
                    if !searching, host === fleet.current, let heading = host.projects.heading(for: host.selected) {
                        Text(verbatim: heading.title).font(.subheadline).foregroundStyle(theme.muted)
                            .fixedSize(horizontal: false, vertical: true)
                            .accessibilityIdentifier("overview-workspace")
                    }
                    LazyVGrid(
                        columns: searching || type.isAccessibilitySize
                            ? [GridItem(.flexible())]
                            : [GridItem(.adaptive(minimum: 150, maximum: 320), spacing: 12, alignment: .top)],
                        spacing: searching ? 8 : 12
                    ) {
                        ForEach(group.terminals, id: \.self) { id in
                            let selected = fleet.current === host && host.selected == id
                            let target = host.terminals[id]
                            let heading = host.projects.heading(for: id)
                            Button {
                                guard let target, host.terminals[id] === target else { return }
                                fleet.select(host, id)
                                dismiss()
                            } label: {
                                if searching {
                                    TerminalMatch(host: host, id: id, selected: selected)
                                } else {
                                    TerminalCard(host: host, id: id, selected: selected, heading: heading)
                                }
                            }.buttonStyle(.plain)
                                .accessibilityIdentifier("overview-terminal-\(id)")
                                .accessibilityValue(Text(verbatim: heading?.title ?? ""))
                                .accessibilityAddTraits(
                                    fleet.current === host && host.selected == id ? .isSelected : []
                                )
                                .overlay(alignment: .topTrailing) {
                                    if host.online && !searching {
                                        CloseTerminalButton(host: host, id: id, context: "overview")
                                    }
                                }
                        }
                    }
                    ForEach(group.tabs) { tab in
                        BrowserRow(page: tab.page, host: host, terminal: tab.terminal)
                    }
                }.padding()
            }
        }
        .listFilter("Name, agent, folder or web page", text: $search, id: "overview")
        .scrollDismissesKeyboard(.immediately)
        .sheetTitle("Terminals")
    }
}

@MainActor
struct OverviewGroup: Identifiable {
    struct Tab: Identifiable {
        let terminal: TerminalID
        let page: Page
        var id: UUID { page.id }
    }

    let host: Computer
    let terminals: [TerminalID]
    let tabs: [Tab]
    let id: UUID

    init?(_ host: Computer, query: CommandSearch, mailbox: AgentMailbox? = nil) {
        id = host.id
        self.host = host
        let all = query.isEmpty
        let ordered = host.layout.ordered
        terminals = ordered.filter { id in
            let facts = host.facts[id] ?? Facts(id: id)
            return all || query.score(facts, on: host, title: mailbox?.title(on: host, for: facts)) != nil
        }
        tabs = ordered.flatMap { id -> [Tab] in
            (host.terminals[id]?.browser.pages ?? []).compactMap { page in
                let context = ["browser tarayıcı web", host.profile.name, page.displayURL?.host ?? ""]
                guard all || query.score(page.label, context.joined(separator: " ")) != nil else { return nil }
                return Tab(terminal: id, page: page)
            }
        }
        guard all || !terminals.isEmpty || !tabs.isEmpty else { return nil }
    }
}

struct Commands: View {
    @Environment(\.dynamicTypeSize) private var type
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @State private var query = ""
    @State private var highlight: String?
    @State private var composing = false
    @ScaledMetric(relativeTo: .body) private var fieldHeight: CGFloat = 46

    var body: some View {
        let options = fleet.results(query)
        let index = options.firstIndex { $0.id == highlight } ?? 0
        let active = options.isEmpty ? nil : options[index].id
        VStack(spacing: 8) {
            HStack(spacing: 10) {
                if !type.isAccessibilitySize {
                    Image(systemName: "magnifyingglass").foregroundStyle(theme.muted)
                }
                CommandField(
                    search: Binding(
                        get: { query },
                        set: { value in
                            if value != query {
                                highlight = nil
                                query = value
                            }
                        }
                    ),
                    composing: $composing, move: step,
                    enter: { run(highlight) }, close: { fleet.panel = nil }
                )
                .frame(height: max(48, fieldHeight))
                if !type.isAccessibilitySize {
                    Text(verbatim: String(options.count)).font(.caption.monospacedDigit().weight(.medium))
                        .foregroundStyle(theme.muted).accessibilityHidden(true)
                }
            }
            .padding(.horizontal, 16)
            .background(.quinary, in: .rect(cornerRadius: 18))
            .padding(.horizontal, 16)
            if options.isEmpty {
                ScrollView { EmptySearch("No matching commands", text: $query, id: "command") }.scrollBounceBehavior(
                    .basedOnSize)
            } else {
                ScrollViewReader { proxy in
                    ScrollView {
                        LazyVStack(spacing: 2) {
                            ForEach(options) { item in
                                row(item, active: item.id == active)
                            }
                        }.padding(.horizontal, 10).padding(.bottom, 10)
                    }
                    .scrollDismissesKeyboard(.interactively)
                    .onChange(of: active) { _, id in if let id { proxy.scrollTo(id) } }
                    .onChange(of: query) { _, _ in
                        if highlight == nil, let first = options.first { proxy.scrollTo(first.id, anchor: .top) }
                    }
                }
            }
        }
        .background {
            if !composing {
                ZStack {
                    Button("Previous") { step(-1) }.keyboardShortcut(.upArrow, modifiers: [])
                    Button("Next") { step(1) }.keyboardShortcut(.downArrow, modifiers: [])
                    Button("Next") { step(1) }.keyboardShortcut(.tab, modifiers: [])
                    Button("Previous") { step(-1) }.keyboardShortcut(.tab, modifiers: .shift)
                    Button("Next") { step(6) }.keyboardShortcut(.pageDown, modifiers: [])
                    Button("Previous") { step(-6) }.keyboardShortcut(.pageUp, modifiers: [])
                    Button("Close") { fleet.panel = nil }.keyboardShortcut(.escape, modifiers: [])
                }.frame(width: 0, height: 0).clipped().accessibilityHidden(true).allowsHitTesting(false)
            }
        }
        .sheetTitle("Commands")
    }

    // Several edits, navigation keys and Return can all precede the
    // next render. Read the current state at the time of each key.
    private func step(_ delta: Int) {
        let options = fleet.results(query)
        guard !options.isEmpty else { return }
        let index = options.firstIndex { $0.id == highlight } ?? 0
        highlight = options[CommandSearch.next(index, by: delta, count: options.count)].id
    }

    private func row(_ option: CommandResult, active: Bool) -> some View {
        Button {
            run(option.id)
        } label: {
            HStack(spacing: 12) {
                if !type.isAccessibilitySize {
                    Image(systemName: option.symbol)
                        .frame(width: 26, height: 28).foregroundStyle(active ? theme.tint : theme.muted)
                }
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: option.title).lineLimit(type.isAccessibilitySize ? nil : 2)
                    if !option.detail.isEmpty {
                        Text(verbatim: option.detail).lineLimit(type.isAccessibilitySize ? nil : 1)
                            .font(.caption).foregroundStyle(.primary.opacity(0.82))
                    }
                    if type.isAccessibilitySize && !option.shortcut.isEmpty {
                        Text(verbatim: option.shortcut).font(.caption).accessibilityHidden(true)
                    }
                }.fixedSize(horizontal: false, vertical: true)
                Spacer(minLength: 4)
                if !type.isAccessibilitySize && !option.shortcut.isEmpty {
                    Text(verbatim: option.shortcut).font(.system(.footnote, design: .rounded).weight(.medium))
                        .padding(.horizontal, 8).padding(.vertical, 5).background(.quinary, in: .rect(cornerRadius: 7))
                        .foregroundStyle(.primary).accessibilityHidden(true)
                }
                if active && !type.isAccessibilitySize {
                    Image(systemName: "return").font(.caption.bold()).foregroundStyle(theme.tint).accessibilityHidden(
                        true)
                }
            }
            .padding(.horizontal, 12).padding(.vertical, 7)
            .frame(maxWidth: .infinity, minHeight: 48, alignment: .leading)
            .background(active ? theme.tint.opacity(0.13) : .clear, in: .rect(cornerRadius: 14))
            .contentShape(.rect)
        }.buttonStyle(.plain).accessibilityLabel(Text(verbatim: option.title))
            .accessibilityValue(
                Text(verbatim: [option.detail, option.shortcut].filter { !$0.isEmpty }.joined(separator: ", "))
            )
            .accessibilityAddTraits(active ? [.isSelected] : [])
            .id(option.id)
    }

    private func run(_ id: String?) {
        let options = fleet.results(query)
        // An explicitly selected result can disappear when a host closes.
        // Never substitute the next command for a missing selection.
        let current = id == nil ? options.first : options.first { $0.id == id }
        guard let choice = current else { return }
        fleet.panel = nil
        choice.action()
    }
}
