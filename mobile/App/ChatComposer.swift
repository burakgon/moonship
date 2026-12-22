import MoonshipBridge
import SwiftUI
import UniformTypeIdentifiers

/// Messages written without a connection: kept on this phone with their
/// keys until the chat has taken them, and sent once.
enum ChatOutbox {
    struct Entry: Codable, Identifiable, Equatable {
        let key: String
        let text: String
        let files: [String]
        let when: String
        var id: String { key }
    }

    private static func name(_ chat: String) -> String { "chat-outbox-" + chat }

    static func entries(_ chat: String) -> [Entry] {
        guard let data = UserDefaults.standard.data(forKey: name(chat)) else { return [] }
        return (try? JSONDecoder().decode([Entry].self, from: data)) ?? []
    }

    static func save(_ entries: [Entry], _ chat: String) {
        UserDefaults.standard.set(try? JSONEncoder().encode(entries), forKey: name(chat))
    }
}

extension ChatFeed {
    /// Sends with a key kept until the chat answers: after a lost connection
    /// or a restart of the app it goes again with the same key, so it is
    /// taken once.
    func send(_ text: String, files: [String] = [], after: Bool, chat: String) {
        let entry = ChatOutbox.Entry(key: UUID().uuidString, text: text, files: files, when: after ? "after" : "now")
        ChatOutbox.save(ChatOutbox.entries(chat) + [entry], chat)
        outbox = ChatOutbox.entries(chat)
        deliver(entry, chat: chat)
    }

    func deliver(_ entry: ChatOutbox.Entry, chat: String) {
        Task {
            do {
                try await session.request(
                    ["do": "send", "text": entry.text, "files": entry.files, "when": entry.when], key: entry.key)
            } catch ChatFailure.refused(let words) {
                problemWithSend = words
                // Words that did not go are where they were written.
                draft = draft.isEmpty ? entry.text : entry.text + "\n\n" + draft
            } catch { return }
            ChatOutbox.save(ChatOutbox.entries(chat).filter { $0.key != entry.key }, chat)
            outbox = ChatOutbox.entries(chat)
        }
    }

    /// After the app started again: what waited goes, with its keys. Once
    /// for the tab; what is written later goes by itself.
    func resume(chat: String) {
        guard !resumed else { return }
        resumed = true
        outbox = ChatOutbox.entries(chat)
        for entry in outbox { deliver(entry, chat: chat) }
    }

    /// A file for a message: its bytes in parts under 3 MB, then its id.
    func upload(_ attachment: Attachment) async throws -> String { try await session.upload(attachment) }

    /// Words and files that did not reach the chat, in its field again:
    /// over what was written there since.
    func writeAgain(_ words: String, files: [Attachment], chat: String) {
        let kept = draft.isEmpty ? UserDefaults.standard.string(forKey: "chat-draft-" + chat) ?? "" : draft
        draft = [words, kept].filter { !$0.isEmpty }.joined(separator: "\n\n")
        attached = files + attached
        // The field reads it from here when the chat comes in front.
        UserDefaults.standard.set(draft, forKey: "chat-draft-" + chat)
        typed()
    }
}

extension ChatSession {
    /// A file for a message: its bytes in parts under 3 MB, then its id.
    func upload(_ attachment: Attachment) async throws -> String {
        let type = UTType(filenameExtension: (attachment.name as NSString).pathExtension)?.preferredMIMEType
        let answer = try await request([
            "do": "file", "name": attachment.name, "type": type ?? "application/octet-stream",
            "bytes": attachment.bytes.count,
        ])
        guard let id = answer["file"]?.string else { throw ChatFailure.malformed }
        var offset = 0
        while offset < attachment.bytes.count {
            let end = min(attachment.bytes.count, offset + (2 << 20))
            try await request([
                "do": "part", "file": id, "data": attachment.bytes[offset..<end].base64EncodedString(),
            ])
            offset = end
        }
        return id
    }
}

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
        try await session.request(["do": "send", "text": words, "files": ids, "when": "now"])
    }
}

/// What the chat's own view puts on the plane above the field, by its claim:
/// the connection first, then a card, last the step the agent is on. The
/// field's own suggestions and its two ways to send stand between them.
enum ChatPlaneLayer: Equatable { case net, card, step }

/// The field at the foot of a chat, in one glass shape: "+" for files and
/// the two shortcuts, the words (one line that grows to five), who answers
/// and how, and send, or Stop while the agent works. Over it the one plane,
/// for the highest of what claims it: the connection, the "/" and "@"
/// suggestions, a card, the two ways to send what is typed while the agent
/// works, the step it is on; nothing while it is idle.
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
    @ScaledMetric(relativeTo: .subheadline) private var suggestionRow: CGFloat = 40
    /// The draft lives with the feed: a card sends it along.
    private var text: String {
        get { feed.draft }
        nonmutating set { feed.draft = newValue }
    }
    private var attached: [Attachment] {
        get { feed.attached }
        nonmutating set { feed.attached = newValue }
    }
    @State private var sending = false
    /// Nothing goes while a message does, or while a file for it is read.
    private var waits: Bool { sending || feed.reading > 0 }
    /// The model and effort, from "/model": the third form of the picker.
    @State private var startsWith = false
    @State private var commands: [(name: String, about: String, hint: String)] = []
    @State private var paths: [String]?
    /// Full Access, asked once before it is given.
    @State private var askingFull: ChatAccess.Choice?
    /// The field is in a narrow pane.
    @State private var narrow = false
    @Environment(\.dynamicTypeSize) private var size
    /// Where the words are written: the arrow pad moves it.
    @State private var selection: TextSelection?
    /// The field was made while the chat had the keyboard already: it goes on
    /// with what is written once it has it.
    @State private var goesOn = false
    /// The four arrow keys, opened from the pad.
    @State private var arrows = false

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

    private var chat: String { terminal.conversation ?? "" }
    private var working: Bool { ["working", "starting", "stopping", "compacting"].contains(feed.state?.phase ?? "") }
    private var empty: Bool { text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && attached.isEmpty }

    /// The agent of the chat, as its marks go by: claude, codex, agy.
    private var agent: String {
        host.facts[terminal.id].flatMap(AgentName.maker)?.program ?? ChatStart.agent(feed.hello?.agent ?? "")
    }

    /// The account the chat runs in, for the model's sheet.
    private var account: String { ChatStart.account(host.layout.profiles[terminal.id], agent: agent) }

    private var access: ChatAccess? { ChatAccess(feed.state) }

    /// The word being written, when it is a "/" command or an "@" file.
    private var asking: (mark: Character, query: String)? {
        let word = text.split(separator: " ", omittingEmptySubsequences: false).last.map(String.init) ?? ""
        guard let first = word.first, first == "/" || first == "@" else { return nil }
        if first == "/" && text != word { return nil }
        return (first, String(word.dropFirst()).lowercased())
    }

    /// One row of the suggestions: a command, or a file of the workspace.
    private struct Suggestion: Hashable {
        let name: String
        let about: String
        /// A command of the computer alone: shown dimmed, and does nothing here.
        let away: Bool
    }

    private var suggestions: [Suggestion] {
        guard let asking else { return [] }
        if asking.mark == "/" {
            return ChatSlash.filter(ChatSlash.all(feed, agents: commands), asking.query).prefix(60).map {
                Suggestion(name: $0.name, about: $0.about, away: $0.run == .computerOnly)
            }
        }
        return (paths ?? []).filter { asking.query.isEmpty || $0.lowercased().contains(asking.query) }.prefix(40)
            .map { Suggestion(name: $0, about: "", away: false) }
    }

    /// What the plane shows now, the highest claim first.
    private enum Shown: Equatable { case chat(ChatPlaneLayer), suggestions, pair }

    private var shown: Shown? {
        if layer == .net { return .chat(.net) }
        if !suggestions.isEmpty { return .suggestions }
        if layer == .card { return .chat(.card) }
        if working && !empty { return .pair }
        if layer == .step { return .chat(.step) }
        return nil
    }

    /// The field's last control stops the turn: while nothing is typed, and
    /// while the two ways to send stand over the field.
    private var stops: Bool {
        working && (feed.state?.can.contains("stop") ?? true) && (empty || shown == .pair)
    }

    var body: some View {
        VStack(spacing: Measure.gap) {
            switch shown {
            case .chat: plane
            case .suggestions: suggestionList
            case .pair:
                // While the agent works (0.31): Send Now goes into its turn,
                // Queue waits for the turn's end.
                AnswerPair(
                    plain: Text("Send Now"), main: Text("Queue"), mainEnabled: !waits,
                    plainID: "chat-send-now", mainID: "chat-send",
                    onPlain: { send(after: false) }, onMain: { send(after: true) }
                )
                .disabled(waits)
            case nil: EmptyView()
            }
            notes
            if !fleet.sideBar && focused.wrappedValue && arrows { cursorKeys }
            fieldRow.modifier(FormBeside(host: host, terminal: terminal, field: focused))
        }
        .animation(.snappy(duration: 0.25), value: shown)
        .onChange(of: focused.wrappedValue) { _, active in if !active { arrows = false } }
        .onAppear {
            text = UserDefaults.standard.string(forKey: "chat-draft-" + chat) ?? ""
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
        .onChange(of: text) {
            #if DEBUG
                // A picture's words are not the chat's own draft: they would stay for the next one.
                if UserDefaults.standard.string(forKey: "MoonshipTestDraft") != nil { return }
            #endif
            UserDefaults.standard.set(text, forKey: "chat-draft-" + chat)
        }
        .task(id: asking.map { String($0.mark) }) {
            if let mark = asking?.mark { await load(mark) }
        }
        .sheet(isPresented: $startsWith) {
            ChatStartsWith(host: host, feed: feed, agent: agent, account: account)
        }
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

    /// A question's words that went, put back in the field, and what did not go.
    @ViewBuilder private var notes: some View {
        if feed.fieldNote == QuestionBook.moved {
            // Words of a question that went, put in the field (0.31).
            Text("The question went before it was answered: what you wrote for it is in the field.")
                .font(.footnote).foregroundStyle(Ink.waitingText).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityIdentifier("chat-field-note")
        }
        if let words = feed.problemWithSend {
            Text(verbatim: ChatWords.local(words)).font(.footnote).foregroundStyle(Ink.failed).padding(.horizontal, 4)
                .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    /// "+", the words, who answers, send or stop: one shape, the files to
    /// go with the words over its row.
    private var fieldRow: some View {
        VStack(alignment: .leading, spacing: 0) {
            if !attached.isEmpty || feed.reading > 0 {
                FieldFiles(files: files, stop: feed.reading > 0 ? { feed.stopReading() } : nil)
            }
            ChatFieldRow(sparing: fleet.sideBar) {
                plus
                field
                HStack(spacing: 2) {
                    // While the words are written on a narrow screen, the arrow
                    // pad moves where they are written.
                    if !fleet.sideBar && focused.wrappedValue && !arrows { direction }
                    who
                    action
                }
                // The words once more, all of them, and as many lines as the
                // field shows at most: unseen, what the row is measured by.
                ForEach([text + "\u{200B}", String(repeating: "\n", count: 4)], id: \.self) { words in
                    Text(verbatim: words).chatFont(size: ChatType.text)
                        .padding(.vertical, 11).frame(maxWidth: .infinity, alignment: .leading)
                        .hidden().accessibilityHidden(true)
                }
            }
        }
        .padding(.horizontal, 4)
        .glassEffect(.regular, in: .rect(cornerRadius: 24))
        .onGeometryChange(for: Bool.self) {
            $0.size.width < 280
        } action: {
            narrow = $0
        }
    }

    private var field: some View {
        // Typed by hand: the conversation's draft follows a moment after.
        TextField(
            // Words begun under an approval are its no, with what to do instead.
            ChatAsk.no(feed.asked) != nil && attached.isEmpty && feed.extras.empty
                ? String(localized: "Or what should it do?")
                : String(localized: "chat.field", defaultValue: "Message"),
            text: Binding(
                get: { feed.draft },
                set: { if $0 != feed.draft { feed.write($0) } }
            ), selection: $selection, axis: .vertical
        )
        .chatFont(size: ChatType.text).lineLimit(1...5).focused(focused)
        .padding(.vertical, 11)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityIdentifier("chat-field")
        .onAppear {
            goesOn = terminal.chatKeyboard != nil
            if focused.wrappedValue { goOn() }
        }
        .onChange(of: focused.wrappedValue) { _, active in if active { goOn() } }
    }

    /// Made anew as the Duo folds, or as new work is left, the field has its
    /// caret after the first letter, and what is typed next would go in
    /// there: it goes to the end of the words. It is taken away from there
    /// first, because one the field believes to have already is not set; and
    /// not once a page has put the keyboard down, which would bring it up.
    private func goOn() {
        guard goesOn else { return }
        goesOn = false
        selection = TextSelection(insertionPoint: text.startIndex)
        Task {
            try? await Task.sleep(for: .milliseconds(50))
            if focused.wrappedValue { selection = TextSelection(insertionPoint: text.endIndex) }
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
        }
        .accessibilityIdentifier("chat-attach")
    }

    private var files: Binding<[Attachment]> { Binding(get: { feed.attached }, set: { feed.attached = $0 }) }

    /// A command begins the field; a file is named where the words end.
    private func start(_ mark: String) {
        if mark == "/" {
            feed.write("/" + text)
        } else {
            feed.write(text + (text.isEmpty || text.hasSuffix(" ") || text.hasSuffix("\n") ? "@" : " @"))
        }
        focused.wrappedValue = true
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

    /// Who answers and how: the agent's mark and the mode's word; while the
    /// words are written, in a narrow pane and in the largest type, the mark
    /// alone. Its menu holds the mode, the model, and what the agent may do.
    private var who: some View {
        let word = modeWord
        let shownWord = focused.wrappedValue || narrow || size.isAccessibilitySize ? nil : word
        let model = ChatStart.option(feed.state, "model")
        let shownModel = model.flatMap { $0["shown"]?.string ?? $0["value"]?.string }.map(ChatWords.local)
        let profile = host.agentProfiles?.first { $0.id == account }
        return Menu {
            whoMenu
        } label: {
            HStack(spacing: 5) {
                AgentTile(agent: agent, size: 22, bare: true)
                if let shownWord {
                    Text(verbatim: shownWord).font(.footnote.weight(.medium)).foregroundStyle(Ink.secondary)
                        .lineLimit(1).fixedSize()
                }
            }
            .padding(.horizontal, shownWord == nil ? 0 : 10)
            .frame(minWidth: 34, minHeight: 34)
            .background(Plane.field, in: .capsule)
            .padding(.horizontal, 3).frame(height: Measure.target)
            .contentShape(.rect)
        }
        .buttonStyle(.plain)
        .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        .accessibilityLabel(Text(verbatim: profile?.title ?? AgentName.title(agent)))
        .accessibilityValue(Text(verbatim: [shownModel, word].compactMap { $0 }.joined(separator: ", ")))
        .accessibilityIdentifier("chat-model")
    }

    @ViewBuilder private var whoMenu: some View {
        if let access {
            Picker(selection: modeChoice(access)) {
                ForEach(access.choices.filter { $0.kind == "ask" || $0.kind == "edits" }) { choice in
                    Text(verbatim: ChatAccess.menuWord(choice.kind)).tag(choice.id)
                }
                if let plan = access.plan { Text("Plan", comment: "A chat's mode in one word").tag(plan.id) }
                ForEach(access.choices.filter { $0.kind == "auto" || $0.kind == "full" }) { choice in
                    Text(verbatim: ChatAccess.menuWord(choice.kind)).tag(choice.id)
                }
            } label: {
                Text("Mode")
            }
            .disabled(access.locked)
        } else if let mode = ChatStart.option(feed.state, "mode"), !ChatStart.choices(mode).isEmpty {
            Picker(selection: optionChoice("mode", mode)) {
                ForEach(ChatStart.choices(mode)) { Text(verbatim: $0.title).tag($0.id) }
            } label: {
                Text("Mode")
            }
            .disabled(mode["locked"]?.bool == true)
        }
        if let model = ChatStart.option(feed.state, "model"), !ChatStart.choices(model).isEmpty {
            Picker(selection: optionChoice("model", model)) {
                ForEach(ChatStart.choices(model)) { Text(verbatim: $0.title).tag($0.id) }
            } label: {
                Text("Model")
            }
            .pickerStyle(.menu)
            .disabled(model["locked"]?.bool == true)
        }
        if access != nil {
            Button("What It May Do…", systemImage: "hand.raised") { feed.sheet = .access }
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
                    askingFull = choice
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
                guard option["locked"]?.bool != true else { return }
                feed.ask(["do": "option", "id": id, "value": value])
            })
    }

    /// Send, blue once there is something to send; Stop while the agent
    /// works and nothing is typed, and while the two ways to send stand over
    /// the field.
    @ViewBuilder private var action: some View {
        if stops {
            Button {
                let hard = feed.state?.can.contains("hard") ?? false
                Task { try? await feed.session.request(hard ? ["do": "stop", "hard": true] : ["do": "stop"]) }
            } label: {
                // The theme's own ink: inside the field's glass `.primary` turns vibrant, a grey.
                ChatRound(
                    symbol: "stop.fill", ink: Color(rgb: theme.background),
                    ground: AnyShapeStyle(Color(rgb: theme.foreground)))
            }
            .buttonStyle(.plain)
            .accessibilityLabel(Text("Stop"))
            .accessibilityIdentifier("chat-stop")
        } else if shown != .pair {
            Button {
                send(after: false)
            } label: {
                ChatRound(
                    symbol: "arrow.up", ink: empty ? Color.secondary : Color.white,
                    ground: empty ? AnyShapeStyle(Plane.field) : AnyShapeStyle(Brand.blue))
            }
            .buttonStyle(.plain)
            .disabled(empty || waits)
            .accessibilityLabel(Text("Send"))
            .accessibilityIdentifier("chat-send")
        }
    }

    /// The commands after "/", the workspace's files after "@": rows of one
    /// line, four and a half in sight, the rest a scroll away.
    private var suggestionList: some View {
        let rows = suggestions
        let files = asking?.mark == "@"
        return ScrollView {
            VStack(alignment: .leading, spacing: 0) {
                ForEach(rows, id: \.self) { row in
                    Button {
                        if !files, let slash = ChatSlash.all(feed, agents: commands).first(where: { $0.name == row.name }) {
                            choose(slash)
                        } else {
                            complete(with: files ? "@" + row.name : row.name)
                        }
                    } label: {
                        HStack(spacing: 10) {
                            if files {
                                Image(systemName: "doc.text").font(.footnote).foregroundStyle(.secondary)
                                Text(verbatim: (row.name as NSString).lastPathComponent).font(.subheadline.monospaced())
                                    .lineLimit(1).layoutPriority(1)
                                let folder = (row.name as NSString).deletingLastPathComponent
                                if !folder.isEmpty {
                                    Text(verbatim: folder).font(.subheadline).foregroundStyle(.secondary)
                                        .lineLimit(1).truncationMode(.head)
                                }
                            } else {
                                Text(verbatim: row.name).font(.subheadline.monospaced()).fixedSize()
                                Text(verbatim: row.about).font(.subheadline).foregroundStyle(.secondary).lineLimit(1)
                            }
                            Spacer(minLength: 0)
                        }
                        .padding(.horizontal, Measure.inset).frame(height: suggestionRow).contentShape(.rect)
                        .opacity(row.away ? 0.45 : 1)
                    }
                    .buttonStyle(.plain)
                    .disabled(row.away)
                }
            }
        }
        .scrollBounceBehavior(.basedOnSize)
        // Four rows and half of the next: the half says there are more.
        .frame(height: min(CGFloat(rows.count) * suggestionRow, suggestionRow * 4.5))
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    private func load(_ mark: Character) async {
        if mark == "/", commands.isEmpty {
            let answer = try? await feed.session.request(["do": "commands"])
            commands = (answer?["commands"]?.array ?? []).prefix(400).compactMap { command in
                command["name"]?.string.map {
                    // What it does, in the phone's language where the engine's table says it.
                    ($0.hasPrefix("/") ? $0 : "/" + $0, ChatWords.local(command["about"]?.string ?? ""), command["hint"]?.string ?? "")
                }
            }
        } else if mark == "@", paths == nil, let bridge = host.bridge {
            paths = (try? await bridge.projectFiles(terminal: terminal.id, in: feed.hello?.folder ?? ""))?.paths ?? []
        }
    }

    /// A command of the list chosen: the chat's own does its thing; the
    /// agent's goes into the field to be sent.
    private func choose(_ slash: ChatSlash) {
        switch slash.run {
        case .words:
            complete(with: slash.name)
            return
        case .panel(let which): feed.sheet = .panel(which)
        case .clear: feed.ask(["do": "clear"])
        case .compact: feed.ask(["do": "compact"])
        case .plan:
            if let plan = access?.plan { feed.ask(["do": "option", "id": "mode", "value": plan.on ? plan.back : plan.id]) }
        case .model: startsWith = true
        case .fork:
            if let at = feed.lastWholeTurn,
                let words = feed.goOnWords(host: host, terminal: terminal, at: at, way: nil)
            {
                host.openAgent(words: words)
            } else {
                feed.problemWithSend = String(localized: "Available after the first answer.")
            }
        case .changes: fleet.open(.changes, of: terminal.id, on: host)
        case .computerOnly: break
        }
        text = ""
        feed.typed()
    }

    private func complete(with word: String) {
        var words = text.split(separator: " ", omittingEmptySubsequences: false).map(String.init)
        if !words.isEmpty { words.removeLast() }
        feed.write((words + [word]).joined(separator: " ") + " ")
    }

    /// The agent's question in sight: what is typed is the answer of one's
    /// own to it.
    private var question: ChatItem? {
        feed.state?.asks.lazy.compactMap { id in feed.items.first { $0.id == id && $0.state == "open" } }
            .first { $0["of"]?.string == "choose" }
    }

    private func send(after asked: Bool) {
        guard !waits else { return }
        // Sent: the field's note of a question's words goes with them.
        feed.fieldNote = nil
        // Over a card, what is no answer to it waits its turn.
        let after = asked || feed.asked != nil
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let files = attached
        // A waiting message changed in the field goes back to its place.
        if feed.editing != nil {
            guard !words.isEmpty else { return }
            feed.saveChange(words)
            feed.sayDraft()
            return
        }
        let slash = files.isEmpty && feed.extras.empty ? ChatSlash.typed(words, feed: feed)?.0 : nil
        if let slash, slash.run != .words {
            choose(slash)
            return
        }
        // Words begun under an approval are its no, as its Don't Allow gives them.
        if slash == nil, let instead = feed.instead, let card = feed.asked, let no = ChatAsk.no(card) {
            Task { await feed.answer(card, no, words: instead) }
            return
        }
        // A question stands: the words answer it, as its card's Answer does.
        if files.isEmpty, feed.extras.empty, !words.isEmpty, let question {
            NotificationCenter.default.post(name: .answerChatQuestion, object: question.id)
            return
        }
        guard !words.isEmpty || !files.isEmpty || !feed.extras.empty, let chat = terminal.conversation else { return }
        sending = true
        let typed = text
        Task {
            defer { sending = false }
            var ids = [String]()
            for file in files {
                guard let id = try? await feed.upload(file) else {
                    feed.problemWithSend = String(localized: "\(file.name) could not be sent.")
                    return
                }
                ids.append(id)
            }
            let sent = feed.withQuotes(words)
            let kept = feed.keptFiles
            // What was written or added while the files went stays.
            if text.hasPrefix(typed) { text = String(text.dropFirst(typed.count)) }
            attached.removeAll { file in files.contains { $0.id == file.id } }
            feed.extras = ChatDraftExtras()
            feed.problemWithSend = nil
            feed.sayDraft()
            if kept.isEmpty {
                feed.send(sent, files: ids, after: after, chat: chat)
            } else {
                // Files of a window's draft are on the computer already.
                feed.ask(["do": "send", "text": sent, "files": (kept as [Any]) + (ids as [Any]), "when": after ? "after" : "now"])
            }
        }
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

extension Notification.Name {
    /// The field sent its words while a question stood: they answer it. The
    /// object is the question's id.
    static let answerChatQuestion = Notification.Name("answer-chat-question")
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
