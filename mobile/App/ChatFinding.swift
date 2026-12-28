import MoonshipBridge
import SwiftUI

/// What says some words in a chat, or the messages of the person's own: its program looks through
/// all of the conversation, of which this phone holds a part alone (0.49).
@MainActor @Observable final class ChatFinding {
    /// An item that says them: the line they are in, how often it has them, and where it stands.
    struct Found: Equatable, Identifiable {
        let id, line: String
        let turn: String?
        let times: Int
        /// When a message was said, by the clock of its computer.
        let said: Double?

        init(id: String, turn: String?) { (self.id, line, self.turn, times, said) = (id, "", turn, 1, nil) }

        init?(_ told: ChatValue) {
            guard let id = told["id"]?.string else { return nil }
            (self.id, line, turn) = (id, told["line"]?.string ?? "", told["turn"]?.string)
            (times, said) = (max(1, told["times"]?.int ?? 1), told["said"]?.number)
        }
    }

    /// What is looked for: a moment after the last letter.
    var words = "" { didSet { if words != oldValue { look(after: .milliseconds(250)) } } }
    /// The newest first, as far as they are told.
    private(set) var found = [Found]()
    /// The one the chat went to.
    private(set) var at: Int?
    /// Older ones than those there may be: they are asked for before this.
    private(set) var before: String?
    /// The computer is asked, and it did not say.
    private(set) var asks = false
    private(set) var failed = false
    /// It looks through a part at a time: as often as this it is asked for the next.
    private static let most = 30

    @ObservationIgnored private weak var feed: ChatFeed?
    /// Of the person's messages alone, and with nothing looked for all of them.
    private let messages: Bool
    @ObservationIgnored private var asking: Task<Void, Never>?

    init(_ feed: ChatFeed, messages: Bool = false) { (self.feed, self.messages) = (feed, messages) }

    private var looked: String { words.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// Which of the matches is shown, the first of its item, and how many there are, "+" where
    /// more may come.
    var count: (at: Int, of: Int)? {
        guard let at, found.indices.contains(at) else { return nil }
        return (found[..<at].reduce(1) { $0 + $1.times }, found.reduce(0) { $0 + $1.times })
    }

    func look(after rest: Duration = .zero) {
        asking?.cancel()
        asks = messages || !looked.isEmpty
        guard asks else {
            (found, at, before, failed) = ([], nil, nil, false)
            feed?.lights = nil
            return
        }
        asking = Task { [weak self] in
            if rest > .zero { try? await Task.sleep(for: rest) }
            guard !Task.isCancelled, let self, await ask(anew: true), !messages else { return }
            go(to: 0)
        }
    }

    /// The match before the one shown, past those that are told the next, and round at the end.
    func older() {
        guard !asks else { return }
        let next = at.map { $0 + 1 } ?? 0
        guard next == found.count, before != nil else { return go(to: next < found.count ? next : 0) }
        more { finding in finding.go(to: next < finding.found.count ? next : 0) }
    }

    func newer() {
        guard let at else { return }
        go(to: at > 0 ? at - 1 : found.count - 1)
    }

    /// Those before the last that is told.
    func more(_ then: @escaping @MainActor (ChatFinding) -> Void = { _ in }) {
        guard before != nil, !asks else { return }
        asks = true
        asking = Task { [weak self] in if let self, await ask(anew: false) { then(self) } }
    }

    /// Asks until some are told, or all is looked through: a part at a time is. False where
    /// something else is looked for meanwhile.
    private func ask(anew: Bool) async -> Bool {
        var (found, before) = anew ? ([], nil) : (found, before)
        let had = found.count
        var asked = 0
        failed = false
        repeat {
            asked += 1
            var line: [String: Any] = ["do": "find"]
            if !looked.isEmpty { line["words"] = looked }
            if messages { line["of"] = "user" }
            line["before"] = before
            let told = try? await feed?.session.request(line, again: false)
            guard !Task.isCancelled else { return false }
            guard let told else {
                failed = true
                break
            }
            found += (told["found"]?.array ?? []).compactMap(Found.init)
            before = told["before"]?.string
        } while found.count == had && before != nil && asked < Self.most
        (self.found, self.before, asks) = (found, before, false)
        if anew { at = nil }
        return true
    }

    private func go(to at: Int) {
        guard found.indices.contains(at) else {
            feed?.lights = nil
            return
        }
        self.at = at
        feed?.go(to: found[at], words: looked)
        // Nothing else says to somebody who does not see it what it went to.
        if let count {
            AccessibilityNotification.Announcement(String(localized: "\(count.at) of \(count.of)") + ". " + found[at].line)
                .post()
        }
    }

    /// The computer is back: what it did not say it is asked again.
    func back() { if failed { look() } }

    func end() { asking?.cancel() }
}

/// The words that light up in an item: what was looked for, and is there.
struct ChatLights: Equatable { let id, words: String }

/// That a jump led to an item, each its own.
struct ChatLanded: Equatable {
    let id: String
    let own = UUID()
}

extension ChatFeed {
    /// Opens Find's bar, where the field was.
    func find() { if finding == nil { finding = ChatFinding(self) } }

    /// Who puts it away reads on where it was found.
    func endFind() {
        finding?.end()
        (finding, lights, foundOpen) = (nil, nil, [])
    }

    /// The chat goes to what was found, wherever that is: what is not here comes first, then
    /// what it is in opens. `words`: they light up there.
    func go(to found: ChatFinding.Found, words: String = "") {
        stays()
        guard !far(found.id), let item = items.first(where: { $0.id == found.id }) else {
            return reach(found.id, in: found.turn) { [weak self] in self?.goes(to: $0, in: found.turn, words) }
        }
        goes(to: item, in: found.turn, words)
    }

    private func goes(to item: ChatItem, in turn: String?, _ words: String) {
        // What was opened for the match before folds again.
        let before = opened.subtracting(foundOpen)
        opened = before
        // All of a long message, and of what it quotes where that says it.
        opened.insert("whole-" + item.id)
        if let quoted = item.quoted, !words.isEmpty, !quoted.words.has(words) { opened.insert("quotes-" + item.id) }
        let turn = turn ?? item.turn
        // A step whose line says it stays one line.
        let isShown = opens(item, in: turn, itself: item.kind != "step" || item.about.map { !$0.has(words) } ?? false)
        foundOpen = opened.subtracting(before)
        aim = item.id
        lights = words.isEmpty ? nil : ChatLights(id: item.id, words: words)
        // What stands over the field, as a list at work or a card, has no place in the chat.
        sought = isShown ? .init(id: item.id, middle: true) : turn.map { .init(id: $0) }
    }

    /// The list has brought it into sight.
    func lands(_ id: String) {
        let one = ChatLanded(id: id)
        landed = one
        Task { [weak self] in
            try? await Task.sleep(for: .seconds(2))
            if self?.landed == one { self?.landed = nil }
        }
    }
}

extension Terminal {
    /// Its chat is what stands here, and Find looks through that.
    private var searched: ChatFeed? {
        guard showsChatView, case let feed = chatFeed(), feed.hello?.find == true || feed.finding != nil else { return nil }
        return feed
    }
    var findsInChat: Bool { showsChatView && chatFeed().finding != nil }

    /// Find, from a menu. A chat whose program finds nothing shows its Terminal meanwhile.
    func startFind() {
        if let searched { searched.find() } else { isFinding = true }
    }

    /// And from a keyboard, which puts it away too.
    func turnFind() {
        if findsInChat { chatFeed().endFind() } else if isFinding { endFind(staying: true) } else { startFind() }
    }
}

/// Find in a chat, in the place of its field.
struct ChatFindBar: View {
    @Bindable var finding: ChatFinding
    let terminal: Terminal
    let feed: ChatFeed

    var body: some View {
        FindRow(
            terminal: terminal, prompt: "Find in This Chat", words: $finding.words, count: count,
            find: { $0 ? finding.older() : finding.newer() }, done: feed.endFind
        )
        .onChange(of: feed.ready) { if $1 { finding.back() } }
    }

    /// Nothing before it is known.
    private var count: String? {
        if let count = finding.count { return "\(count.at)/\(count.of)" + (finding.before == nil ? "" : "+") }
        return finding.asks || finding.failed ? nil : "0/0"
    }
}

/// The person's own messages in a chat, the newest first: a press leads back to one, however long
/// ago it was.
struct ChatMessagesPage: View {
    let feed: ChatFeed
    @State private var finding: ChatFinding
    @PageStack private var stack

    init(feed: ChatFeed) {
        self.feed = feed
        _finding = State(initialValue: ChatFinding(feed, messages: true))
    }

    var body: some View {
        List {
            ForEach(finding.found) { one in
                Button {
                    feed.go(to: one)
                    stack.close()
                } label: {
                    VStack(alignment: .leading, spacing: 2) {
                        Text(verbatim: ChatVisible.text(wordless.contains(one.line) ? ChatWords.local(one.line) : one.line)).lineLimit(2).multilineTextAlignment(.leading)
                        if let said = ChatTime.said(one.said, ahead: feed.hello?.ahead ?? 0) {
                            Text(verbatim: said).font(.subheadline).foregroundStyle(Ink.secondary)
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading).contentShape(.rect)
                }
                .buttonStyle(.plain).accessibilityIdentifier("chat-message-" + one.id)
                .onAppear { if one.id == finding.found.last?.id { finding.more() } }
            }
        }
        .listStyle(.plain)
        .overlay {
            if finding.found.isEmpty {
                if finding.asks {
                    ProgressView()
                } else if finding.failed {
                    ContentUnavailableView("No answer: the computer was not reached.", systemImage: "wifi.slash")
                } else {
                    ContentUnavailableView(
                        finding.words.isEmpty ? "Nothing said yet" : "No matches",
                        systemImage: finding.words.isEmpty ? "text.bubble" : "magnifyingglass")
                }
            }
        }
        .scrollDismissesKeyboard(.interactively)
        .searchable(text: $finding.words, placement: .navigationBarDrawer(displayMode: .always), prompt: Text("Find"))
        .literalInput()
        .background { SearchFieldName(id: "chat-messages-find").frame(width: 0, height: 0) }
        .navigationTitle("Your Messages").navigationBarTitleDisplayMode(.inline)
        .hidesPlaces()
        .task { if finding.found.isEmpty { finding.look() } }
        .onChange(of: feed.ready) { if $1 { finding.back() } }
    }
}

// MARK: Where a jump led

/// An item that the chat can go to: it says where in its row it is, what is looked for lights up in
/// it, and a ring stands about it once it is in sight.
struct ChatLanding: ViewModifier {
    let id: String
    let feed: ChatFeed
    /// It says always where it is.
    var marked = false
    /// Else the ring is inside the edge of the plane its words are on.
    var rings = true

    func body(content: Content) -> some View {
        content
            .environment(\.chatLights, feed.lights.flatMap { $0.id == id ? $0.words : nil } ?? "")
            .background { if marked || feed.aim == id { ChatStepMark(step: id) } }
            .overlay { if rings { ChatRing(id: id, feed: feed) } }
    }
}

/// The quiet ring about where a jump led, for two seconds, for the eye to find it: inside the edge of
/// a plane with this `corner`, and around what has none.
struct ChatRing: View {
    let id: String
    let feed: ChatFeed
    var corner: CGFloat?

    var body: some View {
        if let landed = feed.landed, landed.id == id { Drawn(corner: corner).id(landed.own) }
    }

    private struct Drawn: View {
        let corner: CGFloat?
        @State private var fades = false
        @Environment(\.theme) private var theme

        var body: some View {
            RoundedRectangle(cornerRadius: corner ?? 10)
                .strokeBorder(theme.tint.opacity(0.65), lineWidth: 2)
                .padding(.horizontal, corner == nil ? -8 : 0).padding(.vertical, corner == nil ? -4 : 0)
                .opacity(fades ? 0 : 1)
                .onAppear { withAnimation(.linear(duration: 0.9).delay(1)) { fades = true } }
                .allowsHitTesting(false).accessibilityHidden(true)
        }
    }
}

extension ChatFeed.Row {
    /// The item that it is as a whole; none of a row of several.
    var whole: String? {
        switch self {
        case .user(let item), .text(let item, _), .thought(let item), .note(let item), .ask(let item),
            .compacted(let item), .plan(let item), .turn(let item, _, _, _, _, _):
            item.id
        default: nil
        }
    }
}

extension String {
    /// As what is looked for is found: in capitals or not, with its marks or without.
    static let finds: CompareOptions = [.caseInsensitive, .diacriticInsensitive]

    /// Whether these are in it; nothing is in none.
    func has(_ words: String) -> Bool { !words.isEmpty && range(of: words, options: Self.finds) != nil }
}

extension AttributedString {
    /// The words that are looked for light up in it, as a match in a Terminal.
    func lit(_ words: String) -> AttributedString {
        guard !words.isEmpty else { return self }
        var (lit, from) = (self, startIndex)
        while from < endIndex, let found = self[from...].range(of: words, options: String.finds) {
            lit[found].backgroundColor = Color(uiColor: .systemOrange).opacity(0.47)
            from = found.upperBound
        }
        return lit
    }
}

/// What the computer says of a message that has pictures and no words.
private let wordless: Set = ["A picture", "Pictures"]
