import MoonshipBridge
import SwiftUI

/// The names a computer's interactive agents go by.
enum AgentName {
    static func title(_ program: String) -> String {
        switch program {
        case "claude", "claude-code": "Claude Code"
        case "codex": "Codex"
        case "opencode": "OpenCode"
        case "pi": "Pi"
        case "agy", "antigravity": "Antigravity"
        default: program
        }
    }
    /// The agent in a tab, by the name of its program: what it tells of
    /// itself, as Claude Code does with a longer one, or else what the tab was
    /// opened to run. An agent typed in a shell is known by its word alone.
    static func program(_ facts: Facts) -> String {
        facts.app == "claude-code" ? "claude" : facts.app.isEmpty ? facts.program : facts.app
    }
    static func title(_ facts: Facts) -> String { title(program(facts)) }
    static let interactive = ["claude", "codex", "opencode", "pi", "agy"]
    /// The name a chat knows an agent by: Antigravity's program is agy.
    static func chatName(_ program: String) -> String { program == "agy" ? "antigravity" : program }
}

extension Computer {
    /// Interactive agents installed on this computer, in its own order.
    var installedAgents: [String] {
        guard let catalog = projects.catalog else { return [] }
        return catalog.workspaceTasks ? catalog.taskAgents : catalog.agents.filter(AgentName.interactive.contains)
    }

    /// Whether this computer can talk with the agent in a chat (`chatAgents`).
    func canChat(_ agent: String) -> Bool {
        !agent.isEmpty && (projects.catalog?.chatAgents ?? []).contains(AgentName.chatName(agent))
    }

    /// The tabs of the workspace in front: its Terminals in the computer's
    /// order. A wide screen keeps a Split's panes together under one tab.
    var tabOrder: [TerminalID] { projects.row(for: selected)?.terminals ?? layout.ordered }

    /// Opens an agent as a new tab in the workspace of the tab in front.
    func openAgent(_ program: String) {
        let folder = selectedTerminal?.workspaceFolder ?? ""
        open(.open([program], folder))
    }
}

/// The strip of tabs under the title, as the desktop's: an icon that says
/// what goes on there, and the name. "+" stays at its end while it scrolls.
struct TabStrip: View {
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme

    private struct Tab: Identifiable {
        let id: TerminalID
        let target: TerminalID
        let panes: Int
    }
    private struct FileTab: Identifiable {
        let terminal: Terminal
        let draft: ProjectDraft
        var id: UUID { draft.id }
    }

    private var files: [FileTab] {
        host.tabOrder.flatMap { id -> [FileTab] in
            guard let terminal = host.terminals[id] else { return [] }
            return terminal.projectDrafts.reversed().compactMap {
                $0.inTab ? FileTab(terminal: terminal, draft: $0) : nil
            }
        }
    }

    /// A wide screen shows a Split together: one tab for its panes. On a
    /// phone every pane is a tab of its own.
    private var tabs: [Tab] {
        let order = host.tabOrder.filter { host.terminals[$0] != nil }
        guard host.canShowPanes, !host.zoomed else { return order.map { Tab(id: $0, target: $0, panes: 1) } }
        let members = Set(order)
        var byPane = [TerminalID: Tab]()
        for row in host.layout.rows {
            let ids = row.ids.filter(members.contains)
            guard let first = ids.first else { continue }
            let target = host.selected.flatMap { ids.contains($0) ? $0 : nil } ?? first
            for id in ids { byPane[id] = Tab(id: first, target: target, panes: ids.count) }
        }
        return order.compactMap { id in
            guard let tab = byPane[id] else { return Tab(id: id, target: id, panes: 1) }
            return tab.id == id ? tab : nil
        }
    }

    private struct Front: Equatable {
        let id: TerminalID
        let name: String
    }
    private var front: Front? {
        guard let tab = tabs.first(where: { $0.target == host.selected }), let terminal = host.terminals[tab.target]
        else { return nil }
        return Front(id: tab.id, name: title(terminal))
    }

    var body: some View {
        HStack(spacing: 0) {
            ScrollViewReader { reader in
                ScrollView(.horizontal) {
                    HStack(spacing: 4) {
                        ForEach(tabs) { tab($0).id($0.id) }
                        ForEach(files) { fileTab($0).id($0.id) }
                    }
                    .padding(.horizontal, 10)
                }
                .scrollIndicators(.hidden).scrollBounceBehavior(.basedOnSize)
                .scrollEdgeEffectHidden(true, for: .all)
                .accessibilityIdentifier("workspace-tabs")
                // The tab in front, also when it joins the strip after it is chosen.
                .onChange(of: front, initial: true) { was, now in
                    // In the middle: its width changes with what goes on there.
                    // The last one cannot stand there, so one that got another
                    // name is brought back whole.
                    if let now { reader.scrollTo(now.id, anchor: was?.id == now.id && was != now ? nil : .center) }
                }
            }
            // Always in sight, however many tabs there are.
            if host.online { newTab.padding(.trailing, 4) }
        }
        .frame(height: 44)
    }

    @ViewBuilder private func tab(_ item: Tab) -> some View {
        if let terminal = host.terminals[item.target] {
            let selected = host.activeDocument == nil && host.selected == item.target
            Button {
                guard host.terminals[item.target] === terminal else { return }
                fleet.select(host, item.target)
            } label: {
                HStack(spacing: 7) {
                    TabIcon(host: host, id: terminal.id).foregroundStyle(selected ? .primary : Ink.secondary)
                    Text(
                        verbatim: item.panes > 1 ? "\(terminal.facts.displayName) +\(item.panes - 1)" : title(terminal)
                    )
                    .lineLimit(1).truncationMode(.middle).frame(maxWidth: 170, alignment: .leading)
                }
                .font(.subheadline.weight(selected ? .medium : .regular))
                // The row is 44 high: past xxxLarge a press and hold shows the name large.
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
                .foregroundStyle(selected ? Color.primary : Ink.secondary)
                .padding(.horizontal, 12).frame(height: 34)
                .background(selected ? theme.onGround : .clear, in: .rect(cornerRadius: 11))
                .frame(minHeight: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityIdentifier("workspace-tab-\(item.id)")
            .accessibilityShowsLargeContentViewer {
                Text(verbatim: item.panes > 1 ? "\(terminal.facts.displayName) +\(item.panes - 1)" : title(terminal))
            }
            .accessibilityValue(Text(verbatim: terminal.facts.subtitle))
            .accessibilityAddTraits(selected ? .isSelected : [])
            .contextMenu { TerminalMenu(host: host, id: terminal.id) }
        }
    }

    private func title(_ terminal: Terminal) -> String {
        let facts = terminal.facts
        if !facts.name.isEmpty { return facts.name }
        if !facts.app.isEmpty && facts.title.isEmpty { return AgentName.title(facts.app) }
        return facts.displayName
    }

    private func fileTab(_ item: FileTab) -> some View {
        let selected = host.activeDocument === item.draft
        let name = (item.draft.file.path as NSString).lastPathComponent
        return Button {
            host.showDocument(item.draft, in: item.terminal)
        } label: {
            HStack(spacing: 7) {
                Image(systemName: item.draft.changed ? "pencil.circle.fill" : "doc.text").font(.system(size: 14))
                Text(verbatim: ReviewSource.visible(name)).lineLimit(1).truncationMode(.middle)
                    .frame(maxWidth: 150, alignment: .leading)
            }
            .font(.subheadline).foregroundStyle(selected ? Color.primary : Ink.secondary)
            .padding(.horizontal, 12).frame(height: 34)
            .background(selected ? theme.onGround : .clear, in: .rect(cornerRadius: 11))
            .frame(minHeight: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityIdentifier("workspace-file-" + item.draft.file.path)
        .contextMenu {
            Button("Close file", systemImage: "xmark") { host.closeDocument(item.draft, in: item.terminal) }
                .disabled(item.draft.busy)
        }
    }

    @ViewBuilder private var newTab: some View {
        if host.selectedTerminal?.pendingOpen != nil || host.workspaceOpening != nil {
            ProgressView().controlSize(.small).frame(width: 40, height: 44)
                .accessibilityLabel("Opening workspace").accessibilityIdentifier("terminal-opening")
        } else {
            Menu {
                Button("Terminal", systemImage: "apple.terminal") { fleet.newTerminal(on: host) }
                if host.profile.mode == .moonship {
                    ForEach(host.installedAgents, id: \.self) { agent in
                        // Where the computer can talk with it, as a chat first.
                        if host.canChat(agent) {
                            Button {
                                host.openAgent("chat:" + AgentName.chatName(agent))
                            } label: {
                                Text(verbatim: AgentName.title(agent))
                                Text("Chat")
                                Image(systemName: ConversationForm.chat.symbol)
                            }
                            Button {
                                host.openAgent(agent)
                            } label: {
                                Text(verbatim: AgentName.title(agent))
                                Text("Terminal")
                                Image(systemName: "sparkle")
                            }
                        } else {
                            Button(AgentName.title(agent), systemImage: "sparkle") { host.openAgent(agent) }
                        }
                    }
                    Divider()
                    if host.resumes {
                        Button("Resume a conversation…", systemImage: "clock.arrow.circlepath") {
                            fleet.panel = .resume(host.id)
                        }
                    }
                    Button("Browser", systemImage: "globe") { fleet.panel = .browser(host.id) }
                }
            } label: {
                Image(systemName: "plus").font(.system(size: 17, weight: .regular)).foregroundStyle(Ink.secondary)
                    .frame(width: 40, height: 44).contentShape(.rect)
            }
            .menuIndicator(.hidden)
            .disabled(!host.canInteract)
            .accessibilityLabel("New tab").accessibilityIdentifier("workspace-new-tab")
        }
    }
}

/// What goes on in a tab, the same marks as the list.
struct TabIcon: View {
    let host: Computer
    let id: TerminalID

    var body: some View {
        let facts = host.facts[id] ?? Facts(id: id)
        let state = host.state(of: id)
        Group {
            if state != .quiet {
                WorkspaceSignal(state: state, size: 16)
            } else if host.layout.chats[id] != nil {
                Image(systemName: "bubble.left").font(.system(size: 13))
            } else if !facts.status.isEmpty || facts.conversation {
                Image(systemName: "sparkle").font(.system(size: 13))
            } else {
                Text(verbatim: "›_").font(.system(size: 13, weight: .semibold, design: .monospaced))
                    .fixedSize()
            }
        }
        .frame(minWidth: 16, minHeight: 16)
    }
}
