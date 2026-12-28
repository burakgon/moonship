import MoonshipBridge
import SwiftUI

extension ChatFeed {
    /// So many that nobody looks at any more stay as they were left.
    private static let mostInner = 6

    /// The conversation of what lies in a step of this one (0.51): the same for whoever comes back to it.
    func inner(_ place: ChatWithin) -> ChatFeed {
        if let outer { return outer.inner(place) }
        if let one = inner.first(where: { $0.place == place }) { return one.feed }
        let feed = ChatFeed(place, of: self)
        inner.append((place, feed))
        closeInner(but: Self.mostInner)
        return feed
    }

    /// Those that nobody looks at are forgotten, but for the last few.
    func closeInner(but most: Int = 0) {
        for one in inner.filter({ $0.feed.lookers == 0 }).dropLast(most) {
            session.leaves(one.place)
            inner.removeAll { $0.feed === one.feed }
        }
    }

    /// A page shows this one of another's, or does no more: what comes to it is told as long as one does.
    func looks(_ on: Bool) {
        guard let within, let outer else { return }
        lookers = max(0, lookers + (on ? 1 : -1))
        if on { session.returns() } else if lookers == 0 { outer.session.leaves(within) }
    }

    /// Every sub-agent the conversation had, as far as is known: all of them once its program was asked.
    var everyHelper: [ChatItem] {
        let held = items.filter { $0.kind == "step" && $0["verb"]?.string == "agent" }
        guard let agents else { return held }
        let known = Set(agents.map(\.id))
        return agents + held.filter { !known.contains($0.id) }
    }

    /// An older program knows no such list: those that are here are listed then.
    func bringAgents() async { try? await session.bringAgents() }
}

/// Where a press on a sub-agent leads: to what it said and did, to the list a workflow stands in with those that it
/// runs, or to the Terminal it works in.
enum ChatLead: Equatable {
    case page(WorkPage)
    case terminal(TerminalID)

    @MainActor init?(_ step: ChatItem, on host: Computer) {
        guard step.kind == "step", step["verb"]?.string == "agent" else { return nil }
        // Its tab may have been closed since.
        if let terminal = step["terminal"]?.int.flatMap({ TerminalID(exactly: $0) }), host.terminals[terminal] != nil {
            self = .terminal(terminal)
        } else if step["workflow"] != nil {
            self = .page(.agents)
        } else if step["agent"]?["opens"]?.bool == true {
            self = .page(.helper(.init(step.id)))
        } else {
            return nil
        }
    }

    /// `leads`: the way that the page has on which the press was, where that is not the chat itself.
    @MainActor func go(from terminal: Terminal, on host: Computer, in fleet: Fleet, leads: ((WorkPage) -> Void)? = nil) {
        switch self {
        case .page(let page): if let leads { leads(page) } else { fleet.open(page, of: terminal.id, on: host) }
        case .terminal(let id): fleet.select(host, id)
        }
    }
}

extension ChatItem {
    /// What kind of sub-agent a step is of, by that one's own name: "Explore".
    var helperKind: String? {
        guard let kind = self["agent"]?["type"]?.string, kind != "workflow" else { return nil }
        return ReviewSource.visible(kind).nilIfEmpty
    }

    /// What is known of it: its kind and its model, how many tokens it holds and how many tools it used.
    var helperFacts: [String] {
        let agent = self["agent"]
        let model = agent?["model"]?.string.map(ChatWords.local)
        return [
            helperKind,
            [model, agent?["effort"]?.string.map(ChatWords.local)].compactMap { $0?.nilIfEmpty }.joined(separator: " ").nilIfEmpty,
            agent?["tokens"]?.number.flatMap { $0 > 0 ? String(localized: "\(ChatCount.tokens($0)) tokens") : nil },
            agent?["uses"]?.int.flatMap { $0 == 1 ? String(localized: "1 tool used") : $0 > 1 ? String(localized: "\($0) tools used") : nil },
        ].compactMap(\.self)
    }

    /// The name of a sub-agent: what it was given to do, else its kind.
    var helperName: String {
        ReviewSource.visible(ChatAgents.name(self)).nilIfEmpty ?? helperKind ?? String(localized: "Sub-agent")
    }
}

/// How a sub-agent stands: at work, asking, through, or not begun.
struct ChatHelperSign: View {
    let state: String?
    var asks = false
    var size: CGFloat = 18

    var body: some View {
        switch state {
        case "doing": StatusGlyph(state: asks ? .question : .working, size: size)
        case "failed": StatusGlyph(state: .failed, size: size)
        case "stopped": sign("stop.circle", Text("Stopped"))
        case "waits": sign("clock", Text("Not begun yet"))
        case "kept": sign("arrow.uturn.backward.circle", Text("From an earlier run"))
        default: sign("checkmark.circle", Text("Done"))
        }
    }

    private func sign(_ name: String, _ words: Text) -> some View {
        Image(systemName: name).resizable().scaledToFit().frame(width: size, height: size)
            .foregroundStyle(Ink.secondary).accessibilityLabel(words)
    }

    static func words(_ state: String?, asks: Bool = false) -> LocalizedStringResource {
        switch state {
        case "doing": asks ? "Asks you" : "Working"
        case "failed": "Failed"
        case "stopped": "Stopped"
        case "waits": "Not begun yet"
        case "kept": "From an earlier run"
        default: "Done"
        }
    }
}

/// What a sub-agent was given, said and did (0.51), read as a conversation of its own: over its chat, or beside it
/// where a wide screen has a column. Nobody writes to it: where a chat has its field stands how it is, with its stop,
/// and what it is.
struct ChatHelperPage: View {
    let host: Computer
    let terminal: Terminal
    /// The conversation it is of.
    let chat: ChatFeed
    let place: ChatWithin
    private let feed: ChatFeed
    @State private var list = ChatListControl()
    /// What the system keeps free below it.
    @State private var below: CGFloat = 0
    /// Why it was not stopped.
    @State private var refused: String?
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @PageStack private var stack
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    init(host: Computer, terminal: Terminal, chat: ChatFeed, place: ChatWithin) {
        (self.host, self.terminal, self.chat, self.place) = (host, terminal, chat, place)
        feed = chat.inner(place)
    }

    private var route: WorkRoute { WorkRoute(.helper(place), terminal, on: host) }
    private var name: String { feed.work?.helperName ?? String(localized: "Sub-agent") }
    private var asks: Bool { feed.phase == "asking" }

    var body: some View {
        VStack(spacing: 0) {
            ChatList(host: host, terminal: terminal, feed: feed, control: list) {}
                .overlay(alignment: .top) { ChatEdge(edge: .top) }
                .overlay(alignment: .bottom) { ChatEdge(edge: .bottom) }
                .overlay(alignment: .bottom) {
                    if !list.atEnd {
                        ChatToEnd(new: list.unseen) { list.toEnd?(true) }.padding(.bottom, 10)
                    }
                }
                .overlay { nothing }
            foot.frame(maxWidth: measure)
                .padding(.horizontal, Measure.edge).padding(.top, 6)
                .padding(.bottom, Measure.foot(below: below, column: fleet.sideBar))
        }
        .frame(minHeight: 0, maxHeight: .infinity)
        .onGeometryChange(for: CGFloat.self) {
            $0.safeAreaInsets.bottom
        } action: {
            below = $0
        }
        .background(Color(rgb: theme.background))
        .modifier(ChatLinks(host: host, terminal: terminal, feed: feed))
        .fullScreenCover(item: Binding(get: { feed.looking }, set: { feed.looking = $0 })) { ChatLook(feed: feed, picture: $0) }
        .modifier(ChatDraws(look: feed.drawings))
        // It stands on the ground that its chat does.
        .environment(\.onSystemGround, false)
        .navigationTitle(Text(verbatim: name)).navigationBarTitleDisplayMode(.inline)
        .toolbarTitleMenu { others }
        .toolbarBackground(.hidden, for: .navigationBar)
        .onAppear {
            feed.leads = { stack.open(WorkRoute($0, terminal, on: host)) }
            feed.looks(true)
        }
        .onDisappear { feed.looks(false) }
        .task { if chat.agents == nil { await chat.bringAgents() } }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-helper")
    }

    private var isEmpty: Bool { !feed.items.contains { $0.kind != "turn" } }

    /// Where nothing of it is here: that it comes, or why not.
    @ViewBuilder private var nothing: some View {
        if let problem = feed.problem, isEmpty {
            ContentUnavailableView {
                Label(ChatWords.sentences(problem), systemImage: "bubble.left.and.exclamationmark.bubble.right")
            } actions: {
                Button("Try Again") { feed.session.begins() }.buttonStyle(.bordered).buttonBorderShape(.capsule)
            }
            .accessibilityIdentifier("chat-helper-problem")
        } else if isEmpty, !feed.ready {
            ProgressView()
        }
    }

    // MARK: The other sub-agents

    /// The way back to the chat, and to each of the others: those at work first.
    @ViewBuilder private var others: some View {
        Button("Main Agent", systemImage: "bubble.left.and.text.bubble.right") {
            if stack.beside { stack.back(from: route) } else { stack.close() }
        }
        let rows = Self.others(chat.everyHelper, of: place)
        if !rows.isEmpty {
            Section {
                ForEach(rows) { row in
                    if case .agent(let step) = row.what, let opens = row.opens {
                        Button {
                            if opens != place { stack.replace(route, with: WorkRoute(.helper(opens), terminal, on: host)) }
                        } label: {
                            Label {
                                Text(verbatim: step.helperName + (row.number.map { " \($0)" } ?? ""))
                            } icon: {
                                if opens == place { Image(systemName: "checkmark") }
                            }
                            Text(ChatHelperSign.words(step.state))
                        }
                    }
                }
            }
        }
    }

    /// Those that can be read, at most as many as a menu is for; of a workflow's its own.
    static func others(_ all: [ChatItem], of place: ChatWithin) -> [ChatAgentRow] {
        let roots = ChatAgents.roots(all)
        let flows = place.member == nil ? [] : all.filter { $0.id == place.step }
        let rows =
            flows.isEmpty
            ? ChatAgents.rows(roots.working + roots.ended, among: all) : ChatAgents.members(flows[0])
        return Array(rows.filter { $0.opens != nil }.prefix(30))
    }

    // MARK: The foot

    private var foot: some View {
        VStack(spacing: Measure.gap) {
            if !host.online { ComputerLine(host: host, id: "chat-helper-connect") }
            VStack(alignment: .leading, spacing: 3) {
                stand
                let facts = [String(localized: "Read only")] + (feed.work?.helperFacts ?? [])
                Text(verbatim: facts.joined(separator: " · ")).font(.footnote).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("chat-helper-facts")
                if let refused {
                    Text(verbatim: ChatWords.sentences(refused)).font(.footnote).foregroundStyle(Ink.failedText)
                        .fixedSize(horizontal: false, vertical: true)
                }
                if let problem = feed.problem, !isEmpty {
                    HStack(alignment: .firstTextBaseline, spacing: Measure.gap) {
                        Text(verbatim: ChatWords.sentences(problem)).foregroundStyle(Ink.secondary)
                            .fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: .infinity, alignment: .leading)
                            .accessibilityIdentifier("chat-helper-problem")
                        Button("Try Again") { feed.session.begins() }.buttonStyle(PlainAnswer()).fontWeight(.medium)
                    }
                    .font(.footnote)
                }
            }
            .padding(.horizontal, Measure.inset).padding(.vertical, 9)
            .frame(maxWidth: .infinity, minHeight: Measure.line, alignment: .leading)
            .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
        }
    }

    /// How it is and for how long, with what can be done about that.
    private var stand: some View {
        HStack(spacing: Measure.gap) {
            if let work = feed.work {
                ChatHelperSign(state: work.state, asks: asks).accessibilityHidden(true)
                Text(ChatHelperSign.words(work.state, asks: asks)).font(.subheadline.weight(.medium))
                    .foregroundStyle(asks ? Ink.waitingText : work.state == "failed" ? Ink.failedText : .primary)
                Group {
                    if work.state == "doing" {
                        if let since = work["began"]?.number { ChatClock(since: since, feed: feed) }
                    } else if let took = work["ms"]?.int.flatMap(ChatTime.duration) {
                        Text(verbatim: took)
                    }
                }
                .font(.subheadline).foregroundStyle(Ink.secondary).monospacedDigit().fixedSize()
                Spacer(minLength: 4)
                if asks, !stack.beside {
                    // It is asked over the field of the chat.
                    Button("Show") { stack.close() }.buttonStyle(PlainAnswer()).font(.subheadline.weight(.medium))
                        .accessibilityIdentifier("chat-helper-asks")
                } else if work.state == "doing", place.member == nil, work["stop"]?.bool == true {
                    ChatStopStep(item: work, feed: chat, refused: $refused)
                }
            } else {
                Text("Sub-agent").font(.subheadline.weight(.medium))
                Spacer(minLength: 4)
            }
        }
        .accessibilityElement(children: .contain).accessibilityIdentifier("chat-helper-stand")
    }
}
