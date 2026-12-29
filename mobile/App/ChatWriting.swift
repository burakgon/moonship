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

    /// Of a key that was pasted among the words while a card asks for one, and of those typed on a
    /// card that went.
    static let keyTaken = "That key is on the card now, and not in your message."
    static let keysWent = "The agent asks for it no more: nothing you typed on its card was kept."

    /// What is said of the files that wait beside an answer.
    static func waits(_ files: [Attachment]) -> String {
        files.count == 1
            ? String(localized: "“\(files[0].name)” goes with your next message.")
            : String(localized: "\(files.count) files go with your next message.")
    }

    /// A note over the field, in the phone's language.
    static func note(_ note: String) -> LocalizedStringKey {
        switch note {
        case _ where note.hasSuffix(answered):
            "\(String(note.dropLast(answered.count))) answered it already. What you wrote for it is in the field."
        case moved: "This Terminal shows another conversation now: what you wrote for the one before stands here."
        case differed: "Two versions of this draft differed: both stand here."
        case keyTaken: "That key is on the card now, and not in your message."
        case keysWent: "The agent asks for it no more: nothing you typed on its card was kept."
        case queued: "It waits its turn: it goes once the question above is answered."
        default: "The question went before it was answered: what you wrote for it is in the field."
        }
    }

    /// The conversation; nil until its computer names one. The words wait
    /// here for it then, and are kept once it does.
    let chat: String?
    var text: String { didSet { if text != oldValue { keep(words: true) } } }
    /// The keys whose places stand among its words (`ChatPastedKeys`): never kept on this device.
    var keys = [String: String]()
    /// Those that the person put there as they are.
    @ObservationIgnored var plainKeys = Set<String>()
    /// Quotes and files a window put in the field.
    var extras: ChatDraftExtras { didSet { if extras != oldValue { keep() } } }
    /// Files chosen here, to go with the words: kept as those are.
    var attached: [Attachment] { didSet { if attached.map(\.id) != oldValue.map(\.id) { keepFiles() } } }
    /// Files chosen for a question of the agent's that is not in front, or whose answer is on
    /// its way (`QuestionDraft.files`): while it is, they stand in the field as its words do.
    var answers: [Attachment] { didSet { if answers.map(\.id) != oldValue.map(\.id) { keepFiles() } } }
    /// Files chosen for the next message that were read only while the field held the answer to a
    /// question: they go with none, and are in the field again once that is over.
    var aside: [Attachment] { didSet { if aside.map(\.id) != oldValue.map(\.id) { keepFiles() } } }
    /// Those of an answer that is on its way: whichever view of the conversation hears first that it
    /// was taken, they are not put into the field.
    @ObservationIgnored var goes = Set<UUID>()
    /// Those of them that are not on this device any more: the field says so
    /// until it is sent or emptied, or another is chosen.
    var missing: [KeptFile] { didSet { if missing != oldValue { keepFiles() } } }
    /// The computer the chat is on: all that is kept of the chat goes with it.
    @ObservationIgnored var home: UUID? { didSet { if home != oldValue, isKept { keepHome() } } }
    /// Its computer was removed: nothing of the chat is kept any more, whatever shows it still.
    @ObservationIgnored private(set) var isGone = false
    /// Messages written here that the chat has not taken yet.
    var outbox: [ChatOutbox.Entry] {
        didSet {
            guard let chat, outbox != oldValue, !isGone else { return }
            ChatOutbox.save(outbox, chat)
            if !outbox.isEmpty { keepHome() }
        }
    }
    /// A waiting message that is being changed there.
    var editing: ChatEditing? {
        didSet { if editing != oldValue { keep(editing.flatMap { try? Self.json.encode($0) }, as: Self.changed) } }
    }
    /// Notes on the plans of the conversation, which go with the answers to
    /// them, and what is typed of one.
    var plans: PlanBook { didSet { if plans != oldValue { keepPlans() } } }
    /// What was filled in of the forms that servers of the agent's ask for, by what each asks
    /// (`ChatForm.print`): it is there again as the sheet is opened next, also after the app ended.
    var forms: [String: ChatFormFill] {
        didSet {
            if forms != oldValue { keep(forms.isEmpty ? nil : try? Self.json.encode(forms), as: Self.filled) }
        }
    }
    /// The cards of servers whose page was opened from here: one signs in there, and may come back to
    /// an app that began anew meanwhile.
    var pages: Set<String> {
        didSet { if pages != oldValue { keep(pages.isEmpty ? nil : pages.sorted(), as: Self.opened) } }
    }
    /// The words are a line to run: a "!" was typed into the empty field (`ChatFeed.staysLine`).
    /// That is known here alone and only for now: words that are kept are words.
    var isLine = false
    /// The card the words were begun under (`ChatAsk.takes`): they are its
    /// answer, and no other's.
    var card: String? {
        didSet { if card != oldValue { keep(card, as: Self.answers) } }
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
    /// The computer as it is kept with it.
    @ObservationIgnored private var keptHome: UUID?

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
        pages = Set(chat.flatMap { UserDefaults.standard.stringArray(forKey: Self.opened + $0) } ?? [])
        agreed = kept?.agreed ?? ChatShared(words)
        said = kept?.said
        let beside = chat.flatMap(Self.beside)
        let chosen = KeptFiles.read(beside?.files ?? [], for: Self.files + (chat ?? ""))
        let given = KeptFiles.read(beside?.answers ?? [], for: Self.files + (chat ?? ""))
        let later = KeptFiles.read(beside?.aside ?? [], for: Self.files + (chat ?? ""))
        attached = chosen.there
        answers = given.there
        aside = later.there
        missing = chosen.missing + given.missing + later.missing
        home = chat.flatMap(Self.home)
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
    var holdsWords: Bool { ChatAsk.words(text) != nil || !extras.empty || !attached.isEmpty || !aside.isEmpty }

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
        /// Those chosen for questions (0.51), and those that wait beside an answer (0.52).
        var answers, aside: [KeptFile]?
    }

    /// The notes on its plans, and the computer their chat is on.
    private struct Noted: Codable {
        let home: UUID?
        let book: PlanBook
    }

    static let files = "chat-files-", plans = "chat-plans-", questions = "questions-"
    private static let words = "chat-draft-", untold = "chat-untold-", answers = "chat-answers-",
        changed = "chat-editing-", filled = "chat-forms-", opened = "chat-pages-"
    /// All that is kept of a chat, each under one of these with its name; and the computer it is on.
    private static let all = [
        words, untold, answers, changed, filled, opened, files, plans, questions, ChatOutbox.kept,
    ]
    private static let homes = "chat-home-"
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

    /// Keeps something of the chat under `name`, or nothing any more.
    private func keep(_ what: Any?, as name: String) {
        guard let chat, !Self.pictured, !isGone else { return }
        UserDefaults.standard.set(what, forKey: name + chat)
        if what != nil { keepHome() }
    }

    /// Something of it is kept here.
    private var isKept: Bool {
        guard let chat else { return false }
        return Self.all.contains { UserDefaults.standard.object(forKey: $0 + chat) != nil }
    }

    /// And which computer it is on, by which all of it goes (`forget(of:)`).
    func keepHome() {
        guard let chat, let home, home != keptHome, !Self.pictured, !isGone else { return }
        keptHome = home
        UserDefaults.standard.set(home.uuidString, forKey: Self.homes + chat)
    }

    private func keep(words changed: Bool = false) {
        guard !Self.pictured, !isGone else { return }
        if changed {
            keep(text.isEmpty ? nil : text, as: Self.words)
            if let chat { ChatDraftsKept.shared.set(chat, ChatDraftsKept.says(text)) }
        }
        // The mark says nothing of the words: as they are typed it stays.
        guard !changed || untold != (mark != nil) else { return }
        let next = untold ? try? Self.json.encode(Untold(agreed: agreed, said: said, beside: extras)) : nil
        guard next != mark else { return }
        mark = next
        keep(next, as: Self.untold)
    }

    private static func beside(_ chat: String) -> Beside? {
        UserDefaults.standard.data(forKey: files + chat).flatMap { try? JSONDecoder().decode(Beside.self, from: $0) }
    }

    private func keepFiles() {
        guard let chat, !Self.pictured, !isGone else { return }
        let names = missing + attached.map(KeptFile.init)
        let beside = Beside(
            home: home, files: names, answers: answers.isEmpty ? nil : answers.map(KeptFile.init),
            aside: aside.isEmpty ? nil : aside.map(KeptFile.init))
        let kept = names.isEmpty && answers.isEmpty && aside.isEmpty ? nil : try? Self.json.encode(beside)
        keep(kept, as: Self.files)
        KeptFiles.hold([attached + aside, answers], for: Self.files + chat)
    }

    private static func noted(_ chat: String) -> Noted? {
        UserDefaults.standard.data(forKey: plans + chat).flatMap { try? JSONDecoder().decode(Noted.self, from: $0) }
    }

    private func keepPlans() {
        keep(plans == PlanBook() ? nil : try? Self.json.encode(Noted(home: home, book: plans)), as: Self.plans)
    }

    /// They stand elsewhere now, or their workspace was deleted.
    func dropFiles() {
        attached = []
        answers = []
        aside = []
        missing = []
    }

    /// Its workspace was deleted, and what was chosen and noted there with it.
    func forget() {
        dropFiles()
        plans = PlanBook()
        forms = [:]
    }

    /// The computer was removed: nothing that was written for its chats is kept here any more, and
    /// what still shows one keeps nothing anew. What was kept before 0.52 does not always say where its
    /// chat is: that goes where it is one of `chats`, those in the Terminals there, or no other
    /// computer is left (`alone`).
    static func forget(of computer: UUID, chats: Set<String> = [], alone: Bool = false) {
        IconMenu.forget(computer)
        for chat in kept(of: computer, chats, alone).union(read.filter { $1.home == computer }.keys) {
            of(chat).leave()
        }
    }

    /// Whether something would go with it that a person wrote or chose.
    static func holds(of computer: UUID, chats: Set<String> = [], alone: Bool = false) -> Bool {
        kept(of: computer, chats, alone).contains { chat in
            [words, changed, filled, files, plans, questions, ChatOutbox.kept].contains {
                UserDefaults.standard.object(forKey: $0 + chat) != nil
            }
        }
    }

    private static func kept(of computer: UUID, _ chats: Set<String>, _ alone: Bool) -> Set<String> {
        keptChats().filter { chat in
            (read[chat]?.home ?? home(chat)).map { $0 == computer } ?? (alone || chats.contains(chat))
        }
    }

    private static func keptChats() -> Set<String> {
        Set(
            UserDefaults.standard.dictionaryRepresentation().keys.compactMap { key in
                all.first(where: key.hasPrefix).map { String(key.dropFirst($0.count)) }
            })
    }

    /// The computer a chat is on, by what is kept of it.
    private static func home(_ chat: String) -> UUID? {
        UserDefaults.standard.string(forKey: homes + chat).flatMap(UUID.init(uuidString:))
            ?? beside(chat)?.home ?? noted(chat)?.home ?? ChatOutbox.entries(chat).lazy.compactMap(\.home).first
    }

    private func leave() {
        guard let chat else { return }
        for entry in outbox { ChatOutbox.forget(entry) }
        outbox = []
        dropFiles()
        isGone = true
        (text, extras, card, editing, plans, forms, pages) = ("", ChatDraftExtras(), nil, nil, PlanBook(), [:], [])
        for name in Self.all + [Self.homes] { UserDefaults.standard.removeObject(forKey: name + chat) }
        Self.read[chat] = nil
        ChatDraftsKept.shared.set(chat, false)
    }

    /// As the app opens: of a chat that nothing is kept of any more its computer is not either.
    static func sweep() {
        let kept = keptChats()
        for key in UserDefaults.standard.dictionaryRepresentation().keys where key.hasPrefix(homes) {
            if !kept.contains(String(key.dropFirst(homes.count))) { UserDefaults.standard.removeObject(forKey: key) }
        }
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
        attached += before.attached + before.answers + before.aside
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
                    ChatQuoteChip(feed: feed, quote: quote)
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
        .modifier(ShowsNewest(count: feed.extras.quotes.count + feed.extras.files.count))
        .modifier(ChipRoom())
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
