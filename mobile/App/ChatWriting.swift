import MoonshipBridge
import SwiftUI

/// What a chat's field shares with its computer: the words, and what a
/// window put in beside them.
struct ChatShared: Codable, Equatable {
    var text = ""
    var extras = ChatDraftExtras()

    init(_ text: String = "", _ extras: ChatDraftExtras = ChatDraftExtras()) {
        self.text = text
        self.extras = extras
    }

    init(_ told: ChatDraft) { self.init(told.text, ChatDraftExtras(quotes: told.quotes, files: told.files)) }

    /// The members of a `draft`, as the chat is told it.
    var line: [String: Any] {
        var line: [String: Any] = ["text": text]
        if !extras.quotes.isEmpty { line["quotes"] = extras.quotes.map(\.anyValue) }
        if !extras.files.isEmpty { line["files"] = extras.files.map(\.anyValue) }
        return line
    }

    var empty: Bool { text.isEmpty && extras.empty }

    /// Both of two versions, the other after this one, where neither goes on
    /// from the other: no words of either are lost.
    func with(_ other: ChatShared) -> ChatShared {
        var both = self
        if other.text.hasPrefix(text) {
            both.text = other.text
        } else if !text.hasPrefix(other.text) && !text.hasSuffix(other.text) {
            both.text = ChatWriting.joined([text, other.text])
        }
        both.extras.quotes += other.extras.quotes.filter { !extras.quotes.contains($0) }
        both.extras.files += other.extras.files.filter { !extras.files.contains($0) }
        return both
    }
}

/// What stands in a chat's field: its words, and the files chosen to go with
/// them. They belong to the conversation and not to a view of it: read once,
/// and kept on this phone as they change, whoever changes them and whether or
/// not the chat is in sight. All that shows the conversation has the same ones.
@MainActor @Observable
final class ChatWriting {
    /// What the field says of words that came along from the conversation its
    /// Terminal showed before.
    static let moved =
        "This Terminal shows another conversation now: what you wrote for the one before stands here."
    /// And of words written here and elsewhere at once.
    static let differed = "Two versions of this draft differed: both stand here."
    /// And of a message that went from it while a card asks.
    static let queued = "It waits its turn: it goes once the question above is answered."
    /// And of what was written for a plan that `by` answered.
    static func answered(_ by: String) -> String { by + answered }
    private static let answered = " answered it already. What you wrote for it is in the field."

    /// A note over the field, in the phone's language.
    static func note(_ note: String) -> LocalizedStringKey {
        switch note {
        case _ where note.hasSuffix(answered):
            "\(String(note.dropLast(answered.count))) answered it already. What you wrote for it is in the field."
        case moved: "This Terminal shows another conversation now: what you wrote for the one before stands here."
        case differed: "Two versions of this draft differed: both stand here."
        case queued: "It waits its turn: it goes once the question above is answered."
        default: "The question went before it was answered: what you wrote for it is in the field."
        }
    }

    /// The conversation; nil until its computer names one. The words wait
    /// here for it then, and are kept once it does.
    let chat: String?
    var text: String { didSet { if text != oldValue { keep(words: true) } } }
    /// Quotes and files a window put in the field.
    var extras: ChatDraftExtras { didSet { if extras != oldValue { keep() } } }
    /// Files chosen here, to go with the words: kept as those are.
    var attached: [Attachment] { didSet { if attached.map(\.id) != oldValue.map(\.id) { keepFiles() } } }
    /// Files chosen for a question of the agent's that is not in front, or whose answer is on
    /// its way (`QuestionDraft.files`): while it is, they stand in the field as its words do.
    var answers: [Attachment] { didSet { if answers.map(\.id) != oldValue.map(\.id) { keepFiles() } } }
    /// Those of them that are not on this device any more: the field says so
    /// until it is sent or emptied, or another is chosen.
    var missing: [KeptFile] { didSet { if missing != oldValue { keepFiles() } } }
    /// The computer the chat is on: they go with it.
    @ObservationIgnored var home: UUID?
    /// Messages written here that the chat has not taken yet.
    var outbox: [ChatOutbox.Entry] { didSet { if let chat, outbox != oldValue { ChatOutbox.save(outbox, chat) } } }
    /// A waiting message that is being changed there.
    var editing: ChatEditing? {
        didSet {
            guard let chat, editing != oldValue else { return }
            UserDefaults.standard.set(editing.flatMap { try? Self.json.encode($0) }, forKey: Self.changed + chat)
        }
    }
    /// Notes on the plans of the conversation, which go with the answers to
    /// them, and what is typed of one.
    var plans: PlanBook { didSet { if plans != oldValue { keepPlans() } } }
    /// What was filled in of the forms that servers of the agent's ask for, by what each asks
    /// (`ChatForm.print`): it is there again as the sheet is opened next, also after the app ended.
    var forms: [String: ChatFormFill] {
        didSet {
            guard let chat, forms != oldValue, !Self.pictured else { return }
            let kept = forms.isEmpty ? nil : try? Self.json.encode(forms)
            UserDefaults.standard.set(kept, forKey: Self.filled + chat)
        }
    }
    /// The words are a line to run: a "!" was typed into the empty field (`ChatFeed.staysLine`).
    /// That is known here alone and only for now: words that are kept are words.
    var isLine = false
    /// The card the words were begun under (`ChatAsk.takes`): they are its
    /// answer, and no other's.
    var card: String? {
        didSet { if let chat, card != oldValue { UserDefaults.standard.set(card, forKey: Self.answers + chat) } }
    }

    /// What the computer has as the field's draft, by what this phone heard
    /// and said: while the field holds something else, the computer was not
    /// told yet, and that is kept with the words.
    @ObservationIgnored var agreed: ChatShared { didSet { if agreed != oldValue { keep() } } }
    /// Said to it and not answered: it may have come there all the same.
    @ObservationIgnored private(set) var said: ChatShared? { didSet { if said != oldValue { keep() } } }
    /// The feed that said it; nil as it was kept from before the app started.
    @ObservationIgnored private var sayer: ObjectIdentifier?
    /// What it would not take: this phone's own, until the field changes.
    @ObservationIgnored var refused: ChatShared?
    @ObservationIgnored private var mark: Data?

    /// Those read since the app started, by their conversations.
    static var read = [String: ChatWriting]()

    static func of(_ chat: String) -> ChatWriting {
        if let writing = read[chat] { return writing }
        let writing = ChatWriting(chat)
        read[chat] = writing
        return writing
    }

    init(_ chat: String? = nil) {
        self.chat = chat
        let words = chat.flatMap { UserDefaults.standard.string(forKey: Self.words + $0) } ?? ""
        mark = chat.flatMap { UserDefaults.standard.data(forKey: Self.untold + $0) }
        // Without a mark they were told.
        let kept = mark.flatMap { try? JSONDecoder().decode(Untold.self, from: $0) }
        text = words
        extras = kept?.beside ?? ChatDraftExtras()
        outbox = chat.map(ChatOutbox.entries) ?? []
        editing = chat.flatMap { UserDefaults.standard.data(forKey: Self.changed + $0) }
            .flatMap { try? JSONDecoder().decode(ChatEditing.self, from: $0) }
        card = chat.flatMap { UserDefaults.standard.string(forKey: Self.answers + $0) }
        let noted = chat.flatMap(Self.noted)
        plans = noted?.book ?? PlanBook()
        forms =
            chat.flatMap { UserDefaults.standard.data(forKey: Self.filled + $0) }
            .flatMap { try? JSONDecoder().decode([String: ChatFormFill].self, from: $0) } ?? [:]
        agreed = kept?.agreed ?? ChatShared(words)
        said = kept?.said
        let beside = chat.flatMap(Self.beside)
        let chosen = KeptFiles.read(beside?.files ?? [], for: Self.files + (chat ?? ""))
        let given = KeptFiles.read(beside?.answers ?? [], for: Self.files + (chat ?? ""))
        attached = chosen.there
        answers = given.there
        missing = chosen.missing + given.missing
        home = beside?.home ?? noted?.home
        // One that was being written as the app closed is there to be seen.
        plans.resume()
    }

    /// What was written in more than one place, together in the field.
    nonisolated static func joined(_ words: [String]) -> String {
        words.filter { ChatAsk.words($0) != nil }.joined(separator: "\n\n")
    }

    /// What the field holds, as it is shared.
    var shared: ChatShared { ChatShared(text, extras) }
    /// The computer was not told yet what the field holds, or may hold what
    /// was said before that: it has not answered for it.
    var untold: Bool { (shared != agreed || (said ?? shared) != shared) && !Self.pictured }
    /// Something written here is not with the computer yet.
    var waits: Bool { !outbox.isEmpty || untold || editing?.leaves == true }

    /// Something stands in the field that was not sent.
    var holdsWords: Bool { ChatAsk.words(text) != nil || !extras.empty || !attached.isEmpty }

    /// The mark of words that the computer was not told yet.
    private struct Untold: Codable {
        let agreed: ChatShared
        let said: ChatShared?
        let beside: ChatDraftExtras
    }

    /// The files chosen here, by name, and the computer their chat is on.
    private struct Beside: Codable {
        let home: UUID?
        let files: [KeptFile]
        /// Those chosen for questions (0.51).
        var answers: [KeptFile]?
    }

    /// The notes on its plans, and the computer their chat is on.
    private struct Noted: Codable {
        let home: UUID?
        let book: PlanBook
    }

    static let files = "chat-files-", plans = "chat-plans-"
    private static let words = "chat-draft-", untold = "chat-untold-", answers = "chat-answers-",
        changed = "chat-editing-", filled = "chat-forms-"
    private static let json: JSONEncoder = {
        let json = JSONEncoder()
        json.outputFormatting = .sortedKeys
        return json
    }()
    /// A picture's words are not the chat's own: they would stay for the next one.
    private static var pictured: Bool {
        #if DEBUG
            UserDefaults.standard.string(forKey: "MoonshipTestDraft") != nil
        #else
            false
        #endif
    }

    private func keep(words changed: Bool = false) {
        guard let chat, !Self.pictured else { return }
        if changed { UserDefaults.standard.set(text.isEmpty ? nil : text, forKey: Self.words + chat) }
        // The mark says nothing of the words: as they are typed it stays.
        guard !changed || untold != (mark != nil) else { return }
        let next = untold ? try? Self.json.encode(Untold(agreed: agreed, said: said, beside: extras)) : nil
        guard next != mark else { return }
        mark = next
        UserDefaults.standard.set(next, forKey: Self.untold + chat)
    }

    private static func beside(_ chat: String) -> Beside? {
        UserDefaults.standard.data(forKey: files + chat).flatMap { try? JSONDecoder().decode(Beside.self, from: $0) }
    }

    private func keepFiles() {
        guard let chat, !Self.pictured else { return }
        let names = missing + attached.map(KeptFile.init)
        let beside = Beside(home: home, files: names, answers: answers.isEmpty ? nil : answers.map(KeptFile.init))
        let kept = names.isEmpty && answers.isEmpty ? nil : try? Self.json.encode(beside)
        UserDefaults.standard.set(kept, forKey: Self.files + chat)
        KeptFiles.hold([attached, answers], for: Self.files + chat)
    }

    private static func noted(_ chat: String) -> Noted? {
        UserDefaults.standard.data(forKey: plans + chat).flatMap { try? JSONDecoder().decode(Noted.self, from: $0) }
    }

    private func keepPlans() {
        guard let chat, !Self.pictured else { return }
        let kept = plans == PlanBook() ? nil : try? Self.json.encode(Noted(home: home, book: plans))
        UserDefaults.standard.set(kept, forKey: Self.plans + chat)
    }

    /// They stand elsewhere now, or their workspace was deleted.
    func dropFiles() {
        attached = []
        answers = []
        missing = []
    }

    /// Its workspace was deleted, and what was chosen and noted there with it.
    func forget() {
        dropFiles()
        plans = PlanBook()
        forms = [:]
    }

    /// The computer was removed: the files chosen for its chats go with it,
    /// and what was noted on plans there.
    static func forget(of computer: UUID) {
        let kept = UserDefaults.standard.dictionaryRepresentation().keys
        func chats(_ key: String) -> [String] {
            kept.filter { $0.hasPrefix(key) }.map { String($0.dropFirst(key.count)) }
        }
        for chat in chats(files) where beside(chat)?.home == computer { of(chat).dropFiles() }
        for chat in chats(plans) where noted(chat)?.home == computer { of(chat).plans = PlanBook() }
    }

    // MARK: The computer's draft

    /// What the field holds once the chat told `theirs`, by whoever wrote
    /// it; nil where it stays as it is. Words the computer was not told of
    /// are never written over: what was written elsewhere meanwhile stands
    /// after them.
    func heard(_ theirs: ChatShared) -> ChatShared? {
        guard !Self.pictured else { return nil }
        let ours = shared
        // This phone's own come back, or what it heard before.
        if theirs == ours || theirs == said || theirs == agreed {
            if theirs == said { said = nil }
            agreed = theirs
            return nil
        }
        let told = !untold
        agreed = theirs
        if told || ours.empty { return theirs }
        return theirs.empty || refused == ours ? nil : ours.with(theirs)
    }

    /// What is said now, by `feed`: all that the field holds.
    func say(by feed: ChatFeed) -> ChatShared {
        said = shared
        sayer = ObjectIdentifier(feed)
        return shared
    }

    /// The chat has it, or would not take it.
    func answered(_ line: ChatShared, refused: Bool) {
        if refused { self.refused = line } else if said == line { agreed = line }
        if said == line { said = nil }
    }

    /// The first part of a connection of `feed` has come: what was said over
    /// its last one and is not what the chat told now never came there. A
    /// program that told no draft has none.
    func met(by feed: ChatFeed, draft: Bool) {
        if sayer == nil || sayer == ObjectIdentifier(feed) { said = nil }
        if !draft { agreed = ChatShared() }
        refused = nil
    }
}

extension ChatFeed {
    /// The conversation the Terminal shows now: the field is that one's. What
    /// was being written as another stood there, before a "/clear" in it, goes
    /// on after what this one's field holds. A waiting message being changed
    /// is not sent to this one: its words, and those that stood in the field
    /// before it, are words here.
    func goOn(with chat: String?) {
        guard let chat else { return }
        keeping.goes(on: self, with: chat)
        guard chat != writing.chat else { return takeUpQuestions(chat: chat) }
        // What Undo has is of the one before.
        taken.forget()
        let before = writing
        var words = [before.text]
        if before.chat != nil {
            // What was written for a question asked there, too, and on a plan.
            words.append(questions.leave(field: "").field)
            words.append(leavePlans())
            if let editing { words.append(editing.before) }
            editing = nil
        }
        writing = .of(chat)
        writing.home = home ?? writing.home
        // By a chat's own word the same program goes on, with the draft it
        // was told: that is not told again, over what is written elsewhere.
        if changesThere { writing.agreed = before.agreed }
        takeUpQuestions(chat: chat)
        attached += before.attached + before.answers
        writing.missing += before.missing
        extras = ChatShared("", extras).with(ChatShared("", before.extras)).extras
        before.dropFiles()
        before.extras = ChatDraftExtras()
        before.text = ""
        before.card = nil
        words.removeAll { ChatAsk.words($0) == nil || $0 == draft }
        guard !words.isEmpty else { return }
        draft = ChatWriting.joined([draft] + words)
        if before.chat != nil, !changesThere { fieldNote = ChatWriting.moved }
        typed()
    }

    /// Words of the conversation go with the next message, and the keyboard
    /// comes for what is to be said of them.
    func quote(_ words: String, own: Bool = false) {
        guard writing.chat != nil, ChatAsk.words(words) != nil else { return }
        let quote = ChatValue.object(["from": .string(own ? "You" : agentName), "text": .string(words)])
        if !extras.quotes.contains(quote) { extras.quotes.append(quote) }
        typed()
        goesOn = true
    }

    /// An answer's first lines, quoted: what a reply to it begins with.
    func reply(to answer: ChatItem) {
        let lines = answer.copied.split(whereSeparator: \.isNewline).filter { !$0.allSatisfy(\.isWhitespace) }
        quote((lines.prefix(4) + (lines.count > 4 ? ["…"] : [])).joined(separator: "\n"))
    }

    /// Words from elsewhere, after what stands in the field: a message of
    /// their own. False where they would not be kept.
    func add(_ words: String) -> Bool {
        guard writing.chat != nil else { return false }
        draft = ChatWriting.joined([draft, words])
        typed()
        return true
    }
}

/// What a window put in the field beside its words, over its row: quotes, by
/// where they are from, and files, each to be taken off again.
struct ChatBeside: View {
    let feed: ChatFeed

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 8) {
                ForEach(Array(feed.extras.quotes.enumerated()), id: \.offset) { _, quote in
                    AttachedChip(symbol: "text.quote", name: Self.name(quote)) {
                        feed.extras.quotes.removeAll { $0 == quote }
                        feed.typed()
                    }
                }
                ForEach(Array(feed.extras.files.enumerated()), id: \.offset) { _, file in
                    let name = file["name"]?.string ?? ((file["path"]?.string ?? "") as NSString).lastPathComponent
                    let lines = file["pasted"]?.int
                    AttachedChip(
                        symbol: lines == nil ? FieldFiles.symbol(name) : "text.alignleft",
                        name: lines.map(ChatPasted.title) ?? name
                    ) {
                        feed.extras.files.removeAll { $0 == file }
                        feed.typed()
                    }
                }
            }
            .padding(.horizontal, 8)
        }
        .padding(.top, 8)
        .accessibilityIdentifier("chat-beside")
    }

    /// Where a quote is from, else how it begins.
    static func name(_ quote: ChatValue) -> String {
        if let from = quote["from"]?.string, !from.isEmpty { return ChatQuote.name(from) }
        return (quote["text"]?.string ?? "").split(whereSeparator: \.isNewline).first.map(String.init) ?? ""
    }
}

extension Terminal {
    /// Words can be written in its chat: in one of its own always, in a
    /// followed conversation where its computer types them there.
    var chatTakesWords: Bool {
        let feed = chatFeed()
        return chatID != nil || !feed.over && feed.state?.can.contains("queue") == true
    }
}
