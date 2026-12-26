import MoonshipBridge
import SwiftUI

/// Counts of tokens as the window writes them: 412K, 1.8M.
enum ChatCount {
    static func tokens(_ count: Double) -> String {
        guard count.isFinite, count >= 0, count < 1e15 else { return "0" }
        if count >= 999_500 {
            let tenths = (count / 100_000).rounded()
            return tenths.truncatingRemainder(dividingBy: 10) == 0
                ? "\(Int(tenths / 10))M" : (tenths / 10).formatted(.number.precision(.fractionLength(1))) + "M"
        }
        return count >= 1000 ? "\(Int((count / 1000).rounded()))K" : "\(Int(count))"
    }

    /// "1.8M in · 1.6M cached · 92K out", of those the agent tells; none of
    /// one that tells no tokens.
    static func used(_ usage: ChatUsage) -> String? {
        var parts = [String]()
        if let input = usage.input, input > 0 { parts.append(String(localized: "\(tokens(input)) in")) }
        if let cached = usage.cached, cached > 0 { parts.append(String(localized: "\(tokens(cached)) cached")) }
        if let output = usage.output, output > 0 { parts.append(String(localized: "\(tokens(output)) out")) }
        return parts.isEmpty ? nil : parts.joined(separator: " · ")
    }

    /// A part of a conversation's room, `of` more than nothing: "48K · 18%".
    static func share(_ count: Double, of: Double) -> String {
        "\(tokens(count)) · " + (Double(percent(count, of: of)) / 100).formatted(.percent.precision(.fractionLength(0)))
    }

    private static func percent(_ count: Double, of: Double) -> Int {
        Int(min(9_999, max(0, count / of * 100)).rounded())
    }

    static func cost(_ dollars: Double) -> String {
        dollars.formatted(.currency(code: "USD").precision(.fractionLength(2)))
    }

    /// How full a conversation is: "84K of 1M tokens · 8%".
    static func fullness(used: Double, of: Double) -> String {
        String(localized: "\(tokens(used)) of \(tokens(of)) tokens · \(percent(used, of: of))%")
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
            Text(verbatim: words).chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.secondary)
                .lineLimit(2).multilineTextAlignment(.center).layoutPriority(1)
            Rectangle().fill(Ink.rule).frame(height: 1)
        }
        .frame(minHeight: 34)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-compacted")
    }
}

/// The last five lines of a command that runs, as they come.
struct ChatLiveTail: View {
    let out: String

    static func tail(_ out: String, lines: Int = 5) -> [String] {
        let all = out.split(separator: "\n", omittingEmptySubsequences: false).map(String.init)
        let trimmed = all.last?.isEmpty == true ? Array(all.dropLast()) : all
        return Array(trimmed.suffix(lines))
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(Array(Self.tail(out).enumerated()), id: \.offset) { _, line in
                Text(verbatim: line.isEmpty ? " " : line).chatFont(size: ChatType.output, design: .monospaced)
                    .foregroundStyle(Ink.secondary).lineLimit(1).truncationMode(.tail)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(.horizontal, 12).padding(.vertical, 10)
        .background(Plane.raised, in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-live-output")
    }
}

/// Stops one step that goes on by itself, the conversation going on. Why it
/// did not is said by the row it stands in, where that takes it, else over
/// the field.
struct ChatStopStep: View {
    let item: ChatItem
    let feed: ChatFeed
    var refused: Binding<String?>? = nil
    @State private var asked = false

    var body: some View {
        Button {
            asked = true
            refused?.wrappedValue = nil
            Task {
                do {
                    try await feed.session.request(["do": "act", "id": item.id, "action": "stop"])
                } catch ChatFailure.refused(let words) {
                    if let refused { refused.wrappedValue = words } else { feed.problemWithSend = words }
                    asked = false
                } catch { asked = false }
            }
        } label: {
            Image(systemName: "stop.fill").font(.caption2)
                .frame(width: 28, height: 28).background(Plane.field, in: .circle)
                .frame(width: 44, height: 44).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        // The round stands at the line's end; what a finger reaches goes past it.
        .padding(.vertical, -8).padding(.trailing, -8)
        .accessibilityLabel(Text("Stop"))
        .disabled(asked)
        .accessibilityIdentifier("chat-stop-step-" + item.id)
    }
}

extension ChatFeed {
    /// What goes on by itself, oldest first: sub-agents at work and commands
    /// in the background. What a sub-agent does is in its own step.
    var running: [ChatItem] {
        items.filter {
            $0.kind == "step" && $0.state == "doing" && $0["in"] == nil
                && ($0["background"]?.bool == true || $0["verb"]?.string == "agent")
        }
    }

    /// The sub-agents at work.
    var helpers: [ChatItem] { running.filter { $0["verb"]?.string == "agent" } }

    /// The agent tells what fills the conversation's room.
    var tellsKinds: Bool { state?.can.contains("context") == true }
    /// It tells how full the conversation is, with what fills it or without.
    var tellsContext: Bool { tellsKinds || state?.can.contains("room") == true }
    /// It has MCP servers to show, whether it tells how each stands or not.
    var tellsServers: Bool { state?.can.contains("mcp") == true || state?.can.contains("servers") == true }
}

/// What the agent does now and for how long, on the plane above the field while
/// it works (0.48), with how far along its plan is ("2/3") and what runs beside
/// it. Once its turn is over and its sub-agents work on, for how many it waits.
/// An older program does not tell it: then it is the step of the plan, for as
/// long as the turn works. A press opens About at what runs.
struct ChatStepLine: View {
    let feed: ChatFeed
    let working: Bool
    let open: () -> Void

    private var steps: [ChatValue] { feed.plan?["steps"]?.array ?? [] }
    private var now: ChatNow? { feed.state?.now }

    /// "1 agent · 2 shells": what goes on by itself. Where the agent waits for its
    /// sub-agents, that is what the line says.
    private var running: [String] {
        let agents = feed.helpers.count
        let shells = feed.running.count - agents
        var parts = [String]()
        if agents > 0, now?.agents ?? 0 == 0 {
            parts.append(agents == 1 ? String(localized: "1 agent") : String(localized: "\(agents) agents"))
        }
        if shells > 0 { parts.append(shells == 1 ? String(localized: "1 shell") : String(localized: "\(shells) shells")) }
        return parts
    }

    /// Since when it does that; as an older program tells it since when it works: its
    /// turn's start, else the oldest of what runs.
    private var since: Double? {
        if let now { return now.since }
        return feed.items.last { $0.kind == "turn" && $0["end"] == nil }?["began"]?.number
            ?? feed.running.compactMap { $0["began"]?.number }.min()
    }

    /// How many sub-agents work on after the agent's answer.
    private var alone: String {
        let count = feed.helpers.count
        return count == 1 ? String(localized: "1 sub-agent working") : String(localized: "\(count) sub-agents working")
    }

    var body: some View {
        let steps = working ? steps : []
        let current =
            steps.firstIndex { $0["state"]?.string == "doing" } ?? steps.firstIndex { $0["state"]?.string != "done" }
        let does = now.map { now in ChatWords.shared.now(now.text, step: feed.items.last { $0.id == now.item }) }
        let step = current.flatMap { steps[$0]["text"]?.string }
        let words = does ?? (working ? step ?? String(localized: "Working") : alone)
        let count = steps.isEmpty ? nil : Text(verbatim: "\((current ?? steps.count - 1) + 1)/\(steps.count)")
        TimelineView(.periodic(from: .now, by: 1)) { context in
            let time = since.flatMap { ChatTime.since($0, at: feed.clock(context.date)) }
            let detail = ((working || does != nil ? running : []) + [time].compactMap { $0 }).joined(separator: " · ")
            StepLine(
                step: Text(verbatim: words), count: count,
                detail: detail.isEmpty ? nil : Text(verbatim: detail),
                shortDetail: time.map { Text(verbatim: $0) }, open: open)
        }
        .accessibilityIdentifier("chat-step")
    }
}

/// Something that runs by itself: what, what kind and for how long, and its
/// stop.
struct ChatRunningRow: View {
    let step: ChatItem
    let feed: ChatFeed
    /// Why it was not stopped.
    @State private var refused: String?
    @Environment(\.dynamicTypeSize) private var size
    @ScaledMetric(relativeTo: .body) private var sign: CGFloat = 17

    var body: some View {
        let command = step["verb"]?.string != "agent"
        let about = step.about
        let what = about ?? (command ? step["short"]?.string : nil) ?? step["what"]?.string ?? ""
        let title = ChatWords.local(step["title"]?.string ?? "")
        // Its title is said once, where nothing says what it does.
        let kind = command ? String(localized: "Command") : what.isEmpty ? nil : title
        HStack(spacing: 10) {
            Group {
                if command {
                    ProgressView().controlSize(.small)
                } else {
                    // Within its column at the largest text too.
                    Image(systemName: "sparkle").font(.system(size: min(sign, 20))).foregroundStyle(Ink.working)
                        .accessibilityHidden(true)
                }
            }
            .frame(width: 20)
            Button {
                feed.opened.insert(step.id)
            } label: {
                VStack(alignment: .leading, spacing: 2) {
                    Text(verbatim: what.isEmpty ? title : what)
                        .font(about == nil && !step.worded ? .subheadline.monospaced() : .body)
                        .lineLimit(size.isAccessibilitySize ? 3 : about == nil ? 1 : 2)
                        .multilineTextAlignment(.leading)
                    TimelineView(.periodic(from: .now, by: 1)) { context in
                        let time = feed.since(step).flatMap { ChatTime.since($0, at: feed.clock(context.date)) }
                        Text(verbatim: [kind, time].compactMap { $0 }.joined(separator: " · "))
                            .font(.subheadline).foregroundStyle(Ink.secondary).monospacedDigit()
                    }
                    if let refused {
                        Text(verbatim: ChatWords.sentences(refused)).font(.footnote).foregroundStyle(Ink.failedText)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            if step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed, refused: $refused) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-running-" + step.id)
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
        case .continueWith, .access, .shows, .note, .ran: false
        }
    }
}

/// What a conversation is, what it has used and what it has under way, on
/// one page: the agent, its model, mode and folder; how full its context is
/// and what it used; what runs by itself, each with its stop; its to-dos;
/// its sub-agents, its MCP servers and how much a chat shows. "/status",
/// "/context", "/cost", "/todos" and "/mcp" open it at their part.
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
                Section { facts }.listSectionSeparator(.hidden, edges: .top).id(ChatAboutPart.top)
                if feed.state?.context != nil || feed.state?.usage != nil || feed.tellsContext {
                    Section {
                        context
                    } header: {
                        SectionTitle("Context")
                    }
                    .id(ChatAboutPart.context)
                }
                if !feed.running.isEmpty {
                    Section {
                        ForEach(feed.running) { ChatRunningRow(step: $0, feed: feed) }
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
                    if can.contains("agents") {
                        NavigationLink(value: WorkRoute(.agents, terminal, on: host)) { Text("Sub-agents") }
                            .accessibilityIdentifier("chat-about-agents")
                    }
                    if feed.tellsServers {
                        NavigationLink {
                            ChatPanelLook(feed: feed, panel: .mcp)
                                .navigationTitle(Text("MCP Servers")).navigationBarTitleDisplayMode(.inline)
                                .hidesPlaces()
                        } label: {
                            HStack {
                                Text("MCP Servers")
                                Spacer(minLength: 12)
                                if let servers { Text(verbatim: "\(servers)").foregroundStyle(Ink.secondary) }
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
                            // Changes takes the place of this page.
                            fleet.open(.changes, of: terminal.id, on: host)
                        } label: {
                            HStack {
                                Text(files == 1 ? "1 file changed" : "\(files) files changed")
                                Spacer()
                                WaySign()
                            }
                            .contentShape(.rect)
                        }
                        .accessibilityIdentifier("chat-about-changes")
                    }
                } header: {
                    // No name over these: the room alone parts them from the
                    // group before.
                    Color.clear.frame(height: 1).listRowInsets(EdgeInsets()).accessibilityHidden(true)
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
        .barSubtitle(terminal.facts.displayName)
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
        .task {
            guard feed.tellsServers else { return }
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
                ChatPanelLook(feed: feed, panel: .status)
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
            fact("Folder", FolderPath.short(folder))
        }
    }

    /// The mode as the field's menu names it.
    private var modeWords: String? {
        if let access = ChatAccess(feed.state) { return access.name }
        return shown("mode")
    }

    /// How full its context is, what it used, and what that cost. Where the
    /// agent tells its total, the first row opens the page about it; before
    /// it told one, that row says so.
    @ViewBuilder private var context: some View {
        let total = feed.state?.context
        if feed.tellsContext {
            NavigationLink {
                ChatContextLook(feed: feed)
                    .navigationTitle(Text("Context")).navigationBarTitleDisplayMode(.inline)
                    .hidesPlaces()
            } label: {
                if let total { fullness(total) } else { untold }
            }
            .accessibilityIdentifier("chat-panel-context")
        } else if let total {
            fullness(total)
        }
        if let usage = feed.state?.usage {
            if let used = ChatCount.used(usage) {
                FactRow(value: used, lines: 2) { Text(String(localized: "about.used", defaultValue: "Used")) }
            }
            if let cost = usage.cost { fact("Cost", ChatCount.cost(cost)) }
        }
    }

    private func fullness(_ context: (used: Double, of: Double)) -> some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("\(ChatCount.tokens(context.used)) / \(ChatCount.tokens(context.of)) tokens").monospacedDigit()
                Spacer(minLength: 12)
                Text(min(1, context.used / context.of), format: .percent.precision(.fractionLength(0)))
                    .foregroundStyle(Ink.secondary).monospacedDigit()
            }
            ProgressView(value: min(1, context.used / context.of)).tint(.primary)
        }
        .padding(.vertical, 4)
        .accessibilityElement(children: .combine)
    }

    /// No total was told yet: one that tells what fills the conversation is
    /// asked for it on its page.
    private var untold: some View {
        Text(
            feed.tellsKinds
                ? "What fills the conversation, and how full it is"
                : "\(feed.agentName) has not said how much this conversation holds yet: send a message first."
        )
        .foregroundStyle(Ink.secondary)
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
            Text(verbatim: step["text"]?.string ?? "").foregroundStyle(state == "done" ? Ink.secondary : Color.primary)
        }
        .accessibilityElement(children: .combine)
    }

    private var profileTitle: String? {
        guard let id = host.layout.profiles[terminal.id] else { return nil }
        return host.agentProfiles?.first { $0.id == id }?.name.nilIfEmpty
    }

    /// Files the turns of this conversation changed, as their cards count them.
    private var turnsChanged: Int {
        feed.items.filter { $0.kind == "turn" }.map(\.changed.files).max() ?? 0
    }

    private func fact(_ name: LocalizedStringKey, _ value: String) -> some View {
        FactRow(value: value) { Text(name) }
    }
}

extension String {
    var nilIfEmpty: String? { isEmpty ? nil : self }
}
