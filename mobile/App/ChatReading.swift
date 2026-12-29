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

    /// The same of one that has little room left: from four fifths on.
    static func nearlyFull(used: Double, of: Double) -> String? {
        percent(used, of: of) >= 80 ? fullness(used: used, of: of) : nil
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

/// Stops all of the sub-agents that began together and can be stopped now, the conversation going on (0.53).
struct ChatStopGroup: View {
    let id: String
    let agents: [ChatItem]
    let feed: ChatFeed
    @State private var asked = Set<String>()

    var body: some View {
        let all = ChatFeed.stoppable(agents)
        Button {
            for one in all where asked.insert(one.id).inserted {
                Task {
                    do {
                        try await feed.session.request(["do": "act", "id": one.id, "action": "stop"], again: false)
                    } catch {
                        if case ChatFailure.refused(let words) = error { feed.problemWithSend = words }
                        asked.remove(one.id)
                    }
                }
            }
        } label: {
            ChatStopRound()
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .padding(.vertical, -8).padding(.trailing, -8)
        .accessibilityLabel(Text("Stop All"))
        .disabled(!feed.ready || all.allSatisfy { asked.contains($0.id) })
        .accessibilityIdentifier("chat-stop-group-" + id)
    }
}

/// The round of a Stop at the end of a line.
private struct ChatStopRound: View {
    var body: some View {
        Image(systemName: "stop.fill").font(.caption2)
            .frame(width: 28, height: 28).background(Plane.field, in: .circle)
            .frame(width: 44, height: 44).contentShape(.rect)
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
    /// Whether a workflow shall stop, which is more than its line says.
    @State private var asks = false

    var body: some View {
        Button {
            if item["workflow"] == nil { stop() } else { asks = true }
        } label: {
            ChatStopRound()
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        // The round stands at the line's end; what a finger reaches goes past it.
        .padding(.vertical, -8).padding(.trailing, -8)
        .accessibilityLabel(Text("Stop"))
        // Whether it still goes on nobody knows before its computer has told what is new.
        .disabled(asked || !feed.ready)
        .accessibilityIdentifier("chat-stop-step-" + item.id)
        .askBeside(
            Text("Stop this workflow?"), isPresented: $asks,
            message: Text("“\(item.helperName)”: every sub-agent that works in it stops too.")
        ) {
            Button("Stop Workflow", role: .destructive) { stop() }.identified("chat-stop-workflow")
        }
    }

    private func stop() {
        asked = true
        refused?.wrappedValue = nil
        Task {
            do {
                try await feed.session.request(
                    item.isLine ? ["do": "shell", "stop": true] : ["do": "act", "id": item.id, "action": "stop"],
                    again: false)
            } catch ChatFailure.refused(let words) {
                if let refused { refused.wrappedValue = words } else { feed.problemWithSend = words }
                asked = false
            } catch { asked = false }
        }
    }
}

extension ChatItem {
    /// A line the person ran with "!".
    var isLine: Bool { kind == "step" && self["by"]?.string == "you" && self["verb"]?.string == "run" }
    /// The step of a sub-agent of the agent's own.
    var helper: Bool { kind == "step" && self["in"]?.string == nil && self["verb"]?.string == "agent" }
    /// A step that goes on by itself: such a sub-agent, or a command in the background.
    var byItself: Bool { helper || kind == "step" && self["in"]?.string == nil && self["background"]?.bool == true }
}

extension ChatFeed {
    /// What goes on by itself, oldest first: sub-agents at work and commands
    /// in the background. What a sub-agent does is in its own step.
    var running: [ChatItem] { items.filter { $0.byItself && $0.state == "doing" } }

    /// Those that can be stopped.
    var stoppable: [ChatItem] { running.filter { $0["stop"]?.bool == true } }
    func stopAll() { for step in stoppable { ask(["do": "act", "id": step.id, "action": "stop"]) } }

    /// Those of a group of sub-agents that can be stopped now.
    static func stoppable(_ group: [ChatItem]) -> [ChatItem] {
        group.filter { $0.state == "doing" && $0["stop"]?.bool == true }
    }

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
        guard !far(step.id) else { return reach(step.id) { [weak self] in self?.show($0) } }
        opens(step, in: step.turn)
        sought = .init(id: step.id)
    }

    /// An item is in sight in the chat: it is open `itself`, and so is what it is in and what
    /// folds that. False where nothing in the chat shows it.
    @discardableResult func opens(_ item: ChatItem, in turn: String?, itself: Bool = true) -> Bool {
        // The steps of sub-agents it was done in, the innermost first: the last is one of the turn.
        var within = [String]()
        var outer = item["in"]?.string
        while let id = outer, !within.contains(id) {
            within.append(id)
            outer = items.first { $0.id == id }?["in"]?.string
        }
        opened.formUnion(within + (itself ? [item.id] : []))
        var isShown: Bool {
            Self.rows(items, state: state, opened: opened, shows: shows, hides: hides, over: over, left: left, rests: rests)
                .contains { $0.has(item.id) }
        }
        if isShown { return true }
        guard let turn else { return false }
        let own = within.last ?? item.id
        open(turn) { $0.id == own }
        return isShown
    }

    /// The agent tells what fills the conversation's room.
    var tellsKinds: Bool { state?.can.contains("context") == true }
    /// It tells how full the conversation is, with what fills it or without.
    var tellsContext: Bool { tellsKinds || state?.can.contains("room") == true }
    /// It has MCP servers to show, whether it tells how each stands or not.
    var tellsServers: Bool { state?.can.contains("mcp") == true || state?.can.contains("servers") == true }
}

/// What goes on by itself, one row each, and under a line from side to side the
/// sub-agents that ended beside those at work, where those are to be there.
struct ChatRunningRows: View {
    let steps: [ChatItem]
    var beside = true
    /// With the last rows that each command printed: more of one that runs alone.
    var printed = false
    let feed: ChatFeed

    var body: some View {
        let ended = beside ? feed.endedBeside : []
        let asks = feed.asksNow
        ForEach(steps) { step in
            ChatRunningRow(step: step, asks: asks.contains(step.id), tail: !printed ? 0 : steps.count > 1 ? 3 : 12, feed: feed)
                .alignmentGuide(.listRowSeparatorLeading) {
                    step.id == steps.last?.id && !ended.isEmpty ? 0 : $0[.listRowSeparatorLeading]
                }
        }
        ForEach(ended) { ChatRunningRow(step: $0, feed: feed) }
    }
}

/// Something that runs by itself: what and for how long, and its stop. Under a
/// sub-agent what it does now, or that it asks something; of one that ended how long
/// it took, and what came of it (0.48). A press leads to what a sub-agent said and did
/// where that can be read (0.52), else to its step in the chat.
struct ChatRunningRow: View {
    let step: ChatItem
    var asks = false
    /// Which it is of several with that name, and where one of a workflow's is read.
    var number: Int?
    var opens: ChatWithin?
    /// So many of the last rows that a command printed stand under it.
    var tail = 0
    let feed: ChatFeed
    /// Why it was not stopped.
    @State private var refused: String?
    @Environment(\.dynamicTypeSize) private var size
    @Environment(Fleet.self) private var fleet
    @PageStack private var stack

    private var works: Bool { step.state == "doing" }
    private var host: Computer? { fleet.computers.first { $0.id == feed.home } }

    /// From a page to the next over that; from the sheet over the chat.
    private func way(_ terminal: Terminal, _ host: Computer) -> ((WorkPage) -> Void)? {
        guard stack.beside || fleet.pageStands else { return nil }
        return { page in stack.open(WorkRoute(page, terminal, on: host)) }
    }

    var body: some View {
        HStack(spacing: 10) {
            sign.frame(width: 20)
            Button {
                if feed.sheet == .running { feed.sheet = nil }
                if let host, let terminal = host.terminals[feed.terminal],
                    let lead = opens.map({ ChatLead.page(.helper($0)) }) ?? ChatLead(step, on: host)
                {
                    lead.go(from: terminal, on: host, in: fleet, leads: way(terminal, host))
                } else if step["member"] == nil {
                    feed.show(step)
                    stack.close()
                }
            } label: {
                words.frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
            }
            .buttonStyle(.plain).accessibilityIdentifier("chat-running-open-" + step.id)
            if works, step["stop"]?.bool == true { ChatStopStep(item: step, feed: feed, refused: $refused) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-running-" + step.id)
    }

    /// The failed one stands out, and one that asks; how the others ended is quiet. A ring says
    /// that an agent works: a command has the prompt's sign.
    @ViewBuilder private var sign: some View {
        if step.state == "doing", !isHelper {
            Image(systemName: "apple.terminal").font(.subheadline).foregroundStyle(Ink.secondary)
                .dynamicTypeSize(...DynamicTypeSize.xxxLarge).accessibilityLabel(Text("Working"))
        } else {
            ChatHelperSign(state: step.state, asks: asks)
        }
    }

    /// Also one that another sub-agent began.
    private var isHelper: Bool { step["verb"]?.string == "agent" }

    private var words: some View {
        let large = size.isAccessibilitySize
        let command = !isHelper
        let about = step.about
        let what = (about ?? (command ? step["short"]?.string : nil) ?? step["what"]?.string ?? "") + (number.map { " \($0)" } ?? "")
        return VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(verbatim: what.isEmpty ? ChatWords.local(step["title"]?.string ?? "") : what)
                    .font(about == nil && !step.worded ? .subheadline.monospaced() : .body)
                    .foregroundStyle(["stopped", "done"].contains(step.state) ? Ink.secondary : .primary)
                    .lineLimit(large ? 3 : about == nil && command ? 1 : 2)
                    .multilineTextAlignment(.leading)
                if !large {
                    Spacer(minLength: 0)
                    time
                }
            }
            if large { time }
            if command {
                Text("Command").font(.subheadline).foregroundStyle(Ink.secondary)
                if tail > 0, let out = step["out"]?.string, ChatLiveTail.says(out) {
                    // As wide as the row, but for its sign.
                    ChatLiveTail(out: out, most: tail, beside: 30).padding(.top, 6)
                }
            } else {
                under
                let facts = step.helperFacts
                if !facts.isEmpty {
                    Text(verbatim: facts.joined(separator: " · ")).font(.footnote).foregroundStyle(Ink.tertiary)
                        .lineLimit(large ? 3 : 1)
                }
            }
            if let refused {
                Text(verbatim: ChatWords.sentences(refused)).font(.footnote).foregroundStyle(Ink.failedText)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    @ViewBuilder private var time: some View {
        Group {
            if works {
                ChatClock(since: feed.since(step), feed: feed)
            } else if let took = step["ms"]?.int.flatMap(ChatTime.duration) {
                Text(verbatim: took)
            }
        }
        .font(.subheadline).foregroundStyle(Ink.secondary).monospacedDigit().fixedSize()
    }

    /// The line under a sub-agent's name. What is not known of one at work is not said.
    @ViewBuilder private var under: some View {
        if asks {
            Text("Asks you").font(.subheadline).foregroundStyle(Ink.waitingText)
        } else if works {
            let does = step["does"]?["text"]?.string?.nilIfEmpty
            if let of = step["workflow"]?["of"]?.int, of > 0 {
                Text("\(step["workflow"]?["done"]?.int ?? 0) of \(of) sub-agents done").font(.subheadline).foregroundStyle(Ink.secondary)
            } else if does != nil || step.helperFacts.isEmpty {
                let line = AnyLayout.timed(size, .firstTextBaseline, spacing: 6)
                line {
                    if let does {
                        Text(verbatim: ChatVisible.text(ChatWords.shared.now(does, step: nil))).lineLimit(
                            size.isAccessibilitySize ? 3 : 1
                        )
                        .multilineTextAlignment(.leading)
                    } else {
                        Text("Sub-agent")
                    }
                    ChatClock(since: step["does"]?["since"]?.number, feed: feed)
                        .foregroundStyle(Ink.tertiary).monospacedDigit().fixedSize()
                }
                .font(.subheadline).foregroundStyle(Ink.secondary)
            }
        } else {
            Text(verbatim: Self.came(of: step)).font(.subheadline)
                .foregroundStyle(step.state == "failed" ? Ink.failedText : Ink.secondary)
                .lineLimit(size.isAccessibilitySize ? 4 : 3).multilineTextAlignment(.leading)
        }
    }

    /// One line of what came of one that ended, in its own words: why it failed, else how
    /// its report begins. Only what the program says of it is said in the phone's language.
    static func came(of step: ChatItem) -> String {
        if let came = step["came"]?.string, !came.isEmpty {
            return step.state != "failed" && came == step["why"]?.string
                ? ChatWords.sentences(came) : ChatVisible.text(came)
        }
        return String(localized: ChatHelperSign.words(step.state))
    }
}

/// A part of About, where a command opens it.
enum ChatAboutPart: Hashable {
    case top, pulls, context, running, tasks, todos, family, mcp

    init?(_ sheet: ChatSheet?) {
        switch sheet {
        case .panel(.status)?: self = .top
        case .panel(.context)?: self = .context
        case .panel(.todos)?: self = .todos
        case .panel(.mcp)?: self = .mcp
        default: return nil
        }
    }
}

extension ChatSheet {
    /// About and its parts are one page pushed over the chat, not sheets.
    var page: Bool {
        switch self {
        case .panel, .about: true
        case .running, .continueWith, .elsewhere, .model, .access, .shows, .usage, .note: false
        case .ran, .output, .pasted, .choice, .form, .carry: false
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
    /// What the conversation changed in each repository it works in.
    @State private var repositories = [ChatRepository]()

    private func shown(_ id: String) -> String? {
        ChatStart.option(feed.state, id).flatMap { $0["shown"]?.string ?? $0["value"]?.string }.map(ChatWords.local)
    }

    private var steps: [ChatTodoList.Step] { feed.items.last { $0.kind == "plan" }?.planned ?? [] }
    private var can: Set<String> { feed.state?.can ?? [] }

    var body: some View {
        ScrollViewReader { reader in
            List {
                Section { facts }.listSectionSeparator(.hidden, edges: .top).id(ChatAboutPart.top)
                let pulls = feed.state?.pulls ?? []
                if !pulls.isEmpty {
                    Section {
                        ForEach(pulls) { ChatPullRow(host: host, terminal: terminal, feed: feed, pull: $0) }
                    } header: {
                        SectionTitle("Pull Requests")
                    }
                    .id(ChatAboutPart.pulls)
                }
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
                let tasks = feed.state?.tasks ?? []
                if !tasks.isEmpty {
                    Section {
                        ChatTaskRows(host: host, feed: feed, tasks: tasks)
                    } header: {
                        SectionTitle("Scheduled Tasks")
                    }
                    .id(ChatAboutPart.tasks)
                }
                if repositories.count > 1 {
                    Section {
                        ChatRepositoryRows(host: host, terminal: terminal, all: repositories)
                    } header: {
                        SectionTitle("What It Changed")
                    }
                }
                if feed.state?.servers.isEmpty == false {
                    Section {
                        ChatServerRows(feed: feed, host: host, terminal: terminal)
                    } header: {
                        SectionTitle("Servers It Started")
                    }
                }
                if !steps.isEmpty {
                    let done = steps.count { $0.state == .done }
                    Section {
                        ForEach(Array(steps.enumerated()), id: \.offset) { _, step in
                            ChatTodoRow(step: step, works: ["working", "stopping"].contains(feed.phase))
                        }
                    } header: {
                        SectionTitle(Text("To-dos · \(done)/\(steps.count)"))
                    }
                    .id(ChatAboutPart.todos)
                    .accessibilityIdentifier("chat-panel-todos")
                }
                if let from = feed.family.from {
                    Section {
                        ChatFamilyRows(host: host, terminal: terminal, feed: feed, kin: [from], brings: false)
                    } header: {
                        SectionTitle("Came From")
                    }
                    .id(ChatAboutPart.family)
                }
                if !feed.family.came.isEmpty {
                    Section {
                        ChatFamilyRows(host: host, terminal: terminal, feed: feed, kin: feed.family.came, brings: true)
                    } header: {
                        SectionTitle("Began Here")
                    }
                }
                Section {
                    if can.contains("agents") {
                        NavigationLink(value: WorkRoute(.agents, terminal, on: host)) { Text("Sub-agents") }
                            .accessibilityIdentifier("chat-about-agents")
                    }
                    if feed.hello?.find == true {
                        NavigationLink("Your Messages") { ChatMessagesPage(feed: feed) }
                            .accessibilityIdentifier("chat-about-messages")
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
                    ChatHiddenRows()
                    ChatOpensSwitch()
                    ChatTicksSwitch()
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
        .barSubtitle(terminal.called)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            PageMenu {
                if can.contains("compact") {
                    Button("Compact Conversation", systemImage: "arrow.down.right.and.arrow.up.left") {
                        feed.ask(["do": "compact"])
                    }
                }
                if !feed.stoppable.isEmpty {
                    Button("Stop All", systemImage: "stop.fill", role: .destructive) { feed.stopAll() }
                        .accessibilityIdentifier("chat-stop-all")
                }
            }
        }
        .task(id: feed.helpersApart) { await feed.bringHelpers() }
        // Asked anew as each turn ends: the computer has Git count.
        .task(id: can.contains("repositories") ? feed.lastWholeTurn ?? "" : nil) {
            guard can.contains("repositories"), let told = try? await feed.session.repositories() else { return }
            repositories = told
        }
        .task(id: feed.state?.cameRevision) { await feed.family.read(feed, again: true) }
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
        if let id = host.layout.profiles[terminal.id], let reading = host.plans[id], !reading.windows.isEmpty {
            PlanMeters(reading: reading, agent: feed.program(on: host, in: terminal))
        }
        if let model = shown("model") {
            fact("Model", [model, shown("effort")?.nilIfEmpty].compactMap { $0 }.joined(separator: " · "))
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
            if let at = feed.state?.compacts {
                Text("Compacts by itself at \(ChatCount.tokens(at))").font(.footnote).foregroundStyle(Ink.secondary)
            }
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
