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

extension ChatItem {
    /// The step of a sub-agent of the agent's own.
    var helper: Bool { kind == "step" && self["in"]?.string == nil && self["verb"]?.string == "agent" }
    /// A step that goes on by itself: such a sub-agent, or a command in the background.
    var byItself: Bool { helper || kind == "step" && self["in"]?.string == nil && self["background"]?.bool == true }
}

extension ChatFeed {
    /// What goes on by itself, oldest first: sub-agents at work and commands
    /// in the background. What a sub-agent does is in its own step.
    var running: [ChatItem] { items.filter { $0.byItself && $0.state == "doing" } }

    /// The sub-agents at work.
    var helpers: [ChatItem] { running.filter(\.helper) }

    /// The sub-agents that ended beside those at work, in a turn of theirs or after the
    /// first of them began: the failed, then the stopped, then the done, in each the
    /// newest first (0.48).
    var endedBeside: [ChatItem] { Self.endedBeside(items) }

    static func endedBeside(_ items: [ChatItem]) -> [ChatItem] {
        guard let first = items.firstIndex(where: { $0.helper && $0.state == "doing" }) else { return [] }
        let turns = Set(items[first...].filter { $0.helper && $0.state == "doing" }.compactMap(\.turn))
        let beside = items.indices.reversed().map { (at: $0, item: items[$0]) }
            .filter { $0.item.helper && ($0.at > first || $0.item.turn.map(turns.contains) == true) }
        return ["failed", "stopped", "done"].flatMap { end in beside.map(\.item).filter { $0.state == end } }
    }

    /// The turns of those at work that were told folded: who ended in them is not here.
    var helpersApart: [String] { Set(helpers.compactMap(\.turn)).filter { session.left[$0] != nil }.sorted() }

    /// All of those turns, while the list of what goes on is looked at.
    func bringHelpers() async { for turn in helpersApart { try? await session.whole(turn: turn) } }

    /// The steps that ask the person something now, through a card of their own.
    var asksNow: Set<String> {
        Set(
            items.filter { $0.kind == "ask" && $0.state == "open" }
                .flatMap { [$0["in"]?.string, $0["step"]?.string].compactMap(\.self) })
    }

    /// The chat goes to a step, and has it open: a press on one of those that go on by
    /// themselves, or that ended beside them. The page of one that is only counted so far
    /// comes first.
    func show(_ step: ChatItem) {
        stays()
        guard !far(step.id) else { return reach(step.id) }
        opened.insert(step.id)
        let rows = Self.rows(
            items, state: state, opened: opened, shows: shows, over: over, left: left, rests: rests)
        if !rows.contains(where: { $0.shows(step.id) }), let turn = step.turn { open(turn) { $0.id == step.id } }
        sought = step.id
    }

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
        if shells > 0 {
            parts.append(shells == 1 ? String(localized: "1 shell") : String(localized: "\(shells) shells"))
        }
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

/// What goes on by itself, one row each, and under a line from side to side the
/// sub-agents that ended beside those at work.
struct ChatRunningRows: View {
    let steps: [ChatItem]
    let feed: ChatFeed

    var body: some View {
        let ended = feed.endedBeside
        let asks = feed.asksNow
        ForEach(steps) { step in
            ChatRunningRow(step: step, asks: asks.contains(step.id), feed: feed)
                .alignmentGuide(.listRowSeparatorLeading) {
                    step.id == steps.last?.id && !ended.isEmpty ? 0 : $0[.listRowSeparatorLeading]
                }
        }
        ForEach(ended) { ChatRunningRow(step: $0, feed: feed) }
    }
}

/// Something that runs by itself: what and for how long, and its stop. Under a
/// sub-agent what it does now, or that it asks something; of one that ended how long
/// it took, and what came of it (0.48). A press leads to its step in the chat.
struct ChatRunningRow: View {
    let step: ChatItem
    var asks = false
    let feed: ChatFeed
    /// Why it was not stopped.
    @State private var refused: String?
    @Environment(\.dynamicTypeSize) private var size
    @PageStack private var stack

    private var works: Bool { step.state == "doing" }

    var body: some View {
        HStack(spacing: 10) {
            sign.frame(width: 20)
            Button {
                feed.show(step)
                stack.close()
            } label: {
                Group {
                    if works {
                        TimelineView(.periodic(from: .now, by: 1)) { words(at: feed.clock($0.date)) }
                    } else {
                        words(at: .now)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain)
            if works, step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed, refused: $refused) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-running-" + step.id)
    }

    /// The failed one stands out, and one that asks; how the others ended is quiet.
    @ViewBuilder private var sign: some View {
        switch step.state {
        case "doing": StatusGlyph(state: asks ? .question : .working, size: 18)
        case "failed": StatusGlyph(state: .failed, size: 18)
        case "stopped":
            Image(systemName: "stop.circle").resizable().scaledToFit().frame(width: 18, height: 18)
                .foregroundStyle(Ink.secondary).accessibilityLabel(Text("Stopped"))
        default:
            Image(systemName: "checkmark.circle").resizable().scaledToFit().frame(width: 18, height: 18)
                .foregroundStyle(Ink.secondary).accessibilityLabel(Text("Done"))
        }
    }

    private func words(at now: Date) -> some View {
        let large = size.isAccessibilitySize
        let command = !step.helper
        let about = step.about
        let what = about ?? (command ? step["short"]?.string : nil) ?? step["what"]?.string ?? ""
        let time =
            works
            ? feed.since(step).flatMap { ChatTime.since($0, at: now) } : step["ms"]?.int.flatMap(ChatTime.duration)
        return VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(verbatim: what.isEmpty ? ChatWords.local(step["title"]?.string ?? "") : what)
                    .font(about == nil && !step.worded ? .subheadline.monospaced() : .body)
                    .foregroundStyle(["stopped", "done"].contains(step.state) ? Ink.secondary : .primary)
                    .lineLimit(large ? 3 : about == nil && command ? 1 : 2)
                    .multilineTextAlignment(.leading)
                if !large, let time {
                    Spacer(minLength: 0)
                    self.time(time)
                }
            }
            if large, let time { self.time(time) }
            if command {
                Text("Command").font(.subheadline).foregroundStyle(Ink.secondary)
            } else {
                under(at: now)
            }
            if let refused {
                Text(verbatim: ChatWords.sentences(refused)).font(.footnote).foregroundStyle(Ink.failedText)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func time(_ time: String) -> some View {
        Text(verbatim: time).font(.subheadline).foregroundStyle(Ink.secondary).monospacedDigit().fixedSize()
    }

    /// The line under a sub-agent's name. What is not known of one at work is not said.
    @ViewBuilder private func under(at now: Date) -> some View {
        if asks {
            Text("Asks you").font(.subheadline).foregroundStyle(Ink.waitingText)
        } else if works {
            let since = step["does"]?["since"]?.number.flatMap { ChatTime.since($0, at: now) }
            HStack(alignment: .firstTextBaseline, spacing: 6) {
                if let does = step["does"]?["text"]?.string, !does.isEmpty {
                    Text(verbatim: ChatVisible.text(ChatWords.shared.now(does, step: nil))).lineLimit(
                        size.isAccessibilitySize ? 3 : 1
                    )
                    .multilineTextAlignment(.leading)
                } else {
                    Text("Sub-agent")
                }
                if let since { Text(verbatim: since).foregroundStyle(Ink.tertiary).monospacedDigit().fixedSize() }
            }
            .font(.subheadline).foregroundStyle(Ink.secondary)
        } else {
            Text(verbatim: Self.came(of: step)).font(.subheadline)
                .foregroundStyle(step.state == "failed" ? Ink.failedText : Ink.secondary)
                .lineLimit(size.isAccessibilitySize ? 4 : 2).multilineTextAlignment(.leading)
        }
    }

    /// One line of what came of one that ended, in its own words: why it failed, else how
    /// its report begins. Only what the program says of it is said in the phone's language.
    static func came(of step: ChatItem) -> String {
        if let came = step["came"]?.string, !came.isEmpty {
            return step.state != "failed" && came == step["why"]?.string
                ? ChatWords.sentences(came) : ChatVisible.text(came)
        }
        return switch step.state {
        case "failed": String(localized: "Failed")
        case "stopped": String(localized: "Stopped")
        default: String(localized: "Done")
        }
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
                        ChatRunningRows(steps: feed.running, feed: feed)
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
        .task(id: feed.helpersApart) { await feed.bringHelpers() }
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
