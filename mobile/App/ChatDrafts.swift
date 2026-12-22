import MoonshipBridge
import SwiftUI

/// A waiting message taken into the field to be changed: where it waited,
/// and what it was, to put it back as it was.
struct ChatEditing: Equatable {
    /// Its id where it still waits (a chat that moves none changes it in
    /// place); nil where it was taken out to be sent again at `place`.
    let id: String?
    let place: Int
    let text: String
    /// Its files, which go back with it.
    let files: [ChatValue]
    /// What stood in the field before.
    let before: String

    /// The files as `send` names those already on the computer.
    var sent: [[String: Any]] {
        files.compactMap { file in
            guard let path = file["path"]?.string else { return nil }
            return [
                "path": path, "name": file["name"]?.string ?? (path as NSString).lastPathComponent,
                "type": file["type"]?.string ?? "application/octet-stream",
            ]
        }
    }
}

/// What the conversation's draft holds beside its words: quotes and files a
/// window put in the field (0.29). They go with the next message.
struct ChatDraftExtras: Codable, Equatable {
    var quotes: [ChatValue] = []
    var files: [ChatValue] = []
    var empty: Bool { quotes.isEmpty && files.isEmpty }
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
            let before = ChatShared(editing.before).with(ChatShared(theirs.text)).text
            self.editing = ChatEditing(
                id: editing.id, place: editing.place, text: editing.text, files: editing.files, before: before)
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

    /// The words that go: each quote a Markdown quote whose first line says
    /// in bold where it is from, code fenced inside it, then the words.
    func withQuotes(_ words: String) -> String {
        let quoted = extras.quotes.compactMap { quote -> String? in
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

    /// Files of the draft, as `send` names files already on the computer.
    var keptFiles: [[String: Any]] {
        extras.files.compactMap { file in
            guard let path = file["path"]?.string else { return nil }
            return [
                "path": path, "name": file["name"]?.string ?? (path as NSString).lastPathComponent,
                "type": file["type"]?.string ?? "application/octet-stream",
            ]
        }
    }

    // MARK: The queue

    /// A waiting message into the field to be changed. Where the chat moves
    /// messages, it leaves the queue meanwhile and goes back to its place;
    /// else it is changed where it waits.
    func change(_ item: ChatItem) {
        guard editing == nil else {
            problemWithSend = String(localized: "Send or put back the one being changed first.")
            return
        }
        let place = state?.queue.firstIndex(of: item.id) ?? 0
        let before = draft
        if state?.can.contains("move") == true {
            editing = ChatEditing(
                id: nil, place: place, text: item.text, files: item["files"]?.array ?? [], before: before)
            Task { try? await session.request(["do": "drop", "id": item.id]) }
        } else {
            editing = ChatEditing(
                id: item.id, place: place, text: item.text, files: item["files"]?.array ?? [], before: before)
        }
        draft = item.text
        typed()
    }

    /// The one being changed goes back as it was, and what stood in the
    /// field before is there again.
    func putBack() {
        guard let editing else { return }
        self.editing = nil
        if editing.id == nil {
            Task {
                try? await session.request([
                    "do": "send", "text": editing.text, "files": editing.sent, "when": "after", "place": editing.place,
                ])
            }
        }
        draft = editing.before
        typed()
    }

    /// The changed words go where the message waited.
    func saveChange(_ words: String) {
        guard let editing else { return }
        self.editing = nil
        Task {
            do {
                if let id = editing.id {
                    try await session.request(["do": "edit", "id": id, "text": words])
                } else {
                    try await session.request([
                        "do": "send", "text": words, "files": editing.sent, "when": "after", "place": editing.place,
                    ])
                }
            } catch ChatFailure.refused(let why) {
                problemWithSend = why
                draft = words
            } catch {}
        }
        draft = editing.before
        typed()
    }

    func ask(_ line: [String: Any]) {
        Task {
            do {
                try await session.request(line)
            } catch ChatFailure.refused(let why) {
                problemWithSend = why
            } catch {}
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
/// sent: each message in outline, what it waits for, Send Now, and in its
/// menu Edit, Move Up, Move Down and Remove. What was written without a
/// connection waits here too, on this phone, until it goes.
struct ChatQueue: View {
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    @Environment(\.theme) private var theme
    @State private var all = false

    private var moves: Bool { feed.state?.can.contains("move") == true }
    private var working: Bool { feed.busy }

    /// Whether anything waits: the list gives the queue its row only then.
    static func shows(_ feed: ChatFeed) -> Bool {
        !feed.queued.isEmpty || feed.editing != nil || !feed.outbox.isEmpty
    }

    var body: some View {
        let queued = feed.queued
        let held = feed.state?.held
        VStack(alignment: .trailing, spacing: 14) {
            if let held, !queued.isEmpty { heldLine(held) }
            if queued.count >= 2 && moves && working && held == nil {
                HStack(spacing: 14) {
                    Text("\(queued.count) waiting").foregroundStyle(.secondary)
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
                if let editing = feed.editing, editing.id == nil, editing.place == at { beingChanged }
                message(item, at: at, of: queued.count, held: held != nil)
            }
            if let editing = feed.editing, editing.id == nil, editing.place >= shown.count { beingChanged }
            if let editing = feed.editing, editing.id != nil { beingChanged }
            if queued.count > 3 {
                Button(all ? "Show Fewer" : "\(queued.count - 3) more wait · Show All") {
                    withAnimation(.snappy) { all.toggle() }
                }
                .font(.footnote).foregroundStyle(.secondary).buttonStyle(.plain).frame(minHeight: 32)
            }
            ForEach(feed.outbox) { entry in
                VStack(alignment: .trailing, spacing: 4) {
                    outline(Text(verbatim: entry.text.isEmpty ? String(localized: "A file") : entry.text))
                    Label(
                        feed.ready ? "Sending…" : "Waits for the connection",
                        systemImage: feed.ready ? "arrow.up.circle" : "wifi.slash"
                    )
                    .font(.footnote).foregroundStyle(.secondary).frame(minHeight: 32)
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

    /// Words that wait, in a dashed outline where the message will stand.
    private func outline(_ words: Text) -> some View {
        words.chatFont(size: ChatType.text).foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
            .padding(.horizontal, 14).padding(.vertical, 10)
            .overlay {
                RoundedRectangle(cornerRadius: 18)
                    .strokeBorder(
                        Color(rgb: theme.foreground).opacity(0.32), style: StrokeStyle(lineWidth: 1, dash: [4, 3]))
            }
    }

    /// Why what waits does not go by itself, with Resume and Clear All.
    private func heldLine(_ why: String) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "pause.circle").foregroundStyle(Ink.waitingText)
            Text(verbatim: ChatWords.local(why)).font(.subheadline).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 6)
            Button("Clear All") {
                for item in feed.queued { feed.ask(["do": "drop", "id": item.id]) }
            }
            .font(.subheadline).foregroundStyle(.secondary).accessibilityIdentifier("chat-queue-clear")
            Button("Resume") { feed.ask(["do": "go"]) }
                .font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue)
                .accessibilityIdentifier("chat-queue-resume")
        }
        .buttonStyle(.plain)
        .padding(.horizontal, Measure.inset).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }

    /// The message being changed is in the field: Send puts it back here.
    private var beingChanged: some View {
        HStack(spacing: 14) {
            Text("Being changed in the field. Send puts it back here.").foregroundStyle(.secondary)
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
            outline(
                files > 0
                    ? Text("\(Self.words(item))  \(Image(systemName: "paperclip")) \(files)")
                    : Text(verbatim: Self.words(item)))
            HStack(spacing: 14) {
                Label(held ? "Waits" : "Sent when the turn ends", systemImage: "clock").foregroundStyle(.secondary)
                if moves {
                    Button("Send Now") { feed.ask(["do": "now", "id": item.id]) }
                        .fontWeight(.medium).foregroundStyle(Brand.blue)
                        .accessibilityIdentifier("chat-queue-now-\(at)")
                }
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
                    Button("Remove", systemImage: "trash", role: .destructive) {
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
            .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(.leading, 24)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-queue-card-\(at)")
    }
}
