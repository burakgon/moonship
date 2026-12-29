import MoonshipBridge
import SwiftUI

/// A chat something was said in already.
struct ChatBegun: LocalizedError {
    var errorDescription: String? { String(localized: "Something was said in it already.") }
}

/// The first message of a chat started with pictures, as the window sends
/// it (`first_message.rs`): once the chat's program is there, over a line
/// of its own, the pictures first in parts, then the words with them.
@MainActor
enum ChatFirstMessage {
    /// How long the chat's program may take to be there: a setup runs in
    /// it first, and an agent can be slow to start.
    static let coming = Duration.seconds(90)

    /// `bridge` is the computer's as it is reached now, nil while it is not:
    /// after a lost connection what had no answer goes again over the next
    /// one, with its key, so that nothing is said twice. It throws where the
    /// chat is not to be had any more. With `first` it goes only where
    /// nothing was said yet.
    static func send(
        _ words: String, files: [Attachment], to terminal: TerminalID, first: Bool = false,
        within coming: Duration = coming, over bridge: @escaping () throws -> Bridge?
    ) async throws {
        let session = ChatSession(
            terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name, last: first ? 100 : 1)
        var over: (any Error)?
        let line = Task {
            var until = ContinuousClock.now + coming
            while !Task.isCancelled {
                do {
                    let bridge = try bridge()
                    // Only a computer that is reached can take too long.
                    if session.ready || bridge == nil { until = .now + coming }
                    if ContinuousClock.now > until { throw ChatFailure.none }
                    over = nil
                    if !session.connected, let bridge {
                        do { try session.connect(bridge) } catch { session.disconnect() }
                    }
                } catch {
                    over = error
                    session.giveUp(error)
                }
                try? await Task.sleep(for: .milliseconds(200))
            }
        }
        defer {
            line.cancel()
            session.disconnect()
        }
        while !session.ready {
            if let over { throw over }
            try await Task.sleep(for: .milliseconds(50))
        }
        // A setup's step and the question of trust stand before any turn.
        guard !first || !session.items.contains(where: { $0.kind == "user" || $0.kind == "turn" || $0.turn != nil })
        else { throw ChatBegun() }
        var ids = [String]()
        for file in files { ids.append(try await session.upload(file)) }
        try await session.request(session.seen(["do": "send", "text": words, "files": ids, "when": "now"]))
    }
}

/// What the chat's own view puts on the plane above the field, by its claim:
/// the connection first, then a card, last the list of what the agent does
/// and what works by itself. The field's own suggestions and its two ways to
/// send stand between them.
enum ChatPlaneLayer: Equatable { case net, card, work }

/// The field at the foot of a chat, in one glass shape: "+" for files and
/// the two shortcuts, the words (one line that grows to five), who answers
/// and how, and send, or Stop while the agent works. Over it the one plane,
/// for the highest of what claims it: the connection, the "/" and "@"
/// suggestions, a card, the two ways to send what is typed while the agent
/// works, its list and what works by itself; nothing where there is none.
struct ChatComposer<Over: View>: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    var focused: FocusState<Bool>.Binding
    /// The chat's own layer of the plane, which `plane` draws.
    let layer: ChatPlaneLayer?
    let plane: Over
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    /// The draft lives with the feed: a card sends it along.
    private var text: String {
        get { feed.draft }
        nonmutating set { feed.draft = newValue }
    }
    private var attached: [Attachment] {
        get { feed.attached }
        nonmutating set { feed.attached = newValue }
    }
    /// Nothing goes while a file for it is read.
    private var waits: Bool { feed.reading > 0 }
    /// Full Access, asked once before it is given.
    @State private var askingFull: ChatAccess.Choice?
    /// The field is in a narrow pane.
    @State private var narrow = false
    /// It is in one that has room for the words beside the controls.
    @State private var wide = false
    @Environment(\.dynamicTypeSize) private var size
    @Environment(\.hasKeys) private var hasKeys
    /// Where the words are written: the arrow pad moves it, and what is said comes there.
    private var selection: TextSelection? {
        get { feed.caret }
        nonmutating set { feed.caret = newValue }
    }
    /// The field was made while the chat had the keyboard already: it goes on
    /// with what is written once it has it.
    @State private var goesOn = false
    /// The four arrow keys, opened from the pad.
    @State private var arrows = false
    /// What is being named where one writes, and the commands that were offered for it.
    @State private var asking = FieldAsking()
    @State private var offers = FieldOffers<Named>()
    /// What else than files an "@" can name, as it was known when that was written.
    @State private var others = FieldOthers()
    /// What the words call by its name is drawn as one thing.
    @State private var pieces = FieldPieces()
    @ScaledMetric(relativeTo: .body) private var letters = ChatType.text
    @Environment(\.openURL) private var openURL
    /// When the round control became Stop, or stopped being it, under the finger.
    @State private var turned: ContinuousClock.Instant?

    init(
        host: Computer, terminal: Terminal, feed: ChatFeed, focused: FocusState<Bool>.Binding,
        layer: ChatPlaneLayer?, @ViewBuilder plane: () -> Over
    ) {
        self.host = host
        self.terminal = terminal
        self.feed = feed
        self.focused = focused
        self.layer = layer
        self.plane = plane()
    }

    private var working: Bool {
        !feed.early && ["working", "starting", "stopping", "compacting"].contains(feed.phase)
    }
    private var empty: Bool { ChatAsk.words(text) == nil && attached.isEmpty && feed.extras.empty }

    /// The agent of the chat, as its marks go by: claude, codex, agy.
    private var agent: String { feed.program(on: host, in: terminal) }

    private var access: ChatAccess? { ChatAccess(feed.state) }

    /// Another letter was written, or the caret went elsewhere.
    private func follow() {
        let place = FieldPlace(text, selection).marked
        let files = feed.paths
        let comes = feed.pathsReader != nil || files == nil && !feed.pathsFailed
        asking.follow(
            text, at: place.isEmpty ? place.lowerBound : nil, isLine: feed.isLine,
            names: ChatSlash.known(feed, on: host)
        ) { comes || files?.any(with: $0) == true || others.any(with: $0) }
    }

    /// What has to be known for the words in the field, however they came
    /// there: the agent's commands where a "/" begins them or one of them,
    /// and the files for each "@" that is written; for those that stand there
    /// already, once.
    private var needs: Character? {
        if asking.now?.sort == .name { return "@" }
        if asking.now != nil || ChatAsk.words(text)?.first == "/" { return "/" }
        let signs = feed.isLine ? [] : FieldNames.signs(in: text)
        if signs.contains("@"), feed.paths == nil, !feed.pathsFailed { return "@" }
        return signs.contains("/") && !feed.commandsRead ? "/" : nil
    }

    /// What commands are offered for, and what they are.
    private struct Named: Equatable {
        let ask: FieldAsk
        let state: ChatState?
        let chat: String?
        let read: Int
    }

    /// The commands after "/", the workspace's files and what else has a name after "@".
    private var suggestions: [FieldSuggestions.Row] {
        guard let ask = asking.now else { return [] }
        if ask.sort == .name {
            // The files stand first: nothing before they are there.
            guard feed.paths != nil || feed.pathsFailed else { return [] }
            return others.rows(feed.files(named: ask.wanted, opened: host.opened), for: ask.wanted)
        }
        let named = Named(ask: ask, state: feed.state, chat: feed.hello?.chat, read: feed.commands.count)
        return offers.rows(for: named) {
            let isWithin = ask.sort == .within
            let all = isWithin ? ChatSlash.within(feed) : ChatSlash.all(feed, agents: feed.commands)
            return ChatSlash.filter(all, ask.typed, about: !isWithin).map {
                .init(name: $0.name, about: $0.about, away: $0.run == .computerOnly)
            }
        }
    }

    /// What there is to say of the files where none can be offered: they are on
    /// their way, or did not come.
    private var filesNote: FieldSuggestions.Note? {
        guard asking.now?.sort == .name else { return nil }
        return feed.pathsReader != nil ? .reading : feed.pathsFailed && feed.paths == nil ? .failed : nil
    }

    /// What the plane shows now, the highest claim first.
    private enum Shown: Equatable { case chat(ChatPlaneLayer), suggestions, ways }

    private var shown: Shown? {
        if layer == .net { return .chat(.net) }
        if !suggestions.isEmpty || filesNote != nil { return .suggestions }
        if layer == .card { return .chat(.card) }
        // A waiting message that is changed only goes back to its place, and a line runs at once.
        if working && !empty && feed.editing == nil && !feed.isLine { return .ways }
        if layer == .work { return .chat(.work) }
        return nil
    }

    /// The field's last control stops the turn: while nothing is typed, and
    /// while the two ways to send stand over the field.
    private var stops: Bool {
        working && (feed.state?.can.contains("stop") ?? true) && (empty || shown == .ways)
    }

    /// A press on the round control was meant for what it does now: it was that already as the
    /// finger set out. A second tap on Send stops nothing, and one on Stop sends nothing.
    private var isMeant: Bool { turned.map { .now - $0 > ChatFeed.turning } ?? true }

    var body: some View {
        VStack(spacing: Measure.gap) {
            switch shown {
            case .chat: plane
            case .suggestions:
                FieldSuggestions(
                    rows: suggestions, note: filesNote, close: { asking.close(in: text) }, choose: choose)
            case .ways: ways.disabled(feed.heldNow != nil)
            case nil: EmptyView()
            }
            notes
            ChatAloudLine(feed: feed)
            if !fleet.sideBar && focused.wrappedValue && arrows { cursorKeys }
            fieldRow.modifier(FormBeside(host: host, terminal: terminal, field: focused))
        }
        .modifier(TalkKey(talk: feed.talk, isOn: talks) { host.spokenNames })
        .animation(.snappy(duration: 0.25), value: shown)
        .onChange(of: focused.wrappedValue) { _, active in if !active { arrows = false } }
        .onChange(of: FieldPlace(text, selection), initial: true) { follow() }
        .onChange(of: [asking.now?.sort == .name, host.conversations.reading]) {
            guard $1[0] else { return }
            if !$0[0] { host.conversations.freshen(on: host) }
            others = FieldOthers(
                on: host, but: terminal.id, root: host.projects.row(for: terminal.id)?.workspace?.root)
        }
        .onChange(of: stops) { turned = .now }
        .modifier(TalkSeen(talk: feed.talk))
        .onAppear {
            #if DEBUG
                // Pictures: -MoonshipTestDraft WORDS writes in the composer, the keyboard up.
                if let words = UserDefaults.standard.string(forKey: "MoonshipTestDraft") {
                    text = words
                    Task {
                        try? await Task.sleep(for: .seconds(1))
                        focused.wrappedValue = true
                    }
                }
            #endif
        }
        .task(id: [needs.map(String.init), feed.hello?.chat]) { if let needs { await load(needs) } }
        .alert(
            Text("Give \(feed.agentName) Full Access?"),
            isPresented: Binding(get: { askingFull != nil }, set: { if !$0 { askingFull = nil } }),
            presenting: askingFull
        ) { choice in
            Button("Give Full Access", role: .destructive) {
                feed.fullAccessAsked = true
                feed.ask(["do": "option", "id": "mode", "value": choice.id])
            }
            Button("Cancel", role: .cancel) {}
        } message: { choice in
            Text(verbatim: ChatAccessSheet.warning(choice))
        }
    }

    /// The ways to send while the agent works: Send Now goes into its turn,
    /// Queue waits for the turn's end. To one that reads no message meanwhile
    /// only the second is there.
    @ViewBuilder private var ways: some View {
        if feed.steers {
            AnswerPair(
                plain: Text("Queue"), main: Text("Send Now"), mainShortcut: key, plainID: "chat-queue",
                mainID: "chat-send", onPlain: { send(after: true) }, onMain: { send(after: false) })
        } else {
            Button {
                send(after: true)
            } label: {
                Text("Queue").frame(maxWidth: .infinity, minHeight: 30)
            }
            .buttonStyle(.borderedProminent).tint(Brand.blue).buttonBorderShape(.capsule)
            .font(.subheadline.weight(.semibold)).keyboardShortcut(key)
            .accessibilityIdentifier("chat-queue")
        }
    }

    /// What sends from a keyboard, also where its Return begins a line.
    private var key: KeyboardShortcut? { hasKeys ? KeyboardShortcut(.return, modifiers: .command) : nil }

    /// Where words in the field came from that were not written for what is
    /// shown now, and what did not go.
    @ViewBuilder private var notes: some View {
        if let note = feed.talk.note { TalkLine(talk: feed.talk, note: note) }
        if let there = feed.unsentThere {
            ChatFieldLine(
                symbol: "apple.terminal", words: there.line, lines: 1, id: "chat-unsent-there",
                press: there.takes ? "Move Here" : "Show Terminal", pressID: "chat-unsent-move"
            ) {
                feed.moveHere()
                if there.takes { goesOnWith() }
            }
        }
        if !feed.taken.gone.isEmpty { ChatTakenLine(feed: feed) }
        if let note = feed.fieldNote {
            Text(ChatWriting.note(note))
                .font(.footnote).foregroundStyle(Ink.waitingText).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("chat-field-note")
        }
        if !feed.writing.aside.isEmpty {
            Text(verbatim: ChatWriting.waits(feed.writing.aside))
                .font(.footnote).foregroundStyle(Ink.secondary).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("chat-files-aside")
        }
        if feed.heldNow != nil { ChatHeldLine(feed: feed) }
        if attached.contains(where: { Attachment.isFilm($0.name) }) {
            Text("A video goes as a file. The agent looks at single pictures of it.")
                .font(.footnote).foregroundStyle(Ink.secondary).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading).accessibilityIdentifier("chat-film-note")
        }
        if let cold = feed.state?.cold, feed.state?.can.contains("shorten") == true, !empty, !working, feed.editing == nil {
            ChatColdLine(feed: feed, cold: cold)
        }
        if !feed.writing.missing.isEmpty {
            Text(verbatim: KeptFile.gone(feed.writing.missing))
                .font(.footnote).foregroundStyle(Ink.waitingText).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("chat-missing-files")
        }
        if let words = feed.problemWithSend.map({ ChatWords.sentences($0) }) {
            if let offer = feed.offer {
                NetLine(
                    .failed, text: Text(verbatim: words), textID: "chat-refused", actionTitle: offer.title,
                    actionID: "chat-offer"
                ) {
                    feed.take(offer)
                    if offer == .update { fleet.openUpdates(of: host) }
                }
            } else {
                Text(verbatim: words).font(.footnote).foregroundStyle(Ink.failed).padding(.horizontal, 4)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
    }

    /// "+", the words, who answers, send or stop: one shape, the files to
    /// go with the words over its row.
    private var fieldRow: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !feed.extras.empty { ChatBeside(feed: feed) }
            if !feed.pastedKeys.isEmpty { ChatPastedKeysRow(feed: feed) }
            if !attached.isEmpty || feed.reading > 0 {
                FieldFiles(files: files, stop: feed.reading > 0 ? { feed.stopReading() } : nil) {
                    feed.sheet = .pasted($0.id)
                }
            }
            ChatFieldRow(sparing: fleet.sideBar, fills: feed.talk.isBusy, over: over) {
                if feed.talk.isBusy { TalkCancel(talk: feed.talk) } else { plus }
                field
                if feed.talk.isBusy {
                    HStack(spacing: 2) {
                        TalkStrip(talk: feed.talk)
                        // While its agent works the ways to send stand over the field, and its stop
                        // is there again once nobody listens.
                        if !working { action }
                    }
                } else {
                    HStack(spacing: 2) {
                        // While the words are written on a narrow screen, the arrow
                        // pad moves where they are written.
                        if !fleet.sideBar && focused.wrappedValue && !arrows { direction }
                        if talks, !talksInMenu { TalkButton(talk: feed.talk) { host.spokenNames } }
                        who
                        action
                    }
                }
                // The words once more, all of them, and as many lines as the
                // field shows at most: unseen, what the row is measured by.
                Group {
                    if let proposed = feed.proposed {
                        ChatProposed.sized(proposed)
                    } else {
                        measure(pieces.sized(text, letters))
                    }
                }
                .hidden().accessibilityHidden(true)
                measure(AttributedString(String(repeating: "\n", count: 4))).hidden().accessibilityHidden(true)
            }
        }
        .animation(.snappy(duration: 0.25), value: over)
        .padding(.horizontal, 4)
        // A tap beside the words and between the buttons is meant for the field, too: of itself it takes
        // one on its lines alone, half of what one sees.
        .background {
            Color.clear.contentShape(.rect).onTapGesture { focused.wrappedValue = true }.accessibilityHidden(true)
        }
        .glassEffect(.regular, in: .rect(cornerRadius: 24))
        .onGeometryChange(for: [Bool].self) {
            [$0.size.width < 280, $0.size.width >= 480]
        } action: {
            (narrow, wide) = ($0[0], $0[1])
        }
    }

    /// Where one writes, and where there is something to read, the words have the whole width and the
    /// controls a line of their own under them: beside those a phone left them a few letters. An empty
    /// field that nobody writes in is one line.
    private var over: Bool {
        !wide && (focused.wrappedValue || !text.isEmpty || feed.proposed != nil || feed.editing != nil || feed.isForCard)
    }

    private func measure(_ words: AttributedString) -> some View {
        Text(words).chatFont(size: ChatType.text).padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
    }

    /// One can talk into it: not where it is a line to run.
    private var talks: Bool { !feed.isLine }
    /// Where the row has no room for the microphone it stands in "+".
    private var talksInMenu: Bool { narrow || size.isAccessibilitySize }

    private var field: some View {
        let name = String(localized: "chat.field", defaultValue: "Message")
        let hints = feed.talk.hint.map { [$0] } ?? (feed.editing == nil ? feed.wanted : [name])
        let proposed = feed.proposed
        // Typed by hand: the conversation's draft follows a moment after.
        return TextField(
            text: Binding(
                get: { feed.draft },
                set: { if $0 != feed.draft { typed($0) } }
            ),
            selection: Binding(
                get: { feed.caret }, set: { feed.caret = pieces.settle($0, in: feed.draft, stands: feed.caret) }),
            prompt: Text(verbatim: ""), axis: .vertical
        ) {
            Text(verbatim: feed.isForCard ? hints[0] : name)
        }
        .accessibilityIdentifier("chat-field")
        .asking(text.isEmpty && proposed == nil ? hints.map { Text(verbatim: $0) } : [])
        .chatFont(size: ChatType.text).lineLimit(1...5).focused(focused)
        .names(pieces, ChatSlash.known(feed, on: host), in: text, leads: leads)
        // A command is no sentence.
        .autocorrectionDisabled(feed.isLine).textInputAutocapitalization(feed.isLine ? .never : .sentences)
        .onKeyPress(phases: [.down, .repeat], action: key)
        // As Return is let go a field of several lines gives the keyboard back: what is written
        // next goes here, too.
        .onSubmit { focused.wrappedValue = true }
        .padding(.vertical, 11)
        .frame(maxWidth: .infinity, maxHeight: proposed == nil ? nil : .infinity, alignment: .topLeading)
        .overlay(alignment: .topLeading) { if let proposed { ChatProposed(words: proposed, take: takeProposed) } }
        .takesOver(proposed != nil, take: takeProposed)
        .onAppear {
            goesOn = terminal.chatKeyboard != nil
            if focused.wrappedValue { goOn() }
        }
        .onChange(of: feed.goesOn) { if $1 { goesOn = true } }
        .onChange(of: focused.wrappedValue) { _, active in if active { goOn() } }
    }

    /// Another letter by hand. A Return in a list goes on with it: not in a line to run.
    private func typed(_ words: String) {
        // By hand the caret goes on from where it stands; the field tells where to.
        let stood = selection
        guard !feed.isLine, let goesOn = FieldTyping.goesOn(from: text, to: words) else {
            return pieces.change(text, to: words) { words, caret in
                feed.change(to: words)
                selection = caret.map { TextSelection(caret: $0, in: text) } ?? stood
            }
        }
        feed.change(to: goesOn.words)
        selection = text == goesOn.words ? goesOn.caret : stood
    }

    /// What a press on something that the words name opens.
    private func leads(to what: FieldOpens) -> (() -> Void)? {
        switch what {
        case .file(let link): link.url.map { url in { openURL(url) } }
        case .talk(let talk): fleet.way(to: talk, from: host)
        }
    }

    /// What is proposed stands in the field, to be sent or written on.
    private func takeProposed() {
        guard let words = feed.proposed else { return }
        feed.write(words)
        goesOnWith()
    }

    /// The field has words that were not typed there: it goes on at their end.
    private func goesOnWith() {
        goesOn = true
        if focused.wrappedValue { goOn() } else { focused.wrappedValue = true }
    }

    /// Made anew as the Duo folds, or as new work is left, or given words by
    /// a page, the field has its caret after the first letter, and what is
    /// typed next would go in there: it goes to the end of the words. It is
    /// taken away from there first, because one the field believes to have
    /// already is not set; and not once a page has put the keyboard down,
    /// which would bring it up.
    private func goOn() {
        guard goesOn else { return }
        goesOn = false
        selection = TextSelection(insertionPoint: text.startIndex)
        Task {
            try? await Task.sleep(for: .milliseconds(50))
            if focused.wrappedValue { selection = TextSelection(insertionPoint: text.endIndex) }
        }
    }

    /// A key of a keyboard of keys, as in the window: Return sends, and with Shift or Option it
    /// begins a line; Esc closes what is offered, puts a waiting message back, and in an empty field
    /// stops the turn; ↑ in an empty one brings back what was said last. The keyboard on the screen
    /// makes no such press: its Return is a line.
    private func key(_ press: KeyPress) -> KeyPress.Result {
        let field = UIResponder.first as? any UITextInput
        // What an input method composes is its own.
        guard field?.markedTextRange == nil else { return .ignored }
        let isHeld = press.phase == .repeat
        let with = press.modifiers.intersection([.shift, .option, .control, .command])
        if press.key == .return, with == .shift || with == .option {
            // Of itself such a field begins one for Option alone.
            field?.insertText("\n")
            return .handled
        }
        guard with.isEmpty else { return .ignored }
        switch press.key {
        case .return:
            // Held down it goes once.
            if !isHeld { enter() }
        case .upArrow:
            guard text.isEmpty, feed.editing == nil,
                let said = feed.items.last(where: { $0.kind == "user" && $0.sender == nil && !$0.blank })
            else { return .ignored }
            feed.write(said.text)
            goesOnWith()
        case .tab, .rightArrow, .space:
            // As in the agent's own prompt; no message begins with a space.
            guard feed.proposed != nil else { return .ignored }
            takeProposed()
        case .escape:
            if feed.talk.isBusy {
                feed.talk.drop()
            } else if asking.now != nil, shown == .suggestions {
                asking.close(in: text)
            } else if feed.editing != nil {
                feed.putBack()
            } else if stops, empty, layer != .card {
                if !isHeld { feed.stop() }
            } else {
                return .ignored
            }
        default: return .ignored
        }
        return .handled
    }

    /// Return: what the field holds goes, while the agent works into its turn where it reads
    /// messages meanwhile. With nothing in it, it is the answer to a question that has one.
    private func enter() {
        guard empty else { return send(after: shown == .ways && !feed.steers) }
        if let card = feed.taking, card["of"]?.string == "choose", feed.stood == feed.stand(card), feed.answers(card) {
            feed.finish(card)
        } else if feed.talk.isBusy {
            send(after: shown == .ways && !feed.steers)
        }
    }

    private var direction: some View {
        DirectionKey(terminal: terminal, session: 0, height: 44, moveCursor: moveCursor) { arrows = true }
            .frame(height: Measure.target)
    }

    private var cursorKeys: some View {
        HStack(spacing: 4) {
            ForEach(DirectionKey.Way.allCases, id: \.self) { way in
                Button { moveCursor(way) } label: {
                    Image(systemName: "arrow." + way.name).frame(maxWidth: .infinity, minHeight: 44)
                        .background(Ink.chip, in: .rect(cornerRadius: 10))
                }
                .buttonRepeatBehavior(.enabled)
            }
            Button("Close", systemImage: "xmark") { arrows = false }
                .labelStyle(.iconOnly).frame(width: 44, height: 44)
        }
        .buttonStyle(.plain)
    }

    private func moveCursor(_ way: DirectionKey.Way) {
        guard focused.wrappedValue else { return }
        let words = text
        var point = words.endIndex
        if case .selection(let range) = selection?.indices {
            point = way == .left || way == .up ? range.lowerBound : range.upperBound
            guard point >= words.startIndex && point <= words.endIndex else {
                selection = TextSelection(insertionPoint: words.endIndex)
                return
            }
            if !range.isEmpty && !way.vertical {
                selection = TextSelection(insertionPoint: point)
                return
            }
        }
        switch way {
        case .left: if point > words.startIndex { point = words.index(before: point) }
        case .right: if point < words.endIndex { point = words.index(after: point) }
        case .up, .down:
            let above = words[..<point].lastIndex(where: \.isNewline)
            let start = above.map { words.index(after: $0) } ?? words.startIndex
            let column = words.distance(from: start, to: point)
            if way == .up {
                let end = above ?? words.startIndex
                let previous = words[..<end].lastIndex(where: \.isNewline).map { words.index(after: $0) } ?? words.startIndex
                point = words.index(previous, offsetBy: column, limitedBy: end) ?? end
            } else {
                let next = words[point...].firstIndex(where: \.isNewline).map { words.index(after: $0) } ?? words.endIndex
                let end = words[next...].firstIndex(where: \.isNewline) ?? words.endIndex
                point = words.index(next, offsetBy: column, limitedBy: end) ?? end
            }
        }
        selection = TextSelection(insertionPoint: point)
    }

    /// Ekle: what goes with the words, then the two shortcuts, "/" and "@".
    private var plus: some View {
        AddFiles(target: feed.target) {
            Section {
                Button("Command", systemImage: "command") { start("/") }
                Button("Mention a File", systemImage: "at") { start("@") }
            }
            if talks, talksInMenu {
                Button("Talk Instead of Typing", systemImage: "mic") { fleet.talk(feed.talk, names: host.spokenNames) }
            }
        }
        .accessibilityIdentifier("chat-attach")
    }

    private var files: Binding<[Attachment]> { Binding(get: { feed.attached }, set: { feed.attached = $0 }) }

    /// A command begins the field; a file is named where one writes.
    private func start(_ mark: String) {
        var at = 0
        if mark == "@" { at = FieldPlace(text, selection).marked.upperBound }
        let before = Array(text.utf16).words(0..<at)
        let words = before.last.map { $0.isWhitespace ? mark : " " + mark } ?? mark
        put(FieldEdit(cut: at..<at, words: words, caret: at + words.utf16.count))
        focused.wrappedValue = true
    }

    /// Another part of the words, and one writes on behind it.
    private func put(_ edit: FieldEdit) {
        feed.write(edit.applied(to: text))
        selection = TextSelection(caret: edit.caret, in: text)
    }

    /// The mode in one word, beside the agent's mark: "Plan" while it plans
    /// first, else what it may do unasked; a chat of before, by its own name.
    private var modeWord: String? {
        if let access {
            if access.plan?.on == true { return String(localized: "Plan", comment: "A chat's mode in one word") }
            return access.current.map(ChatAccess.word)
        }
        return ChatStart.option(feed.state, "mode").flatMap { $0["shown"]?.string ?? $0["value"]?.string }
            .flatMap { ChatModeWord.short($0) }
    }

    /// Who answers and how: the agent's mark and the mode's word; where that
    /// has no room, in a narrow pane and in the largest type, the mark
    /// alone. Its menu holds the mode, the model, and what the agent may do.
    private var who: some View {
        let word = modeWord
        let shownWord = focused.wrappedValue && !over || narrow || size.isAccessibilitySize ? nil : word
        let model = ChatStart.option(feed.state, "model")
        let shownModel = model.flatMap { $0["shown"]?.string ?? $0["value"]?.string }.map(ChatWords.local)
        let account = feed.account(on: host, in: terminal)
        let profile = host.agentProfiles?.first { $0.id == account }
        let full = feed.state?.context.flatMap { ChatCount.nearlyFull(used: $0.used, of: $0.of) }
        let nearly = full.map { _ in String(localized: "The conversation is nearly full") }
        let menu = WhoMenu(
            feed: feed, agent: agent, word: shownWord, access: access, options: feed.state?["options"]?.array ?? [],
            full: full, compacts: feed.state?.can.contains("compact") == true,
            account: profile.map { ChatAccount($0, on: host) }, asksFull: { askingFull = $0 })
        return menu.equatable()
            .modifier(ChatPlanRead(host: host, feed: feed, account: profile?.id))
            .accessibilityLabel(Text(verbatim: profile?.title ?? AgentName.title(agent)))
            .accessibilityValue(Text(verbatim: [shownModel, word, nearly].compactMap { $0 }.joined(separator: ", ")))
            .accessibilityIdentifier("chat-model")
    }

    /// There is something to send, or it is being said.
    private var sends: Bool { !empty || feed.talk.isBusy && !feed.talk.sends }

    /// Send, blue once there is something to send, or Run for a line; Stop
    /// while the agent works and nothing is typed, and while the two ways to
    /// send stand over the field.
    @ViewBuilder private var action: some View {
        if stops, !feed.talk.isBusy {
            ChatStop(feed: feed) { isMeant }
        } else if shown != .ways {
            Button {
                if isMeant { send(after: false) }
            } label: {
                ChatRound(
                    symbol: feed.isLine ? "play.fill" : "arrow.up", ink: sends ? Color.white : Color.secondary,
                    ground: sends ? AnyShapeStyle(Brand.blue) : AnyShapeStyle(Plane.field))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(
                feed.isLine ? Text("Run") : feed.state?.cold?.first == true ? Text("Compact and Send") : Text("Send"))
            .accessibilityIdentifier("chat-send")
            .background {
                // A key is always meant. With nothing to send it is a card's, for its Allow.
                if sends, let key {
                    Button("") { send(after: false) }.keyboardShortcut(key).opacity(0).accessibilityHidden(true)
                }
            }
            .disabled(!sends && !waits || feed.heldNow != nil)
        }
    }

    /// One of what is offered: a file goes into the field after its "@", and
    /// a command does its thing or goes there too.
    private func choose(_ row: FieldSuggestions.Row) {
        guard let ask = asking.now else { return }
        if let words = row.puts ?? (row.isFile ? FieldNames.at(row.name) : nil) {
            return put(ask.put(words, in: text))
        }
        let slash = ChatSlash.all(feed, agents: feed.commands).first { $0.name == row.name }
        let without = ask.put("", in: text)
        // With words behind it a command of the chat's own is begun, and not done yet.
        let isBegun = ask.sort == .command && ChatAsk.words(without.applied(to: text)) != nil
        guard let slash, slash.run != .words, !isBegun else { return put(ask.put(row.name, in: text)) }
        guard ask.sort == .within else { return choose(slash) }
        // Within a message it is done at once, and the message stays without its word.
        if slash.run.acts, !feed.acts() { return }
        put(without)
        run(slash)
    }

    private func load(_ mark: Character) async {
        if mark == "/" {
            await feed.readCommands()
        } else if let bridge = host.bridge, let hello = feed.hello {
            let reader = UUID()
            (feed.pathsReader, feed.pathsFailed) = (reader, false)
            defer { if feed.pathsReader == reader { feed.pathsReader = nil } }
            // Anew for each: the agent makes files meanwhile. What is known
            // is offered until then, and where the list does not come.
            guard let found = try? await bridge.projectFiles(terminal: terminal.id, in: hello.folder) else {
                if feed.pathsReader == reader { feed.pathsFailed = !Task.isCancelled }
                return
            }
            var paths = found.paths
            // Then those of the project's other repositories, each by its
            // path from the folder the agent works in. Until they are here
            // its own are offered, or what was offered before.
            let all = host.repositories(of: terminal)
            let home = all.first { SourceFile.same($0.folder, found.root) }
            let others = all.filter { !$0.isMissing && !SourceFile.same($0.folder, found.root) }
            if others.isEmpty || feed.paths == nil {
                let own = await ChatFiles.of(paths)
                if feed.hello?.chat == hello.chat { feed.paths = own }
            }
            for one in others {
                guard let more = try? await bridge.projectFiles(of: one.id) else { continue }
                paths += more.paths.map { one.path($0, from: home) }
            }
            guard !others.isEmpty else { return }
            let named = await ChatFiles.of(paths)
            if feed.hello?.chat == hello.chat { feed.paths = named }
        }
    }

    /// A command of the list chosen: the chat's own does its thing; the
    /// agent's goes into the field to be sent. Words after one of the chat's
    /// are for it where it takes any, and stay in the field else.
    private func choose(_ slash: ChatSlash, words: String = "", after: Bool = true) {
        // What would act on the conversation stays in the field where it cannot now.
        if slash.run.acts, !feed.acts() { return }
        text = run(slash, words: words, after: after)
        feed.typed()
    }

    /// What of the words it has no use for.
    @discardableResult private func run(_ slash: ChatSlash, words: String = "", after: Bool = true) -> String {
        var words = words
        switch slash.run {
        case .words: break
        case .panel(let which): feed.sheet = .panel(which)
        case .clear: feed.ask(["do": "clear"])
        case .compact where words.isEmpty: feed.ask(["do": "compact"])
        case .compact:
            feed.send(ChatOutbox.Entry(key: UUID().uuidString, text: words, when: "after", compacts: true))
            words = ""
        case .plan where words.isEmpty:
            if let plan = access?.plan { feed.ask(["do": "option", "id": "mode", "value": plan.on ? plan.back : plan.id]) }
        case .plan:
            guard let plan = access?.plan else { break }
            feed.send(
                ChatOutbox.Entry(
                    key: UUID().uuidString, text: words, when: after ? "after" : "now", plan: plan.on ? nil : plan.id))
            words = ""
        case .model: feed.sheet = .model
        case .fork:
            if let at = feed.lastWholeTurn,
                let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: nil)
            {
                host.openAgent(words: words)
            } else {
                feed.problemWithSend = String(localized: "Available after the first answer.")
            }
        case .side:
            if let why = feed.openSide(words, on: host, in: terminal) { feed.problemWithSend = why } else { words = "" }
        case .changes: fleet.open(.changes, of: terminal.id, on: host)
        case .computerOnly: break
        }
        return words
    }

    private func send(after asked: Bool) {
        // What is being said comes first, to its last word.
        guard !feed.talk.isBusy else { return feed.sendSaid { send(after: asked) } }
        // Its files are still read: it goes by itself once they are here. A line and a change of one do not wait so.
        if waits {
            guard feed.editing == nil, !feed.isLine, let chat = terminal.conversation else { return }
            return feed.hold(after: asked || feed.asked != nil, chat: chat)
        }
        // Queued, more is written mostly, and the keyboard stays.
        feed.sentOff = asked ? nil : .now
        if feed.isLine { return feed.runLine() }
        // Sent: the field's note of a question's words goes with them.
        feed.fieldNote = nil
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        // A waiting message changed in the field goes back to its place.
        if feed.editing != nil {
            guard !words.isEmpty else { return }
            feed.saveChange(words)
            feed.sayDraft()
            return
        }
        // Over a card, what is no answer to it waits its turn.
        let after = asked || feed.asked != nil
        if attached.isEmpty, feed.extras.empty, let (slash, rest) = ChatSlash.typed(words, feed: feed) {
            choose(slash, words: rest, after: after)
            return
        }
        // The words stay: they may be meant as they are, with more to them.
        if attached.isEmpty, feed.extras.empty, let none = ChatSlash.none(words, feed: feed) {
            feed.problemWithSend = none
            return
        }
        // Words begun under a card are its answer: an approval's no, as its
        // Don't Allow gives them, or a question's, as its Answer does. One of
        // the agent's own commands is no such no, and waits its turn.
        if feed.answerWithField() { return }
        guard let chat = terminal.conversation else { return }
        // It goes on elsewhere: that one does not hear of what is said here.
        if feed.asksWhere(after: after) { return feed.sentOff = nil }
        feed.sendField(after: after, chat: chat)
    }
}

/// The round control at the field's end, 34 points in a touch of 40 by 44.
struct ChatRound: View {
    let symbol: String
    let ink: Color
    let ground: AnyShapeStyle

    var body: some View {
        Image(systemName: symbol).font(.subheadline.weight(.bold)).foregroundStyle(ink)
            .frame(width: 34, height: 34)
            .background(ground, in: .circle)
            .frame(width: 40, height: Measure.target)
            .contentShape(.rect)
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }
}

/// The camera, for a picture to send.
struct ChatCamera: UIViewControllerRepresentable {
    let taken: (UIImage) -> Void

    final class Coordinator: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
        let taken: (UIImage) -> Void
        init(_ taken: @escaping (UIImage) -> Void) { self.taken = taken }
        func imagePickerController(
            _ picker: UIImagePickerController,
            didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]
        ) {
            if let image = info[.originalImage] as? UIImage { taken(image) }
            picker.dismiss(animated: true)
        }
        func imagePickerControllerDidCancel(_ picker: UIImagePickerController) { picker.dismiss(animated: true) }
    }

    func makeCoordinator() -> Coordinator { Coordinator(taken) }
    func makeUIViewController(context: Context) -> UIImagePickerController {
        let picker = UIImagePickerController()
        picker.sourceType = .camera
        picker.delegate = context.coordinator
        return picker
    }
    func updateUIViewController(_ picker: UIImagePickerController, context: Context) {}
}

/// The agent's mark with its menu: that the conversation is nearly full, the
/// mode, the model and all else the agent lets one choose, and what it may do.
/// An amber dot on the mark says the first. It is made anew only where one of
/// these is another: the agent writes meanwhile, and where an open menu is made
/// anew under a finger, that press is lost.
private struct WhoMenu: View, Equatable {
    let feed: ChatFeed
    let agent: String
    /// The mode in one word, where that has room beside the mark.
    let word: String?
    let access: ChatAccess?
    /// The chat's own, the mode among them.
    let options: [ChatValue]
    /// How full the conversation is, once it nearly is: "812K of 1M tokens · 81%".
    let full: String?
    let compacts: Bool
    /// The account it answers with, and what its plan has left.
    let account: ChatAccount?
    /// Full Access is asked once before it is given.
    let asksFull: (ChatAccess.Choice) -> Void

    nonisolated static func == (a: Self, b: Self) -> Bool {
        a.feed === b.feed && a.agent == b.agent && a.word == b.word && a.access == b.access && a.options == b.options
            // Its count goes up with every step: its last percent alone is worth a new menu.
            && a.full?.suffix(4) == b.full?.suffix(4) && a.compacts == b.compacts && a.account == b.account
    }

    private var mode: ChatValue? { options.first { $0["id"]?.string == "mode" } }

    var body: some View {
        Menu {
            rows
        } label: {
            ViewThatFits(in: .horizontal) {
                if let word { mark(word) }
                mark(nil)
            }
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
    }

    private func mark(_ word: String?) -> some View {
        HStack(spacing: 5) {
            AgentTile(agent: agent, size: 22, bare: true)
                .overlay(alignment: .topTrailing) {
                    if full != nil { Circle().fill(Ink.waiting).frame(width: 7, height: 7).offset(x: 2, y: -2) }
                }
            if let word {
                Text(verbatim: word).font(.footnote.weight(.medium)).foregroundStyle(Ink.secondary)
                    .lineLimit(1).fixedSize()
            }
        }
        .padding(.horizontal, word == nil ? 0 : 10)
        .frame(minWidth: 34, minHeight: 34)
        .background(Plane.field, in: .capsule)
        .padding(.horizontal, 3).frame(height: Measure.target)
        .contentShape(.rect)
    }

    @ViewBuilder private var rows: some View {
        if let account { Section { ChatAccountItem(account: account, feed: feed) } }
        if let full {
            Section {
                Button {
                    feed.ask(["do": "compact"])
                } label: {
                    Text(compacts ? "Compact" : "The conversation is nearly full")
                    Text(verbatim: full)
                }
                .disabled(!compacts)
                .accessibilityIdentifier("chat-nearly-full")
            } header: {
                if compacts { Text("The conversation is nearly full") }
            }
        }
        if let access {
            modes(access.items, modeChoice(access), locked: access.locked, why: access.why)
        } else if let mode {
            if !ChatStart.choices(mode).isEmpty {
                modes(
                    ChatStart.choices(mode), optionChoice("mode", mode), locked: ChatStart.locked(mode),
                    why: ChatStart.why(mode))
            } else if let why = ChatStart.why(mode) {
                shut(String(localized: "Mode"), why)
            }
        }
        ForEach(options.indices.filter { options[$0]["id"]?.string != "mode" }, id: \.self) { at in
            let option = options[at]
            let id = option["id"]?.string ?? ""
            let name = option["name"]?.string.map(ChatWords.local) ?? id
            let choices = ChatStart.choices(option)
            if let why = ChatStart.why(option) {
                shut(name, why)
            } else if ChatStart.locked(option), !choices.isEmpty {
                shut(name, ChatStart.shown(option))
            } else if !choices.isEmpty {
                Menu {
                    ChoiceItems(choices: choices, selection: optionChoice(id, option))
                } label: {
                    Text(verbatim: name)
                    Text(verbatim: ChatStart.shown(option))
                }
            }
        }
        if access != nil {
            Button("What It May Do…", systemImage: "hand.raised") { feed.sheet = .access }
        }
    }

    /// An option none of whose choices can be made now, and why, or the one
    /// in force: a menu in a menu stays bright, whatever is said of it.
    private func shut(_ name: String, _ words: String) -> some View {
        Button {
        } label: {
            Text(verbatim: name)
            Text(verbatim: words)
        }
        .disabled(true)
    }

    /// The modes in the menu; over them why none can be chosen now.
    private func modes(
        _ choices: [MenuChoice], _ selection: Binding<String>, locked: Bool, why: String?
    ) -> some View {
        Section {
            ChoiceItems(choices: choices, selection: selection).disabled(locked)
        } header: {
            if let why { Text(verbatim: why) }
        }
    }

    /// The mode chosen in the menu: Plan as one of them, Full Access asked
    /// once before it is given.
    private func modeChoice(_ access: ChatAccess) -> Binding<String> {
        Binding(
            get: {
                if let plan = access.plan, plan.on { return plan.id }
                return access.choices.first { $0.kind == access.current }?.id ?? ""
            },
            set: { value in
                if let plan = access.plan, value == plan.id {
                    feed.ask(["do": "option", "id": "mode", "value": plan.id])
                    return
                }
                guard let choice = access.choices.first(where: { $0.id == value }) else { return }
                if choice.kind == "full" && choice.kind != access.current && !feed.fullAccessAsked {
                    asksFull(choice)
                } else {
                    feed.ask(["do": "option", "id": "mode", "value": choice.id])
                }
            })
    }

    /// A choice of the chat's own option goes to the chat at once; the menu
    /// shows it once the chat says so.
    private func optionChoice(_ id: String, _ option: ChatValue) -> Binding<String> {
        Binding(
            get: { option["value"]?.string ?? "" },
            set: { value in
                guard !ChatStart.locked(option) else { return }
                feed.ask(["do": "option", "id": id, "value": value])
            })
    }
}
