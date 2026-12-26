import MoonshipBridge
import SwiftUI

/// What is asked of the messages that wait and of those that were not sent, each once,
/// however quickly a finger comes twice; and those that were just taken out or dismissed,
/// which can be brought back for a minute, or until the next message goes (0.48).
struct ChatTaken {
    /// One that went. What one `press` took goes back by one Undo.
    struct One: Equatable {
        let message: ChatItem
        let press: Int
        let place: Int
        let held: Bool
        /// It comes back into the field, where it cannot wait as it did.
        let field: Bool
        let dismissed: Bool
        /// It waited here, for the connection.
        var entry: ChatOutbox.Entry?
    }
    fileprivate(set) var gone = [One]()
    /// What is asked about a message and not answered yet: whether it leaves by that.
    fileprivate var asked = [String: Bool]()
    fileprivate var presses = 0

    /// The next message goes: nothing is brought back any more.
    @MainActor mutating func forget() {
        gone.compactMap(\.entry).forEach(ChatOutbox.forget)
        gone = []
    }

    /// What Undo brings back now: all that the last press took.
    var last: [One] {
        let press = gone.map(\.press).max()
        return gone.filter { $0.press == press }
    }

    /// What the line over the field says of it.
    var words: String {
        let last = last
        guard let one = last.first else { return "" }
        let name = Self.name(one.message)
        if last.count > 1 { return String(localized: "\(last.count) messages not sent.") }
        if let name {
            return one.dismissed ? String(localized: "Dismissed: “\(name)”") : String(localized: "Not sent: “\(name)”")
        }
        return one.dismissed ? String(localized: "Dismissed: a quote") : String(localized: "Not sent: a quote")
    }

    /// Which message it was, by its first words, without a quote it begins with; where it
    /// has none by its first file. None for a quote alone.
    static func name(_ message: ChatItem) -> String? {
        let lines = message.text.split(whereSeparator: \.isNewline).map { $0.trimmingCharacters(in: .whitespaces) }
        let first = lines.drop { $0.isEmpty || $0.hasPrefix(">") }.first
        let file = (message["files"]?.array ?? []).compactMap { $0["name"]?.string }.first
        guard let words = first ?? file else { return nil }
        guard words.count > 40 else { return words }
        return words.prefix(40).trimmingCharacters(in: .whitespaces) + "…"
    }

    /// How long it takes for what is under a finger to be what was meant.
    fileprivate static let moment = Duration.milliseconds(400)
    /// How long it can be brought back.
    fileprivate static let minute = Duration.seconds(60)
}

extension ChatFeed {
    /// The chat lets go of a message that was not sent, and puts another in its place.
    var takesPlace: Bool { state?.can.contains("instead") == true }

    /// Something is asked about a message and not answered yet, or it is on its way once more.
    func asks(about message: ChatItem) -> Bool {
        taken.asked[message.id] != nil || outbox.contains { $0.replaces == message.id }
    }

    /// Whether a touch on one that waits is meant for it. Just after others wait than before,
    /// the one under the finger may have come there meanwhile.
    var meant: Bool { queueMoved.map { ContinuousClock.now - $0 >= ChatTaken.moment } ?? true }

    /// The same for what stands under a message that was not sent: the one before it may
    /// have gone by the press before.
    private func once() -> Bool {
        if let last = pressedBelow, ContinuousClock.now - last < ChatTaken.moment { return false }
        pressedBelow = .now
        return true
    }

    /// Send Now.
    func now(_ message: ChatItem) {
        guard !asks(about: message) else { return }
        ask(message, "now")
    }

    /// Don't Send, on one or on all that wait.
    func takeOut(_ messages: [ChatItem]) {
        let queue = state?.queue ?? []
        let held = state?.held != nil, helper = state?["helper"]?.bool == true
        let waits = held ? takesPlace && !helper : helper || state?.can.contains("move") == true
        taken.presses += 1
        for message in messages where taken.asked[message.id] != true {
            // Another's words are never sent again as if they were the person's.
            leaves(
                .init(
                    message: message, press: taken.presses, place: queue.firstIndex(of: message.id) ?? queue.count,
                    held: held, field: !waits || message.sender != nil, dismissed: false))
        }
    }

    /// One that was not sent goes from the chat.
    func dismiss(_ message: ChatItem) {
        guard once(), !asks(about: message) else { return }
        taken.presses += 1
        leaves(.init(message: message, press: taken.presses, place: 0, held: false, field: true, dismissed: true))
    }

    /// The words and the files of one that was not sent go into the field, before what is
    /// written there: at once, for the chat may let go of it over a line that breaks
    /// before that is heard here. Refused, they stay, and another press finds them there.
    func edit(_ message: ChatItem) {
        guard once(), !asks(about: message) else { return }
        let files = message["files"]?.array ?? []
        let there = !message.text.isEmpty && draft.hasPrefix(message.text) && files.allSatisfy(extras.files.contains)
        if there { goesOn = true } else { comesBack(message) }
        ask(message, "drop")
    }

    /// One that was not sent, or that may have arrived, goes once more, with the same files:
    /// in its place, where the chat has that.
    func sendAgain(_ message: ChatItem, chat: String) {
        let extras = ChatDraftExtras(files: message["files"]?.array ?? [])
        guard takesPlace else { return send(message.text, extras: extras, after: false, chat: chat) }
        guard once(), !asks(about: message) else { return }
        goOn(with: chat)
        var entry = ChatOutbox.Entry(key: UUID().uuidString, text: message.text, when: "now")
        entry.extras = extras.empty ? nil : extras
        entry.replaces = message.id
        send(entry)
    }

    private func comesBack(_ message: ChatItem) {
        giveBack(ChatShared(message.text, ChatDraftExtras(files: message["files"]?.array ?? [])))
        goesOn = true
    }

    private func leaves(_ one: ChatTaken.One) {
        ask(one.message, "drop") { [self] in left(one) }
    }

    private func left(_ one: ChatTaken.One) {
        taken.gone.append(one)
        Task { [weak self] in
            try? await Task.sleep(for: ChatTaken.minute)
            guard let self, let at = taken.gone.firstIndex(of: one) else { return }
            taken.gone.remove(at: at).entry.map(ChatOutbox.forget)
        }
    }

    /// One that waited for the connection was taken out of those that do. `dismissed`: nobody can
    /// say that it was not sent.
    func tookOut(_ entry: ChatOutbox.Entry, dismissed: Bool) {
        let files = (entry.chosen ?? []).map { ChatValue.object(["name": .string($0)]) }
        let message: [String: ChatValue] = [
            "id": .string(entry.key), "kind": .string("user"), "text": .string(entry.typed),
            "files": .array(files + (entry.extras?.files ?? [])),
        ]
        guard let message = ChatItem(.object(message)) else { return }
        taken.presses += 1
        left(
            .init(
                message: message, press: taken.presses, place: 0, held: false, field: false, dismissed: dismissed,
                entry: entry))
    }

    private func ask(_ message: ChatItem, _ request: String, done: @escaping @MainActor () -> Void = {}) {
        taken.asked[message.id] = request != "now"
        problemWithSend = nil
        Task {
            let did = await ask(["do": request, "id": message.id]).value
            taken.asked[message.id] = nil
            if did { done() }
        }
    }

    /// What the last press took is where it was again: at its place among those that wait,
    /// held as it was, or in the field.
    func undoTaken() {
        // A second touch is for this Undo, too, and not for what went before it.
        guard once() else { return }
        // A message to an older program lets go of all that is held by now.
        let field = state?.held != nil && !takesPlace
        let back = taken.last.sorted { $0.place < $1.place }
        taken.gone.removeAll(where: back.contains)
        for entry in back.compactMap(\.entry) { send(entry) }
        for one in back where !one.field && !field && one.entry == nil {
            var entry = ChatOutbox.Entry(key: UUID().uuidString, text: one.message.text, when: "after")
            if let files = one.message["files"]?.array, !files.isEmpty { entry.extras = ChatDraftExtras(files: files) }
            entry.place = one.place
            entry.hold = one.held ? true : nil
            send(entry)
        }
        for one in back.reversed() where one.entry == nil && (one.field || field) { comesBack(one.message) }
    }
}

/// What was just taken out of those that wait, or dismissed, with the way back.
struct ChatTakenLine: View {
    let feed: ChatFeed
    @Environment(\.dynamicTypeSize) private var size

    var body: some View {
        // At the largest sizes Undo goes under the words.
        let large = size.isAccessibilitySize
        let layout =
            large ? AnyLayout(VStackLayout(alignment: .leading, spacing: 0)) : AnyLayout(HStackLayout(spacing: 10))
        layout {
            Text(verbatim: feed.taken.words).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("chat-taken")
            if !large { Spacer(minLength: 0) }
            Button {
                feed.undoTaken()
            } label: {
                Text("Undo").fontWeight(.semibold).frame(minHeight: 32).contentShape(.rect)
            }
            .buttonStyle(.plain).foregroundStyle(Brand.blue).fixedSize()
            .accessibilityIdentifier("chat-taken-undo")
        }
        .font(.footnote).padding(.horizontal, 4)
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}
