import MoonshipBridge
import PhotosUI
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

/// The first message of a chat started with pictures, as the window sends
/// it (`first_message.rs`): once the chat's program is there, over a line
/// of its own, the pictures first in parts, then the words with them.
@MainActor
enum ChatFirstMessage {
    /// How long the chat's program may take to be there: a setup runs in
    /// it first, and an agent can be slow to start.
    static let coming = Duration.seconds(90)

    static func send(_ words: String, files: [Attachment], to terminal: TerminalID, over bridge: Bridge) async throws {
        let session = ChatSession(terminal: terminal, app: "iphone " + Diagnostics.version, by: UIDevice.current.name, last: 1)
        defer { session.disconnect() }
        let until = ContinuousClock.now + coming
        var lost = 0
        while !session.ready {
            guard ContinuousClock.now < until else { throw ChatFailure.none }
            if !session.connected { try session.connect(bridge) }
            try await Task.sleep(for: .milliseconds(200))
        }
        // A line lost on the way is opened again, a few times: what had no
        // answer goes again with its key.
        session.onFailure = { [weak session] _ in
            lost += 1
            guard lost <= 3, let session else { return }
            try? session.connect(bridge)
        }
        var ids = [String]()
        for file in files { ids.append(try await session.upload(file)) }
        try await session.request(["do": "send", "text": words, "files": ids, "when": "now"])
    }
}

/// The field at the foot of a chat: over the keyboard, a draft that stays
/// with the tab, "+" for pictures and files, "@" for a file of the
/// workspace, "/" for the agent's commands, and model and mode in a sheet.
struct ChatComposer: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    @Environment(\.verticalSizeClass) private var sizeClass
    @Environment(\.theme) private var theme
    @Environment(Fleet.self) private var fleet
    @ScaledMetric(relativeTo: .body) private var measure = ChatType.measure
    /// One row, "+", the field, the model as its mark and ring, send: a
    /// phone on its side and a short screen, where every line counts. The
    /// field grows with the words; the mode is under "+".
    private var oneRow: Bool { sizeClass == .compact }
    /// The draft lives with the feed: a card sends it along.
    private var text: String {
        get { feed.draft }
        nonmutating set { feed.draft = newValue }
    }
    @State private var attached: [Attachment] = []
    @State private var sending = false
    @State private var options = false
    /// The model and effort, from the chip: the third form of the picker.
    @State private var startsWith = false
    @State private var photos: [PhotosPickerItem] = []
    @State private var picking = false
    @State private var importing = false
    @State private var camera = false
    @State private var commands: [(name: String, about: String, hint: String)] = []
    @State private var paths: [String]?
    /// Full Access, asked once before it is given.
    /// The width the field's card has: under 340 the agent's mark never
    /// stands in the row.
    @State private var width: CGFloat = 400
    var focused: FocusState<Bool>.Binding

    private var chat: String { terminal.conversation ?? "" }
    private var working: Bool { ["working", "starting", "stopping", "compacting"].contains(feed.state?.phase ?? "") }

    private var placeholder: String {
        // Words take the place of a no where the card has one; else, as with
        // the trust question, what is written waits its turn.
        if let ask = feed.state?.asks.first {
            let card = feed.items.first { $0.id == ask }
            return Self.refusable(card)
                ? String(localized: "Or tell it what to do instead") : String(localized: "Ask for the next step")
        }
        if working { return String(localized: "Say something to add") }
        if feed.items.contains(where: { $0.kind == "turn" }) { return String(localized: "Ask for the next step") }
        return String(localized: "What should \(feed.hello?.name ?? "the agent") do?")
    }

    /// "Opus 5.5 High · Ask before edits": what the agent names, nothing more.
    private var optionsLabel: String {
        let options = feed.state?["options"]?.array ?? []
        func shown(_ id: String) -> String? {
            options.first { $0["id"]?.string == id }.flatMap { $0["shown"]?.string ?? $0["value"]?.string }
                .map(ChatWords.local)
        }
        return [[shown("model"), shown("effort")].compactMap { $0 }.joined(separator: " "), shown("mode")]
            .compactMap { $0 }.filter { !$0.isEmpty }.joined(separator: "  ")
    }

    /// What the chat names of an option of its own: "Opus 5.5", "High".
    private func shown(_ id: String) -> String? { said(id).map(ChatWords.local) }

    /// The same, in the engine's own words.
    private func said(_ id: String) -> String? {
        ChatStart.option(feed.state, id).flatMap { $0["shown"]?.string ?? $0["value"]?.string }
    }

    /// The mode in these words, which open every option of the chat;
    /// VoiceOver says the mode whole.
    private func modeButton(_ words: String, mode: String) -> some View {
        Button {
            options = true
        } label: {
            Text(verbatim: words).chatFont(size: 14.5).foregroundStyle(Ink.secondary).lineLimit(1).fixedSize()
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: ChatWords.local(mode)))
        .accessibilityIdentifier("chat-options")
    }

    /// The agent of the chat, as its marks go by: claude, codex, agy.
    private var agent: String {
        host.facts[terminal.id].flatMap(AgentName.maker)?.program ?? ChatStart.agent(feed.hello?.agent ?? "")
    }

    /// The account the chat runs in; its plan is the ring's.
    private var account: String { ChatStart.account(host.layout.profiles[terminal.id], agent: agent) }

    /// The agent's mark folds into "+" while words are being written, so the
    /// words have the row; in a narrow pane it never stands there.
    private var markInRow: Bool {
        width >= 340 && !(focused.wrappedValue && !text.isEmpty)
    }

    private var access: ChatAccess? { ChatAccess(feed.state) }

    /// The word being written, when it is a "/" command or an "@" file.
    private var asking: (mark: Character, query: String)? {
        let word = text.split(separator: " ", omittingEmptySubsequences: false).last.map(String.init) ?? ""
        guard let first = word.first, first == "/" || first == "@" else { return nil }
        if first == "/" && text != word { return nil }
        return (first, String(word.dropFirst()).lowercased())
    }

    var body: some View {
        VStack(spacing: 6) {
            suggestions
            if !feed.outbox.isEmpty {
                ForEach(feed.outbox) { entry in
                    HStack {
                        Text(verbatim: entry.text).chatFont(size: 14.5).lineLimit(2)
                        Spacer(minLength: 6)
                        Text(feed.ready ? "Sending…" : "Waits for the connection").chatFont(size: 13)
                            .foregroundStyle(Ink.secondary)
                    }
                    .padding(.horizontal, 14).frame(minHeight: 40)
                    .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
                }
                .padding(.horizontal, 12)
            }
            if feed.fieldNote == QuestionBook.moved {
                // Words of a question that went, put in the field (0.31).
                Text("The question went before it was answered: what you wrote for it is in the field.")
                    .font(.footnote).foregroundStyle(Ink.waitingText).padding(.horizontal, 18)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .accessibilityIdentifier("chat-field-note")
            }
            if let words = feed.problemWithSend {
                Text(verbatim: ChatWords.local(words)).font(.footnote).foregroundStyle(Ink.failed).padding(
                    .horizontal, 18
                )
                .frame(maxWidth: .infinity, alignment: .leading)
            }
            VStack(alignment: .leading, spacing: 10) {
                if !attached.isEmpty {
                    ScrollView(.horizontal, showsIndicators: false) {
                        HStack(spacing: 8) {
                            ForEach(attached) { file in
                                HStack(spacing: 6) {
                                    Image(systemName: "doc").chatFont(size: 12)
                                    Text(verbatim: file.name).chatFont(size: 13).lineLimit(1)
                                    Button("Remove", systemImage: "xmark") { attached.removeAll { $0.id == file.id } }
                                        .labelStyle(.iconOnly).chatFont(size: 11)
                                }
                                .padding(.horizontal, 10).frame(height: 30)
                                .background(Color(rgb: theme.foreground).opacity(0.08), in: .capsule)
                            }
                        }
                    }
                }
                // "Opus 5.5 · High · Ask Before Edits" over an empty field
                // (0.31): a press opens the pickers; gone while words are written.
                if !oneRow, text.isEmpty, attached.isEmpty { startsLine }
                if oneRow {
                    HStack(alignment: .bottom, spacing: 10) {
                        plus
                        field(lines: 1...5).padding(.bottom, 7)
                        if markInRow, let model = shown("model") { modelChip(model, mark: true) }
                        action
                    }
                    .foregroundStyle(.primary)
                } else {
                    field(lines: 1...8)
                    row
                }
            }
            .padding(.horizontal, 16).padding(.top, oneRow ? 8 : 14)
            .padding(.bottom, oneRow ? 8 : 10)
            .onGeometryChange(for: CGFloat.self) { $0.size.width } action: { width = $0 }
            .animation(.snappy(duration: 0.2), value: markInRow)
            .background {
                // In light a white card with a hairline and a soft shadow, as on
                // the desktop; on a dark ground a tint of its text.
                if theme.isDark {
                    RoundedRectangle(cornerRadius: 26).fill(Color(rgb: theme.foreground).opacity(0.06))
                } else {
                    RoundedRectangle(cornerRadius: 26).fill(Color(rgb: theme.background))
                        .overlay { RoundedRectangle(cornerRadius: 26).strokeBorder(Ink.rule) }
                        .shadow(color: .black.opacity(0.07), radius: 10, y: 3)
                }
            }
            .padding(.horizontal, 10).padding(.bottom, 8)
        }
        .frame(maxWidth: measure)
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
        .onChange(of: text) { UserDefaults.standard.set(text, forKey: "chat-draft-" + chat) }


        .photosPicker(isPresented: $picking, selection: $photos, maxSelectionCount: 4, matching: .images)
        .onChange(of: photos) {
            let items = photos
            photos = []
            Task { for item in items { if let file = try? await Attachment.photo(item) { attached.append(file) } } }
        }
        .fileImporter(isPresented: $importing, allowedContentTypes: [.item], allowsMultipleSelection: true) { result in
            guard case .success(let urls) = result else { return }
            Task { for url in urls { if let file = try? await Attachment.read(url) { attached.append(file) } } }
        }
        .fullScreenCover(isPresented: $camera) {
            ChatCamera { image in
                if let data = image.pngData() { attached.append(Attachment(bytes: data, name: "Photo.png")) }
            }
            .ignoresSafeArea()
        }
        .sheet(isPresented: $options) { ChatOptions(feed: feed, leaving: oneRow ? [] : ["model", "effort"]) }
        .sheet(isPresented: $startsWith) {
            ChatStartsWith(host: host, feed: feed, agent: agent, account: account)
        }
        // The ring of the chat's account: asked once while it is seen, where none was read.
        .task(id: account) {
            guard host.agentProfiles != nil, !account.isEmpty, host.plans[account] == nil else { return }
            await host.readPlan(account)
        }
    }

    private func field(lines: ClosedRange<Int>) -> some View {
        // Typed by hand: the conversation's draft follows a moment after.
        TextField(
            placeholder,
            text: Binding(
                get: { feed.draft },
                set: {
                    guard $0 != feed.draft else { return }
                    feed.draft = $0
                    feed.typed()
                }), axis: .vertical
        )
        .chatFont(size: 16).lineLimit(lines).focused(focused)
        .accessibilityIdentifier("chat-field")
    }

    private var plus: some View {
        Menu {
            Button("Photo Library", systemImage: "photo.on.rectangle") { picking = true }
            if UIImagePickerController.isSourceTypeAvailable(.camera) {
                Button("Camera", systemImage: "camera") { camera = true }
            }
            Button("Paste", systemImage: "doc.on.clipboard") { pasteImage() }
                .disabled(!UIPasteboard.general.hasImages)
            Button("File", systemImage: "doc") { importing = true }
            if oneRow {
                Divider()
                // The mark folded away: the model is here.
                if !markInRow, let model = shown("model") {
                    Button {
                        startsWith = true
                    } label: {
                        Label(
                            title: { Text(verbatim: [model, shown("effort")].compactMap { $0 }.joined(separator: " ")) },
                            icon: { Image(systemName: "cpu") })
                    }
                }
                if let access {
                    Button {
                        feed.sheet = .access
                    } label: {
                        Label(
                            String(localized: "What It May Do: \(access.shown + (access.plan?.on == true ? " · Plan First" : ""))…"),
                            systemImage: "hand.raised")
                    }
                    .accessibilityIdentifier("chat-plus-access")
                }
                if !optionsLabel.isEmpty {
                    Button("Model and Mode", systemImage: "slider.horizontal.3") { options = true }
                }
            }
        } label: {
            // The paperclip and "Attach" (0.31), the symbol alone in a row of one line.
            HStack(spacing: 5) {
                Image(systemName: "paperclip").chatFont(size: 16)
                if !oneRow { Text(String(localized: "attach.files", defaultValue: "Attach")).chatFont(size: 14.5) }
            }
            .padding(.horizontal, oneRow ? 0 : 4).frame(minWidth: 30, minHeight: 34).contentShape(.rect)
        }
        .accessibilityLabel(Text(String(localized: "attach.files", defaultValue: "Attach")))
        .accessibilityIdentifier("chat-attach")
    }

    private var row: some View {
        HStack(spacing: 10) {
            plus
            Spacer(minLength: 4)
            HStack(spacing: 8) {
                ChatFullness(feed.state)
                action
            }
        }
        .foregroundStyle(.primary)
    }

    /// The model, its effort and what the agent may do, in one thin line:
    /// the model's part opens its picker, the mode's what it may do.
    @ViewBuilder private var startsLine: some View {
        let model = [shown("model"), shown("effort")].compactMap { $0 }.filter { !$0.isEmpty }
        let mode = access?.shown ?? shown("mode")
        if !model.isEmpty || !(mode ?? "").isEmpty {
            HStack(spacing: 6) {
                Button {
                    startsWith = true
                } label: {
                    HStack(spacing: 6) {
                        AgentTile(agent: agent, size: 18)
                        Text(verbatim: model.joined(separator: " · ")).lineLimit(1)
                    }
                }
                .buttonStyle(.plain)
                .accessibilityLabel(Text("Model"))
                .accessibilityValue(Text(verbatim: model.joined(separator: ", ")))
                .accessibilityIdentifier("chat-model")
                if let mode, !mode.isEmpty {
                    Text(verbatim: "·").foregroundStyle(Ink.tertiary).accessibilityHidden(true)
                    Button {
                        if access != nil { feed.sheet = .access } else { options = true }
                    } label: {
                        Text(verbatim: mode + (access?.plan?.on == true ? " · " + String(localized: "Plan First") : ""))
                            .lineLimit(1)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(Text("What it may do"))
                    .accessibilityValue(Text(verbatim: mode))
                    .accessibilityIdentifier("chat-access")
                }
                Image(systemName: "chevron.down").font(.caption2.weight(.semibold)).foregroundStyle(Ink.tertiary)
                    .accessibilityHidden(true)
                Spacer(minLength: 0)
            }
            .chatFont(size: 13.5).foregroundStyle(Ink.secondary)
            .frame(minHeight: 26)
        }
    }

    /// The chip of the model: the agent's tile, the model, the effort in the
    /// second ink, and the ring of the account the chat runs in.
    /// `mark`: the agent's tile and the ring alone, in a row of one line.
    private func modelChip(_ model: String, mark: Bool = false) -> some View {
        let effort = shown("effort") ?? ""
        let profile = host.agentProfiles?.first { $0.id == account }
        let left = profile.map { host.planLeft($0) } ?? .nothing
        return Button {
            startsWith = true
        } label: {
            HStack(spacing: mark ? 5 : 7) {
                AgentTile(agent: agent, size: 22)
                if !mark {
                    Text(verbatim: model).foregroundStyle(.primary)
                    if !effort.isEmpty { Text(verbatim: effort).foregroundStyle(Ink.secondary) }
                }
                PlanRing(left: left, size: 15)
            }
            .chatFont(size: 14.5).lineLimit(1).fixedSize()
            .padding(.leading, mark ? 7 : 8).padding(.trailing, mark ? 9 : 12).frame(minHeight: 36)
            .background(Color(rgb: theme.foreground).opacity(0.08), in: .capsule)
            .contentShape(.capsule)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(Text(verbatim: profile?.title ?? AgentName.title(agent)))
        .accessibilityValue(
            Text(verbatim: [model, effort, profile.flatMap { PlanWords.row(host.plans[$0.id])?.words } ?? ""]
                .filter { !$0.isEmpty }.joined(separator: ", ")))
        .accessibilityIdentifier("chat-model")
    }

    @ViewBuilder private var action: some View {
        let empty = text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && attached.isEmpty
        if working && empty && (feed.state?.can.contains("stop") ?? true) {
            Button("Stop", systemImage: "stop.fill") {
                let hard = feed.state?.can.contains("hard") ?? false
                Task { try? await feed.session.request(hard ? ["do": "stop", "hard": true] : ["do": "stop"]) }
            }
            .labelStyle(.iconOnly).chatFont(size: 14).dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .frame(width: 36, height: 36).foregroundStyle(Color(rgb: theme.background))
            .background(Color.primary, in: .circle)
            .accessibilityIdentifier("chat-stop")
        } else if working && !oneRow {
            // While the agent works (0.31): "Send now" goes into its turn,
            // "Queue" waits for the turn's end; no press and hold.
            HStack(spacing: 6) {
                Button("Send now") { send(after: false) }
                    .chatFont(size: 14.5, weight: .medium).foregroundStyle(.primary)
                    .padding(.horizontal, 10).frame(minHeight: 36)
                    .disabled(empty || sending)
                    .accessibilityIdentifier("chat-send-now")
                Button {
                    send(after: true)
                } label: {
                    Text("Queue").chatFont(size: 14.5, weight: .semibold)
                        .padding(.horizontal, 14).frame(minHeight: 36)
                        .foregroundStyle(Color(rgb: theme.background))
                        .background(empty ? Ink.tertiary : Color.primary, in: .capsule)
                }
                .buttonStyle(.plain)
                .disabled(empty || sending)
                .accessibilityIdentifier("chat-send")
            }
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
        } else {
            Button {
                send(after: false)
            } label: {
                HStack(spacing: 5) {
                    Image(systemName: "arrow.up").chatFont(size: 15, weight: .semibold)
                    if !oneRow { Text("Send").chatFont(size: 14.5, weight: .semibold) }
                }
                .padding(.horizontal, oneRow ? 0 : 14).frame(minWidth: 36, minHeight: 36)
                .foregroundStyle(Color(rgb: theme.background))
                .background(empty ? Ink.tertiary : Color.primary, in: .capsule)
            }
            .buttonStyle(.plain)
            .dynamicTypeSize(...DynamicTypeSize.xxxLarge)
            .disabled(empty || sending)
            .contextMenu {
                if working {
                    Button("Queue", systemImage: "text.append") { send(after: true) }
                }
            }
            .accessibilityLabel("Send")
            .accessibilityIdentifier("chat-send")
        }
    }

    @ViewBuilder private var suggestions: some View {
        if let asking {
            let slashes = ChatSlash.filter(
                ChatSlash.all(feed, agents: commands), asking.query)
            let shown: [(String, String)] =
                asking.mark == "/"
                ? slashes.prefix(focused.wrappedValue && oneRow ? 5 : 8).map { ($0.name, $0.about) }
                : (paths ?? []).filter { asking.query.isEmpty || $0.lowercased().contains(asking.query) }
                    .prefix(6).map { ($0, "") }
            VStack(alignment: .leading, spacing: 0) {
                ForEach(shown, id: \.0) { name, about in
                    let away = asking.mark == "/" && slashes.first(where: { $0.name == name })?.run == .computerOnly
                    Button {
                        if asking.mark == "/", let slash = slashes.first(where: { $0.name == name }) {
                            choose(slash)
                        } else {
                            complete(with: asking.mark == "@" ? "@" + name : name)
                        }
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(verbatim: name).chatFont(
                                size: 14.5, design: asking.mark == "@" ? .monospaced : .default)
                            if !about.isEmpty {
                                Text(verbatim: about).chatFont(size: 13).foregroundStyle(Ink.secondary).lineLimit(
                                    1)
                            }
                        }
                        .frame(maxWidth: .infinity, minHeight: 40, alignment: .leading).contentShape(.rect)
                        .opacity(away ? 0.45 : 1)
                    }
                    .buttonStyle(.plain)
                    .disabled(away)
                }
            }
            .padding(.horizontal, 14).padding(.vertical, 6)
            .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 16))
            .padding(.horizontal, 12)
            .task(id: asking.mark) { await load(asking.mark) }
        }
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
        case .changes: fleet.panel = .changes(host.id, terminal.id)
        case .computerOnly: break
        }
        text = ""
        feed.typed()
    }

    private func complete(with word: String) {
        var words = text.split(separator: " ", omittingEmptySubsequences: false).map(String.init)
        if !words.isEmpty { words.removeLast() }
        text = (words + [word]).joined(separator: " ") + " "
    }

    private func pasteImage() {
        guard let image = UIPasteboard.general.image, let data = image.pngData() else { return }
        attached.append(Attachment(bytes: data, name: "Pasted.png"))
    }

    /// A card with a choice that says no, and not the trust question: words
    /// written while it stands take the place of that no.
    static func refusable(_ card: ChatItem?) -> Bool {
        guard let card, card["trust"]?.bool != true else { return false }
        return (card["choices"]?.array ?? []).contains { $0["no"]?.bool == true }
    }

    private var trusting: Bool {
        (feed.state?.asks ?? []).contains { id in feed.items.contains { $0.id == id && $0["trust"]?.bool == true } }
    }

    private func send(after asked: Bool) {
        // Sent: the field's note of a question's words goes with them.
        feed.fieldNote = nil
        let after = asked || trusting
        let words = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let files = attached
        // A waiting message changed in the field goes back to its place.
        if feed.editing != nil {
            guard !words.isEmpty else { return }
            feed.saveChange(words)
            feed.sayDraft()
            return
        }
        if files.isEmpty, feed.extras.empty, let (slash, _) = ChatSlash.typed(words, feed: feed), slash.run != .words {
            choose(slash)
            return
        }
        guard !words.isEmpty || !files.isEmpty || !feed.extras.empty, let chat = terminal.conversation else { return }
        sending = true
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
            text = ""
            attached = []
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

/// Model, effort and mode: what this agent has, as it names them.
struct ChatOptions: View {
    let feed: ChatFeed
    /// Options the composer offers elsewhere: the model and effort, on
    /// their chip.
    var leaving: Set<String> = []
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                let options = (feed.state?["options"]?.array ?? []).filter { !leaving.contains($0["id"]?.string ?? "") }
                ForEach(Array(options.enumerated()), id: \.offset) { _, option in
                    Section(ChatWords.local(option["name"]?.string ?? "")) {
                        ForEach(Array((option["choices"]?.array ?? []).enumerated()), id: \.offset) { _, choice in
                            Button {
                                guard let id = option["id"]?.string, let value = choice["id"]?.string else { return }
                                Task { try? await feed.session.request(["do": "option", "id": id, "value": value]) }
                            } label: {
                                HStack {
                                    VStack(alignment: .leading, spacing: 2) {
                                        Text(verbatim: ChatWords.local(choice["name"]?.string ?? ""))
                                        if let about = choice["about"]?.string {
                                            Text(verbatim: ChatWords.local(about)).font(.footnote).foregroundStyle(
                                                Ink.secondary)
                                        }
                                    }
                                    Spacer()
                                    if choice["id"]?.string == option["value"]?.string {
                                        Image(systemName: "checkmark").accessibilityLabel("Chosen")
                                    }
                                }
                            }
                            .disabled(option["locked"]?.bool == true)
                        }
                    }
                }
            }
            .tint(.primary)
            .sheetTitle("Model and mode")
        }
        .presentationDetents([.medium, .large])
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
