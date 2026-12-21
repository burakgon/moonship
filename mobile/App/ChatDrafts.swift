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
struct ChatDraftExtras: Equatable {
    var quotes: [ChatValue] = []
    var files: [ChatValue] = []
    var empty: Bool { quotes.isEmpty && files.isEmpty }
}

extension ChatFeed {
    /// Whether the chat keeps the field's draft beside the conversation.
    var keepsDraft: Bool { state?.can.contains("draft") == true }

    /// The field changed by the person's hand: the chat is told a moment
    /// after they stop, at once when it was emptied.
    func typed() {
        typedAt = .now
        guard keepsDraft else { return }
        tellDraft?.cancel()
        let emptied = draft.isEmpty && extras.empty
        tellDraft = Task { [weak self] in
            if !emptied { try? await Task.sleep(for: .milliseconds(900)) }
            guard !Task.isCancelled, let self else { return }
            self.sayDraft()
        }
    }

    /// Says what the field holds now, as this phone has it.
    func sayDraft() {
        guard keepsDraft else { return }
        var line: [String: Any] = ["do": "draft", "text": String(draft.prefix(1 << 20))]
        if !extras.quotes.isEmpty { line["quotes"] = extras.quotes.map(\.anyValue) }
        if !extras.files.isEmpty { line["files"] = extras.files.map(\.anyValue) }
        saidDraft = draft
        Task { try? await session.request(line) }
    }

    /// A draft another window or phone wrote: it stands in the field unless
    /// the person is writing here now, whose words are never written over.
    func draftArrived(_ told: ChatDraft) {
        guard told != heard else { return }
        heard = told
        // This phone's own, come back.
        if told.by == session.by && told.text == saidDraft { return }
        let writing = typedAt.map { Date.now.timeIntervalSince($0) < 4 } ?? false
        if writing && !draft.isEmpty { return }
        if told.empty {
            // A field emptied elsewhere: older words here go too.
            if !writing { draft = "" }
            extras = ChatDraftExtras()
            return
        }
        draft = told.text
        extras = ChatDraftExtras(quotes: told.quotes, files: told.files)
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

/// The messages that wait, as cards above the field, the next to go first:
/// each can go now, be changed, move, or be taken out. With the keyboard
/// up they fold to one line, "3 waiting".
struct ChatQueue: View {
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    /// The field has the keyboard: the cards fold.
    let typing: Bool
    @Environment(\.theme) private var theme
    @State private var all = false
    @State private var unfolded = false

    private var moves: Bool { feed.state?.can.contains("move") == true }
    private var working: Bool { feed.busy }

    var body: some View {
        let queued = feed.queued
        let held = feed.state?.held
        if !queued.isEmpty || feed.editing != nil {
            VStack(spacing: 6) {
                if let held, !queued.isEmpty { heldLine(held, count: queued.count) }
                if feed.editing != nil {
                    Button("Cancel Edit") { feed.putBack() }
                        .font(.subheadline.weight(.medium)).frame(minHeight: 44)
                        .accessibilityIdentifier("chat-cancel-edit")
                }
                if typing && !unfolded && queued.count > 0 {
                    Button {
                        withAnimation(.snappy) { unfolded = true }
                    } label: {
                        HStack(spacing: 8) {
                            Image(systemName: "text.append").chatFont(size: 13)
                            Text(queued.count == 1 ? "1 waiting" : "\(queued.count) waiting")
                                .chatFont(size: 14, weight: .medium)
                            Text(verbatim: queued.first.map { Self.words($0) } ?? "").chatFont(size: 14)
                                .foregroundStyle(Ink.secondary).lineLimit(1)
                            Spacer(minLength: 4)
                            Image(systemName: "chevron.up").chatFont(size: 11, weight: .semibold)
                        }
                        .foregroundStyle(.primary)
                        .padding(.horizontal, 14).frame(minHeight: 36).contentShape(.rect)
                        .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
                    }
                    .buttonStyle(.plain)
                    .accessibilityIdentifier("chat-queue-folded")
                } else {
                    if queued.count >= 2 && moves && working && held == nil {
                        HStack {
                            Text("\(queued.count) waiting").chatFont(size: 13.5).foregroundStyle(Ink.secondary)
                            Spacer()
                            Button("Send All Now") {
                                for item in queued { feed.ask(["do": "now", "id": item.id]) }
                            }
                            .chatFont(size: 13.5, weight: .semibold).accessibilityIdentifier("chat-queue-send-all")
                        }
                        .padding(.horizontal, 16)
                    }
                    let shown = all ? queued : Array(queued.prefix(3))
                    ForEach(Array(shown.enumerated()), id: \.element.id) { at, item in
                        if let editing = feed.editing, editing.id == nil, editing.place == at { beingChanged }
                        card(item, at: at, of: queued.count)
                    }
                    if let editing = feed.editing, editing.id == nil, editing.place >= shown.count { beingChanged }
                    if queued.count > 3 {
                        Button(all ? "Show Fewer" : "\(queued.count - 3) more wait · Show All") {
                            withAnimation(.snappy) { all.toggle() }
                        }
                        .chatFont(size: 13.5).foregroundStyle(Ink.secondary)
                    }
                }
            }
            .padding(.horizontal, 12).padding(.bottom, 6)
            .onChange(of: typing) { if !typing { unfolded = false } }
        }
    }

    /// A waiting message's words, its sender before them where the person
    /// did not write it, as the window's queue: "Pull requests: An update…".
    static func words(_ item: ChatItem, words: ChatWords = .shared) -> String {
        let text = item.text.isEmpty ? String(localized: "A file") : item.text
        guard let sender = item.sender else { return text }
        return words.sender(sender) + ": " + text
    }

    /// Why what waits does not go by itself, with Resume and Clear All.
    private func heldLine(_ why: String, count: Int) -> some View {
        HStack(spacing: 10) {
            Image(systemName: "pause.circle").foregroundStyle(Ink.waitingText)
            Text(verbatim: ChatWords.local(why)).chatFont(size: 14).fixedSize(horizontal: false, vertical: true)
            Spacer(minLength: 6)
            Button("Clear All") {
                for item in feed.queued { feed.ask(["do": "drop", "id": item.id]) }
            }
            .chatFont(size: 14).foregroundStyle(Ink.secondary).accessibilityIdentifier("chat-queue-clear")
            Button("Resume") { feed.ask(["do": "go"]) }
                .chatFont(size: 14, weight: .semibold).accessibilityIdentifier("chat-queue-resume")
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
        .background(Ink.waiting.opacity(0.10), in: .rect(cornerRadius: 12))
    }

    private var beingChanged: some View {
        Text("Being changed in the field. Send puts it back here.")
            .chatFont(size: 13.5).foregroundStyle(Ink.secondary)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 14).frame(minHeight: 36)
            .background(Ink.working.opacity(0.10), in: .rect(cornerRadius: 12))
    }

    /// A message that waits (0.31): what it waits for, its words, and
    /// Send now, Edit and Remove in words.
    private func card(_ item: ChatItem, at: Int, of count: Int) -> some View {
        let files = (item["files"]?.array ?? []).count
        return VStack(alignment: .leading, spacing: 6) {
            HStack(spacing: 6) {
                Image(systemName: "clock").chatFont(size: 12)
                Text(feed.state?.held == nil ? "Waits for the turn's end" : "Waits")
                    .chatFont(size: 13, weight: .medium)
                Spacer(minLength: 4)
                if moves && count > 1 {
                    Menu {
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
                    } label: {
                        Text("Move").chatFont(size: 13).frame(minHeight: 28).contentShape(.rect)
                    }
                    .accessibilityIdentifier("chat-queue-menu-\(at)")
                }
            }
            .foregroundStyle(Ink.secondary)
            HStack(spacing: 6) {
                Text(verbatim: Self.words(item)).chatFont(size: 14.5)
                    .lineLimit(3).frame(maxWidth: .infinity, alignment: .leading)
                if files > 0 {
                    Label("\(files)", systemImage: "paperclip").labelStyle(.titleAndIcon).chatFont(size: 12)
                        .foregroundStyle(Ink.secondary).fixedSize()
                }
            }
            HStack(spacing: 16) {
                if moves {
                    Button("Send now") { feed.ask(["do": "now", "id": item.id]) }
                        .fontWeight(.semibold).accessibilityIdentifier("chat-queue-now-\(at)")
                }
                Button("Edit") { feed.change(item) }.accessibilityIdentifier("chat-queue-edit-\(at)")
                Button("Remove") { feed.ask(["do": "drop", "id": item.id]) }
                    .accessibilityIdentifier("chat-queue-remove-\(at)")
                Spacer(minLength: 0)
            }
            .chatFont(size: 14).foregroundStyle(.primary).frame(minHeight: 30)
        }
        .padding(.horizontal, 14).padding(.vertical, 8)
        .background(Color(rgb: theme.foreground).opacity(0.06), in: .rect(cornerRadius: 12))
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-queue-card-\(at)")
    }
}
