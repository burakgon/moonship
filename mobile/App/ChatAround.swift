import MoonshipBridge
import MoonshipLink
import SwiftUI

/// What the person is to do elsewhere for the agent of a chat (0.52).
struct ChatElsewhere: Identifiable, Equatable {
    let id: String
    let says: String
    let url: URL?

    init?(_ told: ChatValue) {
        guard let id = told["id"]?.string, let says = ChatAsk.words(told["says"]?.string) else { return nil }
        self.id = id
        self.says = ChatVisible.text(says)
        url = told["url"]?.string.flatMap { WebAddress($0)?.url }
    }

    var site: String? {
        guard let host = url?.host(percentEncoded: true) else { return nil }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }
}

/// What an agent asks that the one of a chat began (0.52). It is answered here or in its own chat.
struct ChatHelperAsk: Identifiable, Equatable {
    /// The question, by which it is answered.
    let id: String
    let terminal: TerminalID?
    let name: String
    let about: String
    let says: String

    init?(_ told: ChatValue) {
        guard let ask = told["ask"]?.string, !ask.isEmpty, let says = told["says"]?.string else { return nil }
        id = ask
        self.says = ChatVisible.text(says)
        terminal = told["terminal"]?.string.flatMap(TerminalID.init)
        name = ChatVisible.text(told["name"]?.string?.nilIfEmpty ?? String(localized: "A Helper"))
        about = ChatVisible.text(told["about"]?.string ?? "")
    }

    /// A button has no room for a long one.
    private var isShort: Bool { name.count <= 20 }
    var hint: String {
        isShort
            ? String(localized: "Answer \(name) in your own words") : String(localized: "Answer it in your own words")
    }
    var stop: Text { isShort ? Text("Stop \(name)") : Text("Stop") }

    /// The line of all that ask: the first one's words, begun.
    static func line(_ all: [ChatHelperAsk]) -> String {
        guard let first = all.first else { return "" }
        let says = first.says.split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
        return all.count == 1
            ? String(localized: "\(first.name) asks: \(says)")
            : String(localized: "\(first.name) and \(all.count - 1) more ask: \(says)")
    }
}

/// What is known here alone of both: what was pressed, and what is written on a Helper's card.
@MainActor @Observable final class ChatAroundHere {
    /// Done was pressed: their lines are gone before the chat has heard of it.
    fileprivate(set) var done = Set<String>()
    /// The Helper's question whose card the person brought, by its id.
    var open: String?
    var words = [String: String]()
    @ObservationIgnored fileprivate var pressed: ContinuousClock.Instant?
}

extension ChatFeed {
    /// The oldest first.
    var elsewhere: [ChatElsewhere] {
        guard !over else { return [] }
        return (state?["waits"]?.array ?? []).compactMap(ChatElsewhere.init).filter { !around.done.contains($0.id) }
    }

    var helperAsks: [ChatHelperAsk] {
        over ? [] : (state?["helpers"]?.array ?? []).compactMap(ChatHelperAsk.init)
    }

    /// The Helper's card that is over the field: what the chat's own agent asks comes before it.
    var helperInFront: ChatHelperAsk? {
        guard let open = around.open, asked == nil else { return nil }
        return helperAsks.first { $0.id == open }
    }

    /// The person did it. Its line goes at once and is back where that was not taken.
    func did(_ one: ChatElsewhere) {
        // The next one comes under the finger: the same press is not for it.
        if let pressed = around.pressed, .now - pressed < .milliseconds(400) { return }
        guard acts(), around.done.insert(one.id).inserted else { return }
        around.pressed = .now
        let asked = ask(["do": "waited", "id": one.id])
        Task { if await !asked.value { around.done.remove(one.id) } }
    }

    /// The words go to the Helper that asked, and none of them end what it does.
    func answer(_ helper: ChatHelperAsk, _ words: String?) async {
        let given = words.flatMap { ChatAsk.words($0) }
        guard words == nil || given != nil, answering.insert(helper.id).inserted else { return }
        defer {
            answering.remove(helper.id)
            followAround()
        }
        refused[helper.id] = nil
        let answers: [String: [String]] = given.map { ["q1": [$0]] } ?? [:]
        do {
            try await session.request(["do": "answer", "ask": helper.id, "answers": answers])
            if given != nil { around.words[helper.id] = nil }
            if around.open == helper.id { around.open = nil }
        } catch ChatFailure.refused(let why) {
            refused[helper.id] = why
        } catch {}
    }

    /// What is over takes its card along. Words that were begun for it stand in the field then.
    func followAround() {
        guard ready else { return }
        if !around.done.isEmpty {
            around.done.formIntersection((state?["waits"]?.array ?? []).compactMap { $0["id"]?.string })
        }
        guard around.open != nil || !around.words.isEmpty else { return }
        let asks = Set(helperAsks.map(\.id))
        for (id, words) in around.words where !asks.contains(id) && !answering.contains(id) {
            around.words[id] = nil
            refused[id] = nil
            guard let words = ChatAsk.words(words) else { continue }
            write(Self.under(draft, words))
            fieldNote = QuestionBook.moved
        }
        if let open = around.open, !asks.contains(open), !answering.contains(open) { around.open = nil }
    }
}

/// The lines of both over the field: what waits for the person, the first said nearest the field,
/// and what Helpers ask under them.
struct ChatAroundLines: View {
    let host: Computer
    let terminal: Terminal
    let feed: ChatFeed
    /// The field is written in: a Helper's card is its line meanwhile.
    let folded: Bool
    let show: () -> Void
    @Environment(Fleet.self) private var fleet
    @Environment(\.dynamicTypeSize) private var size
    /// As many as stand there at once.
    private static let most = 3

    var body: some View {
        let waits = feed.elsewhere
        let asks = feed.helperAsks
        if host.online {
            ChatCarryLine(host: host, terminal: terminal, feed: feed)
            ForEach(Array(waits.prefix(Self.most).enumerated().reversed()), id: \.element.id) { at, one in
                let more = at == Self.most - 1 ? waits.count - Self.most : 0
                line(one, more: more)
            }
            if let first = asks.first, folded || feed.helperInFront == nil {
                NetLine(
                    .needsYou, text: Text(verbatim: ChatHelperAsk.line(asks)), textID: "chat-helper-asks",
                    // What the chat's own agent asks comes first.
                    actionTitle: feed.asked == nil ? Text("Show") : nil, actionID: "chat-helper-show"
                ) {
                    feed.around.open = asks.first { $0.id == feed.around.open }?.id ?? first.id
                    show()
                }
            }
        }
    }

    private func line(_ one: ChatElsewhere, more: Int) -> some View {
        // At the largest sizes the words need the whole width: what is to be done is read to its end.
        let large = size.isAccessibilitySize
        let layout =
            large
            ? AnyLayout(VStackLayout(alignment: .leading, spacing: 4)) : AnyLayout(HStackLayout(spacing: Measure.gap))
        return layout {
            VStack(alignment: .leading, spacing: 1) {
                Text(
                    more > 0
                        ? "Waits for you: \(one.says) (and \(more) more)" : "Waits for you: \(one.says)"
                )
                .font(.subheadline.weight(.medium)).lineLimit(large ? 4 : 2)
                .fixedSize(horizontal: false, vertical: true)
                .accessibilityIdentifier("chat-waits-" + one.id)
                if let site = one.site {
                    Text(verbatim: site).font(.footnote).foregroundStyle(Ink.secondary).lineLimit(1)
                        .truncationMode(.head)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            HStack(spacing: large ? 24 : Measure.gap) {
                if let url = one.url {
                    Button("Open") { _ = fleet.openHere(url, on: host, in: terminal) }
                        .accessibilityIdentifier("chat-waits-open")
                }
                Button("Done") { feed.did(one) }.accessibilityIdentifier("chat-waits-done")
            }
            .buttonStyle(.plain).font(.subheadline.weight(.semibold)).foregroundStyle(Brand.blue).fixedSize()
        }
        .padding(.horizontal, Measure.inset).padding(.vertical, 6).frame(minHeight: Measure.line)
        .background(Plane.raised, in: .rect(cornerRadius: Measure.corner))
    }
}

/// The card on which a Helper is answered, with a field of its own: the chat's is for its own agent.
struct ChatHelperCard: View {
    let ask: ChatHelperAsk
    let feed: ChatFeed
    let host: Computer
    @Environment(Fleet.self) private var fleet
    @State private var settles = true

    var body: some View {
        let words = Binding(get: { feed.around.words[ask.id] ?? "" }, set: { feed.around.words[ask.id] = $0 })
        AskPlane(
            sign: .question, title: Text("\(ask.name) asks: \(ask.says)"), fold: { feed.around.open = nil }
        ) {
            if let id = ask.terminal, host.terminals[id] != nil {
                Button {
                    fleet.select(host, id)
                } label: {
                    HStack(spacing: 4) {
                        (ask.about.isEmpty ? Text("Its conversation") : Text("Works on: \(ask.about)")).lineLimit(2)
                        Image(systemName: "chevron.right").font(.caption2.weight(.semibold)).accessibilityHidden(true)
                    }
                    .frame(minHeight: 28).contentShape(.rect)
                }
                .buttonStyle(.plain).font(.footnote).foregroundStyle(Ink.secondary)
                .accessibilityIdentifier("helper-chat")
            }
            TextField(text: words, prompt: Text(verbatim: ask.hint).foregroundStyle(Ink.tertiary), axis: .vertical) {
                Text(verbatim: ask.hint)
            }
            .font(.subheadline).lineLimit(1...5).padding(.horizontal, 12).padding(.vertical, 10)
            .background(Color(uiColor: .tertiarySystemFill), in: .rect(cornerRadius: 10))
            .accessibilityIdentifier("helper-words")
            if let refused = feed.refused[ask.id] {
                Text(verbatim: ChatWords.local(refused)).font(.footnote).foregroundStyle(Ink.waitingText)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("helper-said")
            }
            AnswerPair(
                plain: ask.stop, main: Text("Send"), mainEnabled: ChatAsk.words(words.wrappedValue) != nil,
                plainID: "helper-stop", mainID: "helper-send",
                onPlain: { Task { await feed.answer(ask, nil) } }
            ) {
                Tick.light()
                Task { await feed.answer(ask, words.wrappedValue) }
            }
        }
        .disabled(settles || feed.answering.contains(ask.id))
        .task {
            try? await Task.sleep(for: ChatAsk.settle(typing: false))
            settles = false
        }
    }
}

extension Facts {
    /// What the row says of what the agent wants of its person beside its questions: a key it asks
    /// for in the chat, or something to be done elsewhere.
    var wantsLine: String? {
        guard exitStatus == nil, questions > 0, !asksFor.isEmpty else { return nil }
        let what = ChatVisible.text(asksFor)
        return elsewhere ? String(localized: "Waits for you: \(what)") : String(localized: "Asks for \(what)")
    }
}
