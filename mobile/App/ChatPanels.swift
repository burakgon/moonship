import MoonshipBridge
import SwiftUI
import UIKit

/// The agent's own panels a phone opens: from `/` and from the chat's menu.
/// Memory files, permissions and the review stay on the window.
enum ChatPanel: String, Identifiable, CaseIterable {
    case status, context, agents, mcp, todos
    var id: Self { self }

    var title: LocalizedStringKey {
        switch self {
        case .status: "Status"
        case .context: "Context"
        case .agents: "Sub-agents"
        case .mcp: "MCP Servers"
        case .todos: "To-dos"
        }
    }

    var symbol: String {
        switch self {
        case .status: "info.circle"
        case .context: "chart.bar.doc.horizontal"
        case .agents: "sparkle"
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
            case .context: feed.tellsContext
            case .agents: can.contains("agents")
            case .mcp: feed.tellsServers
            case .todos: feed.items.contains { $0.kind == "plan" } || ["claude", "codex"].contains(feed.hello?.agent ?? "")
            }
        }
    }
}

/// What the agent tells when asked to look: read anew each time it opens.
struct ChatPanelLook: View {
    let feed: ChatFeed
    let panel: ChatPanel
    @State private var told: ChatValue?
    @State private var problem: String?
    @State private var busy: Set<String> = []
    /// The servers whose tools are open.
    @State private var shown: Set<String> = []
    /// The sign-in to one of them that is under way here.
    @State private var signs: ChatSignIn?

    var body: some View {
        List {
            if let problem {
                Section {
                    Text(verbatim: ChatWords.local(problem)).foregroundStyle(Ink.failedText)
                    Button("Try Again") { Task { await read() } }
                }
            } else if let told {
                switch panel {
                case .status: status(told)
                case .mcp: servers(told)
                // Each has a page of its own.
                case .context, .agents, .todos: EmptyView()
                }
            } else {
                HStack(spacing: 10) {
                    ProgressView()
                    Text("Asking \(feed.agentName)").foregroundStyle(Ink.secondary)
                }
            }
        }
        .task { await read() }
        .sheet(item: $signs, onDismiss: { Task { await read() } }) { sign in
            ChatSignInSheet(sign: sign) { address in await finish(sign, at: address) }
        }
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
            // A profile named as its agent is the row above's: its account.
            if let profile = told["profile"]?.string, !profile.isEmpty, profile != feed.agentName {
                row(profile, account)
            } else if !account.isEmpty {
                row(String(localized: "Account"), account)
            }
            if let place = told["place"]?.string ?? told["folder"]?.string {
                FactRow(value: told["branch"]?.string.map { String(localized: "on \($0)") } ?? "", lines: 2) {
                    Text(verbatim: place).font(.callout.monospaced()).lineLimit(3)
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
        Section {
            if let model = told["model"]?.string {
                row(String(localized: "Model"), [model, told["effort"]?.string?.nilIfEmpty].compactMap { $0 }.joined(separator: " · "))
            }
            if let mode = told["mode"]?.string { row(String(localized: "Mode"), ChatWords.local(mode)) }
            if let context = feed.state?.context {
                row(
                    String(localized: "Context"),
                    String(
                        localized:
                            "\(ChatCount.tokens(context.used)) of \(ChatCount.tokens(context.of)) used · \(ChatCount.tokens(max(0, context.of - context.used))) left"
                    ))
                if let at = feed.state?.compacts { row(String(localized: "Compacts by itself at"), ChatCount.tokens(at)) }
            }
            if let usage = feed.state?.usage {
                row(
                    String(localized: "Used"),
                    [usage.cost.map(ChatCount.cost), ChatCount.used(usage)].compactMap { $0 }.joined(separator: " · "))
            }
        } header: {
            CardTitle("Now")
        }
    }

    // MARK: MCP servers

    @ViewBuilder private func servers(_ told: ChatValue) -> some View {
        let servers = ChatServers(told, of: feed.agentName)
        if servers.all.isEmpty {
            Section {
                VStack(alignment: .leading, spacing: 4) {
                    Text("No MCP servers are set up for this conversation.")
                    if servers.listed { Text("Add one in MCP Servers, on a computer.").font(.footnote) }
                }
                .foregroundStyle(Ink.secondary)
            }
        }
        ForEach(servers.all) { server in
            let name = server.name
            Section {
                HStack(spacing: 10) {
                    if let ink = server.ink { Circle().fill(ink).frame(width: 9, height: 9) }
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: name).font(.body.weight(.medium))
                        if !server.line.isEmpty {
                            Text(verbatim: server.line).font(.footnote).foregroundStyle(Ink.secondary)
                        }
                        if let why = server.why {
                            // Moonship's own words end with what to do; a
                            // server's may go on and on.
                            Text(verbatim: why).font(.footnote)
                                .foregroundStyle(server.state == "failed" ? Ink.failedText : Ink.secondary)
                                .lineLimit(server.state == "failed" ? 3 : nil)
                        }
                    }
                    Spacer(minLength: 6)
                    if busy.contains(name) { ProgressView().controlSize(.small) }
                }
                .accessibilityElement(children: .combine)
                .accessibilityIdentifier("mcp-server-" + name)
                if server.can.contains("toggle") {
                    Toggle(
                        "Use \(name)",
                        isOn: Binding(get: { server.state != "off" }, set: { act(name, $0 ? "on" : "off") })
                    )
                    .toggleStyle(GreenSwitch())
                    .disabled(busy.contains(name))
                    .accessibilityIdentifier("mcp-toggle-" + name)
                }
                if server.can.contains("reconnect") && server.state != "off" {
                    Button(feed.hello?.agent == "codex" ? "Read Again" : "Reconnect") { act(name, "reconnect") }
                        .disabled(busy.contains(name))
                }
                if server.state == "signin", server.can.contains("signin") {
                    Button("Sign In…") { signIn(name) }.disabled(busy.contains(name))
                        .accessibilityIdentifier("mcp-sign-in-" + name)
                } else if server.state == "signin" {
                    Text("Sign in to \(name) in the window: the browser it opens is on the computer.")
                        .font(.footnote).foregroundStyle(Ink.secondary)
                }
                let tools = server.tools
                if !tools.isEmpty {
                    let open = shown.contains(name)
                    let opens = Binding(
                        get: { open }, set: { if $0 { shown.insert(name) } else { shown.remove(name) } })
                    FoldRow(open: opens) { Text(tools.count == 1 ? "1 tool" : "\(tools.count) tools") }
                    if open {
                        ForEach(Array(tools.prefix(80).enumerated()), id: \.offset) { _, tool in
                            VStack(alignment: .leading, spacing: 2) {
                                Text(verbatim: tool.name).font(.callout.monospaced())
                                if !tool.about.isEmpty {
                                    Text(verbatim: tool.about).font(.footnote).foregroundStyle(Ink.secondary)
                                        .lineLimit(3)
                                }
                            }
                        }
                    }
                }
            } header: {
                if server.id == 0, let count = servers.count { CardTitle(Text(verbatim: count)) }
            }
        }
        if !servers.notes.isEmpty {
            Section {
                ForEach(servers.notes, id: \.self) { note in
                    Text(verbatim: note).font(.footnote).foregroundStyle(Ink.secondary)
                }
            }
            .accessibilityIdentifier("mcp-notes")
        }
    }

    /// Its agent begins the sign-in and says which page that is on.
    private func signIn(_ server: String) {
        guard feed.ready else { return problem = ChatFeed.notYet }
        busy.insert(server)
        Task {
            defer { busy.remove(server) }
            do {
                let answer = try await feed.session.request(["do": "mcp", "server": server, "act": "signin"], again: false)
                if let sign = ChatSignIn(answer, to: server) {
                    signs = sign
                } else if answer["servers"] != nil {
                    told = .object(answer)
                } else {
                    await read()
                }
            } catch ChatFailure.refused(let words) {
                problem = ChatWords.sentences(words)
            } catch {}
        }
    }

    /// Where the browser ended goes to the agent, which waits for it. Why it was not taken.
    private func finish(_ sign: ChatSignIn, at address: String) async -> String? {
        do {
            let answer = try await feed.session.request(
                ["do": "mcp", "server": sign.server, "act": "finish", "address": address], again: false)
            if answer["servers"] != nil { told = .object(answer) }
            return nil
        } catch ChatFailure.refused(let words) {
            return ChatWords.sentences(words)
        } catch {
            return String(localized: "\(feed.agentName) did not answer. Try again.")
        }
    }

    private func act(_ server: String, _ act: String) {
        guard feed.ready else { return problem = ChatFeed.notYet }
        busy.insert(server)
        Task {
            defer { busy.remove(server) }
            do {
                let answer = try await feed.session.request(["do": "mcp", "server": server, "act": act], again: false)
                if answer["servers"] != nil { told = .object(answer) }
            } catch ChatFailure.refused(let words) {
                problem = words
            } catch {}
        }
    }

    private func row(_ title: String, _ value: String) -> some View {
        FactRow(value: value, lines: 3) { Text(verbatim: title) }
    }
}

/// What the chat's menu holds, over the tab's own: the card about it, its
/// panels, how much a chat shows, and going on from it.
struct ChatMenuItems: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// Where About stands of its own, as in the session's "…", it is left out.
    var about = true

    var body: some View {
        if about {
            if let account = ChatAccount(feed, on: host, in: terminal) {
                ChatAccountItem(account: account, feed: feed)
                Divider()
            }
            Button("About This Conversation", systemImage: "info.circle") { feed.sheet = .about }
                .accessibilityIdentifier("chat-menu-about")
        }
        let panels = ChatPanel.offered(feed)
        if !panels.isEmpty {
            Menu("Panels", systemImage: "rectangle.stack") {
                ForEach(panels) { panel in
                    Button(panel.title, systemImage: panel.symbol) { feed.sheet = .panel(panel) }
                        .accessibilityIdentifier("chat-menu-" + panel.rawValue)
                }
            }
        }
        Button("Chats Show: \(feed.shows.title)…", systemImage: "text.line.first.and.arrowtriangle.forward") {
            feed.sheet = .shows
        }
        .accessibilityIdentifier("chat-menu-shows")
        if feed.lastWholeTurn != nil, !feed.isSide {
            if feed.state?.can.contains("fork") == true {
                Button("Fork from the Last Answer", systemImage: "arrow.triangle.branch") {
                    if let at = feed.lastWholeTurn,
                        let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: nil)
                    {
                        host.openAgent(words: words)
                    }
                }
            }
            ChatCarryItems(host: host, terminal: terminal, feed: feed)
            Button("Continue with Another Agent…", systemImage: "arrow.turn.up.right") { feed.sheet = .continueWith }
                .accessibilityIdentifier("chat-menu-continue")
        }
        ChatAgentHereItems(host: host, feed: feed, all: feed.agentsHere(on: host, in: terminal), works: feed.busy)
        if let back = feed.undoable {
            Button("Undo Going Back", systemImage: "arrow.uturn.backward") { feed.undoRewind(note: back.id) }
                .accessibilityIdentifier("chat-menu-undo")
        }
        Divider()
    }
}

/// The chat's own sheets over the chat. Its About is a page of the
/// session, with the others: it stays open as the device folds.
struct ChatSheets: ViewModifier {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet

    func body(content: Content) -> some View {
        content
            .sheet(
                item: Binding(
                    get: { feed.sheet?.page == false ? feed.sheet : nil },
                    set: { if $0 != nil || feed.sheet?.page == false { feed.sheet = $0 } })
            ) { sheet in
                switch sheet {
                case .continueWith: ChatContinueSheet(host: host, terminal: terminal, feed: feed)
                case .elsewhere: ChatContinueSheet(host: host, terminal: terminal, feed: feed, others: true)
                case .model:
                    ChatStartsWith(
                        host: host, feed: feed, agent: feed.program(on: host, in: terminal),
                        account: feed.account(on: host, in: terminal))
                case .access: ChatAccessSheet(feed: feed)
                case .shows: ChatShowsSheet(feed: feed)
                case .usage: UsageSheet(host: host, name: fleet.computerName(host))
                case .note: PlanNoteSheet(terminal: terminal, feed: feed)
                case .ran(let turn): ChatRanSheet(feed: feed, turn: turn)
                case .output(let step): ChatOutputSheet(feed: feed, step: step)
                case .running: ChatWorkingSheet(feed: feed)
                case .pasted(let id):
                    if let file = feed.attached.first(where: { $0.id == id }) { ChatPastedSheet(feed: feed, file: file) }
                case .choice(let look): ChatPreviewSheet(feed: feed, look: look)
                case .form(let ask): ChatFormSheet(feed: feed, ask: ask)
                case .carry(let ask): ChatCarrySheet(host: host, terminal: terminal, feed: feed, ask: ask)
                case .panel, .about: EmptyView()
                }
            }
            .onChange(of: feed.sheet, initial: true) { _, sheet in
                guard let sheet, sheet.page else { return }
                feed.sheet = nil
                let page: WorkPage = sheet == .panel(.agents) ? .agents : .about(ChatAboutPart(sheet))
                fleet.open(page, of: terminal.id, on: host)
            }
    }
}

/// The MCP servers of a chat's agent, as its computer tells them: with how
/// each stands where the agent says so, and those of the person's list there
/// that the chat has not yet beside them.
struct ChatServers {
    struct Server: Identifiable {
        let id: Int
        let name: String
        /// How it stands; none where nothing tells that.
        let state: String?
        /// Its circle: none where the agent tells no state of any.
        let ink: Color?
        /// How it stands, where it is from, and since or until when the chat
        /// has it: "Connected · Your list".
        let line: String
        /// Why it failed, or why the chat is not given it.
        let why: String?
        let can: Set<String>
        let tools: [(name: String, about: String)]
    }

    let all: [Server]
    /// How many of its servers are connected; how many there are where the
    /// agent does not tell that.
    let count: String?
    /// The computer has a list for every agent, where one can be added.
    let listed: Bool
    /// What is said under them.
    let notes: [String]

    init(_ told: ChatValue, of agent: String) {
        let has = Array((told["servers"]?.array ?? []).prefix(100))
        let soon = (told["soon"]?.array ?? []).prefix(100)
        let tells = told["tells"]?.string
        all = (has + soon).enumerated().map { Server($0.offset, $0.element, stands: tells == nil) }
        listed = tells != nil || told["soon"] != nil
        if has.isEmpty {
            count = nil
        } else if tells == nil {
            let on = has.filter { $0["state"]?.string == "on" }.count
            count = String(localized: "\(on) of \(has.count) connected")
        } else {
            count = has.count == 1 ? String(localized: "1 server") : String(localized: "\(has.count) servers")
        }
        var notes = [String]()
        if let problem = told["problem"]?.string { notes.append(ChatWords.sentences(problem)) }
        // What is wrong with it is mended there: a phone reads the list only.
        if (has + soon).contains(where: { $0["list"]?.bool == true && $0["why"]?.string != nil }) {
            notes.append(String(localized: "Try or change one of your list in MCP Servers, on a computer."))
        }
        if let why = told["none"]?.string {
            notes.append(String(localized: "\(agent) has none of your list.") + " " + ChatWords.local(why) + ".")
        }
        if told["commands"]?.bool == true {
            notes.append(String(localized: "\(agent) takes only servers that are a command."))
        }
        if let tells, !has.isEmpty {
            let words =
                switch tells {
                case "": String(localized: "\(agent) does not tell a chat whether they are connected.")
                case "/mcps": String(localized: "\(agent) tells its state in its own /mcps, in its Terminal.")
                default: String(localized: "\(agent) tells its state in its own /mcp, in its Terminal.")
                }
            notes.append(words)
        }
        self.notes = notes
    }
}

extension ChatServers.Server {
    /// `stands`: the agent tells how its servers stand.
    init(_ at: Int, _ told: ChatValue, stands: Bool) {
        id = at
        name = told["name"]?.string ?? ""
        let state = told["state"]?.string ?? (stands && told["list"]?.bool != true ? "" : nil)
        self.state = state
        // One the chat has not yet is as quiet as one that is off.
        ink = state.map(Self.ink) ?? (stands ? Ink.tertiary : nil)
        let place = told["list"]?.bool == true ? String(localized: "Your list") : told["where"]?.string.map(Self.place)
        let when = Self.when(told["from"]?.string, told["until"]?.string)
        line = (state == nil ? [when, place] : [state.map(Self.words), place, when])
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: " · ")
        why = told["why"]?.string.flatMap { state == nil || state == "failed" ? ChatWords.local($0) : nil }
        can = Set((told["can"]?.array ?? []).compactMap(\.string))
        tools = (told["tools"]?.array ?? []).map { ($0["name"]?.string ?? "", $0["about"]?.string ?? "") }
    }

    private static func words(_ state: String) -> String {
        switch state {
        case "on": String(localized: "Connected")
        case "signin": String(localized: "Needs you to sign in")
        case "starting": String(localized: "Starting")
        case "off": String(localized: "Turned off")
        case "ready": String(localized: "Starts when it is used")
        default: String(localized: "Failed")
        }
    }

    private static func ink(_ state: String) -> Color {
        switch state {
        case "on": Ink.done
        case "signin": Ink.waitingText
        case "starting": Ink.working
        case "off", "ready": Ink.tertiary
        default: Ink.failed
        }
    }

    private static func place(_ word: String) -> String {
        switch word {
        case "user": String(localized: "Yours")
        case "project": String(localized: "This project")
        case "local": String(localized: "Yours, in this project")
        case "plugin": String(localized: "A plugin")
        case "managed", "enterprise": String(localized: "Your organization")
        case "claudeai": String(localized: "Claude.ai")
        case "dynamic": String(localized: "Given at start")
        default: word
        }
    }

    /// From when the chat has it as it is in the list, or until when it has
    /// one that left the list.
    private static func when(_ from: String?, _ until: String?) -> String? {
        switch (from, until) {
        case ("start", _): String(localized: "Once Moonship starts it again")
        case ("chat", _): String(localized: "In a new chat")
        case (.some, _): String(localized: "From your next message")
        case (_, "start"): String(localized: "Until it is started again")
        case (_, "chat"): String(localized: "For as long as this chat goes on")
        case (_, .some): String(localized: "Until your next message")
        default: nil
        }
    }
}
