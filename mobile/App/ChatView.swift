import MoonshipBridge
import SwiftUI

/// A Terminal whose program is a chat, drawn by the app: the conversation on
/// the terminal's own ground, and at its foot the field with one plane over
/// it. No key bar.
struct ChatView: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// Whether it has the screen's foot to itself; not as one of several panes.
    var alone = true
    /// What the system keeps free below it: its own room, or the keyboard.
    @State private var below: CGFloat = 0
    /// How tall the chat is.
    @State private var height: CGFloat = .infinity
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    /// How much of that its conversation has.
    @State private var shown: CGFloat = 0
    /// The feed's list: where it is, and the way to its end.
    @State private var list = ChatListControl()
    @FocusState private var composing: Bool
    /// This view of the chat, among those a fold makes of it.
    @State private var own = UUID()
    /// How far a card that is taller than its room was read.
    @State private var over = ScrollPosition(edge: .top)
    /// What became of a link sent to the computer, or who started it, over
    /// the field a moment.
    private var notice: SessionNotice? { fleet.said(in: terminal) }
    /// Someone is writing: a card that comes now waits before it takes a press.
    private var typing: Bool { composing || !feed.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    private var asked: ChatItem? { feed.asked }

    private var working: Bool { ["working", "starting", "stopping", "compacting"].contains(feed.phase) }

    /// What claims the plane over the field, the highest first: the
    /// connection, then a card (a question no longer told stays in sight a
    /// moment, 0.31), then the list of what the agent does and what works by
    /// itself. What it does now is the conversation's last line.
    private var layer: ChatPlaneLayer? {
        if !host.online || feed.keeping.isLate && feed.problem == nil && !feed.items.isEmpty { return .net }
        if asked != nil || feed.lingering != nil || !composing && feed.helperInFront != nil { return .card }
        if ChatBlocked.block(host: host, terminal: terminal, feed: feed) != nil { return .card }
        return ChatOverField.shows(feed) ? .work : nil
    }

    /// The page its agent works with in the browser, or the device, as long as it may stand over the chat: a card,
    /// Find and the keyboard leave it no room.
    private var little: LittleSight? {
        guard host.online, !feed.over, feed.ready, feed.finding == nil, layer != .card, layer != .net,
            let sight = feed.little, sight.turn != feed.littleGone,
            shown > Little.least + Little.room(sight.size(in: feed) ?? Little.page)
        else { return nil }
        return sight
    }

    /// It stands in this corner, where the chat has room for it: in a lower one the conversation ends over it.
    private var corner: LittleCorner { Preferences.shared.littleCorner }

    var body: some View {
        let little = little
        let full = feed.writesFull && feed.finding == nil
        ChatOverFoot(full: full) {
            // As tall as what it says; the conversation has the rest.
            if let clone = feed.state?.clone, !feed.over {
                ChatCloning(host: host, terminal: terminal, feed: feed, clone: clone)
                    .fixedSize(horizontal: false, vertical: true)
            }
            ChatList(host: host, terminal: terminal, feed: feed, control: list) { composing = false }
                // What scrolls fades at the tabs and at the foot, never cut through its letters.
                .overlay(alignment: .top) { ChatEdge(edge: .top) }
                .overlay(alignment: .bottom) { ChatEdge(edge: .bottom) }
                .overlay(alignment: .bottom) { ChatListFoot(list: list, files: feed.fetched) }
                .overlay {
                    if let problem = feed.problem {
                        ContentUnavailableView(problem, systemImage: "bubble.left.and.exclamationmark.bubble.right")
                    } else if feed.isUntouched {
                        if feed.ready {
                            ChatBeginning(host: host, terminal: terminal, feed: feed)
                        } else if feed.items.isEmpty {
                            ProgressView()
                        }
                    }
                }
                .padding(.bottom, corner.isLow ? little?.size(in: feed).map(Little.room) ?? 0 : 0)
                .overlay {
                    if let little {
                        LittleOver(
                            sight: little, host: host, terminal: terminal.id, feed: feed,
                            inFront: inFront && !fleet.covered, free: list.free, corner: corner
                        ) { Preferences.shared.littleCorner = $0 }
                    }
                }
                // Its own room, with that of the page.
                .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { shown = $0 }
            // The foot is as tall as what it holds, a card's words wrapped
            // and none cut; the conversation has the rest. For a long text it
            // has all of it, and lies over the conversation.
            foot.fixedSize(horizontal: false, vertical: !full)
                .background { if full { Color(rgb: theme.background) } }
        }
        .environment(\.chatHeight, height)
        .environment(\.hasKeys, host.hasKeys(terminal.id))
        .frame(minHeight: 0, maxHeight: .infinity)
        .onGeometryChange(for: CGSize.self) {
            CGSize(width: $0.safeAreaInsets.bottom, height: $0.size.height)
        } action: {
            below = $0.width
            height = $0.height
        }
        .background(Color(rgb: theme.background))
        .background {
            ChatSpoken(feed: feed, inFront: inFront && !fleet.covered)
            ChatTicks(feed: feed, inFront: inFront && !fleet.covered)
        }
        .modifier(ChatLinks(host: host, terminal: terminal, feed: feed))
        .modifier(ChatSheets(host: host, terminal: terminal, feed: feed))
        .modifier(ChatRewindQuestion(feed: feed, host: host))
        .modifier(ChatSendHereQuestion(host: host, terminal: terminal, feed: feed))
        .modifier(ChatSetUpQuestion(feed: feed))
        .modifier(ChatHandOverQuestion(host: host, feed: feed))
        // One pressed in a sheet is shown over that.
        .fullScreenCover(item: Binding(get: { feed.sheet == nil ? feed.looking : nil }, set: { feed.looking = $0 })) {
            ChatLook(feed: feed, picture: $0)
        }
        .modifier(ChatDraws(look: feed.drawings))
        .onAppear {
            fleet.brings(to: feed)
            terminal.goOnWithChat()
            IconMenu.opened(terminal.id, on: host)
        }
        .onChange(of: page || !fleet.showsDetail, initial: true) { feed.hide(.page, $1) }
        .onChange(of: host.bridge.map(ObjectIdentifier.init)) { feed.attach(host.bridge) }
        .onChange(of: terminal.conversation) { terminal.goOnWithChat() }
        // A followed conversation that ended gives the Terminal back.
        // What was not sent stays to be read, until Show Terminal.
        .onChange(of: terminal.chatID == nil && feed.over && feed.unsent.isEmpty, initial: true) {
            if $1 { host.endTalk(terminal.id) }
        }
        // The keyboard is the chat's as long as the chat is in front, lent to
        // a sheet or a cover meanwhile or not. This view of it may go before
        // that: a Duo that folds or opens builds another, which writes on.
        .onAppear { if terminal.chatKeyboard != nil && inFront && !fleet.covered { composing = true } }
        .onChange(of: composing) {
            host.writes(in: terminal.id, $1)
            if $1 { terminal.chatKeyboard = own } else if !fleet.covered { keyboardLeft() }
        }
        .onDisappear {
            host.writes(in: terminal.id, false)
            if !inFront {
                terminal.chatKeyboard = nil
                feed.plays.leaves()
            }
        }
        .onChange(of: fleet.covered) { _, covered in
            guard !covered, terminal.chatKeyboard != nil else { return }
            if inFront { composing = true } else { terminal.chatKeyboard = nil }
        }
        // A page puts it down, as it does a Terminal's. The system would
        // bring it up again as the page is left, and over the field.
        .onChange(of: page) {
            guard $1 else { return }
            composing = false
            terminal.chatKeyboard = nil
        }
        // What was sent is with the agent, and its answer has the screen. With a keyboard of
        // keys the field stays where they go.
        .onChange(of: feed.went) {
            guard composing, below > 120 else { return }
            composing = false
            terminal.chatKeyboard = nil
        }
        // But for words it put into the field: it asks once it is away.
        .onChange(of: feed.goesOn) {
            guard $1 else { return }
            feed.goesOn = false
            guard inFront && !fleet.covered else { return }
            if feed.finding == nil { return composing = true }
            // The field comes back in the place of Find's bar first.
            feed.endFind()
            Task { composing = true }
        }
        // A card that comes while nothing is written opens whole: the
        // keyboard goes down. Words being written keep it up, the card folded.
        .onChange(of: feed.state?.asks.first) {
            if feed.state?.asks.first != nil && feed.draft.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
                composing = false
                terminal.chatKeyboard = nil
            }
        }
    }

    /// A person put the keyboard away, or the field lost it as its window was
    /// made anew: then another view of the chat has it a moment later.
    private func keyboardLeft() {
        Task {
            try? await Task.sleep(for: .milliseconds(600))
            if !composing && terminal.chatKeyboard == own { terminal.chatKeyboard = nil }
        }
    }

    /// A page stands over the session: one of its own, or the chat's About.
    private var page: Bool { !fleet.openPages.isEmpty || feed.sheet?.page == true }

    /// This chat is what the window shows of its sessions.
    private var inFront: Bool {
        fleet.currentTerminal === terminal && terminal.showsChatView && fleet.showsDetail && !page
    }

    /// The field and the one plane over it; a line for a moment over both
    /// when a link went to the computer. A followed conversation that takes
    /// no message here keeps the plane over its own foot.
    private var foot: some View {
        VStack(spacing: Measure.gap) {
            if let notice {
                NoticeLine(Text(verbatim: notice.text), undoID: "session-undo", undo: notice.undo)
                    .transition(.move(edge: .bottom).combined(with: .opacity))
            }
            if feed.finding == nil, !feed.writesFull {
                ChatAroundLines(host: host, terminal: terminal, feed: feed, folded: composing) { composing = false }
                if host.online {
                    ChatMemoryLine(host: host, terminal: terminal, feed: feed)
                    ChatAbreastLine(host: host, terminal: terminal)
                    if let goal = feed.state?.goal, !feed.over { ChatGoalLine(feed: feed, goal: goal) }
                    if !composing { ChatSideStrip(host: host, feed: feed) }
                    if let put = host.putMark(of: terminal.id) { ChatPutLine(host: host, id: terminal.id, mark: put) }
                    // The least of all: where nothing else stands there.
                    if layer == nil, notice == nil, feed.elsewhere.isEmpty {
                        if let pull = feed.pullInSight {
                            ChatPullLine(host: host, terminal: terminal, feed: feed, pull: pull)
                        } else if ChatStatusLine.shows(feed) {
                            ChatStatusLine(feed: feed)
                        }
                    }
                }
            }
            if let finding = feed.finding {
                // Nothing but what stops the chat, or asks, stands over it: a list is no matter now.
                if layer != .work { plane }
                ChatAloudLine(feed: feed)
                ChatFindBar(finding: finding, terminal: terminal, feed: feed)
            } else if terminal.chatID == nil && feed.over && !feed.unsent.isEmpty {
                plane
                ChatAloudLine(feed: feed)
                ChatEndedUnsent(feed: feed) { host.endTalk(terminal.id) }
                    .modifier(FormBeside(host: host, terminal: terminal))
            } else if feed.state?.becomesTerminal == true, feed.editing == nil {
                // Its agent starts in its Terminal, which has no field here: what waits for it
                // can be changed until then.
                plane
                ChatAloudLine(feed: feed)
            } else if terminal.chatID != nil || feed.state?.can.contains("queue") == true {
                ChatComposer(host: host, terminal: terminal, feed: feed, focused: $composing, layer: layer) { plane }
            } else {
                plane
                ChatAloudLine(feed: feed)
                ChatFollowStop(feed: feed)
                    .modifier(FormBeside(host: host, terminal: terminal))
            }
        }
        .frame(maxWidth: measure)
        .padding(.horizontal, Measure.edge).padding(.top, 6)
        .padding(.bottom, alone ? Measure.foot(below: below, column: fleet.sideBar) : Measure.gap)
        .animation(.snappy(duration: 0.25), value: notice)
        .animation(.snappy(duration: 0.25), value: layer)
    }

    /// The plane over the field. In the largest type a card may be taller
    /// than the chat: it scrolls then, with the field in sight under it, and
    /// each question of it begins at its top.
    @ViewBuilder private var plane: some View {
        if size.isAccessibilitySize, layer != .work {
            AtMost(height: max(160, height - 150)) {
                ScrollView { claim }.scrollBounceBehavior(.basedOnSize).scrollPosition($over)
            }
            .clipShape(.rect(cornerRadius: Measure.corner))
            .onChange(of: asked.map(feed.stand)) { over.scrollTo(edge: .top) }
        } else {
            claim
        }
    }

    /// The chat's claim on the plane: the connection, a card, or what goes on.
    @ViewBuilder private var claim: some View {
        switch layer {
        // The chat reads what it has, and what is written waits on this phone.
        case .net?: ChatNetLine(host: host, feed: feed)
        case .card?: card
        // A keyboard of keys takes no room of the list's.
        case .work?:
            ChatOverField(feed: feed, working: working, typing: composing && below > 120) { composing = false }
        case nil: EmptyView()
        }
    }

    /// The card that waits: a question, an approval or a plan, else what
    /// stops the agent. It folds to its first line while the field is in use,
    /// and a question by its arrow.
    @ViewBuilder private var card: some View {
        let ask = asked ?? feed.lingering
        let folded = composing || feed.finding != nil
        let unfold = {
            composing = false
            feed.endFind()
        }
        if let ask, ask["of"]?.string == "choose" {
            ChatQuestionCard(item: ask, feed: feed, typing: typing, folded: folded, unfold: unfold).id(ask.id)
        } else if let ask, ChatAsk.isServers(ask) {
            ChatServerCard(
                item: ask, feed: feed, host: host, terminal: terminal, typing: typing, folded: folded, unfold: unfold
            ).id(ask.id)
        } else if let ask, let card = ChatSecret(ask) {
            ChatSecretCard(
                item: ask, card: card, feed: feed, host: host, terminal: terminal, typing: typing, folded: folded,
                unfold: unfold
            ).id(ask.id)
        } else if let ask {
            ChatApprovalCard(item: ask, feed: feed, typing: typing, folded: folded, unfold: unfold).id(ask.id)
        } else if !composing, let helper = feed.helperInFront {
            ChatHelperCard(ask: helper, feed: feed, host: host).id(helper.id)
        } else {
            ChatBlocked(host: host, terminal: terminal, feed: feed, folded: folded, unfold: unfold)
        }
    }
}

/// What it holds at its own height, up to `height`.
struct AtMost: Layout {
    let height: CGFloat

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) -> CGSize {
        guard let held = subviews.first else { return .zero }
        let own = held.sizeThatFits(ProposedViewSize(width: proposal.width, height: nil))
        guard own.height > height else { return own }
        // What can be lower than its own height may do with less than all of it.
        let lower = held.sizeThatFits(ProposedViewSize(width: proposal.width, height: height))
        return CGSize(width: own.width, height: min(lower.height, height))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout ()) {
        subviews.first?.place(at: bounds.origin, proposal: ProposedViewSize(bounds.size))
    }
}

extension EnvironmentValues {
    /// How tall the chat is, of which a card's scroll takes a part at most.
    @Entry var chatHeight: CGFloat = .infinity
    /// The keys of a keyboard are for this chat, and for none beside it (`Computer.hasKeys`).
    @Entry var hasKeys = true
}

/// The blocks of the answers that were drawn last: each is measured before it is drawn, and one
/// that is being written is read on.
@MainActor final class ChatRead {
    private static let most = 80
    private var read = [String: AnswerReading]()
    private var order = [String]()

    func blocks(_ item: ChatItem) -> [MarkdownBlock] {
        if read[item.id] == nil {
            order.append(item.id)
            if order.count > Self.most {
                for id in order.prefix(Self.most / 2) { read[id] = nil }
                order.removeFirst(Self.most / 2)
            }
        }
        let blocks = read[item.id, default: AnswerReading()].blocks(of: item.text, open: item.open, pages: item.isAnswer)
        return ShownPicture.placed(blocks, of: item)
    }
}

/// The words of an answer, those that name a file of the project a link to it; or of a thought,
/// which agents write as they write one, in a quieter ink.
private struct ChatAnswerWords: View {
    let item: ChatItem
    let feed: ChatFeed
    var quiet = false
    /// The computer it was said on.
    var host: Computer?
    @Environment(\.codeFiles) private var files
    @Environment(Fleet.self) private var fleet

    var body: some View {
        let blocks = feed.linked.linked(feed.read.blocks(item), of: item.id, in: files)
        if quiet {
            ChatMarkdownView(blocks: blocks).foregroundStyle(Ink.secondary).environment(\.chatInk, Ink.secondary)
        } else {
            let own = ChatOwnPictures(item, in: feed)
            let others = own.others(than: blocks)
            let plays = own.media.isEmpty ? [] : own.playing(beside: blocks)
            VStack(alignment: .leading, spacing: ChatType.between) {
                ChatMarkdownView(blocks: blocks, said: feed.agentName).environment(\.chatPictures, own)
                    .environment(\.chatComputer, host.map(fleet.computerName) ?? "")
                // Those it names in other words.
                if !others.isEmpty { ChatStrip(pictures: others, feed: feed) }
                if !plays.isEmpty { ChatPlaysStrip(all: plays, feed: feed) }
            }
        }
    }
}

struct ChatRowView: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let row: ChatFeed.Row
    /// It is of the turn at work.
    var works = false
    @Environment(Fleet.self) private var fleet
    /// The width of a step's mark, as large as the type.
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        content.modifier(ChatLanding(id: row.whole ?? "", feed: feed, rings: !row.isOwn))
            .padding(row.room).environment(\.chatRow, row.id)
    }

    @ViewBuilder private var content: some View {
        switch row {
        case .user(let item) where item.part != nil && !["failed", "unsure"].contains(item.state ?? ""):
            ChatGiven(item: item, feed: feed, open: feed.opened.contains("whole-" + item.id)) {
                toggle("whole-" + item.id)
            }
        case .user(let item) where feed.within != nil:
            // Nothing in it is a person's: its agent wrote that.
            ChatGiven(item: item, feed: feed, asked: true, open: feed.opened.contains("whole-" + item.id)) {
                toggle("whole-" + item.id)
            }
        case .user(let item) where ChatTaskLine.shows(item):
            ChatTaskLine(item: item, host: host, open: feed.opened.contains("whole-" + item.id)) { toggle("whole-" + item.id) }
        case .user(let item):
            ChatBubble(
                item: item, terminal: terminal, feed: feed, open: feed.opened.contains("whole-" + item.id),
                quotes: feed.opened.contains("quotes-" + item.id), toggle: { toggle($0 + item.id) },
                repeatThis: repeats(item) ? { repeatAsTask(item) } : nil)
        case .turn(let item, _, _, _, true, _) where item["end"] == nil:
            // Where it will say for how long it worked, over what will fold then.
            if feed.phase == "asking" {
                ChatFold(words: String(localized: "Waiting for you"), open: nil, ink: Ink.waitingText)
                    .accessibilityIdentifier("chat-waiting-for")
            } else if let began = item["began"]?.number {
                TimelineView(.seconds(of: began, feed)) { tick in
                    ChatFold(words: ChatTime.working(began, at: feed.clock(tick.date)), open: nil)
                }
                .accessibilityIdentifier("chat-working-for")
            }
        case .turn(let item, let open, let pictures, let steps, let folds, let failed):
            if item["ms"]?.int != nil && item["end"] != nil || item["goes"] != nil {
                let head = head(item, steps, failed, open: folds ? open : nil)
                VStack(alignment: .leading, spacing: 0) {
                    if folds {
                        Button {
                            feed.press(item.id)
                        } label: {
                            head
                        }
                        .buttonStyle(.plain)
                        .accessibilityValue(
                            open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
                    } else {
                        // All it has is in sight: it only says how it ended.
                        head
                    }
                    if !pictures.isEmpty {
                        ChatStrip(pictures: pictures, feed: feed) { feed.openPictures(of: item.id) }
                            .padding(.top, 4).padding(.bottom, 6)
                    }
                }
            }
        case .went(_, let message, let went, let open):
            Button {
                toggle(ChatTogether.part + message)
            } label: {
                ChatFold(words: ChatTime.continued(went), failed: went.failed, open: open)
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
            .accessibilityIdentifier("chat-continued-" + message)
        case .rest(let turn, let steps, let failed):
            if failed {
                Button("The rest didn’t come. Press again to fetch it.") { feed.again(turn.id) }
                    .buttonStyle(.plain).chatFont(size: ChatType.line).foregroundStyle(Ink.waitingText)
                    .multilineTextAlignment(.leading).frame(minHeight: Measure.target).contentShape(.rect)
                    .accessibilityIdentifier("chat-rest-again")
            } else {
                ChatGoingLine(going: ChatGoing(ChatTime.opening(steps)), height: ChatType.row, feed: feed)
                    .accessibilityIdentifier("chat-rest")
            }
        case .text(let item, _) where item["plan"]?.bool == true:
            ChatPlan(item: item, terminal: terminal, feed: feed)
        case .text(let item, _):
            ChatAnswerWords(item: item, feed: feed, host: host)
        case .thought(let item):
            ChatThought(item: item, open: feed.opened.contains(item.id), feed: feed) { toggle(item.id) }
        case .plan(let item):
            ChatPlanned(item: item, open: feed.opened.contains(item.id)) { toggle(item.id) }
        case .steps(let id, let folded, let shown, let open):
            VStack(alignment: .leading, spacing: 0) {
                if !folded.isEmpty {
                    Button {
                        toggle("fold-" + id)
                    } label: {
                        ChatFoldCalm(
                            now: .init(words: ChatWork.summary(folded), failed: ChatWork.failed(folded)), open: open,
                            waits: works)
                    }
                    .buttonStyle(.plain)
                    .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
                    let pictures = open ? [] : folded.flatMap(ChatPicture.of)
                    if !pictures.isEmpty {
                        ChatStrip(pictures: pictures, feed: feed, inset: mark + ChatType.gap) { toggle("fold-" + id) }
                            .padding(.leading, mark + ChatType.gap).padding(.top, 4).padding(.bottom, 6)
                    }
                }
                lines(shown, under: folded.last)
            }
        case .agents(let id, let group, let shown, let open):
            VStack(alignment: .leading, spacing: 0) {
                HStack(spacing: ChatType.gap) {
                    Button {
                        toggle(ChatFeed.Row.agents(id, works: ChatWork.works(group)))
                    } label: {
                        ChatAgentsLine(agents: group, open: open, feed: feed)
                    }
                    .buttonStyle(.plain)
                    .accessibilityElement(children: .combine)
                    .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
                    .accessibilityIdentifier("chat-agents-" + id)
                    if ChatFeed.stoppable(group).count > 1 { ChatStopGroup(id: id, agents: group, feed: feed) }
                }
                lines(shown, under: nil, among: true)
                let away = open ? group.count { one in !shown.contains { $0.id == one.id } } : 0
                if away > 0 {
                    Button {
                        toggle(ChatFeed.Row.agents(id, works: false))
                    } label: {
                        ChatFold(words: String(localized: "\(away) more"), open: false, among: true)
                    }
                    .buttonStyle(.plain).accessibilityIdentifier("chat-agents-more-" + id)
                }
            }
        case .note(let item):
            if let clone = item.clone {
                ChatCloneLine(host: host, place: clone.repository, folder: clone.folder, there: true) {}
                    .accessibilityIdentifier("chat-cloned")
            } else if let failed = ChatFailed(item) {
                ChatFailedNote(
                    item: item, failed: failed, feed: feed, host: host, terminal: terminal,
                    whole: feed.opened.contains("whole-" + item.id)
                ) { toggle("whole-" + item.id) }
            } else {
                ChatNote(item: item, feed: feed, host: host, terminal: terminal)
            }
        case .ask(let item):
            ChatAskLine(
                item: item, feed: feed, said: feed.said[item.id], me: feed.session.by, host: host, terminal: terminal,
                whole: feed.opened.contains("whole-" + item.id)
            ) { toggle("whole-" + item.id) }
        case .compacted(let item):
            ChatCompacted(item: item)
        case .hidden(let step, let count, let open):
            ChatHiddenLine(count: count, open: open) { toggle(ChatFeed.Row.hidden + (step.turn ?? step.id)) }
        case .between:
            ChatOlder(comes: feed.paging).accessibilityIdentifier("chat-between")
        case .new:
            ChatNewLine()
        case .now(let going):
            ChatGoingLine(going: going, feed: feed).accessibilityIdentifier("chat-now")
        case .moved(let moved):
            MovedLine(host: host, terminal: terminal.id, folder: moved.folder, from: moved.from, stayed: moved.loose)
        case .foot(let turn, let words, let newest, let file):
            ChatAnswerFoot(
                host: host, terminal: terminal, feed: feed, turn: turn, words: words, newest: newest, file: file)
        }
    }

    /// The line over a turn that is over, or over several that are one: how it ended and after how long. While it
    /// is not over for its person, as it goes on by itself or will, for how long it has worked.
    @ViewBuilder private func head(_ item: ChatItem, _ steps: Int, _ failed: Int, open: Bool?) -> some View {
        if item["goes"] == nil {
            // One its plan stopped did not fail: it waits for its plan.
            let plan = item["end"]?.string == "failed" && item["by"]?.string == "plan"
            let ms = item["ms"]?.int ?? 0
            ChatFold(
                words: plan
                    ? ChatTime.steps(PlanStopWords.fold(ms), steps)
                    : item.stopper.map { ChatTime.steps(ChatTime.stopped(ms, by: $0), steps) }
                        ?? ChatTime.worked(ms, end: item["end"]?.string, by: item["by"]?.string, steps: steps),
                failed: failed, open: open, ink: plan ? Ink.waitingText : Ink.secondary)
        } else if feed.phase == "asking" {
            ChatFold(
                words: ChatTime.steps(String(localized: "Waiting for you"), steps), failed: failed, open: open, ink: Ink.waitingText
            )
            .accessibilityIdentifier("chat-waiting-for")
        } else {
            let began = item["began"]?.number ?? 0
            TimelineView(.seconds(of: began, feed)) { tick in
                let words = began > 0 ? ChatTime.working(began, at: feed.clock(tick.date)) : String(localized: "Working")
                ChatFold(words: ChatTime.steps(words, steps), failed: failed, open: open)
            }
            .accessibilityIdentifier("chat-working-for")
        }
    }

    /// The lines of steps, and under each what was done inside it. `among`: sub-agents under the line of several,
    /// which says what they are; one that stands alone says it itself.
    private func lines(_ shown: [ChatItem], under first: ChatItem?, among: Bool = false) -> some View {
        ForEach(Array(shown.enumerated()), id: \.element.id) { at, item in
            // One that runs has air around it; lines of what was done stand close.
            let over = at > 0 ? shown[at - 1] : first
            let apart = !among && over != nil && (item.state == "doing" || over?.state == "doing")
            if item["in"]?.string == nil {
                step(item).padding(.top, apart ? ChatType.between : 0).environment(\.chatPath, [at])
                if !among, item.helper, !feed.opened.contains(item.id), at + 1 == shown.count || shown[at + 1]["in"]?.string != item.id {
                    says(item.helperKind ?? String(localized: "Sub-agent"), of: item.id)
                }
            } else if item.kind == "says" {
                // What it does is told in the phone's words; what it came back with is its own.
                let words = ChatVisible.text(item.open ? ChatWords.shared.now(item.text, step: nil) : item.text)
                let kind = at > 0 && shown[at - 1].helper ? shown[at - 1].helperKind : nil
                let own = among || at > 0 && !shown[at - 1].helper ? words : (kind ?? String(localized: "Sub-agent")) + " · " + words
                if item["asks"]?.bool == true {
                    says(String(localized: "Asks you"), of: item["in"]?.string ?? "", ink: Ink.waitingText)
                } else {
                    says(own, of: item["in"]?.string ?? "")
                }
            } else {
                // A sub-agent's work, under its line: its marks under the words of that line.
                step(item).environment(\.chatPath, [at]).padding(.leading, mark + ChatType.gap)
                    .overlay(alignment: .leading) {
                        Rectangle().fill(Ink.tertiary.opacity(0.4)).frame(width: 1).padding(.leading, mark / 2)
                    }
            }
        }
    }

    /// What a sub-agent does or came back with, under its line.
    private func says(_ words: String, of step: String, ink: Color = Ink.secondary) -> some View {
        Text(verbatim: words).chatFont(size: ChatType.line).foregroundStyle(ink).lineLimit(1)
            .padding(.leading, mark + ChatType.gap).padding(.top, -3).padding(.bottom, 5)
            .accessibilityIdentifier("chat-step-says-" + step)
    }

    /// A line of work: a step, or what a sub-agent thought and said in one.
    private func step(_ item: ChatItem) -> some View {
        line(item).modifier(ChatLanding(id: item.id, feed: feed, marked: item.byItself))
    }

    @ViewBuilder private func line(_ item: ChatItem) -> some View {
        switch item.kind {
        case "text":
            ChatMarkdownView(blocks: item.blocks).environment(\.chatPictures, ChatOwnPictures(item, in: feed)).padding(.vertical, 6)
        case "thought":
            ChatThought(item: item, open: feed.opened.contains(item.id), feed: feed) { toggle(item.id) }
        default:
            ChatStep(item: item, open: feed.opened.contains(item.id), host: host, terminal: terminal, feed: feed, turn: toggle)
        }
    }

    private func toggle(_ id: String) {
        feed.stand.presses()
        if feed.opened.contains(id) { feed.opened.remove(id) } else { feed.opened.insert(id) }
    }

    /// What a person said, offered as a scheduled task's words where its
    /// computer keeps tasks and this agent goes on as a chat there, as the
    /// window offers it.
    private func repeats(_ item: ChatItem) -> Bool {
        guard host.profile.mode == .moonship, let agent = feed.hello?.agent, host.canChat(agent) else { return false }
        return !item.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
    }

    private func repeatAsTask(_ item: ChatItem) {
        guard let agent = feed.hello?.agent else { return }
        fleet.repeatAsTask(item.text, on: host, terminal: terminal.id, agent: agent)
    }
}

extension ChatFeed {
    /// Nothing was said in it yet: it tells at most what was made for it.
    var isUntouched: Bool { outbox.isEmpty && items.allSatisfy(\.tellsPlace) }
}

/// A conversation nothing was said in yet: who answers, where it works and
/// with which model, in the middle of the room, and under that the last
/// conversations of its agent there (0.55), as long as nothing is written:
/// one that is gone on with takes the place of this one. As much of it as
/// fits.
private struct ChatBeginning: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(Fleet.self) private var fleet
    /// Room for two lines of a note, and what stands around them.
    @ScaledMetric(relativeTo: .subheadline) private var note: CGFloat = 64
    @State private var pressed: String?
    @State private var refusal: String?

    /// Those to go on with instead. A helper's chat and one whose folder is
    /// on its way have none.
    private var recent: [Conversation] {
        guard host.resumes, host.canInteract, feed.ready, !terminal.holdsWords, feed.state?.clone == nil,
            feed.asked == nil, host.layout.parents[terminal.id] == nil
        else { return [] }
        let row = host.projects.row(for: terminal.id)
        return ResumeRows.instead(
            host.conversations.rows ?? [], of: feed.hello?.agent ?? "",
            in: feed.hello?.folder ?? terminal.workspaceFolder, whole: row?.workspace != nil)
    }

    private var agent: String {
        host.facts[terminal.id].flatMap(AgentName.maker)?.program ?? ChatStart.agent(feed.hello?.agent ?? "")
    }

    /// The project and its branch, "orbit · main"; elsewhere the folder.
    private var place: String {
        let row = host.projects.row(for: terminal.id)
        let folder = ((feed.hello?.folder ?? terminal.workspaceFolder) as NSString).lastPathComponent
        let words = [row?.project ?? folder, row?.branch ?? ""].filter { !$0.isEmpty }
        return ReviewSource.visible(words.joined(separator: " · "))
    }

    private var model: String? {
        ChatStart.option(feed.state, "model").flatMap { $0["shown"]?.string ?? $0["value"]?.string }
            .map(ChatWords.local)
    }

    var body: some View {
        let recent = recent
        ViewThatFits(in: .vertical) {
            if !recent.isEmpty {
                VStack(spacing: 22) {
                    whole
                    rows(recent)
                }
                // Two of them at least, or none.
                ForEach([4, 3, 2].filter { $0 < recent.count }, id: \.self) { most in
                    VStack(spacing: 18) {
                        words
                        rows(Array(recent.prefix(most)))
                    }
                }
            }
            whole
            words
            Color.clear
        }
        .padding(.horizontal, Measure.edge * 2)
        // What was made for the chat is said at the foot, and never under it.
        .padding(.vertical, CGFloat(feed.items.count) * note)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .task(id: host.connectionID) { host.conversations.freshen(on: host) }
        .alert(
            "The conversation was not resumed",
            isPresented: Binding(get: { refusal != nil }, set: { if !$0 { refusal = nil } })
        ) {
            Button("OK", role: .cancel) {}
        } message: {
            Text(verbatim: refusal ?? "")
        }
    }

    private var whole: some View {
        VStack(spacing: 14) {
            AgentTile(agent: agent, size: 52).allowsHitTesting(false).accessibilityHidden(true)
            words
        }
    }

    private var words: some View {
        VStack(spacing: 4) {
            Text(verbatim: feed.agentName).font(.title3.weight(.semibold))
            Text(verbatim: place).font(.subheadline).foregroundStyle(Ink.secondary)
            if let model { Text(verbatim: model).font(.subheadline).foregroundStyle(Ink.secondary) }
        }
        .lineLimit(1).multilineTextAlignment(.center)
        // A press beside the rows is the conversation's.
        .allowsHitTesting(false)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("chat-beginning")
    }

    private func rows(_ talks: [Conversation]) -> some View {
        VStack(spacing: 0) {
            HStack(alignment: .firstTextBaseline) {
                Text("Recent").foregroundStyle(Ink.secondary).accessibilityAddTraits(.isHeader)
                Spacer(minLength: 12)
                Button("Show All") { fleet.panel = .resume(host.id) }
                    .foregroundStyle(Ink.secondary).frame(minHeight: Measure.target).contentShape(.rect)
                    .accessibilityHint(Text("Resume a Conversation"))
                    .accessibilityIdentifier("chat-resume-all")
            }
            .font(.subheadline.weight(.semibold)).buttonStyle(.plain).lineLimit(1)
            ForEach(talks, id: \.key) { row($0) }
        }
        .frame(maxWidth: 520)
    }

    private func row(_ talk: Conversation) -> some View {
        let opening = host.workspaceOpening != nil
        let press = { (chat: Bool?) in
            guard host.workspaceOpening == nil else { return }
            pressed = talk.key
            fleet.resume(talk, on: host, chat: chat, insteadOf: terminal) { refusal = $0 }
        }
        return Button {
            press(nil)
        } label: {
            ConversationRow(talk: talk, opening: opening && pressed == talk.key)
                .padding(.vertical, 8).frame(minHeight: Measure.target)
        }
        .buttonStyle(.plain).allowsHitTesting(!opening)
        .modifier(ResumeInTerminal(talk: talk) { press(false) })
        .accessibilityHint(Text("Goes on with this conversation"))
        .accessibilityIdentifier("chat-resume")
    }
}

/// The feed's end at the tabs or at the foot: the ground, fading into it as
/// far as the room the feed keeps at its own ends.
struct ChatEdge: View {
    let edge: VerticalEdge
    @Environment(\.theme) private var theme

    var body: some View {
        let ground = Color(rgb: theme.background)
        LinearGradient(
            colors: [ground, ground.opacity(0)], startPoint: edge == .top ? .top : .bottom,
            endPoint: edge == .top ? .bottom : .top
        )
        .frame(height: ChatListLayout.top)
        .allowsHitTesting(false).accessibilityHidden(true)
    }
}

/// What a chat is made of, one over the other: what stands over it, the conversation, and its foot,
/// which is as high as it asks to be. Where that has all of the room (`full`) the conversation stays
/// under it as it was, and is where it was read once the foot goes down again.
struct ChatOverFoot: Layout {
    var full = false

    func makeCache(subviews: Subviews) -> CGFloat? { nil }
    /// How high the conversation was beside the foot last.
    func updateCache(_ cache: inout CGFloat?, subviews: Subviews) {}

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout CGFloat?) -> CGSize {
        proposal.replacingUnspecifiedDimensions(by: CGSize(width: 320, height: 480))
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout CGFloat?) {
        guard subviews.count > 1, let foot = subviews.last else { return }
        let wide = ProposedViewSize(width: bounds.width, height: nil)
        var top = bounds.minY
        for part in subviews.dropLast(2) {
            part.place(at: CGPoint(x: bounds.midX, y: top), anchor: .top, proposal: wide)
            top += part.sizeThatFits(wide).height
        }
        let room = max(0, bounds.maxY - top)
        let high = full ? room : foot.sizeThatFits(wide).height
        let left = full ? cache ?? max(0, room - high) : max(0, room - high)
        if !full { cache = left }
        subviews[subviews.count - 2].place(
            at: CGPoint(x: bounds.minX, y: top), anchor: .topLeading,
            proposal: ProposedViewSize(width: bounds.width, height: left))
        foot.place(
            at: CGPoint(x: bounds.midX, y: bounds.maxY), anchor: .bottom,
            proposal: ProposedViewSize(width: bounds.width, height: full ? high : nil))
    }
}

/// What a turn or a row of steps folds to: one quiet line with its chevron,
/// or none where nothing is folded (`open` nil). A turn's stands where its
/// words do; `among` its steps, the chevron stands where their marks do, and
/// the words under theirs.
struct ChatFold: View {
    let words: String
    /// How many of the steps failed, and were not mended since.
    var failed = 0
    var open: Bool? = false
    var ink = Ink.secondary
    var among = false
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        HStack(spacing: among ? ChatType.gap : 4) {
            if among { chevron.frame(width: mark) }
            said.multilineTextAlignment(.leading)
            if !among, open != nil { chevron }
        }
        // While it counts its digits do not move it.
        .chatFont(size: ChatType.line, digits: true).foregroundStyle(ink)
        .frame(minHeight: ChatType.row).contentShape(.rect)
    }

    private var said: Text {
        var said = AttributedString(words)
        if failed > 0 {
            var failures = AttributedString(ChatWork.failed(count: failed))
            failures.foregroundColor = Ink.failedText
            said += AttributedString(" · ") + failures
        }
        return Text(said)
    }

    private var chevron: some View {
        Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
            .rotationEffect(.degrees(open == true ? 90 : 0))
    }
}

/// The same line of the steps of a turn at work: however quickly they end, its words change no
/// quicker than they are read, and say the newest then.
private struct ChatFoldCalm: View {
    struct Said: Equatable {
        let words: String
        let failed: Int
    }

    let now: Said
    let open: Bool
    let waits: Bool
    @State private var said: Said?
    @State private var since = ContinuousClock.now
    static let calm = Duration.seconds(1.5)

    var body: some View {
        let shown = waits ? said ?? now : now
        ChatFold(words: shown.words, failed: shown.failed, open: open, among: true)
            .task(id: now) {
                if said != nil { try? await Task.sleep(until: since + Self.calm) }
                guard !Task.isCancelled, said != now else { return }
                (said, since) = (now, .now)
            }
    }
}

extension ChatFeed.Row {
    /// The room over what a person said.
    static let over: CGFloat = 18
    /// The room a row keeps over and under itself. Lines of work bring their
    /// own height, one like the other; words and cards stand a little apart,
    /// and a person's words begin a turn.
    var room: EdgeInsets {
        switch self {
        // The line of what goes on is as high as what stands under an answer, which takes its place.
        case .now, .foot: EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0)
        case .thought(let item) where item.open: EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0)
        case .turn, .rest, .went, .thought, .plan, .steps, .agents, .ask, .hidden, .between: EdgeInsets()
        // Why the agent went on by itself: close under what it said before, over what it does since.
        case .note(let item) where item["of"]?.string == "why": EdgeInsets(top: 4, leading: 0, bottom: 2, trailing: 0)
        case .user: EdgeInsets(top: Self.over, leading: 0, bottom: 8, trailing: 0)
        case .text(_, let apart): EdgeInsets(top: apart ? 21 : 5, leading: 0, bottom: 5, trailing: 0)
        case .note, .compacted: EdgeInsets(top: 8, leading: 0, bottom: 8, trailing: 0)
        case .new, .moved: EdgeInsets(top: 10, leading: 0, bottom: 10, trailing: 0)
        }
    }
}

/// Under an answer: what its turn changed, which opens Changes, or in no
/// project the folder it made, which can become one; and what ran in it, which
/// opens What Ran; then its Copy, and a menu to answer it and to go on from
/// it. The newest answer's Copy has its word, and last in the row stands when
/// it was said; of the answers before it the menu says that.
private struct ChatAnswerFoot: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    let turn: ChatItem
    let words: ChatItem?
    let newest: Bool
    /// The name of the only file it changed, where that is known.
    var file: String?
    @Environment(Fleet.self) private var fleet
    /// What was said today is yesterday's once the day is over.
    @State private var today = Date.now

    /// When its answer was said.
    private var said: String? {
        words == nil ? nil : ChatTime.said(turn.ended, ahead: feed.hello?.ahead ?? 0, now: today)
    }
    /// It stands in the row.
    private var isTimed: Bool { newest && said != nil }

    private var files: Int { made == nil && !names ? turn.changed.files : 0 }
    /// Each file it changed stands by its name over the row.
    private var names: Bool { made == nil && turn.named.count > 1 }
    /// The folder it made, as long as the conversation is in no project and
    /// nothing goes on in it: that may not be done with the folder.
    private var made: MadeFolder? {
        MadeFolder(turn["made"], terminal: terminal.id).flatMap {
            fleet.turnOffer(terminal.id, on: host) == .turn ? $0 : nil
        }
    }
    /// One name stands on its button, however long it is.
    private var isNamed: Bool { file != nil || made != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            if names { ChatTurnFiles(turn: turn, feed: feed, host: host, terminal: terminal) }
            if let ran = ChatRan(turn)?.line { beside(ran) } else if !names || words != nil { line(chevron: true) }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .onReceive(NotificationCenter.default.publisher(for: .NSCalendarDayChanged).receive(on: RunLoop.main)) { _ in
            today = .now
        }
    }

    /// What ran stands beside the files while there is room, short before
    /// anything else goes. Where there is none, or something is wrong with
    /// it, it has a line of its own over the rest.
    private func beside(_ ran: ChatRan.Line) -> some View {
        ViewThatFits(in: .horizontal) {
            if !ran.alone {
                if newest { line(worded: true, chevron: false, ran: ran, timed: isTimed) }
                if isTimed {
                    line(worded: false, chevron: false, ran: ran, timed: true)
                    line(worded: false, chevron: false, ran: ran, short: true, timed: true)
                }
                line(worded: false, chevron: false, ran: ran)
                line(worded: false, chevron: false, ran: ran, short: true)
            }
            VStack(alignment: .leading, spacing: 9) {
                button(ran)
                if files > 0 || made != nil || words != nil { line(chevron: false) }
            }
        }
    }

    /// Without what ran.
    private func line(chevron: Bool) -> some View {
        // Of several repositories, the names of those it changed files in.
        let several = !turn.changed.within.isEmpty
        return ViewThatFits(in: .horizontal) {
            if newest { line(worded: true, chevron: chevron, timed: isTimed) }
            if isTimed {
                line(worded: false, chevron: chevron, timed: true)
                if chevron { line(worded: false, chevron: false, timed: true) }
            }
            line(worded: false, chevron: chevron)
            // A narrow pane gives up the time first, which the menu has, too, then the
            // chevron, the names, and the menu.
            if chevron { line(worded: false, chevron: false) }
            if several { line(worded: false, chevron: false, named: false) }
            // The name of its one file is longer than the row: it is cut in its middle.
            if isNamed { line(worded: false, chevron: false, named: nil, cut: true) }
            line(worded: false, chevron: false, named: !several, more: false)
            if several { line(worded: false, chevron: false, named: nil, more: false) }
            if isNamed { line(worded: false, chevron: false, named: nil, more: false, called: false) }
        }
    }

    private func button(_ ran: ChatRan.Line, short: Bool = false) -> some View {
        ChatRanButton(line: ran, short: short) { feed.openRan(of: turn) }
            .contextMenu { ChatHideButton(kind: .ran) }
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// `called`: its one file by its name; `cut`: by as much of it as there is room for.
    /// `named`: with the repositories' names, with how many they are, or
    /// with neither.
    private func line(
        worded: Bool, chevron: Bool, named: Bool? = true, more: Bool = true, ran: ChatRan.Line? = nil,
        short: Bool = false, called: Bool = true, cut: Bool = false, timed: Bool = false
    ) -> some View {
        HStack(spacing: 0) {
            if let made {
                becomes(made, called: called, cut: cut).padding(.trailing, ran != nil ? 7 : worded ? 8 : 4)
            } else if files > 0 {
                changes(chevron: chevron, named: named, file: called ? file : nil, cut: cut)
                    .padding(.trailing, ran != nil ? 7 : worded ? 8 : 4)
            }
            if let ran { button(ran, short: short).padding(.trailing, worded ? 8 : 4) }
            if let words {
                let ink = newest ? Ink.secondary : Ink.tertiary
                let copied = words.copied
                // One that shows a page and says nothing has nothing to copy.
                if !copied.isEmpty {
                    ChatCopyButton(words: copied, worded: worded, ink: ink)
                        .padding(.horizontal, worded ? 0 : -4)
                        .accessibilityIdentifier("chat-copy")
                }
                if more { self.more(words, ink: ink) }
                if timed, let said {
                    Text(verbatim: said).chatFont(size: ChatType.small, digits: true).foregroundStyle(Ink.tertiary)
                        .padding(.leading, 6)
                        .accessibilityIdentifier("chat-said-at")
                }
            }
        }
        .fixedSize(horizontal: !cut, vertical: true)
        // As far in as the words it copies.
        .padding(.leading, files > 0 || made != nil || ran != nil ? 0 : worded ? -8 : -10)
        .frame(height: 32)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    /// What else can be done with an answer, under when it was said.
    @ViewBuilder private func more(_ answer: ChatItem, ink: Color) -> some View {
        let fork = feed.forkable(answer) ? feed.goOnWords(host: host, terminal: terminal, at: answer.id, way: nil) : nil
        let replies = terminal.chatTakesWords && feed.within == nil && !answer.copied.isEmpty
        let reads = feed.readsAloud(answer)
        let shares = !answer.copied.isEmpty
        if fork != nil || replies || reads || shares || said != nil {
            Menu {
                ChatSaidOver(said: said, empty: fork == nil && !replies && !reads && !shares) {
                    if replies {
                        Button("Reply", systemImage: "arrowshape.turn.up.left") { feed.reply(to: answer) }
                            .accessibilityIdentifier("chat-reply")
                    }
                    if let fork {
                        Button("Fork from Here", systemImage: "arrow.triangle.branch") { host.openAgent(words: fork) }
                            .accessibilityIdentifier("chat-fork-here")
                    }
                    if reads { ChatAloudItems(answer: answer, feed: feed) }
                    if shares {
                        ChatNewWorkItems(item: answer, feed: feed, terminal: terminal)
                        ChatShareAnswer(answer: answer)
                    }
                }
            } label: {
                Image(systemName: "ellipsis").chatFont(size: 13.5, weight: .medium).foregroundStyle(ink)
                    .frame(minWidth: 36, minHeight: 44).contentShape(.rect)
            }
            .buttonStyle(.plain)
            .accessibilityLabel("More")
            .accessibilityIdentifier("chat-answer-more")
        }
    }

    /// The folder by its name, and what a press does with it: it leads to the
    /// very one that is named.
    private func becomes(_ made: MadeFolder, called: Bool, cut: Bool) -> some View {
        Button {
            fleet.turn(terminal.id, on: host, pressed: made)
        } label: {
            HStack(spacing: 6) {
                Image(systemName: "folder").chatFont(size: ChatType.small).foregroundStyle(Ink.secondary)
                if called {
                    Text(verbatim: ReviewSource.visible(made.name)).fontWeight(.semibold)
                        .lineLimit(1).truncationMode(.middle)
                        .frame(idealWidth: cut ? 80 : nil, maxWidth: cut ? .infinity : nil, alignment: .leading)
                }
                Text("Turn into Project…").fontWeight(.medium).foregroundStyle(Brand.blue).fixedSize()
            }
            .chatFont(size: ChatType.line)
            .padding(.horizontal, 12).frame(height: 32)
            .background(Plane.raised, in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: ReviewSource.visible(made.name)))
        .accessibilityHint(Text("Turn into Project…"))
        .accessibilityIdentifier("chat-turn-made")
    }

    private func changes(chevron: Bool, named: Bool?, file: String?, cut: Bool) -> some View {
        let change = turn.changed
        return Button {
            // One whose files were not kept is shown with all that changed.
            let alone = feed.shown(turn, in: host.repositories(of: terminal)).map(WorkPage.turn)
            fleet.open(alone ?? .changes, of: terminal.id, on: host)
        } label: {
            HStack(spacing: 6) {
                Text(
                    verbatim: named.map { RepositoryWords.files(change, named: $0, file: file) }
                        ?? file ?? RepositoryWords.files(change.files)
                )
                .lineLimit(1).truncationMode(.middle)
                .frame(idealWidth: cut ? 80 : nil, maxWidth: cut ? .infinity : nil, alignment: .leading)
                // Whichever is in sight, the names are read aloud.
                .accessibilityLabel(Text(verbatim: RepositoryWords.files(change, file: self.file)))
                Group {
                    if change.added > 0 { Text(verbatim: "+\(change.added)").foregroundStyle(Ink.added) }
                    if change.removed > 0 { Text(verbatim: "−\(change.removed)").foregroundStyle(Ink.removed) }
                }
                .fixedSize()
                if chevron {
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
                        .foregroundStyle(Ink.secondary)
                }
            }
            .chatFont(size: ChatType.line, digits: true)
            .padding(.horizontal, 12).frame(height: 32)
            .background(Plane.raised, in: .rect(cornerRadius: 10))
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .contextMenu { ChatHideButton(kind: .files) }
        .accessibilityHint("Opens Changes")
        .accessibilityIdentifier("chat-turn-files")
    }
}

/// What a person said: on the right, with room on its left for the way back
/// to it.
struct ChatBubble: View {
    let item: ChatItem
    let terminal: Terminal
    let feed: ChatFeed
    /// All of a long one is shown, and all of what it quotes.
    let open: Bool
    let quotes: Bool
    /// Turns the one, "whole-", or the other, "quotes-".
    let toggle: (String) -> Void
    /// "Repeat This…": a scheduled task with its words (0.30), where the
    /// computer can add a task's message to this conversation.
    var repeatThis: (() -> Void)? = nil
    @Environment(\.chatWidth) private var width

    /// At most 84 % of the feed's width, and never over the way back's room.
    static func widest(in width: CGFloat) -> CGFloat? {
        width > 0 ? min(width * 0.84, width - 2 * Measure.edge - 40) : nil
    }
    private var widest: CGFloat? { Self.widest(in: width) }
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure

    /// Its words, on a plane of their own.
    private func said(_ words: String) -> some View {
        let room = min(widest ?? 300, measure - 2 * Measure.edge) - 28
        return ChatOwnWords(words: words, room: room, open: open) { toggle("whole-") }
            .padding(.horizontal, 14).padding(.vertical, 10)
            .background(Plane.field, in: .rect(cornerRadius: 18))
            .overlay { ChatRing(id: item.id, feed: feed, corner: 18) }
            .contentShape(.contextMenuPreview, .rect(cornerRadius: 18))
            .contextMenu {
                ChatSaidOver(said: ChatTime.said(feed.said(item), ahead: feed.hello?.ahead ?? 0)) {
                    Button("Copy", systemImage: "doc.on.doc") { FieldOver.copy(item, on: terminal.host) }
                    if feed.editable(item) {
                        Button("Edit from Here", systemImage: "pencil") { feed.askToGoBack(to: item) }
                    } else if feed.isPlaceToGoBack(item) {
                        // Left out, it was looked for.
                        Button {
                        } label: {
                            Label("Edit from Here", systemImage: "pencil")
                            Text("when \(feed.agentName) is done")
                        }
                        .disabled(true)
                    }
                    ChatNewWorkItems(item: item, feed: feed, terminal: terminal)
                }
                if let repeatThis {
                    Divider()
                    Button("Repeat This…", systemImage: "clock.arrow.circlepath", action: repeatThis)
                }
            }
            // Beside the words, where it takes no line of its own.
            .overlay(alignment: .bottomLeading) { if backed { back.offset(x: -40) } }
            .frame(maxWidth: widest, alignment: .trailing)
            .accessibilityAction(named: Text("Edit from Here")) {
                if feed.editable(item) { feed.askToGoBack(to: item) }
            }
    }

    private var back: some View {
        Button {
            feed.askToGoBack(to: item)
        } label: {
            Label("Edit from Here", systemImage: "pencil").labelStyle(.iconOnly)
                .chatFont(size: ChatType.line, weight: .medium).foregroundStyle(Ink.secondary)
                .frame(width: 40, height: 42).contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityIdentifier("chat-edit-from-here")
    }

    /// The last message that can be gone back to says so in sight.
    private var backed: Bool { feed.lastEditable == item.id }

    var body: some View {
        VStack(alignment: .trailing, spacing: 4) {
            // What went along stands over the words.
            let pictures = ChatPicture.of(item)
            let files = ChatSentFile.of(item)
            if !pictures.isEmpty { ChatStrip(pictures: pictures, feed: feed, share: 0.84).padding(.bottom, 4) }
            let media = files.isEmpty ? [] : item.media
            ForEach(Array(files.enumerated()), id: \.offset) { _, file in
                Group {
                    if let plays = media.first(where: { $0.file == file.path }) {
                        ChatPlayRow(media: plays, feed: feed, room: min(widest ?? 300, 340))
                    } else if Attachment.isFilm(file.name), file.path != nil {
                        ChatFilm(file: file, feed: feed, widest: widest)
                    } else {
                        ChatFileCard(file: file, feed: feed, widest: widest)
                    }
                }
                .frame(maxWidth: widest, alignment: .trailing)
            }
            let quoted = item.quoted
            if let quoted {
                // What was said to one of several stands under it, and is there from the first.
                ChatQuoted(
                    quotes: quoted.quotes, open: quotes != quoted.quotes.contains { $0.remark != nil }, widest: widest,
                    back: { feed.goBack(to: $0.text, before: item.id) }
                ) { toggle("quotes-") }
            }
            if !item.text.isEmpty { said(item.ownWords) } else if backed { back }
            if let waits {
                // It waits to be written (0.29): why, not a spinner for ever;
                // it goes by itself once its agent is in front again.
                VStack(alignment: .trailing, spacing: 4) {
                    Label {
                        Text(verbatim: ChatWords.local(waits)).multilineTextAlignment(.trailing)
                            .fixedSize(horizontal: false, vertical: true)
                    } icon: {
                        Image(systemName: "pause.circle")
                    }
                    .foregroundStyle(Ink.waitingText)
                    .accessibilityIdentifier("chat-message-waits")
                    if feed.state?["follows"]?.bool == true {
                        Button("Show Terminal") { feed.showTerminal() }.fontWeight(.semibold)
                            .accessibilityIdentifier("chat-message-waits-terminal")
                    }
                }
                .font(.footnote)
                .frame(maxWidth: widest, alignment: .trailing)
            } else if let unread {
                HStack(spacing: 14) {
                    Text(unread).foregroundStyle(Ink.secondary).multilineTextAlignment(.trailing)
                        .fixedSize(horizontal: false, vertical: true)
                        .accessibilityIdentifier("chat-unread")
                    if feed.comesBackUnread(item) {
                        // It leaves the agent, which has not read it, and is in the field to be changed.
                        let asked = feed.takingUp.contains(item.id)
                        Button {
                            feed.takeUp(item)
                        } label: {
                            Text("Edit").fontWeight(.semibold).fixedSize().frame(minHeight: 32).contentShape(.rect)
                        }
                        .buttonStyle(.plain).foregroundStyle(asked ? Ink.tertiary : Brand.blue).disabled(asked)
                        .accessibilityIdentifier("chat-unread-edit")
                    }
                }
                .font(.footnote)
                .frame(maxWidth: widest, alignment: .trailing)
            } else if item.state == "sending" {
                Text("Sending…").font(.footnote).foregroundStyle(Ink.secondary)
            } else if item.state == "unsure" || item.state == "failed" || item.state == "waiting" && feed.over {
                // "It may have arrived." or "Not sent.", and what can be done with it while the
                // conversation goes on; over it, as the window, why it was not sent (0.29).
                VStack(alignment: .trailing, spacing: 0) {
                    if item.state == "failed", let why = ChatRefusal.why(item["why"]?.string.map { String($0.prefix(400)) }) {
                        Text(verbatim: ChatWords.sentences(why)).foregroundStyle(Ink.secondary)
                            .multilineTextAlignment(.trailing).fixedSize(horizontal: false, vertical: true)
                            .frame(maxWidth: widest, alignment: .trailing)
                            .accessibilityIdentifier("chat-not-sent-why")
                    }
                    if feed.over {
                        became
                    } else {
                        // What has no room beside the rest stands under it: nothing breaks in
                        // its middle.
                        ViewThatFits(in: .horizontal) {
                            HStack(spacing: 10) {
                                became
                                HStack(spacing: 18) { ways }
                            }
                            VStack(alignment: .trailing, spacing: 0) {
                                became
                                HStack(spacing: 18) { ways }
                            }
                            VStack(alignment: .trailing, spacing: 0) {
                                became
                                ways
                            }
                        }
                    }
                }
                .font(.footnote)
            }
            // Who wrote it, where it was someone else: a followed conversation is written to in its Terminal.
            // Said once: not where a note over it says who sent it (0.29), as a computer of 0.28 puts none.
            if let by = item["by"]?.string, by != UIDevice.current.name, by != "Terminal" || terminal.chatID != nil,
                !feed.named.contains(item.id)
            {
                // A device's name, or the Core's: "Moonship at the reset", "Pull requests".
                Text(verbatim: ChatWords.shared.sender(by)).font(.caption).foregroundStyle(Ink.tertiary)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    /// Why one on its way is not written yet.
    private var waits: String? {
        guard item.state == "sending", let why = item["why"]?.string, !why.isEmpty else { return nil }
        return String(why.prefix(400))
    }

    /// The agent has it and has not read it (0.48): it does once the step that runs is over,
    /// or the turn. As its turn was stopped it let go of it.
    private var unread: LocalizedStringKey? {
        guard item["unread"]?.bool == true else { return nil }
        let turn = feed.items.first { $0.kind == "turn" && $0.id == item.turn }
        return turn?["end"]?.string == "stopped" ? "Not read before you stopped it." : "Waiting to be read"
    }

    /// What became of one that did not surely arrive.
    private var became: some View {
        Text(
            verbatim: item.state == "unsure"
                ? ChatWords.local(item["why"]?.string ?? "It may have arrived.") : String(localized: "Not sent.")
        )
        .foregroundStyle(item.state == "unsure" ? Ink.waitingText : Ink.failedText)
    }

    /// What can be done with it: the same once more, its words in the field again, or away
    /// with it. An older program only sends it once more.
    @ViewBuilder private var ways: some View {
        way(Text("Send Again"), "chat-send-again") {
            if let chat = terminal.conversation { feed.sendAgain(item, chat: chat) }
        }
        if feed.takesPlace {
            way(Text("Edit"), "chat-not-sent-edit") { feed.edit(item) }
            way(Text(String(localized: "chat.dismiss", defaultValue: "Dismiss")), "chat-not-sent-dismiss") {
                feed.dismiss(item)
            }
        }
    }

    private func way(_ name: Text, _ id: String, _ press: @escaping () -> Void) -> some View {
        let asked = feed.asks(about: item)
        return Button(action: press) {
            name.fontWeight(.semibold).fixedSize().frame(minHeight: 32).contentShape(.rect)
        }
        .buttonStyle(.plain).foregroundStyle(asked ? Ink.tertiary : Brand.blue).disabled(asked)
        .accessibilityIdentifier(id)
    }
}

enum ChatTime {
    /// How long something has run that began at `began`, in milliseconds of
    /// the clock; nothing from a start that is not believable.
    static func since(_ began: Double, at now: Date, bundle: Bundle = .main) -> String? {
        let ms = now.timeIntervalSince1970 * 1000 - began
        return ms >= 0 && ms < 24 * 3600 * 1000 ? duration(Int(ms), bundle: bundle) : nil
    }

    /// No time under a second.
    static func duration(_ ms: Int) -> String? { duration(ms, bundle: .main) }

    static func duration(_ ms: Int, bundle: Bundle) -> String? {
        guard ms >= 1000 else { return nil }
        let seconds = ms / 1000
        if seconds < 60 { return String(localized: "\(seconds) s", bundle: bundle) }
        let minutes = seconds / 60
        if minutes < 60 {
            return seconds % 60 == 0
                ? String(localized: "\(minutes) m", bundle: bundle)
                : String(localized: "\(minutes) m \(seconds % 60) s", bundle: bundle)
        }
        return String(localized: "\(minutes / 60) h \(minutes % 60) m", bundle: bundle)
    }

    /// "Working for 12 s", from its first second on.
    static func working(_ began: Double, at now: Date) -> String {
        let time = Int(min(max(1000, now.timeIntervalSince1970 * 1000 - began), 1e12))
        return String(localized: "Working for \(duration(time) ?? "")")
    }

    /// "Worked for 1 m 12 s · 5 steps".
    static func worked(_ ms: Int, end: String?, by: String? = nil, steps: Int) -> String {
        Self.steps(worked(ms, end: end, by: by), steps)
    }

    /// A turn's head with how many steps it folds.
    static func steps(_ head: String, _ steps: Int) -> String {
        steps > 0 ? head + " · " + Self.steps(steps) : head
    }

    static func steps(_ count: Int) -> String {
        count == 1 ? String(localized: "1 step") : String(localized: "\(count) steps")
    }

    /// "Continued for 2 m · 14 steps": what the agent did from a message on that was sent into its work.
    static func continued(_ went: ChatTogether.Went) -> String {
        let head = went.ms.flatMap { duration($0) }.map { String(localized: "Continued for \($0)") }
        return Self.steps(head ?? String(localized: "Continued"), went.steps)
    }

    /// "Opening 243 steps", where it is known how many a turn has.
    static func opening(_ steps: Int) -> String {
        switch steps {
        case ...0: String(localized: "Opening")
        case 1: String(localized: "Opening 1 step")
        default: String(localized: "Opening \(steps) steps")
        }
    }

    /// `by` "message": a message sent into the turn cut it short (0.29).
    static func worked(_ ms: Int, end: String?, by: String? = nil) -> String {
        if end == "stopped" && by == "message" {
            return duration(ms).map { String(localized: "Cut short after \($0)") } ?? String(localized: "Cut short")
        }
        guard let time = duration(ms), end != "unknown" else {
            return end == "stopped"
                ? String(localized: "Stopped")
                : end == "failed"
                    ? String(localized: "Failed")
                    : end == "unknown" ? String(localized: "Cut off") : String(localized: "Worked")
        }
        switch end {
        case "stopped": return String(localized: "Stopped after \(time)")
        case "failed": return String(localized: "Failed after \(time)")
        default: return String(localized: "Worked for \(time)")
        }
    }
}

/// Under a step that the list of what goes on leads to, or an item that was looked for: by this
/// the chat finds its place in a row of several.
struct ChatStepMark: UIViewRepresentable {
    final class Mark: UIView { var step = "" }
    let step: String
    /// Under the first words that light up in it.
    static let words = "words"

    func makeUIView(context: Context) -> Mark {
        let mark = Mark()
        mark.isUserInteractionEnabled = false
        return mark
    }
    func updateUIView(_ mark: Mark, context: Context) { mark.step = step }

    /// Where in a row one of its steps is; none where it has no such step.
    static func place(of step: String, in row: UIView) -> CGRect? {
        if let mark = row as? Mark { return mark.step == step ? mark.bounds : nil }
        for view in row.subviews {
            if let at = place(of: step, in: view) { return view.convert(at, to: row) }
        }
        return nil
    }
}

/// A step: what the agent did, opening to its diff, output or list. One that
/// runs says on a line of its own what it runs, tells for how long, and has
/// its stop; a command shows its last lines as they come.
struct ChatStep: View {
    let item: ChatItem
    let open: Bool
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// Opens or folds it, or a part of what it holds, by its name.
    let turn: (String) -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.chatLights) private var lights
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    private var icon: String {
        switch item["verb"]?.string {
        case "read": "doc.text"
        case "search": "magnifyingglass"
        case "edit": "pencil"
        case "run": "apple.terminal"
        case "fetch": "globe"
        case "agent": "sparkle"
        case "ask": "questionmark.circle"
        default: "wrench.and.screwdriver"
        }
    }

    private var running: Bool { item.state == "doing" }

    /// Where a press on a sub-agent leads, whose work is read as a conversation of its own.
    private var lead: ChatLead? { ChatLead(item, on: host) }

    /// What it acted on: a file, a command, what a sub-agent was asked. Nothing beside
    /// the agent's own words for it.
    private var what: String { item.about == nil && !isNamed ? item["short"]?.string ?? item["what"]?.string ?? "" : "" }

    /// Its line is the agent's own words for it, or what a sub-agent was given to do.
    private var isNamed: Bool { item.about != nil || item.given != nil }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            if running, !what.isEmpty {
                // What it runs stands beside its title where all of it fits,
                // the time at its widest, so that nothing moves as the time
                // grows; else under it, whole on two lines.
                ViewThatFits(in: .horizontal) {
                    if !what.contains(where: \.isNewline) && !size.isAccessibilitySize { head(beside: true) }
                    VStack(alignment: .leading, spacing: 0) {
                        head(beside: false)
                        acted.lineLimit(2).fixedSize(horizontal: false, vertical: true)
                            .padding(.leading, mark + ChatType.gap).padding(.top, -5).padding(.bottom, 4)
                            .accessibilityIdentifier("chat-step-running-what")
                    }
                }
            } else {
                head(beside: false)
            }
            // A command that runs: its last lines as they come.
            if running, !open, item["verb"]?.string == "run", let out = item["out"]?.string, ChatLiveTail.says(out) {
                ChatLiveTail(out: out, beside: (item["in"] == nil ? 1 : 2) * (mark + ChatType.gap))
                    .padding(.leading, mark + ChatType.gap).padding(.vertical, 4)
            }
            // What it looked at, or was given: seen without opening it.
            let pictures = ChatPicture.of(item)
            if !pictures.isEmpty {
                ChatStrip(
                    pictures: pictures, feed: feed, inset: (item["in"] == nil ? 1 : 2) * (mark + ChatType.gap)
                )
                .padding(.leading, mark + ChatType.gap).padding(.top, 4).padding(.bottom, 6)
            }
            if let remembered = item.remembered {
                Text(verbatim: remembered).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .padding(.leading, mark + ChatType.gap).padding(.bottom, ChatType.gap)
                    .accessibilityIdentifier("chat-step-memory")
            }
            if open { detail.padding(.top, 4).padding(.bottom, ChatType.gap) }
            if open, !running {
                Group {
                    ChatStepPage(step: item, feed: feed, host: host)
                    ChatStepDevice(step: item, host: host)
                }
                .padding(.leading, mark + ChatType.gap)
            }
            // What let it run without asking, in the quiet ink of a thought.
            if open, let why = item["why"]?.string, !why.isEmpty {
                Text(verbatim: ChatVisible.text(ChatWords.sentences(why))).chatFont(size: ChatType.line)
                    .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true).textSelection(.enabled)
                    .padding(.leading, mark + ChatType.gap).padding(.bottom, ChatType.gap)
                    .accessibilityIdentifier("chat-step-why")
            }
        }
    }

    /// The step's line, and its stop where it stops alone, the conversation
    /// going on. How it ended is said in it.
    private func head(beside: Bool) -> some View {
        HStack(spacing: 4) {
            Button {
                // One that Find opened here folds here.
                if let lead, !open { lead.go(from: terminal, on: host, in: fleet, leads: feed.leads) } else { turn(item.id) }
            } label: {
                line(beside: beside)
            }
            .buttonStyle(.plain)
            .contextMenu { ChatStepMenu(step: item, feed: feed) }
            .accessibilityElement(children: .combine)
            .accessibilityValue(running ? Text("Working") : Text(""))
            .accessibilityIdentifier("chat-step-" + item.id)
            // Claude Code's lines run beside its turns, and its Stop is not theirs.
            if running, item["stop"]?.bool == true || item.isLine && feed.hello?.agent == "claude" {
                ChatStopStep(item: item, feed: feed)
            }
        }
    }

    /// What it acted on, in the type of code; what a sub-agent was asked or a message
    /// said, in words. A path that does not fit keeps its end, the file's name.
    private var acted: some View {
        let verb = item["verb"]?.string
        let words = item.worded
        return Text(AttributedString(what).lit(lights))
            .chatFont(size: words ? ChatType.line : ChatType.small, design: words ? .default : .monospaced)
            .foregroundStyle(Ink.secondary).truncationMode(verb == "read" || verb == "edit" ? .head : .tail)
    }

    private func line(beside: Bool) -> some View {
        HStack(spacing: ChatType.gap) {
            Group {
                if running {
                    ProgressView().controlSize(.small)
                } else {
                    Image(systemName: icon).chatFont(size: 14)
                        .foregroundStyle(item.bad ? Ink.failed : Ink.secondary)
                }
            }
            .frame(width: mark).accessibilityHidden(true)
            if size.isAccessibilitySize {
                // At the largest sizes they stand under one another, each whole.
                VStack(alignment: .leading, spacing: 2) {
                    title
                    if !running, !what.isEmpty { acted.lineLimit(2) }
                    HStack(spacing: ChatType.gap) {
                        counts
                        if running {
                            // Its line is there before the first second is told,
                            // so that nothing under it moves then.
                            longest.overlay(alignment: .leading) { time }.foregroundStyle(Ink.secondary)
                        } else {
                            end
                        }
                    }
                }
                .padding(.vertical, 4)
                Spacer(minLength: 0)
            } else {
                // The verb keeps its width; what it acted on takes the rest. The agent's own
                // words have all of it, and stand whole once the step is opened.
                if isNamed {
                    title.lineLimit(open ? nil : item.given == nil ? 2 : 1).padding(.vertical, 4)
                } else {
                    title.fixedSize()
                }
                if beside {
                    acted.lineLimit(1).fixedSize().accessibilityIdentifier("chat-step-running-what")
                } else if !running, !what.isEmpty {
                    acted.lineLimit(1)
                }
                Spacer(minLength: 6)
                // Counts and times on one line, whole: what the step acted on gives way.
                counts
                if beside || running && isNamed {
                    longest.overlay(alignment: .trailing) { time }.foregroundStyle(Ink.secondary)
                } else if running {
                    time.foregroundStyle(Ink.secondary)
                } else {
                    end
                }
            }
            // It opens a page: what unfolds here has no sign.
            if lead != nil, !open {
                Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold).foregroundStyle(Ink.tertiary)
                    .accessibilityHidden(true)
            }
        }
        .chatFont(size: ChatType.small, digits: true)
        .frame(minHeight: ChatType.row).contentShape(.rect)
    }

    private var title: some View {
        Text(AttributedString(item.given ?? item.about ?? ChatWords.local(item["title"]?.string ?? "")).lit(lights))
            .chatFont(size: ChatType.line, weight: running ? .semibold : .medium)
            .multilineTextAlignment(.leading)
    }

    /// How often its file was edited, where it stands for all of that; the lines it added and took out.
    @ViewBuilder private var counts: some View {
        if let times = item.times { Text(verbatim: ChatWork.times(times)).foregroundStyle(Ink.secondary).fixedSize() }
        if let add = item["add"]?.int, add > 0 {
            Text(verbatim: "+\(add)").foregroundStyle(Ink.added).fixedSize()
        }
        if let del = item["del"]?.int, del > 0 {
            Text(verbatim: "−\(del)").foregroundStyle(Ink.removed).fixedSize()
        }
    }

    /// The room of a running step's time, as wide as it can grow within the hour.
    private var longest: some View { Text(verbatim: ChatTime.duration(3_599_000) ?? "").hidden().fixedSize() }

    /// While it runs, for how long it has.
    @ViewBuilder private var time: some View {
        if let since = feed.since(item) { ChatClock(since: since, feed: feed).fixedSize() }
    }

    /// How it ended, where that is not well; else how much a search found, or how long a
    /// command or a sub-agent took.
    private var end: some View {
        let words = Self.end(item)
        return Text(verbatim: words).foregroundStyle(item.bad ? Ink.failedText : Ink.secondary).fixedSize()
            .accessibilityHidden(words.isEmpty)
    }

    static func end(_ item: ChatItem) -> String {
        if let exit = item.exit { return String(localized: "exit \(String(exit))") }
        switch item.state {
        case "failed": return String(localized: "failed")
        case "stopped": return String(localized: "stopped")
        case "refused": return item.refusal
        default: break
        }
        if let found = ChatFoundCount(item) { return found.words }
        if let list = ChatListChange(item), list.of > 0 { return "\(list.done)/\(list.of)" }
        switch item["verb"]?.string {
        case "run", "agent": return item["ms"]?.int.flatMap(ChatTime.duration) ?? ""
        case "search":
            let out = Printed.words(item["out"]?.string ?? "")
            return out.allSatisfy(\.isWhitespace) ? "" : ChatWork.found(out)
        default: return ""
        }
    }

    @ViewBuilder private var detail: some View {
        if !item.edits.isEmpty {
            // What each of its edits changed.
            VStack(alignment: .leading, spacing: ChatType.gap) {
                ForEach(item.edits, id: \.self) { edit in
                    if let edit = feed.item(edit), edit["diff"]?.string?.isEmpty == false {
                        ChatDiff(item: edit, host: host, terminal: terminal)
                    }
                }
            }
        } else if item["diff"]?.string?.isEmpty == false {
            ChatDiff(item: item, host: host, terminal: terminal)
        } else if let list = ChatListChange(item) {
            ChatListChanges(list: list).padding(.leading, mark + ChatType.gap)
        } else if ChatInside.holds(item) {
            ChatStepInside(step: item, host: host, terminal: terminal, feed: feed, turn: turn)
        } else if ChatPrinted.shows(item) {
            // What ran, whole, as its line has no room for it; then what it printed.
            ChatPrinted(item: item, feed: feed)
        }
    }
}

/// A thought: a line that opens to its words, by a press alone. While it goes on it is the
/// line of what the agent does now; then one with the brain.
struct ChatThought: View {
    let item: ChatItem
    let open: Bool
    let feed: ChatFeed
    let toggle: () -> Void
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                if item.open {
                    ChatGoingLine(
                        going: ChatGoing(thought: item, feed.state), open: item.blank ? nil : open, feed: feed)
                } else {
                    HStack(spacing: ChatType.gap) {
                        Image(systemName: "brain").chatFont(size: 14).frame(width: mark)
                        Text("Thought").chatFont(size: ChatType.line, weight: .medium)
                        Spacer(minLength: 6)
                        if let time = item["ms"]?.int.flatMap(ChatTime.duration) {
                            Text(verbatim: time).chatFont(size: ChatType.small, digits: true)
                        }
                    }
                    .foregroundStyle(Ink.secondary).frame(minHeight: ChatType.row).contentShape(.rect)
                }
            }
            .buttonStyle(.plain)
            .contextMenu { if let kind = ChatFeed.hideable(item) { ChatHideButton(kind: kind) } }
            .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
            .accessibilityIdentifier("chat-thought-" + item.id)
            if open, !item.blank {
                ChatAnswerWords(item: item, feed: feed, quiet: true)
                    .environment(\.chatInset, mark + ChatType.gap)
                    .padding(.leading, mark + ChatType.gap).padding(.bottom, ChatType.gap)
            }
        }
    }
}

/// The list of what the agent did, in a turn that is over: how much of it is done, opening to
/// its steps in its place.
private struct ChatPlanned: View {
    let item: ChatItem
    let open: Bool
    let toggle: () -> Void
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    var body: some View {
        let steps = item.planned
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: ChatType.gap) {
                    Image(systemName: "checklist").chatFont(size: 14).frame(width: mark)
                    Text("To-dos").chatFont(size: ChatType.line, weight: .medium)
                    Text(verbatim: "\(steps.count { $0.state == .done })/\(steps.count)")
                        .chatFont(size: ChatType.small, digits: true)
                    Image(systemName: "chevron.forward").chatFont(size: 11, weight: .semibold)
                        .rotationEffect(.degrees(open ? 90 : 0)).accessibilityHidden(true)
                }
                .foregroundStyle(Ink.secondary).frame(minHeight: ChatType.row).contentShape(.rect)
                .accessibilityElement(children: .combine)
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? Text(String(localized: "fold.open", defaultValue: "Open")) : Text("Folded"))
            .accessibilityIdentifier("chat-planned-" + item.id)
            if open {
                VStack(alignment: .leading, spacing: 0) {
                    ForEach(Array(steps.enumerated()), id: \.offset) { ChatTodoRow(step: $1, works: false) }
                }
                .padding(.leading, mark + ChatType.gap).padding(.bottom, ChatType.gap)
            }
        }
    }
}

struct ChatNote: View {
    let item: ChatItem
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    @Environment(Fleet.self) private var fleet
    @Environment(\.chatLights) private var lights
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark

    /// The note at the conversation's end that its agent was put to sleep,
    /// wakes, or did not: one, which changes in its place.
    static func sleeps(_ item: ChatItem) -> Bool { item.kind == "note" && item.id == "asleep" }

    /// The sign its row has in the list then.
    static func sign(_ item: ChatItem) -> StatusGlyph.State? {
        guard sleeps(item) else { return nil }
        if item["tone"]?.string == "bad" { return .failed }
        return switch item["of"]?.string {
        case "asleep": .asleep
        case "waking": .waking
        default: nil
        }
    }

    /// The engine's sentences in the phone's language; what the agent named or said in
    /// them stays as it is.
    static func words(_ item: ChatItem) -> String {
        switch item["of"]?.string {
        case "why": ChatWords.local(item.text)
        case "recap": ChatWords.recap(item.text)
        default: ChatWords.sentences(item.text)
        }
    }

    /// A plain one is quiet, as the window has it.
    static func ink(_ item: ChatItem) -> Color {
        switch item["tone"]?.string {
        case "bad": Ink.failedText
        case "warn": Ink.waitingText
        default: Ink.secondary
        }
    }

    /// What more there is to say: the end of what failed, say.
    static func more(_ item: ChatItem) -> String? {
        item["more"]?.string.flatMap { $0.isEmpty ? nil : ChatWords.sentences($0) }
    }

    var body: some View {
        let words = Self.words(item)
        let offers = feed.offers(of: item, on: host, in: terminal)
        VStack(alignment: .leading, spacing: 8) {
            HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
                if let sign = Self.sign(item) {
                    StatusGlyph(state: sign, size: mark).accessibilityHidden(true)
                        .alignmentGuide(.firstTextBaseline) { [mark] in $0[VerticalAlignment.center] + mark * 0.32 }
                }
                Text(AttributedString(words).lit(lights)).chatFont(size: ChatType.line)
                    .foregroundStyle(Self.ink(item))
                    // What went wrong is looked for elsewhere, or told to somebody.
                    .modifier(ChatMarkable(path: [0], words: words))
            }
            if let more = Self.more(item) {
                Text(verbatim: more).chatFont(size: ChatType.line).foregroundStyle(Ink.secondary)
                    .fixedSize(horizontal: false, vertical: true)
                    .modifier(ChatMarkable(path: [1], words: more))
            }
            ChatCameFrom(item: item, feed: feed, host: host, terminal: terminal)
            if !offers.isEmpty {
                // In a row where they fit, else one under the other.
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 8) { buttons(offers) }
                    VStack(alignment: .leading, spacing: 8) { buttons(offers) }
                }
                .disabled(feed.answering.contains(item.id))
            }
        }
    }

    /// At most three; a note of before names one in `action`.
    static func actions(_ item: ChatItem) -> [(id: String, name: String)] {
        let all = item["actions"]?.array ?? item["action"].map { [$0] } ?? []
        return all.prefix(3).compactMap { action in
            guard let id = action["id"]?.string, let name = action["name"]?.string else { return nil }
            return (id, name)
        }
    }

    private func press(_ action: String) {
        guard action == "folder" else { return feed.act(action, under: item) }
        // Its folder is gone: another one is chosen on this computer.
        fleet.panel = .startFrom(.folders(host.id, .chat(terminal.id, item.id)))
    }

    private func buttons(_ offers: [(id: String, name: String)]) -> some View {
        ForEach(offers, id: \.id) { action in
            Button(action.name) { press(action.id) }
                .buttonStyle(PlainAnswer()).chatFont(size: ChatType.line, weight: .medium).fixedSize()
                .disabled(!feed.takes(action.id))
                .accessibilityIdentifier("note-action-" + action.id)
        }
    }
}

/// An answered card stays as a line: "Allowed cargo bench · you, on the
/// iPhone". Cut to a line, whole on a press.
struct ChatAskLine: View {
    let item: ChatItem
    let feed: ChatFeed
    /// This device's answer came second: who answered first, in the line.
    let said: String?
    /// The name this device gives the chat: its own answers say "you".
    let me: String
    let host: Computer
    let terminal: Terminal
    /// Open to its whole words and its change; the feed keeps it, so a
    /// cell that comes again shows it as it was.
    let whole: Bool
    let toggle: () -> Void
    @Environment(\.theme) private var theme
    @ScaledMetric(relativeTo: .body) private var mark = ChatType.mark
    @ChatMetric private var size = ChatType.line

    var body: some View {
        if item.state == "answered", item["of"]?.string == "choose" {
            questions
        } else if item.state == "answered" || item.state == "gone" {
            VStack(alignment: .leading, spacing: 0) {
                Button(action: toggle) {
                    VStack(alignment: .leading, spacing: 0) {
                        line
                        // Why the agent had asked for it stays there: its first lines until this is opened.
                        if let why = ChatAsk.stays(item) {
                            Text(verbatim: ChatVisible.text(ChatWords.shared.lines(why)))
                                .chatFont(size: ChatType.line).lineLimit(whole ? nil : 3)
                                .fixedSize(horizontal: false, vertical: true)
                                .padding(.leading, mark + ChatType.gap).padding(.bottom, ChatType.gap)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).multilineTextAlignment(.leading)
                    .foregroundStyle(Ink.secondary).contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityIdentifier("ask-line-" + item.id)
                // An edit's answer opens to its change, as the step shows it, and a command to all of it.
                if whole, item["diff"]?.string?.isEmpty == false {
                    ChatDiff(item: item, host: host, terminal: terminal).padding(.top, 4).padding(.bottom, ChatType.gap)
                } else if whole, let command {
                    ChatAskedCommand(item: item, words: command, feed: feed).padding(.bottom, ChatType.gap)
                }
            }
        }
    }

    private var device: String { UIDevice.current.userInterfaceIdiom == .pad ? "iPad" : "iPhone" }

    /// What was allowed or not, where the line has only a part of it.
    private var command: String? {
        guard item.state == "answered", item["diff"] == nil, let code = item["code"]?.string else { return nil }
        let whole = code.trimmingCharacters(in: .newlines)
        return item["short"] != nil || whole.contains(where: \.isNewline) ? whole : nil
    }

    /// Each question with its answer behind it, whole.
    private var questions: some View {
        VStack(alignment: .leading, spacing: 0) {
            ForEach(Array(ChatAsk.given(item, said: said, me: me, device: device).enumerated()), id: \.offset) { _, given in
                HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
                    Image(systemName: "checkmark.circle").chatFont(size: 14).foregroundStyle(Ink.done)
                        .frame(width: mark)
                    Text(words(given)).fixedSize(horizontal: false, vertical: true)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .padding(.vertical, 6).frame(minHeight: ChatType.row)
            }
        }
        .foregroundStyle(Ink.secondary)
        .accessibilityElement(children: .combine)
        .accessibilityIdentifier("ask-line-" + item.id)
    }

    /// After more than a line of what was asked the answer has one of its own. Where a link
    /// in either led is of no use any more.
    private func words(_ given: ChatAsk.Given) -> AttributedString {
        func read(_ spans: [MarkdownSpan]) -> AttributedString {
            let plain = spans.map { span in
                var span = span
                span.link = nil
                return span
            }
            return ChatSpans.attributed(plain, theme: theme, size: size)
        }
        let asked = given.asked
        let lines = asked.contains { $0.text.contains("\n") }
        var answer = read(given.answer)
        answer.foregroundColor = .primary
        return read(asked + [MarkdownSpan(lines ? "\n" : "  ")]) + answer
            + read([MarkdownSpan(given.who.map { "\u{a0}· " + $0 } ?? "")])
    }

    private var line: some View {
        HStack(alignment: .firstTextBaseline, spacing: ChatType.gap) {
            let sign = ChatAsk.sign(item)
            Image(systemName: sign).chatFont(size: 14)
                .foregroundStyle(sign == "checkmark.circle" ? Ink.done : Ink.tertiary)
                .frame(width: mark)
            Text(
                verbatim: ChatAsk.line(
                    item, said: said, me: me, device: device)
            )
            .chatFont(size: ChatType.line).lineLimit(whole && command == nil ? nil : 1)
            .frame(maxWidth: .infinity, alignment: .leading)
        }
        .frame(minHeight: ChatType.row)
    }
}

/// What a card had asked to run, under the line it left: a few lines of it, and all at a press.
private struct ChatAskedCommand: View {
    let item: ChatItem
    let words: String
    let feed: ChatFeed
    @Environment(\.chatWidth) private var width
    @ChatMetric private var letter = ChatType.small * 0.6
    private static let inset: CGFloat = 12

    var body: some View {
        let room = min(width > 0 ? width - 2 * Measure.edge : 340, ChatType.measure) - 2 * Self.inset
        ChatRanCommand(item: item, words: words, feed: feed, letters: max(20, Int(room / max(1, letter))))
            .padding(Self.inset).background(Plane.raised, in: .rect(cornerRadius: 12))
    }
}

/// The foot of a followed conversation that ended while the person's words
/// waited: they stay readable as not sent, with Copy, until Show Terminal.
struct ChatEndedUnsent: View {
    let feed: ChatFeed
    let showTerminal: () -> Void
    @State private var copied = false

    var body: some View {
        let unsent = feed.unsent
        VStack(alignment: .leading, spacing: 10) {
            Text(
                unsent.count == 1
                    ? "The conversation ended in its Terminal. Your message was not sent."
                    : "The conversation ended in its Terminal. Your \(unsent.count) messages were not sent."
            )
            .chatFont(size: ChatType.line).fixedSize(horizontal: false, vertical: true)
            HStack(spacing: 12) {
                Button(copied ? "Copied" : unsent.count == 1 ? "Copy It" : "Copy Them", systemImage: "doc.on.doc") {
                    UIPasteboard.general.string = unsent.map(\.text).filter { !$0.isEmpty }.joined(separator: "\n\n")
                    copied = true
                }
                .buttonStyle(PlainAnswer()).accessibilityIdentifier("chat-unsent-copy")
                Spacer(minLength: 0)
                Button("Show Terminal", action: showTerminal)
                    .buttonStyle(.borderedProminent).buttonBorderShape(.capsule).tint(Brand.blue)
                    .accessibilityIdentifier("chat-unsent-terminal")
            }
            .chatFont(size: ChatType.line, weight: .medium)
        }
        .padding(14)
        .background(Ink.failed.opacity(0.08), in: .rect(cornerRadius: 14))
        .accessibilityIdentifier("chat-unsent")
    }
}

/// The foot of a followed conversation that takes no message here: Stop
/// while it works, as one Esc in its Terminal.
struct ChatFollowStop: View {
    let feed: ChatFeed

    var body: some View {
        let working = ["working", "starting", "stopping", "compacting"].contains(feed.state?.phase ?? "")
        if working && feed.state?.can.contains("stop") == true {
            HStack {
                Spacer()
                ChatStop(feed: feed)
            }
        }
    }
}
