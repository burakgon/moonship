import MoonshipBridge
import MoonshipLink
import SwiftUI

/// Keys that the agent asks for on a card (0.52): what each is called, whether it is read while it
/// is typed, and where its person gets one. The code of the agent's own sign-in stands on the same
/// card (0.57).
struct ChatSecret: Equatable {
    struct Field: Equatable, Identifiable {
        let id: String
        let name: String
        /// Nobody is to read it over a shoulder; a user's name is none.
        let secret: Bool
        let needed: Bool
    }

    let ask: String
    let title: String
    let why: String
    let url: URL?
    let fields: [Field]
    /// It goes to the agent's own sign-in, which keeps nothing of it.
    let signs: Bool

    init?(_ item: ChatItem) {
        guard item.kind == "ask", item["of"]?.string == "secret" else { return nil }
        ask = item.id
        signs = item["signs"]?.string != nil
        title = ChatVisible.text(item["title"]?.string ?? "")
        why = ChatVisible.text(item["why"]?.string ?? "")
        url = item["url"]?.string.flatMap { WebAddress($0)?.url }
        fields = Self.fields(item)
    }

    private static func fields(_ item: ChatItem) -> [Field] {
        (item["fields"]?.array ?? []).compactMap { field in
            guard let id = field["id"]?.string, !id.isEmpty else { return nil }
            return Field(
                id: id, name: ChatVisible.text(field["name"]?.string?.nilIfEmpty ?? id),
                secret: field["secret"]?.bool == true, needed: field["needed"]?.bool == true)
        }
    }

    /// The site of the page, as one knows it.
    var site: String? {
        guard let host = url?.host(percentEncoded: true) else { return nil }
        return host.hasPrefix("www.") ? String(host.dropFirst(4)) : host
    }

    /// The line that stays of it: the names of the keys, and never one of them.
    static func line(_ item: ChatItem) -> String {
        let given = Set(item["answer"]?["secret"]?.strings ?? [])
        let names = fields(item).filter { given.contains($0.id) }.map(\.name)
        let title = ChatVisible.text(item["title"]?.string ?? "")
        if item.state == "gone" { return String(localized: "The agent asks no more for \(title)") }
        if names.isEmpty { return String(localized: "Declined: \(title)") }
        return String(localized: "Kept private: \(StartWords.listed(names))")
    }

    static func isDeclined(_ item: ChatItem) -> Bool { item["answer"]?["secret"]?.array?.isEmpty != false }
}

/// What is typed on the cards that ask for a key, for as long as each asks. It is held here alone, in
/// memory: no draft has it, nothing that is written down does, and nothing says it.
@MainActor @Observable final class ChatKeys: CustomStringConvertible, CustomReflectable {
    /// By the card, then by the field.
    private var typed = [String: [String: String]]()

    subscript(ask: String, field: String) -> String {
        get { typed[ask]?[field] ?? "" }
        set { typed[ask, default: [:]][field] = newValue }
    }

    private func value(_ field: ChatSecret.Field, of card: ChatSecret) -> String {
        self[card.ask, field.id].trimmingCharacters(in: .whitespacesAndNewlines)
    }

    /// What goes: a field that was left empty is left out.
    func given(_ card: ChatSecret) -> [String: String] {
        var given = [String: String]()
        for field in card.fields { given[field.id] = value(field, of: card).nilIfEmpty }
        return given
    }

    /// Something is there, and all that has to be.
    func isWhole(_ card: ChatSecret) -> Bool {
        let given = given(card)
        return !given.isEmpty && card.fields.allSatisfy { !$0.needed || given[$0.id] != nil }
    }

    /// Where a key called `name` goes: into the field of that name, else into the first that waits
    /// for one. Whether there was room for it.
    func put(_ key: KnownKeys.Found, on card: ChatSecret) -> Bool {
        let waits = card.fields.filter { $0.secret && value($0, of: card).isEmpty }
        guard let field = waits.first(where: { $0.id == key.name }) ?? waits.first else { return false }
        self[card.ask, field.id] = key.value
        return true
    }

    /// Lets go of what was typed on a card. Whether there was something.
    @discardableResult func forget(_ ask: String) -> Bool {
        typed.removeValue(forKey: ask)?.values.contains { !$0.isEmpty } == true
    }

    func forgetAll() { typed = [:] }

    var asks: [String] { Array(typed.keys) }

    nonisolated var description: String { "ChatKeys" }
    nonisolated var customMirror: Mirror { Mirror(self, children: [:]) }
}

extension ChatFeed {
    /// The keys go to the computer the agent works on, once. Refused, they stand on the card as they
    /// were typed; taken, nothing here has them any more.
    func give(_ card: ChatSecret) async {
        guard keys.isWhole(card), answering.insert(card.ask).inserted else { return }
        defer {
            answering.remove(card.ask)
            followKeys()
        }
        refused[card.ask] = nil
        hasRead()
        do {
            let line: [String: Any] = ["do": "answer", "ask": card.ask, "secret": keys.given(card)]
            try await session.request(session.seen(line))
            keys.forget(card.ask)
        } catch ChatFailure.refused(let why) {
            refuse(card.ask, why)
        } catch {}
    }

    /// A card that asks no more takes along what was typed on it: it lands in no message.
    func followKeys() {
        for ask in keys.asks where !answering.contains(ask) {
            let item = items.first { $0.id == ask }
            guard item == nil ? ready : item?.state != "open" else { continue }
            if keys.forget(ask) { fieldNote = ChatWriting.keysWent }
        }
    }

    /// A key that is pasted among the words while a card asks for one goes on the card. Whether it did.
    func takesKey(in words: String) -> Bool {
        guard let card = asked.flatMap(ChatSecret.init), !answering.contains(card.ask),
            words.utf8.count > draft.utf8.count + 8
        else { return false }
        let (text, rest) = ChatPasted.inserted(in: words, over: draft)
        guard let key = KnownKeys.key(in: text), keys.put(key, on: card) else { return false }
        write(rest)
        fieldNote = ChatWriting.keyTaken
        return true
    }
}

/// The card itself: a field for each key, in dots with an eye to look at it, which the phone's own
/// keeper of passwords can fill in. What stands there is covered while the app is not in front, so
/// that no picture of the app has it.
struct ChatSecretCard: View {
    let item: ChatItem
    let card: ChatSecret
    let feed: ChatFeed
    let host: Computer
    let terminal: Terminal
    /// Someone was writing when it came: no press counts for 1.5 seconds.
    let typing: Bool
    var folded = false
    var unfold: (() -> Void)?
    @Environment(Fleet.self) private var fleet
    @State private var settles = false

    private var ready: Bool { feed.stood == feed.stand(item) }

    var body: some View {
        // Of a sign-in the program words them, and no agent.
        let title = card.signs ? ChatWords.local(card.title) : card.title
        AskPlane(
            sign: .question,
            title: Text(verbatim: title).accessibilityLabel(Text("\(feed.agentName) asks: \(title)")),
            trailing: feed.cards.map { Text(verbatim: $0) }, folded: folded, unfold: unfold
        ) {
            if !card.why.isEmpty {
                Text(verbatim: card.signs ? ChatWords.local(card.why) : card.why).font(.subheadline)
                    .fixedSize(horizontal: false, vertical: true)
                    .accessibilityIdentifier("ask-key-why")
            }
            if let url = card.url, let site = card.site {
                Button {
                    if ready { _ = fleet.openHere(url, on: host, in: terminal) }
                } label: {
                    Text("Open \(site)").frame(minHeight: 28).contentShape(.rect)
                }
                .buttonStyle(.plain).foregroundStyle(Brand.blue).font(.subheadline.weight(.semibold))
                .accessibilityIdentifier("ask-key-open")
            }
            ForEach(card.fields) { field in
                ChatKeyField(
                    field: field, alone: card.fields.count == 1, isCode: card.signs,
                    words: Binding(get: { feed.keys[card.ask, field.id] }, set: { feed.keys[card.ask, field.id] = $0 }))
            }
            Group {
                if card.signs {
                    Text(
                        "It goes to \(feed.agentName)’s own sign-in on \(fleet.computerName(host)), and is kept nowhere.")
                } else {
                    Text(
                        "Kept in a private file on \(fleet.computerName(host)). The agent’s commands can read it for a day; the chat has only its name."
                    )
                }
            }
            .font(.footnote).foregroundStyle(Ink.secondary).fixedSize(horizontal: false, vertical: true)
            if let refused = feed.refused[item.id] {
                Text(verbatim: ChatWords.local(refused)).font(.footnote).foregroundStyle(Ink.waitingText)
                    .fixedSize(horizontal: false, vertical: true).accessibilityIdentifier("ask-said")
            }
            AnswerPair(
                plain: card.signs ? Text("Cancel") : Text("Decline"), main: card.signs ? Text("Sign In") : Text("Save"),
                mainEnabled: feed.keys.isWhole(card),
                plainID: "ask-decline", mainID: "ask-key-save",
                onPlain: { if ready { Task { await feed.answer(item, "decline") } } }
            ) {
                guard ready else { return }
                Tick.light()
                Task { await feed.give(card) }
            }
        }
        .disabled(settles || feed.answering.contains(item.id))
        .task(id: item.id) {
            (feed.stood, settles) = (nil, typing)
            try? await Task.sleep(for: ChatAsk.settle(typing: typing))
            if Task.isCancelled { return }
            (feed.stood, settles) = (feed.stand(item), false)
        }
    }
}

/// One of its fields. What is secret stands in dots until the eye is pressed.
private struct ChatKeyField: View {
    let field: ChatSecret.Field
    /// The card's title says what it is.
    let alone: Bool
    /// It is the code of a sign-in, which no keeper of passwords has.
    let isCode: Bool
    @Binding var words: String
    @Environment(\.scenePhase) private var phase
    @State private var isShown = false
    @FocusState private var focused: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            if !alone { name.font(.footnote.weight(.medium)).foregroundStyle(Ink.secondary) }
            HStack(spacing: Measure.gap) {
                Group {
                    if field.secret && !isShown {
                        SecureField(text: $words, prompt: hint) { name }
                    } else {
                        TextField(text: $words, prompt: hint) { name }
                    }
                }
                .textContentType(isCode ? nil : field.secret ? .password : .username).keyboardType(.asciiCapable)
                .literalInput()
                .submitLabel(.done).focused($focused).font(.subheadline).frame(minHeight: 40)
                .accessibilityIdentifier("ask-key-\(field.id)")
                if field.secret {
                    Button {
                        let wasFocused = focused
                        isShown.toggle()
                        // It is another field to the system: whoever types goes on in it.
                        if wasFocused { Task { focused = true } }
                    } label: {
                        Image(systemName: isShown ? "eye.slash" : "eye").foregroundStyle(Ink.secondary)
                            .frame(width: 32, height: 40).contentShape(.rect)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(isShown ? Text("Hide the Key") : Text("Show the Key"))
                    .accessibilityIdentifier("ask-key-eye")
                }
            }
            .padding(.leading, 12).padding(.trailing, field.secret ? 6 : 12)
            .background(Color(uiColor: .tertiarySystemFill), in: .rect(cornerRadius: 10))
            .overlay { if phase != .active { RoundedRectangle(cornerRadius: 10).fill(Plane.raised) } }
            .privacySensitive()
        }
        .onChange(of: phase) { if $1 == .background { isShown = false } }
    }

    private var name: Text {
        field.needed || alone ? Text(verbatim: field.name) : Text("\(field.name) (optional)")
    }
    private var hint: Text {
        (isCode ? Text("Paste the code here") : field.secret ? Text("Paste or type it here") : Text("Type it here"))
            .foregroundStyle(Ink.tertiary)
    }
}
