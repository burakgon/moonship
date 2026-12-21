import MoonshipBridge
import SwiftUI

/// Counts of tokens as the window writes them: 412K, 1.8M.
enum ChatCount {
    static func tokens(_ count: Double) -> String {
        guard count.isFinite, count >= 0 else { return "0" }
        if count >= 999_500 {
            let tenths = (count / 100_000).rounded()
            return tenths.truncatingRemainder(dividingBy: 10) == 0
                ? "\(Int(tenths / 10))M" : (tenths / 10).formatted(.number.precision(.fractionLength(1))) + "M"
        }
        return count >= 1000 ? "\(Int((count / 1000).rounded()))K" : "\(Int(count))"
    }

    /// "1.8M in · 1.6M cached · 92K out".
    static func used(_ usage: ChatUsage) -> String {
        var parts = [String(localized: "\(tokens(usage.input)) in")]
        if usage.cached > 0 { parts.append(String(localized: "\(tokens(usage.cached)) cached")) }
        parts.append(String(localized: "\(tokens(usage.output)) out"))
        return parts.joined(separator: " · ")
    }

    static func cost(_ dollars: Double) -> String {
        dollars.formatted(.currency(code: "USD").precision(.fractionLength(2)))
    }
}

/// Where the conversation was compacted: a quiet break with the sizes it
/// went between, where the agent tells them.
struct ChatCompacted: View {
    let item: ChatItem

    private var words: String {
        if let before = item["before"]?.number, let after = item["after"]?.number, before > 0, after >= 0 {
            return String(
                localized: "Conversation compacted · \(ChatCount.tokens(before)) → \(ChatCount.tokens(after)) tokens")
        }
        return String(localized: "Conversation compacted")
    }

    var body: some View {
        HStack(spacing: 10) {
            Rectangle().fill(Ink.rule).frame(height: 1)
            Text(verbatim: words).chatFont(size: 13.5, digits: true).foregroundStyle(Ink.secondary)
                .lineLimit(2).multilineTextAlignment(.center).layoutPriority(1)
            Rectangle().fill(Ink.rule).frame(height: 1)
        }
        .frame(minHeight: 34)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-compacted")
    }
}

/// The last five lines of a command that runs, as they come, with how long
/// it has run.
struct ChatLiveTail: View {
    let out: String
    let since: Double?
    @Environment(\.theme) private var theme

    static func tail(_ out: String, lines: Int = 5) -> [String] {
        let all = out.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        let trimmed = all.last?.isEmpty == true ? Array(all.dropLast()) : all
        return Array(trimmed.suffix(lines))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            ForEach(Array(Self.tail(out).enumerated()), id: \.offset) { _, line in
                Text(verbatim: line.isEmpty ? " " : line).chatFont(size: 12, design: .monospaced)
                    .foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.tail)
            }
            if let since {
                TimelineView(.periodic(from: .now, by: 1)) { context in
                    let ms = context.date.timeIntervalSince1970 * 1000 - since
                    if ms >= 0, ms < 24 * 3600 * 1000, let time = ChatTime.duration(Int(ms)) {
                        Text("Running for \(time)").chatFont(size: 12, digits: true).foregroundStyle(Ink.tertiary)
                    }
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10).background(Color(rgb: theme.foreground).opacity(0.05), in: .rect(cornerRadius: 10))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-live-output")
    }
}

/// Stops one step that goes on by itself, the conversation going on.
struct ChatStopStep: View {
    let item: ChatItem
    let feed: ChatFeed
    /// As a round control, as in About's list of what runs.
    var round = false
    @State private var asked = false

    var body: some View {
        Button {
            asked = true
            Task {
                do {
                    try await feed.session.request(["do": "act", "id": item.id, "action": "stop"])
                } catch ChatFailure.refused(let words) {
                    feed.problemWithSend = words
                    asked = false
                } catch { asked = false }
            }
        } label: {
            if round {
                Image(systemName: "stop.fill").font(.caption2)
                    .frame(width: 28, height: 28).background(Plane.field, in: .circle)
                    .frame(width: 44, height: 44).contentShape(.rect)
            } else {
                Text("Stop").chatFont(size: 13.5, weight: .semibold)
                    .padding(.horizontal, 12).frame(minHeight: 30)
                    .background(Ink.failed.opacity(0.14), in: .capsule)
                    .foregroundStyle(Ink.failed)
            }
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text("Stop"))
        .disabled(asked)
        .accessibilityIdentifier("chat-stop-step-" + item.id)
    }
}

extension ChatFeed {
    /// The steps that go on by themselves: sub-agents and commands in the
    /// background, oldest first.
    var running: [ChatItem] {
        items.filter { $0.kind == "step" && $0.state == "doing" && $0["background"]?.bool == true }
    }

    /// A card that waits for a person inside one of them.
    var runningAsks: Bool {
        let inside = Set(running.map(\.id))
        return (state?.asks ?? []).contains { id in
            items.first { $0.id == id }.flatMap { $0["in"]?.string }.map(inside.contains) ?? false
        }
    }
}

/// What the agent has under way, on the plane above the field while it
/// works: the step of its plan and how far along ("2/3"), then what runs
/// beside it and for how long. A press opens About at what runs.
struct ChatStepLine: View {
    let feed: ChatFeed
    let open: () -> Void

    private var steps: [ChatValue] { feed.plan?["steps"]?.array ?? [] }

    /// "1 agent · 2 shells": what goes on by itself.
    private var running: [String] {
        let agents = feed.running.filter { $0["verb"]?.string == "agent" }.count
        let shells = feed.running.count - agents
        var parts = [String]()
        if agents > 0 { parts.append(agents == 1 ? String(localized: "1 agent") : String(localized: "\(agents) agents")) }
        if shells > 0 { parts.append(shells == 1 ? String(localized: "1 shell") : String(localized: "\(shells) shells")) }
        return parts
    }

    /// Since when it works: its turn's start, else the oldest of what runs.
    private var since: Double? {
        feed.items.last { $0.kind == "turn" && $0["end"] == nil }?["began"]?.number
            ?? feed.running.compactMap { $0["began"]?.number }.min()
    }

    var body: some View {
        let current =
            steps.firstIndex { $0["state"]?.string == "doing" } ?? steps.firstIndex { $0["state"]?.string != "done" }
        let words = current.flatMap { steps[$0]["text"]?.string } ?? String(localized: "Working")
        let count = steps.isEmpty ? nil : Text(verbatim: "\((current ?? steps.count - 1) + 1)/\(steps.count)")
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let time = since.flatMap { began -> String? in
                let ms = context.date.timeIntervalSince1970 * 1000 - began
                return ms >= 0 && ms < 24 * 3600 * 1000 ? ChatTime.duration(Int(ms)) : nil
            }
            let detail = (running + [time].compactMap { $0 }).joined(separator: " · ")
            StepLine(
                step: Text(verbatim: words), count: count,
                detail: detail.isEmpty ? nil : Text(verbatim: detail),
                shortDetail: time.map { Text(verbatim: $0) }, open: open)
        }
        .accessibilityIdentifier("chat-step")
    }
}

/// A part of About, where a command or the step line opens it.
enum ChatAboutPart: Hashable {
    case top, context, running, todos, mcp

    init?(_ sheet: ChatSheet?) {
        switch sheet {
        case .panel(.status)?: self = .top
        case .panel(.context)?: self = .context
        case .panel(.todos)?: self = .todos
        case .panel(.mcp)?: self = .mcp
        case .running?: self = .running
        default: return nil
        }
    }
}

extension ChatSheet {
    /// About and its parts are one page pushed over the chat, not sheets.
    var page: Bool {
        switch self {
        case .panel, .about, .running: true
        case .continueWith, .access, .shows: false
        }
    }
}

/// What a conversation is, what it has used and what it has under way, on
/// one page: the agent, its model, mode and folder; how full its context is
/// and what it used; what runs by itself, each with its stop; its to-dos;
/// its MCP servers and how much a chat shows. "/status", "/context",
/// "/cost", "/todos" and "/mcp" open it at their part.
struct ChatAboutPage: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    var at: ChatAboutPart?
    @Environment(Fleet.self) private var fleet
    @State private var servers: Int?

    private func shown(_ id: String) -> String? {
        ChatStart.option(feed.state, id).flatMap { $0["shown"]?.string ?? $0["value"]?.string }.map(ChatWords.local)
    }

    private var steps: [ChatValue] { feed.items.last { $0.kind == "plan" }?["steps"]?.array ?? [] }
    private var can: Set<String> { feed.state?.can ?? [] }

    var body: some View {
        ScrollViewReader { reader in
            List {
                Section { facts }.id(ChatAboutPart.top)
                if feed.state?.context != nil || feed.state?.usage != nil {
                    Section {
                        context
                    } header: {
                        SectionTitle("Context")
                    }
                    .id(ChatAboutPart.context)
                }
                if !feed.running.isEmpty {
                    Section {
                        ForEach(feed.running) { step in running(step) }
                    } header: {
                        SectionTitle(Text("Running · \(feed.running.count)"))
                    }
                    .id(ChatAboutPart.running)
                }
                if !steps.isEmpty {
                    let done = steps.filter { $0["state"]?.string == "done" }.count
                    Section {
                        ForEach(Array(steps.enumerated()), id: \.offset) { _, step in todo(step) }
                    } header: {
                        SectionTitle(Text("To-dos · \(done)/\(steps.count)"))
                    }
                    .id(ChatAboutPart.todos)
                    .accessibilityIdentifier("chat-panel-todos")
                }
                Section {
                    if can.contains("mcp") {
                        NavigationLink {
                            ChatPanelLook(host: host, terminal: terminal, feed: feed, panel: .mcp)
                                .navigationTitle(Text("MCP Servers")).navigationBarTitleDisplayMode(.inline)
                                .hidesPlaces()
                        } label: {
                            HStack {
                                Text("MCP Servers")
                                Spacer(minLength: 12)
                                if let servers { Text(verbatim: "\(servers)").foregroundStyle(.secondary) }
                            }
                        }
                        .accessibilityIdentifier("chat-about-mcp")
                    }
                    Picker("Show in Chat", selection: Binding(get: { feed.shows }, set: { ChatShows.choose($0) })) {
                        ForEach(ChatShows.allCases) { Text($0.title).tag($0) }
                    }
                    .accessibilityIdentifier("chat-about-shows")
                    let files = turnsChanged
                    if files > 0 {
                        Button {
                            fleet.panel = .changes(host.id, terminal.id)
                        } label: {
                            HStack {
                                Text(files == 1 ? "1 file changed" : "\(files) files changed")
                                Spacer()
                                Text("Review Changes").foregroundStyle(.secondary)
                            }
                        }
                        .accessibilityIdentifier("chat-about-changes")
                    }
                }
                .id(ChatAboutPart.mcp)
            }
            .listStyle(.plain)
            .task {
                try? await Task.sleep(for: .milliseconds(250))
                if let at { withAnimation { reader.scrollTo(at, anchor: .top) } }
            }
        }
        .navigationTitle("About")
        .navigationSubtitle(Text(verbatim: terminal.facts.displayName))
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu {
                if can.contains("compact") {
                    Button("Compact Conversation", systemImage: "arrow.down.right.and.arrow.up.left") {
                        feed.ask(["do": "compact"])
                    }
                }
                let stoppable = feed.running.filter { $0["stop"]?.bool == true }
                if !stoppable.isEmpty {
                    Button("Stop All", systemImage: "stop.fill", role: .destructive) {
                        for step in stoppable { feed.ask(["do": "act", "id": step.id, "action": "stop"]) }
                    }
                    .accessibilityIdentifier("chat-stop-all")
                }
            }
        }
        .hidesPlaces()
        .task {
            guard can.contains("mcp") else { return }
            let told = try? await feed.session.request(["do": "look", "at": "mcp"])
            servers = told?["servers"]?.array?.count
        }
    }

    /// The agent, its model, mode and folder. The agent's own status opens
    /// from its row: version, account, the conversation's id.
    @ViewBuilder private var facts: some View {
        let agent = feed.agentName + (profileTitle.map { " · " + $0 } ?? "")
        if can.contains("status") {
            NavigationLink {
                ChatPanelLook(host: host, terminal: terminal, feed: feed, panel: .status)
                    .navigationTitle(Text(verbatim: feed.agentName)).navigationBarTitleDisplayMode(.inline)
                    .hidesPlaces()
            } label: {
                fact("Agent", agent)
            }
            .accessibilityIdentifier("chat-panel-status")
        } else {
            fact("Agent", agent)
        }
        if let model = shown("model") {
            fact("Model", [model, shown("effort")].compactMap { $0 }.joined(separator: " · "))
        }
        if let mode = modeWords { fact("Mode", mode) }
        if let folder = feed.hello?.folder, !folder.isEmpty {
            fact("Folder", ChatAboutPage.folder(folder))
        }
    }

    /// The mode as the field's menu names it.
    private var modeWords: String? {
        if let access = ChatAccess(feed.state) {
            if access.plan?.on == true { return String(localized: "Plan", comment: "A chat's mode in one word") }
            return access.current.map(ChatAccess.menuWord)
        }
        return shown("mode")
    }

    /// A folder under the home folder, as "~/Developer/orbit".
    static func folder(_ path: String) -> String {
        let parts = path.split(separator: "/", omittingEmptySubsequences: true)
        if parts.count >= 2, parts[0] == "Users" || parts[0] == "home" {
            return (["~"] + parts.dropFirst(2).map(String.init)).joined(separator: "/")
        }
        return path
    }

    /// How full its context is, what it used, and what that cost. Its
    /// parts open from the first row.
    @ViewBuilder private var context: some View {
        if let context = feed.state?.context, context.of > 0 {
            let fullness = VStack(alignment: .leading, spacing: 8) {
                HStack {
                    Text("\(ChatCount.tokens(context.used)) / \(ChatCount.tokens(context.of)) tokens")
                        .monospacedDigit()
                    Spacer(minLength: 12)
                    Text(min(1, context.used / context.of), format: .percent.precision(.fractionLength(0)))
                        .foregroundStyle(.secondary).monospacedDigit()
                }
                ProgressView(value: min(1, context.used / context.of)).tint(.primary)
            }
            .padding(.vertical, 4)
            .accessibilityElement(children: .combine)
            if can.contains("context") {
                NavigationLink {
                    ChatPanelLook(host: host, terminal: terminal, feed: feed, panel: .context)
                        .navigationTitle(Text("Context")).navigationBarTitleDisplayMode(.inline)
                        .hidesPlaces()
                } label: {
                    fullness
                }
                .accessibilityIdentifier("chat-panel-context")
            } else {
                fullness
            }
        }
        if let usage = feed.state?.usage {
            fact(Text(String(localized: "about.used", defaultValue: "Used")), ChatCount.used(usage))
            if let cost = usage.cost { fact("Cost", ChatCount.cost(cost)) }
        }
    }

    /// Something that runs by itself: what, what kind and for how long, and
    /// its stop.
    private func running(_ step: ChatItem) -> some View {
        let command = step["verb"]?.string != "agent"
        let what = command ? (step["short"]?.string ?? step["what"]?.string ?? "") : (step["what"]?.string ?? "")
        return HStack(spacing: 10) {
            ProgressView().controlSize(.small).frame(width: 20)
            Button {
                feed.opened.insert(step.id)
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: what.isEmpty ? ChatWords.local(step["title"]?.string ?? "") : what)
                        .font(command ? .subheadline.monospaced() : .body).lineLimit(1)
                    TimelineView(.periodic(from: .now, by: 1)) { context in
                        let kind = command ? String(localized: "Command") : ChatWords.local(step["title"]?.string ?? "")
                        let time = step["began"]?.number.flatMap { began in
                            ChatTime.duration(Int(context.date.timeIntervalSince1970 * 1000 - began))
                        }
                        Text(verbatim: ([kind] + [time].compactMap { $0 }).joined(separator: " · "))
                            .font(.subheadline).foregroundStyle(.secondary).monospacedDigit()
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            if step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed, round: true) }
        }
    }

    private func todo(_ step: ChatValue) -> some View {
        let state = step["state"]?.string
        return HStack(spacing: 10) {
            Group {
                switch state {
                case "done": StatusGlyph(state: .done, size: 18)
                case "doing": StatusGlyph(state: .working, size: 18)
                default: Image(systemName: "circle").foregroundStyle(.tertiary)
                }
            }
            .frame(width: 20)
            Text(verbatim: step["text"]?.string ?? "").foregroundStyle(state == "done" ? Color.secondary : Color.primary)
        }
        .accessibilityElement(children: .combine)
    }

    private var profileTitle: String? {
        guard let id = host.layout.profiles[terminal.id] else { return nil }
        return host.agentProfiles?.first { $0.id == id }?.name.nilIfEmpty
    }

    /// Files the turns of this conversation changed, as their cards count them.
    private var turnsChanged: Int {
        feed.items.filter { $0.kind == "turn" }.compactMap { $0["files"]?.int }.max() ?? 0
    }

    private func fact(_ name: LocalizedStringKey, _ value: String) -> some View {
        fact(Text(name), value)
    }

    private func fact(_ name: Text, _ value: String) -> some View {
        HStack(alignment: .firstTextBaseline) {
            name
            Spacer(minLength: 12)
            Text(verbatim: value).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                .textSelection(.enabled)
        }
        .accessibilityElement(children: .combine)
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
