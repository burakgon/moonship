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
    /// The queue was held as it left: it is again as it goes back (0.48).
    var held: Bool?
    /// It keeps its place in the queue, and the chat lets nothing of that go meanwhile (0.50).
    var holds: Bool?

    /// It stands in the field alone, not among those that wait.
    var isAway: Bool { moves || holds == true }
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
            let remark = quote["remark"]?.string.map { "\n\n" + $0 } ?? ""
            return lines.map { "> " + $0 }.joined(separator: "\n") + remark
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
                try await session.request(["do": "draft"].merging(draft.line) { $1 }.merging(draftKeys) { $1 }, again: false)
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

    /// The repository is cloned for what waits, or its folder waits for the yes: nothing
    /// works, and nothing goes before that.
    var early: Bool { state.map { $0.clone != nil || [.clone, .trust].contains($0.waitsFor) } ?? false }

    /// A waiting message into the field to be changed. The chat holds its place
    /// meanwhile, and all that waits with it; one of before that moves messages
    /// has it leave the queue and go back, else it is changed where it waits.
    func change(_ item: ChatItem) {
        guard editing == nil else {
            problemWithSend = String(localized: "Send or put back the one being edited first.")
            return
        }
        let holds = state?.can.contains("change") == true
        let moves = !holds && state?.can.contains("move") == true
        openWaiting.remove(item.id)
        editing = ChatEditing(
            id: item.id, moves: moves, place: state?.queue.firstIndex(of: item.id) ?? 0, text: item.text,
            files: item["files"]?.array ?? [], before: draft, card: writing.card, leaves: moves,
            held: moves && state?.held != nil && takesPlace ? true : nil, holds: holds ? true : nil)
        draft = item.text
        typed()
        takeOut()
    }

    /// What is said where a message went on while it was changed.
    static var wentOn: String { String(localized: "It went to the agent before it could be edited.") }

    /// Where among those that wait the one being changed stands.
    var changedAt: Int? {
        editing.map { $0.holds == true ? state?.queue.firstIndex(of: $0.id) ?? $0.place : $0.place }
    }

    /// The message being changed leaves the queue, or it would go meanwhile
    /// as it was. Where the chat has not said that it did, that is asked for
    /// again over the next connection, also by an app that was started anew.
    /// One whose place is held is held anew over each: that ends with the
    /// connection it was asked over.
    func takeOut() {
        guard let editing, editing.leaves || editing.holds == true, leaving != editing.id else { return }
        leaving = editing.id
        Task {
            defer { leaving = nil }
            do {
                try await session.request(
                    editing.holds == true
                        ? ["do": "change", "id": editing.id, "by": UIDevice.current.name]
                        : ["do": "drop", "id": editing.id])
            } catch ChatFailure.refused(let why) {
                if editing.holds == true {
                    // It waits still, and may not be changed, as where another device does.
                    let waits = session.state?.queue.contains(editing.id) == true
                    return wentAsItWas(editing.id, waits ? why : Self.wentOn)
                }
                // One that is not there at all had left the queue before.
                if session.item(editing.id) != nil { return wentAsItWas(editing.id, Self.wentOn) }
            } catch { return }
            if self.editing?.id == editing.id { self.editing?.leaves = false }
        }
    }

    /// The agent has it: it is not sent again. What was made of it here is a
    /// message of its own.
    private func wentAsItWas(_ id: String, _ why: String) {
        guard let editing, editing.id == id else { return }
        let changed = ChatWriting.joined([draft == editing.text ? "" : draft])
        restore(editing)
        problemWithSend = why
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
        // Those that wait with it go on.
        if editing.holds == true {
            Task { try? await session.request(["do": "change", "id": editing.id, "end": true]) }
        }
        // One that is changed where it waits still is there as it was.
        if editing.moves { saveChange(editing.text) } else { restore(editing) }
    }

    /// Has the chat put one that waits at `place` of those that are seen to wait:
    /// the one whose place is held is none of them.
    @discardableResult func move(_ id: String, to place: Int) -> Task<Bool, Never> {
        let others = (state?.queue ?? []).filter { $0 != id }
        let held = editing.flatMap { $0.holds == true ? others.firstIndex(of: $0.id) : nil }
        return ask(["do": "move", "id": id, "place": held.map { place >= $0 ? place + 1 : place } ?? place])
    }

    /// The changed words go where the message waited, as any message does:
    /// kept on this phone until the chat has taken them.
    func saveChange(_ words: String) {
        guard let editing else { return }
        var entry = ChatOutbox.Entry(key: UUID().uuidString, text: words, when: "after")
        if editing.moves {
            if !editing.files.isEmpty { entry.extras = ChatDraftExtras(files: editing.files) }
            entry.place = editing.place
            entry.hold = editing.held
            if editing.leaves { entry.instead = editing.id }
        } else {
            (entry.edits, entry.was) = (editing.id, editing.text)
        }
        send(entry)
        restore(editing)
    }

    /// Whether what is pressed now can be done now. It is meant for the conversation as it stands there: a copy
    /// of it, or one whose computer is out of reach, may have gone on since, and be another by the time that is
    /// there again. A message alone waits for it.
    func acts() -> Bool {
        if !ready { problemWithSend = Self.notYet }
        return ready
    }
    static var notYet: String { String(localized: "That was not done: the chat is not up to date yet. Press again once it is.") }

    /// Whether the chat took it: its refusal is said over the field. Where the connection is lost it is not
    /// done later.
    @discardableResult func ask(_ line: [String: Any]) -> Task<Bool, Never> {
        Task {
            guard acts() else { return false }
            do {
                try await session.request(line, again: false)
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
/// go before its turn, and in its menu Edit, Copy and Don’t Send. Held, one is
/// moved among the others. What was written without a connection waits here too,
/// on this phone, until it goes. While the folder of the chat is still on its way
/// all of it waits for that, and each says what can be done with it in words.
struct ChatQueue: View {
    /// The computer its chat is on.
    let host: Computer
    let feed: ChatFeed
    let menus: QueueMenus
    @Environment(Fleet.self) private var fleet
    @Environment(\.theme) private var theme
    @Environment(\.dynamicTypeSize) private var type
    @State private var all = false
    @State private var carry = QueueCarry()
    /// How tall each message is, and the line of the one being changed.
    @State private var tall = [String: CGFloat]()

    private static let gap: CGFloat = 14
    private static let space = "chat-queue"
    private static let changed = "changed"

    /// The message that is held, or glides to its place.
    private var held: HeldMessage? { carry.held }
    private var moves: Bool { feed.state?.can.contains("move") == true }
    /// One can go before its turn: into the turn at work, where the agent
    /// reads a message meanwhile, or past what holds the queue.
    private var goes: Bool {
        guard moves else { return false }
        return switch feed.state?.waitsFor {
        case .clone?, .trust?, .edit?: false
        default: feed.busy && feed.steers || feed.state?.held != nil
        }
    }
    /// Those that go by themselves: one written for another folder is asked about.
    private func go(_ queued: [ChatItem]) -> [ChatItem] { queued.filter { $0.written == nil } }
    /// No turn has to end for what waits: its agent sleeps, or asks what comes
    /// before its first turn, as whether it may work in the folder.
    private var noTurn: Bool { feed.items.contains(where: ChatNote.sleeps) || feed.busy && !feed.works }

    /// Whether anything waits: the list gives the queue its row only then.
    static func shows(_ feed: ChatFeed) -> Bool {
        !feed.queued.isEmpty || feed.editing != nil || !feed.outbox.isEmpty
    }

    /// Those that wait beyond the first ones, which a press shows.
    static func more(_ count: Int) -> LocalizedStringResource {
        count == 1 ? "1 more waits · Show All" : "\(count) more wait · Show All"
    }

    var body: some View {
        let queued = carry.shown(feed)
        let paused = paused(queued)
        VStack(alignment: .trailing, spacing: Self.gap) {
            if let paused, !queued.isEmpty { heldLine(paused) }
            if go(queued).count >= 2 && goes && paused == nil {
                line {
                    Text("\(queued.count) waiting").foregroundStyle(Ink.secondary)
                    Button("Send All Now") {
                        for item in go(queued) { feed.ask(feed.session.seen(["do": "now", "id": item.id])) }
                    }
                    .fontWeight(.medium).foregroundStyle(Brand.blue)
                    .accessibilityIdentifier("chat-queue-send-all")
                }
                .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
            }
            let shown = all ? queued : Array(queued.prefix(3))
            VStack(alignment: .trailing, spacing: Self.gap) {
                ForEach(Array(shown.enumerated()), id: \.element.id) { at, item in
                    if feed.editing?.isAway == true, feed.changedAt == at { beingChanged }
                    message(
                        item, at: at, among: shown.map(\.id), of: queued.count,
                        waits: paused != nil || noTurn || feed.state?.waitsFor != nil)
                }
                if let editing = feed.editing, !editing.isAway || (feed.changedAt ?? 0) >= shown.count { beingChanged }
            }
            .coordinateSpace(.named(Self.space))
            if queued.count > 3 {
                Button(all ? "Show Fewer" : Self.more(queued.count - 3)) {
                    withAnimation(.snappy) { all.toggle() }
                }
                .font(.footnote).foregroundStyle(Ink.secondary).buttonStyle(.plain).frame(minHeight: 32)
            }
            ForEach(feed.outbox) { entry in
                VStack(alignment: .trailing, spacing: 4) {
                    outline(
                        Self.words(entry.extras?.quoted(entry.typed) ?? entry.typed, files: entry.count), id: entry.key)
                    line {
                        Label {
                            if feed.ready, let part = feed.sentParts[entry.key] {
                                Text("Sending… \(ChatPinch.percent(Int(part * 100)))").monospacedDigit()
                            } else if feed.ready {
                                Text("Sending…")
                            } else if host.online {
                                Text("Waits for the connection")
                            } else {
                                Text("Goes when \(host.profile.name) is back")
                            }
                        } icon: {
                            Image(systemName: feed.ready ? "arrow.up.circle" : "wifi.slash")
                        }
                        .foregroundStyle(Ink.secondary)
                        if feed.waitsHere(entry) { menu(entry) }
                    }
                    .font(.footnote).buttonStyle(.plain).frame(minHeight: 32)
                }
                .frame(maxWidth: .infinity, alignment: .trailing)
                .padding(.leading, 24)
                .accessibilityElement(children: .contain)
                .accessibilityIdentifier("chat-outbox-card")
            }
        }
        .frame(maxWidth: .infinity, alignment: .trailing)
        .sensoryFeedback(trigger: held?.id) { _, id in
            id != nil && Preferences.shared.haptics ? .impact(weight: .medium) : nil
        }
        .sensoryFeedback(trigger: held?.place) { was, now in
            was != nil && now != nil && Preferences.shared.haptics ? .selection : nil
        }
        .onChange(of: feed.queued.map(\.id)) { carry.told() }
    }

    /// A message as it is taken from among those that are shown.
    private func taken(_ id: String, among ids: [String]) -> HeldMessage? {
        guard moves else { return nil }
        let line = feed.editing.map { editing in
            HeldMessage.Line(
                place: editing.isAway ? feed.changedAt ?? ids.count : ids.count, tall: tall[Self.changed] ?? 0)
        }
        return HeldMessage(id, of: ids, tall: ids.map { tall[$0] ?? 0 }, gap: Self.gap, line: line)
    }

    /// A waiting message's words, its sender before them where the person
    /// did not write it, as the window's queue: "Pull requests: An update…".
    static func words(_ item: ChatItem, words: ChatWords = .shared) -> String {
        let text = item.text.isEmpty ? String(localized: "A file") : item.text
        guard let sender = item.sender else { return text }
        return words.sender(sender) + ": " + text
    }

    /// The same with how many files go along, from its first line that has words on.
    private static func words(_ words: String, files: Int) -> Text {
        let words = words.isEmpty ? String(localized: "A file") : words.trimmingCharacters(in: .whitespacesAndNewlines)
        return files > 0 ? Text("\(words)  \(Image(systemName: "paperclip")) \(files)") : Text(verbatim: words)
    }

    /// Words that wait, in a dashed outline where the message will stand.
    private func outline(_ words: Text, id: String) -> some View {
        WaitingWords(words: words, open: feed.openWaiting.contains(id)) {
            if feed.openWaiting.remove(id) == nil { feed.openWaiting.insert(id) }
        }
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

    /// Why nothing of it goes, in the words of the chat's program. The files of a message that
    /// are still on their way are said under it.
    private func paused(_ queued: [ChatItem]) -> String? {
        guard let why = feed.state?.held else { return nil }
        return why.hasPrefix("Waits for ") && queued.contains { !$0.awaits.isEmpty } ? nil : why
    }

    /// Why what waits does not go by itself, with Resume and Clear All.
    private func heldLine(_ why: String) -> some View {
        line(10, .leading) {
            HStack(spacing: 10) {
                Image(systemName: "pause.circle").foregroundStyle(Ink.waitingText)
                Text(verbatim: ChatWords.local(why)).font(.subheadline).fixedSize(horizontal: false, vertical: true)
            }
            if !type.isAccessibilitySize { Spacer(minLength: 6) }
            // Undo stands over the field then.
            Button("Clear All") { feed.takeOut(feed.queued) }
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
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            tall[Self.changed] = $0
        }
        .offset(y: held?.way(of: nil) ?? 0)
    }

    /// A message that waits: its words in outline, by which it is held; under
    /// them what it waits for, Send Now, and its menu.
    private func message(_ item: ChatItem, at: Int, among ids: [String], of count: Int, waits: Bool) -> some View {
        let files = (item["files"]?.array ?? []).count
        let lifted = held?.id == item.id
        // While the chat has not answered what was asked about it, nothing is asked again.
        let asked = feed.asks(about: item)
        return VStack(alignment: .trailing, spacing: 4) {
            outline(Self.words(Self.words(item), files: files), id: item.id)
                .contentShape(.rect(cornerRadius: 18))
                .background { QueueMenus.Mark(menus: menus) }
                .onTapGesture { if feed.meant, !asked { menus.open(item.id) } }
                .gesture(
                    HoldToMove(among: Self.space, reach: { carry.reach }) { step, y in
                        let asks = carry.hold(step, y, item.id, of: feed) { taken(item.id, among: ids) }
                        if asks { menus.open(item.id) }
                    }
                )
                .accessibilityActions { steps(item, at: at, of: count) }
            Group {
                if let by = item.changing {
                    Label("Being changed on \(NameWords.on(ReviewSource.visible(by)))", systemImage: "pencil")
                        .foregroundStyle(Ink.secondary).frame(minHeight: 32)
                        .accessibilityIdentifier("chat-queue-changing-\(at)")
                } else if let folder = item.written {
                    elsewhere(item, folder, at: at, asked: asked)
                } else if feed.early || !item.awaits.isEmpty {
                    comes(item, at: at, asked: asked)
                } else {
                    line {
                        Label(why(waits), systemImage: "clock").foregroundStyle(Ink.secondary)
                        HStack(spacing: 14) {
                            if goes {
                                Button("Send Now") { if feed.meant { feed.now(item) } }
                                    .fontWeight(.medium).foregroundStyle(asked ? Ink.tertiary : Brand.blue)
                                    .disabled(asked).accessibilityIdentifier("chat-queue-now-\(at)")
                            }
                            menu(item, at: at, of: count).disabled(asked)
                        }
                    }
                    .frame(minHeight: 32)
                }
            }
            .font(.footnote).buttonStyle(.plain)
        }
        .background {
            if lifted {
                RoundedRectangle(cornerRadius: 24).fill(Color(rgb: theme.background)).padding(-6)
                    .shadow(color: .black.opacity(0.28), radius: 12, y: 5)
            }
        }
        .scaleEffect(lifted ? 1.02 : 1, anchor: .trailing)
        .frame(maxWidth: .infinity, alignment: .trailing)
        .padding(.leading, 24)
        .onGeometryChange(for: CGFloat.self) {
            $0.size.height
        } action: {
            tall[item.id] = $0
        }
        .offset(y: held?.way(of: item.id) ?? 0)
        .zIndex(lifted ? 1 : 0)
        .accessibilityElement(children: .contain)
        .accessibilityIdentifier("chat-queue-card-\(at)")
    }

    /// What one that waits waits for.
    private func why(_ waits: Bool) -> LocalizedStringKey {
        if feed.editing?.holds == true { return "Waits for the one you are changing." }
        return waits ? "Waits" : "Sent when the turn ends"
    }

    /// One that waits for the folder, or for files of its own; those are said.
    private func comes(_ item: ChatItem, at: Int, asked: Bool) -> some View {
        VStack(alignment: .trailing, spacing: 0) {
            if let first = item.awaits.first {
                let from = NameWords.from(ReviewSource.visible(first.from))
                Label {
                    if item.awaits.count == 1 {
                        Text("Waits for \(ReviewSource.visible(first.name)) from \(from)")
                    } else {
                        Text("Waits for \(item.awaits.count) files from \(from)")
                    }
                } icon: {
                    Image(systemName: "clock")
                }
                .foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("chat-queue-awaits-\(at)")
            }
            line(20) { ways(item, at: at, asked: asked) }.frame(minHeight: 36)
        }
        .font(.subheadline)
    }

    /// One that was written while the conversation worked in another folder: both are
    /// said, and it goes to the new one by a press alone.
    private func elsewhere(_ item: ChatItem, _ folder: String, at: Int, asked: Bool) -> some View {
        VStack(alignment: .trailing, spacing: 0) {
            Group {
                let was = ReviewSource.visible(fleet.short(folder, on: host))
                if let now = feed.session.folder.map({ ReviewSource.visible(fleet.short($0, on: host)) }) {
                    Text("It works in \(now) now. This was written for \(was).")
                } else {
                    Text("This was written for \(was).")
                }
            }
            .foregroundStyle(Ink.waitingText).multilineTextAlignment(.trailing)
            .fixedSize(horizontal: false, vertical: true)
            .accessibilityIdentifier("chat-queue-elsewhere-\(at)")
            line(20) {
                Button("Send") { if feed.meant { feed.now(item) } }
                    .fontWeight(.medium).foregroundStyle(asked ? Ink.tertiary : Brand.blue).disabled(asked)
                    .accessibilityIdentifier("chat-queue-now-\(at)")
                ways(item, at: at, asked: asked)
            }
            .frame(minHeight: 36)
        }
        .font(.subheadline)
    }

    /// Edit and Don’t Send, in words.
    @ViewBuilder private func ways(_ item: ChatItem, at: Int, asked: Bool) -> some View {
        Group {
            Button("Edit") { if feed.meant { feed.change(item) } }
                .accessibilityIdentifier("chat-queue-edit-\(at)")
            Button("Don’t Send") { if feed.meant { feed.takeOut([item]) } }
                .accessibilityIdentifier("chat-queue-remove-\(at)")
        }
        .foregroundStyle(asked ? Ink.tertiary : Ink.secondary).disabled(asked)
    }

    private func menu(_ item: ChatItem, at: Int, of count: Int) -> some View {
        QueueMenu(item: item, at: at, feed: feed).equatable()
            .background { QueueMenus.Mark(menus: menus, id: item.id) }
            .foregroundStyle(.secondary)
            .accessibilityLabel(Text("Waiting Message"))
            .accessibilityIdentifier("chat-queue-menu-\(at)")
            .accessibilityActions { steps(item, at: at, of: count) }
    }

    /// That of one that waits here for the connection.
    private func menu(_ entry: ChatOutbox.Entry) -> some View {
        Menu {
            Button("Edit", systemImage: "pencil") { feed.edit(entry) }
            if !entry.text.isEmpty {
                Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = entry.typed }
            }
            Divider()
            Button(role: .destructive) {
                feed.takeOut(entry)
            } label: {
                Label(
                    feed.mayHaveGone(entry)
                        ? String(localized: "chat.dismiss", defaultValue: "Dismiss") : String(localized: "Don’t Send"),
                    systemImage: "trash")
            }
        } label: {
            Image(systemName: "ellipsis").frame(width: 28, height: 32).contentShape(.rect)
        }
        .foregroundStyle(.secondary)
        .accessibilityLabel(Text("Waiting Message")).accessibilityIdentifier("chat-outbox-menu")
    }

    /// A step up or down the queue, for VoiceOver: a finger takes the message
    /// itself.
    @ViewBuilder private func steps(_ item: ChatItem, at: Int, of count: Int) -> some View {
        if moves {
            if at > 0 { Button("Move Up") { feed.move(item.id, to: at - 1) } }
            if at < count - 1 { Button("Move Down") { feed.move(item.id, to: at + 1) } }
        }
    }
}

/// The words of a message that waits: the first rows of a long one, and an
/// arrow at their end that opens it where it stands, to about as much as the
/// screen has.
private struct WaitingWords: View {
    let words: Text
    let open: Bool
    let turn: () -> Void
    @Environment(\.dynamicTypeSize) private var type
    /// How high its first rows are, and those with one more: higher, it goes on after them.
    /// A text that is cut at the end of a line does not say of itself that it was cut.
    @State private var tall: CGFloat = 0
    @State private var taller: CGFloat = 0

    private var first: Int { type.isAccessibilitySize ? 6 : 3 }

    var body: some View {
        HStack(alignment: .lastTextBaseline, spacing: 8) {
            rows(open ? 24 : first).foregroundStyle(Ink.secondary)
                .background {
                    ZStack {
                        rows(first).onGeometryChange(for: CGFloat.self) {
                            $0.size.height
                        } action: {
                            tall = $0
                        }
                        rows(first + 1).onGeometryChange(for: CGFloat.self) {
                            $0.size.height
                        } action: {
                            taller = $0
                        }
                    }
                    .hidden()
                }
            if open || taller > tall + 1 {
                Button {
                    withAnimation(.snappy) { turn() }
                } label: {
                    WaySign(name: open ? "chevron.up" : "chevron.down").contentShape(.rect.inset(by: -14))
                }
                .buttonStyle(.plain)
                .accessibilityLabel(open ? "Show Less" : "Show All")
                .accessibilityIdentifier("chat-queue-whole")
            }
        }
    }

    private func rows(_ most: Int) -> some View {
        words.chatFont(size: ChatType.text).lineLimit(most).fixedSize(horizontal: false, vertical: true)
    }
}

/// The menu of a message that waits, made anew only for another message or
/// another place: its agent writes meanwhile, and where an open menu is made
/// anew under a finger, that press is lost.
private struct QueueMenu: View, Equatable {
    let item: ChatItem
    let at: Int
    let feed: ChatFeed

    nonisolated static func == (a: Self, b: Self) -> Bool { a.item == b.item && a.at == b.at && a.feed === b.feed }

    var body: some View {
        Menu {
            Button("Edit", systemImage: "pencil") { feed.change(item) }
                .accessibilityIdentifier("chat-queue-edit-\(at)")
            if !item.text.isEmpty {
                Button("Copy", systemImage: "doc.on.doc") { UIPasteboard.general.string = item.text }
            }
            Divider()
            Button("Don’t Send", systemImage: "trash", role: .destructive) {
                feed.takeOut([item])
            }
            .accessibilityIdentifier("chat-queue-remove-\(at)")
        } label: {
            Image(systemName: "ellipsis").frame(width: 28, height: 32).contentShape(.rect)
        }
    }
}
