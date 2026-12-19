import MoonshipBridge
import SwiftUI
import UIKit

/// The agent's own panels a phone opens: from `/` and from the chat's menu.
/// Memory files, permissions, sub-agents and the review stay on the window
/// in 0.29.
enum ChatPanel: String, Identifiable, CaseIterable {
    case status, context, mcp, todos
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .status: "Status"
        case .context: "Context"
        case .mcp: "MCP Servers"
        case .todos: "To-dos"
        }
    }

    var symbol: String {
        switch self {
        case .status: "info.circle"
        case .context: "chart.bar.doc.horizontal"
        case .mcp: "puzzlepiece.extension"
        case .todos: "checklist"
        }
    }

    /// Those this chat has: its `can` names them; to-dos come from the
    /// conversation itself.
    @MainActor static func offered(_ feed: ChatFeed) -> [ChatPanel] {
        let can = feed.state?.can ?? []
        return allCases.filter { panel in
            switch panel {
            case .status: can.contains("status")
            case .context: can.contains("context")
            case .mcp: can.contains("mcp")
            case .todos: feed.items.contains { $0.kind == "plan" } || ["claude", "codex"].contains(feed.hello?.agent ?? "")
            }
        }
    }
}

/// One panel in a sheet as tall as what it holds.
struct ChatPanelSheet: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let panel: ChatPanel
    @Environment(\.theme) private var theme

    var body: some View {
        switch panel {
        case .todos: ChatTodos(feed: feed)
        default:
            NavigationStack {
                ChatPanelLook(host: host, terminal: terminal, feed: feed, panel: panel).sheetTitle(panel.title)
            }
            .fittedSheet()
            .sheetGround(theme.raisedSheet)
        }
    }
}

/// What the agent tells when asked to look: read anew each time it opens.
struct ChatPanelLook: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let panel: ChatPanel
    @State private var told: ChatValue?
    @State private var problem: String?
    @State private var busy: Set<String> = []

    var body: some View {
        List {
            if let problem {
                Section {
                    Text(verbatim: ChatWords.local(problem)).foregroundStyle(Ink.failed)
                    Button("Try Again") { Task { await read() } }
                }
            } else if let told {
                switch panel {
                case .status: status(told)
                case .context: context(told)
                case .mcp: servers(told)
                case .todos: EmptyView()
                }
            } else {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Asking \(feed.agentName)…").foregroundStyle(Ink.secondary)
                }
            }
        }
        .task { await read() }
        .accessibilityIdentifier("chat-panel-" + panel.rawValue)
    }

    private func read() async {
        problem = nil
        do {
            told = .object(try await feed.session.request(["do": "look", "at": panel.rawValue]))
        } catch ChatFailure.refused(let words) {
            problem = words
        } catch {
            problem = String(localized: "\(feed.agentName) did not answer. Try again.")
        }
    }

    // MARK: Status

    @ViewBuilder private func status(_ told: ChatValue) -> some View {
        Section {
            row(feed.agentName, told["version"]?.string.map { String(localized: "Version \($0)") } ?? "")
            let account = [told["email"]?.string, told["plan"]?.string].compactMap { $0 }.filter { !$0.isEmpty }
                .joined(separator: " · ")
            if let profile = told["profile"]?.string, !profile.isEmpty {
                row(profile, account)
            } else if !account.isEmpty {
                row(String(localized: "Account"), account)
            }
            if let place = told["place"]?.string ?? told["folder"]?.string {
                HStack(alignment: .firstTextBaseline) {
                    Text(verbatim: place).font(.callout.monospaced()).lineLimit(2)
                    Spacer(minLength: 8)
                    if let branch = told["branch"]?.string { Text("on \(branch)").foregroundStyle(Ink.secondary) }
                }
            }
            if let session = told["session"]?.string, !session.isEmpty {
                HStack {
                    VStack(alignment: .leading, spacing: 2) {
                        Text("Conversation")
                        Text(verbatim: session).font(.footnote.monospaced()).foregroundStyle(Ink.secondary)
                            .lineLimit(1).truncationMode(.middle)
                    }
                    Spacer()
                    ChatCopyButton(name: "Copy", words: session)
                }
            }
        }
        Section("Now") {
            if let model = told["model"]?.string {
                row(String(localized: "Model"), [model, told["effort"]?.string].compactMap { $0 }.joined(separator: " · "))
            }
            if let mode = told["mode"]?.string { row(String(localized: "Mode"), ChatWords.local(mode)) }
            if let context = feed.state?.context {
                row(
                    String(localized: "Context"),
                    String(
                        localized:
                            "\(ChatCount.tokens(context.used)) of \(ChatCount.tokens(context.of)) used · \(ChatCount.tokens(max(0, context.of - context.used))) left"
                    ))
            }
            if let usage = feed.state?.usage {
                row(
                    String(localized: "Used"),
                    ([usage.cost.map(ChatCount.cost)].compactMap { $0 } + [ChatCount.used(usage)]).joined(
                        separator: " · "))
            }
        }
    }

    // MARK: Context

    @ViewBuilder private func context(_ told: ChatValue) -> some View {
        let used = told["used"]?.number ?? 0
        let of = told["of"]?.number ?? 0
        if of <= 0 {
            Text("\(feed.agentName) has not said how much this conversation holds yet: send a message first.")
                .foregroundStyle(Ink.secondary)
        } else {
            let kinds = (told["kinds"]?.array ?? []).prefix(40).filter {
                ($0["tokens"]?.number ?? 0) > 0 && $0["name"]?.string?.lowercased() != "free space"
            }
            Section {
                VStack(alignment: .leading, spacing: 8) {
                    Text(verbatim: ChatFullness.words(used: used, of: of)).monospacedDigit()
                    ChatMeter(
                        parts: kinds.filter { $0["later"]?.bool != true }.map { ($0["tokens"]?.number ?? 0) / of })
                    if let at = told["compacts"]?.number {
                        Text("Compacts by itself at \(ChatCount.tokens(at))").font(.footnote).foregroundStyle(
                            Ink.secondary)
                    }
                }
                .padding(.vertical, 4)
                ForEach(Array(kinds.enumerated()), id: \.offset) { n, kind in
                    let tokens = kind["tokens"]?.number ?? 0
                    let later = kind["later"]?.bool == true
                    HStack(spacing: 10) {
                        Circle().fill(later ? Ink.tertiary : ChatMeter.ink(n)).frame(width: 9, height: 9)
                        VStack(alignment: .leading, spacing: 1) {
                            Text(verbatim: kind["name"]?.string ?? "")
                            if later { Text("Loaded when it is used").font(.footnote).foregroundStyle(Ink.secondary) }
                        }
                        Spacer(minLength: 8)
                        Text(verbatim: "\(ChatCount.tokens(tokens)) · \(Int((tokens / of * 100).rounded()))%")
                            .monospacedDigit().foregroundStyle(Ink.secondary)
                    }
                    .accessibilityElement(children: .combine)
                }
                let free = max(0, of - used)
                HStack {
                    Text("Free")
                    Spacer()
                    Text(verbatim: "\(ChatCount.tokens(free)) · \(Int((free / of * 100).rounded()))%").monospacedDigit()
                        .foregroundStyle(Ink.secondary)
                }
            }
            let files = (told["files"]?.array ?? []).prefix(60)
            if !files.isEmpty {
                Section("Memory files in it") {
                    ForEach(Array(files.enumerated()), id: \.offset) { _, file in
                        HStack {
                            Text(verbatim: file["shown"]?.string ?? file["path"]?.string ?? "").font(.callout.monospaced())
                                .lineLimit(1).truncationMode(.middle)
                            Spacer()
                            Text(verbatim: ChatCount.tokens(file["tokens"]?.number ?? 0)).foregroundStyle(Ink.secondary)
                        }
                    }
                }
            }
            if feed.state?.can.contains("compact") == true {
                Section {
                    Button("Compact") { feed.ask(["do": "compact"]) }
                } footer: {
                    Text("Compact sums the conversation up, to free its room for what comes.")
                }
            }
        }
    }

    // MARK: MCP servers

    @ViewBuilder private func servers(_ told: ChatValue) -> some View {
        let list = (told["servers"]?.array ?? []).prefix(100)
        if list.isEmpty {
            Text("No MCP servers are set up for this conversation.").foregroundStyle(Ink.secondary)
        }
        ForEach(Array(list.enumerated()), id: \.offset) { _, server in
            let name = server["name"]?.string ?? ""
            let state = server["state"]?.string ?? ""
            let can = Set((server["can"]?.array ?? []).compactMap(\.string))
            Section {
                HStack(spacing: 10) {
                    Circle().fill(Self.ink(state)).frame(width: 9, height: 9)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: name).font(.body.weight(.medium))
                        Text(verbatim: [Self.words(state), server["where"]?.string.map(Self.whereWords)]
                            .compactMap { $0 }.joined(separator: " · "))
                            .font(.footnote).foregroundStyle(Ink.secondary)
                        if state == "failed", let why = server["why"]?.string {
                            Text(verbatim: why).font(.footnote).foregroundStyle(Ink.failed).lineLimit(3)
                        }
                    }
                    Spacer(minLength: 6)
                    if busy.contains(name) { ProgressView().controlSize(.small) }
                }
                .accessibilityElement(children: .combine)
                if can.contains("toggle") {
                    Toggle(
                        "Use \(name)",
                        isOn: Binding(get: { state != "off" }, set: { act(name, $0 ? "on" : "off") })
                    )
                    .disabled(busy.contains(name))
                    .accessibilityIdentifier("mcp-toggle-" + name)
                }
                if can.contains("reconnect") && state != "off" {
                    Button(feed.hello?.agent == "codex" ? "Read Again" : "Reconnect") { act(name, "reconnect") }
                        .disabled(busy.contains(name))
                }
                if state == "signin" {
                    Text("Sign in to \(name) in the window: the browser it opens is on the computer.")
                        .font(.footnote).foregroundStyle(Ink.secondary)
                }
                let tools = (server["tools"]?.array ?? []).prefix(80)
                if !tools.isEmpty {
                    DisclosureGroup(tools.count == 1 ? "1 tool" : "\(tools.count) tools") {
                        ForEach(Array(tools.enumerated()), id: \.offset) { _, tool in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: tool["name"]?.string ?? "").font(.callout.monospaced())
                                if let about = tool["about"]?.string, !about.isEmpty {
                                    Text(verbatim: about).font(.footnote).foregroundStyle(Ink.secondary).lineLimit(3)
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    private func act(_ server: String, _ act: String) {
        busy.insert(server)
        Task {
            defer { busy.remove(server) }
            do {
                let answer = try await feed.session.request(["do": "mcp", "server": server, "act": act])
                if answer["servers"] != nil { told = .object(answer) }
            } catch ChatFailure.refused(let words) {
                problem = words
            } catch {}
        }
    }

    static func words(_ state: String) -> String {
        switch state {
        case "on": String(localized: "Connected")
        case "signin": String(localized: "Needs you to sign in")
        case "starting": String(localized: "Starting")
        case "off": String(localized: "Turned off")
        case "ready": String(localized: "Starts when it is used")
        default: String(localized: "Failed")
        }
    }

    static func ink(_ state: String) -> Color {
        switch state {
        case "on": Ink.done
        case "signin": Ink.waitingText
        case "starting": Ink.working
        case "off", "ready": Ink.tertiary
        default: Ink.failed
        }
    }

    static func whereWords(_ place: String) -> String {
        switch place {
        case "user": String(localized: "Yours")
        case "project": String(localized: "This project")
        case "local": String(localized: "Yours, in this project")
        case "plugin": String(localized: "A plugin")
        case "managed", "enterprise": String(localized: "Your organization")
        case "claudeai": String(localized: "Claude.ai")
        case "dynamic": String(localized: "Given at start")
        default: place
        }
    }

    private func row(_ title: String, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            Text(verbatim: title)
            Spacer(minLength: 12)
            Text(verbatim: value).foregroundStyle(Ink.secondary).multilineTextAlignment(.trailing)
        }
        .accessibilityElement(children: .combine)
    }
}

/// A bar of what fills the conversation, a colour by kind.
struct ChatMeter: View {
    let parts: [Double]

    static func ink(_ n: Int) -> Color {
        [Ink.working, Color.purple, Color.teal, Ink.waiting, Color.pink, Ink.done][n % 6]
    }

    var body: some View {
        GeometryReader { geometry in
            HStack(spacing: 1) {
                ForEach(Array(parts.enumerated()), id: \.offset) { n, part in
                    Self.ink(n).frame(width: max(2, geometry.size.width * min(1, max(0, part))))
                }
                Spacer(minLength: 0)
            }
            .background(Ink.tertiary.opacity(0.25))
            .clipShape(.capsule)
        }
        .frame(height: 8)
        .accessibilityHidden(true)
    }
}

/// What the chat's menu holds, over the tab's own: the card about it, its
/// panels, how much a chat shows, and going on from it.
struct ChatMenuItems: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    var body: some View {
        Button("About This Conversation", systemImage: "info.circle") { feed.sheet = .about }
            .accessibilityIdentifier("chat-menu-about")
        let panels = ChatPanel.offered(feed)
        if !panels.isEmpty {
            Menu("Panels", systemImage: "rectangle.stack") {
                ForEach(panels) { panel in
                    Button(panel.title, systemImage: panel.symbol) { feed.sheet = .panel(panel) }
                        .accessibilityIdentifier("chat-menu-" + panel.rawValue)
                }
            }
        }
        Menu {
            ForEach(ChatShows.allCases) { choice in
                Button {
                    ChatShows.choose(choice)
                } label: {
                    Label {
                        Text(choice.title)
                        Text(choice.about)
                    } icon: {
                        if choice == feed.shows { Image(systemName: "checkmark") }
                    }
                }
                .accessibilityIdentifier("chat-shows-" + choice.rawValue)
            }
        } label: {
            Label {
                Text("Chats Show")
                Text(feed.shows.title)
            } icon: {
                Image(systemName: "text.line.first.and.arrowtriangle.forward")
            }
        }
        if feed.lastWholeTurn != nil, !feed.isSide {
            if feed.state?.can.contains("fork") == true {
                Button("Fork Conversation", systemImage: "arrow.triangle.branch") {
                    if let at = feed.lastWholeTurn,
                        let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: nil)
                    {
                        host.openAgent(words: words)
                    }
                }
            }
            Button("Continue with Another Agent…", systemImage: "arrow.turn.up.right") { feed.sheet = .continueWith }
                .accessibilityIdentifier("chat-menu-continue")
        }
        if let back = feed.undoable {
            Button("Undo Going Back", systemImage: "arrow.uturn.backward") { feed.undoRewind(note: back.id) }
                .accessibilityIdentifier("chat-menu-undo")
        }
        Divider()
    }
}

/// The chat's own sheets, over the chat.
struct ChatSheets: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed

    func body(content: Content) -> some View {
        content.sheet(item: Binding(get: { feed.sheet }, set: { feed.sheet = $0 })) { sheet in
            switch sheet {
            case .panel(let panel): ChatPanelSheet(host: host, terminal: terminal, feed: feed, panel: panel)
            case .about: ChatAbout(host: host, terminal: terminal, feed: feed)
            case .running: ChatRunningSheet(feed: feed)
            case .continueWith: ChatContinueSheet(host: host, terminal: terminal, feed: feed)
            }
        }
    }
}
