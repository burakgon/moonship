import MoonshipBridge
import SwiftUI

/// What two agents said to each other in a tab (`moonship ask`), as their
/// computer keeps it. It is kept with the tab, so that one comes back to it
/// as it was.
@MainActor @Observable final class AskedTalk {
    /// A question, and what came back to it.
    struct Exchange: Identifiable, Equatable {
        let turn: Turn
        /// The answer, read for its Markdown before it shows.
        let answer: [MarkdownBlock]
        var id: String { turn.id }
    }
    private(set) var exchanges = [Exchange]()
    /// The computer said at least once what there is.
    private(set) var known = false
    private(set) var problem: String?
    /// The diagram that is looked at large.
    @ObservationIgnored let drawings = ChatDrawingLook()
    @ObservationIgnored private var attempt = 0

    /// The message a tab's conversation is read by. The computer names the
    /// newest of each in its overview, newest first, and gives the whole by it.
    static func newest(of terminal: TerminalID, in overview: [Turn]) -> Turn? {
        overview.first { $0.terminal == terminal }
    }

    func read(_ host: Computer, _ terminal: Terminal) async {
        guard host.canInteract else { return }
        attempt += 1
        let mine = attempt
        func current() -> Bool { !Task.isCancelled && mine == attempt }
        do {
            guard case .turns(let overview) = try await host.request(.agentOverview) else {
                throw BridgeFailure.malformed
            }
            var turns = [Turn]()
            if let newest = Self.newest(of: terminal.id, in: overview) {
                guard case .turns(let all) = try await host.request(.history(newest.id)) else {
                    throw BridgeFailure.malformed
                }
                turns = all.filter { $0.terminal == terminal.id }
            }
            let before = Dictionary(
                exchanges.map { ($0.turn.answer, $0.answer) }, uniquingKeysWith: { first, _ in first })
            let now = await Self.exchanges(turns, before)
            guard current() else { return }
            exchanges = now
            known = true
            problem = nil
        } catch {
            if current() { problem = error.localizedDescription }
        }
    }

    /// Long answers are read away from the screen; one read before is not again.
    @concurrent private static func exchanges(
        _ turns: [Turn], _ before: [String: [MarkdownBlock]]
    ) async -> [Exchange] {
        turns.map { Exchange(turn: $0, answer: before[$0.answer] ?? ChatMarkdown.blocks(ChatVisual.without($0.answer))) }
    }

    /// What the person wrote went: it is in sight at once, before all is read anew.
    func sent(_ turn: Turn) {
        guard !exchanges.contains(where: { $0.id == turn.id }) else { return }
        exchanges.append(Exchange(turn: turn, answer: ChatMarkdown.blocks(ChatVisual.without(turn.answer))))
    }
}

/// A tab where one agent asks another (`moonship ask`). It reads as a chat
/// does, each question with who asked it, and takes an answer or a message
/// of the person's own. Nothing is sent twice by itself.
struct ConversationTab: View {
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.scenePhase) private var phase
    @Environment(\.theme) private var theme
    /// Why what was written did not go; until something else is written.
    @State private var refused: String?
    @State private var below: CGFloat = 0
    @State private var retry = 0
    @FocusState private var composing: Bool
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    private var talk: AskedTalk { terminal.talk }
    private var notice: SessionNotice? { fleet.said(in: terminal) }
    private var draft: AgentDraft { terminal.agent }
    private var turns: [Turn] { talk.exchanges.map(\.turn) }
    private var waiting: Turn? { turns.last { $0.state == .needsInput } }
    private var following: String? { waiting == nil ? turns.last?.id : nil }
    /// The agent that asks. Its computer takes a message for it only while it is there.
    private var parent: TerminalID? { turns.last?.parent }
    private var parted: Bool { parent.map { host.facts[$0] == nil || host.facts[$0]?.exitStatus != nil } ?? false }
    private var ready: Bool {
        guard let parent, host.canInteract, !parted else { return false }
        return turns.allSatisfy { $0.parent == parent }
    }
    /// The words were begun before what the agent asked or said last. They
    /// go to it only once the person says so.
    private var moved: Bool { ready && draft.hasMoved(from: waiting?.id, following: following) }
    private var canSend: Bool {
        ready && host.terminals[terminal.id] === terminal && draft.body.utf8.count <= 16384 && !moved
    }

    private func bind() {
        if ready || draft.body.isEmpty { draft.bindQuestion(waiting?.id, following: following) }
    }

    /// What it is read anew for.
    private struct Reading: Equatable {
        let status: String?
        let marks: UInt64?
        let revision: UInt64
        let connection: UUID
        let here: Bool
        let retry: Int
    }

    private var reading: Reading {
        let facts = host.facts[terminal.id]
        return Reading(
            status: facts?.attentionStatus, marks: facts?.marks, revision: host.layout.inboxRevision,
            connection: host.connectionID, here: phase == .active && host.canInteract, retry: retry)
    }

    var body: some View {
        VStack(spacing: 0) {
            words
            foot.fixedSize(horizontal: false, vertical: true)
        }
        .onGeometryChange(for: CGFloat.self) {
            $0.safeAreaInsets.bottom
        } action: {
            below = $0
        }
        .background(Color(rgb: theme.background))
        // An agent's words lead to a page or a letter, and to nothing else of
        // this phone.
        .environment(
            \.openURL,
            OpenURLAction { url in fleet.press(url, on: host, in: terminal) ? .handled : .discarded }
        )
        .task(id: reading) {
            draft.target = terminal.id
            guard phase == .active else { return }
            await talk.read(host, terminal)
        }
        .onChange(of: draft.body) {
            bind()
            refused = nil
        }
        .onChange(of: ready) { bind() }
        .modifier(ChatDraws(look: talk.drawings))
        .recoversDraft(.agent, of: terminal)
        .modifier(HoldsKeyboard(terminal: terminal, composing: $composing, inFront: inFront, page: page))
        .animation(.snappy(duration: 0.25), value: notice)
    }

    /// A page stands over the session.
    private var page: Bool { !fleet.openPages.isEmpty }

    /// This tab is what the window shows of its sessions.
    private var inFront: Bool {
        fleet.currentTerminal === terminal && terminal.showingChat && fleet.showsDetail && !page
    }

    @ViewBuilder private var words: some View {
        if !talk.exchanges.isEmpty {
            said
        } else if talk.known {
            ContentUnavailableView {
                Label("Nothing said yet", systemImage: "bubble.left")
            } actions: {
                Button("Show Terminal") { terminal.showChat(false) }.quietWay()
            }
        } else {
            ProgressView().opacity(host.online && talk.problem == nil ? 1 : 0)
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
    }

    private var said: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 0) {
                ForEach(talk.exchanges) { exchange in
                    ChatListColumn {
                        AskedExchange(host: host, exchange: exchange, newest: exchange.id == turns.last?.id)
                    }
                }
            }
            .padding(.vertical, Measure.gap)
        }
        .scrollDismissesKeyboard(.interactively)
        // It opens at its end and stays there as it grows; a short one
        // begins at the top, as a chat does.
        .defaultScrollAnchor(.bottom, for: .initialOffset)
        .defaultScrollAnchor(.bottom, for: .sizeChanges)
        .defaultScrollAnchor(.top, for: .alignment)
        .refreshable { await talk.read(host, terminal) }
        .overlay(alignment: .top) { ChatEdge(edge: .top) }
        .overlay(alignment: .bottom) { ChatEdge(edge: .bottom) }
        .accessibilityIdentifier("conversation")
    }

    /// The field, and over it one line at most: the connection, what the
    /// words were begun before, or why they did not go.
    private var foot: some View {
        VStack(spacing: Measure.gap) {
            if let notice {
                NoticeLine(Text(verbatim: notice.text), undo: nil)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
            line
            field.modifier(FormBeside(host: host, terminal: terminal, field: $composing))
        }
        .frame(maxWidth: measure)
        .padding(.horizontal, Measure.edge).padding(.top, 6)
        .padding(.bottom, Measure.foot(below: below, column: fleet.sideBar))
        .frame(maxWidth: .infinity)
    }

    @ViewBuilder private var line: some View {
        if !host.online {
            HostLine(host: host, alone: false)
        } else if moved {
            NetLine(
                .needsYou, text: waiting == nil ? Text("Answered while you wrote") : Text("Asked while you wrote"),
                textID: "conversation-moved", actionTitle: Text("Use My Words"), actionID: "conversation-use"
            ) {
                draft.moveHere(waiting?.id, following: following)
            }
        } else if let refused {
            NetLine(.failed, text: Text(verbatim: refused), textID: "conversation-refused")
        } else if let problem = talk.problem {
            NetLine(
                .failed, text: Text(verbatim: problem), textID: "conversation-problem", actionTitle: Text("Try Again"),
                actionID: "conversation-retry"
            ) { retry += 1 }
        } else if parted {
            // The Terminal has a line of its own to write in.
            NetLine(
                .needsYou, text: Text("The agent that asked is closed"), textID: "conversation-parted",
                actionTitle: Text("Show Terminal"), actionID: "conversation-terminal"
            ) { terminal.showChat(false) }
        }
    }

    private var field: some View {
        SendField(
            prompt: waiting != nil ? Text("Answer") : Text("Reply"),
            text: Binding(get: { draft.text }, set: { draft.text = $0 }), selection: .constant(nil),
            focused: $composing, symbol: "arrow.up", name: Text("Send"), ready: canSend, busy: draft.sending,
            lines: 1...6, fieldID: "conversation-reply", confirmID: "conversation-send", confirm: send)
    }

    private func send() {
        guard canSend, !draft.sending, let parent else { return }
        let answering = waiting
        let (words, body) = (draft.text, draft.body)
        let request = draft.request(
            for: .init(
                parent: parent, program: "@\(terminal.id)", model: "", body: body, edits: answering?.task ?? false,
                reply: answering?.id, separate: nil, following: following),
            human: true)
        draft.sending = true
        refused = nil
        Task {
            defer { draft.sending = false }
            do {
                guard case .turns(let turns) = try await host.request(request), let turn = turns.first,
                    turn.terminal == terminal.id, turn.question.utf8.elementsEqual(body.utf8)
                else { throw BridgeFailure.malformed }
                talk.sent(turn)
                // What was written on meanwhile is the next message.
                let rest = PullBook.left(in: draft.text, after: words)
                draft.sent()
                draft.text = rest
            } catch BridgeFailure.remote("the conversation has changed") {
                refused = String(localized: "The conversation changed. Review the latest message before sending.")
            } catch {
                refused = error.localizedDescription
            }
            retry += 1
        }
    }
}

/// A question and what came back to it, as a chat shows the two.
private struct AskedExchange: View {
    let host: Computer
    let exchange: AskedTalk.Exchange
    let newest: Bool

    private var turn: Turn { exchange.turn }
    private var agent: String { AgentName.title(turn.agent) }
    /// The agent that asked; nil for what the person wrote.
    private var asker: String? {
        turn.isUser ? nil : host.facts[turn.parent].flatMap(AgentName.maker)?.title
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            question.padding(.top, 18).padding(.bottom, 12)
            state.padding(.bottom, exchange.answer.isEmpty ? 0 : 6)
            if !exchange.answer.isEmpty {
                ChatMarkdownView(blocks: exchange.answer, said: agent).textSelection(.enabled)
                if !turn.pending && turn.state != .needsInput {
                    ChatCopyButton(
                        words: ChatVisual.without(turn.answer), worded: newest,
                        ink: newest ? Ink.secondary : Ink.tertiary
                    )
                    .padding(.leading, newest ? -8 : -14)
                    .accessibilityIdentifier("conversation-copy")
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private var question: some View {
        VStack(alignment: .trailing, spacing: 4) {
            Text(verbatim: turn.question).chatFont(size: ChatType.text).lineSpacing(ChatType.leading)
                .textSelection(.enabled)
                .accessibilityLabel(
                    turn.isUser
                        ? Text("You said, \(turn.question)") : Text("\(asker ?? agent) said, \(turn.question)")
                )
                .padding(.horizontal, 14).padding(.vertical, 10)
                .background(Plane.field, in: .rect(cornerRadius: 18))
            if let asker {
                Text(verbatim: asker).font(.caption).foregroundStyle(Ink.tertiary).accessibilityHidden(true)
            }
        }
        .padding(.leading, 40)
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    /// Who answers, and what holds the answer up where there is something to say.
    private var state: some View {
        HStack(spacing: 6) {
            TabSign(sign: sign, agent: turn.agent)
            Text(verbatim: agent).fontWeight(.medium).foregroundStyle(Ink.secondary)
            if turn.state != .answered && turn.state != .clarified {
                Text(turn.label).foregroundStyle(ink)
            }
        }
        .chatFont(size: ChatType.small)
        .accessibilityElement(children: .combine)
    }

    private var sign: StatusGlyph.State {
        switch turn.state {
        case .running, .queued, .stopping: .working
        case .needsInput: .question
        case .failed: .failed
        case .answered, .cancelled, .paused, .clarified: .idle
        }
    }

    private var ink: Color {
        switch turn.state {
        case .needsInput: Ink.waitingText
        case .failed: Ink.failedText
        default: Ink.secondary
        }
    }
}

/// A field that is in front keeps its keyboard as long as it is: lent to a
/// sheet meanwhile, or while a Duo folds and another view of it is made.
struct HoldsKeyboard: ViewModifier {
    let terminal: Terminal
    var composing: FocusState<Bool>.Binding
    /// The field is of what the window shows of its sessions.
    let inFront: Bool
    /// A page stands over it.
    let page: Bool
    @Environment(Fleet.self) private var fleet
    /// This view of the field, among those a fold makes of it.
    @State private var own = UUID()

    func body(content: Content) -> some View {
        content
            .onAppear { if terminal.chatKeyboard != nil && inFront && !fleet.covered { composing.wrappedValue = true } }
            .onChange(of: composing.wrappedValue) {
                terminal.host?.writes(in: terminal.id, $1)
                if $1 { terminal.chatKeyboard = own } else if !fleet.covered { left() }
            }
            .onDisappear {
                terminal.host?.writes(in: terminal.id, false)
                if !inFront { terminal.chatKeyboard = nil }
            }
            .onChange(of: fleet.covered) { _, covered in
                guard !covered, terminal.chatKeyboard != nil else { return }
                if inFront { composing.wrappedValue = true } else { terminal.chatKeyboard = nil }
            }
            // A page puts it down, as it does a Terminal's. The system would
            // bring it up again as the page is left, and over the field.
            .onChange(of: page) {
                guard $1 else { return }
                composing.wrappedValue = false
                terminal.chatKeyboard = nil
            }
    }

    /// A person put the keyboard away, or the field lost it as its window was
    /// made anew: then another view of it has it a moment later.
    private func left() {
        Task {
            try? await Task.sleep(for: .milliseconds(600))
            if !composing.wrappedValue && terminal.chatKeyboard == own { terminal.chatKeyboard = nil }
        }
    }
}
