import MoonshipBridge
import SwiftUI

/// A waiting message taken into the field to be changed: where it waited,
/// and what it was, to put it back as it was. Kept on this phone for as long
/// as it is there.
struct ChatEditing: Codable, Equatable {
    let id: String
    /// It leaves the queue meanwhile, and is sent again at its place. A chat
    /// that moves no messages changes it where it waits.
    let moves: Bool
    let place: Int
    let text: String
    /// Its files, which go back with it.
    let files: [ChatValue]
    /// What stood in the field before, and the card that was written for.
    var before: String
    var card: String?
    /// The chat has not said yet that it left the queue.
    var leaves: Bool
}

/// What the conversation's draft holds beside its words: quotes and files a
/// window put in the field (0.29). They go with the next message.
struct ChatDraftExtras: Codable, Equatable {
    var quotes: [ChatValue] = []
    var files: [ChatValue] = []
    var empty: Bool { quotes.isEmpty && files.isEmpty }

    /// The files as `send` names those already on the computer.
    var sent: [Any] {
        files.compactMap { file in
            guard let path = file["path"]?.string else { return nil }
            return [
                "path": path, "name": file["name"]?.string ?? (path as NSString).lastPathComponent,
                "type": file["type"]?.string ?? "application/octet-stream",
            ]
        }
    }

    /// The words that go: each quote a Markdown quote whose first line says
    /// in bold where it is from, code fenced inside it, then the words.
    func quoted(_ words: String) -> String {
        let quoted = quotes.compactMap { quote -> String? in
            guard let text = quote["text"]?.string else { return nil }
            var lines = ["**" + (quote["from"]?.string ?? "") + "**"]
            if let code = quote["code"]?.string {
                lines += ["```" + code] + text.components(separatedBy: "\n") + ["```"]
            } else {
                lines += text.components(separatedBy: "\n")
            }
            return lines.map { "> " + $0 }.joined(separator: "\n")
        }
        return (quoted + [words]).filter { !$0.isEmpty }.joined(separator: "\n\n")
    }
}

extension ChatFeed {
    /// How long nothing is typed before the chat is told of it.
    static var pause = Duration.milliseconds(900)

    /// Whether the chat keeps the field's draft beside the conversation.
    var keepsDraft: Bool { state?.can.contains("draft") == true }

    /// The field changed by the person's hand: the chat is told a moment
    /// after they stop, at once when it was emptied.
    func typed() {
        tellDraft?.cancel()
        guard keepsDraft, session.ready else { return }
        let emptied = writing.shared.empty
        tellDraft = Task { [weak self] in
            if !emptied { try? await Task.sleep(for: Self.pause) }
            guard !Task.isCancelled, let self else { return }
            self.sayDraft()
        }
    }

    /// Says what the field holds now, where the chat was not told yet: one
    /// at a time and to the chat that is there, so that only the newest
    /// waits, and none is said late over what was written elsewhere since.
    func sayDraft() {
        guard keepsDraft, session.ready, !saying, writing.untold, writing.refused != writing.shared else { return }
        saying = true
        let writing = writing
        let draft = writing.say(by: self)
        Task {
            do {
                try await session.request(["do": "draft"].merging(draft.line) { $1 }, again: false)
                writing.answered(draft, refused: false)
            } catch ChatFailure.refused {
                writing.answered(draft, refused: true)
            } catch {}
            saying = false
            // What was typed on since follows; what was lost with the
            // connection is said over the next (`draftsMet`).
            if self.writing.untold { typed() }
        }
    }

    /// A draft the chat told, by whoever wrote it: it stands in the field
    /// unless what is written here was not told yet (`ChatWriting.heard`).
    func draftArrived(_ told: ChatDraft) {
        guard told != heard else { return }
        heard = told
        let theirs = ChatShared(told)
        // Never with a waiting message that is being changed, which it would
        // be sent with: it waits with what stood in the field before.
        if let editing {
            guard theirs != writing.shared, theirs != writing.agreed, theirs != writing.said else { return }
            self.editing?.before = ChatShared(editing.before).with(ChatShared(theirs.text)).text
            extras = ChatShared("", extras).with(ChatShared("", theirs.extras)).extras
            writing.agreed = theirs
            return
        }
        let ours = writing.shared
        guard let next = writing.heard(theirs) else { return }
        draft = next.text
        extras = next.extras
        // The words of both stand there.
        if next.text != ours.text && next.text != theirs.text { fieldNote = ChatWriting.differed }
        sayDraft()
    }

    /// The chat is there, with the draft it has if it told one: what is
    /// written here and was not told yet is, now.
    func draftsMet() {
        guard keepsDraft else { return }
        writing.met(by: self, draft: session.draft != nil)
        sayDraft()
    }

    // MARK: The queue

    /// A waiting message into the field to be changed. Where the chat moves
    /// messages, it leaves the queue meanwhile and goes back to its place;
    /// else it is changed where it waits.
    func change(_ item: ChatItem) {
        guard editing == nil else {
            problemWithSend = String(localized: "Send or put back the one being edited first.")
            return
        }
        let moves = state?.can.contains("move") == true
        editing = ChatEditing(
            id: item.id, moves: moves, place: state?.queue.firstIndex(of: item.id) ?? 0, text: item.text,
            files: item["files"]?.array ?? [], before: draft, card: writing.card, leaves: moves)
        draft = item.text
        typed()
        takeOut()
    }

    /// What is said where a message went on while it was changed.
    static var wentOn: String { String(localized: "It went to the agent before it could be edited.") }

    /// The message being changed leaves the queue, or it would go meanwhile
    /// as it was. Where the chat has not said that it did, that is asked for
    /// again over the next connection, also by an app that was started anew.
    func takeOut() {
        guard let editing, editing.leaves, leaving != editing.id else { return }
        leaving = editing.id
        Task {
            defer { leaving = nil }
            do {
                try await session.request(["do": "drop", "id": editing.id])
            } catch ChatFailure.refused {
                // One that is not there at all had left the queue before.
                if session.item(editing.id) != nil { return wentAsItWas(editing.id) }
            } catch { return }
            if self.editing?.id == editing.id { self.editing?.leaves = false }
        }
    }

    /// The agent has it: it is not sent again. What was made of it here is a
    /// message of its own.
    private func wentAsItWas(_ id: String) {
        guard let editing, editing.id == id else { return }
        let changed = ChatWriting.joined([draft == editing.text ? "" : draft])
        restore(editing)
        problemWithSend = Self.wentOn
        if !changed.isEmpty { giveBack(ChatShared(changed, ChatDraftExtras(files: editing.files))) }
    }

    /// What stood in the field before a waiting message was changed there.
    private func restore(_ editing: ChatEditing) {
        self.editing = nil
        draft = editing.before
        writing.card = editing.card
        typed()
        followPlans()
    }

    /// The one being changed goes back as it was, and what stood in the
    /// field before is there again.
    func putBack() {
        guard let editing else { return }
        // One that is changed where it waits still is there as it was.
        if editing.moves { saveChange(editing.text) } else { restore(editing) }
    }

    /// The changed words go where the message waited, as any message does:
    /// kept on this phone until the chat has taken them.
    func saveChange(_ words: String) {
        guard let editing else { return }
        var entry = ChatOutbox.Entry(key: UUID().uuidString, text: words, when: "after")
        if editing.moves {
            if !editing.files.isEmpty { entry.extras = ChatDraftExtras(files: editing.files) }
            entry.place = editing.place
            if editing.leaves { entry.instead = editing.id }
        } else {
            entry.edits = editing.id
        }
        send(entry)
        restore(editing)
    }

    /// Whether the chat took it: its refusal is said over the field.
    @discardableResult func ask(_ line: [String: Any]) -> Task<Bool, Never> {
        Task {
            do {
                try await session.request(line)
                return true
            } catch ChatFailure.refused(let why) {
                problemWithSend = why
            } catch {}
            return false
        }
    }
}

extension ChatValue {
    /// Back to what JSON is written from.
    var anyValue: Any {
        switch self {
        case .null: NSNull()
        case .bool(let value): value
        case .number(let value): value
        case .string(let value): value
        case .array(let value): value.map(\.anyValue)
        case .object(let value): value.mapValues(\.anyValue)
        }
    }
}

/// What waits to be sent, at the conversation's end where it will stand once
/// sent: each message in outline, what it waits for, Send Now where it can
/// go before its turn, and in its menu Edit, Move Up, Move Down, Don’t Send.
/// What was written without a connection waits here too, on this phone, until
/// it goes.
struct ChatQueue: View {
    let feed: ChatFeed
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var all = false

    private var moves: Bool { feed.state?.can.contains("move") == true }
    /// One can go before its turn: into the turn at work, where the agent
    /// reads a message meanwhile, or past what holds the queue.
    private var goes: Bool { moves && (feed.busy && feed.steers || feed.state?.held != nil) }
    /// No turn has to end for what waits: its agent sleeps, or asks what comes
    /// before its first turn, as whether it may work in the folder.
    private var noTurn: Bool { feed.items.contains(where: ChatNote.sleeps) || feed.busy && !feed.works }

    /// Whether anything waits: the list gives the queue its row only then.
    static func shows(_ feed: ChatFeed) -> Bool {
        !feed.queued.isEmpty || feed.editing != nil || !feed.outbox.isEmpty
    }

    var body: some View {
        let queued = feed.queued
        let held = feed.state?.held
        VStack(alignment: .trailing, spacing: 14) {
            if let held, !queued.isEmpty { heldLine(held) }
            if queued.count >= 2 && goes && held == nil {
                line {
                    Text("\(queued.count) waiting").foregroundStyle(Ink.secondary)
                    Button("Send All Now") {
                        for item in queued { feed.ask(["do": "now", "id": item.id]) }
                    }
                    .fontWeight(.medium).foregroundStyle(Brand.blue)
                    .accessibilityIdentifier("chat-queue-send-all")
                }
                .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
            }
            let shown = all ? queued : Array(queued.prefix(3))
            ForEach(Array(shown.enumerated()), id: \.element.id) { at, item in
                if let editing = feed.editing, editing.moves, editing.place == at { beingChanged }
                message(item, at: at, of: queued.count, held: held != nil || noTurn)
            }
            if let editing = feed.editing, !editing.moves || editing.place >= shown.count { beingChanged }
            if queued.count > 3 {
                Button(all ? "Show Fewer" : "\(queued.count - 3) more wait · Show All") {
                    withAnimation(.snappy) { all.toggle() }
                }
                .font(.footnote).foregroundStyle(Ink.secondary).buttonStyle(.plain).frame(minHeight: 32)
            }
            ForEach(feed.outbox) { entry in
                VStack(alignment: .trailing, spacing: 4) {
                    outline(Self.words(entry.extras?.quoted(entry.typed) ?? entry.typed, files: entry.count))
                    Label(
                        feed.ready ? "Sending…" : "Waits for the connection",
                        systemImage: feed.ready ? "arrow.up.circle" : "wifi.slash"
                    )
                    .font(.footnote).foregroundStyle(Ink.secondary).frame(minHeight: 32)
                }
                .frame(maxWidth: .infinity, alignment: .trailing)
                .padding(.leading, 24)
                .accessibilityElement(children: .combine)
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
    }

    /// A waiting message's words, its sender before them where the person
    /// did not write it, as the window's queue: "Pull requests: An update…".
    static func words(_ item: ChatItem, words: ChatWords = .shared) -> String {
        let text = item.text.isEmpty ? String(localized: "A file") : item.text
        guard let sender = item.sender else { return text }
        return words.sender(sender) + ": " + text
    }

    /// The same with how many files go along.
    private static func words(_ words: String, files: Int) -> Text {
        let words = words.isEmpty ? String(localized: "A file") : words
        return files > 0 ? Text("\(words)  \(Image(systemName: "paperclip")) \(files)") : Text(verbatim: words)
    }

    /// Words that wait, in a dashed outline where the message will stand.
    private func outline(_ words: Text) -> some View {
        words.chatFont(size: ChatType.text).foregroundStyle(Ink.secondary)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 14).padding(.vertical, 10)
            .overlay {
                RoundedRectangle(cornerRadius: 18)
                    .strokeBorder(
                        Color(rgb: theme.foreground).opacity(0.32), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
            }
    }

    /// What is said and the ways to answer it: side by side, and at the
    /// largest sizes, where the words would break there, one under another.
    private func line<Parts: View>(
        _ gap: CGFloat = 14, _ side: HorizontalAlignment = .trailing, @ViewBuilder parts: () -> Parts
    ) -> some View {
        let layout =
            type.isAccessibilitySize
            ? AnyLayout(VStackLayout(alignment: side, spacing: 0)) : AnyLayout(HStackLayout(spacing: gap))
        return layout { parts() }
    }

    /// Why what waits does not go by itself, with Resume and Clear All.
    private func heldLine(_ why: String) -> some View {
        line(10, .leading) {
            HStack(spacing: 10) {
                Image(systemName: "pause.circle").foregroundStyle(Ink.waitingText)
                Text(verbatim: ChatWords.local(why)).font(.subheadline).fixedSize(horizontal: false, vertical: true)
            }
            if !type.isAccessibilitySize { Spacer(minLength: 6) }
            Button("Clear All") {
                for item in feed.queued { feed.ask(["do": "drop", "id": item.id]) }
            }
            .font(.subheadline).foregroundStyle(Ink.secondary).accessibilityIdentifier("chat-queue-clear")
            Button("Resume") { feed.ask(["do": "go"]) }
                .font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                .accessibilityIdentifier("chat-queue-resume")
        }
        .buttonStyle(.plain)
        .padding(.horizontal, Measure.inset).padding(.vertical, type.isAccessibilitySize ? 10 : 0)
        .frame(maxWidth: .infinity, minHeight: Measure.line, alignment: .leading)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    /// The message being changed is in the field: Send puts it back here.
    private var beingChanged: some View {
        line {
            Text("Being edited in the field. Send puts it back here.").foregroundStyle(Ink.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Button("Cancel Edit") { feed.putBack() }
                .fontWeight(.medium).foregroundStyle(Brand.blue)
                .accessibilityIdentifier("chat-cancel-edit")
        }
        .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
        .padding(.leading, 24)
    }

    /// A message that waits: its words in outline; under them what it waits
    /// for, Send Now, and its menu.
    private func message(_ item: ChatItem, at: Int, of count: Int, held: Bool) -> some View {
        let files = (item["files"]?.array ?? []).count
        return VStack(alignment: .trailing, spacing: 4) {
            outline(Self.words(Self.words(item), files: files))
            line {
                Label(held ? "Waits" : "Sent when the turn ends", systemImage: "clock").foregroundStyle(Ink.secondary)
                HStack(spacing: 14) {
                    if goes {
                        Button("Send Now") { feed.ask(["do": "now", "id": item.id]) }
                            .fontWeight(.medium).foregroundStyle(Brand.blue)
                            .accessibilityIdentifier("chat-queue-now-\(at)")
                    }
                    menu(item, at: at, of: count)
                }
            }
            .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(.leading, 24)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-queue-card-\(at)")
    }

    private func menu(_ item: ChatItem, at: Int, of count: Int) -> some View {
        Menu {
            Button("Edit", systemImage: "pencil") { feed.change(item) }
                .accessibilityIdentifier("chat-queue-edit-\(at)")
            if moves && count > 1 {
                if at > 0 {
                    Button("Move Up", systemImage: "arrow.up.to.line") {
                        feed.ask(["do": "move", "id": item.id, "place": at - 1])
                    }
                }
                if at < count - 1 {
                    Button("Move Down", systemImage: "arrow.down.to.line") {
                        feed.ask(["do": "move", "id": item.id, "place": at + 1])
                    }
                }
            }
            Button("Don’t Send", systemImage: "trash", role: .destructive) {
                feed.ask(["do": "drop", "id": item.id])
            }
            .accessibilityIdentifier("chat-queue-remove-\(at)")
        } label: {
            Image(systemName: "ellipsis").frame(width: 28, height: 32).contentShape(.rect)
        }
        .foregroundStyle(.secondary)
        .accessibilityLabel(Text("Waiting Message"))
        .accessibilityIdentifier("chat-queue-menu-\(at)")
    }
}
